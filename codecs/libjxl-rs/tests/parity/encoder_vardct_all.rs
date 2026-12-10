// Copyright (c) the JPEG XL Project Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license in LICENSE.

//! Differential parity suite for encoder step 7 (issue #112): VarDCT across
//! all efforts (`e1–e11`), all distances (`d0.1..d25`), Butteraugli diffmap,
//! Separable5, `enc_linalg`, `enc_optimize`, `enc_photon_noise`, dots, noise,
//! resampling (`2x/4x/8x`, `already_downsampled`, `ec_resampling`, `d >= 10`),
//! Gaborish/EPF overrides, `disable_perceptual_optimizations`,
//! `decoding_speed_tier`, `max_error_mode`, `manual_noise`,
//! `manual_xyb_factors`, `custom_splines`, and upstream `speed_tier_test`,
//! `jxl_test`, and `roundtrip_test` cases.

use crate::original_observations as cpp_oracle;
use jxl::jxl::base::rect::Rect;
use jxl::jxl::base::status::status_code;
use jxl::jxl::butteraugli::{ButteraugliParams, butteraugli_interface};
use jxl::jxl::cms::jxl_cms::get_default_cms;
use jxl::jxl::color_encoding_internal::ColorEncoding;
use jxl::jxl::common::SpeedTier;
use jxl::jxl::convolve::WeightsSeparable5;
use jxl::jxl::enc_convolve_separable5::separable5;
use jxl::jxl::enc_frame::FrameInfo;
use jxl::jxl::enc_frame_vardct::encode_frame;
use jxl::jxl::enc_linalg::{Matrix2x2, convert_to_diagonal};
use jxl::jxl::enc_optimize::{
    ObjectiveFunction, OptArray, optimize_with_scaled_conjugate_gradient_method,
};
use jxl::jxl::enc_params::CompressParams;
use jxl::jxl::enc_photon_noise::simulate_photon_noise;
use jxl::jxl::encode_internal::{JxlEncoderChunkedFrameAdapter, JxlEncoderOutputProcessorWrapper};
use jxl::jxl::image::{Image3F, ImageF};
use jxl::jxl::image_metadata::CodecMetadata;
use jxl::jxl::splines::{QuantizedSpline, Spline, SplineDataView, SplinePoint};
use jxl::jxl::types::{JxlDataType, JxlEndianness, JxlPixelFormat};
use std::fmt::Write as _;

use crate::encoder_public::driver;

fn next_u32(state: &mut u64) -> u32 {
    *state = state
        .wrapping_mul(6364136223846793005)
        .wrapping_add(1442695040888963407);
    (*state >> 32) as u32
}

fn fill_linear_image(img: &mut Image3F, seed: u64) {
    let mut s = seed;
    let xs = img.xsize();
    let ys = img.ysize();
    for c in 0..3 {
        for y in 0..ys {
            let row = img.plane_row_mut(c, y);
            for (x, slot) in row.iter_mut().enumerate().take(xs) {
                let r = next_u32(&mut s);
                let mut base = (r & 0xFFFF) as f32 * (1.0f32 / 65535.0f32);
                if (((x >> 2) + (y >> 2)) & 1) != 0 {
                    base = base * 0.5f32 + 0.25f32 * (c as f32);
                }
                *slot = base;
            }
        }
    }
}

fn hex_f32(f: f32) -> String {
    format!("{:08x}", f.to_bits())
}

fn hex_f64(d: f64) -> String {
    format!("{:016x}", d.to_bits())
}

fn hex_bytes(bytes: &[u8]) -> String {
    if bytes.is_empty() {
        return "-".into();
    }
    let mut s = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        write!(s, "{b:02x}").unwrap();
    }
    s
}

