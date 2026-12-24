/*
 * Copyright (c) 2020, Alliance for Open Media. All rights reserved.
 *
 * This source code is subject to the terms of the BSD 2 Clause License and
 * the Alliance for Open Media Patent License 1.0. If the BSD 2 Clause License
 * was not distributed with this source code in the LICENSE file, you can
 * obtain it at www.aomedia.org/license/software. If the Alliance for Open
 * Media Patent License 1.0 was not distributed with this source code in the
 * PATENTS file, you can obtain it at www.aomedia.org/license/patent.
 */

// Ported from upstream/aom/av1/encoder/encodeframe_utils.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::aom::aom_codec::aom_internal_error;
use crate::aom_mem::aom_mem::{aom_free, aom_memalign};
use crate::av1::common::blockd::{av1_above_block_mode, av1_left_block_mode};
use crate::av1::common::common_data::av1_ss_size_lookup;
use crate::av1::common::mvref_common::av1_copy_frame_mvs;
use crate::av1::common::pred_common::av1_get_pred_context_switchable_interp;
use crate::av1::common::quant_common::{av1_ac_quant_QTX, av1_dc_quant_QTX, av1_get_qindex};
use crate::av1::encoder::aq_cyclicrefresh::av1_cyclic_refresh_update_segment;
use crate::av1::encoder::av1_quantize::av1_init_plane_quantizers;
use crate::av1::encoder::bitstream::av1_neg_interleave;
use crate::av1::encoder::rd::{
    av1_compute_rd_mult, av1_fill_coeff_costs, av1_fill_dv_costs, av1_fill_mode_rates,
    av1_fill_mv_costs, av1_get_adaptive_rdmult, av1_get_deltaq_offset,
};
use crate::av1::encoder::tpl_model::{av1_tpl_ptr_pos, av1_tpl_stats_ready};
use crate::av1::encoder::types::*;
use crate::platform::libm::{exp, log, pow};
use crate::types::*;
use libc::{abs, memcpy, memset};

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
static size_group_lookup: [u8; 22] = [
    0, 0, 0, 1, 1, 1, 2, 2, 2, 3, 3, 3, 3, 3, 3, 3, 0, 0, 1, 1, 2, 2,
];
static num_pels_log2_lookup: [u8; 22] = [
    4, 5, 5, 6, 7, 7, 8, 9, 9, 10, 11, 11, 12, 13, 13, 14, 6, 6, 8, 8, 10, 10,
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
static intra_mode_context: [i32; 13] = [0, 1, 2, 3, 4, 4, 4, 4, 3, 0, 1, 2, 0];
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
unsafe extern "C-unwind" fn av1_extract_interp_filter(
    filters: int_interpfilters,
    dir: i32,
) -> InterpFilter {
    return (if dir != 0 {
        filters.as_filters.x_filter as i32
    } else {
        filters.as_filters.y_filter as i32
    }) as InterpFilter;
}
#[inline]
unsafe extern "C-unwind" fn is_intrabc_block(mbmi: *const MB_MODE_INFO) -> i32 {
    return (*mbmi).use_intrabc() as i32;
}
#[inline]
unsafe extern "C-unwind" fn get_uv_mode(mode: UV_PREDICTION_MODE) -> PREDICTION_MODE {
    if cfg!(debug_assertions) as i32 != 0 && !((mode as i32) < UV_INTRA_MODES as i32) {
        crate::platform::ferrisma_assert_fail(
            b"mode < UV_INTRA_MODES\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
            350 as u32,
            (::core::mem::transmute::<[u8; 12], [core::ffi::c_char; 12]>(*b"get_uv_mode\0"))
                .as_ptr(),
        );
    } else {
    };
    static uv2y: [PREDICTION_MODE; 16] = [
        DC_PRED as i32 as PREDICTION_MODE,
        V_PRED as i32 as PREDICTION_MODE,
        H_PRED as i32 as PREDICTION_MODE,
        D45_PRED as i32 as PREDICTION_MODE,
        D135_PRED as i32 as PREDICTION_MODE,
        D113_PRED as i32 as PREDICTION_MODE,
        D157_PRED as i32 as PREDICTION_MODE,
        D203_PRED as i32 as PREDICTION_MODE,
        D67_PRED as i32 as PREDICTION_MODE,
        SMOOTH_PRED as i32 as PREDICTION_MODE,
        SMOOTH_V_PRED as i32 as PREDICTION_MODE,
        SMOOTH_H_PRED as i32 as PREDICTION_MODE,
        PAETH_PRED as i32 as PREDICTION_MODE,
        DC_PRED as i32 as PREDICTION_MODE,
        INTRA_INVALID as i32 as PREDICTION_MODE,
        INTRA_INVALID as i32 as PREDICTION_MODE,
    ];
    return uv2y[mode as usize];
}
#[inline]
unsafe extern "C-unwind" fn is_inter_block(mbmi: *const MB_MODE_INFO) -> i32 {
    return (is_intrabc_block(mbmi) != 0 || (*mbmi).ref_frame[0] as i32 > INTRA_FRAME as i32)
        as i32;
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
unsafe extern "C-unwind" fn get_plane_block_size(
    bsize: BLOCK_SIZE,
    subsampling_x: i32,
    subsampling_y: i32,
) -> BLOCK_SIZE {
    if cfg!(debug_assertions) as i32 != 0 && !((bsize as i32) < BLOCK_SIZES_ALL as i32) {
        crate::platform::ferrisma_assert_fail(
            b"bsize < BLOCK_SIZES_ALL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
            1194 as u32,
            (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                *b"get_plane_block_size\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(subsampling_x >= 0 && subsampling_x < 2) {
        crate::platform::ferrisma_assert_fail(
            b"subsampling_x >= 0 && subsampling_x < 2\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
            1195 as u32,
            (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                *b"get_plane_block_size\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(subsampling_y >= 0 && subsampling_y < 2) {
        crate::platform::ferrisma_assert_fail(
            b"subsampling_y >= 0 && subsampling_y < 2\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
            1196 as u32,
            (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                *b"get_plane_block_size\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    return av1_ss_size_lookup[bsize as usize][subsampling_x as usize][subsampling_y as usize];
}
#[inline]
unsafe extern "C-unwind" fn av1_allow_palette(
    allow_screen_content_tools: i32,
    sb_type: BLOCK_SIZE,
) -> i32 {
    if cfg!(debug_assertions) as i32 != 0 && !((sb_type as i32) < BLOCK_SIZES_ALL as i32) {
        crate::platform::ferrisma_assert_fail(
            b"sb_type < BLOCK_SIZES_ALL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
            1505 as u32,
            (::core::mem::transmute::<[u8; 18], [core::ffi::c_char; 18]>(*b"av1_allow_palette\0"))
                .as_ptr(),
        );
    } else {
    };
    return (allow_screen_content_tools != 0
        && block_size_wide[sb_type as usize] as i32 <= MAX_PALETTE_BLOCK_WIDTH
        && block_size_high[sb_type as usize] as i32 <= MAX_PALETTE_BLOCK_HEIGHT
        && sb_type as i32 >= BLOCK_8X8 as i32) as i32;
}
#[inline]
unsafe extern "C-unwind" fn frame_is_intra_only(cm: *const AV1_COMMON) -> i32 {
    return ((*cm).current_frame.frame_type as i32 == KEY_FRAME as i32
        || (*cm).current_frame.frame_type as i32 == INTRA_ONLY_FRAME as i32) as i32;
}
#[inline]
unsafe extern "C-unwind" fn av1_num_planes(cm: *const AV1_COMMON) -> i32 {
    return if (*(*cm).seq_params).monochrome as i32 != 0 {
        1
    } else {
        MAX_MB_PLANE
    };
}
#[inline]
unsafe extern "C-unwind" fn get_y_mode_cdf(
    tile_ctx: *mut FRAME_CONTEXT,
    above_mi: *const MB_MODE_INFO,
    left_mi: *const MB_MODE_INFO,
) -> *mut aom_cdf_prob {
    let above: PREDICTION_MODE = av1_above_block_mode(above_mi) as PREDICTION_MODE;
    let left: PREDICTION_MODE = av1_left_block_mode(left_mi) as PREDICTION_MODE;
    let above_ctx: i32 = intra_mode_context[above as usize];
    let left_ctx: i32 = intra_mode_context[left as usize];
    return ((*tile_ctx).kf_y_cdf[above_ctx as usize][left_ctx as usize]).as_mut_ptr();
}
#[inline]
unsafe extern "C-unwind" fn get_mi_grid_idx(
    mi_params: *const CommonModeInfoParams,
    mi_row: i32,
    mi_col: i32,
) -> i32 {
    return mi_row * (*mi_params).mi_stride + mi_col;
}
#[inline]
unsafe extern "C-unwind" fn get_alloc_mi_idx(
    mi_params: *const CommonModeInfoParams,
    mi_row: i32,
    mi_col: i32,
) -> i32 {
    let mi_alloc_size_1d: i32 = mi_size_wide[(*mi_params).mi_alloc_bsize as usize] as i32;
    let mi_alloc_row: i32 = mi_row / mi_alloc_size_1d;
    let mi_alloc_col: i32 = mi_col / mi_alloc_size_1d;
    return mi_alloc_row * (*mi_params).mi_alloc_stride + mi_alloc_col;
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
extern "C-unwind" fn av1_is_directional_mode(mode: PREDICTION_MODE) -> i32 {
    return (mode as i32 >= V_PRED as i32 && mode as i32 <= D67_PRED as i32) as i32;
}
#[inline]
extern "C-unwind" fn av1_use_angle_delta(bsize: BLOCK_SIZE) -> i32 {
    return (bsize as i32 >= BLOCK_8X8 as i32) as i32;
}
#[inline]
unsafe extern "C-unwind" fn av1_allow_intrabc(cm: *const AV1_COMMON) -> i32 {
    return (frame_is_intra_only(cm) != 0
        && (*cm).features.allow_screen_content_tools as i32 != 0
        && (*cm).features.allow_intrabc as i32 != 0) as i32;
}
#[inline]
unsafe extern "C-unwind" fn av1_filter_intra_allowed_bsize(
    cm: *const AV1_COMMON,
    bs: BLOCK_SIZE,
) -> i32 {
    if (*(*cm).seq_params).enable_filter_intra == 0 || bs as i32 == BLOCK_INVALID as i32 {
        return 0;
    }
    return (block_size_wide[bs as usize] as i32 <= 32 && block_size_high[bs as usize] as i32 <= 32)
        as i32;
}
#[inline]
unsafe extern "C-unwind" fn av1_filter_intra_allowed(
    cm: *const AV1_COMMON,
    mbmi: *const MB_MODE_INFO,
) -> i32 {
    return ((*mbmi).mode as i32 == DC_PRED as i32
        && (*mbmi).palette_mode_info.palette_size[0] as i32 == 0
        && av1_filter_intra_allowed_bsize(cm, (*mbmi).bsize) != 0) as i32;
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
unsafe extern "C-unwind" fn av1_set_error_per_bit(errorperbit: *mut i32, rdmult: i32) {
    *errorperbit = if rdmult >> 6 > 1 { rdmult >> 6 } else { 1 };
}
#[inline]
unsafe extern "C-unwind" fn convert_length_to_bsize(length: i32) -> BLOCK_SIZE {
    match length {
        64 => return BLOCK_64X64,
        32 => return BLOCK_32X32,
        16 => return BLOCK_16X16,
        8 => return BLOCK_8X8,
        4 => return BLOCK_4X4,
        _ => {
            if cfg!(debug_assertions) as i32 != 0 && !(0 != 0) {
                crate::platform::ferrisma_assert_fail(
                    b"0 && \"Invalid block size for tpl model\"\0" as *const u8
                        as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/tpl_model.h\0" as *const u8
                        as *const core::ffi::c_char,
                    51 as u32,
                    (::core::mem::transmute::<[u8; 24], [core::ffi::c_char; 24]>(
                        *b"convert_length_to_bsize\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            return BLOCK_16X16;
        }
    };
}
#[inline]
unsafe extern "C-unwind" fn is_stat_generation_stage(cpi: *const AV1_COMP) -> i32 {
    if cfg!(debug_assertions) as i32 != 0
        && !(!((*cpi).compressor_stage as i32 == LAP_STAGE as i32)
            || (*cpi).oxcf.pass as u32 == AOM_RC_ONE_PASS as i32 as u32
                && (*(*cpi).ppi).lap_enabled != 0)
    {
        crate::platform::ferrisma_assert_fail(
            b"IMPLIES(cpi->compressor_stage == LAP_STAGE, cpi->oxcf.pass == AOM_RC_ONE_PASS && cpi->ppi->lap_enabled)\0"
                as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encoder.h\0" as *const u8
                as *const core::ffi::c_char,
            4142 as u32,
            (::core::mem::transmute::<
                [u8; 25],
                [core::ffi::c_char; 25],
            >(*b"is_stat_generation_stage\0"))
                .as_ptr(),
        );
    } else {
    };
    return ((*cpi).oxcf.pass as u32 == AOM_RC_FIRST_PASS as i32 as u32
        || (*cpi).compressor_stage as i32 == LAP_STAGE as i32) as i32;
}
#[inline]
unsafe extern "C-unwind" fn is_stat_consumption_stage_twopass(cpi: *const AV1_COMP) -> i32 {
    return ((*cpi).oxcf.pass as u32 >= AOM_RC_SECOND_PASS as i32 as u32) as i32;
}
#[inline]
unsafe extern "C-unwind" fn is_stat_consumption_stage(cpi: *const AV1_COMP) -> i32 {
    return (is_stat_consumption_stage_twopass(cpi) != 0
        || (*cpi).oxcf.pass as u32 == AOM_RC_ONE_PASS as i32 as u32
            && (*cpi).compressor_stage as i32 == ENCODE_STAGE as i32
            && (*(*cpi).ppi).lap_enabled != 0
            && (*cpi).oxcf.mode as i32 != REALTIME as i32) as i32;
}
#[inline]
unsafe extern "C-unwind" fn find_partition_size(
    bsize: BLOCK_SIZE,
    rows_left: i32,
    cols_left: i32,
    bh: *mut i32,
    bw: *mut i32,
) -> BLOCK_SIZE {
    let mut int_size: i32 = bsize as i32;
    if rows_left <= 0 || cols_left <= 0 {
        return (if (bsize as i32) < BLOCK_8X8 as i32 {
            bsize as i32
        } else {
            BLOCK_8X8 as i32
        }) as BLOCK_SIZE;
    } else {
        while int_size > 0 {
            *bh = mi_size_high[int_size as usize] as i32;
            *bw = mi_size_wide[int_size as usize] as i32;
            if *bh <= rows_left && *bw <= cols_left {
                break;
            }
            int_size -= 3;
        }
    }
    return int_size as BLOCK_SIZE;
}
#[inline]
unsafe extern "C-unwind" fn is_frame_tpl_eligible(gf_group: *const GF_GROUP, index: u8) -> i32 {
    let update_type: FRAME_UPDATE_TYPE = (*gf_group).update_type[index as usize];
    return (update_type as i32 == ARF_UPDATE as i32
        || update_type as i32 == GF_UPDATE as i32
        || update_type as i32 == KF_UPDATE as i32) as i32;
}
#[inline]
unsafe extern "C-unwind" fn get_frame_update_type(
    gf_group: *const GF_GROUP,
    gf_frame_index: i32,
) -> FRAME_UPDATE_TYPE {
    return (*gf_group).update_type[gf_frame_index as usize];
}
#[inline]
extern "C-unwind" fn av1_pixels_to_mi(pixels: i32) -> i32 {
    return (pixels + ((1 << 3) - 1) & !((1 << 3) - 1)) >> MI_SIZE_LOG2;
}
#[inline]
unsafe extern "C-unwind" fn is_cfl_allowed(xd: *const MACROBLOCKD) -> CFL_ALLOWED_TYPE {
    let mbmi: *const MB_MODE_INFO = *((*xd).mi).offset(0);
    let bsize: BLOCK_SIZE = (*mbmi).bsize;
    if cfg!(debug_assertions) as i32 != 0 && !((bsize as i32) < BLOCK_SIZES_ALL as i32) {
        crate::platform::ferrisma_assert_fail(
            b"bsize < BLOCK_SIZES_ALL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/cfl.h\0" as *const u8 as *const core::ffi::c_char,
            22 as u32,
            (::core::mem::transmute::<[u8; 15], [core::ffi::c_char; 15]>(*b"is_cfl_allowed\0"))
                .as_ptr(),
        );
    } else {
    };
    if (*xd).lossless[(*mbmi).segment_id() as usize] != 0 {
        let ssx: i32 = (*xd).plane[AOM_PLANE_U as usize].subsampling_x;
        let ssy: i32 = (*xd).plane[AOM_PLANE_U as usize].subsampling_y;
        let plane_bsize: i32 = get_plane_block_size(bsize, ssx, ssy) as i32;
        return (plane_bsize == BLOCK_4X4 as i32) as i32 as CFL_ALLOWED_TYPE;
    }
    return (block_size_wide[bsize as usize] as i32 <= 32
        && block_size_high[bsize as usize] as i32 <= 32) as i32 as CFL_ALLOWED_TYPE;
}
#[inline]
unsafe extern "C-unwind" fn get_segment_id(
    mi_params: *const CommonModeInfoParams,
    segment_ids: *const u8,
    bsize: BLOCK_SIZE,
    mi_row: i32,
    mi_col: i32,
) -> u8 {
    let mi_offset: i32 = mi_row * (*mi_params).mi_cols + mi_col;
    let bw: i32 = mi_size_wide[bsize as usize] as i32;
    let bh: i32 = mi_size_high[bsize as usize] as i32;
    let xmis: i32 = if (*mi_params).mi_cols - mi_col < bw {
        (*mi_params).mi_cols - mi_col
    } else {
        bw
    };
    let ymis: i32 = if (*mi_params).mi_rows - mi_row < bh {
        (*mi_params).mi_rows - mi_row
    } else {
        bh
    };
    let seg_stride: i32 = (*mi_params).mi_cols;
    let mut segment_id: u8 = MAX_SEGMENTS as u8;
    let mut y: i32 = 0;
    while y < ymis {
        let mut x: i32 = 0;
        while x < xmis {
            segment_id = (if (segment_id as i32)
                < *segment_ids.offset((mi_offset + y * seg_stride + x) as isize) as i32
            {
                segment_id as i32
            } else {
                *segment_ids.offset((mi_offset + y * seg_stride + x) as isize) as i32
            }) as u8;
            x += 1;
        }
        y += 1;
    }
    if cfg!(debug_assertions) as i32 != 0 && !((segment_id as i32) < 8) {
        crate::platform::ferrisma_assert_fail(
            b"segment_id < MAX_SEGMENTS\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/pred_common.h\0" as *const u8 as *const core::ffi::c_char,
            44 as u32,
            (::core::mem::transmute::<[u8; 15], [core::ffi::c_char; 15]>(*b"get_segment_id\0"))
                .as_ptr(),
        );
    } else {
    };
    return segment_id;
}
#[inline]
unsafe extern "C-unwind" fn av1_get_spatial_seg_pred(
    cm: *const AV1_COMMON,
    xd: *const MACROBLOCKD,
    cdf_index: *mut i32,
    skip_over4x4: i32,
) -> u8 {
    let step_size: i32 = if skip_over4x4 != 0 { 2 } else { 1 };
    let mut prev_ul: u8 = (u8::MAX as i32) as u8;
    let mut prev_l: u8 = (u8::MAX as i32) as u8;
    let mut prev_u: u8 = (u8::MAX as i32) as u8;
    let mi_row: i32 = (*xd).mi_row;
    let mi_col: i32 = (*xd).mi_col;
    let mi_params: *const CommonModeInfoParams = &(*cm).mi_params;
    let seg_map: *const u8 = (*(*cm).cur_frame).seg_map;
    if (*xd).up_available as i32 != 0 && (*xd).left_available as i32 != 0 {
        prev_ul = get_segment_id(
            mi_params,
            seg_map,
            BLOCK_4X4,
            mi_row - step_size,
            mi_col - step_size,
        );
    }
    if (*xd).up_available {
        prev_u = get_segment_id(
            mi_params,
            seg_map,
            BLOCK_4X4,
            mi_row - step_size,
            mi_col - 0,
        );
    }
    if (*xd).left_available {
        prev_l = get_segment_id(
            mi_params,
            seg_map,
            BLOCK_4X4,
            mi_row - 0,
            mi_col - step_size,
        );
    }
    if cfg!(debug_assertions) as i32 != 0
        && !(!(prev_ul as i32 != 255) || prev_u as i32 != 255 && prev_l as i32 != 255)
    {
        crate::platform::ferrisma_assert_fail(
            b"IMPLIES(prev_ul != UINT8_MAX, prev_u != UINT8_MAX && prev_l != UINT8_MAX)\0"
                as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/pred_common.h\0" as *const u8 as *const core::ffi::c_char,
            73 as u32,
            (::core::mem::transmute::<[u8; 25], [core::ffi::c_char; 25]>(
                *b"av1_get_spatial_seg_pred\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if prev_ul as i32 == (u8::MAX as i32) {
        *cdf_index = 0;
    } else if prev_ul as i32 == prev_u as i32 && prev_ul as i32 == prev_l as i32 {
        *cdf_index = 2;
    } else if prev_ul as i32 == prev_u as i32
        || prev_ul as i32 == prev_l as i32
        || prev_u as i32 == prev_l as i32
    {
        *cdf_index = 1;
    } else {
        *cdf_index = 0;
    }
    if prev_u as i32 == (u8::MAX as i32) {
        return (if prev_l as i32 == (u8::MAX as i32) {
            0
        } else {
            prev_l as i32
        }) as u8;
    }
    if prev_l as i32 == (u8::MAX as i32) {
        return prev_u;
    }
    return (if prev_ul as i32 == prev_u as i32 {
        prev_u as i32
    } else {
        prev_l as i32
    }) as u8;
}
#[inline]
unsafe extern "C-unwind" fn av1_get_pred_context_seg_id(xd: *const MACROBLOCKD) -> u8 {
    let above_mi: *const MB_MODE_INFO = (*xd).above_mbmi;
    let left_mi: *const MB_MODE_INFO = (*xd).left_mbmi;
    let above_sip: i32 = if !above_mi.is_null() {
        (*above_mi).seg_id_predicted() as i32
    } else {
        0
    };
    let left_sip: i32 = if !left_mi.is_null() {
        (*left_mi).seg_id_predicted() as i32
    } else {
        0
    };
    return (above_sip + left_sip) as u8;
}
#[inline]
unsafe extern "C-unwind" fn av1_get_palette_bsize_ctx(bsize: BLOCK_SIZE) -> i32 {
    if cfg!(debug_assertions) as i32 != 0 && !((bsize as i32) < BLOCK_SIZES_ALL as i32) {
        crate::platform::ferrisma_assert_fail(
            b"bsize < BLOCK_SIZES_ALL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/pred_common.h\0" as *const u8 as *const core::ffi::c_char,
            193 as u32,
            (::core::mem::transmute::<[u8; 26], [core::ffi::c_char; 26]>(
                *b"av1_get_palette_bsize_ctx\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    return num_pels_log2_lookup[bsize as usize] as i32
        - num_pels_log2_lookup[BLOCK_8X8 as i32 as usize] as i32;
}
#[inline]
unsafe extern "C-unwind" fn av1_get_palette_mode_ctx(xd: *const MACROBLOCKD) -> i32 {
    let above_mi: *const MB_MODE_INFO = (*xd).above_mbmi;
    let left_mi: *const MB_MODE_INFO = (*xd).left_mbmi;
    let mut ctx: i32 = 0;
    if !above_mi.is_null() {
        ctx += ((*above_mi).palette_mode_info.palette_size[0] as i32 > 0) as i32;
    }
    if !left_mi.is_null() {
        ctx += ((*left_mi).palette_mode_info.palette_size[0] as i32 > 0) as i32;
    }
    return ctx;
}
#[inline]
extern "C-unwind" fn coded_to_superres_mi(mi_col: i32, denom: i32) -> i32 {
    return (mi_col * denom + SCALE_NUMERATOR / 2) / SCALE_NUMERATOR;
}
#[inline]
unsafe extern "C-unwind" fn set_rdmult(
    cpi: *const AV1_COMP,
    x: *const MACROBLOCK,
    segment_id: i32,
) -> i32 {
    let cm: *const AV1_COMMON = &(*cpi).common;
    let gf_group: *const GF_GROUP = &raw mut (*(*cpi).ppi).gf_group;
    let quant_params: *const CommonQuantParams = &(*cm).quant_params;
    let bit_depth: aom_bit_depth_t = (*(*cm).seq_params).bit_depth;
    let update_type: FRAME_UPDATE_TYPE =
        (*(*cpi).ppi).gf_group.update_type[(*cpi).gf_frame_index as usize];
    let frame_type: FRAME_TYPE = (*cm).current_frame.frame_type;
    let boost_index: i32 = if 15 < (*(*cpi).ppi).p_rc.gfu_boost / 100 {
        15
    } else {
        (*(*cpi).ppi).p_rc.gfu_boost / 100
    };
    let layer_depth: i32 = if (*gf_group).layer_depth[(*cpi).gf_frame_index as usize] < 6 {
        (*gf_group).layer_depth[(*cpi).gf_frame_index as usize]
    } else {
        6
    };
    let mut qindex: i32 = 0;
    if segment_id >= 0 {
        qindex = av1_get_qindex(&(*cm).seg, segment_id, (*cm).quant_params.base_qindex);
    } else {
        qindex =
            (*quant_params).base_qindex + (*x).rdmult_delta_qindex + (*quant_params).y_dc_delta_q;
    }
    return av1_compute_rd_mult(
        qindex,
        bit_depth,
        update_type,
        layer_depth,
        boost_index,
        frame_type,
        (*cpi).oxcf.q_cfg.use_fixed_qp_offsets,
        is_stat_consumption_stage(cpi),
        (*cpi).oxcf.tune_cfg.tuning,
        (*cpi).oxcf.mode,
    );
}
#[inline]
unsafe extern "C-unwind" fn read_one_frame_stats(
    p: *const TWO_PASS,
    frm: i32,
) -> *const FIRSTPASS_STATS {
    if cfg!(debug_assertions) as i32 != 0 && !(frm >= 0) {
        crate::platform::ferrisma_assert_fail(
            b"frm >= 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encodeframe_utils.h\0" as *const u8
                as *const core::ffi::c_char,
            331 as u32,
            (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                *b"read_one_frame_stats\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if frm < 0
        || ((*(*p).stats_buf_ctx).stats_in_start).offset(frm as isize)
            > (*(*p).stats_buf_ctx).stats_in_end
    {
        return 0 as *const FIRSTPASS_STATS;
    }
    return &raw mut *((*(*p).stats_buf_ctx).stats_in_start).offset(frm as isize)
        as *mut FIRSTPASS_STATS;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_set_ssim_rdmult")]
pub unsafe extern "C-unwind" fn av1_set_ssim_rdmult(
    cpi: *const AV1_COMP,
    errorperbit: *mut i32,
    bsize: BLOCK_SIZE,
    mi_row: i32,
    mi_col: i32,
    rdmult: *mut i32,
) {
    let cm: *const AV1_COMMON = &(*cpi).common;
    let bsize_base: BLOCK_SIZE = BLOCK_16X16;
    let num_mi_w: i32 = mi_size_wide[bsize_base as usize] as i32;
    let num_mi_h: i32 = mi_size_high[bsize_base as usize] as i32;
    let num_cols: i32 = ((*cm).mi_params.mi_cols + num_mi_w - 1) / num_mi_w;
    let num_rows: i32 = ((*cm).mi_params.mi_rows + num_mi_h - 1) / num_mi_h;
    let num_bcols: i32 = (mi_size_wide[bsize as usize] as i32 + num_mi_w - 1) / num_mi_w;
    let num_brows: i32 = (mi_size_high[bsize as usize] as i32 + num_mi_h - 1) / num_mi_h;
    let mut row: i32 = 0;
    let mut col: i32 = 0;
    let mut num_of_mi: f64 = 0.0f64;
    let mut geom_mean_of_scale: f64 = 1.0f64;
    if cfg!(debug_assertions) as i32 != 0 && !(bsize_base as i32 >= BLOCK_8X8 as i32) {
        crate::platform::ferrisma_assert_fail(
            b"bsize_base >= BLOCK_8X8\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encodeframe_utils.c\0" as *const u8
                as *const core::ffi::c_char,
            50 as u32,
            (::core::mem::transmute::<[u8; 20], [core::ffi::c_char; 20]>(
                *b"av1_set_ssim_rdmult\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0
        && !((*cpi).oxcf.tune_cfg.tuning as u32 == AOM_TUNE_SSIM as i32 as u32
            || (*cpi).oxcf.tune_cfg.tuning as u32 == AOM_TUNE_IQ as i32 as u32
            || (*cpi).oxcf.tune_cfg.tuning as u32 == AOM_TUNE_SSIMULACRA2 as i32 as u32)
    {
        crate::platform::ferrisma_assert_fail(
            b"cpi->oxcf.tune_cfg.tuning == AOM_TUNE_SSIM || cpi->oxcf.tune_cfg.tuning == AOM_TUNE_IQ || cpi->oxcf.tune_cfg.tuning == AOM_TUNE_SSIMULACRA2\0"
                as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encodeframe_utils.c\0" as *const u8
                as *const core::ffi::c_char,
            53 as u32,
            (::core::mem::transmute::<
                [u8; 20],
                [core::ffi::c_char; 20],
            >(*b"av1_set_ssim_rdmult\0"))
                .as_ptr(),
        );
    } else {
    };
    row = mi_row / num_mi_w;
    while row < num_rows && row < mi_row / num_mi_w + num_brows {
        col = mi_col / num_mi_h;
        while col < num_cols && col < mi_col / num_mi_h + num_bcols {
            let index: i32 = row * num_cols + col;
            if cfg!(debug_assertions) as i32 != 0
                && !(*((*cpi).ssim_rdmult_scaling_factors).offset(index as isize) != 0.0f64)
            {
                crate::platform::ferrisma_assert_fail(
                    b"cpi->ssim_rdmult_scaling_factors[index] != 0.0\0" as *const u8
                        as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/encodeframe_utils.c\0" as *const u8
                        as *const core::ffi::c_char,
                    60 as u32,
                    (::core::mem::transmute::<[u8; 20], [core::ffi::c_char; 20]>(
                        *b"av1_set_ssim_rdmult\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            geom_mean_of_scale *= *((*cpi).ssim_rdmult_scaling_factors).offset(index as isize);
            num_of_mi += 1.0f64;
            col += 1;
        }
        row += 1;
    }
    geom_mean_of_scale = pow(geom_mean_of_scale, 1.0f64 / num_of_mi);
    *rdmult = (*rdmult as f64 * geom_mean_of_scale + 0.5f64) as i32;
    *rdmult = if *rdmult > 0 { *rdmult } else { 0 };
    av1_set_error_per_bit(errorperbit, *rdmult);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_get_cb_rdmult")]
pub unsafe extern "C-unwind" fn av1_get_cb_rdmult(
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    bsize: BLOCK_SIZE,
    mi_row: i32,
    mi_col: i32,
) -> i32 {
    let cm: *const AV1_COMMON = &(*cpi).common;
    if cfg!(debug_assertions) as i32 != 0
        && !(!((*(*cpi).ppi).gf_group.size > 0)
            || ((*cpi).gf_frame_index as i32) < (*(*cpi).ppi).gf_group.size)
    {
        crate::platform::ferrisma_assert_fail(
            b"IMPLIES(cpi->ppi->gf_group.size > 0, cpi->gf_frame_index < cpi->ppi->gf_group.size)\0"
                as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encodeframe_utils.c\0" as *const u8
                as *const core::ffi::c_char,
            98 as u32,
            (::core::mem::transmute::<[u8; 18], [core::ffi::c_char; 18]>(*b"av1_get_cb_rdmult\0"))
                .as_ptr(),
        );
    } else {
    };
    let tpl_idx: i32 = (*cpi).gf_frame_index as i32;
    let mut deltaq_rdmult: i32 = set_rdmult(cpi, x, -1);
    if av1_tpl_stats_ready(&raw mut (*(*cpi).ppi).tpl_data, tpl_idx) == 0 {
        return deltaq_rdmult;
    }
    if (*cm).superres_scale_denominator as i32 != SCALE_NUMERATOR {
        return deltaq_rdmult;
    }
    if (*cpi).oxcf.q_cfg.aq_mode as i32 != NO_AQ as i32 {
        return deltaq_rdmult;
    }
    if (*x).rb == 0 as f64 {
        return deltaq_rdmult;
    }
    let tpl_data: *mut TplParams = &raw mut (*(*cpi).ppi).tpl_data;
    let tpl_frame: *mut TplDepFrame =
        &raw mut *((*tpl_data).tpl_frame).offset(tpl_idx as isize) as *mut TplDepFrame;
    let tpl_stats: *mut TplDepStats = (*tpl_frame).tpl_stats_ptr;
    let mi_wide: i32 = mi_size_wide[bsize as usize] as i32;
    let mi_high: i32 = mi_size_high[bsize as usize] as i32;
    let tpl_stride: i32 = (*tpl_frame).stride;
    let mut intra_cost_base: f64 = 0 as f64;
    let mut mc_dep_cost_base: f64 = 0 as f64;
    let mut cbcmp_base: f64 = 0 as f64;
    let step: i32 = 1 << (*tpl_data).tpl_stats_block_mis_log2 as i32;
    let mut row: i32 = mi_row;
    while row < mi_row + mi_high {
        let mut col: i32 = mi_col;
        while col < mi_col + mi_wide {
            if !(row >= (*cm).mi_params.mi_rows || col >= (*cm).mi_params.mi_cols) {
                let this_stats: *mut TplDepStats =
                    &raw mut *tpl_stats.offset((av1_tpl_ptr_pos
                        as unsafe extern "C-unwind" fn(i32, i32, i32, u8) -> i32)(
                        row,
                        col,
                        tpl_stride,
                        (*tpl_data).tpl_stats_block_mis_log2,
                    ) as isize) as *mut TplDepStats;
                let cbcmp: f64 = (*this_stats).srcrf_dist as f64;
                let mc_dep_delta: i64 = ((*this_stats).mc_dep_rate
                    * (*tpl_frame).base_rdmult as i64
                    + (1 << 9 >> 1) as i64
                    >> 9)
                    + (*this_stats).mc_dep_dist * (1 << RDDIV_BITS) as i64;
                let dist_scaled: f64 = ((*this_stats).recrf_dist << RDDIV_BITS) as f64;
                intra_cost_base += log(dist_scaled) * cbcmp;
                mc_dep_cost_base += log(3 as f64 * dist_scaled + mc_dep_delta as f64) * cbcmp;
                cbcmp_base += cbcmp;
            }
            col += step;
        }
        row += step;
    }
    if cbcmp_base == 0 as f64 {
        return deltaq_rdmult;
    }
    let rk: f64 = exp((intra_cost_base - mc_dep_cost_base) / cbcmp_base);
    deltaq_rdmult = (deltaq_rdmult as f64 * (rk / (*x).rb)) as i32;
    return if deltaq_rdmult > 1 { deltaq_rdmult } else { 1 };
}
#[inline]
unsafe extern "C-unwind" fn update_filter_type_count(
    counts: *mut FRAME_COUNTS,
    xd: *const MACROBLOCKD,
    mbmi: *const MB_MODE_INFO,
) {
    let mut dir: i32 = 0;
    dir = 0;
    while dir < 2 {
        let ctx: i32 = av1_get_pred_context_switchable_interp(xd, dir) as i32;
        let filter: InterpFilter = av1_extract_interp_filter((*mbmi).interp_filters, dir);
        if cfg!(debug_assertions) as i32 != 0 && !((filter as i32) < SWITCHABLE_FILTERS as i32) {
            crate::platform::ferrisma_assert_fail(
                b"filter < SWITCHABLE_FILTERS\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/encodeframe_utils.c\0" as *const u8
                    as *const core::ffi::c_char,
                156 as u32,
                (::core::mem::transmute::<[u8; 25], [core::ffi::c_char; 25]>(
                    *b"update_filter_type_count\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        (*counts).switchable_interp[ctx as usize][filter as usize] =
            ((*counts).switchable_interp[ctx as usize][filter as usize]).wrapping_add(1);
        dir += 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn copy_mbmi_ext_frame_to_mbmi_ext(
    mbmi_ext: *mut MB_MODE_INFO_EXT,
    mbmi_ext_best: *const MB_MODE_INFO_EXT_FRAME,
    ref_frame_type: u8,
) {
    memcpy(
        ((*mbmi_ext).ref_mv_stack[ref_frame_type as usize]).as_mut_ptr() as *mut core::ffi::c_void,
        ((*mbmi_ext_best).ref_mv_stack).as_ptr() as *const core::ffi::c_void,
        ::core::mem::size_of::<[CANDIDATE_MV; 4]>() as usize,
    );
    memcpy(
        ((*mbmi_ext).weight[ref_frame_type as usize]).as_mut_ptr() as *mut core::ffi::c_void,
        ((*mbmi_ext_best).weight).as_ptr() as *const core::ffi::c_void,
        ::core::mem::size_of::<[u16; 4]>() as usize,
    );
    (*mbmi_ext).mode_context[ref_frame_type as usize] = (*mbmi_ext_best).mode_context;
    (*mbmi_ext).ref_mv_count[ref_frame_type as usize] = (*mbmi_ext_best).ref_mv_count;
    memcpy(
        ((*mbmi_ext).global_mvs).as_mut_ptr() as *mut core::ffi::c_void,
        ((*mbmi_ext_best).global_mvs).as_ptr() as *const core::ffi::c_void,
        ::core::mem::size_of::<[int_mv; 8]>() as usize,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_update_state")]
pub unsafe extern "C-unwind" fn av1_update_state(
    cpi: *const AV1_COMP,
    td: *mut ThreadData,
    ctx: *const PICK_MODE_CONTEXT,
    mi_row: i32,
    mi_col: i32,
    bsize: BLOCK_SIZE,
    dry_run: RUN_TYPE,
) {
    let mut i: i32 = 0;
    let mut x_idx: i32 = 0;
    let mut y: i32 = 0;
    let cm: *const AV1_COMMON = &(*cpi).common;
    let mi_params: *const CommonModeInfoParams = &(*cm).mi_params;
    let num_planes: i32 = av1_num_planes(cm) as i32;
    let x: *mut MACROBLOCK = &raw mut (*td).mb;
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let p: *mut macroblock_plane = ((*x).plane).as_mut_ptr();
    let pd: *mut macroblockd_plane = ((*xd).plane).as_mut_ptr();
    let mi: *const MB_MODE_INFO = &(*ctx).mic;
    if ctx.is_null() {
        aom_internal_error(
            (*cm).error,
            AOM_CODEC_ERROR,
            b"ctx is NULL in av1_update_state: %d %d %d %d %d %d \n\0" as *const u8
                as *const core::ffi::c_char,
            (*cm).current_frame.frame_type as i32,
            (*cm).width,
            (*cm).height,
            mi_col,
            mi_row,
            bsize as i32,
        );
    }
    if mi.is_null() {
        aom_internal_error(
            (*cm).error,
            AOM_CODEC_ERROR,
            b"mi is NULL in av1_update_state: %d %d %d %d %d %d \n\0" as *const u8
                as *const core::ffi::c_char,
            (*cm).current_frame.frame_type as i32,
            (*cm).width,
            (*cm).height,
            mi_col,
            mi_row,
            bsize as i32,
        );
    }
    let mi_addr: *mut MB_MODE_INFO = *((*xd).mi).offset(0);
    let seg: *const segmentation = &(*cm).seg;
    if cfg!(debug_assertions) as i32 != 0 && !((bsize as i32) < BLOCK_SIZES_ALL as i32) {
        crate::platform::ferrisma_assert_fail(
            b"bsize < BLOCK_SIZES_ALL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encodeframe_utils.c\0" as *const u8
                as *const core::ffi::c_char,
            202 as u32,
            (::core::mem::transmute::<[u8; 17], [core::ffi::c_char; 17]>(*b"av1_update_state\0"))
                .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !((*mi).bsize as i32 == bsize as i32) {
        crate::platform::ferrisma_assert_fail(
            b"mi->bsize == bsize\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encodeframe_utils.c\0" as *const u8
                as *const core::ffi::c_char,
            203 as u32,
            (::core::mem::transmute::<[u8; 17], [core::ffi::c_char; 17]>(*b"av1_update_state\0"))
                .as_ptr(),
        );
    } else {
    };
    let bw: i32 = mi_size_wide[bsize as usize] as i32;
    let bh: i32 = mi_size_high[bsize as usize] as i32;
    let mis: i32 = (*mi_params).mi_stride;
    let mi_width: i32 = mi_size_wide[bsize as usize] as i32;
    let mi_height: i32 = mi_size_high[bsize as usize] as i32;
    let txfm_info: *mut TxfmSearchInfo = &raw mut (*x).txfm_search_info;
    *mi_addr = *mi;
    copy_mbmi_ext_frame_to_mbmi_ext(
        &raw mut (*x).mbmi_ext,
        &(*ctx).mbmi_ext_best,
        av1_ref_frame_type(((*ctx).mic.ref_frame).as_ptr()) as u8,
    );
    (*txfm_info).skip_txfm = (*ctx).rd_stats.skip_txfm;
    (*xd).tx_type_map = (*ctx).tx_type_map;
    (*xd).tx_type_map_stride = mi_size_wide[bsize as usize] as i32;
    if dry_run == 0 {
        let grid_idx: i32 = get_mi_grid_idx(mi_params, mi_row, mi_col) as i32;
        let tx_type_map: *mut u8 = ((*mi_params).tx_type_map).offset(grid_idx as isize);
        let mi_stride: i32 = (*mi_params).mi_stride;
        let mut blk_row: i32 = 0;
        while blk_row < bh {
            memcpy(
                tx_type_map.offset((blk_row * mi_stride) as isize) as *mut core::ffi::c_void,
                ((*xd).tx_type_map).offset((blk_row * (*xd).tx_type_map_stride) as isize)
                    as *const core::ffi::c_void,
                (bw as usize).wrapping_mul(::core::mem::size_of::<u8>() as usize),
            );
            blk_row += 1;
        }
        (*xd).tx_type_map = tx_type_map;
        (*xd).tx_type_map_stride = mi_stride;
    }
    if (*seg).enabled != 0 {
        if (*cpi).oxcf.q_cfg.aq_mode as i32 == COMPLEXITY_AQ as i32
            || (*cpi).roi.enabled as i32 != 0
        {
            let map: *const u8 = if (*seg).update_map as i32 != 0 {
                (*cpi).enc_seg.map
            } else {
                (*cm).last_frame_seg_map
            };
            (*mi_addr).set_segment_id(
                (if !map.is_null() {
                    get_segment_id(mi_params, map, bsize, mi_row, mi_col) as i32
                } else {
                    0
                }) as u8 as u8,
            );
        }
        if (*cpi).oxcf.q_cfg.aq_mode as i32 == CYCLIC_REFRESH_AQ as i32
            && (*cpi).roi.enabled == 0
            && (*mi_addr).segment_id() as i32 != AM_SEGMENT_ID_INACTIVE
            && (*cpi).rc.rtc_external_ratectrl == 0
        {
            av1_cyclic_refresh_update_segment(
                cpi as *const AV1_COMP,
                x,
                mi_row,
                mi_col,
                bsize,
                (*ctx).rd_stats.rate as i64,
                (*ctx).rd_stats.dist,
                (*txfm_info).skip_txfm as i32,
                dry_run,
            );
        }
        if (*mi_addr).uv_mode as i32 == UV_CFL_PRED as i32 && is_cfl_allowed(xd) == 0 {
            (*mi_addr).uv_mode = UV_DC_PRED as i32 as UV_PREDICTION_MODE;
        }
        if dry_run == 0 && (*mi_addr).skip_txfm == 0 {
            let mut cdf_num: i32 = 0;
            let spatial_pred: u8 = av1_get_spatial_seg_pred(
                cm,
                xd,
                &raw mut cdf_num,
                (*(*cpi).cyclic_refresh).skip_over4x4,
            ) as u8;
            let coded_id: u8 = av1_neg_interleave(
                (*mi_addr).segment_id() as i32,
                spatial_pred as i32,
                (*seg).last_active_segid + 1,
            ) as u8;
            let spatial_cost: i64 =
                (*x).mode_costs.spatial_pred_cost[cdf_num as usize][coded_id as usize] as i64;
            (*td).rd_counts.seg_tmp_pred_cost[0] =
                ((*td).rd_counts.seg_tmp_pred_cost[0]).wrapping_add(spatial_cost as u64);
            let pred_segment_id: i32 = if !((*cm).last_frame_seg_map).is_null() {
                get_segment_id(mi_params, (*cm).last_frame_seg_map, bsize, mi_row, mi_col) as i32
            } else {
                0
            };
            let use_tmp_pred: i32 = (pred_segment_id == (*mi_addr).segment_id() as i32) as i32;
            let tmp_pred_ctx: u8 = av1_get_pred_context_seg_id(xd) as u8;
            (*td).rd_counts.seg_tmp_pred_cost[1] = ((*td).rd_counts.seg_tmp_pred_cost[1])
                .wrapping_add(
                    (*x).mode_costs.tmp_pred_cost[tmp_pred_ctx as usize][use_tmp_pred as usize]
                        as u64,
                );
            if use_tmp_pred == 0 {
                (*td).rd_counts.seg_tmp_pred_cost[1] =
                    ((*td).rd_counts.seg_tmp_pred_cost[1]).wrapping_add(spatial_cost as u64);
            }
        }
    }
    if dry_run == 0 && frame_is_intra_only(cm) == 0 {
        let mv: MV = (*mi).mv[0].as_mv;
        if is_inter_block(mi) != 0
            && (*mi).ref_frame[0] as i32 == LAST_FRAME as i32
            && abs(mv.row as i32) < 8
            && abs(mv.col as i32) < 8
        {
            let ymis: i32 = if (*cm).mi_params.mi_rows - mi_row < bh {
                (*cm).mi_params.mi_rows - mi_row
            } else {
                bh
            };
            let mut mi_y: i32 = 0;
            while mi_y < ymis {
                (*x).cnt_zeromv += bw << 1;
                mi_y += 2;
            }
        }
    }
    i = 0;
    while i < num_planes {
        let fresh3 = &raw mut (*p.offset(i as isize)).coeff;
        *fresh3 = (*ctx).coeff[i as usize];
        let fresh4 = &raw mut (*p.offset(i as isize)).qcoeff;
        *fresh4 = (*ctx).qcoeff[i as usize];
        let fresh5 = &raw mut (*p.offset(i as isize)).dqcoeff;
        *fresh5 = (*ctx).dqcoeff[i as usize];
        let fresh6 = &raw mut (*p.offset(i as isize)).eobs;
        *fresh6 = (*ctx).eobs[i as usize];
        let fresh7 = &raw mut (*p.offset(i as isize)).txb_entropy_ctx;
        *fresh7 = (*ctx).txb_entropy_ctx[i as usize];
        i += 1;
    }
    i = 0;
    while i < 2 {
        let fresh8 = &raw mut (*pd.offset(i as isize)).color_index_map;
        *fresh8 = (*ctx).color_index_map[i as usize];
        i += 1;
    }
    let cols: i32 = if ((*xd).mb_to_right_edge >> 3 + 2) + mi_width < mi_width {
        ((*xd).mb_to_right_edge >> 3 + 2) + mi_width
    } else {
        mi_width
    };
    let rows: i32 = if ((*xd).mb_to_bottom_edge >> 3 + 2) + mi_height < mi_height {
        ((*xd).mb_to_bottom_edge >> 3 + 2) + mi_height
    } else {
        mi_height
    };
    y = 0;
    while y < rows {
        x_idx = 0;
        while x_idx < cols {
            let fresh9 = &raw mut *((*xd).mi).offset((x_idx + y * mis) as isize);
            *fresh9 = mi_addr;
            x_idx += 1;
        }
        y += 1;
    }
    if (*cpi).oxcf.q_cfg.aq_mode as i32 != 0
        || (*cpi).roi.enabled as i32 != 0 && (*cpi).roi.delta_qp_enabled != 0
    {
        av1_init_plane_quantizers(cpi as *const AV1_COMP, x, (*mi_addr).segment_id() as i32, 0);
    }
    if dry_run != 0 {
        return;
    }
    if frame_is_intra_only(cm) == 0 {
        if is_inter_block(mi) != 0 && (*cm).features.interp_filter as i32 == SWITCHABLE as i32 {
            update_filter_type_count((*td).counts, xd, mi_addr);
        }
    }
    let x_mis: i32 = if bw < (*mi_params).mi_cols - mi_col {
        bw
    } else {
        (*mi_params).mi_cols - mi_col
    };
    let y_mis: i32 = if bh < (*mi_params).mi_rows - mi_row {
        bh
    } else {
        (*mi_params).mi_rows - mi_row
    };
    if (*(*cm).seq_params).order_hint_info.enable_ref_frame_mvs != 0 {
        av1_copy_frame_mvs(cm, mi, mi_row, mi_col, x_mis, y_mis);
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_update_inter_mode_stats"
)]
pub unsafe extern "C-unwind" fn av1_update_inter_mode_stats(
    fc: *mut FRAME_CONTEXT,
    counts: *mut FRAME_COUNTS,
    mode: PREDICTION_MODE,
    mode_context: i16,
) {
    let mut mode_ctx: i16 = (mode_context as i32 & NEWMV_CTX_MASK) as i16;
    if mode as i32 == NEWMV as i32 {
        update_cdf(
            ((*fc).newmv_cdf[mode_ctx as usize]).as_mut_ptr(),
            0 as i8,
            2,
        );
        return;
    }
    update_cdf(
        ((*fc).newmv_cdf[mode_ctx as usize]).as_mut_ptr(),
        1 as i8,
        2,
    );
    mode_ctx = (mode_context as i32 >> GLOBALMV_OFFSET & GLOBALMV_CTX_MASK) as i16;
    if mode as i32 == GLOBALMV as i32 {
        update_cdf(
            ((*fc).zeromv_cdf[mode_ctx as usize]).as_mut_ptr(),
            0 as i8,
            2,
        );
        return;
    }
    update_cdf(
        ((*fc).zeromv_cdf[mode_ctx as usize]).as_mut_ptr(),
        1 as i8,
        2,
    );
    mode_ctx = (mode_context as i32 >> REFMV_OFFSET & REFMV_CTX_MASK) as i16;
    update_cdf(
        ((*fc).refmv_cdf[mode_ctx as usize]).as_mut_ptr(),
        (mode as i32 != NEARESTMV as i32) as i32 as i8,
        2,
    );
}
unsafe extern "C-unwind" fn update_palette_cdf(
    xd: *mut MACROBLOCKD,
    mbmi: *const MB_MODE_INFO,
    counts: *mut FRAME_COUNTS,
) {
    let fc: *mut FRAME_CONTEXT = (*xd).tile_ctx;
    let bsize: BLOCK_SIZE = (*mbmi).bsize;
    let pmi: *const PALETTE_MODE_INFO = &(*mbmi).palette_mode_info;
    let palette_bsize_ctx: i32 = av1_get_palette_bsize_ctx(bsize) as i32;
    if (*mbmi).mode as i32 == DC_PRED as i32 {
        let n: i32 = (*pmi).palette_size[0] as i32;
        let palette_mode_ctx: i32 = av1_get_palette_mode_ctx(xd) as i32;
        update_cdf(
            ((*fc).palette_y_mode_cdf[palette_bsize_ctx as usize][palette_mode_ctx as usize])
                .as_mut_ptr(),
            (n > 0) as i32 as i8,
            2,
        );
        if n > 0 {
            update_cdf(
                ((*fc).palette_y_size_cdf[palette_bsize_ctx as usize]).as_mut_ptr(),
                (n - PALETTE_MIN_SIZE) as i8,
                PALETTE_SIZES as i32,
            );
        }
    }
    if (*mbmi).uv_mode as i32 == UV_DC_PRED as i32 {
        let n_0: i32 = (*pmi).palette_size[1] as i32;
        let palette_uv_mode_ctx: i32 = ((*pmi).palette_size[0] as i32 > 0) as i32;
        update_cdf(
            ((*fc).palette_uv_mode_cdf[palette_uv_mode_ctx as usize]).as_mut_ptr(),
            (n_0 > 0) as i32 as i8,
            2,
        );
        if n_0 > 0 {
            update_cdf(
                ((*fc).palette_uv_size_cdf[palette_bsize_ctx as usize]).as_mut_ptr(),
                (n_0 - PALETTE_MIN_SIZE) as i8,
                PALETTE_SIZES as i32,
            );
        }
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_sum_intra_stats")]
pub unsafe extern "C-unwind" fn av1_sum_intra_stats(
    cm: *const AV1_COMMON,
    counts: *mut FRAME_COUNTS,
    xd: *mut MACROBLOCKD,
    mbmi: *const MB_MODE_INFO,
    above_mi: *const MB_MODE_INFO,
    left_mi: *const MB_MODE_INFO,
    intraonly: i32,
) {
    let fc: *mut FRAME_CONTEXT = (*xd).tile_ctx;
    let y_mode: PREDICTION_MODE = (*mbmi).mode;
    let bsize: BLOCK_SIZE = (*mbmi).bsize;
    if intraonly != 0 {
        update_cdf(
            get_y_mode_cdf(fc, above_mi, left_mi),
            y_mode as i8,
            INTRA_MODES as i32,
        );
    } else {
        update_cdf(
            ((*fc).y_mode_cdf[size_group_lookup[bsize as usize] as usize]).as_mut_ptr(),
            y_mode as i8,
            INTRA_MODES as i32,
        );
    }
    if av1_filter_intra_allowed(cm, mbmi) != 0 {
        let use_filter_intra_mode: i32 = (*mbmi).filter_intra_mode_info.use_filter_intra as i32;
        update_cdf(
            ((*fc).filter_intra_cdfs[(*mbmi).bsize as usize]).as_mut_ptr(),
            use_filter_intra_mode as i8,
            2,
        );
        if use_filter_intra_mode != 0 {
            update_cdf(
                ((*fc).filter_intra_mode_cdf).as_mut_ptr(),
                (*mbmi).filter_intra_mode_info.filter_intra_mode as i8,
                FILTER_INTRA_MODES as i32,
            );
        }
    }
    if av1_is_directional_mode((*mbmi).mode) != 0 && av1_use_angle_delta(bsize) != 0 {
        update_cdf(
            ((*fc).angle_delta_cdf[((*mbmi).mode as i32 - V_PRED as i32) as usize]).as_mut_ptr(),
            ((*mbmi).angle_delta[PLANE_TYPE_Y as i32 as usize] as i32 + MAX_ANGLE_DELTA) as i8,
            2 * MAX_ANGLE_DELTA + 1,
        );
    }
    if !(*xd).is_chroma_ref {
        return;
    }
    let uv_mode: UV_PREDICTION_MODE = (*mbmi).uv_mode;
    let cfl_allowed: CFL_ALLOWED_TYPE = is_cfl_allowed(xd) as CFL_ALLOWED_TYPE;
    update_cdf(
        ((*fc).uv_mode_cdf[cfl_allowed as usize][y_mode as usize]).as_mut_ptr(),
        uv_mode as i8,
        UV_INTRA_MODES as i32 - (cfl_allowed == 0) as i32,
    );
    if uv_mode as i32 == UV_CFL_PRED as i32 {
        let joint_sign: i8 = (*mbmi).cfl_alpha_signs;
        let idx: u8 = (*mbmi).cfl_alpha_idx;
        update_cdf(
            ((*fc).cfl_sign_cdf).as_mut_ptr(),
            joint_sign,
            CFL_SIGNS as i32 * CFL_SIGNS as i32 - 1,
        );
        if (joint_sign as i32 + 1) * 11 >> 5 != CFL_SIGN_ZERO as i32 {
            let cdf_u: *mut aom_cdf_prob = ((*fc).cfl_alpha_cdf
                [(joint_sign as i32 + 1 - CFL_SIGNS as i32) as usize])
                .as_mut_ptr();
            update_cdf(
                cdf_u,
                (idx as i32 >> CFL_ALPHABET_SIZE_LOG2) as i8,
                CFL_ALPHABET_SIZE,
            );
        }
        if joint_sign as i32 + 1 - CFL_SIGNS as i32 * ((joint_sign as i32 + 1) * 11 >> 5)
            != CFL_SIGN_ZERO as i32
        {
            let cdf_v: *mut aom_cdf_prob = ((*fc).cfl_alpha_cdf[((joint_sign as i32 + 1
                - CFL_SIGNS as i32 * ((joint_sign as i32 + 1) * 11 >> 5))
                * CFL_SIGNS as i32
                + ((joint_sign as i32 + 1) * 11 >> 5)
                - CFL_SIGNS as i32)
                as usize])
                .as_mut_ptr();
            update_cdf(
                cdf_v,
                (idx as i32 & CFL_ALPHABET_SIZE - 1) as i8,
                CFL_ALPHABET_SIZE,
            );
        }
    }
    let intra_mode: PREDICTION_MODE = get_uv_mode(uv_mode) as PREDICTION_MODE;
    if av1_is_directional_mode(intra_mode) != 0 && av1_use_angle_delta(bsize) != 0 {
        update_cdf(
            ((*fc).angle_delta_cdf[(intra_mode as i32 - V_PRED as i32) as usize]).as_mut_ptr(),
            ((*mbmi).angle_delta[PLANE_TYPE_UV as i32 as usize] as i32 + MAX_ANGLE_DELTA) as i8,
            2 * MAX_ANGLE_DELTA + 1,
        );
    }
    if av1_allow_palette((*cm).features.allow_screen_content_tools as i32, bsize) != 0 {
        update_palette_cdf(xd, mbmi, counts);
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_restore_context")]
pub unsafe extern "C-unwind" fn av1_restore_context(
    x: *mut MACROBLOCK,
    ctx: *const RD_SEARCH_MACROBLOCK_CONTEXT,
    mi_row: i32,
    mi_col: i32,
    bsize: BLOCK_SIZE,
    num_planes: i32,
) {
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let mut p: i32 = 0;
    let num_4x4_blocks_wide: i32 = mi_size_wide[bsize as usize] as i32;
    let num_4x4_blocks_high: i32 = mi_size_high[bsize as usize] as i32;
    let mi_width: i32 = mi_size_wide[bsize as usize] as i32;
    let mi_height: i32 = mi_size_high[bsize as usize] as i32;
    p = 0;
    while p < num_planes {
        let tx_col: i32 = mi_col;
        let tx_row: i32 = mi_row & MAX_MIB_MASK;
        memcpy(
            ((*xd).above_entropy_context[p as usize])
                .offset((tx_col >> (*xd).plane[p as usize].subsampling_x) as isize)
                as *mut core::ffi::c_void,
            ((*ctx).a)
                .as_ptr()
                .offset((num_4x4_blocks_wide * p) as isize) as *const core::ffi::c_void,
            (::core::mem::size_of::<ENTROPY_CONTEXT>() as usize)
                .wrapping_mul(num_4x4_blocks_wide as usize)
                >> (*xd).plane[p as usize].subsampling_x,
        );
        memcpy(
            ((*xd).left_entropy_context[p as usize])
                .as_mut_ptr()
                .offset((tx_row >> (*xd).plane[p as usize].subsampling_y) as isize)
                as *mut core::ffi::c_void,
            ((*ctx).l)
                .as_ptr()
                .offset((num_4x4_blocks_high * p) as isize) as *const core::ffi::c_void,
            (::core::mem::size_of::<ENTROPY_CONTEXT>() as usize)
                .wrapping_mul(num_4x4_blocks_high as usize)
                >> (*xd).plane[p as usize].subsampling_y,
        );
        p += 1;
    }
    memcpy(
        ((*xd).above_partition_context).offset(mi_col as isize) as *mut core::ffi::c_void,
        ((*ctx).sa).as_ptr() as *const core::ffi::c_void,
        (::core::mem::size_of::<PARTITION_CONTEXT>() as usize).wrapping_mul(mi_width as usize),
    );
    memcpy(
        ((*xd).left_partition_context)
            .as_mut_ptr()
            .offset((mi_row & MAX_MIB_MASK) as isize) as *mut core::ffi::c_void,
        ((*ctx).sl).as_ptr() as *const core::ffi::c_void,
        (::core::mem::size_of::<PARTITION_CONTEXT>() as usize).wrapping_mul(mi_height as usize),
    );
    (*xd).above_txfm_context = (*ctx).p_ta;
    (*xd).left_txfm_context = (*ctx).p_tl;
    memcpy(
        (*xd).above_txfm_context as *mut core::ffi::c_void,
        ((*ctx).ta).as_ptr() as *const core::ffi::c_void,
        (::core::mem::size_of::<TXFM_CONTEXT>() as usize).wrapping_mul(mi_width as usize),
    );
    memcpy(
        (*xd).left_txfm_context as *mut core::ffi::c_void,
        ((*ctx).tl).as_ptr() as *const core::ffi::c_void,
        (::core::mem::size_of::<TXFM_CONTEXT>() as usize).wrapping_mul(mi_height as usize),
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_save_context")]
pub unsafe extern "C-unwind" fn av1_save_context(
    x: *const MACROBLOCK,
    ctx: *mut RD_SEARCH_MACROBLOCK_CONTEXT,
    mi_row: i32,
    mi_col: i32,
    bsize: BLOCK_SIZE,
    num_planes: i32,
) {
    let xd: *const MACROBLOCKD = &(*x).e_mbd;
    let mut p: i32 = 0;
    let mi_width: i32 = mi_size_wide[bsize as usize] as i32;
    let mi_height: i32 = mi_size_high[bsize as usize] as i32;
    p = 0;
    while p < num_planes {
        let tx_col: i32 = mi_col;
        let tx_row: i32 = mi_row & MAX_MIB_MASK;
        memcpy(
            ((*ctx).a).as_mut_ptr().offset((mi_width * p) as isize) as *mut core::ffi::c_void,
            ((*xd).above_entropy_context[p as usize])
                .offset((tx_col >> (*xd).plane[p as usize].subsampling_x) as isize)
                as *const core::ffi::c_void,
            (::core::mem::size_of::<ENTROPY_CONTEXT>() as usize).wrapping_mul(mi_width as usize)
                >> (*xd).plane[p as usize].subsampling_x,
        );
        memcpy(
            ((*ctx).l).as_mut_ptr().offset((mi_height * p) as isize) as *mut core::ffi::c_void,
            ((*xd).left_entropy_context[p as usize])
                .as_ptr()
                .offset((tx_row >> (*xd).plane[p as usize].subsampling_y) as isize)
                as *const core::ffi::c_void,
            (::core::mem::size_of::<ENTROPY_CONTEXT>() as usize).wrapping_mul(mi_height as usize)
                >> (*xd).plane[p as usize].subsampling_y,
        );
        p += 1;
    }
    memcpy(
        ((*ctx).sa).as_mut_ptr() as *mut core::ffi::c_void,
        ((*xd).above_partition_context).offset(mi_col as isize) as *const core::ffi::c_void,
        (::core::mem::size_of::<PARTITION_CONTEXT>() as usize).wrapping_mul(mi_width as usize),
    );
    memcpy(
        ((*ctx).sl).as_mut_ptr() as *mut core::ffi::c_void,
        ((*xd).left_partition_context)
            .as_ptr()
            .offset((mi_row & MAX_MIB_MASK) as isize) as *const core::ffi::c_void,
        (::core::mem::size_of::<PARTITION_CONTEXT>() as usize).wrapping_mul(mi_height as usize),
    );
    memcpy(
        ((*ctx).ta).as_mut_ptr() as *mut core::ffi::c_void,
        (*xd).above_txfm_context as *const core::ffi::c_void,
        (::core::mem::size_of::<TXFM_CONTEXT>() as usize).wrapping_mul(mi_width as usize),
    );
    memcpy(
        ((*ctx).tl).as_mut_ptr() as *mut core::ffi::c_void,
        (*xd).left_txfm_context as *const core::ffi::c_void,
        (::core::mem::size_of::<TXFM_CONTEXT>() as usize).wrapping_mul(mi_height as usize),
    );
    (*ctx).p_ta = (*xd).above_txfm_context;
    (*ctx).p_tl = (*xd).left_txfm_context;
}
unsafe extern "C-unwind" fn set_partial_sb_partition(
    cm: *const AV1_COMMON,
    mi: *mut MB_MODE_INFO,
    bh_in: i32,
    bw_in: i32,
    mi_rows_remaining: i32,
    mi_cols_remaining: i32,
    bsize: BLOCK_SIZE,
    mib: *mut *mut MB_MODE_INFO,
) {
    let mut bh: i32 = bh_in;
    let mut r: i32 = 0;
    let mut c: i32 = 0;
    r = 0;
    while r < (*(*cm).seq_params).mib_size {
        let mut bw: i32 = bw_in;
        c = 0;
        while c < (*(*cm).seq_params).mib_size {
            let grid_index: i32 = get_mi_grid_idx(&(*cm).mi_params, r, c) as i32;
            let mi_index: i32 = get_alloc_mi_idx(&(*cm).mi_params, r, c) as i32;
            let fresh11 = &raw mut *mib.offset(grid_index as isize);
            *fresh11 = mi.offset(mi_index as isize);
            (**mib.offset(grid_index as isize)).bsize = find_partition_size(
                bsize,
                mi_rows_remaining - r,
                mi_cols_remaining - c,
                &raw mut bh,
                &raw mut bw,
            );
            c += bw;
        }
        r += bh;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_set_fixed_partitioning"
)]
pub unsafe extern "C-unwind" fn av1_set_fixed_partitioning(
    cpi: *mut AV1_COMP,
    tile: *const TileInfo,
    mib: *mut *mut MB_MODE_INFO,
    mi_row: i32,
    mi_col: i32,
    bsize: BLOCK_SIZE,
) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let mi_params: *const CommonModeInfoParams = &raw mut (*cm).mi_params;
    let mi_rows_remaining: i32 = (*tile).mi_row_end - mi_row;
    let mi_cols_remaining: i32 = (*tile).mi_col_end - mi_col;
    let mi_upper_left: *mut MB_MODE_INFO =
        ((*mi_params).mi_alloc).offset(get_alloc_mi_idx(mi_params, mi_row, mi_col) as isize);
    let bh: i32 = mi_size_high[bsize as usize] as i32;
    let bw: i32 = mi_size_wide[bsize as usize] as i32;
    if cfg!(debug_assertions) as i32 != 0 && !(bsize as i32 >= (*mi_params).mi_alloc_bsize as i32) {
        crate::platform::ferrisma_assert_fail(
            b"bsize >= mi_params->mi_alloc_bsize && \"Attempted to use bsize < mi_params->mi_alloc_bsize\"\0"
                as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encodeframe_utils.c\0" as *const u8
                as *const core::ffi::c_char,
            648 as u32,
            (::core::mem::transmute::<
                [u8; 27],
                [core::ffi::c_char; 27],
            >(*b"av1_set_fixed_partitioning\0"))
                .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(mi_rows_remaining > 0 && mi_cols_remaining > 0) {
        crate::platform::ferrisma_assert_fail(
            b"(mi_rows_remaining > 0) && (mi_cols_remaining > 0)\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encodeframe_utils.c\0" as *const u8
                as *const core::ffi::c_char,
            649 as u32,
            (::core::mem::transmute::<[u8; 27], [core::ffi::c_char; 27]>(
                *b"av1_set_fixed_partitioning\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if mi_cols_remaining >= (*(*cm).seq_params).mib_size
        && mi_rows_remaining >= (*(*cm).seq_params).mib_size
    {
        let mut block_row: i32 = 0;
        while block_row < (*(*cm).seq_params).mib_size {
            let mut block_col: i32 = 0;
            while block_col < (*(*cm).seq_params).mib_size {
                let grid_index: i32 = get_mi_grid_idx(mi_params, block_row, block_col) as i32;
                let mi_index: i32 = get_alloc_mi_idx(mi_params, block_row, block_col) as i32;
                let fresh10 = &raw mut *mib.offset(grid_index as isize);
                *fresh10 = mi_upper_left.offset(mi_index as isize);
                (**mib.offset(grid_index as isize)).bsize = bsize;
                block_col += bw;
            }
            block_row += bh;
        }
    } else {
        set_partial_sb_partition(
            cm,
            mi_upper_left,
            bh,
            bw,
            mi_rows_remaining,
            mi_cols_remaining,
            bsize,
            mib,
        );
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_is_leaf_split_partition"
)]
pub unsafe extern "C-unwind" fn av1_is_leaf_split_partition(
    cm: *mut AV1_COMMON,
    mi_row: i32,
    mi_col: i32,
    bsize: BLOCK_SIZE,
) -> i32 {
    let bs: i32 = mi_size_wide[bsize as usize] as i32;
    let hbs: i32 = bs / 2;
    if cfg!(debug_assertions) as i32 != 0 && !(bsize as i32 >= BLOCK_8X8 as i32) {
        crate::platform::ferrisma_assert_fail(
            b"bsize >= BLOCK_8X8\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encodeframe_utils.c\0" as *const u8
                as *const core::ffi::c_char,
            675 as u32,
            (::core::mem::transmute::<[u8; 28], [core::ffi::c_char; 28]>(
                *b"av1_is_leaf_split_partition\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let subsize: BLOCK_SIZE =
        get_partition_subsize(bsize, PARTITION_SPLIT as i32 as PARTITION_TYPE) as BLOCK_SIZE;
    let mut i: i32 = 0;
    while i < 4 {
        let x_idx: i32 = (i & 1) * hbs;
        let y_idx: i32 = (i >> 1) * hbs;
        if mi_row + y_idx >= (*cm).mi_params.mi_rows || mi_col + x_idx >= (*cm).mi_params.mi_cols {
            return 0;
        }
        if get_partition(cm, mi_row + y_idx, mi_col + x_idx, subsize) as i32
            != PARTITION_NONE as i32
            && subsize as i32 != BLOCK_8X8 as i32
        {
            return 0;
        }
        i += 1;
    }
    return 1;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_get_rdmult_delta")]
pub unsafe extern "C-unwind" fn av1_get_rdmult_delta(
    cpi: *mut AV1_COMP,
    bsize: BLOCK_SIZE,
    mi_row: i32,
    mi_col: i32,
    orig_rdmult: i32,
) -> i32 {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let gf_group: *const GF_GROUP = &raw mut (*(*cpi).ppi).gf_group;
    if cfg!(debug_assertions) as i32 != 0
        && !(!((*(*cpi).ppi).gf_group.size > 0)
            || ((*cpi).gf_frame_index as i32) < (*(*cpi).ppi).gf_group.size)
    {
        crate::platform::ferrisma_assert_fail(
            b"IMPLIES(cpi->ppi->gf_group.size > 0, cpi->gf_frame_index < cpi->ppi->gf_group.size)\0"
                as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encodeframe_utils.c\0" as *const u8
                as *const core::ffi::c_char,
            698 as u32,
            (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                *b"av1_get_rdmult_delta\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let tpl_idx: i32 = (*cpi).gf_frame_index as i32;
    let tpl_data: *mut TplParams = &raw mut (*(*cpi).ppi).tpl_data;
    let block_mis_log2: u8 = (*tpl_data).tpl_stats_block_mis_log2;
    let mut intra_cost: i64 = 0 as i64;
    let mut mc_dep_cost: i64 = 0 as i64;
    let mi_wide: i32 = mi_size_wide[bsize as usize] as i32;
    let mi_high: i32 = mi_size_high[bsize as usize] as i32;
    let tpl_frame: *mut TplDepFrame =
        &raw mut *((*tpl_data).tpl_frame).offset(tpl_idx as isize) as *mut TplDepFrame;
    let tpl_stats: *mut TplDepStats = (*tpl_frame).tpl_stats_ptr;
    let tpl_stride: i32 = (*tpl_frame).stride;
    if av1_tpl_stats_ready(
        &raw mut (*(*cpi).ppi).tpl_data,
        (*cpi).gf_frame_index as i32,
    ) == 0
    {
        return orig_rdmult;
    }
    if is_frame_tpl_eligible(gf_group, (*cpi).gf_frame_index as u8) == 0 {
        return orig_rdmult;
    }
    #[cfg_attr(not(debug_assertions), allow(unused_mut))]
    let mut mi_count: i32 = 0;
    let mi_col_sr: i32 =
        coded_to_superres_mi(mi_col, (*cm).superres_scale_denominator as i32) as i32;
    let mi_col_end_sr: i32 =
        coded_to_superres_mi(mi_col + mi_wide, (*cm).superres_scale_denominator as i32) as i32;
    let mi_cols_sr: i32 = av1_pixels_to_mi((*cm).superres_upscaled_width) as i32;
    let step: i32 = 1 << block_mis_log2 as i32;
    let row_step: i32 = step;
    let col_step_sr: i32 =
        coded_to_superres_mi(step, (*cm).superres_scale_denominator as i32) as i32;
    let mut row: i32 = mi_row;
    while row < mi_row + mi_high {
        let mut col: i32 = mi_col_sr;
        while col < mi_col_end_sr {
            if !(row >= (*cm).mi_params.mi_rows || col >= mi_cols_sr) {
                let this_stats: *mut TplDepStats =
                    &raw mut *tpl_stats.offset((av1_tpl_ptr_pos
                        as unsafe extern "C-unwind" fn(i32, i32, i32, u8) -> i32)(
                        row,
                        col,
                        tpl_stride,
                        block_mis_log2,
                    ) as isize) as *mut TplDepStats;
                let mc_dep_delta: i64 = ((*this_stats).mc_dep_rate
                    * (*tpl_frame).base_rdmult as i64
                    + (1 << 9 >> 1) as i64
                    >> 9)
                    + (*this_stats).mc_dep_dist * (1 << RDDIV_BITS) as i64;
                intra_cost += (*this_stats).recrf_dist << RDDIV_BITS;
                mc_dep_cost += ((*this_stats).recrf_dist << RDDIV_BITS) + mc_dep_delta;
                #[cfg(debug_assertions)]
                {
                    mi_count += 1;
                };
            }
            col += col_step_sr;
        }
        row += row_step;
    }
    if cfg!(debug_assertions) as i32 != 0 && !(mi_count <= (1 << 7) / 16 * ((1 << 7) / 16)) {
        crate::platform::ferrisma_assert_fail(
            b"mi_count <= MAX_TPL_BLK_IN_SB * MAX_TPL_BLK_IN_SB\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encodeframe_utils.c\0" as *const u8
                as *const core::ffi::c_char,
            745 as u32,
            (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                *b"av1_get_rdmult_delta\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let mut beta: f64 = 1.0f64;
    if mc_dep_cost > 0 as i64 && intra_cost > 0 as i64 {
        let r0: f64 = (*cpi).rd.r0;
        let rk: f64 = intra_cost as f64 / mc_dep_cost as f64;
        beta = r0 / rk;
    }
    let mut rdmult: i32 = av1_get_adaptive_rdmult(cpi, beta);
    rdmult = if rdmult < orig_rdmult * 3 / 2 {
        rdmult
    } else {
        orig_rdmult * 3 / 2
    };
    rdmult = if rdmult > orig_rdmult * 1 / 2 {
        rdmult
    } else {
        orig_rdmult * 1 / 2
    };
    rdmult = if 1 > rdmult { 1 } else { rdmult };
    return rdmult;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_active_h_edge")]
pub unsafe extern "C-unwind" fn av1_active_h_edge(
    cpi: *const AV1_COMP,
    mi_row: i32,
    mi_step: i32,
) -> i32 {
    let mut top_edge: i32 = 0;
    let mut bottom_edge: i32 = (*cpi).common.mi_params.mi_rows;
    let mut is_active_h_edge: i32 = 0;
    if is_stat_consumption_stage_twopass(cpi) != 0 {
        let cm: *const AV1_COMMON = &(*cpi).common;
        let this_frame_stats: *const FIRSTPASS_STATS = read_one_frame_stats(
            &raw mut (*(*cpi).ppi).twopass,
            (*cm).current_frame.display_order_hint as i32,
        ) as *const FIRSTPASS_STATS;
        if this_frame_stats.is_null() {
            return AOM_CODEC_ERROR as i32;
        }
        top_edge += ((*this_frame_stats).inactive_zone_rows * 4 as f64) as i32;
        bottom_edge -= ((*this_frame_stats).inactive_zone_rows * 4 as f64) as i32;
        bottom_edge = if top_edge > bottom_edge {
            top_edge
        } else {
            bottom_edge
        };
    }
    if top_edge >= mi_row && top_edge < mi_row + mi_step
        || bottom_edge >= mi_row && bottom_edge < mi_row + mi_step
    {
        is_active_h_edge = 1;
    }
    return is_active_h_edge;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_active_v_edge")]
pub unsafe extern "C-unwind" fn av1_active_v_edge(
    cpi: *const AV1_COMP,
    mi_col: i32,
    mi_step: i32,
) -> i32 {
    let mut left_edge: i32 = 0;
    let mut right_edge: i32 = (*cpi).common.mi_params.mi_cols;
    let mut is_active_v_edge: i32 = 0;
    if is_stat_consumption_stage_twopass(cpi) != 0 {
        let cm: *const AV1_COMMON = &(*cpi).common;
        let this_frame_stats: *const FIRSTPASS_STATS = read_one_frame_stats(
            &raw mut (*(*cpi).ppi).twopass,
            (*cm).current_frame.display_order_hint as i32,
        ) as *const FIRSTPASS_STATS;
        if this_frame_stats.is_null() {
            return AOM_CODEC_ERROR as i32;
        }
        left_edge += ((*this_frame_stats).inactive_zone_cols * 4 as f64) as i32;
        right_edge -= ((*this_frame_stats).inactive_zone_cols * 4 as f64) as i32;
        right_edge = if left_edge > right_edge {
            left_edge
        } else {
            right_edge
        };
    }
    if left_edge >= mi_col && left_edge < mi_col + mi_step
        || right_edge >= mi_col && right_edge < mi_col + mi_step
    {
        is_active_v_edge = 1;
    }
    return is_active_v_edge;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_get_tpl_stats_sb")]
pub unsafe extern "C-unwind" fn av1_get_tpl_stats_sb(
    cpi: *mut AV1_COMP,
    bsize: BLOCK_SIZE,
    mi_row: i32,
    mi_col: i32,
    sb_enc: *mut SuperBlockEnc,
) {
    (*sb_enc).tpl_data_count = 0;
    if !(*cpi).oxcf.algo_cfg.enable_tpl_model {
        return;
    }
    if (*cpi).common.current_frame.frame_type as i32 == KEY_FRAME as i32 {
        return;
    }
    let update_type: FRAME_UPDATE_TYPE = get_frame_update_type(
        &raw mut (*(*cpi).ppi).gf_group,
        (*cpi).gf_frame_index as i32,
    ) as FRAME_UPDATE_TYPE;
    if update_type as i32 == INTNL_OVERLAY_UPDATE as i32
        || update_type as i32 == OVERLAY_UPDATE as i32
    {
        return;
    }
    if cfg!(debug_assertions) as i32 != 0
        && !(!((*(*cpi).ppi).gf_group.size > 0)
            || ((*cpi).gf_frame_index as i32) < (*(*cpi).ppi).gf_group.size)
    {
        crate::platform::ferrisma_assert_fail(
            b"IMPLIES(cpi->ppi->gf_group.size > 0, cpi->gf_frame_index < cpi->ppi->gf_group.size)\0"
                as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encodeframe_utils.c\0" as *const u8
                as *const core::ffi::c_char,
            835 as u32,
            (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                *b"av1_get_tpl_stats_sb\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let gf_group_index: i32 = (*cpi).gf_frame_index as i32;
    let tpl_data: *mut TplParams = &raw mut (*(*cpi).ppi).tpl_data;
    if av1_tpl_stats_ready(tpl_data, gf_group_index) == 0 {
        return;
    }
    let mi_wide: i32 = mi_size_wide[bsize as usize] as i32;
    let mi_high: i32 = mi_size_high[bsize as usize] as i32;
    let tpl_frame: *mut TplDepFrame =
        &raw mut *((*tpl_data).tpl_frame).offset(gf_group_index as isize) as *mut TplDepFrame;
    let tpl_stats: *mut TplDepStats = (*tpl_frame).tpl_stats_ptr;
    let tpl_stride: i32 = (*tpl_frame).stride;
    #[cfg_attr(not(debug_assertions), allow(unused_mut))]
    let mut mi_count: i32 = 0;
    let mut count: i32 = 0;
    let mi_col_sr: i32 =
        coded_to_superres_mi(mi_col, (*cm).superres_scale_denominator as i32) as i32;
    let mi_col_end_sr: i32 =
        coded_to_superres_mi(mi_col + mi_wide, (*cm).superres_scale_denominator as i32) as i32;
    let mi_cols_sr: i32 = av1_pixels_to_mi((*cm).superres_upscaled_width) as i32;
    let tpl_bsize: BLOCK_SIZE =
        convert_length_to_bsize((*tpl_data).tpl_bsize_1d as i32) as BLOCK_SIZE;
    if cfg!(debug_assertions) as i32 != 0
        && !(mi_size_wide[tpl_bsize as usize] as i32 == mi_size_high[tpl_bsize as usize] as i32)
    {
        crate::platform::ferrisma_assert_fail(
            b"mi_size_wide[tpl_bsize] == mi_size_high[tpl_bsize]\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encodeframe_utils.c\0" as *const u8
                as *const core::ffi::c_char,
            861 as u32,
            (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                *b"av1_get_tpl_stats_sb\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let row_step: i32 = mi_size_high[tpl_bsize as usize] as i32;
    let col_step_sr: i32 = coded_to_superres_mi(
        mi_size_wide[tpl_bsize as usize] as i32,
        (*cm).superres_scale_denominator as i32,
    ) as i32;
    (*sb_enc).tpl_stride = (mi_col_end_sr - mi_col_sr) / col_step_sr;
    let mut row: i32 = mi_row;
    while row < mi_row + mi_high {
        let mut col: i32 = mi_col_sr;
        while col < mi_col_end_sr {
            if cfg!(debug_assertions) as i32 != 0 && !(count < (1 << 7) / 16 * ((1 << 7) / 16)) {
                crate::platform::ferrisma_assert_fail(
                    b"count < MAX_TPL_BLK_IN_SB * MAX_TPL_BLK_IN_SB\0" as *const u8
                        as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/encodeframe_utils.c\0" as *const u8
                        as *const core::ffi::c_char,
                    872 as u32,
                    (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                        *b"av1_get_tpl_stats_sb\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            if row >= (*cm).mi_params.mi_rows || col >= mi_cols_sr {
                (*sb_enc).tpl_inter_cost[count as usize] = i64::MAX as i64;
                (*sb_enc).tpl_intra_cost[count as usize] = i64::MAX as i64;
                let mut i: i32 = 0;
                while i < INTER_REFS_PER_FRAME as i32 {
                    (*sb_enc).tpl_mv[count as usize][i as usize].as_int = INVALID_MV as u32;
                    i += 1;
                }
                count += 1;
            } else {
                let this_stats: *mut TplDepStats =
                    &raw mut *tpl_stats.offset((av1_tpl_ptr_pos
                        as unsafe extern "C-unwind" fn(i32, i32, i32, u8) -> i32)(
                        row,
                        col,
                        tpl_stride,
                        (*tpl_data).tpl_stats_block_mis_log2,
                    ) as isize) as *mut TplDepStats;
                (*sb_enc).tpl_inter_cost[count as usize] =
                    ((*this_stats).inter_cost << TPL_DEP_COST_SCALE_LOG2) as i64;
                (*sb_enc).tpl_intra_cost[count as usize] =
                    ((*this_stats).intra_cost << TPL_DEP_COST_SCALE_LOG2) as i64;
                memcpy(
                    ((*sb_enc).tpl_mv[count as usize]).as_mut_ptr() as *mut core::ffi::c_void,
                    ((*this_stats).mv).as_mut_ptr() as *const core::ffi::c_void,
                    ::core::mem::size_of::<[int_mv; 7]>() as usize,
                );
                mi_count += 1;
                count += 1;
            }
            col += col_step_sr;
        }
        row += row_step;
    }
    if cfg!(debug_assertions) as i32 != 0 && !(mi_count <= (1 << 7) / 16 * ((1 << 7) / 16)) {
        crate::platform::ferrisma_assert_fail(
            b"mi_count <= MAX_TPL_BLK_IN_SB * MAX_TPL_BLK_IN_SB\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encodeframe_utils.c\0" as *const u8
                as *const core::ffi::c_char,
            896 as u32,
            (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                *b"av1_get_tpl_stats_sb\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    (*sb_enc).tpl_data_count = mi_count;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_get_q_for_deltaq_objective"
)]
pub unsafe extern "C-unwind" fn av1_get_q_for_deltaq_objective(
    cpi: *mut AV1_COMP,
    td: *mut ThreadData,
    delta_dist: *mut i64,
    bsize: BLOCK_SIZE,
    mi_row: i32,
    mi_col: i32,
) -> i32 {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    if cfg!(debug_assertions) as i32 != 0
        && !(!((*(*cpi).ppi).gf_group.size > 0)
            || ((*cpi).gf_frame_index as i32) < (*(*cpi).ppi).gf_group.size)
    {
        crate::platform::ferrisma_assert_fail(
            b"IMPLIES(cpi->ppi->gf_group.size > 0, cpi->gf_frame_index < cpi->ppi->gf_group.size)\0"
                as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encodeframe_utils.c\0" as *const u8
                as *const core::ffi::c_char,
            909 as u32,
            (::core::mem::transmute::<[u8; 31], [core::ffi::c_char; 31]>(
                *b"av1_get_q_for_deltaq_objective\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let tpl_idx: i32 = (*cpi).gf_frame_index as i32;
    let tpl_data: *mut TplParams = &raw mut (*(*cpi).ppi).tpl_data;
    let block_mis_log2: u8 = (*tpl_data).tpl_stats_block_mis_log2;
    let mut intra_cost: f64 = 0 as f64;
    let mut mc_dep_reg: f64 = 0 as f64;
    let mut mc_dep_cost: f64 = 0 as f64;
    let mut cbcmp_base: f64 = 1 as f64;
    let mut srcrf_dist: f64 = 0 as f64;
    let mut srcrf_sse: f64 = 0 as f64;
    let mut srcrf_rate: f64 = 0 as f64;
    let mi_wide: i32 = mi_size_wide[bsize as usize] as i32;
    let mi_high: i32 = mi_size_high[bsize as usize] as i32;
    let base_qindex: i32 = (*cm).quant_params.base_qindex;
    if tpl_idx >= MAX_TPL_FRAME_IDX {
        return base_qindex;
    }
    let tpl_frame: *mut TplDepFrame =
        &raw mut *((*tpl_data).tpl_frame).offset(tpl_idx as isize) as *mut TplDepFrame;
    let tpl_stats: *mut TplDepStats = (*tpl_frame).tpl_stats_ptr;
    let tpl_stride: i32 = (*tpl_frame).stride;
    if (*tpl_frame).is_valid == 0 {
        return base_qindex;
    }
    #[cfg_attr(not(debug_assertions), allow(unused_mut))]
    let mut mi_count: i32 = 0;
    let mi_col_sr: i32 =
        coded_to_superres_mi(mi_col, (*cm).superres_scale_denominator as i32) as i32;
    let mi_col_end_sr: i32 =
        coded_to_superres_mi(mi_col + mi_wide, (*cm).superres_scale_denominator as i32) as i32;
    let mi_cols_sr: i32 = av1_pixels_to_mi((*cm).superres_upscaled_width) as i32;
    let step: i32 = 1 << block_mis_log2 as i32;
    let row_step: i32 = step;
    let col_step_sr: i32 =
        coded_to_superres_mi(step, (*cm).superres_scale_denominator as i32) as i32;
    let mut row: i32 = mi_row;
    while row < mi_row + mi_high {
        let mut col: i32 = mi_col_sr;
        while col < mi_col_end_sr {
            if !(row >= (*cm).mi_params.mi_rows || col >= mi_cols_sr) {
                let this_stats: *mut TplDepStats =
                    &raw mut *tpl_stats.offset((av1_tpl_ptr_pos
                        as unsafe extern "C-unwind" fn(i32, i32, i32, u8) -> i32)(
                        row,
                        col,
                        tpl_stride,
                        block_mis_log2,
                    ) as isize) as *mut TplDepStats;
                let cbcmp: f64 = (*this_stats).srcrf_dist as f64;
                let mc_dep_delta: i64 = ((*this_stats).mc_dep_rate
                    * (*tpl_frame).base_rdmult as i64
                    + (1 << 9 >> 1) as i64
                    >> 9)
                    + (*this_stats).mc_dep_dist * (1 << RDDIV_BITS) as i64;
                let dist_scaled: f64 = ((*this_stats).recrf_dist << RDDIV_BITS) as f64;
                intra_cost += log(dist_scaled) * cbcmp;
                mc_dep_cost += log(dist_scaled + mc_dep_delta as f64) * cbcmp;
                mc_dep_reg += log(3 as f64 * dist_scaled + mc_dep_delta as f64) * cbcmp;
                srcrf_dist += ((*this_stats).srcrf_dist << RDDIV_BITS) as f64;
                srcrf_sse += ((*this_stats).srcrf_sse << RDDIV_BITS) as f64;
                srcrf_rate += ((*this_stats).srcrf_rate << TPL_DEP_COST_SCALE_LOG2) as f64;
                #[cfg(debug_assertions)]
                {
                    mi_count += 1;
                }
                cbcmp_base += cbcmp;
            }
            col += col_step_sr;
        }
        row += row_step;
    }
    if cfg!(debug_assertions) as i32 != 0 && !(mi_count <= (1 << 7) / 16 * ((1 << 7) / 16)) {
        crate::platform::ferrisma_assert_fail(
            b"mi_count <= MAX_TPL_BLK_IN_SB * MAX_TPL_BLK_IN_SB\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encodeframe_utils.c\0" as *const u8
                as *const core::ffi::c_char,
            965 as u32,
            (::core::mem::transmute::<[u8; 31], [core::ffi::c_char; 31]>(
                *b"av1_get_q_for_deltaq_objective\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let mut offset: i32 = 0;
    let mut beta: f64 = 1.0f64;
    let mut rk: f64 = 0.;
    if mc_dep_cost > 0 as f64 && intra_cost > 0 as f64 {
        let r0: f64 = (*cpi).rd.r0;
        rk = exp((intra_cost - mc_dep_cost) / cbcmp_base);
        (*td).mb.rb = exp((intra_cost - mc_dep_reg) / cbcmp_base);
        beta = r0 / rk;
        if cfg!(debug_assertions) as i32 != 0 && !(beta > 0.0f64) {
            crate::platform::ferrisma_assert_fail(
                b"beta > 0.0\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/encodeframe_utils.c\0" as *const u8
                    as *const core::ffi::c_char,
                975 as u32,
                (::core::mem::transmute::<[u8; 31], [core::ffi::c_char; 31]>(
                    *b"av1_get_q_for_deltaq_objective\0",
                ))
                .as_ptr(),
            );
        } else {
        };
    } else {
        return base_qindex;
    }
    offset = av1_get_deltaq_offset((*(*cm).seq_params).bit_depth, base_qindex, beta);
    let delta_q_info: *const DeltaQInfo = &raw mut (*cm).delta_q_info;
    offset = if offset < (*delta_q_info).delta_q_res * 9 - 1 {
        offset
    } else {
        (*delta_q_info).delta_q_res * 9 - 1
    };
    offset = if offset > -(*delta_q_info).delta_q_res * 9 + 1 {
        offset
    } else {
        -(*delta_q_info).delta_q_res * 9 + 1
    };
    let mut qindex: i32 = (*cm).quant_params.base_qindex + offset;
    qindex = if qindex < 255 { qindex } else { 255 };
    qindex = if qindex > 0 { qindex } else { 0 };
    let frm_qstep: i32 = av1_dc_quant_QTX(base_qindex, 0, (*(*cm).seq_params).bit_depth) as i32;
    let sbs_qstep: i32 =
        av1_dc_quant_QTX(base_qindex, offset, (*(*cm).seq_params).bit_depth) as i32;
    if !delta_dist.is_null() {
        let mut sbs_dist: f64 = srcrf_dist * pow(sbs_qstep as f64 / frm_qstep as f64, 2.0f64);
        let sbs_rate: f64 = srcrf_rate * (frm_qstep as f64 / sbs_qstep as f64);
        sbs_dist = if sbs_dist < srcrf_sse {
            sbs_dist
        } else {
            srcrf_sse
        };
        *delta_dist = ((sbs_dist - srcrf_dist) / rk) as i64;
        *delta_dist += ((4 * 256) as i64 * (*tpl_frame).base_rdmult as i64 + (1 << 9 >> 1) as i64
            >> 9)
            + (0 * (1 << RDDIV_BITS)) as i64;
        *delta_dist += ((sbs_rate - srcrf_rate) as i64 * (*tpl_frame).base_rdmult as i64
            + (1 << 9 >> 1) as i64
            >> 9)
            + (0 * (1 << RDDIV_BITS)) as i64;
    }
    return qindex;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_get_q_for_hdr")]
pub unsafe extern "C-unwind" fn av1_get_q_for_hdr(
    cpi: *mut AV1_COMP,
    x: *mut MACROBLOCK,
    bsize: BLOCK_SIZE,
    mi_row: i32,
    mi_col: i32,
) -> i32 {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    if cfg!(debug_assertions) as i32 != 0
        && !((*(*cm).seq_params).bit_depth as u32 == AOM_BITS_10 as i32 as u32)
    {
        crate::platform::ferrisma_assert_fail(
            b"cm->seq_params->bit_depth == AOM_BITS_10\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encodeframe_utils.c\0" as *const u8
                as *const core::ffi::c_char,
            1015 as u32,
            (::core::mem::transmute::<[u8; 18], [core::ffi::c_char; 18]>(*b"av1_get_q_for_hdr\0"))
                .as_ptr(),
        );
    } else {
    };
    return (*cm).quant_params.base_qindex;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_reset_simple_motion_tree_partition"
)]
pub unsafe extern "C-unwind" fn av1_reset_simple_motion_tree_partition(
    sms_tree: *mut SIMPLE_MOTION_DATA_TREE,
    bsize: BLOCK_SIZE,
) {
    if sms_tree.is_null() {
        return;
    }
    (*sms_tree).partitioning = PARTITION_NONE as i32 as PARTITION_TYPE;
    if bsize as i32 >= BLOCK_8X8 as i32 {
        let subsize: BLOCK_SIZE =
            get_partition_subsize(bsize, PARTITION_SPLIT as i32 as PARTITION_TYPE);
        let mut idx: i32 = 0;
        while idx < 4 {
            av1_reset_simple_motion_tree_partition((*sms_tree).split[idx as usize], subsize);
            idx += 1;
        }
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_update_picked_ref_frames_mask"
)]
pub unsafe extern "C-unwind" fn av1_update_picked_ref_frames_mask(
    x: *mut MACROBLOCK,
    ref_type: i32,
    bsize: BLOCK_SIZE,
    mib_size: i32,
    mi_row: i32,
    mi_col: i32,
) {
    if cfg!(debug_assertions) as i32 != 0
        && !(mi_size_wide[bsize as usize] as i32 == mi_size_high[bsize as usize] as i32)
    {
        crate::platform::ferrisma_assert_fail(
            b"mi_size_wide[bsize] == mi_size_high[bsize]\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encodeframe_utils.c\0" as *const u8
                as *const core::ffi::c_char,
            1063 as u32,
            (::core::mem::transmute::<[u8; 34], [core::ffi::c_char; 34]>(
                *b"av1_update_picked_ref_frames_mask\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let sb_size_mask: i32 = mib_size - 1;
    let mi_row_in_sb: i32 = mi_row & sb_size_mask;
    let mi_col_in_sb: i32 = mi_col & sb_size_mask;
    let mi_size: i32 = mi_size_wide[bsize as usize] as i32;
    let mut i: i32 = mi_row_in_sb;
    while i < mi_row_in_sb + mi_size {
        let mut j: i32 = mi_col_in_sb;
        while j < mi_col_in_sb + mi_size {
            (*x).picked_ref_frames_mask[(i * 32 + j) as usize] |= 1 << ref_type;
            j += 1;
        }
        i += 1;
    }
}
unsafe extern "C-unwind" fn avg_cdf_symbol(
    cdf_ptr_left: *mut aom_cdf_prob,
    cdf_ptr_tr: *mut aom_cdf_prob,
    num_cdfs: i32,
    cdf_stride: i32,
    nsymbs: i32,
    wt_left: i32,
    wt_tr: i32,
) {
    let mut i: i32 = 0;
    while i < num_cdfs {
        let mut j: i32 = 0;
        while j <= nsymbs {
            *cdf_ptr_left.offset((i * cdf_stride + j) as isize) =
                ((*cdf_ptr_left.offset((i * cdf_stride + j) as isize) as i32 * wt_left
                    + *cdf_ptr_tr.offset((i * cdf_stride + j) as isize) as i32 * wt_tr
                    + (wt_left + wt_tr) / 2)
                    / (wt_left + wt_tr)) as aom_cdf_prob;
            if cfg!(debug_assertions) as i32 != 0
                && !(*cdf_ptr_left.offset((i * cdf_stride + j) as isize) as i32 >= 0
                    && (*cdf_ptr_left.offset((i * cdf_stride + j) as isize) as i32) < 1 << 15)
            {
                crate::platform::ferrisma_assert_fail(
                    b"cdf_ptr_left[i * cdf_stride + j] >= 0 && cdf_ptr_left[i * cdf_stride + j] < CDF_PROB_TOP\0"
                        as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/encodeframe_utils.c\0" as *const u8
                        as *const core::ffi::c_char,
                    1086 as u32,
                    (::core::mem::transmute::<
                        [u8; 15],
                        [core::ffi::c_char; 15],
                    >(*b"avg_cdf_symbol\0"))
                        .as_ptr(),
                );
            } else {
            };
            j += 1;
        }
        i += 1;
    }
}
unsafe extern "C-unwind" fn avg_nmv(
    nmv_left: *mut nmv_context,
    nmv_tr: *mut nmv_context,
    wt_left: i32,
    wt_tr: i32,
) {
    let cdf_ptr_left: *mut aom_cdf_prob = ((*nmv_left).joints_cdf).as_mut_ptr();
    let cdf_ptr_tr: *mut aom_cdf_prob = ((*nmv_tr).joints_cdf).as_mut_ptr();
    let array_size: i32 = (::core::mem::size_of::<[aom_cdf_prob; 5]>() as i32 as usize)
        .wrapping_div(::core::mem::size_of::<aom_cdf_prob>() as usize)
        as i32;
    let num_cdfs: i32 = array_size / (4 + 1);
    avg_cdf_symbol(cdf_ptr_left, cdf_ptr_tr, num_cdfs, 4 + 1, 4, wt_left, wt_tr);
    let mut i: i32 = 0;
    while i < 2 {
        let cdf_ptr_left_0: *mut aom_cdf_prob =
            ((*nmv_left).comps[i as usize].classes_cdf).as_mut_ptr();
        let cdf_ptr_tr_0: *mut aom_cdf_prob =
            ((*nmv_tr).comps[i as usize].classes_cdf).as_mut_ptr();
        let array_size_0: i32 = (::core::mem::size_of::<[aom_cdf_prob; 12]>() as i32 as usize)
            .wrapping_div(::core::mem::size_of::<aom_cdf_prob>() as usize)
            as i32;
        let num_cdfs_0: i32 = array_size_0 / (11 + 1);
        avg_cdf_symbol(
            cdf_ptr_left_0,
            cdf_ptr_tr_0,
            num_cdfs_0,
            11 + 1,
            11,
            wt_left,
            wt_tr,
        );
        let cdf_ptr_left_1: *mut aom_cdf_prob =
            ((*nmv_left).comps[i as usize].class0_fp_cdf).as_mut_ptr() as *mut aom_cdf_prob;
        let cdf_ptr_tr_1: *mut aom_cdf_prob =
            ((*nmv_tr).comps[i as usize].class0_fp_cdf).as_mut_ptr() as *mut aom_cdf_prob;
        let array_size_1: i32 = (::core::mem::size_of::<[[aom_cdf_prob; 5]; 2]>() as i32 as usize)
            .wrapping_div(::core::mem::size_of::<aom_cdf_prob>() as usize)
            as i32;
        let num_cdfs_1: i32 = array_size_1 / (4 + 1);
        avg_cdf_symbol(
            cdf_ptr_left_1,
            cdf_ptr_tr_1,
            num_cdfs_1,
            4 + 1,
            4,
            wt_left,
            wt_tr,
        );
        let cdf_ptr_left_2: *mut aom_cdf_prob = ((*nmv_left).comps[i as usize].fp_cdf).as_mut_ptr();
        let cdf_ptr_tr_2: *mut aom_cdf_prob = ((*nmv_tr).comps[i as usize].fp_cdf).as_mut_ptr();
        let array_size_2: i32 = (::core::mem::size_of::<[aom_cdf_prob; 5]>() as i32 as usize)
            .wrapping_div(::core::mem::size_of::<aom_cdf_prob>() as usize)
            as i32;
        let num_cdfs_2: i32 = array_size_2 / (4 + 1);
        avg_cdf_symbol(
            cdf_ptr_left_2,
            cdf_ptr_tr_2,
            num_cdfs_2,
            4 + 1,
            4,
            wt_left,
            wt_tr,
        );
        let cdf_ptr_left_3: *mut aom_cdf_prob =
            ((*nmv_left).comps[i as usize].sign_cdf).as_mut_ptr();
        let cdf_ptr_tr_3: *mut aom_cdf_prob = ((*nmv_tr).comps[i as usize].sign_cdf).as_mut_ptr();
        let array_size_3: i32 = (::core::mem::size_of::<[aom_cdf_prob; 3]>() as i32 as usize)
            .wrapping_div(::core::mem::size_of::<aom_cdf_prob>() as usize)
            as i32;
        let num_cdfs_3: i32 = array_size_3 / (2 + 1);
        avg_cdf_symbol(
            cdf_ptr_left_3,
            cdf_ptr_tr_3,
            num_cdfs_3,
            2 + 1,
            2,
            wt_left,
            wt_tr,
        );
        let cdf_ptr_left_4: *mut aom_cdf_prob =
            ((*nmv_left).comps[i as usize].class0_hp_cdf).as_mut_ptr();
        let cdf_ptr_tr_4: *mut aom_cdf_prob =
            ((*nmv_tr).comps[i as usize].class0_hp_cdf).as_mut_ptr();
        let array_size_4: i32 = (::core::mem::size_of::<[aom_cdf_prob; 3]>() as i32 as usize)
            .wrapping_div(::core::mem::size_of::<aom_cdf_prob>() as usize)
            as i32;
        let num_cdfs_4: i32 = array_size_4 / (2 + 1);
        avg_cdf_symbol(
            cdf_ptr_left_4,
            cdf_ptr_tr_4,
            num_cdfs_4,
            2 + 1,
            2,
            wt_left,
            wt_tr,
        );
        let cdf_ptr_left_5: *mut aom_cdf_prob = ((*nmv_left).comps[i as usize].hp_cdf).as_mut_ptr();
        let cdf_ptr_tr_5: *mut aom_cdf_prob = ((*nmv_tr).comps[i as usize].hp_cdf).as_mut_ptr();
        let array_size_5: i32 = (::core::mem::size_of::<[aom_cdf_prob; 3]>() as i32 as usize)
            .wrapping_div(::core::mem::size_of::<aom_cdf_prob>() as usize)
            as i32;
        let num_cdfs_5: i32 = array_size_5 / (2 + 1);
        avg_cdf_symbol(
            cdf_ptr_left_5,
            cdf_ptr_tr_5,
            num_cdfs_5,
            2 + 1,
            2,
            wt_left,
            wt_tr,
        );
        let cdf_ptr_left_6: *mut aom_cdf_prob =
            ((*nmv_left).comps[i as usize].class0_cdf).as_mut_ptr();
        let cdf_ptr_tr_6: *mut aom_cdf_prob = ((*nmv_tr).comps[i as usize].class0_cdf).as_mut_ptr();
        let array_size_6: i32 = (::core::mem::size_of::<[aom_cdf_prob; 3]>() as i32 as usize)
            .wrapping_div(::core::mem::size_of::<aom_cdf_prob>() as usize)
            as i32;
        let num_cdfs_6: i32 = array_size_6 / ((1 << 1) + 1);
        avg_cdf_symbol(
            cdf_ptr_left_6,
            cdf_ptr_tr_6,
            num_cdfs_6,
            (1 << 1) + 1,
            1 << 1,
            wt_left,
            wt_tr,
        );
        let cdf_ptr_left_7: *mut aom_cdf_prob =
            ((*nmv_left).comps[i as usize].bits_cdf).as_mut_ptr() as *mut aom_cdf_prob;
        let cdf_ptr_tr_7: *mut aom_cdf_prob =
            ((*nmv_tr).comps[i as usize].bits_cdf).as_mut_ptr() as *mut aom_cdf_prob;
        let array_size_7: i32 = (::core::mem::size_of::<[[aom_cdf_prob; 3]; 10]>() as i32 as usize)
            .wrapping_div(::core::mem::size_of::<aom_cdf_prob>() as usize)
            as i32;
        let num_cdfs_7: i32 = array_size_7 / (2 + 1);
        avg_cdf_symbol(
            cdf_ptr_left_7,
            cdf_ptr_tr_7,
            num_cdfs_7,
            2 + 1,
            2,
            wt_left,
            wt_tr,
        );
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_avg_cdf_symbols")]
pub unsafe extern "C-unwind" fn av1_avg_cdf_symbols(
    ctx_left: *mut FRAME_CONTEXT,
    ctx_tr: *mut FRAME_CONTEXT,
    wt_left: i32,
    wt_tr: i32,
) {
    let cdf_ptr_left: *mut aom_cdf_prob =
        ((*ctx_left).txb_skip_cdf).as_mut_ptr() as *mut aom_cdf_prob;
    let cdf_ptr_tr: *mut aom_cdf_prob = ((*ctx_tr).txb_skip_cdf).as_mut_ptr() as *mut aom_cdf_prob;
    let array_size: i32 = (::core::mem::size_of::<[[[aom_cdf_prob; 3]; 13]; 5]>() as i32 as usize)
        .wrapping_div(::core::mem::size_of::<aom_cdf_prob>() as usize)
        as i32;
    let num_cdfs: i32 = array_size / (2 + 1);
    avg_cdf_symbol(cdf_ptr_left, cdf_ptr_tr, num_cdfs, 2 + 1, 2, wt_left, wt_tr);
    let cdf_ptr_left_0: *mut aom_cdf_prob =
        ((*ctx_left).eob_extra_cdf).as_mut_ptr() as *mut aom_cdf_prob;
    let cdf_ptr_tr_0: *mut aom_cdf_prob =
        ((*ctx_tr).eob_extra_cdf).as_mut_ptr() as *mut aom_cdf_prob;
    let array_size_0: i32 =
        (::core::mem::size_of::<[[[[aom_cdf_prob; 3]; 9]; 2]; 5]>() as i32 as usize)
            .wrapping_div(::core::mem::size_of::<aom_cdf_prob>() as usize) as i32;
    let num_cdfs_0: i32 = array_size_0 / (2 + 1);
    avg_cdf_symbol(
        cdf_ptr_left_0,
        cdf_ptr_tr_0,
        num_cdfs_0,
        2 + 1,
        2,
        wt_left,
        wt_tr,
    );
    let cdf_ptr_left_1: *mut aom_cdf_prob =
        ((*ctx_left).dc_sign_cdf).as_mut_ptr() as *mut aom_cdf_prob;
    let cdf_ptr_tr_1: *mut aom_cdf_prob = ((*ctx_tr).dc_sign_cdf).as_mut_ptr() as *mut aom_cdf_prob;
    let array_size_1: i32 = (::core::mem::size_of::<[[[aom_cdf_prob; 3]; 3]; 2]>() as i32 as usize)
        .wrapping_div(::core::mem::size_of::<aom_cdf_prob>() as usize)
        as i32;
    let num_cdfs_1: i32 = array_size_1 / (2 + 1);
    avg_cdf_symbol(
        cdf_ptr_left_1,
        cdf_ptr_tr_1,
        num_cdfs_1,
        2 + 1,
        2,
        wt_left,
        wt_tr,
    );
    let cdf_ptr_left_2: *mut aom_cdf_prob =
        ((*ctx_left).eob_flag_cdf16).as_mut_ptr() as *mut aom_cdf_prob;
    let cdf_ptr_tr_2: *mut aom_cdf_prob =
        ((*ctx_tr).eob_flag_cdf16).as_mut_ptr() as *mut aom_cdf_prob;
    let array_size_2: i32 = (::core::mem::size_of::<[[[aom_cdf_prob; 6]; 2]; 2]>() as i32 as usize)
        .wrapping_div(::core::mem::size_of::<aom_cdf_prob>() as usize)
        as i32;
    let num_cdfs_2: i32 = array_size_2 / (5 + 1);
    avg_cdf_symbol(
        cdf_ptr_left_2,
        cdf_ptr_tr_2,
        num_cdfs_2,
        5 + 1,
        5,
        wt_left,
        wt_tr,
    );
    let cdf_ptr_left_3: *mut aom_cdf_prob =
        ((*ctx_left).eob_flag_cdf32).as_mut_ptr() as *mut aom_cdf_prob;
    let cdf_ptr_tr_3: *mut aom_cdf_prob =
        ((*ctx_tr).eob_flag_cdf32).as_mut_ptr() as *mut aom_cdf_prob;
    let array_size_3: i32 = (::core::mem::size_of::<[[[aom_cdf_prob; 7]; 2]; 2]>() as i32 as usize)
        .wrapping_div(::core::mem::size_of::<aom_cdf_prob>() as usize)
        as i32;
    let num_cdfs_3: i32 = array_size_3 / (6 + 1);
    avg_cdf_symbol(
        cdf_ptr_left_3,
        cdf_ptr_tr_3,
        num_cdfs_3,
        6 + 1,
        6,
        wt_left,
        wt_tr,
    );
    let cdf_ptr_left_4: *mut aom_cdf_prob =
        ((*ctx_left).eob_flag_cdf64).as_mut_ptr() as *mut aom_cdf_prob;
    let cdf_ptr_tr_4: *mut aom_cdf_prob =
        ((*ctx_tr).eob_flag_cdf64).as_mut_ptr() as *mut aom_cdf_prob;
    let array_size_4: i32 = (::core::mem::size_of::<[[[aom_cdf_prob; 8]; 2]; 2]>() as i32 as usize)
        .wrapping_div(::core::mem::size_of::<aom_cdf_prob>() as usize)
        as i32;
    let num_cdfs_4: i32 = array_size_4 / (7 + 1);
    avg_cdf_symbol(
        cdf_ptr_left_4,
        cdf_ptr_tr_4,
        num_cdfs_4,
        7 + 1,
        7,
        wt_left,
        wt_tr,
    );
    let cdf_ptr_left_5: *mut aom_cdf_prob =
        ((*ctx_left).eob_flag_cdf128).as_mut_ptr() as *mut aom_cdf_prob;
    let cdf_ptr_tr_5: *mut aom_cdf_prob =
        ((*ctx_tr).eob_flag_cdf128).as_mut_ptr() as *mut aom_cdf_prob;
    let array_size_5: i32 = (::core::mem::size_of::<[[[aom_cdf_prob; 9]; 2]; 2]>() as i32 as usize)
        .wrapping_div(::core::mem::size_of::<aom_cdf_prob>() as usize)
        as i32;
    let num_cdfs_5: i32 = array_size_5 / (8 + 1);
    avg_cdf_symbol(
        cdf_ptr_left_5,
        cdf_ptr_tr_5,
        num_cdfs_5,
        8 + 1,
        8,
        wt_left,
        wt_tr,
    );
    let cdf_ptr_left_6: *mut aom_cdf_prob =
        ((*ctx_left).eob_flag_cdf256).as_mut_ptr() as *mut aom_cdf_prob;
    let cdf_ptr_tr_6: *mut aom_cdf_prob =
        ((*ctx_tr).eob_flag_cdf256).as_mut_ptr() as *mut aom_cdf_prob;
    let array_size_6: i32 = (::core::mem::size_of::<[[[aom_cdf_prob; 10]; 2]; 2]>() as i32 as usize)
        .wrapping_div(::core::mem::size_of::<aom_cdf_prob>() as usize)
        as i32;
    let num_cdfs_6: i32 = array_size_6 / (9 + 1);
    avg_cdf_symbol(
        cdf_ptr_left_6,
        cdf_ptr_tr_6,
        num_cdfs_6,
        9 + 1,
        9,
        wt_left,
        wt_tr,
    );
    let cdf_ptr_left_7: *mut aom_cdf_prob =
        ((*ctx_left).eob_flag_cdf512).as_mut_ptr() as *mut aom_cdf_prob;
    let cdf_ptr_tr_7: *mut aom_cdf_prob =
        ((*ctx_tr).eob_flag_cdf512).as_mut_ptr() as *mut aom_cdf_prob;
    let array_size_7: i32 = (::core::mem::size_of::<[[[aom_cdf_prob; 11]; 2]; 2]>() as i32 as usize)
        .wrapping_div(::core::mem::size_of::<aom_cdf_prob>() as usize)
        as i32;
    let num_cdfs_7: i32 = array_size_7 / (10 + 1);
    avg_cdf_symbol(
        cdf_ptr_left_7,
        cdf_ptr_tr_7,
        num_cdfs_7,
        10 + 1,
        10,
        wt_left,
        wt_tr,
    );
    let cdf_ptr_left_8: *mut aom_cdf_prob =
        ((*ctx_left).eob_flag_cdf1024).as_mut_ptr() as *mut aom_cdf_prob;
    let cdf_ptr_tr_8: *mut aom_cdf_prob =
        ((*ctx_tr).eob_flag_cdf1024).as_mut_ptr() as *mut aom_cdf_prob;
    let array_size_8: i32 = (::core::mem::size_of::<[[[aom_cdf_prob; 12]; 2]; 2]>() as i32 as usize)
        .wrapping_div(::core::mem::size_of::<aom_cdf_prob>() as usize)
        as i32;
    let num_cdfs_8: i32 = array_size_8 / (11 + 1);
    avg_cdf_symbol(
        cdf_ptr_left_8,
        cdf_ptr_tr_8,
        num_cdfs_8,
        11 + 1,
        11,
        wt_left,
        wt_tr,
    );
    let cdf_ptr_left_9: *mut aom_cdf_prob =
        ((*ctx_left).coeff_base_eob_cdf).as_mut_ptr() as *mut aom_cdf_prob;
    let cdf_ptr_tr_9: *mut aom_cdf_prob =
        ((*ctx_tr).coeff_base_eob_cdf).as_mut_ptr() as *mut aom_cdf_prob;
    let array_size_9: i32 =
        (::core::mem::size_of::<[[[[aom_cdf_prob; 4]; 4]; 2]; 5]>() as i32 as usize)
            .wrapping_div(::core::mem::size_of::<aom_cdf_prob>() as usize) as i32;
    let num_cdfs_9: i32 = array_size_9 / (3 + 1);
    avg_cdf_symbol(
        cdf_ptr_left_9,
        cdf_ptr_tr_9,
        num_cdfs_9,
        3 + 1,
        3,
        wt_left,
        wt_tr,
    );
    let cdf_ptr_left_10: *mut aom_cdf_prob =
        ((*ctx_left).coeff_base_cdf).as_mut_ptr() as *mut aom_cdf_prob;
    let cdf_ptr_tr_10: *mut aom_cdf_prob =
        ((*ctx_tr).coeff_base_cdf).as_mut_ptr() as *mut aom_cdf_prob;
    let array_size_10: i32 =
        (::core::mem::size_of::<[[[[aom_cdf_prob; 5]; 42]; 2]; 5]>() as i32 as usize)
            .wrapping_div(::core::mem::size_of::<aom_cdf_prob>() as usize) as i32;
    let num_cdfs_10: i32 = array_size_10 / (4 + 1);
    avg_cdf_symbol(
        cdf_ptr_left_10,
        cdf_ptr_tr_10,
        num_cdfs_10,
        4 + 1,
        4,
        wt_left,
        wt_tr,
    );
    let cdf_ptr_left_11: *mut aom_cdf_prob =
        ((*ctx_left).coeff_br_cdf).as_mut_ptr() as *mut aom_cdf_prob;
    let cdf_ptr_tr_11: *mut aom_cdf_prob =
        ((*ctx_tr).coeff_br_cdf).as_mut_ptr() as *mut aom_cdf_prob;
    let array_size_11: i32 =
        (::core::mem::size_of::<[[[[aom_cdf_prob; 5]; 21]; 2]; 5]>() as i32 as usize)
            .wrapping_div(::core::mem::size_of::<aom_cdf_prob>() as usize) as i32;
    let num_cdfs_11: i32 = array_size_11 / (4 + 1);
    avg_cdf_symbol(
        cdf_ptr_left_11,
        cdf_ptr_tr_11,
        num_cdfs_11,
        4 + 1,
        4,
        wt_left,
        wt_tr,
    );
    let cdf_ptr_left_12: *mut aom_cdf_prob =
        ((*ctx_left).newmv_cdf).as_mut_ptr() as *mut aom_cdf_prob;
    let cdf_ptr_tr_12: *mut aom_cdf_prob = ((*ctx_tr).newmv_cdf).as_mut_ptr() as *mut aom_cdf_prob;
    let array_size_12: i32 = (::core::mem::size_of::<[[aom_cdf_prob; 3]; 6]>() as i32 as usize)
        .wrapping_div(::core::mem::size_of::<aom_cdf_prob>() as usize)
        as i32;
    let num_cdfs_12: i32 = array_size_12 / (2 + 1);
    avg_cdf_symbol(
        cdf_ptr_left_12,
        cdf_ptr_tr_12,
        num_cdfs_12,
        2 + 1,
        2,
        wt_left,
        wt_tr,
    );
    let cdf_ptr_left_13: *mut aom_cdf_prob =
        ((*ctx_left).zeromv_cdf).as_mut_ptr() as *mut aom_cdf_prob;
    let cdf_ptr_tr_13: *mut aom_cdf_prob = ((*ctx_tr).zeromv_cdf).as_mut_ptr() as *mut aom_cdf_prob;
    let array_size_13: i32 = (::core::mem::size_of::<[[aom_cdf_prob; 3]; 2]>() as i32 as usize)
        .wrapping_div(::core::mem::size_of::<aom_cdf_prob>() as usize)
        as i32;
    let num_cdfs_13: i32 = array_size_13 / (2 + 1);
    avg_cdf_symbol(
        cdf_ptr_left_13,
        cdf_ptr_tr_13,
        num_cdfs_13,
        2 + 1,
        2,
        wt_left,
        wt_tr,
    );
    let cdf_ptr_left_14: *mut aom_cdf_prob =
        ((*ctx_left).refmv_cdf).as_mut_ptr() as *mut aom_cdf_prob;
    let cdf_ptr_tr_14: *mut aom_cdf_prob = ((*ctx_tr).refmv_cdf).as_mut_ptr() as *mut aom_cdf_prob;
    let array_size_14: i32 = (::core::mem::size_of::<[[aom_cdf_prob; 3]; 6]>() as i32 as usize)
        .wrapping_div(::core::mem::size_of::<aom_cdf_prob>() as usize)
        as i32;
    let num_cdfs_14: i32 = array_size_14 / (2 + 1);
    avg_cdf_symbol(
        cdf_ptr_left_14,
        cdf_ptr_tr_14,
        num_cdfs_14,
        2 + 1,
        2,
        wt_left,
        wt_tr,
    );
    let cdf_ptr_left_15: *mut aom_cdf_prob =
        ((*ctx_left).drl_cdf).as_mut_ptr() as *mut aom_cdf_prob;
    let cdf_ptr_tr_15: *mut aom_cdf_prob = ((*ctx_tr).drl_cdf).as_mut_ptr() as *mut aom_cdf_prob;
    let array_size_15: i32 = (::core::mem::size_of::<[[aom_cdf_prob; 3]; 3]>() as i32 as usize)
        .wrapping_div(::core::mem::size_of::<aom_cdf_prob>() as usize)
        as i32;
    let num_cdfs_15: i32 = array_size_15 / (2 + 1);
    avg_cdf_symbol(
        cdf_ptr_left_15,
        cdf_ptr_tr_15,
        num_cdfs_15,
        2 + 1,
        2,
        wt_left,
        wt_tr,
    );
    let cdf_ptr_left_16: *mut aom_cdf_prob =
        ((*ctx_left).inter_compound_mode_cdf).as_mut_ptr() as *mut aom_cdf_prob;
    let cdf_ptr_tr_16: *mut aom_cdf_prob =
        ((*ctx_tr).inter_compound_mode_cdf).as_mut_ptr() as *mut aom_cdf_prob;
    let array_size_16: i32 = (::core::mem::size_of::<[[aom_cdf_prob; 9]; 8]>() as i32 as usize)
        .wrapping_div(::core::mem::size_of::<aom_cdf_prob>() as usize)
        as i32;
    let num_cdfs_16: i32 = array_size_16 / (1 + NEW_NEWMV as i32 - NEAREST_NEARESTMV as i32 + 1);
    avg_cdf_symbol(
        cdf_ptr_left_16,
        cdf_ptr_tr_16,
        num_cdfs_16,
        1 + NEW_NEWMV as i32 - NEAREST_NEARESTMV as i32 + 1,
        1 + NEW_NEWMV as i32 - NEAREST_NEARESTMV as i32,
        wt_left,
        wt_tr,
    );
    let cdf_ptr_left_17: *mut aom_cdf_prob =
        ((*ctx_left).compound_type_cdf).as_mut_ptr() as *mut aom_cdf_prob;
    let cdf_ptr_tr_17: *mut aom_cdf_prob =
        ((*ctx_tr).compound_type_cdf).as_mut_ptr() as *mut aom_cdf_prob;
    let array_size_17: i32 = (::core::mem::size_of::<[[aom_cdf_prob; 3]; 22]>() as i32 as usize)
        .wrapping_div(::core::mem::size_of::<aom_cdf_prob>() as usize)
        as i32;
    let num_cdfs_17: i32 = array_size_17 / (MASKED_COMPOUND_TYPES as i32 + 1);
    avg_cdf_symbol(
        cdf_ptr_left_17,
        cdf_ptr_tr_17,
        num_cdfs_17,
        MASKED_COMPOUND_TYPES as i32 + 1,
        MASKED_COMPOUND_TYPES as i32,
        wt_left,
        wt_tr,
    );
    let cdf_ptr_left_18: *mut aom_cdf_prob =
        ((*ctx_left).wedge_idx_cdf).as_mut_ptr() as *mut aom_cdf_prob;
    let cdf_ptr_tr_18: *mut aom_cdf_prob =
        ((*ctx_tr).wedge_idx_cdf).as_mut_ptr() as *mut aom_cdf_prob;
    let array_size_18: i32 = (::core::mem::size_of::<[[aom_cdf_prob; 17]; 22]>() as i32 as usize)
        .wrapping_div(::core::mem::size_of::<aom_cdf_prob>() as usize)
        as i32;
    let num_cdfs_18: i32 = array_size_18 / (16 + 1);
    avg_cdf_symbol(
        cdf_ptr_left_18,
        cdf_ptr_tr_18,
        num_cdfs_18,
        16 + 1,
        16,
        wt_left,
        wt_tr,
    );
    let cdf_ptr_left_19: *mut aom_cdf_prob =
        ((*ctx_left).interintra_cdf).as_mut_ptr() as *mut aom_cdf_prob;
    let cdf_ptr_tr_19: *mut aom_cdf_prob =
        ((*ctx_tr).interintra_cdf).as_mut_ptr() as *mut aom_cdf_prob;
    let array_size_19: i32 = (::core::mem::size_of::<[[aom_cdf_prob; 3]; 4]>() as i32 as usize)
        .wrapping_div(::core::mem::size_of::<aom_cdf_prob>() as usize)
        as i32;
    let num_cdfs_19: i32 = array_size_19 / (2 + 1);
    avg_cdf_symbol(
        cdf_ptr_left_19,
        cdf_ptr_tr_19,
        num_cdfs_19,
        2 + 1,
        2,
        wt_left,
        wt_tr,
    );
    let cdf_ptr_left_20: *mut aom_cdf_prob =
        ((*ctx_left).wedge_interintra_cdf).as_mut_ptr() as *mut aom_cdf_prob;
    let cdf_ptr_tr_20: *mut aom_cdf_prob =
        ((*ctx_tr).wedge_interintra_cdf).as_mut_ptr() as *mut aom_cdf_prob;
    let array_size_20: i32 = (::core::mem::size_of::<[[aom_cdf_prob; 3]; 22]>() as i32 as usize)
        .wrapping_div(::core::mem::size_of::<aom_cdf_prob>() as usize)
        as i32;
    let num_cdfs_20: i32 = array_size_20 / (2 + 1);
    avg_cdf_symbol(
        cdf_ptr_left_20,
        cdf_ptr_tr_20,
        num_cdfs_20,
        2 + 1,
        2,
        wt_left,
        wt_tr,
    );
    let cdf_ptr_left_21: *mut aom_cdf_prob =
        ((*ctx_left).interintra_mode_cdf).as_mut_ptr() as *mut aom_cdf_prob;
    let cdf_ptr_tr_21: *mut aom_cdf_prob =
        ((*ctx_tr).interintra_mode_cdf).as_mut_ptr() as *mut aom_cdf_prob;
    let array_size_21: i32 = (::core::mem::size_of::<[[aom_cdf_prob; 5]; 4]>() as i32 as usize)
        .wrapping_div(::core::mem::size_of::<aom_cdf_prob>() as usize)
        as i32;
    let num_cdfs_21: i32 = array_size_21 / (INTERINTRA_MODES as i32 + 1);
    avg_cdf_symbol(
        cdf_ptr_left_21,
        cdf_ptr_tr_21,
        num_cdfs_21,
        INTERINTRA_MODES as i32 + 1,
        INTERINTRA_MODES as i32,
        wt_left,
        wt_tr,
    );
    let cdf_ptr_left_22: *mut aom_cdf_prob =
        ((*ctx_left).motion_mode_cdf).as_mut_ptr() as *mut aom_cdf_prob;
    let cdf_ptr_tr_22: *mut aom_cdf_prob =
        ((*ctx_tr).motion_mode_cdf).as_mut_ptr() as *mut aom_cdf_prob;
    let array_size_22: i32 = (::core::mem::size_of::<[[aom_cdf_prob; 4]; 22]>() as i32 as usize)
        .wrapping_div(::core::mem::size_of::<aom_cdf_prob>() as usize)
        as i32;
    let num_cdfs_22: i32 = array_size_22 / (MOTION_MODES as i32 + 1);
    avg_cdf_symbol(
        cdf_ptr_left_22,
        cdf_ptr_tr_22,
        num_cdfs_22,
        MOTION_MODES as i32 + 1,
        MOTION_MODES as i32,
        wt_left,
        wt_tr,
    );
    let cdf_ptr_left_23: *mut aom_cdf_prob =
        ((*ctx_left).obmc_cdf).as_mut_ptr() as *mut aom_cdf_prob;
    let cdf_ptr_tr_23: *mut aom_cdf_prob = ((*ctx_tr).obmc_cdf).as_mut_ptr() as *mut aom_cdf_prob;
    let array_size_23: i32 = (::core::mem::size_of::<[[aom_cdf_prob; 3]; 22]>() as i32 as usize)
        .wrapping_div(::core::mem::size_of::<aom_cdf_prob>() as usize)
        as i32;
    let num_cdfs_23: i32 = array_size_23 / (2 + 1);
    avg_cdf_symbol(
        cdf_ptr_left_23,
        cdf_ptr_tr_23,
        num_cdfs_23,
        2 + 1,
        2,
        wt_left,
        wt_tr,
    );
    let cdf_ptr_left_24: *mut aom_cdf_prob =
        ((*ctx_left).palette_y_size_cdf).as_mut_ptr() as *mut aom_cdf_prob;
    let cdf_ptr_tr_24: *mut aom_cdf_prob =
        ((*ctx_tr).palette_y_size_cdf).as_mut_ptr() as *mut aom_cdf_prob;
    let array_size_24: i32 = (::core::mem::size_of::<[[aom_cdf_prob; 8]; 7]>() as i32 as usize)
        .wrapping_div(::core::mem::size_of::<aom_cdf_prob>() as usize)
        as i32;
    let num_cdfs_24: i32 = array_size_24 / (PALETTE_SIZES as i32 + 1);
    avg_cdf_symbol(
        cdf_ptr_left_24,
        cdf_ptr_tr_24,
        num_cdfs_24,
        PALETTE_SIZES as i32 + 1,
        PALETTE_SIZES as i32,
        wt_left,
        wt_tr,
    );
    let cdf_ptr_left_25: *mut aom_cdf_prob =
        ((*ctx_left).palette_uv_size_cdf).as_mut_ptr() as *mut aom_cdf_prob;
    let cdf_ptr_tr_25: *mut aom_cdf_prob =
        ((*ctx_tr).palette_uv_size_cdf).as_mut_ptr() as *mut aom_cdf_prob;
    let array_size_25: i32 = (::core::mem::size_of::<[[aom_cdf_prob; 8]; 7]>() as i32 as usize)
        .wrapping_div(::core::mem::size_of::<aom_cdf_prob>() as usize)
        as i32;
    let num_cdfs_25: i32 = array_size_25 / (PALETTE_SIZES as i32 + 1);
    avg_cdf_symbol(
        cdf_ptr_left_25,
        cdf_ptr_tr_25,
        num_cdfs_25,
        PALETTE_SIZES as i32 + 1,
        PALETTE_SIZES as i32,
        wt_left,
        wt_tr,
    );
    let mut j: i32 = 0;
    while j < PALETTE_SIZES as i32 {
        let nsymbs: i32 = j + PALETTE_MIN_SIZE;
        let cdf_ptr_left_26: *mut aom_cdf_prob =
            ((*ctx_left).palette_y_color_index_cdf[j as usize]).as_mut_ptr() as *mut aom_cdf_prob;
        let cdf_ptr_tr_26: *mut aom_cdf_prob =
            ((*ctx_tr).palette_y_color_index_cdf[j as usize]).as_mut_ptr() as *mut aom_cdf_prob;
        let array_size_26: i32 = (::core::mem::size_of::<[[aom_cdf_prob; 9]; 5]>() as i32 as usize)
            .wrapping_div(::core::mem::size_of::<aom_cdf_prob>() as usize)
            as i32;
        let num_cdfs_26: i32 = array_size_26 / (PALETTE_COLORS as i32 + 1);
        avg_cdf_symbol(
            cdf_ptr_left_26,
            cdf_ptr_tr_26,
            num_cdfs_26,
            PALETTE_COLORS as i32 + 1,
            nsymbs,
            wt_left,
            wt_tr,
        );
        let cdf_ptr_left_27: *mut aom_cdf_prob =
            ((*ctx_left).palette_uv_color_index_cdf[j as usize]).as_mut_ptr() as *mut aom_cdf_prob;
        let cdf_ptr_tr_27: *mut aom_cdf_prob =
            ((*ctx_tr).palette_uv_color_index_cdf[j as usize]).as_mut_ptr() as *mut aom_cdf_prob;
        let array_size_27: i32 = (::core::mem::size_of::<[[aom_cdf_prob; 9]; 5]>() as i32 as usize)
            .wrapping_div(::core::mem::size_of::<aom_cdf_prob>() as usize)
            as i32;
        let num_cdfs_27: i32 = array_size_27 / (PALETTE_COLORS as i32 + 1);
        avg_cdf_symbol(
            cdf_ptr_left_27,
            cdf_ptr_tr_27,
            num_cdfs_27,
            PALETTE_COLORS as i32 + 1,
            nsymbs,
            wt_left,
            wt_tr,
        );
        j += 1;
    }
    let cdf_ptr_left_28: *mut aom_cdf_prob =
        ((*ctx_left).palette_y_mode_cdf).as_mut_ptr() as *mut aom_cdf_prob;
    let cdf_ptr_tr_28: *mut aom_cdf_prob =
        ((*ctx_tr).palette_y_mode_cdf).as_mut_ptr() as *mut aom_cdf_prob;
    let array_size_28: i32 = (::core::mem::size_of::<[[[aom_cdf_prob; 3]; 3]; 7]>() as i32 as usize)
        .wrapping_div(::core::mem::size_of::<aom_cdf_prob>() as usize)
        as i32;
    let num_cdfs_28: i32 = array_size_28 / (2 + 1);
    avg_cdf_symbol(
        cdf_ptr_left_28,
        cdf_ptr_tr_28,
        num_cdfs_28,
        2 + 1,
        2,
        wt_left,
        wt_tr,
    );
    let cdf_ptr_left_29: *mut aom_cdf_prob =
        ((*ctx_left).palette_uv_mode_cdf).as_mut_ptr() as *mut aom_cdf_prob;
    let cdf_ptr_tr_29: *mut aom_cdf_prob =
        ((*ctx_tr).palette_uv_mode_cdf).as_mut_ptr() as *mut aom_cdf_prob;
    let array_size_29: i32 = (::core::mem::size_of::<[[aom_cdf_prob; 3]; 2]>() as i32 as usize)
        .wrapping_div(::core::mem::size_of::<aom_cdf_prob>() as usize)
        as i32;
    let num_cdfs_29: i32 = array_size_29 / (2 + 1);
    avg_cdf_symbol(
        cdf_ptr_left_29,
        cdf_ptr_tr_29,
        num_cdfs_29,
        2 + 1,
        2,
        wt_left,
        wt_tr,
    );
    let cdf_ptr_left_30: *mut aom_cdf_prob =
        ((*ctx_left).comp_inter_cdf).as_mut_ptr() as *mut aom_cdf_prob;
    let cdf_ptr_tr_30: *mut aom_cdf_prob =
        ((*ctx_tr).comp_inter_cdf).as_mut_ptr() as *mut aom_cdf_prob;
    let array_size_30: i32 = (::core::mem::size_of::<[[aom_cdf_prob; 3]; 5]>() as i32 as usize)
        .wrapping_div(::core::mem::size_of::<aom_cdf_prob>() as usize)
        as i32;
    let num_cdfs_30: i32 = array_size_30 / (2 + 1);
    avg_cdf_symbol(
        cdf_ptr_left_30,
        cdf_ptr_tr_30,
        num_cdfs_30,
        2 + 1,
        2,
        wt_left,
        wt_tr,
    );
    let cdf_ptr_left_31: *mut aom_cdf_prob =
        ((*ctx_left).single_ref_cdf).as_mut_ptr() as *mut aom_cdf_prob;
    let cdf_ptr_tr_31: *mut aom_cdf_prob =
        ((*ctx_tr).single_ref_cdf).as_mut_ptr() as *mut aom_cdf_prob;
    let array_size_31: i32 = (::core::mem::size_of::<[[[aom_cdf_prob; 3]; 6]; 3]>() as i32 as usize)
        .wrapping_div(::core::mem::size_of::<aom_cdf_prob>() as usize)
        as i32;
    let num_cdfs_31: i32 = array_size_31 / (2 + 1);
    avg_cdf_symbol(
        cdf_ptr_left_31,
        cdf_ptr_tr_31,
        num_cdfs_31,
        2 + 1,
        2,
        wt_left,
        wt_tr,
    );
    let cdf_ptr_left_32: *mut aom_cdf_prob =
        ((*ctx_left).comp_ref_type_cdf).as_mut_ptr() as *mut aom_cdf_prob;
    let cdf_ptr_tr_32: *mut aom_cdf_prob =
        ((*ctx_tr).comp_ref_type_cdf).as_mut_ptr() as *mut aom_cdf_prob;
    let array_size_32: i32 = (::core::mem::size_of::<[[aom_cdf_prob; 3]; 5]>() as i32 as usize)
        .wrapping_div(::core::mem::size_of::<aom_cdf_prob>() as usize)
        as i32;
    let num_cdfs_32: i32 = array_size_32 / (2 + 1);
    avg_cdf_symbol(
        cdf_ptr_left_32,
        cdf_ptr_tr_32,
        num_cdfs_32,
        2 + 1,
        2,
        wt_left,
        wt_tr,
    );
    let cdf_ptr_left_33: *mut aom_cdf_prob =
        ((*ctx_left).uni_comp_ref_cdf).as_mut_ptr() as *mut aom_cdf_prob;
    let cdf_ptr_tr_33: *mut aom_cdf_prob =
        ((*ctx_tr).uni_comp_ref_cdf).as_mut_ptr() as *mut aom_cdf_prob;
    let array_size_33: i32 = (::core::mem::size_of::<[[[aom_cdf_prob; 3]; 3]; 3]>() as i32 as usize)
        .wrapping_div(::core::mem::size_of::<aom_cdf_prob>() as usize)
        as i32;
    let num_cdfs_33: i32 = array_size_33 / (2 + 1);
    avg_cdf_symbol(
        cdf_ptr_left_33,
        cdf_ptr_tr_33,
        num_cdfs_33,
        2 + 1,
        2,
        wt_left,
        wt_tr,
    );
    let cdf_ptr_left_34: *mut aom_cdf_prob =
        ((*ctx_left).comp_ref_cdf).as_mut_ptr() as *mut aom_cdf_prob;
    let cdf_ptr_tr_34: *mut aom_cdf_prob =
        ((*ctx_tr).comp_ref_cdf).as_mut_ptr() as *mut aom_cdf_prob;
    let array_size_34: i32 = (::core::mem::size_of::<[[[aom_cdf_prob; 3]; 3]; 3]>() as i32 as usize)
        .wrapping_div(::core::mem::size_of::<aom_cdf_prob>() as usize)
        as i32;
    let num_cdfs_34: i32 = array_size_34 / (2 + 1);
    avg_cdf_symbol(
        cdf_ptr_left_34,
        cdf_ptr_tr_34,
        num_cdfs_34,
        2 + 1,
        2,
        wt_left,
        wt_tr,
    );
    let cdf_ptr_left_35: *mut aom_cdf_prob =
        ((*ctx_left).comp_bwdref_cdf).as_mut_ptr() as *mut aom_cdf_prob;
    let cdf_ptr_tr_35: *mut aom_cdf_prob =
        ((*ctx_tr).comp_bwdref_cdf).as_mut_ptr() as *mut aom_cdf_prob;
    let array_size_35: i32 = (::core::mem::size_of::<[[[aom_cdf_prob; 3]; 2]; 3]>() as i32 as usize)
        .wrapping_div(::core::mem::size_of::<aom_cdf_prob>() as usize)
        as i32;
    let num_cdfs_35: i32 = array_size_35 / (2 + 1);
    avg_cdf_symbol(
        cdf_ptr_left_35,
        cdf_ptr_tr_35,
        num_cdfs_35,
        2 + 1,
        2,
        wt_left,
        wt_tr,
    );
    let cdf_ptr_left_36: *mut aom_cdf_prob =
        ((*ctx_left).txfm_partition_cdf).as_mut_ptr() as *mut aom_cdf_prob;
    let cdf_ptr_tr_36: *mut aom_cdf_prob =
        ((*ctx_tr).txfm_partition_cdf).as_mut_ptr() as *mut aom_cdf_prob;
    let array_size_36: i32 = (::core::mem::size_of::<[[aom_cdf_prob; 3]; 21]>() as i32 as usize)
        .wrapping_div(::core::mem::size_of::<aom_cdf_prob>() as usize)
        as i32;
    let num_cdfs_36: i32 = array_size_36 / (2 + 1);
    avg_cdf_symbol(
        cdf_ptr_left_36,
        cdf_ptr_tr_36,
        num_cdfs_36,
        2 + 1,
        2,
        wt_left,
        wt_tr,
    );
    let cdf_ptr_left_37: *mut aom_cdf_prob =
        ((*ctx_left).compound_index_cdf).as_mut_ptr() as *mut aom_cdf_prob;
    let cdf_ptr_tr_37: *mut aom_cdf_prob =
        ((*ctx_tr).compound_index_cdf).as_mut_ptr() as *mut aom_cdf_prob;
    let array_size_37: i32 = (::core::mem::size_of::<[[aom_cdf_prob; 3]; 6]>() as i32 as usize)
        .wrapping_div(::core::mem::size_of::<aom_cdf_prob>() as usize)
        as i32;
    let num_cdfs_37: i32 = array_size_37 / (2 + 1);
    avg_cdf_symbol(
        cdf_ptr_left_37,
        cdf_ptr_tr_37,
        num_cdfs_37,
        2 + 1,
        2,
        wt_left,
        wt_tr,
    );
    let cdf_ptr_left_38: *mut aom_cdf_prob =
        ((*ctx_left).comp_group_idx_cdf).as_mut_ptr() as *mut aom_cdf_prob;
    let cdf_ptr_tr_38: *mut aom_cdf_prob =
        ((*ctx_tr).comp_group_idx_cdf).as_mut_ptr() as *mut aom_cdf_prob;
    let array_size_38: i32 = (::core::mem::size_of::<[[aom_cdf_prob; 3]; 6]>() as i32 as usize)
        .wrapping_div(::core::mem::size_of::<aom_cdf_prob>() as usize)
        as i32;
    let num_cdfs_38: i32 = array_size_38 / (2 + 1);
    avg_cdf_symbol(
        cdf_ptr_left_38,
        cdf_ptr_tr_38,
        num_cdfs_38,
        2 + 1,
        2,
        wt_left,
        wt_tr,
    );
    let cdf_ptr_left_39: *mut aom_cdf_prob =
        ((*ctx_left).skip_mode_cdfs).as_mut_ptr() as *mut aom_cdf_prob;
    let cdf_ptr_tr_39: *mut aom_cdf_prob =
        ((*ctx_tr).skip_mode_cdfs).as_mut_ptr() as *mut aom_cdf_prob;
    let array_size_39: i32 = (::core::mem::size_of::<[[aom_cdf_prob; 3]; 3]>() as i32 as usize)
        .wrapping_div(::core::mem::size_of::<aom_cdf_prob>() as usize)
        as i32;
    let num_cdfs_39: i32 = array_size_39 / (2 + 1);
    avg_cdf_symbol(
        cdf_ptr_left_39,
        cdf_ptr_tr_39,
        num_cdfs_39,
        2 + 1,
        2,
        wt_left,
        wt_tr,
    );
    let cdf_ptr_left_40: *mut aom_cdf_prob =
        ((*ctx_left).skip_txfm_cdfs).as_mut_ptr() as *mut aom_cdf_prob;
    let cdf_ptr_tr_40: *mut aom_cdf_prob =
        ((*ctx_tr).skip_txfm_cdfs).as_mut_ptr() as *mut aom_cdf_prob;
    let array_size_40: i32 = (::core::mem::size_of::<[[aom_cdf_prob; 3]; 3]>() as i32 as usize)
        .wrapping_div(::core::mem::size_of::<aom_cdf_prob>() as usize)
        as i32;
    let num_cdfs_40: i32 = array_size_40 / (2 + 1);
    avg_cdf_symbol(
        cdf_ptr_left_40,
        cdf_ptr_tr_40,
        num_cdfs_40,
        2 + 1,
        2,
        wt_left,
        wt_tr,
    );
    let cdf_ptr_left_41: *mut aom_cdf_prob =
        ((*ctx_left).intra_inter_cdf).as_mut_ptr() as *mut aom_cdf_prob;
    let cdf_ptr_tr_41: *mut aom_cdf_prob =
        ((*ctx_tr).intra_inter_cdf).as_mut_ptr() as *mut aom_cdf_prob;
    let array_size_41: i32 = (::core::mem::size_of::<[[aom_cdf_prob; 3]; 4]>() as i32 as usize)
        .wrapping_div(::core::mem::size_of::<aom_cdf_prob>() as usize)
        as i32;
    let num_cdfs_41: i32 = array_size_41 / (2 + 1);
    avg_cdf_symbol(
        cdf_ptr_left_41,
        cdf_ptr_tr_41,
        num_cdfs_41,
        2 + 1,
        2,
        wt_left,
        wt_tr,
    );
    avg_nmv(
        &raw mut (*ctx_left).nmvc,
        &raw mut (*ctx_tr).nmvc,
        wt_left,
        wt_tr,
    );
    avg_nmv(
        &raw mut (*ctx_left).ndvc,
        &raw mut (*ctx_tr).ndvc,
        wt_left,
        wt_tr,
    );
    let cdf_ptr_left_42: *mut aom_cdf_prob = ((*ctx_left).intrabc_cdf).as_mut_ptr();
    let cdf_ptr_tr_42: *mut aom_cdf_prob = ((*ctx_tr).intrabc_cdf).as_mut_ptr();
    let array_size_42: i32 = (::core::mem::size_of::<[aom_cdf_prob; 3]>() as i32 as usize)
        .wrapping_div(::core::mem::size_of::<aom_cdf_prob>() as usize)
        as i32;
    let num_cdfs_42: i32 = array_size_42 / (2 + 1);
    avg_cdf_symbol(
        cdf_ptr_left_42,
        cdf_ptr_tr_42,
        num_cdfs_42,
        2 + 1,
        2,
        wt_left,
        wt_tr,
    );
    let cdf_ptr_left_43: *mut aom_cdf_prob =
        ((*ctx_left).seg.pred_cdf).as_mut_ptr() as *mut aom_cdf_prob;
    let cdf_ptr_tr_43: *mut aom_cdf_prob =
        ((*ctx_tr).seg.pred_cdf).as_mut_ptr() as *mut aom_cdf_prob;
    let array_size_43: i32 = (::core::mem::size_of::<[[aom_cdf_prob; 3]; 3]>() as i32 as usize)
        .wrapping_div(::core::mem::size_of::<aom_cdf_prob>() as usize)
        as i32;
    let num_cdfs_43: i32 = array_size_43 / (2 + 1);
    avg_cdf_symbol(
        cdf_ptr_left_43,
        cdf_ptr_tr_43,
        num_cdfs_43,
        2 + 1,
        2,
        wt_left,
        wt_tr,
    );
    let cdf_ptr_left_44: *mut aom_cdf_prob =
        ((*ctx_left).seg.spatial_pred_seg_cdf).as_mut_ptr() as *mut aom_cdf_prob;
    let cdf_ptr_tr_44: *mut aom_cdf_prob =
        ((*ctx_tr).seg.spatial_pred_seg_cdf).as_mut_ptr() as *mut aom_cdf_prob;
    let array_size_44: i32 = (::core::mem::size_of::<[[aom_cdf_prob; 9]; 3]>() as i32 as usize)
        .wrapping_div(::core::mem::size_of::<aom_cdf_prob>() as usize)
        as i32;
    let num_cdfs_44: i32 = array_size_44 / (8 + 1);
    avg_cdf_symbol(
        cdf_ptr_left_44,
        cdf_ptr_tr_44,
        num_cdfs_44,
        8 + 1,
        8,
        wt_left,
        wt_tr,
    );
    let cdf_ptr_left_45: *mut aom_cdf_prob =
        ((*ctx_left).filter_intra_cdfs).as_mut_ptr() as *mut aom_cdf_prob;
    let cdf_ptr_tr_45: *mut aom_cdf_prob =
        ((*ctx_tr).filter_intra_cdfs).as_mut_ptr() as *mut aom_cdf_prob;
    let array_size_45: i32 = (::core::mem::size_of::<[[aom_cdf_prob; 3]; 22]>() as i32 as usize)
        .wrapping_div(::core::mem::size_of::<aom_cdf_prob>() as usize)
        as i32;
    let num_cdfs_45: i32 = array_size_45 / (2 + 1);
    avg_cdf_symbol(
        cdf_ptr_left_45,
        cdf_ptr_tr_45,
        num_cdfs_45,
        2 + 1,
        2,
        wt_left,
        wt_tr,
    );
    let cdf_ptr_left_46: *mut aom_cdf_prob = ((*ctx_left).filter_intra_mode_cdf).as_mut_ptr();
    let cdf_ptr_tr_46: *mut aom_cdf_prob = ((*ctx_tr).filter_intra_mode_cdf).as_mut_ptr();
    let array_size_46: i32 = (::core::mem::size_of::<[aom_cdf_prob; 6]>() as i32 as usize)
        .wrapping_div(::core::mem::size_of::<aom_cdf_prob>() as usize)
        as i32;
    let num_cdfs_46: i32 = array_size_46 / (FILTER_INTRA_MODES as i32 + 1);
    avg_cdf_symbol(
        cdf_ptr_left_46,
        cdf_ptr_tr_46,
        num_cdfs_46,
        FILTER_INTRA_MODES as i32 + 1,
        FILTER_INTRA_MODES as i32,
        wt_left,
        wt_tr,
    );
    let cdf_ptr_left_47: *mut aom_cdf_prob = ((*ctx_left).switchable_restore_cdf).as_mut_ptr();
    let cdf_ptr_tr_47: *mut aom_cdf_prob = ((*ctx_tr).switchable_restore_cdf).as_mut_ptr();
    let array_size_47: i32 = (::core::mem::size_of::<[aom_cdf_prob; 4]>() as i32 as usize)
        .wrapping_div(::core::mem::size_of::<aom_cdf_prob>() as usize)
        as i32;
    let num_cdfs_47: i32 = array_size_47 / (RESTORE_SWITCHABLE_TYPES as i32 + 1);
    avg_cdf_symbol(
        cdf_ptr_left_47,
        cdf_ptr_tr_47,
        num_cdfs_47,
        RESTORE_SWITCHABLE_TYPES as i32 + 1,
        RESTORE_SWITCHABLE_TYPES as i32,
        wt_left,
        wt_tr,
    );
    let cdf_ptr_left_48: *mut aom_cdf_prob = ((*ctx_left).wiener_restore_cdf).as_mut_ptr();
    let cdf_ptr_tr_48: *mut aom_cdf_prob = ((*ctx_tr).wiener_restore_cdf).as_mut_ptr();
    let array_size_48: i32 = (::core::mem::size_of::<[aom_cdf_prob; 3]>() as i32 as usize)
        .wrapping_div(::core::mem::size_of::<aom_cdf_prob>() as usize)
        as i32;
    let num_cdfs_48: i32 = array_size_48 / (2 + 1);
    avg_cdf_symbol(
        cdf_ptr_left_48,
        cdf_ptr_tr_48,
        num_cdfs_48,
        2 + 1,
        2,
        wt_left,
        wt_tr,
    );
    let cdf_ptr_left_49: *mut aom_cdf_prob = ((*ctx_left).sgrproj_restore_cdf).as_mut_ptr();
    let cdf_ptr_tr_49: *mut aom_cdf_prob = ((*ctx_tr).sgrproj_restore_cdf).as_mut_ptr();
    let array_size_49: i32 = (::core::mem::size_of::<[aom_cdf_prob; 3]>() as i32 as usize)
        .wrapping_div(::core::mem::size_of::<aom_cdf_prob>() as usize)
        as i32;
    let num_cdfs_49: i32 = array_size_49 / (2 + 1);
    avg_cdf_symbol(
        cdf_ptr_left_49,
        cdf_ptr_tr_49,
        num_cdfs_49,
        2 + 1,
        2,
        wt_left,
        wt_tr,
    );
    let cdf_ptr_left_50: *mut aom_cdf_prob =
        ((*ctx_left).y_mode_cdf).as_mut_ptr() as *mut aom_cdf_prob;
    let cdf_ptr_tr_50: *mut aom_cdf_prob = ((*ctx_tr).y_mode_cdf).as_mut_ptr() as *mut aom_cdf_prob;
    let array_size_50: i32 = (::core::mem::size_of::<[[aom_cdf_prob; 14]; 4]>() as i32 as usize)
        .wrapping_div(::core::mem::size_of::<aom_cdf_prob>() as usize)
        as i32;
    let num_cdfs_50: i32 = array_size_50 / (INTRA_MODES as i32 + 1);
    avg_cdf_symbol(
        cdf_ptr_left_50,
        cdf_ptr_tr_50,
        num_cdfs_50,
        INTRA_MODES as i32 + 1,
        INTRA_MODES as i32,
        wt_left,
        wt_tr,
    );
    let cdf_ptr_left_51: *mut aom_cdf_prob =
        ((*ctx_left).uv_mode_cdf[0]).as_mut_ptr() as *mut aom_cdf_prob;
    let cdf_ptr_tr_51: *mut aom_cdf_prob =
        ((*ctx_tr).uv_mode_cdf[0]).as_mut_ptr() as *mut aom_cdf_prob;
    let array_size_51: i32 = (::core::mem::size_of::<[[aom_cdf_prob; 15]; 13]>() as i32 as usize)
        .wrapping_div(::core::mem::size_of::<aom_cdf_prob>() as usize)
        as i32;
    let num_cdfs_51: i32 = array_size_51 / (UV_INTRA_MODES as i32 + 1);
    avg_cdf_symbol(
        cdf_ptr_left_51,
        cdf_ptr_tr_51,
        num_cdfs_51,
        UV_INTRA_MODES as i32 + 1,
        UV_INTRA_MODES as i32 - 1,
        wt_left,
        wt_tr,
    );
    let cdf_ptr_left_52: *mut aom_cdf_prob =
        ((*ctx_left).uv_mode_cdf[1]).as_mut_ptr() as *mut aom_cdf_prob;
    let cdf_ptr_tr_52: *mut aom_cdf_prob =
        ((*ctx_tr).uv_mode_cdf[1]).as_mut_ptr() as *mut aom_cdf_prob;
    let array_size_52: i32 = (::core::mem::size_of::<[[aom_cdf_prob; 15]; 13]>() as i32 as usize)
        .wrapping_div(::core::mem::size_of::<aom_cdf_prob>() as usize)
        as i32;
    let num_cdfs_52: i32 = array_size_52 / (UV_INTRA_MODES as i32 + 1);
    avg_cdf_symbol(
        cdf_ptr_left_52,
        cdf_ptr_tr_52,
        num_cdfs_52,
        UV_INTRA_MODES as i32 + 1,
        UV_INTRA_MODES as i32,
        wt_left,
        wt_tr,
    );
    let mut i: i32 = 0;
    while i < PARTITION_CONTEXTS {
        if i < 4 {
            let cdf_ptr_left_53: *mut aom_cdf_prob =
                ((*ctx_left).partition_cdf[i as usize]).as_mut_ptr();
            let cdf_ptr_tr_53: *mut aom_cdf_prob =
                ((*ctx_tr).partition_cdf[i as usize]).as_mut_ptr();
            let array_size_53: i32 = (::core::mem::size_of::<[aom_cdf_prob; 11]>() as i32 as usize)
                .wrapping_div(::core::mem::size_of::<aom_cdf_prob>() as usize)
                as i32;
            let num_cdfs_53: i32 = array_size_53 / (10 + 1);
            avg_cdf_symbol(
                cdf_ptr_left_53,
                cdf_ptr_tr_53,
                num_cdfs_53,
                10 + 1,
                4,
                wt_left,
                wt_tr,
            );
        } else if i < 16 {
            let cdf_ptr_left_54: *mut aom_cdf_prob =
                ((*ctx_left).partition_cdf[i as usize]).as_mut_ptr();
            let cdf_ptr_tr_54: *mut aom_cdf_prob =
                ((*ctx_tr).partition_cdf[i as usize]).as_mut_ptr();
            let array_size_54: i32 = (::core::mem::size_of::<[aom_cdf_prob; 11]>() as i32 as usize)
                .wrapping_div(::core::mem::size_of::<aom_cdf_prob>() as usize)
                as i32;
            let num_cdfs_54: i32 = array_size_54 / (10 + 1);
            avg_cdf_symbol(
                cdf_ptr_left_54,
                cdf_ptr_tr_54,
                num_cdfs_54,
                10 + 1,
                10,
                wt_left,
                wt_tr,
            );
        } else {
            let cdf_ptr_left_55: *mut aom_cdf_prob =
                ((*ctx_left).partition_cdf[i as usize]).as_mut_ptr();
            let cdf_ptr_tr_55: *mut aom_cdf_prob =
                ((*ctx_tr).partition_cdf[i as usize]).as_mut_ptr();
            let array_size_55: i32 = (::core::mem::size_of::<[aom_cdf_prob; 11]>() as i32 as usize)
                .wrapping_div(::core::mem::size_of::<aom_cdf_prob>() as usize)
                as i32;
            let num_cdfs_55: i32 = array_size_55 / (10 + 1);
            avg_cdf_symbol(
                cdf_ptr_left_55,
                cdf_ptr_tr_55,
                num_cdfs_55,
                10 + 1,
                8,
                wt_left,
                wt_tr,
            );
        }
        i += 1;
    }
    let cdf_ptr_left_56: *mut aom_cdf_prob =
        ((*ctx_left).switchable_interp_cdf).as_mut_ptr() as *mut aom_cdf_prob;
    let cdf_ptr_tr_56: *mut aom_cdf_prob =
        ((*ctx_tr).switchable_interp_cdf).as_mut_ptr() as *mut aom_cdf_prob;
    let array_size_56: i32 = (::core::mem::size_of::<[[aom_cdf_prob; 4]; 16]>() as i32 as usize)
        .wrapping_div(::core::mem::size_of::<aom_cdf_prob>() as usize)
        as i32;
    let num_cdfs_56: i32 = array_size_56 / (SWITCHABLE_FILTERS as i32 + 1);
    avg_cdf_symbol(
        cdf_ptr_left_56,
        cdf_ptr_tr_56,
        num_cdfs_56,
        SWITCHABLE_FILTERS as i32 + 1,
        SWITCHABLE_FILTERS as i32,
        wt_left,
        wt_tr,
    );
    let cdf_ptr_left_57: *mut aom_cdf_prob =
        ((*ctx_left).kf_y_cdf).as_mut_ptr() as *mut aom_cdf_prob;
    let cdf_ptr_tr_57: *mut aom_cdf_prob = ((*ctx_tr).kf_y_cdf).as_mut_ptr() as *mut aom_cdf_prob;
    let array_size_57: i32 =
        (::core::mem::size_of::<[[[aom_cdf_prob; 14]; 5]; 5]>() as i32 as usize)
            .wrapping_div(::core::mem::size_of::<aom_cdf_prob>() as usize) as i32;
    let num_cdfs_57: i32 = array_size_57 / (INTRA_MODES as i32 + 1);
    avg_cdf_symbol(
        cdf_ptr_left_57,
        cdf_ptr_tr_57,
        num_cdfs_57,
        INTRA_MODES as i32 + 1,
        INTRA_MODES as i32,
        wt_left,
        wt_tr,
    );
    let cdf_ptr_left_58: *mut aom_cdf_prob =
        ((*ctx_left).angle_delta_cdf).as_mut_ptr() as *mut aom_cdf_prob;
    let cdf_ptr_tr_58: *mut aom_cdf_prob =
        ((*ctx_tr).angle_delta_cdf).as_mut_ptr() as *mut aom_cdf_prob;
    let array_size_58: i32 = (::core::mem::size_of::<[[aom_cdf_prob; 8]; 8]>() as i32 as usize)
        .wrapping_div(::core::mem::size_of::<aom_cdf_prob>() as usize)
        as i32;
    let num_cdfs_58: i32 = array_size_58 / (2 * 3 + 1 + 1);
    avg_cdf_symbol(
        cdf_ptr_left_58,
        cdf_ptr_tr_58,
        num_cdfs_58,
        2 * 3 + 1 + 1,
        2 * 3 + 1,
        wt_left,
        wt_tr,
    );
    let cdf_ptr_left_59: *mut aom_cdf_prob =
        ((*ctx_left).tx_size_cdf[0]).as_mut_ptr() as *mut aom_cdf_prob;
    let cdf_ptr_tr_59: *mut aom_cdf_prob =
        ((*ctx_tr).tx_size_cdf[0]).as_mut_ptr() as *mut aom_cdf_prob;
    let array_size_59: i32 = (::core::mem::size_of::<[[aom_cdf_prob; 4]; 3]>() as i32 as usize)
        .wrapping_div(::core::mem::size_of::<aom_cdf_prob>() as usize)
        as i32;
    let num_cdfs_59: i32 = array_size_59 / (2 + 1 + 1);
    avg_cdf_symbol(
        cdf_ptr_left_59,
        cdf_ptr_tr_59,
        num_cdfs_59,
        2 + 1 + 1,
        2,
        wt_left,
        wt_tr,
    );
    let cdf_ptr_left_60: *mut aom_cdf_prob =
        ((*ctx_left).tx_size_cdf[1]).as_mut_ptr() as *mut aom_cdf_prob;
    let cdf_ptr_tr_60: *mut aom_cdf_prob =
        ((*ctx_tr).tx_size_cdf[1]).as_mut_ptr() as *mut aom_cdf_prob;
    let array_size_60: i32 = (::core::mem::size_of::<[[aom_cdf_prob; 4]; 3]>() as i32 as usize)
        .wrapping_div(::core::mem::size_of::<aom_cdf_prob>() as usize)
        as i32;
    let num_cdfs_60: i32 = array_size_60 / (2 + 1 + 1);
    avg_cdf_symbol(
        cdf_ptr_left_60,
        cdf_ptr_tr_60,
        num_cdfs_60,
        2 + 1 + 1,
        2 + 1,
        wt_left,
        wt_tr,
    );
    let cdf_ptr_left_61: *mut aom_cdf_prob =
        ((*ctx_left).tx_size_cdf[2]).as_mut_ptr() as *mut aom_cdf_prob;
    let cdf_ptr_tr_61: *mut aom_cdf_prob =
        ((*ctx_tr).tx_size_cdf[2]).as_mut_ptr() as *mut aom_cdf_prob;
    let array_size_61: i32 = (::core::mem::size_of::<[[aom_cdf_prob; 4]; 3]>() as i32 as usize)
        .wrapping_div(::core::mem::size_of::<aom_cdf_prob>() as usize)
        as i32;
    let num_cdfs_61: i32 = array_size_61 / (2 + 1 + 1);
    avg_cdf_symbol(
        cdf_ptr_left_61,
        cdf_ptr_tr_61,
        num_cdfs_61,
        2 + 1 + 1,
        2 + 1,
        wt_left,
        wt_tr,
    );
    let cdf_ptr_left_62: *mut aom_cdf_prob =
        ((*ctx_left).tx_size_cdf[3]).as_mut_ptr() as *mut aom_cdf_prob;
    let cdf_ptr_tr_62: *mut aom_cdf_prob =
        ((*ctx_tr).tx_size_cdf[3]).as_mut_ptr() as *mut aom_cdf_prob;
    let array_size_62: i32 = (::core::mem::size_of::<[[aom_cdf_prob; 4]; 3]>() as i32 as usize)
        .wrapping_div(::core::mem::size_of::<aom_cdf_prob>() as usize)
        as i32;
    let num_cdfs_62: i32 = array_size_62 / (2 + 1 + 1);
    avg_cdf_symbol(
        cdf_ptr_left_62,
        cdf_ptr_tr_62,
        num_cdfs_62,
        2 + 1 + 1,
        2 + 1,
        wt_left,
        wt_tr,
    );
    let cdf_ptr_left_63: *mut aom_cdf_prob = ((*ctx_left).delta_q_cdf).as_mut_ptr();
    let cdf_ptr_tr_63: *mut aom_cdf_prob = ((*ctx_tr).delta_q_cdf).as_mut_ptr();
    let array_size_63: i32 = (::core::mem::size_of::<[aom_cdf_prob; 5]>() as i32 as usize)
        .wrapping_div(::core::mem::size_of::<aom_cdf_prob>() as usize)
        as i32;
    let num_cdfs_63: i32 = array_size_63 / (3 + 1 + 1);
    avg_cdf_symbol(
        cdf_ptr_left_63,
        cdf_ptr_tr_63,
        num_cdfs_63,
        3 + 1 + 1,
        3 + 1,
        wt_left,
        wt_tr,
    );
    let cdf_ptr_left_64: *mut aom_cdf_prob = ((*ctx_left).delta_lf_cdf).as_mut_ptr();
    let cdf_ptr_tr_64: *mut aom_cdf_prob = ((*ctx_tr).delta_lf_cdf).as_mut_ptr();
    let array_size_64: i32 = (::core::mem::size_of::<[aom_cdf_prob; 5]>() as i32 as usize)
        .wrapping_div(::core::mem::size_of::<aom_cdf_prob>() as usize)
        as i32;
    let num_cdfs_64: i32 = array_size_64 / (3 + 1 + 1);
    avg_cdf_symbol(
        cdf_ptr_left_64,
        cdf_ptr_tr_64,
        num_cdfs_64,
        3 + 1 + 1,
        3 + 1,
        wt_left,
        wt_tr,
    );
    let mut i_0: i32 = 0;
    while i_0 < FRAME_LF_COUNT {
        let cdf_ptr_left_65: *mut aom_cdf_prob =
            ((*ctx_left).delta_lf_multi_cdf[i_0 as usize]).as_mut_ptr();
        let cdf_ptr_tr_65: *mut aom_cdf_prob =
            ((*ctx_tr).delta_lf_multi_cdf[i_0 as usize]).as_mut_ptr();
        let array_size_65: i32 = (::core::mem::size_of::<[aom_cdf_prob; 5]>() as i32 as usize)
            .wrapping_div(::core::mem::size_of::<aom_cdf_prob>() as usize)
            as i32;
        let num_cdfs_65: i32 = array_size_65 / (3 + 1 + 1);
        avg_cdf_symbol(
            cdf_ptr_left_65,
            cdf_ptr_tr_65,
            num_cdfs_65,
            3 + 1 + 1,
            3 + 1,
            wt_left,
            wt_tr,
        );
        i_0 += 1;
    }
    let cdf_ptr_left_66: *mut aom_cdf_prob =
        ((*ctx_left).intra_ext_tx_cdf[1]).as_mut_ptr() as *mut aom_cdf_prob;
    let cdf_ptr_tr_66: *mut aom_cdf_prob =
        ((*ctx_tr).intra_ext_tx_cdf[1]).as_mut_ptr() as *mut aom_cdf_prob;
    let array_size_66: i32 =
        (::core::mem::size_of::<[[[aom_cdf_prob; 17]; 13]; 4]>() as i32 as usize)
            .wrapping_div(::core::mem::size_of::<aom_cdf_prob>() as usize) as i32;
    let num_cdfs_66: i32 = array_size_66 / (TX_TYPES as i32 + 1);
    avg_cdf_symbol(
        cdf_ptr_left_66,
        cdf_ptr_tr_66,
        num_cdfs_66,
        TX_TYPES as i32 + 1,
        7,
        wt_left,
        wt_tr,
    );
    let cdf_ptr_left_67: *mut aom_cdf_prob =
        ((*ctx_left).intra_ext_tx_cdf[2]).as_mut_ptr() as *mut aom_cdf_prob;
    let cdf_ptr_tr_67: *mut aom_cdf_prob =
        ((*ctx_tr).intra_ext_tx_cdf[2]).as_mut_ptr() as *mut aom_cdf_prob;
    let array_size_67: i32 =
        (::core::mem::size_of::<[[[aom_cdf_prob; 17]; 13]; 4]>() as i32 as usize)
            .wrapping_div(::core::mem::size_of::<aom_cdf_prob>() as usize) as i32;
    let num_cdfs_67: i32 = array_size_67 / (TX_TYPES as i32 + 1);
    avg_cdf_symbol(
        cdf_ptr_left_67,
        cdf_ptr_tr_67,
        num_cdfs_67,
        TX_TYPES as i32 + 1,
        5,
        wt_left,
        wt_tr,
    );
    let cdf_ptr_left_68: *mut aom_cdf_prob =
        ((*ctx_left).inter_ext_tx_cdf[1]).as_mut_ptr() as *mut aom_cdf_prob;
    let cdf_ptr_tr_68: *mut aom_cdf_prob =
        ((*ctx_tr).inter_ext_tx_cdf[1]).as_mut_ptr() as *mut aom_cdf_prob;
    let array_size_68: i32 = (::core::mem::size_of::<[[aom_cdf_prob; 17]; 4]>() as i32 as usize)
        .wrapping_div(::core::mem::size_of::<aom_cdf_prob>() as usize)
        as i32;
    let num_cdfs_68: i32 = array_size_68 / (TX_TYPES as i32 + 1);
    avg_cdf_symbol(
        cdf_ptr_left_68,
        cdf_ptr_tr_68,
        num_cdfs_68,
        TX_TYPES as i32 + 1,
        16,
        wt_left,
        wt_tr,
    );
    let cdf_ptr_left_69: *mut aom_cdf_prob =
        ((*ctx_left).inter_ext_tx_cdf[2]).as_mut_ptr() as *mut aom_cdf_prob;
    let cdf_ptr_tr_69: *mut aom_cdf_prob =
        ((*ctx_tr).inter_ext_tx_cdf[2]).as_mut_ptr() as *mut aom_cdf_prob;
    let array_size_69: i32 = (::core::mem::size_of::<[[aom_cdf_prob; 17]; 4]>() as i32 as usize)
        .wrapping_div(::core::mem::size_of::<aom_cdf_prob>() as usize)
        as i32;
    let num_cdfs_69: i32 = array_size_69 / (TX_TYPES as i32 + 1);
    avg_cdf_symbol(
        cdf_ptr_left_69,
        cdf_ptr_tr_69,
        num_cdfs_69,
        TX_TYPES as i32 + 1,
        12,
        wt_left,
        wt_tr,
    );
    let cdf_ptr_left_70: *mut aom_cdf_prob =
        ((*ctx_left).inter_ext_tx_cdf[3]).as_mut_ptr() as *mut aom_cdf_prob;
    let cdf_ptr_tr_70: *mut aom_cdf_prob =
        ((*ctx_tr).inter_ext_tx_cdf[3]).as_mut_ptr() as *mut aom_cdf_prob;
    let array_size_70: i32 = (::core::mem::size_of::<[[aom_cdf_prob; 17]; 4]>() as i32 as usize)
        .wrapping_div(::core::mem::size_of::<aom_cdf_prob>() as usize)
        as i32;
    let num_cdfs_70: i32 = array_size_70 / (TX_TYPES as i32 + 1);
    avg_cdf_symbol(
        cdf_ptr_left_70,
        cdf_ptr_tr_70,
        num_cdfs_70,
        TX_TYPES as i32 + 1,
        2,
        wt_left,
        wt_tr,
    );
    let cdf_ptr_left_71: *mut aom_cdf_prob = ((*ctx_left).cfl_sign_cdf).as_mut_ptr();
    let cdf_ptr_tr_71: *mut aom_cdf_prob = ((*ctx_tr).cfl_sign_cdf).as_mut_ptr();
    let array_size_71: i32 = (::core::mem::size_of::<[aom_cdf_prob; 9]>() as i32 as usize)
        .wrapping_div(::core::mem::size_of::<aom_cdf_prob>() as usize)
        as i32;
    let num_cdfs_71: i32 = array_size_71 / (CFL_SIGNS as i32 * CFL_SIGNS as i32 - 1 + 1);
    avg_cdf_symbol(
        cdf_ptr_left_71,
        cdf_ptr_tr_71,
        num_cdfs_71,
        CFL_SIGNS as i32 * CFL_SIGNS as i32 - 1 + 1,
        CFL_SIGNS as i32 * CFL_SIGNS as i32 - 1,
        wt_left,
        wt_tr,
    );
    let cdf_ptr_left_72: *mut aom_cdf_prob =
        ((*ctx_left).cfl_alpha_cdf).as_mut_ptr() as *mut aom_cdf_prob;
    let cdf_ptr_tr_72: *mut aom_cdf_prob =
        ((*ctx_tr).cfl_alpha_cdf).as_mut_ptr() as *mut aom_cdf_prob;
    let array_size_72: i32 = (::core::mem::size_of::<[[aom_cdf_prob; 17]; 6]>() as i32 as usize)
        .wrapping_div(::core::mem::size_of::<aom_cdf_prob>() as usize)
        as i32;
    let num_cdfs_72: i32 = array_size_72 / ((1 << 4) + 1);
    avg_cdf_symbol(
        cdf_ptr_left_72,
        cdf_ptr_tr_72,
        num_cdfs_72,
        (1 << 4) + 1,
        1 << 4,
        wt_left,
        wt_tr,
    );
}
unsafe extern "C-unwind" fn check_neighbor_blocks(
    mi: *mut *mut MB_MODE_INFO,
    mi_stride: i32,
    tile_info: *const TileInfo,
    mi_row: i32,
    mi_col: i32,
) -> i32 {
    let mut is_above_low_motion: i32 = 1;
    let mut is_left_low_motion: i32 = 1;
    let thr: i32 = 24;
    if mi_row > (*tile_info).mi_row_start {
        let above_mbmi: *const MB_MODE_INFO = *mi.offset(-mi_stride as isize);
        let above_mv: int_mv = (*above_mbmi).mv[0];
        if (*above_mbmi).mode as i32 >= INTRA_MODE_END as i32
            && (abs(above_mv.as_mv.row as i32) > thr || abs(above_mv.as_mv.col as i32) > thr)
        {
            is_above_low_motion = 0;
        }
    }
    if mi_col > (*tile_info).mi_col_start {
        let left_mbmi: *const MB_MODE_INFO = *mi.offset(-1 as isize);
        let left_mv: int_mv = (*left_mbmi).mv[0];
        if (*left_mbmi).mode as i32 >= INTRA_MODE_END as i32
            && (abs(left_mv.as_mv.row as i32) > thr || abs(left_mv.as_mv.col as i32) > thr)
        {
            is_left_low_motion = 0;
        }
    }
    return (is_above_low_motion != 0 && is_left_low_motion != 0) as i32;
}
unsafe extern "C-unwind" fn fast_detect_non_zero_motion(
    cpi: *mut AV1_COMP,
    src_y: *const u8,
    src_ystride: i32,
    last_src_y: *const u8,
    last_src_ystride: i32,
    mi_row: i32,
    mi_col: i32,
) -> i32 {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let bsize: BLOCK_SIZE = (*(*cm).seq_params).sb_size;
    let mut blk_sad: u32 = i32::MAX as u32;
    if !((*cpi).src_sad_blk_64x64).is_null() {
        let sb_size_by_mb: i32 = if bsize as i32 == BLOCK_128X128 as i32 {
            (*(*cm).seq_params).mib_size >> 1
        } else {
            (*(*cm).seq_params).mib_size
        };
        let sb_cols: i32 = ((*cm).mi_params.mi_cols + sb_size_by_mb - 1) / sb_size_by_mb;
        let sbi_col: i32 = mi_col / sb_size_by_mb;
        let sbi_row: i32 = mi_row / sb_size_by_mb;
        blk_sad = *((*cpi).src_sad_blk_64x64).offset((sbi_col + sbi_row * sb_cols) as isize) as u32;
    } else {
        blk_sad = ((*(*cpi).ppi).fn_ptr[bsize as usize].sdf).expect("non-null function pointer")(
            src_y,
            src_ystride,
            last_src_y,
            last_src_ystride,
        );
    }
    let search_pos: [*const u8; 4] = [
        last_src_y.offset(-(last_src_ystride as isize)),
        last_src_y.offset(-(1 as isize)),
        last_src_y.offset(1),
        last_src_y.offset(last_src_ystride as isize),
    ];
    let mut sad_arr: [u32; 4] = [0; 4];
    ((*(*cpi).ppi).fn_ptr[bsize as usize].sdx4df).expect("non-null function pointer")(
        src_y,
        src_ystride,
        search_pos.as_ptr(),
        last_src_ystride,
        sad_arr.as_mut_ptr(),
    );
    blk_sad = blk_sad.wrapping_mul(5 as u32) >> 3;
    return (blk_sad < sad_arr[0]
        && blk_sad < sad_arr[1]
        && blk_sad < sad_arr[2]
        && blk_sad < sad_arr[3]) as i32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_source_content_sb")]
pub unsafe extern "C-unwind" fn av1_source_content_sb(
    cpi: *mut AV1_COMP,
    x: *mut MACROBLOCK,
    tile_data: *mut TileDataEnc,
    mi_row: i32,
    mi_col: i32,
) {
    if (*(*cpi).last_source).c2rust_unnamed.c2rust_unnamed.y_width
        != (*(*cpi).source).c2rust_unnamed.c2rust_unnamed.y_width
        || (*(*cpi).last_source)
            .c2rust_unnamed_0
            .c2rust_unnamed
            .y_height
            != (*(*cpi).source).c2rust_unnamed_0.c2rust_unnamed.y_height
    {
        return;
    }
    if (*(*x).e_mbd.cur_buf).flags & YV12_FLAG_HIGHBITDEPTH != 0 {
        return;
    }
    let mut tmp_sse: u32 = 0;
    let mut tmp_variance: u32 = 0;
    let bsize: BLOCK_SIZE = (*(*cpi).common.seq_params).sb_size;
    let mut src_y: *mut u8 = (*(*cpi).source).c2rust_unnamed_4.c2rust_unnamed.y_buffer;
    let src_ystride: i32 = (*(*cpi).source).c2rust_unnamed_3.c2rust_unnamed.y_stride;
    let src_offset: i32 = src_ystride * (mi_row << 2) + (mi_col << 2);
    let mut last_src_y: *mut u8 = (*(*cpi).last_source)
        .c2rust_unnamed_4
        .c2rust_unnamed
        .y_buffer;
    let last_src_ystride: i32 = (*(*cpi).last_source)
        .c2rust_unnamed_3
        .c2rust_unnamed
        .y_stride;
    let last_src_offset: i32 = last_src_ystride * (mi_row << 2) + (mi_col << 2);
    let mut avg_source_sse_threshold_verylow: u64 = 10000 as u64;
    let mut avg_source_sse_threshold_low: [u64; 2] = [100000 as u64, 36000 as u64];
    let mut avg_source_sse_threshold_high: u64 = 1000000 as u64;
    if (*cpi).sf.rt_sf.increase_source_sad_thresh != 0 {
        avg_source_sse_threshold_high = avg_source_sse_threshold_high << 1;
        avg_source_sse_threshold_low[0] = avg_source_sse_threshold_low[0] << 1;
        avg_source_sse_threshold_verylow = avg_source_sse_threshold_verylow << 1;
    }
    let sum_sq_thresh: u64 = 10000 as u64;
    src_y = src_y.offset(src_offset as isize);
    last_src_y = last_src_y.offset(last_src_offset as isize);
    tmp_variance = ((*(*cpi).ppi).fn_ptr[bsize as usize].vf).expect("non-null function pointer")(
        src_y,
        src_ystride,
        last_src_y,
        last_src_ystride,
        &raw mut tmp_sse,
    );
    if (tmp_sse as u64) < avg_source_sse_threshold_low[1] {
        (*x).content_state_sb.source_sad_rd = kLowSad;
    }
    if tmp_sse == 0 as u32 {
        (*x).content_state_sb.source_sad_nonrd = kZeroSad;
        return;
    }
    if (tmp_sse as u64) < avg_source_sse_threshold_verylow {
        (*x).content_state_sb.source_sad_nonrd = kVeryLowSad;
    } else if (tmp_sse as u64) < avg_source_sse_threshold_low[0] {
        (*x).content_state_sb.source_sad_nonrd = kLowSad;
    } else if tmp_sse as u64 > avg_source_sse_threshold_high {
        (*x).content_state_sb.source_sad_nonrd = kHighSad;
    }
    if tmp_variance < tmp_sse >> 1 && tmp_sse.wrapping_sub(tmp_variance) as u64 > sum_sq_thresh {
        (*x).content_state_sb.lighting_change = 1;
    }
    if (tmp_sse.wrapping_sub(tmp_variance) as u64) < sum_sq_thresh >> 1 {
        (*x).content_state_sb.low_sumdiff = 1;
    }
    if tmp_sse as u64 > avg_source_sse_threshold_high.wrapping_mul(7 as u64) >> 3
        && (*x).content_state_sb.lighting_change == 0
        && (*x).content_state_sb.low_sumdiff == 0
    {
        (*x).sb_force_fixed_part = 0;
    }
    if (*cpi).sf.rt_sf.use_rtc_tf == 0
        || (*cpi).rc.high_source_sad != 0
        || (*cpi).rc.frame_source_sad > 20000 as u64
        || (*cpi).svc.number_spatial_layers > 1
    {
        return;
    }
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let nmean2: u32 = tmp_sse.wrapping_sub(tmp_variance);
    let ac_q_step: i32 = av1_ac_quant_QTX(
        (*cm).quant_params.base_qindex,
        0,
        (*(*cm).seq_params).bit_depth,
    ) as i32;
    let p_rc: *const PRIMARY_RATE_CONTROL = &raw mut (*(*cpi).ppi).p_rc;
    let avg_q_step: i32 = av1_ac_quant_QTX(
        (*p_rc).avg_frame_qindex[INTER_FRAME as i32 as usize],
        0,
        (*(*cm).seq_params).bit_depth,
    ) as i32;
    let threshold: u32 = (if (*cpi).sf.rt_sf.use_rtc_tf == 1 {
        clamp(avg_q_step, 250, 1000) * ac_q_step
    } else {
        250 * ac_q_step
    }) as u32;
    if tmp_variance <= threshold && nmean2 <= 15 as u32 {
        let mi: *mut *mut MB_MODE_INFO = ((*cm).mi_params.mi_grid_base).offset(get_mi_grid_idx(
            &raw mut (*cm).mi_params,
            mi_row,
            mi_col,
        ) as isize);
        let tile_info: *const TileInfo = &raw mut (*tile_data).tile_info;
        let is_neighbor_blocks_low_motion: i32 =
            check_neighbor_blocks(mi, (*cm).mi_params.mi_stride, tile_info, mi_row, mi_col) as i32;
        if is_neighbor_blocks_low_motion == 0 {
            return;
        }
        let is_this_blk_low_motion: i32 = fast_detect_non_zero_motion(
            cpi,
            src_y,
            src_ystride,
            last_src_y,
            last_src_ystride,
            mi_row,
            mi_col,
        ) as i32;
        if is_this_blk_low_motion == 0 {
            return;
        }
        let shift_x: [i32; 2] = [0, (*(*cpi).source).subsampling_x];
        let shift_y: [i32; 2] = [0, (*(*cpi).source).subsampling_y];
        let h: u8 = block_size_high[bsize as usize];
        let w: u8 = block_size_wide[bsize as usize];
        let mut plane: i32 = 0;
        while plane < av1_num_planes(cm) {
            let mut src: *mut u8 = (*(*cpi).source).c2rust_unnamed_4.buffers[plane as usize];
            let src_stride: i32 =
                (*(*cpi).source).c2rust_unnamed_3.strides[(plane != 0) as i32 as usize];
            let mut last_src: *mut u8 =
                (*(*cpi).last_source).c2rust_unnamed_4.buffers[plane as usize];
            let last_src_stride: i32 =
                (*(*cpi).last_source).c2rust_unnamed_3.strides[(plane != 0) as i32 as usize];
            src = src.offset(
                (src_stride * (mi_row << 2 - shift_y[(plane != 0) as i32 as usize])
                    + (mi_col << 2 - shift_x[(plane != 0) as i32 as usize]))
                    as isize,
            );
            last_src = last_src.offset(
                (last_src_stride * (mi_row << 2 - shift_y[(plane != 0) as i32 as usize])
                    + (mi_col << 2 - shift_x[(plane != 0) as i32 as usize]))
                    as isize,
            );
            let mut i: i32 = 0;
            while i < h as i32 >> shift_y[(plane != 0) as i32 as usize] {
                let mut j: i32 = 0;
                while j < w as i32 >> shift_x[(plane != 0) as i32 as usize] {
                    *src.offset(j as isize) = (*last_src.offset(j as isize) as i32
                        + *src.offset(j as isize) as i32
                        >> 1) as u8;
                    j += 1;
                }
                src = src.offset(src_stride as isize);
                last_src = last_src.offset(last_src_stride as isize);
                i += 1;
            }
            plane += 1;
        }
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_reset_mbmi")]
pub unsafe extern "C-unwind" fn av1_reset_mbmi(
    mi_params: *mut CommonModeInfoParams,
    sb_size: BLOCK_SIZE,
    mi_row: i32,
    mi_col: i32,
) {
    let sb_size_mi: i32 = mi_size_wide[sb_size as usize] as i32;
    let mi_alloc_size_1d: i32 = mi_size_wide[(*mi_params).mi_alloc_bsize as usize] as i32;
    let sb_size_alloc_mi: i32 = mi_size_wide[sb_size as usize] as i32 / mi_alloc_size_1d;
    if cfg!(debug_assertions) as i32 != 0 && !((*mi_params).mi_alloc_stride % sb_size_alloc_mi == 0)
    {
        crate::platform::ferrisma_assert_fail(
            b"mi_params->mi_alloc_stride % sb_size_alloc_mi == 0 && \"mi is not allocated as a multiple of sb!\"\0"
                as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encodeframe_utils.c\0" as *const u8
                as *const core::ffi::c_char,
            1451 as u32,
            (::core::mem::transmute::<
                [u8; 15],
                [core::ffi::c_char; 15],
            >(*b"av1_reset_mbmi\0"))
                .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !((*mi_params).mi_stride % sb_size_mi == 0) {
        crate::platform::ferrisma_assert_fail(
            b"mi_params->mi_stride % sb_size_mi == 0 && \"mi_grid_base is not allocated as a multiple of sb!\"\0"
                as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encodeframe_utils.c\0" as *const u8
                as *const core::ffi::c_char,
            1453 as u32,
            (::core::mem::transmute::<
                [u8; 15],
                [core::ffi::c_char; 15],
            >(*b"av1_reset_mbmi\0"))
                .as_ptr(),
        );
    } else {
    };
    let mi_rows: i32 = mi_size_high[sb_size as usize] as i32;
    let mut cur_mi_row: i32 = 0;
    while cur_mi_row < mi_rows {
        if cfg!(debug_assertions) as i32 != 0
            && !(get_mi_grid_idx(mi_params, 0, mi_col + mi_alloc_size_1d) < (*mi_params).mi_stride)
        {
            crate::platform::ferrisma_assert_fail(
                b"get_mi_grid_idx(mi_params, 0, mi_col + mi_alloc_size_1d) < mi_params->mi_stride\0"
                    as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/encodeframe_utils.c\0" as *const u8
                    as *const core::ffi::c_char,
                1458 as u32,
                (::core::mem::transmute::<[u8; 15], [core::ffi::c_char; 15]>(*b"av1_reset_mbmi\0"))
                    .as_ptr(),
            );
        } else {
        };
        let mi_grid_idx: i32 = get_mi_grid_idx(mi_params, mi_row + cur_mi_row, mi_col) as i32;
        let alloc_mi_idx: i32 = get_alloc_mi_idx(mi_params, mi_row + cur_mi_row, mi_col) as i32;
        memset(
            &raw mut *((*mi_params).mi_grid_base).offset(mi_grid_idx as isize)
                as *mut *mut MB_MODE_INFO as *mut core::ffi::c_void,
            0,
            (sb_size_mi as usize)
                .wrapping_mul(::core::mem::size_of::<*mut MB_MODE_INFO>() as usize),
        );
        memset(
            &raw mut *((*mi_params).tx_type_map).offset(mi_grid_idx as isize) as *mut TX_TYPE
                as *mut core::ffi::c_void,
            0,
            (sb_size_mi as usize).wrapping_mul(::core::mem::size_of::<TX_TYPE>() as usize),
        );
        if cur_mi_row % mi_alloc_size_1d == 0 {
            memset(
                &raw mut *((*mi_params).mi_alloc).offset(alloc_mi_idx as isize) as *mut MB_MODE_INFO
                    as *mut core::ffi::c_void,
                0,
                (sb_size_alloc_mi as usize)
                    .wrapping_mul(::core::mem::size_of::<MB_MODE_INFO>() as usize),
            );
        }
        cur_mi_row += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_backup_sb_state")]
pub unsafe extern "C-unwind" fn av1_backup_sb_state(
    sb_fp_stats: *mut SB_FIRST_PASS_STATS,
    cpi: *const AV1_COMP,
    td: *mut ThreadData,
    tile_data: *const TileDataEnc,
    mi_row: i32,
    mi_col: i32,
) {
    let x: *mut MACROBLOCK = &raw mut (*td).mb;
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let tile_info: *const TileInfo = &(*tile_data).tile_info;
    let cm: *const AV1_COMMON = &(*cpi).common;
    let num_planes: i32 = av1_num_planes(cm) as i32;
    let sb_size: BLOCK_SIZE = (*(*cm).seq_params).sb_size;
    (*xd).above_txfm_context = (*((*cm).above_contexts.txfm)
        .offset((*tile_info).tile_row as isize))
    .offset(mi_col as isize);
    (*xd).left_txfm_context = ((*xd).left_txfm_context_buffer)
        .as_mut_ptr()
        .offset((mi_row & MAX_MIB_MASK) as isize);
    av1_save_context(
        x,
        &raw mut (*sb_fp_stats).x_ctx,
        mi_row,
        mi_col,
        sb_size,
        num_planes,
    );
    (*sb_fp_stats).rd_count = (*td).rd_counts;
    (*sb_fp_stats).split_count = (*x).txfm_search_info.txb_split_count as i32;
    (*sb_fp_stats).fc = *(*td).counts;
    if (*cpi).sf.inter_sf.inter_mode_rd_model_estimation == 1 {
        memcpy(
            ((*sb_fp_stats).inter_mode_rd_models).as_mut_ptr() as *mut core::ffi::c_void,
            ((*tile_data).inter_mode_rd_models).as_ptr() as *const core::ffi::c_void,
            ::core::mem::size_of::<[InterModeRdModel; 22]>() as usize,
        );
    }
    memcpy(
        ((*sb_fp_stats).thresh_freq_fact).as_mut_ptr() as *mut core::ffi::c_void,
        ((*x).thresh_freq_fact).as_mut_ptr() as *const core::ffi::c_void,
        ::core::mem::size_of::<[[i32; 169]; 22]>() as usize,
    );
    let alloc_mi_idx: i32 = get_alloc_mi_idx(&(*cm).mi_params, mi_row, mi_col) as i32;
    (*sb_fp_stats).current_qindex =
        (*((*cm).mi_params.mi_alloc).offset(alloc_mi_idx as isize)).current_qindex;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_restore_sb_state")]
pub unsafe extern "C-unwind" fn av1_restore_sb_state(
    sb_fp_stats: *const SB_FIRST_PASS_STATS,
    cpi: *mut AV1_COMP,
    td: *mut ThreadData,
    tile_data: *mut TileDataEnc,
    mi_row: i32,
    mi_col: i32,
) {
    let x: *mut MACROBLOCK = &raw mut (*td).mb;
    let cm: *const AV1_COMMON = &raw mut (*cpi).common;
    let num_planes: i32 = av1_num_planes(cm) as i32;
    let sb_size: BLOCK_SIZE = (*(*cm).seq_params).sb_size;
    av1_restore_context(
        x,
        &(*sb_fp_stats).x_ctx,
        mi_row,
        mi_col,
        sb_size,
        num_planes,
    );
    (*td).rd_counts = (*sb_fp_stats).rd_count;
    (*x).txfm_search_info.txb_split_count = (*sb_fp_stats).split_count as u32;
    *(*td).counts = (*sb_fp_stats).fc;
    if (*cpi).sf.inter_sf.inter_mode_rd_model_estimation == 1 {
        memcpy(
            ((*tile_data).inter_mode_rd_models).as_mut_ptr() as *mut core::ffi::c_void,
            ((*sb_fp_stats).inter_mode_rd_models).as_ptr() as *const core::ffi::c_void,
            ::core::mem::size_of::<[InterModeRdModel; 22]>() as usize,
        );
    }
    memcpy(
        ((*x).thresh_freq_fact).as_mut_ptr() as *mut core::ffi::c_void,
        ((*sb_fp_stats).thresh_freq_fact).as_ptr() as *const core::ffi::c_void,
        ::core::mem::size_of::<[[i32; 169]; 22]>() as usize,
    );
    let alloc_mi_idx: i32 = get_alloc_mi_idx(&(*cm).mi_params, mi_row, mi_col) as i32;
    (*((*cm).mi_params.mi_alloc).offset(alloc_mi_idx as isize)).current_qindex =
        (*sb_fp_stats).current_qindex;
}
unsafe extern "C-unwind" fn skip_cost_update(
    seq_params: *const SequenceHeader,
    tile_info: *const TileInfo,
    mi_row: i32,
    mi_col: i32,
    upd_level: INTERNAL_COST_UPDATE_TYPE,
) -> i32 {
    if upd_level as u32 == INTERNAL_COST_UPD_SB as i32 as u32 {
        return 0;
    }
    if upd_level as u32 == INTERNAL_COST_UPD_OFF as i32 as u32 {
        return 1;
    }
    if mi_col != (*tile_info).mi_col_start {
        return 1;
    }
    if upd_level as u32 == INTERNAL_COST_UPD_SBROW_SET as i32 as u32 {
        let mib_size_log2: i32 = (*seq_params).mib_size_log2;
        let sb_row: i32 = mi_row - (*tile_info).mi_row_start >> mib_size_log2;
        let sb_size: i32 = (*seq_params).mib_size * MI_SIZE;
        let tile_height: i32 = ((*tile_info).mi_row_end - (*tile_info).mi_row_start) * MI_SIZE;
        let sb_size_update_freq_map: [i32; 2] = [2, 4];
        let update_freq_sb_rows: i32 =
            sb_size_update_freq_map[(sb_size != MAX_SB_SIZE) as i32 as usize];
        let update_freq_num_rows: i32 = sb_size * update_freq_sb_rows;
        let num_updates_per_tile: i32 =
            (tile_height + update_freq_num_rows - 1) / update_freq_num_rows;
        let num_rows_update_per_tile: i32 = num_updates_per_tile * sb_size;
        let num_sb_rows_per_update: i32 =
            (tile_height + num_rows_update_per_tile - 1) / num_rows_update_per_tile;
        if sb_row % num_sb_rows_per_update != 0 {
            return 1;
        }
    }
    return 0;
}
unsafe extern "C-unwind" fn skip_mv_cost_update(
    cpi: *mut AV1_COMP,
    tile_info: *const TileInfo,
    mi_row: i32,
    mi_col: i32,
) -> i32 {
    let cm: *const AV1_COMMON = &raw mut (*cpi).common;
    if frame_is_intra_only(cm) != 0 {
        return 1;
    }
    return skip_cost_update(
        (*cm).seq_params,
        tile_info,
        mi_row,
        mi_col,
        (*cpi).sf.inter_sf.mv_cost_upd_level,
    );
}
unsafe extern "C-unwind" fn skip_dv_cost_update(
    cpi: *mut AV1_COMP,
    tile_info: *const TileInfo,
    mi_row: i32,
    mi_col: i32,
) -> i32 {
    let cm: *const AV1_COMMON = &raw mut (*cpi).common;
    if av1_allow_intrabc(cm) == 0 || is_stat_generation_stage(cpi) != 0 {
        return 1;
    }
    return skip_cost_update(
        (*cm).seq_params,
        tile_info,
        mi_row,
        mi_col,
        (*cpi).sf.intra_sf.dv_cost_upd_level,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_set_cost_upd_freq")]
pub unsafe extern "C-unwind" fn av1_set_cost_upd_freq(
    cpi: *mut AV1_COMP,
    td: *mut ThreadData,
    tile_info: *const TileInfo,
    mi_row: i32,
    mi_col: i32,
) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let num_planes: i32 = av1_num_planes(cm) as i32;
    let x: *mut MACROBLOCK = &raw mut (*td).mb;
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    if (*cm).features.disable_cdf_update {
        return;
    }
    let mut current_block_4: u64;
    match (*cpi).sf.inter_sf.coeff_cost_upd_level as u32 {
        0 | 1 => {
            current_block_4 = 0;
        }
        2 => {
            current_block_4 = 1;
        }
        3 => {
            current_block_4 = 1;
        }
        4 => {
            current_block_4 = 2;
        }
        _ => {
            if cfg!(debug_assertions) as i32 != 0 && 0 == 0 {
                crate::platform::ferrisma_assert_fail(
                    b"0\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/encodeframe_utils.c\0" as *const u8
                        as *const core::ffi::c_char,
                    1645 as u32,
                    (::core::mem::transmute::<[u8; 22], [core::ffi::c_char; 22]>(
                        *b"av1_set_cost_upd_freq\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            current_block_4 = 0;
        }
    }
    match current_block_4 {
        1 => {
            current_block_4 = 2;
        }
        _ => {}
    }
    match current_block_4 {
        2 => {
            if !(skip_cost_update(
                (*cm).seq_params,
                tile_info,
                mi_row,
                mi_col,
                (*cpi).sf.inter_sf.coeff_cost_upd_level,
            ) != 0)
            {
                av1_fill_coeff_costs(&raw mut (*x).coeff_costs, (*xd).tile_ctx, num_planes);
            }
        }
        _ => {}
    }
    let mut current_block_7: u64;
    match (*cpi).sf.inter_sf.mode_cost_upd_level as u32 {
        0 | 1 => {
            current_block_7 = 3;
        }
        2 => {
            current_block_7 = 4;
        }
        3 => {
            current_block_7 = 4;
        }
        4 => {
            current_block_7 = 5;
        }
        _ => {
            if cfg!(debug_assertions) as i32 != 0 && 0 == 0 {
                crate::platform::ferrisma_assert_fail(
                    b"0\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/encodeframe_utils.c\0" as *const u8
                        as *const core::ffi::c_char,
                    1660 as u32,
                    (::core::mem::transmute::<[u8; 22], [core::ffi::c_char; 22]>(
                        *b"av1_set_cost_upd_freq\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            current_block_7 = 3;
        }
    }
    match current_block_7 {
        4 => {
            current_block_7 = 5;
        }
        _ => {}
    }
    match current_block_7 {
        5 => {
            if !(skip_cost_update(
                (*cm).seq_params,
                tile_info,
                mi_row,
                mi_col,
                (*cpi).sf.inter_sf.mode_cost_upd_level,
            ) != 0)
            {
                av1_fill_mode_rates(cm, &raw mut (*x).mode_costs, (*xd).tile_ctx);
            }
        }
        _ => {}
    }
    let mut current_block_10: u64;
    match (*cpi).sf.inter_sf.mv_cost_upd_level as u32 {
        0 | 1 => {
            current_block_10 = 6;
        }
        2 => {
            current_block_10 = 7;
        }
        3 => {
            current_block_10 = 7;
        }
        4 => {
            current_block_10 = 8;
        }
        _ => {
            if cfg!(debug_assertions) as i32 != 0 && 0 == 0 {
                crate::platform::ferrisma_assert_fail(
                    b"0\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/encodeframe_utils.c\0" as *const u8
                        as *const core::ffi::c_char,
                    1676 as u32,
                    (::core::mem::transmute::<[u8; 22], [core::ffi::c_char; 22]>(
                        *b"av1_set_cost_upd_freq\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            current_block_10 = 6;
        }
    }
    match current_block_10 {
        7 => {
            current_block_10 = 8;
        }
        _ => {}
    }
    match current_block_10 {
        8 => {
            if !(skip_mv_cost_update(cpi, tile_info, mi_row, mi_col) != 0) {
                av1_fill_mv_costs(
                    &raw mut (*(*xd).tile_ctx).nmvc,
                    (*cm).features.cur_frame_force_integer_mv as i32,
                    (*cm).features.allow_high_precision_mv as i32,
                    (*x).mv_costs,
                );
            }
        }
        _ => {}
    }
    let mut current_block_13: u64;
    match (*cpi).sf.intra_sf.dv_cost_upd_level as u32 {
        0 | 1 => {
            current_block_13 = 9;
        }
        2 => {
            current_block_13 = 10;
        }
        3 => {
            current_block_13 = 10;
        }
        4 => {
            current_block_13 = 11;
        }
        _ => {
            if cfg!(debug_assertions) as i32 != 0 && 0 == 0 {
                crate::platform::ferrisma_assert_fail(
                    b"0\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/encodeframe_utils.c\0" as *const u8
                        as *const core::ffi::c_char,
                    1690 as u32,
                    (::core::mem::transmute::<[u8; 22], [core::ffi::c_char; 22]>(
                        *b"av1_set_cost_upd_freq\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            current_block_13 = 9;
        }
    }
    match current_block_13 {
        10 => {
            current_block_13 = 11;
        }
        _ => {}
    }
    match current_block_13 {
        11 => {
            if !(skip_dv_cost_update(cpi, tile_info, mi_row, mi_col) != 0) {
                av1_fill_dv_costs(&raw mut (*(*xd).tile_ctx).ndvc, (*x).dv_costs);
            }
        }
        _ => {}
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_dealloc_src_diff_buf"
)]
pub unsafe extern "C-unwind" fn av1_dealloc_src_diff_buf(mb: *mut macroblock, num_planes: i32) {
    let mut plane: i32 = 0;
    while plane < num_planes {
        aom_free((*mb).plane[plane as usize].src_diff as *mut core::ffi::c_void);
        (*mb).plane[plane as usize].src_diff = 0 as *mut i16;
        plane += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_alloc_src_diff_buf"
)]
pub unsafe extern "C-unwind" fn av1_alloc_src_diff_buf(cm: *const AV1Common, mb: *mut macroblock) {
    let num_planes: i32 = av1_num_planes(cm as *const AV1_COMMON) as i32;
    #[cfg(debug_assertions)]
    {
        let mut plane: i32 = 0;
        while plane < num_planes {
            if cfg!(debug_assertions) as i32 != 0
                && !((*mb).plane[plane as usize].src_diff).is_null()
            {
                crate::platform::ferrisma_assert_fail(
                    b"!mb->plane[plane].src_diff\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/encodeframe_utils.c\0" as *const u8
                        as *const core::ffi::c_char,
                    1705 as u32,
                    (::core::mem::transmute::<[u8; 23], [core::ffi::c_char; 23]>(
                        *b"av1_alloc_src_diff_buf\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            plane += 1;
        }
    }
    let mut plane_0: i32 = 0;
    while plane_0 < num_planes {
        let subsampling_xy: i32 = if plane_0 != 0 {
            (*(*cm).seq_params).subsampling_x + (*(*cm).seq_params).subsampling_y
        } else {
            0
        };
        let sb_size: i32 = MAX_SB_SQUARE >> subsampling_xy;
        if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
            crate::platform::ferrisma_assert_fail(
                b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/encodeframe_utils.c\0" as *const u8
                    as *const core::ffi::c_char,
                1715 as u32,
                (::core::mem::transmute::<[u8; 23], [core::ffi::c_char; 23]>(
                    *b"av1_alloc_src_diff_buf\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        (*mb).plane[plane_0 as usize].src_diff = aom_memalign(
            32 as usize,
            (::core::mem::size_of::<i16>() as usize).wrapping_mul(sb_size as usize),
        ) as *mut i16;
        if ((*mb).plane[plane_0 as usize].src_diff).is_null() {
            if cfg!(debug_assertions) {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate mb->plane[plane].src_diff at %s:%d\0" as *const u8
                        as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/encodeframe_utils.c\0" as *const u8
                        as *const core::ffi::c_char,
                    1715,
                );
            } else {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate mb->plane[plane].src_diff\0" as *const u8
                        as *const core::ffi::c_char,
                );
            }
        }
        plane_0 += 1;
    }
}
