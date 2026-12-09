//! Decoder work through the public facade (#19, ADR-0012, ADR-0023): what
//! the executor requested, what each codec actually wrote, the overfetch, and
//! the lower bounds of reconstruction and entropy work. Counts only; no
//! timing. A codec returning a crop must never be reported as having skipped
//! work, so ROI codecs report `WorkCount::AtLeast`.
#![cfg(any(
    feature = "jpeg-read",
    feature = "webp-read",
    feature = "jpeg-xl-read",
    feature = "avif-read"
))]
// The JPEG XL tests also need `icc`; with a JPEG XL feature alone the shared
// helpers are compiled but unused.
#![allow(dead_code, unused_imports)]

use ferrisma::pipeline::Threads;
use ferrisma::pipeline::{
    AvifDecoder, CodecMemoryEstimate, Crop, DecodeScaling, DecoderWork, EncodeError, EncodeRequest,
    EncodedImage, EncoderBackend, ImageFormat, InputProfilePolicy, Output, OutputFormat,
    ResizeFilter, RowEncoder, SourceAccess, TransformOptions, WorkCount, transcode_with,
};
use ferrisma::pipeline::{OutputGeometry, OutputSettings};

/// Captures rows instead of encoding, so the facade runs without a writer.
struct RowCapture;
struct CapturedRows(Vec<u8>);

impl EncoderBackend for RowCapture {
    fn format(&self) -> OutputFormat {
        OutputFormat::WebP
    }
    fn name(&self) -> &'static str {
        "test-row-capture"
    }
    fn begin(&self, _: &EncodeRequest) -> Result<Box<dyn RowEncoder + '_>, EncodeError> {
        Ok(Box::new(CapturedRows(Vec::new())))
    }
}

impl RowEncoder for CapturedRows {
    fn write_row(&mut self, _: u32, row: &[u8]) -> Result<(), EncodeError> {
        self.0.extend_from_slice(row);
        Ok(())
    }
    fn finish(self: Box<Self>) -> Result<EncodedImage, EncodeError> {
        Ok(EncodedImage::new(OutputFormat::WebP, self.0, 0, false))
    }
}

fn rect(x: u32, y: u32, width: u32, height: u32) -> Crop {
    Crop::new(x, y, width, height)
}

fn srgb() -> TransformOptions {
    TransformOptions::new(OutputGeometry::Exact {
        width: 1,
        height: 1,
    })
    .with_profile_policy(InputProfilePolicy::AssumeSrgbIfMissing)
}

/// Crop, then a Lanczos3 downscale to half size, on one transform thread.
fn run(bytes: &[u8], format: ImageFormat, crop: Crop, options: TransformOptions) -> Output {
    let output = transcode_with(
        bytes,
        format,
        &options
            .with_output(OutputSettings::default_for(OutputFormat::WebP))
            .with_geometry(OutputGeometry::Exact {
                width: crop.width().div_ceil(2),
                height: crop.height().div_ceil(2),
            })
            .with_crop(Some(crop))
            .with_filter(ResizeFilter::Lanczos3)
            .with_transform_threads(Threads::ONE),
        &RowCapture,
    )
    .unwrap();
    let work = output.report.decoder_work.clone();
    // The resize clamps at the crop's edges: no filter halo is requested,
    // and each requested row is delivered exactly once in one request.
    assert_eq!(work.crop, crop);
    assert_eq!(work.requested, crop);
    assert_eq!(work.delivered_rows, u64::from(crop.height()));
    assert_eq!(output.report.decoder_requests, 1);
    let area = |r: Crop| u64::from(r.width()) * u64::from(r.height());
    assert_eq!(area(work.codec_request), area(crop));
    assert_eq!(
        work.overfetch_pixels,
        area(work.codec_output) - area(work.codec_request)
    );
    assert!(work.reconstructed_pixels.at_least() >= area(work.codec_output));
    output
}

fn assert_work(
    actual: &DecoderWork,
    codec_request: Crop,
    codec_output: Crop,
    reconstructed: WorkCount,
    entropy: WorkCount,
    copied: u64,
) {
    assert_eq!(actual.codec_request, codec_request, "{actual:?}");
    assert_eq!(actual.codec_output, codec_output, "{actual:?}");
    assert_eq!(actual.reconstructed_pixels, reconstructed, "{actual:?}");
    assert_eq!(actual.entropy_rows, entropy, "{actual:?}");
    assert_eq!(actual.wrapper_copied_bytes, copied, "{actual:?}");
}

