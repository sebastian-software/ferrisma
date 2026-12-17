//! Checked unaligned x86 / x86-64 SIMD loads and stores.
//!
//! - Top-level functions take slices `&[T]` / `&mut [T]` over [`Lane`] and
//!   enforce the byte span with a release `assert!` before issuing the
//!   unaligned intrinsic.
//! - [`mod@array`] functions take references to statically sized plain-data arrays
//!   ([`Qword`](crate::pod::Qword), [`Xmmword`](crate::pod::Xmmword),
//!   [`Ymmword`](crate::pod::Ymmword)) with zero runtime bounds checks.
//!
//! Calling any function here from a function carrying the matching (or a
//! superset) `#[target_feature]` attribute is safe in Rust 1.86+ and inlines
//! directly to the underlying instruction.

#![allow(
    unsafe_code,
    reason = "ADR-0020: checked unaligned x86 SIMD load/store intrinsics"
)]

#[cfg(target_arch = "x86")]
use core::arch::x86 as arch;
#[cfg(target_arch = "x86_64")]
use core::arch::x86_64 as arch;

use arch::{__m128, __m128d, __m128i, __m256, __m256d, __m256i, __m512, __m512d};

use crate::pod::Lane;

/// Loads the first 8 bytes of `src` into the low half of a 128-bit integer
/// vector and zeroes the high half (`_mm_loadl_epi64`).
///
/// # Panics
///
/// Panics if `src` spans fewer than 8 bytes.
///
/// # Safety
///
/// The executing CPU must support SSE2. Inside a function with `#[target_feature(enable = "sse2")]`, Rust permits a safe call because that requirement is upheld at the caller's entry point.
#[target_feature(enable = "sse2")]
#[inline]
#[must_use]
pub fn loadl_epi64<T: Lane>(src: &[T]) -> __m128i {
    assert!(
        size_of_val(src) >= 8,
        "an 8-byte load past the end of a slice"
    );
    // SAFETY: `size_of_val(src) >= 8` guarantees 8 readable initialized bytes,
    // `Lane` has no padding bytes, and `_mm_loadl_epi64` has no alignment requirement.
    unsafe { arch::_mm_loadl_epi64(src.as_ptr().cast()) }
}

/// Stores the low 8 bytes of `value` into the first 8 bytes of `dst`
/// (`_mm_storel_epi64`).
///
/// # Panics
///
/// Panics if `dst` spans fewer than 8 bytes.
///
/// # Safety
///
/// The executing CPU must support SSE2. Inside a function with `#[target_feature(enable = "sse2")]`, Rust permits a safe call because that requirement is upheld at the caller's entry point.
#[target_feature(enable = "sse2")]
#[inline]
pub fn storel_epi64<T: Lane>(dst: &mut [T], value: __m128i) {
    assert!(
        size_of_val(dst) >= 8,
        "an 8-byte store past the end of a slice"
    );
    // SAFETY: `size_of_val(dst) >= 8` guarantees 8 exclusively writable bytes,
    // every bit pattern is a valid `Lane`, and `_mm_storel_epi64` has no alignment requirement.
    unsafe { arch::_mm_storel_epi64(dst.as_mut_ptr().cast(), value) }
}

/// Loads the first 16 bytes of `src` (`_mm_loadu_si128`).
///
/// # Panics
///
/// Panics if `src` spans fewer than 16 bytes.
///
/// # Safety
///
/// The executing CPU must support SSE2. Inside a function with `#[target_feature(enable = "sse2")]`, Rust permits a safe call because that requirement is upheld at the caller's entry point.
#[target_feature(enable = "sse2")]
#[inline]
#[must_use]
pub fn loadu_si128<T: Lane>(src: &[T]) -> __m128i {
    assert!(
        size_of_val(src) >= 16,
        "a 16-byte load past the end of a slice"
    );
    // SAFETY: `size_of_val(src) >= 16` guarantees 16 readable initialized bytes,
    // `Lane` has no padding bytes, and `_mm_loadu_si128` is unaligned.
    unsafe { arch::_mm_loadu_si128(src.as_ptr().cast()) }
}

