#![cfg(all(feature = "avif-read", feature = "avif-write"))]
#![allow(clippy::cast_possible_truncation, clippy::too_many_lines)]

use ferrisma::pipeline::{
    AvifDecoder, AvifOptions, BitDepth, CancellationToken, ChromaSubsampling, ColorSignal, Crop,
    ExecutionPath, ImageFormat, InputProfilePolicy, KernelLevel, KernelLevelReason,
    NativeYuvPolicy, OutputGeometry, OutputSettings, ProcessingErrorKind, RefusalReason,
    ResizeFilter, Threads, TransformOptions, WorkingPrecision, transcode,
};
use ferrisma_avif_read::{
    ChromaSamplePosition as ReadChromaPos, Decoder as ReadDecoder, YuvFormat as ReadYuvFormat,
    YuvRange as ReadYuvRange, thread_container_parse_count,
};
use ferrisma_avif_write::{
    Chroma as WriteChroma, ChromaSamplePosition as WriteChromaPos, YuvConfig, YuvFrame,
    YuvRange as WriteYuvRange,
};

/// Build a lossless (q100) native YUV AVIF fixture with exact planes, depth,
/// subsampling, range, CICP, chroma siting, and optional straight alpha.
#[allow(clippy::too_many_arguments)]
fn encode_yuv_fixture(
    width: u32,
    height: u32,
    depth: u8,
    chroma: WriteChroma,
    range: WriteYuvRange,
    siting: WriteChromaPos,
    primaries: u16,
    transfer: u16,
    matrix: u16,
    has_alpha: bool,
    y_fn: impl Fn(u32, u32) -> u16,
    u_fn: impl Fn(u32, u32) -> u16,
    v_fn: impl Fn(u32, u32) -> u16,
    a_fn: impl Fn(u32, u32) -> u16,
) -> Vec<u8> {
    let config = YuvConfig {
        width,
        height,
        has_alpha,
        quality: 100,
        alpha_quality: 100,
        speed: 10,
        threads: 1,
        chroma,
        depth,
        range,
        chroma_sample_position: siting,
        color_primaries: primaries,
        transfer_characteristics: transfer,
        matrix_coefficients: matrix,
    };
    let (cw, ch) = chroma.chroma_dimensions(width, height);
    let mut frame = YuvFrame::new(config).unwrap();
    if depth == 8 {
        let mut row = vec![0_u8; width as usize];
        for y in 0..height {
            for x in 0..width {
                row[x as usize] = y_fn(x, y) as u8;
            }
            frame.write_y_row_bytes(y, &row).unwrap();
        }
        let mut crow = vec![0_u8; cw as usize];
        for cy in 0..ch {
            for cx in 0..cw {
                crow[cx as usize] = u_fn(cx, cy) as u8;
            }
            frame.write_u_row_bytes(cy, &crow).unwrap();
            for cx in 0..cw {
                crow[cx as usize] = v_fn(cx, cy) as u8;
            }
            frame.write_v_row_bytes(cy, &crow).unwrap();
        }
        if has_alpha {
            for y in 0..height {
                for x in 0..width {
                    row[x as usize] = a_fn(x, y) as u8;
                }
                frame.write_alpha_row_bytes(y, &row).unwrap();
            }
        }
    } else {
        let mut row = vec![0_u16; width as usize];
        for y in 0..height {
            for x in 0..width {
                row[x as usize] = y_fn(x, y);
            }
            frame.write_y_row_u16(y, &row).unwrap();
        }
        let mut crow = vec![0_u16; cw as usize];
        for cy in 0..ch {
            for cx in 0..cw {
                crow[cx as usize] = u_fn(cx, cy);
            }
            frame.write_u_row_u16(cy, &crow).unwrap();
            for cx in 0..cw {
                crow[cx as usize] = v_fn(cx, cy);
            }
            frame.write_v_row_u16(cy, &crow).unwrap();
        }
        if has_alpha {
            for y in 0..height {
                for x in 0..width {
                    row[x as usize] = a_fn(x, y);
                }
                frame.write_alpha_row_u16(y, &row).unwrap();
            }
        }
    }
    frame.finish().unwrap()
}

