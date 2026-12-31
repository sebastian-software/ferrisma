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

// Ported from upstream/aom/av1/common/av1_rtcd.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.
#![forbid(unsafe_code)]
#![allow(clippy::type_complexity)]

use std::sync::{LazyLock, OnceLock};

#[cfg(target_arch = "x86_64")]
use crate::aom_ports::x86::x86_simd_caps;
use crate::av1::common::av1_txfm::av1_round_shift_array_c;
use crate::av1::common::cdef::{cdef_copy_rect8_16bit_to_16bit_c, cdef_copy_rect8_8bit_to_16bit_c};
use crate::av1::common::cdef_block::{
    cdef_filter_16_0_c, cdef_filter_16_1_c, cdef_filter_16_2_c, cdef_filter_16_3_c,
    cdef_filter_8_0_c, cdef_filter_8_1_c, cdef_filter_8_2_c, cdef_filter_8_3_c, cdef_find_dir_c,
    cdef_find_dir_dual_c,
};
use crate::av1::common::cfl::{
    cfl_get_luma_subsampling_420_hbd_c, cfl_get_luma_subsampling_420_lbd_c,
    cfl_get_luma_subsampling_422_hbd_c, cfl_get_luma_subsampling_422_lbd_c,
    cfl_get_luma_subsampling_444_hbd_c, cfl_get_luma_subsampling_444_lbd_c,
    cfl_get_predict_hbd_fn_c, cfl_get_predict_lbd_fn_c, cfl_get_subtract_average_fn_c,
};
use crate::av1::common::convolve::{
    av1_highbd_wiener_convolve_add_src_c, av1_wiener_convolve_add_src_c,
};
use crate::av1::common::idct::{av1_highbd_inv_txfm_add_c, av1_inv_txfm_add_c};
use crate::av1::common::reconintra::{
    av1_dr_prediction_z1_c, av1_dr_prediction_z2_c, av1_dr_prediction_z3_c,
    av1_filter_intra_edge_c, av1_filter_intra_predictor_c, av1_highbd_dr_prediction_z1_c,
    av1_highbd_dr_prediction_z2_c, av1_highbd_dr_prediction_z3_c, av1_highbd_filter_intra_edge_c,
    av1_highbd_upsample_intra_edge_c, av1_upsample_intra_edge_c,
};
use crate::av1::common::restoration::{
    av1_apply_selfguided_restoration_c, av1_selfguided_restoration_c,
};
use crate::av1::encoder::av1_fwd_txfm2d::{
    av1_fwd_txfm2d_16x16_c, av1_fwd_txfm2d_16x32_c, av1_fwd_txfm2d_16x4_c, av1_fwd_txfm2d_16x64_c,
    av1_fwd_txfm2d_16x8_c, av1_fwd_txfm2d_32x16_c, av1_fwd_txfm2d_32x32_c, av1_fwd_txfm2d_32x64_c,
    av1_fwd_txfm2d_32x8_c, av1_fwd_txfm2d_4x16_c, av1_fwd_txfm2d_4x4_c, av1_fwd_txfm2d_4x8_c,
    av1_fwd_txfm2d_64x16_c, av1_fwd_txfm2d_64x32_c, av1_fwd_txfm2d_64x64_c, av1_fwd_txfm2d_8x16_c,
    av1_fwd_txfm2d_8x32_c, av1_fwd_txfm2d_8x4_c, av1_fwd_txfm2d_8x8_c,
};
use crate::av1::encoder::av1_quantize::{
    av1_highbd_quantize_fp_c, av1_quantize_fp_32x32_c, av1_quantize_fp_64x64_c, av1_quantize_fp_c,
    av1_quantize_lp_c,
};
use crate::av1::encoder::cnn::av1_cnn_convolve_no_maxpool_padding_valid_c;
use crate::av1::encoder::encodetxb::{av1_get_nz_map_contexts_c, av1_txb_init_levels_c};
use crate::av1::encoder::hybrid_fwd_txfm::{av1_fwht4x4_c, av1_lowbd_fwd_txfm_c};
#[cfg(target_arch = "x86_64")]
use crate::av1::encoder::ml::av1_nn_fast_softmax_16_c;
use crate::av1::encoder::ml::av1_nn_predict_c;
#[cfg(target_arch = "x86_64")]
use crate::av1::encoder::rd::av1_interp_cubic_rate_dist_c;
use crate::av1::encoder::rdopt::{
    av1_block_error_c, av1_block_error_lp_c, av1_get_horver_correlation_full_c,
    av1_highbd_block_error_c,
};
use crate::av1::encoder::types::*;
#[cfg(target_arch = "aarch64")]
use crate::simd::aom_dsp__arm__highbd_intrapred_neon::{
    av1_highbd_dr_prediction_z1_neon, av1_highbd_dr_prediction_z2_neon,
    av1_highbd_dr_prediction_z3_neon,
};
#[cfg(target_arch = "aarch64")]
use crate::simd::aom_dsp__arm__intrapred_neon::{
    av1_dr_prediction_z1_neon, av1_dr_prediction_z2_neon, av1_dr_prediction_z3_neon,
};
#[cfg(target_arch = "x86_64")]
use crate::simd::aom_dsp__x86__intrapred_avx2::{
    av1_dr_prediction_z1_avx2, av1_dr_prediction_z2_avx2, av1_dr_prediction_z3_avx2,
    av1_highbd_dr_prediction_z1_avx2, av1_highbd_dr_prediction_z2_avx2,
    av1_highbd_dr_prediction_z3_avx2,
};
#[cfg(target_arch = "x86_64")]
use crate::simd::aom_dsp__x86__intrapred_sse4::{
    av1_dr_prediction_z1_sse4_1, av1_dr_prediction_z2_sse4_1, av1_dr_prediction_z3_sse4_1,
};
#[cfg(target_arch = "aarch64")]
use crate::simd::aom_ports__aarch64_cpudetect::aom_arm_cpu_caps;
#[cfg(target_arch = "aarch64")]
use crate::simd::av1__common__arm__av1_inv_txfm_neon::av1_inv_txfm_add_neon;
#[cfg(target_arch = "aarch64")]
use crate::simd::av1__common__arm__av1_txfm_neon::av1_round_shift_array_neon;
#[cfg(target_arch = "aarch64")]
use crate::simd::av1__common__arm__cdef_block_neon::{
    cdef_copy_rect8_16bit_to_16bit_neon, cdef_copy_rect8_8bit_to_16bit_neon, cdef_filter_16_0_neon,
    cdef_filter_16_1_neon, cdef_filter_16_2_neon, cdef_filter_16_3_neon, cdef_filter_8_0_neon,
    cdef_filter_8_1_neon, cdef_filter_8_2_neon, cdef_filter_8_3_neon, cdef_find_dir_dual_neon,
    cdef_find_dir_neon,
};
#[cfg(target_arch = "aarch64")]
use crate::simd::av1__common__arm__cfl_neon::{
    cfl_get_luma_subsampling_420_hbd_neon, cfl_get_luma_subsampling_420_lbd_neon,
    cfl_get_luma_subsampling_422_hbd_neon, cfl_get_luma_subsampling_422_lbd_neon,
    cfl_get_luma_subsampling_444_hbd_neon, cfl_get_luma_subsampling_444_lbd_neon,
    cfl_get_predict_hbd_fn_neon, cfl_get_predict_lbd_fn_neon, cfl_get_subtract_average_fn_neon,
};
#[cfg(target_arch = "aarch64")]
use crate::simd::av1__common__arm__highbd_inv_txfm_neon::av1_highbd_inv_txfm_add_neon;
#[cfg(target_arch = "aarch64")]
use crate::simd::av1__common__arm__highbd_reconintra_neon::{
    av1_highbd_filter_intra_edge_neon, av1_highbd_upsample_intra_edge_neon,
};
#[cfg(target_arch = "aarch64")]
use crate::simd::av1__common__arm__highbd_wiener_convolve_neon::av1_highbd_wiener_convolve_add_src_neon;
#[cfg(target_arch = "aarch64")]
use crate::simd::av1__common__arm__reconintra_neon::{
    av1_filter_intra_edge_neon, av1_filter_intra_predictor_neon, av1_upsample_intra_edge_neon,
};
#[cfg(target_arch = "aarch64")]
use crate::simd::av1__common__arm__selfguided_neon::{
    av1_apply_selfguided_restoration_neon, av1_selfguided_restoration_neon,
};
#[cfg(target_arch = "aarch64")]
use crate::simd::av1__common__arm__wiener_convolve_neon::av1_wiener_convolve_add_src_neon;
#[cfg(target_arch = "x86_64")]
use crate::simd::av1__common__x86__av1_inv_txfm_avx2::av1_inv_txfm_add_avx2;
#[cfg(target_arch = "x86_64")]
use crate::simd::av1__common__x86__av1_inv_txfm_ssse3::av1_inv_txfm_add_ssse3;
#[cfg(target_arch = "x86_64")]
use crate::simd::av1__common__x86__av1_txfm_sse4::av1_round_shift_array_sse4_1;
#[cfg(target_arch = "x86_64")]
use crate::simd::av1__common__x86__cdef_block_avx2::{
    cdef_copy_rect8_16bit_to_16bit_avx2, cdef_copy_rect8_8bit_to_16bit_avx2, cdef_filter_16_0_avx2,
    cdef_filter_16_1_avx2, cdef_filter_16_2_avx2, cdef_filter_16_3_avx2, cdef_filter_8_0_avx2,
    cdef_filter_8_1_avx2, cdef_filter_8_2_avx2, cdef_filter_8_3_avx2, cdef_find_dir_avx2,
    cdef_find_dir_dual_avx2,
};
#[cfg(target_arch = "x86_64")]
use crate::simd::av1__common__x86__cdef_block_sse4::{
    cdef_copy_rect8_16bit_to_16bit_sse4_1, cdef_copy_rect8_8bit_to_16bit_sse4_1,
    cdef_filter_16_0_sse4_1, cdef_filter_16_1_sse4_1, cdef_filter_16_2_sse4_1,
    cdef_filter_16_3_sse4_1, cdef_filter_8_0_sse4_1, cdef_filter_8_1_sse4_1,
    cdef_filter_8_2_sse4_1, cdef_filter_8_3_sse4_1, cdef_find_dir_dual_sse4_1,
    cdef_find_dir_sse4_1,
};
#[cfg(target_arch = "x86_64")]
use crate::simd::av1__common__x86__cfl_avx2::{
    cfl_get_luma_subsampling_420_hbd_avx2, cfl_get_luma_subsampling_420_lbd_avx2,
    cfl_get_luma_subsampling_422_hbd_avx2, cfl_get_luma_subsampling_422_lbd_avx2,
    cfl_get_luma_subsampling_444_hbd_avx2, cfl_get_luma_subsampling_444_lbd_avx2,
    cfl_get_predict_hbd_fn_avx2, cfl_get_predict_lbd_fn_avx2, cfl_get_subtract_average_fn_avx2,
};
#[cfg(target_arch = "x86_64")]
use crate::simd::av1__common__x86__cfl_sse2::cfl_get_subtract_average_fn_sse2;
#[cfg(target_arch = "x86_64")]
use crate::simd::av1__common__x86__cfl_ssse3::{
    cfl_get_luma_subsampling_420_hbd_ssse3, cfl_get_luma_subsampling_420_lbd_ssse3,
    cfl_get_luma_subsampling_422_hbd_ssse3, cfl_get_luma_subsampling_422_lbd_ssse3,
    cfl_get_luma_subsampling_444_hbd_ssse3, cfl_get_luma_subsampling_444_lbd_ssse3,
    cfl_get_predict_hbd_fn_ssse3, cfl_get_predict_lbd_fn_ssse3,
};
#[cfg(target_arch = "x86_64")]
use crate::simd::av1__common__x86__filterintra_sse4::av1_filter_intra_predictor_sse4_1;
#[cfg(target_arch = "x86_64")]
use crate::simd::av1__common__x86__highbd_inv_txfm_avx2::av1_highbd_inv_txfm_add_avx2;
#[cfg(target_arch = "x86_64")]
use crate::simd::av1__common__x86__highbd_inv_txfm_sse4::av1_highbd_inv_txfm_add_sse4_1;
#[cfg(target_arch = "x86_64")]
use crate::simd::av1__common__x86__highbd_wiener_convolve_avx2::av1_highbd_wiener_convolve_add_src_avx2;
#[cfg(target_arch = "x86_64")]
use crate::simd::av1__common__x86__highbd_wiener_convolve_ssse3::av1_highbd_wiener_convolve_add_src_ssse3;
#[cfg(target_arch = "x86_64")]
use crate::simd::av1__common__x86__intra_edge_sse4::{
    av1_filter_intra_edge_sse4_1, av1_highbd_filter_intra_edge_sse4_1,
    av1_highbd_upsample_intra_edge_sse4_1, av1_upsample_intra_edge_sse4_1,
};
#[cfg(target_arch = "x86_64")]
use crate::simd::av1__common__x86__selfguided_avx2::{
    av1_apply_selfguided_restoration_avx2, av1_selfguided_restoration_avx2,
};
#[cfg(target_arch = "x86_64")]
use crate::simd::av1__common__x86__selfguided_sse4::{
    av1_apply_selfguided_restoration_sse4_1, av1_selfguided_restoration_sse4_1,
};
#[cfg(target_arch = "x86_64")]
use crate::simd::av1__common__x86__wiener_convolve_avx2::av1_wiener_convolve_add_src_avx2;
#[cfg(target_arch = "x86_64")]
use crate::simd::av1__common__x86__wiener_convolve_sse2::av1_wiener_convolve_add_src_sse2;
#[cfg(target_arch = "aarch64")]
use crate::simd::av1__encoder__arm__av1_error_neon::{
    av1_block_error_lp_neon, av1_block_error_neon,
};
#[cfg(target_arch = "aarch64")]
use crate::simd::av1__encoder__arm__av1_fwd_txfm2d_neon::av1_lowbd_fwd_txfm_neon;
#[cfg(target_arch = "aarch64")]
use crate::simd::av1__encoder__arm__av1_highbd_quantize_neon::av1_highbd_quantize_fp_neon;
#[cfg(target_arch = "aarch64")]
use crate::simd::av1__encoder__arm__cnn_neon::av1_cnn_convolve_no_maxpool_padding_valid_neon;
#[cfg(target_arch = "aarch64")]
use crate::simd::av1__encoder__arm__encodetxb_neon::{
    av1_get_nz_map_contexts_neon, av1_txb_init_levels_neon,
};
#[cfg(target_arch = "aarch64")]
use crate::simd::av1__encoder__arm__highbd_fwd_txfm_neon::{
    av1_fwd_txfm2d_16x16_neon, av1_fwd_txfm2d_16x32_neon, av1_fwd_txfm2d_16x4_neon,
    av1_fwd_txfm2d_16x64_neon, av1_fwd_txfm2d_16x8_neon, av1_fwd_txfm2d_32x16_neon,
    av1_fwd_txfm2d_32x32_neon, av1_fwd_txfm2d_32x64_neon, av1_fwd_txfm2d_32x8_neon,
    av1_fwd_txfm2d_4x16_neon, av1_fwd_txfm2d_4x4_neon, av1_fwd_txfm2d_4x8_neon,
    av1_fwd_txfm2d_64x16_neon, av1_fwd_txfm2d_64x32_neon, av1_fwd_txfm2d_64x64_neon,
    av1_fwd_txfm2d_8x16_neon, av1_fwd_txfm2d_8x32_neon, av1_fwd_txfm2d_8x4_neon,
    av1_fwd_txfm2d_8x8_neon,
};
#[cfg(target_arch = "aarch64")]
use crate::simd::av1__encoder__arm__highbd_rdopt_neon::av1_highbd_block_error_neon;
#[cfg(target_arch = "aarch64")]
use crate::simd::av1__encoder__arm__hybrid_fwd_txfm_neon::av1_fwht4x4_neon;
#[cfg(target_arch = "aarch64")]
use crate::simd::av1__encoder__arm__ml_neon::av1_nn_predict_neon;
#[cfg(target_arch = "aarch64")]
use crate::simd::av1__encoder__arm__quantize_neon::{
    av1_quantize_fp_32x32_neon, av1_quantize_fp_64x64_neon, av1_quantize_fp_neon,
    av1_quantize_lp_neon,
};
#[cfg(target_arch = "aarch64")]
use crate::simd::av1__encoder__arm__rdopt_neon::av1_get_horver_correlation_full_neon;
#[cfg(target_arch = "x86_64")]
use crate::simd::av1__encoder__x86__av1_fwd_txfm2d_avx2::av1_lowbd_fwd_txfm_avx2;
#[cfg(target_arch = "x86_64")]
use crate::simd::av1__encoder__x86__av1_fwd_txfm2d_sse4::{
    av1_fwd_txfm2d_32x32_sse4_1, av1_fwd_txfm2d_64x64_sse4_1, av1_lowbd_fwd_txfm_sse4_1,
};
#[cfg(target_arch = "x86_64")]
use crate::simd::av1__encoder__x86__av1_highbd_quantize_avx2::av1_highbd_quantize_fp_avx2;
#[cfg(target_arch = "x86_64")]
use crate::simd::av1__encoder__x86__av1_highbd_quantize_sse4::av1_highbd_quantize_fp_sse4_1;
#[cfg(target_arch = "x86_64")]
use crate::simd::av1__encoder__x86__av1_quantize_avx2::{
    av1_quantize_fp_32x32_avx2, av1_quantize_fp_64x64_avx2, av1_quantize_fp_avx2,
    av1_quantize_lp_avx2,
};
#[cfg(target_arch = "x86_64")]
use crate::simd::av1__encoder__x86__av1_quantize_sse2::{
    av1_quantize_fp_sse2, av1_quantize_lp_sse2,
};
#[cfg(target_arch = "x86_64")]
use crate::simd::av1__encoder__x86__cnn_avx2::av1_cnn_convolve_no_maxpool_padding_valid_avx2;
#[cfg(target_arch = "x86_64")]
use crate::simd::av1__encoder__x86__encodetxb_avx2::av1_txb_init_levels_avx2;
#[cfg(target_arch = "x86_64")]
use crate::simd::av1__encoder__x86__encodetxb_sse2::av1_get_nz_map_contexts_sse2;
#[cfg(target_arch = "x86_64")]
use crate::simd::av1__encoder__x86__encodetxb_sse4::av1_txb_init_levels_sse4_1;
#[cfg(target_arch = "x86_64")]
use crate::simd::av1__encoder__x86__error_intrin_avx2::{
    av1_block_error_avx2, av1_block_error_lp_avx2,
};
#[cfg(target_arch = "x86_64")]
use crate::simd::av1__encoder__x86__highbd_block_error_intrin_avx2::av1_highbd_block_error_avx2;
#[cfg(target_arch = "x86_64")]
use crate::simd::av1__encoder__x86__highbd_fwd_txfm_avx2::{
    av1_fwd_txfm2d_16x16_avx2, av1_fwd_txfm2d_16x8_avx2, av1_fwd_txfm2d_32x32_avx2,
    av1_fwd_txfm2d_64x64_avx2, av1_fwd_txfm2d_8x16_avx2, av1_fwd_txfm2d_8x8_avx2,
};
#[cfg(target_arch = "x86_64")]
use crate::simd::av1__encoder__x86__highbd_fwd_txfm_sse4::{
    av1_fwd_txfm2d_16x16_sse4_1, av1_fwd_txfm2d_16x32_sse4_1, av1_fwd_txfm2d_16x4_sse4_1,
    av1_fwd_txfm2d_16x64_sse4_1, av1_fwd_txfm2d_16x8_sse4_1, av1_fwd_txfm2d_32x16_sse4_1,
    av1_fwd_txfm2d_32x64_sse4_1, av1_fwd_txfm2d_32x8_sse4_1, av1_fwd_txfm2d_4x16_sse4_1,
    av1_fwd_txfm2d_4x4_sse4_1, av1_fwd_txfm2d_4x8_sse4_1, av1_fwd_txfm2d_64x16_sse4_1,
    av1_fwd_txfm2d_64x32_sse4_1, av1_fwd_txfm2d_8x16_sse4_1, av1_fwd_txfm2d_8x32_sse4_1,
    av1_fwd_txfm2d_8x4_sse4_1, av1_fwd_txfm2d_8x8_sse4_1, av1_fwht4x4_sse4_1,
};
#[cfg(target_arch = "x86_64")]
use crate::simd::av1__encoder__x86__ml_avx2::av1_nn_predict_avx2;
#[cfg(target_arch = "x86_64")]
use crate::simd::av1__encoder__x86__ml_sse3::{av1_nn_fast_softmax_16_sse3, av1_nn_predict_sse3};
#[cfg(target_arch = "x86_64")]
use crate::simd::av1__encoder__x86__model_rd_sse2::av1_interp_cubic_rate_dist_sse2;
#[cfg(target_arch = "x86_64")]
use crate::simd::av1__encoder__x86__rdopt_avx2::av1_get_horver_correlation_full_avx2;
#[cfg(target_arch = "x86_64")]
use crate::simd::av1__encoder__x86__rdopt_sse4::av1_get_horver_correlation_full_sse4_1;
use crate::types::*;

