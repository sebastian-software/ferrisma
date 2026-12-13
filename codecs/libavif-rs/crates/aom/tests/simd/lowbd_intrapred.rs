// Supplementary transcription of upstream/aom/test/intrapred_test.cc
// (LowbdIntraPredTest.Bitexact, NEON instantiation
// LowbdIntraPredTestVectorNeon) for the 8-bit predictors of
// aom_dsp/arm/intrapred_neon.c and, on x86-64, the SSE2, SSSE3 and AVX2
// instantiations (LowbdIntraPredTestVector, LowbdIntraPredTestVectorSsse3 and
// LowbdIntraPredTestVectorAvx2) for aom_dsp/x86/intrapred_sse2.c,
// intrapred_ssse3.c and intrapred_avx2.c. The 24 SSE2 entries whose
// specialization exists only in aom_dsp/x86/intrapred_asm_sse2.asm (DC, DC_TOP,
// DC_LEFT, DC_128, V and H at 4x4, 8x8, 16x16 and 32x32) are not transcribed:
// the port keeps them on `_c` (working decision O4, 2026-11-13, delegated,
// revisable by the owner). Seed, iteration count (count_test_block =
// 100000), buffer layout (above_data + 16, stride 3 * width), edge fill
// (saturated first, then Rand16() & mask), bit depth (8), and the exact-match
// check follow the original. DISABLED_Speed is not transcribed.
#![cfg(any(target_arch = "aarch64", target_arch = "x86_64"))]
#[cfg(target_arch = "aarch64")]
use aom::simd::aom_dsp__arm__intrapred_neon::*;
#[cfg(target_arch = "x86_64")]
use aom::simd::{
    aom_dsp__x86__intrapred_avx2::*, aom_dsp__x86__intrapred_sse2::*,
    aom_dsp__x86__intrapred_ssse3::*,
};

use super::acm_random::ACMRandom;

type IntraPred = unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8);

const COUNT_TEST_BLOCK: usize = 100000;

struct IntraPredFunc {
    pred_fn: IntraPred,
    ref_fn: IntraPred,
    block_width: usize,
    block_height: usize,
    bit_depth: i32,
    name: &'static str,
}

#[repr(C, align(16))]
struct Aligned16<T>(T);

/// AV1IntraPredTest<IntraPred, uint8_t>::RunTest for one parameter. Returns
/// the number of blocks compared.
fn run_test(params: &IntraPredFunc) -> usize {
    // max block size is 64
    let mut left_col = Box::new(Aligned16([0u8; 2 * 64]));
    let mut above_data = Box::new(Aligned16([0u8; 2 * 64 + 64]));
    let mut dst = Box::new(Aligned16([0u8; 3 * 64 * 64]));
    let mut ref_dst = Box::new(Aligned16([0u8; 3 * 64 * 64]));

    let stride = params.block_width * 3;
    let mask = ((1i32 << params.bit_depth) - 1) as u16;
    let mut rnd = ACMRandom::with_seed(ACMRandom::deterministic_seed());
    let block_width = params.block_width;
    let block_height = params.block_height;
    let above_row = 16usize; // above_data + 16
    for i in 0..COUNT_TEST_BLOCK {
        // Fill edges with random data, try first with saturated values.
        for x in -1..=(block_width as isize * 2) {
            let idx = (above_row as isize + x) as usize;
            above_data.0[idx] = if i == 0 { mask as u8 } else { (rnd.rand16() & mask) as u8 };
        }
        for y in 0..block_height {
            left_col.0[y] = if i == 0 { mask as u8 } else { (rnd.rand16() & mask) as u8 };
        }
        // SAFETY: the buffers hold the largest (64x64) block at stride 3 * 64
        // plus the edge extents that the original test provides.
        unsafe {
            (params.ref_fn)(ref_dst.0.as_mut_ptr(), stride as isize, above_data.0.as_ptr().add(above_row),
                            left_col.0.as_ptr());
            (params.pred_fn)(dst.0.as_mut_ptr(), stride as isize, above_data.0.as_ptr().add(above_row),
                             left_col.0.as_ptr());
        }
        for y in 0..block_height {
            for x in 0..block_width {
                assert_eq!(ref_dst.0[x + y * stride], dst.0[x + y * stride],
                           "{} {}x{} bd {}: Failed on Test Case Number {} location: x = {} y = {}",
                           params.name, block_width, block_height, params.bit_depth, i, x, y);
            }
        }
    }
    COUNT_TEST_BLOCK
}

fn run_all(funcs: &[IntraPredFunc]) {
    let mut blocks = 0;
    for f in funcs {
        blocks += run_test(f);
    }
    eprintln!("{} parameter sets, {} blocks compared", funcs.len(), blocks);
}

