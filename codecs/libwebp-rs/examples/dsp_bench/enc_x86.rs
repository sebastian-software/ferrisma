//! Cases of the x86 encoder DSP (WP19, ADR 0008): every dispatch function of
//! `src/dsp/enc.rs`, `src/dsp/quant.rs`, `src/dsp/cost.rs`, `src/dsp/lossless_enc.rs`,
//! `src/dsp/ssim.rs` and `src/sharpyuv/sharpyuv_dsp.rs` that has an SSE2,
//! SSE4.1 or AVX2 variant, at the C level and at each x86 level that selects
//! another variant, over seeded inputs in the domain the encoder passes (the
//! input shapes of `tests/wp19_parity.rs`). The level is chosen through the C
//! ABI's `VP8GetCPUInfo` pointer, as for the decoder cases (`x86.rs`); the
//! C rows are the plain translation (`-noasm`).
//!
//! Registered on x86 and x86-64 only: on 64-bit ARM the NEON modules
//! (`enc_neon`, `cost_neon`, `lossless_enc_neon`, `sharpyuv_neon`) already
//! print the C rows of these functions.

use std::hint::black_box;

use webp::dsp::cost::{set_residual_coeffs_c, vp8_get_residual_cost, vp8_set_residual_coeffs};
use webp::dsp::dsp::{BPS, VP8Histogram};
use webp::dsp::enc::{
    vp8_collect_histogram, vp8_enc_pred_chroma8, vp8_enc_pred_luma4, vp8_enc_pred_luma16,
    vp8_enc_quantize_block, vp8_enc_quantize_block_wht, vp8_enc_quantize2_blocks, vp8_mean16x4,
    vp8f_transform, vp8f_transform_wht, vp8f_transform2, vp8i_transform, vp8sse4x4, vp8sse8x8,
    vp8sse16x8, vp8sse16x16, vp8t_disto4x4, vp8t_disto16x16,
};
use webp::dsp::lossless::VP8LMultipliers;
use webp::dsp::lossless_enc::{
    vp8l_add_vector, vp8l_add_vector_eq, vp8l_bundle_color_map, vp8l_collect_color_blue_transforms,
    vp8l_collect_color_red_transforms, vp8l_combined_shannon_entropy, vp8l_extra_cost,
    vp8l_predictors_sub, vp8l_subtract_green_from_blue_and_red, vp8l_transform_color,
    vp8l_vector_mismatch,
};
use webp::dsp::ssim::{vp8_accumulate_sse, vp8ssim_get};
use webp::enc::cost_enc::{vp8_calculate_level_costs, vp8_init_residual};
use webp::enc::picture_enc::webp_picture_alloc;
use webp::enc::vp8i_enc::{PRED_SIZE_ENC, VP8Encoder, VP8Matrix};
use webp::enc::webp_enc::init_vp8_encoder;
use webp::sharpyuv::sharpyuv_dsp::{
    sharp_yuv_filter_row, sharp_yuv_update_rgb, sharp_yuv_update_y,
};
use webp::webp::encode::{WebPConfig, WebPPicture, webp_config_init, webp_picture_init};

use crate::x86::{AVX2, Level, SSE2, SSE41, levels};
use crate::{Case, Rng};

const BPS_U: usize = BPS as usize;
/// A 16x16 block of the encoder's work buffers, plus the slack the
/// transforms read past the last row.
const AREA: usize = 16 * BPS_U + 16;
/// Pixels per row of the lossless cases.
const WIDTH: usize = 256;
/// `kWeightY` of `quant_enc.c`.
const WEIGHT_Y: [u16; 16] = [38, 32, 20, 9, 32, 28, 17, 7, 20, 17, 10, 4, 9, 7, 4, 2];

/// A function served by SSE2 only.
const L_SSE2: &[Level] = &[SSE2];
/// SSE2 with an SSE4.1 override.
const L_SSE41: &[Level] = &[SSE2, SSE41];
/// SSE2 with an AVX2 override.
const L_AVX2: &[Level] = &[SSE2, AVX2];
/// SSE2, SSE4.1 and AVX2 each select another variant.
const L_ALL: &[Level] = &[SSE2, SSE41, AVX2];

