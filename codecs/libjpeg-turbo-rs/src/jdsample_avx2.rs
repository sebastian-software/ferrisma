// libjpeg-turbo 3.2.1, simd/x86_64/jdsample-avx2.asm:
//
// ;
// ; Upsampling (64-bit AVX2)
// ;
// ; Copyright 2009 Pierre Ossman <ossman@cendio.se> for Cendio AB
// ; Copyright (C) 2009, 2016, 2024-2026, D. R. Commander.
// ; Copyright (C) 2015, Intel Corporation.
// ; Copyright (C) 2018, Matthias Räncker.
// ; Copyright (C) 2023, Aliaksiej Kandracienka.
// ;
// ; Based on the x86 SIMD extension for IJG JPEG library
// ; Copyright (C) 1999-2006, MIYASAKA Masaru.
// ; For conditions of distribution and use, see copyright notice in jsimdext.inc
// ;
// ; This file should be assembled with NASM (Netwide Assembler) or Yasm.
//! Translation of `simd/x86_64/jdsample-avx2.asm` from libjpeg-turbo 3.2.1.
//!
//! Work package: 10 (x86-64 SIMD).
//!
//! The kernels serve `jdsample.c` through `simd/jsimd.c`'s entry points
//! (`jsimd.rs`), which store them in the `*_upsample_simd` slots of the
//! upsampler when the CPU has AVX2 and, for the fancy upsamplers, when
//! [`jconst_fancy_upsample_avx2`] is aligned to 32 bytes. Each kernel is AVX2
//! code, `#[target_feature(enable = "avx2")]`, which `jsimd` selects only
//! when `jpeg_simd_cpu_support` reports it (ADR 0008, decision 5).
//!
//! Each kernel pre-slices its input and output rows to exact vector counts
//! once per row so the column loops carry zero per-access bounds checks.
//! The fancy upsamplers handle non-multiple-of-32 widths by patching only a
//! copy of the final 32-byte input block rather than checking a dummy column
//! on every iteration, and widen unsigned bytes with `_mm256_cvtepu8_epi16`
//! (`vpmovzxbw`) with bit-identical results. The fancy h2v2 kernel computes
//! each 32-sample vertical block on the fly and derives the right-edge
//! neighbor sample directly from byte 0 of the next block, avoiding scratch
//! round-trips through the output rows and stack spills.

#![forbid(unsafe_code)]

#[cfg_attr(
    not(test),
    expect(
        clippy::wildcard_imports,
        reason = "ADR 0008: the intrinsics by name; Clippy skips test builds"
    )
)]
use core::arch::x86_64::*;

use crate::jmorecfg::{JDIMENSION, JSAMPLE};
use crate::jpeglib::{JSAMPROWS_AT, JSAMPROWS_MUT};
use crate::x86::{_mm_loadu_si128, _mm_storeu_si128, _mm256_loadu_si256, _mm256_storeu_si256};

/// `SIZEOF_XMMWORD` of `jsimdext.inc`: the bytes of an SSE register.
const SIZEOF_XMMWORD: usize = 16;

/// `SIZEOF_YMMWORD` of `jsimdext.inc`: the bytes of an AVX register.
const SIZEOF_YMMWORD: usize = 32;

/// `BYTE_BIT` of `jsimdext.inc`: `CHAR_BIT`.
const BYTE_BIT: i32 = 8;

// upstream: simd/x86_64/jdsample-avx2.asm jconst_fancy_upsample_avx2
/// The constants of the fancy upsamplers, with the asm's labels as fields
/// and its `ALIGNZ 32` alignment.
#[expect(non_snake_case, reason = "the asm's labels")]
#[expect(clippy::struct_field_names, reason = "the asm's labels")]
#[repr(C, align(32))]
pub struct JconstFancyUpsampleAvx2 {
    /// `PW_ONE`: `times 16 dw 1`.
    PW_ONE: [i16; 16],
    /// `PW_TWO`: `times 16 dw 2`.
    PW_TWO: [i16; 16],
    /// `PW_THREE`: `times 16 dw 3`.
    PW_THREE: [i16; 16],
    /// `PW_SEVEN`: `times 16 dw 7`.
    PW_SEVEN: [i16; 16],
    /// `PW_EIGHT`: `times 16 dw 8`.
    PW_EIGHT: [i16; 16],
}