fn avif_opts(chroma: ChromaSubsampling, quality: u8) -> OutputSettings {
    OutputSettings::Avif(
        AvifOptions::default()
            .with_chroma(chroma)
            .with_quality(quality)
            .with_alpha_quality(quality)
            .with_speed(10),
    )
}

#[test]
fn default_linear_rgb_path_stays_unchanged_and_reports_linear_rgb() {
    let fixture = include_bytes!("fixtures/avif-deep/d10-420-alpha-q60.avif");
    let options = TransformOptions::new(OutputGeometry::Exact {
        width: 16,
        height: 16,
    })
    .with_output(avif_opts(ChromaSubsampling::Yuv420, 80))
    .with_transform_threads(Threads::ONE);

    assert_eq!(options.native_yuv_policy(), NativeYuvPolicy::Disabled);
    let out = transcode(fixture, ImageFormat::Avif, &options).unwrap();
    assert_eq!(out.report.native_yuv_policy, NativeYuvPolicy::Disabled);
    assert_eq!(out.report.execution_path, ExecutionPath::LinearRgb);
    assert_eq!(out.report.avoided_rgb_materialization_bytes, 0);
    assert_eq!(out.report.decoder_full_frame_buffers, 1);
}

#[test]
fn even_origin_crop_passthrough_is_bit_exact_and_preserves_metadata_at_8_and_10_bit() {
    for (depth, range, write_siting, read_siting, matrix) in [
        (
            8_u8,
            WriteYuvRange::Full,
            WriteChromaPos::Unknown,
            ReadChromaPos::Unknown,
            6_u16,
        ),
        (
            10_u8,
            WriteYuvRange::Limited,
            WriteChromaPos::Vertical,
            ReadChromaPos::Vertical,
            1_u16,
        ),
        (
            10_u8,
            WriteYuvRange::Full,
            WriteChromaPos::Colocated,
            ReadChromaPos::Colocated,
            9_u16,
        ),
    ] {
        let shift = depth - 8;
        let input = encode_yuv_fixture(
            40,
            32,
            depth,
            WriteChroma::Yuv420,
            range,
            write_siting,
            1,
            13,
            matrix,
            true,
            |x, y| ((40 + (x * 5 + y * 3) % 160) as u16) << shift,
            |cx, cy| ((64 + (cx * 7 + cy * 5) % 128) as u16) << shift,
            |cx, cy| ((80 + (cx * 3 + cy * 11) % 112) as u16) << shift,
            |x, y| {
                if x < 10 && y < 10 {
                    0
                } else {
                    ((1_u32 << depth) - 1) as u16
                }
            },
        );

        let crop = Crop::new(6, 4, 24, 18);
        let base_opts = TransformOptions::new(OutputGeometry::Exact {
            width: 24,
            height: 18,
        })
        .with_crop(Some(crop))
        .with_output(avif_opts(ChromaSubsampling::Yuv420, 100))
        .with_transform_threads(Threads::ONE);

        let rgb_out = transcode(&input, ImageFormat::Avif, &base_opts).unwrap();
        let native_opts = base_opts.with_native_yuv_policy(NativeYuvPolicy::GammaDomainStrict);
        let parses_before = thread_container_parse_count();
        let native_out = transcode(&input, ImageFormat::Avif, &native_opts).unwrap();
        assert_eq!(
            thread_container_parse_count() - parses_before,
            1,
            "native YUV must parse the AVIF container exactly once"
        );

        assert_eq!(
            native_out.report.execution_path,
            ExecutionPath::NativeYuvCropPassthrough
        );
        assert_eq!(
            native_out.report.native_yuv_policy,
            NativeYuvPolicy::GammaDomainStrict
        );
        assert_eq!(native_out.report.decoder_full_frame_buffers, 0);
        assert_eq!(native_out.report.kernel_level, KernelLevel::Scalar);
        assert_eq!(
            native_out.report.kernel_level_reason,
            KernelLevelReason::Bypassed
        );
        assert!(native_out.report.avoided_rgb_materialization_bytes > 0);
        assert!(
            native_out.report.peak_managed_bytes < rgb_out.report.peak_managed_bytes,
            "native YUV peak {} should be strictly below linear RGB peak {}",
            native_out.report.peak_managed_bytes,
            rgb_out.report.peak_managed_bytes
        );
        assert!(
            native_out.report.encoder_output_frame_bytes
                < rgb_out.report.encoder_output_frame_bytes,
            "native YUV omits encoder RGB strip"
        );

        // Decode both input and lossless native output and verify exact metadata
        // and bit-for-bit identical cropped planes!
        let (mut dec_in, _) = ReadDecoder::parse(&input, 100_000_000).unwrap();
        let in_frame = dec_in.decode_yuv().unwrap();
        let (mut dec_out, out_info) = ReadDecoder::parse(&native_out.bytes, 100_000_000).unwrap();
        let out_frame = dec_out.decode_yuv().unwrap();

        assert_eq!((out_frame.width, out_frame.height), (24, 18));
        assert_eq!(out_frame.depth, depth);
        assert_eq!(out_frame.yuv_format, ReadYuvFormat::Yuv420);
        assert_eq!(
            out_frame.yuv_range,
            match range {
                WriteYuvRange::Full => ReadYuvRange::Full,
                WriteYuvRange::Limited => ReadYuvRange::Limited,
            }
        );
        assert_eq!(out_frame.chroma_sample_position, read_siting);
        assert_eq!(out_info.primaries, 1);
        assert_eq!(out_info.transfer, 13);
        assert_eq!(out_info.matrix, matrix);
        assert!(!out_frame.alpha_premultiplied);

        for y in 0..18 {
            assert_eq!(
                out_frame.y.row(y).unwrap(),
                in_frame.y.row_slice(4 + y, 6, 24).unwrap(),
                "Y plane row {y} must match bit-for-bit"
            );
            assert_eq!(
                out_frame.alpha.unwrap().row(y).unwrap(),
                in_frame.alpha.unwrap().row_slice(4 + y, 6, 24).unwrap(),
                "alpha plane row {y} must match bit-for-bit"
            );
        }
        for cy in 0..9 {
            assert_eq!(
                out_frame.u.unwrap().row(cy).unwrap(),
                in_frame.u.unwrap().row_slice(2 + cy, 3, 12).unwrap(),
                "U plane row {cy} must match bit-for-bit"
            );
            assert_eq!(
                out_frame.v.unwrap().row(cy).unwrap(),
                in_frame.v.unwrap().row_slice(2 + cy, 3, 12).unwrap(),
                "V plane row {cy} must match bit-for-bit"
            );
        }
    }
}

