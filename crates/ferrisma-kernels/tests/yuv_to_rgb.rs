//! Differential and boundary tests for `Kernels::yuv_u8_to_rgb_u8_row` and
//! `yuv_u16_to_rgb_u16_row` across every available ISA level (`Scalar`, `Neon`,
//! `Avx2`, `Avx512`). `ferrisma-avif-read` compares the same kernels with the
//! libavif port itself.

#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    clippy::many_single_char_names,
    clippy::similar_names
)]

use ferrisma_kernels::{IsaLevel, KernelError, Kernels, YuvChroma, YuvRow, YuvToRgbParams};

const CHROMAS: [YuvChroma; 3] = [YuvChroma::Yuv444, YuvChroma::Yuv422, YuvChroma::Yuv420];
/// `(Kr, Kb)` of BT.601, BT.709, BT.2020 NCL, FCC, and SMPTE 240M.
const MATRICES: [(f32, f32); 5] = [
    (0.299, 0.114),
    (0.2126, 0.0722),
    (0.2627, 0.0593),
    (0.30, 0.11),
    (0.212, 0.087),
];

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
    (kr, kb): (f32, f32),
    depth: u8,
    full_range: bool,
    chroma: YuvChroma,
    channels: u8,
) -> YuvToRgbParams {
    let yuv_max = ((1_u32 << depth) - 1) as u16;
    let limited = |code: u32| (code << (depth - 8)) as f32;
    let (range_y, bias_y, range_uv) = if full_range {
        (f32::from(yuv_max), 0.0, f32::from(yuv_max))
    } else {
        (limited(219), limited(16), limited(224))
    };
    YuvToRgbParams {
        kr,
        kg: 1.0_f32 - kr - kb,
        kb,
        range_y,
        bias_y,
        range_uv,
        bias_uv: (1_u32 << (depth - 1)) as f32,
        yuv_max,
        rgb_max: if depth == 8 { 255 } else { u16::MAX },
        chroma,
        channels,
    }
}

/// Independent textbook translation of `avifImageYUV8ToRGB8Color` and
/// `avifImageYUV16ToRGB16Color`, including their `[0, 1]` clamp before scaling.
fn reference_pixel(p: &YuvToRgbParams, y: u16, u: u16, v: u16) -> [u16; 3] {
    let max = f32::from(p.rgb_max);
    let luma = (f32::from(y.min(p.yuv_max)) - p.bias_y) / p.range_y;
    let cb = (f32::from(u.min(p.yuv_max)) - p.bias_uv) / p.range_uv;
    let cr = (f32::from(v.min(p.yuv_max)) - p.bias_uv) / p.range_uv;
    let r = luma + 2.0_f32 * (1.0_f32 - p.kr) * cr;
    let b = luma + 2.0_f32 * (1.0_f32 - p.kb) * cb;
    let g = luma - 2.0_f32 * (p.kr * (1.0_f32 - p.kr) * cr + p.kb * (1.0_f32 - p.kb) * cb) / p.kg;
    [r, g, b].map(|c| (0.5_f32 + c.clamp(0.0, 1.0) * max) as u16)
}

fn reference_alpha(p: &YuvToRgbParams, a: u16) -> u16 {
    let max = f32::from(p.rgb_max);
    ((0.5_f32 + f32::from(a) / f32::from(p.yuv_max) * max) as i32).min(i32::from(p.rgb_max)) as u16
}

struct Planes {
    y: Vec<u16>,
    u: Vec<u16>,
    v: Vec<u16>,
    alpha: Vec<u16>,
    y_stride: usize,
    c_stride: usize,
    alpha_stride: usize,
    width: usize,
    height: usize,
}

impl Planes {
    /// Random codes in `0..=limit` with corner codes mixed in; strides are not
    /// tight and the padding holds the same kind of codes.
    fn random(rng: &mut Rng, chroma: YuvChroma, width: usize, height: usize, limit: u16) -> Self {
        let (cw, ch) = match chroma {
            YuvChroma::Yuv444 => (width, height),
            YuvChroma::Yuv422 => (width.div_ceil(2), height),
            YuvChroma::Yuv420 => (width.div_ceil(2), height.div_ceil(2)),
        };
        let mut plane = |len: usize| -> Vec<u16> {
            (0..len)
                .map(|_| {
                    let bits = rng.next();
                    match bits & 15 {
                        0 => 0,
                        1 => limit,
                        2 => limit / 2,
                        3 => limit / 2 + 1,
                        _ => ((bits >> 8) % (u64::from(limit) + 1)) as u16,
                    }
                })
                .collect()
        };
        let (y_stride, c_stride, alpha_stride) = (width + 5, cw + 3, width + 1);
        Self {
            y: plane(y_stride * height),
            u: plane(c_stride * ch),
            v: plane(c_stride * ch),
            alpha: plane(alpha_stride * height),
            y_stride,
            c_stride,
            alpha_stride,
            width,
            height,
        }
    }