/// 403×302 4:2:0 baseline JPEG (iMCU 16×16). libjpeg aligns the left edge
/// of the column crop (including one context column) to the iMCU, every row
/// is entropy-decoded, and the adapter allocates no full frame.
#[cfg(feature = "jpeg-read")]
#[test]
fn jpeg_crop_reports_imcu_column_overfetch_and_whole_entropy_pass() {
    let jpeg = include_bytes!("fixtures/decoder-work/paris-420.jpg");
    let crop = rect(101, 50, 40, 20);
    let output = run(jpeg, ImageFormat::Jpeg, crop, srgb());
    assert_eq!(output.report.input_access, SourceAccess::CodecRegionRequest);
    assert_eq!(output.report.decoder_full_frame_buffers, 0);
    // x = floor((101 - 1) / 16) * 16 = 96; width = 141 + 1 - 96 = 46.
    assert_work(
        &output.report.decoder_work,
        crop,
        rect(96, 50, 46, 20),
        WorkCount::AtLeast(46 * 21),
        WorkCount::Exact(302),
        0,
    );
    assert_eq!(output.report.decoder_work.overfetch_pixels, 6 * 20);
}

/// EXIF orientation 6 (24×16 stored, 16×24 upright): the display crop maps
/// to its stored rectangle, read once and copied twice (fill and gather).
#[cfg(feature = "jpeg-read")]
#[test]
fn oriented_jpeg_crop_maps_to_stored_request_and_reports_copies() {
    let jpeg = include_bytes!("fixtures/orientation/jpeg-6.jpg");
    let crop = rect(2, 5, 12, 15);
    let output = run(jpeg, ImageFormat::Jpeg, crop, srgb());
    // Transpose to (5, 2, 15, 12); flip y: 16 - 2 - 12 = 2.
    let stored = rect(5, 2, 15, 12);
    assert_eq!(output.report.orientation_buffer_bytes, 15 * 12 * 3);
    assert_work(
        &output.report.decoder_work,
        stored,
        // iMCU 8: x = floor(4 / 8) * 8 = 0; width = 20 + 1 - 0 = 21.
        rect(0, 2, 21, 12),
        WorkCount::AtLeast(21 * 13),
        WorkCount::Exact(16),
        2 * 15 * 12 * 3,
    );
}

/// Lossy WebP (VP8) with EXIF orientation 5, 96×72 stored: the adapter asks
/// for full-width rows from the top plus eight context rows, and VP8
/// reconstructs every row above the crop at full width.
#[cfg(feature = "webp-read")]
#[test]
fn lossy_webp_crop_decodes_full_width_rows_from_the_top() {
    let webp = include_bytes!("fixtures/decoder-work/paris-o5-lossy.webp");
    let crop = rect(11, 21, 30, 40);
    let output = run(webp, ImageFormat::WebP, crop, srgb());
    assert_eq!(output.report.input_access, SourceAccess::CodecRegionRequest);
    // Orientation 5 transposes: stored (21, 11, 40, 30). Output rows
    // 0..min(11 + 30 + 8, 72) = 49 at the full width 96.
    let stored = rect(21, 11, 40, 30);
    assert_work(
        &output.report.decoder_work,
        stored,
        rect(0, 0, 96, 49),
        WorkCount::AtLeast(96 * 49),
        WorkCount::AtLeast(49),
        2 * 40 * 30 * 3,
    );
    assert_eq!(output.report.decoder_work.overfetch_pixels, 96 * 49 - 1200);
}

/// Lossless WebP (VP8L): the returned crop is even-aligned and small, but
/// VP8L decodes every row above it at full width, and the adapter reports a
/// full-frame fallback.
#[cfg(feature = "webp-read")]
#[test]
fn lossless_webp_crop_is_small_but_reconstruction_is_not() {
    let webp = include_bytes!("fixtures/decoder-work/paris-o5-lossless.webp");
    let crop = rect(11, 21, 30, 40);
    let output = run(webp, ImageFormat::WebP, crop, srgb());
    assert_eq!(output.report.input_access, SourceAccess::FullFrameFallback);
    assert_work(
        &output.report.decoder_work,
        rect(21, 11, 40, 30),
        rect(20, 10, 41, 31),
        WorkCount::AtLeast(96 * 41),
        WorkCount::AtLeast(41),
        2 * 40 * 30 * 3,
    );
    assert_eq!(output.report.decoder_work.overfetch_pixels, 41 * 31 - 1200);
}

