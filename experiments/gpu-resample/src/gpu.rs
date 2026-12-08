//! Bounded `wgpu` compute pipeline for Ferrisma SDR RGBA8 linear-light
//! resampling (issue #63).
//!
//! Measures:
//! - Cold device + shader/pipeline initialization time (one-shot CLI cost).
//! - Warm steady-state per-stage timings:
//!   - tap build (CPU `f64` -> `f32`)
//!   - buffer allocation + host->GPU upload (`alloc_and_upload`) vs upload into
//!     reusable pre-allocated buffers (`upload_reused`)
//!   - command encode + GPU compute dispatch + submit (`dispatch_and_submit`)
//!   - hardware GPU timestamp query kernel time (Pass 1 horizontal + Pass 2
//!     vertical, when `Features::TIMESTAMP_QUERY` is supported by the adapter)
//!   - GPU sync + readback map + host memcpy (`sync_and_readback`)
//!   - uninflated end-to-end latency (single submission, no artificial barriers)
//! - Exact GPU buffer footprint (device storage buffers + staging buffers).
//! - Single-target AND multi-target batch (1 upload -> N target resizes).
//! - Both `f32` intermediate (16 B/px) and IEEE-754 `f16` intermediate (8 B/px)
//!   storage modes.

use std::sync::mpsc;
use std::time::{Duration, Instant};

use bytemuck::{Pod, Zeroable};
use wgpu::util::DeviceExt;

use crate::contract::{AxisTaps, FilterKind, SrgbTables};
use crate::shaders::{
    HORIZ_F16_WGSL, HORIZ_F32_WGSL, VERT_F16_LINEAR_WGSL, VERT_F16_U8_WGSL, VERT_F32_LINEAR_WGSL,
    VERT_F32_U8_WGSL,
};

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
struct HorizParams {
    src_w: u32,
    src_h: u32,
    out_w: u32,
    _pad: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
struct VertParams {
    out_w: u32,
    src_h: u32,
    out_h: u32,
    _pad: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IntermediatePrecision {
    F32,
    F16,
}

impl IntermediatePrecision {
    pub const fn name(self) -> &'static str {
        match self {
            Self::F32 => "f32",
            Self::F16 => "f16",
        }
    }

