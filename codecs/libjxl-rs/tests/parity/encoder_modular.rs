// Copyright (c) the JPEG XL Project Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license in LICENSE.
// General Modular image and frame encoding and patch dictionary parity
// (encoder step 5, issue #114): lossless (d = 0) and lossy Modular at efforts
// 2–11, predictors, MA tree options, global/local/channel/lossy/delta palettes,
// RCT search, Squeeze / responsive, group sizes, uses_original_profile, custom
// bit depths, float lossless, streaming Modular, and VarDCT + Modular patches
// against the original C++ public encoder API.

use super::{
    bits, compare_admitted, compare_admitted_processor, output_bytes, output_schedule, run,
};

fn hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        use std::fmt::Write as _;
        let _ = write!(out, "{b:02x}");
    }
    out
}

/// Builds one general Modular `epub-run` history.
///
/// `data_type`: 0 = f32, 2 = u8, 3 = u16, 5 = f16.
#[expect(clippy::too_many_arguments, reason = "One history's fields")]
fn modular_history(
    prefix: &str,
    xsize: usize,
    ysize: usize,
    gray: bool,
    alpha: bool,
    bits_per_sample: u32,
    exponent_bits: u32,
    uses_original_profile: bool,
    data_type: u32,
    content: usize,
    settings: &str,
    processor: Option<&str>,
) -> String {
    let color_channels = if gray { 1 } else { 3 };
    let channels = color_channels + usize::from(alpha);
    let sample_bytes = match data_type {
        2 => 1,
        3 | 5 => 2,
        0 => 4,
        _ => unreachable!(),
    };
    let size = xsize * ysize * channels * sample_bytes;
    let mut info = format!(
        "Bw:{xsize},h:{ysize},bits:{bits_per_sample},exp:{exponent_bits},orig:{}",
        u8::from(uses_original_profile)
    );
    if alpha {
        info.push_str(&format!(",ec:1,ab:{bits_per_sample},aexp:{exponent_bits}"));
    }
    if gray {
        info.push_str(",c:1");
    }
    let color = if exponent_bits != 0 {
        format!(" g{}", u8::from(gray))
    } else {
        format!(" G{}", u8::from(gray))
    };
    let content_id = content + if alpha { 16 * 2 } else { 0 };
    let frame = format!("a0,{channels},{data_type},0,0,{size},{content_id},{xsize},{ysize}");
    let output = match processor {
        Some(proc_op) => format!("{proc_op} i r"),
        None => {
            let chunk = 4 << 20;
            if size < chunk {
                output_schedule(size + size / 2 + 4096)
            } else {
                let count = (size + size / 4 + 4096).div_ceil(chunk) + 1;
                vec![format!("p{chunk}"); count].join(" ")
            }
        }
    };
    run(
        0,
        0,
        &format!("{prefix}{info}{color} s-{settings} {frame} Z {output}"),
    )
}

/// Builds a palettized / few-colors 8-bit RGB or RGBA image in hex so palette
/// and delta-palette branches are guaranteed to fire.
fn few_colors_pixels(xsize: usize, ysize: usize, channels: usize, num_colors: usize) -> Vec<u8> {
    let mut palette = Vec::with_capacity(num_colors);
    for i in 0..num_colors {
        let r = ((i * 53 + 17) % 256) as u8;
        let g = ((i * 97 + 41) % 256) as u8;
        let b = ((i * 149 + 83) % 256) as u8;
        let a = if i % 5 == 0 { 0 } else { 255 };
        palette.push([r, g, b, a]);
    }
    let mut out = Vec::with_capacity(xsize * ysize * channels);
    for y in 0..ysize {
        for x in 0..xsize {
            let idx = ((x / 2) * 7 + (y / 2) * 13 + ((x ^ y) & 3)) % num_colors;
            let p = palette[idx];
            match channels {
                1 => out.push(p[0]),
                2 => out.extend_from_slice(&[p[0], p[3]]),
                3 => out.extend_from_slice(&p[..3]),
                4 => out.extend_from_slice(&p),
                _ => unreachable!(),
            }
        }
    }
    out
}

#[expect(clippy::too_many_arguments, reason = "Explicit-pixel history fields")]
fn explicit_pixel_history(
    prefix: &str,
    info_fields: &str,
    color_op: &str,
    settings: &str,
    channels: usize,
    data_type: u32,
    endianness: u32,
    pixels: &[u8],
) -> String {
    let size = pixels.len();
    let frame = format!(
        "a0,{channels},{data_type},{endianness},0,{size},x{}",
        hex(pixels)
    );
    let output = output_schedule(size + size / 2 + 4096);
    run(
        0,
        0,
        &format!("{prefix}B{info_fields}{color_op} s-{settings} {frame} Z {output}"),
    )
}

