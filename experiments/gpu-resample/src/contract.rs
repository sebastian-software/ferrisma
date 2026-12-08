//! Exact Ferrisma SDR linear-light resampling contract (ADR-0014, ADR-0021):
//! transfer LUTs, separable filter tap tables (`Lanczos3`, `Area`, `CatmullRom`),
//! `f64` scalar oracle, and CPU vs GPU comparison metrics.

use ferrisma_kernels::Taps;

pub const ENCODER_BUCKETS: usize = 4096;

/// Resampling filter matching Ferrisma's exact support and normalization
/// (`src/quality.rs`), plus Catmull-Rom cubic as a secondary comparison filter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FilterKind {
    /// Ferrisma default: three-lobe Lanczos (`radius = 3.0 * scale`).
    Lanczos3,
    /// Ferrisma box/area filter (`radius = 0.5 * scale`).
    Area,
    /// Keys bicubic Catmull-Rom (`B = 0, C = 0.5`, `radius = 2.0 * scale`).
    CatmullRom,
}

impl FilterKind {
    pub const fn name(self) -> &'static str {
        match self {
            Self::Lanczos3 => "lanczos3",
            Self::Area => "area",
            Self::CatmullRom => "catmull-rom",
        }
    }
}

/// Exact sRGB EOTF from `src/working_color.rs::decode_srgb`.
#[inline]
pub fn decode_srgb(encoded: f64) -> f64 {
    let magnitude = encoded.abs();
    if magnitude <= 0.040_45 {
        encoded / 12.92
    } else {
        encoded.signum() * ((magnitude + 0.055) / 1.055).powf(2.4)
    }
}

/// Exact sRGB8 OETF + half-away-from-zero quantization from
/// `src/working_color.rs::encode_linear_srgb8`.
#[inline]
pub fn encode_linear_srgb8(linear: f64) -> u8 {
    let linear = linear.clamp(0.0, 1.0);
    let encoded = if linear <= 0.003_130_8 {
        12.92 * linear
    } else {
        1.055 * linear.powf(1.0 / 2.4) - 0.055
    };
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    {
        (encoded * 255.0).round() as u8
    }
}

/// Exact lookup tables matching `src/fast_execute.rs::Tables`.
pub struct SrgbTables {
    /// `decode_srgb(code / 255.0) as f32` for `0..=255`.
    pub decode_u8: [f32; 256],
    /// `encode_linear_srgb8(bucket / 4096.0)` for `0..=4096`.
    pub bucket_code: Vec<u8>,
    /// Same values as `u32` for direct WGSL storage buffer upload.
    pub bucket_code_u32: Vec<u32>,
    /// `threshold[c]` is the smallest `f32` in `[0, 1]` encoding to `>= c`.
    /// `threshold[256] = 2.0` (strictly greater than clamped `1.0` without
    /// relying on GPU fast-math infinity handling).
    pub threshold: [f32; 257],
}

impl SrgbTables {
    pub fn build() -> Self {
        let mut decode_u8 = [0.0_f32; 256];
        for (code, value) in decode_u8.iter_mut().enumerate() {
            #[allow(clippy::cast_possible_truncation)]
            {
                *value = decode_srgb(f64::from(code as u8) / 255.0) as f32;
            }
        }
        let reference = |value: f32| encode_linear_srgb8(f64::from(value));
        let mut threshold = [0.0_f32; 257];
        // Safe finite sentinel strictly above clamped [0.0, 1.0] for both CPU and GPU.
        threshold[256] = 2.0;
        let one = 1.0_f32.to_bits();
        for code in 1..=255_u16 {
            let (mut low, mut high) = (0_u32, one);
            while low < high {
                let middle = low + (high - low) / 2;
                if u16::from(reference(f32::from_bits(middle))) >= code {
                    high = middle;
                } else {
                    low = middle + 1;
                }
            }
            threshold[usize::from(code)] = f32::from_bits(low);
        }
        let bucket_code: Vec<u8> = (0..=ENCODER_BUCKETS)
            .map(|bucket| reference(bucket as f32 / ENCODER_BUCKETS as f32))
            .collect();
        let bucket_code_u32: Vec<u32> = bucket_code.iter().map(|&c| u32::from(c)).collect();
        Self {
            decode_u8,
            bucket_code,
            bucket_code_u32,
            threshold,
        }
    }

    #[inline]
    pub fn encode(&self, value: f32) -> u8 {
        let value = value.clamp(0.0, 1.0);
        let bucket = ((value * ENCODER_BUCKETS as f32) as usize).min(ENCODER_BUCKETS);
        let mut code = usize::from(self.bucket_code[bucket]);
        while value >= self.threshold[code + 1] {
            code += 1;
        }
        code.min(255) as u8
    }
}