// upstream: simd/x86_64/jdsample-avx2.asm jconst_fancy_upsample_avx2
/// `jconst_fancy_upsample_avx2`, which `jsimd.rs` checks for alignment.
#[expect(non_upper_case_globals, reason = "the asm's symbol")]
pub static jconst_fancy_upsample_avx2: JconstFancyUpsampleAvx2 = JconstFancyUpsampleAvx2 {
    PW_ONE: [1; 16],
    PW_TWO: [2; 16],
    PW_THREE: [3; 16],
    PW_SEVEN: [7; 16],
    PW_EIGHT: [8; 16],
};

/// Zero-extends the low 16 bytes and high 16 bytes of a 32-byte vector into
/// two 16-lane `u16` vectors `(lo, hi)`.
#[inline]
#[target_feature(enable = "avx2")]
fn zero_extend_u8_to_u16(v: __m256i) -> (__m256i, __m256i) {
    let lo = _mm256_cvtepu8_epi16(_mm256_castsi256_si128(v));
    let hi = _mm256_cvtepu8_epi16(_mm256_extracti128_si256::<1>(v));
    (lo, hi)
}

/// Core 32->64 sample fancy h2v1 upsampling step for one input vector `ymm1`,
/// with right-edge byte in `ymm6` (MSB) and left-edge byte in `ymm7` (LSB).
/// Returns the next left-edge vector `(byte 31, 0, ..., 0)`.
#[inline]
#[expect(
    clippy::used_underscore_items,
    reason = "the loads and stores of x86.rs have the intrinsics' names"
)]
#[target_feature(enable = "avx2")]
fn h2v1_fancy_block(
    ymm1: __m256i,
    ymm6: __m256i,
    ymm7: __m256i,
    ymm0: __m256i,
    consts: &JconstFancyUpsampleAvx2,
    dst: &mut [JSAMPLE; 2 * SIZEOF_YMMWORD],
) -> __m256i {
    // ymm1 = ( 0  1  2 ... 29 30 31)
    let mut ymm2 = _mm256_permute2x128_si256::<0x20>(ymm0, ymm1);
    ymm2 = _mm256_alignr_epi8::<15>(ymm1, ymm2); // (--  0  1 ... 28 29 30)
    let ymm4 = _mm256_permute2x128_si256::<0x03>(ymm0, ymm1);
    let mut ymm3 = _mm256_alignr_epi8::<1>(ymm4, ymm1); // ( 1  2  3 ... 30 31 --)

    ymm2 = _mm256_or_si256(ymm2, ymm7); // (-1  0  1 ... 28 29 30)
    ymm3 = _mm256_or_si256(ymm3, ymm6); // ( 1  2  3 ... 30 31 32)

    let next_left = _mm256_srli_si256::<15>(ymm4); // (31 -- -- ... -- -- --)

    let (mut cur_lo, mut cur_hi) = zero_extend_u8_to_u16(ymm1);
    let (mut left_lo, mut left_hi) = zero_extend_u8_to_u16(ymm2);
    let (mut right_lo, mut right_hi) = zero_extend_u8_to_u16(ymm3);

    let pw_three = _mm256_loadu_si256(&consts.PW_THREE);
    let pw_one = _mm256_loadu_si256(&consts.PW_ONE);
    let pw_two = _mm256_loadu_si256(&consts.PW_TWO);

    cur_lo = _mm256_mullo_epi16(cur_lo, pw_three);
    cur_hi = _mm256_mullo_epi16(cur_hi, pw_three);
    left_lo = _mm256_add_epi16(left_lo, pw_one);
    left_hi = _mm256_add_epi16(left_hi, pw_one);
    right_lo = _mm256_add_epi16(right_lo, pw_two);
    right_hi = _mm256_add_epi16(right_hi, pw_two);

    left_lo = _mm256_srli_epi16::<2>(_mm256_add_epi16(left_lo, cur_lo));
    left_hi = _mm256_srli_epi16::<2>(_mm256_add_epi16(left_hi, cur_hi));
    right_lo = _mm256_srli_epi16::<2>(_mm256_add_epi16(right_lo, cur_lo));
    right_hi = _mm256_srli_epi16::<2>(_mm256_add_epi16(right_hi, cur_hi));

    right_lo = _mm256_slli_epi16::<BYTE_BIT>(right_lo);
    right_hi = _mm256_slli_epi16::<BYTE_BIT>(right_hi);
    let out_lo = _mm256_or_si256(left_lo, right_lo);
    let out_hi = _mm256_or_si256(left_hi, right_hi);

    let (dst_vecs, _) = dst.as_chunks_mut::<SIZEOF_YMMWORD>();
    _mm256_storeu_si256(&mut dst_vecs[0], out_lo);
    _mm256_storeu_si256(&mut dst_vecs[1], out_hi);

    next_left
}