/// The libjxl-rs reader (the only JPEG XL reader) decodes the full
/// frame for any crop. Since 2026-11-12 (ADR-0032) its wrapper retains only
/// the requested region through the decoder's image-out callback: the
/// reconstruction work stays full-frame, but no full-frame buffer is held,
/// and the full-request test below compares the managed peaks.
#[cfg(all(feature = "jpeg-xl-read", feature = "icc"))]
#[test]
fn libjxl_rs_crop_reports_the_full_frame_fallback() {
    let jxl = include_bytes!("fixtures/orientation/jxl-1.jxl");
    let crop = rect(1, 1, 4, 3);
    let output = run(
        jxl,
        ImageFormat::JpegXl,
        crop,
        TransformOptions::new(OutputGeometry::Exact {
            width: 1,
            height: 1,
        })
        // This reader reports its emitted color as the DATA ICC.
        .with_profile_policy(InputProfilePolicy::UseRenderedIcc),
    );
    assert_eq!(output.report.input_access, SourceAccess::FullFrameFallback);
    assert_eq!(output.report.decoder_full_frame_buffers, 0);
    assert_work(
        &output.report.decoder_work,
        crop,
        rect(0, 0, 24, 16),
        WorkCount::AtLeast(24 * 16),
        WorkCount::AtLeast(16),
        0,
    );
    assert_eq!(output.report.decoder_work.overfetch_pixels, 24 * 16 - 12);
}

/// A full-frame request is the one libjxl-rs read that still retains a
/// full-frame buffer. A 4×3 crop of the same file needs at least the
/// difference between the 24×16 and 4×3 RGB F32 buffers less managed memory
/// (every other buffer of the crop run is also no larger).
#[cfg(all(feature = "jpeg-xl-read", feature = "icc"))]
#[test]
fn libjxl_rs_full_request_retains_one_full_frame() {
    let jxl = include_bytes!("fixtures/orientation/jxl-1.jxl");
    let options = || {
        TransformOptions::new(OutputGeometry::Exact {
            width: 1,
            height: 1,
        })
        .with_profile_policy(InputProfilePolicy::UseRenderedIcc)
    };
    let full = run(jxl, ImageFormat::JpegXl, rect(0, 0, 24, 16), options());
    assert_eq!(full.report.input_access, SourceAccess::FullFrameFallback);
    assert_eq!(full.report.decoder_full_frame_buffers, 1);
    assert!(full.report.peak_managed_bytes >= 24 * 16 * 3 * 4);
    assert_eq!(full.report.decoder_work.overfetch_pixels, 0);
    let crop = run(jxl, ImageFormat::JpegXl, rect(1, 1, 4, 3), options());
    assert_eq!(crop.report.decoder_full_frame_buffers, 0);
    assert!(
        full.report.peak_managed_bytes - crop.report.peak_managed_bytes
            >= (24 * 16 - 4 * 3) * 3 * 4,
        "full {} crop {}",
        full.report.peak_managed_bytes,
        crop.report.peak_managed_bytes
    );
}

/// AVIF decodes and converts the whole frame for every request, then the
/// orientation wrapper copies the stored crop (irot 3: orientation 6).
#[cfg(feature = "avif-read")]
#[test]
fn avif_crop_reports_the_full_frame_fallback_and_orientation_copies() {
    let avif = include_bytes!("fixtures/orientation/avif-6.avif");
    let crop = rect(2, 5, 12, 15);
    let output = run(avif, ImageFormat::Avif, crop, srgb());
    assert_eq!(output.report.input_access, SourceAccess::FullFrameFallback);
    assert_eq!(output.report.decoder_full_frame_buffers, 1);
    assert_work(
        &output.report.decoder_work,
        rect(5, 2, 15, 12),
        rect(0, 0, 24, 16),
        WorkCount::AtLeast(24 * 16),
        WorkCount::AtLeast(16),
        2 * 15 * 12 * 3,
    );
    assert_eq!(output.report.decoder_work.overfetch_pixels, 24 * 16 - 180);
}

