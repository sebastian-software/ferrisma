//! Rust port of the portable libaom 3.15.2 codec, configured without VMAF
//! tuning (ADR 0057).
//!
//! The modules follow the C units. They share the C-ABI types in [`types`];
//! the types of one side alone are in `av1::encoder::types` and
//! `av1::decoder::types`. [`raw`] is the C API for callers outside the crate.
//!
//! # Safety
//! Pointer validity, record/buffer alignment, allocation extent, ownership,
//! callbacks, error state, and thread synchronization follow the original
//! headers in `upstream/aom`. These entry points retain those unsafe caller
//! contracts.
#![cfg_attr(libavif_rs_asan, feature(sanitize))]
// Names follow the C source.
#![allow(non_camel_case_types, non_snake_case, non_upper_case_globals)]
// C2Rust left declarations with a placeholder value and unused variables in
// functions that nobody has rewritten yet.
#![allow(
    unused_assignments,
    unused_variables,
    unpredictable_function_pointer_comparisons
)]

#[cfg(panic = "abort")]
compile_error!("libaom's mapped nonlocal error handling requires panic=unwind");

#[cfg(not(any(feature = "encode", feature = "decode")))]
compile_error!("ferrisma-libaom requires at least one of the `encode` or `decode` features");

#[cfg(not(any(
    all(
        target_os = "macos",
        target_arch = "aarch64",
        target_endian = "little",
        target_pointer_width = "64",
    ),
    all(
        target_os = "linux",
        any(target_arch = "x86_64", target_arch = "aarch64"),
        any(target_env = "gnu", target_env = "musl"),
        target_endian = "little",
        target_pointer_width = "64",
    ),
    all(
        target_os = "windows",
        target_arch = "x86_64",
        target_env = "msvc",
        target_endian = "little",
        target_pointer_width = "64",
    ),
)))]
compile_error!(
    "ferrisma-libaom supports aarch64-apple-darwin, x86_64/aarch64-unknown-linux-gnu, x86_64/aarch64-unknown-linux-musl, and x86_64-pc-windows-msvc"
);

#[warn(
    unused_assignments,
    unused_variables,
    unpredictable_function_pointer_comparisons
)]
pub(crate) mod fast_paths;
#[warn(
    unused_assignments,
    unused_variables,
    unpredictable_function_pointer_comparisons
)]
mod jump;
#[warn(
    unused_assignments,
    unused_variables,
    unpredictable_function_pointer_comparisons
)]
mod platform;
// `tools/x86_c2r` prints some of the x86 kernels from the C files.
#[cfg_attr(
    target_arch = "x86_64",
    allow(unused_braces, unused_imports, unused_mut)
)]
pub mod simd;
#[cfg(feature = "port-macro-tests")]
mod test_macros;

// The modules below follow the C units. One source serves every build profile
// and target (ADR 0063): target differences are `cfg(target_arch)` items,
// Debug-only C code is `cfg(debug_assertions)`.
/// The types and constants that more than one module uses, by C header.
#[path = "libaom/types.rs"]
pub mod types;

#[path = "libaom/aom/src"]
pub mod aom {
    pub mod aom_codec;
    #[cfg(feature = "decode")]
    pub mod aom_decoder;
    pub mod aom_encoder;
    pub mod aom_image;
    pub mod aom_integer;
}

#[path = "libaom/aom_dsp"]
pub mod aom_dsp {
    pub mod aom_convolve;
    pub(crate) mod aom_dsp_common;
    pub mod aom_dsp_rtcd;
    pub mod avg;
    pub mod binary_codes_reader;
    pub mod binary_codes_writer;
    pub mod bitreader;
    pub mod bitreader_buffer;
    pub mod bitwriter;
    pub mod bitwriter_buffer;
    pub mod blend_a64_hmask;
    pub mod blend_a64_mask;
    pub mod blend_a64_vmask;
    pub mod blk_sse_sum;
    pub mod entcode;
    pub mod entdec;
    pub mod entenc;
    pub mod fft;
    pub mod fwd_txfm;
    pub mod grain_table;
    pub mod intrapred;
    pub mod loopfilter;
    pub(crate) mod mathutils;
    pub mod noise_model;
    pub mod noise_util;
    pub mod odintrin;
    pub(crate) mod prob;
    pub mod psnr;
    pub mod pyramid;
    pub mod quantize;
    pub(crate) mod recenter;
    pub mod sad;
    pub mod sad_av1;
    pub mod sse;
    pub mod ssim;
    pub mod subtract;
    pub mod sum_squares;
    pub mod variance;