    fn reference(&self, p: &YuvToRgbParams, with_alpha: bool, stride: usize, pad: u16) -> Vec<u16> {
        let channels = usize::from(p.channels);
        let shift_x = usize::from(p.chroma != YuvChroma::Yuv444);
        let shift_y = usize::from(p.chroma == YuvChroma::Yuv420);
        let mut out = vec![pad; stride * self.height];
        for row in 0..self.height {
            for x in 0..self.width {
                let c = (row >> shift_y) * self.c_stride + (x >> shift_x);
                let rgb = reference_pixel(p, self.y[row * self.y_stride + x], self.u[c], self.v[c]);
                let at = row * stride + x * channels;
                out[at..at + 3].copy_from_slice(&rgb);
                if channels == 4 {
                    out[at + 3] = if with_alpha {
                        reference_alpha(p, self.alpha[row * self.alpha_stride + x])
                    } else {
                        p.rgb_max
                    };
                }
            }
        }
        out
    }
}

/// The active samples of one row of `planes`.
fn row_of<'a, T>(
    p: &YuvToRgbParams,
    planes: &Planes,
    [y, u, v, alpha]: [&'a [T]; 4],
    with_alpha: bool,
    row: usize,
) -> YuvRow<'a, T> {
    let width = planes.width;
    let chroma_width = width.div_ceil(if p.chroma == YuvChroma::Yuv444 { 1 } else { 2 });
    let luma_at = row * planes.y_stride;
    let chroma_at = (row >> usize::from(p.chroma == YuvChroma::Yuv420)) * planes.c_stride;
    let alpha_at = row * planes.alpha_stride;
    YuvRow {
        y: &y[luma_at..luma_at + width],
        u: &u[chroma_at..chroma_at + chroma_width],
        v: &v[chroma_at..chroma_at + chroma_width],
        alpha: with_alpha.then(|| &alpha[alpha_at..alpha_at + width]),
    }
}

fn convert(
    kernels: &Kernels,
    p: &YuvToRgbParams,
    planes: &Planes,
    with_alpha: bool,
    stride: usize,
    pad: u16,
) -> Vec<u16> {
    let mut out = vec![pad; stride * planes.height];
    let active = planes.width * usize::from(p.channels);
    if p.yuv_max == 255 {
        let narrow = |v: &[u16]| v.iter().map(|&s| s as u8).collect::<Vec<u8>>();
        let [y, u, v, a] = [&planes.y, &planes.u, &planes.v, &planes.alpha].map(|p| narrow(p));
        let mut bytes = narrow(&out);
        for (row, out) in bytes.chunks_exact_mut(stride).enumerate() {
            let src = row_of(p, planes, [&y, &u, &v, &a], with_alpha, row);
            kernels
                .yuv_u8_to_rgb_u8_row(p, src, &mut out[..active])
                .unwrap();
        }
        out = bytes.into_iter().map(u16::from).collect();
    } else {
        let samples = [&planes.y, &planes.u, &planes.v, &planes.alpha].map(Vec::as_slice);
        for (row, out) in out.chunks_exact_mut(stride).enumerate() {
            let src = row_of(p, planes, samples, with_alpha, row);
            kernels
                .yuv_u16_to_rgb_u16_row(p, src, &mut out[..active])
                .unwrap();
        }
    }
    out
}