extern "C-unwind" {
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_dc_predictor_4x4_c")]
    fn aom_dc_predictor_4x4_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_dc_predictor_4x8_c")]
    fn aom_dc_predictor_4x8_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_dc_predictor_4x16_c")]
    fn aom_dc_predictor_4x16_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_dc_predictor_8x4_c")]
    fn aom_dc_predictor_8x4_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_dc_predictor_8x8_c")]
    fn aom_dc_predictor_8x8_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_dc_predictor_8x16_c")]
    fn aom_dc_predictor_8x16_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_dc_predictor_8x32_c")]
    fn aom_dc_predictor_8x32_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_dc_predictor_16x4_c")]
    fn aom_dc_predictor_16x4_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_dc_predictor_16x8_c")]
    fn aom_dc_predictor_16x8_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_dc_predictor_16x16_c")]
    fn aom_dc_predictor_16x16_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_dc_predictor_16x32_c")]
    fn aom_dc_predictor_16x32_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_dc_predictor_16x64_c")]
    fn aom_dc_predictor_16x64_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_dc_predictor_32x8_c")]
    fn aom_dc_predictor_32x8_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_dc_predictor_32x16_c")]
    fn aom_dc_predictor_32x16_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_dc_predictor_32x32_c")]
    fn aom_dc_predictor_32x32_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_dc_predictor_32x64_c")]
    fn aom_dc_predictor_32x64_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_dc_predictor_64x16_c")]
    fn aom_dc_predictor_64x16_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_dc_predictor_64x32_c")]
    fn aom_dc_predictor_64x32_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_dc_predictor_64x64_c")]
    fn aom_dc_predictor_64x64_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_dc_top_predictor_4x4_c")]
    fn aom_dc_top_predictor_4x4_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_dc_top_predictor_4x8_c")]
    fn aom_dc_top_predictor_4x8_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_dc_top_predictor_4x16_c")]
    fn aom_dc_top_predictor_4x16_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_dc_top_predictor_8x4_c")]
    fn aom_dc_top_predictor_8x4_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_dc_top_predictor_8x8_c")]
    fn aom_dc_top_predictor_8x8_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_dc_top_predictor_8x16_c")]
    fn aom_dc_top_predictor_8x16_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_dc_top_predictor_8x32_c")]
    fn aom_dc_top_predictor_8x32_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_dc_top_predictor_16x4_c")]
    fn aom_dc_top_predictor_16x4_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_dc_top_predictor_16x8_c")]
    fn aom_dc_top_predictor_16x8_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_dc_top_predictor_16x16_c")]
    fn aom_dc_top_predictor_16x16_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_dc_top_predictor_16x32_c")]
    fn aom_dc_top_predictor_16x32_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_dc_top_predictor_16x64_c")]
    fn aom_dc_top_predictor_16x64_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_dc_top_predictor_32x8_c")]
    fn aom_dc_top_predictor_32x8_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_dc_top_predictor_32x16_c")]
    fn aom_dc_top_predictor_32x16_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_dc_top_predictor_32x32_c")]
    fn aom_dc_top_predictor_32x32_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_dc_top_predictor_32x64_c")]
    fn aom_dc_top_predictor_32x64_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_dc_top_predictor_64x16_c")]
    fn aom_dc_top_predictor_64x16_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_dc_top_predictor_64x32_c")]
    fn aom_dc_top_predictor_64x32_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_dc_top_predictor_64x64_c")]
    fn aom_dc_top_predictor_64x64_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_dc_left_predictor_4x4_c")]
    fn aom_dc_left_predictor_4x4_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_dc_left_predictor_4x8_c")]
    fn aom_dc_left_predictor_4x8_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_dc_left_predictor_4x16_c")]
    fn aom_dc_left_predictor_4x16_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_dc_left_predictor_8x4_c")]
    fn aom_dc_left_predictor_8x4_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_dc_left_predictor_8x8_c")]
    fn aom_dc_left_predictor_8x8_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_dc_left_predictor_8x16_c")]
    fn aom_dc_left_predictor_8x16_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_dc_left_predictor_8x32_c")]
    fn aom_dc_left_predictor_8x32_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_dc_left_predictor_16x4_c")]
    fn aom_dc_left_predictor_16x4_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_dc_left_predictor_16x8_c")]
    fn aom_dc_left_predictor_16x8_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_dc_left_predictor_16x16_c")]
    fn aom_dc_left_predictor_16x16_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_dc_left_predictor_16x32_c")]
    fn aom_dc_left_predictor_16x32_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_dc_left_predictor_16x64_c")]
    fn aom_dc_left_predictor_16x64_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_dc_left_predictor_32x8_c")]
    fn aom_dc_left_predictor_32x8_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_dc_left_predictor_32x16_c")]
    fn aom_dc_left_predictor_32x16_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_dc_left_predictor_32x32_c")]
    fn aom_dc_left_predictor_32x32_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_dc_left_predictor_32x64_c")]
    fn aom_dc_left_predictor_32x64_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_dc_left_predictor_64x16_c")]
    fn aom_dc_left_predictor_64x16_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_dc_left_predictor_64x32_c")]
    fn aom_dc_left_predictor_64x32_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_dc_left_predictor_64x64_c")]
    fn aom_dc_left_predictor_64x64_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_dc_128_predictor_4x4_c")]
    fn aom_dc_128_predictor_4x4_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_dc_128_predictor_4x8_c")]
    fn aom_dc_128_predictor_4x8_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_dc_128_predictor_4x16_c")]
    fn aom_dc_128_predictor_4x16_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_dc_128_predictor_8x4_c")]
    fn aom_dc_128_predictor_8x4_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_dc_128_predictor_8x8_c")]
    fn aom_dc_128_predictor_8x8_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_dc_128_predictor_8x16_c")]
    fn aom_dc_128_predictor_8x16_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_dc_128_predictor_8x32_c")]
    fn aom_dc_128_predictor_8x32_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_dc_128_predictor_16x4_c")]
    fn aom_dc_128_predictor_16x4_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_dc_128_predictor_16x8_c")]
    fn aom_dc_128_predictor_16x8_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_dc_128_predictor_16x16_c")]
    fn aom_dc_128_predictor_16x16_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_dc_128_predictor_16x32_c")]
    fn aom_dc_128_predictor_16x32_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_dc_128_predictor_16x64_c")]
    fn aom_dc_128_predictor_16x64_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_dc_128_predictor_32x8_c")]
    fn aom_dc_128_predictor_32x8_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_dc_128_predictor_32x16_c")]
    fn aom_dc_128_predictor_32x16_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_dc_128_predictor_32x32_c")]
    fn aom_dc_128_predictor_32x32_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_dc_128_predictor_32x64_c")]
    fn aom_dc_128_predictor_32x64_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_dc_128_predictor_64x16_c")]
    fn aom_dc_128_predictor_64x16_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_dc_128_predictor_64x32_c")]
    fn aom_dc_128_predictor_64x32_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_dc_128_predictor_64x64_c")]
    fn aom_dc_128_predictor_64x64_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_v_predictor_4x4_c")]
    fn aom_v_predictor_4x4_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_v_predictor_4x8_c")]
    fn aom_v_predictor_4x8_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_v_predictor_4x16_c")]
    fn aom_v_predictor_4x16_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_v_predictor_8x4_c")]
    fn aom_v_predictor_8x4_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_v_predictor_8x8_c")]
    fn aom_v_predictor_8x8_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_v_predictor_8x16_c")]
    fn aom_v_predictor_8x16_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_v_predictor_8x32_c")]
    fn aom_v_predictor_8x32_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_v_predictor_16x4_c")]
    fn aom_v_predictor_16x4_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_v_predictor_16x8_c")]
    fn aom_v_predictor_16x8_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_v_predictor_16x16_c")]
    fn aom_v_predictor_16x16_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_v_predictor_16x32_c")]
    fn aom_v_predictor_16x32_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_v_predictor_16x64_c")]
    fn aom_v_predictor_16x64_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_v_predictor_32x8_c")]
    fn aom_v_predictor_32x8_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_v_predictor_32x16_c")]
    fn aom_v_predictor_32x16_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_v_predictor_32x32_c")]
    fn aom_v_predictor_32x32_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_v_predictor_32x64_c")]
    fn aom_v_predictor_32x64_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_v_predictor_64x16_c")]
    fn aom_v_predictor_64x16_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_v_predictor_64x32_c")]
    fn aom_v_predictor_64x32_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_v_predictor_64x64_c")]
    fn aom_v_predictor_64x64_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_h_predictor_4x4_c")]
    fn aom_h_predictor_4x4_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_h_predictor_4x8_c")]
    fn aom_h_predictor_4x8_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_h_predictor_4x16_c")]
    fn aom_h_predictor_4x16_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_h_predictor_8x4_c")]
    fn aom_h_predictor_8x4_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_h_predictor_8x8_c")]
    fn aom_h_predictor_8x8_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_h_predictor_8x16_c")]
    fn aom_h_predictor_8x16_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_h_predictor_8x32_c")]
    fn aom_h_predictor_8x32_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_h_predictor_16x4_c")]
    fn aom_h_predictor_16x4_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_h_predictor_16x8_c")]
    fn aom_h_predictor_16x8_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_h_predictor_16x16_c")]
    fn aom_h_predictor_16x16_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_h_predictor_16x32_c")]
    fn aom_h_predictor_16x32_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_h_predictor_16x64_c")]
    fn aom_h_predictor_16x64_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_h_predictor_32x8_c")]
    fn aom_h_predictor_32x8_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_h_predictor_32x16_c")]
    fn aom_h_predictor_32x16_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_h_predictor_32x32_c")]
    fn aom_h_predictor_32x32_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_h_predictor_32x64_c")]
    fn aom_h_predictor_32x64_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_h_predictor_64x16_c")]
    fn aom_h_predictor_64x16_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_h_predictor_64x32_c")]
    fn aom_h_predictor_64x32_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_h_predictor_64x64_c")]
    fn aom_h_predictor_64x64_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_smooth_predictor_4x4_c")]
    fn aom_smooth_predictor_4x4_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_smooth_predictor_4x8_c")]
    fn aom_smooth_predictor_4x8_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_smooth_predictor_4x16_c")]
    fn aom_smooth_predictor_4x16_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_smooth_predictor_8x4_c")]
    fn aom_smooth_predictor_8x4_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_smooth_predictor_8x8_c")]
    fn aom_smooth_predictor_8x8_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_smooth_predictor_8x16_c")]
    fn aom_smooth_predictor_8x16_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_smooth_predictor_8x32_c")]
    fn aom_smooth_predictor_8x32_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_smooth_predictor_16x4_c")]
    fn aom_smooth_predictor_16x4_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_smooth_predictor_16x8_c")]
    fn aom_smooth_predictor_16x8_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_smooth_predictor_16x16_c")]
    fn aom_smooth_predictor_16x16_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_smooth_predictor_16x32_c")]
    fn aom_smooth_predictor_16x32_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_smooth_predictor_16x64_c")]
    fn aom_smooth_predictor_16x64_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_smooth_predictor_32x8_c")]
    fn aom_smooth_predictor_32x8_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_smooth_predictor_32x16_c")]
    fn aom_smooth_predictor_32x16_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_smooth_predictor_32x32_c")]
    fn aom_smooth_predictor_32x32_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_smooth_predictor_32x64_c")]
    fn aom_smooth_predictor_32x64_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_smooth_predictor_64x16_c")]
    fn aom_smooth_predictor_64x16_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_smooth_predictor_64x32_c")]
    fn aom_smooth_predictor_64x32_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_smooth_predictor_64x64_c")]
    fn aom_smooth_predictor_64x64_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_smooth_v_predictor_4x4_c")]
    fn aom_smooth_v_predictor_4x4_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_smooth_v_predictor_4x8_c")]
    fn aom_smooth_v_predictor_4x8_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_smooth_v_predictor_4x16_c")]
    fn aom_smooth_v_predictor_4x16_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_smooth_v_predictor_8x4_c")]
    fn aom_smooth_v_predictor_8x4_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_smooth_v_predictor_8x8_c")]
    fn aom_smooth_v_predictor_8x8_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_smooth_v_predictor_8x16_c")]
    fn aom_smooth_v_predictor_8x16_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_smooth_v_predictor_8x32_c")]
    fn aom_smooth_v_predictor_8x32_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_smooth_v_predictor_16x4_c")]
    fn aom_smooth_v_predictor_16x4_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_smooth_v_predictor_16x8_c")]
    fn aom_smooth_v_predictor_16x8_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_smooth_v_predictor_16x16_c")]
    fn aom_smooth_v_predictor_16x16_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_smooth_v_predictor_16x32_c")]
    fn aom_smooth_v_predictor_16x32_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_smooth_v_predictor_16x64_c")]
    fn aom_smooth_v_predictor_16x64_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_smooth_v_predictor_32x8_c")]
    fn aom_smooth_v_predictor_32x8_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_smooth_v_predictor_32x16_c")]
    fn aom_smooth_v_predictor_32x16_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_smooth_v_predictor_32x32_c")]
    fn aom_smooth_v_predictor_32x32_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_smooth_v_predictor_32x64_c")]
    fn aom_smooth_v_predictor_32x64_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_smooth_v_predictor_64x16_c")]
    fn aom_smooth_v_predictor_64x16_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_smooth_v_predictor_64x32_c")]
    fn aom_smooth_v_predictor_64x32_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_smooth_v_predictor_64x64_c")]
    fn aom_smooth_v_predictor_64x64_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_smooth_h_predictor_4x4_c")]
    fn aom_smooth_h_predictor_4x4_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_smooth_h_predictor_4x8_c")]
    fn aom_smooth_h_predictor_4x8_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_smooth_h_predictor_4x16_c")]
    fn aom_smooth_h_predictor_4x16_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_smooth_h_predictor_8x4_c")]
    fn aom_smooth_h_predictor_8x4_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_smooth_h_predictor_8x8_c")]
    fn aom_smooth_h_predictor_8x8_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_smooth_h_predictor_8x16_c")]
    fn aom_smooth_h_predictor_8x16_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_smooth_h_predictor_8x32_c")]
    fn aom_smooth_h_predictor_8x32_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_smooth_h_predictor_16x4_c")]
    fn aom_smooth_h_predictor_16x4_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_smooth_h_predictor_16x8_c")]
    fn aom_smooth_h_predictor_16x8_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_smooth_h_predictor_16x16_c")]
    fn aom_smooth_h_predictor_16x16_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_smooth_h_predictor_16x32_c")]
    fn aom_smooth_h_predictor_16x32_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_smooth_h_predictor_16x64_c")]
    fn aom_smooth_h_predictor_16x64_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_smooth_h_predictor_32x8_c")]
    fn aom_smooth_h_predictor_32x8_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_smooth_h_predictor_32x16_c")]
    fn aom_smooth_h_predictor_32x16_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_smooth_h_predictor_32x32_c")]
    fn aom_smooth_h_predictor_32x32_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_smooth_h_predictor_32x64_c")]
    fn aom_smooth_h_predictor_32x64_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_smooth_h_predictor_64x16_c")]
    fn aom_smooth_h_predictor_64x16_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_smooth_h_predictor_64x32_c")]
    fn aom_smooth_h_predictor_64x32_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_smooth_h_predictor_64x64_c")]
    fn aom_smooth_h_predictor_64x64_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_paeth_predictor_4x4_c")]
    fn aom_paeth_predictor_4x4_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_paeth_predictor_4x8_c")]
    fn aom_paeth_predictor_4x8_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_paeth_predictor_4x16_c")]
    fn aom_paeth_predictor_4x16_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_paeth_predictor_8x4_c")]
    fn aom_paeth_predictor_8x4_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_paeth_predictor_8x8_c")]
    fn aom_paeth_predictor_8x8_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_paeth_predictor_8x16_c")]
    fn aom_paeth_predictor_8x16_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_paeth_predictor_8x32_c")]
    fn aom_paeth_predictor_8x32_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_paeth_predictor_16x4_c")]
    fn aom_paeth_predictor_16x4_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_paeth_predictor_16x8_c")]
    fn aom_paeth_predictor_16x8_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_paeth_predictor_16x16_c")]
    fn aom_paeth_predictor_16x16_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_paeth_predictor_16x32_c")]
    fn aom_paeth_predictor_16x32_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_paeth_predictor_16x64_c")]
    fn aom_paeth_predictor_16x64_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_paeth_predictor_32x8_c")]
    fn aom_paeth_predictor_32x8_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_paeth_predictor_32x16_c")]
    fn aom_paeth_predictor_32x16_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_paeth_predictor_32x32_c")]
    fn aom_paeth_predictor_32x32_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_paeth_predictor_32x64_c")]
    fn aom_paeth_predictor_32x64_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_paeth_predictor_64x16_c")]
    fn aom_paeth_predictor_64x16_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_paeth_predictor_64x32_c")]
    fn aom_paeth_predictor_64x32_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_paeth_predictor_64x64_c")]
    fn aom_paeth_predictor_64x64_c(dst: *mut u8, stride: isize, above: *const u8, left: *const u8);
}

