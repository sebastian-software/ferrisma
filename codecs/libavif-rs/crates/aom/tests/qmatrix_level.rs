//! Quantization matrix levels at the top of the qindex range.
//!
//! With `enable-chroma-deltaq` the chroma qindex is the frame's plus 2. From
//! frame qindex 254 on, the C original maps that to one level more than
//! `qm-max`. For `qm-max` 15 this is level 16: C reads past its matrix tables
//! and signals level 0. The port uses and signals level 15 (ADR 0059).
#![cfg(all(feature = "encode", feature = "decode"))]

use std::ffi::CString;

use aom::av1::{av1_dx_iface, decoder::types::FrameWorkerData};
use aom::raw::*;

const WIDTH: usize = 66;
const HEIGHT: usize = 35;
const FRAMES: usize = 3;
const CHROMA_DELTA: [(&str, &str); 2] = [("enable-qm", "1"), ("enable-chroma-deltaq", "1")];

#[derive(Clone, Copy, Debug, PartialEq)]
enum Format {
    Mono,
    I420,
    I422,
    I444,
}

#[derive(Clone, Copy, Debug)]
struct Case {
    usage: core::ffi::c_uint,
    format: Format,
    depth: usize,
    quantizer: u32,
    qm_min: u32,
    qm_max: u32,
}

const TOP: Case = Case {
    usage: AOM_USAGE_GOOD_QUALITY,
    format: Format::I420,
    depth: 8,
    quantizer: 63,
    qm_min: 0,
    qm_max: 15,
};

/// The samples of all planes, without the stride padding.
///
/// # Safety
/// `image` must describe readable planes.
unsafe fn samples(image: &aom_image_t, planes: usize) -> Vec<u16> {
    let mut out = Vec::new();
    for plane in 0..planes {
        let width = unsafe { aom_img_plane_width(image, plane as i32) } as usize;
        let height = unsafe { aom_img_plane_height(image, plane as i32) } as usize;
        for y in 0..height {
            // SAFETY: `y` and `x` stay inside the plane.
            unsafe {
                let row = image.planes[plane].offset(y as isize * image.stride[plane] as isize);
                for x in 0..width {
                    out.push(if image.fmt as u32 & AOM_IMG_FMT_HIGHBITDEPTH as u32 != 0 {
                        row.cast::<u16>().add(x).read()
                    } else {
                        u16::from(row.add(x).read())
                    });
                }
            }
        }
    }
    out
}