/// Coefficients of transform size, half of them zero.
fn coefficients(rng: &mut Rng, count: usize) -> Vec<i16> {
    (0..count)
        .map(|_| {
            let v = rng.next_u64();
            if v & 1 == 0 {
                0
            } else {
                ((v >> 8) % 4096) as i16 - 2048
            }
        })
        .collect()
}

/// A luma AC matrix as `ExpandMatrix` builds it for the step 36.
fn matrix() -> VP8Matrix {
    let mut m = VP8Matrix::default();
    let sharpening = [
        0, 30, 60, 90, 30, 60, 90, 90, 60, 90, 90, 90, 90, 90, 90, 90_u32,
    ];
    for (i, &sharpen) in sharpening.iter().enumerate() {
        m.q[i] = 36;
        m.iq[i] = ((1_u32 << 17) / 36) as u16;
        m.bias[i] = (if i == 0 { 96 } else { 110 }) << 9;
        m.zthresh[i] = ((1_u32 << 17) - 1 - m.bias[i]) / u32::from(m.iq[i]);
        m.sharpen[i] = ((sharpen * 36) >> 11) as u16;
    }
    m
}

/// `count` seeded ARGB words.
fn words(rng: &mut Rng, count: usize) -> Vec<u32> {
    (0..count).map(|_| rng.next_u64() as u32).collect()
}

/// One case per level of `simd` and the C level, each on its own state from
/// `make`.
fn per_level<S: 'static>(
    cases: &mut Vec<Case>,
    module: &'static str,
    function: &'static str,
    simd: &[Level],
    make: impl Fn() -> S,
    run: fn(&mut S),
) {
    for level in levels(simd) {
        let mut state = make();
        cases.push(level.case(module, function, move || run(&mut state)));
    }
}

/// The blocks of the lossy transform, distortion and histogram cases.
struct Blocks {
    a: Vec<u8>,
    b: Vec<u8>,
    input: Vec<i16>,
    dst: Vec<u8>,
    out: [i16; 32],
    dc: [u32; 4],
    histo: VP8Histogram,
}

/// A block of coefficients and a quantization matrix.
struct Quant {
    input: [i16; 32],
    out: [i16; 32],
    mtx: VP8Matrix,
}

/// The samples around a prediction and the prediction buffer.
struct Pred {
    top: Vec<u8>,
    left: Vec<u8>,
    dst: Vec<u8>,
}

