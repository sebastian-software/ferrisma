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

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::path::Path;
use std::process::Command;

use conformance::{
    CpuQueryGuard, md5_hex, write_16b_as_pgm, write_alpha_plane, write_bmp, write_pam, write_pgm,
    write_ppm, write_tiff, write_yuv,
};
use oracle::Oracle;
use webp::dec::idec_dec::{webp_i_decode, webp_i_update};
use webp::dec::vp8_dec::webp_get_decoder_version;
use webp::dec::webp_dec::webp_decode;
use webp::webp::decode::{
    WEBP_CSP_MODE, WebPDecBufferPlanes, WebPDecoderConfig, WebPRGBABuffer, WebPYUVABuffer,
    webp_get_features, webp_init_decoder_config,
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
                // Match `examples/dwebp.c` AllocateExternalBuffer: +3 on Y/A, +13 on UV.
                let y_stride = w + 3;
                let uv_w = w.div_ceil(2);
                let uv_h = h.div_ceil(2);
                let uv_stride = uv_w + 13;
                let y_size = y_stride * h;
                let uv_size = uv_stride * uv_h;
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

/// `(width, height, has_alpha, has_animation, format)` for one image chunk.
type ChunkFeatures = (i32, i32, i32, i32, i32);

/// Extracts `(offset, length, reported_features)` for every `Chunk VP8 ` or
/// `Chunk VP8L` block printed by `webpinfo` so we can verify Rust's
/// `webp_get_features` on each individual chunk slice.
fn parse_webpinfo_image_chunks(stdout: &str) -> Vec<(usize, usize, Option<ChunkFeatures>)> {
    let lines: Vec<&str> = stdout.lines().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        let line = lines[i];
        let trimmed = line.trim_start();
        if (trimmed.starts_with("Chunk VP8  at offset")
            || trimmed.starts_with("Chunk VP8L at offset"))
            && let Some(rest) = trimmed.split("at offset").nth(1)
            && let Some((off_s, len_s)) = rest.split_once(", length")
            && let (Ok(off), Ok(len)) =
                (off_s.trim().parse::<usize>(), len_s.trim().parse::<usize>())
        {
            let mut width = None;
            let mut height = None;
            let mut alpha = None;
            let mut anim = None;
            let mut format = None;
            let mut j = i + 1;
            while j < lines.len() && lines[j].starts_with("  ") {
                let s = lines[j].trim();
                if let Some(v) = s.strip_prefix("Width:") {
                    width = v.trim().parse().ok();
                } else if let Some(v) = s.strip_prefix("Height:") {
                    height = v.trim().parse().ok();
                } else if let Some(v) = s.strip_prefix("Alpha:") {
                    alpha = v.trim().parse().ok();
                } else if let Some(v) = s.strip_prefix("Animation:") {
                    anim = v.trim().parse().ok();
                } else if let Some(v) = s.strip_prefix("Format:")
                    && let Some((_, num_part)) = v.rsplit_once('(')
                    && let Some(num) = num_part.strip_suffix(')')
                {
                    format = num.trim().parse().ok();
                }
                j += 1;
            }
            let parsed = match (width, height, alpha, anim, format) {
                (Some(w), Some(h), Some(a), Some(an), Some(fmt)) => Some((w, h, a, an, fmt)),
                _ => None,
            };
            out.push((off, len, parsed));
            i = j;
            continue;
        }
        i += 1;
    }
    out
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

    // Run `webpinfo` across all five modes (`[]`, `-diag`, `-summary`,
    // `-bitstream_info`, `-quiet`) on every full and truncated file, verifying
    // chunk-level `webp_get_features` on every individual VP8/VP8L chunk.
    let mut mode_runs = 0usize;
    let mut chunk_checks = 0usize;
    let mut saw_lossy_alpha1_chunk_split = false;
    for (file_path, data) in &webpinfo_files {
        let file_str = file_path.to_str().unwrap();
        let mut base_exit = None;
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
            let stdout = String::from_utf8_lossy(&output.stdout);
            if options.is_empty() {
                base_exit = output.status.code();
                for (off, len, reported) in parse_webpinfo_image_chunks(&stdout) {
                    if off + len <= data.len() {
                        let mut f = webp::webp::decode::WebPBitstreamFeatures::default();
                        let rust_res = webp_get_features(&data[off..off + len], &mut f);
                        match reported {
                            Some(expected_tuple) => {
                                assert!(
                                    rust_res.is_ok(),
                                    "{test}: chunk at {off}..{} in {file_str} failed in Rust",
                                    off + len
                                );
                                assert_eq!(
                                    (f.width, f.height, f.has_alpha, f.has_animation, f.format),
                                    expected_tuple,
                                    "{test}: chunk features mismatch at {off} in {file_str}"
                                );
                                if file_path
                                    .file_name()
                                    .is_some_and(|n| n == "lossy_alpha1.webp")
                                {
                                    let mut whole =
                                        webp::webp::decode::WebPBitstreamFeatures::default();
                                    webp_get_features(data, &mut whole).unwrap();
                                    assert_eq!(whole.has_alpha, 1);
                                    assert_eq!(f.has_alpha, 0);
                                    saw_lossy_alpha1_chunk_split = true;
                                }
                            }
                            None => {
                                // Only assert Rust error if webpinfo itself reported a bitstream error.
                                if stdout.contains("VP8/VP8L bitstream error") {
                                    assert!(
                                        rust_res.is_err(),
                                        "{test}: chunk at {off} in {file_str} succeeded in Rust but failed in webpinfo"
                                    );
                                }
                            }
                        }
                        chunk_checks += 1;
                    }
                }
            } else {
                // Exit status is consistent across reporting modes.
                assert_eq!(
                    output.status.code(),
                    base_exit,
                    "{test}: webpinfo {options:?} exit status disagrees with default on {file_str}"
                );
                if *options == ["-quiet"] && output.status.success() {
                    assert!(
                        stdout.is_empty(),
                        "{test}: webpinfo -quiet produced stdout on valid {file_str}: {stdout}"
                    );
                }
            }
            mode_runs += 1;
        }
    }
    let _ = std::fs::remove_dir_all(&scratch);
    assert!(
        saw_lossy_alpha1_chunk_split,
        "{test}: expected lossy_alpha1 chunk check"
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
        "{test}: {} files, {mode_runs} webpinfo mode runs, {chunk_checks} chunk-level feature checks",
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