#[test]
fn butteraugli_diffmap_words_match_original() {
    jxl::jxl::hwy::select_scalar_decoder_for_test();
    jxl::jxl::hwy::select_scalar_encoder_for_test();

    let cases: &[(usize, usize, f32, f32, f32, u64, u64)] = &[
        (8, 8, 80.0, 1.0, 1.0, 1, 2),
        (8, 8, 80.0, 1.0, 1.0, 7, 7),
        (16, 16, 80.0, 1.0, 1.0, 11, 13),
        (17, 13, 80.0, 0.8, 1.0, 21, 22),
        (33, 29, 80.0, 1.5, 1.25, 31, 32),
        (24, 24, 1000.0, 1.0, 1.0, 41, 42),
        (48, 32, 80.0, 1.0, 1.0, 51, 52),
    ];

    let requests: Vec<String> = cases
        .iter()
        .map(|&(xs, ys, it, hf, xm, s0, s1)| {
            format!(
                "butteraugli-diffmap {xs} {ys} {} {} {} {s0} {s1}",
                hex_f32(it),
                hex_f32(hf),
                hex_f32(xm)
            )
        })
        .collect();
    let expected = cpp_oracle(&requests);

    for ((&(xs, ys, it, hf, xm, s0, s1), cpp), req) in cases.iter().zip(&expected).zip(&requests) {
        let mut rgb0 = Image3F::create(xs, ys).unwrap();
        let mut rgb1 = Image3F::create(xs, ys).unwrap();
        fill_linear_image(&mut rgb0, s0);
        fill_linear_image(&mut rgb1, s1);
        let params = ButteraugliParams {
            hf_asymmetry: hf,
            xmul: xm,
            intensity_target: it,
        };
        let mut diffmap = ImageF::default();
        let mut diffvalue = 0.0f64;
        let st = butteraugli_interface(&rgb0, &rgb1, &params, &mut diffmap, &mut diffvalue);
        let mut out = format!("{} {}", status_code(&st), hex_f64(diffvalue));
        if st.is_ok() {
            for y in 0..diffmap.ysize() {
                let row = diffmap.row(y);
                for &v in row.iter().take(diffmap.xsize()) {
                    write!(out, " {}", hex_f32(v)).unwrap();
                }
            }
        }
        assert_eq!(out, *cpp, "butteraugli mismatch for {req}");
    }
}

#[test]
fn separable5_words_match_original() {
    jxl::jxl::hwy::select_scalar_decoder_for_test();
    jxl::jxl::hwy::select_scalar_encoder_for_test();

    let cases: &[(usize, usize, u64, f32, f32, f32)] = &[
        (1, 1, 1, 0.5, 0.2, 0.05),
        (3, 5, 2, 0.4, 0.25, 0.05),
        (5, 7, 3, 0.36, 0.24, 0.08),
        (8, 8, 4, 0.45, 0.2, 0.075),
        (9, 11, 5, 0.3, 0.25, 0.1),
        (15, 13, 6, 0.5, 0.18, 0.07),
        (16, 16, 7, 0.42, 0.21, 0.08),
        (17, 17, 8, 0.38, 0.23, 0.08),
        (33, 19, 9, 0.4, 0.22, 0.08),
    ];

    let requests: Vec<String> = cases
        .iter()
        .map(|&(xs, ys, seed, w0, w1, w2)| {
            format!(
                "enc-separable5 {xs} {ys} {seed} {} {} {}",
                hex_f32(w0),
                hex_f32(w1),
                hex_f32(w2)
            )
        })
        .collect();
    let expected = cpp_oracle(&requests);

    for ((&(xs, ys, seed, w0, w1, w2), cpp), req) in cases.iter().zip(&expected).zip(&requests) {
        let mut img = ImageF::create(xs, ys).unwrap();
        let mut out_img = ImageF::create(xs, ys).unwrap();
        let mut s = seed;
        for y in 0..ys {
            let row = img.row_mut(y);
            for slot in row.iter_mut().take(xs) {
                *slot = ((next_u32(&mut s) & 0xFFFF) as i32 - 32768) as f32 * (1.0f32 / 4096.0f32);
            }
        }
        let w = [w0, w0, w0, w0, w1, w1, w1, w1, w2, w2, w2, w2];
        let weights = WeightsSeparable5 { horz: w, vert: w };
        let st = separable5(&img, Rect::new(0, 0, xs, ys), &weights, None, &mut out_img);
        let mut out = format!("{}", status_code(&st));
        if st.is_ok() {
            for y in 0..ys {
                let row = out_img.row(y);
                for &v in row.iter().take(xs) {
                    write!(out, " {}", hex_f32(v)).unwrap();
                }
            }
        }
        assert_eq!(out, *cpp, "separable5 mismatch for {req}");
    }
}