/// Rewrite the 3-bit codestream orientation (`1..=8`) in an `all_default`
/// bare JPEG XL header written by Ferrisma's workspace lossy encoder, keeping
/// all byte-aligned multi-group frame data unchanged (ISO/IEC 18181-1 Annex A).
#[cfg(all(feature = "jpeg-xl-read", feature = "jpeg-xl-write"))]
fn jxl_with_orientation(codestream: &[u8], orientation: u8) -> Vec<u8> {
    struct Bits<'a> {
        data: &'a [u8],
        pos: usize,
    }
    impl Bits<'_> {
        fn read(&mut self, n: usize) -> u32 {
            let mut value = 0_u32;
            for i in 0..n {
                let byte = self.data[(self.pos + i) / 8];
                value |= u32::from((byte >> ((self.pos + i) % 8)) & 1) << i;
            }
            self.pos += n;
            value
        }
        fn skip_size_u32(&mut self) {
            let extra = [9, 13, 18, 30][self.read(2) as usize];
            self.read(extra);
        }
    }

    assert!((1..=8).contains(&orientation));
    assert_eq!(
        &codestream[..2],
        b"\xff\x0a",
        "bare JXL codestream expected"
    );

    let mut reader = Bits {
        data: codestream,
        pos: 16,
    };
    let div8 = reader.read(1) != 0;
    if div8 {
        reader.read(5);
    } else {
        reader.skip_size_u32();
    }
    let ratio = reader.read(3);
    if ratio == 0 {
        if div8 {
            reader.read(5);
        } else {
            reader.skip_size_u32();
        }
    }
    let meta_start = reader.pos;
    assert_eq!(
        reader.read(1),
        1,
        "workspace 8-bit lossy sRGB JXL writes all_default ImageMetadata"
    );
    let aligned_frame_start = reader.pos.div_ceil(8);

    let mut bits = Vec::with_capacity(meta_start + 32);
    for i in 0..meta_start {
        bits.push((codestream[i / 8] >> (i % 8)) & 1);
    }
    let mut push = |n: usize, value: u32| {
        for i in 0..n {
            bits.push(((value >> i) & 1) as u8);
        }
    };
    push(1, 0); // ImageMetadata.all_default = false
    push(1, 1); // extra_fields = true
    push(3, u32::from(orientation - 1)); // orientation - 1
    push(1, 0); // have_intrinsic_size = false
    push(1, 0); // have_preview = false
    push(1, 0); // have_animation = false
    push(1, 0); // float_sample = false
    push(2, 0); // bits_per_sample = 8
    push(1, 1); // modular_16bit_buffers = true
    push(2, 0); // num_extra_channels = 0
    push(1, 1); // xyb_encoded = true
    push(1, 1); // colour_encoding.all_default = true (enum sRGB)
    push(1, 1); // tone_mapping.all_default = true
    push(2, 0); // extensions = 0
    push(1, 1); // default_m = true
    while bits.len() % 8 != 0 {
        bits.push(0);
    }
    let mut out = Vec::with_capacity(bits.len() / 8 + codestream.len() - aligned_frame_start);
    for chunk in bits.as_chunks::<8>().0 {
        let mut byte = 0_u8;
        for (i, &bit) in chunk.iter().enumerate() {
            byte |= bit << i;
        }
        out.push(byte);
    }
    out.extend_from_slice(&codestream[aligned_frame_start..]);
    out
}

#[cfg(all(
    feature = "jpeg-xl-read",
    feature = "jpeg-xl-write",
    feature = "webp-read"
))]
fn encode_multigroup_lossy_jxl(stored_w: u32, stored_h: u32) -> Vec<u8> {
    use ferrisma::pipeline::{JpegXlLossy, JpegXlOptions, transcode};
    use webp::api::encode::{PixelLayout, PixelRows, encode_lossless};

    let mut rgb = vec![0_u8; stored_w as usize * stored_h as usize * 3];
    for y in 0..stored_h as usize {
        for x in 0..stored_w as usize {
            let at = (y * stored_w as usize + x) * 3;
            rgb[at] = u8::try_from((x * 255) / stored_w as usize).unwrap();
            rgb[at + 1] = u8::try_from((y * 255) / stored_h as usize).unwrap();
            rgb[at + 2] = u8::try_from(((x / 32) * 19 + (y / 32) * 37) % 256).unwrap();
        }
    }
    let seed_webp = encode_lossless(PixelRows {
        layout: PixelLayout::Rgb,
        data: &rgb,
        width: stored_w,
        height: stored_h,
        stride: stored_w as usize * 3,
    })
    .unwrap();
    transcode(
        &seed_webp,
        ImageFormat::WebP,
        &TransformOptions::new(OutputGeometry::Exact {
            width: stored_w,
            height: stored_h,
        })
        .with_output(OutputSettings::JpegXl(JpegXlOptions::Lossy(
            JpegXlLossy::default().with_distance(1.5),
        )))
        .with_profile_policy(InputProfilePolicy::AssumeSrgbIfMissing)
        .with_transform_threads(Threads::ONE)
        .with_encoder_threads(Threads::ONE),
    )
    .unwrap()
    .bytes
}

