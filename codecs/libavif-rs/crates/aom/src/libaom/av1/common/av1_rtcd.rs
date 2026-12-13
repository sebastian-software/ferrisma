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

// Mechanically translated from upstream/aom/av1/common/av1_rtcd.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.
extern "C-unwind" {
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_apply_selfguided_restoration_c")]
    fn av1_apply_selfguided_restoration_c(
        dat: *const uint8_t,
        width: core::ffi::c_int,
        height: core::ffi::c_int,
        stride: core::ffi::c_int,
        eps: core::ffi::c_int,
        xqd: *const core::ffi::c_int,
        dst: *mut uint8_t,
        dst_stride: core::ffi::c_int,
        tmpbuf: *mut int32_t,
        bit_depth: core::ffi::c_int,
        highbd: core::ffi::c_int,
    ) -> core::ffi::c_int;
    #[cfg(target_arch = "aarch64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_apply_selfguided_restoration_neon")]
    fn av1_apply_selfguided_restoration_neon(
        dat: *const uint8_t,
        width: core::ffi::c_int,
        height: core::ffi::c_int,
        stride: core::ffi::c_int,
        eps: core::ffi::c_int,
        xqd: *const core::ffi::c_int,
        dst: *mut uint8_t,
        dst_stride: core::ffi::c_int,
        tmpbuf: *mut int32_t,
        bit_depth: core::ffi::c_int,
        highbd: core::ffi::c_int,
    ) -> core::ffi::c_int;
    #[cfg(target_arch = "x86_64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_apply_selfguided_restoration_sse4_1")]
    fn av1_apply_selfguided_restoration_sse4_1(
        dat: *const uint8_t,
        width: core::ffi::c_int,
        height: core::ffi::c_int,
        stride: core::ffi::c_int,
        eps: core::ffi::c_int,
        xqd: *const core::ffi::c_int,
        dst: *mut uint8_t,
        dst_stride: core::ffi::c_int,
        tmpbuf: *mut int32_t,
        bit_depth: core::ffi::c_int,
        highbd: core::ffi::c_int,
    ) -> core::ffi::c_int;
    #[cfg(target_arch = "x86_64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_apply_selfguided_restoration_avx2")]
    fn av1_apply_selfguided_restoration_avx2(
        dat: *const uint8_t,
        width: core::ffi::c_int,
        height: core::ffi::c_int,
        stride: core::ffi::c_int,
        eps: core::ffi::c_int,
        xqd: *const core::ffi::c_int,
        dst: *mut uint8_t,
        dst_stride: core::ffi::c_int,
        tmpbuf: *mut int32_t,
        bit_depth: core::ffi::c_int,
        highbd: core::ffi::c_int,
    ) -> core::ffi::c_int;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_block_error_c")]
    fn av1_block_error_c(
        coeff: *const tran_low_t,
        dqcoeff: *const tran_low_t,
        block_size: intptr_t,
        ssz: *mut int64_t,
    ) -> int64_t;
    #[cfg(target_arch = "aarch64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_block_error_neon")]
    fn av1_block_error_neon(
        coeff: *const tran_low_t,
        dqcoeff: *const tran_low_t,
        block_size: intptr_t,
        ssz: *mut int64_t,
    ) -> int64_t;
    #[cfg(target_arch = "x86_64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_block_error_avx2")]
    fn av1_block_error_avx2(
        coeff: *const tran_low_t,
        dqcoeff: *const tran_low_t,
        block_size: intptr_t,
        ssz: *mut int64_t,
    ) -> int64_t;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_block_error_lp_c")]
    fn av1_block_error_lp_c(
        coeff: *const int16_t,
        dqcoeff: *const int16_t,
        block_size: intptr_t,
    ) -> int64_t;
    #[cfg(target_arch = "aarch64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_block_error_lp_neon")]
    fn av1_block_error_lp_neon(
        coeff: *const int16_t,
        dqcoeff: *const int16_t,
        block_size: intptr_t,
    ) -> int64_t;
    #[cfg(target_arch = "x86_64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_block_error_lp_avx2")]
    fn av1_block_error_lp_avx2(
        coeff: *const int16_t,
        dqcoeff: *const int16_t,
        block_size: intptr_t,
    ) -> int64_t;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_cnn_convolve_no_maxpool_padding_valid_c")]
    fn av1_cnn_convolve_no_maxpool_padding_valid_c(
        input: *mut *const core::ffi::c_float,
        in_width: core::ffi::c_int,
        in_height: core::ffi::c_int,
        in_stride: core::ffi::c_int,
        layer_config: *const CNN_LAYER_CONFIG,
        output: *mut *mut core::ffi::c_float,
        out_stride: core::ffi::c_int,
        start_idx: core::ffi::c_int,
        cstep: core::ffi::c_int,
        channel_step: core::ffi::c_int,
    );
    #[cfg(target_arch = "aarch64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_cnn_convolve_no_maxpool_padding_valid_neon")]
    fn av1_cnn_convolve_no_maxpool_padding_valid_neon(
        input: *mut *const core::ffi::c_float,
        in_width: core::ffi::c_int,
        in_height: core::ffi::c_int,
        in_stride: core::ffi::c_int,
        layer_config: *const CNN_LAYER_CONFIG,
        output: *mut *mut core::ffi::c_float,
        out_stride: core::ffi::c_int,
        start_idx: core::ffi::c_int,
        cstep: core::ffi::c_int,
        channel_step: core::ffi::c_int,
    );
    #[cfg(target_arch = "x86_64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_cnn_convolve_no_maxpool_padding_valid_avx2")]
    fn av1_cnn_convolve_no_maxpool_padding_valid_avx2(
        input: *mut *const core::ffi::c_float,
        in_width: core::ffi::c_int,
        in_height: core::ffi::c_int,
        in_stride: core::ffi::c_int,
        layer_config: *const CNN_LAYER_CONFIG,
        output: *mut *mut core::ffi::c_float,
        out_stride: core::ffi::c_int,
        start_idx: core::ffi::c_int,
        cstep: core::ffi::c_int,
        channel_step: core::ffi::c_int,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_dr_prediction_z1_c")]
    fn av1_dr_prediction_z1_c(
        dst: *mut uint8_t,
        stride: ptrdiff_t,
        bw: core::ffi::c_int,
        bh: core::ffi::c_int,
        above: *const uint8_t,
        left: *const uint8_t,
        upsample_above: core::ffi::c_int,
        dx: core::ffi::c_int,
        dy: core::ffi::c_int,
    );
    #[cfg(target_arch = "aarch64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_dr_prediction_z1_neon")]
    fn av1_dr_prediction_z1_neon(
        dst: *mut uint8_t,
        stride: ptrdiff_t,
        bw: core::ffi::c_int,
        bh: core::ffi::c_int,
        above: *const uint8_t,
        left: *const uint8_t,
        upsample_above: core::ffi::c_int,
        dx: core::ffi::c_int,
        dy: core::ffi::c_int,
    );
    #[cfg(target_arch = "x86_64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_dr_prediction_z1_sse4_1")]
    fn av1_dr_prediction_z1_sse4_1(
        dst: *mut uint8_t,
        stride: ptrdiff_t,
        bw: core::ffi::c_int,
        bh: core::ffi::c_int,
        above: *const uint8_t,
        left: *const uint8_t,
        upsample_above: core::ffi::c_int,
        dx: core::ffi::c_int,
        dy: core::ffi::c_int,
    );
    #[cfg(target_arch = "x86_64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_dr_prediction_z1_avx2")]
    fn av1_dr_prediction_z1_avx2(
        dst: *mut uint8_t,
        stride: ptrdiff_t,
        bw: core::ffi::c_int,
        bh: core::ffi::c_int,
        above: *const uint8_t,
        left: *const uint8_t,
        upsample_above: core::ffi::c_int,
        dx: core::ffi::c_int,
        dy: core::ffi::c_int,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_dr_prediction_z2_c")]
    fn av1_dr_prediction_z2_c(
        dst: *mut uint8_t,
        stride: ptrdiff_t,
        bw: core::ffi::c_int,
        bh: core::ffi::c_int,
        above: *const uint8_t,
        left: *const uint8_t,
        upsample_above: core::ffi::c_int,
        upsample_left: core::ffi::c_int,
        dx: core::ffi::c_int,
        dy: core::ffi::c_int,
    );
    #[cfg(target_arch = "aarch64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_dr_prediction_z2_neon")]
    fn av1_dr_prediction_z2_neon(
        dst: *mut uint8_t,
        stride: ptrdiff_t,
        bw: core::ffi::c_int,
        bh: core::ffi::c_int,
        above: *const uint8_t,
        left: *const uint8_t,
        upsample_above: core::ffi::c_int,
        upsample_left: core::ffi::c_int,
        dx: core::ffi::c_int,
        dy: core::ffi::c_int,
    );
    #[cfg(target_arch = "x86_64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_dr_prediction_z2_sse4_1")]
    fn av1_dr_prediction_z2_sse4_1(
        dst: *mut uint8_t,
        stride: ptrdiff_t,
        bw: core::ffi::c_int,
        bh: core::ffi::c_int,
        above: *const uint8_t,
        left: *const uint8_t,
        upsample_above: core::ffi::c_int,
        upsample_left: core::ffi::c_int,
        dx: core::ffi::c_int,
        dy: core::ffi::c_int,
    );
    #[cfg(target_arch = "x86_64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_dr_prediction_z2_avx2")]
    fn av1_dr_prediction_z2_avx2(
        dst: *mut uint8_t,
        stride: ptrdiff_t,
        bw: core::ffi::c_int,
        bh: core::ffi::c_int,
        above: *const uint8_t,
        left: *const uint8_t,
        upsample_above: core::ffi::c_int,
        upsample_left: core::ffi::c_int,
        dx: core::ffi::c_int,
        dy: core::ffi::c_int,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_dr_prediction_z3_c")]
    fn av1_dr_prediction_z3_c(
        dst: *mut uint8_t,
        stride: ptrdiff_t,
        bw: core::ffi::c_int,
        bh: core::ffi::c_int,
        above: *const uint8_t,
        left: *const uint8_t,
        upsample_left: core::ffi::c_int,
        dx: core::ffi::c_int,
        dy: core::ffi::c_int,
    );
    #[cfg(target_arch = "aarch64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_dr_prediction_z3_neon")]
    fn av1_dr_prediction_z3_neon(
        dst: *mut uint8_t,
        stride: ptrdiff_t,
        bw: core::ffi::c_int,
        bh: core::ffi::c_int,
        above: *const uint8_t,
        left: *const uint8_t,
        upsample_left: core::ffi::c_int,
        dx: core::ffi::c_int,
        dy: core::ffi::c_int,
    );
    #[cfg(target_arch = "x86_64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_dr_prediction_z3_sse4_1")]
    fn av1_dr_prediction_z3_sse4_1(
        dst: *mut uint8_t,
        stride: ptrdiff_t,
        bw: core::ffi::c_int,
        bh: core::ffi::c_int,
        above: *const uint8_t,
        left: *const uint8_t,
        upsample_left: core::ffi::c_int,
        dx: core::ffi::c_int,
        dy: core::ffi::c_int,
    );
    #[cfg(target_arch = "x86_64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_dr_prediction_z3_avx2")]
    fn av1_dr_prediction_z3_avx2(
        dst: *mut uint8_t,
        stride: ptrdiff_t,
        bw: core::ffi::c_int,
        bh: core::ffi::c_int,
        above: *const uint8_t,
        left: *const uint8_t,
        upsample_left: core::ffi::c_int,
        dx: core::ffi::c_int,
        dy: core::ffi::c_int,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_filter_intra_edge_c")]
    fn av1_filter_intra_edge_c(
        p: *mut uint8_t,
        sz: core::ffi::c_int,
        strength: core::ffi::c_int,
    );
    #[cfg(target_arch = "aarch64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_filter_intra_edge_neon")]
    fn av1_filter_intra_edge_neon(
        p: *mut uint8_t,
        sz: core::ffi::c_int,
        strength: core::ffi::c_int,
    );
    #[cfg(target_arch = "x86_64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_filter_intra_edge_sse4_1")]
    fn av1_filter_intra_edge_sse4_1(
        p: *mut uint8_t,
        sz: core::ffi::c_int,
        strength: core::ffi::c_int,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_filter_intra_predictor_c")]
    fn av1_filter_intra_predictor_c(
        dst: *mut uint8_t,
        stride: ptrdiff_t,
        tx_size: TX_SIZE,
        above: *const uint8_t,
        left: *const uint8_t,
        mode: core::ffi::c_int,
    );
    #[cfg(target_arch = "aarch64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_filter_intra_predictor_neon")]
    fn av1_filter_intra_predictor_neon(
        dst: *mut uint8_t,
        stride: ptrdiff_t,
        tx_size: TX_SIZE,
        above: *const uint8_t,
        left: *const uint8_t,
        mode: core::ffi::c_int,
    );
    #[cfg(target_arch = "x86_64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_filter_intra_predictor_sse4_1")]
    fn av1_filter_intra_predictor_sse4_1(
        dst: *mut uint8_t,
        stride: ptrdiff_t,
        tx_size: TX_SIZE,
        above: *const uint8_t,
        left: *const uint8_t,
        mode: core::ffi::c_int,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_fwd_txfm2d_16x16_c")]
    fn av1_fwd_txfm2d_16x16_c(
        input: *const int16_t,
        output: *mut int32_t,
        stride: core::ffi::c_int,
        tx_type: TX_TYPE,
        bd: core::ffi::c_int,
    );
    #[cfg(target_arch = "aarch64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_fwd_txfm2d_16x16_neon")]
    fn av1_fwd_txfm2d_16x16_neon(
        input: *const int16_t,
        output: *mut int32_t,
        stride: core::ffi::c_int,
        tx_type: TX_TYPE,
        bd: core::ffi::c_int,
    );
    #[cfg(target_arch = "x86_64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_fwd_txfm2d_16x16_sse4_1")]
    fn av1_fwd_txfm2d_16x16_sse4_1(
        input: *const int16_t,
        output: *mut int32_t,
        stride: core::ffi::c_int,
        tx_type: TX_TYPE,
        bd: core::ffi::c_int,
    );
    #[cfg(target_arch = "x86_64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_fwd_txfm2d_16x16_avx2")]
    fn av1_fwd_txfm2d_16x16_avx2(
        input: *const int16_t,
        output: *mut int32_t,
        stride: core::ffi::c_int,
        tx_type: TX_TYPE,
        bd: core::ffi::c_int,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_fwd_txfm2d_16x32_c")]
    fn av1_fwd_txfm2d_16x32_c(
        input: *const int16_t,
        output: *mut int32_t,
        stride: core::ffi::c_int,
        tx_type: TX_TYPE,
        bd: core::ffi::c_int,
    );
    #[cfg(target_arch = "aarch64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_fwd_txfm2d_16x32_neon")]
    fn av1_fwd_txfm2d_16x32_neon(
        input: *const int16_t,
        output: *mut int32_t,
        stride: core::ffi::c_int,
        tx_type: TX_TYPE,
        bd: core::ffi::c_int,
    );
    #[cfg(target_arch = "x86_64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_fwd_txfm2d_16x32_sse4_1")]
    fn av1_fwd_txfm2d_16x32_sse4_1(
        input: *const int16_t,
        output: *mut int32_t,
        stride: core::ffi::c_int,
        tx_type: TX_TYPE,
        bd: core::ffi::c_int,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_fwd_txfm2d_16x4_c")]
    fn av1_fwd_txfm2d_16x4_c(
        input: *const int16_t,
        output: *mut int32_t,
        stride: core::ffi::c_int,
        tx_type: TX_TYPE,
        bd: core::ffi::c_int,
    );
    #[cfg(target_arch = "aarch64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_fwd_txfm2d_16x4_neon")]
    fn av1_fwd_txfm2d_16x4_neon(
        input: *const int16_t,
        output: *mut int32_t,
        stride: core::ffi::c_int,
        tx_type: TX_TYPE,
        bd: core::ffi::c_int,
    );
    #[cfg(target_arch = "x86_64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_fwd_txfm2d_16x4_sse4_1")]
    fn av1_fwd_txfm2d_16x4_sse4_1(
        input: *const int16_t,
        output: *mut int32_t,
        stride: core::ffi::c_int,
        tx_type: TX_TYPE,
        bd: core::ffi::c_int,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_fwd_txfm2d_16x64_c")]
    fn av1_fwd_txfm2d_16x64_c(
        input: *const int16_t,
        output: *mut int32_t,
        stride: core::ffi::c_int,
        tx_type: TX_TYPE,
        bd: core::ffi::c_int,
    );
    #[cfg(target_arch = "aarch64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_fwd_txfm2d_16x64_neon")]
    fn av1_fwd_txfm2d_16x64_neon(
        input: *const int16_t,
        output: *mut int32_t,
        stride: core::ffi::c_int,
        tx_type: TX_TYPE,
        bd: core::ffi::c_int,
    );
    #[cfg(target_arch = "x86_64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_fwd_txfm2d_16x64_sse4_1")]
    fn av1_fwd_txfm2d_16x64_sse4_1(
        input: *const int16_t,
        output: *mut int32_t,
        stride: core::ffi::c_int,
        tx_type: TX_TYPE,
        bd: core::ffi::c_int,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_fwd_txfm2d_16x8_c")]
    fn av1_fwd_txfm2d_16x8_c(
        input: *const int16_t,
        output: *mut int32_t,
        stride: core::ffi::c_int,
        tx_type: TX_TYPE,
        bd: core::ffi::c_int,
    );
    #[cfg(target_arch = "aarch64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_fwd_txfm2d_16x8_neon")]
    fn av1_fwd_txfm2d_16x8_neon(
        input: *const int16_t,
        output: *mut int32_t,
        stride: core::ffi::c_int,
        tx_type: TX_TYPE,
        bd: core::ffi::c_int,
    );
    #[cfg(target_arch = "x86_64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_fwd_txfm2d_16x8_sse4_1")]
    fn av1_fwd_txfm2d_16x8_sse4_1(
        input: *const int16_t,
        output: *mut int32_t,
        stride: core::ffi::c_int,
        tx_type: TX_TYPE,
        bd: core::ffi::c_int,
    );
    #[cfg(target_arch = "x86_64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_fwd_txfm2d_16x8_avx2")]
    fn av1_fwd_txfm2d_16x8_avx2(
        input: *const int16_t,
        output: *mut int32_t,
        stride: core::ffi::c_int,
        tx_type: TX_TYPE,
        bd: core::ffi::c_int,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_fwd_txfm2d_32x16_c")]
    fn av1_fwd_txfm2d_32x16_c(
        input: *const int16_t,
        output: *mut int32_t,
        stride: core::ffi::c_int,
        tx_type: TX_TYPE,
        bd: core::ffi::c_int,
    );
    #[cfg(target_arch = "aarch64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_fwd_txfm2d_32x16_neon")]
    fn av1_fwd_txfm2d_32x16_neon(
        input: *const int16_t,
        output: *mut int32_t,
        stride: core::ffi::c_int,
        tx_type: TX_TYPE,
        bd: core::ffi::c_int,
    );
    #[cfg(target_arch = "x86_64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_fwd_txfm2d_32x16_sse4_1")]
    fn av1_fwd_txfm2d_32x16_sse4_1(
        input: *const int16_t,
        output: *mut int32_t,
        stride: core::ffi::c_int,
        tx_type: TX_TYPE,
        bd: core::ffi::c_int,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_fwd_txfm2d_32x32_c")]
    fn av1_fwd_txfm2d_32x32_c(
        input: *const int16_t,
        output: *mut int32_t,
        stride: core::ffi::c_int,
        tx_type: TX_TYPE,
        bd: core::ffi::c_int,
    );
    #[cfg(target_arch = "aarch64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_fwd_txfm2d_32x32_neon")]
    fn av1_fwd_txfm2d_32x32_neon(
        input: *const int16_t,
        output: *mut int32_t,
        stride: core::ffi::c_int,
        tx_type: TX_TYPE,
        bd: core::ffi::c_int,
    );
    #[cfg(target_arch = "x86_64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_fwd_txfm2d_32x32_sse4_1")]
    fn av1_fwd_txfm2d_32x32_sse4_1(
        input: *const int16_t,
        output: *mut int32_t,
        stride: core::ffi::c_int,
        tx_type: TX_TYPE,
        bd: core::ffi::c_int,
    );
    #[cfg(target_arch = "x86_64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_fwd_txfm2d_32x32_avx2")]
    fn av1_fwd_txfm2d_32x32_avx2(
        input: *const int16_t,
        output: *mut int32_t,
        stride: core::ffi::c_int,
        tx_type: TX_TYPE,
        bd: core::ffi::c_int,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_fwd_txfm2d_32x64_c")]
    fn av1_fwd_txfm2d_32x64_c(
        input: *const int16_t,
        output: *mut int32_t,
        stride: core::ffi::c_int,
        tx_type: TX_TYPE,
        bd: core::ffi::c_int,
    );
    #[cfg(target_arch = "aarch64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_fwd_txfm2d_32x64_neon")]
    fn av1_fwd_txfm2d_32x64_neon(
        input: *const int16_t,
        output: *mut int32_t,
        stride: core::ffi::c_int,
        tx_type: TX_TYPE,
        bd: core::ffi::c_int,
    );
    #[cfg(target_arch = "x86_64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_fwd_txfm2d_32x64_sse4_1")]
    fn av1_fwd_txfm2d_32x64_sse4_1(
        input: *const int16_t,
        output: *mut int32_t,
        stride: core::ffi::c_int,
        tx_type: TX_TYPE,
        bd: core::ffi::c_int,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_fwd_txfm2d_32x8_c")]
    fn av1_fwd_txfm2d_32x8_c(
        input: *const int16_t,
        output: *mut int32_t,
        stride: core::ffi::c_int,
        tx_type: TX_TYPE,
        bd: core::ffi::c_int,
    );
    #[cfg(target_arch = "aarch64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_fwd_txfm2d_32x8_neon")]
    fn av1_fwd_txfm2d_32x8_neon(
        input: *const int16_t,
        output: *mut int32_t,
        stride: core::ffi::c_int,
        tx_type: TX_TYPE,
        bd: core::ffi::c_int,
    );
    #[cfg(target_arch = "x86_64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_fwd_txfm2d_32x8_sse4_1")]
    fn av1_fwd_txfm2d_32x8_sse4_1(
        input: *const int16_t,
        output: *mut int32_t,
        stride: core::ffi::c_int,
        tx_type: TX_TYPE,
        bd: core::ffi::c_int,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_fwd_txfm2d_4x16_c")]
    fn av1_fwd_txfm2d_4x16_c(
        input: *const int16_t,
        output: *mut int32_t,
        stride: core::ffi::c_int,
        tx_type: TX_TYPE,
        bd: core::ffi::c_int,
    );
    #[cfg(target_arch = "aarch64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_fwd_txfm2d_4x16_neon")]
    fn av1_fwd_txfm2d_4x16_neon(
        input: *const int16_t,
        output: *mut int32_t,
        stride: core::ffi::c_int,
        tx_type: TX_TYPE,
        bd: core::ffi::c_int,
    );
    #[cfg(target_arch = "x86_64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_fwd_txfm2d_4x16_sse4_1")]
    fn av1_fwd_txfm2d_4x16_sse4_1(
        input: *const int16_t,
        output: *mut int32_t,
        stride: core::ffi::c_int,
        tx_type: TX_TYPE,
        bd: core::ffi::c_int,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_fwd_txfm2d_4x4_c")]
    fn av1_fwd_txfm2d_4x4_c(
        input: *const int16_t,
        output: *mut int32_t,
        stride: core::ffi::c_int,
        tx_type: TX_TYPE,
        bd: core::ffi::c_int,
    );
    #[cfg(target_arch = "aarch64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_fwd_txfm2d_4x4_neon")]
    fn av1_fwd_txfm2d_4x4_neon(
        input: *const int16_t,
        output: *mut int32_t,
        stride: core::ffi::c_int,
        tx_type: TX_TYPE,
        bd: core::ffi::c_int,
    );
    #[cfg(target_arch = "x86_64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_fwd_txfm2d_4x4_sse4_1")]
    fn av1_fwd_txfm2d_4x4_sse4_1(
        input: *const int16_t,
        output: *mut int32_t,
        stride: core::ffi::c_int,
        tx_type: TX_TYPE,
        bd: core::ffi::c_int,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_fwd_txfm2d_4x8_c")]
    fn av1_fwd_txfm2d_4x8_c(
        input: *const int16_t,
        output: *mut int32_t,
        stride: core::ffi::c_int,
        tx_type: TX_TYPE,
        bd: core::ffi::c_int,
    );
    #[cfg(target_arch = "aarch64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_fwd_txfm2d_4x8_neon")]
    fn av1_fwd_txfm2d_4x8_neon(
        input: *const int16_t,
        output: *mut int32_t,
        stride: core::ffi::c_int,
        tx_type: TX_TYPE,
        bd: core::ffi::c_int,
    );
    #[cfg(target_arch = "x86_64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_fwd_txfm2d_4x8_sse4_1")]
    fn av1_fwd_txfm2d_4x8_sse4_1(
        input: *const int16_t,
        output: *mut int32_t,
        stride: core::ffi::c_int,
        tx_type: TX_TYPE,
        bd: core::ffi::c_int,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_fwd_txfm2d_64x16_c")]
    fn av1_fwd_txfm2d_64x16_c(
        input: *const int16_t,
        output: *mut int32_t,
        stride: core::ffi::c_int,
        tx_type: TX_TYPE,
        bd: core::ffi::c_int,
    );
    #[cfg(target_arch = "aarch64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_fwd_txfm2d_64x16_neon")]
    fn av1_fwd_txfm2d_64x16_neon(
        input: *const int16_t,
        output: *mut int32_t,
        stride: core::ffi::c_int,
        tx_type: TX_TYPE,
        bd: core::ffi::c_int,
    );
    #[cfg(target_arch = "x86_64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_fwd_txfm2d_64x16_sse4_1")]
    fn av1_fwd_txfm2d_64x16_sse4_1(
        input: *const int16_t,
        output: *mut int32_t,
        stride: core::ffi::c_int,
        tx_type: TX_TYPE,
        bd: core::ffi::c_int,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_fwd_txfm2d_64x32_c")]
    fn av1_fwd_txfm2d_64x32_c(
        input: *const int16_t,
        output: *mut int32_t,
        stride: core::ffi::c_int,
        tx_type: TX_TYPE,
        bd: core::ffi::c_int,
    );
    #[cfg(target_arch = "aarch64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_fwd_txfm2d_64x32_neon")]
    fn av1_fwd_txfm2d_64x32_neon(
        input: *const int16_t,
        output: *mut int32_t,
        stride: core::ffi::c_int,
        tx_type: TX_TYPE,
        bd: core::ffi::c_int,
    );
    #[cfg(target_arch = "x86_64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_fwd_txfm2d_64x32_sse4_1")]
    fn av1_fwd_txfm2d_64x32_sse4_1(
        input: *const int16_t,
        output: *mut int32_t,
        stride: core::ffi::c_int,
        tx_type: TX_TYPE,
        bd: core::ffi::c_int,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_fwd_txfm2d_64x64_c")]
    fn av1_fwd_txfm2d_64x64_c(
        input: *const int16_t,
        output: *mut int32_t,
        stride: core::ffi::c_int,
        tx_type: TX_TYPE,
        bd: core::ffi::c_int,
    );
    #[cfg(target_arch = "aarch64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_fwd_txfm2d_64x64_neon")]
    fn av1_fwd_txfm2d_64x64_neon(
        input: *const int16_t,
        output: *mut int32_t,
        stride: core::ffi::c_int,
        tx_type: TX_TYPE,
        bd: core::ffi::c_int,
    );
    #[cfg(target_arch = "x86_64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_fwd_txfm2d_64x64_sse4_1")]
    fn av1_fwd_txfm2d_64x64_sse4_1(
        input: *const int16_t,
        output: *mut int32_t,
        stride: core::ffi::c_int,
        tx_type: TX_TYPE,
        bd: core::ffi::c_int,
    );
    #[cfg(target_arch = "x86_64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_fwd_txfm2d_64x64_avx2")]
    fn av1_fwd_txfm2d_64x64_avx2(
        input: *const int16_t,
        output: *mut int32_t,
        stride: core::ffi::c_int,
        tx_type: TX_TYPE,
        bd: core::ffi::c_int,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_fwd_txfm2d_8x16_c")]
    fn av1_fwd_txfm2d_8x16_c(
        input: *const int16_t,
        output: *mut int32_t,
        stride: core::ffi::c_int,
        tx_type: TX_TYPE,
        bd: core::ffi::c_int,
    );
    #[cfg(target_arch = "aarch64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_fwd_txfm2d_8x16_neon")]
    fn av1_fwd_txfm2d_8x16_neon(
        input: *const int16_t,
        output: *mut int32_t,
        stride: core::ffi::c_int,
        tx_type: TX_TYPE,
        bd: core::ffi::c_int,
    );
    #[cfg(target_arch = "x86_64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_fwd_txfm2d_8x16_sse4_1")]
    fn av1_fwd_txfm2d_8x16_sse4_1(
        input: *const int16_t,
        output: *mut int32_t,
        stride: core::ffi::c_int,
        tx_type: TX_TYPE,
        bd: core::ffi::c_int,
    );
    #[cfg(target_arch = "x86_64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_fwd_txfm2d_8x16_avx2")]
    fn av1_fwd_txfm2d_8x16_avx2(
        input: *const int16_t,
        output: *mut int32_t,
        stride: core::ffi::c_int,
        tx_type: TX_TYPE,
        bd: core::ffi::c_int,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_fwd_txfm2d_8x32_c")]
    fn av1_fwd_txfm2d_8x32_c(
        input: *const int16_t,
        output: *mut int32_t,
        stride: core::ffi::c_int,
        tx_type: TX_TYPE,
        bd: core::ffi::c_int,
    );
    #[cfg(target_arch = "aarch64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_fwd_txfm2d_8x32_neon")]
    fn av1_fwd_txfm2d_8x32_neon(
        input: *const int16_t,
        output: *mut int32_t,
        stride: core::ffi::c_int,
        tx_type: TX_TYPE,
        bd: core::ffi::c_int,
    );
    #[cfg(target_arch = "x86_64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_fwd_txfm2d_8x32_sse4_1")]
    fn av1_fwd_txfm2d_8x32_sse4_1(
        input: *const int16_t,
        output: *mut int32_t,
        stride: core::ffi::c_int,
        tx_type: TX_TYPE,
        bd: core::ffi::c_int,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_fwd_txfm2d_8x4_c")]
    fn av1_fwd_txfm2d_8x4_c(
        input: *const int16_t,
        output: *mut int32_t,
        stride: core::ffi::c_int,
        tx_type: TX_TYPE,
        bd: core::ffi::c_int,
    );
    #[cfg(target_arch = "aarch64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_fwd_txfm2d_8x4_neon")]
    fn av1_fwd_txfm2d_8x4_neon(
        input: *const int16_t,
        output: *mut int32_t,
        stride: core::ffi::c_int,
        tx_type: TX_TYPE,
        bd: core::ffi::c_int,
    );
    #[cfg(target_arch = "x86_64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_fwd_txfm2d_8x4_sse4_1")]
    fn av1_fwd_txfm2d_8x4_sse4_1(
        input: *const int16_t,
        output: *mut int32_t,
        stride: core::ffi::c_int,
        tx_type: TX_TYPE,
        bd: core::ffi::c_int,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_fwd_txfm2d_8x8_c")]
    fn av1_fwd_txfm2d_8x8_c(
        input: *const int16_t,
        output: *mut int32_t,
        stride: core::ffi::c_int,
        tx_type: TX_TYPE,
        bd: core::ffi::c_int,
    );
    #[cfg(target_arch = "aarch64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_fwd_txfm2d_8x8_neon")]
    fn av1_fwd_txfm2d_8x8_neon(
        input: *const int16_t,
        output: *mut int32_t,
        stride: core::ffi::c_int,
        tx_type: TX_TYPE,
        bd: core::ffi::c_int,
    );
    #[cfg(target_arch = "x86_64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_fwd_txfm2d_8x8_sse4_1")]
    fn av1_fwd_txfm2d_8x8_sse4_1(
        input: *const int16_t,
        output: *mut int32_t,
        stride: core::ffi::c_int,
        tx_type: TX_TYPE,
        bd: core::ffi::c_int,
    );
    #[cfg(target_arch = "x86_64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_fwd_txfm2d_8x8_avx2")]
    fn av1_fwd_txfm2d_8x8_avx2(
        input: *const int16_t,
        output: *mut int32_t,
        stride: core::ffi::c_int,
        tx_type: TX_TYPE,
        bd: core::ffi::c_int,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_fwht4x4_c")]
    fn av1_fwht4x4_c(
        input: *const int16_t,
        output: *mut tran_low_t,
        stride: core::ffi::c_int,
    );
    #[cfg(target_arch = "aarch64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_fwht4x4_neon")]
    fn av1_fwht4x4_neon(
        input: *const int16_t,
        output: *mut tran_low_t,
        stride: core::ffi::c_int,
    );
    #[cfg(target_arch = "x86_64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_fwht4x4_sse4_1")]
    fn av1_fwht4x4_sse4_1(
        input: *const int16_t,
        output: *mut tran_low_t,
        stride: core::ffi::c_int,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_get_horver_correlation_full_c")]
    fn av1_get_horver_correlation_full_c(
        diff: *const int16_t,
        stride: core::ffi::c_int,
        w: core::ffi::c_int,
        h: core::ffi::c_int,
        hcorr: *mut core::ffi::c_float,
        vcorr: *mut core::ffi::c_float,
    );
    #[cfg(target_arch = "aarch64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_get_horver_correlation_full_neon")]
    fn av1_get_horver_correlation_full_neon(
        diff: *const int16_t,
        stride: core::ffi::c_int,
        w: core::ffi::c_int,
        h: core::ffi::c_int,
        hcorr: *mut core::ffi::c_float,
        vcorr: *mut core::ffi::c_float,
    );
    #[cfg(target_arch = "x86_64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_get_horver_correlation_full_sse4_1")]
    fn av1_get_horver_correlation_full_sse4_1(
        diff: *const int16_t,
        stride: core::ffi::c_int,
        w: core::ffi::c_int,
        h: core::ffi::c_int,
        hcorr: *mut core::ffi::c_float,
        vcorr: *mut core::ffi::c_float,
    );
    #[cfg(target_arch = "x86_64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_get_horver_correlation_full_avx2")]
    fn av1_get_horver_correlation_full_avx2(
        diff: *const int16_t,
        stride: core::ffi::c_int,
        w: core::ffi::c_int,
        h: core::ffi::c_int,
        hcorr: *mut core::ffi::c_float,
        vcorr: *mut core::ffi::c_float,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_get_nz_map_contexts_c")]
    fn av1_get_nz_map_contexts_c(
        levels: *const uint8_t,
        scan: *const int16_t,
        eob: core::ffi::c_int,
        tx_size: TX_SIZE,
        tx_class: TX_CLASS,
        coeff_contexts: *mut int8_t,
    );
    #[cfg(target_arch = "aarch64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_get_nz_map_contexts_neon")]
    fn av1_get_nz_map_contexts_neon(
        levels: *const uint8_t,
        scan: *const int16_t,
        eob: core::ffi::c_int,
        tx_size: TX_SIZE,
        tx_class: TX_CLASS,
        coeff_contexts: *mut int8_t,
    );
    #[cfg(target_arch = "x86_64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_get_nz_map_contexts_sse2")]
    fn av1_get_nz_map_contexts_sse2(
        levels: *const uint8_t,
        scan: *const int16_t,
        eob: core::ffi::c_int,
        tx_size: TX_SIZE,
        tx_class: TX_CLASS,
        coeff_contexts: *mut int8_t,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_highbd_block_error_c")]
    fn av1_highbd_block_error_c(
        coeff: *const tran_low_t,
        dqcoeff: *const tran_low_t,
        block_size: intptr_t,
        ssz: *mut int64_t,
        bd: core::ffi::c_int,
    ) -> int64_t;
    #[cfg(target_arch = "aarch64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_highbd_block_error_neon")]
    fn av1_highbd_block_error_neon(
        coeff: *const tran_low_t,
        dqcoeff: *const tran_low_t,
        block_size: intptr_t,
        ssz: *mut int64_t,
        bd: core::ffi::c_int,
    ) -> int64_t;
    #[cfg(target_arch = "x86_64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_highbd_block_error_avx2")]
    fn av1_highbd_block_error_avx2(
        coeff: *const tran_low_t,
        dqcoeff: *const tran_low_t,
        block_size: intptr_t,
        ssz: *mut int64_t,
        bd: core::ffi::c_int,
    ) -> int64_t;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_highbd_dr_prediction_z1_c")]
    fn av1_highbd_dr_prediction_z1_c(
        dst: *mut uint16_t,
        stride: ptrdiff_t,
        bw: core::ffi::c_int,
        bh: core::ffi::c_int,
        above: *const uint16_t,
        left: *const uint16_t,
        upsample_above: core::ffi::c_int,
        dx: core::ffi::c_int,
        dy: core::ffi::c_int,
        bd: core::ffi::c_int,
    );
    #[cfg(target_arch = "aarch64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_highbd_dr_prediction_z1_neon")]
    fn av1_highbd_dr_prediction_z1_neon(
        dst: *mut uint16_t,
        stride: ptrdiff_t,
        bw: core::ffi::c_int,
        bh: core::ffi::c_int,
        above: *const uint16_t,
        left: *const uint16_t,
        upsample_above: core::ffi::c_int,
        dx: core::ffi::c_int,
        dy: core::ffi::c_int,
        bd: core::ffi::c_int,
    );
    #[cfg(target_arch = "x86_64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_highbd_dr_prediction_z1_avx2")]
    fn av1_highbd_dr_prediction_z1_avx2(
        dst: *mut uint16_t,
        stride: ptrdiff_t,
        bw: core::ffi::c_int,
        bh: core::ffi::c_int,
        above: *const uint16_t,
        left: *const uint16_t,
        upsample_above: core::ffi::c_int,
        dx: core::ffi::c_int,
        dy: core::ffi::c_int,
        bd: core::ffi::c_int,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_highbd_dr_prediction_z2_c")]
    fn av1_highbd_dr_prediction_z2_c(
        dst: *mut uint16_t,
        stride: ptrdiff_t,
        bw: core::ffi::c_int,
        bh: core::ffi::c_int,
        above: *const uint16_t,
        left: *const uint16_t,
        upsample_above: core::ffi::c_int,
        upsample_left: core::ffi::c_int,
        dx: core::ffi::c_int,
        dy: core::ffi::c_int,
        bd: core::ffi::c_int,
    );
    #[cfg(target_arch = "aarch64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_highbd_dr_prediction_z2_neon")]
    fn av1_highbd_dr_prediction_z2_neon(
        dst: *mut uint16_t,
        stride: ptrdiff_t,
        bw: core::ffi::c_int,
        bh: core::ffi::c_int,
        above: *const uint16_t,
        left: *const uint16_t,
        upsample_above: core::ffi::c_int,
        upsample_left: core::ffi::c_int,
        dx: core::ffi::c_int,
        dy: core::ffi::c_int,
        bd: core::ffi::c_int,
    );
    #[cfg(target_arch = "x86_64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_highbd_dr_prediction_z2_avx2")]
    fn av1_highbd_dr_prediction_z2_avx2(
        dst: *mut uint16_t,
        stride: ptrdiff_t,
        bw: core::ffi::c_int,
        bh: core::ffi::c_int,
        above: *const uint16_t,
        left: *const uint16_t,
        upsample_above: core::ffi::c_int,
        upsample_left: core::ffi::c_int,
        dx: core::ffi::c_int,
        dy: core::ffi::c_int,
        bd: core::ffi::c_int,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_highbd_dr_prediction_z3_c")]
    fn av1_highbd_dr_prediction_z3_c(
        dst: *mut uint16_t,
        stride: ptrdiff_t,
        bw: core::ffi::c_int,
        bh: core::ffi::c_int,
        above: *const uint16_t,
        left: *const uint16_t,
        upsample_left: core::ffi::c_int,
        dx: core::ffi::c_int,
        dy: core::ffi::c_int,
        bd: core::ffi::c_int,
    );
    #[cfg(target_arch = "aarch64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_highbd_dr_prediction_z3_neon")]
    fn av1_highbd_dr_prediction_z3_neon(
        dst: *mut uint16_t,
        stride: ptrdiff_t,
        bw: core::ffi::c_int,
        bh: core::ffi::c_int,
        above: *const uint16_t,
        left: *const uint16_t,
        upsample_left: core::ffi::c_int,
        dx: core::ffi::c_int,
        dy: core::ffi::c_int,
        bd: core::ffi::c_int,
    );
    #[cfg(target_arch = "x86_64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_highbd_dr_prediction_z3_avx2")]
    fn av1_highbd_dr_prediction_z3_avx2(
        dst: *mut uint16_t,
        stride: ptrdiff_t,
        bw: core::ffi::c_int,
        bh: core::ffi::c_int,
        above: *const uint16_t,
        left: *const uint16_t,
        upsample_left: core::ffi::c_int,
        dx: core::ffi::c_int,
        dy: core::ffi::c_int,
        bd: core::ffi::c_int,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_highbd_filter_intra_edge_c")]
    fn av1_highbd_filter_intra_edge_c(
        p: *mut uint16_t,
        sz: core::ffi::c_int,
        strength: core::ffi::c_int,
    );
    #[cfg(target_arch = "aarch64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_highbd_filter_intra_edge_neon")]
    fn av1_highbd_filter_intra_edge_neon(
        p: *mut uint16_t,
        sz: core::ffi::c_int,
        strength: core::ffi::c_int,
    );
    #[cfg(target_arch = "x86_64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_highbd_filter_intra_edge_sse4_1")]
    fn av1_highbd_filter_intra_edge_sse4_1(
        p: *mut uint16_t,
        sz: core::ffi::c_int,
        strength: core::ffi::c_int,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_highbd_inv_txfm_add_c")]
    fn av1_highbd_inv_txfm_add_c(
        input: *const tran_low_t,
        dest: *mut uint8_t,
        stride: core::ffi::c_int,
        txfm_param: *const TxfmParam,
    );
    #[cfg(target_arch = "aarch64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_highbd_inv_txfm_add_neon")]
    fn av1_highbd_inv_txfm_add_neon(
        input: *const tran_low_t,
        dest: *mut uint8_t,
        stride: core::ffi::c_int,
        txfm_param: *const TxfmParam,
    );
    #[cfg(target_arch = "x86_64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_highbd_inv_txfm_add_sse4_1")]
    fn av1_highbd_inv_txfm_add_sse4_1(
        input: *const tran_low_t,
        dest: *mut uint8_t,
        stride: core::ffi::c_int,
        txfm_param: *const TxfmParam,
    );
    #[cfg(target_arch = "x86_64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_highbd_inv_txfm_add_avx2")]
    fn av1_highbd_inv_txfm_add_avx2(
        input: *const tran_low_t,
        dest: *mut uint8_t,
        stride: core::ffi::c_int,
        txfm_param: *const TxfmParam,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_highbd_quantize_fp_c")]
    fn av1_highbd_quantize_fp_c(
        coeff_ptr: *const tran_low_t,
        n_coeffs: intptr_t,
        zbin_ptr: *const int16_t,
        round_ptr: *const int16_t,
        quant_ptr: *const int16_t,
        quant_shift_ptr: *const int16_t,
        qcoeff_ptr: *mut tran_low_t,
        dqcoeff_ptr: *mut tran_low_t,
        dequant_ptr: *const int16_t,
        eob_ptr: *mut uint16_t,
        scan: *const int16_t,
        iscan: *const int16_t,
        log_scale: core::ffi::c_int,
    );
    #[cfg(target_arch = "aarch64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_highbd_quantize_fp_neon")]
    fn av1_highbd_quantize_fp_neon(
        coeff_ptr: *const tran_low_t,
        n_coeffs: intptr_t,
        zbin_ptr: *const int16_t,
        round_ptr: *const int16_t,
        quant_ptr: *const int16_t,
        quant_shift_ptr: *const int16_t,
        qcoeff_ptr: *mut tran_low_t,
        dqcoeff_ptr: *mut tran_low_t,
        dequant_ptr: *const int16_t,
        eob_ptr: *mut uint16_t,
        scan: *const int16_t,
        iscan: *const int16_t,
        log_scale: core::ffi::c_int,
    );
    #[cfg(target_arch = "x86_64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_highbd_quantize_fp_sse4_1")]
    fn av1_highbd_quantize_fp_sse4_1(
        coeff_ptr: *const tran_low_t,
        n_coeffs: intptr_t,
        zbin_ptr: *const int16_t,
        round_ptr: *const int16_t,
        quant_ptr: *const int16_t,
        quant_shift_ptr: *const int16_t,
        qcoeff_ptr: *mut tran_low_t,
        dqcoeff_ptr: *mut tran_low_t,
        dequant_ptr: *const int16_t,
        eob_ptr: *mut uint16_t,
        scan: *const int16_t,
        iscan: *const int16_t,
        log_scale: core::ffi::c_int,
    );
    #[cfg(target_arch = "x86_64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_highbd_quantize_fp_avx2")]
    fn av1_highbd_quantize_fp_avx2(
        coeff_ptr: *const tran_low_t,
        n_coeffs: intptr_t,
        zbin_ptr: *const int16_t,
        round_ptr: *const int16_t,
        quant_ptr: *const int16_t,
        quant_shift_ptr: *const int16_t,
        qcoeff_ptr: *mut tran_low_t,
        dqcoeff_ptr: *mut tran_low_t,
        dequant_ptr: *const int16_t,
        eob_ptr: *mut uint16_t,
        scan: *const int16_t,
        iscan: *const int16_t,
        log_scale: core::ffi::c_int,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_highbd_upsample_intra_edge_c")]
    fn av1_highbd_upsample_intra_edge_c(
        p: *mut uint16_t,
        sz: core::ffi::c_int,
        bd: core::ffi::c_int,
    );
    #[cfg(target_arch = "aarch64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_highbd_upsample_intra_edge_neon")]
    fn av1_highbd_upsample_intra_edge_neon(
        p: *mut uint16_t,
        sz: core::ffi::c_int,
        bd: core::ffi::c_int,
    );
    #[cfg(target_arch = "x86_64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_highbd_upsample_intra_edge_sse4_1")]
    fn av1_highbd_upsample_intra_edge_sse4_1(
        p: *mut uint16_t,
        sz: core::ffi::c_int,
        bd: core::ffi::c_int,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_highbd_wiener_convolve_add_src_c")]
    fn av1_highbd_wiener_convolve_add_src_c(
        src: *const uint8_t,
        src_stride: ptrdiff_t,
        dst: *mut uint8_t,
        dst_stride: ptrdiff_t,
        filter_x: *const int16_t,
        x_step_q4: core::ffi::c_int,
        filter_y: *const int16_t,
        y_step_q4: core::ffi::c_int,
        w: core::ffi::c_int,
        h: core::ffi::c_int,
        conv_params: *const WienerConvolveParams,
        bd: core::ffi::c_int,
    );
    #[cfg(target_arch = "aarch64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_highbd_wiener_convolve_add_src_neon")]
    fn av1_highbd_wiener_convolve_add_src_neon(
        src: *const uint8_t,
        src_stride: ptrdiff_t,
        dst: *mut uint8_t,
        dst_stride: ptrdiff_t,
        filter_x: *const int16_t,
        x_step_q4: core::ffi::c_int,
        filter_y: *const int16_t,
        y_step_q4: core::ffi::c_int,
        w: core::ffi::c_int,
        h: core::ffi::c_int,
        conv_params: *const WienerConvolveParams,
        bd: core::ffi::c_int,
    );
    #[cfg(target_arch = "x86_64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_highbd_wiener_convolve_add_src_ssse3")]
    fn av1_highbd_wiener_convolve_add_src_ssse3(
        src: *const uint8_t,
        src_stride: ptrdiff_t,
        dst: *mut uint8_t,
        dst_stride: ptrdiff_t,
        filter_x: *const int16_t,
        x_step_q4: core::ffi::c_int,
        filter_y: *const int16_t,
        y_step_q4: core::ffi::c_int,
        w: core::ffi::c_int,
        h: core::ffi::c_int,
        conv_params: *const WienerConvolveParams,
        bd: core::ffi::c_int,
    );
    #[cfg(target_arch = "x86_64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_highbd_wiener_convolve_add_src_avx2")]
    fn av1_highbd_wiener_convolve_add_src_avx2(
        src: *const uint8_t,
        src_stride: ptrdiff_t,
        dst: *mut uint8_t,
        dst_stride: ptrdiff_t,
        filter_x: *const int16_t,
        x_step_q4: core::ffi::c_int,
        filter_y: *const int16_t,
        y_step_q4: core::ffi::c_int,
        w: core::ffi::c_int,
        h: core::ffi::c_int,
        conv_params: *const WienerConvolveParams,
        bd: core::ffi::c_int,
    );
    #[cfg(target_arch = "x86_64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_interp_cubic_rate_dist_c")]
    fn av1_interp_cubic_rate_dist_c(
        p1: *const core::ffi::c_double,
        p2: *const core::ffi::c_double,
        x: core::ffi::c_double,
        rate_dist_f: *mut core::ffi::c_double,
    );
    #[cfg(target_arch = "x86_64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_interp_cubic_rate_dist_sse2")]
    fn av1_interp_cubic_rate_dist_sse2(
        p1: *const core::ffi::c_double,
        p2: *const core::ffi::c_double,
        x: core::ffi::c_double,
        rate_dist_f: *mut core::ffi::c_double,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_inv_txfm_add_c")]
    fn av1_inv_txfm_add_c(
        dqcoeff: *const tran_low_t,
        dst: *mut uint8_t,
        stride: core::ffi::c_int,
        txfm_param: *const TxfmParam,
    );
    #[cfg(target_arch = "aarch64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_inv_txfm_add_neon")]
    fn av1_inv_txfm_add_neon(
        dqcoeff: *const tran_low_t,
        dst: *mut uint8_t,
        stride: core::ffi::c_int,
        txfm_param: *const TxfmParam,
    );
    #[cfg(target_arch = "x86_64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_inv_txfm_add_ssse3")]
    fn av1_inv_txfm_add_ssse3(
        dqcoeff: *const tran_low_t,
        dst: *mut uint8_t,
        stride: core::ffi::c_int,
        txfm_param: *const TxfmParam,
    );
    #[cfg(target_arch = "x86_64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_inv_txfm_add_avx2")]
    fn av1_inv_txfm_add_avx2(
        dqcoeff: *const tran_low_t,
        dst: *mut uint8_t,
        stride: core::ffi::c_int,
        txfm_param: *const TxfmParam,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_lowbd_fwd_txfm_c")]
    fn av1_lowbd_fwd_txfm_c(
        src_diff: *const int16_t,
        coeff: *mut tran_low_t,
        diff_stride: core::ffi::c_int,
        txfm_param: *mut TxfmParam,
    );
    #[cfg(target_arch = "aarch64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_lowbd_fwd_txfm_neon")]
    fn av1_lowbd_fwd_txfm_neon(
        src_diff: *const int16_t,
        coeff: *mut tran_low_t,
        diff_stride: core::ffi::c_int,
        txfm_param: *mut TxfmParam,
    );
    #[cfg(target_arch = "x86_64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_lowbd_fwd_txfm_sse4_1")]
    fn av1_lowbd_fwd_txfm_sse4_1(
        src_diff: *const int16_t,
        coeff: *mut tran_low_t,
        diff_stride: core::ffi::c_int,
        txfm_param: *mut TxfmParam,
    );
    #[cfg(target_arch = "x86_64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_lowbd_fwd_txfm_avx2")]
    fn av1_lowbd_fwd_txfm_avx2(
        src_diff: *const int16_t,
        coeff: *mut tran_low_t,
        diff_stride: core::ffi::c_int,
        txfm_param: *mut TxfmParam,
    );
    #[cfg(target_arch = "x86_64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_nn_fast_softmax_16_c")]
    fn av1_nn_fast_softmax_16_c(
        input_nodes: *const core::ffi::c_float,
        output: *mut core::ffi::c_float,
    );
    #[cfg(target_arch = "x86_64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_nn_fast_softmax_16_sse3")]
    fn av1_nn_fast_softmax_16_sse3(
        input_nodes: *const core::ffi::c_float,
        output: *mut core::ffi::c_float,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_nn_predict_c")]
    fn av1_nn_predict_c(
        input_nodes: *const core::ffi::c_float,
        nn_config: *const NN_CONFIG,
        reduce_prec: core::ffi::c_int,
        output: *mut core::ffi::c_float,
    );
    #[cfg(target_arch = "aarch64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_nn_predict_neon")]
    fn av1_nn_predict_neon(
        input_nodes: *const core::ffi::c_float,
        nn_config: *const NN_CONFIG,
        reduce_prec: core::ffi::c_int,
        output: *mut core::ffi::c_float,
    );
    #[cfg(target_arch = "x86_64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_nn_predict_sse3")]
    fn av1_nn_predict_sse3(
        input_nodes: *const core::ffi::c_float,
        nn_config: *const NN_CONFIG,
        reduce_prec: core::ffi::c_int,
        output: *mut core::ffi::c_float,
    );
    #[cfg(target_arch = "x86_64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_nn_predict_avx2")]
    fn av1_nn_predict_avx2(
        input_nodes: *const core::ffi::c_float,
        nn_config: *const NN_CONFIG,
        reduce_prec: core::ffi::c_int,
        output: *mut core::ffi::c_float,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_quantize_fp_c")]
    fn av1_quantize_fp_c(
        coeff_ptr: *const tran_low_t,
        n_coeffs: intptr_t,
        zbin_ptr: *const int16_t,
        round_ptr: *const int16_t,
        quant_ptr: *const int16_t,
        quant_shift_ptr: *const int16_t,
        qcoeff_ptr: *mut tran_low_t,
        dqcoeff_ptr: *mut tran_low_t,
        dequant_ptr: *const int16_t,
        eob_ptr: *mut uint16_t,
        scan: *const int16_t,
        iscan: *const int16_t,
    );
    #[cfg(target_arch = "aarch64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_quantize_fp_neon")]
    fn av1_quantize_fp_neon(
        coeff_ptr: *const tran_low_t,
        n_coeffs: intptr_t,
        zbin_ptr: *const int16_t,
        round_ptr: *const int16_t,
        quant_ptr: *const int16_t,
        quant_shift_ptr: *const int16_t,
        qcoeff_ptr: *mut tran_low_t,
        dqcoeff_ptr: *mut tran_low_t,
        dequant_ptr: *const int16_t,
        eob_ptr: *mut uint16_t,
        scan: *const int16_t,
        iscan: *const int16_t,
    );
    #[cfg(target_arch = "x86_64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_quantize_fp_sse2")]
    fn av1_quantize_fp_sse2(
        coeff_ptr: *const tran_low_t,
        n_coeffs: intptr_t,
        zbin_ptr: *const int16_t,
        round_ptr: *const int16_t,
        quant_ptr: *const int16_t,
        quant_shift_ptr: *const int16_t,
        qcoeff_ptr: *mut tran_low_t,
        dqcoeff_ptr: *mut tran_low_t,
        dequant_ptr: *const int16_t,
        eob_ptr: *mut uint16_t,
        scan: *const int16_t,
        iscan: *const int16_t,
    );
    #[cfg(target_arch = "x86_64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_quantize_fp_avx2")]
    fn av1_quantize_fp_avx2(
        coeff_ptr: *const tran_low_t,
        n_coeffs: intptr_t,
        zbin_ptr: *const int16_t,
        round_ptr: *const int16_t,
        quant_ptr: *const int16_t,
        quant_shift_ptr: *const int16_t,
        qcoeff_ptr: *mut tran_low_t,
        dqcoeff_ptr: *mut tran_low_t,
        dequant_ptr: *const int16_t,
        eob_ptr: *mut uint16_t,
        scan: *const int16_t,
        iscan: *const int16_t,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_quantize_fp_32x32_c")]
    fn av1_quantize_fp_32x32_c(
        coeff_ptr: *const tran_low_t,
        n_coeffs: intptr_t,
        zbin_ptr: *const int16_t,
        round_ptr: *const int16_t,
        quant_ptr: *const int16_t,
        quant_shift_ptr: *const int16_t,
        qcoeff_ptr: *mut tran_low_t,
        dqcoeff_ptr: *mut tran_low_t,
        dequant_ptr: *const int16_t,
        eob_ptr: *mut uint16_t,
        scan: *const int16_t,
        iscan: *const int16_t,
    );
    #[cfg(target_arch = "aarch64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_quantize_fp_32x32_neon")]
    fn av1_quantize_fp_32x32_neon(
        coeff_ptr: *const tran_low_t,
        n_coeffs: intptr_t,
        zbin_ptr: *const int16_t,
        round_ptr: *const int16_t,
        quant_ptr: *const int16_t,
        quant_shift_ptr: *const int16_t,
        qcoeff_ptr: *mut tran_low_t,
        dqcoeff_ptr: *mut tran_low_t,
        dequant_ptr: *const int16_t,
        eob_ptr: *mut uint16_t,
        scan: *const int16_t,
        iscan: *const int16_t,
    );
    #[cfg(target_arch = "x86_64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_quantize_fp_32x32_avx2")]
    fn av1_quantize_fp_32x32_avx2(
        coeff_ptr: *const tran_low_t,
        n_coeffs: intptr_t,
        zbin_ptr: *const int16_t,
        round_ptr: *const int16_t,
        quant_ptr: *const int16_t,
        quant_shift_ptr: *const int16_t,
        qcoeff_ptr: *mut tran_low_t,
        dqcoeff_ptr: *mut tran_low_t,
        dequant_ptr: *const int16_t,
        eob_ptr: *mut uint16_t,
        scan: *const int16_t,
        iscan: *const int16_t,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_quantize_fp_64x64_c")]
    fn av1_quantize_fp_64x64_c(
        coeff_ptr: *const tran_low_t,
        n_coeffs: intptr_t,
        zbin_ptr: *const int16_t,
        round_ptr: *const int16_t,
        quant_ptr: *const int16_t,
        quant_shift_ptr: *const int16_t,
        qcoeff_ptr: *mut tran_low_t,
        dqcoeff_ptr: *mut tran_low_t,
        dequant_ptr: *const int16_t,
        eob_ptr: *mut uint16_t,
        scan: *const int16_t,
        iscan: *const int16_t,
    );
    #[cfg(target_arch = "aarch64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_quantize_fp_64x64_neon")]
    fn av1_quantize_fp_64x64_neon(
        coeff_ptr: *const tran_low_t,
        n_coeffs: intptr_t,
        zbin_ptr: *const int16_t,
        round_ptr: *const int16_t,
        quant_ptr: *const int16_t,
        quant_shift_ptr: *const int16_t,
        qcoeff_ptr: *mut tran_low_t,
        dqcoeff_ptr: *mut tran_low_t,
        dequant_ptr: *const int16_t,
        eob_ptr: *mut uint16_t,
        scan: *const int16_t,
        iscan: *const int16_t,
    );
    #[cfg(target_arch = "x86_64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_quantize_fp_64x64_avx2")]
    fn av1_quantize_fp_64x64_avx2(
        coeff_ptr: *const tran_low_t,
        n_coeffs: intptr_t,
        zbin_ptr: *const int16_t,
        round_ptr: *const int16_t,
        quant_ptr: *const int16_t,
        quant_shift_ptr: *const int16_t,
        qcoeff_ptr: *mut tran_low_t,
        dqcoeff_ptr: *mut tran_low_t,
        dequant_ptr: *const int16_t,
        eob_ptr: *mut uint16_t,
        scan: *const int16_t,
        iscan: *const int16_t,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_quantize_lp_c")]
    fn av1_quantize_lp_c(
        coeff_ptr: *const int16_t,
        n_coeffs: intptr_t,
        round_ptr: *const int16_t,
        quant_ptr: *const int16_t,
        qcoeff_ptr: *mut int16_t,
        dqcoeff_ptr: *mut int16_t,
        dequant_ptr: *const int16_t,
        eob_ptr: *mut uint16_t,
        scan: *const int16_t,
        iscan: *const int16_t,
    );
    #[cfg(target_arch = "aarch64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_quantize_lp_neon")]
    fn av1_quantize_lp_neon(
        coeff_ptr: *const int16_t,
        n_coeffs: intptr_t,
        round_ptr: *const int16_t,
        quant_ptr: *const int16_t,
        qcoeff_ptr: *mut int16_t,
        dqcoeff_ptr: *mut int16_t,
        dequant_ptr: *const int16_t,
        eob_ptr: *mut uint16_t,
        scan: *const int16_t,
        iscan: *const int16_t,
    );
    #[cfg(target_arch = "x86_64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_quantize_lp_sse2")]
    fn av1_quantize_lp_sse2(
        coeff_ptr: *const int16_t,
        n_coeffs: intptr_t,
        round_ptr: *const int16_t,
        quant_ptr: *const int16_t,
        qcoeff_ptr: *mut int16_t,
        dqcoeff_ptr: *mut int16_t,
        dequant_ptr: *const int16_t,
        eob_ptr: *mut uint16_t,
        scan: *const int16_t,
        iscan: *const int16_t,
    );
    #[cfg(target_arch = "x86_64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_quantize_lp_avx2")]
    fn av1_quantize_lp_avx2(
        coeff_ptr: *const int16_t,
        n_coeffs: intptr_t,
        round_ptr: *const int16_t,
        quant_ptr: *const int16_t,
        qcoeff_ptr: *mut int16_t,
        dqcoeff_ptr: *mut int16_t,
        dequant_ptr: *const int16_t,
        eob_ptr: *mut uint16_t,
        scan: *const int16_t,
        iscan: *const int16_t,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_round_shift_array_c")]
    fn av1_round_shift_array_c(
        arr: *mut int32_t,
        size: core::ffi::c_int,
        bit: core::ffi::c_int,
    );
    #[cfg(target_arch = "aarch64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_round_shift_array_neon")]
    fn av1_round_shift_array_neon(
        arr: *mut int32_t,
        size: core::ffi::c_int,
        bit: core::ffi::c_int,
    );
    #[cfg(target_arch = "x86_64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_round_shift_array_sse4_1")]
    fn av1_round_shift_array_sse4_1(
        arr: *mut int32_t,
        size: core::ffi::c_int,
        bit: core::ffi::c_int,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_selfguided_restoration_c")]
    fn av1_selfguided_restoration_c(
        dgd8: *const uint8_t,
        width: core::ffi::c_int,
        height: core::ffi::c_int,
        dgd_stride: core::ffi::c_int,
        flt0: *mut int32_t,
        flt1: *mut int32_t,
        flt_stride: core::ffi::c_int,
        sgr_params_idx: core::ffi::c_int,
        bit_depth: core::ffi::c_int,
        highbd: core::ffi::c_int,
    ) -> core::ffi::c_int;
    #[cfg(target_arch = "aarch64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_selfguided_restoration_neon")]
    fn av1_selfguided_restoration_neon(
        dgd8: *const uint8_t,
        width: core::ffi::c_int,
        height: core::ffi::c_int,
        dgd_stride: core::ffi::c_int,
        flt0: *mut int32_t,
        flt1: *mut int32_t,
        flt_stride: core::ffi::c_int,
        sgr_params_idx: core::ffi::c_int,
        bit_depth: core::ffi::c_int,
        highbd: core::ffi::c_int,
    ) -> core::ffi::c_int;
    #[cfg(target_arch = "x86_64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_selfguided_restoration_sse4_1")]
    fn av1_selfguided_restoration_sse4_1(
        dgd8: *const uint8_t,
        width: core::ffi::c_int,
        height: core::ffi::c_int,
        dgd_stride: core::ffi::c_int,
        flt0: *mut int32_t,
        flt1: *mut int32_t,
        flt_stride: core::ffi::c_int,
        sgr_params_idx: core::ffi::c_int,
        bit_depth: core::ffi::c_int,
        highbd: core::ffi::c_int,
    ) -> core::ffi::c_int;
    #[cfg(target_arch = "x86_64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_selfguided_restoration_avx2")]
    fn av1_selfguided_restoration_avx2(
        dgd8: *const uint8_t,
        width: core::ffi::c_int,
        height: core::ffi::c_int,
        dgd_stride: core::ffi::c_int,
        flt0: *mut int32_t,
        flt1: *mut int32_t,
        flt_stride: core::ffi::c_int,
        sgr_params_idx: core::ffi::c_int,
        bit_depth: core::ffi::c_int,
        highbd: core::ffi::c_int,
    ) -> core::ffi::c_int;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_txb_init_levels_c")]
    fn av1_txb_init_levels_c(
        coeff: *const tran_low_t,
        width: core::ffi::c_int,
        height: core::ffi::c_int,
        levels: *mut uint8_t,
    );
    #[cfg(target_arch = "aarch64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_txb_init_levels_neon")]
    fn av1_txb_init_levels_neon(
        coeff: *const tran_low_t,
        width: core::ffi::c_int,
        height: core::ffi::c_int,
        levels: *mut uint8_t,
    );
    #[cfg(target_arch = "x86_64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_txb_init_levels_sse4_1")]
    fn av1_txb_init_levels_sse4_1(
        coeff: *const tran_low_t,
        width: core::ffi::c_int,
        height: core::ffi::c_int,
        levels: *mut uint8_t,
    );
    #[cfg(target_arch = "x86_64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_txb_init_levels_avx2")]
    fn av1_txb_init_levels_avx2(
        coeff: *const tran_low_t,
        width: core::ffi::c_int,
        height: core::ffi::c_int,
        levels: *mut uint8_t,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_upsample_intra_edge_c")]
    fn av1_upsample_intra_edge_c(p: *mut uint8_t, sz: core::ffi::c_int);
    #[cfg(target_arch = "aarch64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_upsample_intra_edge_neon")]
    fn av1_upsample_intra_edge_neon(p: *mut uint8_t, sz: core::ffi::c_int);
    #[cfg(target_arch = "x86_64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_upsample_intra_edge_sse4_1")]
    fn av1_upsample_intra_edge_sse4_1(p: *mut uint8_t, sz: core::ffi::c_int);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_wiener_convolve_add_src_c")]
    fn av1_wiener_convolve_add_src_c(
        src: *const uint8_t,
        src_stride: ptrdiff_t,
        dst: *mut uint8_t,
        dst_stride: ptrdiff_t,
        filter_x: *const int16_t,
        x_step_q4: core::ffi::c_int,
        filter_y: *const int16_t,
        y_step_q4: core::ffi::c_int,
        w: core::ffi::c_int,
        h: core::ffi::c_int,
        conv_params: *const WienerConvolveParams,
    );
    #[cfg(target_arch = "aarch64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_wiener_convolve_add_src_neon")]
    fn av1_wiener_convolve_add_src_neon(
        src: *const uint8_t,
        src_stride: ptrdiff_t,
        dst: *mut uint8_t,
        dst_stride: ptrdiff_t,
        filter_x: *const int16_t,
        x_step_q4: core::ffi::c_int,
        filter_y: *const int16_t,
        y_step_q4: core::ffi::c_int,
        w: core::ffi::c_int,
        h: core::ffi::c_int,
        conv_params: *const WienerConvolveParams,
    );
    #[cfg(target_arch = "x86_64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_wiener_convolve_add_src_sse2")]
    fn av1_wiener_convolve_add_src_sse2(
        src: *const uint8_t,
        src_stride: ptrdiff_t,
        dst: *mut uint8_t,
        dst_stride: ptrdiff_t,
        filter_x: *const int16_t,
        x_step_q4: core::ffi::c_int,
        filter_y: *const int16_t,
        y_step_q4: core::ffi::c_int,
        w: core::ffi::c_int,
        h: core::ffi::c_int,
        conv_params: *const WienerConvolveParams,
    );
    #[cfg(target_arch = "x86_64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_wiener_convolve_add_src_avx2")]
    fn av1_wiener_convolve_add_src_avx2(
        src: *const uint8_t,
        src_stride: ptrdiff_t,
        dst: *mut uint8_t,
        dst_stride: ptrdiff_t,
        filter_x: *const int16_t,
        x_step_q4: core::ffi::c_int,
        filter_y: *const int16_t,
        y_step_q4: core::ffi::c_int,
        w: core::ffi::c_int,
        h: core::ffi::c_int,
        conv_params: *const WienerConvolveParams,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_cdef_copy_rect8_16bit_to_16bit_c")]
    fn cdef_copy_rect8_16bit_to_16bit_c(
        dst: *mut uint16_t,
        dstride: core::ffi::c_int,
        src: *const uint16_t,
        sstride: core::ffi::c_int,
        width: core::ffi::c_int,
        height: core::ffi::c_int,
    );
    #[cfg(target_arch = "aarch64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_cdef_copy_rect8_16bit_to_16bit_neon")]
    fn cdef_copy_rect8_16bit_to_16bit_neon(
        dst: *mut uint16_t,
        dstride: core::ffi::c_int,
        src: *const uint16_t,
        sstride: core::ffi::c_int,
        width: core::ffi::c_int,
        height: core::ffi::c_int,
    );
    #[cfg(target_arch = "x86_64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_cdef_copy_rect8_16bit_to_16bit_sse4_1")]
    fn cdef_copy_rect8_16bit_to_16bit_sse4_1(
        dst: *mut uint16_t,
        dstride: core::ffi::c_int,
        src: *const uint16_t,
        sstride: core::ffi::c_int,
        width: core::ffi::c_int,
        height: core::ffi::c_int,
    );
    #[cfg(target_arch = "x86_64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_cdef_copy_rect8_16bit_to_16bit_avx2")]
    fn cdef_copy_rect8_16bit_to_16bit_avx2(
        dst: *mut uint16_t,
        dstride: core::ffi::c_int,
        src: *const uint16_t,
        sstride: core::ffi::c_int,
        width: core::ffi::c_int,
        height: core::ffi::c_int,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_cdef_copy_rect8_8bit_to_16bit_c")]
    fn cdef_copy_rect8_8bit_to_16bit_c(
        dst: *mut uint16_t,
        dstride: core::ffi::c_int,
        src: *const uint8_t,
        sstride: core::ffi::c_int,
        width: core::ffi::c_int,
        height: core::ffi::c_int,
    );
    #[cfg(target_arch = "aarch64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_cdef_copy_rect8_8bit_to_16bit_neon")]
    fn cdef_copy_rect8_8bit_to_16bit_neon(
        dst: *mut uint16_t,
        dstride: core::ffi::c_int,
        src: *const uint8_t,
        sstride: core::ffi::c_int,
        width: core::ffi::c_int,
        height: core::ffi::c_int,
    );
    #[cfg(target_arch = "x86_64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_cdef_copy_rect8_8bit_to_16bit_sse4_1")]
    fn cdef_copy_rect8_8bit_to_16bit_sse4_1(
        dst: *mut uint16_t,
        dstride: core::ffi::c_int,
        src: *const uint8_t,
        sstride: core::ffi::c_int,
        width: core::ffi::c_int,
        height: core::ffi::c_int,
    );
    #[cfg(target_arch = "x86_64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_cdef_copy_rect8_8bit_to_16bit_avx2")]
    fn cdef_copy_rect8_8bit_to_16bit_avx2(
        dst: *mut uint16_t,
        dstride: core::ffi::c_int,
        src: *const uint8_t,
        sstride: core::ffi::c_int,
        width: core::ffi::c_int,
        height: core::ffi::c_int,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_cdef_filter_16_0_c")]
    fn cdef_filter_16_0_c(
        dst16: *mut core::ffi::c_void,
        dstride: core::ffi::c_int,
        in_0: *const uint16_t,
        pri_strength: core::ffi::c_int,
        sec_strength: core::ffi::c_int,
        dir: core::ffi::c_int,
        pri_damping: core::ffi::c_int,
        sec_damping: core::ffi::c_int,
        coeff_shift: core::ffi::c_int,
        block_width: core::ffi::c_int,
        block_height: core::ffi::c_int,
    );
    #[cfg(target_arch = "aarch64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_cdef_filter_16_0_neon")]
    fn cdef_filter_16_0_neon(
        dst16: *mut core::ffi::c_void,
        dstride: core::ffi::c_int,
        in_0: *const uint16_t,
        pri_strength: core::ffi::c_int,
        sec_strength: core::ffi::c_int,
        dir: core::ffi::c_int,
        pri_damping: core::ffi::c_int,
        sec_damping: core::ffi::c_int,
        coeff_shift: core::ffi::c_int,
        block_width: core::ffi::c_int,
        block_height: core::ffi::c_int,
    );
    #[cfg(target_arch = "x86_64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_cdef_filter_16_0_sse4_1")]
    fn cdef_filter_16_0_sse4_1(
        dst16: *mut core::ffi::c_void,
        dstride: core::ffi::c_int,
        in_0: *const uint16_t,
        pri_strength: core::ffi::c_int,
        sec_strength: core::ffi::c_int,
        dir: core::ffi::c_int,
        pri_damping: core::ffi::c_int,
        sec_damping: core::ffi::c_int,
        coeff_shift: core::ffi::c_int,
        block_width: core::ffi::c_int,
        block_height: core::ffi::c_int,
    );
    #[cfg(target_arch = "x86_64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_cdef_filter_16_0_avx2")]
    fn cdef_filter_16_0_avx2(
        dst16: *mut core::ffi::c_void,
        dstride: core::ffi::c_int,
        in_0: *const uint16_t,
        pri_strength: core::ffi::c_int,
        sec_strength: core::ffi::c_int,
        dir: core::ffi::c_int,
        pri_damping: core::ffi::c_int,
        sec_damping: core::ffi::c_int,
        coeff_shift: core::ffi::c_int,
        block_width: core::ffi::c_int,
        block_height: core::ffi::c_int,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_cdef_filter_16_1_c")]
    fn cdef_filter_16_1_c(
        dst16: *mut core::ffi::c_void,
        dstride: core::ffi::c_int,
        in_0: *const uint16_t,
        pri_strength: core::ffi::c_int,
        sec_strength: core::ffi::c_int,
        dir: core::ffi::c_int,
        pri_damping: core::ffi::c_int,
        sec_damping: core::ffi::c_int,
        coeff_shift: core::ffi::c_int,
        block_width: core::ffi::c_int,
        block_height: core::ffi::c_int,
    );
    #[cfg(target_arch = "aarch64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_cdef_filter_16_1_neon")]
    fn cdef_filter_16_1_neon(
        dst16: *mut core::ffi::c_void,
        dstride: core::ffi::c_int,
        in_0: *const uint16_t,
        pri_strength: core::ffi::c_int,
        sec_strength: core::ffi::c_int,
        dir: core::ffi::c_int,
        pri_damping: core::ffi::c_int,
        sec_damping: core::ffi::c_int,
        coeff_shift: core::ffi::c_int,
        block_width: core::ffi::c_int,
        block_height: core::ffi::c_int,
    );
    #[cfg(target_arch = "x86_64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_cdef_filter_16_1_sse4_1")]
    fn cdef_filter_16_1_sse4_1(
        dst16: *mut core::ffi::c_void,
        dstride: core::ffi::c_int,
        in_0: *const uint16_t,
        pri_strength: core::ffi::c_int,
        sec_strength: core::ffi::c_int,
        dir: core::ffi::c_int,
        pri_damping: core::ffi::c_int,
        sec_damping: core::ffi::c_int,
        coeff_shift: core::ffi::c_int,
        block_width: core::ffi::c_int,
        block_height: core::ffi::c_int,
    );
    #[cfg(target_arch = "x86_64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_cdef_filter_16_1_avx2")]
    fn cdef_filter_16_1_avx2(
        dst16: *mut core::ffi::c_void,
        dstride: core::ffi::c_int,
        in_0: *const uint16_t,
        pri_strength: core::ffi::c_int,
        sec_strength: core::ffi::c_int,
        dir: core::ffi::c_int,
        pri_damping: core::ffi::c_int,
        sec_damping: core::ffi::c_int,
        coeff_shift: core::ffi::c_int,
        block_width: core::ffi::c_int,
        block_height: core::ffi::c_int,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_cdef_filter_16_2_c")]
    fn cdef_filter_16_2_c(
        dst16: *mut core::ffi::c_void,
        dstride: core::ffi::c_int,
        in_0: *const uint16_t,
        pri_strength: core::ffi::c_int,
        sec_strength: core::ffi::c_int,
        dir: core::ffi::c_int,
        pri_damping: core::ffi::c_int,
        sec_damping: core::ffi::c_int,
        coeff_shift: core::ffi::c_int,
        block_width: core::ffi::c_int,
        block_height: core::ffi::c_int,
    );
    #[cfg(target_arch = "aarch64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_cdef_filter_16_2_neon")]
    fn cdef_filter_16_2_neon(
        dst16: *mut core::ffi::c_void,
        dstride: core::ffi::c_int,
        in_0: *const uint16_t,
        pri_strength: core::ffi::c_int,
        sec_strength: core::ffi::c_int,
        dir: core::ffi::c_int,
        pri_damping: core::ffi::c_int,
        sec_damping: core::ffi::c_int,
        coeff_shift: core::ffi::c_int,
        block_width: core::ffi::c_int,
        block_height: core::ffi::c_int,
    );
    #[cfg(target_arch = "x86_64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_cdef_filter_16_2_sse4_1")]
    fn cdef_filter_16_2_sse4_1(
        dst16: *mut core::ffi::c_void,
        dstride: core::ffi::c_int,
        in_0: *const uint16_t,
        pri_strength: core::ffi::c_int,
        sec_strength: core::ffi::c_int,
        dir: core::ffi::c_int,
        pri_damping: core::ffi::c_int,
        sec_damping: core::ffi::c_int,
        coeff_shift: core::ffi::c_int,
        block_width: core::ffi::c_int,
        block_height: core::ffi::c_int,
    );
    #[cfg(target_arch = "x86_64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_cdef_filter_16_2_avx2")]
    fn cdef_filter_16_2_avx2(
        dst16: *mut core::ffi::c_void,
        dstride: core::ffi::c_int,
        in_0: *const uint16_t,
        pri_strength: core::ffi::c_int,
        sec_strength: core::ffi::c_int,
        dir: core::ffi::c_int,
        pri_damping: core::ffi::c_int,
        sec_damping: core::ffi::c_int,
        coeff_shift: core::ffi::c_int,
        block_width: core::ffi::c_int,
        block_height: core::ffi::c_int,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_cdef_filter_16_3_c")]
    fn cdef_filter_16_3_c(
        dst16: *mut core::ffi::c_void,
        dstride: core::ffi::c_int,
        in_0: *const uint16_t,
        pri_strength: core::ffi::c_int,
        sec_strength: core::ffi::c_int,
        dir: core::ffi::c_int,
        pri_damping: core::ffi::c_int,
        sec_damping: core::ffi::c_int,
        coeff_shift: core::ffi::c_int,
        block_width: core::ffi::c_int,
        block_height: core::ffi::c_int,
    );
    #[cfg(target_arch = "aarch64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_cdef_filter_16_3_neon")]
    fn cdef_filter_16_3_neon(
        dst16: *mut core::ffi::c_void,
        dstride: core::ffi::c_int,
        in_0: *const uint16_t,
        pri_strength: core::ffi::c_int,
        sec_strength: core::ffi::c_int,
        dir: core::ffi::c_int,
        pri_damping: core::ffi::c_int,
        sec_damping: core::ffi::c_int,
        coeff_shift: core::ffi::c_int,
        block_width: core::ffi::c_int,
        block_height: core::ffi::c_int,
    );
    #[cfg(target_arch = "x86_64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_cdef_filter_16_3_sse4_1")]
    fn cdef_filter_16_3_sse4_1(
        dst16: *mut core::ffi::c_void,
        dstride: core::ffi::c_int,
        in_0: *const uint16_t,
        pri_strength: core::ffi::c_int,
        sec_strength: core::ffi::c_int,
        dir: core::ffi::c_int,
        pri_damping: core::ffi::c_int,
        sec_damping: core::ffi::c_int,
        coeff_shift: core::ffi::c_int,
        block_width: core::ffi::c_int,
        block_height: core::ffi::c_int,
    );
    #[cfg(target_arch = "x86_64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_cdef_filter_16_3_avx2")]
    fn cdef_filter_16_3_avx2(
        dst16: *mut core::ffi::c_void,
        dstride: core::ffi::c_int,
        in_0: *const uint16_t,
        pri_strength: core::ffi::c_int,
        sec_strength: core::ffi::c_int,
        dir: core::ffi::c_int,
        pri_damping: core::ffi::c_int,
        sec_damping: core::ffi::c_int,
        coeff_shift: core::ffi::c_int,
        block_width: core::ffi::c_int,
        block_height: core::ffi::c_int,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_cdef_filter_8_0_c")]
    fn cdef_filter_8_0_c(
        dst8: *mut core::ffi::c_void,
        dstride: core::ffi::c_int,
        in_0: *const uint16_t,
        pri_strength: core::ffi::c_int,
        sec_strength: core::ffi::c_int,
        dir: core::ffi::c_int,
        pri_damping: core::ffi::c_int,
        sec_damping: core::ffi::c_int,
        coeff_shift: core::ffi::c_int,
        block_width: core::ffi::c_int,
        block_height: core::ffi::c_int,
    );
    #[cfg(target_arch = "aarch64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_cdef_filter_8_0_neon")]
    fn cdef_filter_8_0_neon(
        dst8: *mut core::ffi::c_void,
        dstride: core::ffi::c_int,
        in_0: *const uint16_t,
        pri_strength: core::ffi::c_int,
        sec_strength: core::ffi::c_int,
        dir: core::ffi::c_int,
        pri_damping: core::ffi::c_int,
        sec_damping: core::ffi::c_int,
        coeff_shift: core::ffi::c_int,
        block_width: core::ffi::c_int,
        block_height: core::ffi::c_int,
    );
    #[cfg(target_arch = "x86_64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_cdef_filter_8_0_sse4_1")]
    fn cdef_filter_8_0_sse4_1(
        dst8: *mut core::ffi::c_void,
        dstride: core::ffi::c_int,
        in_0: *const uint16_t,
        pri_strength: core::ffi::c_int,
        sec_strength: core::ffi::c_int,
        dir: core::ffi::c_int,
        pri_damping: core::ffi::c_int,
        sec_damping: core::ffi::c_int,
        coeff_shift: core::ffi::c_int,
        block_width: core::ffi::c_int,
        block_height: core::ffi::c_int,
    );
    #[cfg(target_arch = "x86_64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_cdef_filter_8_0_avx2")]
    fn cdef_filter_8_0_avx2(
        dst8: *mut core::ffi::c_void,
        dstride: core::ffi::c_int,
        in_0: *const uint16_t,
        pri_strength: core::ffi::c_int,
        sec_strength: core::ffi::c_int,
        dir: core::ffi::c_int,
        pri_damping: core::ffi::c_int,
        sec_damping: core::ffi::c_int,
        coeff_shift: core::ffi::c_int,
        block_width: core::ffi::c_int,
        block_height: core::ffi::c_int,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_cdef_filter_8_1_c")]
    fn cdef_filter_8_1_c(
        dst8: *mut core::ffi::c_void,
        dstride: core::ffi::c_int,
        in_0: *const uint16_t,
        pri_strength: core::ffi::c_int,
        sec_strength: core::ffi::c_int,
        dir: core::ffi::c_int,
        pri_damping: core::ffi::c_int,
        sec_damping: core::ffi::c_int,
        coeff_shift: core::ffi::c_int,
        block_width: core::ffi::c_int,
        block_height: core::ffi::c_int,
    );
    #[cfg(target_arch = "aarch64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_cdef_filter_8_1_neon")]
    fn cdef_filter_8_1_neon(
        dst8: *mut core::ffi::c_void,
        dstride: core::ffi::c_int,
        in_0: *const uint16_t,
        pri_strength: core::ffi::c_int,
        sec_strength: core::ffi::c_int,
        dir: core::ffi::c_int,
        pri_damping: core::ffi::c_int,
        sec_damping: core::ffi::c_int,
        coeff_shift: core::ffi::c_int,
        block_width: core::ffi::c_int,
        block_height: core::ffi::c_int,
    );
    #[cfg(target_arch = "x86_64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_cdef_filter_8_1_sse4_1")]
    fn cdef_filter_8_1_sse4_1(
        dst8: *mut core::ffi::c_void,
        dstride: core::ffi::c_int,
        in_0: *const uint16_t,
        pri_strength: core::ffi::c_int,
        sec_strength: core::ffi::c_int,
        dir: core::ffi::c_int,
        pri_damping: core::ffi::c_int,
        sec_damping: core::ffi::c_int,
        coeff_shift: core::ffi::c_int,
        block_width: core::ffi::c_int,
        block_height: core::ffi::c_int,
    );
    #[cfg(target_arch = "x86_64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_cdef_filter_8_1_avx2")]
    fn cdef_filter_8_1_avx2(
        dst8: *mut core::ffi::c_void,
        dstride: core::ffi::c_int,
        in_0: *const uint16_t,
        pri_strength: core::ffi::c_int,
        sec_strength: core::ffi::c_int,
        dir: core::ffi::c_int,
        pri_damping: core::ffi::c_int,
        sec_damping: core::ffi::c_int,
        coeff_shift: core::ffi::c_int,
        block_width: core::ffi::c_int,
        block_height: core::ffi::c_int,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_cdef_filter_8_2_c")]
    fn cdef_filter_8_2_c(
        dst8: *mut core::ffi::c_void,
        dstride: core::ffi::c_int,
        in_0: *const uint16_t,
        pri_strength: core::ffi::c_int,
        sec_strength: core::ffi::c_int,
        dir: core::ffi::c_int,
        pri_damping: core::ffi::c_int,
        sec_damping: core::ffi::c_int,
        coeff_shift: core::ffi::c_int,
        block_width: core::ffi::c_int,
        block_height: core::ffi::c_int,
    );
    #[cfg(target_arch = "aarch64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_cdef_filter_8_2_neon")]
    fn cdef_filter_8_2_neon(
        dst8: *mut core::ffi::c_void,
        dstride: core::ffi::c_int,
        in_0: *const uint16_t,
        pri_strength: core::ffi::c_int,
        sec_strength: core::ffi::c_int,
        dir: core::ffi::c_int,
        pri_damping: core::ffi::c_int,
        sec_damping: core::ffi::c_int,
        coeff_shift: core::ffi::c_int,
        block_width: core::ffi::c_int,
        block_height: core::ffi::c_int,
    );
    #[cfg(target_arch = "x86_64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_cdef_filter_8_2_sse4_1")]
    fn cdef_filter_8_2_sse4_1(
        dst8: *mut core::ffi::c_void,
        dstride: core::ffi::c_int,
        in_0: *const uint16_t,
        pri_strength: core::ffi::c_int,
        sec_strength: core::ffi::c_int,
        dir: core::ffi::c_int,
        pri_damping: core::ffi::c_int,
        sec_damping: core::ffi::c_int,
        coeff_shift: core::ffi::c_int,
        block_width: core::ffi::c_int,
        block_height: core::ffi::c_int,
    );
    #[cfg(target_arch = "x86_64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_cdef_filter_8_2_avx2")]
    fn cdef_filter_8_2_avx2(
        dst8: *mut core::ffi::c_void,
        dstride: core::ffi::c_int,
        in_0: *const uint16_t,
        pri_strength: core::ffi::c_int,
        sec_strength: core::ffi::c_int,
        dir: core::ffi::c_int,
        pri_damping: core::ffi::c_int,
        sec_damping: core::ffi::c_int,
        coeff_shift: core::ffi::c_int,
        block_width: core::ffi::c_int,
        block_height: core::ffi::c_int,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_cdef_filter_8_3_c")]
    fn cdef_filter_8_3_c(
        dst8: *mut core::ffi::c_void,
        dstride: core::ffi::c_int,
        in_0: *const uint16_t,
        pri_strength: core::ffi::c_int,
        sec_strength: core::ffi::c_int,
        dir: core::ffi::c_int,
        pri_damping: core::ffi::c_int,
        sec_damping: core::ffi::c_int,
        coeff_shift: core::ffi::c_int,
        block_width: core::ffi::c_int,
        block_height: core::ffi::c_int,
    );
    #[cfg(target_arch = "aarch64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_cdef_filter_8_3_neon")]
    fn cdef_filter_8_3_neon(
        dst8: *mut core::ffi::c_void,
        dstride: core::ffi::c_int,
        in_0: *const uint16_t,
        pri_strength: core::ffi::c_int,
        sec_strength: core::ffi::c_int,
        dir: core::ffi::c_int,
        pri_damping: core::ffi::c_int,
        sec_damping: core::ffi::c_int,
        coeff_shift: core::ffi::c_int,
        block_width: core::ffi::c_int,
        block_height: core::ffi::c_int,
    );
    #[cfg(target_arch = "x86_64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_cdef_filter_8_3_sse4_1")]
    fn cdef_filter_8_3_sse4_1(
        dst8: *mut core::ffi::c_void,
        dstride: core::ffi::c_int,
        in_0: *const uint16_t,
        pri_strength: core::ffi::c_int,
        sec_strength: core::ffi::c_int,
        dir: core::ffi::c_int,
        pri_damping: core::ffi::c_int,
        sec_damping: core::ffi::c_int,
        coeff_shift: core::ffi::c_int,
        block_width: core::ffi::c_int,
        block_height: core::ffi::c_int,
    );
    #[cfg(target_arch = "x86_64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_cdef_filter_8_3_avx2")]
    fn cdef_filter_8_3_avx2(
        dst8: *mut core::ffi::c_void,
        dstride: core::ffi::c_int,
        in_0: *const uint16_t,
        pri_strength: core::ffi::c_int,
        sec_strength: core::ffi::c_int,
        dir: core::ffi::c_int,
        pri_damping: core::ffi::c_int,
        sec_damping: core::ffi::c_int,
        coeff_shift: core::ffi::c_int,
        block_width: core::ffi::c_int,
        block_height: core::ffi::c_int,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_cdef_find_dir_c")]
    fn cdef_find_dir_c(
        img: *const uint16_t,
        stride: core::ffi::c_int,
        var: *mut int32_t,
        coeff_shift: core::ffi::c_int,
    ) -> core::ffi::c_int;
    #[cfg(target_arch = "aarch64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_cdef_find_dir_neon")]
    fn cdef_find_dir_neon(
        img: *const uint16_t,
        stride: core::ffi::c_int,
        var: *mut int32_t,
        coeff_shift: core::ffi::c_int,
    ) -> core::ffi::c_int;
    #[cfg(target_arch = "x86_64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_cdef_find_dir_sse4_1")]
    fn cdef_find_dir_sse4_1(
        img: *const uint16_t,
        stride: core::ffi::c_int,
        var: *mut int32_t,
        coeff_shift: core::ffi::c_int,
    ) -> core::ffi::c_int;
    #[cfg(target_arch = "x86_64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_cdef_find_dir_avx2")]
    fn cdef_find_dir_avx2(
        img: *const uint16_t,
        stride: core::ffi::c_int,
        var: *mut int32_t,
        coeff_shift: core::ffi::c_int,
    ) -> core::ffi::c_int;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_cdef_find_dir_dual_c")]
    fn cdef_find_dir_dual_c(
        img1: *const uint16_t,
        img2: *const uint16_t,
        stride: core::ffi::c_int,
        var1: *mut int32_t,
        var2: *mut int32_t,
        coeff_shift: core::ffi::c_int,
        out1: *mut core::ffi::c_int,
        out2: *mut core::ffi::c_int,
    );
    #[cfg(target_arch = "aarch64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_cdef_find_dir_dual_neon")]
    fn cdef_find_dir_dual_neon(
        img1: *const uint16_t,
        img2: *const uint16_t,
        stride: core::ffi::c_int,
        var1: *mut int32_t,
        var2: *mut int32_t,
        coeff_shift: core::ffi::c_int,
        out1: *mut core::ffi::c_int,
        out2: *mut core::ffi::c_int,
    );
    #[cfg(target_arch = "x86_64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_cdef_find_dir_dual_sse4_1")]
    fn cdef_find_dir_dual_sse4_1(
        img1: *const uint16_t,
        img2: *const uint16_t,
        stride: core::ffi::c_int,
        var1: *mut int32_t,
        var2: *mut int32_t,
        coeff_shift: core::ffi::c_int,
        out1: *mut core::ffi::c_int,
        out2: *mut core::ffi::c_int,
    );
    #[cfg(target_arch = "x86_64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_cdef_find_dir_dual_avx2")]
    fn cdef_find_dir_dual_avx2(
        img1: *const uint16_t,
        img2: *const uint16_t,
        stride: core::ffi::c_int,
        var1: *mut int32_t,
        var2: *mut int32_t,
        coeff_shift: core::ffi::c_int,
        out1: *mut core::ffi::c_int,
        out2: *mut core::ffi::c_int,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_cfl_get_luma_subsampling_420_hbd_c")]
    fn cfl_get_luma_subsampling_420_hbd_c(tx_size: TX_SIZE) -> cfl_subsample_hbd_fn;
    #[cfg(target_arch = "aarch64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_cfl_get_luma_subsampling_420_hbd_neon")]
    fn cfl_get_luma_subsampling_420_hbd_neon(tx_size: TX_SIZE) -> cfl_subsample_hbd_fn;
    #[cfg(target_arch = "x86_64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_cfl_get_luma_subsampling_420_hbd_ssse3")]
    fn cfl_get_luma_subsampling_420_hbd_ssse3(tx_size: TX_SIZE) -> cfl_subsample_hbd_fn;
    #[cfg(target_arch = "x86_64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_cfl_get_luma_subsampling_420_hbd_avx2")]
    fn cfl_get_luma_subsampling_420_hbd_avx2(tx_size: TX_SIZE) -> cfl_subsample_hbd_fn;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_cfl_get_luma_subsampling_420_lbd_c")]
    fn cfl_get_luma_subsampling_420_lbd_c(tx_size: TX_SIZE) -> cfl_subsample_lbd_fn;
    #[cfg(target_arch = "aarch64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_cfl_get_luma_subsampling_420_lbd_neon")]
    fn cfl_get_luma_subsampling_420_lbd_neon(tx_size: TX_SIZE) -> cfl_subsample_lbd_fn;
    #[cfg(target_arch = "x86_64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_cfl_get_luma_subsampling_420_lbd_ssse3")]
    fn cfl_get_luma_subsampling_420_lbd_ssse3(tx_size: TX_SIZE) -> cfl_subsample_lbd_fn;
    #[cfg(target_arch = "x86_64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_cfl_get_luma_subsampling_420_lbd_avx2")]
    fn cfl_get_luma_subsampling_420_lbd_avx2(tx_size: TX_SIZE) -> cfl_subsample_lbd_fn;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_cfl_get_luma_subsampling_422_hbd_c")]
    fn cfl_get_luma_subsampling_422_hbd_c(tx_size: TX_SIZE) -> cfl_subsample_hbd_fn;
    #[cfg(target_arch = "aarch64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_cfl_get_luma_subsampling_422_hbd_neon")]
    fn cfl_get_luma_subsampling_422_hbd_neon(tx_size: TX_SIZE) -> cfl_subsample_hbd_fn;
    #[cfg(target_arch = "x86_64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_cfl_get_luma_subsampling_422_hbd_ssse3")]
    fn cfl_get_luma_subsampling_422_hbd_ssse3(tx_size: TX_SIZE) -> cfl_subsample_hbd_fn;
    #[cfg(target_arch = "x86_64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_cfl_get_luma_subsampling_422_hbd_avx2")]
    fn cfl_get_luma_subsampling_422_hbd_avx2(tx_size: TX_SIZE) -> cfl_subsample_hbd_fn;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_cfl_get_luma_subsampling_422_lbd_c")]
    fn cfl_get_luma_subsampling_422_lbd_c(tx_size: TX_SIZE) -> cfl_subsample_lbd_fn;
    #[cfg(target_arch = "aarch64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_cfl_get_luma_subsampling_422_lbd_neon")]
    fn cfl_get_luma_subsampling_422_lbd_neon(tx_size: TX_SIZE) -> cfl_subsample_lbd_fn;
    #[cfg(target_arch = "x86_64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_cfl_get_luma_subsampling_422_lbd_ssse3")]
    fn cfl_get_luma_subsampling_422_lbd_ssse3(tx_size: TX_SIZE) -> cfl_subsample_lbd_fn;
    #[cfg(target_arch = "x86_64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_cfl_get_luma_subsampling_422_lbd_avx2")]
    fn cfl_get_luma_subsampling_422_lbd_avx2(tx_size: TX_SIZE) -> cfl_subsample_lbd_fn;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_cfl_get_luma_subsampling_444_hbd_c")]
    fn cfl_get_luma_subsampling_444_hbd_c(tx_size: TX_SIZE) -> cfl_subsample_hbd_fn;
    #[cfg(target_arch = "aarch64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_cfl_get_luma_subsampling_444_hbd_neon")]
    fn cfl_get_luma_subsampling_444_hbd_neon(tx_size: TX_SIZE) -> cfl_subsample_hbd_fn;
    #[cfg(target_arch = "x86_64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_cfl_get_luma_subsampling_444_hbd_ssse3")]
    fn cfl_get_luma_subsampling_444_hbd_ssse3(tx_size: TX_SIZE) -> cfl_subsample_hbd_fn;
    #[cfg(target_arch = "x86_64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_cfl_get_luma_subsampling_444_hbd_avx2")]
    fn cfl_get_luma_subsampling_444_hbd_avx2(tx_size: TX_SIZE) -> cfl_subsample_hbd_fn;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_cfl_get_luma_subsampling_444_lbd_c")]
    fn cfl_get_luma_subsampling_444_lbd_c(tx_size: TX_SIZE) -> cfl_subsample_lbd_fn;
    #[cfg(target_arch = "aarch64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_cfl_get_luma_subsampling_444_lbd_neon")]
    fn cfl_get_luma_subsampling_444_lbd_neon(tx_size: TX_SIZE) -> cfl_subsample_lbd_fn;
    #[cfg(target_arch = "x86_64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_cfl_get_luma_subsampling_444_lbd_ssse3")]
    fn cfl_get_luma_subsampling_444_lbd_ssse3(tx_size: TX_SIZE) -> cfl_subsample_lbd_fn;
    #[cfg(target_arch = "x86_64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_cfl_get_luma_subsampling_444_lbd_avx2")]
    fn cfl_get_luma_subsampling_444_lbd_avx2(tx_size: TX_SIZE) -> cfl_subsample_lbd_fn;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_cfl_get_predict_hbd_fn_c")]
    fn cfl_get_predict_hbd_fn_c(tx_size: TX_SIZE) -> cfl_predict_hbd_fn;
    #[cfg(target_arch = "aarch64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_cfl_get_predict_hbd_fn_neon")]
    fn cfl_get_predict_hbd_fn_neon(tx_size: TX_SIZE) -> cfl_predict_hbd_fn;
    #[cfg(target_arch = "x86_64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_cfl_get_predict_hbd_fn_ssse3")]
    fn cfl_get_predict_hbd_fn_ssse3(tx_size: TX_SIZE) -> cfl_predict_hbd_fn;
    #[cfg(target_arch = "x86_64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_cfl_get_predict_hbd_fn_avx2")]
    fn cfl_get_predict_hbd_fn_avx2(tx_size: TX_SIZE) -> cfl_predict_hbd_fn;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_cfl_get_predict_lbd_fn_c")]
    fn cfl_get_predict_lbd_fn_c(tx_size: TX_SIZE) -> cfl_predict_lbd_fn;
    #[cfg(target_arch = "aarch64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_cfl_get_predict_lbd_fn_neon")]
    fn cfl_get_predict_lbd_fn_neon(tx_size: TX_SIZE) -> cfl_predict_lbd_fn;
    #[cfg(target_arch = "x86_64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_cfl_get_predict_lbd_fn_ssse3")]
    fn cfl_get_predict_lbd_fn_ssse3(tx_size: TX_SIZE) -> cfl_predict_lbd_fn;
    #[cfg(target_arch = "x86_64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_cfl_get_predict_lbd_fn_avx2")]
    fn cfl_get_predict_lbd_fn_avx2(tx_size: TX_SIZE) -> cfl_predict_lbd_fn;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_cfl_get_subtract_average_fn_c")]
    fn cfl_get_subtract_average_fn_c(tx_size: TX_SIZE) -> cfl_subtract_average_fn;
    #[cfg(target_arch = "aarch64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_cfl_get_subtract_average_fn_neon")]
    fn cfl_get_subtract_average_fn_neon(tx_size: TX_SIZE) -> cfl_subtract_average_fn;
    #[cfg(target_arch = "aarch64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_arm_cpu_caps")]
    fn aom_arm_cpu_caps() -> core::ffi::c_int;
    #[cfg(target_arch = "x86_64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_cfl_get_subtract_average_fn_sse2")]
    fn cfl_get_subtract_average_fn_sse2(tx_size: TX_SIZE) -> cfl_subtract_average_fn;
    #[cfg(target_arch = "x86_64")]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_cfl_get_subtract_average_fn_avx2")]
    fn cfl_get_subtract_average_fn_avx2(tx_size: TX_SIZE) -> cfl_subtract_average_fn;
}
#[repr(C)]
pub struct NN_CONFIG([u8; 0], core::marker::PhantomData<(*mut u8, core::marker::PhantomPinned)>);
#[repr(C)]
pub struct CNN_LAYER_CONFIG([u8; 0], core::marker::PhantomData<(*mut u8, core::marker::PhantomPinned)>);
pub type ptrdiff_t = isize;
pub type int8_t = i8;
pub type int16_t = i16;
pub type int32_t = i32;
pub type int64_t = i64;
pub type uint8_t = u8;
pub type uint16_t = u16;
#[cfg(target_arch = "x86_64")]
pub type uint32_t = u32;
#[cfg(target_arch = "x86_64")]
pub type uint64_t = u64;
pub type intptr_t = isize;
pub type tran_low_t = int32_t;
pub type TX_SIZE = uint8_t;
pub type TX_TYPE = uint8_t;
pub type TxSetType = uint8_t;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct txfm_param {
    pub tx_type: TX_TYPE,
    pub tx_size: TX_SIZE,
    pub lossless: core::ffi::c_int,
    pub bd: core::ffi::c_int,
    pub is_hbd: core::ffi::c_int,
    pub tx_set_type: TxSetType,
    pub eob: core::ffi::c_int,
}
pub type TxfmParam = txfm_param;
pub type TX_CLASS = uint8_t;
pub type pthread_once_t = libc::pthread_once_t;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct WienerConvolveParams {
    pub round_0: core::ffi::c_int,
    pub round_1: core::ffi::c_int,
}
pub type cfl_subsample_lbd_fn = Option<
    unsafe extern "C-unwind" fn(*const uint8_t, core::ffi::c_int, *mut uint16_t) -> (),
>;
pub type cfl_subsample_hbd_fn = Option<
    unsafe extern "C-unwind" fn(*const uint16_t, core::ffi::c_int, *mut uint16_t) -> (),
>;
pub type cfl_predict_hbd_fn = Option<
    unsafe extern "C-unwind" fn(
        *const int16_t,
        *mut uint16_t,
        core::ffi::c_int,
        core::ffi::c_int,
        core::ffi::c_int,
    ) -> (),
>;
pub type cfl_subtract_average_fn = Option<
    unsafe extern "C-unwind" fn(*const uint16_t, *mut int16_t) -> (),
>;
pub type cfl_predict_lbd_fn = Option<
    unsafe extern "C-unwind" fn(
        *const int16_t,
        *mut uint8_t,
        core::ffi::c_int,
        core::ffi::c_int,
    ) -> (),
>;
#[cfg(target_arch = "x86_64")]
pub const NULL: *mut core::ffi::c_void = 0 as *mut core::ffi::c_void;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_apply_selfguided_restoration")]
pub static mut av1_apply_selfguided_restoration: Option<
    unsafe extern "C-unwind" fn(
        *const uint8_t,
        core::ffi::c_int,
        core::ffi::c_int,
        core::ffi::c_int,
        core::ffi::c_int,
        *const core::ffi::c_int,
        *mut uint8_t,
        core::ffi::c_int,
        *mut int32_t,
        core::ffi::c_int,
        core::ffi::c_int,
    ) -> core::ffi::c_int,
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_block_error")]
pub static mut av1_block_error: Option<
    unsafe extern "C-unwind" fn(
        *const tran_low_t,
        *const tran_low_t,
        intptr_t,
        *mut int64_t,
    ) -> int64_t,
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_block_error_lp")]
pub static mut av1_block_error_lp: Option<
    unsafe extern "C-unwind" fn(*const int16_t, *const int16_t, intptr_t) -> int64_t,
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_cnn_convolve_no_maxpool_padding_valid")]
pub static mut av1_cnn_convolve_no_maxpool_padding_valid: Option<
    unsafe extern "C-unwind" fn(
        *mut *const core::ffi::c_float,
        core::ffi::c_int,
        core::ffi::c_int,
        core::ffi::c_int,
        *const CNN_LAYER_CONFIG,
        *mut *mut core::ffi::c_float,
        core::ffi::c_int,
        core::ffi::c_int,
        core::ffi::c_int,
        core::ffi::c_int,
    ) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_dr_prediction_z1")]
pub static mut av1_dr_prediction_z1: Option<
    unsafe extern "C-unwind" fn(
        *mut uint8_t,
        ptrdiff_t,
        core::ffi::c_int,
        core::ffi::c_int,
        *const uint8_t,
        *const uint8_t,
        core::ffi::c_int,
        core::ffi::c_int,
        core::ffi::c_int,
    ) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_dr_prediction_z2")]
pub static mut av1_dr_prediction_z2: Option<
    unsafe extern "C-unwind" fn(
        *mut uint8_t,
        ptrdiff_t,
        core::ffi::c_int,
        core::ffi::c_int,
        *const uint8_t,
        *const uint8_t,
        core::ffi::c_int,
        core::ffi::c_int,
        core::ffi::c_int,
        core::ffi::c_int,
    ) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_dr_prediction_z3")]
pub static mut av1_dr_prediction_z3: Option<
    unsafe extern "C-unwind" fn(
        *mut uint8_t,
        ptrdiff_t,
        core::ffi::c_int,
        core::ffi::c_int,
        *const uint8_t,
        *const uint8_t,
        core::ffi::c_int,
        core::ffi::c_int,
        core::ffi::c_int,
    ) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_filter_intra_edge")]
pub static mut av1_filter_intra_edge: Option<
    unsafe extern "C-unwind" fn(*mut uint8_t, core::ffi::c_int, core::ffi::c_int) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_filter_intra_predictor")]
pub static mut av1_filter_intra_predictor: Option<
    unsafe extern "C-unwind" fn(
        *mut uint8_t,
        ptrdiff_t,
        TX_SIZE,
        *const uint8_t,
        *const uint8_t,
        core::ffi::c_int,
    ) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_fwd_txfm2d_16x16")]
pub static mut av1_fwd_txfm2d_16x16: Option<
    unsafe extern "C-unwind" fn(
        *const int16_t,
        *mut int32_t,
        core::ffi::c_int,
        TX_TYPE,
        core::ffi::c_int,
    ) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_fwd_txfm2d_16x32")]
pub static mut av1_fwd_txfm2d_16x32: Option<
    unsafe extern "C-unwind" fn(
        *const int16_t,
        *mut int32_t,
        core::ffi::c_int,
        TX_TYPE,
        core::ffi::c_int,
    ) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_fwd_txfm2d_16x4")]
pub static mut av1_fwd_txfm2d_16x4: Option<
    unsafe extern "C-unwind" fn(
        *const int16_t,
        *mut int32_t,
        core::ffi::c_int,
        TX_TYPE,
        core::ffi::c_int,
    ) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_fwd_txfm2d_16x64")]
pub static mut av1_fwd_txfm2d_16x64: Option<
    unsafe extern "C-unwind" fn(
        *const int16_t,
        *mut int32_t,
        core::ffi::c_int,
        TX_TYPE,
        core::ffi::c_int,
    ) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_fwd_txfm2d_16x8")]
pub static mut av1_fwd_txfm2d_16x8: Option<
    unsafe extern "C-unwind" fn(
        *const int16_t,
        *mut int32_t,
        core::ffi::c_int,
        TX_TYPE,
        core::ffi::c_int,
    ) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_fwd_txfm2d_32x16")]
pub static mut av1_fwd_txfm2d_32x16: Option<
    unsafe extern "C-unwind" fn(
        *const int16_t,
        *mut int32_t,
        core::ffi::c_int,
        TX_TYPE,
        core::ffi::c_int,
    ) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_fwd_txfm2d_32x32")]
pub static mut av1_fwd_txfm2d_32x32: Option<
    unsafe extern "C-unwind" fn(
        *const int16_t,
        *mut int32_t,
        core::ffi::c_int,
        TX_TYPE,
        core::ffi::c_int,
    ) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_fwd_txfm2d_32x64")]
pub static mut av1_fwd_txfm2d_32x64: Option<
    unsafe extern "C-unwind" fn(
        *const int16_t,
        *mut int32_t,
        core::ffi::c_int,
        TX_TYPE,
        core::ffi::c_int,
    ) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_fwd_txfm2d_32x8")]
pub static mut av1_fwd_txfm2d_32x8: Option<
    unsafe extern "C-unwind" fn(
        *const int16_t,
        *mut int32_t,
        core::ffi::c_int,
        TX_TYPE,
        core::ffi::c_int,
    ) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_fwd_txfm2d_4x16")]
pub static mut av1_fwd_txfm2d_4x16: Option<
    unsafe extern "C-unwind" fn(
        *const int16_t,
        *mut int32_t,
        core::ffi::c_int,
        TX_TYPE,
        core::ffi::c_int,
    ) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_fwd_txfm2d_4x4")]
pub static mut av1_fwd_txfm2d_4x4: Option<
    unsafe extern "C-unwind" fn(
        *const int16_t,
        *mut int32_t,
        core::ffi::c_int,
        TX_TYPE,
        core::ffi::c_int,
    ) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_fwd_txfm2d_4x8")]
pub static mut av1_fwd_txfm2d_4x8: Option<
    unsafe extern "C-unwind" fn(
        *const int16_t,
        *mut int32_t,
        core::ffi::c_int,
        TX_TYPE,
        core::ffi::c_int,
    ) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_fwd_txfm2d_64x16")]
pub static mut av1_fwd_txfm2d_64x16: Option<
    unsafe extern "C-unwind" fn(
        *const int16_t,
        *mut int32_t,
        core::ffi::c_int,
        TX_TYPE,
        core::ffi::c_int,
    ) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_fwd_txfm2d_64x32")]
pub static mut av1_fwd_txfm2d_64x32: Option<
    unsafe extern "C-unwind" fn(
        *const int16_t,
        *mut int32_t,
        core::ffi::c_int,
        TX_TYPE,
        core::ffi::c_int,
    ) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_fwd_txfm2d_64x64")]
pub static mut av1_fwd_txfm2d_64x64: Option<
    unsafe extern "C-unwind" fn(
        *const int16_t,
        *mut int32_t,
        core::ffi::c_int,
        TX_TYPE,
        core::ffi::c_int,
    ) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_fwd_txfm2d_8x16")]
pub static mut av1_fwd_txfm2d_8x16: Option<
    unsafe extern "C-unwind" fn(
        *const int16_t,
        *mut int32_t,
        core::ffi::c_int,
        TX_TYPE,
        core::ffi::c_int,
    ) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_fwd_txfm2d_8x32")]
pub static mut av1_fwd_txfm2d_8x32: Option<
    unsafe extern "C-unwind" fn(
        *const int16_t,
        *mut int32_t,
        core::ffi::c_int,
        TX_TYPE,
        core::ffi::c_int,
    ) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_fwd_txfm2d_8x4")]
pub static mut av1_fwd_txfm2d_8x4: Option<
    unsafe extern "C-unwind" fn(
        *const int16_t,
        *mut int32_t,
        core::ffi::c_int,
        TX_TYPE,
        core::ffi::c_int,
    ) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_fwd_txfm2d_8x8")]
pub static mut av1_fwd_txfm2d_8x8: Option<
    unsafe extern "C-unwind" fn(
        *const int16_t,
        *mut int32_t,
        core::ffi::c_int,
        TX_TYPE,
        core::ffi::c_int,
    ) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_fwht4x4")]
pub static mut av1_fwht4x4: Option<
    unsafe extern "C-unwind" fn(*const int16_t, *mut tran_low_t, core::ffi::c_int) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_get_horver_correlation_full")]
pub static mut av1_get_horver_correlation_full: Option<
    unsafe extern "C-unwind" fn(
        *const int16_t,
        core::ffi::c_int,
        core::ffi::c_int,
        core::ffi::c_int,
        *mut core::ffi::c_float,
        *mut core::ffi::c_float,
    ) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_get_nz_map_contexts")]
pub static mut av1_get_nz_map_contexts: Option<
    unsafe extern "C-unwind" fn(
        *const uint8_t,
        *const int16_t,
        core::ffi::c_int,
        TX_SIZE,
        TX_CLASS,
        *mut int8_t,
    ) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_highbd_block_error")]
pub static mut av1_highbd_block_error: Option<
    unsafe extern "C-unwind" fn(
        *const tran_low_t,
        *const tran_low_t,
        intptr_t,
        *mut int64_t,
        core::ffi::c_int,
    ) -> int64_t,
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_highbd_dr_prediction_z1")]
pub static mut av1_highbd_dr_prediction_z1: Option<
    unsafe extern "C-unwind" fn(
        *mut uint16_t,
        ptrdiff_t,
        core::ffi::c_int,
        core::ffi::c_int,
        *const uint16_t,
        *const uint16_t,
        core::ffi::c_int,
        core::ffi::c_int,
        core::ffi::c_int,
        core::ffi::c_int,
    ) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_highbd_dr_prediction_z2")]
pub static mut av1_highbd_dr_prediction_z2: Option<
    unsafe extern "C-unwind" fn(
        *mut uint16_t,
        ptrdiff_t,
        core::ffi::c_int,
        core::ffi::c_int,
        *const uint16_t,
        *const uint16_t,
        core::ffi::c_int,
        core::ffi::c_int,
        core::ffi::c_int,
        core::ffi::c_int,
        core::ffi::c_int,
    ) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_highbd_dr_prediction_z3")]
pub static mut av1_highbd_dr_prediction_z3: Option<
    unsafe extern "C-unwind" fn(
        *mut uint16_t,
        ptrdiff_t,
        core::ffi::c_int,
        core::ffi::c_int,
        *const uint16_t,
        *const uint16_t,
        core::ffi::c_int,
        core::ffi::c_int,
        core::ffi::c_int,
        core::ffi::c_int,
    ) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_highbd_filter_intra_edge")]
pub static mut av1_highbd_filter_intra_edge: Option<
    unsafe extern "C-unwind" fn(*mut uint16_t, core::ffi::c_int, core::ffi::c_int) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_highbd_inv_txfm_add")]
pub static mut av1_highbd_inv_txfm_add: Option<
    unsafe extern "C-unwind" fn(
        *const tran_low_t,
        *mut uint8_t,
        core::ffi::c_int,
        *const TxfmParam,
    ) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_highbd_quantize_fp")]
pub static mut av1_highbd_quantize_fp: Option<
    unsafe extern "C-unwind" fn(
        *const tran_low_t,
        intptr_t,
        *const int16_t,
        *const int16_t,
        *const int16_t,
        *const int16_t,
        *mut tran_low_t,
        *mut tran_low_t,
        *const int16_t,
        *mut uint16_t,
        *const int16_t,
        *const int16_t,
        core::ffi::c_int,
    ) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_highbd_upsample_intra_edge")]
pub static mut av1_highbd_upsample_intra_edge: Option<
    unsafe extern "C-unwind" fn(*mut uint16_t, core::ffi::c_int, core::ffi::c_int) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_highbd_wiener_convolve_add_src")]
pub static mut av1_highbd_wiener_convolve_add_src: Option<
    unsafe extern "C-unwind" fn(
        *const uint8_t,
        ptrdiff_t,
        *mut uint8_t,
        ptrdiff_t,
        *const int16_t,
        core::ffi::c_int,
        *const int16_t,
        core::ffi::c_int,
        core::ffi::c_int,
        core::ffi::c_int,
        *const WienerConvolveParams,
        core::ffi::c_int,
    ) -> (),
> = None;
#[cfg(target_arch = "x86_64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_interp_cubic_rate_dist")]
pub static mut av1_interp_cubic_rate_dist: Option<
    unsafe extern "C-unwind" fn(
        *const core::ffi::c_double,
        *const core::ffi::c_double,
        core::ffi::c_double,
        *mut core::ffi::c_double,
    ) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_inv_txfm_add")]
pub static mut av1_inv_txfm_add: Option<
    unsafe extern "C-unwind" fn(
        *const tran_low_t,
        *mut uint8_t,
        core::ffi::c_int,
        *const TxfmParam,
    ) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_lowbd_fwd_txfm")]
pub static mut av1_lowbd_fwd_txfm: Option<
    unsafe extern "C-unwind" fn(
        *const int16_t,
        *mut tran_low_t,
        core::ffi::c_int,
        *mut TxfmParam,
    ) -> (),
> = None;
#[cfg(target_arch = "x86_64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_nn_fast_softmax_16")]
pub static mut av1_nn_fast_softmax_16: Option<
    unsafe extern "C-unwind" fn(*const core::ffi::c_float, *mut core::ffi::c_float) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_nn_predict")]
pub static mut av1_nn_predict: Option<
    unsafe extern "C-unwind" fn(
        *const core::ffi::c_float,
        *const NN_CONFIG,
        core::ffi::c_int,
        *mut core::ffi::c_float,
    ) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_quantize_fp")]
pub static mut av1_quantize_fp: Option<
    unsafe extern "C-unwind" fn(
        *const tran_low_t,
        intptr_t,
        *const int16_t,
        *const int16_t,
        *const int16_t,
        *const int16_t,
        *mut tran_low_t,
        *mut tran_low_t,
        *const int16_t,
        *mut uint16_t,
        *const int16_t,
        *const int16_t,
    ) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_quantize_fp_32x32")]
pub static mut av1_quantize_fp_32x32: Option<
    unsafe extern "C-unwind" fn(
        *const tran_low_t,
        intptr_t,
        *const int16_t,
        *const int16_t,
        *const int16_t,
        *const int16_t,
        *mut tran_low_t,
        *mut tran_low_t,
        *const int16_t,
        *mut uint16_t,
        *const int16_t,
        *const int16_t,
    ) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_quantize_fp_64x64")]
pub static mut av1_quantize_fp_64x64: Option<
    unsafe extern "C-unwind" fn(
        *const tran_low_t,
        intptr_t,
        *const int16_t,
        *const int16_t,
        *const int16_t,
        *const int16_t,
        *mut tran_low_t,
        *mut tran_low_t,
        *const int16_t,
        *mut uint16_t,
        *const int16_t,
        *const int16_t,
    ) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_quantize_lp")]
pub static mut av1_quantize_lp: Option<
    unsafe extern "C-unwind" fn(
        *const int16_t,
        intptr_t,
        *const int16_t,
        *const int16_t,
        *mut int16_t,
        *mut int16_t,
        *const int16_t,
        *mut uint16_t,
        *const int16_t,
        *const int16_t,
    ) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_round_shift_array")]
pub static mut av1_round_shift_array: Option<
    unsafe extern "C-unwind" fn(*mut int32_t, core::ffi::c_int, core::ffi::c_int) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_selfguided_restoration")]
pub static mut av1_selfguided_restoration: Option<
    unsafe extern "C-unwind" fn(
        *const uint8_t,
        core::ffi::c_int,
        core::ffi::c_int,
        core::ffi::c_int,
        *mut int32_t,
        *mut int32_t,
        core::ffi::c_int,
        core::ffi::c_int,
        core::ffi::c_int,
        core::ffi::c_int,
    ) -> core::ffi::c_int,
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_txb_init_levels")]
pub static mut av1_txb_init_levels: Option<
    unsafe extern "C-unwind" fn(
        *const tran_low_t,
        core::ffi::c_int,
        core::ffi::c_int,
        *mut uint8_t,
    ) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_upsample_intra_edge")]
pub static mut av1_upsample_intra_edge: Option<
    unsafe extern "C-unwind" fn(*mut uint8_t, core::ffi::c_int) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_wiener_convolve_add_src")]
pub static mut av1_wiener_convolve_add_src: Option<
    unsafe extern "C-unwind" fn(
        *const uint8_t,
        ptrdiff_t,
        *mut uint8_t,
        ptrdiff_t,
        *const int16_t,
        core::ffi::c_int,
        *const int16_t,
        core::ffi::c_int,
        core::ffi::c_int,
        core::ffi::c_int,
        *const WienerConvolveParams,
    ) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_cdef_copy_rect8_16bit_to_16bit")]
pub static mut cdef_copy_rect8_16bit_to_16bit: Option<
    unsafe extern "C-unwind" fn(
        *mut uint16_t,
        core::ffi::c_int,
        *const uint16_t,
        core::ffi::c_int,
        core::ffi::c_int,
        core::ffi::c_int,
    ) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_cdef_copy_rect8_8bit_to_16bit")]
pub static mut cdef_copy_rect8_8bit_to_16bit: Option<
    unsafe extern "C-unwind" fn(
        *mut uint16_t,
        core::ffi::c_int,
        *const uint8_t,
        core::ffi::c_int,
        core::ffi::c_int,
        core::ffi::c_int,
    ) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_cdef_filter_16_0")]
pub static mut cdef_filter_16_0: Option<
    unsafe extern "C-unwind" fn(
        *mut core::ffi::c_void,
        core::ffi::c_int,
        *const uint16_t,
        core::ffi::c_int,
        core::ffi::c_int,
        core::ffi::c_int,
        core::ffi::c_int,
        core::ffi::c_int,
        core::ffi::c_int,
        core::ffi::c_int,
        core::ffi::c_int,
    ) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_cdef_filter_16_1")]
pub static mut cdef_filter_16_1: Option<
    unsafe extern "C-unwind" fn(
        *mut core::ffi::c_void,
        core::ffi::c_int,
        *const uint16_t,
        core::ffi::c_int,
        core::ffi::c_int,
        core::ffi::c_int,
        core::ffi::c_int,
        core::ffi::c_int,
        core::ffi::c_int,
        core::ffi::c_int,
        core::ffi::c_int,
    ) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_cdef_filter_16_2")]
pub static mut cdef_filter_16_2: Option<
    unsafe extern "C-unwind" fn(
        *mut core::ffi::c_void,
        core::ffi::c_int,
        *const uint16_t,
        core::ffi::c_int,
        core::ffi::c_int,
        core::ffi::c_int,
        core::ffi::c_int,
        core::ffi::c_int,
        core::ffi::c_int,
        core::ffi::c_int,
        core::ffi::c_int,
    ) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_cdef_filter_16_3")]
pub static mut cdef_filter_16_3: Option<
    unsafe extern "C-unwind" fn(
        *mut core::ffi::c_void,
        core::ffi::c_int,
        *const uint16_t,
        core::ffi::c_int,
        core::ffi::c_int,
        core::ffi::c_int,
        core::ffi::c_int,
        core::ffi::c_int,
        core::ffi::c_int,
        core::ffi::c_int,
        core::ffi::c_int,
    ) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_cdef_filter_8_0")]
pub static mut cdef_filter_8_0: Option<
    unsafe extern "C-unwind" fn(
        *mut core::ffi::c_void,
        core::ffi::c_int,
        *const uint16_t,
        core::ffi::c_int,
        core::ffi::c_int,
        core::ffi::c_int,
        core::ffi::c_int,
        core::ffi::c_int,
        core::ffi::c_int,
        core::ffi::c_int,
        core::ffi::c_int,
    ) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_cdef_filter_8_1")]
pub static mut cdef_filter_8_1: Option<
    unsafe extern "C-unwind" fn(
        *mut core::ffi::c_void,
        core::ffi::c_int,
        *const uint16_t,
        core::ffi::c_int,
        core::ffi::c_int,
        core::ffi::c_int,
        core::ffi::c_int,
        core::ffi::c_int,
        core::ffi::c_int,
        core::ffi::c_int,
        core::ffi::c_int,
    ) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_cdef_filter_8_2")]
pub static mut cdef_filter_8_2: Option<
    unsafe extern "C-unwind" fn(
        *mut core::ffi::c_void,
        core::ffi::c_int,
        *const uint16_t,
        core::ffi::c_int,
        core::ffi::c_int,
        core::ffi::c_int,
        core::ffi::c_int,
        core::ffi::c_int,
        core::ffi::c_int,
        core::ffi::c_int,
        core::ffi::c_int,
    ) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_cdef_filter_8_3")]
pub static mut cdef_filter_8_3: Option<
    unsafe extern "C-unwind" fn(
        *mut core::ffi::c_void,
        core::ffi::c_int,
        *const uint16_t,
        core::ffi::c_int,
        core::ffi::c_int,
        core::ffi::c_int,
        core::ffi::c_int,
        core::ffi::c_int,
        core::ffi::c_int,
        core::ffi::c_int,
        core::ffi::c_int,
    ) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_cdef_find_dir")]
pub static mut cdef_find_dir: Option<
    unsafe extern "C-unwind" fn(
        *const uint16_t,
        core::ffi::c_int,
        *mut int32_t,
        core::ffi::c_int,
    ) -> core::ffi::c_int,
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_cdef_find_dir_dual")]
pub static mut cdef_find_dir_dual: Option<
    unsafe extern "C-unwind" fn(
        *const uint16_t,
        *const uint16_t,
        core::ffi::c_int,
        *mut int32_t,
        *mut int32_t,
        core::ffi::c_int,
        *mut core::ffi::c_int,
        *mut core::ffi::c_int,
    ) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_cfl_get_luma_subsampling_420_hbd")]
pub static mut cfl_get_luma_subsampling_420_hbd: Option<
    unsafe extern "C-unwind" fn(TX_SIZE) -> cfl_subsample_hbd_fn,
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_cfl_get_luma_subsampling_420_lbd")]
pub static mut cfl_get_luma_subsampling_420_lbd: Option<
    unsafe extern "C-unwind" fn(TX_SIZE) -> cfl_subsample_lbd_fn,
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_cfl_get_luma_subsampling_422_hbd")]
pub static mut cfl_get_luma_subsampling_422_hbd: Option<
    unsafe extern "C-unwind" fn(TX_SIZE) -> cfl_subsample_hbd_fn,
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_cfl_get_luma_subsampling_422_lbd")]
pub static mut cfl_get_luma_subsampling_422_lbd: Option<
    unsafe extern "C-unwind" fn(TX_SIZE) -> cfl_subsample_lbd_fn,
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_cfl_get_luma_subsampling_444_hbd")]
pub static mut cfl_get_luma_subsampling_444_hbd: Option<
    unsafe extern "C-unwind" fn(TX_SIZE) -> cfl_subsample_hbd_fn,
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_cfl_get_luma_subsampling_444_lbd")]
pub static mut cfl_get_luma_subsampling_444_lbd: Option<
    unsafe extern "C-unwind" fn(TX_SIZE) -> cfl_subsample_lbd_fn,
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_cfl_get_predict_hbd_fn")]
pub static mut cfl_get_predict_hbd_fn: Option<
    unsafe extern "C-unwind" fn(TX_SIZE) -> cfl_predict_hbd_fn,
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_cfl_get_predict_lbd_fn")]
pub static mut cfl_get_predict_lbd_fn: Option<
    unsafe extern "C-unwind" fn(TX_SIZE) -> cfl_predict_lbd_fn,
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_cfl_get_subtract_average_fn")]
pub static mut cfl_get_subtract_average_fn: Option<
    unsafe extern "C-unwind" fn(TX_SIZE) -> cfl_subtract_average_fn,
> = None;
#[cfg(target_arch = "aarch64")]
pub const HAS_NEON: core::ffi::c_int = (1 as core::ffi::c_int) << 0 as core::ffi::c_int;
#[cfg(target_arch = "x86_64")]
#[inline]
unsafe extern "C-unwind" fn xgetbv() -> uint64_t {
    let ecx: uint32_t = 0 as uint32_t;
    // XGETBV (0F 01 D0) through its intrinsic instead of the original's raw
    // opcode bytes (engine ADR-0044): the same instruction with ECX = 0,
    // returning EDX:EAX as one value as the original does.
    #[target_feature(enable = "xsave")]
    unsafe fn read_xcr(xcr: uint32_t) -> uint64_t {
        core::arch::x86_64::_xgetbv(xcr)
    }
    // SAFETY: XGETBV needs CR4.OSXSAVE, which CPUID.1:ECX bit 27 (OSXSAVE)
    // reports and the OS can set only on a CPU with XSAVE, the feature
    // `read_xcr` enables. The original calls xgetbv() only inside its branch
    // that requires CPUID.1:ECX bits 27 and 28; the callers keep that branch.
    return read_xcr(ecx);
}
#[cfg(target_arch = "x86_64")]
pub const HAS_MMX: core::ffi::c_int = 0x1 as core::ffi::c_int;
#[cfg(target_arch = "x86_64")]
pub const HAS_SSE: core::ffi::c_int = 0x2 as core::ffi::c_int;
#[cfg(target_arch = "x86_64")]
pub const HAS_SSE2: core::ffi::c_int = 0x4 as core::ffi::c_int;
#[cfg(target_arch = "x86_64")]
pub const HAS_SSE3: core::ffi::c_int = 0x8 as core::ffi::c_int;
#[cfg(target_arch = "x86_64")]
pub const HAS_SSSE3: core::ffi::c_int = 0x10 as core::ffi::c_int;
#[cfg(target_arch = "x86_64")]
pub const HAS_SSE4_1: core::ffi::c_int = 0x20 as core::ffi::c_int;
#[cfg(target_arch = "x86_64")]
pub const HAS_AVX: core::ffi::c_int = 0x40 as core::ffi::c_int;
#[cfg(target_arch = "x86_64")]
pub const HAS_AVX2: core::ffi::c_int = 0x80 as core::ffi::c_int;
#[cfg(target_arch = "x86_64")]
pub const HAS_SSE4_2: core::ffi::c_int = 0x100 as core::ffi::c_int;
#[cfg(target_arch = "x86_64")]
pub const HAS_AVX512: core::ffi::c_int = 0x200 as core::ffi::c_int;
#[cfg(target_arch = "x86_64")]
pub const MMX_BITS: core::ffi::c_uint = (1 as core::ffi::c_uint)
    << 23 as core::ffi::c_int;
#[cfg(target_arch = "x86_64")]
pub const SSE_BITS: core::ffi::c_uint = (1 as core::ffi::c_uint)
    << 25 as core::ffi::c_int;
#[cfg(target_arch = "x86_64")]
pub const SSE2_BITS: core::ffi::c_uint = (1 as core::ffi::c_uint)
    << 26 as core::ffi::c_int;
#[cfg(target_arch = "x86_64")]
pub const SSE3_BITS: core::ffi::c_uint = (1 as core::ffi::c_uint)
    << 0 as core::ffi::c_int;
#[cfg(target_arch = "x86_64")]
pub const SSSE3_BITS: core::ffi::c_uint = (1 as core::ffi::c_uint)
    << 9 as core::ffi::c_int;
#[cfg(target_arch = "x86_64")]
pub const SSE4_1_BITS: core::ffi::c_uint = (1 as core::ffi::c_uint)
    << 19 as core::ffi::c_int;
#[cfg(target_arch = "x86_64")]
pub const SSE4_2_BITS: core::ffi::c_uint = (1 as core::ffi::c_uint)
    << 20 as core::ffi::c_int;
#[cfg(target_arch = "x86_64")]
pub const AVX_BITS: core::ffi::c_uint = (1 as core::ffi::c_uint)
    << 27 as core::ffi::c_int | (1 as core::ffi::c_uint) << 28 as core::ffi::c_int;
#[cfg(target_arch = "x86_64")]
pub const AVX2_BITS: core::ffi::c_uint = (1 as core::ffi::c_uint)
    << 5 as core::ffi::c_int;
#[cfg(target_arch = "x86_64")]
pub const AVX512_BITS: core::ffi::c_uint = (1 as core::ffi::c_uint)
    << 16 as core::ffi::c_int | (1 as core::ffi::c_uint) << 17 as core::ffi::c_int
    | (1 as core::ffi::c_uint) << 28 as core::ffi::c_int
    | (1 as core::ffi::c_uint) << 30 as core::ffi::c_int
    | (1 as core::ffi::c_uint) << 31 as core::ffi::c_int;
#[cfg(target_arch = "x86_64")]
pub const AVX512_DL_BITS: core::ffi::c_uint = (1 as core::ffi::c_uint)
    << 1 as core::ffi::c_int | (1 as core::ffi::c_uint) << 6 as core::ffi::c_int
    | (1 as core::ffi::c_uint) << 8 as core::ffi::c_int
    | (1 as core::ffi::c_uint) << 9 as core::ffi::c_int
    | (1 as core::ffi::c_uint) << 10 as core::ffi::c_int
    | (1 as core::ffi::c_uint) << 11 as core::ffi::c_int
    | (1 as core::ffi::c_uint) << 12 as core::ffi::c_int
    | (1 as core::ffi::c_uint) << 14 as core::ffi::c_int;
#[cfg(target_arch = "x86_64")]
#[inline]
unsafe extern "C-unwind" fn x86_simd_caps() -> core::ffi::c_int {
    let mut flags: core::ffi::c_uint = 0 as core::ffi::c_uint;
    let mut mask: core::ffi::c_uint = !(0 as core::ffi::c_uint);
    let mut max_cpuid_val: core::ffi::c_uint = 0;
    let mut reg_eax: core::ffi::c_uint = 0;
    let mut reg_ebx: core::ffi::c_uint = 0;
    let mut reg_ecx: core::ffi::c_uint = 0;
    let mut reg_edx: core::ffi::c_uint = 0;
    let mut env: *mut core::ffi::c_char = 0 as *mut core::ffi::c_char;
    env = getenv(b"AOM_SIMD_CAPS\0" as *const u8 as *const core::ffi::c_char);
    if !env.is_null() && *env as core::ffi::c_int != 0 {
        return strtol(env, 0 as *mut *mut core::ffi::c_char, 0 as core::ffi::c_int)
            as core::ffi::c_int;
    }
    env = getenv(b"AOM_SIMD_CAPS_MASK\0" as *const u8 as *const core::ffi::c_char);
    if !env.is_null() && *env as core::ffi::c_int != 0 {
        mask = strtoul(env, 0 as *mut *mut core::ffi::c_char, 0 as core::ffi::c_int)
            as core::ffi::c_uint;
    }
    let registers = core::arch::x86_64::__cpuid_count(0, 0); max_cpuid_val = registers.eax; reg_ebx = registers.ebx; reg_ecx = registers.ecx; reg_edx = registers.edx;
    if max_cpuid_val < 1 as core::ffi::c_uint {
        return 0 as core::ffi::c_int;
    }
    let registers = core::arch::x86_64::__cpuid_count(1, 0); reg_eax = registers.eax; reg_ebx = registers.ebx; reg_ecx = registers.ecx; reg_edx = registers.edx;
    flags
        |= (if reg_edx & (1 as core::ffi::c_uint) << 23 as core::ffi::c_int
            == (1 as core::ffi::c_uint) << 23 as core::ffi::c_int
        {
            HAS_MMX
        } else {
            0 as core::ffi::c_int
        }) as core::ffi::c_uint;
    flags
        |= (if reg_edx & (1 as core::ffi::c_uint) << 25 as core::ffi::c_int
            == (1 as core::ffi::c_uint) << 25 as core::ffi::c_int
        {
            HAS_SSE
        } else {
            0 as core::ffi::c_int
        }) as core::ffi::c_uint;
    flags
        |= (if reg_edx & (1 as core::ffi::c_uint) << 26 as core::ffi::c_int
            == (1 as core::ffi::c_uint) << 26 as core::ffi::c_int
        {
            HAS_SSE2
        } else {
            0 as core::ffi::c_int
        }) as core::ffi::c_uint;
    flags
        |= (if reg_ecx & (1 as core::ffi::c_uint) << 0 as core::ffi::c_int
            == (1 as core::ffi::c_uint) << 0 as core::ffi::c_int
        {
            HAS_SSE3
        } else {
            0 as core::ffi::c_int
        }) as core::ffi::c_uint;
    flags
        |= (if reg_ecx & (1 as core::ffi::c_uint) << 9 as core::ffi::c_int
            == (1 as core::ffi::c_uint) << 9 as core::ffi::c_int
        {
            HAS_SSSE3
        } else {
            0 as core::ffi::c_int
        }) as core::ffi::c_uint;
    flags
        |= (if reg_ecx & (1 as core::ffi::c_uint) << 19 as core::ffi::c_int
            == (1 as core::ffi::c_uint) << 19 as core::ffi::c_int
        {
            HAS_SSE4_1
        } else {
            0 as core::ffi::c_int
        }) as core::ffi::c_uint;
    flags
        |= (if reg_ecx & (1 as core::ffi::c_uint) << 20 as core::ffi::c_int
            == (1 as core::ffi::c_uint) << 20 as core::ffi::c_int
        {
            HAS_SSE4_2
        } else {
            0 as core::ffi::c_int
        }) as core::ffi::c_uint;
    if reg_ecx
        & ((1 as core::ffi::c_uint) << 27 as core::ffi::c_int
            | (1 as core::ffi::c_uint) << 28 as core::ffi::c_int)
        == (1 as core::ffi::c_uint) << 27 as core::ffi::c_int
            | (1 as core::ffi::c_uint) << 28 as core::ffi::c_int
    {
        if xgetbv() & 0x6 as uint64_t == 0x6 as uint64_t {
            flags |= HAS_AVX as core::ffi::c_uint;
            if max_cpuid_val >= 7 as core::ffi::c_uint {
                let registers = core::arch::x86_64::__cpuid_count(7, 0); reg_eax = registers.eax; reg_ebx = registers.ebx; reg_ecx = registers.ecx; reg_edx = registers.edx;
                flags
                    |= (if reg_ebx & (1 as core::ffi::c_uint) << 5 as core::ffi::c_int
                        == (1 as core::ffi::c_uint) << 5 as core::ffi::c_int
                    {
                        HAS_AVX2
                    } else {
                        0 as core::ffi::c_int
                    }) as core::ffi::c_uint;
                if xgetbv() & 0xe6 as uint64_t == 0xe6 as uint64_t {
                    flags
                        |= (if reg_ebx
                            & ((1 as core::ffi::c_uint) << 16 as core::ffi::c_int
                                | (1 as core::ffi::c_uint) << 17 as core::ffi::c_int
                                | (1 as core::ffi::c_uint) << 28 as core::ffi::c_int
                                | (1 as core::ffi::c_uint) << 30 as core::ffi::c_int
                                | (1 as core::ffi::c_uint) << 31 as core::ffi::c_int)
                            == (1 as core::ffi::c_uint) << 16 as core::ffi::c_int
                                | (1 as core::ffi::c_uint) << 17 as core::ffi::c_int
                                | (1 as core::ffi::c_uint) << 28 as core::ffi::c_int
                                | (1 as core::ffi::c_uint) << 30 as core::ffi::c_int
                                | (1 as core::ffi::c_uint) << 31 as core::ffi::c_int
                            && reg_ecx
                                & ((1 as core::ffi::c_uint) << 1 as core::ffi::c_int
                                    | (1 as core::ffi::c_uint) << 6 as core::ffi::c_int
                                    | (1 as core::ffi::c_uint) << 8 as core::ffi::c_int
                                    | (1 as core::ffi::c_uint) << 9 as core::ffi::c_int
                                    | (1 as core::ffi::c_uint) << 10 as core::ffi::c_int
                                    | (1 as core::ffi::c_uint) << 11 as core::ffi::c_int
                                    | (1 as core::ffi::c_uint) << 12 as core::ffi::c_int
                                    | (1 as core::ffi::c_uint) << 14 as core::ffi::c_int)
                                == (1 as core::ffi::c_uint) << 1 as core::ffi::c_int
                                    | (1 as core::ffi::c_uint) << 6 as core::ffi::c_int
                                    | (1 as core::ffi::c_uint) << 8 as core::ffi::c_int
                                    | (1 as core::ffi::c_uint) << 9 as core::ffi::c_int
                                    | (1 as core::ffi::c_uint) << 10 as core::ffi::c_int
                                    | (1 as core::ffi::c_uint) << 11 as core::ffi::c_int
                                    | (1 as core::ffi::c_uint) << 12 as core::ffi::c_int
                                    | (1 as core::ffi::c_uint) << 14 as core::ffi::c_int
                        {
                            HAS_AVX512
                        } else {
                            0 as core::ffi::c_int
                        }) as core::ffi::c_uint;
                }
            }
        }
    }
    return (flags & mask) as core::ffi::c_int;
}
#[cfg(target_arch = "aarch64")]
unsafe extern "C-unwind" fn setup_rtcd_internal() {
    let mut flags: core::ffi::c_int = aom_arm_cpu_caps();
    av1_apply_selfguided_restoration = Some(
        av1_apply_selfguided_restoration_c
            as unsafe extern "C-unwind" fn(
                *const uint8_t,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                *const core::ffi::c_int,
                *mut uint8_t,
                core::ffi::c_int,
                *mut int32_t,
                core::ffi::c_int,
                core::ffi::c_int,
            ) -> core::ffi::c_int,
    )
        as Option<
            unsafe extern "C-unwind" fn(
                *const uint8_t,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                *const core::ffi::c_int,
                *mut uint8_t,
                core::ffi::c_int,
                *mut int32_t,
                core::ffi::c_int,
                core::ffi::c_int,
            ) -> core::ffi::c_int,
        >;
    if flags & HAS_NEON != 0 {
        av1_apply_selfguided_restoration = Some(
            av1_apply_selfguided_restoration_neon
                as unsafe extern "C-unwind" fn(
                    *const uint8_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    *const core::ffi::c_int,
                    *mut uint8_t,
                    core::ffi::c_int,
                    *mut int32_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                ) -> core::ffi::c_int,
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *const uint8_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    *const core::ffi::c_int,
                    *mut uint8_t,
                    core::ffi::c_int,
                    *mut int32_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                ) -> core::ffi::c_int,
            >;
    }
    av1_block_error = Some(
        av1_block_error_c
            as unsafe extern "C-unwind" fn(
                *const tran_low_t,
                *const tran_low_t,
                intptr_t,
                *mut int64_t,
            ) -> int64_t,
    )
        as Option<
            unsafe extern "C-unwind" fn(
                *const tran_low_t,
                *const tran_low_t,
                intptr_t,
                *mut int64_t,
            ) -> int64_t,
        >;
    if flags & HAS_NEON != 0 {
        av1_block_error = Some(
            av1_block_error_neon
                as unsafe extern "C-unwind" fn(
                    *const tran_low_t,
                    *const tran_low_t,
                    intptr_t,
                    *mut int64_t,
                ) -> int64_t,
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *const tran_low_t,
                    *const tran_low_t,
                    intptr_t,
                    *mut int64_t,
                ) -> int64_t,
            >;
    }
    av1_block_error_lp = Some(
        av1_block_error_lp_c
            as unsafe extern "C-unwind" fn(*const int16_t, *const int16_t, intptr_t) -> int64_t,
    )
        as Option<
            unsafe extern "C-unwind" fn(*const int16_t, *const int16_t, intptr_t) -> int64_t,
        >;
    if flags & HAS_NEON != 0 {
        av1_block_error_lp = Some(
            av1_block_error_lp_neon
                as unsafe extern "C-unwind" fn(
                    *const int16_t,
                    *const int16_t,
                    intptr_t,
                ) -> int64_t,
        )
            as Option<
                unsafe extern "C-unwind" fn(*const int16_t, *const int16_t, intptr_t) -> int64_t,
            >;
    }
    av1_cnn_convolve_no_maxpool_padding_valid = Some(
        av1_cnn_convolve_no_maxpool_padding_valid_c
            as unsafe extern "C-unwind" fn(
                *mut *const core::ffi::c_float,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                *const CNN_LAYER_CONFIG,
                *mut *mut core::ffi::c_float,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
            ) -> (),
    )
        as Option<
            unsafe extern "C-unwind" fn(
                *mut *const core::ffi::c_float,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                *const CNN_LAYER_CONFIG,
                *mut *mut core::ffi::c_float,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
            ) -> (),
        >;
    if flags & HAS_NEON != 0 {
        av1_cnn_convolve_no_maxpool_padding_valid = Some(
            av1_cnn_convolve_no_maxpool_padding_valid_neon
                as unsafe extern "C-unwind" fn(
                    *mut *const core::ffi::c_float,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    *const CNN_LAYER_CONFIG,
                    *mut *mut core::ffi::c_float,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *mut *const core::ffi::c_float,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    *const CNN_LAYER_CONFIG,
                    *mut *mut core::ffi::c_float,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                ) -> (),
            >;
    }
    av1_dr_prediction_z1 = Some(
        av1_dr_prediction_z1_c
            as unsafe extern "C-unwind" fn(
                *mut uint8_t,
                ptrdiff_t,
                core::ffi::c_int,
                core::ffi::c_int,
                *const uint8_t,
                *const uint8_t,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
            ) -> (),
    )
        as Option<
            unsafe extern "C-unwind" fn(
                *mut uint8_t,
                ptrdiff_t,
                core::ffi::c_int,
                core::ffi::c_int,
                *const uint8_t,
                *const uint8_t,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
            ) -> (),
        >;
    if flags & HAS_NEON != 0 {
        av1_dr_prediction_z1 = Some(
            av1_dr_prediction_z1_neon
                as unsafe extern "C-unwind" fn(
                    *mut uint8_t,
                    ptrdiff_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    *const uint8_t,
                    *const uint8_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *mut uint8_t,
                    ptrdiff_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    *const uint8_t,
                    *const uint8_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                ) -> (),
            >;
    }
    av1_dr_prediction_z2 = Some(
        av1_dr_prediction_z2_c
            as unsafe extern "C-unwind" fn(
                *mut uint8_t,
                ptrdiff_t,
                core::ffi::c_int,
                core::ffi::c_int,
                *const uint8_t,
                *const uint8_t,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
            ) -> (),
    )
        as Option<
            unsafe extern "C-unwind" fn(
                *mut uint8_t,
                ptrdiff_t,
                core::ffi::c_int,
                core::ffi::c_int,
                *const uint8_t,
                *const uint8_t,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
            ) -> (),
        >;
    if flags & HAS_NEON != 0 {
        av1_dr_prediction_z2 = Some(
            av1_dr_prediction_z2_neon
                as unsafe extern "C-unwind" fn(
                    *mut uint8_t,
                    ptrdiff_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    *const uint8_t,
                    *const uint8_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *mut uint8_t,
                    ptrdiff_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    *const uint8_t,
                    *const uint8_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                ) -> (),
            >;
    }
    av1_dr_prediction_z3 = Some(
        av1_dr_prediction_z3_c
            as unsafe extern "C-unwind" fn(
                *mut uint8_t,
                ptrdiff_t,
                core::ffi::c_int,
                core::ffi::c_int,
                *const uint8_t,
                *const uint8_t,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
            ) -> (),
    )
        as Option<
            unsafe extern "C-unwind" fn(
                *mut uint8_t,
                ptrdiff_t,
                core::ffi::c_int,
                core::ffi::c_int,
                *const uint8_t,
                *const uint8_t,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
            ) -> (),
        >;
    if flags & HAS_NEON != 0 {
        av1_dr_prediction_z3 = Some(
            av1_dr_prediction_z3_neon
                as unsafe extern "C-unwind" fn(
                    *mut uint8_t,
                    ptrdiff_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    *const uint8_t,
                    *const uint8_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *mut uint8_t,
                    ptrdiff_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    *const uint8_t,
                    *const uint8_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                ) -> (),
            >;
    }
    av1_filter_intra_edge = Some(
        av1_filter_intra_edge_c
            as unsafe extern "C-unwind" fn(
                *mut uint8_t,
                core::ffi::c_int,
                core::ffi::c_int,
            ) -> (),
    )
        as Option<
            unsafe extern "C-unwind" fn(*mut uint8_t, core::ffi::c_int, core::ffi::c_int) -> (),
        >;
    if flags & HAS_NEON != 0 {
        av1_filter_intra_edge = Some(
            av1_filter_intra_edge_neon
                as unsafe extern "C-unwind" fn(
                    *mut uint8_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *mut uint8_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                ) -> (),
            >;
    }
    av1_filter_intra_predictor = Some(
        av1_filter_intra_predictor_c
            as unsafe extern "C-unwind" fn(
                *mut uint8_t,
                ptrdiff_t,
                TX_SIZE,
                *const uint8_t,
                *const uint8_t,
                core::ffi::c_int,
            ) -> (),
    )
        as Option<
            unsafe extern "C-unwind" fn(
                *mut uint8_t,
                ptrdiff_t,
                TX_SIZE,
                *const uint8_t,
                *const uint8_t,
                core::ffi::c_int,
            ) -> (),
        >;
    if flags & HAS_NEON != 0 {
        av1_filter_intra_predictor = Some(
            av1_filter_intra_predictor_neon
                as unsafe extern "C-unwind" fn(
                    *mut uint8_t,
                    ptrdiff_t,
                    TX_SIZE,
                    *const uint8_t,
                    *const uint8_t,
                    core::ffi::c_int,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *mut uint8_t,
                    ptrdiff_t,
                    TX_SIZE,
                    *const uint8_t,
                    *const uint8_t,
                    core::ffi::c_int,
                ) -> (),
            >;
    }
    av1_fwd_txfm2d_16x16 = Some(
        av1_fwd_txfm2d_16x16_c
            as unsafe extern "C-unwind" fn(
                *const int16_t,
                *mut int32_t,
                core::ffi::c_int,
                TX_TYPE,
                core::ffi::c_int,
            ) -> (),
    )
        as Option<
            unsafe extern "C-unwind" fn(
                *const int16_t,
                *mut int32_t,
                core::ffi::c_int,
                TX_TYPE,
                core::ffi::c_int,
            ) -> (),
        >;
    if flags & HAS_NEON != 0 {
        av1_fwd_txfm2d_16x16 = Some(
            av1_fwd_txfm2d_16x16_neon
                as unsafe extern "C-unwind" fn(
                    *const int16_t,
                    *mut int32_t,
                    core::ffi::c_int,
                    TX_TYPE,
                    core::ffi::c_int,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *const int16_t,
                    *mut int32_t,
                    core::ffi::c_int,
                    TX_TYPE,
                    core::ffi::c_int,
                ) -> (),
            >;
    }
    av1_fwd_txfm2d_16x32 = Some(
        av1_fwd_txfm2d_16x32_c
            as unsafe extern "C-unwind" fn(
                *const int16_t,
                *mut int32_t,
                core::ffi::c_int,
                TX_TYPE,
                core::ffi::c_int,
            ) -> (),
    )
        as Option<
            unsafe extern "C-unwind" fn(
                *const int16_t,
                *mut int32_t,
                core::ffi::c_int,
                TX_TYPE,
                core::ffi::c_int,
            ) -> (),
        >;
    if flags & HAS_NEON != 0 {
        av1_fwd_txfm2d_16x32 = Some(
            av1_fwd_txfm2d_16x32_neon
                as unsafe extern "C-unwind" fn(
                    *const int16_t,
                    *mut int32_t,
                    core::ffi::c_int,
                    TX_TYPE,
                    core::ffi::c_int,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *const int16_t,
                    *mut int32_t,
                    core::ffi::c_int,
                    TX_TYPE,
                    core::ffi::c_int,
                ) -> (),
            >;
    }
    av1_fwd_txfm2d_16x4 = Some(
        av1_fwd_txfm2d_16x4_c
            as unsafe extern "C-unwind" fn(
                *const int16_t,
                *mut int32_t,
                core::ffi::c_int,
                TX_TYPE,
                core::ffi::c_int,
            ) -> (),
    )
        as Option<
            unsafe extern "C-unwind" fn(
                *const int16_t,
                *mut int32_t,
                core::ffi::c_int,
                TX_TYPE,
                core::ffi::c_int,
            ) -> (),
        >;
    if flags & HAS_NEON != 0 {
        av1_fwd_txfm2d_16x4 = Some(
            av1_fwd_txfm2d_16x4_neon
                as unsafe extern "C-unwind" fn(
                    *const int16_t,
                    *mut int32_t,
                    core::ffi::c_int,
                    TX_TYPE,
                    core::ffi::c_int,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *const int16_t,
                    *mut int32_t,
                    core::ffi::c_int,
                    TX_TYPE,
                    core::ffi::c_int,
                ) -> (),
            >;
    }
    av1_fwd_txfm2d_16x64 = Some(
        av1_fwd_txfm2d_16x64_c
            as unsafe extern "C-unwind" fn(
                *const int16_t,
                *mut int32_t,
                core::ffi::c_int,
                TX_TYPE,
                core::ffi::c_int,
            ) -> (),
    )
        as Option<
            unsafe extern "C-unwind" fn(
                *const int16_t,
                *mut int32_t,
                core::ffi::c_int,
                TX_TYPE,
                core::ffi::c_int,
            ) -> (),
        >;
    if flags & HAS_NEON != 0 {
        av1_fwd_txfm2d_16x64 = Some(
            av1_fwd_txfm2d_16x64_neon
                as unsafe extern "C-unwind" fn(
                    *const int16_t,
                    *mut int32_t,
                    core::ffi::c_int,
                    TX_TYPE,
                    core::ffi::c_int,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *const int16_t,
                    *mut int32_t,
                    core::ffi::c_int,
                    TX_TYPE,
                    core::ffi::c_int,
                ) -> (),
            >;
    }
    av1_fwd_txfm2d_16x8 = Some(
        av1_fwd_txfm2d_16x8_c
            as unsafe extern "C-unwind" fn(
                *const int16_t,
                *mut int32_t,
                core::ffi::c_int,
                TX_TYPE,
                core::ffi::c_int,
            ) -> (),
    )
        as Option<
            unsafe extern "C-unwind" fn(
                *const int16_t,
                *mut int32_t,
                core::ffi::c_int,
                TX_TYPE,
                core::ffi::c_int,
            ) -> (),
        >;
    if flags & HAS_NEON != 0 {
        av1_fwd_txfm2d_16x8 = Some(
            av1_fwd_txfm2d_16x8_neon
                as unsafe extern "C-unwind" fn(
                    *const int16_t,
                    *mut int32_t,
                    core::ffi::c_int,
                    TX_TYPE,
                    core::ffi::c_int,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *const int16_t,
                    *mut int32_t,
                    core::ffi::c_int,
                    TX_TYPE,
                    core::ffi::c_int,
                ) -> (),
            >;
    }
    av1_fwd_txfm2d_32x16 = Some(
        av1_fwd_txfm2d_32x16_c
            as unsafe extern "C-unwind" fn(
                *const int16_t,
                *mut int32_t,
                core::ffi::c_int,
                TX_TYPE,
                core::ffi::c_int,
            ) -> (),
    )
        as Option<
            unsafe extern "C-unwind" fn(
                *const int16_t,
                *mut int32_t,
                core::ffi::c_int,
                TX_TYPE,
                core::ffi::c_int,
            ) -> (),
        >;
    if flags & HAS_NEON != 0 {
        av1_fwd_txfm2d_32x16 = Some(
            av1_fwd_txfm2d_32x16_neon
                as unsafe extern "C-unwind" fn(
                    *const int16_t,
                    *mut int32_t,
                    core::ffi::c_int,
                    TX_TYPE,
                    core::ffi::c_int,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *const int16_t,
                    *mut int32_t,
                    core::ffi::c_int,
                    TX_TYPE,
                    core::ffi::c_int,
                ) -> (),
            >;
    }
    av1_fwd_txfm2d_32x32 = Some(
        av1_fwd_txfm2d_32x32_c
            as unsafe extern "C-unwind" fn(
                *const int16_t,
                *mut int32_t,
                core::ffi::c_int,
                TX_TYPE,
                core::ffi::c_int,
            ) -> (),
    )
        as Option<
            unsafe extern "C-unwind" fn(
                *const int16_t,
                *mut int32_t,
                core::ffi::c_int,
                TX_TYPE,
                core::ffi::c_int,
            ) -> (),
        >;
    if flags & HAS_NEON != 0 {
        av1_fwd_txfm2d_32x32 = Some(
            av1_fwd_txfm2d_32x32_neon
                as unsafe extern "C-unwind" fn(
                    *const int16_t,
                    *mut int32_t,
                    core::ffi::c_int,
                    TX_TYPE,
                    core::ffi::c_int,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *const int16_t,
                    *mut int32_t,
                    core::ffi::c_int,
                    TX_TYPE,
                    core::ffi::c_int,
                ) -> (),
            >;
    }
    av1_fwd_txfm2d_32x64 = Some(
        av1_fwd_txfm2d_32x64_c
            as unsafe extern "C-unwind" fn(
                *const int16_t,
                *mut int32_t,
                core::ffi::c_int,
                TX_TYPE,
                core::ffi::c_int,
            ) -> (),
    )
        as Option<
            unsafe extern "C-unwind" fn(
                *const int16_t,
                *mut int32_t,
                core::ffi::c_int,
                TX_TYPE,
                core::ffi::c_int,
            ) -> (),
        >;
    if flags & HAS_NEON != 0 {
        av1_fwd_txfm2d_32x64 = Some(
            av1_fwd_txfm2d_32x64_neon
                as unsafe extern "C-unwind" fn(
                    *const int16_t,
                    *mut int32_t,
                    core::ffi::c_int,
                    TX_TYPE,
                    core::ffi::c_int,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *const int16_t,
                    *mut int32_t,
                    core::ffi::c_int,
                    TX_TYPE,
                    core::ffi::c_int,
                ) -> (),
            >;
    }
    av1_fwd_txfm2d_32x8 = Some(
        av1_fwd_txfm2d_32x8_c
            as unsafe extern "C-unwind" fn(
                *const int16_t,
                *mut int32_t,
                core::ffi::c_int,
                TX_TYPE,
                core::ffi::c_int,
            ) -> (),
    )
        as Option<
            unsafe extern "C-unwind" fn(
                *const int16_t,
                *mut int32_t,
                core::ffi::c_int,
                TX_TYPE,
                core::ffi::c_int,
            ) -> (),
        >;
    if flags & HAS_NEON != 0 {
        av1_fwd_txfm2d_32x8 = Some(
            av1_fwd_txfm2d_32x8_neon
                as unsafe extern "C-unwind" fn(
                    *const int16_t,
                    *mut int32_t,
                    core::ffi::c_int,
                    TX_TYPE,
                    core::ffi::c_int,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *const int16_t,
                    *mut int32_t,
                    core::ffi::c_int,
                    TX_TYPE,
                    core::ffi::c_int,
                ) -> (),
            >;
    }
    av1_fwd_txfm2d_4x16 = Some(
        av1_fwd_txfm2d_4x16_c
            as unsafe extern "C-unwind" fn(
                *const int16_t,
                *mut int32_t,
                core::ffi::c_int,
                TX_TYPE,
                core::ffi::c_int,
            ) -> (),
    )
        as Option<
            unsafe extern "C-unwind" fn(
                *const int16_t,
                *mut int32_t,
                core::ffi::c_int,
                TX_TYPE,
                core::ffi::c_int,
            ) -> (),
        >;
    if flags & HAS_NEON != 0 {
        av1_fwd_txfm2d_4x16 = Some(
            av1_fwd_txfm2d_4x16_neon
                as unsafe extern "C-unwind" fn(
                    *const int16_t,
                    *mut int32_t,
                    core::ffi::c_int,
                    TX_TYPE,
                    core::ffi::c_int,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *const int16_t,
                    *mut int32_t,
                    core::ffi::c_int,
                    TX_TYPE,
                    core::ffi::c_int,
                ) -> (),
            >;
    }
    av1_fwd_txfm2d_4x4 = Some(
        av1_fwd_txfm2d_4x4_c
            as unsafe extern "C-unwind" fn(
                *const int16_t,
                *mut int32_t,
                core::ffi::c_int,
                TX_TYPE,
                core::ffi::c_int,
            ) -> (),
    )
        as Option<
            unsafe extern "C-unwind" fn(
                *const int16_t,
                *mut int32_t,
                core::ffi::c_int,
                TX_TYPE,
                core::ffi::c_int,
            ) -> (),
        >;
    if flags & HAS_NEON != 0 {
        av1_fwd_txfm2d_4x4 = Some(
            av1_fwd_txfm2d_4x4_neon
                as unsafe extern "C-unwind" fn(
                    *const int16_t,
                    *mut int32_t,
                    core::ffi::c_int,
                    TX_TYPE,
                    core::ffi::c_int,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *const int16_t,
                    *mut int32_t,
                    core::ffi::c_int,
                    TX_TYPE,
                    core::ffi::c_int,
                ) -> (),
            >;
    }
    av1_fwd_txfm2d_4x8 = Some(
        av1_fwd_txfm2d_4x8_c
            as unsafe extern "C-unwind" fn(
                *const int16_t,
                *mut int32_t,
                core::ffi::c_int,
                TX_TYPE,
                core::ffi::c_int,
            ) -> (),
    )
        as Option<
            unsafe extern "C-unwind" fn(
                *const int16_t,
                *mut int32_t,
                core::ffi::c_int,
                TX_TYPE,
                core::ffi::c_int,
            ) -> (),
        >;
    if flags & HAS_NEON != 0 {
        av1_fwd_txfm2d_4x8 = Some(
            av1_fwd_txfm2d_4x8_neon
                as unsafe extern "C-unwind" fn(
                    *const int16_t,
                    *mut int32_t,
                    core::ffi::c_int,
                    TX_TYPE,
                    core::ffi::c_int,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *const int16_t,
                    *mut int32_t,
                    core::ffi::c_int,
                    TX_TYPE,
                    core::ffi::c_int,
                ) -> (),
            >;
    }
    av1_fwd_txfm2d_64x16 = Some(
        av1_fwd_txfm2d_64x16_c
            as unsafe extern "C-unwind" fn(
                *const int16_t,
                *mut int32_t,
                core::ffi::c_int,
                TX_TYPE,
                core::ffi::c_int,
            ) -> (),
    )
        as Option<
            unsafe extern "C-unwind" fn(
                *const int16_t,
                *mut int32_t,
                core::ffi::c_int,
                TX_TYPE,
                core::ffi::c_int,
            ) -> (),
        >;
    if flags & HAS_NEON != 0 {
        av1_fwd_txfm2d_64x16 = Some(
            av1_fwd_txfm2d_64x16_neon
                as unsafe extern "C-unwind" fn(
                    *const int16_t,
                    *mut int32_t,
                    core::ffi::c_int,
                    TX_TYPE,
                    core::ffi::c_int,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *const int16_t,
                    *mut int32_t,
                    core::ffi::c_int,
                    TX_TYPE,
                    core::ffi::c_int,
                ) -> (),
            >;
    }
    av1_fwd_txfm2d_64x32 = Some(
        av1_fwd_txfm2d_64x32_c
            as unsafe extern "C-unwind" fn(
                *const int16_t,
                *mut int32_t,
                core::ffi::c_int,
                TX_TYPE,
                core::ffi::c_int,
            ) -> (),
    )
        as Option<
            unsafe extern "C-unwind" fn(
                *const int16_t,
                *mut int32_t,
                core::ffi::c_int,
                TX_TYPE,
                core::ffi::c_int,
            ) -> (),
        >;
    if flags & HAS_NEON != 0 {
        av1_fwd_txfm2d_64x32 = Some(
            av1_fwd_txfm2d_64x32_neon
                as unsafe extern "C-unwind" fn(
                    *const int16_t,
                    *mut int32_t,
                    core::ffi::c_int,
                    TX_TYPE,
                    core::ffi::c_int,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *const int16_t,
                    *mut int32_t,
                    core::ffi::c_int,
                    TX_TYPE,
                    core::ffi::c_int,
                ) -> (),
            >;
    }
    av1_fwd_txfm2d_64x64 = Some(
        av1_fwd_txfm2d_64x64_c
            as unsafe extern "C-unwind" fn(
                *const int16_t,
                *mut int32_t,
                core::ffi::c_int,
                TX_TYPE,
                core::ffi::c_int,
            ) -> (),
    )
        as Option<
            unsafe extern "C-unwind" fn(
                *const int16_t,
                *mut int32_t,
                core::ffi::c_int,
                TX_TYPE,
                core::ffi::c_int,
            ) -> (),
        >;
    if flags & HAS_NEON != 0 {
        av1_fwd_txfm2d_64x64 = Some(
            av1_fwd_txfm2d_64x64_neon
                as unsafe extern "C-unwind" fn(
                    *const int16_t,
                    *mut int32_t,
                    core::ffi::c_int,
                    TX_TYPE,
                    core::ffi::c_int,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *const int16_t,
                    *mut int32_t,
                    core::ffi::c_int,
                    TX_TYPE,
                    core::ffi::c_int,
                ) -> (),
            >;
    }
    av1_fwd_txfm2d_8x16 = Some(
        av1_fwd_txfm2d_8x16_c
            as unsafe extern "C-unwind" fn(
                *const int16_t,
                *mut int32_t,
                core::ffi::c_int,
                TX_TYPE,
                core::ffi::c_int,
            ) -> (),
    )
        as Option<
            unsafe extern "C-unwind" fn(
                *const int16_t,
                *mut int32_t,
                core::ffi::c_int,
                TX_TYPE,
                core::ffi::c_int,
            ) -> (),
        >;
    if flags & HAS_NEON != 0 {
        av1_fwd_txfm2d_8x16 = Some(
            av1_fwd_txfm2d_8x16_neon
                as unsafe extern "C-unwind" fn(
                    *const int16_t,
                    *mut int32_t,
                    core::ffi::c_int,
                    TX_TYPE,
                    core::ffi::c_int,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *const int16_t,
                    *mut int32_t,
                    core::ffi::c_int,
                    TX_TYPE,
                    core::ffi::c_int,
                ) -> (),
            >;
    }
    av1_fwd_txfm2d_8x32 = Some(
        av1_fwd_txfm2d_8x32_c
            as unsafe extern "C-unwind" fn(
                *const int16_t,
                *mut int32_t,
                core::ffi::c_int,
                TX_TYPE,
                core::ffi::c_int,
            ) -> (),
    )
        as Option<
            unsafe extern "C-unwind" fn(
                *const int16_t,
                *mut int32_t,
                core::ffi::c_int,
                TX_TYPE,
                core::ffi::c_int,
            ) -> (),
        >;
    if flags & HAS_NEON != 0 {
        av1_fwd_txfm2d_8x32 = Some(
            av1_fwd_txfm2d_8x32_neon
                as unsafe extern "C-unwind" fn(
                    *const int16_t,
                    *mut int32_t,
                    core::ffi::c_int,
                    TX_TYPE,
                    core::ffi::c_int,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *const int16_t,
                    *mut int32_t,
                    core::ffi::c_int,
                    TX_TYPE,
                    core::ffi::c_int,
                ) -> (),
            >;
    }
    av1_fwd_txfm2d_8x4 = Some(
        av1_fwd_txfm2d_8x4_c
            as unsafe extern "C-unwind" fn(
                *const int16_t,
                *mut int32_t,
                core::ffi::c_int,
                TX_TYPE,
                core::ffi::c_int,
            ) -> (),
    )
        as Option<
            unsafe extern "C-unwind" fn(
                *const int16_t,
                *mut int32_t,
                core::ffi::c_int,
                TX_TYPE,
                core::ffi::c_int,
            ) -> (),
        >;
    if flags & HAS_NEON != 0 {
        av1_fwd_txfm2d_8x4 = Some(
            av1_fwd_txfm2d_8x4_neon
                as unsafe extern "C-unwind" fn(
                    *const int16_t,
                    *mut int32_t,
                    core::ffi::c_int,
                    TX_TYPE,
                    core::ffi::c_int,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *const int16_t,
                    *mut int32_t,
                    core::ffi::c_int,
                    TX_TYPE,
                    core::ffi::c_int,
                ) -> (),
            >;
    }
    av1_fwd_txfm2d_8x8 = Some(
        av1_fwd_txfm2d_8x8_c
            as unsafe extern "C-unwind" fn(
                *const int16_t,
                *mut int32_t,
                core::ffi::c_int,
                TX_TYPE,
                core::ffi::c_int,
            ) -> (),
    )
        as Option<
            unsafe extern "C-unwind" fn(
                *const int16_t,
                *mut int32_t,
                core::ffi::c_int,
                TX_TYPE,
                core::ffi::c_int,
            ) -> (),
        >;
    if flags & HAS_NEON != 0 {
        av1_fwd_txfm2d_8x8 = Some(
            av1_fwd_txfm2d_8x8_neon
                as unsafe extern "C-unwind" fn(
                    *const int16_t,
                    *mut int32_t,
                    core::ffi::c_int,
                    TX_TYPE,
                    core::ffi::c_int,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *const int16_t,
                    *mut int32_t,
                    core::ffi::c_int,
                    TX_TYPE,
                    core::ffi::c_int,
                ) -> (),
            >;
    }
    av1_fwht4x4 = Some(
        av1_fwht4x4_c
            as unsafe extern "C-unwind" fn(
                *const int16_t,
                *mut tran_low_t,
                core::ffi::c_int,
            ) -> (),
    )
        as Option<
            unsafe extern "C-unwind" fn(*const int16_t, *mut tran_low_t, core::ffi::c_int) -> (),
        >;
    if flags & HAS_NEON != 0 {
        av1_fwht4x4 = Some(
            av1_fwht4x4_neon
                as unsafe extern "C-unwind" fn(
                    *const int16_t,
                    *mut tran_low_t,
                    core::ffi::c_int,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *const int16_t,
                    *mut tran_low_t,
                    core::ffi::c_int,
                ) -> (),
            >;
    }
    av1_get_horver_correlation_full = Some(
        av1_get_horver_correlation_full_c
            as unsafe extern "C-unwind" fn(
                *const int16_t,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                *mut core::ffi::c_float,
                *mut core::ffi::c_float,
            ) -> (),
    )
        as Option<
            unsafe extern "C-unwind" fn(
                *const int16_t,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                *mut core::ffi::c_float,
                *mut core::ffi::c_float,
            ) -> (),
        >;
    if flags & HAS_NEON != 0 {
        av1_get_horver_correlation_full = Some(
            av1_get_horver_correlation_full_neon
                as unsafe extern "C-unwind" fn(
                    *const int16_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    *mut core::ffi::c_float,
                    *mut core::ffi::c_float,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *const int16_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    *mut core::ffi::c_float,
                    *mut core::ffi::c_float,
                ) -> (),
            >;
    }
    av1_get_nz_map_contexts = Some(
        av1_get_nz_map_contexts_c
            as unsafe extern "C-unwind" fn(
                *const uint8_t,
                *const int16_t,
                core::ffi::c_int,
                TX_SIZE,
                TX_CLASS,
                *mut int8_t,
            ) -> (),
    )
        as Option<
            unsafe extern "C-unwind" fn(
                *const uint8_t,
                *const int16_t,
                core::ffi::c_int,
                TX_SIZE,
                TX_CLASS,
                *mut int8_t,
            ) -> (),
        >;
    if flags & HAS_NEON != 0 {
        av1_get_nz_map_contexts = Some(
            av1_get_nz_map_contexts_neon
                as unsafe extern "C-unwind" fn(
                    *const uint8_t,
                    *const int16_t,
                    core::ffi::c_int,
                    TX_SIZE,
                    TX_CLASS,
                    *mut int8_t,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *const uint8_t,
                    *const int16_t,
                    core::ffi::c_int,
                    TX_SIZE,
                    TX_CLASS,
                    *mut int8_t,
                ) -> (),
            >;
    }
    av1_highbd_block_error = Some(
        av1_highbd_block_error_c
            as unsafe extern "C-unwind" fn(
                *const tran_low_t,
                *const tran_low_t,
                intptr_t,
                *mut int64_t,
                core::ffi::c_int,
            ) -> int64_t,
    )
        as Option<
            unsafe extern "C-unwind" fn(
                *const tran_low_t,
                *const tran_low_t,
                intptr_t,
                *mut int64_t,
                core::ffi::c_int,
            ) -> int64_t,
        >;
    if flags & HAS_NEON != 0 {
        av1_highbd_block_error = Some(
            av1_highbd_block_error_neon
                as unsafe extern "C-unwind" fn(
                    *const tran_low_t,
                    *const tran_low_t,
                    intptr_t,
                    *mut int64_t,
                    core::ffi::c_int,
                ) -> int64_t,
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *const tran_low_t,
                    *const tran_low_t,
                    intptr_t,
                    *mut int64_t,
                    core::ffi::c_int,
                ) -> int64_t,
            >;
    }
    av1_highbd_dr_prediction_z1 = Some(
        av1_highbd_dr_prediction_z1_c
            as unsafe extern "C-unwind" fn(
                *mut uint16_t,
                ptrdiff_t,
                core::ffi::c_int,
                core::ffi::c_int,
                *const uint16_t,
                *const uint16_t,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
            ) -> (),
    )
        as Option<
            unsafe extern "C-unwind" fn(
                *mut uint16_t,
                ptrdiff_t,
                core::ffi::c_int,
                core::ffi::c_int,
                *const uint16_t,
                *const uint16_t,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
            ) -> (),
        >;
    if flags & HAS_NEON != 0 {
        av1_highbd_dr_prediction_z1 = Some(
            av1_highbd_dr_prediction_z1_neon
                as unsafe extern "C-unwind" fn(
                    *mut uint16_t,
                    ptrdiff_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    *const uint16_t,
                    *const uint16_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *mut uint16_t,
                    ptrdiff_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    *const uint16_t,
                    *const uint16_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                ) -> (),
            >;
    }
    av1_highbd_dr_prediction_z2 = Some(
        av1_highbd_dr_prediction_z2_c
            as unsafe extern "C-unwind" fn(
                *mut uint16_t,
                ptrdiff_t,
                core::ffi::c_int,
                core::ffi::c_int,
                *const uint16_t,
                *const uint16_t,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
            ) -> (),
    )
        as Option<
            unsafe extern "C-unwind" fn(
                *mut uint16_t,
                ptrdiff_t,
                core::ffi::c_int,
                core::ffi::c_int,
                *const uint16_t,
                *const uint16_t,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
            ) -> (),
        >;
    if flags & HAS_NEON != 0 {
        av1_highbd_dr_prediction_z2 = Some(
            av1_highbd_dr_prediction_z2_neon
                as unsafe extern "C-unwind" fn(
                    *mut uint16_t,
                    ptrdiff_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    *const uint16_t,
                    *const uint16_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *mut uint16_t,
                    ptrdiff_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    *const uint16_t,
                    *const uint16_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                ) -> (),
            >;
    }
    av1_highbd_dr_prediction_z3 = Some(
        av1_highbd_dr_prediction_z3_c
            as unsafe extern "C-unwind" fn(
                *mut uint16_t,
                ptrdiff_t,
                core::ffi::c_int,
                core::ffi::c_int,
                *const uint16_t,
                *const uint16_t,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
            ) -> (),
    )
        as Option<
            unsafe extern "C-unwind" fn(
                *mut uint16_t,
                ptrdiff_t,
                core::ffi::c_int,
                core::ffi::c_int,
                *const uint16_t,
                *const uint16_t,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
            ) -> (),
        >;
    if flags & HAS_NEON != 0 {
        av1_highbd_dr_prediction_z3 = Some(
            av1_highbd_dr_prediction_z3_neon
                as unsafe extern "C-unwind" fn(
                    *mut uint16_t,
                    ptrdiff_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    *const uint16_t,
                    *const uint16_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *mut uint16_t,
                    ptrdiff_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    *const uint16_t,
                    *const uint16_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                ) -> (),
            >;
    }
    av1_highbd_filter_intra_edge = Some(
        av1_highbd_filter_intra_edge_c
            as unsafe extern "C-unwind" fn(
                *mut uint16_t,
                core::ffi::c_int,
                core::ffi::c_int,
            ) -> (),
    )
        as Option<
            unsafe extern "C-unwind" fn(*mut uint16_t, core::ffi::c_int, core::ffi::c_int) -> (),
        >;
    if flags & HAS_NEON != 0 {
        av1_highbd_filter_intra_edge = Some(
            av1_highbd_filter_intra_edge_neon
                as unsafe extern "C-unwind" fn(
                    *mut uint16_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *mut uint16_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                ) -> (),
            >;
    }
    av1_highbd_inv_txfm_add = Some(
        av1_highbd_inv_txfm_add_c
            as unsafe extern "C-unwind" fn(
                *const tran_low_t,
                *mut uint8_t,
                core::ffi::c_int,
                *const TxfmParam,
            ) -> (),
    )
        as Option<
            unsafe extern "C-unwind" fn(
                *const tran_low_t,
                *mut uint8_t,
                core::ffi::c_int,
                *const TxfmParam,
            ) -> (),
        >;
    if flags & HAS_NEON != 0 {
        av1_highbd_inv_txfm_add = Some(
            av1_highbd_inv_txfm_add_neon
                as unsafe extern "C-unwind" fn(
                    *const tran_low_t,
                    *mut uint8_t,
                    core::ffi::c_int,
                    *const TxfmParam,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *const tran_low_t,
                    *mut uint8_t,
                    core::ffi::c_int,
                    *const TxfmParam,
                ) -> (),
            >;
    }
    av1_highbd_quantize_fp = Some(
        av1_highbd_quantize_fp_c
            as unsafe extern "C-unwind" fn(
                *const tran_low_t,
                intptr_t,
                *const int16_t,
                *const int16_t,
                *const int16_t,
                *const int16_t,
                *mut tran_low_t,
                *mut tran_low_t,
                *const int16_t,
                *mut uint16_t,
                *const int16_t,
                *const int16_t,
                core::ffi::c_int,
            ) -> (),
    )
        as Option<
            unsafe extern "C-unwind" fn(
                *const tran_low_t,
                intptr_t,
                *const int16_t,
                *const int16_t,
                *const int16_t,
                *const int16_t,
                *mut tran_low_t,
                *mut tran_low_t,
                *const int16_t,
                *mut uint16_t,
                *const int16_t,
                *const int16_t,
                core::ffi::c_int,
            ) -> (),
        >;
    if flags & HAS_NEON != 0 {
        av1_highbd_quantize_fp = Some(
            av1_highbd_quantize_fp_neon
                as unsafe extern "C-unwind" fn(
                    *const tran_low_t,
                    intptr_t,
                    *const int16_t,
                    *const int16_t,
                    *const int16_t,
                    *const int16_t,
                    *mut tran_low_t,
                    *mut tran_low_t,
                    *const int16_t,
                    *mut uint16_t,
                    *const int16_t,
                    *const int16_t,
                    core::ffi::c_int,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *const tran_low_t,
                    intptr_t,
                    *const int16_t,
                    *const int16_t,
                    *const int16_t,
                    *const int16_t,
                    *mut tran_low_t,
                    *mut tran_low_t,
                    *const int16_t,
                    *mut uint16_t,
                    *const int16_t,
                    *const int16_t,
                    core::ffi::c_int,
                ) -> (),
            >;
    }
    av1_highbd_upsample_intra_edge = Some(
        av1_highbd_upsample_intra_edge_c
            as unsafe extern "C-unwind" fn(
                *mut uint16_t,
                core::ffi::c_int,
                core::ffi::c_int,
            ) -> (),
    )
        as Option<
            unsafe extern "C-unwind" fn(*mut uint16_t, core::ffi::c_int, core::ffi::c_int) -> (),
        >;
    if flags & HAS_NEON != 0 {
        av1_highbd_upsample_intra_edge = Some(
            av1_highbd_upsample_intra_edge_neon
                as unsafe extern "C-unwind" fn(
                    *mut uint16_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *mut uint16_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                ) -> (),
            >;
    }
    av1_highbd_wiener_convolve_add_src = Some(
        av1_highbd_wiener_convolve_add_src_c
            as unsafe extern "C-unwind" fn(
                *const uint8_t,
                ptrdiff_t,
                *mut uint8_t,
                ptrdiff_t,
                *const int16_t,
                core::ffi::c_int,
                *const int16_t,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                *const WienerConvolveParams,
                core::ffi::c_int,
            ) -> (),
    )
        as Option<
            unsafe extern "C-unwind" fn(
                *const uint8_t,
                ptrdiff_t,
                *mut uint8_t,
                ptrdiff_t,
                *const int16_t,
                core::ffi::c_int,
                *const int16_t,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                *const WienerConvolveParams,
                core::ffi::c_int,
            ) -> (),
        >;
    if flags & HAS_NEON != 0 {
        av1_highbd_wiener_convolve_add_src = Some(
            av1_highbd_wiener_convolve_add_src_neon
                as unsafe extern "C-unwind" fn(
                    *const uint8_t,
                    ptrdiff_t,
                    *mut uint8_t,
                    ptrdiff_t,
                    *const int16_t,
                    core::ffi::c_int,
                    *const int16_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    *const WienerConvolveParams,
                    core::ffi::c_int,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *const uint8_t,
                    ptrdiff_t,
                    *mut uint8_t,
                    ptrdiff_t,
                    *const int16_t,
                    core::ffi::c_int,
                    *const int16_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    *const WienerConvolveParams,
                    core::ffi::c_int,
                ) -> (),
            >;
    }
    av1_inv_txfm_add = Some(
        av1_inv_txfm_add_c
            as unsafe extern "C-unwind" fn(
                *const tran_low_t,
                *mut uint8_t,
                core::ffi::c_int,
                *const TxfmParam,
            ) -> (),
    )
        as Option<
            unsafe extern "C-unwind" fn(
                *const tran_low_t,
                *mut uint8_t,
                core::ffi::c_int,
                *const TxfmParam,
            ) -> (),
        >;
    if flags & HAS_NEON != 0 {
        av1_inv_txfm_add = Some(
            av1_inv_txfm_add_neon
                as unsafe extern "C-unwind" fn(
                    *const tran_low_t,
                    *mut uint8_t,
                    core::ffi::c_int,
                    *const TxfmParam,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *const tran_low_t,
                    *mut uint8_t,
                    core::ffi::c_int,
                    *const TxfmParam,
                ) -> (),
            >;
    }
    av1_lowbd_fwd_txfm = Some(
        av1_lowbd_fwd_txfm_c
            as unsafe extern "C-unwind" fn(
                *const int16_t,
                *mut tran_low_t,
                core::ffi::c_int,
                *mut TxfmParam,
            ) -> (),
    )
        as Option<
            unsafe extern "C-unwind" fn(
                *const int16_t,
                *mut tran_low_t,
                core::ffi::c_int,
                *mut TxfmParam,
            ) -> (),
        >;
    if flags & HAS_NEON != 0 {
        av1_lowbd_fwd_txfm = Some(
            av1_lowbd_fwd_txfm_neon
                as unsafe extern "C-unwind" fn(
                    *const int16_t,
                    *mut tran_low_t,
                    core::ffi::c_int,
                    *mut TxfmParam,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *const int16_t,
                    *mut tran_low_t,
                    core::ffi::c_int,
                    *mut TxfmParam,
                ) -> (),
            >;
    }
    av1_nn_predict = Some(
        av1_nn_predict_c
            as unsafe extern "C-unwind" fn(
                *const core::ffi::c_float,
                *const NN_CONFIG,
                core::ffi::c_int,
                *mut core::ffi::c_float,
            ) -> (),
    )
        as Option<
            unsafe extern "C-unwind" fn(
                *const core::ffi::c_float,
                *const NN_CONFIG,
                core::ffi::c_int,
                *mut core::ffi::c_float,
            ) -> (),
        >;
    if flags & HAS_NEON != 0 {
        av1_nn_predict = Some(
            av1_nn_predict_neon
                as unsafe extern "C-unwind" fn(
                    *const core::ffi::c_float,
                    *const NN_CONFIG,
                    core::ffi::c_int,
                    *mut core::ffi::c_float,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *const core::ffi::c_float,
                    *const NN_CONFIG,
                    core::ffi::c_int,
                    *mut core::ffi::c_float,
                ) -> (),
            >;
    }
    av1_quantize_fp = Some(
        av1_quantize_fp_c
            as unsafe extern "C-unwind" fn(
                *const tran_low_t,
                intptr_t,
                *const int16_t,
                *const int16_t,
                *const int16_t,
                *const int16_t,
                *mut tran_low_t,
                *mut tran_low_t,
                *const int16_t,
                *mut uint16_t,
                *const int16_t,
                *const int16_t,
            ) -> (),
    )
        as Option<
            unsafe extern "C-unwind" fn(
                *const tran_low_t,
                intptr_t,
                *const int16_t,
                *const int16_t,
                *const int16_t,
                *const int16_t,
                *mut tran_low_t,
                *mut tran_low_t,
                *const int16_t,
                *mut uint16_t,
                *const int16_t,
                *const int16_t,
            ) -> (),
        >;
    if flags & HAS_NEON != 0 {
        av1_quantize_fp = Some(
            av1_quantize_fp_neon
                as unsafe extern "C-unwind" fn(
                    *const tran_low_t,
                    intptr_t,
                    *const int16_t,
                    *const int16_t,
                    *const int16_t,
                    *const int16_t,
                    *mut tran_low_t,
                    *mut tran_low_t,
                    *const int16_t,
                    *mut uint16_t,
                    *const int16_t,
                    *const int16_t,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *const tran_low_t,
                    intptr_t,
                    *const int16_t,
                    *const int16_t,
                    *const int16_t,
                    *const int16_t,
                    *mut tran_low_t,
                    *mut tran_low_t,
                    *const int16_t,
                    *mut uint16_t,
                    *const int16_t,
                    *const int16_t,
                ) -> (),
            >;
    }
    av1_quantize_fp_32x32 = Some(
        av1_quantize_fp_32x32_c
            as unsafe extern "C-unwind" fn(
                *const tran_low_t,
                intptr_t,
                *const int16_t,
                *const int16_t,
                *const int16_t,
                *const int16_t,
                *mut tran_low_t,
                *mut tran_low_t,
                *const int16_t,
                *mut uint16_t,
                *const int16_t,
                *const int16_t,
            ) -> (),
    )
        as Option<
            unsafe extern "C-unwind" fn(
                *const tran_low_t,
                intptr_t,
                *const int16_t,
                *const int16_t,
                *const int16_t,
                *const int16_t,
                *mut tran_low_t,
                *mut tran_low_t,
                *const int16_t,
                *mut uint16_t,
                *const int16_t,
                *const int16_t,
            ) -> (),
        >;
    if flags & HAS_NEON != 0 {
        av1_quantize_fp_32x32 = Some(
            av1_quantize_fp_32x32_neon
                as unsafe extern "C-unwind" fn(
                    *const tran_low_t,
                    intptr_t,
                    *const int16_t,
                    *const int16_t,
                    *const int16_t,
                    *const int16_t,
                    *mut tran_low_t,
                    *mut tran_low_t,
                    *const int16_t,
                    *mut uint16_t,
                    *const int16_t,
                    *const int16_t,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *const tran_low_t,
                    intptr_t,
                    *const int16_t,
                    *const int16_t,
                    *const int16_t,
                    *const int16_t,
                    *mut tran_low_t,
                    *mut tran_low_t,
                    *const int16_t,
                    *mut uint16_t,
                    *const int16_t,
                    *const int16_t,
                ) -> (),
            >;
    }
    av1_quantize_fp_64x64 = Some(
        av1_quantize_fp_64x64_c
            as unsafe extern "C-unwind" fn(
                *const tran_low_t,
                intptr_t,
                *const int16_t,
                *const int16_t,
                *const int16_t,
                *const int16_t,
                *mut tran_low_t,
                *mut tran_low_t,
                *const int16_t,
                *mut uint16_t,
                *const int16_t,
                *const int16_t,
            ) -> (),
    )
        as Option<
            unsafe extern "C-unwind" fn(
                *const tran_low_t,
                intptr_t,
                *const int16_t,
                *const int16_t,
                *const int16_t,
                *const int16_t,
                *mut tran_low_t,
                *mut tran_low_t,
                *const int16_t,
                *mut uint16_t,
                *const int16_t,
                *const int16_t,
            ) -> (),
        >;
    if flags & HAS_NEON != 0 {
        av1_quantize_fp_64x64 = Some(
            av1_quantize_fp_64x64_neon
                as unsafe extern "C-unwind" fn(
                    *const tran_low_t,
                    intptr_t,
                    *const int16_t,
                    *const int16_t,
                    *const int16_t,
                    *const int16_t,
                    *mut tran_low_t,
                    *mut tran_low_t,
                    *const int16_t,
                    *mut uint16_t,
                    *const int16_t,
                    *const int16_t,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *const tran_low_t,
                    intptr_t,
                    *const int16_t,
                    *const int16_t,
                    *const int16_t,
                    *const int16_t,
                    *mut tran_low_t,
                    *mut tran_low_t,
                    *const int16_t,
                    *mut uint16_t,
                    *const int16_t,
                    *const int16_t,
                ) -> (),
            >;
    }
    av1_quantize_lp = Some(
        av1_quantize_lp_c
            as unsafe extern "C-unwind" fn(
                *const int16_t,
                intptr_t,
                *const int16_t,
                *const int16_t,
                *mut int16_t,
                *mut int16_t,
                *const int16_t,
                *mut uint16_t,
                *const int16_t,
                *const int16_t,
            ) -> (),
    )
        as Option<
            unsafe extern "C-unwind" fn(
                *const int16_t,
                intptr_t,
                *const int16_t,
                *const int16_t,
                *mut int16_t,
                *mut int16_t,
                *const int16_t,
                *mut uint16_t,
                *const int16_t,
                *const int16_t,
            ) -> (),
        >;
    if flags & HAS_NEON != 0 {
        av1_quantize_lp = Some(
            av1_quantize_lp_neon
                as unsafe extern "C-unwind" fn(
                    *const int16_t,
                    intptr_t,
                    *const int16_t,
                    *const int16_t,
                    *mut int16_t,
                    *mut int16_t,
                    *const int16_t,
                    *mut uint16_t,
                    *const int16_t,
                    *const int16_t,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *const int16_t,
                    intptr_t,
                    *const int16_t,
                    *const int16_t,
                    *mut int16_t,
                    *mut int16_t,
                    *const int16_t,
                    *mut uint16_t,
                    *const int16_t,
                    *const int16_t,
                ) -> (),
            >;
    }
    av1_round_shift_array = Some(
        av1_round_shift_array_c
            as unsafe extern "C-unwind" fn(
                *mut int32_t,
                core::ffi::c_int,
                core::ffi::c_int,
            ) -> (),
    )
        as Option<
            unsafe extern "C-unwind" fn(*mut int32_t, core::ffi::c_int, core::ffi::c_int) -> (),
        >;
    if flags & HAS_NEON != 0 {
        av1_round_shift_array = Some(
            av1_round_shift_array_neon
                as unsafe extern "C-unwind" fn(
                    *mut int32_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *mut int32_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                ) -> (),
            >;
    }
    av1_selfguided_restoration = Some(
        av1_selfguided_restoration_c
            as unsafe extern "C-unwind" fn(
                *const uint8_t,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                *mut int32_t,
                *mut int32_t,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
            ) -> core::ffi::c_int,
    )
        as Option<
            unsafe extern "C-unwind" fn(
                *const uint8_t,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                *mut int32_t,
                *mut int32_t,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
            ) -> core::ffi::c_int,
        >;
    if flags & HAS_NEON != 0 {
        av1_selfguided_restoration = Some(
            av1_selfguided_restoration_neon
                as unsafe extern "C-unwind" fn(
                    *const uint8_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    *mut int32_t,
                    *mut int32_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                ) -> core::ffi::c_int,
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *const uint8_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    *mut int32_t,
                    *mut int32_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                ) -> core::ffi::c_int,
            >;
    }
    av1_txb_init_levels = Some(
        av1_txb_init_levels_c
            as unsafe extern "C-unwind" fn(
                *const tran_low_t,
                core::ffi::c_int,
                core::ffi::c_int,
                *mut uint8_t,
            ) -> (),
    )
        as Option<
            unsafe extern "C-unwind" fn(
                *const tran_low_t,
                core::ffi::c_int,
                core::ffi::c_int,
                *mut uint8_t,
            ) -> (),
        >;
    if flags & HAS_NEON != 0 {
        av1_txb_init_levels = Some(
            av1_txb_init_levels_neon
                as unsafe extern "C-unwind" fn(
                    *const tran_low_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    *mut uint8_t,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *const tran_low_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    *mut uint8_t,
                ) -> (),
            >;
    }
    av1_upsample_intra_edge = Some(
        av1_upsample_intra_edge_c
            as unsafe extern "C-unwind" fn(*mut uint8_t, core::ffi::c_int) -> (),
    ) as Option<unsafe extern "C-unwind" fn(*mut uint8_t, core::ffi::c_int) -> ()>;
    if flags & HAS_NEON != 0 {
        av1_upsample_intra_edge = Some(
            av1_upsample_intra_edge_neon
                as unsafe extern "C-unwind" fn(*mut uint8_t, core::ffi::c_int) -> (),
        ) as Option<unsafe extern "C-unwind" fn(*mut uint8_t, core::ffi::c_int) -> ()>;
    }
    av1_wiener_convolve_add_src = Some(
        av1_wiener_convolve_add_src_c
            as unsafe extern "C-unwind" fn(
                *const uint8_t,
                ptrdiff_t,
                *mut uint8_t,
                ptrdiff_t,
                *const int16_t,
                core::ffi::c_int,
                *const int16_t,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                *const WienerConvolveParams,
            ) -> (),
    )
        as Option<
            unsafe extern "C-unwind" fn(
                *const uint8_t,
                ptrdiff_t,
                *mut uint8_t,
                ptrdiff_t,
                *const int16_t,
                core::ffi::c_int,
                *const int16_t,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                *const WienerConvolveParams,
            ) -> (),
        >;
    if flags & HAS_NEON != 0 {
        av1_wiener_convolve_add_src = Some(
            av1_wiener_convolve_add_src_neon
                as unsafe extern "C-unwind" fn(
                    *const uint8_t,
                    ptrdiff_t,
                    *mut uint8_t,
                    ptrdiff_t,
                    *const int16_t,
                    core::ffi::c_int,
                    *const int16_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    *const WienerConvolveParams,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *const uint8_t,
                    ptrdiff_t,
                    *mut uint8_t,
                    ptrdiff_t,
                    *const int16_t,
                    core::ffi::c_int,
                    *const int16_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    *const WienerConvolveParams,
                ) -> (),
            >;
    }
    cdef_copy_rect8_16bit_to_16bit = Some(
        cdef_copy_rect8_16bit_to_16bit_c
            as unsafe extern "C-unwind" fn(
                *mut uint16_t,
                core::ffi::c_int,
                *const uint16_t,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
            ) -> (),
    )
        as Option<
            unsafe extern "C-unwind" fn(
                *mut uint16_t,
                core::ffi::c_int,
                *const uint16_t,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
            ) -> (),
        >;
    if flags & HAS_NEON != 0 {
        cdef_copy_rect8_16bit_to_16bit = Some(
            cdef_copy_rect8_16bit_to_16bit_neon
                as unsafe extern "C-unwind" fn(
                    *mut uint16_t,
                    core::ffi::c_int,
                    *const uint16_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *mut uint16_t,
                    core::ffi::c_int,
                    *const uint16_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                ) -> (),
            >;
    }
    cdef_copy_rect8_8bit_to_16bit = Some(
        cdef_copy_rect8_8bit_to_16bit_c
            as unsafe extern "C-unwind" fn(
                *mut uint16_t,
                core::ffi::c_int,
                *const uint8_t,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
            ) -> (),
    )
        as Option<
            unsafe extern "C-unwind" fn(
                *mut uint16_t,
                core::ffi::c_int,
                *const uint8_t,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
            ) -> (),
        >;
    if flags & HAS_NEON != 0 {
        cdef_copy_rect8_8bit_to_16bit = Some(
            cdef_copy_rect8_8bit_to_16bit_neon
                as unsafe extern "C-unwind" fn(
                    *mut uint16_t,
                    core::ffi::c_int,
                    *const uint8_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *mut uint16_t,
                    core::ffi::c_int,
                    *const uint8_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                ) -> (),
            >;
    }
    cdef_filter_16_0 = Some(
        cdef_filter_16_0_c
            as unsafe extern "C-unwind" fn(
                *mut core::ffi::c_void,
                core::ffi::c_int,
                *const uint16_t,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
            ) -> (),
    )
        as Option<
            unsafe extern "C-unwind" fn(
                *mut core::ffi::c_void,
                core::ffi::c_int,
                *const uint16_t,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
            ) -> (),
        >;
    if flags & HAS_NEON != 0 {
        cdef_filter_16_0 = Some(
            cdef_filter_16_0_neon
                as unsafe extern "C-unwind" fn(
                    *mut core::ffi::c_void,
                    core::ffi::c_int,
                    *const uint16_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *mut core::ffi::c_void,
                    core::ffi::c_int,
                    *const uint16_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                ) -> (),
            >;
    }
    cdef_filter_16_1 = Some(
        cdef_filter_16_1_c
            as unsafe extern "C-unwind" fn(
                *mut core::ffi::c_void,
                core::ffi::c_int,
                *const uint16_t,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
            ) -> (),
    )
        as Option<
            unsafe extern "C-unwind" fn(
                *mut core::ffi::c_void,
                core::ffi::c_int,
                *const uint16_t,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
            ) -> (),
        >;
    if flags & HAS_NEON != 0 {
        cdef_filter_16_1 = Some(
            cdef_filter_16_1_neon
                as unsafe extern "C-unwind" fn(
                    *mut core::ffi::c_void,
                    core::ffi::c_int,
                    *const uint16_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *mut core::ffi::c_void,
                    core::ffi::c_int,
                    *const uint16_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                ) -> (),
            >;
    }
    cdef_filter_16_2 = Some(
        cdef_filter_16_2_c
            as unsafe extern "C-unwind" fn(
                *mut core::ffi::c_void,
                core::ffi::c_int,
                *const uint16_t,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
            ) -> (),
    )
        as Option<
            unsafe extern "C-unwind" fn(
                *mut core::ffi::c_void,
                core::ffi::c_int,
                *const uint16_t,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
            ) -> (),
        >;
    if flags & HAS_NEON != 0 {
        cdef_filter_16_2 = Some(
            cdef_filter_16_2_neon
                as unsafe extern "C-unwind" fn(
                    *mut core::ffi::c_void,
                    core::ffi::c_int,
                    *const uint16_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *mut core::ffi::c_void,
                    core::ffi::c_int,
                    *const uint16_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                ) -> (),
            >;
    }
    cdef_filter_16_3 = Some(
        cdef_filter_16_3_c
            as unsafe extern "C-unwind" fn(
                *mut core::ffi::c_void,
                core::ffi::c_int,
                *const uint16_t,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
            ) -> (),
    )
        as Option<
            unsafe extern "C-unwind" fn(
                *mut core::ffi::c_void,
                core::ffi::c_int,
                *const uint16_t,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
            ) -> (),
        >;
    if flags & HAS_NEON != 0 {
        cdef_filter_16_3 = Some(
            cdef_filter_16_3_neon
                as unsafe extern "C-unwind" fn(
                    *mut core::ffi::c_void,
                    core::ffi::c_int,
                    *const uint16_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *mut core::ffi::c_void,
                    core::ffi::c_int,
                    *const uint16_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                ) -> (),
            >;
    }
    cdef_filter_8_0 = Some(
        cdef_filter_8_0_c
            as unsafe extern "C-unwind" fn(
                *mut core::ffi::c_void,
                core::ffi::c_int,
                *const uint16_t,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
            ) -> (),
    )
        as Option<
            unsafe extern "C-unwind" fn(
                *mut core::ffi::c_void,
                core::ffi::c_int,
                *const uint16_t,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
            ) -> (),
        >;
    if flags & HAS_NEON != 0 {
        cdef_filter_8_0 = Some(
            cdef_filter_8_0_neon
                as unsafe extern "C-unwind" fn(
                    *mut core::ffi::c_void,
                    core::ffi::c_int,
                    *const uint16_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *mut core::ffi::c_void,
                    core::ffi::c_int,
                    *const uint16_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                ) -> (),
            >;
    }
    cdef_filter_8_1 = Some(
        cdef_filter_8_1_c
            as unsafe extern "C-unwind" fn(
                *mut core::ffi::c_void,
                core::ffi::c_int,
                *const uint16_t,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
            ) -> (),
    )
        as Option<
            unsafe extern "C-unwind" fn(
                *mut core::ffi::c_void,
                core::ffi::c_int,
                *const uint16_t,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
            ) -> (),
        >;
    if flags & HAS_NEON != 0 {
        cdef_filter_8_1 = Some(
            cdef_filter_8_1_neon
                as unsafe extern "C-unwind" fn(
                    *mut core::ffi::c_void,
                    core::ffi::c_int,
                    *const uint16_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *mut core::ffi::c_void,
                    core::ffi::c_int,
                    *const uint16_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                ) -> (),
            >;
    }
    cdef_filter_8_2 = Some(
        cdef_filter_8_2_c
            as unsafe extern "C-unwind" fn(
                *mut core::ffi::c_void,
                core::ffi::c_int,
                *const uint16_t,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
            ) -> (),
    )
        as Option<
            unsafe extern "C-unwind" fn(
                *mut core::ffi::c_void,
                core::ffi::c_int,
                *const uint16_t,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
            ) -> (),
        >;
    if flags & HAS_NEON != 0 {
        cdef_filter_8_2 = Some(
            cdef_filter_8_2_neon
                as unsafe extern "C-unwind" fn(
                    *mut core::ffi::c_void,
                    core::ffi::c_int,
                    *const uint16_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *mut core::ffi::c_void,
                    core::ffi::c_int,
                    *const uint16_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                ) -> (),
            >;
    }
    cdef_filter_8_3 = Some(
        cdef_filter_8_3_c
            as unsafe extern "C-unwind" fn(
                *mut core::ffi::c_void,
                core::ffi::c_int,
                *const uint16_t,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
            ) -> (),
    )
        as Option<
            unsafe extern "C-unwind" fn(
                *mut core::ffi::c_void,
                core::ffi::c_int,
                *const uint16_t,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
            ) -> (),
        >;
    if flags & HAS_NEON != 0 {
        cdef_filter_8_3 = Some(
            cdef_filter_8_3_neon
                as unsafe extern "C-unwind" fn(
                    *mut core::ffi::c_void,
                    core::ffi::c_int,
                    *const uint16_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *mut core::ffi::c_void,
                    core::ffi::c_int,
                    *const uint16_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                ) -> (),
            >;
    }
    cdef_find_dir = Some(
        cdef_find_dir_c
            as unsafe extern "C-unwind" fn(
                *const uint16_t,
                core::ffi::c_int,
                *mut int32_t,
                core::ffi::c_int,
            ) -> core::ffi::c_int,
    )
        as Option<
            unsafe extern "C-unwind" fn(
                *const uint16_t,
                core::ffi::c_int,
                *mut int32_t,
                core::ffi::c_int,
            ) -> core::ffi::c_int,
        >;
    if flags & HAS_NEON != 0 {
        cdef_find_dir = Some(
            cdef_find_dir_neon
                as unsafe extern "C-unwind" fn(
                    *const uint16_t,
                    core::ffi::c_int,
                    *mut int32_t,
                    core::ffi::c_int,
                ) -> core::ffi::c_int,
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *const uint16_t,
                    core::ffi::c_int,
                    *mut int32_t,
                    core::ffi::c_int,
                ) -> core::ffi::c_int,
            >;
    }
    cdef_find_dir_dual = Some(
        cdef_find_dir_dual_c
            as unsafe extern "C-unwind" fn(
                *const uint16_t,
                *const uint16_t,
                core::ffi::c_int,
                *mut int32_t,
                *mut int32_t,
                core::ffi::c_int,
                *mut core::ffi::c_int,
                *mut core::ffi::c_int,
            ) -> (),
    )
        as Option<
            unsafe extern "C-unwind" fn(
                *const uint16_t,
                *const uint16_t,
                core::ffi::c_int,
                *mut int32_t,
                *mut int32_t,
                core::ffi::c_int,
                *mut core::ffi::c_int,
                *mut core::ffi::c_int,
            ) -> (),
        >;
    if flags & HAS_NEON != 0 {
        cdef_find_dir_dual = Some(
            cdef_find_dir_dual_neon
                as unsafe extern "C-unwind" fn(
                    *const uint16_t,
                    *const uint16_t,
                    core::ffi::c_int,
                    *mut int32_t,
                    *mut int32_t,
                    core::ffi::c_int,
                    *mut core::ffi::c_int,
                    *mut core::ffi::c_int,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *const uint16_t,
                    *const uint16_t,
                    core::ffi::c_int,
                    *mut int32_t,
                    *mut int32_t,
                    core::ffi::c_int,
                    *mut core::ffi::c_int,
                    *mut core::ffi::c_int,
                ) -> (),
            >;
    }
    cfl_get_luma_subsampling_420_hbd = Some(
        cfl_get_luma_subsampling_420_hbd_c
            as unsafe extern "C-unwind" fn(TX_SIZE) -> cfl_subsample_hbd_fn,
    ) as Option<unsafe extern "C-unwind" fn(TX_SIZE) -> cfl_subsample_hbd_fn>;
    if flags & HAS_NEON != 0 {
        cfl_get_luma_subsampling_420_hbd = Some(
            cfl_get_luma_subsampling_420_hbd_neon
                as unsafe extern "C-unwind" fn(TX_SIZE) -> cfl_subsample_hbd_fn,
        ) as Option<unsafe extern "C-unwind" fn(TX_SIZE) -> cfl_subsample_hbd_fn>;
    }
    cfl_get_luma_subsampling_420_lbd = Some(
        cfl_get_luma_subsampling_420_lbd_c
            as unsafe extern "C-unwind" fn(TX_SIZE) -> cfl_subsample_lbd_fn,
    ) as Option<unsafe extern "C-unwind" fn(TX_SIZE) -> cfl_subsample_lbd_fn>;
    if flags & HAS_NEON != 0 {
        cfl_get_luma_subsampling_420_lbd = Some(
            cfl_get_luma_subsampling_420_lbd_neon
                as unsafe extern "C-unwind" fn(TX_SIZE) -> cfl_subsample_lbd_fn,
        ) as Option<unsafe extern "C-unwind" fn(TX_SIZE) -> cfl_subsample_lbd_fn>;
    }
    cfl_get_luma_subsampling_422_hbd = Some(
        cfl_get_luma_subsampling_422_hbd_c
            as unsafe extern "C-unwind" fn(TX_SIZE) -> cfl_subsample_hbd_fn,
    ) as Option<unsafe extern "C-unwind" fn(TX_SIZE) -> cfl_subsample_hbd_fn>;
    if flags & HAS_NEON != 0 {
        cfl_get_luma_subsampling_422_hbd = Some(
            cfl_get_luma_subsampling_422_hbd_neon
                as unsafe extern "C-unwind" fn(TX_SIZE) -> cfl_subsample_hbd_fn,
        ) as Option<unsafe extern "C-unwind" fn(TX_SIZE) -> cfl_subsample_hbd_fn>;
    }
    cfl_get_luma_subsampling_422_lbd = Some(
        cfl_get_luma_subsampling_422_lbd_c
            as unsafe extern "C-unwind" fn(TX_SIZE) -> cfl_subsample_lbd_fn,
    ) as Option<unsafe extern "C-unwind" fn(TX_SIZE) -> cfl_subsample_lbd_fn>;
    if flags & HAS_NEON != 0 {
        cfl_get_luma_subsampling_422_lbd = Some(
            cfl_get_luma_subsampling_422_lbd_neon
                as unsafe extern "C-unwind" fn(TX_SIZE) -> cfl_subsample_lbd_fn,
        ) as Option<unsafe extern "C-unwind" fn(TX_SIZE) -> cfl_subsample_lbd_fn>;
    }
    cfl_get_luma_subsampling_444_hbd = Some(
        cfl_get_luma_subsampling_444_hbd_c
            as unsafe extern "C-unwind" fn(TX_SIZE) -> cfl_subsample_hbd_fn,
    ) as Option<unsafe extern "C-unwind" fn(TX_SIZE) -> cfl_subsample_hbd_fn>;
    if flags & HAS_NEON != 0 {
        cfl_get_luma_subsampling_444_hbd = Some(
            cfl_get_luma_subsampling_444_hbd_neon
                as unsafe extern "C-unwind" fn(TX_SIZE) -> cfl_subsample_hbd_fn,
        ) as Option<unsafe extern "C-unwind" fn(TX_SIZE) -> cfl_subsample_hbd_fn>;
    }
    cfl_get_luma_subsampling_444_lbd = Some(
        cfl_get_luma_subsampling_444_lbd_c
            as unsafe extern "C-unwind" fn(TX_SIZE) -> cfl_subsample_lbd_fn,
    ) as Option<unsafe extern "C-unwind" fn(TX_SIZE) -> cfl_subsample_lbd_fn>;
    if flags & HAS_NEON != 0 {
        cfl_get_luma_subsampling_444_lbd = Some(
            cfl_get_luma_subsampling_444_lbd_neon
                as unsafe extern "C-unwind" fn(TX_SIZE) -> cfl_subsample_lbd_fn,
        ) as Option<unsafe extern "C-unwind" fn(TX_SIZE) -> cfl_subsample_lbd_fn>;
    }
    cfl_get_predict_hbd_fn = Some(
        cfl_get_predict_hbd_fn_c as unsafe extern "C-unwind" fn(TX_SIZE) -> cfl_predict_hbd_fn,
    ) as Option<unsafe extern "C-unwind" fn(TX_SIZE) -> cfl_predict_hbd_fn>;
    if flags & HAS_NEON != 0 {
        cfl_get_predict_hbd_fn = Some(
            cfl_get_predict_hbd_fn_neon
                as unsafe extern "C-unwind" fn(TX_SIZE) -> cfl_predict_hbd_fn,
        ) as Option<unsafe extern "C-unwind" fn(TX_SIZE) -> cfl_predict_hbd_fn>;
    }
    cfl_get_predict_lbd_fn = Some(
        cfl_get_predict_lbd_fn_c as unsafe extern "C-unwind" fn(TX_SIZE) -> cfl_predict_lbd_fn,
    ) as Option<unsafe extern "C-unwind" fn(TX_SIZE) -> cfl_predict_lbd_fn>;
    if flags & HAS_NEON != 0 {
        cfl_get_predict_lbd_fn = Some(
            cfl_get_predict_lbd_fn_neon
                as unsafe extern "C-unwind" fn(TX_SIZE) -> cfl_predict_lbd_fn,
        ) as Option<unsafe extern "C-unwind" fn(TX_SIZE) -> cfl_predict_lbd_fn>;
    }
    cfl_get_subtract_average_fn = Some(
        cfl_get_subtract_average_fn_c
            as unsafe extern "C-unwind" fn(TX_SIZE) -> cfl_subtract_average_fn,
    ) as Option<unsafe extern "C-unwind" fn(TX_SIZE) -> cfl_subtract_average_fn>;
    if flags & HAS_NEON != 0 {
        cfl_get_subtract_average_fn = Some(
            cfl_get_subtract_average_fn_neon
                as unsafe extern "C-unwind" fn(TX_SIZE) -> cfl_subtract_average_fn,
        ) as Option<unsafe extern "C-unwind" fn(TX_SIZE) -> cfl_subtract_average_fn>;
    }
}
#[cfg(target_arch = "x86_64")]
unsafe extern "C-unwind" fn setup_rtcd_internal() {
    let mut flags: core::ffi::c_int = x86_simd_caps();
    av1_apply_selfguided_restoration = Some(
        av1_apply_selfguided_restoration_c
            as unsafe extern "C-unwind" fn(
                *const uint8_t,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                *const core::ffi::c_int,
                *mut uint8_t,
                core::ffi::c_int,
                *mut int32_t,
                core::ffi::c_int,
                core::ffi::c_int,
            ) -> core::ffi::c_int,
    )
        as Option<
            unsafe extern "C-unwind" fn(
                *const uint8_t,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                *const core::ffi::c_int,
                *mut uint8_t,
                core::ffi::c_int,
                *mut int32_t,
                core::ffi::c_int,
                core::ffi::c_int,
            ) -> core::ffi::c_int,
        >;
    if flags & HAS_SSE4_1 != 0 {
        av1_apply_selfguided_restoration = Some(
            av1_apply_selfguided_restoration_sse4_1
                as unsafe extern "C-unwind" fn(
                    *const uint8_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    *const core::ffi::c_int,
                    *mut uint8_t,
                    core::ffi::c_int,
                    *mut int32_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                ) -> core::ffi::c_int,
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *const uint8_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    *const core::ffi::c_int,
                    *mut uint8_t,
                    core::ffi::c_int,
                    *mut int32_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                ) -> core::ffi::c_int,
            >;
    }
    if flags & HAS_AVX2 != 0 {
        av1_apply_selfguided_restoration = Some(
            av1_apply_selfguided_restoration_avx2
                as unsafe extern "C-unwind" fn(
                    *const uint8_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    *const core::ffi::c_int,
                    *mut uint8_t,
                    core::ffi::c_int,
                    *mut int32_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                ) -> core::ffi::c_int,
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *const uint8_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    *const core::ffi::c_int,
                    *mut uint8_t,
                    core::ffi::c_int,
                    *mut int32_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                ) -> core::ffi::c_int,
            >;
    }
    av1_block_error = Some(
        av1_block_error_c
            as unsafe extern "C-unwind" fn(
                *const tran_low_t,
                *const tran_low_t,
                intptr_t,
                *mut int64_t,
            ) -> int64_t,
    )
        as Option<
            unsafe extern "C-unwind" fn(
                *const tran_low_t,
                *const tran_low_t,
                intptr_t,
                *mut int64_t,
            ) -> int64_t,
        >;
    if flags & HAS_AVX2 != 0 {
        av1_block_error = Some(
            av1_block_error_avx2
                as unsafe extern "C-unwind" fn(
                    *const tran_low_t,
                    *const tran_low_t,
                    intptr_t,
                    *mut int64_t,
                ) -> int64_t,
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *const tran_low_t,
                    *const tran_low_t,
                    intptr_t,
                    *mut int64_t,
                ) -> int64_t,
            >;
    }
    av1_block_error_lp = Some(
        av1_block_error_lp_c
            as unsafe extern "C-unwind" fn(*const int16_t, *const int16_t, intptr_t) -> int64_t,
    )
        as Option<
            unsafe extern "C-unwind" fn(*const int16_t, *const int16_t, intptr_t) -> int64_t,
        >;
    if flags & HAS_AVX2 != 0 {
        av1_block_error_lp = Some(
            av1_block_error_lp_avx2
                as unsafe extern "C-unwind" fn(
                    *const int16_t,
                    *const int16_t,
                    intptr_t,
                ) -> int64_t,
        )
            as Option<
                unsafe extern "C-unwind" fn(*const int16_t, *const int16_t, intptr_t) -> int64_t,
            >;
    }
    av1_cnn_convolve_no_maxpool_padding_valid = Some(
        av1_cnn_convolve_no_maxpool_padding_valid_c
            as unsafe extern "C-unwind" fn(
                *mut *const core::ffi::c_float,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                *const CNN_LAYER_CONFIG,
                *mut *mut core::ffi::c_float,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
            ) -> (),
    )
        as Option<
            unsafe extern "C-unwind" fn(
                *mut *const core::ffi::c_float,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                *const CNN_LAYER_CONFIG,
                *mut *mut core::ffi::c_float,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
            ) -> (),
        >;
    if flags & HAS_AVX2 != 0 {
        av1_cnn_convolve_no_maxpool_padding_valid = Some(
            av1_cnn_convolve_no_maxpool_padding_valid_avx2
                as unsafe extern "C-unwind" fn(
                    *mut *const core::ffi::c_float,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    *const CNN_LAYER_CONFIG,
                    *mut *mut core::ffi::c_float,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *mut *const core::ffi::c_float,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    *const CNN_LAYER_CONFIG,
                    *mut *mut core::ffi::c_float,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                ) -> (),
            >;
    }
    av1_dr_prediction_z1 = Some(
        av1_dr_prediction_z1_c
            as unsafe extern "C-unwind" fn(
                *mut uint8_t,
                ptrdiff_t,
                core::ffi::c_int,
                core::ffi::c_int,
                *const uint8_t,
                *const uint8_t,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
            ) -> (),
    )
        as Option<
            unsafe extern "C-unwind" fn(
                *mut uint8_t,
                ptrdiff_t,
                core::ffi::c_int,
                core::ffi::c_int,
                *const uint8_t,
                *const uint8_t,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
            ) -> (),
        >;
    if flags & HAS_SSE4_1 != 0 {
        av1_dr_prediction_z1 = Some(
            av1_dr_prediction_z1_sse4_1
                as unsafe extern "C-unwind" fn(
                    *mut uint8_t,
                    ptrdiff_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    *const uint8_t,
                    *const uint8_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *mut uint8_t,
                    ptrdiff_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    *const uint8_t,
                    *const uint8_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                ) -> (),
            >;
    }
    if flags & HAS_AVX2 != 0 {
        av1_dr_prediction_z1 = Some(
            av1_dr_prediction_z1_avx2
                as unsafe extern "C-unwind" fn(
                    *mut uint8_t,
                    ptrdiff_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    *const uint8_t,
                    *const uint8_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *mut uint8_t,
                    ptrdiff_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    *const uint8_t,
                    *const uint8_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                ) -> (),
            >;
    }
    av1_dr_prediction_z2 = Some(
        av1_dr_prediction_z2_c
            as unsafe extern "C-unwind" fn(
                *mut uint8_t,
                ptrdiff_t,
                core::ffi::c_int,
                core::ffi::c_int,
                *const uint8_t,
                *const uint8_t,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
            ) -> (),
    )
        as Option<
            unsafe extern "C-unwind" fn(
                *mut uint8_t,
                ptrdiff_t,
                core::ffi::c_int,
                core::ffi::c_int,
                *const uint8_t,
                *const uint8_t,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
            ) -> (),
        >;
    if flags & HAS_SSE4_1 != 0 {
        av1_dr_prediction_z2 = Some(
            av1_dr_prediction_z2_sse4_1
                as unsafe extern "C-unwind" fn(
                    *mut uint8_t,
                    ptrdiff_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    *const uint8_t,
                    *const uint8_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *mut uint8_t,
                    ptrdiff_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    *const uint8_t,
                    *const uint8_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                ) -> (),
            >;
    }
    if flags & HAS_AVX2 != 0 {
        av1_dr_prediction_z2 = Some(
            av1_dr_prediction_z2_avx2
                as unsafe extern "C-unwind" fn(
                    *mut uint8_t,
                    ptrdiff_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    *const uint8_t,
                    *const uint8_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *mut uint8_t,
                    ptrdiff_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    *const uint8_t,
                    *const uint8_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                ) -> (),
            >;
    }
    av1_dr_prediction_z3 = Some(
        av1_dr_prediction_z3_c
            as unsafe extern "C-unwind" fn(
                *mut uint8_t,
                ptrdiff_t,
                core::ffi::c_int,
                core::ffi::c_int,
                *const uint8_t,
                *const uint8_t,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
            ) -> (),
    )
        as Option<
            unsafe extern "C-unwind" fn(
                *mut uint8_t,
                ptrdiff_t,
                core::ffi::c_int,
                core::ffi::c_int,
                *const uint8_t,
                *const uint8_t,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
            ) -> (),
        >;
    if flags & HAS_SSE4_1 != 0 {
        av1_dr_prediction_z3 = Some(
            av1_dr_prediction_z3_sse4_1
                as unsafe extern "C-unwind" fn(
                    *mut uint8_t,
                    ptrdiff_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    *const uint8_t,
                    *const uint8_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *mut uint8_t,
                    ptrdiff_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    *const uint8_t,
                    *const uint8_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                ) -> (),
            >;
    }
    if flags & HAS_AVX2 != 0 {
        av1_dr_prediction_z3 = Some(
            av1_dr_prediction_z3_avx2
                as unsafe extern "C-unwind" fn(
                    *mut uint8_t,
                    ptrdiff_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    *const uint8_t,
                    *const uint8_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *mut uint8_t,
                    ptrdiff_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    *const uint8_t,
                    *const uint8_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                ) -> (),
            >;
    }
    av1_filter_intra_edge = Some(
        av1_filter_intra_edge_c
            as unsafe extern "C-unwind" fn(
                *mut uint8_t,
                core::ffi::c_int,
                core::ffi::c_int,
            ) -> (),
    )
        as Option<
            unsafe extern "C-unwind" fn(*mut uint8_t, core::ffi::c_int, core::ffi::c_int) -> (),
        >;
    if flags & HAS_SSE4_1 != 0 {
        av1_filter_intra_edge = Some(
            av1_filter_intra_edge_sse4_1
                as unsafe extern "C-unwind" fn(
                    *mut uint8_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *mut uint8_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                ) -> (),
            >;
    }
    av1_filter_intra_predictor = Some(
        av1_filter_intra_predictor_c
            as unsafe extern "C-unwind" fn(
                *mut uint8_t,
                ptrdiff_t,
                TX_SIZE,
                *const uint8_t,
                *const uint8_t,
                core::ffi::c_int,
            ) -> (),
    )
        as Option<
            unsafe extern "C-unwind" fn(
                *mut uint8_t,
                ptrdiff_t,
                TX_SIZE,
                *const uint8_t,
                *const uint8_t,
                core::ffi::c_int,
            ) -> (),
        >;
    if flags & HAS_SSE4_1 != 0 {
        av1_filter_intra_predictor = Some(
            av1_filter_intra_predictor_sse4_1
                as unsafe extern "C-unwind" fn(
                    *mut uint8_t,
                    ptrdiff_t,
                    TX_SIZE,
                    *const uint8_t,
                    *const uint8_t,
                    core::ffi::c_int,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *mut uint8_t,
                    ptrdiff_t,
                    TX_SIZE,
                    *const uint8_t,
                    *const uint8_t,
                    core::ffi::c_int,
                ) -> (),
            >;
    }
    av1_fwd_txfm2d_16x16 = Some(
        av1_fwd_txfm2d_16x16_c
            as unsafe extern "C-unwind" fn(
                *const int16_t,
                *mut int32_t,
                core::ffi::c_int,
                TX_TYPE,
                core::ffi::c_int,
            ) -> (),
    )
        as Option<
            unsafe extern "C-unwind" fn(
                *const int16_t,
                *mut int32_t,
                core::ffi::c_int,
                TX_TYPE,
                core::ffi::c_int,
            ) -> (),
        >;
    if flags & HAS_SSE4_1 != 0 {
        av1_fwd_txfm2d_16x16 = Some(
            av1_fwd_txfm2d_16x16_sse4_1
                as unsafe extern "C-unwind" fn(
                    *const int16_t,
                    *mut int32_t,
                    core::ffi::c_int,
                    TX_TYPE,
                    core::ffi::c_int,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *const int16_t,
                    *mut int32_t,
                    core::ffi::c_int,
                    TX_TYPE,
                    core::ffi::c_int,
                ) -> (),
            >;
    }
    if flags & HAS_AVX2 != 0 {
        av1_fwd_txfm2d_16x16 = Some(
            av1_fwd_txfm2d_16x16_avx2
                as unsafe extern "C-unwind" fn(
                    *const int16_t,
                    *mut int32_t,
                    core::ffi::c_int,
                    TX_TYPE,
                    core::ffi::c_int,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *const int16_t,
                    *mut int32_t,
                    core::ffi::c_int,
                    TX_TYPE,
                    core::ffi::c_int,
                ) -> (),
            >;
    }
    av1_fwd_txfm2d_16x32 = Some(
        av1_fwd_txfm2d_16x32_c
            as unsafe extern "C-unwind" fn(
                *const int16_t,
                *mut int32_t,
                core::ffi::c_int,
                TX_TYPE,
                core::ffi::c_int,
            ) -> (),
    )
        as Option<
            unsafe extern "C-unwind" fn(
                *const int16_t,
                *mut int32_t,
                core::ffi::c_int,
                TX_TYPE,
                core::ffi::c_int,
            ) -> (),
        >;
    if flags & HAS_SSE4_1 != 0 {
        av1_fwd_txfm2d_16x32 = Some(
            av1_fwd_txfm2d_16x32_sse4_1
                as unsafe extern "C-unwind" fn(
                    *const int16_t,
                    *mut int32_t,
                    core::ffi::c_int,
                    TX_TYPE,
                    core::ffi::c_int,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *const int16_t,
                    *mut int32_t,
                    core::ffi::c_int,
                    TX_TYPE,
                    core::ffi::c_int,
                ) -> (),
            >;
    }
    av1_fwd_txfm2d_16x4 = Some(
        av1_fwd_txfm2d_16x4_c
            as unsafe extern "C-unwind" fn(
                *const int16_t,
                *mut int32_t,
                core::ffi::c_int,
                TX_TYPE,
                core::ffi::c_int,
            ) -> (),
    )
        as Option<
            unsafe extern "C-unwind" fn(
                *const int16_t,
                *mut int32_t,
                core::ffi::c_int,
                TX_TYPE,
                core::ffi::c_int,
            ) -> (),
        >;
    if flags & HAS_SSE4_1 != 0 {
        av1_fwd_txfm2d_16x4 = Some(
            av1_fwd_txfm2d_16x4_sse4_1
                as unsafe extern "C-unwind" fn(
                    *const int16_t,
                    *mut int32_t,
                    core::ffi::c_int,
                    TX_TYPE,
                    core::ffi::c_int,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *const int16_t,
                    *mut int32_t,
                    core::ffi::c_int,
                    TX_TYPE,
                    core::ffi::c_int,
                ) -> (),
            >;
    }
    av1_fwd_txfm2d_16x64 = Some(
        av1_fwd_txfm2d_16x64_c
            as unsafe extern "C-unwind" fn(
                *const int16_t,
                *mut int32_t,
                core::ffi::c_int,
                TX_TYPE,
                core::ffi::c_int,
            ) -> (),
    )
        as Option<
            unsafe extern "C-unwind" fn(
                *const int16_t,
                *mut int32_t,
                core::ffi::c_int,
                TX_TYPE,
                core::ffi::c_int,
            ) -> (),
        >;
    if flags & HAS_SSE4_1 != 0 {
        av1_fwd_txfm2d_16x64 = Some(
            av1_fwd_txfm2d_16x64_sse4_1
                as unsafe extern "C-unwind" fn(
                    *const int16_t,
                    *mut int32_t,
                    core::ffi::c_int,
                    TX_TYPE,
                    core::ffi::c_int,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *const int16_t,
                    *mut int32_t,
                    core::ffi::c_int,
                    TX_TYPE,
                    core::ffi::c_int,
                ) -> (),
            >;
    }
    av1_fwd_txfm2d_16x8 = Some(
        av1_fwd_txfm2d_16x8_c
            as unsafe extern "C-unwind" fn(
                *const int16_t,
                *mut int32_t,
                core::ffi::c_int,
                TX_TYPE,
                core::ffi::c_int,
            ) -> (),
    )
        as Option<
            unsafe extern "C-unwind" fn(
                *const int16_t,
                *mut int32_t,
                core::ffi::c_int,
                TX_TYPE,
                core::ffi::c_int,
            ) -> (),
        >;
    if flags & HAS_SSE4_1 != 0 {
        av1_fwd_txfm2d_16x8 = Some(
            av1_fwd_txfm2d_16x8_sse4_1
                as unsafe extern "C-unwind" fn(
                    *const int16_t,
                    *mut int32_t,
                    core::ffi::c_int,
                    TX_TYPE,
                    core::ffi::c_int,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *const int16_t,
                    *mut int32_t,
                    core::ffi::c_int,
                    TX_TYPE,
                    core::ffi::c_int,
                ) -> (),
            >;
    }
    if flags & HAS_AVX2 != 0 {
        av1_fwd_txfm2d_16x8 = Some(
            av1_fwd_txfm2d_16x8_avx2
                as unsafe extern "C-unwind" fn(
                    *const int16_t,
                    *mut int32_t,
                    core::ffi::c_int,
                    TX_TYPE,
                    core::ffi::c_int,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *const int16_t,
                    *mut int32_t,
                    core::ffi::c_int,
                    TX_TYPE,
                    core::ffi::c_int,
                ) -> (),
            >;
    }
    av1_fwd_txfm2d_32x16 = Some(
        av1_fwd_txfm2d_32x16_c
            as unsafe extern "C-unwind" fn(
                *const int16_t,
                *mut int32_t,
                core::ffi::c_int,
                TX_TYPE,
                core::ffi::c_int,
            ) -> (),
    )
        as Option<
            unsafe extern "C-unwind" fn(
                *const int16_t,
                *mut int32_t,
                core::ffi::c_int,
                TX_TYPE,
                core::ffi::c_int,
            ) -> (),
        >;
    if flags & HAS_SSE4_1 != 0 {
        av1_fwd_txfm2d_32x16 = Some(
            av1_fwd_txfm2d_32x16_sse4_1
                as unsafe extern "C-unwind" fn(
                    *const int16_t,
                    *mut int32_t,
                    core::ffi::c_int,
                    TX_TYPE,
                    core::ffi::c_int,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *const int16_t,
                    *mut int32_t,
                    core::ffi::c_int,
                    TX_TYPE,
                    core::ffi::c_int,
                ) -> (),
            >;
    }
    av1_fwd_txfm2d_32x32 = Some(
        av1_fwd_txfm2d_32x32_c
            as unsafe extern "C-unwind" fn(
                *const int16_t,
                *mut int32_t,
                core::ffi::c_int,
                TX_TYPE,
                core::ffi::c_int,
            ) -> (),
    )
        as Option<
            unsafe extern "C-unwind" fn(
                *const int16_t,
                *mut int32_t,
                core::ffi::c_int,
                TX_TYPE,
                core::ffi::c_int,
            ) -> (),
        >;
    if flags & HAS_SSE4_1 != 0 {
        av1_fwd_txfm2d_32x32 = Some(
            av1_fwd_txfm2d_32x32_sse4_1
                as unsafe extern "C-unwind" fn(
                    *const int16_t,
                    *mut int32_t,
                    core::ffi::c_int,
                    TX_TYPE,
                    core::ffi::c_int,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *const int16_t,
                    *mut int32_t,
                    core::ffi::c_int,
                    TX_TYPE,
                    core::ffi::c_int,
                ) -> (),
            >;
    }
    if flags & HAS_AVX2 != 0 {
        av1_fwd_txfm2d_32x32 = Some(
            av1_fwd_txfm2d_32x32_avx2
                as unsafe extern "C-unwind" fn(
                    *const int16_t,
                    *mut int32_t,
                    core::ffi::c_int,
                    TX_TYPE,
                    core::ffi::c_int,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *const int16_t,
                    *mut int32_t,
                    core::ffi::c_int,
                    TX_TYPE,
                    core::ffi::c_int,
                ) -> (),
            >;
    }
    av1_fwd_txfm2d_32x64 = Some(
        av1_fwd_txfm2d_32x64_c
            as unsafe extern "C-unwind" fn(
                *const int16_t,
                *mut int32_t,
                core::ffi::c_int,
                TX_TYPE,
                core::ffi::c_int,
            ) -> (),
    )
        as Option<
            unsafe extern "C-unwind" fn(
                *const int16_t,
                *mut int32_t,
                core::ffi::c_int,
                TX_TYPE,
                core::ffi::c_int,
            ) -> (),
        >;
    if flags & HAS_SSE4_1 != 0 {
        av1_fwd_txfm2d_32x64 = Some(
            av1_fwd_txfm2d_32x64_sse4_1
                as unsafe extern "C-unwind" fn(
                    *const int16_t,
                    *mut int32_t,
                    core::ffi::c_int,
                    TX_TYPE,
                    core::ffi::c_int,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *const int16_t,
                    *mut int32_t,
                    core::ffi::c_int,
                    TX_TYPE,
                    core::ffi::c_int,
                ) -> (),
            >;
    }
    av1_fwd_txfm2d_32x8 = Some(
        av1_fwd_txfm2d_32x8_c
            as unsafe extern "C-unwind" fn(
                *const int16_t,
                *mut int32_t,
                core::ffi::c_int,
                TX_TYPE,
                core::ffi::c_int,
            ) -> (),
    )
        as Option<
            unsafe extern "C-unwind" fn(
                *const int16_t,
                *mut int32_t,
                core::ffi::c_int,
                TX_TYPE,
                core::ffi::c_int,
            ) -> (),
        >;
    if flags & HAS_SSE4_1 != 0 {
        av1_fwd_txfm2d_32x8 = Some(
            av1_fwd_txfm2d_32x8_sse4_1
                as unsafe extern "C-unwind" fn(
                    *const int16_t,
                    *mut int32_t,
                    core::ffi::c_int,
                    TX_TYPE,
                    core::ffi::c_int,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *const int16_t,
                    *mut int32_t,
                    core::ffi::c_int,
                    TX_TYPE,
                    core::ffi::c_int,
                ) -> (),
            >;
    }
    av1_fwd_txfm2d_4x16 = Some(
        av1_fwd_txfm2d_4x16_c
            as unsafe extern "C-unwind" fn(
                *const int16_t,
                *mut int32_t,
                core::ffi::c_int,
                TX_TYPE,
                core::ffi::c_int,
            ) -> (),
    )
        as Option<
            unsafe extern "C-unwind" fn(
                *const int16_t,
                *mut int32_t,
                core::ffi::c_int,
                TX_TYPE,
                core::ffi::c_int,
            ) -> (),
        >;
    if flags & HAS_SSE4_1 != 0 {
        av1_fwd_txfm2d_4x16 = Some(
            av1_fwd_txfm2d_4x16_sse4_1
                as unsafe extern "C-unwind" fn(
                    *const int16_t,
                    *mut int32_t,
                    core::ffi::c_int,
                    TX_TYPE,
                    core::ffi::c_int,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *const int16_t,
                    *mut int32_t,
                    core::ffi::c_int,
                    TX_TYPE,
                    core::ffi::c_int,
                ) -> (),
            >;
    }
    av1_fwd_txfm2d_4x4 = Some(
        av1_fwd_txfm2d_4x4_c
            as unsafe extern "C-unwind" fn(
                *const int16_t,
                *mut int32_t,
                core::ffi::c_int,
                TX_TYPE,
                core::ffi::c_int,
            ) -> (),
    )
        as Option<
            unsafe extern "C-unwind" fn(
                *const int16_t,
                *mut int32_t,
                core::ffi::c_int,
                TX_TYPE,
                core::ffi::c_int,
            ) -> (),
        >;
    if flags & HAS_SSE4_1 != 0 {
        av1_fwd_txfm2d_4x4 = Some(
            av1_fwd_txfm2d_4x4_sse4_1
                as unsafe extern "C-unwind" fn(
                    *const int16_t,
                    *mut int32_t,
                    core::ffi::c_int,
                    TX_TYPE,
                    core::ffi::c_int,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *const int16_t,
                    *mut int32_t,
                    core::ffi::c_int,
                    TX_TYPE,
                    core::ffi::c_int,
                ) -> (),
            >;
    }
    av1_fwd_txfm2d_4x8 = Some(
        av1_fwd_txfm2d_4x8_c
            as unsafe extern "C-unwind" fn(
                *const int16_t,
                *mut int32_t,
                core::ffi::c_int,
                TX_TYPE,
                core::ffi::c_int,
            ) -> (),
    )
        as Option<
            unsafe extern "C-unwind" fn(
                *const int16_t,
                *mut int32_t,
                core::ffi::c_int,
                TX_TYPE,
                core::ffi::c_int,
            ) -> (),
        >;
    if flags & HAS_SSE4_1 != 0 {
        av1_fwd_txfm2d_4x8 = Some(
            av1_fwd_txfm2d_4x8_sse4_1
                as unsafe extern "C-unwind" fn(
                    *const int16_t,
                    *mut int32_t,
                    core::ffi::c_int,
                    TX_TYPE,
                    core::ffi::c_int,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *const int16_t,
                    *mut int32_t,
                    core::ffi::c_int,
                    TX_TYPE,
                    core::ffi::c_int,
                ) -> (),
            >;
    }
    av1_fwd_txfm2d_64x16 = Some(
        av1_fwd_txfm2d_64x16_c
            as unsafe extern "C-unwind" fn(
                *const int16_t,
                *mut int32_t,
                core::ffi::c_int,
                TX_TYPE,
                core::ffi::c_int,
            ) -> (),
    )
        as Option<
            unsafe extern "C-unwind" fn(
                *const int16_t,
                *mut int32_t,
                core::ffi::c_int,
                TX_TYPE,
                core::ffi::c_int,
            ) -> (),
        >;
    if flags & HAS_SSE4_1 != 0 {
        av1_fwd_txfm2d_64x16 = Some(
            av1_fwd_txfm2d_64x16_sse4_1
                as unsafe extern "C-unwind" fn(
                    *const int16_t,
                    *mut int32_t,
                    core::ffi::c_int,
                    TX_TYPE,
                    core::ffi::c_int,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *const int16_t,
                    *mut int32_t,
                    core::ffi::c_int,
                    TX_TYPE,
                    core::ffi::c_int,
                ) -> (),
            >;
    }
    av1_fwd_txfm2d_64x32 = Some(
        av1_fwd_txfm2d_64x32_c
            as unsafe extern "C-unwind" fn(
                *const int16_t,
                *mut int32_t,
                core::ffi::c_int,
                TX_TYPE,
                core::ffi::c_int,
            ) -> (),
    )
        as Option<
            unsafe extern "C-unwind" fn(
                *const int16_t,
                *mut int32_t,
                core::ffi::c_int,
                TX_TYPE,
                core::ffi::c_int,
            ) -> (),
        >;
    if flags & HAS_SSE4_1 != 0 {
        av1_fwd_txfm2d_64x32 = Some(
            av1_fwd_txfm2d_64x32_sse4_1
                as unsafe extern "C-unwind" fn(
                    *const int16_t,
                    *mut int32_t,
                    core::ffi::c_int,
                    TX_TYPE,
                    core::ffi::c_int,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *const int16_t,
                    *mut int32_t,
                    core::ffi::c_int,
                    TX_TYPE,
                    core::ffi::c_int,
                ) -> (),
            >;
    }
    av1_fwd_txfm2d_64x64 = Some(
        av1_fwd_txfm2d_64x64_c
            as unsafe extern "C-unwind" fn(
                *const int16_t,
                *mut int32_t,
                core::ffi::c_int,
                TX_TYPE,
                core::ffi::c_int,
            ) -> (),
    )
        as Option<
            unsafe extern "C-unwind" fn(
                *const int16_t,
                *mut int32_t,
                core::ffi::c_int,
                TX_TYPE,
                core::ffi::c_int,
            ) -> (),
        >;
    if flags & HAS_SSE4_1 != 0 {
        av1_fwd_txfm2d_64x64 = Some(
            av1_fwd_txfm2d_64x64_sse4_1
                as unsafe extern "C-unwind" fn(
                    *const int16_t,
                    *mut int32_t,
                    core::ffi::c_int,
                    TX_TYPE,
                    core::ffi::c_int,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *const int16_t,
                    *mut int32_t,
                    core::ffi::c_int,
                    TX_TYPE,
                    core::ffi::c_int,
                ) -> (),
            >;
    }
    if flags & HAS_AVX2 != 0 {
        av1_fwd_txfm2d_64x64 = Some(
            av1_fwd_txfm2d_64x64_avx2
                as unsafe extern "C-unwind" fn(
                    *const int16_t,
                    *mut int32_t,
                    core::ffi::c_int,
                    TX_TYPE,
                    core::ffi::c_int,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *const int16_t,
                    *mut int32_t,
                    core::ffi::c_int,
                    TX_TYPE,
                    core::ffi::c_int,
                ) -> (),
            >;
    }
    av1_fwd_txfm2d_8x16 = Some(
        av1_fwd_txfm2d_8x16_c
            as unsafe extern "C-unwind" fn(
                *const int16_t,
                *mut int32_t,
                core::ffi::c_int,
                TX_TYPE,
                core::ffi::c_int,
            ) -> (),
    )
        as Option<
            unsafe extern "C-unwind" fn(
                *const int16_t,
                *mut int32_t,
                core::ffi::c_int,
                TX_TYPE,
                core::ffi::c_int,
            ) -> (),
        >;
    if flags & HAS_SSE4_1 != 0 {
        av1_fwd_txfm2d_8x16 = Some(
            av1_fwd_txfm2d_8x16_sse4_1
                as unsafe extern "C-unwind" fn(
                    *const int16_t,
                    *mut int32_t,
                    core::ffi::c_int,
                    TX_TYPE,
                    core::ffi::c_int,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *const int16_t,
                    *mut int32_t,
                    core::ffi::c_int,
                    TX_TYPE,
                    core::ffi::c_int,
                ) -> (),
            >;
    }
    if flags & HAS_AVX2 != 0 {
        av1_fwd_txfm2d_8x16 = Some(
            av1_fwd_txfm2d_8x16_avx2
                as unsafe extern "C-unwind" fn(
                    *const int16_t,
                    *mut int32_t,
                    core::ffi::c_int,
                    TX_TYPE,
                    core::ffi::c_int,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *const int16_t,
                    *mut int32_t,
                    core::ffi::c_int,
                    TX_TYPE,
                    core::ffi::c_int,
                ) -> (),
            >;
    }
    av1_fwd_txfm2d_8x32 = Some(
        av1_fwd_txfm2d_8x32_c
            as unsafe extern "C-unwind" fn(
                *const int16_t,
                *mut int32_t,
                core::ffi::c_int,
                TX_TYPE,
                core::ffi::c_int,
            ) -> (),
    )
        as Option<
            unsafe extern "C-unwind" fn(
                *const int16_t,
                *mut int32_t,
                core::ffi::c_int,
                TX_TYPE,
                core::ffi::c_int,
            ) -> (),
        >;
    if flags & HAS_SSE4_1 != 0 {
        av1_fwd_txfm2d_8x32 = Some(
            av1_fwd_txfm2d_8x32_sse4_1
                as unsafe extern "C-unwind" fn(
                    *const int16_t,
                    *mut int32_t,
                    core::ffi::c_int,
                    TX_TYPE,
                    core::ffi::c_int,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *const int16_t,
                    *mut int32_t,
                    core::ffi::c_int,
                    TX_TYPE,
                    core::ffi::c_int,
                ) -> (),
            >;
    }
    av1_fwd_txfm2d_8x4 = Some(
        av1_fwd_txfm2d_8x4_c
            as unsafe extern "C-unwind" fn(
                *const int16_t,
                *mut int32_t,
                core::ffi::c_int,
                TX_TYPE,
                core::ffi::c_int,
            ) -> (),
    )
        as Option<
            unsafe extern "C-unwind" fn(
                *const int16_t,
                *mut int32_t,
                core::ffi::c_int,
                TX_TYPE,
                core::ffi::c_int,
            ) -> (),
        >;
    if flags & HAS_SSE4_1 != 0 {
        av1_fwd_txfm2d_8x4 = Some(
            av1_fwd_txfm2d_8x4_sse4_1
                as unsafe extern "C-unwind" fn(
                    *const int16_t,
                    *mut int32_t,
                    core::ffi::c_int,
                    TX_TYPE,
                    core::ffi::c_int,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *const int16_t,
                    *mut int32_t,
                    core::ffi::c_int,
                    TX_TYPE,
                    core::ffi::c_int,
                ) -> (),
            >;
    }
    av1_fwd_txfm2d_8x8 = Some(
        av1_fwd_txfm2d_8x8_c
            as unsafe extern "C-unwind" fn(
                *const int16_t,
                *mut int32_t,
                core::ffi::c_int,
                TX_TYPE,
                core::ffi::c_int,
            ) -> (),
    )
        as Option<
            unsafe extern "C-unwind" fn(
                *const int16_t,
                *mut int32_t,
                core::ffi::c_int,
                TX_TYPE,
                core::ffi::c_int,
            ) -> (),
        >;
    if flags & HAS_SSE4_1 != 0 {
        av1_fwd_txfm2d_8x8 = Some(
            av1_fwd_txfm2d_8x8_sse4_1
                as unsafe extern "C-unwind" fn(
                    *const int16_t,
                    *mut int32_t,
                    core::ffi::c_int,
                    TX_TYPE,
                    core::ffi::c_int,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *const int16_t,
                    *mut int32_t,
                    core::ffi::c_int,
                    TX_TYPE,
                    core::ffi::c_int,
                ) -> (),
            >;
    }
    if flags & HAS_AVX2 != 0 {
        av1_fwd_txfm2d_8x8 = Some(
            av1_fwd_txfm2d_8x8_avx2
                as unsafe extern "C-unwind" fn(
                    *const int16_t,
                    *mut int32_t,
                    core::ffi::c_int,
                    TX_TYPE,
                    core::ffi::c_int,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *const int16_t,
                    *mut int32_t,
                    core::ffi::c_int,
                    TX_TYPE,
                    core::ffi::c_int,
                ) -> (),
            >;
    }
    av1_fwht4x4 = Some(
        av1_fwht4x4_c
            as unsafe extern "C-unwind" fn(
                *const int16_t,
                *mut tran_low_t,
                core::ffi::c_int,
            ) -> (),
    )
        as Option<
            unsafe extern "C-unwind" fn(*const int16_t, *mut tran_low_t, core::ffi::c_int) -> (),
        >;
    if flags & HAS_SSE4_1 != 0 {
        av1_fwht4x4 = Some(
            av1_fwht4x4_sse4_1
                as unsafe extern "C-unwind" fn(
                    *const int16_t,
                    *mut tran_low_t,
                    core::ffi::c_int,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *const int16_t,
                    *mut tran_low_t,
                    core::ffi::c_int,
                ) -> (),
            >;
    }
    av1_get_horver_correlation_full = Some(
        av1_get_horver_correlation_full_c
            as unsafe extern "C-unwind" fn(
                *const int16_t,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                *mut core::ffi::c_float,
                *mut core::ffi::c_float,
            ) -> (),
    )
        as Option<
            unsafe extern "C-unwind" fn(
                *const int16_t,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                *mut core::ffi::c_float,
                *mut core::ffi::c_float,
            ) -> (),
        >;
    if flags & HAS_SSE4_1 != 0 {
        av1_get_horver_correlation_full = Some(
            av1_get_horver_correlation_full_sse4_1
                as unsafe extern "C-unwind" fn(
                    *const int16_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    *mut core::ffi::c_float,
                    *mut core::ffi::c_float,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *const int16_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    *mut core::ffi::c_float,
                    *mut core::ffi::c_float,
                ) -> (),
            >;
    }
    if flags & HAS_AVX2 != 0 {
        av1_get_horver_correlation_full = Some(
            av1_get_horver_correlation_full_avx2
                as unsafe extern "C-unwind" fn(
                    *const int16_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    *mut core::ffi::c_float,
                    *mut core::ffi::c_float,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *const int16_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    *mut core::ffi::c_float,
                    *mut core::ffi::c_float,
                ) -> (),
            >;
    }
    av1_get_nz_map_contexts = Some(
        av1_get_nz_map_contexts_c
            as unsafe extern "C-unwind" fn(
                *const uint8_t,
                *const int16_t,
                core::ffi::c_int,
                TX_SIZE,
                TX_CLASS,
                *mut int8_t,
            ) -> (),
    )
        as Option<
            unsafe extern "C-unwind" fn(
                *const uint8_t,
                *const int16_t,
                core::ffi::c_int,
                TX_SIZE,
                TX_CLASS,
                *mut int8_t,
            ) -> (),
        >;
    if flags & HAS_SSE2 != 0 {
        av1_get_nz_map_contexts = Some(
            av1_get_nz_map_contexts_sse2
                as unsafe extern "C-unwind" fn(
                    *const uint8_t,
                    *const int16_t,
                    core::ffi::c_int,
                    TX_SIZE,
                    TX_CLASS,
                    *mut int8_t,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *const uint8_t,
                    *const int16_t,
                    core::ffi::c_int,
                    TX_SIZE,
                    TX_CLASS,
                    *mut int8_t,
                ) -> (),
            >;
    }
    av1_highbd_block_error = Some(
        av1_highbd_block_error_c
            as unsafe extern "C-unwind" fn(
                *const tran_low_t,
                *const tran_low_t,
                intptr_t,
                *mut int64_t,
                core::ffi::c_int,
            ) -> int64_t,
    )
        as Option<
            unsafe extern "C-unwind" fn(
                *const tran_low_t,
                *const tran_low_t,
                intptr_t,
                *mut int64_t,
                core::ffi::c_int,
            ) -> int64_t,
        >;
    if flags & HAS_AVX2 != 0 {
        av1_highbd_block_error = Some(
            av1_highbd_block_error_avx2
                as unsafe extern "C-unwind" fn(
                    *const tran_low_t,
                    *const tran_low_t,
                    intptr_t,
                    *mut int64_t,
                    core::ffi::c_int,
                ) -> int64_t,
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *const tran_low_t,
                    *const tran_low_t,
                    intptr_t,
                    *mut int64_t,
                    core::ffi::c_int,
                ) -> int64_t,
            >;
    }
    av1_highbd_dr_prediction_z1 = Some(
        av1_highbd_dr_prediction_z1_c
            as unsafe extern "C-unwind" fn(
                *mut uint16_t,
                ptrdiff_t,
                core::ffi::c_int,
                core::ffi::c_int,
                *const uint16_t,
                *const uint16_t,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
            ) -> (),
    )
        as Option<
            unsafe extern "C-unwind" fn(
                *mut uint16_t,
                ptrdiff_t,
                core::ffi::c_int,
                core::ffi::c_int,
                *const uint16_t,
                *const uint16_t,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
            ) -> (),
        >;
    if flags & HAS_AVX2 != 0 {
        av1_highbd_dr_prediction_z1 = Some(
            av1_highbd_dr_prediction_z1_avx2
                as unsafe extern "C-unwind" fn(
                    *mut uint16_t,
                    ptrdiff_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    *const uint16_t,
                    *const uint16_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *mut uint16_t,
                    ptrdiff_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    *const uint16_t,
                    *const uint16_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                ) -> (),
            >;
    }
    av1_highbd_dr_prediction_z2 = Some(
        av1_highbd_dr_prediction_z2_c
            as unsafe extern "C-unwind" fn(
                *mut uint16_t,
                ptrdiff_t,
                core::ffi::c_int,
                core::ffi::c_int,
                *const uint16_t,
                *const uint16_t,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
            ) -> (),
    )
        as Option<
            unsafe extern "C-unwind" fn(
                *mut uint16_t,
                ptrdiff_t,
                core::ffi::c_int,
                core::ffi::c_int,
                *const uint16_t,
                *const uint16_t,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
            ) -> (),
        >;
    if flags & HAS_AVX2 != 0 {
        av1_highbd_dr_prediction_z2 = Some(
            av1_highbd_dr_prediction_z2_avx2
                as unsafe extern "C-unwind" fn(
                    *mut uint16_t,
                    ptrdiff_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    *const uint16_t,
                    *const uint16_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *mut uint16_t,
                    ptrdiff_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    *const uint16_t,
                    *const uint16_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                ) -> (),
            >;
    }
    av1_highbd_dr_prediction_z3 = Some(
        av1_highbd_dr_prediction_z3_c
            as unsafe extern "C-unwind" fn(
                *mut uint16_t,
                ptrdiff_t,
                core::ffi::c_int,
                core::ffi::c_int,
                *const uint16_t,
                *const uint16_t,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
            ) -> (),
    )
        as Option<
            unsafe extern "C-unwind" fn(
                *mut uint16_t,
                ptrdiff_t,
                core::ffi::c_int,
                core::ffi::c_int,
                *const uint16_t,
                *const uint16_t,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
            ) -> (),
        >;
    if flags & HAS_AVX2 != 0 {
        av1_highbd_dr_prediction_z3 = Some(
            av1_highbd_dr_prediction_z3_avx2
                as unsafe extern "C-unwind" fn(
                    *mut uint16_t,
                    ptrdiff_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    *const uint16_t,
                    *const uint16_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *mut uint16_t,
                    ptrdiff_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    *const uint16_t,
                    *const uint16_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                ) -> (),
            >;
    }
    av1_highbd_filter_intra_edge = Some(
        av1_highbd_filter_intra_edge_c
            as unsafe extern "C-unwind" fn(
                *mut uint16_t,
                core::ffi::c_int,
                core::ffi::c_int,
            ) -> (),
    )
        as Option<
            unsafe extern "C-unwind" fn(*mut uint16_t, core::ffi::c_int, core::ffi::c_int) -> (),
        >;
    if flags & HAS_SSE4_1 != 0 {
        av1_highbd_filter_intra_edge = Some(
            av1_highbd_filter_intra_edge_sse4_1
                as unsafe extern "C-unwind" fn(
                    *mut uint16_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *mut uint16_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                ) -> (),
            >;
    }
    av1_highbd_inv_txfm_add = Some(
        av1_highbd_inv_txfm_add_c
            as unsafe extern "C-unwind" fn(
                *const tran_low_t,
                *mut uint8_t,
                core::ffi::c_int,
                *const TxfmParam,
            ) -> (),
    )
        as Option<
            unsafe extern "C-unwind" fn(
                *const tran_low_t,
                *mut uint8_t,
                core::ffi::c_int,
                *const TxfmParam,
            ) -> (),
        >;
    if flags & HAS_SSE4_1 != 0 {
        av1_highbd_inv_txfm_add = Some(
            av1_highbd_inv_txfm_add_sse4_1
                as unsafe extern "C-unwind" fn(
                    *const tran_low_t,
                    *mut uint8_t,
                    core::ffi::c_int,
                    *const TxfmParam,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *const tran_low_t,
                    *mut uint8_t,
                    core::ffi::c_int,
                    *const TxfmParam,
                ) -> (),
            >;
    }
    if flags & HAS_AVX2 != 0 {
        av1_highbd_inv_txfm_add = Some(
            av1_highbd_inv_txfm_add_avx2
                as unsafe extern "C-unwind" fn(
                    *const tran_low_t,
                    *mut uint8_t,
                    core::ffi::c_int,
                    *const TxfmParam,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *const tran_low_t,
                    *mut uint8_t,
                    core::ffi::c_int,
                    *const TxfmParam,
                ) -> (),
            >;
    }
    av1_highbd_quantize_fp = Some(
        av1_highbd_quantize_fp_c
            as unsafe extern "C-unwind" fn(
                *const tran_low_t,
                intptr_t,
                *const int16_t,
                *const int16_t,
                *const int16_t,
                *const int16_t,
                *mut tran_low_t,
                *mut tran_low_t,
                *const int16_t,
                *mut uint16_t,
                *const int16_t,
                *const int16_t,
                core::ffi::c_int,
            ) -> (),
    )
        as Option<
            unsafe extern "C-unwind" fn(
                *const tran_low_t,
                intptr_t,
                *const int16_t,
                *const int16_t,
                *const int16_t,
                *const int16_t,
                *mut tran_low_t,
                *mut tran_low_t,
                *const int16_t,
                *mut uint16_t,
                *const int16_t,
                *const int16_t,
                core::ffi::c_int,
            ) -> (),
        >;
    if flags & HAS_SSE4_1 != 0 {
        av1_highbd_quantize_fp = Some(
            av1_highbd_quantize_fp_sse4_1
                as unsafe extern "C-unwind" fn(
                    *const tran_low_t,
                    intptr_t,
                    *const int16_t,
                    *const int16_t,
                    *const int16_t,
                    *const int16_t,
                    *mut tran_low_t,
                    *mut tran_low_t,
                    *const int16_t,
                    *mut uint16_t,
                    *const int16_t,
                    *const int16_t,
                    core::ffi::c_int,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *const tran_low_t,
                    intptr_t,
                    *const int16_t,
                    *const int16_t,
                    *const int16_t,
                    *const int16_t,
                    *mut tran_low_t,
                    *mut tran_low_t,
                    *const int16_t,
                    *mut uint16_t,
                    *const int16_t,
                    *const int16_t,
                    core::ffi::c_int,
                ) -> (),
            >;
    }
    if flags & HAS_AVX2 != 0 {
        av1_highbd_quantize_fp = Some(
            av1_highbd_quantize_fp_avx2
                as unsafe extern "C-unwind" fn(
                    *const tran_low_t,
                    intptr_t,
                    *const int16_t,
                    *const int16_t,
                    *const int16_t,
                    *const int16_t,
                    *mut tran_low_t,
                    *mut tran_low_t,
                    *const int16_t,
                    *mut uint16_t,
                    *const int16_t,
                    *const int16_t,
                    core::ffi::c_int,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *const tran_low_t,
                    intptr_t,
                    *const int16_t,
                    *const int16_t,
                    *const int16_t,
                    *const int16_t,
                    *mut tran_low_t,
                    *mut tran_low_t,
                    *const int16_t,
                    *mut uint16_t,
                    *const int16_t,
                    *const int16_t,
                    core::ffi::c_int,
                ) -> (),
            >;
    }
    av1_highbd_upsample_intra_edge = Some(
        av1_highbd_upsample_intra_edge_c
            as unsafe extern "C-unwind" fn(
                *mut uint16_t,
                core::ffi::c_int,
                core::ffi::c_int,
            ) -> (),
    )
        as Option<
            unsafe extern "C-unwind" fn(*mut uint16_t, core::ffi::c_int, core::ffi::c_int) -> (),
        >;
    if flags & HAS_SSE4_1 != 0 {
        av1_highbd_upsample_intra_edge = Some(
            av1_highbd_upsample_intra_edge_sse4_1
                as unsafe extern "C-unwind" fn(
                    *mut uint16_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *mut uint16_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                ) -> (),
            >;
    }
    av1_highbd_wiener_convolve_add_src = Some(
        av1_highbd_wiener_convolve_add_src_c
            as unsafe extern "C-unwind" fn(
                *const uint8_t,
                ptrdiff_t,
                *mut uint8_t,
                ptrdiff_t,
                *const int16_t,
                core::ffi::c_int,
                *const int16_t,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                *const WienerConvolveParams,
                core::ffi::c_int,
            ) -> (),
    )
        as Option<
            unsafe extern "C-unwind" fn(
                *const uint8_t,
                ptrdiff_t,
                *mut uint8_t,
                ptrdiff_t,
                *const int16_t,
                core::ffi::c_int,
                *const int16_t,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                *const WienerConvolveParams,
                core::ffi::c_int,
            ) -> (),
        >;
    if flags & HAS_SSSE3 != 0 {
        av1_highbd_wiener_convolve_add_src = Some(
            av1_highbd_wiener_convolve_add_src_ssse3
                as unsafe extern "C-unwind" fn(
                    *const uint8_t,
                    ptrdiff_t,
                    *mut uint8_t,
                    ptrdiff_t,
                    *const int16_t,
                    core::ffi::c_int,
                    *const int16_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    *const WienerConvolveParams,
                    core::ffi::c_int,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *const uint8_t,
                    ptrdiff_t,
                    *mut uint8_t,
                    ptrdiff_t,
                    *const int16_t,
                    core::ffi::c_int,
                    *const int16_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    *const WienerConvolveParams,
                    core::ffi::c_int,
                ) -> (),
            >;
    }
    if flags & HAS_AVX2 != 0 {
        av1_highbd_wiener_convolve_add_src = Some(
            av1_highbd_wiener_convolve_add_src_avx2
                as unsafe extern "C-unwind" fn(
                    *const uint8_t,
                    ptrdiff_t,
                    *mut uint8_t,
                    ptrdiff_t,
                    *const int16_t,
                    core::ffi::c_int,
                    *const int16_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    *const WienerConvolveParams,
                    core::ffi::c_int,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *const uint8_t,
                    ptrdiff_t,
                    *mut uint8_t,
                    ptrdiff_t,
                    *const int16_t,
                    core::ffi::c_int,
                    *const int16_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    *const WienerConvolveParams,
                    core::ffi::c_int,
                ) -> (),
            >;
    }
    av1_interp_cubic_rate_dist = Some(
        av1_interp_cubic_rate_dist_c
            as unsafe extern "C-unwind" fn(
                *const core::ffi::c_double,
                *const core::ffi::c_double,
                core::ffi::c_double,
                *mut core::ffi::c_double,
            ) -> (),
    )
        as Option<
            unsafe extern "C-unwind" fn(
                *const core::ffi::c_double,
                *const core::ffi::c_double,
                core::ffi::c_double,
                *mut core::ffi::c_double,
            ) -> (),
        >;
    if flags & HAS_SSE2 != 0 {
        av1_interp_cubic_rate_dist = Some(
            av1_interp_cubic_rate_dist_sse2
                as unsafe extern "C-unwind" fn(
                    *const core::ffi::c_double,
                    *const core::ffi::c_double,
                    core::ffi::c_double,
                    *mut core::ffi::c_double,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *const core::ffi::c_double,
                    *const core::ffi::c_double,
                    core::ffi::c_double,
                    *mut core::ffi::c_double,
                ) -> (),
            >;
    }
    av1_inv_txfm_add = Some(
        av1_inv_txfm_add_c
            as unsafe extern "C-unwind" fn(
                *const tran_low_t,
                *mut uint8_t,
                core::ffi::c_int,
                *const TxfmParam,
            ) -> (),
    )
        as Option<
            unsafe extern "C-unwind" fn(
                *const tran_low_t,
                *mut uint8_t,
                core::ffi::c_int,
                *const TxfmParam,
            ) -> (),
        >;
    if flags & HAS_SSSE3 != 0 {
        av1_inv_txfm_add = Some(
            av1_inv_txfm_add_ssse3
                as unsafe extern "C-unwind" fn(
                    *const tran_low_t,
                    *mut uint8_t,
                    core::ffi::c_int,
                    *const TxfmParam,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *const tran_low_t,
                    *mut uint8_t,
                    core::ffi::c_int,
                    *const TxfmParam,
                ) -> (),
            >;
    }
    if flags & HAS_AVX2 != 0 {
        av1_inv_txfm_add = Some(
            av1_inv_txfm_add_avx2
                as unsafe extern "C-unwind" fn(
                    *const tran_low_t,
                    *mut uint8_t,
                    core::ffi::c_int,
                    *const TxfmParam,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *const tran_low_t,
                    *mut uint8_t,
                    core::ffi::c_int,
                    *const TxfmParam,
                ) -> (),
            >;
    }
    av1_lowbd_fwd_txfm = Some(
        av1_lowbd_fwd_txfm_c
            as unsafe extern "C-unwind" fn(
                *const int16_t,
                *mut tran_low_t,
                core::ffi::c_int,
                *mut TxfmParam,
            ) -> (),
    )
        as Option<
            unsafe extern "C-unwind" fn(
                *const int16_t,
                *mut tran_low_t,
                core::ffi::c_int,
                *mut TxfmParam,
            ) -> (),
        >;
    if flags & HAS_SSE4_1 != 0 {
        av1_lowbd_fwd_txfm = Some(
            av1_lowbd_fwd_txfm_sse4_1
                as unsafe extern "C-unwind" fn(
                    *const int16_t,
                    *mut tran_low_t,
                    core::ffi::c_int,
                    *mut TxfmParam,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *const int16_t,
                    *mut tran_low_t,
                    core::ffi::c_int,
                    *mut TxfmParam,
                ) -> (),
            >;
    }
    if flags & HAS_AVX2 != 0 {
        av1_lowbd_fwd_txfm = Some(
            av1_lowbd_fwd_txfm_avx2
                as unsafe extern "C-unwind" fn(
                    *const int16_t,
                    *mut tran_low_t,
                    core::ffi::c_int,
                    *mut TxfmParam,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *const int16_t,
                    *mut tran_low_t,
                    core::ffi::c_int,
                    *mut TxfmParam,
                ) -> (),
            >;
    }
    av1_nn_fast_softmax_16 = Some(
        av1_nn_fast_softmax_16_c
            as unsafe extern "C-unwind" fn(
                *const core::ffi::c_float,
                *mut core::ffi::c_float,
            ) -> (),
    )
        as Option<
            unsafe extern "C-unwind" fn(
                *const core::ffi::c_float,
                *mut core::ffi::c_float,
            ) -> (),
        >;
    if flags & HAS_SSE3 != 0 {
        av1_nn_fast_softmax_16 = Some(
            av1_nn_fast_softmax_16_sse3
                as unsafe extern "C-unwind" fn(
                    *const core::ffi::c_float,
                    *mut core::ffi::c_float,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *const core::ffi::c_float,
                    *mut core::ffi::c_float,
                ) -> (),
            >;
    }
    av1_nn_predict = Some(
        av1_nn_predict_c
            as unsafe extern "C-unwind" fn(
                *const core::ffi::c_float,
                *const NN_CONFIG,
                core::ffi::c_int,
                *mut core::ffi::c_float,
            ) -> (),
    )
        as Option<
            unsafe extern "C-unwind" fn(
                *const core::ffi::c_float,
                *const NN_CONFIG,
                core::ffi::c_int,
                *mut core::ffi::c_float,
            ) -> (),
        >;
    if flags & HAS_SSE3 != 0 {
        av1_nn_predict = Some(
            av1_nn_predict_sse3
                as unsafe extern "C-unwind" fn(
                    *const core::ffi::c_float,
                    *const NN_CONFIG,
                    core::ffi::c_int,
                    *mut core::ffi::c_float,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *const core::ffi::c_float,
                    *const NN_CONFIG,
                    core::ffi::c_int,
                    *mut core::ffi::c_float,
                ) -> (),
            >;
    }
    if flags & HAS_AVX2 != 0 {
        av1_nn_predict = Some(
            av1_nn_predict_avx2
                as unsafe extern "C-unwind" fn(
                    *const core::ffi::c_float,
                    *const NN_CONFIG,
                    core::ffi::c_int,
                    *mut core::ffi::c_float,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *const core::ffi::c_float,
                    *const NN_CONFIG,
                    core::ffi::c_int,
                    *mut core::ffi::c_float,
                ) -> (),
            >;
    }
    av1_quantize_fp = Some(
        av1_quantize_fp_c
            as unsafe extern "C-unwind" fn(
                *const tran_low_t,
                intptr_t,
                *const int16_t,
                *const int16_t,
                *const int16_t,
                *const int16_t,
                *mut tran_low_t,
                *mut tran_low_t,
                *const int16_t,
                *mut uint16_t,
                *const int16_t,
                *const int16_t,
            ) -> (),
    )
        as Option<
            unsafe extern "C-unwind" fn(
                *const tran_low_t,
                intptr_t,
                *const int16_t,
                *const int16_t,
                *const int16_t,
                *const int16_t,
                *mut tran_low_t,
                *mut tran_low_t,
                *const int16_t,
                *mut uint16_t,
                *const int16_t,
                *const int16_t,
            ) -> (),
        >;
    if flags & HAS_SSE2 != 0 {
        av1_quantize_fp = Some(
            av1_quantize_fp_sse2
                as unsafe extern "C-unwind" fn(
                    *const tran_low_t,
                    intptr_t,
                    *const int16_t,
                    *const int16_t,
                    *const int16_t,
                    *const int16_t,
                    *mut tran_low_t,
                    *mut tran_low_t,
                    *const int16_t,
                    *mut uint16_t,
                    *const int16_t,
                    *const int16_t,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *const tran_low_t,
                    intptr_t,
                    *const int16_t,
                    *const int16_t,
                    *const int16_t,
                    *const int16_t,
                    *mut tran_low_t,
                    *mut tran_low_t,
                    *const int16_t,
                    *mut uint16_t,
                    *const int16_t,
                    *const int16_t,
                ) -> (),
            >;
    }
    if flags & HAS_AVX2 != 0 {
        av1_quantize_fp = Some(
            av1_quantize_fp_avx2
                as unsafe extern "C-unwind" fn(
                    *const tran_low_t,
                    intptr_t,
                    *const int16_t,
                    *const int16_t,
                    *const int16_t,
                    *const int16_t,
                    *mut tran_low_t,
                    *mut tran_low_t,
                    *const int16_t,
                    *mut uint16_t,
                    *const int16_t,
                    *const int16_t,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *const tran_low_t,
                    intptr_t,
                    *const int16_t,
                    *const int16_t,
                    *const int16_t,
                    *const int16_t,
                    *mut tran_low_t,
                    *mut tran_low_t,
                    *const int16_t,
                    *mut uint16_t,
                    *const int16_t,
                    *const int16_t,
                ) -> (),
            >;
    }
    av1_quantize_fp_32x32 = Some(
        av1_quantize_fp_32x32_c
            as unsafe extern "C-unwind" fn(
                *const tran_low_t,
                intptr_t,
                *const int16_t,
                *const int16_t,
                *const int16_t,
                *const int16_t,
                *mut tran_low_t,
                *mut tran_low_t,
                *const int16_t,
                *mut uint16_t,
                *const int16_t,
                *const int16_t,
            ) -> (),
    )
        as Option<
            unsafe extern "C-unwind" fn(
                *const tran_low_t,
                intptr_t,
                *const int16_t,
                *const int16_t,
                *const int16_t,
                *const int16_t,
                *mut tran_low_t,
                *mut tran_low_t,
                *const int16_t,
                *mut uint16_t,
                *const int16_t,
                *const int16_t,
            ) -> (),
        >;
    if flags & HAS_AVX2 != 0 {
        av1_quantize_fp_32x32 = Some(
            av1_quantize_fp_32x32_avx2
                as unsafe extern "C-unwind" fn(
                    *const tran_low_t,
                    intptr_t,
                    *const int16_t,
                    *const int16_t,
                    *const int16_t,
                    *const int16_t,
                    *mut tran_low_t,
                    *mut tran_low_t,
                    *const int16_t,
                    *mut uint16_t,
                    *const int16_t,
                    *const int16_t,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *const tran_low_t,
                    intptr_t,
                    *const int16_t,
                    *const int16_t,
                    *const int16_t,
                    *const int16_t,
                    *mut tran_low_t,
                    *mut tran_low_t,
                    *const int16_t,
                    *mut uint16_t,
                    *const int16_t,
                    *const int16_t,
                ) -> (),
            >;
    }
    av1_quantize_fp_64x64 = Some(
        av1_quantize_fp_64x64_c
            as unsafe extern "C-unwind" fn(
                *const tran_low_t,
                intptr_t,
                *const int16_t,
                *const int16_t,
                *const int16_t,
                *const int16_t,
                *mut tran_low_t,
                *mut tran_low_t,
                *const int16_t,
                *mut uint16_t,
                *const int16_t,
                *const int16_t,
            ) -> (),
    )
        as Option<
            unsafe extern "C-unwind" fn(
                *const tran_low_t,
                intptr_t,
                *const int16_t,
                *const int16_t,
                *const int16_t,
                *const int16_t,
                *mut tran_low_t,
                *mut tran_low_t,
                *const int16_t,
                *mut uint16_t,
                *const int16_t,
                *const int16_t,
            ) -> (),
        >;
    if flags & HAS_AVX2 != 0 {
        av1_quantize_fp_64x64 = Some(
            av1_quantize_fp_64x64_avx2
                as unsafe extern "C-unwind" fn(
                    *const tran_low_t,
                    intptr_t,
                    *const int16_t,
                    *const int16_t,
                    *const int16_t,
                    *const int16_t,
                    *mut tran_low_t,
                    *mut tran_low_t,
                    *const int16_t,
                    *mut uint16_t,
                    *const int16_t,
                    *const int16_t,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *const tran_low_t,
                    intptr_t,
                    *const int16_t,
                    *const int16_t,
                    *const int16_t,
                    *const int16_t,
                    *mut tran_low_t,
                    *mut tran_low_t,
                    *const int16_t,
                    *mut uint16_t,
                    *const int16_t,
                    *const int16_t,
                ) -> (),
            >;
    }
    av1_quantize_lp = Some(
        av1_quantize_lp_c
            as unsafe extern "C-unwind" fn(
                *const int16_t,
                intptr_t,
                *const int16_t,
                *const int16_t,
                *mut int16_t,
                *mut int16_t,
                *const int16_t,
                *mut uint16_t,
                *const int16_t,
                *const int16_t,
            ) -> (),
    )
        as Option<
            unsafe extern "C-unwind" fn(
                *const int16_t,
                intptr_t,
                *const int16_t,
                *const int16_t,
                *mut int16_t,
                *mut int16_t,
                *const int16_t,
                *mut uint16_t,
                *const int16_t,
                *const int16_t,
            ) -> (),
        >;
    if flags & HAS_SSE2 != 0 {
        av1_quantize_lp = Some(
            av1_quantize_lp_sse2
                as unsafe extern "C-unwind" fn(
                    *const int16_t,
                    intptr_t,
                    *const int16_t,
                    *const int16_t,
                    *mut int16_t,
                    *mut int16_t,
                    *const int16_t,
                    *mut uint16_t,
                    *const int16_t,
                    *const int16_t,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *const int16_t,
                    intptr_t,
                    *const int16_t,
                    *const int16_t,
                    *mut int16_t,
                    *mut int16_t,
                    *const int16_t,
                    *mut uint16_t,
                    *const int16_t,
                    *const int16_t,
                ) -> (),
            >;
    }
    if flags & HAS_AVX2 != 0 {
        av1_quantize_lp = Some(
            av1_quantize_lp_avx2
                as unsafe extern "C-unwind" fn(
                    *const int16_t,
                    intptr_t,
                    *const int16_t,
                    *const int16_t,
                    *mut int16_t,
                    *mut int16_t,
                    *const int16_t,
                    *mut uint16_t,
                    *const int16_t,
                    *const int16_t,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *const int16_t,
                    intptr_t,
                    *const int16_t,
                    *const int16_t,
                    *mut int16_t,
                    *mut int16_t,
                    *const int16_t,
                    *mut uint16_t,
                    *const int16_t,
                    *const int16_t,
                ) -> (),
            >;
    }
    av1_round_shift_array = Some(
        av1_round_shift_array_c
            as unsafe extern "C-unwind" fn(
                *mut int32_t,
                core::ffi::c_int,
                core::ffi::c_int,
            ) -> (),
    )
        as Option<
            unsafe extern "C-unwind" fn(*mut int32_t, core::ffi::c_int, core::ffi::c_int) -> (),
        >;
    if flags & HAS_SSE4_1 != 0 {
        av1_round_shift_array = Some(
            av1_round_shift_array_sse4_1
                as unsafe extern "C-unwind" fn(
                    *mut int32_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *mut int32_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                ) -> (),
            >;
    }
    av1_selfguided_restoration = Some(
        av1_selfguided_restoration_c
            as unsafe extern "C-unwind" fn(
                *const uint8_t,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                *mut int32_t,
                *mut int32_t,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
            ) -> core::ffi::c_int,
    )
        as Option<
            unsafe extern "C-unwind" fn(
                *const uint8_t,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                *mut int32_t,
                *mut int32_t,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
            ) -> core::ffi::c_int,
        >;
    if flags & HAS_SSE4_1 != 0 {
        av1_selfguided_restoration = Some(
            av1_selfguided_restoration_sse4_1
                as unsafe extern "C-unwind" fn(
                    *const uint8_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    *mut int32_t,
                    *mut int32_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                ) -> core::ffi::c_int,
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *const uint8_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    *mut int32_t,
                    *mut int32_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                ) -> core::ffi::c_int,
            >;
    }
    if flags & HAS_AVX2 != 0 {
        av1_selfguided_restoration = Some(
            av1_selfguided_restoration_avx2
                as unsafe extern "C-unwind" fn(
                    *const uint8_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    *mut int32_t,
                    *mut int32_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                ) -> core::ffi::c_int,
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *const uint8_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    *mut int32_t,
                    *mut int32_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                ) -> core::ffi::c_int,
            >;
    }
    av1_txb_init_levels = Some(
        av1_txb_init_levels_c
            as unsafe extern "C-unwind" fn(
                *const tran_low_t,
                core::ffi::c_int,
                core::ffi::c_int,
                *mut uint8_t,
            ) -> (),
    )
        as Option<
            unsafe extern "C-unwind" fn(
                *const tran_low_t,
                core::ffi::c_int,
                core::ffi::c_int,
                *mut uint8_t,
            ) -> (),
        >;
    if flags & HAS_SSE4_1 != 0 {
        av1_txb_init_levels = Some(
            av1_txb_init_levels_sse4_1
                as unsafe extern "C-unwind" fn(
                    *const tran_low_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    *mut uint8_t,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *const tran_low_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    *mut uint8_t,
                ) -> (),
            >;
    }
    if flags & HAS_AVX2 != 0 {
        av1_txb_init_levels = Some(
            av1_txb_init_levels_avx2
                as unsafe extern "C-unwind" fn(
                    *const tran_low_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    *mut uint8_t,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *const tran_low_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    *mut uint8_t,
                ) -> (),
            >;
    }
    av1_upsample_intra_edge = Some(
        av1_upsample_intra_edge_c
            as unsafe extern "C-unwind" fn(*mut uint8_t, core::ffi::c_int) -> (),
    ) as Option<unsafe extern "C-unwind" fn(*mut uint8_t, core::ffi::c_int) -> ()>;
    if flags & HAS_SSE4_1 != 0 {
        av1_upsample_intra_edge = Some(
            av1_upsample_intra_edge_sse4_1
                as unsafe extern "C-unwind" fn(*mut uint8_t, core::ffi::c_int) -> (),
        ) as Option<unsafe extern "C-unwind" fn(*mut uint8_t, core::ffi::c_int) -> ()>;
    }
    av1_wiener_convolve_add_src = Some(
        av1_wiener_convolve_add_src_c
            as unsafe extern "C-unwind" fn(
                *const uint8_t,
                ptrdiff_t,
                *mut uint8_t,
                ptrdiff_t,
                *const int16_t,
                core::ffi::c_int,
                *const int16_t,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                *const WienerConvolveParams,
            ) -> (),
    )
        as Option<
            unsafe extern "C-unwind" fn(
                *const uint8_t,
                ptrdiff_t,
                *mut uint8_t,
                ptrdiff_t,
                *const int16_t,
                core::ffi::c_int,
                *const int16_t,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                *const WienerConvolveParams,
            ) -> (),
        >;
    if flags & HAS_SSE2 != 0 {
        av1_wiener_convolve_add_src = Some(
            av1_wiener_convolve_add_src_sse2
                as unsafe extern "C-unwind" fn(
                    *const uint8_t,
                    ptrdiff_t,
                    *mut uint8_t,
                    ptrdiff_t,
                    *const int16_t,
                    core::ffi::c_int,
                    *const int16_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    *const WienerConvolveParams,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *const uint8_t,
                    ptrdiff_t,
                    *mut uint8_t,
                    ptrdiff_t,
                    *const int16_t,
                    core::ffi::c_int,
                    *const int16_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    *const WienerConvolveParams,
                ) -> (),
            >;
    }
    if flags & HAS_AVX2 != 0 {
        av1_wiener_convolve_add_src = Some(
            av1_wiener_convolve_add_src_avx2
                as unsafe extern "C-unwind" fn(
                    *const uint8_t,
                    ptrdiff_t,
                    *mut uint8_t,
                    ptrdiff_t,
                    *const int16_t,
                    core::ffi::c_int,
                    *const int16_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    *const WienerConvolveParams,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *const uint8_t,
                    ptrdiff_t,
                    *mut uint8_t,
                    ptrdiff_t,
                    *const int16_t,
                    core::ffi::c_int,
                    *const int16_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    *const WienerConvolveParams,
                ) -> (),
            >;
    }
    cdef_copy_rect8_16bit_to_16bit = Some(
        cdef_copy_rect8_16bit_to_16bit_c
            as unsafe extern "C-unwind" fn(
                *mut uint16_t,
                core::ffi::c_int,
                *const uint16_t,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
            ) -> (),
    )
        as Option<
            unsafe extern "C-unwind" fn(
                *mut uint16_t,
                core::ffi::c_int,
                *const uint16_t,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
            ) -> (),
        >;
    if flags & HAS_SSE4_1 != 0 {
        cdef_copy_rect8_16bit_to_16bit = Some(
            cdef_copy_rect8_16bit_to_16bit_sse4_1
                as unsafe extern "C-unwind" fn(
                    *mut uint16_t,
                    core::ffi::c_int,
                    *const uint16_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *mut uint16_t,
                    core::ffi::c_int,
                    *const uint16_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                ) -> (),
            >;
    }
    if flags & HAS_AVX2 != 0 {
        cdef_copy_rect8_16bit_to_16bit = Some(
            cdef_copy_rect8_16bit_to_16bit_avx2
                as unsafe extern "C-unwind" fn(
                    *mut uint16_t,
                    core::ffi::c_int,
                    *const uint16_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *mut uint16_t,
                    core::ffi::c_int,
                    *const uint16_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                ) -> (),
            >;
    }
    cdef_copy_rect8_8bit_to_16bit = Some(
        cdef_copy_rect8_8bit_to_16bit_c
            as unsafe extern "C-unwind" fn(
                *mut uint16_t,
                core::ffi::c_int,
                *const uint8_t,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
            ) -> (),
    )
        as Option<
            unsafe extern "C-unwind" fn(
                *mut uint16_t,
                core::ffi::c_int,
                *const uint8_t,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
            ) -> (),
        >;
    if flags & HAS_SSE4_1 != 0 {
        cdef_copy_rect8_8bit_to_16bit = Some(
            cdef_copy_rect8_8bit_to_16bit_sse4_1
                as unsafe extern "C-unwind" fn(
                    *mut uint16_t,
                    core::ffi::c_int,
                    *const uint8_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *mut uint16_t,
                    core::ffi::c_int,
                    *const uint8_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                ) -> (),
            >;
    }
    if flags & HAS_AVX2 != 0 {
        cdef_copy_rect8_8bit_to_16bit = Some(
            cdef_copy_rect8_8bit_to_16bit_avx2
                as unsafe extern "C-unwind" fn(
                    *mut uint16_t,
                    core::ffi::c_int,
                    *const uint8_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *mut uint16_t,
                    core::ffi::c_int,
                    *const uint8_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                ) -> (),
            >;
    }
    cdef_filter_16_0 = Some(
        cdef_filter_16_0_c
            as unsafe extern "C-unwind" fn(
                *mut core::ffi::c_void,
                core::ffi::c_int,
                *const uint16_t,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
            ) -> (),
    )
        as Option<
            unsafe extern "C-unwind" fn(
                *mut core::ffi::c_void,
                core::ffi::c_int,
                *const uint16_t,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
            ) -> (),
        >;
    if flags & HAS_SSE4_1 != 0 {
        cdef_filter_16_0 = Some(
            cdef_filter_16_0_sse4_1
                as unsafe extern "C-unwind" fn(
                    *mut core::ffi::c_void,
                    core::ffi::c_int,
                    *const uint16_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *mut core::ffi::c_void,
                    core::ffi::c_int,
                    *const uint16_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                ) -> (),
            >;
    }
    if flags & HAS_AVX2 != 0 {
        cdef_filter_16_0 = Some(
            cdef_filter_16_0_avx2
                as unsafe extern "C-unwind" fn(
                    *mut core::ffi::c_void,
                    core::ffi::c_int,
                    *const uint16_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *mut core::ffi::c_void,
                    core::ffi::c_int,
                    *const uint16_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                ) -> (),
            >;
    }
    cdef_filter_16_1 = Some(
        cdef_filter_16_1_c
            as unsafe extern "C-unwind" fn(
                *mut core::ffi::c_void,
                core::ffi::c_int,
                *const uint16_t,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
            ) -> (),
    )
        as Option<
            unsafe extern "C-unwind" fn(
                *mut core::ffi::c_void,
                core::ffi::c_int,
                *const uint16_t,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
            ) -> (),
        >;
    if flags & HAS_SSE4_1 != 0 {
        cdef_filter_16_1 = Some(
            cdef_filter_16_1_sse4_1
                as unsafe extern "C-unwind" fn(
                    *mut core::ffi::c_void,
                    core::ffi::c_int,
                    *const uint16_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *mut core::ffi::c_void,
                    core::ffi::c_int,
                    *const uint16_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                ) -> (),
            >;
    }
    if flags & HAS_AVX2 != 0 {
        cdef_filter_16_1 = Some(
            cdef_filter_16_1_avx2
                as unsafe extern "C-unwind" fn(
                    *mut core::ffi::c_void,
                    core::ffi::c_int,
                    *const uint16_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *mut core::ffi::c_void,
                    core::ffi::c_int,
                    *const uint16_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                ) -> (),
            >;
    }
    cdef_filter_16_2 = Some(
        cdef_filter_16_2_c
            as unsafe extern "C-unwind" fn(
                *mut core::ffi::c_void,
                core::ffi::c_int,
                *const uint16_t,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
            ) -> (),
    )
        as Option<
            unsafe extern "C-unwind" fn(
                *mut core::ffi::c_void,
                core::ffi::c_int,
                *const uint16_t,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
            ) -> (),
        >;
    if flags & HAS_SSE4_1 != 0 {
        cdef_filter_16_2 = Some(
            cdef_filter_16_2_sse4_1
                as unsafe extern "C-unwind" fn(
                    *mut core::ffi::c_void,
                    core::ffi::c_int,
                    *const uint16_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *mut core::ffi::c_void,
                    core::ffi::c_int,
                    *const uint16_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                ) -> (),
            >;
    }
    if flags & HAS_AVX2 != 0 {
        cdef_filter_16_2 = Some(
            cdef_filter_16_2_avx2
                as unsafe extern "C-unwind" fn(
                    *mut core::ffi::c_void,
                    core::ffi::c_int,
                    *const uint16_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *mut core::ffi::c_void,
                    core::ffi::c_int,
                    *const uint16_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                ) -> (),
            >;
    }
    cdef_filter_16_3 = Some(
        cdef_filter_16_3_c
            as unsafe extern "C-unwind" fn(
                *mut core::ffi::c_void,
                core::ffi::c_int,
                *const uint16_t,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
            ) -> (),
    )
        as Option<
            unsafe extern "C-unwind" fn(
                *mut core::ffi::c_void,
                core::ffi::c_int,
                *const uint16_t,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
            ) -> (),
        >;
    if flags & HAS_SSE4_1 != 0 {
        cdef_filter_16_3 = Some(
            cdef_filter_16_3_sse4_1
                as unsafe extern "C-unwind" fn(
                    *mut core::ffi::c_void,
                    core::ffi::c_int,
                    *const uint16_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *mut core::ffi::c_void,
                    core::ffi::c_int,
                    *const uint16_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                ) -> (),
            >;
    }
    if flags & HAS_AVX2 != 0 {
        cdef_filter_16_3 = Some(
            cdef_filter_16_3_avx2
                as unsafe extern "C-unwind" fn(
                    *mut core::ffi::c_void,
                    core::ffi::c_int,
                    *const uint16_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *mut core::ffi::c_void,
                    core::ffi::c_int,
                    *const uint16_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                ) -> (),
            >;
    }
    cdef_filter_8_0 = Some(
        cdef_filter_8_0_c
            as unsafe extern "C-unwind" fn(
                *mut core::ffi::c_void,
                core::ffi::c_int,
                *const uint16_t,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
            ) -> (),
    )
        as Option<
            unsafe extern "C-unwind" fn(
                *mut core::ffi::c_void,
                core::ffi::c_int,
                *const uint16_t,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
            ) -> (),
        >;
    if flags & HAS_SSE4_1 != 0 {
        cdef_filter_8_0 = Some(
            cdef_filter_8_0_sse4_1
                as unsafe extern "C-unwind" fn(
                    *mut core::ffi::c_void,
                    core::ffi::c_int,
                    *const uint16_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *mut core::ffi::c_void,
                    core::ffi::c_int,
                    *const uint16_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                ) -> (),
            >;
    }
    if flags & HAS_AVX2 != 0 {
        cdef_filter_8_0 = Some(
            cdef_filter_8_0_avx2
                as unsafe extern "C-unwind" fn(
                    *mut core::ffi::c_void,
                    core::ffi::c_int,
                    *const uint16_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *mut core::ffi::c_void,
                    core::ffi::c_int,
                    *const uint16_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                ) -> (),
            >;
    }
    cdef_filter_8_1 = Some(
        cdef_filter_8_1_c
            as unsafe extern "C-unwind" fn(
                *mut core::ffi::c_void,
                core::ffi::c_int,
                *const uint16_t,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
            ) -> (),
    )
        as Option<
            unsafe extern "C-unwind" fn(
                *mut core::ffi::c_void,
                core::ffi::c_int,
                *const uint16_t,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
            ) -> (),
        >;
    if flags & HAS_SSE4_1 != 0 {
        cdef_filter_8_1 = Some(
            cdef_filter_8_1_sse4_1
                as unsafe extern "C-unwind" fn(
                    *mut core::ffi::c_void,
                    core::ffi::c_int,
                    *const uint16_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *mut core::ffi::c_void,
                    core::ffi::c_int,
                    *const uint16_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                ) -> (),
            >;
    }
    if flags & HAS_AVX2 != 0 {
        cdef_filter_8_1 = Some(
            cdef_filter_8_1_avx2
                as unsafe extern "C-unwind" fn(
                    *mut core::ffi::c_void,
                    core::ffi::c_int,
                    *const uint16_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *mut core::ffi::c_void,
                    core::ffi::c_int,
                    *const uint16_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                ) -> (),
            >;
    }
    cdef_filter_8_2 = Some(
        cdef_filter_8_2_c
            as unsafe extern "C-unwind" fn(
                *mut core::ffi::c_void,
                core::ffi::c_int,
                *const uint16_t,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
            ) -> (),
    )
        as Option<
            unsafe extern "C-unwind" fn(
                *mut core::ffi::c_void,
                core::ffi::c_int,
                *const uint16_t,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
            ) -> (),
        >;
    if flags & HAS_SSE4_1 != 0 {
        cdef_filter_8_2 = Some(
            cdef_filter_8_2_sse4_1
                as unsafe extern "C-unwind" fn(
                    *mut core::ffi::c_void,
                    core::ffi::c_int,
                    *const uint16_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *mut core::ffi::c_void,
                    core::ffi::c_int,
                    *const uint16_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                ) -> (),
            >;
    }
    if flags & HAS_AVX2 != 0 {
        cdef_filter_8_2 = Some(
            cdef_filter_8_2_avx2
                as unsafe extern "C-unwind" fn(
                    *mut core::ffi::c_void,
                    core::ffi::c_int,
                    *const uint16_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *mut core::ffi::c_void,
                    core::ffi::c_int,
                    *const uint16_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                ) -> (),
            >;
    }
    cdef_filter_8_3 = Some(
        cdef_filter_8_3_c
            as unsafe extern "C-unwind" fn(
                *mut core::ffi::c_void,
                core::ffi::c_int,
                *const uint16_t,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
            ) -> (),
    )
        as Option<
            unsafe extern "C-unwind" fn(
                *mut core::ffi::c_void,
                core::ffi::c_int,
                *const uint16_t,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
            ) -> (),
        >;
    if flags & HAS_SSE4_1 != 0 {
        cdef_filter_8_3 = Some(
            cdef_filter_8_3_sse4_1
                as unsafe extern "C-unwind" fn(
                    *mut core::ffi::c_void,
                    core::ffi::c_int,
                    *const uint16_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *mut core::ffi::c_void,
                    core::ffi::c_int,
                    *const uint16_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                ) -> (),
            >;
    }
    if flags & HAS_AVX2 != 0 {
        cdef_filter_8_3 = Some(
            cdef_filter_8_3_avx2
                as unsafe extern "C-unwind" fn(
                    *mut core::ffi::c_void,
                    core::ffi::c_int,
                    *const uint16_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *mut core::ffi::c_void,
                    core::ffi::c_int,
                    *const uint16_t,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                ) -> (),
            >;
    }
    cdef_find_dir = Some(
        cdef_find_dir_c
            as unsafe extern "C-unwind" fn(
                *const uint16_t,
                core::ffi::c_int,
                *mut int32_t,
                core::ffi::c_int,
            ) -> core::ffi::c_int,
    )
        as Option<
            unsafe extern "C-unwind" fn(
                *const uint16_t,
                core::ffi::c_int,
                *mut int32_t,
                core::ffi::c_int,
            ) -> core::ffi::c_int,
        >;
    if flags & HAS_SSE4_1 != 0 {
        cdef_find_dir = Some(
            cdef_find_dir_sse4_1
                as unsafe extern "C-unwind" fn(
                    *const uint16_t,
                    core::ffi::c_int,
                    *mut int32_t,
                    core::ffi::c_int,
                ) -> core::ffi::c_int,
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *const uint16_t,
                    core::ffi::c_int,
                    *mut int32_t,
                    core::ffi::c_int,
                ) -> core::ffi::c_int,
            >;
    }
    if flags & HAS_AVX2 != 0 {
        cdef_find_dir = Some(
            cdef_find_dir_avx2
                as unsafe extern "C-unwind" fn(
                    *const uint16_t,
                    core::ffi::c_int,
                    *mut int32_t,
                    core::ffi::c_int,
                ) -> core::ffi::c_int,
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *const uint16_t,
                    core::ffi::c_int,
                    *mut int32_t,
                    core::ffi::c_int,
                ) -> core::ffi::c_int,
            >;
    }
    cdef_find_dir_dual = Some(
        cdef_find_dir_dual_c
            as unsafe extern "C-unwind" fn(
                *const uint16_t,
                *const uint16_t,
                core::ffi::c_int,
                *mut int32_t,
                *mut int32_t,
                core::ffi::c_int,
                *mut core::ffi::c_int,
                *mut core::ffi::c_int,
            ) -> (),
    )
        as Option<
            unsafe extern "C-unwind" fn(
                *const uint16_t,
                *const uint16_t,
                core::ffi::c_int,
                *mut int32_t,
                *mut int32_t,
                core::ffi::c_int,
                *mut core::ffi::c_int,
                *mut core::ffi::c_int,
            ) -> (),
        >;
    if flags & HAS_SSE4_1 != 0 {
        cdef_find_dir_dual = Some(
            cdef_find_dir_dual_sse4_1
                as unsafe extern "C-unwind" fn(
                    *const uint16_t,
                    *const uint16_t,
                    core::ffi::c_int,
                    *mut int32_t,
                    *mut int32_t,
                    core::ffi::c_int,
                    *mut core::ffi::c_int,
                    *mut core::ffi::c_int,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *const uint16_t,
                    *const uint16_t,
                    core::ffi::c_int,
                    *mut int32_t,
                    *mut int32_t,
                    core::ffi::c_int,
                    *mut core::ffi::c_int,
                    *mut core::ffi::c_int,
                ) -> (),
            >;
    }
    if flags & HAS_AVX2 != 0 {
        cdef_find_dir_dual = Some(
            cdef_find_dir_dual_avx2
                as unsafe extern "C-unwind" fn(
                    *const uint16_t,
                    *const uint16_t,
                    core::ffi::c_int,
                    *mut int32_t,
                    *mut int32_t,
                    core::ffi::c_int,
                    *mut core::ffi::c_int,
                    *mut core::ffi::c_int,
                ) -> (),
        )
            as Option<
                unsafe extern "C-unwind" fn(
                    *const uint16_t,
                    *const uint16_t,
                    core::ffi::c_int,
                    *mut int32_t,
                    *mut int32_t,
                    core::ffi::c_int,
                    *mut core::ffi::c_int,
                    *mut core::ffi::c_int,
                ) -> (),
            >;
    }
    cfl_get_luma_subsampling_420_hbd = Some(
        cfl_get_luma_subsampling_420_hbd_c
            as unsafe extern "C-unwind" fn(TX_SIZE) -> cfl_subsample_hbd_fn,
    ) as Option<unsafe extern "C-unwind" fn(TX_SIZE) -> cfl_subsample_hbd_fn>;
    if flags & HAS_SSSE3 != 0 {
        cfl_get_luma_subsampling_420_hbd = Some(
            cfl_get_luma_subsampling_420_hbd_ssse3
                as unsafe extern "C-unwind" fn(TX_SIZE) -> cfl_subsample_hbd_fn,
        ) as Option<unsafe extern "C-unwind" fn(TX_SIZE) -> cfl_subsample_hbd_fn>;
    }
    if flags & HAS_AVX2 != 0 {
        cfl_get_luma_subsampling_420_hbd = Some(
            cfl_get_luma_subsampling_420_hbd_avx2
                as unsafe extern "C-unwind" fn(TX_SIZE) -> cfl_subsample_hbd_fn,
        ) as Option<unsafe extern "C-unwind" fn(TX_SIZE) -> cfl_subsample_hbd_fn>;
    }
    cfl_get_luma_subsampling_420_lbd = Some(
        cfl_get_luma_subsampling_420_lbd_c
            as unsafe extern "C-unwind" fn(TX_SIZE) -> cfl_subsample_lbd_fn,
    ) as Option<unsafe extern "C-unwind" fn(TX_SIZE) -> cfl_subsample_lbd_fn>;
    if flags & HAS_SSSE3 != 0 {
        cfl_get_luma_subsampling_420_lbd = Some(
            cfl_get_luma_subsampling_420_lbd_ssse3
                as unsafe extern "C-unwind" fn(TX_SIZE) -> cfl_subsample_lbd_fn,
        ) as Option<unsafe extern "C-unwind" fn(TX_SIZE) -> cfl_subsample_lbd_fn>;
    }
    if flags & HAS_AVX2 != 0 {
        cfl_get_luma_subsampling_420_lbd = Some(
            cfl_get_luma_subsampling_420_lbd_avx2
                as unsafe extern "C-unwind" fn(TX_SIZE) -> cfl_subsample_lbd_fn,
        ) as Option<unsafe extern "C-unwind" fn(TX_SIZE) -> cfl_subsample_lbd_fn>;
    }
    cfl_get_luma_subsampling_422_hbd = Some(
        cfl_get_luma_subsampling_422_hbd_c
            as unsafe extern "C-unwind" fn(TX_SIZE) -> cfl_subsample_hbd_fn,
    ) as Option<unsafe extern "C-unwind" fn(TX_SIZE) -> cfl_subsample_hbd_fn>;
    if flags & HAS_SSSE3 != 0 {
        cfl_get_luma_subsampling_422_hbd = Some(
            cfl_get_luma_subsampling_422_hbd_ssse3
                as unsafe extern "C-unwind" fn(TX_SIZE) -> cfl_subsample_hbd_fn,
        ) as Option<unsafe extern "C-unwind" fn(TX_SIZE) -> cfl_subsample_hbd_fn>;
    }
    if flags & HAS_AVX2 != 0 {
        cfl_get_luma_subsampling_422_hbd = Some(
            cfl_get_luma_subsampling_422_hbd_avx2
                as unsafe extern "C-unwind" fn(TX_SIZE) -> cfl_subsample_hbd_fn,
        ) as Option<unsafe extern "C-unwind" fn(TX_SIZE) -> cfl_subsample_hbd_fn>;
    }
    cfl_get_luma_subsampling_422_lbd = Some(
        cfl_get_luma_subsampling_422_lbd_c
            as unsafe extern "C-unwind" fn(TX_SIZE) -> cfl_subsample_lbd_fn,
    ) as Option<unsafe extern "C-unwind" fn(TX_SIZE) -> cfl_subsample_lbd_fn>;
    if flags & HAS_SSSE3 != 0 {
        cfl_get_luma_subsampling_422_lbd = Some(
            cfl_get_luma_subsampling_422_lbd_ssse3
                as unsafe extern "C-unwind" fn(TX_SIZE) -> cfl_subsample_lbd_fn,
        ) as Option<unsafe extern "C-unwind" fn(TX_SIZE) -> cfl_subsample_lbd_fn>;
    }
    if flags & HAS_AVX2 != 0 {
        cfl_get_luma_subsampling_422_lbd = Some(
            cfl_get_luma_subsampling_422_lbd_avx2
                as unsafe extern "C-unwind" fn(TX_SIZE) -> cfl_subsample_lbd_fn,
        ) as Option<unsafe extern "C-unwind" fn(TX_SIZE) -> cfl_subsample_lbd_fn>;
    }
    cfl_get_luma_subsampling_444_hbd = Some(
        cfl_get_luma_subsampling_444_hbd_c
            as unsafe extern "C-unwind" fn(TX_SIZE) -> cfl_subsample_hbd_fn,
    ) as Option<unsafe extern "C-unwind" fn(TX_SIZE) -> cfl_subsample_hbd_fn>;
    if flags & HAS_SSSE3 != 0 {
        cfl_get_luma_subsampling_444_hbd = Some(
            cfl_get_luma_subsampling_444_hbd_ssse3
                as unsafe extern "C-unwind" fn(TX_SIZE) -> cfl_subsample_hbd_fn,
        ) as Option<unsafe extern "C-unwind" fn(TX_SIZE) -> cfl_subsample_hbd_fn>;
    }
    if flags & HAS_AVX2 != 0 {
        cfl_get_luma_subsampling_444_hbd = Some(
            cfl_get_luma_subsampling_444_hbd_avx2
                as unsafe extern "C-unwind" fn(TX_SIZE) -> cfl_subsample_hbd_fn,
        ) as Option<unsafe extern "C-unwind" fn(TX_SIZE) -> cfl_subsample_hbd_fn>;
    }
    cfl_get_luma_subsampling_444_lbd = Some(
        cfl_get_luma_subsampling_444_lbd_c
            as unsafe extern "C-unwind" fn(TX_SIZE) -> cfl_subsample_lbd_fn,
    ) as Option<unsafe extern "C-unwind" fn(TX_SIZE) -> cfl_subsample_lbd_fn>;
    if flags & HAS_SSSE3 != 0 {
        cfl_get_luma_subsampling_444_lbd = Some(
            cfl_get_luma_subsampling_444_lbd_ssse3
                as unsafe extern "C-unwind" fn(TX_SIZE) -> cfl_subsample_lbd_fn,
        ) as Option<unsafe extern "C-unwind" fn(TX_SIZE) -> cfl_subsample_lbd_fn>;
    }
    if flags & HAS_AVX2 != 0 {
        cfl_get_luma_subsampling_444_lbd = Some(
            cfl_get_luma_subsampling_444_lbd_avx2
                as unsafe extern "C-unwind" fn(TX_SIZE) -> cfl_subsample_lbd_fn,
        ) as Option<unsafe extern "C-unwind" fn(TX_SIZE) -> cfl_subsample_lbd_fn>;
    }
    cfl_get_predict_hbd_fn = Some(
        cfl_get_predict_hbd_fn_c as unsafe extern "C-unwind" fn(TX_SIZE) -> cfl_predict_hbd_fn,
    ) as Option<unsafe extern "C-unwind" fn(TX_SIZE) -> cfl_predict_hbd_fn>;
    if flags & HAS_SSSE3 != 0 {
        cfl_get_predict_hbd_fn = Some(
            cfl_get_predict_hbd_fn_ssse3
                as unsafe extern "C-unwind" fn(TX_SIZE) -> cfl_predict_hbd_fn,
        ) as Option<unsafe extern "C-unwind" fn(TX_SIZE) -> cfl_predict_hbd_fn>;
    }
    if flags & HAS_AVX2 != 0 {
        cfl_get_predict_hbd_fn = Some(
            cfl_get_predict_hbd_fn_avx2
                as unsafe extern "C-unwind" fn(TX_SIZE) -> cfl_predict_hbd_fn,
        ) as Option<unsafe extern "C-unwind" fn(TX_SIZE) -> cfl_predict_hbd_fn>;
    }
    cfl_get_predict_lbd_fn = Some(
        cfl_get_predict_lbd_fn_c as unsafe extern "C-unwind" fn(TX_SIZE) -> cfl_predict_lbd_fn,
    ) as Option<unsafe extern "C-unwind" fn(TX_SIZE) -> cfl_predict_lbd_fn>;
    if flags & HAS_SSSE3 != 0 {
        cfl_get_predict_lbd_fn = Some(
            cfl_get_predict_lbd_fn_ssse3
                as unsafe extern "C-unwind" fn(TX_SIZE) -> cfl_predict_lbd_fn,
        ) as Option<unsafe extern "C-unwind" fn(TX_SIZE) -> cfl_predict_lbd_fn>;
    }
    if flags & HAS_AVX2 != 0 {
        cfl_get_predict_lbd_fn = Some(
            cfl_get_predict_lbd_fn_avx2
                as unsafe extern "C-unwind" fn(TX_SIZE) -> cfl_predict_lbd_fn,
        ) as Option<unsafe extern "C-unwind" fn(TX_SIZE) -> cfl_predict_lbd_fn>;
    }
    cfl_get_subtract_average_fn = Some(
        cfl_get_subtract_average_fn_c
            as unsafe extern "C-unwind" fn(TX_SIZE) -> cfl_subtract_average_fn,
    ) as Option<unsafe extern "C-unwind" fn(TX_SIZE) -> cfl_subtract_average_fn>;
    if flags & HAS_SSE2 != 0 {
        cfl_get_subtract_average_fn = Some(
            cfl_get_subtract_average_fn_sse2
                as unsafe extern "C-unwind" fn(TX_SIZE) -> cfl_subtract_average_fn,
        ) as Option<unsafe extern "C-unwind" fn(TX_SIZE) -> cfl_subtract_average_fn>;
    }
    if flags & HAS_AVX2 != 0 {
        cfl_get_subtract_average_fn = Some(
            cfl_get_subtract_average_fn_avx2
                as unsafe extern "C-unwind" fn(TX_SIZE) -> cfl_subtract_average_fn,
        ) as Option<unsafe extern "C-unwind" fn(TX_SIZE) -> cfl_subtract_average_fn>;
    }
}
unsafe extern "C-unwind" fn aom_once(mut func: Option<unsafe extern "C-unwind" fn() -> ()>) {
    static mut lock: pthread_once_t = libc::PTHREAD_ONCE_INIT;
    pthread_once(&raw mut lock, func);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_rtcd")]
pub unsafe extern "C-unwind" fn av1_rtcd() {
    aom_once(Some(setup_rtcd_internal as unsafe extern "C-unwind" fn() -> ()));
}

extern "C" {
    #[cfg(target_arch = "x86_64")]
    fn strtol(
        string: *const core::ffi::c_char,
        end: *mut *mut core::ffi::c_char,
        base: core::ffi::c_int,
    ) -> core::ffi::c_long;
    #[cfg(target_arch = "x86_64")]
    fn strtoul(
        string: *const core::ffi::c_char,
        end: *mut *mut core::ffi::c_char,
        base: core::ffi::c_int,
    ) -> core::ffi::c_ulong;
    #[cfg(target_arch = "x86_64")]
    fn getenv(name: *const core::ffi::c_char) -> *mut core::ffi::c_char;
    fn pthread_once(
        once: *mut pthread_once_t,
        routine: Option<unsafe extern "C-unwind" fn() -> ()>,
    ) -> core::ffi::c_int;
}
