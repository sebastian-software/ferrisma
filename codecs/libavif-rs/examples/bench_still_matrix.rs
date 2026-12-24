//! Still-image `ferrisma-libaom` profiling & throughput benchmark (#625).
//!
//! Measures:
//! 1. `matrix`: 12 MP (4032x3024) and optional 48 MP (8064x6048, 2x2 mirrored)
//!    across speeds (`s4`, `s6`, `s8`), bit depths (`8`, `10`, `12`), chroma
//!    (`4:2:0`, `4:4:4`), and threads (`1T`, `4T`).
//! 2. `tiling`: explicit tile grid sweep (`1x1`, `2x1`, `2x2`, `4x2` = libavif
//!    `autoTiling`, `4x4`, `8x4`) and `row-mt` (`0` vs `1`) on 12 MP (and
//!    optional 48 MP), with optional `--dump-dir` to export `.avif` outputs for
//!    SSIMULACRA2 scoring.
//! 3. `reuse`: `aom_codec_enc_init_ver` + `aom_codec_destroy` overhead vs
//!    `avifEncoderWrite` across responsive (`480x360`, `960x720`, `1440x1080`)
//!    and 12 MP (`4032x3024`) geometries.
//!
//! Usage:
//!   cargo run --release --locked -p ferrisma-libavif --example bench_still_matrix -- \
//!       /tmp/dog12.bmp --mode=all --reps=3

use std::ffi::CStr;
use std::path::PathBuf;
use std::time::Instant;

use aom::aom__src__aom_codec::{aom_codec_ctx_t, aom_codec_destroy, aom_codec_set_option};
use aom::aom__src__aom_encoder::{
    aom_codec_enc_cfg_t, aom_codec_enc_config_default, aom_codec_enc_init_ver, aom_codec_encode,
    aom_codec_get_cx_data,
};
use aom::aom__src__aom_image::{aom_img_alloc, aom_img_free, AOM_IMG_FMT_I420};
use aom::av1__av1_cx_iface::aom_codec_av1_cx;
use avif::codec_aom::{AOM_CODEC_USE_HIGHBITDEPTH, AOM_ENCODER_ABI_VERSION, AOM_USAGE_ALL_INTRA};
use avif::{avif as image_api, rawdata, reformat, types, write};

const AVIF_RESULT_OK: u32 = 0;
const AVIF_PIXEL_FORMAT_YUV444: u32 = 1;
const AVIF_PIXEL_FORMAT_YUV420: u32 = 3;
const AVIF_RGB_FORMAT_RGB: u32 = 0;
const AVIF_RANGE_FULL: u32 = 1;

struct Args {
    input: PathBuf,
    mode: String,
    reps: usize,
    threads_multi: i32,
    include_48mp: bool,
    only_multi: bool,
    speeds: Vec<i32>,
    dump_dir: Option<PathBuf>,
}

fn parse_args() -> Args {
    let mut positional = Vec::new();
    let mut mode = "all".to_owned();
    let mut reps = 3usize;
    let mut threads_multi = 4i32;
    let mut include_48mp = false;
    let mut only_multi = false;
    let mut speeds = vec![4i32, 6, 8];
    let mut dump_dir = None;

    for arg in std::env::args().skip(1) {
        let (k, v) = arg.split_once('=').unwrap_or((&arg, ""));
        match k {
            "--mode" => mode = v.to_owned(),
            "--reps" => reps = v.parse().expect("reps"),
            "--threads" => threads_multi = v.parse().expect("threads"),
            "--include-48mp" => include_48mp = true,
            "--only-multi" => only_multi = true,
            "--speeds" => {
                speeds = v
                    .split(',')
                    .map(|s| s.trim().parse::<i32>().expect("speed"))
                    .collect();
            }
            "--dump-dir" => dump_dir = Some(PathBuf::from(v)),
            _ if k.starts_with("--") => panic!("unknown flag: {k}"),
            _ => positional.push(arg),
        }
    }
    assert_eq!(
        positional.len(),
        1,
        "usage: bench_still_matrix <input.bmp> [--mode=matrix|tiling|reuse|all] [--reps=3] [--threads=4] [--only-multi] [--speeds=4,6,8] [--include-48mp] [--dump-dir=DIR]"
    );
    Args {
        input: PathBuf::from(&positional[0]),
        mode,
        reps: reps.max(1),
        threads_multi: threads_multi.max(1),
        include_48mp,
        only_multi,
        speeds,
        dump_dir,
    }
}