// Fancy processing for the common case of 2:1 horizontal and 1:1 vertical.
//
// The upsampling algorithm is linear interpolation between component centers,
// also known as a "triangle filter".  This is a good compromise between speed
// and visual quality.  The centers of the output components are 1/4 and 3/4 of
// the way between input component centers.

// upstream: simd/x86_64/jdsample-avx2.asm jsimd_h2v1_fancy_upsample_avx2
/// Fancy h2v1 upsampling of `max_v_samp_factor` rows of
/// `downsampled_width` samples.
///
/// # Panics
///
/// When a row is shorter than the kernel reads or writes.
///
/// # Safety
///
/// The CPU must have AVX2; `jsimd` selects the kernel only when
/// `jpeg_simd_cpu_support` reports it.
#[expect(
    clippy::used_underscore_items,
    reason = "the loads and stores of x86.rs have the intrinsics' names"
)]
#[target_feature(enable = "avx2")]
pub fn jsimd_h2v1_fancy_upsample_avx2(
    max_v_samp_factor: i32,
    downsampled_width: JDIMENSION,
    input_data: JSAMPROWS_AT<'_>,
    output_data_ptr: JSAMPROWS_MUT<'_, '_>,
) {
    let mut output_data = output_data_ptr;
    let consts = &jconst_fancy_upsample_avx2;

    let width = downsampled_width as usize; // colctr
    if width == 0 {
        return;
    }

    let mut rcx = i64::from(max_v_samp_factor); // rowctr
    if rcx == 0 {
        return;
    }

    let num_vecs = width.div_ceil(SIZEOF_YMMWORD);
    let rem = width & (SIZEOF_YMMWORD - 1);
    let in_bytes = num_vecs * SIZEOF_YMMWORD;
    let out_bytes = num_vecs * 2 * SIZEOF_YMMWORD;

    let ymm0: __m256i = _mm256_setzero_si256(); // ymm0 = (all 0's)
    let mut xmm9 = _mm_set1_epi8(-1);
    let xmm10: __m128i = _mm_srli_si128::<15>(xmm9);
    // (ff -- -- -- ... -- --) LSB is ff
    xmm9 = _mm_slli_si128::<15>(xmm9);
    let ymm9: __m256i =
        _mm256_permute2x128_si256::<1>(_mm256_zextsi128_si256(xmm9), _mm256_zextsi128_si256(xmm9));
    // (---- ---- ... ---- ---- ff) MSB is ff

    let mut row: usize = 0; // input_data, output_data
    // .rowloop:
    loop {
        let (in_chunks, _) =
            input_data.row(row.cast_signed())[..in_bytes].as_chunks::<SIZEOF_YMMWORD>();
        let (out_chunks, _) =
            output_data.row_mut(row)[..out_bytes].as_chunks_mut::<{ 2 * SIZEOF_YMMWORD }>();

        // Byte 0 of block 0 is never modified by the dummy sample (rem >= 1).
        let mut ymm7 = _mm256_and_si256(
            _mm256_zextsi128_si256(xmm10),
            _mm256_loadu_si256(&in_chunks[0]),
        );

        let (out_init, out_last) = out_chunks.split_at_mut(num_vecs - 1);

        // .columnloop: all interior blocks; byte 0 of the next block is never
        // the dummy sample, so no DummyRow check is needed here.
        for (pair, dst) in in_chunks.windows(2).zip(out_init) {
            let ymm1 = _mm256_loadu_si256(&pair[0]);
            let mut ymm6 = _mm256_loadu_si256(&pair[1]);
            ymm6 = _mm256_permute2x128_si256::<0x20>(ymm0, ymm6);
            ymm6 = _mm256_slli_si256::<15>(ymm6);
            ymm7 = h2v1_fancy_block(ymm1, ymm6, ymm7, ymm0, consts, dst);
        }

        // .columnloop_last: final 32-byte block, with dummy sample patched into
        // a stack copy when width is not a multiple of 32.
        let mut last_buf;
        let last_src = if rem != 0 {
            last_buf = in_chunks[num_vecs - 1];
            last_buf[rem] = last_buf[rem - 1];
            &last_buf
        } else {
            &in_chunks[num_vecs - 1]
        };
        let ymm1 = _mm256_loadu_si256(last_src);
        let ymm6 = _mm256_and_si256(ymm9, ymm1);
        let _ = h2v1_fancy_block(ymm1, ymm6, ymm7, ymm0, consts, &mut out_last[0]);

        row += 1; // input_data, output_data
        rcx -= 1; // rowctr
        if rcx <= 0 {
            break;
        }
    }
    // .return:
}