/// Issue #211: multi-group lossy JPEG XL (including streaming >8-group
/// 600×540 = 3×3 = 9 groups, encoded by Ferrisma's own workspace JXL encoder)
/// with codestream orientation and crops crossing 256×256 group boundaries.
/// Honestly records `SourceAccess::FullFrameFallback` and full-frame
/// reconstruction/entropy work (no group skipping), while confirming that
/// codestream orientation uses zero engine orientation buffer and strict
/// sub-crops avoid holding a full-frame buffer.
#[cfg(all(
    feature = "jpeg-xl-read",
    feature = "jpeg-xl-write",
    feature = "webp-read"
))]
#[test]
fn multigroup_lossy_jxl_oriented_crop_records_honest_full_frame_fallback() {
    // 600×540 spans 3×3 = 9 groups of 256×256 (streaming multi-group path).
    let (stored_w, stored_h) = (600_u32, 540_u32);
    let encoded_jxl = encode_multigroup_lossy_jxl(stored_w, stored_h);

    // Orientation 6 (90° CW): stored 600×540 becomes upright 540×600.
    let oriented_jxl = jxl_with_orientation(&encoded_jxl, 6);
    let (upright_w, upright_h) = (stored_h, stored_w);
    let upright_pixels = u64::from(upright_w) * u64::from(upright_h);

    let full_opts = || {
        TransformOptions::new(OutputGeometry::Exact {
            width: 1,
            height: 1,
        })
        .with_profile_policy(InputProfilePolicy::Strict)
    };
    let full = run(
        &oriented_jxl,
        ImageFormat::JpegXl,
        rect(0, 0, upright_w, upright_h),
        full_opts(),
    );
    assert_eq!(full.report.input_access, SourceAccess::FullFrameFallback);
    assert_eq!(full.report.decoder_full_frame_buffers, 1);
    assert_eq!(full.report.orientation_buffer_bytes, 0);
    assert_eq!(full.report.decoder_work.overfetch_pixels, 0);

    // Interior crop crossing the 256×256 group boundary in upright space.
    let crop = rect(220, 260, 140, 120);
    let crop_pixels = u64::from(crop.width()) * u64::from(crop.height());
    let cropped = run(&oriented_jxl, ImageFormat::JpegXl, crop, full_opts());
    assert_eq!(cropped.report.input_access, SourceAccess::FullFrameFallback);
    assert_eq!(cropped.report.decoder_full_frame_buffers, 0);
    assert_eq!(cropped.report.orientation_buffer_bytes, 0);
    assert_work(
        &cropped.report.decoder_work,
        crop,
        rect(0, 0, upright_w, upright_h),
        WorkCount::AtLeast(upright_pixels),
        WorkCount::AtLeast(u64::from(upright_h)),
        0,
    );
    assert_eq!(
        cropped.report.decoder_work.overfetch_pixels,
        upright_pixels - crop_pixels
    );
    assert!(
        full.report.peak_managed_bytes - cropped.report.peak_managed_bytes
            >= usize::try_from((upright_pixels - crop_pixels) * 3 * 4).unwrap(),
        "full peak {} crop peak {}",
        full.report.peak_managed_bytes,
        cropped.report.peak_managed_bytes
    );

    // Identity-geometry crop output must match slicing the full upright decode.
    let capture_exact = |c: Crop| {
        transcode_with(
            &oriented_jxl,
            ImageFormat::JpegXl,
            &TransformOptions::new(OutputGeometry::Exact {
                width: c.width(),
                height: c.height(),
            })
            .with_output(OutputSettings::default_for(OutputFormat::WebP))
            .with_crop(Some(c))
            .with_profile_policy(InputProfilePolicy::Strict)
            .with_transform_threads(Threads::ONE),
            &RowCapture,
        )
        .unwrap()
        .bytes
    };
    let full_rgba = capture_exact(rect(0, 0, upright_w, upright_h));
    let crop_rgba = capture_exact(crop);
    for dy in 0..crop.height() as usize {
        let src_y = crop.y() as usize + dy;
        let src_start = (src_y * upright_w as usize + crop.x() as usize) * 4;
        let dst_start = dy * crop.width() as usize * 4;
        assert_eq!(
            &crop_rgba[dst_start..dst_start + crop.width() as usize * 4],
            &full_rgba[src_start..src_start + crop.width() as usize * 4],
            "upright row {src_y} must match full-frame slice"
        );
    }
}