/// The lossy encoder (`enc.rs`): transforms, distortion, histogram,
/// quantization and intra predictions.
pub fn enc() -> Vec<Case> {
    const MODULE: &str = "enc";
    let mut rng = Rng::new(0x1919_e0b1);
    let a = rng.bytes(AREA);
    let b = rng.bytes(AREA);
    let input = coefficients(&mut rng, 256);
    let top = rng.bytes(40);
    let left = rng.bytes(33);
    let mtx = matrix();
    let mut cases = Vec::new();

    let blocks = || Blocks {
        a: a.clone(),
        b: b.clone(),
        input: input.clone(),
        dst: b.clone(),
        out: [0; 32],
        dc: [0; 4],
        histo: VP8Histogram::default(),
    };
    per_level(&mut cases, MODULE, "VP8ITransform", L_SSE2, blocks, |s| {
        vp8i_transform(
            black_box(&s.a),
            black_box(&s.input),
            black_box(&mut s.dst),
            true,
        );
    });
    per_level(&mut cases, MODULE, "VP8FTransform", L_SSE2, blocks, |s| {
        vp8f_transform(
            black_box(&s.a),
            black_box(&s.b),
            black_box(&mut s.out[..16]),
        );
    });
    per_level(&mut cases, MODULE, "VP8FTransform2", L_SSE2, blocks, |s| {
        vp8f_transform2(black_box(&s.a), black_box(&s.b), black_box(&mut s.out));
    });
    per_level(
        &mut cases,
        MODULE,
        "VP8FTransformWHT",
        L_SSE2,
        blocks,
        |s| {
            vp8f_transform_wht(black_box(&s.input), black_box(&mut s.out[..16]));
        },
    );
    per_level(&mut cases, MODULE, "VP8SSE16x16", L_SSE2, blocks, |s| {
        black_box(vp8sse16x16(black_box(&s.a), black_box(&s.b)));
    });
    per_level(&mut cases, MODULE, "VP8SSE16x8", L_SSE2, blocks, |s| {
        black_box(vp8sse16x8(black_box(&s.a), black_box(&s.b)));
    });
    per_level(&mut cases, MODULE, "VP8SSE8x8", L_SSE2, blocks, |s| {
        black_box(vp8sse8x8(black_box(&s.a), black_box(&s.b)));
    });
    per_level(&mut cases, MODULE, "VP8SSE4x4", L_SSE2, blocks, |s| {
        black_box(vp8sse4x4(black_box(&s.a), black_box(&s.b)));
    });
    per_level(&mut cases, MODULE, "VP8TDisto4x4", L_SSE41, blocks, |s| {
        black_box(vp8t_disto4x4(
            black_box(&s.a),
            black_box(&s.b),
            black_box(&WEIGHT_Y),
        ));
    });
    per_level(&mut cases, MODULE, "VP8TDisto16x16", L_SSE41, blocks, |s| {
        black_box(vp8t_disto16x16(
            black_box(&s.a),
            black_box(&s.b),
            black_box(&WEIGHT_Y),
        ));
    });
    per_level(&mut cases, MODULE, "VP8Mean16x4", L_SSE2, blocks, |s| {
        vp8_mean16x4(black_box(&s.a), black_box(&mut s.dc));
    });
    per_level(
        &mut cases,
        MODULE,
        "VP8CollectHistogram",
        L_SSE41,
        blocks,
        |s| {
            vp8_collect_histogram(
                black_box(&s.a),
                black_box(&s.b),
                0,
                16,
                black_box(&mut s.histo),
            );
        },
    );

    // The second-transform matrix (y2) has no sharpening.
    let wht = VP8Matrix {
        sharpen: [0; 16],
        ..mtx
    };
    let block: [i16; 32] = input[..32].try_into().expect("32 coefficients");
    let quant = |mtx: VP8Matrix| {
        move || Quant {
            input: block,
            out: [0; 32],
            mtx,
        }
    };
    per_level(
        &mut cases,
        MODULE,
        "VP8EncQuantizeBlock",
        L_SSE41,
        quant(mtx),
        |s| {
            let mut input = black_box(s.input);
            black_box(vp8_enc_quantize_block(
                &mut input[..16],
                black_box(&mut s.out[..16]),
                &s.mtx,
            ));
        },
    );
    per_level(
        &mut cases,
        MODULE,
        "VP8EncQuantize2Blocks",
        L_SSE41,
        quant(mtx),
        |s| {
            let mut input = black_box(s.input);
            black_box(vp8_enc_quantize2_blocks(
                &mut input,
                black_box(&mut s.out),
                &s.mtx,
            ));
        },
    );
    per_level(
        &mut cases,
        MODULE,
        "VP8EncQuantizeBlockWHT",
        L_SSE41,
        quant(wht),
        |s| {
            let mut input = black_box(s.input);
            black_box(vp8_enc_quantize_block_wht(
                &mut input[..16],
                black_box(&mut s.out[..16]),
                &s.mtx,
            ));
        },
    );

    let pred = || Pred {
        top: top.clone(),
        left: left.clone(),
        dst: vec![0; PRED_SIZE_ENC as usize],
    };
    per_level(&mut cases, MODULE, "VP8EncPredLuma4", L_SSE2, pred, |s| {
        vp8_enc_pred_luma4(black_box(&mut s.dst), black_box(&s.top), 17);
    });
    per_level(&mut cases, MODULE, "VP8EncPredLuma16", L_SSE2, pred, |s| {
        vp8_enc_pred_luma16(
            black_box(&mut s.dst),
            Some((black_box(&s.left), 1)),
            Some(black_box(&s.top)),
        );
    });
    per_level(&mut cases, MODULE, "VP8EncPredChroma8", L_SSE2, pred, |s| {
        vp8_enc_pred_chroma8(
            black_box(&mut s.dst),
            Some((black_box(&s.left), 1)),
            Some(black_box(&s.top)),
        );
    });
    per_level(
        &mut cases,
        "quant",
        "IsFlat_I4_x256",
        L_SSE2,
        crate::intra4_blocks,
        |blocks| {
            for levels in blocks {
                black_box(webp::dsp::quant::is_flat(black_box(levels), 1, 3));
            }
        },
    );
    cases
}