// #define lowbd_entry(type, width, height, opt)
macro_rules! lowbd_entry {
    ($neon:ident, $c:ident, $w:literal, $h:literal) => {
        IntraPredFunc { pred_fn: $neon, ref_fn: $c, block_width: $w, block_height: $h, bit_depth: 8,
                        name: stringify!($neon) }
    };
}

/// lowbd_intrapred(dc, neon) of LowbdIntraPredTestVectorNeon.
#[cfg(target_arch = "aarch64")]
#[test]
fn lowbd_intra_pred_dc_neon_bitexact() {
    run_all(&[
        lowbd_entry!(aom_dc_predictor_4x4_neon, aom_dc_predictor_4x4_c, 4, 4),
        lowbd_entry!(aom_dc_predictor_4x8_neon, aom_dc_predictor_4x8_c, 4, 8),
        lowbd_entry!(aom_dc_predictor_4x16_neon, aom_dc_predictor_4x16_c, 4, 16),
        lowbd_entry!(aom_dc_predictor_8x4_neon, aom_dc_predictor_8x4_c, 8, 4),
        lowbd_entry!(aom_dc_predictor_8x8_neon, aom_dc_predictor_8x8_c, 8, 8),
        lowbd_entry!(aom_dc_predictor_8x16_neon, aom_dc_predictor_8x16_c, 8, 16),
        lowbd_entry!(aom_dc_predictor_8x32_neon, aom_dc_predictor_8x32_c, 8, 32),
        lowbd_entry!(aom_dc_predictor_16x4_neon, aom_dc_predictor_16x4_c, 16, 4),
        lowbd_entry!(aom_dc_predictor_16x8_neon, aom_dc_predictor_16x8_c, 16, 8),
        lowbd_entry!(aom_dc_predictor_16x16_neon, aom_dc_predictor_16x16_c, 16, 16),
        lowbd_entry!(aom_dc_predictor_16x32_neon, aom_dc_predictor_16x32_c, 16, 32),
        lowbd_entry!(aom_dc_predictor_16x64_neon, aom_dc_predictor_16x64_c, 16, 64),
        lowbd_entry!(aom_dc_predictor_32x8_neon, aom_dc_predictor_32x8_c, 32, 8),
        lowbd_entry!(aom_dc_predictor_32x16_neon, aom_dc_predictor_32x16_c, 32, 16),
        lowbd_entry!(aom_dc_predictor_32x32_neon, aom_dc_predictor_32x32_c, 32, 32),
        lowbd_entry!(aom_dc_predictor_32x64_neon, aom_dc_predictor_32x64_c, 32, 64),
        lowbd_entry!(aom_dc_predictor_64x16_neon, aom_dc_predictor_64x16_c, 64, 16),
        lowbd_entry!(aom_dc_predictor_64x32_neon, aom_dc_predictor_64x32_c, 64, 32),
        lowbd_entry!(aom_dc_predictor_64x64_neon, aom_dc_predictor_64x64_c, 64, 64),
    ]);
}

/// lowbd_intrapred(dc_top, neon) of LowbdIntraPredTestVectorNeon.
#[cfg(target_arch = "aarch64")]
#[test]
fn lowbd_intra_pred_dc_top_neon_bitexact() {
    run_all(&[
        lowbd_entry!(aom_dc_top_predictor_4x4_neon, aom_dc_top_predictor_4x4_c, 4, 4),
        lowbd_entry!(aom_dc_top_predictor_4x8_neon, aom_dc_top_predictor_4x8_c, 4, 8),
        lowbd_entry!(aom_dc_top_predictor_4x16_neon, aom_dc_top_predictor_4x16_c, 4, 16),
        lowbd_entry!(aom_dc_top_predictor_8x4_neon, aom_dc_top_predictor_8x4_c, 8, 4),
        lowbd_entry!(aom_dc_top_predictor_8x8_neon, aom_dc_top_predictor_8x8_c, 8, 8),
        lowbd_entry!(aom_dc_top_predictor_8x16_neon, aom_dc_top_predictor_8x16_c, 8, 16),
        lowbd_entry!(aom_dc_top_predictor_8x32_neon, aom_dc_top_predictor_8x32_c, 8, 32),
        lowbd_entry!(aom_dc_top_predictor_16x4_neon, aom_dc_top_predictor_16x4_c, 16, 4),
        lowbd_entry!(aom_dc_top_predictor_16x8_neon, aom_dc_top_predictor_16x8_c, 16, 8),
        lowbd_entry!(aom_dc_top_predictor_16x16_neon, aom_dc_top_predictor_16x16_c, 16, 16),
        lowbd_entry!(aom_dc_top_predictor_16x32_neon, aom_dc_top_predictor_16x32_c, 16, 32),
        lowbd_entry!(aom_dc_top_predictor_16x64_neon, aom_dc_top_predictor_16x64_c, 16, 64),
        lowbd_entry!(aom_dc_top_predictor_32x8_neon, aom_dc_top_predictor_32x8_c, 32, 8),
        lowbd_entry!(aom_dc_top_predictor_32x16_neon, aom_dc_top_predictor_32x16_c, 32, 16),
        lowbd_entry!(aom_dc_top_predictor_32x32_neon, aom_dc_top_predictor_32x32_c, 32, 32),
        lowbd_entry!(aom_dc_top_predictor_32x64_neon, aom_dc_top_predictor_32x64_c, 32, 64),
        lowbd_entry!(aom_dc_top_predictor_64x16_neon, aom_dc_top_predictor_64x16_c, 64, 16),
        lowbd_entry!(aom_dc_top_predictor_64x32_neon, aom_dc_top_predictor_64x32_c, 64, 32),
        lowbd_entry!(aom_dc_top_predictor_64x64_neon, aom_dc_top_predictor_64x64_c, 64, 64),
    ]);
}

/// lowbd_intrapred(dc_left, neon) of LowbdIntraPredTestVectorNeon.
#[cfg(target_arch = "aarch64")]
#[test]
fn lowbd_intra_pred_dc_left_neon_bitexact() {
    run_all(&[
        lowbd_entry!(aom_dc_left_predictor_4x4_neon, aom_dc_left_predictor_4x4_c, 4, 4),
        lowbd_entry!(aom_dc_left_predictor_4x8_neon, aom_dc_left_predictor_4x8_c, 4, 8),
        lowbd_entry!(aom_dc_left_predictor_4x16_neon, aom_dc_left_predictor_4x16_c, 4, 16),
        lowbd_entry!(aom_dc_left_predictor_8x4_neon, aom_dc_left_predictor_8x4_c, 8, 4),
        lowbd_entry!(aom_dc_left_predictor_8x8_neon, aom_dc_left_predictor_8x8_c, 8, 8),
        lowbd_entry!(aom_dc_left_predictor_8x16_neon, aom_dc_left_predictor_8x16_c, 8, 16),
        lowbd_entry!(aom_dc_left_predictor_8x32_neon, aom_dc_left_predictor_8x32_c, 8, 32),
        lowbd_entry!(aom_dc_left_predictor_16x4_neon, aom_dc_left_predictor_16x4_c, 16, 4),
        lowbd_entry!(aom_dc_left_predictor_16x8_neon, aom_dc_left_predictor_16x8_c, 16, 8),
        lowbd_entry!(aom_dc_left_predictor_16x16_neon, aom_dc_left_predictor_16x16_c, 16, 16),
        lowbd_entry!(aom_dc_left_predictor_16x32_neon, aom_dc_left_predictor_16x32_c, 16, 32),
        lowbd_entry!(aom_dc_left_predictor_16x64_neon, aom_dc_left_predictor_16x64_c, 16, 64),
        lowbd_entry!(aom_dc_left_predictor_32x8_neon, aom_dc_left_predictor_32x8_c, 32, 8),
        lowbd_entry!(aom_dc_left_predictor_32x16_neon, aom_dc_left_predictor_32x16_c, 32, 16),
        lowbd_entry!(aom_dc_left_predictor_32x32_neon, aom_dc_left_predictor_32x32_c, 32, 32),
        lowbd_entry!(aom_dc_left_predictor_32x64_neon, aom_dc_left_predictor_32x64_c, 32, 64),
        lowbd_entry!(aom_dc_left_predictor_64x16_neon, aom_dc_left_predictor_64x16_c, 64, 16),
        lowbd_entry!(aom_dc_left_predictor_64x32_neon, aom_dc_left_predictor_64x32_c, 64, 32),
        lowbd_entry!(aom_dc_left_predictor_64x64_neon, aom_dc_left_predictor_64x64_c, 64, 64),
    ]);
}

