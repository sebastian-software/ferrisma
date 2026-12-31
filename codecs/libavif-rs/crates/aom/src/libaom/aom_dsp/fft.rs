/*
 * Copyright (c) 2018, Alliance for Open Media. All rights reserved.
 *
 * This source code is subject to the terms of the BSD 2 Clause License and
 * the Alliance for Open Media Patent License 1.0. If the BSD 2 Clause License
 * was not distributed with this source code in the LICENSE file, you can
 * obtain it at www.aomedia.org/license/software. If the Alliance for Open
 * Media Patent License 1.0 was not distributed with this source code in the
 * PATENTS file, you can obtain it at www.aomedia.org/license/patent.
 */

// Ported from upstream/aom/aom_dsp/fft.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

#[cfg(test)]
use ::core::mem::MaybeUninit;

use crate::aom_dsp::variance::Plane2D;
use crate::types::*;

#[forbid(unsafe_code)]
mod core {
    use ::core::mem::MaybeUninit;

    const K_WEIGHT0: f32 = 0.0f32;
    const K_WEIGHT2: f32 = 0.707107f32;
    const K_WEIGHT3: f32 = 0.92388f32;
    const K_WEIGHT4: f32 = 0.382683f32;
    const K_WEIGHT5: f32 = 0.980785f32;
    const K_WEIGHT6: f32 = 0.19509f32;
    const K_WEIGHT7: f32 = 0.83147f32;
    const K_WEIGHT8: f32 = 0.55557f32;

    pub(super) trait FftKernel<const N: usize> {
        fn fft1d(i: [f32; N]) -> [f32; N];
        fn ifft1d(i: [f32; N]) -> [f32; N];
    }

    pub(super) struct Fft2;
    pub(super) struct Fft4;
    pub(super) struct Fft8;
    pub(super) struct Fft16;
    pub(super) struct Fft32;

    impl FftKernel<2> for Fft2 {
        #[inline(always)]
        fn fft1d(i: [f32; 2]) -> [f32; 2] {
            fft1d_2(i)
        }
        #[inline(always)]
        fn ifft1d(i: [f32; 2]) -> [f32; 2] {
            ifft1d_2(i)
        }
    }

    impl FftKernel<4> for Fft4 {
        #[inline(always)]
        fn fft1d(i: [f32; 4]) -> [f32; 4] {
            fft1d_4(i)
        }
        #[inline(always)]
        fn ifft1d(i: [f32; 4]) -> [f32; 4] {
            ifft1d_4(i)
        }
    }

    impl FftKernel<8> for Fft8 {
        #[inline(always)]
        fn fft1d(i: [f32; 8]) -> [f32; 8] {
            fft1d_8(i)
        }
        #[inline(always)]
        fn ifft1d(i: [f32; 8]) -> [f32; 8] {
            ifft1d_8(i)
        }
    }

    impl FftKernel<16> for Fft16 {
        #[inline(always)]
        fn fft1d(i: [f32; 16]) -> [f32; 16] {
            fft1d_16(i)
        }
        #[inline(always)]
        fn ifft1d(i: [f32; 16]) -> [f32; 16] {
            ifft1d_16(i)
        }
    }

    impl FftKernel<32> for Fft32 {
        #[inline(always)]
        fn fft1d(i: [f32; 32]) -> [f32; 32] {
            fft1d_32(i)
        }
        #[inline(always)]
        fn ifft1d(i: [f32; 32]) -> [f32; 32] {
            ifft1d_32(i)
        }
    }

    #[inline(always)]
    pub(super) fn unpack_2d_output(col_fft: &[f32], output: &mut [MaybeUninit<f32>], n: usize) {
        let half = n / 2;
        for y in 0..half + 1 {
            let y2 = y + half;
            let y_extra = y2 > half && y2 < n;
            for x in 0..half + 1 {
                let x2 = x + half;
                let x_extra = x2 > half && x2 < n;
                let c_yx = col_fft[y * n + x];
                let c_y2x2 = if x_extra && y_extra {
                    col_fft[y2 * n + x2]
                } else {
                    0.0f32
                };
                let c_y2x = if y_extra { col_fft[y2 * n + x] } else { 0.0f32 };
                let c_yx2 = if x_extra { col_fft[y * n + x2] } else { 0.0f32 };

                output[2 * (y * n + x)].write(c_yx - c_y2x2);
                output[2 * (y * n + x) + 1].write(c_y2x + c_yx2);
                if y_extra {
                    output[2 * ((n - y) * n + x)].write(c_yx + c_y2x2);
                    output[2 * ((n - y) * n + x) + 1].write(-c_y2x + c_yx2);
                }
            }
        }
    }

    #[inline(always)]
    pub(super) fn fft1d_2(i: [f32; 2]) -> [f32; 2] {
        [i[0] + i[1], i[0] - i[1]]
    }

    #[inline(always)]
    pub(super) fn fft1d_4(i: [f32; 4]) -> [f32; 4] {
        let w0 = i[0] + i[2];
        let w1 = i[0] - i[2];
        let w2 = i[1] + i[3];
        let w3 = i[1] - i[3];
        [w0 + w2, w1, w0 - w2, K_WEIGHT0 - w3]
    }

    #[inline(always)]
    pub(super) fn fft1d_8(i: [f32; 8]) -> [f32; 8] {
        let w0 = i[0] + i[4];
        let w1 = i[0] - i[4];
        let w2 = i[2] + i[6];
        let w3 = i[2] - i[6];
        let w4 = w0 + w2;
        let w5 = w0 - w2;
        let w7 = i[1] + i[5];
        let w8 = i[1] - i[5];
        let w9 = i[3] + i[7];
        let w10 = i[3] - i[7];
        let w11 = w7 + w9;
        let w12 = w7 - w9;
        [
            w4 + w11,
            w1 + K_WEIGHT2 * (w8 - w10),
            w5,
            w1 - K_WEIGHT2 * (w8 - w10),
            w4 - w11,
            (K_WEIGHT0 - w3) - K_WEIGHT2 * (w10 + w8),
            K_WEIGHT0 - w12,
            w3 - K_WEIGHT2 * (w10 + w8),
        ]
    }

    #[inline(always)]
    pub(super) fn fft1d_16(i: [f32; 16]) -> [f32; 16] {
        let w0 = i[0] + i[8];
        let w1 = i[0] - i[8];
        let w2 = i[4] + i[12];
        let w3 = i[4] - i[12];
        let w4 = w0 + w2;
        let w5 = w0 - w2;
        let w7 = i[2] + i[10];
        let w8 = i[2] - i[10];
        let w9 = i[6] + i[14];
        let w10 = i[6] - i[14];
        let w11 = w7 + w9;
        let w12 = w7 - w9;
        let w14 = w4 + w11;
        let w15 = w4 - w11;
        let w16 = [
            w1 + K_WEIGHT2 * (w8 - w10),
            (K_WEIGHT0 - w3) - K_WEIGHT2 * (w10 + w8),
        ];
        let w18 = [w1 - K_WEIGHT2 * (w8 - w10), w3 - K_WEIGHT2 * (w10 + w8)];
        let w19 = i[1] + i[9];
        let w20 = i[1] - i[9];
        let w21 = i[5] + i[13];
        let w22 = i[5] - i[13];
        let w23 = w19 + w21;
        let w24 = w19 - w21;
        let w26 = i[3] + i[11];
        let w27 = i[3] - i[11];
        let w28 = i[7] + i[15];
        let w29 = i[7] - i[15];
        let w30 = w26 + w28;
        let w31 = w26 - w28;
        let w33 = w23 + w30;
        let w34 = w23 - w30;
        let w35 = [
            w20 + K_WEIGHT2 * (w27 - w29),
            (K_WEIGHT0 - w22) - K_WEIGHT2 * (w29 + w27),
        ];
        let w37 = [w20 - K_WEIGHT2 * (w27 - w29), w22 - K_WEIGHT2 * (w29 + w27)];
        [
            w14 + w33,
            w16[0] + (K_WEIGHT3 * w35[0] + K_WEIGHT4 * w35[1]),
            w5 + K_WEIGHT2 * (w24 - w31),
            w18[0] + (K_WEIGHT4 * w37[0] + K_WEIGHT3 * w37[1]),
            w15,
            w18[0] + ((K_WEIGHT0 - K_WEIGHT4 * w37[0]) - K_WEIGHT3 * w37[1]),
            w5 - K_WEIGHT2 * (w24 - w31),
            w16[0] + ((K_WEIGHT0 - K_WEIGHT3 * w35[0]) - K_WEIGHT4 * w35[1]),
            w14 - w33,
            w16[1] + (K_WEIGHT3 * w35[1] - K_WEIGHT4 * w35[0]),
            (K_WEIGHT0 - w12) - K_WEIGHT2 * (w31 + w24),
            w18[1] + (K_WEIGHT4 * w37[1] - K_WEIGHT3 * w37[0]),
            K_WEIGHT0 - w34,
            (K_WEIGHT0 - w18[1]) - (K_WEIGHT3 * w37[0] - K_WEIGHT4 * w37[1]),
            w12 - K_WEIGHT2 * (w31 + w24),
            (K_WEIGHT0 - w16[1]) - (K_WEIGHT4 * w35[0] - K_WEIGHT3 * w35[1]),
        ]
    }

