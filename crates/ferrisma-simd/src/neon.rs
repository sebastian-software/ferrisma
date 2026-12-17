//! Checked unaligned `AArch64` NEON loads and stores.
//!
//! - Top-level functions take slices and enforce bounds in release builds
//!   before calling the corresponding `core::arch::aarch64` pointer intrinsic.
//! - [`mod@array`] functions take references to statically sized arrays with zero
//!   runtime bounds checks.
//!
//! Calling any function here from a `#[target_feature(enable = "neon")]`
//! caller is safe in Rust 1.86+ and inlines directly to the NEON instruction.

#![allow(
    unsafe_code,
    reason = "ADR-0020: checked unaligned AArch64 NEON load/store intrinsics"
)]

use core::arch::aarch64::{
    self, float32x2_t, float32x4_t, float64x2_t, int8x16_t, int16x4_t, int16x8_t, int32x4_t,
    uint8x8_t, uint8x8x2_t, uint8x8x3_t, uint8x8x4_t, uint8x16_t, uint8x16x3_t, uint8x16x4_t,
    uint16x8_t, uint16x8x4_t, uint32x2_t, uint32x4_t,
};

use crate::pod::Lane;

macro_rules! slice_load {
    ($($name:ident: [$elem:ty; $count:literal] -> $vector:ty;)*) => {$(
        #[doc = concat!(
            "`", stringify!($name), "` on the first ", stringify!($count),
            " elements of `src`.\n\n# Panics\n\nPanics if `src.len() < ",
            stringify!($count),
            "`.\n\n# Safety\n\nThe executing CPU must support NEON. Inside a function with `#[target_feature(enable = \"neon\")]`, Rust permits a safe call because that requirement is upheld at the caller's entry point."
        )]
        #[target_feature(enable = "neon")]
        #[inline]
        #[must_use]
        pub fn $name(src: &[$elem]) -> $vector {
            let src = &src[..$count];
            // SAFETY: slicing `&src[..$count]` checked the exact element count
            // read by the intrinsic, and NEON element loads need no alignment
            // beyond the element type's.
            unsafe { aarch64::$name(src.as_ptr()) }
        }
    )*};
}

macro_rules! slice_store {
    ($($name:ident: [$elem:ty; $count:literal] <- $vector:ty;)*) => {$(
        #[doc = concat!(
            "`", stringify!($name), "` to the first ", stringify!($count),
            " elements of `dst`.\n\n# Panics\n\nPanics if `dst.len() < ",
            stringify!($count),
            "`.\n\n# Safety\n\nThe executing CPU must support NEON. Inside a function with `#[target_feature(enable = \"neon\")]`, Rust permits a safe call because that requirement is upheld at the caller's entry point."
        )]
        #[target_feature(enable = "neon")]
        #[inline]
        pub fn $name(dst: &mut [$elem], value: $vector) {
            let dst = &mut dst[..$count];
            // SAFETY: slicing `&mut dst[..$count]` checked the exact element
            // count written by the intrinsic, and NEON element stores need no
            // alignment beyond the element type's.
            unsafe { aarch64::$name(dst.as_mut_ptr(), value) }
        }
    )*};
}

slice_load! {
    vld1_u8: [u8; 8] -> uint8x8_t;
    vld1q_u8: [u8; 16] -> uint8x16_t;
    vld1_u8_x2: [u8; 16] -> uint8x8x2_t;
    vld1q_u8_x4: [u8; 64] -> uint8x16x4_t;
    vld3_u8: [u8; 24] -> uint8x8x3_t;
    vld4_u8: [u8; 32] -> uint8x8x4_t;
    vld4q_u8: [u8; 64] -> uint8x16x4_t;
    vld4_dup_u8: [u8; 4] -> uint8x8x4_t;
    vld1_s16: [i16; 4] -> int16x4_t;
    vld1q_s16: [i16; 8] -> int16x8_t;
    vld1q_u16: [u16; 8] -> uint16x8_t;
    vld4q_u16: [u16; 32] -> uint16x8x4_t;
    vld1_u32: [u32; 2] -> uint32x2_t;
    vld1q_u32: [u32; 4] -> uint32x4_t;
    vld1q_s32: [i32; 4] -> int32x4_t;
    vld1_f32: [f32; 2] -> float32x2_t;
    vld1q_f32: [f32; 4] -> float32x4_t;
    vld1q_f64: [f64; 2] -> float64x2_t;
}

