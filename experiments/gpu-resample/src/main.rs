//! Reproducible benchmark and verification harness for issue #63
//! ("Measure a GPU resampling experiment and record the execution policy").

use std::time::Duration;

use ferrisma_gpu_resample_experiment::contract::{
    ComparisonMetrics, FilterKind, SrgbTables, resample_f64_oracle,
};
use ferrisma_gpu_resample_experiment::cpu::{
    encode_lossless_webp_rgba, resample_cpu_batch, resample_cpu_parallel,
    resample_cpu_streaming_1t, run_ferrisma_pipeline,
};
use ferrisma_gpu_resample_experiment::gpu::{GpuContext, IntermediatePrecision};
use ferrisma_gpu_resample_experiment::workloads::{
    BATCH_WORKLOADS, SINGLE_WORKLOADS, generate_checkerboard_rgba, generate_dark_noise_rgba,
    generate_low_alpha_gradient_rgba, generate_photo_rgba,
};

struct CliArgs {
    warmup: usize,
    reps: usize,
    skip_ferrisma: bool,
}

fn parse_args() -> CliArgs {
    let mut warmup = 3_usize;
    let mut reps = 11_usize;
    let mut skip_ferrisma = false;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--warmup" => {
                warmup = args
                    .next()
                    .expect("--warmup requires integer")
                    .parse()
                    .expect("invalid --warmup");
            }
            "--reps" => {
                reps = args
                    .next()
                    .expect("--reps requires integer")
                    .parse()
                    .expect("invalid --reps");
            }
            "--skip-ferrisma" => skip_ferrisma = true,
            other => panic!("unknown argument: {other}"),
        }
    }
    CliArgs {
        warmup,
        reps: reps.max(1),
        skip_ferrisma,
    }
}

fn ms(d: Duration) -> f64 {
    d.as_secs_f64() * 1_000.0
}

fn mib(bytes: usize) -> f64 {
    bytes as f64 / (1024.0 * 1024.0)
}

fn percentile(sorted: &[f64], p: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    let idx = ((sorted.len() - 1) as f64 * p).round() as usize;
    sorted[idx.min(sorted.len() - 1)]
}

fn p50_p95(values: &[Duration]) -> (f64, f64) {
    let mut v: Vec<f64> = values.iter().copied().map(ms).collect();
    v.sort_by(|a, b| a.total_cmp(b));
    (percentile(&v, 0.50), percentile(&v, 0.95))
}