    #[inline(always)]
    pub(super) fn fft1d_32(i: [f32; 32]) -> [f32; 32] {
        let w0 = i[0] + i[16];
        let w1 = i[0] - i[16];
        let w2 = i[8] + i[24];
        let w3 = i[8] - i[24];
        let w4 = w0 + w2;
        let w5 = w0 - w2;
        let w7 = i[4] + i[20];
        let w8 = i[4] - i[20];
        let w9 = i[12] + i[28];
        let w10 = i[12] - i[28];
        let w11 = w7 + w9;
        let w12 = w7 - w9;
        let w14 = w4 + w11;
        let w15 = w4 - w11;
        let w16 = [
            w1 + K_WEIGHT2 * (w8 - w10),
            (K_WEIGHT0 - w3) - K_WEIGHT2 * (w10 + w8),
        ];
        let w18 = [w1 - K_WEIGHT2 * (w8 - w10), w3 - K_WEIGHT2 * (w10 + w8)];
        let w19 = i[2] + i[18];
        let w20 = i[2] - i[18];
        let w21 = i[10] + i[26];
        let w22 = i[10] - i[26];
        let w23 = w19 + w21;
        let w24 = w19 - w21;
        let w26 = i[6] + i[22];
        let w27 = i[6] - i[22];
        let w28 = i[14] + i[30];
        let w29 = i[14] - i[30];
        let w30 = w26 + w28;
        let w31 = w26 - w28;
        let w33 = w23 + w30;
        let w34 = w23 - w30;
        let w35 = [
            w20 + K_WEIGHT2 * (w27 - w29),
            (K_WEIGHT0 - w22) - K_WEIGHT2 * (w29 + w27),
        ];
        let w37 = [w20 - K_WEIGHT2 * (w27 - w29), w22 - K_WEIGHT2 * (w29 + w27)];
        let w38 = w14 + w33;
        let w39 = w14 - w33;
        let w40 = [
            w16[0] + (K_WEIGHT3 * w35[0] + K_WEIGHT4 * w35[1]),
            w16[1] + (K_WEIGHT3 * w35[1] - K_WEIGHT4 * w35[0]),
        ];
        let w41 = [
            w5 + K_WEIGHT2 * (w24 - w31),
            (K_WEIGHT0 - w12) - K_WEIGHT2 * (w31 + w24),
        ];
        let w42 = [
            w18[0] + (K_WEIGHT4 * w37[0] + K_WEIGHT3 * w37[1]),
            w18[1] + (K_WEIGHT4 * w37[1] - K_WEIGHT3 * w37[0]),
        ];
        let w44 = [
            w18[0] + ((K_WEIGHT0 - K_WEIGHT4 * w37[0]) - K_WEIGHT3 * w37[1]),
            (K_WEIGHT0 - w18[1]) - (K_WEIGHT3 * w37[0] - K_WEIGHT4 * w37[1]),
        ];
        let w45 = [w5 - K_WEIGHT2 * (w24 - w31), w12 - K_WEIGHT2 * (w31 + w24)];
        let w46 = [
            w16[0] + ((K_WEIGHT0 - K_WEIGHT3 * w35[0]) - K_WEIGHT4 * w35[1]),
            (K_WEIGHT0 - w16[1]) - (K_WEIGHT4 * w35[0] - K_WEIGHT3 * w35[1]),
        ];
        let w47 = i[1] + i[17];
        let w48 = i[1] - i[17];
        let w49 = i[9] + i[25];
        let w50 = i[9] - i[25];
        let w51 = w47 + w49;
        let w52 = w47 - w49;
        let w54 = i[5] + i[21];
        let w55 = i[5] - i[21];
        let w56 = i[13] + i[29];
        let w57 = i[13] - i[29];
        let w58 = w54 + w56;
        let w59 = w54 - w56;
        let w61 = w51 + w58;
        let w62 = w51 - w58;
        let w63 = [
            w48 + K_WEIGHT2 * (w55 - w57),
            (K_WEIGHT0 - w50) - K_WEIGHT2 * (w57 + w55),
        ];
        let w65 = [w48 - K_WEIGHT2 * (w55 - w57), w50 - K_WEIGHT2 * (w57 + w55)];
        let w66 = i[3] + i[19];
        let w67 = i[3] - i[19];
        let w68 = i[11] + i[27];
        let w69 = i[11] - i[27];
        let w70 = w66 + w68;
        let w71 = w66 - w68;
        let w73 = i[7] + i[23];
        let w74 = i[7] - i[23];
        let w75 = i[15] + i[31];
        let w76 = i[15] - i[31];
        let w77 = w73 + w75;
        let w78 = w73 - w75;
        let w80 = w70 + w77;
        let w81 = w70 - w77;
        let w82 = [
            w67 + K_WEIGHT2 * (w74 - w76),
            (K_WEIGHT0 - w69) - K_WEIGHT2 * (w76 + w74),
        ];
        let w84 = [w67 - K_WEIGHT2 * (w74 - w76), w69 - K_WEIGHT2 * (w76 + w74)];
        let w85 = w61 + w80;
        let w86 = w61 - w80;
        let w87 = [
            w63[0] + (K_WEIGHT3 * w82[0] + K_WEIGHT4 * w82[1]),
            w63[1] + (K_WEIGHT3 * w82[1] - K_WEIGHT4 * w82[0]),
        ];
        let w88 = [
            w52 + K_WEIGHT2 * (w71 - w78),
            (K_WEIGHT0 - w59) - K_WEIGHT2 * (w78 + w71),
        ];
        let w89 = [
            w65[0] + (K_WEIGHT4 * w84[0] + K_WEIGHT3 * w84[1]),
            w65[1] + (K_WEIGHT4 * w84[1] - K_WEIGHT3 * w84[0]),
        ];
        let w91 = [
            w65[0] + ((K_WEIGHT0 - K_WEIGHT4 * w84[0]) - K_WEIGHT3 * w84[1]),
            (K_WEIGHT0 - w65[1]) - (K_WEIGHT3 * w84[0] - K_WEIGHT4 * w84[1]),
        ];
        let w92 = [w52 - K_WEIGHT2 * (w71 - w78), w59 - K_WEIGHT2 * (w78 + w71)];
        let w93 = [
            w63[0] + ((K_WEIGHT0 - K_WEIGHT3 * w82[0]) - K_WEIGHT4 * w82[1]),
            (K_WEIGHT0 - w63[1]) - (K_WEIGHT4 * w82[0] - K_WEIGHT3 * w82[1]),
        ];
        [
            w38 + w85,
            w40[0] + (K_WEIGHT5 * w87[0] + K_WEIGHT6 * w87[1]),
            w41[0] + (K_WEIGHT3 * w88[0] + K_WEIGHT4 * w88[1]),
            w42[0] + (K_WEIGHT7 * w89[0] + K_WEIGHT8 * w89[1]),
            w15 + K_WEIGHT2 * (w62 - w81),
            w44[0] + (K_WEIGHT8 * w91[0] + K_WEIGHT7 * w91[1]),
            w45[0] + (K_WEIGHT4 * w92[0] + K_WEIGHT3 * w92[1]),
            w46[0] + (K_WEIGHT6 * w93[0] + K_WEIGHT5 * w93[1]),
            w39,
            w46[0] + ((K_WEIGHT0 - K_WEIGHT6 * w93[0]) - K_WEIGHT5 * w93[1]),
            w45[0] + ((K_WEIGHT0 - K_WEIGHT4 * w92[0]) - K_WEIGHT3 * w92[1]),
            w44[0] + ((K_WEIGHT0 - K_WEIGHT8 * w91[0]) - K_WEIGHT7 * w91[1]),
            w15 - K_WEIGHT2 * (w62 - w81),
            w42[0] + ((K_WEIGHT0 - K_WEIGHT7 * w89[0]) - K_WEIGHT8 * w89[1]),
            w41[0] + ((K_WEIGHT0 - K_WEIGHT3 * w88[0]) - K_WEIGHT4 * w88[1]),
            w40[0] + ((K_WEIGHT0 - K_WEIGHT5 * w87[0]) - K_WEIGHT6 * w87[1]),
            w38 - w85,
            w40[1] + (K_WEIGHT5 * w87[1] - K_WEIGHT6 * w87[0]),
            w41[1] + (K_WEIGHT3 * w88[1] - K_WEIGHT4 * w88[0]),
            w42[1] + (K_WEIGHT7 * w89[1] - K_WEIGHT8 * w89[0]),
            (K_WEIGHT0 - w34) - K_WEIGHT2 * (w81 + w62),
            w44[1] + (K_WEIGHT8 * w91[1] - K_WEIGHT7 * w91[0]),
            w45[1] + (K_WEIGHT4 * w92[1] - K_WEIGHT3 * w92[0]),
            w46[1] + (K_WEIGHT6 * w93[1] - K_WEIGHT5 * w93[0]),
            K_WEIGHT0 - w86,
            (K_WEIGHT0 - w46[1]) - (K_WEIGHT5 * w93[0] - K_WEIGHT6 * w93[1]),
            (K_WEIGHT0 - w45[1]) - (K_WEIGHT3 * w92[0] - K_WEIGHT4 * w92[1]),
            (K_WEIGHT0 - w44[1]) - (K_WEIGHT7 * w91[0] - K_WEIGHT8 * w91[1]),
            w34 - K_WEIGHT2 * (w81 + w62),
            (K_WEIGHT0 - w42[1]) - (K_WEIGHT8 * w89[0] - K_WEIGHT7 * w89[1]),
            (K_WEIGHT0 - w41[1]) - (K_WEIGHT4 * w88[0] - K_WEIGHT3 * w88[1]),
            (K_WEIGHT0 - w40[1]) - (K_WEIGHT6 * w87[0] - K_WEIGHT5 * w87[1]),
        ]
    }