/// Stores `value` into the first 16 bytes of `dst` (`_mm_storeu_si128`).
///
/// # Panics
///
/// Panics if `dst` spans fewer than 16 bytes.
///
/// # Safety
///
/// The executing CPU must support SSE2. Inside a function with `#[target_feature(enable = "sse2")]`, Rust permits a safe call because that requirement is upheld at the caller's entry point.
#[target_feature(enable = "sse2")]
#[inline]
pub fn storeu_si128<T: Lane>(dst: &mut [T], value: __m128i) {
    assert!(
        size_of_val(dst) >= 16,
        "a 16-byte store past the end of a slice"
    );
    // SAFETY: `size_of_val(dst) >= 16` guarantees 16 exclusively writable bytes,
    // every bit pattern is a valid `Lane`, and `_mm_storeu_si128` is unaligned.
    unsafe { arch::_mm_storeu_si128(dst.as_mut_ptr().cast(), value) }
}

/// Loads the first 16 bytes of `src` as four `f32` lanes (`_mm_loadu_ps`).
///
/// # Panics
///
/// Panics if `src` spans fewer than 16 bytes.
///
/// # Safety
///
/// The executing CPU must support SSE. Inside a function with `#[target_feature(enable = "sse")]`, Rust permits a safe call because that requirement is upheld at the caller's entry point.
#[target_feature(enable = "sse")]
#[inline]
#[must_use]
pub fn loadu_ps<T: Lane>(src: &[T]) -> __m128 {
    assert!(
        size_of_val(src) >= 16,
        "a 16-byte load past the end of a slice"
    );
    // SAFETY: `size_of_val(src) >= 16` guarantees 16 readable initialized bytes,
    // `Lane` has no padding bytes, and `_mm_loadu_ps` is unaligned.
    unsafe { arch::_mm_loadu_ps(src.as_ptr().cast()) }
}

/// Stores four `f32` lanes into the first 16 bytes of `dst` (`_mm_storeu_ps`).
///
/// # Panics
///
/// Panics if `dst` spans fewer than 16 bytes.
///
/// # Safety
///
/// The executing CPU must support SSE. Inside a function with `#[target_feature(enable = "sse")]`, Rust permits a safe call because that requirement is upheld at the caller's entry point.
#[target_feature(enable = "sse")]
#[inline]
pub fn storeu_ps<T: Lane>(dst: &mut [T], value: __m128) {
    assert!(
        size_of_val(dst) >= 16,
        "a 16-byte store past the end of a slice"
    );
    // SAFETY: `size_of_val(dst) >= 16` guarantees 16 exclusively writable bytes,
    // every bit pattern is a valid `Lane`, and `_mm_storeu_ps` is unaligned.
    unsafe { arch::_mm_storeu_ps(dst.as_mut_ptr().cast(), value) }
}

/// Loads the first 16 bytes of `src` as two `f64` lanes (`_mm_loadu_pd`).
///
/// # Panics
///
/// Panics if `src` spans fewer than 16 bytes.
///
/// # Safety
///
/// The executing CPU must support SSE2. Inside a function with `#[target_feature(enable = "sse2")]`, Rust permits a safe call because that requirement is upheld at the caller's entry point.
#[target_feature(enable = "sse2")]
#[inline]
#[must_use]
pub fn loadu_pd<T: Lane>(src: &[T]) -> __m128d {
    assert!(
        size_of_val(src) >= 16,
        "a 16-byte load past the end of a slice"
    );
    // SAFETY: `size_of_val(src) >= 16` guarantees 16 readable initialized bytes,
    // `Lane` has no padding bytes, and `_mm_loadu_pd` is unaligned.
    unsafe { arch::_mm_loadu_pd(src.as_ptr().cast()) }
}