/// lowbd_intrapred(dc_128, neon) of LowbdIntraPredTestVectorNeon.
#[cfg(target_arch = "aarch64")]
#[test]
fn lowbd_intra_pred_dc_128_neon_bitexact() {
    run_all(&[
        lowbd_entry!(aom_dc_128_predictor_4x4_neon, aom_dc_128_predictor_4x4_c, 4, 4),
        lowbd_entry!(aom_dc_128_predictor_4x8_neon, aom_dc_128_predictor_4x8_c, 4, 8),
        lowbd_entry!(aom_dc_128_predictor_4x16_neon, aom_dc_128_predictor_4x16_c, 4, 16),
        lowbd_entry!(aom_dc_128_predictor_8x4_neon, aom_dc_128_predictor_8x4_c, 8, 4),
        lowbd_entry!(aom_dc_128_predictor_8x8_neon, aom_dc_128_predictor_8x8_c, 8, 8),
        lowbd_entry!(aom_dc_128_predictor_8x16_neon, aom_dc_128_predictor_8x16_c, 8, 16),
        lowbd_entry!(aom_dc_128_predictor_8x32_neon, aom_dc_128_predictor_8x32_c, 8, 32),
        lowbd_entry!(aom_dc_128_predictor_16x4_neon, aom_dc_128_predictor_16x4_c, 16, 4),
        lowbd_entry!(aom_dc_128_predictor_16x8_neon, aom_dc_128_predictor_16x8_c, 16, 8),
        lowbd_entry!(aom_dc_128_predictor_16x16_neon, aom_dc_128_predictor_16x16_c, 16, 16),
        lowbd_entry!(aom_dc_128_predictor_16x32_neon, aom_dc_128_predictor_16x32_c, 16, 32),
        lowbd_entry!(aom_dc_128_predictor_16x64_neon, aom_dc_128_predictor_16x64_c, 16, 64),
        lowbd_entry!(aom_dc_128_predictor_32x8_neon, aom_dc_128_predictor_32x8_c, 32, 8),
        lowbd_entry!(aom_dc_128_predictor_32x16_neon, aom_dc_128_predictor_32x16_c, 32, 16),
        lowbd_entry!(aom_dc_128_predictor_32x32_neon, aom_dc_128_predictor_32x32_c, 32, 32),
        lowbd_entry!(aom_dc_128_predictor_32x64_neon, aom_dc_128_predictor_32x64_c, 32, 64),
        lowbd_entry!(aom_dc_128_predictor_64x16_neon, aom_dc_128_predictor_64x16_c, 64, 16),
        lowbd_entry!(aom_dc_128_predictor_64x32_neon, aom_dc_128_predictor_64x32_c, 64, 32),
        lowbd_entry!(aom_dc_128_predictor_64x64_neon, aom_dc_128_predictor_64x64_c, 64, 64),
    ]);
}

/// lowbd_intrapred(v, neon) of LowbdIntraPredTestVectorNeon.
#[cfg(target_arch = "aarch64")]
#[test]
fn lowbd_intra_pred_v_neon_bitexact() {
    run_all(&[
        lowbd_entry!(aom_v_predictor_4x4_neon, aom_v_predictor_4x4_c, 4, 4),
        lowbd_entry!(aom_v_predictor_4x8_neon, aom_v_predictor_4x8_c, 4, 8),
        lowbd_entry!(aom_v_predictor_4x16_neon, aom_v_predictor_4x16_c, 4, 16),
        lowbd_entry!(aom_v_predictor_8x4_neon, aom_v_predictor_8x4_c, 8, 4),
        lowbd_entry!(aom_v_predictor_8x8_neon, aom_v_predictor_8x8_c, 8, 8),
        lowbd_entry!(aom_v_predictor_8x16_neon, aom_v_predictor_8x16_c, 8, 16),
        lowbd_entry!(aom_v_predictor_8x32_neon, aom_v_predictor_8x32_c, 8, 32),
        lowbd_entry!(aom_v_predictor_16x4_neon, aom_v_predictor_16x4_c, 16, 4),
        lowbd_entry!(aom_v_predictor_16x8_neon, aom_v_predictor_16x8_c, 16, 8),
        lowbd_entry!(aom_v_predictor_16x16_neon, aom_v_predictor_16x16_c, 16, 16),
        lowbd_entry!(aom_v_predictor_16x32_neon, aom_v_predictor_16x32_c, 16, 32),
        lowbd_entry!(aom_v_predictor_16x64_neon, aom_v_predictor_16x64_c, 16, 64),
        lowbd_entry!(aom_v_predictor_32x8_neon, aom_v_predictor_32x8_c, 32, 8),
        lowbd_entry!(aom_v_predictor_32x16_neon, aom_v_predictor_32x16_c, 32, 16),
        lowbd_entry!(aom_v_predictor_32x32_neon, aom_v_predictor_32x32_c, 32, 32),
        lowbd_entry!(aom_v_predictor_32x64_neon, aom_v_predictor_32x64_c, 32, 64),
        lowbd_entry!(aom_v_predictor_64x16_neon, aom_v_predictor_64x16_c, 64, 16),
        lowbd_entry!(aom_v_predictor_64x32_neon, aom_v_predictor_64x32_c, 64, 32),
        lowbd_entry!(aom_v_predictor_64x64_neon, aom_v_predictor_64x64_c, 64, 64),
    ]);
}

/// lowbd_intrapred(h, neon) of LowbdIntraPredTestVectorNeon.
#[cfg(target_arch = "aarch64")]
#[test]
fn lowbd_intra_pred_h_neon_bitexact() {
    run_all(&[
        lowbd_entry!(aom_h_predictor_4x4_neon, aom_h_predictor_4x4_c, 4, 4),
        lowbd_entry!(aom_h_predictor_4x8_neon, aom_h_predictor_4x8_c, 4, 8),
        lowbd_entry!(aom_h_predictor_4x16_neon, aom_h_predictor_4x16_c, 4, 16),
        lowbd_entry!(aom_h_predictor_8x4_neon, aom_h_predictor_8x4_c, 8, 4),
        lowbd_entry!(aom_h_predictor_8x8_neon, aom_h_predictor_8x8_c, 8, 8),
        lowbd_entry!(aom_h_predictor_8x16_neon, aom_h_predictor_8x16_c, 8, 16),
        lowbd_entry!(aom_h_predictor_8x32_neon, aom_h_predictor_8x32_c, 8, 32),
        lowbd_entry!(aom_h_predictor_16x4_neon, aom_h_predictor_16x4_c, 16, 4),
        lowbd_entry!(aom_h_predictor_16x8_neon, aom_h_predictor_16x8_c, 16, 8),
        lowbd_entry!(aom_h_predictor_16x16_neon, aom_h_predictor_16x16_c, 16, 16),
        lowbd_entry!(aom_h_predictor_16x32_neon, aom_h_predictor_16x32_c, 16, 32),
        lowbd_entry!(aom_h_predictor_16x64_neon, aom_h_predictor_16x64_c, 16, 64),
        lowbd_entry!(aom_h_predictor_32x8_neon, aom_h_predictor_32x8_c, 32, 8),
        lowbd_entry!(aom_h_predictor_32x16_neon, aom_h_predictor_32x16_c, 32, 16),
        lowbd_entry!(aom_h_predictor_32x32_neon, aom_h_predictor_32x32_c, 32, 32),
        lowbd_entry!(aom_h_predictor_32x64_neon, aom_h_predictor_32x64_c, 32, 64),
        lowbd_entry!(aom_h_predictor_64x16_neon, aom_h_predictor_64x16_c, 64, 16),
        lowbd_entry!(aom_h_predictor_64x32_neon, aom_h_predictor_64x32_c, 64, 32),
        lowbd_entry!(aom_h_predictor_64x64_neon, aom_h_predictor_64x64_c, 64, 64),
    ]);
}