    #[inline(always)]
    pub(super) fn ifft1d_2(i: [f32; 2]) -> [f32; 2] {
        [i[0] + i[1], i[0] - i[1]]
    }

    #[inline(always)]
    pub(super) fn ifft1d_4(i: [f32; 4]) -> [f32; 4] {
        let w2 = i[0] + i[2];
        let w3 = i[0] - i[2];
        let w4 = [i[1] + i[1], i[3] - i[3]];
        let w5 = [i[1] - i[1], (K_WEIGHT0 - i[3]) - i[3]];
        [w2 + w4[0], w3 + w5[1], w2 - w4[0], w3 - w5[1]]
    }

    #[inline(always)]
    pub(super) fn ifft1d_8(i: [f32; 8]) -> [f32; 8] {
        let w6 = i[0] + i[4];
        let w7 = i[0] - i[4];
        let w8 = [i[2] + i[2], i[6] - i[6]];
        let w9 = [i[2] - i[2], (K_WEIGHT0 - i[6]) - i[6]];
        let w10 = [w6 + w8[0], w8[1]];
        let w11 = [w6 - w8[0], K_WEIGHT0 - w8[1]];
        let w12 = [w7 + w9[1], K_WEIGHT0 - w9[0]];
        let w13 = [w7 - w9[1], w9[0]];
        let w14 = [i[1] + i[3], i[7] - i[5]];
        let w15 = [i[1] - i[3], (K_WEIGHT0 - i[5]) - i[7]];
        let w16 = [i[3] + i[1], i[5] - i[7]];
        let w17 = [i[3] - i[1], (K_WEIGHT0 - i[7]) - i[5]];
        let w18 = [w14[0] + w16[0], w14[1] + w16[1]];
        let w19 = [w14[0] - w16[0], w14[1] - w16[1]];
        let w20 = [w15[0] + w17[1], w15[1] - w17[0]];
        let w21 = [w15[0] - w17[1], w15[1] + w17[0]];
        [
            w10[0] + w18[0],
            w12[0] + K_WEIGHT2 * (w20[0] + w20[1]),
            w11[0] + w19[1],
            w13[0] - K_WEIGHT2 * (w21[0] - w21[1]),
            w10[0] - w18[0],
            w12[0] + ((K_WEIGHT0 - K_WEIGHT2 * w20[0]) - K_WEIGHT2 * w20[1]),
            w11[0] - w19[1],
            w13[0] + K_WEIGHT2 * (w21[0] - w21[1]),
        ]
    }

    #[inline(always)]
    pub(super) fn ifft1d_16(i: [f32; 16]) -> [f32; 16] {
        let w14 = i[0] + i[8];
        let w15 = i[0] - i[8];
        let w16 = [i[4] + i[4], i[12] - i[12]];
        let w17 = [i[4] - i[4], (K_WEIGHT0 - i[12]) - i[12]];
        let w18 = [w14 + w16[0], w16[1]];
        let w19 = [w14 - w16[0], K_WEIGHT0 - w16[1]];
        let w20 = [w15 + w17[1], K_WEIGHT0 - w17[0]];
        let w21 = [w15 - w17[1], w17[0]];
        let w22 = [i[2] + i[6], i[14] - i[10]];
        let w23 = [i[2] - i[6], (K_WEIGHT0 - i[10]) - i[14]];
        let w24 = [i[6] + i[2], i[10] - i[14]];
        let w25 = [i[6] - i[2], (K_WEIGHT0 - i[14]) - i[10]];
        let w26 = [w22[0] + w24[0], w22[1] + w24[1]];
        let w27 = [w22[0] - w24[0], w22[1] - w24[1]];
        let w28 = [w23[0] + w25[1], w23[1] - w25[0]];
        let w29 = [w23[0] - w25[1], w23[1] + w25[0]];
        let w30 = [w18[0] + w26[0], w18[1] + w26[1]];
        let w31 = [w18[0] - w26[0], w18[1] - w26[1]];
        let w32 = [
            w20[0] + K_WEIGHT2 * (w28[0] + w28[1]),
            w20[1] + K_WEIGHT2 * (w28[1] - w28[0]),
        ];
        let w33 = [
            w20[0] + ((K_WEIGHT0 - K_WEIGHT2 * w28[0]) - K_WEIGHT2 * w28[1]),
            w20[1] + K_WEIGHT2 * (w28[0] - w28[1]),
        ];
        let w34 = [w19[0] + w27[1], w19[1] - w27[0]];
        let w35 = [w19[0] - w27[1], w19[1] + w27[0]];
        let w36 = [
            w21[0] - K_WEIGHT2 * (w29[0] - w29[1]),
            w21[1] - K_WEIGHT2 * (w29[1] + w29[0]),
        ];
        let w37 = [
            w21[0] + K_WEIGHT2 * (w29[0] - w29[1]),
            w21[1] + K_WEIGHT2 * (w29[1] + w29[0]),
        ];
        let w38 = [i[1] + i[7], i[15] - i[9]];
        let w39 = [i[1] - i[7], (K_WEIGHT0 - i[9]) - i[15]];
        let w40 = [i[5] + i[3], i[11] - i[13]];
        let w41 = [i[5] - i[3], (K_WEIGHT0 - i[13]) - i[11]];
        let w42 = [w38[0] + w40[0], w38[1] + w40[1]];
        let w43 = [w38[0] - w40[0], w38[1] - w40[1]];
        let w44 = [w39[0] + w41[1], w39[1] - w41[0]];
        let w45 = [w39[0] - w41[1], w39[1] + w41[0]];
        let w46 = [i[3] + i[5], i[13] - i[11]];
        let w47 = [i[3] - i[5], (K_WEIGHT0 - i[11]) - i[13]];
        let w48 = [i[7] + i[1], i[9] - i[15]];
        let w49 = [i[7] - i[1], (K_WEIGHT0 - i[15]) - i[9]];
        let w50 = [w46[0] + w48[0], w46[1] + w48[1]];
        let w51 = [w46[0] - w48[0], w46[1] - w48[1]];
        let w52 = [w47[0] + w49[1], w47[1] - w49[0]];
        let w53 = [w47[0] - w49[1], w47[1] + w49[0]];
        let w54 = [w42[0] + w50[0], w42[1] + w50[1]];
        let w55 = [w42[0] - w50[0], w42[1] - w50[1]];
        let w56 = [
            w44[0] + K_WEIGHT2 * (w52[0] + w52[1]),
            w44[1] + K_WEIGHT2 * (w52[1] - w52[0]),
        ];
        let w57 = [
            w44[0] + ((K_WEIGHT0 - K_WEIGHT2 * w52[0]) - K_WEIGHT2 * w52[1]),
            w44[1] + K_WEIGHT2 * (w52[0] - w52[1]),
        ];
        let w58 = [w43[0] + w51[1], w43[1] - w51[0]];
        let w59 = [w43[0] - w51[1], w43[1] + w51[0]];
        let w60 = [
            w45[0] - K_WEIGHT2 * (w53[0] - w53[1]),
            w45[1] - K_WEIGHT2 * (w53[1] + w53[0]),
        ];
        let w61 = [
            w45[0] + K_WEIGHT2 * (w53[0] - w53[1]),
            w45[1] + K_WEIGHT2 * (w53[1] + w53[0]),
        ];
        [
            w30[0] + w54[0],
            w32[0] + (K_WEIGHT3 * w56[0] + K_WEIGHT4 * w56[1]),
            w34[0] + K_WEIGHT2 * (w58[0] + w58[1]),
            w36[0] + (K_WEIGHT4 * w60[0] + K_WEIGHT3 * w60[1]),
            w31[0] + w55[1],
            w33[0] - (K_WEIGHT4 * w57[0] - K_WEIGHT3 * w57[1]),
            w35[0] - K_WEIGHT2 * (w59[0] - w59[1]),
            w37[0] - (K_WEIGHT3 * w61[0] - K_WEIGHT4 * w61[1]),
            w30[0] - w54[0],
            w32[0] + ((K_WEIGHT0 - K_WEIGHT3 * w56[0]) - K_WEIGHT4 * w56[1]),
            w34[0] + ((K_WEIGHT0 - K_WEIGHT2 * w58[0]) - K_WEIGHT2 * w58[1]),
            w36[0] + ((K_WEIGHT0 - K_WEIGHT4 * w60[0]) - K_WEIGHT3 * w60[1]),
            w31[0] - w55[1],
            w33[0] + (K_WEIGHT4 * w57[0] - K_WEIGHT3 * w57[1]),
            w35[0] + K_WEIGHT2 * (w59[0] - w59[1]),
            w37[0] + (K_WEIGHT3 * w61[0] - K_WEIGHT4 * w61[1]),
        ]
    }

