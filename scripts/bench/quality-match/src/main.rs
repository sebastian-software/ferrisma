//! Common-reference SSIMULACRA2 and Butteraugli scoring and quality bisection
//! (M2 work package 0, issue #61). Used by `scripts/bench/compare-sharp.py`;
//! never shipped.
//!
//! The reference is computed here, independently of every tool under test:
//! the decoded, oriented (and optionally cropped) source is resized with a
//! separable Lanczos3 filter (support 3 × scale, pixel-center aligned, weights
//! normalized) in linear light, using the exact sRGB transfer function in
//! `f64`, and kept as unquantized `f32` sRGB values. Every candidate (AVIF or
//! PNG) is decoded and scored against that one reference, so tools that resize
//! differently pay for it in score; their score ceiling is measured separately.
//!
//! Scorer opacity, alpha, and ICC limits:
//! - Opaque RGB only: PNG candidates fail if any pixel has alpha <= 0.999;
//!   AVIF candidates fail on alpha or grayscale layouts.
//! - Color space: assumes sRGB primaries (BT.709) and sRGB transfer. Embedded
//!   ICC profiles are NOT applied by this scorer; non-sRGB ICC inputs must be
//!   transformed into sRGB by an explicit CMS before building references or
//!   scoring candidates.
//! - Second quality opinion: Butteraugli is computed via the bit-exact libjxl
//!   port (`ferrisma-libjxl`, `intensity_target = 80.0` nits, `hf_asymmetry = 1.0`,
//!   `xmul = 1.0`) on linear sRGB `[0, 1]`, reporting both max distance
//!   (`L_inf`) and 3-norm (`L3`).
//!
//! Commands:
//!   ref SOURCE[#ORIENT] WIDTH HEIGHT OUT.ref
//!   ref-crop SOURCE[#ORIENT] X Y CW CH WIDTH HEIGHT OUT.ref
//!   extract SOURCE[#ORIENT] X Y CW CH OUT.png
//!   topng SOURCE[#ORIENT] OUT.png
//!   score REF FILE...
//!   butteraugli REF FILE...
//!   score-both REF FILE...
//!   score-limits
//!   bisect REF TARGET LO HI STEP DIR [--ext avif|webp] -- CMD...
//!
//! SOURCE is `.png` (8 or 16 bit), `.jpg` (decoded with zune-jpeg, ICC and
//! EXIF ignored, so pass the EXIF orientation as `#6` and so on), `.webp`
//! (decoded with `ferrisma-libwebp`, bit-exact libwebp 1.6.0), `.avif`, an
//! 8-bit 4:2:0 full-range `.y4m`, or a `.ref` file (as written by `ref` or by
//! the JPEG decoder harnesses in `scripts/bench/jpeg-decoders`). In `bisect`,
//! CMD is run once per setting with `{q}` replaced by the setting and `{out}`
//! by the output path; STEP is the knob's granularity (1 for integer knobs, 0
//! for continuous ones).

use std::fmt::Write as _;
use std::io::{BufReader, BufWriter, Read as _, Write as _};
use std::path::Path;
use std::process::Command;

/// Interleaved RGB, sRGB-encoded, nominally in [0, 1].
#[derive(Clone)]
struct Frame {
    width: usize,
    height: usize,
    data: Vec<f32>,
}

fn from_u8(width: usize, height: usize, rgb: &[u8]) -> Frame {
    Frame {
        width,
        height,
        data: rgb.iter().map(|&c| f32::from(c) / 255.0).collect(),
    }
}

fn load_png(path: &str) -> Frame {
    let file = std::fs::File::open(path).expect("open png");
    let mut decoder = png::Decoder::new(BufReader::new(file));
    decoder.set_transformations(png::Transformations::EXPAND);
    let mut reader = decoder.read_info().expect("png header");
    let mut buf = vec![0; reader.output_buffer_size().expect("png size")];
    let info = reader.next_frame(&mut buf).expect("png frame");
    let (width, height) = (info.width as usize, info.height as usize);
    let channels = match info.color_type {
        png::ColorType::Rgb => 3,
        png::ColorType::Rgba => 4,
        other => panic!("unsupported png color type {other:?}"),
    };
    let wide = info.bit_depth == png::BitDepth::Sixteen;
    let sample = |i: usize| {
        if wide {
            f32::from(u16::from_be_bytes([buf[2 * i], buf[2 * i + 1]])) / 65535.0
        } else {
            f32::from(buf[i]) / 255.0
        }
    };
    let mut data = Vec::with_capacity(width * height * 3);
    for pixel in 0..width * height {
        if channels == 4 {
            let alpha = sample(pixel * 4 + 3);
            assert!(alpha > 0.999, "{path}: alpha is not supported");
        }
        for c in 0..3 {
            data.push(sample(pixel * channels + c));
        }
    }
    Frame {
        width,
        height,
        data,
    }
}

