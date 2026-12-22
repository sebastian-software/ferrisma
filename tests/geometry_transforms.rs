//! End-to-end integration tests for explicit orthogonal geometry transforms
//! (`rotate` 0°/90°/180°/270° clockwise, `flip` vertical, `flop` horizontal)
//! fused algebraically in `D4` with source EXIF/AVIF orientation (ADR-0055).

#![allow(
    dead_code,
    unused_imports,
    clippy::similar_names,
    reason = "feature-gated tests compile under both default and --all-features; flip/flop are domain terms"
)]

use std::num::NonZeroUsize;

use ferrisma::pipeline::{
    AvifOptions, BitDepth, ChromaSubsampling, Crop, DecodeScaling, Discarded, EncodeError,
    EncodeErrorKind, EncodeRequest, EncodedImage, EncoderBackend, Engine, ExecutionPath, HdrPolicy,
    HdrToneMapOptions, ImageFormat, InputProfilePolicy, InspectionLimits, JpegOptions,
    JpegXlLossless, JpegXlOptions, MetadataPolicy, NativeYuvPolicy, OutputFormat, OutputGeometry,
    OutputSettings, PngOptions, ProcessingErrorKind, RefusalReason, ResizeOptions, Rotation,
    RowEncoder, Threads, TransformOptions, WebpLossless, WebpOptions, inspect, transcode,
    transcode_with,
};
use ferrisma::recipe::{
    Crop as RecipeCrop, EncoderOverrides, Focus, Quality, Recipe, ResolvedFocus, Source,
};

mod support;
use support::backends::Capture;

// ---------------------------------------------------------------------------
// Minimal PNG / EXIF / XMP builders (zero external test dependencies)
// ---------------------------------------------------------------------------

fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFF_u32;
    for &b in bytes {
        crc ^= u32::from(b);
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    !crc
}

fn png_chunk(kind: [u8; 4], payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(12 + payload.len());
    out.extend_from_slice(&u32::try_from(payload.len()).unwrap().to_be_bytes());
    out.extend_from_slice(&kind);
    out.extend_from_slice(payload);
    let crc = crc32(&out[4..]);
    out.extend_from_slice(&crc.to_be_bytes());
    out
}

fn zlib_stored(data: &[u8]) -> Vec<u8> {
    let mut out = vec![0x78, 0x01];
    let mut offset = 0;
    while offset < data.len() || (data.is_empty() && offset == 0) {
        let len = (data.len() - offset).min(65535);
        let is_final = offset + len >= data.len();
        out.push(u8::from(is_final));
        let len16 = u16::try_from(len).unwrap();
        out.extend_from_slice(&len16.to_le_bytes());
        out.extend_from_slice(&(!len16).to_le_bytes());
        out.extend_from_slice(&data[offset..offset + len]);
        offset += len;
        if data.is_empty() {
            break;
        }
    }
    let mut s1 = 1_u32;
    let mut s2 = 0_u32;
    for &b in data {
        s1 = (s1 + u32::from(b)) % 65521;
        s2 = (s2 + s1) % 65521;
    }
    let adler = (s2 << 16) | s1;
    out.extend_from_slice(&adler.to_be_bytes());
    out
}

fn build_png_with_chunks(
    width: u32,
    height: u32,
    depth: u8,
    color_type: u8,
    extra_chunks: &[([u8; 4], &[u8])],
    raw_pixels: &[u8],
) -> Vec<u8> {
    let channels: usize = match color_type {
        0 => 1,
        2 => 3,
        4 => 2,
        6 => 4,
        _ => panic!("unsupported PNG color type {color_type}"),
    };
    let sample_bytes: usize = if depth == 16 { 2 } else { 1 };
    let row_bytes = width as usize * channels * sample_bytes;
    assert_eq!(raw_pixels.len(), row_bytes * height as usize);

    let mut raw = Vec::with_capacity((row_bytes + 1) * height as usize);
    for row in raw_pixels.chunks_exact(row_bytes) {
        raw.push(0); // Filter None
        raw.extend_from_slice(row);
    }

    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&width.to_be_bytes());
    ihdr.extend_from_slice(&height.to_be_bytes());
    ihdr.push(depth);
    ihdr.push(color_type);
    ihdr.push(0);
    ihdr.push(0);
    ihdr.push(0);

    let mut png = vec![137, 80, 78, 71, 13, 10, 26, 10];
    png.extend_from_slice(&png_chunk(*b"IHDR", &ihdr));
    for &(kind, payload) in extra_chunks {
        png.extend_from_slice(&png_chunk(kind, payload));
    }
    png.extend_from_slice(&png_chunk(*b"IDAT", &zlib_stored(&raw)));
    png.extend_from_slice(&png_chunk(*b"IEND", &[]));
    png
}

fn build_srgb_rgba8_png(width: u32, height: u32, pixels: &[u8]) -> Vec<u8> {
    build_png_with_chunks(width, height, 8, 6, &[(*b"sRGB", &[0])], pixels)
}

fn build_srgb_rgb8_png(width: u32, height: u32, pixels: &[u8]) -> Vec<u8> {
    build_png_with_chunks(width, height, 8, 2, &[(*b"sRGB", &[0])], pixels)
}

fn build_xmp_itxt(xmp: &str) -> Vec<u8> {
    let mut payload = b"XML:com.adobe.xmp\0\0\0\0\0".to_vec();
    payload.extend_from_slice(xmp.as_bytes());
    payload
}

fn tiff_orientation(value: u16) -> Vec<u8> {
    let mut tiff = b"II".to_vec();
    tiff.extend_from_slice(&42_u16.to_le_bytes());
    tiff.extend_from_slice(&8_u32.to_le_bytes());
    tiff.extend_from_slice(&1_u16.to_le_bytes());
    tiff.extend_from_slice(&0x0112_u16.to_le_bytes());
    tiff.extend_from_slice(&3_u16.to_le_bytes());
    tiff.extend_from_slice(&1_u32.to_le_bytes());
    tiff.extend_from_slice(&value.to_le_bytes());
    tiff.extend_from_slice(&0_u16.to_le_bytes());
    tiff.extend_from_slice(&0_u32.to_le_bytes());
    tiff
}

/// Build a little-endian TIFF IFD0 from `(tag, field_type, count, raw_value)` entries.
fn build_test_tiff(entries: &[(u16, u16, u32, &[u8])]) -> Vec<u8> {
    let mut tiff = b"II".to_vec();
    tiff.extend_from_slice(&42_u16.to_le_bytes());
    tiff.extend_from_slice(&8_u32.to_le_bytes());
    let mut sorted: Vec<_> = entries.to_vec();
    sorted.sort_by_key(|e| e.0);
    tiff.extend_from_slice(&u16::try_from(sorted.len()).unwrap().to_le_bytes());
    let data_start = 8 + 2 + sorted.len() * 12 + 4;
    let mut extra = Vec::new();
    for (tag, ty, count, val) in sorted {
        tiff.extend_from_slice(&tag.to_le_bytes());
        tiff.extend_from_slice(&ty.to_le_bytes());
        tiff.extend_from_slice(&count.to_le_bytes());
        if val.len() <= 4 {
            let mut inline = [0_u8; 4];
            inline[..val.len()].copy_from_slice(val);
            tiff.extend_from_slice(&inline);
        } else {
            let offset = u32::try_from(data_start + extra.len()).unwrap();
            tiff.extend_from_slice(&offset.to_le_bytes());
            extra.extend_from_slice(val);
            if extra.len() % 2 == 1 {
                extra.push(0);
            }
        }
    }
    tiff.extend_from_slice(&0_u32.to_le_bytes());
    tiff.extend_from_slice(&extra);
    tiff
}

fn inject_jpeg_exif(jpeg: &[u8], tiff: &[u8]) -> Vec<u8> {
    assert_eq!(&jpeg[..2], &[0xFF, 0xD8]);
    let mut out = vec![0xFF, 0xD8, 0xFF, 0xE1];
    let len = u16::try_from(2 + 6 + tiff.len()).unwrap();
    out.extend_from_slice(&len.to_be_bytes());
    out.extend_from_slice(b"Exif\0\0");
    out.extend_from_slice(tiff);
    out.extend_from_slice(&jpeg[2..]);
    out
}

fn extract_jpeg_exif_app1(jpeg: &[u8]) -> Option<Vec<u8>> {
    let mut i = 2;
    while i + 4 <= jpeg.len() {
        if jpeg[i] != 0xFF {
            break;
        }
        let marker = jpeg[i + 1];
        if marker == 0xDA || marker == 0xD9 {
            break;
        }
        let seg_len = u16::from_be_bytes([jpeg[i + 2], jpeg[i + 3]]) as usize;
        if seg_len < 2 || i + 2 + seg_len > jpeg.len() {
            break;
        }
        let payload = &jpeg[i + 4..i + 2 + seg_len];
        if marker == 0xE1
            && let Some(tiff) = payload.strip_prefix(b"Exif\0\0")
        {
            return Some(tiff.to_vec());
        }
        i += 2 + seg_len;
    }
    None
}

fn parse_tiff_ifd0_tags(tiff: &[u8]) -> Vec<u16> {
    let le = &tiff[..2] == b"II";
    let r16 = |b: &[u8]| {
        if le {
            u16::from_le_bytes([b[0], b[1]])
        } else {
            u16::from_be_bytes([b[0], b[1]])
        }
    };
    let r32 = |b: &[u8]| {
        if le {
            u32::from_le_bytes([b[0], b[1], b[2], b[3]])
        } else {
            u32::from_be_bytes([b[0], b[1], b[2], b[3]])
        }
    };
    let off = r32(&tiff[4..8]) as usize;
    let count = r16(&tiff[off..off + 2]) as usize;
    (0..count)
        .map(|i| {
            let e = off + 2 + i * 12;
            r16(&tiff[e..e + 2])
        })
        .collect()
}

/// Captures 16-bit RGBA rows (`u16`) handed to an HDR/deep-capable encoder backend.
struct Capture16 {
    rows: std::sync::Mutex<Vec<u16>>,
    hdr: bool,
}

impl Capture16 {
    fn new(hdr: bool) -> Self {
        Self {
            rows: std::sync::Mutex::new(Vec::new()),
            hdr,
        }
    }

    fn take(&self) -> Vec<u16> {
        std::mem::take(&mut self.rows.lock().unwrap())
    }
}

struct Capture16Rows<'a>(&'a std::sync::Mutex<Vec<u16>>);

impl EncoderBackend for Capture16 {
    fn format(&self) -> OutputFormat {
        OutputFormat::Png
    }

    fn name(&self) -> &'static str {
        "test-capture-16"
    }

    fn row_depths(&self) -> &'static [u8] {
        &[8, 16]
    }

    fn supports_hdr_output(&self) -> bool {
        self.hdr
    }

    fn begin(&self, _: &EncodeRequest) -> Result<Box<dyn RowEncoder + '_>, EncodeError> {
        self.rows.lock().unwrap().clear();
        Ok(Box::new(Capture16Rows(&self.rows)))
    }
}