    pub const fn bytes_per_pixel(self) -> usize {
        match self {
            Self::F32 => 16,
            Self::F16 => 8,
        }
    }
}

#[derive(Clone, Debug)]
pub struct AdapterSummary {
    pub name: String,
    pub backend: String,
    pub device_type: String,
    pub vendor: u32,
    pub device: u32,
    pub driver: String,
    pub driver_info: String,
    pub max_buffer_size: u64,
    pub max_storage_buffer_binding_size: u64,
    pub supports_timestamp_query: bool,
    pub timestamp_period_ns: f32,
}

#[derive(Clone, Debug)]
pub struct GpuInitTimings {
    pub adapter_and_device: Duration,
    pub pipeline_compile: Duration,
    pub total_cold_init: Duration,
}

#[derive(Clone, Debug)]
pub struct GpuRunTimings {
    pub tap_build: Duration,
    pub upload: Duration,
    pub encode_and_submit: Duration,
    pub sync_and_readback: Duration,
    pub end_to_end: Duration,
    /// Hardware GPU kernel time for Pass 1 (horizontal) via timestamp queries,
    /// if supported by the adapter.
    pub gpu_pass1_horiz: Option<Duration>,
    /// Hardware GPU kernel time for Pass 2 (vertical) via timestamp queries,
    /// if supported by the adapter.
    pub gpu_pass2_vert: Option<Duration>,
    /// Sum of Pass 1 + Pass 2 hardware GPU timestamps.
    pub gpu_kernel_total: Option<Duration>,
    /// Total device + staging buffer bytes live during execution.
    pub gpu_buffer_bytes: usize,
}

#[derive(Clone, Debug)]
pub struct GpuBatchTimings {
    pub tap_build: Duration,
    pub upload: Duration,
    pub encode_and_submit: Duration,
    pub sync_and_readback: Duration,
    pub end_to_end: Duration,
    pub gpu_kernel_total: Option<Duration>,
    pub gpu_buffer_bytes: usize,
}

/// Persistent GPU compute context (amortized across runs in a long-lived
/// `Engine`; creation time is measured separately as `GpuInitTimings`).
pub struct GpuContext {
    pub adapter_summary: AdapterSummary,
    pub init_timings: GpuInitTimings,
    device: wgpu::Device,
    queue: wgpu::Queue,
    horiz_f32_pipeline: wgpu::ComputePipeline,
    horiz_f16_pipeline: wgpu::ComputePipeline,
    vert_f32_u8_pipeline: wgpu::ComputePipeline,
    vert_f32_linear_pipeline: wgpu::ComputePipeline,
    vert_f16_u8_pipeline: wgpu::ComputePipeline,
    vert_f16_linear_pipeline: wgpu::ComputePipeline,
    srgb_decode_buf: wgpu::Buffer,
    srgb_bucket_buf: wgpu::Buffer,
    srgb_threshold_buf: wgpu::Buffer,
    lut_bytes: usize,
}

impl GpuContext {
    pub fn new(tables: &SrgbTables) -> Result<Self, String> {
        let t_total = Instant::now();
        let t_dev = Instant::now();

        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends: wgpu::Backends::PRIMARY,
            ..wgpu::InstanceDescriptor::new_without_display_handle()
        });

        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: None,
            force_fallback_adapter: false,
            apply_limit_buckets: false,
        }))
        .map_err(|e| format!("failed to acquire wgpu adapter: {e}"))?;

        let info = adapter.get_info();
        let adapter_limits = adapter.limits();
        let supports_timestamp = adapter.features().contains(wgpu::Features::TIMESTAMP_QUERY);
        let required_features = if supports_timestamp {
            wgpu::Features::TIMESTAMP_QUERY
        } else {
            wgpu::Features::empty()
        };

        // Note: 42 MP intermediate (`3840 * 5304 * 16 = 325.9 MB`) exceeds the
        // default WebGPU 128 MiB storage-buffer binding limit and 256 MiB
        // max-buffer limit, so we request the adapter's full limits.
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("ferrisma-gpu-resample-device"),
            required_features,
            required_limits: adapter_limits.clone(),
            memory_hints: wgpu::MemoryHints::Performance,
            ..Default::default()
        }))
        .map_err(|e| format!("failed to request wgpu device: {e}"))?;

        let adapter_and_device = t_dev.elapsed();
        let timestamp_period_ns = queue.get_timestamp_period();

        let t_pipe = Instant::now();
        let horiz_f32_pipeline = build_pipeline(&device, "horiz_f32", HORIZ_F32_WGSL);
        let horiz_f16_pipeline = build_pipeline(&device, "horiz_f16", HORIZ_F16_WGSL);
        let vert_f32_u8_pipeline = build_pipeline(&device, "vert_f32_u8", VERT_F32_U8_WGSL);
        let vert_f32_linear_pipeline =
            build_pipeline(&device, "vert_f32_linear", VERT_F32_LINEAR_WGSL);
        let vert_f16_u8_pipeline = build_pipeline(&device, "vert_f16_u8", VERT_F16_U8_WGSL);
        let vert_f16_linear_pipeline =
            build_pipeline(&device, "vert_f16_linear", VERT_F16_LINEAR_WGSL);

        let srgb_decode_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("srgb_decode_lut"),
            contents: bytemuck::cast_slice(&tables.decode_u8),
            usage: wgpu::BufferUsages::STORAGE,
        });
        let srgb_bucket_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("srgb_bucket_code"),
            contents: bytemuck::cast_slice(&tables.bucket_code_u32),
            usage: wgpu::BufferUsages::STORAGE,
        });
        let srgb_threshold_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("srgb_threshold"),
            contents: bytemuck::cast_slice(&tables.threshold),
            usage: wgpu::BufferUsages::STORAGE,
        });
        let lut_bytes = std::mem::size_of_val(&tables.decode_u8)
            + tables.bucket_code_u32.len() * 4
            + std::mem::size_of_val(&tables.threshold);

        let pipeline_compile = t_pipe.elapsed();
        let total_cold_init = t_total.elapsed();

        let adapter_summary = AdapterSummary {
            name: info.name,
            backend: format!("{:?}", info.backend),
            device_type: format!("{:?}", info.device_type),
            vendor: info.vendor,
            device: info.device,
            driver: info.driver,
            driver_info: info.driver_info,
            max_buffer_size: adapter_limits.max_buffer_size,
            max_storage_buffer_binding_size: adapter_limits.max_storage_buffer_binding_size,
            supports_timestamp_query: supports_timestamp,
            timestamp_period_ns,
        };

        Ok(Self {
            adapter_summary,
            init_timings: GpuInitTimings {
                adapter_and_device,
                pipeline_compile,
                total_cold_init,
            },
            device,
            queue,
            horiz_f32_pipeline,
            horiz_f16_pipeline,
            vert_f32_u8_pipeline,
            vert_f32_linear_pipeline,
            vert_f16_u8_pipeline,
            vert_f16_linear_pipeline,
            srgb_decode_buf,
            srgb_bucket_buf,
            srgb_threshold_buf,
            lut_bytes,
        })
    }

    /// Execute one single-target resize with fresh per-image buffer allocation
    /// (realistic for one-shot transcoding of arbitrary image dimensions).
    #[allow(clippy::too_many_arguments)]
    pub fn resample_fresh_buffers(
        &self,
        src_rgba: &[u8],
        src_w: u32,
        src_h: u32,
        out_w: u32,
        out_h: u32,
        filter: FilterKind,
        precision: IntermediatePrecision,
    ) -> (Vec<u8>, GpuRunTimings) {
        let t_total = Instant::now();

        let t_taps = Instant::now();
        let h_taps = AxisTaps::build(src_w, out_w, filter);
        let v_taps = AxisTaps::build(src_h, out_h, filter);
        let tap_build = t_taps.elapsed();

        let t_upload = Instant::now();
        let resources =
            self.allocate_single_resources(src_w, src_h, out_w, out_h, &h_taps, &v_taps, precision);
        self.queue.write_buffer(&resources.src_buf, 0, src_rgba);
        let upload = t_upload.elapsed();

        let (out_u8, encode_and_submit, sync_and_readback, ts) =
            self.execute_single_resources(&resources, precision);
        let end_to_end = t_total.elapsed();

        (
            out_u8,
            GpuRunTimings {
                tap_build,
                upload,
                encode_and_submit,
                sync_and_readback,
                end_to_end,
                gpu_pass1_horiz: ts.map(|(p1, _)| p1),
                gpu_pass2_vert: ts.map(|(_, p2)| p2),
                gpu_kernel_total: ts.map(|(p1, p2)| p1 + p2),
                gpu_buffer_bytes: resources.total_bytes,
            },
        )
    }

    /// Prepare pre-allocated reusable buffers + bind groups for a fixed
    /// `(src_w, src_h) -> (out_w, out_h)` geometry, measuring the steady-state
    /// warm-buffer fast path (zero per-frame GPU allocation).
    pub fn prepare_single(
        &self,
        src_w: u32,
        src_h: u32,
        out_w: u32,
        out_h: u32,
        filter: FilterKind,
        precision: IntermediatePrecision,
    ) -> PreparedSingle {
        let t_taps = Instant::now();
        let h_taps = AxisTaps::build(src_w, out_w, filter);
        let v_taps = AxisTaps::build(src_h, out_h, filter);
        let tap_build = t_taps.elapsed();
        let resources =
            self.allocate_single_resources(src_w, src_h, out_w, out_h, &h_taps, &v_taps, precision);
        PreparedSingle {
            resources,
            precision,
            tap_build,
        }
    }

    /// Run using pre-allocated buffers (measures `write_buffer` upload +
    /// dispatch + sync + readback without buffer allocation overhead).
    pub fn run_prepared(
        &self,
        prepared: &PreparedSingle,
        src_rgba: &[u8],
    ) -> (Vec<u8>, GpuRunTimings) {
        let t_total = Instant::now();
        let t_upload = Instant::now();
        self.queue
            .write_buffer(&prepared.resources.src_buf, 0, src_rgba);
        let upload = t_upload.elapsed();

        let (out_u8, encode_and_submit, sync_and_readback, ts) =
            self.execute_single_resources(&prepared.resources, prepared.precision);
        let end_to_end = t_total.elapsed();

        (
            out_u8,
            GpuRunTimings {
                tap_build: Duration::ZERO,
                upload,
                encode_and_submit,
                sync_and_readback,
                end_to_end,
                gpu_pass1_horiz: ts.map(|(p1, _)| p1),
                gpu_pass2_vert: ts.map(|(_, p2)| p2),
                gpu_kernel_total: ts.map(|(p1, p2)| p1 + p2),
                gpu_buffer_bytes: prepared.resources.total_bytes,
            },
        )
    }

    /// Diagnostic helper: measure pure upload (`write_buffer` + submit + poll)
    /// and pure readback (`copy_buffer_to_buffer` + map + poll + memcpy)
    /// separately so we know each transfer stage's standalone cost.
    pub fn measure_isolated_transfers(
        &self,
        prepared: &PreparedSingle,
        src_rgba: &[u8],
    ) -> (Duration, Duration) {
        // Upload isolated: stage + submit empty encoder + wait for GPU to consume.
        let t_up = Instant::now();
        self.queue
            .write_buffer(&prepared.resources.src_buf, 0, src_rgba);
        let empty = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("upload_fence"),
            });
        self.queue.submit(Some(empty.finish()));
        let _ = self.device.poll(wgpu::PollType::wait_indefinitely());
        let isolated_upload = t_up.elapsed();

        // Readback isolated: copy output -> staging + submit + map + memcpy + unmap.
        let t_rb = Instant::now();
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("readback_fence"),
            });
        encoder.copy_buffer_to_buffer(
            &prepared.resources.out_buf,
            0,
            &prepared.resources.readback_buf,
            0,
            prepared.resources.out_bytes as u64,
        );
        self.queue.submit(Some(encoder.finish()));
        let _bytes = read_buffer_bytes(
            &self.device,
            &prepared.resources.readback_buf,
            prepared.resources.out_bytes,
        );
        let isolated_readback = t_rb.elapsed();

        (isolated_upload, isolated_readback)
    }

    /// Correctness verification helper: runs the vertical pass to emit raw
    /// premultiplied linear `f32` RGBA samples (before quantization) so we can
    /// report exact `max_abs_f32` and `rmse_f32` against CPU `f32` and `f64`.
    #[allow(clippy::too_many_arguments)]
    pub fn resample_linear_f32(
        &self,
        src_rgba: &[u8],
        src_w: u32,
        src_h: u32,
        out_w: u32,
        out_h: u32,
        filter: FilterKind,
        precision: IntermediatePrecision,
    ) -> Vec<f32> {
        let h_taps = AxisTaps::build(src_w, out_w, filter);
        let v_taps = AxisTaps::build(src_h, out_h, filter);

        let src_buf = self
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("lin_src"),
                contents: src_rgba,
                usage: wgpu::BufferUsages::STORAGE,
            });
        let h_params_buf = self
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("lin_h_params"),
                contents: bytemuck::bytes_of(&HorizParams {
                    src_w,
                    src_h,
                    out_w,
                    _pad: 0,
                }),
                usage: wgpu::BufferUsages::UNIFORM,
            });
        let h_starts = create_storage_init(&self.device, "lin_h_starts", &h_taps.starts);
        let h_offsets = create_storage_init(&self.device, "lin_h_offsets", &h_taps.offsets);
        let h_weights = create_storage_init(&self.device, "lin_h_weights", &h_taps.weights_f32);

        let inter_bytes = (out_w as u64) * (src_h as u64) * (precision.bytes_per_pixel() as u64);
        let inter_buf = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("lin_inter"),
            size: inter_bytes.max(16),
            usage: wgpu::BufferUsages::STORAGE,
            mapped_at_creation: false,
        });

        let v_params_buf = self
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("lin_v_params"),
                contents: bytemuck::bytes_of(&VertParams {
                    out_w,
                    src_h,
                    out_h,
                    _pad: 0,
                }),
                usage: wgpu::BufferUsages::UNIFORM,
            });
        let v_starts = create_storage_init(&self.device, "lin_v_starts", &v_taps.starts);
        let v_offsets = create_storage_init(&self.device, "lin_v_offsets", &v_taps.offsets);
        let v_weights = create_storage_init(&self.device, "lin_v_weights", &v_taps.weights_f32);

        let out_bytes = (out_w as usize) * (out_h as usize) * 16;
        let out_buf = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("lin_out"),
            size: (out_bytes as u64).max(16),
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });
        let readback_buf = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("lin_readback"),
            size: (out_bytes as u64).max(16),
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let (h_pipe, v_pipe) = match precision {
            IntermediatePrecision::F32 => {
                (&self.horiz_f32_pipeline, &self.vert_f32_linear_pipeline)
            }
            IntermediatePrecision::F16 => {
                (&self.horiz_f16_pipeline, &self.vert_f16_linear_pipeline)
            }
        };

        let h_bg = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("lin_h_bg"),
            layout: &h_pipe.get_bind_group_layout(0),
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: h_params_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: src_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: self.srgb_decode_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: h_starts.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: h_offsets.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 5,
                    resource: h_weights.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 6,
                    resource: inter_buf.as_entire_binding(),
                },
            ],
        });

        let v_bg = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("lin_v_bg"),
            layout: &v_pipe.get_bind_group_layout(0),
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: v_params_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: inter_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: v_starts.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: v_offsets.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: v_weights.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 5,
                    resource: out_buf.as_entire_binding(),
                },
            ],
        });

        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("lin_encoder"),
            });
        {
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("lin_horiz"),
                timestamp_writes: None,
            });
            pass.set_pipeline(h_pipe);
            pass.set_bind_group(0, &h_bg, &[]);
            pass.dispatch_workgroups(out_w.div_ceil(16), src_h.div_ceil(16), 1);
        }
        {
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("lin_vert"),
                timestamp_writes: None,
            });
            pass.set_pipeline(v_pipe);
            pass.set_bind_group(0, &v_bg, &[]);
            pass.dispatch_workgroups(out_w.div_ceil(16), out_h.div_ceil(16), 1);
        }
        encoder.copy_buffer_to_buffer(&out_buf, 0, &readback_buf, 0, out_bytes as u64);
        self.queue.submit(Some(encoder.finish()));

        let raw = read_buffer_bytes(&self.device, &readback_buf, out_bytes);
        bytemuck::cast_slice::<u8, f32>(&raw).to_vec()
    }

    /// Multi-target batch: upload 1 source image ONCE to GPU, reuse one
    /// intermediate buffer sized for `max(out_w) * src_h`, run all N targets in
    /// ONE command submission, sync ONCE, and read back all N outputs.
    pub fn prepare_batch(
        &self,
        src_w: u32,
        src_h: u32,
        targets: &[(u32, u32)],
        filter: FilterKind,
        precision: IntermediatePrecision,
    ) -> PreparedBatch {
        let t_taps = Instant::now();
        let max_out_w = targets.iter().map(|&(w, _)| w).max().unwrap_or(1);
        let src_bytes = (src_w as usize) * (src_h as usize) * 4;
        let inter_bytes = (max_out_w as usize) * (src_h as usize) * precision.bytes_per_pixel();

        let src_buf = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("batch_src"),
            size: (src_bytes as u64).max(16),
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let inter_buf = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("batch_inter"),
            size: (inter_bytes as u64).max(16),
            usage: wgpu::BufferUsages::STORAGE,
            mapped_at_creation: false,
        });

        let (h_pipe, v_pipe) = match precision {
            IntermediatePrecision::F32 => (&self.horiz_f32_pipeline, &self.vert_f32_u8_pipeline),
            IntermediatePrecision::F16 => (&self.horiz_f16_pipeline, &self.vert_f16_u8_pipeline),
        };

        let mut total_bytes = self.lut_bytes + src_bytes + inter_bytes;
        let mut items = Vec::with_capacity(targets.len());

        for &(out_w, out_h) in targets {
            let h_taps = AxisTaps::build(src_w, out_w, filter);
            let v_taps = AxisTaps::build(src_h, out_h, filter);
            let h_params = self
                .device
                .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("batch_h_params"),
                    contents: bytemuck::bytes_of(&HorizParams {
                        src_w,
                        src_h,
                        out_w,
                        _pad: 0,
                    }),
                    usage: wgpu::BufferUsages::UNIFORM,
                });
            let v_params = self
                .device
                .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("batch_v_params"),
                    contents: bytemuck::bytes_of(&VertParams {
                        out_w,
                        src_h,
                        out_h,
                        _pad: 0,
                    }),
                    usage: wgpu::BufferUsages::UNIFORM,
                });
            let h_starts = create_storage_init(&self.device, "batch_h_starts", &h_taps.starts);
            let h_offsets = create_storage_init(&self.device, "batch_h_offsets", &h_taps.offsets);
            let h_weights =
                create_storage_init(&self.device, "batch_h_weights", &h_taps.weights_f32);
            let v_starts = create_storage_init(&self.device, "batch_v_starts", &v_taps.starts);
            let v_offsets = create_storage_init(&self.device, "batch_v_offsets", &v_taps.offsets);
            let v_weights =
                create_storage_init(&self.device, "batch_v_weights", &v_taps.weights_f32);

            let out_bytes = (out_w as usize) * (out_h as usize) * 4;
            let out_buf = self.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("batch_out"),
                size: (out_bytes as u64).max(16),
                usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
                mapped_at_creation: false,
            });
            let readback_buf = self.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("batch_readback"),
                size: (out_bytes as u64).max(16),
                usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });

            let h_bg = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("batch_h_bg"),
                layout: &h_pipe.get_bind_group_layout(0),
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: h_params.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: src_buf.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: self.srgb_decode_buf.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 3,
                        resource: h_starts.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 4,
                        resource: h_offsets.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 5,
                        resource: h_weights.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 6,
                        resource: inter_buf.as_entire_binding(),
                    },
                ],
            });
            let v_bg = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("batch_v_bg"),
                layout: &v_pipe.get_bind_group_layout(0),
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: v_params.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: inter_buf.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: v_starts.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 3,
                        resource: v_offsets.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 4,
                        resource: v_weights.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 5,
                        resource: self.srgb_bucket_buf.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 6,
                        resource: self.srgb_threshold_buf.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 7,
                        resource: out_buf.as_entire_binding(),
                    },
                ],
            });

            total_bytes += h_taps.buffer_bytes() + v_taps.buffer_bytes() + 32 + out_bytes * 2;
            items.push(BatchTargetRes {
                out_w,
                out_h,
                out_bytes,
                out_buf,
                readback_buf,
                h_bg,
                v_bg,
            });
        }

        let query_count = (targets.len() as u32) * 4;
        let timestamps = self.adapter_summary.supports_timestamp_query.then(|| {
            let query_set = self.device.create_query_set(&wgpu::QuerySetDescriptor {
                label: Some("batch_ts_set"),
                ty: wgpu::QueryType::Timestamp,
                count: query_count,
            });
            let size = u64::from(query_count) * 8;
            let resolve_buf = self.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("batch_ts_resolve"),
                size,
                usage: wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC,
                mapped_at_creation: false,
            });
            let readback_buf = self.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("batch_ts_readback"),
                size,
                usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            TimestampRes {
                query_set,
                resolve_buf,
                readback_buf,
                count: query_count,
            }
        });

        let tap_build = t_taps.elapsed();
        PreparedBatch {
            src_h,
            src_buf,
            _inter_buf: inter_buf,
            items,
            timestamps,
            precision,
            total_bytes,
            tap_build,
        }
    }

    pub fn run_prepared_batch(
        &self,
        batch: &PreparedBatch,
        src_rgba: &[u8],
    ) -> (Vec<Vec<u8>>, GpuBatchTimings) {
        let t_total = Instant::now();
        let t_up = Instant::now();
        self.queue.write_buffer(&batch.src_buf, 0, src_rgba);
        let upload = t_up.elapsed();

        let (h_pipe, v_pipe) = match batch.precision {
            IntermediatePrecision::F32 => (&self.horiz_f32_pipeline, &self.vert_f32_u8_pipeline),
            IntermediatePrecision::F16 => (&self.horiz_f16_pipeline, &self.vert_f16_u8_pipeline),
        };

        let t_enc = Instant::now();
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("batch_encoder"),
            });

        for (idx, item) in batch.items.iter().enumerate() {
            let base_q = (idx as u32) * 4;
            let h_ts = batch
                .timestamps
                .as_ref()
                .map(|ts| wgpu::ComputePassTimestampWrites {
                    query_set: &ts.query_set,
                    beginning_of_pass_write_index: Some(base_q),
                    end_of_pass_write_index: Some(base_q + 1),
                });
            {
                let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                    label: Some("batch_horiz"),
                    timestamp_writes: h_ts,
                });
                pass.set_pipeline(h_pipe);
                pass.set_bind_group(0, &item.h_bg, &[]);
                pass.dispatch_workgroups(item.out_w.div_ceil(16), batch.src_h.div_ceil(16), 1);
            }
            let v_ts = batch
                .timestamps
                .as_ref()
                .map(|ts| wgpu::ComputePassTimestampWrites {
                    query_set: &ts.query_set,
                    beginning_of_pass_write_index: Some(base_q + 2),
                    end_of_pass_write_index: Some(base_q + 3),
                });
            {
                let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                    label: Some("batch_vert"),
                    timestamp_writes: v_ts,
                });
                pass.set_pipeline(v_pipe);
                pass.set_bind_group(0, &item.v_bg, &[]);
                pass.dispatch_workgroups(item.out_w.div_ceil(16), item.out_h.div_ceil(16), 1);
            }
            encoder.copy_buffer_to_buffer(
                &item.out_buf,
                0,
                &item.readback_buf,
                0,
                item.out_bytes as u64,
            );
        }

        if let Some(ref ts) = batch.timestamps {
            encoder.resolve_query_set(&ts.query_set, 0..ts.count, &ts.resolve_buf, 0);
            encoder.copy_buffer_to_buffer(
                &ts.resolve_buf,
                0,
                &ts.readback_buf,
                0,
                u64::from(ts.count) * 8,
            );
        }
        self.queue.submit(Some(encoder.finish()));
        let encode_and_submit = t_enc.elapsed();

        // Map all readback buffers before a single blocking poll!
        let t_rb = Instant::now();
        let mut rxs = Vec::with_capacity(batch.items.len());
        for item in &batch.items {
            let (tx, rx) = mpsc::channel();
            item.readback_buf
                .slice(..)
                .map_async(wgpu::MapMode::Read, move |res| {
                    let _ = tx.send(res);
                });
            rxs.push(rx);
        }
        let ts_rx = batch.timestamps.as_ref().map(|ts| {
            let (tx, rx) = mpsc::channel();
            ts.readback_buf
                .slice(..)
                .map_async(wgpu::MapMode::Read, move |res| {
                    let _ = tx.send(res);
                });
            rx
        });

        let _ = self.device.poll(wgpu::PollType::wait_indefinitely());

        let mut outputs = Vec::with_capacity(batch.items.len());
        for (item, rx) in batch.items.iter().zip(rxs) {
            rx.recv()
                .expect("map callback fired")
                .expect("readback map succeeded");
            let data = item
                .readback_buf
                .slice(..)
                .get_mapped_range()
                .expect("mapped readback range");
            outputs.push(data[..item.out_bytes].to_vec());
            drop(data);
            item.readback_buf.unmap();
        }
        let sync_and_readback = t_rb.elapsed();

        let gpu_kernel_total = batch.timestamps.as_ref().zip(ts_rx).map(|(ts, rx)| {
            rx.recv()
                .expect("ts map callback fired")
                .expect("ts map succeeded");
            let data = ts
                .readback_buf
                .slice(..)
                .get_mapped_range()
                .expect("mapped ts range");
            let raw: &[u64] = bytemuck::cast_slice(&data);
            let mut sum_ns = 0.0_f64;
            for pair in raw.as_chunks::<2>().0 {
                if pair[1] >= pair[0] {
                    sum_ns += (pair[1] - pair[0]) as f64
                        * f64::from(self.adapter_summary.timestamp_period_ns);
                }
            }
            drop(data);
            ts.readback_buf.unmap();
            Duration::from_secs_f64(sum_ns * 1e-9)
        });

        let end_to_end = t_total.elapsed();
        (
            outputs,
            GpuBatchTimings {
                tap_build: batch.tap_build,
                upload,
                encode_and_submit,
                sync_and_readback,
                end_to_end,
                gpu_kernel_total,
                gpu_buffer_bytes: batch.total_bytes,
            },
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn allocate_single_resources(
        &self,
        src_w: u32,
        src_h: u32,
        out_w: u32,
        out_h: u32,
        h_taps: &AxisTaps,
        v_taps: &AxisTaps,
        precision: IntermediatePrecision,
    ) -> SingleResources {
        let src_bytes = (src_w as usize) * (src_h as usize) * 4;
        let inter_bytes = (out_w as usize) * (src_h as usize) * precision.bytes_per_pixel();
        let out_bytes = (out_w as usize) * (out_h as usize) * 4;

        let src_buf = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("src_rgba"),
            size: (src_bytes as u64).max(16),
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let inter_buf = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("inter_buf"),
            size: (inter_bytes as u64).max(16),
            usage: wgpu::BufferUsages::STORAGE,
            mapped_at_creation: false,
        });
        let out_buf = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("out_rgba"),
            size: (out_bytes as u64).max(16),
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });
        let readback_buf = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("readback_rgba"),
            size: (out_bytes as u64).max(16),
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let h_params = self
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("h_params"),
                contents: bytemuck::bytes_of(&HorizParams {
                    src_w,
                    src_h,
                    out_w,
                    _pad: 0,
                }),
                usage: wgpu::BufferUsages::UNIFORM,
            });
        let v_params = self
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("v_params"),
                contents: bytemuck::bytes_of(&VertParams {
                    out_w,
                    src_h,
                    out_h,
                    _pad: 0,
                }),
                usage: wgpu::BufferUsages::UNIFORM,
            });
        let h_starts = create_storage_init(&self.device, "h_starts", &h_taps.starts);
        let h_offsets = create_storage_init(&self.device, "h_offsets", &h_taps.offsets);
        let h_weights = create_storage_init(&self.device, "h_weights", &h_taps.weights_f32);
        let v_starts = create_storage_init(&self.device, "v_starts", &v_taps.starts);
        let v_offsets = create_storage_init(&self.device, "v_offsets", &v_taps.offsets);
        let v_weights = create_storage_init(&self.device, "v_weights", &v_taps.weights_f32);

        let (h_pipe, v_pipe) = match precision {
            IntermediatePrecision::F32 => (&self.horiz_f32_pipeline, &self.vert_f32_u8_pipeline),
            IntermediatePrecision::F16 => (&self.horiz_f16_pipeline, &self.vert_f16_u8_pipeline),
        };

        let h_bg = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("h_bg"),
            layout: &h_pipe.get_bind_group_layout(0),
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: h_params.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: src_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: self.srgb_decode_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: h_starts.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: h_offsets.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 5,
                    resource: h_weights.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 6,
                    resource: inter_buf.as_entire_binding(),
                },
            ],
        });

        let v_bg = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("v_bg"),
            layout: &v_pipe.get_bind_group_layout(0),
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: v_params.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: inter_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: v_starts.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: v_offsets.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: v_weights.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 5,
                    resource: self.srgb_bucket_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 6,
                    resource: self.srgb_threshold_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 7,
                    resource: out_buf.as_entire_binding(),
                },
            ],
        });

        let timestamps = self.adapter_summary.supports_timestamp_query.then(|| {
            let query_set = self.device.create_query_set(&wgpu::QuerySetDescriptor {
                label: Some("single_ts_set"),
                ty: wgpu::QueryType::Timestamp,
                count: 4,
            });
            let resolve_buf = self.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("single_ts_resolve"),
                size: 32,
                usage: wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC,
                mapped_at_creation: false,
            });
            let readback_buf = self.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("single_ts_readback"),
                size: 32,
                usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            TimestampRes {
                query_set,
                resolve_buf,
                readback_buf,
                count: 4,
            }
        });

        let total_bytes = self.lut_bytes
            + src_bytes
            + inter_bytes
            + out_bytes * 2
            + h_taps.buffer_bytes()
            + v_taps.buffer_bytes()
            + 32;

        SingleResources {
            src_h,
            out_w,
            out_h,
            out_bytes,
            src_buf,
            _inter_buf: inter_buf,
            out_buf,
            readback_buf,
            h_bg,
            v_bg,
            timestamps,
            total_bytes,
        }
    }

    fn execute_single_resources(
        &self,
        res: &SingleResources,
        precision: IntermediatePrecision,
    ) -> (Vec<u8>, Duration, Duration, Option<(Duration, Duration)>) {
        let (h_pipe, v_pipe) = match precision {
            IntermediatePrecision::F32 => (&self.horiz_f32_pipeline, &self.vert_f32_u8_pipeline),
            IntermediatePrecision::F16 => (&self.horiz_f16_pipeline, &self.vert_f16_u8_pipeline),
        };

        let t_enc = Instant::now();
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("single_encoder"),
            });
        {
            let h_ts = res
                .timestamps
                .as_ref()
                .map(|ts| wgpu::ComputePassTimestampWrites {
                    query_set: &ts.query_set,
                    beginning_of_pass_write_index: Some(0),
                    end_of_pass_write_index: Some(1),
                });
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("horiz_pass"),
                timestamp_writes: h_ts,
            });
            pass.set_pipeline(h_pipe);
            pass.set_bind_group(0, &res.h_bg, &[]);
            pass.dispatch_workgroups(res.out_w.div_ceil(16), res.src_h.div_ceil(16), 1);
        }
        {
            let v_ts = res
                .timestamps
                .as_ref()
                .map(|ts| wgpu::ComputePassTimestampWrites {
                    query_set: &ts.query_set,
                    beginning_of_pass_write_index: Some(2),
                    end_of_pass_write_index: Some(3),
                });
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("vert_pass"),
                timestamp_writes: v_ts,
            });
            pass.set_pipeline(v_pipe);
            pass.set_bind_group(0, &res.v_bg, &[]);
            pass.dispatch_workgroups(res.out_w.div_ceil(16), res.out_h.div_ceil(16), 1);
        }
        encoder.copy_buffer_to_buffer(&res.out_buf, 0, &res.readback_buf, 0, res.out_bytes as u64);
        if let Some(ref ts) = res.timestamps {
            encoder.resolve_query_set(&ts.query_set, 0..4, &ts.resolve_buf, 0);
            encoder.copy_buffer_to_buffer(&ts.resolve_buf, 0, &ts.readback_buf, 0, 32);
        }
        self.queue.submit(Some(encoder.finish()));
        let encode_and_submit = t_enc.elapsed();

        let t_rb = Instant::now();
        let (out_tx, out_rx) = mpsc::channel();
        res.readback_buf
            .slice(..)
            .map_async(wgpu::MapMode::Read, move |r| {
                let _ = out_tx.send(r);
            });
        let ts_rx = res.timestamps.as_ref().map(|ts| {
            let (tx, rx) = mpsc::channel();
            ts.readback_buf
                .slice(..)
                .map_async(wgpu::MapMode::Read, move |r| {
                    let _ = tx.send(r);
                });
            rx
        });
        let _ = self.device.poll(wgpu::PollType::wait_indefinitely());

        out_rx
            .recv()
            .expect("readback map callback fired")
            .expect("readback map succeeded");
        let mapped = res
            .readback_buf
            .slice(..)
            .get_mapped_range()
            .expect("mapped readback range");
        let out_u8 = mapped[..res.out_bytes].to_vec();
        drop(mapped);
        res.readback_buf.unmap();
        let sync_and_readback = t_rb.elapsed();

        let gpu_ts = res.timestamps.as_ref().zip(ts_rx).map(|(ts, rx)| {
            rx.recv()
                .expect("ts map callback fired")
                .expect("ts map succeeded");
            let mapped = ts
                .readback_buf
                .slice(..)
                .get_mapped_range()
                .expect("mapped ts range");
            let raw: &[u64] = bytemuck::cast_slice(&mapped);
            let period = f64::from(self.adapter_summary.timestamp_period_ns);
            let p1_ns = raw[1].saturating_sub(raw[0]) as f64 * period;
            let p2_ns = raw[3].saturating_sub(raw[2]) as f64 * period;
            drop(mapped);
            ts.readback_buf.unmap();
            (
                Duration::from_secs_f64(p1_ns * 1e-9),
                Duration::from_secs_f64(p2_ns * 1e-9),
            )
        });

        (out_u8, encode_and_submit, sync_and_readback, gpu_ts)
    }
}