    #[inline(always)]
    pub(super) fn ifft1d_32(i: [f32; 32]) -> [f32; 32] {
        let w30 = i[0] + i[16];
        let w31 = i[0] - i[16];
        let w32 = [i[8] + i[8], i[24] - i[24]];
        let w33 = [i[8] - i[8], (K_WEIGHT0 - i[24]) - i[24]];
        let w34 = [w30 + w32[0], w32[1]];
        let w35 = [w30 - w32[0], K_WEIGHT0 - w32[1]];
        let w36 = [w31 + w33[1], K_WEIGHT0 - w33[0]];
        let w37 = [w31 - w33[1], w33[0]];
        let w38 = [i[4] + i[12], i[28] - i[20]];
        let w39 = [i[4] - i[12], (K_WEIGHT0 - i[20]) - i[28]];
        let w40 = [i[12] + i[4], i[20] - i[28]];
        let w41 = [i[12] - i[4], (K_WEIGHT0 - i[28]) - i[20]];
        let w42 = [w38[0] + w40[0], w38[1] + w40[1]];
        let w43 = [w38[0] - w40[0], w38[1] - w40[1]];
        let w44 = [w39[0] + w41[1], w39[1] - w41[0]];
        let w45 = [w39[0] - w41[1], w39[1] + w41[0]];
        let w46 = [w34[0] + w42[0], w34[1] + w42[1]];
        let w47 = [w34[0] - w42[0], w34[1] - w42[1]];
        let w48 = [
            w36[0] + K_WEIGHT2 * (w44[0] + w44[1]),
            w36[1] + K_WEIGHT2 * (w44[1] - w44[0]),
        ];
        let w49 = [
            w36[0] + ((K_WEIGHT0 - K_WEIGHT2 * w44[0]) - K_WEIGHT2 * w44[1]),
            w36[1] + K_WEIGHT2 * (w44[0] - w44[1]),
        ];
        let w50 = [w35[0] + w43[1], w35[1] - w43[0]];
        let w51 = [w35[0] - w43[1], w35[1] + w43[0]];
        let w52 = [
            w37[0] - K_WEIGHT2 * (w45[0] - w45[1]),
            w37[1] - K_WEIGHT2 * (w45[1] + w45[0]),
        ];
        let w53 = [
            w37[0] + K_WEIGHT2 * (w45[0] - w45[1]),
            w37[1] + K_WEIGHT2 * (w45[1] + w45[0]),
        ];
        let w54 = [i[2] + i[14], i[30] - i[18]];
        let w55 = [i[2] - i[14], (K_WEIGHT0 - i[18]) - i[30]];
        let w56 = [i[10] + i[6], i[22] - i[26]];
        let w57 = [i[10] - i[6], (K_WEIGHT0 - i[26]) - i[22]];
        let w58 = [w54[0] + w56[0], w54[1] + w56[1]];
        let w59 = [w54[0] - w56[0], w54[1] - w56[1]];
        let w60 = [w55[0] + w57[1], w55[1] - w57[0]];
        let w61 = [w55[0] - w57[1], w55[1] + w57[0]];
        let w62 = [i[6] + i[10], i[26] - i[22]];
        let w63 = [i[6] - i[10], (K_WEIGHT0 - i[22]) - i[26]];
        let w64 = [i[14] + i[2], i[18] - i[30]];
        let w65 = [i[14] - i[2], (K_WEIGHT0 - i[30]) - i[18]];
        let w66 = [w62[0] + w64[0], w62[1] + w64[1]];
        let w67 = [w62[0] - w64[0], w62[1] - w64[1]];
        let w68 = [w63[0] + w65[1], w63[1] - w65[0]];
        let w69 = [w63[0] - w65[1], w63[1] + w65[0]];
        let w70 = [w58[0] + w66[0], w58[1] + w66[1]];
        let w71 = [w58[0] - w66[0], w58[1] - w66[1]];
        let w72 = [
            w60[0] + K_WEIGHT2 * (w68[0] + w68[1]),
            w60[1] + K_WEIGHT2 * (w68[1] - w68[0]),
        ];
        let w73 = [
            w60[0] + ((K_WEIGHT0 - K_WEIGHT2 * w68[0]) - K_WEIGHT2 * w68[1]),
            w60[1] + K_WEIGHT2 * (w68[0] - w68[1]),
        ];
        let w74 = [w59[0] + w67[1], w59[1] - w67[0]];
        let w75 = [w59[0] - w67[1], w59[1] + w67[0]];
        let w76 = [
            w61[0] - K_WEIGHT2 * (w69[0] - w69[1]),
            w61[1] - K_WEIGHT2 * (w69[1] + w69[0]),
        ];
        let w77 = [
            w61[0] + K_WEIGHT2 * (w69[0] - w69[1]),
            w61[1] + K_WEIGHT2 * (w69[1] + w69[0]),
        ];
        let w78 = [w46[0] + w70[0], w46[1] + w70[1]];
        let w79 = [w46[0] - w70[0], w46[1] - w70[1]];
        let w80 = [
            w48[0] + (K_WEIGHT3 * w72[0] + K_WEIGHT4 * w72[1]),
            w48[1] + (K_WEIGHT3 * w72[1] - K_WEIGHT4 * w72[0]),
        ];
        let w81 = [
            w48[0] + ((K_WEIGHT0 - K_WEIGHT3 * w72[0]) - K_WEIGHT4 * w72[1]),
            w48[1] + (K_WEIGHT4 * w72[0] - K_WEIGHT3 * w72[1]),
        ];
        let w82 = [
            w50[0] + K_WEIGHT2 * (w74[0] + w74[1]),
            w50[1] + K_WEIGHT2 * (w74[1] - w74[0]),
        ];
        let w83 = [
            w50[0] + ((K_WEIGHT0 - K_WEIGHT2 * w74[0]) - K_WEIGHT2 * w74[1]),
            w50[1] + K_WEIGHT2 * (w74[0] - w74[1]),
        ];
        let w84 = [
            w52[0] + (K_WEIGHT4 * w76[0] + K_WEIGHT3 * w76[1]),
            w52[1] + (K_WEIGHT4 * w76[1] - K_WEIGHT3 * w76[0]),
        ];
        let w85 = [
            w52[0] + ((K_WEIGHT0 - K_WEIGHT4 * w76[0]) - K_WEIGHT3 * w76[1]),
            w52[1] + (K_WEIGHT3 * w76[0] - K_WEIGHT4 * w76[1]),
        ];
        let w86 = [w47[0] + w71[1], w47[1] - w71[0]];
        let w87 = [w47[0] - w71[1], w47[1] + w71[0]];
        let w88 = [
            w49[0] - (K_WEIGHT4 * w73[0] - K_WEIGHT3 * w73[1]),
            w49[1] + ((K_WEIGHT0 - K_WEIGHT4 * w73[1]) - K_WEIGHT3 * w73[0]),
        ];
        let w89 = [
            w49[0] + (K_WEIGHT4 * w73[0] - K_WEIGHT3 * w73[1]),
            w49[1] + (K_WEIGHT4 * w73[1] + K_WEIGHT3 * w73[0]),
        ];
        let w90 = [
            w51[0] - K_WEIGHT2 * (w75[0] - w75[1]),
            w51[1] - K_WEIGHT2 * (w75[1] + w75[0]),
        ];
        let w91 = [
            w51[0] + K_WEIGHT2 * (w75[0] - w75[1]),
            w51[1] + K_WEIGHT2 * (w75[1] + w75[0]),
        ];
        let w92 = [
            w53[0] - (K_WEIGHT3 * w77[0] - K_WEIGHT4 * w77[1]),
            w53[1] + ((K_WEIGHT0 - K_WEIGHT3 * w77[1]) - K_WEIGHT4 * w77[0]),
        ];
        let w93 = [
            w53[0] + (K_WEIGHT3 * w77[0] - K_WEIGHT4 * w77[1]),
            w53[1] + (K_WEIGHT3 * w77[1] + K_WEIGHT4 * w77[0]),
        ];
        let w94 = [i[1] + i[15], i[31] - i[17]];
        let w95 = [i[1] - i[15], (K_WEIGHT0 - i[17]) - i[31]];
        let w96 = [i[9] + i[7], i[23] - i[25]];
        let w97 = [i[9] - i[7], (K_WEIGHT0 - i[25]) - i[23]];
        let w98 = [w94[0] + w96[0], w94[1] + w96[1]];
        let w99 = [w94[0] - w96[0], w94[1] - w96[1]];
        let w100 = [w95[0] + w97[1], w95[1] - w97[0]];
        let w101 = [w95[0] - w97[1], w95[1] + w97[0]];
        let w102 = [i[5] + i[11], i[27] - i[21]];
        let w103 = [i[5] - i[11], (K_WEIGHT0 - i[21]) - i[27]];
        let w104 = [i[13] + i[3], i[19] - i[29]];
        let w105 = [i[13] - i[3], (K_WEIGHT0 - i[29]) - i[19]];
        let w106 = [w102[0] + w104[0], w102[1] + w104[1]];
        let w107 = [w102[0] - w104[0], w102[1] - w104[1]];
        let w108 = [w103[0] + w105[1], w103[1] - w105[0]];
        let w109 = [w103[0] - w105[1], w103[1] + w105[0]];
        let w110 = [w98[0] + w106[0], w98[1] + w106[1]];
        let w111 = [w98[0] - w106[0], w98[1] - w106[1]];
        let w112 = [
            w100[0] + K_WEIGHT2 * (w108[0] + w108[1]),
            w100[1] + K_WEIGHT2 * (w108[1] - w108[0]),
        ];
        let w113 = [
            w100[0] + ((K_WEIGHT0 - K_WEIGHT2 * w108[0]) - K_WEIGHT2 * w108[1]),
            w100[1] + K_WEIGHT2 * (w108[0] - w108[1]),
        ];
        let w114 = [w99[0] + w107[1], w99[1] - w107[0]];
        let w115 = [w99[0] - w107[1], w99[1] + w107[0]];
        let w116 = [
            w101[0] - K_WEIGHT2 * (w109[0] - w109[1]),
            w101[1] - K_WEIGHT2 * (w109[1] + w109[0]),
        ];
        let w117 = [
            w101[0] + K_WEIGHT2 * (w109[0] - w109[1]),
            w101[1] + K_WEIGHT2 * (w109[1] + w109[0]),
        ];
        let w118 = [i[3] + i[13], i[29] - i[19]];
        let w119 = [i[3] - i[13], (K_WEIGHT0 - i[19]) - i[29]];
        let w120 = [i[11] + i[5], i[21] - i[27]];
        let w121 = [i[11] - i[5], (K_WEIGHT0 - i[27]) - i[21]];
        let w122 = [w118[0] + w120[0], w118[1] + w120[1]];
        let w123 = [w118[0] - w120[0], w118[1] - w120[1]];
        let w124 = [w119[0] + w121[1], w119[1] - w121[0]];
        let w125 = [w119[0] - w121[1], w119[1] + w121[0]];
        let w126 = [i[7] + i[9], i[25] - i[23]];
        let w127 = [i[7] - i[9], (K_WEIGHT0 - i[23]) - i[25]];
        let w128 = [i[15] + i[1], i[17] - i[31]];
        let w129 = [i[15] - i[1], (K_WEIGHT0 - i[31]) - i[17]];
        let w130 = [w126[0] + w128[0], w126[1] + w128[1]];
        let w131 = [w126[0] - w128[0], w126[1] - w128[1]];
        let w132 = [w127[0] + w129[1], w127[1] - w129[0]];
        let w133 = [w127[0] - w129[1], w127[1] + w129[0]];
        let w134 = [w122[0] + w130[0], w122[1] + w130[1]];
        let w135 = [w122[0] - w130[0], w122[1] - w130[1]];
        let w136 = [
            w124[0] + K_WEIGHT2 * (w132[0] + w132[1]),
            w124[1] + K_WEIGHT2 * (w132[1] - w132[0]),
        ];
        let w137 = [
            w124[0] + ((K_WEIGHT0 - K_WEIGHT2 * w132[0]) - K_WEIGHT2 * w132[1]),
            w124[1] + K_WEIGHT2 * (w132[0] - w132[1]),
        ];
        let w138 = [w123[0] + w131[1], w123[1] - w131[0]];
        let w139 = [w123[0] - w131[1], w123[1] + w131[0]];
        let w140 = [
            w125[0] - K_WEIGHT2 * (w133[0] - w133[1]),
            w125[1] - K_WEIGHT2 * (w133[1] + w133[0]),
        ];
        let w141 = [
            w125[0] + K_WEIGHT2 * (w133[0] - w133[1]),
            w125[1] + K_WEIGHT2 * (w133[1] + w133[0]),
        ];
        let w142 = [w110[0] + w134[0], w110[1] + w134[1]];
        let w143 = [w110[0] - w134[0], w110[1] - w134[1]];
        let w144 = [
            w112[0] + (K_WEIGHT3 * w136[0] + K_WEIGHT4 * w136[1]),
            w112[1] + (K_WEIGHT3 * w136[1] - K_WEIGHT4 * w136[0]),
        ];
        let w145 = [
            w112[0] + ((K_WEIGHT0 - K_WEIGHT3 * w136[0]) - K_WEIGHT4 * w136[1]),
            w112[1] + (K_WEIGHT4 * w136[0] - K_WEIGHT3 * w136[1]),
        ];
        let w146 = [
            w114[0] + K_WEIGHT2 * (w138[0] + w138[1]),
            w114[1] + K_WEIGHT2 * (w138[1] - w138[0]),
        ];
        let w147 = [
            w114[0] + ((K_WEIGHT0 - K_WEIGHT2 * w138[0]) - K_WEIGHT2 * w138[1]),
            w114[1] + K_WEIGHT2 * (w138[0] - w138[1]),
        ];
        let w148 = [
            w116[0] + (K_WEIGHT4 * w140[0] + K_WEIGHT3 * w140[1]),
            w116[1] + (K_WEIGHT4 * w140[1] - K_WEIGHT3 * w140[0]),
        ];
        let w149 = [
            w116[0] + ((K_WEIGHT0 - K_WEIGHT4 * w140[0]) - K_WEIGHT3 * w140[1]),
            w116[1] + (K_WEIGHT3 * w140[0] - K_WEIGHT4 * w140[1]),
        ];
        let w150 = [w111[0] + w135[1], w111[1] - w135[0]];
        let w151 = [w111[0] - w135[1], w111[1] + w135[0]];
        let w152 = [
            w113[0] - (K_WEIGHT4 * w137[0] - K_WEIGHT3 * w137[1]),
            w113[1] + ((K_WEIGHT0 - K_WEIGHT4 * w137[1]) - K_WEIGHT3 * w137[0]),
        ];
        let w153 = [
            w113[0] + (K_WEIGHT4 * w137[0] - K_WEIGHT3 * w137[1]),
            w113[1] + (K_WEIGHT4 * w137[1] + K_WEIGHT3 * w137[0]),
        ];
        let w154 = [
            w115[0] - K_WEIGHT2 * (w139[0] - w139[1]),
            w115[1] - K_WEIGHT2 * (w139[1] + w139[0]),
        ];
        let w155 = [
            w115[0] + K_WEIGHT2 * (w139[0] - w139[1]),
            w115[1] + K_WEIGHT2 * (w139[1] + w139[0]),
        ];
        let w156 = [
            w117[0] - (K_WEIGHT3 * w141[0] - K_WEIGHT4 * w141[1]),
            w117[1] + ((K_WEIGHT0 - K_WEIGHT3 * w141[1]) - K_WEIGHT4 * w141[0]),
        ];
        let w157 = [
            w117[0] + (K_WEIGHT3 * w141[0] - K_WEIGHT4 * w141[1]),
            w117[1] + (K_WEIGHT3 * w141[1] + K_WEIGHT4 * w141[0]),
        ];
        [
            w78[0] + w142[0],
            w80[0] + (K_WEIGHT5 * w144[0] + K_WEIGHT6 * w144[1]),
            w82[0] + (K_WEIGHT3 * w146[0] + K_WEIGHT4 * w146[1]),
            w84[0] + (K_WEIGHT7 * w148[0] + K_WEIGHT8 * w148[1]),
            w86[0] + K_WEIGHT2 * (w150[0] + w150[1]),
            w88[0] + (K_WEIGHT8 * w152[0] + K_WEIGHT7 * w152[1]),
            w90[0] + (K_WEIGHT4 * w154[0] + K_WEIGHT3 * w154[1]),
            w92[0] + (K_WEIGHT6 * w156[0] + K_WEIGHT5 * w156[1]),
            w79[0] + w143[1],
            w81[0] - (K_WEIGHT6 * w145[0] - K_WEIGHT5 * w145[1]),
            w83[0] - (K_WEIGHT4 * w147[0] - K_WEIGHT3 * w147[1]),
            w85[0] - (K_WEIGHT8 * w149[0] - K_WEIGHT7 * w149[1]),
            w87[0] - K_WEIGHT2 * (w151[0] - w151[1]),
            w89[0] - (K_WEIGHT7 * w153[0] - K_WEIGHT8 * w153[1]),
            w91[0] - (K_WEIGHT3 * w155[0] - K_WEIGHT4 * w155[1]),
            w93[0] - (K_WEIGHT5 * w157[0] - K_WEIGHT6 * w157[1]),
            w78[0] - w142[0],
            w80[0] + ((K_WEIGHT0 - K_WEIGHT5 * w144[0]) - K_WEIGHT6 * w144[1]),
            w82[0] + ((K_WEIGHT0 - K_WEIGHT3 * w146[0]) - K_WEIGHT4 * w146[1]),
            w84[0] + ((K_WEIGHT0 - K_WEIGHT7 * w148[0]) - K_WEIGHT8 * w148[1]),
            w86[0] + ((K_WEIGHT0 - K_WEIGHT2 * w150[0]) - K_WEIGHT2 * w150[1]),
            w88[0] + ((K_WEIGHT0 - K_WEIGHT8 * w152[0]) - K_WEIGHT7 * w152[1]),
            w90[0] + ((K_WEIGHT0 - K_WEIGHT4 * w154[0]) - K_WEIGHT3 * w154[1]),
            w92[0] + ((K_WEIGHT0 - K_WEIGHT6 * w156[0]) - K_WEIGHT5 * w156[1]),
            w79[0] - w143[1],
            w81[0] + (K_WEIGHT6 * w145[0] - K_WEIGHT5 * w145[1]),
            w83[0] + (K_WEIGHT4 * w147[0] - K_WEIGHT3 * w147[1]),
            w85[0] + (K_WEIGHT8 * w149[0] - K_WEIGHT7 * w149[1]),
            w87[0] + K_WEIGHT2 * (w151[0] - w151[1]),
            w89[0] + (K_WEIGHT7 * w153[0] - K_WEIGHT8 * w153[1]),
            w91[0] + (K_WEIGHT3 * w155[0] - K_WEIGHT4 * w155[1]),
            w93[0] + (K_WEIGHT5 * w157[0] - K_WEIGHT6 * w157[1]),
        ]
    }