/// Every matrix, range, chroma layout, depth, channel count, and alpha mode at
/// widths around each vector block boundary, with odd and even dimensions.
#[test]
fn every_level_matches_the_reference_bit_for_bit() {
    let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
    let sizes = [
        (1, 1),
        (2, 3),
        (7, 2),
        (15, 5),
        (16, 4),
        (17, 3),
        (31, 2),
        (32, 5),
        (33, 4),
        (63, 3),
        (64, 2),
        (65, 7),
        (130, 5),
    ];
    for kernels in Kernels::available() {
        let level = kernels.level();
        for matrix in MATRICES {
            for full_range in [false, true] {
                for depth in [8_u8, 10, 12] {
                    for chroma in CHROMAS {
                        for (channels, with_alpha) in [(3_u8, false), (4, false), (4, true)] {
                            let p = params_for(matrix, depth, full_range, chroma, channels);
                            for (width, height) in sizes {
                                let planes =
                                    Planes::random(&mut rng, chroma, width, height, p.yuv_max);
                                let stride = width * usize::from(channels) + 7;
                                let expected = planes.reference(&p, with_alpha, stride, 171);
                                let actual =
                                    convert(&kernels, &p, &planes, with_alpha, stride, 171);
                                assert!(
                                    actual == expected,
                                    "{level} {p:?} alpha={with_alpha} {width}x{height}"
                                );
                            }
                        }
                    }
                }
            }
        }
    }
}

/// Every luma and Cb code against Cr codes over the whole axis, so all rounding
/// boundaries of the 8-bit luma and blue paths are covered.
#[test]
fn eight_bit_code_grid_matches_the_reference() {
    let cr_codes = [0_u16, 1, 15, 16, 64, 127, 128, 129, 200, 240, 241, 255];
    let (width, height) = (256, 256);
    for (index, matrix) in MATRICES.into_iter().take(3).enumerate() {
        for full_range in [false, true] {
            let p = params_for(matrix, 8, full_range, YuvChroma::Yuv444, 3);
            for (turn, &cr) in cr_codes.iter().enumerate() {
                // Half of the grids sweep Cr instead, holding Cb.
                let swap = (turn + index) % 2 == 1;
                let ramp: Vec<u16> = (0..width * height).map(|i| (i / width) as u16).collect();
                let held = vec![cr; width * height];
                let planes = Planes {
                    y: (0..width * height).map(|i| (i % width) as u16).collect(),
                    u: if swap { held.clone() } else { ramp.clone() },
                    v: if swap { ramp } else { held },
                    alpha: Vec::new(),
                    y_stride: width,
                    c_stride: width,
                    alpha_stride: width,
                    width,
                    height,
                };
                let expected = planes.reference(&p, false, width * 3, 0);
                for kernels in Kernels::available() {
                    let level = kernels.level();
                    assert!(
                        convert(&kernels, &p, &planes, false, width * 3, 0) == expected,
                        "{level} {p:?} cr={cr} swap={swap}"
                    );
                }
            }
        }
    }
}

/// Codes above the depth's maximum: color clamps the code, alpha clamps the
/// result, as in the original. `u16::MAX` is the worst case a plane can hold.
#[test]
fn out_of_range_codes_clamp_like_the_original() {
    let mut rng = Rng(0xD1B5_4A32_D192_ED03);
    for kernels in Kernels::available() {
        let level = kernels.level();
        for depth in [10_u8, 12] {
            for chroma in CHROMAS {
                let p = params_for(MATRICES[1], depth, false, chroma, 4);
                let planes = Planes::random(&mut rng, chroma, 77, 5, u16::MAX);
                let expected = planes.reference(&p, true, 77 * 4, 0);
                let actual = convert(&kernels, &p, &planes, true, 77 * 4, 0);
                assert!(actual == expected, "{level} {depth} {chroma:?}");
            }
        }
    }
}

/// Eight-bit alpha is copied by the original; the kernel's rounding must be the
/// identity on every code.
#[test]
fn eight_bit_alpha_is_the_identity() {
    let p = params_for(MATRICES[0], 8, true, YuvChroma::Yuv444, 4);
    for code in 0..=255 {
        assert_eq!(reference_alpha(&p, code), code);
    }
}