/// Stores two `f64` lanes into the first 16 bytes of `dst` (`_mm_storeu_pd`).
///
/// # Panics
///
/// Panics if `dst` spans fewer than 16 bytes.
///
/// # Safety
///
/// The executing CPU must support SSE2. Inside a function with `#[target_feature(enable = "sse2")]`, Rust permits a safe call because that requirement is upheld at the caller's entry point.
#[target_feature(enable = "sse2")]
#[inline]
pub fn storeu_pd<T: Lane>(dst: &mut [T], value: __m128d) {
    assert!(
        size_of_val(dst) >= 16,
        "a 16-byte store past the end of a slice"
    );
    // SAFETY: `size_of_val(dst) >= 16` guarantees 16 exclusively writable bytes,
    // every bit pattern is a valid `Lane`, and `_mm_storeu_pd` is unaligned.
    unsafe { arch::_mm_storeu_pd(dst.as_mut_ptr().cast(), value) }
}

/// Loads the first 32 bytes of `src` (`_mm256_loadu_si256`).
///
/// # Panics
///
/// Panics if `src` spans fewer than 32 bytes.
///
/// # Safety
///
/// The executing CPU must support AVX. Inside a function with `#[target_feature(enable = "avx")]`, Rust permits a safe call because that requirement is upheld at the caller's entry point.
#[target_feature(enable = "avx")]
#[inline]
#[must_use]
pub fn loadu_si256<T: Lane>(src: &[T]) -> __m256i {
    assert!(
        size_of_val(src) >= 32,
        "a 32-byte load past the end of a slice"
    );
    // SAFETY: `size_of_val(src) >= 32` guarantees 32 readable initialized bytes,
    // `Lane` has no padding bytes, and `_mm256_loadu_si256` is unaligned.
    unsafe { arch::_mm256_loadu_si256(src.as_ptr().cast()) }
}

/// Stores `value` into the first 32 bytes of `dst` (`_mm256_storeu_si256`).
///
/// # Panics
///
/// Panics if `dst` spans fewer than 32 bytes.
///
/// # Safety
///
/// The executing CPU must support AVX. Inside a function with `#[target_feature(enable = "avx")]`, Rust permits a safe call because that requirement is upheld at the caller's entry point.
#[target_feature(enable = "avx")]
#[inline]
pub fn storeu_si256<T: Lane>(dst: &mut [T], value: __m256i) {
    assert!(
        size_of_val(dst) >= 32,
        "a 32-byte store past the end of a slice"
    );
    // SAFETY: `size_of_val(dst) >= 32` guarantees 32 exclusively writable bytes,
    // every bit pattern is a valid `Lane`, and `_mm256_storeu_si256` is unaligned.
    unsafe { arch::_mm256_storeu_si256(dst.as_mut_ptr().cast(), value) }
}

/// Loads the first 32 bytes of `src` as eight `f32` lanes (`_mm256_loadu_ps`).
///
/// # Panics
///
/// Panics if `src` spans fewer than 32 bytes.
///
/// # Safety
///
/// The executing CPU must support AVX. Inside a function with `#[target_feature(enable = "avx")]`, Rust permits a safe call because that requirement is upheld at the caller's entry point.
#[target_feature(enable = "avx")]
#[inline]
#[must_use]
pub fn loadu_ps256<T: Lane>(src: &[T]) -> __m256 {
    assert!(
        size_of_val(src) >= 32,
        "a 32-byte load past the end of a slice"
    );
    // SAFETY: `size_of_val(src) >= 32` guarantees 32 readable initialized bytes,
    // `Lane` has no padding bytes, and `_mm256_loadu_ps` is unaligned.
    unsafe { arch::_mm256_loadu_ps(src.as_ptr().cast()) }
}

/// Stores eight `f32` lanes into the first 32 bytes of `dst` (`_mm256_storeu_ps`).
///
/// # Panics
///
/// Panics if `dst` spans fewer than 32 bytes.
///
/// # Safety
///
/// The executing CPU must support AVX. Inside a function with `#[target_feature(enable = "avx")]`, Rust permits a safe call because that requirement is upheld at the caller's entry point.
#[target_feature(enable = "avx")]
#[inline]
pub fn storeu_ps256<T: Lane>(dst: &mut [T], value: __m256) {
    assert!(
        size_of_val(dst) >= 32,
        "a 32-byte store past the end of a slice"
    );
    // SAFETY: `size_of_val(dst) >= 32` guarantees 32 exclusively writable bytes,
    // every bit pattern is a valid `Lane`, and `_mm256_storeu_ps` is unaligned.
    unsafe { arch::_mm256_storeu_ps(dst.as_mut_ptr().cast(), value) }
}

