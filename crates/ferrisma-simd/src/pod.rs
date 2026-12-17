//! Sealed plain-data marker traits for SIMD loads and stores.
//!
//! Every implemented type is a primitive integer or floating-point scalar (or
//! fixed-size array thereof) with no padding bytes and no invalid bit
//! patterns, so unaligned vector loads read initialized memory and vector
//! stores always produce valid values.

#![forbid(unsafe_code)]

mod sealed {
    pub trait Sealed {}
}

/// A primitive numeric lane element whose bit patterns are all valid and
/// contain no padding bytes.
pub trait Lane: sealed::Sealed + Copy {}

/// An 8-byte plain-data array (`QWORD`) moved by 64-bit unaligned loads/stores.
pub trait Qword: sealed::Sealed + Copy {}

/// A 16-byte plain-data array (`XMMWORD`) moved by 128-bit unaligned loads/stores.
pub trait Xmmword: sealed::Sealed + Copy {}

/// A 32-byte plain-data array (`YMMWORD`) moved by 256-bit unaligned loads/stores.
pub trait Ymmword: sealed::Sealed + Copy {}

/// A 64-byte plain-data array (`ZMMWORD`) moved by 512-bit unaligned loads/stores.
pub trait Zmmword: sealed::Sealed + Copy {}

macro_rules! impl_lane {
    ($($ty:ty),+ $(,)?) => {
        $(
            impl sealed::Sealed for $ty {}
            impl Lane for $ty {}
        )+
    };
}

macro_rules! impl_word_arrays {
    ($trait:ident, $bytes:literal: $($array:ty),+ $(,)?) => {
        $(
            const _: () = assert!(core::mem::size_of::<$array>() == $bytes);
            impl sealed::Sealed for $array {}
            impl $trait for $array {}
        )+
    };
}

impl_lane!(u8, i8, u16, i16, u32, i32, u64, i64, f32, f64);

impl_word_arrays!(
    Qword, 8:
    [u8; 8], [i8; 8], [u16; 4], [i16; 4], [u32; 2], [i32; 2], [f32; 2], [u64; 1], [i64; 1], [f64; 1]
);

impl_word_arrays!(
    Xmmword, 16:
    [u8; 16], [i8; 16], [u16; 8], [i16; 8], [u32; 4], [i32; 4], [f32; 4], [u64; 2], [i64; 2], [f64; 2]
);

impl_word_arrays!(
    Ymmword, 32:
    [u8; 32], [i8; 32], [u16; 16], [i16; 16], [u32; 8], [i32; 8], [f32; 8], [u64; 4], [i64; 4], [f64; 4]
);

impl_word_arrays!(
    Zmmword, 64:
    [u8; 64], [i8; 64], [u16; 32], [i16; 32], [u32; 16], [i32; 16], [f32; 16], [u64; 8], [i64; 8], [f64; 8]
);