    pub mod flow_estimation {
        pub mod corner_detect;
        pub mod corner_match;
        pub mod disflow;
        pub mod flow_estimation;
        pub mod ransac;
    }
}

#[path = "libaom/aom_mem"]
pub mod aom_mem {
    pub mod aom_mem;
}

#[path = "libaom/aom_ports"]
pub mod aom_ports {
    pub(crate) mod bitops;
    pub(crate) mod mem;
    pub(crate) mod mem_ops;
    #[cfg(target_arch = "x86_64")]
    pub(crate) mod x86;
}

#[path = "libaom/aom_scale"]
pub mod aom_scale {
    pub mod aom_scale_rtcd;

    pub mod generic {
        pub mod yv12config;
        pub mod yv12extend;
    }
}

#[path = "libaom/aom_util"]
pub mod aom_util {
    pub mod aom_thread;
}

#[path = "libaom/av1"]
pub mod av1 {
    pub mod arg_defs;
    #[cfg(feature = "encode")]
    pub mod av1_cx_iface;
    #[cfg(feature = "decode")]
    pub mod av1_dx_iface;
    pub(crate) mod av1_iface_common;

    pub mod common {
        pub mod alloccommon;
        pub(crate) mod av1_common_int;
        pub mod av1_inv_txfm1d;
        pub mod av1_inv_txfm2d;
        pub mod av1_loopfilter;
        pub mod av1_rtcd;
        pub mod av1_txfm;
        pub mod blockd;
        pub mod cdef;
        pub mod cdef_block;
        pub mod cfl;
        pub(crate) mod common;
        pub mod common_data;
        pub mod convolve;
        pub mod debugmodes;
        pub mod entropy;
        pub mod entropymode;
        pub mod entropymv;
        pub(crate) mod filter;
        pub mod frame_buffers;
        pub mod idct;
        pub(crate) mod mv;
        pub mod mvref_common;
        pub(crate) mod obmc;
        pub mod obu_util;
        pub mod pred_common;
        pub mod quant_common;
        pub mod reconinter;
        pub mod reconintra;
        pub mod resize;
        pub mod restoration;
        pub mod scale;
        pub mod scan;
        pub mod seg_common;
        pub mod thread_common;
        pub mod tile_common;
        pub mod timing;
        pub mod txb_common;
        pub mod warped_motion;
    }

    pub mod decoder {
        #[cfg(feature = "decode")]
        pub mod decodeframe;
        #[cfg(feature = "decode")]
        pub mod decodemv;
        #[cfg(feature = "decode")]
        pub mod decoder;
        #[cfg(feature = "decode")]
        pub mod decodetxb;
        #[cfg(feature = "decode")]
        pub mod detokenize;
        #[cfg(feature = "decode")]
        pub mod grain_synthesis;
        #[cfg(feature = "decode")]
        pub mod obu;
        pub mod types;
    }

    pub mod encoder {
        pub mod allintra_vis;
        pub mod aq_complexity;
        pub mod aq_cyclicrefresh;
        pub mod aq_variance;
        pub mod av1_ext_ratectrl;
        pub mod av1_fwd_txfm1d;
        pub mod av1_fwd_txfm2d;
        pub mod av1_noise_estimate;
        pub mod av1_quantize;
        pub mod bitstream;
        pub(crate) mod block;
        pub mod cnn;
        pub mod compound_type;
        pub mod context_tree;
        pub mod cost;
        pub mod dwt;
        pub mod encode_strategy;
        pub mod encodeframe;
        pub mod encodeframe_utils;
        pub mod encodemb;
        pub mod encodemv;
        pub mod encoder;
        pub(crate) mod encoder_alloc;
        pub mod encoder_utils;
        pub mod encodetxb;
        pub mod ethread;
        pub mod extend;
        pub mod external_partition;
        pub mod firstpass;
        pub mod global_motion;
        pub mod global_motion_facade;
        pub mod gop_structure;
        pub mod hash;
        pub mod hash_motion;
        pub mod hybrid_fwd_txfm;
        pub mod interp_search;
        pub mod intra_mode_search;
        pub(crate) mod intra_mode_search_utils;
        pub mod level;
        pub mod lookahead;
        pub mod mcomp;
        pub mod ml;
        pub(crate) mod model_rd;
        pub mod motion_search_facade;
        pub mod mv_prec;
        pub mod nonrd_opt;
        pub mod nonrd_pickmode;
        pub mod palette;
        pub mod partition_search;
        pub mod partition_strategy;
        pub mod pass2_strategy;
        pub mod pickcdef;
        pub mod picklpf;
        pub mod pickrst;
        pub(crate) mod random;
        pub mod ratectrl;
        pub(crate) mod rc_utils;
        pub mod rd;
        pub mod rdopt;
        pub(crate) mod rdopt_utils;
        pub mod reconinter_enc;
        pub mod segmentation;
        pub mod speed_features;
        pub mod superres_scale;
        pub mod svc_layercontext;
        pub mod temporal_filter;
        pub mod tokenize;
        pub mod tpl_model;
        pub mod tx_search;
        pub mod txb_rdopt;
        pub(crate) mod txb_rdopt_utils;
        pub mod types;
        pub mod var_based_part;
        pub mod wedge_utils;
    }
}

