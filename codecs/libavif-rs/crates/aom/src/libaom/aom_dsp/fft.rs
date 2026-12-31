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

use ::core::mem::MaybeUninit;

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

    /// Computes 1D column FFTs on `input` (N x N) and writes the transposed
    /// result directly as contiguous rows into `dst` (N x N), fusing the
    /// column transform and matrix transpose with zero intermediate copies.
    #[inline(always)]
    pub(super) fn fft_cols_transposed<const N: usize, K: FftKernel<N>>(
        input: &[f32],
        dst: &mut [MaybeUninit<f32>],
    ) {
        for x in 0..N {
            let col = ::core::array::from_fn(|k| input[k * N + x]);
            let out = K::fft1d(col);
            let dst_row = &mut dst[x * N..x * N + N];
            for k in 0..N {
                dst_row[k].write(out[k]);
            }
        }
    }

    /// Stage 1 of 2D inverse real FFT: reads only the initialized half-spectrum
    /// rows (`x in 0..=N/2`), transforms each column directly into `temp` (N x N).
    #[inline(always)]
    pub(super) fn ifft_stage1<const N: usize, K: FftKernel<N>>(
        input_rows: &[&[f32]; N],
        temp: &mut [MaybeUninit<f32>],
    ) {
        let half = N / 2;

        // Column 0 (DC real/imag along y).
        let col0 = ::core::array::from_fn(|y| {
            if y <= half {
                input_rows[y][0]
            } else {
                input_rows[y - half][1]
            }
        });
        let res0 = K::ifft1d(col0);
        for k in 0..N {
            temp[k * N].write(res0[k]);
        }

        // Column 1 (Nyquist real/imag along y).
        let col1 = ::core::array::from_fn(|y| {
            if y <= half {
                input_rows[y][2 * half]
            } else {
                input_rows[y - half][2 * half + 1]
            }
        });
        let res1 = K::ifft1d(col1);
        for k in 0..N {
            temp[k * N + 1].write(res1[k]);
        }

        // Columns 2..N (interior frequency real and imag parts).
        for x in 1..half {
            let col_re = ::core::array::from_fn(|y| input_rows[y][2 * x]);
            let res_re = K::fft1d(col_re);
            let dst_col = x + 1;
            for k in 0..N {
                temp[k * N + dst_col].write(res_re[k]);
            }

            let col_im = ::core::array::from_fn(|y| input_rows[y][2 * x + 1]);
            let res_im = K::fft1d(col_im);
            let dst_col_im = x + half;
            for k in 0..N {
                temp[k * N + dst_col_im].write(res_im[k]);
            }
        }
    }

    /// Fused Stage 2 + Stage 3 of 2D inverse real FFT: combines `temp` in
    /// transposed order into each `N`-element column vector, applies `K::ifft1d`,
    /// and writes the final transposed rows directly into `output` (N x N) with
    /// no extra pass or scratch copy.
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

    #[inline(always)]
    pub(super) fn ranges_overlap(
        a_start: usize,
        a_len: usize,
        b_start: usize,
        b_len: usize,
    ) -> bool {
        let a_end = a_start.saturating_add(a_len);
        let b_end = b_start.saturating_add(b_len);
        a_start < b_end && b_start < a_end
    }
}

// SAFETY: caller guarantees `input` is readable at `0..N` stepped by `stride`
// and `output` is writable at `0..N` stepped by `stride`. In-place aliasing
// (`input == output`) is supported because all inputs are read before writes.
#[inline(always)]
unsafe fn run_fft1d<const N: usize, K: core::FftKernel<N>>(
    input: *const f32,
    output: *mut f32,
    stride: i32,
) {
    let inp = ::core::array::from_fn(|k| *input.offset((k as i32 * stride) as isize));
    let out = K::fft1d(inp);
    for (k, &val) in out.iter().enumerate() {
        *output.offset((k as i32 * stride) as isize) = val;
    }
}

