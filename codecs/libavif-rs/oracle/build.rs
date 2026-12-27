//! Builds the original libavif and dav1d, which the tests compare with the ports.
//!
//! They are without SIMD, and so is the original SharpYUV, which is a part of libavif here. But
//! the C code calls the libaom of this repository, which has its own comparison with the
//! original.
//!
//! `ORACLE_DAV1D` can name a static library with the original dav1d and its assembly, which
//! `tools/build_dav1d.py --asm` builds. Then the tests compare with this one.

use std::fmt::Write;
use std::path::{Path, PathBuf};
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

const DAV1D_UNITS: [&str; 25] = [
    "cdf.c",
    "cpu.c",
    "ctx.c",
    "data.c",
    "decode.c",
    "dequant_tables.c",
    "getbits.c",
    "intra_edge.c",
    "itx_1d.c",
    "lf_mask.c",
    "lib.c",
    "log.c",
    "mem.c",
    "msac.c",
    "obu.c",
    "pal.c",
    "picture.c",
    "qm.c",
    "ref.c",
    "refmvs.c",
    "scan.c",
    "tables.c",
    "thread_task.c",
    "warpmv.c",
    "wedge.c",
];

/// They are compiled for 8 bits and for 16 bits.
const DAV1D_SAMPLE_UNITS: [&str; 13] = [
    "cdef_apply_tmpl.c",
    "cdef_tmpl.c",
    "fg_apply_tmpl.c",
    "filmgrain_tmpl.c",
    "ipred_prepare_tmpl.c",
    "ipred_tmpl.c",
    "itx_tmpl.c",
    "lf_apply_tmpl.c",
    "loopfilter_tmpl.c",
    "looprestoration_tmpl.c",
    "lr_apply_tmpl.c",
    "mc_tmpl.c",
    "recon_tmpl.c",
];

/// The configuration of a portable build of dav1d. Names that are missing are 0.
const DAV1D_CONFIG: &str = "
#define CONFIG_8BPC 1
#define CONFIG_16BPC 1
#define CONFIG_LOG 1
#define HAVE_POSIX_MEMALIGN 1
#define HAVE_UNISTD_H 1
#define HAVE_C11_GENERIC 1
#if defined(__linux__)
#define HAVE_DLSYM 1
#define HAVE_PTHREAD_GETAFFINITY_NP 1
#endif
#if defined(__aarch64__)
#define ARCH_AARCH64 1
#elif defined(__x86_64__)
#define ARCH_X86 1
#define ARCH_X86_64 1
#endif
";

/// The functions of libaom that libavif calls. The libaom of this repository exports them with
/// a prefix.
const CODEC_FUNCTIONS: &str = "
    aom_codec_av1_cx aom_codec_av1_dx aom_codec_control aom_codec_dec_init_ver
    aom_codec_decode aom_codec_destroy aom_codec_enc_config_default
    aom_codec_enc_config_set aom_codec_enc_init_ver aom_codec_encode
    aom_codec_err_to_string aom_codec_error aom_codec_error_detail aom_codec_get_cx_data
    aom_codec_get_frame aom_codec_peek_stream_info aom_codec_set_option
    aom_codec_version aom_codec_version_str aom_img_alloc aom_img_free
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
    build_dav1d(&upstream.join("dav1d"), &out);
    println!("cargo:rerun-if-changed=src/layout.c");
    for directory in ["libavif", "aom/aom", "dav1d", "libwebp/sharpyuv"] {
        println!(
            "cargo:rerun-if-changed={}",
            upstream.join(directory).display()
        );
    }
}

fn build_dav1d(source: &Path, out: &Path) {
    let configuration = out.join("dav1d");
    fs::create_dir_all(&configuration).unwrap();
    fs::write(configuration.join("config.h"), DAV1D_CONFIG).unwrap();
    let version = "#define DAV1D_VERSION \"1.5.4\"\n";
    fs::write(configuration.join("vcs_version.h"), version).unwrap();

    let new_build = || {
        let mut build = cc::Build::new();
        build
            .warnings(false)
            .std("gnu11")
            .define("_GNU_SOURCE", None)
            .define("NDEBUG", None)
            .flag_if_supported("-ffp-contract=off")
            .opt_level(2)
            .include(&configuration)
            .include(source)
            .include(source.join("include"))
            .include(source.join("include/dav1d"));
        build
    };
    // The linker needs the user before the library.
    new_build()
        .file("src/dav1d.c")
        .compile("dav1d_original_view");
    println!("cargo:rerun-if-changed=src/dav1d.c");
    println!("cargo:rerun-if-env-changed=ORACLE_DAV1D");
    println!("cargo:rustc-check-cfg=cfg(dav1d_assembly)");
    if let Some(library) = env::var_os("ORACLE_DAV1D") {
        let library = fs::canonicalize(library).unwrap();
        println!("cargo:rerun-if-changed={}", library.display());
        fs::copy(&library, out.join("libdav1d_with_assembly.a")).unwrap();
        println!("cargo:rustc-link-search=native={}", out.display());
        println!("cargo:rustc-link-lib=static=dav1d_with_assembly");
        println!("cargo:rustc-cfg=dav1d_assembly");
        return;
    }
    for bits in ["8", "16"] {
        let directory = out.join(format!("dav1d-{bits}"));
        fs::create_dir_all(&directory).unwrap();
        new_build()
            .define("BITDEPTH", bits)
            .out_dir(&directory)
            .files(DAV1D_SAMPLE_UNITS.map(|unit| source.join("src").join(unit)))
            .compile(&format!("dav1d_original_{bits}"));
    }
    new_build()
        .files(DAV1D_UNITS.map(|unit| source.join("src").join(unit)))
        .compile("dav1d_original");
}
