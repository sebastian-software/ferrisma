/*
 * Copyright (c) 2021, Alliance for Open Media. All rights reserved.
 *
 * This source code is subject to the terms of the BSD 2 Clause License and
 * the Alliance for Open Media Patent License 1.0. If the BSD 2 Clause License
 * was not distributed with this source code in the LICENSE file, you can
 * obtain it at www.aomedia.org/license/software. If the Alliance for Open
 * Media Patent License 1.0 was not distributed with this source code in the
 * PATENTS file, you can obtain it at www.aomedia.org/license/patent.
 */

// Ported from upstream/aom/av1/encoder/allintra_vis.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::aom::aom_codec::aom_internal_error;
use crate::aom_dsp::avg::aom_satd_c;
use crate::aom_mem::aom_mem::{aom_calloc, aom_free, aom_memalign};
use crate::aom_scale::generic::yv12config::{aom_free_frame_buffer, aom_realloc_frame_buffer};
use crate::av1::common::idct::av1_inverse_transform_block;
use crate::av1::common::reconintra::av1_predict_intra_block;
use crate::av1::common::scan::av1_scan_orders;
use crate::av1::encoder::aq_variance::av1_get_variance_boost_block_variance;
use crate::av1::encoder::av1_quantize::{
    av1_frame_init_quantizer, av1_highbd_quantize_fp_facade, av1_quantize_fp_facade,
};
use crate::av1::encoder::encodeframe::av1_get_perpixel_variance_facade;
use crate::av1::encoder::encodemb::{av1_setup_quant, av1_subtract_block};
use crate::av1::encoder::ethread::{
    av1_calc_mb_wiener_var_mt, av1_row_mt_sync_read, av1_row_mt_sync_read_dummy,
    av1_row_mt_sync_write, av1_row_mt_sync_write_dummy,
};
use crate::av1::encoder::hybrid_fwd_txfm::av1_quick_txfm;
use crate::av1::encoder::ratectrl::{av1_convert_q_to_qindex, av1_convert_qindex_to_q};
use crate::av1::encoder::rd::{
    av1_get_deltaq_offset, av1_model_rd_curvfit, av1_model_rd_from_var_lapndz,
};
use crate::av1::encoder::types::*;
use crate::platform::libm::{exp, fabs, log, log1p, log2, pow, round, sqrt};
use crate::types::*;
use libc::{abs, fclose, fopen, fscanf, memset};

