//! Builds the original libavif, which the tests compare with the port.
//!
//! It has the original SharpYUV, without SIMD like the port. But the C code calls the codecs of
//! this repository, which have their own comparisons with the originals. So a difference can
//! only come from libavif itself or from SharpYUV.

use std::fmt::Write;
use std::path::PathBuf;
use std::{env, fs};

const UNITS: [&str; 28] = [
    "src/alpha.c",
    "src/avif.c",
    "src/codec_aom.c",
    "src/codec_dav1d.c",
    "src/colr.c",
    "src/colrconvert.c",
    "src/diag.c",
    "src/exif.c",
    "src/gainmap.c",
    "src/io.c",
    "src/mem.c",
    "src/obu.c",
    "src/properties.c",
    "src/rawdata.c",
    "src/read.c",
    "src/reformat.c",
    "src/reformat_libsharpyuv.c",
    "src/reformat_libyuv.c",
    "src/sampletransform.c",
    "src/scale.c",
    "src/stream.c",
    "src/utils.c",
    "src/write.c",
    "third_party/libyuv/source/planar_functions.c",
    "third_party/libyuv/source/row_common.c",
    "third_party/libyuv/source/scale.c",
    "third_party/libyuv/source/scale_any.c",
    "third_party/libyuv/source/scale_common.c",
];

const SHARP_YUV_UNITS: [&str; 7] = [
    "sharpyuv.c",
    "sharpyuv_cpu.c",
    "sharpyuv_csp.c",
    "sharpyuv_dsp.c",
    "sharpyuv_gamma.c",
    "sharpyuv_neon.c",
    "sharpyuv_sse2.c",
];

/// The functions of the codecs that libavif calls. The codecs of this repository export them
/// with a prefix.
const CODEC_FUNCTIONS: &str = "
    aom_codec_av1_cx aom_codec_av1_dx aom_codec_control aom_codec_dec_init_ver
    aom_codec_decode aom_codec_destroy aom_codec_enc_config_default
    aom_codec_enc_config_set aom_codec_enc_init_ver aom_codec_encode
    aom_codec_err_to_string aom_codec_error aom_codec_error_detail aom_codec_get_cx_data
    aom_codec_get_frame aom_codec_peek_stream_info aom_codec_set_option
    aom_codec_version aom_codec_version_str aom_img_alloc aom_img_free
    dav1d_close dav1d_data_unref dav1d_data_wrap dav1d_default_settings dav1d_get_picture
    dav1d_open dav1d_picture_unref dav1d_send_data dav1d_version
";

fn main() {
    let upstream = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").unwrap()).join("../upstream");
    let mut names = String::new();
    for name in CODEC_FUNCTIONS.split_whitespace() {
        writeln!(names, "#define {name} ferrisma_{name}").unwrap();
    }
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let header = out.join("codec_names.h");
    fs::write(&header, names).unwrap();
    // libwebp includes this file, and has no SIMD unless it says so.
    fs::create_dir_all(out.join("src/webp")).unwrap();
    fs::write(out.join("src/webp/config.h"), "#define WEBP_USE_THREAD 1\n").unwrap();

    let mut build = cc::Build::new();
    build
        .warnings(false)
        .define("AVIF_CODEC_AOM", "1")
        .define("AVIF_CODEC_AOM_ENCODE", "1")
        .define("AVIF_CODEC_AOM_DECODE", "1")
        .define("AVIF_CODEC_DAV1D", "1")
        .define("AVIF_LIBSHARPYUV_ENABLED", "1")
        .define("HAVE_CONFIG_H", None)
        .define("NDEBUG", None)
        // Rust does not fuse multiplications and additions either.
        .flag_if_supported("-ffp-contract=off")
        .opt_level(2)
        .include(upstream.join("libavif/include"))
        .include(upstream.join("libavif/third_party/libyuv/include"))
        .include(upstream.join("aom"))
        .include(upstream.join("dav1d/include"))
        .include(upstream.join("libwebp"))
        .include(&out);
    if build.get_compiler().is_like_msvc() {
        build.std("c11").flag(format!("/FI{}", header.display()));
    } else {
        // For `strdup` and the functions with a locale or a time.
        build
            .std("gnu11")
            .define("_GNU_SOURCE", None)
            .flag("-include")
            .flag(&header);
    }
    build
        .files(UNITS.map(|unit| upstream.join("libavif").join(unit)))
        .files(SHARP_YUV_UNITS.map(|unit| upstream.join("libwebp/sharpyuv").join(unit)))
        .file("src/layout.c")
        .compile("avif_original");
    println!("cargo:rerun-if-changed=src/layout.c");
    for directory in ["libavif", "aom/aom", "dav1d/include", "libwebp/sharpyuv"] {
        println!(
            "cargo:rerun-if-changed={}",
            upstream.join(directory).display()
        );
    }
}