/// An encoder with the default probabilities and their level costs.
fn encoder() -> Box<VP8Encoder> {
    let mut config = WebPConfig::default();
    assert!(webp_config_init(&mut config));
    let mut pic = WebPPicture::default();
    assert!(webp_picture_init(&mut pic));
    pic.width = 16;
    pic.height = 16;
    webp_picture_alloc(&mut pic).expect("the picture allocates");
    let mut enc = init_vp8_encoder(&config, &mut pic).expect("the encoder initializes");
    vp8_calculate_level_costs(&mut enc.proba);
    enc
}

/// The residual costs (`cost.rs`), on a block of typical levels.
pub fn cost() -> Vec<Case> {
    const MODULE: &str = "cost";
    let mut rng = Rng::new(0x1919_c0b1);
    // Levels as the encoder produces them: mostly small, the tail zero.
    let mut coeffs = [0_i16; 16];
    for (n, value) in coeffs.iter_mut().enumerate().take(11) {
        let v = rng.next_u64();
        let magnitude = if n < 3 {
            (v % 40) as i16
        } else {
            (v % 3) as i16
        };
        *value = if v & (1 << 40) == 0 {
            magnitude
        } else {
            -magnitude
        };
    }
    coeffs[10] = 1;
    let mut cases = Vec::new();
    for level in levels(L_SSE2) {
        let mut enc = encoder();
        cases.push(level.case(MODULE, "VP8SetResidualCoeffs", move || {
            let mut res = vp8_init_residual(0, 3, &mut enc.proba);
            vp8_set_residual_coeffs(black_box(&coeffs), &mut res);
            black_box(res.last);
        }));
    }
    for level in levels(L_SSE2) {
        let mut enc = encoder();
        cases.push(level.case(MODULE, "VP8GetResidualCost", move || {
            let mut res = vp8_init_residual(0, 3, &mut enc.proba);
            // The C translation sets the coefficients in every row, so that
            // the rows differ only in the cost function.
            set_residual_coeffs_c(&coeffs, &mut res);
            black_box(vp8_get_residual_cost(black_box(1), &res));
        }));
    }
    cases
}

/// A row of pixels, a second row and an output row.
struct Rows {
    row: Vec<u32>,
    other: Vec<u32>,
    out: Vec<u32>,
}

/// A tile of pixels and a histogram.
struct Tile {
    argb: Vec<u32>,
    histo: Vec<u32>,
}