#[cfg(target_arch = "aarch64")]
#[derive(Default)]
struct Av1Rtcd {
    av1_apply_selfguided_restoration: Option<
        unsafe extern "C-unwind" fn(
            *const u8,
            i32,
            i32,
            i32,
            i32,
            *const i32,
            *mut u8,
            i32,
            *mut i32,
            i32,
            i32,
        ) -> i32,
    >,
    av1_block_error: Option<
        unsafe extern "C-unwind" fn(*const tran_low_t, *const tran_low_t, isize, *mut i64) -> i64,
    >,
    av1_block_error_lp: Option<unsafe extern "C-unwind" fn(*const i16, *const i16, isize) -> i64>,
    av1_cnn_convolve_no_maxpool_padding_valid: Option<
        unsafe extern "C-unwind" fn(
            *mut *const f32,
            i32,
            i32,
            i32,
            *const CNN_LAYER_CONFIG,
            *mut *mut f32,
            i32,
            i32,
            i32,
            i32,
        ) -> (),
    >,
    av1_dr_prediction_z1: Option<
        unsafe extern "C-unwind" fn(
            *mut u8,
            isize,
            i32,
            i32,
            *const u8,
            *const u8,
            i32,
            i32,
            i32,
        ) -> (),
    >,
    av1_dr_prediction_z2: Option<
        unsafe extern "C-unwind" fn(
            *mut u8,
            isize,
            i32,
            i32,
            *const u8,
            *const u8,
            i32,
            i32,
            i32,
            i32,
        ) -> (),
    >,
    av1_dr_prediction_z3: Option<
        unsafe extern "C-unwind" fn(
            *mut u8,
            isize,
            i32,
            i32,
            *const u8,
            *const u8,
            i32,
            i32,
            i32,
        ) -> (),
    >,
    av1_filter_intra_edge: Option<unsafe extern "C-unwind" fn(*mut u8, i32, i32) -> ()>,
    av1_filter_intra_predictor: Option<
        unsafe extern "C-unwind" fn(*mut u8, isize, TX_SIZE, *const u8, *const u8, i32) -> (),
    >,
    av1_fwd_txfm2d_16x16:
        Option<unsafe extern "C-unwind" fn(*const i16, *mut i32, i32, TX_TYPE, i32) -> ()>,
    av1_fwd_txfm2d_16x32:
        Option<unsafe extern "C-unwind" fn(*const i16, *mut i32, i32, TX_TYPE, i32) -> ()>,
    av1_fwd_txfm2d_16x4:
        Option<unsafe extern "C-unwind" fn(*const i16, *mut i32, i32, TX_TYPE, i32) -> ()>,
    av1_fwd_txfm2d_16x64:
        Option<unsafe extern "C-unwind" fn(*const i16, *mut i32, i32, TX_TYPE, i32) -> ()>,
    av1_fwd_txfm2d_16x8:
        Option<unsafe extern "C-unwind" fn(*const i16, *mut i32, i32, TX_TYPE, i32) -> ()>,
    av1_fwd_txfm2d_32x16:
        Option<unsafe extern "C-unwind" fn(*const i16, *mut i32, i32, TX_TYPE, i32) -> ()>,
    av1_fwd_txfm2d_32x32:
        Option<unsafe extern "C-unwind" fn(*const i16, *mut i32, i32, TX_TYPE, i32) -> ()>,
    av1_fwd_txfm2d_32x64:
        Option<unsafe extern "C-unwind" fn(*const i16, *mut i32, i32, TX_TYPE, i32) -> ()>,
    av1_fwd_txfm2d_32x8:
        Option<unsafe extern "C-unwind" fn(*const i16, *mut i32, i32, TX_TYPE, i32) -> ()>,
    av1_fwd_txfm2d_4x16:
        Option<unsafe extern "C-unwind" fn(*const i16, *mut i32, i32, TX_TYPE, i32) -> ()>,
    av1_fwd_txfm2d_4x4:
        Option<unsafe extern "C-unwind" fn(*const i16, *mut i32, i32, TX_TYPE, i32) -> ()>,
    av1_fwd_txfm2d_4x8:
        Option<unsafe extern "C-unwind" fn(*const i16, *mut i32, i32, TX_TYPE, i32) -> ()>,
    av1_fwd_txfm2d_64x16:
        Option<unsafe extern "C-unwind" fn(*const i16, *mut i32, i32, TX_TYPE, i32) -> ()>,
    av1_fwd_txfm2d_64x32:
        Option<unsafe extern "C-unwind" fn(*const i16, *mut i32, i32, TX_TYPE, i32) -> ()>,
    av1_fwd_txfm2d_64x64:
        Option<unsafe extern "C-unwind" fn(*const i16, *mut i32, i32, TX_TYPE, i32) -> ()>,
    av1_fwd_txfm2d_8x16:
        Option<unsafe extern "C-unwind" fn(*const i16, *mut i32, i32, TX_TYPE, i32) -> ()>,
    av1_fwd_txfm2d_8x32:
        Option<unsafe extern "C-unwind" fn(*const i16, *mut i32, i32, TX_TYPE, i32) -> ()>,
    av1_fwd_txfm2d_8x4:
        Option<unsafe extern "C-unwind" fn(*const i16, *mut i32, i32, TX_TYPE, i32) -> ()>,
    av1_fwd_txfm2d_8x8:
        Option<unsafe extern "C-unwind" fn(*const i16, *mut i32, i32, TX_TYPE, i32) -> ()>,
    av1_fwht4x4: Option<unsafe extern "C-unwind" fn(*const i16, *mut tran_low_t, i32) -> ()>,
    av1_get_horver_correlation_full:
        Option<unsafe extern "C-unwind" fn(*const i16, i32, i32, i32, *mut f32, *mut f32) -> ()>,
    av1_get_nz_map_contexts: Option<
        unsafe extern "C-unwind" fn(*const u8, *const i16, i32, TX_SIZE, TX_CLASS, *mut i8) -> (),
    >,
    av1_highbd_block_error: Option<
        unsafe extern "C-unwind" fn(
            *const tran_low_t,
            *const tran_low_t,
            isize,
            *mut i64,
            i32,
        ) -> i64,
    >,
    av1_highbd_dr_prediction_z1: Option<
        unsafe extern "C-unwind" fn(
            *mut u16,
            isize,
            i32,
            i32,
            *const u16,
            *const u16,
            i32,
            i32,
            i32,
            i32,
        ) -> (),
    >,
    av1_highbd_dr_prediction_z2: Option<
        unsafe extern "C-unwind" fn(
            *mut u16,
            isize,
            i32,
            i32,
            *const u16,
            *const u16,
            i32,
            i32,
            i32,
            i32,
            i32,
        ) -> (),
    >,
    av1_highbd_dr_prediction_z3: Option<
        unsafe extern "C-unwind" fn(
            *mut u16,
            isize,
            i32,
            i32,
            *const u16,
            *const u16,
            i32,
            i32,
            i32,
            i32,
        ) -> (),
    >,
    av1_highbd_filter_intra_edge: Option<unsafe extern "C-unwind" fn(*mut u16, i32, i32) -> ()>,
    av1_highbd_inv_txfm_add: Option<
        unsafe extern "C-unwind" fn(*const tran_low_t, *mut u8, i32, *const TxfmParam) -> (),
    >,
    av1_highbd_quantize_fp: Option<
        unsafe extern "C-unwind" fn(
            *const tran_low_t,
            isize,
            *const i16,
            *const i16,
            *const i16,
            *const i16,
            *mut tran_low_t,
            *mut tran_low_t,
            *const i16,
            *mut u16,
            *const i16,
            *const i16,
            i32,
        ) -> (),
    >,
    av1_highbd_upsample_intra_edge: Option<unsafe extern "C-unwind" fn(*mut u16, i32, i32) -> ()>,
    av1_highbd_wiener_convolve_add_src: Option<
        unsafe extern "C-unwind" fn(
            *const u8,
            isize,
            *mut u8,
            isize,
            *const i16,
            i32,
            *const i16,
            i32,
            i32,
            i32,
            *const WienerConvolveParams,
            i32,
        ) -> (),
    >,
    av1_inv_txfm_add: Option<
        unsafe extern "C-unwind" fn(*const tran_low_t, *mut u8, i32, *const TxfmParam) -> (),
    >,
    av1_lowbd_fwd_txfm:
        Option<unsafe extern "C-unwind" fn(*const i16, *mut tran_low_t, i32, *mut TxfmParam) -> ()>,
    av1_nn_predict:
        Option<unsafe extern "C-unwind" fn(*const f32, *const NN_CONFIG, i32, *mut f32) -> ()>,
    av1_quantize_fp: Option<
        unsafe extern "C-unwind" fn(
            *const tran_low_t,
            isize,
            *const i16,
            *const i16,
            *const i16,
            *const i16,
            *mut tran_low_t,
            *mut tran_low_t,
            *const i16,
            *mut u16,
            *const i16,
            *const i16,
        ) -> (),
    >,
    av1_quantize_fp_32x32: Option<
        unsafe extern "C-unwind" fn(
            *const tran_low_t,
            isize,
            *const i16,
            *const i16,
            *const i16,
            *const i16,
            *mut tran_low_t,
            *mut tran_low_t,
            *const i16,
            *mut u16,
            *const i16,
            *const i16,
        ) -> (),
    >,
    av1_quantize_fp_64x64: Option<
        unsafe extern "C-unwind" fn(
            *const tran_low_t,
            isize,
            *const i16,
            *const i16,
            *const i16,
            *const i16,
            *mut tran_low_t,
            *mut tran_low_t,
            *const i16,
            *mut u16,
            *const i16,
            *const i16,
        ) -> (),
    >,
    av1_quantize_lp: Option<
        unsafe extern "C-unwind" fn(
            *const i16,
            isize,
            *const i16,
            *const i16,
            *mut i16,
            *mut i16,
            *const i16,
            *mut u16,
            *const i16,
            *const i16,
        ) -> (),
    >,
    av1_round_shift_array: Option<unsafe extern "C-unwind" fn(*mut i32, i32, i32) -> ()>,
    av1_selfguided_restoration: Option<
        unsafe extern "C-unwind" fn(
            *const u8,
            i32,
            i32,
            i32,
            *mut i32,
            *mut i32,
            i32,
            i32,
            i32,
            i32,
        ) -> i32,
    >,
    av1_txb_init_levels:
        Option<unsafe extern "C-unwind" fn(*const tran_low_t, i32, i32, *mut u8) -> ()>,
    av1_upsample_intra_edge: Option<unsafe extern "C-unwind" fn(*mut u8, i32) -> ()>,
    av1_wiener_convolve_add_src: Option<
        unsafe extern "C-unwind" fn(
            *const u8,
            isize,
            *mut u8,
            isize,
            *const i16,
            i32,
            *const i16,
            i32,
            i32,
            i32,
            *const WienerConvolveParams,
        ) -> (),
    >,
    cdef_copy_rect8_16bit_to_16bit:
        Option<unsafe extern "C-unwind" fn(*mut u16, i32, *const u16, i32, i32, i32) -> ()>,
    cdef_copy_rect8_8bit_to_16bit:
        Option<unsafe extern "C-unwind" fn(*mut u16, i32, *const u8, i32, i32, i32) -> ()>,
    cdef_filter_16_0: Option<
        unsafe extern "C-unwind" fn(
            *mut core::ffi::c_void,
            i32,
            *const u16,
            i32,
            i32,
            i32,
            i32,
            i32,
            i32,
            i32,
            i32,
        ) -> (),
    >,
    cdef_filter_16_1: Option<
        unsafe extern "C-unwind" fn(
            *mut core::ffi::c_void,
            i32,
            *const u16,
            i32,
            i32,
            i32,
            i32,
            i32,
            i32,
            i32,
            i32,
        ) -> (),
    >,
    cdef_filter_16_2: Option<
        unsafe extern "C-unwind" fn(
            *mut core::ffi::c_void,
            i32,
            *const u16,
            i32,
            i32,
            i32,
            i32,
            i32,
            i32,
            i32,
            i32,
        ) -> (),
    >,
    cdef_filter_16_3: Option<
        unsafe extern "C-unwind" fn(
            *mut core::ffi::c_void,
            i32,
            *const u16,
            i32,
            i32,
            i32,
            i32,
            i32,
            i32,
            i32,
            i32,
        ) -> (),
    >,
    cdef_filter_8_0: Option<
        unsafe extern "C-unwind" fn(
            *mut core::ffi::c_void,
            i32,
            *const u16,
            i32,
            i32,
            i32,
            i32,
            i32,
            i32,
            i32,
            i32,
        ) -> (),
    >,
    cdef_filter_8_1: Option<
        unsafe extern "C-unwind" fn(
            *mut core::ffi::c_void,
            i32,
            *const u16,
            i32,
            i32,
            i32,
            i32,
            i32,
            i32,
            i32,
            i32,
        ) -> (),
    >,
    cdef_filter_8_2: Option<
        unsafe extern "C-unwind" fn(
            *mut core::ffi::c_void,
            i32,
            *const u16,
            i32,
            i32,
            i32,
            i32,
            i32,
            i32,
            i32,
            i32,
        ) -> (),
    >,
    cdef_filter_8_3: Option<
        unsafe extern "C-unwind" fn(
            *mut core::ffi::c_void,
            i32,
            *const u16,
            i32,
            i32,
            i32,
            i32,
            i32,
            i32,
            i32,
            i32,
        ) -> (),
    >,
    cdef_find_dir: Option<unsafe extern "C-unwind" fn(*const u16, i32, *mut i32, i32) -> i32>,
    cdef_find_dir_dual: Option<
        unsafe extern "C-unwind" fn(
            *const u16,
            *const u16,
            i32,
            *mut i32,
            *mut i32,
            i32,
            *mut i32,
            *mut i32,
        ) -> (),
    >,
    cfl_get_luma_subsampling_420_hbd:
        Option<unsafe extern "C-unwind" fn(TX_SIZE) -> cfl_subsample_hbd_fn>,
    cfl_get_luma_subsampling_420_lbd:
        Option<unsafe extern "C-unwind" fn(TX_SIZE) -> cfl_subsample_lbd_fn>,
    cfl_get_luma_subsampling_422_hbd:
        Option<unsafe extern "C-unwind" fn(TX_SIZE) -> cfl_subsample_hbd_fn>,
    cfl_get_luma_subsampling_422_lbd:
        Option<unsafe extern "C-unwind" fn(TX_SIZE) -> cfl_subsample_lbd_fn>,
    cfl_get_luma_subsampling_444_hbd:
        Option<unsafe extern "C-unwind" fn(TX_SIZE) -> cfl_subsample_hbd_fn>,
    cfl_get_luma_subsampling_444_lbd:
        Option<unsafe extern "C-unwind" fn(TX_SIZE) -> cfl_subsample_lbd_fn>,
    cfl_get_predict_hbd_fn: Option<unsafe extern "C-unwind" fn(TX_SIZE) -> cfl_predict_hbd_fn>,
    cfl_get_predict_lbd_fn: Option<unsafe extern "C-unwind" fn(TX_SIZE) -> cfl_predict_lbd_fn>,
    cfl_get_subtract_average_fn:
        Option<unsafe extern "C-unwind" fn(TX_SIZE) -> cfl_subtract_average_fn>,
}