impl RowEncoder for Capture16Rows<'_> {
    fn write_row(&mut self, _: u32, _: &[u8]) -> Result<(), EncodeError> {
        Err(EncodeError::new(
            EncodeErrorKind::Failed,
            "expected 16-bit rows",
        ))
    }

    fn write_row_u16(&mut self, _: u32, row: &[u16]) -> Result<(), EncodeError> {
        self.0.lock().unwrap().extend_from_slice(row);
        Ok(())
    }

    fn finish(self: Box<Self>) -> Result<EncodedImage, EncodeError> {
        Ok(EncodedImage::new(OutputFormat::Png, Vec::new(), 0, false))
    }
}

// ---------------------------------------------------------------------------
// Independent pixel-grid reference transforms
// ---------------------------------------------------------------------------

type Grid<P> = Vec<Vec<P>>;

fn ref_flip<P: Clone>(grid: &Grid<P>) -> Grid<P> {
    grid.iter().rev().cloned().collect()
}

fn ref_flop<P: Copy>(grid: &Grid<P>) -> Grid<P> {
    grid.iter()
        .map(|row| row.iter().rev().copied().collect())
        .collect()
}

fn ref_transpose<P: Copy>(grid: &Grid<P>) -> Grid<P> {
    (0..grid[0].len())
        .map(|x| grid.iter().map(|row| row[x]).collect())
        .collect()
}

fn ref_rotate_cw<P: Copy>(grid: &Grid<P>) -> Grid<P> {
    ref_flop(&ref_transpose(grid))
}

fn ref_rotate_ccw<P: Copy>(grid: &Grid<P>) -> Grid<P> {
    ref_flip(&ref_transpose(grid))
}

fn ref_exif<P: Copy>(exif: u16, grid: &Grid<P>) -> Grid<P> {
    match exif {
        1 => grid.clone(),
        2 => ref_flop(grid),
        3 => ref_flip(&ref_flop(grid)),
        4 => ref_flip(grid),
        5 => ref_transpose(grid),
        6 => ref_rotate_cw(grid),
        7 => ref_flip(&ref_flop(&ref_transpose(grid))),
        8 => ref_rotate_ccw(grid),
        _ => unreachable!(),
    }
}

fn ref_user<P: Copy>(grid: &Grid<P>, rotation: Rotation, flip: bool, flop: bool) -> Grid<P> {
    let mut out = match rotation {
        Rotation::None => grid.clone(),
        Rotation::Deg90 => ref_rotate_cw(grid),
        Rotation::Deg180 => ref_flip(&ref_flop(grid)),
        Rotation::Deg270 => ref_rotate_ccw(grid),
        _ => unreachable!(),
    };
    if flip {
        out = ref_flip(&out);
    }
    if flop {
        out = ref_flop(&out);
    }
    out
}

fn grid_to_rgba8(grid: &Grid<[u8; 4]>) -> Vec<u8> {
    grid.iter()
        .flat_map(|row| row.iter().flat_map(|px| *px))
        .collect()
}

fn rgba8_to_grid(bytes: &[u8], width: u32, height: u32) -> Grid<[u8; 4]> {
    assert_eq!(bytes.len(), width as usize * height as usize * 4);
    bytes
        .chunks_exact(width as usize * 4)
        .map(|row| row.as_chunks::<4>().0.to_vec())
        .collect()
}

fn asymmetric_rgba8_grid(width: u32, height: u32) -> Grid<[u8; 4]> {
    (0..height)
        .map(|y| {
            (0..width)
                .map(|x| {
                    let r = u8::try_from((x * 37 + 15) % 256).unwrap();
                    let g = u8::try_from((y * 53 + 25) % 256).unwrap();
                    let b = u8::try_from(((x + 1) * 19 + (y + 1) * 29) % 256).unwrap();
                    // Keep alpha > 0 so hidden-color zeroing never alters RGB.
                    let a = u8::try_from(128 + ((x * 7 + y * 11) % 128)).unwrap();
                    [r, g, b, a]
                })
                .collect()
        })
        .collect()
}

/// Build an asymmetric 4-quadrant opaque RGB8 image where each quadrant has a
/// solid, distinct color (TL=Red, TR=Green, BL=Blue, BR=Yellow) — ideal for
/// verifying lossy codecs and XMP focus crops cleanly.
fn four_quadrant_rgb8(width: u32, height: u32) -> Vec<u8> {
    let mut out = Vec::with_capacity(width as usize * height as usize * 3);
    for y in 0..height {
        for x in 0..width {
            let color: [u8; 3] = match (x < width / 2, y < height / 2) {
                (true, true) => [240, 20, 20],    // Top-Left: Red
                (false, true) => [20, 240, 20],   // Top-Right: Green
                (true, false) => [20, 20, 240],   // Bottom-Left: Blue
                (false, false) => [240, 240, 20], // Bottom-Right: Yellow
            };
            out.extend_from_slice(&color);
        }
    }
    out
}

fn decode_to_rgba8(bytes: &[u8], format: ImageFormat, width: u32, height: u32) -> Vec<u8> {
    let capture = Capture::new();
    let opts = TransformOptions::new(OutputGeometry::Exact { width, height })
        .with_output(OutputSettings::WebP(WebpOptions::default()))
        .with_profile_policy(InputProfilePolicy::UseRenderedIcc)
        .with_transform_threads(Threads::ONE);
    let res = transcode_with(bytes, format, &opts, &capture);
    if res.is_ok() {
        capture.take_rows()
    } else {
        let opts = opts.with_profile_policy(InputProfilePolicy::AssumeSrgbIfMissing);
        transcode_with(bytes, format, &opts, &capture).unwrap();
        capture.take_rows()
    }
}

// ---------------------------------------------------------------------------
// 1. Exhaustive asymmetric pixel-by-pixel verification (all 16 combinations)
// ---------------------------------------------------------------------------

#[cfg(all(feature = "png-read", feature = "png-write"))]
#[test]
fn asymmetric_image_pixel_exact_rotate_flip_flop_and_combinations() {
    let stored = asymmetric_rgba8_grid(6, 4);
    let png = build_srgb_rgba8_png(6, 4, &grid_to_rgba8(&stored));
    let capture = Capture::new();

    for rotation in [
        Rotation::None,
        Rotation::Deg90,
        Rotation::Deg180,
        Rotation::Deg270,
    ] {
        for flip in [false, true] {
            for flop in [false, true] {
                let expected = ref_user(&stored, rotation, flip, flop);
                let exp_w = u32::try_from(expected[0].len()).unwrap();
                let exp_h = u32::try_from(expected.len()).unwrap();

                // Verify via ResizeOptions (no explicit target dimensions required -> inherits post-transform size).
                let opts = TransformOptions::new(OutputGeometry::Exact {
                    width: exp_w,
                    height: exp_h,
                })
                .with_output(OutputSettings::WebP(WebpOptions::default()))
                .with_rotation(rotation)
                .with_flip(flip)
                .with_flop(flop)
                .with_transform_threads(Threads::ONE);

                let out = transcode_with(&png, ImageFormat::Png, &opts, &capture).unwrap();
                assert_eq!((out.width, out.height), (exp_w, exp_h));
                let actual = rgba8_to_grid(&capture.take_rows(), exp_w, exp_h);
                assert_eq!(
                    actual, expected,
                    "pixel mismatch for rotation={rotation:?}, flip={flip}, flop={flop}"
                );
            }
        }
    }

    // Explicitly verify algebraic equivalence: flip + flop == Deg180, and
    // Deg180 + flip + flop == Identity (zero orientation materialization).
    let opts_flip_flop = TransformOptions::new(OutputGeometry::Exact {
        width: 6,
        height: 4,
    })
    .with_output(OutputSettings::Png(PngOptions::default()))
    .with_flip(true)
    .with_flop(true)
    .with_transform_threads(Threads::ONE);
    let opts_deg180 = TransformOptions::new(OutputGeometry::Exact {
        width: 6,
        height: 4,
    })
    .with_output(OutputSettings::Png(PngOptions::default()))
    .with_rotation(Rotation::Deg180)
    .with_transform_threads(Threads::ONE);
    let out_ff = transcode(&png, ImageFormat::Png, &opts_flip_flop).unwrap();
    let out_180 = transcode(&png, ImageFormat::Png, &opts_deg180).unwrap();
    assert_eq!(out_ff.bytes, out_180.bytes);

    let opts_cancel = TransformOptions::new(OutputGeometry::Exact {
        width: 6,
        height: 4,
    })
    .with_output(OutputSettings::Png(PngOptions::default()))
    .with_rotation(Rotation::Deg180)
    .with_flip(true)
    .with_flop(true)
    .with_transform_threads(Threads::ONE);
    let out_cancel = transcode(&png, ImageFormat::Png, &opts_cancel).unwrap();
    assert_eq!(out_cancel.report.orientation_buffer_bytes, 0);
    assert_eq!(out_cancel.report.decoder_work.wrapper_copied_bytes, 0);

    // Gray8 and GrayAlpha8 layouts also permute bit-identically.
    let gray_pixels: Vec<u8> = (0..12_u8).map(|i| i * 20 + 5).collect();
    let gray_png = build_png_with_chunks(4, 3, 8, 0, &[(*b"sRGB", &[0])], &gray_pixels);
    let gray_opts = TransformOptions::new(OutputGeometry::Exact {
        width: 3,
        height: 4,
    })
    .with_output(OutputSettings::WebP(WebpOptions::default()))
    .with_rotation(Rotation::Deg90)
    .with_transform_threads(Threads::ONE);
    transcode_with(&gray_png, ImageFormat::Png, &gray_opts, &capture).unwrap();
    let gray_rows = capture.take_rows();
    // Top-left of 90° CW rotated 4×3 grid is stored (0, 2) = index 8 -> value 8*20+5 = 165.
    assert_eq!(&gray_rows[0..4], &[165, 165, 165, 255]);
    // Top-right (2, 0) is stored (0, 0) = index 0 -> value 5.
    assert_eq!(&gray_rows[8..12], &[5, 5, 5, 255]);
}

// ---------------------------------------------------------------------------
// 2. Fusion with EXIF orientations 1-8 & zero-materialization cancellation
// ---------------------------------------------------------------------------