/// The lossless encoder (`lossless_enc.rs`), on rows of 256 pixels.
#[expect(
    clippy::too_many_lines,
    reason = "one flat list of cases reads best as a table"
)]
pub fn lossless_enc() -> Vec<Case> {
    const MODULE: &str = "lossless_enc";
    /// The predictor modes that `VP8LEncDspInit` assigns (14 and 15 repeat 0).
    const PREDICTORS: [&str; 14] = [
        "VP8LPredictorsSub[0]",
        "VP8LPredictorsSub[1]",
        "VP8LPredictorsSub[2]",
        "VP8LPredictorsSub[3]",
        "VP8LPredictorsSub[4]",
        "VP8LPredictorsSub[5]",
        "VP8LPredictorsSub[6]",
        "VP8LPredictorsSub[7]",
        "VP8LPredictorsSub[8]",
        "VP8LPredictorsSub[9]",
        "VP8LPredictorsSub[10]",
        "VP8LPredictorsSub[11]",
        "VP8LPredictorsSub[12]",
        "VP8LPredictorsSub[13]",
    ];
    let mut rng = Rng::new(0x1919_1100);
    let row = words(&mut rng, WIDTH);
    let other = words(&mut rng, WIDTH);
    // A tile of 32x32 pixels with a stride of 40, as the color transform
    // search scans it.
    let tile = words(&mut rng, 40 * 32);
    let mut histogram = || -> Vec<u32> {
        (0..256)
            .map(|_| {
                if rng.next_u64().is_multiple_of(3) {
                    (rng.next_u64() % 1000) as u32
                } else {
                    0
                }
            })
            .collect()
    };
    let x = histogram();
    let y = histogram();
    let population: Vec<u32> = (0..40).map(|_| (rng.next_u64() % 5000) as u32).collect();
    let indices: Vec<u8> = (0..WIDTH).map(|_| (rng.next_u64() % 4) as u8).collect();
    // The scratch rows of the predictors: the row above and the input row,
    // with the pixel left of each and the top-right pixel past the end.
    let scratch = words(&mut rng, 2 * (WIDTH + 2) + 1);
    let mut cases = Vec::new();

    let rows = || Rows {
        row: row.clone(),
        other: other.clone(),
        out: vec![0; WIDTH],
    };
    per_level(
        &mut cases,
        MODULE,
        "VP8LSubtractGreenFromBlueAndRed",
        L_ALL,
        rows,
        |s| {
            s.out.copy_from_slice(&s.row);
            vp8l_subtract_green_from_blue_and_red(black_box(&mut s.out), WIDTH as i32);
        },
    );
    per_level(
        &mut cases,
        MODULE,
        "VP8LTransformColor",
        L_AVX2,
        rows,
        |s| {
            let m = VP8LMultipliers {
                green_to_red: 0x35,
                green_to_blue: 0xc4,
                red_to_blue: 0x7b,
            };
            s.out.copy_from_slice(&s.row);
            vp8l_transform_color(&m, black_box(&mut s.out), WIDTH as i32);
        },
    );
    per_level(&mut cases, MODULE, "VP8LAddVector", L_AVX2, rows, |s| {
        vp8l_add_vector(
            black_box(&s.row),
            black_box(&s.other),
            black_box(&mut s.out),
            WIDTH as i32,
        );
    });
    per_level(&mut cases, MODULE, "VP8LAddVectorEq", L_AVX2, rows, |s| {
        vp8l_add_vector_eq(black_box(&s.row), black_box(&mut s.out), WIDTH as i32);
    });
    per_level(
        &mut cases,
        MODULE,
        "VP8LVectorMismatch",
        L_AVX2,
        rows,
        |s| {
            // Equal rows: the whole length is compared.
            black_box(vp8l_vector_mismatch(
                black_box(&s.row),
                black_box(&s.row),
                WIDTH as i32,
            ));
        },
    );

    let tiles = || Tile {
        argb: tile.clone(),
        histo: vec![0; 256],
    };
    per_level(
        &mut cases,
        MODULE,
        "VP8LCollectColorBlueTransforms",
        L_ALL,
        tiles,
        |s| {
            vp8l_collect_color_blue_transforms(
                black_box(&s.argb),
                40,
                32,
                32,
                0x2a,
                0x91,
                black_box(&mut s.histo),
            );
        },
    );
    per_level(
        &mut cases,
        MODULE,
        "VP8LCollectColorRedTransforms",
        L_ALL,
        tiles,
        |s| {
            vp8l_collect_color_red_transforms(
                black_box(&s.argb),
                40,
                32,
                32,
                0x2a,
                black_box(&mut s.histo),
            );
        },
    );
    per_level(
        &mut cases,
        MODULE,
        "VP8LCombinedShannonEntropy",
        L_AVX2,
        || (x.clone(), y.clone()),
        |s| {
            black_box(vp8l_combined_shannon_entropy(
                black_box(&s.0),
                black_box(&s.1),
            ));
        },
    );
    per_level(
        &mut cases,
        MODULE,
        "VP8LExtraCost",
        &[SSE41],
        || population.clone(),
        |s| {
            black_box(vp8l_extra_cost(black_box(s), 40));
        },
    );
    per_level(
        &mut cases,
        MODULE,
        "VP8LBundleColorMap(xbits=2)",
        L_AVX2,
        || (indices.clone(), vec![0_u32; WIDTH / 4]),
        |s| {
            vp8l_bundle_color_map(black_box(&s.0), WIDTH as i32, 2, black_box(&mut s.1));
        },
    );
    for (mode, function) in PREDICTORS.into_iter().enumerate() {
        for level in levels(L_AVX2) {
            let data = scratch.clone();
            let mut out = vec![0_u32; WIDTH];
            cases.push(level.case(MODULE, function, move || {
                vp8l_predictors_sub(
                    mode,
                    black_box(&data),
                    WIDTH + 3,
                    1,
                    WIDTH as i32,
                    black_box(&mut out),
                );
            }));
        }
    }
    cases
}