#[cfg(target_arch = "x86_64")]
#[derive(Default)]
struct Av1Rtcd {
    av1_apply_selfguided_restoration: Option<
        unsafe extern "C-unwind" fn(
            *const u8,
            i32,
            i32,
            i32,
            i32,
            *const i32,
            *mut u8,
            i32,
            *mut i32,
            i32,
            i32,
        ) -> i32,
    >,
    av1_block_error: Option<
        unsafe extern "C-unwind" fn(*const tran_low_t, *const tran_low_t, isize, *mut i64) -> i64,
    >,
    av1_block_error_lp: Option<unsafe extern "C-unwind" fn(*const i16, *const i16, isize) -> i64>,
    av1_cnn_convolve_no_maxpool_padding_valid: Option<
        unsafe extern "C-unwind" fn(
            *mut *const f32,
            i32,
            i32,
            i32,
            *const CNN_LAYER_CONFIG,
            *mut *mut f32,
            i32,
            i32,
            i32,
            i32,
        ) -> (),
    >,
    av1_dr_prediction_z1: Option<
        unsafe extern "C-unwind" fn(
            *mut u8,
            isize,
            i32,
            i32,
            *const u8,
            *const u8,
            i32,
            i32,
            i32,
        ) -> (),
    >,
    av1_dr_prediction_z2: Option<
        unsafe extern "C-unwind" fn(
            *mut u8,
            isize,
            i32,
            i32,
            *const u8,
            *const u8,
            i32,
            i32,
            i32,
            i32,
        ) -> (),
    >,
    av1_dr_prediction_z3: Option<
        unsafe extern "C-unwind" fn(
            *mut u8,
            isize,
            i32,
            i32,
            *const u8,
            *const u8,
            i32,
            i32,
            i32,
        ) -> (),
    >,
    av1_filter_intra_edge: Option<unsafe extern "C-unwind" fn(*mut u8, i32, i32) -> ()>,
    av1_filter_intra_predictor: Option<
        unsafe extern "C-unwind" fn(*mut u8, isize, TX_SIZE, *const u8, *const u8, i32) -> (),
    >,
    av1_fwd_txfm2d_16x16:
        Option<unsafe extern "C-unwind" fn(*const i16, *mut i32, i32, TX_TYPE, i32) -> ()>,
    av1_fwd_txfm2d_16x32:
        Option<unsafe extern "C-unwind" fn(*const i16, *mut i32, i32, TX_TYPE, i32) -> ()>,
    av1_fwd_txfm2d_16x4:
        Option<unsafe extern "C-unwind" fn(*const i16, *mut i32, i32, TX_TYPE, i32) -> ()>,
    av1_fwd_txfm2d_16x64:
        Option<unsafe extern "C-unwind" fn(*const i16, *mut i32, i32, TX_TYPE, i32) -> ()>,
    av1_fwd_txfm2d_16x8:
        Option<unsafe extern "C-unwind" fn(*const i16, *mut i32, i32, TX_TYPE, i32) -> ()>,
    av1_fwd_txfm2d_32x16:
        Option<unsafe extern "C-unwind" fn(*const i16, *mut i32, i32, TX_TYPE, i32) -> ()>,
    av1_fwd_txfm2d_32x32:
        Option<unsafe extern "C-unwind" fn(*const i16, *mut i32, i32, TX_TYPE, i32) -> ()>,
    av1_fwd_txfm2d_32x64:
        Option<unsafe extern "C-unwind" fn(*const i16, *mut i32, i32, TX_TYPE, i32) -> ()>,
    av1_fwd_txfm2d_32x8:
        Option<unsafe extern "C-unwind" fn(*const i16, *mut i32, i32, TX_TYPE, i32) -> ()>,
    av1_fwd_txfm2d_4x16:
        Option<unsafe extern "C-unwind" fn(*const i16, *mut i32, i32, TX_TYPE, i32) -> ()>,
    av1_fwd_txfm2d_4x4:
        Option<unsafe extern "C-unwind" fn(*const i16, *mut i32, i32, TX_TYPE, i32) -> ()>,
    av1_fwd_txfm2d_4x8:
        Option<unsafe extern "C-unwind" fn(*const i16, *mut i32, i32, TX_TYPE, i32) -> ()>,
    av1_fwd_txfm2d_64x16:
        Option<unsafe extern "C-unwind" fn(*const i16, *mut i32, i32, TX_TYPE, i32) -> ()>,
    av1_fwd_txfm2d_64x32:
        Option<unsafe extern "C-unwind" fn(*const i16, *mut i32, i32, TX_TYPE, i32) -> ()>,
    av1_fwd_txfm2d_64x64:
        Option<unsafe extern "C-unwind" fn(*const i16, *mut i32, i32, TX_TYPE, i32) -> ()>,
    av1_fwd_txfm2d_8x16:
        Option<unsafe extern "C-unwind" fn(*const i16, *mut i32, i32, TX_TYPE, i32) -> ()>,
    av1_fwd_txfm2d_8x32:
        Option<unsafe extern "C-unwind" fn(*const i16, *mut i32, i32, TX_TYPE, i32) -> ()>,
    av1_fwd_txfm2d_8x4:
        Option<unsafe extern "C-unwind" fn(*const i16, *mut i32, i32, TX_TYPE, i32) -> ()>,
    av1_fwd_txfm2d_8x8:
        Option<unsafe extern "C-unwind" fn(*const i16, *mut i32, i32, TX_TYPE, i32) -> ()>,
    av1_fwht4x4: Option<unsafe extern "C-unwind" fn(*const i16, *mut tran_low_t, i32) -> ()>,
    av1_get_horver_correlation_full:
        Option<unsafe extern "C-unwind" fn(*const i16, i32, i32, i32, *mut f32, *mut f32) -> ()>,
    av1_get_nz_map_contexts: Option<
        unsafe extern "C-unwind" fn(*const u8, *const i16, i32, TX_SIZE, TX_CLASS, *mut i8) -> (),
    >,
    av1_highbd_block_error: Option<
        unsafe extern "C-unwind" fn(
            *const tran_low_t,
            *const tran_low_t,
            isize,
            *mut i64,
            i32,
        ) -> i64,
    >,
    av1_highbd_dr_prediction_z1: Option<
        unsafe extern "C-unwind" fn(
            *mut u16,
            isize,
            i32,
            i32,
            *const u16,
            *const u16,
            i32,
            i32,
            i32,
            i32,
        ) -> (),
    >,
    av1_highbd_dr_prediction_z2: Option<
        unsafe extern "C-unwind" fn(
            *mut u16,
            isize,
            i32,
            i32,
            *const u16,
            *const u16,
            i32,
            i32,
            i32,
            i32,
            i32,
        ) -> (),
    >,
    av1_highbd_dr_prediction_z3: Option<
        unsafe extern "C-unwind" fn(
            *mut u16,
            isize,
            i32,
            i32,
            *const u16,
            *const u16,
            i32,
            i32,
            i32,
            i32,
        ) -> (),
    >,
    av1_highbd_filter_intra_edge: Option<unsafe extern "C-unwind" fn(*mut u16, i32, i32) -> ()>,
    av1_highbd_inv_txfm_add: Option<
        unsafe extern "C-unwind" fn(*const tran_low_t, *mut u8, i32, *const TxfmParam) -> (),
    >,
    av1_highbd_quantize_fp: Option<
        unsafe extern "C-unwind" fn(
            *const tran_low_t,
            isize,
            *const i16,
            *const i16,
            *const i16,
            *const i16,
            *mut tran_low_t,
            *mut tran_low_t,
            *const i16,
            *mut u16,
            *const i16,
            *const i16,
            i32,
        ) -> (),
    >,
    av1_highbd_upsample_intra_edge: Option<unsafe extern "C-unwind" fn(*mut u16, i32, i32) -> ()>,
    av1_highbd_wiener_convolve_add_src: Option<
        unsafe extern "C-unwind" fn(
            *const u8,
            isize,
            *mut u8,
            isize,
            *const i16,
            i32,
            *const i16,
            i32,
            i32,
            i32,
            *const WienerConvolveParams,
            i32,
        ) -> (),
    >,
    av1_interp_cubic_rate_dist:
        Option<unsafe extern "C-unwind" fn(*const f64, *const f64, f64, *mut f64) -> ()>,
    av1_inv_txfm_add: Option<
        unsafe extern "C-unwind" fn(*const tran_low_t, *mut u8, i32, *const TxfmParam) -> (),
    >,
    av1_lowbd_fwd_txfm:
        Option<unsafe extern "C-unwind" fn(*const i16, *mut tran_low_t, i32, *mut TxfmParam) -> ()>,
    av1_nn_fast_softmax_16: Option<unsafe extern "C-unwind" fn(*const f32, *mut f32) -> ()>,
    av1_nn_predict:
        Option<unsafe extern "C-unwind" fn(*const f32, *const NN_CONFIG, i32, *mut f32) -> ()>,
    av1_quantize_fp: Option<
        unsafe extern "C-unwind" fn(
            *const tran_low_t,
            isize,
            *const i16,
            *const i16,
            *const i16,
            *const i16,
            *mut tran_low_t,
            *mut tran_low_t,
            *const i16,
            *mut u16,
            *const i16,
            *const i16,
        ) -> (),
    >,
    av1_quantize_fp_32x32: Option<
        unsafe extern "C-unwind" fn(
            *const tran_low_t,
            isize,
            *const i16,
            *const i16,
            *const i16,
            *const i16,
            *mut tran_low_t,
            *mut tran_low_t,
            *const i16,
            *mut u16,
            *const i16,
            *const i16,
        ) -> (),
    >,
    av1_quantize_fp_64x64: Option<
        unsafe extern "C-unwind" fn(
            *const tran_low_t,
            isize,
            *const i16,
            *const i16,
            *const i16,
            *const i16,
            *mut tran_low_t,
            *mut tran_low_t,
            *const i16,
            *mut u16,
            *const i16,
            *const i16,
        ) -> (),
    >,
    av1_quantize_lp: Option<
        unsafe extern "C-unwind" fn(
            *const i16,
            isize,
            *const i16,
            *const i16,
            *mut i16,
            *mut i16,
            *const i16,
            *mut u16,
            *const i16,
            *const i16,
        ) -> (),
    >,
    av1_round_shift_array: Option<unsafe extern "C-unwind" fn(*mut i32, i32, i32) -> ()>,
    av1_selfguided_restoration: Option<
        unsafe extern "C-unwind" fn(
            *const u8,
            i32,
            i32,
            i32,
            *mut i32,
            *mut i32,
            i32,
            i32,
            i32,
            i32,
        ) -> i32,
    >,
    av1_txb_init_levels:
        Option<unsafe extern "C-unwind" fn(*const tran_low_t, i32, i32, *mut u8) -> ()>,
    av1_upsample_intra_edge: Option<unsafe extern "C-unwind" fn(*mut u8, i32) -> ()>,
    av1_wiener_convolve_add_src: Option<
        unsafe extern "C-unwind" fn(
            *const u8,
            isize,
            *mut u8,
            isize,
            *const i16,
            i32,
            *const i16,
            i32,
            i32,
            i32,
            *const WienerConvolveParams,
        ) -> (),
    >,
    cdef_copy_rect8_16bit_to_16bit:
        Option<unsafe extern "C-unwind" fn(*mut u16, i32, *const u16, i32, i32, i32) -> ()>,
    cdef_copy_rect8_8bit_to_16bit:
        Option<unsafe extern "C-unwind" fn(*mut u16, i32, *const u8, i32, i32, i32) -> ()>,
    cdef_filter_16_0: Option<
        unsafe extern "C-unwind" fn(
            *mut core::ffi::c_void,
            i32,
            *const u16,
            i32,
            i32,
            i32,
            i32,
            i32,
            i32,
            i32,
            i32,
        ) -> (),
    >,
    cdef_filter_16_1: Option<
        unsafe extern "C-unwind" fn(
            *mut core::ffi::c_void,
            i32,
            *const u16,
            i32,
            i32,
            i32,
            i32,
            i32,
            i32,
            i32,
            i32,
        ) -> (),
    >,
    cdef_filter_16_2: Option<
        unsafe extern "C-unwind" fn(
            *mut core::ffi::c_void,
            i32,
            *const u16,
            i32,
            i32,
            i32,
            i32,
            i32,
            i32,
            i32,
            i32,
        ) -> (),
    >,
    cdef_filter_16_3: Option<
        unsafe extern "C-unwind" fn(
            *mut core::ffi::c_void,
            i32,
            *const u16,
            i32,
            i32,
            i32,
            i32,
            i32,
            i32,
            i32,
            i32,
        ) -> (),
    >,
    cdef_filter_8_0: Option<
        unsafe extern "C-unwind" fn(
            *mut core::ffi::c_void,
            i32,
            *const u16,
            i32,
            i32,
            i32,
            i32,
            i32,
            i32,
            i32,
            i32,
        ) -> (),
    >,
    cdef_filter_8_1: Option<
        unsafe extern "C-unwind" fn(
            *mut core::ffi::c_void,
            i32,
            *const u16,
            i32,
            i32,
            i32,
            i32,
            i32,
            i32,
            i32,
            i32,
        ) -> (),
    >,
    cdef_filter_8_2: Option<
        unsafe extern "C-unwind" fn(
            *mut core::ffi::c_void,
            i32,
            *const u16,
            i32,
            i32,
            i32,
            i32,
            i32,
            i32,
            i32,
            i32,
        ) -> (),
    >,
    cdef_filter_8_3: Option<
        unsafe extern "C-unwind" fn(
            *mut core::ffi::c_void,
            i32,
            *const u16,
            i32,
            i32,
            i32,
            i32,
            i32,
            i32,
            i32,
            i32,
        ) -> (),
    >,
    cdef_find_dir: Option<unsafe extern "C-unwind" fn(*const u16, i32, *mut i32, i32) -> i32>,
    cdef_find_dir_dual: Option<
        unsafe extern "C-unwind" fn(
            *const u16,
            *const u16,
            i32,
            *mut i32,
            *mut i32,
            i32,
            *mut i32,
            *mut i32,
        ) -> (),
    >,
    cfl_get_luma_subsampling_420_hbd:
        Option<unsafe extern "C-unwind" fn(TX_SIZE) -> cfl_subsample_hbd_fn>,
    cfl_get_luma_subsampling_420_lbd:
        Option<unsafe extern "C-unwind" fn(TX_SIZE) -> cfl_subsample_lbd_fn>,
    cfl_get_luma_subsampling_422_hbd:
        Option<unsafe extern "C-unwind" fn(TX_SIZE) -> cfl_subsample_hbd_fn>,
    cfl_get_luma_subsampling_422_lbd:
        Option<unsafe extern "C-unwind" fn(TX_SIZE) -> cfl_subsample_lbd_fn>,
    cfl_get_luma_subsampling_444_hbd:
        Option<unsafe extern "C-unwind" fn(TX_SIZE) -> cfl_subsample_hbd_fn>,
    cfl_get_luma_subsampling_444_lbd:
        Option<unsafe extern "C-unwind" fn(TX_SIZE) -> cfl_subsample_lbd_fn>,
    cfl_get_predict_hbd_fn: Option<unsafe extern "C-unwind" fn(TX_SIZE) -> cfl_predict_hbd_fn>,
    cfl_get_predict_lbd_fn: Option<unsafe extern "C-unwind" fn(TX_SIZE) -> cfl_predict_lbd_fn>,
    cfl_get_subtract_average_fn:
        Option<unsafe extern "C-unwind" fn(TX_SIZE) -> cfl_subtract_average_fn>,
}

