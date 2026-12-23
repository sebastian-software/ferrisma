//! JPEG XL rows that skip the sRGB round trip (ADR-0021 amendment of
//! 2026-12-23): the fast executor on the decoder's linear output against the
//! `f64` reference on its sRGB-encoded output.
use ferrisma_kernels::Kernels;

use crate::codecs::jxl::JxlSource;
use crate::color::AlphaMode;
use crate::decoder::{
    ChannelLayout, DecodeAccess, DecodeReport, DecodeSource, DecodedRow, DecoderInfo,
    EncodeSrgbRow, SampleType,
};
use crate::error::Error;
use crate::fast_execute::execute_fast;
use crate::geometry::{Rect, Size};
use crate::graph::Graph;
use crate::gray::GrayToRgb;
use crate::memory::MemoryBudget;
use crate::output_depth::{OutputRow, max_code};
use crate::quality::Filter;
use crate::quality_execute::execute_quality;
use ferrisma_jxl_decoder::encode_srgb_row;

fn fixture(name: &str) -> Vec<u8> {
    std::fs::read(format!(
        "{}/tests/fixtures/{name}",
        env!("CARGO_MANIFEST_DIR")
    ))
    .unwrap()
}

/// Render through the `f64` reference (`fast` is `None`) or the `f32`
/// executor with a thread count.
fn render(bytes: &[u8], size: Size, filter: Filter, fast: Option<usize>, depth: u8) -> Vec<u16> {
    let source = JxlSource::new_bounded(bytes, 1 << 24).unwrap();
    let mut source = GrayToRgb::wrap(Box::new(source));
    render_source(&mut *source, size, filter, fast, depth).unwrap()
}

fn render_source(
    source: &mut dyn DecodeSource,
    size: Size,
    filter: Filter,
    fast: Option<usize>,
    depth: u8,
) -> Result<Vec<u16>, Error> {
    let info = source.info().clone();
    let mut graph = Graph::new();
    let input = graph
        .decoded_source(info.size, info.pixel_format(), info.semantics())
        .unwrap();
    let linear = graph.add_linear_srgb(input).unwrap();
    let resized = graph.resize_working(linear, size, filter).unwrap();
    let output = graph.add_srgb8(resized).unwrap();
    let budget = MemoryBudget::new(256 << 20);
    let request = Rect::new(0, 0, size.width, size.height).unwrap();
    let mut samples = Vec::new();
    let sink = |_: u32, row: OutputRow<'_>| {
        match row {
            OutputRow::U8(values) => samples.extend(values.iter().map(|&v| u16::from(v))),
            OutputRow::U16(values) => samples.extend_from_slice(values),
        }
        Ok(())
    };
    match fast {
        Some(threads) => execute_fast(
            &graph,
            output,
            input,
            source,
            request,
            &budget,
            &Kernels::best(),
            threads,
            depth,
            sink,
        ),
        None => execute_quality(&graph, output, input, source, request, &budget, depth, sink),
    }?;
    assert_eq!(budget.snapshot().live, 0);
    Ok(samples)
}

#[derive(Default)]
struct Tally {
    samples: u64,
    exact: u64,
}

impl Tally {
    /// The rule of `fast_execute_tests`: every visible sample is within one
    /// code, however small its alpha.
    #[track_caller]
    fn add(&mut self, want: &[u16], got: &[u16], context: &str) {
        assert_eq!(want.len(), got.len());
        for (want, got) in want.as_chunks::<4>().0.iter().zip(got.as_chunks::<4>().0) {
            assert!(want[3].abs_diff(got[3]) <= 1, "{context}: {want:?} {got:?}");
            if got[3] == 0 {
                assert_eq!(got[..3], [0; 3], "{context}");
            }
            if want[3] == 0 || got[3] == 0 {
                continue;
            }
            for channel in 0..3 {
                let error = want[channel].abs_diff(got[channel]);
                assert!(error <= 1, "{context}: {want:?} {got:?}");
                self.samples += 1;
                self.exact += u64::from(error == 0);
            }
        }
    }

    #[allow(clippy::cast_precision_loss)]
    fn share(&self) -> f64 {
        self.exact as f64 / self.samples as f64
    }
}