#[test]
fn enc_linalg_convert_to_diagonal_matches_original() {
    let mut matrices: Vec<Matrix2x2> = vec![
        [[1.0, 0.0], [0.0, 1.0]],
        [[1.0, 2.0], [2.0, 1.0]],
        [[0.000208649, 1.13687e-12], [1.13687e-12, 0.000208649]],
        [[0.0, 0.0], [0.0, 0.0]],
        [[-3.5, 0.0], [0.0, 2.25]],
    ];
    let mut s = 12345u64;
    for _ in 0..50 {
        let a00 = (next_u32(&mut s) as f64 / u32::MAX as f64) * 2.0 - 1.0;
        let a01 = (next_u32(&mut s) as f64 / u32::MAX as f64) * 2.0 - 1.0;
        let a11 = (next_u32(&mut s) as f64 / u32::MAX as f64) * 2.0 - 1.0;
        matrices.push([[a00, a01], [a01, a11]]);
    }

    let requests: Vec<String> = matrices
        .iter()
        .map(|a| {
            format!(
                "enc-linalg-diag {} {} {} {}",
                hex_f64(a[0][0]),
                hex_f64(a[0][1]),
                hex_f64(a[1][0]),
                hex_f64(a[1][1])
            )
        })
        .collect();
    let expected = cpp_oracle(&requests);

    for ((a, cpp), req) in matrices.iter().zip(&expected).zip(&requests) {
        let mut d = [0.0; 2];
        let mut u = [[0.0; 2]; 2];
        convert_to_diagonal(a, &mut d, &mut u);
        let actual = format!(
            "{} {} {} {} {} {}",
            hex_f64(d[0]),
            hex_f64(d[1]),
            hex_f64(u[0][0]),
            hex_f64(u[0][1]),
            hex_f64(u[1][0]),
            hex_f64(u[1][1])
        );
        assert_eq!(actual, *cpp, "linalg mismatch for {req}");
    }
}

struct SimpleQuadraticFunction {
    w_min: OptArray<2>,
}
impl ObjectiveFunction<2> for SimpleQuadraticFunction {
    fn compute(&self, w: &OptArray<2>, df: &mut OptArray<2>) -> f64 {
        let dw = w.sub(&self.w_min);
        *df = dw.scale(-2.0);
        dw.dot(&dw)
    }
}

#[inline]
fn fma64(a: f64, b: f64, c: f64) -> f64 {
    #[cfg(target_arch = "aarch64")]
    {
        a.mul_add(b, c)
    }
    #[cfg(not(target_arch = "aarch64"))]
    {
        a * b + c
    }
}

struct PowerFunction {
    x: Vec<f64>,
    y: Vec<f64>,
}
impl ObjectiveFunction<3> for PowerFunction {
    fn compute(&self, w: &OptArray<3>, df: &mut OptArray<3>) -> f64 {
        let mut loss = 0.0f64;
        df.v = [0.0; 3];
        for ind in 0..self.y.len() {
            if self.x[ind] != 0.0 {
                let p = self.x[ind].powf(w.v[1]);
                let l_f = self.y[ind] - fma64(w.v[0], p, w.v[2]);
                df.v[0] = fma64(2.0 * l_f, p, df.v[0]);
                df.v[1] = fma64(2.0 * l_f * w.v[0] * p, self.x[ind].ln(), df.v[1]);
                df.v[2] = fma64(2.0, l_f, df.v[2]);
                loss = fma64(l_f, l_f, loss);
            }
        }
        loss
    }
}

