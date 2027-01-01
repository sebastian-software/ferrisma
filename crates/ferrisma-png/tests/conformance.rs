//! Differential conformance and hardening tests for `ferrisma-png`,
//! cross-checked bit-for-bit against the independent `png` 0.18 crate.
#![allow(clippy::cast_possible_truncation, clippy::too_many_lines)]

use std::io::Cursor;

use ferrisma_png::chunk::{PNG_SIGNATURE, chunk_crc};
use ferrisma_png::{
    ColorSignal, ColorType, DecodeError, DecodedRow, EncoderConfig, Error, InterlaceMethod,
    OutputFormat, PngClli, PngCompression, PngFilter, PngMdcv, PngXmp, StreamingEncoder,
    decode_adam7_rows, decode_streaming_rows, inflate_bounded, parse_metadata,
};

fn build_chunk(kind: [u8; 4], payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(12 + payload.len());
    out.extend_from_slice(&u32::try_from(payload.len()).unwrap().to_be_bytes());
    out.extend_from_slice(&kind);
    out.extend_from_slice(payload);
    let crc = chunk_crc(&out[4..]);
    out.extend_from_slice(&crc.to_be_bytes());
    out
}

/// Insert `chunk` immediately before the first `IDAT` or before `IEND` (`after_idat = true`).
fn inject_chunk(png: &[u8], chunk: &[u8], after_idat: bool) -> Vec<u8> {
    let mut pos = 8;
    let target = if after_idat { b"IEND" } else { b"IDAT" };
    while pos + 8 <= png.len() {
        let len = u32::from_be_bytes([png[pos], png[pos + 1], png[pos + 2], png[pos + 3]]) as usize;
        if &png[pos + 4..pos + 8] == target {
            let mut out = Vec::with_capacity(png.len() + chunk.len());
            out.extend_from_slice(&png[..pos]);
            out.extend_from_slice(chunk);
            out.extend_from_slice(&png[pos..]);
            return out;
        }
        pos += 12 + len;
    }
    panic!("target chunk not found");
}

fn decode_with_ferrisma_u8(bytes: &[u8]) -> (OutputFormat, Vec<u8>) {
    let meta = parse_metadata(bytes, 100_000_000, 16 * 1024 * 1024).unwrap();
    let fmt = OutputFormat::from_metadata(&meta);
    let mut out = Vec::new();
    let rows = 0..meta.ihdr.height;
    match meta.ihdr.interlace {
        InterlaceMethod::None => {
            decode_streaming_rows::<()>(bytes, &meta, rows, |_y, row| {
                match row {
                    DecodedRow::U8(s) => out.extend_from_slice(s),
                    DecodedRow::U16(s) => {
                        for &v in s {
                            out.extend_from_slice(&v.to_be_bytes());
                        }
                    }
                }
                Ok(())
            })
            .unwrap();
        }
        InterlaceMethod::Adam7 => {
            decode_adam7_rows::<()>(
                bytes,
                &meta,
                rows,
                |n| Ok(vec![0; n]),
                |n| Ok(vec![0; n]),
                |_y, row| {
                    match row {
                        DecodedRow::U8(s) => out.extend_from_slice(s),
                        DecodedRow::U16(s) => {
                            for &v in s {
                                out.extend_from_slice(&v.to_be_bytes());
                            }
                        }
                    }
                    Ok(())
                },
            )
            .unwrap();
        }
    }
    (fmt, out)
}

fn decode_with_oracle_png(bytes: &[u8]) -> (png::OutputInfo, Vec<u8>) {
    let mut decoder = png::Decoder::new(Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::EXPAND);
    let mut reader = decoder.read_info().unwrap();
    let mut buf = vec![0_u8; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut buf).unwrap();
    buf.truncate(info.buffer_size());
    (info, buf)
}