/// ADR-0021 rules A, C and E for a file, whose rows can arrive linear or not.
fn check_bound(name: &str, linear: bool, depths: &[u8]) {
    let bytes = fixture(name);
    let mut source = JxlSource::new_bounded(&bytes, 1 << 24).unwrap();
    assert_eq!(
        source.emit_linear_srgb().unwrap().is_some(),
        linear,
        "{name}"
    );
    let full = source.info().size;
    for &depth in depths {
        let mut tally = Tally::default();
        for filter in [Filter::Area, Filter::Lanczos3] {
            for (dx, dy) in [(2, 1), (3, 2)] {
                let size = Size::new(full.width.div_ceil(dx), full.height.div_ceil(dy)).unwrap();
                let want = render(&bytes, size, filter, None, depth);
                let got = render(&bytes, size, filter, Some(1), depth);
                assert_eq!(got, render(&bytes, size, filter, Some(4), depth), "{name}");
                tally.add(&want, &got, &format!("{name} {depth}-bit {filter:?}"));
            }
        }
        let share = tally.share();
        eprintln!("{name} {depth:>2}-bit: {:.4}% exact", share * 100.0);
        if linear {
            // Rule C and its deeper forms, for content that has ties.
            let bound = match depth {
                8 => 0.995,
                10 => 0.9995,
                12 => 0.99,
                _ => 0.998,
            };
            assert!(share >= bound, "{name} {depth}-bit: {share}");
        }
    }
}

const DEPTHS: [u8; 4] = [8, 10, 12, 16];

#[test]
fn opaque_linear_rows_meet_the_adr_0021_bound() {
    check_bound("jxl-deep/d10-2049x40-a0-d1.jxl", true, &DEPTHS);
    check_bound("jxl-deep/d16-37x19-a0-d1.jxl", true, &DEPTHS);
}

/// Samples up to several times beyond `[0, 1]`.
#[test]
fn extended_linear_rows_meet_the_adr_0021_bound() {
    check_bound("jxl-linear/extended-d16.jxl", true, &DEPTHS);
}

#[test]
fn linear_rows_with_alpha_meet_the_adr_0021_bound() {
    check_bound("jxl-deep/d12-37x19-a1-d1.jxl", true, &DEPTHS);
    check_bound("jxl-linear/low-alpha-d12.jxl", true, &DEPTHS);
}

/// A hidden blended layer: libjxl cannot render the file as linear rows, so
/// the resize must read encoded ones instead of failing.
#[test]
fn a_hidden_blended_layer_resizes_from_encoded_rows() {
    check_bound("jxl-linear/hidden-add.jxl", false, &DEPTHS);
}

/// Modular files hold sRGB codes. The second one has random alpha: at 16 bits
/// and an alpha of 3/65535 the `f32` executor is up to 2 codes from the
/// reference there, without any linear rows.
#[test]
fn modular_files_keep_encoded_rows() {
    check_bound("jxl-lossless/rgb-300x260.jxl", false, &DEPTHS);
    check_bound("jxl-deep/d16-2049x40-a1-lossless.jxl", false, &[8, 10, 12]);
}

/// Linear rows and their encoded form, as an XYB file has both.
struct Rows {
    info: DecoderInfo,
    linear: Vec<f32>,
    offers_linear: Result<bool, Error>,
    asked: bool,
}

impl DecodeSource for Rows {
    fn info(&self) -> &DecoderInfo {
        &self.info
    }
    fn emit_linear_srgb(&mut self) -> Result<Option<EncodeSrgbRow>, Error> {
        self.asked = self.offers_linear.clone()?;
        Ok(self.asked.then_some(encode_srgb_row))
    }
    fn read_region(
        &mut self,
        region: Rect,
        _: &MemoryBudget,
        sink: &mut dyn FnMut(u32, DecodedRow<'_>) -> Result<(), Error>,
    ) -> Result<DecodeReport, Error> {
        let channels = usize::from(self.info.layout.channels());
        let stride = self.info.size.width as usize * channels;
        for y in region.y..region.bottom() {
            let start = y as usize * stride + region.x as usize * channels;
            let mut row = self.linear[start..start + region.width as usize * channels].to_vec();
            if !self.asked {
                encode_srgb_row(&mut row, channels);
            }
            sink(y, DecodedRow::F32(&row))?;
        }
        Ok(DecodeReport {
            requested: region,
            access: DecodeAccess::CodecRegionRequest,
            rows: u64::from(region.height),
            output_sample_bytes: 0,
            known_full_frame_buffers: 0,
            peak_engine_managed_bytes: 0,
            opaque_codec_memory_unbounded: false,
            engine_buffer_bytes: 0,
            engine_copied_bytes: 0,
            work: crate::decoder::CodecWork::region_at_least(region),
        })
    }
}

impl Rows {
    fn new(linear: Vec<f32>, size: Size, alpha: AlphaMode) -> Self {
        Self {
            info: DecoderInfo {
                depth: 16,
                size,
                layout: match alpha {
                    AlphaMode::Opaque => ChannelLayout::Rgb,
                    _ => ChannelLayout::Rgba,
                },
                sample: SampleType::F32,
                access: DecodeAccess::CodecRegionRequest,
                alpha,
                rendered_icc: None,
                rendered_cicp: Some([1, 13, 0, 1]),
            },
            linear,
            offers_linear: Ok(true),
            asked: false,
        }
    }
}

/// Uniform numbers in `[0, 1)`.
fn unit_numbers() -> impl FnMut() -> f64 {
    let mut state = 0x9E37_79B9_7F4A_7C15_u64;
    move || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        f64::from(u32::try_from(state >> 40).unwrap()) / f64::from(1 << 24)
    }
}