#[test]
fn enc_optimize_scaled_conjugate_gradient_matches_original() {
    let requests = vec![
        format!("enc-optimize 0 {} 100000", hex_f64(1e-8)),
        format!("enc-optimize 1 {} 100000", hex_f64(0.01)),
    ];
    let expected = cpp_oracle(&requests);

    let f0 = SimpleQuadraticFunction {
        w_min: OptArray { v: [1.0, 2.0] },
    };
    let w0 =
        optimize_with_scaled_conjugate_gradient_method(&f0, OptArray { v: [0.0; 2] }, 1e-8, 100000);
    assert_eq!(
        format!("{} {}", hex_f64(w0.v[0]), hex_f64(w0.v[1])),
        expected[0]
    );

    let x: Vec<f64> = (0..10).map(|i| i as f64).collect();
    let y: Vec<f64> = x.iter().map(|&xi| 2.0 * xi.powi(3) + 5.0).collect();
    let f1 = PowerFunction { x, y };
    let w1 =
        optimize_with_scaled_conjugate_gradient_method(&f1, OptArray { v: [0.0; 3] }, 0.01, 100000);
    assert_eq!(
        format!(
            "{} {} {}",
            hex_f64(w1.v[0]),
            hex_f64(w1.v[1]),
            hex_f64(w1.v[2])
        ),
        expected[1]
    );
}

#[test]
fn enc_photon_noise_matches_original() {
    let cases: &[(usize, usize, f32)] = &[
        (6000, 4000, 100.0),
        (6000, 4000, 800.0),
        (6000, 4000, 6400.0),
        (4000, 3000, 6400.0),
        (64, 64, 400.0),
        (320, 240, 1600.0),
    ];
    let requests: Vec<String> = cases
        .iter()
        .map(|&(xs, ys, iso)| format!("enc-photon-noise {xs} {ys} {}", hex_f32(iso)))
        .collect();
    let expected = cpp_oracle(&requests);

    for ((&(xs, ys, iso), cpp), req) in cases.iter().zip(&expected).zip(&requests) {
        let np = simulate_photon_noise(xs, ys, iso);
        let actual = np
            .lut
            .iter()
            .map(|&v| hex_f32(v))
            .collect::<Vec<_>>()
            .join(" ");
        assert_eq!(actual, *cpp, "photon noise mismatch for {req}");
    }
}