struct TimestampRes {
    query_set: wgpu::QuerySet,
    resolve_buf: wgpu::Buffer,
    readback_buf: wgpu::Buffer,
    count: u32,
}

struct SingleResources {
    src_h: u32,
    out_w: u32,
    out_h: u32,
    out_bytes: usize,
    src_buf: wgpu::Buffer,
    _inter_buf: wgpu::Buffer,
    out_buf: wgpu::Buffer,
    readback_buf: wgpu::Buffer,
    h_bg: wgpu::BindGroup,
    v_bg: wgpu::BindGroup,
    timestamps: Option<TimestampRes>,
    total_bytes: usize,
}

pub struct PreparedSingle {
    resources: SingleResources,
    precision: IntermediatePrecision,
    pub tap_build: Duration,
}

impl PreparedSingle {
    pub fn gpu_buffer_bytes(&self) -> usize {
        self.resources.total_bytes
    }
}

struct BatchTargetRes {
    out_w: u32,
    out_h: u32,
    out_bytes: usize,
    out_buf: wgpu::Buffer,
    readback_buf: wgpu::Buffer,
    h_bg: wgpu::BindGroup,
    v_bg: wgpu::BindGroup,
}

pub struct PreparedBatch {
    src_h: u32,
    src_buf: wgpu::Buffer,
    _inter_buf: wgpu::Buffer,
    items: Vec<BatchTargetRes>,
    timestamps: Option<TimestampRes>,
    precision: IntermediatePrecision,
    total_bytes: usize,
    tap_build: Duration,
}

