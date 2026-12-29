//! Builds the original libavif, dav1d, and libaom, which the tests compare with the ports.
//!
//! By default all three originals are built as portable C without SIMD, and so is the original
//! SharpYUV, which is a part of libavif here.
//!
//! `ORACLE_DAV1D` can name a static library with the original dav1d and its assembly, which
//! `tools/build_dav1d.py --asm` builds. `ORACLE_AOM` can name a static library with the
//! original libaom and its native SIMD, which `tools/build_aom.py --library-only --simd ...`
//! builds. Then the tests compare with those libraries.

use std::path::{Path, PathBuf};
use std::process::Command;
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

/// The 163 upstream C units of portable libaom 3.15.2 (without VMAF tuning).
const AOM_UNITS: [&str; 163] = [
    "aom_dsp/aom_dsp_rtcd.c",
    "aom_scale/aom_scale_rtcd.c",
    "av1/common/av1_rtcd.c",
    "aom/src/aom_codec.c",
    "aom/src/aom_decoder.c",
    "aom/src/aom_encoder.c",
    "aom/src/aom_image.c",
    "aom/src/aom_integer.c",
    "aom_dsp/aom_convolve.c",
    "aom_dsp/bitreader_buffer.c",
    "aom_dsp/bitwriter_buffer.c",
    "aom_dsp/blend_a64_hmask.c",
    "aom_dsp/blend_a64_mask.c",
    "aom_dsp/blend_a64_vmask.c",
    "aom_dsp/entcode.c",
    "aom_dsp/intrapred.c",
    "aom_dsp/loopfilter.c",
    "aom_dsp/odintrin.c",
    "aom_dsp/binary_codes_reader.c",
    "aom_dsp/bitreader.c",
    "aom_dsp/entdec.c",
    "aom_dsp/avg.c",
    "aom_dsp/bitwriter.c",
    "aom_dsp/blk_sse_sum.c",
    "aom_dsp/entenc.c",
    "aom_dsp/fft.c",
    "aom_dsp/fwd_txfm.c",
    "aom_dsp/psnr.c",
    "aom_dsp/quantize.c",
    "aom_dsp/sad.c",
    "aom_dsp/sad_av1.c",
    "aom_dsp/subtract.c",
    "aom_dsp/sse.c",
    "aom_dsp/ssim.c",
    "aom_dsp/sum_squares.c",
    "aom_dsp/variance.c",
    "aom_dsp/pyramid.c",
    "aom_dsp/binary_codes_writer.c",
    "aom_dsp/flow_estimation/corner_detect.c",
    "aom_dsp/flow_estimation/corner_match.c",
    "aom_dsp/flow_estimation/disflow.c",
    "aom_dsp/flow_estimation/flow_estimation.c",
    "aom_dsp/grain_table.c",
    "aom_dsp/noise_model.c",
    "aom_dsp/noise_util.c",
    "aom_dsp/flow_estimation/ransac.c",
    "aom_mem/aom_mem.c",
    "aom_util/aom_thread.c",
    "aom_scale/generic/yv12config.c",
    "aom_scale/generic/yv12extend.c",
    "common/args_helper.c",
    "av1/arg_defs.c",
    "av1/common/alloccommon.c",
    "av1/common/av1_inv_txfm1d.c",
    "av1/common/av1_inv_txfm2d.c",
    "av1/common/av1_loopfilter.c",
    "av1/common/av1_txfm.c",
    "av1/common/blockd.c",
    "av1/common/cdef.c",
    "av1/common/cdef_block.c",
    "av1/common/cfl.c",
    "av1/common/common_data.c",
    "av1/common/convolve.c",
    "av1/common/debugmodes.c",
    "av1/common/entropy.c",
    "av1/common/entropymode.c",
    "av1/common/entropymv.c",
    "av1/common/frame_buffers.c",
    "av1/common/idct.c",
    "av1/common/mvref_common.c",
    "av1/common/obu_util.c",
    "av1/common/pred_common.c",
    "av1/common/quant_common.c",
    "av1/common/reconinter.c",
    "av1/common/reconintra.c",
    "av1/common/resize.c",
    "av1/common/restoration.c",
    "av1/common/scale.c",
    "av1/common/scan.c",
    "av1/common/seg_common.c",
    "av1/common/thread_common.c",
    "av1/common/tile_common.c",
    "av1/common/timing.c",
    "av1/common/txb_common.c",
    "av1/common/warped_motion.c",
    "av1/av1_dx_iface.c",
    "av1/decoder/decodeframe.c",
    "av1/decoder/decodemv.c",
    "av1/decoder/decoder.c",
    "av1/decoder/decodetxb.c",
    "av1/decoder/detokenize.c",
    "av1/decoder/grain_synthesis.c",
    "av1/decoder/obu.c",
    "av1/av1_cx_iface.c",
    "av1/encoder/aq_complexity.c",
    "av1/encoder/aq_cyclicrefresh.c",
    "av1/encoder/aq_variance.c",
    "av1/encoder/allintra_vis.c",
    "av1/encoder/av1_ext_ratectrl.c",
    "av1/encoder/av1_fwd_txfm1d.c",
    "av1/encoder/av1_fwd_txfm2d.c",
    "av1/encoder/av1_quantize.c",
    "av1/encoder/bitstream.c",
    "av1/encoder/cnn.c",
    "av1/encoder/compound_type.c",
    "av1/encoder/context_tree.c",
    "av1/encoder/cost.c",
    "av1/encoder/encodeframe.c",
    "av1/encoder/encodeframe_utils.c",
    "av1/encoder/encodemb.c",
    "av1/encoder/encodemv.c",
    "av1/encoder/encode_strategy.c",
    "av1/encoder/encoder.c",
    "av1/encoder/encoder_utils.c",
    "av1/encoder/encodetxb.c",
    "av1/encoder/ethread.c",
    "av1/encoder/extend.c",
    "av1/encoder/external_partition.c",
    "av1/encoder/firstpass.c",
    "av1/encoder/global_motion.c",
    "av1/encoder/global_motion_facade.c",
    "av1/encoder/gop_structure.c",
    "av1/encoder/hash.c",
    "av1/encoder/hash_motion.c",
    "av1/encoder/hybrid_fwd_txfm.c",
    "av1/encoder/interp_search.c",
    "av1/encoder/level.c",
    "av1/encoder/lookahead.c",
    "av1/encoder/mcomp.c",
    "av1/encoder/ml.c",
    "av1/encoder/motion_search_facade.c",
    "av1/encoder/mv_prec.c",
    "av1/encoder/palette.c",
    "av1/encoder/partition_search.c",
    "av1/encoder/partition_strategy.c",
    "av1/encoder/pass2_strategy.c",
    "av1/encoder/pickcdef.c",
    "av1/encoder/picklpf.c",
    "av1/encoder/pickrst.c",
    "av1/encoder/ratectrl.c",
    "av1/encoder/rd.c",
    "av1/encoder/rdopt.c",
    "av1/encoder/nonrd_pickmode.c",
    "av1/encoder/nonrd_opt.c",
    "av1/encoder/reconinter_enc.c",
    "av1/encoder/segmentation.c",
    "av1/encoder/speed_features.c",
    "av1/encoder/superres_scale.c",
    "av1/encoder/svc_layercontext.c",
    "av1/encoder/temporal_filter.c",
    "av1/encoder/tokenize.c",
    "av1/encoder/tpl_model.c",
    "av1/encoder/tx_search.c",
    "av1/encoder/txb_rdopt.c",
    "av1/encoder/intra_mode_search.c",
    "av1/encoder/wedge_utils.c",
    "av1/encoder/var_based_part.c",
    "av1/encoder/av1_noise_estimate.c",
    "third_party/fastfeat/fast.c",
    "third_party/fastfeat/fast_9.c",
    "third_party/fastfeat/nonmax.c",
    "third_party/vector/vector.c",
    "av1/encoder/dwt.c",
];

