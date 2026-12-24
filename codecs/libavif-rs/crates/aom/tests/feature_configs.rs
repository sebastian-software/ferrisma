//! Integration tests validating `ferrisma-libaom` under encode-only,
//! decode-only, and combined feature configurations (issue #152).

use std::ffi::CStr;

use aom::raw::*;

#[test]
fn version_and_build_config_are_always_available() {
    // SAFETY: `aom_codec_version`, `aom_codec_version_str`, and
    // `aom_codec_build_config` return process-lifetime values with no inputs.
    unsafe {
        assert!(aom_codec_version() > 0);
        let version = CStr::from_ptr(aom_codec_version_str())
            .to_str()
            .expect("UTF-8 version string");
        assert!(!version.is_empty());
        let config = CStr::from_ptr(aom_codec_build_config())
            .to_str()
            .expect("UTF-8 build config");
        assert!(!config.is_empty());
    }
}

#[cfg(feature = "encode")]
#[test]
fn encode_interface_initializes_and_emits_frame_packet() {
    // SAFETY: All libaom structs are zero-initialized per header contract,
    // pointers remain valid for the duration of each call, and every allocated
    // resource is freed before return.
    unsafe {
        let iface = aom_codec_av1_cx();
        assert!(!iface.is_null());
        let caps = aom_codec_get_caps(iface);
        assert_ne!(caps & AOM_CODEC_CAP_ENCODER, 0);
        assert_eq!(caps & AOM_CODEC_CAP_DECODER, 0);

        let mut cfg: aom_codec_enc_cfg_t = core::mem::zeroed();
        assert_eq!(
            aom_codec_enc_config_default(iface, &raw mut cfg, AOM_USAGE_ALL_INTRA),
            AOM_CODEC_OK
        );
        cfg.g_w = 16;
        cfg.g_h = 16;
        cfg.g_limit = 1;
        cfg.g_lag_in_frames = 0;

        let mut ctx: aom_codec_ctx_t = core::mem::zeroed();
        assert_eq!(
            aom_codec_enc_init_ver(&raw mut ctx, iface, &raw const cfg, 0, AOM_ENCODER_ABI_VERSION),
            AOM_CODEC_OK
        );

        let img = aom_img_alloc(core::ptr::null_mut(), AOM_IMG_FMT_I420, 16, 16, 16);
        assert!(!img.is_null());
        for y in 0..16usize {
            let row = (*img).planes[0].add(y * (*img).stride[0] as usize);
            core::ptr::write_bytes(row, 128, 16);
        }
        for plane in [1usize, 2usize] {
            for y in 0..8usize {
                let row = (*img).planes[plane].add(y * (*img).stride[plane] as usize);
                core::ptr::write_bytes(row, 128, 8);
            }
        }

        let mut packet_bytes = 0usize;
        assert_eq!(aom_codec_encode(&raw mut ctx, img, 0, 1, 0), AOM_CODEC_OK);
        let mut iter: aom_codec_iter_t = core::ptr::null();
        loop {
            let pkt = aom_codec_get_cx_data(&raw mut ctx, &raw mut iter);
            if pkt.is_null() {
                break;
            }
            if (*pkt).kind == AOM_CODEC_CX_FRAME_PKT {
                packet_bytes += (*pkt).data.frame.sz;
            }
        }
        assert_eq!(
            aom_codec_encode(&raw mut ctx, core::ptr::null(), -1, 0, 0),
            AOM_CODEC_OK
        );
        let mut flush_iter: aom_codec_iter_t = core::ptr::null();
        loop {
            let pkt = aom_codec_get_cx_data(&raw mut ctx, &raw mut flush_iter);
            if pkt.is_null() {
                break;
            }
            if (*pkt).kind == AOM_CODEC_CX_FRAME_PKT {
                packet_bytes += (*pkt).data.frame.sz;
            }
        }
        assert!(packet_bytes > 0, "expected non-empty encoded AV1 frame");

        aom_img_free(img);
        assert_eq!(aom_codec_destroy(&raw mut ctx), AOM_CODEC_OK);
    }
}

#[cfg(feature = "decode")]
#[test]
fn decode_interface_initializes_and_reports_decoder_caps() {
    // SAFETY: Zero-initialized `aom_codec_dec_cfg_t` and `aom_codec_ctx_t`
    // satisfy `aom_codec_dec_init_ver`, and `ctx` is destroyed before return.
    unsafe {
        let iface = aom_codec_av1_dx();
        assert!(!iface.is_null());
        let caps = aom_codec_get_caps(iface);
        assert_ne!(caps & AOM_CODEC_CAP_DECODER, 0);
        assert_eq!(caps & AOM_CODEC_CAP_ENCODER, 0);

        let mut cfg: aom_codec_dec_cfg_t = core::mem::zeroed();
        cfg.threads = 1;
        cfg.allow_lowbitdepth = 1;
        let mut ctx: aom_codec_ctx_t = core::mem::zeroed();
        assert_eq!(
            aom_codec_dec_init_ver(&raw mut ctx, iface, &raw const cfg, 0, AOM_DECODER_ABI_VERSION),
            AOM_CODEC_OK
        );
        assert_eq!(aom_codec_destroy(&raw mut ctx), AOM_CODEC_OK);
    }
}

