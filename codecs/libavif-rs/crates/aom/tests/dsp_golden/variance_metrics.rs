//! Per-function golden cases for variance, MSE, SSE, sum-of-squares, subtract,
//! Hadamard, block error, horizontal/vertical correlation, and encode-txb DSP
//! roles (both scalar `_c` and active SIMD variants).

use aom::av1__common__scan::av1_scan_orders;
#[cfg(target_arch = "aarch64")]
use aom::simd::{
    aom_dsp__arm__blk_sse_sum_neon::aom_get_blk_sse_sum_neon,
    aom_dsp__arm__hadamard_neon::{
        aom_hadamard_16x16_neon, aom_hadamard_32x32_neon, aom_hadamard_4x4_neon,
        aom_hadamard_8x8_neon, aom_hadamard_lp_16x16_neon, aom_hadamard_lp_8x8_dual_neon,
        aom_hadamard_lp_8x8_neon,
    },
    aom_dsp__arm__highbd_hadamard_neon::{
        aom_highbd_hadamard_16x16_neon, aom_highbd_hadamard_32x32_neon,
        aom_highbd_hadamard_8x8_neon,
    },
    aom_dsp__arm__highbd_sse_neon::aom_highbd_sse_neon,
    aom_dsp__arm__highbd_variance_neon::{
        aom_highbd_10_mse16x16_neon, aom_highbd_10_variance16x16_neon,
        aom_highbd_10_variance32x32_neon, aom_highbd_10_variance4x4_neon,
        aom_highbd_10_variance8x8_neon, aom_highbd_12_mse16x16_neon,
        aom_highbd_12_variance16x16_neon, aom_highbd_12_variance4x4_neon,
        aom_highbd_8_mse16x16_neon, aom_highbd_8_variance16x16_neon,
        aom_highbd_8_variance4x4_neon, aom_mse_wxh_16bit_highbd_neon,
    },
    aom_dsp__arm__sse_neon::aom_sse_neon,
    aom_dsp__arm__subtract_neon::{aom_highbd_subtract_block_neon, aom_subtract_block_neon},
    aom_dsp__arm__sum_squares_neon::{
        aom_sum_squares_2d_i16_neon, aom_sum_squares_i16_neon, aom_sum_sse_2d_i16_neon,
        aom_var_2d_u16_neon, aom_var_2d_u8_neon,
    },
    aom_dsp__arm__variance_neon::{
        aom_get_var_sse_sum_16x16_dual_neon, aom_get_var_sse_sum_8x8_quad_neon,
        aom_mse16x16_neon, aom_mse8x8_neon, aom_mse_16xh_16bit_neon, aom_mse_wxh_16bit_neon,
        aom_variance16x16_neon, aom_variance32x32_neon, aom_variance4x4_neon, aom_variance8x8_neon,
    },
    av1__encoder__arm__av1_error_neon::{av1_block_error_lp_neon, av1_block_error_neon},
    av1__encoder__arm__encodetxb_neon::{av1_get_nz_map_contexts_neon, av1_txb_init_levels_neon},
    av1__encoder__arm__highbd_rdopt_neon::av1_highbd_block_error_neon,
    av1__encoder__arm__rdopt_neon::av1_get_horver_correlation_full_neon,
};
#[cfg(target_arch = "x86_64")]
use aom::simd::{
    aom_dsp__x86__avg_intrin_avx2::{
        aom_hadamard_16x16_avx2, aom_hadamard_32x32_avx2, aom_hadamard_lp_16x16_avx2,
        aom_hadamard_lp_8x8_dual_avx2, aom_highbd_hadamard_16x16_avx2,
        aom_highbd_hadamard_32x32_avx2, aom_highbd_hadamard_8x8_avx2,
    },
    aom_dsp__x86__avg_intrin_sse2::{
        aom_hadamard_16x16_sse2, aom_hadamard_32x32_sse2, aom_hadamard_4x4_sse2,
        aom_hadamard_8x8_sse2, aom_hadamard_lp_16x16_sse2, aom_hadamard_lp_8x8_dual_sse2,
        aom_hadamard_lp_8x8_sse2,
    },
    aom_dsp__x86__blk_sse_sum_avx2::aom_get_blk_sse_sum_avx2,
    aom_dsp__x86__blk_sse_sum_sse2::aom_get_blk_sse_sum_sse2,
    aom_dsp__x86__highbd_subtract_sse2::aom_highbd_subtract_block_sse2,
    aom_dsp__x86__highbd_variance_avx2::{
        aom_highbd_10_mse16x16_avx2, aom_highbd_10_variance16x16_avx2,
        aom_highbd_10_variance32x32_avx2, aom_highbd_10_variance8x8_avx2,
        aom_mse_wxh_16bit_highbd_avx2,
    },
    aom_dsp__x86__highbd_variance_sse2::aom_mse_wxh_16bit_highbd_sse2,
    aom_dsp__x86__highbd_variance_sse4::{
        aom_highbd_10_variance4x4_sse4_1, aom_highbd_12_variance4x4_sse4_1,
        aom_highbd_8_variance4x4_sse4_1,
    },
    aom_dsp__x86__sse_avx2::{aom_highbd_sse_avx2, aom_sse_avx2},
    aom_dsp__x86__sse_sse4::{aom_highbd_sse_sse4_1, aom_sse_sse4_1},
    aom_dsp__x86__subtract_avx2::aom_subtract_block_avx2,
    aom_dsp__x86__sum_squares_avx2::{
        aom_sum_squares_2d_i16_avx2, aom_sum_sse_2d_i16_avx2, aom_var_2d_u16_avx2,
        aom_var_2d_u8_avx2,
    },
    aom_dsp__x86__sum_squares_sse2::{
        aom_sum_squares_2d_i16_sse2, aom_sum_squares_i16_sse2, aom_sum_sse_2d_i16_sse2,
        aom_var_2d_u16_sse2, aom_var_2d_u8_sse2,
    },
    aom_dsp__x86__variance_avx2::{
        aom_get_var_sse_sum_16x16_dual_avx2, aom_get_var_sse_sum_8x8_quad_avx2,
        aom_mse16x16_avx2, aom_mse_16xh_16bit_avx2, aom_mse_wxh_16bit_avx2,
        aom_variance16x16_avx2, aom_variance32x32_avx2,
    },
    aom_dsp__x86__variance_sse2::{
        aom_get_var_sse_sum_16x16_dual_sse2, aom_get_var_sse_sum_8x8_quad_sse2,
        aom_mse16x16_sse2, aom_mse8x8_sse2, aom_mse_16xh_16bit_sse2, aom_mse_wxh_16bit_sse2,
        aom_variance16x16_sse2, aom_variance32x32_sse2, aom_variance4x4_sse2, aom_variance8x8_sse2,
    },
    av1__encoder__x86__encodetxb_avx2::av1_txb_init_levels_avx2,
    av1__encoder__x86__encodetxb_sse2::av1_get_nz_map_contexts_sse2,
    av1__encoder__x86__encodetxb_sse4::av1_txb_init_levels_sse4_1,
    av1__encoder__x86__error_intrin_avx2::{av1_block_error_avx2, av1_block_error_lp_avx2},
    av1__encoder__x86__highbd_block_error_intrin_avx2::av1_highbd_block_error_avx2,
    av1__encoder__x86__rdopt_avx2::av1_get_horver_correlation_full_avx2,
    av1__encoder__x86__rdopt_sse4::av1_get_horver_correlation_full_sse4_1,
};

use super::acm_random::ACMRandom;
use super::{to_byteptr_const, to_byteptr_mut, Aligned32, GoldenRecorder, Sha256};