/// Loads the first 32 bytes of `src` as four `f64` lanes (`_mm256_loadu_pd`).
///
/// # Panics
///
/// Panics if `src` spans fewer than 32 bytes.
///
/// # Safety
///
/// The executing CPU must support AVX. Inside a function with `#[target_feature(enable = "avx")]`, Rust permits a safe call because that requirement is upheld at the caller's entry point.
#[target_feature(enable = "avx")]
#[inline]
#[must_use]
pub fn loadu_pd256<T: Lane>(src: &[T]) -> __m256d {
    assert!(
        size_of_val(src) >= 32,
        "a 32-byte load past the end of a slice"
    );
    // SAFETY: `size_of_val(src) >= 32` guarantees 32 readable initialized bytes,
    // `Lane` has no padding bytes, and `_mm256_loadu_pd` is unaligned.
    unsafe { arch::_mm256_loadu_pd(src.as_ptr().cast()) }
}

/// Stores four `f64` lanes into the first 32 bytes of `dst` (`_mm256_storeu_pd`).
///
/// # Panics
///
/// Panics if `dst` spans fewer than 32 bytes.
///
/// # Safety
///
/// The executing CPU must support AVX. Inside a function with `#[target_feature(enable = "avx")]`, Rust permits a safe call because that requirement is upheld at the caller's entry point.
#[target_feature(enable = "avx")]
#[inline]
pub fn storeu_pd256<T: Lane>(dst: &mut [T], value: __m256d) {
    assert!(
        size_of_val(dst) >= 32,
        "a 32-byte store past the end of a slice"
    );
    // SAFETY: `size_of_val(dst) >= 32` guarantees 32 exclusively writable bytes,
    // every bit pattern is a valid `Lane`, and `_mm256_storeu_pd` is unaligned.
    unsafe { arch::_mm256_storeu_pd(dst.as_mut_ptr().cast(), value) }
}

/// Loads the first 64 bytes of `src` as sixteen `f32` lanes (`_mm512_loadu_ps`).
///
/// # Panics
///
/// Panics if `src` spans fewer than 64 bytes.
///
/// # Safety
///
/// The executing CPU must support AVX-512F. Inside a function with `#[target_feature(enable = "avx512f")]`, Rust permits a safe call because that requirement is upheld at the caller's entry point.
#[target_feature(enable = "avx512f")]
#[inline]
#[must_use]
pub fn loadu_ps512<T: Lane>(src: &[T]) -> __m512 {
    assert!(
        size_of_val(src) >= 64,
        "a 64-byte load past the end of a slice"
    );
    // SAFETY: `size_of_val(src) >= 64` guarantees 64 readable initialized bytes,
    // `Lane` has no padding bytes, and `_mm512_loadu_ps` is unaligned.
    unsafe { arch::_mm512_loadu_ps(src.as_ptr().cast()) }
}

/// Stores sixteen `f32` lanes into the first 64 bytes of `dst` (`_mm512_storeu_ps`).
///
/// # Panics
///
/// Panics if `dst` spans fewer than 64 bytes.
///
/// # Safety
///
/// The executing CPU must support AVX-512F. Inside a function with `#[target_feature(enable = "avx512f")]`, Rust permits a safe call because that requirement is upheld at the caller's entry point.
#[target_feature(enable = "avx512f")]
#[inline]
pub fn storeu_ps512<T: Lane>(dst: &mut [T], value: __m512) {
    assert!(
        size_of_val(dst) >= 64,
        "a 64-byte store past the end of a slice"
    );
    // SAFETY: `size_of_val(dst) >= 64` guarantees 64 exclusively writable bytes,
    // every bit pattern is a valid `Lane`, and `_mm512_storeu_ps` is unaligned.
    unsafe { arch::_mm512_storeu_ps(dst.as_mut_ptr().cast(), value) }
}