#[test]
fn differential_decode_all_color_types_depths_trns_and_filters() {
    let sizes = [(1_u32, 1_u32), (3, 5), (7, 9), (16, 17), (33, 19)];
    let filters = [
        png::Filter::NoFilter,
        png::Filter::Sub,
        png::Filter::Up,
        png::Filter::Avg,
        png::Filter::Paeth,
        png::Filter::Adaptive,
    ];

    for (w, h) in sizes {
        for &filter in &filters {
            // 1. Grayscale 1, 2, 4, 8, 16-bit (with and without tRNS)
            for &(depth, png_depth) in &[
                (1_u8, png::BitDepth::One),
                (2, png::BitDepth::Two),
                (4, png::BitDepth::Four),
                (8, png::BitDepth::Eight),
                (16, png::BitDepth::Sixteen),
            ] {
                for with_trns in [false, true] {
                    let row_bytes = (w as usize * depth as usize).div_ceil(8);
                    let mut raw = vec![0_u8; row_bytes * h as usize];
                    for (i, b) in raw.iter_mut().enumerate() {
                        *b = ((i * 53 + 17 + w as usize) & 0xff) as u8;
                    }
                    let mut encoded = Vec::new();
                    {
                        let mut enc = png::Encoder::new(&mut encoded, w, h);
                        enc.set_color(png::ColorType::Grayscale);
                        enc.set_depth(png_depth);
                        enc.set_filter(filter);
                        if with_trns {
                            let val: u16 = if depth == 16 {
                                0x1234
                            } else {
                                (1_u16 << depth) - 1
                            };
                            enc.set_trns(val.to_be_bytes().to_vec());
                        }
                        let mut writer = enc.write_header().unwrap();
                        writer.write_image_data(&raw).unwrap();
                    }
                    let (_fmt, actual) = decode_with_ferrisma_u8(&encoded);
                    let (_info, expected) = decode_with_oracle_png(&encoded);
                    assert_eq!(
                        actual, expected,
                        "Gray {depth}-bit trns={with_trns} {w}x{h} filter={filter:?}"
                    );
                }
            }

            // 2. Indexed 1, 2, 4, 8-bit (with and without tRNS)
            for &(depth, png_depth) in &[
                (1_u8, png::BitDepth::One),
                (2, png::BitDepth::Two),
                (4, png::BitDepth::Four),
                (8, png::BitDepth::Eight),
            ] {
                for with_trns in [false, true] {
                    let entries = (1_usize << depth).min(13);
                    let mut palette = Vec::with_capacity(entries * 3);
                    for i in 0..entries {
                        palette.push(((i * 71) & 0xff) as u8);
                        palette.push(((i * 113 + 31) & 0xff) as u8);
                        palette.push(((i * 197 + 7) & 0xff) as u8);
                    }
                    let row_bytes = (w as usize * depth as usize).div_ceil(8);
                    let ppb = 8 / depth as usize;
                    let mut raw = vec![0_u8; row_bytes * h as usize];
                    for y in 0..h as usize {
                        for x in 0..w as usize {
                            let idx = ((x * 5 + y * 3) % entries) as u8;
                            let byte_i = y * row_bytes + x / ppb;
                            let shift = 8 - depth as usize * ((x % ppb) + 1);
                            raw[byte_i] |= idx << shift;
                        }
                    }
                    let mut encoded = Vec::new();
                    {
                        let mut enc = png::Encoder::new(&mut encoded, w, h);
                        enc.set_color(png::ColorType::Indexed);
                        enc.set_depth(png_depth);
                        enc.set_filter(filter);
                        enc.set_palette(palette);
                        if with_trns {
                            let trns: Vec<u8> =
                                (0..entries.min(5)).map(|i| (i * 51) as u8).collect();
                            enc.set_trns(trns);
                        }
                        let mut writer = enc.write_header().unwrap();
                        writer.write_image_data(&raw).unwrap();
                    }
                    let (_fmt, actual) = decode_with_ferrisma_u8(&encoded);
                    let (_info, expected) = decode_with_oracle_png(&encoded);
                    assert_eq!(
                        actual, expected,
                        "Indexed {depth}-bit trns={with_trns} {w}x{h} filter={filter:?}"
                    );
                }
            }

            // 3. GrayscaleAlpha, Truecolor (+ tRNS), TruecolorAlpha at 8 and 16 bits
            for &(ct, channels) in &[
                (png::ColorType::GrayscaleAlpha, 2_usize),
                (png::ColorType::Rgb, 3),
                (png::ColorType::Rgba, 4),
            ] {
                for &(depth, png_depth) in
                    &[(8_u8, png::BitDepth::Eight), (16, png::BitDepth::Sixteen)]
                {
                    let bps = (depth / 8) as usize;
                    let mut raw = vec![0_u8; w as usize * h as usize * channels * bps];
                    for (i, b) in raw.iter_mut().enumerate() {
                        *b = ((i * 29 + 13) & 0xff) as u8;
                    }
                    let trns_modes: &[bool] = if ct == png::ColorType::Rgb {
                        &[false, true]
                    } else {
                        &[false]
                    };
                    for &with_trns in trns_modes {
                        let mut encoded = Vec::new();
                        {
                            let mut enc = png::Encoder::new(&mut encoded, w, h);
                            enc.set_color(ct);
                            enc.set_depth(png_depth);
                            enc.set_filter(filter);
                            if with_trns {
                                // Match the very first pixel so tRNS triggers.
                                let trns = if depth == 8 {
                                    vec![0, raw[0], 0, raw[1], 0, raw[2]]
                                } else {
                                    raw[..6].to_vec()
                                };
                                enc.set_trns(trns);
                            }
                            let mut writer = enc.write_header().unwrap();
                            writer.write_image_data(&raw).unwrap();
                        }
                        let (_fmt, actual) = decode_with_ferrisma_u8(&encoded);
                        let (_info, expected) = decode_with_oracle_png(&encoded);
                        assert_eq!(
                            actual, expected,
                            "{ct:?} {depth}-bit trns={with_trns} {w}x{h} filter={filter:?}"
                        );
                    }
                }
            }
        }
    }
}