/// Core 32->64 sample fancy h2v2 horizontal pass for one output row.
/// Takes the 32 vertical-filtered 16-bit column sums `(int_lo, int_hi)`,
/// left neighbor in lane 0 of `wk_left`, right neighbor in lane 15 of
/// `wk_right`, writes 64 output bytes to `dst`, and returns the next
/// `wk_left` (lane 0 = `int_hi[15]`).
#[inline]
#[expect(
    clippy::used_underscore_items,
    reason = "the loads and stores of x86.rs have the intrinsics' names"
)]
#[target_feature(enable = "avx2")]
fn h2v2_horizontal_row(
    mut int_lo: __m256i,
    mut int_hi: __m256i,
    wk_left: __m256i,
    wk_right: __m256i,
    ymm8: __m256i,
    consts: &JconstFancyUpsampleAvx2,
    dst: &mut [JSAMPLE; 2 * SIZEOF_YMMWORD],
) -> __m256i {
    let lo_hi_lane = _mm256_permute2x128_si256::<0x03>(ymm8, int_lo);
    let mut odd_lo = _mm256_alignr_epi8::<2>(lo_hi_lane, int_lo); // ( 1..15, --)
    let hi_lo_lane = _mm256_permute2x128_si256::<0x20>(ymm8, int_hi);
    let carry_16 = _mm256_slli_si256::<14>(hi_lo_lane); // (--..--, 16)

    let carry_15 = _mm256_srli_si256::<14>(lo_hi_lane); // (15, --..--)
    let even_hi_shifted = _mm256_alignr_epi8::<14>(int_hi, hi_lo_lane); // (--, 16..30)

    odd_lo = _mm256_or_si256(odd_lo, carry_16); // ( 1..16)
    let mut even_hi = _mm256_or_si256(carry_15, even_hi_shifted); // (15..30)

    let hi_hi_lane = _mm256_permute2x128_si256::<0x03>(ymm8, int_hi);
    let mut odd_hi = _mm256_alignr_epi8::<2>(hi_hi_lane, int_hi); // (17..31, --)
    let next_left = _mm256_srli_si256::<14>(hi_hi_lane); // (31, --..--)
    let lo_lo_lane = _mm256_permute2x128_si256::<0x20>(ymm8, int_lo);
    let mut even_lo = _mm256_alignr_epi8::<14>(int_lo, lo_lo_lane); // (--,  0..14)

    even_lo = _mm256_or_si256(even_lo, wk_left); // (-1,  0..14)
    odd_hi = _mm256_or_si256(odd_hi, wk_right); // (17..31, 32)

    let pw_three = _mm256_loadu_si256(&consts.PW_THREE);
    let pw_eight = _mm256_loadu_si256(&consts.PW_EIGHT);
    let pw_seven = _mm256_loadu_si256(&consts.PW_SEVEN);

    int_lo = _mm256_mullo_epi16(int_lo, pw_three);
    int_hi = _mm256_mullo_epi16(int_hi, pw_three);
    even_lo = _mm256_add_epi16(even_lo, pw_eight);
    even_hi = _mm256_add_epi16(even_hi, pw_eight);
    odd_lo = _mm256_add_epi16(odd_lo, pw_seven);
    odd_hi = _mm256_add_epi16(odd_hi, pw_seven);

    even_lo = _mm256_srli_epi16::<4>(_mm256_add_epi16(even_lo, int_lo));
    even_hi = _mm256_srli_epi16::<4>(_mm256_add_epi16(even_hi, int_hi));
    odd_lo = _mm256_srli_epi16::<4>(_mm256_add_epi16(odd_lo, int_lo));
    odd_hi = _mm256_srli_epi16::<4>(_mm256_add_epi16(odd_hi, int_hi));

    odd_lo = _mm256_slli_epi16::<BYTE_BIT>(odd_lo);
    odd_hi = _mm256_slli_epi16::<BYTE_BIT>(odd_hi);
    let out_lo = _mm256_or_si256(even_lo, odd_lo);
    let out_hi = _mm256_or_si256(even_hi, odd_hi);

    let (dst_vecs, _) = dst.as_chunks_mut::<SIZEOF_YMMWORD>();
    _mm256_storeu_si256(&mut dst_vecs[0], out_lo);
    _mm256_storeu_si256(&mut dst_vecs[1], out_hi);

    next_left
}