fn load_jpeg(path: &str) -> Frame {
    use zune_jpeg::zune_core::{
        bytestream::ZCursor, colorspace::ColorSpace, options::DecoderOptions,
    };
    let bytes = std::fs::read(path).expect("read jpeg");
    let options = DecoderOptions::default().jpeg_set_out_colorspace(ColorSpace::RGB);
    let mut decoder = zune_jpeg::JpegDecoder::new_with_options(ZCursor::new(&bytes[..]), options);
    let pixels = decoder.decode().expect("decode jpeg");
    let (width, height) = decoder.dimensions().expect("dimensions");
    from_u8(width, height, &pixels)
}

/// 8-bit 4:2:0, full range, BT.601 (the Kodak files in libavif's test data).
fn load_y4m(path: &str) -> Frame {
    let bytes = std::fs::read(path).expect("read y4m");
    let header_end = bytes.iter().position(|&b| b == b'\n').expect("header");
    let header = std::str::from_utf8(&bytes[..header_end]).expect("ascii header");
    let field = |tag: char| {
        header
            .split(' ')
            .find_map(|part| part.strip_prefix(tag))
            .unwrap_or_else(|| panic!("y4m field {tag}"))
    };
    let width: usize = field('W').parse().unwrap();
    let height: usize = field('H').parse().unwrap();
    assert!(field('C').starts_with("420"), "only 4:2:0 y4m");
    assert!(header.contains("XCOLORRANGE=FULL"), "only full-range y4m");
    let frame = header_end
        + 1
        + bytes[header_end + 1..]
            .iter()
            .position(|&b| b == b'\n')
            .unwrap()
        + 1;
    let (cw, ch) = (width.div_ceil(2), height.div_ceil(2));
    let y = &bytes[frame..frame + width * height];
    let u = &bytes[frame + width * height..][..cw * ch];
    let v = &bytes[frame + width * height + cw * ch..][..cw * ch];
    let mut rgb = Vec::with_capacity(width * height * 3);
    for row in 0..height {
        for col in 0..width {
            let luma = f32::from(y[row * width + col]);
            let cb = f32::from(u[(row / 2) * cw + col / 2]) - 128.0;
            let cr = f32::from(v[(row / 2) * cw + col / 2]) - 128.0;
            let r = luma + 1.402 * cr;
            let g = luma - 0.344_136 * cb - 0.714_136 * cr;
            let b = luma + 1.772 * cb;
            rgb.extend([r, g, b].map(|c| c.round().clamp(0.0, 255.0) as u8));
        }
    }
    from_u8(width, height, &rgb)
}

/// EXIF orientations 1, 3, 6 and 8 (the rotations); mirrored ones panic.
fn orient(frame: Frame, orientation: u8) -> Frame {
    let (w, h) = (frame.width, frame.height);
    let (nw, nh) = match orientation {
        1 => return frame,
        3 => (w, h),
        6 | 8 => (h, w),
        other => panic!("orientation {other} is not supported"),
    };
    let mut data = vec![0.0; frame.data.len()];
    for y in 0..nh {
        for x in 0..nw {
            let (sx, sy) = match orientation {
                3 => (w - 1 - x, h - 1 - y),
                6 => (y, h - 1 - x),
                _ => (w - 1 - y, x),
            };
            let (from, to) = ((sy * w + sx) * 3, (y * nw + x) * 3);
            data[to..to + 3].copy_from_slice(&frame.data[from..from + 3]);
        }
    }
    Frame {
        width: nw,
        height: nh,
        data,
    }
}

fn crop_frame(frame: &Frame, x: usize, y: usize, width: usize, height: usize) -> Frame {
    assert!(
        width > 0 && height > 0,
        "crop width and height must be non-zero"
    );
    assert!(
        x.checked_add(width).is_some_and(|end| end <= frame.width)
            && y.checked_add(height).is_some_and(|end| end <= frame.height),
        "crop ({x}, {y}, {width}, {height}) exceeds frame {}x{}",
        frame.width,
        frame.height
    );
    let mut data = Vec::with_capacity(width * height * 3);
    for row in y..y + height {
        let start = (row * frame.width + x) * 3;
        data.extend_from_slice(&frame.data[start..start + width * 3]);
    }
    Frame {
        width,
        height,
        data,
    }
}

fn write_png(frame: &Frame, path: &str) {
    let file = std::fs::File::create(path).expect("create png");
    let mut encoder = png::Encoder::new(
        BufWriter::new(file),
        u32::try_from(frame.width).unwrap(),
        u32::try_from(frame.height).unwrap(),
    );
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().expect("png header");
    let bytes: Vec<u8> = frame
        .data
        .iter()
        .map(|&v| (v * 255.0).round().clamp(0.0, 255.0) as u8)
        .collect();
    writer.write_image_data(&bytes).expect("png data");
}