/// Lossless Modular (d = 0, JxlEncoderSetFrameLossless, uses_original_profile)
/// across efforts 2–11 (including Glacier e10 and TectonicPlate e11 with expert
/// options), over gray, RGB, RGBA, 8-bit, 16-bit, float (f16, f32), palettized
/// / few-colors, and screen / text-like content, with responsive and group-size
/// variants.
#[test]
fn public_encoder_modular_lossless_efforts_e2_to_e11_match_original() {
    jxl::jxl::hwy::select_scalar_decoder_for_test();
    jxl::jxl::hwy::select_scalar_encoder_for_test();
    let mut requests = Vec::new();

    // Efforts 2..=9 over gray, RGB, RGBA, 8/16-bit, float, screen content.
    for effort in 2..=9 {
        // 8-bit RGB + gray + RGBA
        requests.push(modular_history(
            "",
            37,
            29,
            false,
            false,
            8,
            0,
            true,
            2,
            4,
            &format!(" o0,0,{effort} y0,1"),
            None,
        ));
        requests.push(modular_history(
            "",
            31,
            23,
            true,
            false,
            8,
            0,
            true,
            2,
            3,
            &format!(" o0,0,{effort} y0,1"),
            None,
        ));
        requests.push(modular_history(
            "",
            29,
            31,
            false,
            true,
            8,
            0,
            true,
            2,
            2,
            &format!(" o0,0,{effort} y0,1"),
            None,
        ));
        // 16-bit RGB (level 10)
        requests.push(modular_history(
            "L10 ",
            24,
            20,
            false,
            false,
            16,
            0,
            true,
            3,
            4,
            &format!(" o0,0,{effort} y0,1"),
            None,
        ));
        // Float lossless (f16 & f32)
        requests.push(modular_history(
            "L10 ",
            20,
            16,
            false,
            false,
            16,
            5,
            true,
            5,
            4,
            &format!(" o0,0,{effort} y0,1"),
            None,
        ));
        requests.push(modular_history(
            "L10 ",
            16,
            20,
            effort % 2 == 0,
            effort % 3 == 0,
            32,
            8,
            true,
            0,
            3,
            &format!(" o0,0,{effort} y0,1"),
            None,
        ));
        // Screen / text-like content (content 5), with responsive & group-size shift
        let responsive = i32::from(effort % 2 == 1);
        let gss = (effort - 2) % 4;
        requests.push(modular_history(
            "",
            64,
            64,
            false,
            false,
            8,
            0,
            true,
            2,
            5,
            &format!(" o0,0,{effort} y0,1 o0,16,{responsive} o0,26,{gss}"),
            None,
        ));
    }

    // Palettized / few-colors content across efforts 2, 3, 5, 7, 9, 10, 11.
    let pal_rgb = few_colors_pixels(24, 24, 3, 19);
    let pal_rgba = few_colors_pixels(16, 16, 4, 12);
    for effort in [2, 3, 5, 7, 9, 10, 11] {
        let prefix = if effort >= 10 { "A " } else { "" };
        requests.push(explicit_pixel_history(
            prefix,
            "w:24,h:24,orig:1",
            " G0",
            &format!(" o0,0,{effort} y0,1"),
            3,
            2,
            0,
            &pal_rgb,
        ));
        requests.push(explicit_pixel_history(
            prefix,
            "w:16,h:16,ec:1,ab:8,orig:1",
            " G0",
            &format!(" o0,0,{effort} y0,1"),
            4,
            2,
            0,
            &pal_rgba,
        ));
    }

    // Efforts 10 (Glacier) and 11 (TectonicPlate, exercising both trial settings)
    // on compact images so the test stays fast while covering gray, RGB, RGBA,
    // 16-bit, float, responsive, and screen content.
    for effort in [10, 11] {
        requests.push(modular_history(
            "A ",
            16,
            16,
            false,
            false,
            8,
            0,
            true,
            2,
            4,
            &format!(" o0,0,{effort} y0,1"),
            None,
        ));
        requests.push(modular_history(
            "A ",
            16,
            12,
            true,
            false,
            8,
            0,
            true,
            2,
            3,
            &format!(" o0,0,{effort} y0,1 o0,16,1"),
            None,
        ));
        requests.push(modular_history(
            "A ",
            16,
            16,
            false,
            true,
            8,
            0,
            true,
            2,
            5,
            &format!(" o0,0,{effort} y0,1"),
            None,
        ));
        requests.push(modular_history(
            "A L10 ",
            12,
            12,
            false,
            false,
            16,
            0,
            true,
            3,
            4,
            &format!(" o0,0,{effort} y0,1"),
            None,
        ));
        requests.push(modular_history(
            "A L10 ",
            12,
            12,
            false,
            false,
            16,
            5,
            true,
            5,
            4,
            &format!(" o0,0,{effort} y0,1"),
            None,
        ));
    }

    compare_admitted("modular-lossless-e2-e11", requests);
}

