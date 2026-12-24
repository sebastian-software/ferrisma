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

use crate::types::*;

#[inline]
unsafe extern "C-unwind" fn simple_transpose(A: *const f32, B: *mut f32, n: i32) {
    let mut y: i32 = 0;
    while y < n {
        let mut x: i32 = 0;
        while x < n {
            *B.offset((y * n + x) as isize) = *A.offset((x * n + y) as isize);
            x += 1;
        }
        y += 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn unpack_2d_output(col_fft: *const f32, output: *mut f32, n: i32) {
    let mut y: i32 = 0;
    while y <= n / 2 {
        let y2: i32 = y + n / 2;
        let y_extra: i32 = (y2 > n / 2 && y2 < n) as i32;
        let mut x: i32 = 0;
        while x <= n / 2 {
            let x2: i32 = x + n / 2;
            let x_extra: i32 = (x2 > n / 2 && x2 < n) as i32;
            *output.offset((2 * (y * n + x)) as isize) = *col_fft.offset((y * n + x) as isize)
                - (if x_extra != 0 && y_extra != 0 {
                    *col_fft.offset((y2 * n + x2) as isize)
                } else {
                    0 as f32
                });
            *output.offset((2 * (y * n + x) + 1) as isize) = (if y_extra != 0 {
                *col_fft.offset((y2 * n + x) as isize)
            } else {
                0 as f32
            }) + (if x_extra != 0 {
                *col_fft.offset((y * n + x2) as isize)
            } else {
                0 as f32
            });
            if y_extra != 0 {
                *output.offset((2 * ((n - y) * n + x)) as isize) = *col_fft
                    .offset((y * n + x) as isize)
                    + (if x_extra != 0 && y_extra != 0 {
                        *col_fft.offset((y2 * n + x2) as isize)
                    } else {
                        0 as f32
                    });
                *output.offset((2 * ((n - y) * n + x) + 1) as isize) = -(if y_extra != 0 {
                    *col_fft.offset((y2 * n + x) as isize)
                } else {
                    0 as f32
                }) + (if x_extra != 0 {
                    *col_fft.offset((y * n + x2) as isize)
                } else {
                    0 as f32
                });
            }
            x += 1;
        }
        y += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_fft_2d_gen")]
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
    let mut x: i32 = 0;
    while x < n {
        tform.expect("non-null function pointer")(
            input.offset(x as isize),
            output.offset(x as isize),
            n,
        );
        x += vec_size;
    }
    transpose.expect("non-null function pointer")(output, temp, n);
    let mut x_0: i32 = 0;
    while x_0 < n {
        tform.expect("non-null function pointer")(
            temp.offset(x_0 as isize),
            output.offset(x_0 as isize),
            n,
        );
        x_0 += vec_size;
    }
    transpose.expect("non-null function pointer")(output, temp, n);
    unpack.expect("non-null function pointer")(temp, output, n);
}
#[inline]
unsafe extern "C-unwind" fn store_float(output: *mut f32, input: f32) {
    *output = input;
}
#[inline]
extern "C-unwind" fn add_float(a: f32, b: f32) -> f32 {
    return a + b;
}
#[inline]
extern "C-unwind" fn sub_float(a: f32, b: f32) -> f32 {
    return a - b;
}
#[inline]
extern "C-unwind" fn mul_float(a: f32, b: f32) -> f32 {
    return a * b;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_fft1d_2_float")]
pub unsafe extern "C-unwind" fn aom_fft1d_2_float(
    input: *const f32,
    output: *mut f32,
    stride: i32,
) {
    let i0: f32 = *input.offset((0 * stride) as isize);
    let i1: f32 = *input.offset((1 * stride) as isize);
    store_float(output.offset((0 * stride) as isize), i0 + i1);
    store_float(output.offset((1 * stride) as isize), i0 - i1);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_fft1d_4_float")]
pub unsafe extern "C-unwind" fn aom_fft1d_4_float(
    input: *const f32,
    output: *mut f32,
    stride: i32,
) {
    let kWeight0: f32 = 0.0f32;
    let i0: f32 = *input.offset((0 * stride) as isize);
    let i1: f32 = *input.offset((1 * stride) as isize);
    let i2: f32 = *input.offset((2 * stride) as isize);
    let i3: f32 = *input.offset((3 * stride) as isize);
    let w0: f32 = add_float(i0, i2) as f32;
    let w1: f32 = sub_float(i0, i2) as f32;
    let w2: f32 = add_float(i1, i3) as f32;
    let w3: f32 = sub_float(i1, i3) as f32;
    store_float(output.offset((0 * stride) as isize), add_float(w0, w2));
    store_float(output.offset((1 * stride) as isize), w1);
    store_float(output.offset((2 * stride) as isize), sub_float(w0, w2));
    store_float(
        output.offset((3 * stride) as isize),
        sub_float(kWeight0, w3),
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_fft1d_8_float")]
pub unsafe extern "C-unwind" fn aom_fft1d_8_float(
    input: *const f32,
    output: *mut f32,
    stride: i32,
) {
    let kWeight0: f32 = 0.0f32;
    let kWeight2: f32 = 0.707107f32;
    let i0: f32 = *input.offset((0 * stride) as isize);
    let i1: f32 = *input.offset((1 * stride) as isize);
    let i2: f32 = *input.offset((2 * stride) as isize);
    let i3: f32 = *input.offset((3 * stride) as isize);
    let i4: f32 = *input.offset((4 * stride) as isize);
    let i5: f32 = *input.offset((5 * stride) as isize);
    let i6: f32 = *input.offset((6 * stride) as isize);
    let i7: f32 = *input.offset((7 * stride) as isize);
    let w0: f32 = add_float(i0, i4) as f32;
    let w1: f32 = sub_float(i0, i4) as f32;
    let w2: f32 = add_float(i2, i6) as f32;
    let w3: f32 = sub_float(i2, i6) as f32;
    let w4: f32 = add_float(w0, w2) as f32;
    let w5: f32 = sub_float(w0, w2) as f32;
    let w7: f32 = add_float(i1, i5) as f32;
    let w8: f32 = sub_float(i1, i5) as f32;
    let w9: f32 = add_float(i3, i7) as f32;
    let w10: f32 = sub_float(i3, i7) as f32;
    let w11: f32 = add_float(w7, w9) as f32;
    let w12: f32 = sub_float(w7, w9) as f32;
    store_float(output.offset((0 * stride) as isize), add_float(w4, w11));
    store_float(
        output.offset((1 * stride) as isize),
        add_float(w1, mul_float(kWeight2, sub_float(w8, w10))),
    );
    store_float(output.offset((2 * stride) as isize), w5);
    store_float(
        output.offset((3 * stride) as isize),
        sub_float(w1, mul_float(kWeight2, sub_float(w8, w10))),
    );
    store_float(output.offset((4 * stride) as isize), sub_float(w4, w11));
    store_float(
        output.offset((5 * stride) as isize),
        sub_float(
            sub_float(kWeight0, w3),
            mul_float(kWeight2, add_float(w10, w8)),
        ),
    );
    store_float(
        output.offset((6 * stride) as isize),
        sub_float(kWeight0, w12),
    );
    store_float(
        output.offset((7 * stride) as isize),
        sub_float(w3, mul_float(kWeight2, add_float(w10, w8))),
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_fft1d_16_float")]
pub unsafe extern "C-unwind" fn aom_fft1d_16_float(
    input: *const f32,
    output: *mut f32,
    stride: i32,
) {
    let kWeight0: f32 = 0.0f32;
    let kWeight2: f32 = 0.707107f32;
    let kWeight3: f32 = 0.92388f32;
    let kWeight4: f32 = 0.382683f32;
    let i0: f32 = *input.offset((0 * stride) as isize);
    let i1: f32 = *input.offset((1 * stride) as isize);
    let i2: f32 = *input.offset((2 * stride) as isize);
    let i3: f32 = *input.offset((3 * stride) as isize);
    let i4: f32 = *input.offset((4 * stride) as isize);
    let i5: f32 = *input.offset((5 * stride) as isize);
    let i6: f32 = *input.offset((6 * stride) as isize);
    let i7: f32 = *input.offset((7 * stride) as isize);
    let i8: f32 = *input.offset((8 * stride) as isize);
    let i9: f32 = *input.offset((9 * stride) as isize);
    let i10: f32 = *input.offset((10 * stride) as isize);
    let i11: f32 = *input.offset((11 * stride) as isize);
    let i12: f32 = *input.offset((12 * stride) as isize);
    let i13: f32 = *input.offset((13 * stride) as isize);
    let i14: f32 = *input.offset((14 * stride) as isize);
    let i15: f32 = *input.offset((15 * stride) as isize);
    let w0: f32 = add_float(i0, i8) as f32;
    let w1: f32 = sub_float(i0, i8) as f32;
    let w2: f32 = add_float(i4, i12) as f32;
    let w3: f32 = sub_float(i4, i12) as f32;
    let w4: f32 = add_float(w0, w2) as f32;
    let w5: f32 = sub_float(w0, w2) as f32;
    let w7: f32 = add_float(i2, i10) as f32;
    let w8: f32 = sub_float(i2, i10) as f32;
    let w9: f32 = add_float(i6, i14) as f32;
    let w10: f32 = sub_float(i6, i14) as f32;
    let w11: f32 = add_float(w7, w9) as f32;
    let w12: f32 = sub_float(w7, w9) as f32;
    let w14: f32 = add_float(w4, w11) as f32;
    let w15: f32 = sub_float(w4, w11) as f32;
    let w16: [f32; 2] = [
        add_float(w1, mul_float(kWeight2, sub_float(w8, w10))),
        sub_float(
            sub_float(kWeight0, w3),
            mul_float(kWeight2, add_float(w10, w8)),
        ),
    ];
    let w18: [f32; 2] = [
        sub_float(w1, mul_float(kWeight2, sub_float(w8, w10))),
        sub_float(w3, mul_float(kWeight2, add_float(w10, w8))),
    ];
    let w19: f32 = add_float(i1, i9) as f32;
    let w20: f32 = sub_float(i1, i9) as f32;
    let w21: f32 = add_float(i5, i13) as f32;
    let w22: f32 = sub_float(i5, i13) as f32;
    let w23: f32 = add_float(w19, w21) as f32;
    let w24: f32 = sub_float(w19, w21) as f32;
    let w26: f32 = add_float(i3, i11) as f32;
    let w27: f32 = sub_float(i3, i11) as f32;
    let w28: f32 = add_float(i7, i15) as f32;
    let w29: f32 = sub_float(i7, i15) as f32;
    let w30: f32 = add_float(w26, w28) as f32;
    let w31: f32 = sub_float(w26, w28) as f32;
    let w33: f32 = add_float(w23, w30) as f32;
    let w34: f32 = sub_float(w23, w30) as f32;
    let w35: [f32; 2] = [
        add_float(w20, mul_float(kWeight2, sub_float(w27, w29))),
        sub_float(
            sub_float(kWeight0, w22),
            mul_float(kWeight2, add_float(w29, w27)),
        ),
    ];
    let w37: [f32; 2] = [
        sub_float(w20, mul_float(kWeight2, sub_float(w27, w29))),
        sub_float(w22, mul_float(kWeight2, add_float(w29, w27))),
    ];
    store_float(output.offset((0 * stride) as isize), add_float(w14, w33));
    store_float(
        output.offset((1 * stride) as isize),
        add_float(
            w16[0],
            add_float(mul_float(kWeight3, w35[0]), mul_float(kWeight4, w35[1])),
        ),
    );
    store_float(
        output.offset((2 * stride) as isize),
        add_float(w5, mul_float(kWeight2, sub_float(w24, w31))),
    );
    store_float(
        output.offset((3 * stride) as isize),
        add_float(
            w18[0],
            add_float(mul_float(kWeight4, w37[0]), mul_float(kWeight3, w37[1])),
        ),
    );
    store_float(output.offset((4 * stride) as isize), w15);
    store_float(
        output.offset((5 * stride) as isize),
        add_float(
            w18[0],
            sub_float(
                sub_float(kWeight0, mul_float(kWeight4, w37[0])),
                mul_float(kWeight3, w37[1]),
            ),
        ),
    );
    store_float(
        output.offset((6 * stride) as isize),
        sub_float(w5, mul_float(kWeight2, sub_float(w24, w31))),
    );
    store_float(
        output.offset((7 * stride) as isize),
        add_float(
            w16[0],
            sub_float(
                sub_float(kWeight0, mul_float(kWeight3, w35[0])),
                mul_float(kWeight4, w35[1]),
            ),
        ),
    );
    store_float(output.offset((8 * stride) as isize), sub_float(w14, w33));
    store_float(
        output.offset((9 * stride) as isize),
        add_float(
            w16[1],
            sub_float(mul_float(kWeight3, w35[1]), mul_float(kWeight4, w35[0])),
        ),
    );
    store_float(
        output.offset((10 * stride) as isize),
        sub_float(
            sub_float(kWeight0, w12),
            mul_float(kWeight2, add_float(w31, w24)),
        ),
    );
    store_float(
        output.offset((11 * stride) as isize),
        add_float(
            w18[1],
            sub_float(mul_float(kWeight4, w37[1]), mul_float(kWeight3, w37[0])),
        ),
    );
    store_float(
        output.offset((12 * stride) as isize),
        sub_float(kWeight0, w34),
    );
    store_float(
        output.offset((13 * stride) as isize),
        sub_float(
            sub_float(kWeight0, w18[1]),
            sub_float(mul_float(kWeight3, w37[0]), mul_float(kWeight4, w37[1])),
        ),
    );
    store_float(
        output.offset((14 * stride) as isize),
        sub_float(w12, mul_float(kWeight2, add_float(w31, w24))),
    );
    store_float(
        output.offset((15 * stride) as isize),
        sub_float(
            sub_float(kWeight0, w16[1]),
            sub_float(mul_float(kWeight4, w35[0]), mul_float(kWeight3, w35[1])),
        ),
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_fft1d_32_float")]
pub unsafe extern "C-unwind" fn aom_fft1d_32_float(
    input: *const f32,
    output: *mut f32,
    stride: i32,
) {
    let kWeight0: f32 = 0.0f32;
    let kWeight2: f32 = 0.707107f32;
    let kWeight3: f32 = 0.92388f32;
    let kWeight4: f32 = 0.382683f32;
    let kWeight5: f32 = 0.980785f32;
    let kWeight6: f32 = 0.19509f32;
    let kWeight7: f32 = 0.83147f32;
    let kWeight8: f32 = 0.55557f32;
    let i0: f32 = *input.offset((0 * stride) as isize);
    let i1: f32 = *input.offset((1 * stride) as isize);
    let i2: f32 = *input.offset((2 * stride) as isize);
    let i3: f32 = *input.offset((3 * stride) as isize);
    let i4: f32 = *input.offset((4 * stride) as isize);
    let i5: f32 = *input.offset((5 * stride) as isize);
    let i6: f32 = *input.offset((6 * stride) as isize);
    let i7: f32 = *input.offset((7 * stride) as isize);
    let i8: f32 = *input.offset((8 * stride) as isize);
    let i9: f32 = *input.offset((9 * stride) as isize);
    let i10: f32 = *input.offset((10 * stride) as isize);
    let i11: f32 = *input.offset((11 * stride) as isize);
    let i12: f32 = *input.offset((12 * stride) as isize);
    let i13: f32 = *input.offset((13 * stride) as isize);
    let i14: f32 = *input.offset((14 * stride) as isize);
    let i15: f32 = *input.offset((15 * stride) as isize);
    let i16: f32 = *input.offset((16 * stride) as isize);
    let i17: f32 = *input.offset((17 * stride) as isize);
    let i18: f32 = *input.offset((18 * stride) as isize);
    let i19: f32 = *input.offset((19 * stride) as isize);
    let i20: f32 = *input.offset((20 * stride) as isize);
    let i21: f32 = *input.offset((21 * stride) as isize);
    let i22: f32 = *input.offset((22 * stride) as isize);
    let i23: f32 = *input.offset((23 * stride) as isize);
    let i24: f32 = *input.offset((24 * stride) as isize);
    let i25: f32 = *input.offset((25 * stride) as isize);
    let i26: f32 = *input.offset((26 * stride) as isize);
    let i27: f32 = *input.offset((27 * stride) as isize);
    let i28: f32 = *input.offset((28 * stride) as isize);
    let i29: f32 = *input.offset((29 * stride) as isize);
    let i30: f32 = *input.offset((30 * stride) as isize);
    let i31: f32 = *input.offset((31 * stride) as isize);
    let w0: f32 = add_float(i0, i16) as f32;
    let w1: f32 = sub_float(i0, i16) as f32;
    let w2: f32 = add_float(i8, i24) as f32;
    let w3: f32 = sub_float(i8, i24) as f32;
    let w4: f32 = add_float(w0, w2) as f32;
    let w5: f32 = sub_float(w0, w2) as f32;
    let w7: f32 = add_float(i4, i20) as f32;
    let w8: f32 = sub_float(i4, i20) as f32;
    let w9: f32 = add_float(i12, i28) as f32;
    let w10: f32 = sub_float(i12, i28) as f32;
    let w11: f32 = add_float(w7, w9) as f32;
    let w12: f32 = sub_float(w7, w9) as f32;
    let w14: f32 = add_float(w4, w11) as f32;
    let w15: f32 = sub_float(w4, w11) as f32;
    let w16: [f32; 2] = [
        add_float(w1, mul_float(kWeight2, sub_float(w8, w10))),
        sub_float(
            sub_float(kWeight0, w3),
            mul_float(kWeight2, add_float(w10, w8)),
        ),
    ];
    let w18: [f32; 2] = [
        sub_float(w1, mul_float(kWeight2, sub_float(w8, w10))),
        sub_float(w3, mul_float(kWeight2, add_float(w10, w8))),
    ];
    let w19: f32 = add_float(i2, i18) as f32;
    let w20: f32 = sub_float(i2, i18) as f32;
    let w21: f32 = add_float(i10, i26) as f32;
    let w22: f32 = sub_float(i10, i26) as f32;
    let w23: f32 = add_float(w19, w21) as f32;
    let w24: f32 = sub_float(w19, w21) as f32;
    let w26: f32 = add_float(i6, i22) as f32;
    let w27: f32 = sub_float(i6, i22) as f32;
    let w28: f32 = add_float(i14, i30) as f32;
    let w29: f32 = sub_float(i14, i30) as f32;
    let w30: f32 = add_float(w26, w28) as f32;
    let w31: f32 = sub_float(w26, w28) as f32;
    let w33: f32 = add_float(w23, w30) as f32;
    let w34: f32 = sub_float(w23, w30) as f32;
    let w35: [f32; 2] = [
        add_float(w20, mul_float(kWeight2, sub_float(w27, w29))),
        sub_float(
            sub_float(kWeight0, w22),
            mul_float(kWeight2, add_float(w29, w27)),
        ),
    ];
    let w37: [f32; 2] = [
        sub_float(w20, mul_float(kWeight2, sub_float(w27, w29))),
        sub_float(w22, mul_float(kWeight2, add_float(w29, w27))),
    ];
    let w38: f32 = add_float(w14, w33) as f32;
    let w39: f32 = sub_float(w14, w33) as f32;
    let w40: [f32; 2] = [
        add_float(
            w16[0],
            add_float(mul_float(kWeight3, w35[0]), mul_float(kWeight4, w35[1])),
        ),
        add_float(
            w16[1],
            sub_float(mul_float(kWeight3, w35[1]), mul_float(kWeight4, w35[0])),
        ),
    ];
    let w41: [f32; 2] = [
        add_float(w5, mul_float(kWeight2, sub_float(w24, w31))),
        sub_float(
            sub_float(kWeight0, w12),
            mul_float(kWeight2, add_float(w31, w24)),
        ),
    ];
    let w42: [f32; 2] = [
        add_float(
            w18[0],
            add_float(mul_float(kWeight4, w37[0]), mul_float(kWeight3, w37[1])),
        ),
        add_float(
            w18[1],
            sub_float(mul_float(kWeight4, w37[1]), mul_float(kWeight3, w37[0])),
        ),
    ];
    let w44: [f32; 2] = [
        add_float(
            w18[0],
            sub_float(
                sub_float(kWeight0, mul_float(kWeight4, w37[0])),
                mul_float(kWeight3, w37[1]),
            ),
        ),
        sub_float(
            sub_float(kWeight0, w18[1]),
            sub_float(mul_float(kWeight3, w37[0]), mul_float(kWeight4, w37[1])),
        ),
    ];
    let w45: [f32; 2] = [
        sub_float(w5, mul_float(kWeight2, sub_float(w24, w31))),
        sub_float(w12, mul_float(kWeight2, add_float(w31, w24))),
    ];
    let w46: [f32; 2] = [
        add_float(
            w16[0],
            sub_float(
                sub_float(kWeight0, mul_float(kWeight3, w35[0])),
                mul_float(kWeight4, w35[1]),
            ),
        ),
        sub_float(
            sub_float(kWeight0, w16[1]),
            sub_float(mul_float(kWeight4, w35[0]), mul_float(kWeight3, w35[1])),
        ),
    ];
    let w47: f32 = add_float(i1, i17) as f32;
    let w48: f32 = sub_float(i1, i17) as f32;
    let w49: f32 = add_float(i9, i25) as f32;
    let w50: f32 = sub_float(i9, i25) as f32;
    let w51: f32 = add_float(w47, w49) as f32;
    let w52: f32 = sub_float(w47, w49) as f32;
    let w54: f32 = add_float(i5, i21) as f32;
    let w55: f32 = sub_float(i5, i21) as f32;
    let w56: f32 = add_float(i13, i29) as f32;
    let w57: f32 = sub_float(i13, i29) as f32;
    let w58: f32 = add_float(w54, w56) as f32;
    let w59: f32 = sub_float(w54, w56) as f32;
    let w61: f32 = add_float(w51, w58) as f32;
    let w62: f32 = sub_float(w51, w58) as f32;
    let w63: [f32; 2] = [
        add_float(w48, mul_float(kWeight2, sub_float(w55, w57))),
        sub_float(
            sub_float(kWeight0, w50),
            mul_float(kWeight2, add_float(w57, w55)),
        ),
    ];
    let w65: [f32; 2] = [
        sub_float(w48, mul_float(kWeight2, sub_float(w55, w57))),
        sub_float(w50, mul_float(kWeight2, add_float(w57, w55))),
    ];
    let w66: f32 = add_float(i3, i19) as f32;
    let w67: f32 = sub_float(i3, i19) as f32;
    let w68: f32 = add_float(i11, i27) as f32;
    let w69: f32 = sub_float(i11, i27) as f32;
    let w70: f32 = add_float(w66, w68) as f32;
    let w71: f32 = sub_float(w66, w68) as f32;
    let w73: f32 = add_float(i7, i23) as f32;
    let w74: f32 = sub_float(i7, i23) as f32;
    let w75: f32 = add_float(i15, i31) as f32;
    let w76: f32 = sub_float(i15, i31) as f32;
    let w77: f32 = add_float(w73, w75) as f32;
    let w78: f32 = sub_float(w73, w75) as f32;
    let w80: f32 = add_float(w70, w77) as f32;
    let w81: f32 = sub_float(w70, w77) as f32;
    let w82: [f32; 2] = [
        add_float(w67, mul_float(kWeight2, sub_float(w74, w76))),
        sub_float(
            sub_float(kWeight0, w69),
            mul_float(kWeight2, add_float(w76, w74)),
        ),
    ];
    let w84: [f32; 2] = [
        sub_float(w67, mul_float(kWeight2, sub_float(w74, w76))),
        sub_float(w69, mul_float(kWeight2, add_float(w76, w74))),
    ];
    let w85: f32 = add_float(w61, w80) as f32;
    let w86: f32 = sub_float(w61, w80) as f32;
    let w87: [f32; 2] = [
        add_float(
            w63[0],
            add_float(mul_float(kWeight3, w82[0]), mul_float(kWeight4, w82[1])),
        ),
        add_float(
            w63[1],
            sub_float(mul_float(kWeight3, w82[1]), mul_float(kWeight4, w82[0])),
        ),
    ];
    let w88: [f32; 2] = [
        add_float(w52, mul_float(kWeight2, sub_float(w71, w78))),
        sub_float(
            sub_float(kWeight0, w59),
            mul_float(kWeight2, add_float(w78, w71)),
        ),
    ];
    let w89: [f32; 2] = [
        add_float(
            w65[0],
            add_float(mul_float(kWeight4, w84[0]), mul_float(kWeight3, w84[1])),
        ),
        add_float(
            w65[1],
            sub_float(mul_float(kWeight4, w84[1]), mul_float(kWeight3, w84[0])),
        ),
    ];
    let w91: [f32; 2] = [
        add_float(
            w65[0],
            sub_float(
                sub_float(kWeight0, mul_float(kWeight4, w84[0])),
                mul_float(kWeight3, w84[1]),
            ),
        ),
        sub_float(
            sub_float(kWeight0, w65[1]),
            sub_float(mul_float(kWeight3, w84[0]), mul_float(kWeight4, w84[1])),
        ),
    ];
    let w92: [f32; 2] = [
        sub_float(w52, mul_float(kWeight2, sub_float(w71, w78))),
        sub_float(w59, mul_float(kWeight2, add_float(w78, w71))),
    ];
    let w93: [f32; 2] = [
        add_float(
            w63[0],
            sub_float(
                sub_float(kWeight0, mul_float(kWeight3, w82[0])),
                mul_float(kWeight4, w82[1]),
            ),
        ),
        sub_float(
            sub_float(kWeight0, w63[1]),
            sub_float(mul_float(kWeight4, w82[0]), mul_float(kWeight3, w82[1])),
        ),
    ];
    store_float(output.offset((0 * stride) as isize), add_float(w38, w85));
    store_float(
        output.offset((1 * stride) as isize),
        add_float(
            w40[0],
            add_float(mul_float(kWeight5, w87[0]), mul_float(kWeight6, w87[1])),
        ),
    );
    store_float(
        output.offset((2 * stride) as isize),
        add_float(
            w41[0],
            add_float(mul_float(kWeight3, w88[0]), mul_float(kWeight4, w88[1])),
        ),
    );
    store_float(
        output.offset((3 * stride) as isize),
        add_float(
            w42[0],
            add_float(mul_float(kWeight7, w89[0]), mul_float(kWeight8, w89[1])),
        ),
    );
    store_float(
        output.offset((4 * stride) as isize),
        add_float(w15, mul_float(kWeight2, sub_float(w62, w81))),
    );
    store_float(
        output.offset((5 * stride) as isize),
        add_float(
            w44[0],
            add_float(mul_float(kWeight8, w91[0]), mul_float(kWeight7, w91[1])),
        ),
    );
    store_float(
        output.offset((6 * stride) as isize),
        add_float(
            w45[0],
            add_float(mul_float(kWeight4, w92[0]), mul_float(kWeight3, w92[1])),
        ),
    );
    store_float(
        output.offset((7 * stride) as isize),
        add_float(
            w46[0],
            add_float(mul_float(kWeight6, w93[0]), mul_float(kWeight5, w93[1])),
        ),
    );
    store_float(output.offset((8 * stride) as isize), w39);
    store_float(
        output.offset((9 * stride) as isize),
        add_float(
            w46[0],
            sub_float(
                sub_float(kWeight0, mul_float(kWeight6, w93[0])),
                mul_float(kWeight5, w93[1]),
            ),
        ),
    );
    store_float(
        output.offset((10 * stride) as isize),
        add_float(
            w45[0],
            sub_float(
                sub_float(kWeight0, mul_float(kWeight4, w92[0])),
                mul_float(kWeight3, w92[1]),
            ),
        ),
    );
    store_float(
        output.offset((11 * stride) as isize),
        add_float(
            w44[0],
            sub_float(
                sub_float(kWeight0, mul_float(kWeight8, w91[0])),
                mul_float(kWeight7, w91[1]),
            ),
        ),
    );
    store_float(
        output.offset((12 * stride) as isize),
        sub_float(w15, mul_float(kWeight2, sub_float(w62, w81))),
    );
    store_float(
        output.offset((13 * stride) as isize),
        add_float(
            w42[0],
            sub_float(
                sub_float(kWeight0, mul_float(kWeight7, w89[0])),
                mul_float(kWeight8, w89[1]),
            ),
        ),
    );
    store_float(
        output.offset((14 * stride) as isize),
        add_float(
            w41[0],
            sub_float(
                sub_float(kWeight0, mul_float(kWeight3, w88[0])),
                mul_float(kWeight4, w88[1]),
            ),
        ),
    );
    store_float(
        output.offset((15 * stride) as isize),
        add_float(
            w40[0],
            sub_float(
                sub_float(kWeight0, mul_float(kWeight5, w87[0])),
                mul_float(kWeight6, w87[1]),
            ),
        ),
    );
    store_float(output.offset((16 * stride) as isize), sub_float(w38, w85));
    store_float(
        output.offset((17 * stride) as isize),
        add_float(
            w40[1],
            sub_float(mul_float(kWeight5, w87[1]), mul_float(kWeight6, w87[0])),
        ),
    );
    store_float(
        output.offset((18 * stride) as isize),
        add_float(
            w41[1],
            sub_float(mul_float(kWeight3, w88[1]), mul_float(kWeight4, w88[0])),
        ),
    );
    store_float(
        output.offset((19 * stride) as isize),
        add_float(
            w42[1],
            sub_float(mul_float(kWeight7, w89[1]), mul_float(kWeight8, w89[0])),
        ),
    );
    store_float(
        output.offset((20 * stride) as isize),
        sub_float(
            sub_float(kWeight0, w34),
            mul_float(kWeight2, add_float(w81, w62)),
        ),
    );
    store_float(
        output.offset((21 * stride) as isize),
        add_float(
            w44[1],
            sub_float(mul_float(kWeight8, w91[1]), mul_float(kWeight7, w91[0])),
        ),
    );
    store_float(
        output.offset((22 * stride) as isize),
        add_float(
            w45[1],
            sub_float(mul_float(kWeight4, w92[1]), mul_float(kWeight3, w92[0])),
        ),
    );
    store_float(
        output.offset((23 * stride) as isize),
        add_float(
            w46[1],
            sub_float(mul_float(kWeight6, w93[1]), mul_float(kWeight5, w93[0])),
        ),
    );
    store_float(
        output.offset((24 * stride) as isize),
        sub_float(kWeight0, w86),
    );
    store_float(
        output.offset((25 * stride) as isize),
        sub_float(
            sub_float(kWeight0, w46[1]),
            sub_float(mul_float(kWeight5, w93[0]), mul_float(kWeight6, w93[1])),
        ),
    );
    store_float(
        output.offset((26 * stride) as isize),
        sub_float(
            sub_float(kWeight0, w45[1]),
            sub_float(mul_float(kWeight3, w92[0]), mul_float(kWeight4, w92[1])),
        ),
    );
    store_float(
        output.offset((27 * stride) as isize),
        sub_float(
            sub_float(kWeight0, w44[1]),
            sub_float(mul_float(kWeight7, w91[0]), mul_float(kWeight8, w91[1])),
        ),
    );
    store_float(
        output.offset((28 * stride) as isize),
        sub_float(w34, mul_float(kWeight2, add_float(w81, w62))),
    );
    store_float(
        output.offset((29 * stride) as isize),
        sub_float(
            sub_float(kWeight0, w42[1]),
            sub_float(mul_float(kWeight8, w89[0]), mul_float(kWeight7, w89[1])),
        ),
    );
    store_float(
        output.offset((30 * stride) as isize),
        sub_float(
            sub_float(kWeight0, w41[1]),
            sub_float(mul_float(kWeight4, w88[0]), mul_float(kWeight3, w88[1])),
        ),
    );
    store_float(
        output.offset((31 * stride) as isize),
        sub_float(
            sub_float(kWeight0, w40[1]),
            sub_float(mul_float(kWeight6, w87[0]), mul_float(kWeight5, w87[1])),
        ),
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_fft2x2_float_c")]
pub unsafe extern "C-unwind" fn aom_fft2x2_float_c(
    input: *const f32,
    temp: *mut f32,
    output: *mut f32,
) {
    aom_fft_2d_gen(
        input,
        temp,
        output,
        2,
        Some(aom_fft1d_2_float),
        Some(simple_transpose),
        Some(unpack_2d_output),
        1,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_fft4x4_float_c")]
pub unsafe extern "C-unwind" fn aom_fft4x4_float_c(
    input: *const f32,
    temp: *mut f32,
    output: *mut f32,
) {
    aom_fft_2d_gen(
        input,
        temp,
        output,
        4,
        Some(aom_fft1d_4_float),
        Some(simple_transpose),
        Some(unpack_2d_output),
        1,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_fft8x8_float_c")]
pub unsafe extern "C-unwind" fn aom_fft8x8_float_c(
    input: *const f32,
    temp: *mut f32,
    output: *mut f32,
) {
    aom_fft_2d_gen(
        input,
        temp,
        output,
        8,
        Some(aom_fft1d_8_float),
        Some(simple_transpose),
        Some(unpack_2d_output),
        1,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_fft16x16_float_c")]
pub unsafe extern "C-unwind" fn aom_fft16x16_float_c(
    input: *const f32,
    temp: *mut f32,
    output: *mut f32,
) {
    aom_fft_2d_gen(
        input,
        temp,
        output,
        16,
        Some(aom_fft1d_16_float),
        Some(simple_transpose),
        Some(unpack_2d_output),
        1,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_fft32x32_float_c")]
pub unsafe extern "C-unwind" fn aom_fft32x32_float_c(
    input: *const f32,
    temp: *mut f32,
    output: *mut f32,
) {
    aom_fft_2d_gen(
        input,
        temp,
        output,
        32,
        Some(aom_fft1d_32_float),
        Some(simple_transpose),
        Some(unpack_2d_output),
        1,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_ifft_2d_gen")]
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
    let mut y: i32 = 0;
    while y <= n / 2 {
        *output.offset((y * n) as isize) = *input.offset((2 * y * n) as isize);
        *output.offset((y * n + 1) as isize) = *input.offset((2 * (y * n + n / 2)) as isize);
        y += 1;
    }
    let mut y_0: i32 = n / 2 + 1;
    while y_0 < n {
        *output.offset((y_0 * n) as isize) = *input.offset((2 * (y_0 - n / 2) * n + 1) as isize);
        *output.offset((y_0 * n + 1) as isize) =
            *input.offset((2 * ((y_0 - n / 2) * n + n / 2) + 1) as isize);
        y_0 += 1;
    }
    let mut i: i32 = 0;
    while i < 2 {
        ifft_multi.expect("non-null function pointer")(
            output.offset(i as isize),
            temp.offset(i as isize),
            n,
        );
        i += vec_size;
    }
    let mut y_1: i32 = 0;
    while y_1 < n {
        let mut x: i32 = 1;
        while x < n / 2 {
            *output.offset((y_1 * n + (x + 1)) as isize) =
                *input.offset((2 * (y_1 * n + x)) as isize);
            x += 1;
        }
        let mut x_0: i32 = 1;
        while x_0 < n / 2 {
            *output.offset((y_1 * n + (x_0 + n / 2)) as isize) =
                *input.offset((2 * (y_1 * n + x_0) + 1) as isize);
            x_0 += 1;
        }
        y_1 += 1;
    }
    let mut y_2: i32 = 2;
    while y_2 < vec_size {
        fft_single.expect("non-null function pointer")(
            output.offset(y_2 as isize),
            temp.offset(y_2 as isize),
            n,
        );
        y_2 += 1;
    }
    let mut y_3: i32 = if 2 > vec_size { 2 } else { vec_size };
    while y_3 < n {
        fft_multi.expect("non-null function pointer")(
            output.offset(y_3 as isize),
            temp.offset(y_3 as isize),
            n,
        );
        y_3 += vec_size;
    }
    let mut x_1: i32 = 0;
    while x_1 < n {
        *output.offset(x_1 as isize) = *temp.offset((x_1 * n) as isize);
        *output.offset((n / 2 * n + x_1) as isize) = *temp.offset((x_1 * n + 1) as isize);
        x_1 += 1;
    }
    let mut y_4: i32 = 1;
    while y_4 < n / 2 {
        let mut x_2: i32 = 0;
        while x_2 <= n / 2 {
            *output.offset((x_2 + y_4 * n) as isize) = *temp.offset((y_4 + 1 + x_2 * n) as isize)
                + (if x_2 > 0 && x_2 < n / 2 {
                    *temp.offset((y_4 + n / 2 + (x_2 + n / 2) * n) as isize)
                } else {
                    0 as f32
                });
            x_2 += 1;
        }
        let mut x_3: i32 = n / 2 + 1;
        while x_3 < n {
            *output.offset((x_3 + y_4 * n) as isize) = *temp
                .offset((y_4 + 1 + (n - x_3) * n) as isize)
                - *temp.offset((y_4 + n / 2 + (n - x_3 + n / 2) * n) as isize);
            x_3 += 1;
        }
        let mut x_4: i32 = 0;
        while x_4 <= n / 2 {
            *output.offset((x_4 + (y_4 + n / 2) * n) as isize) = *temp
                .offset((y_4 + n / 2 + x_4 * n) as isize)
                - (if x_4 > 0 && x_4 < n / 2 {
                    *temp.offset((y_4 + 1 + (x_4 + n / 2) * n) as isize)
                } else {
                    0 as f32
                });
            x_4 += 1;
        }
        let mut x_5: i32 = n / 2 + 1;
        while x_5 < n {
            *output.offset((x_5 + (y_4 + n / 2) * n) as isize) = *temp
                .offset((y_4 + 1 + (n - x_5 + n / 2) * n) as isize)
                + *temp.offset((y_4 + n / 2 + (n - x_5) * n) as isize);
            x_5 += 1;
        }
        y_4 += 1;
    }
    let mut y_5: i32 = 0;
    while y_5 < n {
        ifft_multi.expect("non-null function pointer")(
            output.offset(y_5 as isize),
            temp.offset(y_5 as isize),
            n,
        );
        y_5 += vec_size;
    }
    transpose.expect("non-null function pointer")(temp, output, n);
}
unsafe extern "C-unwind" fn aom_ifft1d_2_float(input: *const f32, output: *mut f32, stride: i32) {
    let i0: f32 = *input.offset((0 * stride) as isize);
    let i1: f32 = *input.offset((1 * stride) as isize);
    store_float(output.offset((0 * stride) as isize), i0 + i1);
    store_float(output.offset((1 * stride) as isize), i0 - i1);
}
unsafe extern "C-unwind" fn aom_ifft1d_4_float(input: *const f32, output: *mut f32, stride: i32) {
    let kWeight0: f32 = 0.0f32;
    let i0: f32 = *input.offset((0 * stride) as isize);
    let i1: f32 = *input.offset((1 * stride) as isize);
    let i2: f32 = *input.offset((2 * stride) as isize);
    let i3: f32 = *input.offset((3 * stride) as isize);
    let w2: f32 = add_float(i0, i2) as f32;
    let w3: f32 = sub_float(i0, i2) as f32;
    let w4: [f32; 2] = [add_float(i1, i1), sub_float(i3, i3)];
    let w5: [f32; 2] = [sub_float(i1, i1), sub_float(sub_float(kWeight0, i3), i3)];
    store_float(output.offset((0 * stride) as isize), add_float(w2, w4[0]));
    store_float(output.offset((1 * stride) as isize), add_float(w3, w5[1]));
    store_float(output.offset((2 * stride) as isize), sub_float(w2, w4[0]));
    store_float(output.offset((3 * stride) as isize), sub_float(w3, w5[1]));
}
unsafe extern "C-unwind" fn aom_ifft1d_8_float(input: *const f32, output: *mut f32, stride: i32) {
    let kWeight0: f32 = 0.0f32;
    let kWeight2: f32 = 0.707107f32;
    let i0: f32 = *input.offset((0 * stride) as isize);
    let i1: f32 = *input.offset((1 * stride) as isize);
    let i2: f32 = *input.offset((2 * stride) as isize);
    let i3: f32 = *input.offset((3 * stride) as isize);
    let i4: f32 = *input.offset((4 * stride) as isize);
    let i5: f32 = *input.offset((5 * stride) as isize);
    let i6: f32 = *input.offset((6 * stride) as isize);
    let i7: f32 = *input.offset((7 * stride) as isize);
    let w6: f32 = add_float(i0, i4) as f32;
    let w7: f32 = sub_float(i0, i4) as f32;
    let w8: [f32; 2] = [add_float(i2, i2), sub_float(i6, i6)];
    let w9: [f32; 2] = [sub_float(i2, i2), sub_float(sub_float(kWeight0, i6), i6)];
    let w10: [f32; 2] = [add_float(w6, w8[0]), w8[1]];
    let w11: [f32; 2] = [sub_float(w6, w8[0]), sub_float(kWeight0, w8[1])];
    let w12: [f32; 2] = [add_float(w7, w9[1]), sub_float(kWeight0, w9[0])];
    let w13: [f32; 2] = [sub_float(w7, w9[1]), w9[0]];
    let w14: [f32; 2] = [add_float(i1, i3), sub_float(i7, i5)];
    let w15: [f32; 2] = [sub_float(i1, i3), sub_float(sub_float(kWeight0, i5), i7)];
    let w16: [f32; 2] = [add_float(i3, i1), sub_float(i5, i7)];
    let w17: [f32; 2] = [sub_float(i3, i1), sub_float(sub_float(kWeight0, i7), i5)];
    let w18: [f32; 2] = [add_float(w14[0], w16[0]), add_float(w14[1], w16[1])];
    let w19: [f32; 2] = [sub_float(w14[0], w16[0]), sub_float(w14[1], w16[1])];
    let w20: [f32; 2] = [add_float(w15[0], w17[1]), sub_float(w15[1], w17[0])];
    let w21: [f32; 2] = [sub_float(w15[0], w17[1]), add_float(w15[1], w17[0])];
    store_float(
        output.offset((0 * stride) as isize),
        add_float(w10[0], w18[0]),
    );
    store_float(
        output.offset((1 * stride) as isize),
        add_float(w12[0], mul_float(kWeight2, add_float(w20[0], w20[1]))),
    );
    store_float(
        output.offset((2 * stride) as isize),
        add_float(w11[0], w19[1]),
    );
    store_float(
        output.offset((3 * stride) as isize),
        sub_float(w13[0], mul_float(kWeight2, sub_float(w21[0], w21[1]))),
    );
    store_float(
        output.offset((4 * stride) as isize),
        sub_float(w10[0], w18[0]),
    );
    store_float(
        output.offset((5 * stride) as isize),
        add_float(
            w12[0],
            sub_float(
                sub_float(kWeight0, mul_float(kWeight2, w20[0])),
                mul_float(kWeight2, w20[1]),
            ),
        ),
    );
    store_float(
        output.offset((6 * stride) as isize),
        sub_float(w11[0], w19[1]),
    );
    store_float(
        output.offset((7 * stride) as isize),
        add_float(w13[0], mul_float(kWeight2, sub_float(w21[0], w21[1]))),
    );
}
unsafe extern "C-unwind" fn aom_ifft1d_16_float(input: *const f32, output: *mut f32, stride: i32) {
    let kWeight0: f32 = 0.0f32;
    let kWeight2: f32 = 0.707107f32;
    let kWeight3: f32 = 0.92388f32;
    let kWeight4: f32 = 0.382683f32;
    let i0: f32 = *input.offset((0 * stride) as isize);
    let i1: f32 = *input.offset((1 * stride) as isize);
    let i2: f32 = *input.offset((2 * stride) as isize);
    let i3: f32 = *input.offset((3 * stride) as isize);
    let i4: f32 = *input.offset((4 * stride) as isize);
    let i5: f32 = *input.offset((5 * stride) as isize);
    let i6: f32 = *input.offset((6 * stride) as isize);
    let i7: f32 = *input.offset((7 * stride) as isize);
    let i8: f32 = *input.offset((8 * stride) as isize);
    let i9: f32 = *input.offset((9 * stride) as isize);
    let i10: f32 = *input.offset((10 * stride) as isize);
    let i11: f32 = *input.offset((11 * stride) as isize);
    let i12: f32 = *input.offset((12 * stride) as isize);
    let i13: f32 = *input.offset((13 * stride) as isize);
    let i14: f32 = *input.offset((14 * stride) as isize);
    let i15: f32 = *input.offset((15 * stride) as isize);
    let w14: f32 = add_float(i0, i8) as f32;
    let w15: f32 = sub_float(i0, i8) as f32;
    let w16: [f32; 2] = [add_float(i4, i4), sub_float(i12, i12)];
    let w17: [f32; 2] = [sub_float(i4, i4), sub_float(sub_float(kWeight0, i12), i12)];
    let w18: [f32; 2] = [add_float(w14, w16[0]), w16[1]];
    let w19: [f32; 2] = [sub_float(w14, w16[0]), sub_float(kWeight0, w16[1])];
    let w20: [f32; 2] = [add_float(w15, w17[1]), sub_float(kWeight0, w17[0])];
    let w21: [f32; 2] = [sub_float(w15, w17[1]), w17[0]];
    let w22: [f32; 2] = [add_float(i2, i6), sub_float(i14, i10)];
    let w23: [f32; 2] = [sub_float(i2, i6), sub_float(sub_float(kWeight0, i10), i14)];
    let w24: [f32; 2] = [add_float(i6, i2), sub_float(i10, i14)];
    let w25: [f32; 2] = [sub_float(i6, i2), sub_float(sub_float(kWeight0, i14), i10)];
    let w26: [f32; 2] = [add_float(w22[0], w24[0]), add_float(w22[1], w24[1])];
    let w27: [f32; 2] = [sub_float(w22[0], w24[0]), sub_float(w22[1], w24[1])];
    let w28: [f32; 2] = [add_float(w23[0], w25[1]), sub_float(w23[1], w25[0])];
    let w29: [f32; 2] = [sub_float(w23[0], w25[1]), add_float(w23[1], w25[0])];
    let w30: [f32; 2] = [add_float(w18[0], w26[0]), add_float(w18[1], w26[1])];
    let w31: [f32; 2] = [sub_float(w18[0], w26[0]), sub_float(w18[1], w26[1])];
    let w32: [f32; 2] = [
        add_float(w20[0], mul_float(kWeight2, add_float(w28[0], w28[1]))),
        add_float(w20[1], mul_float(kWeight2, sub_float(w28[1], w28[0]))),
    ];
    let w33: [f32; 2] = [
        add_float(
            w20[0],
            sub_float(
                sub_float(kWeight0, mul_float(kWeight2, w28[0])),
                mul_float(kWeight2, w28[1]),
            ),
        ),
        add_float(w20[1], mul_float(kWeight2, sub_float(w28[0], w28[1]))),
    ];
    let w34: [f32; 2] = [add_float(w19[0], w27[1]), sub_float(w19[1], w27[0])];
    let w35: [f32; 2] = [sub_float(w19[0], w27[1]), add_float(w19[1], w27[0])];
    let w36: [f32; 2] = [
        sub_float(w21[0], mul_float(kWeight2, sub_float(w29[0], w29[1]))),
        sub_float(w21[1], mul_float(kWeight2, add_float(w29[1], w29[0]))),
    ];
    let w37: [f32; 2] = [
        add_float(w21[0], mul_float(kWeight2, sub_float(w29[0], w29[1]))),
        add_float(w21[1], mul_float(kWeight2, add_float(w29[1], w29[0]))),
    ];
    let w38: [f32; 2] = [add_float(i1, i7), sub_float(i15, i9)];
    let w39: [f32; 2] = [sub_float(i1, i7), sub_float(sub_float(kWeight0, i9), i15)];
    let w40: [f32; 2] = [add_float(i5, i3), sub_float(i11, i13)];
    let w41: [f32; 2] = [sub_float(i5, i3), sub_float(sub_float(kWeight0, i13), i11)];
    let w42: [f32; 2] = [add_float(w38[0], w40[0]), add_float(w38[1], w40[1])];
    let w43: [f32; 2] = [sub_float(w38[0], w40[0]), sub_float(w38[1], w40[1])];
    let w44: [f32; 2] = [add_float(w39[0], w41[1]), sub_float(w39[1], w41[0])];
    let w45: [f32; 2] = [sub_float(w39[0], w41[1]), add_float(w39[1], w41[0])];
    let w46: [f32; 2] = [add_float(i3, i5), sub_float(i13, i11)];
    let w47: [f32; 2] = [sub_float(i3, i5), sub_float(sub_float(kWeight0, i11), i13)];
    let w48: [f32; 2] = [add_float(i7, i1), sub_float(i9, i15)];
    let w49: [f32; 2] = [sub_float(i7, i1), sub_float(sub_float(kWeight0, i15), i9)];
    let w50: [f32; 2] = [add_float(w46[0], w48[0]), add_float(w46[1], w48[1])];
    let w51: [f32; 2] = [sub_float(w46[0], w48[0]), sub_float(w46[1], w48[1])];
    let w52: [f32; 2] = [add_float(w47[0], w49[1]), sub_float(w47[1], w49[0])];
    let w53: [f32; 2] = [sub_float(w47[0], w49[1]), add_float(w47[1], w49[0])];
    let w54: [f32; 2] = [add_float(w42[0], w50[0]), add_float(w42[1], w50[1])];
    let w55: [f32; 2] = [sub_float(w42[0], w50[0]), sub_float(w42[1], w50[1])];
    let w56: [f32; 2] = [
        add_float(w44[0], mul_float(kWeight2, add_float(w52[0], w52[1]))),
        add_float(w44[1], mul_float(kWeight2, sub_float(w52[1], w52[0]))),
    ];
    let w57: [f32; 2] = [
        add_float(
            w44[0],
            sub_float(
                sub_float(kWeight0, mul_float(kWeight2, w52[0])),
                mul_float(kWeight2, w52[1]),
            ),
        ),
        add_float(w44[1], mul_float(kWeight2, sub_float(w52[0], w52[1]))),
    ];
    let w58: [f32; 2] = [add_float(w43[0], w51[1]), sub_float(w43[1], w51[0])];
    let w59: [f32; 2] = [sub_float(w43[0], w51[1]), add_float(w43[1], w51[0])];
    let w60: [f32; 2] = [
        sub_float(w45[0], mul_float(kWeight2, sub_float(w53[0], w53[1]))),
        sub_float(w45[1], mul_float(kWeight2, add_float(w53[1], w53[0]))),
    ];
    let w61: [f32; 2] = [
        add_float(w45[0], mul_float(kWeight2, sub_float(w53[0], w53[1]))),
        add_float(w45[1], mul_float(kWeight2, add_float(w53[1], w53[0]))),
    ];
    store_float(
        output.offset((0 * stride) as isize),
        add_float(w30[0], w54[0]),
    );
    store_float(
        output.offset((1 * stride) as isize),
        add_float(
            w32[0],
            add_float(mul_float(kWeight3, w56[0]), mul_float(kWeight4, w56[1])),
        ),
    );
    store_float(
        output.offset((2 * stride) as isize),
        add_float(w34[0], mul_float(kWeight2, add_float(w58[0], w58[1]))),
    );
    store_float(
        output.offset((3 * stride) as isize),
        add_float(
            w36[0],
            add_float(mul_float(kWeight4, w60[0]), mul_float(kWeight3, w60[1])),
        ),
    );
    store_float(
        output.offset((4 * stride) as isize),
        add_float(w31[0], w55[1]),
    );
    store_float(
        output.offset((5 * stride) as isize),
        sub_float(
            w33[0],
            sub_float(mul_float(kWeight4, w57[0]), mul_float(kWeight3, w57[1])),
        ),
    );
    store_float(
        output.offset((6 * stride) as isize),
        sub_float(w35[0], mul_float(kWeight2, sub_float(w59[0], w59[1]))),
    );
    store_float(
        output.offset((7 * stride) as isize),
        sub_float(
            w37[0],
            sub_float(mul_float(kWeight3, w61[0]), mul_float(kWeight4, w61[1])),
        ),
    );
    store_float(
        output.offset((8 * stride) as isize),
        sub_float(w30[0], w54[0]),
    );
    store_float(
        output.offset((9 * stride) as isize),
        add_float(
            w32[0],
            sub_float(
                sub_float(kWeight0, mul_float(kWeight3, w56[0])),
                mul_float(kWeight4, w56[1]),
            ),
        ),
    );
    store_float(
        output.offset((10 * stride) as isize),
        add_float(
            w34[0],
            sub_float(
                sub_float(kWeight0, mul_float(kWeight2, w58[0])),
                mul_float(kWeight2, w58[1]),
            ),
        ),
    );
    store_float(
        output.offset((11 * stride) as isize),
        add_float(
            w36[0],
            sub_float(
                sub_float(kWeight0, mul_float(kWeight4, w60[0])),
                mul_float(kWeight3, w60[1]),
            ),
        ),
    );
    store_float(
        output.offset((12 * stride) as isize),
        sub_float(w31[0], w55[1]),
    );
    store_float(
        output.offset((13 * stride) as isize),
        add_float(
            w33[0],
            sub_float(mul_float(kWeight4, w57[0]), mul_float(kWeight3, w57[1])),
        ),
    );
    store_float(
        output.offset((14 * stride) as isize),
        add_float(w35[0], mul_float(kWeight2, sub_float(w59[0], w59[1]))),
    );
    store_float(
        output.offset((15 * stride) as isize),
        add_float(
            w37[0],
            sub_float(mul_float(kWeight3, w61[0]), mul_float(kWeight4, w61[1])),
        ),
    );
}
unsafe extern "C-unwind" fn aom_ifft1d_32_float(input: *const f32, output: *mut f32, stride: i32) {
    let kWeight0: f32 = 0.0f32;
    let kWeight2: f32 = 0.707107f32;
    let kWeight3: f32 = 0.92388f32;
    let kWeight4: f32 = 0.382683f32;
    let kWeight5: f32 = 0.980785f32;
    let kWeight6: f32 = 0.19509f32;
    let kWeight7: f32 = 0.83147f32;
    let kWeight8: f32 = 0.55557f32;
    let i0: f32 = *input.offset((0 * stride) as isize);
    let i1: f32 = *input.offset((1 * stride) as isize);
    let i2: f32 = *input.offset((2 * stride) as isize);
    let i3: f32 = *input.offset((3 * stride) as isize);
    let i4: f32 = *input.offset((4 * stride) as isize);
    let i5: f32 = *input.offset((5 * stride) as isize);
    let i6: f32 = *input.offset((6 * stride) as isize);
    let i7: f32 = *input.offset((7 * stride) as isize);
    let i8: f32 = *input.offset((8 * stride) as isize);
    let i9: f32 = *input.offset((9 * stride) as isize);
    let i10: f32 = *input.offset((10 * stride) as isize);
    let i11: f32 = *input.offset((11 * stride) as isize);
    let i12: f32 = *input.offset((12 * stride) as isize);
    let i13: f32 = *input.offset((13 * stride) as isize);
    let i14: f32 = *input.offset((14 * stride) as isize);
    let i15: f32 = *input.offset((15 * stride) as isize);
    let i16: f32 = *input.offset((16 * stride) as isize);
    let i17: f32 = *input.offset((17 * stride) as isize);
    let i18: f32 = *input.offset((18 * stride) as isize);
    let i19: f32 = *input.offset((19 * stride) as isize);
    let i20: f32 = *input.offset((20 * stride) as isize);
    let i21: f32 = *input.offset((21 * stride) as isize);
    let i22: f32 = *input.offset((22 * stride) as isize);
    let i23: f32 = *input.offset((23 * stride) as isize);
    let i24: f32 = *input.offset((24 * stride) as isize);
    let i25: f32 = *input.offset((25 * stride) as isize);
    let i26: f32 = *input.offset((26 * stride) as isize);
    let i27: f32 = *input.offset((27 * stride) as isize);
    let i28: f32 = *input.offset((28 * stride) as isize);
    let i29: f32 = *input.offset((29 * stride) as isize);
    let i30: f32 = *input.offset((30 * stride) as isize);
    let i31: f32 = *input.offset((31 * stride) as isize);
    let w30: f32 = add_float(i0, i16) as f32;
    let w31: f32 = sub_float(i0, i16) as f32;
    let w32: [f32; 2] = [add_float(i8, i8), sub_float(i24, i24)];
    let w33: [f32; 2] = [sub_float(i8, i8), sub_float(sub_float(kWeight0, i24), i24)];
    let w34: [f32; 2] = [add_float(w30, w32[0]), w32[1]];
    let w35: [f32; 2] = [sub_float(w30, w32[0]), sub_float(kWeight0, w32[1])];
    let w36: [f32; 2] = [add_float(w31, w33[1]), sub_float(kWeight0, w33[0])];
    let w37: [f32; 2] = [sub_float(w31, w33[1]), w33[0]];
    let w38: [f32; 2] = [add_float(i4, i12), sub_float(i28, i20)];
    let w39: [f32; 2] = [sub_float(i4, i12), sub_float(sub_float(kWeight0, i20), i28)];
    let w40: [f32; 2] = [add_float(i12, i4), sub_float(i20, i28)];
    let w41: [f32; 2] = [sub_float(i12, i4), sub_float(sub_float(kWeight0, i28), i20)];
    let w42: [f32; 2] = [add_float(w38[0], w40[0]), add_float(w38[1], w40[1])];
    let w43: [f32; 2] = [sub_float(w38[0], w40[0]), sub_float(w38[1], w40[1])];
    let w44: [f32; 2] = [add_float(w39[0], w41[1]), sub_float(w39[1], w41[0])];
    let w45: [f32; 2] = [sub_float(w39[0], w41[1]), add_float(w39[1], w41[0])];
    let w46: [f32; 2] = [add_float(w34[0], w42[0]), add_float(w34[1], w42[1])];
    let w47: [f32; 2] = [sub_float(w34[0], w42[0]), sub_float(w34[1], w42[1])];
    let w48: [f32; 2] = [
        add_float(w36[0], mul_float(kWeight2, add_float(w44[0], w44[1]))),
        add_float(w36[1], mul_float(kWeight2, sub_float(w44[1], w44[0]))),
    ];
    let w49: [f32; 2] = [
        add_float(
            w36[0],
            sub_float(
                sub_float(kWeight0, mul_float(kWeight2, w44[0])),
                mul_float(kWeight2, w44[1]),
            ),
        ),
        add_float(w36[1], mul_float(kWeight2, sub_float(w44[0], w44[1]))),
    ];
    let w50: [f32; 2] = [add_float(w35[0], w43[1]), sub_float(w35[1], w43[0])];
    let w51: [f32; 2] = [sub_float(w35[0], w43[1]), add_float(w35[1], w43[0])];
    let w52: [f32; 2] = [
        sub_float(w37[0], mul_float(kWeight2, sub_float(w45[0], w45[1]))),
        sub_float(w37[1], mul_float(kWeight2, add_float(w45[1], w45[0]))),
    ];
    let w53: [f32; 2] = [
        add_float(w37[0], mul_float(kWeight2, sub_float(w45[0], w45[1]))),
        add_float(w37[1], mul_float(kWeight2, add_float(w45[1], w45[0]))),
    ];
    let w54: [f32; 2] = [add_float(i2, i14), sub_float(i30, i18)];
    let w55: [f32; 2] = [sub_float(i2, i14), sub_float(sub_float(kWeight0, i18), i30)];
    let w56: [f32; 2] = [add_float(i10, i6), sub_float(i22, i26)];
    let w57: [f32; 2] = [sub_float(i10, i6), sub_float(sub_float(kWeight0, i26), i22)];
    let w58: [f32; 2] = [add_float(w54[0], w56[0]), add_float(w54[1], w56[1])];
    let w59: [f32; 2] = [sub_float(w54[0], w56[0]), sub_float(w54[1], w56[1])];
    let w60: [f32; 2] = [add_float(w55[0], w57[1]), sub_float(w55[1], w57[0])];
    let w61: [f32; 2] = [sub_float(w55[0], w57[1]), add_float(w55[1], w57[0])];
    let w62: [f32; 2] = [add_float(i6, i10), sub_float(i26, i22)];
    let w63: [f32; 2] = [sub_float(i6, i10), sub_float(sub_float(kWeight0, i22), i26)];
    let w64: [f32; 2] = [add_float(i14, i2), sub_float(i18, i30)];
    let w65: [f32; 2] = [sub_float(i14, i2), sub_float(sub_float(kWeight0, i30), i18)];
    let w66: [f32; 2] = [add_float(w62[0], w64[0]), add_float(w62[1], w64[1])];
    let w67: [f32; 2] = [sub_float(w62[0], w64[0]), sub_float(w62[1], w64[1])];
    let w68: [f32; 2] = [add_float(w63[0], w65[1]), sub_float(w63[1], w65[0])];
    let w69: [f32; 2] = [sub_float(w63[0], w65[1]), add_float(w63[1], w65[0])];
    let w70: [f32; 2] = [add_float(w58[0], w66[0]), add_float(w58[1], w66[1])];
    let w71: [f32; 2] = [sub_float(w58[0], w66[0]), sub_float(w58[1], w66[1])];
    let w72: [f32; 2] = [
        add_float(w60[0], mul_float(kWeight2, add_float(w68[0], w68[1]))),
        add_float(w60[1], mul_float(kWeight2, sub_float(w68[1], w68[0]))),
    ];
    let w73: [f32; 2] = [
        add_float(
            w60[0],
            sub_float(
                sub_float(kWeight0, mul_float(kWeight2, w68[0])),
                mul_float(kWeight2, w68[1]),
            ),
        ),
        add_float(w60[1], mul_float(kWeight2, sub_float(w68[0], w68[1]))),
    ];
    let w74: [f32; 2] = [add_float(w59[0], w67[1]), sub_float(w59[1], w67[0])];
    let w75: [f32; 2] = [sub_float(w59[0], w67[1]), add_float(w59[1], w67[0])];
    let w76: [f32; 2] = [
        sub_float(w61[0], mul_float(kWeight2, sub_float(w69[0], w69[1]))),
        sub_float(w61[1], mul_float(kWeight2, add_float(w69[1], w69[0]))),
    ];
    let w77: [f32; 2] = [
        add_float(w61[0], mul_float(kWeight2, sub_float(w69[0], w69[1]))),
        add_float(w61[1], mul_float(kWeight2, add_float(w69[1], w69[0]))),
    ];
    let w78: [f32; 2] = [add_float(w46[0], w70[0]), add_float(w46[1], w70[1])];
    let w79: [f32; 2] = [sub_float(w46[0], w70[0]), sub_float(w46[1], w70[1])];
    let w80: [f32; 2] = [
        add_float(
            w48[0],
            add_float(mul_float(kWeight3, w72[0]), mul_float(kWeight4, w72[1])),
        ),
        add_float(
            w48[1],
            sub_float(mul_float(kWeight3, w72[1]), mul_float(kWeight4, w72[0])),
        ),
    ];
    let w81: [f32; 2] = [
        add_float(
            w48[0],
            sub_float(
                sub_float(kWeight0, mul_float(kWeight3, w72[0])),
                mul_float(kWeight4, w72[1]),
            ),
        ),
        add_float(
            w48[1],
            sub_float(mul_float(kWeight4, w72[0]), mul_float(kWeight3, w72[1])),
        ),
    ];
    let w82: [f32; 2] = [
        add_float(w50[0], mul_float(kWeight2, add_float(w74[0], w74[1]))),
        add_float(w50[1], mul_float(kWeight2, sub_float(w74[1], w74[0]))),
    ];
    let w83: [f32; 2] = [
        add_float(
            w50[0],
            sub_float(
                sub_float(kWeight0, mul_float(kWeight2, w74[0])),
                mul_float(kWeight2, w74[1]),
            ),
        ),
        add_float(w50[1], mul_float(kWeight2, sub_float(w74[0], w74[1]))),
    ];
    let w84: [f32; 2] = [
        add_float(
            w52[0],
            add_float(mul_float(kWeight4, w76[0]), mul_float(kWeight3, w76[1])),
        ),
        add_float(
            w52[1],
            sub_float(mul_float(kWeight4, w76[1]), mul_float(kWeight3, w76[0])),
        ),
    ];
    let w85: [f32; 2] = [
        add_float(
            w52[0],
            sub_float(
                sub_float(kWeight0, mul_float(kWeight4, w76[0])),
                mul_float(kWeight3, w76[1]),
            ),
        ),
        add_float(
            w52[1],
            sub_float(mul_float(kWeight3, w76[0]), mul_float(kWeight4, w76[1])),
        ),
    ];
    let w86: [f32; 2] = [add_float(w47[0], w71[1]), sub_float(w47[1], w71[0])];
    let w87: [f32; 2] = [sub_float(w47[0], w71[1]), add_float(w47[1], w71[0])];
    let w88: [f32; 2] = [
        sub_float(
            w49[0],
            sub_float(mul_float(kWeight4, w73[0]), mul_float(kWeight3, w73[1])),
        ),
        add_float(
            w49[1],
            sub_float(
                sub_float(kWeight0, mul_float(kWeight4, w73[1])),
                mul_float(kWeight3, w73[0]),
            ),
        ),
    ];
    let w89: [f32; 2] = [
        add_float(
            w49[0],
            sub_float(mul_float(kWeight4, w73[0]), mul_float(kWeight3, w73[1])),
        ),
        add_float(
            w49[1],
            add_float(mul_float(kWeight4, w73[1]), mul_float(kWeight3, w73[0])),
        ),
    ];
    let w90: [f32; 2] = [
        sub_float(w51[0], mul_float(kWeight2, sub_float(w75[0], w75[1]))),
        sub_float(w51[1], mul_float(kWeight2, add_float(w75[1], w75[0]))),
    ];
    let w91: [f32; 2] = [
        add_float(w51[0], mul_float(kWeight2, sub_float(w75[0], w75[1]))),
        add_float(w51[1], mul_float(kWeight2, add_float(w75[1], w75[0]))),
    ];
    let w92: [f32; 2] = [
        sub_float(
            w53[0],
            sub_float(mul_float(kWeight3, w77[0]), mul_float(kWeight4, w77[1])),
        ),
        add_float(
            w53[1],
            sub_float(
                sub_float(kWeight0, mul_float(kWeight3, w77[1])),
                mul_float(kWeight4, w77[0]),
            ),
        ),
    ];
    let w93: [f32; 2] = [
        add_float(
            w53[0],
            sub_float(mul_float(kWeight3, w77[0]), mul_float(kWeight4, w77[1])),
        ),
        add_float(
            w53[1],
            add_float(mul_float(kWeight3, w77[1]), mul_float(kWeight4, w77[0])),
        ),
    ];
    let w94: [f32; 2] = [add_float(i1, i15), sub_float(i31, i17)];
    let w95: [f32; 2] = [sub_float(i1, i15), sub_float(sub_float(kWeight0, i17), i31)];
    let w96: [f32; 2] = [add_float(i9, i7), sub_float(i23, i25)];
    let w97: [f32; 2] = [sub_float(i9, i7), sub_float(sub_float(kWeight0, i25), i23)];
    let w98: [f32; 2] = [add_float(w94[0], w96[0]), add_float(w94[1], w96[1])];
    let w99: [f32; 2] = [sub_float(w94[0], w96[0]), sub_float(w94[1], w96[1])];
    let w100: [f32; 2] = [add_float(w95[0], w97[1]), sub_float(w95[1], w97[0])];
    let w101: [f32; 2] = [sub_float(w95[0], w97[1]), add_float(w95[1], w97[0])];
    let w102: [f32; 2] = [add_float(i5, i11), sub_float(i27, i21)];
    let w103: [f32; 2] = [sub_float(i5, i11), sub_float(sub_float(kWeight0, i21), i27)];
    let w104: [f32; 2] = [add_float(i13, i3), sub_float(i19, i29)];
    let w105: [f32; 2] = [sub_float(i13, i3), sub_float(sub_float(kWeight0, i29), i19)];
    let w106: [f32; 2] = [add_float(w102[0], w104[0]), add_float(w102[1], w104[1])];
    let w107: [f32; 2] = [sub_float(w102[0], w104[0]), sub_float(w102[1], w104[1])];
    let w108: [f32; 2] = [add_float(w103[0], w105[1]), sub_float(w103[1], w105[0])];
    let w109: [f32; 2] = [sub_float(w103[0], w105[1]), add_float(w103[1], w105[0])];
    let w110: [f32; 2] = [add_float(w98[0], w106[0]), add_float(w98[1], w106[1])];
    let w111: [f32; 2] = [sub_float(w98[0], w106[0]), sub_float(w98[1], w106[1])];
    let w112: [f32; 2] = [
        add_float(w100[0], mul_float(kWeight2, add_float(w108[0], w108[1]))),
        add_float(w100[1], mul_float(kWeight2, sub_float(w108[1], w108[0]))),
    ];
    let w113: [f32; 2] = [
        add_float(
            w100[0],
            sub_float(
                sub_float(kWeight0, mul_float(kWeight2, w108[0])),
                mul_float(kWeight2, w108[1]),
            ),
        ),
        add_float(w100[1], mul_float(kWeight2, sub_float(w108[0], w108[1]))),
    ];
    let w114: [f32; 2] = [add_float(w99[0], w107[1]), sub_float(w99[1], w107[0])];
    let w115: [f32; 2] = [sub_float(w99[0], w107[1]), add_float(w99[1], w107[0])];
    let w116: [f32; 2] = [
        sub_float(w101[0], mul_float(kWeight2, sub_float(w109[0], w109[1]))),
        sub_float(w101[1], mul_float(kWeight2, add_float(w109[1], w109[0]))),
    ];
    let w117: [f32; 2] = [
        add_float(w101[0], mul_float(kWeight2, sub_float(w109[0], w109[1]))),
        add_float(w101[1], mul_float(kWeight2, add_float(w109[1], w109[0]))),
    ];
    let w118: [f32; 2] = [add_float(i3, i13), sub_float(i29, i19)];
    let w119: [f32; 2] = [sub_float(i3, i13), sub_float(sub_float(kWeight0, i19), i29)];
    let w120: [f32; 2] = [add_float(i11, i5), sub_float(i21, i27)];
    let w121: [f32; 2] = [sub_float(i11, i5), sub_float(sub_float(kWeight0, i27), i21)];
    let w122: [f32; 2] = [add_float(w118[0], w120[0]), add_float(w118[1], w120[1])];
    let w123: [f32; 2] = [sub_float(w118[0], w120[0]), sub_float(w118[1], w120[1])];
    let w124: [f32; 2] = [add_float(w119[0], w121[1]), sub_float(w119[1], w121[0])];
    let w125: [f32; 2] = [sub_float(w119[0], w121[1]), add_float(w119[1], w121[0])];
    let w126: [f32; 2] = [add_float(i7, i9), sub_float(i25, i23)];
    let w127: [f32; 2] = [sub_float(i7, i9), sub_float(sub_float(kWeight0, i23), i25)];
    let w128: [f32; 2] = [add_float(i15, i1), sub_float(i17, i31)];
    let w129: [f32; 2] = [sub_float(i15, i1), sub_float(sub_float(kWeight0, i31), i17)];
    let w130: [f32; 2] = [add_float(w126[0], w128[0]), add_float(w126[1], w128[1])];
    let w131: [f32; 2] = [sub_float(w126[0], w128[0]), sub_float(w126[1], w128[1])];
    let w132: [f32; 2] = [add_float(w127[0], w129[1]), sub_float(w127[1], w129[0])];
    let w133: [f32; 2] = [sub_float(w127[0], w129[1]), add_float(w127[1], w129[0])];
    let w134: [f32; 2] = [add_float(w122[0], w130[0]), add_float(w122[1], w130[1])];
    let w135: [f32; 2] = [sub_float(w122[0], w130[0]), sub_float(w122[1], w130[1])];
    let w136: [f32; 2] = [
        add_float(w124[0], mul_float(kWeight2, add_float(w132[0], w132[1]))),
        add_float(w124[1], mul_float(kWeight2, sub_float(w132[1], w132[0]))),
    ];
    let w137: [f32; 2] = [
        add_float(
            w124[0],
            sub_float(
                sub_float(kWeight0, mul_float(kWeight2, w132[0])),
                mul_float(kWeight2, w132[1]),
            ),
        ),
        add_float(w124[1], mul_float(kWeight2, sub_float(w132[0], w132[1]))),
    ];
    let w138: [f32; 2] = [add_float(w123[0], w131[1]), sub_float(w123[1], w131[0])];
    let w139: [f32; 2] = [sub_float(w123[0], w131[1]), add_float(w123[1], w131[0])];
    let w140: [f32; 2] = [
        sub_float(w125[0], mul_float(kWeight2, sub_float(w133[0], w133[1]))),
        sub_float(w125[1], mul_float(kWeight2, add_float(w133[1], w133[0]))),
    ];
    let w141: [f32; 2] = [
        add_float(w125[0], mul_float(kWeight2, sub_float(w133[0], w133[1]))),
        add_float(w125[1], mul_float(kWeight2, add_float(w133[1], w133[0]))),
    ];
    let w142: [f32; 2] = [add_float(w110[0], w134[0]), add_float(w110[1], w134[1])];
    let w143: [f32; 2] = [sub_float(w110[0], w134[0]), sub_float(w110[1], w134[1])];
    let w144: [f32; 2] = [
        add_float(
            w112[0],
            add_float(mul_float(kWeight3, w136[0]), mul_float(kWeight4, w136[1])),
        ),
        add_float(
            w112[1],
            sub_float(mul_float(kWeight3, w136[1]), mul_float(kWeight4, w136[0])),
        ),
    ];
    let w145: [f32; 2] = [
        add_float(
            w112[0],
            sub_float(
                sub_float(kWeight0, mul_float(kWeight3, w136[0])),
                mul_float(kWeight4, w136[1]),
            ),
        ),
        add_float(
            w112[1],
            sub_float(mul_float(kWeight4, w136[0]), mul_float(kWeight3, w136[1])),
        ),
    ];
    let w146: [f32; 2] = [
        add_float(w114[0], mul_float(kWeight2, add_float(w138[0], w138[1]))),
        add_float(w114[1], mul_float(kWeight2, sub_float(w138[1], w138[0]))),
    ];
    let w147: [f32; 2] = [
        add_float(
            w114[0],
            sub_float(
                sub_float(kWeight0, mul_float(kWeight2, w138[0])),
                mul_float(kWeight2, w138[1]),
            ),
        ),
        add_float(w114[1], mul_float(kWeight2, sub_float(w138[0], w138[1]))),
    ];
    let w148: [f32; 2] = [
        add_float(
            w116[0],
            add_float(mul_float(kWeight4, w140[0]), mul_float(kWeight3, w140[1])),
        ),
        add_float(
            w116[1],
            sub_float(mul_float(kWeight4, w140[1]), mul_float(kWeight3, w140[0])),
        ),
    ];
    let w149: [f32; 2] = [
        add_float(
            w116[0],
            sub_float(
                sub_float(kWeight0, mul_float(kWeight4, w140[0])),
                mul_float(kWeight3, w140[1]),
            ),
        ),
        add_float(
            w116[1],
            sub_float(mul_float(kWeight3, w140[0]), mul_float(kWeight4, w140[1])),
        ),
    ];
    let w150: [f32; 2] = [add_float(w111[0], w135[1]), sub_float(w111[1], w135[0])];
    let w151: [f32; 2] = [sub_float(w111[0], w135[1]), add_float(w111[1], w135[0])];
    let w152: [f32; 2] = [
        sub_float(
            w113[0],
            sub_float(mul_float(kWeight4, w137[0]), mul_float(kWeight3, w137[1])),
        ),
        add_float(
            w113[1],
            sub_float(
                sub_float(kWeight0, mul_float(kWeight4, w137[1])),
                mul_float(kWeight3, w137[0]),
            ),
        ),
    ];
    let w153: [f32; 2] = [
        add_float(
            w113[0],
            sub_float(mul_float(kWeight4, w137[0]), mul_float(kWeight3, w137[1])),
        ),
        add_float(
            w113[1],
            add_float(mul_float(kWeight4, w137[1]), mul_float(kWeight3, w137[0])),
        ),
    ];
    let w154: [f32; 2] = [
        sub_float(w115[0], mul_float(kWeight2, sub_float(w139[0], w139[1]))),
        sub_float(w115[1], mul_float(kWeight2, add_float(w139[1], w139[0]))),
    ];
    let w155: [f32; 2] = [
        add_float(w115[0], mul_float(kWeight2, sub_float(w139[0], w139[1]))),
        add_float(w115[1], mul_float(kWeight2, add_float(w139[1], w139[0]))),
    ];
    let w156: [f32; 2] = [
        sub_float(
            w117[0],
            sub_float(mul_float(kWeight3, w141[0]), mul_float(kWeight4, w141[1])),
        ),
        add_float(
            w117[1],
            sub_float(
                sub_float(kWeight0, mul_float(kWeight3, w141[1])),
                mul_float(kWeight4, w141[0]),
            ),
        ),
    ];
    let w157: [f32; 2] = [
        add_float(
            w117[0],
            sub_float(mul_float(kWeight3, w141[0]), mul_float(kWeight4, w141[1])),
        ),
        add_float(
            w117[1],
            add_float(mul_float(kWeight3, w141[1]), mul_float(kWeight4, w141[0])),
        ),
    ];
    store_float(
        output.offset((0 * stride) as isize),
        add_float(w78[0], w142[0]),
    );
    store_float(
        output.offset((1 * stride) as isize),
        add_float(
            w80[0],
            add_float(mul_float(kWeight5, w144[0]), mul_float(kWeight6, w144[1])),
        ),
    );
    store_float(
        output.offset((2 * stride) as isize),
        add_float(
            w82[0],
            add_float(mul_float(kWeight3, w146[0]), mul_float(kWeight4, w146[1])),
        ),
    );
    store_float(
        output.offset((3 * stride) as isize),
        add_float(
            w84[0],
            add_float(mul_float(kWeight7, w148[0]), mul_float(kWeight8, w148[1])),
        ),
    );
    store_float(
        output.offset((4 * stride) as isize),
        add_float(w86[0], mul_float(kWeight2, add_float(w150[0], w150[1]))),
    );
    store_float(
        output.offset((5 * stride) as isize),
        add_float(
            w88[0],
            add_float(mul_float(kWeight8, w152[0]), mul_float(kWeight7, w152[1])),
        ),
    );
    store_float(
        output.offset((6 * stride) as isize),
        add_float(
            w90[0],
            add_float(mul_float(kWeight4, w154[0]), mul_float(kWeight3, w154[1])),
        ),
    );
    store_float(
        output.offset((7 * stride) as isize),
        add_float(
            w92[0],
            add_float(mul_float(kWeight6, w156[0]), mul_float(kWeight5, w156[1])),
        ),
    );
    store_float(
        output.offset((8 * stride) as isize),
        add_float(w79[0], w143[1]),
    );
    store_float(
        output.offset((9 * stride) as isize),
        sub_float(
            w81[0],
            sub_float(mul_float(kWeight6, w145[0]), mul_float(kWeight5, w145[1])),
        ),
    );
    store_float(
        output.offset((10 * stride) as isize),
        sub_float(
            w83[0],
            sub_float(mul_float(kWeight4, w147[0]), mul_float(kWeight3, w147[1])),
        ),
    );
    store_float(
        output.offset((11 * stride) as isize),
        sub_float(
            w85[0],
            sub_float(mul_float(kWeight8, w149[0]), mul_float(kWeight7, w149[1])),
        ),
    );
    store_float(
        output.offset((12 * stride) as isize),
        sub_float(w87[0], mul_float(kWeight2, sub_float(w151[0], w151[1]))),
    );
    store_float(
        output.offset((13 * stride) as isize),
        sub_float(
            w89[0],
            sub_float(mul_float(kWeight7, w153[0]), mul_float(kWeight8, w153[1])),
        ),
    );
    store_float(
        output.offset((14 * stride) as isize),
        sub_float(
            w91[0],
            sub_float(mul_float(kWeight3, w155[0]), mul_float(kWeight4, w155[1])),
        ),
    );
    store_float(
        output.offset((15 * stride) as isize),
        sub_float(
            w93[0],
            sub_float(mul_float(kWeight5, w157[0]), mul_float(kWeight6, w157[1])),
        ),
    );
    store_float(
        output.offset((16 * stride) as isize),
        sub_float(w78[0], w142[0]),
    );
    store_float(
        output.offset((17 * stride) as isize),
        add_float(
            w80[0],
            sub_float(
                sub_float(kWeight0, mul_float(kWeight5, w144[0])),
                mul_float(kWeight6, w144[1]),
            ),
        ),
    );
    store_float(
        output.offset((18 * stride) as isize),
        add_float(
            w82[0],
            sub_float(
                sub_float(kWeight0, mul_float(kWeight3, w146[0])),
                mul_float(kWeight4, w146[1]),
            ),
        ),
    );
    store_float(
        output.offset((19 * stride) as isize),
        add_float(
            w84[0],
            sub_float(
                sub_float(kWeight0, mul_float(kWeight7, w148[0])),
                mul_float(kWeight8, w148[1]),
            ),
        ),
    );
    store_float(
        output.offset((20 * stride) as isize),
        add_float(
            w86[0],
            sub_float(
                sub_float(kWeight0, mul_float(kWeight2, w150[0])),
                mul_float(kWeight2, w150[1]),
            ),
        ),
    );
    store_float(
        output.offset((21 * stride) as isize),
        add_float(
            w88[0],
            sub_float(
                sub_float(kWeight0, mul_float(kWeight8, w152[0])),
                mul_float(kWeight7, w152[1]),
            ),
        ),
    );
    store_float(
        output.offset((22 * stride) as isize),
        add_float(
            w90[0],
            sub_float(
                sub_float(kWeight0, mul_float(kWeight4, w154[0])),
                mul_float(kWeight3, w154[1]),
            ),
        ),
    );
    store_float(
        output.offset((23 * stride) as isize),
        add_float(
            w92[0],
            sub_float(
                sub_float(kWeight0, mul_float(kWeight6, w156[0])),
                mul_float(kWeight5, w156[1]),
            ),
        ),
    );
    store_float(
        output.offset((24 * stride) as isize),
        sub_float(w79[0], w143[1]),
    );
    store_float(
        output.offset((25 * stride) as isize),
        add_float(
            w81[0],
            sub_float(mul_float(kWeight6, w145[0]), mul_float(kWeight5, w145[1])),
        ),
    );
    store_float(
        output.offset((26 * stride) as isize),
        add_float(
            w83[0],
            sub_float(mul_float(kWeight4, w147[0]), mul_float(kWeight3, w147[1])),
        ),
    );
    store_float(
        output.offset((27 * stride) as isize),
        add_float(
            w85[0],
            sub_float(mul_float(kWeight8, w149[0]), mul_float(kWeight7, w149[1])),
        ),
    );
    store_float(
        output.offset((28 * stride) as isize),
        add_float(w87[0], mul_float(kWeight2, sub_float(w151[0], w151[1]))),
    );
    store_float(
        output.offset((29 * stride) as isize),
        add_float(
            w89[0],
            sub_float(mul_float(kWeight7, w153[0]), mul_float(kWeight8, w153[1])),
        ),
    );
    store_float(
        output.offset((30 * stride) as isize),
        add_float(
            w91[0],
            sub_float(mul_float(kWeight3, w155[0]), mul_float(kWeight4, w155[1])),
        ),
    );
    store_float(
        output.offset((31 * stride) as isize),
        add_float(
            w93[0],
            sub_float(mul_float(kWeight5, w157[0]), mul_float(kWeight6, w157[1])),
        ),
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_ifft2x2_float_c")]
pub unsafe extern "C-unwind" fn aom_ifft2x2_float_c(
    input: *const f32,
    temp: *mut f32,
    output: *mut f32,
) {
    aom_ifft_2d_gen(
        input,
        temp,
        output,
        2,
        Some(aom_fft1d_2_float),
        Some(aom_fft1d_2_float),
        Some(aom_ifft1d_2_float),
        Some(simple_transpose),
        1,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_ifft4x4_float_c")]
pub unsafe extern "C-unwind" fn aom_ifft4x4_float_c(
    input: *const f32,
    temp: *mut f32,
    output: *mut f32,
) {
    aom_ifft_2d_gen(
        input,
        temp,
        output,
        4,
        Some(aom_fft1d_4_float),
        Some(aom_fft1d_4_float),
        Some(aom_ifft1d_4_float),
        Some(simple_transpose),
        1,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_ifft8x8_float_c")]
pub unsafe extern "C-unwind" fn aom_ifft8x8_float_c(
    input: *const f32,
    temp: *mut f32,
    output: *mut f32,
) {
    aom_ifft_2d_gen(
        input,
        temp,
        output,
        8,
        Some(aom_fft1d_8_float),
        Some(aom_fft1d_8_float),
        Some(aom_ifft1d_8_float),
        Some(simple_transpose),
        1,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_ifft16x16_float_c")]
pub unsafe extern "C-unwind" fn aom_ifft16x16_float_c(
    input: *const f32,
    temp: *mut f32,
    output: *mut f32,
) {
    aom_ifft_2d_gen(
        input,
        temp,
        output,
        16,
        Some(aom_fft1d_16_float),
        Some(aom_fft1d_16_float),
        Some(aom_ifft1d_16_float),
        Some(simple_transpose),
        1,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_ifft32x32_float_c")]
pub unsafe extern "C-unwind" fn aom_ifft32x32_float_c(
    input: *const f32,
    temp: *mut f32,
    output: *mut f32,
) {
    aom_ifft_2d_gen(
        input,
        temp,
        output,
        32,
        Some(aom_fft1d_32_float),
        Some(aom_fft1d_32_float),
        Some(aom_ifft1d_32_float),
        Some(simple_transpose),
        1,
    );
}