fn decode_webp(path: &str) -> Frame {
    use webp::api::decode::{ColorMode, Config, Features, decode};

    let bytes = std::fs::read(path).expect("read webp");
    let features = Features::parse(&bytes).expect("webp header");
    assert!(
        !features.has_animation,
        "{path}: animated webp is not supported"
    );
    let width = usize::try_from(features.width).expect("webp width");
    let height = usize::try_from(features.height).expect("webp height");
    if features.has_alpha {
        let image = decode(&bytes, &Config::new(ColorMode::Rgba)).expect("decode webp rgba");
        let rows = image.rows().expect("rgba rows");
        let mut rgb = Vec::with_capacity(width * height * 3);
        for y in 0..features.height {
            let row = rows.row(y).expect("webp row");
            for px in row.as_chunks::<4>().0.iter().take(width) {
                assert_eq!(px[3], 255, "{path}: alpha is not supported");
                rgb.extend_from_slice(&px[..3]);
            }
        }
        from_u8(width, height, &rgb)
    } else {
        let image = decode(&bytes, &Config::new(ColorMode::Rgb)).expect("decode webp rgb");
        let rows = image.rows().expect("rgb rows");
        let mut rgb = Vec::with_capacity(width * height * 3);
        for y in 0..features.height {
            let row = rows.row(y).expect("webp row");
            rgb.extend_from_slice(&row[..width * 3]);
        }
        from_u8(width, height, &rgb)
    }
}

fn load_source(spec: &str) -> Frame {
    let (path, orientation) = match spec.rsplit_once('#') {
        Some((path, o)) => (path, o.parse::<u8>().expect("orientation")),
        None => (spec, 1),
    };
    let frame = if path.ends_with(".png") {
        load_png(path)
    } else if path.ends_with(".avif") {
        decode_avif(path)
    } else if path.ends_with(".webp") {
        decode_webp(path)
    } else if path.ends_with(".ref") {
        read_ref(path)
    } else if path.ends_with(".y4m") {
        load_y4m(path)
    } else {
        load_jpeg(path)
    };
    orient(frame, orientation)
}

fn srgb_to_linear(v: f64) -> f64 {
    if v <= 0.040_45 {
        v / 12.92
    } else {
        ((v + 0.055) / 1.055).powf(2.4)
    }
}

fn linear_to_srgb(v: f64) -> f64 {
    let v = v.clamp(0.0, 1.0);
    if v <= 0.003_130_8 {
        v * 12.92
    } else {
        1.055 * v.powf(1.0 / 2.4) - 0.055
    }
}

fn sinc(x: f64) -> f64 {
    if x.abs() < 1e-12 {
        1.0
    } else {
        let p = x * std::f64::consts::PI;
        p.sin() / p
    }
}

/// Normalized Lanczos3 taps for every output position along one axis.
fn lanczos_taps(input: usize, output: usize) -> Vec<(usize, Vec<f64>)> {
    let ratio = input as f64 / output as f64;
    let scale = ratio.max(1.0);
    let support = 3.0 * scale;
    (0..output)
        .map(|at| {
            let center = (at as f64 + 0.5) * ratio - 0.5;
            let first = (center - support).floor().max(0.0) as usize;
            let last = ((center + support).ceil() as usize).min(input - 1);
            let mut weights: Vec<f64> = (first..=last)
                .map(|i| {
                    let d = (i as f64 - center) / scale;
                    if d.abs() < 3.0 {
                        sinc(d) * sinc(d / 3.0)
                    } else {
                        0.0
                    }
                })
                .collect();
            let sum: f64 = weights.iter().sum();
            weights.iter_mut().for_each(|w| *w /= sum);
            (first, weights)
        })
        .collect()
}

fn reference(source: &Frame, width: usize, height: usize) -> Frame {
    let (sw, sh) = (source.width, source.height);
    let linear: Vec<f64> = source
        .data
        .iter()
        .map(|&v| srgb_to_linear(f64::from(v)))
        .collect();
    let columns = lanczos_taps(sw, width);
    let mut horizontal = vec![0.0_f64; width * sh * 3];
    for y in 0..sh {
        let row = &linear[y * sw * 3..][..sw * 3];
        for (x, (first, weights)) in columns.iter().enumerate() {
            let mut acc = [0.0; 3];
            for (k, w) in weights.iter().enumerate() {
                for c in 0..3 {
                    acc[c] += w * row[(first + k) * 3 + c];
                }
            }
            horizontal[(y * width + x) * 3..][..3].copy_from_slice(&acc);
        }
    }
    let rows = lanczos_taps(sh, height);
    let mut data = vec![0.0_f32; width * height * 3];
    for (y, (first, weights)) in rows.iter().enumerate() {
        let mut acc = vec![0.0_f64; width * 3];
        for (k, w) in weights.iter().enumerate() {
            let src = &horizontal[(first + k) * width * 3..][..width * 3];
            acc.iter_mut().zip(src).for_each(|(a, s)| *a += w * s);
        }
        for (out, a) in data[y * width * 3..][..width * 3].iter_mut().zip(acc) {
            *out = linear_to_srgb(a) as f32;
        }
    }
    Frame {
        width,
        height,
        data,
    }
}

const MAGIC: &[u8; 8] = b"QMREF1\0\0";

