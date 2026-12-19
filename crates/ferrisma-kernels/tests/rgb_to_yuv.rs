//! Differential and boundary tests for `Kernels::rgb_u8_to_yuv_u8`,
//! `rgb_u8_to_yuv_u16`, and `rgb_u16_to_yuv_u16` across every available ISA
//! level (`Scalar`, `Neon`, `Avx2`, `Avx512`).

#![allow(
    unsafe_code,
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    clippy::many_single_char_names,
    clippy::needless_range_loop,
    clippy::too_many_lines
)]

use std::mem::MaybeUninit;

use ferrisma_kernels::{
    IsaLevel, KernelError, Kernels, RgbPlane, RgbToYuvParams, YuvChroma, YuvPlanesMut,
};

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
}

fn params_for(
    kr: f32,
    kb: f32,
    rgb_depth: u8,
    yuv_depth: u8,
    full_range: bool,
    chroma: YuvChroma,
    channels: u8,
) -> RgbToYuvParams {
    let yuv_max = ((1_u32 << yuv_depth) - 1) as u16;
    let rgb_max = ((1_u32 << rgb_depth) - 1) as f32;
    let (range_y, bias_y, range_uv) = if full_range {
        (f32::from(yuv_max), 0.0_f32, f32::from(yuv_max))
    } else {
        (
            (219_u32 << (yuv_depth - 8)) as f32,
            (16_u32 << (yuv_depth - 8)) as f32,
            (224_u32 << (yuv_depth - 8)) as f32,
        )
    };
    let bias_uv = (1_u32 << (yuv_depth - 1)) as f32;
    RgbToYuvParams {
        kr,
        kg: 1.0_f32 - kr - kb,
        kb,
        rgb_max,
        range_y,
        bias_y,
        range_uv,
        bias_uv,
        yuv_max,
        chroma,
        channels,
    }
}

/// Independent textbook translation of `libavif`'s `avifImageRGBToYUV` 2x2
/// block loop (`codecs/libavif-rs/src/reformat.rs:859-1280`).
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn reference_rgb_to_yuv<S: Copy + Into<u32>>(
    params: &RgbToYuvParams,
    src: &[S],
    src_stride: usize,
    width: usize,
    height: usize,
) -> (Vec<u16>, Vec<u16>, Vec<u16>) {
    let ch = usize::from(params.channels);
    let (cw, ch_h) = match params.chroma {
        YuvChroma::Yuv444 => (width, height),
        YuvChroma::Yuv422 => (width.div_ceil(2), height),
        YuvChroma::Yuv420 => (width.div_ceil(2), height.div_ceil(2)),
    };
    let mut y_plane = vec![0_u16; width * height];
    let mut u_plane = vec![0_u16; cw * ch_h];
    let mut v_plane = vec![0_u16; cw * ch_h];

    let quant_y = |v: f32| -> u16 {
        let u = (v * params.range_y + params.bias_y + 0.5_f32).floor() as i32;
        u.clamp(0, i32::from(params.yuv_max)) as u16
    };
    let quant_uv = |v: f32| -> u16 {
        let u = (v * params.range_uv + params.bias_uv + 0.5_f32).floor() as i32;
        u.clamp(0, i32::from(params.yuv_max)) as u16
    };

    let mut outer_j = 0;
    while outer_j < height {
        let mut outer_i = 0;
        while outer_i < width {
            let block_w = if outer_i + 1 >= width { 1 } else { 2 };
            let block_h = if outer_j + 1 >= height { 1 } else { 2 };
            let mut yuv_block = [[(0.0_f32, 0.0_f32, 0.0_f32); 2]; 2];
            for bj in 0..block_h {
                for bi in 0..block_w {
                    let i = outer_i + bi;
                    let j = outer_j + bj;
                    let base = j * src_stride + i * ch;
                    let r = src[base].into() as f32 / params.rgb_max;
                    let g = src[base + 1].into() as f32 / params.rgb_max;
                    let b = src[base + 2].into() as f32 / params.rgb_max;
                    let y = params.kr * r + params.kg * g + params.kb * b;
                    let u = (b - y) / (2.0_f32 * (1.0_f32 - params.kb));
                    let v = (r - y) / (2.0_f32 * (1.0_f32 - params.kr));
                    yuv_block[bi][bj] = (y, u, v);
                    y_plane[j * width + i] = quant_y(y);
                    if params.chroma == YuvChroma::Yuv444 {
                        u_plane[j * cw + i] = quant_uv(u);
                        v_plane[j * cw + i] = quant_uv(v);
                    }
                }
            }
            match params.chroma {
                YuvChroma::Yuv444 => {}
                YuvChroma::Yuv420 => {
                    let mut sum_u = 0.0_f32;
                    let mut sum_v = 0.0_f32;
                    for bj in 0..block_h {
                        for bi in 0..block_w {
                            sum_u += yuv_block[bi][bj].1;
                            sum_v += yuv_block[bi][bj].2;
                        }
                    }
                    let total = (block_w * block_h) as f32;
                    let ui = outer_i >> 1;
                    let uj = outer_j >> 1;
                    u_plane[uj * cw + ui] = quant_uv(sum_u / total);
                    v_plane[uj * cw + ui] = quant_uv(sum_v / total);
                }
                YuvChroma::Yuv422 => {
                    for bj in 0..block_h {
                        let mut sum_u = 0.0_f32;
                        let mut sum_v = 0.0_f32;
                        for bi in 0..block_w {
                            sum_u += yuv_block[bi][bj].1;
                            sum_v += yuv_block[bi][bj].2;
                        }
                        let total = block_w as f32;
                        let ui = outer_i >> 1;
                        let uj = outer_j + bj;
                        u_plane[uj * cw + ui] = quant_uv(sum_u / total);
                        v_plane[uj * cw + ui] = quant_uv(sum_v / total);
                    }
                }
            }
            outer_i += 2;
        }
        outer_j += 2;
    }
    (y_plane, u_plane, v_plane)
}