/// lowbd_intrapred(smooth, neon) of LowbdIntraPredTestVectorNeon.
#[cfg(target_arch = "aarch64")]
#[test]
fn lowbd_intra_pred_smooth_neon_bitexact() {
    run_all(&[
        lowbd_entry!(aom_smooth_predictor_4x4_neon, aom_smooth_predictor_4x4_c, 4, 4),
        lowbd_entry!(aom_smooth_predictor_4x8_neon, aom_smooth_predictor_4x8_c, 4, 8),
        lowbd_entry!(aom_smooth_predictor_4x16_neon, aom_smooth_predictor_4x16_c, 4, 16),
        lowbd_entry!(aom_smooth_predictor_8x4_neon, aom_smooth_predictor_8x4_c, 8, 4),
        lowbd_entry!(aom_smooth_predictor_8x8_neon, aom_smooth_predictor_8x8_c, 8, 8),
        lowbd_entry!(aom_smooth_predictor_8x16_neon, aom_smooth_predictor_8x16_c, 8, 16),
        lowbd_entry!(aom_smooth_predictor_8x32_neon, aom_smooth_predictor_8x32_c, 8, 32),
        lowbd_entry!(aom_smooth_predictor_16x4_neon, aom_smooth_predictor_16x4_c, 16, 4),
        lowbd_entry!(aom_smooth_predictor_16x8_neon, aom_smooth_predictor_16x8_c, 16, 8),
        lowbd_entry!(aom_smooth_predictor_16x16_neon, aom_smooth_predictor_16x16_c, 16, 16),
        lowbd_entry!(aom_smooth_predictor_16x32_neon, aom_smooth_predictor_16x32_c, 16, 32),
        lowbd_entry!(aom_smooth_predictor_16x64_neon, aom_smooth_predictor_16x64_c, 16, 64),
        lowbd_entry!(aom_smooth_predictor_32x8_neon, aom_smooth_predictor_32x8_c, 32, 8),
        lowbd_entry!(aom_smooth_predictor_32x16_neon, aom_smooth_predictor_32x16_c, 32, 16),
        lowbd_entry!(aom_smooth_predictor_32x32_neon, aom_smooth_predictor_32x32_c, 32, 32),
        lowbd_entry!(aom_smooth_predictor_32x64_neon, aom_smooth_predictor_32x64_c, 32, 64),
        lowbd_entry!(aom_smooth_predictor_64x16_neon, aom_smooth_predictor_64x16_c, 64, 16),
        lowbd_entry!(aom_smooth_predictor_64x32_neon, aom_smooth_predictor_64x32_c, 64, 32),
        lowbd_entry!(aom_smooth_predictor_64x64_neon, aom_smooth_predictor_64x64_c, 64, 64),
    ]);
}

/// lowbd_intrapred(smooth_v, neon) of LowbdIntraPredTestVectorNeon.
#[cfg(target_arch = "aarch64")]
#[test]
fn lowbd_intra_pred_smooth_v_neon_bitexact() {
    run_all(&[
        lowbd_entry!(aom_smooth_v_predictor_4x4_neon, aom_smooth_v_predictor_4x4_c, 4, 4),
        lowbd_entry!(aom_smooth_v_predictor_4x8_neon, aom_smooth_v_predictor_4x8_c, 4, 8),
        lowbd_entry!(aom_smooth_v_predictor_4x16_neon, aom_smooth_v_predictor_4x16_c, 4, 16),
        lowbd_entry!(aom_smooth_v_predictor_8x4_neon, aom_smooth_v_predictor_8x4_c, 8, 4),
        lowbd_entry!(aom_smooth_v_predictor_8x8_neon, aom_smooth_v_predictor_8x8_c, 8, 8),
        lowbd_entry!(aom_smooth_v_predictor_8x16_neon, aom_smooth_v_predictor_8x16_c, 8, 16),
        lowbd_entry!(aom_smooth_v_predictor_8x32_neon, aom_smooth_v_predictor_8x32_c, 8, 32),
        lowbd_entry!(aom_smooth_v_predictor_16x4_neon, aom_smooth_v_predictor_16x4_c, 16, 4),
        lowbd_entry!(aom_smooth_v_predictor_16x8_neon, aom_smooth_v_predictor_16x8_c, 16, 8),
        lowbd_entry!(aom_smooth_v_predictor_16x16_neon, aom_smooth_v_predictor_16x16_c, 16, 16),
        lowbd_entry!(aom_smooth_v_predictor_16x32_neon, aom_smooth_v_predictor_16x32_c, 16, 32),
        lowbd_entry!(aom_smooth_v_predictor_16x64_neon, aom_smooth_v_predictor_16x64_c, 16, 64),
        lowbd_entry!(aom_smooth_v_predictor_32x8_neon, aom_smooth_v_predictor_32x8_c, 32, 8),
        lowbd_entry!(aom_smooth_v_predictor_32x16_neon, aom_smooth_v_predictor_32x16_c, 32, 16),
        lowbd_entry!(aom_smooth_v_predictor_32x32_neon, aom_smooth_v_predictor_32x32_c, 32, 32),
        lowbd_entry!(aom_smooth_v_predictor_32x64_neon, aom_smooth_v_predictor_32x64_c, 32, 64),
        lowbd_entry!(aom_smooth_v_predictor_64x16_neon, aom_smooth_v_predictor_64x16_c, 64, 16),
        lowbd_entry!(aom_smooth_v_predictor_64x32_neon, aom_smooth_v_predictor_64x32_c, 64, 32),
        lowbd_entry!(aom_smooth_v_predictor_64x64_neon, aom_smooth_v_predictor_64x64_c, 64, 64),
    ]);
}

/// lowbd_intrapred(smooth_h, neon) of LowbdIntraPredTestVectorNeon.
#[cfg(target_arch = "aarch64")]
#[test]
fn lowbd_intra_pred_smooth_h_neon_bitexact() {
    run_all(&[
        lowbd_entry!(aom_smooth_h_predictor_4x4_neon, aom_smooth_h_predictor_4x4_c, 4, 4),
        lowbd_entry!(aom_smooth_h_predictor_4x8_neon, aom_smooth_h_predictor_4x8_c, 4, 8),
        lowbd_entry!(aom_smooth_h_predictor_4x16_neon, aom_smooth_h_predictor_4x16_c, 4, 16),
        lowbd_entry!(aom_smooth_h_predictor_8x4_neon, aom_smooth_h_predictor_8x4_c, 8, 4),
        lowbd_entry!(aom_smooth_h_predictor_8x8_neon, aom_smooth_h_predictor_8x8_c, 8, 8),
        lowbd_entry!(aom_smooth_h_predictor_8x16_neon, aom_smooth_h_predictor_8x16_c, 8, 16),
        lowbd_entry!(aom_smooth_h_predictor_8x32_neon, aom_smooth_h_predictor_8x32_c, 8, 32),
        lowbd_entry!(aom_smooth_h_predictor_16x4_neon, aom_smooth_h_predictor_16x4_c, 16, 4),
        lowbd_entry!(aom_smooth_h_predictor_16x8_neon, aom_smooth_h_predictor_16x8_c, 16, 8),
        lowbd_entry!(aom_smooth_h_predictor_16x16_neon, aom_smooth_h_predictor_16x16_c, 16, 16),
        lowbd_entry!(aom_smooth_h_predictor_16x32_neon, aom_smooth_h_predictor_16x32_c, 16, 32),
        lowbd_entry!(aom_smooth_h_predictor_16x64_neon, aom_smooth_h_predictor_16x64_c, 16, 64),
        lowbd_entry!(aom_smooth_h_predictor_32x8_neon, aom_smooth_h_predictor_32x8_c, 32, 8),
        lowbd_entry!(aom_smooth_h_predictor_32x16_neon, aom_smooth_h_predictor_32x16_c, 32, 16),
        lowbd_entry!(aom_smooth_h_predictor_32x32_neon, aom_smooth_h_predictor_32x32_c, 32, 32),
        lowbd_entry!(aom_smooth_h_predictor_32x64_neon, aom_smooth_h_predictor_32x64_c, 32, 64),
        lowbd_entry!(aom_smooth_h_predictor_64x16_neon, aom_smooth_h_predictor_64x16_c, 64, 16),
        lowbd_entry!(aom_smooth_h_predictor_64x32_neon, aom_smooth_h_predictor_64x32_c, 64, 32),
        lowbd_entry!(aom_smooth_h_predictor_64x64_neon, aom_smooth_h_predictor_64x64_c, 64, 64),
    ]);
}

/// lowbd_intrapred(paeth, neon) of LowbdIntraPredTestVectorNeon.
#[cfg(target_arch = "aarch64")]
#[test]
fn lowbd_intra_pred_paeth_neon_bitexact() {
    run_all(&[
        lowbd_entry!(aom_paeth_predictor_4x4_neon, aom_paeth_predictor_4x4_c, 4, 4),
        lowbd_entry!(aom_paeth_predictor_4x8_neon, aom_paeth_predictor_4x8_c, 4, 8),
        lowbd_entry!(aom_paeth_predictor_4x16_neon, aom_paeth_predictor_4x16_c, 4, 16),
        lowbd_entry!(aom_paeth_predictor_8x4_neon, aom_paeth_predictor_8x4_c, 8, 4),
        lowbd_entry!(aom_paeth_predictor_8x8_neon, aom_paeth_predictor_8x8_c, 8, 8),
        lowbd_entry!(aom_paeth_predictor_8x16_neon, aom_paeth_predictor_8x16_c, 8, 16),
        lowbd_entry!(aom_paeth_predictor_8x32_neon, aom_paeth_predictor_8x32_c, 8, 32),
        lowbd_entry!(aom_paeth_predictor_16x4_neon, aom_paeth_predictor_16x4_c, 16, 4),
        lowbd_entry!(aom_paeth_predictor_16x8_neon, aom_paeth_predictor_16x8_c, 16, 8),
        lowbd_entry!(aom_paeth_predictor_16x16_neon, aom_paeth_predictor_16x16_c, 16, 16),
        lowbd_entry!(aom_paeth_predictor_16x32_neon, aom_paeth_predictor_16x32_c, 16, 32),
        lowbd_entry!(aom_paeth_predictor_16x64_neon, aom_paeth_predictor_16x64_c, 16, 64),
        lowbd_entry!(aom_paeth_predictor_32x8_neon, aom_paeth_predictor_32x8_c, 32, 8),
        lowbd_entry!(aom_paeth_predictor_32x16_neon, aom_paeth_predictor_32x16_c, 32, 16),
        lowbd_entry!(aom_paeth_predictor_32x32_neon, aom_paeth_predictor_32x32_c, 32, 32),
        lowbd_entry!(aom_paeth_predictor_32x64_neon, aom_paeth_predictor_32x64_c, 32, 64),
        lowbd_entry!(aom_paeth_predictor_64x16_neon, aom_paeth_predictor_64x16_c, 64, 16),
        lowbd_entry!(aom_paeth_predictor_64x32_neon, aom_paeth_predictor_64x32_c, 64, 32),
        lowbd_entry!(aom_paeth_predictor_64x64_neon, aom_paeth_predictor_64x64_c, 64, 64),
    ]);
}