/// Lossy Modular (modular = 1) across efforts 2–11 at d = 0.5, 1.0, 3.0 over
/// gray, RGB, RGBA, 8-bit, 16-bit, float, palettized, and screen content, both
/// XYB and uses_original_profile, with responsive (Squeeze) and group-size
/// variants.
#[test]
fn public_encoder_modular_lossy_efforts_e2_to_e11_match_original() {
    jxl::jxl::hwy::select_scalar_decoder_for_test();
    jxl::jxl::hwy::select_scalar_encoder_for_test();
    let mut requests = Vec::new();

    for effort in 2..=11 {
        let prefix = if effort >= 10 { "A " } else { "" };
        let (w, h) = if effort >= 10 { (16, 16) } else { (37, 29) };
        for (di, distance) in [0.5f32, 1.0, 3.0].iter().copied().enumerate() {
            // FindDotDictionary is step 7 (#112); at d >= 3.0 and effort >= 7
            // pass dots = 0 so the test exercises lossy Modular quantization
            // and Squeeze without entering dots.
            let dots_opt = if effort >= 7 && distance >= 3.0 {
                " o0,7,0"
            } else {
                ""
            };
            let responsive = i32::from((effort + di) % 2 == 1);
            let orig = (effort + di) % 3 == 0;
            let gss = (effort + di) % 4;
            // RGB 8-bit
            requests.push(modular_history(
                prefix,
                w,
                h,
                false,
                false,
                8,
                0,
                orig,
                2,
                4,
                &format!(
                    " o0,0,{effort} o0,11,1 d0,{} o0,16,{responsive} o0,26,{gss}{dots_opt}",
                    bits(distance)
                ),
                None,
            ));
            // Gray 8-bit
            requests.push(modular_history(
                prefix,
                w,
                h,
                true,
                false,
                8,
                0,
                !orig,
                2,
                3,
                &format!(
                    " o0,0,{effort} o0,11,1 d0,{} o0,16,{responsive}{dots_opt}",
                    bits(distance)
                ),
                None,
            ));
        }

        // RGBA, 16-bit, float, and screen content at representative distances.
        let (sw, sh) = if effort >= 10 { (16, 16) } else { (64, 64) };
        requests.push(modular_history(
            prefix,
            w,
            h,
            false,
            true,
            8,
            0,
            false,
            2,
            2,
            &format!(" o0,0,{effort} o0,11,1 d0,{} o0,16,1", bits(1.0)),
            None,
        ));
        requests.push(modular_history(
            &format!("{prefix}L10 "),
            w,
            h,
            false,
            false,
            16,
            0,
            false,
            3,
            4,
            &format!(" o0,0,{effort} o0,11,1 d0,{}", bits(2.0)),
            None,
        ));
        requests.push(modular_history(
            &format!("{prefix}L10 "),
            w,
            h,
            false,
            false,
            32,
            8,
            false,
            0,
            4,
            &format!(" o0,0,{effort} o0,11,1 d0,{}", bits(1.0)),
            None,
        ));
        requests.push(modular_history(
            prefix,
            sw,
            sh,
            false,
            false,
            8,
            0,
            false,
            2,
            5,
            &format!(" o0,0,{effort} o0,11,1 d0,{} o0,7,0", bits(3.0)),
            None,
        ));
    }

    // Palettized content with lossy Modular (both XYB and original profile).
    let pal = few_colors_pixels(24, 24, 3, 24);
    for (orig, dist) in [(0, 0.5f32), (1, 1.0), (0, 3.0)] {
        requests.push(explicit_pixel_history(
            "",
            &format!("w:24,h:24,orig:{orig}"),
            " G0",
            &format!(" o0,0,7 o0,11,1 d0,{} o0,7,0", bits(dist)),
            3,
            2,
            0,
            &pal,
        ));
    }

    compare_admitted("modular-lossy-e2-e11", requests);
}