/// Loads 32 bytes as two 16-lane `u16` vectors using folded 128-bit
/// `vpmovzxbw` loads.
#[inline]
#[expect(
    clippy::used_underscore_items,
    reason = "the loads and stores of x86.rs have the intrinsics' names"
)]
#[target_feature(enable = "avx2")]
fn load_u8x32_as_u16(src: &[JSAMPLE; SIZEOF_YMMWORD]) -> (__m256i, __m256i) {
    let (halves, _) = src.as_chunks::<SIZEOF_XMMWORD>();
    let lo = _mm256_cvtepu8_epi16(_mm_loadu_si128(&halves[0]));
    let hi = _mm256_cvtepu8_epi16(_mm_loadu_si128(&halves[1]));
    (lo, hi)
}

/// Places a 16-bit column sum in lane 15 of a zeroed `ymm` vector (`wk[2]`/`wk[3]`).
#[inline]
#[target_feature(enable = "avx2")]
fn right_neighbor_sum(val: i32, zero: __m256i) -> __m256i {
    let xmm = _mm_slli_si128::<14>(_mm_cvtsi32_si128(val));
    _mm256_inserti128_si256::<1>(zero, xmm)
}

// Fancy processing for the common case of 2:1 horizontal and 2:1 vertical.
// Again a triangle filter; see comments for h2v1 case, above.