const AOM_VERSION_HEADER: &str = "\
#ifndef AOM_VERSION_H_
#define AOM_VERSION_H_
#define VERSION_MAJOR 3
#define VERSION_MINOR 15
#define VERSION_PATCH 2
#define VERSION_EXTRA \"\"
#define VERSION_PACKED ((VERSION_MAJOR << 16) | (VERSION_MINOR << 8) | (VERSION_PATCH))
#define VERSION_STRING_NOSP \"v3.15.2\"
#define VERSION_STRING \" v3.15.2\"
#endif
";

const AOM_CONFIG_C: &str = "\
#include \"aom/aom_codec.h\"
static const char* const cfg = \"oracle portable generic\";
const char *aom_codec_build_config(void) { return cfg; }
";

fn aom_config_header() -> String {
    let linux = env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("linux");
    let pic = u8::from(linux);
    let fexcept = u8::from(linux);
    format!(
        "\
#ifndef AOM_CONFIG_H_
#define AOM_CONFIG_H_
#define AOM_ARCH_AARCH64 0
#define AOM_ARCH_ARM 0
#define AOM_ARCH_PPC 0
#define AOM_ARCH_RISCV 0
#define AOM_ARCH_X86 0
#define AOM_ARCH_X86_64 0
#define CONFIG_ACCOUNTING 0
#define CONFIG_ANALYZER 0
#define CONFIG_AV1_DECODER 1
#define CONFIG_AV1_ENCODER 1
#define CONFIG_AV1_HIGHBITDEPTH 1
#define CONFIG_AV1_TEMPORAL_DENOISING 0
#define CONFIG_BIG_ENDIAN 0
#define CONFIG_BITRATE_ACCURACY 0
#define CONFIG_BITRATE_ACCURACY_BL 0
#define CONFIG_BITSTREAM_DEBUG 0
#define CONFIG_COEFFICIENT_RANGE_CHECKING 0
#define CONFIG_COLLECT_COMPONENT_TIMING 0
#define CONFIG_COLLECT_PARTITION_STATS 0
#define CONFIG_COLLECT_RD_STATS 0
#define CONFIG_CWG_C013 0
#define CONFIG_CWG_E050 0
#define CONFIG_DEBUG 0
#define CONFIG_DENOISE 1
#define CONFIG_DISABLE_FULL_PIXEL_SPLIT_8X8 1
#define CONFIG_ENTROPY_STATS 0
#define CONFIG_EXCLUDE_SIMD_MISMATCH 0
#define CONFIG_FPMT_TEST 0
#define CONFIG_GCC 1
#define CONFIG_GCOV 0
#define CONFIG_GPROF 0
#define CONFIG_HIGHWAY 0
#define CONFIG_INSPECTION 0
#define CONFIG_INTERNAL_STATS 0
#define CONFIG_INTER_STATS_ONLY 0
#define CONFIG_LIBVMAF_PSNR_PEAK 1
#define CONFIG_LIBYUV 1
#define CONFIG_MAX_DECODE_PROFILE 2
#define CONFIG_MISMATCH_DEBUG 0
#define CONFIG_MULTITHREAD 1
#define CONFIG_NN_V2 0
#define CONFIG_NORMAL_TILE_MODE 0
#define CONFIG_OPTICAL_FLOW_API 0
#define CONFIG_OS_SUPPORT 1
#define CONFIG_OUTPUT_FRAME_SIZE 0
#define CONFIG_PARTITION_SEARCH_ORDER 0
#define CONFIG_PIC {pic}
#define CONFIG_QUANT_MATRIX 1
#define CONFIG_RATECTRL_LOG 0
#define CONFIG_RD_COMMAND 0
#define CONFIG_RD_DEBUG 0
#define CONFIG_REALTIME_ONLY 0
#define CONFIG_RT_ML_PARTITIONING 0
#define CONFIG_RUNTIME_CPU_DETECT 1
#define CONFIG_SALIENCY_MAP 0
#define CONFIG_SHARED 0
#define CONFIG_SIZE_LIMIT 0
#define CONFIG_SPEED_STATS 0
#define CONFIG_TFLITE 0
#define CONFIG_THREE_PASS 0
#define CONFIG_TUNE_BUTTERAUGLI 0
#define CONFIG_TUNE_VMAF 0
#define CONFIG_WEBM_IO 1
#define DECODE_HEIGHT_LIMIT 0
#define DECODE_WIDTH_LIMIT 0
#define FORCE_HIGHBITDEPTH_DECODING 0
#define HAVE_ARM_CRC32 0
#define HAVE_AVX 0
#define HAVE_AVX2 0
#define HAVE_AVX512 0
#define HAVE_FEXCEPT {fexcept}
#define HAVE_MMX 0
#define HAVE_NEON 0
#define HAVE_NEON_DOTPROD 0
#define HAVE_NEON_I8MM 0
#define HAVE_PTHREAD_H 1
#define HAVE_PTHREAD_SETNAME_NP 1
#define HAVE_RVV 0
#define HAVE_SSE 0
#define HAVE_SSE2 0
#define HAVE_SSE3 0
#define HAVE_SSE4_1 0
#define HAVE_SSE4_2 0
#define HAVE_SSSE3 0
#define HAVE_SVE 0
#define HAVE_SVE2 0
#define HAVE_UNISTD_H 1
#define HAVE_VSX 0
#define HAVE_WXWIDGETS 0
#define STATIC_LINK_JXL 0
#endif
"
    )
}

