// Copyright (c) the JPEG XL Project Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license in LICENSE.
// Encoder step 13 (issue #106): Parallel runner, custom JxlMemoryManager
// allocation history & OOM parity, JxlEncoderStats* / JxlEncoderCollectStats,
// and JxlEncoderSetDebugImageCallback (with Dump* hooks) against upstream libjxl.

use super::driver;
use super::{RUNNERS, bits, compare, compare_with_runners, lossy_history, output_schedule, run};
use std::path::PathBuf;

fn fixture_arg(rel: &str) -> String {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(rel);
    assert!(p.is_file(), "missing tracked fixture: {}", p.display());
    format!("@{}", p.to_str().expect("UTF-8 fixture path"))
}

fn hex_bytes(bytes: &[u8]) -> String {
    driver::hex(bytes)
}

fn observe_rust(request: &str) -> String {
    let mut args = request.split_whitespace();
    assert_eq!(args.next(), Some("epub-run"));
    let obs = driver::observe(&mut args);
    assert!(obs.admission.is_none(), "unexpected admission in {request}");
    obs.text
}

/// Builds a 128x128 RGB screenshot-like patch sheet with repeating 6x6 glyphs
/// on a uniform background so `FindTextLikePatches` emits all 5 debug images:
/// `screenshot_like`, `is_background`, `background`, `ccs`, `patch_reference`.
fn rgb_patch_sheet_128() -> Vec<u8> {
    let mut pixels = vec![0u8; 128 * 128 * 3];
    for px in pixels.as_chunks_mut::<3>().0 {
        px[0] = 240;
        px[1] = 242;
        px[2] = 238;
    }
    let glyphs: [[u8; 6]; 4] = [
        [0b111110, 0b100010, 0b100010, 0b111110, 0b100010, 0b100010],
        [0b111100, 0b100010, 0b111100, 0b100010, 0b100010, 0b111100],
        [0b011110, 0b100000, 0b100000, 0b100000, 0b100000, 0b011110],
        [0b111110, 0b100000, 0b111100, 0b100000, 0b100000, 0b111110],
    ];
    for row in 0..8 {
        for col in 0..8 {
            let glyph = &glyphs[(row * 3 + col) % glyphs.len()];
            let y0 = 18 + row * 12;
            let x0 = 18 + col * 12;
            for (dy, &bits_row) in glyph.iter().enumerate() {
                for dx in 0..6 {
                    if (bits_row >> (5 - dx)) & 1 != 0 {
                        let off = ((y0 + dy) * 128 + (x0 + dx)) * 3;
                        pixels[off] = 20;
                        pixels[off + 1] = 28;
                        pixels[off + 2] = 44;
                    }
                }
            }
        }
    }
    pixels
}