fn write_ref(frame: &Frame, path: &str) {
    let mut out = BufWriter::new(std::fs::File::create(path).expect("create ref"));
    out.write_all(MAGIC).unwrap();
    out.write_all(&u32::try_from(frame.width).unwrap().to_le_bytes())
        .unwrap();
    out.write_all(&u32::try_from(frame.height).unwrap().to_le_bytes())
        .unwrap();
    for v in &frame.data {
        out.write_all(&v.to_le_bytes()).unwrap();
    }
}

fn read_ref(path: &str) -> Frame {
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .expect("open ref")
        .read_to_end(&mut bytes)
        .unwrap();
    assert_eq!(&bytes[..8], MAGIC, "{path} is not a reference file");
    let width = u32::from_le_bytes(bytes[8..12].try_into().unwrap()) as usize;
    let height = u32::from_le_bytes(bytes[12..16].try_into().unwrap()) as usize;
    let (words, rest) = bytes[16..].as_chunks::<4>();
    assert!(rest.is_empty(), "{path}: truncated reference");
    let data = words.iter().map(|&b| f32::from_le_bytes(b)).collect();
    Frame {
        width,
        height,
        data,
    }
}

fn decode_avif(path: &str) -> Frame {
    let bytes = std::fs::read(path).expect("read avif");
    let image = avif_decode::Decoder::from_avif(&bytes)
        .expect("parse avif")
        .to_image()
        .expect("decode avif");
    let (width, height, data): (usize, usize, Vec<f32>) = match image {
        avif_decode::Image::Rgb8(img) => (
            img.width(),
            img.height(),
            img.pixels()
                .flat_map(|p| [p.r, p.g, p.b].map(|c| f32::from(c) / 255.0))
                .collect(),
        ),
        avif_decode::Image::Rgb16(img) => (
            img.width(),
            img.height(),
            img.pixels()
                .flat_map(|p| [p.r, p.g, p.b].map(|c| f32::from(c) / 65535.0))
                .collect(),
        ),
        _ => panic!("{path}: unexpected decoded layout (alpha or gray)"),
    };
    Frame {
        width,
        height,
        data,
    }
}

fn load_candidate(path: &str) -> Frame {
    if path.ends_with(".avif") {
        decode_avif(path)
    } else if path.ends_with(".webp") {
        decode_webp(path)
    } else if path.ends_with(".ref") {
        read_ref(path)
    } else {
        load_source(path)
    }
}

fn score(reference: &Frame, candidate: &Frame) -> f64 {
    use ssimulacra2::{
        ColorPrimaries as P, Rgb, TransferCharacteristic as T, compute_frame_ssimulacra2,
    };
    assert_eq!(
        (reference.width, reference.height),
        (candidate.width, candidate.height),
        "candidate geometry differs from the reference"
    );
    let pixels = |f: &Frame| {
        f.data
            .as_chunks::<3>()
            .0
            .iter()
            .map(|p| p.map(|c| c.clamp(0.0, 1.0)))
            .collect::<Vec<_>>()
    };
    compute_frame_ssimulacra2(
        Rgb::new(
            pixels(reference),
            reference.width,
            reference.height,
            T::SRGB,
            P::BT709,
        )
        .unwrap(),
        Rgb::new(
            pixels(candidate),
            candidate.width,
            candidate.height,
            T::SRGB,
            P::BT709,
        )
        .unwrap(),
    )
    .expect("ssimulacra2")
}

fn to_linear_image3f(frame: &Frame) -> jxl::jxl::image::Image3F {
    let mut img =
        jxl::jxl::image::Image3F::create(frame.width, frame.height).expect("allocate Image3F");
    for y in 0..frame.height {
        let base = y * frame.width * 3;
        let mut r_row = Vec::with_capacity(frame.width);
        let mut g_row = Vec::with_capacity(frame.width);
        let mut b_row = Vec::with_capacity(frame.width);
        for x in 0..frame.width {
            let i = base + x * 3;
            r_row.push(srgb_to_linear(f64::from(frame.data[i].clamp(0.0, 1.0))) as f32);
            g_row.push(srgb_to_linear(f64::from(frame.data[i + 1].clamp(0.0, 1.0))) as f32);
            b_row.push(srgb_to_linear(f64::from(frame.data[i + 2].clamp(0.0, 1.0))) as f32);
        }
        img.plane_row_mut(0, y)[..frame.width].copy_from_slice(&r_row);
        img.plane_row_mut(1, y)[..frame.width].copy_from_slice(&g_row);
        img.plane_row_mut(2, y)[..frame.width].copy_from_slice(&b_row);
    }
    img
}

/// Butteraugli 3-norm (`ComputeDistanceP(diffmap, 3.0)` in libjxl):
/// `(mean_{x,y}(diffmap[x, y]^3))^(1/3)`.
fn butteraugli_pnorm3(diffmap: &jxl::jxl::image::ImageF) -> f64 {
    let width = diffmap.xsize();
    let height = diffmap.ysize();
    let count = (width * height) as f64;
    if count == 0.0 {
        return 0.0;
    }
    let mut sum_cube = 0.0_f64;
    for y in 0..height {
        let row = diffmap.row(y);
        for &d in row.iter().take(width) {
            let v = f64::from(d);
            sum_cube += v * v * v;
        }
    }
    (sum_cube / count).cbrt()
}

