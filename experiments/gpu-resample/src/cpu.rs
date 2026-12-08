//! CPU reference implementations of the exact Ferrisma SDR RGBA8 linear-light
//! resampling contract:
//!   1. Single-threaded streaming ring executor (`ferrisma-kernels` NEON/AVX2),
//!      matching Ferrisma's bounded-memory row-ring model.
//!   2. Multi-threaded parallel executor (`ferrisma-kernels` NEON/AVX2 +
//!      `std::thread::scope`), measuring peak in-memory multicore CPU throughput.
//!   3. Real `ferrisma::pipeline::transcode_with` comparison using a zero-encode
//!      `RawRgbaCaptureBackend` over lossless WebP inputs to verify exact
//!      bit-identity against Ferrisma's production executor and record real
//!      engine `timings.transform` and `peak_managed_bytes`.

use std::num::NonZeroUsize;
use std::time::{Duration, Instant};

use ferrisma::pipeline::{
    EncodeError, EncodeErrorKind, EncodeRequest, EncodedImage, EncoderBackend, ImageFormat,
    InputProfilePolicy, OutputFormat, OutputGeometry, OutputSettings, ResizeFilter, RowEncoder,
    Threads, TransformOptions, WebpOptions, WorkingPrecision, transcode_with,
};
use ferrisma_kernels::Kernels;

use crate::contract::{AxisTaps, FilterKind, SrgbTables};

const VERTICAL_STACK_TAPS: usize = 64;

#[derive(Clone, Debug)]
pub struct CpuRunStats {
    pub tap_build: Duration,
    pub compute: Duration,
    pub total: Duration,
    pub working_buffer_bytes: usize,
    pub kernel_level: &'static str,
    pub threads: usize,
}

#[derive(Clone, Debug)]
pub struct FerrismaRunStats {
    pub decode: Duration,
    pub transform: Duration,
    pub total: Duration,
    pub peak_managed_bytes: usize,
    pub kernel_level: String,
    pub transform_threads: usize,
}

#[inline]
fn linearize_rgba8_row(src_row: &[u8], decode_lut: &[f32; 256], out: &mut [f32]) {
    for (px, dst) in src_row
        .as_chunks::<4>()
        .0
        .iter()
        .zip(out.as_chunks_mut::<4>().0)
    {
        let a = f32::from(px[3]) / 255.0;
        dst[0] = decode_lut[usize::from(px[0])] * a;
        dst[1] = decode_lut[usize::from(px[1])] * a;
        dst[2] = decode_lut[usize::from(px[2])] * a;
        dst[3] = a;
    }
}

#[inline]
fn quantize_rgba8_row(acc: &[f32], tables: &SrgbTables, out_row: &mut [u8]) {
    for (px, dst) in acc
        .as_chunks::<4>()
        .0
        .iter()
        .zip(out_row.as_chunks_mut::<4>().0)
    {
        let alpha = px[3].clamp(0.0, 1.0);
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let alpha_byte = (alpha * 255.0).round() as u8;
        if alpha_byte == 0 {
            dst[0] = 0;
            dst[1] = 0;
            dst[2] = 0;
            dst[3] = 0;
        } else {
            dst[0] = tables.encode(px[0] / alpha);
            dst[1] = tables.encode(px[1] / alpha);
            dst[2] = tables.encode(px[2] / alpha);
            dst[3] = alpha_byte;
        }
    }
}