// SAFETY: caller guarantees `input` points to `N * N` readable `f32` values,
// `temp` points to `N * N` writable (possibly uninitialized) `f32` values, and
// `output` points to `2 * N * N` writable (possibly uninitialized) `f32`
// values, with `temp` and `output` not aliasing each other.
#[inline(always)]
unsafe fn run_fft_2d<const N: usize, const N2: usize, K: core::FftKernel<N>>(
    input: *const f32,
    temp: *mut f32,
    output: *mut f32,
) {
    let f32_sz = ::core::mem::size_of::<f32>();
    let in_addr = input.addr();
    let aliases_scratch =
        core::ranges_overlap(in_addr, N2 * f32_sz, output.addr(), 2 * N2 * f32_sz)
            || core::ranges_overlap(in_addr, N2 * f32_sz, temp.addr(), N2 * f32_sz);

    // Pass 1+2 (fused column FFT + transpose): `input` -> `output[..N2]`.
    // When `input` aliases `output` or `temp`, copy `input` BEFORE forming any
    // `&mut` slice over `output` or `temp` so Stacked/Tree Borrows stay valid.
    if aliases_scratch {
        let mut in_copy = [MaybeUninit::<f32>::uninit(); N2];
        ::core::ptr::copy_nonoverlapping(input, in_copy.as_mut_ptr().cast::<f32>(), N2);
        let in_ref = ::core::slice::from_raw_parts(in_copy.as_ptr().cast::<f32>(), N2);
        let out_first = ::core::slice::from_raw_parts_mut(output.cast::<MaybeUninit<f32>>(), N2);
        core::fft_cols_transposed::<N, K>(in_ref, out_first);
    } else {
        let in_ref = ::core::slice::from_raw_parts(input, N2);
        let out_first = ::core::slice::from_raw_parts_mut(output.cast::<MaybeUninit<f32>>(), N2);
        core::fft_cols_transposed::<N, K>(in_ref, out_first);
    }

    // Pass 3+4 (fused column FFT + transpose): `output[..N2]` (now initialized) -> `temp[..N2]`.
    {
        let out_first_half = ::core::slice::from_raw_parts(output as *const f32, N2);
        let temp_uninit = ::core::slice::from_raw_parts_mut(temp.cast::<MaybeUninit<f32>>(), N2);
        core::fft_cols_transposed::<N, K>(out_first_half, temp_uninit);
    }

    // Pass 5: unpack `temp[..N2]` (now initialized) -> `output[..2 * N2]`.
    {
        let temp_init = ::core::slice::from_raw_parts(temp as *const f32, N2);
        let out_uninit =
            ::core::slice::from_raw_parts_mut(output.cast::<MaybeUninit<f32>>(), 2 * N2);
        core::unpack_2d_output(temp_init, out_uninit, N);
    }
}

// SAFETY: caller guarantees `input` has readable complex entries for
// `y in 0..N, x in 0..=N/2` at row stride `2 * N`, `temp` has `N * N` writable
// (possibly uninitialized) `f32` values, and `output` has `N * N` writable
// (possibly uninitialized) `f32` values, with `temp` and `output` disjoint.
#[inline(always)]
unsafe fn run_ifft_2d<
    const N: usize,
    const N2: usize,
    const HALF_LEN: usize,
    K: core::FftKernel<N>,