fn main() {
    let cli = parse_args();
    let tables = SrgbTables::build();
    let logical_cpus = std::thread::available_parallelism()
        .map(std::num::NonZeroUsize::get)
        .unwrap_or(1);
    let optimal_mt = logical_cpus.min(12);

    // Measure cold GPU initialization across 3 independent context creations
    // (the final one is kept for steady-state runs).
    let mut cold_totals = Vec::new();
    let mut cold_dev = Vec::new();
    let mut cold_pipe = Vec::new();
    let mut ctx_opt = None;
    for _ in 0..3 {
        let ctx = GpuContext::new(&tables).expect("failed to initialize wgpu Metal/Vulkan context");
        cold_dev.push(ctx.init_timings.adapter_and_device);
        cold_pipe.push(ctx.init_timings.pipeline_compile);
        cold_totals.push(ctx.init_timings.total_cold_init);
        ctx_opt = Some(ctx);
    }
    let gpu = ctx_opt.unwrap();

    println!("# Ferrisma GPU Resampling Experiment Output (issue #63)");
    println!();
    println!("## Environment & Adapter");
    println!(
        "- Logical CPUs: {logical_cpus} (CPU parallel benchmarked at 1T, {optimal_mt}T, and {logical_cpus}T)"
    );
    println!(
        "- CPU SIMD kernel: {}",
        ferrisma_kernels::Kernels::best().level().name()
    );
    println!("- wgpu version: 31.0.1");
    println!("- Adapter name: {}", gpu.adapter_summary.name);
    println!("- Backend: {}", gpu.adapter_summary.backend);
    println!("- Device type: {}", gpu.adapter_summary.device_type);
    println!(
        "- Vendor/Device: 0x{:04x} / 0x{:04x}",
        gpu.adapter_summary.vendor, gpu.adapter_summary.device
    );
    println!(
        "- Driver: {} ({})",
        gpu.adapter_summary.driver, gpu.adapter_summary.driver_info
    );
    println!(
        "- Adapter limits: max_buffer_size = {:.1} MiB, max_storage_buffer_binding_size = {:.1} MiB",
        gpu.adapter_summary.max_buffer_size as f64 / (1024.0 * 1024.0),
        gpu.adapter_summary.max_storage_buffer_binding_size as f64 / (1024.0 * 1024.0)
    );
    println!(
        "- Hardware timestamp queries: {} (period = {:.3} ns)",
        gpu.adapter_summary.supports_timestamp_query, gpu.adapter_summary.timestamp_period_ns
    );
    println!("- Warmups: {}, Timed repetitions: {}", cli.warmup, cli.reps);
    println!();

    let (init_dev_p50, _) = p50_p95(&cold_dev);
    let (init_pipe_p50, _) = p50_p95(&cold_pipe);
    let (init_tot_p50, init_tot_p95) = p50_p95(&cold_totals);
    println!("## Cold GPU Initialization (3 creations)");
    println!("- Adapter + device request p50: {:.2} ms", init_dev_p50);
    println!(
        "- WGSL shader + 6 compute pipelines + LUT upload p50: {:.2} ms",
        init_pipe_p50
    );
    println!(
        "- Total cold init p50 / p95: {:.2} ms / {:.2} ms",
        init_tot_p50, init_tot_p95
    );
    println!();

    // -------------------------------------------------------------------------
    // 1. Correctness & ADR-0021 f16 precision analysis
    // -------------------------------------------------------------------------
    println!("## Correctness: CPU vs GPU (f32 and f16 intermediate) vs f64 Oracle");
    println!();
    println!(
        "| Image / Filter | Geometry | Path | vs Reference | Max abs f32 | RMSE f32 | Max u8 err | RMSE u8 | Identical px % | Exact RGB % | Exact Alpha % | ADR-0021 f32 |"
    );
    println!("| --- | --- | --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | --- |");

    struct StressCase {
        label: &'static str,
        src: Vec<u8>,
        sw: u32,
        sh: u32,
        ow: u32,
        oh: u32,
        filter: FilterKind,
        dark_or_tie: bool,
    }

    let stress_cases: &[StressCase] = &[
        StressCase {
            label: "photo_rgba (lanczos3)",
            src: generate_photo_rgba(640, 480),
            sw: 640,
            sh: 480,
            ow: 256,
            oh: 192,
            filter: FilterKind::Lanczos3,
            dark_or_tie: false,
        },
        StressCase {
            label: "photo_rgba (area)",
            src: generate_photo_rgba(640, 480),
            sw: 640,
            sh: 480,
            ow: 256,
            oh: 192,
            filter: FilterKind::Area,
            dark_or_tie: false,
        },
        StressCase {
            label: "photo_rgba (catmull-rom)",
            src: generate_photo_rgba(640, 480),
            sw: 640,
            sh: 480,
            ow: 256,
            oh: 192,
            filter: FilterKind::CatmullRom,
            dark_or_tie: false,
        },
        StressCase {
            label: "dark_noise 0..24 (lanczos3)",
            src: generate_dark_noise_rgba(512, 512),
            sw: 512,
            sh: 512,
            ow: 216,
            oh: 216,
            filter: FilterKind::Lanczos3,
            dark_or_tie: true,
        },
        StressCase {
            label: "low_alpha 0..32 (lanczos3)",
            src: generate_low_alpha_gradient_rgba(512, 512),
            sw: 512,
            sh: 512,
            ow: 216,
            oh: 216,
            filter: FilterKind::Lanczos3,
            dark_or_tie: true,
        },
        StressCase {
            label: "checkerboard (lanczos3)",
            src: generate_checkerboard_rgba(512, 512),
            sw: 512,
            sh: 512,
            ow: 216,
            oh: 216,
            filter: FilterKind::Lanczos3,
            dark_or_tie: true,
        },
    ];

    for StressCase {
        label,
        src,
        sw,
        sh,
        ow,
        oh,
        filter,
        dark_or_tie,
    } in stress_cases
    {
        let (oracle_u8, oracle_lin) = resample_f64_oracle(src, *sw, *sh, *ow, *oh, *filter);
        let (cpu_u8, cpu_lin, _) =
            resample_cpu_streaming_1t(src, *sw, *sh, *ow, *oh, *filter, &tables, true);

        let cpu_vs_oracle =
            ComparisonMetrics::compare(&oracle_u8, &cpu_u8, Some(&oracle_lin), cpu_lin.as_deref());
        print_metrics_row(
            label,
            &format!("{sw}x{sh}->{ow}x{oh}"),
            "CPU f32 (NEON)",
            "f64 oracle",
            &cpu_vs_oracle,
            *dark_or_tie,
        );

        for prec in [IntermediatePrecision::F32, IntermediatePrecision::F16] {
            let (gpu_u8, _) = gpu.resample_fresh_buffers(src, *sw, *sh, *ow, *oh, *filter, prec);
            let gpu_lin = gpu.resample_linear_f32(src, *sw, *sh, *ow, *oh, *filter, prec);
            let gpu_vs_cpu =
                ComparisonMetrics::compare(&cpu_u8, &gpu_u8, cpu_lin.as_deref(), Some(&gpu_lin));
            let gpu_vs_oracle =
                ComparisonMetrics::compare(&oracle_u8, &gpu_u8, Some(&oracle_lin), Some(&gpu_lin));
            print_metrics_row(
                label,
                &format!("{sw}x{sh}->{ow}x{oh}"),
                &format!("GPU {}", prec.name()),
                "CPU f32",
                &gpu_vs_cpu,
                *dark_or_tie,
            );
            print_metrics_row(
                label,
                &format!("{sw}x{sh}->{ow}x{oh}"),
                &format!("GPU {}", prec.name()),
                "f64 oracle",
                &gpu_vs_oracle,
                *dark_or_tie,
            );
        }
    }
    println!();

    // -------------------------------------------------------------------------
    // 2. Single-target performance: CPU vs GPU (1 MP, 12 MP, 42 MP)
    // -------------------------------------------------------------------------
    println!("## Single-Target Latency & Per-Stage Breakdown (Lanczos3, RGBA8)");
    println!();
    println!(
        "| Workload | CPU 1T NEON p50 (p95) | CPU {optimal_mt}T NEON p50 (p95) | CPU {logical_cpus}T NEON p50 (p95) | GPU f32 warm-buf p50 (p95) | GPU f32 fresh-buf p50 (p95) | GPU f16 warm-buf p50 (p95) | GPU f32 warm vs CPU {optimal_mt}T | GPU f32 fresh vs CPU {optimal_mt}T | GPU f32 vs CPU 1T |"
    );
    println!("| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |");

    let mut stage_rows = Vec::new();
    let mut mem_rows = Vec::new();
    let mut ferrisma_rows = Vec::new();
    let mut large_correctness_rows = Vec::new();

    for wl in SINGLE_WORKLOADS {
        let src = generate_photo_rgba(wl.src_w, wl.src_h);
        let filter = FilterKind::Lanczos3;

        // CPU 1T streaming NEON
        let mut cpu_1t_times = Vec::with_capacity(cli.reps);
        let mut cpu_1t_out = Vec::new();
        let mut cpu_1t_mem = 0_usize;
        for i in 0..(cli.warmup + cli.reps) {
            let (out, _, stats) = resample_cpu_streaming_1t(
                &src, wl.src_w, wl.src_h, wl.out_w, wl.out_h, filter, &tables, false,
            );
            if i == 0 {
                cpu_1t_out = out;
                cpu_1t_mem = stats.working_buffer_bytes;
            }
            if i >= cli.warmup {
                cpu_1t_times.push(stats.total);
            }
        }

        // CPU optimal_mt NEON
        let mut cpu_opt_times = Vec::with_capacity(cli.reps);
        let mut cpu_opt_mem = 0_usize;
        for i in 0..(cli.warmup + cli.reps) {
            let (_, _, stats) = resample_cpu_parallel(
                &src, wl.src_w, wl.src_h, wl.out_w, wl.out_h, filter, &tables, optimal_mt, false,
            );
            if i == 0 {
                cpu_opt_mem = stats.working_buffer_bytes;
            }
            if i >= cli.warmup {
                cpu_opt_times.push(stats.total);
            }
        }

        // CPU logical_cpus NEON
        let mut cpu_all_times = Vec::with_capacity(cli.reps);
        for i in 0..(cli.warmup + cli.reps) {
            let (_, _, stats) = resample_cpu_parallel(
                &src,
                wl.src_w,
                wl.src_h,
                wl.out_w,
                wl.out_h,
                filter,
                &tables,
                logical_cpus,
                false,
            );
            if i >= cli.warmup {
                cpu_all_times.push(stats.total);
            }
        }

        // GPU f32 warm-buffer (pre-allocated reusable device buffers)
        let prep_f32 = gpu.prepare_single(
            wl.src_w,
            wl.src_h,
            wl.out_w,
            wl.out_h,
            filter,
            IntermediatePrecision::F32,
        );
        let mut gpu_warm_e2e = Vec::with_capacity(cli.reps);
        let mut gpu_warm_up = Vec::with_capacity(cli.reps);
        let mut gpu_warm_enc = Vec::with_capacity(cli.reps);
        let mut gpu_warm_rb = Vec::with_capacity(cli.reps);
        let mut gpu_p1_ts = Vec::with_capacity(cli.reps);
        let mut gpu_p2_ts = Vec::with_capacity(cli.reps);
        let mut gpu_ktot_ts = Vec::with_capacity(cli.reps);
        let mut gpu_f32_out = Vec::new();

        for i in 0..(cli.warmup + cli.reps) {
            let (out, t) = gpu.run_prepared(&prep_f32, &src);
            if i == 0 {
                gpu_f32_out = out;
            }
            if i >= cli.warmup {
                gpu_warm_e2e.push(t.end_to_end);
                gpu_warm_up.push(t.upload);
                gpu_warm_enc.push(t.encode_and_submit);
                gpu_warm_rb.push(t.sync_and_readback);
                if let Some(p1) = t.gpu_pass1_horiz {
                    gpu_p1_ts.push(p1);
                }
                if let Some(p2) = t.gpu_pass2_vert {
                    gpu_p2_ts.push(p2);
                }
                if let Some(kt) = t.gpu_kernel_total {
                    gpu_ktot_ts.push(kt);
                }
            }
        }

        // Isolated transfer measurements (upload fence & readback fence)
        let mut iso_up = Vec::with_capacity(cli.reps);
        let mut iso_rb = Vec::with_capacity(cli.reps);
        for i in 0..(cli.warmup + cli.reps) {
            let (u, r) = gpu.measure_isolated_transfers(&prep_f32, &src);
            if i >= cli.warmup {
                iso_up.push(u);
                iso_rb.push(r);
            }
        }

        // Verify exact large-workload correctness (GPU f32 vs CPU f32)
        let large_m = ComparisonMetrics::compare(&cpu_1t_out, &gpu_f32_out, None, None);
        large_correctness_rows.push((wl.name, large_m));

        // GPU f32 fresh-buffer (realistic one-shot per-image allocation)
        let mut gpu_fresh_e2e = Vec::with_capacity(cli.reps);
        let mut gpu_fresh_taps = Vec::with_capacity(cli.reps);
        let mut gpu_fresh_up = Vec::with_capacity(cli.reps);
        let mut gpu_fresh_rb = Vec::with_capacity(cli.reps);
        for i in 0..(cli.warmup + cli.reps) {
            let (_, t) = gpu.resample_fresh_buffers(
                &src,
                wl.src_w,
                wl.src_h,
                wl.out_w,
                wl.out_h,
                filter,
                IntermediatePrecision::F32,
            );
            if i >= cli.warmup {
                gpu_fresh_e2e.push(t.end_to_end);
                gpu_fresh_taps.push(t.tap_build);
                gpu_fresh_up.push(t.upload);
                gpu_fresh_rb.push(t.sync_and_readback);
            }
        }

        // GPU f16 warm-buffer
        let prep_f16 = gpu.prepare_single(
            wl.src_w,
            wl.src_h,
            wl.out_w,
            wl.out_h,
            filter,
            IntermediatePrecision::F16,
        );
        let mut gpu_f16_e2e = Vec::with_capacity(cli.reps);
        let mut gpu_f16_ktot = Vec::with_capacity(cli.reps);
        for i in 0..(cli.warmup + cli.reps) {
            let (_, t) = gpu.run_prepared(&prep_f16, &src);
            if i >= cli.warmup {
                gpu_f16_e2e.push(t.end_to_end);
                if let Some(kt) = t.gpu_kernel_total {
                    gpu_f16_ktot.push(kt);
                }
            }
        }

        let (c1_50, c1_95) = p50_p95(&cpu_1t_times);
        let (co_50, co_95) = p50_p95(&cpu_opt_times);
        let (ca_50, ca_95) = p50_p95(&cpu_all_times);
        let (gw_50, gw_95) = p50_p95(&gpu_warm_e2e);
        let (gf_50, gf_95) = p50_p95(&gpu_fresh_e2e);
        let (gh_50, gh_95) = p50_p95(&gpu_f16_e2e);

        println!(
            "| `{}` | {:.2} ({:.2}) ms | {:.2} ({:.2}) ms | {:.2} ({:.2}) ms | {:.2} ({:.2}) ms | {:.2} ({:.2}) ms | {:.2} ({:.2}) ms | {:.2}x | {:.2}x | {:.2}x |",
            wl.name,
            c1_50,
            c1_95,
            co_50,
            co_95,
            ca_50,
            ca_95,
            gw_50,
            gw_95,
            gf_50,
            gf_95,
            gh_50,
            gh_95,
            co_50 / gw_50,
            co_50 / gf_50,
            c1_50 / gw_50,
        );

        let (wu_50, _) = p50_p95(&gpu_warm_up);
        let (we_50, _) = p50_p95(&gpu_warm_enc);
        let (wr_50, _) = p50_p95(&gpu_warm_rb);
        let (p1_50, _) = p50_p95(&gpu_p1_ts);
        let (p2_50, _) = p50_p95(&gpu_p2_ts);
        let (kt_50, _) = p50_p95(&gpu_ktot_ts);
        let (iu_50, _) = p50_p95(&iso_up);
        let (ir_50, _) = p50_p95(&iso_rb);
        let (ft_50, _) = p50_p95(&gpu_fresh_taps);
        let (fu_50, _) = p50_p95(&gpu_fresh_up);
        let (fr_50, _) = p50_p95(&gpu_fresh_rb);
        let (hk_50, _) = p50_p95(&gpu_f16_ktot);

        stage_rows.push((
            wl.name,
            ms(prep_f32.tap_build),
            wu_50,
            we_50,
            wr_50,
            gw_50,
            p1_50,
            p2_50,
            kt_50,
            iu_50,
            ir_50,
            ft_50,
            fu_50,
            fr_50,
            gf_50,
            hk_50,
        ));

        // Real ferrisma::pipeline::transcode_with comparison (optional, skipped if flag set)
        let mut ferrisma_1t_peak = 0_usize;
        let mut ferrisma_mt_peak = 0_usize;
        if !cli.skip_ferrisma {
            let webp = encode_lossless_webp_rgba(&src, wl.src_w, wl.src_h);
            let ferrisma_reps = 3_usize.min(cli.reps);
            let mut f1_tx = Vec::with_capacity(ferrisma_reps);
            let mut fmt_tx = Vec::with_capacity(ferrisma_reps);
            let mut f1_exact = false;
            let mut fmt_threads = 0_usize;
            for i in 0..(1 + ferrisma_reps) {
                let (out_1t, s1) =
                    run_ferrisma_pipeline(&webp, wl.out_w, wl.out_h, filter, Some(1), false);
                let (out_mt, sm) =
                    run_ferrisma_pipeline(&webp, wl.out_w, wl.out_h, filter, None, false);
                if i == 0 {
                    f1_exact = out_1t == cpu_1t_out && out_mt == cpu_1t_out;
                    ferrisma_1t_peak = s1.peak_managed_bytes;
                    ferrisma_mt_peak = sm.peak_managed_bytes;
                    fmt_threads = sm.transform_threads;
                } else {
                    f1_tx.push(s1.transform);
                    fmt_tx.push(sm.transform);
                }
            }
            let (f1_50, _) = p50_p95(&f1_tx);
            let (fm_50, _) = p50_p95(&fmt_tx);
            ferrisma_rows.push((
                wl.name,
                f1_50,
                fm_50,
                fmt_threads,
                ferrisma_1t_peak,
                ferrisma_mt_peak,
                f1_exact,
            ));
        }

        let src_bytes = (wl.src_w as usize) * (wl.src_h as usize) * 4;
        let out_bytes = (wl.out_w as usize) * (wl.out_h as usize) * 4;
        mem_rows.push((
            wl.name,
            src_bytes,
            out_bytes,
            cpu_1t_mem,
            cpu_opt_mem,
            prep_f32.gpu_buffer_bytes(),
            prep_f16.gpu_buffer_bytes(),
            ferrisma_1t_peak,
            ferrisma_mt_peak,
        ));
    }
    println!();

    println!("### GPU Per-Stage Breakdown (p50, ms)");
    println!();
    println!(
        "| Workload | Warm `write_buffer` | Encode+Submit | Sync+Readback | Warm E2E | HW Pass1 (H) | HW Pass2 (V) | HW Kernel Sum | Isolated Upload | Isolated Readback | Fresh Taps | Fresh Alloc+Upload | Fresh Sync+RB | Fresh E2E | f16 HW Kernel |"
    );
    println!(
        "| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |"
    );
    for (name, _tb, wu, we, wr, gw, p1, p2, kt, iu, ir, ft, fu, fr, gf, hk) in &stage_rows {
        println!(
            "| `{name}` | {wu:.2} | {we:.2} | {wr:.2} | **{gw:.2}** | {p1:.2} | {p2:.2} | {kt:.2} | {iu:.2} | {ir:.2} | {ft:.2} | {fu:.2} | {fr:.2} | **{gf:.2}** | {hk:.2} |"
        );
    }
    println!();

    println!("### Large-Workload GPU f32 vs CPU f32 Correctness");
    println!();
    println!(
        "| Workload | Pixels | Max u8 err | RMSE u8 | Identical px % | Exact RGB % | Exact Alpha % | Transparent-black violations |"
    );
    println!("| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |");
    for (name, m) in &large_correctness_rows {
        println!(
            "| `{name}` | {} | {} | {:.6} | {:.4}% | {:.4}% | {:.4}% | {} |",
            m.pixel_count,
            m.max_u8_err,
            m.rmse_u8,
            m.exact_pixel_pct,
            m.exact_rgb_sample_pct,
            m.exact_alpha_sample_pct,
            m.transparent_black_violations
        );
    }
    println!();

    println!("### Memory / Buffer Footprint Comparison (MiB)");
    println!();
    println!(
        "| Workload | Src RGBA | Out RGBA | CPU 1T Ring | CPU MT Inter | GPU f32 Buffers | GPU f16 Buffers | GPU f32 + StagingBelt peak | Ferrisma 1T `peak_managed` | Ferrisma MT `peak_managed` |"
    );
    println!("| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |");
    for (name, src_b, out_b, c1_m, cmt_m, g32_m, g16_m, f1_p, fmt_p) in &mem_rows {
        println!(
            "| `{name}` | {:.1} | {:.1} | {:.2} | {:.1} | {:.1} | {:.1} | {:.1} | {:.1} | {:.1} |",
            mib(*src_b),
            mib(*out_b),
            mib(*c1_m),
            mib(*cmt_m),
            mib(*g32_m),
            mib(*g16_m),
            mib(*g32_m + *src_b),
            mib(*f1_p),
            mib(*fmt_p),
        );
    }
    println!();

    if !ferrisma_rows.is_empty() {
        println!(
            "### Production `ferrisma::pipeline::transcode_with` Verification (Lossless WebP Input, Raw RGBA Sink)"
        );
        println!();
        println!(
            "| Workload | Ferrisma 1T `transform` p50 | Ferrisma MT `transform` p50 (threads) | Ferrisma 1T `peak_managed` | Ferrisma MT `peak_managed` | Bit-identical to CPU ref |"
        );
        println!("| --- | ---: | ---: | ---: | ---: | --- |");
        for (name, f1, fm, th, p1, pm, exact) in &ferrisma_rows {
            println!(
                "| `{name}` | {f1:.2} ms | {fm:.2} ms ({th}T) | {:.1} MiB | {:.1} MiB | {} |",
                mib(*p1),
                mib(*pm),
                if *exact { "YES (100%)" } else { "NO" }
            );
        }
        println!();
    }

    // -------------------------------------------------------------------------
    // 3. Multi-target batch: 1 uploaded source -> 4 target sizes
    // -------------------------------------------------------------------------
    println!("## Multi-Target Batch (1 Source -> 4 Target Sizes, Lanczos3, RGBA8)");
    println!();
    println!(
        "| Batch Workload | Targets | CPU 1T p50 (p95) | CPU {optimal_mt}T p50 (p95) | CPU {logical_cpus}T p50 (p95) | GPU f32 warm p50 (p95) | GPU f32 upload | GPU f32 HW kernel | GPU f32 sync+RB | GPU f32 buffers | GPU vs CPU {optimal_mt}T | GPU vs CPU 1T |"
    );
    println!("| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |");

    for bwl in BATCH_WORKLOADS {
        let src = generate_photo_rgba(bwl.src_w, bwl.src_h);
        let filter = FilterKind::Lanczos3;

        let mut c1_times = Vec::with_capacity(cli.reps);
        let mut co_times = Vec::with_capacity(cli.reps);
        let mut ca_times = Vec::with_capacity(cli.reps);
        let mut cpu_ref_outputs = Vec::new();

        for i in 0..(cli.warmup + cli.reps) {
            let (outs, d, _) =
                resample_cpu_batch(&src, bwl.src_w, bwl.src_h, bwl.targets, filter, &tables, 1);
            if i == 0 {
                cpu_ref_outputs = outs;
            }
            if i >= cli.warmup {
                c1_times.push(d);
            }
        }
        for i in 0..(cli.warmup + cli.reps) {
            let (_, d, _) = resample_cpu_batch(
                &src,
                bwl.src_w,
                bwl.src_h,
                bwl.targets,
                filter,
                &tables,
                optimal_mt,
            );
            if i >= cli.warmup {
                co_times.push(d);
            }
        }
        for i in 0..(cli.warmup + cli.reps) {
            let (_, d, _) = resample_cpu_batch(
                &src,
                bwl.src_w,
                bwl.src_h,
                bwl.targets,
                filter,
                &tables,
                logical_cpus,
            );
            if i >= cli.warmup {
                ca_times.push(d);
            }
        }

        let batch = gpu.prepare_batch(
            bwl.src_w,
            bwl.src_h,
            bwl.targets,
            filter,
            IntermediatePrecision::F32,
        );
        let mut g_e2e = Vec::with_capacity(cli.reps);
        let mut g_up = Vec::with_capacity(cli.reps);
        let mut g_kt = Vec::with_capacity(cli.reps);
        let mut g_rb = Vec::with_capacity(cli.reps);
        let mut g_bytes = 0_usize;

        for i in 0..(cli.warmup + cli.reps) {
            let (outs, t) = gpu.run_prepared_batch(&batch, &src);
            if i == 0 {
                g_bytes = t.gpu_buffer_bytes;
                for (ti, (co, go)) in cpu_ref_outputs.iter().zip(outs.iter()).enumerate() {
                    let m = ComparisonMetrics::compare(co, go, None, None);
                    assert!(
                        m.max_u8_err <= 1 && m.transparent_black_violations == 0,
                        "batch {} target {ti} failed correctness: {m:?}",
                        bwl.name
                    );
                }
            }
            if i >= cli.warmup {
                g_e2e.push(t.end_to_end);
                g_up.push(t.upload);
                g_rb.push(t.sync_and_readback);
                if let Some(kt) = t.gpu_kernel_total {
                    g_kt.push(kt);
                }
            }
        }

        let (c1_50, c1_95) = p50_p95(&c1_times);
        let (co_50, co_95) = p50_p95(&co_times);
        let (ca_50, ca_95) = p50_p95(&ca_times);
        let (ge_50, ge_95) = p50_p95(&g_e2e);
        let (gu_50, _) = p50_p95(&g_up);
        let (gk_50, _) = p50_p95(&g_kt);
        let (gr_50, _) = p50_p95(&g_rb);
        let targets_desc: Vec<String> = bwl
            .targets
            .iter()
            .map(|(w, h)| format!("{w}x{h}"))
            .collect();

        println!(
            "| `{}` | {} | {:.2} ({:.2}) ms | {:.2} ({:.2}) ms | {:.2} ({:.2}) ms | {:.2} ({:.2}) ms | {:.2} ms | {:.2} ms | {:.2} ms | {:.1} MiB | {:.2}x | {:.2}x |",
            bwl.name,
            targets_desc.join(", "),
            c1_50,
            c1_95,
            co_50,
            co_95,
            ca_50,
            ca_95,
            ge_50,
            ge_95,
            gu_50,
            gk_50,
            gr_50,
            mib(g_bytes),
            co_50 / ge_50,
            c1_50 / ge_50,
        );
    }
}

fn print_metrics_row(
    label: &str,
    geom: &str,
    path: &str,
    vs: &str,
    m: &ComparisonMetrics,
    dark_or_tie: bool,
) {
    let pass = if m.passes_adr_0021_f32(dark_or_tie) {
        "PASS"
    } else {
        "FAIL"
    };
    println!(
        "| {label} | `{geom}` | {path} | {vs} | {:.3e} | {:.3e} | {} | {:.5} | {:.3}% | {:.3}% | {:.3}% | {pass} |",
        m.max_abs_f32,
        m.rmse_f32,
        m.max_u8_err,
        m.rmse_u8,
        m.exact_pixel_pct,
        m.exact_rgb_sample_pct,
        m.exact_alpha_sample_pct,
    );
}