#[cfg(all(feature = "png-read", feature = "jpeg-read"))]
#[test]
fn exif_orientation_fusion_and_zero_materialization_cancellation() {
    let stored = asymmetric_rgba8_grid(6, 4);
    let raw_rgba = grid_to_rgba8(&stored);
    let capture = Capture::new();

    // Exhaustive fusion over EXIF 1..=8 combined with representative user transforms.
    let user_cases = [
        (Rotation::None, false, false),
        (Rotation::Deg90, false, false),
        (Rotation::Deg180, false, false),
        (Rotation::Deg270, false, false),
        (Rotation::None, true, false),
        (Rotation::None, false, true),
        (Rotation::Deg90, true, false),
        (Rotation::Deg270, false, true),
    ];
    for exif in 1..=8_u16 {
        let tiff = tiff_orientation(exif);
        let png = build_png_with_chunks(
            6,
            4,
            8,
            6,
            &[(*b"sRGB", &[0]), (*b"eXIf", &tiff)],
            &raw_rgba,
        );
        let upright = ref_exif(exif, &stored);

        for (rotation, flip, flop) in user_cases {
            let expected = ref_user(&upright, rotation, flip, flop);
            let exp_w = u32::try_from(expected[0].len()).unwrap();
            let exp_h = u32::try_from(expected.len()).unwrap();

            let opts = TransformOptions::new(OutputGeometry::Exact {
                width: exp_w,
                height: exp_h,
            })
            .with_output(OutputSettings::WebP(WebpOptions::default()))
            .with_rotation(rotation)
            .with_flip(flip)
            .with_flop(flop)
            .with_transform_threads(Threads::ONE);
            let out = transcode_with(&png, ImageFormat::Png, &opts, &capture).unwrap();
            let actual = rgba8_to_grid(&capture.take_rows(), exp_w, exp_h);
            assert_eq!(
                actual, expected,
                "EXIF {exif} + ({rotation:?}, flip={flip}, flop={flop}) mismatch"
            );

            // When EXIF and user transform cancel to identity, ZERO orientation buffer!
            if (exif == 6 && rotation == Rotation::Deg270 && !flip && !flop)
                || (exif == 8 && rotation == Rotation::Deg90 && !flip && !flop)
                || (exif == 3 && rotation == Rotation::Deg180 && !flip && !flop)
                || (exif == 4 && rotation == Rotation::None && flip && !flop)
                || (exif == 2 && rotation == Rotation::None && !flip && flop)
            {
                assert_eq!(
                    out.report.orientation_buffer_bytes, 0,
                    "EXIF {exif} + ({rotation:?}, {flip}, {flop}) must cancel with 0 orientation bytes"
                );
                assert_eq!(out.report.decoder_work.wrapper_copied_bytes, 0);
            }
        }
    }

    // Real JPEG fixture: EXIF 6 (`jpeg-6.jpg`) + user Deg270 cancels to Identity (0 buffer bytes)!
    let jpeg6 = include_bytes!("fixtures/orientation/jpeg-6.jpg");
    let meta6 = inspect(jpeg6, ImageFormat::Jpeg, &InspectionLimits::default()).unwrap();
    let cancel_opts = TransformOptions::new(OutputGeometry::Exact {
        width: meta6.stored_width,
        height: meta6.stored_height,
    })
    .with_output(OutputSettings::WebP(WebpOptions::default()))
    .with_profile_policy(InputProfilePolicy::AssumeSrgbIfMissing)
    .with_rotation(Rotation::Deg270)
    .with_transform_threads(Threads::ONE);
    let cancel_out = transcode_with(jpeg6, ImageFormat::Jpeg, &cancel_opts, &capture).unwrap();
    assert_eq!(cancel_out.report.orientation_buffer_bytes, 0);
    assert_eq!(cancel_out.report.decoder_work.wrapper_copied_bytes, 0);

    // Real JPEG fixture: EXIF 1 (`jpeg-1.jpg`) + flop streams in O(1 row) (`orientation_buffer_bytes == 0`)!
    let jpeg1 = include_bytes!("fixtures/orientation/jpeg-1.jpg");
    let meta1 = inspect(jpeg1, ImageFormat::Jpeg, &InspectionLimits::default()).unwrap();
    let flop_opts = TransformOptions::new(OutputGeometry::Exact {
        width: meta1.width,
        height: meta1.height,
    })
    .with_output(OutputSettings::WebP(WebpOptions::default()))
    .with_profile_policy(InputProfilePolicy::AssumeSrgbIfMissing)
    .with_flop(true)
    .with_transform_threads(Threads::ONE);
    let flop_out = transcode_with(jpeg1, ImageFormat::Jpeg, &flop_opts, &capture).unwrap();
    assert_eq!(
        flop_out.report.orientation_buffer_bytes, 0,
        "streaming JPEG + flop must use O(1 row) streaming with 0 orientation buffer bytes"
    );
}

#[cfg(all(feature = "jpeg-read", feature = "webp-write"))]
#[test]
fn jpeg_half_scale_decode_uses_post_transform_dimensions() {
    // JPEG shrink-on-load (`DecodeScaling::JpegHalf`) respects post-transform
    // dimensions on an even-dimension fixture (`jpeg-1.jpg` is 24×16; after
    // Deg90 it is 16×24, so requesting 4×6 triggers half-scale decode 8×12 in
    // display space and 12×8 in stored codec space).
    let jpeg1 = include_bytes!("fixtures/orientation/jpeg-1.jpg");
    let capture = Capture::new();
    let shrink_opts = TransformOptions::new(OutputGeometry::Exact {
        width: 4,
        height: 6,
    })
    .with_output(OutputSettings::WebP(WebpOptions::default()))
    .with_profile_policy(InputProfilePolicy::AssumeSrgbIfMissing)
    .with_rotation(Rotation::Deg90)
    .with_decode_scaling(DecodeScaling::JpegHalf)
    .with_transform_threads(Threads::ONE);
    let shrink_out = transcode_with(jpeg1, ImageFormat::Jpeg, &shrink_opts, &capture).unwrap();
    assert_eq!((shrink_out.width, shrink_out.height), (4, 6));
    assert_eq!(
        shrink_out.report.decoder_work.decode_scaling_achieved,
        DecodeScaling::JpegHalf,
        "even-dimension 24×16 JPEG rotated 90° to 4×6 must achieve JpegHalf"
    );
    assert_eq!(shrink_out.report.decoder_work.crop, Crop::new(0, 0, 16, 24));
    assert_eq!(
        shrink_out.report.decoder_work.requested,
        Crop::new(0, 0, 8, 12)
    );
    assert_eq!(
        shrink_out.report.decoder_work.codec_request,
        Crop::new(0, 0, 12, 8)
    );
}

// ---------------------------------------------------------------------------
// 3. Interaction with Crop, Resize, and Focus::Metadata (IPTC & MWG XMP)
// ---------------------------------------------------------------------------

#[cfg(all(feature = "png-read", feature = "png-write"))]
#[test]
fn crop_resize_and_focus_metadata_follow_post_transform_coordinates() {
    // 16×8 four-quadrant image: TL=Red, TR=Green, BL=Blue, BR=Yellow.
    let quad = four_quadrant_rgb8(16, 8);
    let png = build_srgb_rgb8_png(16, 8, &quad);
    let capture = Capture::new();

    // After Deg90 (90° CW), 16×8 becomes 8×16:
    // - Top-Left (0..4, 0..8) is old Bottom-Left (Blue)
    // - Top-Right (4..8, 0..8) is old Top-Left (Red)
    // - Bottom-Left (0..4, 8..16) is old Bottom-Right (Yellow)
    // - Bottom-Right (4..8, 8..16) is old Top-Right (Green)
    let crop_tr = TransformOptions::new(OutputGeometry::Exact {
        width: 2,
        height: 4,
    })
    .with_output(OutputSettings::WebP(WebpOptions::default()))
    .with_rotation(Rotation::Deg90)
    .with_crop(Some(Crop::new(4, 0, 4, 8)))
    .with_transform_threads(Threads::ONE);
    transcode_with(&png, ImageFormat::Png, &crop_tr, &capture).unwrap();
    let rows = capture.take_rows();
    for px in rows.as_chunks::<4>().0 {
        assert_eq!(
            px,
            &[240, 20, 20, 255],
            "expected Red from post-Deg90 top-right"
        );
    }

    // MWG Face region in upright coordinates centered at top-left (Red: x=0.125, y=0.25, w=0.25, h=0.25).
    // With flop (horizontal mirror), Red moves to top-right (x=0.875, y=0.25).
    // A square 1:1 aspect crop (`8×8` from `16×8`) with `Focus::Metadata` MUST select the right half
    // (where Red & Yellow now live) rather than the left half (Green & Blue)!
    let mwg_xmp = r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description xmlns:mwg-rs="http://www.metadataworkinggroup.com/schemas/regions/" xmlns:stArea="http://ns.adobe.com/xmp/sType/Area#"><mwg-rs:Regions><mwg-rs:RegionList><rdf:Bag><rdf:li rdf:parseType="Resource"><mwg-rs:Type>Face</mwg-rs:Type><mwg-rs:Area stArea:x="0.125" stArea:y="0.25" stArea:w="0.2" stArea:h="0.2" stArea:unit="normalized"/></rdf:li></rdf:Bag></mwg-rs:RegionList></mwg-rs:Regions></rdf:Description></rdf:RDF></x:xmpmeta>"#;
    let mwg_itxt = build_xmp_itxt(mwg_xmp);
    let mwg_png = build_png_with_chunks(
        16,
        8,
        8,
        2,
        &[(*b"sRGB", &[0]), (*b"iTXt", &mwg_itxt)],
        &quad,
    );
    let engine = Engine::new(Threads::ONE).unwrap();
    let recipe_flop = Recipe::new()
        .with_flop(true)
        .variant(RecipeCrop::aspect(1, 1).focus(Focus::Metadata))
        .widths([8])
        .formats([OutputFormat::Png]);
    let res_flop = engine
        .run(Source::bytes(&mwg_png, ImageFormat::Png), &recipe_flop)
        .unwrap();
    let target = &res_flop.targets[0];
    assert_eq!(target.focus_used, ResolvedFocus::MetadataMwg);
    assert_eq!(
        target.crop.x(),
        8,
        "flopped MWG focus must move crop to right half"
    );
    assert_eq!(target.crop.y(), 0);
    let decoded = decode_to_rgba8(&target.bytes, ImageFormat::Png, 8, 8);
    // Top-left of right-half crop of flopped image is Red!
    assert_eq!(&decoded[0..4], &[240, 20, 20, 255]);

    // IPTC RegionBoundary (stored coordinates) at top-left (Red: rbX=0.05, rbY=0.05, rbW=0.2, rbH=0.2).
    // With Deg90 (90° CW), 16×8 becomes 8×16 and Red moves to the top half (y=0..8).
    // A 1:1 aspect crop (`8×8` from `8×16`) with `Focus::Metadata` MUST select the top half (`y=0`).
    let iptc_xmp = r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description xmlns:Iptc4xmpExt="http://iptc.org/std/Iptc4xmpExt/2008-02-29/"><Iptc4xmpExt:ImageRegion><rdf:Bag><rdf:li rdf:parseType="Resource"><Iptc4xmpExt:RegionBoundary Iptc4xmpExt:rbShape="rectangle" Iptc4xmpExt:rbUnit="relative" Iptc4xmpExt:rbX="0.05" Iptc4xmpExt:rbY="0.05" Iptc4xmpExt:rbW="0.2" Iptc4xmpExt:rbH="0.2"/></rdf:li></rdf:Bag></Iptc4xmpExt:ImageRegion></rdf:Description></rdf:RDF></x:xmpmeta>"#;
    let iptc_itxt = build_xmp_itxt(iptc_xmp);
    let iptc_png = build_png_with_chunks(
        16,
        8,
        8,
        2,
        &[(*b"sRGB", &[0]), (*b"iTXt", &iptc_itxt)],
        &quad,
    );
    let recipe_rot90 = Recipe::new()
        .with_rotation(Rotation::Deg90)
        .variant(RecipeCrop::aspect(1, 1).focus(Focus::Metadata))
        .widths([8])
        .formats([OutputFormat::Png]);
    let res_rot90 = engine
        .run(Source::bytes(&iptc_png, ImageFormat::Png), &recipe_rot90)
        .unwrap();
    assert_eq!(res_rot90.targets[0].focus_used, ResolvedFocus::MetadataIptc);
    assert_eq!(res_rot90.targets[0].crop.x(), 0);
    assert_eq!(
        res_rot90.targets[0].crop.y(),
        0,
        "Deg90 IPTC top-left focus stays in top half"
    );

    // Now flip vertically too (`Deg90 + flip`): old Red moves to bottom-right (y=8..16)!
    let recipe_rot90_flip = Recipe::new()
        .with_rotation(Rotation::Deg90)
        .with_flip(true)
        .variant(RecipeCrop::aspect(1, 1).focus(Focus::Metadata))
        .widths([8])
        .formats([OutputFormat::Png]);
    let res_rot90_flip = engine
        .run(
            Source::bytes(&iptc_png, ImageFormat::Png),
            &recipe_rot90_flip,
        )
        .unwrap();
    assert_eq!(
        res_rot90_flip.targets[0].crop.y(),
        8,
        "Deg90+flip IPTC focus must move crop to bottom half"
    );
}

