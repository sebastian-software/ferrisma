//! Per-function golden cases for directional intra prediction, standard intra
//! prediction, filter intra, intra edge filtering/upsampling, CFL, loopfilter,
//! CDEF, and loop restoration DSP roles (scalar `_c` and active SIMD variants).

use core::ffi::c_void;

use aom::av1__common__cfl::{
    cfl_predict_hbd_fn, cfl_predict_lbd_fn, cfl_subsample_hbd_fn, cfl_subsample_lbd_fn,
    cfl_subtract_average_fn, TX_SIZE,
};

extern "C-unwind" {
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_cfl_get_luma_subsampling_420_hbd_c")]
    fn cfl_get_luma_subsampling_420_hbd_c(tx_size: TX_SIZE) -> cfl_subsample_hbd_fn;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_cfl_get_luma_subsampling_420_lbd_c")]
    fn cfl_get_luma_subsampling_420_lbd_c(tx_size: TX_SIZE) -> cfl_subsample_lbd_fn;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_cfl_get_luma_subsampling_422_hbd_c")]
    fn cfl_get_luma_subsampling_422_hbd_c(tx_size: TX_SIZE) -> cfl_subsample_hbd_fn;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_cfl_get_luma_subsampling_422_lbd_c")]
    fn cfl_get_luma_subsampling_422_lbd_c(tx_size: TX_SIZE) -> cfl_subsample_lbd_fn;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_cfl_get_luma_subsampling_444_hbd_c")]
    fn cfl_get_luma_subsampling_444_hbd_c(tx_size: TX_SIZE) -> cfl_subsample_hbd_fn;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_cfl_get_luma_subsampling_444_lbd_c")]
    fn cfl_get_luma_subsampling_444_lbd_c(tx_size: TX_SIZE) -> cfl_subsample_lbd_fn;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_cfl_get_predict_hbd_fn_c")]
    fn cfl_get_predict_hbd_fn_c(tx_size: TX_SIZE) -> cfl_predict_hbd_fn;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_cfl_get_predict_lbd_fn_c")]
    fn cfl_get_predict_lbd_fn_c(tx_size: TX_SIZE) -> cfl_predict_lbd_fn;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_cfl_get_subtract_average_fn_c")]
    fn cfl_get_subtract_average_fn_c(tx_size: TX_SIZE) -> cfl_subtract_average_fn;
}
#[cfg(target_arch = "x86_64")]
use aom::av1__common__convolve::WienerConvolveParams;
#[cfg(target_arch = "aarch64")]
use aom::av1__common__restoration::WienerConvolveParams;

#[cfg(target_arch = "aarch64")]
use aom::simd::{
    aom_dsp__arm__highbd_intrapred_neon::{
        aom_highbd_dc_128_predictor_8x16_neon, aom_highbd_dc_left_predictor_8x16_neon,
        aom_highbd_dc_predictor_8x16_neon, aom_highbd_dc_top_predictor_8x16_neon,
        aom_highbd_h_predictor_8x16_neon, aom_highbd_paeth_predictor_8x16_neon,
        aom_highbd_smooth_h_predictor_8x16_neon, aom_highbd_smooth_predictor_8x16_neon,
        aom_highbd_smooth_v_predictor_8x16_neon, aom_highbd_v_predictor_8x16_neon,
        av1_highbd_dr_prediction_z1_neon, av1_highbd_dr_prediction_z2_neon,
        av1_highbd_dr_prediction_z3_neon,
    },
    aom_dsp__arm__highbd_loopfilter_neon::{
        aom_highbd_lpf_horizontal_14_dual_neon, aom_highbd_lpf_horizontal_14_neon,
        aom_highbd_lpf_horizontal_4_dual_neon, aom_highbd_lpf_horizontal_4_neon,
        aom_highbd_lpf_horizontal_6_dual_neon, aom_highbd_lpf_horizontal_6_neon,
        aom_highbd_lpf_horizontal_8_dual_neon, aom_highbd_lpf_horizontal_8_neon,
        aom_highbd_lpf_vertical_14_dual_neon, aom_highbd_lpf_vertical_14_neon,
        aom_highbd_lpf_vertical_4_dual_neon, aom_highbd_lpf_vertical_4_neon,
        aom_highbd_lpf_vertical_6_dual_neon, aom_highbd_lpf_vertical_6_neon,
        aom_highbd_lpf_vertical_8_dual_neon, aom_highbd_lpf_vertical_8_neon,
    },
    aom_dsp__arm__intrapred_neon::{
        aom_dc_128_predictor_16x32_neon, aom_dc_left_predictor_16x32_neon,
        aom_dc_predictor_16x32_neon, aom_dc_top_predictor_16x32_neon, aom_h_predictor_16x32_neon,
        aom_paeth_predictor_16x16_neon, aom_smooth_h_predictor_16x16_neon,
        aom_smooth_predictor_16x16_neon, aom_smooth_v_predictor_16x16_neon,
        aom_v_predictor_16x32_neon, av1_dr_prediction_z1_neon, av1_dr_prediction_z2_neon,
        av1_dr_prediction_z3_neon,
    },
    aom_dsp__arm__loopfilter_neon::{
        aom_lpf_horizontal_14_dual_neon, aom_lpf_horizontal_14_neon,
        aom_lpf_horizontal_14_quad_neon, aom_lpf_horizontal_4_dual_neon, aom_lpf_horizontal_4_neon,
        aom_lpf_horizontal_4_quad_neon, aom_lpf_horizontal_6_dual_neon, aom_lpf_horizontal_6_neon,
        aom_lpf_horizontal_6_quad_neon, aom_lpf_horizontal_8_dual_neon, aom_lpf_horizontal_8_neon,
        aom_lpf_horizontal_8_quad_neon, aom_lpf_vertical_14_dual_neon, aom_lpf_vertical_14_neon,
        aom_lpf_vertical_14_quad_neon, aom_lpf_vertical_4_dual_neon, aom_lpf_vertical_4_neon,
        aom_lpf_vertical_4_quad_neon, aom_lpf_vertical_6_dual_neon, aom_lpf_vertical_6_neon,
        aom_lpf_vertical_6_quad_neon, aom_lpf_vertical_8_dual_neon, aom_lpf_vertical_8_neon,
        aom_lpf_vertical_8_quad_neon,
    },
    av1__common__arm__cdef_block_neon::{
        cdef_copy_rect8_16bit_to_16bit_neon, cdef_copy_rect8_8bit_to_16bit_neon,
        cdef_filter_16_0_neon, cdef_filter_16_1_neon, cdef_filter_16_2_neon, cdef_filter_16_3_neon,
        cdef_filter_8_0_neon, cdef_filter_8_1_neon, cdef_filter_8_2_neon, cdef_filter_8_3_neon,
        cdef_find_dir_dual_neon, cdef_find_dir_neon,
    },
    av1__common__arm__cfl_neon::{
        cfl_get_luma_subsampling_420_hbd_neon, cfl_get_luma_subsampling_420_lbd_neon,
        cfl_get_luma_subsampling_422_hbd_neon, cfl_get_luma_subsampling_422_lbd_neon,
        cfl_get_luma_subsampling_444_hbd_neon, cfl_get_luma_subsampling_444_lbd_neon,
        cfl_get_predict_hbd_fn_neon, cfl_get_predict_lbd_fn_neon, cfl_get_subtract_average_fn_neon,
    },
    av1__common__arm__highbd_reconintra_neon::{
        av1_highbd_filter_intra_edge_neon, av1_highbd_upsample_intra_edge_neon,
    },
    av1__common__arm__highbd_wiener_convolve_neon::av1_highbd_wiener_convolve_add_src_neon,
    av1__common__arm__reconintra_neon::{
        av1_filter_intra_edge_neon, av1_filter_intra_predictor_neon, av1_upsample_intra_edge_neon,
    },
    av1__common__arm__selfguided_neon::{
        av1_apply_selfguided_restoration_neon, av1_selfguided_restoration_neon,
    },
    av1__common__arm__wiener_convolve_neon::av1_wiener_convolve_add_src_neon,
};

#[cfg(target_arch = "x86_64")]
use aom::simd::{
    aom_dsp__x86__highbd_intrapred_sse2::{
        aom_highbd_dc_128_predictor_8x16_sse2, aom_highbd_dc_left_predictor_8x16_sse2,
        aom_highbd_dc_predictor_8x16_sse2, aom_highbd_dc_top_predictor_8x16_sse2,
        aom_highbd_h_predictor_8x16_sse2, aom_highbd_v_predictor_8x16_sse2,
    },
    aom_dsp__x86__highbd_loopfilter_avx2::{
        aom_highbd_lpf_horizontal_14_dual_avx2, aom_highbd_lpf_horizontal_4_dual_avx2,
        aom_highbd_lpf_horizontal_8_dual_avx2, aom_highbd_lpf_vertical_14_dual_avx2,
        aom_highbd_lpf_vertical_4_dual_avx2, aom_highbd_lpf_vertical_8_dual_avx2,
    },
    aom_dsp__x86__highbd_loopfilter_sse2::{
        aom_highbd_lpf_horizontal_14_dual_sse2, aom_highbd_lpf_horizontal_14_sse2,
        aom_highbd_lpf_horizontal_4_dual_sse2, aom_highbd_lpf_horizontal_4_sse2,
        aom_highbd_lpf_horizontal_6_dual_sse2, aom_highbd_lpf_horizontal_6_sse2,
        aom_highbd_lpf_horizontal_8_dual_sse2, aom_highbd_lpf_horizontal_8_sse2,
        aom_highbd_lpf_vertical_14_dual_sse2, aom_highbd_lpf_vertical_14_sse2,
        aom_highbd_lpf_vertical_4_dual_sse2, aom_highbd_lpf_vertical_4_sse2,
        aom_highbd_lpf_vertical_6_dual_sse2, aom_highbd_lpf_vertical_6_sse2,
        aom_highbd_lpf_vertical_8_dual_sse2, aom_highbd_lpf_vertical_8_sse2,
    },
    aom_dsp__x86__intrapred_avx2::{
        aom_paeth_predictor_16x16_avx2, av1_dr_prediction_z1_avx2, av1_dr_prediction_z2_avx2,
        av1_dr_prediction_z3_avx2, av1_highbd_dr_prediction_z1_avx2,
        av1_highbd_dr_prediction_z2_avx2, av1_highbd_dr_prediction_z3_avx2,
    },
    aom_dsp__x86__intrapred_sse2::{
        aom_dc_128_predictor_16x32_sse2, aom_dc_left_predictor_16x32_sse2,
        aom_dc_predictor_16x32_sse2, aom_dc_top_predictor_16x32_sse2, aom_h_predictor_16x32_sse2,
        aom_v_predictor_16x32_sse2,
    },
    aom_dsp__x86__intrapred_sse4::{
        av1_dr_prediction_z1_sse4_1, av1_dr_prediction_z2_sse4_1, av1_dr_prediction_z3_sse4_1,
    },
    aom_dsp__x86__intrapred_ssse3::{
        aom_paeth_predictor_16x16_ssse3, aom_smooth_h_predictor_16x16_ssse3,
        aom_smooth_predictor_16x16_ssse3, aom_smooth_v_predictor_16x16_ssse3,
    },
    aom_dsp__x86__loopfilter_avx2::{
        aom_lpf_horizontal_14_quad_avx2, aom_lpf_horizontal_6_quad_avx2,
        aom_lpf_horizontal_8_quad_avx2, aom_lpf_vertical_14_quad_avx2,
    },
    aom_dsp__x86__loopfilter_sse2::{
        aom_lpf_horizontal_14_dual_sse2, aom_lpf_horizontal_14_quad_sse2,
        aom_lpf_horizontal_14_sse2, aom_lpf_horizontal_4_dual_sse2, aom_lpf_horizontal_4_quad_sse2,
        aom_lpf_horizontal_4_sse2, aom_lpf_horizontal_6_dual_sse2, aom_lpf_horizontal_6_quad_sse2,
        aom_lpf_horizontal_6_sse2, aom_lpf_horizontal_8_dual_sse2, aom_lpf_horizontal_8_quad_sse2,
        aom_lpf_horizontal_8_sse2, aom_lpf_vertical_14_dual_sse2, aom_lpf_vertical_14_quad_sse2,
        aom_lpf_vertical_14_sse2, aom_lpf_vertical_4_dual_sse2, aom_lpf_vertical_4_quad_sse2,
        aom_lpf_vertical_4_sse2, aom_lpf_vertical_6_dual_sse2, aom_lpf_vertical_6_quad_sse2,
        aom_lpf_vertical_6_sse2, aom_lpf_vertical_8_dual_sse2, aom_lpf_vertical_8_quad_sse2,
        aom_lpf_vertical_8_sse2,
    },
    av1__common__x86__cdef_block_avx2::{
        cdef_copy_rect8_16bit_to_16bit_avx2, cdef_copy_rect8_8bit_to_16bit_avx2,
        cdef_filter_16_0_avx2, cdef_filter_16_1_avx2, cdef_filter_16_2_avx2, cdef_filter_16_3_avx2,
        cdef_filter_8_0_avx2, cdef_filter_8_1_avx2, cdef_filter_8_2_avx2, cdef_filter_8_3_avx2,
        cdef_find_dir_avx2, cdef_find_dir_dual_avx2,
    },
    av1__common__x86__cdef_block_sse4::{
        cdef_copy_rect8_16bit_to_16bit_sse4_1, cdef_copy_rect8_8bit_to_16bit_sse4_1,
        cdef_filter_16_0_sse4_1, cdef_filter_16_1_sse4_1, cdef_filter_16_2_sse4_1,
        cdef_filter_16_3_sse4_1, cdef_filter_8_0_sse4_1, cdef_filter_8_1_sse4_1,
        cdef_filter_8_2_sse4_1, cdef_filter_8_3_sse4_1, cdef_find_dir_dual_sse4_1,
        cdef_find_dir_sse4_1,
    },
    av1__common__x86__cfl_avx2::{
        cfl_get_luma_subsampling_420_hbd_avx2, cfl_get_luma_subsampling_420_lbd_avx2,
        cfl_get_luma_subsampling_422_hbd_avx2, cfl_get_luma_subsampling_422_lbd_avx2,
        cfl_get_luma_subsampling_444_hbd_avx2, cfl_get_luma_subsampling_444_lbd_avx2,
        cfl_get_predict_hbd_fn_avx2, cfl_get_predict_lbd_fn_avx2, cfl_get_subtract_average_fn_avx2,
    },
    av1__common__x86__cfl_sse2::cfl_get_subtract_average_fn_sse2,
    av1__common__x86__cfl_ssse3::{
        cfl_get_luma_subsampling_420_hbd_ssse3, cfl_get_luma_subsampling_420_lbd_ssse3,
        cfl_get_luma_subsampling_422_hbd_ssse3, cfl_get_luma_subsampling_422_lbd_ssse3,
        cfl_get_luma_subsampling_444_hbd_ssse3, cfl_get_luma_subsampling_444_lbd_ssse3,
        cfl_get_predict_hbd_fn_ssse3, cfl_get_predict_lbd_fn_ssse3,
    },
    av1__common__x86__filterintra_sse4::av1_filter_intra_predictor_sse4_1,
    av1__common__x86__highbd_wiener_convolve_avx2::av1_highbd_wiener_convolve_add_src_avx2,
    av1__common__x86__highbd_wiener_convolve_ssse3::av1_highbd_wiener_convolve_add_src_ssse3,
    av1__common__x86__intra_edge_sse4::{
        av1_filter_intra_edge_sse4_1, av1_highbd_filter_intra_edge_sse4_1,
        av1_highbd_upsample_intra_edge_sse4_1, av1_upsample_intra_edge_sse4_1,
    },
    av1__common__x86__selfguided_avx2::{
        av1_apply_selfguided_restoration_avx2, av1_selfguided_restoration_avx2,
    },
    av1__common__x86__selfguided_sse4::{
        av1_apply_selfguided_restoration_sse4_1, av1_selfguided_restoration_sse4_1,
    },
    av1__common__x86__wiener_convolve_avx2::av1_wiener_convolve_add_src_avx2,
    av1__common__x86__wiener_convolve_sse2::av1_wiener_convolve_add_src_sse2,
};

