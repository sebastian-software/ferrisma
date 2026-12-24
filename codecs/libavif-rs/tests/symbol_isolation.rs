//! Linker-level symbol-isolation and collision-resistance tests (issue #497).
//!
//! Default builds of `ferrisma-libavif`, `ferrisma-libaom`, `ferrisma-dav1d`,
//! and `ferrisma-libavif-sharpyuv` export all internal C symbols with a
//! `ferrisma_` prefix rather than unprefixed upstream names.
//!
//! - When `c-abi` is disabled (the default for all Rust dependents), this test
//!   binary defines its own unprefixed C symbols (`avifDecoderCreate`,
//!   `avifVersion`, `dav1d_open`, `dav1d_version`, `aom_codec_version`,
//!   `aom_codec_av1_cx`, `SharpYuvInit`, `SharpYuvGetVersion`) with sentinel
//!   implementations and links them alongside `ferrisma-libavif`. Any leaked
//!   unprefixed symbol from any of the four crates causes a duplicate-symbol
//!   linker error or silent interposition returning a sentinel value instead of
//!   the real codec result.
//! - When `c-abi` is enabled (C oracle, fuzzer, and sanitizer builds), this
//!   test verifies that the unprefixed C ABI symbols resolve directly to the
//!   real port implementations.

use std::ffi::{c_char, c_int, c_void, CStr};

#[cfg(not(feature = "c-abi"))]
mod default_isolation {
    use super::*;

    const DUMMY_AVIF_VERSION: &[u8] = b"DUMMY-COLLISION-AVIF\0";
    const DUMMY_DAV1D_VERSION: &[u8] = b"DUMMY-COLLISION-DAV1D\0";
    const DUMMY_AOM_VERSION: c_int = -999_999;
    const DUMMY_SHARPYUV_VERSION: c_int = -888_888;
    const DUMMY_DAV1D_OPEN_RC: c_int = -777_777;

    #[export_name = "avifDecoderCreate"]
    extern "C" fn colliding_avif_decoder_create() -> *mut c_void {
        core::ptr::null_mut()
    }

    #[export_name = "avifVersion"]
    extern "C" fn colliding_avif_version() -> *const c_char {
        DUMMY_AVIF_VERSION.as_ptr().cast()
    }

    #[export_name = "dav1d_open"]
    extern "C" fn colliding_dav1d_open(_ctx: *mut *mut c_void, _settings: *const c_void) -> c_int {
        DUMMY_DAV1D_OPEN_RC
    }

    #[export_name = "dav1d_version"]
    extern "C" fn colliding_dav1d_version() -> *const c_char {
        DUMMY_DAV1D_VERSION.as_ptr().cast()
    }

    #[export_name = "aom_codec_version"]
    extern "C" fn colliding_aom_codec_version() -> c_int {
        DUMMY_AOM_VERSION
    }

    #[export_name = "aom_codec_av1_cx"]
    extern "C" fn colliding_aom_codec_av1_cx() -> *const c_void {
        core::ptr::null()
    }

    #[export_name = "SharpYuvInit"]
    extern "C" fn colliding_sharpyuv_init(_cpu_info: *const c_void) {}

    #[export_name = "SharpYuvGetVersion"]
    extern "C" fn colliding_sharpyuv_get_version() -> c_int {
        DUMMY_SHARPYUV_VERSION
    }