static AV1_RTCD: OnceLock<Av1Rtcd> = OnceLock::new();

#[inline(always)]
fn av1_rtcd_table() -> &'static Av1Rtcd {
    AV1_RTCD.get_or_init(setup_rtcd_internal)
}

pub static av1_apply_selfguided_restoration: LazyLock<
    Option<
        unsafe extern "C-unwind" fn(
            *const u8,
            i32,
            i32,
            i32,
            i32,
            *const i32,
            *mut u8,
            i32,
            *mut i32,
            i32,
            i32,
        ) -> i32,
    >,
> = LazyLock::new(|| av1_rtcd_table().av1_apply_selfguided_restoration);
pub static av1_block_error: LazyLock<
    Option<
        unsafe extern "C-unwind" fn(*const tran_low_t, *const tran_low_t, isize, *mut i64) -> i64,
    >,
> = LazyLock::new(|| av1_rtcd_table().av1_block_error);
pub static av1_block_error_lp: LazyLock<
    Option<unsafe extern "C-unwind" fn(*const i16, *const i16, isize) -> i64>,
> = LazyLock::new(|| av1_rtcd_table().av1_block_error_lp);
pub static av1_cnn_convolve_no_maxpool_padding_valid: LazyLock<
    Option<
        unsafe extern "C-unwind" fn(
            *mut *const f32,
            i32,
            i32,
            i32,
            *const CNN_LAYER_CONFIG,
            *mut *mut f32,
            i32,
            i32,
            i32,
            i32,
        ) -> (),
    >,
> = LazyLock::new(|| av1_rtcd_table().av1_cnn_convolve_no_maxpool_padding_valid);
pub static av1_dr_prediction_z1: LazyLock<
    Option<
        unsafe extern "C-unwind" fn(
            *mut u8,
            isize,
            i32,
            i32,
            *const u8,
            *const u8,
            i32,
            i32,
            i32,
        ) -> (),
    >,
> = LazyLock::new(|| av1_rtcd_table().av1_dr_prediction_z1);
pub static av1_dr_prediction_z2: LazyLock<
    Option<
        unsafe extern "C-unwind" fn(
            *mut u8,
            isize,
            i32,
            i32,
            *const u8,
            *const u8,
            i32,
            i32,
            i32,
            i32,
        ) -> (),
    >,
> = LazyLock::new(|| av1_rtcd_table().av1_dr_prediction_z2);
pub static av1_dr_prediction_z3: LazyLock<
    Option<
        unsafe extern "C-unwind" fn(
            *mut u8,
            isize,
            i32,
            i32,
            *const u8,
            *const u8,
            i32,
            i32,
            i32,
        ) -> (),
    >,
> = LazyLock::new(|| av1_rtcd_table().av1_dr_prediction_z3);
pub static av1_filter_intra_edge: LazyLock<
    Option<unsafe extern "C-unwind" fn(*mut u8, i32, i32) -> ()>,
> = LazyLock::new(|| av1_rtcd_table().av1_filter_intra_edge);
pub static av1_filter_intra_predictor: LazyLock<
    Option<unsafe extern "C-unwind" fn(*mut u8, isize, TX_SIZE, *const u8, *const u8, i32) -> ()>,
> = LazyLock::new(|| av1_rtcd_table().av1_filter_intra_predictor);
pub static av1_fwd_txfm2d_16x16: LazyLock<
    Option<unsafe extern "C-unwind" fn(*const i16, *mut i32, i32, TX_TYPE, i32) -> ()>,
> = LazyLock::new(|| av1_rtcd_table().av1_fwd_txfm2d_16x16);
pub static av1_fwd_txfm2d_16x32: LazyLock<
    Option<unsafe extern "C-unwind" fn(*const i16, *mut i32, i32, TX_TYPE, i32) -> ()>,
> = LazyLock::new(|| av1_rtcd_table().av1_fwd_txfm2d_16x32);
pub static av1_fwd_txfm2d_16x4: LazyLock<
    Option<unsafe extern "C-unwind" fn(*const i16, *mut i32, i32, TX_TYPE, i32) -> ()>,
> = LazyLock::new(|| av1_rtcd_table().av1_fwd_txfm2d_16x4);
pub static av1_fwd_txfm2d_16x64: LazyLock<
    Option<unsafe extern "C-unwind" fn(*const i16, *mut i32, i32, TX_TYPE, i32) -> ()>,
> = LazyLock::new(|| av1_rtcd_table().av1_fwd_txfm2d_16x64);
pub static av1_fwd_txfm2d_16x8: LazyLock<
    Option<unsafe extern "C-unwind" fn(*const i16, *mut i32, i32, TX_TYPE, i32) -> ()>,
> = LazyLock::new(|| av1_rtcd_table().av1_fwd_txfm2d_16x8);
pub static av1_fwd_txfm2d_32x16: LazyLock<
    Option<unsafe extern "C-unwind" fn(*const i16, *mut i32, i32, TX_TYPE, i32) -> ()>,
> = LazyLock::new(|| av1_rtcd_table().av1_fwd_txfm2d_32x16);
pub static av1_fwd_txfm2d_32x32: LazyLock<
    Option<unsafe extern "C-unwind" fn(*const i16, *mut i32, i32, TX_TYPE, i32) -> ()>,
> = LazyLock::new(|| av1_rtcd_table().av1_fwd_txfm2d_32x32);
pub static av1_fwd_txfm2d_32x64: LazyLock<
    Option<unsafe extern "C-unwind" fn(*const i16, *mut i32, i32, TX_TYPE, i32) -> ()>,
> = LazyLock::new(|| av1_rtcd_table().av1_fwd_txfm2d_32x64);
pub static av1_fwd_txfm2d_32x8: LazyLock<
    Option<unsafe extern "C-unwind" fn(*const i16, *mut i32, i32, TX_TYPE, i32) -> ()>,
> = LazyLock::new(|| av1_rtcd_table().av1_fwd_txfm2d_32x8);
pub static av1_fwd_txfm2d_4x16: LazyLock<
    Option<unsafe extern "C-unwind" fn(*const i16, *mut i32, i32, TX_TYPE, i32) -> ()>,
> = LazyLock::new(|| av1_rtcd_table().av1_fwd_txfm2d_4x16);
pub static av1_fwd_txfm2d_4x4: LazyLock<
    Option<unsafe extern "C-unwind" fn(*const i16, *mut i32, i32, TX_TYPE, i32) -> ()>,
> = LazyLock::new(|| av1_rtcd_table().av1_fwd_txfm2d_4x4);
pub static av1_fwd_txfm2d_4x8: LazyLock<
    Option<unsafe extern "C-unwind" fn(*const i16, *mut i32, i32, TX_TYPE, i32) -> ()>,
> = LazyLock::new(|| av1_rtcd_table().av1_fwd_txfm2d_4x8);
pub static av1_fwd_txfm2d_64x16: LazyLock<
    Option<unsafe extern "C-unwind" fn(*const i16, *mut i32, i32, TX_TYPE, i32) -> ()>,
> = LazyLock::new(|| av1_rtcd_table().av1_fwd_txfm2d_64x16);
pub static av1_fwd_txfm2d_64x32: LazyLock<
    Option<unsafe extern "C-unwind" fn(*const i16, *mut i32, i32, TX_TYPE, i32) -> ()>,
> = LazyLock::new(|| av1_rtcd_table().av1_fwd_txfm2d_64x32);
pub static av1_fwd_txfm2d_64x64: LazyLock<
    Option<unsafe extern "C-unwind" fn(*const i16, *mut i32, i32, TX_TYPE, i32) -> ()>,
> = LazyLock::new(|| av1_rtcd_table().av1_fwd_txfm2d_64x64);
pub static av1_fwd_txfm2d_8x16: LazyLock<
    Option<unsafe extern "C-unwind" fn(*const i16, *mut i32, i32, TX_TYPE, i32) -> ()>,
> = LazyLock::new(|| av1_rtcd_table().av1_fwd_txfm2d_8x16);
pub static av1_fwd_txfm2d_8x32: LazyLock<
    Option<unsafe extern "C-unwind" fn(*const i16, *mut i32, i32, TX_TYPE, i32) -> ()>,
> = LazyLock::new(|| av1_rtcd_table().av1_fwd_txfm2d_8x32);
pub static av1_fwd_txfm2d_8x4: LazyLock<
    Option<unsafe extern "C-unwind" fn(*const i16, *mut i32, i32, TX_TYPE, i32) -> ()>,
> = LazyLock::new(|| av1_rtcd_table().av1_fwd_txfm2d_8x4);
pub static av1_fwd_txfm2d_8x8: LazyLock<
    Option<unsafe extern "C-unwind" fn(*const i16, *mut i32, i32, TX_TYPE, i32) -> ()>,
> = LazyLock::new(|| av1_rtcd_table().av1_fwd_txfm2d_8x8);
pub static av1_fwht4x4: LazyLock<
    Option<unsafe extern "C-unwind" fn(*const i16, *mut tran_low_t, i32) -> ()>,
> = LazyLock::new(|| av1_rtcd_table().av1_fwht4x4);
pub static av1_get_horver_correlation_full: LazyLock<
    Option<unsafe extern "C-unwind" fn(*const i16, i32, i32, i32, *mut f32, *mut f32) -> ()>,
> = LazyLock::new(|| av1_rtcd_table().av1_get_horver_correlation_full);
pub static av1_get_nz_map_contexts: LazyLock<
    Option<
        unsafe extern "C-unwind" fn(*const u8, *const i16, i32, TX_SIZE, TX_CLASS, *mut i8) -> (),
    >,
> = LazyLock::new(|| av1_rtcd_table().av1_get_nz_map_contexts);
pub static av1_highbd_block_error: LazyLock<
    Option<
        unsafe extern "C-unwind" fn(
            *const tran_low_t,
            *const tran_low_t,
            isize,
            *mut i64,
            i32,
        ) -> i64,
    >,