/// Full-frame JPEG downscale vs opt-in `DecodeScaling::JpegHalf` (#19,
/// ADR-0023): half-scale IDCT quarters reconstructed pixels and the
/// orientation buffer while still entropy-decoding all original stored rows,
/// and both paths report the `jpeg-baseline-imcu-strip` internal estimate.
#[cfg(feature = "jpeg-read")]
#[test]
fn jpeg_downscale_and_shrink_on_load_report_scaling_and_internal_estimate() {
    let jpeg = include_bytes!("fixtures/orientation/jpeg-6.jpg");
    // Stored 24×16, EXIF orientation 6 -> upright 16×24; downscale 4× to 4×6
    // so at least a 2× linear-light resize remains after half-scale IDCT.
    let run_scale = |scaling: DecodeScaling| {
        transcode_with(
            jpeg,
            ImageFormat::Jpeg,
            &TransformOptions::new(OutputGeometry::Exact {
                width: 4,
                height: 6,
            })
            .with_output(OutputSettings::default_for(OutputFormat::WebP))
            .with_profile_policy(InputProfilePolicy::AssumeSrgbIfMissing)
            .with_filter(ResizeFilter::Lanczos3)
            .with_decode_scaling(scaling)
            .with_transform_threads(Threads::ONE),
            &RowCapture,
        )
        .unwrap()
    };

    let full = run_scale(DecodeScaling::FullResolution);
    assert_eq!(full.report.input_access, SourceAccess::CodecRegionRequest);
    assert_eq!(full.report.decoder_requests, 1);
    assert_eq!(full.report.decoder_full_frame_buffers, 0);
    assert_eq!(full.report.orientation_buffer_bytes, 24 * 16 * 3);
    assert!(full.report.opaque_decoder_memory);
    assert_eq!(
        full.report.decoder_work.decode_scaling_requested,
        DecodeScaling::FullResolution
    );
    assert_eq!(
        full.report.decoder_work.decode_scaling_achieved,
        DecodeScaling::FullResolution
    );
    assert_eq!(full.report.decoder_work.crop, rect(0, 0, 16, 24));
    assert_eq!(full.report.decoder_work.requested, rect(0, 0, 16, 24));
    assert_eq!(full.report.decoder_work.delivered_rows, 24);
    assert_work(
        &full.report.decoder_work,
        rect(0, 0, 24, 16),
        rect(0, 0, 24, 16),
        WorkCount::AtLeast(24 * 16),
        WorkCount::Exact(16),
        2 * 24 * 16 * 3,
    );
    assert_eq!(
        full.report.decoder_internal_memory.basis(),
        Some("jpeg-baseline-imcu-strip")
    );

    let half = run_scale(DecodeScaling::JpegHalf);
    assert_eq!(half.report.input_access, SourceAccess::CodecRegionRequest);
    assert_eq!(half.report.decoder_requests, 1);
    assert_eq!(half.report.decoder_full_frame_buffers, 0);
    assert_eq!(half.report.orientation_buffer_bytes, 12 * 8 * 3);
    assert!(half.report.opaque_decoder_memory);
    assert_eq!(
        half.report.decoder_work.decode_scaling_requested,
        DecodeScaling::JpegHalf
    );
    assert_eq!(
        half.report.decoder_work.decode_scaling_achieved,
        DecodeScaling::JpegHalf
    );
    assert_eq!(half.report.decoder_work.crop, rect(0, 0, 16, 24));
    assert_eq!(half.report.decoder_work.requested, rect(0, 0, 8, 12));
    assert_eq!(half.report.decoder_work.delivered_rows, 12);
    assert_work(
        &half.report.decoder_work,
        rect(0, 0, 12, 8),
        rect(0, 0, 12, 8),
        WorkCount::AtLeast(12 * 8),
        WorkCount::Exact(16),
        2 * 12 * 8 * 3,
    );
    assert_eq!(
        half.report.decoder_internal_memory.basis(),
        Some("jpeg-baseline-imcu-strip")
    );
    assert!(
        half.report.decoder_internal_memory.estimated_bytes()
            <= full.report.decoder_internal_memory.estimated_bytes()
    );
}