#[path = "libaom/common"]
pub mod common {
    pub mod args_helper;
}

#[path = "libaom/generated"]
pub mod generated {
    pub mod config {
        pub mod aom_config;
    }

    pub mod gen_src {
        pub mod aom_av1_no_op;
        pub mod aom_dsp_no_op;
    }
}

#[path = "libaom/third_party"]
pub mod third_party {
    pub mod fastfeat {
        pub mod fast;
        pub mod fast_9;
        pub mod nonmax;
    }

    pub mod vector {
        pub mod vector;
    }
}

/// Raw original API with one nominal Rust representation for public records.
pub mod raw {
    include!("api.rs");
}

#[cfg(test)]
mod fast_paths_tests {
    use core::mem::MaybeUninit;

    use crate::av1::encoder::types::PixelLevelGradientInfo;
    use crate::fast_paths;

    fn ref_hist_bin_idx(dx: i32, dy: i32) -> i8 {
        const THRESHOLDS: [i32; 31] = [
            -1_334_015, -441_798, -261_605, -183_158, -138_560, -109_331, -88_359, -72_303,
            -59_392, -48_579, -39_272, -30_982, -23_445, -16_400, -9_715, -3_194, 3_227, 9_748,
            16_433, 23_478, 31_015, 39_305, 48_611, 59_425, 72_336, 88_392, 109_364, 138_593,
            183_191, 261_638, 441_831,
        ];
        let ratio = (dy << 16) / dx;
        let mut lo = 0usize;
        let mut hi = 31usize;
        while lo < hi {
            let mid = (lo + hi) / 2;
            if ratio > THRESHOLDS[mid] {
                lo = mid + 1;
            } else {
                hi = mid;
            }
        }
        lo as i8
    }

    fn ref_gradient_sb<T: Copy + Into<i32>>(
        src: &[T],
        stride: usize,
        sb_width: usize,
        sb_height: usize,
        sentinel: PixelLevelGradientInfo,
    ) -> Vec<PixelLevelGradientInfo> {
        let mut out = vec![sentinel; sb_width * sb_height];
        if sb_width < 3 || sb_height < 3 {
            return out;
        }
        for r in 1..(sb_height - 1) {
            for c in 1..(sb_width - 1) {
                let pl: i32 = src[(r - 1) * stride + (c - 1)].into();
                let pm: i32 = src[(r - 1) * stride + c].into();
                let pr: i32 = src[(r - 1) * stride + (c + 1)].into();
                let cl: i32 = src[r * stride + (c - 1)].into();
                let cr: i32 = src[r * stride + (c + 1)].into();
                let nl: i32 = src[(r + 1) * stride + (c - 1)].into();
                let nm: i32 = src[(r + 1) * stride + c].into();
                let nr: i32 = src[(r + 1) * stride + (c + 1)].into();
                let dx = (pr + 2 * cr + nr) - (pl + 2 * cl + nl);
                let dy = (nl + 2 * nm + nr) - (pl + 2 * pm + pr);
                out[r * sb_width + c] = PixelLevelGradientInfo {
                    abs_dx_abs_dy_sum: (dx.abs() + dy.abs()) as u16,
                    hist_bin_idx: if dx != 0 {
                        ref_hist_bin_idx(dx, dy)
                    } else {
                        -1
                    },
                    is_dx_zero: dx == 0,
                };
            }
        }
        out
    }