// ---------------------------------------------------------------------------
// 4. 16-bit PNG & HDR (`Preserve` and `ToneMapToSdr`) bit-exact permutation
// ---------------------------------------------------------------------------

#[cfg(all(feature = "png-read", feature = "png-write"))]
#[test]
#[allow(clippy::too_many_lines)]
fn sixteen_bit_png_and_hdr_preserve_and_tonemap_permute_bit_identically() {
    // Build an asymmetric 4×3 16-bit RGB grid with unique 16-bit samples per pixel.
    let grid16: Grid<[u16; 3]> = (0..3_u16)
        .map(|y| {
            (0..4_u16)
                .map(|x| {
                    [
                        (x * 11000 + y * 3000 + 1234),
                        (y * 15000 + x * 2000 + 5678),
                        ((x + 1) * 7000 + (y + 1) * 9000),
                    ]
                })
                .collect()
        })
        .collect();
    let raw16: Vec<u8> = grid16
        .iter()
        .flat_map(|row| {
            row.iter()
                .flat_map(|px| px.iter().flat_map(|c| c.to_be_bytes()))
        })
        .collect();

    // (a) 16-bit sRGB PNG bit-exact permutation.
    let srgb16_png = build_png_with_chunks(4, 3, 16, 2, &[(*b"sRGB", &[0])], &raw16);
    let capture16 = Capture16::new(false);
    for (rot, flip, flop) in [
        (Rotation::Deg90, false, false),
        (Rotation::Deg180, false, false),
        (Rotation::Deg270, false, false),
        (Rotation::None, true, false),
        (Rotation::None, false, true),
        (Rotation::Deg90, true, false),
    ] {
        let expected = ref_user(&grid16, rot, flip, flop);
        let w = u32::try_from(expected[0].len()).unwrap();
        let h = u32::try_from(expected.len()).unwrap();
        let opts = TransformOptions::new(OutputGeometry::Exact {
            width: w,
            height: h,
        })
        .with_output(OutputSettings::Png(
            PngOptions::default().with_depth(BitDepth::Exact(16)),
        ))
        .with_rotation(rot)
        .with_flip(flip)
        .with_flop(flop)
        .with_transform_threads(Threads::ONE);
        let out = transcode_with(&srgb16_png, ImageFormat::Png, &opts, &capture16).unwrap();
        assert_eq!(out.report.output_depth, 16);
        let got = capture16.take();
        let flat_exp: Vec<u16> = expected
            .iter()
            .flat_map(|row| row.iter().flat_map(|px| [px[0], px[1], px[2], 65535]))
            .collect();
        assert_eq!(
            got, flat_exp,
            "16-bit sRGB pixel mismatch for rot={rot:?}, flip={flip}, flop={flop}"
        );
    }

    // (b) 16-bit HDR PQ BT.2020 PNG under `HdrPolicy::Preserve` (bit-exact round-trip
    // through PNG output and back!).
    let hdr_cicp: [u8; 4] = [9, 16, 0, 1]; // BT.2020, PQ, Identity RGB, Full range
    let hdr16_png = build_png_with_chunks(4, 3, 16, 2, &[(*b"cICP", &hdr_cicp)], &raw16);
    let hdr_opts = TransformOptions::new(OutputGeometry::Exact {
        width: 3,
        height: 4,
    })
    .with_output(OutputSettings::Png(
        PngOptions::default().with_depth(BitDepth::Exact(16)),
    ))
    .with_hdr_policy(HdrPolicy::Preserve)
    .with_rotation(Rotation::Deg90)
    .with_flop(true)
    .with_transform_threads(Threads::ONE);
    let hdr_out = transcode(&hdr16_png, ImageFormat::Png, &hdr_opts).unwrap();
    assert!(hdr_out.report.hdr_output.is_some());
    assert_eq!(hdr_out.report.output_depth, 16);
    assert_eq!((hdr_out.width, hdr_out.height), (3, 4));
    // Read back the emitted HDR PNG and verify every 16-bit code matches within 1 ULP of
    // PQ OETF(EOTF(v)) (exact permutation of the non-transformed HDR preserve output).
    let capture_hdr = Capture16::new(true);
    let readback_opts = TransformOptions::new(OutputGeometry::Exact {
        width: 3,
        height: 4,
    })
    .with_output(OutputSettings::Png(
        PngOptions::default().with_depth(BitDepth::Exact(16)),
    ))
    .with_hdr_policy(HdrPolicy::Preserve)
    .with_transform_threads(Threads::ONE);
    transcode_with(
        &hdr_out.bytes,
        ImageFormat::Png,
        &readback_opts,
        &capture_hdr,
    )
    .unwrap();
    let got_hdr = capture_hdr.take();
    // Compare against preserving identity first, then permuting the 16-bit grid.
    let id_hdr_opts = TransformOptions::new(OutputGeometry::Exact {
        width: 4,
        height: 3,
    })
    .with_output(OutputSettings::Png(
        PngOptions::default().with_depth(BitDepth::Exact(16)),
    ))
    .with_hdr_policy(HdrPolicy::Preserve)
    .with_transform_threads(Threads::ONE);
    transcode_with(&hdr16_png, ImageFormat::Png, &id_hdr_opts, &capture_hdr).unwrap();
    let id_hdr = capture_hdr.take();
    let id_grid: Grid<[u16; 4]> = id_hdr
        .as_chunks::<16>()
        .0
        .iter()
        .map(|row| row.as_chunks::<4>().0.to_vec())
        .collect();
    let expected_hdr: Vec<u16> = ref_user(&id_grid, Rotation::Deg90, false, true)
        .into_iter()
        .flat_map(|row| row.into_iter().flatten())
        .collect();
    assert_eq!(
        got_hdr, expected_hdr,
        "HDR Preserve + Deg90 + flop must be bit-identical to permuting the preserved HDR pixels"
    );

    // (c) HDR `ToneMapToSdr` + Deg270 + flip matches permuting the tone-mapped SDR grid.
    let capture8 = Capture::new();
    let tm_id_opts = TransformOptions::new(OutputGeometry::Exact {
        width: 4,
        height: 3,
    })
    .with_output(OutputSettings::WebP(WebpOptions::default()))
    .with_hdr_policy(HdrPolicy::ToneMapToSdr(HdrToneMapOptions::default()))
    .with_transform_threads(Threads::ONE);
    transcode_with(&hdr16_png, ImageFormat::Png, &tm_id_opts, &capture8).unwrap();
    let tm_id_grid = rgba8_to_grid(&capture8.take_rows(), 4, 3);

    let tm_rot_opts = TransformOptions::new(OutputGeometry::Exact {
        width: 3,
        height: 4,
    })
    .with_output(OutputSettings::WebP(WebpOptions::default()))
    .with_hdr_policy(HdrPolicy::ToneMapToSdr(HdrToneMapOptions::default()))
    .with_rotation(Rotation::Deg270)
    .with_flip(true)
    .with_transform_threads(Threads::ONE);
    let tm_rot_out = transcode_with(&hdr16_png, ImageFormat::Png, &tm_rot_opts, &capture8).unwrap();
    assert!(tm_rot_out.report.hdr_tone_mapping.is_some());
    assert!(
        tm_rot_out
            .report
            .discarded
            .contains(Discarded::HdrDynamicRange)
    );
    let tm_rot_grid = rgba8_to_grid(&capture8.take_rows(), 3, 4);
    assert_eq!(
        tm_rot_grid,
        ref_user(&tm_id_grid, Rotation::Deg270, true, false),
        "HDR ToneMapToSdr + Deg270 + flip must match permuted tone-mapped SDR pixels"
    );
}

// ---------------------------------------------------------------------------
// 5. AVIF input -> AVIF output: Native YUV fast path NEVER bypasses transform!
// ---------------------------------------------------------------------------