/// For samples below 16 bits only the low bits of a `tRNS` value count, and a
/// decoder must mask the others (ISO/IEC 15948 §11.3.2.1, as libpng does).
#[test]
fn trns_ignores_bits_above_the_sample_depth() {
    let encode = |color, depth, raw: &[u8], trns: &[u16]| {
        let mut encoded = Vec::new();
        let mut enc = png::Encoder::new(&mut encoded, 8, 1);
        enc.set_color(color);
        enc.set_depth(depth);
        enc.set_trns(
            trns.iter()
                .flat_map(|v| v.to_be_bytes())
                .collect::<Vec<_>>(),
        );
        let mut writer = enc.write_header().unwrap();
        writer.write_image_data(raw).unwrap();
        writer.finish().unwrap();
        encoded
    };

    for (bits, depth) in [
        (1_u32, png::BitDepth::One),
        (2, png::BitDepth::Two),
        (4, png::BitDepth::Four),
        (8, png::BitDepth::Eight),
    ] {
        let raw = [0x1b, 0xe4, 0x27, 0xd8, 0x01, 0xfe, 0x80, 0x7f];
        let raw = &raw[..bits as usize];
        // The value of the first pixel, so that at least one pixel is transparent.
        let clean = u16::from(raw[0] >> (8 - bits));
        let gray = png::ColorType::Grayscale;
        let (_, expected) = decode_with_ferrisma_u8(&encode(gray, depth, raw, &[clean]));
        assert_eq!(
            expected[1], 0,
            "gray {bits}-bit: first pixel is transparent"
        );
        for extra in [0x0100_u16, 0xff00, u16::MAX << bits] {
            let dirty = encode(gray, depth, raw, &[clean | extra]);
            let (_, actual) = decode_with_ferrisma_u8(&dirty);
            assert_eq!(actual, expected, "gray {bits}-bit tRNS bits {extra:#06x}");
        }
    }

    let mut raw = [0x40_u8; 24];
    raw[..3].copy_from_slice(&[0x12, 0x34, 0x56]);
    let rgb = png::ColorType::Rgb;
    let eight = png::BitDepth::Eight;
    let (_, expected) =
        decode_with_ferrisma_u8(&encode(rgb, eight, &raw, &[0x0012, 0x0034, 0x0056]));
    assert_eq!(expected[3], 0, "RGB: first pixel is transparent");
    let dirty = encode(rgb, eight, &raw, &[0x0112, 0xff34, 0x8056]);
    assert_eq!(decode_with_ferrisma_u8(&dirty).1, expected);
    assert_eq!(decode_with_oracle_png(&dirty).1, expected);
}