> = LazyLock::new(|| av1_rtcd_table().av1_highbd_block_error);
pub static av1_highbd_dr_prediction_z1: LazyLock<
    Option<
        unsafe extern "C-unwind" fn(
            *mut u16,
            isize,
            i32,
            i32,
            *const u16,
            *const u16,
            i32,
            i32,
            i32,
            i32,
        ) -> (),
    >,
> = LazyLock::new(|| av1_rtcd_table().av1_highbd_dr_prediction_z1);
pub static av1_highbd_dr_prediction_z2: LazyLock<
    Option<
        unsafe extern "C-unwind" fn(
            *mut u16,
            isize,
            i32,
            i32,
            *const u16,
            *const u16,
            i32,
            i32,
            i32,
            i32,
            i32,
        ) -> (),
    >,
> = LazyLock::new(|| av1_rtcd_table().av1_highbd_dr_prediction_z2);
pub static av1_highbd_dr_prediction_z3: LazyLock<
    Option<
        unsafe extern "C-unwind" fn(
            *mut u16,
            isize,
            i32,
            i32,
            *const u16,
            *const u16,
            i32,
            i32,
            i32,
            i32,
        ) -> (),
    >,
> = LazyLock::new(|| av1_rtcd_table().av1_highbd_dr_prediction_z3);
pub static av1_highbd_filter_intra_edge: LazyLock<
    Option<unsafe extern "C-unwind" fn(*mut u16, i32, i32) -> ()>,
> = LazyLock::new(|| av1_rtcd_table().av1_highbd_filter_intra_edge);
pub static av1_highbd_inv_txfm_add: LazyLock<
    Option<unsafe extern "C-unwind" fn(*const tran_low_t, *mut u8, i32, *const TxfmParam) -> ()>,
> = LazyLock::new(|| av1_rtcd_table().av1_highbd_inv_txfm_add);
pub static av1_highbd_quantize_fp: LazyLock<
    Option<
        unsafe extern "C-unwind" fn(
            *const tran_low_t,
            isize,
            *const i16,
            *const i16,
            *const i16,
            *const i16,
            *mut tran_low_t,
            *mut tran_low_t,
            *const i16,
            *mut u16,
            *const i16,
            *const i16,
            i32,
        ) -> (),
    >,
> = LazyLock::new(|| av1_rtcd_table().av1_highbd_quantize_fp);
pub static av1_highbd_upsample_intra_edge: LazyLock<
    Option<unsafe extern "C-unwind" fn(*mut u16, i32, i32) -> ()>,
> = LazyLock::new(|| av1_rtcd_table().av1_highbd_upsample_intra_edge);
pub static av1_highbd_wiener_convolve_add_src: LazyLock<
    Option<
        unsafe extern "C-unwind" fn(
            *const u8,
            isize,
            *mut u8,
            isize,
            *const i16,
            i32,
            *const i16,
            i32,
            i32,
            i32,
            *const WienerConvolveParams,
            i32,
        ) -> (),
    >,
> = LazyLock::new(|| av1_rtcd_table().av1_highbd_wiener_convolve_add_src);
#[cfg(target_arch = "x86_64")]
pub static av1_interp_cubic_rate_dist: LazyLock<
    Option<unsafe extern "C-unwind" fn(*const f64, *const f64, f64, *mut f64) -> ()>,
> = LazyLock::new(|| av1_rtcd_table().av1_interp_cubic_rate_dist);
pub static av1_inv_txfm_add: LazyLock<
    Option<unsafe extern "C-unwind" fn(*const tran_low_t, *mut u8, i32, *const TxfmParam) -> ()>,
> = LazyLock::new(|| av1_rtcd_table().av1_inv_txfm_add);
pub static av1_lowbd_fwd_txfm: LazyLock<
    Option<unsafe extern "C-unwind" fn(*const i16, *mut tran_low_t, i32, *mut TxfmParam) -> ()>,
> = LazyLock::new(|| av1_rtcd_table().av1_lowbd_fwd_txfm);
#[cfg(target_arch = "x86_64")]
pub static av1_nn_fast_softmax_16: LazyLock<
    Option<unsafe extern "C-unwind" fn(*const f32, *mut f32) -> ()>,
> = LazyLock::new(|| av1_rtcd_table().av1_nn_fast_softmax_16);
pub static av1_nn_predict: LazyLock<
    Option<unsafe extern "C-unwind" fn(*const f32, *const NN_CONFIG, i32, *mut f32) -> ()>,
> = LazyLock::new(|| av1_rtcd_table().av1_nn_predict);
pub static av1_quantize_fp: LazyLock<
    Option<
        unsafe extern "C-unwind" fn(
            *const tran_low_t,
            isize,
            *const i16,
            *const i16,
            *const i16,
            *const i16,
            *mut tran_low_t,
            *mut tran_low_t,
            *const i16,
            *mut u16,
            *const i16,
            *const i16,
        ) -> (),
    >,
> = LazyLock::new(|| av1_rtcd_table().av1_quantize_fp);
pub static av1_quantize_fp_32x32: LazyLock<
    Option<
        unsafe extern "C-unwind" fn(
            *const tran_low_t,
            isize,
            *const i16,
            *const i16,
            *const i16,
            *const i16,
            *mut tran_low_t,
            *mut tran_low_t,
            *const i16,
            *mut u16,
            *const i16,
            *const i16,
        ) -> (),
    >,
> = LazyLock::new(|| av1_rtcd_table().av1_quantize_fp_32x32);
pub static av1_quantize_fp_64x64: LazyLock<
    Option<
        unsafe extern "C-unwind" fn(
            *const tran_low_t,
            isize,
            *const i16,
            *const i16,
            *const i16,
            *const i16,
            *mut tran_low_t,
            *mut tran_low_t,
            *const i16,
            *mut u16,
            *const i16,
            *const i16,
        ) -> (),
    >,
> = LazyLock::new(|| av1_rtcd_table().av1_quantize_fp_64x64);
pub static av1_quantize_lp: LazyLock<
    Option<
        unsafe extern "C-unwind" fn(
            *const i16,
            isize,
            *const i16,
            *const i16,
            *mut i16,
            *mut i16,
            *const i16,
            *mut u16,
            *const i16,
            *const i16,
        ) -> (),
    >,
> = LazyLock::new(|| av1_rtcd_table().av1_quantize_lp);
pub static av1_round_shift_array: LazyLock<
    Option<unsafe extern "C-unwind" fn(*mut i32, i32, i32) -> ()>,
> = LazyLock::new(|| av1_rtcd_table().av1_round_shift_array);
pub static av1_selfguided_restoration: LazyLock<
    Option<
        unsafe extern "C-unwind" fn(
            *const u8,
            i32,
            i32,
            i32,
            *mut i32,
            *mut i32,
            i32,
            i32,
            i32,
            i32,
        ) -> i32,
    >,
> = LazyLock::new(|| av1_rtcd_table().av1_selfguided_restoration);
pub static av1_txb_init_levels: LazyLock<
    Option<unsafe extern "C-unwind" fn(*const tran_low_t, i32, i32, *mut u8) -> ()>,
> = LazyLock::new(|| av1_rtcd_table().av1_txb_init_levels);
pub static av1_upsample_intra_edge: LazyLock<
    Option<unsafe extern "C-unwind" fn(*mut u8, i32) -> ()>,
> = LazyLock::new(|| av1_rtcd_table().av1_upsample_intra_edge);
pub static av1_wiener_convolve_add_src: LazyLock<
    Option<
        unsafe extern "C-unwind" fn(
            *const u8,
            isize,
            *mut u8,
            isize,
            *const i16,
            i32,
            *const i16,
            i32,
            i32,
            i32,
            *const WienerConvolveParams,
        ) -> (),
    >,
> = LazyLock::new(|| av1_rtcd_table().av1_wiener_convolve_add_src);
pub static cdef_copy_rect8_16bit_to_16bit: LazyLock<
    Option<unsafe extern "C-unwind" fn(*mut u16, i32, *const u16, i32, i32, i32) -> ()>,
> = LazyLock::new(|| av1_rtcd_table().cdef_copy_rect8_16bit_to_16bit);
pub static cdef_copy_rect8_8bit_to_16bit: LazyLock<
    Option<unsafe extern "C-unwind" fn(*mut u16, i32, *const u8, i32, i32, i32) -> ()>,
> = LazyLock::new(|| av1_rtcd_table().cdef_copy_rect8_8bit_to_16bit);
pub static cdef_filter_16_0: LazyLock<
    Option<
        unsafe extern "C-unwind" fn(
            *mut core::ffi::c_void,
            i32,
            *const u16,
            i32,
            i32,
            i32,
            i32,
            i32,
            i32,
            i32,
            i32,
        ) -> (),
    >,
> = LazyLock::new(|| av1_rtcd_table().cdef_filter_16_0);
pub static cdef_filter_16_1: LazyLock<
    Option<
        unsafe extern "C-unwind" fn(
            *mut core::ffi::c_void,
            i32,
            *const u16,
            i32,
            i32,
            i32,
            i32,
            i32,
            i32,
            i32,
            i32,
        ) -> (),
    >,
> = LazyLock::new(|| av1_rtcd_table().cdef_filter_16_1);
pub static cdef_filter_16_2: LazyLock<
    Option<
        unsafe extern "C-unwind" fn(
            *mut core::ffi::c_void,
            i32,
            *const u16,
            i32,
            i32,
            i32,
            i32,
            i32,
            i32,
            i32,
            i32,
        ) -> (),
    >,
> = LazyLock::new(|| av1_rtcd_table().cdef_filter_16_2);
pub static cdef_filter_16_3: LazyLock<
    Option<
        unsafe extern "C-unwind" fn(
            *mut core::ffi::c_void,
            i32,
            *const u16,
            i32,
            i32,
            i32,
            i32,
            i32,
            i32,
            i32,
            i32,
        ) -> (),
    >,
> = LazyLock::new(|| av1_rtcd_table().cdef_filter_16_3);
pub static cdef_filter_8_0: LazyLock<
    Option<
        unsafe extern "C-unwind" fn(
            *mut core::ffi::c_void,
            i32,
            *const u16,
            i32,
            i32,
            i32,
            i32,
            i32,
            i32,
            i32,
            i32,
        ) -> (),
    >,
> = LazyLock::new(|| av1_rtcd_table().cdef_filter_8_0);
pub static cdef_filter_8_1: LazyLock<
    Option<
        unsafe extern "C-unwind" fn(
            *mut core::ffi::c_void,
            i32,
            *const u16,
            i32,
            i32,
            i32,
            i32,
            i32,
            i32,
            i32,
            i32,
        ) -> (),
    >,
> = LazyLock::new(|| av1_rtcd_table().cdef_filter_8_1);
pub static cdef_filter_8_2: LazyLock<
    Option<
        unsafe extern "C-unwind" fn(
            *mut core::ffi::c_void,
            i32,
            *const u16,
            i32,
            i32,
            i32,
            i32,
            i32,
            i32,
            i32,
            i32,
        ) -> (),
    >,
> = LazyLock::new(|| av1_rtcd_table().cdef_filter_8_2);
pub static cdef_filter_8_3: LazyLock<
    Option<
        unsafe extern "C-unwind" fn(
            *mut core::ffi::c_void,
            i32,
            *const u16,
            i32,
            i32,
            i32,
            i32,
            i32,
            i32,
            i32,
            i32,
        ) -> (),
    >,
> = LazyLock::new(|| av1_rtcd_table().cdef_filter_8_3);
pub static cdef_find_dir: LazyLock<
    Option<unsafe extern "C-unwind" fn(*const u16, i32, *mut i32, i32) -> i32>,
> = LazyLock::new(|| av1_rtcd_table().cdef_find_dir);
pub static cdef_find_dir_dual: LazyLock<
    Option<
        unsafe extern "C-unwind" fn(
            *const u16,
            *const u16,
            i32,
            *mut i32,
            *mut i32,
            i32,
            *mut i32,
            *mut i32,
        ) -> (),
    >,
> = LazyLock::new(|| av1_rtcd_table().cdef_find_dir_dual);
pub static cfl_get_luma_subsampling_420_hbd: LazyLock<
    Option<unsafe extern "C-unwind" fn(TX_SIZE) -> cfl_subsample_hbd_fn>,
> = LazyLock::new(|| av1_rtcd_table().cfl_get_luma_subsampling_420_hbd);
pub static cfl_get_luma_subsampling_420_lbd: LazyLock<
    Option<unsafe extern "C-unwind" fn(TX_SIZE) -> cfl_subsample_lbd_fn>,
> = LazyLock::new(|| av1_rtcd_table().cfl_get_luma_subsampling_420_lbd);
pub static cfl_get_luma_subsampling_422_hbd: LazyLock<
    Option<unsafe extern "C-unwind" fn(TX_SIZE) -> cfl_subsample_hbd_fn>,
> = LazyLock::new(|| av1_rtcd_table().cfl_get_luma_subsampling_422_hbd);
pub static cfl_get_luma_subsampling_422_lbd: LazyLock<
    Option<unsafe extern "C-unwind" fn(TX_SIZE) -> cfl_subsample_lbd_fn>,
> = LazyLock::new(|| av1_rtcd_table().cfl_get_luma_subsampling_422_lbd);
pub static cfl_get_luma_subsampling_444_hbd: LazyLock<
    Option<unsafe extern "C-unwind" fn(TX_SIZE) -> cfl_subsample_hbd_fn>,
> = LazyLock::new(|| av1_rtcd_table().cfl_get_luma_subsampling_444_hbd);
pub static cfl_get_luma_subsampling_444_lbd: LazyLock<
    Option<unsafe extern "C-unwind" fn(TX_SIZE) -> cfl_subsample_lbd_fn>,
> = LazyLock::new(|| av1_rtcd_table().cfl_get_luma_subsampling_444_lbd);
pub static cfl_get_predict_hbd_fn: LazyLock<
    Option<unsafe extern "C-unwind" fn(TX_SIZE) -> cfl_predict_hbd_fn>,
> = LazyLock::new(|| av1_rtcd_table().cfl_get_predict_hbd_fn);
pub static cfl_get_predict_lbd_fn: LazyLock<
    Option<unsafe extern "C-unwind" fn(TX_SIZE) -> cfl_predict_lbd_fn>,
> = LazyLock::new(|| av1_rtcd_table().cfl_get_predict_lbd_fn);
pub static cfl_get_subtract_average_fn: LazyLock<
    Option<unsafe extern "C-unwind" fn(TX_SIZE) -> cfl_subtract_average_fn>,
> = LazyLock::new(|| av1_rtcd_table().cfl_get_subtract_average_fn);