    fn assume_grad_init(
        buf: &[MaybeUninit<PixelLevelGradientInfo>],
    ) -> Vec<PixelLevelGradientInfo> {
        // SAFETY: tests pre-initialize every slot with `sentinel`.
        buf.iter().map(|m| unsafe { m.assume_init() }).collect()
    }

    fn assert_grad_eq(
        got: &[PixelLevelGradientInfo],
        expected: &[PixelLevelGradientInfo],
        ctx: &str,
    ) {
        assert_eq!(got.len(), expected.len(), "{ctx}: length mismatch");
        for (idx, (g, e)) in got.iter().zip(expected.iter()).enumerate() {
            assert_eq!(
                (g.abs_dx_abs_dy_sum, g.hist_bin_idx, g.is_dx_zero),
                (e.abs_dx_abs_dy_sum, e.hist_bin_idx, e.is_dx_zero),
                "{ctx}: mismatch at index {idx}"
            );
        }
    }

    #[test]
    fn compute_gradient_info_sb_u8_and_u16_direct_buffer_parity() {
        let sentinel = PixelLevelGradientInfo {
            abs_dx_abs_dy_sum: 0xBEEF,
            hist_bin_idx: 77,
            is_dx_zero: true,
        };

        // Degenerate dimensions (< 3) must leave every sentinel untouched.
        for &(sw, sh, st) in &[(0usize, 0usize, 0usize), (2, 8, 16), (8, 2, 16), (2, 2, 4)] {
            let src8 = vec![123u8; sh.saturating_mul(st).max(1)];
            let src16 = vec![2048u16; sh.saturating_mul(st).max(1)];
            let expected = vec![sentinel; sw * sh];

            let mut out8 = vec![MaybeUninit::new(sentinel); sw * sh];
            fast_paths::compute_gradient_info_sb_u8(&src8, st, sw, sh, &mut out8);
            assert_grad_eq(&assume_grad_init(&out8), &expected, "u8 small");

            let mut out16 = vec![MaybeUninit::new(sentinel); sw * sh];
            fast_paths::compute_gradient_info_sb_u16(&src16, st, sw, sh, &mut out16);
            assert_grad_eq(&assume_grad_init(&out16), &expected, "u16 small");

            #[cfg(target_arch = "x86_64")]
            if std::arch::is_x86_feature_detected!("avx2") {
                let mut out8_avx = vec![MaybeUninit::new(sentinel); sw * sh];
                let mut out16_avx = vec![MaybeUninit::new(sentinel); sw * sh];
                unsafe {
                    fast_paths::compute_gradient_info_sb_u8_avx2(&src8, st, sw, sh, &mut out8_avx);
                    fast_paths::compute_gradient_info_sb_u16_avx2(
                        &src16,
                        st,
                        sw,
                        sh,
                        &mut out16_avx,
                    );
                }
                assert_grad_eq(&assume_grad_init(&out8_avx), &expected, "u8 avx2 small");
                assert_grad_eq(&assume_grad_init(&out16_avx), &expected, "u16 avx2 small");
            }
        }

        // Non-trivial geometries with padded strides, constant patches (dx == 0, dy == 0),
        // horizontal/vertical edges (dx == 0, dy != 0 and dx != 0, dy == 0), and random values.
        for &(sw, sh, st) in &[
            (3usize, 3usize, 3usize),
            (5, 7, 13),
            (16, 16, 24),
            (32, 17, 64),
        ] {
            let mut src8 = vec![0u8; sh * st];
            let mut src16 = vec![0u16; sh * st];
            let mut s = ((sw as u64) << 16) ^ ((sh as u64) << 8) ^ (st as u64) ^ 0x1234_5678;
            for r in 0..sh {
                for c in 0..st {
                    s = s.wrapping_mul(6364136223846793005).wrapping_add(1);
                    let v8 = if r < 3 && c < 3 {
                        42 // flat patch: dx == 0, dy == 0
                    } else if c == sw / 2 || c + 1 == sw / 2 || c == (sw / 2).saturating_add(1) {
                        (r * 37) as u8 // vertical ramp: dx == 0, dy != 0
                    } else {
                        (s >> 56) as u8
                    };
                    let v16 = if r < 3 && c < 3 {
                        2048
                    } else if c == sw / 2 || c + 1 == sw / 2 || c == (sw / 2).saturating_add(1) {
                        ((r * 401) & 0x0fff) as u16
                    } else {
                        ((s >> 52) & 0x0fff) as u16
                    };
                    src8[r * st + c] = v8;
                    src16[r * st + c] = v16;
                }
            }

            let exp8 = ref_gradient_sb(&src8, st, sw, sh, sentinel);
            let exp16 = ref_gradient_sb(&src16, st, sw, sh, sentinel);

            let mut out8 = vec![MaybeUninit::new(sentinel); sw * sh];
            fast_paths::compute_gradient_info_sb_u8(&src8, st, sw, sh, &mut out8);
            assert_grad_eq(
                &assume_grad_init(&out8),
                &exp8,
                &format!("u8 {sw}x{sh} st={st}"),
            );

            let mut out16 = vec![MaybeUninit::new(sentinel); sw * sh];
            fast_paths::compute_gradient_info_sb_u16(&src16, st, sw, sh, &mut out16);
            assert_grad_eq(
                &assume_grad_init(&out16),
                &exp16,
                &format!("u16 {sw}x{sh} st={st}"),
            );

            #[cfg(target_arch = "x86_64")]
            if std::arch::is_x86_feature_detected!("avx2") {
                let mut out8_avx = vec![MaybeUninit::new(sentinel); sw * sh];
                let mut out16_avx = vec![MaybeUninit::new(sentinel); sw * sh];
                unsafe {
                    fast_paths::compute_gradient_info_sb_u8_avx2(&src8, st, sw, sh, &mut out8_avx);
                    fast_paths::compute_gradient_info_sb_u16_avx2(
                        &src16,
                        st,
                        sw,
                        sh,
                        &mut out16_avx,
                    );
                }
                assert_grad_eq(
                    &assume_grad_init(&out8_avx),
                    &exp8,
                    &format!("u8 avx2 {sw}x{sh} st={st}"),
                );
                assert_grad_eq(
                    &assume_grad_init(&out16_avx),
                    &exp16,
                    &format!("u16 avx2 {sw}x{sh} st={st}"),
                );
            }
        }
    }

