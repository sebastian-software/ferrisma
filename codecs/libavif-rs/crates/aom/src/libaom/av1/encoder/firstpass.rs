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

// Ported from upstream/aom/av1/encoder/firstpass.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::aom::aom_codec::aom_internal_error;
use crate::aom::aom_encoder::aom_codec_pkt_list_add;
use crate::aom_dsp::aom_convolve::{aom_convolve_copy_c, aom_highbd_convolve_copy_c};
use crate::aom_dsp::aom_dsp_rtcd::{
    aom_highbd_10_mse16x16, aom_mse16x16, aom_mse16x8, aom_mse8x16, aom_mse8x8,
};
#[cfg(target_arch = "aarch64")]
use crate::aom_dsp::aom_dsp_rtcd::{
    aom_highbd_10_mse16x8, aom_highbd_10_mse8x16, aom_highbd_10_mse8x8, aom_highbd_12_mse16x16,
    aom_highbd_12_mse16x8, aom_highbd_12_mse8x16, aom_highbd_12_mse8x8, aom_highbd_8_mse16x16,
    aom_highbd_8_mse16x8, aom_highbd_8_mse8x16, aom_highbd_8_mse8x8,
};
use crate::aom_dsp::variance::aom_get_mb_ss_c;
#[cfg(target_arch = "x86_64")]
use crate::aom_dsp::variance::{
    aom_highbd_10_mse16x8_c, aom_highbd_10_mse8x16_c, aom_highbd_10_mse8x8_c,
    aom_highbd_12_mse16x16_c, aom_highbd_12_mse16x8_c, aom_highbd_12_mse8x16_c,
    aom_highbd_12_mse8x8_c, aom_highbd_8_mse16x16_c, aom_highbd_8_mse16x8_c,
    aom_highbd_8_mse8x16_c, aom_highbd_8_mse8x8_c,
};
use crate::aom_mem::aom_mem::{aom_calloc, aom_free};
use crate::aom_scale::generic::yv12extend::aom_extend_frame_borders_c;
use crate::av1::common::blockd::av1_setup_block_planes;
use crate::av1::common::common_data::av1_ss_size_lookup;
use crate::av1::common::entropy::av1_default_coef_probs;
use crate::av1::common::entropymode::av1_init_mode_probs;
use crate::av1::common::entropymv::av1_init_mv_probs;
use crate::av1::common::reconinter::{av1_setup_dst_planes, av1_setup_pre_planes};
use crate::av1::common::reconintra::av1_predict_intra_block;
use crate::av1::encoder::av1_quantize::{av1_frame_init_quantizer, av1_set_quantizer};
use crate::av1::encoder::dwt::av1_haar_ac_sad_mxn_uint8_input;
use crate::av1::encoder::encodeframe::{
    av1_alloc_tile_data, av1_init_tile_data, av1_setup_src_planes,
};
use crate::av1::encoder::encodeframe_utils::{av1_alloc_src_diff_buf, av1_dealloc_src_diff_buf};
use crate::av1::encoder::encodemb::{
    av1_encode_intra_block_plane, av1_encode_sby_pass1, av1_foreach_transformed_block_in_plane,
    av1_subtract_txb,
};
use crate::av1::encoder::encoder::{av1_set_mv_search_params, av1_set_screen_content_options};
use crate::av1::encoder::encoder_utils::av1_scale_references;
use crate::av1::encoder::ethread::{
    av1_fp_encode_tiles_row_mt, av1_row_mt_sync_read, av1_row_mt_sync_read_dummy,
    av1_row_mt_sync_write, av1_row_mt_sync_write_dummy,
};
use crate::av1::encoder::mcomp::{
    av1_full_pixel_search, av1_get_mvpred_sse, av1_init_motion_compensation,
    av1_make_default_fullpel_ms_params,
};
use crate::av1::encoder::ratectrl::av1_find_qindex;
use crate::av1::encoder::rd::{av1_get_scaled_ref_frame, av1_initialize_rd_consts};
use crate::av1::encoder::reconinter_enc::av1_enc_build_inter_predictor;
use crate::av1::encoder::speed_features::av1_set_speed_features_framesize_independent;
use crate::av1::encoder::superres_scale::av1_setup_frame_size;
use crate::av1::encoder::types::*;
use crate::platform::libm::{log1p, sqrt};
use crate::types::*;
use libc::{abort, abs, fclose, fopen, fprintf, fwrite, memmove, memset, snprintf};