#[test]
fn adam7_interlaced_matches_oracle_across_edge_dimensions() {
    const PASSES: [(u32, u32, u32, u32); 7] = [
        (0, 8, 0, 8),
        (4, 8, 0, 8),
        (0, 4, 4, 8),
        (2, 4, 0, 4),
        (0, 2, 2, 4),
        (1, 2, 0, 2),
        (0, 1, 1, 2),
    ];
    // Include 1x1, 1x9, 9x1, 4x4, 7x7, 17x13 (exercises empty Adam7 passes!).
    for (w, h) in [(1_u32, 1_u32), (1, 9), (9, 1), (4, 4), (7, 7), (17, 13)] {
        for &(ct, depth, channels) in &[
            (png::ColorType::Grayscale, 1_u8, 1_usize),
            (png::ColorType::Grayscale, 4, 1),
            (png::ColorType::Grayscale, 8, 1),
            (png::ColorType::Grayscale, 16, 1),
            (png::ColorType::Rgb, 8, 3),
            (png::ColorType::Rgba, 8, 4),
            (png::ColorType::Rgba, 16, 4),
        ] {
            let png_depth = match depth {
                1 => png::BitDepth::One,
                4 => png::BitDepth::Four,
                8 => png::BitDepth::Eight,
                16 => png::BitDepth::Sixteen,
                _ => unreachable!(),
            };
            // Encode a non-interlaced reference image first, then build an Adam7 PNG via manual pass packing.
            let row_bytes = (w as usize * channels * depth as usize).div_ceil(8);
            let mut plain_pixels = vec![0_u8; row_bytes * h as usize];
            for (i, b) in plain_pixels.iter_mut().enumerate() {
                *b = ((i * 41 + 7 + w as usize) & 0xff) as u8;
            }
            // Pack Adam7 passes directly from a decoded reference pixel grid (for 8/16-bit) or bit grid.
            let mut adam7_stream = Vec::new();
            for &(xs, xstep, ys, ystep) in &PASSES {
                if w <= xs || h <= ys {
                    continue;
                }
                let pw = (w - xs).div_ceil(xstep);
                let ph = (h - ys).div_ceil(ystep);
                let p_row_bytes = (pw as usize * channels * depth as usize).div_ceil(8);
                for py in 0..ph {
                    // Use filter 0 (None) for simplicity; filter kernels are tested independently.
                    adam7_stream.push(0);
                    let sy = ys + py * ystep;
                    let mut prow = vec![0_u8; p_row_bytes];
                    if depth >= 8 {
                        let bpp = channels * (depth / 8) as usize;
                        for px in 0..pw {
                            let sx = xs + px * xstep;
                            let src = (sy as usize) * row_bytes + (sx as usize) * bpp;
                            let dst = (px as usize) * bpp;
                            prow[dst..dst + bpp].copy_from_slice(&plain_pixels[src..src + bpp]);
                        }
                    } else {
                        let ppb = 8 / depth as usize;
                        let mask = (1_u8 << depth) - 1;
                        for px in 0..pw {
                            let sx = xs + px * xstep;
                            let sbyte =
                                plain_pixels[(sy as usize) * row_bytes + (sx as usize) / ppb];
                            let sshift = 8 - depth as usize * (((sx as usize) % ppb) + 1);
                            let val = (sbyte >> sshift) & mask;
                            let dshift = 8 - depth as usize * (((px as usize) % ppb) + 1);
                            prow[(px as usize) / ppb] |= val << dshift;
                        }
                    }
                    adam7_stream.extend_from_slice(&prow);
                }
            }

            let mut ihdr = [0_u8; 13];
            ihdr[0..4].copy_from_slice(&w.to_be_bytes());
            ihdr[4..8].copy_from_slice(&h.to_be_bytes());
            ihdr[8] = depth;
            ihdr[9] = match ct {
                png::ColorType::Grayscale => 0,
                png::ColorType::Rgb => 2,
                png::ColorType::Rgba => 6,
                _ => unreachable!(),
            };
            ihdr[12] = 1; // Adam7

            let compressed = fdeflate::compress_to_vec(&adam7_stream);
            let mut png_bytes = PNG_SIGNATURE.to_vec();
            png_bytes.extend_from_slice(&build_chunk(*b"IHDR", &ihdr));
            png_bytes.extend_from_slice(&build_chunk(*b"IDAT", &compressed));
            png_bytes.extend_from_slice(&build_chunk(*b"IEND", &[]));

            let (_fmt, actual) = decode_with_ferrisma_u8(&png_bytes);
            let (_info, expected) = decode_with_oracle_png(&png_bytes);
            assert_eq!(actual, expected, "Adam7 {ct:?} {png_depth:?} {w}x{h}");
        }
    }
}