#[test]
fn odd_origin_subsampled_crop_only_is_refused_in_strict_and_never_shifts_phase() {
    let input_420 = encode_yuv_fixture(
        32,
        32,
        10,
        WriteChroma::Yuv420,
        WriteYuvRange::Full,
        WriteChromaPos::Unknown,
        1,
        13,
        6,
        false,
        |x, y| ((x * 20 + y * 10) % 1024) as u16,
        |cx, cy| (300 + (cx * 15 + cy * 11) % 400) as u16,
        |cx, cy| (400 + (cx * 9 + cy * 13) % 400) as u16,
        |_, _| 1023,
    );

    for odd_crop in [
        Crop::new(1, 0, 16, 16),
        Crop::new(0, 1, 16, 16),
        Crop::new(3, 5, 16, 16),
    ] {
        let strict_opts = TransformOptions::new(OutputGeometry::Exact {
            width: 16,
            height: 16,
        })
        .with_crop(Some(odd_crop))
        .with_output(avif_opts(ChromaSubsampling::Yuv420, 80))
        .with_native_yuv_policy(NativeYuvPolicy::GammaDomainStrict)
        .with_transform_threads(Threads::ONE);

        let err = transcode(&input_420, ImageFormat::Avif, &strict_opts).unwrap_err();
        assert_eq!(err.kind(), ProcessingErrorKind::UnsupportedInput);
        assert_eq!(
            err.refusal_reason(),
            Some(RefusalReason::ChromaPhaseRequiresResampling),
            "odd crop {odd_crop:?} must refuse with ChromaPhaseRequiresResampling"
        );

        // Under GammaDomainOrFallback, odd-origin crop-only routes explicitly to
        // LinearRgb (byte-identical to Disabled) and still parses the container once.
        let fallback_opts = strict_opts
            .clone()
            .with_native_yuv_policy(NativeYuvPolicy::GammaDomainOrFallback);
        let disabled_opts = strict_opts.with_native_yuv_policy(NativeYuvPolicy::Disabled);

        let parses_before = thread_container_parse_count();
        let fb = transcode(&input_420, ImageFormat::Avif, &fallback_opts).unwrap();
        assert_eq!(
            thread_container_parse_count() - parses_before,
            1,
            "fallback to LinearRgb must reuse the parsed AVIF decoder"
        );
        let dis = transcode(&input_420, ImageFormat::Avif, &disabled_opts).unwrap();
        assert_eq!(fb.report.execution_path, ExecutionPath::LinearRgb);
        assert_eq!(
            fb.report.native_yuv_policy,
            NativeYuvPolicy::GammaDomainOrFallback
        );
        assert_eq!(fb.report.avoided_rgb_materialization_bytes, 0);
        assert_eq!(fb.bytes, dis.bytes);
    }

    // 4:2:2 allows odd Y with even X, but refuses odd X in strict crop-only.
    let input_422 = encode_yuv_fixture(
        24,
        24,
        10,
        WriteChroma::Yuv422,
        WriteYuvRange::Full,
        WriteChromaPos::Unknown,
        1,
        13,
        1,
        false,
        |x, y| ((x * 20 + y * 15) % 1024) as u16,
        |cx, cy| (300 + (cx * 17 + cy * 9) % 400) as u16,
        |cx, cy| (500 + (cx * 11 + cy * 7) % 300) as u16,
        |_, _| 1023,
    );
    let odd_row_422 = TransformOptions::new(OutputGeometry::Exact {
        width: 12,
        height: 12,
    })
    .with_crop(Some(Crop::new(4, 3, 12, 12)))
    .with_output(avif_opts(ChromaSubsampling::Yuv422, 100))
    .with_native_yuv_policy(NativeYuvPolicy::GammaDomainStrict);
    let ok_422 = transcode(&input_422, ImageFormat::Avif, &odd_row_422).unwrap();
    assert_eq!(
        ok_422.report.execution_path,
        ExecutionPath::NativeYuvCropPassthrough
    );

    let odd_col_422 = odd_row_422.with_crop(Some(Crop::new(3, 4, 12, 12)));
    let err_422 = transcode(&input_422, ImageFormat::Avif, &odd_col_422).unwrap_err();
    assert_eq!(
        err_422.refusal_reason(),
        Some(RefusalReason::ChromaPhaseRequiresResampling)
    );
}

