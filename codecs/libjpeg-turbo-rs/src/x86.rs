//! The SSE2 and AVX loads and stores of the x86-64 kernels, over arrays
//! instead of pointers (ADR 0008, decision 4, after ADR 0007, decision 3).
//! Not a translation of an upstream file.
//!
//! Backed by the shared first-party `ferrisma-simd` crate (ADR 0003 amendment,
//! #552) with zero `unsafe` in this module, keeping the upstream intrinsic
//! names so kernel modules can import them next to a glob import of
//! `core::arch::x86_64`.

use core::arch::x86_64::{__m128, __m128i, __m256i};

pub use ferrisma_simd::pod::{Qword, Xmmword, Ymmword};

/// `_mm_loadu_si128` (`movdqu`, and the asm's `movdqa`): loads 16 bytes.
///
/// # Safety
///
/// SSE2 must be available, as it is on every x86-64 target.
#[target_feature(enable = "sse2")]
#[inline]
#[must_use]
pub fn _mm_loadu_si128<T: Xmmword>(a: &T) -> __m128i {
    ferrisma_simd::x86::array::loadu_si128(a)
}

/// `_mm_storeu_si128` (`movdqu`, and the asm's `movdqa`): stores 16 bytes.
///
/// # Safety
///
/// SSE2 must be available, as it is on every x86-64 target.
#[target_feature(enable = "sse2")]
#[inline]
pub fn _mm_storeu_si128<T: Xmmword>(a: &mut T, b: __m128i) {
    ferrisma_simd::x86::array::storeu_si128(a, b);
}

/// `_mm_loadl_epi64` (`movq` from memory): loads 8 bytes into the low half
/// and zeroes the high half.
///
/// # Safety
///
/// SSE2 must be available, as it is on every x86-64 target.
#[target_feature(enable = "sse2")]
#[inline]
#[must_use]
pub fn _mm_loadl_epi64<T: Qword>(a: &T) -> __m128i {
    ferrisma_simd::x86::array::loadl_epi64(a)
}

/// `_mm_storel_epi64` (`movq` to memory): stores the low 8 bytes.
///
/// # Safety
///
/// SSE2 must be available, as it is on every x86-64 target.
#[target_feature(enable = "sse2")]
#[inline]
pub fn _mm_storel_epi64<T: Qword>(a: &mut T, b: __m128i) {
    ferrisma_simd::x86::array::storel_epi64(a, b);
}

/// `_mm_loadu_ps` (`movups`, and the asm's `movaps`): loads 4 floats.
///
/// # Safety
///
/// SSE must be available, as it is on every x86-64 target.
#[target_feature(enable = "sse")]
#[inline]
#[must_use]
pub fn _mm_loadu_ps<T: Xmmword>(a: &T) -> __m128 {
    ferrisma_simd::x86::array::loadu_ps(a)
}

/// `_mm_storeu_ps` (`movups`, and the asm's `movaps`): stores 4 floats.
///
/// # Safety
///
/// SSE must be available, as it is on every x86-64 target.
#[target_feature(enable = "sse")]
#[inline]
pub fn _mm_storeu_ps<T: Xmmword>(a: &mut T, b: __m128) {
    ferrisma_simd::x86::array::storeu_ps(a, b);
}

/// `_mm256_loadu_si256` (`vmovdqu`, and the asm's `vmovdqa`): loads 32 bytes.
///
/// # Safety
///
/// AVX must be available. Only AVX2 kernels call it, and `jsimd` selects
/// them only when the CPU has AVX2.
#[target_feature(enable = "avx")]
#[inline]
#[must_use]
pub fn _mm256_loadu_si256<T: Ymmword>(a: &T) -> __m256i {
    ferrisma_simd::x86::array::loadu_si256(a)
}

/// `_mm256_storeu_si256` (`vmovdqu`, and the asm's `vmovdqa`): stores 32 bytes.
///
/// # Safety
///
/// AVX must be available. Only AVX2 kernels call it, and `jsimd` selects
/// them only when the CPU has AVX2.
#[target_feature(enable = "avx")]
#[inline]
pub fn _mm256_storeu_si256<T: Ymmword>(a: &mut T, b: __m256i) {
    ferrisma_simd::x86::array::storeu_si256(a, b);
}