    /// Computes Pass 1+2 (`mid`) and Pass 3+4 (`tmp`) of the 2D real FFT in safe
    /// Rust so `finish_fft_2d` can write `mid` into `output[..N2]`, `tmp` into
    /// `temp[..N2]`, and unpack `tmp` into `output[..2*N2]` (bit-identical to C).
    #[inline(always)]
    pub(super) fn fft_2d_compute<const N: usize, const N2: usize, K: FftKernel<N>>(
        input: &[f32],
    ) -> ([f32; N2], [f32; N2]) {
        let mut mid = [0.0f32; N2];
        for x in 0..N {
            let col = ::core::array::from_fn(|k| input[k * N + x]);
            mid[x * N..x * N + N].copy_from_slice(&K::fft1d(col));
        }
        let mut tmp = [0.0f32; N2];
        for x in 0..N {
            let col = ::core::array::from_fn(|k| mid[k * N + x]);
            tmp[x * N..x * N + N].copy_from_slice(&K::fft1d(col));
        }
        (mid, tmp)
    }

    #[inline(always)]
    pub(super) fn finish_fft_2d<const N: usize, const N2: usize>(
        mid: &[f32; N2],
        tmp: &[f32; N2],
        temp: &mut [MaybeUninit<f32>],
        output: &mut [MaybeUninit<f32>],
    ) {
        for (d, &v) in output[..N2].iter_mut().zip(mid) {
            d.write(v);
        }
        for (d, &v) in temp[..N2].iter_mut().zip(tmp) {
            d.write(v);
        }
        unpack_2d_output(tmp, output, N);
    }