slice_store! {
    vst1_u8: [u8; 8] <- uint8x8_t;
    vst1q_u8: [u8; 16] <- uint8x16_t;
    vst2_u8: [u8; 16] <- uint8x8x2_t;
    vst3_u8: [u8; 24] <- uint8x8x3_t;
    vst3q_u8: [u8; 48] <- uint8x16x3_t;
    vst4_u8: [u8; 32] <- uint8x8x4_t;
    vst4q_u8: [u8; 64] <- uint8x16x4_t;
    vst1_s16: [i16; 4] <- int16x4_t;
    vst1q_s16: [i16; 8] <- int16x8_t;
    vst1q_u16: [u16; 8] <- uint16x8_t;
    vst1_u32: [u32; 2] <- uint32x2_t;
    vst1q_u32: [u32; 4] <- uint32x4_t;
    vst1q_s32: [i32; 4] <- int32x4_t;
    vst1q_f32: [f32; 4] <- float32x4_t;
    vst1q_f64: [f64; 2] <- float64x2_t;
}

/// `vld1q_u8` over the first 16 bytes of any [`Lane`] slice.
///
/// # Panics
///
/// Panics if `src` spans fewer than 16 bytes.
///
/// # Safety
///
/// The executing CPU must support NEON. Inside a function with `#[target_feature(enable = "neon")]`, Rust permits a safe call because that requirement is upheld at the caller's entry point.
#[target_feature(enable = "neon")]
#[inline]
#[must_use]
pub fn vld1q_u8_bytes<T: Lane>(src: &[T]) -> uint8x16_t {
    assert!(
        size_of_val(src) >= 16,
        "a 16-byte NEON load past the end of a slice"
    );
    // SAFETY: `size_of_val(src) >= 16` guarantees 16 readable initialized bytes,
    // `Lane` has no padding bytes, and a byte pointer needs no alignment.
    unsafe { aarch64::vld1q_u8(src.as_ptr().cast()) }
}

/// `vst1_u8` into the first 8 bytes of any [`Lane`] slice.
///
/// # Panics
///
/// Panics if `dst` spans fewer than 8 bytes.
///
/// # Safety
///
/// The executing CPU must support NEON. Inside a function with `#[target_feature(enable = "neon")]`, Rust permits a safe call because that requirement is upheld at the caller's entry point.
#[target_feature(enable = "neon")]
#[inline]
pub fn vst1_u8_bytes<T: Lane>(dst: &mut [T], value: uint8x8_t) {
    assert!(
        size_of_val(dst) >= 8,
        "an 8-byte NEON store past the end of a slice"
    );
    // SAFETY: `size_of_val(dst) >= 8` guarantees 8 exclusively writable bytes,
    // every bit pattern is a valid `Lane`, and a byte pointer needs no alignment.
    unsafe { aarch64::vst1_u8(dst.as_mut_ptr().cast(), value) }
}

/// `vst1q_u8` into the first 16 bytes of any [`Lane`] slice.
///
/// # Panics
///
/// Panics if `dst` spans fewer than 16 bytes.
///
/// # Safety
///
/// The executing CPU must support NEON. Inside a function with `#[target_feature(enable = "neon")]`, Rust permits a safe call because that requirement is upheld at the caller's entry point.
#[target_feature(enable = "neon")]
#[inline]
pub fn vst1q_u8_bytes<T: Lane>(dst: &mut [T], value: uint8x16_t) {
    assert!(
        size_of_val(dst) >= 16,
        "a 16-byte NEON store past the end of a slice"
    );
    // SAFETY: `size_of_val(dst) >= 16` guarantees 16 exclusively writable bytes,
    // every bit pattern is a valid `Lane`, and a byte pointer needs no alignment.
    unsafe { aarch64::vst1q_u8(dst.as_mut_ptr().cast(), value) }
}

/// `vst1q_s8` into the first 16 bytes of any [`Lane`] slice.
///
/// # Panics
///
/// Panics if `dst` spans fewer than 16 bytes.
///
/// # Safety
///
/// The executing CPU must support NEON. Inside a function with `#[target_feature(enable = "neon")]`, Rust permits a safe call because that requirement is upheld at the caller's entry point.
#[target_feature(enable = "neon")]
#[inline]
pub fn vst1q_s8_bytes<T: Lane>(dst: &mut [T], value: int8x16_t) {
    assert!(
        size_of_val(dst) >= 16,
        "a 16-byte NEON store past the end of a slice"
    );
    // SAFETY: `size_of_val(dst) >= 16` guarantees 16 exclusively writable bytes,
    // every bit pattern is a valid `Lane`, and a byte pointer needs no alignment.
    unsafe { aarch64::vst1q_s8(dst.as_mut_ptr().cast(), value) }
}

