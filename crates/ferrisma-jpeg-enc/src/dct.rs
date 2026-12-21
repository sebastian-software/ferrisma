//! Exact integer 8×8 Loeffler forward DCT (13-bit fixed point) and symmetric
//! rounding quantization into zigzag-ordered `i16` coefficients.

use crate::simd;
use crate::tables::UNZIGZAG;

/// 13-bit fixed-point Loeffler DCT constants (`round(c * 8192)`).
pub const CONST_BITS: u32 = 13;
pub const PASS1_BITS: u32 = 2;

pub const FIX_0_298_631_336: i32 = 2_446;
pub const FIX_0_390_180_644: i32 = 3_196;
pub const FIX_0_541_196_100: i32 = 4_433;
pub const FIX_0_765_366_865: i32 = 6_270;
pub const FIX_0_899_976_223: i32 = 7_373;
pub const FIX_1_175_875_602: i32 = 9_633;
pub const FIX_1_501_321_110: i32 = 12_299;
pub const FIX_1_847_759_065: i32 = 15_137;
pub const FIX_1_961_570_560: i32 = 16_069;
pub const FIX_2_053_119_869: i32 = 16_819;
pub const FIX_2_562_915_447: i32 = 20_995;
pub const FIX_3_072_711_026: i32 = 25_172;

#[inline]
const fn descale(x: i32, n: u32) -> i32 {
    (x + (1 << (n - 1))) >> n
}