// upstream: simd/x86_64/jdsample-avx2.asm jsimd_h2v2_fancy_upsample_avx2
/// Fancy h2v2 upsampling of `max_v_samp_factor` output rows from the input
/// rows and the context rows above and below them.
///
/// # Panics
///
/// When a row is shorter than the kernel reads or writes, or a context row
/// lies outside the input's row list.
///
/// # Safety
///
/// The CPU must have AVX2; `jsimd` selects the kernel only when
/// `jpeg_simd_cpu_support` reports it.
#[expect(
    clippy::used_underscore_items,
    reason = "the loads and stores of x86.rs have the intrinsics' names"
)]
#[target_feature(enable = "avx2")]
pub fn jsimd_h2v2_fancy_upsample_avx2(
    max_v_samp_factor: i32,
    downsampled_width: JDIMENSION,
    input_data: JSAMPROWS_AT<'_>,
    output_data_ptr: JSAMPROWS_MUT<'_, '_>,
) {
    let mut output_data = output_data_ptr;
    let consts = &jconst_fancy_upsample_avx2;

    let width = downsampled_width as usize; // colctr
    if width == 0 {
        return;
    }

    let mut rcx = i64::from(max_v_samp_factor); // rowctr
    if rcx == 0 {
        return;
    }

    let num_vecs = width.div_ceil(SIZEOF_YMMWORD);
    let rem = width & (SIZEOF_YMMWORD - 1);
    let in_bytes = num_vecs * SIZEOF_YMMWORD;
    let out_bytes = num_vecs * 2 * SIZEOF_YMMWORD;

    let ymm8 = _mm256_setzero_si256(); // ymm8 = (all 0's)
    let mut xmm9 = _mm_set1_epi8(-1);
    xmm9 = _mm_slli_si128::<14>(xmm9);
    let ymm9 =
        _mm256_permute2x128_si256::<1>(_mm256_zextsi128_si256(xmm9), _mm256_zextsi128_si256(xmm9));
    // (---- ---- ... ---- ---- ffff) MSB word is ffff

    let mut inrow: isize = 0; // input_data
    let mut outrow: usize = 0; // output_data
    // .rowloop:
    loop {
        let (above_chunks, _) = input_data.row(inrow - 1)[..in_bytes].as_chunks::<SIZEOF_YMMWORD>();
        let (cur_chunks, _) = input_data.row(inrow)[..in_bytes].as_chunks::<SIZEOF_YMMWORD>();
        let (below_chunks, _) = input_data.row(inrow + 1)[..in_bytes].as_chunks::<SIZEOF_YMMWORD>();
        let (out0_row, out1_row) = output_data.two_rows_mut(outrow);
        let (out0_chunks, _) = out0_row[..out_bytes].as_chunks_mut::<{ 2 * SIZEOF_YMMWORD }>();
        let (out1_chunks, _) = out1_row[..out_bytes].as_chunks_mut::<{ 2 * SIZEOF_YMMWORD }>();

        // Left-edge boundary for column 0: byte 0 of block 0 is never the dummy
        // sample (rem >= 1).
        let c0 = i32::from(cur_chunks[0][0]) * 3;
        let mut wk0 = _mm256_zextsi128_si256(_mm_cvtsi32_si128(c0 + i32::from(above_chunks[0][0])));
        let mut wk1 = _mm256_zextsi128_si256(_mm_cvtsi32_si128(c0 + i32::from(below_chunks[0][0])));

        let last_idx = num_vecs - 1;
        let (out0_init, out0_last) = out0_chunks.split_at_mut(last_idx);
        let (out1_init, out1_last) = out1_chunks.split_at_mut(last_idx);

        // .columnloop: all interior blocks; byte 0 of block k+1 is never the
        // dummy sample, so no DummyRow branch is needed in the hot loop.
        for ((((a_pair, c_pair), b_pair), dst0), dst1) in above_chunks
            .windows(2)
            .zip(cur_chunks.windows(2))
            .zip(below_chunks.windows(2))
            .zip(out0_init)
            .zip(out1_init)
        {
            let pw_three = _mm256_loadu_si256(&consts.PW_THREE);
            let (mut cur_lo, mut cur_hi) = load_u8x32_as_u16(&c_pair[0]);
            cur_lo = _mm256_mullo_epi16(cur_lo, pw_three);
            cur_hi = _mm256_mullo_epi16(cur_hi, pw_three);

            let nc = i32::from(c_pair[1][0]) * 3;
            let wk2 = right_neighbor_sum(nc + i32::from(a_pair[1][0]), ymm8);
            let wk3 = right_neighbor_sum(nc + i32::from(b_pair[1][0]), ymm8);

            let (above_lo, above_hi) = load_u8x32_as_u16(&a_pair[0]);
            let int0_lo = _mm256_add_epi16(above_lo, cur_lo);
            let int0_hi = _mm256_add_epi16(above_hi, cur_hi);
            wk0 = h2v2_horizontal_row(int0_lo, int0_hi, wk0, wk2, ymm8, consts, dst0);

            let (below_lo, below_hi) = load_u8x32_as_u16(&b_pair[0]);
            let int1_lo = _mm256_add_epi16(below_lo, cur_lo);
            let int1_hi = _mm256_add_epi16(below_hi, cur_hi);
            wk1 = h2v2_horizontal_row(int1_lo, int1_hi, wk1, wk3, ymm8, consts, dst1);
        }

        // .columnloop_last: final 32-byte block, patching a stack copy when
        // width is not a multiple of 32.
        let (mut last_above_buf, mut last_cur_buf, mut last_below_buf);
        let (last_above, last_cur, last_below) = if rem != 0 {
            last_above_buf = above_chunks[last_idx];
            last_above_buf[rem] = last_above_buf[rem - 1];
            last_cur_buf = cur_chunks[last_idx];
            last_cur_buf[rem] = last_cur_buf[rem - 1];
            last_below_buf = below_chunks[last_idx];
            last_below_buf[rem] = last_below_buf[rem - 1];
            (&last_above_buf, &last_cur_buf, &last_below_buf)
        } else {
            (
                &above_chunks[last_idx],
                &cur_chunks[last_idx],
                &below_chunks[last_idx],
            )
        };

        let pw_three = _mm256_loadu_si256(&consts.PW_THREE);
        let (mut cur_lo, mut cur_hi) = load_u8x32_as_u16(last_cur);
        cur_lo = _mm256_mullo_epi16(cur_lo, pw_three);
        cur_hi = _mm256_mullo_epi16(cur_hi, pw_three);

        let (above_lo, above_hi) = load_u8x32_as_u16(last_above);
        let int0_lo = _mm256_add_epi16(above_lo, cur_lo);
        let int0_hi = _mm256_add_epi16(above_hi, cur_hi);
        let wk2 = _mm256_and_si256(ymm9, int0_hi);
        let _ = h2v2_horizontal_row(int0_lo, int0_hi, wk0, wk2, ymm8, consts, &mut out0_last[0]);

        let (below_lo, below_hi) = load_u8x32_as_u16(last_below);
        let int1_lo = _mm256_add_epi16(below_lo, cur_lo);
        let int1_hi = _mm256_add_epi16(below_hi, cur_hi);
        let wk3 = _mm256_and_si256(ymm9, int1_hi);
        let _ = h2v2_horizontal_row(int1_lo, int1_hi, wk1, wk3, ymm8, consts, &mut out1_last[0]);

        inrow += 1; // input_data
        outrow += 2; // output_data
        rcx -= 2; // rowctr
        if rcx <= 0 {
            break;
        }
    }
    // .return:
}