/// `vld4_u8` over the first 32 bytes of any [`Lane`] slice.
///
/// # Panics
///
/// Panics if `src` spans fewer than 32 bytes.
///
/// # Safety
///
/// The executing CPU must support NEON. Inside a function with `#[target_feature(enable = "neon")]`, Rust permits a safe call because that requirement is upheld at the caller's entry point.
#[target_feature(enable = "neon")]
#[inline]
#[must_use]
pub fn vld4_u8_bytes<T: Lane>(src: &[T]) -> uint8x8x4_t {
    assert!(
        size_of_val(src) >= 32,
        "a 32-byte NEON load past the end of a slice"
    );
    // SAFETY: `size_of_val(src) >= 32` guarantees 32 readable initialized bytes,
    // `Lane` has no padding bytes, and a byte pointer needs no alignment.
    unsafe { aarch64::vld4_u8(src.as_ptr().cast()) }
}

/// `vst4_u8` into the first 32 bytes of any [`Lane`] slice.
///
/// # Panics
///
/// Panics if `dst` spans fewer than 32 bytes.
///
/// # Safety
///
/// The executing CPU must support NEON. Inside a function with `#[target_feature(enable = "neon")]`, Rust permits a safe call because that requirement is upheld at the caller's entry point.
#[target_feature(enable = "neon")]
#[inline]
pub fn vst4_u8_bytes<T: Lane>(dst: &mut [T], value: uint8x8x4_t) {
    assert!(
        size_of_val(dst) >= 32,
        "a 32-byte NEON store past the end of a slice"
    );
    // SAFETY: `size_of_val(dst) >= 32` guarantees 32 exclusively writable bytes,
    // every bit pattern is a valid `Lane`, and a byte pointer needs no alignment.
    unsafe { aarch64::vst4_u8(dst.as_mut_ptr().cast(), value) }
}

/// `vld4q_u8` over the first 64 bytes of any [`Lane`] slice.
///
/// # Panics
///
/// Panics if `src` spans fewer than 64 bytes.
///
/// # Safety
///
/// The executing CPU must support NEON. Inside a function with `#[target_feature(enable = "neon")]`, Rust permits a safe call because that requirement is upheld at the caller's entry point.
#[target_feature(enable = "neon")]
#[inline]
#[must_use]
pub fn vld4q_u8_bytes<T: Lane>(src: &[T]) -> uint8x16x4_t {
    assert!(
        size_of_val(src) >= 64,
        "a 64-byte NEON load past the end of a slice"
    );
    // SAFETY: `size_of_val(src) >= 64` guarantees 64 readable initialized bytes,
    // `Lane` has no padding bytes, and a byte pointer needs no alignment.
    unsafe { aarch64::vld4q_u8(src.as_ptr().cast()) }
}

/// `vst4q_u8` into the first 64 bytes of any [`Lane`] slice.
///
/// # Panics
///
/// Panics if `dst` spans fewer than 64 bytes.
///
/// # Safety
///
/// The executing CPU must support NEON. Inside a function with `#[target_feature(enable = "neon")]`, Rust permits a safe call because that requirement is upheld at the caller's entry point.
#[target_feature(enable = "neon")]
#[inline]
pub fn vst4q_u8_bytes<T: Lane>(dst: &mut [T], value: uint8x16x4_t) {
    assert!(
        size_of_val(dst) >= 64,
        "a 64-byte NEON store past the end of a slice"
    );
    // SAFETY: `size_of_val(dst) >= 64` guarantees 64 exclusively writable bytes,
    // every bit pattern is a valid `Lane`, and a byte pointer needs no alignment.
    unsafe { aarch64::vst4q_u8(dst.as_mut_ptr().cast(), value) }
}

/// Statically-sized array NEON loads and stores with zero runtime bounds checks.
pub mod array {
    use core::arch::aarch64::{
        self, int16x4_t, int16x4x3_t, int16x4x4_t, int16x8_t, uint8x8_t, uint8x8x2_t, uint8x8x3_t,
        uint8x8x4_t, uint8x16_t, uint8x16x2_t, uint8x16x3_t, uint8x16x4_t,
    };