/// Loads the first 64 bytes of `src` as eight `f64` lanes (`_mm512_loadu_pd`).
///
/// # Panics
///
/// Panics if `src` spans fewer than 64 bytes.
///
/// # Safety
///
/// The executing CPU must support AVX-512F. Inside a function with `#[target_feature(enable = "avx512f")]`, Rust permits a safe call because that requirement is upheld at the caller's entry point.
#[target_feature(enable = "avx512f")]
#[inline]
#[must_use]
pub fn loadu_pd512<T: Lane>(src: &[T]) -> __m512d {
    assert!(
        size_of_val(src) >= 64,
        "a 64-byte load past the end of a slice"
    );
    // SAFETY: `size_of_val(src) >= 64` guarantees 64 readable initialized bytes,
    // `Lane` has no padding bytes, and `_mm512_loadu_pd` is unaligned.
    unsafe { arch::_mm512_loadu_pd(src.as_ptr().cast()) }
}

/// Stores eight `f64` lanes into the first 64 bytes of `dst` (`_mm512_storeu_pd`).
///
/// # Panics
///
/// Panics if `dst` spans fewer than 64 bytes.
///
/// # Safety
///
/// The executing CPU must support AVX-512F. Inside a function with `#[target_feature(enable = "avx512f")]`, Rust permits a safe call because that requirement is upheld at the caller's entry point.
#[target_feature(enable = "avx512f")]
#[inline]
pub fn storeu_pd512<T: Lane>(dst: &mut [T], value: __m512d) {
    assert!(
        size_of_val(dst) >= 64,
        "a 64-byte store past the end of a slice"
    );
    // SAFETY: `size_of_val(dst) >= 64` guarantees 64 exclusively writable bytes,
    // every bit pattern is a valid `Lane`, and `_mm512_storeu_pd` is unaligned.
    unsafe { arch::_mm512_storeu_pd(dst.as_mut_ptr().cast(), value) }
}

/// Statically-sized array unaligned x86 loads and stores with zero runtime
/// bounds checks.
pub mod array {
    #[cfg(target_arch = "x86")]
    use core::arch::x86 as arch;
    #[cfg(target_arch = "x86_64")]
    use core::arch::x86_64 as arch;

    use arch::{__m128, __m128i, __m256i};

    use crate::pod::{Qword, Xmmword, Ymmword};

    /// `_mm_loadu_si128`: loads 16 bytes from `src`.
    ///
    /// # Safety
    ///
    /// The executing CPU must support SSE2. Inside a function with `#[target_feature(enable = "sse2")]`, Rust permits a safe call because that requirement is upheld at the caller's entry point.
    #[target_feature(enable = "sse2")]
    #[inline]
    #[must_use]
    pub fn loadu_si128<T: Xmmword>(src: &T) -> __m128i {
        // SAFETY: `Xmmword` guarantees 16 readable initialized bytes and the load is unaligned.
        unsafe { arch::_mm_loadu_si128(core::ptr::from_ref(src).cast()) }
    }

    /// `_mm_storeu_si128`: stores 16 bytes into `dst`.
    ///
    /// # Safety
    ///
    /// The executing CPU must support SSE2. Inside a function with `#[target_feature(enable = "sse2")]`, Rust permits a safe call because that requirement is upheld at the caller's entry point.
    #[target_feature(enable = "sse2")]
    #[inline]
    pub fn storeu_si128<T: Xmmword>(dst: &mut T, value: __m128i) {
        // SAFETY: `Xmmword` guarantees 16 writable bytes where every bit pattern is valid.
        unsafe { arch::_mm_storeu_si128(core::ptr::from_mut(dst).cast(), value) }
    }

    /// `_mm_loadl_epi64`: loads 8 bytes from `src` into the low half and zeroes the high half.
    ///
    /// # Safety
    ///
    /// The executing CPU must support SSE2. Inside a function with `#[target_feature(enable = "sse2")]`, Rust permits a safe call because that requirement is upheld at the caller's entry point.
    #[target_feature(enable = "sse2")]
    #[inline]
    #[must_use]
    pub fn loadl_epi64<T: Qword>(src: &T) -> __m128i {
        // SAFETY: `Qword` guarantees 8 readable initialized bytes and `movq` has no alignment requirement.
        unsafe { arch::_mm_loadl_epi64(core::ptr::from_ref(src).cast()) }
    }