use super::acm_random::ACMRandom;
use super::{to_byteptr_const, to_byteptr_mut, Aligned32, GoldenRecorder, Sha256};

extern "C-unwind" {
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_dr_prediction_z1_c")]
    fn av1_dr_prediction_z1_c(
        dst: *mut u8,
        stride: isize,
        bw: i32,
        bh: i32,
        above: *const u8,
        left: *const u8,
        upsample_above: i32,
        dx: i32,
        dy: i32,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_dr_prediction_z2_c")]
    fn av1_dr_prediction_z2_c(
        dst: *mut u8,
        stride: isize,
        bw: i32,
        bh: i32,
        above: *const u8,
        left: *const u8,
        upsample_above: i32,
        upsample_left: i32,
        dx: i32,
        dy: i32,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_dr_prediction_z3_c")]
    fn av1_dr_prediction_z3_c(
        dst: *mut u8,
        stride: isize,
        bw: i32,
        bh: i32,
        above: *const u8,
        left: *const u8,
        upsample_left: i32,
        dx: i32,
        dy: i32,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_highbd_dr_prediction_z1_c")]
    fn av1_highbd_dr_prediction_z1_c(
        dst: *mut u16,
        stride: isize,
        bw: i32,
        bh: i32,
        above: *const u16,
        left: *const u16,
        upsample_above: i32,
        dx: i32,
        dy: i32,
        bd: i32,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_highbd_dr_prediction_z2_c")]
    fn av1_highbd_dr_prediction_z2_c(
        dst: *mut u16,
        stride: isize,
        bw: i32,
        bh: i32,
        above: *const u16,
        left: *const u16,
        upsample_above: i32,
        upsample_left: i32,
        dx: i32,
        dy: i32,
        bd: i32,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_highbd_dr_prediction_z3_c")]
    fn av1_highbd_dr_prediction_z3_c(
        dst: *mut u16,
        stride: isize,
        bw: i32,
        bh: i32,
        above: *const u16,
        left: *const u16,
        upsample_left: i32,
        dx: i32,
        dy: i32,
        bd: i32,
    );

    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_dc_predictor_16x32_c")]
    fn aom_dc_predictor_16x32_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_dc_128_predictor_16x32_c")]
    fn aom_dc_128_predictor_16x32_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_dc_left_predictor_16x32_c")]
    fn aom_dc_left_predictor_16x32_c(
        dst: *mut u8,
        stride: isize,
        above: *const u8,
        left: *const u8,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_dc_top_predictor_16x32_c")]
    fn aom_dc_top_predictor_16x32_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_v_predictor_16x32_c")]
    fn aom_v_predictor_16x32_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_h_predictor_16x32_c")]
    fn aom_h_predictor_16x32_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_paeth_predictor_16x16_c")]
    fn aom_paeth_predictor_16x16_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_smooth_predictor_16x16_c")]
    fn aom_smooth_predictor_16x16_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_smooth_v_predictor_16x16_c")]
    fn aom_smooth_v_predictor_16x16_c(
        dst: *mut u8,
        stride: isize,
        above: *const u8,
        left: *const u8,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_smooth_h_predictor_16x16_c")]
    fn aom_smooth_h_predictor_16x16_c(
        dst: *mut u8,
        stride: isize,
        above: *const u8,
        left: *const u8,
    );

    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_highbd_dc_predictor_8x16_c")]
    fn aom_highbd_dc_predictor_8x16_c(
        dst: *mut u16,
        stride: isize,
        above: *const u16,
        left: *const u16,
        bd: i32,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_highbd_dc_128_predictor_8x16_c")]
    fn aom_highbd_dc_128_predictor_8x16_c(
        dst: *mut u16,
        stride: isize,
        above: *const u16,
        left: *const u16,
        bd: i32,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_highbd_dc_left_predictor_8x16_c")]
    fn aom_highbd_dc_left_predictor_8x16_c(
        dst: *mut u16,
        stride: isize,
        above: *const u16,
        left: *const u16,
        bd: i32,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_highbd_dc_top_predictor_8x16_c")]
    fn aom_highbd_dc_top_predictor_8x16_c(
        dst: *mut u16,
        stride: isize,
        above: *const u16,
        left: *const u16,
        bd: i32,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_highbd_v_predictor_8x16_c")]
    fn aom_highbd_v_predictor_8x16_c(
        dst: *mut u16,
        stride: isize,
        above: *const u16,
        left: *const u16,
        bd: i32,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_highbd_h_predictor_8x16_c")]
    fn aom_highbd_h_predictor_8x16_c(
        dst: *mut u16,
        stride: isize,
        above: *const u16,
        left: *const u16,
        bd: i32,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_highbd_paeth_predictor_8x16_c")]
    fn aom_highbd_paeth_predictor_8x16_c(
        dst: *mut u16,
        stride: isize,
        above: *const u16,
        left: *const u16,
        bd: i32,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_highbd_smooth_predictor_8x16_c")]
    fn aom_highbd_smooth_predictor_8x16_c(
        dst: *mut u16,
        stride: isize,
        above: *const u16,
        left: *const u16,
        bd: i32,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_highbd_smooth_v_predictor_8x16_c")]
    fn aom_highbd_smooth_v_predictor_8x16_c(
        dst: *mut u16,
        stride: isize,
        above: *const u16,
        left: *const u16,
        bd: i32,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_highbd_smooth_h_predictor_8x16_c")]
    fn aom_highbd_smooth_h_predictor_8x16_c(
        dst: *mut u16,
        stride: isize,
        above: *const u16,
        left: *const u16,
        bd: i32,
    );

    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_filter_intra_predictor_c")]
    fn av1_filter_intra_predictor_c(
        dst: *mut u8,
        stride: isize,
        tx_size: u8,
        above: *const u8,
        left: *const u8,
        mode: i32,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_upsample_intra_edge_c")]
    fn av1_upsample_intra_edge_c(p: *mut u8, sz: i32);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_filter_intra_edge_c")]
    fn av1_filter_intra_edge_c(p: *mut u8, sz: i32, strength: i32);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_highbd_upsample_intra_edge_c")]
    fn av1_highbd_upsample_intra_edge_c(p: *mut u16, sz: i32, bd: i32);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_highbd_filter_intra_edge_c")]
    fn av1_highbd_filter_intra_edge_c(p: *mut u16, sz: i32, strength: i32);

    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_lpf_horizontal_4_c")]
    fn aom_lpf_horizontal_4_c(s: *mut u8, p: i32, b: *const u8, l: *const u8, t: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_lpf_horizontal_6_c")]
    fn aom_lpf_horizontal_6_c(s: *mut u8, p: i32, b: *const u8, l: *const u8, t: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_lpf_horizontal_8_c")]
    fn aom_lpf_horizontal_8_c(s: *mut u8, p: i32, b: *const u8, l: *const u8, t: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_lpf_horizontal_14_c")]
    fn aom_lpf_horizontal_14_c(s: *mut u8, p: i32, b: *const u8, l: *const u8, t: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_lpf_vertical_4_c")]
    fn aom_lpf_vertical_4_c(s: *mut u8, p: i32, b: *const u8, l: *const u8, t: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_lpf_vertical_6_c")]
    fn aom_lpf_vertical_6_c(s: *mut u8, p: i32, b: *const u8, l: *const u8, t: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_lpf_vertical_8_c")]
    fn aom_lpf_vertical_8_c(s: *mut u8, p: i32, b: *const u8, l: *const u8, t: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_lpf_vertical_14_c")]
    fn aom_lpf_vertical_14_c(s: *mut u8, p: i32, b: *const u8, l: *const u8, t: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_lpf_horizontal_4_dual_c")]
    fn aom_lpf_horizontal_4_dual_c(
        s: *mut u8,
        p: i32,
        b0: *const u8,
        l0: *const u8,
        t0: *const u8,
        b1: *const u8,
        l1: *const u8,
        t1: *const u8,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_lpf_horizontal_6_dual_c")]
    fn aom_lpf_horizontal_6_dual_c(
        s: *mut u8,
        p: i32,
        b0: *const u8,
        l0: *const u8,
        t0: *const u8,
        b1: *const u8,
        l1: *const u8,
        t1: *const u8,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_lpf_horizontal_8_dual_c")]
    fn aom_lpf_horizontal_8_dual_c(
        s: *mut u8,
        p: i32,
        b0: *const u8,
        l0: *const u8,
        t0: *const u8,
        b1: *const u8,
        l1: *const u8,
        t1: *const u8,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_lpf_horizontal_14_dual_c")]
    fn aom_lpf_horizontal_14_dual_c(
        s: *mut u8,
        p: i32,
        b0: *const u8,
        l0: *const u8,
        t0: *const u8,
        b1: *const u8,
        l1: *const u8,
        t1: *const u8,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_lpf_vertical_4_dual_c")]
    fn aom_lpf_vertical_4_dual_c(
        s: *mut u8,
        p: i32,
        b0: *const u8,
        l0: *const u8,
        t0: *const u8,
        b1: *const u8,
        l1: *const u8,
        t1: *const u8,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_lpf_vertical_6_dual_c")]
    fn aom_lpf_vertical_6_dual_c(
        s: *mut u8,
        p: i32,
        b0: *const u8,
        l0: *const u8,
        t0: *const u8,
        b1: *const u8,
        l1: *const u8,
        t1: *const u8,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_lpf_vertical_8_dual_c")]
    fn aom_lpf_vertical_8_dual_c(
        s: *mut u8,
        p: i32,
        b0: *const u8,
        l0: *const u8,
        t0: *const u8,
        b1: *const u8,
        l1: *const u8,
        t1: *const u8,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_lpf_vertical_14_dual_c")]
    fn aom_lpf_vertical_14_dual_c(
        s: *mut u8,
        p: i32,
        b0: *const u8,
        l0: *const u8,
        t0: *const u8,
        b1: *const u8,
        l1: *const u8,
        t1: *const u8,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_lpf_horizontal_4_quad_c")]
    fn aom_lpf_horizontal_4_quad_c(s: *mut u8, p: i32, b: *const u8, l: *const u8, t: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_lpf_horizontal_6_quad_c")]
    fn aom_lpf_horizontal_6_quad_c(s: *mut u8, p: i32, b: *const u8, l: *const u8, t: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_lpf_horizontal_8_quad_c")]
    fn aom_lpf_horizontal_8_quad_c(s: *mut u8, p: i32, b: *const u8, l: *const u8, t: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_lpf_horizontal_14_quad_c")]
    fn aom_lpf_horizontal_14_quad_c(s: *mut u8, p: i32, b: *const u8, l: *const u8, t: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_lpf_vertical_4_quad_c")]
    fn aom_lpf_vertical_4_quad_c(s: *mut u8, p: i32, b: *const u8, l: *const u8, t: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_lpf_vertical_6_quad_c")]
    fn aom_lpf_vertical_6_quad_c(s: *mut u8, p: i32, b: *const u8, l: *const u8, t: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_lpf_vertical_8_quad_c")]
    fn aom_lpf_vertical_8_quad_c(s: *mut u8, p: i32, b: *const u8, l: *const u8, t: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_lpf_vertical_14_quad_c")]
    fn aom_lpf_vertical_14_quad_c(s: *mut u8, p: i32, b: *const u8, l: *const u8, t: *const u8);

    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_highbd_lpf_horizontal_4_c")]
    fn aom_highbd_lpf_horizontal_4_c(
        s: *mut u16,
        p: i32,
        b: *const u8,
        l: *const u8,
        t: *const u8,
        bd: i32,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_highbd_lpf_horizontal_6_c")]
    fn aom_highbd_lpf_horizontal_6_c(
        s: *mut u16,
        p: i32,
        b: *const u8,
        l: *const u8,
        t: *const u8,
        bd: i32,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_highbd_lpf_horizontal_8_c")]
    fn aom_highbd_lpf_horizontal_8_c(
        s: *mut u16,
        p: i32,
        b: *const u8,
        l: *const u8,
        t: *const u8,
        bd: i32,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_highbd_lpf_horizontal_14_c")]
    fn aom_highbd_lpf_horizontal_14_c(
        s: *mut u16,
        p: i32,
        b: *const u8,
        l: *const u8,
        t: *const u8,
        bd: i32,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_highbd_lpf_vertical_4_c")]
    fn aom_highbd_lpf_vertical_4_c(
        s: *mut u16,
        p: i32,
        b: *const u8,
        l: *const u8,
        t: *const u8,
        bd: i32,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_highbd_lpf_vertical_6_c")]
    fn aom_highbd_lpf_vertical_6_c(
        s: *mut u16,
        p: i32,
        b: *const u8,
        l: *const u8,
        t: *const u8,
        bd: i32,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_highbd_lpf_vertical_8_c")]
    fn aom_highbd_lpf_vertical_8_c(
        s: *mut u16,
        p: i32,
        b: *const u8,
        l: *const u8,
        t: *const u8,
        bd: i32,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_highbd_lpf_vertical_14_c")]
    fn aom_highbd_lpf_vertical_14_c(
        s: *mut u16,
        p: i32,
        b: *const u8,
        l: *const u8,
        t: *const u8,
        bd: i32,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_highbd_lpf_horizontal_4_dual_c")]
    fn aom_highbd_lpf_horizontal_4_dual_c(
        s: *mut u16,
        p: i32,
        b0: *const u8,
        l0: *const u8,
        t0: *const u8,
        b1: *const u8,
        l1: *const u8,
        t1: *const u8,
        bd: i32,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_highbd_lpf_horizontal_6_dual_c")]
    fn aom_highbd_lpf_horizontal_6_dual_c(
        s: *mut u16,
        p: i32,
        b0: *const u8,
        l0: *const u8,
        t0: *const u8,
        b1: *const u8,
        l1: *const u8,
        t1: *const u8,
        bd: i32,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_highbd_lpf_horizontal_8_dual_c")]
    fn aom_highbd_lpf_horizontal_8_dual_c(
        s: *mut u16,
        p: i32,
        b0: *const u8,
        l0: *const u8,
        t0: *const u8,
        b1: *const u8,
        l1: *const u8,
        t1: *const u8,
        bd: i32,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_highbd_lpf_horizontal_14_dual_c")]
    fn aom_highbd_lpf_horizontal_14_dual_c(
        s: *mut u16,
        p: i32,
        b0: *const u8,
        l0: *const u8,
        t0: *const u8,
        b1: *const u8,
        l1: *const u8,
        t1: *const u8,
        bd: i32,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_highbd_lpf_vertical_4_dual_c")]
    fn aom_highbd_lpf_vertical_4_dual_c(
        s: *mut u16,
        p: i32,
        b0: *const u8,
        l0: *const u8,
        t0: *const u8,
        b1: *const u8,
        l1: *const u8,
        t1: *const u8,
        bd: i32,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_highbd_lpf_vertical_6_dual_c")]
    fn aom_highbd_lpf_vertical_6_dual_c(
        s: *mut u16,
        p: i32,
        b0: *const u8,
        l0: *const u8,
        t0: *const u8,
        b1: *const u8,
        l1: *const u8,
        t1: *const u8,
        bd: i32,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_highbd_lpf_vertical_8_dual_c")]
    fn aom_highbd_lpf_vertical_8_dual_c(
        s: *mut u16,
        p: i32,
        b0: *const u8,
        l0: *const u8,
        t0: *const u8,
        b1: *const u8,
        l1: *const u8,
        t1: *const u8,
        bd: i32,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_highbd_lpf_vertical_14_dual_c")]
    fn aom_highbd_lpf_vertical_14_dual_c(
        s: *mut u16,
        p: i32,
        b0: *const u8,
        l0: *const u8,
        t0: *const u8,
        b1: *const u8,
        l1: *const u8,
        t1: *const u8,
        bd: i32,
    );

    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_cdef_filter_8_0_c")]
    fn cdef_filter_8_0_c(
        dest: *mut c_void,
        dstride: i32,
        in_: *const u16,
        pri_strength: i32,
        sec_strength: i32,
        dir: i32,
        pri_damping: i32,
        sec_damping: i32,
        coeff_shift: i32,
        block_width: i32,
        block_height: i32,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_cdef_filter_8_1_c")]
    fn cdef_filter_8_1_c(
        dest: *mut c_void,
        dstride: i32,
        in_: *const u16,
        pri_strength: i32,
        sec_strength: i32,
        dir: i32,
        pri_damping: i32,
        sec_damping: i32,
        coeff_shift: i32,
        block_width: i32,
        block_height: i32,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_cdef_filter_8_2_c")]
    fn cdef_filter_8_2_c(
        dest: *mut c_void,
        dstride: i32,
        in_: *const u16,
        pri_strength: i32,
        sec_strength: i32,
        dir: i32,
        pri_damping: i32,
        sec_damping: i32,
        coeff_shift: i32,
        block_width: i32,
        block_height: i32,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_cdef_filter_8_3_c")]
    fn cdef_filter_8_3_c(
        dest: *mut c_void,
        dstride: i32,
        in_: *const u16,
        pri_strength: i32,
        sec_strength: i32,
        dir: i32,
        pri_damping: i32,
        sec_damping: i32,
        coeff_shift: i32,
        block_width: i32,
        block_height: i32,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_cdef_filter_16_0_c")]
    fn cdef_filter_16_0_c(
        dest: *mut c_void,
        dstride: i32,
        in_: *const u16,
        pri_strength: i32,
        sec_strength: i32,
        dir: i32,
        pri_damping: i32,
        sec_damping: i32,
        coeff_shift: i32,
        block_width: i32,
        block_height: i32,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_cdef_find_dir_c")]
    fn cdef_find_dir_c(img: *const u16, stride: i32, var: *mut i32, coeff_shift: i32) -> i32;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_cdef_find_dir_dual_c")]
    fn cdef_find_dir_dual_c(
        img1: *const u16,
        img2: *const u16,
        stride: i32,
        var1: *mut i32,
        var2: *mut i32,
        coeff_shift: i32,
        out1: *mut i32,
        out2: *mut i32,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_cdef_copy_rect8_8bit_to_16bit_c")]
    fn cdef_copy_rect8_8bit_to_16bit_c(
        dst: *mut u16,
        dstride: i32,
        src: *const u8,
        sstride: i32,
        width: i32,
        height: i32,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_cdef_copy_rect8_16bit_to_16bit_c")]
    fn cdef_copy_rect8_16bit_to_16bit_c(
        dst: *mut u16,
        dstride: i32,
        src: *const u16,
        sstride: i32,
        width: i32,
        height: i32,
    );

    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_wiener_convolve_add_src_c")]
    fn av1_wiener_convolve_add_src_c(
        src: *const u8,
        src_stride: isize,
        dst: *mut u8,
        dst_stride: isize,
        filter_x: *const i16,
        x_step_q4: i32,
        filter_y: *const i16,
        y_step_q4: i32,
        w: i32,
        h: i32,
        conv_params: *const WienerConvolveParams,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_highbd_wiener_convolve_add_src_c")]
    fn av1_highbd_wiener_convolve_add_src_c(
        src: *const u8,
        src_stride: isize,
        dst: *mut u8,
        dst_stride: isize,
        filter_x: *const i16,
        x_step_q4: i32,
        filter_y: *const i16,
        y_step_q4: i32,
        w: i32,
        h: i32,
        conv_params: *const WienerConvolveParams,
        bd: i32,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_apply_selfguided_restoration_c")]
    fn av1_apply_selfguided_restoration_c(
        dat8: *const u8,
        width: i32,
        height: i32,
        stride: i32,
        eps: i32,
        xqd: *const i32,
        dst8: *mut u8,
        dst_stride: i32,
        tmpbuf: *mut i32,
        bit_depth: i32,
        highbd: i32,
    ) -> i32;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_selfguided_restoration_c")]
    fn av1_selfguided_restoration_c(
        dgd8: *const u8,
        width: i32,
        height: i32,
        dgd_stride: i32,
        flt0: *mut i32,
        flt1: *mut i32,
        flt_stride: i32,
        sgr_params_idx: i32,
        bit_depth: i32,
        highbd: i32,
    ) -> i32;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_loop_restoration_precal")]
    fn av1_loop_restoration_precal();
}

#[rustfmt::skip]
const DR_INTRA_DERIVATIVE: [i32; 90] = [
    0,    0, 0,
    1023, 0, 0,
    547,  0, 0,
    372,  0, 0, 0, 0,
    273,  0, 0,
    215,  0, 0,
    178,  0, 0,
    151,  0, 0,
    132,  0, 0,
    116,  0, 0,
    102,  0, 0, 0,
    90,   0, 0,
    80,   0, 0,
    71,   0, 0,
    64,   0, 0,
    57,   0, 0,
    51,   0, 0,
    45,   0, 0, 0,
    40,   0, 0,
    35,   0, 0,
    31,   0, 0,
    27,   0, 0,
    23,   0, 0,
    19,   0, 0,
    15,   0, 0, 0, 0,
    11,   0, 0,
    7,    0, 0,
    3,    0, 0,
];

fn av1_get_dx(angle: i32) -> i32 {
    if angle > 0 && angle < 90 {
        DR_INTRA_DERIVATIVE[angle as usize]
    } else if angle > 90 && angle < 180 {
        DR_INTRA_DERIVATIVE[(180 - angle) as usize]
    } else {
        1
    }
}

fn av1_get_dy(angle: i32) -> i32 {
    if angle > 90 && angle < 180 {
        DR_INTRA_DERIVATIVE[(angle - 90) as usize]
    } else if angle > 180 && angle < 270 {
        DR_INTRA_DERIVATIVE[(270 - angle) as usize]
    } else {
        1
    }
}

fn av1_use_intra_edge_upsample(bs0: i32, bs1: i32, delta: i32, type_: i32) -> i32 {
    let d = delta.abs();
    let blk_wh = bs0 + bs1;
    if d == 0 || d >= 40 {
        return 0;
    }
    if type_ != 0 {
        (blk_wh <= 8) as i32
    } else {
        (blk_wh <= 16) as i32
    }
}

fn run_dr_prediction(rec: &mut GoldenRecorder) {
    const PAD: usize = 16;
    const NEIGHBORS: usize = 64 * 2 + 32;
    const SIZES: [(i32, i32); 5] = [(4, 4), (8, 8), (16, 8), (8, 16), (32, 32)];
    const Z1_ANGLES: [i32; 5] = [3, 14, 45, 73, 87];
    const Z2_ANGLES: [i32; 5] = [93, 113, 135, 157, 177];
    const Z3_ANGLES: [i32; 5] = [183, 203, 225, 247, 267];

    // Lowbd Z1, Z2, Z3
    {
        type Z1Fn =
            unsafe extern "C-unwind" fn(*mut u8, isize, i32, i32, *const u8, *const u8, i32, i32, i32);
        type Z2Fn = unsafe extern "C-unwind" fn(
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
        );
        type Z3Fn =
            unsafe extern "C-unwind" fn(*mut u8, isize, i32, i32, *const u8, *const u8, i32, i32, i32);

        let eval_z1 = |func: Z1Fn| -> String {
            let mut rnd = ACMRandom::new();
            let mut above = [0u8; NEIGHBORS + 2 * PAD];
            let mut left = [0u8; NEIGHBORS + 2 * PAD];
            let mut dst = vec![0u8; 64 * 64];
            let mut h = Sha256::new();
            for &sat in &[false, true] {
                for &(bw, bh) in &SIZES {
                    for &ang in &Z1_ANGLES {
                        for &enable_up in &[0, 1] {
                            let up = if enable_up != 0 {
                                av1_use_intra_edge_upsample(bw, bh, ang - 90, 0)
                            } else {
                                0
                            };
                            for v in above.iter_mut() {
                                *v = if sat { 255 } else { rnd.rand8() };
                            }
                            for v in left.iter_mut() {
                                *v = if sat { 255 } else { rnd.rand8() };
                            }
                            dst.fill(0);
                            // SAFETY: above/left padded by PAD on both sides; dst holds 64x64.
                            unsafe {
                                func(
                                    dst.as_mut_ptr(),
                                    64,
                                    bw,
                                    bh,
                                    above.as_ptr().add(PAD),
                                    left.as_ptr().add(PAD),
                                    up,
                                    av1_get_dx(ang),
                                    av1_get_dy(ang),
                                );
                            }
                            for r in 0..bh as usize {
                                h.update(&dst[r * 64..r * 64 + bw as usize]);
                            }
                        }
                    }
                }
            }
            h.finalize_hex()
        };
        let s = eval_z1(av1_dr_prediction_z1_c);
        let mut simd = Vec::new();
        #[cfg(target_arch = "aarch64")]
        simd.push(("neon", eval_z1(av1_dr_prediction_z1_neon)));
        #[cfg(target_arch = "x86_64")]
        {
            if std::is_x86_feature_detected!("sse4.1") {
                simd.push(("sse4.1", eval_z1(av1_dr_prediction_z1_sse4_1)));
            }
            if std::is_x86_feature_detected!("avx2") {
                simd.push(("avx2", eval_z1(av1_dr_prediction_z1_avx2)));
            }
        }
        rec.record_exact("dr_prediction/z1_lbd", s, &simd);

        let eval_z2 = |func: Z2Fn| -> String {
            let mut rnd = ACMRandom::new();
            let mut above = [0u8; NEIGHBORS + 2 * PAD];
            let mut left = [0u8; NEIGHBORS + 2 * PAD];
            let mut dst = vec![0u8; 64 * 64];
            let mut h = Sha256::new();
            for &sat in &[false, true] {
                for &(bw, bh) in &SIZES {
                    for &ang in &Z2_ANGLES {
                        for &enable_up in &[0, 1] {
                            let ua = if enable_up != 0 {
                                av1_use_intra_edge_upsample(bw, bh, ang - 90, 0)
                            } else {
                                0
                            };
                            let ul = if enable_up != 0 {
                                av1_use_intra_edge_upsample(bw, bh, ang - 180, 0)
                            } else {
                                0
                            };
                            for v in above.iter_mut() {
                                *v = if sat { 255 } else { rnd.rand8() };
                            }
                            for v in left.iter_mut() {
                                *v = if sat { 255 } else { rnd.rand8() };
                            }
                            dst.fill(0);
                            // SAFETY: above/left padded by PAD; dst holds 64x64.
                            unsafe {
                                func(
                                    dst.as_mut_ptr(),
                                    64,
                                    bw,
                                    bh,
                                    above.as_ptr().add(PAD),
                                    left.as_ptr().add(PAD),
                                    ua,
                                    ul,
                                    av1_get_dx(ang),
                                    av1_get_dy(ang),
                                );
                            }
                            for r in 0..bh as usize {
                                h.update(&dst[r * 64..r * 64 + bw as usize]);
                            }
                        }
                    }
                }
            }
            h.finalize_hex()
        };
        let s = eval_z2(av1_dr_prediction_z2_c);
        let mut simd = Vec::new();
        #[cfg(target_arch = "aarch64")]
        simd.push(("neon", eval_z2(av1_dr_prediction_z2_neon)));
        #[cfg(target_arch = "x86_64")]
        {
            if std::is_x86_feature_detected!("sse4.1") {
                simd.push(("sse4.1", eval_z2(av1_dr_prediction_z2_sse4_1)));
            }
            if std::is_x86_feature_detected!("avx2") {
                simd.push(("avx2", eval_z2(av1_dr_prediction_z2_avx2)));
            }
        }
        rec.record_exact("dr_prediction/z2_lbd", s, &simd);

        let eval_z3 = |func: Z3Fn| -> String {
            let mut rnd = ACMRandom::new();
            let mut above = [0u8; NEIGHBORS + 2 * PAD];
            let mut left = [0u8; NEIGHBORS + 2 * PAD];
            let mut dst = vec![0u8; 64 * 64];
            let mut h = Sha256::new();
            for &sat in &[false, true] {
                for &(bw, bh) in &SIZES {
                    for &ang in &Z3_ANGLES {
                        for &enable_up in &[0, 1] {
                            let up = if enable_up != 0 {
                                av1_use_intra_edge_upsample(bw, bh, ang - 180, 0)
                            } else {
                                0
                            };
                            for v in above.iter_mut() {
                                *v = if sat { 255 } else { rnd.rand8() };
                            }
                            for v in left.iter_mut() {
                                *v = if sat { 255 } else { rnd.rand8() };
                            }
                            dst.fill(0);
                            // SAFETY: above/left padded by PAD; dst holds 64x64.
                            unsafe {
                                func(
                                    dst.as_mut_ptr(),
                                    64,
                                    bw,
                                    bh,
                                    above.as_ptr().add(PAD),
                                    left.as_ptr().add(PAD),
                                    up,
                                    av1_get_dx(ang),
                                    av1_get_dy(ang),
                                );
                            }
                            for r in 0..bh as usize {
                                h.update(&dst[r * 64..r * 64 + bw as usize]);
                            }
                        }
                    }
                }
            }
            h.finalize_hex()
        };
        let s = eval_z3(av1_dr_prediction_z3_c);
        let mut simd = Vec::new();
        #[cfg(target_arch = "aarch64")]
        simd.push(("neon", eval_z3(av1_dr_prediction_z3_neon)));
        #[cfg(target_arch = "x86_64")]
        {
            if std::is_x86_feature_detected!("sse4.1") {
                simd.push(("sse4.1", eval_z3(av1_dr_prediction_z3_sse4_1)));
            }
            if std::is_x86_feature_detected!("avx2") {
                simd.push(("avx2", eval_z3(av1_dr_prediction_z3_avx2)));
            }
        }
        rec.record_exact("dr_prediction/z3_lbd", s, &simd);
    }

    // Highbd Z1, Z2, Z3
    {
        type Z1Hbd = unsafe extern "C-unwind" fn(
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
        );
        type Z2Hbd = unsafe extern "C-unwind" fn(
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
        );
        type Z3Hbd = unsafe extern "C-unwind" fn(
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
        );

        let eval_z1 = |func: Z1Hbd| -> String {
            let mut rnd = ACMRandom::new();
            let mut above = [0u16; NEIGHBORS + 2 * PAD];
            let mut left = [0u16; NEIGHBORS + 2 * PAD];
            let mut dst = vec![0u16; 64 * 64];
            let mut h = Sha256::new();
            for &bd in &[8, 10, 12] {
                let mask = ((1u32 << bd) - 1) as u16;
                for &(bw, bh) in &SIZES {
                    for &ang in &Z1_ANGLES {
                        for &enable_up in &[0, 1] {
                            let up = if enable_up != 0 {
                                av1_use_intra_edge_upsample(bw, bh, ang - 90, 0)
                            } else {
                                0
                            };
                            for v in above.iter_mut() {
                                *v = rnd.rand16() & mask;
                            }
                            for v in left.iter_mut() {
                                *v = rnd.rand16() & mask;
                            }
                            dst.fill(0);
                            // SAFETY: above/left padded by PAD; dst holds 64x64 u16.
                            unsafe {
                                func(
                                    dst.as_mut_ptr(),
                                    64,
                                    bw,
                                    bh,
                                    above.as_ptr().add(PAD),
                                    left.as_ptr().add(PAD),
                                    up,
                                    av1_get_dx(ang),
                                    av1_get_dy(ang),
                                    bd,
                                );
                            }
                            for r in 0..bh as usize {
                                h.update_u16_le(&dst[r * 64..r * 64 + bw as usize]);
                            }
                        }
                    }
                }
            }
            h.finalize_hex()
        };
        let s = eval_z1(av1_highbd_dr_prediction_z1_c);
        let mut simd = Vec::new();
        #[cfg(target_arch = "aarch64")]
        simd.push(("neon", eval_z1(av1_highbd_dr_prediction_z1_neon)));
        #[cfg(target_arch = "x86_64")]
        if std::is_x86_feature_detected!("avx2") {
            simd.push(("avx2", eval_z1(av1_highbd_dr_prediction_z1_avx2)));
        }
        rec.record_exact("dr_prediction/z1_hbd", s, &simd);

        let eval_z2 = |func: Z2Hbd| -> String {
            let mut rnd = ACMRandom::new();
            let mut above = [0u16; NEIGHBORS + 2 * PAD];
            let mut left = [0u16; NEIGHBORS + 2 * PAD];
            let mut dst = vec![0u16; 64 * 64];
            let mut h = Sha256::new();
            for &bd in &[8, 10, 12] {
                let mask = ((1u32 << bd) - 1) as u16;
                for &(bw, bh) in &SIZES {
                    for &ang in &Z2_ANGLES {
                        for &enable_up in &[0, 1] {
                            let ua = if enable_up != 0 {
                                av1_use_intra_edge_upsample(bw, bh, ang - 90, 0)
                            } else {
                                0
                            };
                            let ul = if enable_up != 0 {
                                av1_use_intra_edge_upsample(bw, bh, ang - 180, 0)
                            } else {
                                0
                            };
                            for v in above.iter_mut() {
                                *v = rnd.rand16() & mask;
                            }
                            for v in left.iter_mut() {
                                *v = rnd.rand16() & mask;
                            }
                            dst.fill(0);
                            // SAFETY: above/left padded by PAD; dst holds 64x64 u16.
                            unsafe {
                                func(
                                    dst.as_mut_ptr(),
                                    64,
                                    bw,
                                    bh,
                                    above.as_ptr().add(PAD),
                                    left.as_ptr().add(PAD),
                                    ua,
                                    ul,
                                    av1_get_dx(ang),
                                    av1_get_dy(ang),
                                    bd,
                                );
                            }
                            for r in 0..bh as usize {
                                h.update_u16_le(&dst[r * 64..r * 64 + bw as usize]);
                            }
                        }
                    }
                }
            }
            h.finalize_hex()
        };
        let s = eval_z2(av1_highbd_dr_prediction_z2_c);
        let mut simd = Vec::new();
        #[cfg(target_arch = "aarch64")]
        simd.push(("neon", eval_z2(av1_highbd_dr_prediction_z2_neon)));
        #[cfg(target_arch = "x86_64")]
        if std::is_x86_feature_detected!("avx2") {
            simd.push(("avx2", eval_z2(av1_highbd_dr_prediction_z2_avx2)));
        }
        rec.record_exact("dr_prediction/z2_hbd", s, &simd);

        let eval_z3 = |func: Z3Hbd| -> String {
            let mut rnd = ACMRandom::new();
            let mut above = [0u16; NEIGHBORS + 2 * PAD];
            let mut left = [0u16; NEIGHBORS + 2 * PAD];
            let mut dst = vec![0u16; 64 * 64];
            let mut h = Sha256::new();
            for &bd in &[8, 10, 12] {
                let mask = ((1u32 << bd) - 1) as u16;
                for &(bw, bh) in &SIZES {
                    for &ang in &Z3_ANGLES {
                        for &enable_up in &[0, 1] {
                            let up = if enable_up != 0 {
                                av1_use_intra_edge_upsample(bw, bh, ang - 180, 0)
                            } else {
                                0
                            };
                            for v in above.iter_mut() {
                                *v = rnd.rand16() & mask;
                            }
                            for v in left.iter_mut() {
                                *v = rnd.rand16() & mask;
                            }
                            dst.fill(0);
                            // SAFETY: above/left padded by PAD; dst holds 64x64 u16.
                            unsafe {
                                func(
                                    dst.as_mut_ptr(),
                                    64,
                                    bw,
                                    bh,
                                    above.as_ptr().add(PAD),
                                    left.as_ptr().add(PAD),
                                    up,
                                    av1_get_dx(ang),
                                    av1_get_dy(ang),
                                    bd,
                                );
                            }
                            for r in 0..bh as usize {
                                h.update_u16_le(&dst[r * 64..r * 64 + bw as usize]);
                            }
                        }
                    }
                }
            }
            h.finalize_hex()
        };
        let s = eval_z3(av1_highbd_dr_prediction_z3_c);
        let mut simd = Vec::new();
        #[cfg(target_arch = "aarch64")]
        simd.push(("neon", eval_z3(av1_highbd_dr_prediction_z3_neon)));
        #[cfg(target_arch = "x86_64")]
        if std::is_x86_feature_detected!("avx2") {
            simd.push(("avx2", eval_z3(av1_highbd_dr_prediction_z3_avx2)));
        }
        rec.record_exact("dr_prediction/z3_hbd", s, &simd);
    }
}

fn run_intrapred_filterintra_edge(rec: &mut GoldenRecorder) {
    // 1. Standard lowbd intra predictors (DC/DC128/DC_LEFT/DC_TOP/V/H at 16x32;
    //    PAETH/SMOOTH/SMOOTH_V/SMOOTH_H at 16x16 so both NEON and x86 SSE2/SSSE3/AVX2 apply)
    {
        type PredLbd = unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8);
        let eval_lbd = |func: PredLbd, bw: usize, bh: usize| -> String {
            let mut rnd = ACMRandom::new();
            let mut left = Aligned32([0u8; 128]);
            let mut above = Aligned32([0u8; 192]);
            let mut dst = Box::new(Aligned32([0u8; 3 * 64 * 64]));
            let stride = bw * 3;
            let mut h = Sha256::new();
            for iter in 0..20 {
                for x in -1..=(bw as isize * 2) {
                    above.0[(16 + x) as usize] = if iter == 0 { 255 } else { rnd.rand8() };
                }
                for v in left.0[..bh].iter_mut() {
                    *v = if iter == 0 { 255 } else { rnd.rand8() };
                }
                dst.0.fill(0);
                // SAFETY: above + 16 has 16 bytes before and 2*bw+1 after; dst covers bh*stride.
                unsafe {
                    func(
                        dst.0.as_mut_ptr(),
                        stride as isize,
                        above.0.as_ptr().add(16),
                        left.0.as_ptr(),
                    );
                }
                for r in 0..bh {
                    h.update(&dst.0[r * stride..r * stride + bw]);
                }
            }
            h.finalize_hex()
        };

        let mut check_lbd =
            |name: &str, bw: usize, bh: usize, c_fn: PredLbd, simd_fns: &[(&str, PredLbd)]| {
                let s = eval_lbd(c_fn, bw, bh);
                let runs: Vec<(&str, String)> = simd_fns
                    .iter()
                    .map(|&(tag, f)| (tag, eval_lbd(f, bw, bh)))
                    .collect();
                rec.record_exact(name, s, &runs);
            };

        #[cfg(target_arch = "aarch64")]
        {
            check_lbd("intrapred/lbd_dc_16x32", 16, 32, aom_dc_predictor_16x32_c, &[("neon", aom_dc_predictor_16x32_neon)]);
            check_lbd("intrapred/lbd_dc_128_16x32", 16, 32, aom_dc_128_predictor_16x32_c, &[("neon", aom_dc_128_predictor_16x32_neon)]);
            check_lbd("intrapred/lbd_dc_left_16x32", 16, 32, aom_dc_left_predictor_16x32_c, &[("neon", aom_dc_left_predictor_16x32_neon)]);
            check_lbd("intrapred/lbd_dc_top_16x32", 16, 32, aom_dc_top_predictor_16x32_c, &[("neon", aom_dc_top_predictor_16x32_neon)]);
            check_lbd("intrapred/lbd_v_16x32", 16, 32, aom_v_predictor_16x32_c, &[("neon", aom_v_predictor_16x32_neon)]);
            check_lbd("intrapred/lbd_h_16x32", 16, 32, aom_h_predictor_16x32_c, &[("neon", aom_h_predictor_16x32_neon)]);
            check_lbd("intrapred/lbd_paeth_16x16", 16, 16, aom_paeth_predictor_16x16_c, &[("neon", aom_paeth_predictor_16x16_neon)]);
            check_lbd("intrapred/lbd_smooth_16x16", 16, 16, aom_smooth_predictor_16x16_c, &[("neon", aom_smooth_predictor_16x16_neon)]);
            check_lbd("intrapred/lbd_smooth_v_16x16", 16, 16, aom_smooth_v_predictor_16x16_c, &[("neon", aom_smooth_v_predictor_16x16_neon)]);
            check_lbd("intrapred/lbd_smooth_h_16x16", 16, 16, aom_smooth_h_predictor_16x16_c, &[("neon", aom_smooth_h_predictor_16x16_neon)]);
        }
        #[cfg(target_arch = "x86_64")]
        {
            let sse2 = std::is_x86_feature_detected!("sse2");
            let ssse3 = std::is_x86_feature_detected!("ssse3");
            let avx2 = std::is_x86_feature_detected!("avx2");
            let mut v = Vec::new();
            if sse2 { v.push(("sse2", aom_dc_predictor_16x32_sse2 as PredLbd)); }
            check_lbd("intrapred/lbd_dc_16x32", 16, 32, aom_dc_predictor_16x32_c, &v);
            v.clear();
            if sse2 { v.push(("sse2", aom_dc_128_predictor_16x32_sse2 as PredLbd)); }
            check_lbd("intrapred/lbd_dc_128_16x32", 16, 32, aom_dc_128_predictor_16x32_c, &v);
            v.clear();
            if sse2 { v.push(("sse2", aom_dc_left_predictor_16x32_sse2 as PredLbd)); }
            check_lbd("intrapred/lbd_dc_left_16x32", 16, 32, aom_dc_left_predictor_16x32_c, &v);
            v.clear();
            if sse2 { v.push(("sse2", aom_dc_top_predictor_16x32_sse2 as PredLbd)); }
            check_lbd("intrapred/lbd_dc_top_16x32", 16, 32, aom_dc_top_predictor_16x32_c, &v);
            v.clear();
            if sse2 { v.push(("sse2", aom_v_predictor_16x32_sse2 as PredLbd)); }
            check_lbd("intrapred/lbd_v_16x32", 16, 32, aom_v_predictor_16x32_c, &v);
            v.clear();
            if sse2 { v.push(("sse2", aom_h_predictor_16x32_sse2 as PredLbd)); }
            check_lbd("intrapred/lbd_h_16x32", 16, 32, aom_h_predictor_16x32_c, &v);
            v.clear();
            if ssse3 { v.push(("ssse3", aom_paeth_predictor_16x16_ssse3 as PredLbd)); }
            if avx2 { v.push(("avx2", aom_paeth_predictor_16x16_avx2 as PredLbd)); }
            check_lbd("intrapred/lbd_paeth_16x16", 16, 16, aom_paeth_predictor_16x16_c, &v);
            v.clear();
            if ssse3 { v.push(("ssse3", aom_smooth_predictor_16x16_ssse3 as PredLbd)); }
            check_lbd("intrapred/lbd_smooth_16x16", 16, 16, aom_smooth_predictor_16x16_c, &v);
            v.clear();
            if ssse3 { v.push(("ssse3", aom_smooth_v_predictor_16x16_ssse3 as PredLbd)); }
            check_lbd("intrapred/lbd_smooth_v_16x16", 16, 16, aom_smooth_v_predictor_16x16_c, &v);
            v.clear();
            if ssse3 { v.push(("ssse3", aom_smooth_h_predictor_16x16_ssse3 as PredLbd)); }
            check_lbd("intrapred/lbd_smooth_h_16x16", 16, 16, aom_smooth_h_predictor_16x16_c, &v);
        }
    }

    // 2. Highbd intra predictors (8x16, 12-bit)
    {
        type PredHbd = unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32);
        let eval_hbd = |func: PredHbd| -> String {
            let mut rnd = ACMRandom::new();
            let mut left = Aligned32([0u16; 128]);
            let mut above = Aligned32([0u16; 192]);
            let mut dst = Box::new(Aligned32([0u16; 3 * 64 * 64]));
            let (bw, bh, stride, bd) = (8usize, 16usize, 24usize, 12i32);
            let mask: u16 = (1 << bd) - 1;
            let mut h = Sha256::new();
            for iter in 0..20 {
                for x in -1..=(bw as isize * 2) {
                    above.0[(16 + x) as usize] = if iter == 0 { mask } else { rnd.rand16() & mask };
                }
                for v in left.0[..bh].iter_mut() {
                    *v = if iter == 0 { mask } else { rnd.rand16() & mask };
                }
                dst.0.fill(0);
                // SAFETY: above + 16 has 16 samples before and 2*bw+1 after; dst covers bh*stride.
                unsafe {
                    func(
                        dst.0.as_mut_ptr(),
                        stride as isize,
                        above.0.as_ptr().add(16),
                        left.0.as_ptr(),
                        bd,
                    );
                }
                for r in 0..bh {
                    h.update_u16_le(&dst.0[r * stride..r * stride + bw]);
                }
            }
            h.finalize_hex()
        };

        let mut check_hbd = |name: &str, c_fn: PredHbd, simd_fns: &[(&str, PredHbd)]| {
            let s = eval_hbd(c_fn);
            let runs: Vec<(&str, String)> =
                simd_fns.iter().map(|&(tag, f)| (tag, eval_hbd(f))).collect();
            rec.record_exact(name, s, &runs);
        };

        #[cfg(target_arch = "aarch64")]
        {
            check_hbd("intrapred/hbd_dc_8x16", aom_highbd_dc_predictor_8x16_c, &[("neon", aom_highbd_dc_predictor_8x16_neon)]);
            check_hbd("intrapred/hbd_dc_128_8x16", aom_highbd_dc_128_predictor_8x16_c, &[("neon", aom_highbd_dc_128_predictor_8x16_neon)]);
            check_hbd("intrapred/hbd_dc_left_8x16", aom_highbd_dc_left_predictor_8x16_c, &[("neon", aom_highbd_dc_left_predictor_8x16_neon)]);
            check_hbd("intrapred/hbd_dc_top_8x16", aom_highbd_dc_top_predictor_8x16_c, &[("neon", aom_highbd_dc_top_predictor_8x16_neon)]);
            check_hbd("intrapred/hbd_v_8x16", aom_highbd_v_predictor_8x16_c, &[("neon", aom_highbd_v_predictor_8x16_neon)]);
            check_hbd("intrapred/hbd_h_8x16", aom_highbd_h_predictor_8x16_c, &[("neon", aom_highbd_h_predictor_8x16_neon)]);
            check_hbd("intrapred/hbd_paeth_8x16", aom_highbd_paeth_predictor_8x16_c, &[("neon", aom_highbd_paeth_predictor_8x16_neon)]);
            check_hbd("intrapred/hbd_smooth_8x16", aom_highbd_smooth_predictor_8x16_c, &[("neon", aom_highbd_smooth_predictor_8x16_neon)]);
            check_hbd("intrapred/hbd_smooth_v_8x16", aom_highbd_smooth_v_predictor_8x16_c, &[("neon", aom_highbd_smooth_v_predictor_8x16_neon)]);
            check_hbd("intrapred/hbd_smooth_h_8x16", aom_highbd_smooth_h_predictor_8x16_c, &[("neon", aom_highbd_smooth_h_predictor_8x16_neon)]);
        }
        #[cfg(target_arch = "x86_64")]
        {
            let sse2 = std::is_x86_feature_detected!("sse2");
            let mut v = Vec::new();
            if sse2 { v.push(("sse2", aom_highbd_dc_predictor_8x16_sse2 as PredHbd)); }
            check_hbd("intrapred/hbd_dc_8x16", aom_highbd_dc_predictor_8x16_c, &v);
            v.clear();
            if sse2 { v.push(("sse2", aom_highbd_dc_128_predictor_8x16_sse2 as PredHbd)); }
            check_hbd("intrapred/hbd_dc_128_8x16", aom_highbd_dc_128_predictor_8x16_c, &v);
            v.clear();
            if sse2 { v.push(("sse2", aom_highbd_dc_left_predictor_8x16_sse2 as PredHbd)); }
            check_hbd("intrapred/hbd_dc_left_8x16", aom_highbd_dc_left_predictor_8x16_c, &v);
            v.clear();
            if sse2 { v.push(("sse2", aom_highbd_dc_top_predictor_8x16_sse2 as PredHbd)); }
            check_hbd("intrapred/hbd_dc_top_8x16", aom_highbd_dc_top_predictor_8x16_c, &v);
            v.clear();
            if sse2 { v.push(("sse2", aom_highbd_v_predictor_8x16_sse2 as PredHbd)); }
            check_hbd("intrapred/hbd_v_8x16", aom_highbd_v_predictor_8x16_c, &v);
            v.clear();
            if sse2 { v.push(("sse2", aom_highbd_h_predictor_8x16_sse2 as PredHbd)); }
            check_hbd("intrapred/hbd_h_8x16", aom_highbd_h_predictor_8x16_c, &v);
            check_hbd("intrapred/hbd_paeth_8x16", aom_highbd_paeth_predictor_8x16_c, &[]);
            check_hbd("intrapred/hbd_smooth_8x16", aom_highbd_smooth_predictor_8x16_c, &[]);
            check_hbd("intrapred/hbd_smooth_v_8x16", aom_highbd_smooth_v_predictor_8x16_c, &[]);
            check_hbd("intrapred/hbd_smooth_h_8x16", aom_highbd_smooth_h_predictor_8x16_c, &[]);
        }
    }

    // 3. FilterIntra (`av1_filter_intra_predictor`)
    {
        type FilterIntraFn =
            unsafe extern "C-unwind" fn(*mut u8, isize, u8, *const u8, *const u8, i32);
        const TX_W: [usize; 19] = [
            4, 8, 16, 32, 64, 4, 8, 8, 16, 16, 32, 32, 64, 4, 16, 8, 32, 16, 64,
        ];
        const TX_H: [usize; 19] = [
            4, 8, 16, 32, 64, 8, 4, 16, 8, 32, 16, 64, 32, 16, 4, 32, 8, 64, 16,
        ];
        let eval = |func: FilterIntraFn| -> String {
            let mut rnd = ACMRandom::new();
            let mut alloc = [0u8; 65];
            let mut dst = vec![0u8; 32 * 32];
            let mut h = Sha256::new();
            for mode in 0..5 {
                for &tx_size in &[0u8, 1, 2, 3, 5, 7, 10] {
                    let (w, bh) = (TX_W[tx_size as usize], TX_H[tx_size as usize]);
                    for v in alloc.iter_mut() {
                        *v = rnd.rand8();
                    }
                    dst.fill(0);
                    // SAFETY: above = alloc + 32, passed as above + 1; left = alloc.
                    unsafe {
                        let left = alloc.as_ptr();
                        let above = left.add(32);
                        func(dst.as_mut_ptr(), w as isize, tx_size, above.add(1), left, mode);
                    }
                    h.update(&dst[..w * bh]);
                }
            }
            h.finalize_hex()
        };
        let s = eval(av1_filter_intra_predictor_c);
        let mut simd = Vec::new();
        #[cfg(target_arch = "aarch64")]
        simd.push(("neon", eval(av1_filter_intra_predictor_neon)));
        #[cfg(target_arch = "x86_64")]
        if std::is_x86_feature_detected!("sse4.1") {
            simd.push(("sse4.1", eval(av1_filter_intra_predictor_sse4_1)));
        }
        rec.record_exact("intrapred/filter_intra_predictor", s, &simd);
    }

    // 4. Intra edge upsample & filter (lowbd & highbd)
    {
        type Up8 = unsafe extern "C-unwind" fn(*mut u8, i32);
        type Fe8 = unsafe extern "C-unwind" fn(*mut u8, i32, i32);
        type Up16 = unsafe extern "C-unwind" fn(*mut u16, i32, i32);
        type Fe16 = unsafe extern "C-unwind" fn(*mut u16, i32, i32);

        let eval_up8 = |func: Up8| -> String {
            let mut rnd = ACMRandom::new();
            let mut edge = [0u8; 192];
            let mut h = Sha256::new();
            for &sz in &[4, 8, 12, 16] {
                for _ in 0..8 {
                    let mut pix = 0u8;
                    for v in edge[..(16 + sz as usize)].iter_mut() {
                        pix = rnd.rand8();
                        *v = pix;
                    }
                    edge[16 + sz as usize..].fill(pix);
                    // SAFETY: edge + 16 has 16 bytes before and 176 bytes after.
                    unsafe { func(edge.as_mut_ptr().add(16), sz) };
                    let max_idx = ((sz - 1) * 2) as isize;
                    let start = (16isize - 2) as usize;
                    let end = (16isize + max_idx + 1) as usize;
                    h.update(&edge[start..end]);
                }
            }
            h.finalize_hex()
        };
        let s = eval_up8(av1_upsample_intra_edge_c);
        let mut simd = Vec::new();
        #[cfg(target_arch = "aarch64")]
        simd.push(("neon", eval_up8(av1_upsample_intra_edge_neon)));
        #[cfg(target_arch = "x86_64")]
        if std::is_x86_feature_detected!("sse4.1") {
            simd.push(("sse4.1", eval_up8(av1_upsample_intra_edge_sse4_1)));
        }
        rec.record_exact("intra_edge/upsample_lbd", s, &simd);

        let eval_fe8 = |func: Fe8| -> String {
            let mut rnd = ACMRandom::new();
            // Extra tail padding satisfies SSE4.1's 16-byte over-read at the end of the edge.
            let mut edge = [0u8; 192];
            let mut h = Sha256::new();
            for &sz in &[5, 9, 17, 33, 65] {
                for strength in 1..=3 {
                    edge.fill(0);
                    for v in edge[..160].iter_mut() {
                        *v = rnd.rand8();
                    }
                    // SAFETY: edge + 15 has 15 bytes before and 177 bytes after.
                    unsafe { func(edge.as_mut_ptr().add(15), sz, strength) };
                    h.update(&edge[15..15 + sz as usize]);
                }
            }
            h.finalize_hex()
        };
        let s = eval_fe8(av1_filter_intra_edge_c);
        let mut simd = Vec::new();
        #[cfg(target_arch = "aarch64")]
        simd.push(("neon", eval_fe8(av1_filter_intra_edge_neon)));
        #[cfg(target_arch = "x86_64")]
        if std::is_x86_feature_detected!("sse4.1") {
            simd.push(("sse4.1", eval_fe8(av1_filter_intra_edge_sse4_1)));
        }
        rec.record_exact("intra_edge/filter_lbd", s, &simd);

        let eval_up16 = |func: Up16| -> String {
            let mut rnd = ACMRandom::new();
            let mut edge = [0u16; 192];
            let mut h = Sha256::new();
            for &bd in &[10, 12] {
                let mask = ((1u32 << bd) - 1) as u16;
                for &sz in &[4, 8, 12, 16] {
                    let mut pix = 0u16;
                    for v in edge[..(16 + sz as usize)].iter_mut() {
                        pix = rnd.rand16() & mask;
                        *v = pix;
                    }
                    edge[16 + sz as usize..].fill(pix);
                    // SAFETY: edge + 16 has 16 samples before and 176 after.
                    unsafe { func(edge.as_mut_ptr().add(16), sz, bd) };
                    let max_idx = ((sz - 1) * 2) as isize;
                    let start = (16isize - 2) as usize;
                    let end = (16isize + max_idx + 1) as usize;
                    h.update_u16_le(&edge[start..end]);
                }
            }
            h.finalize_hex()
        };
        let s = eval_up16(av1_highbd_upsample_intra_edge_c);
        let mut simd = Vec::new();
        #[cfg(target_arch = "aarch64")]
        simd.push(("neon", eval_up16(av1_highbd_upsample_intra_edge_neon)));
        #[cfg(target_arch = "x86_64")]
        if std::is_x86_feature_detected!("sse4.1") {
            simd.push(("sse4.1", eval_up16(av1_highbd_upsample_intra_edge_sse4_1)));
        }
        rec.record_exact("intra_edge/upsample_hbd", s, &simd);

        let eval_fe16 = |func: Fe16| -> String {
            let mut rnd = ACMRandom::new();
            let mut edge = [0u16; 192];
            let mut h = Sha256::new();
            for &sz in &[5, 9, 17, 33, 65] {
                for strength in 1..=3 {
                    edge.fill(0);
                    for v in edge[..160].iter_mut() {
                        *v = rnd.rand12();
                    }
                    // SAFETY: edge + 15 has 15 samples before and 177 after.
                    unsafe { func(edge.as_mut_ptr().add(15), sz, strength) };
                    h.update_u16_le(&edge[15..15 + sz as usize]);
                }
            }
            h.finalize_hex()
        };
        let s = eval_fe16(av1_highbd_filter_intra_edge_c);
        let mut simd = Vec::new();
        #[cfg(target_arch = "aarch64")]
        simd.push(("neon", eval_fe16(av1_highbd_filter_intra_edge_neon)));
        #[cfg(target_arch = "x86_64")]
        if std::is_x86_feature_detected!("sse4.1") {
            simd.push(("sse4.1", eval_fe16(av1_highbd_filter_intra_edge_sse4_1)));
        }
        rec.record_exact("intra_edge/filter_hbd", s, &simd);
    }
}

fn run_cfl(rec: &mut GoldenRecorder) {
    const LINE: usize = 32;
    const SQ: usize = LINE * LINE;
    const CFL_TXS: [(u8, usize, usize); 5] = [
        (0, 4, 4),
        (1, 8, 8),
        (2, 16, 16),
        (3, 32, 32),
        (7, 8, 16),
    ];

    // 1. Subtract average
    {
        type GetSubAvg = unsafe extern "C-unwind" fn(u8) -> cfl_subtract_average_fn;
        let eval = |getter: GetSubAvg| -> String {
            let mut h = Sha256::new();
            for &(tx, w, bh) in &CFL_TXS {
                // SAFETY: plain table lookup.
                let func = unsafe { getter(tx).unwrap() };
                let mut rnd = ACMRandom::new();
                let mut data = [0u16; SQ];
                let mut dst = [0i16; SQ];
                for _ in 0..6 {
                    for r in 0..bh {
                        for c in 0..w {
                            data[r * LINE + c] = rnd.rand15();
                        }
                    }
                    dst.fill(0);
                    // SAFETY: SQ buffers at stride LINE.
                    unsafe { func(data.as_ptr(), dst.as_mut_ptr()) };
                    for r in 0..bh {
                        h.update_i16_le(&dst[r * LINE..r * LINE + w]);
                    }
                }
            }
            h.finalize_hex()
        };
        let s = eval(cfl_get_subtract_average_fn_c);
        let mut simd = Vec::new();
        #[cfg(target_arch = "aarch64")]
        simd.push(("neon", eval(cfl_get_subtract_average_fn_neon)));
        #[cfg(target_arch = "x86_64")]
        {
            if std::is_x86_feature_detected!("sse2") {
                simd.push(("sse2", eval(cfl_get_subtract_average_fn_sse2)));
            }
            if std::is_x86_feature_detected!("avx2") {
                simd.push(("avx2", eval(cfl_get_subtract_average_fn_avx2)));
            }
        }
        rec.record_exact("cfl/subtract_average", s, &simd);
    }

    // 2. Luma subsampling (420, 422, 444) for LBD & HBD
    {
        type GetSubLbd = unsafe extern "C-unwind" fn(u8) -> cfl_subsample_lbd_fn;
        type GetSubHbd = unsafe extern "C-unwind" fn(u8) -> cfl_subsample_hbd_fn;
        let eval_sub_lbd = |getter: GetSubLbd, sw: usize, sh: usize| -> String {
            let mut h = Sha256::new();
            for &(tx, w, bh) in &CFL_TXS {
                // SAFETY: plain table lookup.
                let func = unsafe { getter(tx).unwrap() };
                let mut rnd = ACMRandom::new();
                let mut data = [0u8; SQ];
                let mut out = [0u16; SQ];
                for r in 0..bh {
                    for c in 0..w {
                        data[r * LINE + c] = rnd.rand8();
                    }
                }
                out.fill(0);
                // SAFETY: SQ buffers at stride LINE.
                unsafe { func(data.as_ptr(), LINE as i32, out.as_mut_ptr()) };
                for r in 0..(bh >> sh) {
                    h.update_u16_le(&out[r * LINE..r * LINE + (w >> sw)]);
                }
            }
            h.finalize_hex()
        };
        let eval_sub_hbd = |getter: GetSubHbd, sw: usize, sh: usize| -> String {
            let mut h = Sha256::new();
            for &(tx, w, bh) in &CFL_TXS {
                // SAFETY: plain table lookup.
                let func = unsafe { getter(tx).unwrap() };
                let mut rnd = ACMRandom::new();
                let mut data = [0u16; SQ];
                let mut out = [0u16; SQ];
                for r in 0..bh {
                    for c in 0..w {
                        data[r * LINE + c] = rnd.rand12();
                    }
                }
                out.fill(0);
                // SAFETY: SQ buffers at stride LINE.
                unsafe { func(data.as_ptr(), LINE as i32, out.as_mut_ptr()) };
                for r in 0..(bh >> sh) {
                    h.update_u16_le(&out[r * LINE..r * LINE + (w >> sw)]);
                }
            }
            h.finalize_hex()
        };

        for (name, sw, sh, c_get, neon_or_x86_lbd) in [
            ("cfl/subsample_420_lbd", 1usize, 1usize, cfl_get_luma_subsampling_420_lbd_c as GetSubLbd, 0u8),
            ("cfl/subsample_422_lbd", 1, 0, cfl_get_luma_subsampling_422_lbd_c as GetSubLbd, 1),
            ("cfl/subsample_444_lbd", 0, 0, cfl_get_luma_subsampling_444_lbd_c as GetSubLbd, 2),
        ] {
            let s = eval_sub_lbd(c_get, sw, sh);
            let mut simd = Vec::new();
            #[cfg(target_arch = "aarch64")]
            {
                let f: GetSubLbd = match neon_or_x86_lbd {
                    0 => cfl_get_luma_subsampling_420_lbd_neon,
                    1 => cfl_get_luma_subsampling_422_lbd_neon,
                    _ => cfl_get_luma_subsampling_444_lbd_neon,
                };
                simd.push(("neon", eval_sub_lbd(f, sw, sh)));
            }
            #[cfg(target_arch = "x86_64")]
            {
                if std::is_x86_feature_detected!("ssse3") {
                    let f: GetSubLbd = match neon_or_x86_lbd {
                        0 => cfl_get_luma_subsampling_420_lbd_ssse3,
                        1 => cfl_get_luma_subsampling_422_lbd_ssse3,
                        _ => cfl_get_luma_subsampling_444_lbd_ssse3,
                    };
                    simd.push(("ssse3", eval_sub_lbd(f, sw, sh)));
                }
                if std::is_x86_feature_detected!("avx2") {
                    let f: GetSubLbd = match neon_or_x86_lbd {
                        0 => cfl_get_luma_subsampling_420_lbd_avx2,
                        1 => cfl_get_luma_subsampling_422_lbd_avx2,
                        _ => cfl_get_luma_subsampling_444_lbd_avx2,
                    };
                    simd.push(("avx2", eval_sub_lbd(f, sw, sh)));
                }
            }
            rec.record_exact(name, s, &simd);
        }

        for (name, sw, sh, c_get, idx) in [
            ("cfl/subsample_420_hbd", 1usize, 1usize, cfl_get_luma_subsampling_420_hbd_c as GetSubHbd, 0u8),
            ("cfl/subsample_422_hbd", 1, 0, cfl_get_luma_subsampling_422_hbd_c as GetSubHbd, 1),
            ("cfl/subsample_444_hbd", 0, 0, cfl_get_luma_subsampling_444_hbd_c as GetSubHbd, 2),
        ] {
            let s = eval_sub_hbd(c_get, sw, sh);
            let mut simd = Vec::new();
            #[cfg(target_arch = "aarch64")]
            {
                let f: GetSubHbd = match idx {
                    0 => cfl_get_luma_subsampling_420_hbd_neon,
                    1 => cfl_get_luma_subsampling_422_hbd_neon,
                    _ => cfl_get_luma_subsampling_444_hbd_neon,
                };
                simd.push(("neon", eval_sub_hbd(f, sw, sh)));
            }
            #[cfg(target_arch = "x86_64")]
            {
                if std::is_x86_feature_detected!("ssse3") {
                    let f: GetSubHbd = match idx {
                        0 => cfl_get_luma_subsampling_420_hbd_ssse3,
                        1 => cfl_get_luma_subsampling_422_hbd_ssse3,
                        _ => cfl_get_luma_subsampling_444_hbd_ssse3,
                    };
                    simd.push(("ssse3", eval_sub_hbd(f, sw, sh)));
                }
                if std::is_x86_feature_detected!("avx2") {
                    let f: GetSubHbd = match idx {
                        0 => cfl_get_luma_subsampling_420_hbd_avx2,
                        1 => cfl_get_luma_subsampling_422_hbd_avx2,
                        _ => cfl_get_luma_subsampling_444_hbd_avx2,
                    };
                    simd.push(("avx2", eval_sub_hbd(f, sw, sh)));
                }
            }
            rec.record_exact(name, s, &simd);
        }
    }

    // 3. CFL predict (LBD & HBD)
    {
        type GetPredLbd = unsafe extern "C-unwind" fn(u8) -> cfl_predict_lbd_fn;
        type GetPredHbd = unsafe extern "C-unwind" fn(u8) -> cfl_predict_hbd_fn;

        let eval_pred_lbd = |getter: GetPredLbd| -> String {
            let mut h = Sha256::new();
            for &(tx, w, bh) in &CFL_TXS {
                // SAFETY: plain table lookup.
                let func = unsafe { getter(tx).unwrap() };
                let mut rnd = ACMRandom::new();
                let mut chroma = Aligned32([0u8; SQ]);
                let mut luma = Aligned32([0i16; SQ]);
                for _ in 0..6 {
                    let alpha_q3 = rnd.pseudo_uniform(33) - 16;
                    let dc = rnd.rand8();
                    for r in 0..bh {
                        for c in 0..w {
                            chroma.0[r * LINE + c] = dc;
                            luma.0[r * LINE + c] = rnd.pseudo_uniform(1 << 11) as i16;
                        }
                    }
                    // SAFETY: aligned SQ buffers at stride LINE.
                    unsafe { func(luma.0.as_ptr(), chroma.0.as_mut_ptr(), LINE as i32, alpha_q3) };
                    for r in 0..bh {
                        h.update(&chroma.0[r * LINE..r * LINE + w]);
                    }
                }
            }
            h.finalize_hex()
        };
        let s = eval_pred_lbd(cfl_get_predict_lbd_fn_c);
        let mut simd = Vec::new();
        #[cfg(target_arch = "aarch64")]
        simd.push(("neon", eval_pred_lbd(cfl_get_predict_lbd_fn_neon)));
        #[cfg(target_arch = "x86_64")]
        {
            if std::is_x86_feature_detected!("ssse3") {
                simd.push(("ssse3", eval_pred_lbd(cfl_get_predict_lbd_fn_ssse3)));
            }
            if std::is_x86_feature_detected!("avx2") {
                simd.push(("avx2", eval_pred_lbd(cfl_get_predict_lbd_fn_avx2)));
            }
        }
        rec.record_exact("cfl/predict_lbd", s, &simd);

        let eval_pred_hbd = |getter: GetPredHbd| -> String {
            let mut h = Sha256::new();
            for &bd in &[10, 12] {
                for &(tx, w, bh) in &CFL_TXS {
                    // SAFETY: plain table lookup.
                    let func = unsafe { getter(tx).unwrap() };
                    let mut rnd = ACMRandom::new();
                    let mut chroma = Aligned32([0u16; SQ]);
                    let mut luma = Aligned32([0i16; SQ]);
                    for _ in 0..4 {
                        let alpha_q3 = rnd.pseudo_uniform(33) - 16;
                        let dc = rnd.pseudo_uniform(1 << bd) as u16;
                        for r in 0..bh {
                            for c in 0..w {
                                chroma.0[r * LINE + c] = dc;
                                luma.0[r * LINE + c] = rnd.pseudo_uniform(1 << (bd + 3)) as i16;
                            }
                        }
                        // SAFETY: aligned SQ buffers at stride LINE.
                        unsafe {
                            func(
                                luma.0.as_ptr(),
                                chroma.0.as_mut_ptr(),
                                LINE as i32,
                                alpha_q3,
                                bd,
                            );
                        }
                        for r in 0..bh {
                            h.update_u16_le(&chroma.0[r * LINE..r * LINE + w]);
                        }
                    }
                }
            }
            h.finalize_hex()
        };
        let s = eval_pred_hbd(cfl_get_predict_hbd_fn_c);
        let mut simd = Vec::new();
        #[cfg(target_arch = "aarch64")]
        simd.push(("neon", eval_pred_hbd(cfl_get_predict_hbd_fn_neon)));
        #[cfg(target_arch = "x86_64")]
        {
            if std::is_x86_feature_detected!("ssse3") {
                simd.push(("ssse3", eval_pred_hbd(cfl_get_predict_hbd_fn_ssse3)));
            }
            if std::is_x86_feature_detected!("avx2") {
                simd.push(("avx2", eval_pred_hbd(cfl_get_predict_hbd_fn_avx2)));
            }
        }
        rec.record_exact("cfl/predict_hbd", s, &simd);
    }
}

fn run_loopfilter(rec: &mut GoldenRecorder) {
    type LpfLbd = unsafe extern "C-unwind" fn(*mut u8, i32, *const u8, *const u8, *const u8);
    type LpfLbdDual = unsafe extern "C-unwind" fn(
        *mut u8,
        i32,
        *const u8,
        *const u8,
        *const u8,
        *const u8,
        *const u8,
        *const u8,
    );
    type LpfHbd = unsafe extern "C-unwind" fn(*mut u16, i32, *const u8, *const u8, *const u8, i32);
    type LpfHbdDual = unsafe extern "C-unwind" fn(
        *mut u16,
        i32,
        *const u8,
        *const u8,
        *const u8,
        *const u8,
        *const u8,
        *const u8,
        i32,
    );

    let fill_lbd = |rnd: &mut ACMRandom, buf: &mut [u8; 1024]| {
        let mut prev = rnd.rand8();
        for v in buf.iter_mut() {
            if rnd.rand8() & 3 == 0 {
                prev = rnd.rand8();
            } else {
                let step = rnd.pseudo_uniform(7) - 3;
                prev = (prev as i32 + step).clamp(0, 255) as u8;
            }
            *v = prev;
        }
    };
    let fill_hbd = |rnd: &mut ACMRandom, buf: &mut [u16; 1024], mask: u16| {
        let mut prev = rnd.rand16() & mask;
        for v in buf.iter_mut() {
            if rnd.rand8() & 3 == 0 {
                prev = rnd.rand16() & mask;
            } else {
                let step = rnd.pseudo_uniform(15) - 7;
                prev = (prev as i32 + step).clamp(0, mask as i32) as u16;
            }
            *v = prev;
        }
    };

    // Single/quad LBD loopfilter group
    let eval_lbd_set = |fns: [LpfLbd; 16]| -> String {
        let mut rnd = ACMRandom::new();
        let mut buf = Aligned32([0u8; 1024]);
        let mut h = Sha256::new();
        for func in fns {
            for _ in 0..8 {
                fill_lbd(&mut rnd, &mut buf.0);
                let blim = Aligned32([(rnd.pseudo_uniform(194)) as u8; 16]);
                let lim = Aligned32([(rnd.pseudo_uniform(64)) as u8; 16]);
                let thresh = Aligned32([(rnd.pseudo_uniform(4)) as u8; 16]);
                // SAFETY: 32x32 buffer filtered at offset 8 + 8*32.
                unsafe {
                    func(
                        buf.0.as_mut_ptr().add(8 + 8 * 32),
                        32,
                        blim.0.as_ptr(),
                        lim.0.as_ptr(),
                        thresh.0.as_ptr(),
                    );
                }
                h.update(&buf.0);
            }
        }
        h.finalize_hex()
    };

    let c_lbd: [LpfLbd; 16] = [
        aom_lpf_horizontal_4_c,
        aom_lpf_horizontal_6_c,
        aom_lpf_horizontal_8_c,
        aom_lpf_horizontal_14_c,
        aom_lpf_vertical_4_c,
        aom_lpf_vertical_6_c,
        aom_lpf_vertical_8_c,
        aom_lpf_vertical_14_c,
        aom_lpf_horizontal_4_quad_c,
        aom_lpf_horizontal_6_quad_c,
        aom_lpf_horizontal_8_quad_c,
        aom_lpf_horizontal_14_quad_c,
        aom_lpf_vertical_4_quad_c,
        aom_lpf_vertical_6_quad_c,
        aom_lpf_vertical_8_quad_c,
        aom_lpf_vertical_14_quad_c,
    ];
    {
        let s = eval_lbd_set(c_lbd);
        let mut simd = Vec::new();
        #[cfg(target_arch = "aarch64")]
        simd.push((
            "neon",
            eval_lbd_set([
                aom_lpf_horizontal_4_neon,
                aom_lpf_horizontal_6_neon,
                aom_lpf_horizontal_8_neon,
                aom_lpf_horizontal_14_neon,
                aom_lpf_vertical_4_neon,
                aom_lpf_vertical_6_neon,
                aom_lpf_vertical_8_neon,
                aom_lpf_vertical_14_neon,
                aom_lpf_horizontal_4_quad_neon,
                aom_lpf_horizontal_6_quad_neon,
                aom_lpf_horizontal_8_quad_neon,
                aom_lpf_horizontal_14_quad_neon,
                aom_lpf_vertical_4_quad_neon,
                aom_lpf_vertical_6_quad_neon,
                aom_lpf_vertical_8_quad_neon,
                aom_lpf_vertical_14_quad_neon,
            ]),
        ));
        #[cfg(target_arch = "x86_64")]
        {
            if std::is_x86_feature_detected!("sse2") {
                simd.push((
                    "sse2",
                    eval_lbd_set([
                        aom_lpf_horizontal_4_sse2,
                        aom_lpf_horizontal_6_sse2,
                        aom_lpf_horizontal_8_sse2,
                        aom_lpf_horizontal_14_sse2,
                        aom_lpf_vertical_4_sse2,
                        aom_lpf_vertical_6_sse2,
                        aom_lpf_vertical_8_sse2,
                        aom_lpf_vertical_14_sse2,
                        aom_lpf_horizontal_4_quad_sse2,
                        aom_lpf_horizontal_6_quad_sse2,
                        aom_lpf_horizontal_8_quad_sse2,
                        aom_lpf_horizontal_14_quad_sse2,
                        aom_lpf_vertical_4_quad_sse2,
                        aom_lpf_vertical_6_quad_sse2,
                        aom_lpf_vertical_8_quad_sse2,
                        aom_lpf_vertical_14_quad_sse2,
                    ]),
                ));
            }
            if std::is_x86_feature_detected!("avx2") {
                simd.push((
                    "avx2",
                    eval_lbd_set([
                        aom_lpf_horizontal_4_sse2,
                        aom_lpf_horizontal_6_sse2,
                        aom_lpf_horizontal_8_sse2,
                        aom_lpf_horizontal_14_sse2,
                        aom_lpf_vertical_4_sse2,
                        aom_lpf_vertical_6_sse2,
                        aom_lpf_vertical_8_sse2,
                        aom_lpf_vertical_14_sse2,
                        aom_lpf_horizontal_4_quad_sse2,
                        aom_lpf_horizontal_6_quad_avx2,
                        aom_lpf_horizontal_8_quad_avx2,
                        aom_lpf_horizontal_14_quad_avx2,
                        aom_lpf_vertical_4_quad_sse2,
                        aom_lpf_vertical_6_quad_sse2,
                        aom_lpf_vertical_8_quad_sse2,
                        aom_lpf_vertical_14_quad_avx2,
                    ]),
                ));
            }
        }
        rec.record_exact("loopfilter/lbd_single_and_quad", s, &simd);
    }

    // Dual LBD loopfilter group
    let eval_lbd_dual = |fns: [LpfLbdDual; 8]| -> String {
        let mut rnd = ACMRandom::new();
        let mut buf = Aligned32([0u8; 1024]);
        let mut h = Sha256::new();
        for func in fns {
            for _ in 0..8 {
                fill_lbd(&mut rnd, &mut buf.0);
                let b0 = Aligned32([(rnd.pseudo_uniform(194)) as u8; 16]);
                let l0 = Aligned32([(rnd.pseudo_uniform(64)) as u8; 16]);
                let t0 = Aligned32([(rnd.pseudo_uniform(4)) as u8; 16]);
                let b1 = Aligned32([(rnd.pseudo_uniform(194)) as u8; 16]);
                let l1 = Aligned32([(rnd.pseudo_uniform(64)) as u8; 16]);
                let t1 = Aligned32([(rnd.pseudo_uniform(4)) as u8; 16]);
                // SAFETY: 32x32 buffer filtered at offset 8 + 8*32.
                unsafe {
                    func(
                        buf.0.as_mut_ptr().add(8 + 8 * 32),
                        32,
                        b0.0.as_ptr(),
                        l0.0.as_ptr(),
                        t0.0.as_ptr(),
                        b1.0.as_ptr(),
                        l1.0.as_ptr(),
                        t1.0.as_ptr(),
                    );
                }
                h.update(&buf.0);
            }
        }
        h.finalize_hex()
    };
    {
        let s = eval_lbd_dual([
            aom_lpf_horizontal_4_dual_c,
            aom_lpf_horizontal_6_dual_c,
            aom_lpf_horizontal_8_dual_c,
            aom_lpf_horizontal_14_dual_c,
            aom_lpf_vertical_4_dual_c,
            aom_lpf_vertical_6_dual_c,
            aom_lpf_vertical_8_dual_c,
            aom_lpf_vertical_14_dual_c,
        ]);
        let mut simd = Vec::new();
        #[cfg(target_arch = "aarch64")]
        simd.push((
            "neon",
            eval_lbd_dual([
                aom_lpf_horizontal_4_dual_neon,
                aom_lpf_horizontal_6_dual_neon,
                aom_lpf_horizontal_8_dual_neon,
                aom_lpf_horizontal_14_dual_neon,
                aom_lpf_vertical_4_dual_neon,
                aom_lpf_vertical_6_dual_neon,
                aom_lpf_vertical_8_dual_neon,
                aom_lpf_vertical_14_dual_neon,
            ]),
        ));
        #[cfg(target_arch = "x86_64")]
        if std::is_x86_feature_detected!("sse2") {
            simd.push((
                "sse2",
                eval_lbd_dual([
                    aom_lpf_horizontal_4_dual_sse2,
                    aom_lpf_horizontal_6_dual_sse2,
                    aom_lpf_horizontal_8_dual_sse2,
                    aom_lpf_horizontal_14_dual_sse2,
                    aom_lpf_vertical_4_dual_sse2,
                    aom_lpf_vertical_6_dual_sse2,
                    aom_lpf_vertical_8_dual_sse2,
                    aom_lpf_vertical_14_dual_sse2,
                ]),
            ));
        }
        rec.record_exact("loopfilter/lbd_dual", s, &simd);
    }

    // HBD single & dual loopfilter groups (10-bit & 12-bit)
    let eval_hbd_set = |fns: [LpfHbd; 8]| -> String {
        let mut rnd = ACMRandom::new();
        let mut buf = Aligned32([0u16; 1024]);
        let mut h = Sha256::new();
        for &bd in &[10, 12] {
            let mask = ((1u32 << bd) - 1) as u16;
            for func in fns {
                for _ in 0..6 {
                    fill_hbd(&mut rnd, &mut buf.0, mask);
                    let blim = Aligned32([(rnd.pseudo_uniform(194)) as u8; 16]);
                    let lim = Aligned32([(rnd.pseudo_uniform(64)) as u8; 16]);
                    let thresh = Aligned32([(rnd.pseudo_uniform(4)) as u8; 16]);
                    // SAFETY: 32x32 u16 buffer filtered at offset 8 + 8*32.
                    unsafe {
                        func(
                            buf.0.as_mut_ptr().add(8 + 8 * 32),
                            32,
                            blim.0.as_ptr(),
                            lim.0.as_ptr(),
                            thresh.0.as_ptr(),
                            bd,
                        );
                    }
                    h.update_u16_le(&buf.0);
                }
            }
        }
        h.finalize_hex()
    };
    {
        let s = eval_hbd_set([
            aom_highbd_lpf_horizontal_4_c,
            aom_highbd_lpf_horizontal_6_c,
            aom_highbd_lpf_horizontal_8_c,
            aom_highbd_lpf_horizontal_14_c,
            aom_highbd_lpf_vertical_4_c,
            aom_highbd_lpf_vertical_6_c,
            aom_highbd_lpf_vertical_8_c,
            aom_highbd_lpf_vertical_14_c,
        ]);
        let mut simd = Vec::new();
        #[cfg(target_arch = "aarch64")]
        simd.push((
            "neon",
            eval_hbd_set([
                aom_highbd_lpf_horizontal_4_neon,
                aom_highbd_lpf_horizontal_6_neon,
                aom_highbd_lpf_horizontal_8_neon,
                aom_highbd_lpf_horizontal_14_neon,
                aom_highbd_lpf_vertical_4_neon,
                aom_highbd_lpf_vertical_6_neon,
                aom_highbd_lpf_vertical_8_neon,
                aom_highbd_lpf_vertical_14_neon,
            ]),
        ));
        #[cfg(target_arch = "x86_64")]
        if std::is_x86_feature_detected!("sse2") {
            simd.push((
                "sse2",
                eval_hbd_set([
                    aom_highbd_lpf_horizontal_4_sse2,
                    aom_highbd_lpf_horizontal_6_sse2,
                    aom_highbd_lpf_horizontal_8_sse2,
                    aom_highbd_lpf_horizontal_14_sse2,
                    aom_highbd_lpf_vertical_4_sse2,
                    aom_highbd_lpf_vertical_6_sse2,
                    aom_highbd_lpf_vertical_8_sse2,
                    aom_highbd_lpf_vertical_14_sse2,
                ]),
            ));
        }
        rec.record_exact("loopfilter/hbd_single", s, &simd);
    }

    let eval_hbd_dual = |fns: [LpfHbdDual; 8]| -> String {
        let mut rnd = ACMRandom::new();
        let mut buf = Aligned32([0u16; 1024]);
        let mut h = Sha256::new();
        for &bd in &[10, 12] {
            let mask = ((1u32 << bd) - 1) as u16;
            for func in fns {
                for _ in 0..6 {
                    fill_hbd(&mut rnd, &mut buf.0, mask);
                    let b0 = Aligned32([(rnd.pseudo_uniform(194)) as u8; 16]);
                    let l0 = Aligned32([(rnd.pseudo_uniform(64)) as u8; 16]);
                    let t0 = Aligned32([(rnd.pseudo_uniform(4)) as u8; 16]);
                    let b1 = Aligned32([(rnd.pseudo_uniform(194)) as u8; 16]);
                    let l1 = Aligned32([(rnd.pseudo_uniform(64)) as u8; 16]);
                    let t1 = Aligned32([(rnd.pseudo_uniform(4)) as u8; 16]);
                    // SAFETY: 32x32 u16 buffer filtered at offset 8 + 8*32.
                    unsafe {
                        func(
                            buf.0.as_mut_ptr().add(8 + 8 * 32),
                            32,
                            b0.0.as_ptr(),
                            l0.0.as_ptr(),
                            t0.0.as_ptr(),
                            b1.0.as_ptr(),
                            l1.0.as_ptr(),
                            t1.0.as_ptr(),
                            bd,
                        );
                    }
                    h.update_u16_le(&buf.0);
                }
            }
        }
        h.finalize_hex()
    };
    {
        let s = eval_hbd_dual([
            aom_highbd_lpf_horizontal_4_dual_c,
            aom_highbd_lpf_horizontal_6_dual_c,
            aom_highbd_lpf_horizontal_8_dual_c,
            aom_highbd_lpf_horizontal_14_dual_c,
            aom_highbd_lpf_vertical_4_dual_c,
            aom_highbd_lpf_vertical_6_dual_c,
            aom_highbd_lpf_vertical_8_dual_c,
            aom_highbd_lpf_vertical_14_dual_c,
        ]);
        let mut simd = Vec::new();
        #[cfg(target_arch = "aarch64")]
        simd.push((
            "neon",
            eval_hbd_dual([
                aom_highbd_lpf_horizontal_4_dual_neon,
                aom_highbd_lpf_horizontal_6_dual_neon,
                aom_highbd_lpf_horizontal_8_dual_neon,
                aom_highbd_lpf_horizontal_14_dual_neon,
                aom_highbd_lpf_vertical_4_dual_neon,
                aom_highbd_lpf_vertical_6_dual_neon,
                aom_highbd_lpf_vertical_8_dual_neon,
                aom_highbd_lpf_vertical_14_dual_neon,
            ]),
        ));
        #[cfg(target_arch = "x86_64")]
        {
            if std::is_x86_feature_detected!("sse2") {
                simd.push((
                    "sse2",
                    eval_hbd_dual([
                        aom_highbd_lpf_horizontal_4_dual_sse2,
                        aom_highbd_lpf_horizontal_6_dual_sse2,
                        aom_highbd_lpf_horizontal_8_dual_sse2,
                        aom_highbd_lpf_horizontal_14_dual_sse2,
                        aom_highbd_lpf_vertical_4_dual_sse2,
                        aom_highbd_lpf_vertical_6_dual_sse2,
                        aom_highbd_lpf_vertical_8_dual_sse2,
                        aom_highbd_lpf_vertical_14_dual_sse2,
                    ]),
                ));
            }
            if std::is_x86_feature_detected!("avx2") {
                simd.push((
                    "avx2",
                    eval_hbd_dual([
                        aom_highbd_lpf_horizontal_4_dual_avx2,
                        aom_highbd_lpf_horizontal_6_dual_sse2,
                        aom_highbd_lpf_horizontal_8_dual_avx2,
                        aom_highbd_lpf_horizontal_14_dual_avx2,
                        aom_highbd_lpf_vertical_4_dual_avx2,
                        aom_highbd_lpf_vertical_6_dual_sse2,
                        aom_highbd_lpf_vertical_8_dual_avx2,
                        aom_highbd_lpf_vertical_14_dual_avx2,
                    ]),
                ));
            }
        }
        rec.record_exact("loopfilter/hbd_dual", s, &simd);
    }
}

fn run_cdef(rec: &mut GoldenRecorder) {
    const BSTRIDE: usize = 144;
    const VBORDER: usize = 2;
    const HBORDER: usize = 8;
    const VERY_LARGE: u16 = 0x4000;

    type CdefFilterFn = unsafe extern "C-unwind" fn(
        *mut c_void,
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
    );
    type FindDirFn = unsafe extern "C-unwind" fn(*const u16, i32, *mut i32, i32) -> i32;
    type FindDirDualFn = unsafe extern "C-unwind" fn(
        *const u16,
        *const u16,
        i32,
        *mut i32,
        *mut i32,
        i32,
        *mut i32,
        *mut i32,
    );
    type Copy8To16Fn = unsafe extern "C-unwind" fn(*mut u16, i32, *const u8, i32, i32, i32);
    type Copy16To16Fn = unsafe extern "C-unwind" fn(*mut u16, i32, *const u16, i32, i32, i32);

    // 1. CDEF 8-bit & highbd filter blocks (all 4 strength combinations & boundary flags)
    let eval_filter_8 = |fns: [CdefFilterFn; 4]| -> String {
        let mut rnd = ACMRandom::new();
        let mut src = Box::new(Aligned32([0u16; (8 + 2 * VBORDER) * BSTRIDE]));
        let mut dst = Aligned32([0u8; 64]);
        let mut h = Sha256::new();
        for &(bw, bh) in &[(4, 4), (4, 8), (8, 4), (8, 8)] {
            for &boundary in &[0, 1, 5, 15] {
                for v in src.0.iter_mut() {
                    *v = rnd.rand8() as u16;
                }
                if boundary & 1 != 0 {
                    for i in 0..12 {
                        for j in 0..HBORDER {
                            src.0[i * BSTRIDE + j] = VERY_LARGE;
                        }
                    }
                }
                if boundary & 4 != 0 {
                    for i in 0..VBORDER {
                        for j in 0..BSTRIDE {
                            src.0[i * BSTRIDE + j] = VERY_LARGE;
                        }
                    }
                }
                let input = &src.0[HBORDER + VBORDER * BSTRIDE..];
                for &(pri, sec) in &[(7, 2), (7, 0), (0, 2), (0, 0)] {
                    let idx = usize::from(sec == 0) | (usize::from(pri == 0) << 1);
                    for dir in 0..8 {
                        dst.0.fill(0);
                        // SAFETY: padded 12x144 source covers all taps; dst holds 8x8 bytes.
                        unsafe {
                            fns[idx](
                                dst.0.as_mut_ptr().cast(),
                                8,
                                input.as_ptr(),
                                pri,
                                sec,
                                dir,
                                5,
                                5,
                                0,
                                bw,
                                bh,
                            );
                        }
                        for r in 0..bh as usize {
                            h.update(&dst.0[r * 8..r * 8 + bw as usize]);
                        }
                    }
                }
            }
        }
        h.finalize_hex()
    };
    {
        let s = eval_filter_8([
            cdef_filter_8_0_c,
            cdef_filter_8_1_c,
            cdef_filter_8_2_c,
            cdef_filter_8_3_c,
        ]);
        let mut simd = Vec::new();
        #[cfg(target_arch = "aarch64")]
        simd.push((
            "neon",
            eval_filter_8([
                cdef_filter_8_0_neon,
                cdef_filter_8_1_neon,
                cdef_filter_8_2_neon,
                cdef_filter_8_3_neon,
            ]),
        ));
        #[cfg(target_arch = "x86_64")]
        {
            if std::is_x86_feature_detected!("sse4.1") {
                simd.push((
                    "sse4.1",
                    eval_filter_8([
                        cdef_filter_8_0_sse4_1,
                        cdef_filter_8_1_sse4_1,
                        cdef_filter_8_2_sse4_1,
                        cdef_filter_8_3_sse4_1,
                    ]),
                ));
            }
            if std::is_x86_feature_detected!("avx2") {
                simd.push((
                    "avx2",
                    eval_filter_8([
                        cdef_filter_8_0_avx2,
                        cdef_filter_8_1_avx2,
                        cdef_filter_8_2_avx2,
                        cdef_filter_8_3_avx2,
                    ]),
                ));
            }
        }
        rec.record_exact("cdef/filter_8", s, &simd);
    }

    let eval_filter_16 = |fns: [CdefFilterFn; 4]| -> String {
        let mut rnd = ACMRandom::new();
        let mut src = Box::new(Aligned32([0u16; (8 + 2 * VBORDER) * BSTRIDE]));
        let mut dst = Aligned32([0u16; 64]);
        let mut h = Sha256::new();
        for &depth in &[10, 12] {
            let shift = depth - 8;
            let mask = ((1u32 << depth) - 1) as u16;
            for &(bw, bh) in &[(4, 4), (8, 8)] {
                for v in src.0.iter_mut() {
                    *v = rnd.rand16() & mask;
                }
                let input = &src.0[HBORDER + VBORDER * BSTRIDE..];
                for &(pri, sec) in &[(7 << shift, 2 << shift), (7 << shift, 0), (0, 2 << shift), (0, 0)]
                {
                    let idx = usize::from(sec == 0) | (usize::from(pri == 0) << 1);
                    for dir in 0..8 {
                        dst.0.fill(0);
                        // SAFETY: padded 12x144 source covers all taps; dst holds 8x8 u16.
                        unsafe {
                            fns[idx](
                                dst.0.as_mut_ptr().cast(),
                                8,
                                input.as_ptr(),
                                pri,
                                sec,
                                dir,
                                5 + shift,
                                5 + shift,
                                shift,
                                bw,
                                bh,
                            );
                        }
                        for r in 0..bh as usize {
                            h.update_u16_le(&dst.0[r * 8..r * 8 + bw as usize]);
                        }
                    }
                }
            }
        }
        h.finalize_hex()
    };
    {
        let s = eval_filter_16([
            cdef_filter_16_0_c,
            cdef_filter_16_0_c,
            cdef_filter_16_0_c,
            cdef_filter_16_0_c,
        ]);
        let mut simd = Vec::new();
        #[cfg(target_arch = "aarch64")]
        simd.push((
            "neon",
            eval_filter_16([
                cdef_filter_16_0_neon,
                cdef_filter_16_1_neon,
                cdef_filter_16_2_neon,
                cdef_filter_16_3_neon,
            ]),
        ));
        #[cfg(target_arch = "x86_64")]
        {
            if std::is_x86_feature_detected!("sse4.1") {
                simd.push((
                    "sse4.1",
                    eval_filter_16([
                        cdef_filter_16_0_sse4_1,
                        cdef_filter_16_1_sse4_1,
                        cdef_filter_16_2_sse4_1,
                        cdef_filter_16_3_sse4_1,
                    ]),
                ));
            }
            if std::is_x86_feature_detected!("avx2") {
                simd.push((
                    "avx2",
                    eval_filter_16([
                        cdef_filter_16_0_avx2,
                        cdef_filter_16_1_avx2,
                        cdef_filter_16_2_avx2,
                        cdef_filter_16_3_avx2,
                    ]),
                ));
            }
        }
        rec.record_exact("cdef/filter_16", s, &simd);
    }

    // 2. CDEF find_dir & find_dir_dual
    {
        let eval_dir = |func: FindDirFn| -> String {
            let mut rnd = ACMRandom::new();
            let mut img = Aligned32([0u16; 64]);
            let mut h = Sha256::new();
            for &depth in &[8, 10, 12] {
                let mask = ((1u32 << depth) - 1) as u16;
                for _ in 0..24 {
                    for v in img.0.iter_mut() {
                        *v = rnd.rand16() & mask;
                    }
                    let mut var = 0i32;
                    // SAFETY: 8x8 u16 block at stride 8.
                    let dir = unsafe { func(img.0.as_ptr(), 8, &mut var, depth - 8) };
                    h.update_i32_val(dir);
                    h.update_i32_val(var);
                }
            }
            h.finalize_hex()
        };
        let s = eval_dir(cdef_find_dir_c);
        let mut simd = Vec::new();
        #[cfg(target_arch = "aarch64")]
        simd.push(("neon", eval_dir(cdef_find_dir_neon)));
        #[cfg(target_arch = "x86_64")]
        {
            if std::is_x86_feature_detected!("sse4.1") {
                simd.push(("sse4.1", eval_dir(cdef_find_dir_sse4_1)));
            }
            if std::is_x86_feature_detected!("avx2") {
                simd.push(("avx2", eval_dir(cdef_find_dir_avx2)));
            }
        }
        rec.record_exact("cdef/find_dir", s, &simd);

        let eval_dual = |func: FindDirDualFn| -> String {
            let mut rnd = ACMRandom::new();
            let mut img1 = Aligned32([0u16; 64]);
            let mut img2 = Aligned32([0u16; 64]);
            let mut h = Sha256::new();
            for &depth in &[8, 10, 12] {
                let mask = ((1u32 << depth) - 1) as u16;
                for _ in 0..24 {
                    for i in 0..64 {
                        img1.0[i] = rnd.rand16() & mask;
                        img2.0[i] = rnd.rand16() & mask;
                    }
                    let (mut v1, mut v2, mut o1, mut o2) = (0, 0, 0, 0);
                    // SAFETY: two 8x8 u16 blocks at stride 8.
                    unsafe {
                        func(
                            img1.0.as_ptr(),
                            img2.0.as_ptr(),
                            8,
                            &mut v1,
                            &mut v2,
                            depth - 8,
                            &mut o1,
                            &mut o2,
                        );
                    }
                    h.update_i32_le(&[o1, o2, v1, v2]);
                }
            }
            h.finalize_hex()
        };
        let s = eval_dual(cdef_find_dir_dual_c);
        let mut simd = Vec::new();
        #[cfg(target_arch = "aarch64")]
        simd.push(("neon", eval_dual(cdef_find_dir_dual_neon)));
        #[cfg(target_arch = "x86_64")]
        {
            if std::is_x86_feature_detected!("sse4.1") {
                simd.push(("sse4.1", eval_dual(cdef_find_dir_dual_sse4_1)));
            }
            if std::is_x86_feature_detected!("avx2") {
                simd.push(("avx2", eval_dual(cdef_find_dir_dual_avx2)));
            }
        }
        rec.record_exact("cdef/find_dir_dual", s, &simd);
    }

    // 3. CDEF copy_rect8 (8-to-16 and 16-to-16)
    {
        let eval_8 = |func: Copy8To16Fn| -> String {
            let mut rnd = ACMRandom::new();
            let mut src = [0u8; 64 * 64];
            let mut dst = [0u16; 64 * 64];
            for v in src.iter_mut() {
                *v = rnd.rand8();
            }
            let mut h = Sha256::new();
            for &(w, bh) in &[(8, 8), (16, 8), (32, 16)] {
                dst.fill(0);
                // SAFETY: 64x64 buffers at stride 64.
                unsafe { func(dst.as_mut_ptr(), 64, src.as_ptr(), 64, w, bh) };
                for r in 0..bh as usize {
                    h.update_u16_le(&dst[r * 64..r * 64 + w as usize]);
                }
            }
            h.finalize_hex()
        };
        let s = eval_8(cdef_copy_rect8_8bit_to_16bit_c);
        let mut simd = Vec::new();
        #[cfg(target_arch = "aarch64")]
        simd.push(("neon", eval_8(cdef_copy_rect8_8bit_to_16bit_neon)));
        #[cfg(target_arch = "x86_64")]
        {
            if std::is_x86_feature_detected!("sse4.1") {
                simd.push(("sse4.1", eval_8(cdef_copy_rect8_8bit_to_16bit_sse4_1)));
            }
            if std::is_x86_feature_detected!("avx2") {
                simd.push(("avx2", eval_8(cdef_copy_rect8_8bit_to_16bit_avx2)));
            }
        }
        rec.record_exact("cdef/copy_rect8_8_to_16", s, &simd);

        let eval_16 = |func: Copy16To16Fn| -> String {
            let mut rnd = ACMRandom::new();
            let mut src = [0u16; 64 * 64];
            let mut dst = [0u16; 64 * 64];
            for v in src.iter_mut() {
                *v = rnd.rand12();
            }
            let mut h = Sha256::new();
            for &(w, bh) in &[(8, 8), (16, 8), (32, 16)] {
                dst.fill(0);
                // SAFETY: 64x64 u16 buffers at stride 64.
                unsafe { func(dst.as_mut_ptr(), 64, src.as_ptr(), 64, w, bh) };
                for r in 0..bh as usize {
                    h.update_u16_le(&dst[r * 64..r * 64 + w as usize]);
                }
            }
            h.finalize_hex()
        };
        let s = eval_16(cdef_copy_rect8_16bit_to_16bit_c);
        let mut simd = Vec::new();
        #[cfg(target_arch = "aarch64")]
        simd.push(("neon", eval_16(cdef_copy_rect8_16bit_to_16bit_neon)));
        #[cfg(target_arch = "x86_64")]
        {
            if std::is_x86_feature_detected!("sse4.1") {
                simd.push(("sse4.1", eval_16(cdef_copy_rect8_16bit_to_16bit_sse4_1)));
            }
            if std::is_x86_feature_detected!("avx2") {
                simd.push(("avx2", eval_16(cdef_copy_rect8_16bit_to_16bit_avx2)));
            }
        }
        rec.record_exact("cdef/copy_rect8_16_to_16", s, &simd);
    }
}

fn run_restoration(rec: &mut GoldenRecorder) {
    // SAFETY: idempotent table initialization.
    unsafe { av1_loop_restoration_precal() };

    let wiener_params = |bd: i32| -> WienerConvolveParams {
        let mut r0 = 3;
        let mut r1 = 14 - r0;
        let range = bd + 7 - r0 + 2;
        if range > 16 {
            r0 += range - 16;
            r1 -= range - 16;
        }
        WienerConvolveParams {
            round_0: r0,
            round_1: r1,
        }
    };

    // 1. Wiener convolve (lowbd & highbd)
    {
        type WienerLbd = unsafe extern "C-unwind" fn(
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
        );
        // `av1_wiener_convolve_add_src_c` / `av1_highbd_wiener_convolve_add_src_c`
        // call `get_filter_base` (`filter & !0xff`) and `get_filter_offset`
        // (`offset_from` in 16-byte `InterpKernel` units); align each kernel to
        // 256 bytes so the masked base equals the kernel pointer (`x0_q4 == 0`)
        // under every stack layout, including MSan.
        #[repr(C, align(256))]
        struct AlignedKernel([i16; 8]);

        let kernels: [(AlignedKernel, AlignedKernel); 2] = [
            (
                AlignedKernel([3, -7, 15, -22, 15, -7, 3, 0]),
                AlignedKernel([-5, 8, -12, 18, -12, 8, -5, 0]),
            ),
            (
                AlignedKernel([0, -7, 15, -16, 15, -7, 0, 0]),
                AlignedKernel([0, 8, -10, 4, -10, 8, 0, 0]),
            ),
        ];
        let eval_lbd = |func: WienerLbd| -> String {
            let mut rnd = ACMRandom::new();
            let mut src = vec![0u8; 64 * 64];
            let mut dst = vec![0u8; 64 * 64];
            for v in src.iter_mut() {
                *v = rnd.rand8();
            }
            let cp = wiener_params(8);
            let mut h = Sha256::new();
            for &(w, bh) in &[(8, 8), (16, 17), (32, 16)] {
                for (fx, fy) in &kernels {
                    dst.fill(0);
                    // SAFETY: src + 8*64 + 8 has 8-pixel border; dst holds 64x64;
                    // fx/fy are 256-byte aligned 8-tap Wiener kernels.
                    unsafe {
                        func(
                            src.as_ptr().add(8 * 64 + 8),
                            64,
                            dst.as_mut_ptr(),
                            64,
                            fx.0.as_ptr(),
                            16,
                            fy.0.as_ptr(),
                            16,
                            w,
                            bh,
                            &cp,
                        );
                    }
                    for r in 0..bh as usize {
                        h.update(&dst[r * 64..r * 64 + w as usize]);
                    }
                }
            }
            h.finalize_hex()
        };
        let s = eval_lbd(av1_wiener_convolve_add_src_c);
        let mut simd = Vec::new();
        #[cfg(target_arch = "aarch64")]
        simd.push(("neon", eval_lbd(av1_wiener_convolve_add_src_neon)));
        #[cfg(target_arch = "x86_64")]
        {
            if std::is_x86_feature_detected!("sse2") {
                simd.push(("sse2", eval_lbd(av1_wiener_convolve_add_src_sse2)));
            }
            if std::is_x86_feature_detected!("avx2") {
                simd.push(("avx2", eval_lbd(av1_wiener_convolve_add_src_avx2)));
            }
        }
        rec.record_exact("restoration/wiener_convolve_lbd", s, &simd);

        type WienerHbd = unsafe extern "C-unwind" fn(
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
        );
        let eval_hbd = |func: WienerHbd| -> String {
            let mut rnd = ACMRandom::new();
            let mut src = vec![0u16; 64 * 64];
            let mut dst = vec![0u16; 64 * 64];
            let mut h = Sha256::new();
            for &bd in &[10, 12] {
                let mask = ((1u32 << bd) - 1) as u16;
                for v in src.iter_mut() {
                    *v = rnd.rand16() & mask;
                }
                let cp = wiener_params(bd);
                for &(w, bh) in &[(8, 8), (16, 17), (32, 16)] {
                    for (fx, fy) in &kernels {
                        dst.fill(0);
                        // SAFETY: CONVERT_TO_BYTEPTR of 64x64 u16 buffers with 8-sample border;
                        // fx/fy are 256-byte aligned 8-tap Wiener kernels.
                        unsafe {
                            func(
                                to_byteptr_const(src.as_ptr().add(8 * 64 + 8)),
                                64,
                                to_byteptr_mut(dst.as_mut_ptr()),
                                64,
                                fx.0.as_ptr(),
                                16,
                                fy.0.as_ptr(),
                                16,
                                w,
                                bh,
                                &cp,
                                bd,
                            );
                        }
                        for r in 0..bh as usize {
                            h.update_u16_le(&dst[r * 64..r * 64 + w as usize]);
                        }
                    }
                }
            }
            h.finalize_hex()
        };
        let s = eval_hbd(av1_highbd_wiener_convolve_add_src_c);
        let mut simd = Vec::new();
        #[cfg(target_arch = "aarch64")]
        simd.push(("neon", eval_hbd(av1_highbd_wiener_convolve_add_src_neon)));
        #[cfg(target_arch = "x86_64")]
        {
            if std::is_x86_feature_detected!("ssse3") {
                simd.push(("ssse3", eval_hbd(av1_highbd_wiener_convolve_add_src_ssse3)));
            }
            if std::is_x86_feature_detected!("avx2") {
                simd.push(("avx2", eval_hbd(av1_highbd_wiener_convolve_add_src_avx2)));
            }
        }
        rec.record_exact("restoration/wiener_convolve_hbd", s, &simd);
    }

    // 2. Self-guided restoration (`av1_apply_selfguided_restoration` & `av1_selfguided_restoration`)
    {
        type ApplySgrFn = unsafe extern "C-unwind" fn(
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
        ) -> i32;
        type SgrFn = unsafe extern "C-unwind" fn(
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
        ) -> i32;

        const STRIDE: i32 = 96;
        const ROWS: i32 = 96;
        const ORIG: usize = (16 * STRIDE + 16) as usize;
        const TMP_LEN: usize = 2 * ((256 * 3 / 2 + 2 * 3 + 16) * (256 * 3 / 2 + 2 * 3 + 8));

        let eval_apply = |func: ApplySgrFn, highbd: bool| -> String {
            let mut rnd = ACMRandom::new();
            let mut in8 = vec![0u8; (STRIDE * ROWS) as usize];
            let mut out8 = vec![0u8; (STRIDE * ROWS) as usize];
            let mut in16 = vec![0u16; (STRIDE * ROWS) as usize];
            let mut out16 = vec![0u16; (STRIDE * ROWS) as usize];
            let mut tmp = vec![0i32; TMP_LEN];
            let mut h = Sha256::new();
            let bds: &[i32] = if highbd { &[10, 12] } else { &[8] };
            for &bd in bds {
                let mask = ((1u32 << bd) - 1) as u16;
                for i in 0..(STRIDE * ROWS) as usize {
                    let v = rnd.rand16() & mask;
                    if highbd {
                        in16[i] = v;
                    } else {
                        in8[i] = v as u8;
                    }
                }
                for &(w, bh) in &[(16, 16), (32, 24), (48, 32)] {
                    for &eps in &[0, 3, 10, 15] {
                        let xqd = [20i32, 12];
                        let rc = if highbd {
                            out16.fill(0);
                            // SAFETY: padded buffers with 16-sample border; tmp covers max restoration unit.
                            unsafe {
                                func(
                                    to_byteptr_const(in16.as_ptr().add(ORIG)),
                                    w,
                                    bh,
                                    STRIDE,
                                    eps,
                                    xqd.as_ptr(),
                                    to_byteptr_mut(out16.as_mut_ptr().add(ORIG)),
                                    STRIDE,
                                    tmp.as_mut_ptr(),
                                    bd,
                                    1,
                                )
                            }
                        } else {
                            out8.fill(0);
                            // SAFETY: padded buffers with 16-byte border; tmp covers max restoration unit.
                            unsafe {
                                func(
                                    in8.as_ptr().add(ORIG),
                                    w,
                                    bh,
                                    STRIDE,
                                    eps,
                                    xqd.as_ptr(),
                                    out8.as_mut_ptr().add(ORIG),
                                    STRIDE,
                                    tmp.as_mut_ptr(),
                                    bd,
                                    0,
                                )
                            }
                        };
                        h.update_i32_val(rc);
                        for r in 0..bh as usize {
                            let row = ORIG + r * STRIDE as usize;
                            if highbd {
                                h.update_u16_le(&out16[row..row + w as usize]);
                            } else {
                                h.update(&out8[row..row + w as usize]);
                            }
                        }
                    }
                }
            }
            h.finalize_hex()
        };

        for (name, highbd) in [
            ("restoration/apply_selfguided_lbd", false),
            ("restoration/apply_selfguided_hbd", true),
        ] {
            let s = eval_apply(av1_apply_selfguided_restoration_c, highbd);
            let mut simd = Vec::new();
            #[cfg(target_arch = "aarch64")]
            simd.push((
                "neon",
                eval_apply(av1_apply_selfguided_restoration_neon, highbd),
            ));
            #[cfg(target_arch = "x86_64")]
            {
                if std::is_x86_feature_detected!("sse4.1") {
                    simd.push((
                        "sse4.1",
                        eval_apply(av1_apply_selfguided_restoration_sse4_1, highbd),
                    ));
                }
                if std::is_x86_feature_detected!("avx2") {
                    simd.push((
                        "avx2",
                        eval_apply(av1_apply_selfguided_restoration_avx2, highbd),
                    ));
                }
            }
            rec.record_exact(name, s, &simd);
        }

        let eval_sgr = |func: SgrFn| -> String {
            let mut rnd = ACMRandom::new();
            let mut in8 = vec![0u8; (STRIDE * ROWS) as usize];
            for v in in8.iter_mut() {
                *v = rnd.rand8();
            }
            let mut flt0 = vec![0i32; 64 * 64];
            let mut flt1 = vec![0i32; 64 * 64];
            let mut h = Sha256::new();
            for &eps in &[0, 5, 11, 15] {
                flt0.fill(0);
                flt1.fill(0);
                // SAFETY: padded 96x96 input; 64x64 flt0/flt1 at stride 64.
                let rc = unsafe {
                    func(
                        in8.as_ptr().add(ORIG),
                        32,
                        24,
                        STRIDE,
                        flt0.as_mut_ptr(),
                        flt1.as_mut_ptr(),
                        64,
                        eps,
                        8,
                        0,
                    )
                };
                h.update_i32_val(rc);
                for r in 0..24 {
                    h.update_i32_le(&flt0[r * 64..r * 64 + 32]);
                    h.update_i32_le(&flt1[r * 64..r * 64 + 32]);
                }
            }
            h.finalize_hex()
        };
        let s = eval_sgr(av1_selfguided_restoration_c);
        let mut simd = Vec::new();
        #[cfg(target_arch = "aarch64")]
        simd.push(("neon", eval_sgr(av1_selfguided_restoration_neon)));
        #[cfg(target_arch = "x86_64")]
        {
            if std::is_x86_feature_detected!("sse4.1") {
                simd.push(("sse4.1", eval_sgr(av1_selfguided_restoration_sse4_1)));
            }
            if std::is_x86_feature_detected!("avx2") {
                simd.push(("avx2", eval_sgr(av1_selfguided_restoration_avx2)));
            }
        }
        rec.record_exact("restoration/selfguided_lbd", s, &simd);

        let eval_sgr_hbd = |func: SgrFn| -> String {
            let mut rnd = ACMRandom::new();
            let mut in16 = vec![0u16; (STRIDE * ROWS) as usize];
            let mut flt0 = vec![0i32; 64 * 64];
            let mut flt1 = vec![0i32; 64 * 64];
            let mut h = Sha256::new();
            for &bd in &[8, 10, 12] {
                let mask = ((1u32 << bd) - 1) as u16;
                for v in in16.iter_mut() {
                    *v = rnd.rand16() & mask;
                }
                for &eps in &[0, 5, 11, 15] {
                    flt0.fill(0);
                    flt1.fill(0);
                    // SAFETY: CONVERT_TO_BYTEPTR of padded 96x96 u16 input; 64x64 flt0/flt1 at stride 64.
                    let rc = unsafe {
                        func(
                            to_byteptr_const(in16.as_ptr().add(ORIG)),
                            32,
                            24,
                            STRIDE,
                            flt0.as_mut_ptr(),
                            flt1.as_mut_ptr(),
                            64,
                            eps,
                            bd,
                            1,
                        )
                    };
                    h.update_i32_val(rc);
                    for r in 0..24 {
                        h.update_i32_le(&flt0[r * 64..r * 64 + 32]);
                        h.update_i32_le(&flt1[r * 64..r * 64 + 32]);
                    }
                }
            }
            h.finalize_hex()
        };
        let s_hbd = eval_sgr_hbd(av1_selfguided_restoration_c);
        let mut simd_hbd = Vec::new();
        #[cfg(target_arch = "aarch64")]
        simd_hbd.push(("neon", eval_sgr_hbd(av1_selfguided_restoration_neon)));
        #[cfg(target_arch = "x86_64")]
        {
            if std::is_x86_feature_detected!("sse4.1") {
                simd_hbd.push(("sse4.1", eval_sgr_hbd(av1_selfguided_restoration_sse4_1)));
            }
            if std::is_x86_feature_detected!("avx2") {
                simd_hbd.push(("avx2", eval_sgr_hbd(av1_selfguided_restoration_avx2)));
            }
        }
        rec.record_exact("restoration/selfguided_hbd", s_hbd, &simd_hbd);
    }
}

pub(crate) fn run(rec: &mut GoldenRecorder) {
    run_dr_prediction(rec);
    run_intrapred_filterintra_edge(rec);
    run_cfl(rec);
    run_loopfilter(rec);
    run_cdef(rec);
    run_restoration(rec);
}