#[test]
fn internal_vardct_modes_match_original() {
    jxl::jxl::hwy::select_scalar_decoder_for_test();
    jxl::jxl::hwy::select_scalar_encoder_for_test();

    let cases: &[(i32, usize, usize, i32, f32, u64)] = &[
        (0, 16, 16, 7, 1.0, 101), // max_error_mode
        (0, 24, 17, 6, 1.0, 102), // max_error_mode non-multiple-of-8
        (1, 32, 32, 7, 1.0, 103), // manual_noise
        (2, 32, 32, 7, 1.0, 104), // manual_xyb_factors
        (3, 32, 32, 7, 1.0, 105), // custom_splines
        (4, 16, 16, 7, 1.0, 106), // max_error_mode + disable_perceptual
    ];
    let requests: Vec<String> = cases
        .iter()
        .map(|&(mode, xs, ys, effort, dist, seed)| {
            format!(
                "enc-internal-vardct {mode} {xs} {ys} {effort} {} {seed}",
                hex_f32(dist)
            )
        })
        .collect();
    let expected = cpp_oracle(&requests);

    let cms = get_default_cms();
    for ((&(mode, xs, ys, effort, dist, seed), cpp), req) in
        cases.iter().zip(&expected).zip(&requests)
    {
        let mut cparams = CompressParams {
            speed_tier: match effort {
                6 => SpeedTier::Wombat,
                7 => SpeedTier::Squirrel,
                _ => SpeedTier::Squirrel,
            },
            butteraugli_distance: dist,
            ..Default::default()
        };

        let mut qsplines = Vec::new();
        let mut spoints = Vec::new();
        if mode == 0 || mode == 4 {
            cparams.max_error_mode = true;
            cparams.max_error = [0.01, 0.02, 0.03];
            if mode == 4 {
                cparams.disable_perceptual_optimizations = true;
            }
        } else if mode == 1 {
            cparams.manual_noise = vec![0.002, 0.005, 0.008, 0.010, 0.012, 0.015, 0.018, 0.020];
        } else if mode == 2 {
            cparams.manual_xyb_factors = vec![1.0, 1.0, 1.0];
        } else if mode == 3 {
            let mut spline = Spline {
                control_points: vec![
                    SplinePoint { x: 4.0, y: 4.0 },
                    SplinePoint { x: 12.0, y: 8.0 },
                    SplinePoint { x: 20.0, y: 16.0 },
                ],
                ..Default::default()
            };
            spline.color_dct[0][0] = 0.1;
            spline.color_dct[1][0] = 0.5;
            spline.color_dct[2][0] = 0.2;
            spline.sigma_dct[0] = 2.0;
            let qs = QuantizedSpline::create(&spline, 0, 0.0, 1.0).unwrap();
            qsplines.push(qs);
            spoints.push(spline.control_points[0]);
            cparams.custom_splines = SplineDataView {
                splines: &qsplines,
                starting_points: &spoints,
            };
        }

        let mut metadata = CodecMetadata::default();
        metadata.size.set(xs, ys).unwrap();
        metadata.m.set_uint_samples(8);
        metadata.m.color_encoding = ColorEncoding::srgb(false).clone();
        metadata.m.xyb_encoded = true;

        let mut pixels = vec![0u8; xs * ys * 3];
        let mut s = seed;
        for b in &mut pixels {
            *b = (next_u32(&mut s) & 0xFF) as u8;
        }
        let mut frame_data = JxlEncoderChunkedFrameAdapter::new(xs, ys, 0);
        let fmt = JxlPixelFormat {
            num_channels: 3,
            data_type: JxlDataType::UINT8,
            endianness: JxlEndianness::NATIVE,
            align: 0,
        };
        assert!(frame_data.set_from_buffer(0, Some(&pixels), pixels.len(), fmt));

        let frame_info = FrameInfo {
            is_last: true,
            blendmode: jxl::jxl::frame_header::BlendMode::REPLACE,
            ..Default::default()
        };

        let mut output = JxlEncoderOutputProcessorWrapper::new_native();
        // SAFETY: `cms` is the default CMS.
        let st = unsafe {
            encode_frame(
                jxl::jxl::memory_manager_internal::MemoryManagerPtr::NATIVE,
                &cparams,
                &frame_info,
                &metadata,
                &frame_data,
                cms,
                None,
                &mut output,
                None,
                None,
            )
        };
        let actual = match st {
            Ok(()) => {
                output.set_finalized_position().unwrap();
                let mut bytes = Vec::new();
                output.copy_output(&mut bytes).unwrap();
                format!("0 {}", hex_bytes(&bytes))
            }
            Err(e) => format!("err:{e:?}"),
        };
        assert_eq!(actual, *cpp, "internal vardct mismatch for {req}");
    }
}

fn bits(v: f32) -> u32 {
    v.to_bits()
}

#[expect(clippy::too_many_arguments, reason = "test script builder")]
fn make_epub_script(
    xsize: usize,
    ysize: usize,
    gray: bool,
    alpha: bool,
    content: usize,
    distance: f32,
    extra_encoder_ops: &str,
    extra_settings: &str,
    already_downsampled_factor: Option<usize>,
) -> String {
    let channels = (if gray { 1usize } else { 3usize }) + usize::from(alpha);
    let (in_x, in_y) = match already_downsampled_factor {
        Some(f) => (xsize.div_ceil(f), ysize.div_ceil(f)),
        None => (xsize, ysize),
    };
    let size = in_x * in_y * channels;
    let mut info = format!("Bw:{xsize},h:{ysize}");
    if gray {
        info.push_str(",c:1");
    }
    if alpha {
        info.push_str(",ec:1,ab:8");
    }
    let color = if gray { "G1" } else { "G0" };
    let dist_op = if distance == 0.0 {
        "y0,1".to_string()
    } else {
        format!("d0,{}", bits(distance))
    };
    let out_cap = (size * 4).max(65536);
    format!(
        "epub-run 0 0 A {extra_encoder_ops} {info} {color} s- {dist_op} {extra_settings} a0,{channels},2,0,0,{size},{content},{in_x},{in_y} Z p{out_cap}"
    )
}