#[cfg(all(feature = "avif-read", feature = "avif-write", feature = "png-read"))]
#[test]
fn avif_native_yuv_never_bypasses_explicit_transform() {
    // Encode an asymmetric 16×8 4:2:0 AVIF from a 4-quadrant PNG.
    let quad = four_quadrant_rgb8(16, 8);
    let png = build_srgb_rgb8_png(16, 8, &quad);
    let enc_opts = TransformOptions::new(OutputGeometry::Exact {
        width: 16,
        height: 8,
    })
    .with_output(OutputSettings::Avif(
        AvifOptions::default()
            .with_quality(100)
            .with_speed(10)
            .with_chroma(ChromaSubsampling::Yuv420),
    ))
    .with_transform_threads(Threads::ONE);
    let avif = transcode(&png, ImageFormat::Png, &enc_opts).unwrap().bytes;

    // (a) Strict native YUV MUST refuse any non-identity explicit transform with NativeYuvPrecondition.
    for (rot, flip, flop, w, h) in [
        (Rotation::Deg90, false, false, 8, 16),
        (Rotation::Deg180, false, false, 16, 8),
        (Rotation::Deg270, false, false, 8, 16),
        (Rotation::None, true, false, 16, 8),
        (Rotation::None, false, true, 16, 8),
    ] {
        let strict_opts = TransformOptions::new(OutputGeometry::Exact {
            width: w,
            height: h,
        })
        .with_output(OutputSettings::Avif(
            AvifOptions::default()
                .with_quality(100)
                .with_speed(10)
                .with_chroma(ChromaSubsampling::Yuv420),
        ))
        .with_native_yuv_policy(NativeYuvPolicy::GammaDomainStrict)
        .with_rotation(rot)
        .with_flip(flip)
        .with_flop(flop)
        .with_transform_threads(Threads::ONE);
        let err = transcode(&avif, ImageFormat::Avif, &strict_opts)
            .expect_err("strict native YUV must refuse non-identity explicit transform");
        assert_eq!(err.kind(), ProcessingErrorKind::UnsupportedInput);
        assert_eq!(
            err.refusal_reason(),
            Some(RefusalReason::NativeYuvPrecondition)
        );
    }

    // (b) Fallback native YUV MUST fall back explicitly to LinearRgb AND actually transform pixels!
    let fb_opts = TransformOptions::new(OutputGeometry::Exact {
        width: 8,
        height: 16,
    })
    .with_output(OutputSettings::Avif(
        AvifOptions::default()
            .with_quality(100)
            .with_speed(10)
            .with_chroma(ChromaSubsampling::Yuv420),
    ))
    .with_native_yuv_policy(NativeYuvPolicy::GammaDomainOrFallback)
    .with_rotation(Rotation::Deg90)
    .with_transform_threads(Threads::ONE);
    let fb_out = transcode(&avif, ImageFormat::Avif, &fb_opts).unwrap();
    assert_eq!(fb_out.report.execution_path, ExecutionPath::LinearRgb);
    assert_eq!(fb_out.report.avoided_rgb_materialization_bytes, 0);
    assert_eq!((fb_out.width, fb_out.height), (8, 16));
    let decoded = decode_to_rgba8(&fb_out.bytes, ImageFormat::Avif, 8, 16);
    // After Deg90, Top-Left (1, 1) must be Blue (old BL), Top-Right (6, 1) must be Red (old TL).
    let tl = &decoded[(8 + 1) * 4..(8 + 1) * 4 + 3];
    let tr = &decoded[(8 + 6) * 4..(8 + 6) * 4 + 3];
    assert!(
        tl[2] > 180 && tl[0] < 80,
        "expected Blue at TL after Deg90, got {tl:?}"
    );
    assert!(
        tr[0] > 180 && tr[1] < 80,
        "expected Red at TR after Deg90, got {tr:?}"
    );

    // (c) AVIF with `irot=3` (EXIF 6, 90° CW) + explicit `Deg270` cancels to Identity ->
    // zero orientation buffer, and when chroma/matrix match, admits native YUV passthrough!
    let avif6 = include_bytes!("fixtures/orientation/avif-6.avif");
    let cancel_native_opts = TransformOptions::new(OutputGeometry::Exact {
        width: 24,
        height: 16,
    })
    .with_output(OutputSettings::Avif(
        AvifOptions::default()
            .with_quality(100)
            .with_speed(10)
            .with_chroma(ChromaSubsampling::Yuv420),
    ))
    .with_profile_policy(InputProfilePolicy::AssumeSrgbIfMissing)
    .with_native_yuv_policy(NativeYuvPolicy::GammaDomainStrict)
    .with_rotation(Rotation::Deg270)
    .with_transform_threads(Threads::ONE);
    let cancel_native = transcode(avif6, ImageFormat::Avif, &cancel_native_opts).unwrap();
    assert_eq!(cancel_native.report.orientation_buffer_bytes, 0);
    assert_eq!(
        cancel_native.report.execution_path,
        ExecutionPath::NativeYuvCropPassthrough,
        "EXIF 6 + Deg270 cancels to identity, admitting native YUV passthrough"
    );
}

// ---------------------------------------------------------------------------
// 6. JPEG output + EXIF metadata preservation never double-rotates
// ---------------------------------------------------------------------------

#[cfg(all(feature = "jpeg-read", feature = "jpeg-write"))]
#[test]
fn jpeg_output_with_exif_preservation_omits_orientation_after_transform() {
    let base_jpeg = include_bytes!("fixtures/sample.jpg");
    let orient6 = 6_u16.to_le_bytes();
    let tiff = build_test_tiff(&[
        (0x0112, 3, 1, &orient6),
        (0x010F, 2, 12, b"FerrismaCam\0"),
        (0x013B, 2, 4, b"Ada\0"),
    ]);
    let oriented_jpeg = inject_jpeg_exif(base_jpeg, &tiff);
    let meta = inspect(
        &oriented_jpeg,
        ImageFormat::Jpeg,
        &InspectionLimits::default(),
    )
    .unwrap();

    // Test both a non-cancelling transform (EXIF 6 + Deg90 = Deg180) and a
    // cancelling transform (EXIF 6 + Deg270 = Identity) under KeepSafe and RightsOnly.
    for (rot, flip, exp_w, exp_h) in [
        (Rotation::Deg90, true, meta.stored_width, meta.stored_height),
        (
            Rotation::Deg270,
            false,
            meta.stored_width,
            meta.stored_height,
        ),
        (Rotation::None, true, meta.width, meta.height),
    ] {
        for policy in [MetadataPolicy::KeepSafe, MetadataPolicy::RightsOnly] {
            let opts = TransformOptions::new(OutputGeometry::Exact {
                width: exp_w,
                height: exp_h,
            })
            .with_output(OutputSettings::Jpeg(JpegOptions::default()))
            .with_profile_policy(InputProfilePolicy::AssumeSrgbIfMissing)
            .with_metadata_policy(policy)
            .with_rotation(rot)
            .with_flip(flip)
            .with_transform_threads(Threads::ONE);
            let out = transcode(&oriented_jpeg, ImageFormat::Jpeg, &opts).unwrap();
            assert!(out.report.preserved_metadata.exif, "{policy:?} {rot:?}");

            // Emitted EXIF MUST NOT contain tag 0x0112 (normalized to implicit 1 / Normal
            // per ADR-0052), while Artist (0x013B) is preserved.
            let emitted_tiff =
                extract_jpeg_exif_app1(&out.bytes).expect("JPEG output should carry EXIF");
            let tags = parse_tiff_ifd0_tags(&emitted_tiff);
            assert!(
                !tags.contains(&0x0112),
                "emitted JPEG EXIF must omit Orientation (0x0112) so viewers never double-rotate: {tags:x?}"
            );
            assert!(tags.contains(&0x013B), "Artist must be preserved");
            if policy == MetadataPolicy::KeepSafe {
                assert!(
                    tags.contains(&0x010F),
                    "Make must be preserved under KeepSafe"
                );
            }

            // Re-inspecting the emitted JPEG confirms upright == stored (Orientation 1).
            let out_meta =
                inspect(&out.bytes, ImageFormat::Jpeg, &InspectionLimits::default()).unwrap();
            assert_eq!(out_meta.width, out_meta.stored_width);
            assert_eq!(out_meta.height, out_meta.stored_height);
            assert_eq!((out_meta.width, out_meta.height), (exp_w, exp_h));
        }
    }
}

// ---------------------------------------------------------------------------
// 7. All 5 output formats (AVIF, WebP, PNG, JPEG, JXL) agree on transforms
// ---------------------------------------------------------------------------

#[cfg(all(
    feature = "png-read",
    feature = "png-write",
    feature = "webp-read",
    feature = "webp-write",
    feature = "avif-read",
    feature = "avif-write",
    feature = "jpeg-read",
    feature = "jpeg-write",
    feature = "jpeg-xl-read",
    feature = "jpeg-xl-write"
))]
#[test]
fn all_five_output_formats_preserve_transformed_geometry_and_quadrants() {
    let quad = four_quadrant_rgb8(16, 8);
    let png = build_srgb_rgb8_png(16, 8, &quad);

    // Apply Deg90 + flop (which equals transpose, EXIF 5): 16×8 -> 8×16.
    // Old TL (Red) -> TL; Old TR (Green) -> BL; Old BL (Blue) -> TR; Old BR (Yellow) -> BR.
    let outputs: [(OutputSettings, ImageFormat); 5] = [
        (
            OutputSettings::Avif(AvifOptions::default().with_quality(100).with_speed(10)),
            ImageFormat::Avif,
        ),
        (
            OutputSettings::WebP(WebpOptions::Lossless(WebpLossless::new(0))),
            ImageFormat::WebP,
        ),
        (OutputSettings::Png(PngOptions::default()), ImageFormat::Png),
        (
            OutputSettings::Jpeg(JpegOptions::default().with_quality(98)),
            ImageFormat::Jpeg,
        ),
        (
            OutputSettings::JpegXl(JpegXlOptions::Lossless(JpegXlLossless::default())),
            ImageFormat::JpegXl,
        ),
    ];

    for (settings, read_fmt) in outputs {
        let opts = TransformOptions::new(OutputGeometry::Exact {
            width: 8,
            height: 16,
        })
        .with_output(settings)
        .with_rotation(Rotation::Deg90)
        .with_flop(true)
        .with_transform_threads(Threads::ONE);
        let out = transcode(&png, ImageFormat::Png, &opts).unwrap();
        assert_eq!((out.width, out.height), (8, 16), "{read_fmt:?}");
        let rgba = decode_to_rgba8(&out.bytes, read_fmt, 8, 16);
        let sample = |x: usize, y: usize| {
            let idx = (y * 8 + x) * 4;
            [rgba[idx], rgba[idx + 1], rgba[idx + 2]]
        };
        let tl = sample(1, 2);
        let tr = sample(6, 2);
        let bl = sample(1, 13);
        let br = sample(6, 13);
        assert!(
            tl[0] > 200 && tl[1] < 60 && tl[2] < 60,
            "{read_fmt:?} TL={tl:?}"
        );
        assert!(
            tr[2] > 200 && tr[0] < 60 && tr[1] < 60,
            "{read_fmt:?} TR={tr:?}"
        );
        assert!(
            bl[1] > 200 && bl[0] < 60 && bl[2] < 60,
            "{read_fmt:?} BL={bl:?}"
        );
        assert!(
            br[0] > 200 && br[1] > 200 && br[2] < 60,
            "{read_fmt:?} BR={br:?}"
        );
    }
}

// ---------------------------------------------------------------------------
// 8. Recipe parity, hash canonicalization, parallel parity, and MemoryBudget
// ---------------------------------------------------------------------------