#[test]
fn chroma_aware_planar_resize_preserves_constant_color_siting_range_and_alpha() {
    // 10-bit limited-range BT.709 4:2:0 with Vertical chroma siting.
    let constant_10 = encode_yuv_fixture(
        64,
        48,
        10,
        WriteChroma::Yuv420,
        WriteYuvRange::Limited,
        WriteChromaPos::Vertical,
        1,
        13,
        1,
        false,
        |_, _| 520,
        |_, _| 380,
        |_, _| 640,
        |_, _| 1023,
    );

    for (filter, precision) in [
        (ResizeFilter::Lanczos3, WorkingPrecision::F32),
        (ResizeFilter::Area, WorkingPrecision::F32),
        (ResizeFilter::Lanczos3, WorkingPrecision::F64Reference),
    ] {
        let opts = TransformOptions::new(OutputGeometry::Exact {
            width: 31,
            height: 23,
        })
        .with_filter(filter)
        .with_precision(precision)
        .with_output(avif_opts(ChromaSubsampling::Yuv420, 100))
        .with_native_yuv_policy(NativeYuvPolicy::GammaDomainStrict)
        .with_transform_threads(Threads::ONE);

        let out = transcode(&constant_10, ImageFormat::Avif, &opts).unwrap();
        assert_eq!(
            out.report.execution_path,
            ExecutionPath::NativeYuvPlanarResize
        );
        assert_eq!(out.report.kernel_level, KernelLevel::Scalar);
        assert_eq!(out.report.kernel_level_reason, KernelLevelReason::Bypassed);
        assert_eq!(out.report.decoder_full_frame_buffers, 0);
        assert!(out.report.avoided_rgb_materialization_bytes > 0);
        assert_eq!((out.width, out.height), (31, 23));

        let (mut dec, info) = ReadDecoder::parse(&out.bytes, 100_000_000).unwrap();
        let frame = dec.decode_yuv().unwrap();
        assert_eq!(frame.depth, 10);
        assert_eq!(frame.yuv_format, ReadYuvFormat::Yuv420);
        assert_eq!(frame.yuv_range, ReadYuvRange::Limited);
        assert_eq!(frame.chroma_sample_position, ReadChromaPos::Vertical);
        assert_eq!((info.primaries, info.transfer, info.matrix), (1, 13, 1));

        // Constant color must stay exact at every sample (even on odd 31x23 output).
        for y in 0..23 {
            let row = frame.y.row(y).unwrap();
            for &pair in row.as_chunks::<2>().0 {
                assert_eq!(u16::from_ne_bytes(pair), 520);
            }
        }
        for cy in 0..12 {
            for &pair in frame.u.unwrap().row(cy).unwrap().as_chunks::<2>().0 {
                assert_eq!(u16::from_ne_bytes(pair), 380);
            }
            for &pair in frame.v.unwrap().row(cy).unwrap().as_chunks::<2>().0 {
                assert_eq!(u16::from_ne_bytes(pair), 640);
            }
        }
    }
}