/// Lanczos lobes that cancel to an alpha of about one code, over colors that
/// cancel with them: the division by that alpha multiplies every difference
/// of the rows by thousands, so straight-alpha inputs keep encoded rows at
/// every depth.
#[test]
fn cancelling_alpha_keeps_encoded_rows() {
    const WIDTH: u32 = 24;
    let source = Size::new(WIDTH, 1).unwrap();
    let target = Size::new(5, 1).unwrap();
    let taps = crate::quality::taps(WIDTH, target.width, 2, Filter::Lanczos3).unwrap();
    let weight = |negative: bool| -> f64 {
        taps.iter()
            .map(|tap| tap.weight)
            .filter(|&weight| (weight < 0.0) == negative)
            .sum()
    };
    let (positive, negative) = (weight(false), -weight(true));
    let mut unit = unit_numbers();
    for depth in [8_u8, 10, 12] {
        let mut tally = Tally::default();
        for _ in 0..2000 {
            let alpha = (0.6 + unit()) / f64::from(max_code(depth));
            let mut linear = vec![0.0_f32; WIDTH as usize * 4];
            // One color under the positive lobes and one under the negative.
            let colors: [[f64; 2]; 3] = std::array::from_fn(|_| {
                let under_positive = 0.05 + 0.9 * unit();
                let output = unit() * unit() * 0.3;
                let under_negative =
                    ((negative + alpha) * under_positive - output * alpha) / negative;
                [under_positive, under_negative.clamp(0.0, 1.0)]
            });
            #[allow(clippy::cast_possible_truncation)]
            for tap in &taps {
                let side = usize::from(tap.weight < 0.0);
                let pixel = &mut linear[tap.index as usize * 4..][..4];
                for (sample, color) in pixel.iter_mut().zip(&colors) {
                    *sample = color[side] as f32;
                }
                pixel[3] = [(negative + alpha) / positive, 1.0][side] as f32;
            }
            let mut rows = Rows::new(linear, source, AlphaMode::Straight);
            let got = render_source(&mut rows, target, Filter::Lanczos3, Some(1), depth).unwrap();
            assert!(!rows.asked, "{depth}");
            rows.asked = false;
            // The `f32` executor on encoded rows is itself up to 9 codes from
            // the reference at 12 bits here, with every source.
            if depth < 12 {
                let want = render_source(&mut rows, target, Filter::Lanczos3, None, depth).unwrap();
                tally.add(&want[8..12], &got[8..12], &format!("{depth}-bit"));
            }
        }
        assert!(depth == 12 || tally.samples > 1000, "{}", tally.samples);
    }
}