fn assert_epub_exact(requests: &[String], label: &str) {
    let expected = cpp_oracle(requests);
    for (req, cpp) in requests.iter().zip(&expected) {
        let mut args = req.split_whitespace();
        assert_eq!(args.next(), Some("epub-run"));
        let rust = driver::observe(&mut args);
        assert!(
            rust.admission.is_none(),
            "{label}: unexpected admission {:?} for {req}",
            rust.admission
        );
        assert_eq!(rust.text, *cpp, "{label}: byte mismatch for {req}");
    }
}

#[test]
fn vardct_all_efforts_and_distances_match_original() {
    jxl::jxl::hwy::select_scalar_decoder_for_test();
    jxl::jxl::hwy::select_scalar_encoder_for_test();

    let distances = [0.1f32, 1.0, 2.0, 3.5, 6.0, 12.0, 25.0];
    let mut requests = Vec::new();
    for effort in 1..=11 {
        // Keep images compact for slow e8–e11 Butteraugli/Glacier tiers so the
        // full 11x7 matrix finishes quickly.
        let (xs, ys) = if effort >= 10 {
            (16, 16)
        } else if effort >= 8 {
            (24, 17)
        } else {
            (48, 33)
        };
        for &d in &distances {
            requests.push(make_epub_script(
                xs,
                ys,
                false,
                false,
                4,
                d,
                "",
                &format!("o0,0,{effort}"),
                None,
            ));
        }
    }
    assert_epub_exact(&requests, "all-efforts-x-distances");
}