fn main() {
    let upstream = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").unwrap()).join("../upstream");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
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
        build.std("c11");
    } else {
        // For `strdup` and the functions with a locale or a time.
        build.std("gnu11").define("_GNU_SOURCE", None);
    }
    build
        .files(UNITS.map(|unit| upstream.join("libavif").join(unit)))
        .files(SHARP_YUV_UNITS.map(|unit| upstream.join("libwebp/sharpyuv").join(unit)))
        .file("src/layout.c")
        .compile("avif_original");
    build_dav1d(&upstream.join("dav1d"), &out);
    build_aom(&upstream.join("aom"), &out);
    println!("cargo:rerun-if-changed=src/layout.c");
    for directory in ["libavif", "aom", "dav1d", "libwebp/sharpyuv"] {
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

fn build_aom(source: &Path, out: &Path) {
    let generated = out.join("aom");
    let config_dir = generated.join("config");
    fs::create_dir_all(&config_dir).unwrap();
    let config_header = config_dir.join("aom_config.h");
    fs::write(&config_header, aom_config_header()).unwrap();
    fs::write(config_dir.join("aom_version.h"), AOM_VERSION_HEADER).unwrap();
    let config_c = config_dir.join("aom_config.c");
    fs::write(&config_c, AOM_CONFIG_C).unwrap();

    let new_build = || {
        let mut build = cc::Build::new();
        build
            .warnings(false)
            .std("gnu11")
            .define("_GNU_SOURCE", None)
            .define("NDEBUG", None)
            .flag_if_supported("-ffp-contract=off")
            .opt_level(2)
            .include(&generated)
            .include(source);
        build
    };
    let library = env::var_os("ORACLE_AOM");
    let mut view = new_build();
    if library.is_some() {
        view.define("ORACLE_AOM_SIMD", None);
    }
    // The linker needs the user before the library.
    view.file("src/aom.c").compile("aom_original_view");
    println!("cargo:rerun-if-changed=src/aom.c");
    println!("cargo:rerun-if-env-changed=ORACLE_AOM");
    println!("cargo:rustc-check-cfg=cfg(aom_simd)");
    if let Some(library) = library {
        let library = fs::canonicalize(library).unwrap();
        println!("cargo:rerun-if-changed={}", library.display());
        fs::copy(&library, out.join("libaom_with_simd.a")).unwrap();
        println!("cargo:rustc-link-search=native={}", out.display());
        println!("cargo:rustc-link-lib=static=aom_with_simd");
        println!("cargo:rustc-cfg=aom_simd");
        return;
    }

    let rtcd_script = source.join("cmake/rtcd.pl");
    for (symbol, defs) in [
        ("aom_dsp_rtcd", "aom_dsp/aom_dsp_rtcd_defs.pl"),
        ("aom_scale_rtcd", "aom_scale/aom_scale_rtcd.pl"),
        ("av1_rtcd", "av1/common/av1_rtcd_defs.pl"),
    ] {
        let output = Command::new("perl")
            .arg(&rtcd_script)
            .arg("--arch=generic")
            .arg(format!("--sym={symbol}"))
            .arg(format!("--config={}", config_header.display()))
            .arg(source.join(defs))
            .output()
            .expect("perl is required to generate portable libaom RTCD headers");
        assert!(
            output.status.success(),
            "rtcd.pl failed for {symbol}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        fs::write(config_dir.join(format!("{symbol}.h")), output.stdout).unwrap();
    }

    let objects = out.join("aom-objects");
    fs::create_dir_all(&objects).unwrap();
    new_build()
        .out_dir(&objects)
        .file(&config_c)
        .files(AOM_UNITS.map(|unit| source.join(unit)))
        .compile("aom_original");
}