/// Single-threaded streaming ring CPU resampler using `ferrisma-kernels`
/// (`Kernels::best()` = NEON on Apple M1 Ultra, AVX2 on x86-64).
///
/// Mirrors Ferrisma's sequential bounded-ring executor: only `ring_capacity`
/// horizontal rows live in memory at any instant rather than a full
/// `out_w * src_h * 16 B` intermediate frame.
#[allow(clippy::too_many_arguments)]
pub fn resample_cpu_streaming_1t(
    src_rgba: &[u8],
    src_w: u32,
    src_h: u32,
    out_w: u32,
    out_h: u32,
    filter: FilterKind,
    tables: &SrgbTables,
    capture_linear: bool,
) -> (Vec<u8>, Option<Vec<f32>>, CpuRunStats) {
    assert_eq!(src_rgba.len(), (src_w as usize) * (src_h as usize) * 4);
    let kernels = Kernels::best();
    let t_total = Instant::now();

    let t_taps = Instant::now();
    let h_axis = AxisTaps::build(src_w, out_w, filter);
    let v_axis = AxisTaps::build(src_h, out_h, filter);
    let h_taps = h_axis.to_kernel_taps();
    let tap_build = t_taps.elapsed();

    let t_compute = Instant::now();
    let ring_capacity = (v_axis.max_run as usize).max(1);
    let out_row_f32_len = (out_w as usize) * 4;
    let src_row_f32_len = (src_w as usize) * 4;

    let mut linear_row = vec![0.0_f32; src_row_f32_len];
    let mut ring: Vec<Vec<f32>> = (0..ring_capacity)
        .map(|_| vec![0.0_f32; out_row_f32_len])
        .collect();
    let mut vert_acc = vec![0.0_f32; out_row_f32_len];
    let mut out_u8 = vec![0_u8; (out_w as usize) * (out_h as usize) * 4];
    let mut out_linear =
        capture_linear.then(|| vec![0.0_f32; (out_w as usize) * (out_h as usize) * 4]);

    let mut next_source_row = 0_usize;
    let src_row_bytes = (src_w as usize) * 4;

    for oy in 0..out_h as usize {
        let start_y = v_axis.starts[oy] as usize;
        let w_begin = v_axis.offsets[oy] as usize;
        let w_end = v_axis.offsets[oy + 1] as usize;
        let tap_count = w_end - w_begin;
        let needed_last = start_y + tap_count;

        while next_source_row < needed_last {
            let src_row =
                &src_rgba[next_source_row * src_row_bytes..(next_source_row + 1) * src_row_bytes];
            linearize_rgba8_row(src_row, &tables.decode_u8, &mut linear_row);
            let slot = next_source_row % ring_capacity;
            kernels
                .horizontal_rgba(&linear_row, &h_taps, &mut ring[slot])
                .expect("horizontal_rgba shape matches");
            next_source_row += 1;
        }

        let weights = &v_axis.weights_f32[w_begin..w_end];
        let mut first_chunk = true;
        let mut offset = 0_usize;
        while offset < tap_count {
            let chunk = (tap_count - offset).min(VERTICAL_STACK_TAPS);
            let mut row_refs: [&[f32]; VERTICAL_STACK_TAPS] = [&[]; VERTICAL_STACK_TAPS];
            for (k, slot_ref) in row_refs.iter_mut().enumerate().take(chunk) {
                let sy = start_y + offset + k;
                *slot_ref = ring[sy % ring_capacity].as_slice();
            }
            let w_slice = &weights[offset..offset + chunk];
            if first_chunk {
                kernels
                    .vertical_rgba(&row_refs[..chunk], w_slice, &mut vert_acc)
                    .expect("vertical_rgba shape matches");
                first_chunk = false;
            } else {
                kernels
                    .vertical_rgba_add(&row_refs[..chunk], w_slice, &mut vert_acc)
                    .expect("vertical_rgba_add shape matches");
            }
            offset += chunk;
        }

        let dst_row = &mut out_u8[oy * (out_w as usize) * 4..(oy + 1) * (out_w as usize) * 4];
        quantize_rgba8_row(&vert_acc, tables, dst_row);
        if let Some(ref mut lin) = out_linear {
            lin[oy * out_row_f32_len..(oy + 1) * out_row_f32_len].copy_from_slice(&vert_acc);
        }
    }

    let compute = t_compute.elapsed();
    let total = t_total.elapsed();
    let working_buffer_bytes =
        (src_row_f32_len + ring_capacity * out_row_f32_len + out_row_f32_len)
            * std::mem::size_of::<f32>()
            + h_axis.buffer_bytes()
            + v_axis.buffer_bytes();

    (
        out_u8,
        out_linear,
        CpuRunStats {
            tap_build,
            compute,
            total,
            working_buffer_bytes,
            kernel_level: kernels.level().name(),
            threads: 1,
        },
    )
}