    /// Stage 1 of 2D inverse real FFT: reads only the initialized half-spectrum
    /// rows (`x in 0..=N/2`) from `input` and returns the intermediate `N x N`
    /// buffer in safe Rust.
    #[inline(always)]
    pub(super) fn ifft_2d_stage1<const N: usize, const N2: usize, K: FftKernel<N>>(
        input: crate::aom_dsp::variance::Plane2D<'_, f32>,
    ) -> [f32; N2] {
        let half = N / 2;
        let mut temp = [0.0f32; N2];

        let col0 = ::core::array::from_fn(|y| {
            if y <= half {
                input.row(y)[0]
            } else {
                input.row(y - half)[1]
            }
        });
        let res0 = K::ifft1d(col0);
        for k in 0..N {
            temp[k * N] = res0[k];
        }

        let col1 = ::core::array::from_fn(|y| {
            if y <= half {
                input.row(y)[2 * half]
            } else {
                input.row(y - half)[2 * half + 1]
            }
        });
        let res1 = K::ifft1d(col1);
        for k in 0..N {
            temp[k * N + 1] = res1[k];
        }

        for x in 1..half {
            let col_re = ::core::array::from_fn(|y| input.row(y)[2 * x]);
            let res_re = K::fft1d(col_re);
            let dst_col = x + 1;
            for k in 0..N {
                temp[k * N + dst_col] = res_re[k];
            }

            let col_im = ::core::array::from_fn(|y| input.row(y)[2 * x + 1]);
            let res_im = K::fft1d(col_im);
            let dst_col_im = x + half;
            for k in 0..N {
                temp[k * N + dst_col_im] = res_im[k];
            }
        }
        temp
    }

    /// Fused Stage 2 + Stage 3 of 2D inverse real FFT: combines `temp` in
    /// transposed order into each `N`-element column vector, applies `K::ifft1d`,
    /// and writes the final transposed rows directly into `output` (N x N).
    #[inline(always)]
    pub(super) fn ifft_stage2_and_3<const N: usize, K: FftKernel<N>>(
        temp: &[f32],
        output: &mut [MaybeUninit<f32>],
    ) {
        let half = N / 2;
        for x in 0..N {
            let col = if x == 0 || x == half {
                let row_base = x * N;
                ::core::array::from_fn(|k| {
                    if k == 0 {
                        temp[row_base]
                    } else if k < half {
                        temp[row_base + k + 1] + 0.0f32
                    } else if k == half {
                        temp[row_base + 1]
                    } else {
                        temp[row_base + k] - 0.0f32
                    }
                })
            } else if x < half {
                let row_re = x * N;
                let row_im = (x + half) * N;
                ::core::array::from_fn(|k| {
                    if k == 0 {
                        temp[row_re]
                    } else if k < half {
                        temp[row_re + k + 1] + temp[row_im + k + half]
                    } else if k == half {
                        temp[row_re + 1]
                    } else {
                        temp[row_re + k] - temp[row_im + (k - half) + 1]
                    }
                })
            } else {
                let nx = N - x;
                let row_re = nx * N;
                let row_im = (nx + half) * N;
                ::core::array::from_fn(|k| {
                    if k == 0 {
                        temp[x * N]
                    } else if k < half {
                        temp[row_re + k + 1] - temp[row_im + k + half]
                    } else if k == half {
                        temp[x * N + 1]
                    } else {
                        temp[row_im + (k - half) + 1] + temp[row_re + k]
                    }
                })
            };
            let res = K::ifft1d(col);
            let dst_row = &mut output[x * N..x * N + N];
            for k in 0..N {
                dst_row[k].write(res[k]);
            }
        }
    }

    pub(super) fn ifft_gen_pack_dc_nyquist(
        input: crate::aom_dsp::variance::Plane2D<'_, f32>,
        output: &mut [f32],
        n: usize,
    ) {
        let half = n / 2;
        for y in 0..half + 1 {
            let row = input.row(y);
            output[y * n] = row[0];
            output[y * n + 1] = row[2 * half];
        }
        for y in half + 1..n {
            let row = input.row(y - half);
            output[y * n] = row[1];
            output[y * n + 1] = row[2 * half + 1];
        }
    }

    pub(super) fn ifft_gen_pack_interior(
        input: crate::aom_dsp::variance::Plane2D<'_, f32>,
        output: &mut [f32],
        n: usize,
    ) {
        let half = n / 2;
        for y in 0..n {
            let row = input.row(y);
            for x in 1..half {
                output[y * n + (x + 1)] = row[2 * x];
            }
            for x in 1..half {
                output[y * n + (x + half)] = row[2 * x + 1];
            }
        }
    }

    pub(super) fn ifft_gen_combine_halves(temp: &[f32], output: &mut [f32], n: usize) {
        let half = n / 2;
        for x in 0..n {
            output[x] = temp[x * n];
            output[half * n + x] = temp[x * n + 1];
        }
        for y in 1..half {
            for x in 0..half + 1 {
                output[x + y * n] = temp[y + 1 + x * n]
                    + if x > 0 && x < half {
                        temp[y + half + (x + half) * n]
                    } else {
                        0.0f32
                    };
            }
            for x in half + 1..n {
                output[x + y * n] = temp[y + 1 + (n - x) * n] - temp[y + half + (n - x + half) * n];
            }
            for x in 0..half + 1 {
                output[x + (y + half) * n] = temp[y + half + x * n]
                    - if x > 0 && x < half {
                        temp[y + 1 + (x + half) * n]
                    } else {
                        0.0f32
                    };
            }
            for x in half + 1..n {
                output[x + (y + half) * n] =
                    temp[y + 1 + (n - x + half) * n] + temp[y + half + (n - x) * n];
            }
        }
    }
    #[inline]
    pub(super) fn for_step(start: i32, end: i32, step: i32, mut f: impl FnMut(isize)) {
        for x in (start..end).step_by(step as usize) {
            f(x as isize);
        }
    }
}

