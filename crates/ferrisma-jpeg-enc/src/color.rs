//! ITU-R BT.601 full-range RGB→YCbCr conversion (15-bit fixed point) and
//! chroma subsampling (`4:4:4`, `4:2:2`, `4:2:0`) with edge replication.

use crate::simd;

/// 15-bit fixed-point BT.601 full-range RGB→YCbCr coefficients.
///
/// Every coefficient fits in signed `i16` and sums exactly (`9798+19235+3735 = 32768`,
/// `-5529-10855+16384 = 0`, `16384-13720-2664 = 0`), mapping every gray pixel
/// `(v, v, v)` identically to `(v, 128, 128)` and staying strictly within `0..=255`
/// across all 16,777,216 RGB triplets without clamping.
pub const Y_R: i32 = 9_798;
pub const Y_G: i32 = 19_235;
pub const Y_B: i32 = 3_735;
pub const CB_R: i32 = -5_529;
pub const CB_G: i32 = -10_855;
pub const CB_B: i32 = 16_384;
pub const CR_R: i32 = 16_384;
pub const CR_G: i32 = -13_720;
pub const CR_B: i32 = -2_664;
pub const Y_BIAS: i32 = 1 << 14;
pub const CBCR_BIAS: i32 = (128 << 15) + (1 << 14) - 1;

/// Scalar reference RGB24 (`3 * width` bytes) → planar `Y`, `Cb`, `Cr` row.
///
/// # Panics
/// Panics if `rgb.len() < width * 3` or any output plane has length `< width`.
pub fn rgb_row_to_ycbcr_scalar(rgb: &[u8], y: &mut [u8], cb: &mut [u8], cr: &mut [u8]) {
    let width = y.len();
    assert!(cb.len() >= width && cr.len() >= width && rgb.len() >= width * 3);
    for x in 0..width {
        let base = x * 3;
        let r = i32::from(rgb[base]);
        let g = i32::from(rgb[base + 1]);
        let b = i32::from(rgb[base + 2]);
        let yv = (Y_R * r + Y_G * g + Y_B * b + Y_BIAS) >> 15;
        let cbv = (CB_R * r + CB_G * g + CB_B * b + CBCR_BIAS) >> 15;
        let crv = (CR_R * r + CR_G * g + CR_B * b + CBCR_BIAS) >> 15;
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        {
            y[x] = yv as u8;
            cb[x] = cbv as u8;
            cr[x] = crv as u8;
        }
    }
}

/// Runtime-dispatched RGB24 → planar `Y`, `Cb`, `Cr` row (bit-identical to
/// [`rgb_row_to_ycbcr_scalar`]).
pub fn rgb_row_to_ycbcr(rgb: &[u8], y: &mut [u8], cb: &mut [u8], cr: &mut [u8]) {
    simd::rgb_row_to_ycbcr(rgb, y, cb, cr);
}

/// Scalar reference RGBA32 (`4 * width` bytes) → planar `Y`, `Cb`, `Cr` row.
///
/// Returns `false` if any pixel in the row has `alpha < 255` (stopping
/// immediately without claiming an opaque row).
///
/// # Panics
/// Panics if `rgba.len() < width * 4` or any output plane has length `< width`.
pub fn rgba_row_to_ycbcr_opaque_scalar(
    rgba: &[u8],
    y: &mut [u8],
    cb: &mut [u8],
    cr: &mut [u8],
) -> bool {
    let width = y.len();
    assert!(cb.len() >= width && cr.len() >= width && rgba.len() >= width * 4);
    for x in 0..width {
        let base = x * 4;
        if rgba[base + 3] != 255 {
            return false;
        }
        let r = i32::from(rgba[base]);
        let g = i32::from(rgba[base + 1]);
        let b = i32::from(rgba[base + 2]);
        let yv = (Y_R * r + Y_G * g + Y_B * b + Y_BIAS) >> 15;
        let cbv = (CB_R * r + CB_G * g + CB_B * b + CBCR_BIAS) >> 15;
        let crv = (CR_R * r + CR_G * g + CR_B * b + CBCR_BIAS) >> 15;
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        {
            y[x] = yv as u8;
            cb[x] = cbv as u8;
            cr[x] = crv as u8;
        }
    }
    true
}

/// Runtime-dispatched RGBA32 → planar `Y`, `Cb`, `Cr` row with exact opacity
/// check (bit-identical to [`rgba_row_to_ycbcr_opaque_scalar`]).
pub fn rgba_row_to_ycbcr_opaque(rgba: &[u8], y: &mut [u8], cb: &mut [u8], cr: &mut [u8]) -> bool {
    simd::rgba_row_to_ycbcr_opaque(rgba, y, cb, cr)
}

/// Pad a row of `width` samples out to `padded_width` by replicating the last
/// sample.
pub fn pad_row_edge(row: &mut [u8], width: usize) {
    debug_assert!(width > 0 && row.len() >= width);
    let last = row[width - 1];
    row[width..].fill(last);
}

/// Extract an 8×8 level-shifted (`s - 128`) block at pixel origin `(col, row)`
/// from a full-resolution planar strip of stride `stride`.
#[must_use]
pub fn extract_block_8x8(
    plane: &[u8],
    stride: usize,
    row_start: usize,
    col_start: usize,
) -> [i16; 64] {
    let mut block = [0i16; 64];
    for r in 0..8 {
        let src = &plane[(row_start + r) * stride + col_start..][..8];
        let dst = &mut block[r * 8..r * 8 + 8];
        for c in 0..8 {
            dst[c] = i16::from(src[c]) - 128;
        }
    }
    block
}

/// Extract an 8×8 horizontally 2× downsampled (`4:2:2`) level-shifted block
/// from a 16-column × 8-row strip region using zero-bias alternating rounding.
#[must_use]
pub fn extract_block_422(plane: &[u8], stride: usize, col_start: usize) -> [i16; 64] {
    let mut block = [0i16; 64];
    for r in 0..8 {
        let src = &plane[r * stride + col_start..][..16];
        let dst = &mut block[r * 8..r * 8 + 8];
        for c in 0..8 {
            let bias = i16::try_from(c & 1).unwrap_or(0);
            let sum = i16::from(src[c * 2]) + i16::from(src[c * 2 + 1]) + bias;
            dst[c] = (sum >> 1) - 128;
        }
    }
    block
}

/// Extract an 8×8 2×2 box-filtered (`4:2:0`) level-shifted block from a
/// 16-column × 16-row strip region using zero-bias alternating rounding.
#[must_use]
pub fn extract_block_420(plane: &[u8], stride: usize, col_start: usize) -> [i16; 64] {
    let mut block = [0i16; 64];
    for r in 0..8 {
        let row0 = &plane[(r * 2) * stride + col_start..][..16];
        let row1 = &plane[(r * 2 + 1) * stride + col_start..][..16];
        let dst = &mut block[r * 8..r * 8 + 8];
        for c in 0..8 {
            let bias = 1 + i16::try_from(c & 1).unwrap_or(0);
            let sum = i16::from(row0[c * 2])
                + i16::from(row0[c * 2 + 1])
                + i16::from(row1[c * 2])
                + i16::from(row1[c * 2 + 1])
                + bias;
            dst[c] = (sum >> 2) - 128;
        }
    }
    block
}