#[test]
fn planar_resize_with_straight_alpha_avoids_hidden_color_bleed_and_reports_discarded() {
    // Left half opaque white-ish (Y=800, U=512, V=512, A=1023);
    // Right half fully transparent (A=0) with bright magenta hidden color (Y=200, U=900, V=900).
    let input = encode_yuv_fixture(
        48,
        32,
        10,
        WriteChroma::Yuv420,
        WriteYuvRange::Full,
        WriteChromaPos::Unknown,
        1,
        13,
        6,
        true,
        |x, _| if x < 24 { 800 } else { 200 },
        |cx, _| if cx < 12 { 512 } else { 900 },
        |cx, _| if cx < 12 { 512 } else { 900 },
        |x, _| if x < 24 { 1023 } else { 0 },
    );

    let opts = TransformOptions::new(OutputGeometry::Exact {
        width: 24,
        height: 16,
    })
    .with_filter(ResizeFilter::Area)
    .with_output(avif_opts(ChromaSubsampling::Yuv420, 100))
    .with_native_yuv_policy(NativeYuvPolicy::GammaDomainStrict)
    .with_transform_threads(Threads::ONE);

    let out = transcode(&input, ImageFormat::Avif, &opts).unwrap();
    assert_eq!(
        out.report.execution_path,
        ExecutionPath::NativeYuvPlanarResize
    );
    assert!(
        out.report
            .discarded
            .contains(ferrisma::pipeline::Discarded::HiddenColor),
        "hidden color under zero alpha must be reported in discarded"
    );

    let (mut dec, _) = ReadDecoder::parse(&out.bytes, 100_000_000).unwrap();
    let frame = dec.decode_yuv().unwrap();
    // Every opaque pixel on the left half (x < 12) must remain Y=800 and U/V=512,
    // with zero hidden magenta bleed from the transparent right half!
    for y in 0..16 {
        let y_row = frame.y.row(y).unwrap();
        let a_row = frame.alpha.unwrap().row(y).unwrap();
        for x in 0..12_usize {
            let y_val = u16::from_ne_bytes([y_row[x * 2], y_row[x * 2 + 1]]);
            let a_val = u16::from_ne_bytes([a_row[x * 2], a_row[x * 2 + 1]]);
            assert_eq!(a_val, 1023, "left pixel ({x},{y}) must stay opaque");
            assert_eq!(y_val, 800, "left pixel ({x},{y}) must have zero luma bleed");
        }
        for x in 12..24_usize {
            let a_val = u16::from_ne_bytes([a_row[x * 2], a_row[x * 2 + 1]]);
            assert_eq!(a_val, 0, "right pixel ({x},{y}) must stay transparent");
        }
    }
    for cy in 0..8 {
        let u_row = frame.u.unwrap().row(cy).unwrap();
        let v_row = frame.v.unwrap().row(cy).unwrap();
        for cx in 0..6_usize {
            let u_val = u16::from_ne_bytes([u_row[cx * 2], u_row[cx * 2 + 1]]);
            let v_val = u16::from_ne_bytes([v_row[cx * 2], v_row[cx * 2 + 1]]);
            assert_eq!(u_val, 512, "opaque chroma U must have zero bleed");
            assert_eq!(v_val, 512, "opaque chroma V must have zero bleed");
        }
    }
}