#[derive(Copy, Clone)]
#[repr(C)]
pub struct intra_pred_block_pass1_args {
    pub seq_params: *const SequenceHeader,
    pub x: *mut MACROBLOCK,
    pub do_border_pad: bool,
}
static mi_size_wide_log2: [u8; 22] = [
    0, 0, 1, 1, 1, 2, 2, 2, 3, 3, 3, 4, 4, 4, 5, 5, 0, 2, 1, 3, 2, 4,
];
static mi_size_high_log2: [u8; 22] = [
    0, 1, 0, 1, 2, 1, 2, 3, 2, 3, 4, 3, 4, 5, 4, 5, 2, 0, 3, 1, 4, 2,
];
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
static kZeroMv: MV = {
    let init = mv { row: 0, col: 0 };
    init
};
static kZeroFullMv: FULLPEL_MV = {
    let init = fullpel_mv { row: 0, col: 0 };
    init
};
#[inline]
unsafe extern "C-unwind" fn get_fullmv_from_mv(subpel_mv: *const MV) -> FULLPEL_MV {
    let full_mv: FULLPEL_MV = {
        let init = fullpel_mv {
            row: ((*subpel_mv).row as i32 + 3 + ((*subpel_mv).row as i32 >= 0) as i32 >> 3) as i16,
            col: ((*subpel_mv).col as i32 + 3 + ((*subpel_mv).col as i32 >= 0) as i32 >> 3) as i16,
        };
        init
    };
    return full_mv;
}
#[inline]
unsafe extern "C-unwind" fn get_mv_from_fullmv(full_mv: *const FULLPEL_MV) -> MV {
    let subpel_mv: MV = {
        let init = mv {
            row: ((*full_mv).row as i32 * 8) as i16,
            col: ((*full_mv).col as i32 * 8) as i16,
        };
        init
    };
    return subpel_mv;
}
#[inline]
unsafe extern "C-unwind" fn is_zero_mv(mv: *const MV) -> i32 {
    return (*(mv as *const u32) == 0 as u32) as i32;
}
#[inline]
unsafe extern "C-unwind" fn is_equal_mv(a: *const MV, b: *const MV) -> i32 {
    return (*(a as *const u32) == *(b as *const u32)) as i32;
}
#[inline]
unsafe extern "C-unwind" fn av1_is_valid_scale(sf: *const scale_factors) -> i32 {
    if cfg!(debug_assertions) as i32 != 0 && sf.is_null() {
        crate::platform::ferrisma_assert_fail(
            b"sf != NULL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/scale.h\0" as *const u8 as *const core::ffi::c_char,
            65 as u32,
            (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(*b"av1_is_valid_scale\0"))
                .as_ptr(),
        );
    } else {
    };
    return ((*sf).x_scale_fp != REF_INVALID_SCALE && (*sf).y_scale_fp != REF_INVALID_SCALE) as i32;
}
#[inline]
unsafe extern "C-unwind" fn av1_is_scaled(sf: *const scale_factors) -> i32 {
    if cfg!(debug_assertions) as i32 != 0 && sf.is_null() {
        crate::platform::ferrisma_assert_fail(
            b"sf != NULL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/scale.h\0" as *const u8 as *const core::ffi::c_char,
            71 as u32,
            (::core::mem::transmute::<[u8; 14], [core::ffi::c_char; 14]>(*b"av1_is_scaled\0"))
                .as_ptr(),
        );
    } else {
    };
    return (av1_is_valid_scale(sf) != 0
        && ((*sf).x_scale_fp != REF_NO_SCALE || (*sf).y_scale_fp != REF_NO_SCALE))
        as i32;
}
#[inline]
unsafe extern "C-unwind" fn is_cur_buf_hbd(xd: *const MACROBLOCKD) -> i32 {
    return if (*(*xd).cur_buf).flags & YV12_FLAG_HIGHBITDEPTH != 0 {
        1
    } else {
        0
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
unsafe extern "C-unwind" fn assign_frame_buffer_p(
    lhs_ptr: *mut *mut RefCntBuffer,
    rhs_ptr: *mut RefCntBuffer,
) {
    let old_ptr: *mut RefCntBuffer = *lhs_ptr;
    if !old_ptr.is_null() {
        if cfg!(debug_assertions) as i32 != 0 && !((*old_ptr).ref_count > 0) {
            crate::platform::ferrisma_assert_fail(
                b"old_ptr->ref_count > 0\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/common/av1_common_int.h\0" as *const u8
                    as *const core::ffi::c_char,
                1166 as u32,
                (::core::mem::transmute::<[u8; 22], [core::ffi::c_char; 22]>(
                    *b"assign_frame_buffer_p\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        (*old_ptr).ref_count -= 1;
    }
    *lhs_ptr = rhs_ptr;
    (*rhs_ptr).ref_count += 1;
}
#[inline]
unsafe extern "C-unwind" fn frame_is_intra_only(cm: *const AV1_COMMON) -> i32 {
    return ((*cm).current_frame.frame_type as i32 == KEY_FRAME as i32
        || (*cm).current_frame.frame_type as i32 == INTRA_ONLY_FRAME as i32) as i32;
}
#[inline]
unsafe extern "C-unwind" fn get_ref_frame_map_idx(
    cm: *const AV1_COMMON,
    ref_frame: MV_REFERENCE_FRAME,
) -> i32 {
    return if ref_frame as i32 >= LAST_FRAME as i32 && ref_frame as i32 <= EXTREF_FRAME as i32 {
        (*cm).remapped_ref_idx[(ref_frame as i32 - LAST_FRAME as i32) as usize]
    } else {
        INVALID_IDX
    };
}
#[inline]
unsafe extern "C-unwind" fn get_ref_frame_buf(
    cm: *const AV1_COMMON,
    ref_frame: MV_REFERENCE_FRAME,
) -> *mut RefCntBuffer {
    let map_idx: i32 = get_ref_frame_map_idx(cm, ref_frame) as i32;
    return if map_idx != INVALID_IDX {
        (*cm).ref_frame_map[map_idx as usize]
    } else {
        0 as *mut RefCntBuffer
    };
}
#[inline]
unsafe extern "C-unwind" fn get_ref_scale_factors_const(
    cm: *const AV1_COMMON,
    ref_frame: MV_REFERENCE_FRAME,
) -> *const scale_factors {
    let map_idx: i32 = get_ref_frame_map_idx(cm, ref_frame) as i32;
    return if map_idx != INVALID_IDX {
        &*((*cm).ref_scale_factors).as_ptr().offset(map_idx as isize) as *const scale_factors
    } else {
        0 as *const scale_factors
    };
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
unsafe extern "C-unwind" fn set_plane_n4(xd: *mut MACROBLOCKD, bw: i32, bh: i32, num_planes: i32) {
    let mut i: i32 = 0;
    i = 0;
    while i < num_planes {
        (*xd).plane[i as usize].width =
            (bw * MI_SIZE >> (*xd).plane[i as usize].subsampling_x) as u8;
        (*xd).plane[i as usize].height =
            (bh * MI_SIZE >> (*xd).plane[i as usize].subsampling_y) as u8;
        (*xd).plane[i as usize].width = (if (*xd).plane[i as usize].width as i32 > 4 {
            (*xd).plane[i as usize].width as i32
        } else {
            4
        }) as u8;
        (*xd).plane[i as usize].height = (if (*xd).plane[i as usize].height as i32 > 4 {
            (*xd).plane[i as usize].height as i32
        } else {
            4
        }) as u8;
        i += 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn set_mi_row_col(
    xd: *mut MACROBLOCKD,
    tile: *const TileInfo,
    mi_row: i32,
    bh: i32,
    mi_col: i32,
    bw: i32,
    mi_rows: i32,
    mi_cols: i32,
) {
    (*xd).mb_to_top_edge = -(mi_row * (1 << 2) * 8);
    (*xd).mb_to_bottom_edge = (mi_rows - bh - mi_row) * (1 << 2) * 8;
    (*xd).mb_to_left_edge = -(mi_col * (1 << 2) * 8);
    (*xd).mb_to_right_edge = (mi_cols - bw - mi_col) * (1 << 2) * 8;
    (*xd).mi_row = mi_row;
    (*xd).mi_col = mi_col;
    (*xd).up_available = mi_row > (*tile).mi_row_start;
    let ss_x: i32 = (*xd).plane[1].subsampling_x;
    let ss_y: i32 = (*xd).plane[1].subsampling_y;
    (*xd).left_available = mi_col > (*tile).mi_col_start;
    (*xd).chroma_up_available = (*xd).up_available;
    (*xd).chroma_left_available = (*xd).left_available;
    if ss_x != 0 && bw < mi_size_wide[BLOCK_8X8 as i32 as usize] as i32 {
        (*xd).chroma_left_available = mi_col - 1 > (*tile).mi_col_start;
    }
    if ss_y != 0 && bh < mi_size_high[BLOCK_8X8 as i32 as usize] as i32 {
        (*xd).chroma_up_available = mi_row - 1 > (*tile).mi_row_start;
    }
    if (*xd).up_available {
        (*xd).above_mbmi = *((*xd).mi).offset(-(*xd).mi_stride as isize);
    } else {
        (*xd).above_mbmi = 0 as *mut MB_MODE_INFO;
    }
    if (*xd).left_available {
        (*xd).left_mbmi = *((*xd).mi).offset(-1 as isize);
    } else {
        (*xd).left_mbmi = 0 as *mut MB_MODE_INFO;
    }
    let chroma_ref: i32 = ((mi_row & 0x1 != 0 || bh & 0x1 == 0 || ss_y == 0)
        && (mi_col & 0x1 != 0 || bw & 0x1 == 0 || ss_x == 0)) as i32;
    (*xd).is_chroma_ref = chroma_ref != 0;
    if chroma_ref != 0 {
        let base_mi: *mut *mut MB_MODE_INFO = &raw mut *((*xd).mi)
            .offset((-(mi_row & ss_y) * (*xd).mi_stride - (mi_col & ss_x)) as isize)
            as *mut *mut MB_MODE_INFO;
        let chroma_above_mi: *mut MB_MODE_INFO = if (*xd).chroma_up_available as i32 != 0 {
            *base_mi.offset((-(*xd).mi_stride + ss_x) as isize)
        } else {
            0 as *mut MB_MODE_INFO
        };
        (*xd).chroma_above_mbmi = chroma_above_mi;
        let chroma_left_mi: *mut MB_MODE_INFO = if (*xd).chroma_left_available as i32 != 0 {
            *base_mi.offset((ss_y * (*xd).mi_stride - 1) as isize)
        } else {
            0 as *mut MB_MODE_INFO
        };
        (*xd).chroma_left_mbmi = chroma_left_mi;
    }
    (*xd).height = bh as u8;
    (*xd).width = bw as u8;
    (*xd).is_last_vertical_rect = 0 != 0;
    if ((*xd).width as i32) < (*xd).height as i32 {
        if mi_col + (*xd).width as i32 & (*xd).height as i32 - 1 == 0 {
            (*xd).is_last_vertical_rect = 1 != 0;
        }
    }
    (*xd).is_first_horizontal_rect = 0 != 0;
    if (*xd).width as i32 > (*xd).height as i32 {
        if mi_row & (*xd).width as i32 - 1 == 0 {
            (*xd).is_first_horizontal_rect = 1 != 0;
        }
    }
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
unsafe extern "C-unwind" fn set_mi_offsets(
    mi_params: *const CommonModeInfoParams,
    xd: *mut MACROBLOCKD,
    mi_row: i32,
    mi_col: i32,
) {
    let mi_grid_idx: i32 = get_mi_grid_idx(mi_params, mi_row, mi_col) as i32;
    let mi_alloc_idx: i32 = get_alloc_mi_idx(mi_params, mi_row, mi_col) as i32;
    let fresh0 = &raw mut *((*mi_params).mi_grid_base).offset(mi_grid_idx as isize);
    *fresh0 = &raw mut *((*mi_params).mi_alloc).offset(mi_alloc_idx as isize) as *mut MB_MODE_INFO;
    (*xd).mi = ((*mi_params).mi_grid_base).offset(mi_grid_idx as isize);
    (*xd).tx_type_map = ((*mi_params).tx_type_map).offset(mi_grid_idx as isize) as *mut u8;
    (*xd).tx_type_map_stride = (*mi_params).mi_stride;
}
#[inline]
extern "C-unwind" fn get_fp_block_size(is_screen_content_type: i32) -> BLOCK_SIZE {
    return (if is_screen_content_type != 0 {
        BLOCK_8X8 as i32
    } else {
        BLOCK_16X16 as i32
    }) as BLOCK_SIZE;
}
static search_method_lookup: [SEARCH_METHODS; 9] = [
    DIAMOND as i32 as SEARCH_METHODS,
    NSTEP as i32 as SEARCH_METHODS,
    NSTEP_8PT as i32 as SEARCH_METHODS,
    CLAMPED_DIAMOND as i32 as SEARCH_METHODS,
    HEX as i32 as SEARCH_METHODS,
    BIGDIA as i32 as SEARCH_METHODS,
    BIGDIA as i32 as SEARCH_METHODS,
    BIGDIA as i32 as SEARCH_METHODS,
    BIGDIA as i32 as SEARCH_METHODS,
];
#[inline]
unsafe extern "C-unwind" fn av1_refresh_search_site_config(
    ss_cfg_buf: *mut search_site_config,
    mut search_method: SEARCH_METHODS,
    ref_stride: i32,
) {
    let level: i32 = (search_method as i32 == NSTEP_8PT as i32
        || search_method as i32 == CLAMPED_DIAMOND as i32) as i32;
    search_method = search_method_lookup[search_method as usize];
    (av1_init_motion_compensation[search_method as usize]).expect("non-null function pointer")(
        &raw mut *ss_cfg_buf.offset(search_method as isize),
        ref_stride,
        level,
    );
}
#[inline]
unsafe extern "C-unwind" fn av1_set_mv_row_limits(
    mi_params: *const CommonModeInfoParams,
    mv_limits: *mut FullMvLimits,
    mi_row: i32,
    mi_height: i32,
    border: i32,
) {
    let min1: i32 = -(mi_row * MI_SIZE + border - 2 * AOM_INTERP_EXTEND);
    let min2: i32 = -((mi_row + mi_height) * MI_SIZE + 2 * AOM_INTERP_EXTEND);
    (*mv_limits).row_min = if min1 > min2 { min1 } else { min2 };
    let max1: i32 =
        ((*mi_params).mi_rows - mi_row - mi_height) * MI_SIZE + border - 2 * AOM_INTERP_EXTEND;
    let max2: i32 = ((*mi_params).mi_rows - mi_row) * MI_SIZE + 2 * AOM_INTERP_EXTEND;
    (*mv_limits).row_max = if max1 < max2 { max1 } else { max2 };
}
#[inline]
unsafe extern "C-unwind" fn av1_set_mv_col_limits(
    mi_params: *const CommonModeInfoParams,
    mv_limits: *mut FullMvLimits,
    mi_col: i32,
    mi_width: i32,
    border: i32,
) {
    let min1: i32 = -(mi_col * MI_SIZE + border - 2 * AOM_INTERP_EXTEND);
    let min2: i32 = -((mi_col + mi_width) * MI_SIZE + 2 * AOM_INTERP_EXTEND);
    (*mv_limits).col_min = if min1 > min2 { min1 } else { min2 };
    let max1: i32 =
        ((*mi_params).mi_cols - mi_col - mi_width) * MI_SIZE + border - 2 * AOM_INTERP_EXTEND;
    let max2: i32 = ((*mi_params).mi_cols - mi_col) * MI_SIZE + 2 * AOM_INTERP_EXTEND;
    (*mv_limits).col_max = if max1 < max2 { max1 } else { max2 };
}
#[inline]
unsafe extern "C-unwind" fn get_ref_frame_yv12_buf(
    cm: *const AV1_COMMON,
    ref_frame: MV_REFERENCE_FRAME,
) -> *const YV12_BUFFER_CONFIG {
    let buf: *const RefCntBuffer = get_ref_frame_buf(cm, ref_frame);
    return if !buf.is_null() {
        &(*buf).buf
    } else {
        0 as *const YV12_BUFFER_CONFIG
    };
}
#[inline]
unsafe extern "C-unwind" fn has_no_stats_stage(cpi: *const AV1_COMP) -> i32 {
    if cfg!(debug_assertions) as i32 != 0
        && !((*(*cpi).ppi).lap_enabled != 0
            || (*cpi).compressor_stage as i32 == ENCODE_STAGE as i32)
    {
        crate::platform::ferrisma_assert_fail(
            b"IMPLIES(!cpi->ppi->lap_enabled, cpi->compressor_stage == ENCODE_STAGE)\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encoder.h\0" as *const u8 as *const core::ffi::c_char,
            4176 as u32,
            (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(*b"has_no_stats_stage\0"))
                .as_ptr(),
        );
    } else {
    };
    return ((*cpi).oxcf.pass as u32 == AOM_RC_ONE_PASS as i32 as u32
        && ((*(*cpi).ppi).lap_enabled == 0 || (*cpi).oxcf.mode as i32 == REALTIME as i32))
        as i32;
}
#[inline]
unsafe extern "C-unwind" fn is_one_pass_rt_params(cpi: *const AV1_COMP) -> i32 {
    return (has_no_stats_stage(cpi) != 0
        && (*cpi).oxcf.gf_cfg.lag_in_frames == 0
        && ((*cpi).oxcf.mode as i32 == REALTIME as i32 || (*cpi).svc.number_spatial_layers > 1))
        as i32;
}
#[inline]
unsafe extern "C-unwind" fn set_pixels_to_frame_edge(
    x: *mut MACROBLOCK,
    bw: i32,
    bh: i32,
    mi_col: i32,
    mi_row: i32,
    mi_cols: i32,
    mi_rows: i32,
    frame_width: i32,
    frame_height: i32,
    do_border_pad: bool,
) {
    let boundary_frame_width: i32 = if do_border_pad as i32 != 0 {
        frame_width
    } else {
        mi_cols << MI_SIZE_LOG2
    };
    let boundary_frame_height: i32 = if do_border_pad as i32 != 0 {
        frame_height
    } else {
        mi_rows << MI_SIZE_LOG2
    };
    (*x).pix_to_bottom_edge = boundary_frame_height - (mi_row + bh << MI_SIZE_LOG2);
    (*x).pix_to_right_edge = boundary_frame_width - (mi_col + bw << MI_SIZE_LOG2);
}
static av1_ref_frame_flag_list: [u8; 8] = [
    0,
    AOM_LAST_FLAG as i32 as u8,
    AOM_LAST2_FLAG as i32 as u8,
    AOM_LAST3_FLAG as i32 as u8,
    AOM_GOLD_FLAG as i32 as u8,
    AOM_BWD_FLAG as i32 as u8,
    AOM_ALT2_FLAG as i32 as u8,
    AOM_ALT_FLAG as i32 as u8,
];
#[inline]
extern "C-unwind" fn size_in_mi(size: i32) -> i32 {
    let aligned_size: i32 = size + ((1 << 3) - 1) & !((1 << 3) - 1);
    return aligned_size >> MI_SIZE_LOG2;
}
#[inline]
unsafe extern "C-unwind" fn release_scaled_references(cpi: *mut AV1_COMP) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let refresh_golden: bool = if (*cpi).refresh_frame.golden_frame as i32 != 0 {
        1
    } else {
        0
    } != 0;
    let mut release_golden: bool = 1 != 0;
    let mut i: i32 = 0;
    while i < INTER_REFS_PER_FRAME as i32 {
        let buf: *mut RefCntBuffer = (*cpi).scaled_ref_buf[i as usize];
        let golden_ref: i32 = (i == GOLDEN_FRAME as i32 - 1) as i32;
        if golden_ref != 0
            && is_one_pass_rt_params(cpi) != 0
            && (*(*cpi).ppi).use_svc == 0
            && !buf.is_null()
        {
            let ref_0: *const RefCntBuffer =
                get_ref_frame_buf(cm, GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME);
            let same_resoln: bool = (*buf).buf.c2rust_unnamed_1.c2rust_unnamed.y_crop_width
                == (*ref_0).buf.c2rust_unnamed_1.c2rust_unnamed.y_crop_width
                && (*buf).buf.c2rust_unnamed_2.c2rust_unnamed.y_crop_height
                    == (*ref_0).buf.c2rust_unnamed_2.c2rust_unnamed.y_crop_height;
            release_golden = refresh_golden as i32 != 0 || same_resoln as i32 != 0;
        }
        if !buf.is_null() && (golden_ref == 0 || golden_ref != 0 && release_golden as i32 != 0) {
            (*buf).ref_count -= 1;
            (*cpi).scaled_ref_buf[i as usize] = 0 as *mut RefCntBuffer;
        }
        i += 1;
    }
}
pub const FIRST_PASS_Q: f64 = 10.0f64;
pub const INTRA_MODE_PENALTY: i32 = 1024;
pub const NEW_MV_MODE_PENALTY: i32 = 32;
pub const DARK_THRESH: i32 = 64;
pub const NCOUNT_INTRA_THRESH: i32 = 8192;
pub const NCOUNT_INTRA_FACTOR: i32 = 3;
pub const INVALID_FP_STATS_TO_PREDICT_FLAT_GOP: i32 = -1;
#[inline]
unsafe extern "C-unwind" fn output_stats(
    stats: *mut FIRSTPASS_STATS,
    pktlist: *mut aom_codec_pkt_list,
) {
    let mut pkt: aom_codec_cx_pkt = aom_codec_cx_pkt {
        kind: AOM_CODEC_CX_FRAME_PKT,
        data: aom_codec_cx_pkt_data {
            frame: aom_codec_cx_pkt_frame {
                buf: 0 as *mut core::ffi::c_void,
                sz: 0,
                pts: 0,
                duration: 0,
                flags: 0,
                partition_id: 0,
                vis_frame_size: 0,
            },
        },
    };
    pkt.kind = AOM_CODEC_STATS_PKT;
    pkt.data.twopass_stats.buf = stats as *mut core::ffi::c_void;
    pkt.data.twopass_stats.sz = ::core::mem::size_of::<FIRSTPASS_STATS>() as usize as usize;
    if !pktlist.is_null() {
        aom_codec_pkt_list_add(pktlist, &raw mut pkt);
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_twopass_zero_stats"
)]
pub unsafe extern "C-unwind" fn av1_twopass_zero_stats(section: *mut FIRSTPASS_STATS) {
    (*section).frame = 0.0f64;
    (*section).weight = 0.0f64;
    (*section).intra_error = 0.0f64;
    (*section).frame_avg_wavelet_energy = 0.0f64;
    (*section).coded_error = 0.0f64;
    (*section).log_intra_error = 0.0f64;
    (*section).log_coded_error = 0.0f64;
    (*section).sr_coded_error = 0.0f64;
    (*section).lt_coded_error = 0.0f64;
    (*section).pcnt_inter = 0.0f64;
    (*section).pcnt_motion = 0.0f64;
    (*section).pcnt_second_ref = 0.0f64;
    (*section).pcnt_neutral = 0.0f64;
    (*section).intra_skip_pct = 0.0f64;
    (*section).inactive_zone_rows = 0.0f64;
    (*section).inactive_zone_cols = 0.0f64;
    (*section).MVr = 0.0f64;
    (*section).mvr_abs = 0.0f64;
    (*section).MVc = 0.0f64;
    (*section).mvc_abs = 0.0f64;
    (*section).MVrv = 0.0f64;
    (*section).MVcv = 0.0f64;
    (*section).mv_in_out_count = 0.0f64;
    (*section).new_mv_count = 0.0f64;
    (*section).count = 0.0f64;
    (*section).duration = 1.0f64;
    (*section).is_flash = 0 as i64;
    (*section).noise_var = 0 as f64;
    (*section).cor_coeff = 1.0f64;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_accumulate_stats")]
pub unsafe extern "C-unwind" fn av1_accumulate_stats(
    section: *mut FIRSTPASS_STATS,
    frame: *const FIRSTPASS_STATS,
) {
    (*section).frame += (*frame).frame;
    (*section).weight += (*frame).weight;
    (*section).intra_error += (*frame).intra_error;
    (*section).log_intra_error += log1p((*frame).intra_error);
    (*section).log_coded_error += log1p((*frame).coded_error);
    (*section).frame_avg_wavelet_energy += (*frame).frame_avg_wavelet_energy;
    (*section).coded_error += (*frame).coded_error;
    (*section).sr_coded_error += (*frame).sr_coded_error;
    (*section).lt_coded_error += (*frame).lt_coded_error;
    (*section).pcnt_inter += (*frame).pcnt_inter;
    (*section).pcnt_motion += (*frame).pcnt_motion;
    (*section).pcnt_second_ref += (*frame).pcnt_second_ref;
    (*section).pcnt_neutral += (*frame).pcnt_neutral;
    (*section).intra_skip_pct += (*frame).intra_skip_pct;
    (*section).inactive_zone_rows += (*frame).inactive_zone_rows;
    (*section).inactive_zone_cols += (*frame).inactive_zone_cols;
    (*section).MVr += (*frame).MVr;
    (*section).mvr_abs += (*frame).mvr_abs;
    (*section).MVc += (*frame).MVc;
    (*section).mvc_abs += (*frame).mvc_abs;
    (*section).MVrv += (*frame).MVrv;
    (*section).MVcv += (*frame).MVcv;
    (*section).mv_in_out_count += (*frame).mv_in_out_count;
    (*section).new_mv_count += (*frame).new_mv_count;
    (*section).count += (*frame).count;
    (*section).duration += (*frame).duration;
}
extern "C-unwind" fn get_unit_rows(fp_block_size: BLOCK_SIZE, mb_rows: i32) -> i32 {
    let height_mi_log2: i32 = mi_size_high_log2[fp_block_size as usize] as i32;
    let mb_height_mi_log2: i32 = mi_size_high_log2[BLOCK_16X16 as i32 as usize] as i32;
    if height_mi_log2 > mb_height_mi_log2 {
        return mb_rows >> height_mi_log2 - mb_height_mi_log2;
    }
    return mb_rows << mb_height_mi_log2 - height_mi_log2;
}
extern "C-unwind" fn get_unit_cols(fp_block_size: BLOCK_SIZE, mb_cols: i32) -> i32 {
    let width_mi_log2: i32 = mi_size_wide_log2[fp_block_size as usize] as i32;
    let mb_width_mi_log2: i32 = mi_size_wide_log2[BLOCK_16X16 as i32 as usize] as i32;
    if width_mi_log2 > mb_width_mi_log2 {
        return mb_cols >> width_mi_log2 - mb_width_mi_log2;
    }
    return mb_cols << mb_width_mi_log2 - width_mi_log2;
}
unsafe extern "C-unwind" fn get_num_mbs(fp_block_size: BLOCK_SIZE, num_mbs_16X16: i32) -> i32 {
    let width_mi_log2: i32 = mi_size_wide_log2[fp_block_size as usize] as i32;
    let height_mi_log2: i32 = mi_size_high_log2[fp_block_size as usize] as i32;
    let mb_width_mi_log2: i32 = mi_size_wide_log2[BLOCK_16X16 as i32 as usize] as i32;
    let mb_height_mi_log2: i32 = mi_size_high_log2[BLOCK_16X16 as i32 as usize] as i32;
    if cfg!(debug_assertions) as i32 != 0 && !(width_mi_log2 == height_mi_log2) {
        crate::platform::ferrisma_assert_fail(
            b"width_mi_log2 == height_mi_log2\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/firstpass.c\0" as *const u8 as *const core::ffi::c_char,
            183 as u32,
            (::core::mem::transmute::<[u8; 12], [core::ffi::c_char; 12]>(*b"get_num_mbs\0"))
                .as_ptr(),
        );
    } else {
    };
    if width_mi_log2 > mb_width_mi_log2 {
        return num_mbs_16X16
            >> width_mi_log2 - mb_width_mi_log2 + (height_mi_log2 - mb_height_mi_log2);
    }
    return num_mbs_16X16
        << mb_width_mi_log2 - width_mi_log2 + (mb_height_mi_log2 - height_mi_log2);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_end_first_pass")]
pub unsafe extern "C-unwind" fn av1_end_first_pass(cpi: *mut AV1_COMP) {
    if !((*(*(*cpi).ppi).twopass.stats_buf_ctx).total_stats).is_null()
        && (*(*cpi).ppi).lap_enabled == 0
    {
        output_stats(
            (*(*(*cpi).ppi).twopass.stats_buf_ctx).total_stats,
            (*(*cpi).ppi).output_pkt_list,
        );
    }
}
unsafe extern "C-unwind" fn get_block_variance_fn(bsize: BLOCK_SIZE) -> aom_variance_fn_t {
    match bsize as i32 {
        3 => return aom_mse8x8 as aom_variance_fn_t,
        5 => return aom_mse16x8 as aom_variance_fn_t,
        4 => return aom_mse8x16 as aom_variance_fn_t,
        _ => return aom_mse16x16 as aom_variance_fn_t,
    };
}
unsafe extern "C-unwind" fn get_prediction_error(
    bsize: BLOCK_SIZE,
    src: *const buf_2d,
    ref_0: *const buf_2d,
) -> u32 {
    let mut sse: u32 = 0;
    let fn_0: aom_variance_fn_t = get_block_variance_fn(bsize) as aom_variance_fn_t;
    fn_0.expect("non-null function pointer")(
        (*src).buf,
        (*src).stride,
        (*ref_0).buf,
        (*ref_0).stride,
        &raw mut sse,
    );
    return sse;
}
#[cfg(target_arch = "aarch64")]
unsafe extern "C-unwind" fn highbd_get_block_variance_fn(
    bsize: BLOCK_SIZE,
    bd: i32,
) -> aom_variance_fn_t {
    match bd {
        10 => match bsize as i32 {
            3 => return aom_highbd_10_mse8x8 as aom_variance_fn_t,
            5 => return aom_highbd_10_mse16x8 as aom_variance_fn_t,
            4 => return aom_highbd_10_mse8x16 as aom_variance_fn_t,
            _ => return aom_highbd_10_mse16x16 as aom_variance_fn_t,
        },
        12 => match bsize as i32 {
            3 => return aom_highbd_12_mse8x8 as aom_variance_fn_t,
            5 => return aom_highbd_12_mse16x8 as aom_variance_fn_t,
            4 => return aom_highbd_12_mse8x16 as aom_variance_fn_t,
            _ => return aom_highbd_12_mse16x16 as aom_variance_fn_t,
        },
        _ => match bsize as i32 {
            3 => return aom_highbd_8_mse8x8 as aom_variance_fn_t,
            5 => return aom_highbd_8_mse16x8 as aom_variance_fn_t,
            4 => return aom_highbd_8_mse8x16 as aom_variance_fn_t,
            _ => return aom_highbd_8_mse16x16 as aom_variance_fn_t,
        },
    };
}
#[cfg(target_arch = "x86_64")]
unsafe extern "C-unwind" fn highbd_get_block_variance_fn(
    bsize: BLOCK_SIZE,
    bd: i32,
) -> aom_variance_fn_t {
    match bd {
        10 => match bsize as i32 {
            3 => {
                return Some(aom_highbd_10_mse8x8_c);
            }
            5 => {
                return Some(aom_highbd_10_mse16x8_c);
            }
            4 => {
                return Some(aom_highbd_10_mse8x16_c);
            }
            _ => return aom_highbd_10_mse16x16 as aom_variance_fn_t,
        },
        12 => match bsize as i32 {
            3 => {
                return Some(aom_highbd_12_mse8x8_c);
            }
            5 => {
                return Some(aom_highbd_12_mse16x8_c);
            }
            4 => {
                return Some(aom_highbd_12_mse8x16_c);
            }
            _ => {
                return Some(aom_highbd_12_mse16x16_c);
            }
        },
        _ => match bsize as i32 {
            3 => {
                return Some(aom_highbd_8_mse8x8_c);
            }
            5 => {
                return Some(aom_highbd_8_mse16x8_c);
            }
            4 => {
                return Some(aom_highbd_8_mse8x16_c);
            }
            _ => {
                return Some(aom_highbd_8_mse16x16_c);
            }
        },
    };
}
unsafe extern "C-unwind" fn highbd_get_prediction_error(
    bsize: BLOCK_SIZE,
    src: *const buf_2d,
    ref_0: *const buf_2d,
    bd: i32,
) -> u32 {
    let mut sse: u32 = 0;
    let fn_0: aom_variance_fn_t = highbd_get_block_variance_fn(bsize, bd) as aom_variance_fn_t;
    fn_0.expect("non-null function pointer")(
        (*src).buf,
        (*src).stride,
        (*ref_0).buf,
        (*ref_0).stride,
        &raw mut sse,
    );
    return sse;
}
extern "C-unwind" fn get_search_range(width: i32, height: i32) -> i32 {
    let mut sr: i32 = 0;
    let mut dim: i32 = if width < height { width } else { height };
    dim = if dim > 1 << 2 { dim } else { 1 << 2 };
    while dim << sr < MAX_FULL_PEL_VAL {
        sr += 1;
    }
    return sr;
}
#[inline]
unsafe extern "C-unwind" fn av1_get_first_pass_search_site_config(
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    mut search_method: SEARCH_METHODS,
) -> *const search_site_config {
    let ref_stride: i32 = (*x).e_mbd.plane[0].pre[0].stride;
    let mv_search_params: *const MotionVectorSearchParams = &(*cpi).mv_search_params;
    if ref_stride
        == (*((*mv_search_params).search_site_cfg[SS_CFG_FPF as i32 as usize]).as_ptr()).stride
    {
        return ((*mv_search_params).search_site_cfg[SS_CFG_FPF as i32 as usize]).as_ptr();
    }
    search_method = search_method_lookup[search_method as usize];
    if cfg!(debug_assertions) as i32 != 0
        && !(search_method_lookup[search_method as usize] as i32 == search_method as i32)
    {
        crate::platform::ferrisma_assert_fail(
            b"search_method_lookup[search_method] == search_method && \"The search_method_lookup table should be idempotent.\"\0"
                as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/firstpass.c\0" as *const u8
                as *const core::ffi::c_char,
            286 as u32,
            (::core::mem::transmute::<
                [u8; 38],
                [core::ffi::c_char; 38],
            >(*b"av1_get_first_pass_search_site_config\0"))
                .as_ptr(),
        );
    } else {
    };
    if ref_stride != (*x).search_site_cfg_buf[search_method as usize].stride {
        av1_refresh_search_site_config(
            ((*x).search_site_cfg_buf).as_mut_ptr(),
            search_method,
            ref_stride,
        );
    }
    return ((*x).search_site_cfg_buf).as_mut_ptr();
}
#[inline]
unsafe extern "C-unwind" fn first_pass_motion_search(
    cpi: *mut AV1_COMP,
    x: *mut MACROBLOCK,
    ref_mv: *const MV,
    best_mv: *mut FULLPEL_MV,
    best_motion_err: *mut i32,
) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let start_mv: FULLPEL_MV = get_fullmv_from_mv(ref_mv);
    let mut tmp_err: i32 = 0;
    let bsize: BLOCK_SIZE = (**((*xd).mi).offset(0)).bsize;
    let new_mv_mode_penalty: i32 = NEW_MV_MODE_PENALTY;
    let sr: i32 = get_search_range((*cm).width, (*cm).height) as i32;
    let step_param: i32 = (*cpi).sf.fp_sf.reduce_mv_step_param + sr;
    let first_pass_search_sites: *const search_site_config =
        av1_get_first_pass_search_site_config(cpi, x, NSTEP as i32 as SEARCH_METHODS);
    let fine_search_interval: i32 =
        ((*cpi).is_screen_content_type != 0 && (*cm).features.allow_intrabc as i32 != 0) as i32;
    let mut ms_params: FULLPEL_MOTION_SEARCH_PARAMS = FULLPEL_MOTION_SEARCH_PARAMS {
        bsize: BLOCK_4X4,
        vfp: 0 as *const aom_variance_fn_ptr_t,
        ms_buffers: MSBuffers {
            ref_0: 0 as *const buf_2d,
            src: 0 as *const buf_2d,
            second_pred: 0 as *const u8,
            mask: 0 as *const u8,
            mask_stride: 0,
            inv_mask: 0,
            wsrc: 0 as *const i32,
            obmc_mask: 0 as *const i32,
        },
        search_method: 0,
        search_sites: 0 as *const search_site_config,
        mv_limits: FullMvLimits {
            col_min: 0,
            col_max: 0,
            row_min: 0,
            row_max: 0,
        },
        run_mesh_search: 0,
        prune_mesh_search: 0,
        mesh_search_mv_diff_threshold: 0,
        force_mesh_thresh: 0,
        mesh_patterns: [0 as *const MESH_PATTERN; 2],
        fine_search_interval: 0,
        is_intra_mode: 0,
        fast_obmc_search: 0,
        mv_cost_params: MV_COST_PARAMS {
            ref_mv: 0 as *const MV,
            full_ref_mv: fullpel_mv { row: 0, col: 0 },
            mv_cost_type: 0,
            mvjcost: 0 as *const i32,
            mvcost: [0 as *const i32; 2],
            error_per_bit: 0,
            sad_per_bit: 0,
        },
        sdf: None,
        sdx4df: None,
        sdx3df: None,
    };
    av1_make_default_fullpel_ms_params(
        &raw mut ms_params,
        cpi,
        x,
        bsize,
        ref_mv,
        start_mv,
        first_pass_search_sites as *const search_site_config,
        NSTEP as i32 as SEARCH_METHODS,
        fine_search_interval,
    );
    let mut this_best_mv: FULLPEL_MV = fullpel_mv { row: 0, col: 0 };
    let mut best_mv_stats: FULLPEL_MV_STATS = FULLPEL_MV_STATS {
        err_cost: 0,
        distortion: 0,
        sse: 0,
    };
    tmp_err = av1_full_pixel_search(
        start_mv,
        &raw mut ms_params,
        step_param,
        0 as *mut i32,
        &raw mut this_best_mv,
        &raw mut best_mv_stats,
        0 as *mut FULLPEL_MV,
    );
    if tmp_err < i32::MAX {
        let mut v_fn_ptr: aom_variance_fn_ptr_t = (*(*cpi).ppi).fn_ptr[bsize as usize];
        let ms_buffers: *const MSBuffers = &raw mut ms_params.ms_buffers;
        tmp_err = av1_get_mvpred_sse(
            &raw mut ms_params.mv_cost_params,
            this_best_mv,
            &raw mut v_fn_ptr,
            (*ms_buffers).src,
            (*ms_buffers).ref_0,
        ) + new_mv_mode_penalty;
    }
    if tmp_err < *best_motion_err {
        *best_motion_err = tmp_err;
        *best_mv = this_best_mv;
    }
}
unsafe extern "C-unwind" fn get_bsize(
    mi_params: *const CommonModeInfoParams,
    fp_block_size: BLOCK_SIZE,
    unit_row: i32,
    unit_col: i32,
) -> BLOCK_SIZE {
    let unit_width: i32 = mi_size_wide[fp_block_size as usize] as i32;
    let unit_height: i32 = mi_size_high[fp_block_size as usize] as i32;
    let is_half_width: i32 =
        (unit_width * unit_col + unit_width / 2 >= (*mi_params).mi_cols) as i32;
    let is_half_height: i32 =
        (unit_height * unit_row + unit_height / 2 >= (*mi_params).mi_rows) as i32;
    let max_dimension: i32 = if block_size_wide[fp_block_size as usize] as i32
        > block_size_high[fp_block_size as usize] as i32
    {
        block_size_wide[fp_block_size as usize] as i32
    } else {
        block_size_high[fp_block_size as usize] as i32
    };
    let mut square_block_size: i32 = 0;
    match max_dimension {
        4 => {
            square_block_size = 0;
        }
        8 => {
            square_block_size = 1;
        }
        16 => {
            square_block_size = 2;
        }
        32 => {
            square_block_size = 3;
        }
        64 => {
            square_block_size = 4;
        }
        128 => {
            square_block_size = 5;
        }
        _ => {
            if cfg!(debug_assertions) as i32 != 0 && !(0 != 0) {
                crate::platform::ferrisma_assert_fail(
                    b"0 && \"First pass block size is not supported!\"\0" as *const u8
                        as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/firstpass.c\0" as *const u8
                        as *const core::ffi::c_char,
                    356 as u32,
                    (::core::mem::transmute::<[u8; 10], [core::ffi::c_char; 10]>(*b"get_bsize\0"))
                        .as_ptr(),
                );
            } else {
            };
        }
    }
    if is_half_width != 0 && is_half_height != 0 {
        return subsize_lookup[PARTITION_SPLIT as i32 as usize][square_block_size as usize];
    } else if is_half_width != 0 {
        return subsize_lookup[PARTITION_VERT as i32 as usize][square_block_size as usize];
    } else if is_half_height != 0 {
        return subsize_lookup[PARTITION_HORZ as i32 as usize][square_block_size as usize];
    } else {
        return fp_block_size;
    };
}
unsafe extern "C-unwind" fn find_fp_qindex(bit_depth: aom_bit_depth_t) -> i32 {
    return av1_find_qindex(FIRST_PASS_Q, bit_depth, 0, QINDEX_RANGE - 1);
}
unsafe extern "C-unwind" fn raw_motion_error_stdev(
    raw_motion_err_list: *mut i32,
    raw_motion_err_counts: i32,
) -> f64 {
    let mut sum_raw_err: i64 = 0 as i64;
    let mut raw_err_avg: f64 = 0 as f64;
    let mut raw_err_stdev: f64 = 0 as f64;
    if raw_motion_err_counts == 0 {
        return 0 as f64;
    }
    let mut i: i32 = 0;
    i = 0;
    while i < raw_motion_err_counts {
        sum_raw_err += *raw_motion_err_list.offset(i as isize) as i64;
        i += 1;
    }
    raw_err_avg = sum_raw_err as f64 / raw_motion_err_counts as f64;
    i = 0;
    while i < raw_motion_err_counts {
        raw_err_stdev += (*raw_motion_err_list.offset(i as isize) as f64 - raw_err_avg)
            * (*raw_motion_err_list.offset(i as isize) as f64 - raw_err_avg);
        i += 1;
    }
    raw_err_stdev = sqrt(raw_err_stdev / raw_motion_err_counts as f64);
    return raw_err_stdev;
}
#[inline]
unsafe extern "C-unwind" fn calc_wavelet_energy(oxcf: *const AV1EncoderConfig) -> i32 {
    return ((*oxcf).q_cfg.deltaq_mode as i32 == DELTA_Q_PERCEPTUAL as i32) as i32;
}
#[inline]
unsafe extern "C-unwind" fn copy_rect(
    dst: *mut u8,
    dstride: i32,
    src: *const u8,
    sstride: i32,
    width: i32,
    height: i32,
    use_hbd: i32,
) {
    if use_hbd != 0 {
        aom_highbd_convolve_copy_c(
            ((src as usize) << 1) as *mut u16,
            sstride as isize,
            ((dst as usize) << 1) as *mut u16,
            dstride as isize,
            width,
            height,
        );
    } else {
        aom_convolve_copy_c(src, sstride as isize, dst, dstride as isize, width, height);
    };
}
unsafe extern "C-unwind" fn first_pass_intra_pred_and_calc_diff(
    plane: i32,
    block: i32,
    blk_row: i32,
    blk_col: i32,
    plane_bsize: BLOCK_SIZE,
    tx_size: TX_SIZE,
    arg: *mut core::ffi::c_void,
) {
    let args: *mut intra_pred_block_pass1_args = arg as *mut intra_pred_block_pass1_args;
    let x: *mut MACROBLOCK = (*args).x;
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let pd: *mut MACROBLOCKD_PLANE =
        &raw mut *((*xd).plane).as_mut_ptr().offset(plane as isize) as *mut MACROBLOCKD_PLANE;
    let p: *mut MACROBLOCK_PLANE =
        &raw mut *((*x).plane).as_mut_ptr().offset(plane as isize) as *mut MACROBLOCK_PLANE;
    let dst_stride: i32 = (*pd).dst.stride;
    let dst: *mut u8 = &raw mut *((*pd).dst.buf)
        .offset((blk_row * dst_stride + blk_col << MI_SIZE_LOG2) as isize)
        as *mut u8;
    let mbmi: *const MB_MODE_INFO = *((*xd).mi).offset(0);
    let seq_params: *const SequenceHeader = (*args).seq_params;
    let src_stride: i32 = (*p).src.stride;
    let src: *mut u8 = &raw mut *((*p).src.buf)
        .offset((blk_row * src_stride + blk_col << MI_SIZE_LOG2) as isize)
        as *mut u8;
    av1_predict_intra_block(
        xd,
        (*seq_params).sb_size,
        (*seq_params).enable_intra_edge_filter as i32,
        (*pd).width as i32,
        (*pd).height as i32,
        tx_size,
        (*mbmi).mode,
        0,
        0,
        FILTER_INTRA_MODES as i32 as FILTER_INTRA_MODE,
        src,
        src_stride,
        dst,
        dst_stride,
        blk_col,
        blk_row,
        plane,
    );
    av1_subtract_txb(
        x,
        plane,
        plane_bsize,
        blk_col,
        blk_row,
        tx_size,
        DCT_DCT as i32 as TX_TYPE,
        (*args).do_border_pad,
    );
}
unsafe extern "C-unwind" fn first_pass_predict_intra_block_for_luma_plane(
    seq_params: *const SequenceHeader,
    x: *mut MACROBLOCK,
    bsize: BLOCK_SIZE,
    do_border_pad: bool,
) {
    if cfg!(debug_assertions) as i32 != 0 && !((bsize as i32) < BLOCK_SIZES_ALL as i32) {
        crate::platform::ferrisma_assert_fail(
            b"bsize < BLOCK_SIZES_ALL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/firstpass.c\0" as *const u8 as *const core::ffi::c_char,
            449 as u32,
            (::core::mem::transmute::<[u8; 46], [core::ffi::c_char; 46]>(
                *b"first_pass_predict_intra_block_for_luma_plane\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let xd: *const MACROBLOCKD = &raw mut (*x).e_mbd;
    let plane: i32 = AOM_PLANE_Y;
    let pd: *const MACROBLOCKD_PLANE =
        &*((*xd).plane).as_ptr().offset(plane as isize) as *const MACROBLOCKD_PLANE;
    let ss_x: i32 = (*pd).subsampling_x;
    let ss_y: i32 = (*pd).subsampling_y;
    let plane_bsize: BLOCK_SIZE = get_plane_block_size(bsize, ss_x, ss_y) as BLOCK_SIZE;
    let dst_stride: i32 = (*pd).dst.stride;
    let dst: *mut u8 = (*pd).dst.buf;
    let p: *const MACROBLOCK_PLANE =
        &raw mut *((*x).plane).as_mut_ptr().offset(plane as isize) as *mut macroblock_plane;
    let src_stride: i32 = (*p).src.stride;
    let src: *const u8 = (*p).src.buf;
    let mut args: intra_pred_block_pass1_args = {
        let init = intra_pred_block_pass1_args {
            seq_params: seq_params,
            x: x,
            do_border_pad: do_border_pad,
        };
        init
    };
    av1_foreach_transformed_block_in_plane(
        xd,
        plane_bsize,
        plane,
        Some(first_pass_intra_pred_and_calc_diff),
        &raw mut args as *mut intra_pred_block_pass1_args as *mut core::ffi::c_void,
    );
    copy_rect(
        dst,
        dst_stride,
        src,
        src_stride,
        block_size_wide[bsize as usize] as i32,
        block_size_high[bsize as usize] as i32,
        (*seq_params).use_highbitdepth as i32,
    );
}
pub const UL_INTRA_THRESH: i32 = 50;
pub const INVALID_ROW: i32 = -1;
unsafe extern "C-unwind" fn firstpass_intra_prediction(
    cpi: *mut AV1_COMP,
    td: *mut ThreadData,
    this_frame: *mut YV12_BUFFER_CONFIG,
    tile: *const TileInfo,
    unit_row: i32,
    unit_col: i32,
    y_offset: i32,
    uv_offset: i32,
    fp_block_size: BLOCK_SIZE,
    qindex: i32,
    stats: *mut FRAME_STATS,
) -> i32 {
    let cm: *const AV1_COMMON = &raw mut (*cpi).common;
    let mi_params: *const CommonModeInfoParams = &(*cm).mi_params;
    let seq_params: *const SequenceHeader = (*cm).seq_params;
    let x: *mut MACROBLOCK = &raw mut (*td).mb;
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let unit_scale: i32 = mi_size_wide[fp_block_size as usize] as i32;
    let num_planes: i32 = av1_num_planes(cm) as i32;
    let bsize: BLOCK_SIZE = get_bsize(mi_params, fp_block_size, unit_row, unit_col) as BLOCK_SIZE;
    set_mi_offsets(mi_params, xd, unit_row * unit_scale, unit_col * unit_scale);
    (*xd).plane[0].dst.buf =
        ((*this_frame).c2rust_unnamed_4.c2rust_unnamed.y_buffer).offset(y_offset as isize);
    if num_planes > 1 {
        (*xd).plane[1].dst.buf =
            ((*this_frame).c2rust_unnamed_4.c2rust_unnamed.u_buffer).offset(uv_offset as isize);
        (*xd).plane[2].dst.buf =
            ((*this_frame).c2rust_unnamed_4.c2rust_unnamed.v_buffer).offset(uv_offset as isize);
    }
    (*xd).left_available = unit_col != 0;
    (**((*xd).mi).offset(0)).bsize = bsize;
    (**((*xd).mi).offset(0)).ref_frame[0] = INTRA_FRAME as i32 as MV_REFERENCE_FRAME;
    set_mi_row_col(
        xd,
        tile,
        unit_row * unit_scale,
        mi_size_high[bsize as usize] as i32,
        unit_col * unit_scale,
        mi_size_wide[bsize as usize] as i32,
        (*mi_params).mi_rows,
        (*mi_params).mi_cols,
    );
    set_pixels_to_frame_edge(
        x,
        mi_size_wide[bsize as usize] as i32,
        mi_size_high[bsize as usize] as i32,
        unit_col * unit_scale,
        unit_row * unit_scale,
        (*mi_params).mi_cols,
        (*mi_params).mi_rows,
        (*cm).width,
        (*cm).height,
        (*cpi).do_border_pad,
    );
    set_plane_n4(
        xd,
        mi_size_wide[bsize as usize] as i32,
        mi_size_high[bsize as usize] as i32,
        num_planes,
    );
    let fresh1 = &raw mut **((*xd).mi).offset(0);
    (*fresh1).set_segment_id(0 as u8 as u8);
    (*xd).lossless[(**((*xd).mi).offset(0)).segment_id() as usize] = (qindex == 0) as i32;
    (**((*xd).mi).offset(0)).mode = DC_PRED as i32 as PREDICTION_MODE;
    (**((*xd).mi).offset(0)).tx_size = TX_4X4 as i32 as TX_SIZE;
    (**((*xd).mi).offset(0)).skip_txfm = 0 as u8;
    if (*cpi).sf.fp_sf.disable_recon != 0 {
        first_pass_predict_intra_block_for_luma_plane(seq_params, x, bsize, (*cpi).do_border_pad);
    } else {
        av1_encode_intra_block_plane(
            cpi,
            x,
            bsize,
            0,
            DRY_RUN_NORMAL as i32 as RUN_TYPE,
            0 as TRELLIS_OPT_TYPE,
        );
    }
    let mut this_intra_error: i32 = aom_get_mb_ss_c((*x).plane[0].src_diff) as i32;
    if (*seq_params).use_highbitdepth != 0 {
        match (*seq_params).bit_depth as u32 {
            8 => {}
            10 => {
                this_intra_error >>= 4;
            }
            12 => {
                this_intra_error >>= 8;
            }
            _ => {
                if cfg!(debug_assertions) as i32 != 0 && !(0 != 0) {
                    crate::platform::ferrisma_assert_fail(
                        b"0 && \"seq_params->bit_depth should be AOM_BITS_8, \" \"AOM_BITS_10 or AOM_BITS_12\"\0"
                            as *const u8 as *const core::ffi::c_char,
                        b"upstream/aom/av1/encoder/firstpass.c\0" as *const u8
                            as *const core::ffi::c_char,
                        552 as u32,
                        (::core::mem::transmute::<
                            [u8; 27],
                            [core::ffi::c_char; 27],
                        >(*b"firstpass_intra_prediction\0"))
                            .as_ptr(),
                    );
                } else {
                };
                return -1;
            }
        }
    }
    if this_intra_error < UL_INTRA_THRESH {
        (*stats).intra_skip_count += 1;
    } else if unit_col > 0 && (*stats).image_data_start_row == INVALID_ROW {
        (*stats).image_data_start_row = unit_row;
    }
    let log_intra: f64 = log1p(this_intra_error as f64);
    if log_intra < 10.0f64 {
        (*stats).intra_factor += 1.0f64 + (10.0f64 - log_intra) * 0.05f64;
    } else {
        (*stats).intra_factor += 1.0f64;
    }
    let mut level_sample: i32 = 0;
    if (*seq_params).use_highbitdepth != 0 {
        level_sample = *((((*x).plane[0].src.buf as usize) << 1) as *mut u16).offset(0) as i32;
    } else {
        level_sample = *((*x).plane[0].src.buf).offset(0) as i32;
    }
    if (*seq_params).use_highbitdepth != 0 {
        match (*seq_params).bit_depth as u32 {
            8 => {}
            10 => {
                level_sample >>= 2;
            }
            12 => {
                level_sample >>= 4;
            }
            _ => {
                if cfg!(debug_assertions) as i32 != 0 && !(0 != 0) {
                    crate::platform::ferrisma_assert_fail(
                        b"0 && \"seq_params->bit_depth should be AOM_BITS_8, \" \"AOM_BITS_10 or AOM_BITS_12\"\0"
                            as *const u8 as *const core::ffi::c_char,
                        b"upstream/aom/av1/encoder/firstpass.c\0" as *const u8
                            as *const core::ffi::c_char,
                        585 as u32,
                        (::core::mem::transmute::<
                            [u8; 27],
                            [core::ffi::c_char; 27],
                        >(*b"firstpass_intra_prediction\0"))
                            .as_ptr(),
                    );
                } else {
                };
                return -1;
            }
        }
    }
    if level_sample < DARK_THRESH && log_intra < 9.0f64 {
        (*stats).brightness_factor += 1.0f64 + 0.01f64 * (DARK_THRESH - level_sample) as f64;
    } else {
        (*stats).brightness_factor += 1.0f64;
    }
    this_intra_error += INTRA_MODE_PENALTY;
    (*stats).intra_error += this_intra_error as i64;
    if calc_wavelet_energy(&raw mut (*cpi).oxcf) != 0 {
        let hbd: i32 = is_cur_buf_hbd(xd) as i32;
        let stride: i32 = (*x).plane[0].src.stride;
        let num_8x8_rows: i32 = block_size_high[fp_block_size as usize] as i32 / 8;
        let num_8x8_cols: i32 = block_size_wide[fp_block_size as usize] as i32 / 8;
        let buf: *const u8 = (*x).plane[0].src.buf;
        (*stats).frame_avg_wavelet_energy +=
            av1_haar_ac_sad_mxn_uint8_input(buf, stride, hbd, num_8x8_rows, num_8x8_cols);
    } else {
        (*stats).frame_avg_wavelet_energy = INVALID_FP_STATS_TO_PREDICT_FLAT_GOP as i64;
    }
    return this_intra_error;
}
unsafe extern "C-unwind" fn get_prediction_error_bitdepth(
    is_high_bitdepth: i32,
    bitdepth: i32,
    block_size: BLOCK_SIZE,
    src: *const buf_2d,
    ref_0: *const buf_2d,
) -> i32 {
    if is_high_bitdepth != 0 {
        return highbd_get_prediction_error(block_size, src, ref_0, bitdepth) as i32;
    }
    return get_prediction_error(block_size, src, ref_0) as i32;
}
unsafe extern "C-unwind" fn accumulate_mv_stats(
    best_mv: MV,
    mv: FULLPEL_MV,
    mb_row: i32,
    mb_col: i32,
    mb_rows: i32,
    mb_cols: i32,
    last_non_zero_mv: *mut MV,
    stats: *mut FRAME_STATS,
) {
    if is_zero_mv(&best_mv) != 0 {
        return;
    }
    (*stats).mv_count += 1;
    if is_equal_mv(&best_mv, last_non_zero_mv) == 0 {
        (*stats).new_mv_count += 1;
    }
    *last_non_zero_mv = best_mv;
    if mb_row < mb_rows / 2 {
        if mv.row as i32 > 0 {
            (*stats).sum_in_vectors -= 1;
        } else if (mv.row as i32) < 0 {
            (*stats).sum_in_vectors += 1;
        }
    } else if mb_row > mb_rows / 2 {
        if mv.row as i32 > 0 {
            (*stats).sum_in_vectors += 1;
        } else if (mv.row as i32) < 0 {
            (*stats).sum_in_vectors -= 1;
        }
    }
    if mb_col < mb_cols / 2 {
        if mv.col as i32 > 0 {
            (*stats).sum_in_vectors -= 1;
        } else if (mv.col as i32) < 0 {
            (*stats).sum_in_vectors += 1;
        }
    } else if mb_col > mb_cols / 2 {
        if mv.col as i32 > 0 {
            (*stats).sum_in_vectors += 1;
        } else if (mv.col as i32) < 0 {
            (*stats).sum_in_vectors -= 1;
        }
    }
}
unsafe extern "C-unwind" fn firstpass_inter_prediction(
    cpi: *mut AV1_COMP,
    td: *mut ThreadData,
    last_frame: *const YV12_BUFFER_CONFIG,
    golden_frame: *const YV12_BUFFER_CONFIG,
    last2_frame: *const YV12_BUFFER_CONFIG,
    unit_row: i32,
    unit_col: i32,
    recon_yoffset: i32,
    recon_uvoffset: i32,
    src_yoffset: i32,
    fp_block_size: BLOCK_SIZE,
    this_intra_error: i32,
    raw_motion_err_counts: i32,
    raw_motion_err_list: *mut i32,
    ref_mv: MV,
    best_mv: *mut MV,
    last_non_zero_mv: *mut MV,
    stats: *mut FRAME_STATS,
) -> i32 {
    let mut this_inter_error: i32 = this_intra_error;
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let mi_params: *const CommonModeInfoParams = &raw mut (*cm).mi_params;
    let current_frame: *mut CurrentFrame = &raw mut (*cm).current_frame;
    let x: *mut MACROBLOCK = &raw mut (*td).mb;
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let is_high_bitdepth: i32 = is_cur_buf_hbd(xd) as i32;
    let bitdepth: i32 = (*xd).bd;
    let unit_scale: i32 = mi_size_wide[fp_block_size as usize] as i32;
    let bsize: BLOCK_SIZE = get_bsize(mi_params, fp_block_size, unit_row, unit_col) as BLOCK_SIZE;
    let fp_block_size_height: i32 = block_size_wide[fp_block_size as usize] as i32;
    let unit_width: i32 = mi_size_wide[fp_block_size as usize] as i32;
    let unit_rows: i32 = get_unit_rows(fp_block_size, (*mi_params).mb_rows) as i32;
    let unit_cols: i32 = get_unit_cols(fp_block_size, (*mi_params).mb_cols) as i32;
    let mut mv: FULLPEL_MV = kZeroFullMv;
    (*xd).plane[0].pre[0].buf =
        ((*last_frame).c2rust_unnamed_4.c2rust_unnamed.y_buffer).offset(recon_yoffset as isize);
    av1_set_mv_col_limits(
        mi_params,
        &raw mut (*x).mv_limits,
        unit_col * unit_width,
        fp_block_size_height >> MI_SIZE_LOG2,
        (*cpi).oxcf.border_in_pixels,
    );
    let mut motion_error: i32 = get_prediction_error_bitdepth(
        is_high_bitdepth,
        bitdepth,
        bsize,
        &raw mut (*((*x).plane).as_mut_ptr().offset(0)).src,
        &raw mut *((*((*xd).plane).as_mut_ptr().offset(0)).pre)
            .as_mut_ptr()
            .offset(0),
    );
    let mut unscaled_last_source_buf_2d: buf_2d = buf_2d {
        buf: 0 as *mut u8,
        buf0: 0 as *mut u8,
        width: 0,
        height: 0,
        stride: 0,
    };
    unscaled_last_source_buf_2d.buf = ((*(*cpi).unscaled_last_source)
        .c2rust_unnamed_4
        .c2rust_unnamed
        .y_buffer)
        .offset(src_yoffset as isize);
    unscaled_last_source_buf_2d.stride = (*(*cpi).unscaled_last_source)
        .c2rust_unnamed_3
        .c2rust_unnamed
        .y_stride;
    let raw_motion_error: i32 = get_prediction_error_bitdepth(
        is_high_bitdepth,
        bitdepth,
        bsize,
        &raw mut (*((*x).plane).as_mut_ptr().offset(0)).src,
        &raw mut unscaled_last_source_buf_2d,
    ) as i32;
    *raw_motion_err_list.offset(raw_motion_err_counts as isize) = raw_motion_error;
    let fp_sf: *const FIRST_PASS_SPEED_FEATURES = &raw mut (*cpi).sf.fp_sf;
    if raw_motion_error > (*fp_sf).skip_motion_search_threshold {
        first_pass_motion_search(cpi, x, &ref_mv, &raw mut mv, &raw mut motion_error);
        if (*fp_sf).skip_zeromv_motion_search == 0 && is_zero_mv(&ref_mv) == 0 {
            let mut tmp_mv: FULLPEL_MV = kZeroFullMv;
            let mut tmp_err: i32 = i32::MAX;
            first_pass_motion_search(
                cpi,
                x,
                &raw const kZeroMv,
                &raw mut tmp_mv,
                &raw mut tmp_err,
            );
            if tmp_err < motion_error {
                motion_error = tmp_err;
                mv = tmp_mv;
            }
        }
    }
    let mut last2_motion_error: i32 = motion_error;
    if (*current_frame).frame_number > 2 as u32 && !last2_frame.is_null() {
        let mut tmp_mv_0: FULLPEL_MV = kZeroFullMv;
        av1_setup_pre_planes(xd, 0, last2_frame, 0, 0, 0 as *const scale_factors, 1);
        (*xd).plane[0].pre[0].buf = ((*xd).plane[0].pre[0].buf).offset(recon_yoffset as isize);
        last2_motion_error = get_prediction_error_bitdepth(
            is_high_bitdepth,
            bitdepth,
            bsize,
            &raw mut (*((*x).plane).as_mut_ptr().offset(0)).src,
            &raw mut *((*((*xd).plane).as_mut_ptr().offset(0)).pre)
                .as_mut_ptr()
                .offset(0),
        );
        first_pass_motion_search(
            cpi,
            x,
            &raw const kZeroMv,
            &raw mut tmp_mv_0,
            &raw mut last2_motion_error,
        );
        (*stats).lt_coded_error += (if last2_motion_error < this_intra_error {
            last2_motion_error
        } else {
            this_intra_error
        }) as i64;
    }
    let mut gf_motion_error: i32 = motion_error;
    if (*current_frame).frame_number > 1 as u32 && !golden_frame.is_null() {
        let mut tmp_mv_1: FULLPEL_MV = kZeroFullMv;
        av1_setup_pre_planes(xd, 0, golden_frame, 0, 0, 0 as *const scale_factors, 1);
        (*xd).plane[0].pre[0].buf = ((*xd).plane[0].pre[0].buf).offset(recon_yoffset as isize);
        gf_motion_error = get_prediction_error_bitdepth(
            is_high_bitdepth,
            bitdepth,
            bsize,
            &raw mut (*((*x).plane).as_mut_ptr().offset(0)).src,
            &raw mut *((*((*xd).plane).as_mut_ptr().offset(0)).pre)
                .as_mut_ptr()
                .offset(0),
        );
        first_pass_motion_search(
            cpi,
            x,
            &raw const kZeroMv,
            &raw mut tmp_mv_1,
            &raw mut gf_motion_error,
        );
    }
    if gf_motion_error < motion_error && gf_motion_error < this_intra_error {
        (*stats).second_ref_count += 1;
    }
    if (*current_frame).frame_number > 1 as u32 && !golden_frame.is_null() {
        (*stats).sr_coded_error += (if gf_motion_error < this_intra_error {
            gf_motion_error
        } else {
            this_intra_error
        }) as i64;
    } else {
        (*stats).sr_coded_error += motion_error as i64;
    }
    (*xd).plane[0].pre[0].buf =
        ((*last_frame).c2rust_unnamed_4.c2rust_unnamed.y_buffer).offset(recon_yoffset as isize);
    if av1_num_planes(&raw mut (*cpi).common) > 1 {
        (*xd).plane[1].pre[0].buf = ((*last_frame).c2rust_unnamed_4.c2rust_unnamed.u_buffer)
            .offset(recon_uvoffset as isize);
        (*xd).plane[2].pre[0].buf = ((*last_frame).c2rust_unnamed_4.c2rust_unnamed.v_buffer)
            .offset(recon_uvoffset as isize);
    }
    *best_mv = kZeroMv;
    if motion_error <= this_intra_error {
        if (this_intra_error - INTRA_MODE_PENALTY) * 9 <= motion_error * 10
            && this_intra_error < 2 * INTRA_MODE_PENALTY
        {
            (*stats).neutral_count += 1.0f64;
        } else if this_intra_error > NCOUNT_INTRA_THRESH
            && this_intra_error < NCOUNT_INTRA_FACTOR * motion_error
        {
            (*stats).neutral_count += motion_error as f64
                / (if (this_intra_error as f64) < 0 as f64 {
                    this_intra_error as f64 - 0.000001f64
                } else {
                    this_intra_error as f64 + 0.000001f64
                });
        }
        *best_mv = get_mv_from_fullmv(&raw mut mv);
        this_inter_error = motion_error;
        (**((*xd).mi).offset(0)).mode = NEWMV as i32 as PREDICTION_MODE;
        (**((*xd).mi).offset(0)).mv[0].as_mv = *best_mv;
        (**((*xd).mi).offset(0)).tx_size = TX_4X4 as i32 as TX_SIZE;
        (**((*xd).mi).offset(0)).ref_frame[0] = LAST_FRAME as i32 as MV_REFERENCE_FRAME;
        (**((*xd).mi).offset(0)).ref_frame[1] = NONE_FRAME as i32 as MV_REFERENCE_FRAME;
        if (*fp_sf).disable_recon == 0 {
            av1_enc_build_inter_predictor(
                cm,
                xd,
                unit_row * unit_scale,
                unit_col * unit_scale,
                0 as *const BUFFER_SET,
                bsize,
                AOM_PLANE_Y,
                AOM_PLANE_Y,
            );
            av1_encode_sby_pass1(cpi as *mut AV1_COMP, x, bsize);
        }
        (*stats).sum_mvr += (*best_mv).row as i32;
        (*stats).sum_mvr_abs += abs((*best_mv).row as i32);
        (*stats).sum_mvc += (*best_mv).col as i32;
        (*stats).sum_mvc_abs += abs((*best_mv).col as i32);
        (*stats).sum_mvrs += ((*best_mv).row as i32 * (*best_mv).row as i32) as i64;
        (*stats).sum_mvcs += ((*best_mv).col as i32 * (*best_mv).col as i32) as i64;
        (*stats).inter_count += 1;
        accumulate_mv_stats(
            *best_mv,
            mv,
            unit_row,
            unit_col,
            unit_rows,
            unit_cols,
            last_non_zero_mv,
            stats,
        );
    }
    return this_inter_error;
}
unsafe extern "C-unwind" fn normalize_firstpass_stats(
    fps: *mut FIRSTPASS_STATS,
    num_mbs_16x16: f64,
    f_w: f64,
    f_h: f64,
) {
    (*fps).coded_error /= num_mbs_16x16;
    (*fps).sr_coded_error /= num_mbs_16x16;
    (*fps).lt_coded_error /= num_mbs_16x16;
    (*fps).intra_error /= num_mbs_16x16;
    (*fps).frame_avg_wavelet_energy /= num_mbs_16x16;
    (*fps).log_coded_error = log1p((*fps).coded_error);
    (*fps).log_intra_error = log1p((*fps).intra_error);
    (*fps).MVr /= f_h;
    (*fps).mvr_abs /= f_h;
    (*fps).MVc /= f_w;
    (*fps).mvc_abs /= f_w;
    (*fps).MVrv /= f_h * f_h;
    (*fps).MVcv /= f_w * f_w;
    (*fps).new_mv_count /= num_mbs_16x16;
}
unsafe extern "C-unwind" fn update_firstpass_stats(
    cpi: *mut AV1_COMP,
    stats: *const FRAME_STATS,
    raw_err_stdev: f64,
    frame_number: i32,
    ts_duration: i64,
    fp_block_size: BLOCK_SIZE,
) {
    let twopass: *mut TWO_PASS = &raw mut (*(*cpi).ppi).twopass;
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let mi_params: *const CommonModeInfoParams = &raw mut (*cm).mi_params;
    let this_frame_stats: *mut FIRSTPASS_STATS = (*(*twopass).stats_buf_ctx).stats_in_end;
    let mut fps: FIRSTPASS_STATS = FIRSTPASS_STATS {
        frame: 0.,
        weight: 0.,
        intra_error: 0.,
        frame_avg_wavelet_energy: 0.,
        coded_error: 0.,
        sr_coded_error: 0.,
        lt_coded_error: 0.,
        pcnt_inter: 0.,
        pcnt_motion: 0.,
        pcnt_second_ref: 0.,
        pcnt_neutral: 0.,
        intra_skip_pct: 0.,
        inactive_zone_rows: 0.,
        inactive_zone_cols: 0.,
        MVr: 0.,
        mvr_abs: 0.,
        MVc: 0.,
        mvc_abs: 0.,
        MVrv: 0.,
        MVcv: 0.,
        mv_in_out_count: 0.,
        new_mv_count: 0.,
        duration: 0.,
        count: 0.,
        raw_error_stdev: 0.,
        is_flash: 0,
        noise_var: 0.,
        cor_coeff: 0.,
        log_intra_error: 0.,
        log_coded_error: 0.,
    };
    let num_mbs_16X16: i32 = if (*cpi).oxcf.resize_cfg.resize_mode as i32 != RESIZE_NONE as i32 {
        (*cpi).initial_mbs
    } else {
        (*mi_params).MBs
    };
    let num_mbs: i32 = get_num_mbs(fp_block_size, num_mbs_16X16) as i32;
    let min_err: f64 = 200 as f64 * sqrt(num_mbs as f64) as f64;
    fps.weight = (*stats).intra_factor * (*stats).brightness_factor;
    fps.frame = frame_number as f64;
    fps.coded_error = ((*stats).coded_error >> 8) as f64 + min_err;
    fps.sr_coded_error = ((*stats).sr_coded_error >> 8) as f64 + min_err;
    fps.lt_coded_error = ((*stats).lt_coded_error >> 8) as f64 + min_err;
    fps.intra_error = ((*stats).intra_error >> 8) as f64 + min_err;
    fps.frame_avg_wavelet_energy = (*stats).frame_avg_wavelet_energy as f64;
    fps.count = 1.0f64;
    fps.pcnt_inter = (*stats).inter_count as f64 / num_mbs as f64;
    fps.pcnt_second_ref = (*stats).second_ref_count as f64 / num_mbs as f64;
    fps.pcnt_neutral = (*stats).neutral_count / num_mbs as f64;
    fps.intra_skip_pct = (*stats).intra_skip_count as f64 / num_mbs as f64;
    fps.inactive_zone_rows = (*stats).image_data_start_row as f64;
    fps.inactive_zone_cols = 0.0f64;
    fps.raw_error_stdev = raw_err_stdev;
    fps.is_flash = 0 as i64;
    fps.noise_var = 0.0f64;
    fps.cor_coeff = 1.0f64;
    fps.log_coded_error = 0.0f64;
    fps.log_intra_error = 0.0f64;
    if (*stats).mv_count > 0 {
        fps.MVr = (*stats).sum_mvr as f64 / (*stats).mv_count as f64;
        fps.mvr_abs = (*stats).sum_mvr_abs as f64 / (*stats).mv_count as f64;
        fps.MVc = (*stats).sum_mvc as f64 / (*stats).mv_count as f64;
        fps.mvc_abs = (*stats).sum_mvc_abs as f64 / (*stats).mv_count as f64;
        fps.MVrv = ((*stats).sum_mvrs as f64
            - (*stats).sum_mvr as f64 * (*stats).sum_mvr as f64 / (*stats).mv_count as f64)
            / (*stats).mv_count as f64;
        fps.MVcv = ((*stats).sum_mvcs as f64
            - (*stats).sum_mvc as f64 * (*stats).sum_mvc as f64 / (*stats).mv_count as f64)
            / (*stats).mv_count as f64;
        fps.mv_in_out_count = (*stats).sum_in_vectors as f64 / ((*stats).mv_count * 2) as f64;
        fps.new_mv_count = (*stats).new_mv_count as f64;
        fps.pcnt_motion = (*stats).mv_count as f64 / num_mbs as f64;
    } else {
        fps.MVr = 0.0f64;
        fps.mvr_abs = 0.0f64;
        fps.MVc = 0.0f64;
        fps.mvc_abs = 0.0f64;
        fps.MVrv = 0.0f64;
        fps.MVcv = 0.0f64;
        fps.mv_in_out_count = 0.0f64;
        fps.new_mv_count = 0.0f64;
        fps.pcnt_motion = 0.0f64;
    }
    fps.duration = ts_duration as f64;
    normalize_firstpass_stats(
        &raw mut fps,
        num_mbs_16X16 as f64,
        (*cm).width as f64,
        (*cm).height as f64,
    );
    *this_frame_stats = fps;
    if (*(*cpi).ppi).lap_enabled == 0 {
        output_stats(this_frame_stats, (*(*cpi).ppi).output_pkt_list);
    } else {
        av1_firstpass_info_push(&raw mut (*twopass).firstpass_info, this_frame_stats);
    }
    if !((*(*(*cpi).ppi).twopass.stats_buf_ctx).total_stats).is_null() {
        av1_accumulate_stats(
            (*(*(*cpi).ppi).twopass.stats_buf_ctx).total_stats,
            &raw mut fps,
        );
    }
    (*(*twopass).stats_buf_ctx).stats_in_end = ((*(*twopass).stats_buf_ctx).stats_in_end).offset(1);
    if (*cpi).use_ducky_encode == 0 {
        if (*cpi).oxcf.pass as u32 == AOM_RC_FIRST_PASS as i32 as u32
            && (*(*twopass).stats_buf_ctx).stats_in_end
                >= (*(*twopass).stats_buf_ctx).stats_in_buf_end
        {
            (*(*twopass).stats_buf_ctx).stats_in_end = (*(*twopass).stats_buf_ctx).stats_in_start;
        } else if (*(*cpi).ppi).lap_enabled != 0
            && (*(*twopass).stats_buf_ctx).stats_in_end
                >= (*(*twopass).stats_buf_ctx).stats_in_buf_end
        {
            let num_valid: i32 = ((*(*twopass).stats_buf_ctx).stats_in_end)
                .offset_from((*cpi).twopass_frame.stats_in)
                as isize as i32;
            if num_valid > 0 {
                memmove(
                    (*(*twopass).stats_buf_ctx).stats_in_start as *mut core::ffi::c_void,
                    (*cpi).twopass_frame.stats_in as *const core::ffi::c_void,
                    (num_valid as usize)
                        .wrapping_mul(::core::mem::size_of::<FIRSTPASS_STATS>() as usize),
                );
            }
            (*cpi).twopass_frame.stats_in = (*(*twopass).stats_buf_ctx).stats_in_start;
            (*(*twopass).stats_buf_ctx).stats_in_end =
                ((*(*twopass).stats_buf_ctx).stats_in_start).offset(num_valid as isize);
        }
    }
}
unsafe extern "C-unwind" fn print_reconstruction_frame(
    last_frame: *const YV12_BUFFER_CONFIG,
    frame_number: i32,
    do_print: i32,
) {
    if do_print == 0 {
        return;
    }
    let mut filename: [core::ffi::c_char; 512] = [0; 512];
    let mut recon_file: *mut FILE = 0 as *mut FILE;
    snprintf(
        filename.as_mut_ptr(),
        ::core::mem::size_of::<[core::ffi::c_char; 512]>() as usize,
        b"enc%04d.yuv\0" as *const u8 as *const core::ffi::c_char,
        frame_number,
    );
    if frame_number == 0 {
        recon_file = fopen(
            filename.as_mut_ptr(),
            b"wb\0" as *const u8 as *const core::ffi::c_char,
        ) as *mut FILE;
    } else {
        recon_file = fopen(
            filename.as_mut_ptr(),
            b"ab\0" as *const u8 as *const core::ffi::c_char,
        ) as *mut FILE;
    }
    if recon_file.is_null() {
        fprintf(
            crate::platform::ferrisma_stderr(),
            b"%s: fopen(\"%s\") failed\0" as *const u8 as *const core::ffi::c_char,
            (::core::mem::transmute::<[u8; 27], [core::ffi::c_char; 27]>(
                *b"print_reconstruction_frame\0",
            ))
            .as_ptr(),
            filename.as_mut_ptr(),
        );
        abort();
    }
    fwrite(
        (*last_frame).buffer_alloc as *const core::ffi::c_void,
        (*last_frame).frame_size,
        1 as usize,
        recon_file,
    );
    fclose(recon_file);
}
unsafe extern "C-unwind" fn accumulate_frame_stats(
    mb_stats: *mut FRAME_STATS,
    mb_rows: i32,
    mb_cols: i32,
) -> FRAME_STATS {
    let mut stats: FRAME_STATS = {
        let init = FRAME_STATS {
            intra_error: 0 as i64,
            frame_avg_wavelet_energy: 0,
            coded_error: 0,
            sr_coded_error: 0,
            lt_coded_error: 0,
            mv_count: 0,
            inter_count: 0,
            second_ref_count: 0,
            neutral_count: 0.,
            intra_skip_count: 0,
            image_data_start_row: 0,
            new_mv_count: 0,
            sum_in_vectors: 0,
            sum_mvr: 0,
            sum_mvc: 0,
            sum_mvr_abs: 0,
            sum_mvc_abs: 0,
            sum_mvrs: 0,
            sum_mvcs: 0,
            intra_factor: 0.,
            brightness_factor: 0.,
        };
        init
    };
    let mut i: i32 = 0;
    let mut j: i32 = 0;
    stats.image_data_start_row = INVALID_ROW;
    j = 0;
    while j < mb_rows {
        i = 0;
        while i < mb_cols {
            let mb_stat: FRAME_STATS = *mb_stats.offset((j * mb_cols + i) as isize);
            stats.brightness_factor += mb_stat.brightness_factor;
            stats.coded_error += mb_stat.coded_error;
            stats.frame_avg_wavelet_energy += mb_stat.frame_avg_wavelet_energy;
            if stats.image_data_start_row == INVALID_ROW
                && mb_stat.image_data_start_row != INVALID_ROW
            {
                stats.image_data_start_row = mb_stat.image_data_start_row;
            }
            stats.inter_count += mb_stat.inter_count;
            stats.intra_error += mb_stat.intra_error;
            stats.intra_factor += mb_stat.intra_factor;
            stats.intra_skip_count += mb_stat.intra_skip_count;
            stats.mv_count += mb_stat.mv_count;
            stats.neutral_count += mb_stat.neutral_count;
            stats.new_mv_count += mb_stat.new_mv_count;
            stats.second_ref_count += mb_stat.second_ref_count;
            stats.sr_coded_error += mb_stat.sr_coded_error;
            stats.lt_coded_error += mb_stat.lt_coded_error;
            stats.sum_in_vectors += mb_stat.sum_in_vectors;
            stats.sum_mvc += mb_stat.sum_mvc;
            stats.sum_mvc_abs += mb_stat.sum_mvc_abs;
            stats.sum_mvcs += mb_stat.sum_mvcs;
            stats.sum_mvr += mb_stat.sum_mvr;
            stats.sum_mvr_abs += mb_stat.sum_mvr_abs;
            stats.sum_mvrs += mb_stat.sum_mvrs;
            i += 1;
        }
        j += 1;
    }
    return stats;
}
unsafe extern "C-unwind" fn setup_firstpass_data(
    cm: *mut AV1_COMMON,
    firstpass_data: *mut FirstPassData,
    unit_rows: i32,
    unit_cols: i32,
) {
    if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
        crate::platform::ferrisma_assert_fail(
            b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/firstpass.c\0" as *const u8 as *const core::ffi::c_char,
            1102 as u32,
            (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                *b"setup_firstpass_data\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    (*firstpass_data).raw_motion_err_list = aom_calloc(
        (unit_rows * unit_cols) as usize,
        ::core::mem::size_of::<i32>() as usize,
    ) as *mut i32;
    if ((*firstpass_data).raw_motion_err_list).is_null() {
        if cfg!(debug_assertions) {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate firstpass_data->raw_motion_err_list at %s:%d\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/firstpass.c\0" as *const u8 as *const core::ffi::c_char,
                1102,
            );
        } else {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate firstpass_data->raw_motion_err_list\0" as *const u8
                    as *const core::ffi::c_char,
            );
        }
    }
    if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
        crate::platform::ferrisma_assert_fail(
            b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/firstpass.c\0" as *const u8 as *const core::ffi::c_char,
            1105 as u32,
            (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                *b"setup_firstpass_data\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    (*firstpass_data).mb_stats = aom_calloc(
        (unit_rows * unit_cols) as usize,
        ::core::mem::size_of::<FRAME_STATS>() as usize,
    ) as *mut FRAME_STATS;
    if ((*firstpass_data).mb_stats).is_null() {
        if cfg!(debug_assertions) {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate firstpass_data->mb_stats at %s:%d\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/firstpass.c\0" as *const u8 as *const core::ffi::c_char,
                1105,
            );
        } else {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate firstpass_data->mb_stats\0" as *const u8
                    as *const core::ffi::c_char,
            );
        }
    }
    let mut j: i32 = 0;
    while j < unit_rows {
        let mut i: i32 = 0;
        while i < unit_cols {
            (*((*firstpass_data).mb_stats).offset((j * unit_cols + i) as isize))
                .image_data_start_row = INVALID_ROW;
            i += 1;
        }
        j += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_free_firstpass_data"
)]
pub unsafe extern "C-unwind" fn av1_free_firstpass_data(firstpass_data: *mut FirstPassData) {
    aom_free((*firstpass_data).raw_motion_err_list as *mut core::ffi::c_void);
    (*firstpass_data).raw_motion_err_list = 0 as *mut i32;
    aom_free((*firstpass_data).mb_stats as *mut core::ffi::c_void);
    (*firstpass_data).mb_stats = 0 as *mut FRAME_STATS;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_get_unit_rows_in_tile"
)]
pub unsafe extern "C-unwind" fn av1_get_unit_rows_in_tile(
    tile: *const TileInfo,
    fp_block_size: BLOCK_SIZE,
) -> i32 {
    let unit_height_log2: i32 = mi_size_high_log2[fp_block_size as usize] as i32;
    let mi_rows: i32 = (*tile).mi_row_end - (*tile).mi_row_start;
    let unit_rows: i32 = mi_rows + (1 << unit_height_log2) - 1 >> unit_height_log2;
    return unit_rows;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_get_unit_cols_in_tile"
)]
pub unsafe extern "C-unwind" fn av1_get_unit_cols_in_tile(
    tile: *const TileInfo,
    fp_block_size: BLOCK_SIZE,
) -> i32 {
    let unit_width_log2: i32 = mi_size_wide_log2[fp_block_size as usize] as i32;
    let mi_cols: i32 = (*tile).mi_col_end - (*tile).mi_col_start;
    let unit_cols: i32 = mi_cols + (1 << unit_width_log2) - 1 >> unit_width_log2;
    return unit_cols;
}
unsafe extern "C-unwind" fn first_pass_tile(
    cpi: *mut AV1_COMP,
    td: *mut ThreadData,
    tile_data: *mut TileDataEnc,
    fp_block_size: BLOCK_SIZE,
) {
    let tile: *mut TileInfo = &raw mut (*tile_data).tile_info;
    let unit_height: i32 = mi_size_high[fp_block_size as usize] as i32;
    let unit_height_log2: i32 = mi_size_high_log2[fp_block_size as usize] as i32;
    let mut mi_row: i32 = (*tile).mi_row_start;
    while mi_row < (*tile).mi_row_end {
        av1_first_pass_row(
            cpi,
            td,
            tile_data,
            mi_row >> unit_height_log2,
            fp_block_size,
        );
        mi_row += unit_height;
    }
}
unsafe extern "C-unwind" fn first_pass_tiles(cpi: *mut AV1_COMP, fp_block_size: BLOCK_SIZE) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let tile_cols: i32 = (*cm).tiles.cols;
    let tile_rows: i32 = (*cm).tiles.rows;
    av1_alloc_src_diff_buf(cm, &raw mut (*cpi).td.mb);
    let mut tile_row: i32 = 0;
    while tile_row < tile_rows {
        let mut tile_col: i32 = 0;
        while tile_col < tile_cols {
            let tile_data: *mut TileDataEnc = &raw mut *((*cpi).tile_data)
                .offset((tile_row * tile_cols + tile_col) as isize)
                as *mut TileDataEnc;
            first_pass_tile(cpi, &raw mut (*cpi).td, tile_data, fp_block_size);
            tile_col += 1;
        }
        tile_row += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_first_pass_row")]
pub unsafe extern "C-unwind" fn av1_first_pass_row(
    cpi: *mut AV1_COMP,
    td: *mut ThreadData,
    tile_data: *mut TileDataEnc,
    unit_row: i32,
    fp_block_size: BLOCK_SIZE,
) {
    let x: *mut MACROBLOCK = &raw mut (*td).mb;
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let mi_params: *const CommonModeInfoParams = &raw mut (*cm).mi_params;
    let seq_params: *const SequenceHeader = (*cm).seq_params;
    let num_planes: i32 = av1_num_planes(cm) as i32;
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let tile: *mut TileInfo = &raw mut (*tile_data).tile_info;
    let qindex: i32 = find_fp_qindex((*seq_params).bit_depth) as i32;
    let fp_block_size_width: i32 = block_size_wide[fp_block_size as usize] as i32;
    let fp_block_size_height: i32 = block_size_high[fp_block_size as usize] as i32;
    let unit_width: i32 = mi_size_wide[fp_block_size as usize] as i32;
    let unit_width_log2: i32 = mi_size_wide_log2[fp_block_size as usize] as i32;
    let unit_height_log2: i32 = mi_size_high_log2[fp_block_size as usize] as i32;
    let unit_cols: i32 = (*mi_params).mb_cols * 4 / unit_width;
    let mut raw_motion_err_counts: i32 = 0;
    let unit_row_in_tile: i32 = unit_row - ((*tile).mi_row_start >> unit_height_log2);
    let unit_col_start: i32 = (*tile).mi_col_start >> unit_width_log2;
    let unit_cols_in_tile: i32 = av1_get_unit_cols_in_tile(tile, fp_block_size);
    let mt_info: *mut MultiThreadInfo = &raw mut (*cpi).mt_info;
    let enc_row_mt: *mut AV1EncRowMultiThreadInfo = &raw mut (*mt_info).enc_row_mt;
    let row_mt_sync: *mut AV1EncRowMultiThreadSync = &raw mut (*tile_data).row_mt_sync;
    let mut last_frame: *const YV12_BUFFER_CONFIG =
        av1_get_scaled_ref_frame(cpi, LAST_FRAME as i32);
    if last_frame.is_null() {
        last_frame = get_ref_frame_yv12_buf(cm, LAST_FRAME as i32 as MV_REFERENCE_FRAME);
    }
    let mut golden_frame: *const YV12_BUFFER_CONFIG =
        av1_get_scaled_ref_frame(cpi, GOLDEN_FRAME as i32);
    if golden_frame.is_null() {
        golden_frame = get_ref_frame_yv12_buf(cm, GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME);
    }
    let mut last2_frame: *const YV12_BUFFER_CONFIG =
        av1_get_scaled_ref_frame(cpi, LAST2_FRAME as i32);
    if last2_frame.is_null() {
        last2_frame = get_ref_frame_yv12_buf(cm, LAST2_FRAME as i32 as MV_REFERENCE_FRAME);
    }
    let this_frame: *mut YV12_BUFFER_CONFIG = &raw mut (*(*cm).cur_frame).buf;
    let ctx: *mut PICK_MODE_CONTEXT = (*td).firstpass_ctx;
    let mut mb_stats: *mut FRAME_STATS = ((*cpi).firstpass_data.mb_stats)
        .offset((unit_row * unit_cols) as isize)
        .offset(unit_col_start as isize);
    let raw_motion_err_list: *mut i32 = ((*cpi).firstpass_data.raw_motion_err_list)
        .offset((unit_row * unit_cols) as isize)
        .offset(unit_col_start as isize);
    let first_top_mv: *mut MV = &raw mut (*tile_data).firstpass_top_mv;
    let mut i: i32 = 0;
    while i < num_planes {
        (*x).plane[i as usize].coeff = (*ctx).coeff[i as usize];
        (*x).plane[i as usize].qcoeff = (*ctx).qcoeff[i as usize];
        (*x).plane[i as usize].eobs = (*ctx).eobs[i as usize];
        (*x).plane[i as usize].txb_entropy_ctx = (*ctx).txb_entropy_ctx[i as usize];
        (*x).plane[i as usize].dqcoeff = (*ctx).dqcoeff[i as usize];
        i += 1;
    }
    let src_y_stride: i32 = (*(*cpi).source).c2rust_unnamed_3.c2rust_unnamed.y_stride;
    let recon_y_stride: i32 = (*this_frame).c2rust_unnamed_3.c2rust_unnamed.y_stride;
    let recon_uv_stride: i32 = (*this_frame).c2rust_unnamed_3.c2rust_unnamed.uv_stride;
    let uv_mb_width: i32 = fp_block_size_width
        >> ((*this_frame).c2rust_unnamed.c2rust_unnamed.y_width
            > (*this_frame).c2rust_unnamed.c2rust_unnamed.uv_width) as i32;
    let uv_mb_height: i32 = fp_block_size_height
        >> ((*this_frame).c2rust_unnamed_0.c2rust_unnamed.y_height
            > (*this_frame).c2rust_unnamed_0.c2rust_unnamed.uv_height) as i32;
    let mut best_ref_mv: MV = kZeroMv;
    let mut last_mv: MV = mv { row: 0, col: 0 };
    (*xd).up_available = unit_row_in_tile != 0;
    let mut recon_yoffset: i32 =
        unit_row * recon_y_stride * fp_block_size_height + unit_col_start * fp_block_size_width;
    let mut src_yoffset: i32 =
        unit_row * src_y_stride * fp_block_size_height + unit_col_start * fp_block_size_width;
    let mut recon_uvoffset: i32 =
        unit_row * recon_uv_stride * uv_mb_height + unit_col_start * uv_mb_width;
    av1_set_mv_row_limits(
        mi_params,
        &raw mut (*x).mv_limits,
        unit_row << unit_height_log2,
        fp_block_size_height >> MI_SIZE_LOG2,
        (*cpi).oxcf.border_in_pixels,
    );
    av1_setup_src_planes(
        x as *mut macroblock,
        (*cpi).source,
        unit_row << unit_height_log2,
        (*tile).mi_col_start,
        num_planes,
        fp_block_size,
    );
    memset(
        (*x).plane[0].src_diff as *mut core::ffi::c_void,
        0,
        (256 as usize).wrapping_mul(::core::mem::size_of::<i16>() as usize),
    );
    let mut unit_col_in_tile: i32 = 0;
    while unit_col_in_tile < unit_cols_in_tile {
        let unit_col: i32 = unit_col_start + unit_col_in_tile;
        ((*enc_row_mt).sync_read_ptr).expect("non-null function pointer")(
            row_mt_sync,
            unit_row_in_tile,
            unit_col_in_tile,
        );
        if (*(*cpi).ppi).p_mt_info.num_workers > 1 {
            crate::platform::sync_op(crate::platform::SyncOp::MutexLock((*enc_row_mt).mutex_));
            let firstpass_mt_exit: bool = (*enc_row_mt).firstpass_mt_exit;
            crate::platform::sync_op(crate::platform::SyncOp::MutexUnlock((*enc_row_mt).mutex_));
            if firstpass_mt_exit {
                return;
            }
        }
        if unit_col_in_tile == 0 {
            last_mv = *first_top_mv;
        }
        let this_intra_error: i32 = firstpass_intra_prediction(
            cpi,
            td,
            this_frame,
            tile,
            unit_row,
            unit_col,
            recon_yoffset,
            recon_uvoffset,
            fp_block_size,
            qindex,
            mb_stats,
        );
        if frame_is_intra_only(cm) == 0 {
            let this_inter_error: i32 = firstpass_inter_prediction(
                cpi,
                td,
                last_frame,
                golden_frame,
                last2_frame,
                unit_row,
                unit_col,
                recon_yoffset,
                recon_uvoffset,
                src_yoffset,
                fp_block_size,
                this_intra_error,
                raw_motion_err_counts,
                raw_motion_err_list,
                best_ref_mv,
                &raw mut best_ref_mv,
                &raw mut last_mv,
                mb_stats,
            ) as i32;
            if unit_col_in_tile == 0 {
                *first_top_mv = last_mv;
            }
            (*mb_stats).coded_error += this_inter_error as i64;
            raw_motion_err_counts += 1;
        } else {
            (*mb_stats).sr_coded_error += this_intra_error as i64;
            (*mb_stats).coded_error += this_intra_error as i64;
            (*mb_stats).lt_coded_error += this_intra_error as i64;
        }
        (*x).plane[0].src.buf = ((*x).plane[0].src.buf).offset(fp_block_size_width as isize);
        if num_planes > 1 {
            (*x).plane[1].src.buf = ((*x).plane[1].src.buf).offset(uv_mb_width as isize);
            (*x).plane[2].src.buf = ((*x).plane[2].src.buf).offset(uv_mb_width as isize);
        }
        recon_yoffset += fp_block_size_width;
        src_yoffset += fp_block_size_width;
        recon_uvoffset += uv_mb_width;
        mb_stats = mb_stats.offset(1);
        ((*enc_row_mt).sync_write_ptr).expect("non-null function pointer")(
            row_mt_sync,
            unit_row_in_tile,
            unit_col_in_tile,
            unit_cols_in_tile,
        );
        unit_col_in_tile += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_noop_first_pass_frame"
)]
pub unsafe extern "C-unwind" fn av1_noop_first_pass_frame(cpi: *mut AV1_COMP, ts_duration: i64) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let current_frame: *mut CurrentFrame = &raw mut (*cm).current_frame;
    let mi_params: *const CommonModeInfoParams = &raw mut (*cm).mi_params;
    let mut max_mb_rows: i32 = (*mi_params).mb_rows;
    let mut max_mb_cols: i32 = (*mi_params).mb_cols;
    if (*cpi).oxcf.frm_dim_cfg.forced_max_frame_width != 0 {
        let max_mi_cols: i32 = size_in_mi((*cpi).oxcf.frm_dim_cfg.forced_max_frame_width);
        max_mb_cols = max_mi_cols + (1 << 2 >> 1) >> 2;
    }
    if (*cpi).oxcf.frm_dim_cfg.forced_max_frame_height != 0 {
        let max_mi_rows: i32 = size_in_mi((*cpi).oxcf.frm_dim_cfg.forced_max_frame_height);
        max_mb_rows = max_mi_rows + (1 << 2 >> 1) >> 2;
    }
    let unit_rows: i32 = get_unit_rows(BLOCK_16X16, max_mb_rows) as i32;
    let unit_cols: i32 = get_unit_cols(BLOCK_16X16, max_mb_cols) as i32;
    setup_firstpass_data(cm, &raw mut (*cpi).firstpass_data, unit_rows, unit_cols);
    let mb_stats: *mut FRAME_STATS = (*cpi).firstpass_data.mb_stats;
    let mut stats: FRAME_STATS = accumulate_frame_stats(mb_stats, unit_rows, unit_cols);
    av1_free_firstpass_data(&raw mut (*cpi).firstpass_data);
    update_firstpass_stats(
        cpi,
        &raw mut stats,
        1.0f64,
        (*current_frame).frame_number as i32,
        ts_duration,
        BLOCK_16X16,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_first_pass")]
pub unsafe extern "C-unwind" fn av1_first_pass(cpi: *mut AV1_COMP, ts_duration: i64) {
    let x: *mut MACROBLOCK = &raw mut (*cpi).td.mb;
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let mi_params: *const CommonModeInfoParams = &raw mut (*cm).mi_params;
    let current_frame: *mut CurrentFrame = &raw mut (*cm).current_frame;
    let seq_params: *const SequenceHeader = (*cm).seq_params;
    let num_planes: i32 = av1_num_planes(cm) as i32;
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let qindex: i32 = find_fp_qindex((*seq_params).bit_depth) as i32;
    let ref_frame_flags_backup: i32 = (*cpi).ref_frame_flags;
    (*cpi).ref_frame_flags = av1_ref_frame_flag_list[LAST_FRAME as i32 as usize] as i32
        | av1_ref_frame_flag_list[GOLDEN_FRAME as i32 as usize] as i32
        | av1_ref_frame_flag_list[LAST2_FRAME as i32 as usize] as i32;
    if frame_is_intra_only(cm) != 0 {
        let features: *mut FeatureFlags = &raw mut (*cm).features;
        if cfg!(debug_assertions) as i32 != 0 && ((*cpi).source).is_null() {
            crate::platform::ferrisma_assert_fail(
                b"cpi->source != NULL\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/firstpass.c\0" as *const u8 as *const core::ffi::c_char,
                1354 as u32,
                (::core::mem::transmute::<[u8; 15], [core::ffi::c_char; 15]>(*b"av1_first_pass\0"))
                    .as_ptr(),
            );
        } else {
        };
        (*xd).cur_buf = (*cpi).source;
        av1_set_screen_content_options(cpi as *mut AV1_COMP, features);
    }
    av1_set_speed_features_framesize_independent(cpi as *mut AV1_COMP, (*cpi).oxcf.speed);
    let fp_block_size: BLOCK_SIZE = get_fp_block_size((*cpi).is_screen_content_type) as BLOCK_SIZE;
    let mut max_mb_rows: i32 = (*mi_params).mb_rows;
    let mut max_mb_cols: i32 = (*mi_params).mb_cols;
    if (*cpi).oxcf.frm_dim_cfg.forced_max_frame_width != 0 {
        let max_mi_cols: i32 = size_in_mi((*cpi).oxcf.frm_dim_cfg.forced_max_frame_width);
        max_mb_cols = max_mi_cols + (1 << 2 >> 1) >> 2;
    }
    if (*cpi).oxcf.frm_dim_cfg.forced_max_frame_height != 0 {
        let max_mi_rows: i32 = size_in_mi((*cpi).oxcf.frm_dim_cfg.forced_max_frame_height);
        max_mb_rows = max_mi_rows + (1 << 2 >> 1) >> 2;
    }
    let unit_rows: i32 = get_unit_rows(fp_block_size, max_mb_rows) as i32;
    let unit_cols: i32 = get_unit_cols(fp_block_size, max_mb_cols) as i32;
    (*cpi).fp_block_size = fp_block_size;
    setup_firstpass_data(cm, &raw mut (*cpi).firstpass_data, unit_rows, unit_cols);
    let raw_motion_err_list: *mut i32 = (*cpi).firstpass_data.raw_motion_err_list;
    let mb_stats: *mut FRAME_STATS = (*cpi).firstpass_data.mb_stats;
    let mt_info: *mut MultiThreadInfo = &raw mut (*cpi).mt_info;
    let enc_row_mt: *mut AV1EncRowMultiThreadInfo = &raw mut (*mt_info).enc_row_mt;
    let tile_cols: i32 = (*cm).tiles.cols;
    let tile_rows: i32 = (*cm).tiles.rows;
    if (*cpi).allocated_tiles != tile_cols * tile_rows {
        av1_alloc_tile_data(cpi as *mut AV1_COMP);
    }
    av1_init_tile_data(cpi as *mut AV1_COMP);
    let mut last_frame: *const YV12_BUFFER_CONFIG = 0 as *const YV12_BUFFER_CONFIG;
    let mut golden_frame: *const YV12_BUFFER_CONFIG = 0 as *const YV12_BUFFER_CONFIG;
    let mut last2_frame: *const YV12_BUFFER_CONFIG = 0 as *const YV12_BUFFER_CONFIG;
    if frame_is_intra_only(cm) == 0 {
        av1_scale_references(cpi, EIGHTTAP_REGULAR, 0, 0);
        last_frame = if av1_is_scaled(get_ref_scale_factors_const(
            cm,
            LAST_FRAME as i32 as MV_REFERENCE_FRAME,
        )) != 0
        {
            av1_get_scaled_ref_frame(cpi, LAST_FRAME as i32) as *const YV12_BUFFER_CONFIG
        } else {
            get_ref_frame_yv12_buf(cm, LAST_FRAME as i32 as MV_REFERENCE_FRAME)
        };
        golden_frame = if av1_is_scaled(get_ref_scale_factors_const(
            cm,
            GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
        )) != 0
        {
            av1_get_scaled_ref_frame(cpi, GOLDEN_FRAME as i32) as *const YV12_BUFFER_CONFIG
        } else {
            get_ref_frame_yv12_buf(cm, GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME)
        };
        last2_frame = if av1_is_scaled(get_ref_scale_factors_const(
            cm,
            LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
        )) != 0
        {
            av1_get_scaled_ref_frame(cpi, LAST2_FRAME as i32) as *const YV12_BUFFER_CONFIG
        } else {
            get_ref_frame_yv12_buf(cm, LAST2_FRAME as i32 as MV_REFERENCE_FRAME)
        };
    }
    let this_frame: *mut YV12_BUFFER_CONFIG = &raw mut (*(*cm).cur_frame).buf;
    if cfg!(debug_assertions) as i32 != 0 && this_frame.is_null() {
        crate::platform::ferrisma_assert_fail(
            b"this_frame != NULL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/firstpass.c\0" as *const u8 as *const core::ffi::c_char,
            1420 as u32,
            (::core::mem::transmute::<[u8; 15], [core::ffi::c_char; 15]>(*b"av1_first_pass\0"))
                .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0
        && !(frame_is_intra_only(cm) != 0 || !last_frame.is_null())
    {
        crate::platform::ferrisma_assert_fail(
            b"frame_is_intra_only(cm) || (last_frame != NULL)\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/firstpass.c\0" as *const u8 as *const core::ffi::c_char,
            1421 as u32,
            (::core::mem::transmute::<[u8; 15], [core::ffi::c_char; 15]>(*b"av1_first_pass\0"))
                .as_ptr(),
        );
    } else {
    };
    av1_setup_frame_size(cpi);
    av1_set_mv_search_params(cpi);
    set_mi_offsets(mi_params, xd, 0, 0);
    (**((*xd).mi).offset(0)).bsize = fp_block_size;
    (*cpi).rc.frames_to_key = i32::MAX;
    av1_set_quantizer(
        cm as *mut AV1Common,
        (*cpi).oxcf.q_cfg.qm_minlevel,
        (*cpi).oxcf.q_cfg.qm_maxlevel,
        qindex,
        (*cpi).oxcf.q_cfg.enable_chroma_deltaq as i32,
        (*cpi).oxcf.q_cfg.enable_hdr_deltaq as i32,
        (*cpi).oxcf.mode as i32 == ALLINTRA as i32,
        (*cpi).oxcf.tune_cfg.tuning,
    );
    av1_setup_block_planes(
        xd,
        (*seq_params).subsampling_x,
        (*seq_params).subsampling_y,
        num_planes,
    );
    av1_setup_src_planes(
        x as *mut macroblock,
        (*cpi).source,
        0,
        0,
        num_planes,
        fp_block_size,
    );
    av1_setup_dst_planes(
        ((*xd).plane).as_mut_ptr(),
        (*seq_params).sb_size,
        this_frame,
        0,
        0,
        0,
        num_planes,
    );
    if frame_is_intra_only(cm) == 0 {
        av1_setup_pre_planes(
            xd,
            0,
            last_frame,
            0,
            0,
            0 as *const scale_factors,
            num_planes,
        );
    }
    set_mi_offsets(mi_params, xd, 0, 0);
    (*xd).cfl.store_y = 0;
    av1_frame_init_quantizer(cpi as *mut AV1_COMP);
    av1_default_coef_probs(cm as *mut AV1Common);
    av1_init_mode_probs((*cm).fc as *mut frame_contexts);
    av1_init_mv_probs(cm as *mut AV1Common);
    av1_initialize_rd_consts(cpi as *mut AV1_COMP);
    (*enc_row_mt).sync_read_ptr = Some(av1_row_mt_sync_read_dummy);
    (*enc_row_mt).sync_write_ptr = Some(av1_row_mt_sync_write_dummy);
    if (*mt_info).num_workers > 1 {
        (*enc_row_mt).sync_read_ptr = Some(av1_row_mt_sync_read);
        (*enc_row_mt).sync_write_ptr = Some(av1_row_mt_sync_write);
        av1_fp_encode_tiles_row_mt(cpi);
    } else {
        first_pass_tiles(cpi, fp_block_size);
    }
    let mut stats: FRAME_STATS = accumulate_frame_stats(mb_stats, unit_rows, unit_cols);
    let total_raw_motion_err_count: i32 = if frame_is_intra_only(cm) != 0 {
        0
    } else {
        unit_rows * unit_cols
    };
    let raw_err_stdev: f64 =
        raw_motion_error_stdev(raw_motion_err_list, total_raw_motion_err_count) as f64;
    av1_free_firstpass_data(&raw mut (*cpi).firstpass_data);
    av1_dealloc_src_diff_buf(&raw mut (*cpi).td.mb, av1_num_planes(cm));
    if stats.image_data_start_row > unit_rows / 2 || stats.image_data_start_row == INVALID_ROW {
        stats.image_data_start_row = unit_rows / 2;
    }
    if stats.image_data_start_row > 0 {
        stats.intra_skip_count =
            if 0 > stats.intra_skip_count - stats.image_data_start_row * unit_cols * 2 {
                0
            } else {
                stats.intra_skip_count - stats.image_data_start_row * unit_cols * 2
            };
    }
    let twopass: *mut TWO_PASS = &raw mut (*(*cpi).ppi).twopass;
    let num_mbs_16X16: i32 = if (*cpi).oxcf.resize_cfg.resize_mode as i32 != RESIZE_NONE as i32 {
        (*cpi).initial_mbs
    } else {
        (*mi_params).MBs
    };
    let num_mbs: i32 = get_num_mbs(fp_block_size, num_mbs_16X16) as i32;
    stats.intra_factor = stats.intra_factor / num_mbs as f64;
    stats.brightness_factor = stats.brightness_factor / num_mbs as f64;
    let this_frame_stats: *mut FIRSTPASS_STATS = (*(*twopass).stats_buf_ctx).stats_in_end;
    update_firstpass_stats(
        cpi,
        &raw mut stats,
        raw_err_stdev,
        (*current_frame).frame_number as i32,
        ts_duration,
        fp_block_size,
    );
    if (*this_frame_stats).pcnt_inter < 0.2f64 && !last2_frame.is_null() {
        assign_frame_buffer_p(
            &raw mut *((*cm).ref_frame_map)
                .as_mut_ptr()
                .offset((get_ref_frame_map_idx
                    as unsafe extern "C-unwind" fn(*const AV1_COMMON, MV_REFERENCE_FRAME) -> i32)(
                    cm,
                    LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
                ) as isize),
            (*cm).ref_frame_map
                [get_ref_frame_map_idx(cm, GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME) as usize],
        );
    }
    if (*twopass).sr_update_lag > 3
        || (*current_frame).frame_number > 0 as u32
            && (*this_frame_stats).pcnt_inter > 0.20f64
            && (*this_frame_stats).intra_error
                / (if (*this_frame_stats).coded_error < 0 as f64 {
                    (*this_frame_stats).coded_error - 0.000001f64
                } else {
                    (*this_frame_stats).coded_error + 0.000001f64
                })
                > 2.0f64
    {
        if !golden_frame.is_null() {
            assign_frame_buffer_p(
                &raw mut *((*cm).ref_frame_map)
                    .as_mut_ptr()
                    .offset((get_ref_frame_map_idx
                        as unsafe extern "C-unwind" fn(
                            *const AV1_COMMON,
                            MV_REFERENCE_FRAME,
                        ) -> i32)(
                        cm, GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME
                    ) as isize),
                (*cm).ref_frame_map
                    [get_ref_frame_map_idx(cm, LAST_FRAME as i32 as MV_REFERENCE_FRAME) as usize],
            );
        }
        (*twopass).sr_update_lag = 1;
    } else {
        (*twopass).sr_update_lag += 1;
    }
    aom_extend_frame_borders_c(this_frame as *mut yv12_buffer_config, num_planes);
    assign_frame_buffer_p(
        &raw mut *((*cm).ref_frame_map)
            .as_mut_ptr()
            .offset((get_ref_frame_map_idx
                as unsafe extern "C-unwind" fn(*const AV1_COMMON, MV_REFERENCE_FRAME) -> i32)(
                cm,
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
            ) as isize),
        (*cm).cur_frame,
    );
    if (*current_frame).frame_number == 0 as u32
        && get_ref_frame_map_idx(cm, GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME) != INVALID_IDX
    {
        assign_frame_buffer_p(
            &raw mut *((*cm).ref_frame_map)
                .as_mut_ptr()
                .offset((get_ref_frame_map_idx
                    as unsafe extern "C-unwind" fn(*const AV1_COMMON, MV_REFERENCE_FRAME) -> i32)(
                    cm,
                    GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
                ) as isize),
            (*cm).ref_frame_map
                [get_ref_frame_map_idx(cm, LAST_FRAME as i32 as MV_REFERENCE_FRAME) as usize],
        );
    }
    if (*current_frame).frame_number == 0 as u32
        && get_ref_frame_map_idx(cm, LAST2_FRAME as i32 as MV_REFERENCE_FRAME) != INVALID_IDX
    {
        assign_frame_buffer_p(
            &raw mut *((*cm).ref_frame_map)
                .as_mut_ptr()
                .offset((get_ref_frame_map_idx
                    as unsafe extern "C-unwind" fn(*const AV1_COMMON, MV_REFERENCE_FRAME) -> i32)(
                    cm,
                    LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
                ) as isize),
            (*cm).ref_frame_map
                [get_ref_frame_map_idx(cm, LAST_FRAME as i32 as MV_REFERENCE_FRAME) as usize],
        );
    }
    print_reconstruction_frame(last_frame, (*current_frame).frame_number as i32, 0);
    (*current_frame).frame_number = ((*current_frame).frame_number).wrapping_add(1);
    (*cpi).ref_frame_flags = ref_frame_flags_backup;
    if frame_is_intra_only(cm) == 0 {
        release_scaled_references(cpi);
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_firstpass_info_init"
)]
pub unsafe extern "C-unwind" fn av1_firstpass_info_init(
    firstpass_info: *mut FIRSTPASS_INFO,
    ext_stats_buf: *mut FIRSTPASS_STATS,
    ext_stats_buf_size: i32,
) -> aom_codec_err_t {
    if cfg!(debug_assertions) as i32 != 0 && !(!ext_stats_buf.is_null() || ext_stats_buf_size == 0)
    {
        crate::platform::ferrisma_assert_fail(
            b"IMPLIES(ext_stats_buf == NULL, ext_stats_buf_size == 0)\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/firstpass.c\0" as *const u8 as *const core::ffi::c_char,
            1563 as u32,
            (::core::mem::transmute::<[u8; 24], [core::ffi::c_char; 24]>(
                *b"av1_firstpass_info_init\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if ext_stats_buf.is_null() {
        (*firstpass_info).stats_buf = ((*firstpass_info).static_stats_buf).as_mut_ptr();
        (*firstpass_info).stats_buf_size = (::core::mem::size_of::<[FIRSTPASS_STATS; 49]>()
            as usize)
            .wrapping_div(::core::mem::size_of::<FIRSTPASS_STATS>() as usize)
            as i32;
        (*firstpass_info).start_index = 0;
        (*firstpass_info).cur_index = 0;
        (*firstpass_info).stats_count = 0;
        (*firstpass_info).future_stats_count = 0;
        (*firstpass_info).past_stats_count = 0;
        memset(
            &raw mut (*firstpass_info).total_stats as *mut FIRSTPASS_STATS
                as *mut core::ffi::c_void,
            0,
            ::core::mem::size_of::<FIRSTPASS_STATS>() as usize,
        );
        if ext_stats_buf_size == 0 {
            return AOM_CODEC_OK;
        } else {
            return AOM_CODEC_ERROR;
        }
    } else {
        (*firstpass_info).stats_buf = ext_stats_buf;
        (*firstpass_info).stats_buf_size = ext_stats_buf_size;
        (*firstpass_info).start_index = 0;
        (*firstpass_info).cur_index = 0;
        (*firstpass_info).stats_count = (*firstpass_info).stats_buf_size;
        (*firstpass_info).future_stats_count = (*firstpass_info).stats_count;
        (*firstpass_info).past_stats_count = 0;
        memset(
            &raw mut (*firstpass_info).total_stats as *mut FIRSTPASS_STATS
                as *mut core::ffi::c_void,
            0,
            ::core::mem::size_of::<FIRSTPASS_STATS>() as usize,
        );
        let mut i: i32 = 0;
        while i < (*firstpass_info).stats_count {
            av1_accumulate_stats(
                &raw mut (*firstpass_info).total_stats,
                &raw mut *((*firstpass_info).stats_buf).offset(i as isize),
            );
            i += 1;
        }
    }
    return AOM_CODEC_OK;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_firstpass_info_move_cur_index"
)]
pub unsafe extern "C-unwind" fn av1_firstpass_info_move_cur_index(
    firstpass_info: *mut FIRSTPASS_INFO,
) -> aom_codec_err_t {
    if cfg!(debug_assertions) as i32 != 0
        && !((*firstpass_info).future_stats_count + (*firstpass_info).past_stats_count
            == (*firstpass_info).stats_count)
    {
        crate::platform::ferrisma_assert_fail(
            b"firstpass_info->future_stats_count + firstpass_info->past_stats_count == firstpass_info->stats_count\0"
                as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/firstpass.c\0" as *const u8
                as *const core::ffi::c_char,
            1601 as u32,
            (::core::mem::transmute::<
                [u8; 34],
                [core::ffi::c_char; 34],
            >(*b"av1_firstpass_info_move_cur_index\0"))
                .as_ptr(),
        );
    } else {
    };
    if (*firstpass_info).future_stats_count > 1 {
        (*firstpass_info).cur_index =
            ((*firstpass_info).cur_index + 1) % (*firstpass_info).stats_buf_size;
        (*firstpass_info).future_stats_count -= 1;
        (*firstpass_info).past_stats_count += 1;
        return AOM_CODEC_OK;
    } else {
        return AOM_CODEC_ERROR;
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_firstpass_info_pop"
)]
pub unsafe extern "C-unwind" fn av1_firstpass_info_pop(
    firstpass_info: *mut FIRSTPASS_INFO,
) -> aom_codec_err_t {
    if (*firstpass_info).stats_count > 0 && (*firstpass_info).past_stats_count > 0 {
        let next_start: i32 =
            ((*firstpass_info).start_index + 1) % (*firstpass_info).stats_buf_size;
        (*firstpass_info).start_index = next_start;
        (*firstpass_info).stats_count -= 1;
        (*firstpass_info).past_stats_count -= 1;
        return AOM_CODEC_OK;
    } else {
        return AOM_CODEC_ERROR;
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_firstpass_info_move_cur_index_and_pop"
)]
pub unsafe extern "C-unwind" fn av1_firstpass_info_move_cur_index_and_pop(
    firstpass_info: *mut FIRSTPASS_INFO,
) -> aom_codec_err_t {
    let mut ret: aom_codec_err_t = av1_firstpass_info_move_cur_index(firstpass_info);
    if ret as u32 != AOM_CODEC_OK as i32 as u32 {
        return ret;
    }
    ret = av1_firstpass_info_pop(firstpass_info);
    return ret;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_firstpass_info_push"
)]
pub unsafe extern "C-unwind" fn av1_firstpass_info_push(
    firstpass_info: *mut FIRSTPASS_INFO,
    input_stats: *const FIRSTPASS_STATS,
) -> aom_codec_err_t {
    if (*firstpass_info).stats_count < (*firstpass_info).stats_buf_size {
        let next_index: i32 = ((*firstpass_info).start_index + (*firstpass_info).stats_count)
            % (*firstpass_info).stats_buf_size;
        *((*firstpass_info).stats_buf).offset(next_index as isize) = *input_stats;
        (*firstpass_info).stats_count += 1;
        (*firstpass_info).future_stats_count += 1;
        av1_accumulate_stats(&raw mut (*firstpass_info).total_stats, input_stats);
        return AOM_CODEC_OK;
    } else {
        return AOM_CODEC_ERROR;
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_firstpass_info_peek"
)]
pub unsafe extern "C-unwind" fn av1_firstpass_info_peek(
    firstpass_info: *const FIRSTPASS_INFO,
    offset_from_cur: i32,
) -> *const FIRSTPASS_STATS {
    if offset_from_cur >= -(*firstpass_info).past_stats_count
        && offset_from_cur < (*firstpass_info).future_stats_count
    {
        let index: i32 =
            ((*firstpass_info).cur_index + offset_from_cur) % (*firstpass_info).stats_buf_size;
        return &raw mut *((*firstpass_info).stats_buf).offset(index as isize)
            as *mut FIRSTPASS_STATS;
    } else {
        return 0 as *const FIRSTPASS_STATS;
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_firstpass_info_future_count"
)]
pub unsafe extern "C-unwind" fn av1_firstpass_info_future_count(
    firstpass_info: *const FIRSTPASS_INFO,
    offset_from_cur: i32,
) -> i32 {
    if offset_from_cur < (*firstpass_info).future_stats_count {
        return (*firstpass_info).future_stats_count - offset_from_cur;
    }
    return 0;
}