/// Every Modular predictor (0–15), MA tree learning and prev-channel options,
/// global/local/channel palettes, lossy & delta palettes (matching
/// RoundtripLossyDeltaPalette and RoundtripLossyDeltaPaletteWP), RCT search and
/// explicit RCT (including 9 = permute to GBR + Weighted at effort 9), Squeeze,
/// group-size shifts, decoding speed tiers, Gaborish, EPF, keep_invisible, and
/// patches in Modular.
#[test]
fn public_encoder_modular_predictors_trees_palettes_rct_match_original() {
    jxl::jxl::hwy::select_scalar_decoder_for_test();
    jxl::jxl::hwy::select_scalar_encoder_for_test();
    let mut requests = Vec::new();

    // Every predictor 0..=15 (lossless and lossy).
    for pred in 0..=15 {
        requests.push(modular_history(
            "",
            33,
            27,
            false,
            false,
            8,
            0,
            true,
            2,
            4,
            &format!(" o0,0,7 y0,1 o0,27,{pred}"),
            None,
        ));
        requests.push(modular_history(
            "",
            33,
            27,
            false,
            false,
            8,
            0,
            false,
            2,
            4,
            &format!(" o0,0,7 o0,11,1 d0,{} o0,27,{pred}", bits(1.0)),
            None,
        ));
    }

    // MA tree options: nb_prev_channels (0..=3) and learning percent (0, 10, 50, 100).
    for prev in [0, 1, 2, 3] {
        requests.push(modular_history(
            "",
            40,
            32,
            false,
            true,
            8,
            0,
            true,
            2,
            4,
            &format!(" o0,0,7 y0,1 o0,29,{prev}"),
            None,
        ));
    }
    for pct in [0, 10, 50, 100] {
        requests.push(modular_history(
            "",
            40,
            32,
            false,
            false,
            8,
            0,
            true,
            2,
            4,
            &format!(" o0,0,7 y0,1 o0,28,{pct}"),
            None,
        ));
    }

    // Palettes: global, local, channel palettes, lossy palette & delta palette.
    let pal = few_colors_pixels(32, 32, 3, 25);
    for opts in [
        " o0,0,7 y0,1 o0,22,0",
        " o0,0,7 y0,1 o0,22,16",
        " o0,0,7 y0,1 o0,22,256",
        " o0,0,7 y0,1 o0,22,1024",
        &format!(" o0,0,7 y0,1 f0,20,{} f0,21,{}", bits(0.0), bits(100.0)),
        &format!(" o0,0,7 y0,1 f0,20,{} f0,21,{}", bits(100.0), bits(0.0)),
        &format!(" o0,0,7 y0,1 f0,20,{} f0,21,{}", bits(50.0), bits(50.0)),
    ] {
        requests.push(explicit_pixel_history(
            "",
            "w:32,h:32,orig:1",
            " G0",
            opts,
            3,
            2,
            0,
            &pal,
        ));
    }

    // RoundtripLossyDeltaPalette & RoundtripLossyDeltaPaletteWP shapes:
    // lossy_palette = 1, palette_colors = 0 (both lossy orig:1 and lossless + Weighted).
    requests.push(modular_history(
        "",
        64,
        48,
        false,
        false,
        8,
        0,
        true,
        2,
        4,
        &format!(" o0,0,7 o0,11,1 d0,{} o0,23,1 o0,22,0", bits(1.0)),
        None,
    ));
    requests.push(modular_history(
        "",
        64,
        48,
        false,
        false,
        8,
        0,
        true,
        2,
        4,
        " o0,0,7 y0,1 o0,23,1 o0,22,0 o0,27,6",
        None,
    ));

    // RCT colorspaces: auto (-1), none (0), YCoCg (6), permute GBR (9), 12, 41.
    for rct in [-1, 0, 6, 9, 12, 41] {
        requests.push(modular_history(
            "",
            36,
            36,
            false,
            false,
            8,
            0,
            true,
            2,
            4,
            &format!(" o0,0,7 y0,1 o0,25,{rct}"),
            None,
        ));
    }
    // RoundtripLosslessCustomWpPermuteRCT shape: effort 9, RCT 9, Weighted (6).
    requests.push(modular_history(
        "",
        48,
        48,
        false,
        false,
        8,
        0,
        true,
        2,
        4,
        " o0,0,9 y0,1 o0,25,9 o0,27,6",
        None,
    ));

    // Group size shifts (0..=3), decoding speed tiers (0..=4), keep_invisible,
    // Gaborish, EPF, patches in Modular.
    for gss in 0..=3 {
        requests.push(modular_history(
            "",
            160,
            140,
            false,
            false,
            8,
            0,
            true,
            2,
            4,
            &format!(" o0,0,5 y0,1 o0,26,{gss}"),
            None,
        ));
    }
    for speed in 0..=4 {
        requests.push(modular_history(
            "",
            32,
            32,
            false,
            false,
            8,
            0,
            true,
            2,
            4,
            &format!(" o0,0,7 y0,1 o0,1,{speed}"),
            None,
        ));
    }
    for extra in [
        " o0,0,7 y0,1 o0,12,0",
        " o0,0,7 y0,1 o0,12,1",
        &format!(" o0,0,7 o0,11,1 d0,{} o0,10,0 o0,9,0", bits(1.0)),
        &format!(" o0,0,7 o0,11,1 d0,{} o0,10,1 o0,9,2", bits(1.0)),
        " o0,0,7 y0,1 o0,8,0",
        " o0,0,7 y0,1 o0,8,1",
    ] {
        requests.push(modular_history(
            "", 64, 64, false, true, 8, 0, true, 2, 5, extra, None,
        ));
    }

    compare_admitted("modular-options-palettes-rct", requests);
}