// Fast processing for the common case of 2:1 horizontal and 1:1 vertical.
// It's still a box filter.

// upstream: simd/x86_64/jdsample-avx2.asm jsimd_h2v1_upsample_avx2
/// Plain h2v1 upsampling of `max_v_samp_factor` rows into rows of
/// `output_width` samples.
///
/// # Panics
///
/// When a row is shorter than the kernel reads or writes.
///
/// # Safety
///
/// The CPU must have AVX2; `jsimd` selects the kernel only when
/// `jpeg_simd_cpu_support` reports it.
#[expect(
    clippy::used_underscore_items,
    reason = "the loads and stores of x86.rs have the intrinsics' names"
)]
#[target_feature(enable = "avx2")]
pub fn jsimd_h2v1_upsample_avx2(
    max_v_samp_factor: i32,
    output_width: JDIMENSION,
    input_data: JSAMPROWS_AT<'_>,
    output_data_ptr: JSAMPROWS_MUT<'_, '_>,
) {
    let mut output_data = output_data_ptr;

    let mut rdx = output_width as usize;
    rdx = (rdx + (SIZEOF_YMMWORD - 1)) & !(SIZEOF_YMMWORD - 1);
    if rdx == 0 {
        return;
    }

    let mut rcx = i64::from(max_v_samp_factor); // rowctr
    if rcx == 0 {
        return;
    }

    let in_bytes = rdx / 2;
    let mut row: usize = 0; // input_data, output_data
    // .rowloop:
    loop {
        let inptr = &input_data.row(row.cast_signed())[..in_bytes];
        let outptr = &mut output_data.row_mut(row)[..rdx];
        let (in_chunks, in_tail) = inptr.as_chunks::<SIZEOF_YMMWORD>();
        let (out_chunks, out_tail) = outptr.as_chunks_mut::<{ 2 * SIZEOF_YMMWORD }>();

        // .columnloop (.above_16):
        for (src, dst) in in_chunks.iter().zip(out_chunks) {
            let mut ymm0 = _mm256_loadu_si256(src);
            ymm0 = _mm256_permute4x64_epi64::<0xd8>(ymm0);
            let ymm1 = _mm256_unpackhi_epi8(ymm0, ymm0);
            ymm0 = _mm256_unpacklo_epi8(ymm0, ymm0);

            let (dst_vecs, _) = dst.as_chunks_mut::<SIZEOF_YMMWORD>();
            _mm256_storeu_si256(&mut dst_vecs[0], ymm0);
            _mm256_storeu_si256(&mut dst_vecs[1], ymm1);
        }

        // Trailing 16 -> 32 samples when rdx is an odd multiple of 32.
        if let (Some(src), Some(dst)) = (
            in_tail.first_chunk::<SIZEOF_XMMWORD>(),
            out_tail.first_chunk_mut::<SIZEOF_YMMWORD>(),
        ) {
            let mut xmm0 = _mm_loadu_si128(src);
            let xmm1 = _mm_unpackhi_epi8(xmm0, xmm0);
            xmm0 = _mm_unpacklo_epi8(xmm0, xmm0);

            let (dst_vecs, _) = dst.as_chunks_mut::<SIZEOF_XMMWORD>();
            _mm_storeu_si128(&mut dst_vecs[0], xmm0);
            _mm_storeu_si128(&mut dst_vecs[1], xmm1);
        }

        // .nextrow:
        row += 1; // input_data, output_data
        rcx -= 1; // rowctr
        if rcx <= 0 {
            break;
        }
    }
    // .return:
}

// Fast processing for the common case of 2:1 horizontal and 2:1 vertical.
// It's still a box filter.