    /// `_mm_storel_epi64`: stores the low 8 bytes into `dst`.
    ///
    /// # Safety
    ///
    /// The executing CPU must support SSE2. Inside a function with `#[target_feature(enable = "sse2")]`, Rust permits a safe call because that requirement is upheld at the caller's entry point.
    #[target_feature(enable = "sse2")]
    #[inline]
    pub fn storel_epi64<T: Qword>(dst: &mut T, value: __m128i) {
        // SAFETY: `Qword` guarantees 8 writable bytes where every bit pattern is valid.
        unsafe { arch::_mm_storel_epi64(core::ptr::from_mut(dst).cast(), value) }
    }

    /// `_mm_loadu_ps`: loads 4 floats (16 bytes) from `src`.
    ///
    /// # Safety
    ///
    /// The executing CPU must support SSE. Inside a function with `#[target_feature(enable = "sse")]`, Rust permits a safe call because that requirement is upheld at the caller's entry point.
    #[target_feature(enable = "sse")]
    #[inline]
    #[must_use]
    pub fn loadu_ps<T: Xmmword>(src: &T) -> __m128 {
        // SAFETY: `Xmmword` guarantees 16 readable initialized bytes and the load is unaligned.
        unsafe { arch::_mm_loadu_ps(core::ptr::from_ref(src).cast()) }
    }

    /// `_mm_storeu_ps`: stores 4 floats (16 bytes) into `dst`.
    ///
    /// # Safety
    ///
    /// The executing CPU must support SSE. Inside a function with `#[target_feature(enable = "sse")]`, Rust permits a safe call because that requirement is upheld at the caller's entry point.
    #[target_feature(enable = "sse")]
    #[inline]
    pub fn storeu_ps<T: Xmmword>(dst: &mut T, value: __m128) {
        // SAFETY: `Xmmword` guarantees 16 writable bytes where every bit pattern is valid.
        unsafe { arch::_mm_storeu_ps(core::ptr::from_mut(dst).cast(), value) }
    }

    /// `_mm256_loadu_si256`: loads 32 bytes from `src`.
    ///
    /// # Safety
    ///
    /// The executing CPU must support AVX. Inside a function with `#[target_feature(enable = "avx")]`, Rust permits a safe call because that requirement is upheld at the caller's entry point.
    #[target_feature(enable = "avx")]
    #[inline]
    #[must_use]
    pub fn loadu_si256<T: Ymmword>(src: &T) -> __m256i {
        // SAFETY: `Ymmword` guarantees 32 readable initialized bytes and the load is unaligned.
        unsafe { arch::_mm256_loadu_si256(core::ptr::from_ref(src).cast()) }
    }