#[test]
fn streaming_encoder_round_trips_all_presets_filters_and_hdr_with_oracle() {
    let w = 47_u32;
    let h = 29_u32;
    let mut rgba8 = vec![0_u8; (w * h * 4) as usize];
    for y in 0..h {
        for x in 0..w {
            let i = ((y * w + x) * 4) as usize;
            rgba8[i] = ((x * 7 + y * 3) & 0xff) as u8;
            rgba8[i + 1] = (((x * 13) ^ (y * 11)) & 0xff) as u8;
            rgba8[i + 2] = ((x + y * 19) & 0xff) as u8;
            rgba8[i + 3] = if (x + y) % 5 == 0 { 128 } else { 255 };
        }
    }

    for compression in [
        PngCompression::Fastest,
        PngCompression::Fast,
        PngCompression::Balanced,
        PngCompression::Best,
        PngCompression::Level(0),
        PngCompression::Level(3),
    ] {
        for filter in [
            PngFilter::Adaptive,
            PngFilter::None,
            PngFilter::Sub,
            PngFilter::Up,
            PngFilter::Average,
            PngFilter::Paeth,
        ] {
            let mut enc = StreamingEncoder::new(EncoderConfig {
                width: w,
                height: h,
                color_type: ColorType::TruecolorAlpha,
                bit_depth: 8,
                compression,
                filter,
                color: ColorSignal::Srgb,
                max_output_bytes: 16 * 1024 * 1024,
            })
            .unwrap();
            for row in rgba8.chunks_exact((w * 4) as usize) {
                enc.write_row_u8(row).unwrap();
            }
            let bytes = enc.finish().unwrap();

            let (_info, oracle_pixels) = decode_with_oracle_png(&bytes);
            assert_eq!(oracle_pixels, rgba8, "{compression:?} {filter:?}");
            let (fmt, self_pixels) = decode_with_ferrisma_u8(&bytes);
            assert_eq!(fmt, OutputFormat::Rgba8);
            assert_eq!(self_pixels, rgba8);

            let meta = parse_metadata(&bytes, 100_000_000, 16 * 1024 * 1024).unwrap();
            assert_eq!(meta.srgb, Some(1));
        }
    }

    // 16-bit HDR RGB with cICP + cLLI + mDCV.
    let mut rgba16 = vec![0_u16; (w * h * 4) as usize];
    for (i, sample) in rgba16.iter_mut().enumerate() {
        *sample = ((i * 257 + 19) & 0xffff) as u16;
    }
    let clli = PngClli {
        max_cll_0001: 1000 * 10_000,
        max_fall_0001: 400 * 10_000,
    };
    let mdcv = PngMdcv([
        1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24,
    ]);
    let mut enc = StreamingEncoder::new(EncoderConfig {
        width: w,
        height: h,
        color_type: ColorType::Truecolor,
        bit_depth: 16,
        compression: PngCompression::Balanced,
        filter: PngFilter::Adaptive,
        color: ColorSignal::Cicp {
            cicp: [9, 16, 0, 1],
            clli: Some(clli),
            mdcv: Some(mdcv),
        },
        max_output_bytes: 16 * 1024 * 1024,
    })
    .unwrap();
    for row in rgba16.chunks_exact((w * 4) as usize) {
        enc.write_row_rgb_from_rgba_u16(row).unwrap();
    }
    let hdr_bytes = enc.finish().unwrap();
    let meta = parse_metadata(&hdr_bytes, 100_000_000, 16 * 1024 * 1024).unwrap();
    assert_eq!(meta.cicp, Some([9, 16, 0, 1]));
    assert_eq!(meta.clli, Some(clli));
    assert_eq!(meta.mdcv, Some(mdcv));

    let mut expected_be = Vec::new();
    for px in rgba16.as_chunks::<4>().0 {
        expected_be.extend_from_slice(&px[0].to_be_bytes());
        expected_be.extend_from_slice(&px[1].to_be_bytes());
        expected_be.extend_from_slice(&px[2].to_be_bytes());
    }
    let (_info, oracle_hdr) = decode_with_oracle_png(&hdr_bytes);
    assert_eq!(oracle_hdr, expected_be);
    let (fmt, self_hdr) = decode_with_ferrisma_u8(&hdr_bytes);
    assert_eq!(fmt, OutputFormat::Rgb16);
    assert_eq!(self_hdr, expected_be);
}