#[test]
fn real_10bit_alpha_fixture_runs_native_yuv_with_both_decoders() {
    let fixture = include_bytes!("fixtures/avif-deep/d10-420-alpha-q60.avif");
    for decoder in [AvifDecoder::Dav1d, AvifDecoder::Libaom] {
        let opts = TransformOptions::new(OutputGeometry::Exact {
            width: 16,
            height: 16,
        })
        .with_avif_decoder(decoder)
        .with_output(avif_opts(ChromaSubsampling::Yuv420, 80))
        .with_native_yuv_policy(NativeYuvPolicy::GammaDomainStrict)
        .with_transform_threads(Threads::ONE);

        let out = transcode(fixture, ImageFormat::Avif, &opts).unwrap();
        assert_eq!(
            out.report.execution_path,
            ExecutionPath::NativeYuvPlanarResize
        );
        assert_eq!(out.report.input_depth, 10);
        assert_eq!(out.report.output_depth, 10);
        assert!(out.report.avoided_rgb_materialization_bytes > 0);
    }
}

#[test]
fn preconditions_refuse_in_strict_and_fallback_cleanly_in_fallback_mode() {
    let deep_420 = include_bytes!("fixtures/avif-deep/d10-420-alpha-q60.avif");

    // 1. Chroma mismatch (4:2:0 input, default 4:4:4 output).
    let mismatch_strict = TransformOptions::new(OutputGeometry::Exact {
        width: 16,
        height: 16,
    })
    .with_output(avif_opts(ChromaSubsampling::Yuv444, 80))
    .with_native_yuv_policy(NativeYuvPolicy::GammaDomainStrict);
    let err = transcode(deep_420, ImageFormat::Avif, &mismatch_strict).unwrap_err();
    assert_eq!(err.kind(), ProcessingErrorKind::UnsupportedInput);
    assert_eq!(
        err.refusal_reason(),
        Some(RefusalReason::NativeYuvPrecondition)
    );

    let mismatch_fb =
        mismatch_strict.with_native_yuv_policy(NativeYuvPolicy::GammaDomainOrFallback);
    let fb = transcode(deep_420, ImageFormat::Avif, &mismatch_fb).unwrap();
    assert_eq!(fb.report.execution_path, ExecutionPath::LinearRgb);

    // 2. Depth change (10-bit input, explicit 8-bit output).
    let depth_strict = TransformOptions::new(OutputGeometry::Exact {
        width: 16,
        height: 16,
    })
    .with_output(OutputSettings::Avif(
        AvifOptions::default()
            .with_chroma(ChromaSubsampling::Yuv420)
            .with_depth(BitDepth::Exact(8))
            .with_speed(10),
    ))
    .with_native_yuv_policy(NativeYuvPolicy::GammaDomainStrict);
    let err = transcode(deep_420, ImageFormat::Avif, &depth_strict).unwrap_err();
    assert_eq!(
        err.refusal_reason(),
        Some(RefusalReason::NativeYuvPrecondition)
    );

    let fb = transcode(
        deep_420,
        ImageFormat::Avif,
        &depth_strict.with_native_yuv_policy(NativeYuvPolicy::GammaDomainOrFallback),
    )
    .unwrap();
    assert_eq!(fb.report.execution_path, ExecutionPath::LinearRgb);
    assert_eq!(fb.report.output_depth, 8);

    // 3. Non-identity orientation (irot/imir).
    let rotated = include_bytes!("fixtures/orientation/avif-6.avif");
    let rot_opts = TransformOptions::new(OutputGeometry::Exact {
        width: 8,
        height: 8,
    })
    .with_output(avif_opts(ChromaSubsampling::Yuv420, 80))
    .with_profile_policy(InputProfilePolicy::AssumeSrgbIfMissing)
    .with_native_yuv_policy(NativeYuvPolicy::GammaDomainStrict);
    let err = transcode(rotated, ImageFormat::Avif, &rot_opts).unwrap_err();
    assert_eq!(
        err.refusal_reason(),
        Some(RefusalReason::NativeYuvPrecondition)
    );

    let fb = transcode(
        rotated,
        ImageFormat::Avif,
        &rot_opts.with_native_yuv_policy(NativeYuvPolicy::GammaDomainOrFallback),
    )
    .unwrap();
    assert_eq!(fb.report.execution_path, ExecutionPath::LinearRgb);

    // 4. Premultiplied alpha.
    let premult = include_bytes!("fixtures/parity/premultiplied-alpha.avif");
    let premult_opts = TransformOptions::new(OutputGeometry::Exact {
        width: 8,
        height: 8,
    })
    .with_output(avif_opts(ChromaSubsampling::Yuv444, 80))
    .with_profile_policy(InputProfilePolicy::AssumeSrgbIfMissing)
    .with_native_yuv_policy(NativeYuvPolicy::GammaDomainStrict);
    let err = transcode(premult, ImageFormat::Avif, &premult_opts).unwrap_err();
    assert_eq!(
        err.refusal_reason(),
        Some(RefusalReason::NativeYuvPrecondition)
    );

    let fb = transcode(
        premult,
        ImageFormat::Avif,
        &premult_opts.with_native_yuv_policy(NativeYuvPolicy::GammaDomainOrFallback),
    )
    .unwrap();
    assert_eq!(fb.report.execution_path, ExecutionPath::LinearRgb);
    assert!(
        fb.report
            .discarded
            .contains(ferrisma::pipeline::Discarded::Unpremultiplied)
    );

    // 5. HDR transfer is still refused as HdrTransfer under every policy.
    let hdr = include_bytes!("fixtures/avif-color/cicp-hlg.avif");
    let hdr_opts = TransformOptions::new(OutputGeometry::Exact {
        width: 8,
        height: 8,
    })
    .with_output(avif_opts(ChromaSubsampling::Yuv420, 80))
    .with_native_yuv_policy(NativeYuvPolicy::GammaDomainStrict);
    let err = transcode(hdr, ImageFormat::Avif, &hdr_opts).unwrap_err();
    assert_eq!(err.kind(), ProcessingErrorKind::UnsupportedColor);
    assert_eq!(err.refusal_reason(), Some(RefusalReason::HdrTransfer));

    // 6. Embedded ICC profile under UseRenderedIcc refuses in strict and falls
    // back to ICC-managed LinearRgb under fallback.
    #[cfg(feature = "icc")]
    {
        let icc_avif = include_bytes!("fixtures/parity/seine-p3-icc.avif");
        let icc_opts = TransformOptions::new(OutputGeometry::Exact {
            width: 8,
            height: 8,
        })
        .with_output(avif_opts(ChromaSubsampling::Yuv420, 80))
        .with_profile_policy(InputProfilePolicy::UseRenderedIcc)
        .with_native_yuv_policy(NativeYuvPolicy::GammaDomainStrict);
        let err = transcode(icc_avif, ImageFormat::Avif, &icc_opts).unwrap_err();
        assert_eq!(
            err.refusal_reason(),
            Some(RefusalReason::NativeYuvPrecondition)
        );

        let fb = transcode(
            icc_avif,
            ImageFormat::Avif,
            &icc_opts.with_native_yuv_policy(NativeYuvPolicy::GammaDomainOrFallback),
        )
        .unwrap();
        assert_eq!(fb.report.execution_path, ExecutionPath::LinearRgb);
        assert_eq!(fb.report.color_signal, ColorSignal::RenderedIcc);
    }

    // 7. Budget exhaustion & cancellation on native YUV path.
    let tiny_budget = TransformOptions::new(OutputGeometry::Exact {
        width: 16,
        height: 16,
    })
    .with_output(avif_opts(ChromaSubsampling::Yuv420, 80))
    .with_native_yuv_policy(NativeYuvPolicy::GammaDomainStrict)
    .with_max_managed_bytes(1);
    let err = transcode(deep_420, ImageFormat::Avif, &tiny_budget).unwrap_err();
    assert_eq!(err.kind(), ProcessingErrorKind::ResourceExhausted);

    let token = CancellationToken::new();
    token.cancel();
    let cancelled = TransformOptions::new(OutputGeometry::Exact {
        width: 16,
        height: 16,
    })
    .with_output(avif_opts(ChromaSubsampling::Yuv420, 80))
    .with_native_yuv_policy(NativeYuvPolicy::GammaDomainStrict)
    .with_cancellation_token(Some(token));
    let err = transcode(deep_420, ImageFormat::Avif, &cancelled).unwrap_err();
    assert_eq!(err.kind(), ProcessingErrorKind::Cancelled);
}