    #[test]
    fn direct_scalar_vs_dispatch_parity_including_zero_len_and_boundaries() {
        // Direct n == 0 check on all fast_paths entry points.
        let mut empty_qc: [MaybeUninit<i32>; 0] = [];
        let mut empty_dqc: [MaybeUninit<i32>; 0] = [];
        assert_eq!(
            fast_paths::quantize_fp_qmatrix(
                &[],
                &[],
                &[],
                &[],
                &mut empty_qc,
                &mut empty_dqc,
                [10, 20],
                [1000, 1000],
                [100, 100],
                0
            ),
            0
        );
        assert_eq!(
            fast_paths::highbd_quantize_fp_qmatrix(
                &[],
                &[],
                &[],
                &[],
                &mut empty_qc,
                &mut empty_dqc,
                [10, 20],
                [1000, 1000],
                [100, 100],
                0
            ),
            0
        );
        assert_eq!(
            fast_paths::quantize_b_qmatrix(
                &[],
                &[],
                &[],
                &[],
                &mut empty_qc,
                &mut empty_dqc,
                [10, 20],
                [10, 20],
                [1000, 1000],
                [1000, 1000],
                [100, 100],
                0
            ),
            0
        );
        assert_eq!(
            fast_paths::highbd_quantize_b_qmatrix(
                &[],
                &[],
                &[],
                &[],
                &mut empty_qc,
                &mut empty_dqc,
                [10, 20],
                [10, 20],
                [1000, 1000],
                [1000, 1000],
                [100, 100],
                0
            ),
            0
        );
        #[cfg(target_arch = "aarch64")]
        unsafe {
            assert_eq!(
                fast_paths::quantize_fp_qmatrix_neon(
                    &[],
                    &[],
                    &[],
                    &[],
                    &mut empty_qc,
                    &mut empty_dqc,
                    [10, 20],
                    [1000, 1000],
                    [100, 100],
                    0
                ),
                0
            );
            assert_eq!(
                fast_paths::highbd_quantize_fp_qmatrix_neon(
                    &[],
                    &[],
                    &[],
                    &[],
                    &mut empty_qc,
                    &mut empty_dqc,
                    [10, 20],
                    [1000, 1000],
                    [100, 100],
                    0
                ),
                0
            );
            assert_eq!(
                fast_paths::quantize_b_qmatrix_neon(
                    &[],
                    &[],
                    &[],
                    &[],
                    &mut empty_qc,
                    &mut empty_dqc,
                    [10, 20],
                    [10, 20],
                    [1000, 1000],
                    [1000, 1000],
                    [100, 100],
                    0
                ),
                0
            );
            assert_eq!(
                fast_paths::highbd_quantize_b_qmatrix_neon(
                    &[],
                    &[],
                    &[],
                    &[],
                    &mut empty_qc,
                    &mut empty_dqc,
                    [10, 20],
                    [10, 20],
                    [1000, 1000],
                    [1000, 1000],
                    [100, 100],
                    0
                ),
                0
            );
        }
        #[cfg(target_arch = "x86_64")]
        if std::arch::is_x86_feature_detected!("avx2") {
            unsafe {
                assert_eq!(
                    fast_paths::quantize_fp_qmatrix_avx2(
                        &[],
                        &[],
                        &[],
                        &[],
                        &mut empty_qc,
                        &mut empty_dqc,
                        [10, 20],
                        [1000, 1000],
                        [100, 100],
                        0
                    ),
                    0
                );
                assert_eq!(
                    fast_paths::highbd_quantize_fp_qmatrix_avx2(
                        &[],
                        &[],
                        &[],
                        &[],
                        &mut empty_qc,
                        &mut empty_dqc,
                        [10, 20],
                        [1000, 1000],
                        [100, 100],
                        0
                    ),
                    0
                );
                assert_eq!(
                    fast_paths::quantize_b_qmatrix_avx2(
                        &[],
                        &[],
                        &[],
                        &[],
                        &mut empty_qc,
                        &mut empty_dqc,
                        [10, 20],
                        [10, 20],
                        [1000, 1000],
                        [1000, 1000],
                        [100, 100],
                        0
                    ),
                    0
                );
                assert_eq!(
                    fast_paths::highbd_quantize_b_qmatrix_avx2(
                        &[],
                        &[],
                        &[],
                        &[],
                        &mut empty_qc,
                        &mut empty_dqc,
                        [10, 20],
                        [10, 20],
                        [1000, 1000],
                        [1000, 1000],
                        [100, 100],
                        0
                    ),
                    0
                );
            }
        }

        // Exact FAST_I32_COEFF_LIMIT boundaries, i32::MIN/MAX, and negative parameters (e.g. invert_quant).
        let coeff: Vec<i32> = vec![
            (1 << 21) - 1,
            1 << 21,
            -((1 << 21) - 1),
            -(1 << 21),
            i32::MIN,
            i32::MAX,
            0,
            -1,
            1,
            (1 << 21) - 1,
            1 << 21,
            -((1 << 21) - 1),
            -(1 << 21),
            i32::MIN,
            i32::MAX,
            -32768,
            32767,
            12345,
        ];
        let n = coeff.len();
        let qm: Vec<u8> = (0..n).map(|i| 16 + ((i * 29) as u8 % 240)).collect();
        let iqm: Vec<u8> = (0..n).map(|i| 16 + ((i * 53) as u8 % 240)).collect();
        let iscan: Vec<i16> = (0..n as i16).rev().collect();

        let param_sets: &[([i16; 2], [i16; 2], [i16; 2], [i16; 2], [i16; 2])] = &[
            (
                [120, 145],
                [88, 97],
                [-16384, -11231],
                [8192, 12288],
                [192, 240],
            ),
            (
                [-50, 100],
                [-30, 50],
                [-32768, 16384],
                [-4096, 8192],
                [-192, 240],
            ),
            ([0, 0], [0, 0], [0, -1], [0, -1], [0, 1]),
        ];

        for &(zbin, round, quant, qshift, dequant) in param_sets {
            for &ls in &[0i32, 1, 2] {
                for &highbd in &[false, true] {
                    let mut sc_qc = vec![MaybeUninit::new(0x5A5A_5A5Ai32); n];
                    let mut sc_dqc = vec![MaybeUninit::new(-0x3C3C_3C3Ci32); n];
                    let mut dp_qc = vec![MaybeUninit::new(0x5A5A_5A5Ai32); n];
                    let mut dp_dqc = vec![MaybeUninit::new(-0x3C3C_3C3Ci32); n];

                    let sc_eob = if highbd {
                        fast_paths::highbd_quantize_fp_qmatrix(
                            &coeff,
                            &qm,
                            &iqm,
                            &iscan,
                            &mut sc_qc,
                            &mut sc_dqc,
                            round,
                            quant,
                            dequant,
                            ls,
                        )
                    } else {
                        fast_paths::quantize_fp_qmatrix(
                            &coeff,
                            &qm,
                            &iqm,
                            &iscan,
                            &mut sc_qc,
                            &mut sc_dqc,
                            round,
                            quant,
                            dequant,
                            ls,
                        )
                    };
                    let sc_qc_v: Vec<i32> =
                        sc_qc.iter().map(|m| unsafe { m.assume_init() }).collect();
                    let sc_dqc_v: Vec<i32> =
                        sc_dqc.iter().map(|m| unsafe { m.assume_init() }).collect();

                    #[cfg(target_arch = "aarch64")]
                    {
                        let dp_eob = unsafe {
                            if highbd {
                                fast_paths::highbd_quantize_fp_qmatrix_neon(
                                    &coeff,
                                    &qm,
                                    &iqm,
                                    &iscan,
                                    &mut dp_qc,
                                    &mut dp_dqc,
                                    round,
                                    quant,
                                    dequant,
                                    ls,
                                )
                            } else {
                                fast_paths::quantize_fp_qmatrix_neon(
                                    &coeff,
                                    &qm,
                                    &iqm,
                                    &iscan,
                                    &mut dp_qc,
                                    &mut dp_dqc,
                                    round,
                                    quant,
                                    dequant,
                                    ls,
                                )
                            }
                        };
                        let dp_qc_v: Vec<i32> =
                            dp_qc.iter().map(|m| unsafe { m.assume_init() }).collect();
                        let dp_dqc_v: Vec<i32> =
                            dp_dqc.iter().map(|m| unsafe { m.assume_init() }).collect();
                        assert_eq!(
                            (dp_eob, &dp_qc_v, &dp_dqc_v),
                            (sc_eob, &sc_qc_v, &sc_dqc_v),
                            "fp scalar vs neon"
                        );
                    }
                    let _ = (&mut dp_qc, &mut dp_dqc);

                    #[cfg(target_arch = "x86_64")]
                    if std::arch::is_x86_feature_detected!("avx2") {
                        let mut avx_qc = vec![MaybeUninit::new(0x5A5A_5A5Ai32); n];
                        let mut avx_dqc = vec![MaybeUninit::new(-0x3C3C_3C3Ci32); n];
                        let avx_eob = unsafe {
                            if highbd {
                                fast_paths::highbd_quantize_fp_qmatrix_avx2(
                                    &coeff,
                                    &qm,
                                    &iqm,
                                    &iscan,
                                    &mut avx_qc,
                                    &mut avx_dqc,
                                    round,
                                    quant,
                                    dequant,
                                    ls,
                                )
                            } else {
                                fast_paths::quantize_fp_qmatrix_avx2(
                                    &coeff,
                                    &qm,
                                    &iqm,
                                    &iscan,
                                    &mut avx_qc,
                                    &mut avx_dqc,
                                    round,
                                    quant,
                                    dequant,
                                    ls,
                                )
                            }
                        };
                        let avx_qc_v: Vec<i32> =
                            avx_qc.iter().map(|m| unsafe { m.assume_init() }).collect();
                        let avx_dqc_v: Vec<i32> =
                            avx_dqc.iter().map(|m| unsafe { m.assume_init() }).collect();
                        assert_eq!(
                            (avx_eob, &avx_qc_v, &avx_dqc_v),
                            (sc_eob, &sc_qc_v, &sc_dqc_v),
                            "fp scalar vs avx2"
                        );
                    }

                    let mut sc_b_qc = vec![MaybeUninit::new(0x5A5A_5A5Ai32); n];
                    let mut sc_b_dqc = vec![MaybeUninit::new(-0x3C3C_3C3Ci32); n];
                    let mut dp_b_qc = vec![MaybeUninit::new(0x5A5A_5A5Ai32); n];
                    let mut dp_b_dqc = vec![MaybeUninit::new(-0x3C3C_3C3Ci32); n];

                    let sc_b_eob = if highbd {
                        fast_paths::highbd_quantize_b_qmatrix(
                            &coeff,
                            &qm,
                            &iqm,
                            &iscan,
                            &mut sc_b_qc,
                            &mut sc_b_dqc,
                            zbin,
                            round,
                            quant,
                            qshift,
                            dequant,
                            ls,
                        )
                    } else {
                        fast_paths::quantize_b_qmatrix(
                            &coeff,
                            &qm,
                            &iqm,
                            &iscan,
                            &mut sc_b_qc,
                            &mut sc_b_dqc,
                            zbin,
                            round,
                            quant,
                            qshift,
                            dequant,
                            ls,
                        )
                    };
                    let sc_b_qc_v: Vec<i32> =
                        sc_b_qc.iter().map(|m| unsafe { m.assume_init() }).collect();
                    let sc_b_dqc_v: Vec<i32> = sc_b_dqc
                        .iter()
                        .map(|m| unsafe { m.assume_init() })
                        .collect();

                    #[cfg(target_arch = "aarch64")]
                    {
                        let dp_b_eob = unsafe {
                            if highbd {
                                fast_paths::highbd_quantize_b_qmatrix_neon(
                                    &coeff,
                                    &qm,
                                    &iqm,
                                    &iscan,
                                    &mut dp_b_qc,
                                    &mut dp_b_dqc,
                                    zbin,
                                    round,
                                    quant,
                                    qshift,
                                    dequant,
                                    ls,
                                )
                            } else {
                                fast_paths::quantize_b_qmatrix_neon(
                                    &coeff,
                                    &qm,
                                    &iqm,
                                    &iscan,
                                    &mut dp_b_qc,
                                    &mut dp_b_dqc,
                                    zbin,
                                    round,
                                    quant,
                                    qshift,
                                    dequant,
                                    ls,
                                )
                            }
                        };
                        let dp_b_qc_v: Vec<i32> =
                            dp_b_qc.iter().map(|m| unsafe { m.assume_init() }).collect();
                        let dp_b_dqc_v: Vec<i32> = dp_b_dqc
                            .iter()
                            .map(|m| unsafe { m.assume_init() })
                            .collect();
                        assert_eq!(
                            (dp_b_eob, &dp_b_qc_v, &dp_b_dqc_v),
                            (sc_b_eob, &sc_b_qc_v, &sc_b_dqc_v),
                            "b scalar vs neon"
                        );
                    }
                    let _ = (&mut dp_b_qc, &mut dp_b_dqc);

                    #[cfg(target_arch = "x86_64")]
                    if std::arch::is_x86_feature_detected!("avx2") {
                        let mut avx_b_qc = vec![MaybeUninit::new(0x5A5A_5A5Ai32); n];
                        let mut avx_b_dqc = vec![MaybeUninit::new(-0x3C3C_3C3Ci32); n];
                        let avx_b_eob = unsafe {
                            if highbd {
                                fast_paths::highbd_quantize_b_qmatrix_avx2(
                                    &coeff,
                                    &qm,
                                    &iqm,
                                    &iscan,
                                    &mut avx_b_qc,
                                    &mut avx_b_dqc,
                                    zbin,
                                    round,
                                    quant,
                                    qshift,
                                    dequant,
                                    ls,
                                )
                            } else {
                                fast_paths::quantize_b_qmatrix_avx2(
                                    &coeff,
                                    &qm,
                                    &iqm,
                                    &iscan,
                                    &mut avx_b_qc,
                                    &mut avx_b_dqc,
                                    zbin,
                                    round,
                                    quant,
                                    qshift,
                                    dequant,
                                    ls,
                                )
                            }
                        };
                        let avx_b_qc_v: Vec<i32> = avx_b_qc
                            .iter()
                            .map(|m| unsafe { m.assume_init() })
                            .collect();
                        let avx_b_dqc_v: Vec<i32> = avx_b_dqc
                            .iter()
                            .map(|m| unsafe { m.assume_init() })
                            .collect();
                        assert_eq!(
                            (avx_b_eob, &avx_b_qc_v, &avx_b_dqc_v),
                            (sc_b_eob, &sc_b_qc_v, &sc_b_dqc_v),
                            "b scalar vs avx2"
                        );
                    }
                }
            }
        }
    }
}