fn sinc(x: f64) -> f64 {
    if x.abs() < 1.0e-12 {
        1.0
    } else {
        let p = x * std::f64::consts::PI;
        p.sin() / p
    }
}

fn raw_weight(filter: FilterKind, center: f64, scale: f64, radius: f64, index: u32) -> f64 {
    let sample = f64::from(index);
    match filter {
        FilterKind::Area => {
            ((sample + 0.5).min(center + radius) - (sample - 0.5).max(center - radius)).max(0.0)
        }
        FilterKind::Lanczos3 => {
            let d = (sample - center) / scale;
            if d.abs() < 3.0 {
                sinc(d) * sinc(d / 3.0)
            } else {
                0.0
            }
        }
        FilterKind::CatmullRom => {
            let d = ((sample - center) / scale).abs();
            if d < 1.0 {
                (1.5 * d - 2.5) * d * d + 1.0
            } else if d < 2.0 {
                ((-0.5 * d + 2.5) * d - 4.0) * d + 2.0
            } else {
                0.0
            }
        }
    }
}

/// Contiguous precomputed filter taps for one axis, matching
/// `src/fast_execute.rs::TapTable::contiguous` and `ferrisma_kernels::Taps`.
#[derive(Clone, Debug)]
pub struct AxisTaps {
    pub input: u32,
    pub output: u32,
    pub starts: Vec<u32>,
    pub offsets: Vec<u32>,
    pub weights_f32: Vec<f32>,
    pub weights_f64: Vec<f64>,
    pub max_run: u32,
}

impl AxisTaps {
    pub fn build(input: u32, output: u32, filter: FilterKind) -> Self {
        assert!(input > 0 && output > 0);
        if input == output {
            let starts: Vec<u32> = (0..output).collect();
            let offsets: Vec<u32> = (0..=output).collect();
            let weights_f32 = vec![1.0_f32; output as usize];
            let weights_f64 = vec![1.0_f64; output as usize];
            return Self {
                input,
                output,
                starts,
                offsets,
                weights_f32,
                weights_f64,
                max_run: 1,
            };
        }

        let ratio = f64::from(input) / f64::from(output);
        let scale = ratio.max(1.0);
        let radius = match filter {
            FilterKind::Area => scale * 0.5,
            FilterKind::Lanczos3 => scale * 3.0,
            FilterKind::CatmullRom => scale * 2.0,
        };
        let max_index = f64::from(input - 1);

        let mut starts = Vec::with_capacity(output as usize);
        let mut offsets = Vec::with_capacity(output as usize + 1);
        let mut weights_f32 = Vec::new();
        let mut weights_f64 = Vec::new();
        offsets.push(0_u32);
        let mut max_run = 0_u32;
        let mut scratch: Vec<(u32, f64)> = Vec::new();

        for at in 0..output {
            let center = (f64::from(at) + 0.5) * ratio - 0.5;
            let first = (center - radius - 1.0).floor().max(0.0) as u32;
            let last = (center + radius + 1.0).ceil().min(max_index) as u32;

            scratch.clear();
            let mut sum = 0.0_f64;
            for index in first..=last {
                let w = raw_weight(filter, center, scale, radius, index);
                if w.abs() > f64::EPSILON {
                    scratch.push((index, w));
                    sum += w;
                }
            }
            assert!(!scratch.is_empty() && sum.is_finite() && sum.abs() >= f64::EPSILON);

            let first_nz = scratch[0].0;
            starts.push(first_nz);
            let mut next = first_nz;
            for &(index, w) in &scratch {
                while next < index {
                    weights_f64.push(0.0);
                    weights_f32.push(0.0);
                    next += 1;
                }
                let nw = w / sum;
                weights_f64.push(nw);
                weights_f32.push(nw as f32);
                next = index + 1;
            }
            let end = weights_f32.len() as u32;
            let run = end - *offsets.last().unwrap();
            max_run = max_run.max(run);
            offsets.push(end);
        }

        Self {
            input,
            output,
            starts,
            offsets,
            weights_f32,
            weights_f64,
            max_run,
        }
    }

    pub fn to_kernel_taps(&self) -> Taps {
        Taps::new(
            self.input as usize,
            self.starts.clone(),
            self.offsets.clone(),
            self.weights_f32.clone(),
        )
        .expect("AxisTaps must satisfy ferrisma-kernels Taps invariants")
    }

    pub fn buffer_bytes(&self) -> usize {
        self.starts.len() * 4 + self.offsets.len() * 4 + self.weights_f32.len() * 4
    }
}