/// INSTANTIATE_TEST_SUITE_P(SSE2, LowbdIntraPredTest, LowbdIntraPredTestVector).
#[cfg(target_arch = "x86_64")]
#[test]
fn lowbd_intra_pred_sse2_bitexact() {
    if !std::is_x86_feature_detected!("sse2") {
        return;
    }
    run_all(&[
        lowbd_entry!(aom_dc_predictor_4x8_sse2, aom_dc_predictor_4x8_c, 4, 8),
        lowbd_entry!(aom_dc_predictor_4x16_sse2, aom_dc_predictor_4x16_c, 4, 16),
        lowbd_entry!(aom_dc_predictor_8x4_sse2, aom_dc_predictor_8x4_c, 8, 4),
        lowbd_entry!(aom_dc_predictor_8x16_sse2, aom_dc_predictor_8x16_c, 8, 16),
        lowbd_entry!(aom_dc_predictor_8x32_sse2, aom_dc_predictor_8x32_c, 8, 32),
        lowbd_entry!(aom_dc_predictor_16x4_sse2, aom_dc_predictor_16x4_c, 16, 4),
        lowbd_entry!(aom_dc_predictor_16x8_sse2, aom_dc_predictor_16x8_c, 16, 8),
        lowbd_entry!(aom_dc_predictor_16x32_sse2, aom_dc_predictor_16x32_c, 16, 32),
        lowbd_entry!(aom_dc_predictor_16x64_sse2, aom_dc_predictor_16x64_c, 16, 64),
        lowbd_entry!(aom_dc_predictor_32x8_sse2, aom_dc_predictor_32x8_c, 32, 8),
        lowbd_entry!(aom_dc_predictor_32x16_sse2, aom_dc_predictor_32x16_c, 32, 16),
        lowbd_entry!(aom_dc_predictor_32x64_sse2, aom_dc_predictor_32x64_c, 32, 64),
        lowbd_entry!(aom_dc_predictor_64x16_sse2, aom_dc_predictor_64x16_c, 64, 16),
        lowbd_entry!(aom_dc_predictor_64x32_sse2, aom_dc_predictor_64x32_c, 64, 32),
        lowbd_entry!(aom_dc_predictor_64x64_sse2, aom_dc_predictor_64x64_c, 64, 64),
        lowbd_entry!(aom_dc_top_predictor_4x8_sse2, aom_dc_top_predictor_4x8_c, 4, 8),
        lowbd_entry!(aom_dc_top_predictor_4x16_sse2, aom_dc_top_predictor_4x16_c, 4, 16),
        lowbd_entry!(aom_dc_top_predictor_8x4_sse2, aom_dc_top_predictor_8x4_c, 8, 4),
        lowbd_entry!(aom_dc_top_predictor_8x16_sse2, aom_dc_top_predictor_8x16_c, 8, 16),
        lowbd_entry!(aom_dc_top_predictor_8x32_sse2, aom_dc_top_predictor_8x32_c, 8, 32),
        lowbd_entry!(aom_dc_top_predictor_16x4_sse2, aom_dc_top_predictor_16x4_c, 16, 4),
        lowbd_entry!(aom_dc_top_predictor_16x8_sse2, aom_dc_top_predictor_16x8_c, 16, 8),
        lowbd_entry!(aom_dc_top_predictor_16x32_sse2, aom_dc_top_predictor_16x32_c, 16, 32),
        lowbd_entry!(aom_dc_top_predictor_16x64_sse2, aom_dc_top_predictor_16x64_c, 16, 64),
        lowbd_entry!(aom_dc_top_predictor_32x8_sse2, aom_dc_top_predictor_32x8_c, 32, 8),
        lowbd_entry!(aom_dc_top_predictor_32x16_sse2, aom_dc_top_predictor_32x16_c, 32, 16),
        lowbd_entry!(aom_dc_top_predictor_32x64_sse2, aom_dc_top_predictor_32x64_c, 32, 64),
        lowbd_entry!(aom_dc_top_predictor_64x16_sse2, aom_dc_top_predictor_64x16_c, 64, 16),
        lowbd_entry!(aom_dc_top_predictor_64x32_sse2, aom_dc_top_predictor_64x32_c, 64, 32),
        lowbd_entry!(aom_dc_top_predictor_64x64_sse2, aom_dc_top_predictor_64x64_c, 64, 64),
        lowbd_entry!(aom_dc_left_predictor_4x8_sse2, aom_dc_left_predictor_4x8_c, 4, 8),
        lowbd_entry!(aom_dc_left_predictor_4x16_sse2, aom_dc_left_predictor_4x16_c, 4, 16),
        lowbd_entry!(aom_dc_left_predictor_8x4_sse2, aom_dc_left_predictor_8x4_c, 8, 4),
        lowbd_entry!(aom_dc_left_predictor_8x16_sse2, aom_dc_left_predictor_8x16_c, 8, 16),
        lowbd_entry!(aom_dc_left_predictor_8x32_sse2, aom_dc_left_predictor_8x32_c, 8, 32),
        lowbd_entry!(aom_dc_left_predictor_16x4_sse2, aom_dc_left_predictor_16x4_c, 16, 4),
        lowbd_entry!(aom_dc_left_predictor_16x8_sse2, aom_dc_left_predictor_16x8_c, 16, 8),
        lowbd_entry!(aom_dc_left_predictor_16x32_sse2, aom_dc_left_predictor_16x32_c, 16, 32),
        lowbd_entry!(aom_dc_left_predictor_16x64_sse2, aom_dc_left_predictor_16x64_c, 16, 64),
        lowbd_entry!(aom_dc_left_predictor_32x8_sse2, aom_dc_left_predictor_32x8_c, 32, 8),
        lowbd_entry!(aom_dc_left_predictor_32x16_sse2, aom_dc_left_predictor_32x16_c, 32, 16),
        lowbd_entry!(aom_dc_left_predictor_32x64_sse2, aom_dc_left_predictor_32x64_c, 32, 64),
        lowbd_entry!(aom_dc_left_predictor_64x16_sse2, aom_dc_left_predictor_64x16_c, 64, 16),
        lowbd_entry!(aom_dc_left_predictor_64x32_sse2, aom_dc_left_predictor_64x32_c, 64, 32),
        lowbd_entry!(aom_dc_left_predictor_64x64_sse2, aom_dc_left_predictor_64x64_c, 64, 64),
        lowbd_entry!(aom_dc_128_predictor_4x8_sse2, aom_dc_128_predictor_4x8_c, 4, 8),
        lowbd_entry!(aom_dc_128_predictor_4x16_sse2, aom_dc_128_predictor_4x16_c, 4, 16),
        lowbd_entry!(aom_dc_128_predictor_8x4_sse2, aom_dc_128_predictor_8x4_c, 8, 4),
        lowbd_entry!(aom_dc_128_predictor_8x16_sse2, aom_dc_128_predictor_8x16_c, 8, 16),
        lowbd_entry!(aom_dc_128_predictor_8x32_sse2, aom_dc_128_predictor_8x32_c, 8, 32),
        lowbd_entry!(aom_dc_128_predictor_16x4_sse2, aom_dc_128_predictor_16x4_c, 16, 4),
        lowbd_entry!(aom_dc_128_predictor_16x8_sse2, aom_dc_128_predictor_16x8_c, 16, 8),
        lowbd_entry!(aom_dc_128_predictor_16x32_sse2, aom_dc_128_predictor_16x32_c, 16, 32),
        lowbd_entry!(aom_dc_128_predictor_16x64_sse2, aom_dc_128_predictor_16x64_c, 16, 64),
        lowbd_entry!(aom_dc_128_predictor_32x8_sse2, aom_dc_128_predictor_32x8_c, 32, 8),
        lowbd_entry!(aom_dc_128_predictor_32x16_sse2, aom_dc_128_predictor_32x16_c, 32, 16),
        lowbd_entry!(aom_dc_128_predictor_32x64_sse2, aom_dc_128_predictor_32x64_c, 32, 64),
        lowbd_entry!(aom_dc_128_predictor_64x16_sse2, aom_dc_128_predictor_64x16_c, 64, 16),
        lowbd_entry!(aom_dc_128_predictor_64x32_sse2, aom_dc_128_predictor_64x32_c, 64, 32),
        lowbd_entry!(aom_dc_128_predictor_64x64_sse2, aom_dc_128_predictor_64x64_c, 64, 64),
        lowbd_entry!(aom_v_predictor_4x8_sse2, aom_v_predictor_4x8_c, 4, 8),
        lowbd_entry!(aom_v_predictor_4x16_sse2, aom_v_predictor_4x16_c, 4, 16),
        lowbd_entry!(aom_v_predictor_8x4_sse2, aom_v_predictor_8x4_c, 8, 4),
        lowbd_entry!(aom_v_predictor_8x16_sse2, aom_v_predictor_8x16_c, 8, 16),
        lowbd_entry!(aom_v_predictor_8x32_sse2, aom_v_predictor_8x32_c, 8, 32),
        lowbd_entry!(aom_v_predictor_16x4_sse2, aom_v_predictor_16x4_c, 16, 4),
        lowbd_entry!(aom_v_predictor_16x8_sse2, aom_v_predictor_16x8_c, 16, 8),
        lowbd_entry!(aom_v_predictor_16x32_sse2, aom_v_predictor_16x32_c, 16, 32),
        lowbd_entry!(aom_v_predictor_16x64_sse2, aom_v_predictor_16x64_c, 16, 64),
        lowbd_entry!(aom_v_predictor_32x8_sse2, aom_v_predictor_32x8_c, 32, 8),
        lowbd_entry!(aom_v_predictor_32x16_sse2, aom_v_predictor_32x16_c, 32, 16),
        lowbd_entry!(aom_v_predictor_32x64_sse2, aom_v_predictor_32x64_c, 32, 64),
        lowbd_entry!(aom_v_predictor_64x16_sse2, aom_v_predictor_64x16_c, 64, 16),
        lowbd_entry!(aom_v_predictor_64x32_sse2, aom_v_predictor_64x32_c, 64, 32),
        lowbd_entry!(aom_v_predictor_64x64_sse2, aom_v_predictor_64x64_c, 64, 64),
        lowbd_entry!(aom_h_predictor_4x8_sse2, aom_h_predictor_4x8_c, 4, 8),
        lowbd_entry!(aom_h_predictor_4x16_sse2, aom_h_predictor_4x16_c, 4, 16),
        lowbd_entry!(aom_h_predictor_8x4_sse2, aom_h_predictor_8x4_c, 8, 4),
        lowbd_entry!(aom_h_predictor_8x16_sse2, aom_h_predictor_8x16_c, 8, 16),
        lowbd_entry!(aom_h_predictor_8x32_sse2, aom_h_predictor_8x32_c, 8, 32),
        lowbd_entry!(aom_h_predictor_16x4_sse2, aom_h_predictor_16x4_c, 16, 4),
        lowbd_entry!(aom_h_predictor_16x8_sse2, aom_h_predictor_16x8_c, 16, 8),
        lowbd_entry!(aom_h_predictor_16x32_sse2, aom_h_predictor_16x32_c, 16, 32),
        lowbd_entry!(aom_h_predictor_16x64_sse2, aom_h_predictor_16x64_c, 16, 64),
        lowbd_entry!(aom_h_predictor_32x8_sse2, aom_h_predictor_32x8_c, 32, 8),
        lowbd_entry!(aom_h_predictor_32x16_sse2, aom_h_predictor_32x16_c, 32, 16),
        lowbd_entry!(aom_h_predictor_32x64_sse2, aom_h_predictor_32x64_c, 32, 64),
        lowbd_entry!(aom_h_predictor_64x16_sse2, aom_h_predictor_64x16_c, 64, 16),
        lowbd_entry!(aom_h_predictor_64x32_sse2, aom_h_predictor_64x32_c, 64, 32),
        lowbd_entry!(aom_h_predictor_64x64_sse2, aom_h_predictor_64x64_c, 64, 64),
    ]);
}