#[cfg(target_arch = "aarch64")]
fn setup_rtcd_internal() -> Av1Rtcd {
    let flags: i32 = aom_arm_cpu_caps();
    let mut rtcd = Av1Rtcd::default();
    rtcd.av1_apply_selfguided_restoration = Some(av1_apply_selfguided_restoration_c);
    if flags & HAS_NEON != 0 {
        rtcd.av1_apply_selfguided_restoration = Some(av1_apply_selfguided_restoration_neon);
    }
    rtcd.av1_block_error = Some(av1_block_error_c);
    if flags & HAS_NEON != 0 {
        rtcd.av1_block_error = Some(av1_block_error_neon);
    }
    rtcd.av1_block_error_lp = Some(av1_block_error_lp_c);
    if flags & HAS_NEON != 0 {
        rtcd.av1_block_error_lp = Some(av1_block_error_lp_neon);
    }
    rtcd.av1_cnn_convolve_no_maxpool_padding_valid =
        Some(av1_cnn_convolve_no_maxpool_padding_valid_c);
    if flags & HAS_NEON != 0 {
        rtcd.av1_cnn_convolve_no_maxpool_padding_valid =
            Some(av1_cnn_convolve_no_maxpool_padding_valid_neon);
    }
    rtcd.av1_dr_prediction_z1 = Some(av1_dr_prediction_z1_c);
    if flags & HAS_NEON != 0 {
        rtcd.av1_dr_prediction_z1 = Some(av1_dr_prediction_z1_neon);
    }
    rtcd.av1_dr_prediction_z2 = Some(av1_dr_prediction_z2_c);
    if flags & HAS_NEON != 0 {
        rtcd.av1_dr_prediction_z2 = Some(av1_dr_prediction_z2_neon);
    }
    rtcd.av1_dr_prediction_z3 = Some(av1_dr_prediction_z3_c);
    if flags & HAS_NEON != 0 {
        rtcd.av1_dr_prediction_z3 = Some(av1_dr_prediction_z3_neon);
    }
    rtcd.av1_filter_intra_edge = Some(av1_filter_intra_edge_c);
    if flags & HAS_NEON != 0 {
        rtcd.av1_filter_intra_edge = Some(av1_filter_intra_edge_neon);
    }
    rtcd.av1_filter_intra_predictor = Some(av1_filter_intra_predictor_c);
    if flags & HAS_NEON != 0 {
        rtcd.av1_filter_intra_predictor = Some(av1_filter_intra_predictor_neon);
    }
    rtcd.av1_fwd_txfm2d_16x16 = Some(av1_fwd_txfm2d_16x16_c);
    if flags & HAS_NEON != 0 {
        rtcd.av1_fwd_txfm2d_16x16 = Some(av1_fwd_txfm2d_16x16_neon);
    }
    rtcd.av1_fwd_txfm2d_16x32 = Some(av1_fwd_txfm2d_16x32_c);
    if flags & HAS_NEON != 0 {
        rtcd.av1_fwd_txfm2d_16x32 = Some(av1_fwd_txfm2d_16x32_neon);
    }
    rtcd.av1_fwd_txfm2d_16x4 = Some(av1_fwd_txfm2d_16x4_c);
    if flags & HAS_NEON != 0 {
        rtcd.av1_fwd_txfm2d_16x4 = Some(av1_fwd_txfm2d_16x4_neon);
    }
    rtcd.av1_fwd_txfm2d_16x64 = Some(av1_fwd_txfm2d_16x64_c);
    if flags & HAS_NEON != 0 {
        rtcd.av1_fwd_txfm2d_16x64 = Some(av1_fwd_txfm2d_16x64_neon);
    }
    rtcd.av1_fwd_txfm2d_16x8 = Some(av1_fwd_txfm2d_16x8_c);
    if flags & HAS_NEON != 0 {
        rtcd.av1_fwd_txfm2d_16x8 = Some(av1_fwd_txfm2d_16x8_neon);
    }
    rtcd.av1_fwd_txfm2d_32x16 = Some(av1_fwd_txfm2d_32x16_c);
    if flags & HAS_NEON != 0 {
        rtcd.av1_fwd_txfm2d_32x16 = Some(av1_fwd_txfm2d_32x16_neon);
    }
    rtcd.av1_fwd_txfm2d_32x32 = Some(av1_fwd_txfm2d_32x32_c);
    if flags & HAS_NEON != 0 {
        rtcd.av1_fwd_txfm2d_32x32 = Some(av1_fwd_txfm2d_32x32_neon);
    }
    rtcd.av1_fwd_txfm2d_32x64 = Some(av1_fwd_txfm2d_32x64_c);
    if flags & HAS_NEON != 0 {
        rtcd.av1_fwd_txfm2d_32x64 = Some(av1_fwd_txfm2d_32x64_neon);
    }
    rtcd.av1_fwd_txfm2d_32x8 = Some(av1_fwd_txfm2d_32x8_c);
    if flags & HAS_NEON != 0 {
        rtcd.av1_fwd_txfm2d_32x8 = Some(av1_fwd_txfm2d_32x8_neon);
    }
    rtcd.av1_fwd_txfm2d_4x16 = Some(av1_fwd_txfm2d_4x16_c);
    if flags & HAS_NEON != 0 {
        rtcd.av1_fwd_txfm2d_4x16 = Some(av1_fwd_txfm2d_4x16_neon);
    }
    rtcd.av1_fwd_txfm2d_4x4 = Some(av1_fwd_txfm2d_4x4_c);
    if flags & HAS_NEON != 0 {
        rtcd.av1_fwd_txfm2d_4x4 = Some(av1_fwd_txfm2d_4x4_neon);
    }
    rtcd.av1_fwd_txfm2d_4x8 = Some(av1_fwd_txfm2d_4x8_c);
    if flags & HAS_NEON != 0 {
        rtcd.av1_fwd_txfm2d_4x8 = Some(av1_fwd_txfm2d_4x8_neon);
    }
    rtcd.av1_fwd_txfm2d_64x16 = Some(av1_fwd_txfm2d_64x16_c);
    if flags & HAS_NEON != 0 {
        rtcd.av1_fwd_txfm2d_64x16 = Some(av1_fwd_txfm2d_64x16_neon);
    }
    rtcd.av1_fwd_txfm2d_64x32 = Some(av1_fwd_txfm2d_64x32_c);
    if flags & HAS_NEON != 0 {
        rtcd.av1_fwd_txfm2d_64x32 = Some(av1_fwd_txfm2d_64x32_neon);
    }
    rtcd.av1_fwd_txfm2d_64x64 = Some(av1_fwd_txfm2d_64x64_c);
    if flags & HAS_NEON != 0 {
        rtcd.av1_fwd_txfm2d_64x64 = Some(av1_fwd_txfm2d_64x64_neon);
    }
    rtcd.av1_fwd_txfm2d_8x16 = Some(av1_fwd_txfm2d_8x16_c);
    if flags & HAS_NEON != 0 {
        rtcd.av1_fwd_txfm2d_8x16 = Some(av1_fwd_txfm2d_8x16_neon);
    }
    rtcd.av1_fwd_txfm2d_8x32 = Some(av1_fwd_txfm2d_8x32_c);
    if flags & HAS_NEON != 0 {
        rtcd.av1_fwd_txfm2d_8x32 = Some(av1_fwd_txfm2d_8x32_neon);
    }
    rtcd.av1_fwd_txfm2d_8x4 = Some(av1_fwd_txfm2d_8x4_c);
    if flags & HAS_NEON != 0 {
        rtcd.av1_fwd_txfm2d_8x4 = Some(av1_fwd_txfm2d_8x4_neon);
    }
    rtcd.av1_fwd_txfm2d_8x8 = Some(av1_fwd_txfm2d_8x8_c);
    if flags & HAS_NEON != 0 {
        rtcd.av1_fwd_txfm2d_8x8 = Some(av1_fwd_txfm2d_8x8_neon);
    }
    rtcd.av1_fwht4x4 = Some(av1_fwht4x4_c);
    if flags & HAS_NEON != 0 {
        rtcd.av1_fwht4x4 = Some(av1_fwht4x4_neon);
    }
    rtcd.av1_get_horver_correlation_full = Some(av1_get_horver_correlation_full_c);
    if flags & HAS_NEON != 0 {
        rtcd.av1_get_horver_correlation_full = Some(av1_get_horver_correlation_full_neon);
    }
    rtcd.av1_get_nz_map_contexts = Some(av1_get_nz_map_contexts_c);
    if flags & HAS_NEON != 0 {
        rtcd.av1_get_nz_map_contexts = Some(av1_get_nz_map_contexts_neon);
    }
    rtcd.av1_highbd_block_error = Some(av1_highbd_block_error_c);
    if flags & HAS_NEON != 0 {
        rtcd.av1_highbd_block_error = Some(av1_highbd_block_error_neon);
    }
    rtcd.av1_highbd_dr_prediction_z1 = Some(av1_highbd_dr_prediction_z1_c);
    if flags & HAS_NEON != 0 {
        rtcd.av1_highbd_dr_prediction_z1 = Some(av1_highbd_dr_prediction_z1_neon);
    }
    rtcd.av1_highbd_dr_prediction_z2 = Some(av1_highbd_dr_prediction_z2_c);
    if flags & HAS_NEON != 0 {
        rtcd.av1_highbd_dr_prediction_z2 = Some(av1_highbd_dr_prediction_z2_neon);
    }
    rtcd.av1_highbd_dr_prediction_z3 = Some(av1_highbd_dr_prediction_z3_c);
    if flags & HAS_NEON != 0 {
        rtcd.av1_highbd_dr_prediction_z3 = Some(av1_highbd_dr_prediction_z3_neon);
    }
    rtcd.av1_highbd_filter_intra_edge = Some(av1_highbd_filter_intra_edge_c);
    if flags & HAS_NEON != 0 {
        rtcd.av1_highbd_filter_intra_edge = Some(av1_highbd_filter_intra_edge_neon);
    }
    rtcd.av1_highbd_inv_txfm_add = Some(av1_highbd_inv_txfm_add_c);
    if flags & HAS_NEON != 0 {
        rtcd.av1_highbd_inv_txfm_add = Some(av1_highbd_inv_txfm_add_neon);
    }
    rtcd.av1_highbd_quantize_fp = Some(av1_highbd_quantize_fp_c);
    if flags & HAS_NEON != 0 {
        rtcd.av1_highbd_quantize_fp = Some(av1_highbd_quantize_fp_neon);
    }
    rtcd.av1_highbd_upsample_intra_edge = Some(av1_highbd_upsample_intra_edge_c);
    if flags & HAS_NEON != 0 {
        rtcd.av1_highbd_upsample_intra_edge = Some(av1_highbd_upsample_intra_edge_neon);
    }
    rtcd.av1_highbd_wiener_convolve_add_src = Some(av1_highbd_wiener_convolve_add_src_c);
    if flags & HAS_NEON != 0 {
        rtcd.av1_highbd_wiener_convolve_add_src = Some(av1_highbd_wiener_convolve_add_src_neon);
    }
    rtcd.av1_inv_txfm_add = Some(av1_inv_txfm_add_c);
    if flags & HAS_NEON != 0 {
        rtcd.av1_inv_txfm_add = Some(av1_inv_txfm_add_neon);
    }
    rtcd.av1_lowbd_fwd_txfm = Some(av1_lowbd_fwd_txfm_c);
    if flags & HAS_NEON != 0 {
        rtcd.av1_lowbd_fwd_txfm = Some(av1_lowbd_fwd_txfm_neon);
    }
    rtcd.av1_nn_predict = Some(av1_nn_predict_c);
    if flags & HAS_NEON != 0 {
        rtcd.av1_nn_predict = Some(av1_nn_predict_neon);
    }
    rtcd.av1_quantize_fp = Some(av1_quantize_fp_c);
    if flags & HAS_NEON != 0 {
        rtcd.av1_quantize_fp = Some(av1_quantize_fp_neon);
    }
    rtcd.av1_quantize_fp_32x32 = Some(av1_quantize_fp_32x32_c);
    if flags & HAS_NEON != 0 {
        rtcd.av1_quantize_fp_32x32 = Some(av1_quantize_fp_32x32_neon);
    }
    rtcd.av1_quantize_fp_64x64 = Some(av1_quantize_fp_64x64_c);
    if flags & HAS_NEON != 0 {
        rtcd.av1_quantize_fp_64x64 = Some(av1_quantize_fp_64x64_neon);
    }
    rtcd.av1_quantize_lp = Some(av1_quantize_lp_c);
    if flags & HAS_NEON != 0 {
        rtcd.av1_quantize_lp = Some(av1_quantize_lp_neon);
    }
    rtcd.av1_round_shift_array = Some(av1_round_shift_array_c);
    if flags & HAS_NEON != 0 {
        rtcd.av1_round_shift_array = Some(av1_round_shift_array_neon);
    }
    rtcd.av1_selfguided_restoration = Some(av1_selfguided_restoration_c);
    if flags & HAS_NEON != 0 {
        rtcd.av1_selfguided_restoration = Some(av1_selfguided_restoration_neon);
    }
    rtcd.av1_txb_init_levels = Some(av1_txb_init_levels_c);
    if flags & HAS_NEON != 0 {
        rtcd.av1_txb_init_levels = Some(av1_txb_init_levels_neon);
    }
    rtcd.av1_upsample_intra_edge = Some(av1_upsample_intra_edge_c);
    if flags & HAS_NEON != 0 {
        rtcd.av1_upsample_intra_edge = Some(av1_upsample_intra_edge_neon);
    }
    rtcd.av1_wiener_convolve_add_src = Some(av1_wiener_convolve_add_src_c);
    if flags & HAS_NEON != 0 {
        rtcd.av1_wiener_convolve_add_src = Some(av1_wiener_convolve_add_src_neon);
    }
    rtcd.cdef_copy_rect8_16bit_to_16bit = Some(cdef_copy_rect8_16bit_to_16bit_c);
    if flags & HAS_NEON != 0 {
        rtcd.cdef_copy_rect8_16bit_to_16bit = Some(cdef_copy_rect8_16bit_to_16bit_neon);
    }
    rtcd.cdef_copy_rect8_8bit_to_16bit = Some(cdef_copy_rect8_8bit_to_16bit_c);
    if flags & HAS_NEON != 0 {
        rtcd.cdef_copy_rect8_8bit_to_16bit = Some(cdef_copy_rect8_8bit_to_16bit_neon);
    }
    rtcd.cdef_filter_16_0 = Some(cdef_filter_16_0_c);
    if flags & HAS_NEON != 0 {
        rtcd.cdef_filter_16_0 = Some(cdef_filter_16_0_neon);
    }
    rtcd.cdef_filter_16_1 = Some(cdef_filter_16_1_c);
    if flags & HAS_NEON != 0 {
        rtcd.cdef_filter_16_1 = Some(cdef_filter_16_1_neon);
    }
    rtcd.cdef_filter_16_2 = Some(cdef_filter_16_2_c);
    if flags & HAS_NEON != 0 {
        rtcd.cdef_filter_16_2 = Some(cdef_filter_16_2_neon);
    }
    rtcd.cdef_filter_16_3 = Some(cdef_filter_16_3_c);
    if flags & HAS_NEON != 0 {
        rtcd.cdef_filter_16_3 = Some(cdef_filter_16_3_neon);
    }
    rtcd.cdef_filter_8_0 = Some(cdef_filter_8_0_c);
    if flags & HAS_NEON != 0 {
        rtcd.cdef_filter_8_0 = Some(cdef_filter_8_0_neon);
    }
    rtcd.cdef_filter_8_1 = Some(cdef_filter_8_1_c);
    if flags & HAS_NEON != 0 {
        rtcd.cdef_filter_8_1 = Some(cdef_filter_8_1_neon);
    }
    rtcd.cdef_filter_8_2 = Some(cdef_filter_8_2_c);
    if flags & HAS_NEON != 0 {
        rtcd.cdef_filter_8_2 = Some(cdef_filter_8_2_neon);
    }
    rtcd.cdef_filter_8_3 = Some(cdef_filter_8_3_c);
    if flags & HAS_NEON != 0 {
        rtcd.cdef_filter_8_3 = Some(cdef_filter_8_3_neon);
    }
    rtcd.cdef_find_dir = Some(cdef_find_dir_c);
    if flags & HAS_NEON != 0 {
        rtcd.cdef_find_dir = Some(cdef_find_dir_neon);
    }
    rtcd.cdef_find_dir_dual = Some(cdef_find_dir_dual_c);
    if flags & HAS_NEON != 0 {
        rtcd.cdef_find_dir_dual = Some(cdef_find_dir_dual_neon);
    }
    rtcd.cfl_get_luma_subsampling_420_hbd = Some(cfl_get_luma_subsampling_420_hbd_c);
    if flags & HAS_NEON != 0 {
        rtcd.cfl_get_luma_subsampling_420_hbd = Some(cfl_get_luma_subsampling_420_hbd_neon);
    }
    rtcd.cfl_get_luma_subsampling_420_lbd = Some(cfl_get_luma_subsampling_420_lbd_c);
    if flags & HAS_NEON != 0 {
        rtcd.cfl_get_luma_subsampling_420_lbd = Some(cfl_get_luma_subsampling_420_lbd_neon);
    }
    rtcd.cfl_get_luma_subsampling_422_hbd = Some(cfl_get_luma_subsampling_422_hbd_c);
    if flags & HAS_NEON != 0 {
        rtcd.cfl_get_luma_subsampling_422_hbd = Some(cfl_get_luma_subsampling_422_hbd_neon);
    }
    rtcd.cfl_get_luma_subsampling_422_lbd = Some(cfl_get_luma_subsampling_422_lbd_c);
    if flags & HAS_NEON != 0 {
        rtcd.cfl_get_luma_subsampling_422_lbd = Some(cfl_get_luma_subsampling_422_lbd_neon);
    }
    rtcd.cfl_get_luma_subsampling_444_hbd = Some(cfl_get_luma_subsampling_444_hbd_c);
    if flags & HAS_NEON != 0 {
        rtcd.cfl_get_luma_subsampling_444_hbd = Some(cfl_get_luma_subsampling_444_hbd_neon);
    }
    rtcd.cfl_get_luma_subsampling_444_lbd = Some(cfl_get_luma_subsampling_444_lbd_c);
    if flags & HAS_NEON != 0 {
        rtcd.cfl_get_luma_subsampling_444_lbd = Some(cfl_get_luma_subsampling_444_lbd_neon);
    }
    rtcd.cfl_get_predict_hbd_fn = Some(cfl_get_predict_hbd_fn_c);
    if flags & HAS_NEON != 0 {
        rtcd.cfl_get_predict_hbd_fn = Some(cfl_get_predict_hbd_fn_neon);
    }
    rtcd.cfl_get_predict_lbd_fn = Some(cfl_get_predict_lbd_fn_c);
    if flags & HAS_NEON != 0 {
        rtcd.cfl_get_predict_lbd_fn = Some(cfl_get_predict_lbd_fn_neon);
    }
    rtcd.cfl_get_subtract_average_fn = Some(cfl_get_subtract_average_fn_c);
    if flags & HAS_NEON != 0 {
        rtcd.cfl_get_subtract_average_fn = Some(cfl_get_subtract_average_fn_neon);
    }
    rtcd
}

