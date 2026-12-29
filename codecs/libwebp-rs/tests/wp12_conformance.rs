//! WP12 pure-Rust end-to-end decoder conformance tests (replacing
//! `abi/tests/wp12_tools.rs`).
//!
//! Calls `ferrisma-libwebp` directly (no C ABI) and verifies:
//! - all 480 MD5 checksums of `upstream/libwebp-test-data/libwebp_tests.md5`
//!   across all 96 vectors and 5 output formats (`bmp`, `pam`, `pgm`, `ppm`,
//!   `tiff`), both with the built-in CPU query and with `disable_cpu_query()`
//!   (`-noasm`) — 960 verifications, matching `test_dwebp.sh`;
//! - all 33 lossless vectors (`lossless_vec_1_0..15`, `lossless_vec_2_0..15`,
//!   `lossless_color_transform.webp`) in all 5 formats (`ppm`, `pam`, `pgm`,
//!   `bmp`, `tiff`), both with and without `-noasm`, byte-for-byte against the
//!   pinned reference files (`grid.*`, `peak.*`, `lossless_color_transform.*`)
//!   — 330 comparisons, matching `test_lossless.sh`;
//! - `dwebp`'s option matrix (formats, `-nofancy`, `-nofilter`, `-mt`, `-flip`,
//!   `-crop`, `-resize`, `-dither`, `-alpha_dither`, `-incremental`, `-alpha`,
//!   all 13 pixel formats, `-external_memory 1/2`, `-noasm`) against the C
//!   oracle's `dwebp` and `probes/wp12/decode`;
//! - slow external memory (`is_external_memory = 2`) direct and incremental on
//!   all alpha vectors and their consistent-RIFF 3/4 cuts against the C oracle;
//! - header/container inspection (`webp_get_features` + `webp_demux`) on every
//!   vector and truncated copies (`12, 21, 34, len/2`) against the C oracle
//!   (replacing the `webpinfo` consumer test).

#[path = "support/conformance.rs"]
mod conformance;
#[path = "support/oracle.rs"]
mod oracle;
#[path = "wp12_support/mod.rs"]
mod wp12_support;
#[path = "wp8_support/mod.rs"]
mod wp8_support;

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::Path;
use std::process::Command;

use conformance::{
    CpuQueryGuard, md5_hex, write_16b_as_pgm, write_alpha_plane, write_bmp, write_pam, write_pgm,
    write_ppm, write_tiff, write_yuv,
};
use oracle::Oracle;
use webp::dec::buffer_dec::webp_init_dec_buffer_internal;
use webp::dec::idec_dec::{
    webp_i_append, webp_i_decode, webp_i_new_decoder, webp_i_new_rgb, webp_i_new_yuva,
    webp_i_update,
};
use webp::dec::vp8_dec::webp_get_decoder_version;
use webp::dec::webp_dec::{
    webp_decode, webp_decode_rgba_into, webp_get_features_internal, webp_get_info,
    webp_init_decoder_config_internal,
};
use webp::webp::decode::{
    WEBP_CSP_MODE, WebPBitstreamFeatures, WebPDecBuffer, WebPDecBufferPlanes, WebPDecoderConfig,
    WebPRGBABuffer, WebPYUVABuffer, webp_get_features, webp_init_decoder_config,
};
use webp::webp::format_constants::{
    ALPHA_HEADER_LEN, ALPHA_LOSSLESS_COMPRESSION, ALPHA_PREPROCESSED_LEVELS, ANIM_CHUNK_SIZE,
    ANMF_CHUNK_SIZE, CHUNK_HEADER_SIZE, MAX_CANVAS_SIZE, MAX_CHUNK_PAYLOAD, MAX_DURATION,
    MAX_IMAGE_AREA, MAX_LOOP_COUNT, MAX_POSITION_OFFSET, RIFF_HEADER_SIZE, VP8L_FRAME_HEADER_SIZE,
    VP8L_MAGIC_BYTE, VP8X_CHUNK_SIZE, mkfourcc,
};
use webp::webp::types::{PlaneOffset, PlaneStorage};
use wp12_support::{
    Geometry, Options, Rng, compare, consistent_cut, geometry_for, output_dimensions, vectors,
};

/// Decodes `data` into the colorspace that `dwebp -<fmt>` selects and returns
/// the serialized output file bytes.
fn decode_to_dwebp_format(data: &[u8], fmt: &str) -> Vec<u8> {
    let mut config = WebPDecoderConfig::default();
    assert!(webp_init_decoder_config(&mut config));
    webp_get_features(data, &mut config.input).expect("valid test vector features");
    let has_alpha = config.input.has_alpha != 0;
    config.output.colorspace = match fmt {
        "pam" => WEBP_CSP_MODE::MODE_RGBA,
        "ppm" => WEBP_CSP_MODE::MODE_RGB,
        "bmp" => {
            if has_alpha {
                WEBP_CSP_MODE::MODE_BGRA
            } else {
                WEBP_CSP_MODE::MODE_BGR
            }
        }
        "tiff" => {
            if has_alpha {
                WEBP_CSP_MODE::MODE_RGBA
            } else {
                WEBP_CSP_MODE::MODE_RGB
            }
        }
        "pgm" => {
            if has_alpha {
                WEBP_CSP_MODE::MODE_YUVA
            } else {
                WEBP_CSP_MODE::MODE_YUV
            }
        }
        other => panic!("unexpected format {other}"),
    };
    webp_decode(data, &mut config).expect("valid test vector decodes");
    match fmt {
        "pam" => write_pam(&config.output),
        "ppm" => write_ppm(&config.output),
        "bmp" => write_bmp(&config.output),
        "tiff" => write_tiff(&config.output),
        "pgm" => write_pgm(&config.output),
        other => panic!("unexpected format {other}"),
    }
}

#[test]
fn libwebp_tests_md5_match_in_all_five_formats() {
    let test_data = oracle::test_data();
    let manifest = std::fs::read_to_string(test_data.join("libwebp_tests.md5"))
        .expect("libwebp_tests.md5 is readable");
    let mut entries = Vec::new();
    for line in manifest.lines().filter(|l| !l.trim().is_empty()) {
        let mut parts = line.split_whitespace();
        let digest = parts.next().expect("md5 digest");
        let name = parts.next().expect("target name");
        let (vector, fmt) = name.rsplit_once('.').expect("vector.fmt");
        entries.push((digest.to_owned(), vector.to_owned(), fmt.to_owned()));
    }
    assert_eq!(entries.len(), 480, "expected 480 checksums");

    let mut distinct = BTreeSet::new();
    let mut verifications = 0usize;
    for noasm in [false, true] {
        let _guard = if noasm {
            CpuQueryGuard::disabled()
        } else {
            CpuQueryGuard::builtin()
        };
        let mut cache: Option<(String, Vec<u8>)> = None;
        for (expected_md5, vector, fmt) in &entries {
            let bytes = match &cache {
                Some((cached_name, cached_bytes)) if cached_name == vector => {
                    cached_bytes.as_slice()
                }
                _ => {
                    let loaded = std::fs::read(test_data.join(vector))
                        .unwrap_or_else(|e| panic!("cannot read {vector}: {e}"));
                    cache = Some((vector.clone(), loaded));
                    cache.as_ref().unwrap().1.as_slice()
                }
            };
            let output = decode_to_dwebp_format(bytes, fmt);
            let actual_md5 = md5_hex(&output);
            assert_eq!(
                actual_md5,
                *expected_md5,
                "{vector}.{fmt} ({}) md5 mismatch",
                if noasm { "-noasm" } else { "default" }
            );
            distinct.insert(format!("{vector}.{fmt}"));
            verifications += 1;
        }
    }
    assert_eq!(verifications, 960, "verifications");
    assert_eq!(distinct.len(), 480, "distinct checksums");
}