#[test]
fn container_hardening_refusals_post_idat_metadata_and_tail_validation() {
    let mut enc = StreamingEncoder::new(EncoderConfig {
        width: 8,
        height: 8,
        color_type: ColorType::Truecolor,
        bit_depth: 8,
        compression: PngCompression::Balanced,
        filter: PngFilter::Sub,
        color: ColorSignal::Srgb,
        max_output_bytes: 1024 * 1024,
    })
    .unwrap();
    let row = vec![123_u8; 8 * 3];
    for _ in 0..8 {
        enc.write_row_u8(&row).unwrap();
    }
    let base = enc.finish().unwrap();

    // 1. APNG acTL refusal (even single-frame acTL!).
    let actl = build_chunk(*b"acTL", &[0, 0, 0, 1, 0, 0, 0, 0]);
    let apng = inject_chunk(&base, &actl, false);
    assert_eq!(
        parse_metadata(&apng, 100, 1024).unwrap_err(),
        Error::Animation
    );

    // 2. Unknown critical chunk refusal (uppercase first byte).
    let crit = build_chunk(*b"FOOo", b"nope");
    let with_crit = inject_chunk(&base, &crit, false);
    assert_eq!(
        parse_metadata(&with_crit, 100, 1024).unwrap_err(),
        Error::UnsupportedCriticalChunk(*b"FOOo")
    );

    // 3. Post-IDAT eXIf, compressed XMP iTXt, and unknown ancillary chunk are all observed.
    let exif_chunk = build_chunk(*b"eXIf", b"II*\0\x08\0\0\0\0\0");
    let xmp_payload = b"<x:xmpmeta>hello</x:xmpmeta>";
    let xmp_z = fdeflate::compress_to_vec(xmp_payload);
    let mut itxt = Vec::new();
    itxt.extend_from_slice(b"XML:com.adobe.xmp\0");
    itxt.push(1); // compressed
    itxt.push(0); // deflate
    itxt.push(0); // empty lang
    itxt.push(0); // empty translated keyword
    itxt.extend_from_slice(&xmp_z);
    let itxt_chunk = build_chunk(*b"iTXt", &itxt);
    let unk_chunk = build_chunk(*b"xyZw", b"custom");
    let enriched = inject_chunk(
        &inject_chunk(&inject_chunk(&base, &exif_chunk, true), &itxt_chunk, true),
        &unk_chunk,
        true,
    );
    let meta = parse_metadata(&enriched, 100, 1024).unwrap();
    assert!(meta.has_exif);
    assert!(meta.exif.is_some());
    assert!(meta.has_xmp);
    assert!(meta.has_unknown_ancillary);
    let Some(PngXmp::Compressed(z)) = meta.xmp else {
        panic!("expected compressed XMP");
    };
    assert_eq!(inflate_bounded(z, 1024).unwrap(), xmp_payload);

    // 4. Oversized iCCP zip bomb fails immediately with ProfileTooLarge.
    let big_zero = vec![0_u8; 256 * 1024];
    let big_z = fdeflate::compress_to_vec(&big_zero);
    let mut iccp_payload = b"test\0\0".to_vec();
    iccp_payload.extend_from_slice(&big_z);
    let iccp_chunk = build_chunk(*b"iCCP", &iccp_payload);
    let with_bomb = inject_chunk(&base, &iccp_chunk, false);
    assert_eq!(
        parse_metadata(&with_bomb, 100, 1024).unwrap_err(),
        Error::ProfileTooLarge
    );

    // 5. Pixel limit enforced before decoding.
    assert_eq!(
        parse_metadata(&base, 63, 1024).unwrap_err(),
        Error::PixelLimit {
            pixels: 64,
            limit: 63
        }
    );

    // 6. Corrupted IDAT CRC is caught even when only row 0..1 is requested (tail validation).
    let mut corrupt_crc = base.clone();
    // Flip last byte before IEND (which is the IDAT CRC).
    let idat_crc_pos = corrupt_crc.len() - 12 - 1;
    corrupt_crc[idat_crc_pos] ^= 0x01;
    let meta = parse_metadata(&corrupt_crc, 100, 1024).unwrap();
    let err = decode_streaming_rows::<()>(&corrupt_crc, &meta, 0..1, |_, _| Ok(())).unwrap_err();
    assert!(matches!(err, DecodeError::Png(Error::Malformed(_))));

    // 7. Output byte limit enforced on both zlib and fdeflate encoders.
    for compression in [PngCompression::Fastest, PngCompression::Balanced] {
        let res = StreamingEncoder::new(EncoderConfig {
            width: 64,
            height: 64,
            color_type: ColorType::Truecolor,
            bit_depth: 8,
            compression,
            filter: PngFilter::None,
            color: ColorSignal::Srgb,
            max_output_bytes: 128,
        })
        .and_then(|mut enc| {
            let mut row = vec![0_u8; 64 * 3];
            for y in 0..64 {
                for (x, b) in row.iter_mut().enumerate() {
                    *b = ((x * 73 + y * 137) & 0xff) as u8;
                }
                enc.write_row_u8(&row)?;
            }
            enc.finish()
        });
        assert!(
            matches!(res, Err(Error::OutputLimit { .. })),
            "expected OutputLimit for {compression:?}, got {res:?}"
        );
    }
}