use ::core::slice::{from_raw_parts as sl, from_raw_parts_mut as slm};

// SAFETY: caller guarantees `input` is readable at `0..N` stepped by `stride`
// and `output` is writable at `0..N` stepped by `stride`. In-place aliasing
// (`input == output`) is supported because all inputs are read before writes.
#[inline(always)]
unsafe fn run_fft1d<const N: usize, K: core::FftKernel<N>>(i: *const f32, o: *mut f32, s: i32) {
    let out = K::fft1d(::core::array::from_fn(|k| {
        *i.offset(k as isize * s as isize)
    }));
    out.iter()
        .enumerate()
        .for_each(|(k, &v)| *o.offset(k as isize * s as isize) = v);
}

// SAFETY: caller guarantees `input` points to `N * N` readable `f32` values,
// `temp` points to `N * N` writable (possibly uninitialized) `f32` values, and
// `output` points to `2 * N * N` writable (possibly uninitialized) `f32`
// values, with `temp` and `output` not aliasing each other.
#[inline(always)]
unsafe fn run_fft_2d<const N: usize, const N2: usize, K: core::FftKernel<N>>(
    i: *const f32,
    t: *mut f32,
    o: *mut f32,
) {
    let (mid, tmp) = core::fft_2d_compute::<N, N2, K>(sl(i, N2));
    core::finish_fft_2d::<N, N2>(&mid, &tmp, slm(t.cast(), N2), slm(o.cast(), 2 * N2));
}

// SAFETY: caller guarantees `input` has readable complex entries for
// `y in 0..N, x in 0..=N/2` at row stride `2 * N`, `temp` has `N * N` writable
// (possibly uninitialized) `f32` values, and `output` has `N * N` writable
// (possibly uninitialized) `f32` values, with `temp` and `output` disjoint.
#[inline(always)]
unsafe fn run_ifft_2d<const N: usize, const N2: usize, K: core::FftKernel<N>>(
    i: *const f32,
    _t: *mut f32,
    o: *mut f32,
) {
    let pl = Plane2D::from_raw(i, (2 * N) as isize, 2 * (N / 2 + 1), N);
    let t = core::ifft_2d_stage1::<N, N2, K>(pl);
    core::ifft_stage2_and_3::<N, K>(&t, slm(o.cast(), N2));
}

// SAFETY: caller guarantees `input`, `temp`, and `output` satisfy the sizes
// required by `n` and the provided callback pointers `tform`, `transpose`, and
// `unpack`, and `vec_size > 0` divides `n`.
pub unsafe extern "C-unwind" fn aom_fft_2d_gen(
    inp: *const f32,
    tmp: *mut f32,
    out: *mut f32,
    n: i32,
    tform: aom_fft_1d_func_t,
    transpose: aom_fft_transpose_func_t,
    unpack: aom_fft_unpack_func_t,
    vs: i32,
) {
    let (tf, tr, un) = (tform.unwrap(), transpose.unwrap(), unpack.unwrap());
    core::for_step(0, n, vs, |x| tf(inp.offset(x), out.offset(x), n));
    tr(out, tmp, n);
    core::for_step(0, n, vs, |x| tf(tmp.offset(x), out.offset(x), n));
    tr(out, tmp, n);
    un(tmp, out, n);
}

// SAFETY: caller guarantees `input` and `output` are valid at offsets
// `0..2` scaled by `stride`.
pub unsafe extern "C-unwind" fn aom_fft1d_2_float(
    input: *const f32,
    output: *mut f32,
    stride: i32,
) {
    run_fft1d::<2, core::Fft2>(input, output, stride);
}

// SAFETY: caller guarantees `input` and `output` are valid at offsets
// `0..4` scaled by `stride`.
pub unsafe extern "C-unwind" fn aom_fft1d_4_float(
    input: *const f32,
    output: *mut f32,
    stride: i32,
) {
    run_fft1d::<4, core::Fft4>(input, output, stride);
}

// SAFETY: caller guarantees `input` and `output` are valid at offsets
// `0..8` scaled by `stride`.
pub unsafe extern "C-unwind" fn aom_fft1d_8_float(
    input: *const f32,
    output: *mut f32,
    stride: i32,
) {
    run_fft1d::<8, core::Fft8>(input, output, stride);
}

// SAFETY: caller guarantees `input` and `output` are valid at offsets
// `0..16` scaled by `stride`.
pub unsafe extern "C-unwind" fn aom_fft1d_16_float(
    input: *const f32,
    output: *mut f32,
    stride: i32,
) {
    run_fft1d::<16, core::Fft16>(input, output, stride);
}

// SAFETY: caller guarantees `input` and `output` are valid at offsets
// `0..32` scaled by `stride`.
pub unsafe extern "C-unwind" fn aom_fft1d_32_float(
    input: *const f32,
    output: *mut f32,
    stride: i32,
) {
    run_fft1d::<32, core::Fft32>(input, output, stride);
}

// SAFETY: caller guarantees `input` has 4 readable floats, `temp` has 4
// writable floats, and `output` has 8 writable floats disjoint from `temp`.
pub unsafe extern "C-unwind" fn aom_fft2x2_float_c(
    input: *const f32,
    temp: *mut f32,
    output: *mut f32,
) {
    run_fft_2d::<2, 4, core::Fft2>(input, temp, output);
}

// SAFETY: caller guarantees `input` has 16 readable floats, `temp` has 16
// writable floats, and `output` has 32 writable floats disjoint from `temp`.
pub unsafe extern "C-unwind" fn aom_fft4x4_float_c(
    input: *const f32,
    temp: *mut f32,
    output: *mut f32,
) {
    run_fft_2d::<4, 16, core::Fft4>(input, temp, output);
}

// SAFETY: caller guarantees `input` has 64 readable floats, `temp` has 64
// writable floats, and `output` has 128 writable floats disjoint from `temp`.
pub unsafe extern "C-unwind" fn aom_fft8x8_float_c(
    input: *const f32,
    temp: *mut f32,
    output: *mut f32,
) {
    run_fft_2d::<8, 64, core::Fft8>(input, temp, output);
}

// SAFETY: caller guarantees `input` has 256 readable floats, `temp` has 256
// writable floats, and `output` has 512 writable floats disjoint from `temp`.
pub unsafe extern "C-unwind" fn aom_fft16x16_float_c(
    input: *const f32,
    temp: *mut f32,
    output: *mut f32,
) {
    run_fft_2d::<16, 256, core::Fft16>(input, temp, output);
}

// SAFETY: caller guarantees `input` has 1024 readable floats, `temp` has 1024
// writable floats, and `output` has 2048 writable floats disjoint from `temp`.
pub unsafe extern "C-unwind" fn aom_fft32x32_float_c(
    input: *const f32,
    temp: *mut f32,
    output: *mut f32,
) {
    run_fft_2d::<32, 1024, core::Fft32>(input, temp, output);
}

// SAFETY: caller guarantees `input` holds initialized edge entries for
// `y in 0..=n/2, x in 0..=n/2` (`n + 2` floats per row at stride `2 * n`) and
// interior entries for `y in 0..n, x in 1..n/2` (`n` floats per row at stride
// `2 * n`), `temp` and `output` are disjoint `n * n`-float writable buffers
// satisfying `fft_single`, `fft_multi`, `ifft_multi`, and `transpose`, with
// `vec_size > 0`.
pub unsafe extern "C-unwind" fn aom_ifft_2d_gen(
    inp: *const f32,
    tmp: *mut f32,
    out: *mut f32,
    n: i32,
    fs: aom_fft_1d_func_t,
    fm: aom_fft_1d_func_t,
    im: aom_fft_1d_func_t,
    tr: aom_fft_transpose_func_t,
    vs: i32,
) {
    let (fs, fm, im, tr) = (fs.unwrap(), fm.unwrap(), im.unwrap(), tr.unwrap());
    let (nu, n2) = (n as usize, (n as usize) * (n as usize));
    let edges = Plane2D::from_raw(inp, (2 * nu) as isize, nu + 2, nu / 2 + 1);
    let interior = Plane2D::from_raw(inp, (2 * nu) as isize, nu, nu);
    core::ifft_gen_pack_dc_nyquist(edges, slm(out, n2), nu);
    core::for_step(0, 2, vs, |i| im(out.offset(i), tmp.offset(i), n));
    core::ifft_gen_pack_interior(interior, slm(out, n2), nu);
    core::for_step(2, vs, 1, |y| fs(out.offset(y), tmp.offset(y), n));
    core::for_step(vs.max(2), n, vs, |y| fm(out.offset(y), tmp.offset(y), n));
    core::ifft_gen_combine_halves(sl(tmp, n2), slm(out, n2), nu);
    core::for_step(0, n, vs, |y| im(out.offset(y), tmp.offset(y), n));
    tr(tmp, out, n);
}

