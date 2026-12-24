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

// Ported from upstream/aom/av1/encoder/tx_search.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::aom_dsp::aom_convolve::{aom_convolve_copy_c, aom_highbd_convolve_copy_c};
use crate::aom_dsp::aom_dsp_rtcd::{
    aom_get_blk_sse_sum, aom_highbd_sse, aom_sse, aom_sum_squares_2d_i16, aom_sum_sse_2d_i16,
};
use crate::aom_dsp::avg::aom_satd_c;
use crate::aom_dsp::variance::{aom_highbd_sse_odd_size, aom_sse_odd_size};
#[cfg(target_arch = "x86_64")]
use crate::av1::common::av1_rtcd::av1_nn_fast_softmax_16;
use crate::av1::common::av1_rtcd::{
    av1_block_error, av1_get_horver_correlation_full, av1_highbd_block_error, av1_nn_predict,
};
use crate::av1::common::cfl::cfl_store_tx;
use crate::av1::common::common_data::av1_ss_size_lookup;
use crate::av1::common::idct::{av1_get_tx_scale, av1_inverse_transform_block};
use crate::av1::common::quant_common::{av1_ac_quant_QTX, av1_dc_quant_QTX, av1_use_qmatrix};
use crate::av1::common::reconintra::av1_predict_intra_block_facade;
use crate::av1::common::scan::av1_scan_orders;
use crate::av1::encoder::encodemb::{
    av1_foreach_transformed_block_in_plane, av1_optimize_b, av1_quant, av1_setup_qmatrix,
    av1_setup_quant, av1_setup_xform, av1_subtract_plane, av1_subtract_txb, av1_xform,
    av1_xform_dc_only, av1_xform_quant,
};
use crate::av1::encoder::hash::av1_get_crc32c_value_c;
use crate::av1::encoder::hybrid_fwd_txfm::av1_fwd_txfm;
#[cfg(target_arch = "aarch64")]
use crate::av1::encoder::ml::av1_nn_fast_softmax_16_c;
use crate::av1::encoder::rd::{
    av1_get_entropy_contexts, av1_model_rd_curvfit, av1_model_rd_from_var_lapndz,
};
use crate::av1::encoder::txb_rdopt::{av1_cost_coeffs_txb, av1_cost_coeffs_txb_laplacian};
use crate::av1::encoder::types::*;
use crate::platform::libm::{llabs, log1pf, log2, sqrtf};
use crate::types::*;
use libc::{abs, memcpy, memset};

#[derive(Copy, Clone)]
#[repr(C)]
pub struct rdcost_block_args {
    pub cpi: *const AV1_COMP,
    pub x: *mut MACROBLOCK,
    pub t_above: [ENTROPY_CONTEXT; 32],
    pub t_left: [ENTROPY_CONTEXT; 32],
    pub rd_stats: RD_STATS,
    pub current_rd: i64,
    pub best_rd: i64,
    pub exit_early: i32,
    pub incomplete_exit: i32,
    pub ftxs_mode: FAST_TX_SEARCH_MODE,
    pub skip_trellis: i32,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct TxCandidateInfo {
    pub rd: i64,
    pub txb_entropy_ctx: i32,
    pub tx_type: TX_TYPE,
}
static c2rust_aom_float_table_0: [f32; 14] = [
    0.00549f32, 0.01306f32, 0.02039f32, 0.02747f32, 0.03406f32, 0.04065f32, 0.04724f32, 0.05383f32,
    0.06067f32, 0.06799f32, 0.07605f32, 0.08533f32, 0.09778f32, 0.11780f32,
];
static c2rust_aom_float_table_1: [f32; 14] = [
    0.00037f32, 0.00183f32, 0.00525f32, 0.01038f32, 0.01697f32, 0.02502f32, 0.03381f32, 0.04333f32,
    0.05286f32, 0.06287f32, 0.07434f32, 0.08850f32, 0.10803f32, 0.14124f32,
];
static c2rust_aom_float_table_2: [f32; 10] = [
    0.01404f32, 0.02000f32, 0.04211f32, 0.05164f32, 0.05798f32, 0.06335f32, 0.06897f32, 0.07629f32,
    0.08875f32, 0.11169f32,
];
static c2rust_aom_float_table_3: [f32; 14] = [
    0.00183f32, 0.00745f32, 0.01428f32, 0.02185f32, 0.02966f32, 0.03723f32, 0.04456f32, 0.05188f32,
    0.05920f32, 0.06702f32, 0.07605f32, 0.08704f32, 0.10168f32, 0.12585f32,
];
static c2rust_aom_float_table_4: [f32; 14] = [
    0.00085f32, 0.00476f32, 0.01135f32, 0.01892f32, 0.02698f32, 0.03528f32, 0.04358f32, 0.05164f32,
    0.05994f32, 0.06848f32, 0.07849f32, 0.09021f32, 0.10583f32, 0.13123f32,
];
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
static max_txsize_rect_lookup: [TX_SIZE; 22] = [
    TX_4X4 as i32 as TX_SIZE,
    TX_4X8 as i32 as TX_SIZE,
    TX_8X4 as i32 as TX_SIZE,
    TX_8X8 as i32 as TX_SIZE,
    TX_8X16 as i32 as TX_SIZE,
    TX_16X8 as i32 as TX_SIZE,
    TX_16X16 as i32 as TX_SIZE,
    TX_16X32 as i32 as TX_SIZE,
    TX_32X16 as i32 as TX_SIZE,
    TX_32X32 as i32 as TX_SIZE,
    TX_32X64 as i32 as TX_SIZE,
    TX_64X32 as i32 as TX_SIZE,
    TX_64X64 as i32 as TX_SIZE,
    TX_64X64 as i32 as TX_SIZE,
    TX_64X64 as i32 as TX_SIZE,
    TX_64X64 as i32 as TX_SIZE,
    TX_4X16 as i32 as TX_SIZE,
    TX_16X4 as i32 as TX_SIZE,
    TX_8X32 as i32 as TX_SIZE,
    TX_32X8 as i32 as TX_SIZE,
    TX_16X64 as i32 as TX_SIZE,
    TX_64X16 as i32 as TX_SIZE,
];
static sub_tx_size_map: [TX_SIZE; 19] = [
    TX_4X4 as i32 as TX_SIZE,
    TX_4X4 as i32 as TX_SIZE,
    TX_8X8 as i32 as TX_SIZE,
    TX_16X16 as i32 as TX_SIZE,
    TX_32X32 as i32 as TX_SIZE,
    TX_4X4 as i32 as TX_SIZE,
    TX_4X4 as i32 as TX_SIZE,
    TX_8X8 as i32 as TX_SIZE,
    TX_8X8 as i32 as TX_SIZE,
    TX_16X16 as i32 as TX_SIZE,
    TX_16X16 as i32 as TX_SIZE,
    TX_32X32 as i32 as TX_SIZE,
    TX_32X32 as i32 as TX_SIZE,
    TX_4X8 as i32 as TX_SIZE,
    TX_8X4 as i32 as TX_SIZE,
    TX_8X16 as i32 as TX_SIZE,
    TX_16X8 as i32 as TX_SIZE,
    TX_16X32 as i32 as TX_SIZE,
    TX_32X16 as i32 as TX_SIZE,
];
static tx_size_wide: [i32; 19] = [
    4, 8, 16, 32, 64, 4, 8, 8, 16, 16, 32, 32, 64, 4, 16, 8, 32, 16, 64,
];
static tx_size_high: [i32; 19] = [
    4, 8, 16, 32, 64, 8, 4, 16, 8, 32, 16, 64, 32, 16, 4, 32, 8, 64, 16,
];
static tx_size_wide_unit: [i32; 19] = [1, 2, 4, 8, 16, 1, 2, 2, 4, 4, 8, 8, 16, 1, 4, 2, 8, 4, 16];
static tx_size_high_unit: [i32; 19] = [1, 2, 4, 8, 16, 2, 1, 4, 2, 8, 4, 16, 8, 4, 1, 8, 2, 16, 4];
static tx_size_wide_log2: [i32; 19] = [2, 3, 4, 5, 6, 2, 3, 3, 4, 4, 5, 5, 6, 2, 4, 3, 5, 4, 6];
static tx_size_high_log2: [i32; 19] = [2, 3, 4, 5, 6, 3, 2, 4, 3, 5, 4, 6, 5, 4, 2, 5, 3, 6, 4];
static tx_size_2d: [i32; 20] = [
    16, 64, 256, 1024, 4096, 32, 32, 128, 128, 512, 512, 2048, 2048, 64, 64, 256, 256, 1024, 1024,
    0,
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
static txsize_sqr_map: [TX_SIZE; 19] = [
    TX_4X4 as i32 as TX_SIZE,
    TX_8X8 as i32 as TX_SIZE,
    TX_16X16 as i32 as TX_SIZE,
    TX_32X32 as i32 as TX_SIZE,
    TX_64X64 as i32 as TX_SIZE,
    TX_4X4 as i32 as TX_SIZE,
    TX_4X4 as i32 as TX_SIZE,
    TX_8X8 as i32 as TX_SIZE,
    TX_8X8 as i32 as TX_SIZE,
    TX_16X16 as i32 as TX_SIZE,
    TX_16X16 as i32 as TX_SIZE,
    TX_32X32 as i32 as TX_SIZE,
    TX_32X32 as i32 as TX_SIZE,
    TX_4X4 as i32 as TX_SIZE,
    TX_4X4 as i32 as TX_SIZE,
    TX_8X8 as i32 as TX_SIZE,
    TX_8X8 as i32 as TX_SIZE,
    TX_16X16 as i32 as TX_SIZE,
    TX_16X16 as i32 as TX_SIZE,
];
static txsize_sqr_up_map: [TX_SIZE; 19] = [
    TX_4X4 as i32 as TX_SIZE,
    TX_8X8 as i32 as TX_SIZE,
    TX_16X16 as i32 as TX_SIZE,
    TX_32X32 as i32 as TX_SIZE,
    TX_64X64 as i32 as TX_SIZE,
    TX_8X8 as i32 as TX_SIZE,
    TX_8X8 as i32 as TX_SIZE,
    TX_16X16 as i32 as TX_SIZE,
    TX_16X16 as i32 as TX_SIZE,
    TX_32X32 as i32 as TX_SIZE,
    TX_32X32 as i32 as TX_SIZE,
    TX_64X64 as i32 as TX_SIZE,
    TX_64X64 as i32 as TX_SIZE,
    TX_16X16 as i32 as TX_SIZE,
    TX_16X16 as i32 as TX_SIZE,
    TX_32X32 as i32 as TX_SIZE,
    TX_32X32 as i32 as TX_SIZE,
    TX_64X64 as i32 as TX_SIZE,
    TX_64X64 as i32 as TX_SIZE,
];
static tx_mode_to_biggest_tx_size: [TX_SIZE; 3] = [
    TX_4X4 as i32 as TX_SIZE,
    TX_64X64 as i32 as TX_SIZE,
    TX_64X64 as i32 as TX_SIZE,
];
#[inline]
extern "C-unwind" fn combine_entropy_contexts(a: ENTROPY_CONTEXT, b: ENTROPY_CONTEXT) -> i32 {
    return (a as i32 != 0) as i32 + (b as i32 != 0) as i32;
}
#[inline]
unsafe extern "C-unwind" fn get_entropy_context(
    tx_size: TX_SIZE,
    a: *const ENTROPY_CONTEXT,
    l: *const ENTROPY_CONTEXT,
) -> i32 {
    let mut above_ec: ENTROPY_CONTEXT = 0 as ENTROPY_CONTEXT;
    let mut left_ec: ENTROPY_CONTEXT = 0 as ENTROPY_CONTEXT;
    match tx_size as i32 {
        0 => {
            above_ec = (*a.offset(0) as i32 != 0) as i32 as ENTROPY_CONTEXT;
            left_ec = (*l.offset(0) as i32 != 0) as i32 as ENTROPY_CONTEXT;
        }
        5 => {
            above_ec = (*a.offset(0) as i32 != 0) as i32 as ENTROPY_CONTEXT;
            left_ec = (*(l as *const u16) != 0) as i32 as ENTROPY_CONTEXT;
        }
        6 => {
            above_ec = (*(a as *const u16) != 0) as i32 as ENTROPY_CONTEXT;
            left_ec = (*l.offset(0) as i32 != 0) as i32 as ENTROPY_CONTEXT;
        }
        7 => {
            above_ec = (*(a as *const u16) != 0) as i32 as ENTROPY_CONTEXT;
            left_ec = (*(l as *const u32) != 0) as i32 as ENTROPY_CONTEXT;
        }
        8 => {
            above_ec = (*(a as *const u32) != 0) as i32 as ENTROPY_CONTEXT;
            left_ec = (*(l as *const u16) != 0) as i32 as ENTROPY_CONTEXT;
        }
        9 => {
            above_ec = (*(a as *const u32) != 0) as i32 as ENTROPY_CONTEXT;
            left_ec = (*(l as *const u64) != 0) as i32 as ENTROPY_CONTEXT;
        }
        10 => {
            above_ec = (*(a as *const u64) != 0) as i32 as ENTROPY_CONTEXT;
            left_ec = (*(l as *const u32) != 0) as i32 as ENTROPY_CONTEXT;
        }
        1 => {
            above_ec = (*(a as *const u16) != 0) as i32 as ENTROPY_CONTEXT;
            left_ec = (*(l as *const u16) != 0) as i32 as ENTROPY_CONTEXT;
        }
        2 => {
            above_ec = (*(a as *const u32) != 0) as i32 as ENTROPY_CONTEXT;
            left_ec = (*(l as *const u32) != 0) as i32 as ENTROPY_CONTEXT;
        }
        3 => {
            above_ec = (*(a as *const u64) != 0) as i32 as ENTROPY_CONTEXT;
            left_ec = (*(l as *const u64) != 0) as i32 as ENTROPY_CONTEXT;
        }
        4 => {
            above_ec =
                (*(a as *const u64) | *(a.offset(8) as *const u64) != 0) as i32 as ENTROPY_CONTEXT;
            left_ec =
                (*(l as *const u64) | *(l.offset(8) as *const u64) != 0) as i32 as ENTROPY_CONTEXT;
        }
        11 => {
            above_ec = (*(a as *const u64) != 0) as i32 as ENTROPY_CONTEXT;
            left_ec =
                (*(l as *const u64) | *(l.offset(8) as *const u64) != 0) as i32 as ENTROPY_CONTEXT;
        }
        12 => {
            above_ec =
                (*(a as *const u64) | *(a.offset(8) as *const u64) != 0) as i32 as ENTROPY_CONTEXT;
            left_ec = (*(l as *const u64) != 0) as i32 as ENTROPY_CONTEXT;
        }
        13 => {
            above_ec = (*a.offset(0) as i32 != 0) as i32 as ENTROPY_CONTEXT;
            left_ec = (*(l as *const u32) != 0) as i32 as ENTROPY_CONTEXT;
        }
        14 => {
            above_ec = (*(a as *const u32) != 0) as i32 as ENTROPY_CONTEXT;
            left_ec = (*l.offset(0) as i32 != 0) as i32 as ENTROPY_CONTEXT;
        }
        15 => {
            above_ec = (*(a as *const u16) != 0) as i32 as ENTROPY_CONTEXT;
            left_ec = (*(l as *const u64) != 0) as i32 as ENTROPY_CONTEXT;
        }
        16 => {
            above_ec = (*(a as *const u64) != 0) as i32 as ENTROPY_CONTEXT;
            left_ec = (*(l as *const u16) != 0) as i32 as ENTROPY_CONTEXT;
        }
        17 => {
            above_ec = (*(a as *const u32) != 0) as i32 as ENTROPY_CONTEXT;
            left_ec =
                (*(l as *const u64) | *(l.offset(8) as *const u64) != 0) as i32 as ENTROPY_CONTEXT;
        }
        18 => {
            above_ec =
                (*(a as *const u64) | *(a.offset(8) as *const u64) != 0) as i32 as ENTROPY_CONTEXT;
            left_ec = (*(l as *const u32) != 0) as i32 as ENTROPY_CONTEXT;
        }
        _ => {
            if cfg!(debug_assertions) as i32 != 0 && !(0 != 0) {
                crate::platform::ferrisma_assert_fail(
                    b"0 && \"Invalid transform size.\"\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/common/entropy.h\0" as *const u8 as *const core::ffi::c_char,
                    168 as u32,
                    (::core::mem::transmute::<[u8; 20], [core::ffi::c_char; 20]>(
                        *b"get_entropy_context\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
        }
    }
    return combine_entropy_contexts(above_ec, left_ec);
}
#[inline]
extern "C-unwind" fn get_txsize_entropy_ctx(txsize: TX_SIZE) -> TX_SIZE {
    return (txsize_sqr_map[txsize as usize] as i32 + txsize_sqr_up_map[txsize as usize] as i32 + 1
        >> 1) as TX_SIZE;
}
static fimode_to_intradir: [PREDICTION_MODE; 5] = [
    DC_PRED as i32 as PREDICTION_MODE,
    V_PRED as i32 as PREDICTION_MODE,
    H_PRED as i32 as PREDICTION_MODE,
    D157_PRED as i32 as PREDICTION_MODE,
    DC_PRED as i32 as PREDICTION_MODE,
];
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
unsafe extern "C-unwind" fn is_cur_buf_hbd(xd: *const MACROBLOCKD) -> i32 {
    return if (*(*xd).cur_buf).flags & YV12_FLAG_HIGHBITDEPTH != 0 {
        1
    } else {
        0
    };
}
unsafe extern "C-unwind" fn intra_mode_to_tx_type(
    mbmi: *const MB_MODE_INFO,
    plane_type: PLANE_TYPE,
) -> TX_TYPE {
    static _intra_mode_to_tx_type: [TX_TYPE; 13] = [
        DCT_DCT as i32 as TX_TYPE,
        ADST_DCT as i32 as TX_TYPE,
        DCT_ADST as i32 as TX_TYPE,
        DCT_DCT as i32 as TX_TYPE,
        ADST_ADST as i32 as TX_TYPE,
        ADST_DCT as i32 as TX_TYPE,
        DCT_ADST as i32 as TX_TYPE,
        DCT_ADST as i32 as TX_TYPE,
        ADST_DCT as i32 as TX_TYPE,
        ADST_ADST as i32 as TX_TYPE,
        ADST_DCT as i32 as TX_TYPE,
        DCT_ADST as i32 as TX_TYPE,
        ADST_ADST as i32 as TX_TYPE,
    ];
    let mode: PREDICTION_MODE = (if plane_type as i32 == PLANE_TYPE_Y as i32 {
        (*mbmi).mode as i32
    } else {
        get_uv_mode((*mbmi).uv_mode) as i32
    }) as PREDICTION_MODE;
    if cfg!(debug_assertions) as i32 != 0 && !((mode as i32) < INTRA_MODES as i32) {
        crate::platform::ferrisma_assert_fail(
            b"mode < INTRA_MODES\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
            1026 as u32,
            (::core::mem::transmute::<[u8; 22], [core::ffi::c_char; 22]>(
                *b"intra_mode_to_tx_type\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    return _intra_mode_to_tx_type[mode as usize];
}
#[inline]
extern "C-unwind" fn is_rect_tx(tx_size: TX_SIZE) -> i32 {
    return (tx_size as i32 >= TX_SIZES as i32) as i32;
}
#[inline]
extern "C-unwind" fn block_signals_txsize(bsize: BLOCK_SIZE) -> i32 {
    return (bsize as i32 > BLOCK_4X4 as i32) as i32;
}
static av1_ext_tx_used: [[i32; 16]; 6] = [
    [1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    [1, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0],
    [1, 1, 1, 1, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0],
    [1, 1, 1, 1, 0, 0, 0, 0, 0, 1, 1, 1, 0, 0, 0, 0],
    [1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0],
    [1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1],
];
static av1_derived_intra_tx_used_flag: [u16; 13] = [
    0x209, 0x403, 0x805, 0x20f, 0x9, 0x9, 0x9, 0x805, 0x403, 0x205, 0x403, 0x805, 0x209,
];
static av1_reduced_intra_tx_used_flag: [u16; 13] = [
    0x80f, 0x40f, 0x80f, 0x20f, 0x80f, 0x40f, 0x80f, 0x80f, 0x40f, 0x80f, 0x40f, 0x80f, 0xc0e,
];
static av1_ext_tx_used_flag: [u16; 6] = [0x1, 0x201, 0x20f, 0xe0f, 0xfff, 0xffff];
static av1_ext_tx_set_lookup: [[TxSetType; 2]; 2] = [
    [
        EXT_TX_SET_DTT4_IDTX_1DDCT as i32 as TxSetType,
        EXT_TX_SET_DTT4_IDTX as i32 as TxSetType,
    ],
    [
        EXT_TX_SET_ALL16 as i32 as TxSetType,
        EXT_TX_SET_DTT9_IDTX_1DDCT as i32 as TxSetType,
    ],
];
#[inline]
extern "C-unwind" fn av1_get_ext_tx_set_type(
    tx_size: TX_SIZE,
    is_inter: i32,
    use_reduced_set: i32,
) -> TxSetType {
    let tx_size_sqr_up: TX_SIZE = txsize_sqr_up_map[tx_size as usize];
    if tx_size_sqr_up as i32 > TX_32X32 as i32 {
        return EXT_TX_SET_DCTONLY as i32 as TxSetType;
    }
    if tx_size_sqr_up as i32 == TX_32X32 as i32 {
        return (if is_inter != 0 {
            EXT_TX_SET_DCT_IDTX as i32
        } else {
            EXT_TX_SET_DCTONLY as i32
        }) as TxSetType;
    }
    if use_reduced_set != 0 {
        return (if is_inter != 0 {
            EXT_TX_SET_DCT_IDTX as i32
        } else {
            EXT_TX_SET_DTT4_IDTX as i32
        }) as TxSetType;
    }
    let tx_size_sqr: TX_SIZE = txsize_sqr_map[tx_size as usize];
    return av1_ext_tx_set_lookup[is_inter as usize]
        [(tx_size_sqr as i32 == TX_16X16 as i32) as i32 as usize];
}
#[inline]
extern "C-unwind" fn tx_size_from_tx_mode(bsize: BLOCK_SIZE, tx_mode: TX_MODE) -> TX_SIZE {
    let largest_tx_size: TX_SIZE = tx_mode_to_biggest_tx_size[tx_mode as usize];
    let max_rect_tx_size: TX_SIZE = max_txsize_rect_lookup[bsize as usize];
    if bsize as i32 == BLOCK_4X4 as i32 {
        return (if (max_txsize_lookup[bsize as usize] as i32) < largest_tx_size as i32 {
            max_txsize_lookup[bsize as usize] as i32
        } else {
            largest_tx_size as i32
        }) as TX_SIZE;
    }
    if txsize_sqr_map[max_rect_tx_size as usize] as i32 <= largest_tx_size as i32 {
        return max_rect_tx_size;
    } else {
        return largest_tx_size;
    };
}
#[inline]
unsafe extern "C-unwind" fn get_default_tx_type(
    plane_type: PLANE_TYPE,
    xd: *const MACROBLOCKD,
    tx_size: TX_SIZE,
    use_screen_content_tools: i32,
) -> TX_TYPE {
    let mbmi: *const MB_MODE_INFO = *((*xd).mi).offset(0);
    if is_inter_block(mbmi) != 0
        || plane_type as i32 != PLANE_TYPE_Y as i32
        || (*xd).lossless[(*mbmi).segment_id() as usize] != 0
        || tx_size as i32 >= TX_32X32 as i32
        || use_screen_content_tools != 0
    {
        return DCT_DCT as i32 as TX_TYPE;
    }
    return intra_mode_to_tx_type(mbmi, plane_type);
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
unsafe extern "C-unwind" fn av1_get_txb_size_index(
    bsize: BLOCK_SIZE,
    blk_row: i32,
    blk_col: i32,
) -> i32 {
    static tw_w_log2_table: [u8; 22] = [
        0 as u8, 0 as u8, 0 as u8, 0 as u8, 1 as u8, 1 as u8, 1 as u8, 2 as u8, 2 as u8, 2 as u8,
        3 as u8, 3 as u8, 3 as u8, 3 as u8, 3 as u8, 3 as u8, 0 as u8, 1 as u8, 1 as u8, 2 as u8,
        2 as u8, 3 as u8,
    ];
    static tw_h_log2_table: [u8; 22] = [
        0 as u8, 0 as u8, 0 as u8, 0 as u8, 1 as u8, 1 as u8, 1 as u8, 2 as u8, 2 as u8, 2 as u8,
        3 as u8, 3 as u8, 3 as u8, 3 as u8, 3 as u8, 3 as u8, 1 as u8, 0 as u8, 2 as u8, 1 as u8,
        3 as u8, 2 as u8,
    ];
    static stride_log2_table: [u8; 22] = [
        0 as u8, 0 as u8, 1 as u8, 1 as u8, 0 as u8, 1 as u8, 1 as u8, 0 as u8, 1 as u8, 1 as u8,
        0 as u8, 1 as u8, 1 as u8, 1 as u8, 2 as u8, 2 as u8, 0 as u8, 1 as u8, 0 as u8, 1 as u8,
        0 as u8, 1 as u8,
    ];
    let index: i32 = ((blk_row >> tw_h_log2_table[bsize as usize] as i32)
        << stride_log2_table[bsize as usize] as i32)
        + (blk_col >> tw_w_log2_table[bsize as usize] as i32);
    if cfg!(debug_assertions) as i32 != 0 && !(index < 16) {
        crate::platform::ferrisma_assert_fail(
            b"index < INTER_TX_SIZE_BUF_LEN\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
            1225 as u32,
            (::core::mem::transmute::<[u8; 23], [core::ffi::c_char; 23]>(
                *b"av1_get_txb_size_index\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    return index;
}
#[inline]
unsafe extern "C-unwind" fn update_txk_array(
    xd: *mut MACROBLOCKD,
    blk_row: i32,
    blk_col: i32,
    tx_size: TX_SIZE,
    tx_type: TX_TYPE,
) {
    let stride: i32 = (*xd).tx_type_map_stride;
    *((*xd).tx_type_map).offset((blk_row * stride + blk_col) as isize) = tx_type as u8;
    let txw: i32 = tx_size_wide_unit[tx_size as usize];
    let txh: i32 = tx_size_high_unit[tx_size as usize];
    if txw == tx_size_wide_unit[TX_64X64 as i32 as usize]
        || txh == tx_size_high_unit[TX_64X64 as i32 as usize]
    {
        let tx_unit: i32 = tx_size_wide_unit[TX_16X16 as i32 as usize];
        let mut idy: i32 = 0;
        while idy < txh {
            let mut idx: i32 = 0;
            while idx < txw {
                *((*xd).tx_type_map).offset(((blk_row + idy) * stride + blk_col + idx) as isize) =
                    tx_type as u8;
                idx += tx_unit;
            }
            idy += tx_unit;
        }
    }
}
#[inline]
unsafe extern "C-unwind" fn av1_get_tx_type(
    xd: *const MACROBLOCKD,
    plane_type: PLANE_TYPE,
    mut blk_row: i32,
    mut blk_col: i32,
    tx_size: TX_SIZE,
    reduced_tx_set: i32,
) -> TX_TYPE {
    let mbmi: *const MB_MODE_INFO = *((*xd).mi).offset(0);
    if (*xd).lossless[(*mbmi).segment_id() as usize] != 0
        || txsize_sqr_up_map[tx_size as usize] as i32 > TX_32X32 as i32
    {
        return DCT_DCT as i32 as TX_TYPE;
    }
    let mut tx_type: TX_TYPE = 0;
    if plane_type as i32 == PLANE_TYPE_Y as i32 {
        tx_type = *((*xd).tx_type_map)
            .offset((blk_row * (*xd).tx_type_map_stride + blk_col) as isize)
            as TX_TYPE;
    } else {
        if is_inter_block(mbmi) != 0 {
            let pd: *const macroblockd_plane =
                &*((*xd).plane).as_ptr().offset(plane_type as isize) as *const macroblockd_plane;
            blk_row <<= (*pd).subsampling_y;
            blk_col <<= (*pd).subsampling_x;
            tx_type = *((*xd).tx_type_map)
                .offset((blk_row * (*xd).tx_type_map_stride + blk_col) as isize)
                as TX_TYPE;
        } else {
            tx_type = intra_mode_to_tx_type(mbmi, PLANE_TYPE_UV as i32 as PLANE_TYPE);
        }
        let tx_set_type: TxSetType =
            av1_get_ext_tx_set_type(tx_size, is_inter_block(mbmi), reduced_tx_set) as TxSetType;
        if av1_ext_tx_used[tx_set_type as usize][tx_type as usize] == 0 {
            tx_type = DCT_DCT as i32 as TX_TYPE;
        }
    }
    if cfg!(debug_assertions) as i32 != 0 && !((tx_type as i32) < TX_TYPES as i32) {
        crate::platform::ferrisma_assert_fail(
            b"tx_type < TX_TYPES\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
            1311 as u32,
            (::core::mem::transmute::<[u8; 16], [core::ffi::c_char; 16]>(*b"av1_get_tx_type\0"))
                .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0
        && av1_ext_tx_used
            [av1_get_ext_tx_set_type(tx_size, is_inter_block(mbmi), reduced_tx_set) as usize]
            [tx_type as usize]
            == 0
    {
        crate::platform::ferrisma_assert_fail(
            b"av1_ext_tx_used[av1_get_ext_tx_set_type(tx_size, is_inter_block(mbmi), reduced_tx_set)][tx_type]\0"
                as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/blockd.h\0" as *const u8
                as *const core::ffi::c_char,
            1313 as u32,
            (::core::mem::transmute::<
                [u8; 16],
                [core::ffi::c_char; 16],
            >(*b"av1_get_tx_type\0"))
                .as_ptr(),
        );
    } else {
    };
    return tx_type;
}
#[inline]
unsafe extern "C-unwind" fn bsize_to_tx_size_cat(bsize: BLOCK_SIZE) -> i32 {
    if cfg!(debug_assertions) as i32 != 0 && !((bsize as i32) < BLOCK_SIZES_ALL as i32) {
        crate::platform::ferrisma_assert_fail(
            b"bsize < BLOCK_SIZES_ALL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
            1350 as u32,
            (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                *b"bsize_to_tx_size_cat\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    static bsize_to_tx_size_depth_table: [u8; 22] = [
        0 as u8, 1 as u8, 1 as u8, 1 as u8, 2 as u8, 2 as u8, 2 as u8, 3 as u8, 3 as u8, 3 as u8,
        4 as u8, 4 as u8, 4 as u8, 4 as u8, 4 as u8, 4 as u8, 2 as u8, 2 as u8, 3 as u8, 3 as u8,
        4 as u8, 4 as u8,
    ];
    let depth: i32 = bsize_to_tx_size_depth_table[bsize as usize] as i32;
    if cfg!(debug_assertions) as i32 != 0 && !(depth <= TX_SIZES as i32 - (TX_4X4 as i32 + 1)) {
        crate::platform::ferrisma_assert_fail(
            b"depth <= MAX_TX_CATS\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
            1355 as u32,
            (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                *b"bsize_to_tx_size_cat\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    return depth - 1;
}
#[inline]
extern "C-unwind" fn av1_get_adjusted_tx_size(tx_size: TX_SIZE) -> TX_SIZE {
    match tx_size as i32 {
        4 | 12 | 11 => return TX_32X32 as i32 as TX_SIZE,
        18 => return TX_32X16 as i32 as TX_SIZE,
        17 => return TX_16X32 as i32 as TX_SIZE,
        _ => return tx_size,
    };
}
#[inline]
unsafe extern "C-unwind" fn av1_get_max_uv_txsize(
    bsize: BLOCK_SIZE,
    subsampling_x: i32,
    subsampling_y: i32,
) -> TX_SIZE {
    let plane_bsize: BLOCK_SIZE =
        get_plane_block_size(bsize, subsampling_x, subsampling_y) as BLOCK_SIZE;
    if cfg!(debug_assertions) as i32 != 0 && !((plane_bsize as i32) < BLOCK_SIZES_ALL as i32) {
        crate::platform::ferrisma_assert_fail(
            b"plane_bsize < BLOCK_SIZES_ALL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
            1381 as u32,
            (::core::mem::transmute::<[u8; 22], [core::ffi::c_char; 22]>(
                *b"av1_get_max_uv_txsize\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let uv_tx: TX_SIZE = max_txsize_rect_lookup[plane_bsize as usize];
    return av1_get_adjusted_tx_size(uv_tx);
}
#[inline]
unsafe extern "C-unwind" fn av1_get_tx_size(plane: i32, xd: *const MACROBLOCKD) -> TX_SIZE {
    let mbmi: *const MB_MODE_INFO = *((*xd).mi).offset(0);
    if (*xd).lossless[(*mbmi).segment_id() as usize] != 0 {
        return TX_4X4 as i32 as TX_SIZE;
    }
    if plane == 0 {
        return (*mbmi).tx_size;
    }
    let pd: *const MACROBLOCKD_PLANE =
        &*((*xd).plane).as_ptr().offset(plane as isize) as *const MACROBLOCKD_PLANE;
    return av1_get_max_uv_txsize((*mbmi).bsize, (*pd).subsampling_x, (*pd).subsampling_y);
}
#[inline]
unsafe extern "C-unwind" fn get_vartx_max_txsize(
    xd: *const MACROBLOCKD,
    bsize: BLOCK_SIZE,
    plane: i32,
) -> i32 {
    if (*xd).lossless[(**((*xd).mi).offset(0)).segment_id() as usize] != 0 {
        return TX_4X4 as i32;
    }
    let max_txsize: TX_SIZE = max_txsize_rect_lookup[bsize as usize];
    if plane == 0 {
        return max_txsize as i32;
    }
    return av1_get_adjusted_tx_size(max_txsize) as i32;
}
#[inline]
extern "C-unwind" fn get_plane_type(plane: i32) -> PLANE_TYPE {
    return (if plane == 0 {
        PLANE_TYPE_Y as i32
    } else {
        PLANE_TYPE_UV as i32
    }) as PLANE_TYPE;
}
#[inline]
extern "C-unwind" fn av1_get_max_eob(tx_size: TX_SIZE) -> i32 {
    if tx_size as i32 == TX_64X64 as i32
        || tx_size as i32 == TX_64X32 as i32
        || tx_size as i32 == TX_32X64 as i32
    {
        return 1024;
    }
    if tx_size as i32 == TX_16X64 as i32 || tx_size as i32 == TX_64X16 as i32 {
        return 512;
    }
    return tx_size_2d[tx_size as usize];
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
unsafe extern "C-unwind" fn max_block_wide(
    xd: *const MACROBLOCKD,
    bsize: BLOCK_SIZE,
    plane: i32,
) -> i32 {
    if cfg!(debug_assertions) as i32 != 0 && !((bsize as i32) < BLOCK_SIZES_ALL as i32) {
        crate::platform::ferrisma_assert_fail(
            b"bsize < BLOCK_SIZES_ALL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/av1_common_int.h\0" as *const u8 as *const core::ffi::c_char,
            1569 as u32,
            (::core::mem::transmute::<[u8; 15], [core::ffi::c_char; 15]>(*b"max_block_wide\0"))
                .as_ptr(),
        );
    } else {
    };
    let mut max_blocks_wide: i32 = block_size_wide[bsize as usize] as i32;
    if (*xd).mb_to_right_edge < 0 {
        let pd: *const macroblockd_plane =
            &*((*xd).plane).as_ptr().offset(plane as isize) as *const macroblockd_plane;
        max_blocks_wide += (*xd).mb_to_right_edge >> 3 + (*pd).subsampling_x;
    }
    return max_blocks_wide >> MI_SIZE_LOG2;
}
#[inline]
unsafe extern "C-unwind" fn max_block_high(
    xd: *const MACROBLOCKD,
    bsize: BLOCK_SIZE,
    plane: i32,
) -> i32 {
    let mut max_blocks_high: i32 = block_size_high[bsize as usize] as i32;
    if (*xd).mb_to_bottom_edge < 0 {
        let pd: *const macroblockd_plane =
            &*((*xd).plane).as_ptr().offset(plane as isize) as *const macroblockd_plane;
        max_blocks_high += (*xd).mb_to_bottom_edge >> 3 + (*pd).subsampling_y;
    }
    return max_blocks_high >> MI_SIZE_LOG2;
}
#[inline]
unsafe extern "C-unwind" fn txfm_partition_update(
    above_ctx: *mut TXFM_CONTEXT,
    left_ctx: *mut TXFM_CONTEXT,
    tx_size: TX_SIZE,
    txb_size: TX_SIZE,
) {
    let bsize: BLOCK_SIZE = txsize_to_bsize[txb_size as usize];
    let bh: i32 = mi_size_high[bsize as usize] as i32;
    let bw: i32 = mi_size_wide[bsize as usize] as i32;
    let txw: u8 = tx_size_wide[tx_size as usize] as u8;
    let txh: u8 = tx_size_high[tx_size as usize] as u8;
    let mut i: i32 = 0;
    i = 0;
    while i < bh {
        *left_ctx.offset(i as isize) = txh as TXFM_CONTEXT;
        i += 1;
    }
    i = 0;
    while i < bw {
        *above_ctx.offset(i as isize) = txw as TXFM_CONTEXT;
        i += 1;
    }
}
#[inline]
extern "C-unwind" fn get_sqr_tx_size(tx_dim: i32) -> TX_SIZE {
    match tx_dim {
        128 | 64 => return TX_64X64 as i32 as TX_SIZE,
        32 => return TX_32X32 as i32 as TX_SIZE,
        16 => return TX_16X16 as i32 as TX_SIZE,
        8 => return TX_8X8 as i32 as TX_SIZE,
        _ => return TX_4X4 as i32 as TX_SIZE,
    };
}
#[inline]
unsafe extern "C-unwind" fn txfm_partition_context(
    above_ctx: *const TXFM_CONTEXT,
    left_ctx: *const TXFM_CONTEXT,
    bsize: BLOCK_SIZE,
    tx_size: TX_SIZE,
) -> i32 {
    let txw: u8 = tx_size_wide[tx_size as usize] as u8;
    let txh: u8 = tx_size_high[tx_size as usize] as u8;
    let above: i32 = ((*above_ctx as i32) < txw as i32) as i32;
    let left: i32 = ((*left_ctx as i32) < txh as i32) as i32;
    let mut category: i32 = (TX_SIZES as i32 - TX_8X8 as i32) * 6 - 3;
    if tx_size as i32 <= TX_4X4 as i32 {
        return 0;
    }
    let max_tx_size: TX_SIZE = get_sqr_tx_size(
        if block_size_wide[bsize as usize] as i32 > block_size_high[bsize as usize] as i32 {
            block_size_wide[bsize as usize] as i32
        } else {
            block_size_high[bsize as usize] as i32
        },
    );
    if max_tx_size as i32 >= TX_8X8 as i32 {
        category = (txsize_sqr_up_map[tx_size as usize] as i32 != max_tx_size as i32
            && max_tx_size as i32 > TX_8X8 as i32) as i32
            + (TX_SIZES as i32 - 1 - max_tx_size as i32) * 2;
    }
    if cfg!(debug_assertions) as i32 != 0
        && !(category != (TX_SIZES as i32 - TX_8X8 as i32) * 6 - 3)
    {
        crate::platform::ferrisma_assert_fail(
            b"category != TXFM_PARTITION_CONTEXTS\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/av1_common_int.h\0" as *const u8 as *const core::ffi::c_char,
            1769 as u32,
            (::core::mem::transmute::<[u8; 23], [core::ffi::c_char; 23]>(
                *b"txfm_partition_context\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    return category * 3 + above + left;
}
static c2rust_aom_float_table_5: [f32; 14] = [
    0.00037f32, 0.00232f32, 0.00671f32, 0.01257f32, 0.01965f32, 0.02722f32, 0.03552f32, 0.04382f32,
    0.05237f32, 0.06189f32, 0.07336f32, 0.08728f32, 0.10730f32, 0.14221f32,
];
#[inline]
extern "C-unwind" fn is_rect_tx_allowed_bsize(bsize: BLOCK_SIZE) -> i32 {
    static LUT: [core::ffi::c_char; 22] = [
        0 as core::ffi::c_char,
        1 as core::ffi::c_char,
        1 as core::ffi::c_char,
        0 as core::ffi::c_char,
        1 as core::ffi::c_char,
        1 as core::ffi::c_char,
        0 as core::ffi::c_char,
        1 as core::ffi::c_char,
        1 as core::ffi::c_char,
        0 as core::ffi::c_char,
        1 as core::ffi::c_char,
        1 as core::ffi::c_char,
        0 as core::ffi::c_char,
        0 as core::ffi::c_char,
        0 as core::ffi::c_char,
        0 as core::ffi::c_char,
        1 as core::ffi::c_char,
        1 as core::ffi::c_char,
        1 as core::ffi::c_char,
        1 as core::ffi::c_char,
        1 as core::ffi::c_char,
        1 as core::ffi::c_char,
    ];
    return LUT[bsize as usize] as i32;
}
#[inline]
unsafe extern "C-unwind" fn tx_size_to_depth(tx_size: TX_SIZE, bsize: BLOCK_SIZE) -> i32 {
    let mut ctx_size: TX_SIZE = max_txsize_rect_lookup[bsize as usize];
    let mut depth: i32 = 0;
    while tx_size as i32 != ctx_size as i32 {
        depth += 1;
        ctx_size = sub_tx_size_map[ctx_size as usize];
        if cfg!(debug_assertions) as i32 != 0 && !(depth <= 2) {
            crate::platform::ferrisma_assert_fail(
                b"depth <= MAX_TX_DEPTH\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/block.h\0" as *const u8 as *const core::ffi::c_char,
                1527 as u32,
                (::core::mem::transmute::<[u8; 17], [core::ffi::c_char; 17]>(
                    *b"tx_size_to_depth\0",
                ))
                .as_ptr(),
            );
        } else {
        };
    }
    return depth;
}
static c2rust_aom_float_table_6: [f32; 14] = [
    0.00061f32, 0.00330f32, 0.00818f32, 0.01453f32, 0.02185f32, 0.02966f32, 0.03772f32, 0.04578f32,
    0.05383f32, 0.06262f32, 0.07288f32, 0.08582f32, 0.10339f32, 0.13464f32,
];
#[inline]
unsafe extern "C-unwind" fn get_default_scan(
    tx_size: TX_SIZE,
    tx_type: TX_TYPE,
) -> *const SCAN_ORDER {
    return &*(*(&raw const av1_scan_orders)
        .cast::<[SCAN_ORDER; 16]>()
        .offset(tx_size as isize))
    .as_ptr()
    .offset(tx_type as isize) as *const SCAN_ORDER;
}
#[inline]
unsafe extern "C-unwind" fn get_scan(tx_size: TX_SIZE, tx_type: TX_TYPE) -> *const SCAN_ORDER {
    return get_default_scan(tx_size, tx_type);
}
#[inline]
unsafe extern "C-unwind" fn av1_init_rd_stats(rd_stats: *mut RD_STATS) {
    (*rd_stats).rate = 0;
    (*rd_stats).dist = 0 as i64;
    (*rd_stats).rdcost = 0 as i64;
    (*rd_stats).sse = 0 as i64;
    (*rd_stats).skip_txfm = 1 as u8;
    (*rd_stats).zero_rate = 0;
}
#[inline]
unsafe extern "C-unwind" fn av1_invalid_rd_stats(rd_stats: *mut RD_STATS) {
    (*rd_stats).rate = i32::MAX;
    (*rd_stats).dist = i64::MAX as i64;
    (*rd_stats).rdcost = i64::MAX as i64;
    (*rd_stats).sse = i64::MAX as i64;
    (*rd_stats).skip_txfm = 0 as u8;
    (*rd_stats).zero_rate = 0;
}
#[inline]
unsafe extern "C-unwind" fn av1_merge_rd_stats(
    rd_stats_dst: *mut RD_STATS,
    rd_stats_src: *const RD_STATS,
) {
    if (*rd_stats_dst).rate == i32::MAX || (*rd_stats_src).rate == i32::MAX {
        av1_invalid_rd_stats(rd_stats_dst);
        return;
    }
    (*rd_stats_dst).rate =
        (if ((*rd_stats_dst).rate as i64 + (*rd_stats_src).rate as i64) < 2147483647 as i64 {
            (*rd_stats_dst).rate as i64 + (*rd_stats_src).rate as i64
        } else {
            2147483647 as i64
        }) as i32;
    if (*rd_stats_dst).zero_rate == 0 {
        (*rd_stats_dst).zero_rate = (*rd_stats_src).zero_rate;
    }
    (*rd_stats_dst).dist += (*rd_stats_src).dist;
    if (*rd_stats_dst).sse < i64::MAX as i64 && (*rd_stats_src).sse < i64::MAX as i64 {
        (*rd_stats_dst).sse += (*rd_stats_src).sse;
    }
    (*rd_stats_dst).skip_txfm =
        ((*rd_stats_dst).skip_txfm as i32 & (*rd_stats_src).skip_txfm as i32) as u8;
}
#[inline]
unsafe extern "C-unwind" fn av1_merge_rd_stats_weighted(
    rd_stats_dst: *mut RD_STATS,
    rd_stats_src: *const RD_STATS,
) {
    if (*rd_stats_dst).rate == i32::MAX || (*rd_stats_src).rate == i32::MAX {
        av1_invalid_rd_stats(rd_stats_dst);
        return;
    }
    (*rd_stats_dst).rate =
        (if ((*rd_stats_dst).rate as i64 + (*rd_stats_src).rate as i64) < 2147483647 as i64 {
            (*rd_stats_dst).rate as i64 + (*rd_stats_src).rate as i64
        } else {
            2147483647 as i64
        }) as i32;
    if (*rd_stats_dst).zero_rate == 0 {
        (*rd_stats_dst).zero_rate = (*rd_stats_src).zero_rate;
    }
    (*rd_stats_dst).dist += (*rd_stats_src).dist * 15 as i64 / 16 as i64;
    if (*rd_stats_dst).sse < i64::MAX as i64 && (*rd_stats_src).sse < i64::MAX as i64 {
        (*rd_stats_dst).sse += (*rd_stats_src).sse * 15 as i64 / 16 as i64;
    }
    (*rd_stats_dst).skip_txfm =
        ((*rd_stats_dst).skip_txfm as i32 & (*rd_stats_src).skip_txfm as i32) as u8;
}
static kTxbCtxSigns: [i8; 3] = [0, -1, 1];
static kTxbCtxDcSignContexts: [i8; 65] = [
    1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1,
    0, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2,
    2,
];
static kTxbCtxSkipContexts: [[u8; 5]; 5] = [
    [1, 2, 2, 2, 3],
    [2, 4, 4, 4, 5],
    [2, 4, 4, 4, 5],
    [2, 4, 4, 4, 5],
    [3, 5, 5, 5, 6],
];
unsafe extern "C-unwind" fn get_txb_ctx_general(
    plane_bsize: BLOCK_SIZE,
    tx_size: TX_SIZE,
    plane: i32,
    a: *const ENTROPY_CONTEXT,
    l: *const ENTROPY_CONTEXT,
    txb_ctx: *mut TXB_CTX,
) {
    let txb_w_unit: i32 = tx_size_wide_unit[tx_size as usize];
    let txb_h_unit: i32 = tx_size_high_unit[tx_size as usize];
    let mut dc_sign: i32 = 0;
    let mut k: i32 = 0;
    loop {
        let sign: u32 = (*a.offset(k as isize) as u8 as i32 >> COEFF_CONTEXT_BITS) as u32;
        if cfg!(debug_assertions) as i32 != 0 && !(sign <= 2 as u32) {
            crate::platform::ferrisma_assert_fail(
                b"sign <= 2\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/common/txb_common.h\0" as *const u8 as *const core::ffi::c_char,
                320 as u32,
                (::core::mem::transmute::<[u8; 20], [core::ffi::c_char; 20]>(
                    *b"get_txb_ctx_general\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        dc_sign += kTxbCtxSigns[sign as usize] as i32;
        k += 1;
        if !(k < txb_w_unit) {
            break;
        }
    }
    k = 0;
    loop {
        let sign_0: u32 = (*l.offset(k as isize) as u8 as i32 >> COEFF_CONTEXT_BITS) as u32;
        if cfg!(debug_assertions) as i32 != 0 && !(sign_0 <= 2 as u32) {
            crate::platform::ferrisma_assert_fail(
                b"sign <= 2\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/common/txb_common.h\0" as *const u8 as *const core::ffi::c_char,
                327 as u32,
                (::core::mem::transmute::<[u8; 20], [core::ffi::c_char; 20]>(
                    *b"get_txb_ctx_general\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        dc_sign += kTxbCtxSigns[sign_0 as usize] as i32;
        k += 1;
        if !(k < txb_h_unit) {
            break;
        }
    }
    (*txb_ctx).dc_sign_ctx =
        kTxbCtxDcSignContexts[(dc_sign + 2 * MAX_TX_SIZE_UNIT) as usize] as i32;
    if plane == 0 {
        if plane_bsize as i32 == txsize_to_bsize[tx_size as usize] as i32 {
            (*txb_ctx).txb_skip_ctx = 0;
        } else {
            let mut top: i32 = 0;
            let mut left: i32 = 0;
            k = 0;
            loop {
                top |= *a.offset(k as isize) as i32;
                k += 1;
                if !(k < txb_w_unit) {
                    break;
                }
            }
            top &= COEFF_CONTEXT_MASK;
            top = if top < 4 { top } else { 4 };
            k = 0;
            loop {
                left |= *l.offset(k as isize) as i32;
                k += 1;
                if !(k < txb_h_unit) {
                    break;
                }
            }
            left &= COEFF_CONTEXT_MASK;
            left = if left < 4 { left } else { 4 };
            (*txb_ctx).txb_skip_ctx = kTxbCtxSkipContexts[top as usize][left as usize] as i32;
        }
    } else {
        let ctx_base: i32 = get_entropy_context(tx_size, a, l) as i32;
        let ctx_offset: i32 = if num_pels_log2_lookup[plane_bsize as usize] as i32
            > num_pels_log2_lookup[txsize_to_bsize[tx_size as usize] as usize] as i32
        {
            10
        } else {
            7
        };
        (*txb_ctx).txb_skip_ctx = ctx_base + ctx_offset;
    };
}
unsafe extern "C-unwind" fn get_txb_ctx_4x4(
    plane_bsize: BLOCK_SIZE,
    plane: i32,
    a: *const ENTROPY_CONTEXT,
    l: *const ENTROPY_CONTEXT,
    txb_ctx: *mut TXB_CTX,
) {
    let tx_size: TX_SIZE = TX_4X4 as i32 as TX_SIZE;
    let txb_w_unit: i32 = tx_size_wide_unit[tx_size as usize];
    let txb_h_unit: i32 = tx_size_high_unit[tx_size as usize];
    let mut dc_sign: i32 = 0;
    let mut k: i32 = 0;
    loop {
        let sign: u32 = (*a.offset(k as isize) as u8 as i32 >> COEFF_CONTEXT_BITS) as u32;
        if cfg!(debug_assertions) as i32 != 0 && !(sign <= 2 as u32) {
            crate::platform::ferrisma_assert_fail(
                b"sign <= 2\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/common/txb_common.h\0" as *const u8 as *const core::ffi::c_char,
                431 as u32,
                (::core::mem::transmute::<[u8; 16], [core::ffi::c_char; 16]>(
                    *b"get_txb_ctx_4x4\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        dc_sign += kTxbCtxSigns[sign as usize] as i32;
        k += 1;
        if !(k < txb_w_unit) {
            break;
        }
    }
    k = 0;
    loop {
        let sign_0: u32 = (*l.offset(k as isize) as u8 as i32 >> COEFF_CONTEXT_BITS) as u32;
        if cfg!(debug_assertions) as i32 != 0 && !(sign_0 <= 2 as u32) {
            crate::platform::ferrisma_assert_fail(
                b"sign <= 2\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/common/txb_common.h\0" as *const u8 as *const core::ffi::c_char,
                431 as u32,
                (::core::mem::transmute::<[u8; 16], [core::ffi::c_char; 16]>(
                    *b"get_txb_ctx_4x4\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        dc_sign += kTxbCtxSigns[sign_0 as usize] as i32;
        k += 1;
        if !(k < txb_h_unit) {
            break;
        }
    }
    (*txb_ctx).dc_sign_ctx =
        kTxbCtxDcSignContexts[(dc_sign + 2 * MAX_TX_SIZE_UNIT) as usize] as i32;
    if plane == 0 {
        if plane_bsize as i32 == txsize_to_bsize[tx_size as usize] as i32 {
            (*txb_ctx).txb_skip_ctx = 0;
        } else {
            let mut top: i32 = 0;
            let mut left: i32 = 0;
            k = 0;
            loop {
                top |= *a.offset(k as isize) as i32;
                k += 1;
                if !(k < txb_w_unit) {
                    break;
                }
            }
            top &= COEFF_CONTEXT_MASK;
            top = if top < 4 { top } else { 4 };
            k = 0;
            loop {
                left |= *l.offset(k as isize) as i32;
                k += 1;
                if !(k < txb_h_unit) {
                    break;
                }
            }
            left &= COEFF_CONTEXT_MASK;
            left = if left < 4 { left } else { 4 };
            (*txb_ctx).txb_skip_ctx = kTxbCtxSkipContexts[top as usize][left as usize] as i32;
        }
    } else {
        let ctx_base: i32 = get_entropy_context(tx_size, a, l) as i32;
        let ctx_offset: i32 = if num_pels_log2_lookup[plane_bsize as usize] as i32
            > num_pels_log2_lookup[txsize_to_bsize[tx_size as usize] as usize] as i32
        {
            10
        } else {
            7
        };
        (*txb_ctx).txb_skip_ctx = ctx_base + ctx_offset;
    };
}
unsafe extern "C-unwind" fn get_txb_ctx_8x8(
    plane_bsize: BLOCK_SIZE,
    plane: i32,
    a: *const ENTROPY_CONTEXT,
    l: *const ENTROPY_CONTEXT,
    txb_ctx: *mut TXB_CTX,
) {
    let tx_size: TX_SIZE = TX_8X8 as i32 as TX_SIZE;
    let txb_w_unit: i32 = tx_size_wide_unit[tx_size as usize];
    let txb_h_unit: i32 = tx_size_high_unit[tx_size as usize];
    let mut dc_sign: i32 = 0;
    let mut k: i32 = 0;
    loop {
        let sign: u32 = (*a.offset(k as isize) as u8 as i32 >> COEFF_CONTEXT_BITS) as u32;
        if cfg!(debug_assertions) as i32 != 0 && !(sign <= 2 as u32) {
            crate::platform::ferrisma_assert_fail(
                b"sign <= 2\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/common/txb_common.h\0" as *const u8 as *const core::ffi::c_char,
                432 as u32,
                (::core::mem::transmute::<[u8; 16], [core::ffi::c_char; 16]>(
                    *b"get_txb_ctx_8x8\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        dc_sign += kTxbCtxSigns[sign as usize] as i32;
        k += 1;
        if !(k < txb_w_unit) {
            break;
        }
    }
    k = 0;
    loop {
        let sign_0: u32 = (*l.offset(k as isize) as u8 as i32 >> COEFF_CONTEXT_BITS) as u32;
        if cfg!(debug_assertions) as i32 != 0 && !(sign_0 <= 2 as u32) {
            crate::platform::ferrisma_assert_fail(
                b"sign <= 2\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/common/txb_common.h\0" as *const u8 as *const core::ffi::c_char,
                432 as u32,
                (::core::mem::transmute::<[u8; 16], [core::ffi::c_char; 16]>(
                    *b"get_txb_ctx_8x8\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        dc_sign += kTxbCtxSigns[sign_0 as usize] as i32;
        k += 1;
        if !(k < txb_h_unit) {
            break;
        }
    }
    (*txb_ctx).dc_sign_ctx =
        kTxbCtxDcSignContexts[(dc_sign + 2 * MAX_TX_SIZE_UNIT) as usize] as i32;
    if plane == 0 {
        if plane_bsize as i32 == txsize_to_bsize[tx_size as usize] as i32 {
            (*txb_ctx).txb_skip_ctx = 0;
        } else {
            let mut top: i32 = 0;
            let mut left: i32 = 0;
            k = 0;
            loop {
                top |= *a.offset(k as isize) as i32;
                k += 1;
                if !(k < txb_w_unit) {
                    break;
                }
            }
            top &= COEFF_CONTEXT_MASK;
            top = if top < 4 { top } else { 4 };
            k = 0;
            loop {
                left |= *l.offset(k as isize) as i32;
                k += 1;
                if !(k < txb_h_unit) {
                    break;
                }
            }
            left &= COEFF_CONTEXT_MASK;
            left = if left < 4 { left } else { 4 };
            (*txb_ctx).txb_skip_ctx = kTxbCtxSkipContexts[top as usize][left as usize] as i32;
        }
    } else {
        let ctx_base: i32 = get_entropy_context(tx_size, a, l) as i32;
        let ctx_offset: i32 = if num_pels_log2_lookup[plane_bsize as usize] as i32
            > num_pels_log2_lookup[txsize_to_bsize[tx_size as usize] as usize] as i32
        {
            10
        } else {
            7
        };
        (*txb_ctx).txb_skip_ctx = ctx_base + ctx_offset;
    };
}
unsafe extern "C-unwind" fn get_txb_ctx_16x16(
    plane_bsize: BLOCK_SIZE,
    plane: i32,
    a: *const ENTROPY_CONTEXT,
    l: *const ENTROPY_CONTEXT,
    txb_ctx: *mut TXB_CTX,
) {
    let tx_size: TX_SIZE = TX_16X16 as i32 as TX_SIZE;
    let txb_w_unit: i32 = tx_size_wide_unit[tx_size as usize];
    let txb_h_unit: i32 = tx_size_high_unit[tx_size as usize];
    let mut dc_sign: i32 = 0;
    let mut k: i32 = 0;
    loop {
        let sign: u32 = (*a.offset(k as isize) as u8 as i32 >> COEFF_CONTEXT_BITS) as u32;
        if cfg!(debug_assertions) as i32 != 0 && !(sign <= 2 as u32) {
            crate::platform::ferrisma_assert_fail(
                b"sign <= 2\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/common/txb_common.h\0" as *const u8 as *const core::ffi::c_char,
                433 as u32,
                (::core::mem::transmute::<[u8; 18], [core::ffi::c_char; 18]>(
                    *b"get_txb_ctx_16x16\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        dc_sign += kTxbCtxSigns[sign as usize] as i32;
        k += 1;
        if !(k < txb_w_unit) {
            break;
        }
    }
    k = 0;
    loop {
        let sign_0: u32 = (*l.offset(k as isize) as u8 as i32 >> COEFF_CONTEXT_BITS) as u32;
        if cfg!(debug_assertions) as i32 != 0 && !(sign_0 <= 2 as u32) {
            crate::platform::ferrisma_assert_fail(
                b"sign <= 2\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/common/txb_common.h\0" as *const u8 as *const core::ffi::c_char,
                433 as u32,
                (::core::mem::transmute::<[u8; 18], [core::ffi::c_char; 18]>(
                    *b"get_txb_ctx_16x16\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        dc_sign += kTxbCtxSigns[sign_0 as usize] as i32;
        k += 1;
        if !(k < txb_h_unit) {
            break;
        }
    }
    (*txb_ctx).dc_sign_ctx =
        kTxbCtxDcSignContexts[(dc_sign + 2 * MAX_TX_SIZE_UNIT) as usize] as i32;
    if plane == 0 {
        if plane_bsize as i32 == txsize_to_bsize[tx_size as usize] as i32 {
            (*txb_ctx).txb_skip_ctx = 0;
        } else {
            let mut top: i32 = 0;
            let mut left: i32 = 0;
            k = 0;
            loop {
                top |= *a.offset(k as isize) as i32;
                k += 1;
                if !(k < txb_w_unit) {
                    break;
                }
            }
            top &= COEFF_CONTEXT_MASK;
            top = if top < 4 { top } else { 4 };
            k = 0;
            loop {
                left |= *l.offset(k as isize) as i32;
                k += 1;
                if !(k < txb_h_unit) {
                    break;
                }
            }
            left &= COEFF_CONTEXT_MASK;
            left = if left < 4 { left } else { 4 };
            (*txb_ctx).txb_skip_ctx = kTxbCtxSkipContexts[top as usize][left as usize] as i32;
        }
    } else {
        let ctx_base: i32 = get_entropy_context(tx_size, a, l) as i32;
        let ctx_offset: i32 = if num_pels_log2_lookup[plane_bsize as usize] as i32
            > num_pels_log2_lookup[txsize_to_bsize[tx_size as usize] as usize] as i32
        {
            10
        } else {
            7
        };
        (*txb_ctx).txb_skip_ctx = ctx_base + ctx_offset;
    };
}
unsafe extern "C-unwind" fn get_txb_ctx_32x32(
    plane_bsize: BLOCK_SIZE,
    plane: i32,
    a: *const ENTROPY_CONTEXT,
    l: *const ENTROPY_CONTEXT,
    txb_ctx: *mut TXB_CTX,
) {
    let tx_size: TX_SIZE = TX_32X32 as i32 as TX_SIZE;
    let txb_w_unit: i32 = tx_size_wide_unit[tx_size as usize];
    let txb_h_unit: i32 = tx_size_high_unit[tx_size as usize];
    let mut dc_sign: i32 = 0;
    let mut k: i32 = 0;
    loop {
        let sign: u32 = (*a.offset(k as isize) as u8 as i32 >> COEFF_CONTEXT_BITS) as u32;
        if cfg!(debug_assertions) as i32 != 0 && !(sign <= 2 as u32) {
            crate::platform::ferrisma_assert_fail(
                b"sign <= 2\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/common/txb_common.h\0" as *const u8 as *const core::ffi::c_char,
                434 as u32,
                (::core::mem::transmute::<[u8; 18], [core::ffi::c_char; 18]>(
                    *b"get_txb_ctx_32x32\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        dc_sign += kTxbCtxSigns[sign as usize] as i32;
        k += 1;
        if !(k < txb_w_unit) {
            break;
        }
    }
    k = 0;
    loop {
        let sign_0: u32 = (*l.offset(k as isize) as u8 as i32 >> COEFF_CONTEXT_BITS) as u32;
        if cfg!(debug_assertions) as i32 != 0 && !(sign_0 <= 2 as u32) {
            crate::platform::ferrisma_assert_fail(
                b"sign <= 2\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/common/txb_common.h\0" as *const u8 as *const core::ffi::c_char,
                434 as u32,
                (::core::mem::transmute::<[u8; 18], [core::ffi::c_char; 18]>(
                    *b"get_txb_ctx_32x32\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        dc_sign += kTxbCtxSigns[sign_0 as usize] as i32;
        k += 1;
        if !(k < txb_h_unit) {
            break;
        }
    }
    (*txb_ctx).dc_sign_ctx =
        kTxbCtxDcSignContexts[(dc_sign + 2 * MAX_TX_SIZE_UNIT) as usize] as i32;
    if plane == 0 {
        if plane_bsize as i32 == txsize_to_bsize[tx_size as usize] as i32 {
            (*txb_ctx).txb_skip_ctx = 0;
        } else {
            let mut top: i32 = 0;
            let mut left: i32 = 0;
            k = 0;
            loop {
                top |= *a.offset(k as isize) as i32;
                k += 1;
                if !(k < txb_w_unit) {
                    break;
                }
            }
            top &= COEFF_CONTEXT_MASK;
            top = if top < 4 { top } else { 4 };
            k = 0;
            loop {
                left |= *l.offset(k as isize) as i32;
                k += 1;
                if !(k < txb_h_unit) {
                    break;
                }
            }
            left &= COEFF_CONTEXT_MASK;
            left = if left < 4 { left } else { 4 };
            (*txb_ctx).txb_skip_ctx = kTxbCtxSkipContexts[top as usize][left as usize] as i32;
        }
    } else {
        let ctx_base: i32 = get_entropy_context(tx_size, a, l) as i32;
        let ctx_offset: i32 = if num_pels_log2_lookup[plane_bsize as usize] as i32
            > num_pels_log2_lookup[txsize_to_bsize[tx_size as usize] as usize] as i32
        {
            10
        } else {
            7
        };
        (*txb_ctx).txb_skip_ctx = ctx_base + ctx_offset;
    };
}
#[inline]
unsafe extern "C-unwind" fn get_txb_ctx(
    plane_bsize: BLOCK_SIZE,
    tx_size: TX_SIZE,
    plane: i32,
    a: *const ENTROPY_CONTEXT,
    l: *const ENTROPY_CONTEXT,
    txb_ctx: *mut TXB_CTX,
) {
    match tx_size as i32 {
        0 => {
            get_txb_ctx_4x4(plane_bsize, plane, a, l, txb_ctx);
        }
        1 => {
            get_txb_ctx_8x8(plane_bsize, plane, a, l, txb_ctx);
        }
        2 => {
            get_txb_ctx_16x16(plane_bsize, plane, a, l, txb_ctx);
        }
        3 => {
            get_txb_ctx_32x32(plane_bsize, plane, a, l, txb_ctx);
        }
        _ => {
            get_txb_ctx_general(plane_bsize, tx_size, plane, a, l, txb_ctx);
        }
    };
}
#[inline]
unsafe extern "C-unwind" fn av1_set_txb_context(
    x: *mut MACROBLOCK,
    plane: i32,
    block: i32,
    tx_size: TX_SIZE,
    a: *mut ENTROPY_CONTEXT,
    l: *mut ENTROPY_CONTEXT,
) {
    let ctx: u8 = *((*x).plane[plane as usize].txb_entropy_ctx).offset(block as isize);
    memset(
        a as *mut core::ffi::c_void,
        ctx as i32,
        (tx_size_wide_unit[tx_size as usize] as usize)
            .wrapping_mul(::core::mem::size_of::<ENTROPY_CONTEXT>() as usize),
    );
    memset(
        l as *mut core::ffi::c_void,
        ctx as i32,
        (tx_size_high_unit[tx_size as usize] as usize)
            .wrapping_mul(::core::mem::size_of::<ENTROPY_CONTEXT>() as usize),
    );
}
#[inline]
extern "C-unwind" fn is_trellis_used(optimize_b: TRELLIS_OPT_TYPE, dry_run: RUN_TYPE) -> i32 {
    if optimize_b as i32 == NO_TRELLIS_OPT as i32 {
        return 0;
    }
    if optimize_b as i32 == FINAL_PASS_TRELLIS_OPT as i32 && dry_run as i32 != OUTPUT_ENABLED as i32
    {
        return 0;
    }
    return 1;
}
static dc_coeff_scale: [u16; 19] = [
    1024, 2048, 4096, 4096, 0, 1448, 1448, 2896, 2896, 2896, 2896, 0, 0, 2048, 2048, 4096, 4096, 0,
    0,
];
#[inline]
unsafe extern "C-unwind" fn get_frame_update_type(
    gf_group: *const GF_GROUP,
    gf_frame_index: i32,
) -> FRAME_UPDATE_TYPE {
    return (*gf_group).update_type[gf_frame_index as usize];
}
#[inline]
unsafe extern "C-unwind" fn av1_get_skip_txfm_context(xd: *const MACROBLOCKD) -> i32 {
    let above_mi: *const MB_MODE_INFO = (*xd).above_mbmi;
    let left_mi: *const MB_MODE_INFO = (*xd).left_mbmi;
    let above_skip_txfm: i32 = if !above_mi.is_null() {
        (*above_mi).skip_txfm as i32
    } else {
        0
    };
    let left_skip_txfm: i32 = if !left_mi.is_null() {
        (*left_mi).skip_txfm as i32
    } else {
        0
    };
    return above_skip_txfm + left_skip_txfm;
}
#[inline]
unsafe extern "C-unwind" fn get_tx_size_context(xd: *const MACROBLOCKD) -> i32 {
    let mbmi: *const MB_MODE_INFO = *((*xd).mi).offset(0);
    let above_mbmi: *const MB_MODE_INFO = (*xd).above_mbmi;
    let left_mbmi: *const MB_MODE_INFO = (*xd).left_mbmi;
    let max_tx_size: TX_SIZE = max_txsize_rect_lookup[(*mbmi).bsize as usize];
    let max_tx_wide: i32 = tx_size_wide[max_tx_size as usize];
    let max_tx_high: i32 = tx_size_high[max_tx_size as usize];
    let has_above: i32 = (*xd).up_available as i32;
    let has_left: i32 = (*xd).left_available as i32;
    let mut above: i32 = (*((*xd).above_txfm_context).offset(0) as i32 >= max_tx_wide) as i32;
    let mut left: i32 = (*((*xd).left_txfm_context).offset(0) as i32 >= max_tx_high) as i32;
    if has_above != 0 {
        if is_inter_block(above_mbmi) != 0 {
            above = (block_size_wide[(*above_mbmi).bsize as usize] as i32 >= max_tx_wide) as i32;
        }
    }
    if has_left != 0 {
        if is_inter_block(left_mbmi) != 0 {
            left = (block_size_high[(*left_mbmi).bsize as usize] as i32 >= max_tx_high) as i32;
        }
    }
    if has_above != 0 && has_left != 0 {
        return above + left;
    } else if has_above != 0 {
        return above;
    } else if has_left != 0 {
        return left;
    } else {
        return 0;
    };
}
#[inline]
unsafe extern "C-unwind" fn get_visible_dimensions(
    x: *const MACROBLOCK,
    plane: i32,
    plane_bsize: BLOCK_SIZE,
    blk_col: i32,
    blk_row: i32,
    cols: i32,
    rows: i32,
    clip_dims: bool,
    visible_cols: *mut i32,
    visible_rows: *mut i32,
) -> i32 {
    if (*x).pix_to_bottom_edge >= 0 && (*x).pix_to_right_edge >= 0 || !clip_dims {
        if !visible_cols.is_null() && !visible_rows.is_null() {
            *visible_rows = rows;
            *visible_cols = cols;
        }
        return 0;
    }
    let xd: *const MACROBLOCKD = &(*x).e_mbd;
    let pd: *const macroblockd_plane =
        &*((*xd).plane).as_ptr().offset(plane as isize) as *const macroblockd_plane;
    let mut valid_cols: i32 = 0;
    let mut valid_rows: i32 = 0;
    if (*x).pix_to_bottom_edge >= 0 {
        valid_rows = rows;
    } else {
        let block_height: i32 = block_size_high[plane_bsize as usize] as i32;
        let block_rows: i32 = -(-(*x).pix_to_bottom_edge + (1 << (*pd).subsampling_y >> 1)
            >> (*pd).subsampling_y)
            + block_height;
        valid_rows = clamp(block_rows - (blk_row << MI_SIZE_LOG2), 0, rows);
    }
    if (*x).pix_to_right_edge >= 0 {
        valid_cols = cols;
    } else {
        let block_width: i32 = block_size_wide[plane_bsize as usize] as i32;
        let block_cols: i32 = -(-(*x).pix_to_right_edge + (1 << (*pd).subsampling_x >> 1)
            >> (*pd).subsampling_x)
            + block_width;
        valid_cols = clamp(block_cols - (blk_col << MI_SIZE_LOG2), 0, cols);
    }
    if !visible_cols.is_null() && !visible_rows.is_null() {
        *visible_cols = valid_cols;
        *visible_rows = valid_rows;
    }
    return (valid_cols < cols || valid_rows < rows) as i32;
}
#[inline]
extern "C-unwind" fn bsize_to_num_blk(bsize: BLOCK_SIZE) -> i32 {
    let num_blk: i32 = 1 << num_pels_log2_lookup[bsize as usize] as i32 - 2 * MI_SIZE_LOG2;
    return num_blk;
}
unsafe extern "C-unwind" fn calculate_sse(
    xd: *mut MACROBLOCKD,
    p: *const macroblock_plane,
    pd: *mut macroblockd_plane,
    bw: i32,
    bh: i32,
) -> i64 {
    let mut sse: i64 = 0 as i64;
    let shift: i32 = (*xd).bd - 8;
    if is_cur_buf_hbd(xd) != 0 {
        sse = aom_highbd_sse.expect("non-null function pointer")(
            (*p).src.buf,
            (*p).src.stride,
            (*pd).dst.buf,
            (*pd).dst.stride,
            bw,
            bh,
        );
    } else {
        sse = aom_sse.expect("non-null function pointer")(
            (*p).src.buf,
            (*p).src.stride,
            (*pd).dst.buf,
            (*pd).dst.stride,
            bw,
            bh,
        );
    }
    sse = sse + (1 << shift * 2 >> 1) as i64 >> shift * 2;
    return sse;
}
unsafe extern "C-unwind" fn pixel_dist_visible_only(
    cpi: *const AV1_COMP,
    x: *const MACROBLOCK,
    src: *const u8,
    src_stride: i32,
    dst: *const u8,
    dst_stride: i32,
    tx_bsize: BLOCK_SIZE,
    txb_rows: i32,
    txb_cols: i32,
    visible_rows: i32,
    visible_cols: i32,
) -> u32 {
    if visible_rows == 0 || visible_cols == 0 {
        return 0 as u32;
    }
    let mut sse: u32 = 0;
    if txb_rows == visible_rows && txb_cols == visible_cols {
        ((*(*cpi).ppi).fn_ptr[tx_bsize as usize].vf).expect("non-null function pointer")(
            src,
            src_stride,
            dst,
            dst_stride,
            &raw mut sse,
        );
        return sse;
    }
    let xd: *const MACROBLOCKD = &(*x).e_mbd;
    if is_cur_buf_hbd(xd) != 0 {
        let mut sse64: u64 = 0;
        if visible_rows % 4 == 0 && visible_cols % 4 == 0 {
            sse64 = aom_highbd_sse.expect("non-null function pointer")(
                src,
                src_stride,
                dst,
                dst_stride,
                visible_cols,
                visible_rows,
            ) as u64;
        } else {
            sse64 = aom_highbd_sse_odd_size(
                src,
                src_stride,
                dst,
                dst_stride,
                visible_cols,
                visible_rows,
            );
        }
        return (sse64.wrapping_add((1 << ((*xd).bd - 8) * 2 >> 1) as u64) >> ((*xd).bd - 8) * 2)
            as u32;
    }
    if visible_rows % 4 == 0 && visible_cols % 4 == 0 {
        sse = aom_sse.expect("non-null function pointer")(
            src,
            src_stride,
            dst,
            dst_stride,
            visible_cols,
            visible_rows,
        ) as u32;
    } else {
        sse = aom_sse_odd_size(src, src_stride, dst, dst_stride, visible_cols, visible_rows) as u32;
    }
    return sse;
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
#[inline]
unsafe extern "C-unwind" fn model_rd_for_sb(
    cpi: *const AV1_COMP,
    bsize: BLOCK_SIZE,
    x: *mut MACROBLOCK,
    xd: *mut MACROBLOCKD,
    plane_from: i32,
    plane_to: i32,
    out_rate_sum: *mut i32,
    out_dist_sum: *mut i64,
    skip_txfm_sb: *mut u8,
    skip_sse_sb: *mut i64,
    plane_rate: *mut i32,
    plane_sse: *mut i64,
    plane_dist: *mut i64,
) {
    let mut plane: i32 = 0;
    let ref_0: i32 = (**((*xd).mi).offset(0)).ref_frame[0] as i32;
    let mut rate_sum: i64 = 0 as i64;
    let mut dist_sum: i64 = 0 as i64;
    let mut total_sse: i64 = 0 as i64;
    if cfg!(debug_assertions) as i32 != 0 && !((bsize as i32) < BLOCK_SIZES_ALL as i32) {
        crate::platform::ferrisma_assert_fail(
            b"bsize < BLOCK_SIZES_ALL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/model_rd.h\0" as *const u8 as *const core::ffi::c_char,
            219 as u32,
            (::core::mem::transmute::<[u8; 16], [core::ffi::c_char; 16]>(*b"model_rd_for_sb\0"))
                .as_ptr(),
        );
    } else {
    };
    plane = plane_from;
    while plane <= plane_to {
        if plane != 0 && !(*xd).is_chroma_ref {
            break;
        }
        let p: *mut macroblock_plane =
            &raw mut *((*x).plane).as_mut_ptr().offset(plane as isize) as *mut macroblock_plane;
        let pd: *mut macroblockd_plane =
            &raw mut *((*xd).plane).as_mut_ptr().offset(plane as isize) as *mut macroblockd_plane;
        let plane_bsize: BLOCK_SIZE =
            get_plane_block_size(bsize, (*pd).subsampling_x, (*pd).subsampling_y) as BLOCK_SIZE;
        if cfg!(debug_assertions) as i32 != 0 && !((plane_bsize as i32) < BLOCK_SIZES_ALL as i32) {
            crate::platform::ferrisma_assert_fail(
                b"plane_bsize < BLOCK_SIZES_ALL\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/model_rd.h\0" as *const u8 as *const core::ffi::c_char,
                227 as u32,
                (::core::mem::transmute::<[u8; 16], [core::ffi::c_char; 16]>(
                    *b"model_rd_for_sb\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        let bw: i32 = block_size_wide[plane_bsize as usize] as i32;
        let bh: i32 = block_size_high[plane_bsize as usize] as i32;
        let mut sse: i64 = 0;
        let mut rate: i32 = 0;
        let mut dist: i64 = 0;
        sse = calculate_sse(xd, p, pd, bw, bh);
        model_rd_from_sse(
            cpi,
            x,
            plane_bsize,
            plane,
            sse,
            bw * bh,
            &raw mut rate,
            &raw mut dist,
        );
        if plane == 0 {
            (*x).pred_sse[ref_0 as usize] = (if sse
                < (2147483647 as u32)
                    .wrapping_mul(2 as u32)
                    .wrapping_add(1 as u32) as i64
            {
                sse
            } else {
                (2147483647 as u32)
                    .wrapping_mul(2 as u32)
                    .wrapping_add(1 as u32) as i64
            }) as u32;
        }
        total_sse += sse;
        rate_sum += rate as i64;
        dist_sum += dist;
        if !plane_rate.is_null() {
            *plane_rate.offset(plane as isize) = rate;
        }
        if !plane_sse.is_null() {
            *plane_sse.offset(plane as isize) = sse;
        }
        if !plane_dist.is_null() {
            *plane_dist.offset(plane as isize) = dist;
        }
        if cfg!(debug_assertions) as i32 != 0 && !(rate_sum >= 0 as i64) {
            crate::platform::ferrisma_assert_fail(
                b"rate_sum >= 0\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/model_rd.h\0" as *const u8 as *const core::ffi::c_char,
                246 as u32,
                (::core::mem::transmute::<[u8; 16], [core::ffi::c_char; 16]>(
                    *b"model_rd_for_sb\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        plane += 1;
    }
    if !skip_txfm_sb.is_null() {
        *skip_txfm_sb = (total_sse == 0 as i64) as i32 as u8;
    }
    if !skip_sse_sb.is_null() {
        *skip_sse_sb = total_sse << 4;
    }
    rate_sum = if rate_sum < 2147483647 as i64 {
        rate_sum
    } else {
        2147483647 as i64
    };
    *out_rate_sum = rate_sum as i32;
    *out_dist_sum = dist_sum;
}
#[inline]
unsafe extern "C-unwind" fn model_rd_for_sb_with_curvfit(
    cpi: *const AV1_COMP,
    bsize: BLOCK_SIZE,
    x: *mut MACROBLOCK,
    xd: *mut MACROBLOCKD,
    plane_from: i32,
    plane_to: i32,
    out_rate_sum: *mut i32,
    out_dist_sum: *mut i64,
    skip_txfm_sb: *mut u8,
    skip_sse_sb: *mut i64,
    plane_rate: *mut i32,
    plane_sse: *mut i64,
    plane_dist: *mut i64,
) {
    let ref_0: i32 = (**((*xd).mi).offset(0)).ref_frame[0] as i32;
    let mut rate_sum: i64 = 0 as i64;
    let mut dist_sum: i64 = 0 as i64;
    let mut total_sse: i64 = 0 as i64;
    let mut plane: i32 = plane_from;
    while plane <= plane_to {
        if plane != 0 && !(*xd).is_chroma_ref {
            break;
        }
        let pd: *mut macroblockd_plane =
            &raw mut *((*xd).plane).as_mut_ptr().offset(plane as isize) as *mut macroblockd_plane;
        let plane_bsize: BLOCK_SIZE =
            get_plane_block_size(bsize, (*pd).subsampling_x, (*pd).subsampling_y) as BLOCK_SIZE;
        let mut dist: i64 = 0;
        let mut sse: i64 = 0;
        let mut rate: i32 = 0;
        let mut bw: i32 = 0;
        let mut bh: i32 = 0;
        let p: *const macroblock_plane =
            &raw mut *((*x).plane).as_mut_ptr().offset(plane as isize) as *mut macroblock_plane;
        let block_width: i32 = block_size_wide[plane_bsize as usize] as i32;
        let block_height: i32 = block_size_high[plane_bsize as usize] as i32;
        get_visible_dimensions(
            x,
            plane,
            plane_bsize,
            0,
            0,
            block_width,
            block_height,
            1 != 0,
            &raw mut bw,
            &raw mut bh,
        );
        sse = pixel_dist_visible_only(
            cpi,
            x,
            (*p).src.buf,
            (*p).src.stride,
            (*pd).dst.buf,
            (*pd).dst.stride,
            plane_bsize,
            block_height,
            block_width,
            bh,
            bw,
        ) as i64;
        model_rd_with_curvfit(
            cpi,
            x,
            plane_bsize,
            plane,
            sse,
            bw * bh,
            &raw mut rate,
            &raw mut dist,
        );
        if plane == 0 {
            (*x).pred_sse[ref_0 as usize] = (if sse
                < (2147483647 as u32)
                    .wrapping_mul(2 as u32)
                    .wrapping_add(1 as u32) as i64
            {
                sse
            } else {
                (2147483647 as u32)
                    .wrapping_mul(2 as u32)
                    .wrapping_add(1 as u32) as i64
            }) as u32;
        }
        total_sse += sse;
        rate_sum += rate as i64;
        dist_sum += dist;
        if !plane_rate.is_null() {
            *plane_rate.offset(plane as isize) = rate;
        }
        if !plane_sse.is_null() {
            *plane_sse.offset(plane as isize) = sse;
        }
        if !plane_dist.is_null() {
            *plane_dist.offset(plane as isize) = dist;
        }
        plane += 1;
    }
    if !skip_txfm_sb.is_null() {
        *skip_txfm_sb = (rate_sum == 0 as i64) as i32 as u8;
    }
    if !skip_sse_sb.is_null() {
        *skip_sse_sb = total_sse << 4;
    }
    *out_rate_sum = rate_sum as i32;
    *out_dist_sum = dist_sum;
}
static model_rd_sb_fn: [model_rd_for_sb_type; 2] =
    [Some(model_rd_for_sb), Some(model_rd_for_sb_with_curvfit)];
static c2rust_aom_float_table_7: [f32; 14] = [
    0.00232f32, 0.00671f32, 0.01257f32, 0.01941f32, 0.02673f32, 0.03430f32, 0.04211f32, 0.04968f32,
    0.05750f32, 0.06580f32, 0.07507f32, 0.08655f32, 0.10242f32, 0.12878f32,
];
#[inline]
unsafe extern "C-unwind" fn av1_sort_fi32_16(k: *mut f32, v: *mut i32) {
    let maxf: f32 = if *k.offset(0) >= *k.offset(1) {
        *k.offset(0)
    } else {
        *k.offset(1)
    };
    let minf: f32 = if *k.offset(0) >= *k.offset(1) {
        *k.offset(1)
    } else {
        *k.offset(0)
    };
    let maxi: i32 = if *k.offset(0) >= *k.offset(1) {
        *v.offset(0)
    } else {
        *v.offset(1)
    };
    let mini: i32 = if *k.offset(0) >= *k.offset(1) {
        *v.offset(1)
    } else {
        *v.offset(0)
    };
    *k.offset(0) = maxf;
    *k.offset(1) = minf;
    *v.offset(0) = maxi as i32;
    *v.offset(1) = mini as i32;
    let maxf_0: f32 = if *k.offset(2) >= *k.offset(3) {
        *k.offset(2)
    } else {
        *k.offset(3)
    };
    let minf_0: f32 = if *k.offset(2) >= *k.offset(3) {
        *k.offset(3)
    } else {
        *k.offset(2)
    };
    let maxi_0: i32 = if *k.offset(2) >= *k.offset(3) {
        *v.offset(2)
    } else {
        *v.offset(3)
    };
    let mini_0: i32 = if *k.offset(2) >= *k.offset(3) {
        *v.offset(3)
    } else {
        *v.offset(2)
    };
    *k.offset(2) = maxf_0;
    *k.offset(3) = minf_0;
    *v.offset(2) = maxi_0 as i32;
    *v.offset(3) = mini_0 as i32;
    let maxf_1: f32 = if *k.offset(4) >= *k.offset(5) {
        *k.offset(4)
    } else {
        *k.offset(5)
    };
    let minf_1: f32 = if *k.offset(4) >= *k.offset(5) {
        *k.offset(5)
    } else {
        *k.offset(4)
    };
    let maxi_1: i32 = if *k.offset(4) >= *k.offset(5) {
        *v.offset(4)
    } else {
        *v.offset(5)
    };
    let mini_1: i32 = if *k.offset(4) >= *k.offset(5) {
        *v.offset(5)
    } else {
        *v.offset(4)
    };
    *k.offset(4) = maxf_1;
    *k.offset(5) = minf_1;
    *v.offset(4) = maxi_1 as i32;
    *v.offset(5) = mini_1 as i32;
    let maxf_2: f32 = if *k.offset(6) >= *k.offset(7) {
        *k.offset(6)
    } else {
        *k.offset(7)
    };
    let minf_2: f32 = if *k.offset(6) >= *k.offset(7) {
        *k.offset(7)
    } else {
        *k.offset(6)
    };
    let maxi_2: i32 = if *k.offset(6) >= *k.offset(7) {
        *v.offset(6)
    } else {
        *v.offset(7)
    };
    let mini_2: i32 = if *k.offset(6) >= *k.offset(7) {
        *v.offset(7)
    } else {
        *v.offset(6)
    };
    *k.offset(6) = maxf_2;
    *k.offset(7) = minf_2;
    *v.offset(6) = maxi_2 as i32;
    *v.offset(7) = mini_2 as i32;
    let maxf_3: f32 = if *k.offset(8) >= *k.offset(9) {
        *k.offset(8)
    } else {
        *k.offset(9)
    };
    let minf_3: f32 = if *k.offset(8) >= *k.offset(9) {
        *k.offset(9)
    } else {
        *k.offset(8)
    };
    let maxi_3: i32 = if *k.offset(8) >= *k.offset(9) {
        *v.offset(8)
    } else {
        *v.offset(9)
    };
    let mini_3: i32 = if *k.offset(8) >= *k.offset(9) {
        *v.offset(9)
    } else {
        *v.offset(8)
    };
    *k.offset(8) = maxf_3;
    *k.offset(9) = minf_3;
    *v.offset(8) = maxi_3 as i32;
    *v.offset(9) = mini_3 as i32;
    let maxf_4: f32 = if *k.offset(10) >= *k.offset(11) {
        *k.offset(10)
    } else {
        *k.offset(11)
    };
    let minf_4: f32 = if *k.offset(10) >= *k.offset(11) {
        *k.offset(11)
    } else {
        *k.offset(10)
    };
    let maxi_4: i32 = if *k.offset(10) >= *k.offset(11) {
        *v.offset(10)
    } else {
        *v.offset(11)
    };
    let mini_4: i32 = if *k.offset(10) >= *k.offset(11) {
        *v.offset(11)
    } else {
        *v.offset(10)
    };
    *k.offset(10) = maxf_4;
    *k.offset(11) = minf_4;
    *v.offset(10) = maxi_4 as i32;
    *v.offset(11) = mini_4 as i32;
    let maxf_5: f32 = if *k.offset(12) >= *k.offset(13) {
        *k.offset(12)
    } else {
        *k.offset(13)
    };
    let minf_5: f32 = if *k.offset(12) >= *k.offset(13) {
        *k.offset(13)
    } else {
        *k.offset(12)
    };
    let maxi_5: i32 = if *k.offset(12) >= *k.offset(13) {
        *v.offset(12)
    } else {
        *v.offset(13)
    };
    let mini_5: i32 = if *k.offset(12) >= *k.offset(13) {
        *v.offset(13)
    } else {
        *v.offset(12)
    };
    *k.offset(12) = maxf_5;
    *k.offset(13) = minf_5;
    *v.offset(12) = maxi_5 as i32;
    *v.offset(13) = mini_5 as i32;
    let maxf_6: f32 = if *k.offset(14) >= *k.offset(15) {
        *k.offset(14)
    } else {
        *k.offset(15)
    };
    let minf_6: f32 = if *k.offset(14) >= *k.offset(15) {
        *k.offset(15)
    } else {
        *k.offset(14)
    };
    let maxi_6: i32 = if *k.offset(14) >= *k.offset(15) {
        *v.offset(14)
    } else {
        *v.offset(15)
    };
    let mini_6: i32 = if *k.offset(14) >= *k.offset(15) {
        *v.offset(15)
    } else {
        *v.offset(14)
    };
    *k.offset(14) = maxf_6;
    *k.offset(15) = minf_6;
    *v.offset(14) = maxi_6 as i32;
    *v.offset(15) = mini_6 as i32;
    let maxf_7: f32 = if *k.offset(0) >= *k.offset(2) {
        *k.offset(0)
    } else {
        *k.offset(2)
    };
    let minf_7: f32 = if *k.offset(0) >= *k.offset(2) {
        *k.offset(2)
    } else {
        *k.offset(0)
    };
    let maxi_7: i32 = if *k.offset(0) >= *k.offset(2) {
        *v.offset(0)
    } else {
        *v.offset(2)
    };
    let mini_7: i32 = if *k.offset(0) >= *k.offset(2) {
        *v.offset(2)
    } else {
        *v.offset(0)
    };
    *k.offset(0) = maxf_7;
    *k.offset(2) = minf_7;
    *v.offset(0) = maxi_7 as i32;
    *v.offset(2) = mini_7 as i32;
    let maxf_8: f32 = if *k.offset(1) >= *k.offset(3) {
        *k.offset(1)
    } else {
        *k.offset(3)
    };
    let minf_8: f32 = if *k.offset(1) >= *k.offset(3) {
        *k.offset(3)
    } else {
        *k.offset(1)
    };
    let maxi_8: i32 = if *k.offset(1) >= *k.offset(3) {
        *v.offset(1)
    } else {
        *v.offset(3)
    };
    let mini_8: i32 = if *k.offset(1) >= *k.offset(3) {
        *v.offset(3)
    } else {
        *v.offset(1)
    };
    *k.offset(1) = maxf_8;
    *k.offset(3) = minf_8;
    *v.offset(1) = maxi_8 as i32;
    *v.offset(3) = mini_8 as i32;
    let maxf_9: f32 = if *k.offset(4) >= *k.offset(6) {
        *k.offset(4)
    } else {
        *k.offset(6)
    };
    let minf_9: f32 = if *k.offset(4) >= *k.offset(6) {
        *k.offset(6)
    } else {
        *k.offset(4)
    };
    let maxi_9: i32 = if *k.offset(4) >= *k.offset(6) {
        *v.offset(4)
    } else {
        *v.offset(6)
    };
    let mini_9: i32 = if *k.offset(4) >= *k.offset(6) {
        *v.offset(6)
    } else {
        *v.offset(4)
    };
    *k.offset(4) = maxf_9;
    *k.offset(6) = minf_9;
    *v.offset(4) = maxi_9 as i32;
    *v.offset(6) = mini_9 as i32;
    let maxf_10: f32 = if *k.offset(5) >= *k.offset(7) {
        *k.offset(5)
    } else {
        *k.offset(7)
    };
    let minf_10: f32 = if *k.offset(5) >= *k.offset(7) {
        *k.offset(7)
    } else {
        *k.offset(5)
    };
    let maxi_10: i32 = if *k.offset(5) >= *k.offset(7) {
        *v.offset(5)
    } else {
        *v.offset(7)
    };
    let mini_10: i32 = if *k.offset(5) >= *k.offset(7) {
        *v.offset(7)
    } else {
        *v.offset(5)
    };
    *k.offset(5) = maxf_10;
    *k.offset(7) = minf_10;
    *v.offset(5) = maxi_10 as i32;
    *v.offset(7) = mini_10 as i32;
    let maxf_11: f32 = if *k.offset(8) >= *k.offset(10) {
        *k.offset(8)
    } else {
        *k.offset(10)
    };
    let minf_11: f32 = if *k.offset(8) >= *k.offset(10) {
        *k.offset(10)
    } else {
        *k.offset(8)
    };
    let maxi_11: i32 = if *k.offset(8) >= *k.offset(10) {
        *v.offset(8)
    } else {
        *v.offset(10)
    };
    let mini_11: i32 = if *k.offset(8) >= *k.offset(10) {
        *v.offset(10)
    } else {
        *v.offset(8)
    };
    *k.offset(8) = maxf_11;
    *k.offset(10) = minf_11;
    *v.offset(8) = maxi_11 as i32;
    *v.offset(10) = mini_11 as i32;
    let maxf_12: f32 = if *k.offset(9) >= *k.offset(11) {
        *k.offset(9)
    } else {
        *k.offset(11)
    };
    let minf_12: f32 = if *k.offset(9) >= *k.offset(11) {
        *k.offset(11)
    } else {
        *k.offset(9)
    };
    let maxi_12: i32 = if *k.offset(9) >= *k.offset(11) {
        *v.offset(9)
    } else {
        *v.offset(11)
    };
    let mini_12: i32 = if *k.offset(9) >= *k.offset(11) {
        *v.offset(11)
    } else {
        *v.offset(9)
    };
    *k.offset(9) = maxf_12;
    *k.offset(11) = minf_12;
    *v.offset(9) = maxi_12 as i32;
    *v.offset(11) = mini_12 as i32;
    let maxf_13: f32 = if *k.offset(12) >= *k.offset(14) {
        *k.offset(12)
    } else {
        *k.offset(14)
    };
    let minf_13: f32 = if *k.offset(12) >= *k.offset(14) {
        *k.offset(14)
    } else {
        *k.offset(12)
    };
    let maxi_13: i32 = if *k.offset(12) >= *k.offset(14) {
        *v.offset(12)
    } else {
        *v.offset(14)
    };
    let mini_13: i32 = if *k.offset(12) >= *k.offset(14) {
        *v.offset(14)
    } else {
        *v.offset(12)
    };
    *k.offset(12) = maxf_13;
    *k.offset(14) = minf_13;
    *v.offset(12) = maxi_13 as i32;
    *v.offset(14) = mini_13 as i32;
    let maxf_14: f32 = if *k.offset(13) >= *k.offset(15) {
        *k.offset(13)
    } else {
        *k.offset(15)
    };
    let minf_14: f32 = if *k.offset(13) >= *k.offset(15) {
        *k.offset(15)
    } else {
        *k.offset(13)
    };
    let maxi_14: i32 = if *k.offset(13) >= *k.offset(15) {
        *v.offset(13)
    } else {
        *v.offset(15)
    };
    let mini_14: i32 = if *k.offset(13) >= *k.offset(15) {
        *v.offset(15)
    } else {
        *v.offset(13)
    };
    *k.offset(13) = maxf_14;
    *k.offset(15) = minf_14;
    *v.offset(13) = maxi_14 as i32;
    *v.offset(15) = mini_14 as i32;
    let maxf_15: f32 = if *k.offset(1) >= *k.offset(2) {
        *k.offset(1)
    } else {
        *k.offset(2)
    };
    let minf_15: f32 = if *k.offset(1) >= *k.offset(2) {
        *k.offset(2)
    } else {
        *k.offset(1)
    };
    let maxi_15: i32 = if *k.offset(1) >= *k.offset(2) {
        *v.offset(1)
    } else {
        *v.offset(2)
    };
    let mini_15: i32 = if *k.offset(1) >= *k.offset(2) {
        *v.offset(2)
    } else {
        *v.offset(1)
    };
    *k.offset(1) = maxf_15;
    *k.offset(2) = minf_15;
    *v.offset(1) = maxi_15 as i32;
    *v.offset(2) = mini_15 as i32;
    let maxf_16: f32 = if *k.offset(5) >= *k.offset(6) {
        *k.offset(5)
    } else {
        *k.offset(6)
    };
    let minf_16: f32 = if *k.offset(5) >= *k.offset(6) {
        *k.offset(6)
    } else {
        *k.offset(5)
    };
    let maxi_16: i32 = if *k.offset(5) >= *k.offset(6) {
        *v.offset(5)
    } else {
        *v.offset(6)
    };
    let mini_16: i32 = if *k.offset(5) >= *k.offset(6) {
        *v.offset(6)
    } else {
        *v.offset(5)
    };
    *k.offset(5) = maxf_16;
    *k.offset(6) = minf_16;
    *v.offset(5) = maxi_16 as i32;
    *v.offset(6) = mini_16 as i32;
    let maxf_17: f32 = if *k.offset(0) >= *k.offset(4) {
        *k.offset(0)
    } else {
        *k.offset(4)
    };
    let minf_17: f32 = if *k.offset(0) >= *k.offset(4) {
        *k.offset(4)
    } else {
        *k.offset(0)
    };
    let maxi_17: i32 = if *k.offset(0) >= *k.offset(4) {
        *v.offset(0)
    } else {
        *v.offset(4)
    };
    let mini_17: i32 = if *k.offset(0) >= *k.offset(4) {
        *v.offset(4)
    } else {
        *v.offset(0)
    };
    *k.offset(0) = maxf_17;
    *k.offset(4) = minf_17;
    *v.offset(0) = maxi_17 as i32;
    *v.offset(4) = mini_17 as i32;
    let maxf_18: f32 = if *k.offset(3) >= *k.offset(7) {
        *k.offset(3)
    } else {
        *k.offset(7)
    };
    let minf_18: f32 = if *k.offset(3) >= *k.offset(7) {
        *k.offset(7)
    } else {
        *k.offset(3)
    };
    let maxi_18: i32 = if *k.offset(3) >= *k.offset(7) {
        *v.offset(3)
    } else {
        *v.offset(7)
    };
    let mini_18: i32 = if *k.offset(3) >= *k.offset(7) {
        *v.offset(7)
    } else {
        *v.offset(3)
    };
    *k.offset(3) = maxf_18;
    *k.offset(7) = minf_18;
    *v.offset(3) = maxi_18 as i32;
    *v.offset(7) = mini_18 as i32;
    let maxf_19: f32 = if *k.offset(9) >= *k.offset(10) {
        *k.offset(9)
    } else {
        *k.offset(10)
    };
    let minf_19: f32 = if *k.offset(9) >= *k.offset(10) {
        *k.offset(10)
    } else {
        *k.offset(9)
    };
    let maxi_19: i32 = if *k.offset(9) >= *k.offset(10) {
        *v.offset(9)
    } else {
        *v.offset(10)
    };
    let mini_19: i32 = if *k.offset(9) >= *k.offset(10) {
        *v.offset(10)
    } else {
        *v.offset(9)
    };
    *k.offset(9) = maxf_19;
    *k.offset(10) = minf_19;
    *v.offset(9) = maxi_19 as i32;
    *v.offset(10) = mini_19 as i32;
    let maxf_20: f32 = if *k.offset(13) >= *k.offset(14) {
        *k.offset(13)
    } else {
        *k.offset(14)
    };
    let minf_20: f32 = if *k.offset(13) >= *k.offset(14) {
        *k.offset(14)
    } else {
        *k.offset(13)
    };
    let maxi_20: i32 = if *k.offset(13) >= *k.offset(14) {
        *v.offset(13)
    } else {
        *v.offset(14)
    };
    let mini_20: i32 = if *k.offset(13) >= *k.offset(14) {
        *v.offset(14)
    } else {
        *v.offset(13)
    };
    *k.offset(13) = maxf_20;
    *k.offset(14) = minf_20;
    *v.offset(13) = maxi_20 as i32;
    *v.offset(14) = mini_20 as i32;
    let maxf_21: f32 = if *k.offset(8) >= *k.offset(12) {
        *k.offset(8)
    } else {
        *k.offset(12)
    };
    let minf_21: f32 = if *k.offset(8) >= *k.offset(12) {
        *k.offset(12)
    } else {
        *k.offset(8)
    };
    let maxi_21: i32 = if *k.offset(8) >= *k.offset(12) {
        *v.offset(8)
    } else {
        *v.offset(12)
    };
    let mini_21: i32 = if *k.offset(8) >= *k.offset(12) {
        *v.offset(12)
    } else {
        *v.offset(8)
    };
    *k.offset(8) = maxf_21;
    *k.offset(12) = minf_21;
    *v.offset(8) = maxi_21 as i32;
    *v.offset(12) = mini_21 as i32;
    let maxf_22: f32 = if *k.offset(11) >= *k.offset(15) {
        *k.offset(11)
    } else {
        *k.offset(15)
    };
    let minf_22: f32 = if *k.offset(11) >= *k.offset(15) {
        *k.offset(15)
    } else {
        *k.offset(11)
    };
    let maxi_22: i32 = if *k.offset(11) >= *k.offset(15) {
        *v.offset(11)
    } else {
        *v.offset(15)
    };
    let mini_22: i32 = if *k.offset(11) >= *k.offset(15) {
        *v.offset(15)
    } else {
        *v.offset(11)
    };
    *k.offset(11) = maxf_22;
    *k.offset(15) = minf_22;
    *v.offset(11) = maxi_22 as i32;
    *v.offset(15) = mini_22 as i32;
    let maxf_23: f32 = if *k.offset(1) >= *k.offset(5) {
        *k.offset(1)
    } else {
        *k.offset(5)
    };
    let minf_23: f32 = if *k.offset(1) >= *k.offset(5) {
        *k.offset(5)
    } else {
        *k.offset(1)
    };
    let maxi_23: i32 = if *k.offset(1) >= *k.offset(5) {
        *v.offset(1)
    } else {
        *v.offset(5)
    };
    let mini_23: i32 = if *k.offset(1) >= *k.offset(5) {
        *v.offset(5)
    } else {
        *v.offset(1)
    };
    *k.offset(1) = maxf_23;
    *k.offset(5) = minf_23;
    *v.offset(1) = maxi_23 as i32;
    *v.offset(5) = mini_23 as i32;
    let maxf_24: f32 = if *k.offset(2) >= *k.offset(6) {
        *k.offset(2)
    } else {
        *k.offset(6)
    };
    let minf_24: f32 = if *k.offset(2) >= *k.offset(6) {
        *k.offset(6)
    } else {
        *k.offset(2)
    };
    let maxi_24: i32 = if *k.offset(2) >= *k.offset(6) {
        *v.offset(2)
    } else {
        *v.offset(6)
    };
    let mini_24: i32 = if *k.offset(2) >= *k.offset(6) {
        *v.offset(6)
    } else {
        *v.offset(2)
    };
    *k.offset(2) = maxf_24;
    *k.offset(6) = minf_24;
    *v.offset(2) = maxi_24 as i32;
    *v.offset(6) = mini_24 as i32;
    let maxf_25: f32 = if *k.offset(9) >= *k.offset(13) {
        *k.offset(9)
    } else {
        *k.offset(13)
    };
    let minf_25: f32 = if *k.offset(9) >= *k.offset(13) {
        *k.offset(13)
    } else {
        *k.offset(9)
    };
    let maxi_25: i32 = if *k.offset(9) >= *k.offset(13) {
        *v.offset(9)
    } else {
        *v.offset(13)
    };
    let mini_25: i32 = if *k.offset(9) >= *k.offset(13) {
        *v.offset(13)
    } else {
        *v.offset(9)
    };
    *k.offset(9) = maxf_25;
    *k.offset(13) = minf_25;
    *v.offset(9) = maxi_25 as i32;
    *v.offset(13) = mini_25 as i32;
    let maxf_26: f32 = if *k.offset(10) >= *k.offset(14) {
        *k.offset(10)
    } else {
        *k.offset(14)
    };
    let minf_26: f32 = if *k.offset(10) >= *k.offset(14) {
        *k.offset(14)
    } else {
        *k.offset(10)
    };
    let maxi_26: i32 = if *k.offset(10) >= *k.offset(14) {
        *v.offset(10)
    } else {
        *v.offset(14)
    };
    let mini_26: i32 = if *k.offset(10) >= *k.offset(14) {
        *v.offset(14)
    } else {
        *v.offset(10)
    };
    *k.offset(10) = maxf_26;
    *k.offset(14) = minf_26;
    *v.offset(10) = maxi_26 as i32;
    *v.offset(14) = mini_26 as i32;
    let maxf_27: f32 = if *k.offset(0) >= *k.offset(8) {
        *k.offset(0)
    } else {
        *k.offset(8)
    };
    let minf_27: f32 = if *k.offset(0) >= *k.offset(8) {
        *k.offset(8)
    } else {
        *k.offset(0)
    };
    let maxi_27: i32 = if *k.offset(0) >= *k.offset(8) {
        *v.offset(0)
    } else {
        *v.offset(8)
    };
    let mini_27: i32 = if *k.offset(0) >= *k.offset(8) {
        *v.offset(8)
    } else {
        *v.offset(0)
    };
    *k.offset(0) = maxf_27;
    *k.offset(8) = minf_27;
    *v.offset(0) = maxi_27 as i32;
    *v.offset(8) = mini_27 as i32;
    let maxf_28: f32 = if *k.offset(7) >= *k.offset(15) {
        *k.offset(7)
    } else {
        *k.offset(15)
    };
    let minf_28: f32 = if *k.offset(7) >= *k.offset(15) {
        *k.offset(15)
    } else {
        *k.offset(7)
    };
    let maxi_28: i32 = if *k.offset(7) >= *k.offset(15) {
        *v.offset(7)
    } else {
        *v.offset(15)
    };
    let mini_28: i32 = if *k.offset(7) >= *k.offset(15) {
        *v.offset(15)
    } else {
        *v.offset(7)
    };
    *k.offset(7) = maxf_28;
    *k.offset(15) = minf_28;
    *v.offset(7) = maxi_28 as i32;
    *v.offset(15) = mini_28 as i32;
    let maxf_29: f32 = if *k.offset(1) >= *k.offset(4) {
        *k.offset(1)
    } else {
        *k.offset(4)
    };
    let minf_29: f32 = if *k.offset(1) >= *k.offset(4) {
        *k.offset(4)
    } else {
        *k.offset(1)
    };
    let maxi_29: i32 = if *k.offset(1) >= *k.offset(4) {
        *v.offset(1)
    } else {
        *v.offset(4)
    };
    let mini_29: i32 = if *k.offset(1) >= *k.offset(4) {
        *v.offset(4)
    } else {
        *v.offset(1)
    };
    *k.offset(1) = maxf_29;
    *k.offset(4) = minf_29;
    *v.offset(1) = maxi_29 as i32;
    *v.offset(4) = mini_29 as i32;
    let maxf_30: f32 = if *k.offset(3) >= *k.offset(6) {
        *k.offset(3)
    } else {
        *k.offset(6)
    };
    let minf_30: f32 = if *k.offset(3) >= *k.offset(6) {
        *k.offset(6)
    } else {
        *k.offset(3)
    };
    let maxi_30: i32 = if *k.offset(3) >= *k.offset(6) {
        *v.offset(3)
    } else {
        *v.offset(6)
    };
    let mini_30: i32 = if *k.offset(3) >= *k.offset(6) {
        *v.offset(6)
    } else {
        *v.offset(3)
    };
    *k.offset(3) = maxf_30;
    *k.offset(6) = minf_30;
    *v.offset(3) = maxi_30 as i32;
    *v.offset(6) = mini_30 as i32;
    let maxf_31: f32 = if *k.offset(9) >= *k.offset(12) {
        *k.offset(9)
    } else {
        *k.offset(12)
    };
    let minf_31: f32 = if *k.offset(9) >= *k.offset(12) {
        *k.offset(12)
    } else {
        *k.offset(9)
    };
    let maxi_31: i32 = if *k.offset(9) >= *k.offset(12) {
        *v.offset(9)
    } else {
        *v.offset(12)
    };
    let mini_31: i32 = if *k.offset(9) >= *k.offset(12) {
        *v.offset(12)
    } else {
        *v.offset(9)
    };
    *k.offset(9) = maxf_31;
    *k.offset(12) = minf_31;
    *v.offset(9) = maxi_31 as i32;
    *v.offset(12) = mini_31 as i32;
    let maxf_32: f32 = if *k.offset(11) >= *k.offset(14) {
        *k.offset(11)
    } else {
        *k.offset(14)
    };
    let minf_32: f32 = if *k.offset(11) >= *k.offset(14) {
        *k.offset(14)
    } else {
        *k.offset(11)
    };
    let maxi_32: i32 = if *k.offset(11) >= *k.offset(14) {
        *v.offset(11)
    } else {
        *v.offset(14)
    };
    let mini_32: i32 = if *k.offset(11) >= *k.offset(14) {
        *v.offset(14)
    } else {
        *v.offset(11)
    };
    *k.offset(11) = maxf_32;
    *k.offset(14) = minf_32;
    *v.offset(11) = maxi_32 as i32;
    *v.offset(14) = mini_32 as i32;
    let maxf_33: f32 = if *k.offset(2) >= *k.offset(4) {
        *k.offset(2)
    } else {
        *k.offset(4)
    };
    let minf_33: f32 = if *k.offset(2) >= *k.offset(4) {
        *k.offset(4)
    } else {
        *k.offset(2)
    };
    let maxi_33: i32 = if *k.offset(2) >= *k.offset(4) {
        *v.offset(2)
    } else {
        *v.offset(4)
    };
    let mini_33: i32 = if *k.offset(2) >= *k.offset(4) {
        *v.offset(4)
    } else {
        *v.offset(2)
    };
    *k.offset(2) = maxf_33;
    *k.offset(4) = minf_33;
    *v.offset(2) = maxi_33 as i32;
    *v.offset(4) = mini_33 as i32;
    let maxf_34: f32 = if *k.offset(3) >= *k.offset(5) {
        *k.offset(3)
    } else {
        *k.offset(5)
    };
    let minf_34: f32 = if *k.offset(3) >= *k.offset(5) {
        *k.offset(5)
    } else {
        *k.offset(3)
    };
    let maxi_34: i32 = if *k.offset(3) >= *k.offset(5) {
        *v.offset(3)
    } else {
        *v.offset(5)
    };
    let mini_34: i32 = if *k.offset(3) >= *k.offset(5) {
        *v.offset(5)
    } else {
        *v.offset(3)
    };
    *k.offset(3) = maxf_34;
    *k.offset(5) = minf_34;
    *v.offset(3) = maxi_34 as i32;
    *v.offset(5) = mini_34 as i32;
    let maxf_35: f32 = if *k.offset(10) >= *k.offset(12) {
        *k.offset(10)
    } else {
        *k.offset(12)
    };
    let minf_35: f32 = if *k.offset(10) >= *k.offset(12) {
        *k.offset(12)
    } else {
        *k.offset(10)
    };
    let maxi_35: i32 = if *k.offset(10) >= *k.offset(12) {
        *v.offset(10)
    } else {
        *v.offset(12)
    };
    let mini_35: i32 = if *k.offset(10) >= *k.offset(12) {
        *v.offset(12)
    } else {
        *v.offset(10)
    };
    *k.offset(10) = maxf_35;
    *k.offset(12) = minf_35;
    *v.offset(10) = maxi_35 as i32;
    *v.offset(12) = mini_35 as i32;
    let maxf_36: f32 = if *k.offset(11) >= *k.offset(13) {
        *k.offset(11)
    } else {
        *k.offset(13)
    };
    let minf_36: f32 = if *k.offset(11) >= *k.offset(13) {
        *k.offset(13)
    } else {
        *k.offset(11)
    };
    let maxi_36: i32 = if *k.offset(11) >= *k.offset(13) {
        *v.offset(11)
    } else {
        *v.offset(13)
    };
    let mini_36: i32 = if *k.offset(11) >= *k.offset(13) {
        *v.offset(13)
    } else {
        *v.offset(11)
    };
    *k.offset(11) = maxf_36;
    *k.offset(13) = minf_36;
    *v.offset(11) = maxi_36 as i32;
    *v.offset(13) = mini_36 as i32;
    let maxf_37: f32 = if *k.offset(1) >= *k.offset(9) {
        *k.offset(1)
    } else {
        *k.offset(9)
    };
    let minf_37: f32 = if *k.offset(1) >= *k.offset(9) {
        *k.offset(9)
    } else {
        *k.offset(1)
    };
    let maxi_37: i32 = if *k.offset(1) >= *k.offset(9) {
        *v.offset(1)
    } else {
        *v.offset(9)
    };
    let mini_37: i32 = if *k.offset(1) >= *k.offset(9) {
        *v.offset(9)
    } else {
        *v.offset(1)
    };
    *k.offset(1) = maxf_37;
    *k.offset(9) = minf_37;
    *v.offset(1) = maxi_37 as i32;
    *v.offset(9) = mini_37 as i32;
    let maxf_38: f32 = if *k.offset(6) >= *k.offset(14) {
        *k.offset(6)
    } else {
        *k.offset(14)
    };
    let minf_38: f32 = if *k.offset(6) >= *k.offset(14) {
        *k.offset(14)
    } else {
        *k.offset(6)
    };
    let maxi_38: i32 = if *k.offset(6) >= *k.offset(14) {
        *v.offset(6)
    } else {
        *v.offset(14)
    };
    let mini_38: i32 = if *k.offset(6) >= *k.offset(14) {
        *v.offset(14)
    } else {
        *v.offset(6)
    };
    *k.offset(6) = maxf_38;
    *k.offset(14) = minf_38;
    *v.offset(6) = maxi_38 as i32;
    *v.offset(14) = mini_38 as i32;
    let maxf_39: f32 = if *k.offset(3) >= *k.offset(4) {
        *k.offset(3)
    } else {
        *k.offset(4)
    };
    let minf_39: f32 = if *k.offset(3) >= *k.offset(4) {
        *k.offset(4)
    } else {
        *k.offset(3)
    };
    let maxi_39: i32 = if *k.offset(3) >= *k.offset(4) {
        *v.offset(3)
    } else {
        *v.offset(4)
    };
    let mini_39: i32 = if *k.offset(3) >= *k.offset(4) {
        *v.offset(4)
    } else {
        *v.offset(3)
    };
    *k.offset(3) = maxf_39;
    *k.offset(4) = minf_39;
    *v.offset(3) = maxi_39 as i32;
    *v.offset(4) = mini_39 as i32;
    let maxf_40: f32 = if *k.offset(11) >= *k.offset(12) {
        *k.offset(11)
    } else {
        *k.offset(12)
    };
    let minf_40: f32 = if *k.offset(11) >= *k.offset(12) {
        *k.offset(12)
    } else {
        *k.offset(11)
    };
    let maxi_40: i32 = if *k.offset(11) >= *k.offset(12) {
        *v.offset(11)
    } else {
        *v.offset(12)
    };
    let mini_40: i32 = if *k.offset(11) >= *k.offset(12) {
        *v.offset(12)
    } else {
        *v.offset(11)
    };
    *k.offset(11) = maxf_40;
    *k.offset(12) = minf_40;
    *v.offset(11) = maxi_40 as i32;
    *v.offset(12) = mini_40 as i32;
    let maxf_41: f32 = if *k.offset(1) >= *k.offset(8) {
        *k.offset(1)
    } else {
        *k.offset(8)
    };
    let minf_41: f32 = if *k.offset(1) >= *k.offset(8) {
        *k.offset(8)
    } else {
        *k.offset(1)
    };
    let maxi_41: i32 = if *k.offset(1) >= *k.offset(8) {
        *v.offset(1)
    } else {
        *v.offset(8)
    };
    let mini_41: i32 = if *k.offset(1) >= *k.offset(8) {
        *v.offset(8)
    } else {
        *v.offset(1)
    };
    *k.offset(1) = maxf_41;
    *k.offset(8) = minf_41;
    *v.offset(1) = maxi_41 as i32;
    *v.offset(8) = mini_41 as i32;
    let maxf_42: f32 = if *k.offset(2) >= *k.offset(10) {
        *k.offset(2)
    } else {
        *k.offset(10)
    };
    let minf_42: f32 = if *k.offset(2) >= *k.offset(10) {
        *k.offset(10)
    } else {
        *k.offset(2)
    };
    let maxi_42: i32 = if *k.offset(2) >= *k.offset(10) {
        *v.offset(2)
    } else {
        *v.offset(10)
    };
    let mini_42: i32 = if *k.offset(2) >= *k.offset(10) {
        *v.offset(10)
    } else {
        *v.offset(2)
    };
    *k.offset(2) = maxf_42;
    *k.offset(10) = minf_42;
    *v.offset(2) = maxi_42 as i32;
    *v.offset(10) = mini_42 as i32;
    let maxf_43: f32 = if *k.offset(5) >= *k.offset(13) {
        *k.offset(5)
    } else {
        *k.offset(13)
    };
    let minf_43: f32 = if *k.offset(5) >= *k.offset(13) {
        *k.offset(13)
    } else {
        *k.offset(5)
    };
    let maxi_43: i32 = if *k.offset(5) >= *k.offset(13) {
        *v.offset(5)
    } else {
        *v.offset(13)
    };
    let mini_43: i32 = if *k.offset(5) >= *k.offset(13) {
        *v.offset(13)
    } else {
        *v.offset(5)
    };
    *k.offset(5) = maxf_43;
    *k.offset(13) = minf_43;
    *v.offset(5) = maxi_43 as i32;
    *v.offset(13) = mini_43 as i32;
    let maxf_44: f32 = if *k.offset(7) >= *k.offset(14) {
        *k.offset(7)
    } else {
        *k.offset(14)
    };
    let minf_44: f32 = if *k.offset(7) >= *k.offset(14) {
        *k.offset(14)
    } else {
        *k.offset(7)
    };
    let maxi_44: i32 = if *k.offset(7) >= *k.offset(14) {
        *v.offset(7)
    } else {
        *v.offset(14)
    };
    let mini_44: i32 = if *k.offset(7) >= *k.offset(14) {
        *v.offset(14)
    } else {
        *v.offset(7)
    };
    *k.offset(7) = maxf_44;
    *k.offset(14) = minf_44;
    *v.offset(7) = maxi_44 as i32;
    *v.offset(14) = mini_44 as i32;
    let maxf_45: f32 = if *k.offset(3) >= *k.offset(11) {
        *k.offset(3)
    } else {
        *k.offset(11)
    };
    let minf_45: f32 = if *k.offset(3) >= *k.offset(11) {
        *k.offset(11)
    } else {
        *k.offset(3)
    };
    let maxi_45: i32 = if *k.offset(3) >= *k.offset(11) {
        *v.offset(3)
    } else {
        *v.offset(11)
    };
    let mini_45: i32 = if *k.offset(3) >= *k.offset(11) {
        *v.offset(11)
    } else {
        *v.offset(3)
    };
    *k.offset(3) = maxf_45;
    *k.offset(11) = minf_45;
    *v.offset(3) = maxi_45 as i32;
    *v.offset(11) = mini_45 as i32;
    let maxf_46: f32 = if *k.offset(2) >= *k.offset(8) {
        *k.offset(2)
    } else {
        *k.offset(8)
    };
    let minf_46: f32 = if *k.offset(2) >= *k.offset(8) {
        *k.offset(8)
    } else {
        *k.offset(2)
    };
    let maxi_46: i32 = if *k.offset(2) >= *k.offset(8) {
        *v.offset(2)
    } else {
        *v.offset(8)
    };
    let mini_46: i32 = if *k.offset(2) >= *k.offset(8) {
        *v.offset(8)
    } else {
        *v.offset(2)
    };
    *k.offset(2) = maxf_46;
    *k.offset(8) = minf_46;
    *v.offset(2) = maxi_46 as i32;
    *v.offset(8) = mini_46 as i32;
    let maxf_47: f32 = if *k.offset(4) >= *k.offset(12) {
        *k.offset(4)
    } else {
        *k.offset(12)
    };
    let minf_47: f32 = if *k.offset(4) >= *k.offset(12) {
        *k.offset(12)
    } else {
        *k.offset(4)
    };
    let maxi_47: i32 = if *k.offset(4) >= *k.offset(12) {
        *v.offset(4)
    } else {
        *v.offset(12)
    };
    let mini_47: i32 = if *k.offset(4) >= *k.offset(12) {
        *v.offset(12)
    } else {
        *v.offset(4)
    };
    *k.offset(4) = maxf_47;
    *k.offset(12) = minf_47;
    *v.offset(4) = maxi_47 as i32;
    *v.offset(12) = mini_47 as i32;
    let maxf_48: f32 = if *k.offset(7) >= *k.offset(13) {
        *k.offset(7)
    } else {
        *k.offset(13)
    };
    let minf_48: f32 = if *k.offset(7) >= *k.offset(13) {
        *k.offset(13)
    } else {
        *k.offset(7)
    };
    let maxi_48: i32 = if *k.offset(7) >= *k.offset(13) {
        *v.offset(7)
    } else {
        *v.offset(13)
    };
    let mini_48: i32 = if *k.offset(7) >= *k.offset(13) {
        *v.offset(13)
    } else {
        *v.offset(7)
    };
    *k.offset(7) = maxf_48;
    *k.offset(13) = minf_48;
    *v.offset(7) = maxi_48 as i32;
    *v.offset(13) = mini_48 as i32;
    let maxf_49: f32 = if *k.offset(3) >= *k.offset(10) {
        *k.offset(3)
    } else {
        *k.offset(10)
    };
    let minf_49: f32 = if *k.offset(3) >= *k.offset(10) {
        *k.offset(10)
    } else {
        *k.offset(3)
    };
    let maxi_49: i32 = if *k.offset(3) >= *k.offset(10) {
        *v.offset(3)
    } else {
        *v.offset(10)
    };
    let mini_49: i32 = if *k.offset(3) >= *k.offset(10) {
        *v.offset(10)
    } else {
        *v.offset(3)
    };
    *k.offset(3) = maxf_49;
    *k.offset(10) = minf_49;
    *v.offset(3) = maxi_49 as i32;
    *v.offset(10) = mini_49 as i32;
    let maxf_50: f32 = if *k.offset(5) >= *k.offset(12) {
        *k.offset(5)
    } else {
        *k.offset(12)
    };
    let minf_50: f32 = if *k.offset(5) >= *k.offset(12) {
        *k.offset(12)
    } else {
        *k.offset(5)
    };
    let maxi_50: i32 = if *k.offset(5) >= *k.offset(12) {
        *v.offset(5)
    } else {
        *v.offset(12)
    };
    let mini_50: i32 = if *k.offset(5) >= *k.offset(12) {
        *v.offset(12)
    } else {
        *v.offset(5)
    };
    *k.offset(5) = maxf_50;
    *k.offset(12) = minf_50;
    *v.offset(5) = maxi_50 as i32;
    *v.offset(12) = mini_50 as i32;
    let maxf_51: f32 = if *k.offset(3) >= *k.offset(9) {
        *k.offset(3)
    } else {
        *k.offset(9)
    };
    let minf_51: f32 = if *k.offset(3) >= *k.offset(9) {
        *k.offset(9)
    } else {
        *k.offset(3)
    };
    let maxi_51: i32 = if *k.offset(3) >= *k.offset(9) {
        *v.offset(3)
    } else {
        *v.offset(9)
    };
    let mini_51: i32 = if *k.offset(3) >= *k.offset(9) {
        *v.offset(9)
    } else {
        *v.offset(3)
    };
    *k.offset(3) = maxf_51;
    *k.offset(9) = minf_51;
    *v.offset(3) = maxi_51 as i32;
    *v.offset(9) = mini_51 as i32;
    let maxf_52: f32 = if *k.offset(6) >= *k.offset(12) {
        *k.offset(6)
    } else {
        *k.offset(12)
    };
    let minf_52: f32 = if *k.offset(6) >= *k.offset(12) {
        *k.offset(12)
    } else {
        *k.offset(6)
    };
    let maxi_52: i32 = if *k.offset(6) >= *k.offset(12) {
        *v.offset(6)
    } else {
        *v.offset(12)
    };
    let mini_52: i32 = if *k.offset(6) >= *k.offset(12) {
        *v.offset(12)
    } else {
        *v.offset(6)
    };
    *k.offset(6) = maxf_52;
    *k.offset(12) = minf_52;
    *v.offset(6) = maxi_52 as i32;
    *v.offset(12) = mini_52 as i32;
    let maxf_53: f32 = if *k.offset(3) >= *k.offset(8) {
        *k.offset(3)
    } else {
        *k.offset(8)
    };
    let minf_53: f32 = if *k.offset(3) >= *k.offset(8) {
        *k.offset(8)
    } else {
        *k.offset(3)
    };
    let maxi_53: i32 = if *k.offset(3) >= *k.offset(8) {
        *v.offset(3)
    } else {
        *v.offset(8)
    };
    let mini_53: i32 = if *k.offset(3) >= *k.offset(8) {
        *v.offset(8)
    } else {
        *v.offset(3)
    };
    *k.offset(3) = maxf_53;
    *k.offset(8) = minf_53;
    *v.offset(3) = maxi_53 as i32;
    *v.offset(8) = mini_53 as i32;
    let maxf_54: f32 = if *k.offset(7) >= *k.offset(12) {
        *k.offset(7)
    } else {
        *k.offset(12)
    };
    let minf_54: f32 = if *k.offset(7) >= *k.offset(12) {
        *k.offset(12)
    } else {
        *k.offset(7)
    };
    let maxi_54: i32 = if *k.offset(7) >= *k.offset(12) {
        *v.offset(7)
    } else {
        *v.offset(12)
    };
    let mini_54: i32 = if *k.offset(7) >= *k.offset(12) {
        *v.offset(12)
    } else {
        *v.offset(7)
    };
    *k.offset(7) = maxf_54;
    *k.offset(12) = minf_54;
    *v.offset(7) = maxi_54 as i32;
    *v.offset(12) = mini_54 as i32;
    let maxf_55: f32 = if *k.offset(5) >= *k.offset(9) {
        *k.offset(5)
    } else {
        *k.offset(9)
    };
    let minf_55: f32 = if *k.offset(5) >= *k.offset(9) {
        *k.offset(9)
    } else {
        *k.offset(5)
    };
    let maxi_55: i32 = if *k.offset(5) >= *k.offset(9) {
        *v.offset(5)
    } else {
        *v.offset(9)
    };
    let mini_55: i32 = if *k.offset(5) >= *k.offset(9) {
        *v.offset(9)
    } else {
        *v.offset(5)
    };
    *k.offset(5) = maxf_55;
    *k.offset(9) = minf_55;
    *v.offset(5) = maxi_55 as i32;
    *v.offset(9) = mini_55 as i32;
    let maxf_56: f32 = if *k.offset(6) >= *k.offset(10) {
        *k.offset(6)
    } else {
        *k.offset(10)
    };
    let minf_56: f32 = if *k.offset(6) >= *k.offset(10) {
        *k.offset(10)
    } else {
        *k.offset(6)
    };
    let maxi_56: i32 = if *k.offset(6) >= *k.offset(10) {
        *v.offset(6)
    } else {
        *v.offset(10)
    };
    let mini_56: i32 = if *k.offset(6) >= *k.offset(10) {
        *v.offset(10)
    } else {
        *v.offset(6)
    };
    *k.offset(6) = maxf_56;
    *k.offset(10) = minf_56;
    *v.offset(6) = maxi_56 as i32;
    *v.offset(10) = mini_56 as i32;
    let maxf_57: f32 = if *k.offset(4) >= *k.offset(8) {
        *k.offset(4)
    } else {
        *k.offset(8)
    };
    let minf_57: f32 = if *k.offset(4) >= *k.offset(8) {
        *k.offset(8)
    } else {
        *k.offset(4)
    };
    let maxi_57: i32 = if *k.offset(4) >= *k.offset(8) {
        *v.offset(4)
    } else {
        *v.offset(8)
    };
    let mini_57: i32 = if *k.offset(4) >= *k.offset(8) {
        *v.offset(8)
    } else {
        *v.offset(4)
    };
    *k.offset(4) = maxf_57;
    *k.offset(8) = minf_57;
    *v.offset(4) = maxi_57 as i32;
    *v.offset(8) = mini_57 as i32;
    let maxf_58: f32 = if *k.offset(7) >= *k.offset(11) {
        *k.offset(7)
    } else {
        *k.offset(11)
    };
    let minf_58: f32 = if *k.offset(7) >= *k.offset(11) {
        *k.offset(11)
    } else {
        *k.offset(7)
    };
    let maxi_58: i32 = if *k.offset(7) >= *k.offset(11) {
        *v.offset(7)
    } else {
        *v.offset(11)
    };
    let mini_58: i32 = if *k.offset(7) >= *k.offset(11) {
        *v.offset(11)
    } else {
        *v.offset(7)
    };
    *k.offset(7) = maxf_58;
    *k.offset(11) = minf_58;
    *v.offset(7) = maxi_58 as i32;
    *v.offset(11) = mini_58 as i32;
    let maxf_59: f32 = if *k.offset(5) >= *k.offset(8) {
        *k.offset(5)
    } else {
        *k.offset(8)
    };
    let minf_59: f32 = if *k.offset(5) >= *k.offset(8) {
        *k.offset(8)
    } else {
        *k.offset(5)
    };
    let maxi_59: i32 = if *k.offset(5) >= *k.offset(8) {
        *v.offset(5)
    } else {
        *v.offset(8)
    };
    let mini_59: i32 = if *k.offset(5) >= *k.offset(8) {
        *v.offset(8)
    } else {
        *v.offset(5)
    };
    *k.offset(5) = maxf_59;
    *k.offset(8) = minf_59;
    *v.offset(5) = maxi_59 as i32;
    *v.offset(8) = mini_59 as i32;
    let maxf_60: f32 = if *k.offset(7) >= *k.offset(10) {
        *k.offset(7)
    } else {
        *k.offset(10)
    };
    let minf_60: f32 = if *k.offset(7) >= *k.offset(10) {
        *k.offset(10)
    } else {
        *k.offset(7)
    };
    let maxi_60: i32 = if *k.offset(7) >= *k.offset(10) {
        *v.offset(7)
    } else {
        *v.offset(10)
    };
    let mini_60: i32 = if *k.offset(7) >= *k.offset(10) {
        *v.offset(10)
    } else {
        *v.offset(7)
    };
    *k.offset(7) = maxf_60;
    *k.offset(10) = minf_60;
    *v.offset(7) = maxi_60 as i32;
    *v.offset(10) = mini_60 as i32;
    let maxf_61: f32 = if *k.offset(6) >= *k.offset(8) {
        *k.offset(6)
    } else {
        *k.offset(8)
    };
    let minf_61: f32 = if *k.offset(6) >= *k.offset(8) {
        *k.offset(8)
    } else {
        *k.offset(6)
    };
    let maxi_61: i32 = if *k.offset(6) >= *k.offset(8) {
        *v.offset(6)
    } else {
        *v.offset(8)
    };
    let mini_61: i32 = if *k.offset(6) >= *k.offset(8) {
        *v.offset(8)
    } else {
        *v.offset(6)
    };
    *k.offset(6) = maxf_61;
    *k.offset(8) = minf_61;
    *v.offset(6) = maxi_61 as i32;
    *v.offset(8) = mini_61 as i32;
    let maxf_62: f32 = if *k.offset(7) >= *k.offset(9) {
        *k.offset(7)
    } else {
        *k.offset(9)
    };
    let minf_62: f32 = if *k.offset(7) >= *k.offset(9) {
        *k.offset(9)
    } else {
        *k.offset(7)
    };
    let maxi_62: i32 = if *k.offset(7) >= *k.offset(9) {
        *v.offset(7)
    } else {
        *v.offset(9)
    };
    let mini_62: i32 = if *k.offset(7) >= *k.offset(9) {
        *v.offset(9)
    } else {
        *v.offset(7)
    };
    *k.offset(7) = maxf_62;
    *k.offset(9) = minf_62;
    *v.offset(7) = maxi_62 as i32;
    *v.offset(9) = mini_62 as i32;
    let maxf_63: f32 = if *k.offset(7) >= *k.offset(8) {
        *k.offset(7)
    } else {
        *k.offset(8)
    };
    let minf_63: f32 = if *k.offset(7) >= *k.offset(8) {
        *k.offset(8)
    } else {
        *k.offset(7)
    };
    let maxi_63: i32 = if *k.offset(7) >= *k.offset(8) {
        *v.offset(7)
    } else {
        *v.offset(8)
    };
    let mini_63: i32 = if *k.offset(7) >= *k.offset(8) {
        *v.offset(8)
    } else {
        *v.offset(7)
    };
    *k.offset(7) = maxf_63;
    *k.offset(8) = minf_63;
    *v.offset(7) = maxi_63 as i32;
    *v.offset(8) = mini_63 as i32;
}
#[inline]
unsafe extern "C-unwind" fn av1_sort_fi32_8(k: *mut f32, v: *mut i32) {
    let maxf: f32 = if *k.offset(0) >= *k.offset(1) {
        *k.offset(0)
    } else {
        *k.offset(1)
    };
    let minf: f32 = if *k.offset(0) >= *k.offset(1) {
        *k.offset(1)
    } else {
        *k.offset(0)
    };
    let maxi: i32 = if *k.offset(0) >= *k.offset(1) {
        *v.offset(0)
    } else {
        *v.offset(1)
    };
    let mini: i32 = if *k.offset(0) >= *k.offset(1) {
        *v.offset(1)
    } else {
        *v.offset(0)
    };
    *k.offset(0) = maxf;
    *k.offset(1) = minf;
    *v.offset(0) = maxi as i32;
    *v.offset(1) = mini as i32;
    let maxf_0: f32 = if *k.offset(2) >= *k.offset(3) {
        *k.offset(2)
    } else {
        *k.offset(3)
    };
    let minf_0: f32 = if *k.offset(2) >= *k.offset(3) {
        *k.offset(3)
    } else {
        *k.offset(2)
    };
    let maxi_0: i32 = if *k.offset(2) >= *k.offset(3) {
        *v.offset(2)
    } else {
        *v.offset(3)
    };
    let mini_0: i32 = if *k.offset(2) >= *k.offset(3) {
        *v.offset(3)
    } else {
        *v.offset(2)
    };
    *k.offset(2) = maxf_0;
    *k.offset(3) = minf_0;
    *v.offset(2) = maxi_0 as i32;
    *v.offset(3) = mini_0 as i32;
    let maxf_1: f32 = if *k.offset(4) >= *k.offset(5) {
        *k.offset(4)
    } else {
        *k.offset(5)
    };
    let minf_1: f32 = if *k.offset(4) >= *k.offset(5) {
        *k.offset(5)
    } else {
        *k.offset(4)
    };
    let maxi_1: i32 = if *k.offset(4) >= *k.offset(5) {
        *v.offset(4)
    } else {
        *v.offset(5)
    };
    let mini_1: i32 = if *k.offset(4) >= *k.offset(5) {
        *v.offset(5)
    } else {
        *v.offset(4)
    };
    *k.offset(4) = maxf_1;
    *k.offset(5) = minf_1;
    *v.offset(4) = maxi_1 as i32;
    *v.offset(5) = mini_1 as i32;
    let maxf_2: f32 = if *k.offset(6) >= *k.offset(7) {
        *k.offset(6)
    } else {
        *k.offset(7)
    };
    let minf_2: f32 = if *k.offset(6) >= *k.offset(7) {
        *k.offset(7)
    } else {
        *k.offset(6)
    };
    let maxi_2: i32 = if *k.offset(6) >= *k.offset(7) {
        *v.offset(6)
    } else {
        *v.offset(7)
    };
    let mini_2: i32 = if *k.offset(6) >= *k.offset(7) {
        *v.offset(7)
    } else {
        *v.offset(6)
    };
    *k.offset(6) = maxf_2;
    *k.offset(7) = minf_2;
    *v.offset(6) = maxi_2 as i32;
    *v.offset(7) = mini_2 as i32;
    let maxf_3: f32 = if *k.offset(0) >= *k.offset(2) {
        *k.offset(0)
    } else {
        *k.offset(2)
    };
    let minf_3: f32 = if *k.offset(0) >= *k.offset(2) {
        *k.offset(2)
    } else {
        *k.offset(0)
    };
    let maxi_3: i32 = if *k.offset(0) >= *k.offset(2) {
        *v.offset(0)
    } else {
        *v.offset(2)
    };
    let mini_3: i32 = if *k.offset(0) >= *k.offset(2) {
        *v.offset(2)
    } else {
        *v.offset(0)
    };
    *k.offset(0) = maxf_3;
    *k.offset(2) = minf_3;
    *v.offset(0) = maxi_3 as i32;
    *v.offset(2) = mini_3 as i32;
    let maxf_4: f32 = if *k.offset(1) >= *k.offset(3) {
        *k.offset(1)
    } else {
        *k.offset(3)
    };
    let minf_4: f32 = if *k.offset(1) >= *k.offset(3) {
        *k.offset(3)
    } else {
        *k.offset(1)
    };
    let maxi_4: i32 = if *k.offset(1) >= *k.offset(3) {
        *v.offset(1)
    } else {
        *v.offset(3)
    };
    let mini_4: i32 = if *k.offset(1) >= *k.offset(3) {
        *v.offset(3)
    } else {
        *v.offset(1)
    };
    *k.offset(1) = maxf_4;
    *k.offset(3) = minf_4;
    *v.offset(1) = maxi_4 as i32;
    *v.offset(3) = mini_4 as i32;
    let maxf_5: f32 = if *k.offset(4) >= *k.offset(6) {
        *k.offset(4)
    } else {
        *k.offset(6)
    };
    let minf_5: f32 = if *k.offset(4) >= *k.offset(6) {
        *k.offset(6)
    } else {
        *k.offset(4)
    };
    let maxi_5: i32 = if *k.offset(4) >= *k.offset(6) {
        *v.offset(4)
    } else {
        *v.offset(6)
    };
    let mini_5: i32 = if *k.offset(4) >= *k.offset(6) {
        *v.offset(6)
    } else {
        *v.offset(4)
    };
    *k.offset(4) = maxf_5;
    *k.offset(6) = minf_5;
    *v.offset(4) = maxi_5 as i32;
    *v.offset(6) = mini_5 as i32;
    let maxf_6: f32 = if *k.offset(5) >= *k.offset(7) {
        *k.offset(5)
    } else {
        *k.offset(7)
    };
    let minf_6: f32 = if *k.offset(5) >= *k.offset(7) {
        *k.offset(7)
    } else {
        *k.offset(5)
    };
    let maxi_6: i32 = if *k.offset(5) >= *k.offset(7) {
        *v.offset(5)
    } else {
        *v.offset(7)
    };
    let mini_6: i32 = if *k.offset(5) >= *k.offset(7) {
        *v.offset(7)
    } else {
        *v.offset(5)
    };
    *k.offset(5) = maxf_6;
    *k.offset(7) = minf_6;
    *v.offset(5) = maxi_6 as i32;
    *v.offset(7) = mini_6 as i32;
    let maxf_7: f32 = if *k.offset(1) >= *k.offset(2) {
        *k.offset(1)
    } else {
        *k.offset(2)
    };
    let minf_7: f32 = if *k.offset(1) >= *k.offset(2) {
        *k.offset(2)
    } else {
        *k.offset(1)
    };
    let maxi_7: i32 = if *k.offset(1) >= *k.offset(2) {
        *v.offset(1)
    } else {
        *v.offset(2)
    };
    let mini_7: i32 = if *k.offset(1) >= *k.offset(2) {
        *v.offset(2)
    } else {
        *v.offset(1)
    };
    *k.offset(1) = maxf_7;
    *k.offset(2) = minf_7;
    *v.offset(1) = maxi_7 as i32;
    *v.offset(2) = mini_7 as i32;
    let maxf_8: f32 = if *k.offset(5) >= *k.offset(6) {
        *k.offset(5)
    } else {
        *k.offset(6)
    };
    let minf_8: f32 = if *k.offset(5) >= *k.offset(6) {
        *k.offset(6)
    } else {
        *k.offset(5)
    };
    let maxi_8: i32 = if *k.offset(5) >= *k.offset(6) {
        *v.offset(5)
    } else {
        *v.offset(6)
    };
    let mini_8: i32 = if *k.offset(5) >= *k.offset(6) {
        *v.offset(6)
    } else {
        *v.offset(5)
    };
    *k.offset(5) = maxf_8;
    *k.offset(6) = minf_8;
    *v.offset(5) = maxi_8 as i32;
    *v.offset(6) = mini_8 as i32;
    let maxf_9: f32 = if *k.offset(0) >= *k.offset(4) {
        *k.offset(0)
    } else {
        *k.offset(4)
    };
    let minf_9: f32 = if *k.offset(0) >= *k.offset(4) {
        *k.offset(4)
    } else {
        *k.offset(0)
    };
    let maxi_9: i32 = if *k.offset(0) >= *k.offset(4) {
        *v.offset(0)
    } else {
        *v.offset(4)
    };
    let mini_9: i32 = if *k.offset(0) >= *k.offset(4) {
        *v.offset(4)
    } else {
        *v.offset(0)
    };
    *k.offset(0) = maxf_9;
    *k.offset(4) = minf_9;
    *v.offset(0) = maxi_9 as i32;
    *v.offset(4) = mini_9 as i32;
    let maxf_10: f32 = if *k.offset(3) >= *k.offset(7) {
        *k.offset(3)
    } else {
        *k.offset(7)
    };
    let minf_10: f32 = if *k.offset(3) >= *k.offset(7) {
        *k.offset(7)
    } else {
        *k.offset(3)
    };
    let maxi_10: i32 = if *k.offset(3) >= *k.offset(7) {
        *v.offset(3)
    } else {
        *v.offset(7)
    };
    let mini_10: i32 = if *k.offset(3) >= *k.offset(7) {
        *v.offset(7)
    } else {
        *v.offset(3)
    };
    *k.offset(3) = maxf_10;
    *k.offset(7) = minf_10;
    *v.offset(3) = maxi_10 as i32;
    *v.offset(7) = mini_10 as i32;
    let maxf_11: f32 = if *k.offset(1) >= *k.offset(5) {
        *k.offset(1)
    } else {
        *k.offset(5)
    };
    let minf_11: f32 = if *k.offset(1) >= *k.offset(5) {
        *k.offset(5)
    } else {
        *k.offset(1)
    };
    let maxi_11: i32 = if *k.offset(1) >= *k.offset(5) {
        *v.offset(1)
    } else {
        *v.offset(5)
    };
    let mini_11: i32 = if *k.offset(1) >= *k.offset(5) {
        *v.offset(5)
    } else {
        *v.offset(1)
    };
    *k.offset(1) = maxf_11;
    *k.offset(5) = minf_11;
    *v.offset(1) = maxi_11 as i32;
    *v.offset(5) = mini_11 as i32;
    let maxf_12: f32 = if *k.offset(2) >= *k.offset(6) {
        *k.offset(2)
    } else {
        *k.offset(6)
    };
    let minf_12: f32 = if *k.offset(2) >= *k.offset(6) {
        *k.offset(6)
    } else {
        *k.offset(2)
    };
    let maxi_12: i32 = if *k.offset(2) >= *k.offset(6) {
        *v.offset(2)
    } else {
        *v.offset(6)
    };
    let mini_12: i32 = if *k.offset(2) >= *k.offset(6) {
        *v.offset(6)
    } else {
        *v.offset(2)
    };
    *k.offset(2) = maxf_12;
    *k.offset(6) = minf_12;
    *v.offset(2) = maxi_12 as i32;
    *v.offset(6) = mini_12 as i32;
    let maxf_13: f32 = if *k.offset(1) >= *k.offset(4) {
        *k.offset(1)
    } else {
        *k.offset(4)
    };
    let minf_13: f32 = if *k.offset(1) >= *k.offset(4) {
        *k.offset(4)
    } else {
        *k.offset(1)
    };
    let maxi_13: i32 = if *k.offset(1) >= *k.offset(4) {
        *v.offset(1)
    } else {
        *v.offset(4)
    };
    let mini_13: i32 = if *k.offset(1) >= *k.offset(4) {
        *v.offset(4)
    } else {
        *v.offset(1)
    };
    *k.offset(1) = maxf_13;
    *k.offset(4) = minf_13;
    *v.offset(1) = maxi_13 as i32;
    *v.offset(4) = mini_13 as i32;
    let maxf_14: f32 = if *k.offset(3) >= *k.offset(6) {
        *k.offset(3)
    } else {
        *k.offset(6)
    };
    let minf_14: f32 = if *k.offset(3) >= *k.offset(6) {
        *k.offset(6)
    } else {
        *k.offset(3)
    };
    let maxi_14: i32 = if *k.offset(3) >= *k.offset(6) {
        *v.offset(3)
    } else {
        *v.offset(6)
    };
    let mini_14: i32 = if *k.offset(3) >= *k.offset(6) {
        *v.offset(6)
    } else {
        *v.offset(3)
    };
    *k.offset(3) = maxf_14;
    *k.offset(6) = minf_14;
    *v.offset(3) = maxi_14 as i32;
    *v.offset(6) = mini_14 as i32;
    let maxf_15: f32 = if *k.offset(2) >= *k.offset(4) {
        *k.offset(2)
    } else {
        *k.offset(4)
    };
    let minf_15: f32 = if *k.offset(2) >= *k.offset(4) {
        *k.offset(4)
    } else {
        *k.offset(2)
    };
    let maxi_15: i32 = if *k.offset(2) >= *k.offset(4) {
        *v.offset(2)
    } else {
        *v.offset(4)
    };
    let mini_15: i32 = if *k.offset(2) >= *k.offset(4) {
        *v.offset(4)
    } else {
        *v.offset(2)
    };
    *k.offset(2) = maxf_15;
    *k.offset(4) = minf_15;
    *v.offset(2) = maxi_15 as i32;
    *v.offset(4) = mini_15 as i32;
    let maxf_16: f32 = if *k.offset(3) >= *k.offset(5) {
        *k.offset(3)
    } else {
        *k.offset(5)
    };
    let minf_16: f32 = if *k.offset(3) >= *k.offset(5) {
        *k.offset(5)
    } else {
        *k.offset(3)
    };
    let maxi_16: i32 = if *k.offset(3) >= *k.offset(5) {
        *v.offset(3)
    } else {
        *v.offset(5)
    };
    let mini_16: i32 = if *k.offset(3) >= *k.offset(5) {
        *v.offset(5)
    } else {
        *v.offset(3)
    };
    *k.offset(3) = maxf_16;
    *k.offset(5) = minf_16;
    *v.offset(3) = maxi_16 as i32;
    *v.offset(5) = mini_16 as i32;
    let maxf_17: f32 = if *k.offset(3) >= *k.offset(4) {
        *k.offset(3)
    } else {
        *k.offset(4)
    };
    let minf_17: f32 = if *k.offset(3) >= *k.offset(4) {
        *k.offset(4)
    } else {
        *k.offset(3)
    };
    let maxi_17: i32 = if *k.offset(3) >= *k.offset(4) {
        *v.offset(3)
    } else {
        *v.offset(4)
    };
    let mini_17: i32 = if *k.offset(3) >= *k.offset(4) {
        *v.offset(4)
    } else {
        *v.offset(3)
    };
    *k.offset(3) = maxf_17;
    *k.offset(4) = minf_17;
    *v.offset(3) = maxi_17 as i32;
    *v.offset(4) = mini_17 as i32;
}
static av1_tx_type_nn_weights_4x4_hor_layer0: [f32; 32] = [
    -1.64947f32,
    -1.54497f32,
    -1.62832f32,
    -0.17774f32,
    -2.89498f32,
    -0.72498f32,
    0.72036f32,
    0.17996f32,
    1.20000f32,
    -0.27654f32,
    0.77396f32,
    1.21684f32,
    -1.75909f32,
    -0.51272f32,
    -1.25923f32,
    0.35005f32,
    -0.04257f32,
    -0.23389f32,
    -0.41841f32,
    -0.08229f32,
    0.09503f32,
    2.73144f32,
    -0.16875f32,
    -0.23482f32,
    0.02194f32,
    -0.26427f32,
    0.28049f32,
    0.21260f32,
    1.35792f32,
    0.27733f32,
    0.88660f32,
    -0.68304f32,
];
static av1_tx_type_nn_bias_4x4_hor_layer0: [f32; 8] = [
    1.38742f32,
    0.59540f32,
    -1.37622f32,
    1.92114f32,
    0.00000f32,
    -0.38998f32,
    -0.32726f32,
    -0.15650f32,
];
static av1_tx_type_nn_weights_4x4_hor_layer1: [f32; 32] = [
    1.65254f32,
    1.00915f32,
    -0.89318f32,
    -2.05142f32,
    -0.23235f32,
    0.96781f32,
    -0.37145f32,
    -0.21056f32,
    1.13891f32,
    0.38675f32,
    0.87739f32,
    -1.42697f32,
    0.48015f32,
    0.61883f32,
    -0.03979f32,
    0.11487f32,
    0.48042f32,
    0.45200f32,
    -0.23242f32,
    0.75166f32,
    0.55458f32,
    0.39452f32,
    -0.35285f32,
    1.59120f32,
    -1.49221f32,
    -0.48349f32,
    -0.64692f32,
    1.49297f32,
    -0.26782f32,
    -0.65416f32,
    -0.10648f32,
    0.05568f32,
];
static av1_tx_type_nn_bias_4x4_hor_layer1: [f32; 4] =
    [4.07177f32, 3.26961f32, 0.58083f32, 1.21199f32];
static mut av1_tx_type_nnconfig_4x4_hor: NN_CONFIG = {
    let init = NN_CONFIG {
        num_inputs: 4,
        num_outputs: 4,
        num_hidden_layers: 1,
        num_hidden_nodes: [8, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        weights: [
            core::ptr::addr_of!(av1_tx_type_nn_weights_4x4_hor_layer0).cast::<f32>(),
            core::ptr::addr_of!(av1_tx_type_nn_weights_4x4_hor_layer1).cast::<f32>(),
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
            core::ptr::addr_of!(av1_tx_type_nn_bias_4x4_hor_layer0).cast::<f32>(),
            core::ptr::addr_of!(av1_tx_type_nn_bias_4x4_hor_layer1).cast::<f32>(),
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
static av1_tx_type_nn_weights_4x4_ver_layer0: [f32; 32] = [
    -0.02032f32,
    2.61610f32,
    0.02098f32,
    -0.30217f32,
    0.12637f32,
    0.11017f32,
    -3.01996f32,
    0.35144f32,
    1.93776f32,
    -0.20463f32,
    1.64102f32,
    -1.41986f32,
    -3.66717f32,
    -0.51655f32,
    0.43910f32,
    0.37778f32,
    -1.02634f32,
    0.85337f32,
    -0.69753f32,
    1.00206f32,
    2.11784f32,
    1.89427f32,
    1.92919f32,
    0.43201f32,
    -1.67358f32,
    -1.67035f32,
    -1.54623f32,
    0.16714f32,
    -0.06589f32,
    -0.28142f32,
    -0.33118f32,
    1.72227f32,
];
static av1_tx_type_nn_bias_4x4_ver_layer0: [f32; 8] = [
    -0.33685f32,
    0.22025f32,
    0.28140f32,
    0.56138f32,
    0.93489f32,
    -1.77048f32,
    1.34989f32,
    -0.93747f32,
];
static av1_tx_type_nn_weights_4x4_ver_layer1: [f32; 32] = [
    -1.39506f32,
    -1.06271f32,
    -1.10886f32,
    -1.69719f32,
    0.19699f32,
    -2.39850f32,
    -1.26457f32,
    0.75328f32,
    -1.26005f32,
    -0.82738f32,
    -0.12015f32,
    -1.02702f32,
    1.40828f32,
    -2.37739f32,
    -0.65639f32,
    -0.71992f32,
    -0.90453f32,
    -1.12510f32,
    -2.41362f32,
    -1.16061f32,
    -1.85577f32,
    -0.99165f32,
    -1.91366f32,
    0.16785f32,
    0.34776f32,
    0.58154f32,
    -0.18217f32,
    -0.29257f32,
    -0.86315f32,
    -0.53336f32,
    0.30320f32,
    -1.32331f32,
];
static av1_tx_type_nn_bias_4x4_ver_layer1: [f32; 4] =
    [-1.31519f32, -3.26321f32, 1.71794f32, -1.90778f32];
static mut av1_tx_type_nnconfig_4x4_ver: NN_CONFIG = {
    let init = NN_CONFIG {
        num_inputs: 4,
        num_outputs: 4,
        num_hidden_layers: 1,
        num_hidden_nodes: [8, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        weights: [
            core::ptr::addr_of!(av1_tx_type_nn_weights_4x4_ver_layer0).cast::<f32>(),
            core::ptr::addr_of!(av1_tx_type_nn_weights_4x4_ver_layer1).cast::<f32>(),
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
            core::ptr::addr_of!(av1_tx_type_nn_bias_4x4_ver_layer0).cast::<f32>(),
            core::ptr::addr_of!(av1_tx_type_nn_bias_4x4_ver_layer1).cast::<f32>(),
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
static av1_tx_type_nn_weights_4x8_hor_layer0: [f32; 32] = [
    0.00218f32,
    -0.41880f32,
    -0.61215f32,
    -0.92588f32,
    0.54291f32,
    -0.10898f32,
    0.70691f32,
    0.46819f32,
    -1.61598f32,
    -0.08834f32,
    -0.96839f32,
    1.18489f32,
    -0.45171f32,
    -0.65445f32,
    -0.32179f32,
    -0.10399f32,
    1.04379f32,
    0.91895f32,
    0.85589f32,
    0.08267f32,
    1.35388f32,
    -2.03096f32,
    0.08168f32,
    -0.06372f32,
    -0.26732f32,
    -0.48262f32,
    -0.08682f32,
    2.44071f32,
    -1.35896f32,
    -1.17121f32,
    1.68866f32,
    0.10357f32,
];
static av1_tx_type_nn_bias_4x8_hor_layer0: [f32; 8] = [
    2.93391f32,
    0.66831f32,
    -0.21419f32,
    0.00000f32,
    -0.72878f32,
    0.15127f32,
    -1.46755f32,
    0.16658f32,
];
static av1_tx_type_nn_weights_4x8_hor_layer1: [f32; 32] = [
    -1.52077f32,
    -1.06243f32,
    0.35319f32,
    -0.49207f32,
    0.54524f32,
    0.44271f32,
    1.37117f32,
    -0.38957f32,
    -1.28889f32,
    -0.57133f32,
    0.04658f32,
    0.62278f32,
    0.37984f32,
    0.33247f32,
    1.65547f32,
    -0.56806f32,
    -1.38645f32,
    -0.76258f32,
    0.67926f32,
    0.08783f32,
    -0.01443f32,
    0.34950f32,
    1.45812f32,
    -0.51332f32,
    -1.41331f32,
    -0.16453f32,
    0.05755f32,
    0.31405f32,
    -0.50191f32,
    0.18219f32,
    1.83664f32,
    -0.75276f32,
];
static av1_tx_type_nn_bias_4x8_hor_layer1: [f32; 4] =
    [-1.17455f32, -2.26089f32, -1.79863f32, -2.26333f32];
static mut av1_tx_type_nnconfig_4x8_hor: NN_CONFIG = {
    let init = NN_CONFIG {
        num_inputs: 4,
        num_outputs: 4,
        num_hidden_layers: 1,
        num_hidden_nodes: [8, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        weights: [
            core::ptr::addr_of!(av1_tx_type_nn_weights_4x8_hor_layer0).cast::<f32>(),
            core::ptr::addr_of!(av1_tx_type_nn_weights_4x8_hor_layer1).cast::<f32>(),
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
            core::ptr::addr_of!(av1_tx_type_nn_bias_4x8_hor_layer0).cast::<f32>(),
            core::ptr::addr_of!(av1_tx_type_nn_bias_4x8_hor_layer1).cast::<f32>(),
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
static av1_tx_type_nn_weights_4x8_ver_layer0: [f32; 128] = [
    -0.00952f32,
    -0.98858f32,
    -0.93181f32,
    1.39594f32,
    0.96559f32,
    0.18162f32,
    -0.76064f32,
    -0.06066f32,
    0.07907f32,
    -0.09365f32,
    -0.21313f32,
    -0.02187f32,
    -2.61707f32,
    -2.68702f32,
    -0.10982f32,
    0.18559f32,
    1.17049f32,
    1.11387f32,
    1.12697f32,
    1.05804f32,
    1.12764f32,
    1.06318f32,
    1.12052f32,
    0.17406f32,
    1.83157f32,
    0.19362f32,
    0.46910f32,
    0.39608f32,
    0.33342f32,
    0.40083f32,
    0.27645f32,
    1.06864f32,
    -4.06645f32,
    -0.38775f32,
    -0.11070f32,
    0.03781f32,
    -0.09141f32,
    0.06185f32,
    -0.04852f32,
    0.20163f32,
    0.16784f32,
    0.16641f32,
    -0.50941f32,
    -0.61087f32,
    2.07008f32,
    -0.82381f32,
    -0.85558f32,
    0.05528f32,
    -0.10535f32,
    -2.81150f32,
    0.67038f32,
    0.43643f32,
    0.49062f32,
    -0.04465f32,
    0.90438f32,
    0.00977f32,
    0.46272f32,
    1.59751f32,
    0.95234f32,
    0.35086f32,
    0.85624f32,
    0.73149f32,
    1.67779f32,
    -2.21511f32,
    -1.24746f32,
    -1.09014f32,
    -0.92441f32,
    -1.22591f32,
    -1.06961f32,
    -0.95897f32,
    -1.24956f32,
    0.73797f32,
    1.23275f32,
    -0.60064f32,
    -0.07851f32,
    0.14397f32,
    0.22110f32,
    -0.04422f32,
    0.14350f32,
    0.75926f32,
    0.35032f32,
    0.48104f32,
    2.81408f32,
    0.34662f32,
    0.42090f32,
    0.35521f32,
    -1.36804f32,
    -0.14974f32,
    -0.47696f32,
    -0.07892f32,
    0.36910f32,
    0.32299f32,
    0.23916f32,
    0.06032f32,
    -0.17844f32,
    -0.17558f32,
    -1.42746f32,
    -0.55828f32,
    -1.00418f32,
    -0.64823f32,
    -0.73654f32,
    -0.85197f32,
    -1.50989f32,
    1.69385f32,
    -0.04973f32,
    -0.09273f32,
    1.04249f32,
    0.79235f32,
    1.13229f32,
    0.99617f32,
    0.03851f32,
    0.56334f32,
    0.90795f32,
    1.08296f32,
    0.58519f32,
    1.74765f32,
    0.63971f32,
    1.35951f32,
    0.07803f32,
    -0.05127f32,
    0.26514f32,
    -0.84629f32,
    -0.66343f32,
    -2.10630f32,
    0.11017f32,
    2.18528f32,
    -0.21958f32,
    0.05970f32,
];
static av1_tx_type_nn_bias_4x8_ver_layer0: [f32; 16] = [
    0.04205f32,
    0.22260f32,
    -1.03870f32,
    -1.19568f32,
    0.44283f32,
    0.01143f32,
    0.00235f32,
    4.26772f32,
    0.44364f32,
    -0.33199f32,
    -0.39076f32,
    -0.35129f32,
    0.08288f32,
    0.18195f32,
    -0.79890f32,
    0.10047f32,
];
static av1_tx_type_nn_weights_4x8_ver_layer1: [f32; 64] = [
    -0.38193f32,
    -0.12095f32,
    1.57802f32,
    0.34932f32,
    -0.47333f32,
    -0.12304f32,
    -0.01736f32,
    -2.52445f32,
    0.18983f32,
    -0.64707f32,
    -0.60889f32,
    -0.53750f32,
    0.91666f32,
    -0.62823f32,
    -0.13377f32,
    -0.43594f32,
    -0.38618f32,
    -0.01328f32,
    0.97457f32,
    1.48589f32,
    -1.03238f32,
    -0.33459f32,
    -0.35108f32,
    -2.42417f32,
    0.60229f32,
    0.06824f32,
    -0.75495f32,
    0.26902f32,
    0.65311f32,
    -0.23887f32,
    -0.44604f32,
    -0.55800f32,
    -0.33842f32,
    0.04259f32,
    -0.59589f32,
    0.49738f32,
    -0.62301f32,
    -0.30896f32,
    -0.29602f32,
    -2.57052f32,
    2.00943f32,
    -0.66490f32,
    -0.76312f32,
    0.28256f32,
    1.06311f32,
    -0.38364f32,
    -0.63508f32,
    -0.57609f32,
    -0.88765f32,
    -1.04403f32,
    -0.46531f32,
    0.34084f32,
    -1.20498f32,
    -0.68352f32,
    -0.72251f32,
    -2.63242f32,
    -0.68736f32,
    -0.37904f32,
    -1.32371f32,
    0.47288f32,
    1.51904f32,
    0.78372f32,
    -1.01830f32,
    -1.01848f32,
];
static av1_tx_type_nn_bias_4x8_ver_layer1: [f32; 4] =
    [-1.45955f32, -2.08949f32, -1.24813f32, -1.55368f32];
static mut av1_tx_type_nnconfig_4x8_ver: NN_CONFIG = {
    let init = NN_CONFIG {
        num_inputs: 8,
        num_outputs: 4,
        num_hidden_layers: 1,
        num_hidden_nodes: [16, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        weights: [
            core::ptr::addr_of!(av1_tx_type_nn_weights_4x8_ver_layer0).cast::<f32>(),
            core::ptr::addr_of!(av1_tx_type_nn_weights_4x8_ver_layer1).cast::<f32>(),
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
            core::ptr::addr_of!(av1_tx_type_nn_bias_4x8_ver_layer0).cast::<f32>(),
            core::ptr::addr_of!(av1_tx_type_nn_bias_4x8_ver_layer1).cast::<f32>(),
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
static av1_tx_type_nn_weights_8x4_hor_layer0: [f32; 128] = [
    -0.22492f32,
    0.13341f32,
    -4.03243f32,
    -0.64015f32,
    0.02783f32,
    0.60466f32,
    -0.13335f32,
    0.16828f32,
    0.12336f32,
    0.52904f32,
    1.18455f32,
    -0.32425f32,
    0.13052f32,
    0.93810f32,
    -3.71165f32,
    0.02990f32,
    -4.63558f32,
    0.05666f32,
    0.03524f32,
    -0.07449f32,
    -0.44006f32,
    -0.33215f32,
    -0.33713f32,
    0.08097f32,
    0.60873f32,
    0.29582f32,
    0.21696f32,
    -0.78729f32,
    -0.16757f32,
    -0.26567f32,
    -0.00720f32,
    -1.11226f32,
    1.58189f32,
    1.58463f32,
    1.48536f32,
    1.54374f32,
    1.60069f32,
    1.46125f32,
    1.53932f32,
    0.05974f32,
    -1.82192f32,
    0.47043f32,
    0.38090f32,
    0.20833f32,
    -0.05637f32,
    0.05183f32,
    0.01323f32,
    -0.25662f32,
    0.78634f32,
    -0.55069f32,
    -0.02975f32,
    -1.29294f32,
    -0.77192f32,
    -2.34299f32,
    -1.28074f32,
    0.77894f32,
    -1.69740f32,
    -1.66032f32,
    -1.44323f32,
    -1.55063f32,
    -1.50845f32,
    -1.23690f32,
    -1.80663f32,
    0.75079f32,
    2.32551f32,
    0.05878f32,
    0.80438f32,
    0.88584f32,
    0.69153f32,
    0.89060f32,
    0.73660f32,
    0.87259f32,
    -0.00745f32,
    -1.30044f32,
    -0.59430f32,
    2.07270f32,
    1.03307f32,
    -0.84697f32,
    -1.19393f32,
    0.17549f32,
    -0.24978f32,
    -3.67234f32,
    0.20781f32,
    -0.53946f32,
    -0.05068f32,
    0.88274f32,
    1.30371f32,
    0.10288f32,
    0.07585f32,
    0.12259f32,
    -0.30815f32,
    0.25437f32,
    -2.82096f32,
    -2.69482f32,
    0.02370f32,
    0.12500f32,
    -0.21019f32,
    -0.49220f32,
    0.03638f32,
    -0.29795f32,
    0.28645f32,
    -0.48432f32,
    -0.38584f32,
    -0.32148f32,
    -0.47197f32,
    0.32437f32,
    0.32528f32,
    -0.19437f32,
    0.30383f32,
    -0.31879f32,
    0.26359f32,
    -0.12164f32,
    -0.43647f32,
    -0.08288f32,
    -0.33438f32,
    -0.63608f32,
    -0.46647f32,
    -0.46574f32,
    0.47806f32,
    -0.49012f32,
    -1.51234f32,
    -1.13502f32,
    -1.20470f32,
    -1.02913f32,
    -1.09182f32,
    -0.93921f32,
    -1.85523f32,
    0.92532f32,
];
static av1_tx_type_nn_bias_8x4_hor_layer0: [f32; 16] = [
    0.36631f32,
    0.02901f32,
    0.64305f32,
    1.53074f32,
    -1.40229f32,
    0.03852f32,
    -0.05043f32,
    0.89632f32,
    -1.23312f32,
    0.07036f32,
    0.17070f32,
    0.56250f32,
    -0.28958f32,
    -0.32869f32,
    -0.01704f32,
    0.68171f32,
];
static av1_tx_type_nn_weights_8x4_hor_layer1: [f32; 64] = [
    -0.49441f32,
    -0.31960f32,
    -0.84946f32,
    -0.85800f32,
    -2.37767f32,
    0.81373f32,
    -0.73172f32,
    -0.69337f32,
    0.88807f32,
    -0.49242f32,
    -0.44717f32,
    -0.11436f32,
    0.09978f32,
    0.15393f32,
    0.17083f32,
    1.44850f32,
    -0.20582f32,
    -0.04906f32,
    0.42990f32,
    -0.61939f32,
    -1.09692f32,
    -1.14885f32,
    -1.36879f32,
    -1.30828f32,
    -0.59558f32,
    -0.30903f32,
    -0.08906f32,
    0.06953f32,
    0.15383f32,
    -0.04193f32,
    -0.54858f32,
    1.82676f32,
    -0.22411f32,
    0.05264f32,
    -0.45848f32,
    -0.72985f32,
    0.87553f32,
    0.04116f32,
    -1.29774f32,
    -2.63018f32,
    1.09089f32,
    -0.36048f32,
    -0.16725f32,
    0.11627f32,
    0.49918f32,
    0.07539f32,
    0.00763f32,
    0.73706f32,
    0.87800f32,
    0.57049f32,
    0.60969f32,
    1.02779f32,
    1.53339f32,
    -0.35915f32,
    0.06410f32,
    1.44582f32,
    0.09698f32,
    0.71888f32,
    0.60594f32,
    0.84103f32,
    -0.50440f32,
    -0.38825f32,
    0.15626f32,
    -1.10654f32,
];
static av1_tx_type_nn_bias_8x4_hor_layer1: [f32; 4] =
    [-0.92861f32, -1.45151f32, -1.33588f32, -4.33853f32];
static mut av1_tx_type_nnconfig_8x4_hor: NN_CONFIG = {
    let init = NN_CONFIG {
        num_inputs: 8,
        num_outputs: 4,
        num_hidden_layers: 1,
        num_hidden_nodes: [16, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        weights: [
            core::ptr::addr_of!(av1_tx_type_nn_weights_8x4_hor_layer0).cast::<f32>(),
            core::ptr::addr_of!(av1_tx_type_nn_weights_8x4_hor_layer1).cast::<f32>(),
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
            core::ptr::addr_of!(av1_tx_type_nn_bias_8x4_hor_layer0).cast::<f32>(),
            core::ptr::addr_of!(av1_tx_type_nn_bias_8x4_hor_layer1).cast::<f32>(),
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
static av1_tx_type_nn_weights_8x4_ver_layer0: [f32; 32] = [
    -1.10946f32,
    1.86574f32,
    -1.59343f32,
    0.27018f32,
    -1.70676f32,
    -0.73982f32,
    -0.19021f32,
    -1.94208f32,
    -2.29759f32,
    -1.44402f32,
    0.28700f32,
    -1.18340f32,
    -1.50158f32,
    -0.44175f32,
    -1.36831f32,
    1.00374f32,
    2.59312f32,
    0.50291f32,
    -0.71042f32,
    -0.12238f32,
    -0.15901f32,
    -0.22807f32,
    -0.67376f32,
    -0.30215f32,
    0.54407f32,
    -0.45538f32,
    1.18262f32,
    2.28687f32,
    1.66212f32,
    1.70826f32,
    1.55182f32,
    0.12230f32,
];
static av1_tx_type_nn_bias_8x4_ver_layer0: [f32; 8] = [
    0.10943f32,
    2.09789f32,
    2.16578f32,
    0.15766f32,
    -0.42461f32,
    0.00000f32,
    1.22090f32,
    -1.28717f32,
];
static av1_tx_type_nn_weights_8x4_ver_layer1: [f32; 32] = [
    1.20426f32,
    -1.23237f32,
    2.41053f32,
    -0.72488f32,
    1.25249f32,
    0.18018f32,
    -0.09586f32,
    2.17901f32,
    0.15364f32,
    1.21535f32,
    -0.38263f32,
    -0.74309f32,
    0.50551f32,
    -0.54208f32,
    0.59139f32,
    1.16095f32,
    0.55919f32,
    -0.60183f32,
    1.18949f32,
    1.60787f32,
    0.54002f32,
    -0.10712f32,
    -0.16153f32,
    0.16207f32,
    -0.32338f32,
    2.68712f32,
    -2.83483f32,
    -0.27086f32,
    -1.15005f32,
    -0.39311f32,
    1.51236f32,
    -1.68973f32,
];
static av1_tx_type_nn_bias_8x4_ver_layer1: [f32; 4] =
    [1.81013f32, 1.10517f32, 2.90059f32, 0.95391f32];
static mut av1_tx_type_nnconfig_8x4_ver: NN_CONFIG = {
    let init = NN_CONFIG {
        num_inputs: 4,
        num_outputs: 4,
        num_hidden_layers: 1,
        num_hidden_nodes: [8, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        weights: [
            core::ptr::addr_of!(av1_tx_type_nn_weights_8x4_ver_layer0).cast::<f32>(),
            core::ptr::addr_of!(av1_tx_type_nn_weights_8x4_ver_layer1).cast::<f32>(),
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
            core::ptr::addr_of!(av1_tx_type_nn_bias_8x4_ver_layer0).cast::<f32>(),
            core::ptr::addr_of!(av1_tx_type_nn_bias_8x4_ver_layer1).cast::<f32>(),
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
static av1_tx_type_nn_weights_8x8_hor_layer0: [f32; 128] = [
    -0.85529f32,
    0.37619f32,
    0.12754f32,
    0.08622f32,
    0.45278f32,
    0.54929f32,
    1.60651f32,
    -0.62654f32,
    -0.54929f32,
    -0.10131f32,
    -0.17569f32,
    0.13948f32,
    0.31695f32,
    -0.05616f32,
    0.20483f32,
    -0.36448f32,
    2.27203f32,
    -0.33087f32,
    0.47679f32,
    0.86888f32,
    0.39370f32,
    0.46239f32,
    0.01113f32,
    1.50327f32,
    -1.48226f32,
    -1.69621f32,
    -1.49777f32,
    -1.38885f32,
    -1.37753f32,
    -1.22681f32,
    -1.70576f32,
    0.51329f32,
    -1.65662f32,
    1.74197f32,
    -0.13579f32,
    -0.13133f32,
    -0.58396f32,
    -0.55510f32,
    -1.10709f32,
    -2.34975f32,
    0.22445f32,
    -0.56491f32,
    -0.83432f32,
    0.13492f32,
    1.32147f32,
    2.85285f32,
    0.13819f32,
    0.03792f32,
    -1.30792f32,
    0.04155f32,
    -0.70644f32,
    -0.43430f32,
    -0.16212f32,
    -0.86945f32,
    -1.16976f32,
    1.68339f32,
    0.29540f32,
    0.01137f32,
    -0.25335f32,
    -0.16856f32,
    0.12028f32,
    0.05207f32,
    0.39357f32,
    -0.01545f32,
    -0.21980f32,
    -1.94091f32,
    -1.01315f32,
    -0.68270f32,
    -0.40590f32,
    -0.67111f32,
    2.08283f32,
    0.19291f32,
    -4.81426f32,
    -0.65044f32,
    -0.24598f32,
    0.06371f32,
    -0.10272f32,
    -0.14502f32,
    -0.06821f32,
    0.45202f32,
    0.21091f32,
    -0.80864f32,
    0.39255f32,
    1.79189f32,
    1.80453f32,
    1.10484f32,
    1.17608f32,
    0.96901f32,
    -0.35871f32,
    -0.94311f32,
    0.63147f32,
    2.95157f32,
    0.45917f32,
    -0.42849f32,
    -0.55643f32,
    -0.06097f32,
    3.49299f32,
    -0.50972f32,
    0.11075f32,
    -0.08405f32,
    -0.09274f32,
    -0.22694f32,
    -0.42426f32,
    0.48632f32,
    -1.61074f32,
    1.82998f32,
    0.37623f32,
    -1.20330f32,
    -0.01142f32,
    -1.33307f32,
    -0.27492f32,
    -2.23621f32,
    1.38846f32,
    1.42085f32,
    1.42568f32,
    1.36152f32,
    1.46910f32,
    1.27473f32,
    1.34752f32,
    0.12753f32,
    -1.08197f32,
    -1.08280f32,
    -0.79489f32,
    -1.12338f32,
    -1.06795f32,
    -0.87857f32,
    -0.99892f32,
    1.09823f32,
];
static av1_tx_type_nn_bias_8x8_hor_layer0: [f32; 16] = [
    -0.49232f32,
    -0.29685f32,
    -1.44020f32,
    1.10940f32,
    1.16452f32,
    -0.34862f32,
    -0.38761f32,
    -0.36243f32,
    0.21776f32,
    0.28234f32,
    2.34269f32,
    -0.04104f32,
    -0.26319f32,
    2.65579f32,
    -1.30137f32,
    -0.01487f32,
];
static av1_tx_type_nn_weights_8x8_hor_layer1: [f32; 64] = [
    -0.38058f32,
    -0.41295f32,
    -1.26884f32,
    -0.75560f32,
    -1.57450f32,
    0.56072f32,
    -1.42322f32,
    -0.29106f32,
    0.07228f32,
    0.04391f32,
    1.61388f32,
    -0.03055f32,
    0.81637f32,
    2.06045f32,
    0.27119f32,
    -0.48328f32,
    -0.45528f32,
    -0.60534f32,
    -1.61209f32,
    -0.78157f32,
    -1.65034f32,
    0.60958f32,
    -1.30523f32,
    0.25143f32,
    0.11398f32,
    0.37860f32,
    1.54829f32,
    0.02309f32,
    0.67288f32,
    2.11447f32,
    0.44845f32,
    -0.70406f32,
    -0.67897f32,
    -0.38759f32,
    -1.30383f32,
    -1.22646f32,
    -1.54571f32,
    0.60552f32,
    -1.52565f32,
    0.11469f32,
    0.17344f32,
    0.08622f32,
    1.57906f32,
    -0.00909f32,
    0.81634f32,
    2.04909f32,
    1.26466f32,
    -1.45741f32,
    -0.75229f32,
    0.06200f32,
    -1.05835f32,
    -0.66257f32,
    -1.73766f32,
    0.99923f32,
    -1.87082f32,
    0.14580f32,
    0.49525f32,
    0.46839f32,
    1.32203f32,
    0.33923f32,
    0.97001f32,
    2.38584f32,
    1.58811f32,
    0.06161f32,
];
static av1_tx_type_nn_bias_8x8_hor_layer1: [f32; 4] =
    [1.70385f32, 1.82373f32, 1.78496f32, 1.80826f32];
static mut av1_tx_type_nnconfig_8x8_hor: NN_CONFIG = {
    let init = NN_CONFIG {
        num_inputs: 8,
        num_outputs: 4,
        num_hidden_layers: 1,
        num_hidden_nodes: [16, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        weights: [
            core::ptr::addr_of!(av1_tx_type_nn_weights_8x8_hor_layer0).cast::<f32>(),
            core::ptr::addr_of!(av1_tx_type_nn_weights_8x8_hor_layer1).cast::<f32>(),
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
            core::ptr::addr_of!(av1_tx_type_nn_bias_8x8_hor_layer0).cast::<f32>(),
            core::ptr::addr_of!(av1_tx_type_nn_bias_8x8_hor_layer1).cast::<f32>(),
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
static av1_tx_type_nn_weights_8x8_ver_layer0: [f32; 128] = [
    -0.67016f32,
    -1.72366f32,
    -1.86576f32,
    -1.50962f32,
    -1.70419f32,
    -1.73964f32,
    -1.84615f32,
    2.09681f32,
    -0.05081f32,
    -0.61030f32,
    2.02541f32,
    0.60222f32,
    0.99936f32,
    2.02114f32,
    -0.53893f32,
    -0.23757f32,
    0.73566f32,
    0.25443f32,
    0.00132f32,
    -0.74036f32,
    -0.75351f32,
    -0.76964f32,
    -1.71007f32,
    -0.15770f32,
    1.60982f32,
    2.17638f32,
    0.90681f32,
    0.64973f32,
    0.85914f32,
    0.58786f32,
    -1.46228f32,
    0.05187f32,
    1.18804f32,
    0.30850f32,
    0.29512f32,
    0.40526f32,
    0.37635f32,
    0.32311f32,
    0.37471f32,
    1.12346f32,
    3.41856f32,
    -0.36653f32,
    0.42537f32,
    -0.19240f32,
    0.00155f32,
    0.30826f32,
    -0.02116f32,
    -0.53435f32,
    -0.34829f32,
    -0.52466f32,
    -0.11521f32,
    -0.29163f32,
    -2.05689f32,
    -2.87372f32,
    -0.62626f32,
    0.09585f32,
    -0.75257f32,
    0.10057f32,
    1.43474f32,
    0.89450f32,
    0.75900f32,
    1.11147f32,
    1.00558f32,
    0.25886f32,
    2.22095f32,
    -0.17926f32,
    0.57161f32,
    0.39546f32,
    0.47846f32,
    0.40452f32,
    0.54298f32,
    0.45814f32,
    -3.62788f32,
    -3.02374f32,
    0.03716f32,
    -0.13937f32,
    -0.09415f32,
    -0.12463f32,
    0.05682f32,
    0.03672f32,
    1.20746f32,
    1.25003f32,
    1.27071f32,
    1.31883f32,
    1.27473f32,
    1.34943f32,
    1.23158f32,
    0.09039f32,
    0.19388f32,
    0.63420f32,
    2.79612f32,
    0.93803f32,
    -0.11323f32,
    -0.02027f32,
    0.41286f32,
    -0.05979f32,
    -3.80705f32,
    -0.52451f32,
    -0.77098f32,
    -0.68132f32,
    -0.65559f32,
    -0.60975f32,
    -1.26165f32,
    0.25582f32,
    0.05346f32,
    0.61403f32,
    0.32140f32,
    -2.39831f32,
    -1.42355f32,
    1.30541f32,
    1.02361f32,
    0.12930f32,
    -1.61469f32,
    -0.77036f32,
    -0.59144f32,
    1.27769f32,
    1.52068f32,
    0.82137f32,
    1.83159f32,
    -0.66626f32,
    -0.69806f32,
    -1.00564f32,
    -0.85995f32,
    -0.90889f32,
    -0.84412f32,
    -0.85712f32,
    -1.29848f32,
    0.39308f32,
];
static av1_tx_type_nn_bias_8x8_ver_layer0: [f32; 16] = [
    -0.14868f32,
    -0.48343f32,
    3.94416f32,
    -0.78037f32,
    -1.33789f32,
    -0.60611f32,
    0.51793f32,
    0.44030f32,
    -0.71563f32,
    0.22561f32,
    -1.19083f32,
    -0.46149f32,
    0.83015f32,
    0.06024f32,
    1.17180f32,
    0.65122f32,
];
static av1_tx_type_nn_weights_8x8_ver_layer1: [f32; 64] = [
    -1.42711f32,
    -0.21683f32,
    2.12061f32,
    0.20489f32,
    -0.50228f32,
    -0.24770f32,
    0.23391f32,
    1.03470f32,
    -0.44847f32,
    -0.63225f32,
    -0.21583f32,
    -0.06467f32,
    -0.21892f32,
    -0.07786f32,
    1.43322f32,
    0.00280f32,
    -1.53057f32,
    -0.18912f32,
    1.95333f32,
    0.31151f32,
    -2.07601f32,
    0.06776f32,
    0.25529f32,
    0.94800f32,
    -1.11453f32,
    -0.20594f32,
    -0.13281f32,
    0.01485f32,
    0.17650f32,
    -0.07955f32,
    1.43734f32,
    -0.23193f32,
    -2.06463f32,
    -0.21238f32,
    2.13707f32,
    0.30351f32,
    0.27594f32,
    -0.36245f32,
    0.19539f32,
    0.91045f32,
    -0.24068f32,
    -0.37616f32,
    0.88792f32,
    0.02947f32,
    -0.16903f32,
    -0.04932f32,
    1.51293f32,
    -0.95967f32,
    -1.62903f32,
    0.05326f32,
    2.30703f32,
    0.64445f32,
    -1.09464f32,
    -0.16623f32,
    1.00240f32,
    0.07548f32,
    -0.50406f32,
    0.63854f32,
    1.02340f32,
    0.49833f32,
    0.13671f32,
    0.26722f32,
    2.09516f32,
    -0.41305f32,
];
static av1_tx_type_nn_bias_8x8_ver_layer1: [f32; 4] =
    [2.14067f32, 2.76699f32, 2.04233f32, 1.34803f32];
static mut av1_tx_type_nnconfig_8x8_ver: NN_CONFIG = {
    let init = NN_CONFIG {
        num_inputs: 8,
        num_outputs: 4,
        num_hidden_layers: 1,
        num_hidden_nodes: [16, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        weights: [
            core::ptr::addr_of!(av1_tx_type_nn_weights_8x8_ver_layer0).cast::<f32>(),
            core::ptr::addr_of!(av1_tx_type_nn_weights_8x8_ver_layer1).cast::<f32>(),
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
            core::ptr::addr_of!(av1_tx_type_nn_bias_8x8_ver_layer0).cast::<f32>(),
            core::ptr::addr_of!(av1_tx_type_nn_bias_8x8_ver_layer1).cast::<f32>(),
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
static av1_tx_type_nn_weights_8x16_hor_layer0: [f32; 128] = [
    -1.61872f32,
    -1.58520f32,
    -1.41236f32,
    -1.53255f32,
    -1.59794f32,
    -1.25769f32,
    -1.90043f32,
    0.73431f32,
    1.10135f32,
    0.47054f32,
    0.43230f32,
    -0.43009f32,
    -0.09135f32,
    -0.07289f32,
    -0.38785f32,
    1.23775f32,
    -0.35312f32,
    0.73789f32,
    0.88864f32,
    0.75957f32,
    0.62579f32,
    0.46974f32,
    0.21851f32,
    1.63821f32,
    -2.27289f32,
    -0.68522f32,
    -0.69814f32,
    -0.84368f32,
    -0.91320f32,
    -0.63055f32,
    -1.03296f32,
    0.55778f32,
    -0.00071f32,
    1.27539f32,
    1.60068f32,
    1.40975f32,
    0.97372f32,
    0.92843f32,
    1.90853f32,
    0.12626f32,
    1.71953f32,
    1.41978f32,
    -0.12234f32,
    -1.27058f32,
    0.76207f32,
    0.02495f32,
    -0.67038f32,
    -0.05255f32,
    1.72923f32,
    1.47630f32,
    1.47058f32,
    1.47614f32,
    1.49354f32,
    1.66131f32,
    1.50801f32,
    0.17145f32,
    -2.30947f32,
    -2.10850f32,
    -1.25636f32,
    -0.24900f32,
    0.72602f32,
    1.26572f32,
    0.97865f32,
    -0.65466f32,
    1.31129f32,
    0.26916f32,
    0.12139f32,
    -0.12761f32,
    -0.39143f32,
    -0.28134f32,
    0.06584f32,
    2.24418f32,
    0.22516f32,
    0.05011f32,
    -0.01671f32,
    -0.29476f32,
    -0.40326f32,
    0.21138f32,
    -0.11573f32,
    -0.31154f32,
    -0.36828f32,
    0.03694f32,
    -0.07172f32,
    -0.63419f32,
    -3.14351f32,
    -1.23125f32,
    0.65311f32,
    -0.11406f32,
    1.97287f32,
    -0.10422f32,
    0.83896f32,
    0.85033f32,
    0.49724f32,
    0.80482f32,
    0.51454f32,
    1.06447f32,
    0.76693f32,
    0.72599f32,
    -0.78573f32,
    -0.53950f32,
    0.40894f32,
    0.00086f32,
    0.10784f32,
    -0.70498f32,
    1.16395f32,
    1.14597f32,
    1.13496f32,
    1.12177f32,
    1.02100f32,
    -1.37574f32,
    -2.97144f32,
    0.33899f32,
    0.42013f32,
    0.86327f32,
    2.31983f32,
    2.04008f32,
    0.95503f32,
    0.15081f32,
    0.11530f32,
    -0.02574f32,
    -4.77119f32,
    0.13257f32,
    -0.01704f32,
    -0.23087f32,
    -0.00825f32,
    0.07029f32,
    -0.28136f32,
    0.42556f32,
];
static av1_tx_type_nn_bias_8x16_hor_layer0: [f32; 16] = [
    0.93617f32,
    -0.24000f32,
    -1.26821f32,
    0.78780f32,
    0.13690f32,
    -0.21948f32,
    -1.45162f32,
    0.44584f32,
    -1.92582f32,
    -0.23169f32,
    0.56004f32,
    -1.19937f32,
    1.81560f32,
    -1.02643f32,
    -0.81690f32,
    0.08302f32,
];
static av1_tx_type_nn_weights_8x16_hor_layer1: [f32; 64] = [
    0.06696f32,
    -0.11538f32,
    -1.42029f32,
    0.32965f32,
    0.81046f32,
    0.01146f32,
    1.20945f32,
    -0.16899f32,
    0.53224f32,
    -0.40232f32,
    0.01786f32,
    -0.73242f32,
    1.29750f32,
    1.95185f32,
    0.70143f32,
    1.43287f32,
    0.76220f32,
    0.79937f32,
    -1.79011f32,
    -1.15178f32,
    0.42526f32,
    -0.67519f32,
    0.77267f32,
    -0.30697f32,
    2.46004f32,
    -0.49828f32,
    0.02875f32,
    1.09972f32,
    1.47662f32,
    0.61719f32,
    0.61417f32,
    -0.12363f32,
    2.53048f32,
    0.00418f32,
    -1.38964f32,
    0.88117f32,
    0.39239f32,
    -0.19347f32,
    -2.58600f32,
    -0.33715f32,
    1.09323f32,
    -0.32127f32,
    0.02456f32,
    -0.19125f32,
    1.12728f32,
    0.66502f32,
    0.34296f32,
    1.14897f32,
    0.29967f32,
    1.19209f32,
    0.22108f32,
    -0.11975f32,
    1.49776f32,
    -1.34624f32,
    -2.58478f32,
    -1.34632f32,
    1.53207f32,
    0.45634f32,
    -1.48476f32,
    0.17489f32,
    0.71790f32,
    -2.12086f32,
    -1.21778f32,
    -1.31243f32,
];
static av1_tx_type_nn_bias_8x16_hor_layer1: [f32; 4] =
    [0.83359f32, 1.06875f32, 1.77645f32, 1.49570f32];
static mut av1_tx_type_nnconfig_8x16_hor: NN_CONFIG = {
    let init = NN_CONFIG {
        num_inputs: 8,
        num_outputs: 4,
        num_hidden_layers: 1,
        num_hidden_nodes: [16, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        weights: [
            core::ptr::addr_of!(av1_tx_type_nn_weights_8x16_hor_layer0).cast::<f32>(),
            core::ptr::addr_of!(av1_tx_type_nn_weights_8x16_hor_layer1).cast::<f32>(),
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
            core::ptr::addr_of!(av1_tx_type_nn_bias_8x16_hor_layer0).cast::<f32>(),
            core::ptr::addr_of!(av1_tx_type_nn_bias_8x16_hor_layer1).cast::<f32>(),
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
static av1_tx_type_nn_weights_8x16_ver_layer0: [f32; 128] = [
    0.32858f32,
    -1.28887f32,
    0.25632f32,
    -0.05262f32,
    2.69203f32,
    -0.07004f32,
    1.37337f32,
    -0.05725f32,
    -0.05659f32,
    0.05592f32,
    0.01039f32,
    -0.29343f32,
    1.58628f32,
    -0.30003f32,
    -3.43118f32,
    0.00272f32,
    1.70928f32,
    -0.76348f32,
    0.05889f32,
    -0.03263f32,
    -0.07724f32,
    0.03523f32,
    -0.19890f32,
    1.18005f32,
    -0.03605f32,
    -0.20530f32,
    -4.00733f32,
    0.10210f32,
    -0.05368f32,
    -0.17650f32,
    -0.15317f32,
    0.06499f32,
    0.56705f32,
    1.04341f32,
    0.62890f32,
    0.73451f32,
    -0.22199f32,
    0.86659f32,
    0.78443f32,
    -0.61664f32,
    -0.50606f32,
    0.30247f32,
    0.14455f32,
    0.39276f32,
    0.49203f32,
    0.65019f32,
    0.12269f32,
    1.64080f32,
    1.68289f32,
    1.42694f32,
    1.60825f32,
    1.58501f32,
    1.47252f32,
    1.62589f32,
    1.48218f32,
    0.17726f32,
    -0.04884f32,
    0.35376f32,
    -0.04796f32,
    0.32589f32,
    0.35087f32,
    0.35258f32,
    -0.46103f32,
    -0.31176f32,
    -0.05203f32,
    0.07247f32,
    -0.26756f32,
    0.22019f32,
    0.03412f32,
    0.33773f32,
    0.29811f32,
    -0.11140f32,
    0.12831f32,
    -0.44673f32,
    -0.09858f32,
    0.07889f32,
    0.15137f32,
    0.00347f32,
    -0.23394f32,
    0.08886f32,
    -0.31201f32,
    -0.79912f32,
    -0.51092f32,
    0.14123f32,
    -1.09599f32,
    -4.26020f32,
    -0.68675f32,
    -0.02842f32,
    -1.54538f32,
    -1.28977f32,
    -1.30558f32,
    -1.21074f32,
    -1.37142f32,
    -1.14743f32,
    -1.85397f32,
    0.82985f32,
    -0.30681f32,
    0.04494f32,
    -0.24023f32,
    -4.18053f32,
    -0.16096f32,
    -0.55492f32,
    -0.27882f32,
    0.05829f32,
    -0.41224f32,
    -2.52088f32,
    -0.56162f32,
    -1.04547f32,
    -1.70685f32,
    -0.28842f32,
    -1.43673f32,
    -0.01468f32,
    -3.20585f32,
    -0.69120f32,
    -0.43931f32,
    -0.46270f32,
    -0.65885f32,
    -0.55884f32,
    -0.75138f32,
    0.36381f32,
    -5.70858f32,
    -0.14548f32,
    -0.15745f32,
    -0.11812f32,
    -0.07605f32,
    -0.07693f32,
    -0.12236f32,
    0.16075f32,
];
static av1_tx_type_nn_bias_8x16_ver_layer0: [f32; 16] = [
    -0.35385f32,
    0.30491f32,
    -0.90011f32,
    0.42941f32,
    1.20928f32,
    -0.88331f32,
    -1.48818f32,
    -0.34785f32,
    -0.32668f32,
    -0.22695f32,
    0.89188f32,
    0.65521f32,
    0.57598f32,
    0.99819f32,
    0.75175f32,
    0.17044f32,
];
static av1_tx_type_nn_weights_8x16_ver_layer1: [f32; 64] = [
    -0.62913f32,
    -0.34304f32,
    0.42963f32,
    -0.17440f32,
    -1.44092f32,
    0.69142f32,
    -1.36067f32,
    0.52211f32,
    0.44658f32,
    -0.26501f32,
    -0.41657f32,
    0.34428f32,
    -0.34390f32,
    -0.58567f32,
    -0.84097f32,
    -1.96311f32,
    -0.37215f32,
    -0.22250f32,
    -1.23811f32,
    -0.07247f32,
    -0.81731f32,
    0.58755f32,
    -1.30559f32,
    0.39551f32,
    0.41743f32,
    -0.09940f32,
    -0.33230f32,
    0.14458f32,
    -0.25139f32,
    -0.54517f32,
    0.13469f32,
    -0.38157f32,
    -0.39109f32,
    -0.18205f32,
    0.06834f32,
    -0.08395f32,
    -0.92187f32,
    0.56724f32,
    1.44381f32,
    0.53226f32,
    -0.22356f32,
    0.12285f32,
    -0.29418f32,
    -1.86749f32,
    -0.22372f32,
    -0.60204f32,
    -0.87746f32,
    -1.16936f32,
    0.56884f32,
    0.62641f32,
    -0.11823f32,
    1.00395f32,
    1.64794f32,
    -0.64535f32,
    2.29322f32,
    -0.23397f32,
    0.17251f32,
    -0.35927f32,
    0.65631f32,
    -0.26812f32,
    0.80128f32,
    0.85748f32,
    0.47404f32,
    2.20547f32,
];
static av1_tx_type_nn_bias_8x16_ver_layer1: [f32; 4] =
    [-0.44080f32, -1.67455f32, -1.46332f32, -6.13206f32];
static mut av1_tx_type_nnconfig_8x16_ver: NN_CONFIG = {
    let init = NN_CONFIG {
        num_inputs: 8,
        num_outputs: 4,
        num_hidden_layers: 1,
        num_hidden_nodes: [16, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        weights: [
            core::ptr::addr_of!(av1_tx_type_nn_weights_8x16_ver_layer0).cast::<f32>(),
            core::ptr::addr_of!(av1_tx_type_nn_weights_8x16_ver_layer1).cast::<f32>(),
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
            core::ptr::addr_of!(av1_tx_type_nn_bias_8x16_ver_layer0).cast::<f32>(),
            core::ptr::addr_of!(av1_tx_type_nn_bias_8x16_ver_layer1).cast::<f32>(),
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
static av1_tx_type_nn_weights_16x8_hor_layer0: [f32; 128] = [
    0.02600f32,
    0.09786f32,
    -1.05107f32,
    -0.35594f32,
    -0.15658f32,
    2.99828f32,
    -0.07106f32,
    -0.10101f32,
    -0.14412f32,
    -0.83790f32,
    -0.19434f32,
    2.28368f32,
    1.91727f32,
    -0.00956f32,
    -0.90640f32,
    0.09174f32,
    1.58895f32,
    1.38945f32,
    1.49431f32,
    1.51381f32,
    1.44803f32,
    1.53544f32,
    1.44694f32,
    0.17753f32,
    1.69735f32,
    -0.78652f32,
    0.31092f32,
    -0.23736f32,
    0.02231f32,
    -0.09884f32,
    -0.00493f32,
    1.21189f32,
    -1.94382f32,
    -0.34629f32,
    -0.58309f32,
    0.72291f32,
    -0.30056f32,
    0.90660f32,
    -0.57495f32,
    3.07809f32,
    0.73644f32,
    1.43050f32,
    1.34356f32,
    -0.66554f32,
    0.50102f32,
    -0.64305f32,
    0.42044f32,
    -1.66165f32,
    -0.05733f32,
    -2.51402f32,
    -1.01067f32,
    -0.33390f32,
    -0.32986f32,
    -0.92431f32,
    1.86281f32,
    -0.07290f32,
    -0.26290f32,
    -0.68941f32,
    1.81156f32,
    0.66125f32,
    -2.09974f32,
    0.17032f32,
    -0.67461f32,
    -0.00876f32,
    -1.50154f32,
    1.17153f32,
    1.00377f32,
    0.33022f32,
    0.74689f32,
    0.42878f32,
    0.61725f32,
    -0.83967f32,
    0.09467f32,
    -0.39892f32,
    0.33863f32,
    0.10656f32,
    -0.09249f32,
    -0.39757f32,
    0.48481f32,
    -0.35162f32,
    1.47014f32,
    1.67827f32,
    -1.84051f32,
    0.16291f32,
    -0.50135f32,
    -2.29911f32,
    -0.42217f32,
    -0.13358f32,
    1.45899f32,
    -0.14743f32,
    -0.02763f32,
    -0.28003f32,
    -0.01364f32,
    0.21014f32,
    -0.29026f32,
    -0.20198f32,
    1.38782f32,
    0.56731f32,
    0.27489f32,
    0.43227f32,
    0.41326f32,
    0.42721f32,
    0.87720f32,
    -1.90067f32,
    -5.04951f32,
    -0.17638f32,
    -0.58119f32,
    -0.08954f32,
    -0.13692f32,
    -0.12325f32,
    -0.38548f32,
    0.66462f32,
    -1.42377f32,
    -1.21917f32,
    -1.38193f32,
    -1.36539f32,
    -1.39378f32,
    -1.19629f32,
    -1.59812f32,
    0.28689f32,
    0.32394f32,
    0.52128f32,
    0.01013f32,
    -0.28948f32,
    -0.26293f32,
    -0.44331f32,
    -0.36570f32,
    -0.50757f32,
];
static av1_tx_type_nn_bias_16x8_hor_layer0: [f32; 16] = [
    -0.08696f32,
    -0.22110f32,
    -1.43604f32,
    -1.00451f32,
    -1.51029f32,
    0.63736f32,
    0.45260f32,
    0.16229f32,
    4.01393f32,
    -0.21748f32,
    0.36411f32,
    -0.08764f32,
    -0.12329f32,
    0.08986f32,
    1.08117f32,
    -0.00220f32,
];
static av1_tx_type_nn_weights_16x8_hor_layer1: [f32; 64] = [
    0.55824f32,
    -0.14648f32,
    0.81947f32,
    -0.45867f32,
    -1.86078f32,
    -0.17291f32,
    0.34849f32,
    0.15153f32,
    1.75625f32,
    -0.25760f32,
    0.72015f32,
    -0.30059f32,
    -0.57975f32,
    0.07609f32,
    -0.02036f32,
    0.07912f32,
    0.57080f32,
    -0.13792f32,
    0.74184f32,
    -0.87669f32,
    -1.87572f32,
    -0.27270f32,
    0.39751f32,
    0.19652f32,
    2.03514f32,
    -0.32944f32,
    0.76251f32,
    0.04399f32,
    -0.63175f32,
    0.37420f32,
    0.08309f32,
    0.04466f32,
    0.60255f32,
    -0.12820f32,
    1.66065f32,
    -0.59496f32,
    -1.94794f32,
    -0.14847f32,
    0.39424f32,
    0.16273f32,
    1.80587f32,
    0.41197f32,
    0.74691f32,
    -0.21217f32,
    -0.63173f32,
    0.09510f32,
    -0.35538f32,
    -0.04407f32,
    0.92847f32,
    0.20141f32,
    1.68680f32,
    -0.56528f32,
    -2.26960f32,
    0.12978f32,
    0.73748f32,
    0.42438f32,
    2.00673f32,
    -0.40189f32,
    0.95423f32,
    0.23234f32,
    -0.80953f32,
    0.65814f32,
    0.49444f32,
    -0.23347f32,
];
static av1_tx_type_nn_bias_16x8_hor_layer1: [f32; 4] =
    [3.57175f32, 2.42612f32, 3.31259f32, 2.08287f32];
static mut av1_tx_type_nnconfig_16x8_hor: NN_CONFIG = {
    let init = NN_CONFIG {
        num_inputs: 8,
        num_outputs: 4,
        num_hidden_layers: 1,
        num_hidden_nodes: [16, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        weights: [
            core::ptr::addr_of!(av1_tx_type_nn_weights_16x8_hor_layer0).cast::<f32>(),
            core::ptr::addr_of!(av1_tx_type_nn_weights_16x8_hor_layer1).cast::<f32>(),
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
            core::ptr::addr_of!(av1_tx_type_nn_bias_16x8_hor_layer0).cast::<f32>(),
            core::ptr::addr_of!(av1_tx_type_nn_bias_16x8_hor_layer1).cast::<f32>(),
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
static av1_tx_type_nn_weights_16x8_ver_layer0: [f32; 128] = [
    0.46633f32,
    1.55328f32,
    -0.11230f32,
    -0.29571f32,
    0.18814f32,
    -1.52430f32,
    -2.34660f32,
    0.08644f32,
    -1.97718f32,
    -1.29140f32,
    -1.12262f32,
    -1.12985f32,
    -1.25911f32,
    -0.96506f32,
    -1.57129f32,
    0.96021f32,
    1.34192f32,
    1.28623f32,
    1.21655f32,
    1.28758f32,
    1.25482f32,
    1.30195f32,
    1.19190f32,
    0.09310f32,
    0.52072f32,
    0.91487f32,
    1.24100f32,
    1.61236f32,
    1.72166f32,
    2.20750f32,
    1.62379f32,
    -1.43936f32,
    0.50665f32,
    0.40213f32,
    0.66502f32,
    -1.66699f32,
    -3.07618f32,
    0.05877f32,
    0.60987f32,
    -0.09995f32,
    -0.10916f32,
    0.48049f32,
    0.23812f32,
    0.39847f32,
    -0.21682f32,
    -0.63455f32,
    0.33453f32,
    -0.67939f32,
    -4.14355f32,
    -0.62756f32,
    -0.22502f32,
    -0.17215f32,
    0.01062f32,
    0.27049f32,
    -0.10748f32,
    0.30945f32,
    2.72445f32,
    -0.89181f32,
    -0.06800f32,
    0.20595f32,
    -0.73385f32,
    0.04071f32,
    -1.30294f32,
    1.83507f32,
    0.92570f32,
    0.69609f32,
    0.76285f32,
    0.69892f32,
    0.76409f32,
    0.63104f32,
    0.73397f32,
    1.09575f32,
    -0.20129f32,
    -0.24022f32,
    -0.24599f32,
    -0.59107f32,
    -0.88755f32,
    -0.68987f32,
    -0.75495f32,
    -1.31002f32,
    -1.30237f32,
    -0.94093f32,
    -2.15678f32,
    -1.49303f32,
    -1.17498f32,
    -1.39952f32,
    -0.91270f32,
    -0.05587f32,
    1.02381f32,
    -0.75580f32,
    -0.65263f32,
    -0.78996f32,
    -0.71075f32,
    -0.71018f32,
    -0.70350f32,
    -1.26196f32,
    2.34208f32,
    -0.53611f32,
    0.19752f32,
    -0.16842f32,
    -0.24828f32,
    0.21857f32,
    0.08222f32,
    -2.55894f32,
    -1.75702f32,
    0.11394f32,
    1.03083f32,
    0.79972f32,
    -1.54112f32,
    -1.82341f32,
    -0.57597f32,
    -0.02077f32,
    -0.39616f32,
    -0.00995f32,
    -0.12809f32,
    0.01188f32,
    -0.25117f32,
    0.09202f32,
    0.09336f32,
    -0.05614f32,
    -0.30039f32,
    0.25834f32,
    1.19944f32,
    1.22533f32,
    0.92330f32,
    0.75967f32,
    -0.81945f32,
    -0.41647f32,
];
static av1_tx_type_nn_bias_16x8_ver_layer0: [f32; 16] = [
    0.17841f32,
    0.67315f32,
    -1.24450f32,
    3.13859f32,
    0.16203f32,
    -0.14992f32,
    0.29553f32,
    -1.15567f32,
    -0.71421f32,
    1.15977f32,
    1.14585f32,
    3.02460f32,
    -0.04510f32,
    0.48000f32,
    -0.09354f32,
    -0.42422f32,
];
static av1_tx_type_nn_weights_16x8_ver_layer1: [f32; 64] = [
    0.29912f32,
    -0.10009f32,
    -1.11478f32,
    1.76812f32,
    -0.27719f32,
    0.52148f32,
    0.17622f32,
    -1.17116f32,
    0.73397f32,
    -0.69279f32,
    -0.11080f32,
    1.53751f32,
    -1.42003f32,
    0.14731f32,
    0.13592f32,
    -0.04883f32,
    0.39186f32,
    -0.13655f32,
    -0.43994f32,
    1.82759f32,
    -0.25601f32,
    -0.15018f32,
    0.51920f32,
    -1.56070f32,
    0.31683f32,
    -0.79367f32,
    -0.02904f32,
    1.28637f32,
    -1.15203f32,
    0.26627f32,
    0.42828f32,
    -0.24258f32,
    0.38647f32,
    -0.83352f32,
    0.32553f32,
    2.09522f32,
    -0.26822f32,
    -0.42191f32,
    0.32825f32,
    -1.30748f32,
    1.50551f32,
    -0.52669f32,
    0.20045f32,
    1.69318f32,
    -1.47839f32,
    0.30802f32,
    -0.07290f32,
    -0.28106f32,
    0.68192f32,
    -0.15522f32,
    1.12579f32,
    2.21921f32,
    0.09720f32,
    -0.50265f32,
    0.83165f32,
    -1.31721f32,
    0.72422f32,
    -1.24952f32,
    0.61653f32,
    2.04117f32,
    -1.42406f32,
    0.52568f32,
    -0.46180f32,
    -0.00873f32,
];
static av1_tx_type_nn_bias_16x8_ver_layer1: [f32; 4] =
    [3.34981f32, 3.74710f32, 1.38339f32, 0.45176f32];
static mut av1_tx_type_nnconfig_16x8_ver: NN_CONFIG = {
    let init = NN_CONFIG {
        num_inputs: 8,
        num_outputs: 4,
        num_hidden_layers: 1,
        num_hidden_nodes: [16, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        weights: [
            core::ptr::addr_of!(av1_tx_type_nn_weights_16x8_ver_layer0).cast::<f32>(),
            core::ptr::addr_of!(av1_tx_type_nn_weights_16x8_ver_layer1).cast::<f32>(),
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
            core::ptr::addr_of!(av1_tx_type_nn_bias_16x8_ver_layer0).cast::<f32>(),
            core::ptr::addr_of!(av1_tx_type_nn_bias_16x8_ver_layer1).cast::<f32>(),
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
static av1_tx_type_nn_weights_16x16_layer0: [f32; 128] = [
    1.26592f32,
    1.36313f32,
    1.30956f32,
    1.29926f32,
    1.48816f32,
    1.68851f32,
    1.32000f32,
    0.13321f32,
    -0.22477f32,
    -0.88906f32,
    -0.19622f32,
    1.69605f32,
    1.22180f32,
    -1.57771f32,
    -1.15765f32,
    0.05710f32,
    -1.13355f32,
    -0.85486f32,
    -0.99971f32,
    -0.91571f32,
    -1.06031f32,
    -0.77952f32,
    -1.15723f32,
    1.17809f32,
    1.35602f32,
    -0.05243f32,
    -0.37596f32,
    0.26108f32,
    0.17611f32,
    -0.10323f32,
    0.77279f32,
    -0.48911f32,
    -0.79308f32,
    0.55112f32,
    0.43918f32,
    0.27872f32,
    0.28714f32,
    0.45830f32,
    1.05689f32,
    0.03705f32,
    -2.49975f32,
    -0.01940f32,
    0.05709f32,
    0.07942f32,
    -0.13290f32,
    -0.10359f32,
    0.00143f32,
    0.37303f32,
    0.96470f32,
    0.53293f32,
    1.14459f32,
    0.89185f32,
    0.43378f32,
    0.47764f32,
    0.90924f32,
    0.15279f32,
    -0.15361f32,
    0.02949f32,
    0.42240f32,
    0.68143f32,
    0.89588f32,
    0.73754f32,
    0.10974f32,
    1.57755f32,
    -0.39870f32,
    -0.32914f32,
    0.35638f32,
    0.34991f32,
    -0.00003f32,
    -0.23373f32,
    0.29630f32,
    -0.76699f32,
    -0.01356f32,
    0.04234f32,
    0.84253f32,
    1.92078f32,
    0.93160f32,
    0.71993f32,
    0.71604f32,
    0.76455f32,
    -1.59782f32,
    0.32332f32,
    1.11628f32,
    0.33062f32,
    -0.03728f32,
    -0.05710f32,
    0.80447f32,
    -0.14719f32,
    1.34658f32,
    -0.05718f32,
    0.64015f32,
    0.21926f32,
    0.41653f32,
    0.12720f32,
    0.54092f32,
    1.39411f32,
    1.81819f32,
    -0.24513f32,
    0.00955f32,
    0.38011f32,
    -0.57787f32,
    -0.41759f32,
    0.68834f32,
    -0.31783f32,
    -0.40607f32,
    -0.10107f32,
    -0.79374f32,
    0.75599f32,
    -0.16282f32,
    -0.14490f32,
    -0.20783f32,
    -0.55019f32,
    -0.13793f32,
    -0.22293f32,
    0.18305f32,
    0.12445f32,
    0.56830f32,
    0.24567f32,
    0.09278f32,
    0.70803f32,
    0.35803f32,
    -1.52676f32,
    -0.89624f32,
    0.77665f32,
    0.19877f32,
    0.77175f32,
    0.50355f32,
    0.08592f32,
];
static av1_tx_type_nn_bias_16x16_layer0: [f32; 16] = [
    -1.31834f32,
    0.14346f32,
    -0.10062f32,
    0.84489f32,
    0.95617f32,
    -0.06720f32,
    -0.68502f32,
    -0.91442f32,
    -0.31932f32,
    0.25276f32,
    -0.15138f32,
    -1.57661f32,
    -0.14062f32,
    -0.42120f32,
    0.94573f32,
    -0.09287f32,
];
static av1_tx_type_nn_weights_16x16_layer1: [f32; 64] = [
    -1.80333f32,
    -1.06353f32,
    0.55139f32,
    0.74644f32,
    0.13747f32,
    -0.93018f32,
    -0.10286f32,
    0.67133f32,
    0.24460f32,
    1.44583f32,
    0.02173f32,
    0.26037f32,
    -0.73687f32,
    0.19566f32,
    0.61846f32,
    -0.58601f32,
    -1.03196f32,
    -0.74415f32,
    0.30041f32,
    -0.41967f32,
    1.08740f32,
    0.96224f32,
    -0.59139f32,
    0.03813f32,
    0.05403f32,
    1.33427f32,
    -0.54375f32,
    -1.92181f32,
    0.54704f32,
    0.13608f32,
    0.22151f32,
    -0.38076f32,
    1.18390f32,
    -0.77508f32,
    -1.84283f32,
    1.00894f32,
    0.62318f32,
    -0.15296f32,
    1.27600f32,
    0.22822f32,
    0.12751f32,
    0.93910f32,
    -0.28502f32,
    0.53912f32,
    -0.96889f32,
    0.10182f32,
    0.81508f32,
    -0.43028f32,
    2.67386f32,
    0.52204f32,
    0.49820f32,
    -0.41711f32,
    1.05038f32,
    1.12192f32,
    0.74349f32,
    -0.75417f32,
    -0.03718f32,
    -0.35769f32,
    0.89651f32,
    0.63236f32,
    0.54215f32,
    -0.07894f32,
    0.48274f32,
    1.08829f32,
];
static av1_tx_type_nn_bias_16x16_layer1: [f32; 4] =
    [0.81986f32, 1.26865f32, 0.11118f32, 2.48404f32];
static mut av1_tx_type_nnconfig_16x16: NN_CONFIG = {
    let init = NN_CONFIG {
        num_inputs: 8,
        num_outputs: 4,
        num_hidden_layers: 1,
        num_hidden_nodes: [16, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        weights: [
            core::ptr::addr_of!(av1_tx_type_nn_weights_16x16_layer0).cast::<f32>(),
            core::ptr::addr_of!(av1_tx_type_nn_weights_16x16_layer1).cast::<f32>(),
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
            core::ptr::addr_of!(av1_tx_type_nn_bias_16x16_layer0).cast::<f32>(),
            core::ptr::addr_of!(av1_tx_type_nn_bias_16x16_layer1).cast::<f32>(),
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
static av1_tx_type_nn_weights_4x16_hor_layer0: [f32; 32] = [
    0.36539f32,
    0.25667f32,
    0.01491f32,
    -0.21959f32,
    2.55105f32,
    0.17615f32,
    1.79884f32,
    1.65936f32,
    -0.44363f32,
    0.00706f32,
    -0.68004f32,
    -0.64360f32,
    1.75760f32,
    1.91906f32,
    1.47682f32,
    0.09650f32,
    -3.59244f32,
    -0.35004f32,
    0.93295f32,
    0.25806f32,
    -0.08154f32,
    0.79332f32,
    0.79535f32,
    1.09467f32,
    1.57855f32,
    -0.51359f32,
    0.90553f32,
    -1.67744f32,
    -1.74563f32,
    -0.88830f32,
    -1.77603f32,
    2.15935f32,
];
static av1_tx_type_nn_bias_4x16_hor_layer0: [f32; 8] = [
    -0.36435f32,
    -2.22731f32,
    -0.00837f32,
    -1.34546f32,
    0.62806f32,
    -0.20675f32,
    4.91940f32,
    -0.56079f32,
];
static av1_tx_type_nn_weights_4x16_hor_layer1: [f32; 32] = [
    -0.57191f32,
    -1.46418f32,
    0.67331f32,
    -1.15027f32,
    0.46288f32,
    0.81251f32,
    2.51768f32,
    -0.27147f32,
    0.00761f32,
    -2.15214f32,
    -0.69650f32,
    -0.50808f32,
    0.92832f32,
    0.45668f32,
    2.34201f32,
    -0.52941f32,
    0.51008f32,
    -1.55496f32,
    -0.01371f32,
    -0.12356f32,
    0.66624f32,
    0.88043f32,
    2.64862f32,
    -1.28024f32,
    -0.17578f32,
    -1.80034f32,
    -0.32217f32,
    0.89519f32,
    1.28413f32,
    -0.30326f32,
    2.45329f32,
    -0.83335f32,
];
static av1_tx_type_nn_bias_4x16_hor_layer1: [f32; 4] =
    [2.33198f32, 3.36245f32, 1.62603f32, 2.91056f32];
static mut av1_tx_type_nnconfig_4x16_hor: NN_CONFIG = {
    let init = NN_CONFIG {
        num_inputs: 4,
        num_outputs: 4,
        num_hidden_layers: 1,
        num_hidden_nodes: [8, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        weights: [
            core::ptr::addr_of!(av1_tx_type_nn_weights_4x16_hor_layer0).cast::<f32>(),
            core::ptr::addr_of!(av1_tx_type_nn_weights_4x16_hor_layer1).cast::<f32>(),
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
            core::ptr::addr_of!(av1_tx_type_nn_bias_4x16_hor_layer0).cast::<f32>(),
            core::ptr::addr_of!(av1_tx_type_nn_bias_4x16_hor_layer1).cast::<f32>(),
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
static av1_tx_type_nn_weights_4x16_ver_layer0: [f32; 128] = [
    1.61392f32,
    1.41239f32,
    1.47646f32,
    1.47325f32,
    1.46110f32,
    1.49208f32,
    1.49414f32,
    0.12835f32,
    -0.76986f32,
    0.07087f32,
    -0.24572f32,
    -0.93168f32,
    3.07935f32,
    -0.18183f32,
    -0.09831f32,
    -0.07703f32,
    -0.03222f32,
    -0.25473f32,
    -0.06090f32,
    2.93713f32,
    -0.38711f32,
    -0.12884f32,
    -0.18329f32,
    -0.06262f32,
    -0.00327f32,
    -0.02930f32,
    -0.01641f32,
    -0.00622f32,
    -0.03305f32,
    -4.07069f32,
    -2.76643f32,
    0.04413f32,
    -1.03176f32,
    -0.19217f32,
    -0.44980f32,
    -2.48615f32,
    -2.58112f32,
    -0.87695f32,
    0.16187f32,
    -0.04891f32,
    -0.06854f32,
    1.08104f32,
    0.75245f32,
    1.49302f32,
    0.63363f32,
    1.45715f32,
    0.92574f32,
    1.72029f32,
    0.33326f32,
    3.86646f32,
    0.04422f32,
    0.41019f32,
    0.36212f32,
    0.56600f32,
    -1.01552f32,
    0.05128f32,
    0.40454f32,
    -1.05100f32,
    -0.47461f32,
    -1.33168f32,
    -0.46145f32,
    -1.36870f32,
    -0.88838f32,
    -1.05358f32,
    -0.18537f32,
    -0.34357f32,
    -0.03698f32,
    0.68905f32,
    0.41010f32,
    0.31223f32,
    -0.43382f32,
    -0.74715f32,
    2.03366f32,
    -0.30419f32,
    0.45747f32,
    0.09526f32,
    0.31678f32,
    0.22915f32,
    0.21832f32,
    1.26385f32,
    -0.06814f32,
    -0.71417f32,
    -1.18947f32,
    0.03762f32,
    0.10936f32,
    2.97396f32,
    -0.42638f32,
    -0.03123f32,
    -5.49756f32,
    -0.17029f32,
    -0.11323f32,
    0.05173f32,
    -0.44274f32,
    -0.15738f32,
    0.11311f32,
    0.43872f32,
    0.16837f32,
    -0.52849f32,
    2.90050f32,
    -0.54735f32,
    -0.29591f32,
    1.24030f32,
    0.21696f32,
    -0.04443f32,
    -1.60877f32,
    -1.36365f32,
    -1.27432f32,
    -1.52060f32,
    -1.34397f32,
    -1.13371f32,
    -1.87554f32,
    0.80123f32,
    0.42820f32,
    -0.14157f32,
    -2.73963f32,
    -0.68040f32,
    -0.35236f32,
    0.14490f32,
    2.23477f32,
    0.01370f32,
    -0.20426f32,
    -1.51411f32,
    -0.72293f32,
    0.64516f32,
    0.97638f32,
    0.32616f32,
    -0.27975f32,
    -0.01149f32,
];
static av1_tx_type_nn_bias_4x16_ver_layer0: [f32; 16] = [
    -1.37863f32,
    -0.05763f32,
    -0.07041f32,
    0.15306f32,
    0.96026f32,
    -1.42105f32,
    -0.55822f32,
    1.04845f32,
    -0.17662f32,
    -1.25345f32,
    -0.11927f32,
    0.49845f32,
    -0.32530f32,
    0.73483f32,
    0.08322f32,
    -0.23890f32,
];
static av1_tx_type_nn_weights_4x16_ver_layer1: [f32; 64] = [
    0.27194f32,
    0.50607f32,
    0.49229f32,
    -0.48192f32,
    0.15667f32,
    -1.38891f32,
    0.38102f32,
    -0.58825f32,
    -0.07337f32,
    -0.52909f32,
    0.36975f32,
    0.28710f32,
    0.34992f32,
    -0.73630f32,
    0.30386f32,
    -0.58822f32,
    0.36127f32,
    0.57950f32,
    0.55878f32,
    -0.42796f32,
    0.19967f32,
    -1.45517f32,
    0.42529f32,
    -0.54630f32,
    -0.38169f32,
    -0.84899f32,
    0.41622f32,
    0.46935f32,
    0.39077f32,
    -0.75448f32,
    0.31698f32,
    -0.76187f32,
    0.97765f32,
    0.57052f32,
    0.55825f32,
    -0.54273f32,
    0.20466f32,
    -1.46347f32,
    0.41813f32,
    -0.55019f32,
    -0.19948f32,
    -0.57982f32,
    0.41206f32,
    0.32373f32,
    0.38537f32,
    -1.11657f32,
    0.32887f32,
    -0.76911f32,
    1.12259f32,
    0.72163f32,
    0.82603f32,
    0.37786f32,
    0.34976f32,
    -1.86642f32,
    0.59961f32,
    -0.16329f32,
    -0.36631f32,
    -0.56814f32,
    0.60410f32,
    0.53158f32,
    0.56389f32,
    -0.70508f32,
    0.51009f32,
    -0.56513f32,
];
static av1_tx_type_nn_bias_4x16_ver_layer1: [f32; 4] =
    [4.60896f32, 4.53551f32, 4.53124f32, 4.27435f32];
static mut av1_tx_type_nnconfig_4x16_ver: NN_CONFIG = {
    let init = NN_CONFIG {
        num_inputs: 8,
        num_outputs: 4,
        num_hidden_layers: 1,
        num_hidden_nodes: [16, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        weights: [
            core::ptr::addr_of!(av1_tx_type_nn_weights_4x16_ver_layer0).cast::<f32>(),
            core::ptr::addr_of!(av1_tx_type_nn_weights_4x16_ver_layer1).cast::<f32>(),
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
            core::ptr::addr_of!(av1_tx_type_nn_bias_4x16_ver_layer0).cast::<f32>(),
            core::ptr::addr_of!(av1_tx_type_nn_bias_4x16_ver_layer1).cast::<f32>(),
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
static av1_tx_type_nn_weights_16x4_hor_layer0: [f32; 128] = [
    1.45347f32,
    -0.15743f32,
    0.44236f32,
    0.25808f32,
    0.33944f32,
    0.38678f32,
    0.24428f32,
    1.67287f32,
    0.09539f32,
    -0.42940f32,
    -0.31507f32,
    -0.00154f32,
    -2.98755f32,
    -2.27744f32,
    -0.49183f32,
    0.09333f32,
    -0.99026f32,
    -0.22157f32,
    0.53701f32,
    0.60447f32,
    0.15686f32,
    -0.04646f32,
    0.26341f32,
    2.12361f32,
    0.27090f32,
    -1.14716f32,
    -0.64146f32,
    -0.91604f32,
    -0.75335f32,
    -0.60056f32,
    -1.25084f32,
    1.68473f32,
    -3.24075f32,
    -4.03867f32,
    -2.07877f32,
    -0.02347f32,
    0.00333f32,
    -0.01259f32,
    -0.00465f32,
    0.02526f32,
    0.36286f32,
    -0.10324f32,
    2.12780f32,
    -0.74584f32,
    -1.05052f32,
    1.78467f32,
    -0.55065f32,
    -0.03326f32,
    2.46781f32,
    1.18349f32,
    0.96015f32,
    1.01696f32,
    1.10584f32,
    1.07263f32,
    1.11531f32,
    -1.06413f32,
    0.32389f32,
    -1.87360f32,
    -0.14435f32,
    1.77926f32,
    1.09966f32,
    -0.12680f32,
    -0.61386f32,
    -0.09724f32,
    -0.33095f32,
    1.12122f32,
    1.00791f32,
    1.52416f32,
    1.35004f32,
    1.32657f32,
    0.60950f32,
    -1.13538f32,
    -0.38654f32,
    0.06473f32,
    2.10669f32,
    0.27734f32,
    -0.38359f32,
    -1.91455f32,
    -1.22676f32,
    0.05786f32,
    0.97432f32,
    2.19967f32,
    0.50457f32,
    0.78976f32,
    0.95183f32,
    -0.32414f32,
    0.49437f32,
    -0.04506f32,
    0.18993f32,
    -0.07971f32,
    0.23889f32,
    -0.09872f32,
    -0.66036f32,
    0.05377f32,
    2.69638f32,
    -0.08259f32,
    -0.69210f32,
    -1.08296f32,
    -1.96504f32,
    -2.31947f32,
    -0.80161f32,
    -0.80456f32,
    -1.35556f32,
    -0.05323f32,
    -4.42658f32,
    -0.30732f32,
    -0.12043f32,
    0.11126f32,
    0.10771f32,
    -0.14956f32,
    -0.02218f32,
    0.41016f32,
    1.16599f32,
    1.14629f32,
    1.12881f32,
    1.18676f32,
    1.24677f32,
    1.28695f32,
    1.11270f32,
    0.08233f32,
    1.75440f32,
    0.49228f32,
    -0.34858f32,
    -0.17032f32,
    0.29288f32,
    0.47175f32,
    0.19055f32,
    -1.56413f32,
];
static av1_tx_type_nn_bias_16x4_hor_layer0: [f32; 16] = [
    -1.71227f32,
    0.47291f32,
    -0.97536f32,
    -0.66216f32,
    0.11729f32,
    -0.21451f32,
    2.75281f32,
    0.04318f32,
    2.03965f32,
    0.14618f32,
    -0.70483f32,
    -0.24517f32,
    1.14048f32,
    0.33308f32,
    -1.10886f32,
    0.41184f32,
];
static av1_tx_type_nn_weights_16x4_hor_layer1: [f32; 64] = [
    -1.17079f32,
    0.19096f32,
    -1.05753f32,
    -0.30803f32,
    -1.21680f32,
    -0.67255f32,
    1.60115f32,
    0.05972f32,
    1.44759f32,
    -0.04068f32,
    -0.26331f32,
    0.31400f32,
    0.96923f32,
    0.33443f32,
    -0.77215f32,
    -0.91316f32,
    -1.78928f32,
    0.21483f32,
    -1.24008f32,
    -0.46190f32,
    -0.12127f32,
    -0.62144f32,
    1.37593f32,
    0.08373f32,
    1.56215f32,
    0.00279f32,
    -0.14556f32,
    0.38710f32,
    0.96228f32,
    0.66433f32,
    -0.51798f32,
    -0.80738f32,
    -0.18539f32,
    0.19377f32,
    -1.03090f32,
    -1.51044f32,
    -0.59485f32,
    -0.62589f32,
    1.90742f32,
    0.09078f32,
    1.49113f32,
    0.00205f32,
    -0.15918f32,
    0.40827f32,
    1.08553f32,
    0.43431f32,
    0.33519f32,
    -1.12669f32,
    -1.10274f32,
    0.80004f32,
    -1.83599f32,
    -0.53134f32,
    2.00515f32,
    -0.32670f32,
    1.37124f32,
    0.51136f32,
    1.62563f32,
    0.24787f32,
    0.31757f32,
    0.81751f32,
    1.57262f32,
    0.83214f32,
    1.04661f32,
    -0.43819f32,
];
static av1_tx_type_nn_bias_16x4_hor_layer1: [f32; 4] =
    [2.32575f32, 2.75703f32, 1.12304f32, 2.15567f32];
static mut av1_tx_type_nnconfig_16x4_hor: NN_CONFIG = {
    let init = NN_CONFIG {
        num_inputs: 8,
        num_outputs: 4,
        num_hidden_layers: 1,
        num_hidden_nodes: [16, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        weights: [
            core::ptr::addr_of!(av1_tx_type_nn_weights_16x4_hor_layer0).cast::<f32>(),
            core::ptr::addr_of!(av1_tx_type_nn_weights_16x4_hor_layer1).cast::<f32>(),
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
            core::ptr::addr_of!(av1_tx_type_nn_bias_16x4_hor_layer0).cast::<f32>(),
            core::ptr::addr_of!(av1_tx_type_nn_bias_16x4_hor_layer1).cast::<f32>(),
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
static av1_tx_type_nn_weights_16x4_ver_layer0: [f32; 32] = [
    0.26047f32,
    0.99930f32,
    1.16484f32,
    -0.28196f32,
    -2.67483f32,
    -0.21456f32,
    -0.16854f32,
    0.46375f32,
    1.47951f32,
    1.13735f32,
    1.12356f32,
    0.27385f32,
    0.50978f32,
    2.09967f32,
    -1.47386f32,
    0.01950f32,
    -0.06362f32,
    0.26014f32,
    1.04544f32,
    -0.03099f32,
    0.07478f32,
    -0.39701f32,
    0.05545f32,
    2.73633f32,
    -0.56305f32,
    -0.02208f32,
    -0.44517f32,
    -0.00897f32,
    -0.17967f32,
    -0.96622f32,
    0.42635f32,
    -1.04784f32,
];
static av1_tx_type_nn_bias_16x4_ver_layer0: [f32; 8] = [
    -0.52088f32,
    0.52844f32,
    -1.03655f32,
    -0.30974f32,
    2.59952f32,
    -1.93604f32,
    0.00000f32,
    2.51787f32,
];
static av1_tx_type_nn_weights_16x4_ver_layer1: [f32; 32] = [
    0.10916f32,
    -0.21219f32,
    -0.51340f32,
    0.69161f32,
    1.45988f32,
    -1.36942f32,
    -0.40899f32,
    1.05136f32,
    -0.08486f32,
    0.10008f32,
    -0.55304f32,
    0.88012f32,
    1.61177f32,
    -1.64507f32,
    0.63428f32,
    1.15130f32,
    -0.17287f32,
    -0.18592f32,
    -0.01143f32,
    0.88293f32,
    1.73326f32,
    -1.63624f32,
    0.09359f32,
    1.18393f32,
    0.26531f32,
    0.22378f32,
    0.15170f32,
    1.06965f32,
    1.26814f32,
    -1.93873f32,
    -0.00768f32,
    1.58309f32,
];
static av1_tx_type_nn_bias_16x4_ver_layer1: [f32; 4] =
    [2.34713f32, 1.68667f32, 1.25488f32, 1.69812f32];
static mut av1_tx_type_nnconfig_16x4_ver: NN_CONFIG = {
    let init = NN_CONFIG {
        num_inputs: 4,
        num_outputs: 4,
        num_hidden_layers: 1,
        num_hidden_nodes: [8, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        weights: [
            core::ptr::addr_of!(av1_tx_type_nn_weights_16x4_ver_layer0).cast::<f32>(),
            core::ptr::addr_of!(av1_tx_type_nn_weights_16x4_ver_layer1).cast::<f32>(),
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
            core::ptr::addr_of!(av1_tx_type_nn_bias_16x4_ver_layer0).cast::<f32>(),
            core::ptr::addr_of!(av1_tx_type_nn_bias_16x4_ver_layer1).cast::<f32>(),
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
static mut av1_tx_type_nnconfig_map_hor: [*const NN_CONFIG; 19] = [
    &raw const av1_tx_type_nnconfig_4x4_hor as *const NN_CONFIG,
    &raw const av1_tx_type_nnconfig_8x8_hor as *const NN_CONFIG,
    &raw const av1_tx_type_nnconfig_16x16 as *const NN_CONFIG,
    0 as *const NN_CONFIG,
    0 as *const NN_CONFIG,
    &raw const av1_tx_type_nnconfig_4x8_hor as *const NN_CONFIG,
    &raw const av1_tx_type_nnconfig_8x4_hor as *const NN_CONFIG,
    &raw const av1_tx_type_nnconfig_8x16_hor as *const NN_CONFIG,
    &raw const av1_tx_type_nnconfig_16x8_hor as *const NN_CONFIG,
    0 as *const NN_CONFIG,
    0 as *const NN_CONFIG,
    0 as *const NN_CONFIG,
    0 as *const NN_CONFIG,
    &raw const av1_tx_type_nnconfig_4x16_hor as *const NN_CONFIG,
    &raw const av1_tx_type_nnconfig_16x4_hor as *const NN_CONFIG,
    0 as *const NN_CONFIG,
    0 as *const NN_CONFIG,
    0 as *const NN_CONFIG,
    0 as *const NN_CONFIG,
];
static mut av1_tx_type_nnconfig_map_ver: [*const NN_CONFIG; 19] = [
    &raw const av1_tx_type_nnconfig_4x4_ver as *const NN_CONFIG,
    &raw const av1_tx_type_nnconfig_8x8_ver as *const NN_CONFIG,
    &raw const av1_tx_type_nnconfig_16x16 as *const NN_CONFIG,
    0 as *const NN_CONFIG,
    0 as *const NN_CONFIG,
    &raw const av1_tx_type_nnconfig_4x8_ver as *const NN_CONFIG,
    &raw const av1_tx_type_nnconfig_8x4_ver as *const NN_CONFIG,
    &raw const av1_tx_type_nnconfig_8x16_ver as *const NN_CONFIG,
    &raw const av1_tx_type_nnconfig_16x8_ver as *const NN_CONFIG,
    0 as *const NN_CONFIG,
    0 as *const NN_CONFIG,
    0 as *const NN_CONFIG,
    0 as *const NN_CONFIG,
    &raw const av1_tx_type_nnconfig_4x16_ver as *const NN_CONFIG,
    &raw const av1_tx_type_nnconfig_16x4_ver as *const NN_CONFIG,
    0 as *const NN_CONFIG,
    0 as *const NN_CONFIG,
    0 as *const NN_CONFIG,
    0 as *const NN_CONFIG,
];
static av1_tx_split_nn_weights_4x8_layer0: [f32; 128] = [
    0.068650f32,
    -0.732073f32,
    -0.040361f32,
    0.322550f32,
    -0.021123f32,
    0.212518f32,
    -0.350546f32,
    0.435987f32,
    -0.111756f32,
    -0.401568f32,
    0.069548f32,
    -0.313000f32,
    0.073918f32,
    -0.373805f32,
    -0.775810f32,
    -0.124753f32,
    0.181094f32,
    -0.602641f32,
    -0.026219f32,
    -0.350112f32,
    0.020599f32,
    -0.311752f32,
    -0.476482f32,
    -0.669465f32,
    -0.310921f32,
    0.348869f32,
    -0.115984f32,
    0.154250f32,
    0.200485f32,
    -0.016689f32,
    0.020392f32,
    0.413810f32,
    0.634064f32,
    -0.627530f32,
    0.399178f32,
    -0.012284f32,
    0.472030f32,
    0.091087f32,
    -0.706100f32,
    -0.447944f32,
    -0.274226f32,
    0.445656f32,
    0.309339f32,
    0.505522f32,
    0.038496f32,
    -0.152809f32,
    0.408684f32,
    -0.068151f32,
    0.271612f32,
    0.353233f32,
    -0.150365f32,
    0.075212f32,
    -0.035096f32,
    0.346615f32,
    0.124382f32,
    0.477072f32,
    0.216288f32,
    0.070548f32,
    -0.106362f32,
    0.681613f32,
    -0.145502f32,
    -0.218631f32,
    -0.099248f32,
    -0.001983f32,
    -0.196819f32,
    -0.969045f32,
    0.063009f32,
    -0.123053f32,
    0.104875f32,
    -0.137581f32,
    -0.282933f32,
    -0.003624f32,
    -0.315659f32,
    -0.333523f32,
    -0.503000f32,
    -0.100063f32,
    -0.536711f32,
    -0.059978f32,
    -0.670248f32,
    -0.353762f32,
    0.181109f32,
    0.289715f32,
    -0.071206f32,
    0.261141f32,
    0.052796f32,
    -0.114554f32,
    -0.139214f32,
    -0.261380f32,
    0.075984f32,
    -0.647925f32,
    -0.099528f32,
    -0.677814f32,
    0.015712f32,
    -0.389385f32,
    -0.095622f32,
    -0.165117f32,
    -0.109454f32,
    -0.175240f32,
    -0.393914f32,
    0.212330f32,
    0.037822f32,
    0.248280f32,
    0.180197f32,
    0.110493f32,
    -0.525727f32,
    -0.092329f32,
    -0.524029f32,
    -0.407364f32,
    -0.542373f32,
    -0.435626f32,
    -0.912194f32,
    0.062794f32,
    0.160433f32,
    0.741485f32,
    -0.103659f32,
    -0.119327f32,
    -0.055275f32,
    0.334358f32,
    0.014713f32,
    0.046327f32,
    0.831114f32,
    -0.576682f32,
    0.354369f32,
    -0.082088f32,
    0.452331f32,
    0.039730f32,
    -0.792429f32,
    -0.385862f32,
];
static av1_tx_split_nn_bias_4x8_layer0: [f32; 16] = [
    0.238621f32,
    2.186830f32,
    1.383035f32,
    -0.867139f32,
    1.257119f32,
    -0.351571f32,
    -0.240650f32,
    -0.971692f32,
    2.744843f32,
    1.116991f32,
    0.139062f32,
    -0.165332f32,
    0.262171f32,
    -1.598153f32,
    -1.427340f32,
    -1.602306f32,
];
static av1_tx_split_nn_weights_4x8_layer1: [f32; 16] = [
    -0.367134f32,
    1.373058f32,
    -0.897039f32,
    -0.326819f32,
    -0.734030f32,
    -0.290413f32,
    -0.501249f32,
    0.505321f32,
    -0.537692f32,
    -0.767893f32,
    0.268697f32,
    0.278987f32,
    0.085082f32,
    0.614986f32,
    0.847904f32,
    0.637578f32,
];
static av1_tx_split_nn_bias_4x8_layer1: [f32; 1] = [0.20586078f32];
static mut av1_tx_split_nnconfig_4x8: NN_CONFIG = {
    let init = NN_CONFIG {
        num_inputs: 8,
        num_outputs: 1,
        num_hidden_layers: 1,
        num_hidden_nodes: [16, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        weights: [
            core::ptr::addr_of!(av1_tx_split_nn_weights_4x8_layer0).cast::<f32>(),
            core::ptr::addr_of!(av1_tx_split_nn_weights_4x8_layer1).cast::<f32>(),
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
            core::ptr::addr_of!(av1_tx_split_nn_bias_4x8_layer0).cast::<f32>(),
            core::ptr::addr_of!(av1_tx_split_nn_bias_4x8_layer1).cast::<f32>(),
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
static av1_tx_split_nn_weights_8x8_layer0: [f32; 144] = [
    0.177983f32,
    -0.938386f32,
    -0.074460f32,
    -0.221843f32,
    -0.073182f32,
    -0.295155f32,
    -0.098202f32,
    -0.279510f32,
    0.001054f32,
    -0.119319f32,
    -1.835282f32,
    -0.581507f32,
    -1.222222f32,
    -1.049006f32,
    -0.807508f32,
    -0.454252f32,
    -0.774879f32,
    -0.180607f32,
    -0.886976f32,
    -0.231971f32,
    -0.824677f32,
    -0.351872f32,
    -1.323819f32,
    0.235378f32,
    0.015331f32,
    -0.341818f32,
    0.145549f32,
    -0.348362f32,
    0.147647f32,
    -0.323400f32,
    0.047558f32,
    -0.553025f32,
    -0.295485f32,
    -0.330368f32,
    -0.530605f32,
    -0.407516f32,
    0.447740f32,
    0.782381f32,
    -0.179164f32,
    -0.584675f32,
    -0.052645f32,
    0.038656f32,
    -0.096783f32,
    0.038342f32,
    -0.170762f32,
    -0.405844f32,
    -0.552665f32,
    -0.509866f32,
    0.757204f32,
    -1.296465f32,
    0.631015f32,
    0.009265f32,
    0.646192f32,
    0.044523f32,
    0.653161f32,
    0.033820f32,
    0.849639f32,
    -0.068555f32,
    -1.036085f32,
    -0.511652f32,
    0.104693f32,
    -1.458690f32,
    0.286051f32,
    -0.089800f32,
    0.381564f32,
    -0.302640f32,
    0.304465f32,
    -0.268706f32,
    0.432603f32,
    -0.117914f32,
    -2.070031f32,
    -0.565696f32,
    -0.073027f32,
    -1.783570f32,
    -0.318144f32,
    -0.320990f32,
    -0.343966f32,
    -0.140996f32,
    -0.322977f32,
    -0.232147f32,
    -0.373210f32,
    -0.158266f32,
    -1.922305f32,
    -0.634373f32,
    0.101894f32,
    -0.221847f32,
    0.018412f32,
    -0.423887f32,
    -0.266684f32,
    -0.444930f32,
    -0.196237f32,
    0.106638f32,
    -0.065834f32,
    -0.538401f32,
    -0.280772f32,
    -0.620348f32,
    1.089957f32,
    -0.799928f32,
    0.504112f32,
    -0.165763f32,
    0.578741f32,
    -0.172653f32,
    0.547316f32,
    -0.143484f32,
    0.717220f32,
    -0.297190f32,
    -1.237854f32,
    -0.074819f32,
    -0.977304f32,
    -0.484092f32,
    -0.646427f32,
    -0.451443f32,
    -0.612126f32,
    -0.224475f32,
    -0.731608f32,
    -0.257077f32,
    -0.665857f32,
    -0.346742f32,
    -1.216372f32,
    0.227267f32,
    0.231249f32,
    -1.693073f32,
    -0.035899f32,
    0.380845f32,
    -0.058476f32,
    0.409405f32,
    -0.066679f32,
    0.406731f32,
    -0.068501f32,
    0.396748f32,
    0.639462f32,
    0.150834f32,
    -0.418659f32,
    -1.421931f32,
    0.101889f32,
    0.083573f32,
    0.129746f32,
    0.134460f32,
    0.081185f32,
    0.127420f32,
    0.083664f32,
    0.051096f32,
    1.361688f32,
    0.386093f32,
];
static av1_tx_split_nn_bias_8x8_layer0: [f32; 12] = [
    4.280443f32,
    2.218902f32,
    -0.256953f32,
    3.161431f32,
    2.082548f32,
    2.506052f32,
    2.563224f32,
    1.421976f32,
    -1.627813f32,
    -1.436085f32,
    2.297265f32,
    1.500469f32,
];
static av1_tx_split_nn_weights_8x8_layer1: [f32; 12] = [
    1.178833f32,
    -0.428527f32,
    -0.078737f32,
    0.381434f32,
    -0.466895f32,
    -0.901745f32,
    -0.766968f32,
    -0.356663f32,
    0.450146f32,
    0.509370f32,
    -0.356604f32,
    -0.443506f32,
];
static av1_tx_split_nn_bias_8x8_layer1: [f32; 1] = [-0.156294f32];
static mut av1_tx_split_nnconfig_8x8: NN_CONFIG = {
    let init = NN_CONFIG {
        num_inputs: 12,
        num_outputs: 1,
        num_hidden_layers: 1,
        num_hidden_nodes: [12, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        weights: [
            core::ptr::addr_of!(av1_tx_split_nn_weights_8x8_layer0).cast::<f32>(),
            core::ptr::addr_of!(av1_tx_split_nn_weights_8x8_layer1).cast::<f32>(),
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
            core::ptr::addr_of!(av1_tx_split_nn_bias_8x8_layer0).cast::<f32>(),
            core::ptr::addr_of!(av1_tx_split_nn_bias_8x8_layer1).cast::<f32>(),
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
static av1_tx_split_nn_weights_8x16_layer0: [f32; 512] = [
    0.374660f32,
    0.218905f32,
    -0.139779f32,
    0.212141f32,
    0.056517f32,
    0.051114f32,
    0.042860f32,
    -0.273258f32,
    -0.340809f32,
    0.138983f32,
    -0.216996f32,
    -0.241519f32,
    -0.123244f32,
    0.078577f32,
    -0.472273f32,
    -0.194201f32,
    0.125056f32,
    0.239761f32,
    -0.332782f32,
    0.174782f32,
    -0.211400f32,
    -0.129795f32,
    0.062195f32,
    0.113176f32,
    -0.008869f32,
    0.140764f32,
    0.059833f32,
    0.163826f32,
    0.359293f32,
    -0.109797f32,
    -0.022091f32,
    -0.059536f32,
    -0.188226f32,
    0.179709f32,
    0.031386f32,
    0.164790f32,
    0.214364f32,
    0.198555f32,
    0.152262f32,
    -0.242980f32,
    0.319367f32,
    -0.136902f32,
    0.046524f32,
    -0.043591f32,
    0.342178f32,
    -0.011757f32,
    -0.014286f32,
    0.072871f32,
    -0.278314f32,
    -0.345303f32,
    -0.252103f32,
    -0.107154f32,
    -0.235101f32,
    -0.106739f32,
    -0.120865f32,
    -0.160042f32,
    0.240028f32,
    0.112902f32,
    -0.141587f32,
    -0.703012f32,
    -0.136591f32,
    0.318993f32,
    -0.154417f32,
    -0.054668f32,
    0.192870f32,
    0.176166f32,
    -0.029965f32,
    0.266942f32,
    -0.178384f32,
    0.038680f32,
    0.134403f32,
    -0.002426f32,
    0.534825f32,
    -0.070923f32,
    0.413281f32,
    0.418148f32,
    0.093729f32,
    0.016454f32,
    0.305358f32,
    -0.040512f32,
    0.069904f32,
    -0.227588f32,
    -0.362220f32,
    -0.031604f32,
    -0.394901f32,
    0.071506f32,
    -0.342833f32,
    -0.142550f32,
    -0.164005f32,
    0.182600f32,
    0.213062f32,
    0.076805f32,
    0.278758f32,
    0.125613f32,
    -0.035552f32,
    0.040971f32,
    0.182785f32,
    -0.227961f32,
    -0.105413f32,
    -0.074949f32,
    -0.084629f32,
    -0.254767f32,
    0.114657f32,
    0.047121f32,
    0.195902f32,
    0.264759f32,
    0.017799f32,
    0.210230f32,
    0.150749f32,
    -0.142142f32,
    0.182494f32,
    -0.142415f32,
    -0.259782f32,
    -0.114830f32,
    -0.198826f32,
    0.000061f32,
    -0.375668f32,
    -0.276656f32,
    -0.373202f32,
    0.210298f32,
    0.422680f32,
    0.066960f32,
    0.351106f32,
    -0.209034f32,
    0.367195f32,
    -0.110274f32,
    0.115573f32,
    -0.066642f32,
    -0.389673f32,
    -0.260447f32,
    0.056949f32,
    -0.180425f32,
    0.069922f32,
    -0.153506f32,
    -0.097053f32,
    -0.111757f32,
    0.094069f32,
    0.144837f32,
    -0.052984f32,
    -0.506681f32,
    -0.034474f32,
    0.279057f32,
    -0.105025f32,
    0.006656f32,
    -0.125017f32,
    -0.114096f32,
    0.103153f32,
    -0.117402f32,
    -0.359472f32,
    0.072534f32,
    0.110291f32,
    0.003088f32,
    -0.456897f32,
    0.038331f32,
    -0.322298f32,
    0.113942f32,
    -0.119916f32,
    -0.194392f32,
    0.093167f32,
    0.193459f32,
    0.074671f32,
    0.033602f32,
    0.004440f32,
    -0.179578f32,
    -0.036637f32,
    -0.216172f32,
    -0.296530f32,
    -0.318992f32,
    0.319160f32,
    -0.066218f32,
    0.291246f32,
    0.181292f32,
    0.089914f32,
    0.025273f32,
    0.303128f32,
    0.019063f32,
    0.078545f32,
    -0.396919f32,
    0.014065f32,
    -0.122121f32,
    0.037107f32,
    -0.151886f32,
    -0.299392f32,
    -0.172207f32,
    -0.124571f32,
    -0.232553f32,
    0.102970f32,
    -0.225040f32,
    0.061059f32,
    -0.258188f32,
    -0.469871f32,
    -0.099607f32,
    -0.061524f32,
    -0.213700f32,
    0.070237f32,
    -0.289134f32,
    -0.238225f32,
    0.256403f32,
    -0.119344f32,
    0.067782f32,
    -0.398983f32,
    -0.123975f32,
    -0.200205f32,
    -0.047038f32,
    0.026569f32,
    0.031037f32,
    0.094302f32,
    -0.101239f32,
    0.433307f32,
    -0.303612f32,
    0.088537f32,
    -0.164436f32,
    0.202471f32,
    -0.048592f32,
    -0.251904f32,
    0.122577f32,
    -0.309874f32,
    -0.263405f32,
    -0.292503f32,
    0.216589f32,
    0.035378f32,
    0.136599f32,
    -0.145844f32,
    -0.018211f32,
    0.174084f32,
    -0.449941f32,
    -0.001428f32,
    0.064134f32,
    0.039652f32,
    0.111083f32,
    -0.246076f32,
    -0.204733f32,
    0.056559f32,
    -0.000123f32,
    0.104049f32,
    0.138512f32,
    -0.128309f32,
    0.087855f32,
    0.232784f32,
    0.247138f32,
    0.162766f32,
    0.154829f32,
    0.313605f32,
    -0.164115f32,
    -0.050844f32,
    0.156549f32,
    0.185279f32,
    -0.238962f32,
    -0.308281f32,
    -0.179592f32,
    -0.193262f32,
    0.201670f32,
    -0.203399f32,
    -0.096831f32,
    -0.127867f32,
    0.310674f32,
    -0.008181f32,
    0.004078f32,
    -0.211038f32,
    -0.193480f32,
    -0.185639f32,
    -0.150202f32,
    -0.204858f32,
    -0.240758f32,
    0.114268f32,
    -0.032535f32,
    -0.052403f32,
    -0.234333f32,
    -0.064072f32,
    -0.208444f32,
    -0.352853f32,
    -0.224001f32,
    -0.156330f32,
    0.215436f32,
    0.171846f32,
    0.291849f32,
    0.108832f32,
    0.046991f32,
    -0.127801f32,
    0.032485f32,
    0.141493f32,
    0.123319f32,
    -0.057250f32,
    0.315346f32,
    -0.061317f32,
    -0.465086f32,
    -0.130179f32,
    -0.217841f32,
    -0.239089f32,
    -0.073251f32,
    -0.327718f32,
    0.054905f32,
    -0.283169f32,
    -0.028900f32,
    0.071450f32,
    0.270072f32,
    0.248891f32,
    0.088052f32,
    0.253319f32,
    0.122808f32,
    0.175490f32,
    -0.147805f32,
    0.089169f32,
    -0.045457f32,
    -0.330788f32,
    0.099791f32,
    -0.137376f32,
    -0.195977f32,
    -0.350942f32,
    -0.284930f32,
    -0.559037f32,
    0.030504f32,
    0.162554f32,
    -0.199100f32,
    -0.050453f32,
    -0.131320f32,
    -0.077863f32,
    -0.066253f32,
    -0.379723f32,
    -0.424047f32,
    -0.081182f32,
    -0.252261f32,
    -0.102815f32,
    0.058240f32,
    -0.182036f32,
    0.176772f32,
    -0.070823f32,
    0.216054f32,
    -0.211533f32,
    -0.232992f32,
    0.279346f32,
    0.117984f32,
    0.236674f32,
    0.126625f32,
    -0.046220f32,
    0.044919f32,
    0.278492f32,
    0.083944f32,
    0.180512f32,
    0.217994f32,
    0.401170f32,
    -0.064417f32,
    0.011636f32,
    -0.139597f32,
    -0.050020f32,
    -0.268438f32,
    -0.032803f32,
    0.024908f32,
    -0.085713f32,
    -0.012984f32,
    -0.055192f32,
    -0.338657f32,
    0.045826f32,
    -0.312849f32,
    -0.023393f32,
    -0.168800f32,
    -0.030886f32,
    -0.131816f32,
    -0.253542f32,
    -0.104812f32,
    -0.354389f32,
    0.169464f32,
    0.094151f32,
    -0.217122f32,
    -0.456397f32,
    0.211478f32,
    0.219232f32,
    -0.155519f32,
    -0.353700f32,
    -0.264759f32,
    -0.034709f32,
    0.034409f32,
    -0.148639f32,
    -0.132850f32,
    -0.216791f32,
    -0.118492f32,
    0.173721f32,
    -0.144181f32,
    0.335028f32,
    0.176439f32,
    0.105980f32,
    0.169390f32,
    0.155615f32,
    -0.040618f32,
    -0.176029f32,
    0.155569f32,
    -0.184833f32,
    -0.171099f32,
    -0.178663f32,
    -0.032051f32,
    -0.434334f32,
    0.092238f32,
    -0.263103f32,
    0.061804f32,
    -0.172957f32,
    0.005962f32,
    -0.100176f32,
    0.125898f32,
    0.048092f32,
    -0.088141f32,
    0.247196f32,
    -0.221601f32,
    -0.114474f32,
    -0.124410f32,
    -0.156393f32,
    -0.181782f32,
    -0.083562f32,
    0.034937f32,
    0.403401f32,
    -0.046200f32,
    0.322259f32,
    0.219678f32,
    0.109850f32,
    0.051837f32,
    0.196861f32,
    -0.019118f32,
    0.248818f32,
    -0.137567f32,
    0.127862f32,
    0.052293f32,
    0.298726f32,
    0.275788f32,
    0.015344f32,
    0.058714f32,
    0.283691f32,
    -0.053794f32,
    -0.123270f32,
    -0.227761f32,
    -0.141744f32,
    -0.268515f32,
    -0.007189f32,
    -0.242117f32,
    -0.252396f32,
    -0.069017f32,
    0.034803f32,
    -0.003388f32,
    -0.262577f32,
    0.062115f32,
    -0.298393f32,
    0.215415f32,
    -0.153615f32,
    0.289902f32,
    0.085886f32,
    -0.504290f32,
    0.077178f32,
    0.150861f32,
    -0.228848f32,
    -0.261020f32,
    0.198204f32,
    0.162113f32,
    0.346418f32,
    -0.286950f32,
    0.354756f32,
    -0.226419f32,
    0.024720f32,
    0.208037f32,
    0.107286f32,
    -0.110849f32,
    0.104415f32,
    -0.207725f32,
    0.063932f32,
    -0.037748f32,
    -0.167037f32,
    -0.068282f32,
    0.320815f32,
    -0.051884f32,
    0.099989f32,
    -0.078388f32,
    0.127071f32,
    0.046675f32,
    -0.336571f32,
    -0.273080f32,
    0.264694f32,
    -0.007352f32,
    -0.093828f32,
    0.094773f32,
    -0.144434f32,
    0.091795f32,
    -0.031615f32,
    0.056914f32,
    0.064673f32,
    -0.136669f32,
    0.344734f32,
    0.225926f32,
    0.283451f32,
    -0.068354f32,
    0.030572f32,
    0.180784f32,
    -0.378047f32,
    -0.092962f32,
    -0.083291f32,
    0.038970f32,
    0.052094f32,
    -0.017932f32,
    0.216302f32,
    -0.184396f32,
    0.079888f32,
    0.210406f32,
    -0.020627f32,
    0.244744f32,
    0.336972f32,
    -0.182914f32,
    -0.220976f32,
    -0.304225f32,
    -0.330974f32,
    -0.370868f32,
    -0.084935f32,
    -0.136489f32,
    -0.210082f32,
    -0.188088f32,
    -0.408768f32,
    0.184693f32,
];
static av1_tx_split_nn_bias_8x16_layer0: [f32; 64] = [
    -0.274107f32,
    0.445751f32,
    0.234359f32,
    0.291593f32,
    0.163298f32,
    0.183707f32,
    -0.548839f32,
    -0.190779f32,
    -0.163346f32,
    -0.669028f32,
    0.399209f32,
    -0.354974f32,
    0.000000f32,
    -0.254630f32,
    0.220149f32,
    0.371104f32,
    0.789759f32,
    0.270300f32,
    0.195126f32,
    -0.206958f32,
    0.917708f32,
    -0.256232f32,
    1.131933f32,
    1.178944f32,
    0.461270f32,
    0.246169f32,
    -0.818614f32,
    -0.111986f32,
    0.759355f32,
    0.154889f32,
    0.470299f32,
    -1.025250f32,
    0.678678f32,
    0.959346f32,
    -0.164105f32,
    0.544079f32,
    -0.448733f32,
    0.649221f32,
    -0.536672f32,
    0.962758f32,
    -0.256427f32,
    0.808664f32,
    -0.118694f32,
    0.684873f32,
    -0.015635f32,
    -0.046469f32,
    0.075481f32,
    0.412647f32,
    0.454456f32,
    -0.107169f32,
    0.775235f32,
    -0.261629f32,
    -1.194849f32,
    0.010093f32,
    -0.231289f32,
    0.658286f32,
    -0.769320f32,
    0.564545f32,
    0.482962f32,
    -0.131378f32,
    -0.255844f32,
    -0.078400f32,
    0.476752f32,
    0.643001f32,
];
static av1_tx_split_nn_weights_8x16_layer1: [f32; 64] = [
    -0.145065f32,
    -0.145101f32,
    0.174786f32,
    0.196692f32,
    0.102025f32,
    -0.087735f32,
    0.386353f32,
    -0.660539f32,
    -0.183940f32,
    0.490045f32,
    -0.276404f32,
    -0.145669f32,
    0.209846f32,
    -0.085574f32,
    -0.156821f32,
    -0.377450f32,
    -0.950010f32,
    0.450709f32,
    -0.108545f32,
    -0.261181f32,
    1.435606f32,
    -0.176621f32,
    -1.158548f32,
    2.035680f32,
    0.218069f32,
    -0.138629f32,
    0.305958f32,
    -0.277194f32,
    -0.602468f32,
    0.203873f32,
    0.120720f32,
    0.216095f32,
    -0.434502f32,
    -0.579746f32,
    -0.239450f32,
    0.755529f32,
    0.545643f32,
    0.232091f32,
    0.330169f32,
    0.988136f32,
    -0.070465f32,
    -0.345584f32,
    -0.162455f32,
    -0.617064f32,
    0.123881f32,
    -0.201098f32,
    0.222756f32,
    0.112932f32,
    0.048647f32,
    -0.147890f32,
    0.394584f32,
    -0.262148f32,
    0.280564f32,
    -0.195432f32,
    -0.047515f32,
    1.133410f32,
    0.255415f32,
    -0.299032f32,
    -0.397807f32,
    -0.153246f32,
    -0.256734f32,
    0.177370f32,
    0.213522f32,
    -0.530158f32,
];
static av1_tx_split_nn_bias_8x16_layer1: [f32; 1] = [0.14910713f32];
static mut av1_tx_split_nnconfig_8x16: NN_CONFIG = {
    let init = NN_CONFIG {
        num_inputs: 8,
        num_outputs: 1,
        num_hidden_layers: 1,
        num_hidden_nodes: [64, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        weights: [
            core::ptr::addr_of!(av1_tx_split_nn_weights_8x16_layer0).cast::<f32>(),
            core::ptr::addr_of!(av1_tx_split_nn_weights_8x16_layer1).cast::<f32>(),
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
            core::ptr::addr_of!(av1_tx_split_nn_bias_8x16_layer0).cast::<f32>(),
            core::ptr::addr_of!(av1_tx_split_nn_bias_8x16_layer1).cast::<f32>(),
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
static av1_tx_split_nn_weights_16x16_layer0: [f32; 288] = [
    -0.177215f32,
    -0.297166f32,
    0.299924f32,
    0.207878f32,
    0.216871f32,
    0.173264f32,
    0.295464f32,
    0.048395f32,
    0.154731f32,
    0.305880f32,
    0.056787f32,
    -0.166617f32,
    0.115653f32,
    -0.529477f32,
    -0.073995f32,
    -0.211746f32,
    -0.018169f32,
    0.000788f32,
    -0.024940f32,
    -0.007055f32,
    0.001392f32,
    0.021678f32,
    -1.594600f32,
    -0.099593f32,
    0.332930f32,
    0.103574f32,
    0.158249f32,
    0.182601f32,
    0.332665f32,
    0.226207f32,
    -0.139566f32,
    0.185531f32,
    0.099074f32,
    -0.185654f32,
    -0.203121f32,
    -0.285678f32,
    -0.313453f32,
    -0.294452f32,
    -0.143707f32,
    -0.031265f32,
    -0.453030f32,
    -0.061874f32,
    -0.066150f32,
    -0.099058f32,
    -0.458879f32,
    0.127544f32,
    0.338314f32,
    -0.161350f32,
    0.030091f32,
    -0.075528f32,
    0.004320f32,
    0.353690f32,
    -0.013480f32,
    -0.420402f32,
    -0.004659f32,
    -0.329401f32,
    -0.001745f32,
    0.227384f32,
    -0.055183f32,
    0.121405f32,
    0.160340f32,
    0.143603f32,
    -0.221813f32,
    0.079107f32,
    -0.657639f32,
    -0.084348f32,
    -0.303414f32,
    0.046774f32,
    -0.367679f32,
    0.060005f32,
    0.168645f32,
    0.084421f32,
    -0.133625f32,
    0.301375f32,
    0.079412f32,
    -0.419303f32,
    0.017235f32,
    0.068637f32,
    0.018384f32,
    -0.428325f32,
    -0.019753f32,
    0.149444f32,
    -0.474836f32,
    -0.287162f32,
    0.198083f32,
    0.028292f32,
    -0.299092f32,
    -0.005849f32,
    -0.256245f32,
    0.233277f32,
    -0.217561f32,
    -0.264003f32,
    0.269411f32,
    0.207032f32,
    -0.339411f32,
    -0.198431f32,
    -0.028521f32,
    0.158076f32,
    0.177116f32,
    0.345702f32,
    -0.145132f32,
    0.064623f32,
    -0.090867f32,
    0.288816f32,
    -0.263198f32,
    -0.071028f32,
    -0.044546f32,
    0.380017f32,
    -0.014100f32,
    -0.271192f32,
    -0.318559f32,
    0.129015f32,
    -0.050314f32,
    -0.093355f32,
    -0.578498f32,
    0.099090f32,
    -0.133080f32,
    -0.029975f32,
    -0.059828f32,
    -0.157765f32,
    -0.321153f32,
    -0.343671f32,
    -0.242959f32,
    0.128304f32,
    0.017170f32,
    0.072787f32,
    -0.475838f32,
    -0.003806f32,
    -0.068615f32,
    0.150556f32,
    -0.159903f32,
    -0.416513f32,
    0.218794f32,
    -0.290456f32,
    -0.084569f32,
    -0.170014f32,
    -0.044414f32,
    -0.153069f32,
    -0.077329f32,
    -0.089747f32,
    -0.096526f32,
    0.537952f32,
    0.134725f32,
    -0.006469f32,
    -0.323335f32,
    -0.168183f32,
    -0.107163f32,
    -0.139954f32,
    0.011286f32,
    -0.021712f32,
    -0.513992f32,
    0.259135f32,
    -0.319808f32,
    0.077811f32,
    0.104613f32,
    0.370571f32,
    0.185244f32,
    0.065530f32,
    -0.091098f32,
    -0.573741f32,
    0.111934f32,
    0.437417f32,
    -0.123691f32,
    0.220641f32,
    -0.024783f32,
    -0.149460f32,
    -0.354185f32,
    -0.134127f32,
    0.038015f32,
    -0.380596f32,
    0.250980f32,
    0.142208f32,
    0.135170f32,
    -0.131129f32,
    -0.357556f32,
    -0.530945f32,
    0.159672f32,
    -0.147025f32,
    -0.377829f32,
    -0.504508f32,
    -0.492870f32,
    0.020753f32,
    0.142818f32,
    0.025172f32,
    0.086140f32,
    0.091283f32,
    0.087491f32,
    -0.186415f32,
    0.177785f32,
    -0.195121f32,
    -1.191148f32,
    -0.477102f32,
    0.023371f32,
    0.227004f32,
    -0.023502f32,
    -0.242913f32,
    -0.074398f32,
    -0.153480f32,
    0.162900f32,
    0.415509f32,
    -0.162565f32,
    -0.131709f32,
    -0.258852f32,
    -0.252027f32,
    -0.080845f32,
    -0.330274f32,
    0.021874f32,
    0.232398f32,
    0.069277f32,
    0.220567f32,
    -0.024237f32,
    -0.366771f32,
    0.081673f32,
    -0.429906f32,
    -0.302170f32,
    0.061045f32,
    0.352777f32,
    -0.230376f32,
    0.408153f32,
    0.064758f32,
    0.142051f32,
    0.007219f32,
    0.622878f32,
    0.212577f32,
    0.036489f32,
    0.081150f32,
    -0.284767f32,
    0.107763f32,
    -0.529786f32,
    -0.072190f32,
    -0.300421f32,
    -0.287959f32,
    -0.568900f32,
    0.011547f32,
    -0.131696f32,
    -0.356854f32,
    -0.587962f32,
    -0.026598f32,
    0.405829f32,
    0.057565f32,
    0.414265f32,
    -0.159155f32,
    0.221456f32,
    0.146314f32,
    0.265776f32,
    -0.006516f32,
    0.473978f32,
    -0.186431f32,
    0.288672f32,
    -0.060437f32,
    0.083380f32,
    -0.205641f32,
    0.360016f32,
    0.222041f32,
    0.420011f32,
    0.024579f32,
    0.377546f32,
    0.250380f32,
    -0.069900f32,
    0.296743f32,
    0.073532f32,
    -0.243225f32,
    -0.374987f32,
    -0.387288f32,
    -0.237255f32,
    -0.287013f32,
    0.417831f32,
    -0.252988f32,
    -0.257652f32,
    -0.066775f32,
    -0.253926f32,
    0.057841f32,
    0.346133f32,
    -0.157797f32,
    -0.406028f32,
    -0.286893f32,
    0.274507f32,
    -0.452561f32,
    0.143381f32,
    -0.097755f32,
    0.021242f32,
    0.034561f32,
    0.044115f32,
    0.004065f32,
    0.066729f32,
    0.043558f32,
    0.102991f32,
    -0.477574f32,
];
static av1_tx_split_nn_bias_16x16_layer0: [f32; 24] = [
    -0.479033f32,
    1.467402f32,
    -0.366291f32,
    0.372511f32,
    0.715322f32,
    -0.605500f32,
    0.176848f32,
    0.032318f32,
    0.237429f32,
    -0.046047f32,
    0.452082f32,
    0.451805f32,
    -0.822845f32,
    0.636762f32,
    -0.057350f32,
    1.163978f32,
    0.728287f32,
    0.603654f32,
    -0.245519f32,
    -0.893569f32,
    -1.428185f32,
    0.808870f32,
    -0.076159f32,
    1.231976f32,
];
static av1_tx_split_nn_weights_16x16_layer1: [f32; 24] = [
    -0.176161f32,
    1.670188f32,
    -0.180755f32,
    -0.321326f32,
    0.249728f32,
    -0.170504f32,
    -0.538432f32,
    0.033893f32,
    0.149842f32,
    0.404140f32,
    -0.377812f32,
    0.338838f32,
    -0.176091f32,
    0.249844f32,
    -0.362533f32,
    1.412460f32,
    0.196862f32,
    0.278194f32,
    -0.140444f32,
    0.297746f32,
    0.172533f32,
    0.116470f32,
    -0.151656f32,
    -0.603250f32,
];
static av1_tx_split_nn_bias_16x16_layer1: [f32; 1] = [0.184803f32];
static mut av1_tx_split_nnconfig_16x16: NN_CONFIG = {
    let init = NN_CONFIG {
        num_inputs: 12,
        num_outputs: 1,
        num_hidden_layers: 1,
        num_hidden_nodes: [24, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        weights: [
            core::ptr::addr_of!(av1_tx_split_nn_weights_16x16_layer0).cast::<f32>(),
            core::ptr::addr_of!(av1_tx_split_nn_weights_16x16_layer1).cast::<f32>(),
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
            core::ptr::addr_of!(av1_tx_split_nn_bias_16x16_layer0).cast::<f32>(),
            core::ptr::addr_of!(av1_tx_split_nn_bias_16x16_layer1).cast::<f32>(),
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
static av1_tx_split_nn_weights_32x32_layer0: [f32; 384] = [
    -0.439303f32,
    0.004813f32,
    -0.365052f32,
    -0.116868f32,
    -0.356716f32,
    -0.196537f32,
    -0.196770f32,
    -0.076096f32,
    0.357004f32,
    -0.044909f32,
    -0.112910f32,
    -0.129081f32,
    0.156725f32,
    -0.386346f32,
    0.038971f32,
    0.160696f32,
    0.204923f32,
    -0.384333f32,
    -0.319546f32,
    0.028179f32,
    -0.250524f32,
    -0.289669f32,
    -0.284138f32,
    -0.258963f32,
    -0.180854f32,
    -0.000807f32,
    -0.029620f32,
    -0.353134f32,
    0.212408f32,
    0.141414f32,
    0.303016f32,
    0.098066f32,
    0.482455f32,
    0.036069f32,
    -0.166279f32,
    0.210119f32,
    -0.086337f32,
    -0.023550f32,
    -0.250796f32,
    -0.183945f32,
    -0.393856f32,
    0.170608f32,
    -0.306403f32,
    0.026318f32,
    -0.277296f32,
    0.092684f32,
    -0.033584f32,
    -0.018371f32,
    -0.025043f32,
    -0.257659f32,
    -0.139163f32,
    -0.206949f32,
    -0.190105f32,
    0.028053f32,
    0.361851f32,
    -0.364726f32,
    -0.096771f32,
    -0.184166f32,
    -0.433228f32,
    -0.182191f32,
    -0.097051f32,
    0.259172f32,
    0.016432f32,
    0.259358f32,
    0.145059f32,
    0.037196f32,
    0.091581f32,
    -0.219644f32,
    0.140384f32,
    -0.446837f32,
    -0.234531f32,
    0.149508f32,
    -0.083429f32,
    0.186189f32,
    -0.099890f32,
    -0.111277f32,
    0.495214f32,
    0.085053f32,
    -0.266613f32,
    -0.051366f32,
    0.148593f32,
    0.111875f32,
    0.077787f32,
    -0.371653f32,
    -0.146157f32,
    -0.229235f32,
    0.076203f32,
    0.488975f32,
    0.096771f32,
    -0.009483f32,
    0.192985f32,
    0.246273f32,
    -0.192671f32,
    -0.557890f32,
    -0.292650f32,
    -0.088907f32,
    -0.106892f32,
    -0.329659f32,
    0.012105f32,
    -0.359326f32,
    0.170723f32,
    -0.004357f32,
    0.171593f32,
    -0.478768f32,
    -0.236016f32,
    -0.035077f32,
    0.133731f32,
    0.137962f32,
    -0.397926f32,
    -0.155164f32,
    -0.276709f32,
    -0.186602f32,
    -0.258301f32,
    0.036965f32,
    -0.649359f32,
    0.127605f32,
    0.097930f32,
    0.182775f32,
    -0.313324f32,
    0.053349f32,
    0.204203f32,
    -0.222948f32,
    -0.059008f32,
    -0.049759f32,
    -0.056848f32,
    0.087497f32,
    -0.039987f32,
    -0.055042f32,
    -0.041623f32,
    -0.078424f32,
    -0.317291f32,
    -0.191398f32,
    0.632147f32,
    0.221825f32,
    0.268394f32,
    -0.096357f32,
    0.442545f32,
    -0.007117f32,
    -0.036125f32,
    0.000525f32,
    0.088092f32,
    -0.203653f32,
    0.086925f32,
    0.439141f32,
    0.329889f32,
    -0.370050f32,
    -0.194306f32,
    -0.207430f32,
    0.132779f32,
    -0.217614f32,
    -0.039444f32,
    -0.053019f32,
    -0.260725f32,
    -0.116563f32,
    -0.271048f32,
    0.283737f32,
    -0.007300f32,
    0.062257f32,
    -0.347865f32,
    -0.296767f32,
    -0.359123f32,
    0.230459f32,
    -0.189117f32,
    -0.087622f32,
    -0.561091f32,
    0.184182f32,
    -0.044980f32,
    0.012643f32,
    0.241672f32,
    0.050272f32,
    -0.204851f32,
    -0.159285f32,
    -0.064081f32,
    -0.118666f32,
    -0.269471f32,
    0.231668f32,
    0.135749f32,
    -0.131162f32,
    0.062760f32,
    0.100949f32,
    0.074967f32,
    -0.056918f32,
    0.251707f32,
    0.034098f32,
    0.341290f32,
    -0.105027f32,
    0.313246f32,
    -0.092679f32,
    -0.014632f32,
    -0.390967f32,
    0.136881f32,
    -0.241554f32,
    0.097674f32,
    0.110832f32,
    -0.390245f32,
    0.017654f32,
    -0.506222f32,
    0.065252f32,
    0.244834f32,
    -0.171352f32,
    -0.331702f32,
    0.111043f32,
    0.125217f32,
    -0.058116f32,
    -0.382595f32,
    -0.052545f32,
    0.114261f32,
    -0.493617f32,
    0.243984f32,
    -0.171053f32,
    0.165009f32,
    -0.063020f32,
    0.096502f32,
    0.341339f32,
    -0.013443f32,
    0.056372f32,
    0.339284f32,
    0.398376f32,
    0.389409f32,
    0.257252f32,
    0.517368f32,
    0.078856f32,
    0.087716f32,
    -0.171092f32,
    0.227461f32,
    0.125307f32,
    -0.054423f32,
    -0.143161f32,
    0.224041f32,
    -0.086477f32,
    -0.092548f32,
    0.072392f32,
    -0.061608f32,
    0.258347f32,
    0.147033f32,
    -0.478244f32,
    -0.204869f32,
    0.038552f32,
    -0.144563f32,
    0.224087f32,
    -0.296705f32,
    0.153889f32,
    -0.064624f32,
    0.085265f32,
    -0.103826f32,
    0.127971f32,
    0.019965f32,
    0.111937f32,
    -0.074187f32,
    -0.029518f32,
    -0.127305f32,
    -0.012210f32,
    0.042714f32,
    0.070052f32,
    -0.202360f32,
    0.348144f32,
    -0.132097f32,
    -0.209585f32,
    -0.248286f32,
    -0.065774f32,
    -0.089482f32,
    -0.133226f32,
    0.325430f32,
    -0.013468f32,
    -0.406090f32,
    -0.144936f32,
    0.208620f32,
    0.343445f32,
    -0.059639f32,
    0.114857f32,
    -0.069431f32,
    -0.218725f32,
    0.190575f32,
    -0.368101f32,
    0.030030f32,
    0.062815f32,
    -0.239369f32,
    -0.537852f32,
    0.022487f32,
    0.023038f32,
    0.190788f32,
    0.040123f32,
    -0.004304f32,
    0.060749f32,
    -0.108929f32,
    0.136796f32,
    -0.542875f32,
    -0.227074f32,
    -0.182244f32,
    0.082559f32,
    0.019149f32,
    0.178854f32,
    0.120284f32,
    0.009070f32,
    0.068268f32,
    -0.544822f32,
    0.120536f32,
    0.354028f32,
    -0.119890f32,
    -0.122055f32,
    -0.405335f32,
    0.122341f32,
    -0.304412f32,
    0.062405f32,
    -0.302568f32,
    -0.276505f32,
    -0.120915f32,
    -0.221841f32,
    0.282007f32,
    -0.253971f32,
    0.059517f32,
    -0.144976f32,
    0.149391f32,
    -0.047355f32,
    -0.167742f32,
    -0.392333f32,
    -0.041132f32,
    0.342135f32,
    0.017485f32,
    0.021038f32,
    -0.023728f32,
    -0.192181f32,
    -0.103996f32,
    0.092873f32,
    -0.114365f32,
    -0.397732f32,
    -0.065421f32,
    0.053084f32,
    0.035201f32,
    0.053019f32,
    -0.105377f32,
    -0.039500f32,
    0.131904f32,
    -0.123911f32,
    -0.390328f32,
    -0.125198f32,
    -0.000126f32,
    0.014864f32,
    -0.220187f32,
    0.084056f32,
    -0.492155f32,
    -0.164979f32,
    0.133592f32,
    0.121519f32,
    -0.240813f32,
    0.186680f32,
    0.118673f32,
    0.235006f32,
    -0.239894f32,
    -0.185759f32,
    -0.336992f32,
    0.209620f32,
    -0.298845f32,
    0.127803f32,
    -0.083992f32,
    0.194340f32,
    -0.245378f32,
    0.212308f32,
    0.142512f32,
    -0.163324f32,
    0.383495f32,
    0.291065f32,
    0.286620f32,
    -0.239957f32,
    0.225127f32,
    -0.174424f32,
    0.297231f32,
    -0.045434f32,
    0.156444f32,
    -0.184273f32,
    -0.204567f32,
    0.202551f32,
    0.370019f32,
    -0.073910f32,
    0.344897f32,
    0.063100f32,
    0.338547f32,
    -0.099145f32,
    0.391863f32,
    -0.214244f32,
    -0.241734f32,
    -0.281851f32,
    -0.035133f32,
    -0.153157f32,
];
static av1_tx_split_nn_bias_32x32_layer0: [f32; 32] = [
    0.143343f32,
    -0.021982f32,
    -0.314939f32,
    0.170867f32,
    -0.081248f32,
    0.125758f32,
    -0.355762f32,
    0.279798f32,
    1.027712f32,
    -0.434660f32,
    1.072005f32,
    0.668893f32,
    -0.031216f32,
    -0.528650f32,
    0.328349f32,
    0.543645f32,
    -0.188810f32,
    0.221110f32,
    -1.638637f32,
    0.058045f32,
    -1.731105f32,
    -0.444284f32,
    0.513693f32,
    0.890025f32,
    0.160288f32,
    0.393312f32,
    0.332856f32,
    -0.080767f32,
    0.299822f32,
    0.235876f32,
    0.254942f32,
    -0.017796f32,
];
static av1_tx_split_nn_weights_32x32_layer1: [f32; 32] = [
    -0.090326f32,
    -0.267553f32,
    -0.026071f32,
    0.100912f32,
    0.279137f32,
    0.079064f32,
    -0.074885f32,
    0.053804f32,
    0.736810f32,
    -0.031693f32,
    -0.970514f32,
    0.174069f32,
    0.095940f32,
    -0.065047f32,
    0.052911f32,
    0.176728f32,
    -0.058274f32,
    0.148364f32,
    -0.162210f32,
    0.093875f32,
    -0.367663f32,
    0.020876f32,
    0.137280f32,
    -1.099116f32,
    0.146854f32,
    0.075590f32,
    0.228534f32,
    0.141993f32,
    0.072143f32,
    0.101421f32,
    -0.068547f32,
    -0.154148f32,
];
static av1_tx_split_nn_bias_32x32_layer1: [f32; 1] = [0.316622f32];
static mut av1_tx_split_nnconfig_32x32: NN_CONFIG = {
    let init = NN_CONFIG {
        num_inputs: 12,
        num_outputs: 1,
        num_hidden_layers: 1,
        num_hidden_nodes: [32, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        weights: [
            core::ptr::addr_of!(av1_tx_split_nn_weights_32x32_layer0).cast::<f32>(),
            core::ptr::addr_of!(av1_tx_split_nn_weights_32x32_layer1).cast::<f32>(),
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
            core::ptr::addr_of!(av1_tx_split_nn_bias_32x32_layer0).cast::<f32>(),
            core::ptr::addr_of!(av1_tx_split_nn_bias_32x32_layer1).cast::<f32>(),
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
static av1_tx_split_nn_weights_64x64_layer0: [f32; 384] = [
    -0.006828f32,
    0.149944f32,
    -0.017614f32,
    -0.044599f32,
    -0.024517f32,
    0.507698f32,
    0.001039f32,
    0.037164f32,
    0.015091f32,
    -0.306620f32,
    -0.162047f32,
    -0.369440f32,
    0.396310f32,
    0.087121f32,
    0.208609f32,
    -0.083068f32,
    0.493774f32,
    0.217682f32,
    0.377393f32,
    0.172879f32,
    0.397422f32,
    0.078919f32,
    0.741350f32,
    0.064169f32,
    -0.099989f32,
    -0.192983f32,
    -0.278230f32,
    -0.310048f32,
    -0.439965f32,
    -0.226698f32,
    -0.436596f32,
    -0.007551f32,
    -0.396721f32,
    0.153570f32,
    -0.190838f32,
    -0.071869f32,
    0.048799f32,
    -0.301301f32,
    -0.005015f32,
    0.500480f32,
    -0.030622f32,
    -0.559095f32,
    -0.032634f32,
    -0.054160f32,
    -0.056979f32,
    -0.456545f32,
    0.306536f32,
    -0.411323f32,
    -0.005366f32,
    -0.069496f32,
    0.019990f32,
    0.327931f32,
    -0.002516f32,
    0.393190f32,
    0.001759f32,
    0.035093f32,
    -0.030302f32,
    -0.528984f32,
    0.174781f32,
    0.241462f32,
    -0.415427f32,
    -0.164502f32,
    0.143065f32,
    -0.122595f32,
    0.082049f32,
    -0.143346f32,
    0.055642f32,
    -0.124701f32,
    0.004050f32,
    -0.216235f32,
    -2.681730f32,
    0.101658f32,
    0.381239f32,
    0.465936f32,
    0.331154f32,
    0.301708f32,
    -0.360171f32,
    0.054886f32,
    -0.118658f32,
    0.287921f32,
    0.277859f32,
    0.203784f32,
    0.247809f32,
    0.656924f32,
    -0.354628f32,
    0.315081f32,
    0.105108f32,
    -0.510179f32,
    0.059267f32,
    0.061386f32,
    0.076423f32,
    0.347119f32,
    0.100134f32,
    0.028402f32,
    -0.118621f32,
    -0.238689f32,
    0.080141f32,
    -0.138863f32,
    0.009009f32,
    -0.100526f32,
    -0.138875f32,
    0.066992f32,
    0.005949f32,
    0.564336f32,
    0.046994f32,
    0.004655f32,
    0.366047f32,
    0.014695f32,
    -0.146928f32,
    -0.024665f32,
    -0.440357f32,
    -0.109395f32,
    0.527231f32,
    -0.020925f32,
    -0.227236f32,
    -0.068141f32,
    0.282009f32,
    0.040192f32,
    -0.267100f32,
    0.229228f32,
    0.133861f32,
    0.338706f32,
    -0.030178f32,
    -0.040919f32,
    -0.026343f32,
    -0.330338f32,
    -0.066931f32,
    -0.110580f32,
    -0.072056f32,
    0.599457f32,
    -0.020738f32,
    0.169200f32,
    0.836240f32,
    -0.157548f32,
    0.386273f32,
    0.002404f32,
    0.329410f32,
    -0.007020f32,
    0.351705f32,
    -0.041259f32,
    0.388861f32,
    0.003899f32,
    0.582627f32,
    0.023572f32,
    0.409912f32,
    -0.158472f32,
    0.536383f32,
    0.525093f32,
    0.604247f32,
    0.439159f32,
    0.692832f32,
    0.046272f32,
    0.590367f32,
    -0.082166f32,
    0.262357f32,
    0.478671f32,
    0.031935f32,
    0.042675f32,
    0.120002f32,
    0.398616f32,
    -0.078967f32,
    0.227986f32,
    -0.044679f32,
    0.151061f32,
    -0.085564f32,
    0.220205f32,
    -0.265606f32,
    -0.203623f32,
    0.204719f32,
    -0.125922f32,
    0.038544f32,
    -0.269379f32,
    0.025866f32,
    0.109967f32,
    0.019064f32,
    -0.237297f32,
    -0.309746f32,
    -0.329118f32,
    -0.278368f32,
    -0.063859f32,
    0.278496f32,
    0.018620f32,
    0.209971f32,
    0.296250f32,
    0.142850f32,
    0.288689f32,
    0.137084f32,
    0.130517f32,
    0.128171f32,
    -0.155396f32,
    -0.008449f32,
    -0.099845f32,
    0.173455f32,
    -0.059909f32,
    -0.147318f32,
    0.102851f32,
    -0.251389f32,
    -0.001448f32,
    0.103907f32,
    0.297273f32,
    -0.027846f32,
    0.028260f32,
    -0.382601f32,
    0.346695f32,
    -0.601641f32,
    0.162366f32,
    -0.477495f32,
    -0.042731f32,
    -0.387871f32,
    -0.051791f32,
    -0.401498f32,
    -0.048446f32,
    -0.456270f32,
    -0.062287f32,
    0.493919f32,
    0.003008f32,
    0.099917f32,
    -0.358525f32,
    -0.094903f32,
    -0.022811f32,
    -0.062259f32,
    0.019455f32,
    -0.050644f32,
    0.020041f32,
    -0.132912f32,
    -0.061578f32,
    -3.083691f32,
    -0.014961f32,
    -0.129115f32,
    -0.710559f32,
    0.157213f32,
    -0.844037f32,
    -0.121991f32,
    -0.943386f32,
    -0.231269f32,
    -0.003462f32,
    0.331478f32,
    -0.132703f32,
    -1.285993f32,
    -0.120957f32,
    -0.373755f32,
    -0.322609f32,
    0.309059f32,
    -0.131523f32,
    -0.118334f32,
    -0.063805f32,
    -0.104251f32,
    0.012166f32,
    -0.094699f32,
    -0.283753f32,
    0.128168f32,
    -0.526929f32,
    -0.050331f32,
    0.186153f32,
    0.005913f32,
    -0.221236f32,
    0.036363f32,
    0.160909f32,
    -0.001342f32,
    -0.382749f32,
    0.037820f32,
    0.281689f32,
    -0.024275f32,
    0.028854f32,
    0.318291f32,
    0.318526f32,
    0.035778f32,
    0.034031f32,
    0.189663f32,
    -0.293367f32,
    0.082022f32,
    0.127923f32,
    0.078866f32,
    -0.081361f32,
    -0.268117f32,
    0.246675f32,
    0.248605f32,
    -0.215479f32,
    -0.073084f32,
    0.496140f32,
    -0.067327f32,
    0.396237f32,
    -0.120739f32,
    0.033752f32,
    -0.044120f32,
    -0.218941f32,
    -0.028078f32,
    0.195132f32,
    -0.040400f32,
    0.281604f32,
    -0.100471f32,
    0.415207f32,
    -0.258503f32,
    -0.429749f32,
    0.150569f32,
    -0.010859f32,
    0.136448f32,
    0.026589f32,
    0.148466f32,
    0.110764f32,
    0.380967f32,
    0.009177f32,
    0.103075f32,
    0.116417f32,
    0.226273f32,
    -0.327746f32,
    0.169346f32,
    0.284553f32,
    -0.094986f32,
    0.312745f32,
    -0.147840f32,
    0.025062f32,
    -0.494482f32,
    0.112388f32,
    -0.213962f32,
    0.107050f32,
    -0.433371f32,
    -0.096276f32,
    -0.244835f32,
    -0.003518f32,
    -0.459148f32,
    -0.145080f32,
    0.017150f32,
    0.042846f32,
    -0.237479f32,
    0.104746f32,
    0.158677f32,
    0.358937f32,
    0.099921f32,
    0.277109f32,
    0.012410f32,
    -0.062897f32,
    0.116130f32,
    0.255309f32,
    0.341628f32,
    0.145002f32,
    -0.429344f32,
    -0.016433f32,
    -0.068985f32,
    0.285194f32,
    -0.286719f32,
    -0.018298f32,
    -0.179369f32,
    -0.194655f32,
    -0.165380f32,
    0.026071f32,
    -0.428268f32,
    -0.379929f32,
    -0.727543f32,
    0.179610f32,
    -0.963979f32,
    -0.042026f32,
    -0.616202f32,
    0.133401f32,
    -0.784966f32,
    0.061205f32,
    -0.713357f32,
    0.129795f32,
    0.120512f32,
    -0.339545f32,
    0.353557f32,
    0.114906f32,
    -0.329813f32,
    -0.209987f32,
    0.085410f32,
    0.214313f32,
    -0.122082f32,
    0.335770f32,
    -0.020937f32,
    0.202456f32,
    0.289023f32,
    -0.421186f32,
    0.337905f32,
    0.407663f32,
    0.132771f32,
    0.071734f32,
    0.213914f32,
    0.128595f32,
    0.302659f32,
    -0.209501f32,
    0.217756f32,
    0.253079f32,
    -0.089505f32,
    -0.205614f32,
];
static av1_tx_split_nn_bias_64x64_layer0: [f32; 32] = [
    0.296914f32,
    -1.826816f32,
    0.346130f32,
    0.969520f32,
    -0.528154f32,
    1.175862f32,
    -0.075985f32,
    -0.097323f32,
    -0.233059f32,
    0.004846f32,
    0.401279f32,
    -2.272435f32,
    0.086257f32,
    0.414162f32,
    -0.194786f32,
    -0.233887f32,
    -0.113215f32,
    -2.453546f32,
    0.861214f32,
    0.298361f32,
    0.267397f32,
    -0.158557f32,
    -0.119911f32,
    -0.098134f32,
    -0.339263f32,
    0.385871f32,
    -0.678123f32,
    0.263218f32,
    0.251611f32,
    -1.155773f32,
    -0.365437f32,
    0.229255f32,
];
static av1_tx_split_nn_weights_64x64_layer1: [f32; 32] = [
    0.502104f32,
    -0.708023f32,
    0.419648f32,
    1.583418f32,
    0.419355f32,
    -1.462981f32,
    -0.439623f32,
    0.405691f32,
    0.823257f32,
    0.061654f32,
    0.750875f32,
    0.775031f32,
    -0.387909f32,
    0.447385f32,
    0.284690f32,
    0.353262f32,
    -0.224347f32,
    0.832864f32,
    -1.708491f32,
    -1.042447f32,
    -0.272829f32,
    0.540640f32,
    0.310509f32,
    0.723745f32,
    0.245592f32,
    -0.218417f32,
    -0.597987f32,
    -0.362301f32,
    0.702217f32,
    -0.692614f32,
    0.207812f32,
    0.513560f32,
];
static av1_tx_split_nn_bias_64x64_layer1: [f32; 1] = [-0.2307045f32];
static mut av1_tx_split_nnconfig_64x64: NN_CONFIG = {
    let init = NN_CONFIG {
        num_inputs: 12,
        num_outputs: 1,
        num_hidden_layers: 1,
        num_hidden_nodes: [32, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        weights: [
            core::ptr::addr_of!(av1_tx_split_nn_weights_64x64_layer0).cast::<f32>(),
            core::ptr::addr_of!(av1_tx_split_nn_weights_64x64_layer1).cast::<f32>(),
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
            core::ptr::addr_of!(av1_tx_split_nn_bias_64x64_layer0).cast::<f32>(),
            core::ptr::addr_of!(av1_tx_split_nn_bias_64x64_layer1).cast::<f32>(),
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
static av1_tx_split_nn_weights_4x16_layer0: [f32; 128] = [
    -1.344184f32,
    -1.454625f32,
    -0.703110f32,
    -0.140570f32,
    -0.841536f32,
    -0.068131f32,
    -2.128968f32,
    -0.655518f32,
    0.432180f32,
    0.879752f32,
    -0.222211f32,
    0.061615f32,
    -0.230969f32,
    0.569496f32,
    1.424188f32,
    0.598063f32,
    -0.436005f32,
    -0.737606f32,
    -0.137875f32,
    -0.085730f32,
    -0.076512f32,
    -0.583101f32,
    -0.937377f32,
    -0.203556f32,
    -0.215797f32,
    -0.015361f32,
    -0.124098f32,
    -0.411917f32,
    0.340441f32,
    -0.331752f32,
    -0.472607f32,
    -0.097714f32,
    -0.930572f32,
    -1.354713f32,
    -0.550724f32,
    0.176212f32,
    -0.636060f32,
    0.183271f32,
    -0.610212f32,
    0.345895f32,
    -1.100906f32,
    -1.605713f32,
    0.111888f32,
    -0.140937f32,
    0.063013f32,
    -0.013315f32,
    -0.273472f32,
    -0.255870f32,
    1.200328f32,
    0.274002f32,
    1.005776f32,
    0.322392f32,
    1.222373f32,
    0.158227f32,
    0.408810f32,
    0.145022f32,
    0.139842f32,
    -1.249412f32,
    0.286672f32,
    -0.635699f32,
    0.312562f32,
    -0.495606f32,
    -1.117034f32,
    -0.085107f32,
    -0.097484f32,
    -0.341521f32,
    -0.132199f32,
    -0.863055f32,
    0.217579f32,
    -1.161425f32,
    -0.302087f32,
    -1.357271f32,
    -0.520724f32,
    -1.211069f32,
    -1.048729f32,
    -0.333087f32,
    -1.171527f32,
    -0.280824f32,
    -2.057684f32,
    -0.228755f32,
    0.606278f32,
    0.101198f32,
    -0.314847f32,
    -1.303255f32,
    -0.294964f32,
    1.301923f32,
    0.041712f32,
    0.077593f32,
    -1.152746f32,
    0.495315f32,
    -0.751566f32,
    0.230249f32,
    -0.840661f32,
    0.100731f32,
    1.346269f32,
    0.649898f32,
    -1.432258f32,
    -0.456710f32,
    -1.018123f32,
    -0.348559f32,
    -1.225226f32,
    -0.170717f32,
    -0.354072f32,
    0.068292f32,
    -0.234168f32,
    0.277503f32,
    0.179134f32,
    0.907420f32,
    0.354626f32,
    -0.627210f32,
    0.905779f32,
    0.512612f32,
    0.161190f32,
    -0.843177f32,
    0.014953f32,
    -0.354983f32,
    0.011116f32,
    -0.429598f32,
    -1.017138f32,
    -0.211432f32,
    0.941840f32,
    -0.281747f32,
    0.957776f32,
    -0.541914f32,
    1.041880f32,
    -0.433580f32,
    -1.416451f32,
    -0.166467f32,
];
static av1_tx_split_nn_bias_4x16_layer0: [f32; 16] = [
    3.086118f32,
    -3.235095f32,
    4.830956f32,
    -0.165706f32,
    0.955031f32,
    4.055783f32,
    -0.311489f32,
    4.660205f32,
    -0.576277f32,
    -0.248111f32,
    -0.790519f32,
    -1.686412f32,
    -1.191704f32,
    -3.800073f32,
    4.121552f32,
    -1.399397f32,
];
static av1_tx_split_nn_weights_4x16_layer1: [f32; 16] = [
    -0.758677f32,
    0.388776f32,
    0.439906f32,
    0.011390f32,
    -0.084319f32,
    -0.667969f32,
    -0.467316f32,
    -0.875491f32,
    -0.160668f32,
    0.805292f32,
    0.114393f32,
    -0.549682f32,
    0.462109f32,
    0.343315f32,
    1.092593f32,
    0.483152f32,
];
static av1_tx_split_nn_bias_4x16_layer1: [f32; 1] = [0.8205083f32];
static mut av1_tx_split_nnconfig_4x16: NN_CONFIG = {
    let init = NN_CONFIG {
        num_inputs: 8,
        num_outputs: 1,
        num_hidden_layers: 1,
        num_hidden_nodes: [16, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        weights: [
            core::ptr::addr_of!(av1_tx_split_nn_weights_4x16_layer0).cast::<f32>(),
            core::ptr::addr_of!(av1_tx_split_nn_weights_4x16_layer1).cast::<f32>(),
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
            core::ptr::addr_of!(av1_tx_split_nn_bias_4x16_layer0).cast::<f32>(),
            core::ptr::addr_of!(av1_tx_split_nn_bias_4x16_layer1).cast::<f32>(),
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
static av1_tx_split_nn_weights_16x32_layer0: [f32; 256] = [
    0.180713f32,
    0.033211f32,
    0.607561f32,
    0.138642f32,
    0.637204f32,
    -0.000940f32,
    0.012630f32,
    0.358109f32,
    0.022238f32,
    0.190418f32,
    0.079088f32,
    0.065925f32,
    0.038242f32,
    0.162380f32,
    -0.122728f32,
    0.379382f32,
    -0.303283f32,
    -0.327550f32,
    0.029120f32,
    -0.284553f32,
    0.269588f32,
    -0.309805f32,
    -0.241036f32,
    -0.161103f32,
    -0.304887f32,
    0.239843f32,
    -0.149146f32,
    0.311234f32,
    -0.073640f32,
    -0.132718f32,
    0.178901f32,
    0.474712f32,
    0.020280f32,
    0.063685f32,
    -0.609170f32,
    -0.013658f32,
    -0.338074f32,
    0.250429f32,
    0.082978f32,
    -0.186315f32,
    -0.788959f32,
    0.039859f32,
    -0.426461f32,
    -0.001524f32,
    -0.447211f32,
    0.378102f32,
    0.315617f32,
    0.017428f32,
    0.745494f32,
    -0.219024f32,
    0.512836f32,
    0.200522f32,
    0.680449f32,
    0.313686f32,
    -0.412569f32,
    -0.132927f32,
    0.631120f32,
    0.042735f32,
    0.336153f32,
    0.044772f32,
    0.432606f32,
    0.175681f32,
    -0.634411f32,
    -0.073509f32,
    -0.040643f32,
    -0.559260f32,
    -0.104034f32,
    -0.570495f32,
    -0.247365f32,
    0.063256f32,
    -0.582021f32,
    -0.492585f32,
    -0.194955f32,
    -0.207934f32,
    -0.506627f32,
    0.021743f32,
    -0.416518f32,
    0.320876f32,
    0.115889f32,
    0.149399f32,
    -0.229376f32,
    0.095505f32,
    0.115191f32,
    -0.471921f32,
    0.113068f32,
    0.343684f32,
    -0.036831f32,
    0.021240f32,
    0.295112f32,
    0.031166f32,
    0.448201f32,
    -0.132241f32,
    0.164032f32,
    0.355572f32,
    0.072154f32,
    0.017335f32,
    -0.046113f32,
    0.178719f32,
    -0.026881f32,
    -0.242590f32,
    0.055073f32,
    -0.012958f32,
    0.077904f32,
    0.351356f32,
    0.107655f32,
    0.260568f32,
    -0.080052f32,
    -0.197553f32,
    0.085763f32,
    0.263416f32,
    -0.327741f32,
    0.158855f32,
    0.056899f32,
    -0.162121f32,
    0.339518f32,
    -0.571204f32,
    0.264966f32,
    -0.252214f32,
    -0.202560f32,
    -0.134213f32,
    -0.330188f32,
    0.009470f32,
    -0.468376f32,
    -0.065240f32,
    -0.307957f32,
    0.116479f32,
    -0.222238f32,
    -0.458716f32,
    0.186493f32,
    -0.391415f32,
    0.118649f32,
    -0.104653f32,
    -0.259958f32,
    -0.332081f32,
    -0.403785f32,
    -0.050147f32,
    -0.573511f32,
    0.177117f32,
    -0.598358f32,
    0.164947f32,
    -0.119694f32,
    -0.058520f32,
    0.203829f32,
    -0.267404f32,
    -0.048202f32,
    -0.600006f32,
    0.181594f32,
    -0.731805f32,
    0.146417f32,
    -0.687148f32,
    -1.210525f32,
    -0.450101f32,
    -0.620635f32,
    0.208825f32,
    -0.611357f32,
    0.112202f32,
    -0.309468f32,
    -0.323545f32,
    0.357770f32,
    0.308061f32,
    0.553199f32,
    0.049012f32,
    0.530093f32,
    -0.208597f32,
    0.607882f32,
    -0.058120f32,
    -0.527634f32,
    0.018136f32,
    0.060753f32,
    0.118894f32,
    0.175649f32,
    0.014731f32,
    0.428318f32,
    -0.106465f32,
    -0.119077f32,
    0.080179f32,
    0.524997f32,
    0.368286f32,
    0.528286f32,
    0.213659f32,
    0.639286f32,
    0.195079f32,
    -0.049815f32,
    -0.092008f32,
    -0.302958f32,
    0.298149f32,
    -0.173870f32,
    -0.145205f32,
    -0.233589f32,
    -0.303368f32,
    0.141275f32,
    0.325622f32,
    -0.115293f32,
    0.155188f32,
    0.047225f32,
    0.231050f32,
    -0.167447f32,
    0.349754f32,
    0.295544f32,
    -0.319466f32,
    0.095144f32,
    0.174612f32,
    -0.194652f32,
    0.305915f32,
    -0.239008f32,
    -0.037453f32,
    0.280696f32,
    0.125850f32,
    0.749196f32,
    -0.101919f32,
    0.791808f32,
    -0.236811f32,
    0.064157f32,
    0.032865f32,
    -0.225911f32,
    0.350384f32,
    0.723183f32,
    -0.103992f32,
    0.483085f32,
    -0.123992f32,
    0.602138f32,
    0.023895f32,
    -0.692601f32,
    -0.118387f32,
    0.162527f32,
    0.145178f32,
    -0.184702f32,
    -0.017753f32,
    -0.159436f32,
    0.124105f32,
    -0.131067f32,
    0.310275f32,
    0.151499f32,
    0.138924f32,
    0.537459f32,
    0.263212f32,
    0.615896f32,
    0.281255f32,
    0.021293f32,
    -0.473459f32,
    0.210145f32,
    -0.056682f32,
    0.063658f32,
    0.377254f32,
    -0.314410f32,
    -0.183487f32,
    0.300384f32,
    0.328471f32,
    0.164694f32,
    -0.159272f32,
    -0.160942f32,
    -0.502861f32,
    -0.129147f32,
    0.045916f32,
    -0.606865f32,
    -0.101378f32,
];
static av1_tx_split_nn_bias_16x32_layer0: [f32; 32] = [
    0.051664f32,
    -0.212487f32,
    -0.077596f32,
    -0.818467f32,
    0.638475f32,
    -0.759937f32,
    0.157198f32,
    0.989640f32,
    1.586035f32,
    0.431144f32,
    0.041605f32,
    0.543085f32,
    0.498379f32,
    0.320504f32,
    0.134233f32,
    0.670979f32,
    -0.105562f32,
    -1.574879f32,
    1.261812f32,
    -0.287530f32,
    -1.610592f32,
    0.730899f32,
    -0.894240f32,
    -0.657790f32,
    0.270806f32,
    -0.181708f32,
    0.298578f32,
    0.817240f32,
    -0.221508f32,
    -0.201771f32,
    -0.294389f32,
    1.456413f32,
];
static av1_tx_split_nn_weights_16x32_layer1: [f32; 32] = [
    1.208914f32,
    0.324728f32,
    0.383352f32,
    -0.874321f32,
    0.172565f32,
    -0.580927f32,
    -0.432927f32,
    0.433698f32,
    -0.801935f32,
    0.672028f32,
    0.563493f32,
    0.260077f32,
    -0.200557f32,
    -0.121638f32,
    0.530735f32,
    -0.525196f32,
    0.281799f32,
    0.624204f32,
    -0.662775f32,
    -0.230887f32,
    0.980989f32,
    0.223437f32,
    -0.790591f32,
    0.600724f32,
    -0.273445f32,
    0.427635f32,
    -0.501641f32,
    -0.878390f32,
    0.234731f32,
    -0.172550f32,
    0.418904f32,
    1.792187f32,
];
static av1_tx_split_nn_bias_16x32_layer1: [f32; 1] = [-0.29233751f32];
static mut av1_tx_split_nnconfig_16x32: NN_CONFIG = {
    let init = NN_CONFIG {
        num_inputs: 8,
        num_outputs: 1,
        num_hidden_layers: 1,
        num_hidden_nodes: [32, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        weights: [
            core::ptr::addr_of!(av1_tx_split_nn_weights_16x32_layer0).cast::<f32>(),
            core::ptr::addr_of!(av1_tx_split_nn_weights_16x32_layer1).cast::<f32>(),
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
            core::ptr::addr_of!(av1_tx_split_nn_bias_16x32_layer0).cast::<f32>(),
            core::ptr::addr_of!(av1_tx_split_nn_bias_16x32_layer1).cast::<f32>(),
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
static av1_tx_split_nn_weights_32x64_layer0: [f32; 256] = [
    0.031614f32,
    -0.110926f32,
    0.052418f32,
    -0.702506f32,
    0.045708f32,
    0.238329f32,
    -0.021806f32,
    -0.208128f32,
    0.509745f32,
    -0.293891f32,
    0.277788f32,
    0.113937f32,
    0.741576f32,
    0.062848f32,
    0.351878f32,
    0.212532f32,
    0.385842f32,
    0.081517f32,
    0.398502f32,
    -0.015156f32,
    0.242616f32,
    0.214619f32,
    -0.182678f32,
    -0.170546f32,
    0.110605f32,
    -0.236749f32,
    -0.023831f32,
    -0.285243f32,
    0.147156f32,
    -0.257639f32,
    0.341355f32,
    -0.571641f32,
    -0.721797f32,
    0.139588f32,
    -0.518494f32,
    -0.206526f32,
    -0.570560f32,
    -0.184295f32,
    0.110271f32,
    0.210292f32,
    -0.109132f32,
    -0.001080f32,
    0.129251f32,
    -0.204230f32,
    -0.396312f32,
    -0.183024f32,
    0.421243f32,
    -0.013154f32,
    0.222627f32,
    0.169826f32,
    0.226037f32,
    0.218153f32,
    -0.343528f32,
    0.274906f32,
    -0.156632f32,
    0.250261f32,
    -0.484020f32,
    0.019909f32,
    -0.349575f32,
    -0.286643f32,
    -0.507396f32,
    0.202446f32,
    -0.154110f32,
    -0.292644f32,
    0.122666f32,
    0.306963f32,
    0.424895f32,
    0.005579f32,
    0.494094f32,
    -0.079551f32,
    0.473740f32,
    0.352414f32,
    -0.356917f32,
    0.264331f32,
    -0.554487f32,
    0.119978f32,
    0.012291f32,
    -0.141641f32,
    -0.254714f32,
    -0.213723f32,
    -0.116701f32,
    -0.011267f32,
    0.190025f32,
    -0.118501f32,
    0.305151f32,
    -0.316782f32,
    -0.220801f32,
    -0.308420f32,
    -0.324285f32,
    0.421329f32,
    -0.177066f32,
    -0.055114f32,
    0.229698f32,
    -0.199523f32,
    0.054278f32,
    0.365020f32,
    -0.060586f32,
    -0.300618f32,
    0.157563f32,
    -0.064338f32,
    -0.005711f32,
    -0.176991f32,
    -0.424502f32,
    -0.111914f32,
    0.092608f32,
    0.126621f32,
    0.078547f32,
    0.148008f32,
    0.024221f32,
    0.124599f32,
    0.001343f32,
    0.059402f32,
    0.453753f32,
    0.047102f32,
    0.242544f32,
    0.055735f32,
    -0.067451f32,
    -0.170061f32,
    -0.170469f32,
    -0.232173f32,
    0.214908f32,
    0.248889f32,
    0.544348f32,
    -0.084566f32,
    0.402478f32,
    0.298031f32,
    0.099038f32,
    -0.238019f32,
    -0.475085f32,
    -0.070042f32,
    -0.754955f32,
    -0.049095f32,
    -0.783801f32,
    -0.099857f32,
    -0.582008f32,
    -0.055194f32,
    -0.103655f32,
    0.143689f32,
    0.100219f32,
    0.293934f32,
    0.099271f32,
    -0.036320f32,
    0.356626f32,
    -0.261445f32,
    0.879544f32,
    0.000878f32,
    0.532920f32,
    -0.093918f32,
    0.508867f32,
    -0.040215f32,
    -0.789042f32,
    -0.145380f32,
    -0.090040f32,
    -0.066636f32,
    0.015212f32,
    0.352989f32,
    -0.058831f32,
    -0.164588f32,
    0.039890f32,
    0.122861f32,
    0.222508f32,
    0.061217f32,
    0.466487f32,
    0.022666f32,
    0.423777f32,
    -0.002200f32,
    -0.656835f32,
    -0.099760f32,
    -0.520606f32,
    0.303204f32,
    -0.563620f32,
    -0.160922f32,
    -0.243203f32,
    0.313354f32,
    -0.336516f32,
    -0.206764f32,
    -0.236040f32,
    0.325899f32,
    -0.418748f32,
    0.163205f32,
    -0.476242f32,
    -0.121928f32,
    0.139178f32,
    -0.157193f32,
    -0.531766f32,
    -0.180202f32,
    -0.485254f32,
    0.187703f32,
    -0.440072f32,
    0.137854f32,
    0.029139f32,
    0.109530f32,
    -0.078475f32,
    -0.360618f32,
    -0.334672f32,
    -0.350890f32,
    -0.403976f32,
    0.180336f32,
    -0.304542f32,
    0.005123f32,
    0.413995f32,
    0.314639f32,
    0.342648f32,
    -0.293264f32,
    0.358135f32,
    -0.180425f32,
    -0.369530f32,
    -0.048413f32,
    0.498366f32,
    0.121875f32,
    0.270948f32,
    -0.187966f32,
    0.342503f32,
    0.174420f32,
    -0.352105f32,
    0.088080f32,
    0.008277f32,
    0.020275f32,
    -0.002381f32,
    0.504389f32,
    -0.018832f32,
    -0.366047f32,
    -0.090947f32,
    -0.168150f32,
    0.016184f32,
    -0.328914f32,
    0.089579f32,
    -0.017349f32,
    0.005844f32,
    -0.005010f32,
    -1.857514f32,
    -0.282426f32,
    0.010177f32,
    -0.214727f32,
    -0.182529f32,
    0.156943f32,
    -0.162032f32,
    -0.472654f32,
    0.069432f32,
    0.016901f32,
    -0.767905f32,
    0.137129f32,
    -0.411463f32,
    0.049056f32,
    -0.431657f32,
    -0.037641f32,
    0.785500f32,
    0.046225f32,
    0.195831f32,
    0.245204f32,
    0.368614f32,
    0.212261f32,
    0.440626f32,
    -0.158048f32,
    -0.461031f32,
    -0.146280f32,
];
static av1_tx_split_nn_bias_32x64_layer0: [f32; 32] = [
    0.490777f32,
    -1.894238f32,
    0.621333f32,
    -0.076756f32,
    0.286298f32,
    0.286375f32,
    -0.126431f32,
    -0.350034f32,
    -1.017572f32,
    0.620125f32,
    0.408128f32,
    0.238756f32,
    -0.060728f32,
    0.210912f32,
    0.043124f32,
    0.445649f32,
    0.907025f32,
    0.360272f32,
    1.083101f32,
    -0.068952f32,
    1.062348f32,
    0.396354f32,
    0.280075f32,
    0.501732f32,
    0.328422f32,
    0.066241f32,
    0.474697f32,
    0.126313f32,
    0.741206f32,
    0.314796f32,
    0.552712f32,
    0.299410f32,
];
static av1_tx_split_nn_weights_32x64_layer1: [f32; 32] = [
    1.033823f32,
    0.603439f32,
    0.304591f32,
    -0.279940f32,
    -0.780909f32,
    -0.132801f32,
    0.154059f32,
    0.662014f32,
    -0.718368f32,
    0.198733f32,
    0.039766f32,
    -0.208516f32,
    -0.104909f32,
    -0.394209f32,
    0.081617f32,
    0.365041f32,
    -0.874960f32,
    -0.063315f32,
    -1.189897f32,
    0.337225f32,
    0.410893f32,
    0.307519f32,
    0.221323f32,
    0.233895f32,
    0.469536f32,
    0.438557f32,
    0.280144f32,
    0.422423f32,
    -1.394513f32,
    0.781900f32,
    0.352981f32,
    0.111265f32,
];
static av1_tx_split_nn_bias_32x64_layer1: [f32; 1] = [-0.18160765f32];
static mut av1_tx_split_nnconfig_32x64: NN_CONFIG = {
    let init = NN_CONFIG {
        num_inputs: 8,
        num_outputs: 1,
        num_hidden_layers: 1,
        num_hidden_nodes: [32, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        weights: [
            core::ptr::addr_of!(av1_tx_split_nn_weights_32x64_layer0).cast::<f32>(),
            core::ptr::addr_of!(av1_tx_split_nn_weights_32x64_layer1).cast::<f32>(),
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
            core::ptr::addr_of!(av1_tx_split_nn_bias_32x64_layer0).cast::<f32>(),
            core::ptr::addr_of!(av1_tx_split_nn_bias_32x64_layer1).cast::<f32>(),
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
static av1_tx_split_nn_weights_8x32_layer0: [f32; 192] = [
    -0.687846f32,
    0.121404f32,
    -0.372905f32,
    0.126770f32,
    -0.103298f32,
    -0.101650f32,
    -0.148490f32,
    -0.271740f32,
    0.682915f32,
    -0.079765f32,
    0.634347f32,
    -0.151503f32,
    0.287692f32,
    -0.079072f32,
    -0.236948f32,
    0.065064f32,
    0.713383f32,
    0.397123f32,
    0.553621f32,
    0.368529f32,
    0.767663f32,
    -0.046601f32,
    -0.392402f32,
    -0.294822f32,
    -0.292325f32,
    -0.010573f32,
    -0.837945f32,
    0.050113f32,
    -0.811360f32,
    0.199162f32,
    0.150832f32,
    0.011602f32,
    0.369694f32,
    -0.225876f32,
    0.234113f32,
    -0.269808f32,
    0.303805f32,
    -0.190281f32,
    -0.451136f32,
    0.209755f32,
    -0.308894f32,
    0.326956f32,
    0.313591f32,
    0.089923f32,
    -0.095754f32,
    0.390981f32,
    0.467366f32,
    0.169670f32,
    0.853322f32,
    0.054055f32,
    0.830319f32,
    -0.121918f32,
    0.262019f32,
    -0.093526f32,
    0.385558f32,
    0.419174f32,
    0.040198f32,
    -0.347030f32,
    -0.450492f32,
    -0.106764f32,
    0.487502f32,
    -0.204188f32,
    0.430374f32,
    -0.116388f32,
    0.236407f32,
    -0.157376f32,
    0.732294f32,
    -0.651387f32,
    0.347446f32,
    0.342575f32,
    0.048406f32,
    0.187657f32,
    0.434899f32,
    -0.447782f32,
    0.032728f32,
    -0.071168f32,
    -0.255327f32,
    0.104174f32,
    0.095689f32,
    -0.431743f32,
    0.725694f32,
    0.031797f32,
    0.523171f32,
    0.061801f32,
    0.469804f32,
    -0.071068f32,
    -0.059024f32,
    -0.211937f32,
    0.392134f32,
    -0.321490f32,
    0.366060f32,
    -0.427798f32,
    0.166771f32,
    0.299652f32,
    0.044660f32,
    0.205142f32,
    0.039133f32,
    -0.051835f32,
    -0.465475f32,
    0.216976f32,
    -0.341156f32,
    0.095358f32,
    0.230807f32,
    0.201674f32,
    0.279266f32,
    -0.713534f32,
    -0.091690f32,
    -0.569708f32,
    -0.119001f32,
    0.252160f32,
    -1.544578f32,
    -0.284477f32,
    0.555348f32,
    0.226471f32,
    0.347690f32,
    0.034365f32,
    0.770835f32,
    -0.241859f32,
    -0.130241f32,
    0.292936f32,
    0.396622f32,
    -0.417916f32,
    0.492224f32,
    0.125517f32,
    0.344824f32,
    0.232172f32,
    -0.432106f32,
    -0.278745f32,
    0.035069f32,
    -0.307247f32,
    -0.120760f32,
    0.170950f32,
    0.433601f32,
    0.044286f32,
    0.141463f32,
    -0.041382f32,
    0.529346f32,
    0.010868f32,
    -0.323674f32,
    0.185205f32,
    0.623459f32,
    0.232842f32,
    -0.406693f32,
    -0.142944f32,
    0.222988f32,
    0.343634f32,
    0.065401f32,
    0.002621f32,
    0.805335f32,
    -0.426926f32,
    0.279181f32,
    0.131364f32,
    0.192339f32,
    -0.402391f32,
    0.544120f32,
    -0.060618f32,
    0.467780f32,
    0.165224f32,
    -0.373131f32,
    0.002427f32,
    0.688064f32,
    0.322317f32,
    0.259713f32,
    0.130583f32,
    0.185032f32,
    -0.189111f32,
    -0.067821f32,
    0.010875f32,
    0.644724f32,
    -0.179291f32,
    0.463222f32,
    0.155230f32,
    0.721384f32,
    -0.046019f32,
    0.438501f32,
    0.440027f32,
    -0.462090f32,
    -0.002039f32,
    -0.468026f32,
    -0.008890f32,
    -0.328530f32,
    0.370102f32,
    0.482531f32,
    0.043471f32,
    -0.469732f32,
    -0.532663f32,
    0.122081f32,
    -0.379659f32,
    0.037219f32,
    -0.519913f32,
    -0.128975f32,
    -0.404365f32,
];
static av1_tx_split_nn_bias_8x32_layer0: [f32; 24] = [
    -1.198965f32,
    0.395204f32,
    -0.408627f32,
    -0.021654f32,
    -0.658355f32,
    0.154525f32,
    -0.288354f32,
    1.207574f32,
    0.411608f32,
    0.964678f32,
    -1.176893f32,
    1.059006f32,
    -0.472969f32,
    2.087975f32,
    1.065536f32,
    0.595569f32,
    0.197907f32,
    -0.349938f32,
    1.013651f32,
    -0.931093f32,
    -0.973595f32,
    -0.459094f32,
    -1.253062f32,
    1.624782f32,
];
static av1_tx_split_nn_weights_8x32_layer1: [f32; 24] = [
    0.815787f32,
    -0.393465f32,
    -0.483427f32,
    -0.565592f32,
    0.493494f32,
    0.430229f32,
    -0.507073f32,
    -0.251379f32,
    -0.353418f32,
    -0.495445f32,
    0.820029f32,
    0.649146f32,
    -0.487383f32,
    1.844503f32,
    0.480324f32,
    -0.982705f32,
    -0.501446f32,
    -0.220584f32,
    0.334299f32,
    0.802238f32,
    0.805838f32,
    -0.487848f32,
    0.300772f32,
    -1.232857f32,
];
static av1_tx_split_nn_bias_8x32_layer1: [f32; 1] = [0.13435879f32];
static mut av1_tx_split_nnconfig_8x32: NN_CONFIG = {
    let init = NN_CONFIG {
        num_inputs: 8,
        num_outputs: 1,
        num_hidden_layers: 1,
        num_hidden_nodes: [24, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        weights: [
            core::ptr::addr_of!(av1_tx_split_nn_weights_8x32_layer0).cast::<f32>(),
            core::ptr::addr_of!(av1_tx_split_nn_weights_8x32_layer1).cast::<f32>(),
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
            core::ptr::addr_of!(av1_tx_split_nn_bias_8x32_layer0).cast::<f32>(),
            core::ptr::addr_of!(av1_tx_split_nn_bias_8x32_layer1).cast::<f32>(),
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
static av1_tx_split_nn_weights_16x64_layer0: [f32; 128] = [
    -0.378223f32,
    -0.124216f32,
    -0.514089f32,
    -0.110117f32,
    -0.585801f32,
    -0.094838f32,
    -0.455385f32,
    -0.220254f32,
    -0.504568f32,
    -0.082351f32,
    -0.476420f32,
    -0.253993f32,
    -0.454709f32,
    -0.059461f32,
    0.210313f32,
    -0.155683f32,
    0.192968f32,
    -0.127804f32,
    0.471996f32,
    0.253377f32,
    0.472625f32,
    0.485322f32,
    0.150560f32,
    0.164868f32,
    -0.475587f32,
    0.447559f32,
    -0.455759f32,
    -0.306665f32,
    -0.194866f32,
    -0.283716f32,
    -0.243897f32,
    0.293020f32,
    -0.308298f32,
    -0.191904f32,
    -0.468568f32,
    0.014053f32,
    -0.618848f32,
    0.096273f32,
    -0.444586f32,
    0.347750f32,
    -0.280643f32,
    -0.062872f32,
    0.118661f32,
    0.540099f32,
    0.104141f32,
    -0.279300f32,
    -0.098721f32,
    -0.173427f32,
    -0.984558f32,
    -0.424559f32,
    -0.411928f32,
    -0.120875f32,
    -0.488999f32,
    -0.050716f32,
    -0.523103f32,
    0.093620f32,
    -0.930396f32,
    -0.431997f32,
    -1.163297f32,
    0.190384f32,
    -0.422581f32,
    -0.005354f32,
    0.450552f32,
    0.369210f32,
    0.562484f32,
    0.679922f32,
    0.282099f32,
    -0.039075f32,
    0.404196f32,
    0.006371f32,
    0.069679f32,
    -0.196160f32,
    -0.213675f32,
    0.275187f32,
    -0.104235f32,
    -0.193090f32,
    0.003116f32,
    -0.252454f32,
    -0.094591f32,
    0.210439f32,
    -0.137070f32,
    0.145043f32,
    0.024558f32,
    0.121718f32,
    0.010138f32,
    0.301651f32,
    -0.377990f32,
    0.444414f32,
    0.001845f32,
    -0.095334f32,
    0.550259f32,
    0.087603f32,
    0.792492f32,
    -0.044584f32,
    0.641706f32,
    -0.328458f32,
    -0.447791f32,
    0.135376f32,
    0.356385f32,
    0.135748f32,
    0.310370f32,
    0.293757f32,
    -0.062000f32,
    -0.056368f32,
    0.343930f32,
    0.312039f32,
    0.370763f32,
    0.452381f32,
    -0.023630f32,
    -0.185909f32,
    0.422277f32,
    -0.006306f32,
    0.045166f32,
    0.423359f32,
    -0.157735f32,
    -0.084901f32,
    0.219527f32,
    -0.209510f32,
    0.575057f32,
    0.249276f32,
    0.069267f32,
    0.233898f32,
    -0.229392f32,
    0.117197f32,
    -0.038551f32,
    0.293976f32,
    0.101996f32,
    0.120878f32,
];
static av1_tx_split_nn_bias_16x64_layer0: [f32; 16] = [
    1.036995f32,
    0.160249f32,
    0.100264f32,
    0.694881f32,
    0.694677f32,
    0.128379f32,
    -0.843405f32,
    -0.405515f32,
    0.104139f32,
    0.182980f32,
    -0.025472f32,
    0.901067f32,
    -0.299866f32,
    -0.103079f32,
    -0.190352f32,
    -0.048121f32,
];
static av1_tx_split_nn_weights_16x64_layer1: [f32; 16] = [
    -1.778868f32,
    0.174690f32,
    0.211991f32,
    0.712138f32,
    0.589352f32,
    0.466652f32,
    1.029146f32,
    -0.490044f32,
    0.483015f32,
    0.600215f32,
    -0.577776f32,
    -0.755546f32,
    0.348337f32,
    -0.205082f32,
    0.347129f32,
    -0.322277f32,
];
static av1_tx_split_nn_bias_16x64_layer1: [f32; 1] = [0.04230947f32];
static mut av1_tx_split_nnconfig_16x64: NN_CONFIG = {
    let init = NN_CONFIG {
        num_inputs: 8,
        num_outputs: 1,
        num_hidden_layers: 1,
        num_hidden_nodes: [16, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        weights: [
            core::ptr::addr_of!(av1_tx_split_nn_weights_16x64_layer0).cast::<f32>(),
            core::ptr::addr_of!(av1_tx_split_nn_weights_16x64_layer1).cast::<f32>(),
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
            core::ptr::addr_of!(av1_tx_split_nn_bias_16x64_layer0).cast::<f32>(),
            core::ptr::addr_of!(av1_tx_split_nn_bias_16x64_layer1).cast::<f32>(),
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
static mut av1_tx_split_nnconfig_map: [*const NN_CONFIG; 19] = [
    0 as *const NN_CONFIG,
    &raw const av1_tx_split_nnconfig_8x8 as *const NN_CONFIG,
    &raw const av1_tx_split_nnconfig_16x16 as *const NN_CONFIG,
    &raw const av1_tx_split_nnconfig_32x32 as *const NN_CONFIG,
    &raw const av1_tx_split_nnconfig_64x64 as *const NN_CONFIG,
    &raw const av1_tx_split_nnconfig_4x8 as *const NN_CONFIG,
    &raw const av1_tx_split_nnconfig_4x8 as *const NN_CONFIG,
    &raw const av1_tx_split_nnconfig_8x16 as *const NN_CONFIG,
    &raw const av1_tx_split_nnconfig_8x16 as *const NN_CONFIG,
    &raw const av1_tx_split_nnconfig_16x32 as *const NN_CONFIG,
    &raw const av1_tx_split_nnconfig_16x32 as *const NN_CONFIG,
    &raw const av1_tx_split_nnconfig_32x64 as *const NN_CONFIG,
    &raw const av1_tx_split_nnconfig_32x64 as *const NN_CONFIG,
    &raw const av1_tx_split_nnconfig_4x16 as *const NN_CONFIG,
    &raw const av1_tx_split_nnconfig_4x16 as *const NN_CONFIG,
    &raw const av1_tx_split_nnconfig_8x32 as *const NN_CONFIG,
    &raw const av1_tx_split_nnconfig_8x32 as *const NN_CONFIG,
    &raw const av1_tx_split_nnconfig_16x64 as *const NN_CONFIG,
    &raw const av1_tx_split_nnconfig_16x64 as *const NN_CONFIG,
];
static av1_intra_tx_split_8x8_mean: [f32; 14] = [
    0.110706f32,
    18.901518f32,
    0.250436f32,
    13.483487f32,
    0.118141f32,
    14.318728f32,
    0.028409f32,
    14.257664f32,
    0.045839f32,
    15.143358f32,
    9.702971f32,
    14.300809f32,
    6.018646f32,
    3.682534f32,
];
static av1_intra_tx_split_8x8_std: [f32; 14] = [
    13.750575f32,
    13.440116f32,
    14.334330f32,
    12.236641f32,
    18.415247f32,
    12.733355f32,
    18.309339f32,
    12.858130f32,
    23.465142f32,
    13.447014f32,
    8.625048f32,
    10.456774f32,
    1.185447f32,
    1.810423f32,
];
static av1_intra_tx_split_nn_weights_8x8_layer0: [f32; 224] = [
    -0.156142f32,
    -0.753623f32,
    0.026883f32,
    0.039188f32,
    -0.035310f32,
    0.106140f32,
    0.051622f32,
    0.077838f32,
    0.101632f32,
    0.107278f32,
    0.232200f32,
    0.269083f32,
    0.048966f32,
    -1.553293f32,
    -0.113983f32,
    -0.151248f32,
    -0.067369f32,
    0.787292f32,
    0.076651f32,
    -0.802634f32,
    0.266414f32,
    1.107563f32,
    -0.068848f32,
    -0.956468f32,
    -0.074920f32,
    -0.192258f32,
    0.006207f32,
    0.176196f32,
    -0.493442f32,
    0.152290f32,
    -0.208874f32,
    -0.014658f32,
    0.297385f32,
    -0.351695f32,
    0.246295f32,
    -0.178519f32,
    -0.204191f32,
    0.049663f32,
    -0.330343f32,
    -0.299754f32,
    0.246215f32,
    -0.014558f32,
    -0.117611f32,
    0.206445f32,
    0.045840f32,
    -0.047563f32,
    -0.049679f32,
    0.406892f32,
    -0.052307f32,
    -1.513404f32,
    0.166166f32,
    0.520760f32,
    -0.143320f32,
    -0.593928f32,
    -0.010533f32,
    0.250752f32,
    0.076738f32,
    0.537512f32,
    -0.082619f32,
    -1.534031f32,
    0.047109f32,
    0.634247f32,
    -0.089730f32,
    0.545534f32,
    -0.022742f32,
    -0.779047f32,
    -0.606358f32,
    -0.199145f32,
    -0.051269f32,
    0.248784f32,
    0.327545f32,
    -0.851751f32,
    0.071739f32,
    0.035975f32,
    0.387781f32,
    -0.136427f32,
    -0.284436f32,
    0.578449f32,
    -0.198276f32,
    0.579950f32,
    0.600111f32,
    -0.370164f32,
    -0.215297f32,
    0.517342f32,
    0.200061f32,
    -2.507660f32,
    -0.030851f32,
    0.227315f32,
    -0.078289f32,
    0.276052f32,
    -0.050281f32,
    0.251481f32,
    -0.139318f32,
    0.281175f32,
    0.226524f32,
    0.058968f32,
    0.197436f32,
    0.517294f32,
    -0.105914f32,
    -1.599567f32,
    0.064985f32,
    0.043209f32,
    -0.280038f32,
    0.126874f32,
    0.330387f32,
    -0.014407f32,
    0.031241f32,
    0.237801f32,
    0.948959f32,
    -0.253791f32,
    -0.022622f32,
    -0.061430f32,
    0.265852f32,
    0.750823f32,
    0.086606f32,
    0.853527f32,
    -0.180971f32,
    -1.255744f32,
    -0.152979f32,
    -1.022198f32,
    -0.044708f32,
    0.506424f32,
    -0.501968f32,
    -0.416863f32,
    -0.012688f32,
    0.193523f32,
    -0.093698f32,
    0.430875f32,
    0.007379f32,
    0.019278f32,
    0.080890f32,
    0.462755f32,
    -0.054326f32,
    -0.157611f32,
    -0.004851f32,
    -1.275676f32,
    -0.060528f32,
    -0.508170f32,
    0.195429f32,
    -0.023534f32,
    0.355211f32,
    0.983561f32,
    -0.122036f32,
    -0.911948f32,
    -0.172280f32,
    -1.135245f32,
    -0.043211f32,
    0.576456f32,
    -0.075247f32,
    0.429734f32,
    -0.246309f32,
    -0.355575f32,
    -0.048809f32,
    0.217113f32,
    0.078385f32,
    0.720341f32,
    0.007070f32,
    0.144617f32,
    -0.167642f32,
    0.303056f32,
    -0.031425f32,
    0.123448f32,
    -0.320530f32,
    0.164070f32,
    -0.497849f32,
    -0.233918f32,
    -0.032123f32,
    0.084983f32,
    0.312216f32,
    0.062609f32,
    -0.389815f32,
    0.237593f32,
    0.000157f32,
    -0.642068f32,
    0.167898f32,
    0.495234f32,
    -0.083493f32,
    -0.555971f32,
    0.124437f32,
    0.381125f32,
    -0.459219f32,
    0.047924f32,
    -0.138222f32,
    -2.232816f32,
    0.127585f32,
    -0.102420f32,
    0.131598f32,
    0.036837f32,
    -0.163055f32,
    -0.067429f32,
    -0.078521f32,
    -0.055666f32,
    1.387057f32,
    0.400154f32,
    -0.003355f32,
    -0.073627f32,
    -0.305098f32,
    -0.413383f32,
    -0.008266f32,
    -0.038329f32,
    0.209808f32,
    0.375777f32,
    0.037274f32,
    -0.050226f32,
    -0.100576f32,
    0.237441f32,
    0.237854f32,
    0.828296f32,
    0.001149f32,
    -0.093964f32,
    0.214051f32,
    -0.031486f32,
    -0.561307f32,
    0.014540f32,
    0.169357f32,
    0.323202f32,
    -0.395334f32,
    -0.038941f32,
    0.476800f32,
    -0.213122f32,
    -0.287521f32,
    -0.420717f32,
    -0.054142f32,
    -0.102266f32,
];
static av1_intra_tx_split_nn_bias_8x8_layer0: [f32; 16] = [
    -1.150850f32,
    -0.236404f32,
    0.184554f32,
    -0.904162f32,
    -0.949979f32,
    0.427016f32,
    -0.546867f32,
    -0.611094f32,
    -0.676570f32,
    -0.208959f32,
    -0.286384f32,
    0.562238f32,
    0.434197f32,
    -0.746518f32,
    0.123085f32,
    -0.549836f32,
];
static av1_intra_tx_split_nn_weights_8x8_layer1: [f32; 16] = [
    0.749814f32,
    0.598172f32,
    0.375611f32,
    0.751612f32,
    0.947538f32,
    -0.282228f32,
    -1.457522f32,
    -1.092290f32,
    0.738657f32,
    0.575779f32,
    0.514823f32,
    -0.560616f32,
    -0.491619f32,
    -1.482014f32,
    0.524625f32,
    -0.533590f32,
];
static av1_intra_tx_split_nn_bias_8x8_layer1: [f32; 1] = [-0.488888f32];
static mut av1_intra_tx_split_nnconfig_8x8: NN_CONFIG = {
    let init = NN_CONFIG {
        num_inputs: NUM_INTRA_TX_SPLIT_FEATURES,
        num_outputs: 1,
        num_hidden_layers: NUM_INTRA_TX_SPLIT_HIDDEN_LAYERS,
        num_hidden_nodes: [NUM_INTRA_TX_SPLIT_HIDDEN_NODES, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        weights: [
            core::ptr::addr_of!(av1_intra_tx_split_nn_weights_8x8_layer0).cast::<f32>(),
            core::ptr::addr_of!(av1_intra_tx_split_nn_weights_8x8_layer1).cast::<f32>(),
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
            core::ptr::addr_of!(av1_intra_tx_split_nn_bias_8x8_layer0).cast::<f32>(),
            core::ptr::addr_of!(av1_intra_tx_split_nn_bias_8x8_layer1).cast::<f32>(),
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
static av1_intra_tx_prune_nn_thresh_8x8: [f32; 2] = [-0.405465f32, 0.405465f32];
#[inline]
unsafe extern "C-unwind" fn tx_size_cost(
    x: *const MACROBLOCK,
    bsize: BLOCK_SIZE,
    tx_size: TX_SIZE,
) -> i32 {
    if cfg!(debug_assertions) as i32 != 0
        && !(bsize as i32 == (**((*x).e_mbd.mi).offset(0)).bsize as i32)
    {
        crate::platform::ferrisma_assert_fail(
            b"bsize == x->e_mbd.mi[0]->bsize\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/tx_search.h\0" as *const u8 as *const core::ffi::c_char,
            38 as u32,
            (::core::mem::transmute::<[u8; 13], [core::ffi::c_char; 13]>(*b"tx_size_cost\0"))
                .as_ptr(),
        );
    } else {
    };
    if (*x).txfm_search_params.tx_mode_search_type as i32 != TX_MODE_SELECT as i32
        || block_signals_txsize(bsize) == 0
    {
        return 0;
    }
    let tx_size_cat: i32 = bsize_to_tx_size_cat(bsize) as i32;
    let depth: i32 = tx_size_to_depth(tx_size, bsize) as i32;
    let xd: *const MACROBLOCKD = &(*x).e_mbd;
    let tx_size_ctx: i32 = get_tx_size_context(xd) as i32;
    return (*x).mode_costs.tx_size_cost[tx_size_cat as usize][tx_size_ctx as usize]
        [depth as usize];
}
static c2rust_aom_float_table_8: [f32; 14] = [
    0.00110f32, 0.00525f32, 0.01208f32, 0.01990f32, 0.02795f32, 0.03601f32, 0.04358f32, 0.05115f32,
    0.05896f32, 0.06702f32, 0.07629f32, 0.08752f32, 0.10217f32, 0.12610f32,
];
pub const PROB_THRESH_OFFSET_TX_TYPE: i32 = 100;
static skip_pred_threshold: [[u32; 22]; 3] = [
    [
        64, 64, 64, 70, 60, 60, 68, 68, 68, 68, 68, 68, 68, 68, 68, 68, 64, 64, 70, 70, 68, 68,
    ],
    [
        88, 88, 88, 86, 87, 87, 68, 68, 68, 68, 68, 68, 68, 68, 68, 68, 88, 88, 86, 86, 68, 68,
    ],
    [
        90, 93, 93, 90, 93, 93, 74, 74, 74, 74, 74, 74, 74, 74, 74, 74, 90, 90, 90, 90, 74, 74,
    ],
];
static max_predict_sf_tx_size: [TX_SIZE; 22] = [
    TX_4X4 as i32 as TX_SIZE,
    TX_4X8 as i32 as TX_SIZE,
    TX_8X4 as i32 as TX_SIZE,
    TX_8X8 as i32 as TX_SIZE,
    TX_8X16 as i32 as TX_SIZE,
    TX_16X8 as i32 as TX_SIZE,
    TX_16X16 as i32 as TX_SIZE,
    TX_16X16 as i32 as TX_SIZE,
    TX_16X16 as i32 as TX_SIZE,
    TX_16X16 as i32 as TX_SIZE,
    TX_16X16 as i32 as TX_SIZE,
    TX_16X16 as i32 as TX_SIZE,
    TX_16X16 as i32 as TX_SIZE,
    TX_16X16 as i32 as TX_SIZE,
    TX_16X16 as i32 as TX_SIZE,
    TX_16X16 as i32 as TX_SIZE,
    TX_4X16 as i32 as TX_SIZE,
    TX_16X4 as i32 as TX_SIZE,
    TX_8X8 as i32 as TX_SIZE,
    TX_8X8 as i32 as TX_SIZE,
    TX_16X16 as i32 as TX_SIZE,
    TX_16X16 as i32 as TX_SIZE,
];
static sqrt_tx_pixels_2d: [i32; 19] = [
    4, 8, 16, 32, 32, 6, 6, 12, 12, 23, 23, 32, 32, 8, 8, 16, 16, 23, 23,
];
static num_inter_tx_no_split_cand: [i32; 2] = [4, 3];
#[inline]
unsafe extern "C-unwind" fn get_block_residue_hash(x: *mut MACROBLOCK, bsize: BLOCK_SIZE) -> u32 {
    let rows: i32 = block_size_high[bsize as usize] as i32;
    let cols: i32 = block_size_wide[bsize as usize] as i32;
    let diff: *const i16 = (*x).plane[0].src_diff;
    let hash: u32 = av1_get_crc32c_value_c(
        &raw mut (*(*x).txfm_search_info.mb_rd_record).crc_calculator as *mut CRC32C
            as *mut core::ffi::c_void,
        diff as *mut u8,
        (2 * rows * cols) as usize,
    ) as u32;
    return (hash << 5 as i32).wrapping_add(bsize as u32);
}
#[inline]
unsafe extern "C-unwind" fn find_mb_rd_info(
    mb_rd_record: *const MB_RD_RECORD,
    ref_best_rd: i64,
    hash: u32,
) -> i32 {
    let mut match_index: i32 = -1;
    if ref_best_rd != i64::MAX as i64 {
        let mut i: i32 = 0;
        while i < (*mb_rd_record).num {
            let index: i32 = ((*mb_rd_record).index_start + i) % RD_RECORD_BUFFER_LEN;
            if (*mb_rd_record).mb_rd_info[index as usize].hash_value == hash {
                match_index = index as i32;
                break;
            } else {
                i += 1;
            }
        }
    }
    return match_index;
}
#[inline]
unsafe extern "C-unwind" fn fetch_mb_rd_info(
    n4: i32,
    mb_rd_info: *const MB_RD_INFO,
    rd_stats: *mut RD_STATS,
    x: *mut MACROBLOCK,
) {
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let mbmi: *mut MB_MODE_INFO = *((*xd).mi).offset(0);
    (*mbmi).tx_size = (*mb_rd_info).tx_size;
    memcpy(
        ((*mbmi).inter_tx_size).as_mut_ptr() as *mut core::ffi::c_void,
        ((*mb_rd_info).inter_tx_size).as_ptr() as *const core::ffi::c_void,
        ::core::mem::size_of::<[TX_SIZE; 16]>() as usize,
    );
    memcpy(
        (*xd).tx_type_map as *mut core::ffi::c_void,
        ((*mb_rd_info).tx_type_map).as_ptr() as *const core::ffi::c_void,
        (n4 as usize).wrapping_mul(::core::mem::size_of::<u8>() as usize),
    );
    *rd_stats = (*mb_rd_info).rd_stats;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_pixel_diff_dist")]
pub unsafe extern "C-unwind" fn av1_pixel_diff_dist(
    x: *const MACROBLOCK,
    plane: i32,
    blk_row: i32,
    blk_col: i32,
    plane_bsize: BLOCK_SIZE,
    tx_bsize: BLOCK_SIZE,
    block_mse_q8: *mut u32,
) -> i64 {
    let mut visible_rows: i32 = 0;
    let mut visible_cols: i32 = 0;
    let txb_cols: i32 = block_size_wide[tx_bsize as usize] as i32;
    let txb_rows: i32 = block_size_high[tx_bsize as usize] as i32;
    get_visible_dimensions(
        x,
        plane,
        plane_bsize,
        blk_col,
        blk_row,
        txb_cols,
        txb_rows,
        1 != 0,
        &raw mut visible_cols,
        &raw mut visible_rows,
    );
    let mut sse: u64 = 0 as u64;
    if visible_cols > 0 && visible_rows > 0 {
        let diff_stride: i32 = block_size_wide[plane_bsize as usize] as i32;
        let mut diff: *const i16 = (*x).plane[plane as usize].src_diff;
        diff = diff.offset((blk_row * diff_stride + blk_col << MI_SIZE_LOG2) as isize);
        sse = aom_sum_squares_2d_i16.expect("non-null function pointer")(
            diff,
            diff_stride,
            visible_cols,
            visible_rows,
        );
        if !block_mse_q8.is_null() {
            *block_mse_q8 = (256 as u64)
                .wrapping_mul(sse)
                .wrapping_div((visible_cols * visible_rows) as u64)
                as u32;
        }
    } else if !block_mse_q8.is_null() {
        *block_mse_q8 = 0 as u32;
    }
    return sse as i64;
}
#[inline]
unsafe extern "C-unwind" fn pixel_diff_stats(
    x: *mut MACROBLOCK,
    plane: i32,
    blk_row: i32,
    blk_col: i32,
    plane_bsize: BLOCK_SIZE,
    tx_bsize: BLOCK_SIZE,
    block_mse_q8: *mut u32,
    per_px_mean: *mut i64,
    block_var: *mut u64,
) -> i64 {
    let mut visible_rows: i32 = 0;
    let mut visible_cols: i32 = 0;
    let txb_cols: i32 = block_size_wide[tx_bsize as usize] as i32;
    let txb_rows: i32 = block_size_high[tx_bsize as usize] as i32;
    get_visible_dimensions(
        x,
        plane,
        plane_bsize,
        blk_col,
        blk_row,
        txb_cols,
        txb_rows,
        1 != 0,
        &raw mut visible_cols,
        &raw mut visible_rows,
    );
    let mut sse: u64 = 0 as u64;
    if visible_cols > 0 && visible_rows > 0 {
        let diff_stride: i32 = block_size_wide[plane_bsize as usize] as i32;
        let mut diff: *const i16 = (*x).plane[plane as usize].src_diff;
        diff = diff.offset((blk_row * diff_stride + blk_col << MI_SIZE_LOG2) as isize);
        let mut sum: i32 = 0;
        sse = aom_sum_sse_2d_i16.expect("non-null function pointer")(
            diff,
            diff_stride,
            visible_cols,
            visible_rows,
            &raw mut sum,
        );
        let norm_factor: f64 = 1.0f64 / (visible_cols * visible_rows) as f64;
        let sign_sum: i32 = if sum > 0 { 1 } else { -1 };
        *per_px_mean = ((norm_factor * abs(sum) as f64) as i64) << 7;
        *per_px_mean = sign_sum as i64 * *per_px_mean;
        *block_mse_q8 = (norm_factor * (256 as u64).wrapping_mul(sse) as f64) as u32;
        *block_var = sse.wrapping_sub((norm_factor * sum as f64 * sum as f64) as u64);
    } else {
        *block_mse_q8 = 0 as u32;
        *block_var = 0 as u64;
        *per_px_mean = 0 as i64;
    }
    return sse as i64;
}
unsafe extern "C-unwind" fn predict_skip_txfm(
    x: *mut MACROBLOCK,
    bsize: BLOCK_SIZE,
    dist: *mut i64,
    reduced_tx_set: i32,
) -> i32 {
    let txfm_params: *const TxfmSearchParams = &raw mut (*x).txfm_search_params;
    let bw: i32 = block_size_wide[bsize as usize] as i32;
    let bh: i32 = block_size_high[bsize as usize] as i32;
    let xd: *const MACROBLOCKD = &raw mut (*x).e_mbd;
    let dc_q: i16 = av1_dc_quant_QTX((*x).qindex, 0, (*xd).bd as aom_bit_depth_t) as i16;
    *dist = av1_pixel_diff_dist(x, 0, 0, 0, bsize, bsize, 0 as *mut u32);
    let mse: i64 = *dist / bw as i64 / bh as i64;
    let normalized_dc_q: i16 = (dc_q as i32 >> 3) as i16;
    let mse_thresh: i64 = normalized_dc_q as i64 * normalized_dc_q as i64 / 8 as i64;
    let pred_err: i64 = if (*txfm_params).skip_txfm_level >= 2 as u32 {
        *dist
    } else {
        mse
    };
    if pred_err > mse_thresh {
        return 0;
    } else if (*txfm_params).skip_txfm_level >= 2 as u32 {
        return 1;
    }
    let max_tx_size: i32 = max_predict_sf_tx_size[bsize as usize] as i32;
    let tx_h: i32 = tx_size_high[max_tx_size as usize];
    let tx_w: i32 = tx_size_wide[max_tx_size as usize];
    let mut coefs: crate::platform::Aligned32<[tran_low_t; 1024]> =
        crate::platform::Aligned32([0; 1024]);
    let mut param: TxfmParam = txfm_param {
        tx_type: 0,
        tx_size: 0,
        lossless: 0,
        bd: 0,
        is_hbd: 0,
        tx_set_type: 0,
        eob: 0,
    };
    param.tx_type = DCT_DCT as i32 as TX_TYPE;
    param.tx_size = max_tx_size as TX_SIZE;
    param.bd = (*xd).bd;
    param.is_hbd = is_cur_buf_hbd(xd);
    param.lossless = 0;
    param.tx_set_type = av1_get_ext_tx_set_type(
        param.tx_size,
        is_inter_block(*((*xd).mi).offset(0)),
        reduced_tx_set,
    );
    let bd_idx: i32 = if (*xd).bd == 8 {
        0
    } else if (*xd).bd == 10 {
        1
    } else {
        2
    };
    let max_qcoef_thresh: u32 = skip_pred_threshold[bd_idx as usize][bsize as usize];
    let mut src_diff: *const i16 = (*x).plane[0].src_diff;
    let n_coeff: i32 = tx_w * tx_h;
    let ac_q: i16 = av1_ac_quant_QTX((*x).qindex, 0, (*xd).bd as aom_bit_depth_t) as i16;
    let dc_thresh: u32 = max_qcoef_thresh.wrapping_mul(dc_q as u32);
    let ac_thresh: u32 = max_qcoef_thresh.wrapping_mul(ac_q as u32);
    let mut row: i32 = 0;
    while row < bh {
        let mut col: i32 = 0;
        while col < bw {
            av1_fwd_txfm(
                src_diff.offset(col as isize),
                coefs.0.as_mut_ptr(),
                bw,
                &raw mut param,
            );
            let dc_coef: u32 = (abs(coefs.0[0]) as u32) << 7;
            if dc_coef >= dc_thresh {
                return 0;
            }
            let mut i: i32 = 1;
            while i < n_coeff {
                let ac_coef: u32 = (abs(coefs.0[i as usize]) as u32) << 7;
                if ac_coef >= ac_thresh {
                    return 0;
                }
                i += 1;
            }
            col += tx_w;
        }
        src_diff = src_diff.offset((tx_h * bw) as isize);
        row += tx_h;
    }
    return 1;
}
#[inline]
unsafe extern "C-unwind" fn set_skip_txfm(
    x: *mut MACROBLOCK,
    rd_stats: *mut RD_STATS,
    bsize: BLOCK_SIZE,
    mut dist: i64,
) {
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let mbmi: *mut MB_MODE_INFO = *((*xd).mi).offset(0);
    let n4: i32 = bsize_to_num_blk(bsize) as i32;
    let tx_size: TX_SIZE = max_txsize_rect_lookup[bsize as usize];
    memset(
        (*xd).tx_type_map as *mut core::ffi::c_void,
        DCT_DCT as i32,
        (::core::mem::size_of::<u8>() as usize).wrapping_mul(n4 as usize),
    );
    memset(
        ((*mbmi).inter_tx_size).as_mut_ptr() as *mut core::ffi::c_void,
        tx_size as i32,
        ::core::mem::size_of::<[TX_SIZE; 16]>() as usize,
    );
    (*mbmi).tx_size = tx_size;
    (*rd_stats).skip_txfm = 1 as u8;
    if is_cur_buf_hbd(xd) != 0 {
        dist = dist + (1 << ((*xd).bd - 8) * 2 >> 1) as i64 >> ((*xd).bd - 8) * 2;
    }
    (*rd_stats).sse = dist << 4;
    (*rd_stats).dist = (*rd_stats).sse;
    let mut ctxa: [ENTROPY_CONTEXT; 32] = [0; 32];
    let mut ctxl: [ENTROPY_CONTEXT; 32] = [0; 32];
    av1_get_entropy_contexts(
        bsize,
        &raw mut *((*xd).plane).as_mut_ptr().offset(0),
        ctxa.as_mut_ptr(),
        ctxl.as_mut_ptr(),
    );
    let ta: *mut ENTROPY_CONTEXT = ctxa.as_mut_ptr();
    let tl: *mut ENTROPY_CONTEXT = ctxl.as_mut_ptr();
    let txs_ctx: TX_SIZE = get_txsize_entropy_ctx(tx_size) as TX_SIZE;
    let mut txb_ctx: TXB_CTX = txb_ctx {
        txb_skip_ctx: 0,
        dc_sign_ctx: 0,
    };
    get_txb_ctx(bsize, tx_size, 0, ta, tl, &raw mut txb_ctx);
    let zero_blk_rate: i32 = (*x).coeff_costs.coeff_costs[txs_ctx as usize]
        [PLANE_TYPE_Y as i32 as usize]
        .txb_skip_cost[txb_ctx.txb_skip_ctx as usize][1];
    (*rd_stats).rate = zero_blk_rate
        * (block_size_wide[bsize as usize] as i32 >> tx_size_wide_log2[tx_size as usize])
        * (block_size_high[bsize as usize] as i32 >> tx_size_high_log2[tx_size as usize]);
}
#[inline]
unsafe extern "C-unwind" fn save_mb_rd_info(
    n4: i32,
    hash: u32,
    x: *const MACROBLOCK,
    rd_stats: *const RD_STATS,
    mb_rd_record: *mut MB_RD_RECORD,
) {
    let mut index: i32 = 0;
    if (*mb_rd_record).num < RD_RECORD_BUFFER_LEN {
        index = ((*mb_rd_record).index_start + (*mb_rd_record).num) % RD_RECORD_BUFFER_LEN;
        (*mb_rd_record).num += 1;
    } else {
        index = (*mb_rd_record).index_start;
        (*mb_rd_record).index_start = ((*mb_rd_record).index_start + 1) % RD_RECORD_BUFFER_LEN;
    }
    let mb_rd_info: *mut MB_RD_INFO = &raw mut *((*mb_rd_record).mb_rd_info)
        .as_mut_ptr()
        .offset(index as isize) as *mut MB_RD_INFO;
    let xd: *const MACROBLOCKD = &(*x).e_mbd;
    let mbmi: *const MB_MODE_INFO = *((*xd).mi).offset(0);
    (*mb_rd_info).hash_value = hash;
    (*mb_rd_info).tx_size = (*mbmi).tx_size;
    memcpy(
        ((*mb_rd_info).inter_tx_size).as_mut_ptr() as *mut core::ffi::c_void,
        ((*mbmi).inter_tx_size).as_ptr() as *const core::ffi::c_void,
        ::core::mem::size_of::<[TX_SIZE; 16]>() as usize,
    );
    memcpy(
        ((*mb_rd_info).tx_type_map).as_mut_ptr() as *mut core::ffi::c_void,
        (*xd).tx_type_map as *const core::ffi::c_void,
        (n4 as usize).wrapping_mul(::core::mem::size_of::<u8>() as usize),
    );
    (*mb_rd_info).rd_stats = *rd_stats;
}
#[inline]
unsafe extern "C-unwind" fn push_inter_block_tx_no_split_rd(
    x: *mut MACROBLOCK,
    mbmi: *const MB_MODE_INFO,
    tmp_rd: i64,
    blk_idx: i32,
    prune_inter_tx_split_rd_eval_lvl: i32,
) {
    if cfg!(debug_assertions) as i32 != 0 && !(blk_idx < 1 << (7 - 6) * 2) {
        crate::platform::ferrisma_assert_fail(
            b"blk_idx < MAX_TX_BLOCKS_IN_MAX_SB\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/tx_search.c\0" as *const u8 as *const core::ffi::c_char,
            321 as u32,
            (::core::mem::transmute::<[u8; 32], [core::ffi::c_char; 32]>(
                *b"push_inter_block_tx_no_split_rd\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if prune_inter_tx_split_rd_eval_lvl == 0 {
        return;
    }
    if blk_idx == -1 || tmp_rd == i64::MAX as i64 {
        return;
    }
    if (*mbmi).skip_mode() as i32 != 0 || is_intrabc_block(mbmi) != 0 {
        return;
    }
    if cfg!(debug_assertions) as i32 != 0 && !(prune_inter_tx_split_rd_eval_lvl <= 2) {
        crate::platform::ferrisma_assert_fail(
            b"prune_inter_tx_split_rd_eval_lvl <= 2\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/tx_search.c\0" as *const u8 as *const core::ffi::c_char,
            329 as u32,
            (::core::mem::transmute::<[u8; 32], [core::ffi::c_char; 32]>(
                *b"push_inter_block_tx_no_split_rd\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let num_top_cand: i32 =
        num_inter_tx_no_split_cand[(prune_inter_tx_split_rd_eval_lvl - 1) as usize];
    if cfg!(debug_assertions) as i32 != 0 && !(num_top_cand <= 4) {
        crate::platform::ferrisma_assert_fail(
            b"num_top_cand <= TOP_INTER_TX_NO_SPLIT_COUNT\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/tx_search.c\0" as *const u8 as *const core::ffi::c_char,
            332 as u32,
            (::core::mem::transmute::<[u8; 32], [core::ffi::c_char; 32]>(
                *b"push_inter_block_tx_no_split_rd\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let mut i: i32 = 0;
    while i < num_top_cand {
        if tmp_rd < (*x).top_inter_tx_no_split_rd[blk_idx as usize][i as usize] {
            let mut j: i32 = num_top_cand - 1;
            while j > i {
                (*x).top_inter_tx_no_split_rd[blk_idx as usize][j as usize] =
                    (*x).top_inter_tx_no_split_rd[blk_idx as usize][(j - 1) as usize];
                j -= 1;
            }
            (*x).top_inter_tx_no_split_rd[blk_idx as usize][i as usize] = tmp_rd;
            break;
        } else {
            i += 1;
        }
    }
}
#[inline]
unsafe extern "C-unwind" fn prune_tx_split_eval_using_no_split_rd(
    x: *const MACROBLOCK,
    mbmi: *const MB_MODE_INFO,
    tmp_rd: i64,
    blk_idx: i32,
    prune_inter_tx_split_rd_eval_lvl: i32,
) -> bool {
    if prune_inter_tx_split_rd_eval_lvl == 0 {
        return 0 != 0;
    }
    if blk_idx == -1 || tmp_rd == i64::MAX as i64 {
        return 0 != 0;
    }
    if (*mbmi).skip_mode() as i32 != 0 || is_intrabc_block(mbmi) != 0 {
        return 0 != 0;
    }
    if cfg!(debug_assertions) as i32 != 0 && !(prune_inter_tx_split_rd_eval_lvl <= 2) {
        crate::platform::ferrisma_assert_fail(
            b"prune_inter_tx_split_rd_eval_lvl <= 2\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/tx_search.c\0" as *const u8 as *const core::ffi::c_char,
            358 as u32,
            (::core::mem::transmute::<[u8; 38], [core::ffi::c_char; 38]>(
                *b"prune_tx_split_eval_using_no_split_rd\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let num_top_cand: i32 =
        num_inter_tx_no_split_cand[(prune_inter_tx_split_rd_eval_lvl - 1) as usize];
    if cfg!(debug_assertions) as i32 != 0 && !(num_top_cand <= 4) {
        crate::platform::ferrisma_assert_fail(
            b"num_top_cand <= TOP_INTER_TX_NO_SPLIT_COUNT\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/tx_search.c\0" as *const u8 as *const core::ffi::c_char,
            361 as u32,
            (::core::mem::transmute::<[u8; 38], [core::ffi::c_char; 38]>(
                *b"prune_tx_split_eval_using_no_split_rd\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if (*x).top_inter_tx_no_split_rd[blk_idx as usize][(num_top_cand - 1) as usize]
        == i64::MAX as i64
    {
        return 0 != 0;
    }
    if tmp_rd > (*x).top_inter_tx_no_split_rd[blk_idx as usize][(num_top_cand - 1) as usize] {
        return 1 != 0;
    }
    return 0 != 0;
}
unsafe extern "C-unwind" fn get_search_init_depth(
    mi_width: i32,
    mi_height: i32,
    is_inter: i32,
    sf: *const SPEED_FEATURES,
    tx_size_search_method: i32,
) -> i32 {
    if tx_size_search_method == USE_LARGESTALL as i32 {
        return MAX_VARTX_DEPTH;
    }
    if (*sf).tx_sf.tx_size_search_lgr_block != 0 {
        if mi_width > mi_size_wide[BLOCK_64X64 as i32 as usize] as i32
            || mi_height > mi_size_high[BLOCK_64X64 as i32 as usize] as i32
        {
            return MAX_VARTX_DEPTH;
        }
    }
    if is_inter != 0 {
        return if mi_height != mi_width {
            (*sf).tx_sf.inter_tx_size_search_init_depth_rect
        } else {
            (*sf).tx_sf.inter_tx_size_search_init_depth_sqr
        };
    } else {
        return if mi_height != mi_width {
            (*sf).tx_sf.intra_tx_size_search_init_depth_rect
        } else {
            (*sf).tx_sf.intra_tx_size_search_init_depth_sqr
        };
    };
}
#[inline]
unsafe extern "C-unwind" fn inverse_transform_block_facade(
    x: *mut MACROBLOCK,
    plane: i32,
    block: i32,
    blk_row: i32,
    blk_col: i32,
    eob: i32,
    reduced_tx_set: i32,
) {
    if eob == 0 {
        return;
    }
    let p: *mut macroblock_plane =
        &raw mut *((*x).plane).as_mut_ptr().offset(plane as isize) as *mut macroblock_plane;
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let dqcoeff: *mut tran_low_t = ((*p).dqcoeff).offset((block << 4) as isize);
    let plane_type: PLANE_TYPE = get_plane_type(plane) as PLANE_TYPE;
    let tx_size: TX_SIZE = av1_get_tx_size(plane, xd) as TX_SIZE;
    let tx_type: TX_TYPE =
        av1_get_tx_type(xd, plane_type, blk_row, blk_col, tx_size, reduced_tx_set) as TX_TYPE;
    let pd: *mut macroblockd_plane =
        &raw mut *((*xd).plane).as_mut_ptr().offset(plane as isize) as *mut macroblockd_plane;
    let dst_stride: i32 = (*pd).dst.stride;
    let dst: *mut u8 = &raw mut *((*pd).dst.buf)
        .offset((blk_row * dst_stride + blk_col << MI_SIZE_LOG2) as isize)
        as *mut u8;
    av1_inverse_transform_block(
        xd,
        dqcoeff,
        plane,
        tx_type,
        tx_size,
        dst,
        dst_stride,
        eob,
        reduced_tx_set,
    );
}
#[inline]
unsafe extern "C-unwind" fn recon_intra(
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    plane: i32,
    block: i32,
    blk_row: i32,
    blk_col: i32,
    plane_bsize: BLOCK_SIZE,
    tx_size: TX_SIZE,
    txb_ctx: *const TXB_CTX,
    skip_trellis: i32,
    best_tx_type: TX_TYPE,
    do_quant: i32,
    rate_cost: *mut i32,
    best_eob: u16,
) {
    let cm: *const AV1_COMMON = &(*cpi).common;
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let mbmi: *mut MB_MODE_INFO = *((*xd).mi).offset(0);
    let is_inter: i32 = is_inter_block(mbmi) as i32;
    if is_inter == 0
        && best_eob as i32 != 0
        && (blk_row + tx_size_high_unit[tx_size as usize]
            < mi_size_high[plane_bsize as usize] as i32
            || blk_col + tx_size_wide_unit[tx_size as usize]
                < mi_size_wide[plane_bsize as usize] as i32)
    {
        if do_quant != 0 {
            let mut txfm_param_intra: TxfmParam = txfm_param {
                tx_type: 0,
                tx_size: 0,
                lossless: 0,
                bd: 0,
                is_hbd: 0,
                tx_set_type: 0,
                eob: 0,
            };
            let mut quant_param_intra: QUANT_PARAM = QUANT_PARAM {
                log_scale: 0,
                tx_size: 0,
                qmatrix: 0 as *const qm_val_t,
                iqmatrix: 0 as *const qm_val_t,
                use_quant_b_adapt: 0,
                use_optimize_b: 0,
                xform_quant_idx: 0,
            };
            av1_setup_xform(cm, x, tx_size, best_tx_type, &raw mut txfm_param_intra);
            av1_setup_quant(
                tx_size,
                (skip_trellis == 0) as i32,
                if skip_trellis != 0 {
                    if USE_B_QUANT_NO_TRELLIS != 0 {
                        AV1_XFORM_QUANT_B as i32
                    } else {
                        AV1_XFORM_QUANT_FP as i32
                    }
                } else {
                    AV1_XFORM_QUANT_FP as i32
                },
                (*cpi).oxcf.q_cfg.quant_b_adapt,
                &raw mut quant_param_intra,
            );
            av1_setup_qmatrix(
                &(*cm).quant_params,
                xd,
                plane,
                tx_size,
                best_tx_type,
                &raw mut quant_param_intra,
            );
            av1_xform_quant(
                x,
                plane,
                block,
                blk_row,
                blk_col,
                plane_bsize,
                &raw mut txfm_param_intra,
                &raw mut quant_param_intra,
            );
            if quant_param_intra.use_optimize_b != 0 {
                av1_optimize_b(
                    cpi as *const AV1_COMP,
                    x,
                    plane,
                    block,
                    tx_size,
                    best_tx_type,
                    txb_ctx,
                    rate_cost,
                );
            }
        }
        inverse_transform_block_facade(
            x,
            plane,
            block,
            blk_row,
            blk_col,
            *((*x).plane[plane as usize].eobs).offset(block as isize) as i32,
            (*cm).features.reduced_tx_set_used as i32,
        );
        if plane == 0
            && *((*x).plane[plane as usize].eobs).offset(block as isize) as i32 == 0
            && best_tx_type as i32 != DCT_DCT as i32
        {
            update_txk_array(xd, blk_row, blk_col, tx_size, DCT_DCT as i32 as TX_TYPE);
        }
    }
}
unsafe extern "C-unwind" fn pixel_dist(
    cpi: *const AV1_COMP,
    x: *const MACROBLOCK,
    plane: i32,
    src: *const u8,
    src_stride: i32,
    dst: *const u8,
    dst_stride: i32,
    blk_row: i32,
    blk_col: i32,
    plane_bsize: BLOCK_SIZE,
    tx_bsize: BLOCK_SIZE,
) -> u32 {
    let mut txb_rows: i32 = 0;
    let mut txb_cols: i32 = 0;
    let mut visible_rows: i32 = 0;
    let mut visible_cols: i32 = 0;
    txb_cols = block_size_wide[tx_bsize as usize] as i32;
    txb_rows = block_size_high[tx_bsize as usize] as i32;
    get_visible_dimensions(
        x,
        plane,
        plane_bsize,
        blk_col,
        blk_row,
        txb_cols,
        txb_rows,
        1 != 0,
        &raw mut visible_cols,
        &raw mut visible_rows,
    );
    if cfg!(debug_assertions) as i32 != 0 && !(visible_rows > 0) {
        crate::platform::ferrisma_assert_fail(
            b"visible_rows > 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/tx_search.c\0" as *const u8 as *const core::ffi::c_char,
            994 as u32,
            (::core::mem::transmute::<[u8; 11], [core::ffi::c_char; 11]>(*b"pixel_dist\0"))
                .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(visible_cols > 0) {
        crate::platform::ferrisma_assert_fail(
            b"visible_cols > 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/tx_search.c\0" as *const u8 as *const core::ffi::c_char,
            995 as u32,
            (::core::mem::transmute::<[u8; 11], [core::ffi::c_char; 11]>(*b"pixel_dist\0"))
                .as_ptr(),
        );
    } else {
    };
    let sse: u32 = pixel_dist_visible_only(
        cpi,
        x,
        src,
        src_stride,
        dst,
        dst_stride,
        tx_bsize,
        txb_rows,
        txb_cols,
        visible_rows,
        visible_cols,
    );
    return sse;
}
#[inline]
unsafe extern "C-unwind" fn dist_block_px_domain(
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    plane: i32,
    plane_bsize: BLOCK_SIZE,
    block: i32,
    blk_row: i32,
    blk_col: i32,
    tx_size: TX_SIZE,
) -> i64 {
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let p: *const macroblock_plane =
        &raw mut *((*x).plane).as_mut_ptr().offset(plane as isize) as *mut macroblock_plane;
    let eob: u16 = *((*p).eobs).offset(block as isize);
    let tx_bsize: BLOCK_SIZE = txsize_to_bsize[tx_size as usize];
    let bsw: i32 = block_size_wide[tx_bsize as usize] as i32;
    let bsh: i32 = block_size_high[tx_bsize as usize] as i32;
    let src_stride: i32 = (*x).plane[plane as usize].src.stride;
    let dst_stride: i32 = (*xd).plane[plane as usize].dst.stride;
    let src_idx: i32 = blk_row * src_stride + blk_col << MI_SIZE_LOG2;
    let dst_idx: i32 = blk_row * dst_stride + blk_col << MI_SIZE_LOG2;
    let src: *const u8 = &raw mut *((*((*x).plane).as_mut_ptr().offset(plane as isize)).src.buf)
        .offset(src_idx as isize) as *mut u8;
    let dst: *const u8 = &raw mut *((*((*xd).plane).as_mut_ptr().offset(plane as isize)).dst.buf)
        .offset(dst_idx as isize) as *mut u8;
    let dqcoeff: *const tran_low_t = ((*p).dqcoeff).offset((block << 4) as isize);
    if cfg!(debug_assertions) as i32 != 0 && cpi.is_null() {
        crate::platform::ferrisma_assert_fail(
            b"cpi != NULL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/tx_search.c\0" as *const u8 as *const core::ffi::c_char,
            1023 as u32,
            (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                *b"dist_block_px_domain\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(tx_size_wide_log2[0] == tx_size_high_log2[0]) {
        crate::platform::ferrisma_assert_fail(
            b"tx_size_wide_log2[0] == tx_size_high_log2[0]\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/tx_search.c\0" as *const u8 as *const core::ffi::c_char,
            1024 as u32,
            (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                *b"dist_block_px_domain\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let mut recon: *mut u8 = 0 as *mut u8;
    let mut recon16 = crate::platform::Aligned16(core::mem::MaybeUninit::<[u16; 4096]>::uninit());
    if is_cur_buf_hbd(xd) != 0 {
        recon = (recon16.0.as_mut_ptr() as usize >> 1) as *mut u8;
        aom_highbd_convolve_copy_c(
            ((dst as usize) << 1) as *mut u16,
            dst_stride as isize,
            ((recon as usize) << 1) as *mut u16,
            MAX_TX_SIZE as isize,
            bsw,
            bsh,
        );
    } else {
        recon = recon16.0.as_mut_ptr() as *mut u8;
        aom_convolve_copy_c(
            dst,
            dst_stride as isize,
            recon,
            MAX_TX_SIZE as isize,
            bsw,
            bsh,
        );
    }
    let plane_type: PLANE_TYPE = get_plane_type(plane) as PLANE_TYPE;
    let tx_type: TX_TYPE = av1_get_tx_type(
        xd,
        plane_type,
        blk_row,
        blk_col,
        tx_size,
        (*cpi).common.features.reduced_tx_set_used as i32,
    );
    av1_inverse_transform_block(
        xd,
        dqcoeff,
        plane,
        tx_type,
        tx_size,
        recon,
        MAX_TX_SIZE,
        eob as i32,
        (*cpi).common.features.reduced_tx_set_used as i32,
    );
    return (16 as u32).wrapping_mul(pixel_dist(
        cpi,
        x,
        plane,
        src,
        src_stride,
        recon,
        MAX_TX_SIZE,
        blk_row,
        blk_col,
        plane_bsize,
        tx_bsize,
    )) as i64;
}
static prune_factors: [i32; 5] = [200, 200, 120, 80, 40];
static mul_factors: [i32; 5] = [80, 80, 70, 50, 30];
#[inline]
unsafe extern "C-unwind" fn sort_rd(rds: *mut i64, txk: *mut i32, len: i32) {
    let mut i: i32 = 0;
    let mut j: i32 = 0;
    let mut k: i32 = 0;
    i = 1;
    while i <= len - 1 {
        j = 0;
        while j < i {
            if *rds.offset(j as isize) > *rds.offset(i as isize) {
                let mut temprd: i64 = 0;
                let mut tempi: i32 = 0;
                temprd = *rds.offset(i as isize);
                tempi = *txk.offset(i as isize);
                k = i;
                while k > j {
                    *rds.offset(k as isize) = *rds.offset((k - 1) as isize);
                    *txk.offset(k as isize) = *txk.offset((k - 1) as isize);
                    k -= 1;
                }
                *rds.offset(j as isize) = temprd;
                *txk.offset(j as isize) = tempi;
                break;
            } else {
                j += 1;
            }
        }
        i += 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn av1_block_error_qm(
    coeff: *const tran_low_t,
    dqcoeff: *const tran_low_t,
    block_size: isize,
    qmatrix: *const qm_val_t,
    scan: *const i16,
    ssz: *mut i64,
    bd: i32,
) -> i64 {
    let mut i: i32 = 0;
    let mut error: i64 = 0 as i64;
    let mut sqcoeff: i64 = 0 as i64;
    let shift: i32 = 2 * (bd - 8);
    let rounding: i32 = 1 << shift >> 1;
    i = 0;
    while (i as isize) < block_size {
        let weight: i64 = *qmatrix.offset(*scan.offset(i as isize) as isize) as i64;
        let mut dd: i64 = (*coeff.offset(i as isize) - *dqcoeff.offset(i as isize)) as i64;
        dd *= weight;
        let mut cc: i64 = *coeff.offset(i as isize) as i64;
        cc *= weight;
        error += dd * dd + (1 << 2 * AOM_QM_BITS - 1) as i64 >> 2 * AOM_QM_BITS;
        sqcoeff += cc * cc + (1 << 2 * AOM_QM_BITS - 1) as i64 >> 2 * AOM_QM_BITS;
        i += 1;
    }
    error = error + rounding as i64 >> shift;
    sqcoeff = sqcoeff + rounding as i64 >> shift;
    *ssz = sqcoeff;
    return error;
}
#[inline]
unsafe extern "C-unwind" fn dist_block_tx_domain(
    x: *mut MACROBLOCK,
    plane: i32,
    block: i32,
    tx_size: TX_SIZE,
    qmatrix: *const qm_val_t,
    scan: *const i16,
    out_dist: *mut i64,
    out_sse: *mut i64,
) {
    let p: *const macroblock_plane =
        &raw mut *((*x).plane).as_mut_ptr().offset(plane as isize) as *mut macroblock_plane;
    let buffer_length: i32 = av1_get_max_eob(tx_size) as i32;
    let mut this_sse: i64 = 0;
    let shift: i32 = (MAX_TX_SCALE - av1_get_tx_scale(tx_size)) * 2;
    let block_offset: i32 = block << 4;
    let coeff: *mut tran_low_t = ((*p).coeff).offset(block_offset as isize);
    let dqcoeff: *mut tran_low_t = ((*p).dqcoeff).offset(block_offset as isize);
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    if is_cur_buf_hbd(xd) != 0 {
        if qmatrix.is_null() || (*x).txfm_search_params.use_qm_dist_metric == 0 {
            *out_dist = av1_highbd_block_error.expect("non-null function pointer")(
                coeff,
                dqcoeff,
                buffer_length as isize,
                &raw mut this_sse,
                (*xd).bd,
            );
        } else {
            *out_dist = av1_block_error_qm(
                coeff,
                dqcoeff,
                buffer_length as isize,
                qmatrix,
                scan,
                &raw mut this_sse,
                (*xd).bd,
            );
        }
    } else if qmatrix.is_null() || (*x).txfm_search_params.use_qm_dist_metric == 0 {
        *out_dist = av1_block_error.expect("non-null function pointer")(
            coeff,
            dqcoeff,
            buffer_length as isize,
            &raw mut this_sse,
        );
    } else {
        *out_dist = av1_block_error_qm(
            coeff,
            dqcoeff,
            buffer_length as isize,
            qmatrix,
            scan,
            &raw mut this_sse,
            8,
        );
    }
    *out_dist = if shift < 0 {
        *out_dist << -shift
    } else {
        *out_dist >> shift
    };
    *out_sse = if shift < 0 {
        this_sse << -shift
    } else {
        this_sse >> shift
    };
}
unsafe extern "C-unwind" fn prune_txk_type_separ(
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    plane: i32,
    block: i32,
    tx_size: TX_SIZE,
    blk_row: i32,
    blk_col: i32,
    plane_bsize: BLOCK_SIZE,
    txk_map: *mut i32,
    allowed_tx_mask: i16,
    prune_factor: i32,
    txb_ctx: *const TXB_CTX,
    reduced_tx_set_used: i32,
    ref_best_rd: i64,
    mut num_sel: i32,
) -> u16 {
    let cm: *const AV1_COMMON = &(*cpi).common;
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let mut idx: i32 = 0;
    let mut rds_v: [i64; 4] = [0; 4];
    let mut rds_h: [i64; 4] = [0; 4];
    let mut idx_v: [i32; 4] = [0, 1, 2, 3];
    let mut idx_h: [i32; 4] = [0, 1, 2, 3];
    let mut skip_v: [i32; 4] = [0; 4];
    let mut skip_h: [i32; 4] = [0; 4];
    let idx_map: [i32; 16] = [
        DCT_DCT as i32,
        DCT_ADST as i32,
        DCT_FLIPADST as i32,
        V_DCT as i32,
        ADST_DCT as i32,
        ADST_ADST as i32,
        ADST_FLIPADST as i32,
        V_ADST as i32,
        FLIPADST_DCT as i32,
        FLIPADST_ADST as i32,
        FLIPADST_FLIPADST as i32,
        V_FLIPADST as i32,
        H_DCT as i32,
        H_ADST as i32,
        H_FLIPADST as i32,
        IDTX as i32,
    ];
    let sel_pattern_v: [i32; 16] = [0, 0, 1, 1, 0, 2, 1, 2, 2, 0, 3, 1, 3, 2, 3, 3];
    let sel_pattern_h: [i32; 16] = [0, 1, 0, 1, 2, 0, 2, 1, 2, 3, 0, 3, 1, 3, 2, 3];
    let mut quant_param: QUANT_PARAM = QUANT_PARAM {
        log_scale: 0,
        tx_size: 0,
        qmatrix: 0 as *const qm_val_t,
        iqmatrix: 0 as *const qm_val_t,
        use_quant_b_adapt: 0,
        use_optimize_b: 0,
        xform_quant_idx: 0,
    };
    let mut txfm_param: TxfmParam = txfm_param {
        tx_type: 0,
        tx_size: 0,
        lossless: 0,
        bd: 0,
        is_hbd: 0,
        tx_set_type: 0,
        eob: 0,
    };
    av1_setup_xform(
        cm,
        x,
        tx_size,
        DCT_DCT as i32 as TX_TYPE,
        &raw mut txfm_param,
    );
    av1_setup_quant(
        tx_size,
        1,
        AV1_XFORM_QUANT_B as i32,
        (*cpi).oxcf.q_cfg.quant_b_adapt,
        &raw mut quant_param,
    );
    let mut tx_type: i32 = 0;
    if cfg!(debug_assertions) as i32 != 0
        && !(txsize_sqr_up_map[tx_size as usize] as i32 <= TX_16X16 as i32)
    {
        crate::platform::ferrisma_assert_fail(
            b"txsize_sqr_up_map[tx_size] <= TX_16X16\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/tx_search.c\0" as *const u8 as *const core::ffi::c_char,
            1195 as u32,
            (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                *b"prune_txk_type_separ\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    txfm_param.tx_set_type = EXT_TX_SET_ALL16 as i32 as TxSetType;
    let mut rate_cost: i32 = 0;
    let mut dist: i64 = 0 as i64;
    let mut sse: i64 = 0 as i64;
    idx = 0;
    while idx < 4 {
        tx_type = idx_map[idx as usize];
        txfm_param.tx_type = tx_type as TX_TYPE;
        av1_setup_qmatrix(
            &(*cm).quant_params,
            xd,
            plane,
            tx_size,
            tx_type as TX_TYPE,
            &raw mut quant_param,
        );
        av1_xform_quant(
            x,
            plane,
            block,
            blk_row,
            blk_col,
            plane_bsize,
            &raw mut txfm_param,
            &raw mut quant_param,
        );
        let scan_order: *const SCAN_ORDER =
            get_scan(txfm_param.tx_size, txfm_param.tx_type) as *const SCAN_ORDER;
        dist_block_tx_domain(
            x,
            plane,
            block,
            tx_size,
            quant_param.qmatrix,
            (*scan_order).scan,
            &raw mut dist,
            &raw mut sse,
        );
        rate_cost = av1_cost_coeffs_txb_laplacian(
            x,
            plane,
            block,
            tx_size,
            tx_type as TX_TYPE,
            txb_ctx,
            reduced_tx_set_used,
            0,
        );
        rds_h[idx as usize] = (rate_cost as i64 * (*x).rdmult as i64 + (1 << 9 >> 1) as i64 >> 9)
            + dist * (1 << RDDIV_BITS) as i64;
        if rds_h[idx as usize] - (rds_h[idx as usize] >> 2) > ref_best_rd {
            skip_h[idx as usize] = 1;
        }
        idx += 1;
    }
    sort_rd(rds_h.as_mut_ptr(), idx_h.as_mut_ptr(), 4);
    idx = 1;
    while idx < 4 {
        if rds_h[idx as usize] as f64 > rds_h[0] as f64 * 1.2f64 {
            skip_h[idx_h[idx as usize] as usize] = 1;
        }
        idx += 1;
    }
    if skip_h[idx_h[0] as usize] != 0 {
        return 0xffff as u16;
    }
    rds_v[0] = rds_h[0];
    let start_v: i32 = 1;
    let end_v: i32 = 4;
    let idx_map_v: *const i32 = idx_map.as_ptr().offset(idx_h[0] as isize);
    idx = start_v;
    while idx < end_v {
        tx_type = *idx_map_v.offset((idx_v[idx as usize] * 4) as isize);
        txfm_param.tx_type = tx_type as TX_TYPE;
        av1_setup_qmatrix(
            &(*cm).quant_params,
            xd,
            plane,
            tx_size,
            tx_type as TX_TYPE,
            &raw mut quant_param,
        );
        av1_xform_quant(
            x,
            plane,
            block,
            blk_row,
            blk_col,
            plane_bsize,
            &raw mut txfm_param,
            &raw mut quant_param,
        );
        let scan_order_0: *const SCAN_ORDER =
            get_scan(txfm_param.tx_size, txfm_param.tx_type) as *const SCAN_ORDER;
        dist_block_tx_domain(
            x,
            plane,
            block,
            tx_size,
            quant_param.qmatrix,
            (*scan_order_0).scan,
            &raw mut dist,
            &raw mut sse,
        );
        rate_cost = av1_cost_coeffs_txb_laplacian(
            x,
            plane,
            block,
            tx_size,
            tx_type as TX_TYPE,
            txb_ctx,
            reduced_tx_set_used,
            0,
        );
        rds_v[idx as usize] = (rate_cost as i64 * (*x).rdmult as i64 + (1 << 9 >> 1) as i64 >> 9)
            + dist * (1 << RDDIV_BITS) as i64;
        if rds_v[idx as usize] - (rds_v[idx as usize] >> 2) > ref_best_rd {
            skip_v[idx as usize] = 1;
        }
        idx += 1;
    }
    sort_rd(rds_v.as_mut_ptr(), idx_v.as_mut_ptr(), 4);
    idx = 1;
    while idx < 4 {
        if rds_v[idx as usize] as f64 > rds_v[0] as f64 * 1.2f64 {
            skip_v[idx_v[idx as usize] as usize] = 1;
        }
        idx += 1;
    }
    let mut i_v: i32 = 0;
    let mut i_h: i32 = 0;
    let mut rds: [i64; 16] = [0; 16];
    let mut num_cand: i32 = 0;
    let mut last: i32 = TX_TYPES as i32 - 1;
    let mut i: i32 = 0;
    while i < 16 {
        i_v = sel_pattern_v[i as usize];
        i_h = sel_pattern_h[i as usize];
        tx_type = idx_map[(idx_v[i_v as usize] * 4 + idx_h[i_h as usize]) as usize];
        if allowed_tx_mask as i32 & 1 << tx_type == 0
            || skip_h[idx_h[i_h as usize] as usize] != 0
            || skip_v[idx_v[i_v as usize] as usize] != 0
        {
            *txk_map.offset(last as isize) = tx_type;
            last -= 1;
        } else {
            *txk_map.offset(num_cand as isize) = tx_type;
            rds[num_cand as usize] = rds_v[i_v as usize] + rds_h[i_h as usize];
            if rds[num_cand as usize] == 0 as i64 {
                rds[num_cand as usize] = 1 as i64;
            }
            num_cand += 1;
        }
        i += 1;
    }
    sort_rd(rds.as_mut_ptr(), txk_map as *mut i32, num_cand);
    let mut prune: u16 = !(1 << *txk_map.offset(0)) as u16;
    num_sel = if num_sel < num_cand {
        num_sel
    } else {
        num_cand
    };
    let mut i_0: i32 = 1;
    while i_0 < num_sel {
        let factor: i64 = 1800 as i64 * (rds[i_0 as usize] - rds[0]) / rds[0];
        if !(factor < prune_factor as i64) {
            break;
        }
        prune = (prune as i32 & !(1 << *txk_map.offset(i_0 as isize))) as u16;
        i_0 += 1;
    }
    return prune;
}
unsafe extern "C-unwind" fn prune_txk_type(
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    plane: i32,
    block: i32,
    tx_size: TX_SIZE,
    blk_row: i32,
    blk_col: i32,
    plane_bsize: BLOCK_SIZE,
    txk_map: *mut i32,
    allowed_tx_mask: u16,
    prune_factor: i32,
    txb_ctx: *const TXB_CTX,
    reduced_tx_set_used: i32,
) -> u16 {
    let cm: *const AV1_COMMON = &(*cpi).common;
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let mut tx_type: i32 = 0;
    let mut rds: [i64; 16] = [0; 16];
    let mut num_cand: i32 = 0;
    let mut last: i32 = TX_TYPES as i32 - 1;
    let mut txfm_param: TxfmParam = txfm_param {
        tx_type: 0,
        tx_size: 0,
        lossless: 0,
        bd: 0,
        is_hbd: 0,
        tx_set_type: 0,
        eob: 0,
    };
    let mut quant_param: QUANT_PARAM = QUANT_PARAM {
        log_scale: 0,
        tx_size: 0,
        qmatrix: 0 as *const qm_val_t,
        iqmatrix: 0 as *const qm_val_t,
        use_quant_b_adapt: 0,
        use_optimize_b: 0,
        xform_quant_idx: 0,
    };
    av1_setup_xform(
        cm,
        x,
        tx_size,
        DCT_DCT as i32 as TX_TYPE,
        &raw mut txfm_param,
    );
    av1_setup_quant(
        tx_size,
        1,
        AV1_XFORM_QUANT_B as i32,
        (*cpi).oxcf.q_cfg.quant_b_adapt,
        &raw mut quant_param,
    );
    let mut idx: i32 = 0;
    while idx < TX_TYPES as i32 {
        tx_type = idx;
        let mut rate_cost: i32 = 0;
        let mut dist: i64 = 0 as i64;
        let mut sse: i64 = 0 as i64;
        if allowed_tx_mask as i32 & 1 << tx_type == 0 {
            *txk_map.offset(last as isize) = tx_type;
            last -= 1;
        } else {
            txfm_param.tx_type = tx_type as TX_TYPE;
            av1_setup_qmatrix(
                &(*cm).quant_params,
                xd,
                plane,
                tx_size,
                tx_type as TX_TYPE,
                &raw mut quant_param,
            );
            av1_xform_quant(
                x,
                plane,
                block,
                blk_row,
                blk_col,
                plane_bsize,
                &raw mut txfm_param,
                &raw mut quant_param,
            );
            rate_cost = av1_cost_coeffs_txb_laplacian(
                x,
                plane,
                block,
                tx_size,
                tx_type as TX_TYPE,
                txb_ctx,
                reduced_tx_set_used,
                0,
            );
            let scan_order: *const SCAN_ORDER =
                get_scan(txfm_param.tx_size, txfm_param.tx_type) as *const SCAN_ORDER;
            dist_block_tx_domain(
                x,
                plane,
                block,
                tx_size,
                quant_param.qmatrix,
                (*scan_order).scan,
                &raw mut dist,
                &raw mut sse,
            );
            *txk_map.offset(num_cand as isize) = tx_type;
            rds[num_cand as usize] = (rate_cost as i64 * (*x).rdmult as i64 + (1 << 9 >> 1) as i64
                >> 9)
                + dist * (1 << RDDIV_BITS) as i64;
            if rds[num_cand as usize] == 0 as i64 {
                rds[num_cand as usize] = 1 as i64;
            }
            num_cand += 1;
        }
        idx += 1;
    }
    if num_cand == 0 {
        return 0xffff as u16;
    }
    sort_rd(rds.as_mut_ptr(), txk_map as *mut i32, num_cand);
    let mut prune: u16 = !(1 << *txk_map.offset(0)) as u16;
    let mut factor: i64 = 0 as i64;
    let mut idx_0: i32 = 1;
    while idx_0 < num_cand {
        factor = 1000 as i64 * (rds[idx_0 as usize] - rds[0]) / rds[0];
        if !(factor < prune_factor as i64) {
            break;
        }
        prune = (prune as i32 & !(1 << *txk_map.offset(idx_0 as isize))) as u16;
        idx_0 += 1;
    }
    return prune;
}
static mut prune_2D_adaptive_thresholds: [*const f32; 19] = [
    core::ptr::addr_of!(c2rust_aom_float_table_0).cast::<f32>() as *const f32,
    core::ptr::addr_of!(c2rust_aom_float_table_1).cast::<f32>() as *const f32,
    core::ptr::addr_of!(c2rust_aom_float_table_2).cast::<f32>() as *const f32,
    0 as *const f32,
    0 as *const f32,
    core::ptr::addr_of!(c2rust_aom_float_table_3).cast::<f32>() as *const f32,
    core::ptr::addr_of!(c2rust_aom_float_table_4).cast::<f32>() as *const f32,
    core::ptr::addr_of!(c2rust_aom_float_table_5).cast::<f32>() as *const f32,
    core::ptr::addr_of!(c2rust_aom_float_table_6).cast::<f32>() as *const f32,
    0 as *const f32,
    0 as *const f32,
    0 as *const f32,
    0 as *const f32,
    core::ptr::addr_of!(c2rust_aom_float_table_7).cast::<f32>() as *const f32,
    core::ptr::addr_of!(c2rust_aom_float_table_8).cast::<f32>() as *const f32,
    0 as *const f32,
    0 as *const f32,
    0 as *const f32,
    0 as *const f32,
];
#[inline]
unsafe extern "C-unwind" fn get_adaptive_thresholds(
    tx_size: TX_SIZE,
    tx_set_type: TxSetType,
    prune_2d_txfm_mode: TX_TYPE_PRUNE_MODE,
) -> f32 {
    let prune_aggr_table: [[i32; 2]; 5] = [[4, 1], [6, 3], [9, 6], [9, 6], [12, 9]];
    let mut pruning_aggressiveness: i32 = 0;
    if tx_set_type as i32 == EXT_TX_SET_ALL16 as i32 {
        pruning_aggressiveness =
            prune_aggr_table[(prune_2d_txfm_mode as i32 - TX_TYPE_PRUNE_1 as i32) as usize][0];
    } else if tx_set_type as i32 == EXT_TX_SET_DTT9_IDTX_1DDCT as i32 {
        pruning_aggressiveness =
            prune_aggr_table[(prune_2d_txfm_mode as i32 - TX_TYPE_PRUNE_1 as i32) as usize][1];
    }
    return *(prune_2D_adaptive_thresholds[tx_size as usize])
        .offset(pruning_aggressiveness as isize);
}
#[inline]
unsafe extern "C-unwind" fn get_energy_distribution_finer(
    diff: *const i16,
    stride: i32,
    bw: i32,
    bh: i32,
    hordist: *mut f32,
    verdist: *mut f32,
) {
    let mut esq: [u32; 256] = [0; 256];
    let w_shift: i32 = if bw <= 8 { 0 } else { 1 };
    let h_shift: i32 = if bh <= 8 { 0 } else { 1 };
    let esq_w: i32 = bw >> w_shift;
    let esq_h: i32 = bh >> h_shift;
    let esq_sz: i32 = esq_w * esq_h;
    let mut i: i32 = 0;
    let mut j: i32 = 0;
    memset(
        esq.as_mut_ptr() as *mut core::ffi::c_void,
        0,
        (esq_sz as usize).wrapping_mul(::core::mem::size_of::<u32>() as usize),
    );
    if w_shift != 0 {
        i = 0;
        while i < bh {
            let cur_esq_row: *mut u32 = esq.as_mut_ptr().offset(((i >> h_shift) * esq_w) as isize);
            let cur_diff_row: *const i16 = diff.offset((i * stride) as isize);
            j = 0;
            while j < bw {
                let fresh0 = &raw mut *cur_esq_row.offset((j >> 1) as isize);
                *fresh0 = (*fresh0).wrapping_add(
                    (*cur_diff_row.offset(j as isize) as i32
                        * *cur_diff_row.offset(j as isize) as i32
                        + *cur_diff_row.offset((j + 1) as isize) as i32
                            * *cur_diff_row.offset((j + 1) as isize) as i32)
                        as u32,
                );
                j += 2;
            }
            i += 1;
        }
    } else {
        i = 0;
        while i < bh {
            let cur_esq_row_0: *mut u32 =
                esq.as_mut_ptr().offset(((i >> h_shift) * esq_w) as isize);
            let cur_diff_row_0: *const i16 = diff.offset((i * stride) as isize);
            j = 0;
            while j < bw {
                let fresh1 = &raw mut *cur_esq_row_0.offset(j as isize);
                *fresh1 = (*fresh1).wrapping_add(
                    (*cur_diff_row_0.offset(j as isize) as i32
                        * *cur_diff_row_0.offset(j as isize) as i32) as u32,
                );
                j += 1;
            }
            i += 1;
        }
    }
    let mut total: u64 = 0 as u64;
    i = 0;
    while i < esq_sz {
        total = total.wrapping_add(esq[i as usize] as u64);
        i += 1;
    }
    if total == 0 as u64 {
        let hor_val: f32 = 1.0f32 / esq_w as f32;
        j = 0;
        while j < esq_w - 1 {
            *hordist.offset(j as isize) = hor_val;
            j += 1;
        }
        let ver_val: f32 = 1.0f32 / esq_h as f32;
        i = 0;
        while i < esq_h - 1 {
            *verdist.offset(i as isize) = ver_val;
            i += 1;
        }
        return;
    }
    let e_recip: f32 = 1.0f32 / total as f32;
    memset(
        hordist as *mut core::ffi::c_void,
        0,
        ((esq_w - 1) as usize).wrapping_mul(::core::mem::size_of::<f32>() as usize),
    );
    memset(
        verdist as *mut core::ffi::c_void,
        0,
        ((esq_h - 1) as usize).wrapping_mul(::core::mem::size_of::<f32>() as usize),
    );
    let mut cur_esq_row_1: *const u32 = 0 as *const u32;
    i = 0;
    while i < esq_h - 1 {
        cur_esq_row_1 = esq.as_mut_ptr().offset((i * esq_w) as isize);
        j = 0;
        while j < esq_w - 1 {
            *hordist.offset(j as isize) += *cur_esq_row_1.offset(j as isize) as f32;
            *verdist.offset(i as isize) += *cur_esq_row_1.offset(j as isize) as f32;
            j += 1;
        }
        *verdist.offset(i as isize) += *cur_esq_row_1.offset(j as isize) as f32;
        i += 1;
    }
    cur_esq_row_1 = esq.as_mut_ptr().offset((i * esq_w) as isize);
    j = 0;
    while j < esq_w - 1 {
        *hordist.offset(j as isize) += *cur_esq_row_1.offset(j as isize) as f32;
        j += 1;
    }
    j = 0;
    while j < esq_w - 1 {
        *hordist.offset(j as isize) *= e_recip;
        j += 1;
    }
    i = 0;
    while i < esq_h - 1 {
        *verdist.offset(i as isize) *= e_recip;
        i += 1;
    }
}
#[inline]
extern "C-unwind" fn check_bit_mask(mask: u16, val: i32) -> bool {
    return mask as i32 & 1 << val != 0;
}
#[inline]
unsafe extern "C-unwind" fn set_bit_mask(mask: *mut u16, val: i32) {
    *mask = (*mask as i32 | 1 << val) as u16;
}
#[inline]
unsafe extern "C-unwind" fn unset_bit_mask(mask: *mut u16, val: i32) {
    *mask = (*mask as i32 & !(1 << val)) as u16;
}
#[cfg(target_arch = "aarch64")]
unsafe extern "C-unwind" fn prune_tx_2D(
    x: *mut MACROBLOCK,
    bsize: BLOCK_SIZE,
    tx_size: TX_SIZE,
    blk_row: i32,
    blk_col: i32,
    tx_set_type: TxSetType,
    prune_2d_txfm_mode: TX_TYPE_PRUNE_MODE,
    txk_map: *mut i32,
    allowed_tx_mask: *mut u16,
) {
    static tx_type_table_2D: [i32; 16] = [
        DCT_DCT as i32,
        DCT_ADST as i32,
        DCT_FLIPADST as i32,
        V_DCT as i32,
        ADST_DCT as i32,
        ADST_ADST as i32,
        ADST_FLIPADST as i32,
        V_ADST as i32,
        FLIPADST_DCT as i32,
        FLIPADST_ADST as i32,
        FLIPADST_FLIPADST as i32,
        V_FLIPADST as i32,
        H_DCT as i32,
        H_ADST as i32,
        H_FLIPADST as i32,
        IDTX as i32,
    ];
    if tx_set_type as i32 != EXT_TX_SET_ALL16 as i32
        && tx_set_type as i32 != EXT_TX_SET_DTT9_IDTX_1DDCT as i32
    {
        return;
    }
    let nn_config_hor: *const NN_CONFIG = av1_tx_type_nnconfig_map_hor[tx_size as usize];
    let nn_config_ver: *const NN_CONFIG = av1_tx_type_nnconfig_map_ver[tx_size as usize];
    if nn_config_hor.is_null() || nn_config_ver.is_null() {
        return;
    }
    let mut hfeatures: [f32; 16] = [0.; 16];
    let mut vfeatures: [f32; 16] = [0.; 16];
    let mut hscores: [f32; 4] = [0.; 4];
    let mut vscores: [f32; 4] = [0.; 4];
    let mut scores_2D_raw: [f32; 16] = [0.; 16];
    let bw: i32 = tx_size_wide[tx_size as usize];
    let bh: i32 = tx_size_high[tx_size as usize];
    let hfeatures_num: i32 = if bw <= 8 { bw } else { bw / 2 };
    let vfeatures_num: i32 = if bh <= 8 { bh } else { bh / 2 };
    if cfg!(debug_assertions) as i32 != 0 && !(hfeatures_num <= 16) {
        crate::platform::ferrisma_assert_fail(
            b"hfeatures_num <= 16\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/tx_search.c\0" as *const u8 as *const core::ffi::c_char,
            1556 as u32,
            (::core::mem::transmute::<[u8; 12], [core::ffi::c_char; 12]>(*b"prune_tx_2D\0"))
                .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(vfeatures_num <= 16) {
        crate::platform::ferrisma_assert_fail(
            b"vfeatures_num <= 16\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/tx_search.c\0" as *const u8 as *const core::ffi::c_char,
            1557 as u32,
            (::core::mem::transmute::<[u8; 12], [core::ffi::c_char; 12]>(*b"prune_tx_2D\0"))
                .as_ptr(),
        );
    } else {
    };
    let p: *const macroblock_plane =
        &raw mut *((*x).plane).as_mut_ptr().offset(0) as *mut macroblock_plane;
    let diff_stride: i32 = block_size_wide[bsize as usize] as i32;
    let diff: *const i16 = ((*p).src_diff)
        .offset((4 * blk_row * diff_stride) as isize)
        .offset((4 * blk_col) as isize);
    get_energy_distribution_finer(
        diff,
        diff_stride,
        bw,
        bh,
        hfeatures.as_mut_ptr(),
        vfeatures.as_mut_ptr(),
    );
    av1_get_horver_correlation_full.expect("non-null function pointer")(
        diff,
        diff_stride,
        bw,
        bh,
        &raw mut *hfeatures.as_mut_ptr().offset((hfeatures_num - 1) as isize),
        &raw mut *vfeatures.as_mut_ptr().offset((vfeatures_num - 1) as isize),
    );
    av1_nn_predict.expect("non-null function pointer")(
        hfeatures.as_mut_ptr(),
        nn_config_hor,
        1,
        hscores.as_mut_ptr(),
    );
    av1_nn_predict.expect("non-null function pointer")(
        vfeatures.as_mut_ptr(),
        nn_config_ver,
        1,
        vscores.as_mut_ptr(),
    );
    let mut i: i32 = 0;
    while i < 4 {
        let cur_scores_2D: *mut f32 = scores_2D_raw.as_mut_ptr().offset((i * 4) as isize);
        *cur_scores_2D.offset(0) = vscores[i as usize] * hscores[0];
        *cur_scores_2D.offset(1) = vscores[i as usize] * hscores[1];
        *cur_scores_2D.offset(2) = vscores[i as usize] * hscores[2];
        *cur_scores_2D.offset(3) = vscores[i as usize] * hscores[3];
        i += 1;
    }
    if cfg!(debug_assertions) as i32 != 0 && !(TX_TYPES as i32 == 16) {
        crate::platform::ferrisma_assert_fail(
            b"TX_TYPES == 16\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/tx_search.c\0" as *const u8 as *const core::ffi::c_char,
            1585 as u32,
            (::core::mem::transmute::<[u8; 12], [core::ffi::c_char; 12]>(*b"prune_tx_2D\0"))
                .as_ptr(),
        );
    } else {
    };
    av1_nn_fast_softmax_16_c(scores_2D_raw.as_mut_ptr(), scores_2D_raw.as_mut_ptr());
    let score_thresh: f32 =
        get_adaptive_thresholds(tx_size, tx_set_type, prune_2d_txfm_mode) as f32;
    let mut max_score_i: i32 = 0;
    let mut max_score: f32 = 0.0f32;
    let mut allow_bitmask: u16 = 0 as u16;
    let mut sum_score: f32 = 0.0f32;
    let mut allow_count: i32 = 0;
    let mut tx_type_allowed: [i32; 16] = [
        TX_TYPE_INVALID as i32,
        TX_TYPE_INVALID as i32,
        TX_TYPE_INVALID as i32,
        TX_TYPE_INVALID as i32,
        TX_TYPE_INVALID as i32,
        TX_TYPE_INVALID as i32,
        TX_TYPE_INVALID as i32,
        TX_TYPE_INVALID as i32,
        TX_TYPE_INVALID as i32,
        TX_TYPE_INVALID as i32,
        TX_TYPE_INVALID as i32,
        TX_TYPE_INVALID as i32,
        TX_TYPE_INVALID as i32,
        TX_TYPE_INVALID as i32,
        TX_TYPE_INVALID as i32,
        TX_TYPE_INVALID as i32,
    ];
    let mut scores_2D: [f32; 16] = [
        -1 as f32, -1 as f32, -1 as f32, -1 as f32, -1 as f32, -1 as f32, -1 as f32, -1 as f32,
        -1 as f32, -1 as f32, -1 as f32, -1 as f32, -1 as f32, -1 as f32, -1 as f32, -1 as f32,
    ];
    let mut tx_idx: i32 = 0;
    while tx_idx < TX_TYPES as i32 {
        let allow_tx_type: i32 =
            check_bit_mask(*allowed_tx_mask, tx_type_table_2D[tx_idx as usize]) as i32;
        if !(allow_tx_type == 0) {
            if scores_2D_raw[tx_idx as usize] > max_score {
                max_score = scores_2D_raw[tx_idx as usize];
                max_score_i = tx_idx;
            }
            if scores_2D_raw[tx_idx as usize] >= score_thresh {
                set_bit_mask(&raw mut allow_bitmask, tx_type_table_2D[tx_idx as usize]);
                sum_score += scores_2D_raw[tx_idx as usize];
                scores_2D[allow_count as usize] = scores_2D_raw[tx_idx as usize];
                tx_type_allowed[allow_count as usize] = tx_type_table_2D[tx_idx as usize];
                allow_count += 1;
            }
        }
        tx_idx += 1;
    }
    if !check_bit_mask(allow_bitmask, tx_type_table_2D[max_score_i as usize]) {
        set_bit_mask(
            &raw mut allow_bitmask,
            tx_type_table_2D[max_score_i as usize],
        );
        memcpy(
            txk_map as *mut core::ffi::c_void,
            core::ptr::addr_of!(tx_type_table_2D).cast::<i32>() as *const core::ffi::c_void,
            ::core::mem::size_of::<[i32; 16]>() as usize,
        );
        *allowed_tx_mask = allow_bitmask;
        return;
    }
    if allow_count <= 8 {
        av1_sort_fi32_8(
            scores_2D.as_mut_ptr(),
            tx_type_allowed.as_mut_ptr() as *mut i32,
        );
    } else {
        av1_sort_fi32_16(
            scores_2D.as_mut_ptr(),
            tx_type_allowed.as_mut_ptr() as *mut i32,
        );
    }
    if prune_2d_txfm_mode as i32 >= TX_TYPE_PRUNE_4 as i32 {
        let mut temp_score: f32 = 0.0f32;
        let mut score_ratio: f32 = 0.0f32;
        let mut tx_idx_0: i32 = 0;
        let mut tx_count: i32 = 0;
        let inv_sum_score: f32 = 100 as f32 / sum_score;
        tx_idx_0 = 0;
        while tx_idx_0 < allow_count {
            if score_ratio as f64 > 30.0f64 && tx_count >= 2 {
                break;
            }
            if cfg!(debug_assertions) as i32 != 0
                && !check_bit_mask(allow_bitmask, tx_type_allowed[tx_idx_0 as usize])
            {
                crate::platform::ferrisma_assert_fail(
                    b"check_bit_mask(allow_bitmask, tx_type_allowed[tx_idx])\0" as *const u8
                        as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/tx_search.c\0" as *const u8
                        as *const core::ffi::c_char,
                    1664 as u32,
                    (::core::mem::transmute::<[u8; 12], [core::ffi::c_char; 12]>(
                        *b"prune_tx_2D\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            temp_score += scores_2D[tx_idx_0 as usize];
            score_ratio = temp_score * inv_sum_score;
            tx_count += 1;
            tx_idx_0 += 1;
        }
        while tx_idx_0 < allow_count {
            unset_bit_mask(&raw mut allow_bitmask, tx_type_allowed[tx_idx_0 as usize]);
            tx_idx_0 += 1;
        }
    }
    memcpy(
        txk_map as *mut core::ffi::c_void,
        tx_type_allowed.as_mut_ptr() as *const core::ffi::c_void,
        ::core::mem::size_of::<[i32; 16]>() as usize,
    );
    *allowed_tx_mask = allow_bitmask;
}
#[cfg(target_arch = "x86_64")]
unsafe extern "C-unwind" fn prune_tx_2D(
    x: *mut MACROBLOCK,
    bsize: BLOCK_SIZE,
    tx_size: TX_SIZE,
    blk_row: i32,
    blk_col: i32,
    tx_set_type: TxSetType,
    prune_2d_txfm_mode: TX_TYPE_PRUNE_MODE,
    txk_map: *mut i32,
    allowed_tx_mask: *mut u16,
) {
    static tx_type_table_2D: [i32; 16] = [
        DCT_DCT as i32,
        DCT_ADST as i32,
        DCT_FLIPADST as i32,
        V_DCT as i32,
        ADST_DCT as i32,
        ADST_ADST as i32,
        ADST_FLIPADST as i32,
        V_ADST as i32,
        FLIPADST_DCT as i32,
        FLIPADST_ADST as i32,
        FLIPADST_FLIPADST as i32,
        V_FLIPADST as i32,
        H_DCT as i32,
        H_ADST as i32,
        H_FLIPADST as i32,
        IDTX as i32,
    ];
    if tx_set_type as i32 != EXT_TX_SET_ALL16 as i32
        && tx_set_type as i32 != EXT_TX_SET_DTT9_IDTX_1DDCT as i32
    {
        return;
    }
    let nn_config_hor: *const NN_CONFIG = av1_tx_type_nnconfig_map_hor[tx_size as usize];
    let nn_config_ver: *const NN_CONFIG = av1_tx_type_nnconfig_map_ver[tx_size as usize];
    if nn_config_hor.is_null() || nn_config_ver.is_null() {
        return;
    }
    let mut hfeatures: [f32; 16] = [0.; 16];
    let mut vfeatures: [f32; 16] = [0.; 16];
    let mut hscores: [f32; 4] = [0.; 4];
    let mut vscores: [f32; 4] = [0.; 4];
    let mut scores_2D_raw: [f32; 16] = [0.; 16];
    let bw: i32 = tx_size_wide[tx_size as usize];
    let bh: i32 = tx_size_high[tx_size as usize];
    let hfeatures_num: i32 = if bw <= 8 { bw } else { bw / 2 };
    let vfeatures_num: i32 = if bh <= 8 { bh } else { bh / 2 };
    if cfg!(debug_assertions) as i32 != 0 && !(hfeatures_num <= 16) {
        crate::platform::ferrisma_assert_fail(
            b"hfeatures_num <= 16\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/tx_search.c\0" as *const u8 as *const core::ffi::c_char,
            1556 as u32,
            (::core::mem::transmute::<[u8; 12], [core::ffi::c_char; 12]>(*b"prune_tx_2D\0"))
                .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(vfeatures_num <= 16) {
        crate::platform::ferrisma_assert_fail(
            b"vfeatures_num <= 16\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/tx_search.c\0" as *const u8 as *const core::ffi::c_char,
            1557 as u32,
            (::core::mem::transmute::<[u8; 12], [core::ffi::c_char; 12]>(*b"prune_tx_2D\0"))
                .as_ptr(),
        );
    } else {
    };
    let p: *const macroblock_plane =
        &raw mut *((*x).plane).as_mut_ptr().offset(0) as *mut macroblock_plane;
    let diff_stride: i32 = block_size_wide[bsize as usize] as i32;
    let diff: *const i16 = ((*p).src_diff)
        .offset((4 * blk_row * diff_stride) as isize)
        .offset((4 * blk_col) as isize);
    get_energy_distribution_finer(
        diff,
        diff_stride,
        bw,
        bh,
        hfeatures.as_mut_ptr(),
        vfeatures.as_mut_ptr(),
    );
    av1_get_horver_correlation_full.expect("non-null function pointer")(
        diff,
        diff_stride,
        bw,
        bh,
        &raw mut *hfeatures.as_mut_ptr().offset((hfeatures_num - 1) as isize),
        &raw mut *vfeatures.as_mut_ptr().offset((vfeatures_num - 1) as isize),
    );
    av1_nn_predict.expect("non-null function pointer")(
        hfeatures.as_mut_ptr(),
        nn_config_hor,
        1,
        hscores.as_mut_ptr(),
    );
    av1_nn_predict.expect("non-null function pointer")(
        vfeatures.as_mut_ptr(),
        nn_config_ver,
        1,
        vscores.as_mut_ptr(),
    );
    let mut i: i32 = 0;
    while i < 4 {
        let cur_scores_2D: *mut f32 = scores_2D_raw.as_mut_ptr().offset((i * 4) as isize);
        *cur_scores_2D.offset(0) = vscores[i as usize] * hscores[0];
        *cur_scores_2D.offset(1) = vscores[i as usize] * hscores[1];
        *cur_scores_2D.offset(2) = vscores[i as usize] * hscores[2];
        *cur_scores_2D.offset(3) = vscores[i as usize] * hscores[3];
        i += 1;
    }
    if cfg!(debug_assertions) as i32 != 0 && !(TX_TYPES as i32 == 16) {
        crate::platform::ferrisma_assert_fail(
            b"TX_TYPES == 16\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/tx_search.c\0" as *const u8 as *const core::ffi::c_char,
            1585 as u32,
            (::core::mem::transmute::<[u8; 12], [core::ffi::c_char; 12]>(*b"prune_tx_2D\0"))
                .as_ptr(),
        );
    } else {
    };
    av1_nn_fast_softmax_16.expect("non-null function pointer")(
        scores_2D_raw.as_mut_ptr(),
        scores_2D_raw.as_mut_ptr(),
    );
    let score_thresh: f32 =
        get_adaptive_thresholds(tx_size, tx_set_type, prune_2d_txfm_mode) as f32;
    let mut max_score_i: i32 = 0;
    let mut max_score: f32 = 0.0f32;
    let mut allow_bitmask: u16 = 0 as u16;
    let mut sum_score: f32 = 0.0f32;
    let mut allow_count: i32 = 0;
    let mut tx_type_allowed: [i32; 16] = [
        TX_TYPE_INVALID as i32,
        TX_TYPE_INVALID as i32,
        TX_TYPE_INVALID as i32,
        TX_TYPE_INVALID as i32,
        TX_TYPE_INVALID as i32,
        TX_TYPE_INVALID as i32,
        TX_TYPE_INVALID as i32,
        TX_TYPE_INVALID as i32,
        TX_TYPE_INVALID as i32,
        TX_TYPE_INVALID as i32,
        TX_TYPE_INVALID as i32,
        TX_TYPE_INVALID as i32,
        TX_TYPE_INVALID as i32,
        TX_TYPE_INVALID as i32,
        TX_TYPE_INVALID as i32,
        TX_TYPE_INVALID as i32,
    ];
    let mut scores_2D: [f32; 16] = [
        -1 as f32, -1 as f32, -1 as f32, -1 as f32, -1 as f32, -1 as f32, -1 as f32, -1 as f32,
        -1 as f32, -1 as f32, -1 as f32, -1 as f32, -1 as f32, -1 as f32, -1 as f32, -1 as f32,
    ];
    let mut tx_idx: i32 = 0;
    while tx_idx < TX_TYPES as i32 {
        let allow_tx_type: i32 =
            check_bit_mask(*allowed_tx_mask, tx_type_table_2D[tx_idx as usize]) as i32;
        if !(allow_tx_type == 0) {
            if scores_2D_raw[tx_idx as usize] > max_score {
                max_score = scores_2D_raw[tx_idx as usize];
                max_score_i = tx_idx;
            }
            if scores_2D_raw[tx_idx as usize] >= score_thresh {
                set_bit_mask(&raw mut allow_bitmask, tx_type_table_2D[tx_idx as usize]);
                sum_score += scores_2D_raw[tx_idx as usize];
                scores_2D[allow_count as usize] = scores_2D_raw[tx_idx as usize];
                tx_type_allowed[allow_count as usize] = tx_type_table_2D[tx_idx as usize];
                allow_count += 1;
            }
        }
        tx_idx += 1;
    }
    if !check_bit_mask(allow_bitmask, tx_type_table_2D[max_score_i as usize]) {
        set_bit_mask(
            &raw mut allow_bitmask,
            tx_type_table_2D[max_score_i as usize],
        );
        memcpy(
            txk_map as *mut core::ffi::c_void,
            core::ptr::addr_of!(tx_type_table_2D).cast::<i32>() as *const core::ffi::c_void,
            ::core::mem::size_of::<[i32; 16]>() as usize,
        );
        *allowed_tx_mask = allow_bitmask;
        return;
    }
    if allow_count <= 8 {
        av1_sort_fi32_8(
            scores_2D.as_mut_ptr(),
            tx_type_allowed.as_mut_ptr() as *mut i32,
        );
    } else {
        av1_sort_fi32_16(
            scores_2D.as_mut_ptr(),
            tx_type_allowed.as_mut_ptr() as *mut i32,
        );
    }
    if prune_2d_txfm_mode as i32 >= TX_TYPE_PRUNE_4 as i32 {
        let mut temp_score: f32 = 0.0f32;
        let mut score_ratio: f32 = 0.0f32;
        let mut tx_idx_0: i32 = 0;
        let mut tx_count: i32 = 0;
        let inv_sum_score: f32 = 100 as f32 / sum_score;
        tx_idx_0 = 0;
        while tx_idx_0 < allow_count {
            if score_ratio as f64 > 30.0f64 && tx_count >= 2 {
                break;
            }
            if cfg!(debug_assertions) as i32 != 0
                && !check_bit_mask(allow_bitmask, tx_type_allowed[tx_idx_0 as usize])
            {
                crate::platform::ferrisma_assert_fail(
                    b"check_bit_mask(allow_bitmask, tx_type_allowed[tx_idx])\0" as *const u8
                        as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/tx_search.c\0" as *const u8
                        as *const core::ffi::c_char,
                    1664 as u32,
                    (::core::mem::transmute::<[u8; 12], [core::ffi::c_char; 12]>(
                        *b"prune_tx_2D\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            temp_score += scores_2D[tx_idx_0 as usize];
            score_ratio = temp_score * inv_sum_score;
            tx_count += 1;
            tx_idx_0 += 1;
        }
        while tx_idx_0 < allow_count {
            unset_bit_mask(&raw mut allow_bitmask, tx_type_allowed[tx_idx_0 as usize]);
            tx_idx_0 += 1;
        }
    }
    memcpy(
        txk_map as *mut core::ffi::c_void,
        tx_type_allowed.as_mut_ptr() as *const core::ffi::c_void,
        ::core::mem::size_of::<[i32; 16]>() as usize,
    );
    *allowed_tx_mask = allow_bitmask;
}
unsafe extern "C-unwind" fn get_dev(mean: f32, x2_sum: f64, num: i32) -> f32 {
    let e_x2: f32 = (x2_sum / num as f64) as f32;
    let diff: f32 = e_x2 - mean * mean;
    let dev: f32 = if diff > 0 as f32 {
        sqrtf(diff) as f32
    } else {
        0 as f32
    };
    return dev;
}
#[inline]
unsafe extern "C-unwind" fn get_mean_dev_features(
    data: *const i16,
    stride: i32,
    bw: i32,
    bh: i32,
    features: *mut f32,
) -> i32 {
    let data_ptr: *const i16 = &*data.offset(0) as *const i16;
    let subh: i32 = if bh >= bw { bh >> 1 } else { bh };
    let subw: i32 = if bw >= bh { bw >> 1 } else { bw };
    let num: i32 = bw * bh;
    let sub_num: i32 = subw * subh;
    let mut feature_idx: i32 = 2;
    let mut total_x_sum: i32 = 0;
    let mut total_x2_sum: i64 = 0 as i64;
    let mut num_sub_blks: i32 = 0;
    let mut mean2_sum: f64 = 0.0f64;
    let mut dev_sum: f32 = 0.0f32;
    let mut row: i32 = 0;
    while row < bh {
        let mut col: i32 = 0;
        while col < bw {
            let mut x_sum: i32 = 0;
            let mut x2_sum: i64 = 0;
            aom_get_blk_sse_sum.expect("non-null function pointer")(
                data_ptr
                    .offset((row * stride) as isize)
                    .offset(col as isize),
                stride,
                subw,
                subh,
                &raw mut x_sum,
                &raw mut x2_sum,
            );
            total_x_sum += x_sum;
            total_x2_sum += x2_sum;
            let mean: f32 = x_sum as f32 / sub_num as f32;
            let dev: f32 = get_dev(mean, x2_sum as f64, sub_num) as f32;
            let fresh2 = feature_idx;
            feature_idx = feature_idx + 1;
            *features.offset(fresh2 as isize) = mean;
            let fresh3 = feature_idx;
            feature_idx = feature_idx + 1;
            *features.offset(fresh3 as isize) = dev;
            mean2_sum += (mean * mean) as f64;
            dev_sum += dev;
            num_sub_blks += 1;
            col += subw;
        }
        row += subh;
    }
    let lvl0_mean: f32 = total_x_sum as f32 / num as f32;
    *features.offset(0) = lvl0_mean;
    *features.offset(1) = get_dev(lvl0_mean, total_x2_sum as f64, num);
    let fresh4 = feature_idx;
    feature_idx = feature_idx + 1;
    *features.offset(fresh4 as isize) = get_dev(lvl0_mean, mean2_sum, num_sub_blks);
    let fresh5 = feature_idx;
    feature_idx = feature_idx + 1;
    *features.offset(fresh5 as isize) = dev_sum / num_sub_blks as f32;
    return feature_idx;
}
unsafe extern "C-unwind" fn ml_predict_tx_split(
    x: *mut MACROBLOCK,
    bsize: BLOCK_SIZE,
    blk_row: i32,
    blk_col: i32,
    tx_size: TX_SIZE,
) -> i32 {
    let nn_config: *const NN_CONFIG = av1_tx_split_nnconfig_map[tx_size as usize];
    if nn_config.is_null() {
        return -1;
    }
    let diff_stride: i32 = block_size_wide[bsize as usize] as i32;
    let diff: *const i16 = ((*x).plane[0].src_diff)
        .offset((4 * blk_row * diff_stride) as isize)
        .offset((4 * blk_col) as isize);
    let bw: i32 = tx_size_wide[tx_size as usize];
    let bh: i32 = tx_size_high[tx_size as usize];
    let mut features: [f32; 64] = [
        0.0f32, 0., 0., 0., 0., 0., 0., 0., 0., 0., 0., 0., 0., 0., 0., 0., 0., 0., 0., 0., 0., 0.,
        0., 0., 0., 0., 0., 0., 0., 0., 0., 0., 0., 0., 0., 0., 0., 0., 0., 0., 0., 0., 0., 0., 0.,
        0., 0., 0., 0., 0., 0., 0., 0., 0., 0., 0., 0., 0., 0., 0., 0., 0., 0., 0.,
    ];
    get_mean_dev_features(diff, diff_stride, bw, bh, features.as_mut_ptr());
    let mut score: f32 = 0.0f32;
    av1_nn_predict.expect("non-null function pointer")(
        features.as_mut_ptr(),
        nn_config,
        1,
        &raw mut score,
    );
    let int_score: i32 = (score * 10000 as f32) as i32;
    return clamp(int_score, -80000, 80000);
}
#[inline]
unsafe extern "C-unwind" fn get_tx_mask(
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    plane: i32,
    block: i32,
    blk_row: i32,
    blk_col: i32,
    plane_bsize: BLOCK_SIZE,
    tx_size: TX_SIZE,
    txb_ctx: *const TXB_CTX,
    ftxs_mode: FAST_TX_SEARCH_MODE,
    ref_best_rd: i64,
    allowed_txk_types: *mut TX_TYPE,
    txk_map: *mut i32,
) -> u16 {
    let cm: *const AV1_COMMON = &(*cpi).common;
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let mbmi: *mut MB_MODE_INFO = *((*xd).mi).offset(0);
    let txfm_params: *const TxfmSearchParams = &raw mut (*x).txfm_search_params;
    let is_inter: i32 = is_inter_block(mbmi) as i32;
    let fast_tx_search: i32 = ftxs_mode as i32 & FTXS_DCT_AND_1D_DCT_ONLY as i32 as i32;
    let mut txk_allowed: TX_TYPE = TX_TYPES as i32 as TX_TYPE;
    let update_type: FRAME_UPDATE_TYPE = get_frame_update_type(
        &raw mut (*(*cpi).ppi).gf_group,
        (*cpi).gf_frame_index as i32,
    ) as FRAME_UPDATE_TYPE;
    let use_actual_frame_probs: i32 = 1;
    let mut tx_type_probs: *const i32 = 0 as *const i32;
    if use_actual_frame_probs != 0 {
        tx_type_probs = ((*(*cpi).ppi).frame_probs.tx_type_probs[update_type as usize]
            [tx_size as usize])
            .as_mut_ptr();
    }
    if is_inter == 0 && (*txfm_params).use_default_intra_tx_type != 0
        || is_inter != 0 && (*txfm_params).default_inter_tx_type_prob_thresh == 0
    {
        txk_allowed = get_default_tx_type(
            0 as PLANE_TYPE,
            xd,
            tx_size,
            (*cpi).use_screen_content_tools,
        );
    } else if is_inter != 0 && (*txfm_params).default_inter_tx_type_prob_thresh != i32::MAX {
        if *tx_type_probs.offset(DCT_DCT as i32 as isize)
            > (*txfm_params).default_inter_tx_type_prob_thresh
        {
            txk_allowed = DCT_DCT as i32 as TX_TYPE;
        } else {
            let mut force_tx_type: i32 = 0;
            let mut max_prob: i32 = 0;
            let tx_type_prob_threshold: i32 =
                (*txfm_params).default_inter_tx_type_prob_thresh + PROB_THRESH_OFFSET_TX_TYPE;
            let mut i: i32 = 1;
            while i < TX_TYPES as i32 {
                if *tx_type_probs.offset(i as isize) > max_prob {
                    max_prob = *tx_type_probs.offset(i as isize);
                    force_tx_type = i;
                }
                i += 1;
            }
            if max_prob > tx_type_prob_threshold {
                txk_allowed = force_tx_type as TX_TYPE;
            } else if (*x).rd_model as i32 == LOW_TXFM_RD as i32 {
                if plane == 0 {
                    txk_allowed = DCT_DCT as i32 as TX_TYPE;
                }
            }
        }
    } else if (*x).rd_model as i32 == LOW_TXFM_RD as i32 {
        if plane == 0 {
            txk_allowed = DCT_DCT as i32 as TX_TYPE;
        }
    }
    let tx_set_type: TxSetType =
        av1_get_ext_tx_set_type(tx_size, is_inter, (*cm).features.reduced_tx_set_used as i32)
            as TxSetType;
    let mut uv_tx_type: TX_TYPE = DCT_DCT as i32 as TX_TYPE;
    if plane != 0 {
        txk_allowed = av1_get_tx_type(
            xd,
            get_plane_type(plane),
            blk_row,
            blk_col,
            tx_size,
            (*cm).features.reduced_tx_set_used as i32,
        );
        uv_tx_type = txk_allowed;
    }
    let intra_dir: PREDICTION_MODE = (if (*mbmi).filter_intra_mode_info.use_filter_intra as i32 != 0
    {
        fimode_to_intradir[(*mbmi).filter_intra_mode_info.filter_intra_mode as usize] as i32
    } else {
        (*mbmi).mode as i32
    }) as PREDICTION_MODE;
    let mut ext_tx_used_flag: u16 = (if (*cpi).sf.tx_sf.tx_type_search.use_reduced_intra_txset != 0
        && tx_set_type as i32 == EXT_TX_SET_DTT4_IDTX_1DDCT as i32
    {
        av1_reduced_intra_tx_used_flag[intra_dir as usize] as i32
    } else {
        av1_ext_tx_used_flag[tx_set_type as usize] as i32
    }) as u16;
    if (*cpi).sf.tx_sf.tx_type_search.use_reduced_intra_txset == 2 {
        ext_tx_used_flag = (ext_tx_used_flag as i32
            & av1_derived_intra_tx_used_flag[intra_dir as usize] as i32)
            as u16;
    }
    if (*xd).lossless[(*mbmi).segment_id() as usize] != 0
        || txsize_sqr_up_map[tx_size as usize] as i32 > TX_32X32 as i32
        || ext_tx_used_flag as i32 == 0x1
        || is_inter != 0 && (*cpi).oxcf.txfm_cfg.use_inter_dct_only as i32 != 0
        || is_inter == 0 && (*cpi).oxcf.txfm_cfg.use_intra_dct_only as i32 != 0
    {
        txk_allowed = DCT_DCT as i32 as TX_TYPE;
    }
    if (*cpi).oxcf.txfm_cfg.enable_flip_idtx as i32 == 0 {
        ext_tx_used_flag = (ext_tx_used_flag as i32 & DCT_ADST_TX_MASK as i32) as u16;
    }
    let mut allowed_tx_mask: u16 = 0 as u16;
    if (txk_allowed as i32) < TX_TYPES as i32 {
        allowed_tx_mask = (1 << txk_allowed as i32) as u16;
        allowed_tx_mask = (allowed_tx_mask as i32 & ext_tx_used_flag as i32) as u16;
    } else if fast_tx_search != 0 {
        allowed_tx_mask = 0xc01 as u16;
        allowed_tx_mask = (allowed_tx_mask as i32 & ext_tx_used_flag as i32) as u16;
    } else if is_inter == 0 && (*txfm_params).use_derived_intra_tx_type_set != 0 {
        allowed_tx_mask = av1_derived_intra_tx_used_flag[intra_dir as usize];
        allowed_tx_mask = (allowed_tx_mask as i32 & ext_tx_used_flag as i32) as u16;
    } else {
        if cfg!(debug_assertions) as i32 != 0 && !(plane == 0) {
            crate::platform::ferrisma_assert_fail(
                b"plane == 0\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/tx_search.c\0" as *const u8 as *const core::ffi::c_char,
                1866 as u32,
                (::core::mem::transmute::<[u8; 12], [core::ffi::c_char; 12]>(*b"get_tx_mask\0"))
                    .as_ptr(),
            );
        } else {
        };
        allowed_tx_mask = ext_tx_used_flag;
        let mut num_allowed: i32 = 0;
        let mut i_0: i32 = 0;
        if (*cpi).sf.tx_sf.tx_type_search.prune_tx_type_using_stats != 0 {
            static thresh_arr: [[i32; 7]; 2] =
                [[10, 15, 15, 10, 15, 15, 15], [10, 17, 17, 10, 17, 17, 17]];
            let thresh: i32 = thresh_arr
                [((*cpi).sf.tx_sf.tx_type_search.prune_tx_type_using_stats - 1) as usize]
                [update_type as usize];
            let mut prune: u16 = 0 as u16;
            let mut max_prob_0: i32 = -1;
            let mut max_idx: i32 = 0;
            i_0 = 0;
            while i_0 < TX_TYPES as i32 {
                if *tx_type_probs.offset(i_0 as isize) > max_prob_0
                    && allowed_tx_mask as i32 & 1 << i_0 != 0
                {
                    max_prob_0 = *tx_type_probs.offset(i_0 as isize);
                    max_idx = i_0;
                }
                if *tx_type_probs.offset(i_0 as isize) < thresh {
                    prune = (prune as i32 | 1 << i_0) as u16;
                }
                i_0 += 1;
            }
            if prune as i32 >> max_idx & 0x1 != 0 {
                prune = (prune as i32 & !(1 << max_idx)) as u16;
            }
            allowed_tx_mask = (allowed_tx_mask as i32 & !(prune as i32)) as u16;
        }
        i_0 = 0;
        while i_0 < TX_TYPES as i32 {
            if allowed_tx_mask as i32 & 1 << i_0 != 0 {
                num_allowed += 1;
            }
            i_0 += 1;
        }
        if cfg!(debug_assertions) as i32 != 0 && !(num_allowed > 0) {
            crate::platform::ferrisma_assert_fail(
                b"num_allowed > 0\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/tx_search.c\0" as *const u8 as *const core::ffi::c_char,
                1893 as u32,
                (::core::mem::transmute::<[u8; 12], [core::ffi::c_char; 12]>(*b"get_tx_mask\0"))
                    .as_ptr(),
            );
        } else {
        };
        if num_allowed > 2 && (*cpi).sf.tx_sf.tx_type_search.prune_tx_type_est_rd != 0 {
            let pf: i32 = prune_factors[(*txfm_params).prune_2d_txfm_mode as usize];
            let mf: i32 = mul_factors[(*txfm_params).prune_2d_txfm_mode as usize];
            if num_allowed <= 7 {
                let prune_0: u16 = prune_txk_type(
                    cpi,
                    x,
                    plane,
                    block,
                    tx_size,
                    blk_row,
                    blk_col,
                    plane_bsize,
                    txk_map,
                    allowed_tx_mask,
                    pf,
                    txb_ctx,
                    (*cm).features.reduced_tx_set_used as i32,
                ) as u16;
                allowed_tx_mask = (allowed_tx_mask as i32 & !(prune_0 as i32)) as u16;
            } else {
                let num_sel: i32 = (num_allowed * mf + 50) / 100;
                let prune_1: u16 = prune_txk_type_separ(
                    cpi,
                    x,
                    plane,
                    block,
                    tx_size,
                    blk_row,
                    blk_col,
                    plane_bsize,
                    txk_map,
                    allowed_tx_mask as i16,
                    pf,
                    txb_ctx,
                    (*cm).features.reduced_tx_set_used as i32,
                    ref_best_rd,
                    num_sel,
                ) as u16;
                allowed_tx_mask = (allowed_tx_mask as i32 & !(prune_1 as i32)) as u16;
            }
        } else {
            if cfg!(debug_assertions) as i32 != 0 && !(num_allowed > 0) {
                crate::platform::ferrisma_assert_fail(
                    b"num_allowed > 0\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/tx_search.c\0" as *const u8
                        as *const core::ffi::c_char,
                    1914 as u32,
                    (::core::mem::transmute::<[u8; 12], [core::ffi::c_char; 12]>(
                        *b"get_tx_mask\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            let allowed_tx_count: i32 =
                if (*txfm_params).prune_2d_txfm_mode >= TX_TYPE_PRUNE_4 as i32 {
                    1
                } else {
                    5
                };
            if (*txfm_params).prune_2d_txfm_mode >= TX_TYPE_PRUNE_1 as i32
                && is_inter != 0
                && num_allowed > allowed_tx_count
            {
                prune_tx_2D(
                    x,
                    plane_bsize,
                    tx_size,
                    blk_row,
                    blk_col,
                    tx_set_type,
                    (*txfm_params).prune_2d_txfm_mode as TX_TYPE_PRUNE_MODE,
                    txk_map,
                    &raw mut allowed_tx_mask,
                );
            }
        }
    }
    if allowed_tx_mask as i32 == 0 {
        txk_allowed = (if plane != 0 {
            uv_tx_type as i32
        } else {
            DCT_DCT as i32
        }) as TX_TYPE;
        allowed_tx_mask = (1 << txk_allowed as i32) as u16;
    }
    if cfg!(debug_assertions) as i32 != 0
        && !(!((txk_allowed as i32) < TX_TYPES as i32)
            || allowed_tx_mask as i32 == 1 << txk_allowed as i32)
    {
        crate::platform::ferrisma_assert_fail(
            b"IMPLIES(txk_allowed < TX_TYPES, allowed_tx_mask == 1 << txk_allowed)\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/tx_search.c\0" as *const u8 as *const core::ffi::c_char,
            1932 as u32,
            (::core::mem::transmute::<[u8; 12], [core::ffi::c_char; 12]>(*b"get_tx_mask\0"))
                .as_ptr(),
        );
    } else {
    };
    *allowed_txk_types = txk_allowed;
    return allowed_tx_mask;
}
#[inline]
unsafe extern "C-unwind" fn cost_coeffs(
    x: *mut MACROBLOCK,
    plane: i32,
    block: i32,
    tx_size: TX_SIZE,
    tx_type: TX_TYPE,
    txb_ctx: *const TXB_CTX,
    reduced_tx_set_used: i32,
) -> i32 {
    let cost: i32 = av1_cost_coeffs_txb(
        x,
        plane,
        block,
        tx_size,
        tx_type,
        txb_ctx,
        reduced_tx_set_used,
    ) as i32;
    return cost;
}
unsafe extern "C-unwind" fn skip_trellis_opt_based_on_satd(
    x: *mut MACROBLOCK,
    quant_param: *mut QUANT_PARAM,
    plane: i32,
    block: i32,
    tx_size: TX_SIZE,
    quant_b_adapt: i32,
    qstep: i32,
    coeff_opt_satd_threshold: u32,
    skip_trellis: i32,
    dc_only_blk: i32,
) -> i32 {
    if skip_trellis != 0 || coeff_opt_satd_threshold == u32::MAX {
        return skip_trellis;
    }
    let p: *const macroblock_plane =
        &raw mut *((*x).plane).as_mut_ptr().offset(plane as isize) as *mut macroblock_plane;
    let block_offset: i32 = block << 4;
    let coeff_ptr: *mut tran_low_t = ((*p).coeff).offset(block_offset as isize);
    let n_coeffs: i32 = av1_get_max_eob(tx_size) as i32;
    let shift: i32 = MAX_TX_SCALE - av1_get_tx_scale(tx_size) as i32;
    let mut satd: i32 = if dc_only_blk != 0 {
        abs(*coeff_ptr.offset(0))
    } else {
        aom_satd_c(coeff_ptr, n_coeffs)
    };
    satd = if shift < 0 {
        satd << -shift
    } else {
        satd >> shift
    };
    satd >>= (*x).e_mbd.bd - 8;
    let skip_block_trellis: i32 = (satd as u64
        > (coeff_opt_satd_threshold as u64)
            .wrapping_mul(qstep as u64)
            .wrapping_mul(sqrt_tx_pixels_2d[tx_size as usize] as u64))
        as i32;
    av1_setup_quant(
        tx_size,
        (skip_block_trellis == 0) as i32,
        if skip_block_trellis != 0 {
            if USE_B_QUANT_NO_TRELLIS != 0 {
                AV1_XFORM_QUANT_B as i32
            } else {
                AV1_XFORM_QUANT_FP as i32
            }
        } else {
            AV1_XFORM_QUANT_FP as i32
        },
        quant_b_adapt,
        quant_param,
    );
    return skip_block_trellis;
}
#[inline]
unsafe extern "C-unwind" fn predict_dc_only_block(
    x: *mut MACROBLOCK,
    plane: i32,
    plane_bsize: BLOCK_SIZE,
    tx_size: TX_SIZE,
    block: i32,
    blk_row: i32,
    blk_col: i32,
    best_rd_stats: *mut RD_STATS,
    block_sse: *mut i64,
    block_mse_q8: *mut u32,
    per_px_mean: *mut i64,
    dc_only_blk: *mut i32,
) {
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let mbmi: *mut MB_MODE_INFO = *((*xd).mi).offset(0);
    let dequant_shift: i32 = if is_cur_buf_hbd(xd) != 0 {
        (*xd).bd - 5
    } else {
        3
    };
    let qstep: i32 = *((*x).plane[plane as usize].dequant_QTX).offset(1) as i32 >> dequant_shift;
    let mut block_var: u64 = u64::MAX as u64;
    let dc_qstep: i32 = *((*x).plane[plane as usize].dequant_QTX).offset(0) as i32 >> 3;
    *block_sse = pixel_diff_stats(
        x,
        plane,
        blk_row,
        blk_col,
        plane_bsize,
        txsize_to_bsize[tx_size as usize],
        block_mse_q8,
        per_px_mean,
        &raw mut block_var,
    );
    if cfg!(debug_assertions) as i32 != 0
        && !(*block_mse_q8
            != (2147483647 as u32)
                .wrapping_mul(2 as u32)
                .wrapping_add(1 as u32))
    {
        crate::platform::ferrisma_assert_fail(
            b"(*block_mse_q8) != UINT_MAX\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/tx_search.c\0" as *const u8 as *const core::ffi::c_char,
            2012 as u32,
            (::core::mem::transmute::<[u8; 22], [core::ffi::c_char; 22]>(
                *b"predict_dc_only_block\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let var_threshold: u64 = (1.8f64 * qstep as f64 * qstep as f64) as u64;
    if is_cur_buf_hbd(xd) != 0 {
        block_var =
            block_var.wrapping_add((1 << ((*xd).bd - 8) * 2 >> 1) as u64) >> ((*xd).bd - 8) * 2;
    }
    if block_var >= var_threshold {
        return;
    }
    let predict_dc_level: u32 = (*x).txfm_search_params.predict_dc_level;
    if cfg!(debug_assertions) as i32 != 0 && !(predict_dc_level != 0 as u32) {
        crate::platform::ferrisma_assert_fail(
            b"predict_dc_level != 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/tx_search.c\0" as *const u8 as *const core::ffi::c_char,
            2019 as u32,
            (::core::mem::transmute::<[u8; 22], [core::ffi::c_char; 22]>(
                *b"predict_dc_only_block\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if (llabs(*per_px_mean) * dc_coeff_scale[tx_size as usize] as i64) < (dc_qstep << 12) as i64 {
        (*best_rd_stats).skip_txfm = 1 as u8;
        *((*x).plane[plane as usize].eobs).offset(block as isize) = 0 as u16;
        if is_cur_buf_hbd(xd) != 0 {
            *block_sse = *block_sse + (1 << ((*xd).bd - 8) * 2 >> 1) as i64 >> ((*xd).bd - 8) * 2;
        }
        (*best_rd_stats).dist = *block_sse << 4;
        (*best_rd_stats).sse = (*best_rd_stats).dist;
        let mut ctxa: [ENTROPY_CONTEXT; 32] = [0; 32];
        let mut ctxl: [ENTROPY_CONTEXT; 32] = [0; 32];
        av1_get_entropy_contexts(
            plane_bsize,
            &raw mut *((*xd).plane).as_mut_ptr().offset(plane as isize),
            ctxa.as_mut_ptr(),
            ctxl.as_mut_ptr(),
        );
        let ta: *mut ENTROPY_CONTEXT = ctxa.as_mut_ptr();
        let tl: *mut ENTROPY_CONTEXT = ctxl.as_mut_ptr();
        let txs_ctx: TX_SIZE = get_txsize_entropy_ctx(tx_size) as TX_SIZE;
        let mut txb_ctx_tmp: TXB_CTX = txb_ctx {
            txb_skip_ctx: 0,
            dc_sign_ctx: 0,
        };
        let plane_type: PLANE_TYPE = get_plane_type(plane) as PLANE_TYPE;
        get_txb_ctx(plane_bsize, tx_size, plane, ta, tl, &raw mut txb_ctx_tmp);
        let zero_blk_rate: i32 = (*x).coeff_costs.coeff_costs[txs_ctx as usize]
            [plane_type as usize]
            .txb_skip_cost[txb_ctx_tmp.txb_skip_ctx as usize][1];
        (*best_rd_stats).rate = zero_blk_rate;
        (*best_rd_stats).rdcost =
            ((*best_rd_stats).rate as i64 * (*x).rdmult as i64 + (1 << 9 >> 1) as i64 >> 9)
                + (*best_rd_stats).sse * (1 << RDDIV_BITS) as i64;
        *((*x).plane[plane as usize].txb_entropy_ctx).offset(block as isize) = 0 as u8;
    } else if predict_dc_level > 1 as u32 {
        if plane == 0 || plane > 0 && is_inter_block(mbmi) != 0 {
            *dc_only_blk = 1;
        }
    }
}
unsafe extern "C-unwind" fn search_tx_type(
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    plane: i32,
    block: i32,
    blk_row: i32,
    blk_col: i32,
    plane_bsize: BLOCK_SIZE,
    tx_size: TX_SIZE,
    txb_ctx: *const TXB_CTX,
    ftxs_mode: FAST_TX_SEARCH_MODE,
    ref_best_rd: i64,
    best_rd_stats: *mut RD_STATS,
) {
    let cm: *const AV1_COMMON = &(*cpi).common;
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let mbmi: *mut MB_MODE_INFO = *((*xd).mi).offset(0);
    let txfm_params: *const TxfmSearchParams = &raw mut (*x).txfm_search_params;
    let mut best_rd: i64 = i64::MAX as i64;
    let mut best_eob: u16 = 0 as u16;
    let mut best_tx_type: TX_TYPE = DCT_DCT as i32 as TX_TYPE;
    let mut rate_cost: i32 = 0;
    let p: *mut macroblock_plane =
        &raw mut *((*x).plane).as_mut_ptr().offset(plane as isize) as *mut macroblock_plane;
    let orig_dqcoeff: *mut tran_low_t = (*p).dqcoeff;
    let mut best_dqcoeff: *mut tran_low_t = (*x).dqcoeff_buf;
    let tx_type_map_idx: i32 = if plane != 0 {
        0
    } else {
        blk_row * (*xd).tx_type_map_stride + blk_col
    };
    av1_invalid_rd_stats(best_rd_stats);
    let mut skip_trellis: i32 = (is_trellis_used(
        (*cpi).optimize_seg_arr[(**((*xd).mi).offset(0)).segment_id() as usize],
        DRY_RUN_NORMAL as i32 as RUN_TYPE,
    ) == 0) as i32;
    let mut best_txb_ctx: u8 = 0 as u8;
    let mut txk_allowed: TX_TYPE = TX_TYPES as i32 as TX_TYPE;
    let mut txk_map: [i32; 16] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15];
    let dequant_shift: i32 = if is_cur_buf_hbd(xd) != 0 {
        (*xd).bd - 5
    } else {
        3
    };
    let qstep: i32 = *((*x).plane[plane as usize].dequant_QTX).offset(1) as i32 >> dequant_shift;
    let txw: u8 = tx_size_wide[tx_size as usize] as u8;
    let txh: u8 = tx_size_high[tx_size as usize] as u8;
    let mut block_sse: i64 = 0;
    let mut block_mse_q8: u32 = 0;
    let mut dc_only_blk: i32 = 0;
    let predict_dc_block: bool =
        (*txfm_params).predict_dc_level >= 1 as u32 && txw as i32 != 64 && txh as i32 != 64;
    let mut per_px_mean: i64 = i64::MAX as i64;
    let mut is_border_block: i32 = 0;
    if (*cpi).do_border_pad {
        is_border_block = get_visible_dimensions(
            x,
            plane,
            plane_bsize,
            blk_col,
            blk_row,
            txw as i32,
            txh as i32,
            1 != 0,
            0 as *mut i32,
            0 as *mut i32,
        );
        if is_border_block != 0 {
            av1_subtract_txb(
                x,
                plane,
                plane_bsize,
                blk_col,
                blk_row,
                tx_size,
                best_tx_type,
                (*cpi).do_border_pad,
            );
        }
    }
    if predict_dc_block {
        predict_dc_only_block(
            x,
            plane,
            plane_bsize,
            tx_size,
            block,
            blk_row,
            blk_col,
            best_rd_stats,
            &raw mut block_sse,
            &raw mut block_mse_q8,
            &raw mut per_px_mean,
            &raw mut dc_only_blk,
        );
        if (*best_rd_stats).skip_txfm as i32 == 1 {
            let tx_type: TX_TYPE = DCT_DCT as i32 as TX_TYPE;
            if plane == 0 {
                *((*xd).tx_type_map).offset(tx_type_map_idx as isize) = tx_type as u8;
            }
            return;
        }
    } else {
        block_sse = av1_pixel_diff_dist(
            x,
            plane,
            blk_row,
            blk_col,
            plane_bsize,
            txsize_to_bsize[tx_size as usize],
            &raw mut block_mse_q8,
        );
        if cfg!(debug_assertions) as i32 != 0
            && !(block_mse_q8
                != (2147483647 as u32)
                    .wrapping_mul(2 as u32)
                    .wrapping_add(1 as u32))
        {
            crate::platform::ferrisma_assert_fail(
                b"block_mse_q8 != UINT_MAX\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/tx_search.c\0" as *const u8 as *const core::ffi::c_char,
                2128 as u32,
                (::core::mem::transmute::<[u8; 15], [core::ffi::c_char; 15]>(*b"search_tx_type\0"))
                    .as_ptr(),
            );
        } else {
        };
    }
    let mut tx_mask: u16 = 0;
    if dc_only_blk != 0 || (*cpi).sf.rt_sf.dct_only_palette_nonrd == 1 {
        tx_mask = (1 << DCT_DCT as i32) as u16;
    } else {
        tx_mask = get_tx_mask(
            cpi,
            x,
            plane,
            block,
            blk_row,
            blk_col,
            plane_bsize,
            tx_size,
            txb_ctx,
            ftxs_mode,
            ref_best_rd,
            &raw mut txk_allowed,
            txk_map.as_mut_ptr(),
        );
    }
    let allowed_tx_mask: u16 = tx_mask;
    if is_cur_buf_hbd(xd) != 0 {
        block_sse = block_sse + (1 << ((*xd).bd - 8) * 2 >> 1) as i64 >> ((*xd).bd - 8) * 2;
        block_mse_q8 =
            block_mse_q8.wrapping_add((1 << ((*xd).bd - 8) * 2 >> 1) as u32) >> ((*xd).bd - 8) * 2;
    }
    block_sse *= 16 as i64;
    let perform_block_coeff_opt: i32 = (block_mse_q8 as u64
        <= ((*txfm_params).coeff_opt_thresholds[0] as u64)
            .wrapping_mul(qstep as u64)
            .wrapping_mul(qstep as u64)) as i32;
    skip_trellis |= (perform_block_coeff_opt == 0) as i32;
    let mut use_transform_domain_distortion: i32 = ((*txfm_params).use_transform_domain_distortion
        > 0 as u32
        && block_mse_q8 >= (*txfm_params).tx_domain_dist_threshold
        && txsize_sqr_up_map[tx_size as usize] as i32 != TX_64X64 as i32
        && dc_only_blk == 0) as i32;
    let mut calc_pixel_domain_distortion_final: i32 =
        ((*txfm_params).use_transform_domain_distortion == 1 as u32
            && use_transform_domain_distortion != 0
            && (*x).rd_model as i32 != LOW_TXFM_RD as i32) as i32;
    if calc_pixel_domain_distortion_final != 0
        && ((txk_allowed as i32) < TX_TYPES as i32 || allowed_tx_mask as i32 == 0x1)
    {
        use_transform_domain_distortion = 0;
        calc_pixel_domain_distortion_final = use_transform_domain_distortion;
    }
    let eobs_ptr: *const u16 = (*x).plane[plane as usize].eobs;
    let mut txfm_param: TxfmParam = txfm_param {
        tx_type: 0,
        tx_size: 0,
        lossless: 0,
        bd: 0,
        is_hbd: 0,
        tx_set_type: 0,
        eob: 0,
    };
    let mut quant_param: QUANT_PARAM = QUANT_PARAM {
        log_scale: 0,
        tx_size: 0,
        qmatrix: 0 as *const qm_val_t,
        iqmatrix: 0 as *const qm_val_t,
        use_quant_b_adapt: 0,
        use_optimize_b: 0,
        xform_quant_idx: 0,
    };
    let mut skip_trellis_based_on_satd: [i32; 16] = [0; 16];
    av1_setup_xform(
        cm,
        x,
        tx_size,
        DCT_DCT as i32 as TX_TYPE,
        &raw mut txfm_param,
    );
    av1_setup_quant(
        tx_size,
        (skip_trellis == 0) as i32,
        if skip_trellis != 0 {
            if USE_B_QUANT_NO_TRELLIS != 0 {
                AV1_XFORM_QUANT_B as i32
            } else {
                AV1_XFORM_QUANT_FP as i32
            }
        } else {
            AV1_XFORM_QUANT_FP as i32
        },
        (*cpi).oxcf.q_cfg.quant_b_adapt,
        &raw mut quant_param,
    );
    let mut idx: i32 = 0;
    while idx < TX_TYPES as i32 {
        let tx_type_0: TX_TYPE = txk_map[idx as usize] as TX_TYPE;
        if !(tx_type_0 as i32 == TX_TYPE_INVALID as i32
            || !check_bit_mask(allowed_tx_mask, tx_type_0 as i32))
        {
            txfm_param.tx_type = tx_type_0;
            if av1_use_qmatrix(&(*cm).quant_params, xd, (*mbmi).segment_id() as i32) {
                av1_setup_qmatrix(
                    &(*cm).quant_params,
                    xd,
                    plane,
                    tx_size,
                    tx_type_0,
                    &raw mut quant_param,
                );
            }
            if plane == 0 {
                *((*xd).tx_type_map).offset(tx_type_map_idx as isize) = tx_type_0 as u8;
            }
            let mut this_rd_stats: RD_STATS = RD_STATS {
                rate: 0,
                zero_rate: 0,
                dist: 0,
                rdcost: 0,
                sse: 0,
                skip_txfm: 0,
            };
            av1_invalid_rd_stats(&raw mut this_rd_stats);
            if is_border_block != 0 {
                av1_subtract_txb(
                    x,
                    plane,
                    plane_bsize,
                    blk_col,
                    blk_row,
                    tx_size,
                    tx_type_0,
                    (*cpi).do_border_pad,
                );
            }
            if dc_only_blk == 0 {
                av1_xform(
                    x,
                    plane,
                    block,
                    blk_row,
                    blk_col,
                    plane_bsize,
                    &raw mut txfm_param,
                );
            } else {
                av1_xform_dc_only(x, plane, block, &raw mut txfm_param, per_px_mean);
            }
            skip_trellis_based_on_satd[tx_type_0 as usize] = skip_trellis_opt_based_on_satd(
                x,
                &raw mut quant_param,
                plane,
                block,
                tx_size,
                (*cpi).oxcf.q_cfg.quant_b_adapt,
                qstep,
                (*txfm_params).coeff_opt_thresholds[1],
                skip_trellis,
                dc_only_blk,
            );
            av1_quant(x, plane, block, &raw mut txfm_param, &raw mut quant_param);
            if quant_param.use_optimize_b != 0 {
                av1_optimize_b(
                    cpi as *const AV1_COMP,
                    x,
                    plane,
                    block,
                    tx_size,
                    tx_type_0,
                    txb_ctx,
                    &raw mut rate_cost,
                );
            } else {
                rate_cost = cost_coeffs(
                    x,
                    plane,
                    block,
                    tx_size,
                    tx_type_0,
                    txb_ctx,
                    (*cm).features.reduced_tx_set_used as i32,
                );
            }
            if !((rate_cost as i64 * (*x).rdmult as i64 + (1 << 9 >> 1) as i64 >> 9)
                + (0 * (1 << RDDIV_BITS)) as i64
                > best_rd)
            {
                if *eobs_ptr.offset(block as isize) as i32 == 0 {
                    this_rd_stats.sse = block_sse;
                    this_rd_stats.dist = this_rd_stats.sse;
                } else if dc_only_blk != 0 {
                    this_rd_stats.sse = block_sse;
                    this_rd_stats.dist = dist_block_px_domain(
                        cpi,
                        x,
                        plane,
                        plane_bsize,
                        block,
                        blk_row,
                        blk_col,
                        tx_size,
                    );
                } else if use_transform_domain_distortion != 0 {
                    let scan_order: *const SCAN_ORDER =
                        get_scan(txfm_param.tx_size, txfm_param.tx_type) as *const SCAN_ORDER;
                    dist_block_tx_domain(
                        x,
                        plane,
                        block,
                        tx_size,
                        quant_param.qmatrix,
                        (*scan_order).scan,
                        &raw mut this_rd_stats.dist,
                        &raw mut this_rd_stats.sse,
                    );
                } else {
                    let mut sse_diff: i64 = i64::MAX as i64;
                    let high_energy_thresh: i64 =
                        128 as i64 * 128 as i64 * tx_size_2d[tx_size as usize] as i64;
                    let is_high_energy: i32 = (block_sse >= high_energy_thresh) as i32;
                    if tx_size as i32 == TX_64X64 as i32 || is_high_energy != 0 {
                        let scan_order_0: *const SCAN_ORDER =
                            get_scan(txfm_param.tx_size, txfm_param.tx_type) as *const SCAN_ORDER;
                        dist_block_tx_domain(
                            x,
                            plane,
                            block,
                            tx_size,
                            quant_param.qmatrix,
                            (*scan_order_0).scan,
                            &raw mut this_rd_stats.dist,
                            &raw mut this_rd_stats.sse,
                        );
                        sse_diff = block_sse - this_rd_stats.sse;
                    }
                    if tx_size as i32 != TX_64X64 as i32
                        || is_high_energy == 0
                        || (sse_diff * 2 as i64) < this_rd_stats.sse
                    {
                        let tx_domain_dist: i64 = this_rd_stats.dist;
                        this_rd_stats.dist = dist_block_px_domain(
                            cpi,
                            x,
                            plane,
                            plane_bsize,
                            block,
                            blk_row,
                            blk_col,
                            tx_size,
                        );
                        if is_high_energy != 0 && this_rd_stats.dist < tx_domain_dist {
                            this_rd_stats.dist = tx_domain_dist;
                        }
                    } else {
                        if cfg!(debug_assertions) as i32 != 0
                            && !(sse_diff < 9223372036854775807 as i64)
                        {
                            crate::platform::ferrisma_assert_fail(
                                b"sse_diff < INT64_MAX\0" as *const u8 as *const core::ffi::c_char,
                                b"upstream/aom/av1/encoder/tx_search.c\0" as *const u8
                                    as *const core::ffi::c_char,
                                2285 as u32,
                                (::core::mem::transmute::<[u8; 15], [core::ffi::c_char; 15]>(
                                    *b"search_tx_type\0",
                                ))
                                .as_ptr(),
                            );
                        } else {
                        };
                        this_rd_stats.dist += sse_diff;
                    }
                    this_rd_stats.sse = block_sse;
                }
                this_rd_stats.rate = rate_cost;
                let rd: i64 =
                    (this_rd_stats.rate as i64 * (*x).rdmult as i64 + (1 << 9 >> 1) as i64 >> 9)
                        + this_rd_stats.dist * (1 << RDDIV_BITS) as i64;
                if rd < best_rd {
                    best_rd = rd;
                    *best_rd_stats = this_rd_stats;
                    best_tx_type = tx_type_0;
                    best_txb_ctx =
                        *((*x).plane[plane as usize].txb_entropy_ctx).offset(block as isize);
                    best_eob = *((*x).plane[plane as usize].eobs).offset(block as isize);
                    let tmp_dqcoeff: *mut tran_low_t = best_dqcoeff;
                    best_dqcoeff = (*p).dqcoeff;
                    (*p).dqcoeff = tmp_dqcoeff;
                }
                if (*cpi).sf.tx_sf.adaptive_txb_search_level != 0 {
                    if best_rd - (best_rd >> (*cpi).sf.tx_sf.adaptive_txb_search_level)
                        > ref_best_rd
                    {
                        break;
                    }
                }
                if (*cpi).sf.tx_sf.tx_type_search.skip_tx_search != 0 && best_eob == 0 {
                    break;
                }
            }
        }
        idx += 1;
    }
    if cfg!(debug_assertions) as i32 != 0 && !(best_rd != 9223372036854775807 as i64) {
        crate::platform::ferrisma_assert_fail(
            b"best_rd != INT64_MAX\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/tx_search.c\0" as *const u8 as *const core::ffi::c_char,
            2364 as u32,
            (::core::mem::transmute::<[u8; 15], [core::ffi::c_char; 15]>(*b"search_tx_type\0"))
                .as_ptr(),
        );
    } else {
    };
    (*best_rd_stats).skip_txfm = (best_eob as i32 == 0) as i32 as u8;
    if plane == 0 {
        update_txk_array(xd, blk_row, blk_col, tx_size, best_tx_type);
    }
    *((*x).plane[plane as usize].txb_entropy_ctx).offset(block as isize) = best_txb_ctx;
    *((*x).plane[plane as usize].eobs).offset(block as isize) = best_eob;
    skip_trellis = skip_trellis_based_on_satd[best_tx_type as usize];
    (*p).dqcoeff = best_dqcoeff;
    if calc_pixel_domain_distortion_final != 0 && best_eob as i32 != 0 {
        (*best_rd_stats).dist =
            dist_block_px_domain(cpi, x, plane, plane_bsize, block, blk_row, blk_col, tx_size);
        (*best_rd_stats).sse = block_sse;
    }
    if is_border_block != 0 {
        av1_subtract_txb(
            x,
            plane,
            plane_bsize,
            blk_col,
            blk_row,
            tx_size,
            best_tx_type,
            (*cpi).do_border_pad,
        );
    }
    recon_intra(
        cpi,
        x,
        plane,
        block,
        blk_row,
        blk_col,
        plane_bsize,
        tx_size,
        txb_ctx,
        skip_trellis,
        best_tx_type,
        0,
        &raw mut rate_cost,
        best_eob,
    );
    (*p).dqcoeff = orig_dqcoeff;
}
#[inline]
unsafe extern "C-unwind" fn tx_type_rd(
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    tx_size: TX_SIZE,
    blk_row: i32,
    blk_col: i32,
    block: i32,
    plane_bsize: i32,
    txb_ctx: *mut TXB_CTX,
    rd_stats: *mut RD_STATS,
    ftxs_mode: FAST_TX_SEARCH_MODE,
    ref_rdcost: i64,
) {
    if cfg!(debug_assertions) as i32 != 0 && is_inter_block(*((*x).e_mbd.mi).offset(0)) == 0 {
        crate::platform::ferrisma_assert_fail(
            b"is_inter_block(x->e_mbd.mi[0])\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/tx_search.c\0" as *const u8 as *const core::ffi::c_char,
            2401 as u32,
            (::core::mem::transmute::<[u8; 11], [core::ffi::c_char; 11]>(*b"tx_type_rd\0"))
                .as_ptr(),
        );
    } else {
    };
    let mut this_rd_stats: RD_STATS = RD_STATS {
        rate: 0,
        zero_rate: 0,
        dist: 0,
        rdcost: 0,
        sse: 0,
        skip_txfm: 0,
    };
    search_tx_type(
        cpi,
        x,
        0,
        block,
        blk_row,
        blk_col,
        plane_bsize as BLOCK_SIZE,
        tx_size,
        txb_ctx,
        ftxs_mode,
        ref_rdcost,
        &raw mut this_rd_stats,
    );
    av1_merge_rd_stats(rd_stats, &raw mut this_rd_stats);
}
#[inline]
unsafe extern "C-unwind" fn try_tx_block_no_split(
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    blk_row: i32,
    blk_col: i32,
    block: i32,
    tx_size: TX_SIZE,
    depth: i32,
    plane_bsize: BLOCK_SIZE,
    ta: *const ENTROPY_CONTEXT,
    tl: *const ENTROPY_CONTEXT,
    txfm_partition_ctx: i32,
    rd_stats: *mut RD_STATS,
    ref_best_rd: i64,
    ftxs_mode: FAST_TX_SEARCH_MODE,
    no_split: *mut TxCandidateInfo,
) {
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let mbmi: *mut MB_MODE_INFO = *((*xd).mi).offset(0);
    let p: *mut macroblock_plane =
        &raw mut *((*x).plane).as_mut_ptr().offset(0) as *mut macroblock_plane;
    let pta: *const ENTROPY_CONTEXT = ta.offset(blk_col as isize);
    let ptl: *const ENTROPY_CONTEXT = tl.offset(blk_row as isize);
    let txs_ctx: TX_SIZE = get_txsize_entropy_ctx(tx_size) as TX_SIZE;
    let mut txb_ctx: TXB_CTX = txb_ctx {
        txb_skip_ctx: 0,
        dc_sign_ctx: 0,
    };
    get_txb_ctx(plane_bsize, tx_size, 0, pta, ptl, &raw mut txb_ctx);
    let zero_blk_rate: i32 = (*x).coeff_costs.coeff_costs[txs_ctx as usize]
        [PLANE_TYPE_Y as i32 as usize]
        .txb_skip_cost[txb_ctx.txb_skip_ctx as usize][1];
    (*rd_stats).zero_rate = zero_blk_rate;
    let index: i32 = av1_get_txb_size_index(plane_bsize, blk_row, blk_col) as i32;
    (*mbmi).inter_tx_size[index as usize] = tx_size;
    tx_type_rd(
        cpi,
        x,
        tx_size,
        blk_row,
        blk_col,
        block,
        plane_bsize as i32,
        &raw mut txb_ctx,
        rd_stats,
        ftxs_mode,
        ref_best_rd,
    );
    if cfg!(debug_assertions) as i32 != 0 && !((*rd_stats).rate < 2147483647) {
        crate::platform::ferrisma_assert_fail(
            b"rd_stats->rate < INT_MAX\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/tx_search.c\0" as *const u8 as *const core::ffi::c_char,
            2430 as u32,
            (::core::mem::transmute::<[u8; 22], [core::ffi::c_char; 22]>(
                *b"try_tx_block_no_split\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let pick_skip_txfm: i32 = ((*xd).lossless[(*mbmi).segment_id() as usize] == 0
        && ((*rd_stats).skip_txfm as i32 == 1
            || ((*rd_stats).rate as i64 * (*x).rdmult as i64 + (1 << 9 >> 1) as i64 >> 9)
                + (*rd_stats).dist * (1 << RDDIV_BITS) as i64
                >= (zero_blk_rate as i64 * (*x).rdmult as i64 + (1 << 9 >> 1) as i64 >> 9)
                    + (*rd_stats).sse * (1 << RDDIV_BITS) as i64))
        as i32;
    if pick_skip_txfm != 0 {
        (*rd_stats).rate = zero_blk_rate;
        (*rd_stats).dist = (*rd_stats).sse;
        *((*p).eobs).offset(block as isize) = 0 as u16;
        update_txk_array(xd, blk_row, blk_col, tx_size, DCT_DCT as i32 as TX_TYPE);
    }
    (*rd_stats).skip_txfm = pick_skip_txfm as u8;
    if tx_size as i32 > TX_4X4 as i32 && depth < MAX_VARTX_DEPTH {
        (*rd_stats).rate += (*x).mode_costs.txfm_partition_cost[txfm_partition_ctx as usize][0];
    }
    (*no_split).rd = ((*rd_stats).rate as i64 * (*x).rdmult as i64 + (1 << 9 >> 1) as i64 >> 9)
        + (*rd_stats).dist * (1 << RDDIV_BITS) as i64;
    (*no_split).txb_entropy_ctx = *((*p).txb_entropy_ctx).offset(block as isize) as i32;
    (*no_split).tx_type = *((*xd).tx_type_map)
        .offset((blk_row * (*xd).tx_type_map_stride + blk_col) as isize)
        as TX_TYPE;
}
#[inline]
unsafe extern "C-unwind" fn try_tx_block_split(
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    blk_row: i32,
    blk_col: i32,
    mut block: i32,
    tx_size: TX_SIZE,
    depth: i32,
    plane_bsize: BLOCK_SIZE,
    ta: *mut ENTROPY_CONTEXT,
    tl: *mut ENTROPY_CONTEXT,
    tx_above: *mut TXFM_CONTEXT,
    tx_left: *mut TXFM_CONTEXT,
    txfm_partition_ctx: i32,
    no_split_rd: i64,
    ref_best_rd: i64,
    ftxs_mode: FAST_TX_SEARCH_MODE,
    split_rd_stats: *mut RD_STATS,
) {
    if cfg!(debug_assertions) as i32 != 0 && !((tx_size as i32) < TX_SIZES_ALL as i32) {
        crate::platform::ferrisma_assert_fail(
            b"tx_size < TX_SIZES_ALL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/tx_search.c\0" as *const u8 as *const core::ffi::c_char,
            2463 as u32,
            (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(*b"try_tx_block_split\0"))
                .as_ptr(),
        );
    } else {
    };
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let max_blocks_high: i32 = max_block_high(xd, plane_bsize, 0) as i32;
    let max_blocks_wide: i32 = max_block_wide(xd, plane_bsize, 0) as i32;
    let txb_width: i32 = tx_size_wide_unit[tx_size as usize];
    let txb_height: i32 = tx_size_high_unit[tx_size as usize];
    let sub_txs: TX_SIZE = sub_tx_size_map[tx_size as usize];
    let sub_txb_width: i32 = tx_size_wide_unit[sub_txs as usize];
    let sub_txb_height: i32 = tx_size_high_unit[sub_txs as usize];
    let sub_step: i32 = sub_txb_width * sub_txb_height;
    let nblks: i32 = txb_height / sub_txb_height * (txb_width / sub_txb_width);
    if cfg!(debug_assertions) as i32 != 0 && !(nblks > 0) {
        crate::platform::ferrisma_assert_fail(
            b"nblks > 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/tx_search.c\0" as *const u8 as *const core::ffi::c_char,
            2475 as u32,
            (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(*b"try_tx_block_split\0"))
                .as_ptr(),
        );
    } else {
    };
    av1_init_rd_stats(split_rd_stats);
    (*split_rd_stats).rate = (*x).mode_costs.txfm_partition_cost[txfm_partition_ctx as usize][1];
    let mut r: i32 = 0;
    let mut blk_idx: i32 = 0;
    while r < txb_height {
        let offsetr: i32 = blk_row + r;
        if offsetr >= max_blocks_high {
            break;
        }
        let mut c: i32 = 0;
        while c < txb_width {
            if cfg!(debug_assertions) as i32 != 0 && !(blk_idx < 4) {
                crate::platform::ferrisma_assert_fail(
                    b"blk_idx < 4\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/tx_search.c\0" as *const u8
                        as *const core::ffi::c_char,
                    2484 as u32,
                    (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(
                        *b"try_tx_block_split\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            let offsetc: i32 = blk_col + c;
            if !(offsetc >= max_blocks_wide) {
                let mut this_rd_stats: RD_STATS = RD_STATS {
                    rate: 0,
                    zero_rate: 0,
                    dist: 0,
                    rdcost: 0,
                    sse: 0,
                    skip_txfm: 0,
                };
                let mut this_cost_valid: i32 = 1;
                select_tx_block(
                    cpi,
                    x,
                    offsetr,
                    offsetc,
                    block,
                    sub_txs,
                    depth + 1,
                    plane_bsize,
                    ta,
                    tl,
                    tx_above,
                    tx_left,
                    &raw mut this_rd_stats,
                    no_split_rd / nblks as i64,
                    ref_best_rd - (*split_rd_stats).rdcost,
                    &raw mut this_cost_valid,
                    ftxs_mode,
                    -1,
                );
                if this_cost_valid == 0 {
                    (*split_rd_stats).rdcost = i64::MAX as i64;
                    return;
                }
                av1_merge_rd_stats(split_rd_stats, &raw mut this_rd_stats);
                (*split_rd_stats).rdcost = ((*split_rd_stats).rate as i64 * (*x).rdmult as i64
                    + (1 << 9 >> 1) as i64
                    >> 9)
                    + (*split_rd_stats).dist * (1 << RDDIV_BITS) as i64;
                if (*split_rd_stats).rdcost > ref_best_rd {
                    (*split_rd_stats).rdcost = i64::MAX as i64;
                    return;
                }
                block += sub_step;
            }
            c += sub_txb_width;
            blk_idx += 1;
        }
        r += sub_txb_height;
    }
}
extern "C-unwind" fn get_var(mean: f32, x2_sum: f64, num: i32) -> f32 {
    let e_x2: f32 = (x2_sum / num as f64) as f32;
    let diff: f32 = e_x2 - mean * mean;
    return diff;
}
#[inline]
unsafe extern "C-unwind" fn get_blk_var_dev(
    data: *const i16,
    stride: i32,
    bw: i32,
    bh: i32,
    dev_of_mean: *mut f32,
    var_of_vars: *mut f32,
) {
    let data_ptr: *const i16 = &*data.offset(0) as *const i16;
    let subh: i32 = if bh >= bw { bh >> 1 } else { bh };
    let subw: i32 = if bw >= bh { bw >> 1 } else { bw };
    let num: i32 = bw * bh;
    let sub_num: i32 = subw * subh;
    let mut total_x_sum: i32 = 0;
    let mut total_x2_sum: i64 = 0 as i64;
    let mut blk_idx: i32 = 0;
    let mut var_sum: f32 = 0.0f32;
    let mut mean_sum: f32 = 0.0f32;
    let mut var2_sum: f64 = 0.0f64;
    let mut mean2_sum: f64 = 0.0f64;
    let mut row: i32 = 0;
    while row < bh {
        let mut col: i32 = 0;
        while col < bw {
            let mut x_sum: i32 = 0;
            let mut x2_sum: i64 = 0;
            aom_get_blk_sse_sum.expect("non-null function pointer")(
                data_ptr
                    .offset((row * stride) as isize)
                    .offset(col as isize),
                stride,
                subw,
                subh,
                &raw mut x_sum,
                &raw mut x2_sum,
            );
            total_x_sum += x_sum;
            total_x2_sum += x2_sum;
            let mean: f32 = x_sum as f32 / sub_num as f32;
            let var: f32 = get_var(mean, x2_sum as f64, sub_num) as f32;
            mean_sum += mean;
            mean2_sum += (mean * mean) as f64;
            var_sum += var;
            var2_sum += (var * var) as f64;
            blk_idx += 1;
            col += subw;
        }
        row += subh;
    }
    let lvl0_mean: f32 = total_x_sum as f32 / num as f32;
    let block_var: f32 = get_var(lvl0_mean, total_x2_sum as f64, num) as f32;
    mean_sum += lvl0_mean;
    mean2_sum += (lvl0_mean * lvl0_mean) as f64;
    var_sum += block_var;
    var2_sum += (block_var * block_var) as f64;
    let av_mean: f32 = mean_sum / 5 as f32;
    if blk_idx > 1 {
        *dev_of_mean = get_dev(av_mean, mean2_sum, blk_idx + 1);
        let mean_var: f32 = var_sum / (blk_idx + 1) as f32;
        *var_of_vars = get_var(mean_var, var2_sum, blk_idx + 1);
    }
}
unsafe extern "C-unwind" fn prune_tx_split_no_split(
    x: *mut MACROBLOCK,
    bsize: BLOCK_SIZE,
    blk_row: i32,
    blk_col: i32,
    tx_size: TX_SIZE,
    try_no_split: *mut i32,
    try_split: *mut i32,
    pruning_level: i32,
) {
    let diff_stride: i32 = block_size_wide[bsize as usize] as i32;
    let diff: *const i16 = ((*x).plane[0].src_diff)
        .offset((4 * blk_row * diff_stride) as isize)
        .offset((4 * blk_col) as isize);
    let bw: i32 = tx_size_wide[tx_size as usize];
    let bh: i32 = tx_size_high[tx_size as usize];
    let mut dev_of_means: f32 = 0.0f32;
    let mut var_of_vars: f32 = 0.0f32;
    get_blk_var_dev(
        diff,
        diff_stride,
        bw,
        bh,
        &raw mut dev_of_means,
        &raw mut var_of_vars,
    );
    let dc_q: i32 = *((*x).plane[0].dequant_QTX).offset(0) as i32 >> 3;
    let ac_q: i32 = *((*x).plane[0].dequant_QTX).offset(1) as i32 >> 3;
    let no_split_thresh_scales: [i32; 4] = [0, 24, 8, 8];
    let no_split_thresh_scale: i32 = no_split_thresh_scales[pruning_level as usize];
    let split_thresh_scales: [i32; 4] = [0, 24, 10, 8];
    let split_thresh_scale: i32 = split_thresh_scales[pruning_level as usize];
    if dev_of_means <= dc_q as f32
        && split_thresh_scale as f32 * var_of_vars <= (ac_q * ac_q) as f32
    {
        *try_split = 0;
    }
    if dev_of_means > (no_split_thresh_scale * dc_q) as f32
        && var_of_vars > (no_split_thresh_scale * ac_q * ac_q) as f32
    {
        *try_no_split = 0;
    }
}
#[inline]
unsafe extern "C-unwind" fn select_tx_block(
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    blk_row: i32,
    blk_col: i32,
    block: i32,
    tx_size: TX_SIZE,
    depth: i32,
    plane_bsize: BLOCK_SIZE,
    ta: *mut ENTROPY_CONTEXT,
    tl: *mut ENTROPY_CONTEXT,
    tx_above: *mut TXFM_CONTEXT,
    tx_left: *mut TXFM_CONTEXT,
    rd_stats: *mut RD_STATS,
    prev_level_rd: i64,
    ref_best_rd: i64,
    is_cost_valid: *mut i32,
    ftxs_mode: FAST_TX_SEARCH_MODE,
    blk_idx: i32,
) {
    if cfg!(debug_assertions) as i32 != 0 && !((tx_size as i32) < TX_SIZES_ALL as i32) {
        crate::platform::ferrisma_assert_fail(
            b"tx_size < TX_SIZES_ALL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/tx_search.c\0" as *const u8 as *const core::ffi::c_char,
            2610 as u32,
            (::core::mem::transmute::<[u8; 16], [core::ffi::c_char; 16]>(*b"select_tx_block\0"))
                .as_ptr(),
        );
    } else {
    };
    av1_init_rd_stats(rd_stats);
    if ref_best_rd < 0 as i64 {
        *is_cost_valid = 0;
        return;
    }
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    if cfg!(debug_assertions) as i32 != 0
        && !(blk_row < max_block_high(xd, plane_bsize, 0)
            && blk_col < max_block_wide(xd, plane_bsize, 0))
    {
        crate::platform::ferrisma_assert_fail(
            b"blk_row < max_block_high(xd, plane_bsize, 0) && blk_col < max_block_wide(xd, plane_bsize, 0)\0"
                as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/tx_search.c\0" as *const u8
                as *const core::ffi::c_char,
            2619 as u32,
            (::core::mem::transmute::<
                [u8; 16],
                [core::ffi::c_char; 16],
            >(*b"select_tx_block\0"))
                .as_ptr(),
        );
    } else {
    };
    let mbmi: *mut MB_MODE_INFO = *((*xd).mi).offset(0);
    let ctx: i32 = txfm_partition_context(
        tx_above.offset(blk_col as isize),
        tx_left.offset(blk_row as isize),
        (*mbmi).bsize,
        tx_size,
    ) as i32;
    let p: *mut macroblock_plane =
        &raw mut *((*x).plane).as_mut_ptr().offset(0) as *mut macroblock_plane;
    let mut try_no_split: i32 = (((*cpi).oxcf.txfm_cfg.enable_tx64 as i32 != 0
        || txsize_sqr_up_map[tx_size as usize] as i32 != TX_64X64 as i32)
        && ((*cpi).oxcf.txfm_cfg.enable_rect_tx as i32 != 0
            || tx_size_wide[tx_size as usize] == tx_size_high[tx_size as usize]))
        as i32;
    let mut try_split: i32 = (tx_size as i32 > TX_4X4 as i32 && depth < MAX_VARTX_DEPTH) as i32;
    let mut no_split: TxCandidateInfo = {
        let init = TxCandidateInfo {
            rd: i64::MAX as i64,
            txb_entropy_ctx: 0,
            tx_type: TX_TYPES as i32 as TX_TYPE,
        };
        init
    };
    if tx_size as i32 != TX_4X4 as i32
        && try_split == 1
        && try_no_split == 1
        && (*cpi).sf.tx_sf.prune_tx_size_level > 0
    {
        prune_tx_split_no_split(
            x,
            plane_bsize,
            blk_row,
            blk_col,
            tx_size,
            &raw mut try_no_split,
            &raw mut try_split,
            (*cpi).sf.tx_sf.prune_tx_size_level,
        );
    }
    if (*cpi).sf.rt_sf.skip_tx_no_split_var_based_partition != 0 {
        if (*x).try_merge_partition != 0
            && try_split != 0
            && *((*p).eobs).offset(block as isize) as i32 != 0
        {
            try_no_split = 0;
        }
    }
    if try_no_split != 0 {
        try_tx_block_no_split(
            cpi,
            x,
            blk_row,
            blk_col,
            block,
            tx_size,
            depth,
            plane_bsize,
            ta,
            tl,
            ctx,
            rd_stats,
            ref_best_rd,
            ftxs_mode,
            &raw mut no_split,
        );
        push_inter_block_tx_no_split_rd(
            x,
            mbmi,
            no_split.rd,
            blk_idx,
            (*cpi).sf.tx_sf.prune_inter_tx_split_rd_eval_lvl,
        );
        let search_level: i32 = (*cpi).sf.tx_sf.adaptive_txb_search_level;
        if search_level != 0 {
            if no_split.rd - (no_split.rd >> 1 + search_level) > ref_best_rd {
                *is_cost_valid = 0;
                return;
            }
            if no_split.rd - (no_split.rd >> 2 + search_level) > prev_level_rd {
                try_split = 0;
            }
        }
        if (*cpi).sf.tx_sf.txb_split_cap != 0 {
            if *((*p).eobs).offset(block as isize) as i32 == 0 {
                try_split = 0;
            }
        }
        if prune_tx_split_eval_using_no_split_rd(
            x,
            mbmi,
            no_split.rd,
            blk_idx,
            (*cpi).sf.tx_sf.prune_inter_tx_split_rd_eval_lvl,
        ) {
            try_split = 0;
        }
    }
    if (*x).e_mbd.bd == 8
        && try_split != 0
        && !(ref_best_rd == i64::MAX as i64 && no_split.rd == i64::MAX as i64)
    {
        let threshold: i32 = (*cpi).sf.tx_sf.tx_type_search.ml_tx_split_thresh;
        if threshold >= 0 {
            let split_score: i32 =
                ml_predict_tx_split(x, plane_bsize, blk_row, blk_col, tx_size) as i32;
            if split_score < -threshold {
                try_split = 0;
            }
        }
    }
    let mut split_rd_stats: RD_STATS = RD_STATS {
        rate: 0,
        zero_rate: 0,
        dist: 0,
        rdcost: 0,
        sse: 0,
        skip_txfm: 0,
    };
    split_rd_stats.rdcost = i64::MAX as i64;
    if try_split != 0 {
        try_tx_block_split(
            cpi,
            x,
            blk_row,
            blk_col,
            block,
            tx_size,
            depth,
            plane_bsize,
            ta,
            tl,
            tx_above,
            tx_left,
            ctx,
            no_split.rd,
            if no_split.rd < ref_best_rd {
                no_split.rd
            } else {
                ref_best_rd
            },
            ftxs_mode,
            &raw mut split_rd_stats,
        );
    }
    if no_split.rd < split_rd_stats.rdcost {
        let pta: *mut ENTROPY_CONTEXT = ta.offset(blk_col as isize);
        let ptl: *mut ENTROPY_CONTEXT = tl.offset(blk_row as isize);
        *((*p).txb_entropy_ctx).offset(block as isize) = no_split.txb_entropy_ctx as u8;
        av1_set_txb_context(x, 0, block, tx_size, pta, ptl);
        txfm_partition_update(
            tx_above.offset(blk_col as isize),
            tx_left.offset(blk_row as isize),
            tx_size,
            tx_size,
        );
        let mut idy: i32 = 0;
        while idy < tx_size_high_unit[tx_size as usize] {
            let mut idx: i32 = 0;
            while idx < tx_size_wide_unit[tx_size as usize] {
                let index: i32 =
                    av1_get_txb_size_index(plane_bsize, blk_row + idy, blk_col + idx) as i32;
                (*mbmi).inter_tx_size[index as usize] = tx_size;
                idx += 1;
            }
            idy += 1;
        }
        (*mbmi).tx_size = tx_size;
        update_txk_array(xd, blk_row, blk_col, tx_size, no_split.tx_type);
    } else {
        *rd_stats = split_rd_stats;
        if split_rd_stats.rdcost == i64::MAX as i64 {
            *is_cost_valid = 0;
        }
    };
}
#[inline]
unsafe extern "C-unwind" fn choose_largest_tx_size(
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    rd_stats: *mut RD_STATS,
    ref_best_rd: i64,
    bs: BLOCK_SIZE,
) {
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let mbmi: *mut MB_MODE_INFO = *((*xd).mi).offset(0);
    let txfm_params: *const TxfmSearchParams = &raw mut (*x).txfm_search_params;
    (*mbmi).tx_size = tx_size_from_tx_mode(bs, (*txfm_params).tx_mode_search_type);
    if !(*cpi).oxcf.txfm_cfg.enable_tx64 && (*cpi).oxcf.txfm_cfg.enable_rect_tx as i32 != 0 {
        static tx_size_max_32: [TX_SIZE; 19] = [
            TX_4X4 as i32 as TX_SIZE,
            TX_8X8 as i32 as TX_SIZE,
            TX_16X16 as i32 as TX_SIZE,
            TX_32X32 as i32 as TX_SIZE,
            TX_32X32 as i32 as TX_SIZE,
            TX_4X8 as i32 as TX_SIZE,
            TX_8X4 as i32 as TX_SIZE,
            TX_8X16 as i32 as TX_SIZE,
            TX_16X8 as i32 as TX_SIZE,
            TX_16X32 as i32 as TX_SIZE,
            TX_32X16 as i32 as TX_SIZE,
            TX_32X32 as i32 as TX_SIZE,
            TX_32X32 as i32 as TX_SIZE,
            TX_4X16 as i32 as TX_SIZE,
            TX_16X4 as i32 as TX_SIZE,
            TX_8X32 as i32 as TX_SIZE,
            TX_32X8 as i32 as TX_SIZE,
            TX_16X32 as i32 as TX_SIZE,
            TX_32X16 as i32 as TX_SIZE,
        ];
        (*mbmi).tx_size = tx_size_max_32[(*mbmi).tx_size as usize];
    } else if (*cpi).oxcf.txfm_cfg.enable_tx64 as i32 != 0 && !(*cpi).oxcf.txfm_cfg.enable_rect_tx {
        static tx_size_max_square: [TX_SIZE; 19] = [
            TX_4X4 as i32 as TX_SIZE,
            TX_8X8 as i32 as TX_SIZE,
            TX_16X16 as i32 as TX_SIZE,
            TX_32X32 as i32 as TX_SIZE,
            TX_64X64 as i32 as TX_SIZE,
            TX_4X4 as i32 as TX_SIZE,
            TX_4X4 as i32 as TX_SIZE,
            TX_8X8 as i32 as TX_SIZE,
            TX_8X8 as i32 as TX_SIZE,
            TX_16X16 as i32 as TX_SIZE,
            TX_16X16 as i32 as TX_SIZE,
            TX_32X32 as i32 as TX_SIZE,
            TX_32X32 as i32 as TX_SIZE,
            TX_4X4 as i32 as TX_SIZE,
            TX_4X4 as i32 as TX_SIZE,
            TX_8X8 as i32 as TX_SIZE,
            TX_8X8 as i32 as TX_SIZE,
            TX_16X16 as i32 as TX_SIZE,
            TX_16X16 as i32 as TX_SIZE,
        ];
        (*mbmi).tx_size = tx_size_max_square[(*mbmi).tx_size as usize];
    } else if !(*cpi).oxcf.txfm_cfg.enable_tx64 && !(*cpi).oxcf.txfm_cfg.enable_rect_tx {
        static tx_size_max_32_square: [TX_SIZE; 19] = [
            TX_4X4 as i32 as TX_SIZE,
            TX_8X8 as i32 as TX_SIZE,
            TX_16X16 as i32 as TX_SIZE,
            TX_32X32 as i32 as TX_SIZE,
            TX_32X32 as i32 as TX_SIZE,
            TX_4X4 as i32 as TX_SIZE,
            TX_4X4 as i32 as TX_SIZE,
            TX_8X8 as i32 as TX_SIZE,
            TX_8X8 as i32 as TX_SIZE,
            TX_16X16 as i32 as TX_SIZE,
            TX_16X16 as i32 as TX_SIZE,
            TX_32X32 as i32 as TX_SIZE,
            TX_32X32 as i32 as TX_SIZE,
            TX_4X4 as i32 as TX_SIZE,
            TX_4X4 as i32 as TX_SIZE,
            TX_8X8 as i32 as TX_SIZE,
            TX_8X8 as i32 as TX_SIZE,
            TX_16X16 as i32 as TX_SIZE,
            TX_16X16 as i32 as TX_SIZE,
        ];
        (*mbmi).tx_size = tx_size_max_32_square[(*mbmi).tx_size as usize];
    }
    let skip_ctx: i32 = av1_get_skip_txfm_context(xd) as i32;
    let no_skip_txfm_rate: i32 = (*x).mode_costs.skip_txfm_cost[skip_ctx as usize][0];
    let skip_txfm_rate: i32 = (*x).mode_costs.skip_txfm_cost[skip_ctx as usize][1];
    let skip_txfm_rd: i64 = if is_inter_block(mbmi) != 0 {
        (skip_txfm_rate as i64 * (*x).rdmult as i64 + (1 << 9 >> 1) as i64 >> 9)
            + (0 * (1 << RDDIV_BITS)) as i64
    } else {
        i64::MAX as i64
    };
    let no_skip_txfm_rd: i64 =
        (no_skip_txfm_rate as i64 * (*x).rdmult as i64 + (1 << 9 >> 1) as i64 >> 9)
            + (0 * (1 << RDDIV_BITS)) as i64;
    av1_txfm_rd_in_plane(
        x,
        cpi,
        rd_stats,
        ref_best_rd,
        if no_skip_txfm_rd < skip_txfm_rd {
            no_skip_txfm_rd
        } else {
            skip_txfm_rd
        },
        AOM_PLANE_Y,
        bs,
        (*mbmi).tx_size,
        FTXS_NONE as i32 as FAST_TX_SEARCH_MODE,
    );
}
#[inline]
unsafe extern "C-unwind" fn choose_smallest_tx_size(
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    rd_stats: *mut RD_STATS,
    ref_best_rd: i64,
    bs: BLOCK_SIZE,
) {
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let mbmi: *mut MB_MODE_INFO = *((*xd).mi).offset(0);
    (*mbmi).tx_size = TX_4X4 as i32 as TX_SIZE;
    av1_txfm_rd_in_plane(
        x,
        cpi,
        rd_stats,
        ref_best_rd,
        0 as i64,
        0,
        bs,
        (*mbmi).tx_size,
        FTXS_NONE as i32 as FAST_TX_SEARCH_MODE,
    );
}
unsafe extern "C-unwind" fn ml_predict_intra_tx_depth_prune(
    x: *mut MACROBLOCK,
    blk_row: i32,
    blk_col: i32,
    bsize: BLOCK_SIZE,
    tx_size: TX_SIZE,
) {
    let xd: *const MACROBLOCKD = &raw mut (*x).e_mbd;
    let mbmi: *const MB_MODE_INFO = *((*xd).mi).offset(0);
    if (*xd).lossless[(*mbmi).segment_id() as usize] != 0
        || txsize_to_bsize[tx_size as usize] as i32 != bsize as i32
        || (*xd).bd != 8
    {
        return;
    }
    if tx_size as i32 != TX_8X8 as i32 {
        return;
    }
    let nn_config: *const NN_CONFIG = &raw const av1_intra_tx_split_nnconfig_8x8;
    let intra_tx_prune_thresh: *const f32 =
        core::ptr::addr_of!(av1_intra_tx_prune_nn_thresh_8x8).cast::<f32>();
    let mut features: [f32; 14] = [0.0f32, 0., 0., 0., 0., 0., 0., 0., 0., 0., 0., 0., 0., 0.];
    let diff_stride: i32 = block_size_wide[bsize as usize] as i32;
    let diff: *const i16 = ((*x).plane[0].src_diff)
        .offset((MI_SIZE * blk_row * diff_stride) as isize)
        .offset((MI_SIZE * blk_col) as isize);
    let bw: i32 = tx_size_wide[tx_size as usize];
    let bh: i32 = tx_size_high[tx_size as usize];
    let mut feature_idx: i32 =
        get_mean_dev_features(diff, diff_stride, bw, bh, features.as_mut_ptr());
    let fresh6 = feature_idx;
    feature_idx = feature_idx + 1;
    features[fresh6 as usize] = log1pf((*x).source_variance as f32);
    let dc_q: i32 =
        av1_dc_quant_QTX((*x).qindex, 0, (*xd).bd as aom_bit_depth_t) as i32 >> (*xd).bd - 8;
    let log_dc_q_square: f32 = log1pf((dc_q * dc_q) as f32 / 256.0f32) as f32;
    let fresh7 = feature_idx;
    feature_idx = feature_idx + 1;
    features[fresh7 as usize] = log_dc_q_square;
    if cfg!(debug_assertions) as i32 != 0 && !(feature_idx == 14) {
        crate::platform::ferrisma_assert_fail(
            b"feature_idx == NUM_INTRA_TX_SPLIT_FEATURES\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/tx_search.c\0" as *const u8 as *const core::ffi::c_char,
            2874 as u32,
            (::core::mem::transmute::<[u8; 32], [core::ffi::c_char; 32]>(
                *b"ml_predict_intra_tx_depth_prune\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let mut i: i32 = 0;
    while i < NUM_INTRA_TX_SPLIT_FEATURES {
        features[i as usize] = (features[i as usize] - av1_intra_tx_split_8x8_mean[i as usize])
            / av1_intra_tx_split_8x8_std[i as usize];
        i += 1;
    }
    let mut score: f32 = 0.;
    av1_nn_predict.expect("non-null function pointer")(
        features.as_mut_ptr(),
        nn_config,
        1,
        &raw mut score,
    );
    let txfm_params: *mut TxfmSearchParams = &raw mut (*x).txfm_search_params;
    if score <= *intra_tx_prune_thresh.offset(0) {
        (*txfm_params).nn_prune_depths_for_intra_tx = TX_PRUNE_SPLIT as i32 as TX_PRUNE_TYPE;
    } else if score > *intra_tx_prune_thresh.offset(1) {
        (*txfm_params).nn_prune_depths_for_intra_tx = TX_PRUNE_LARGEST as i32 as TX_PRUNE_TYPE;
    }
}
unsafe extern "C-unwind" fn uniform_txfm_yrd(
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    rd_stats: *mut RD_STATS,
    ref_best_rd: i64,
    bs: BLOCK_SIZE,
    tx_size: TX_SIZE,
    ftxs_mode: FAST_TX_SEARCH_MODE,
) -> i64 {
    if cfg!(debug_assertions) as i32 != 0
        && !(is_rect_tx(tx_size) == 0 || is_rect_tx_allowed_bsize(bs) != 0)
    {
        crate::platform::ferrisma_assert_fail(
            b"IMPLIES(is_rect_tx(tx_size), is_rect_tx_allowed_bsize(bs))\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/tx_search.c\0" as *const u8 as *const core::ffi::c_char,
            2912 as u32,
            (::core::mem::transmute::<[u8; 17], [core::ffi::c_char; 17]>(*b"uniform_txfm_yrd\0"))
                .as_ptr(),
        );
    } else {
    };
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let mbmi: *mut MB_MODE_INFO = *((*xd).mi).offset(0);
    let txfm_params: *const TxfmSearchParams = &raw mut (*x).txfm_search_params;
    let mode_costs: *const ModeCosts = &raw mut (*x).mode_costs;
    let is_inter: i32 = is_inter_block(mbmi) as i32;
    let tx_select: i32 = ((*txfm_params).tx_mode_search_type as i32 == TX_MODE_SELECT as i32
        && block_signals_txsize((*mbmi).bsize) != 0) as i32;
    let mut tx_size_rate: i32 = 0;
    if tx_select != 0 {
        let ctx: i32 = txfm_partition_context(
            (*xd).above_txfm_context,
            (*xd).left_txfm_context,
            (*mbmi).bsize,
            tx_size,
        ) as i32;
        tx_size_rate = if is_inter != 0 {
            (*mode_costs).txfm_partition_cost[ctx as usize][0]
        } else {
            tx_size_cost(x, bs, tx_size)
        };
    }
    let skip_ctx: i32 = av1_get_skip_txfm_context(xd) as i32;
    let no_skip_txfm_rate: i32 = (*mode_costs).skip_txfm_cost[skip_ctx as usize][0];
    let skip_txfm_rate: i32 = (*mode_costs).skip_txfm_cost[skip_ctx as usize][1];
    let skip_txfm_rd: i64 = if is_inter != 0 {
        (skip_txfm_rate as i64 * (*x).rdmult as i64 + (1 << 9 >> 1) as i64 >> 9)
            + (0 * (1 << RDDIV_BITS)) as i64
    } else {
        i64::MAX as i64
    };
    let no_this_rd: i64 = ((no_skip_txfm_rate + tx_size_rate) as i64 * (*x).rdmult as i64
        + (1 << 9 >> 1) as i64
        >> 9)
        + (0 * (1 << RDDIV_BITS)) as i64;
    (*mbmi).tx_size = tx_size;
    av1_txfm_rd_in_plane(
        x,
        cpi,
        rd_stats,
        ref_best_rd,
        if no_this_rd < skip_txfm_rd {
            no_this_rd
        } else {
            skip_txfm_rd
        },
        AOM_PLANE_Y,
        bs,
        tx_size,
        ftxs_mode,
    );
    if (*rd_stats).rate == i32::MAX {
        return i64::MAX as i64;
    }
    let mut rd: i64 = 0;
    if (*rd_stats).skip_txfm as i32 != 0 && is_inter != 0 {
        rd = (skip_txfm_rate as i64 * (*x).rdmult as i64 + (1 << 9 >> 1) as i64 >> 9)
            + (*rd_stats).sse * (1 << RDDIV_BITS) as i64;
    } else {
        rd = (((*rd_stats).rate + no_skip_txfm_rate + tx_size_rate) as i64 * (*x).rdmult as i64
            + (1 << 9 >> 1) as i64
            >> 9)
            + (*rd_stats).dist * (1 << RDDIV_BITS) as i64;
        (*rd_stats).rate += tx_size_rate;
    }
    if is_inter != 0
        && (*rd_stats).skip_txfm == 0
        && (*xd).lossless[(*mbmi).segment_id() as usize] == 0
    {
        let temp_skip_txfm_rd: i64 =
            (skip_txfm_rate as i64 * (*x).rdmult as i64 + (1 << 9 >> 1) as i64 >> 9)
                + (*rd_stats).sse * (1 << RDDIV_BITS) as i64;
        if temp_skip_txfm_rd <= rd {
            rd = temp_skip_txfm_rd;
            (*rd_stats).rate = 0;
            (*rd_stats).dist = (*rd_stats).sse;
            (*rd_stats).skip_txfm = 1 as u8;
        }
    }
    return rd;
}
#[inline]
unsafe extern "C-unwind" fn choose_tx_size_type_from_rd(
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    rd_stats: *mut RD_STATS,
    ref_best_rd: i64,
    bs: BLOCK_SIZE,
) {
    av1_invalid_rd_stats(rd_stats);
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let mbmi: *mut MB_MODE_INFO = *((*xd).mi).offset(0);
    let txfm_params: *mut TxfmSearchParams = &raw mut (*x).txfm_search_params;
    let max_rect_tx_size: TX_SIZE = max_txsize_rect_lookup[bs as usize];
    let tx_select: i32 =
        ((*txfm_params).tx_mode_search_type as i32 == TX_MODE_SELECT as i32) as i32;
    let mut start_tx: i32 = 0;
    let mut init_depth: i32 = 0;
    if tx_select != 0 {
        start_tx = max_rect_tx_size as i32;
        init_depth = get_search_init_depth(
            mi_size_wide[bs as usize] as i32,
            mi_size_high[bs as usize] as i32,
            is_inter_block(mbmi),
            &(*cpi).sf,
            (*txfm_params).tx_size_search_method as i32,
        );
        if init_depth == MAX_TX_DEPTH
            && !(*cpi).oxcf.txfm_cfg.enable_tx64
            && txsize_sqr_up_map[start_tx as usize] as i32 == TX_64X64 as i32
        {
            start_tx = sub_tx_size_map[start_tx as usize] as i32;
        }
    } else {
        let chosen_tx_size: TX_SIZE =
            tx_size_from_tx_mode(bs, (*txfm_params).tx_mode_search_type) as TX_SIZE;
        start_tx = chosen_tx_size as i32;
        init_depth = MAX_TX_DEPTH;
    }
    let mut best_txk_type_map: [u8; 1024] = [0; 1024];
    let mut best_tx_size: TX_SIZE = max_rect_tx_size;
    let mut best_rd: i64 = i64::MAX as i64;
    let num_blks: i32 = bsize_to_num_blk(bs) as i32;
    (*x).rd_model = FULL_TXFM_RD as i32 as TXFM_RD_MODEL;
    let mut rd: [i64; 3] = [i64::MAX, i64::MAX, i64::MAX];
    let mut tx_size: i32 = start_tx;
    let mut depth: i32 = init_depth;
    while depth <= MAX_TX_DEPTH {
        if !(!(*cpi).oxcf.txfm_cfg.enable_tx64
            && txsize_sqr_up_map[tx_size as usize] as i32 == TX_64X64 as i32
            || !(*cpi).oxcf.txfm_cfg.enable_rect_tx
                && tx_size_wide[tx_size as usize] != tx_size_high[tx_size as usize])
        {
            if (*txfm_params).nn_prune_depths_for_intra_tx as i32 == TX_PRUNE_SPLIT as i32 {
                break;
            }
            (*txfm_params).enable_nn_prune_intra_tx_depths =
                (*cpi).sf.tx_sf.prune_intra_tx_depths_using_nn as i32 != 0 && tx_size == start_tx;
            let mut this_rd_stats: RD_STATS = RD_STATS {
                rate: 0,
                zero_rate: 0,
                dist: 0,
                rdcost: 0,
                sse: 0,
                skip_txfm: 0,
            };
            let rd_thresh: i64 =
                if (*cpi).sf.tx_sf.use_rd_based_breakout_for_intra_tx_search as i32 != 0 {
                    if ref_best_rd < best_rd {
                        ref_best_rd
                    } else {
                        best_rd
                    }
                } else {
                    ref_best_rd
                };
            rd[depth as usize] = uniform_txfm_yrd(
                cpi,
                x,
                &raw mut this_rd_stats,
                rd_thresh,
                bs,
                tx_size as TX_SIZE,
                FTXS_NONE as i32 as FAST_TX_SEARCH_MODE,
            );
            if rd[depth as usize] < best_rd {
                memcpy(
                    best_txk_type_map.as_mut_ptr() as *mut core::ffi::c_void,
                    (*xd).tx_type_map as *const core::ffi::c_void,
                    (num_blks as usize).wrapping_mul(::core::mem::size_of::<u8>() as usize),
                );
                best_tx_size = tx_size as TX_SIZE;
                best_rd = rd[depth as usize];
                *rd_stats = this_rd_stats;
            }
            if tx_size == TX_4X4 as i32 {
                break;
            }
            if depth > init_depth && depth != MAX_TX_DEPTH && (*x).source_variance < 256 as u32 {
                if rd[(depth - 1) as usize] != i64::MAX as i64
                    && rd[depth as usize] > rd[(depth - 1) as usize]
                {
                    break;
                }
            }
        }
        depth += 1;
        tx_size = sub_tx_size_map[tx_size as usize] as i32;
    }
    if (*rd_stats).rate != i32::MAX {
        (*mbmi).tx_size = best_tx_size;
        memcpy(
            (*xd).tx_type_map as *mut core::ffi::c_void,
            best_txk_type_map.as_mut_ptr() as *const core::ffi::c_void,
            (num_blks as usize).wrapping_mul(::core::mem::size_of::<u8>() as usize),
        );
    }
    (*txfm_params).enable_nn_prune_intra_tx_depths = 0 != 0;
    (*txfm_params).nn_prune_depths_for_intra_tx = TX_PRUNE_NONE as i32 as TX_PRUNE_TYPE;
}
#[inline]
unsafe extern "C-unwind" fn block_rd_txfm(
    plane: i32,
    block: i32,
    blk_row: i32,
    blk_col: i32,
    plane_bsize: BLOCK_SIZE,
    tx_size: TX_SIZE,
    arg: *mut core::ffi::c_void,
) {
    let args: *mut rdcost_block_args = arg as *mut rdcost_block_args;
    if (*args).exit_early != 0 {
        (*args).incomplete_exit = 1;
        return;
    }
    let x: *mut MACROBLOCK = (*args).x;
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let is_inter: i32 = is_inter_block(*((*xd).mi).offset(0)) as i32;
    let cpi: *const AV1_COMP = (*args).cpi;
    let a: *mut ENTROPY_CONTEXT = ((*args).t_above).as_mut_ptr().offset(blk_col as isize);
    let l: *mut ENTROPY_CONTEXT = ((*args).t_left).as_mut_ptr().offset(blk_row as isize);
    let cm: *const AV1_COMMON = &(*cpi).common;
    let mut this_rd_stats: RD_STATS = RD_STATS {
        rate: 0,
        zero_rate: 0,
        dist: 0,
        rdcost: 0,
        sse: 0,
        skip_txfm: 0,
    };
    av1_init_rd_stats(&raw mut this_rd_stats);
    if is_inter == 0 {
        av1_predict_intra_block_facade(cm, xd, plane, blk_col, blk_row, tx_size);
        av1_subtract_txb(
            x,
            plane,
            plane_bsize,
            blk_col,
            blk_row,
            tx_size,
            DCT_DCT as i32 as TX_TYPE,
            0 != 0,
        );
        let txfm_params: *const TxfmSearchParams = &raw mut (*x).txfm_search_params;
        if (*txfm_params).enable_nn_prune_intra_tx_depths {
            ml_predict_intra_tx_depth_prune(x, blk_row, blk_col, plane_bsize, tx_size);
            if (*txfm_params).nn_prune_depths_for_intra_tx as i32 == TX_PRUNE_LARGEST as i32 {
                av1_invalid_rd_stats(&raw mut (*args).rd_stats);
                (*args).exit_early = 1;
                return;
            }
        }
    }
    let mut txb_ctx: TXB_CTX = txb_ctx {
        txb_skip_ctx: 0,
        dc_sign_ctx: 0,
    };
    get_txb_ctx(plane_bsize, tx_size, plane, a, l, &raw mut txb_ctx);
    search_tx_type(
        cpi,
        x,
        plane,
        block,
        blk_row,
        blk_col,
        plane_bsize,
        tx_size,
        &raw mut txb_ctx,
        (*args).ftxs_mode,
        (*args).best_rd - (*args).current_rd,
        &raw mut this_rd_stats,
    );
    if plane == AOM_PLANE_Y && (*xd).cfl.store_y != 0 {
        if cfg!(debug_assertions) as i32 != 0
            && !(is_inter == 0 || (plane_bsize as i32) < BLOCK_8X8 as i32)
        {
            crate::platform::ferrisma_assert_fail(
                b"!is_inter || plane_bsize < BLOCK_8X8\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/tx_search.c\0" as *const u8 as *const core::ffi::c_char,
                3113 as u32,
                (::core::mem::transmute::<[u8; 14], [core::ffi::c_char; 14]>(*b"block_rd_txfm\0"))
                    .as_ptr(),
            );
        } else {
        };
        cfl_store_tx(xd, blk_row, blk_col, tx_size, plane_bsize);
    }
    av1_set_txb_context(x, plane, block, tx_size, a, l);
    let mut rd: i64 = 0;
    if is_inter != 0 {
        let no_skip_txfm_rd: i64 =
            (this_rd_stats.rate as i64 * (*x).rdmult as i64 + (1 << 9 >> 1) as i64 >> 9)
                + this_rd_stats.dist * (1 << RDDIV_BITS) as i64;
        let skip_txfm_rd: i64 = (0 as i64 * (*x).rdmult as i64 + (1 << 9 >> 1) as i64 >> 9)
            + this_rd_stats.sse * (1 << RDDIV_BITS) as i64;
        rd = if no_skip_txfm_rd < skip_txfm_rd {
            no_skip_txfm_rd
        } else {
            skip_txfm_rd
        };
        this_rd_stats.skip_txfm = (this_rd_stats.skip_txfm as i32
            & (*((*x).plane[plane as usize].eobs).offset(block as isize) == 0) as i32)
            as u8;
    } else {
        rd = (this_rd_stats.rate as i64 * (*x).rdmult as i64 + (1 << 9 >> 1) as i64 >> 9)
            + this_rd_stats.dist * (1 << RDDIV_BITS) as i64;
        this_rd_stats.skip_txfm = 0 as u8;
    }
    av1_merge_rd_stats(&raw mut (*args).rd_stats, &raw mut this_rd_stats);
    (*args).current_rd += rd;
    if (*args).current_rd > (*args).best_rd {
        (*args).exit_early = 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_estimate_txfm_yrd")]
pub unsafe extern "C-unwind" fn av1_estimate_txfm_yrd(
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    rd_stats: *mut RD_STATS,
    ref_best_rd: i64,
    bs: BLOCK_SIZE,
    tx_size: TX_SIZE,
) -> i64 {
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let mbmi: *mut MB_MODE_INFO = *((*xd).mi).offset(0);
    let txfm_params: *const TxfmSearchParams = &raw mut (*x).txfm_search_params;
    let mode_costs: *const ModeCosts = &raw mut (*x).mode_costs;
    let is_inter: i32 = is_inter_block(mbmi) as i32;
    let tx_select: i32 = ((*txfm_params).tx_mode_search_type as i32 == TX_MODE_SELECT as i32
        && block_signals_txsize((*mbmi).bsize) != 0) as i32;
    let mut tx_size_rate: i32 = 0;
    if tx_select != 0 {
        let ctx: i32 = txfm_partition_context(
            (*xd).above_txfm_context,
            (*xd).left_txfm_context,
            (*mbmi).bsize,
            tx_size,
        ) as i32;
        tx_size_rate = (*mode_costs).txfm_partition_cost[ctx as usize][0];
    }
    let skip_ctx: i32 = av1_get_skip_txfm_context(xd) as i32;
    let no_skip_txfm_rate: i32 = (*mode_costs).skip_txfm_cost[skip_ctx as usize][0];
    let skip_txfm_rate: i32 = (*mode_costs).skip_txfm_cost[skip_ctx as usize][1];
    let skip_txfm_rd: i64 = (skip_txfm_rate as i64 * (*x).rdmult as i64 + (1 << 9 >> 1) as i64
        >> 9)
        + (0 * (1 << RDDIV_BITS)) as i64;
    let no_this_rd: i64 = ((no_skip_txfm_rate + tx_size_rate) as i64 * (*x).rdmult as i64
        + (1 << 9 >> 1) as i64
        >> 9)
        + (0 * (1 << RDDIV_BITS)) as i64;
    (*mbmi).tx_size = tx_size;
    let txw_unit: u8 = tx_size_wide_unit[tx_size as usize] as u8;
    let txh_unit: u8 = tx_size_high_unit[tx_size as usize] as u8;
    let step: i32 = txw_unit as i32 * txh_unit as i32;
    let max_blocks_wide: i32 = max_block_wide(xd, bs, 0) as i32;
    let max_blocks_high: i32 = max_block_high(xd, bs, 0) as i32;
    let mut args: rdcost_block_args = rdcost_block_args {
        cpi: 0 as *const AV1_COMP,
        x: 0 as *mut MACROBLOCK,
        t_above: [0; 32],
        t_left: [0; 32],
        rd_stats: RD_STATS {
            rate: 0,
            zero_rate: 0,
            dist: 0,
            rdcost: 0,
            sse: 0,
            skip_txfm: 0,
        },
        current_rd: 0,
        best_rd: 0,
        exit_early: 0,
        incomplete_exit: 0,
        ftxs_mode: 0,
        skip_trellis: 0,
    };
    memset(
        &raw mut args as *mut rdcost_block_args as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<rdcost_block_args>() as usize,
    );
    args.x = x;
    args.cpi = cpi;
    args.best_rd = ref_best_rd;
    args.current_rd = if no_this_rd < skip_txfm_rd {
        no_this_rd
    } else {
        skip_txfm_rd
    };
    av1_init_rd_stats(&raw mut args.rd_stats);
    av1_get_entropy_contexts(
        bs,
        &raw mut *((*xd).plane).as_mut_ptr().offset(0),
        (args.t_above).as_mut_ptr(),
        (args.t_left).as_mut_ptr(),
    );
    let mut i: i32 = 0;
    let mut blk_row: i32 = 0;
    while blk_row < max_blocks_high && args.incomplete_exit == 0 {
        let mut blk_col: i32 = 0;
        while blk_col < max_blocks_wide {
            let mut this_rd_stats: RD_STATS = RD_STATS {
                rate: 0,
                zero_rate: 0,
                dist: 0,
                rdcost: 0,
                sse: 0,
                skip_txfm: 0,
            };
            av1_init_rd_stats(&raw mut this_rd_stats);
            if args.exit_early != 0 {
                args.incomplete_exit = 1;
                break;
            } else {
                let a: *mut ENTROPY_CONTEXT = (args.t_above).as_mut_ptr().offset(blk_col as isize);
                let l: *mut ENTROPY_CONTEXT = (args.t_left).as_mut_ptr().offset(blk_row as isize);
                let mut txb_ctx: TXB_CTX = txb_ctx {
                    txb_skip_ctx: 0,
                    dc_sign_ctx: 0,
                };
                get_txb_ctx(bs, tx_size, 0, a, l, &raw mut txb_ctx);
                let mut txfm_param: TxfmParam = txfm_param {
                    tx_type: 0,
                    tx_size: 0,
                    lossless: 0,
                    bd: 0,
                    is_hbd: 0,
                    tx_set_type: 0,
                    eob: 0,
                };
                let mut quant_param: QUANT_PARAM = QUANT_PARAM {
                    log_scale: 0,
                    tx_size: 0,
                    qmatrix: 0 as *const qm_val_t,
                    iqmatrix: 0 as *const qm_val_t,
                    use_quant_b_adapt: 0,
                    use_optimize_b: 0,
                    xform_quant_idx: 0,
                };
                av1_setup_xform(
                    &(*cpi).common,
                    x,
                    tx_size,
                    DCT_DCT as i32 as TX_TYPE,
                    &raw mut txfm_param,
                );
                av1_setup_quant(
                    tx_size,
                    0,
                    AV1_XFORM_QUANT_B as i32,
                    0,
                    &raw mut quant_param,
                );
                av1_subtract_txb(
                    x,
                    PLANE_TYPE_Y as i32,
                    bs,
                    blk_col,
                    blk_row,
                    tx_size,
                    DCT_DCT as i32 as TX_TYPE,
                    (*cpi).do_border_pad,
                );
                av1_xform(x, 0, i, blk_row, blk_col, bs, &raw mut txfm_param);
                av1_quant(x, 0, i, &raw mut txfm_param, &raw mut quant_param);
                this_rd_stats.rate =
                    cost_coeffs(x, 0, i, tx_size, txfm_param.tx_type, &raw mut txb_ctx, 0);
                let scan_order: *const SCAN_ORDER =
                    get_scan(txfm_param.tx_size, txfm_param.tx_type) as *const SCAN_ORDER;
                dist_block_tx_domain(
                    x,
                    0,
                    i,
                    tx_size,
                    quant_param.qmatrix,
                    (*scan_order).scan,
                    &raw mut this_rd_stats.dist,
                    &raw mut this_rd_stats.sse,
                );
                let no_skip_txfm_rd: i64 =
                    (this_rd_stats.rate as i64 * (*x).rdmult as i64 + (1 << 9 >> 1) as i64 >> 9)
                        + this_rd_stats.dist * (1 << RDDIV_BITS) as i64;
                let skip_rd: i64 = (0 as i64 * (*x).rdmult as i64 + (1 << 9 >> 1) as i64 >> 9)
                    + this_rd_stats.sse * (1 << RDDIV_BITS) as i64;
                this_rd_stats.skip_txfm = (this_rd_stats.skip_txfm as i32
                    & (*((*x).plane[0].eobs).offset(i as isize) == 0) as i32)
                    as u8;
                av1_merge_rd_stats(&raw mut args.rd_stats, &raw mut this_rd_stats);
                args.current_rd += if no_skip_txfm_rd < skip_rd {
                    no_skip_txfm_rd
                } else {
                    skip_rd
                };
                if args.current_rd > ref_best_rd {
                    args.exit_early = 1;
                    break;
                } else {
                    av1_set_txb_context(x, 0, i, tx_size, a, l);
                    i += step;
                    blk_col += txw_unit as i32;
                }
            }
        }
        blk_row += txh_unit as i32;
    }
    if args.incomplete_exit != 0 {
        av1_invalid_rd_stats(&raw mut args.rd_stats);
    }
    *rd_stats = args.rd_stats;
    if (*rd_stats).rate == i32::MAX {
        return i64::MAX as i64;
    }
    let mut rd: i64 = 0;
    if (*rd_stats).skip_txfm as i32 != 0 && is_inter != 0 {
        rd = (skip_txfm_rate as i64 * (*x).rdmult as i64 + (1 << 9 >> 1) as i64 >> 9)
            + (*rd_stats).sse * (1 << RDDIV_BITS) as i64;
    } else {
        rd = (((*rd_stats).rate + no_skip_txfm_rate + tx_size_rate) as i64 * (*x).rdmult as i64
            + (1 << 9 >> 1) as i64
            >> 9)
            + (*rd_stats).dist * (1 << RDDIV_BITS) as i64;
        (*rd_stats).rate += tx_size_rate;
    }
    if is_inter != 0
        && (*rd_stats).skip_txfm == 0
        && (*xd).lossless[(*mbmi).segment_id() as usize] == 0
    {
        let temp_skip_txfm_rd: i64 =
            (skip_txfm_rate as i64 * (*x).rdmult as i64 + (1 << 9 >> 1) as i64 >> 9)
                + (*rd_stats).sse * (1 << RDDIV_BITS) as i64;
        if temp_skip_txfm_rd <= rd {
            rd = temp_skip_txfm_rd;
            (*rd_stats).rate = 0;
            (*rd_stats).dist = (*rd_stats).sse;
            (*rd_stats).skip_txfm = 1 as u8;
        }
    }
    return rd;
}
#[inline]
unsafe extern "C-unwind" fn tx_block_yrd(
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    blk_row: i32,
    blk_col: i32,
    mut block: i32,
    tx_size: TX_SIZE,
    plane_bsize: BLOCK_SIZE,
    depth: i32,
    above_ctx: *mut ENTROPY_CONTEXT,
    left_ctx: *mut ENTROPY_CONTEXT,
    tx_above: *mut TXFM_CONTEXT,
    tx_left: *mut TXFM_CONTEXT,
    ref_best_rd: i64,
    rd_stats: *mut RD_STATS,
    ftxs_mode: FAST_TX_SEARCH_MODE,
) {
    if cfg!(debug_assertions) as i32 != 0 && !((tx_size as i32) < TX_SIZES_ALL as i32) {
        crate::platform::ferrisma_assert_fail(
            b"tx_size < TX_SIZES_ALL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/tx_search.c\0" as *const u8 as *const core::ffi::c_char,
            3279 as u32,
            (::core::mem::transmute::<[u8; 13], [core::ffi::c_char; 13]>(*b"tx_block_yrd\0"))
                .as_ptr(),
        );
    } else {
    };
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let mbmi: *mut MB_MODE_INFO = *((*xd).mi).offset(0);
    if cfg!(debug_assertions) as i32 != 0 && is_inter_block(mbmi) == 0 {
        crate::platform::ferrisma_assert_fail(
            b"is_inter_block(mbmi)\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/tx_search.c\0" as *const u8 as *const core::ffi::c_char,
            3282 as u32,
            (::core::mem::transmute::<[u8; 13], [core::ffi::c_char; 13]>(*b"tx_block_yrd\0"))
                .as_ptr(),
        );
    } else {
    };
    let max_blocks_high: i32 = max_block_high(xd, plane_bsize, 0) as i32;
    let max_blocks_wide: i32 = max_block_wide(xd, plane_bsize, 0) as i32;
    if blk_row >= max_blocks_high || blk_col >= max_blocks_wide {
        return;
    }
    let plane_tx_size: TX_SIZE =
        (*mbmi).inter_tx_size[av1_get_txb_size_index(plane_bsize, blk_row, blk_col) as usize];
    let ctx: i32 = txfm_partition_context(
        tx_above.offset(blk_col as isize),
        tx_left.offset(blk_row as isize),
        (*mbmi).bsize,
        tx_size,
    ) as i32;
    av1_init_rd_stats(rd_stats);
    if tx_size as i32 == plane_tx_size as i32 {
        let ta: *mut ENTROPY_CONTEXT = above_ctx.offset(blk_col as isize);
        let tl: *mut ENTROPY_CONTEXT = left_ctx.offset(blk_row as isize);
        let txs_ctx: TX_SIZE = get_txsize_entropy_ctx(tx_size) as TX_SIZE;
        let mut txb_ctx: TXB_CTX = txb_ctx {
            txb_skip_ctx: 0,
            dc_sign_ctx: 0,
        };
        get_txb_ctx(plane_bsize, tx_size, 0, ta, tl, &raw mut txb_ctx);
        let zero_blk_rate: i32 = (*x).coeff_costs.coeff_costs[txs_ctx as usize]
            [get_plane_type(0) as usize]
            .txb_skip_cost[txb_ctx.txb_skip_ctx as usize][1];
        (*rd_stats).zero_rate = zero_blk_rate;
        tx_type_rd(
            cpi,
            x,
            tx_size,
            blk_row,
            blk_col,
            block,
            plane_bsize as i32,
            &raw mut txb_ctx,
            rd_stats,
            ftxs_mode,
            ref_best_rd,
        );
        if ((*rd_stats).rate as i64 * (*x).rdmult as i64 + (1 << 9 >> 1) as i64 >> 9)
            + (*rd_stats).dist * (1 << RDDIV_BITS) as i64
            >= (zero_blk_rate as i64 * (*x).rdmult as i64 + (1 << 9 >> 1) as i64 >> 9)
                + (*rd_stats).sse * (1 << RDDIV_BITS) as i64
            || (*rd_stats).skip_txfm as i32 == 1
        {
            (*rd_stats).rate = zero_blk_rate;
            (*rd_stats).dist = (*rd_stats).sse;
            (*rd_stats).skip_txfm = 1 as u8;
            *((*x).plane[0].eobs).offset(block as isize) = 0 as u16;
            *((*x).plane[0].txb_entropy_ctx).offset(block as isize) = 0 as u8;
            update_txk_array(xd, blk_row, blk_col, tx_size, DCT_DCT as i32 as TX_TYPE);
        } else {
            (*rd_stats).skip_txfm = 0 as u8;
        }
        if tx_size as i32 > TX_4X4 as i32 && depth < MAX_VARTX_DEPTH {
            (*rd_stats).rate += (*x).mode_costs.txfm_partition_cost[ctx as usize][0];
        }
        av1_set_txb_context(x, 0, block, tx_size, ta, tl);
        txfm_partition_update(
            tx_above.offset(blk_col as isize),
            tx_left.offset(blk_row as isize),
            tx_size,
            tx_size,
        );
    } else {
        let sub_txs: TX_SIZE = sub_tx_size_map[tx_size as usize];
        let txb_width: i32 = tx_size_wide_unit[sub_txs as usize];
        let txb_height: i32 = tx_size_high_unit[sub_txs as usize];
        let step: i32 = txb_height * txb_width;
        let row_end: i32 = if tx_size_high_unit[tx_size as usize] < max_blocks_high - blk_row {
            tx_size_high_unit[tx_size as usize]
        } else {
            max_blocks_high - blk_row
        };
        let col_end: i32 = if tx_size_wide_unit[tx_size as usize] < max_blocks_wide - blk_col {
            tx_size_wide_unit[tx_size as usize]
        } else {
            max_blocks_wide - blk_col
        };
        let mut pn_rd_stats: RD_STATS = RD_STATS {
            rate: 0,
            zero_rate: 0,
            dist: 0,
            rdcost: 0,
            sse: 0,
            skip_txfm: 0,
        };
        let mut this_rd: i64 = 0 as i64;
        if cfg!(debug_assertions) as i32 != 0 && !(txb_width > 0 && txb_height > 0) {
            crate::platform::ferrisma_assert_fail(
                b"txb_width > 0 && txb_height > 0\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/tx_search.c\0" as *const u8 as *const core::ffi::c_char,
                3335 as u32,
                (::core::mem::transmute::<[u8; 13], [core::ffi::c_char; 13]>(*b"tx_block_yrd\0"))
                    .as_ptr(),
            );
        } else {
        };
        let mut row: i32 = 0;
        while row < row_end {
            let offsetr: i32 = blk_row + row;
            let mut col: i32 = 0;
            while col < col_end {
                let offsetc: i32 = blk_col + col;
                av1_init_rd_stats(&raw mut pn_rd_stats);
                tx_block_yrd(
                    cpi,
                    x,
                    offsetr,
                    offsetc,
                    block,
                    sub_txs,
                    plane_bsize,
                    depth + 1,
                    above_ctx,
                    left_ctx,
                    tx_above,
                    tx_left,
                    ref_best_rd - this_rd,
                    &raw mut pn_rd_stats,
                    ftxs_mode,
                );
                if pn_rd_stats.rate == i32::MAX {
                    av1_invalid_rd_stats(rd_stats);
                    return;
                }
                av1_merge_rd_stats(rd_stats, &raw mut pn_rd_stats);
                this_rd += (pn_rd_stats.rate as i64 * (*x).rdmult as i64 + (1 << 9 >> 1) as i64
                    >> 9)
                    + pn_rd_stats.dist * (1 << RDDIV_BITS) as i64;
                block += step;
                col += txb_width;
            }
            row += txb_height;
        }
        if tx_size as i32 > TX_4X4 as i32 && depth < MAX_VARTX_DEPTH {
            (*rd_stats).rate += (*x).mode_costs.txfm_partition_cost[ctx as usize][1];
        }
    };
}
unsafe extern "C-unwind" fn inter_block_yrd(
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    rd_stats: *mut RD_STATS,
    bsize: BLOCK_SIZE,
    ref_best_rd: i64,
    ftxs_mode: FAST_TX_SEARCH_MODE,
) -> i32 {
    if ref_best_rd < 0 as i64 {
        av1_invalid_rd_stats(rd_stats);
        return 0;
    }
    av1_init_rd_stats(rd_stats);
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let txfm_params: *const TxfmSearchParams = &raw mut (*x).txfm_search_params;
    let pd: *const macroblockd_plane =
        &raw mut *((*xd).plane).as_mut_ptr().offset(0) as *mut macroblockd_plane;
    let mi_width: i32 = mi_size_wide[bsize as usize] as i32;
    let mi_height: i32 = mi_size_high[bsize as usize] as i32;
    let max_tx_size: TX_SIZE = get_vartx_max_txsize(xd, bsize, 0) as TX_SIZE;
    let bh: i32 = tx_size_high_unit[max_tx_size as usize];
    let bw: i32 = tx_size_wide_unit[max_tx_size as usize];
    let step: i32 = bw * bh;
    let init_depth: i32 = get_search_init_depth(
        mi_width,
        mi_height,
        1,
        &(*cpi).sf,
        (*txfm_params).tx_size_search_method as i32,
    ) as i32;
    let mut ctxa: [ENTROPY_CONTEXT; 32] = [0; 32];
    let mut ctxl: [ENTROPY_CONTEXT; 32] = [0; 32];
    let mut tx_above: [TXFM_CONTEXT; 32] = [0; 32];
    let mut tx_left: [TXFM_CONTEXT; 32] = [0; 32];
    av1_get_entropy_contexts(bsize, pd, ctxa.as_mut_ptr(), ctxl.as_mut_ptr());
    memcpy(
        tx_above.as_mut_ptr() as *mut core::ffi::c_void,
        (*xd).above_txfm_context as *const core::ffi::c_void,
        (::core::mem::size_of::<TXFM_CONTEXT>() as usize).wrapping_mul(mi_width as usize),
    );
    memcpy(
        tx_left.as_mut_ptr() as *mut core::ffi::c_void,
        (*xd).left_txfm_context as *const core::ffi::c_void,
        (::core::mem::size_of::<TXFM_CONTEXT>() as usize).wrapping_mul(mi_height as usize),
    );
    let mut this_rd: i64 = 0 as i64;
    let mut idy: i32 = 0;
    let mut block: i32 = 0;
    while idy < mi_height {
        let mut idx: i32 = 0;
        while idx < mi_width {
            let mut pn_rd_stats: RD_STATS = RD_STATS {
                rate: 0,
                zero_rate: 0,
                dist: 0,
                rdcost: 0,
                sse: 0,
                skip_txfm: 0,
            };
            av1_init_rd_stats(&raw mut pn_rd_stats);
            tx_block_yrd(
                cpi,
                x,
                idy,
                idx,
                block,
                max_tx_size,
                bsize,
                init_depth,
                ctxa.as_mut_ptr(),
                ctxl.as_mut_ptr(),
                tx_above.as_mut_ptr(),
                tx_left.as_mut_ptr(),
                ref_best_rd - this_rd,
                &raw mut pn_rd_stats,
                ftxs_mode,
            );
            if pn_rd_stats.rate == i32::MAX {
                av1_invalid_rd_stats(rd_stats);
                return 0;
            }
            av1_merge_rd_stats(rd_stats, &raw mut pn_rd_stats);
            this_rd += if ((pn_rd_stats.rate as i64 * (*x).rdmult as i64 + (1 << 9 >> 1) as i64
                >> 9)
                + pn_rd_stats.dist * (1 << 7) as i64)
                < (pn_rd_stats.zero_rate as i64 * (*x).rdmult as i64 + (1 << 9 >> 1) as i64 >> 9)
                    + pn_rd_stats.sse * (1 << 7) as i64
            {
                (pn_rd_stats.rate as i64 * (*x).rdmult as i64 + (1 << 9 >> 1) as i64 >> 9)
                    + pn_rd_stats.dist * (1 << 7) as i64
            } else {
                (pn_rd_stats.zero_rate as i64 * (*x).rdmult as i64 + (1 << 9 >> 1) as i64 >> 9)
                    + pn_rd_stats.sse * (1 << 7) as i64
            };
            block += step;
            idx += bw;
        }
        idy += bh;
    }
    let skip_ctx: i32 = av1_get_skip_txfm_context(xd) as i32;
    let no_skip_txfm_rate: i32 = (*x).mode_costs.skip_txfm_cost[skip_ctx as usize][0];
    let skip_txfm_rate: i32 = (*x).mode_costs.skip_txfm_cost[skip_ctx as usize][1];
    let skip_txfm_rd: i64 = (skip_txfm_rate as i64 * (*x).rdmult as i64 + (1 << 9 >> 1) as i64
        >> 9)
        + (*rd_stats).sse * (1 << RDDIV_BITS) as i64;
    this_rd = (((*rd_stats).rate + no_skip_txfm_rate) as i64 * (*x).rdmult as i64
        + (1 << 9 >> 1) as i64
        >> 9)
        + (*rd_stats).dist * (1 << RDDIV_BITS) as i64;
    if skip_txfm_rd < this_rd {
        this_rd = skip_txfm_rd;
        (*rd_stats).rate = 0;
        (*rd_stats).dist = (*rd_stats).sse;
        (*rd_stats).skip_txfm = 1 as u8;
    }
    let is_cost_valid: i32 = (this_rd > ref_best_rd) as i32;
    if is_cost_valid == 0 {
        av1_invalid_rd_stats(rd_stats);
    }
    return is_cost_valid;
}
unsafe extern "C-unwind" fn select_tx_size_and_type(
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    rd_stats: *mut RD_STATS,
    bsize: BLOCK_SIZE,
    ref_best_rd: i64,
) -> i64 {
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let txfm_params: *const TxfmSearchParams = &raw mut (*x).txfm_search_params;
    if cfg!(debug_assertions) as i32 != 0 && is_inter_block(*((*xd).mi).offset(0)) == 0 {
        crate::platform::ferrisma_assert_fail(
            b"is_inter_block(xd->mi[0])\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/tx_search.c\0" as *const u8 as *const core::ffi::c_char,
            3444 as u32,
            (::core::mem::transmute::<[u8; 24], [core::ffi::c_char; 24]>(
                *b"select_tx_size_and_type\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !((bsize as i32) < BLOCK_SIZES_ALL as i32) {
        crate::platform::ferrisma_assert_fail(
            b"bsize < BLOCK_SIZES_ALL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/tx_search.c\0" as *const u8 as *const core::ffi::c_char,
            3445 as u32,
            (::core::mem::transmute::<[u8; 24], [core::ffi::c_char; 24]>(
                *b"select_tx_size_and_type\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let fast_tx_search: i32 =
        ((*txfm_params).tx_size_search_method as i32 > USE_FULL_RD as i32) as i32;
    let mut rd_thresh: i64 = ref_best_rd;
    if rd_thresh == 0 as i64 {
        av1_invalid_rd_stats(rd_stats);
        return i64::MAX as i64;
    }
    if fast_tx_search != 0 && rd_thresh < i64::MAX as i64 {
        if i64::MAX as i64 - rd_thresh > rd_thresh >> 3 {
            rd_thresh += rd_thresh >> 3;
        }
    }
    if cfg!(debug_assertions) as i32 != 0 && !(rd_thresh > 0 as i64) {
        crate::platform::ferrisma_assert_fail(
            b"rd_thresh > 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/tx_search.c\0" as *const u8 as *const core::ffi::c_char,
            3455 as u32,
            (::core::mem::transmute::<[u8; 24], [core::ffi::c_char; 24]>(
                *b"select_tx_size_and_type\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let ftxs_mode: FAST_TX_SEARCH_MODE = (if fast_tx_search != 0 {
        FTXS_DCT_AND_1D_DCT_ONLY as i32
    } else {
        FTXS_NONE as i32
    }) as FAST_TX_SEARCH_MODE;
    let pd: *const macroblockd_plane =
        &raw mut *((*xd).plane).as_mut_ptr().offset(0) as *mut macroblockd_plane;
    if cfg!(debug_assertions) as i32 != 0 && !((bsize as i32) < BLOCK_SIZES_ALL as i32) {
        crate::platform::ferrisma_assert_fail(
            b"bsize < BLOCK_SIZES_ALL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/tx_search.c\0" as *const u8 as *const core::ffi::c_char,
            3459 as u32,
            (::core::mem::transmute::<[u8; 24], [core::ffi::c_char; 24]>(
                *b"select_tx_size_and_type\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let mi_width: i32 = mi_size_wide[bsize as usize] as i32;
    let mi_height: i32 = mi_size_high[bsize as usize] as i32;
    let mut ctxa: [ENTROPY_CONTEXT; 32] = [0; 32];
    let mut ctxl: [ENTROPY_CONTEXT; 32] = [0; 32];
    let mut tx_above: [TXFM_CONTEXT; 32] = [0; 32];
    let mut tx_left: [TXFM_CONTEXT; 32] = [0; 32];
    av1_get_entropy_contexts(bsize, pd, ctxa.as_mut_ptr(), ctxl.as_mut_ptr());
    memcpy(
        tx_above.as_mut_ptr() as *mut core::ffi::c_void,
        (*xd).above_txfm_context as *const core::ffi::c_void,
        (::core::mem::size_of::<TXFM_CONTEXT>() as usize).wrapping_mul(mi_width as usize),
    );
    memcpy(
        tx_left.as_mut_ptr() as *mut core::ffi::c_void,
        (*xd).left_txfm_context as *const core::ffi::c_void,
        (::core::mem::size_of::<TXFM_CONTEXT>() as usize).wrapping_mul(mi_height as usize),
    );
    let init_depth: i32 = get_search_init_depth(
        mi_width,
        mi_height,
        1,
        &(*cpi).sf,
        (*txfm_params).tx_size_search_method as i32,
    ) as i32;
    let max_tx_size: TX_SIZE = max_txsize_rect_lookup[bsize as usize];
    let bh: i32 = tx_size_high_unit[max_tx_size as usize];
    let bw: i32 = tx_size_wide_unit[max_tx_size as usize];
    let step: i32 = bw * bh;
    let skip_ctx: i32 = av1_get_skip_txfm_context(xd) as i32;
    let no_skip_txfm_cost: i32 = (*x).mode_costs.skip_txfm_cost[skip_ctx as usize][0];
    let skip_txfm_cost: i32 = (*x).mode_costs.skip_txfm_cost[skip_ctx as usize][1];
    let mut skip_txfm_rd: i64 = (skip_txfm_cost as i64 * (*x).rdmult as i64 + (1 << 9 >> 1) as i64
        >> 9)
        + (0 * (1 << RDDIV_BITS)) as i64;
    let mut no_skip_txfm_rd: i64 =
        (no_skip_txfm_cost as i64 * (*x).rdmult as i64 + (1 << 9 >> 1) as i64 >> 9)
            + (0 * (1 << RDDIV_BITS)) as i64;
    let mut block: i32 = 0;
    let mut blk_idx: i32 = 0;
    av1_init_rd_stats(rd_stats);
    let mut idy: i32 = 0;
    while idy < max_block_high(xd, bsize, 0) {
        let mut idx: i32 = 0;
        while idx < max_block_wide(xd, bsize, 0) {
            let best_rd_sofar: i64 = if rd_thresh == i64::MAX as i64 {
                i64::MAX as i64
            } else {
                rd_thresh
                    - (if skip_txfm_rd < no_skip_txfm_rd {
                        skip_txfm_rd
                    } else {
                        no_skip_txfm_rd
                    })
            };
            let mut is_cost_valid: i32 = 1;
            let mut pn_rd_stats: RD_STATS = RD_STATS {
                rate: 0,
                zero_rate: 0,
                dist: 0,
                rdcost: 0,
                sse: 0,
                skip_txfm: 0,
            };
            select_tx_block(
                cpi,
                x,
                idy,
                idx,
                block,
                max_tx_size,
                init_depth,
                bsize,
                ctxa.as_mut_ptr(),
                ctxl.as_mut_ptr(),
                tx_above.as_mut_ptr(),
                tx_left.as_mut_ptr(),
                &raw mut pn_rd_stats,
                i64::MAX as i64,
                best_rd_sofar,
                &raw mut is_cost_valid,
                ftxs_mode,
                blk_idx,
            );
            blk_idx += 1;
            if is_cost_valid == 0 || pn_rd_stats.rate == i32::MAX {
                av1_invalid_rd_stats(rd_stats);
                return i64::MAX as i64;
            }
            av1_merge_rd_stats(rd_stats, &raw mut pn_rd_stats);
            skip_txfm_rd = (skip_txfm_cost as i64 * (*x).rdmult as i64 + (1 << 9 >> 1) as i64 >> 9)
                + (*rd_stats).sse * (1 << RDDIV_BITS) as i64;
            no_skip_txfm_rd = (((*rd_stats).rate + no_skip_txfm_cost) as i64 * (*x).rdmult as i64
                + (1 << 9 >> 1) as i64
                >> 9)
                + (*rd_stats).dist * (1 << RDDIV_BITS) as i64;
            block += step;
            idx += bw;
        }
        idy += bh;
    }
    if (*rd_stats).rate == i32::MAX {
        return i64::MAX as i64;
    }
    (*rd_stats).skip_txfm = (skip_txfm_rd <= no_skip_txfm_rd) as i32 as u8;
    if fast_tx_search != 0 && (*cpi).sf.tx_sf.refine_fast_tx_search_results != 0 {
        if inter_block_yrd(
            cpi,
            x,
            rd_stats,
            bsize,
            ref_best_rd,
            FTXS_NONE as i32 as FAST_TX_SEARCH_MODE,
        ) == 0
        {
            return i64::MAX as i64;
        }
    }
    let mut final_rd: i64 = 0;
    if (*rd_stats).skip_txfm != 0 {
        final_rd = (skip_txfm_cost as i64 * (*x).rdmult as i64 + (1 << 9 >> 1) as i64 >> 9)
            + (*rd_stats).sse * (1 << RDDIV_BITS) as i64;
    } else {
        final_rd = (((*rd_stats).rate + no_skip_txfm_cost) as i64 * (*x).rdmult as i64
            + (1 << 9 >> 1) as i64
            >> 9)
            + (*rd_stats).dist * (1 << RDDIV_BITS) as i64;
        if (*xd).lossless[(**((*xd).mi).offset(0)).segment_id() as usize] == 0 {
            final_rd = if final_rd
                < (skip_txfm_cost as i64 * (*x).rdmult as i64 + (1 << 9 >> 1) as i64 >> 9)
                    + (*rd_stats).sse * (1 << 7) as i64
            {
                final_rd
            } else {
                (skip_txfm_cost as i64 * (*x).rdmult as i64 + (1 << 9 >> 1) as i64 >> 9)
                    + (*rd_stats).sse * (1 << 7) as i64
            };
        }
    }
    return final_rd;
}
#[inline]
unsafe extern "C-unwind" fn model_based_tx_search_prune(
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    bsize: BLOCK_SIZE,
    ref_best_rd: i64,
) -> i32 {
    let level: i32 = (*cpi).sf.tx_sf.model_based_prune_tx_search_level;
    if cfg!(debug_assertions) as i32 != 0 && !(level >= 0 && level <= 2) {
        crate::platform::ferrisma_assert_fail(
            b"level >= 0 && level <= 2\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/tx_search.c\0" as *const u8 as *const core::ffi::c_char,
            3542 as u32,
            (::core::mem::transmute::<[u8; 28], [core::ffi::c_char; 28]>(
                *b"model_based_tx_search_prune\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let mut model_rate: i32 = 0;
    let mut model_dist: i64 = 0;
    let mut model_skip: u8 = 0;
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    (model_rd_sb_fn[MODELRD_TYPE_TX_SEARCH_PRUNE as usize]).expect("non-null function pointer")(
        cpi,
        bsize,
        x,
        xd,
        0,
        0,
        &raw mut model_rate,
        &raw mut model_dist,
        &raw mut model_skip,
        0 as *mut i64,
        0 as *mut i32,
        0 as *mut i64,
        0 as *mut i64,
    );
    if model_skip != 0 {
        return 0;
    }
    let model_rd: i64 = (model_rate as i64 * (*x).rdmult as i64 + (1 << 9 >> 1) as i64 >> 9)
        + model_dist * (1 << RDDIV_BITS) as i64;
    static prune_factor_by8: [i32; 2] = [3, 5];
    let factor: i32 = prune_factor_by8[(level - 1) as usize];
    return (model_rd * factor as i64 >> 3 > ref_best_rd) as i32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_pick_recursive_tx_size_type_yrd"
)]
pub unsafe extern "C-unwind" fn av1_pick_recursive_tx_size_type_yrd(
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    rd_stats: *mut RD_STATS,
    bsize: BLOCK_SIZE,
    ref_best_rd: i64,
) {
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let txfm_params: *const TxfmSearchParams = &raw mut (*x).txfm_search_params;
    if cfg!(debug_assertions) as i32 != 0 && is_inter_block(*((*xd).mi).offset(0)) == 0 {
        crate::platform::ferrisma_assert_fail(
            b"is_inter_block(xd->mi[0])\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/tx_search.c\0" as *const u8 as *const core::ffi::c_char,
            3564 as u32,
            (::core::mem::transmute::<[u8; 36], [core::ffi::c_char; 36]>(
                *b"av1_pick_recursive_tx_size_type_yrd\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    av1_invalid_rd_stats(rd_stats);
    if (*cpi).sf.tx_sf.model_based_prune_tx_search_level != 0 && ref_best_rd != i64::MAX as i64 {
        if model_based_tx_search_prune(cpi, x, bsize, ref_best_rd) != 0 {
            return;
        }
    }
    let mut hash: u32 = 0 as u32;
    let mut mb_rd_record: *mut MB_RD_RECORD = 0 as *mut MB_RD_RECORD;
    let mi_row: i32 = (*x).e_mbd.mi_row;
    let mi_col: i32 = (*x).e_mbd.mi_col;
    let within_border: i32 = (mi_row >= (*xd).tile.mi_row_start
        && (mi_row + mi_size_high[bsize as usize] as i32) < (*xd).tile.mi_row_end
        && mi_col >= (*xd).tile.mi_col_start
        && (mi_col + mi_size_wide[bsize as usize] as i32) < (*xd).tile.mi_col_end)
        as i32;
    let is_mb_rd_hash_enabled: i32 =
        (within_border != 0 && (*cpi).sf.rd_sf.use_mb_rd_hash != 0) as i32;
    let n4: i32 = bsize_to_num_blk(bsize) as i32;
    if is_mb_rd_hash_enabled != 0 {
        hash = get_block_residue_hash(x, bsize);
        mb_rd_record = (*x).txfm_search_info.mb_rd_record;
        let match_index: i32 = find_mb_rd_info(mb_rd_record, ref_best_rd, hash) as i32;
        if match_index != -1 {
            let mb_rd_info: *mut MB_RD_INFO = &raw mut *((*mb_rd_record).mb_rd_info)
                .as_mut_ptr()
                .offset(match_index as isize)
                as *mut MB_RD_INFO;
            fetch_mb_rd_info(n4, mb_rd_info, rd_stats, x);
            return;
        }
    }
    let mut dist: i64 = 0;
    if (*txfm_params).skip_txfm_level != 0
        && predict_skip_txfm(
            x,
            bsize,
            &raw mut dist,
            (*cpi).common.features.reduced_tx_set_used as i32,
        ) != 0
    {
        set_skip_txfm(x, rd_stats, bsize, dist);
        if is_mb_rd_hash_enabled != 0 {
            save_mb_rd_info(n4, hash, x, rd_stats, mb_rd_record);
        }
        return;
    }
    let rd: i64 = select_tx_size_and_type(cpi, x, rd_stats, bsize, ref_best_rd) as i64;
    if rd == i64::MAX as i64 {
        if cfg!(debug_assertions) as i32 != 0 && !(ref_best_rd != 9223372036854775807 as i64) {
            crate::platform::ferrisma_assert_fail(
                b"ref_best_rd != INT64_MAX\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/tx_search.c\0" as *const u8 as *const core::ffi::c_char,
                3622 as u32,
                (::core::mem::transmute::<[u8; 36], [core::ffi::c_char; 36]>(
                    *b"av1_pick_recursive_tx_size_type_yrd\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        av1_invalid_rd_stats(rd_stats);
        return;
    }
    if is_mb_rd_hash_enabled != 0 {
        if cfg!(debug_assertions) as i32 != 0 && mb_rd_record.is_null() {
            crate::platform::ferrisma_assert_fail(
                b"mb_rd_record != NULL\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/tx_search.c\0" as *const u8 as *const core::ffi::c_char,
                3629 as u32,
                (::core::mem::transmute::<[u8; 36], [core::ffi::c_char; 36]>(
                    *b"av1_pick_recursive_tx_size_type_yrd\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        save_mb_rd_info(n4, hash, x, rd_stats, mb_rd_record);
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_pick_uniform_tx_size_type_yrd"
)]
pub unsafe extern "C-unwind" fn av1_pick_uniform_tx_size_type_yrd(
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    rd_stats: *mut RD_STATS,
    bs: BLOCK_SIZE,
    ref_best_rd: i64,
) {
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let mbmi: *mut MB_MODE_INFO = *((*xd).mi).offset(0);
    let tx_params: *const TxfmSearchParams = &raw mut (*x).txfm_search_params;
    if cfg!(debug_assertions) as i32 != 0 && !(bs as i32 == (*mbmi).bsize as i32) {
        crate::platform::ferrisma_assert_fail(
            b"bs == mbmi->bsize\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/tx_search.c\0" as *const u8 as *const core::ffi::c_char,
            3640 as u32,
            (::core::mem::transmute::<[u8; 34], [core::ffi::c_char; 34]>(
                *b"av1_pick_uniform_tx_size_type_yrd\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let is_inter: i32 = is_inter_block(mbmi) as i32;
    let mi_row: i32 = (*xd).mi_row;
    let mi_col: i32 = (*xd).mi_col;
    av1_init_rd_stats(rd_stats);
    let mut hash: u32 = 0 as u32;
    let mut mb_rd_record: *mut MB_RD_RECORD = 0 as *mut MB_RD_RECORD;
    let num_blks: i32 = bsize_to_num_blk(bs) as i32;
    if is_inter != 0 && (*cpi).sf.rd_sf.use_mb_rd_hash != 0 {
        let within_border: i32 = (mi_row >= (*xd).tile.mi_row_start
            && (mi_row + mi_size_high[bs as usize] as i32) < (*xd).tile.mi_row_end
            && mi_col >= (*xd).tile.mi_col_start
            && (mi_col + mi_size_wide[bs as usize] as i32) < (*xd).tile.mi_col_end)
            as i32;
        if within_border != 0 {
            hash = get_block_residue_hash(x, bs);
            mb_rd_record = (*x).txfm_search_info.mb_rd_record;
            let match_index: i32 = find_mb_rd_info(mb_rd_record, ref_best_rd, hash) as i32;
            if match_index != -1 {
                let mb_rd_info: *mut MB_RD_INFO = &raw mut *((*mb_rd_record).mb_rd_info)
                    .as_mut_ptr()
                    .offset(match_index as isize)
                    as *mut MB_RD_INFO;
                fetch_mb_rd_info(num_blks, mb_rd_info, rd_stats, x);
                return;
            }
        }
    }
    let mut dist: i64 = 0;
    if (*tx_params).skip_txfm_level != 0
        && is_inter != 0
        && (*xd).lossless[(*mbmi).segment_id() as usize] == 0
        && predict_skip_txfm(
            x,
            bs,
            &raw mut dist,
            (*cpi).common.features.reduced_tx_set_used as i32,
        ) != 0
    {
        set_skip_txfm(x, rd_stats, bs, dist);
        if !mb_rd_record.is_null() {
            save_mb_rd_info(num_blks, hash, x, rd_stats, mb_rd_record);
        }
        return;
    }
    if (*xd).lossless[(*mbmi).segment_id() as usize] != 0 {
        choose_smallest_tx_size(cpi, x, rd_stats, ref_best_rd, bs);
    } else if (*tx_params).tx_size_search_method as i32 == USE_LARGESTALL as i32 {
        choose_largest_tx_size(cpi, x, rd_stats, ref_best_rd, bs);
    } else {
        choose_tx_size_type_from_rd(cpi, x, rd_stats, ref_best_rd, bs);
    }
    if !mb_rd_record.is_null() {
        save_mb_rd_info(num_blks, hash, x, rd_stats, mb_rd_record);
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_txfm_uvrd")]
pub unsafe extern "C-unwind" fn av1_txfm_uvrd(
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    rd_stats: *mut RD_STATS,
    bsize: BLOCK_SIZE,
    ref_best_rd: i64,
) -> i32 {
    av1_init_rd_stats(rd_stats);
    if ref_best_rd < 0 as i64 {
        return 0;
    }
    if !(*x).e_mbd.is_chroma_ref {
        return 1;
    }
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let mbmi: *mut MB_MODE_INFO = *((*xd).mi).offset(0);
    let pd: *mut macroblockd_plane =
        &raw mut *((*xd).plane).as_mut_ptr().offset(AOM_PLANE_U as isize) as *mut macroblockd_plane;
    let is_inter: i32 = is_inter_block(mbmi) as i32;
    let mut this_rd: i64 = 0 as i64;
    let mut skip_txfm_rd: i64 = 0 as i64;
    let plane_bsize: BLOCK_SIZE =
        get_plane_block_size(bsize, (*pd).subsampling_x, (*pd).subsampling_y) as BLOCK_SIZE;
    if is_inter != 0 {
        let mut plane: i32 = 1;
        while plane < MAX_MB_PLANE {
            av1_subtract_plane(x, plane_bsize, plane, (*cpi).do_border_pad);
            plane += 1;
        }
    }
    let uv_tx_size: TX_SIZE = av1_get_tx_size(AOM_PLANE_U, xd) as TX_SIZE;
    let mut is_cost_valid: i32 = 1;
    let mut plane_0: i32 = 1;
    while plane_0 < MAX_MB_PLANE {
        let mut this_rd_stats: RD_STATS = RD_STATS {
            rate: 0,
            zero_rate: 0,
            dist: 0,
            rdcost: 0,
            sse: 0,
            skip_txfm: 0,
        };
        let mut chroma_ref_best_rd: i64 = ref_best_rd;
        if (*cpi).sf.inter_sf.perform_best_rd_based_gating_for_chroma != 0
            && is_inter != 0
            && chroma_ref_best_rd != i64::MAX as i64
        {
            chroma_ref_best_rd = ref_best_rd
                - (if this_rd < skip_txfm_rd {
                    this_rd
                } else {
                    skip_txfm_rd
                });
        }
        av1_txfm_rd_in_plane(
            x,
            cpi,
            &raw mut this_rd_stats,
            chroma_ref_best_rd,
            0 as i64,
            plane_0,
            plane_bsize,
            uv_tx_size,
            FTXS_NONE as i32 as FAST_TX_SEARCH_MODE,
        );
        if this_rd_stats.rate == i32::MAX {
            is_cost_valid = 0;
            break;
        } else {
            av1_merge_rd_stats(rd_stats, &raw mut this_rd_stats);
            this_rd = ((*rd_stats).rate as i64 * (*x).rdmult as i64 + (1 << 9 >> 1) as i64 >> 9)
                + (*rd_stats).dist * (1 << RDDIV_BITS) as i64;
            skip_txfm_rd = (0 as i64 * (*x).rdmult as i64 + (1 << 9 >> 1) as i64 >> 9)
                + (*rd_stats).sse * (1 << RDDIV_BITS) as i64;
            if (if this_rd < skip_txfm_rd {
                this_rd
            } else {
                skip_txfm_rd
            }) > ref_best_rd
            {
                is_cost_valid = 0;
                break;
            } else {
                plane_0 += 1;
            }
        }
    }
    if is_cost_valid == 0 {
        av1_invalid_rd_stats(rd_stats);
    }
    return is_cost_valid;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_txfm_rd_in_plane")]
pub unsafe extern "C-unwind" fn av1_txfm_rd_in_plane(
    x: *mut MACROBLOCK,
    cpi: *const AV1_COMP,
    rd_stats: *mut RD_STATS,
    ref_best_rd: i64,
    current_rd: i64,
    plane: i32,
    plane_bsize: BLOCK_SIZE,
    tx_size: TX_SIZE,
    ftxs_mode: FAST_TX_SEARCH_MODE,
) {
    if cfg!(debug_assertions) as i32 != 0
        && !(!(plane == 0) || (**((*x).e_mbd.mi).offset(0)).tx_size as i32 == tx_size as i32)
    {
        crate::platform::ferrisma_assert_fail(
            b"IMPLIES(plane == 0, x->e_mbd.mi[0]->tx_size == tx_size)\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/tx_search.c\0" as *const u8 as *const core::ffi::c_char,
            3761 as u32,
            (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                *b"av1_txfm_rd_in_plane\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if !(*cpi).oxcf.txfm_cfg.enable_tx64
        && txsize_sqr_up_map[tx_size as usize] as i32 == TX_64X64 as i32
    {
        av1_invalid_rd_stats(rd_stats);
        return;
    }
    if current_rd > ref_best_rd {
        av1_invalid_rd_stats(rd_stats);
        return;
    }
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let pd: *const macroblockd_plane =
        &raw mut *((*xd).plane).as_mut_ptr().offset(plane as isize) as *mut macroblockd_plane;
    let mut args: rdcost_block_args = rdcost_block_args {
        cpi: 0 as *const AV1_COMP,
        x: 0 as *mut MACROBLOCK,
        t_above: [0; 32],
        t_left: [0; 32],
        rd_stats: RD_STATS {
            rate: 0,
            zero_rate: 0,
            dist: 0,
            rdcost: 0,
            sse: 0,
            skip_txfm: 0,
        },
        current_rd: 0,
        best_rd: 0,
        exit_early: 0,
        incomplete_exit: 0,
        ftxs_mode: 0,
        skip_trellis: 0,
    };
    memset(
        &raw mut args as *mut rdcost_block_args as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<rdcost_block_args>() as usize,
    );
    args.x = x;
    args.cpi = cpi;
    args.best_rd = ref_best_rd;
    args.current_rd = current_rd;
    args.ftxs_mode = ftxs_mode;
    args.skip_trellis = 0;
    av1_init_rd_stats(&raw mut args.rd_stats);
    av1_get_entropy_contexts(
        plane_bsize,
        pd,
        (args.t_above).as_mut_ptr(),
        (args.t_left).as_mut_ptr(),
    );
    av1_foreach_transformed_block_in_plane(
        xd,
        plane_bsize,
        plane,
        Some(block_rd_txfm),
        &raw mut args as *mut rdcost_block_args as *mut core::ffi::c_void,
    );
    let mbmi: *mut MB_MODE_INFO = *((*xd).mi).offset(0);
    let is_inter: i32 = is_inter_block(mbmi) as i32;
    let invalid_rd: i32 = if is_inter != 0 {
        args.incomplete_exit
    } else {
        args.exit_early
    };
    if invalid_rd != 0 {
        av1_invalid_rd_stats(rd_stats);
    } else {
        *rd_stats = args.rd_stats;
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_txfm_search")]
pub unsafe extern "C-unwind" fn av1_txfm_search(
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    bsize: BLOCK_SIZE,
    rd_stats: *mut RD_STATS,
    rd_stats_y: *mut RD_STATS,
    rd_stats_uv: *mut RD_STATS,
    mode_rate: i32,
    ref_best_rd: i64,
) -> i32 {
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let txfm_params: *mut TxfmSearchParams = &raw mut (*x).txfm_search_params;
    let skip_ctx: i32 = av1_get_skip_txfm_context(xd) as i32;
    let skip_txfm_cost: [i32; 2] = [
        (*x).mode_costs.skip_txfm_cost[skip_ctx as usize][0],
        (*x).mode_costs.skip_txfm_cost[skip_ctx as usize][1],
    ];
    let min_header_rate: i64 = (mode_rate
        + (if skip_txfm_cost[0] < skip_txfm_cost[1] {
            skip_txfm_cost[0]
        } else {
            skip_txfm_cost[1]
        })) as i64;
    let min_header_rd_possible: i64 = (min_header_rate * (*x).rdmult as i64 + (1 << 9 >> 1) as i64
        >> 9)
        + (0 * (1 << RDDIV_BITS)) as i64;
    if min_header_rd_possible > ref_best_rd {
        av1_invalid_rd_stats(rd_stats_y);
        return 0;
    }
    let cm: *const AV1_COMMON = &(*cpi).common;
    let mbmi: *mut MB_MODE_INFO = *((*xd).mi).offset(0);
    let mode_rd: i64 = (mode_rate as i64 * (*x).rdmult as i64 + (1 << 9 >> 1) as i64 >> 9)
        + (0 * (1 << RDDIV_BITS)) as i64;
    let rd_thresh: i64 = if ref_best_rd == i64::MAX as i64 {
        i64::MAX as i64
    } else {
        ref_best_rd - mode_rd
    };
    av1_init_rd_stats(rd_stats);
    av1_init_rd_stats(rd_stats_y);
    (*rd_stats).rate = mode_rate;
    av1_subtract_plane(x, bsize, PLANE_TYPE_Y as i32, (*cpi).do_border_pad);
    if (*txfm_params).tx_mode_search_type as i32 == TX_MODE_SELECT as i32
        && (*xd).lossless[(*mbmi).segment_id() as usize] == 0
    {
        av1_pick_recursive_tx_size_type_yrd(cpi, x, rd_stats_y, bsize, rd_thresh);
    } else {
        av1_pick_uniform_tx_size_type_yrd(cpi, x, rd_stats_y, bsize, rd_thresh);
        memset(
            ((*mbmi).inter_tx_size).as_mut_ptr() as *mut core::ffi::c_void,
            (*mbmi).tx_size as i32,
            ::core::mem::size_of::<[TX_SIZE; 16]>() as usize,
        );
    }
    if (*rd_stats_y).rate == i32::MAX {
        return 0;
    }
    av1_merge_rd_stats(rd_stats, rd_stats_y);
    let non_skip_txfm_rdcosty: i64 =
        (((*rd_stats).rate + skip_txfm_cost[0]) as i64 * (*x).rdmult as i64 + (1 << 9 >> 1) as i64
            >> 9)
            + (*rd_stats).dist * (1 << RDDIV_BITS) as i64;
    let skip_txfm_rdcosty: i64 =
        ((mode_rate + skip_txfm_cost[1]) as i64 * (*x).rdmult as i64 + (1 << 9 >> 1) as i64 >> 9)
            + (*rd_stats).sse * (1 << RDDIV_BITS) as i64;
    let min_rdcosty: i64 = if non_skip_txfm_rdcosty < skip_txfm_rdcosty {
        non_skip_txfm_rdcosty
    } else {
        skip_txfm_rdcosty
    };
    if min_rdcosty > ref_best_rd {
        return 0;
    }
    av1_init_rd_stats(rd_stats_uv);
    let num_planes: i32 = av1_num_planes(cm) as i32;
    if num_planes > 1 {
        let mut ref_best_chroma_rd: i64 = ref_best_rd;
        if (*cpi).sf.inter_sf.perform_best_rd_based_gating_for_chroma != 0
            && ref_best_chroma_rd != i64::MAX as i64
        {
            ref_best_chroma_rd = ref_best_chroma_rd
                - (if non_skip_txfm_rdcosty < skip_txfm_rdcosty {
                    non_skip_txfm_rdcosty
                } else {
                    skip_txfm_rdcosty
                });
        }
        let is_cost_valid_uv: i32 =
            av1_txfm_uvrd(cpi, x, rd_stats_uv, bsize, ref_best_chroma_rd) as i32;
        if is_cost_valid_uv == 0 {
            return 0;
        }
        if (*cpi).sf.hl_sf.weighted_chroma_distortion != 0 {
            av1_merge_rd_stats_weighted(rd_stats, rd_stats_uv);
        } else {
            av1_merge_rd_stats(rd_stats, rd_stats_uv);
        }
    }
    let mut choose_skip_txfm: i32 = (*rd_stats).skip_txfm as i32;
    if choose_skip_txfm == 0 && (*xd).lossless[(*mbmi).segment_id() as usize] == 0 {
        let rdcost_no_skip_txfm: i64 =
            (((*rd_stats_y).rate + (*rd_stats_uv).rate + skip_txfm_cost[0]) as i64
                * (*x).rdmult as i64
                + (1 << 9 >> 1) as i64
                >> 9)
                + (*rd_stats).dist * (1 << RDDIV_BITS) as i64;
        let rdcost_skip_txfm: i64 =
            (skip_txfm_cost[1] as i64 * (*x).rdmult as i64 + (1 << 9 >> 1) as i64 >> 9)
                + (*rd_stats).sse * (1 << RDDIV_BITS) as i64;
        if rdcost_no_skip_txfm >= rdcost_skip_txfm {
            choose_skip_txfm = 1;
        }
    }
    if choose_skip_txfm != 0 {
        (*rd_stats_y).rate = 0;
        (*rd_stats_uv).rate = 0;
        (*rd_stats).rate = mode_rate + skip_txfm_cost[1];
        (*rd_stats).dist = (*rd_stats).sse;
        (*rd_stats_y).dist = (*rd_stats_y).sse;
        (*rd_stats_uv).dist = (*rd_stats_uv).sse;
        (*mbmi).skip_txfm = 1 as u8;
        if (*rd_stats).skip_txfm != 0 {
            let tmprd: i64 = ((*rd_stats).rate as i64 * (*x).rdmult as i64 + (1 << 9 >> 1) as i64
                >> 9)
                + (*rd_stats).dist * (1 << RDDIV_BITS) as i64;
            if tmprd > ref_best_rd {
                return 0;
            }
        }
    } else {
        (*rd_stats).rate += skip_txfm_cost[0];
        (*mbmi).skip_txfm = 0 as u8;
    }
    return 1;
}