/// Multi-threaded CPU resampler using `ferrisma-kernels` (`Kernels::best()`)
/// and `std::thread::scope` (no external threadpool dependency, ADR-0022).
///
/// Materializes the `out_w * src_h * 16 B` intermediate buffer (matching the
/// GPU's two-pass memory topology) and splits rows evenly across `threads`
/// workers for maximum lock-free CPU NEON/AVX2 throughput.
#[allow(clippy::too_many_arguments)]
pub fn resample_cpu_parallel(
    src_rgba: &[u8],
    src_w: u32,
    src_h: u32,
    out_w: u32,
    out_h: u32,
    filter: FilterKind,
    tables: &SrgbTables,
    threads: usize,
    capture_linear: bool,
) -> (Vec<u8>, Option<Vec<f32>>, CpuRunStats) {
    assert_eq!(src_rgba.len(), (src_w as usize) * (src_h as usize) * 4);
    let threads = threads.max(1);
    if threads == 1 {
        return resample_cpu_streaming_1t(
            src_rgba,
            src_w,
            src_h,
            out_w,
            out_h,
            filter,
            tables,
            capture_linear,
        );
    }

    let kernels = Kernels::best();
    let t_total = Instant::now();

    let t_taps = Instant::now();
    let h_axis = AxisTaps::build(src_w, out_w, filter);
    let v_axis = AxisTaps::build(src_h, out_h, filter);
    let h_taps = h_axis.to_kernel_taps();
    let tap_build = t_taps.elapsed();

    let t_compute = Instant::now();
    let src_row_bytes = (src_w as usize) * 4;
    let src_row_f32_len = (src_w as usize) * 4;
    let out_row_f32_len = (out_w as usize) * 4;
    let out_row_bytes = (out_w as usize) * 4;

    let mut inter = vec![0.0_f32; (src_h as usize) * out_row_f32_len];
    let mut out_u8 = vec![0_u8; (out_h as usize) * out_row_bytes];
    let mut out_linear = capture_linear.then(|| vec![0.0_f32; (out_h as usize) * out_row_f32_len]);

    // Phase 1: horizontal pass (linearize + premultiply + horizontal_rgba).
    let h_rows_per_chunk = (src_h as usize).div_ceil(threads).max(1);
    std::thread::scope(|scope| {
        for (chunk_idx, inter_chunk) in inter
            .chunks_mut(h_rows_per_chunk * out_row_f32_len)
            .enumerate()
        {
            let y_start = chunk_idx * h_rows_per_chunk;
            let row_count = inter_chunk.len() / out_row_f32_len;
            let h_taps_ref = &h_taps;
            scope.spawn(move || {
                let mut linear_row = vec![0.0_f32; src_row_f32_len];
                for local_y in 0..row_count {
                    let sy = y_start + local_y;
                    let src_row = &src_rgba[sy * src_row_bytes..(sy + 1) * src_row_bytes];
                    linearize_rgba8_row(src_row, &tables.decode_u8, &mut linear_row);
                    let dst = &mut inter_chunk
                        [local_y * out_row_f32_len..(local_y + 1) * out_row_f32_len];
                    kernels
                        .horizontal_rgba(&linear_row, h_taps_ref, dst)
                        .expect("horizontal_rgba shape matches");
                }
            });
        }
    });

    // Phase 2: vertical pass + unpremultiply + exact sRGB8 encode.
    let v_rows_per_chunk = (out_h as usize).div_ceil(threads).max(1);
    let inter_ref = inter.as_slice();
    let v_axis_ref = &v_axis;

    if let Some(ref mut lin_buf) = out_linear {
        std::thread::scope(|scope| {
            for (chunk_idx, (out_chunk, lin_chunk)) in out_u8
                .chunks_mut(v_rows_per_chunk * out_row_bytes)
                .zip(lin_buf.chunks_mut(v_rows_per_chunk * out_row_f32_len))
                .enumerate()
            {
                let y_start = chunk_idx * v_rows_per_chunk;
                let row_count = out_chunk.len() / out_row_bytes;
                scope.spawn(move || {
                    let mut vert_acc = vec![0.0_f32; out_row_f32_len];
                    for local_y in 0..row_count {
                        let oy = y_start + local_y;
                        eval_vertical_row(
                            kernels,
                            inter_ref,
                            out_row_f32_len,
                            v_axis_ref,
                            oy,
                            &mut vert_acc,
                        );
                        let dst_u8 =
                            &mut out_chunk[local_y * out_row_bytes..(local_y + 1) * out_row_bytes];
                        quantize_rgba8_row(&vert_acc, tables, dst_u8);
                        lin_chunk[local_y * out_row_f32_len..(local_y + 1) * out_row_f32_len]
                            .copy_from_slice(&vert_acc);
                    }
                });
            }
        });
    } else {
        std::thread::scope(|scope| {
            for (chunk_idx, out_chunk) in out_u8
                .chunks_mut(v_rows_per_chunk * out_row_bytes)
                .enumerate()
            {
                let y_start = chunk_idx * v_rows_per_chunk;
                let row_count = out_chunk.len() / out_row_bytes;
                scope.spawn(move || {
                    let mut vert_acc = vec![0.0_f32; out_row_f32_len];
                    for local_y in 0..row_count {
                        let oy = y_start + local_y;
                        eval_vertical_row(
                            kernels,
                            inter_ref,
                            out_row_f32_len,
                            v_axis_ref,
                            oy,
                            &mut vert_acc,
                        );
                        let dst_u8 =
                            &mut out_chunk[local_y * out_row_bytes..(local_y + 1) * out_row_bytes];
                        quantize_rgba8_row(&vert_acc, tables, dst_u8);
                    }
                });
            }
        });
    }

    let compute = t_compute.elapsed();
    let total = t_total.elapsed();
    let working_buffer_bytes = inter.len() * std::mem::size_of::<f32>()
        + threads * (src_row_f32_len + out_row_f32_len) * std::mem::size_of::<f32>()
        + h_axis.buffer_bytes()
        + v_axis.buffer_bytes();

    (
        out_u8,
        out_linear,
        CpuRunStats {
            tap_build,
            compute,
            total,
            working_buffer_bytes,
            kernel_level: kernels.level().name(),
            threads,
        },
    )
}