// SAFETY: caller guarantees `input` holds the half-spectrum for 2x2 (row stride 4),
// and `temp` and `output` are disjoint 4-float writable buffers.
pub unsafe extern "C-unwind" fn aom_ifft2x2_float_c(
    input: *const f32,
    temp: *mut f32,
    output: *mut f32,
) {
    run_ifft_2d::<2, 4, core::Fft2>(input, temp, output);
}

// SAFETY: caller guarantees `input` holds the half-spectrum for 4x4 (row stride 8),
// and `temp` and `output` are disjoint 16-float writable buffers.
pub unsafe extern "C-unwind" fn aom_ifft4x4_float_c(
    input: *const f32,
    temp: *mut f32,
    output: *mut f32,
) {
    run_ifft_2d::<4, 16, core::Fft4>(input, temp, output);
}

// SAFETY: caller guarantees `input` holds the half-spectrum for 8x8 (row stride 16),
// and `temp` and `output` are disjoint 64-float writable buffers.
pub unsafe extern "C-unwind" fn aom_ifft8x8_float_c(
    input: *const f32,
    temp: *mut f32,
    output: *mut f32,
) {
    run_ifft_2d::<8, 64, core::Fft8>(input, temp, output);
}

// SAFETY: caller guarantees `input` holds the half-spectrum for 16x16 (row stride 32),
// and `temp` and `output` are disjoint 256-float writable buffers.
pub unsafe extern "C-unwind" fn aom_ifft16x16_float_c(
    input: *const f32,
    temp: *mut f32,
    output: *mut f32,
) {
    run_ifft_2d::<16, 256, core::Fft16>(input, temp, output);
}

// SAFETY: caller guarantees `input` holds the half-spectrum for 32x32 (row stride 64),
// and `temp` and `output` are disjoint 1024-float writable buffers.
pub unsafe extern "C-unwind" fn aom_ifft32x32_float_c(
    input: *const f32,
    temp: *mut f32,
    output: *mut f32,
) {
    run_ifft_2d::<32, 1024, core::Fft32>(input, temp, output);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check_roundtrip(
        n: usize,
        fwd: unsafe extern "C-unwind" fn(*const f32, *mut f32, *mut f32),
        inv: unsafe extern "C-unwind" fn(*const f32, *mut f32, *mut f32),
    ) {
        let n2 = n * n;
        let mut input = vec![0.0f32; n2];
        for i in 0..n2 {
            input[i] = ((i * 37 + 11) % 97) as f32 * 0.125 - 5.0;
        }
        // Leave `temp`, `freq`, and `recon` uninitialized to exercise Miri
        // `-Zmiri-recursive-validation` on uninit output & half-spectrum slots.
        let mut temp = vec![MaybeUninit::<f32>::uninit(); 2 * n2];
        let mut freq = vec![MaybeUninit::<f32>::uninit(); 2 * n2];
        let mut recon = vec![MaybeUninit::<f32>::uninit(); n2];
        // SAFETY: buffers match the sizes required by `n`.
        unsafe {
            fwd(
                input.as_ptr(),
                temp.as_mut_ptr().cast::<f32>(),
                freq.as_mut_ptr().cast::<f32>(),
            );
            inv(
                freq.as_ptr().cast::<f32>(),
                temp.as_mut_ptr().cast::<f32>(),
                recon.as_mut_ptr().cast::<f32>(),
            );
        }
        let scale = n2 as f32;
        for i in 0..n2 {
            // SAFETY: `inv` wrote all `n2` elements of `recon`.
            let got = unsafe { recon[i].assume_init() } / scale;
            assert!(
                (got - input[i]).abs() < 1e-3,
                "n={n} idx={i}: expected {}, got {got}",
                input[i]
            );
        }
    }

    #[test]
    fn fft_2d_roundtrips_all_sizes_with_uninit_scratch() {
        check_roundtrip(2, aom_fft2x2_float_c, aom_ifft2x2_float_c);
        check_roundtrip(4, aom_fft4x4_float_c, aom_ifft4x4_float_c);
        check_roundtrip(8, aom_fft8x8_float_c, aom_ifft8x8_float_c);
        check_roundtrip(16, aom_fft16x16_float_c, aom_ifft16x16_float_c);
        check_roundtrip(32, aom_fft32x32_float_c, aom_ifft32x32_float_c);
    }

    #[test]
    fn fft_2d_in_place_matches_out_of_place() {
        let mut input = [0.0f32; 64];
        for (i, v) in input.iter_mut().enumerate() {
            *v = ((i * 19 + 5) % 41) as f32 - 20.0;
        }
        let mut temp = [0.0f32; 128];
        let mut freq_ref = [0.0f32; 128];
        let mut freq_inplace = [0.0f32; 128];
        freq_inplace[..64].copy_from_slice(&input);
        // SAFETY: valid 8x8 buffers; derive single mutable pointer for in-place call.
        unsafe {
            aom_fft8x8_float_c(input.as_ptr(), temp.as_mut_ptr(), freq_ref.as_mut_ptr());
            let ptr = freq_inplace.as_mut_ptr();
            aom_fft8x8_float_c(ptr, temp.as_mut_ptr(), ptr);
            assert_eq!(freq_ref, freq_inplace);

            let mut recon_ref = [0.0f32; 64];
            aom_ifft8x8_float_c(freq_ref.as_ptr(), temp.as_mut_ptr(), recon_ref.as_mut_ptr());
            let ptr = freq_inplace.as_mut_ptr();
            aom_ifft8x8_float_c(ptr, temp.as_mut_ptr(), ptr);
            assert_eq!(recon_ref, freq_inplace[..64]);
        }
    }

    #[test]
    fn fft1d_inplace_matches_out_of_place() {
        let mut inp = [1.0f32, -2.5, 3.25, 0.5, -1.0, 4.0, 2.0, -0.75];
        let mut out_sep = [0.0f32; 8];
        // SAFETY: valid 8-element arrays with stride 1; derive single mutable pointer
        // for the in-place call so Stacked Borrows provenance stays valid.
        unsafe {
            aom_fft1d_8_float(inp.as_ptr(), out_sep.as_mut_ptr(), 1);
            let ptr = inp.as_mut_ptr();
            aom_fft1d_8_float(ptr, ptr, 1);
        }
        assert_eq!(inp, out_sep);
    }

    #[test]
    fn ifft_2d_gen_n4_exact_28_float_input_matches_ifft4x4() {
        unsafe extern "C-unwind" fn ifft1d_4_cb(i: *const f32, o: *mut f32, s: i32) {
            let inp = ::core::array::from_fn(|k| *i.offset(k as isize * s as isize));
            let out = core::ifft1d_4(inp);
            for (k, &v) in out.iter().enumerate() {
                *o.offset(k as isize * s as isize) = v;
            }
        }
        unsafe extern "C-unwind" fn transpose_cb(i: *const f32, o: *mut f32, n: i32) {
            let nu = n as usize;
            for y in 0..nu {
                for x in 0..nu {
                    *o.add(x * nu + y) = *i.add(y * nu + x);
                }
            }
        }

        let mut src = [0.0f32; 16];
        for (i, v) in src.iter_mut().enumerate() {
            *v = ((i * 23 + 7) % 31) as f32 * 0.5 - 7.5;
        }
        let mut temp_ref = [0.0f32; 16];
        let mut freq = [0.0f32; 32];
        let mut expected = [0.0f32; 16];
        // SAFETY: valid 4x4 forward/inverse FFT buffers.
        unsafe {
            aom_fft4x4_float_c(src.as_ptr(), temp_ref.as_mut_ptr(), freq.as_mut_ptr());
            aom_ifft4x4_float_c(freq.as_ptr(), temp_ref.as_mut_ptr(), expected.as_mut_ptr());
        }

        // Allocate strictly 28 floats (highest index read by C at n=4 is 27:
        // edges `0..=2` x `0..6` -> max 21, interior `0..4` x `0..4` -> max 27).
        let tight: Vec<f32> = freq[..28].to_vec();
        let mut temp = [0.0f32; 16];
        let mut out = [0.0f32; 16];
        // SAFETY: `tight` covers all 28 floats read at `n = 4`; `temp` and `out`
        // are disjoint 16-float buffers.
        unsafe {
            aom_ifft_2d_gen(
                tight.as_ptr(),
                temp.as_mut_ptr(),
                out.as_mut_ptr(),
                4,
                Some(aom_fft1d_4_float),
                Some(aom_fft1d_4_float),
                Some(ifft1d_4_cb),
                Some(transpose_cb),
                1,
            );
        }
        assert_eq!(out, expected);
        for (i, (&got, &orig)) in out.iter().zip(&src).enumerate() {
            assert!(
                (got / 16.0 - orig).abs() < 1e-3,
                "idx={i}: expected {orig}, got {}",
                got / 16.0
            );
        }
    }
}