/// The distortion statistics of `ssim.rs`.
pub fn ssim() -> Vec<Case> {
    const MODULE: &str = "ssim";
    let mut rng = Rng::new(0x1919_5510);
    let a = rng.bytes(WIDTH);
    let b = rng.bytes(WIDTH);
    let mut cases = Vec::new();
    let planes = || (a.clone(), b.clone());
    per_level(
        &mut cases,
        MODULE,
        "VP8AccumulateSSE",
        L_SSE2,
        planes,
        |s| {
            black_box(vp8_accumulate_sse(
                black_box(&s.0),
                black_box(&s.1),
                WIDTH as i32,
            ));
        },
    );
    // The 7x7 window of `VP8SSIMGet` on rows of 16 bytes.
    per_level(&mut cases, MODULE, "VP8SSIMGet", L_SSE2, planes, |s| {
        black_box(vp8ssim_get(black_box(&s.0), 16, black_box(&s.1), 16));
    });
    cases
}

/// Samples below `1 << bit_depth`.
fn samples(rng: &mut Rng, count: usize, bit_depth: u32) -> Vec<u16> {
    (0..count)
        .map(|_| ((rng.next_u64() >> 48) as u16) >> (16 - bit_depth))
        .collect()
}

/// Chroma differences within the bit depth's range.
fn chroma(rng: &mut Rng, count: usize, bit_depth: u32) -> Vec<i16> {
    samples(rng, count, bit_depth + 1)
        .into_iter()
        .map(|v| v.cast_signed() - (1 << bit_depth))
        .collect()
}

/// The SharpYUV converter (`sharpyuv_dsp.rs`), on rows of 256 samples at the
/// bit depth 10, as `sharpyuv_neon` measures it.
pub fn sharpyuv() -> Vec<Case> {
    const MODULE: &str = "sharpyuv";
    let mut rng = Rng::new(0x1919_0e00);
    let (r, s, d) = (
        samples(&mut rng, WIDTH, 10),
        samples(&mut rng, WIDTH, 10),
        samples(&mut rng, WIDTH, 10),
    );
    let (ri, si, di) = (
        chroma(&mut rng, WIDTH, 10),
        chroma(&mut rng, WIDTH, 10),
        chroma(&mut rng, WIDTH, 10),
    );
    let (fa, fb, best_y) = (
        chroma(&mut rng, WIDTH + 1, 10),
        chroma(&mut rng, WIDTH + 1, 10),
        samples(&mut rng, 2 * WIDTH, 10),
    );
    let mut cases = Vec::new();
    per_level(
        &mut cases,
        MODULE,
        "SharpYuvUpdateY",
        L_SSE2,
        || (r.clone(), s.clone(), d.clone()),
        |st| {
            black_box(sharp_yuv_update_y(
                &st.0,
                &st.1,
                black_box(&mut st.2),
                WIDTH as i32,
                10,
            ));
        },
    );
    per_level(
        &mut cases,
        MODULE,
        "SharpYuvUpdateRGB",
        L_SSE2,
        || (ri.clone(), si.clone(), di.clone()),
        |st| sharp_yuv_update_rgb(&st.0, &st.1, black_box(&mut st.2), WIDTH as i32),
    );
    per_level(
        &mut cases,
        MODULE,
        "SharpYuvFilterRow (10 bits)",
        L_SSE2,
        || {
            (
                fa.clone(),
                fb.clone(),
                best_y.clone(),
                vec![0_u16; 2 * WIDTH],
            )
        },
        |st| {
            sharp_yuv_filter_row(&st.0, &st.1, WIDTH as i32, &st.2, black_box(&mut st.3), 10);
        },
    );
    cases
}