>(
    input: *const f32,
    temp: *mut f32,
    output: *mut f32,
) {
    let f32_sz = ::core::mem::size_of::<f32>();
    let row_elems = 2 * (N / 2 + 1);
    let in_addr = input.addr();
    let aliases_scratch =
        core::ranges_overlap(in_addr, 2 * N2 * f32_sz, output.addr(), N2 * f32_sz)
            || core::ranges_overlap(in_addr, 2 * N2 * f32_sz, temp.addr(), N2 * f32_sz);

    // Stage 1: transform half-spectrum columns directly into `temp[..N2]`.
    // When `input` aliases `output` or `temp`, copy the active half-spectrum
    // BEFORE forming any `&mut` slice over `temp`.
    if aliases_scratch {
        let mut half_buf = [MaybeUninit::<f32>::uninit(); HALF_LEN];
        let half_ptr = half_buf.as_mut_ptr().cast::<f32>();
        for y in 0..N {
            ::core::ptr::copy_nonoverlapping(
                input.add(2 * y * N),
                half_ptr.add(y * row_elems),
                row_elems,
            );
        }
        let rows: [&[f32]; N] = ::core::array::from_fn(|y| {
            ::core::slice::from_raw_parts(half_ptr.add(y * row_elems) as *const f32, row_elems)
        });
        let temp_uninit = ::core::slice::from_raw_parts_mut(temp.cast::<MaybeUninit<f32>>(), N2);
        core::ifft_stage1::<N, K>(&rows, temp_uninit);
    } else {
        let rows: [&[f32]; N] = ::core::array::from_fn(|y| {
            ::core::slice::from_raw_parts(input.add(2 * y * N), row_elems)
        });
        let temp_uninit = ::core::slice::from_raw_parts_mut(temp.cast::<MaybeUninit<f32>>(), N2);
        core::ifft_stage1::<N, K>(&rows, temp_uninit);
    }

    // Fused Stage 2+3: combine `temp[..N2]` (now initialized), apply 1D IFFT,
    // and write final transposed rows directly into `output[..N2]`.
    {
        let temp_init = ::core::slice::from_raw_parts(temp as *const f32, N2);
        let out_uninit = ::core::slice::from_raw_parts_mut(output.cast::<MaybeUninit<f32>>(), N2);
        core::ifft_stage2_and_3::<N, K>(temp_init, out_uninit);
    }
}