/// Custom bit depths (1..=24 integer, 1..=16 PNM-style 1..=4ch, 3..=16 LE/BE
/// 1..=5ch with JXL_BIT_DEPTH_FROM_CODESTREAM, with and without responsive
/// Squeeze) and float lossless (f16, f32, and custom float 18-bit 6-exp,
/// 12-bit 4-exp, 24-bit 7-exp).
#[test]
fn public_encoder_modular_custom_bitdepths_and_float_match_original() {
    jxl::jxl::hwy::select_scalar_decoder_for_test();
    jxl::jxl::hwy::select_scalar_encoder_for_test();
    let mut requests = Vec::new();

    // RoundtripUnsignedCustomBitdepthLossless: 1..=5 channels, LE & BE,
    // bit depths 3..=16 with JXL_BIT_DEPTH_FROM_CODESTREAM (W0,1,0,0).
    for bitdepth in [3u32, 5, 7, 8, 9, 10, 12, 14, 16] {
        let data_type = if bitdepth <= 8 { 2 } else { 3 };
        let sample_bytes = if bitdepth <= 8 { 1 } else { 2 };
        let level = if bitdepth > 12 { "L10 " } else { "" };
        for endianness in [1u32, 2] {
            if bitdepth <= 8 && endianness == 2 {
                continue;
            }
            for num_channels in 1..=5usize {
                let gray = num_channels <= 2;
                let has_alpha = num_channels == 2 || num_channels >= 4;
                let extra_non_alpha = usize::from(num_channels == 5);
                let interleaved_ch = num_channels - extra_non_alpha;
                let (w, h) = (19, 17);
                let mask = (1u32 << bitdepth) - 1;
                let mut pixels = Vec::with_capacity(w * h * interleaved_ch * sample_bytes);
                for y in 0..h {
                    for x in 0..w {
                        for c in 0..interleaved_ch {
                            let val = (((x * 37 + y * 73 + c * 193) as u32) ^ 0x5A5A) & mask;
                            if sample_bytes == 1 {
                                pixels.push(val as u8);
                            } else if endianness == 1 {
                                pixels.extend_from_slice(&(val as u16).to_le_bytes());
                            } else {
                                pixels.extend_from_slice(&(val as u16).to_be_bytes());
                            }
                        }
                    }
                }
                let num_ec = usize::from(has_alpha) + extra_non_alpha;
                let mut info = format!("w:{w},h:{h},bits:{bitdepth},orig:1");
                if gray {
                    info.push_str(",c:1");
                }
                if num_ec > 0 {
                    info.push_str(&format!(",ec:{num_ec}"));
                }
                if has_alpha {
                    info.push_str(&format!(",ab:{bitdepth}"));
                }
                let ec_decl = if extra_non_alpha == 1 {
                    format!(" K1,1,{bitdepth},0,0,0,0,0,0,0,0")
                } else {
                    String::new()
                };
                let color = format!(" G{}", u8::from(gray));
                let frame = format!(
                    "a0,{interleaved_ch},{data_type},{endianness},0,{},x{}",
                    pixels.len(),
                    hex(&pixels)
                );
                let ec_frame = if extra_non_alpha == 1 {
                    let ec_size = w * h * sample_bytes;
                    format!(" E0,1,{data_type},{endianness},0,{ec_size},1,4,{w},{h}")
                } else {
                    String::new()
                };
                let out = output_schedule(pixels.len() * 2 + 4096);
                requests.push(run(
                    0,
                    0,
                    &format!(
                        "{level}B{info}{color}{ec_decl} s- o0,0,7 y0,1 W0,1,0,0 {frame}{ec_frame} Z {out}"
                    ),
                ));
            }
        }
    }

    // LosslessPNMRoundtrip-style: 1..=16 bits across 1..=4 channels with
    // JXL_BIT_DEPTH_FROM_CODESTREAM, efforts 1, 2, 7.
    for bitdepth in [1u32, 2, 4, 6, 8, 10, 12, 15, 16] {
        let data_type = if bitdepth <= 8 { 2 } else { 3 };
        let sample_bytes = if bitdepth <= 8 { 1 } else { 2 };
        let level = if bitdepth > 12 { "L10 " } else { "" };
        for channels in 1..=4usize {
            if bitdepth == 1 && (channels == 2 || channels == 4) {
                continue;
            }
            let gray = channels <= 2;
            let alpha = channels == 2 || channels == 4;
            let (w, h) = (17, 13);
            let mask = (1u32 << bitdepth) - 1;
            let mut pixels = Vec::with_capacity(w * h * channels * sample_bytes);
            for y in 0..h {
                for x in 0..w {
                    for c in 0..channels {
                        let val = ((x * 29 + y * 43 + c * 11) as u32) & mask;
                        if sample_bytes == 1 {
                            pixels.push(val as u8);
                        } else {
                            pixels.extend_from_slice(&(val as u16).to_le_bytes());
                        }
                    }
                }
            }
            let mut info = format!("w:{w},h:{h},bits:{bitdepth},orig:1");
            if gray {
                info.push_str(",c:1");
            }
            if alpha {
                info.push_str(&format!(",ec:1,ab:{bitdepth}"));
            }
            let effort = [1, 2, 7][(bitdepth as usize + channels) % 3];
            requests.push(explicit_pixel_history(
                level,
                &info,
                &format!(" G{}", u8::from(gray)),
                &format!(" o0,0,{effort} y0,1 W0,1,0,0"),
                channels,
                data_type,
                1,
                &pixels,
            ));
        }
    }

    // ModularTest::RoundtripLossless bit depths 1..=24 (public API maximum for
    // unsigned integer samples) with responsive = 0 and responsive = 1 Squeeze.
    for responsive in [0, 1] {
        for bitdepth in [1u32, 3, 7, 8, 11, 12, 13, 16, 20, 24] {
            let level = if bitdepth > 12 { "L10 " } else { "" };
            let w = 23 + (bitdepth as usize % 5);
            let h = 21 + (bitdepth as usize % 4);
            let factor = ((1u64 << bitdepth) - 1) as f64;
            let ifactor = 1.0 / factor;
            let mut pixels = Vec::with_capacity(w * h * 3 * 4);
            for y in 0..h {
                for x in 0..w {
                    for c in 0..3 {
                        let f = ((x * 17 + y * 31 + c * 59) % 256) as f64 / 255.0;
                        let u = (f * factor).round() as u32;
                        let v = (u as f64 * ifactor) as f32;
                        pixels.extend_from_slice(&v.to_le_bytes());
                    }
                }
            }
            requests.push(explicit_pixel_history(
                level,
                &format!("w:{w},h:{h},bits:{bitdepth},orig:1"),
                " G0",
                &format!(" o0,0,2 y0,1 o0,27,0 o0,16,{responsive}"),
                3,
                0,
                1,
                &pixels,
            ));
        }
    }

    // Float lossless: f16, f32, and custom float (18-bit 6-exp matching
    // ModularTest::RoundtripLosslessCustomFloat, plus 12-bit 4-exp and 24-bit 7-exp).
    for (bits_per_sample, exp_bits, decoding_speed) in [
        (16u32, 5u32, 0),
        (32, 8, 0),
        (18, 6, 2),
        (12, 4, 0),
        (24, 7, 2),
    ] {
        let (w, h) = (32, 24);
        let factor = 1.0f32 / (1u32 << 10) as f32;
        let mut pixels = Vec::with_capacity(w * h * 3 * 4);
        for y in 0..h {
            for x in 0..w {
                for c in 0..3 {
                    let v = factor * ((x ^ y ^ (c * 17)) as f32);
                    pixels.extend_from_slice(&v.to_le_bytes());
                }
            }
        }
        requests.push(explicit_pixel_history(
            "L10 ",
            &format!("w:{w},h:{h},bits:{bits_per_sample},exp:{exp_bits},orig:1"),
            " g0",
            &format!(" o0,0,2 y0,1 o0,27,0 o0,1,{decoding_speed}"),
            3,
            0,
            1,
            &pixels,
        ));
    }

    compare_admitted("modular-custom-bitdepths-float", requests);
}