    #[test]
    fn default_build_coexists_with_unprefixed_c_codec_symbols_without_collision_or_interposition() {
        // 1. Confirm our colliding C symbols are actually linked into this binary.
        let dummy_avif = unsafe { CStr::from_ptr(colliding_avif_version()) }
            .to_str()
            .unwrap();
        assert_eq!(dummy_avif, "DUMMY-COLLISION-AVIF");
        let dummy_dav1d = unsafe { CStr::from_ptr(colliding_dav1d_version()) }
            .to_str()
            .unwrap();
        assert_eq!(dummy_dav1d, "DUMMY-COLLISION-DAV1D");
        assert_eq!(colliding_aom_codec_version(), DUMMY_AOM_VERSION);
        assert_eq!(colliding_sharpyuv_get_version(), DUMMY_SHARPYUV_VERSION);
        assert!(colliding_avif_decoder_create().is_null());
        assert_eq!(
            colliding_dav1d_open(core::ptr::null_mut(), core::ptr::null()),
            DUMMY_DAV1D_OPEN_RC
        );
        assert!(colliding_aom_codec_av1_cx().is_null());
        colliding_sharpyuv_init(core::ptr::null());

        // 2. Confirm the real Rust port APIs bind to their `ferrisma_*` symbols
        //    and are NOT interposed by the colliding unprefixed C definitions.
        let real_avif_version = avif::safe::version();
        assert_ne!(real_avif_version, "DUMMY-COLLISION-AVIF");
        assert!(
            real_avif_version.starts_with("1."),
            "unexpected real libavif version: {real_avif_version}"
        );

        let real_aom_version = unsafe { aom::raw::aom_codec_version() };
        assert_ne!(real_aom_version, DUMMY_AOM_VERSION);
        assert!(
            real_aom_version > 0,
            "unexpected aom version: {real_aom_version}"
        );

        let real_dav1d_version = unsafe { CStr::from_ptr(dav1d::dav1d_version()) }
            .to_str()
            .unwrap();
        assert_ne!(real_dav1d_version, "DUMMY-COLLISION-DAV1D");
        assert!(
            real_dav1d_version.starts_with("1."),
            "unexpected real dav1d version: {real_dav1d_version}"
        );

        let real_sharpyuv_version = unsafe { sharpyuv::SharpYuvGetVersion() };
        assert_ne!(real_sharpyuv_version, DUMMY_SHARPYUV_VERSION);
        assert!(
            real_sharpyuv_version > 0,
            "unexpected sharpyuv version: {real_sharpyuv_version}"
        );

        // 3. Exercise full encode + decode (touching libavif, libaom, dav1d, and SharpYUV)
        //    to verify zero internal symbol interposition across crate boundaries.
        #[cfg(feature = "codec-aom-encode")]
        {
            let mut image = avif::safe::Image::new(8, 8, 8, avif::safe::PixelFormat::Yuv420)
                .expect("allocate 8x8 YUV420 image");
            let mut rgb = avif::safe::RgbImage::new(8, 8, 8, avif::safe::RgbFormat::Rgba)
                .expect("allocate RGBA view");
            for chunk in rgb.pixels_u8_mut().unwrap().chunks_exact_mut(4) {
                chunk.copy_from_slice(&[64, 128, 192, 255]);
            }
            image.from_rgb(&rgb).expect("RGB to YUV conversion");

            let mut encoder = avif::safe::Encoder::new().expect("create encoder");
            encoder
                .set_codec_choice(avif::safe::CodecChoice::Aom)
                .set_max_threads(1)
                .set_speed(avif::safe::SPEED_FASTEST)
                .expect("set speed")
                .set_quality(60)
                .expect("set quality");
            let encoded = encoder.write(&image).expect("encode still AVIF");
            assert!(!encoded.is_empty());

            let mut decoder = avif::safe::Decoder::new().expect("create decoder");
            decoder.set_codec_choice(avif::safe::CodecChoice::Dav1d);
            let decoded = decoder
                .read_memory(&encoded)
                .expect("decode AVIF with dav1d");
            assert_eq!(decoded.width(), 8);
            assert_eq!(decoded.height(), 8);
        }
    }
}

#[cfg(feature = "c-abi")]
mod c_abi_exports {
    use super::*;

    // Force rustc to link `ferrisma-libavif` (and its transitive `aom`,
    // `dav1d`, and `sharpyuv` crates) into this test binary.
    extern crate avif as _;

    extern "C" {
        #[link_name = "avifVersion"]
        fn raw_c_avif_version() -> *const c_char;
        #[link_name = "avifDecoderCreate"]
        fn raw_c_avif_decoder_create() -> *mut c_void;
        #[link_name = "avifDecoderDestroy"]
        fn raw_c_avif_decoder_destroy(decoder: *mut c_void);
        #[link_name = "dav1d_version"]
        fn raw_c_dav1d_version() -> *const c_char;
        #[link_name = "aom_codec_version"]
        fn raw_c_aom_codec_version() -> c_int;
        #[link_name = "SharpYuvGetVersion"]
        fn raw_c_sharpyuv_get_version() -> c_int;
    }

    #[test]
    fn c_abi_feature_exports_unprefixed_c_symbols() {
        let avif_ver = unsafe { CStr::from_ptr(raw_c_avif_version()) }
            .to_str()
            .unwrap();
        assert!(
            avif_ver.starts_with("1."),
            "unexpected avif version: {avif_ver}"
        );

        let dec = unsafe { raw_c_avif_decoder_create() };
        assert!(!dec.is_null(), "avifDecoderCreate returned null");
        unsafe { raw_c_avif_decoder_destroy(dec) };

        let dav1d_ver = unsafe { CStr::from_ptr(raw_c_dav1d_version()) }
            .to_str()
            .unwrap();
        assert!(
            dav1d_ver.starts_with("1."),
            "unexpected dav1d version: {dav1d_ver}"
        );

        assert!(unsafe { raw_c_aom_codec_version() } > 0);
        assert!(unsafe { raw_c_sharpyuv_get_version() } > 0);
    }
}