fn read_bmp_rgb(path: &PathBuf) -> (u32, u32, Vec<u8>) {
    let data = std::fs::read(path).expect("read BMP");
    assert_eq!(&data[..2], b"BM", "not a BMP file");
    let word = |off: usize| u32::from_le_bytes(data[off..off + 4].try_into().unwrap());
    let offset = word(10) as usize;
    let width = word(18) as i32;
    let height = word(22) as i32;
    let bits = u16::from_le_bytes([data[28], data[29]]);
    assert!(bits == 24 || bits == 32, "BMP must be 24 or 32 bpp");
    let channel = |mask: u32| mask.trailing_zeros() as usize / 8;
    let order = match word(30) {
        0 => [2, 1, 0],
        3 if bits == 32 => [channel(word(54)), channel(word(58)), channel(word(62))],
        _ => panic!("compressed BMP unsupported"),
    };
    let (w, top_down) = (width as u32, height < 0);
    let h = height.unsigned_abs();
    let bpp = (bits / 8) as usize;
    let stride = (w as usize * bpp).div_ceil(4) * 4;
    let mut rgb = Vec::with_capacity(w as usize * h as usize * 3);
    for y in 0..h as usize {
        let row = if top_down { y } else { h as usize - 1 - y };
        let start = offset + row * stride;
        for x in 0..w as usize {
            let px = &data[start + x * bpp..];
            rgb.push(px[order[0]]);
            rgb.push(px[order[1]]);
            rgb.push(px[order[2]]);
        }
    }
    (w, h, rgb)
}

/// Build a 2x2 edge-mirrored tile (4x area = 48.8 MP from 12.2 MP) with
/// continuous boundaries and authentic photographic texture.
fn mirror_tile_2x2(w: u32, h: u32, rgb: &[u8]) -> (u32, u32, Vec<u8>) {
    let (wu, hu) = (w as usize, h as usize);
    let (ow, oh) = (wu * 2, hu * 2);
    let mut out = vec![0u8; ow * oh * 3];
    for y in 0..oh {
        let sy = if y < hu { y } else { 2 * hu - 1 - y };
        let src_row = &rgb[sy * wu * 3..(sy + 1) * wu * 3];
        let dst_row = &mut out[y * ow * 3..(y + 1) * ow * 3];
        dst_row[..wu * 3].copy_from_slice(src_row);
        for x in 0..wu {
            let sx = wu - 1 - x;
            let d = (wu + x) * 3;
            let s = sx * 3;
            dst_row[d] = src_row[s];
            dst_row[d + 1] = src_row[s + 1];
            dst_row[d + 2] = src_row[s + 2];
        }
    }
    (ow as u32, oh as u32, out)
}

/// Nearest-box downscale for generating responsive-width photographic frames.
fn downscale_box(w: u32, h: u32, rgb: &[u8], out_w: u32, out_h: u32) -> Vec<u8> {
    let (wu, hu) = (w as usize, h as usize);
    let (ow, oh) = (out_w as usize, out_h as usize);
    let mut out = vec![0u8; ow * oh * 3];
    for y in 0..oh {
        let y0 = y * hu / oh;
        let y1 = ((y + 1) * hu / oh).max(y0 + 1).min(hu);
        for x in 0..ow {
            let x0 = x * wu / ow;
            let x1 = ((x + 1) * wu / ow).max(x0 + 1).min(wu);
            let mut sum = [0u64; 3];
            let mut cnt = 0u64;
            for sy in y0..y1 {
                for sx in x0..x1 {
                    let i = (sy * wu + sx) * 3;
                    sum[0] += u64::from(rgb[i]);
                    sum[1] += u64::from(rgb[i + 1]);
                    sum[2] += u64::from(rgb[i + 2]);
                    cnt += 1;
                }
            }
            let d = (y * ow + x) * 3;
            out[d] = (sum[0] / cnt) as u8;
            out[d + 1] = (sum[1] / cnt) as u8;
            out[d + 2] = (sum[2] / cnt) as u8;
        }
    }
    out
}