/// Streaming Modular (`CanDoStreamingEncoding` beyond effort 2), buffering
/// -1..=3, output modes 0..=2, external output processor, `RoundtripLargeEmptyModular`
/// (effort 1, modular = 1, responsive = 1, decoding_speed = 2), and Modular
/// `StreamingSamePixels` instances (`effort` 1, 3, 5, 6, `group_size` -1/0,
/// `channel_colors_group_percent` -1/50/100, `use_full_image_heuristics = 0`,
/// default buffering vs `buffering = 3`).
#[test]
fn public_encoder_modular_streaming_and_large_empty_match_original() {
    jxl::jxl::hwy::select_scalar_decoder_for_test();
    jxl::jxl::hwy::select_scalar_encoder_for_test();
    let mut buffer_requests = Vec::new();
    let mut proc_requests = Vec::new();

    // Streaming Modular across efforts 2, 3, 5, 6, 7, 8 with >8 groups
    // (513x513 at group_size_shift = 0 -> 25 groups of 128x128; 768x768 at default 256 -> 9 groups).
    for (idx, effort) in [2, 3, 5, 6, 7, 8].iter().copied().enumerate() {
        let gray = idx % 3 == 1;
        let alpha = idx % 2 == 1;
        let buffering = [-1, 0, 2, 3][idx % 4];
        let output_mode = [0, 1, 2][idx % 3];
        let prefix = if output_mode == 2 { "U1 " } else { "" };
        let settings = format!(" o0,0,{effort} y0,1 o0,26,0 o0,34,{buffering} o0,40,{output_mode}");
        buffer_requests.push(modular_history(
            prefix, 513, 513, gray, alpha, 8, 0, true, 2, 4, &settings, None,
        ));
        if effort == 3 || effort == 7 {
            let proc_op = if effort == 3 { "w0,0,0,0" } else { "w4,0,0,0" };
            proc_requests.push(modular_history(
                prefix,
                768,
                768,
                false,
                alpha,
                8,
                0,
                true,
                2,
                2,
                &format!(" o0,0,{effort} y0,1 o0,34,3 o0,40,{output_mode}"),
                Some(proc_op),
            ));
        }
    }

    // RoundtripLargeEmptyModular (jxl_test.cc:403): effort 1, modular 1,
    // responsive 1, decoding_speed 2, 4ch sparse/empty large image.
    buffer_requests.push(modular_history(
        "",
        1024,
        1024,
        false,
        true,
        8,
        0,
        false,
        2,
        1,
        " o0,0,1 o0,11,1 o0,16,1 o0,1,2",
        None,
    ));

    // Modular instances of JxlStreamingEncodingTest::StreamingSamePixels
    // (jxl_test.cc:1921-1980): efforts 1, 3, 5, 6, d = 0, group_size -1 & 0,
    // channel_colors_group_percent -1, 50, 100, use_full_image_heuristics = 0,
    // comparing default buffering and buffering = 3.
    for effort in [1, 3, 5, 6] {
        for group_size in [-1, 0] {
            for palette_percent in [-1.0f32, 50.0, 100.0] {
                let alpha = (effort + usize::from(group_size == 0)) % 2 == 1;
                for buffering in [-1, 3] {
                    let mut settings = format!(
                        " o0,0,{effort} y0,1 o0,26,{group_size} f0,21,{} o0,38,0",
                        bits(palette_percent)
                    );
                    if buffering != -1 {
                        settings.push_str(&format!(" o0,34,{buffering}"));
                    }
                    buffer_requests.push(modular_history(
                        "", 385, 385, false, alpha, 8, 0, true, 2, 4, &settings, None,
                    ));
                }
            }
        }
    }

    compare_admitted("modular-streaming-and-large", buffer_requests);
    compare_admitted_processor("modular-streaming-processor", proc_requests);
}