/// Lossy WebP packed-row callback (ADR-0029, 2026-11-30; #19): an interior
/// lower crop still reconstructs full-width rows from row 0 through
/// `bottom + 8`, yet bounds engine-managed memory well below a full-frame
/// decode and reports `webp-lossy-vp8-strip` internal working memory.
#[cfg(feature = "webp-read")]
#[test]
fn lossy_webp_packed_row_crop_bounds_managed_peak_while_reporting_top_to_bottom_work() {
    use webp::api::encode::{PixelLayout, PixelRows, encode_lossy};

    let (w, h) = (256_u32, 256_u32);
    let mut rgb = vec![0_u8; w as usize * h as usize * 3];
    for y in 0..h as usize {
        for x in 0..w as usize {
            let at = (y * w as usize + x) * 3;
            rgb[at] = u8::try_from(x).unwrap();
            rgb[at + 1] = u8::try_from(y).unwrap();
            rgb[at + 2] = u8::try_from((x ^ y) & 0xff).unwrap();
        }
    }
    let encoded = encode_lossy(
        PixelRows {
            layout: PixelLayout::Rgb,
            data: &rgb,
            width: w,
            height: h,
            stride: w as usize * 3,
        },
        80.0,
    )
    .unwrap();

    let full = run(&encoded, ImageFormat::WebP, rect(0, 0, w, h), srgb());
    assert_eq!(full.report.input_access, SourceAccess::CodecRegionRequest);
    assert_eq!(full.report.decoder_full_frame_buffers, 1);
    assert_eq!(full.report.decoder_work.overfetch_pixels, 0);
    assert!(full.report.opaque_decoder_memory);
    assert_eq!(
        full.report.decoder_internal_memory.basis(),
        Some("webp-lossy-vp8-strip")
    );

    let crop = rect(64, 128, 128, 96);
    let cropped = run(&encoded, ImageFormat::WebP, crop, srgb());
    assert_eq!(
        cropped.report.input_access,
        SourceAccess::CodecRegionRequest
    );
    assert_eq!(cropped.report.decoder_full_frame_buffers, 0);
    assert!(cropped.report.opaque_decoder_memory);
    assert_eq!(
        cropped.report.decoder_internal_memory.basis(),
        Some("webp-lossy-vp8-strip")
    );
    // VP8 decodes rows 0..min(128 + 96 + 8, 256) = 232 at full width 256.
    assert_work(
        &cropped.report.decoder_work,
        crop,
        rect(0, 0, w, 232),
        WorkCount::AtLeast(u64::from(w) * 232),
        WorkCount::AtLeast(232),
        0,
    );
    // Packed-row callback retains only the 128×96 crop plus the 26-row scratch
    // instead of the full 256×256 (or 256×232) RGB buffer.
    let full_buf = w as usize * h as usize * 3;
    let packed_buf = 128 * 96 * 3 + 26 * w as usize * 3;
    assert!(
        full.report.peak_managed_bytes - cropped.report.peak_managed_bytes >= full_buf - packed_buf,
        "full peak {} crop peak {}",
        full.report.peak_managed_bytes,
        cropped.report.peak_managed_bytes
    );
}

