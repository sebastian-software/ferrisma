//! Standalone bounded `wgpu` GPU resampling experiment for Ferrisma (issue #63).

pub mod contract;
pub mod cpu;
pub mod gpu;
pub mod shaders;
pub mod workloads;

#[cfg(test)]
mod tests {
    use crate::contract::{ComparisonMetrics, FilterKind, SrgbTables, resample_f64_oracle};
    use crate::cpu::{
        encode_lossless_webp_rgba, resample_cpu_batch, resample_cpu_parallel,
        resample_cpu_streaming_1t, run_ferrisma_pipeline,
    };
    use crate::gpu::{GpuContext, IntermediatePrecision};
    use crate::workloads::{
        generate_alpha_noise_rgba, generate_checkerboard_rgba, generate_dark_noise_rgba,
        generate_low_alpha_gradient_rgba, generate_photo_rgba,
    };

    #[test]
    fn cpu_streaming_and_parallel_match_ferrisma_pipeline_bit_for_bit() {
        let tables = SrgbTables::build();
        let (src_w, src_h, out_w, out_h) = (320, 240, 128, 96);
        let src = generate_photo_rgba(src_w, src_h);
        let webp = encode_lossless_webp_rgba(&src, src_w, src_h);

        for filter in [FilterKind::Lanczos3, FilterKind::Area] {
            let (ferrisma_1t, _) =
                run_ferrisma_pipeline(&webp, out_w, out_h, filter, Some(1), false);
            let (ferrisma_mt, _) = run_ferrisma_pipeline(&webp, out_w, out_h, filter, None, false);
            assert_eq!(
                ferrisma_1t, ferrisma_mt,
                "ferrisma 1T and MT must be bit-identical"
            );

            let (cpu_1t, _, _) =
                resample_cpu_streaming_1t(&src, src_w, src_h, out_w, out_h, filter, &tables, false);
            let (cpu_mt, _, _) =
                resample_cpu_parallel(&src, src_w, src_h, out_w, out_h, filter, &tables, 4, false);

            assert_eq!(
                cpu_1t,
                ferrisma_1t,
                "standalone CPU streaming 1T must match ferrisma production output bit-for-bit ({})",
                filter.name()
            );
            assert_eq!(
                cpu_mt,
                ferrisma_1t,
                "standalone CPU parallel must match ferrisma production output bit-for-bit ({})",
                filter.name()
            );
        }
    }

    #[test]
    fn gpu_f32_matches_cpu_and_f64_oracle_within_adr_0021_bound() {
        let tables = SrgbTables::build();
        let gpu = GpuContext::new(&tables).expect("GPU adapter available on host");
        let (src_w, src_h, out_w, out_h) = (320, 240, 128, 96);
        let src = generate_photo_rgba(src_w, src_h);

        for filter in [
            FilterKind::Lanczos3,
            FilterKind::Area,
            FilterKind::CatmullRom,
        ] {
            let (oracle_u8, oracle_lin) =
                resample_f64_oracle(&src, src_w, src_h, out_w, out_h, filter);
            let (cpu_u8, cpu_lin, _) =
                resample_cpu_streaming_1t(&src, src_w, src_h, out_w, out_h, filter, &tables, true);
            let (gpu_u8, _) = gpu.resample_fresh_buffers(
                &src,
                src_w,
                src_h,
                out_w,
                out_h,
                filter,
                IntermediatePrecision::F32,
            );
            let gpu_lin = gpu.resample_linear_f32(
                &src,
                src_w,
                src_h,
                out_w,
                out_h,
                filter,
                IntermediatePrecision::F32,
            );

            let vs_cpu =
                ComparisonMetrics::compare(&cpu_u8, &gpu_u8, cpu_lin.as_deref(), Some(&gpu_lin));
            assert!(
                vs_cpu.max_u8_err <= 1,
                "GPU f32 vs CPU f32 ({}) exceeded 1 LSB: {:?}",
                filter.name(),
                vs_cpu
            );
            assert!(
                vs_cpu.max_abs_f32 < 1e-5,
                "GPU f32 vs CPU f32 ({}) linear error too large: {}",
                filter.name(),
                vs_cpu.max_abs_f32
            );
            assert_eq!(vs_cpu.transparent_black_violations, 0);

            let vs_oracle =
                ComparisonMetrics::compare(&oracle_u8, &gpu_u8, Some(&oracle_lin), Some(&gpu_lin));
            assert!(
                vs_oracle.passes_adr_0021_f32(false),
                "GPU f32 vs f64 oracle ({}) failed ADR-0021 bound: {:?}",
                filter.name(),
                vs_oracle
            );
        }
    }