#[cfg(target_arch = "x86_64")]
fn setup_rtcd_internal() -> Av1Rtcd {
    let flags: i32 = x86_simd_caps();
    let mut rtcd = Av1Rtcd::default();
    rtcd.av1_apply_selfguided_restoration = Some(av1_apply_selfguided_restoration_c);
    if flags & HAS_SSE4_1 != 0 {
        rtcd.av1_apply_selfguided_restoration = Some(av1_apply_selfguided_restoration_sse4_1);
    }
    if flags & HAS_AVX2 != 0 {
        rtcd.av1_apply_selfguided_restoration = Some(av1_apply_selfguided_restoration_avx2);
    }
    rtcd.av1_block_error = Some(av1_block_error_c);
    if flags & HAS_AVX2 != 0 {
        rtcd.av1_block_error = Some(av1_block_error_avx2);
    }
    rtcd.av1_block_error_lp = Some(av1_block_error_lp_c);
    if flags & HAS_AVX2 != 0 {
        rtcd.av1_block_error_lp = Some(av1_block_error_lp_avx2);
    }
    rtcd.av1_cnn_convolve_no_maxpool_padding_valid =
        Some(av1_cnn_convolve_no_maxpool_padding_valid_c);
    if flags & HAS_AVX2 != 0 {
        rtcd.av1_cnn_convolve_no_maxpool_padding_valid =
            Some(av1_cnn_convolve_no_maxpool_padding_valid_avx2);
    }
    rtcd.av1_dr_prediction_z1 = Some(av1_dr_prediction_z1_c);
    if flags & HAS_SSE4_1 != 0 {
        rtcd.av1_dr_prediction_z1 = Some(av1_dr_prediction_z1_sse4_1);
    }
    if flags & HAS_AVX2 != 0 {
        rtcd.av1_dr_prediction_z1 = Some(av1_dr_prediction_z1_avx2);
    }
    rtcd.av1_dr_prediction_z2 = Some(av1_dr_prediction_z2_c);
    if flags & HAS_SSE4_1 != 0 {
        rtcd.av1_dr_prediction_z2 = Some(av1_dr_prediction_z2_sse4_1);
    }
    if flags & HAS_AVX2 != 0 {
        rtcd.av1_dr_prediction_z2 = Some(av1_dr_prediction_z2_avx2);
    }
    rtcd.av1_dr_prediction_z3 = Some(av1_dr_prediction_z3_c);
    if flags & HAS_SSE4_1 != 0 {
        rtcd.av1_dr_prediction_z3 = Some(av1_dr_prediction_z3_sse4_1);
    }
    if flags & HAS_AVX2 != 0 {
        rtcd.av1_dr_prediction_z3 = Some(av1_dr_prediction_z3_avx2);
    }
    rtcd.av1_filter_intra_edge = Some(av1_filter_intra_edge_c);
    if flags & HAS_SSE4_1 != 0 {
        rtcd.av1_filter_intra_edge = Some(av1_filter_intra_edge_sse4_1);
    }
    rtcd.av1_filter_intra_predictor = Some(av1_filter_intra_predictor_c);
    if flags & HAS_SSE4_1 != 0 {
        rtcd.av1_filter_intra_predictor = Some(av1_filter_intra_predictor_sse4_1);
    }
    rtcd.av1_fwd_txfm2d_16x16 = Some(av1_fwd_txfm2d_16x16_c);
    if flags & HAS_SSE4_1 != 0 {
        rtcd.av1_fwd_txfm2d_16x16 = Some(av1_fwd_txfm2d_16x16_sse4_1);
    }
    if flags & HAS_AVX2 != 0 {
        rtcd.av1_fwd_txfm2d_16x16 = Some(av1_fwd_txfm2d_16x16_avx2);
    }
    rtcd.av1_fwd_txfm2d_16x32 = Some(av1_fwd_txfm2d_16x32_c);
    if flags & HAS_SSE4_1 != 0 {
        rtcd.av1_fwd_txfm2d_16x32 = Some(av1_fwd_txfm2d_16x32_sse4_1);
    }
    rtcd.av1_fwd_txfm2d_16x4 = Some(av1_fwd_txfm2d_16x4_c);
    if flags & HAS_SSE4_1 != 0 {
        rtcd.av1_fwd_txfm2d_16x4 = Some(av1_fwd_txfm2d_16x4_sse4_1);
    }
    rtcd.av1_fwd_txfm2d_16x64 = Some(av1_fwd_txfm2d_16x64_c);
    if flags & HAS_SSE4_1 != 0 {
        rtcd.av1_fwd_txfm2d_16x64 = Some(av1_fwd_txfm2d_16x64_sse4_1);
    }
    rtcd.av1_fwd_txfm2d_16x8 = Some(av1_fwd_txfm2d_16x8_c);
    if flags & HAS_SSE4_1 != 0 {
        rtcd.av1_fwd_txfm2d_16x8 = Some(av1_fwd_txfm2d_16x8_sse4_1);
    }
    if flags & HAS_AVX2 != 0 {
        rtcd.av1_fwd_txfm2d_16x8 = Some(av1_fwd_txfm2d_16x8_avx2);
    }
    rtcd.av1_fwd_txfm2d_32x16 = Some(av1_fwd_txfm2d_32x16_c);
    if flags & HAS_SSE4_1 != 0 {
        rtcd.av1_fwd_txfm2d_32x16 = Some(av1_fwd_txfm2d_32x16_sse4_1);
    }
    rtcd.av1_fwd_txfm2d_32x32 = Some(av1_fwd_txfm2d_32x32_c);
    if flags & HAS_SSE4_1 != 0 {
        rtcd.av1_fwd_txfm2d_32x32 = Some(av1_fwd_txfm2d_32x32_sse4_1);
    }
    if flags & HAS_AVX2 != 0 {
        rtcd.av1_fwd_txfm2d_32x32 = Some(av1_fwd_txfm2d_32x32_avx2);
    }
    rtcd.av1_fwd_txfm2d_32x64 = Some(av1_fwd_txfm2d_32x64_c);
    if flags & HAS_SSE4_1 != 0 {
        rtcd.av1_fwd_txfm2d_32x64 = Some(av1_fwd_txfm2d_32x64_sse4_1);
    }
    rtcd.av1_fwd_txfm2d_32x8 = Some(av1_fwd_txfm2d_32x8_c);
    if flags & HAS_SSE4_1 != 0 {
        rtcd.av1_fwd_txfm2d_32x8 = Some(av1_fwd_txfm2d_32x8_sse4_1);
    }
    rtcd.av1_fwd_txfm2d_4x16 = Some(av1_fwd_txfm2d_4x16_c);
    if flags & HAS_SSE4_1 != 0 {
        rtcd.av1_fwd_txfm2d_4x16 = Some(av1_fwd_txfm2d_4x16_sse4_1);
    }
    rtcd.av1_fwd_txfm2d_4x4 = Some(av1_fwd_txfm2d_4x4_c);
    if flags & HAS_SSE4_1 != 0 {
        rtcd.av1_fwd_txfm2d_4x4 = Some(av1_fwd_txfm2d_4x4_sse4_1);
    }
    rtcd.av1_fwd_txfm2d_4x8 = Some(av1_fwd_txfm2d_4x8_c);
    if flags & HAS_SSE4_1 != 0 {
        rtcd.av1_fwd_txfm2d_4x8 = Some(av1_fwd_txfm2d_4x8_sse4_1);
    }
    rtcd.av1_fwd_txfm2d_64x16 = Some(av1_fwd_txfm2d_64x16_c);
    if flags & HAS_SSE4_1 != 0 {
        rtcd.av1_fwd_txfm2d_64x16 = Some(av1_fwd_txfm2d_64x16_sse4_1);
    }
    rtcd.av1_fwd_txfm2d_64x32 = Some(av1_fwd_txfm2d_64x32_c);
    if flags & HAS_SSE4_1 != 0 {
        rtcd.av1_fwd_txfm2d_64x32 = Some(av1_fwd_txfm2d_64x32_sse4_1);
    }
    rtcd.av1_fwd_txfm2d_64x64 = Some(av1_fwd_txfm2d_64x64_c);
    if flags & HAS_SSE4_1 != 0 {
        rtcd.av1_fwd_txfm2d_64x64 = Some(av1_fwd_txfm2d_64x64_sse4_1);
    }
    if flags & HAS_AVX2 != 0 {
        rtcd.av1_fwd_txfm2d_64x64 = Some(av1_fwd_txfm2d_64x64_avx2);
    }
    rtcd.av1_fwd_txfm2d_8x16 = Some(av1_fwd_txfm2d_8x16_c);
    if flags & HAS_SSE4_1 != 0 {
        rtcd.av1_fwd_txfm2d_8x16 = Some(av1_fwd_txfm2d_8x16_sse4_1);
    }
    if flags & HAS_AVX2 != 0 {
        rtcd.av1_fwd_txfm2d_8x16 = Some(av1_fwd_txfm2d_8x16_avx2);
    }
    rtcd.av1_fwd_txfm2d_8x32 = Some(av1_fwd_txfm2d_8x32_c);
    if flags & HAS_SSE4_1 != 0 {
        rtcd.av1_fwd_txfm2d_8x32 = Some(av1_fwd_txfm2d_8x32_sse4_1);
    }
    rtcd.av1_fwd_txfm2d_8x4 = Some(av1_fwd_txfm2d_8x4_c);
    if flags & HAS_SSE4_1 != 0 {
        rtcd.av1_fwd_txfm2d_8x4 = Some(av1_fwd_txfm2d_8x4_sse4_1);
    }
    rtcd.av1_fwd_txfm2d_8x8 = Some(av1_fwd_txfm2d_8x8_c);
    if flags & HAS_SSE4_1 != 0 {
        rtcd.av1_fwd_txfm2d_8x8 = Some(av1_fwd_txfm2d_8x8_sse4_1);
    }
    if flags & HAS_AVX2 != 0 {
        rtcd.av1_fwd_txfm2d_8x8 = Some(av1_fwd_txfm2d_8x8_avx2);
    }
    rtcd.av1_fwht4x4 = Some(av1_fwht4x4_c);
    if flags & HAS_SSE4_1 != 0 {
        rtcd.av1_fwht4x4 = Some(av1_fwht4x4_sse4_1);
    }
    rtcd.av1_get_horver_correlation_full = Some(av1_get_horver_correlation_full_c);
    if flags & HAS_SSE4_1 != 0 {
        rtcd.av1_get_horver_correlation_full = Some(av1_get_horver_correlation_full_sse4_1);
    }
    if flags & HAS_AVX2 != 0 {
        rtcd.av1_get_horver_correlation_full = Some(av1_get_horver_correlation_full_avx2);
    }
    rtcd.av1_get_nz_map_contexts = Some(av1_get_nz_map_contexts_c);
    if flags & HAS_SSE2 != 0 {
        rtcd.av1_get_nz_map_contexts = Some(av1_get_nz_map_contexts_sse2);
    }
    rtcd.av1_highbd_block_error = Some(av1_highbd_block_error_c);
    if flags & HAS_AVX2 != 0 {
        rtcd.av1_highbd_block_error = Some(av1_highbd_block_error_avx2);
    }
    rtcd.av1_highbd_dr_prediction_z1 = Some(av1_highbd_dr_prediction_z1_c);
    if flags & HAS_AVX2 != 0 {
        rtcd.av1_highbd_dr_prediction_z1 = Some(av1_highbd_dr_prediction_z1_avx2);
    }
    rtcd.av1_highbd_dr_prediction_z2 = Some(av1_highbd_dr_prediction_z2_c);
    if flags & HAS_AVX2 != 0 {
        rtcd.av1_highbd_dr_prediction_z2 = Some(av1_highbd_dr_prediction_z2_avx2);
    }
    rtcd.av1_highbd_dr_prediction_z3 = Some(av1_highbd_dr_prediction_z3_c);
    if flags & HAS_AVX2 != 0 {
        rtcd.av1_highbd_dr_prediction_z3 = Some(av1_highbd_dr_prediction_z3_avx2);
    }
    rtcd.av1_highbd_filter_intra_edge = Some(av1_highbd_filter_intra_edge_c);
    if flags & HAS_SSE4_1 != 0 {
        rtcd.av1_highbd_filter_intra_edge = Some(av1_highbd_filter_intra_edge_sse4_1);
    }
    rtcd.av1_highbd_inv_txfm_add = Some(av1_highbd_inv_txfm_add_c);
    if flags & HAS_SSE4_1 != 0 {
        rtcd.av1_highbd_inv_txfm_add = Some(av1_highbd_inv_txfm_add_sse4_1);
    }
    if flags & HAS_AVX2 != 0 {
        rtcd.av1_highbd_inv_txfm_add = Some(av1_highbd_inv_txfm_add_avx2);
    }
    rtcd.av1_highbd_quantize_fp = Some(av1_highbd_quantize_fp_c);
    if flags & HAS_SSE4_1 != 0 {
        rtcd.av1_highbd_quantize_fp = Some(av1_highbd_quantize_fp_sse4_1);
    }
    if flags & HAS_AVX2 != 0 {
        rtcd.av1_highbd_quantize_fp = Some(av1_highbd_quantize_fp_avx2);
    }
    rtcd.av1_highbd_upsample_intra_edge = Some(av1_highbd_upsample_intra_edge_c);
    if flags & HAS_SSE4_1 != 0 {
        rtcd.av1_highbd_upsample_intra_edge = Some(av1_highbd_upsample_intra_edge_sse4_1);
    }
    rtcd.av1_highbd_wiener_convolve_add_src = Some(av1_highbd_wiener_convolve_add_src_c);
    if flags & HAS_SSSE3 != 0 {
        rtcd.av1_highbd_wiener_convolve_add_src = Some(av1_highbd_wiener_convolve_add_src_ssse3);
    }
    if flags & HAS_AVX2 != 0 {
        rtcd.av1_highbd_wiener_convolve_add_src = Some(av1_highbd_wiener_convolve_add_src_avx2);
    }
    rtcd.av1_interp_cubic_rate_dist = Some(av1_interp_cubic_rate_dist_c);
    if flags & HAS_SSE2 != 0 {
        rtcd.av1_interp_cubic_rate_dist = Some(av1_interp_cubic_rate_dist_sse2);
    }
    rtcd.av1_inv_txfm_add = Some(av1_inv_txfm_add_c);
    if flags & HAS_SSSE3 != 0 {
        rtcd.av1_inv_txfm_add = Some(av1_inv_txfm_add_ssse3);
    }
    if flags & HAS_AVX2 != 0 {
        rtcd.av1_inv_txfm_add = Some(av1_inv_txfm_add_avx2);
    }
    rtcd.av1_lowbd_fwd_txfm = Some(av1_lowbd_fwd_txfm_c);
    if flags & HAS_SSE4_1 != 0 {
        rtcd.av1_lowbd_fwd_txfm = Some(av1_lowbd_fwd_txfm_sse4_1);
    }
    if flags & HAS_AVX2 != 0 {
        rtcd.av1_lowbd_fwd_txfm = Some(av1_lowbd_fwd_txfm_avx2);
    }
    rtcd.av1_nn_fast_softmax_16 = Some(av1_nn_fast_softmax_16_c);
    if flags & HAS_SSE3 != 0 {
        rtcd.av1_nn_fast_softmax_16 = Some(av1_nn_fast_softmax_16_sse3);
    }
    rtcd.av1_nn_predict = Some(av1_nn_predict_c);
    if flags & HAS_SSE3 != 0 {
        rtcd.av1_nn_predict = Some(av1_nn_predict_sse3);
    }
    if flags & HAS_AVX2 != 0 {
        rtcd.av1_nn_predict = Some(av1_nn_predict_avx2);
    }
    rtcd.av1_quantize_fp = Some(av1_quantize_fp_c);
    if flags & HAS_SSE2 != 0 {
        rtcd.av1_quantize_fp = Some(av1_quantize_fp_sse2);
    }
    if flags & HAS_AVX2 != 0 {
        rtcd.av1_quantize_fp = Some(av1_quantize_fp_avx2);
    }
    rtcd.av1_quantize_fp_32x32 = Some(av1_quantize_fp_32x32_c);
    if flags & HAS_AVX2 != 0 {
        rtcd.av1_quantize_fp_32x32 = Some(av1_quantize_fp_32x32_avx2);
    }
    rtcd.av1_quantize_fp_64x64 = Some(av1_quantize_fp_64x64_c);
    if flags & HAS_AVX2 != 0 {
        rtcd.av1_quantize_fp_64x64 = Some(av1_quantize_fp_64x64_avx2);
    }
    rtcd.av1_quantize_lp = Some(av1_quantize_lp_c);
    if flags & HAS_SSE2 != 0 {
        rtcd.av1_quantize_lp = Some(av1_quantize_lp_sse2);
    }
    if flags & HAS_AVX2 != 0 {
        rtcd.av1_quantize_lp = Some(av1_quantize_lp_avx2);
    }
    rtcd.av1_round_shift_array = Some(av1_round_shift_array_c);
    if flags & HAS_SSE4_1 != 0 {
        rtcd.av1_round_shift_array = Some(av1_round_shift_array_sse4_1);
    }
    rtcd.av1_selfguided_restoration = Some(av1_selfguided_restoration_c);
    if flags & HAS_SSE4_1 != 0 {
        rtcd.av1_selfguided_restoration = Some(av1_selfguided_restoration_sse4_1);
    }
    if flags & HAS_AVX2 != 0 {
        rtcd.av1_selfguided_restoration = Some(av1_selfguided_restoration_avx2);
    }
    rtcd.av1_txb_init_levels = Some(av1_txb_init_levels_c);
    if flags & HAS_SSE4_1 != 0 {
        rtcd.av1_txb_init_levels = Some(av1_txb_init_levels_sse4_1);
    }
    if flags & HAS_AVX2 != 0 {
        rtcd.av1_txb_init_levels = Some(av1_txb_init_levels_avx2);
    }
    rtcd.av1_upsample_intra_edge = Some(av1_upsample_intra_edge_c);
    if flags & HAS_SSE4_1 != 0 {
        rtcd.av1_upsample_intra_edge = Some(av1_upsample_intra_edge_sse4_1);
    }
    rtcd.av1_wiener_convolve_add_src = Some(av1_wiener_convolve_add_src_c);
    if flags & HAS_SSE2 != 0 {
        rtcd.av1_wiener_convolve_add_src = Some(av1_wiener_convolve_add_src_sse2);
    }
    if flags & HAS_AVX2 != 0 {
        rtcd.av1_wiener_convolve_add_src = Some(av1_wiener_convolve_add_src_avx2);
    }
    rtcd.cdef_copy_rect8_16bit_to_16bit = Some(cdef_copy_rect8_16bit_to_16bit_c);
    if flags & HAS_SSE4_1 != 0 {
        rtcd.cdef_copy_rect8_16bit_to_16bit = Some(cdef_copy_rect8_16bit_to_16bit_sse4_1);
    }
    if flags & HAS_AVX2 != 0 {
        rtcd.cdef_copy_rect8_16bit_to_16bit = Some(cdef_copy_rect8_16bit_to_16bit_avx2);
    }
    rtcd.cdef_copy_rect8_8bit_to_16bit = Some(cdef_copy_rect8_8bit_to_16bit_c);
    if flags & HAS_SSE4_1 != 0 {
        rtcd.cdef_copy_rect8_8bit_to_16bit = Some(cdef_copy_rect8_8bit_to_16bit_sse4_1);
    }
    if flags & HAS_AVX2 != 0 {
        rtcd.cdef_copy_rect8_8bit_to_16bit = Some(cdef_copy_rect8_8bit_to_16bit_avx2);
    }
    rtcd.cdef_filter_16_0 = Some(cdef_filter_16_0_c);
    if flags & HAS_SSE4_1 != 0 {
        rtcd.cdef_filter_16_0 = Some(cdef_filter_16_0_sse4_1);
    }
    if flags & HAS_AVX2 != 0 {
        rtcd.cdef_filter_16_0 = Some(cdef_filter_16_0_avx2);
    }
    rtcd.cdef_filter_16_1 = Some(cdef_filter_16_1_c);
    if flags & HAS_SSE4_1 != 0 {
        rtcd.cdef_filter_16_1 = Some(cdef_filter_16_1_sse4_1);
    }
    if flags & HAS_AVX2 != 0 {
        rtcd.cdef_filter_16_1 = Some(cdef_filter_16_1_avx2);
    }
    rtcd.cdef_filter_16_2 = Some(cdef_filter_16_2_c);
    if flags & HAS_SSE4_1 != 0 {
        rtcd.cdef_filter_16_2 = Some(cdef_filter_16_2_sse4_1);
    }
    if flags & HAS_AVX2 != 0 {
        rtcd.cdef_filter_16_2 = Some(cdef_filter_16_2_avx2);
    }
    rtcd.cdef_filter_16_3 = Some(cdef_filter_16_3_c);
    if flags & HAS_SSE4_1 != 0 {
        rtcd.cdef_filter_16_3 = Some(cdef_filter_16_3_sse4_1);
    }
    if flags & HAS_AVX2 != 0 {
        rtcd.cdef_filter_16_3 = Some(cdef_filter_16_3_avx2);
    }
    rtcd.cdef_filter_8_0 = Some(cdef_filter_8_0_c);
    if flags & HAS_SSE4_1 != 0 {
        rtcd.cdef_filter_8_0 = Some(cdef_filter_8_0_sse4_1);
    }
    if flags & HAS_AVX2 != 0 {
        rtcd.cdef_filter_8_0 = Some(cdef_filter_8_0_avx2);
    }
    rtcd.cdef_filter_8_1 = Some(cdef_filter_8_1_c);
    if flags & HAS_SSE4_1 != 0 {
        rtcd.cdef_filter_8_1 = Some(cdef_filter_8_1_sse4_1);
    }
    if flags & HAS_AVX2 != 0 {
        rtcd.cdef_filter_8_1 = Some(cdef_filter_8_1_avx2);
    }
    rtcd.cdef_filter_8_2 = Some(cdef_filter_8_2_c);
    if flags & HAS_SSE4_1 != 0 {
        rtcd.cdef_filter_8_2 = Some(cdef_filter_8_2_sse4_1);
    }
    if flags & HAS_AVX2 != 0 {
        rtcd.cdef_filter_8_2 = Some(cdef_filter_8_2_avx2);
    }
    rtcd.cdef_filter_8_3 = Some(cdef_filter_8_3_c);
    if flags & HAS_SSE4_1 != 0 {
        rtcd.cdef_filter_8_3 = Some(cdef_filter_8_3_sse4_1);
    }
    if flags & HAS_AVX2 != 0 {
        rtcd.cdef_filter_8_3 = Some(cdef_filter_8_3_avx2);
    }
    rtcd.cdef_find_dir = Some(cdef_find_dir_c);
    if flags & HAS_SSE4_1 != 0 {
        rtcd.cdef_find_dir = Some(cdef_find_dir_sse4_1);
    }
    if flags & HAS_AVX2 != 0 {
        rtcd.cdef_find_dir = Some(cdef_find_dir_avx2);
    }
    rtcd.cdef_find_dir_dual = Some(cdef_find_dir_dual_c);
    if flags & HAS_SSE4_1 != 0 {
        rtcd.cdef_find_dir_dual = Some(cdef_find_dir_dual_sse4_1);
    }
    if flags & HAS_AVX2 != 0 {
        rtcd.cdef_find_dir_dual = Some(cdef_find_dir_dual_avx2);
    }
    rtcd.cfl_get_luma_subsampling_420_hbd = Some(cfl_get_luma_subsampling_420_hbd_c);
    if flags & HAS_SSSE3 != 0 {
        rtcd.cfl_get_luma_subsampling_420_hbd = Some(cfl_get_luma_subsampling_420_hbd_ssse3);
    }
    if flags & HAS_AVX2 != 0 {
        rtcd.cfl_get_luma_subsampling_420_hbd = Some(cfl_get_luma_subsampling_420_hbd_avx2);
    }
    rtcd.cfl_get_luma_subsampling_420_lbd = Some(cfl_get_luma_subsampling_420_lbd_c);
    if flags & HAS_SSSE3 != 0 {
        rtcd.cfl_get_luma_subsampling_420_lbd = Some(cfl_get_luma_subsampling_420_lbd_ssse3);
    }
    if flags & HAS_AVX2 != 0 {
        rtcd.cfl_get_luma_subsampling_420_lbd = Some(cfl_get_luma_subsampling_420_lbd_avx2);
    }
    rtcd.cfl_get_luma_subsampling_422_hbd = Some(cfl_get_luma_subsampling_422_hbd_c);
    if flags & HAS_SSSE3 != 0 {
        rtcd.cfl_get_luma_subsampling_422_hbd = Some(cfl_get_luma_subsampling_422_hbd_ssse3);
    }
    if flags & HAS_AVX2 != 0 {
        rtcd.cfl_get_luma_subsampling_422_hbd = Some(cfl_get_luma_subsampling_422_hbd_avx2);
    }
    rtcd.cfl_get_luma_subsampling_422_lbd = Some(cfl_get_luma_subsampling_422_lbd_c);
    if flags & HAS_SSSE3 != 0 {
        rtcd.cfl_get_luma_subsampling_422_lbd = Some(cfl_get_luma_subsampling_422_lbd_ssse3);
    }
    if flags & HAS_AVX2 != 0 {
        rtcd.cfl_get_luma_subsampling_422_lbd = Some(cfl_get_luma_subsampling_422_lbd_avx2);
    }
    rtcd.cfl_get_luma_subsampling_444_hbd = Some(cfl_get_luma_subsampling_444_hbd_c);
    if flags & HAS_SSSE3 != 0 {
        rtcd.cfl_get_luma_subsampling_444_hbd = Some(cfl_get_luma_subsampling_444_hbd_ssse3);
    }
    if flags & HAS_AVX2 != 0 {
        rtcd.cfl_get_luma_subsampling_444_hbd = Some(cfl_get_luma_subsampling_444_hbd_avx2);
    }
    rtcd.cfl_get_luma_subsampling_444_lbd = Some(cfl_get_luma_subsampling_444_lbd_c);
    if flags & HAS_SSSE3 != 0 {
        rtcd.cfl_get_luma_subsampling_444_lbd = Some(cfl_get_luma_subsampling_444_lbd_ssse3);
    }
    if flags & HAS_AVX2 != 0 {
        rtcd.cfl_get_luma_subsampling_444_lbd = Some(cfl_get_luma_subsampling_444_lbd_avx2);
    }
    rtcd.cfl_get_predict_hbd_fn = Some(cfl_get_predict_hbd_fn_c);
    if flags & HAS_SSSE3 != 0 {
        rtcd.cfl_get_predict_hbd_fn = Some(cfl_get_predict_hbd_fn_ssse3);
    }
    if flags & HAS_AVX2 != 0 {
        rtcd.cfl_get_predict_hbd_fn = Some(cfl_get_predict_hbd_fn_avx2);
    }
    rtcd.cfl_get_predict_lbd_fn = Some(cfl_get_predict_lbd_fn_c);
    if flags & HAS_SSSE3 != 0 {
        rtcd.cfl_get_predict_lbd_fn = Some(cfl_get_predict_lbd_fn_ssse3);
    }
    if flags & HAS_AVX2 != 0 {
        rtcd.cfl_get_predict_lbd_fn = Some(cfl_get_predict_lbd_fn_avx2);
    }
    rtcd.cfl_get_subtract_average_fn = Some(cfl_get_subtract_average_fn_c);
    if flags & HAS_SSE2 != 0 {
        rtcd.cfl_get_subtract_average_fn = Some(cfl_get_subtract_average_fn_sse2);
    }
    if flags & HAS_AVX2 != 0 {
        rtcd.cfl_get_subtract_average_fn = Some(cfl_get_subtract_average_fn_avx2);
    }
    rtcd
}

pub fn av1_rtcd() {
    let _ = av1_rtcd_table();
}