/// Scalar `f64` oracle matching `src/quality_execute.rs` (ADR-0021 reference).
/// Returns both the quantized straight-alpha sRGB8 RGBA output and the
/// premultiplied linear `f32`-cast output for float error reporting.
pub fn resample_f64_oracle(
    src_rgba: &[u8],
    src_w: u32,
    src_h: u32,
    out_w: u32,
    out_h: u32,
    filter: FilterKind,
) -> (Vec<u8>, Vec<f32>) {
    assert_eq!(src_rgba.len(), (src_w as usize) * (src_h as usize) * 4);
    let h_taps = AxisTaps::build(src_w, out_w, filter);
    let v_taps = AxisTaps::build(src_h, out_h, filter);

    let decode_f64: [f64; 256] = std::array::from_fn(|c| decode_srgb(f64::from(c as u8) / 255.0));

    let mut inter = vec![0.0_f64; (src_h as usize) * (out_w as usize) * 4];
    for sy in 0..src_h as usize {
        let src_row = &src_rgba[sy * (src_w as usize) * 4..(sy + 1) * (src_w as usize) * 4];
        let inter_row = &mut inter[sy * (out_w as usize) * 4..(sy + 1) * (out_w as usize) * 4];
        for ox in 0..out_w as usize {
            let start = h_taps.starts[ox] as usize;
            let begin = h_taps.offsets[ox] as usize;
            let end = h_taps.offsets[ox + 1] as usize;
            let mut acc = [0.0_f64; 4];
            for (k, &w) in h_taps.weights_f64[begin..end].iter().enumerate() {
                let p = (start + k) * 4;
                let a = f64::from(src_row[p + 3]) / 255.0;
                acc[0] += decode_f64[usize::from(src_row[p])] * a * w;
                acc[1] += decode_f64[usize::from(src_row[p + 1])] * a * w;
                acc[2] += decode_f64[usize::from(src_row[p + 2])] * a * w;
                acc[3] += a * w;
            }
            inter_row[ox * 4..ox * 4 + 4].copy_from_slice(&acc);
        }
    }

    let mut out_u8 = vec![0_u8; (out_w as usize) * (out_h as usize) * 4];
    let mut out_linear = vec![0.0_f32; (out_w as usize) * (out_h as usize) * 4];

    for oy in 0..out_h as usize {
        let start = v_taps.starts[oy] as usize;
        let begin = v_taps.offsets[oy] as usize;
        let end = v_taps.offsets[oy + 1] as usize;
        for ox in 0..out_w as usize {
            let mut acc = [0.0_f64; 4];
            for (k, &w) in v_taps.weights_f64[begin..end].iter().enumerate() {
                let p = ((start + k) * (out_w as usize) + ox) * 4;
                acc[0] += inter[p] * w;
                acc[1] += inter[p + 1] * w;
                acc[2] += inter[p + 2] * w;
                acc[3] += inter[p + 3] * w;
            }
            let dst = (oy * (out_w as usize) + ox) * 4;
            out_linear[dst] = acc[0] as f32;
            out_linear[dst + 1] = acc[1] as f32;
            out_linear[dst + 2] = acc[2] as f32;
            out_linear[dst + 3] = acc[3] as f32;

            let alpha = acc[3].clamp(0.0, 1.0);
            let alpha_byte = (alpha * 255.0).round() as u8;
            if alpha_byte == 0 {
                out_u8[dst..dst + 4].copy_from_slice(&[0, 0, 0, 0]);
            } else {
                out_u8[dst] = encode_linear_srgb8(acc[0] / alpha);
                out_u8[dst + 1] = encode_linear_srgb8(acc[1] / alpha);
                out_u8[dst + 2] = encode_linear_srgb8(acc[2] / alpha);
                out_u8[dst + 3] = alpha_byte;
            }
        }
    }

    (out_u8, out_linear)
}

/// Complete correctness comparison between a candidate RGBA8 (and optional
/// linear `f32`) output and a reference output, aligned with ADR-0021 rules A–E.
#[derive(Clone, Debug)]
pub struct ComparisonMetrics {
    pub pixel_count: usize,
    pub max_abs_f32: f32,
    pub rmse_f32: f64,
    pub max_u8_err: u8,
    pub max_rgb_u8_err: u8,
    pub max_alpha_u8_err: u8,
    pub rmse_u8: f64,
    pub mean_abs_rgb_u8: f64,
    pub exact_pixel_pct: f64,
    pub exact_rgb_sample_pct: f64,
    pub exact_alpha_sample_pct: f64,
    pub transparent_black_violations: usize,
}