/// Two-dimensional Lanczos3 lobe cancellation at 8 bits: linear rows would
/// yield RGBA `(6, 6, 6, 1)` at the center pixel while both encoded `f32` and
/// the `f64` reference yield `(8, 8, 8, 1)` (2 codes off). Straight-alpha
/// inputs therefore keep encoded rows at 8 bits as well.
#[test]
fn two_dimensional_cancelling_alpha_keeps_encoded_rows() {
    let source = Size::new(4, 4).unwrap();
    let target = Size::new(5, 5).unwrap();
    let x_taps = crate::quality::taps(source.width, target.width, 2, Filter::Lanczos3).unwrap();
    let y_taps = crate::quality::taps(source.height, target.height, 2, Filter::Lanczos3).unwrap();
    let mut x_weights = [0.0_f64; 4];
    let mut y_weights = [0.0_f64; 4];
    for tap in &x_taps {
        x_weights[tap.index as usize] = tap.weight;
    }
    for tap in &y_taps {
        y_weights[tap.index as usize] = tap.weight;
    }
    let mut linear = vec![0.0_f32; 4 * 4 * 4];
    for (y, &wy) in y_weights.iter().enumerate() {
        for (x, &wx) in x_weights.iter().enumerate() {
            let (rgb, alpha) = if wx * wy >= 0.0 {
                (0.937_85_f32, 27_823.0_f32 / 65_535.0)
            } else {
                (0.940_366_74_f32, 65_517.0_f32 / 65_535.0)
            };
            let pixel = &mut linear[(y * 4 + x) * 4..][..4];
            pixel.copy_from_slice(&[rgb, rgb, rgb, alpha]);
        }
    }
    let mut rows = Rows::new(linear, source, AlphaMode::Straight);
    let got = render_source(&mut rows, target, Filter::Lanczos3, Some(1), 8).unwrap();
    assert!(!rows.asked, "8-bit alpha must keep encoded rows");
    rows.asked = false;
    let want = render_source(&mut rows, target, Filter::Lanczos3, None, 8).unwrap();
    let center = (2 * 5 + 2) * 4;
    assert_eq!(&want[center..center + 4], &[8, 8, 8, 1]);
    // Encoded `f32` stays within ADR-0021's 1-code bound on every ISA
    // (`[8, 8, 8, 1]` on 1-slot Scalar/NEON, `[7, 7, 7, 1]` on multi-slot
    // AVX2/AVX-512), whereas linear rows would drop to `[6, 6, 6, 1]`.
    assert_eq!(got[center + 3], 1);
    Tally::default().add(&want, &got, "8-bit 2D Lanczos3 cancellation");
}

/// Samples far beyond `[0, 1]`, where libjxl's sRGB curve leaves the sRGB
/// curve: linear rows must carry the difference that encoded rows carry.
#[test]
fn extended_samples_keep_the_encoding_step_of_the_source() {
    let source = Size::new(80, 32).unwrap();
    let mut unit = unit_numbers();
    for alpha in [AlphaMode::Opaque, AlphaMode::Straight] {
        let channels = if alpha == AlphaMode::Opaque { 3 } else { 4 };
        #[allow(clippy::cast_possible_truncation)]
        let linear: Vec<f32> = (0..80 * 32 * channels)
            .map(|index| {
                let value = unit();
                if index % channels == 3 {
                    value as f32
                } else if index / channels % 3 == 0 {
                    // Between -4 and 8 beside ordinary samples.
                    (value * 12.0 - 4.0) as f32
                } else {
                    value as f32
                }
            })
            .collect();
        let mut rows = Rows::new(linear, source, alpha);
        for depth in [8_u8, 10, 12] {
            for filter in [Filter::Area, Filter::Lanczos3] {
                let target = Size::new(33, 13).unwrap();
                let mut render = |threads| {
                    rows.asked = false;
                    let samples = render_source(&mut rows, target, filter, threads, depth);
                    (samples.unwrap(), rows.asked)
                };
                let (want, _) = render(None);
                let (got, asked) = render(Some(1));
                assert_eq!(asked, channels == 3);
                assert_eq!(got, render(Some(4)).0);
                let context = format!("{depth}-bit {filter:?} {channels} channels");
                Tally::default().add(&want, &got, &context);
            }
        }
    }
}

/// A source that fails to look at its headers fails the resize; it is not
/// read as encoded rows instead (ADR-0042 D3).
#[test]
fn a_failed_probe_fails_the_resize() {
    let size = Size::new(8, 8).unwrap();
    let target = Size::new(4, 4).unwrap();
    let mut rows = Rows::new(vec![0.5; 8 * 8 * 3], size, AlphaMode::Opaque);
    rows.offers_linear = Err(Error::AllocationFailed);
    let mut render = |depth| render_source(&mut rows, target, Filter::Area, Some(1), depth);
    assert_eq!(render(8), Err(Error::AllocationFailed));
    // Not asked at this depth.
    assert!(render(16).is_ok());
}