fn fnv1a64(bytes: &[u8]) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    for &b in bytes {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

#[cfg(unix)]
fn peak_rss_mib() -> f64 {
    // SAFETY: `rusage` is a plain C struct initialized to zero before `getrusage`.
    unsafe {
        let mut usage: libc::rusage = std::mem::zeroed();
        if libc::getrusage(libc::RUSAGE_SELF, &raw mut usage) == 0 {
            #[cfg(target_os = "macos")]
            let bytes = usage.ru_maxrss as f64;
            #[cfg(not(target_os = "macos"))]
            let bytes = usage.ru_maxrss as f64 * 1024.0;
            return bytes / (1024.0 * 1024.0);
        }
    }
    0.0
}

#[cfg(not(unix))]
fn peak_rss_mib() -> f64 {
    0.0
}

struct OwnedImage(*mut types::avifImage);
impl Drop for OwnedImage {
    fn drop(&mut self) {
        // SAFETY: uniquely owned image created by `avifImageCreate`.
        unsafe { image_api::avifImageDestroy(self.0) };
    }
}

fn make_yuv_image(w: u32, h: u32, rgb: &[u8], depth: u32, yuv444: bool) -> OwnedImage {
    let fmt = if yuv444 {
        AVIF_PIXEL_FORMAT_YUV444
    } else {
        AVIF_PIXEL_FORMAT_YUV420
    };
    // SAFETY: valid libavif C ABI sequence; `rgb` lives through `avifImageRGBToYUV`.
    unsafe {
        let img = image_api::avifImageCreate(w, h, depth, fmt);
        assert!(!img.is_null());
        (*img).colorPrimaries = 1;
        (*img).transferCharacteristics = 13;
        (*img).matrixCoefficients = 6;
        (*img).yuvRange = AVIF_RANGE_FULL;
        let mut rgb_img: types::avifRGBImage = std::mem::zeroed();
        image_api::avifRGBImageSetDefaults(&raw mut rgb_img, img);
        rgb_img.format = AVIF_RGB_FORMAT_RGB;
        rgb_img.depth = 8;
        rgb_img.alphaPremultiplied = 0;
        rgb_img.pixels = rgb.as_ptr().cast_mut();
        rgb_img.rowBytes = w * 3;
        let res = reformat::avifImageRGBToYUV(img, &raw const rgb_img);
        assert_eq!(res, AVIF_RESULT_OK, "avifImageRGBToYUV failed");
        OwnedImage(img)
    }
}

#[derive(Clone, Copy)]
enum TileMode {
    Auto,
    Explicit { cols_log2: i32, rows_log2: i32 },
}

struct EncodeResult {
    median_ms: f64,
    min_ms: f64,
    bytes: usize,
    hash: u64,
    last_bytes: Vec<u8>,
}

fn bench_encode(
    img: &OwnedImage,
    quality: i32,
    speed: i32,
    threads: i32,
    tile_mode: TileMode,
    row_mt: Option<bool>,
    reps: usize,
    keep_bytes: bool,
) -> EncodeResult {
    let mut times_ms = Vec::with_capacity(reps);
    let mut out_bytes = 0usize;
    let mut out_hash = 0u64;
    let mut last_bytes = Vec::new();

    for r in 0..reps {
        // SAFETY: valid `avifEncoder` and `OwnedImage` lifecycle.
        unsafe {
            let enc = write::avifEncoderCreate();
            assert!(!enc.is_null());
            (*enc).codecChoice = types::AVIF_CODEC_CHOICE_AOM;
            (*enc).quality = quality;
            (*enc).qualityAlpha = quality;
            (*enc).speed = speed;
            (*enc).maxThreads = threads;
            match tile_mode {
                TileMode::Auto => {
                    (*enc).autoTiling = i32::from(threads != 1);
                }
                TileMode::Explicit {
                    cols_log2,
                    rows_log2,
                } => {
                    (*enc).autoTiling = 0;
                    (*enc).tileColsLog2 = cols_log2;
                    (*enc).tileRowsLog2 = rows_log2;
                }
            }
            if let Some(enabled) = row_mt {
                let key = CStr::from_bytes_with_nul(b"row-mt\0").unwrap();
                let val = if enabled {
                    CStr::from_bytes_with_nul(b"1\0").unwrap()
                } else {
                    CStr::from_bytes_with_nul(b"0\0").unwrap()
                };
                let res = write::avifEncoderSetCodecSpecificOption(enc, key.as_ptr(), val.as_ptr());
                assert_eq!(res, AVIF_RESULT_OK, "set row-mt failed");
            }
            let mut output: types::avifRWData = std::mem::zeroed();
            let t0 = Instant::now();
            let res = write::avifEncoderWrite(enc, img.0, &raw mut output);
            let elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;
            assert_eq!(res, AVIF_RESULT_OK, "avifEncoderWrite failed: {res}");
            let slice = std::slice::from_raw_parts(output.data, output.size);
            let rep_bytes = slice.len();
            let rep_hash = fnv1a64(slice);
            if r == 0 {
                out_bytes = rep_bytes;
                out_hash = rep_hash;
            } else {
                assert_eq!(
                    rep_bytes, out_bytes,
                    "nondeterministic byte length on rep {r} (speed={speed}, threads={threads})"
                );
                assert_eq!(
                    rep_hash, out_hash,
                    "nondeterministic output hash on rep {r} (speed={speed}, threads={threads})"
                );
            }
            if keep_bytes && r + 1 == reps {
                last_bytes = slice.to_vec();
            }
            rawdata::avifRWDataFree(&raw mut output);
            write::avifEncoderDestroy(enc);
            times_ms.push(elapsed_ms);
        }
    }
    times_ms.sort_by(|a, b| a.total_cmp(b));
    let median_ms = times_ms[times_ms.len() / 2];
    let min_ms = times_ms[0];
    EncodeResult {
        median_ms,
        min_ms,
        bytes: out_bytes,
        hash: out_hash,
        last_bytes,
    }
}

fn bench_init_destroy_ms(w: u32, h: u32, depth: u32, threads: u32, reps: usize) -> (f64, f64) {
    let mut init_times = Vec::with_capacity(reps);
    let mut destroy_times = Vec::with_capacity(reps);
    for _ in 0..reps {
        // SAFETY: valid libaom encoder config/init/destroy sequence.
        unsafe {
            let iface = aom_codec_av1_cx().cast();
            let mut cfg: aom_codec_enc_cfg_t = std::mem::zeroed();
            let res = aom_codec_enc_config_default(iface, &raw mut cfg, AOM_USAGE_ALL_INTRA);
            assert_eq!(res, 0);
            cfg.g_w = w;
            cfg.g_h = h;
            cfg.g_bit_depth = depth;
            cfg.g_input_bit_depth = depth;
            cfg.g_threads = threads;
            cfg.g_profile = if depth == 12 { 2 } else { 0 };
            let flags = if depth > 8 {
                AOM_CODEC_USE_HIGHBITDEPTH as _
            } else {
                0
            };
            let mut ctx: aom_codec_ctx_t = std::mem::zeroed();
            let t0 = Instant::now();
            let res = aom_codec_enc_init_ver(
                (&raw mut ctx).cast(),
                iface,
                &raw const cfg,
                flags,
                AOM_ENCODER_ABI_VERSION,
            );
            let init_ms = t0.elapsed().as_secs_f64() * 1000.0;
            assert_eq!(res, 0, "aom_codec_enc_init_ver failed: {res}");
            let t1 = Instant::now();
            let res = aom_codec_destroy(&raw mut ctx);
            let destroy_ms = t1.elapsed().as_secs_f64() * 1000.0;
            assert_eq!(res, 0, "aom_codec_destroy failed: {res}");
            init_times.push(init_ms);
            destroy_times.push(destroy_ms);
        }
    }
    init_times.sort_by(|a, b| a.total_cmp(b));
    destroy_times.sort_by(|a, b| a.total_cmp(b));
    (init_times[reps / 2], destroy_times[reps / 2])
}

fn run_matrix(
    w: u32,
    h: u32,
    rgb: &[u8],
    label: &str,
    speeds: &[i32],
    threads_list: &[i32],
    reps: usize,
) {
    println!("\n## Matrix: {label} ({w}x{h}, q75, reps={reps})");
    println!("| Size | Speed | Depth | Chroma | Threads | Median ms | Min ms | Bytes | Hash | Peak RSS MiB |");
    println!("| --- | ---: | ---: | --- | ---: | ---: | ---: | ---: | --- | ---: |");
    for &depth in &[8u32, 10, 12] {
        for &yuv444 in &[false, true] {
            let chroma_str = if yuv444 { "4:4:4" } else { "4:2:0" };
            let img = make_yuv_image(w, h, rgb, depth, yuv444);
            for &speed in speeds {
                for &threads in threads_list {
                    let r =
                        bench_encode(&img, 75, speed, threads, TileMode::Auto, None, reps, false);
                    println!(
                        "| {label} | s{speed} | {depth}b | {chroma_str} | {threads}T | {:.2} | {:.2} | {} | {:016x} | {:.1} |",
                        r.median_ms,
                        r.min_ms,
                        r.bytes,
                        r.hash,
                        peak_rss_mib()
                    );
                }
            }
        }
    }
}

fn run_tiling(
    w: u32,
    h: u32,
    rgb: &[u8],
    label: &str,
    threads_multi: i32,
    reps: usize,
    dump_dir: Option<&PathBuf>,
) {
    println!("\n## Tiling & row-mt sweep: {label} ({w}x{h}, q75, s6, reps={reps})");
    println!("| Config | Depth/Chroma | Threads | Tiles | row-mt | Median ms | Speedup vs 1T | Bytes | Size vs 1x1 | Hash | Peak RSS MiB |");
    println!("| --- | --- | ---: | --- | --- | ---: | ---: | ---: | ---: | --- | ---: |");

    if let Some(dir) = dump_dir {
        std::fs::create_dir_all(dir).expect("create dump dir");
    }

    for &(depth, yuv444, tag) in &[(8u32, false, "8b-420"), (10u32, true, "10b-444")] {
        let img = make_yuv_image(w, h, rgb, depth, yuv444);
        let base_1t = bench_encode(
            &img,
            75,
            6,
            1,
            TileMode::Explicit {
                cols_log2: 0,
                rows_log2: 0,
            },
            Some(true),
            reps,
            dump_dir.is_some(),
        );
        if let Some(dir) = dump_dir {
            std::fs::write(
                dir.join(format!("{label}_{tag}_1x1_1t.avif")),
                &base_1t.last_bytes,
            )
            .expect("write avif");
        }
        println!(
            "| baseline-1T | {tag} | 1T | 1x1 | 1 | {:.2} | 1.00x | {} | +0.00% | {:016x} | {:.1} |",
            base_1t.median_ms,
            base_1t.bytes,
            base_1t.hash,
            peak_rss_mib()
        );

        // Query libavif's actual auto-tiling grid (write.rs passes threads=8 when autoTiling=1).
        let (auto_cols, auto_rows) = unsafe {
            let mut rows_log2 = 0;
            let mut cols_log2 = 0;
            write::avifSetTileConfiguration(8, w, h, &raw mut rows_log2, &raw mut cols_log2);
            (1 << cols_log2, 1 << rows_log2)
        };
        let auto_grid = format!("{auto_cols}x{auto_rows}");
        let auto_rowmt1_name = format!("auto-{auto_grid}-rowmt1");
        let auto_rowmt0_name = format!("auto-{auto_grid}-rowmt0");

        let configs: &[(&str, TileMode, bool)] = &[
            (
                "1x1-rowmt1",
                TileMode::Explicit {
                    cols_log2: 0,
                    rows_log2: 0,
                },
                true,
            ),
            (
                "2x1-rowmt1",
                TileMode::Explicit {
                    cols_log2: 1,
                    rows_log2: 0,
                },
                true,
            ),
            (
                "2x2-rowmt1",
                TileMode::Explicit {
                    cols_log2: 1,
                    rows_log2: 1,
                },
                true,
            ),
            (auto_rowmt1_name.as_str(), TileMode::Auto, true),
            (auto_rowmt0_name.as_str(), TileMode::Auto, false),
            (
                "4x4-rowmt1",
                TileMode::Explicit {
                    cols_log2: 2,
                    rows_log2: 2,
                },
                true,
            ),
            (
                "8x4-rowmt1",
                TileMode::Explicit {
                    cols_log2: 3,
                    rows_log2: 2,
                },
                true,
            ),
        ];
        for &(name, mode, row_mt) in configs {
            let r = bench_encode(
                &img,
                75,
                6,
                threads_multi,
                mode,
                Some(row_mt),
                reps,
                dump_dir.is_some(),
            );
            if let Some(dir) = dump_dir {
                std::fs::write(
                    dir.join(format!("{label}_{tag}_{name}_{threads_multi}t.avif")),
                    &r.last_bytes,
                )
                .expect("write avif");
            }
            let tile_desc = match mode {
                TileMode::Auto => format!("auto({auto_grid})"),
                TileMode::Explicit {
                    cols_log2,
                    rows_log2,
                } => format!("{}x{}", 1 << cols_log2, 1 << rows_log2),
            };
            let size_delta = 100.0 * (r.bytes as f64 - base_1t.bytes as f64) / base_1t.bytes as f64;
            println!(
                "| {name} | {tag} | {threads_multi}T | {tile_desc} | {} | {:.2} | {:.2}x | {} | {:+.2}% | {:016x} | {:.1} |",
                i32::from(row_mt),
                r.median_ms,
                base_1t.median_ms / r.median_ms,
                r.bytes,
                size_delta,
                r.hash,
                peak_rss_mib()
            );
        }
    }
}

fn bench_reuse_two_frames_ms(
    img: &OwnedImage,
    speed: i32,
    threads: i32,
    reps: usize,
) -> (f64, f64, f64) {
    let mut f1_times = Vec::with_capacity(reps);
    let mut f2_times = Vec::with_capacity(reps);
    let mut destroy_times = Vec::with_capacity(reps);
    // SAFETY: valid libaom all-intra two-frame encode reusing one `aom_codec_ctx_t`.
    unsafe {
        let w = (*img.0).width;
        let h = (*img.0).height;
        let mut raw = std::mem::zeroed();
        let p = aom_img_alloc(&raw mut raw, AOM_IMG_FMT_I420, w, h, 16);
        assert!(!p.is_null(), "aom_img_alloc failed");
        for plane in 0..3usize {
            let ph = if plane == 0 {
                h as usize
            } else {
                (h as usize + 1) / 2
            };
            let pw = if plane == 0 {
                w as usize
            } else {
                (w as usize + 1) / 2
            };
            let src_stride = (*img.0).yuvRowBytes[plane] as usize;
            let dst_stride = raw.stride[plane] as usize;
            for r in 0..ph {
                std::ptr::copy_nonoverlapping(
                    (*img.0).yuvPlanes[plane].add(r * src_stride),
                    raw.planes[plane].add(r * dst_stride),
                    pw,
                );
            }
        }

        let speed_c = std::ffi::CString::new(speed.to_string()).unwrap();
        for _ in 0..reps {
            let iface = aom_codec_av1_cx().cast();
            let mut cfg: aom_codec_enc_cfg_t = std::mem::zeroed();
            assert_eq!(
                aom_codec_enc_config_default(iface, &raw mut cfg, AOM_USAGE_ALL_INTRA),
                0
            );
            cfg.g_w = w;
            cfg.g_h = h;
            cfg.g_bit_depth = 8;
            cfg.g_input_bit_depth = 8;
            cfg.g_threads = threads as u32;
            cfg.g_profile = 0;
            cfg.rc_end_usage = 3; // AOM_Q
            let mut ctx: aom_codec_ctx_t = std::mem::zeroed();
            assert_eq!(
                aom_codec_enc_init_ver(
                    (&raw mut ctx).cast(),
                    iface,
                    &raw const cfg,
                    0,
                    AOM_ENCODER_ABI_VERSION
                ),
                0
            );
            assert_eq!(
                aom_codec_set_option(
                    &raw mut ctx,
                    b"cpu-used\0".as_ptr().cast(),
                    speed_c.as_ptr()
                ),
                0
            );
            let mut set = |k: &[u8], v: &[u8]| {
                let res = aom_codec_set_option(&raw mut ctx, k.as_ptr().cast(), v.as_ptr().cast());
                assert_eq!(
                    res,
                    0,
                    "set option {:?} failed: {res}",
                    std::str::from_utf8(k)
                );
            };
            set(b"cq-level\0", b"16\0");
            set(b"row-mt\0", b"1\0");
            set(b"tune\0", b"iq\0");
            if w >= 2048 {
                set(b"tile-columns\0", b"2\0");
                set(b"tile-rows\0", b"1\0");
            }

            let t0 = Instant::now();
            assert_eq!(
                aom_codec_encode((&raw mut ctx).cast(), (&raw const raw).cast(), 0, 1, 0),
                0
            );
            let mut iter = std::ptr::null();
            while !aom_codec_get_cx_data((&raw mut ctx).cast(), &raw mut iter).is_null() {}
            let f1_ms = t0.elapsed().as_secs_f64() * 1000.0;

            let t1 = Instant::now();
            assert_eq!(
                aom_codec_encode((&raw mut ctx).cast(), (&raw const raw).cast(), 1, 1, 0),
                0
            );
            let mut iter = std::ptr::null();
            while !aom_codec_get_cx_data((&raw mut ctx).cast(), &raw mut iter).is_null() {}
            let f2_ms = t1.elapsed().as_secs_f64() * 1000.0;

            let t2 = Instant::now();
            assert_eq!(aom_codec_destroy(&raw mut ctx), 0);
            let destroy_ms = t2.elapsed().as_secs_f64() * 1000.0;

            f1_times.push(f1_ms);
            f2_times.push(f2_ms);
            destroy_times.push(destroy_ms);
        }
        aom_img_free(&raw mut raw);
    }
    f1_times.sort_by(|a, b| a.total_cmp(b));
    f2_times.sort_by(|a, b| a.total_cmp(b));
    destroy_times.sort_by(|a, b| a.total_cmp(b));
    (
        f1_times[reps / 2],
        f2_times[reps / 2],
        destroy_times[reps / 2],
    )
}

fn run_reuse(w: u32, h: u32, rgb: &[u8], threads_multi: i32, reps: usize) {
    println!(
        "\n## Init/destroy & same-encoder reuse overhead (allintra, cq=16, 8b 4:2:0, reps={reps})"
    );
    println!("| Geometry | Speed | Threads | Init ms | Destroy (active) ms | All-intra F1 ms | All-intra F2 ms | F1-F2 setup delta ms | Setup share |");
    println!("| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |");
    let full_label = format!("{w}x{h}");
    let geos: &[(u32, u32, &str)] = &[
        (480, 360, "480x360"),
        (960, 720, "960x720"),
        (1440, 1080, "1440x1080"),
        (w, h, full_label.as_str()),
    ];
    for &(gw, gh, glabel) in geos {
        let scaled = if gw == w && gh == h {
            rgb.to_vec()
        } else {
            downscale_box(w, h, rgb, gw, gh)
        };
        let img = make_yuv_image(gw, gh, &scaled, 8, false);
        for &speed in &[6, 8] {
            for &threads in &[1, threads_multi] {
                let (init_ms, _destroy_idle_ms) =
                    bench_init_destroy_ms(gw, gh, 8, threads as u32, reps.max(3));
                let (f1_ms, f2_ms, destroy_active_ms) =
                    bench_reuse_two_frames_ms(&img, speed, threads, reps);
                let delta_ms = f1_ms - f2_ms;
                println!(
                    "| {glabel} | s{speed} | {threads}T | {:.2} | {:.2} | {:.2} | {:.2} | {:+.2} | {:+.2}% |",
                    init_ms,
                    destroy_active_ms,
                    f1_ms,
                    f2_ms,
                    delta_ms,
                    100.0 * delta_ms / f1_ms
                );
            }
        }
    }
}

fn main() {
    let args = parse_args();
    let (w, h, rgb) = read_bmp_rgb(&args.input);
    println!("# ferrisma-libaom still-image benchmark (#625)");
    println!(
        "Input: {} ({w}x{h}), mode={}, reps={}, multi_threads={}",
        args.input.display(),
        args.mode,
        args.reps,
        args.threads_multi
    );

    let matrix_threads: Vec<i32> = if args.only_multi || args.threads_multi == 1 {
        vec![args.threads_multi]
    } else {
        vec![1, args.threads_multi]
    };

    if args.mode == "all" || args.mode == "reuse" {
        run_reuse(w, h, &rgb, args.threads_multi, args.reps);
    }
    if args.mode == "all" || args.mode == "tiling" {
        run_tiling(
            w,
            h,
            &rgb,
            "12MP",
            args.threads_multi,
            args.reps,
            args.dump_dir.as_ref(),
        );
    }
    if args.mode == "all" || args.mode == "matrix" {
        run_matrix(w, h, &rgb, "12MP", &args.speeds, &matrix_threads, args.reps);
    }
    if args.include_48mp {
        let (w48, h48, rgb48) = mirror_tile_2x2(w, h, &rgb);
        if args.mode == "all" || args.mode == "tiling" {
            run_tiling(
                w48,
                h48,
                &rgb48,
                "48MP",
                args.threads_multi,
                args.reps,
                None,
            );
        }
        if args.mode == "all" || args.mode == "matrix" {
            let speeds48: Vec<i32> = args.speeds.iter().copied().filter(|&s| s >= 6).collect();
            let speeds48 = if speeds48.is_empty() {
                vec![6, 8]
            } else {
                speeds48
            };
            run_matrix(
                w48,
                h48,
                &rgb48,
                "48MP",
                &speeds48,
                &[args.threads_multi],
                args.reps,
            );
        }
    }
}
