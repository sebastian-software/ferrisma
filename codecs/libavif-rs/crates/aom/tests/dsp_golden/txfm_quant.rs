//! Per-function golden cases for forward transforms, inverse transforms,
//! FWHT4x4, and quantization DSP roles (scalar `_c` and active SIMD variants).

use aom::av1__common__idct::TxfmParam;
use aom::av1__common__scan::av1_scan_orders;
use aom::av1__encoder__av1_quantize::{aom_bit_depth_t, Dequants, QUANTS};
#[cfg(target_arch = "aarch64")]
use aom::simd::{
    aom_dsp__arm__highbd_quantize_neon::{
        aom_highbd_quantize_b_32x32_adaptive_neon, aom_highbd_quantize_b_32x32_neon,
        aom_highbd_quantize_b_64x64_adaptive_neon, aom_highbd_quantize_b_64x64_neon,
        aom_highbd_quantize_b_adaptive_neon, aom_highbd_quantize_b_neon,
    },
    av1__common__arm__av1_inv_txfm_neon::av1_inv_txfm_add_neon,
    av1__common__arm__highbd_inv_txfm_neon::av1_highbd_inv_txfm_add_neon,
    av1__encoder__arm__av1_fwd_txfm2d_neon::av1_lowbd_fwd_txfm_neon,
    av1__encoder__arm__av1_highbd_quantize_neon::av1_highbd_quantize_fp_neon,
    av1__encoder__arm__highbd_fwd_txfm_neon::{
        av1_fwd_txfm2d_16x16_neon, av1_fwd_txfm2d_16x8_neon, av1_fwd_txfm2d_32x32_neon,
        av1_fwd_txfm2d_4x4_neon, av1_fwd_txfm2d_64x64_neon, av1_fwd_txfm2d_8x16_neon,
        av1_fwd_txfm2d_8x8_neon,
    },
    av1__encoder__arm__hybrid_fwd_txfm_neon::av1_fwht4x4_neon,
    av1__encoder__arm__quantize_neon::{
        aom_quantize_b_32x32_neon, aom_quantize_b_64x64_neon, aom_quantize_b_neon,
        av1_quantize_fp_32x32_neon, av1_quantize_fp_64x64_neon, av1_quantize_fp_neon,
        av1_quantize_lp_neon,
    },
};
#[cfg(target_arch = "x86_64")]
use aom::simd::{
    aom_dsp__x86__highbd_adaptive_quantize_avx2::{
        aom_highbd_quantize_b_32x32_adaptive_avx2, aom_highbd_quantize_b_adaptive_avx2,
    },
    aom_dsp__x86__highbd_adaptive_quantize_sse2::aom_highbd_quantize_b_64x64_adaptive_sse2,
    aom_dsp__x86__highbd_quantize_intrin_avx2::{
        aom_highbd_quantize_b_32x32_avx2, aom_highbd_quantize_b_64x64_avx2,
        aom_highbd_quantize_b_avx2,
    },
    aom_dsp__x86__quantize_avx2::{
        aom_quantize_b_32x32_avx2, aom_quantize_b_64x64_avx2, aom_quantize_b_avx2,
    },
    aom_dsp__x86__quantize_sse2::aom_quantize_b_sse2,
    aom_dsp__x86__quantize_ssse3::aom_quantize_b_64x64_ssse3,
    av1__common__x86__av1_inv_txfm_avx2::av1_inv_txfm_add_avx2,
    av1__common__x86__av1_inv_txfm_ssse3::av1_inv_txfm_add_ssse3,
    av1__common__x86__highbd_inv_txfm_avx2::av1_highbd_inv_txfm_add_avx2,
    av1__common__x86__highbd_inv_txfm_sse4::av1_highbd_inv_txfm_add_sse4_1,
    av1__encoder__x86__av1_fwd_txfm2d_avx2::av1_lowbd_fwd_txfm_avx2,
    av1__encoder__x86__av1_fwd_txfm2d_sse4::{
        av1_fwd_txfm2d_32x32_sse4_1, av1_fwd_txfm2d_64x64_sse4_1, av1_lowbd_fwd_txfm_sse4_1,
    },
    av1__encoder__x86__av1_highbd_quantize_avx2::av1_highbd_quantize_fp_avx2,
    av1__encoder__x86__av1_highbd_quantize_sse4::av1_highbd_quantize_fp_sse4_1,
    av1__encoder__x86__av1_quantize_avx2::{
        av1_quantize_fp_32x32_avx2, av1_quantize_fp_64x64_avx2, av1_quantize_fp_avx2,
        av1_quantize_lp_avx2,
    },
    av1__encoder__x86__av1_quantize_sse2::{av1_quantize_fp_sse2, av1_quantize_lp_sse2},
    av1__encoder__x86__highbd_fwd_txfm_avx2::{
        av1_fwd_txfm2d_16x16_avx2, av1_fwd_txfm2d_16x8_avx2, av1_fwd_txfm2d_32x32_avx2,
        av1_fwd_txfm2d_64x64_avx2, av1_fwd_txfm2d_8x16_avx2, av1_fwd_txfm2d_8x8_avx2,
    },
    av1__encoder__x86__highbd_fwd_txfm_sse4::{
        av1_fwd_txfm2d_16x16_sse4_1, av1_fwd_txfm2d_16x8_sse4_1, av1_fwd_txfm2d_4x4_sse4_1,
        av1_fwd_txfm2d_8x16_sse4_1, av1_fwd_txfm2d_8x8_sse4_1, av1_fwht4x4_sse4_1,
    },
};

use super::acm_random::ACMRandom;
use super::{to_byteptr_mut, Aligned32, GoldenRecorder, Sha256};