fn build_pipeline(device: &wgpu::Device, label: &str, wgsl: &str) -> wgpu::ComputePipeline {
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some(label),
        source: wgpu::ShaderSource::Wgsl(wgsl.into()),
    });
    device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some(label),
        layout: None,
        module: &module,
        entry_point: Some("main"),
        compilation_options: wgpu::PipelineCompilationOptions::default(),
        cache: None,
    })
}

fn create_storage_init<T: Pod>(device: &wgpu::Device, label: &str, data: &[T]) -> wgpu::Buffer {
    device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some(label),
        contents: bytemuck::cast_slice(data),
        usage: wgpu::BufferUsages::STORAGE,
    })
}

fn read_buffer_bytes(device: &wgpu::Device, buf: &wgpu::Buffer, len: usize) -> Vec<u8> {
    let (tx, rx) = mpsc::channel();
    buf.slice(..).map_async(wgpu::MapMode::Read, move |res| {
        let _ = tx.send(res);
    });
    let _ = device.poll(wgpu::PollType::wait_indefinitely());
    rx.recv()
        .expect("map callback fired")
        .expect("readback map succeeded");
    let data = buf
        .slice(..)
        .get_mapped_range()
        .expect("mapped readback range");
    let out = data[..len].to_vec();
    drop(data);
    buf.unmap();
    out
}