/// Upstream patch-dictionary differential cases:
/// - jxl_test.cc RoundtripSmallPatches (256x256 RGB linear sRGB, e7, d = 0.1)
/// - jxl_test.cc RoundtripSmallPatchesAlpha (256x256 RGBA linear sRGB, e7, d = 0.1)
/// - patch_dictionary_test.cc GrayscaleModular & GrayscaleVarDCT (patches = 1)
/// - Equal-area patch tie-breaking (exercising libcpp_sort ordering)
///
/// Every case verifies both that patches actually fired (output differs from
/// `patches = 0`) and that the Rust output matches the C++ oracle byte-for-byte.
#[test]
fn public_encoder_patches_upstream_cases_match_original() {
    jxl::jxl::hwy::select_scalar_decoder_for_test();
    jxl::jxl::hwy::select_scalar_encoder_for_test();
    let mut requests = Vec::new();

    // RoundtripSmallPatches (jxl_test.cc:629): 256x256 RGB linear sRGB,
    // x % 4 == 0 && (y / 32) % 4 == 0 -> G = 127/255, e7, d = 0.1.
    let mut small_patches_rgb = vec![0u8; 256 * 256 * 3];
    for y in 0..256 {
        for x in 0..256 {
            if x % 4 == 0 && (y / 32) % 4 == 0 {
                small_patches_rgb[(y * 256 + x) * 3 + 1] = 127;
            }
        }
    }
    requests.push(explicit_pixel_history(
        "",
        "w:256,h:256",
        " g0",
        &format!(" o0,0,7 d0,{}", bits(0.1)),
        3,
        2,
        0,
        &small_patches_rgb,
    ));

    // RoundtripSmallPatchesAlpha (jxl_test.cc:601): same pattern + opaque alpha.
    let mut small_patches_rgba = vec![0u8; 256 * 256 * 4];
    for y in 0..256 {
        for x in 0..256 {
            let base = (y * 256 + x) * 4;
            if x % 4 == 0 && (y / 32) % 4 == 0 {
                small_patches_rgba[base + 1] = 127;
            }
            small_patches_rgba[base + 3] = 255;
        }
    }
    requests.push(explicit_pixel_history(
        "",
        "w:256,h:256,ec:1,ab:8",
        " g0",
        &format!(" o0,0,7 d0,{}", bits(0.1)),
        4,
        2,
        0,
        &small_patches_rgba,
    ));

    // Grayscale patch sheet (PatchDictionaryTest::GrayscaleModular & GrayscaleVarDCT):
    // repeating 6x8 glyphs on a uniform dark background.
    let mut gray_patches = vec![240u8; 128 * 128];
    let glyphs: [[u8; 6]; 4] = [
        [0b111110, 0b100010, 0b100010, 0b111110, 0b100010, 0b100010],
        [0b111100, 0b100010, 0b111100, 0b100010, 0b100010, 0b111100],
        [0b011110, 0b100000, 0b100000, 0b100000, 0b100000, 0b011110],
        [0b111110, 0b100000, 0b111100, 0b100000, 0b100000, 0b111110],
    ];
    for row in 0..10 {
        for col in 0..10 {
            let glyph = &glyphs[(row * 3 + col) % glyphs.len()];
            let y0 = 6 + row * 12;
            let x0 = 6 + col * 12;
            for (dy, &bits_row) in glyph.iter().enumerate() {
                for dx in 0..6 {
                    if (bits_row >> (5 - dx)) & 1 != 0 {
                        gray_patches[(y0 + dy) * 128 + (x0 + dx)] = 16;
                    }
                }
            }
        }
    }
    requests.push(explicit_pixel_history(
        "",
        "w:128,h:128,c:1,orig:1",
        " G1",
        " o0,0,7 y0,1 o0,8,1",
        1,
        2,
        0,
        &gray_patches,
    ));
    requests.push(explicit_pixel_history(
        "",
        "w:128,h:128,c:1",
        " G1",
        &format!(" o0,0,7 d0,{} o0,8,1", bits(1.0)),
        1,
        2,
        0,
        &gray_patches,
    ));

    // Equal-area patch tie-breaking (libcpp_sort): 10 distinct 5x5 repeating
    // glyphs of identical bounding-box area (25 pixels each) on an RGB canvas.
    let mut eq_area_rgb = vec![248u8; 128 * 128 * 3];
    for row in 0..10 {
        for col in 0..10 {
            let g = (row * 5 + col) % 10;
            let y0 = 6 + row * 12;
            let x0 = 6 + col * 12;
            let color = [
                ((g * 31 + 20) % 180) as u8,
                ((g * 59 + 10) % 180) as u8,
                ((g * 83 + 40) % 180) as u8,
            ];
            for dy in 0..5 {
                for dx in 0..5 {
                    let border = dy == 0 || dy == 4 || dx == 0 || dx == 4;
                    let inner = ((dx + dy + g) % 3) == 0;
                    if border || inner {
                        let base = ((y0 + dy) * 128 + (x0 + dx)) * 3;
                        eq_area_rgb[base..base + 3].copy_from_slice(&color);
                    }
                }
            }
        }
    }
    requests.push(explicit_pixel_history(
        "",
        "w:128,h:128",
        " G0",
        &format!(" o0,0,7 d0,{} o0,8,1", bits(1.0)),
        3,
        2,
        0,
        &eq_area_rgb,
    ));
    requests.push(explicit_pixel_history(
        "",
        "w:128,h:128,orig:1",
        " G0",
        " o0,0,7 y0,1 o0,8,1",
        3,
        2,
        0,
        &eq_area_rgb,
    ));

    // Confirm every single history actually produces patches on the C++ oracle
    // (its codestream differs from patches-off `o0,8,0`).
    let off: Vec<String> = requests
        .iter()
        .map(|req| {
            if req.contains(" o0,8,1") {
                req.replacen(" o0,8,1", " o0,8,0", 1)
            } else {
                req.replacen(" s- ", " s- o0,8,0 ", 1)
            }
        })
        .collect();
    let (with_patches_cpp, off_cpp) = (
        super::super::original_observations(&requests),
        super::super::original_observations(&off),
    );
    for ((req, on_obs), off_obs) in requests.iter().zip(&with_patches_cpp).zip(&off_cpp) {
        assert_ne!(
            output_bytes(on_obs),
            output_bytes(off_obs),
            "expected patches to fire on the original: {req}"
        );
    }

    compare_admitted("patches-upstream-cases", requests);
}