#[test]
fn rgb_u8_to_yuv_u8_matches_reference_at_every_level() {
    let available = Kernels::available();
    let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
    let matrices = [
        (0.299_f32, 0.114_f32),   // BT.601
        (0.2126_f32, 0.0722_f32), // BT.709
        (0.2627_f32, 0.0593_f32), // BT.2020
    ];
    let dims = [
        (0, 0),
        (1, 1),
        (1, 3),
        (3, 1),
        (2, 2),
        (7, 5),
        (8, 8),
        (9, 7),
        (15, 9),
        (16, 4),
        (17, 5),
        (31, 7),
        (33, 6),
        (65, 5),
    ];

    for &(kr, kb) in &matrices {
        for full_range in [true, false] {
            for chroma in [YuvChroma::Yuv444, YuvChroma::Yuv422, YuvChroma::Yuv420] {
                for channels in [3_u8, 4_u8] {
                    let params = params_for(kr, kb, 8, 8, full_range, chroma, channels);
                    for &(w, h) in &dims {
                        let ch = usize::from(channels);
                        let src_stride = w * ch + 5; // non-tight stride
                        let mut src = vec![0xA5_u8; h * src_stride];
                        for row in 0..h {
                            for x in 0..w * ch {
                                src[row * src_stride + x] = (rng.next() & 0xFF) as u8;
                            }
                        }
                        let (ref_y, ref_u, ref_v) =
                            reference_rgb_to_yuv(&params, &src, src_stride, w, h);
                        let (cw, ch_h) = match chroma {
                            YuvChroma::Yuv444 => (w, h),
                            YuvChroma::Yuv422 => (w.div_ceil(2), h),
                            YuvChroma::Yuv420 => (w.div_ceil(2), h.div_ceil(2)),
                        };
                        let y_stride = w + 3;
                        let u_stride = cw + 5;
                        let v_stride = cw + 7;

                        for kernels in &available {
                            let mut y = vec![MaybeUninit::new(0x5A_u8); h * y_stride];
                            let mut u = vec![MaybeUninit::new(0x5A_u8); ch_h * u_stride];
                            let mut v = vec![MaybeUninit::new(0x5A_u8); ch_h * v_stride];
                            kernels
                                .rgb_u8_to_yuv_u8(
                                    &params,
                                    RgbPlane {
                                        data: &src,
                                        stride: src_stride,
                                        width: w,
                                        height: h,
                                    },
                                    YuvPlanesMut {
                                        y: &mut y,
                                        y_stride,
                                        u: &mut u,
                                        u_stride,
                                        v: &mut v,
                                        v_stride,
                                    },
                                )
                                .unwrap();
                            for row in 0..h {
                                for x in 0..w {
                                    // SAFETY: every pixel in `0..w` was initialized by the kernel.
                                    let got = unsafe { y[row * y_stride + x].assume_init() };
                                    assert_eq!(
                                        u16::from(got),
                                        ref_y[row * w + x],
                                        "Y mismatch level={} {w}x{h} {chroma:?} ch={channels} full={full_range} at ({x},{row})",
                                        kernels.level()
                                    );
                                }
                                for pad in w..y_stride {
                                    // SAFETY: padding slots were initialized with sentinel `0x5A`.
                                    let got = unsafe { y[row * y_stride + pad].assume_init() };
                                    assert_eq!(got, 0x5A, "Y padding touched");
                                }
                            }
                            for row in 0..ch_h {
                                for x in 0..cw {
                                    // SAFETY: every chroma pixel in `0..cw` was initialized by the kernel.
                                    let got_u = unsafe { u[row * u_stride + x].assume_init() };
                                    // SAFETY: every chroma pixel in `0..cw` was initialized by the kernel.
                                    let got_v = unsafe { v[row * v_stride + x].assume_init() };
                                    assert_eq!(
                                        u16::from(got_u),
                                        ref_u[row * cw + x],
                                        "U mismatch level={} {w}x{h} {chroma:?} ch={channels} full={full_range} at ({x},{row})",
                                        kernels.level()
                                    );
                                    assert_eq!(
                                        u16::from(got_v),
                                        ref_v[row * cw + x],
                                        "V mismatch level={} {w}x{h} {chroma:?} ch={channels} full={full_range} at ({x},{row})",
                                        kernels.level()
                                    );
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn rgb_u8_and_u16_to_yuv_u16_match_reference_at_every_level() {
    let available = Kernels::available();
    let mut rng = Rng(0xD1B5_4A32_D192_ED03);
    let matrices = [
        (0.299_f32, 0.114_f32),
        (0.2126_f32, 0.0722_f32),
        (0.2627_f32, 0.0593_f32),
    ];
    let dims = [(1, 1), (3, 3), (8, 4), (17, 5), (33, 6)];

    for &(kr, kb) in &matrices {
        for yuv_depth in [10_u8, 12_u8] {
            for full_range in [true, false] {
                for chroma in [YuvChroma::Yuv444, YuvChroma::Yuv422, YuvChroma::Yuv420] {
                    for channels in [3_u8, 4_u8] {
                        let ch = usize::from(channels);
                        // 8-bit RGB -> 10/12-bit YUV
                        let p8 = params_for(kr, kb, 8, yuv_depth, full_range, chroma, channels);
                        // 10/12-bit RGB -> 10/12-bit YUV
                        let p16 =
                            params_for(kr, kb, yuv_depth, yuv_depth, full_range, chroma, channels);
                        let max_sample = (1_u64 << yuv_depth) - 1;

                        for &(w, h) in &dims {
                            let src_stride = w * ch + 3;
                            let src8: Vec<u8> = (0..h * src_stride)
                                .map(|_| (rng.next() & 0xFF) as u8)
                                .collect();
                            let src16: Vec<u16> = (0..h * src_stride)
                                .map(|_| (rng.next() & max_sample) as u16)
                                .collect();
                            let (ref8_y, ref8_u, ref8_v) =
                                reference_rgb_to_yuv(&p8, &src8, src_stride, w, h);
                            let (ref16_y, ref16_u, ref16_v) =
                                reference_rgb_to_yuv(&p16, &src16, src_stride, w, h);

                            let (cw, ch_h) = match chroma {
                                YuvChroma::Yuv444 => (w, h),
                                YuvChroma::Yuv422 => (w.div_ceil(2), h),
                                YuvChroma::Yuv420 => (w.div_ceil(2), h.div_ceil(2)),
                            };
                            let y_stride = w + 2;
                            let uv_stride = cw + 3;

                            for kernels in &available {
                                let mut y = vec![MaybeUninit::new(0xBEEF_u16); h * y_stride];
                                let mut u = vec![MaybeUninit::new(0xBEEF_u16); ch_h * uv_stride];
                                let mut v = vec![MaybeUninit::new(0xBEEF_u16); ch_h * uv_stride];
                                kernels
                                    .rgb_u8_to_yuv_u16(
                                        &p8,
                                        RgbPlane {
                                            data: &src8,
                                            stride: src_stride,
                                            width: w,
                                            height: h,
                                        },
                                        YuvPlanesMut {
                                            y: &mut y,
                                            y_stride,
                                            u: &mut u,
                                            u_stride: uv_stride,
                                            v: &mut v,
                                            v_stride: uv_stride,
                                        },
                                    )
                                    .unwrap();
                                for row in 0..h {
                                    let got: Vec<u16> = y[row * y_stride..row * y_stride + w]
                                        .iter()
                                        // SAFETY: initialized by `rgb_u8_to_yuv_u16`.
                                        .map(|s| unsafe { s.assume_init() })
                                        .collect();
                                    assert_eq!(
                                        got,
                                        &ref8_y[row * w..(row + 1) * w],
                                        "u8->u{yuv_depth} Y level={} {w}x{h} {chroma:?}",
                                        kernels.level()
                                    );
                                }
                                for row in 0..ch_h {
                                    let got_u: Vec<u16> = u[row * uv_stride..row * uv_stride + cw]
                                        .iter()
                                        // SAFETY: initialized by `rgb_u8_to_yuv_u16`.
                                        .map(|s| unsafe { s.assume_init() })
                                        .collect();
                                    let got_v: Vec<u16> = v[row * uv_stride..row * uv_stride + cw]
                                        .iter()
                                        // SAFETY: initialized by `rgb_u8_to_yuv_u16`.
                                        .map(|s| unsafe { s.assume_init() })
                                        .collect();
                                    assert_eq!(
                                        got_u,
                                        &ref8_u[row * cw..(row + 1) * cw],
                                        "u8->u{yuv_depth} U level={} {w}x{h} {chroma:?}",
                                        kernels.level()
                                    );
                                    assert_eq!(
                                        got_v,
                                        &ref8_v[row * cw..(row + 1) * cw],
                                        "u8->u{yuv_depth} V level={} {w}x{h} {chroma:?}",
                                        kernels.level()
                                    );
                                }

                                y.fill(MaybeUninit::new(0xBEEF));
                                u.fill(MaybeUninit::new(0xBEEF));
                                v.fill(MaybeUninit::new(0xBEEF));
                                kernels
                                    .rgb_u16_to_yuv_u16(
                                        &p16,
                                        RgbPlane {
                                            data: &src16,
                                            stride: src_stride,
                                            width: w,
                                            height: h,
                                        },
                                        YuvPlanesMut {
                                            y: &mut y,
                                            y_stride,
                                            u: &mut u,
                                            u_stride: uv_stride,
                                            v: &mut v,
                                            v_stride: uv_stride,
                                        },
                                    )
                                    .unwrap();
                                for row in 0..h {
                                    let got: Vec<u16> = y[row * y_stride..row * y_stride + w]
                                        .iter()
                                        // SAFETY: initialized by `rgb_u16_to_yuv_u16`.
                                        .map(|s| unsafe { s.assume_init() })
                                        .collect();
                                    assert_eq!(
                                        got,
                                        &ref16_y[row * w..(row + 1) * w],
                                        "u{yuv_depth}->u{yuv_depth} Y level={} {w}x{h} {chroma:?}",
                                        kernels.level()
                                    );
                                }
                                for row in 0..ch_h {
                                    let got_u: Vec<u16> = u[row * uv_stride..row * uv_stride + cw]
                                        .iter()
                                        // SAFETY: initialized by `rgb_u16_to_yuv_u16`.
                                        .map(|s| unsafe { s.assume_init() })
                                        .collect();
                                    let got_v: Vec<u16> = v[row * uv_stride..row * uv_stride + cw]
                                        .iter()
                                        // SAFETY: initialized by `rgb_u16_to_yuv_u16`.
                                        .map(|s| unsafe { s.assume_init() })
                                        .collect();
                                    assert_eq!(
                                        got_u,
                                        &ref16_u[row * cw..(row + 1) * cw],
                                        "u{yuv_depth}->u{yuv_depth} U level={} {w}x{h} {chroma:?}",
                                        kernels.level()
                                    );
                                    assert_eq!(
                                        got_v,
                                        &ref16_v[row * cw..(row + 1) * cw],
                                        "u{yuv_depth}->u{yuv_depth} V level={} {w}x{h} {chroma:?}",
                                        kernels.level()
                                    );
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn rgb_to_yuv_rejects_invalid_params_and_shapes() {
    let k = Kernels::for_level(IsaLevel::Scalar).unwrap();
    let valid = params_for(0.299, 0.114, 8, 8, true, YuvChroma::Yuv420, 4);
    let src = vec![0_u8; 4 * 4 * 4];
    let mut y = vec![MaybeUninit::uninit(); 16];
    let mut u = vec![MaybeUninit::uninit(); 4];
    let mut v = vec![MaybeUninit::uninit(); 4];

    let mut bad_ch = valid;
    bad_ch.channels = 2;
    assert_eq!(
        k.rgb_u8_to_yuv_u8(
            &bad_ch,
            RgbPlane {
                data: &src,
                stride: 16,
                width: 4,
                height: 4
            },
            YuvPlanesMut {
                y: &mut y,
                y_stride: 4,
                u: &mut u,
                u_stride: 2,
                v: &mut v,
                v_stride: 2
            },
        ),
        Err(KernelError::LengthMismatch)
    );

    let mut bad_max = valid;
    bad_max.yuv_max = 1023;
    assert_eq!(
        k.rgb_u8_to_yuv_u8(
            &bad_max,
            RgbPlane {
                data: &src,
                stride: 16,
                width: 4,
                height: 4
            },
            YuvPlanesMut {
                y: &mut y,
                y_stride: 4,
                u: &mut u,
                u_stride: 2,
                v: &mut v,
                v_stride: 2
            },
        ),
        Err(KernelError::LengthMismatch)
    );

    let mut bad_nan = valid;
    bad_nan.kr = f32::NAN;
    assert_eq!(
        k.rgb_u8_to_yuv_u8(
            &bad_nan,
            RgbPlane {
                data: &src,
                stride: 16,
                width: 4,
                height: 4
            },
            YuvPlanesMut {
                y: &mut y,
                y_stride: 4,
                u: &mut u,
                u_stride: 2,
                v: &mut v,
                v_stride: 2
            },
        ),
        Err(KernelError::NonFiniteSample)
    );

    let mut bad_kr = valid;
    bad_kr.kr = 1.0;
    assert_eq!(
        k.rgb_u8_to_yuv_u8(
            &bad_kr,
            RgbPlane {
                data: &src,
                stride: 16,
                width: 4,
                height: 4
            },
            YuvPlanesMut {
                y: &mut y,
                y_stride: 4,
                u: &mut u,
                u_stride: 2,
                v: &mut v,
                v_stride: 2
            },
        ),
        Err(KernelError::NonFiniteSample)
    );

    let short_u = &mut [MaybeUninit::uninit(); 3];
    assert_eq!(
        k.rgb_u8_to_yuv_u8(
            &valid,
            RgbPlane {
                data: &src,
                stride: 16,
                width: 4,
                height: 4
            },
            YuvPlanesMut {
                y: &mut y,
                y_stride: 4,
                u: short_u,
                u_stride: 2,
                v: &mut v,
                v_stride: 2
            },
        ),
        Err(KernelError::LengthMismatch)
    );
}