#[test]
fn upstream_speed_tier_and_jxl_test_cases_match_original() {
    jxl::jxl::hwy::select_scalar_decoder_for_test();
    jxl::jxl::hwy::select_scalar_encoder_for_test();

    let mut requests = Vec::new();

    // speed_tier_test instances (e1..e10 at d1.0).
    for effort in 1..=10 {
        let (xs, ys) = if effort == 10 {
            (8, 8)
        } else if effort >= 8 {
            (24, 24)
        } else {
            (62, 62)
        };
        requests.push(make_epub_script(
            xs,
            ys,
            false,
            false,
            4,
            1.0,
            "",
            &format!("o0,0,{effort}"),
            None,
        ));
    }

    // RoundtripTinyFast (e3, tiny sizes).
    for (xs, ys) in [(1, 1), (7, 7), (16, 16)] {
        requests.push(make_epub_script(
            xs, ys, false, false, 4, 1.0, "", "o0,0,3", None,
        ));
    }

    // RoundtripResample2 / 4 / 8 and RoundtripResample2Slow (e9 & e10 iterative).
    for factor in [2, 4, 8] {
        requests.push(make_epub_script(
            64,
            64,
            false,
            false,
            4,
            1.0,
            "",
            &format!("o0,2,{factor}"),
            None,
        ));
    }
    requests.push(make_epub_script(
        32,
        32,
        false,
        false,
        4,
        1.0,
        "",
        "o0,0,9 o0,2,2",
        None,
    ));
    requests.push(make_epub_script(
        16,
        16,
        false,
        false,
        4,
        1.0,
        "",
        "o0,0,10 o0,2,2",
        None,
    ));

    // RoundtripMultiGroup / RoundtripLargeFast / RoundtripLargeConsistent (serial).
    requests.push(make_epub_script(
        300, 300, false, false, 4, 1.0, "", "o0,0,3", None,
    ));
    requests.push(make_epub_script(
        300, 300, false, false, 4, 1.0, "", "o0,0,5", None,
    ));
    requests.push(make_epub_script(
        512, 512, false, false, 2, 1.0, "", "o0,0,3", None,
    ));

    // RoundtripSmallNL (near-lossless VarDCT d0.1).
    requests.push(make_epub_script(32, 32, false, false, 4, 0.1, "", "", None));

    // RoundtripNoGaborishNoAR & RoundtripSmallNoGaborish.
    requests.push(make_epub_script(
        32,
        32,
        false,
        false,
        4,
        1.0,
        "",
        "o0,10,0 o0,9,0",
        None,
    ));
    requests.push(make_epub_script(
        32, 32, false, false, 4, 1.0, "", "o0,10,0", None,
    ));
    for epf in 0..=3 {
        requests.push(make_epub_script(
            32,
            32,
            false,
            false,
            4,
            1.5,
            "",
            &format!("o0,9,{epf}"),
            None,
        ));
    }

    // RoundtripDots & RoundtripDotsForceEpf (content 3 has sparse glyphs/dots).
    requests.push(make_epub_script(
        64, 64, false, false, 3, 3.5, "", "o0,7,1", None,
    ));
    requests.push(make_epub_script(64, 64, false, false, 3, 4.0, "", "", None));
    requests.push(make_epub_script(
        64,
        64,
        false,
        false,
        3,
        3.5,
        "",
        "o0,7,1 o0,9,2",
        None,
    ));

    // RoundtripDisablePerceptual.
    requests.push(make_epub_script(
        32, 32, false, false, 4, 1.0, "", "o0,39,1", None,
    ));
    requests.push(make_epub_script(
        16,
        16,
        false,
        false,
        4,
        1.0,
        "",
        "o0,0,8 o0,39,1",
        None,
    ));

    // RoundtripNoise (automatic noise estimation & photon noise ISO).
    requests.push(make_epub_script(
        64, 64, false, false, 4, 1.5, "", "o0,6,1", None,
    ));
    requests.push(make_epub_script(
        64, 64, false, false, 4, 1.0, "", "o0,6,1", None,
    ));
    requests.push(make_epub_script(
        48,
        48,
        false,
        false,
        4,
        1.0,
        "",
        &format!("f0,5,{}", bits(800.0)),
        None,
    ));

    // RoundtripAlphaResampling & RoundtripAlphaResamplingOnlyAlpha.
    requests.push(make_epub_script(
        64,
        64,
        false,
        true,
        4,
        1.0,
        "",
        "o0,2,2 o0,3,2",
        None,
    ));
    requests.push(make_epub_script(
        64,
        64,
        false,
        true,
        4,
        1.0,
        "",
        "o0,2,1 o0,3,2",
        None,
    ));

    // RoundtripGrayscale at d8.0.
    requests.push(make_epub_script(64, 64, true, false, 4, 8.0, "", "", None));

    // Decoding speed tiers 1..=4.
    for tier in 1..=4 {
        requests.push(make_epub_script(
            48,
            48,
            false,
            false,
            4,
            1.0,
            "",
            &format!("o0,1,{tier}"),
            None,
        ));
    }

    // roundtrip_test Resampling: 63x129 lossy resampling=2, plus 64x128 lossless
    // already_downsampled for factors 2/4/8 and upsampling modes -1/0/1.
    requests.push(make_epub_script(
        63, 129, false, false, 4, 1.0, "", "o0,2,2", None,
    ));
    for factor in [2usize, 4, 8] {
        for mode in [-1i64, 0, 1] {
            requests.push(make_epub_script(
                64,
                128,
                false,
                false,
                4,
                0.0,
                &format!("u{factor},{mode}"),
                &format!("o0,2,{factor} o0,4,1"),
                Some(factor),
            ));
        }
    }

    assert_epub_exact(&requests, "upstream-step7-cases");
}