    /// `_mm256_storeu_si256`: stores 32 bytes into `dst`.
    ///
    /// # Safety
    ///
    /// The executing CPU must support AVX. Inside a function with `#[target_feature(enable = "avx")]`, Rust permits a safe call because that requirement is upheld at the caller's entry point.
    #[target_feature(enable = "avx")]
    #[inline]
    pub fn storeu_si256<T: Ymmword>(dst: &mut T, value: __m256i) {
        // SAFETY: `Ymmword` guarantees 32 writable bytes where every bit pattern is valid.
        unsafe { arch::_mm256_storeu_si256(core::ptr::from_mut(dst).cast(), value) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cpu::CpuFeatures;

    #[test]
    fn sse2_slice_and_array_round_trips() {
        #[target_feature(enable = "sse2")]
        fn run() {
            let src: Vec<u8> = (0u8..33).collect();
            // Unaligned offset 1.
            let mut out_bytes16 = [0u8; 17];
            let v16 = loadu_si128(&src[1..]);
            storeu_si128(&mut out_bytes16[1..], v16);
            assert_eq!(&out_bytes16[1..17], &src[1..17]);

            let mut out_bytes8 = [0u8; 9];
            let v8 = loadl_epi64(&src[1..]);
            storel_epi64(&mut out_bytes8[1..], v8);
            assert_eq!(&out_bytes8[1..9], &src[1..9]);

            let arr16 = [1i16, -2, 3, -4, 5, -6, 7, -8];
            let mut out16 = [0i16; 8];
            array::storeu_si128(&mut out16, array::loadu_si128(&arr16));
            assert_eq!(out16, arr16);

            let arr8 = [10u16, 20, 30, 40];
            let mut out8 = [0u16; 4];
            array::storel_epi64(&mut out8, array::loadl_epi64(&arr8));
            assert_eq!(out8, arr8);

            let in_f32 = [1.5f32, -2.25, 3.75, 4.0];
            let mut out_f32 = [0.0f32; 4];
            storeu_ps(&mut out_f32, loadu_ps(&in_f32));
            assert_eq!(out_f32.map(f32::to_bits), in_f32.map(f32::to_bits));
            array::storeu_ps(&mut out_f32, array::loadu_ps(&in_f32));
            assert_eq!(out_f32.map(f32::to_bits), in_f32.map(f32::to_bits));

            let in_f64 = [1.25f64, -9.5];
            let mut out_f64 = [0.0f64; 2];
            storeu_pd(&mut out_f64, loadu_pd(&in_f64));
            assert_eq!(out_f64.map(f64::to_bits), in_f64.map(f64::to_bits));
        }

        if CpuFeatures::detect().sse2 {
            // SAFETY: `CpuFeatures::detect().sse2` verified SSE2 support.
            unsafe { run() };
        }
    }

    #[test]
    fn avx_slice_and_array_round_trips() {
        #[target_feature(enable = "avx")]
        fn run() {
            let src: Vec<u8> = (0u8..65).collect();
            let mut dst = [0u8; 33];
            storeu_si256(&mut dst[1..], loadu_si256(&src[1..]));
            assert_eq!(&dst[1..33], &src[1..33]);

            let arr = [7i16; 16];
            let mut out = [0i16; 16];
            array::storeu_si256(&mut out, array::loadu_si256(&arr));
            assert_eq!(out, arr);

            let in_f32 = [1.0f32, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0];
            let mut out_f32 = [0.0f32; 8];
            storeu_ps256(&mut out_f32, loadu_ps256(&in_f32));
            assert_eq!(out_f32.map(f32::to_bits), in_f32.map(f32::to_bits));

            let in_f64 = [1.0f64, -2.0, 3.5, -4.25];
            let mut out_f64 = [0.0f64; 4];
            storeu_pd256(&mut out_f64, loadu_pd256(&in_f64));
            assert_eq!(out_f64.map(f64::to_bits), in_f64.map(f64::to_bits));
        }

        if CpuFeatures::detect().avx {
            // SAFETY: `CpuFeatures::detect().avx` verified AVX support.
            unsafe { run() };
        }
    }

    #[test]
    #[should_panic(expected = "16-byte load past the end")]
    fn short_slice_panics_on_loadu_si128() {
        #[target_feature(enable = "sse2")]
        fn run() {
            let short = [0u8; 15];
            let _ = loadu_si128(&short);
        }
        if CpuFeatures::detect().sse2 {
            // SAFETY: `CpuFeatures::detect().sse2` verified SSE2 support.
            unsafe { run() };
        } else {
            panic!("16-byte load past the end");
        }
    }

    #[test]
    #[should_panic(expected = "8-byte store past the end")]
    fn short_slice_panics_on_storel_epi64() {
        #[target_feature(enable = "sse2")]
        fn run() {
            let mut short = [0u8; 7];
            let zero = arch::_mm_setzero_si128();
            storel_epi64(&mut short, zero);
        }
        if CpuFeatures::detect().sse2 {
            // SAFETY: `CpuFeatures::detect().sse2` verified SSE2 support.
            unsafe { run() };
        } else {
            panic!("8-byte store past the end");
        }
    }
}