/// INSTANTIATE_TEST_SUITE_P(SSSE3, LowbdIntraPredTest, LowbdIntraPredTestVectorSsse3).
#[cfg(target_arch = "x86_64")]
#[test]
fn lowbd_intra_pred_ssse3_bitexact() {
    if !std::is_x86_feature_detected!("ssse3") {
        return;
    }
    run_all(&[
        lowbd_entry!(aom_paeth_predictor_4x4_ssse3, aom_paeth_predictor_4x4_c, 4, 4),
        lowbd_entry!(aom_paeth_predictor_4x8_ssse3, aom_paeth_predictor_4x8_c, 4, 8),
        lowbd_entry!(aom_paeth_predictor_4x16_ssse3, aom_paeth_predictor_4x16_c, 4, 16),
        lowbd_entry!(aom_paeth_predictor_8x4_ssse3, aom_paeth_predictor_8x4_c, 8, 4),
        lowbd_entry!(aom_paeth_predictor_8x8_ssse3, aom_paeth_predictor_8x8_c, 8, 8),
        lowbd_entry!(aom_paeth_predictor_8x16_ssse3, aom_paeth_predictor_8x16_c, 8, 16),
        lowbd_entry!(aom_paeth_predictor_8x32_ssse3, aom_paeth_predictor_8x32_c, 8, 32),
        lowbd_entry!(aom_paeth_predictor_16x4_ssse3, aom_paeth_predictor_16x4_c, 16, 4),
        lowbd_entry!(aom_paeth_predictor_16x8_ssse3, aom_paeth_predictor_16x8_c, 16, 8),
        lowbd_entry!(aom_paeth_predictor_16x16_ssse3, aom_paeth_predictor_16x16_c, 16, 16),
        lowbd_entry!(aom_paeth_predictor_16x32_ssse3, aom_paeth_predictor_16x32_c, 16, 32),
        lowbd_entry!(aom_paeth_predictor_16x64_ssse3, aom_paeth_predictor_16x64_c, 16, 64),
        lowbd_entry!(aom_paeth_predictor_32x8_ssse3, aom_paeth_predictor_32x8_c, 32, 8),
        lowbd_entry!(aom_paeth_predictor_32x16_ssse3, aom_paeth_predictor_32x16_c, 32, 16),
        lowbd_entry!(aom_paeth_predictor_32x32_ssse3, aom_paeth_predictor_32x32_c, 32, 32),
        lowbd_entry!(aom_paeth_predictor_32x64_ssse3, aom_paeth_predictor_32x64_c, 32, 64),
        lowbd_entry!(aom_paeth_predictor_64x16_ssse3, aom_paeth_predictor_64x16_c, 64, 16),
        lowbd_entry!(aom_paeth_predictor_64x32_ssse3, aom_paeth_predictor_64x32_c, 64, 32),
        lowbd_entry!(aom_paeth_predictor_64x64_ssse3, aom_paeth_predictor_64x64_c, 64, 64),
        lowbd_entry!(aom_smooth_predictor_4x4_ssse3, aom_smooth_predictor_4x4_c, 4, 4),
        lowbd_entry!(aom_smooth_predictor_4x8_ssse3, aom_smooth_predictor_4x8_c, 4, 8),
        lowbd_entry!(aom_smooth_predictor_4x16_ssse3, aom_smooth_predictor_4x16_c, 4, 16),
        lowbd_entry!(aom_smooth_predictor_8x4_ssse3, aom_smooth_predictor_8x4_c, 8, 4),
        lowbd_entry!(aom_smooth_predictor_8x8_ssse3, aom_smooth_predictor_8x8_c, 8, 8),
        lowbd_entry!(aom_smooth_predictor_8x16_ssse3, aom_smooth_predictor_8x16_c, 8, 16),
        lowbd_entry!(aom_smooth_predictor_8x32_ssse3, aom_smooth_predictor_8x32_c, 8, 32),
        lowbd_entry!(aom_smooth_predictor_16x4_ssse3, aom_smooth_predictor_16x4_c, 16, 4),
        lowbd_entry!(aom_smooth_predictor_16x8_ssse3, aom_smooth_predictor_16x8_c, 16, 8),
        lowbd_entry!(aom_smooth_predictor_16x16_ssse3, aom_smooth_predictor_16x16_c, 16, 16),
        lowbd_entry!(aom_smooth_predictor_16x32_ssse3, aom_smooth_predictor_16x32_c, 16, 32),
        lowbd_entry!(aom_smooth_predictor_16x64_ssse3, aom_smooth_predictor_16x64_c, 16, 64),
        lowbd_entry!(aom_smooth_predictor_32x8_ssse3, aom_smooth_predictor_32x8_c, 32, 8),
        lowbd_entry!(aom_smooth_predictor_32x16_ssse3, aom_smooth_predictor_32x16_c, 32, 16),
        lowbd_entry!(aom_smooth_predictor_32x32_ssse3, aom_smooth_predictor_32x32_c, 32, 32),
        lowbd_entry!(aom_smooth_predictor_32x64_ssse3, aom_smooth_predictor_32x64_c, 32, 64),
        lowbd_entry!(aom_smooth_predictor_64x16_ssse3, aom_smooth_predictor_64x16_c, 64, 16),
        lowbd_entry!(aom_smooth_predictor_64x32_ssse3, aom_smooth_predictor_64x32_c, 64, 32),
        lowbd_entry!(aom_smooth_predictor_64x64_ssse3, aom_smooth_predictor_64x64_c, 64, 64),
        lowbd_entry!(aom_smooth_v_predictor_4x4_ssse3, aom_smooth_v_predictor_4x4_c, 4, 4),
        lowbd_entry!(aom_smooth_v_predictor_4x8_ssse3, aom_smooth_v_predictor_4x8_c, 4, 8),
        lowbd_entry!(aom_smooth_v_predictor_4x16_ssse3, aom_smooth_v_predictor_4x16_c, 4, 16),
        lowbd_entry!(aom_smooth_v_predictor_8x4_ssse3, aom_smooth_v_predictor_8x4_c, 8, 4),
        lowbd_entry!(aom_smooth_v_predictor_8x8_ssse3, aom_smooth_v_predictor_8x8_c, 8, 8),
        lowbd_entry!(aom_smooth_v_predictor_8x16_ssse3, aom_smooth_v_predictor_8x16_c, 8, 16),
        lowbd_entry!(aom_smooth_v_predictor_8x32_ssse3, aom_smooth_v_predictor_8x32_c, 8, 32),
        lowbd_entry!(aom_smooth_v_predictor_16x4_ssse3, aom_smooth_v_predictor_16x4_c, 16, 4),
        lowbd_entry!(aom_smooth_v_predictor_16x8_ssse3, aom_smooth_v_predictor_16x8_c, 16, 8),
        lowbd_entry!(aom_smooth_v_predictor_16x16_ssse3, aom_smooth_v_predictor_16x16_c, 16, 16),
        lowbd_entry!(aom_smooth_v_predictor_16x32_ssse3, aom_smooth_v_predictor_16x32_c, 16, 32),
        lowbd_entry!(aom_smooth_v_predictor_16x64_ssse3, aom_smooth_v_predictor_16x64_c, 16, 64),
        lowbd_entry!(aom_smooth_v_predictor_32x8_ssse3, aom_smooth_v_predictor_32x8_c, 32, 8),
        lowbd_entry!(aom_smooth_v_predictor_32x16_ssse3, aom_smooth_v_predictor_32x16_c, 32, 16),
        lowbd_entry!(aom_smooth_v_predictor_32x32_ssse3, aom_smooth_v_predictor_32x32_c, 32, 32),
        lowbd_entry!(aom_smooth_v_predictor_32x64_ssse3, aom_smooth_v_predictor_32x64_c, 32, 64),
        lowbd_entry!(aom_smooth_v_predictor_64x16_ssse3, aom_smooth_v_predictor_64x16_c, 64, 16),
        lowbd_entry!(aom_smooth_v_predictor_64x32_ssse3, aom_smooth_v_predictor_64x32_c, 64, 32),
        lowbd_entry!(aom_smooth_v_predictor_64x64_ssse3, aom_smooth_v_predictor_64x64_c, 64, 64),
        lowbd_entry!(aom_smooth_h_predictor_4x4_ssse3, aom_smooth_h_predictor_4x4_c, 4, 4),
        lowbd_entry!(aom_smooth_h_predictor_4x8_ssse3, aom_smooth_h_predictor_4x8_c, 4, 8),
        lowbd_entry!(aom_smooth_h_predictor_4x16_ssse3, aom_smooth_h_predictor_4x16_c, 4, 16),
        lowbd_entry!(aom_smooth_h_predictor_8x4_ssse3, aom_smooth_h_predictor_8x4_c, 8, 4),
        lowbd_entry!(aom_smooth_h_predictor_8x8_ssse3, aom_smooth_h_predictor_8x8_c, 8, 8),
        lowbd_entry!(aom_smooth_h_predictor_8x16_ssse3, aom_smooth_h_predictor_8x16_c, 8, 16),
        lowbd_entry!(aom_smooth_h_predictor_8x32_ssse3, aom_smooth_h_predictor_8x32_c, 8, 32),
        lowbd_entry!(aom_smooth_h_predictor_16x4_ssse3, aom_smooth_h_predictor_16x4_c, 16, 4),
        lowbd_entry!(aom_smooth_h_predictor_16x8_ssse3, aom_smooth_h_predictor_16x8_c, 16, 8),
        lowbd_entry!(aom_smooth_h_predictor_16x16_ssse3, aom_smooth_h_predictor_16x16_c, 16, 16),
        lowbd_entry!(aom_smooth_h_predictor_16x32_ssse3, aom_smooth_h_predictor_16x32_c, 16, 32),
        lowbd_entry!(aom_smooth_h_predictor_16x64_ssse3, aom_smooth_h_predictor_16x64_c, 16, 64),
        lowbd_entry!(aom_smooth_h_predictor_32x8_ssse3, aom_smooth_h_predictor_32x8_c, 32, 8),
        lowbd_entry!(aom_smooth_h_predictor_32x16_ssse3, aom_smooth_h_predictor_32x16_c, 32, 16),
        lowbd_entry!(aom_smooth_h_predictor_32x32_ssse3, aom_smooth_h_predictor_32x32_c, 32, 32),
        lowbd_entry!(aom_smooth_h_predictor_32x64_ssse3, aom_smooth_h_predictor_32x64_c, 32, 64),
        lowbd_entry!(aom_smooth_h_predictor_64x16_ssse3, aom_smooth_h_predictor_64x16_c, 64, 16),
        lowbd_entry!(aom_smooth_h_predictor_64x32_ssse3, aom_smooth_h_predictor_64x32_c, 64, 32),
        lowbd_entry!(aom_smooth_h_predictor_64x64_ssse3, aom_smooth_h_predictor_64x64_c, 64, 64),
    ]);
}

