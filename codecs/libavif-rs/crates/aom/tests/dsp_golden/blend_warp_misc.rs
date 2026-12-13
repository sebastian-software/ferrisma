//! Per-function golden cases for the remaining scalar-only and FP/ML C-oracle
//! suites plus CNN convolution:
//! - `blend-mask-1d`: `aom_blend_a64_{h,v}mask_c`, `aom_highbd_blend_a64_{h,v}mask_c`,
//!   `aom_blend_a64_mask_c`, `aom_highbd_blend_a64_mask_c`
//! - `blend-mask-d16`: `aom_highbd_blend_a64_d16_mask_c`
//! - `warp-affine`: `av1_warp_affine_c`
//! - `warp-affine-highbd`: `av1_highbd_warp_affine_c`
//! - `kmeans`: `av1_calc_indices_dim{1,2}_c`
//! - `optical-flow`: `aom_compute_flow_at_point_c`
//! - `satd`: `aom_satd_c`, `aom_satd_lp_c`
//! - `cubic-rd`: `av1_interp_cubic_rate_dist` (`_c`, x86 `_sse2`)
//! - `round-shift-array`: `av1_round_shift_array` (`_c`, `_neon` / `_sse4_1`)
//! - `softmax`: `av1_nn_softmax`, `av1_nn_fast_softmax_16` (`_c`, x86 `_sse3` tolerance)
//! - `nn-predict`: `av1_nn_predict` (`_c`, `_neon` / `_sse3` / `_avx2` tolerance)
//! - `cnn`: `av1_cnn_convolve_no_maxpool_padding_valid` (`_c`, `_neon` / `_avx2` tolerance)

use aom::av1__common__convolve::ConvolveParams;
use aom::av1__encoder__cnn::{CNN_LAYER_CONFIG, PADDING_VALID, RELU};
use aom::av1__encoder__ml::NN_CONFIG;
#[cfg(target_arch = "aarch64")]
use aom::simd::{
    av1__common__arm__av1_txfm_neon::av1_round_shift_array_neon,
    av1__encoder__arm__cnn_neon::av1_cnn_convolve_no_maxpool_padding_valid_neon,
    av1__encoder__arm__ml_neon::av1_nn_predict_neon,
};
#[cfg(target_arch = "x86_64")]
use aom::simd::{
    av1__common__x86__av1_txfm_sse4::av1_round_shift_array_sse4_1,
    av1__encoder__x86__cnn_avx2::av1_cnn_convolve_no_maxpool_padding_valid_avx2,
    av1__encoder__x86__ml_avx2::av1_nn_predict_avx2,
    av1__encoder__x86__ml_sse3::{av1_nn_fast_softmax_16_sse3, av1_nn_predict_sse3},
    av1__encoder__x86__model_rd_sse2::av1_interp_cubic_rate_dist_sse2,
};

use super::acm_random::ACMRandom;
use super::convolve::{conv_params_compound, conv_params_single};
use super::{to_byteptr_const, to_byteptr_mut, Aligned32, GoldenRecorder, Sha256};