/// Upstream `encode_test` `CustomAllocTest` & `DefaultParallelRunnerTest`, plus
/// exact size-tracking allocator histories (`mm = 3`) across VarDCT (efforts 3/5/7/8,
/// streaming, progressive, resampling, alpha/extra channels, patches), Modular
/// (lossless & lossy, palette, squeeze, responsive), container `brob` boxes, and
/// JPEG recompression (`jbrd`).
#[test]
fn public_encoder_step13_custom_alloc_sizes_and_order_match_original() {
    jxl::jxl::hwy::select_scalar_decoder_for_test();
    jxl::jxl::hwy::select_scalar_encoder_for_test();

    let mut requests = Vec::new();

    // Upstream EncodeTest::CustomAllocTest (create + destroy with custom allocator).
    requests.push(run(3, 0, "V"));
    // Upstream EncodeTest::DefaultParallelRunnerTest (null runner + repeat API_USAGE + reset).
    requests.push(run(3, 0, "@0 @0 x @0"));

    // VarDCT one-shot (small + multi-group) across efforts including Butteraugli (e7/e8).
    requests.push(run(
        3,
        0,
        &lossy_history(33, 29, false, 0, 1, 1.0, 0, "", " o0,0,3"),
    ));
    requests.push(run(
        3,
        0,
        &lossy_history(41, 37, false, 0, 2, 1.0, 1, "", " o0,0,7"),
    ));
    requests.push(run(
        3,
        0,
        &lossy_history(32, 32, false, 0, 3, 1.5, 0, "", " o0,0,8"),
    ));
    // VarDCT with resampling=2 and progressive AC + progressive DC.
    requests.push(run(
        3,
        0,
        &lossy_history(64, 64, false, 0, 4, 2.0, 0, "", " o0,0,5 o0,2,2"),
    ));
    requests.push(run(
        3,
        0,
        &lossy_history(48, 48, false, 0, 5, 1.0, 0, "", " o0,0,7 o0,17,1 o0,19,1"),
    ));
    // VarDCT streaming (output modes 0, 1, 2) on a multi-group frame.
    requests.push(run(
        3,
        0,
        &lossy_history(257, 257, false, 0, 1, 1.0, 0, "", " o0,0,3 o0,34,1 o0,40,0"),
    ));
    requests.push(run(
        3,
        0,
        &lossy_history(257, 257, false, 0, 1, 1.0, 0, "", " o0,0,3 o0,34,1 o0,40,1"),
    ));
    requests.push(run(
        3,
        0,
        &lossy_history(257, 257, false, 0, 1, 1.0, 0, "", " o0,0,3 o0,34,1 o0,40,2"),
    ));
    // VarDCT with alpha extra channel + ICC profile.
    requests.push(run(
        3,
        0,
        &format!(
            "Bw:32,h:32,ec:1,ab:8 G0 s- o0,0,7 d0,{} \
             a0,4,2,0,0,{},1,32,32 Z {}",
            bits(1.0),
            32 * 32 * 4,
            output_schedule(32 * 32 * 4 + 2048),
        ),
    ));

    // Modular lossless (palette + RCT + squeeze / responsive) & Modular lossy.
    requests.push(run(
        3,
        0,
        &format!(
            "Bw:48,h:48,orig:1 G0 s- y0,1 o0,0,7 \
             a0,3,2,0,0,{},2,48,48 Z {}",
            48 * 48 * 3,
            output_schedule(48 * 48 * 3 + 2048),
        ),
    ));
    requests.push(run(
        3,
        0,
        &format!(
            "Bw:48,h:48,orig:1 G0 s- y0,1 o0,0,5 o0,16,1 \
             a0,3,2,0,0,{},1,48,48 Z {}",
            48 * 48 * 3,
            output_schedule(48 * 48 * 3 + 2048),
        ),
    ));
    requests.push(run(
        3,
        0,
        &format!(
            "Bw:32,h:32 G0 s- o0,11,1 o0,0,5 d0,{} \
             a0,3,2,0,0,{},3,32,32 Z {}",
            bits(1.5),
            32 * 32 * 3,
            output_schedule(32 * 32 * 3 + 2048),
        ),
    ));

    // Container with uncompressed + brob-compressed metadata boxes.
    requests.push(run(
        3,
        0,
        &format!(
            "U1 X Bw:16,h:16 G0 s- o0,0,3 d0,{} \
             O45786966,64,0 O786d6c20,256,1 \
             a0,3,2,0,0,{},1,16,16 Z {}",
            bits(1.0),
            16 * 16 * 3,
            output_schedule(4096),
        ),
    ));

    // JPEG recompression with JxlEncoderStoreJPEGMetadata (jbrd).
    let baseline_jpg = fixture_arg("tests/data/jpeg-writer/baseline.jpg");
    requests.push(run(3, 0, &format!("U1 J1 s- j0,{baseline_jpg} Z P64")));

    // Patch-triggering screenshot sheet (VarDCT + Modular patch reference frame).
    let patch_hex = hex_bytes(&rgb_patch_sheet_128());
    requests.push(run(
        3,
        0,
        &format!(
            "Bw:128,h:128 G0 s- o0,0,7 o0,8,1 d0,{} \
             a0,3,2,0,0,{},x{patch_hex} Z P64",
            bits(1.0),
            128 * 128 * 3,
        ),
    ));

    compare("step13 custom alloc sizes and order", requests);
}