/// INSTANTIATE_TEST_SUITE_P(AVX2, LowbdIntraPredTest, LowbdIntraPredTestVectorAvx2).
#[cfg(target_arch = "x86_64")]
#[test]
fn lowbd_intra_pred_avx2_bitexact() {
    if !std::is_x86_feature_detected!("avx2") {
        return;
    }
    run_all(&[
        lowbd_entry!(aom_dc_predictor_32x16_avx2, aom_dc_predictor_32x16_c, 32, 16),
        lowbd_entry!(aom_dc_predictor_32x32_avx2, aom_dc_predictor_32x32_c, 32, 32),
        lowbd_entry!(aom_dc_predictor_32x64_avx2, aom_dc_predictor_32x64_c, 32, 64),
        lowbd_entry!(aom_dc_predictor_64x16_avx2, aom_dc_predictor_64x16_c, 64, 16),
        lowbd_entry!(aom_dc_predictor_64x32_avx2, aom_dc_predictor_64x32_c, 64, 32),
        lowbd_entry!(aom_dc_predictor_64x64_avx2, aom_dc_predictor_64x64_c, 64, 64),
        lowbd_entry!(aom_dc_top_predictor_32x16_avx2, aom_dc_top_predictor_32x16_c, 32, 16),
        lowbd_entry!(aom_dc_top_predictor_32x32_avx2, aom_dc_top_predictor_32x32_c, 32, 32),
        lowbd_entry!(aom_dc_top_predictor_32x64_avx2, aom_dc_top_predictor_32x64_c, 32, 64),
        lowbd_entry!(aom_dc_top_predictor_64x16_avx2, aom_dc_top_predictor_64x16_c, 64, 16),
        lowbd_entry!(aom_dc_top_predictor_64x32_avx2, aom_dc_top_predictor_64x32_c, 64, 32),
        lowbd_entry!(aom_dc_top_predictor_64x64_avx2, aom_dc_top_predictor_64x64_c, 64, 64),
        lowbd_entry!(aom_dc_left_predictor_32x16_avx2, aom_dc_left_predictor_32x16_c, 32, 16),
        lowbd_entry!(aom_dc_left_predictor_32x32_avx2, aom_dc_left_predictor_32x32_c, 32, 32),
        lowbd_entry!(aom_dc_left_predictor_32x64_avx2, aom_dc_left_predictor_32x64_c, 32, 64),
        lowbd_entry!(aom_dc_left_predictor_64x16_avx2, aom_dc_left_predictor_64x16_c, 64, 16),
        lowbd_entry!(aom_dc_left_predictor_64x32_avx2, aom_dc_left_predictor_64x32_c, 64, 32),
        lowbd_entry!(aom_dc_left_predictor_64x64_avx2, aom_dc_left_predictor_64x64_c, 64, 64),
        lowbd_entry!(aom_dc_128_predictor_32x16_avx2, aom_dc_128_predictor_32x16_c, 32, 16),
        lowbd_entry!(aom_dc_128_predictor_32x32_avx2, aom_dc_128_predictor_32x32_c, 32, 32),
        lowbd_entry!(aom_dc_128_predictor_32x64_avx2, aom_dc_128_predictor_32x64_c, 32, 64),
        lowbd_entry!(aom_dc_128_predictor_64x16_avx2, aom_dc_128_predictor_64x16_c, 64, 16),
        lowbd_entry!(aom_dc_128_predictor_64x32_avx2, aom_dc_128_predictor_64x32_c, 64, 32),
        lowbd_entry!(aom_dc_128_predictor_64x64_avx2, aom_dc_128_predictor_64x64_c, 64, 64),
        lowbd_entry!(aom_v_predictor_32x16_avx2, aom_v_predictor_32x16_c, 32, 16),
        lowbd_entry!(aom_v_predictor_32x32_avx2, aom_v_predictor_32x32_c, 32, 32),
        lowbd_entry!(aom_v_predictor_32x64_avx2, aom_v_predictor_32x64_c, 32, 64),
        lowbd_entry!(aom_v_predictor_64x16_avx2, aom_v_predictor_64x16_c, 64, 16),
        lowbd_entry!(aom_v_predictor_64x32_avx2, aom_v_predictor_64x32_c, 64, 32),
        lowbd_entry!(aom_v_predictor_64x64_avx2, aom_v_predictor_64x64_c, 64, 64),
        lowbd_entry!(aom_h_predictor_32x32_avx2, aom_h_predictor_32x32_c, 32, 32),
        lowbd_entry!(aom_paeth_predictor_16x8_avx2, aom_paeth_predictor_16x8_c, 16, 8),
        lowbd_entry!(aom_paeth_predictor_16x16_avx2, aom_paeth_predictor_16x16_c, 16, 16),
        lowbd_entry!(aom_paeth_predictor_16x32_avx2, aom_paeth_predictor_16x32_c, 16, 32),
        lowbd_entry!(aom_paeth_predictor_32x16_avx2, aom_paeth_predictor_32x16_c, 32, 16),
        lowbd_entry!(aom_paeth_predictor_32x32_avx2, aom_paeth_predictor_32x32_c, 32, 32),
        lowbd_entry!(aom_paeth_predictor_32x64_avx2, aom_paeth_predictor_32x64_c, 32, 64),
        lowbd_entry!(aom_paeth_predictor_64x32_avx2, aom_paeth_predictor_64x32_c, 64, 32),
        lowbd_entry!(aom_paeth_predictor_64x64_avx2, aom_paeth_predictor_64x64_c, 64, 64),
    ]);
}