extern "C-unwind" {
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_blend_a64_hmask_c")]
    fn aom_blend_a64_hmask_c(
        dst: *mut u8,
        dst_stride: u32,
        src0: *const u8,
        src0_stride: u32,
        src1: *const u8,
        src1_stride: u32,
        mask: *const u8,
        w: i32,
        h: i32,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_blend_a64_vmask_c")]
    fn aom_blend_a64_vmask_c(
        dst: *mut u8,
        dst_stride: u32,
        src0: *const u8,
        src0_stride: u32,
        src1: *const u8,
        src1_stride: u32,
        mask: *const u8,
        w: i32,
        h: i32,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_highbd_blend_a64_hmask_c")]
    fn aom_highbd_blend_a64_hmask_c(
        dst_8: *mut u8,
        dst_stride: u32,
        src0_8: *const u8,
        src0_stride: u32,
        src1_8: *const u8,
        src1_stride: u32,
        mask: *const u8,
        w: i32,
        h: i32,
        bd: i32,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_highbd_blend_a64_vmask_c")]
    fn aom_highbd_blend_a64_vmask_c(
        dst_8: *mut u8,
        dst_stride: u32,
        src0_8: *const u8,
        src0_stride: u32,
        src1_8: *const u8,
        src1_stride: u32,
        mask: *const u8,
        w: i32,
        h: i32,
        bd: i32,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_blend_a64_mask_c")]
    fn aom_blend_a64_mask_c(
        dst: *mut u8,
        dst_stride: u32,
        src0: *const u8,
        src0_stride: u32,
        src1: *const u8,
        src1_stride: u32,
        mask: *const u8,
        mask_stride: u32,
        w: i32,
        h: i32,
        subw: i32,
        subh: i32,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_highbd_blend_a64_mask_c")]
    fn aom_highbd_blend_a64_mask_c(
        dst_8: *mut u8,
        dst_stride: u32,
        src0_8: *const u8,
        src0_stride: u32,
        src1_8: *const u8,
        src1_stride: u32,
        mask: *const u8,
        mask_stride: u32,
        w: i32,
        h: i32,
        subw: i32,
        subh: i32,
        bd: i32,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_highbd_blend_a64_d16_mask_c")]
    fn aom_highbd_blend_a64_d16_mask_c(
        dst_8: *mut u8,
        dst_stride: u32,
        src0: *const u16,
        src0_stride: u32,
        src1: *const u16,
        src1_stride: u32,
        mask: *const u8,
        mask_stride: u32,
        w: i32,
        h: i32,
        subw: i32,
        subh: i32,
        conv_params: *mut ConvolveParams,
        bd: i32,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_warp_affine_c")]
    fn av1_warp_affine_c(
        mat: *const i32,
        ref_0: *const u8,
        width: i32,
        height: i32,
        stride: i32,
        pred: *mut u8,
        p_col: i32,
        p_row: i32,
        p_width: i32,
        p_height: i32,
        p_stride: i32,
        subsampling_x: i32,
        subsampling_y: i32,
        conv_params: *mut ConvolveParams,
        alpha: i16,
        beta: i16,
        gamma: i16,
        delta: i16,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_highbd_warp_affine_c")]
    fn av1_highbd_warp_affine_c(
        mat: *const i32,
        ref_0: *const u16,
        width: i32,
        height: i32,
        stride: i32,
        pred: *mut u16,
        p_col: i32,
        p_row: i32,
        p_width: i32,
        p_height: i32,
        p_stride: i32,
        subsampling_x: i32,
        subsampling_y: i32,
        bd: i32,
        conv_params: *mut ConvolveParams,
        alpha: i16,
        beta: i16,
        gamma: i16,
        delta: i16,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_calc_indices_dim1_c")]
    fn av1_calc_indices_dim1_c(
        data: *const i16,
        centroids: *const i16,
        indices: *mut u8,
        dist: *mut i64,
        n: i32,
        k: i32,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_calc_indices_dim2_c")]
    fn av1_calc_indices_dim2_c(
        data: *const i16,
        centroids: *const i16,
        indices: *mut u8,
        dist: *mut i64,
        n: i32,
        k: i32,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_compute_flow_at_point_c")]
    fn aom_compute_flow_at_point_c(
        src: *const u8,
        ref_0: *const u8,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        stride: i32,
        u: *mut f64,
        v: *mut f64,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_satd_c")]
    fn aom_satd_c(coeff: *const i32, length: i32) -> i32;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_satd_lp_c")]
    fn aom_satd_lp_c(coeff: *const i16, length: i32) -> i32;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_interp_cubic_rate_dist_c")]
    fn av1_interp_cubic_rate_dist_c(p1: *const f64, p2: *const f64, x: f64, rate_dist_f: *mut f64);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_round_shift_array_c")]
    fn av1_round_shift_array_c(arr: *mut i32, size: i32, bit: i32);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_cnn_convolve_no_maxpool_padding_valid_c")]
    fn av1_cnn_convolve_no_maxpool_padding_valid_c(
        input: *mut *const f32,
        in_width: i32,
        in_height: i32,
        in_stride: i32,
        layer_config: *const CNN_LAYER_CONFIG,
        output: *mut *mut f32,
        out_stride: i32,
        start_idx: i32,
        cstep: i32,
        channel_step: i32,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_find_cnn_layer_output_size")]
    fn av1_find_cnn_layer_output_size(
        in_width: i32,
        in_height: i32,
        layer_config: *const CNN_LAYER_CONFIG,
        out_width: *mut i32,
        out_height: *mut i32,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_nn_fast_softmax_16_c")]
    fn av1_nn_fast_softmax_16_c(input: *const f32, output: *mut f32);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_nn_predict_c")]
    fn av1_nn_predict_c(
        input_nodes: *const f32,
        nn_config: *const NN_CONFIG,
        reduce_prec: i32,
        output: *mut f32,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_nn_softmax")]
    fn av1_nn_softmax(input: *const f32, output: *mut f32, n: i32);
}

fn round_power_of_two_signed(value: i32, n: i32) -> i32 {
    if value < 0 {
        -((-value + (1 << (n - 1))) >> n)
    } else {
        (value + (1 << (n - 1))) >> n
    }
}

fn run_blend_mask(rec: &mut GoldenRecorder) {
    const BLEND_SIZES: [(i32, i32); 6] = [(4, 4), (4, 8), (8, 4), (8, 16), (16, 16), (32, 16)];
    const STRIDE: usize = 64;
    const BUF_SIZE: usize = STRIDE * 32;

    // 8-bit 1D hmask & vmask
    {
        let mut rnd = ACMRandom::new();
        let mut src0 = vec![0u8; BUF_SIZE];
        let mut src1 = vec![0u8; BUF_SIZE];
        let mut dst = vec![0u8; BUF_SIZE];
        let mut mask = [0u8; 64];
        let (mut hh, mut hv) = (Sha256::new(), Sha256::new());
        for &extreme in &[false, true] {
            for &(w, h) in &BLEND_SIZES {
                for i in 0..BUF_SIZE {
                    if extreme {
                        src0[i] = (rnd.pseudo_uniform(2) + 254) as u8;
                        src1[i] = (rnd.pseudo_uniform(2) + 254) as u8;
                    } else {
                        src0[i] = rnd.rand8();
                        src1[i] = rnd.rand8();
                    }
                }
                for m in mask.iter_mut() {
                    *m = if extreme {
                        (rnd.pseudo_uniform(2) + 63) as u8
                    } else {
                        rnd.pseudo_uniform(65) as u8
                    };
                }
                dst.fill(0);
                // SAFETY: buffers hold 32 rows of STRIDE bytes; mask holds 64 entries.
                unsafe {
                    aom_blend_a64_hmask_c(
                        dst.as_mut_ptr(),
                        STRIDE as u32,
                        src0.as_ptr(),
                        STRIDE as u32,
                        src1.as_ptr(),
                        STRIDE as u32,
                        mask.as_ptr(),
                        w,
                        h,
                    );
                }
                for r in 0..h as usize {
                    hh.update(&dst[r * STRIDE..r * STRIDE + w as usize]);
                }

                dst.fill(0);
                // SAFETY: as above.
                unsafe {
                    aom_blend_a64_vmask_c(
                        dst.as_mut_ptr(),
                        STRIDE as u32,
                        src0.as_ptr(),
                        STRIDE as u32,
                        src1.as_ptr(),
                        STRIDE as u32,
                        mask.as_ptr(),
                        w,
                        h,
                    );
                }
                for r in 0..h as usize {
                    hv.update(&dst[r * STRIDE..r * STRIDE + w as usize]);
                }
            }
        }
        rec.record_scalar("blend/a64_hmask_lbd", hh.finalize_hex());
        rec.record_scalar("blend/a64_vmask_lbd", hv.finalize_hex());
    }

    // Highbd 1D hmask & vmask
    {
        let mut rnd = ACMRandom::new();
        let mut src0 = vec![0u16; BUF_SIZE];
        let mut src1 = vec![0u16; BUF_SIZE];
        let mut dst = vec![0u16; BUF_SIZE];
        let mut mask = [0u8; 64];
        let (mut hh, mut hv) = (Sha256::new(), Sha256::new());
        for &bd in &[8, 10, 12] {
            let max_val = ((1u32 << bd) - 1) as u16;
            for &(w, h) in &BLEND_SIZES {
                for i in 0..BUF_SIZE {
                    src0[i] = rnd.rand16() & max_val;
                    src1[i] = rnd.rand16() & max_val;
                }
                for m in mask.iter_mut() {
                    *m = rnd.pseudo_uniform(65) as u8;
                }
                dst.fill(0);
                // SAFETY: CONVERT_TO_BYTEPTR of u16 buffers holding 32 rows of STRIDE samples.
                unsafe {
                    aom_highbd_blend_a64_hmask_c(
                        to_byteptr_mut(dst.as_mut_ptr()),
                        STRIDE as u32,
                        to_byteptr_const(src0.as_ptr()),
                        STRIDE as u32,
                        to_byteptr_const(src1.as_ptr()),
                        STRIDE as u32,
                        mask.as_ptr(),
                        w,
                        h,
                        bd,
                    );
                }
                for r in 0..h as usize {
                    hh.update_u16_le(&dst[r * STRIDE..r * STRIDE + w as usize]);
                }

                dst.fill(0);
                // SAFETY: as above.
                unsafe {
                    aom_highbd_blend_a64_vmask_c(
                        to_byteptr_mut(dst.as_mut_ptr()),
                        STRIDE as u32,
                        to_byteptr_const(src0.as_ptr()),
                        STRIDE as u32,
                        to_byteptr_const(src1.as_ptr()),
                        STRIDE as u32,
                        mask.as_ptr(),
                        w,
                        h,
                        bd,
                    );
                }
                for r in 0..h as usize {
                    hv.update_u16_le(&dst[r * STRIDE..r * STRIDE + w as usize]);
                }
            }
        }
        rec.record_scalar("blend/a64_hmask_hbd", hh.finalize_hex());
        rec.record_scalar("blend/a64_vmask_hbd", hv.finalize_hex());
    }

    // Highbd d16 2D mask (`aom_highbd_blend_a64_d16_mask_c`)
    {
        const MASK_STRIDE: usize = 64;
        let mut rnd = ACMRandom::new();
        let mut src0 = vec![0u16; BUF_SIZE];
        let mut src1 = vec![0u16; BUF_SIZE];
        let mut dst = vec![0u16; BUF_SIZE];
        let mut mask = vec![0u8; MASK_STRIDE * 64];
        let mut h_out = Sha256::new();
        for &bd in &[8, 10, 12] {
            let src_mask: u16 = if bd == 8 { (1 << 14) - 1 } else { 0xffff };
            let mut cp = conv_params_single(bd);
            cp.round_0 = if bd == 12 { 5 } else { 3 };
            cp.round_1 = 7;
            for &(w, h) in &[(4, 4), (8, 8), (16, 16), (32, 16)] {
                for i in 0..BUF_SIZE {
                    src0[i] = rnd.rand16() & src_mask;
                    src1[i] = rnd.rand16() & src_mask;
                }
                for m in mask.iter_mut() {
                    *m = rnd.pseudo_uniform(65) as u8;
                }
                for &(subw, subh) in &[(0, 0), (1, 0), (0, 1), (1, 1)] {
                    dst.fill(0);
                    // SAFETY: dst is CONVERT_TO_BYTEPTR, src0/src1 are raw u16, mask covers
                    // (h << subh) x (w << subw) <= 32 x 64.
                    unsafe {
                        aom_highbd_blend_a64_d16_mask_c(
                            to_byteptr_mut(dst.as_mut_ptr()),
                            STRIDE as u32,
                            src0.as_ptr(),
                            STRIDE as u32,
                            src1.as_ptr(),
                            STRIDE as u32,
                            mask.as_ptr(),
                            MASK_STRIDE as u32,
                            w,
                            h,
                            subw,
                            subh,
                            &mut cp,
                            bd,
                        );
                    }
                    for r in 0..h as usize {
                        h_out.update_u16_le(&dst[r * STRIDE..r * STRIDE + w as usize]);
                    }
                }
            }
        }
        rec.record_scalar("blend/a64_d16_mask_hbd", h_out.finalize_hex());
    }

    // 8-bit 2D mask (`aom_blend_a64_mask_c`, oracle site in `blend-mask-1d`)
    {
        const MASK_STRIDE: usize = 64;
        let mut rnd = ACMRandom::new();
        let mut src0 = vec![0u8; BUF_SIZE];
        let mut src1 = vec![0u8; BUF_SIZE];
        let mut dst = vec![0u8; BUF_SIZE];
        let mut mask = vec![0u8; MASK_STRIDE * 64];
        let mut h_out = Sha256::new();
        for &(w, h) in &[(4, 4), (8, 8), (16, 16), (32, 16)] {
            for i in 0..BUF_SIZE {
                src0[i] = rnd.rand8();
                src1[i] = rnd.rand8();
            }
            for m in mask.iter_mut() {
                *m = rnd.pseudo_uniform(65) as u8;
            }
            for &(subw, subh) in &[(0, 0), (1, 0), (0, 1), (1, 1)] {
                dst.fill(0);
                // SAFETY: buffers hold 32 rows of STRIDE bytes; mask covers (h << subh) x (w << subw).
                unsafe {
                    aom_blend_a64_mask_c(
                        dst.as_mut_ptr(),
                        STRIDE as u32,
                        src0.as_ptr(),
                        STRIDE as u32,
                        src1.as_ptr(),
                        STRIDE as u32,
                        mask.as_ptr(),
                        MASK_STRIDE as u32,
                        w,
                        h,
                        subw,
                        subh,
                    );
                }
                for r in 0..h as usize {
                    h_out.update(&dst[r * STRIDE..r * STRIDE + w as usize]);
                }
            }
        }
        rec.record_scalar("blend/a64_mask_lbd", h_out.finalize_hex());
    }

    // Highbd 2D mask (`aom_highbd_blend_a64_mask_c`, oracle site in `blend-mask-1d`)
    {
        const MASK_STRIDE: usize = 64;
        let mut rnd = ACMRandom::new();
        let mut src0 = vec![0u16; BUF_SIZE];
        let mut src1 = vec![0u16; BUF_SIZE];
        let mut dst = vec![0u16; BUF_SIZE];
        let mut mask = vec![0u8; MASK_STRIDE * 64];
        let mut h_out = Sha256::new();
        for &bd in &[8, 10, 12] {
            let max_val = ((1u32 << bd) - 1) as u16;
            for &(w, h) in &[(4, 4), (8, 8), (16, 16), (32, 16)] {
                for i in 0..BUF_SIZE {
                    src0[i] = rnd.rand16() & max_val;
                    src1[i] = rnd.rand16() & max_val;
                }
                for m in mask.iter_mut() {
                    *m = rnd.pseudo_uniform(65) as u8;
                }
                for &(subw, subh) in &[(0, 0), (1, 0), (0, 1), (1, 1)] {
                    dst.fill(0);
                    // SAFETY: CONVERT_TO_BYTEPTR of u16 buffers holding 32 rows of STRIDE samples.
                    unsafe {
                        aom_highbd_blend_a64_mask_c(
                            to_byteptr_mut(dst.as_mut_ptr()),
                            STRIDE as u32,
                            to_byteptr_const(src0.as_ptr()),
                            STRIDE as u32,
                            to_byteptr_const(src1.as_ptr()),
                            STRIDE as u32,
                            mask.as_ptr(),
                            MASK_STRIDE as u32,
                            w,
                            h,
                            subw,
                            subh,
                            bd,
                        );
                    }
                    for r in 0..h as usize {
                        h_out.update_u16_le(&dst[r * STRIDE..r * STRIDE + w as usize]);
                    }
                }
            }
        }
        rec.record_scalar("blend/a64_mask_hbd", h_out.finalize_hex());
    }
}

fn random_warped_param(rnd: &mut ACMRandom, bits: i32) -> i32 {
    if (rnd.rand8() & 7) == 0 {
        return 0;
    }
    let v = 1 + (rnd.rand16() as i32 & ((1 << bits) - 1));
    if (rnd.rand8() & 1) != 0 {
        -v
    } else {
        v
    }
}

fn generate_warped_model(
    rnd: &mut ACMRandom,
    is_alpha_zero: i32,
    is_beta_zero: i32,
    is_gamma_zero: i32,
    is_delta_zero: i32,
) -> ([i32; 8], i16, i16, i16, i16) {
    const PREC_BITS: i32 = 16;
    const REDUCE_BITS: i32 = 6;
    let mut mat = [0i32; 8];
    loop {
        let rnd8 = rnd.rand8() & 3;
        mat[0] = random_warped_param(rnd, PREC_BITS + 6);
        mat[1] = random_warped_param(rnd, PREC_BITS + 6);
        mat[2] = random_warped_param(rnd, PREC_BITS - 3) + (1 << PREC_BITS);
        mat[3] = random_warped_param(rnd, PREC_BITS - 3);
        if rnd8 == 2 {
            mat[4] = -mat[3];
            mat[5] = mat[2];
        } else {
            mat[4] = random_warped_param(rnd, PREC_BITS - 3);
            mat[5] = random_warped_param(rnd, PREC_BITS - 3) + (1 << PREC_BITS);
        }
        if is_alpha_zero == 1 {
            mat[2] = 1 << PREC_BITS;
        }
        if is_beta_zero == 1 {
            mat[3] = 0;
        }
        if is_gamma_zero == 1 {
            mat[4] = 0;
        }
        if is_delta_zero == 1 {
            mat[5] = (((mat[3] as i64 * mat[4] as i64 + (mat[2] / 2) as i64) / mat[2] as i64)
                + (1i64 << PREC_BITS)) as i32;
        }
        let alpha = (mat[2] - (1 << PREC_BITS)).clamp(i16::MIN as i32, i16::MAX as i32);
        let beta = mat[3].clamp(i16::MIN as i32, i16::MAX as i32);
        let gamma = ((mat[4] as i64 * (1i64 << PREC_BITS)) / mat[2] as i64)
            .clamp(i16::MIN as i64, i16::MAX as i64) as i32;
        let delta = (mat[5] as i64
            - ((mat[3] as i64 * mat[4] as i64 + (mat[2] / 2) as i64) / mat[2] as i64)
            - (1i64 << PREC_BITS))
            .clamp(i16::MIN as i64, i16::MAX as i64) as i32;

        if (4 * alpha.abs() + 7 * beta.abs() >= (1 << PREC_BITS))
            || (4 * gamma.abs() + 4 * delta.abs() >= (1 << PREC_BITS))
        {
            continue;
        }
        let alpha = (round_power_of_two_signed(alpha, REDUCE_BITS) * (1 << REDUCE_BITS)) as i16;
        let beta = (round_power_of_two_signed(beta, REDUCE_BITS) * (1 << REDUCE_BITS)) as i16;
        let gamma = (round_power_of_two_signed(gamma, REDUCE_BITS) * (1 << REDUCE_BITS)) as i16;
        let delta = (round_power_of_two_signed(delta, REDUCE_BITS) * (1 << REDUCE_BITS)) as i16;
        return (mat, alpha, beta, gamma, delta);
    }
}

fn run_warp_affine(rec: &mut GoldenRecorder) {
    const W: i32 = 128;
    const H: i32 = 128;
    const BORDER: i32 = 16;
    const STRIDE: i32 = W + 2 * BORDER;
    let mut rnd = ACMRandom::new();
    let mut input_buf = vec![0u8; (H * STRIDE) as usize];
    for r in 0..H {
        for c in 0..W {
            input_buf[(r * STRIDE + BORDER + c) as usize] = rnd.rand8();
        }
        let left = input_buf[(r * STRIDE + BORDER) as usize];
        let right = input_buf[(r * STRIDE + BORDER + W - 1) as usize];
        for b in 0..BORDER {
            input_buf[(r * STRIDE + b) as usize] = left;
            input_buf[(r * STRIDE + BORDER + W + b) as usize] = right;
        }
    }

    let mut h_out = Sha256::new();
    for &(out_w, out_h) in &[(4, 4), (8, 8), (4, 16), (32, 8), (16, 16)] {
        let out_n = (((out_w + 7) & !7) * out_h) as usize;
        let mut pred = vec![0u8; out_n];
        let mut dsta = vec![0u16; out_n];
        for &(za, zb, zg, zd) in &[(0, 0, 0, 0), (1, 0, 0, 1), (0, 1, 1, 0)] {
            let (mat, alpha, beta, gamma, delta) = generate_warped_model(&mut rnd, za, zb, zg, zd);
            for &(sub_x, sub_y) in &[(0, 0), (1, 1)] {
                for &use_no_round in &[false, true] {
                    pred.fill(0);
                    dsta.fill(0);
                    for do_avg in 0..=i32::from(use_no_round) {
                        let mut cp = if use_no_round {
                            conv_params_compound(do_avg, dsta.as_mut_ptr(), out_w, 1, 8)
                        } else {
                            conv_params_single(8)
                        };
                        if use_no_round {
                            cp.use_dist_wtd_comp_avg = 1;
                            cp.fwd_offset = 9;
                            cp.bck_offset = 7;
                        }
                        // SAFETY: input_buf + BORDER has 16-byte horizontal margins on every row,
                        // and pred/dsta are padded to multiples of 8 columns.
                        unsafe {
                            av1_warp_affine_c(
                                mat.as_ptr(),
                                input_buf.as_ptr().add(BORDER as usize),
                                W,
                                H,
                                STRIDE,
                                pred.as_mut_ptr(),
                                32,
                                32,
                                out_w,
                                out_h,
                                out_w,
                                sub_x,
                                sub_y,
                                &mut cp,
                                alpha,
                                beta,
                                gamma,
                                delta,
                            );
                        }
                    }
                    let count = (out_w * out_h) as usize;
                    h_out.update(&pred[..count]);
                    if use_no_round {
                        h_out.update_u16_le(&dsta[..count]);
                    }
                }
            }
        }
    }
    rec.record_scalar("warp/affine_lbd", h_out.finalize_hex());

    // Highbd affine warp (`av1_highbd_warp_affine_c`, oracle suite `warp-affine-highbd`)
    {
        let mut rnd = ACMRandom::new();
        let mut input_buf = vec![0u16; (H * STRIDE) as usize];
        let mut h_hbd = Sha256::new();
        for &bd in &[8, 10, 12] {
            let mask = ((1u32 << bd) - 1) as u16;
            for r in 0..H {
                for c in 0..W {
                    input_buf[(r * STRIDE + BORDER + c) as usize] = rnd.rand16() & mask;
                }
                let left = input_buf[(r * STRIDE + BORDER) as usize];
                let right = input_buf[(r * STRIDE + BORDER + W - 1) as usize];
                for b in 0..BORDER {
                    input_buf[(r * STRIDE + b) as usize] = left;
                    input_buf[(r * STRIDE + BORDER + W + b) as usize] = right;
                }
            }
            for &(out_w, out_h) in &[(4, 4), (8, 8), (4, 16), (32, 8), (16, 16)] {
                let out_n = (((out_w + 7) & !7) * out_h) as usize;
                let mut pred = vec![0u16; out_n];
                let mut dsta = vec![0u16; out_n];
                for &(za, zb, zg, zd) in &[(0, 0, 0, 0), (1, 0, 0, 1), (0, 1, 1, 0)] {
                    let (mat, alpha, beta, gamma, delta) =
                        generate_warped_model(&mut rnd, za, zb, zg, zd);
                    for &(sub_x, sub_y) in &[(0, 0), (1, 1)] {
                        for &use_no_round in &[false, true] {
                            pred.fill(0);
                            dsta.fill(0);
                            for do_avg in 0..=i32::from(use_no_round) {
                                let mut cp = if use_no_round {
                                    conv_params_compound(do_avg, dsta.as_mut_ptr(), out_w, 1, bd)
                                } else {
                                    conv_params_single(bd)
                                };
                                if use_no_round {
                                    cp.use_dist_wtd_comp_avg = 1;
                                    cp.fwd_offset = 9;
                                    cp.bck_offset = 7;
                                }
                                // SAFETY: input_buf + BORDER has 16-sample horizontal margins on every row,
                                // and pred/dsta are padded to multiples of 8 columns.
                                unsafe {
                                    av1_highbd_warp_affine_c(
                                        mat.as_ptr(),
                                        input_buf.as_ptr().add(BORDER as usize),
                                        W,
                                        H,
                                        STRIDE,
                                        pred.as_mut_ptr(),
                                        32,
                                        32,
                                        out_w,
                                        out_h,
                                        out_w,
                                        sub_x,
                                        sub_y,
                                        bd,
                                        &mut cp,
                                        alpha,
                                        beta,
                                        gamma,
                                        delta,
                                    );
                                }
                            }
                            let count = (out_w * out_h) as usize;
                            h_hbd.update_u16_le(&pred[..count]);
                            if use_no_round {
                                h_hbd.update_u16_le(&dsta[..count]);
                            }
                        }
                    }
                }
            }
        }
        rec.record_scalar("warp/affine_hbd", h_hbd.finalize_hex());
    }
}

fn run_kmeans(rec: &mut GoldenRecorder) {
    // Matches upstream/aom/test/av1_k_means_test.cc (kValidBlockSize: 8x8..64x64).
    const NS: [i32; 6] = [64, 128, 256, 512, 1024, 4096];
    {
        let mut rnd = ACMRandom::new();
        let mut data = [0i16; 4096];
        let mut centroids = [0i16; 8];
        let mut indices = [0u8; 4096];
        for v in data.iter_mut() {
            *v = (rnd.rand8() as i16) << 4;
        }
        for c in centroids.iter_mut() {
            *c = (rnd.rand8() as i16) << 4;
        }
        let mut h = Sha256::new();
        for &n in &NS {
            for k in 2..=8 {
                let mut dist = 0i64;
                // SAFETY: data/indices hold 4096 >= n elements; centroids holds 8 >= k.
                unsafe {
                    av1_calc_indices_dim1_c(
                        data.as_ptr(),
                        centroids.as_ptr(),
                        indices.as_mut_ptr(),
                        &mut dist,
                        n,
                        k,
                    );
                }
                h.update_i64_val(dist);
                h.update(&indices[..n as usize]);
            }
        }
        rec.record_scalar("kmeans/calc_indices_dim1", h.finalize_hex());
    }
    {
        let mut rnd = ACMRandom::new();
        let mut data = vec![0i16; 4096 * 2];
        let mut centroids = [0i16; 16];
        let mut indices = [0u8; 4096];
        for v in data.iter_mut() {
            *v = (rnd.rand8() as i16) << 4;
        }
        for c in centroids.iter_mut() {
            *c = (rnd.rand8() as i16) << 4;
        }
        let mut h = Sha256::new();
        for &n in &NS {
            for k in 2..=8 {
                let mut dist = 0i64;
                // SAFETY: data holds 2*4096 >= 2*n, centroids holds 16 >= 2*k, indices holds 4096 >= n.
                unsafe {
                    av1_calc_indices_dim2_c(
                        data.as_ptr(),
                        centroids.as_ptr(),
                        indices.as_mut_ptr(),
                        &mut dist,
                        n,
                        k,
                    );
                }
                h.update_i64_val(dist);
                h.update(&indices[..n as usize]);
            }
        }
        rec.record_scalar("kmeans/calc_indices_dim2", h.finalize_hex());
    }
}

fn run_optical_flow(rec: &mut GoldenRecorder) {
    // Deterministic synthetic 64x64 texture + shifted reference frame (no external YUV fixture).
    const W: i32 = 64;
    const H: i32 = 64;
    const STRIDE: i32 = 64;
    let mut rnd = ACMRandom::new();
    let mut src = vec![0u8; (W * H) as usize];
    let mut ref_img = vec![0u8; (W * H) as usize];
    for y in 0..H {
        for x in 0..W {
            let base = (x * 5 + y * 3) & 0xff;
            let noise = (rnd.rand8() as i32 & 31) - 16;
            src[(y * STRIDE + x) as usize] = (base + noise).clamp(0, 255) as u8;
        }
    }
    // Shift reference by (+2, +1) with slight perturbation so Sobel/Lucas-Kanade iterates non-trivially.
    for y in 0..H {
        for x in 0..W {
            let sx = (x - 2).clamp(0, W - 1);
            let sy = (y - 1).clamp(0, H - 1);
            let delta = (rnd.rand8() as i32 & 7) - 3;
            let v = src[(sy * STRIDE + sx) as usize] as i32 + delta;
            ref_img[(y * STRIDE + x) as usize] = v.clamp(0, 255) as u8;
        }
    }
    let mut h = Sha256::new();
    for &(x, y) in &[(12, 12), (24, 20), (36, 28), (44, 40)] {
        let (mut u, mut v) = (0.0f64, 0.0f64);
        // SAFETY: (x, y) is well inside [8, W-16] x [8, H-16] for the 8x8 patch + Sobel border.
        unsafe {
            aom_compute_flow_at_point_c(
                src.as_ptr(),
                ref_img.as_ptr(),
                x,
                y,
                W,
                H,
                STRIDE,
                &mut u,
                &mut v,
            );
        }
        h.update_f64_le(&[u, v]);
    }
    rec.record_scalar("optical_flow/compute_flow_at_point", h.finalize_hex());
}

fn run_satd(rec: &mut GoldenRecorder) {
    let mut rnd = ACMRandom::new();
    let mut coeff32 = [0i32; 1024];
    let mut coeff16 = [0i16; 1024];
    let (mut h32, mut h16) = (Sha256::new(), Sha256::new());
    for &len in &[16, 64, 256, 1024] {
        for iter in 0..20 {
            for i in 0..len as usize {
                let v = if iter == 0 {
                    if i & 1 == 0 {
                        32767
                    } else {
                        -32767
                    }
                } else {
                    rnd.rand15_signed() as i32
                };
                coeff32[i] = v;
                coeff16[i] = v as i16;
            }
            // SAFETY: coeff32/coeff16 hold 1024 >= len elements.
            let s32 = unsafe { aom_satd_c(coeff32.as_ptr(), len) };
            let s16 = unsafe { aom_satd_lp_c(coeff16.as_ptr(), len) };
            h32.update_i32_val(s32);
            h16.update_i32_val(s16);
        }
    }
    rec.record_scalar("satd/satd", h32.finalize_hex());
    rec.record_scalar("satd/satd_lp", h16.finalize_hex());
}

fn run_cubic_rd(rec: &mut GoldenRecorder) {
    type CubicFn = unsafe extern "C-unwind" fn(*const f64, *const f64, f64, *mut f64);
    fn hash_cubic(func: CubicFn) -> String {
        let mut rnd = ACMRandom::new();
        let (mut p1, mut p2) = ([0f64; 4], [0f64; 4]);
        let mut out = [0f64; 2];
        let mut h = Sha256::new();
        let gen = |r: &mut ACMRandom, min: f64, max: f64| {
            min + (r.rand31() as f64 / ((1u32 << 31) - 1) as f64) * (max - min)
        };
        for _ in 0..500 {
            for i in 0..4 {
                p1[i] = gen(&mut rnd, 0.0, 4096.0);
                p2[i] = gen(&mut rnd, 0.0, 16.0);
            }
            let x = gen(&mut rnd, 0.0, 1.0);
            // SAFETY: p1/p2 hold 4 doubles, out holds 2 doubles.
            unsafe { func(p1.as_ptr(), p2.as_ptr(), x, out.as_mut_ptr()) };
            h.update_f64_le(&out);
        }
        h.finalize_hex()
    }

    let scalar = hash_cubic(av1_interp_cubic_rate_dist_c);
    #[cfg_attr(target_arch = "aarch64", allow(unused_mut))]
    let mut simd = Vec::new();
    #[cfg(target_arch = "x86_64")]
    if std::is_x86_feature_detected!("sse2") {
        simd.push(("sse2", hash_cubic(av1_interp_cubic_rate_dist_sse2)));
    }
    rec.record_exact("model_rd/interp_cubic_rate_dist", scalar, &simd);
}

fn run_round_shift_array(rec: &mut GoldenRecorder) {
    type RoundShiftFn = unsafe extern "C-unwind" fn(*mut i32, i32, i32);
    const WIDTHS: [i32; 5] = [4, 8, 16, 32, 64];
    const BITS: [i32; 9] = [-4, -3, -2, -1, 0, 1, 2, 3, 4];

    fn hash_round_shift(func: RoundShiftFn) -> String {
        let mut h = Sha256::new();
        for &w in &WIDTHS {
            for &bit in &BITS {
                let mut rnd = ACMRandom::new();
                let mut buf = Aligned32([0i32; 64]);
                for v in buf.0.iter_mut() {
                    *v = (rnd.rand31() / 16) as i32;
                }
                // SAFETY: buf holds 64 >= w elements.
                unsafe { func(buf.0.as_mut_ptr(), w, bit) };
                h.update_i32_le(&buf.0[..w as usize]);
            }
        }
        h.finalize_hex()
    }

    let scalar = hash_round_shift(av1_round_shift_array_c);
    let mut simd = Vec::new();
    #[cfg(target_arch = "aarch64")]
    simd.push(("neon", hash_round_shift(av1_round_shift_array_neon)));
    #[cfg(target_arch = "x86_64")]
    if std::is_x86_feature_detected!("sse4.1") {
        simd.push(("sse4.1", hash_round_shift(av1_round_shift_array_sse4_1)));
    }
    rec.record_exact("txfm/round_shift_array", scalar, &simd);
}

fn run_softmax_and_nn(rec: &mut GoldenRecorder) {
    // 1. Softmax (`av1_nn_softmax` and `av1_nn_fast_softmax_16_c` + SSE3 tolerance check)
    {
        let mut rng = ACMRandom::new();
        let mut input = [0f32; 16];
        for v in input.iter_mut() {
            *v = (rng.rand31() as f32 - (1u32 << 30) as f32) / (1u32 << 30) as f32;
        }
        let mut out_exact = [0f32; 16];
        let mut out_fast = [0f32; 16];
        // SAFETY: buffers hold 16 f32 values.
        unsafe {
            av1_nn_softmax(input.as_ptr(), out_exact.as_mut_ptr(), 16);
            av1_nn_fast_softmax_16_c(input.as_ptr(), out_fast.as_mut_ptr());
        }
        let mut h_exact = Sha256::new();
        h_exact.update_f32_le(&out_exact);
        rec.record_scalar("ml/nn_softmax", h_exact.finalize_hex());

        let mut h_fast = Sha256::new();
        h_fast.update_f32_le(&out_fast);
        rec.record_scalar("ml/nn_fast_softmax_16", h_fast.finalize_hex());

        #[cfg(target_arch = "x86_64")]
        if std::arch::is_x86_feature_detected!("sse3") {
            let mut out_sse3 = [0f32; 16];
            // SAFETY: buffers hold 16 f32 values.
            unsafe { av1_nn_fast_softmax_16_sse3(input.as_ptr(), out_sse3.as_mut_ptr()) };
            for i in 0..16 {
                let diff = (out_sse3[i] - out_exact[i]).abs();
                if out_exact[i] < 5e-3 {
                    assert!(out_sse3[i] <= 5e-3, "fast_softmax_16_sse3 near-zero mismatch");
                } else {
                    assert!(
                        diff / out_exact[i] <= 5e-2 && diff <= 5e-3,
                        "fast_softmax_16_sse3 tolerance exceeded at {i}"
                    );
                }
            }
            rec.note_simd_tolerance_check();
        }
    }

    // 2. NN predict (`av1_nn_predict_c`, plus NEON / SSE3 / AVX2 tolerance check)
    {
        const MAX_LAYERS: usize = 10;
        const MAX_NODES: usize = 128;
        const MAX_NODES2: usize = MAX_NODES * MAX_NODES;
        const SHAPES: [(i32, i32, i32, &[i32]); 6] = [
            (37, 1, 2, &[16, 24]),
            (24, 24, 1, &[12]),
            (10, 16, 1, &[64]),
            (8, 1, 0, &[0]),
            (9, 3, 1, &[32]),
            (4, 4, 1, &[8]),
        ];
        let rand_f32 = |r: &mut ACMRandom| (r.rand31() as f32 - (1u32 << 30) as f32) / (1u32 << 31) as f32;

        let mut weights_buf = vec![0f32; MAX_NODES2 * (MAX_LAYERS + 1)];
        let mut bias_buf = vec![0f32; MAX_NODES * (MAX_LAYERS + 1)];
        let mut rng = ACMRandom::new();
        let mut h = Sha256::new();

        type NnFn = unsafe extern "C-unwind" fn(*const f32, *const NN_CONFIG, i32, *mut f32);
        let mut simd_fns: Vec<NnFn> = Vec::new();
        #[cfg(target_arch = "aarch64")]
        simd_fns.push(av1_nn_predict_neon);
        #[cfg(target_arch = "x86_64")]
        {
            if std::arch::is_x86_feature_detected!("sse3") {
                simd_fns.push(av1_nn_predict_sse3);
            }
            if std::arch::is_x86_feature_detected!("avx2") {
                simd_fns.push(av1_nn_predict_avx2);
            }
        }

        for &(num_inputs, num_outputs, num_hidden_layers, hidden) in &SHAPES {
            // SAFETY: NN_CONFIG is a plain C struct of ints and pointers.
            let mut cfg: NN_CONFIG = unsafe { core::mem::zeroed() };
            cfg.num_inputs = num_inputs;
            cfg.num_outputs = num_outputs;
            cfg.num_hidden_layers = num_hidden_layers;
            for (i, &n) in hidden.iter().enumerate() {
                cfg.num_hidden_nodes[i] = n;
            }
            for i in 0..=MAX_LAYERS {
                // SAFETY: pointers stay within weights_buf and bias_buf.
                cfg.weights[i] = unsafe { weights_buf.as_mut_ptr().add(i * MAX_NODES2) };
                cfg.bias[i] = unsafe { bias_buf.as_mut_ptr().add(i * MAX_NODES) };
            }
            let mut inputs = [0f32; MAX_NODES];
            let mut out_ref = [0f32; MAX_NODES];
            let mut out_simd = [0f32; MAX_NODES];
            for _ in 0..4 {
                for v in inputs[..num_inputs as usize].iter_mut() {
                    *v = rand_f32(&mut rng);
                }
                for layer in 0..=num_hidden_layers as usize {
                    let prev = if layer == 0 {
                        num_inputs as usize
                    } else {
                        hidden[layer - 1] as usize
                    };
                    let next = if layer == num_hidden_layers as usize {
                        num_outputs as usize
                    } else {
                        hidden[layer] as usize
                    };
                    for node in 0..next {
                        bias_buf[layer * MAX_NODES + node] = rand_f32(&mut rng);
                    }
                    for w in 0..(prev * next) {
                        weights_buf[layer * MAX_NODES2 + w] = rand_f32(&mut rng);
                    }
                }
                // SAFETY: cfg pointers reference valid buffers for all configured layers.
                unsafe { av1_nn_predict_c(inputs.as_ptr(), &cfg, 0, out_ref.as_mut_ptr()) };
                h.update_f32_le(&out_ref[..num_outputs as usize]);

                for &sf in &simd_fns {
                    // SAFETY: as above.
                    unsafe { sf(inputs.as_ptr(), &cfg, 0, out_simd.as_mut_ptr()) };
                    for node in 0..num_outputs as usize {
                        if out_ref[node] < 1e-3 {
                            assert!(out_simd[node] <= 1e-3, "nn_predict SIMD near-zero mismatch");
                        } else {
                            let rel = ((out_ref[node] - out_simd[node]) / out_ref[node]).abs();
                            assert!(rel <= 1e-3, "nn_predict SIMD relative error {rel}");
                        }
                    }
                    rec.note_simd_tolerance_check();
                }
            }
        }
        rec.record_scalar("ml/nn_predict", h.finalize_hex());
    }

    // 3. CNN convolve (`av1_cnn_convolve_no_maxpool_padding_valid_c`, plus NEON / AVX2 tolerance)
    {
        const HEADER: &str =
            include_str!("../../../../upstream/aom/av1/encoder/partition_cnn_weights.h");
        const OUTPUT_NUM: [i32; 5] = [-1, 3, 2, 1, 0];
        let define = |name: &str| -> i32 {
            let key = format!("#define {name} ");
            let line = HEADER.lines().find(|l| l.starts_with(&key)).expect(name);
            line[key.len()..].trim().parse().expect(name)
        };
        let table = |name: &str| -> Vec<f32> {
            let start = HEADER
                .find(&format!("static const float {name}[] = {{"))
                .expect(name);
            let body = &HEADER[start..];
            let body = &body[body.find('{').unwrap() + 1..body.find("};").unwrap()];
            body.split(',')
                .map(str::trim)
                .filter(|v| !v.is_empty())
                .map(|v| v.trim_end_matches('f').parse::<f32>().expect(name))
                .collect()
        };
        let tables: Vec<(Vec<f32>, Vec<f32>)> = (0..5)
            .map(|layer| {
                (
                    table(&format!("av1_intra_mode_cnn_partition_cnn_layer_{layer}_kernel")),
                    table(&format!("av1_intra_mode_cnn_partition_cnn_layer_{layer}_bias")),
                )
            })
            .collect();
        let configs: Vec<CNN_LAYER_CONFIG> = (0..5)
            .map(|layer| {
                // SAFETY: CNN_LAYER_CONFIG is a plain C struct.
                let mut cfg: CNN_LAYER_CONFIG = unsafe { core::mem::zeroed() };
                cfg.in_channels = define(&format!("CNN_LAYER_{layer}_IN_CH"));
                cfg.filter_width = define(&format!("CNN_LAYER_{layer}_WIDTH"));
                cfg.filter_height = define(&format!("CNN_LAYER_{layer}_WIDTH"));
                cfg.out_channels = define(&format!("CNN_LAYER_{layer}_OUT_CH"));
                cfg.skip_width = define(&format!("CNN_LAYER_{layer}_HORZ_STRIDE"));
                cfg.skip_height = define(&format!("CNN_LAYER_{layer}_VERT_STRIDE"));
                cfg.weights = tables[layer].0.as_ptr();
                cfg.bias = tables[layer].1.as_ptr();
                cfg.pad = PADDING_VALID as _;
                cfg.activation = RELU as _;
                cfg.output_num = OUTPUT_NUM[layer];
                cfg
            })
            .collect();

        let mut rng = ACMRandom::new();
        let (mut in_w, mut in_h) = (65, 65);
        let mut h = Sha256::new();
        for cfg in &configs {
            let (mut out_w, mut out_h) = (0, 0);
            // SAFETY: valid layer config.
            unsafe { av1_find_cnn_layer_output_size(in_h, in_w, cfg, &mut out_w, &mut out_h) };
            let in_size = (in_w * in_h) as usize;
            let out_size = (out_w * out_h) as usize;
            let mut in_data = vec![0f32; in_size * cfg.in_channels as usize];
            for v in in_data.iter_mut() {
                *v = (rng.rand31() as f32 - (1u32 << 30) as f32) / (1u32 << 31) as f32;
            }
            let mut in_ptrs: Vec<*const f32> = in_data.chunks(in_size).map(|c| c.as_ptr()).collect();
            let mut out_ref = vec![0f32; out_size * cfg.out_channels as usize];
            let mut out_ref_ptrs: Vec<*mut f32> =
                out_ref.chunks_mut(out_size).map(|c| c.as_mut_ptr()).collect();
            let cstep = cfg.in_channels * cfg.out_channels;
            // SAFETY: input/output planes match layer dimensions.
            unsafe {
                av1_cnn_convolve_no_maxpool_padding_valid_c(
                    in_ptrs.as_mut_ptr(),
                    in_w,
                    in_h,
                    in_w,
                    cfg,
                    out_ref_ptrs.as_mut_ptr(),
                    out_w,
                    0,
                    cstep,
                    1,
                );
            }
            h.update_f32_le(&out_ref);

            let check_simd = |out_mod: &[f32]| {
                for (&r, &m) in out_ref.iter().zip(out_mod.iter()) {
                    if r < 1e-3 {
                        assert!(m <= 1e-3, "CNN SIMD near-zero mismatch: {r} vs {m}");
                    } else {
                        let rel = ((r - m) / r).abs();
                        assert!(rel <= 1e-3, "CNN SIMD relative error {rel}");
                    }
                }
            };
            #[cfg(target_arch = "aarch64")]
            {
                let mut out_mod = vec![0f32; out_size * cfg.out_channels as usize];
                let mut out_mod_ptrs: Vec<*mut f32> =
                    out_mod.chunks_mut(out_size).map(|c| c.as_mut_ptr()).collect();
                // SAFETY: input/output planes match layer dimensions.
                unsafe {
                    av1_cnn_convolve_no_maxpool_padding_valid_neon(
                        in_ptrs.as_mut_ptr(),
                        in_w,
                        in_h,
                        in_w,
                        cfg,
                        out_mod_ptrs.as_mut_ptr(),
                        out_w,
                        0,
                        cstep,
                        1,
                    );
                }
                check_simd(&out_mod);
                rec.note_simd_tolerance_check();
            }
            #[cfg(target_arch = "x86_64")]
            if std::arch::is_x86_feature_detected!("avx2") {
                let mut out_mod = vec![0f32; out_size * cfg.out_channels as usize];
                let mut out_mod_ptrs: Vec<*mut f32> =
                    out_mod.chunks_mut(out_size).map(|c| c.as_mut_ptr()).collect();
                // SAFETY: input/output planes match layer dimensions.
                unsafe {
                    av1_cnn_convolve_no_maxpool_padding_valid_avx2(
                        in_ptrs.as_mut_ptr(),
                        in_w,
                        in_h,
                        in_w,
                        cfg,
                        out_mod_ptrs.as_mut_ptr(),
                        out_w,
                        0,
                        cstep,
                        1,
                    );
                }
                check_simd(&out_mod);
                rec.note_simd_tolerance_check();
            }
            in_w = out_w;
            in_h = out_h;
        }
        rec.record_scalar("ml/cnn_convolve_padding_valid", h.finalize_hex());
    }
}

pub(crate) fn run(rec: &mut GoldenRecorder) {
    run_blend_mask(rec);
    run_warp_affine(rec);
    run_kmeans(rec);
    run_optical_flow(rec);
    run_satd(rec);
    run_cubic_rd(rec);
    run_round_shift_array(rec);
    run_softmax_and_nn(rec);
}