#[inline]
fn eval_vertical_row(
    kernels: Kernels,
    inter: &[f32],
    out_row_f32_len: usize,
    v_axis: &AxisTaps,
    oy: usize,
    vert_acc: &mut [f32],
) {
    let start_y = v_axis.starts[oy] as usize;
    let w_begin = v_axis.offsets[oy] as usize;
    let w_end = v_axis.offsets[oy + 1] as usize;
    let tap_count = w_end - w_begin;
    let weights = &v_axis.weights_f32[w_begin..w_end];

    let mut first_chunk = true;
    let mut offset = 0_usize;
    while offset < tap_count {
        let chunk = (tap_count - offset).min(VERTICAL_STACK_TAPS);
        let mut row_refs: [&[f32]; VERTICAL_STACK_TAPS] = [&[]; VERTICAL_STACK_TAPS];
        for (k, slot_ref) in row_refs.iter_mut().enumerate().take(chunk) {
            let sy = start_y + offset + k;
            *slot_ref = &inter[sy * out_row_f32_len..(sy + 1) * out_row_f32_len];
        }
        let w_slice = &weights[offset..offset + chunk];
        if first_chunk {
            kernels
                .vertical_rgba(&row_refs[..chunk], w_slice, vert_acc)
                .expect("vertical_rgba shape matches");
            first_chunk = false;
        } else {
            kernels
                .vertical_rgba_add(&row_refs[..chunk], w_slice, vert_acc)
                .expect("vertical_rgba_add shape matches");
        }
        offset += chunk;
    }
}

/// Multi-target CPU batch: resize 1 in-memory `u8` RGBA source into `targets`
/// sequentially using `threads` workers per target (peak working memory = max
/// single target, matching our GPU batch buffer reuse).
pub fn resample_cpu_batch(
    src_rgba: &[u8],
    src_w: u32,
    src_h: u32,
    targets: &[(u32, u32)],
    filter: FilterKind,
    tables: &SrgbTables,
    threads: usize,
) -> (Vec<Vec<u8>>, Duration, usize) {
    let t0 = Instant::now();
    let mut outputs = Vec::with_capacity(targets.len());
    let mut peak_working = 0_usize;
    for &(out_w, out_h) in targets {
        let (out, _, stats) = resample_cpu_parallel(
            src_rgba, src_w, src_h, out_w, out_h, filter, tables, threads, false,
        );
        peak_working = peak_working.max(stats.working_buffer_bytes);
        outputs.push(out);
    }
    (outputs, t0.elapsed(), peak_working)
}