#[cfg(all(feature = "encode", feature = "decode"))]
#[test]
fn combined_encode_then_decode_roundtrip() {
    // SAFETY: All libaom encoder/decoder contexts and images are created, used
    // within valid lifetimes, and destroyed before return.
    unsafe {
        let enc_iface = aom_codec_av1_cx();
        let mut enc_cfg: aom_codec_enc_cfg_t = core::mem::zeroed();
        assert_eq!(
            aom_codec_enc_config_default(enc_iface, &raw mut enc_cfg, AOM_USAGE_ALL_INTRA),
            AOM_CODEC_OK
        );
        enc_cfg.g_w = 16;
        enc_cfg.g_h = 16;
        enc_cfg.g_limit = 1;
        enc_cfg.g_lag_in_frames = 0;

        let mut enc_ctx: aom_codec_ctx_t = core::mem::zeroed();
        assert_eq!(
            aom_codec_enc_init_ver(
                &raw mut enc_ctx,
                enc_iface,
                &raw const enc_cfg,
                0,
                AOM_ENCODER_ABI_VERSION,
            ),
            AOM_CODEC_OK
        );

        let img = aom_img_alloc(core::ptr::null_mut(), AOM_IMG_FMT_I420, 16, 16, 16);
        assert!(!img.is_null());
        for y in 0..16usize {
            core::ptr::write_bytes((*img).planes[0].add(y * (*img).stride[0] as usize), 200, 16);
        }
        for plane in [1usize, 2usize] {
            for y in 0..8usize {
                core::ptr::write_bytes(
                    (*img).planes[plane].add(y * (*img).stride[plane] as usize),
                    128,
                    8,
                );
            }
        }

        let mut bitstream = Vec::new();
        assert_eq!(aom_codec_encode(&raw mut enc_ctx, img, 0, 1, 0), AOM_CODEC_OK);
        let mut iter: aom_codec_iter_t = core::ptr::null();
        loop {
            let pkt = aom_codec_get_cx_data(&raw mut enc_ctx, &raw mut iter);
            if pkt.is_null() {
                break;
            }
            if (*pkt).kind == AOM_CODEC_CX_FRAME_PKT {
                let bytes = core::slice::from_raw_parts(
                    (*pkt).data.frame.buf.cast::<u8>(),
                    (*pkt).data.frame.sz,
                );
                bitstream.extend_from_slice(bytes);
            }
        }
        assert_eq!(
            aom_codec_encode(&raw mut enc_ctx, core::ptr::null(), -1, 0, 0),
            AOM_CODEC_OK
        );
        let mut flush_iter: aom_codec_iter_t = core::ptr::null();
        loop {
            let pkt = aom_codec_get_cx_data(&raw mut enc_ctx, &raw mut flush_iter);
            if pkt.is_null() {
                break;
            }
            if (*pkt).kind == AOM_CODEC_CX_FRAME_PKT {
                let bytes = core::slice::from_raw_parts(
                    (*pkt).data.frame.buf.cast::<u8>(),
                    (*pkt).data.frame.sz,
                );
                bitstream.extend_from_slice(bytes);
            }
        }
        assert!(!bitstream.is_empty());
        aom_img_free(img);
        assert_eq!(aom_codec_destroy(&raw mut enc_ctx), AOM_CODEC_OK);

        let dec_iface = aom_codec_av1_dx();
        let mut dec_cfg: aom_codec_dec_cfg_t = core::mem::zeroed();
        dec_cfg.threads = 1;
        dec_cfg.allow_lowbitdepth = 1;
        let mut dec_ctx: aom_codec_ctx_t = core::mem::zeroed();
        assert_eq!(
            aom_codec_dec_init_ver(
                &raw mut dec_ctx,
                dec_iface,
                &raw const dec_cfg,
                0,
                AOM_DECODER_ABI_VERSION,
            ),
            AOM_CODEC_OK
        );
        assert_eq!(
            aom_codec_decode(
                &raw mut dec_ctx,
                bitstream.as_ptr(),
                bitstream.len(),
                core::ptr::null_mut(),
            ),
            AOM_CODEC_OK
        );
        let mut dec_iter: aom_codec_iter_t = core::ptr::null();
        let decoded = aom_codec_get_frame(&raw mut dec_ctx, &raw mut dec_iter);
        assert!(!decoded.is_null());
        assert_eq!((*decoded).d_w, 16);
        assert_eq!((*decoded).d_h, 16);
        assert_eq!(aom_codec_destroy(&raw mut dec_ctx), AOM_CODEC_OK);
    }
}

#[test]
fn interface_tables_are_the_ones_the_functions_return() {
    #[cfg(feature = "encode")]
    assert_eq!(aom_codec_av1_cx(), &raw const aom_codec_av1_cx_algo);
    #[cfg(feature = "decode")]
    assert_eq!(aom_codec_av1_dx(), &raw const aom_codec_av1_dx_algo);
}

/// Compiles against the types of the public headers, as a caller outside the crate does.
#[cfg(feature = "encode")]
#[test]
fn control_argument_types_follow_the_public_headers() {
    let cpu_used: aom_codec_control_type_AOME_SET_CPUUSED = 6_i32;
    let cq_level: aom_codec_control_type_AOME_SET_CQ_LEVEL = 30_u32;
    let path: aom_codec_control_type_AV1E_SET_FILM_GRAIN_TABLE = c"grain.tbl".as_ptr();
    let partition: aom_codec_control_type_AV1E_SET_EXTERNAL_PARTITION =
        core::ptr::null_mut::<aom_ext_part_funcs_t>();
    let rate_control: aom_codec_control_type_AV1E_SET_EXTERNAL_RATE_CONTROL =
        core::ptr::null_mut::<aom_rc_funcs_t>();
    assert_eq!((cpu_used, cq_level), (6, 30));
    assert!(!path.is_null() && partition.is_null() && rate_control.is_null());
}