#[cfg(all(feature = "png-read", feature = "png-write", feature = "webp-write"))]
#[test]
#[allow(clippy::too_many_lines)]
fn recipe_parity_parallel_parity_and_tight_memory_budget() {
    // 72×80 image (>= 64 display rows so transposing orientations exercise
    // `OrientedSource`'s parallel gather pool AND `parallel_execute`!).
    let stored = asymmetric_rgba8_grid(72, 80);
    let mut raw = grid_to_rgba8(&stored);
    // Include one hidden-color pixel (alpha=0, nonzero RGB) in the bottom-right corner
    // to verify multi-target `HiddenColorProbe` stored_rect mapping under transpose!
    let last = raw.len() - 4;
    raw[last..last + 4].copy_from_slice(&[200, 100, 50, 0]);
    let png = build_srgb_rgba8_png(72, 80, &raw);

    // (a) Parallel vs single-threaded byte-for-byte parity in `transcode`.
    for (rot, flip, flop, w, h) in [
        (Rotation::Deg90, false, false, 40, 36),
        (Rotation::Deg270, true, false, 40, 36),
        (Rotation::Deg180, false, false, 36, 40),
        (Rotation::None, true, false, 36, 40),
        (Rotation::None, false, true, 36, 40),
    ] {
        let single = TransformOptions::new(OutputGeometry::Exact {
            width: w,
            height: h,
        })
        .with_output(OutputSettings::Png(PngOptions::default()))
        .with_rotation(rot)
        .with_flip(flip)
        .with_flop(flop)
        .with_transform_threads(Threads::ONE);
        let parallel = single
            .clone()
            .with_transform_threads(Threads::Count(NonZeroUsize::new(4).unwrap()));
        let out_1 = transcode(&png, ImageFormat::Png, &single).unwrap();
        let out_4 = transcode(&png, ImageFormat::Png, &parallel).unwrap();
        assert_eq!(
            out_1.bytes, out_4.bytes,
            "parallel vs single-threaded mismatch for ({rot:?}, {flip}, {flop})"
        );
    }

    // (b) `Recipe` vs `transcode` byte-for-byte parity + multi-target hidden-color crop probe!
    let recipe_rot90 = Recipe::new()
        .with_rotation(Rotation::Deg90)
        .with_flop(true)
        .variant(RecipeCrop::rect(0, 0, 40, 36))
        .widths([20])
        .formats([OutputFormat::Png])
        .variant(RecipeCrop::rect(40, 36, 40, 36))
        .widths([20])
        .formats([OutputFormat::Png, OutputFormat::WebP]);
    let engine = Engine::new(Threads::Count(NonZeroUsize::new(4).unwrap())).unwrap();
    let recipe_out = engine
        .run(Source::bytes(&png, ImageFormat::Png), &recipe_rot90)
        .unwrap();
    assert_eq!(recipe_out.report.decoder_requests, 1);
    assert_eq!(recipe_out.targets.len(), 3);

    // Target 0 (top-left crop of transposed image) has NO hidden color; target 1 (bottom-right) DOES!
    assert!(
        !recipe_out.targets[0]
            .report
            .discarded
            .contains(Discarded::HiddenColor)
    );
    assert!(
        recipe_out.targets[1]
            .report
            .discarded
            .contains(Discarded::HiddenColor)
    );

    let direct_opts = TransformOptions::new(OutputGeometry::Resize(
        ResizeOptions::default().with_width(20),
    ))
    .with_output(OutputSettings::Png(PngOptions::default()))
    .with_rotation(Rotation::Deg90)
    .with_flop(true)
    .with_crop(Some(Crop::new(0, 0, 40, 36)))
    .with_transform_threads(Threads::ONE);
    let direct_out = transcode(&png, ImageFormat::Png, &direct_opts).unwrap();
    assert_eq!(
        recipe_out.targets[0].bytes, direct_out.bytes,
        "Recipe target must be byte-identical to transcode"
    );

    // (c) `Recipe::hash()` canonicalization:
    // - Default recipe hash is unchanged when explicit transform reduces to identity.
    // - `flip + flop` hashes identically to `Deg180`.
    // - Distinct non-identity transforms produce distinct hashes.
    let base_recipe = Recipe::new()
        .variant(RecipeCrop::full())
        .widths([32])
        .formats([OutputFormat::Png]);
    let cancel_recipe = base_recipe
        .clone()
        .with_rotation(Rotation::Deg180)
        .with_flip(true)
        .with_flop(true);
    assert_eq!(base_recipe.hash(), cancel_recipe.hash());
    assert_eq!(base_recipe.canonical_json(), cancel_recipe.canonical_json());

    let flip_flop_recipe = base_recipe.clone().with_flip(true).with_flop(true);
    let deg180_recipe = base_recipe.clone().with_rotation(Rotation::Deg180);
    assert_eq!(flip_flop_recipe.hash(), deg180_recipe.hash());
    assert_ne!(base_recipe.hash(), deg180_recipe.hash());
    assert_ne!(
        base_recipe.clone().with_rotation(Rotation::Deg90).hash(),
        deg180_recipe.hash()
    );

    // (d) Tight `MemoryBudget` enforcement in both `transcode` and `Recipe`:
    // A 72×80 RGBA8 frame needs 23,040 bytes for `OrientedSource`'s stored-order buffer.
    // A 12,000-byte budget MUST reject Deg90 with ResourceExhausted (both transcode & Recipe),
    // while EXIF 6 + Deg270 cancellation succeeds under a budget too tight for full-frame orientation!
    let tight_budget = 12_000_usize;
    let tight_transcode = TransformOptions::new(OutputGeometry::Exact {
        width: 80,
        height: 72,
    })
    .with_output(OutputSettings::Png(PngOptions::default()))
    .with_rotation(Rotation::Deg90)
    .with_max_managed_bytes(tight_budget)
    .with_transform_threads(Threads::ONE);
    let err = transcode(&png, ImageFormat::Png, &tight_transcode)
        .expect_err("tight budget must refuse Deg90 materialization");
    assert_eq!(err.kind(), ProcessingErrorKind::ResourceExhausted);

    let tight_recipe = Recipe::new()
        .with_rotation(Rotation::Deg90)
        .variant(RecipeCrop::full())
        .widths([80])
        .formats([OutputFormat::Png])
        .with_limits(
            ferrisma::recipe::RecipeLimits::default().with_max_managed_bytes(tight_budget),
        );
    let recipe_err = engine
        .run(Source::bytes(&png, ImageFormat::Png), &tight_recipe)
        .expect_err("tight recipe budget must refuse Deg90 materialization");
    assert_eq!(recipe_err.kind(), ProcessingErrorKind::ResourceExhausted);

    // Now tag the 72×80 PNG with EXIF 6 and apply Deg270 -> cancels to Identity (0 orientation buffer)!
    let tiff6 = tiff_orientation(6);
    let png_exif6 =
        build_png_with_chunks(72, 80, 8, 6, &[(*b"sRGB", &[0]), (*b"eXIf", &tiff6)], &raw);
    let tight_cancel = TransformOptions::new(OutputGeometry::Exact {
        width: 72,
        height: 80,
    })
    .with_output(OutputSettings::Png(PngOptions::default()))
    .with_rotation(Rotation::Deg270)
    .with_max_managed_bytes(tight_budget)
    .with_transform_threads(Threads::ONE);
    let ok = transcode(&png_exif6, ImageFormat::Png, &tight_cancel).unwrap();
    assert_eq!(ok.report.orientation_buffer_bytes, 0);
}

// ---------------------------------------------------------------------------
// 9. CLI end-to-end tests (`--rotate=`, `--flip`, `--flop`)
// ---------------------------------------------------------------------------