#[test]
fn invalid_shapes_and_params_are_rejected() {
    let kernels = Kernels::with_ceiling(IsaLevel::Avx512);
    let good = params_for(MATRICES[1], 8, false, YuvChroma::Yuv420, 3);
    let plane = [128_u8; 64];
    let run = |p: &YuvToRgbParams, [y, u, v]: [usize; 3], alpha: Option<usize>, out: usize| {
        let src = YuvRow {
            y: &plane[..y],
            u: &plane[..u],
            v: &plane[..v],
            alpha: alpha.map(|len| &plane[..len]),
        };
        kernels.yuv_u8_to_rgb_u8_row(p, src, &mut vec![0_u8; out])
    };
    assert_eq!(run(&good, [5, 3, 3], None, 15), Ok(()));
    let rgba = YuvToRgbParams {
        channels: 4,
        ..good
    };
    assert_eq!(run(&rgba, [5, 3, 3], Some(5), 20), Ok(()));
    for (p, planes, alpha, out) in [
        (&good, [5, 2, 3], None, 15),
        (&good, [5, 3, 2], None, 15),
        (&good, [5, 4, 3], None, 15),
        (&good, [5, 3, 5], None, 15),
        (&good, [6, 3, 3], None, 15),
        (&good, [5, 3, 3], None, 14),
        (&good, [5, 3, 3], None, 16),
        (&rgba, [5, 3, 3], Some(4), 20),
        (&rgba, [5, 3, 3], Some(6), 20),
        // Three-channel output must not drop an alpha plane silently.
        (&good, [5, 3, 3], Some(5), 15),
    ] {
        assert_eq!(
            run(p, planes, alpha, out),
            Err(KernelError::LengthMismatch),
            "{planes:?} {alpha:?} {out}"
        );
    }
    for bad in [
        YuvToRgbParams {
            channels: 2,
            ..good
        },
        YuvToRgbParams { yuv_max: 0, ..good },
        // `u8` samples are not clamped, so a smaller maximum is refused.
        YuvToRgbParams { yuv_max: 1, ..good },
        YuvToRgbParams {
            yuv_max: 254,
            ..good
        },
        YuvToRgbParams {
            yuv_max: 256,
            ..good
        },
        YuvToRgbParams {
            rgb_max: 256,
            ..good
        },
    ] {
        assert_eq!(
            run(&bad, [5, 3, 3], None, 15),
            Err(KernelError::LengthMismatch)
        );
    }
    for bad in [
        YuvToRgbParams { kg: 0.0, ..good },
        YuvToRgbParams {
            kr: f32::NAN,
            ..good
        },
        YuvToRgbParams {
            kb: f32::INFINITY,
            ..good
        },
        YuvToRgbParams {
            range_y: 0.0,
            ..good
        },
        YuvToRgbParams {
            range_uv: f32::NAN,
            ..good
        },
        YuvToRgbParams {
            bias_y: f32::MAX,
            ..good
        },
    ] {
        assert_eq!(
            run(&bad, [5, 3, 3], None, 15),
            Err(KernelError::NonFiniteSample)
        );
    }
}

/// The `u16` kernel honors any nonzero maximum, also below 255.
#[test]
fn sixteen_bit_maxima_clamp_codes() {
    let mut rng = Rng(0xA076_1D64_78BD_642F);
    for kernels in Kernels::available() {
        for yuv_max in [1_u16, 200, 254, 1023, u16::MAX] {
            let p = YuvToRgbParams {
                yuv_max,
                ..params_for(MATRICES[1], 10, true, YuvChroma::Yuv422, 4)
            };
            let planes = Planes::random(&mut rng, p.chroma, 77, 3, u16::MAX);
            assert!(
                convert(&kernels, &p, &planes, true, 77 * 4, 0)
                    == planes.reference(&p, true, 77 * 4, 0),
                "{} {yuv_max}",
                kernels.level()
            );
        }
    }
    let p = YuvToRgbParams {
        yuv_max: 0,
        ..params_for(MATRICES[1], 10, true, YuvChroma::Yuv444, 3)
    };
    let row = YuvRow {
        y: &[0],
        u: &[0],
        v: &[0],
        alpha: None,
    };
    assert_eq!(
        Kernels::best().yuv_u16_to_rgb_u16_row(&p, row, &mut [0; 3]),
        Err(KernelError::LengthMismatch)
    );
}

#[test]
fn empty_rows_are_accepted() {
    for chroma in CHROMAS {
        let p = params_for(MATRICES[0], 10, true, chroma, 4);
        let row = YuvRow {
            y: &[],
            u: &[],
            v: &[],
            alpha: None,
        };
        Kernels::best()
            .yuv_u16_to_rgb_u16_row(&p, row, &mut [])
            .unwrap();
    }
}