extern "C-unwind" {
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_mse_wxh_16bit_c")]
    fn aom_mse_wxh_16bit_c(
        dst: *mut u8,
        dstride: i32,
        src: *mut u16,
        sstride: i32,
        w: i32,
        h: i32,
    ) -> u64;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_mse_16xh_16bit_c")]
    fn aom_mse_16xh_16bit_c(dst: *mut u8, dstride: i32, src: *mut u16, w: i32, h: i32) -> u64;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_mse_wxh_16bit_highbd_c")]
    fn aom_mse_wxh_16bit_highbd_c(
        dst: *mut u16,
        dstride: i32,
        src: *mut u16,
        sstride: i32,
        w: i32,
        h: i32,
    ) -> u64;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_get_var_sse_sum_8x8_quad_c")]
    fn aom_get_var_sse_sum_8x8_quad_c(
        a: *const u8,
        a_stride: i32,
        b: *const u8,
        b_stride: i32,
        sse8x8: *mut u32,
        sum8x8: *mut i32,
        tot_sse: *mut u32,
        tot_sum: *mut i32,
        var8x8: *mut u32,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_get_var_sse_sum_16x16_dual_c")]
    fn aom_get_var_sse_sum_16x16_dual_c(
        a: *const u8,
        a_stride: i32,
        b: *const u8,
        b_stride: i32,
        sse16x16: *mut u32,
        tot_sse: *mut u32,
        tot_sum: *mut i32,
        var16x16: *mut u32,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_variance4x4_c")]
    fn aom_variance4x4_c(a: *const u8, astr: i32, b: *const u8, bstr: i32, sse: *mut u32) -> u32;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_variance8x8_c")]
    fn aom_variance8x8_c(a: *const u8, astr: i32, b: *const u8, bstr: i32, sse: *mut u32) -> u32;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_variance16x16_c")]
    fn aom_variance16x16_c(a: *const u8, astr: i32, b: *const u8, bstr: i32, sse: *mut u32) -> u32;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_variance32x32_c")]
    fn aom_variance32x32_c(a: *const u8, astr: i32, b: *const u8, bstr: i32, sse: *mut u32) -> u32;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_mse8x8_c")]
    fn aom_mse8x8_c(a: *const u8, astr: i32, b: *const u8, bstr: i32, sse: *mut u32) -> u32;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_mse16x16_c")]
    fn aom_mse16x16_c(a: *const u8, astr: i32, b: *const u8, bstr: i32, sse: *mut u32) -> u32;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_highbd_10_variance4x4_c")]
    fn aom_highbd_10_variance4x4_c(
        a: *const u8,
        astr: i32,
        b: *const u8,
        bstr: i32,
        sse: *mut u32,
    ) -> u32;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_highbd_10_variance8x8_c")]
    fn aom_highbd_10_variance8x8_c(
        a: *const u8,
        astr: i32,
        b: *const u8,
        bstr: i32,
        sse: *mut u32,
    ) -> u32;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_highbd_10_variance16x16_c")]
    fn aom_highbd_10_variance16x16_c(
        a: *const u8,
        astr: i32,
        b: *const u8,
        bstr: i32,
        sse: *mut u32,
    ) -> u32;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_highbd_10_variance32x32_c")]
    fn aom_highbd_10_variance32x32_c(
        a: *const u8,
        astr: i32,
        b: *const u8,
        bstr: i32,
        sse: *mut u32,
    ) -> u32;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_highbd_10_mse16x16_c")]
    fn aom_highbd_10_mse16x16_c(
        a: *const u8,
        astr: i32,
        b: *const u8,
        bstr: i32,
        sse: *mut u32,
    ) -> u32;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_highbd_8_variance4x4_c")]
    fn aom_highbd_8_variance4x4_c(
        a: *const u8,
        astr: i32,
        b: *const u8,
        bstr: i32,
        sse: *mut u32,
    ) -> u32;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_highbd_8_variance16x16_c")]
    fn aom_highbd_8_variance16x16_c(
        a: *const u8,
        astr: i32,
        b: *const u8,
        bstr: i32,
        sse: *mut u32,
    ) -> u32;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_highbd_8_mse16x16_c")]
    fn aom_highbd_8_mse16x16_c(
        a: *const u8,
        astr: i32,
        b: *const u8,
        bstr: i32,
        sse: *mut u32,
    ) -> u32;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_highbd_12_variance4x4_c")]
    fn aom_highbd_12_variance4x4_c(
        a: *const u8,
        astr: i32,
        b: *const u8,
        bstr: i32,
        sse: *mut u32,
    ) -> u32;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_highbd_12_variance16x16_c")]
    fn aom_highbd_12_variance16x16_c(
        a: *const u8,
        astr: i32,
        b: *const u8,
        bstr: i32,
        sse: *mut u32,
    ) -> u32;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_highbd_12_mse16x16_c")]
    fn aom_highbd_12_mse16x16_c(
        a: *const u8,
        astr: i32,
        b: *const u8,
        bstr: i32,
        sse: *mut u32,
    ) -> u32;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_get_blk_sse_sum_c")]
    fn aom_get_blk_sse_sum_c(
        data: *const i16,
        stride: i32,
        bw: i32,
        bh: i32,
        x_sum: *mut i32,
        x2_sum: *mut i64,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_sum_sse_2d_i16_c")]
    fn aom_sum_sse_2d_i16_c(
        src: *const i16,
        src_stride: i32,
        width: i32,
        height: i32,
        sum: *mut i32,
    ) -> u64;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_sum_squares_2d_i16_c")]
    fn aom_sum_squares_2d_i16_c(src: *const i16, stride: i32, width: i32, height: i32) -> u64;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_sum_squares_i16_c")]
    fn aom_sum_squares_i16_c(src: *const i16, n: u32) -> u64;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_sse_c")]
    fn aom_sse_c(
        a: *const u8,
        a_stride: i32,
        b: *const u8,
        b_stride: i32,
        width: i32,
        height: i32,
    ) -> i64;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_highbd_sse_c")]
    fn aom_highbd_sse_c(
        a: *const u8,
        a_stride: i32,
        b: *const u8,
        b_stride: i32,
        width: i32,
        height: i32,
    ) -> i64;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_var_2d_u8_c")]
    fn aom_var_2d_u8_c(src: *mut u8, src_stride: i32, width: i32, height: i32) -> u64;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_var_2d_u16_c")]
    fn aom_var_2d_u16_c(src: *mut u8, src_stride: i32, width: i32, height: i32) -> u64;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_subtract_block_c")]
    fn aom_subtract_block_c(
        rows: i32,
        cols: i32,
        diff: *mut i16,
        diff_stride: isize,
        src: *const u8,
        src_stride: isize,
        pred: *const u8,
        pred_stride: isize,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_highbd_subtract_block_c")]
    fn aom_highbd_subtract_block_c(
        rows: i32,
        cols: i32,
        diff: *mut i16,
        diff_stride: isize,
        src: *const u8,
        src_stride: isize,
        pred: *const u8,
        pred_stride: isize,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_hadamard_4x4_c")]
    fn aom_hadamard_4x4_c(src_diff: *const i16, src_stride: isize, coeff: *mut i32);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_hadamard_8x8_c")]
    fn aom_hadamard_8x8_c(src_diff: *const i16, src_stride: isize, coeff: *mut i32);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_hadamard_16x16_c")]
    fn aom_hadamard_16x16_c(src_diff: *const i16, src_stride: isize, coeff: *mut i32);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_hadamard_32x32_c")]
    fn aom_hadamard_32x32_c(src_diff: *const i16, src_stride: isize, coeff: *mut i32);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_hadamard_lp_8x8_c")]
    fn aom_hadamard_lp_8x8_c(src_diff: *const i16, src_stride: isize, coeff: *mut i16);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_hadamard_lp_8x8_dual_c")]
    fn aom_hadamard_lp_8x8_dual_c(src_diff: *const i16, src_stride: isize, coeff: *mut i16);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_hadamard_lp_16x16_c")]
    fn aom_hadamard_lp_16x16_c(src_diff: *const i16, src_stride: isize, coeff: *mut i16);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_highbd_hadamard_8x8_c")]
    fn aom_highbd_hadamard_8x8_c(src_diff: *const i16, src_stride: isize, coeff: *mut i32);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_highbd_hadamard_16x16_c")]
    fn aom_highbd_hadamard_16x16_c(src_diff: *const i16, src_stride: isize, coeff: *mut i32);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_highbd_hadamard_32x32_c")]
    fn aom_highbd_hadamard_32x32_c(src_diff: *const i16, src_stride: isize, coeff: *mut i32);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_block_error_c")]
    fn av1_block_error_c(
        coeff: *const i32,
        dqcoeff: *const i32,
        block_size: isize,
        ssz: *mut i64,
    ) -> i64;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_block_error_lp_c")]
    fn av1_block_error_lp_c(coeff: *const i16, dqcoeff: *const i16, block_size: isize) -> i64;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_highbd_block_error_c")]
    fn av1_highbd_block_error_c(
        coeff: *const i32,
        dqcoeff: *const i32,
        block_size: isize,
        ssz: *mut i64,
        bd: i32,
    ) -> i64;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_get_horver_correlation_full_c")]
    fn av1_get_horver_correlation_full_c(
        diff: *const i16,
        stride: i32,
        width: i32,
        height: i32,
        hcorr: *mut f32,
        vcorr: *mut f32,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_get_nz_map_contexts_c")]
    fn av1_get_nz_map_contexts_c(
        levels: *const u8,
        scan: *const i16,
        eob: i32,
        tx_size: u8,
        tx_class: u8,
        coeff_contexts: *mut i8,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_txb_init_levels_c")]
    fn av1_txb_init_levels_c(coeff: *const i32, width: i32, height: i32, levels: *mut u8);
}

fn run_mse_16bit_and_var_sse_sum(rec: &mut GoldenRecorder) {
    const PARAMS: [(i32, i32); 4] = [(3, 3), (3, 2), (2, 3), (2, 2)];
    const CDEF_VERY_LARGE: u16 = 0x4000;

    // 1. aom_mse_wxh_16bit
    {
        type Fn = unsafe extern "C-unwind" fn(*mut u8, i32, *mut u16, i32, i32, i32) -> u64;
        let eval = |func: Fn| -> String {
            let mut h = Sha256::new();
            for &(lw, lh) in &PARAMS {
                let (w, bh) = (1 << lw, 1 << lh);
                let n = (w * bh) as usize;
                let mut rnd = ACMRandom::new();
                let mut dst = vec![0u8; n];
                let mut src = vec![0u16; n];
                for _ in 0..10 {
                    for k in 0..n {
                        dst[k] = rnd.rand8();
                        src[k] = rnd.rand8() as u16;
                    }
                    // SAFETY: w * bh buffers at stride w.
                    let mse = unsafe { func(dst.as_mut_ptr(), w, src.as_mut_ptr(), w, w, bh) };
                    h.update_u64_val(mse);
                }
            }
            h.finalize_hex()
        };
        let scalar = eval(aom_mse_wxh_16bit_c);
        let mut simd = Vec::new();
        #[cfg(target_arch = "aarch64")]
        simd.push(("neon", eval(aom_mse_wxh_16bit_neon)));
        #[cfg(target_arch = "x86_64")]
        {
            if std::is_x86_feature_detected!("sse2") {
                simd.push(("sse2", eval(aom_mse_wxh_16bit_sse2)));
            }
            if std::is_x86_feature_detected!("avx2") {
                simd.push(("avx2", eval(aom_mse_wxh_16bit_avx2)));
            }
        }
        rec.record_exact("variance/mse_wxh_16bit", scalar, &simd);
    }

    // 2. aom_mse_16xh_16bit
    {
        type Fn = unsafe extern "C-unwind" fn(*mut u8, i32, *mut u16, i32, i32) -> u64;
        let eval = |func: Fn| -> String {
            let mut h = Sha256::new();
            for &extreme in &[false, true] {
                for &(lw, lh) in &PARAMS {
                    let (w, bh) = (1 << lw, 1 << lh);
                    let mut rnd = ACMRandom::new();
                    let mut dst = [0u8; 16 * 8];
                    let mut src = [0u16; 16 * 8];
                    for _ in 0..10 {
                        for k in 0..128 {
                            if extreme {
                                dst[k] = if rnd.rand8() & 1 != 0 { 0 } else { 255 };
                                src[k] = if rnd.rand8() & 1 != 0 {
                                    0
                                } else {
                                    CDEF_VERY_LARGE
                                };
                            } else {
                                dst[k] = rnd.rand8();
                                let v = (rnd.rand16() >> 6) as i32;
                                src[k] = if v < 256 { v as u16 } else { CDEF_VERY_LARGE };
                            }
                        }
                        // SAFETY: 16 * 8 buffers cover 16/w blocks of w x bh.
                        let mse = unsafe { func(dst.as_mut_ptr(), w, src.as_mut_ptr(), w, bh) };
                        h.update_u64_val(mse);
                    }
                }
            }
            h.finalize_hex()
        };
        let scalar = eval(aom_mse_16xh_16bit_c);
        let mut simd = Vec::new();
        #[cfg(target_arch = "aarch64")]
        simd.push(("neon", eval(aom_mse_16xh_16bit_neon)));
        #[cfg(target_arch = "x86_64")]
        {
            if std::is_x86_feature_detected!("sse2") {
                simd.push(("sse2", eval(aom_mse_16xh_16bit_sse2)));
            }
            if std::is_x86_feature_detected!("avx2") {
                simd.push(("avx2", eval(aom_mse_16xh_16bit_avx2)));
            }
        }
        rec.record_exact("variance/mse_16xh_16bit", scalar, &simd);
    }

    // 3. aom_mse_wxh_16bit_highbd
    {
        type Fn = unsafe extern "C-unwind" fn(*mut u16, i32, *mut u16, i32, i32, i32) -> u64;
        let eval = |func: Fn| -> String {
            let mask: u16 = (1 << 10) - 1;
            let mut h = Sha256::new();
            for &(lw, lh) in &PARAMS {
                let (w, bh) = (1 << lw, 1 << lh);
                let n = (w * bh) as usize;
                let mut rnd = ACMRandom::new();
                let mut dst = vec![0u16; n];
                let mut src = vec![0u16; n];
                for _ in 0..10 {
                    for k in 0..n {
                        dst[k] = rnd.rand16() & mask;
                        src[k] = rnd.rand16() & mask;
                    }
                    // SAFETY: w * bh buffers at stride w.
                    let mse = unsafe { func(dst.as_mut_ptr(), w, src.as_mut_ptr(), w, w, bh) };
                    h.update_u64_val(mse);
                }
            }
            h.finalize_hex()
        };
        let scalar = eval(aom_mse_wxh_16bit_highbd_c);
        let mut simd = Vec::new();
        #[cfg(target_arch = "aarch64")]
        simd.push(("neon", eval(aom_mse_wxh_16bit_highbd_neon)));
        #[cfg(target_arch = "x86_64")]
        {
            if std::is_x86_feature_detected!("sse2") {
                simd.push(("sse2", eval(aom_mse_wxh_16bit_highbd_sse2)));
            }
            if std::is_x86_feature_detected!("avx2") {
                simd.push(("avx2", eval(aom_mse_wxh_16bit_highbd_avx2)));
            }
        }
        rec.record_exact("variance/mse_wxh_16bit_highbd", scalar, &simd);
    }

    // 4. aom_get_var_sse_sum_8x8_quad
    {
        type Fn = unsafe extern "C-unwind" fn(
            *const u8,
            i32,
            *const u8,
            i32,
            *mut u32,
            *mut i32,
            *mut u32,
            *mut i32,
            *mut u32,
        );
        let eval = |func: Fn| -> String {
            let mut rnd = ACMRandom::new();
            let mut a = [0u8; 32 * 8];
            let mut b = [0u8; 32 * 8];
            let mut h = Sha256::new();
            for iter in 0..12 {
                for k in 0..a.len() {
                    match iter {
                        0 => {
                            a[k] = 0;
                            b[k] = 255;
                        }
                        1 => {
                            a[k] = 255;
                            b[k] = 0;
                        }
                        _ => {
                            a[k] = rnd.rand8();
                            b[k] = rnd.rand8();
                        }
                    }
                }
                let (mut sse, mut sum, mut var) = ([0u32; 4], [0i32; 4], [0u32; 4]);
                let (mut tot_sse, mut tot_sum) = (0u32, 0i32);
                // SAFETY: 32x8 buffers at stride 32.
                unsafe {
                    func(
                        a.as_ptr(),
                        32,
                        b.as_ptr(),
                        32,
                        sse.as_mut_ptr(),
                        sum.as_mut_ptr(),
                        &mut tot_sse,
                        &mut tot_sum,
                        var.as_mut_ptr(),
                    );
                }
                for v in sse {
                    h.update_u32_val(v);
                }
                h.update_i32_le(&sum);
                h.update_u32_val(tot_sse);
                h.update_i32_val(tot_sum);
                for v in var {
                    h.update_u32_val(v);
                }
            }
            h.finalize_hex()
        };
        let scalar = eval(aom_get_var_sse_sum_8x8_quad_c);
        let mut simd = Vec::new();
        #[cfg(target_arch = "aarch64")]
        simd.push(("neon", eval(aom_get_var_sse_sum_8x8_quad_neon)));
        #[cfg(target_arch = "x86_64")]
        {
            if std::is_x86_feature_detected!("sse2") {
                simd.push(("sse2", eval(aom_get_var_sse_sum_8x8_quad_sse2)));
            }
            if std::is_x86_feature_detected!("avx2") {
                simd.push(("avx2", eval(aom_get_var_sse_sum_8x8_quad_avx2)));
            }
        }
        rec.record_exact("variance/get_var_sse_sum_8x8_quad", scalar, &simd);
    }

    // 5. aom_get_var_sse_sum_16x16_dual
    {
        type Fn = unsafe extern "C-unwind" fn(
            *const u8,
            i32,
            *const u8,
            i32,
            *mut u32,
            *mut u32,
            *mut i32,
            *mut u32,
        );
        let eval = |func: Fn| -> String {
            let mut rnd = ACMRandom::new();
            let mut a = [0u8; 32 * 16];
            let mut b = [0u8; 32 * 16];
            let mut h = Sha256::new();
            for iter in 0..12 {
                for k in 0..a.len() {
                    match iter {
                        0 => {
                            a[k] = 0;
                            b[k] = 255;
                        }
                        1 => {
                            a[k] = 255;
                            b[k] = 0;
                        }
                        _ => {
                            a[k] = rnd.rand8();
                            b[k] = rnd.rand8();
                        }
                    }
                }
                let (mut sse, mut var) = ([0u32; 2], [0u32; 2]);
                let (mut tot_sse, mut tot_sum) = (0u32, 0i32);
                // SAFETY: 32x16 buffers at stride 32.
                unsafe {
                    func(
                        a.as_ptr(),
                        32,
                        b.as_ptr(),
                        32,
                        sse.as_mut_ptr(),
                        &mut tot_sse,
                        &mut tot_sum,
                        var.as_mut_ptr(),
                    );
                }
                for v in sse {
                    h.update_u32_val(v);
                }
                h.update_u32_val(tot_sse);
                h.update_i32_val(tot_sum);
                for v in var {
                    h.update_u32_val(v);
                }
            }
            h.finalize_hex()
        };
        let scalar = eval(aom_get_var_sse_sum_16x16_dual_c);
        let mut simd = Vec::new();
        #[cfg(target_arch = "aarch64")]
        simd.push(("neon", eval(aom_get_var_sse_sum_16x16_dual_neon)));
        #[cfg(target_arch = "x86_64")]
        {
            if std::is_x86_feature_detected!("sse2") {
                simd.push(("sse2", eval(aom_get_var_sse_sum_16x16_dual_sse2)));
            }
            if std::is_x86_feature_detected!("avx2") {
                simd.push(("avx2", eval(aom_get_var_sse_sum_16x16_dual_avx2)));
            }
        }
        rec.record_exact("variance/get_var_sse_sum_16x16_dual", scalar, &simd);
    }
}

fn run_block_variance_and_mse(rec: &mut GoldenRecorder) {
    type VarFn = unsafe extern "C-unwind" fn(*const u8, i32, *const u8, i32, *mut u32) -> u32;

    fn eval_lbd(func: VarFn, w: i32, h_blk: i32) -> String {
        let mut rnd = ACMRandom::new();
        let stride = (w + 16) as usize;
        let mut a = vec![0u8; stride * h_blk as usize];
        let mut b = vec![0u8; stride * h_blk as usize];
        let mut hash = Sha256::new();
        for iter in 0..10 {
            for r in 0..h_blk as usize {
                for c in 0..w as usize {
                    let idx = r * stride + c;
                    if iter == 0 {
                        a[idx] = 255;
                        b[idx] = 0;
                    } else if iter == 1 {
                        let v = rnd.rand8();
                        a[idx] = v;
                        b[idx] = v;
                    } else {
                        a[idx] = rnd.rand8();
                        b[idx] = rnd.rand8();
                    }
                }
            }
            let mut sse = 0u32;
            // SAFETY: buffers hold h_blk rows at stride.
            let var = unsafe { func(a.as_ptr(), stride as i32, b.as_ptr(), stride as i32, &mut sse) };
            hash.update_u32_val(var);
            hash.update_u32_val(sse);
        }
        hash.finalize_hex()
    }

    fn eval_hbd10(func: VarFn, w: i32, h_blk: i32) -> String {
        let mut rnd = ACMRandom::new();
        let stride = (w + 16) as usize;
        let mut a = vec![0u16; stride * h_blk as usize];
        let mut b = vec![0u16; stride * h_blk as usize];
        let mask: u16 = (1 << 10) - 1;
        let mut hash = Sha256::new();
        for iter in 0..10 {
            for r in 0..h_blk as usize {
                for c in 0..w as usize {
                    let idx = r * stride + c;
                    if iter == 0 {
                        a[idx] = mask;
                        b[idx] = 0;
                    } else {
                        a[idx] = rnd.rand16() & mask;
                        b[idx] = rnd.rand16() & mask;
                    }
                }
            }
            let mut sse = 0u32;
            // SAFETY: CONVERT_TO_BYTEPTR of u16 buffers holding h_blk rows at stride.
            let var = unsafe {
                func(
                    to_byteptr_const(a.as_ptr()),
                    stride as i32,
                    to_byteptr_const(b.as_ptr()),
                    stride as i32,
                    &mut sse,
                )
            };
            hash.update_u32_val(var);
            hash.update_u32_val(sse);
        }
        hash.finalize_hex()
    }

    // LBD variance 4x4, 8x8, 16x16, 32x32 + MSE 8x8, 16x16
    {
        let s = eval_lbd(aom_variance4x4_c, 4, 4);
        let mut simd = Vec::new();
        #[cfg(target_arch = "aarch64")]
        simd.push(("neon", eval_lbd(aom_variance4x4_neon, 4, 4)));
        #[cfg(target_arch = "x86_64")]
        if std::is_x86_feature_detected!("sse2") {
            simd.push(("sse2", eval_lbd(aom_variance4x4_sse2, 4, 4)));
        }
        rec.record_exact("variance/lbd_4x4", s, &simd);
    }
    {
        let s = eval_lbd(aom_variance8x8_c, 8, 8);
        let mut simd = Vec::new();
        #[cfg(target_arch = "aarch64")]
        simd.push(("neon", eval_lbd(aom_variance8x8_neon, 8, 8)));
        #[cfg(target_arch = "x86_64")]
        if std::is_x86_feature_detected!("sse2") {
            simd.push(("sse2", eval_lbd(aom_variance8x8_sse2, 8, 8)));
        }
        rec.record_exact("variance/lbd_8x8", s, &simd);
    }
    {
        let s = eval_lbd(aom_variance16x16_c, 16, 16);
        let mut simd = Vec::new();
        #[cfg(target_arch = "aarch64")]
        simd.push(("neon", eval_lbd(aom_variance16x16_neon, 16, 16)));
        #[cfg(target_arch = "x86_64")]
        {
            if std::is_x86_feature_detected!("sse2") {
                simd.push(("sse2", eval_lbd(aom_variance16x16_sse2, 16, 16)));
            }
            if std::is_x86_feature_detected!("avx2") {
                simd.push(("avx2", eval_lbd(aom_variance16x16_avx2, 16, 16)));
            }
        }
        rec.record_exact("variance/lbd_16x16", s, &simd);
    }
    {
        let s = eval_lbd(aom_variance32x32_c, 32, 32);
        let mut simd = Vec::new();
        #[cfg(target_arch = "aarch64")]
        simd.push(("neon", eval_lbd(aom_variance32x32_neon, 32, 32)));
        #[cfg(target_arch = "x86_64")]
        {
            if std::is_x86_feature_detected!("sse2") {
                simd.push(("sse2", eval_lbd(aom_variance32x32_sse2, 32, 32)));
            }
            if std::is_x86_feature_detected!("avx2") {
                simd.push(("avx2", eval_lbd(aom_variance32x32_avx2, 32, 32)));
            }
        }
        rec.record_exact("variance/lbd_32x32", s, &simd);
    }
    {
        let s = eval_lbd(aom_mse8x8_c, 8, 8);
        let mut simd = Vec::new();
        #[cfg(target_arch = "aarch64")]
        simd.push(("neon", eval_lbd(aom_mse8x8_neon, 8, 8)));
        #[cfg(target_arch = "x86_64")]
        if std::is_x86_feature_detected!("sse2") {
            simd.push(("sse2", eval_lbd(aom_mse8x8_sse2, 8, 8)));
        }
        rec.record_exact("variance/mse_lbd_8x8", s, &simd);
    }
    {
        let s = eval_lbd(aom_mse16x16_c, 16, 16);
        let mut simd = Vec::new();
        #[cfg(target_arch = "aarch64")]
        simd.push(("neon", eval_lbd(aom_mse16x16_neon, 16, 16)));
        #[cfg(target_arch = "x86_64")]
        {
            if std::is_x86_feature_detected!("sse2") {
                simd.push(("sse2", eval_lbd(aom_mse16x16_sse2, 16, 16)));
            }
            if std::is_x86_feature_detected!("avx2") {
                simd.push(("avx2", eval_lbd(aom_mse16x16_avx2, 16, 16)));
            }
        }
        rec.record_exact("variance/mse_lbd_16x16", s, &simd);
    }

    // HBD 10-bit variance & MSE
    {
        let s = eval_hbd10(aom_highbd_10_variance4x4_c, 4, 4);
        let mut simd = Vec::new();
        #[cfg(target_arch = "aarch64")]
        simd.push(("neon", eval_hbd10(aom_highbd_10_variance4x4_neon, 4, 4)));
        #[cfg(target_arch = "x86_64")]
        if std::is_x86_feature_detected!("sse4.1") {
            simd.push(("sse4.1", eval_hbd10(aom_highbd_10_variance4x4_sse4_1, 4, 4)));
        }
        rec.record_exact("variance/hbd10_4x4", s, &simd);
    }
    {
        let s = eval_hbd10(aom_highbd_10_variance8x8_c, 8, 8);
        let mut simd = Vec::new();
        #[cfg(target_arch = "aarch64")]
        simd.push(("neon", eval_hbd10(aom_highbd_10_variance8x8_neon, 8, 8)));
        #[cfg(target_arch = "x86_64")]
        if std::is_x86_feature_detected!("avx2") {
            simd.push(("avx2", eval_hbd10(aom_highbd_10_variance8x8_avx2, 8, 8)));
        }
        rec.record_exact("variance/hbd10_8x8", s, &simd);
    }
    {
        let s = eval_hbd10(aom_highbd_10_variance16x16_c, 16, 16);
        let mut simd = Vec::new();
        #[cfg(target_arch = "aarch64")]
        simd.push(("neon", eval_hbd10(aom_highbd_10_variance16x16_neon, 16, 16)));
        #[cfg(target_arch = "x86_64")]
        if std::is_x86_feature_detected!("avx2") {
            simd.push(("avx2", eval_hbd10(aom_highbd_10_variance16x16_avx2, 16, 16)));
        }
        rec.record_exact("variance/hbd10_16x16", s, &simd);
    }
    {
        let s = eval_hbd10(aom_highbd_10_variance32x32_c, 32, 32);
        let mut simd = Vec::new();
        #[cfg(target_arch = "aarch64")]
        simd.push(("neon", eval_hbd10(aom_highbd_10_variance32x32_neon, 32, 32)));
        #[cfg(target_arch = "x86_64")]
        if std::is_x86_feature_detected!("avx2") {
            simd.push(("avx2", eval_hbd10(aom_highbd_10_variance32x32_avx2, 32, 32)));
        }
        rec.record_exact("variance/hbd10_32x32", s, &simd);
    }
    {
        let s = eval_hbd10(aom_highbd_10_mse16x16_c, 16, 16);
        let mut simd = Vec::new();
        #[cfg(target_arch = "aarch64")]
        simd.push(("neon", eval_hbd10(aom_highbd_10_mse16x16_neon, 16, 16)));
        #[cfg(target_arch = "x86_64")]
        if std::is_x86_feature_detected!("avx2") {
            simd.push(("avx2", eval_hbd10(aom_highbd_10_mse16x16_avx2, 16, 16)));
        }
        rec.record_exact("variance/mse_hbd10_16x16", s, &simd);
    }

    // HBD 8-bit and 12-bit variance & MSE
    fn eval_hbd_bd(func: VarFn, w: i32, h_blk: i32, bd: u32) -> String {
        let mut rnd = ACMRandom::new();
        let stride = (w + 16) as usize;
        let mut a = vec![0u16; stride * h_blk as usize];
        let mut b = vec![0u16; stride * h_blk as usize];
        let mask: u16 = ((1u32 << bd) - 1) as u16;
        let mut hash = Sha256::new();
        for iter in 0..10 {
            for r in 0..h_blk as usize {
                for c in 0..w as usize {
                    let idx = r * stride + c;
                    if iter == 0 {
                        a[idx] = mask;
                        b[idx] = 0;
                    } else {
                        a[idx] = rnd.rand16() & mask;
                        b[idx] = rnd.rand16() & mask;
                    }
                }
            }
            let mut sse = 0u32;
            // SAFETY: CONVERT_TO_BYTEPTR of u16 buffers holding h_blk rows at stride.
            let var = unsafe {
                func(
                    to_byteptr_const(a.as_ptr()),
                    stride as i32,
                    to_byteptr_const(b.as_ptr()),
                    stride as i32,
                    &mut sse,
                )
            };
            hash.update_u32_val(var);
            hash.update_u32_val(sse);
        }
        hash.finalize_hex()
    }
    {
        let s = eval_hbd_bd(aom_highbd_8_variance4x4_c, 4, 4, 8);
        let mut simd = Vec::new();
        #[cfg(target_arch = "aarch64")]
        simd.push(("neon", eval_hbd_bd(aom_highbd_8_variance4x4_neon, 4, 4, 8)));
        #[cfg(target_arch = "x86_64")]
        if std::is_x86_feature_detected!("sse4.1") {
            simd.push((
                "sse4.1",
                eval_hbd_bd(aom_highbd_8_variance4x4_sse4_1, 4, 4, 8),
            ));
        }
        rec.record_exact("variance/hbd8_4x4", s, &simd);
    }
    {
        let s = eval_hbd_bd(aom_highbd_8_variance16x16_c, 16, 16, 8);
        let mut simd = Vec::new();
        #[cfg(target_arch = "aarch64")]
        simd.push((
            "neon",
            eval_hbd_bd(aom_highbd_8_variance16x16_neon, 16, 16, 8),
        ));
        rec.record_exact("variance/hbd8_16x16", s, &simd);
    }
    {
        let s = eval_hbd_bd(aom_highbd_8_mse16x16_c, 16, 16, 8);
        let mut simd = Vec::new();
        #[cfg(target_arch = "aarch64")]
        simd.push(("neon", eval_hbd_bd(aom_highbd_8_mse16x16_neon, 16, 16, 8)));
        rec.record_exact("variance/mse_hbd8_16x16", s, &simd);
    }
    {
        let s = eval_hbd_bd(aom_highbd_12_variance4x4_c, 4, 4, 12);
        let mut simd = Vec::new();
        #[cfg(target_arch = "aarch64")]
        simd.push((
            "neon",
            eval_hbd_bd(aom_highbd_12_variance4x4_neon, 4, 4, 12),
        ));
        #[cfg(target_arch = "x86_64")]
        if std::is_x86_feature_detected!("sse4.1") {
            simd.push((
                "sse4.1",
                eval_hbd_bd(aom_highbd_12_variance4x4_sse4_1, 4, 4, 12),
            ));
        }
        rec.record_exact("variance/hbd12_4x4", s, &simd);
    }
    {
        let s = eval_hbd_bd(aom_highbd_12_variance16x16_c, 16, 16, 12);
        let mut simd = Vec::new();
        #[cfg(target_arch = "aarch64")]
        simd.push((
            "neon",
            eval_hbd_bd(aom_highbd_12_variance16x16_neon, 16, 16, 12),
        ));
        rec.record_exact("variance/hbd12_16x16", s, &simd);
    }
    {
        let s = eval_hbd_bd(aom_highbd_12_mse16x16_c, 16, 16, 12);
        let mut simd = Vec::new();
        #[cfg(target_arch = "aarch64")]
        simd.push((
            "neon",
            eval_hbd_bd(aom_highbd_12_mse16x16_neon, 16, 16, 12),
        ));
        rec.record_exact("variance/mse_hbd12_16x16", s, &simd);
    }
}

fn run_sum_squares_and_sse(rec: &mut GoldenRecorder) {
    // 1. aom_get_blk_sse_sum
    {
        type Fn = unsafe extern "C-unwind" fn(*const i16, i32, i32, i32, *mut i32, *mut i64);
        let eval = |func: Fn| -> String {
            let mut rnd = ACMRandom::new();
            let mut data = Aligned32([0i16; 64 * 64]);
            let mut h = Sha256::new();
            for &(bw, bh) in &[(4, 4), (8, 8), (16, 8), (16, 16), (32, 32), (64, 16)] {
                for extreme in [false, true] {
                    for v in data.0.iter_mut() {
                        *v = if extreme {
                            if rnd.rand8() & 1 != 0 {
                                4095
                            } else {
                                -4095
                            }
                        } else {
                            (rnd.pseudo_uniform(8191) - 4095) as i16
                        };
                    }
                    let (mut x_sum, mut x2_sum) = (0i32, 0i64);
                    // SAFETY: 64x64 buffer at stride 64.
                    unsafe { func(data.0.as_ptr(), 64, bw, bh, &mut x_sum, &mut x2_sum) };
                    h.update_i32_val(x_sum);
                    h.update_i64_val(x2_sum);
                }
            }
            h.finalize_hex()
        };
        let scalar = eval(aom_get_blk_sse_sum_c);
        let mut simd = Vec::new();
        #[cfg(target_arch = "aarch64")]
        simd.push(("neon", eval(aom_get_blk_sse_sum_neon)));
        #[cfg(target_arch = "x86_64")]
        {
            if std::is_x86_feature_detected!("sse2") {
                simd.push(("sse2", eval(aom_get_blk_sse_sum_sse2)));
            }
            if std::is_x86_feature_detected!("avx2") {
                simd.push(("avx2", eval(aom_get_blk_sse_sum_avx2)));
            }
        }
        rec.record_exact("sum_squares/get_blk_sse_sum", scalar, &simd);
    }

    // 2. aom_sum_sse_2d_i16
    {
        type Fn = unsafe extern "C-unwind" fn(*const i16, i32, i32, i32, *mut i32) -> u64;
        let eval = |func: Fn| -> String {
            let mut rnd = ACMRandom::new();
            let mut src = vec![0i16; 128 * 128];
            let mut h = Sha256::new();
            for &(w, bh) in &[(4, 4), (7, 5), (16, 12), (29, 17), (64, 32)] {
                for r in 0..bh {
                    for c in 0..w {
                        src[(r * 128 + c) as usize] = (rnd.pseudo_uniform(8191) - 4095) as i16;
                    }
                }
                let mut sum = 0i32;
                // SAFETY: 128x128 buffer at stride 128.
                let sse = unsafe { func(src.as_ptr(), 128, w, bh, &mut sum) };
                h.update_u64_val(sse);
                h.update_i32_val(sum);
            }
            h.finalize_hex()
        };
        let scalar = eval(aom_sum_sse_2d_i16_c);
        let mut simd = Vec::new();
        #[cfg(target_arch = "aarch64")]
        simd.push(("neon", eval(aom_sum_sse_2d_i16_neon)));
        #[cfg(target_arch = "x86_64")]
        {
            if std::is_x86_feature_detected!("sse2") {
                simd.push(("sse2", eval(aom_sum_sse_2d_i16_sse2)));
            }
            if std::is_x86_feature_detected!("avx2") {
                simd.push(("avx2", eval(aom_sum_sse_2d_i16_avx2)));
            }
        }
        rec.record_exact("sum_squares/sum_sse_2d_i16", scalar, &simd);
    }

    // 3. aom_sum_squares_2d_i16 & aom_sum_squares_i16
    {
        type Fn2d = unsafe extern "C-unwind" fn(*const i16, i32, i32, i32) -> u64;
        let eval = |func: Fn2d| -> String {
            let mut rnd = ACMRandom::new();
            let mut src = vec![0i16; 128 * 128];
            let mut h = Sha256::new();
            for &(w, bh) in &[(4, 4), (9, 7), (16, 16), (32, 24)] {
                for r in 0..bh {
                    for c in 0..w {
                        src[(r * 128 + c) as usize] = (rnd.pseudo_uniform(8191) - 4095) as i16;
                    }
                }
                // SAFETY: 128x128 buffer at stride 128.
                let s = unsafe { func(src.as_ptr(), 128, w, bh) };
                h.update_u64_val(s);
            }
            h.finalize_hex()
        };
        let scalar = eval(aom_sum_squares_2d_i16_c);
        let mut simd = Vec::new();
        #[cfg(target_arch = "aarch64")]
        simd.push(("neon", eval(aom_sum_squares_2d_i16_neon)));
        #[cfg(target_arch = "x86_64")]
        {
            if std::is_x86_feature_detected!("sse2") {
                simd.push(("sse2", eval(aom_sum_squares_2d_i16_sse2)));
            }
            if std::is_x86_feature_detected!("avx2") {
                simd.push(("avx2", eval(aom_sum_squares_2d_i16_avx2)));
            }
        }
        rec.record_exact("sum_squares/sum_squares_2d_i16", scalar, &simd);
    }
    {
        type Fn1d = unsafe extern "C-unwind" fn(*const i16, u32) -> u64;
        let eval = |func: Fn1d| -> String {
            let mut rnd = ACMRandom::new();
            let mut src = [0i16; 256];
            let mut h = Sha256::new();
            for &n in &[1u32, 7, 16, 63, 128, 255] {
                for v in src[..n as usize].iter_mut() {
                    *v = (rnd.pseudo_uniform(8191) - 4095) as i16;
                }
                // SAFETY: src holds 256 >= n elements.
                let s = unsafe { func(src.as_ptr(), n) };
                h.update_u64_val(s);
            }
            h.finalize_hex()
        };
        let scalar = eval(aom_sum_squares_i16_c);
        let mut simd = Vec::new();
        #[cfg(target_arch = "aarch64")]
        simd.push(("neon", eval(aom_sum_squares_i16_neon)));
        #[cfg(target_arch = "x86_64")]
        if std::is_x86_feature_detected!("sse2") {
            simd.push(("sse2", eval(aom_sum_squares_i16_sse2)));
        }
        rec.record_exact("sum_squares/sum_squares_i16", scalar, &simd);
    }

    // 4. aom_sse & aom_highbd_sse
    {
        type SseFn = unsafe extern "C-unwind" fn(*const u8, i32, *const u8, i32, i32, i32) -> i64;
        let eval_lbd = |func: SseFn| -> String {
            let mut rnd = ACMRandom::new();
            let mut a = vec![0u8; 128 * 64];
            let mut b = vec![0u8; 128 * 64];
            let mut h = Sha256::new();
            for &(w, bh) in &[(4, 4), (8, 12), (16, 16), (36, 20), (64, 32)] {
                for i in 0..a.len() {
                    a[i] = rnd.rand8();
                    b[i] = rnd.rand8();
                }
                // SAFETY: 128x64 buffers at stride 128.
                let s = unsafe { func(a.as_ptr(), 128, b.as_ptr(), 128, w, bh) };
                h.update_i64_val(s);
            }
            h.finalize_hex()
        };
        let scalar = eval_lbd(aom_sse_c);
        let mut simd = Vec::new();
        #[cfg(target_arch = "aarch64")]
        simd.push(("neon", eval_lbd(aom_sse_neon)));
        #[cfg(target_arch = "x86_64")]
        {
            if std::is_x86_feature_detected!("sse4.1") {
                simd.push(("sse4.1", eval_lbd(aom_sse_sse4_1)));
            }
            if std::is_x86_feature_detected!("avx2") {
                simd.push(("avx2", eval_lbd(aom_sse_avx2)));
            }
        }
        rec.record_exact("sum_squares/sse_lbd", scalar, &simd);

        let eval_hbd = |func: SseFn| -> String {
            let mut rnd = ACMRandom::new();
            let mut a = vec![0u16; 128 * 64];
            let mut b = vec![0u16; 128 * 64];
            let mut h = Sha256::new();
            for &(w, bh) in &[(4, 4), (8, 12), (16, 16), (36, 20), (64, 32)] {
                for i in 0..a.len() {
                    a[i] = rnd.rand12();
                    b[i] = rnd.rand12();
                }
                // SAFETY: CONVERT_TO_BYTEPTR of 128x64 u16 buffers at stride 128.
                let s = unsafe {
                    func(
                        to_byteptr_const(a.as_ptr()),
                        128,
                        to_byteptr_const(b.as_ptr()),
                        128,
                        w,
                        bh,
                    )
                };
                h.update_i64_val(s);
            }
            h.finalize_hex()
        };
        let scalar = eval_hbd(aom_highbd_sse_c);
        let mut simd = Vec::new();
        #[cfg(target_arch = "aarch64")]
        simd.push(("neon", eval_hbd(aom_highbd_sse_neon)));
        #[cfg(target_arch = "x86_64")]
        {
            if std::is_x86_feature_detected!("sse4.1") {
                simd.push(("sse4.1", eval_hbd(aom_highbd_sse_sse4_1)));
            }
            if std::is_x86_feature_detected!("avx2") {
                simd.push(("avx2", eval_hbd(aom_highbd_sse_avx2)));
            }
        }
        rec.record_exact("sum_squares/sse_hbd", scalar, &simd);
    }

    // 5. aom_var_2d_u8 & aom_var_2d_u16
    {
        type Var2dFn = unsafe extern "C-unwind" fn(*mut u8, i32, i32, i32) -> u64;
        let eval_u8 = |func: Var2dFn| -> String {
            let mut rnd = ACMRandom::new();
            let mut src = vec![0u8; 128 * 64];
            let mut h = Sha256::new();
            for &(w, bh) in &[(4, 4), (8, 16), (16, 16), (32, 32)] {
                for v in src.iter_mut() {
                    *v = rnd.rand8();
                }
                // SAFETY: 128x64 buffer at stride 128.
                let v = unsafe { func(src.as_mut_ptr(), 128, w, bh) };
                h.update_u64_val(v);
            }
            h.finalize_hex()
        };
        let scalar = eval_u8(aom_var_2d_u8_c);
        let mut simd = Vec::new();
        #[cfg(target_arch = "aarch64")]
        simd.push(("neon", eval_u8(aom_var_2d_u8_neon)));
        #[cfg(target_arch = "x86_64")]
        {
            if std::is_x86_feature_detected!("sse2") {
                simd.push(("sse2", eval_u8(aom_var_2d_u8_sse2)));
            }
            if std::is_x86_feature_detected!("avx2") {
                simd.push(("avx2", eval_u8(aom_var_2d_u8_avx2)));
            }
        }
        rec.record_exact("sum_squares/var_2d_u8", scalar, &simd);

        let eval_u16 = |func: Var2dFn| -> String {
            let mut rnd = ACMRandom::new();
            let mut src = vec![0u16; 128 * 64];
            let mut h = Sha256::new();
            for &(w, bh) in &[(4, 4), (7, 9), (16, 16), (32, 24)] {
                for v in src.iter_mut() {
                    *v = rnd.rand12();
                }
                // SAFETY: aom_var_2d_u16 uses CONVERT_TO_BYTEPTR on the u16 buffer.
                let v = unsafe { func(to_byteptr_mut(src.as_mut_ptr()), 128, w, bh) };
                h.update_u64_val(v);
            }
            h.finalize_hex()
        };
        let scalar = eval_u16(aom_var_2d_u16_c);
        let mut simd = Vec::new();
        #[cfg(target_arch = "aarch64")]
        simd.push(("neon", eval_u16(aom_var_2d_u16_neon)));
        #[cfg(target_arch = "x86_64")]
        {
            if std::is_x86_feature_detected!("sse2") {
                simd.push(("sse2", eval_u16(aom_var_2d_u16_sse2)));
            }
            if std::is_x86_feature_detected!("avx2") {
                simd.push(("avx2", eval_u16(aom_var_2d_u16_avx2)));
            }
        }
        rec.record_exact("sum_squares/var_2d_u16", scalar, &simd);
    }
}

fn run_subtract_hadamard_error_horver_encodetxb(rec: &mut GoldenRecorder) {
    // 1. Subtract block (lowbd & highbd)
    {
        type SubFn = unsafe extern "C-unwind" fn(
            i32,
            i32,
            *mut i16,
            isize,
            *const u8,
            isize,
            *const u8,
            isize,
        );
        const SIZES: [(i32, i32); 6] = [(4, 4), (8, 4), (8, 8), (16, 16), (32, 16), (64, 32)];
        let eval_lbd = |func: SubFn| -> String {
            let mut rnd = ACMRandom::new();
            let mut src = Box::new(Aligned32([0u8; 64 * 64]));
            let mut pred = Box::new(Aligned32([0u8; 64 * 64]));
            let mut diff = Box::new(Aligned32([0i16; 64 * 64]));
            let mut h = Sha256::new();
            for &(w, bh) in &SIZES {
                let n = (w * bh) as usize;
                for i in 0..n {
                    src.0[i] = rnd.rand8();
                    pred.0[i] = rnd.rand8();
                }
                diff.0[..n].fill(0);
                // SAFETY: 32-byte aligned buffers cover w * bh at stride w.
                unsafe {
                    func(
                        bh,
                        w,
                        diff.0.as_mut_ptr(),
                        w as isize,
                        src.0.as_ptr(),
                        w as isize,
                        pred.0.as_ptr(),
                        w as isize,
                    );
                }
                h.update_i16_le(&diff.0[..n]);
            }
            h.finalize_hex()
        };
        let scalar = eval_lbd(aom_subtract_block_c);
        let mut simd = Vec::new();
        #[cfg(target_arch = "aarch64")]
        simd.push(("neon", eval_lbd(aom_subtract_block_neon)));
        #[cfg(target_arch = "x86_64")]
        if std::is_x86_feature_detected!("avx2") {
            simd.push(("avx2", eval_lbd(aom_subtract_block_avx2)));
        }
        rec.record_exact("subtract/block_lbd", scalar, &simd);

        let eval_hbd = |func: SubFn| -> String {
            let mut rnd = ACMRandom::new();
            let mut src = Box::new(Aligned32([0u16; 64 * 64]));
            let mut pred = Box::new(Aligned32([0u16; 64 * 64]));
            let mut diff = Box::new(Aligned32([0i16; 64 * 64]));
            let mut h = Sha256::new();
            for &(w, bh) in &SIZES {
                let n = (w * bh) as usize;
                for i in 0..n {
                    src.0[i] = rnd.rand12();
                    pred.0[i] = rnd.rand12();
                }
                diff.0[..n].fill(0);
                // SAFETY: CONVERT_TO_BYTEPTR of aligned u16 buffers, aligned diff.
                unsafe {
                    func(
                        bh,
                        w,
                        diff.0.as_mut_ptr(),
                        w as isize,
                        to_byteptr_const(src.0.as_ptr()),
                        w as isize,
                        to_byteptr_const(pred.0.as_ptr()),
                        w as isize,
                    );
                }
                h.update_i16_le(&diff.0[..n]);
            }
            h.finalize_hex()
        };
        let scalar = eval_hbd(aom_highbd_subtract_block_c);
        let mut simd = Vec::new();
        #[cfg(target_arch = "aarch64")]
        simd.push(("neon", eval_hbd(aom_highbd_subtract_block_neon)));
        #[cfg(target_arch = "x86_64")]
        if std::is_x86_feature_detected!("sse2") {
            simd.push(("sse2", eval_hbd(aom_highbd_subtract_block_sse2)));
        }
        rec.record_exact("subtract/block_hbd", scalar, &simd);
    }

    // 2. Hadamard transforms (sorted coefficient multiset hash so _c, NEON, SSE2, AVX2 match bit-for-bit)
    {
        type HadFn = unsafe extern "C-unwind" fn(*const i16, isize, *mut i32);
        type HadLpFn = unsafe extern "C-unwind" fn(*const i16, isize, *mut i16);

        let eval_i32 = |func: HadFn, n: usize, max_val: i32| -> String {
            let mut rnd = ACMRandom::new();
            let stride = n + 8;
            let mut src = vec![0i16; stride * n];
            let mut coeff = vec![0i32; n * n];
            let mut h = Sha256::new();
            for iter in 0..6 {
                for r in 0..n {
                    for c in 0..n {
                        src[r * stride + c] = if iter == 0 {
                            max_val as i16
                        } else {
                            (rnd.pseudo_uniform(2 * max_val + 1) - max_val) as i16
                        };
                    }
                }
                coeff.fill(0);
                // SAFETY: src holds n rows at stride; coeff holds n * n entries.
                unsafe { func(src.as_ptr(), stride as isize, coeff.as_mut_ptr()) };
                coeff.sort_unstable();
                h.update_i32_le(&coeff);
            }
            h.finalize_hex()
        };

        let eval_lp = |func: HadLpFn, n: usize, out_len: usize| -> String {
            let mut rnd = ACMRandom::new();
            let stride = n + 8;
            let rows = out_len / n;
            let mut src = vec![0i16; stride * rows];
            let mut coeff = vec![0i16; out_len];
            let mut h = Sha256::new();
            for _ in 0..6 {
                for r in 0..rows {
                    for c in 0..n {
                        src[r * stride + c] = (rnd.pseudo_uniform(511) - 255) as i16;
                    }
                }
                coeff.fill(0);
                // SAFETY: src holds rows at stride; coeff holds out_len entries.
                unsafe { func(src.as_ptr(), stride as isize, coeff.as_mut_ptr()) };
                coeff.sort_unstable();
                h.update_i16_le(&coeff);
            }
            h.finalize_hex()
        };

        {
            let s = eval_i32(aom_hadamard_4x4_c, 4, 255);
            let mut simd = Vec::new();
            #[cfg(target_arch = "aarch64")]
            simd.push(("neon", eval_i32(aom_hadamard_4x4_neon, 4, 255)));
            #[cfg(target_arch = "x86_64")]
            if std::is_x86_feature_detected!("sse2") {
                simd.push(("sse2", eval_i32(aom_hadamard_4x4_sse2, 4, 255)));
            }
            rec.record_exact("hadamard/lbd_4x4", s, &simd);
        }
        {
            let s = eval_i32(aom_hadamard_8x8_c, 8, 255);
            let mut simd = Vec::new();
            #[cfg(target_arch = "aarch64")]
            simd.push(("neon", eval_i32(aom_hadamard_8x8_neon, 8, 255)));
            #[cfg(target_arch = "x86_64")]
            if std::is_x86_feature_detected!("sse2") {
                simd.push(("sse2", eval_i32(aom_hadamard_8x8_sse2, 8, 255)));
            }
            rec.record_exact("hadamard/lbd_8x8", s, &simd);
        }
        {
            let s = eval_i32(aom_hadamard_16x16_c, 16, 255);
            let mut simd = Vec::new();
            #[cfg(target_arch = "aarch64")]
            simd.push(("neon", eval_i32(aom_hadamard_16x16_neon, 16, 255)));
            #[cfg(target_arch = "x86_64")]
            {
                if std::is_x86_feature_detected!("sse2") {
                    simd.push(("sse2", eval_i32(aom_hadamard_16x16_sse2, 16, 255)));
                }
                if std::is_x86_feature_detected!("avx2") {
                    simd.push(("avx2", eval_i32(aom_hadamard_16x16_avx2, 16, 255)));
                }
            }
            rec.record_exact("hadamard/lbd_16x16", s, &simd);
        }
        {
            let s = eval_i32(aom_hadamard_32x32_c, 32, 255);
            let mut simd = Vec::new();
            #[cfg(target_arch = "aarch64")]
            simd.push(("neon", eval_i32(aom_hadamard_32x32_neon, 32, 255)));
            #[cfg(target_arch = "x86_64")]
            {
                if std::is_x86_feature_detected!("sse2") {
                    simd.push(("sse2", eval_i32(aom_hadamard_32x32_sse2, 32, 255)));
                }
                if std::is_x86_feature_detected!("avx2") {
                    simd.push(("avx2", eval_i32(aom_hadamard_32x32_avx2, 32, 255)));
                }
            }
            rec.record_exact("hadamard/lbd_32x32", s, &simd);
        }
        {
            let s = eval_lp(aom_hadamard_lp_8x8_c, 8, 64);
            let mut simd = Vec::new();
            #[cfg(target_arch = "aarch64")]
            simd.push(("neon", eval_lp(aom_hadamard_lp_8x8_neon, 8, 64)));
            #[cfg(target_arch = "x86_64")]
            if std::is_x86_feature_detected!("sse2") {
                simd.push(("sse2", eval_lp(aom_hadamard_lp_8x8_sse2, 8, 64)));
            }
            rec.record_exact("hadamard/lp_8x8", s, &simd);
        }
        {
            let s = eval_lp(aom_hadamard_lp_8x8_dual_c, 8, 128);
            let mut simd = Vec::new();
            #[cfg(target_arch = "aarch64")]
            simd.push(("neon", eval_lp(aom_hadamard_lp_8x8_dual_neon, 8, 128)));
            #[cfg(target_arch = "x86_64")]
            {
                if std::is_x86_feature_detected!("sse2") {
                    simd.push(("sse2", eval_lp(aom_hadamard_lp_8x8_dual_sse2, 8, 128)));
                }
                if std::is_x86_feature_detected!("avx2") {
                    simd.push(("avx2", eval_lp(aom_hadamard_lp_8x8_dual_avx2, 8, 128)));
                }
            }
            rec.record_exact("hadamard/lp_8x8_dual", s, &simd);
        }
        {
            let s = eval_lp(aom_hadamard_lp_16x16_c, 16, 256);
            let mut simd = Vec::new();
            #[cfg(target_arch = "aarch64")]
            simd.push(("neon", eval_lp(aom_hadamard_lp_16x16_neon, 16, 256)));
            #[cfg(target_arch = "x86_64")]
            {
                if std::is_x86_feature_detected!("sse2") {
                    simd.push(("sse2", eval_lp(aom_hadamard_lp_16x16_sse2, 16, 256)));
                }
                if std::is_x86_feature_detected!("avx2") {
                    simd.push(("avx2", eval_lp(aom_hadamard_lp_16x16_avx2, 16, 256)));
                }
            }
            rec.record_exact("hadamard/lp_16x16", s, &simd);
        }
        {
            let s = eval_i32(aom_highbd_hadamard_8x8_c, 8, 4095);
            let mut simd = Vec::new();
            #[cfg(target_arch = "aarch64")]
            simd.push(("neon", eval_i32(aom_highbd_hadamard_8x8_neon, 8, 4095)));
            #[cfg(target_arch = "x86_64")]
            if std::is_x86_feature_detected!("avx2") {
                simd.push(("avx2", eval_i32(aom_highbd_hadamard_8x8_avx2, 8, 4095)));
            }
            rec.record_exact("hadamard/hbd_8x8", s, &simd);
        }
        {
            let s = eval_i32(aom_highbd_hadamard_16x16_c, 16, 4095);
            let mut simd = Vec::new();
            #[cfg(target_arch = "aarch64")]
            simd.push(("neon", eval_i32(aom_highbd_hadamard_16x16_neon, 16, 4095)));
            #[cfg(target_arch = "x86_64")]
            if std::is_x86_feature_detected!("avx2") {
                simd.push(("avx2", eval_i32(aom_highbd_hadamard_16x16_avx2, 16, 4095)));
            }
            rec.record_exact("hadamard/hbd_16x16", s, &simd);
        }
        {
            let s = eval_i32(aom_highbd_hadamard_32x32_c, 32, 4095);
            let mut simd = Vec::new();
            #[cfg(target_arch = "aarch64")]
            simd.push(("neon", eval_i32(aom_highbd_hadamard_32x32_neon, 32, 4095)));
            #[cfg(target_arch = "x86_64")]
            if std::is_x86_feature_detected!("avx2") {
                simd.push(("avx2", eval_i32(aom_highbd_hadamard_32x32_avx2, 32, 4095)));
            }
            rec.record_exact("hadamard/hbd_32x32", s, &simd);
        }
    }

    // 3. Block error (`av1_block_error`, `av1_block_error_lp`, `av1_highbd_block_error`)
    {
        type ErrFn = unsafe extern "C-unwind" fn(*const i32, *const i32, isize, *mut i64) -> i64;
        let eval_err = |func: ErrFn| -> String {
            let mut rnd = ACMRandom::new();
            let mut coeff = Aligned32([0i32; 1024]);
            let mut dq = Aligned32([0i32; 1024]);
            let mut h = Sha256::new();
            for &bs in &[16isize, 64, 256, 1024] {
                for i in 0..bs as usize {
                    let sign = if rnd.pseudo_uniform(2) != 0 { 1 } else { -1 };
                    coeff.0[i] = sign * rnd.pseudo_uniform(1 << 15);
                    dq.0[i] = sign * rnd.pseudo_uniform(1 << 15);
                }
                let mut ssz = 0i64;
                // SAFETY: 32-byte aligned buffers hold 1024 >= bs elements.
                let err = unsafe { func(coeff.0.as_ptr(), dq.0.as_ptr(), bs, &mut ssz) };
                h.update_i64_val(err);
                h.update_i64_val(ssz);
            }
            h.finalize_hex()
        };
        let s = eval_err(av1_block_error_c);
        let mut simd = Vec::new();
        #[cfg(target_arch = "aarch64")]
        simd.push(("neon", eval_err(av1_block_error_neon)));
        #[cfg(target_arch = "x86_64")]
        if std::is_x86_feature_detected!("avx2") {
            simd.push(("avx2", eval_err(av1_block_error_avx2)));
        }
        rec.record_exact("error_block/block_error", s, &simd);

        type ErrLpFn = unsafe extern "C-unwind" fn(*const i16, *const i16, isize) -> i64;
        let eval_lp = |func: ErrLpFn| -> String {
            let mut rnd = ACMRandom::new();
            let mut coeff = Aligned32([0i16; 1024]);
            let mut dq = Aligned32([0i16; 1024]);
            let mut h = Sha256::new();
            for &bs in &[16isize, 64, 256, 1024] {
                for i in 0..bs as usize {
                    coeff.0[i] = rnd.rand15_signed();
                    dq.0[i] = rnd.rand15_signed();
                }
                // SAFETY: 32-byte aligned buffers hold 1024 >= bs elements.
                let err = unsafe { func(coeff.0.as_ptr(), dq.0.as_ptr(), bs) };
                h.update_i64_val(err);
            }
            h.finalize_hex()
        };
        let s = eval_lp(av1_block_error_lp_c);
        let mut simd = Vec::new();
        #[cfg(target_arch = "aarch64")]
        simd.push(("neon", eval_lp(av1_block_error_lp_neon)));
        #[cfg(target_arch = "x86_64")]
        if std::is_x86_feature_detected!("avx2") {
            simd.push(("avx2", eval_lp(av1_block_error_lp_avx2)));
        }
        rec.record_exact("error_block/block_error_lp", s, &simd);

        type ErrHbdFn =
            unsafe extern "C-unwind" fn(*const i32, *const i32, isize, *mut i64, i32) -> i64;
        let eval_hbd = |func: ErrHbdFn| -> String {
            let mut rnd = ACMRandom::new();
            let mut coeff = Aligned32([0i32; 1024]);
            let mut dq = Aligned32([0i32; 1024]);
            let mut h = Sha256::new();
            for &bd in &[8, 10, 12] {
                let limit = 1 << (bd + 7);
                for &bs in &[16isize, 64, 256, 1024] {
                    for i in 0..bs as usize {
                        let sign = if rnd.pseudo_uniform(2) != 0 { 1 } else { -1 };
                        coeff.0[i] = sign * rnd.pseudo_uniform(limit);
                        dq.0[i] = sign * rnd.pseudo_uniform(limit);
                    }
                    let mut ssz = 0i64;
                    // SAFETY: 32-byte aligned buffers hold 1024 >= bs elements.
                    let err = unsafe { func(coeff.0.as_ptr(), dq.0.as_ptr(), bs, &mut ssz, bd) };
                    h.update_i64_val(err);
                    h.update_i64_val(ssz);
                }
            }
            h.finalize_hex()
        };
        let s = eval_hbd(av1_highbd_block_error_c);
        let mut simd = Vec::new();
        #[cfg(target_arch = "aarch64")]
        simd.push(("neon", eval_hbd(av1_highbd_block_error_neon)));
        #[cfg(target_arch = "x86_64")]
        if std::is_x86_feature_detected!("avx2") {
            simd.push(("avx2", eval_hbd(av1_highbd_block_error_avx2)));
        }
        rec.record_exact("error_block/highbd_block_error", s, &simd);
    }

    // 4. Horizontal/vertical correlation (`av1_get_horver_correlation_full`)
    {
        type HorverFn = unsafe extern "C-unwind" fn(*const i16, i32, i32, i32, *mut f32, *mut f32);
        let eval = |func: HorverFn| -> String {
            let mut rnd = ACMRandom::new();
            let mut data = vec![0i16; 64 * 64];
            let mut h = Sha256::new();
            for &(w, bh) in &[(4, 4), (8, 16), (16, 16), (32, 16), (64, 64)] {
                for extreme in [false, true] {
                    for v in data.iter_mut() {
                        *v = if extreme {
                            4095
                        } else {
                            ((rnd.rand16() as i32 % (1 << 12)) - (1 << 11)) as i16
                        };
                    }
                    let (mut hc, mut vc) = (0.0f32, 0.0f32);
                    // SAFETY: 64x64 buffer at stride 64.
                    unsafe { func(data.as_ptr(), 64, w, bh, &mut hc, &mut vc) };
                    h.update_f32_le(&[hc, vc]);
                }
            }
            h.finalize_hex()
        };
        let scalar = eval(av1_get_horver_correlation_full_c);
        let mut simd = Vec::new();
        #[cfg(target_arch = "aarch64")]
        simd.push(("neon", eval(av1_get_horver_correlation_full_neon)));
        #[cfg(target_arch = "x86_64")]
        {
            if std::is_x86_feature_detected!("sse4.1") {
                simd.push(("sse4.1", eval(av1_get_horver_correlation_full_sse4_1)));
            }
            if std::is_x86_feature_detected!("avx2") {
                simd.push(("avx2", eval(av1_get_horver_correlation_full_avx2)));
            }
        }
        rec.record_exact("rdopt/horver_correlation_full", scalar, &simd);
    }

    // 5. EncodeTxb (`av1_txb_init_levels` & `av1_get_nz_map_contexts`)
    {
        type InitLevelsFn = unsafe extern "C-unwind" fn(*const i32, i32, i32, *mut u8);
        const TX_PAD_2D: usize = (32 + 4) * (32 + 4) + 16;
        let eval_init = |func: InitLevelsFn| -> String {
            let mut rnd = ACMRandom::new();
            let mut coeff = vec![0i32; 32 * 32];
            let mut levels = vec![0u8; TX_PAD_2D];
            let mut h = Sha256::new();
            for &(w, bh) in &[(4, 4), (8, 8), (16, 8), (16, 16), (32, 32)] {
                for v in coeff[..(w * bh) as usize].iter_mut() {
                    *v = rnd.pseudo_uniform(511) - 255;
                }
                levels.fill(0);
                // SAFETY: coeff covers w*bh; levels covers (w+4)*(bh+4)+16.
                unsafe { func(coeff.as_ptr(), w, bh, levels.as_mut_ptr()) };
                let out_len = ((w + 4) * (bh + 4)) as usize;
                h.update(&levels[..out_len]);
            }
            h.finalize_hex()
        };
        let scalar = eval_init(av1_txb_init_levels_c);
        let mut simd = Vec::new();
        #[cfg(target_arch = "aarch64")]
        simd.push(("neon", eval_init(av1_txb_init_levels_neon)));
        #[cfg(target_arch = "x86_64")]
        {
            if std::is_x86_feature_detected!("sse4.1") {
                simd.push(("sse4.1", eval_init(av1_txb_init_levels_sse4_1)));
            }
            if std::is_x86_feature_detected!("avx2") {
                simd.push(("avx2", eval_init(av1_txb_init_levels_avx2)));
            }
        }
        rec.record_exact("encodetxb/txb_init_levels", scalar, &simd);

        type NzCtxFn = unsafe extern "C-unwind" fn(*const u8, *const i16, i32, u8, u8, *mut i8);
        const TX_HIGH_LOG2: [i32; 19] = [2, 3, 4, 5, 6, 3, 2, 4, 3, 5, 4, 6, 5, 4, 2, 5, 3, 6, 4];
        const TX_WIDE: [i32; 19] = [
            4, 8, 16, 32, 64, 4, 8, 8, 16, 16, 32, 32, 64, 4, 16, 8, 32, 16, 64,
        ];
        const TX_HIGH: [i32; 19] = [
            4, 8, 16, 32, 64, 8, 4, 16, 8, 32, 16, 64, 32, 16, 4, 32, 8, 64, 16,
        ];
        const TX_TYPE_CLASS: [u8; 16] = [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 2, 1, 2, 1, 2, 1];
        let eval_nz = |func: NzCtxFn| -> String {
            let mut rnd = ACMRandom::new();
            let mut levels = vec![0u8; TX_PAD_2D];
            let mut ctx = Aligned32([0i8; 64 * 64]);
            let mut h = Sha256::new();
            for &tx_size in &[0usize, 1, 2, 3, 5, 7] {
                let bhl = TX_HIGH_LOG2[tx_size];
                let max_eob = TX_WIDE[tx_size] * TX_HIGH[tx_size];
                for &tx_type in &[0usize, 10, 11] {
                    // SAFETY: av1_scan_orders is an immutable static scan table.
                    let scan = unsafe { av1_scan_orders[tx_size][tx_type].scan };
                    let tx_class = TX_TYPE_CLASS[tx_type];
                    for &eob in &[1, (max_eob / 2).max(1), max_eob] {
                        levels.fill(0);
                        ctx.0.fill(0);
                        for c in 0..eob as usize {
                            // SAFETY: scan has at least max_eob entries.
                            let pos = unsafe { *scan.add(c) } as i32;
                            let padded = (pos + ((pos >> bhl) << 2)) as usize;
                            levels[padded] = rnd.rand8() % 6;
                        }
                        // SAFETY: levels/ctx cover the padded transform block.
                        unsafe {
                            func(
                                levels.as_ptr(),
                                scan,
                                eob,
                                tx_size as u8,
                                tx_class,
                                ctx.0.as_mut_ptr(),
                            );
                        }
                        // Only scan[0..eob] positions are defined by the contract.
                        for c in 0..eob as usize {
                            // SAFETY: scan has at least eob entries.
                            let pos = unsafe { *scan.add(c) } as usize;
                            h.update_i8(&[ctx.0[pos]]);
                        }
                    }
                }
            }
            h.finalize_hex()
        };
        let scalar = eval_nz(av1_get_nz_map_contexts_c);
        let mut simd = Vec::new();
        #[cfg(target_arch = "aarch64")]
        simd.push(("neon", eval_nz(av1_get_nz_map_contexts_neon)));
        #[cfg(target_arch = "x86_64")]
        if std::is_x86_feature_detected!("sse2") {
            simd.push(("sse2", eval_nz(av1_get_nz_map_contexts_sse2)));
        }
        rec.record_exact("encodetxb/get_nz_map_contexts", scalar, &simd);
    }
}

pub(crate) fn run(rec: &mut GoldenRecorder) {
    run_mse_16bit_and_var_sse_sum(rec);
    run_block_variance_and_mse(rec);
    run_sum_squares_and_sse(rec);
    run_subtract_hadamard_error_horver_encodetxb(rec);
}
