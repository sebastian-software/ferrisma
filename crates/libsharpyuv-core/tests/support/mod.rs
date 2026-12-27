//! What both test programs need.

#![allow(dead_code, reason = "each program uses a part")]

use libsharpyuv_core::sharpyuv::{
    SharpYuvOptions, SharpYuvTransferFunctionType, sharp_yuv_convert_with_options,
};
use libsharpyuv_core::sharpyuv_csp::{SharpYuvMatrixType, sharp_yuv_get_conversion_matrix};

/// Planes, each with the position of the first sample and the distance of its rows
pub struct Layout {
    pub origins: [usize; 3],
    pub strides: [i32; 3],
}

pub struct Conversion<'a> {
    pub input: &'a [u8],
    pub input_origins: [usize; 3],
    pub step: i32,
    pub stride: i32,
    pub rgb_depth: i32,
    pub yuv_depth: i32,
    pub size: (i32, i32),
    pub matrix: u32,
    pub transfer: u32,
}

impl Conversion<'_> {
    /// Returns `false` if the arguments are not valid.
    pub fn run(&self, planes: &mut [Vec<u8>; 3], layout: &Layout) -> bool {
        let [y, u, v] = planes;
        let options = SharpYuvOptions {
            yuv_matrix: sharp_yuv_get_conversion_matrix(SharpYuvMatrixType(self.matrix)).unwrap(),
            transfer_type: SharpYuvTransferFunctionType(self.transfer),
        };
        sharp_yuv_convert_with_options(
            self.input,
            self.input_origins[0],
            self.input,
            self.input_origins[1],
            self.input,
            self.input_origins[2],
            self.step,
            self.stride,
            self.rgb_depth,
            y,
            layout.origins[0],
            layout.strides[0],
            u,
            layout.origins[1],
            layout.strides[1],
            v,
            layout.origins[2],
            layout.strides[2],
            self.yuv_depth,
            self.size.0,
            self.size.1,
            &options,
        )
    }
}

/// The bytes of samples in the order of a little-endian machine, as for the hashes
pub fn bytes(samples: &[u16]) -> Vec<u8> {
    samples
        .iter()
        .flat_map(|sample| sample.to_ne_bytes())
        .collect()
}

pub const HASH_START: u64 = 0xcbf2_9ce4_8422_2325;

/// FNV-1a
pub fn hash(start: u64, planes: &[Vec<u8>; 3]) -> u64 {
    planes.iter().flatten().fold(start, |hash, byte| {
        (hash ^ u64::from(*byte)).wrapping_mul(0x100_0000_01b3)
    })
}

/// Converts 3x5 pixels with 16 bits in one of 16 layouts: interleaved or planar, rows and
/// pixels forward or backward, and 8 or 10 bits for YUV. Returns the hash of all output.
pub fn signed_layout(index: usize) -> u64 {
    const GUARD: usize = 32;
    let [is_planar, has_reverse_rows, has_reverse_pixels, is_deep] =
        [8, 4, 2, 1].map(|bit| index & bit != 0);
    let samples: Vec<u16> = (0..128_u16)
        .map(|index| index.wrapping_mul(1009).wrapping_add(0x8001))
        .collect();
    let input = bytes(&samples);
    let (step, stride, channels) = match is_planar {
        true => (2, 16, [0, 64, 128]),
        false => (6, 24, [0, 2, 4]),
    };
    let sign = |is_reverse| if is_reverse { -1 } else { 1 };
    let first = |is_reverse, count: usize, distance: usize| match is_reverse {
        true => (count - 1) * distance,
        false => 0,
    };
    let start = first(has_reverse_rows, 5, stride) + first(has_reverse_pixels, 3, step);
    let sample_bytes = if is_deep { 2 } else { 1 };
    let (luma, chroma) = (8 * sample_bytes, 6 * sample_bytes);
    let [luma_origin, chroma_origin] =
        [(5, luma), (3, chroma)].map(|(rows, row)| GUARD + first(has_reverse_rows, rows, row));
    let mut planes = [96, 64, 64].map(|samples| vec![0xa5; 2 * samples]);
    let is_converted = Conversion {
        input: &input,
        input_origins: channels.map(|channel| start + channel),
        step: sign(has_reverse_pixels) * step as i32,
        stride: sign(has_reverse_rows) * stride as i32,
        rgb_depth: 16,
        yuv_depth: if is_deep { 10 } else { 8 },
        size: (3, 5),
        matrix: 0,
        transfer: 13,
    }
    .run(
        &mut planes,
        &Layout {
            origins: [luma_origin, chroma_origin, chroma_origin],
            strides: [luma, chroma, chroma].map(|row| sign(has_reverse_rows) * row as i32),
        },
    );
    assert!(is_converted, "layout {index}");
    hash(HASH_START, &planes)
}

/// The results of the original SharpYUV 0.4.2 in C for [`signed_layout`]
pub const LAYOUT_HASHES: [u64; 16] = [
    0xa42a_4a0c_61e4_d1de,
    0xa860_f9de_fcb6_3669,
    0xf22d_ccbb_a09d_4982,
    0x11ab_e18f_588e_52a9,
    0xa42a_4a0c_61e4_d1de,
    0x5bbf_3f9a_1664_616c,
    0xf22d_ccbb_a09d_4982,
    0xfdf2_9ae3_8a42_b629,
    0xdaf6_6228_b0d7_78f5,
    0x91a6_296d_f83d_58b2,
    0x9f02_a04a_3f98_7860,
    0x338e_5c77_50ac_5232,
    0x1aab_832c_2c5a_22c8,
    0x755f_6aa9_adb9_e4f1,
    0x7f39_0f81_cc2d_2cf8,
    0xc64e_fdc8_329c_3212,
];
