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
use webp::dec::webp_dec::webp_decode;
use webp::webp::decode::{
    WEBP_CSP_MODE, WebPDecBufferPlanes, WebPDecoderConfig, WebPRGBABuffer, WebPYUVABuffer,
    webp_get_features, webp_init_decoder_config,
};
use webp::webp::types::{PlaneOffset, PlaneStorage};
use wp12_support::{Geometry, Options, compare, consistent_cut, geometry_for};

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
                let stride = w * 2;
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
                let y_size = w * h;
                let uv_w = w.div_ceil(2);
                let uv_h = h.div_ceil(2);
                let uv_size = uv_w * uv_h;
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
                    y_stride: w as i32,
                    u_stride: uv_w as i32,
                    v_stride: uv_w as i32,
                    a_stride: if with_a { w as i32 } else { 0 },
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
                        let g = geometry_for(*mode, w, h, 0, false);
                        if *external_memory >= 2 { g.slow() } else { g }
                    } else {
                        Geometry::default()
                    };
                    let g_token = geometry.token();
                    if *incremental {
                        let line = format!(
                            "incr {} -1 4096 0 fconfig {mode} {opts_token} {g_token}\n",
                            path.display()
                        );
                        write!(probe_expected, "> {line}").unwrap();
                        wp12_support::incremental(
                            &mut probe_expected,
                            &data,
                            4096,
                            0,
                            "fconfig",
                            *mode,
                            opts,
                            &geometry,
                        );
                        probe_cmds.push(line);
                    } else {
                        let line = format!(
                            "decode {} -1 {mode} {opts_token} {g_token}\n",
                            path.display()
                        );
                        write!(probe_expected, "> {line}").unwrap();
                        wp12_support::decode(&mut probe_expected, &data, *mode, opts, &geometry);
                        probe_cmds.push(line);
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
        // rgbA (7), bgrA (8), Argb (9), rgbA_4444 (10), RGBA (1)
        for mode in [7u32, 8, 9, 10, 1] {
            let geometry: Geometry = geometry_for(mode, f.width, f.height, 0, false).slow();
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

                let inc_line = format!(
                    "incr {} -1 4096 0 fconfig {mode} {none_token} {g_token}\n",
                    input_path.display()
                );
                write!(expected, "> {inc_line}").unwrap();
                wp12_support::incremental(
                    &mut expected,
                    input_bytes,
                    4096,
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

#[test]
fn truncated_vectors_features_and_demux_match_the_oracle() {
    let test = "truncated_vectors_features_and_demux_match_the_oracle";
    let Some(oracle) = Oracle::locate(test) else {
        return;
    };
    let _guard = CpuQueryGuard::builtin();
    let mut feat_cmds = Vec::new();
    let mut feat_expected = String::new();
    let mut demux_cmds = String::new();
    let mut demux_expected = String::new();
    let mut files = 0usize;

    for (idx, path) in oracle::test_vectors().iter().enumerate() {
        let data = std::fs::read(path).unwrap();
        let line = format!("features {} -1\n", path.display());
        write!(feat_expected, "> {line}").unwrap();
        wp12_support::features(&mut feat_expected, &data);
        feat_cmds.push(line);

        writeln!(demux_cmds, "file {} 0 {} 0", path.display(), data.len()).unwrap();
        demux_expected.push_str(&wp8_support::report(&data, false));
        files += 1;

        if idx % 3 == 0 {
            for cut in [12, 21, 34, data.len() / 2] {
                if cut < data.len() {
                    let line = format!("features {} {cut}\n", path.display());
                    write!(feat_expected, "> {line}").unwrap();
                    wp12_support::features(&mut feat_expected, &data[..cut]);
                    feat_cmds.push(line);

                    writeln!(demux_cmds, "file {} 0 {cut} 0", path.display()).unwrap();
                    demux_expected.push_str(&wp8_support::report(&data[..cut], false));
                    files += 1;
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
    assert!(files > 250);
}