#[test]
fn lossless_vectors_match_reference_files_in_all_five_formats() {
    let test_data = oracle::test_data();
    let formats = ["ppm", "pam", "pgm", "bmp", "tiff"];
    let mut vectors: Vec<(String, &'static str)> = Vec::new();
    for i in 0..16 {
        vectors.push((format!("lossless_vec_1_{i}.webp"), "grid"));
    }
    for i in 0..16 {
        vectors.push((format!("lossless_vec_2_{i}.webp"), "peak"));
    }
    vectors.push((
        "lossless_color_transform.webp".to_owned(),
        "lossless_color_transform",
    ));
    assert_eq!(vectors.len(), 33);

    // Preload reference files once.
    let mut refs = std::collections::BTreeMap::new();
    for stem in ["grid", "peak", "lossless_color_transform"] {
        for fmt in formats {
            let key = format!("{stem}.{fmt}");
            let bytes = std::fs::read(test_data.join(&key)).expect("reference image readable");
            refs.insert(key, bytes);
        }
    }

    let mut comparisons = 0usize;
    for noasm in [false, true] {
        let _guard = if noasm {
            CpuQueryGuard::disabled()
        } else {
            CpuQueryGuard::builtin()
        };
        for (vector, stem) in &vectors {
            let data = std::fs::read(test_data.join(vector)).expect("lossless vector readable");
            for fmt in formats {
                let actual = decode_to_dwebp_format(&data, fmt);
                let expected = &refs[&format!("{stem}.{fmt}")];
                assert_eq!(
                    actual,
                    *expected,
                    "{vector} -> {stem}.{fmt} ({}) differs",
                    if noasm { "-noasm" } else { "default" }
                );
                comparisons += 1;
            }
        }
    }
    assert_eq!(comparisons, 330, "comparisons");
}

/// Output format for the `dwebp` option-matrix comparison.
#[derive(Clone, Copy)]
enum OutFmt {
    Pam,
    Ppm,
    Bmp,
    Tiff,
    RawYuv,
    Pgm,
    Alpha,
    Rgba4444,
    RgbA4444,
    Rgb565,
    Yuv,
    Yuva,
}

/// Runs `ferrisma-libwebp` with the exact options of one `dwebp` command,
/// returning `Some(output_bytes)` on success or `None` on decode error.
#[allow(clippy::too_many_arguments)]
fn rust_dwebp(
    path: &Path,
    fmt: OutFmt,
    nofancy: bool,
    nofilter: bool,
    mt: bool,
    flip: bool,
    crop: Option<(i32, i32, i32, i32)>,
    resize: Option<(i32, i32)>,
    dither: Option<i32>,
    alpha_dither: bool,
    incremental: bool,
    external_memory: u8,
    noasm: bool,
) -> Option<Vec<u8>> {
    let _guard = if noasm {
        CpuQueryGuard::disabled()
    } else {
        CpuQueryGuard::builtin()
    };
    let data = std::fs::read(path).ok()?;
    let mut config = WebPDecoderConfig::default();
    if !webp_init_decoder_config(&mut config) {
        return None;
    }
    webp_get_features(&data, &mut config.input).ok()?;
    let has_alpha = config.input.has_alpha != 0;
    config.options.no_fancy_upsampling = i32::from(nofancy);
    config.options.bypass_filtering = i32::from(nofilter);
    config.options.use_threads = i32::from(mt);
    config.options.flip = i32::from(flip);
    if let Some((l, t, w, h)) = crop {
        config.options.use_cropping = 1;
        config.options.crop_left = l;
        config.options.crop_top = t;
        config.options.crop_width = w;
        config.options.crop_height = h;
    }
    if let Some((w, h)) = resize {
        config.options.use_scaling = 1;
        config.options.scaled_width = w;
        config.options.scaled_height = h;
    }
    if let Some(d) = dither {
        config.options.dithering_strength = d;
    }
    if alpha_dither {
        config.options.alpha_dithering_strength = 100;
    }
    config.output.colorspace = match fmt {
        OutFmt::Pam => WEBP_CSP_MODE::MODE_RGBA,
        OutFmt::Ppm => WEBP_CSP_MODE::MODE_RGB,
        OutFmt::Bmp => {
            if has_alpha {
                WEBP_CSP_MODE::MODE_BGRA
            } else {
                WEBP_CSP_MODE::MODE_BGR
            }
        }
        OutFmt::Tiff => {
            if has_alpha {
                WEBP_CSP_MODE::MODE_RGBA
            } else {
                WEBP_CSP_MODE::MODE_RGB
            }
        }
        OutFmt::RawYuv | OutFmt::Pgm => {
            if has_alpha {
                WEBP_CSP_MODE::MODE_YUVA
            } else {
                WEBP_CSP_MODE::MODE_YUV
            }
        }
        OutFmt::Alpha | OutFmt::Yuva => WEBP_CSP_MODE::MODE_YUVA,
        OutFmt::Rgba4444 => WEBP_CSP_MODE::MODE_RGBA_4444,
        OutFmt::RgbA4444 => WEBP_CSP_MODE::MODE_rgbA_4444,
        OutFmt::Rgb565 => WEBP_CSP_MODE::MODE_RGB_565,
        OutFmt::Yuv => WEBP_CSP_MODE::MODE_YUV,
    };

    let mut ext_buf = Vec::new();
    if external_memory > 0 {
        let mut w = config.input.width;
        let mut h = config.input.height;
        if config.options.use_cropping != 0 {
            w = config.options.crop_width;
            h = config.options.crop_height;
        }
        if config.options.use_scaling != 0 {
            w = config.options.scaled_width;
            h = config.options.scaled_height;
        }
        let w = usize::try_from(w.max(1)).ok()?;
        let h = usize::try_from(h.max(1)).ok()?;
        config.output.slow_memory = external_memory >= 2;
        match fmt {
            OutFmt::Rgba4444 | OutFmt::RgbA4444 | OutFmt::Rgb565 => {
                // Match `examples/dwebp.c` AllocateExternalBuffer: 7-byte row pad.
                let stride = w * 2 + 7;
                let total = stride * h;
                ext_buf.resize(total, 0);
                config.output.u = WebPDecBufferPlanes::RGBA(WebPRGBABuffer {
                    rgba: PlaneOffset {
                        region: 0,
                        offset: 0,
                    },
                    stride: stride as i32,
                    size: total,
                });
                config.output.storage = PlaneStorage::External(vec![ext_buf.as_mut_slice()]);
            }
            OutFmt::Yuv | OutFmt::Yuva => {
                // Match `examples/dwebp.c` AllocateExternalBuffer: +3 on Y/A, +13 on UV,
                // and `(uint64_t)uv_stride * (height + 1) / 2` for each UV plane size.
                let y_stride = w + 3;
                let uv_w = w.div_ceil(2);
                let uv_stride = uv_w + 13;
                let y_size = y_stride * h;
                let uv_size = uv_stride * (h + 1) / 2;
                let with_a = matches!(fmt, OutFmt::Yuva);
                let a_size = if with_a { y_size } else { 0 };
                let total = y_size + a_size + 2 * uv_size;
                ext_buf.resize(total, 0);
                let u_off = y_size + a_size;
                let v_off = u_off + uv_size;
                config.output.u = WebPDecBufferPlanes::YUVA(WebPYUVABuffer {
                    y: PlaneOffset {
                        region: 0,
                        offset: 0,
                    },
                    u: PlaneOffset {
                        region: 0,
                        offset: u_off,
                    },
                    v: PlaneOffset {
                        region: 0,
                        offset: v_off,
                    },
                    a: if with_a {
                        Some(PlaneOffset {
                            region: 0,
                            offset: y_size,
                        })
                    } else {
                        None
                    },
                    y_stride: y_stride as i32,
                    u_stride: uv_stride as i32,
                    v_stride: uv_stride as i32,
                    a_stride: if with_a { y_stride as i32 } else { 0 },
                    y_size,
                    u_size: uv_size,
                    v_size: uv_size,
                    a_size,
                });
                config.output.storage = PlaneStorage::External(vec![ext_buf.as_mut_slice()]);
            }
            _ => {}
        }
    }

    let status = if incremental {
        let mut idec = webp_i_decode(&data, Some(&mut config))?;
        webp_i_update(&mut idec, &data)
    } else {
        webp_decode(&data, &mut config)
    };
    if status.is_err() {
        return None;
    }

    let out = match fmt {
        OutFmt::Pam => write_pam(&config.output),
        OutFmt::Ppm => write_ppm(&config.output),
        OutFmt::Bmp => write_bmp(&config.output),
        OutFmt::Tiff => write_tiff(&config.output),
        OutFmt::RawYuv => write_yuv(&config.output),
        OutFmt::Pgm | OutFmt::Yuv | OutFmt::Yuva => write_pgm(&config.output),
        OutFmt::Alpha => {
            if let WebPDecBufferPlanes::YUVA(y) = config.output.u
                && y.a.is_none()
            {
                return None;
            }
            write_alpha_plane(&config.output)
        }
        OutFmt::Rgba4444 | OutFmt::RgbA4444 | OutFmt::Rgb565 => write_16b_as_pgm(&config.output),
    };
    Some(out)
}

#[test]
fn dwebp_option_matrix_matches_the_oracle() {
    let test = "dwebp_option_matrix_matches_the_oracle";
    let Some(oracle) = Oracle::locate(test) else {
        return;
    };
    let c_tool = oracle.tool("dwebp");
    let dir = oracle
        .directory()
        .join("wp12-conformance")
        .join(format!("dwebp-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let c_out = dir.join("c.out");

    enum CaseKind {
        DwebpFile {
            args: &'static [&'static str],
            fmt: OutFmt,
            nofancy: bool,
            nofilter: bool,
            mt: bool,
            flip: bool,
            crop: Option<(i32, i32, i32, i32)>,
            resize: Option<(i32, i32)>,
            dither: Option<i32>,
            alpha_dither: bool,
            incremental: bool,
            external_memory: u8,
            noasm: bool,
        },
        /// 4-byte RGB pixel formats where `dwebp` defaults to PNG (optional
        /// `libpng` dependency): compare decoded planes directly against the C
        /// oracle's `probes/wp12/decode` with the exact same options and memory
        /// mode, preserving all 22 original option sets and their rotation.
        ProbePlane {
            mode: u32,
            nofancy: bool,
            incremental: bool,
            external_memory: u8,
            noasm: bool,
        },
    }
    const CASES: &[CaseKind] = &[
        // 0: -pam
        CaseKind::DwebpFile {
            args: &["-pam"],
            fmt: OutFmt::Pam,
            nofancy: false,
            nofilter: false,
            mt: false,
            flip: false,
            crop: None,
            resize: None,
            dither: None,
            alpha_dither: false,
            incremental: false,
            external_memory: 0,
            noasm: false,
        },
        // 1: -ppm -nofancy
        CaseKind::DwebpFile {
            args: &["-ppm", "-nofancy"],
            fmt: OutFmt::Ppm,
            nofancy: true,
            nofilter: false,
            mt: false,
            flip: false,
            crop: None,
            resize: None,
            dither: None,
            alpha_dither: false,
            incremental: false,
            external_memory: 0,
            noasm: false,
        },
        // 2: -bmp -nofilter
        CaseKind::DwebpFile {
            args: &["-bmp", "-nofilter"],
            fmt: OutFmt::Bmp,
            nofancy: false,
            nofilter: true,
            mt: false,
            flip: false,
            crop: None,
            resize: None,
            dither: None,
            alpha_dither: false,
            incremental: false,
            external_memory: 0,
            noasm: false,
        },
        // 3: -tiff -mt
        CaseKind::DwebpFile {
            args: &["-tiff", "-mt"],
            fmt: OutFmt::Tiff,
            nofancy: false,
            nofilter: false,
            mt: true,
            flip: false,
            crop: None,
            resize: None,
            dither: None,
            alpha_dither: false,
            incremental: false,
            external_memory: 0,
            noasm: false,
        },
        // 4: -pam -flip -mt
        CaseKind::DwebpFile {
            args: &["-pam", "-flip", "-mt"],
            fmt: OutFmt::Pam,
            nofancy: false,
            nofilter: false,
            mt: true,
            flip: true,
            crop: None,
            resize: None,
            dither: None,
            alpha_dither: false,
            incremental: false,
            external_memory: 0,
            noasm: false,
        },
        // 5: -pam -crop 3 5 40 31
        CaseKind::DwebpFile {
            args: &["-pam", "-crop", "3", "5", "40", "31"],
            fmt: OutFmt::Pam,
            nofancy: false,
            nofilter: false,
            mt: false,
            flip: false,
            crop: Some((3, 5, 40, 31)),
            resize: None,
            dither: None,
            alpha_dither: false,
            incremental: false,
            external_memory: 0,
            noasm: false,
        },
        // 6: -yuv -crop 4 6 33 17 -flip
        CaseKind::DwebpFile {
            args: &["-yuv", "-crop", "4", "6", "33", "17", "-flip"],
            fmt: OutFmt::RawYuv,
            nofancy: false,
            nofilter: false,
            mt: false,
            flip: true,
            crop: Some((4, 6, 33, 17)),
            resize: None,
            dither: None,
            alpha_dither: false,
            incremental: false,
            external_memory: 0,
            noasm: false,
        },
        // 7: -pam -resize 37 0
        CaseKind::DwebpFile {
            args: &["-pam", "-resize", "37", "0"],
            fmt: OutFmt::Pam,
            nofancy: false,
            nofilter: false,
            mt: false,
            flip: false,
            crop: None,
            resize: Some((37, 0)),
            dither: None,
            alpha_dither: false,
            incremental: false,
            external_memory: 0,
            noasm: false,
        },
        // 8: -ppm -crop 1 1 60 60 -resize 20 23 -mt
        CaseKind::DwebpFile {
            args: &[
                "-ppm", "-crop", "1", "1", "60", "60", "-resize", "20", "23", "-mt",
            ],
            fmt: OutFmt::Ppm,
            nofancy: false,
            nofilter: false,
            mt: true,
            flip: false,
            crop: Some((1, 1, 60, 60)),
            resize: Some((20, 23)),
            dither: None,
            alpha_dither: false,
            incremental: false,
            external_memory: 0,
            noasm: false,
        },
        // 9: -pam -dither 50 -alpha_dither
        CaseKind::DwebpFile {
            args: &["-pam", "-dither", "50", "-alpha_dither"],
            fmt: OutFmt::Pam,
            nofancy: false,
            nofilter: false,
            mt: false,
            flip: false,
            crop: None,
            resize: None,
            dither: Some(50),
            alpha_dither: true,
            incremental: false,
            external_memory: 0,
            noasm: false,
        },
        // 10: -pam -incremental
        CaseKind::DwebpFile {
            args: &["-pam", "-incremental"],
            fmt: OutFmt::Pam,
            nofancy: false,
            nofilter: false,
            mt: false,
            flip: false,
            crop: None,
            resize: None,
            dither: None,
            alpha_dither: false,
            incremental: true,
            external_memory: 0,
            noasm: false,
        },
        // 11: -yuv -incremental -mt -flip
        CaseKind::DwebpFile {
            args: &["-yuv", "-incremental", "-mt", "-flip"],
            fmt: OutFmt::RawYuv,
            nofancy: false,
            nofilter: false,
            mt: true,
            flip: true,
            crop: None,
            resize: None,
            dither: None,
            alpha_dither: false,
            incremental: true,
            external_memory: 0,
            noasm: false,
        },
        // 12: -pgm -incremental -crop 8 8 48 48
        CaseKind::DwebpFile {
            args: &["-pgm", "-incremental", "-crop", "8", "8", "48", "48"],
            fmt: OutFmt::Pgm,
            nofancy: false,
            nofilter: false,
            mt: false,
            flip: false,
            crop: Some((8, 8, 48, 48)),
            resize: None,
            dither: None,
            alpha_dither: false,
            incremental: true,
            external_memory: 0,
            noasm: false,
        },
        // 13: -alpha
        CaseKind::DwebpFile {
            args: &["-alpha"],
            fmt: OutFmt::Alpha,
            nofancy: false,
            nofilter: false,
            mt: false,
            flip: false,
            crop: None,
            resize: None,
            dither: None,
            alpha_dither: false,
            incremental: false,
            external_memory: 0,
            noasm: false,
        },
        // 14: -pixel_format rgbA -external_memory 1
        CaseKind::ProbePlane {
            mode: WEBP_CSP_MODE::MODE_rgbA.0,
            nofancy: false,
            incremental: false,
            external_memory: 1,
            noasm: false,
        },
        // 15: -pixel_format Argb -external_memory 2 -incremental
        CaseKind::ProbePlane {
            mode: WEBP_CSP_MODE::MODE_Argb.0,
            nofancy: false,
            incremental: true,
            external_memory: 2,
            noasm: false,
        },
        // 16: -pixel_format RGBA_4444 -external_memory 1 -flip
        CaseKind::DwebpFile {
            args: &[
                "-pixel_format",
                "RGBA_4444",
                "-external_memory",
                "1",
                "-flip",
            ],
            fmt: OutFmt::Rgba4444,
            nofancy: false,
            nofilter: false,
            mt: false,
            flip: true,
            crop: None,
            resize: None,
            dither: None,
            alpha_dither: false,
            incremental: false,
            external_memory: 1,
            noasm: false,
        },
        // 17: -pixel_format rgbA_4444 -mt
        CaseKind::DwebpFile {
            args: &["-pixel_format", "rgbA_4444", "-mt"],
            fmt: OutFmt::RgbA4444,
            nofancy: false,
            nofilter: false,
            mt: true,
            flip: false,
            crop: None,
            resize: None,
            dither: None,
            alpha_dither: false,
            incremental: false,
            external_memory: 0,
            noasm: false,
        },
        // 18: -pixel_format RGB_565 -incremental -external_memory 1
        CaseKind::DwebpFile {
            args: &[
                "-pixel_format",
                "RGB_565",
                "-incremental",
                "-external_memory",
                "1",
            ],
            fmt: OutFmt::Rgb565,
            nofancy: false,
            nofilter: false,
            mt: false,
            flip: false,
            crop: None,
            resize: None,
            dither: None,
            alpha_dither: false,
            incremental: true,
            external_memory: 1,
            noasm: false,
        },
        // 19: -pixel_format YUVA -external_memory 1
        CaseKind::DwebpFile {
            args: &["-pixel_format", "YUVA", "-external_memory", "1"],
            fmt: OutFmt::Yuva,
            nofancy: false,
            nofilter: false,
            mt: false,
            flip: false,
            crop: None,
            resize: None,
            dither: None,
            alpha_dither: false,
            incremental: false,
            external_memory: 1,
            noasm: false,
        },
        // 20: -pixel_format YUV -external_memory 2 -incremental
        CaseKind::DwebpFile {
            args: &[
                "-pixel_format",
                "YUV",
                "-external_memory",
                "2",
                "-incremental",
            ],
            fmt: OutFmt::Yuv,
            nofancy: false,
            nofilter: false,
            mt: false,
            flip: false,
            crop: None,
            resize: None,
            dither: None,
            alpha_dither: false,
            incremental: true,
            external_memory: 2,
            noasm: false,
        },
        // 21: -pixel_format BGRA -noasm -nofancy
        CaseKind::ProbePlane {
            mode: WEBP_CSP_MODE::MODE_BGRA.0,
            nofancy: true,
            incremental: false,
            external_memory: 0,
            noasm: true,
        },
    ];
    assert_eq!(CASES.len(), 22);

    let mut runs = 0usize;
    let mut probe_cmds = Vec::new();
    let mut probe_expected = String::new();
    let mut noasm_cmds = vec!["noasm 1\n".to_owned()];
    let mut noasm_expected = String::from("> noasm 1\n");
    for (index, path) in oracle::test_vectors().iter().enumerate() {
        let name = path.file_name().unwrap().to_str().unwrap();
        if name == "bryce.webp" || name == "lossless_big_random_alpha.webp" {
            continue;
        }
        for set in 0..3 {
            match &CASES[(index * 3 + set) % CASES.len()] {
                CaseKind::DwebpFile {
                    args,
                    fmt,
                    nofancy,
                    nofilter,
                    mt,
                    flip,
                    crop,
                    resize,
                    dither,
                    alpha_dither,
                    incremental,
                    external_memory,
                    noasm,
                } => {
                    let _ = std::fs::remove_file(&c_out);
                    let output = Command::new(&c_tool)
                        .arg(path)
                        .args(*args)
                        .args(["-o", c_out.to_str().unwrap()])
                        .output()
                        .expect("dwebp runs");
                    let c_bytes = if output.status.success() {
                        Some(std::fs::read(&c_out).unwrap())
                    } else {
                        None
                    };
                    let rust_bytes = rust_dwebp(
                        path,
                        *fmt,
                        *nofancy,
                        *nofilter,
                        *mt,
                        *flip,
                        *crop,
                        *resize,
                        *dither,
                        *alpha_dither,
                        *incremental,
                        *external_memory,
                        *noasm,
                    );
                    assert_eq!(
                        rust_bytes.is_some(),
                        c_bytes.is_some(),
                        "{test}: {} {:?} status mismatch",
                        name,
                        args
                    );
                    assert_eq!(
                        rust_bytes, c_bytes,
                        "{test}: {} {:?} output differs",
                        name, args
                    );
                }
                CaseKind::ProbePlane {
                    mode,
                    nofancy,
                    incremental,
                    external_memory,
                    noasm,
                } => {
                    let _guard = if *noasm {
                        CpuQueryGuard::disabled()
                    } else {
                        CpuQueryGuard::builtin()
                    };
                    let data = std::fs::read(path).unwrap();
                    let mut opts = Options::default();
                    opts.0[Options::NOFANCY] = i32::from(*nofancy);
                    let opts_token = opts.token();
                    let geometry = if *external_memory > 0 {
                        let mut f = webp::webp::decode::WebPBitstreamFeatures::default();
                        let (w, h) = if webp_get_features(&data, &mut f).is_ok() {
                            (f.width.max(1), f.height.max(1))
                        } else {
                            (1, 1)
                        };
                        // Match `examples/dwebp.c` AllocateExternalBuffer: bpp * w + 7.
                        let bpp = wp12_support::MODE_BPP[*mode as usize] as i32;
                        let stride = bpp * w + 7;
                        let g = Geometry(vec![(stride, stride as usize * h as usize)], false);
                        if *external_memory >= 2 { g.slow() } else { g }
                    } else {
                        Geometry::default()
                    };
                    let g_token = geometry.token();
                    let (target_cmds, target_expected) = if *noasm {
                        (&mut noasm_cmds, &mut noasm_expected)
                    } else {
                        (&mut probe_cmds, &mut probe_expected)
                    };
                    if *incremental {
                        // Match `DecodeWebPIncremental`: WebPIDecode(data, size, &config)
                        // followed by a single WebPIUpdate(idec, data, size).
                        let chunk = data.len().max(1);
                        let line = format!(
                            "incr {} -1 {chunk} 0 fconfig {mode} {opts_token} {g_token}\n",
                            path.display()
                        );
                        write!(target_expected, "> {line}").unwrap();
                        wp12_support::incremental(
                            target_expected,
                            &data,
                            chunk,
                            0,
                            "fconfig",
                            *mode,
                            opts,
                            &geometry,
                        );
                        target_cmds.push(line);
                    } else {
                        let line = format!(
                            "decode {} -1 {mode} {opts_token} {g_token}\n",
                            path.display()
                        );
                        write!(target_expected, "> {line}").unwrap();
                        wp12_support::decode(target_expected, &data, *mode, opts, &geometry);
                        target_cmds.push(line);
                    }
                }
            }
            runs += 1;
        }
    }
    if !probe_cmds.is_empty() {
        let input: String = probe_cmds.concat();
        let output = oracle
            .probe("wp12", "decode")
            .run::<&str>(&[], input.as_bytes());
        output.success();
        compare(test, &output.stdout, &probe_expected);
    }
    if noasm_cmds.len() > 1 {
        // Run `-noasm` commands in a fresh C probe process whose first line
        // sets `VP8GetCPUInfo = NULL` before any DSP init table is populated.
        let input: String = noasm_cmds.concat();
        let output = oracle
            .probe("wp12", "decode")
            .run::<&str>(&[], input.as_bytes());
        output.success();
        compare(test, &output.stdout, &noasm_expected);
    }
    let _ = std::fs::remove_dir_all(&dir);
    assert!(runs > 300);
}

#[test]
fn dwebp_slow_memory_matches_the_oracle() {
    let test = "dwebp_slow_memory_matches_the_oracle";
    let Some(oracle) = Oracle::locate(test) else {
        return;
    };
    let _guard = CpuQueryGuard::builtin();
    let mut commands = Vec::new();
    let mut expected = String::new();
    let mut runs = 0usize;
    let none = Options::default();
    let none_token = none.token();
    for path in oracle::test_vectors() {
        let name = path.file_name().unwrap().to_str().unwrap();
        if name == "bryce.webp" || name == "lossless_big_random_alpha.webp" {
            continue;
        }
        let data = std::fs::read(&path).unwrap();
        let mut f = webp::webp::decode::WebPBitstreamFeatures::default();
        if webp_get_features(&data, &mut f).is_err() || f.has_alpha == 0 {
            continue;
        }
        let cut_path = consistent_cut(&path, 3, 4);
        let cut_bytes = std::fs::read(&cut_path).unwrap();
        // rgbA (7), bgrA (8), Argb (9), rgbA_4444 (10), RGBA (1) with dwebp's
        // 7-byte per-row padding and exact DecodeWebPIncremental update sequence.
        for mode in [7u32, 8, 9, 10, 1] {
            let bpp = wp12_support::MODE_BPP[mode as usize] as i32;
            let stride = bpp * f.width + 7;
            let geometry = Geometry(vec![(stride, stride as usize * f.height as usize)], true);
            let g_token = geometry.token();
            for (input_path, input_bytes) in [
                (path.as_path(), data.as_slice()),
                (cut_path.as_path(), cut_bytes.as_slice()),
            ] {
                let dec_line = format!(
                    "decode {} -1 {mode} {none_token} {g_token}\n",
                    input_path.display()
                );
                write!(expected, "> {dec_line}").unwrap();
                wp12_support::decode(&mut expected, input_bytes, mode, none, &geometry);
                commands.push(dec_line);
                runs += 1;

                let chunk = input_bytes.len().max(1);
                let inc_line = format!(
                    "incr {} -1 {chunk} 0 fconfig {mode} {none_token} {g_token}\n",
                    input_path.display()
                );
                write!(expected, "> {inc_line}").unwrap();
                wp12_support::incremental(
                    &mut expected,
                    input_bytes,
                    chunk,
                    0,
                    "fconfig",
                    mode,
                    none,
                    &geometry,
                );
                commands.push(inc_line);
                runs += 1;
            }
        }
    }
    let input: String = commands.concat();
    let output = oracle
        .probe("wp12", "decode")
        .run::<&str>(&[], input.as_bytes());
    output.success();
    compare(test, &output.stdout, &expected);
    assert!(runs >= 200, "{runs} runs");
}

/// Pure-Rust reimplementation of `examples/webpinfo.c` built on
/// `ferrisma-libwebp`'s `webp_get_features` and `webp_get_decoder_version`.
/// Returns `(exit_code, stdout, stderr, image_chunks_inspected, saw_lossy_alpha_split)`
/// so all five reporting modes (`[]`, `-diag`, `-summary`, `-bitstream_info`,
/// `-quiet`) are compared verbatim against the C `webpinfo` oracle.
#[allow(clippy::too_many_lines)]
fn rust_webpinfo(
    file_str: &str,
    data: &[u8],
    options: &[&str],
) -> (i32, String, String, usize, bool) {
    const CHUNK_VP8: usize = 0;
    const CHUNK_VP8L: usize = 1;
    const CHUNK_VP8X: usize = 2;
    const CHUNK_ALPHA: usize = 3;
    const CHUNK_ANIM: usize = 4;
    const CHUNK_ANMF: usize = 5;
    const CHUNK_ICCP: usize = 6;
    const CHUNK_EXIF: usize = 7;
    const CHUNK_XMP: usize = 8;
    const CHUNK_UNKNOWN: usize = 9;
    const FORMATS: [&str; 3] = ["Unknown", "Lossy", "Lossless"];
    const LOSSLESS_TRANSFORMS: [&str; 4] = [
        "Predictor",
        "Cross Color",
        "Subtract Green",
        "Color Indexing",
    ];
    const ALPHA_FILTERS: [&str; 4] = ["None", "Horizontal", "Vertical", "Gradient"];
    const ICCP_FLAG: u8 = 0x20;
    const ALPHA_FLAG: u8 = 0x10;
    const EXIF_FLAG: u8 = 0x08;
    const XMP_FLAG: u8 = 0x04;
    const ANIMATION_FLAG: u8 = 0x02;

    let tags: [u32; 9] = [
        mkfourcc(b'V', b'P', b'8', b' '),
        mkfourcc(b'V', b'P', b'8', b'L'),
        mkfourcc(b'V', b'P', b'8', b'X'),
        mkfourcc(b'A', b'L', b'P', b'H'),
        mkfourcc(b'A', b'N', b'I', b'M'),
        mkfourcc(b'A', b'N', b'M', b'F'),
        mkfourcc(b'I', b'C', b'C', b'P'),
        mkfourcc(b'E', b'X', b'I', b'F'),
        mkfourcc(b'X', b'M', b'P', b' '),
    ];

    let quiet = options.contains(&"-quiet");
    let show_diag = options.contains(&"-diag");
    let show_summary = options.contains(&"-summary");
    let parse_bitstream = options.contains(&"-bitstream_info");

    let mut out = String::new();
    let mut err = String::new();
    let mut num_warnings = 0i32;
    let mut chunk_checks = 0usize;
    let mut saw_lossy_alpha1_split = false;

    let log_error = |err: &mut String, msg: &str| {
        if show_diag {
            writeln!(err, "Error: {msg}").unwrap();
        }
    };
    let log_warn = |err: &mut String, warnings: &mut i32, msg: &str| {
        if show_diag {
            writeln!(err, "Warning: {msg}").unwrap();
        }
        *warnings += 1;
    };

    let le16 = |b: &[u8]| i32::from(u16::from_le_bytes([b[0], b[1]]));
    let le24 = |b: &[u8]| i32::from(b[0]) | (i32::from(b[1]) << 8) | (i32::from(b[2]) << 16);
    let le32 = |b: &[u8]| u32::from_le_bytes([b[0], b[1], b[2], b[3]]);

    fn get_bits(data: &[u8], nb: usize, bit_pos: &mut u64) -> Option<i32> {
        let mut val = 0i32;
        for _ in 0..nb {
            let p = *bit_pos;
            *bit_pos += 1;
            let byte_idx = (p >> 3) as usize;
            if byte_idx >= data.len() {
                return None;
            }
            let bit = i32::from((data[byte_idx] & (128u8 >> (p & 7))) != 0);
            val = (val << 1) | bit;
        }
        Some(val)
    }

    fn get_signed_bits(data: &[u8], nb: usize, bit_pos: &mut u64) -> Option<i32> {
        let mut val = get_bits(data, nb, bit_pos)?;
        let sign = get_bits(data, 1, bit_pos)?;
        if sign != 0 {
            val = -val;
        }
        Some(val)
    }

    fn ll_get_bits(data: &[u8], nb: usize, bit_pos: &mut u64) -> Option<i32> {
        let mut val = 0i32;
        for i in 0..nb {
            let p = *bit_pos;
            *bit_pos += 1;
            let byte_idx = (p >> 3) as usize;
            if byte_idx >= data.len() {
                return None;
            }
            let bit = i32::from((data[byte_idx] & (1u8 << (p & 7))) != 0);
            val |= bit << i;
        }
        Some(val)
    }

    if !quiet {
        writeln!(out, "File: {file_str}").unwrap();
    }

    let mut canvas_width = 0i32;
    let mut canvas_height = 0i32;
    let mut num_frames = 0i32;
    let mut chunk_counts = [0i32; 9];
    let mut anmf_subchunk_counts = [0i32; 3];
    let mut feature_flags = 0u8;
    let mut has_alpha = 0i32;
    let mut frame_width = 0i32;
    let mut frame_height = 0i32;
    let mut anim_frame_data_size = 0usize;
    let mut is_processing_anim_frame = false;
    let mut seen_alpha_subchunk = false;
    let mut seen_image_subchunk = false;

    let mut ok = true;
    let mut start = 0usize;
    let mut end = data.len();

    // ParseRIFFHeader
    let min_size = (RIFF_HEADER_SIZE + CHUNK_HEADER_SIZE) as usize;
    if end - start < min_size {
        log_error(
            &mut err,
            "Truncated data detected when parsing RIFF header.",
        );
        ok = false;
    } else if &data[0..4] != b"RIFF" || &data[8..12] != b"WEBP" {
        log_error(&mut err, "Corrupted RIFF header.");
        ok = false;
    } else {
        let raw_riff = le32(&data[4..8]);
        if raw_riff < CHUNK_HEADER_SIZE as u32 {
            log_error(&mut err, "RIFF size is too small.");
            ok = false;
        } else if raw_riff > MAX_CHUNK_PAYLOAD {
            log_error(&mut err, "RIFF size is over limit.");
            ok = false;
        } else {
            let riff_size = (raw_riff as usize) + (CHUNK_HEADER_SIZE as usize);
            if !quiet {
                writeln!(out, "RIFF HEADER:\n  File size: {:6}", riff_size as i32).unwrap();
            }
            if riff_size < end {
                log_warn(
                    &mut err,
                    &mut num_warnings,
                    "RIFF size is smaller than the file size.",
                );
                end = riff_size;
            } else if riff_size > end {
                log_error(
                    &mut err,
                    "Truncated data detected when parsing RIFF payload.",
                );
                ok = false;
            }
            start = RIFF_HEADER_SIZE as usize;
        }
    }

    // Loop through chunks.
    while ok && start < end {
        if end - start < CHUNK_HEADER_SIZE as usize {
            log_error(
                &mut err,
                "Truncated data detected when parsing chunk header.",
            );
            ok = false;
            break;
        }
        let chunk_offset = start;
        let fourcc = le32(&data[start..start + 4]);
        let payload_size = le32(&data[start + 4..start + 8]);
        start += CHUNK_HEADER_SIZE as usize;
        let payload_size_padded = u64::from(payload_size) + u64::from(payload_size & 1);
        if payload_size > MAX_CHUNK_PAYLOAD {
            log_error(&mut err, "Size of chunk payload is over limit.");
            ok = false;
            break;
        }
        if payload_size_padded > (end - start) as u64 {
            log_error(
                &mut err,
                "Truncated data detected when parsing chunk payload.",
            );
            ok = false;
            break;
        }
        let chunk_size = (CHUNK_HEADER_SIZE as usize) + (payload_size_padded as usize);
        let id = tags
            .iter()
            .position(|&t| t == fourcc)
            .unwrap_or(CHUNK_UNKNOWN);
        let payload_start = start;
        if id == CHUNK_ANMF {
            if u64::from(payload_size) != payload_size_padded {
                log_error(&mut err, "ANMF chunk size should always be even.");
                ok = false;
                break;
            }
            start = (start + ANMF_CHUNK_SIZE as usize).min(end);
        } else {
            start += payload_size_padded as usize;
        }

        if id == CHUNK_UNKNOWN {
            let msg = format!(
                "Unknown chunk at offset {:6}, length {:6}",
                chunk_offset as i32, chunk_size as i32
            );
            log_warn(&mut err, &mut num_warnings, &msg);
        } else if !quiet {
            let b = fourcc.to_le_bytes();
            writeln!(
                out,
                "Chunk {}{}{}{} at offset {:6}, length {:6}",
                b[0] as char,
                b[1] as char,
                b[2] as char,
                b[3] as char,
                chunk_offset as i32,
                chunk_size as i32
            )
            .unwrap();
        }

        let payload = &data[payload_start..chunk_offset + chunk_size];
        match id {
            CHUNK_VP8 | CHUNK_VP8L => {
                let mut features = WebPBitstreamFeatures::default();
                let chunk_slice = &data[chunk_offset..chunk_offset + chunk_size];
                let res = webp_get_features(chunk_slice, &mut features);
                chunk_checks += 1;
                if res.is_err() {
                    log_error(&mut err, "VP8/VP8L bitstream error.");
                    ok = false;
                } else {
                    if Path::new(file_str)
                        .file_name()
                        .is_some_and(|n| n == "lossy_alpha1.webp")
                    {
                        let mut whole = WebPBitstreamFeatures::default();
                        webp_get_features(data, &mut whole).unwrap();
                        assert_eq!(whole.has_alpha, 1);
                        assert_eq!(features.has_alpha, 0);
                        saw_lossy_alpha1_split = true;
                    }
                    if !quiet {
                        writeln!(
                            out,
                            "  Width: {}\n  Height: {}\n  Alpha: {}\n  Animation: {}\n  Format: {} ({})",
                            features.width,
                            features.height,
                            features.has_alpha,
                            features.has_animation,
                            FORMATS[features.format as usize],
                            features.format
                        )
                        .unwrap();
                    }
                    if is_processing_anim_frame {
                        anmf_subchunk_counts[usize::from(id != CHUNK_VP8)] += 1;
                        if id == CHUNK_VP8L && seen_alpha_subchunk {
                            log_error(
                                &mut err,
                                "Both VP8L and ALPH sub-chunks are present in an ANMF chunk.",
                            );
                            ok = false;
                        } else if frame_width != features.width || frame_height != features.height {
                            log_error(
                                &mut err,
                                "Frame size in VP8/VP8L sub-chunk differs from ANMF header.",
                            );
                            ok = false;
                        } else if seen_image_subchunk {
                            log_error(
                                &mut err,
                                "Consecutive VP8/VP8L sub-chunks in an ANMF chunk.",
                            );
                            ok = false;
                        } else {
                            seen_image_subchunk = true;
                        }
                    } else if chunk_counts[CHUNK_VP8] != 0 || chunk_counts[CHUNK_VP8L] != 0 {
                        log_error(&mut err, "Multiple VP8/VP8L chunks detected.");
                        ok = false;
                    } else {
                        if id == CHUNK_VP8L && chunk_counts[CHUNK_ALPHA] != 0 {
                            log_warn(
                                &mut err,
                                &mut num_warnings,
                                "Both VP8L and ALPH chunks are detected.",
                            );
                        }
                        if chunk_counts[CHUNK_ANIM] != 0 || chunk_counts[CHUNK_ANMF] != 0 {
                            log_error(
                                &mut err,
                                "VP8/VP8L chunk and ANIM/ANMF chunk are both detected.",
                            );
                            ok = false;
                        } else if chunk_counts[CHUNK_VP8X] != 0 {
                            if canvas_width != features.width || canvas_height != features.height {
                                log_error(
                                    &mut err,
                                    "Image size in VP8/VP8L chunk differs from VP8X chunk.",
                                );
                                ok = false;
                            }
                        } else {
                            canvas_width = features.width;
                            canvas_height = features.height;
                            if canvas_width < 1
                                || canvas_height < 1
                                || canvas_width > MAX_CANVAS_SIZE
                                || canvas_height > MAX_CANVAS_SIZE
                                || (canvas_width as u64) * (canvas_height as u64) > MAX_IMAGE_AREA
                            {
                                log_warn(
                                    &mut err,
                                    &mut num_warnings,
                                    "Invalid parameters in VP8/VP8L chunk.",
                                );
                            }
                        }
                        if ok {
                            chunk_counts[id] += 1;
                        }
                    }
                    if ok {
                        num_frames += 1;
                        has_alpha |= features.has_alpha;
                        if parse_bitstream {
                            if id == CHUNK_VP8 {
                                // ParseLossyHeader
                                writeln!(out, "  Parsing lossy bitstream...").unwrap();
                                let bits = u32::from(payload[0])
                                    | (u32::from(payload[1]) << 8)
                                    | (u32::from(payload[2]) << 16);
                                let key_frame = (bits & 1) == 0;
                                let profile = (bits >> 1) & 7;
                                let display = (bits >> 4) & 1;
                                let part0_len = (bits >> 5) as usize;
                                if profile > 3 {
                                    log_error(&mut err, "Unknown profile.");
                                    ok = false;
                                } else if display == 0 {
                                    log_error(&mut err, "Frame is not displayable.");
                                    ok = false;
                                } else {
                                    let mut p = &payload[3..];
                                    writeln!(
                                        out,
                                        "  Key frame:        {}\n  Profile:          {}\n  Display:          Yes\n  Part. 0 length:   {}",
                                        if key_frame { "Yes" } else { "No" },
                                        profile,
                                        part0_len as i32
                                    )
                                    .unwrap();
                                    if key_frame {
                                        if !(p[0] == 0x9d && p[1] == 0x01 && p[2] == 0x2a) {
                                            log_error(
                                                &mut err,
                                                "Invalid lossy bitstream signature.",
                                            );
                                            ok = false;
                                        } else {
                                            let w =
                                                ((i32::from(p[4]) << 8) | i32::from(p[3])) & 0x3fff;
                                            let xs = i32::from(p[4] >> 6);
                                            let h =
                                                ((i32::from(p[6]) << 8) | i32::from(p[5])) & 0x3fff;
                                            let ys = i32::from(p[6] >> 6);
                                            writeln!(
                                                out,
                                                "  Width:            {w}\n  X scale:          {xs}\n  Height:           {h}\n  Y scale:          {ys}"
                                            )
                                            .unwrap();
                                            p = &p[7..];
                                        }
                                    } else {
                                        log_error(
                                            &mut err,
                                            "Non-keyframe detected in lossy bitstream.",
                                        );
                                        ok = false;
                                    }
                                    if ok && part0_len >= p.len() {
                                        log_error(&mut err, "Bad partition length.");
                                        ok = false;
                                    }
                                    if ok {
                                        let mut bit_pos = 0u64;
                                        let parsed = (|| -> Option<()> {
                                            let cs = get_bits(p, 1, &mut bit_pos)?;
                                            let ct = get_bits(p, 1, &mut bit_pos)?;
                                            writeln!(out, "  Color space:      {cs}").unwrap();
                                            writeln!(out, "  Clamp type:       {ct}").unwrap();
                                            // Segment header
                                            let use_seg = get_bits(p, 1, &mut bit_pos)?;
                                            writeln!(out, "  Use segment:      {use_seg}").unwrap();
                                            if use_seg != 0 {
                                                let umap = get_bits(p, 1, &mut bit_pos)?;
                                                let udata = get_bits(p, 1, &mut bit_pos)?;
                                                writeln!(
                                                    out,
                                                    "  Update map:       {umap}\n  Update data:      {udata}"
                                                )
                                                .unwrap();
                                                if udata != 0 {
                                                    let a_delta = get_bits(p, 1, &mut bit_pos)?;
                                                    writeln!(out, "  Absolute delta:   {a_delta}")
                                                        .unwrap();
                                                    let mut q = [0i32; 4];
                                                    let mut fs = [0i32; 4];
                                                    for slot in &mut q {
                                                        if get_bits(p, 1, &mut bit_pos)? != 0 {
                                                            *slot = get_signed_bits(
                                                                p,
                                                                7,
                                                                &mut bit_pos,
                                                            )?;
                                                        }
                                                    }
                                                    for slot in &mut fs {
                                                        if get_bits(p, 1, &mut bit_pos)? != 0 {
                                                            *slot = get_signed_bits(
                                                                p,
                                                                6,
                                                                &mut bit_pos,
                                                            )?;
                                                        }
                                                    }
                                                    writeln!(
                                                        out,
                                                        "  Quantizer:        {} {} {} {}",
                                                        q[0], q[1], q[2], q[3]
                                                    )
                                                    .unwrap();
                                                    writeln!(
                                                        out,
                                                        "  Filter strength:  {} {} {} {}",
                                                        fs[0], fs[1], fs[2], fs[3]
                                                    )
                                                    .unwrap();
                                                }
                                                if umap != 0 {
                                                    let mut probs = [255i32; 3];
                                                    for slot in &mut probs {
                                                        if get_bits(p, 1, &mut bit_pos)? != 0 {
                                                            *slot = get_bits(p, 8, &mut bit_pos)?;
                                                        }
                                                    }
                                                    writeln!(
                                                        out,
                                                        "  Prob segment:     {} {} {}",
                                                        probs[0], probs[1], probs[2]
                                                    )
                                                    .unwrap();
                                                }
                                            }
                                            // Filter header
                                            let sf = get_bits(p, 1, &mut bit_pos)?;
                                            let lvl = get_bits(p, 6, &mut bit_pos)?;
                                            let shp = get_bits(p, 3, &mut bit_pos)?;
                                            let uld = get_bits(p, 1, &mut bit_pos)?;
                                            writeln!(out, "  Simple filter:    {sf}").unwrap();
                                            writeln!(out, "  Level:            {lvl}").unwrap();
                                            writeln!(out, "  Sharpness:        {shp}").unwrap();
                                            writeln!(out, "  Use lf delta:     {uld}").unwrap();
                                            if uld != 0 {
                                                let upd = get_bits(p, 1, &mut bit_pos)?;
                                                writeln!(out, "  Update lf delta:  {upd}").unwrap();
                                                if upd != 0 {
                                                    for _ in 0..8 {
                                                        if get_bits(p, 1, &mut bit_pos)? != 0 {
                                                            get_bits(p, 7, &mut bit_pos)?;
                                                        }
                                                    }
                                                }
                                            }
                                            // Partitions
                                            let np_bits = get_bits(p, 2, &mut bit_pos)?;
                                            let num_parts = 1usize << np_bits;
                                            if ((p.len() - part0_len) as i32)
                                                < ((num_parts - 1) * 3) as i32
                                            {
                                                return None;
                                            }
                                            let mut rem = p.len() - part0_len - (num_parts - 1) * 3;
                                            writeln!(out, "  Total partitions: {num_parts}")
                                                .unwrap();
                                            let mut ps = &p[part0_len..];
                                            for part_i in 1..num_parts {
                                                let psize = usize::from(ps[0])
                                                    | (usize::from(ps[1]) << 8)
                                                    | (usize::from(ps[2]) << 16);
                                                if psize > rem {
                                                    log_error(&mut err, "Truncated partition.");
                                                    ok = false;
                                                    return Some(());
                                                }
                                                writeln!(
                                                    out,
                                                    "  Part. {part_i} length:   {}",
                                                    psize as i32
                                                )
                                                .unwrap();
                                                rem -= psize;
                                                ps = &ps[3..];
                                            }
                                            // Quantizer
                                            let base_q = get_bits(p, 7, &mut bit_pos)?;
                                            let mut dq = [0i32; 5];
                                            for slot in &mut dq {
                                                if get_bits(p, 1, &mut bit_pos)? != 0 {
                                                    *slot = get_signed_bits(p, 4, &mut bit_pos)?;
                                                }
                                            }
                                            writeln!(out, "  Base Q:           {base_q}").unwrap();
                                            writeln!(out, "  DQ Y1 DC:         {}", dq[0]).unwrap();
                                            writeln!(out, "  DQ Y2 DC:         {}", dq[1]).unwrap();
                                            writeln!(out, "  DQ Y2 AC:         {}", dq[2]).unwrap();
                                            writeln!(out, "  DQ UV DC:         {}", dq[3]).unwrap();
                                            writeln!(out, "  DQ UV AC:         {}", dq[4]).unwrap();
                                            if ((bit_pos >> 3) as usize) >= part0_len {
                                                return None;
                                            }
                                            Some(())
                                        })();
                                        if parsed.is_none() {
                                            log_error(&mut err, "Truncated lossy bitstream.");
                                            ok = false;
                                        }
                                    }
                                }
                            } else {
                                // ParseLosslessHeader
                                writeln!(out, "  Parsing lossless bitstream...").unwrap();
                                if payload.len() < VP8L_FRAME_HEADER_SIZE as usize {
                                    log_error(&mut err, "Truncated lossless bitstream.");
                                    ok = false;
                                } else if i32::from(payload[0]) != VP8L_MAGIC_BYTE {
                                    log_error(&mut err, "Invalid lossless bitstream signature.");
                                    ok = false;
                                } else {
                                    let p = &payload[1..];
                                    let mut bit_pos = 0u64;
                                    let parsed = (|| -> Option<()> {
                                        let w = ll_get_bits(p, 14, &mut bit_pos)? + 1;
                                        let h = ll_get_bits(p, 14, &mut bit_pos)? + 1;
                                        let a = ll_get_bits(p, 1, &mut bit_pos)?;
                                        let v = ll_get_bits(p, 3, &mut bit_pos)?;
                                        writeln!(
                                            out,
                                            "  Width:            {w}\n  Height:           {h}\n  Alpha:            {a}\n  Version:          {v}"
                                        )
                                        .unwrap();
                                        let use_tr = ll_get_bits(p, 1, &mut bit_pos)?;
                                        writeln!(
                                            out,
                                            "  Use transform:    {}",
                                            if use_tr != 0 { "Yes" } else { "No" }
                                        )
                                        .unwrap();
                                        if use_tr != 0 {
                                            let ty = ll_get_bits(p, 2, &mut bit_pos)?;
                                            writeln!(
                                                out,
                                                "  1st transform:    {} ({ty})",
                                                LOSSLESS_TRANSFORMS[ty as usize]
                                            )
                                            .unwrap();
                                            match ty {
                                                0 | 1 => {
                                                    let bs = ll_get_bits(p, 3, &mut bit_pos)?;
                                                    writeln!(
                                                        out,
                                                        "  Tran. block size: {}",
                                                        1 << (bs + 2)
                                                    )
                                                    .unwrap();
                                                }
                                                3 => {
                                                    let nc = ll_get_bits(p, 8, &mut bit_pos)? + 1;
                                                    writeln!(out, "  No. of colors:    {nc}")
                                                        .unwrap();
                                                }
                                                _ => {}
                                            }
                                        }
                                        Some(())
                                    })();
                                    if parsed.is_none() {
                                        log_error(&mut err, "Truncated lossless bitstream.");
                                        ok = false;
                                    }
                                }
                            }
                        }
                    }
                }
            }
            CHUNK_VP8X => {
                if chunk_counts[CHUNK_VP8] != 0
                    || chunk_counts[CHUNK_VP8L] != 0
                    || chunk_counts[CHUNK_VP8X] != 0
                {
                    log_error(
                        &mut err,
                        "Already seen a VP8/VP8L/VP8X chunk when parsing VP8X chunk.",
                    );
                    ok = false;
                } else if chunk_size != (VP8X_CHUNK_SIZE + CHUNK_HEADER_SIZE) as usize {
                    log_error(&mut err, "Corrupted VP8X chunk.");
                    ok = false;
                } else {
                    chunk_counts[CHUNK_VP8X] += 1;
                    feature_flags = payload[0];
                    canvas_width = 1 + le24(&payload[4..7]);
                    canvas_height = 1 + le24(&payload[7..10]);
                    if !quiet {
                        writeln!(
                            out,
                            "  ICCP: {}\n  Alpha: {}\n  EXIF: {}\n  XMP: {}\n  Animation: {}",
                            i32::from((feature_flags & ICCP_FLAG) != 0),
                            i32::from((feature_flags & ALPHA_FLAG) != 0),
                            i32::from((feature_flags & EXIF_FLAG) != 0),
                            i32::from((feature_flags & XMP_FLAG) != 0),
                            i32::from((feature_flags & ANIMATION_FLAG) != 0),
                        )
                        .unwrap();
                        writeln!(out, "  Canvas size {canvas_width} x {canvas_height}").unwrap();
                    }
                    if canvas_width > MAX_CANVAS_SIZE {
                        log_warn(
                            &mut err,
                            &mut num_warnings,
                            "Canvas width is out of range in VP8X chunk.",
                        );
                    }
                    if canvas_height > MAX_CANVAS_SIZE {
                        log_warn(
                            &mut err,
                            &mut num_warnings,
                            "Canvas height is out of range in VP8X chunk.",
                        );
                    }
                    if (canvas_width as u64) * (canvas_height as u64) > MAX_IMAGE_AREA {
                        log_warn(
                            &mut err,
                            &mut num_warnings,
                            "Canvas area is out of range in VP8X chunk.",
                        );
                    }
                }
            }
            CHUNK_ALPHA => {
                if is_processing_anim_frame {
                    anmf_subchunk_counts[2] += 1;
                    if seen_alpha_subchunk {
                        log_error(&mut err, "Consecutive ALPH sub-chunks in an ANMF chunk.");
                        ok = false;
                    } else {
                        seen_alpha_subchunk = true;
                        if seen_image_subchunk {
                            log_error(
                                &mut err,
                                "ALPHA sub-chunk detected after VP8 sub-chunk in an ANMF chunk.",
                            );
                            ok = false;
                        }
                    }
                } else if chunk_counts[CHUNK_ANIM] != 0 || chunk_counts[CHUNK_ANMF] != 0 {
                    log_error(
                        &mut err,
                        "ALPHA chunk and ANIM/ANMF chunk are both detected.",
                    );
                    ok = false;
                } else if chunk_counts[CHUNK_VP8X] == 0 {
                    log_error(&mut err, "ALPHA chunk detected before VP8X chunk.");
                    ok = false;
                } else if chunk_counts[CHUNK_VP8] != 0 {
                    log_error(&mut err, "ALPHA chunk detected after VP8 chunk.");
                    ok = false;
                } else if chunk_counts[CHUNK_ALPHA] != 0 {
                    log_error(&mut err, "Multiple ALPHA chunks detected.");
                    ok = false;
                } else {
                    chunk_counts[CHUNK_ALPHA] += 1;
                }
                if ok {
                    has_alpha = 1;
                    if parse_bitstream {
                        if payload.len() <= ALPHA_HEADER_LEN as usize {
                            log_error(&mut err, "Truncated ALPH chunk.");
                            ok = false;
                        } else {
                            writeln!(out, "  Parsing ALPH chunk...").unwrap();
                            let comp = i32::from(payload[0] & 0x03);
                            let filt = i32::from((payload[0] >> 2) & 0x03);
                            let prep = i32::from((payload[0] >> 4) & 0x03);
                            let rsv = i32::from((payload[0] >> 6) & 0x03);
                            writeln!(
                                out,
                                "  Compression:      {comp}\n  Filter:           {} ({filt})\n  Pre-processing:   {prep}",
                                ALPHA_FILTERS[filt as usize]
                            )
                            .unwrap();
                            if comp > ALPHA_LOSSLESS_COMPRESSION {
                                log_error(&mut err, "Invalid Alpha compression method.");
                                ok = false;
                            } else if prep > ALPHA_PREPROCESSED_LEVELS {
                                log_error(&mut err, "Invalid Alpha pre-processing method.");
                                ok = false;
                            } else {
                                if rsv != 0 {
                                    log_warn(
                                        &mut err,
                                        &mut num_warnings,
                                        "Reserved bits in ALPH chunk header are not all 0.",
                                    );
                                }
                                if comp == ALPHA_LOSSLESS_COMPRESSION {
                                    let p = &payload[ALPHA_HEADER_LEN as usize..];
                                    let mut bit_pos = 0u64;
                                    let parsed = (|| -> Option<()> {
                                        let use_tr = ll_get_bits(p, 1, &mut bit_pos)?;
                                        writeln!(
                                            out,
                                            "  Use transform:    {}",
                                            if use_tr != 0 { "Yes" } else { "No" }
                                        )
                                        .unwrap();
                                        if use_tr != 0 {
                                            let ty = ll_get_bits(p, 2, &mut bit_pos)?;
                                            writeln!(
                                                out,
                                                "  1st transform:    {} ({ty})",
                                                LOSSLESS_TRANSFORMS[ty as usize]
                                            )
                                            .unwrap();
                                            match ty {
                                                0 | 1 => {
                                                    let bs = ll_get_bits(p, 3, &mut bit_pos)?;
                                                    writeln!(
                                                        out,
                                                        "  Tran. block size: {}",
                                                        1 << (bs + 2)
                                                    )
                                                    .unwrap();
                                                }
                                                3 => {
                                                    let nc = ll_get_bits(p, 8, &mut bit_pos)? + 1;
                                                    writeln!(out, "  No. of colors:    {nc}")
                                                        .unwrap();
                                                }
                                                _ => {}
                                            }
                                        }
                                        Some(())
                                    })();
                                    if parsed.is_none() {
                                        log_error(&mut err, "Truncated lossless bitstream.");
                                        ok = false;
                                    }
                                }
                            }
                        }
                    }
                }
            }
            CHUNK_ANIM => {
                if chunk_counts[CHUNK_VP8X] == 0 {
                    log_error(&mut err, "ANIM chunk detected before VP8X chunk.");
                    ok = false;
                } else if chunk_size != (ANIM_CHUNK_SIZE + CHUNK_HEADER_SIZE) as usize {
                    log_error(&mut err, "Corrupted ANIM chunk.");
                    ok = false;
                } else {
                    let bgcolor = le32(&payload[0..4]);
                    let loop_count = le16(&payload[4..6]);
                    chunk_counts[CHUNK_ANIM] += 1;
                    if !quiet {
                        writeln!(
                            out,
                            "  Background color:(ARGB) {:02x} {:02x} {:02x} {:02x}\n  Loop count      : {loop_count}",
                            (bgcolor >> 24) & 0xff,
                            (bgcolor >> 16) & 0xff,
                            (bgcolor >> 8) & 0xff,
                            bgcolor & 0xff
                        )
                        .unwrap();
                    }
                    if loop_count > MAX_LOOP_COUNT {
                        log_warn(
                            &mut err,
                            &mut num_warnings,
                            "Loop count is out of range in ANIM chunk.",
                        );
                    }
                }
            }
            CHUNK_ANMF => {
                if is_processing_anim_frame {
                    log_error(&mut err, "ANMF chunk detected within another ANMF chunk.");
                    ok = false;
                } else if chunk_counts[CHUNK_ANIM] == 0 {
                    log_error(&mut err, "ANMF chunk detected before ANIM chunk.");
                    ok = false;
                } else if chunk_size <= (CHUNK_HEADER_SIZE + ANMF_CHUNK_SIZE) as usize {
                    log_error(&mut err, "Truncated data detected when parsing ANMF chunk.");
                    ok = false;
                } else {
                    let ox = 2 * le24(&payload[0..3]);
                    let oy = 2 * le24(&payload[3..6]);
                    let w = 1 + le24(&payload[6..9]);
                    let h = 1 + le24(&payload[9..12]);
                    let dur = le24(&payload[12..15]);
                    let temp = payload[15];
                    let dispose = temp & 1;
                    let blend = (temp >> 1) & 1;
                    chunk_counts[CHUNK_ANMF] += 1;
                    if !quiet {
                        writeln!(
                            out,
                            "  Offset_X: {ox}\n  Offset_Y: {oy}\n  Width: {w}\n  Height: {h}\n  Duration: {dur}\n  Dispose: {dispose}\n  Blend: {blend}"
                        )
                        .unwrap();
                    }
                    if dur > MAX_DURATION {
                        log_error(&mut err, "Invalid duration parameter in ANMF chunk.");
                        ok = false;
                    } else if ox > MAX_POSITION_OFFSET || oy > MAX_POSITION_OFFSET {
                        log_error(&mut err, "Invalid offset parameters in ANMF chunk.");
                        ok = false;
                    } else if (ox as u64) + (w as u64) > (canvas_width as u64)
                        || (oy as u64) + (h as u64) > (canvas_height as u64)
                    {
                        log_error(&mut err, "Frame exceeds canvas in ANMF chunk.");
                        ok = false;
                    } else {
                        is_processing_anim_frame = true;
                        seen_alpha_subchunk = false;
                        seen_image_subchunk = false;
                        frame_width = w;
                        frame_height = h;
                        anim_frame_data_size =
                            chunk_size - (CHUNK_HEADER_SIZE + ANMF_CHUNK_SIZE) as usize;
                    }
                }
            }
            CHUNK_ICCP => {
                if chunk_counts[CHUNK_VP8X] == 0 {
                    log_error(&mut err, "ICCP chunk detected before VP8X chunk.");
                    ok = false;
                } else if chunk_counts[CHUNK_VP8] != 0
                    || chunk_counts[CHUNK_VP8L] != 0
                    || chunk_counts[CHUNK_ANIM] != 0
                {
                    log_error(&mut err, "ICCP chunk detected after image data.");
                    ok = false;
                } else {
                    chunk_counts[CHUNK_ICCP] += 1;
                }
            }
            CHUNK_EXIF | CHUNK_XMP => chunk_counts[id] += 1,
            _ => {}
        }

        if is_processing_anim_frame && id != CHUNK_ANMF {
            if anim_frame_data_size == chunk_size {
                if !seen_image_subchunk {
                    log_error(&mut err, "No VP8/VP8L chunk detected in an ANMF chunk.");
                    ok = false;
                } else {
                    is_processing_anim_frame = false;
                }
            } else if anim_frame_data_size > chunk_size {
                anim_frame_data_size -= chunk_size;
            } else {
                log_error(&mut err, "Truncated data detected when parsing ANMF chunk.");
                ok = false;
            }
        }
    }

    if ok {
        if show_summary {
            writeln!(out, "Summary:").unwrap();
            writeln!(out, "Number of frames: {num_frames}").unwrap();
            writeln!(
                out,
                "Chunk type  :  VP8 VP8L VP8X ALPH ANIM ANMF(VP8 /VP8L/ALPH) ICCP EXIF  XMP"
            )
            .unwrap();
            write!(out, "Chunk counts: ").unwrap();
            for (i, &c) in chunk_counts.iter().enumerate() {
                write!(out, "{c:4} ").unwrap();
                if i == CHUNK_ANMF {
                    write!(
                        out,
                        "{:4} {:4} {:4}  ",
                        anmf_subchunk_counts[0], anmf_subchunk_counts[1], anmf_subchunk_counts[2]
                    )
                    .unwrap();
                }
            }
            writeln!(out).unwrap();
        }
        // Validate
        if num_frames < 1 {
            log_error(&mut err, "No image/frame detected.");
            ok = false;
        } else if chunk_counts[CHUNK_VP8X] != 0 {
            let iccp = (feature_flags & ICCP_FLAG) != 0;
            let exif = (feature_flags & EXIF_FLAG) != 0;
            let xmp = (feature_flags & XMP_FLAG) != 0;
            let anim = (feature_flags & ANIMATION_FLAG) != 0;
            let alpha = (feature_flags & ALPHA_FLAG) != 0;
            if !alpha && has_alpha != 0 {
                log_error(&mut err, "Unexpected alpha data detected.");
                ok = false;
            } else {
                if alpha && has_alpha == 0 {
                    log_warn(
                        &mut err,
                        &mut num_warnings,
                        "Alpha flag is set with no alpha data present.",
                    );
                }
                if iccp && chunk_counts[CHUNK_ICCP] == 0 {
                    log_error(&mut err, "Missing ICCP chunk.");
                    ok = false;
                } else if exif && chunk_counts[CHUNK_EXIF] == 0 {
                    log_error(&mut err, "Missing EXIF chunk.");
                    ok = false;
                } else if xmp && chunk_counts[CHUNK_XMP] == 0 {
                    log_error(&mut err, "Missing XMP chunk.");
                    ok = false;
                } else if !iccp && chunk_counts[CHUNK_ICCP] != 0 {
                    log_error(&mut err, "Unexpected ICCP chunk detected.");
                    ok = false;
                } else if !exif && chunk_counts[CHUNK_EXIF] != 0 {
                    log_error(&mut err, "Unexpected EXIF chunk detected.");
                    ok = false;
                } else if !xmp && chunk_counts[CHUNK_XMP] != 0 {
                    log_error(&mut err, "Unexpected XMP chunk detected.");
                    ok = false;
                } else if is_processing_anim_frame {
                    ok = false;
                } else if !anim && num_frames > 1 {
                    log_error(
                        &mut err,
                        "More than 1 frame detected in non-animation file.",
                    );
                    ok = false;
                } else if anim && (chunk_counts[CHUNK_ANIM] == 0 || chunk_counts[CHUNK_ANMF] == 0) {
                    log_error(&mut err, "No ANIM/ANMF chunk detected in animation file.");
                    ok = false;
                }
            }
        }
    }

    if !quiet {
        if ok {
            writeln!(out, "No error detected.").unwrap();
        } else {
            writeln!(out, "Errors detected.").unwrap();
        }
        if num_warnings > 0 {
            writeln!(out, "There were {num_warnings} warning(s).").unwrap();
        }
    }

    (
        i32::from(!ok),
        out,
        err,
        chunk_checks,
        saw_lossy_alpha1_split,
    )
}

#[test]
fn truncated_vectors_features_and_demux_match_the_oracle() {
    let test = "truncated_vectors_features_and_demux_match_the_oracle";
    let Some(oracle) = Oracle::locate(test) else {
        return;
    };
    let _guard = CpuQueryGuard::builtin();
    let webpinfo = oracle.tool("webpinfo");
    let scratch = oracle
        .directory()
        .join("wp12-conformance")
        .join(format!("webpinfo-{}", std::process::id()));
    std::fs::create_dir_all(&scratch).unwrap();

    // Verify `-version` matches `webp_get_decoder_version()`.
    let ver_out = Command::new(&webpinfo)
        .arg("-version")
        .output()
        .expect("webpinfo -version runs");
    assert!(ver_out.status.success());
    let v = webp_get_decoder_version();
    assert_eq!(
        String::from_utf8_lossy(&ver_out.stdout),
        format!(
            "WebP Decoder version: {}.{}.{}\n",
            (v >> 16) & 0xff,
            (v >> 8) & 0xff,
            v & 0xff
        ),
        "{test}: webpinfo -version mismatch"
    );

    let mut feat_cmds = Vec::new();
    let mut feat_expected = String::new();
    let mut demux_cmds = String::new();
    let mut demux_expected = String::new();
    let mut webpinfo_files = Vec::new();

    for (idx, path) in oracle::test_vectors().iter().enumerate() {
        let data = std::fs::read(path).unwrap();
        let line = format!("features {} -1\n", path.display());
        write!(feat_expected, "> {line}").unwrap();
        wp12_support::features(&mut feat_expected, &data);
        feat_cmds.push(line);

        writeln!(demux_cmds, "file {} 0 {} 0", path.display(), data.len()).unwrap();
        demux_expected.push_str(&wp8_support::report(&data, false));
        webpinfo_files.push((path.clone(), data.clone()));

        if idx % 3 == 0 {
            for cut in [12, 21, 34, data.len() / 2] {
                if cut < data.len() {
                    let line = format!("features {} {cut}\n", path.display());
                    write!(feat_expected, "> {line}").unwrap();
                    wp12_support::features(&mut feat_expected, &data[..cut]);
                    feat_cmds.push(line);

                    writeln!(demux_cmds, "file {} 0 {cut} 0", path.display()).unwrap();
                    demux_expected.push_str(&wp8_support::report(&data[..cut], false));

                    let trunc_path = scratch.join(format!(
                        "{}.{cut}",
                        path.file_name().unwrap().to_str().unwrap()
                    ));
                    std::fs::write(&trunc_path, &data[..cut]).unwrap();
                    webpinfo_files.push((trunc_path, data[..cut].to_vec()));
                }
            }
        }
    }

    let feat_input: String = feat_cmds.concat();
    let feat_out = oracle
        .probe("wp12", "decode")
        .run::<&str>(&[], feat_input.as_bytes());
    feat_out.success();
    compare(test, &feat_out.stdout, &feat_expected);

    let demux_out = oracle
        .probe("wp8", "demux")
        .run::<&str>(&[], demux_cmds.as_bytes());
    demux_out.success();
    assert_eq!(
        String::from_utf8(demux_out.stdout).unwrap(),
        demux_expected,
        "{test}: demux output differs on truncated vectors"
    );

    // Run Rust `rust_webpinfo` and C `webpinfo` across all five modes (`[]`,
    // `-diag`, `-summary`, `-bitstream_info`, `-quiet`) on every full and
    // truncated file, comparing exit status, stdout, AND stderr verbatim.
    let mut mode_runs = 0usize;
    let mut chunk_checks = 0usize;
    let mut diag_stderr_nonempty = 0usize;
    let mut saw_lossy_alpha1_chunk_split = false;
    for (file_path, data) in &webpinfo_files {
        let file_str = file_path.to_str().unwrap();
        for options in [
            &[][..],
            &["-diag"],
            &["-summary"],
            &["-bitstream_info"],
            &["-quiet"],
        ] {
            let output = Command::new(&webpinfo)
                .args(options)
                .arg(file_str)
                .output()
                .expect("webpinfo runs");
            let c_stdout = String::from_utf8_lossy(&output.stdout);
            let c_stderr = String::from_utf8_lossy(&output.stderr);
            let (r_code, r_stdout, r_stderr, chunks, split) =
                rust_webpinfo(file_str, data, options);
            assert_eq!(
                Some(r_code),
                output.status.code(),
                "{test}: webpinfo {options:?} exit status mismatch on {file_str}"
            );
            assert_eq!(
                r_stdout, c_stdout,
                "{test}: webpinfo {options:?} stdout mismatch on {file_str}"
            );
            assert_eq!(
                r_stderr, c_stderr,
                "{test}: webpinfo {options:?} stderr mismatch on {file_str}"
            );
            if *options == ["-diag"] && !r_stderr.is_empty() {
                diag_stderr_nonempty += 1;
            }
            if options.is_empty() {
                chunk_checks += chunks;
            }
            saw_lossy_alpha1_chunk_split |= split;
            mode_runs += 1;
        }
    }
    let _ = std::fs::remove_dir_all(&scratch);
    assert!(
        saw_lossy_alpha1_chunk_split,
        "{test}: expected lossy_alpha1 chunk check"
    );
    assert!(
        diag_stderr_nonempty > 0,
        "{test}: expected non-empty -diag stderr diagnostics"
    );
    assert!(
        mode_runs > 600,
        "{test}: expected > 600 webpinfo mode runs, got {mode_runs}"
    );
    assert!(
        chunk_checks >= 100,
        "{test}: expected >= 100 chunk feature checks, got {chunk_checks}"
    );
    eprintln!(
        "{test}: {} files, {mode_runs} Rust-vs-C webpinfo mode runs ({diag_stderr_nonempty} with -diag stderr), {chunk_checks} chunk-level feature checks",
        webpinfo_files.len()
    );
}

fn vec_dimensions(path: &Path) -> (i32, i32, bool) {
    let data = std::fs::read(path).unwrap();
    let mut f = webp::webp::decode::WebPBitstreamFeatures::default();
    let _ = webp_get_features(&data, &mut f);
    (f.width, f.height, f.has_alpha != 0)
}

#[test]
fn seeded_5150_advanced_and_simple_api_match_c() {
    let test = "seeded_5150_advanced_and_simple_api_match_c";
    let Some(oracle) = Oracle::locate(test) else {
        return;
    };
    let _guard = CpuQueryGuard::builtin();
    let mut commands = Vec::new();
    let mut expected = String::new();
    let mut rng = Rng(5150);
    let vecs = vectors();
    for path in oracle::test_vectors() {
        let data = std::fs::read(&path).unwrap();
        let p = path.display();
        for len in [-1_i64, 25] {
            let line = format!("features {p} {len}\n");
            write!(expected, "> {line}").unwrap();
            let slice = if len < 0 || (len as usize) >= data.len() {
                data.as_slice()
            } else {
                &data[..len as usize]
            };
            wp12_support::features(&mut expected, slice);
            commands.push(line);
        }
        if !vecs.contains(&path) {
            let line = format!("simple {p} -1 RGBA\n");
            write!(expected, "> {line}").unwrap();
            wp12_support::simple(&mut expected, &data, "RGBA");
            commands.push(line);
            continue;
        }
        let (width, height, alpha) = vec_dimensions(&path);
        for func in ["RGB", "RGBA", "ARGB", "BGR", "BGRA", "YUV"] {
            let line = format!("simple {p} -1 {func}\n");
            write!(expected, "> {line}").unwrap();
            wp12_support::simple(&mut expected, &data, func);
            commands.push(line);
        }
        let none = Options::default();
        let none_tok = none.token();
        let internal = Geometry::default();
        for mode in 0..=13u32 {
            let line = format!("decode {p} -1 {mode} {none_tok} -\n");
            write!(expected, "> {line}").unwrap();
            wp12_support::decode(&mut expected, &data, mode, none, &internal);
            commands.push(line);
        }
        if width <= 0 {
            continue;
        }
        for (func, mode) in [
            ("RGB", 0u32),
            ("RGBA", 1),
            ("ARGB", 4),
            ("BGR", 2),
            ("BGRA", 3),
            ("YUV", 11),
        ] {
            let geometry = geometry_for(mode, width, height, rng.range(0, 3) as i32, false);
            let line = format!("into {p} -1 {func} {}\n", geometry.token());
            write!(expected, "> {line}").unwrap();
            wp12_support::into(&mut expected, &data, func, &geometry);
            commands.push(line);
        }
        let mut options = Options::default();
        options.0[Options::FLIP] = 1;
        options.0[Options::THREADS] = 1;
        options.0[Options::CROP] = 1;
        options.0[Options::CROP_LEFT] = width / 5;
        options.0[Options::CROP_TOP] = height / 7;
        options.0[Options::CROP_WIDTH] = (width / 2).max(1);
        options.0[Options::CROP_HEIGHT] = (height / 2).max(1);
        for scale in [false, true] {
            let mut options = options;
            if scale {
                options.0[Options::SCALE] = 1;
                options.0[Options::SCALED_WIDTH] = (width / 3).max(1);
                options.0[Options::SCALED_HEIGHT] = (height * 2 / 3).max(1);
            }
            let mode = rng.below(13) as u32;
            let line = format!("decode {p} -1 {mode} {} -\n", options.token());
            write!(expected, "> {line}").unwrap();
            wp12_support::decode(&mut expected, &data, mode, options, &internal);
            commands.push(line);
            if let Some((w, h)) = output_dimensions(width, height, &options) {
                let mode = rng.below(13) as u32;
                let geometry = geometry_for(mode, w, h, 3, mode == 12 || (mode == 11 && alpha));
                let line = format!(
                    "decode {p} -1 {mode} {} {}\n",
                    options.token(),
                    geometry.token()
                );
                write!(expected, "> {line}").unwrap();
                wp12_support::decode(&mut expected, &data, mode, options, &geometry);
                commands.push(line);
            }
        }
    }
    let input: String = commands.concat();
    let output = oracle
        .probe("wp12", "decode")
        .run::<&str>(&[], input.as_bytes());
    output.success();
    compare(test, &output.stdout, &expected);
    eprintln!("{test}: compared {} commands", commands.len());
}

#[test]
fn seeded_808_incremental_api_matches_c() {
    let test = "seeded_808_incremental_api_matches_c";
    let Some(oracle) = Oracle::locate(test) else {
        return;
    };
    let _guard = CpuQueryGuard::builtin();
    let mut commands = Vec::new();
    let mut expected = String::new();
    let mut rng = Rng(808);
    let none = Options::default();
    let none_tok = none.token();
    let internal = Geometry::default();
    for path in vectors() {
        let data = std::fs::read(&path).unwrap();
        let p = path.display();
        let (width, height, alpha) = vec_dimensions(&path);
        let size = data.len();
        let chunk = if size <= 32768 { 64 } else { 4096 };
        let mut options = Options::default();
        options.0[Options::THREADS] = 1;
        options.0[Options::FLIP] = rng.below(2) as i32;
        for append in [0u32, 1] {
            let mode = rng.below(13) as u32;
            let line = format!(
                "incr {p} -1 {chunk} {append} config {mode} {} -\n",
                options.token()
            );
            write!(expected, "> {line}").unwrap();
            wp12_support::incremental(
                &mut expected,
                &data,
                chunk,
                append,
                "config",
                mode,
                options,
                &internal,
            );
            commands.push(line);
        }
        let line = format!("incr {p} -1 {chunk} 1 new 0 {none_tok} -\n");
        write!(expected, "> {line}").unwrap();
        wp12_support::incremental(&mut expected, &data, chunk, 1, "new", 0, none, &internal);
        commands.push(line);
        if width <= 0 {
            continue;
        }
        let mode = rng.below(13) as u32;
        let geometry = geometry_for(mode, width, height, 2, mode == 12 || (mode == 11 && alpha));
        let line = format!(
            "incr {p} -1 {chunk} 0 config {mode} {none_tok} {}\n",
            geometry.token()
        );
        write!(expected, "> {line}").unwrap();
        wp12_support::incremental(
            &mut expected,
            &data,
            chunk,
            0,
            "config",
            mode,
            none,
            &geometry,
        );
        commands.push(line);

        let rgb = rng.below(11) as u32;
        let geometry = geometry_for(rgb, width, height, 1, false);
        let line = format!(
            "incr {p} -1 {chunk} 1 rgb {rgb} {none_tok} {}\n",
            geometry.token()
        );
        write!(expected, "> {line}").unwrap();
        wp12_support::incremental(&mut expected, &data, chunk, 1, "rgb", rgb, none, &geometry);
        commands.push(line);

        let line = format!("incr {p} -1 {chunk} 0 rgb {rgb} {none_tok} -\n");
        write!(expected, "> {line}").unwrap();
        wp12_support::incremental(&mut expected, &data, chunk, 0, "rgb", rgb, none, &internal);
        commands.push(line);

        let geometry = geometry_for(12, width, height, 0, true);
        let line = format!(
            "incr {p} -1 {chunk} 1 yuva 12 {none_tok} {}\n",
            geometry.token()
        );
        write!(expected, "> {line}").unwrap();
        wp12_support::incremental(&mut expected, &data, chunk, 1, "yuva", 12, none, &geometry);
        commands.push(line);

        let line = format!("incr {p} -1 {chunk} 0 yuva 12 {none_tok} -\n");
        write!(expected, "> {line}").unwrap();
        wp12_support::incremental(&mut expected, &data, chunk, 0, "yuva", 12, none, &internal);
        commands.push(line);

        let geometry = geometry_for(11, width, height, 4, false);
        let line = format!(
            "incr {p} -1 {chunk} 1 yuv 11 {none_tok} {}\n",
            geometry.token()
        );
        write!(expected, "> {line}").unwrap();
        wp12_support::incremental(&mut expected, &data, chunk, 1, "yuv", 11, none, &geometry);
        commands.push(line);

        let cut_len = size * 2 / 3;
        let line = format!("incr {p} {cut_len} 64 1 config 1 {none_tok} -\n");
        write!(expected, "> {line}").unwrap();
        wp12_support::incremental(
            &mut expected,
            &data[..cut_len],
            64,
            1,
            "config",
            1,
            none,
            &internal,
        );
        commands.push(line);
    }
    let input: String = commands.concat();
    let output = oracle
        .probe("wp12", "decode")
        .run::<&str>(&[], input.as_bytes());
    output.success();
    compare(test, &output.stdout, &expected);
    eprintln!("{test}: compared {} commands", commands.len());
}

#[test]
fn slow_memory_valid_small_and_truncated_match_c() {
    let test = "slow_memory_valid_small_and_truncated_match_c";
    let Some(oracle) = Oracle::locate(test) else {
        return;
    };
    let _guard = CpuQueryGuard::builtin();
    let mut commands = Vec::new();
    let mut expected = String::new();
    let none = Options::default();
    let none_tok = none.token();
    for path in vectors() {
        let data = std::fs::read(&path).unwrap();
        let p = path.display();
        let (width, height, alpha) = vec_dimensions(&path);
        if width <= 0 || !alpha {
            continue;
        }
        let size = data.len();
        let cut = consistent_cut(&path, 3, 4);
        let cut_bytes = std::fs::read(&cut).unwrap();
        for mode in [7u32, 9] {
            let valid = geometry_for(mode, width, height, 1, false).slow();
            let mut small = geometry_for(mode, width, height, 0, false).slow();
            small.0[0].1 -= 1;
            for geometry in [&valid, &small] {
                let g = geometry.token();
                let l1 = format!("decode {p} -1 {mode} {none_tok} {g}\n");
                write!(expected, "> {l1}").unwrap();
                wp12_support::decode(&mut expected, &data, mode, none, geometry);
                commands.push(l1);

                let cut34 = size * 3 / 4;
                let l2 = format!("decode {p} {cut34} {mode} {none_tok} {g}\n");
                write!(expected, "> {l2}").unwrap();
                wp12_support::decode(&mut expected, &data[..cut34], mode, none, geometry);
                commands.push(l2);

                let l3 = format!("decode {} -1 {mode} {none_tok} {g}\n", cut.display());
                write!(expected, "> {l3}").unwrap();
                wp12_support::decode(&mut expected, &cut_bytes, mode, none, geometry);
                commands.push(l3);

                let l4 = format!("incr {p} -1 64 1 fconfig {mode} {none_tok} {g}\n");
                write!(expected, "> {l4}").unwrap();
                wp12_support::incremental(
                    &mut expected,
                    &data,
                    64,
                    1,
                    "fconfig",
                    mode,
                    none,
                    geometry,
                );
                commands.push(l4);

                let l5 = format!("incr {p} -1 4096 0 fconfig {mode} {none_tok} {g}\n");
                write!(expected, "> {l5}").unwrap();
                wp12_support::incremental(
                    &mut expected,
                    &data,
                    4096,
                    0,
                    "fconfig",
                    mode,
                    none,
                    geometry,
                );
                commands.push(l5);

                let cut23 = size * 2 / 3;
                let l6 = format!("incr {p} {cut23} 64 1 fconfig {mode} {none_tok} {g}\n");
                write!(expected, "> {l6}").unwrap();
                wp12_support::incremental(
                    &mut expected,
                    &data[..cut23],
                    64,
                    1,
                    "fconfig",
                    mode,
                    none,
                    geometry,
                );
                commands.push(l6);
            }
        }
    }
    let input: String = commands.concat();
    let output = oracle
        .probe("wp12", "decode")
        .run::<&str>(&[], input.as_bytes());
    output.success();
    compare(test, &output.stdout, &expected);
    eprintln!("{test}: compared {} commands", commands.len());
}

/// Migrates the non-NULL invalid-argument and incremental edge-case sequences
/// from the deleted `abi/tests/wp12_abi.rs` (`abi` command of
/// `tools/oracle/probes/wp12/decode.c:575-660`) on the original four vectors,
/// including mixed `WebPIAppend`/`WebPIUpdate`, appending after completion,
/// and shrinking `WebPIUpdate` buffers without stopping early on the first
/// non-suspended status.
#[test]
fn invalid_args_and_incremental_edge_sequences_match_c() {
    let test = "invalid_args_and_incremental_edge_sequences_match_c";
    let Some(oracle) = Oracle::locate(test) else {
        return;
    };
    let _guard = CpuQueryGuard::builtin();
    let files = [
        "test.webp",
        "lossless_vec_1_0.webp",
        "lossy_alpha1.webp",
        "small_1x1.webp",
    ];
    let mut stdin = String::new();
    for name in files {
        writeln!(stdin, "abi {}", oracle::test_data().join(name).display()).unwrap();
    }
    let output = oracle
        .probe("wp12", "decode")
        .run::<&str>(&[], stdin.as_bytes());
    output.success();
    let stdout = String::from_utf8(output.stdout).expect("UTF-8");

    // Split probe output into one key->value map per `> abi ...` command.
    let mut blocks: Vec<BTreeMap<String, String>> = Vec::new();
    for line in stdout.lines() {
        if line.starts_with("> ") {
            blocks.push(BTreeMap::new());
        } else if let Some((k, v)) = line.split_once('=')
            && let Some(cur) = blocks.last_mut()
        {
            cur.insert(k.to_owned(), v.to_owned());
        }
    }
    assert_eq!(blocks.len(), files.len());

    let status_code = |res: Result<(), webp::webp::decode::VP8StatusCode>| -> i32 {
        match res {
            Ok(()) => 0,
            Err(e) => e.0 as i32,
        }
    };

    for (name, c_map) in files.iter().zip(&blocks) {
        let data = std::fs::read(oracle::test_data().join(name)).unwrap();
        let size = data.len();
        let mut small = [0u8; 16];

        assert_eq!(
            format!("{:x}", webp_get_decoder_version()),
            c_map["version"],
            "{test}: {name} version"
        );
        let (mut w, mut h) = (-1, -1);
        let ok_short = webp_get_info(&data[..11.min(size)], Some(&mut w), Some(&mut h));
        assert_eq!(
            format!("{},{w},{h}", i32::from(ok_short)),
            c_map["getinfo_short"],
            "{test}: {name} getinfo_short"
        );
        assert_eq!(
            i32::from(webp_get_info(&data, None, None)).to_string(),
            c_map["getinfo_nullout"],
            "{test}: {name} getinfo_nullout"
        );
        assert_eq!(
            i32::from(webp_decode_rgba_into(&data, &mut small, 4).is_none()).to_string(),
            c_map["into_small"],
            "{test}: {name} into_small"
        );

        let mut buf = WebPDecBuffer::default();
        assert_eq!(
            i32::from(webp_init_dec_buffer_internal(&mut buf, 0x0300)).to_string(),
            c_map["initbuffer_version"],
            "{test}: {name} initbuffer_version"
        );
        assert_eq!(
            i32::from(webp_init_dec_buffer_internal(&mut buf, 0x0201)).to_string(),
            c_map["initbuffer_minor"],
            "{test}: {name} initbuffer_minor"
        );

        let mut features = WebPBitstreamFeatures::default();
        assert_eq!(
            status_code(webp_get_features_internal(&data, &mut features, 0x0100)).to_string(),
            c_map["features_version"],
            "{test}: {name} features_version"
        );

        let mut cfg = WebPDecoderConfig::default();
        assert_eq!(
            i32::from(webp_init_decoder_config_internal(&mut cfg, 0x0300)).to_string(),
            c_map["initconfig_version"],
            "{test}: {name} initconfig_version"
        );
        assert!(webp_init_decoder_config(&mut cfg));
        assert_eq!(
            status_code(webp_decode(&data[..20.min(size)], &mut cfg)).to_string(),
            c_map["decode_short"],
            "{test}: {name} decode_short"
        );

        assert_eq!(
            i32::from(webp_i_new_rgb(WEBP_CSP_MODE::MODE_YUV, None, 0).is_none()).to_string(),
            c_map["inewrgb_yuv"],
            "{test}: {name} inewrgb_yuv"
        );
        assert_eq!(
            i32::from(webp_i_new_rgb(WEBP_CSP_MODE::MODE_LAST, None, 0).is_none()).to_string(),
            c_map["inewrgb_last"],
            "{test}: {name} inewrgb_last"
        );
        assert_eq!(
            i32::from(webp_i_new_rgb(WEBP_CSP_MODE::MODE_RGBA, Some(&mut small), 0).is_none())
                .to_string(),
            c_map["inewrgb_nostride"],
            "{test}: {name} inewrgb_nostride"
        );
        {
            let (luma, rest) = small.split_at_mut(8);
            let v = &mut rest[4..8];
            assert_eq!(
                i32::from(webp_i_new_yuva(Some(luma), 4, None, 2, Some(v), 2, None, 0).is_none())
                    .to_string(),
                c_map["inewyuva_nullu"],
                "{test}: {name} inewyuva_nullu"
            );
        }
        assert_eq!(
            i32::from(webp_i_decode(&data[..7.min(size)], None).is_none()).to_string(),
            c_map["idecode_badfeatures"],
            "{test}: {name} idecode_badfeatures"
        );

        // Incremental sequence 1: append(10) -> update(full) [mixed!] ->
        // append(rest) -> append(1) [post-completion!].
        let mut idec = webp_i_new_decoder(None).expect("new incremental decoder");
        let s_first = status_code(webp_i_append(&mut idec, &data[..10]));
        let s_mixed = status_code(webp_i_update(&mut idec, &data));
        let s_rest = status_code(webp_i_append(&mut idec, &data[10..]));
        let s_done = status_code(webp_i_append(&mut idec, &data[..1]));
        assert_eq!(
            s_first.to_string(),
            c_map["iappend_first"],
            "{test}: {name} iappend_first"
        );
        assert_eq!(
            s_mixed.to_string(),
            c_map["iupdate_mixed"],
            "{test}: {name} iupdate_mixed"
        );
        assert_eq!(
            s_rest.to_string(),
            c_map["iappend_rest"],
            "{test}: {name} iappend_rest"
        );
        assert_eq!(
            s_done.to_string(),
            c_map["iappend_done"],
            "{test}: {name} iappend_done"
        );

        // Incremental sequence 2: update(size/2) -> update(size/2 - 1) [shrinking!].
        let mut idec = webp_i_new_decoder(None).expect("new incremental decoder");
        let u_first = status_code(webp_i_update(&mut idec, &data[..size / 2]));
        let u_shorter = status_code(webp_i_update(&mut idec, &data[..size / 2 - 1]));
        assert_eq!(
            u_first.to_string(),
            c_map["iupdate_first"],
            "{test}: {name} iupdate_first"
        );
        assert_eq!(
            u_shorter.to_string(),
            c_map["iupdate_shorter"],
            "{test}: {name} iupdate_shorter"
        );
    }
    eprintln!(
        "{test}: compared all {} vectors against probes/wp12/decode abi command",
        files.len()
    );
}