/// Scalar 2D 8×8 integer forward DCT producing unscaled ITU-T.81 §A.3.3
/// coefficients (`DC = 8 * mean(s - 128)`).
#[must_use]
pub fn fdct_8x8_scalar(input: &[i16; 64]) -> [i16; 64] {
    let mut tmp = [0i32; 64];

    // Pass 1: rows (output scaled by `1 << PASS1_BITS`).
    for r in 0..8 {
        let base = r * 8;
        let x0 = i32::from(input[base]);
        let x1 = i32::from(input[base + 1]);
        let x2 = i32::from(input[base + 2]);
        let x3 = i32::from(input[base + 3]);
        let x4 = i32::from(input[base + 4]);
        let x5 = i32::from(input[base + 5]);
        let x6 = i32::from(input[base + 6]);
        let x7 = i32::from(input[base + 7]);

        let t0 = x0 + x7;
        let t1 = x1 + x6;
        let t2 = x2 + x5;
        let t3 = x3 + x4;

        let t10 = t0 + t3;
        let t13 = t0 - t3;
        let t11 = t1 + t2;
        let t12 = t1 - t2;

        tmp[base] = (t10 + t11) << PASS1_BITS;
        tmp[base + 4] = (t10 - t11) << PASS1_BITS;

        let z1 = (t12 + t13) * FIX_0_541_196_100;
        tmp[base + 2] = descale(z1 + t13 * FIX_0_765_366_865, CONST_BITS - PASS1_BITS);
        tmp[base + 6] = descale(z1 - t12 * FIX_1_847_759_065, CONST_BITS - PASS1_BITS);

        let t4 = x3 - x4;
        let t5 = x2 - x5;
        let t6 = x1 - x6;
        let t7 = x0 - x7;

        let z1 = t4 + t7;
        let z2 = t5 + t6;
        let z3 = t4 + t6;
        let z4 = t5 + t7;
        let z5 = (z3 + z4) * FIX_1_175_875_602;

        let p4 = t4 * FIX_0_298_631_336;
        let p5 = t5 * FIX_2_053_119_869;
        let p6 = t6 * FIX_3_072_711_026;
        let p7 = t7 * FIX_1_501_321_110;
        let m1 = -z1 * FIX_0_899_976_223;
        let m2 = -z2 * FIX_2_562_915_447;
        let m3 = -z3 * FIX_1_961_570_560 + z5;
        let m4 = -z4 * FIX_0_390_180_644 + z5;

        tmp[base + 7] = descale(p4 + m1 + m3, CONST_BITS - PASS1_BITS);
        tmp[base + 5] = descale(p5 + m2 + m4, CONST_BITS - PASS1_BITS);
        tmp[base + 3] = descale(p6 + m2 + m3, CONST_BITS - PASS1_BITS);
        tmp[base + 1] = descale(p7 + m1 + m4, CONST_BITS - PASS1_BITS);
    }

    // Pass 2: columns (undo `PASS1_BITS` and divide by 8 for exact ITU-T.81 scaling).
    let mut out = [0i16; 64];
    for c in 0..8 {
        let x0 = tmp[c];
        let x1 = tmp[8 + c];
        let x2 = tmp[16 + c];
        let x3 = tmp[24 + c];
        let x4 = tmp[32 + c];
        let x5 = tmp[40 + c];
        let x6 = tmp[48 + c];
        let x7 = tmp[56 + c];

        let t0 = x0 + x7;
        let t1 = x1 + x6;
        let t2 = x2 + x5;
        let t3 = x3 + x4;

        let t10 = t0 + t3;
        let t13 = t0 - t3;
        let t11 = t1 + t2;
        let t12 = t1 - t2;

        #[allow(clippy::cast_possible_truncation)]
        {
            out[c] = descale(t10 + t11, PASS1_BITS + 3) as i16;
            out[32 + c] = descale(t10 - t11, PASS1_BITS + 3) as i16;

            let z1 = (t12 + t13) * FIX_0_541_196_100;
            out[16 + c] = descale(z1 + t13 * FIX_0_765_366_865, CONST_BITS + PASS1_BITS + 3) as i16;
            out[48 + c] = descale(z1 - t12 * FIX_1_847_759_065, CONST_BITS + PASS1_BITS + 3) as i16;

            let t4 = x3 - x4;
            let t5 = x2 - x5;
            let t6 = x1 - x6;
            let t7 = x0 - x7;

            let z1 = t4 + t7;
            let z2 = t5 + t6;
            let z3 = t4 + t6;
            let z4 = t5 + t7;
            let z5 = (z3 + z4) * FIX_1_175_875_602;

            let p4 = t4 * FIX_0_298_631_336;
            let p5 = t5 * FIX_2_053_119_869;
            let p6 = t6 * FIX_3_072_711_026;
            let p7 = t7 * FIX_1_501_321_110;
            let m1 = -z1 * FIX_0_899_976_223;
            let m2 = -z2 * FIX_2_562_915_447;
            let m3 = -z3 * FIX_1_961_570_560 + z5;
            let m4 = -z4 * FIX_0_390_180_644 + z5;

            out[56 + c] = descale(p4 + m1 + m3, CONST_BITS + PASS1_BITS + 3) as i16;
            out[40 + c] = descale(p5 + m2 + m4, CONST_BITS + PASS1_BITS + 3) as i16;
            out[24 + c] = descale(p6 + m2 + m3, CONST_BITS + PASS1_BITS + 3) as i16;
            out[8 + c] = descale(p7 + m1 + m4, CONST_BITS + PASS1_BITS + 3) as i16;
        }
    }
    out
}

/// Runtime-dispatched 2D 8×8 integer forward DCT (bit-identical to
/// [`fdct_8x8_scalar`]).
#[must_use]
pub fn fdct_8x8(input: &[i16; 64]) -> [i16; 64] {
    simd::fdct_8x8(input)
}

/// Quantize a natural-order 8×8 DCT block into zigzag order using symmetric
/// round-to-nearest integer division, clamping DC to `-1024..=1016` and AC to
/// `-1023..=1023` so every difference and coefficient stays within ITU-T.81
/// 8-bit baseline/progressive Huffman categories (`DC <= 11`, `AC <= 10`).
#[must_use]
pub fn quantize_zigzag(dct: &[i16; 64], quant_natural: &[u8; 64]) -> [i16; 64] {
    let mut zz = [0i16; 64];
    for (k, &nat) in UNZIGZAG.iter().enumerate() {
        let c = i32::from(dct[nat]);
        let q = i32::from(quant_natural[nat]);
        let half = q >> 1;
        let qv = if c >= 0 {
            (c + half) / q
        } else {
            -((-c + half) / q)
        };
        let clamped = if k == 0 {
            qv.clamp(-1024, 1016)
        } else {
            qv.clamp(-1023, 1023)
        };
        #[allow(clippy::cast_possible_truncation)]
        {
            zz[k] = clamped as i16;
        }
    }
    zz
}