extern "C-unwind" {
    #[allow(improper_ctypes)]
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_build_quantizer")]
    fn av1_build_quantizer(
        bit_depth: aom_bit_depth_t,
        y_dc_delta_q: i32,
        u_dc_delta_q: i32,
        u_ac_delta_q: i32,
        v_dc_delta_q: i32,
        v_ac_delta_q: i32,
        quants: *mut QUANTS,
        deq: *mut Dequants,
        sharpness: i32,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_fwht4x4_c")]
    fn av1_fwht4x4_c(input: *const i16, output: *mut i32, stride: i32);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_fwd_txfm2d_4x4_c")]
    fn av1_fwd_txfm2d_4x4_c(input: *const i16, output: *mut i32, stride: i32, tx_type: u8, bd: i32);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_fwd_txfm2d_8x8_c")]
    fn av1_fwd_txfm2d_8x8_c(input: *const i16, output: *mut i32, stride: i32, tx_type: u8, bd: i32);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_fwd_txfm2d_16x16_c")]
    fn av1_fwd_txfm2d_16x16_c(
        input: *const i16,
        output: *mut i32,
        stride: i32,
        tx_type: u8,
        bd: i32,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_fwd_txfm2d_32x32_c")]
    fn av1_fwd_txfm2d_32x32_c(
        input: *const i16,
        output: *mut i32,
        stride: i32,
        tx_type: u8,
        bd: i32,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_fwd_txfm2d_64x64_c")]
    fn av1_fwd_txfm2d_64x64_c(
        input: *const i16,
        output: *mut i32,
        stride: i32,
        tx_type: u8,
        bd: i32,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_fwd_txfm2d_8x16_c")]
    fn av1_fwd_txfm2d_8x16_c(
        input: *const i16,
        output: *mut i32,
        stride: i32,
        tx_type: u8,
        bd: i32,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_fwd_txfm2d_16x8_c")]
    fn av1_fwd_txfm2d_16x8_c(
        input: *const i16,
        output: *mut i32,
        stride: i32,
        tx_type: u8,
        bd: i32,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_inv_txfm_add_c")]
    fn av1_inv_txfm_add_c(dqcoeff: *const i32, dst: *mut u8, stride: i32, param: *const TxfmParam);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_highbd_inv_txfm_add_c")]
    fn av1_highbd_inv_txfm_add_c(
        input: *const i32,
        dest: *mut u8,
        stride: i32,
        param: *const TxfmParam,
    );

    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_quantize_b_c")]
    fn aom_quantize_b_c(
        coeff_ptr: *const i32,
        n_coeffs: isize,
        zbin_ptr: *const i16,
        round_ptr: *const i16,
        quant_ptr: *const i16,
        quant_shift_ptr: *const i16,
        qcoeff_ptr: *mut i32,
        dqcoeff_ptr: *mut i32,
        dequant_ptr: *const i16,
        eob_ptr: *mut u16,
        scan: *const i16,
        iscan: *const i16,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_quantize_b_32x32_c")]
    fn aom_quantize_b_32x32_c(
        coeff_ptr: *const i32,
        n_coeffs: isize,
        zbin_ptr: *const i16,
        round_ptr: *const i16,
        quant_ptr: *const i16,
        quant_shift_ptr: *const i16,
        qcoeff_ptr: *mut i32,
        dqcoeff_ptr: *mut i32,
        dequant_ptr: *const i16,
        eob_ptr: *mut u16,
        scan: *const i16,
        iscan: *const i16,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_quantize_b_64x64_c")]
    fn aom_quantize_b_64x64_c(
        coeff_ptr: *const i32,
        n_coeffs: isize,
        zbin_ptr: *const i16,
        round_ptr: *const i16,
        quant_ptr: *const i16,
        quant_shift_ptr: *const i16,
        qcoeff_ptr: *mut i32,
        dqcoeff_ptr: *mut i32,
        dequant_ptr: *const i16,
        eob_ptr: *mut u16,
        scan: *const i16,
        iscan: *const i16,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_quantize_fp_c")]
    fn av1_quantize_fp_c(
        coeff_ptr: *const i32,
        n_coeffs: isize,
        zbin_ptr: *const i16,
        round_ptr: *const i16,
        quant_ptr: *const i16,
        quant_shift_ptr: *const i16,
        qcoeff_ptr: *mut i32,
        dqcoeff_ptr: *mut i32,
        dequant_ptr: *const i16,
        eob_ptr: *mut u16,
        scan: *const i16,
        iscan: *const i16,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_quantize_fp_32x32_c")]
    fn av1_quantize_fp_32x32_c(
        coeff_ptr: *const i32,
        n_coeffs: isize,
        zbin_ptr: *const i16,
        round_ptr: *const i16,
        quant_ptr: *const i16,
        quant_shift_ptr: *const i16,
        qcoeff_ptr: *mut i32,
        dqcoeff_ptr: *mut i32,
        dequant_ptr: *const i16,
        eob_ptr: *mut u16,
        scan: *const i16,
        iscan: *const i16,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_quantize_fp_64x64_c")]
    fn av1_quantize_fp_64x64_c(
        coeff_ptr: *const i32,
        n_coeffs: isize,
        zbin_ptr: *const i16,
        round_ptr: *const i16,
        quant_ptr: *const i16,
        quant_shift_ptr: *const i16,
        qcoeff_ptr: *mut i32,
        dqcoeff_ptr: *mut i32,
        dequant_ptr: *const i16,
        eob_ptr: *mut u16,
        scan: *const i16,
        iscan: *const i16,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_quantize_lp_c")]
    fn av1_quantize_lp_c(
        coeff_ptr: *const i16,
        n_coeffs: isize,
        round_ptr: *const i16,
        quant_ptr: *const i16,
        qcoeff_ptr: *mut i16,
        dqcoeff_ptr: *mut i16,
        dequant_ptr: *const i16,
        eob_ptr: *mut u16,
        scan: *const i16,
        iscan: *const i16,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_highbd_quantize_b_c")]
    fn aom_highbd_quantize_b_c(
        coeff_ptr: *const i32,
        n_coeffs: isize,
        zbin_ptr: *const i16,
        round_ptr: *const i16,
        quant_ptr: *const i16,
        quant_shift_ptr: *const i16,
        qcoeff_ptr: *mut i32,
        dqcoeff_ptr: *mut i32,
        dequant_ptr: *const i16,
        eob_ptr: *mut u16,
        scan: *const i16,
        iscan: *const i16,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_highbd_quantize_b_32x32_c")]
    fn aom_highbd_quantize_b_32x32_c(
        coeff_ptr: *const i32,
        n_coeffs: isize,
        zbin_ptr: *const i16,
        round_ptr: *const i16,
        quant_ptr: *const i16,
        quant_shift_ptr: *const i16,
        qcoeff_ptr: *mut i32,
        dqcoeff_ptr: *mut i32,
        dequant_ptr: *const i16,
        eob_ptr: *mut u16,
        scan: *const i16,
        iscan: *const i16,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_highbd_quantize_b_64x64_c")]
    fn aom_highbd_quantize_b_64x64_c(
        coeff_ptr: *const i32,
        n_coeffs: isize,
        zbin_ptr: *const i16,
        round_ptr: *const i16,
        quant_ptr: *const i16,
        quant_shift_ptr: *const i16,
        qcoeff_ptr: *mut i32,
        dqcoeff_ptr: *mut i32,
        dequant_ptr: *const i16,
        eob_ptr: *mut u16,
        scan: *const i16,
        iscan: *const i16,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_highbd_quantize_b_adaptive_c")]
    fn aom_highbd_quantize_b_adaptive_c(
        coeff_ptr: *const i32,
        n_coeffs: isize,
        zbin_ptr: *const i16,
        round_ptr: *const i16,
        quant_ptr: *const i16,
        quant_shift_ptr: *const i16,
        qcoeff_ptr: *mut i32,
        dqcoeff_ptr: *mut i32,
        dequant_ptr: *const i16,
        eob_ptr: *mut u16,
        scan: *const i16,
        iscan: *const i16,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_highbd_quantize_b_32x32_adaptive_c")]
    fn aom_highbd_quantize_b_32x32_adaptive_c(
        coeff_ptr: *const i32,
        n_coeffs: isize,
        zbin_ptr: *const i16,
        round_ptr: *const i16,
        quant_ptr: *const i16,
        quant_shift_ptr: *const i16,
        qcoeff_ptr: *mut i32,
        dqcoeff_ptr: *mut i32,
        dequant_ptr: *const i16,
        eob_ptr: *mut u16,
        scan: *const i16,
        iscan: *const i16,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_highbd_quantize_b_64x64_adaptive_c")]
    fn aom_highbd_quantize_b_64x64_adaptive_c(
        coeff_ptr: *const i32,
        n_coeffs: isize,
        zbin_ptr: *const i16,
        round_ptr: *const i16,
        quant_ptr: *const i16,
        quant_shift_ptr: *const i16,
        qcoeff_ptr: *mut i32,
        dqcoeff_ptr: *mut i32,
        dequant_ptr: *const i16,
        eob_ptr: *mut u16,
        scan: *const i16,
        iscan: *const i16,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_highbd_quantize_fp_c")]
    fn av1_highbd_quantize_fp_c(
        coeff_ptr: *const i32,
        n_coeffs: isize,
        zbin_ptr: *const i16,
        round_ptr: *const i16,
        quant_ptr: *const i16,
        quant_shift_ptr: *const i16,
        qcoeff_ptr: *mut i32,
        dqcoeff_ptr: *mut i32,
        dequant_ptr: *const i16,
        eob_ptr: *mut u16,
        scan: *const i16,
        iscan: *const i16,
        log_scale: i32,
    );
}

const TX_4X4: u8 = 0;
const TX_8X8: u8 = 1;
const TX_16X16: u8 = 2;
const TX_32X32: u8 = 3;
const TX_64X64: u8 = 4;
const TX_8X16: u8 = 7;
const TX_16X8: u8 = 8;
const EXT_TX_SET_ALL16: u8 = 5;

fn run_fwht4x4(rec: &mut GoldenRecorder) {
    type FwhtFn = unsafe extern "C-unwind" fn(*const i16, *mut i32, i32);
    let eval = |func: FwhtFn| -> String {
        let mut h = Sha256::new();
        for &bd in &[8, 10, 12] {
            let mask = (1i32 << bd) - 1;
            let mut rnd = ACMRandom::new();
            let stride = 96usize;
            let mut input = vec![0i16; stride * 4];
            let mut out = [0i32; 16];
            for iter in 0..20 {
                for r in 0..4 {
                    for c in 0..4 {
                        input[r * stride + c] = if iter == 0 {
                            mask as i16
                        } else if iter == 1 {
                            -mask as i16
                        } else {
                            let a = rnd.rand16() as i32 & mask;
                            let b = rnd.rand16() as i32 & mask;
                            (a - b) as i16
                        };
                    }
                }
                out.fill(0);
                // SAFETY: input holds 4 rows at stride 96; out holds 16 coeffs.
                unsafe { func(input.as_ptr(), out.as_mut_ptr(), stride as i32) };
                h.update_i32_le(&out);
            }
        }
        h.finalize_hex()
    };
    let s = eval(av1_fwht4x4_c);
    let mut simd = Vec::new();
    #[cfg(target_arch = "aarch64")]
    simd.push(("neon", eval(av1_fwht4x4_neon)));
    #[cfg(target_arch = "x86_64")]
    if std::is_x86_feature_detected!("sse4.1") {
        simd.push(("sse4.1", eval(av1_fwht4x4_sse4_1)));
    }
    rec.record_exact("txfm/fwht4x4", s, &simd);
}

fn run_fwd_txfm(rec: &mut GoldenRecorder) {
    type Fwd2dFn = unsafe extern "C-unwind" fn(*const i16, *mut i32, i32, u8, i32);
    type LowbdFwdFn = unsafe extern "C-unwind" fn(*const i16, *mut i32, i32, *mut TxfmParam);

    // Lowbd forward transform (`av1_lowbd_fwd_txfm` vs `av1_fwd_txfm2d_*_c`)
    {
        let configs: [(u8, i32, i32, &[u8], Fwd2dFn); 6] = [
            (TX_4X4, 4, 4, &[0, 1, 3, 9, 10, 11], av1_fwd_txfm2d_4x4_c),
            (TX_8X8, 8, 8, &[0, 1, 3, 9, 10, 11], av1_fwd_txfm2d_8x8_c),
            (TX_16X16, 16, 16, &[0, 1, 3, 9, 10, 11], av1_fwd_txfm2d_16x16_c),
            (TX_32X32, 32, 32, &[0, 9], av1_fwd_txfm2d_32x32_c),
            (TX_64X64, 64, 64, &[0], av1_fwd_txfm2d_64x64_c),
            (TX_8X16, 8, 16, &[0, 1, 9, 10], av1_fwd_txfm2d_8x16_c),
        ];

        let eval = |simd_fn: Option<LowbdFwdFn>| -> String {
            let mut input = Box::new(Aligned32([0i16; 64 * 64]));
            let mut output = Box::new(Aligned32([0i32; 64 * 64]));
            let mut h = Sha256::new();
            // SAFETY: TxfmParam is a plain C struct.
            let mut param: TxfmParam = unsafe { core::mem::zeroed() };
            for &(tx_size, cols, rows, types, c_fn) in &configs {
                for &tx_type in types {
                    let mut rnd = ACMRandom::new();
                    for cnt in 0..6 {
                        for r in 0..rows {
                            for c in 0..cols {
                                input.0[(r * 64 + c) as usize] = if cnt == 0 {
                                    255
                                } else {
                                    (rnd.rand16() as i32 % 256) as i16
                                };
                            }
                        }
                        output.0.fill(0);
                        // SAFETY: 64x64 aligned buffers at stride 64.
                        unsafe {
                            if let Some(f) = simd_fn {
                                param.tx_type = tx_type;
                                param.tx_size = tx_size;
                                param.tx_set_type = EXT_TX_SET_ALL16 as _;
                                param.bd = 8;
                                f(input.0.as_ptr(), output.0.as_mut_ptr(), 64, &mut param);
                            } else {
                                c_fn(input.0.as_ptr(), output.0.as_mut_ptr(), 64, tx_type, 8);
                            }
                        }
                        let check_cols = 32.min(cols);
                        let check_rows = 32.min(rows * cols / check_cols);
                        h.update_i32_le(&output.0[..(check_cols * check_rows) as usize]);
                    }
                }
            }
            h.finalize_hex()
        };

        let scalar = eval(None);
        let mut simd = Vec::new();
        #[cfg(target_arch = "aarch64")]
        simd.push(("neon", eval(Some(av1_lowbd_fwd_txfm_neon))));
        #[cfg(target_arch = "x86_64")]
        {
            if std::is_x86_feature_detected!("sse4.1") {
                simd.push(("sse4.1", eval(Some(av1_lowbd_fwd_txfm_sse4_1))));
            }
            if std::is_x86_feature_detected!("avx2") {
                simd.push(("avx2", eval(Some(av1_lowbd_fwd_txfm_avx2))));
            }
        }
        rec.record_exact("txfm/lowbd_fwd_txfm2d", scalar, &simd);
    }

    // Highbd forward 2D transforms
    let eval_hbd_fwd = |func: Fwd2dFn, cols: i32, rows: i32, types: &[u8]| -> String {
        let mut input = Box::new(Aligned32([0i16; 64 * 64]));
        let mut output = Box::new(Aligned32([0i32; 64 * 64]));
        let mut h = Sha256::new();
        for &bd in &[10, 12] {
            let max_val = (1i32 << bd) - 1;
            for &tx_type in types {
                let mut rnd = ACMRandom::new();
                for cnt in 0..4 {
                    for r in 0..rows {
                        for c in 0..cols {
                            input.0[(r * 64 + c) as usize] = if cnt == 0 {
                                max_val as i16
                            } else {
                                (rnd.rand16() as i32 & max_val) as i16
                            };
                        }
                    }
                    output.0.fill(0);
                    // SAFETY: 64x64 aligned buffers at stride 64.
                    unsafe { func(input.0.as_ptr(), output.0.as_mut_ptr(), 64, tx_type, bd) };
                    let check_cols = 32.min(cols);
                    let check_rows = 32.min(rows * cols / check_cols);
                    h.update_i32_le(&output.0[..(check_cols * check_rows) as usize]);
                }
            }
        }
        h.finalize_hex()
    };

    {
        let s = eval_hbd_fwd(av1_fwd_txfm2d_4x4_c, 4, 4, &[0, 1, 3, 9, 10, 11]);
        let mut simd = Vec::new();
        #[cfg(target_arch = "aarch64")]
        simd.push(("neon", eval_hbd_fwd(av1_fwd_txfm2d_4x4_neon, 4, 4, &[0, 1, 3, 9, 10, 11])));
        #[cfg(target_arch = "x86_64")]
        if std::is_x86_feature_detected!("sse4.1") {
            simd.push((
                "sse4.1",
                eval_hbd_fwd(av1_fwd_txfm2d_4x4_sse4_1, 4, 4, &[0, 1, 3, 9, 10, 11]),
            ));
        }
        rec.record_exact("txfm/highbd_fwd_txfm2d_4x4", s, &simd);
    }
    {
        let s = eval_hbd_fwd(av1_fwd_txfm2d_8x8_c, 8, 8, &[0, 1, 3, 9, 10, 11]);
        let mut simd = Vec::new();
        #[cfg(target_arch = "aarch64")]
        simd.push(("neon", eval_hbd_fwd(av1_fwd_txfm2d_8x8_neon, 8, 8, &[0, 1, 3, 9, 10, 11])));
        #[cfg(target_arch = "x86_64")]
        {
            if std::is_x86_feature_detected!("sse4.1") {
                simd.push((
                    "sse4.1",
                    eval_hbd_fwd(av1_fwd_txfm2d_8x8_sse4_1, 8, 8, &[0, 1, 3, 9, 10, 11]),
                ));
            }
            if std::is_x86_feature_detected!("avx2") {
                simd.push((
                    "avx2",
                    eval_hbd_fwd(av1_fwd_txfm2d_8x8_avx2, 8, 8, &[0, 1, 3, 9, 10, 11]),
                ));
            }
        }
        rec.record_exact("txfm/highbd_fwd_txfm2d_8x8", s, &simd);
    }
    {
        let s = eval_hbd_fwd(av1_fwd_txfm2d_16x16_c, 16, 16, &[0, 1, 3, 9, 10]);
        let mut simd = Vec::new();
        #[cfg(target_arch = "aarch64")]
        simd.push(("neon", eval_hbd_fwd(av1_fwd_txfm2d_16x16_neon, 16, 16, &[0, 1, 3, 9, 10])));
        #[cfg(target_arch = "x86_64")]
        {
            if std::is_x86_feature_detected!("sse4.1") {
                simd.push((
                    "sse4.1",
                    eval_hbd_fwd(av1_fwd_txfm2d_16x16_sse4_1, 16, 16, &[0, 1, 3, 9, 10]),
                ));
            }
            if std::is_x86_feature_detected!("avx2") {
                simd.push((
                    "avx2",
                    eval_hbd_fwd(av1_fwd_txfm2d_16x16_avx2, 16, 16, &[0, 1, 3, 9, 10]),
                ));
            }
        }
        rec.record_exact("txfm/highbd_fwd_txfm2d_16x16", s, &simd);
    }
    {
        let s = eval_hbd_fwd(av1_fwd_txfm2d_8x16_c, 8, 16, &[0, 1, 9, 10]);
        let mut simd = Vec::new();
        #[cfg(target_arch = "aarch64")]
        simd.push(("neon", eval_hbd_fwd(av1_fwd_txfm2d_8x16_neon, 8, 16, &[0, 1, 9, 10])));
        #[cfg(target_arch = "x86_64")]
        {
            if std::is_x86_feature_detected!("sse4.1") {
                simd.push((
                    "sse4.1",
                    eval_hbd_fwd(av1_fwd_txfm2d_8x16_sse4_1, 8, 16, &[0, 1, 9, 10]),
                ));
            }
            if std::is_x86_feature_detected!("avx2") {
                simd.push((
                    "avx2",
                    eval_hbd_fwd(av1_fwd_txfm2d_8x16_avx2, 8, 16, &[0, 1, 9, 10]),
                ));
            }
        }
        rec.record_exact("txfm/highbd_fwd_txfm2d_8x16", s, &simd);
    }
    {
        let s = eval_hbd_fwd(av1_fwd_txfm2d_16x8_c, 16, 8, &[0, 1, 9, 11]);
        let mut simd = Vec::new();
        #[cfg(target_arch = "aarch64")]
        simd.push(("neon", eval_hbd_fwd(av1_fwd_txfm2d_16x8_neon, 16, 8, &[0, 1, 9, 11])));
        #[cfg(target_arch = "x86_64")]
        {
            if std::is_x86_feature_detected!("sse4.1") {
                simd.push((
                    "sse4.1",
                    eval_hbd_fwd(av1_fwd_txfm2d_16x8_sse4_1, 16, 8, &[0, 1, 9, 11]),
                ));
            }
            if std::is_x86_feature_detected!("avx2") {
                simd.push((
                    "avx2",
                    eval_hbd_fwd(av1_fwd_txfm2d_16x8_avx2, 16, 8, &[0, 1, 9, 11]),
                ));
            }
        }
        rec.record_exact("txfm/highbd_fwd_txfm2d_16x8", s, &simd);
    }
    {
        let s = eval_hbd_fwd(av1_fwd_txfm2d_32x32_c, 32, 32, &[0, 9]);
        let mut simd = Vec::new();
        #[cfg(target_arch = "aarch64")]
        simd.push(("neon", eval_hbd_fwd(av1_fwd_txfm2d_32x32_neon, 32, 32, &[0, 9])));
        #[cfg(target_arch = "x86_64")]
        {
            if std::is_x86_feature_detected!("sse4.1") {
                simd.push((
                    "sse4.1",
                    eval_hbd_fwd(av1_fwd_txfm2d_32x32_sse4_1, 32, 32, &[0, 9]),
                ));
            }
            if std::is_x86_feature_detected!("avx2") {
                simd.push(("avx2", eval_hbd_fwd(av1_fwd_txfm2d_32x32_avx2, 32, 32, &[0, 9])));
            }
        }
        rec.record_exact("txfm/highbd_fwd_txfm2d_32x32", s, &simd);
    }
    {
        let s = eval_hbd_fwd(av1_fwd_txfm2d_64x64_c, 64, 64, &[0]);
        let mut simd = Vec::new();
        #[cfg(target_arch = "aarch64")]
        simd.push(("neon", eval_hbd_fwd(av1_fwd_txfm2d_64x64_neon, 64, 64, &[0])));
        #[cfg(target_arch = "x86_64")]
        {
            if std::is_x86_feature_detected!("sse4.1") {
                simd.push(("sse4.1", eval_hbd_fwd(av1_fwd_txfm2d_64x64_sse4_1, 64, 64, &[0])));
            }
            if std::is_x86_feature_detected!("avx2") {
                simd.push(("avx2", eval_hbd_fwd(av1_fwd_txfm2d_64x64_avx2, 64, 64, &[0])));
            }
        }
        rec.record_exact("txfm/highbd_fwd_txfm2d_64x64", s, &simd);
    }
}

fn run_inv_txfm(rec: &mut GoldenRecorder) {
    type InvFn = unsafe extern "C-unwind" fn(*const i32, *mut u8, i32, *const TxfmParam);
    type Fwd2dFn = unsafe extern "C-unwind" fn(*const i16, *mut i32, i32, u8, i32);

    let configs: [(u8, i32, i32, &[u8], Fwd2dFn); 6] = [
        (TX_4X4, 4, 4, &[0, 1, 3, 9, 10, 11], av1_fwd_txfm2d_4x4_c),
        (TX_8X8, 8, 8, &[0, 1, 3, 9, 10, 11], av1_fwd_txfm2d_8x8_c),
        (TX_16X16, 16, 16, &[0, 1, 9, 10], av1_fwd_txfm2d_16x16_c),
        (TX_32X32, 32, 32, &[0, 9], av1_fwd_txfm2d_32x32_c),
        (TX_64X64, 64, 64, &[0], av1_fwd_txfm2d_64x64_c),
        (TX_16X8, 16, 8, &[0, 1, 9, 11], av1_fwd_txfm2d_16x8_c),
    ];

    // Lowbd inverse transform (`av1_inv_txfm_add`)
    {
        let eval = |func: InvFn| -> String {
            let mut diff = Box::new(Aligned32([0i16; 64 * 64]));
            let mut coeff = Box::new(Aligned32([0i32; 64 * 64]));
            let mut dst = Box::new(Aligned32([0u8; 64 * 64]));
            let mut h = Sha256::new();
            // SAFETY: TxfmParam is a plain C struct.
            let mut param: TxfmParam = unsafe { core::mem::zeroed() };
            for &(tx_size, cols, rows, types, fwd) in &configs {
                let n_coeffs = (cols * rows).min(1024) as usize;
                for &tx_type in types {
                    let mut rnd = ACMRandom::new();
                    for r in 0..rows {
                        for c in 0..cols {
                            let a = rnd.rand8() as i16;
                            let b = rnd.rand8() as i16;
                            diff.0[(r * 64 + c) as usize] = a - b;
                        }
                    }
                    coeff.0.fill(0);
                    // SAFETY: 64x64 aligned buffers at stride 64.
                    unsafe { fwd(diff.0.as_ptr(), coeff.0.as_mut_ptr(), 64, tx_type, 8) };
                    // SAFETY: av1_scan_orders is an immutable static scan table.
                    let scan = unsafe { av1_scan_orders[tx_size as usize][tx_type as usize].scan };
                    for &eob in &[1, (n_coeffs / 3).max(1), n_coeffs] {
                        let mut trunc = Box::new(Aligned32([0i32; 64 * 64]));
                        for i in 0..eob {
                            // SAFETY: scan covers eob <= n_coeffs positions.
                            let pos = unsafe { *scan.add(i) } as usize;
                            trunc.0[pos] = coeff.0[pos];
                        }
                        for v in dst.0.iter_mut() {
                            *v = rnd.rand8();
                        }
                        param.tx_type = tx_type;
                        param.tx_size = tx_size;
                        param.eob = eob as i32;
                        param.lossless = 0;
                        param.bd = 8;
                        param.is_hbd = 0;
                        param.tx_set_type = EXT_TX_SET_ALL16 as _;
                        // SAFETY: aligned 64x64 buffers at stride 64.
                        unsafe { func(trunc.0.as_ptr(), dst.0.as_mut_ptr(), 64, &param) };
                        for r in 0..rows as usize {
                            h.update(&dst.0[r * 64..r * 64 + cols as usize]);
                        }
                    }
                }
            }
            h.finalize_hex()
        };
        let scalar = eval(av1_inv_txfm_add_c);
        let mut simd = Vec::new();
        #[cfg(target_arch = "aarch64")]
        simd.push(("neon", eval(av1_inv_txfm_add_neon)));
        #[cfg(target_arch = "x86_64")]
        {
            if std::is_x86_feature_detected!("ssse3") {
                simd.push(("ssse3", eval(av1_inv_txfm_add_ssse3)));
            }
            if std::is_x86_feature_detected!("avx2") {
                simd.push(("avx2", eval(av1_inv_txfm_add_avx2)));
            }
        }
        rec.record_exact("txfm/lowbd_inv_txfm_add", scalar, &simd);
    }

    // Highbd inverse transform (`av1_highbd_inv_txfm_add`)
    {
        let eval = |func: InvFn| -> String {
            let mut diff = Box::new(Aligned32([0i16; 64 * 64]));
            let mut coeff = Box::new(Aligned32([0i32; 64 * 64]));
            let mut dst = Box::new(Aligned32([0u16; 64 * 64]));
            let mut h = Sha256::new();
            // SAFETY: TxfmParam is a plain C struct.
            let mut param: TxfmParam = unsafe { core::mem::zeroed() };
            for &bd in &[10, 12] {
                let mask = ((1u32 << bd) - 1) as u16;
                for &(tx_size, cols, rows, types, fwd) in &configs {
                    let n_coeffs = (cols * rows).min(1024) as usize;
                    for &tx_type in types {
                        let mut rnd = ACMRandom::new();
                        for r in 0..rows {
                            for c in 0..cols {
                                let a = (rnd.rand16() & mask) as i16;
                                let b = (rnd.rand16() & mask) as i16;
                                diff.0[(r * 64 + c) as usize] = a - b;
                            }
                        }
                        coeff.0.fill(0);
                        // SAFETY: 64x64 aligned buffers at stride 64.
                        unsafe { fwd(diff.0.as_ptr(), coeff.0.as_mut_ptr(), 64, tx_type, bd) };
                        // SAFETY: av1_scan_orders is an immutable static scan table.
                        let scan =
                            unsafe { av1_scan_orders[tx_size as usize][tx_type as usize].scan };
                        for &eob in &[1, (n_coeffs / 3).max(1), n_coeffs] {
                            let mut trunc = Box::new(Aligned32([0i32; 64 * 64]));
                            for i in 0..eob {
                                // SAFETY: scan covers eob <= n_coeffs positions.
                                let pos = unsafe { *scan.add(i) } as usize;
                                trunc.0[pos] = coeff.0[pos];
                            }
                            for v in dst.0.iter_mut() {
                                *v = rnd.rand16() & mask;
                            }
                            param.tx_type = tx_type;
                            param.tx_size = tx_size;
                            param.eob = eob as i32;
                            param.lossless = 0;
                            param.bd = bd;
                            param.is_hbd = 1;
                            param.tx_set_type = EXT_TX_SET_ALL16 as _;
                            // SAFETY: dst uses CONVERT_TO_BYTEPTR over aligned 64x64 u16 buffer.
                            unsafe {
                                func(
                                    trunc.0.as_ptr(),
                                    to_byteptr_mut(dst.0.as_mut_ptr()),
                                    64,
                                    &param,
                                );
                            }
                            for r in 0..rows as usize {
                                h.update_u16_le(&dst.0[r * 64..r * 64 + cols as usize]);
                            }
                        }
                    }
                }
            }
            h.finalize_hex()
        };
        let scalar = eval(av1_highbd_inv_txfm_add_c);
        let mut simd = Vec::new();
        #[cfg(target_arch = "aarch64")]
        simd.push(("neon", eval(av1_highbd_inv_txfm_add_neon)));
        #[cfg(target_arch = "x86_64")]
        {
            if std::is_x86_feature_detected!("sse4.1") {
                simd.push(("sse4.1", eval(av1_highbd_inv_txfm_add_sse4_1)));
            }
            if std::is_x86_feature_detected!("avx2") {
                simd.push(("avx2", eval(av1_highbd_inv_txfm_add_avx2)));
            }
        }
        rec.record_exact("txfm/highbd_inv_txfm_add", scalar, &simd);
    }
}

fn run_quantize(rec: &mut GoldenRecorder) {
    type QuantFn = unsafe extern "C-unwind" fn(
        *const i32,
        isize,
        *const i16,
        *const i16,
        *const i16,
        *const i16,
        *mut i32,
        *mut i32,
        *const i16,
        *mut u16,
        *const i16,
        *const i16,
    );
    type QuantHbdFpFn = unsafe extern "C-unwind" fn(
        *const i32,
        isize,
        *const i16,
        *const i16,
        *const i16,
        *const i16,
        *mut i32,
        *mut i32,
        *const i16,
        *mut u16,
        *const i16,
        *const i16,
        i32,
    );
    type QuantLpFn = unsafe extern "C-unwind" fn(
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
    );

    fn eval_quant(func: QuantFn, tx_size: usize, n_coeffs: usize, is_fp: bool, bd: u32) -> String {
        // SAFETY: QUANTS and Dequants are plain integer tables filled by av1_build_quantizer.
        let mut quants: Box<QUANTS> = unsafe { Box::new(core::mem::zeroed()) };
        let mut dequants: Box<Dequants> = unsafe { Box::new(core::mem::zeroed()) };
        unsafe { av1_build_quantizer(bd, 0, 0, 0, 0, 0, &mut *quants, &mut *dequants, 0) };
        let mut rnd = ACMRandom::new();
        let mut coeff = Box::new(Aligned32([0i32; 1024]));
        let mut qcoeff = Box::new(Aligned32([0i32; 1024]));
        let mut dqcoeff = Box::new(Aligned32([0i32; 1024]));
        // SAFETY: av1_scan_orders is an immutable static scan table.
        let (scan, iscan) = unsafe {
            (
                av1_scan_orders[tx_size][0].scan,
                av1_scan_orders[tx_size][0].iscan,
            )
        };
        // Follow upstream FullPrecisionQuantizeTest::run_all()'s exact case set
        // (ZeroInput, LargeNegativeInput, DcOnlyInput at q=0; CoeffHalfDequant
        // at q=25; and fill_coeff_random across multiple q values) so adaptive
        // quantizers' SIMD prescan matches `_c` identically on AArch64 and x86-64.
        let mut h = Sha256::new();
        let rand_coeff = |rnd: &mut ACMRandom| -> i32 {
            if bd == 8 {
                (rnd.rand16() as i16).clamp(i16::MIN + 1, i16::MAX) as i32
            } else {
                let min = -(1i32 << (7 + bd));
                let max = -min - 1;
                (rnd.rand31() as i32).clamp(min, max)
            }
        };
        let mut run_one = |q: usize, coeff_buf: &[i32]| {
            qcoeff.0[..n_coeffs].fill(0);
            dqcoeff.0[..n_coeffs].fill(0);
            let mut eob = 0u16;
            let (round_ptr, quant_ptr) = if is_fp {
                (quants.y_round_fp[q].as_ptr(), quants.y_quant_fp[q].as_ptr())
            } else {
                (quants.y_round[q].as_ptr(), quants.y_quant[q].as_ptr())
            };
            // SAFETY: 32-byte aligned buffers hold 1024 >= n_coeffs elements; quant tables valid.
            unsafe {
                func(
                    coeff_buf.as_ptr(),
                    n_coeffs as isize,
                    quants.y_zbin[q].as_ptr(),
                    round_ptr,
                    quant_ptr,
                    quants.y_quant_shift[q].as_ptr(),
                    qcoeff.0.as_mut_ptr(),
                    dqcoeff.0.as_mut_ptr(),
                    dequants.y_dequant_QTX[q].as_ptr(),
                    &mut eob,
                    scan,
                    iscan,
                );
            }
            h.update_u16_le(&[eob]);
            h.update_i32_le(&qcoeff.0[..n_coeffs]);
            h.update_i32_le(&dqcoeff.0[..n_coeffs]);
        };

        // ZeroInput (q = 0)
        coeff.0[..n_coeffs].fill(0);
        run_one(0, &coeff.0[..n_coeffs]);

        // LargeNegativeInput (q = 0)
        coeff.0[..n_coeffs].fill(0);
        coeff.0[0] = -8191;
        run_one(0, &coeff.0[..n_coeffs]);

        // DcOnlyInput (q = 0)
        coeff.0[..n_coeffs].fill(0);
        coeff.0[0] = rand_coeff(&mut rnd);
        run_one(0, &coeff.0[..n_coeffs]);

        // CoeffHalfDequant (q = 25)
        coeff.0[..n_coeffs].fill(16);
        run_one(25, &coeff.0[..n_coeffs]);

        // MultipleQ random slices
        for &q in &[0usize, 1, 25, 100, 200, 255] {
            for _ in 0..4 {
                coeff.0[..n_coeffs].fill(0);
                let num = rnd.rand16() as usize % n_coeffs;
                let start = rnd.rand16() as usize % n_coeffs;
                let end = (start + num).min(n_coeffs);
                for v in coeff.0[start..end].iter_mut() {
                    *v = rand_coeff(&mut rnd);
                }
                run_one(q, &coeff.0[..n_coeffs]);
            }
        }
        h.finalize_hex()
    }

    // Lowbd quantize_b (16x16, 32x32, 64x64)
    {
        let s = eval_quant(aom_quantize_b_c, TX_16X16 as usize, 256, false, 8);
        let mut simd = Vec::new();
        #[cfg(target_arch = "aarch64")]
        simd.push((
            "neon",
            eval_quant(aom_quantize_b_neon, TX_16X16 as usize, 256, false, 8),
        ));
        #[cfg(target_arch = "x86_64")]
        {
            if std::is_x86_feature_detected!("sse2") {
                simd.push((
                    "sse2",
                    eval_quant(aom_quantize_b_sse2, TX_16X16 as usize, 256, false, 8),
                ));
            }
            if std::is_x86_feature_detected!("avx2") {
                simd.push((
                    "avx2",
                    eval_quant(aom_quantize_b_avx2, TX_16X16 as usize, 256, false, 8),
                ));
            }
        }
        rec.record_exact("quantize/b_16x16", s, &simd);
    }
    {
        let s = eval_quant(aom_quantize_b_32x32_c, TX_32X32 as usize, 1024, false, 8);
        let mut simd = Vec::new();
        #[cfg(target_arch = "aarch64")]
        simd.push((
            "neon",
            eval_quant(aom_quantize_b_32x32_neon, TX_32X32 as usize, 1024, false, 8),
        ));
        #[cfg(target_arch = "x86_64")]
        if std::is_x86_feature_detected!("avx2") {
            simd.push((
                "avx2",
                eval_quant(aom_quantize_b_32x32_avx2, TX_32X32 as usize, 1024, false, 8),
            ));
        }
        rec.record_exact("quantize/b_32x32", s, &simd);
    }
    {
        let s = eval_quant(aom_quantize_b_64x64_c, TX_64X64 as usize, 1024, false, 8);
        let mut simd = Vec::new();
        #[cfg(target_arch = "aarch64")]
        simd.push((
            "neon",
            eval_quant(aom_quantize_b_64x64_neon, TX_64X64 as usize, 1024, false, 8),
        ));
        #[cfg(target_arch = "x86_64")]
        {
            if std::is_x86_feature_detected!("ssse3") {
                simd.push((
                    "ssse3",
                    eval_quant(aom_quantize_b_64x64_ssse3, TX_64X64 as usize, 1024, false, 8),
                ));
            }
            if std::is_x86_feature_detected!("avx2") {
                simd.push((
                    "avx2",
                    eval_quant(aom_quantize_b_64x64_avx2, TX_64X64 as usize, 1024, false, 8),
                ));
            }
        }
        rec.record_exact("quantize/b_64x64", s, &simd);
    }

    // Lowbd quantize_fp (16x16, 32x32, 64x64)
    {
        let s = eval_quant(av1_quantize_fp_c, TX_16X16 as usize, 256, true, 8);
        let mut simd = Vec::new();
        #[cfg(target_arch = "aarch64")]
        simd.push((
            "neon",
            eval_quant(av1_quantize_fp_neon, TX_16X16 as usize, 256, true, 8),
        ));
        #[cfg(target_arch = "x86_64")]
        {
            if std::is_x86_feature_detected!("sse2") {
                simd.push((
                    "sse2",
                    eval_quant(av1_quantize_fp_sse2, TX_16X16 as usize, 256, true, 8),
                ));
            }
            if std::is_x86_feature_detected!("avx2") {
                simd.push((
                    "avx2",
                    eval_quant(av1_quantize_fp_avx2, TX_16X16 as usize, 256, true, 8),
                ));
            }
        }
        rec.record_exact("quantize/fp_16x16", s, &simd);
    }
    {
        let s = eval_quant(av1_quantize_fp_32x32_c, TX_32X32 as usize, 1024, true, 8);
        let mut simd = Vec::new();
        #[cfg(target_arch = "aarch64")]
        simd.push((
            "neon",
            eval_quant(av1_quantize_fp_32x32_neon, TX_32X32 as usize, 1024, true, 8),
        ));
        #[cfg(target_arch = "x86_64")]
        if std::is_x86_feature_detected!("avx2") {
            simd.push((
                "avx2",
                eval_quant(av1_quantize_fp_32x32_avx2, TX_32X32 as usize, 1024, true, 8),
            ));
        }
        rec.record_exact("quantize/fp_32x32", s, &simd);
    }
    {
        let s = eval_quant(av1_quantize_fp_64x64_c, TX_64X64 as usize, 1024, true, 8);
        let mut simd = Vec::new();
        #[cfg(target_arch = "aarch64")]
        simd.push((
            "neon",
            eval_quant(av1_quantize_fp_64x64_neon, TX_64X64 as usize, 1024, true, 8),
        ));
        #[cfg(target_arch = "x86_64")]
        if std::is_x86_feature_detected!("avx2") {
            simd.push((
                "avx2",
                eval_quant(av1_quantize_fp_64x64_avx2, TX_64X64 as usize, 1024, true, 8),
            ));
        }
        rec.record_exact("quantize/fp_64x64", s, &simd);
    }

    // Low-precision quantize (`av1_quantize_lp`)
    {
        let eval_lp = |func: QuantLpFn| -> String {
            // SAFETY: QUANTS and Dequants are plain integer tables filled by av1_build_quantizer.
            let mut quants: Box<QUANTS> = unsafe { Box::new(core::mem::zeroed()) };
            let mut dequants: Box<Dequants> = unsafe { Box::new(core::mem::zeroed()) };
            unsafe { av1_build_quantizer(8, 0, 0, 0, 0, 0, &mut *quants, &mut *dequants, 0) };
            let mut rnd = ACMRandom::new();
            let mut coeff = Aligned32([0i16; 256]);
            let mut qcoeff = Aligned32([0i16; 256]);
            let mut dqcoeff = Aligned32([0i16; 256]);
            // SAFETY: av1_scan_orders is immutable.
            let (scan, iscan) = unsafe {
                (
                    av1_scan_orders[TX_16X16 as usize][0].scan,
                    av1_scan_orders[TX_16X16 as usize][0].iscan,
                )
            };
            let mut h = Sha256::new();
            for &q in &[0usize, 32, 128, 255] {
                for v in coeff.0.iter_mut() {
                    *v = rnd.rand15_signed();
                }
                qcoeff.0.fill(0);
                dqcoeff.0.fill(0);
                let mut eob = 0u16;
                // SAFETY: aligned buffers cover 256 coeffs.
                unsafe {
                    func(
                        coeff.0.as_ptr(),
                        256,
                        quants.y_round_fp[q].as_ptr(),
                        quants.y_quant_fp[q].as_ptr(),
                        qcoeff.0.as_mut_ptr(),
                        dqcoeff.0.as_mut_ptr(),
                        dequants.y_dequant_QTX[q].as_ptr(),
                        &mut eob,
                        scan,
                        iscan,
                    );
                }
                h.update_u16_le(&[eob]);
                h.update_i16_le(&qcoeff.0);
                h.update_i16_le(&dqcoeff.0);
            }
            h.finalize_hex()
        };
        let s = eval_lp(av1_quantize_lp_c);
        let mut simd = Vec::new();
        #[cfg(target_arch = "aarch64")]
        simd.push(("neon", eval_lp(av1_quantize_lp_neon)));
        #[cfg(target_arch = "x86_64")]
        {
            if std::is_x86_feature_detected!("sse2") {
                simd.push(("sse2", eval_lp(av1_quantize_lp_sse2)));
            }
            if std::is_x86_feature_detected!("avx2") {
                simd.push(("avx2", eval_lp(av1_quantize_lp_avx2)));
            }
        }
        rec.record_exact("quantize/lp_16x16", s, &simd);
    }

    // Highbd quantize_b & adaptive (12-bit, matching upstream kQParamArrayNEON / Avx2 / SSE2)
    {
        let s = eval_quant(aom_highbd_quantize_b_c, TX_16X16 as usize, 256, false, 12);
        let mut simd = Vec::new();
        #[cfg(target_arch = "aarch64")]
        simd.push((
            "neon",
            eval_quant(aom_highbd_quantize_b_neon, TX_16X16 as usize, 256, false, 12),
        ));
        #[cfg(target_arch = "x86_64")]
        if std::is_x86_feature_detected!("avx2") {
            simd.push((
                "avx2",
                eval_quant(aom_highbd_quantize_b_avx2, TX_16X16 as usize, 256, false, 12),
            ));
        }
        rec.record_exact("quantize/highbd_b_16x16", s, &simd);
    }
    {
        let s = eval_quant(aom_highbd_quantize_b_32x32_c, TX_32X32 as usize, 1024, false, 12);
        let mut simd = Vec::new();
        #[cfg(target_arch = "aarch64")]
        simd.push((
            "neon",
            eval_quant(
                aom_highbd_quantize_b_32x32_neon,
                TX_32X32 as usize,
                1024,
                false,
                12,
            ),
        ));
        #[cfg(target_arch = "x86_64")]
        if std::is_x86_feature_detected!("avx2") {
            simd.push((
                "avx2",
                eval_quant(
                    aom_highbd_quantize_b_32x32_avx2,
                    TX_32X32 as usize,
                    1024,
                    false,
                    12,
                ),
            ));
        }
        rec.record_exact("quantize/highbd_b_32x32", s, &simd);
    }
    {
        let s = eval_quant(aom_highbd_quantize_b_64x64_c, TX_64X64 as usize, 1024, false, 12);
        let mut simd = Vec::new();
        #[cfg(target_arch = "aarch64")]
        simd.push((
            "neon",
            eval_quant(
                aom_highbd_quantize_b_64x64_neon,
                TX_64X64 as usize,
                1024,
                false,
                12,
            ),
        ));
        #[cfg(target_arch = "x86_64")]
        if std::is_x86_feature_detected!("avx2") {
            simd.push((
                "avx2",
                eval_quant(
                    aom_highbd_quantize_b_64x64_avx2,
                    TX_64X64 as usize,
                    1024,
                    false,
                    12,
                ),
            ));
        }
        rec.record_exact("quantize/highbd_b_64x64", s, &simd);
    }
    {
        let s = eval_quant(
            aom_highbd_quantize_b_adaptive_c,
            TX_16X16 as usize,
            256,
            false,
            12,
        );
        let mut simd = Vec::new();
        #[cfg(target_arch = "aarch64")]
        simd.push((
            "neon",
            eval_quant(
                aom_highbd_quantize_b_adaptive_neon,
                TX_16X16 as usize,
                256,
                false,
                12,
            ),
        ));
        #[cfg(target_arch = "x86_64")]
        if std::is_x86_feature_detected!("avx2") {
            simd.push((
                "avx2",
                eval_quant(
                    aom_highbd_quantize_b_adaptive_avx2,
                    TX_16X16 as usize,
                    256,
                    false,
                    12,
                ),
            ));
        }
        rec.record_exact("quantize/highbd_b_adaptive_16x16", s, &simd);
    }
    {
        let s = eval_quant(
            aom_highbd_quantize_b_32x32_adaptive_c,
            TX_32X32 as usize,
            1024,
            false,
            12,
        );
        let mut simd = Vec::new();
        #[cfg(target_arch = "aarch64")]
        simd.push((
            "neon",
            eval_quant(
                aom_highbd_quantize_b_32x32_adaptive_neon,
                TX_32X32 as usize,
                1024,
                false,
                12,
            ),
        ));
        #[cfg(target_arch = "x86_64")]
        if std::is_x86_feature_detected!("avx2") {
            simd.push((
                "avx2",
                eval_quant(
                    aom_highbd_quantize_b_32x32_adaptive_avx2,
                    TX_32X32 as usize,
                    1024,
                    false,
                    12,
                ),
            ));
        }
        rec.record_exact("quantize/highbd_b_adaptive_32x32", s, &simd);
    }
    {
        let s = eval_quant(
            aom_highbd_quantize_b_64x64_adaptive_c,
            TX_64X64 as usize,
            1024,
            false,
            12,
        );
        let mut simd = Vec::new();
        #[cfg(target_arch = "aarch64")]
        simd.push((
            "neon",
            eval_quant(
                aom_highbd_quantize_b_64x64_adaptive_neon,
                TX_64X64 as usize,
                1024,
                false,
                12,
            ),
        ));
        #[cfg(target_arch = "x86_64")]
        if std::is_x86_feature_detected!("sse2") {
            simd.push((
                "sse2",
                eval_quant(
                    aom_highbd_quantize_b_64x64_adaptive_sse2,
                    TX_64X64 as usize,
                    1024,
                    false,
                    12,
                ),
            ));
        }
        rec.record_exact("quantize/highbd_b_adaptive_64x64", s, &simd);
    }

    // Highbd quantize_fp (`av1_highbd_quantize_fp`)
    {
        let eval_hbd_fp = |func: QuantHbdFpFn| -> String {
            let mut h = Sha256::new();
            for &bd in &[10u32, 12] {
                // SAFETY: QUANTS and Dequants are plain integer tables.
                let mut quants: Box<QUANTS> = unsafe { Box::new(core::mem::zeroed()) };
                let mut dequants: Box<Dequants> = unsafe { Box::new(core::mem::zeroed()) };
                unsafe { av1_build_quantizer(bd, 0, 0, 0, 0, 0, &mut *quants, &mut *dequants, 0) };
                let mut rnd = ACMRandom::new();
                let mut coeff = Box::new(Aligned32([0i32; 1024]));
                let mut qcoeff = Box::new(Aligned32([0i32; 1024]));
                let mut dqcoeff = Box::new(Aligned32([0i32; 1024]));
                let max_val = (1i32 << (bd + 5)) - 1;
                for &(tx_size, n_coeffs, log_scale) in &[
                    (TX_16X16 as usize, 256usize, 0i32),
                    (TX_32X32 as usize, 1024, 1),
                    (TX_64X64 as usize, 1024, 2),
                ] {
                    // SAFETY: av1_scan_orders is immutable.
                    let (scan, iscan) = unsafe {
                        (
                            av1_scan_orders[tx_size][0].scan,
                            av1_scan_orders[tx_size][0].iscan,
                        )
                    };
                    for &q in &[0usize, 40, 160, 255] {
                        for (i, v) in coeff.0[..n_coeffs].iter_mut().enumerate() {
                            *v = (rnd.pseudo_uniform(2 * max_val + 1) - max_val) >> (i % 5);
                        }
                        qcoeff.0[..n_coeffs].fill(0);
                        dqcoeff.0[..n_coeffs].fill(0);
                        let mut eob = 0u16;
                        // SAFETY: 32-byte aligned buffers cover n_coeffs.
                        unsafe {
                            func(
                                coeff.0.as_ptr(),
                                n_coeffs as isize,
                                quants.y_zbin[q].as_ptr(),
                                quants.y_round_fp[q].as_ptr(),
                                quants.y_quant_fp[q].as_ptr(),
                                quants.y_quant_shift[q].as_ptr(),
                                qcoeff.0.as_mut_ptr(),
                                dqcoeff.0.as_mut_ptr(),
                                dequants.y_dequant_QTX[q].as_ptr(),
                                &mut eob,
                                scan,
                                iscan,
                                log_scale,
                            );
                        }
                        h.update_u16_le(&[eob]);
                        h.update_i32_le(&qcoeff.0[..n_coeffs]);
                        h.update_i32_le(&dqcoeff.0[..n_coeffs]);
                    }
                }
            }
            h.finalize_hex()
        };
        let s = eval_hbd_fp(av1_highbd_quantize_fp_c);
        let mut simd = Vec::new();
        #[cfg(target_arch = "aarch64")]
        simd.push(("neon", eval_hbd_fp(av1_highbd_quantize_fp_neon)));
        #[cfg(target_arch = "x86_64")]
        {
            if std::is_x86_feature_detected!("sse4.1") {
                simd.push(("sse4.1", eval_hbd_fp(av1_highbd_quantize_fp_sse4_1)));
            }
            if std::is_x86_feature_detected!("avx2") {
                simd.push(("avx2", eval_hbd_fp(av1_highbd_quantize_fp_avx2)));
            }
        }
        rec.record_exact("quantize/highbd_fp", s, &simd);
    }
}

pub(crate) fn run(rec: &mut GoldenRecorder) {
    run_fwht4x4(rec);
    run_fwd_txfm(rec);
    run_inv_txfm(rec);
    run_quantize(rec);
}