struct ButteraugliRef {
    width: usize,
    height: usize,
    params: jxl::jxl::butteraugli::ButteraugliParams,
    ref_linear: jxl::jxl::image::Image3F,
    comparator: Option<jxl::jxl::butteraugli::ButteraugliComparator>,
}

impl ButteraugliRef {
    fn new(reference: &Frame) -> Self {
        let params = jxl::jxl::butteraugli::ButteraugliParams::default();
        let ref_linear = to_linear_image3f(reference);
        let comparator = if reference.width >= 8 && reference.height >= 8 {
            Some(
                jxl::jxl::butteraugli::ButteraugliComparator::make(&ref_linear, params)
                    .expect("butteraugli comparator"),
            )
        } else {
            None
        };
        Self {
            width: reference.width,
            height: reference.height,
            params,
            ref_linear,
            comparator,
        }
    }

    /// Returns `(max_distance, pnorm3)` in standard Butteraugli units
    /// (`intensity_target = 80.0` nits, `hf_asymmetry = 1.0`, `xmul = 1.0`).
    fn score(&self, candidate: &Frame) -> (f64, f64) {
        assert_eq!(
            (self.width, self.height),
            (candidate.width, candidate.height),
            "candidate geometry differs from the reference"
        );
        let cand_linear = to_linear_image3f(candidate);
        let mut diffmap = jxl::jxl::image::ImageF::default();
        let max_dist = if let Some(ref comparator) = self.comparator {
            comparator
                .diffmap(&cand_linear, &mut diffmap)
                .expect("butteraugli diffmap");
            jxl::jxl::butteraugli::butteraugli_score_from_diffmap(&diffmap, Some(&self.params))
        } else {
            let mut max_val = 0.0_f64;
            jxl::jxl::butteraugli::butteraugli_interface(
                &self.ref_linear,
                &cand_linear,
                &self.params,
                &mut diffmap,
                &mut max_val,
            )
            .expect("butteraugli interface");
            max_val
        };
        let pnorm3 = butteraugli_pnorm3(&diffmap);
        assert!(
            max_dist.is_finite() && max_dist >= 0.0 && pnorm3.is_finite() && pnorm3 >= 0.0,
            "butteraugli returned non-finite or negative distance: max={max_dist}, 3norm={pnorm3}"
        );
        (max_dist, pnorm3)
    }
}

fn score_limits_json() -> &'static str {
    concat!(
        "{\n",
        "  \"metrics\": {\n",
        "    \"ssimulacra2\": {\n",
        "      \"implementation\": \"ssimulacra2 0.5.1 (Rust)\",\n",
        "      \"direction\": \"higher-is-better\",\n",
        "      \"identical\": 100.0\n",
        "    },\n",
        "    \"butteraugli\": {\n",
        "      \"implementation\": \"ferrisma-libjxl (codecs/libjxl-rs, bit-exact libjxl Butteraugli port)\",\n",
        "      \"direction\": \"lower-is-better\",\n",
        "      \"identical\": 0.0,\n",
        "      \"norms\": [\"max (L_inf)\", \"3-norm (L3)\"],\n",
        "      \"intensity_target_nits\": 80.0,\n",
        "      \"hf_asymmetry\": 1.0,\n",
        "      \"xmul\": 1.0\n",
        "    }\n",
        "  },\n",
        "  \"avif_decoder\": \"avif-decode 3.0.0 (rav1d); rounds 8-bit YUV to 8-bit RGB and 10/12-bit to 16-bit RGB\",\n",
        "  \"webp_decoder\": \"ferrisma-libwebp (codecs/libwebp-rs, bit-exact libwebp 1.6.0 port); opaque RGB only\",\n",
        "  \"jpeg_decoder\": \"zune-jpeg 0.5.15 (EXIF and ICC ignored; pass #ORIENT explicitly)\",\n",
        "  \"opacity_and_alpha\": \"opaque RGB only; PNG and WebP fail if any pixel has alpha < 1.0; AVIF fails on alpha or grayscale layouts\",\n",
        "  \"icc_and_color_space\": \"assumes sRGB primaries (BT.709) and sRGB transfer; embedded ICC profiles are not applied by the scorer — non-sRGB ICC inputs must be color-converted to sRGB by an explicit CMM before reference construction or scoring\"\n",
        "}\n"
    )
}

#[derive(Clone, Copy)]
struct Point {
    quality: f64,
    score: f64,
    bytes: u64,
}

fn format_quality(quality: f64, step: f64) -> String {
    if step >= 1.0 {
        format!("{quality:.0}")
    } else {
        format!("{quality:.2}")
    }
}