#[cfg(feature = "webp-write")]
#[test]
fn non_avif_output_refuses_strict_native_yuv_as_invalid_options() {
    let deep_420 = include_bytes!("fixtures/avif-deep/d10-420-alpha-q60.avif");
    let opts = TransformOptions::new(OutputGeometry::Exact {
        width: 16,
        height: 16,
    })
    .with_output(OutputSettings::default_for(
        ferrisma::pipeline::OutputFormat::WebP,
    ))
    .with_native_yuv_policy(NativeYuvPolicy::GammaDomainStrict);
    let err = transcode(deep_420, ImageFormat::Avif, &opts).unwrap_err();
    assert_eq!(err.kind(), ProcessingErrorKind::InvalidOptions);
}

#[cfg(feature = "cli")]
#[test]
fn cli_native_yuv_flag_reports_execution_path_and_refuses_odd_crop() {
    let fixture = format!(
        "{}/tests/fixtures/avif-deep/d10-420-alpha-q60.avif",
        env!("CARGO_MANIFEST_DIR")
    );
    let unique = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let out_path = std::env::temp_dir().join(format!("ferrisma-native-yuv-{unique}.avif"));
    let out_str = out_path.to_string_lossy().into_owned();

    // Even-origin crop-only succeeds and prints execution_path=native-yuv-crop before discarded=.
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_ferrisma"))
        .args([
            &fixture,
            &out_str,
            "16",
            "16",
            "--crop=2,2,16,16",
            "--avif-chroma=420",
            "--avif-speed=10",
            "--native-yuv=strict",
        ])
        .output()
        .unwrap();
    let _ = std::fs::remove_file(&out_path);
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8(output.stdout).unwrap();
    let report_line = stdout
        .lines()
        .find(|line| line.starts_with("report: "))
        .expect("CLI must print report: line");
    assert!(
        report_line.contains(" execution_path=native-yuv-crop "),
        "{report_line}"
    );
    assert!(
        report_line.contains(" native_yuv_policy=gamma-domain-strict "),
        "{report_line}"
    );
    assert!(
        !report_line.contains(" avoided_rgb_bytes=0 "),
        "{report_line}"
    );
    assert!(
        report_line
            .split_whitespace()
            .last()
            .is_some_and(|tok| tok.starts_with("discarded=")),
        "discarded= must remain the last key: {report_line}"
    );

    // Odd-origin crop-only fails with exit status 1 and reason=chroma-phase-requires-resampling.
    let odd_out = std::process::Command::new(env!("CARGO_BIN_EXE_ferrisma"))
        .args([
            &fixture,
            &out_str,
            "16",
            "16",
            "--crop=1,2,16,16",
            "--avif-chroma=420",
            "--avif-speed=10",
            "--native-yuv=strict",
        ])
        .output()
        .unwrap();
    let _ = std::fs::remove_file(&out_path);
    assert_eq!(odd_out.status.code(), Some(1));
    let stderr = String::from_utf8(odd_out.stderr).unwrap();
    assert!(
        stderr.contains("failure: kind=unsupported-input reason=chroma-phase-requires-resampling"),
        "{stderr}"
    );
}