/// Encodes a few frames, decodes each, requires the decoder to reconstruct the
/// encoder's picture, and returns the signaled Y, U, and V levels per frame.
fn signaled_levels(case: Case, options: &[(&str, &str)]) -> Vec<[i32; 3]> {
    let mut levels = Vec::new();
    let planes = if case.format == Format::Mono { 1 } else { 3 };
    let high = case.depth > 8;
    // SAFETY: the calls follow the libaom headers: both contexts are
    // initialized before use and destroyed at the end, the images outlive
    // their use, and the private decoder state is read between two calls.
    unsafe {
        let iface = aom_codec_av1_cx();
        let mut cfg: aom_codec_enc_cfg_t = core::mem::zeroed();
        assert_eq!(
            aom_codec_enc_config_default(iface, &raw mut cfg, case.usage),
            AOM_CODEC_OK
        );
        cfg.g_w = WIDTH as u32;
        cfg.g_h = HEIGHT as u32;
        cfg.g_threads = 1;
        cfg.g_lag_in_frames = 0;
        cfg.rc_end_usage = AOM_Q;
        cfg.rc_min_quantizer = case.quantizer;
        cfg.rc_max_quantizer = case.quantizer;
        cfg.g_bit_depth = case.depth as aom_bit_depth_t;
        cfg.g_input_bit_depth = case.depth as u32;
        cfg.monochrome = u32::from(case.format == Format::Mono);
        cfg.g_profile = match case.format {
            _ if case.depth == 12 => 2,
            Format::I422 => 2,
            Format::I444 => 1,
            Format::Mono | Format::I420 => 0,
        };
        let flags = if high { AOM_CODEC_USE_HIGHBITDEPTH } else { 0 };
        let mut encoder: aom_codec_ctx_t = core::mem::zeroed();
        assert_eq!(
            aom_codec_enc_init_ver(
                &raw mut encoder,
                iface,
                &raw const cfg,
                flags,
                AOM_ENCODER_ABI_VERSION
            ),
            AOM_CODEC_OK
        );
        let speed = if case.usage == AOM_USAGE_REALTIME { "8" } else { "5" };
        let numbers = [case.quantizer, case.qm_min, case.qm_max].map(|n| n.to_string());
        let fixed = [
            ("cpu-used", speed),
            ("cq-level", numbers[0].as_str()),
        ];
        // `tune` resets the matrix range, so the range comes last.
        let range = [
            ("qm-min", numbers[1].as_str()),
            ("qm-max", numbers[2].as_str()),
        ];
        for (key, value) in fixed.iter().chain(options).chain(&range) {
            let (name, text) = (CString::new(*key).unwrap(), CString::new(*value).unwrap());
            assert_eq!(
                aom_codec_set_option(&raw mut encoder, name.as_ptr(), text.as_ptr()),
                AOM_CODEC_OK,
                "{key}={value}"
            );
        }

        let mut decoder: aom_codec_ctx_t = core::mem::zeroed();
        assert_eq!(
            aom_codec_dec_init_ver(
                &raw mut decoder,
                aom_codec_av1_dx(),
                core::ptr::null(),
                0,
                AOM_DECODER_ABI_VERSION
            ),
            AOM_CODEC_OK
        );

        let mut format = match case.format {
            Format::Mono | Format::I420 => AOM_IMG_FMT_I420,
            Format::I422 => AOM_IMG_FMT_I422,
            Format::I444 => AOM_IMG_FMT_I444,
        };
        if high {
            format |= AOM_IMG_FMT_HIGHBITDEPTH as aom_img_fmt_t;
        }
        let image = aom_img_alloc(
            core::ptr::null_mut(),
            format,
            WIDTH as u32,
            HEIGHT as u32,
            16,
        );
        assert!(!image.is_null());
        (*image).monochrome = i32::from(case.format == Format::Mono);
        for frame in 0..FRAMES {
            for plane in 0..3 {
                for y in 0..aom_img_plane_height(image, plane as i32) as usize {
                    let row =
                        (*image).planes[plane].offset(y as isize * (*image).stride[plane] as isize);
                    for x in 0..aom_img_plane_width(image, plane as i32) as usize {
                        let texture = x * (7 + 6 * plane) + y * 31 + frame * 53 + (x * y) % 61 * 3;
                        let value = if plane < planes { texture % 256 } else { 128 };
                        if high {
                            let value = (value << (case.depth - 8)) as u16;
                            row.cast::<u16>().add(x).write(value);
                        } else {
                            row.add(x).write(value as u8);
                        }
                    }
                }
            }
            assert_eq!(
                aom_codec_encode(&raw mut encoder, image, frame as aom_codec_pts_t, 1, 0),
                AOM_CODEC_OK
            );
            let mut iter: aom_codec_iter_t = core::ptr::null();
            loop {
                let packet = aom_codec_get_cx_data(&raw mut encoder, &raw mut iter);
                if packet.is_null() {
                    break;
                }
                if (*packet).kind != AOM_CODEC_CX_FRAME_PKT {
                    continue;
                }
                let data = (*packet).data.frame;
                assert_eq!(
                    aom_codec_decode(
                        &raw mut decoder,
                        data.buf.cast(),
                        data.sz,
                        core::ptr::null_mut()
                    ),
                    AOM_CODEC_OK
                );
                // The check of `aomenc --test-decode`.
                let mut encoded: aom_image_t = core::mem::zeroed();
                let mut decoded: aom_image_t = core::mem::zeroed();
                for (context, output) in [
                    (&raw mut encoder, &raw mut encoded),
                    (&raw mut decoder, &raw mut decoded),
                ] {
                    assert_eq!(
                        aom_codec_control(context, AV1_GET_NEW_FRAME_IMAGE as i32, output),
                        AOM_CODEC_OK
                    );
                }
                assert!(
                    samples(&encoded, planes) == samples(&decoded, planes),
                    "the decoder reconstructs another picture: {case:?} {options:?} frame {frame}"
                );
                let private = decoder.priv_0.cast::<av1_dx_iface::aom_codec_alg_priv>();
                let worker = (*(*private).frame_worker).data1.cast::<FrameWorkerData>();
                let quant = &raw const (*(*worker).pbi).common.quant_params;
                assert!((*quant).using_qmatrix);
                levels.push([
                    (*quant).qmatrix_level_y,
                    (*quant).qmatrix_level_u,
                    (*quant).qmatrix_level_v,
                ]);
            }
        }
        aom_img_free(image);
        assert_eq!(aom_codec_destroy(&raw mut encoder), AOM_CODEC_OK);
        assert_eq!(aom_codec_destroy(&raw mut decoder), AOM_CODEC_OK);
    }
    assert_eq!(levels.len(), FRAMES);
    levels
}