// upstream: simd/x86_64/jdsample-avx2.asm jsimd_h2v2_upsample_avx2
/// Plain h2v2 upsampling of `max_v_samp_factor` output rows of
/// `output_width` samples.
///
/// # Panics
///
/// When a row is shorter than the kernel reads or writes.
///
/// # Safety
///
/// The CPU must have AVX2; `jsimd` selects the kernel only when
/// `jpeg_simd_cpu_support` reports it.
#[expect(
    clippy::used_underscore_items,
    reason = "the loads and stores of x86.rs have the intrinsics' names"
)]
#[target_feature(enable = "avx2")]
pub fn jsimd_h2v2_upsample_avx2(
    max_v_samp_factor: i32,
    output_width: JDIMENSION,
    input_data: JSAMPROWS_AT<'_>,
    output_data_ptr: JSAMPROWS_MUT<'_, '_>,
) {
    let mut output_data = output_data_ptr;

    let mut rdx = output_width as usize;
    rdx = (rdx + (SIZEOF_YMMWORD - 1)) & !(SIZEOF_YMMWORD - 1);
    if rdx == 0 {
        return;
    }

    let mut rcx = i64::from(max_v_samp_factor); // rowctr
    if rcx == 0 {
        return;
    }

    let in_bytes = rdx / 2;
    let mut inrow: isize = 0; // input_data
    let mut outrow: usize = 0; // output_data
    // .rowloop:
    loop {
        let inptr = &input_data.row(inrow)[..in_bytes];
        let (out0_row, out1_row) = output_data.two_rows_mut(outrow);
        let outptr0 = &mut out0_row[..rdx];
        let outptr1 = &mut out1_row[..rdx];
        let (in_chunks, in_tail) = inptr.as_chunks::<SIZEOF_YMMWORD>();
        let (out0_chunks, out0_tail) = outptr0.as_chunks_mut::<{ 2 * SIZEOF_YMMWORD }>();
        let (out1_chunks, out1_tail) = outptr1.as_chunks_mut::<{ 2 * SIZEOF_YMMWORD }>();

        // .columnloop (.above_16):
        for ((src, dst0), dst1) in in_chunks.iter().zip(out0_chunks).zip(out1_chunks) {
            let mut ymm0 = _mm256_loadu_si256(src);
            ymm0 = _mm256_permute4x64_epi64::<0xd8>(ymm0);
            let ymm1 = _mm256_unpackhi_epi8(ymm0, ymm0);
            ymm0 = _mm256_unpacklo_epi8(ymm0, ymm0);

            let (dst0_vecs, _) = dst0.as_chunks_mut::<SIZEOF_YMMWORD>();
            let (dst1_vecs, _) = dst1.as_chunks_mut::<SIZEOF_YMMWORD>();
            _mm256_storeu_si256(&mut dst0_vecs[0], ymm0);
            _mm256_storeu_si256(&mut dst0_vecs[1], ymm1);
            _mm256_storeu_si256(&mut dst1_vecs[0], ymm0);
            _mm256_storeu_si256(&mut dst1_vecs[1], ymm1);
        }

        // Trailing 16 -> 32 samples when rdx is an odd multiple of 32.
        if let (Some(src), Some(dst0), Some(dst1)) = (
            in_tail.first_chunk::<SIZEOF_XMMWORD>(),
            out0_tail.first_chunk_mut::<SIZEOF_YMMWORD>(),
            out1_tail.first_chunk_mut::<SIZEOF_YMMWORD>(),
        ) {
            let mut xmm0 = _mm_loadu_si128(src);
            let xmm1 = _mm_unpackhi_epi8(xmm0, xmm0);
            xmm0 = _mm_unpacklo_epi8(xmm0, xmm0);

            let (dst0_vecs, _) = dst0.as_chunks_mut::<SIZEOF_XMMWORD>();
            let (dst1_vecs, _) = dst1.as_chunks_mut::<SIZEOF_XMMWORD>();
            _mm_storeu_si128(&mut dst0_vecs[0], xmm0);
            _mm_storeu_si128(&mut dst0_vecs[1], xmm1);
            _mm_storeu_si128(&mut dst1_vecs[0], xmm0);
            _mm_storeu_si128(&mut dst1_vecs[1], xmm1);
        }

        // .nextrow:
        inrow += 1; // input_data
        outrow += 2; // output_data
        rcx -= 2; // rowctr
        if rcx <= 0 {
            break;
        }
    }
    // .return:
}