/// Custom allocator OOM fault injection sweep across VarDCT, Modular, brob box,
/// and JPEG recompression: verifies identical error status, error code, and
/// leak-free teardown at every allocation failure point.
#[test]
fn public_encoder_step13_custom_alloc_oom_paths_match_original() {
    jxl::jxl::hwy::select_scalar_decoder_for_test();
    jxl::jxl::hwy::select_scalar_encoder_for_test();

    let mut requests = Vec::new();

    // 0. EncoderCreate (fail=1) and FrameSettingsCreate (fail=2) OOM.
    requests.push(run(3, 1, "V"));
    requests.push(run(3, 2, "s-"));

    // 1. VarDCT encode OOM across allocation indices 3..=40.
    let vardct = lossy_history(24, 24, false, 0, 1, 1.0, 0, "", " o0,0,3");
    for fail in 3..=40 {
        requests.push(run(3, fail, &vardct));
    }

    // 2. Modular lossless OOM across allocation indices 3..=28.
    let modular = format!(
        "Bw:24,h:24,orig:1 G0 s- y0,1 o0,0,5 a0,3,2,0,0,{},1,24,24 Z {}",
        24 * 24 * 3,
        output_schedule(24 * 24 * 3 + 2048),
    );
    for fail in 3..=28 {
        requests.push(run(3, fail, &modular));
    }

    // 3. Container brob box compression OOM across allocation indices 3..=20.
    let brob = format!(
        "U1 X Bw:16,h:16 G0 s- o0,0,3 d0,{} O786d6c20,128,1 a0,3,2,0,0,{},1,16,16 Z {}",
        bits(1.0),
        16 * 16 * 3,
        output_schedule(4096),
    );
    for fail in 3..=20 {
        requests.push(run(3, fail, &brob));
    }

    // 4. JPEG recompression + jbrd OOM across allocation indices 3..=25.
    let baseline_jpg = fixture_arg("tests/data/jpeg-writer/baseline.jpg");
    let jpeg = format!("U1 J1 s- j0,{baseline_jpg} Z P64");
    for fail in 3..=25 {
        requests.push(run(3, fail, &jpeg));
    }

    compare("step13 custom alloc oom", requests);
}

/// `JxlEncoderStatsCreate`, `JxlEncoderStatsDestroy`, `JxlEncoderCollectStats`,
/// `JxlEncoderStatsGet` (all 26 keys + out-of-range `JXL_ENC_NUM_STATS`), and
/// `JxlEncoderStatsMerge` across VarDCT (efforts 3/7/8 with Butteraugli iters,
/// patches, noise, progressive DC, streaming), Modular, multi-frame merge,
/// null-pointer handling, and parallel runners.
#[test]
fn public_encoder_step13_stats_match_original() {
    jxl::jxl::hwy::select_scalar_decoder_for_test();
    jxl::jxl::hwy::select_scalar_encoder_for_test();

    let mut requests = Vec::new();

    // Null stats safety: get/merge/destroy/collect with null pointers.
    requests.push(run(0, 0, "$c $g- $m-,0 $m0,- $m-,- $d- s- $a0,- $d0"));

    // VarDCT e7 (populates header, toc, quant, dc, control_fields, order, ac_hist,
    // ac_bits, block strategy counts, butteraugli iters).
    requests.push(run(
        0,
        0,
        &format!(
            "$c Bw:64,h:64 G0 s- $a0,0 o0,0,7 d0,{} \
             a0,3,2,0,0,{},2,64,64 Z P64 $g0 $d0",
            bits(1.0),
            64 * 64 * 3,
        ),
    ));

    // VarDCT e8 with noise + progressive DC + patches on screenshot sheet.
    let patch_hex = hex_bytes(&rgb_patch_sheet_128());
    requests.push(run(
        0,
        0,
        &format!(
            "$c Bw:128,h:128 G0 s- $a0,0 o0,0,8 o0,6,1 o0,8,1 d0,{} \
             a0,3,2,0,0,{},x{patch_hex} Z P64 $g0 $d0",
            bits(1.0),
            128 * 128 * 3,
        ),
    ));

    // VarDCT progressive DC level 1.
    requests.push(run(
        0,
        0,
        &format!(
            "$c Bw:64,h:64 G0 s- $a0,0 o0,0,7 o0,19,1 d0,{} \
             a0,3,2,0,0,{},4,64,64 Z P64 $g0 $d0",
            bits(1.0),
            64 * 64 * 3,
        ),
    ));

    // VarDCT streaming mode (output mode 0 and mode 1) on multi-group 257x257.
    for mode in [0, 1] {
        requests.push(run(
            0,
            0,
            &format!(
                "$c Bw:257,h:257 G0 s- $a0,0 o0,0,3 o0,34,1 o0,40,{mode} d0,{} \
                 a0,3,2,0,0,{},1,257,257 Z P64 $g0 $d0",
                bits(1.0),
                257 * 257 * 3,
            ),
        ));
    }

    // Modular lossless (populates modular_tree, modular_global, modular_dc_group,
    // modular_ac_group).
    requests.push(run(
        0,
        0,
        &format!(
            "$c Bw:260,h:260,orig:1 G0 s- $a0,0 y0,1 o0,0,5 \
             a0,3,2,0,0,{},3,260,260 Z P64 $g0 $d0",
            260 * 260 * 3,
        ),
    ));

    // Multi-frame animation: two separate stats objects merged via JxlEncoderStatsMerge.
    requests.push(run(
        0,
        0,
        &format!(
            "$c $c Bw:48,h:48,anim:1,tn:1,td:10 G0 \
             s- $a0,0 o0,0,7 d0,{} h0,1,0,0,0,0,0,0,0,0,0,0,0,0,0 \
             s- $a1,1 o1,0,5 d1,{} h1,2,0,0,0,0,0,0,0,0,0,0,0,0,0 \
             a0,3,2,0,0,{},1,48,48 a1,3,2,0,0,{},2,48,48 Z P64 \
             $g0 $g1 $m0,1 $g0 $d0 $d1",
            bits(1.0),
            bits(1.5),
            48 * 48 * 3,
            48 * 48 * 3,
        ),
    ));

    // Multi-group VarDCT stats under parallel runners (@t4, @r4, @f123,8) must
    // match the serial stats identically.
    let mt_stats_body = format!(
        "$c Bw:260,h:260 G0 s- $a0,0 o0,0,7 d0,{} \
         a0,3,2,0,0,{},2,260,260 Z P64 $g0 $d0",
        bits(1.0),
        260 * 260 * 3,
    );
    let serial_req = run(0, 0, &mt_stats_body);
    let serial_rust = observe_rust(&serial_req);
    requests.push(serial_req);
    for runner in ["@t1", "@t4", "@t8", "@r4", "@f123,8"] {
        let req = run(0, 0, &format!("{runner} {mt_stats_body}"));
        let mt_rust = observe_rust(&req);
        // Strip the extra `@:0/0 ` token and verify identical encoded bytes AND stats!
        let normalized = mt_rust.replacen(" @:0/0", "", 1);
        assert_eq!(
            normalized, serial_rust,
            "stats or bytes diverged under runner {runner}"
        );
        requests.push(req);
    }

    compare("step13 stats", requests);
}