/// Lossless WebP (VP8L) full vs even-aligned crop (#19, ADR-0029): an even
/// crop has zero codec-output overfetch and zero full-frame engine buffer,
/// yet reports `FullFrameFallback`, full-width reconstruction through the
/// crop bottom, and the same full-frame `webp-lossless-vp8l-frame` internal
/// estimate as a full decode.
#[cfg(feature = "webp-read")]
#[test]
fn lossless_webp_full_and_crop_report_full_frame_fallback_and_vp8l_estimate() {
    use webp::api::encode::{PixelLayout, PixelRows, encode_lossless};

    let (w, h) = (160_u32, 120_u32);
    let mut rgb = vec![0_u8; w as usize * h as usize * 3];
    for y in 0..h as usize {
        for x in 0..w as usize {
            let at = (y * w as usize + x) * 3;
            rgb[at] = u8::try_from((x * 3) % 256).unwrap();
            rgb[at + 1] = u8::try_from((y * 5) % 256).unwrap();
            rgb[at + 2] = u8::try_from((x + y) % 256).unwrap();
        }
    }
    let encoded = encode_lossless(PixelRows {
        layout: PixelLayout::Rgb,
        data: &rgb,
        width: w,
        height: h,
        stride: w as usize * 3,
    })
    .unwrap();

    let full = run(&encoded, ImageFormat::WebP, rect(0, 0, w, h), srgb());
    assert_eq!(full.report.input_access, SourceAccess::FullFrameFallback);
    assert_eq!(full.report.decoder_full_frame_buffers, 1);
    assert!(full.report.opaque_decoder_memory);
    assert_eq!(
        full.report.decoder_internal_memory.basis(),
        Some("webp-lossless-vp8l-frame")
    );

    let crop = rect(40, 40, 80, 60);
    let cropped = run(&encoded, ImageFormat::WebP, crop, srgb());
    assert_eq!(cropped.report.input_access, SourceAccess::FullFrameFallback);
    assert_eq!(cropped.report.decoder_full_frame_buffers, 0);
    assert!(cropped.report.opaque_decoder_memory);
    assert_work(
        &cropped.report.decoder_work,
        crop,
        crop,
        WorkCount::AtLeast(u64::from(w) * 100),
        WorkCount::AtLeast(100),
        0,
    );
    assert_eq!(cropped.report.decoder_work.overfetch_pixels, 0);
    // VP8L builds a full-frame internal ARGB canvas regardless of crop.
    assert_eq!(
        cropped.report.decoder_internal_memory,
        full.report.decoder_internal_memory
    );
}

/// Both workspace AVIF decoders (`dav1d` default and `libaom` reference)
/// report identical full-frame fallback work counts and identical pixels,
/// while reporting distinct unenforced codec-internal memory estimates (#19,
/// ADR-0031, issue #48).
#[cfg(feature = "avif-read")]
#[test]
fn avif_dav1d_and_libaom_report_identical_work_and_distinct_internal_estimates() {
    let avif = include_bytes!("fixtures/orientation/avif-6.avif");
    let crop = rect(2, 5, 12, 15);
    let dav1d = run(
        avif,
        ImageFormat::Avif,
        crop,
        srgb().with_avif_decoder(AvifDecoder::Dav1d),
    );
    let libaom = run(
        avif,
        ImageFormat::Avif,
        crop,
        srgb().with_avif_decoder(AvifDecoder::Libaom),
    );

    assert_eq!(dav1d.bytes, libaom.bytes);
    assert_eq!(dav1d.report.input_access, SourceAccess::FullFrameFallback);
    assert_eq!(libaom.report.input_access, SourceAccess::FullFrameFallback);
    assert_eq!(dav1d.report.decoder_full_frame_buffers, 1);
    assert_eq!(libaom.report.decoder_full_frame_buffers, 1);
    assert_eq!(dav1d.report.decoder_work, libaom.report.decoder_work);
    assert_eq!(dav1d.report.decoder_backend, "libavif/dav1d");
    assert_eq!(libaom.report.decoder_backend, "libavif/aom");
    assert!(dav1d.report.opaque_decoder_memory);
    assert!(libaom.report.opaque_decoder_memory);

    let CodecMemoryEstimate::Estimated {
        bytes: dav1d_bytes,
        basis: dav1d_basis,
    } = dav1d.report.decoder_internal_memory
    else {
        panic!("expected estimated dav1d internal memory");
    };
    let CodecMemoryEstimate::Estimated {
        bytes: libaom_bytes,
        basis: libaom_basis,
    } = libaom.report.decoder_internal_memory
    else {
        panic!("expected estimated libaom internal memory");
    };
    assert_eq!(dav1d_basis, "avif-dav1d-frame-buffers");
    assert_eq!(libaom_basis, "avif-libaom-frame-and-mi-grid");
    assert!(
        libaom_bytes > dav1d_bytes,
        "libaom estimate {libaom_bytes} should exceed dav1d {dav1d_bytes}"
    );
}