#[test]
fn chroma_level_past_the_tables_becomes_the_last_level() {
    for usage in [AOM_USAGE_GOOD_QUALITY, AOM_USAGE_REALTIME] {
        for (format, depth) in [
            (Format::Mono, 8),
            (Format::I420, 8),
            (Format::I422, 8),
            (Format::I444, 8),
            (Format::I420, 10),
            (Format::I422, 12),
        ] {
            for qm_min in [0, 15] {
                let case = Case { usage, format, depth, qm_min, ..TOP };
                let levels = signaled_levels(case, &CHROMA_DELTA);
                assert_eq!(levels, [[15; 3]; FRAMES], "{case:?}");
            }
        }
    }
}

#[test]
fn adaptive_quantization_keeps_the_last_level() {
    for option in [
        ("aq-mode", "1"),
        ("aq-mode", "2"),
        ("aq-mode", "3"),
        ("deltaq-mode", "1"),
        ("deltaq-mode", "3"),
        ("enable-tx64", "0"),
    ] {
        let options = [CHROMA_DELTA[0], CHROMA_DELTA[1], option];
        assert_eq!(signaled_levels(TOP, &options), [[15; 3]; FRAMES], "{option:?}");
    }
}

/// These levels are those of the C original.
#[test]
fn levels_inside_the_tables_do_not_change() {
    // One more than `qm-max`, but a valid level.
    let case = Case { qm_max: 14, ..TOP };
    assert_eq!(signaled_levels(case, &CHROMA_DELTA), [[14, 15, 15]; FRAMES]);
    let case = Case { qm_min: 5, qm_max: 9, ..TOP };
    assert_eq!(signaled_levels(case, &CHROMA_DELTA), [[9, 10, 10]; FRAMES]);
    // The next lower quantizer, and the top one without a chroma delta.
    let case = Case { quantizer: 62, ..TOP };
    assert_eq!(signaled_levels(case, &CHROMA_DELTA), [[15; 3]; FRAMES]);
    assert_eq!(signaled_levels(TOP, &CHROMA_DELTA[..1]), [[15; 3]; FRAMES]);
}

/// These levels are those of the C original too. The level functions for still
/// images and for the perceptual tunings limit their result themselves.
#[test]
fn all_intra_and_perceptual_tunings_do_not_change() {
    let case = Case { usage: AOM_USAGE_ALL_INTRA, ..TOP };
    assert_eq!(signaled_levels(case, &CHROMA_DELTA), [[4; 3]; FRAMES]);
    for (format, iq, ssimulacra2) in [
        (Format::I420, [4, 5, 5], [2, 5, 5]),
        (Format::I422, [4, 4, 4], [2, 4, 4]),
        (Format::I444, [4, 2, 2], [2, 2, 2]),
    ] {
        let case = Case { format, ..TOP };
        for (tune, expected) in [("iq", iq), ("ssimulacra2", ssimulacra2)] {
            let options = [("tune", tune), CHROMA_DELTA[0], CHROMA_DELTA[1]];
            assert_eq!(signaled_levels(case, &options), [expected; FRAMES], "{format:?} {tune}");
        }
    }
}