#[test]
#[ignore = "manual release benchmark comparing ferrisma-png against png 0.18 (ADR-0050)"]
#[allow(clippy::too_many_lines)]
fn bench_png_decode_and_encode_vs_png_crate() {
    use std::time::Instant;

    fn run_bench(label: &str, width: u32, height: u32, color_type: ColorType, pixels: &[u8]) {
        let channels = match color_type {
            ColorType::Truecolor => 3_usize,
            ColorType::TruecolorAlpha => 4_usize,
            _ => unreachable!(),
        };
        let row_bytes = (width as usize) * channels;
        let iters = 5_u32;

        println!("\n=== {label} ({width}x{height}, {channels}ch) ===");

        // Reference png 0.18 encode at Fast / Balanced / High.
        let mut ref_balanced = Vec::new();
        for (name, comp) in [
            ("png 0.18 Fast", png::Compression::Fast),
            ("png 0.18 Balanced", png::Compression::Balanced),
            ("png 0.18 High", png::Compression::High),
        ] {
            let mut best_ms = f64::MAX;
            let mut size = 0_usize;
            for _ in 0..iters {
                let start = Instant::now();
                let mut buf = Vec::with_capacity(pixels.len() / 2);
                {
                    let mut enc = png::Encoder::new(&mut buf, width, height);
                    enc.set_color(if channels == 4 {
                        png::ColorType::Rgba
                    } else {
                        png::ColorType::Rgb
                    });
                    enc.set_depth(png::BitDepth::Eight);
                    enc.set_compression(comp);
                    let mut writer = enc.write_header().unwrap();
                    writer.write_image_data(pixels).unwrap();
                }
                let ms = start.elapsed().as_secs_f64() * 1000.0;
                best_ms = best_ms.min(ms);
                size = buf.len();
                if matches!(comp, png::Compression::Balanced) && ref_balanced.is_empty() {
                    ref_balanced = buf;
                }
            }
            println!("  encode {name:<24}: {best_ms:7.2} ms  ({size:>9} B)");
        }

        // ferrisma-png encode at Fastest / Fast / Balanced / Best.
        for (name, comp) in [
            ("ferrisma-png Fastest", PngCompression::Fastest),
            ("ferrisma-png Fast", PngCompression::Fast),
            ("ferrisma-png Balanced", PngCompression::Balanced),
            ("ferrisma-png Best", PngCompression::Best),
        ] {
            let mut best_ms = f64::MAX;
            let mut size = 0_usize;
            for _ in 0..iters {
                let start = Instant::now();
                let mut enc = StreamingEncoder::new(EncoderConfig {
                    width,
                    height,
                    color_type,
                    bit_depth: 8,
                    compression: comp,
                    filter: PngFilter::Adaptive,
                    color: ColorSignal::Srgb,
                    max_output_bytes: 64 * 1024 * 1024,
                })
                .unwrap();
                for row in pixels.chunks_exact(row_bytes) {
                    enc.write_row_u8(row).unwrap();
                }
                let out = enc.finish().unwrap();
                let ms = start.elapsed().as_secs_f64() * 1000.0;
                best_ms = best_ms.min(ms);
                size = out.len();
            }
            println!("  encode {name:<24}: {best_ms:7.2} ms  ({size:>9} B)");
        }

        // Decode comparison on the same Balanced PNG bytes.
        let mut png_crate_ms = f64::MAX;
        let mut png_crate_out = vec![0_u8; pixels.len()];
        for _ in 0..iters {
            let start = Instant::now();
            let decoder = png::Decoder::new(std::io::Cursor::new(&ref_balanced));
            let mut reader = decoder.read_info().unwrap();
            reader.next_frame(&mut png_crate_out).unwrap();
            png_crate_ms = png_crate_ms.min(start.elapsed().as_secs_f64() * 1000.0);
        }
        assert_eq!(png_crate_out, pixels);

        let mut ferrisma_ms = f64::MAX;
        let mut ferrisma_out = vec![0_u8; pixels.len()];
        for _ in 0..iters {
            let start = Instant::now();
            let meta = parse_metadata(&ref_balanced, 100_000_000, 16 * 1024 * 1024).unwrap();
            decode_streaming_rows::<()>(&ref_balanced, &meta, 0..height, |y, row| {
                let DecodedRow::U8(src) = row else {
                    unreachable!();
                };
                let dst = (y as usize) * row_bytes;
                ferrisma_out[dst..dst + row_bytes].copy_from_slice(src);
                Ok(())
            })
            .unwrap();
            ferrisma_ms = ferrisma_ms.min(start.elapsed().as_secs_f64() * 1000.0);
        }
        assert_eq!(ferrisma_out, pixels);
        println!("  decode png 0.18                 : {png_crate_ms:7.2} ms");
        println!(
            "  decode ferrisma-png             : {ferrisma_ms:7.2} ms  ({:.2}x vs png 0.18)",
            png_crate_ms / ferrisma_ms
        );
    }

    // 1. 2048x1536 photographic-texture RGB8 (smooth gradients + local detail).
    let (photo_w, photo_h) = (2048_u32, 1536_u32);
    let mut photo = vec![0_u8; (photo_w as usize) * (photo_h as usize) * 3];
    let mut state = 0x1234_5678_9abc_def0_u64;
    for y in 0..photo_h {
        for x in 0..photo_w {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            let noise = (state & 0x0f) as u32;
            let base = ((y * photo_w + x) * 3) as usize;
            photo[base] = (((x * 255) / photo_w + noise) & 0xff) as u8;
            photo[base + 1] = (((y * 255) / photo_h + (noise >> 1)) & 0xff) as u8;
            photo[base + 2] = ((((x + y) * 127) / (photo_w + photo_h) + noise) & 0xff) as u8;
        }
    }
    run_bench(
        "Photo-like 3.15 MP RGB8",
        photo_w,
        photo_h,
        ColorType::Truecolor,
        &photo,
    );

    // 2. 1920x1080 UI/screenshot RGBA8 (flat panels, sharp borders, alpha).
    let (ui_w, ui_h) = (1920_u32, 1080_u32);
    let mut ui = vec![0_u8; (ui_w as usize) * (ui_h as usize) * 4];
    for y in 0..ui_h {
        for x in 0..ui_w {
            let base = ((y * ui_w + x) * 4) as usize;
            let panel = ((x / 240) + (y / 180)) % 4;
            let border = x % 240 < 2 || y % 180 < 2;
            let (red, green, blue, alpha) = if border {
                (30, 41, 59, 255)
            } else {
                match panel {
                    0 => (248, 250, 252, 255),
                    1 => (226, 232, 240, 240),
                    2 => (59, 130, 246, 220),
                    _ => (15, 23, 42, 0),
                }
            };
            ui[base] = red;
            ui[base + 1] = green;
            ui[base + 2] = blue;
            ui[base + 3] = alpha;
        }
    }
    run_bench(
        "UI/Graphic 1080p RGBA8",
        ui_w,
        ui_h,
        ColorType::TruecolorAlpha,
        &ui,
    );
}