impl ComparisonMetrics {
    pub fn compare(
        reference_u8: &[u8],
        candidate_u8: &[u8],
        reference_linear: Option<&[f32]>,
        candidate_linear: Option<&[f32]>,
    ) -> Self {
        assert_eq!(reference_u8.len(), candidate_u8.len());
        assert_eq!(reference_u8.len() % 4, 0);
        let pixel_count = reference_u8.len() / 4;

        let mut max_abs_f32 = 0.0_f32;
        let mut sq_err_f32 = 0.0_f64;
        if let (Some(rf), Some(cf)) = (reference_linear, candidate_linear) {
            assert_eq!(rf.len(), cf.len());
            for (&r, &c) in rf.iter().zip(cf.iter()) {
                let d = (r - c).abs();
                if d > max_abs_f32 {
                    max_abs_f32 = d;
                }
                sq_err_f32 += f64::from(d) * f64::from(d);
            }
        }
        let rmse_f32 = if let Some(rf) = reference_linear {
            (sq_err_f32 / rf.len().max(1) as f64).sqrt()
        } else {
            0.0
        };

        let mut max_u8_err = 0_u8;
        let mut max_rgb_u8_err = 0_u8;
        let mut max_alpha_u8_err = 0_u8;
        let mut sq_err_u8 = 0.0_f64;
        let mut abs_rgb_sum = 0_u64;
        let mut rgb_compared = 0_usize;
        let mut rgb_exact = 0_usize;
        let mut alpha_exact = 0_usize;
        let mut exact_pixels = 0_usize;
        let mut transparent_black_violations = 0_usize;

        for (r_px, c_px) in reference_u8
            .as_chunks::<4>()
            .0
            .iter()
            .zip(candidate_u8.as_chunks::<4>().0)
        {
            // ADR-0021 rule E: candidate must emit [0, 0, 0, 0] whenever its own alpha == 0.
            if c_px[3] == 0 && (c_px[0] != 0 || c_px[1] != 0 || c_px[2] != 0) {
                transparent_black_violations += 1;
            }
            if r_px == c_px {
                exact_pixels += 1;
            }
            let a_err = r_px[3].abs_diff(c_px[3]);
            max_alpha_u8_err = max_alpha_u8_err.max(a_err);
            max_u8_err = max_u8_err.max(a_err);
            sq_err_u8 += f64::from(a_err) * f64::from(a_err);
            if a_err == 0 {
                alpha_exact += 1;
            }
            // Compare RGB where both alpha bytes are nonzero (ADR-0021 rule E).
            if r_px[3] != 0 && c_px[3] != 0 {
                for ch in 0..3 {
                    let err = r_px[ch].abs_diff(c_px[ch]);
                    max_rgb_u8_err = max_rgb_u8_err.max(err);
                    max_u8_err = max_u8_err.max(err);
                    sq_err_u8 += f64::from(err) * f64::from(err);
                    abs_rgb_sum += u64::from(err);
                    rgb_compared += 1;
                    if err == 0 {
                        rgb_exact += 1;
                    }
                }
            }
        }

        let total_compared = rgb_compared + pixel_count;
        let rmse_u8 = (sq_err_u8 / total_compared.max(1) as f64).sqrt();
        let mean_abs_rgb_u8 = abs_rgb_sum as f64 / rgb_compared.max(1) as f64;
        let exact_pixel_pct = 100.0 * exact_pixels as f64 / pixel_count.max(1) as f64;
        let exact_rgb_sample_pct = 100.0 * rgb_exact as f64 / rgb_compared.max(1) as f64;
        let exact_alpha_sample_pct = 100.0 * alpha_exact as f64 / pixel_count.max(1) as f64;

        Self {
            pixel_count,
            max_abs_f32,
            rmse_f32,
            max_u8_err,
            max_rgb_u8_err,
            max_alpha_u8_err,
            rmse_u8,
            mean_abs_rgb_u8,
            exact_pixel_pct,
            exact_rgb_sample_pct,
            exact_alpha_sample_pct,
            transparent_black_violations,
        }
    }

    /// Check ADR-0021 rule 4 `f32` bounds (A: <= 1 code, B/C: >= 99.5% or 99.9% RGB,
    /// C': >= 98% alpha, D: MAE <= 0.002, E: 0 transparent-black violations).
    pub fn passes_adr_0021_f32(&self, dark_or_tie_prone: bool) -> bool {
        let min_rgb_pct = if dark_or_tie_prone { 99.5 } else { 99.9 };
        self.max_u8_err <= 1
            && self.exact_rgb_sample_pct >= min_rgb_pct
            && self.exact_alpha_sample_pct >= 98.0
            && self.mean_abs_rgb_u8 <= 0.002
            && self.transparent_black_violations == 0
    }
}