#[cfg(all(feature = "png-read", feature = "png-write"))]
#[test]
fn cli_rotate_flip_flop_end_to_end_and_rejects_non_orthogonal_angles() {
    let dir = std::env::temp_dir().join(format!(
        "ferrisma-geom-cli-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let input_path = dir.join("in.png");
    let output_path = dir.join("out.png");

    let stored = asymmetric_rgba8_grid(6, 4);
    let png = build_srgb_rgba8_png(6, 4, &grid_to_rgba8(&stored));
    std::fs::write(&input_path, &png).unwrap();

    let args: Vec<String> = vec![
        "ferrisma".into(),
        input_path.to_string_lossy().into_owned(),
        output_path.to_string_lossy().into_owned(),
        "4".into(),
        "6".into(),
        "--rotate=90".into(),
        "--flip".into(),
        "--transform-threads=1".into(),
    ];
    let code = ferrisma::cli::run(&args, None).unwrap();
    assert_eq!(code, std::process::ExitCode::SUCCESS);

    let cli_bytes = std::fs::read(&output_path).unwrap();
    let api_out = transcode(
        &png,
        ImageFormat::Png,
        &TransformOptions::new(OutputGeometry::Exact {
            width: 4,
            height: 6,
        })
        .with_output(OutputSettings::Png(PngOptions::default()))
        .with_rotation(Rotation::Deg90)
        .with_flip(true)
        .with_transform_threads(Threads::ONE),
    )
    .unwrap();
    assert_eq!(cli_bytes, api_out.bytes);

    // Non-orthogonal angle fails with exit code 2 (usage error, no silent approximation).
    let bad_args: Vec<String> = vec![
        "ferrisma".into(),
        input_path.to_string_lossy().into_owned(),
        output_path.to_string_lossy().into_owned(),
        "6".into(),
        "4".into(),
        "--rotate=45".into(),
    ];
    let bad_code = ferrisma::cli::main(&bad_args, None);
    assert_eq!(bad_code, std::process::ExitCode::from(2));

    let _ = std::fs::remove_dir_all(&dir);
}

// ---------------------------------------------------------------------------
// 10. Review Regression Tests: Centered MWG Precision, JXL IPTC Focus, and
//     Multi-Target Rotated Recipe Cancellation
// ---------------------------------------------------------------------------

#[cfg(all(feature = "png-read", feature = "png-write"))]
#[test]
fn centered_mwg_face_crop_does_not_shift_under_flop_flip_or_deg180() {
    // 16×8 image with MWG face centered at x=0.5, y=0.5, w=0.3, h=0.3.
    // A 1:1 (8×8) crop must land at x=4 identically for Identity, flop, flip,
    // and Deg180 (without floating-point drift flooring x=4 to x=3).
    let quad = four_quadrant_rgb8(16, 8);
    let mwg_xmp = r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description xmlns:mwg-rs="http://www.metadataworkinggroup.com/schemas/regions/" xmlns:stArea="http://ns.adobe.com/xmp/sType/Area#"><mwg-rs:Regions><mwg-rs:RegionList><rdf:Bag><rdf:li rdf:parseType="Resource"><mwg-rs:Type>Face</mwg-rs:Type><mwg-rs:Area stArea:x="0.5" stArea:y="0.5" stArea:w="0.3" stArea:h="0.3" stArea:unit="normalized"/></rdf:li></rdf:Bag></mwg-rs:RegionList></mwg-rs:Regions></rdf:Description></rdf:RDF></x:xmpmeta>"#;
    let mwg_itxt = build_xmp_itxt(mwg_xmp);
    let png = build_png_with_chunks(
        16,
        8,
        8,
        2,
        &[(*b"sRGB", &[0]), (*b"iTXt", &mwg_itxt)],
        &quad,
    );
    let engine = Engine::new(Threads::ONE).unwrap();

    for (rotation, flip, flop) in [
        (Rotation::None, false, false),
        (Rotation::None, false, true),
        (Rotation::None, true, false),
        (Rotation::Deg180, false, false),
    ] {
        let recipe = Recipe::new()
            .with_rotation(rotation)
            .with_flip(flip)
            .with_flop(flop)
            .variant(RecipeCrop::aspect(1, 1).focus(Focus::Metadata))
            .widths([8])
            .formats([OutputFormat::Png]);
        let out = engine
            .run(Source::bytes(&png, ImageFormat::Png), &recipe)
            .unwrap();
        let target = &out.targets[0];
        assert_eq!(target.focus_used, ResolvedFocus::MetadataMwg);
        assert_eq!(
            target.crop,
            Crop::new(4, 0, 8, 8),
            "centered MWG face shifted for rot={rotation:?}, flip={flip}, flop={flop}"
        );
    }
}

#[cfg(all(feature = "jpeg-xl-read", feature = "png-write"))]
fn wrap_jxl_codestream_with_xmp(codestream: &[u8], xmp: &str) -> Vec<u8> {
    fn push_box(out: &mut Vec<u8>, kind: [u8; 4], payload: &[u8]) {
        let len = u32::try_from(8 + payload.len()).unwrap();
        out.extend_from_slice(&len.to_be_bytes());
        out.extend_from_slice(&kind);
        out.extend_from_slice(payload);
    }

    let mut out = Vec::new();
    // JXL ISOBMFF signature box (12 bytes).
    out.extend_from_slice(b"\0\0\0\x0cJXL \r\n\x87\n");
    push_box(&mut out, *b"ftyp", b"jxl \0\0\0\0jxl ");
    push_box(&mut out, *b"xml ", xmp.as_bytes());
    push_box(&mut out, *b"jxlc", codestream);
    out
}

#[cfg(all(feature = "jpeg-xl-read", feature = "png-write"))]
#[test]
fn jxl_codestream_orientation_composes_with_user_rotation_for_iptc_focus() {
    // `jxl-6.jxl` has stored size 24×16 and codestream orientation 6 (90° CW),
    // so libjxl decodes upright 16×24 pixels.
    let codestream = include_bytes!("fixtures/orientation/jxl-6.jxl");
    let engine = Engine::new(Threads::ONE).unwrap();

    // 1. Relative IPTC region near the stored right-top corner (x=20/24..24/24,
    //    y=2/16..6/16; center ~(0.9167, 0.25)).
    //    - Under Rotation::None (effective = EXIF 6): upright 16×24 has the
    //      region near the bottom (y ~ 0.9167), so a 1:1 (16×16) crop lands
    //      at (0, 8, 16, 16).
    //    - Under Rotation::Deg270 (effective = EXIF 6 ∘ Deg270 = Identity):
    //      post-transform 24×16 has the region back on the right (x ~ 0.9167),
    //      so a 1:1 (16×16) crop lands at (8, 0, 16, 16).
    let iptc_relative = r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description xmlns:Iptc4xmpExt="http://iptc.org/std/Iptc4xmpExt/2008-02-29/"><Iptc4xmpExt:ImageRegion><rdf:Bag><rdf:li rdf:parseType="Resource"><Iptc4xmpExt:RegionBoundary Iptc4xmpExt:rbShape="rectangle" Iptc4xmpExt:rbUnit="relative" Iptc4xmpExt:rbX="0.8" Iptc4xmpExt:rbY="0.1" Iptc4xmpExt:rbW="0.15" Iptc4xmpExt:rbH="0.2"/></rdf:li></rdf:Bag></Iptc4xmpExt:ImageRegion></rdf:Description></rdf:RDF></x:xmpmeta>"#;
    let jxl_rel = wrap_jxl_codestream_with_xmp(codestream, iptc_relative);

    let recipe_none = Recipe::new()
        .variant(RecipeCrop::aspect(1, 1).focus(Focus::Metadata))
        .widths([8])
        .formats([OutputFormat::Png]);
    let out_none = engine
        .run(Source::bytes(&jxl_rel, ImageFormat::JpegXl), &recipe_none)
        .unwrap();
    assert_eq!(out_none.targets[0].focus_used, ResolvedFocus::MetadataIptc);
    assert_eq!(
        out_none.targets[0].crop,
        Crop::new(0, 8, 16, 16),
        "JXL EXIF 6 + Identity must map stored-right IPTC region to bottom of 16×24"
    );

    let recipe_270 = Recipe::new()
        .with_rotation(Rotation::Deg270)
        .variant(RecipeCrop::aspect(1, 1).focus(Focus::Metadata))
        .widths([8])
        .formats([OutputFormat::Png]);
    let out_270 = engine
        .run(Source::bytes(&jxl_rel, ImageFormat::JpegXl), &recipe_270)
        .unwrap();
    assert_eq!(out_270.targets[0].focus_used, ResolvedFocus::MetadataIptc);
    assert_eq!(
        out_270.targets[0].crop,
        Crop::new(8, 0, 16, 16),
        "JXL EXIF 6 + Deg270 cancels to Identity so stored-right IPTC stays on right of 24×16"
    );

    // 2. Pixel-unit IPTC region referencing stored 24×16 coordinates (x=20..24
    //    exceeds the upright width of 16, proving stored dimensions are used).
    let iptc_pixel = r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description xmlns:Iptc4xmpExt="http://iptc.org/std/Iptc4xmpExt/2008-02-29/"><Iptc4xmpExt:ImageRegion><rdf:Bag><rdf:li rdf:parseType="Resource"><Iptc4xmpExt:RegionBoundary Iptc4xmpExt:rbShape="rectangle" Iptc4xmpExt:rbUnit="pixel" Iptc4xmpExt:rbX="20" Iptc4xmpExt:rbY="2" Iptc4xmpExt:rbW="4" Iptc4xmpExt:rbH="4"/></rdf:li></rdf:Bag></Iptc4xmpExt:ImageRegion></rdf:Description></rdf:RDF></x:xmpmeta>"#;
    let jxl_px = wrap_jxl_codestream_with_xmp(codestream, iptc_pixel);

    let out_px_none = engine
        .run(Source::bytes(&jxl_px, ImageFormat::JpegXl), &recipe_none)
        .unwrap();
    assert_eq!(
        out_px_none.targets[0].focus_used,
        ResolvedFocus::MetadataIptc
    );
    assert_eq!(out_px_none.targets[0].crop, Crop::new(0, 8, 16, 16));

    let out_px_270 = engine
        .run(Source::bytes(&jxl_px, ImageFormat::JpegXl), &recipe_270)
        .unwrap();
    assert_eq!(
        out_px_270.targets[0].focus_used,
        ResolvedFocus::MetadataIptc
    );
    assert_eq!(out_px_270.targets[0].crop, Crop::new(8, 0, 16, 16));
}

#[cfg(all(feature = "png-read", feature = "png-write"))]
#[test]
fn mirrored_iptc_pixel_region_preserves_exact_crop_placement() {
    // 24×16 image with IPTC rbUnit="pixel", rbW=16, rbH=4:
    // - rbX=5 -> stored [5..21], under flop mirrored to [3..19] -> 16×16 crop at x=3
    // - rbX=2 -> stored [2..18], under flop mirrored to [6..22] -> 16×16 crop at x=6
    // (Both would drift by -1 pixel if normalized in float and multiplied back by 24.)
    let quad = four_quadrant_rgb8(24, 16);
    let engine = Engine::new(Threads::ONE).unwrap();

    for (rb_x, expected_flop_x) in [(5_u32, 3_u32), (2_u32, 6_u32)] {
        let iptc_xmp = format!(
            r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description xmlns:Iptc4xmpExt="http://iptc.org/std/Iptc4xmpExt/2008-02-29/"><Iptc4xmpExt:ImageRegion><rdf:Bag><rdf:li rdf:parseType="Resource"><Iptc4xmpExt:RegionBoundary Iptc4xmpExt:rbShape="rectangle" Iptc4xmpExt:rbUnit="pixel" Iptc4xmpExt:rbX="{rb_x}" Iptc4xmpExt:rbY="2" Iptc4xmpExt:rbW="16" Iptc4xmpExt:rbH="4"/></rdf:li></rdf:Bag></Iptc4xmpExt:ImageRegion></rdf:Description></rdf:RDF></x:xmpmeta>"#
        );
        let itxt = build_xmp_itxt(&iptc_xmp);
        let png =
            build_png_with_chunks(24, 16, 8, 2, &[(*b"sRGB", &[0]), (*b"iTXt", &itxt)], &quad);

        let cases = [
            (Rotation::None, false, false, Crop::new(rb_x, 0, 16, 16)),
            (
                Rotation::None,
                false,
                true,
                Crop::new(expected_flop_x, 0, 16, 16),
            ),
            (Rotation::None, true, false, Crop::new(rb_x, 0, 16, 16)),
            (
                Rotation::Deg180,
                false,
                false,
                Crop::new(expected_flop_x, 0, 16, 16),
            ),
            (Rotation::Deg90, false, false, Crop::new(0, rb_x, 16, 16)),
            (
                Rotation::Deg270,
                false,
                false,
                Crop::new(0, expected_flop_x, 16, 16),
            ),
        ];

        for (rotation, flip, flop, expected_crop) in cases {
            let recipe = Recipe::new()
                .with_rotation(rotation)
                .with_flip(flip)
                .with_flop(flop)
                .variant(RecipeCrop::aspect(1, 1).focus(Focus::Metadata))
                .widths([8])
                .formats([OutputFormat::Png]);
            let out = engine
                .run(Source::bytes(&png, ImageFormat::Png), &recipe)
                .unwrap();
            assert_eq!(out.targets[0].focus_used, ResolvedFocus::MetadataIptc);
            assert_eq!(
                out.targets[0].crop, expected_crop,
                "IPTC pixel crop shifted for rbX={rb_x}, rot={rotation:?}, flip={flip}, flop={flop}"
            );
        }
    }
}

#[cfg(all(feature = "png-read", feature = "png-write"))]
#[test]
fn multi_target_rotated_recipe_honors_cancellation_in_run_and_batch() {
    let raw = vec![120_u8; 32 * 24 * 4];
    let png = build_srgb_rgba8_png(32, 24, &raw);

    // 1. Pre-cancelled single `Engine::run` and multi-item, 2-worker `Engine::run_batch`
    //    (including an uncancelled control item to verify per-item isolation).
    let pre_token = ferrisma::pipeline::CancellationToken::new();
    pre_token.cancel();

    let cancelled_recipe = Recipe::new()
        .with_rotation(Rotation::Deg90)
        .with_cancellation_token(Some(pre_token))
        .variant(RecipeCrop::full())
        .widths([12, 24])
        .formats([OutputFormat::Png]);
    let ok_recipe = Recipe::new()
        .with_rotation(Rotation::Deg90)
        .variant(RecipeCrop::full())
        .widths([12, 24])
        .formats([OutputFormat::Png]);

    let engine_two = Engine::new(Threads::Count(std::num::NonZeroUsize::new(2).unwrap())).unwrap();

    let err_run = engine_two
        .run(Source::bytes(&png, ImageFormat::Png), &cancelled_recipe)
        .expect_err("cancelled multi-target rotated Engine::run must fail");
    assert_eq!(err_run.kind(), ProcessingErrorKind::Cancelled);

    let batch_results = engine_two.run_batch(&[
        ferrisma::recipe::RecipeBatchItem::new(
            Source::bytes(&png, ImageFormat::Png),
            &cancelled_recipe,
        ),
        ferrisma::recipe::RecipeBatchItem::new(Source::bytes(&png, ImageFormat::Png), &ok_recipe),
        ferrisma::recipe::RecipeBatchItem::new(
            Source::bytes(&png, ImageFormat::Png),
            &cancelled_recipe,
        ),
    ]);
    assert_eq!(batch_results.len(), 3);
    assert_eq!(
        batch_results[0]
            .as_ref()
            .expect_err("batch item 0 must fail as Cancelled")
            .kind(),
        ProcessingErrorKind::Cancelled
    );
    let ok_out = batch_results[1]
        .as_ref()
        .expect("uncancelled batch item 1 must still succeed");
    assert_eq!(ok_out.targets.len(), 2);
    assert_eq!(
        (ok_out.targets[0].width, ok_out.targets[0].height),
        (12, 16)
    );
    assert_eq!(
        (ok_out.targets[1].width, ok_out.targets[1].height),
        (24, 32)
    );
    assert_eq!(
        batch_results[2]
            .as_ref()
            .expect_err("batch item 2 must fail as Cancelled")
            .kind(),
        ProcessingErrorKind::Cancelled
    );
}

#[cfg(all(feature = "png-read", feature = "png-write"))]
#[test]
fn normalized_focus_integer_boundaries_stay_exact_for_explicit_and_iptc_relative() {
    let engine = Engine::new(Threads::ONE).unwrap();

    // 1. 100×40 image with IPTC relative region x=0.37, w=0.4 (center = 0.57).
    //    Under flop, mirrored center is 0.43 -> 43 - 20 = 23, which must not
    //    floor to 22 due to f64 ULP error (22.999999999999993).
    let raw_100 = four_quadrant_rgb8(100, 40);
    let iptc_xmp = r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description xmlns:Iptc4xmpExt="http://iptc.org/std/Iptc4xmpExt/2008-02-29/"><Iptc4xmpExt:ImageRegion><rdf:Bag><rdf:li rdf:parseType="Resource"><Iptc4xmpExt:RegionBoundary Iptc4xmpExt:rbShape="rectangle" Iptc4xmpExt:rbUnit="relative" Iptc4xmpExt:rbX="0.37" Iptc4xmpExt:rbY="0.0" Iptc4xmpExt:rbW="0.4" Iptc4xmpExt:rbH="1.0"/></rdf:li></rdf:Bag></Iptc4xmpExt:ImageRegion></rdf:Description></rdf:RDF></x:xmpmeta>"#;
    let itxt = build_xmp_itxt(iptc_xmp);
    let png_100 = build_png_with_chunks(
        100,
        40,
        8,
        2,
        &[(*b"sRGB", &[0]), (*b"iTXt", &itxt)],
        &raw_100,
    );
    let flop_recipe = Recipe::new()
        .with_flop(true)
        .variant(RecipeCrop::aspect(1, 1).focus(Focus::Metadata))
        .widths([20])
        .formats([OutputFormat::Png]);
    let flop_out = engine
        .run(Source::bytes(&png_100, ImageFormat::Png), &flop_recipe)
        .unwrap();
    assert_eq!(flop_out.targets[0].focus_used, ResolvedFocus::MetadataIptc);
    assert_eq!(flop_out.targets[0].crop, Crop::new(23, 0, 40, 40));

    // 2. 24×16 image with explicit Focus::Region { x: 0.45, width: 0.1 }
    //    (center = 0.5) must stay at x = 4 (preserving pre-ADR-0055 behavior).
    let raw_24 = four_quadrant_rgb8(24, 16);
    let png_24 = build_srgb_rgb8_png(24, 16, &raw_24);
    let region_recipe = Recipe::new()
        .variant(RecipeCrop::aspect(1, 1).focus(Focus::Region {
            x: 0.45,
            y: 0.0,
            width: 0.1,
            height: 1.0,
        }))
        .widths([8])
        .formats([OutputFormat::Png]);
    let region_out = engine
        .run(Source::bytes(&png_24, ImageFormat::Png), &region_recipe)
        .unwrap();
    assert_eq!(
        region_out.targets[0].focus_used,
        ResolvedFocus::ExplicitRegion
    );
    assert_eq!(region_out.targets[0].crop, Crop::new(4, 0, 16, 16));
}

#[cfg(all(feature = "png-read", feature = "png-write", feature = "jpeg-write"))]
#[test]
fn all_four_operations_rotate_composite_flatten_extend_succeed_in_transcode_and_recipe() {
    use ferrisma::pipeline::{
        CompositeGravity, CompositeLayer, CompositeSource, ExtendBackground, ExtendOptions,
        FlattenOptions, JpegOptions,
    };

    // 12×8 transparent asymmetric RGBA8 PNG:
    // - TL (0..6, 0..4): Red (opaque)
    // - TR (6..12, 0..4): Transparent (alpha 0 -> flattened onto Green)
    // - BL (0..6, 4..8): Blue (opaque)
    // - BR (6..12, 4..8): Yellow (opaque)
    let mut base_raw = Vec::with_capacity(12 * 8 * 4);
    for y in 0..8_u32 {
        for x in 0..12_u32 {
            let px: [u8; 4] = match (x < 6, y < 4) {
                (true, true) => [240, 20, 20, 255],
                (false, true) => [0, 0, 0, 0],
                (true, false) => [20, 40, 240, 255],
                (false, false) => [240, 220, 20, 255],
            };
            base_raw.extend_from_slice(&px);
        }
    }
    let base_png = build_srgb_rgba8_png(12, 8, &base_raw);

    // 4×4 opaque Cyan watermark overlay placed at TopLeft of the rotated 8×12 canvas.
    let overlay_raw: Vec<u8> = [0_u8, 220, 220, 255].repeat(4 * 4);
    let overlay_png = build_srgb_rgba8_png(4, 4, &overlay_raw);

    let layer = CompositeLayer::new(CompositeSource::bytes(
        overlay_png.clone(),
        ImageFormat::Png,
    ))
    .with_gravity(CompositeGravity::TopLeft);
    let flatten = FlattenOptions::rgb(20, 200, 40);
    let extend =
        ExtendOptions::new(2, 4, 6, 8).with_background(ExtendBackground::rgb(250, 120, 20));

    // Stage order: Deg90 (12×8 -> 8×12) -> composite (4×4 Cyan at TL) ->
    // flatten (transparent BR -> Green) -> extend (t=2, r=4, b=6, l=8 -> 20×20).
    let base_opts = |output| {
        TransformOptions::new(OutputGeometry::Exact {
            width: 8,
            height: 12,
        })
        .with_output(output)
        .with_rotation(Rotation::Deg90)
        .with_composite(layer.clone())
        .with_flatten(Some(flatten))
        .with_extend(Some(extend))
        .with_transform_threads(Threads::ONE)
    };
    let jpeg_opts = base_opts(OutputSettings::Jpeg(JpegOptions::default()));
    let jpeg_out = transcode(&base_png, ImageFormat::Png, &jpeg_opts).unwrap();
    assert_eq!((jpeg_out.width, jpeg_out.height), (20, 20));
    assert_eq!(jpeg_out.report.composite_layers, 1);
    assert_eq!(jpeg_out.report.flatten, Some(flatten));
    assert_eq!(jpeg_out.report.extend, Some(extend));

    let capture_opts = base_opts(OutputSettings::WebP(WebpOptions::default()));
    let capture = Capture::new();
    let captured = transcode_with(&base_png, ImageFormat::Png, &capture_opts, &capture).unwrap();
    assert_eq!((captured.width, captured.height), (20, 20));
    let grid = rgba8_to_grid(&capture.take_rows(), 20, 20);
    for (y, row) in grid.iter().enumerate() {
        for (x, &px) in row.iter().enumerate() {
            let expected = if !(8..16).contains(&x) || !(2..14).contains(&y) {
                [250, 120, 20, 255] // Extend border (Orange)
            } else {
                match (x - 8, y - 2) {
                    (ix, iy) if ix < 4 && iy < 4 => [0, 220, 220, 255], // Composite (Cyan)
                    (ix, iy) if ix < 4 && iy < 6 => [20, 40, 240, 255], // Post-Deg90 TL (Blue)
                    (ix, iy) if ix >= 4 && iy < 6 => [240, 20, 20, 255], // Post-Deg90 TR (Red)
                    (ix, _) if ix < 4 => [240, 220, 20, 255],           // Post-Deg90 BL (Yellow)
                    _ => [20, 200, 40, 255], // Post-Deg90 BR flattened (Green)
                }
            };
            assert_eq!(px, expected, "pixel mismatch at ({x}, {y})");
        }
    }

    // Exact byte-for-byte parity between `transcode` and `Recipe` for both JPEG and PNG.
    let png_opts = base_opts(OutputSettings::Png(PngOptions::default()));
    let png_out = transcode(&base_png, ImageFormat::Png, &png_opts).unwrap();
    let engine = Engine::new(Threads::ONE).unwrap();
    let recipe = Recipe::new()
        .with_rotation(Rotation::Deg90)
        .with_composite(layer)
        .with_flatten(Some(flatten))
        .with_extend(Some(extend))
        .with_encoder_overrides(
            ferrisma::recipe::EncoderOverrides::default()
                .with_jpeg(JpegOptions::default())
                .with_png(PngOptions::default()),
        )
        .variant(RecipeCrop::full())
        .widths([8])
        .formats([OutputFormat::Jpeg, OutputFormat::Png]);
    let recipe_out = engine
        .run(Source::bytes(&base_png, ImageFormat::Png), &recipe)
        .unwrap();
    assert_eq!(recipe_out.targets.len(), 2);
    assert_eq!(
        (recipe_out.targets[0].width, recipe_out.targets[0].height),
        (20, 20)
    );
    assert_eq!(recipe_out.targets[0].bytes, jpeg_out.bytes);
    assert_eq!(
        (recipe_out.targets[1].width, recipe_out.targets[1].height),
        (20, 20)
    );
    assert_eq!(recipe_out.targets[1].bytes, png_out.bytes);
}