// SAFETY: caller guarantees `input`, `temp`, and `output` satisfy the sizes
// required by `n` and the provided callback pointers `tform`, `transpose`, and
// `unpack`, and `vec_size > 0` divides `n`.
pub unsafe extern "C-unwind" fn aom_fft_2d_gen(
    input: *const f32,
    temp: *mut f32,
    output: *mut f32,
    n: i32,
    tform: aom_fft_1d_func_t,
    transpose: aom_fft_transpose_func_t,
    unpack: aom_fft_unpack_func_t,
    vec_size: i32,
) {
    let tform_fn = tform.expect("non-null function pointer");
    let transpose_fn = transpose.expect("non-null function pointer");
    let unpack_fn = unpack.expect("non-null function pointer");
    let mut x = 0i32;
    while x < n {
        tform_fn(input.offset(x as isize), output.offset(x as isize), n);
        x += vec_size;
    }
    transpose_fn(output, temp, n);
    let mut x_0 = 0i32;
    while x_0 < n {
        tform_fn(temp.offset(x_0 as isize), output.offset(x_0 as isize), n);
        x_0 += vec_size;
    }
    transpose_fn(output, temp, n);
    unpack_fn(temp, output, n);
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

// SAFETY: caller guarantees `input`, `temp`, and `output` satisfy the sizes
// required by `n` and the provided callback pointers `fft_single`, `fft_multi`,
// `ifft_multi`, and `transpose`, with `vec_size > 0`.
pub unsafe extern "C-unwind" fn aom_ifft_2d_gen(
    input: *const f32,
    temp: *mut f32,
    output: *mut f32,
    n: i32,
    fft_single: aom_fft_1d_func_t,
    fft_multi: aom_fft_1d_func_t,
    ifft_multi: aom_fft_1d_func_t,
    transpose: aom_fft_transpose_func_t,
    vec_size: i32,
) {
    let fft_single_fn = fft_single.expect("non-null function pointer");
    let fft_multi_fn = fft_multi.expect("non-null function pointer");
    let ifft_multi_fn = ifft_multi.expect("non-null function pointer");
    let transpose_fn = transpose.expect("non-null function pointer");

    let half = n / 2;
    for y in 0..half + 1 {
        *output.offset((y * n) as isize) = *input.offset((2 * y * n) as isize);
        *output.offset((y * n + 1) as isize) = *input.offset((2 * (y * n + half)) as isize);
    }
    for y in half + 1..n {
        *output.offset((y * n) as isize) = *input.offset((2 * (y - half) * n + 1) as isize);
        *output.offset((y * n + 1) as isize) =
            *input.offset((2 * ((y - half) * n + half) + 1) as isize);
    }
    let mut i = 0i32;
    while i < 2 {
        ifft_multi_fn(output.offset(i as isize), temp.offset(i as isize), n);
        i += vec_size;
    }
    for y in 0..n {
        for x in 1..half {
            *output.offset((y * n + (x + 1)) as isize) = *input.offset((2 * (y * n + x)) as isize);
        }
        for x in 1..half {
            *output.offset((y * n + (x + half)) as isize) =
                *input.offset((2 * (y * n + x) + 1) as isize);
        }
    }
    for y in 2..vec_size {
        fft_single_fn(output.offset(y as isize), temp.offset(y as isize), n);
    }
    let mut y = if 2 > vec_size { 2 } else { vec_size };
    while y < n {
        fft_multi_fn(output.offset(y as isize), temp.offset(y as isize), n);
        y += vec_size;
    }
    for x in 0..n {
        *output.offset(x as isize) = *temp.offset((x * n) as isize);
        *output.offset((half * n + x) as isize) = *temp.offset((x * n + 1) as isize);
    }
    for y in 1..half {
        for x in 0..half + 1 {
            *output.offset((x + y * n) as isize) = *temp.offset((y + 1 + x * n) as isize)
                + if x > 0 && x < half {
                    *temp.offset((y + half + (x + half) * n) as isize)
                } else {
                    0.0f32
                };
        }
        for x in half + 1..n {
            *output.offset((x + y * n) as isize) = *temp.offset((y + 1 + (n - x) * n) as isize)
                - *temp.offset((y + half + (n - x + half) * n) as isize);
        }
        for x in 0..half + 1 {
            *output.offset((x + (y + half) * n) as isize) = *temp
                .offset((y + half + x * n) as isize)
                - if x > 0 && x < half {
                    *temp.offset((y + 1 + (x + half) * n) as isize)
                } else {
                    0.0f32
                };
        }
        for x in half + 1..n {
            *output.offset((x + (y + half) * n) as isize) = *temp
                .offset((y + 1 + (n - x + half) * n) as isize)
                + *temp.offset((y + half + (n - x) * n) as isize);
        }
    }
    let mut y = 0i32;
    while y < n {
        ifft_multi_fn(output.offset(y as isize), temp.offset(y as isize), n);
        y += vec_size;
    }
    transpose_fn(temp, output, n);
}

// SAFETY: caller guarantees `input` holds the half-spectrum for 2x2 (row stride 4),
// and `temp` and `output` are disjoint 4-float writable buffers.
pub unsafe extern "C-unwind" fn aom_ifft2x2_float_c(
    input: *const f32,
    temp: *mut f32,
    output: *mut f32,
) {
    run_ifft_2d::<2, 4, 8, core::Fft2>(input, temp, output);
}

// SAFETY: caller guarantees `input` holds the half-spectrum for 4x4 (row stride 8),
// and `temp` and `output` are disjoint 16-float writable buffers.
pub unsafe extern "C-unwind" fn aom_ifft4x4_float_c(
    input: *const f32,
    temp: *mut f32,
    output: *mut f32,
) {
    run_ifft_2d::<4, 16, 24, core::Fft4>(input, temp, output);
}

// SAFETY: caller guarantees `input` holds the half-spectrum for 8x8 (row stride 16),
// and `temp` and `output` are disjoint 64-float writable buffers.
pub unsafe extern "C-unwind" fn aom_ifft8x8_float_c(
    input: *const f32,
    temp: *mut f32,
    output: *mut f32,
) {
    run_ifft_2d::<8, 64, 80, core::Fft8>(input, temp, output);
}

// SAFETY: caller guarantees `input` holds the half-spectrum for 16x16 (row stride 32),
// and `temp` and `output` are disjoint 256-float writable buffers.
pub unsafe extern "C-unwind" fn aom_ifft16x16_float_c(
    input: *const f32,
    temp: *mut f32,
    output: *mut f32,
) {
    run_ifft_2d::<16, 256, 288, core::Fft16>(input, temp, output);
}

// SAFETY: caller guarantees `input` holds the half-spectrum for 32x32 (row stride 64),
// and `temp` and `output` are disjoint 1024-float writable buffers.
pub unsafe extern "C-unwind" fn aom_ifft32x32_float_c(
    input: *const f32,
    temp: *mut f32,
    output: *mut f32,
) {
    run_ifft_2d::<32, 1024, 1088, core::Fft32>(input, temp, output);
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
}