/// `JxlEncoderSetDebugImageCallback` and `Dump*` hooks in `enc_patch_dictionary`
/// (`screenshot_like`, `is_background`, `background`, `ccs`, `patch_reference`)
/// for both XYB (`DumpXybImage` -> linear sRGB) and original-profile (`DumpImage`
/// -> sRGB), including clearing callback and exact allocator history (`mm = 3`).
#[test]
fn public_encoder_step13_debug_image_callback_matches_original() {
    jxl::jxl::hwy::select_scalar_decoder_for_test();
    jxl::jxl::hwy::select_scalar_encoder_for_test();

    let patch_hex = hex_bytes(&rgb_patch_sheet_128());
    let size = 128 * 128 * 3;
    let mut requests = Vec::new();

    // 1. XYB VarDCT with patches enabled -> emits all 5 debug images (DumpPlaneNormalized + DumpXybImage).
    let xyb_script = format!(
        "Bw:128,h:128 G0 s- !s0,1 o0,0,7 o0,8,1 d0,{} \
         a0,3,2,0,0,{size},x{patch_hex} Z P64 !r",
        bits(1.0),
    );
    let xyb_obs = observe_rust(&run(0, 0, &xyb_script));
    assert!(
        xyb_obs.contains("!:5;screenshot_like,")
            && xyb_obs.contains(";is_background,")
            && xyb_obs.contains(";background,")
            && xyb_obs.contains(";ccs,")
            && xyb_obs.contains(";patch_reference,"),
        "expected all 5 debug images in XYB patch encode, got: {xyb_obs}"
    );
    requests.push(run(0, 0, &xyb_script));

    // 2. Same XYB debug callback encode under size-tracking custom allocator (mm = 3)!
    requests.push(run(3, 0, &xyb_script));

    // 3. Original-profile Modular with patches enabled -> emits all 5 debug images (DumpPlaneNormalized + DumpImage).
    let orig_script = format!(
        "Bw:128,h:128,orig:1 G0 s- !s0,1 y0,1 o0,0,7 o0,8,1 \
         a0,3,2,0,0,{size},x{patch_hex} Z P64 !r",
    );
    let orig_obs = observe_rust(&run(0, 0, &orig_script));
    assert!(
        orig_obs.contains("!:5;screenshot_like,")
            && orig_obs.contains(";is_background,")
            && orig_obs.contains(";background,")
            && orig_obs.contains(";ccs,")
            && orig_obs.contains(";patch_reference,"),
        "expected all 5 debug images in original-profile patch encode, got: {orig_obs}"
    );
    requests.push(run(0, 0, &orig_script));

    // 4. Clearing the callback (`!s0,1` then `!s0,0`) emits 0 debug images.
    let cleared_script = format!(
        "Bw:128,h:128 G0 s- !s0,1 !s0,0 o0,0,7 o0,8,1 d0,{} \
         a0,3,2,0,0,{size},x{patch_hex} Z P64 !r",
        bits(1.0),
    );
    let cleared_obs = observe_rust(&run(0, 0, &cleared_script));
    assert!(
        cleared_obs.contains("!:0/0"),
        "expected 0 debug images after clearing callback, got: {cleared_obs}"
    );
    requests.push(run(0, 0, &cleared_script));

    compare("step13 debug image callback", requests);
}