    #[test]
    fn gpu_f32_handles_dark_noise_alpha_noise_and_checkerboard_ringing() {
        let tables = SrgbTables::build();
        let gpu = GpuContext::new(&tables).expect("GPU adapter available on host");
        let cases = [
            ("dark_noise", generate_dark_noise_rgba(256, 256), true),
            ("alpha_noise", generate_alpha_noise_rgba(256, 256), false),
            ("checkerboard", generate_checkerboard_rgba(256, 256), true),
        ];
        // ADR-0021 rule 4 evaluates exact-match percentages pooled across
        // diverse scale ratios (1.5x up, 1.5x, 2x, 2.37x, 8x, 16x down).
        let geometries = [
            (384, 384),
            (171, 171),
            (128, 128),
            (108, 108),
            (32, 32),
            (16, 16),
        ];

        for (name, src, dark_or_tie) in cases {
            let mut pooled_oracle_u8 = Vec::new();
            let mut pooled_gpu_u8 = Vec::new();
            let mut pooled_oracle_lin = Vec::new();
            let mut pooled_gpu_lin = Vec::new();

            for (ow, oh) in geometries {
                let (oracle_u8, oracle_lin) =
                    resample_f64_oracle(&src, 256, 256, ow, oh, FilterKind::Lanczos3);
                let (cpu_u8, cpu_lin, _) = resample_cpu_streaming_1t(
                    &src,
                    256,
                    256,
                    ow,
                    oh,
                    FilterKind::Lanczos3,
                    &tables,
                    true,
                );
                let (gpu_u8, _) = gpu.resample_fresh_buffers(
                    &src,
                    256,
                    256,
                    ow,
                    oh,
                    FilterKind::Lanczos3,
                    IntermediatePrecision::F32,
                );
                let gpu_lin = gpu.resample_linear_f32(
                    &src,
                    256,
                    256,
                    ow,
                    oh,
                    FilterKind::Lanczos3,
                    IntermediatePrecision::F32,
                );

                // Every individual geometry must satisfy rule A (<= 1 LSB),
                // rule E (zero transparent-black violations), and tight linear
                // float agreement with CPU f32.
                let vs_cpu = ComparisonMetrics::compare(
                    &cpu_u8,
                    &gpu_u8,
                    cpu_lin.as_deref(),
                    Some(&gpu_lin),
                );
                assert!(
                    vs_cpu.max_u8_err <= 1
                        && vs_cpu.max_abs_f32 < 1e-5
                        && vs_cpu.transparent_black_violations == 0,
                    "GPU f32 vs CPU f32 failed on {name} ({ow}x{oh}): {vs_cpu:?}"
                );

                pooled_oracle_u8.extend_from_slice(&oracle_u8);
                pooled_gpu_u8.extend_from_slice(&gpu_u8);
                pooled_oracle_lin.extend_from_slice(&oracle_lin);
                pooled_gpu_lin.extend_from_slice(&gpu_lin);
            }

            let pooled = ComparisonMetrics::compare(
                &pooled_oracle_u8,
                &pooled_gpu_u8,
                Some(&pooled_oracle_lin),
                Some(&pooled_gpu_lin),
            );
            assert!(
                pooled.passes_adr_0021_f32(dark_or_tie),
                "GPU f32 failed pooled ADR-0021 bound on {name}: {pooled:?}"
            );
        }
    }

    #[test]
    fn gpu_batch_matches_single_outputs_bit_for_bit() {
        let tables = SrgbTables::build();
        let gpu = GpuContext::new(&tables).expect("GPU adapter available on host");
        let (src_w, src_h) = (400, 300);
        let targets = [(240, 180), (160, 120), (80, 60), (40, 30)];
        let src = generate_photo_rgba(src_w, src_h);

        let batch = gpu.prepare_batch(
            src_w,
            src_h,
            &targets,
            FilterKind::Lanczos3,
            IntermediatePrecision::F32,
        );
        let (gpu_batch_out, _) = gpu.run_prepared_batch(&batch, &src);
        let (cpu_batch_out, _, _) = resample_cpu_batch(
            &src,
            src_w,
            src_h,
            &targets,
            FilterKind::Lanczos3,
            &tables,
            4,
        );

        for (idx, &(out_w, out_h)) in targets.iter().enumerate() {
            let (gpu_single_out, _) = gpu.resample_fresh_buffers(
                &src,
                src_w,
                src_h,
                out_w,
                out_h,
                FilterKind::Lanczos3,
                IntermediatePrecision::F32,
            );
            assert_eq!(
                gpu_batch_out[idx], gpu_single_out,
                "GPU batch target {idx} must match single GPU dispatch bit-for-bit"
            );
            let metrics =
                ComparisonMetrics::compare(&cpu_batch_out[idx], &gpu_batch_out[idx], None, None);
            assert!(
                metrics.max_u8_err <= 1 && metrics.exact_pixel_pct >= 99.9,
                "GPU batch target {idx} diverged from CPU: {metrics:?}"
            );
        }
    }

    #[test]
    fn gpu_f16_intermediate_precision_behavior_is_measurable() {
        let tables = SrgbTables::build();
        let gpu = GpuContext::new(&tables).expect("GPU adapter available on host");
        let src = generate_low_alpha_gradient_rgba(256, 256);
        let (oracle_u8, oracle_lin) =
            resample_f64_oracle(&src, 256, 256, 108, 108, FilterKind::Lanczos3);
        let (gpu_f16_u8, _) = gpu.resample_fresh_buffers(
            &src,
            256,
            256,
            108,
            108,
            FilterKind::Lanczos3,
            IntermediatePrecision::F16,
        );
        let gpu_f16_lin = gpu.resample_linear_f32(
            &src,
            256,
            256,
            108,
            108,
            FilterKind::Lanczos3,
            IntermediatePrecision::F16,
        );
        let metrics = ComparisonMetrics::compare(
            &oracle_u8,
            &gpu_f16_u8,
            Some(&oracle_lin),
            Some(&gpu_f16_lin),
        );
        assert_eq!(metrics.transparent_black_violations, 0);
        // f16 has only 11 significant bits; verify we observe nonzero float quantization error
        // (and verify the shader executes cleanly without NaN/corrupted output).
        assert!(metrics.max_abs_f32.is_finite());
        assert!(metrics.max_abs_f32 > 0.0);
    }
}