#[inline]
extern "C-unwind" fn fclamp(value: f64, low: f64, high: f64) -> f64 {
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
static num_pels_log2_lookup: [u8; 22] = [
    4, 5, 5, 6, 7, 7, 8, 9, 9, 10, 11, 11, 12, 13, 13, 14, 6, 6, 8, 8, 10, 10,
];
static max_txsize_lookup: [TX_SIZE; 22] = [
    TX_4X4 as i32 as TX_SIZE,
    TX_4X4 as i32 as TX_SIZE,
    TX_4X4 as i32 as TX_SIZE,
    TX_8X8 as i32 as TX_SIZE,
    TX_8X8 as i32 as TX_SIZE,
    TX_8X8 as i32 as TX_SIZE,
    TX_16X16 as i32 as TX_SIZE,
    TX_16X16 as i32 as TX_SIZE,
    TX_16X16 as i32 as TX_SIZE,
    TX_32X32 as i32 as TX_SIZE,
    TX_32X32 as i32 as TX_SIZE,
    TX_32X32 as i32 as TX_SIZE,
    TX_64X64 as i32 as TX_SIZE,
    TX_64X64 as i32 as TX_SIZE,
    TX_64X64 as i32 as TX_SIZE,
    TX_64X64 as i32 as TX_SIZE,
    TX_4X4 as i32 as TX_SIZE,
    TX_4X4 as i32 as TX_SIZE,
    TX_8X8 as i32 as TX_SIZE,
    TX_8X8 as i32 as TX_SIZE,
    TX_16X16 as i32 as TX_SIZE,
    TX_16X16 as i32 as TX_SIZE,
];
static tx_size_wide: [i32; 19] = [
    4, 8, 16, 32, 64, 4, 8, 8, 16, 16, 32, 32, 64, 4, 16, 8, 32, 16, 64,
];
static txsize_to_bsize: [BLOCK_SIZE; 19] = [
    BLOCK_4X4,
    BLOCK_8X8,
    BLOCK_16X16,
    BLOCK_32X32,
    BLOCK_64X64,
    BLOCK_4X8,
    BLOCK_8X4,
    BLOCK_8X16,
    BLOCK_16X8,
    BLOCK_16X32,
    BLOCK_32X16,
    BLOCK_32X64,
    BLOCK_64X32,
    BLOCK_4X16,
    BLOCK_16X4,
    BLOCK_8X32,
    BLOCK_32X8,
    BLOCK_16X64,
    BLOCK_64X16,
];
#[inline]
unsafe extern "C-unwind" fn is_cur_buf_hbd(xd: *const MACROBLOCKD) -> i32 {
    return if (*(*xd).cur_buf).flags & YV12_FLAG_HIGHBITDEPTH != 0 {
        1
    } else {
        0
    };
}
#[inline]
unsafe extern "C-unwind" fn get_bit_depth_info(xd: *const MACROBLOCKD) -> BitDepthInfo {
    let mut bit_depth_info: BitDepthInfo = BitDepthInfo {
        bit_depth: 0,
        use_highbitdepth_buf: 0,
    };
    bit_depth_info.bit_depth = (*xd).bd;
    bit_depth_info.use_highbitdepth_buf = is_cur_buf_hbd(xd);
    if cfg!(debug_assertions) as i32 != 0
        && !(bit_depth_info.use_highbitdepth_buf != 0 || bit_depth_info.bit_depth == 8)
    {
        crate::platform::ferrisma_assert_fail(
            b"IMPLIES(!bit_depth_info.use_highbitdepth_buf, bit_depth_info.bit_depth == 8)\0"
                as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
            972 as u32,
            (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(*b"get_bit_depth_info\0"))
                .as_ptr(),
        );
    } else {
    };
    return bit_depth_info;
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
unsafe extern "C-unwind" fn set_mode_info_offsets(
    mi_params: *const CommonModeInfoParams,
    mbmi_ext_info: *const MBMIExtFrameBufferInfo,
    x: *mut MACROBLOCK,
    xd: *mut MACROBLOCKD,
    mi_row: i32,
    mi_col: i32,
) {
    set_mi_offsets(mi_params, xd, mi_row, mi_col);
    let ext_idx: i32 = get_mi_ext_idx(
        mi_row,
        mi_col,
        (*mi_params).mi_alloc_bsize,
        (*mbmi_ext_info).stride,
    ) as i32;
    (*x).mbmi_ext_frame = ((*mbmi_ext_info).frame_base).offset(ext_idx as isize);
}
#[inline]
unsafe extern "C-unwind" fn model_rd_from_sse(
    cpi: *const AV1_COMP,
    x: *const MACROBLOCK,
    plane_bsize: BLOCK_SIZE,
    plane: i32,
    sse: i64,
    num_samples: i32,
    rate: *mut i32,
    dist: *mut i64,
) {
    let xd: *const MACROBLOCKD = &(*x).e_mbd;
    let p: *const macroblock_plane =
        &*((*x).plane).as_ptr().offset(plane as isize) as *const macroblock_plane;
    let dequant_shift: i32 = if is_cur_buf_hbd(xd) != 0 {
        (*xd).bd - 5
    } else {
        3
    };
    if (*cpi).sf.rd_sf.simple_model_rd_from_var != 0 {
        let square_error: i64 = sse;
        let quantizer: i32 = *((*p).dequant_QTX).offset(1) as i32 >> dequant_shift;
        if quantizer < 120 {
            *rate = (if (square_error * (280 - quantizer) as i64 >> 16 - 9) < 2147483647 as i64 {
                square_error * (280 - quantizer) as i64 >> 16 - 9
            } else {
                2147483647 as i64
            }) as i32;
        } else {
            *rate = 0;
        }
        if cfg!(debug_assertions) as i32 != 0 && !(*rate >= 0) {
            crate::platform::ferrisma_assert_fail(
                b"*rate >= 0\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/model_rd.h\0" as *const u8 as *const core::ffi::c_char,
                150 as u32,
                (::core::mem::transmute::<[u8; 18], [core::ffi::c_char; 18]>(
                    *b"model_rd_from_sse\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        *dist = square_error * quantizer as i64 >> 8;
    } else {
        av1_model_rd_from_var_lapndz(
            sse,
            num_pels_log2_lookup[plane_bsize as usize] as u32,
            (*((*p).dequant_QTX).offset(1) as i32 >> dequant_shift) as u32,
            rate,
            dist,
        );
    }
    *dist <<= 4;
}
#[inline]
unsafe extern "C-unwind" fn model_rd_with_curvfit(
    cpi: *const AV1_COMP,
    x: *const MACROBLOCK,
    plane_bsize: BLOCK_SIZE,
    plane: i32,
    sse: i64,
    num_samples: i32,
    rate: *mut i32,
    dist: *mut i64,
) {
    let xd: *const MACROBLOCKD = &(*x).e_mbd;
    let p: *const macroblock_plane =
        &*((*x).plane).as_ptr().offset(plane as isize) as *const macroblock_plane;
    let dequant_shift: i32 = if is_cur_buf_hbd(xd) != 0 {
        (*xd).bd - 5
    } else {
        3
    };
    let qstep: i32 = if *((*p).dequant_QTX).offset(1) as i32 >> dequant_shift > 1 {
        *((*p).dequant_QTX).offset(1) as i32 >> dequant_shift
    } else {
        1
    };
    if sse == 0 as i64 {
        if !rate.is_null() {
            *rate = 0;
        }
        if !dist.is_null() {
            *dist = 0 as i64;
        }
        return;
    }
    let sse_norm: f64 = sse as f64 / num_samples as f64;
    let qstepsqr: f64 = qstep as f64 * qstep as f64;
    let xqr: f64 = log2(sse_norm / qstepsqr) as f64;
    let mut rate_dist_f: [f64; 2] = [0.; 2];
    av1_model_rd_curvfit(plane_bsize, sse_norm, xqr, rate_dist_f.as_mut_ptr());
    let dist_f: f64 = rate_dist_f[1] * sse_norm;
    let mut rate_i: i32 = ((if 0.0f64 > rate_dist_f[0] * num_samples as f64 {
        0.0f64
    } else {
        rate_dist_f[0] * num_samples as f64
    }) + 0.5f64) as i32;
    let mut dist_i: i64 = ((if 0.0f64 > dist_f * num_samples as f64 {
        0.0f64
    } else {
        dist_f * num_samples as f64
    }) + 0.5f64) as i64;
    if rate_i == 0 {
        dist_i = sse << 4;
    } else if (rate_i as i64 * (*x).rdmult as i64 + (1 << 9 >> 1) as i64 >> 9)
        + dist_i * (1 << RDDIV_BITS) as i64
        >= (0 as i64 * (*x).rdmult as i64 + (1 << 9 >> 1) as i64 >> 9)
            + (sse << 4) * (1 << RDDIV_BITS) as i64
    {
        rate_i = 0;
        dist_i = sse << 4;
    }
    if !rate.is_null() {
        *rate = rate_i;
    }
    if !dist.is_null() {
        *dist = dist_i;
    }
}
static model_rd_sse_fn: [model_rd_from_sse_type; 2] =
    [Some(model_rd_from_sse), Some(model_rd_with_curvfit)];
pub const MB_WIENER_PRED_BUF_STRIDE: i32 = 128;
pub const VAR_BOOST_MAX_BOOST: f64 = 8.0f64;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_alloc_mb_wiener_var_pred_buf"
)]
pub unsafe extern "C-unwind" fn av1_alloc_mb_wiener_var_pred_buf(
    cm: *mut AV1_COMMON,
    td: *mut ThreadData,
) {
    let is_high_bitdepth: i32 = is_cur_buf_hbd(&raw mut (*td).mb.e_mbd) as i32;
    if cfg!(debug_assertions) as i32 != 0 && !((BLOCK_128X128 as i32) < BLOCK_SIZES_ALL as i32) {
        crate::platform::ferrisma_assert_fail(
            b"MB_WIENER_PRED_BLOCK_SIZE < BLOCK_SIZES_ALL\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/allintra_vis.c\0" as *const u8 as *const core::ffi::c_char,
            45 as u32,
            (::core::mem::transmute::<[u8; 33], [core::ffi::c_char; 33]>(
                *b"av1_alloc_mb_wiener_var_pred_buf\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let buf_width: i32 = block_size_wide[BLOCK_128X128 as i32 as usize] as i32;
    let buf_height: i32 = block_size_high[BLOCK_128X128 as i32 as usize] as i32;
    if cfg!(debug_assertions) as i32 != 0 && !(buf_width == 128) {
        crate::platform::ferrisma_assert_fail(
            b"buf_width == MB_WIENER_PRED_BUF_STRIDE\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/allintra_vis.c\0" as *const u8 as *const core::ffi::c_char,
            48 as u32,
            (::core::mem::transmute::<[u8; 33], [core::ffi::c_char; 33]>(
                *b"av1_alloc_mb_wiener_var_pred_buf\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let buf_size: usize = ((buf_width * buf_height) as usize)
        .wrapping_mul(::core::mem::size_of::<u8>() as usize)
        << is_high_bitdepth;
    if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
        crate::platform::ferrisma_assert_fail(
            b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/allintra_vis.c\0" as *const u8 as *const core::ffi::c_char,
            52 as u32,
            (::core::mem::transmute::<[u8; 33], [core::ffi::c_char; 33]>(
                *b"av1_alloc_mb_wiener_var_pred_buf\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    (*td).wiener_tmp_pred_buf = aom_memalign(32 as usize, buf_size) as *mut u8;
    if ((*td).wiener_tmp_pred_buf).is_null() {
        if cfg!(debug_assertions) {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate td->wiener_tmp_pred_buf at %s:%d\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/allintra_vis.c\0" as *const u8
                    as *const core::ffi::c_char,
                52,
            );
        } else {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate td->wiener_tmp_pred_buf\0" as *const u8
                    as *const core::ffi::c_char,
            );
        }
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_dealloc_mb_wiener_var_pred_buf"
)]
pub unsafe extern "C-unwind" fn av1_dealloc_mb_wiener_var_pred_buf(td: *mut ThreadData) {
    aom_free((*td).wiener_tmp_pred_buf as *mut core::ffi::c_void);
    (*td).wiener_tmp_pred_buf = 0 as *mut u8;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_init_mb_wiener_var_buffer"
)]
pub unsafe extern "C-unwind" fn av1_init_mb_wiener_var_buffer(cpi: *mut AV1_COMP) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    (*cpi).weber_bsize = BLOCK_8X8;
    if (*cpi).oxcf.enable_rate_guide_deltaq != 0 {
        if !((*cpi).mb_weber_stats).is_null()
            && !((*cpi).prep_rate_estimates).is_null()
            && !((*cpi).ext_rate_distribution).is_null()
        {
            return;
        }
    } else if !((*cpi).mb_weber_stats).is_null() {
        return;
    }
    if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
        crate::platform::ferrisma_assert_fail(
            b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/allintra_vis.c\0" as *const u8 as *const core::ffi::c_char,
            78 as u32,
            (::core::mem::transmute::<[u8; 30], [core::ffi::c_char; 30]>(
                *b"av1_init_mb_wiener_var_buffer\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    (*cpi).mb_weber_stats = aom_calloc(
        ((*cpi).frame_info.mi_rows * (*cpi).frame_info.mi_cols) as usize,
        ::core::mem::size_of::<WeberStats>() as usize,
    ) as *mut WeberStats;
    if ((*cpi).mb_weber_stats).is_null() {
        if cfg!(debug_assertions) {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate cpi->mb_weber_stats at %s:%d\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/allintra_vis.c\0" as *const u8
                    as *const core::ffi::c_char,
                78,
            );
        } else {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate cpi->mb_weber_stats\0" as *const u8
                    as *const core::ffi::c_char,
            );
        }
    }
    if (*cpi).oxcf.enable_rate_guide_deltaq != 0 {
        if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
            crate::platform::ferrisma_assert_fail(
                b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/allintra_vis.c\0" as *const u8
                    as *const core::ffi::c_char,
                84 as u32,
                (::core::mem::transmute::<[u8; 30], [core::ffi::c_char; 30]>(
                    *b"av1_init_mb_wiener_var_buffer\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        (*cpi).prep_rate_estimates = aom_calloc(
            ((*cpi).frame_info.mi_rows * (*cpi).frame_info.mi_cols) as usize,
            ::core::mem::size_of::<i32>() as usize,
        ) as *mut i32;
        if ((*cpi).prep_rate_estimates).is_null() {
            if cfg!(debug_assertions) {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate cpi->prep_rate_estimates at %s:%d\0" as *const u8
                        as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/allintra_vis.c\0" as *const u8
                        as *const core::ffi::c_char,
                    84,
                );
            } else {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate cpi->prep_rate_estimates\0" as *const u8
                        as *const core::ffi::c_char,
                );
            }
        }
        if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
            crate::platform::ferrisma_assert_fail(
                b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/allintra_vis.c\0" as *const u8
                    as *const core::ffi::c_char,
                89 as u32,
                (::core::mem::transmute::<[u8; 30], [core::ffi::c_char; 30]>(
                    *b"av1_init_mb_wiener_var_buffer\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        (*cpi).ext_rate_distribution = aom_calloc(
            ((*cpi).frame_info.mi_rows * (*cpi).frame_info.mi_cols) as usize,
            ::core::mem::size_of::<f64>() as usize,
        ) as *mut f64;
        if ((*cpi).ext_rate_distribution).is_null() {
            if cfg!(debug_assertions) {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate cpi->ext_rate_distribution at %s:%d\0" as *const u8
                        as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/allintra_vis.c\0" as *const u8
                        as *const core::ffi::c_char,
                    89,
                );
            } else {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate cpi->ext_rate_distribution\0" as *const u8
                        as *const core::ffi::c_char,
                );
            }
        }
    }
}
unsafe extern "C-unwind" fn get_satd(
    cpi: *mut AV1_COMP,
    bsize: BLOCK_SIZE,
    mi_row: i32,
    mi_col: i32,
) -> i64 {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let mi_wide: i32 = mi_size_wide[bsize as usize] as i32;
    let mi_high: i32 = mi_size_high[bsize as usize] as i32;
    let mi_step: i32 = mi_size_wide[(*cpi).weber_bsize as usize] as i32;
    let mb_stride: i32 = (*cpi).frame_info.mi_cols;
    let mut mb_count: i32 = 0;
    let mut satd: i64 = 0 as i64;
    let mut row: i32 = mi_row;
    while row < mi_row + mi_high {
        let mut col: i32 = mi_col;
        while col < mi_col + mi_wide {
            if !(row >= (*cm).mi_params.mi_rows || col >= (*cm).mi_params.mi_cols) {
                satd += (*((*cpi).mb_weber_stats)
                    .offset((row / mi_step * mb_stride + col / mi_step) as isize))
                .satd;
                mb_count += 1;
            }
            col += mi_step;
        }
        row += mi_step;
    }
    if mb_count != 0 {
        satd = (satd / mb_count as i64) as i32 as i64;
    }
    satd = if 1 as i64 > satd { 1 as i64 } else { satd };
    return satd as i32 as i64;
}
unsafe extern "C-unwind" fn get_sse(
    cpi: *mut AV1_COMP,
    bsize: BLOCK_SIZE,
    mi_row: i32,
    mi_col: i32,
) -> i64 {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let mi_wide: i32 = mi_size_wide[bsize as usize] as i32;
    let mi_high: i32 = mi_size_high[bsize as usize] as i32;
    let mi_step: i32 = mi_size_wide[(*cpi).weber_bsize as usize] as i32;
    let mb_stride: i32 = (*cpi).frame_info.mi_cols;
    let mut mb_count: i32 = 0;
    let mut distortion: i64 = 0 as i64;
    let mut row: i32 = mi_row;
    while row < mi_row + mi_high {
        let mut col: i32 = mi_col;
        while col < mi_col + mi_wide {
            if !(row >= (*cm).mi_params.mi_rows || col >= (*cm).mi_params.mi_cols) {
                distortion += (*((*cpi).mb_weber_stats)
                    .offset((row / mi_step * mb_stride + col / mi_step) as isize))
                .distortion;
                mb_count += 1;
            }
            col += mi_step;
        }
        row += mi_step;
    }
    if mb_count != 0 {
        distortion = (distortion / mb_count as i64) as i32 as i64;
    }
    distortion = if 1 as i64 > distortion {
        1 as i64
    } else {
        distortion
    };
    return distortion as i32 as i64;
}
unsafe extern "C-unwind" fn get_max_scale(
    cpi: *const AV1_COMP,
    bsize: BLOCK_SIZE,
    mi_row: i32,
    mi_col: i32,
) -> f64 {
    let cm: *const AV1_COMMON = &(*cpi).common;
    let mi_wide: i32 = mi_size_wide[bsize as usize] as i32;
    let mi_high: i32 = mi_size_high[bsize as usize] as i32;
    let mi_step: i32 = mi_size_wide[(*cpi).weber_bsize as usize] as i32;
    let mb_stride: i32 = (*cpi).frame_info.mi_cols;
    let mut min_max_scale: f64 = 10.0f64;
    let mut row: i32 = mi_row;
    while row < mi_row + mi_high {
        let mut col: i32 = mi_col;
        while col < mi_col + mi_wide {
            if !(row >= (*cm).mi_params.mi_rows || col >= (*cm).mi_params.mi_cols) {
                let weber_stats: *const WeberStats = &raw mut *((*cpi).mb_weber_stats)
                    .offset((row / mi_step * mb_stride + col / mi_step) as isize)
                    as *mut WeberStats;
                if !((*weber_stats).max_scale < 1.0f64) {
                    if (*weber_stats).max_scale < min_max_scale {
                        min_max_scale = (*weber_stats).max_scale;
                    }
                }
            }
            col += mi_step;
        }
        row += mi_step;
    }
    return min_max_scale;
}
unsafe extern "C-unwind" fn get_window_wiener_var(
    cpi: *const AV1_COMP,
    bsize: BLOCK_SIZE,
    mi_row: i32,
    mi_col: i32,
) -> i32 {
    let cm: *const AV1_COMMON = &(*cpi).common;
    let mi_wide: i32 = mi_size_wide[bsize as usize] as i32;
    let mi_high: i32 = mi_size_high[bsize as usize] as i32;
    let mi_step: i32 = mi_size_wide[(*cpi).weber_bsize as usize] as i32;
    let mut sb_wiener_var: i32 = 0;
    let mb_stride: i32 = (*cpi).frame_info.mi_cols;
    let mut mb_count: i32 = 0;
    let mut base_num: f64 = 1 as f64;
    let mut base_den: f64 = 1 as f64;
    let mut base_reg: f64 = 1 as f64;
    let mut row: i32 = mi_row;
    while row < mi_row + mi_high {
        let mut col: i32 = mi_col;
        while col < mi_col + mi_wide {
            if !(row >= (*cm).mi_params.mi_rows || col >= (*cm).mi_params.mi_cols) {
                let weber_stats: *const WeberStats = &raw mut *((*cpi).mb_weber_stats)
                    .offset((row / mi_step * mb_stride + col / mi_step) as isize)
                    as *mut WeberStats;
                base_num += (*weber_stats).distortion as f64
                    * sqrt((*weber_stats).src_variance as f64)
                    * (*weber_stats).rec_pix_max as i32 as f64;
                base_den += fabs(
                    (*weber_stats).rec_pix_max as i32 as f64
                        * sqrt((*weber_stats).src_variance as f64)
                        - (*weber_stats).src_pix_max as i32 as f64
                            * sqrt((*weber_stats).rec_variance as f64),
                );
                base_reg += sqrt((*weber_stats).distortion as f64)
                    * sqrt((*weber_stats).src_pix_max as f64)
                    * 0.1f64;
                mb_count += 1;
            }
            col += mi_step;
        }
        row += mi_step;
    }
    sb_wiener_var = ((base_num + base_reg) / (base_den + base_reg) / mb_count as f64) as i32;
    sb_wiener_var = if 1 > sb_wiener_var { 1 } else { sb_wiener_var };
    return sb_wiener_var;
}
unsafe extern "C-unwind" fn get_var_perceptual_ai(
    cpi: *const AV1_COMP,
    bsize: BLOCK_SIZE,
    mi_row: i32,
    mi_col: i32,
) -> i32 {
    let cm: *const AV1_COMMON = &(*cpi).common;
    let mi_wide: i32 = mi_size_wide[bsize as usize] as i32;
    let mi_high: i32 = mi_size_high[bsize as usize] as i32;
    let mut sb_wiener_var: i32 = get_window_wiener_var(cpi, bsize, mi_row, mi_col);
    if mi_row >= mi_high / 2 {
        sb_wiener_var =
            if sb_wiener_var < get_window_wiener_var(cpi, bsize, mi_row - mi_high / 2, mi_col) {
                sb_wiener_var
            } else {
                get_window_wiener_var(cpi, bsize, mi_row - mi_high / 2, mi_col)
            };
    }
    if mi_row <= (*cm).mi_params.mi_rows - mi_high - mi_high / 2 {
        sb_wiener_var =
            if sb_wiener_var < get_window_wiener_var(cpi, bsize, mi_row + mi_high / 2, mi_col) {
                sb_wiener_var
            } else {
                get_window_wiener_var(cpi, bsize, mi_row + mi_high / 2, mi_col)
            };
    }
    if mi_col >= mi_wide / 2 {
        sb_wiener_var =
            if sb_wiener_var < get_window_wiener_var(cpi, bsize, mi_row, mi_col - mi_wide / 2) {
                sb_wiener_var
            } else {
                get_window_wiener_var(cpi, bsize, mi_row, mi_col - mi_wide / 2)
            };
    }
    if mi_col <= (*cm).mi_params.mi_cols - mi_wide - mi_wide / 2 {
        sb_wiener_var =
            if sb_wiener_var < get_window_wiener_var(cpi, bsize, mi_row, mi_col + mi_wide / 2) {
                sb_wiener_var
            } else {
                get_window_wiener_var(cpi, bsize, mi_row, mi_col + mi_wide / 2)
            };
    }
    return sb_wiener_var;
}
unsafe extern "C-unwind" fn rate_estimator(
    qcoeff: *const tran_low_t,
    eob: i32,
    tx_size: TX_SIZE,
) -> i32 {
    let scan_order: *const SCAN_ORDER = &*(*(&raw const av1_scan_orders)
        .cast::<[SCAN_ORDER; 16]>()
        .offset(tx_size as isize))
    .as_ptr()
    .offset(DCT_DCT as i32 as isize) as *const SCAN_ORDER;
    if cfg!(debug_assertions) as i32 != 0
        && !(1 << num_pels_log2_lookup[txsize_to_bsize[tx_size as usize] as usize] as i32 >= eob)
    {
        crate::platform::ferrisma_assert_fail(
            b"(1 << num_pels_log2_lookup[txsize_to_bsize[tx_size]]) >= eob\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/allintra_vis.c\0" as *const u8 as *const core::ffi::c_char,
            251 as u32,
            (::core::mem::transmute::<[u8; 15], [core::ffi::c_char; 15]>(*b"rate_estimator\0"))
                .as_ptr(),
        );
    } else {
    };
    let mut rate_cost: i32 = 1;
    let mut idx: i32 = 0;
    while idx < eob {
        let abs_level: i32 =
            abs(*qcoeff.offset(*((*scan_order).scan).offset(idx as isize) as isize));
        rate_cost += (log1p(abs_level as f64) / log(2.0f64)) as i32 + 1 + (abs_level > 0) as i32;
        idx += 1;
    }
    return rate_cost << AV1_PROB_COST_SHIFT;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_calc_mb_wiener_var_row"
)]
pub unsafe extern "C-unwind" fn av1_calc_mb_wiener_var_row(
    cpi: *mut AV1_COMP,
    x: *mut MACROBLOCK,
    xd: *mut MACROBLOCKD,
    mi_row: i32,
    src_diff: *mut i16,
    coeff: *mut tran_low_t,
    qcoeff: *mut tran_low_t,
    dqcoeff: *mut tran_low_t,
    sum_rec_distortion: *mut f64,
    sum_est_rate: *mut f64,
    pred_buffer: *mut u8,
) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let buffer: *mut u8 = (*(*cpi).source).c2rust_unnamed_4.c2rust_unnamed.y_buffer;
    let buf_stride: i32 = (*(*cpi).source).c2rust_unnamed_3.c2rust_unnamed.y_stride;
    let mut mbmi: MB_MODE_INFO = MB_MODE_INFO {
        bsize: BLOCK_4X4,
        partition: 0,
        mode: 0,
        uv_mode: 0,
        current_qindex: 0,
        mv: [int_mv { as_int: 0 }; 2],
        ref_frame: [0; 2],
        interp_filters: int_interpfilters { as_int: 0 },
        motion_mode: 0,
        num_proj_ref: 0,
        overlappable_neighbors: 0,
        wm_params: WarpedMotionParams {
            wmmat: [0; 6],
            alpha: 0,
            beta: 0,
            gamma: 0,
            delta: 0,
            wmtype: 0,
            invalid: 0,
        },
        interintra_mode: 0,
        interintra_wedge_index: 0,
        interinter_comp: INTERINTER_COMPOUND_DATA {
            seg_mask: 0 as *mut u8,
            wedge_index: 0,
            wedge_sign: 0,
            mask_type: 0,
            type_0: 0,
        },
        angle_delta: [0; 2],
        filter_intra_mode_info: FILTER_INTRA_MODE_INFO {
            filter_intra_mode: 0,
            use_filter_intra: 0,
        },
        cfl_alpha_signs: 0,
        cfl_alpha_idx: 0,
        palette_mode_info: PALETTE_MODE_INFO {
            palette_colors: [0; 24],
            palette_size: [0; 2],
        },
        skip_txfm: 0,
        tx_size: 0,
        inter_tx_size: [0; 16],
        delta_lf_from_base: 0,
        delta_lf: [0; 4],
        segment_id_seg_id_predicted_ref_mv_idx_skip_mode_use_intrabc_comp_group_idx_compound_idx_use_wedge_interintra_cdef_strength: [0; 2],
        c2rust_padding: [0; 7],
    };
    memset(
        &raw mut mbmi as *mut MB_MODE_INFO as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<MB_MODE_INFO>() as usize,
    );
    let mut mbmi_ptr: *mut MB_MODE_INFO = &raw mut mbmi;
    (*xd).mi = &raw mut mbmi_ptr;
    let bsize: BLOCK_SIZE = (*cpi).weber_bsize;
    let tx_size: TX_SIZE = max_txsize_lookup[bsize as usize];
    let block_size: i32 = tx_size_wide[tx_size as usize];
    let coeff_count: i32 = block_size * block_size;
    let mb_step: i32 = mi_size_wide[bsize as usize] as i32;
    let bd_info: BitDepthInfo = get_bit_depth_info(xd) as BitDepthInfo;
    let mt_info: *const MultiThreadInfo = &raw mut (*cpi).mt_info;
    let intra_mt: *const AV1EncAllIntraMultiThreadInfo = &(*mt_info).intra_mt;
    let intra_row_mt_sync: *mut AV1EncRowMultiThreadSync = &raw mut (*(*cpi).ppi).intra_row_mt_sync;
    let mi_cols: i32 = (*cm).mi_params.mi_cols;
    let mt_thread_id: i32 = mi_row / mb_step;
    let mt_unit_step: i32 = mi_size_wide[BLOCK_64X64 as i32 as usize] as i32;
    let mt_unit_cols: i32 = (mi_cols + (mt_unit_step >> 1)) / mt_unit_step;
    let mut mt_unit_col: i32 = 0;
    let is_high_bitdepth: i32 = is_cur_buf_hbd(xd) as i32;
    let mut dst_buffer: *mut u8 = pred_buffer;
    let dst_buffer_stride: i32 = MB_WIENER_PRED_BUF_STRIDE;
    if is_high_bitdepth != 0 {
        let pred_buffer_16: *mut u16 = pred_buffer as *mut u16;
        dst_buffer = (pred_buffer_16 as usize >> 1) as *mut u8;
    }
    let mut mi_col: i32 = 0;
    while mi_col < mi_cols {
        if mi_col % mt_unit_step == 0 {
            ((*intra_mt).intra_sync_read_ptr).expect("non-null function pointer")(
                intra_row_mt_sync,
                mt_thread_id,
                mt_unit_col,
            );
            let num_workers: i32 =
                if (*mt_info).num_mod_workers[MOD_AI as i32 as usize] < (*mt_info).num_workers {
                    (*mt_info).num_mod_workers[MOD_AI as i32 as usize]
                } else {
                    (*mt_info).num_workers
                };
            if num_workers > 1 {
                let enc_row_mt: *const AV1EncRowMultiThreadInfo = &(*mt_info).enc_row_mt;
                crate::platform::sync_op(crate::platform::SyncOp::MutexLock((*enc_row_mt).mutex_));
                let exit: bool = (*enc_row_mt).mb_wiener_mt_exit;
                crate::platform::sync_op(crate::platform::SyncOp::MutexUnlock(
                    (*enc_row_mt).mutex_,
                ));
                if exit {
                    break;
                }
            }
        }
        let mut best_mode: PREDICTION_MODE = DC_PRED as i32 as PREDICTION_MODE;
        let mut best_intra_cost: i32 = i32::MAX;
        let mi_width: i32 = mi_size_wide[bsize as usize] as i32;
        let mi_height: i32 = mi_size_high[bsize as usize] as i32;
        set_mode_info_offsets(
            &raw mut (*cpi).common.mi_params,
            &raw mut (*cpi).mbmi_ext_info,
            x,
            xd,
            mi_row,
            mi_col,
        );
        set_mi_row_col(
            xd,
            &raw mut (*xd).tile,
            mi_row,
            mi_height,
            mi_col,
            mi_width,
            if mi_row + mi_height < (*cm).mi_params.mi_rows {
                mi_row + mi_height
            } else {
                (*cm).mi_params.mi_rows
            },
            if mi_col + mi_width < (*cm).mi_params.mi_cols {
                mi_col + mi_width
            } else {
                (*cm).mi_params.mi_cols
            },
        );
        set_plane_n4(
            xd,
            mi_size_wide[bsize as usize] as i32,
            mi_size_high[bsize as usize] as i32,
            av1_num_planes(cm),
        );
        (**((*xd).mi).offset(0)).bsize = bsize;
        (**((*xd).mi).offset(0)).motion_mode = SIMPLE_TRANSLATION as i32 as MOTION_MODE;
        if (*xd).up_available {
            (*xd).above_mbmi = 0 as *mut MB_MODE_INFO;
        }
        if (*xd).left_available {
            (*xd).left_mbmi = 0 as *mut MB_MODE_INFO;
        }
        let mb_buffer: *mut u8 = buffer
            .offset((mi_row * MI_SIZE * buf_stride) as isize)
            .offset((mi_col * MI_SIZE) as isize);
        let mut mode: PREDICTION_MODE = INTRA_MODE_START as i32 as PREDICTION_MODE;
        while (mode as i32) < INTRA_MODE_END as i32 {
            av1_predict_intra_block(
                xd,
                (*(*cm).seq_params).sb_size,
                (*(*cm).seq_params).enable_intra_edge_filter as i32,
                block_size,
                block_size,
                tx_size,
                mode,
                0,
                0,
                FILTER_INTRA_MODES as i32 as FILTER_INTRA_MODE,
                mb_buffer,
                buf_stride,
                dst_buffer,
                dst_buffer_stride,
                0,
                0,
                0,
            );
            av1_subtract_block(
                x,
                block_size,
                block_size,
                src_diff,
                block_size as isize,
                mb_buffer,
                buf_stride as isize,
                dst_buffer,
                dst_buffer_stride as isize,
                PLANE_TYPE_Y as i32,
                bsize,
                0,
                0,
                DCT_DCT as i32 as TX_TYPE,
                (*cpi).do_border_pad,
            );
            av1_quick_txfm(0, tx_size, bd_info, src_diff, block_size, coeff);
            let intra_cost: i32 = aom_satd_c(coeff, coeff_count);
            if intra_cost < best_intra_cost {
                best_intra_cost = intra_cost;
                best_mode = mode;
            }
            mode = mode.wrapping_add(1);
        }
        av1_predict_intra_block(
            xd,
            (*(*cm).seq_params).sb_size,
            (*(*cm).seq_params).enable_intra_edge_filter as i32,
            block_size,
            block_size,
            tx_size,
            best_mode,
            0,
            0,
            FILTER_INTRA_MODES as i32 as FILTER_INTRA_MODE,
            mb_buffer,
            buf_stride,
            dst_buffer,
            dst_buffer_stride,
            0,
            0,
            0,
        );
        av1_subtract_block(
            x,
            block_size,
            block_size,
            src_diff,
            block_size as isize,
            mb_buffer,
            buf_stride as isize,
            dst_buffer,
            dst_buffer_stride as isize,
            PLANE_TYPE_Y as i32,
            bsize,
            0,
            0,
            DCT_DCT as i32 as TX_TYPE,
            (*cpi).do_border_pad,
        );
        av1_quick_txfm(0, tx_size, bd_info, src_diff, block_size, coeff);
        let p: *const macroblock_plane =
            &raw mut *((*x).plane).as_mut_ptr().offset(0) as *mut macroblock_plane;
        let mut eob: u16 = 0;
        let scan_order: *const SCAN_ORDER = &*(*(&raw const av1_scan_orders)
            .cast::<[SCAN_ORDER; 16]>()
            .offset(tx_size as isize))
        .as_ptr()
        .offset(DCT_DCT as i32 as isize)
            as *const SCAN_ORDER;
        let mut quant_param: QUANT_PARAM = QUANT_PARAM {
            log_scale: 0,
            tx_size: 0,
            qmatrix: 0 as *const qm_val_t,
            iqmatrix: 0 as *const qm_val_t,
            use_quant_b_adapt: 0,
            use_optimize_b: 0,
            xform_quant_idx: 0,
        };
        let pix_num: i32 =
            1 << num_pels_log2_lookup[txsize_to_bsize[tx_size as usize] as usize] as i32;
        av1_setup_quant(
            tx_size,
            0,
            AV1_XFORM_QUANT_FP as i32,
            0,
            &raw mut quant_param,
        );
        if is_cur_buf_hbd(xd) != 0 {
            av1_highbd_quantize_fp_facade(
                coeff,
                pix_num as isize,
                p as *const MACROBLOCK_PLANE,
                qcoeff,
                dqcoeff,
                &raw mut eob,
                scan_order,
                &raw mut quant_param,
            );
        } else {
            av1_quantize_fp_facade(
                coeff,
                pix_num as isize,
                p as *const MACROBLOCK_PLANE,
                qcoeff,
                dqcoeff,
                &raw mut eob,
                scan_order,
                &raw mut quant_param,
            );
        }
        if (*cpi).oxcf.enable_rate_guide_deltaq != 0 {
            let rate_cost: i32 = rate_estimator(qcoeff, eob as i32, tx_size) as i32;
            *((*cpi).prep_rate_estimates).offset(
                (mi_row / mb_step * (*cpi).frame_info.mi_cols + mi_col / mb_step) as isize,
            ) = rate_cost;
        }
        av1_inverse_transform_block(
            xd,
            dqcoeff,
            0,
            DCT_DCT as i32 as TX_TYPE,
            tx_size,
            dst_buffer,
            dst_buffer_stride,
            eob as i32,
            0,
        );
        let weber_stats: *mut WeberStats = &raw mut *((*cpi).mb_weber_stats)
            .offset((mi_row / mb_step * (*cpi).frame_info.mi_cols + mi_col / mb_step) as isize)
            as *mut WeberStats;
        (*weber_stats).rec_pix_max = 1 as i16;
        (*weber_stats).rec_variance = 0 as i64;
        (*weber_stats).src_pix_max = 1 as i16;
        (*weber_stats).src_variance = 0 as i64;
        (*weber_stats).distortion = 0 as i64;
        let mut src_mean: i64 = 0 as i64;
        let mut rec_mean: i64 = 0 as i64;
        let mut dist_mean: i64 = 0 as i64;
        let mut pix_row: i32 = 0;
        while pix_row < block_size {
            let mut pix_col: i32 = 0;
            while pix_col < block_size {
                let mut src_pix: i32 = 0;
                let mut rec_pix: i32 = 0;
                if is_cur_buf_hbd(xd) != 0 {
                    let src: *mut u16 = ((mb_buffer as usize) << 1) as *mut u16;
                    let rec: *mut u16 = ((dst_buffer as usize) << 1) as *mut u16;
                    src_pix = *src.offset((pix_row * buf_stride + pix_col) as isize) as i32;
                    rec_pix = *rec.offset((pix_row * dst_buffer_stride + pix_col) as isize) as i32;
                } else {
                    src_pix = *mb_buffer.offset((pix_row * buf_stride + pix_col) as isize) as i32;
                    rec_pix =
                        *dst_buffer.offset((pix_row * dst_buffer_stride + pix_col) as isize) as i32;
                }
                src_mean += src_pix as i64;
                rec_mean += rec_pix as i64;
                dist_mean += (src_pix - rec_pix) as i64;
                (*weber_stats).src_variance += (src_pix * src_pix) as i64;
                (*weber_stats).rec_variance += (rec_pix * rec_pix) as i64;
                (*weber_stats).src_pix_max = (if (*weber_stats).src_pix_max as i32 > src_pix {
                    (*weber_stats).src_pix_max as i32
                } else {
                    src_pix
                }) as i16;
                (*weber_stats).rec_pix_max = (if (*weber_stats).rec_pix_max as i32 > rec_pix {
                    (*weber_stats).rec_pix_max as i32
                } else {
                    rec_pix
                }) as i16;
                (*weber_stats).distortion += ((src_pix - rec_pix) * (src_pix - rec_pix)) as i64;
                pix_col += 1;
            }
            pix_row += 1;
        }
        if (*cpi).oxcf.intra_mode_cfg.auto_intra_tools_off {
            *sum_rec_distortion += (*weber_stats).distortion as f64;
            let mut est_block_rate: i32 = 0;
            let mut est_block_dist: i64 = 0 as i64;
            (model_rd_sse_fn[MODELRD_LEGACY as i32 as usize]).expect("non-null function pointer")(
                cpi,
                x,
                bsize,
                0,
                (*weber_stats).distortion,
                pix_num,
                &raw mut est_block_rate,
                &raw mut est_block_dist,
            );
            *sum_est_rate += est_block_rate as f64;
        }
        (*weber_stats).src_variance -= src_mean * src_mean / pix_num as i64;
        (*weber_stats).rec_variance -= rec_mean * rec_mean / pix_num as i64;
        (*weber_stats).distortion -= dist_mean * dist_mean / pix_num as i64;
        (*weber_stats).satd = best_intra_cost as i64;
        *qcoeff.offset(0) = 0 as tran_low_t;
        let mut max_scale: i32 = 0;
        let mut idx: i32 = 1;
        while idx < coeff_count {
            let abs_qcoeff: i32 = abs(*qcoeff.offset(idx as isize)) as i32;
            max_scale = if max_scale > abs_qcoeff {
                max_scale
            } else {
                abs_qcoeff
            };
            idx += 1;
        }
        (*weber_stats).max_scale = max_scale as f64;
        if (mi_col + mb_step) % mt_unit_step == 0 || mi_col + mb_step >= mi_cols {
            ((*intra_mt).intra_sync_write_ptr).expect("non-null function pointer")(
                intra_row_mt_sync,
                mt_thread_id,
                mt_unit_col,
                mt_unit_cols,
            );
            mt_unit_col += 1;
        }
        mi_col += mb_step;
    }
    (*xd).mi = 0 as *mut *mut MB_MODE_INFO;
}
unsafe extern "C-unwind" fn calc_mb_wiener_var(
    cpi: *mut AV1_COMP,
    sum_rec_distortion: *mut f64,
    sum_est_rate: *mut f64,
) {
    let x: *mut MACROBLOCK = &raw mut (*cpi).td.mb;
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let bsize: BLOCK_SIZE = (*cpi).weber_bsize;
    let mb_step: i32 = mi_size_wide[bsize as usize] as i32;
    let mut src_diff: crate::platform::Aligned32<[i16; 1024]> =
        crate::platform::Aligned32([0; 1024]);
    let mut coeff: crate::platform::Aligned32<[tran_low_t; 1024]> =
        crate::platform::Aligned32([0; 1024]);
    let mut qcoeff: crate::platform::Aligned32<[tran_low_t; 1024]> =
        crate::platform::Aligned32([0; 1024]);
    let mut dqcoeff: crate::platform::Aligned32<[tran_low_t; 1024]> =
        crate::platform::Aligned32([0; 1024]);
    let mut mi_row: i32 = 0;
    while mi_row < (*cpi).frame_info.mi_rows {
        av1_calc_mb_wiener_var_row(
            cpi,
            x,
            xd,
            mi_row,
            src_diff.0.as_mut_ptr(),
            coeff.0.as_mut_ptr(),
            qcoeff.0.as_mut_ptr(),
            dqcoeff.0.as_mut_ptr(),
            sum_rec_distortion,
            sum_est_rate,
            (*cpi).td.wiener_tmp_pred_buf,
        );
        mi_row += mb_step;
    }
}
unsafe extern "C-unwind" fn estimate_wiener_var_norm(
    cpi: *mut AV1_COMP,
    norm_block_size: BLOCK_SIZE,
) -> i64 {
    let cm: *const AV1_COMMON = &raw mut (*cpi).common;
    let mut norm_factor: i64 = 1 as i64;
    if cfg!(debug_assertions) as i32 != 0
        && !(norm_block_size as i32 >= BLOCK_16X16 as i32
            && norm_block_size as i32 <= BLOCK_128X128 as i32)
    {
        crate::platform::ferrisma_assert_fail(
            b"norm_block_size >= BLOCK_16X16 && norm_block_size <= BLOCK_128X128\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/allintra_vis.c\0" as *const u8 as *const core::ffi::c_char,
            497 as u32,
            (::core::mem::transmute::<[u8; 25], [core::ffi::c_char; 25]>(
                *b"estimate_wiener_var_norm\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let norm_step: i32 = mi_size_wide[norm_block_size as usize] as i32;
    let mut sb_wiener_log: f64 = 0 as f64;
    let mut sb_count: f64 = 0 as f64;
    let mut mi_row: i32 = 0;
    while mi_row < (*cm).mi_params.mi_rows {
        let mut mi_col: i32 = 0;
        while mi_col < (*cm).mi_params.mi_cols {
            let sb_wiener_var: i32 =
                get_var_perceptual_ai(cpi, norm_block_size, mi_row, mi_col) as i32;
            let satd: i64 = get_satd(cpi, norm_block_size, mi_row, mi_col) as i64;
            let sse: i64 = get_sse(cpi, norm_block_size, mi_row, mi_col) as i64;
            let scaled_satd: f64 = satd as f64 / sqrt(sse as f64) as f64;
            sb_wiener_log += scaled_satd * log(sb_wiener_var as f64);
            sb_count += scaled_satd;
            mi_col += norm_step;
        }
        mi_row += norm_step;
    }
    if sb_count > 0 as f64 {
        norm_factor = exp(sb_wiener_log / sb_count) as i64;
    }
    norm_factor = if 1 as i64 > norm_factor {
        1 as i64
    } else {
        norm_factor
    };
    return norm_factor;
}
unsafe extern "C-unwind" fn automatic_intra_tools_off(
    cpi: *mut AV1_COMP,
    sum_rec_distortion: f64,
    sum_est_rate: f64,
) {
    if !(*cpi).oxcf.intra_mode_cfg.auto_intra_tools_off {
        return;
    }
    let high_quality_qindex: i32 = 128;
    let high_quality_bpp: f64 = 2.0f64;
    let high_quality_dist_per_pix: f64 = 4.0f64;
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let qindex: i32 = (*cm).quant_params.base_qindex;
    let dist_per_pix: f64 = sum_rec_distortion / ((*cm).width * (*cm).height) as f64;
    let estimate_bpp: f64 = sum_est_rate / ((*cm).width * (*cm).height * 100) as f64;
    if qindex < high_quality_qindex
        && estimate_bpp > high_quality_bpp
        && dist_per_pix < high_quality_dist_per_pix
    {
        (*cpi).oxcf.intra_mode_cfg.enable_smooth_intra = 0 != 0;
        (*cpi).oxcf.intra_mode_cfg.enable_paeth_intra = 0 != 0;
        (*cpi).oxcf.intra_mode_cfg.enable_cfl_intra = 0 != 0;
        (*cpi).oxcf.intra_mode_cfg.enable_diagonal_intra = 0 != 0;
    }
}
unsafe extern "C-unwind" fn ext_rate_guided_quantization(cpi: *mut AV1_COMP) {
    let mb_step: i32 = mi_size_wide[(*cpi).weber_bsize as usize] as i32;
    let block_step: i32 = 4;
    let filename: *const core::ffi::c_char = (*cpi).oxcf.rate_distribution_info;
    let pfile: *mut FILE =
        fopen(filename, b"r\0" as *const u8 as *const core::ffi::c_char) as *mut FILE;
    if pfile.is_null() {
        if cfg!(debug_assertions) as i32 != 0 && pfile.is_null() {
            crate::platform::ferrisma_assert_fail(
                b"pfile != NULL\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/allintra_vis.c\0" as *const u8
                    as *const core::ffi::c_char,
                553 as u32,
                (::core::mem::transmute::<[u8; 29], [core::ffi::c_char; 29]>(
                    *b"ext_rate_guided_quantization\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        return;
    }
    let mut ext_rate_sum: f64 = 0.0f64;
    let mut row: i32 = 0;
    while row < (*cpi).frame_info.mi_rows {
        let mut col: i32 = 0;
        while col < (*cpi).frame_info.mi_cols {
            let mut val: f32 = 0.;
            let fields_converted: i32 = fscanf(
                pfile,
                b"%f\0" as *const u8 as *const core::ffi::c_char,
                &raw mut val as *mut f32,
            ) as i32;
            if fields_converted != 1 {
                if cfg!(debug_assertions) as i32 != 0 && !(fields_converted == 1) {
                    crate::platform::ferrisma_assert_fail(
                        b"fields_converted == 1\0" as *const u8 as *const core::ffi::c_char,
                        b"upstream/aom/av1/encoder/allintra_vis.c\0" as *const u8
                            as *const core::ffi::c_char,
                        563 as u32,
                        (::core::mem::transmute::<[u8; 29], [core::ffi::c_char; 29]>(
                            *b"ext_rate_guided_quantization\0",
                        ))
                        .as_ptr(),
                    );
                } else {
                };
                fclose(pfile);
                return;
            }
            ext_rate_sum += val as f64;
            *((*cpi).ext_rate_distribution)
                .offset((row / mb_step * (*cpi).frame_info.mi_cols + col / mb_step) as isize) =
                val as f64;
            col += block_step;
        }
        row += block_step;
    }
    fclose(pfile);
    let mut uniform_rate_sum: i32 = 0;
    let mut row_0: i32 = 0;
    while row_0 < (*cpi).frame_info.mi_rows {
        let mut col_0: i32 = 0;
        while col_0 < (*cpi).frame_info.mi_cols {
            let mut rate_sum: i32 = 0;
            let mut r: i32 = 0;
            while r < block_step {
                let mut c: i32 = 0;
                while c < block_step {
                    let mi_row: i32 = row_0 + r;
                    let mi_col: i32 = col_0 + c;
                    rate_sum += *((*cpi).prep_rate_estimates).offset(
                        (mi_row / mb_step * (*cpi).frame_info.mi_cols + mi_col / mb_step) as isize,
                    );
                    c += mb_step;
                }
                r += mb_step;
            }
            uniform_rate_sum += rate_sum;
            col_0 += block_step;
        }
        row_0 += block_step;
    }
    let scale: f64 = uniform_rate_sum as f64 / ext_rate_sum;
    (*cpi).ext_rate_scale = scale;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_set_mb_wiener_variance"
)]
pub unsafe extern "C-unwind" fn av1_set_mb_wiener_variance(cpi: *mut AV1_COMP) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let seq_params: *const SequenceHeader = (*cm).seq_params;
    if aom_realloc_frame_buffer(
        &raw mut (*(*cm).cur_frame).buf,
        (*cm).width,
        (*cm).height,
        (*seq_params).subsampling_x,
        (*seq_params).subsampling_y,
        (*seq_params).use_highbitdepth as i32,
        (*cpi).oxcf.border_in_pixels,
        (*cm).features.byte_alignment,
        0 as *mut aom_codec_frame_buffer_t,
        None,
        core::ptr::null_mut::<core::ffi::c_void>(),
        (*cpi).alloc_pyramid,
        0,
    ) != 0
    {
        aom_internal_error(
            (*cm).error,
            AOM_CODEC_MEM_ERROR,
            b"Failed to allocate frame buffer\0" as *const u8 as *const core::ffi::c_char,
        );
    }
    av1_alloc_mb_wiener_var_pred_buf(&raw mut (*cpi).common, &raw mut (*cpi).td);
    (*cpi).norm_wiener_variance = 0 as i64;
    let x: *mut MACROBLOCK = &raw mut (*cpi).td.mb;
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let mut mbmi: MB_MODE_INFO = MB_MODE_INFO {
        bsize: BLOCK_4X4,
        partition: 0,
        mode: 0,
        uv_mode: 0,
        current_qindex: 0,
        mv: [int_mv { as_int: 0 }; 2],
        ref_frame: [0; 2],
        interp_filters: int_interpfilters { as_int: 0 },
        motion_mode: 0,
        num_proj_ref: 0,
        overlappable_neighbors: 0,
        wm_params: WarpedMotionParams {
            wmmat: [0; 6],
            alpha: 0,
            beta: 0,
            gamma: 0,
            delta: 0,
            wmtype: 0,
            invalid: 0,
        },
        interintra_mode: 0,
        interintra_wedge_index: 0,
        interinter_comp: INTERINTER_COMPOUND_DATA {
            seg_mask: 0 as *mut u8,
            wedge_index: 0,
            wedge_sign: 0,
            mask_type: 0,
            type_0: 0,
        },
        angle_delta: [0; 2],
        filter_intra_mode_info: FILTER_INTRA_MODE_INFO {
            filter_intra_mode: 0,
            use_filter_intra: 0,
        },
        cfl_alpha_signs: 0,
        cfl_alpha_idx: 0,
        palette_mode_info: PALETTE_MODE_INFO {
            palette_colors: [0; 24],
            palette_size: [0; 2],
        },
        skip_txfm: 0,
        tx_size: 0,
        inter_tx_size: [0; 16],
        delta_lf_from_base: 0,
        delta_lf: [0; 4],
        segment_id_seg_id_predicted_ref_mv_idx_skip_mode_use_intrabc_comp_group_idx_compound_idx_use_wedge_interintra_cdef_strength: [0; 2],
        c2rust_padding: [0; 7],
    };
    memset(
        &raw mut mbmi as *mut MB_MODE_INFO as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<MB_MODE_INFO>() as usize,
    );
    let mut mbmi_ptr: *mut MB_MODE_INFO = &raw mut mbmi;
    (*xd).mi = &raw mut mbmi_ptr;
    (*cm).quant_params.base_qindex = (*cpi).oxcf.rc_cfg.cq_level;
    av1_frame_init_quantizer(cpi as *mut AV1_COMP);
    let mut sum_rec_distortion: f64 = 0.0f64;
    let mut sum_est_rate: f64 = 0.0f64;
    let mt_info: *mut MultiThreadInfo = &raw mut (*cpi).mt_info;
    let num_workers: i32 =
        if (*mt_info).num_mod_workers[MOD_AI as i32 as usize] < (*mt_info).num_workers {
            (*mt_info).num_mod_workers[MOD_AI as i32 as usize]
        } else {
            (*mt_info).num_workers
        };
    let intra_mt: *mut AV1EncAllIntraMultiThreadInfo = &raw mut (*mt_info).intra_mt;
    (*intra_mt).intra_sync_read_ptr = Some(av1_row_mt_sync_read_dummy);
    (*intra_mt).intra_sync_write_ptr = Some(av1_row_mt_sync_write_dummy);
    if num_workers > 1 && !(*cpi).oxcf.intra_mode_cfg.auto_intra_tools_off {
        (*intra_mt).intra_sync_read_ptr = Some(av1_row_mt_sync_read);
        (*intra_mt).intra_sync_write_ptr = Some(av1_row_mt_sync_write);
        av1_calc_mb_wiener_var_mt(
            cpi,
            num_workers,
            &raw mut sum_rec_distortion,
            &raw mut sum_est_rate,
        );
    } else {
        calc_mb_wiener_var(cpi, &raw mut sum_rec_distortion, &raw mut sum_est_rate);
    }
    automatic_intra_tools_off(cpi, sum_rec_distortion, sum_est_rate);
    if (*cpi).oxcf.enable_rate_guide_deltaq != 0 {
        ext_rate_guided_quantization(cpi);
    }
    let norm_block_size: BLOCK_SIZE = (*(*cm).seq_params).sb_size;
    (*cpi).norm_wiener_variance = estimate_wiener_var_norm(cpi, norm_block_size);
    let norm_step: i32 = mi_size_wide[norm_block_size as usize] as i32;
    let mut sb_wiener_log: f64 = 0 as f64;
    let mut sb_count: f64 = 0 as f64;
    let mut its_cnt: i32 = 0;
    while its_cnt < 2 {
        sb_wiener_log = 0 as f64;
        sb_count = 0 as f64;
        let mut mi_row: i32 = 0;
        while mi_row < (*cm).mi_params.mi_rows {
            let mut mi_col: i32 = 0;
            while mi_col < (*cm).mi_params.mi_cols {
                let mut sb_wiener_var: i32 =
                    get_var_perceptual_ai(cpi, norm_block_size, mi_row, mi_col);
                let mut beta: f64 = (*cpi).norm_wiener_variance as f64 / sb_wiener_var as f64;
                let min_max_scale: f64 =
                    if 1.0f64 > get_max_scale(cpi, (*(*cm).seq_params).sb_size, mi_row, mi_col) {
                        1.0f64
                    } else {
                        get_max_scale(cpi, (*(*cm).seq_params).sb_size, mi_row, mi_col)
                    };
                beta = if beta < 4 as f64 { beta } else { 4 as f64 };
                beta = if beta > 0.25f64 { beta } else { 0.25f64 };
                if !(beta < 1 as f64 / min_max_scale) {
                    sb_wiener_var = ((*cpi).norm_wiener_variance as f64 / beta) as i32;
                    let satd: i64 = get_satd(cpi, norm_block_size, mi_row, mi_col);
                    let sse: i64 = get_sse(cpi, norm_block_size, mi_row, mi_col);
                    let scaled_satd: f64 = satd as f64 / sqrt(sse as f64);
                    sb_wiener_log += scaled_satd * log(sb_wiener_var as f64);
                    sb_count += scaled_satd;
                }
                mi_col += norm_step;
            }
            mi_row += norm_step;
        }
        if sb_count > 0 as f64 {
            (*cpi).norm_wiener_variance = exp(sb_wiener_log / sb_count) as i64;
        }
        (*cpi).norm_wiener_variance = if 1 as i64 > (*cpi).norm_wiener_variance {
            1 as i64
        } else {
            (*cpi).norm_wiener_variance
        };
        its_cnt += 1;
    }
    (*xd).mi = 0 as *mut *mut MB_MODE_INFO;
    aom_free_frame_buffer(&raw mut (*(*cm).cur_frame).buf);
    av1_dealloc_mb_wiener_var_pred_buf(&raw mut (*cpi).td);
}
unsafe extern "C-unwind" fn get_rate_guided_quantizer(
    cpi: *const AV1_COMP,
    bsize: BLOCK_SIZE,
    mi_row: i32,
    mi_col: i32,
) -> i32 {
    let mb_step: i32 = mi_size_wide[(*cpi).weber_bsize as usize] as i32;
    let block_step: i32 = mi_size_wide[BLOCK_16X16 as i32 as usize] as i32;
    let mut sb_rate_hific: f64 = 0.0f64;
    let mut sb_rate_uniform: f64 = 0.0f64;
    let mut row: i32 = mi_row;
    while row < mi_row + mi_size_wide[bsize as usize] as i32 {
        let mut col: i32 = mi_col;
        while col < mi_col + mi_size_high[bsize as usize] as i32 {
            sb_rate_hific += *((*cpi).ext_rate_distribution)
                .offset((row / mb_step * (*cpi).frame_info.mi_cols + col / mb_step) as isize);
            let mut r: i32 = 0;
            while r < block_step {
                let mut c: i32 = 0;
                while c < block_step {
                    let this_row: i32 = row + r;
                    let this_col: i32 = col + c;
                    sb_rate_uniform += *((*cpi).prep_rate_estimates).offset(
                        (this_row / mb_step * (*cpi).frame_info.mi_cols + this_col / mb_step)
                            as isize,
                    ) as f64;
                    c += mb_step;
                }
                r += mb_step;
            }
            col += block_step;
        }
        row += block_step;
    }
    sb_rate_hific *= (*cpi).ext_rate_scale;
    let weight: f64 = 1.0f64;
    let rate_diff: f64 = weight * (sb_rate_hific - sb_rate_uniform) / sb_rate_uniform;
    let mut scale: f64 = pow(2 as f64, rate_diff);
    scale = scale * scale;
    let min_max_scale: f64 = if 1.0f64 > get_max_scale(cpi, bsize, mi_row, mi_col) {
        1.0f64
    } else {
        get_max_scale(cpi, bsize, mi_row, mi_col)
    };
    scale = 1.0f64
        / (if 1.0f64 / scale < min_max_scale {
            1.0f64 / scale
        } else {
            min_max_scale
        });
    let cm: *const AV1_COMMON = &(*cpi).common;
    let base_qindex: i32 = (*cm).quant_params.base_qindex;
    let mut offset: i32 = av1_get_deltaq_offset((*(*cm).seq_params).bit_depth, base_qindex, scale);
    let delta_q_info: *const DeltaQInfo = &(*cm).delta_q_info;
    let max_offset: i32 = (*delta_q_info).delta_q_res * 10;
    offset = if offset < max_offset - 1 {
        offset
    } else {
        max_offset - 1
    };
    offset = if offset > -max_offset + 1 {
        offset
    } else {
        -max_offset + 1
    };
    let mut qindex: i32 = (*cm).quant_params.base_qindex + offset;
    qindex = if qindex < 255 { qindex } else { 255 };
    qindex = if qindex > 0 { qindex } else { 0 };
    if base_qindex > MINQ {
        qindex = if qindex > 0 + 1 { qindex } else { 0 + 1 };
    }
    return qindex;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_get_sbq_perceptual_ai"
)]
pub unsafe extern "C-unwind" fn av1_get_sbq_perceptual_ai(
    cpi: *const AV1_COMP,
    bsize: BLOCK_SIZE,
    mi_row: i32,
    mi_col: i32,
) -> i32 {
    if (*cpi).oxcf.enable_rate_guide_deltaq != 0 {
        return get_rate_guided_quantizer(cpi, bsize, mi_row, mi_col);
    }
    let cm: *const AV1_COMMON = &(*cpi).common;
    let base_qindex: i32 = (*cm).quant_params.base_qindex;
    let sb_wiener_var: i32 = get_var_perceptual_ai(cpi, bsize, mi_row, mi_col);
    let mut offset: i32 = 0;
    let mut beta: f64 = (*cpi).norm_wiener_variance as f64 / sb_wiener_var as f64;
    let min_max_scale: f64 = if 1.0f64 > get_max_scale(cpi, bsize, mi_row, mi_col) {
        1.0f64
    } else {
        get_max_scale(cpi, bsize, mi_row, mi_col)
    };
    beta = 1.0f64
        / (if 1.0f64 / beta < min_max_scale {
            1.0f64 / beta
        } else {
            min_max_scale
        });
    beta = if beta < 4 as f64 { beta } else { 4 as f64 };
    beta = if beta > 0.25f64 { beta } else { 0.25f64 };
    offset = av1_get_deltaq_offset((*(*cm).seq_params).bit_depth, base_qindex, beta);
    let delta_q_info: *const DeltaQInfo = &(*cm).delta_q_info;
    offset = if offset < (*delta_q_info).delta_q_res * 20 - 1 {
        offset
    } else {
        (*delta_q_info).delta_q_res * 20 - 1
    };
    offset = if offset > -(*delta_q_info).delta_q_res * 20 + 1 {
        offset
    } else {
        -(*delta_q_info).delta_q_res * 20 + 1
    };
    let mut qindex: i32 = (*cm).quant_params.base_qindex + offset;
    qindex = if qindex < 255 { qindex } else { 255 };
    qindex = if qindex > 0 { qindex } else { 0 };
    if base_qindex > MINQ {
        qindex = if qindex > 0 + 1 { qindex } else { 0 + 1 };
    }
    return qindex;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_init_mb_ur_var_buffer"
)]
pub unsafe extern "C-unwind" fn av1_init_mb_ur_var_buffer(cpi: *mut AV1_COMP) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    if !((*cpi).mb_delta_q).is_null() {
        return;
    }
    if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
        crate::platform::ferrisma_assert_fail(
            b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/allintra_vis.c\0" as *const u8 as *const core::ffi::c_char,
            782 as u32,
            (::core::mem::transmute::<[u8; 26], [core::ffi::c_char; 26]>(
                *b"av1_init_mb_ur_var_buffer\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    (*cpi).mb_delta_q = aom_calloc(
        ((*cpi).frame_info.mb_rows * (*cpi).frame_info.mb_cols) as usize,
        ::core::mem::size_of::<i32>() as usize,
    ) as *mut i32;
    if ((*cpi).mb_delta_q).is_null() {
        if cfg!(debug_assertions) {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate cpi->mb_delta_q at %s:%d\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/allintra_vis.c\0" as *const u8
                    as *const core::ffi::c_char,
                782,
            );
        } else {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate cpi->mb_delta_q\0" as *const u8 as *const core::ffi::c_char,
            );
        }
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_set_mb_ur_variance"
)]
pub unsafe extern "C-unwind" fn av1_set_mb_ur_variance(cpi: *mut AV1_COMP) {
    let cm: *const AV1_COMMON = &raw mut (*cpi).common;
    let mi_params: *const CommonModeInfoParams = &(*cm).mi_params;
    let xd: *const MACROBLOCKD = &raw mut (*cpi).td.mb.e_mbd;
    let y_buffer: *mut u8 = (*(*cpi).source).c2rust_unnamed_4.c2rust_unnamed.y_buffer;
    let y_stride: i32 = (*(*cpi).source).c2rust_unnamed_3.c2rust_unnamed.y_stride;
    let block_size: i32 = (*(*cpi).common.seq_params).sb_size as i32;
    let num_mi_w: i32 = mi_size_wide[block_size as usize] as i32;
    let num_mi_h: i32 = mi_size_high[block_size as usize] as i32;
    let num_cols: i32 = ((*mi_params).mi_cols + num_mi_w - 1) / num_mi_w;
    let num_rows: i32 = ((*mi_params).mi_rows + num_mi_h - 1) / num_mi_h;
    let mut mb_delta_q: [*mut i32; 2] = [0 as *mut i32; 2];
    if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
        crate::platform::ferrisma_assert_fail(
            b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/allintra_vis.c\0" as *const u8 as *const core::ffi::c_char,
            956 as u32,
            (::core::mem::transmute::<[u8; 23], [core::ffi::c_char; 23]>(
                *b"av1_set_mb_ur_variance\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    mb_delta_q[0] = aom_calloc(
        (num_rows * num_cols) as usize,
        ::core::mem::size_of::<i32>() as usize,
    ) as *mut i32;
    if (mb_delta_q[0]).is_null() {
        if cfg!(debug_assertions) {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate mb_delta_q[0] at %s:%d\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/allintra_vis.c\0" as *const u8
                    as *const core::ffi::c_char,
                956,
            );
        } else {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate mb_delta_q[0]\0" as *const u8 as *const core::ffi::c_char,
            );
        }
    }
    if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
        crate::platform::ferrisma_assert_fail(
            b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/allintra_vis.c\0" as *const u8 as *const core::ffi::c_char,
            958 as u32,
            (::core::mem::transmute::<[u8; 23], [core::ffi::c_char; 23]>(
                *b"av1_set_mb_ur_variance\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    mb_delta_q[1] = aom_calloc(
        (num_rows * num_cols) as usize,
        ::core::mem::size_of::<i32>() as usize,
    ) as *mut i32;
    if (mb_delta_q[1]).is_null() {
        if cfg!(debug_assertions) {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate mb_delta_q[1] at %s:%d\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/allintra_vis.c\0" as *const u8
                    as *const core::ffi::c_char,
                958,
            );
        } else {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate mb_delta_q[1]\0" as *const u8 as *const core::ffi::c_char,
            );
        }
    }
    let model_change: [f64; 2] = [3.0f64, 3.0f64];
    let a: [f64; 2] = [-24.50f64 * 4.0f64, -17.20f64 * 4.0f64];
    let b: [f64; 2] = [0.004898f64, 0.003093f64];
    let c: [f64; 2] = [
        (29.932f64 + model_change[0]) * 4.0f64,
        (42.100f64 + model_change[1]) * 4.0f64,
    ];
    let mut delta_q_avg: [i32; 2] = [0, 0];
    let mut row: i32 = 0;
    while row < num_rows {
        let mut col: i32 = 0;
        while col < num_cols {
            let mut var: f64 = 0.0f64;
            let mut num_of_var: f64 = 0.0f64;
            let index: i32 = row * num_cols + col;
            let mut mi_row: i32 = row * num_mi_h;
            while mi_row < (*mi_params).mi_rows && mi_row < (row + 1) * num_mi_h {
                let mut mi_col: i32 = col * num_mi_w;
                while mi_col < (*mi_params).mi_cols && mi_col < (col + 1) * num_mi_w {
                    let mut buf: buf_2d = buf_2d {
                        buf: 0 as *mut u8,
                        buf0: 0 as *mut u8,
                        width: 0,
                        height: 0,
                        stride: 0,
                    };
                    let row_offset_y: i32 = mi_row << 2;
                    let col_offset_y: i32 = mi_col << 2;
                    buf.buf = y_buffer
                        .offset((row_offset_y * y_stride) as isize)
                        .offset(col_offset_y as isize);
                    buf.stride = y_stride;
                    let mut block_variance: u32 = 0;
                    block_variance = av1_get_perpixel_variance_facade(
                        cpi,
                        xd,
                        &raw mut buf,
                        BLOCK_8X8,
                        AOM_PLANE_Y,
                    );
                    block_variance = if block_variance > 1 as u32 {
                        block_variance
                    } else {
                        1 as u32
                    };
                    var += log(block_variance as f64);
                    num_of_var += 1.0f64;
                    mi_col += 2;
                }
                mi_row += 2;
            }
            var = exp(var / num_of_var);
            *(mb_delta_q[0]).offset(index as isize) = if a[0] * exp(-b[0] * var) + c[0] < 0 as f64 {
                (a[0] * exp(-b[0] * var) + c[0] - 0.5f64) as i32
            } else {
                (a[0] * exp(-b[0] * var) + c[0] + 0.5f64) as i32
            };
            *(mb_delta_q[1]).offset(index as isize) = if a[1] * exp(-b[1] * var) + c[1] < 0 as f64 {
                (a[1] * exp(-b[1] * var) + c[1] - 0.5f64) as i32
            } else {
                (a[1] * exp(-b[1] * var) + c[1] + 0.5f64) as i32
            };
            delta_q_avg[0] += *(mb_delta_q[0]).offset(index as isize);
            delta_q_avg[1] += *(mb_delta_q[1]).offset(index as isize);
            col += 1;
        }
        row += 1;
    }
    delta_q_avg[0] = if (delta_q_avg[0] as f64 / (num_rows * num_cols) as f64) < 0 as f64 {
        (delta_q_avg[0] as f64 / (num_rows * num_cols) as f64 - 0.5f64) as i32
    } else {
        (delta_q_avg[0] as f64 / (num_rows * num_cols) as f64 + 0.5f64) as i32
    };
    delta_q_avg[1] = if (delta_q_avg[1] as f64 / (num_rows * num_cols) as f64) < 0 as f64 {
        (delta_q_avg[1] as f64 / (num_rows * num_cols) as f64 - 0.5f64) as i32
    } else {
        (delta_q_avg[1] as f64 / (num_rows * num_cols) as f64 + 0.5f64) as i32
    };
    let mut model_idx: i32 = 0;
    let mut scaling_factor: f64 = 0.;
    let cq_level: i32 = (*cpi).oxcf.rc_cfg.cq_level;
    if cq_level < delta_q_avg[0] {
        model_idx = 0;
        scaling_factor = cq_level as f64 / delta_q_avg[0] as f64;
    } else if cq_level < delta_q_avg[1] {
        model_idx = 2;
        scaling_factor =
            (cq_level - delta_q_avg[0]) as f64 / (delta_q_avg[1] - delta_q_avg[0]) as f64;
    } else {
        model_idx = 1;
        scaling_factor = (MAXQ - cq_level) as f64 / (MAXQ - delta_q_avg[1]) as f64;
    }
    let new_delta_q_avg: f64 =
        delta_q_avg[0] as f64 + scaling_factor * (delta_q_avg[1] - delta_q_avg[0]) as f64;
    let mut row_0: i32 = 0;
    while row_0 < num_rows {
        let mut col_0: i32 = 0;
        while col_0 < num_cols {
            let index_0: i32 = row_0 * num_cols + col_0;
            if model_idx == 2 {
                let delta_q: f64 = *(mb_delta_q[0]).offset(index_0 as isize) as f64
                    + scaling_factor
                        * (*(mb_delta_q[1]).offset(index_0 as isize)
                            - *(mb_delta_q[0]).offset(index_0 as isize))
                            as f64;
                *((*cpi).mb_delta_q).offset(index_0 as isize) =
                    if (*cpi).oxcf.q_cfg.deltaq_strength as f64 / 100.0f64
                        * (delta_q - new_delta_q_avg)
                        < 0 as f64
                    {
                        ((*cpi).oxcf.q_cfg.deltaq_strength as f64 / 100.0f64
                            * (delta_q - new_delta_q_avg)
                            - 0.5f64) as i32
                    } else {
                        ((*cpi).oxcf.q_cfg.deltaq_strength as f64 / 100.0f64
                            * (delta_q - new_delta_q_avg)
                            + 0.5f64) as i32
                    };
            } else {
                *((*cpi).mb_delta_q).offset(index_0 as isize) =
                    if ((*cpi).oxcf.q_cfg.deltaq_strength as f64 / 100.0f64
                        * scaling_factor
                        * (*(mb_delta_q[model_idx as usize]).offset(index_0 as isize)
                            - delta_q_avg[model_idx as usize]) as f64)
                        < 0 as f64
                    {
                        ((*cpi).oxcf.q_cfg.deltaq_strength as f64 / 100.0f64
                            * scaling_factor
                            * (*(mb_delta_q[model_idx as usize]).offset(index_0 as isize)
                                - delta_q_avg[model_idx as usize])
                                as f64
                            - 0.5f64) as i32
                    } else {
                        ((*cpi).oxcf.q_cfg.deltaq_strength as f64 / 100.0f64
                            * scaling_factor
                            * (*(mb_delta_q[model_idx as usize]).offset(index_0 as isize)
                                - delta_q_avg[model_idx as usize])
                                as f64
                            + 0.5f64) as i32
                    };
            }
            col_0 += 1;
        }
        row_0 += 1;
    }
    aom_free(mb_delta_q[0] as *mut core::ffi::c_void);
    aom_free(mb_delta_q[1] as *mut core::ffi::c_void);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_get_sbq_user_rating_based"
)]
pub unsafe extern "C-unwind" fn av1_get_sbq_user_rating_based(
    cpi: *const AV1_COMP,
    mi_row: i32,
    mi_col: i32,
) -> i32 {
    let bsize: BLOCK_SIZE = (*(*cpi).common.seq_params).sb_size;
    let mi_params: *const CommonModeInfoParams = &(*cpi).common.mi_params;
    let cm: *const AV1_COMMON = &(*cpi).common;
    let base_qindex: i32 = (*cm).quant_params.base_qindex;
    if base_qindex == MINQ || base_qindex == MAXQ {
        return base_qindex;
    }
    let num_mi_w: i32 = mi_size_wide[bsize as usize] as i32;
    let num_mi_h: i32 = mi_size_high[bsize as usize] as i32;
    let num_cols: i32 = ((*mi_params).mi_cols + num_mi_w - 1) / num_mi_w;
    let index: i32 = mi_row / num_mi_h * num_cols + mi_col / num_mi_w;
    let delta_q: i32 = *((*cpi).mb_delta_q).offset(index as isize);
    let mut qindex: i32 = base_qindex + delta_q;
    qindex = if qindex < 255 { qindex } else { 255 };
    qindex = if qindex > 0 + 1 { qindex } else { 0 + 1 };
    return qindex;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_get_sbq_variance_boost"
)]
pub unsafe extern "C-unwind" fn av1_get_sbq_variance_boost(
    cpi: *const AV1_COMP,
    x: *const MACROBLOCK,
) -> i32 {
    let cm: *const AV1_COMMON = &(*cpi).common;
    let base_qindex: i32 = (*cm).quant_params.base_qindex;
    let bit_depth: aom_bit_depth_t = (*(*cm).seq_params).bit_depth;
    if cfg!(debug_assertions) as i32 != 0
        && !((*(*cm).seq_params).sb_size as i32 == BLOCK_64X64 as i32)
    {
        crate::platform::ferrisma_assert_fail(
            b"cm->seq_params->sb_size == BLOCK_64X64\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/allintra_vis.c\0" as *const u8 as *const core::ffi::c_char,
            1081 as u32,
            (::core::mem::transmute::<[u8; 27], [core::ffi::c_char; 27]>(
                *b"av1_get_sbq_variance_boost\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let mut variance: u32 = av1_get_variance_boost_block_variance(cpi, x);
    let mut strength: f64 = (*cpi).oxcf.q_cfg.deltaq_strength as f64 / 100.0f64 * 3.0f64;
    strength = fclamp(strength, 0.0f64, 6.0f64);
    if variance == 0 as u32 {
        variance = 1 as u32;
    }
    let mut qstep_ratio: f64 = 0.15f64 * strength * (-log2(variance as f64) + 10.0f64) + 1.0f64;
    qstep_ratio = fclamp(qstep_ratio, 1.0f64, VAR_BOOST_MAX_BOOST);
    let base_q: f64 = av1_convert_qindex_to_q(base_qindex, bit_depth);
    let target_q: f64 = base_q / qstep_ratio;
    let target_qindex: i32 = av1_convert_q_to_qindex(target_q, bit_depth);
    let mut boost: i32 =
        round((base_qindex as f64 + 544.0f64) * (base_qindex - target_qindex) as f64 / 1279.0f64)
            as i32;
    boost = if 80 < boost { 80 } else { boost };
    let sb_qindex: i32 = if base_qindex - boost > 0 + 1 {
        base_qindex - boost
    } else {
        0 + 1
    };
    return sb_qindex;
}