fn run_setting(
    reference: &Frame,
    quality: f64,
    step: f64,
    dir: &str,
    ext: &str,
    command: &[String],
) -> Point {
    let q = format_quality(quality, step);
    let out = format!("{dir}/q{q}.{ext}");
    let args: Vec<String> = command
        .iter()
        .map(|a| a.replace("{q}", &q).replace("{out}", &out))
        .collect();
    let status = Command::new(&args[0])
        .args(&args[1..])
        .stdout(std::process::Stdio::null())
        .status()
        .expect("spawn");
    assert!(status.success(), "command failed: {args:?}");
    let bytes = std::fs::metadata(&out).expect("output").len();
    let point = Point {
        quality,
        score: score(reference, &load_candidate(&out)),
        bytes,
    };
    eprintln!("  q={q} score={:.3} bytes={bytes}", point.score);
    point
}

/// Bisect the knob in [lo, hi] for the lowest setting whose score reaches
/// `target`, assuming the score grows with the knob; bytes are interpolated
/// linearly in score between the closest points below and above the target.
#[allow(clippy::too_many_arguments)]
fn bisect(
    reference: &Frame,
    target: f64,
    mut lo: f64,
    mut hi: f64,
    step: f64,
    dir: &str,
    ext: &str,
    command: &[String],
) -> String {
    let mut points = Vec::new();
    let top = run_setting(reference, hi, step, dir, ext, command);
    points.push(top);
    if top.score >= target {
        let bottom = run_setting(reference, lo, step, dir, ext, command);
        points.push(bottom);
        if bottom.score < target {
            for _ in 0..14 {
                let mid = if step >= 1.0 {
                    if hi - lo <= step {
                        break;
                    }
                    lo + (((hi - lo) / step / 2.0).floor().max(1.0)) * step
                } else {
                    if hi - lo < 0.02 {
                        break;
                    }
                    (lo + hi) / 2.0
                };
                let p = run_setting(reference, mid, step, dir, ext, command);
                points.push(p);
                if p.score >= target {
                    hi = mid;
                } else {
                    lo = mid;
                }
                if step < 1.0 && (p.score - target).abs() < 0.05 {
                    break;
                }
            }
        }
    }
    let below = points
        .iter()
        .filter(|p| p.score < target)
        .max_by(|a, b| a.score.total_cmp(&b.score))
        .copied();
    let above = points
        .iter()
        .filter(|p| p.score >= target)
        .min_by(|a, b| a.score.total_cmp(&b.score))
        .copied();
    let (status, bytes, nearest) = match (below, above) {
        (Some(b), Some(a)) => {
            let t = (target - b.score) / (a.score - b.score);
            let nearest = if t < 0.5 { b } else { a };
            (
                "ok",
                b.bytes as f64 + t * (a.bytes as f64 - b.bytes as f64),
                nearest,
            )
        }
        (None, Some(a)) => ("below-range", a.bytes as f64, a),
        (Some(b), None) => ("unreachable", b.bytes as f64, b),
        (None, None) => unreachable!(),
    };
    let fmt = |p: Option<Point>| match p {
        Some(p) => format!(
            "{}\t{:.3}\t{}",
            format_quality(p.quality, step),
            p.score,
            p.bytes
        ),
        None => "-\t-\t-".to_owned(),
    };
    format!(
        "{status}\t{target:.3}\t{}\t{}\t{bytes:.0}\t{}\t{:.3}\t{}",
        fmt(below),
        fmt(above),
        format_quality(nearest.quality, step),
        nearest.score,
        points.len()
    )
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let usage = "usage: quality-match (ref SOURCE W H OUT.ref | ref-crop SOURCE X Y CW CH W H OUT.ref | extract SOURCE X Y CW CH OUT.png | topng SOURCE OUT.png | score REF FILE... | butteraugli REF FILE... | score-both REF FILE... | score-limits | bisect REF TARGET LO HI STEP DIR [--ext avif|webp] -- CMD...)";
    match args.first().map(String::as_str) {
        Some("ref") if args.len() == 5 => {
            let source = load_source(&args[1]);
            let (w, h) = (
                args[2].parse().expect("width"),
                args[3].parse().expect("height"),
            );
            let frame = reference(&source, w, h);
            write_ref(&frame, &args[4]);
            println!(
                "{} {}x{} -> {}x{}",
                args[4], source.width, source.height, w, h
            );
        }
        Some("ref-crop") if args.len() == 9 => {
            let source = load_source(&args[1]);
            let (x, y, cw, ch, w, h) = (
                args[2].parse().expect("x"),
                args[3].parse().expect("y"),
                args[4].parse().expect("crop width"),
                args[5].parse().expect("crop height"),
                args[6].parse().expect("width"),
                args[7].parse().expect("height"),
            );
            let cropped = crop_frame(&source, x, y, cw, ch);
            let frame = reference(&cropped, w, h);
            write_ref(&frame, &args[8]);
            println!(
                "{} {}x{} crop ({x},{y},{cw},{ch}) -> {}x{}",
                args[8], source.width, source.height, w, h
            );
        }
        Some("extract") if args.len() == 7 => {
            let source = load_source(&args[1]);
            let (x, y, cw, ch) = (
                args[2].parse().expect("x"),
                args[3].parse().expect("y"),
                args[4].parse().expect("crop width"),
                args[5].parse().expect("crop height"),
            );
            let cropped = crop_frame(&source, x, y, cw, ch);
            write_png(&cropped, &args[6]);
        }
        Some("topng") if args.len() == 3 => {
            let frame = load_source(&args[1]);
            write_png(&frame, &args[2]);
        }
        Some("score") if args.len() >= 3 => {
            let reference = load_candidate(&args[1]);
            let mut out = String::new();
            for path in &args[2..] {
                let bytes = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
                let value = score(&reference, &load_candidate(path));
                writeln!(out, "{}\t{bytes}\t{value:.3}", Path::new(path).display()).unwrap();
            }
            print!("{out}");
        }
        Some("butteraugli") if args.len() >= 3 => {
            let reference = load_candidate(&args[1]);
            let ba = ButteraugliRef::new(&reference);
            let mut out = String::new();
            for path in &args[2..] {
                let bytes = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
                let (max_dist, pnorm3) = ba.score(&load_candidate(path));
                writeln!(
                    out,
                    "{}\t{bytes}\t{max_dist:.4}\t{pnorm3:.4}",
                    Path::new(path).display()
                )
                .unwrap();
            }
            print!("{out}");
        }
        Some("score-both") if args.len() >= 3 => {
            let reference = load_candidate(&args[1]);
            let ba = ButteraugliRef::new(&reference);
            let mut out = String::new();
            for path in &args[2..] {
                let bytes = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
                let cand = load_candidate(path);
                let s2 = score(&reference, &cand);
                let (max_dist, pnorm3) = ba.score(&cand);
                writeln!(
                    out,
                    "{}\t{bytes}\t{s2:.3}\t{max_dist:.4}\t{pnorm3:.4}",
                    Path::new(path).display()
                )
                .unwrap();
            }
            print!("{out}");
        }
        Some("score-limits") if args.len() == 1 => {
            print!("{}", score_limits_json());
        }
        Some("bisect") if args.len() >= 9 => {
            let (ext, cmd_start) = if args.get(7).map(String::as_str) == Some("--") {
                ("avif", 8)
            } else if args.len() >= 11
                && args[7] == "--ext"
                && args[9] == "--"
                && matches!(args[8].as_str(), "avif" | "webp" | "png")
            {
                (args[8].as_str(), 10)
            } else {
                eprintln!("{usage}");
                std::process::exit(2);
            };
            let reference = read_ref(&args[1]);
            let num = |i: usize| args[i].parse::<f64>().expect("number");
            std::fs::create_dir_all(&args[6]).expect("create dir");
            println!(
                "{}",
                bisect(
                    &reference,
                    num(2),
                    num(3),
                    num(4),
                    num(5),
                    &args[6],
                    ext,
                    &args[cmd_start..]
                )
            );
        }
        _ => {
            eprintln!("{usage}");
            std::process::exit(2);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn synthetic_frame(width: usize, height: usize) -> Frame {
        let mut data = Vec::with_capacity(width * height * 3);
        for y in 0..height {
            for x in 0..width {
                let r = ((x * 7 + y * 3) % 256) as f32 / 255.0;
                let g = ((x * 5 + y * 11 + 40) % 256) as f32 / 255.0;
                let b = ((x * 13 + y * 2 + 90) % 256) as f32 / 255.0;
                data.extend_from_slice(&[r, g, b]);
            }
        }
        Frame {
            width,
            height,
            data,
        }
    }

    #[test]
    fn identical_frame_scores_perfect_on_both_metrics() {
        let frame = synthetic_frame(32, 32);
        let s2 = score(&frame, &frame);
        let ba = ButteraugliRef::new(&frame);
        let (max_dist, pnorm3) = ba.score(&frame);
        assert!(
            (s2 - 100.0).abs() < 1e-6,
            "expected identical ssimulacra2=100, got {s2}"
        );
        assert_eq!(max_dist, 0.0);
        assert_eq!(pnorm3, 0.0);
    }

    #[test]
    fn perturbation_moves_ssimulacra2_and_butteraugli_in_opposite_directions() {
        let base = synthetic_frame(32, 32);
        let mut mild = base.clone();
        let mut strong = base.clone();
        for (i, v) in mild.data.iter_mut().enumerate() {
            if i % 3 == 1 {
                *v = (*v + 0.04).min(1.0);
            }
        }
        for (i, v) in strong.data.iter_mut().enumerate() {
            if i % 3 == 1 {
                *v = (*v + 0.25).min(1.0);
            }
        }
        let s2_mild = score(&base, &mild);
        let s2_strong = score(&base, &strong);
        let ba = ButteraugliRef::new(&base);
        let (ba_max_mild, ba_3_mild) = ba.score(&mild);
        let (ba_max_strong, ba_3_strong) = ba.score(&strong);

        assert!(s2_mild < 100.0 && s2_strong < s2_mild);
        assert!(ba_max_mild > 0.0 && ba_3_mild > 0.0);
        assert!(ba_max_mild >= ba_3_mild);
        assert!(ba_max_strong > ba_max_mild);
        assert!(ba_3_strong > ba_3_mild);
    }

    #[test]
    fn crop_frame_extracts_exact_subregion() {
        let frame = synthetic_frame(16, 12);
        let cropped = crop_frame(&frame, 3, 2, 5, 4);
        assert_eq!((cropped.width, cropped.height), (5, 4));
        for y in 0..4 {
            for x in 0..5 {
                let src = ((y + 2) * 16 + (x + 3)) * 3;
                let dst = (y * 5 + x) * 3;
                assert_eq!(&cropped.data[dst..dst + 3], &frame.data[src..src + 3]);
            }
        }
    }

    #[test]
    #[should_panic(expected = "alpha is not supported")]
    fn load_png_rejects_translucent_alpha() {
        let dir = std::env::temp_dir().join(format!("qm-alpha-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("translucent.png");
        let file = std::fs::File::create(&path).unwrap();
        let mut enc = png::Encoder::new(BufWriter::new(file), 4, 4);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        let mut writer = enc.write_header().unwrap();
        let mut rgba = vec![128u8; 4 * 4 * 4];
        rgba[3] = 128; // translucent alpha
        writer.write_image_data(&rgba).unwrap();
        drop(writer);
        let path_str = path.to_str().unwrap().to_owned();
        struct Cleanup(std::path::PathBuf);
        impl Drop for Cleanup {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
        let _guard = Cleanup(dir);
        let _ = load_png(&path_str);
    }

    #[test]
    fn decode_webp_scores_lossless_and_lossy_roundtrip() {
        use webp::api::encode::{PixelLayout, PixelRows, encode_lossless, encode_lossy};

        let (width, height) = (64, 64);
        let mut data = Vec::with_capacity(width * height * 3);
        for y in 0..height {
            for x in 0..width {
                let r = (x * 4).min(255) as f32 / 255.0;
                let g = (y * 4).min(255) as f32 / 255.0;
                let b = (((x + y) * 2) % 256) as f32 / 255.0;
                data.extend_from_slice(&[r, g, b]);
            }
        }
        let frame = Frame {
            width,
            height,
            data,
        };
        let rgb: Vec<u8> = frame
            .data
            .iter()
            .map(|&v| (v * 255.0).round().clamp(0.0, 255.0) as u8)
            .collect();
        let rows = PixelRows {
            layout: PixelLayout::Rgb,
            data: &rgb,
            width: width as u32,
            height: height as u32,
            stride: width * 3,
        };
        let lossless = encode_lossless(rows).expect("encode lossless webp");
        let lossy_lo = encode_lossy(rows, 40.0).expect("encode lossy q40 webp");
        let lossy_hi = encode_lossy(rows, 92.0).expect("encode lossy q92 webp");

        let dir = std::env::temp_dir().join(format!("qm-webp-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let ll_path = dir.join("lossless.webp");
        let lo_path = dir.join("lossy_lo.webp");
        let hi_path = dir.join("lossy_hi.webp");
        std::fs::write(&ll_path, &lossless).unwrap();
        std::fs::write(&lo_path, &lossy_lo).unwrap();
        std::fs::write(&hi_path, &lossy_hi).unwrap();

        let dec_ll = load_candidate(ll_path.to_str().unwrap());
        let dec_lo = load_candidate(lo_path.to_str().unwrap());
        let dec_hi = load_candidate(hi_path.to_str().unwrap());
        let _ = std::fs::remove_dir_all(&dir);

        assert!((score(&frame, &dec_ll) - 100.0).abs() < 1e-6);
        let ba = ButteraugliRef::new(&frame);
        assert_eq!(ba.score(&dec_ll), (0.0, 0.0));
        let s2_lo = score(&frame, &dec_lo);
        let s2_hi = score(&frame, &dec_hi);
        let (ba_lo, _) = ba.score(&dec_lo);
        let (ba_hi, _) = ba.score(&dec_hi);
        assert!(
            s2_hi > s2_lo && s2_hi < 100.0,
            "expected monotonic WebP s2: lo={s2_lo}, hi={s2_hi}"
        );
        assert!(
            ba_lo > ba_hi && ba_hi > 0.0,
            "expected monotonic WebP butteraugli: lo={ba_lo}, hi={ba_hi}"
        );
    }

    #[test]
    #[should_panic(expected = "alpha is not supported")]
    fn decode_webp_rejects_translucent_alpha() {
        use webp::api::encode::{PixelLayout, PixelRows, encode_lossless};

        let mut rgba = vec![200u8; 8 * 8 * 4];
        rgba[3] = 128;
        let rows = PixelRows {
            layout: PixelLayout::Rgba,
            data: &rgba,
            width: 8,
            height: 8,
            stride: 8 * 4,
        };
        let bytes = encode_lossless(rows).expect("encode alpha webp");
        let dir = std::env::temp_dir().join(format!("qm-webp-alpha-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("alpha.webp");
        std::fs::write(&path, &bytes).unwrap();
        struct Cleanup(std::path::PathBuf);
        impl Drop for Cleanup {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
        let _guard = Cleanup(dir);
        let _ = decode_webp(path.to_str().unwrap());
    }
}