/// Encode an RGBA8 buffer to lossless WebP (`exact = true`, level 0) so we can
/// feed the exact pixel values into `ferrisma::pipeline::transcode_with`.
pub fn encode_lossless_webp_rgba(rgba: &[u8], width: u32, height: u32) -> Vec<u8> {
    assert_eq!(rgba.len(), (width as usize) * (height as usize) * 4);
    let config = webp::api::encode::Config::new()
        .lossless_level(0)
        .expect("lossless level 0 is valid")
        .exact(true);
    let mut argb: Vec<u32> = rgba
        .as_chunks::<4>()
        .0
        .iter()
        .map(|px| u32::from_be_bytes([px[3], px[0], px[1], px[2]]))
        .collect();
    let mut picture =
        webp::api::encode::Picture::from_argb(argb.as_mut_slice(), width, height, width as usize)
            .expect("from_argb succeeds");
    let mut encoded = Vec::new();
    webp::api::encode::Encoder::new(&config)
        .encode_to(&mut picture, |chunk| {
            encoded.extend_from_slice(chunk);
            true
        })
        .expect("lossless webp encode succeeds");
    encoded
}

struct RawRgbaCaptureBackend;

struct RawRgbaRowSink {
    width: usize,
    bytes: Vec<u8>,
}

impl RowEncoder for RawRgbaRowSink {
    fn write_row(&mut self, _y: u32, rgba: &[u8]) -> Result<(), EncodeError> {
        if rgba.len() != self.width * 4 {
            return Err(EncodeError::new(
                EncodeErrorKind::Failed,
                "row width mismatch",
            ));
        }
        self.bytes.extend_from_slice(rgba);
        Ok(())
    }

    fn finish(self: Box<Self>) -> Result<EncodedImage, EncodeError> {
        let len = self.bytes.len();
        Ok(EncodedImage::new(
            OutputFormat::WebP,
            self.bytes,
            len,
            false,
        ))
    }
}

impl EncoderBackend for RawRgbaCaptureBackend {
    fn format(&self) -> OutputFormat {
        OutputFormat::WebP
    }

    fn name(&self) -> &'static str {
        "raw-rgba-capture"
    }

    fn required_frame_bytes(&self, request: &EncodeRequest) -> Result<usize, EncodeError> {
        Ok((request.width as usize) * (request.height as usize) * 4)
    }

    fn begin(&self, request: &EncodeRequest) -> Result<Box<dyn RowEncoder>, EncodeError> {
        let capacity = (request.width as usize) * (request.height as usize) * 4;
        Ok(Box::new(RawRgbaRowSink {
            width: request.width as usize,
            bytes: Vec::with_capacity(capacity),
        }))
    }
}

/// Run Ferrisma's actual `pipeline::transcode_with` executor on a lossless WebP
/// input and capture the raw output RGBA8 rows directly (no output encoding
/// overhead), reporting real `timings.transform` and `peak_managed_bytes`.
pub fn run_ferrisma_pipeline(
    webp_bytes: &[u8],
    out_w: u32,
    out_h: u32,
    filter: FilterKind,
    threads: Option<usize>,
    f64_reference: bool,
) -> (Vec<u8>, FerrismaRunStats) {
    let resize_filter = match filter {
        FilterKind::Lanczos3 => ResizeFilter::Lanczos3,
        FilterKind::Area => ResizeFilter::Area,
        FilterKind::CatmullRom => {
            panic!("ferrisma production pipeline supports Lanczos3 and Area only")
        }
    };
    let transform_threads = match threads {
        None => Threads::Automatic,
        Some(n) => Threads::Count(NonZeroUsize::new(n).expect("threads >= 1")),
    };
    let precision = if f64_reference {
        WorkingPrecision::F64Reference
    } else {
        WorkingPrecision::F32
    };
    let options = TransformOptions::new(OutputGeometry::Exact {
        width: out_w,
        height: out_h,
    })
    .with_output(OutputSettings::WebP(WebpOptions::default()))
    .with_filter(resize_filter)
    .with_precision(precision)
    .with_profile_policy(InputProfilePolicy::AssumeSrgbIfMissing)
    .with_transform_threads(transform_threads)
    .with_max_managed_bytes(2 * 1024 * 1024 * 1024)
    .with_max_input_bytes(256 * 1024 * 1024)
    .with_max_output_bytes(256 * 1024 * 1024);

    let output = transcode_with(
        webp_bytes,
        ImageFormat::WebP,
        &options,
        &RawRgbaCaptureBackend,
    )
    .expect("ferrisma::pipeline::transcode_with succeeds");

    let stats = FerrismaRunStats {
        decode: output.report.timings.decode,
        transform: output.report.timings.transform,
        total: output.report.timings.total,
        peak_managed_bytes: output.report.peak_managed_bytes,
        kernel_level: format!("{:?}", output.report.kernel_level),
        transform_threads: output.report.transform_threads,
    };
    (output.bytes, stats)
}