    macro_rules! array_load {
        ($($name:ident: [$elem:ty; $count:literal] -> $vector:ty;)*) => {$(
            #[doc = concat!(
                "`", stringify!($name), "`: loads ", stringify!($count),
                " elements.\n\n# Safety\n\nThe executing CPU must support NEON. Inside a function with `#[target_feature(enable = \"neon\")]`, Rust permits a safe call because that requirement is upheld at the caller's entry point."
            )]
            #[target_feature(enable = "neon")]
            #[inline]
            #[must_use]
            pub fn $name(src: &[$elem; $count]) -> $vector {
                // SAFETY: `src` holds the exact element count read by the intrinsic.
                unsafe { aarch64::$name(src.as_ptr()) }
            }
        )*};
    }

    macro_rules! array_store {
        ($($name:ident: [$elem:ty; $count:literal] <- $vector:ty;)*) => {$(
            #[doc = concat!(
                "`", stringify!($name), "`: stores ", stringify!($count),
                " elements.\n\n# Safety\n\nThe executing CPU must support NEON. Inside a function with `#[target_feature(enable = \"neon\")]`, Rust permits a safe call because that requirement is upheld at the caller's entry point."
            )]
            #[target_feature(enable = "neon")]
            #[inline]
            pub fn $name(dst: &mut [$elem; $count], value: $vector) {
                // SAFETY: `dst` holds the exact element count written by the intrinsic.
                unsafe { aarch64::$name(dst.as_mut_ptr(), value) }
            }
        )*};
    }

    array_load! {
        vld1_s16: [i16; 4] -> int16x4_t;
        vld1_s16_x3: [i16; 12] -> int16x4x3_t;
        vld1q_s16: [i16; 8] -> int16x8_t;
        vld1_u8: [u8; 8] -> uint8x8_t;
        vld1q_u8: [u8; 16] -> uint8x16_t;
        vld2_u8: [u8; 16] -> uint8x8x2_t;
    }

    array_store! {
        vst1q_u8: [u8; 16] <- uint8x16_t;
        vst2q_u8: [u8; 32] <- uint8x16x2_t;
        vst3_u8: [u8; 24] <- uint8x8x3_t;
        vst3q_u8: [u8; 48] <- uint8x16x3_t;
        vst4_s16: [i16; 16] <- int16x4x4_t;
        vst4_u8: [u8; 32] <- uint8x8x4_t;
        vst4q_u8: [u8; 64] <- uint8x16x4_t;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cpu::CpuFeatures;

    #[test]
    fn neon_slice_array_and_byte_round_trips() {
        #[target_feature(enable = "neon")]
        fn run() {
            let src: Vec<u8> = (0u8..80).collect();
            let mut dst = [0u8; 17];
            vst1q_u8(&mut dst[1..], vld1q_u8(&src[1..]));
            assert_eq!(&dst[1..17], &src[1..17]);

            let words_in = [0x0102_0304u32, 0x0506_0708, 0x090a_0b0c, 0x0d0e_0f10];
            let mut words_out = [0u32; 4];
            vst1q_u8_bytes(&mut words_out, vld1q_u8_bytes(&words_in));
            assert_eq!(words_out, words_in);

            let arr = [3u8; 16];
            let mut out = [0u8; 16];
            array::vst1q_u8(&mut out, array::vld1q_u8(&arr));
            assert_eq!(out, arr);

            let in_f32 = [1.5f32, -2.5, 3.25, 4.75];
            let mut out_f32 = [0.0f32; 4];
            vst1q_f32(&mut out_f32, vld1q_f32(&in_f32));
            assert_eq!(out_f32.map(f32::to_bits), in_f32.map(f32::to_bits));

            let in_f64 = [1.25f64, -9.5];
            let mut out_f64 = [0.0f64; 2];
            vst1q_f64(&mut out_f64, vld1q_f64(&in_f64));
            assert_eq!(out_f64.map(f64::to_bits), in_f64.map(f64::to_bits));
        }

        if CpuFeatures::detect().neon {
            // SAFETY: `CpuFeatures::detect().neon` verified NEON support.
            unsafe { run() };
        }
    }

    #[test]
    #[should_panic(expected = "range end index 16 out of range")]
    fn short_slice_panics_on_vld1q_u8() {
        #[target_feature(enable = "neon")]
        fn run() {
            let short = [0u8; 15];
            let _ = vld1q_u8(&short);
        }
        if CpuFeatures::detect().neon {
            // SAFETY: `CpuFeatures::detect().neon` verified NEON support.
            unsafe { run() };
        } else {
            panic!("range end index 16 out of range");
        }
    }

    #[test]
    #[should_panic(expected = "16-byte NEON load past the end")]
    fn short_slice_panics_on_vld1q_u8_bytes() {
        #[target_feature(enable = "neon")]
        fn run() {
            let short = [0u32; 3];
            let _ = vld1q_u8_bytes(&short);
        }
        if CpuFeatures::detect().neon {
            // SAFETY: `CpuFeatures::detect().neon` verified NEON support.
            unsafe { run() };
        } else {
            panic!("16-byte NEON load past the end");
        }
    }
}