/// Upstream `jxl_test` `RoundtripResample2MT`, `RoundtripOutOfOrderProcessing`,
/// and `RoundtripOutOfOrderProcessingBorder` runner-independence parity tests
/// across thread runner (1, 2, 4, 8), resizable runner (1, 2, 4, 8), and
/// deterministic out-of-order fake runners (`@f123,8`, `@f47,8`).
#[test]
fn public_encoder_step13_upstream_mt_and_out_of_order_match_original() {
    jxl::jxl::hwy::select_scalar_decoder_for_test();
    jxl::jxl::hwy::select_scalar_encoder_for_test();

    // 1. RoundtripResample2MT: large enough to have multiple groups after 2x downsampling
    //    (516x516 -> 258x258 = 2x2 groups), resampling=2, effort=3 (kFalcon).
    let resample2_mt = run(
        0,
        0,
        &format!(
            "Bw:516,h:516 G0 s- o0,2,2 o0,0,3 d0,{} \
             a0,3,2,0,0,{},1,516,516 Z P64",
            bits(1.0),
            516 * 516 * 3,
        ),
    );

    // 2. RoundtripOutOfOrderProcessing: 513x515 with EPF=3 (group border stress).
    let out_of_order = run(
        0,
        0,
        &format!(
            "Bw:513,h:515 G0 s- o0,9,3 d0,{} \
             a0,3,2,0,0,{},2,513,515 Z P64",
            bits(1.0),
            513 * 515 * 3,
        ),
    );

    // 3. RoundtripOutOfOrderProcessingBorder: 513x515 with EPF=3 and resampling=2.
    let out_of_order_border = run(
        0,
        0,
        &format!(
            "Bw:513,h:515 G0 s- o0,9,3 o0,2,2 d0,{} \
             a0,3,2,0,0,{},3,513,515 Z P64",
            bits(1.0),
            513 * 515 * 3,
        ),
    );

    // 4. Multi-group fast lossless (513x513, effort=1) and Modular lossless (300x300, effort=7).
    let fast_lossless_mt = run(
        0,
        0,
        &format!(
            "Bw:513,h:513,orig:1 G0 s- y0,1 o0,0,1 \
             a0,3,2,0,0,{},1,513,513 Z P64",
            513 * 513 * 3,
        ),
    );
    let modular_mt = run(
        0,
        0,
        &format!(
            "Bw:300,h:300,orig:1 G0 s- y0,1 o0,0,7 \
             a0,3,2,0,0,{},2,300,300 Z P64",
            300 * 300 * 3,
        ),
    );

    const ALL_RUNNERS: [&str; 10] = [
        RUNNERS[0], // @t1
        RUNNERS[1], // @t2
        RUNNERS[2], // @t4
        RUNNERS[3], // @t8
        RUNNERS[4], // @r1
        RUNNERS[5], // @r2
        RUNNERS[6], // @r4
        RUNNERS[7], // @r8
        "@f123,8", "@f47,8",
    ];
    compare_with_runners(
        "step13 upstream mt and out-of-order",
        vec![
            resample2_mt,
            out_of_order,
            out_of_order_border,
            fast_lossless_mt,
            modular_mt,
        ],
        None,
        &ALL_RUNNERS,
    );
}
