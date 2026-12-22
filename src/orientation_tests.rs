#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss,
    reason = "test fixtures convert small, non-negative sample values"
)]

use super::{Orientation, OrientedSource};
use crate::color::AlphaMode;
use crate::decoder::{
    ChannelLayout, DecodeAccess, DecodeReport, DecodeSource, DecodedRow, DecoderInfo, SampleType,
};
use crate::error::Error;
use crate::geometry::{Rect, Size};
use crate::memory::MemoryBudget;

type Grid = Vec<Vec<u8>>;

/// Independent reference operations on a row-major grid of pixel ids.
fn flip_h(grid: &Grid) -> Grid {
    grid.iter()
        .map(|row| row.iter().rev().copied().collect())
        .collect()
}
fn flip_v(grid: &Grid) -> Grid {
    grid.iter().rev().cloned().collect()
}
fn transpose(grid: &Grid) -> Grid {
    (0..grid[0].len())
        .map(|x| grid.iter().map(|row| row[x]).collect())
        .collect()
}
fn rotate_cw(grid: &Grid) -> Grid {
    flip_h(&transpose(grid))
}
fn rotate_ccw(grid: &Grid) -> Grid {
    flip_v(&transpose(grid))
}

/// EXIF orientation semantics as listed in the TIFF/EXIF specification.
fn exif_reference(value: u16, stored: &Grid) -> Grid {
    match value {
        1 => stored.clone(),
        2 => flip_h(stored),
        3 => flip_v(&flip_h(stored)),
        4 => flip_v(stored),
        5 => transpose(stored),
        6 => rotate_cw(stored),
        7 => flip_v(&flip_h(&transpose(stored))),
        8 => rotate_ccw(stored),
        _ => unreachable!(),
    }
}

/// A stored-order source holding one channel per pixel id (`Rgb` layout
/// with three equal channels keeps the adapter's channel handling honest).
struct GridSource {
    info: DecoderInfo,
    grid: Grid,
    orientation: Orientation,
    float: bool,
}

impl GridSource {
    fn new(grid: Grid, orientation: Orientation, float: bool) -> Self {
        let size = Size::new(
            u32::try_from(grid[0].len()).unwrap(),
            u32::try_from(grid.len()).unwrap(),
        )
        .unwrap();
        Self {
            info: DecoderInfo {
                depth: 8,
                size,
                layout: ChannelLayout::Rgb,
                sample: if float {
                    SampleType::F32
                } else {
                    SampleType::U8
                },
                access: DecodeAccess::CodecRegionRequest,
                alpha: AlphaMode::Opaque,
                rendered_icc: None,
                rendered_cicp: Some([1, 13, 0, 1]),
            },
            grid,
            orientation,
            float,
        }
    }
}

impl DecodeSource for GridSource {
    fn info(&self) -> &DecoderInfo {
        &self.info
    }
    fn orientation(&self) -> Orientation {
        self.orientation
    }
    fn streams_rows(&self) -> bool {
        true
    }
    fn read_region(
        &mut self,
        region: Rect,
        _budget: &MemoryBudget,
        sink: &mut dyn FnMut(u32, DecodedRow<'_>) -> Result<(), Error>,
    ) -> Result<DecodeReport, Error> {
        assert!(region.fits(self.info.size), "{region:?}");
        for y in region.y..region.bottom() {
            let ids = &self.grid[y as usize][region.x as usize..region.right() as usize];
            let bytes: Vec<u8> = ids.iter().flat_map(|&id| [id, id, id]).collect();
            if self.float {
                let floats: Vec<f32> = bytes.iter().map(|&b| f32::from(b)).collect();
                sink(y, DecodedRow::F32(&floats))?;
            } else {
                sink(y, DecodedRow::U8(&bytes))?;
            }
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

fn stored_grid(width: u8, height: u8) -> Grid {
    (0..height)
        .map(|y| (0..width).map(|x| y * width + x + 1).collect())
        .collect()
}

/// Read `region` from an oriented source and return pixel ids per row.
fn read(source: &mut OrientedSource<'_>, region: Rect, budget: &MemoryBudget) -> Grid {
    let mut rows = Vec::new();
    let mut next = region.y;
    source
        .read_region(region, budget, &mut |y, row| {
            assert_eq!(y, next);
            next += 1;
            let ids: Vec<u8> = match row {
                DecodedRow::U8(samples) => samples.chunks(3).map(|px| px[0]).collect(),
                DecodedRow::F32(samples) => samples
                    .chunks(3)
                    .map(|px| u8::try_from(px[0] as u32).unwrap())
                    .collect(),
            };
            rows.push(ids);
            Ok(())
        })
        .unwrap();
    rows
}

#[test]
fn every_exif_orientation_matches_the_reference_for_every_crop() {
    let stored = stored_grid(4, 3);
    for value in 1..=8 {
        for float in [false, true] {
            let orientation = Orientation::from_exif(value).unwrap();
            let expected = exif_reference(value, &stored);
            let mut source = OrientedSource::new(Box::new(GridSource::new(
                stored.clone(),
                orientation,
                float,
            )))
            .unwrap();
            let size = source.info().size;
            assert_eq!(size.width as usize, expected[0].len(), "EXIF {value}");
            assert_eq!(size.height as usize, expected.len(), "EXIF {value}");
            let budget = MemoryBudget::new(1 << 16);
            assert_eq!(
                read(
                    &mut source,
                    Rect::new(0, 0, size.width, size.height).unwrap(),
                    &budget
                ),
                expected,
                "EXIF {value}, float {float}"
            );
            // Every display sub-rectangle maps to exactly its stored footprint.
            for y in 0..size.height {
                for x in 0..size.width {
                    for height in 1..=size.height - y {
                        for width in 1..=size.width - x {
                            let crop = Rect::new(x, y, width, height).unwrap();
                            let got = read(&mut source, crop, &budget);
                            let want: Grid = expected[y as usize..(y + height) as usize]
                                .iter()
                                .map(|row| row[x as usize..(x + width) as usize].to_vec())
                                .collect();
                            assert_eq!(got, want, "EXIF {value}, crop {crop:?}");
                        }
                    }
                }
            }
            assert_eq!(budget.snapshot().live, 0, "buffers are released");
        }
    }
}

#[test]
fn avif_rotation_and_mirror_compose_in_association_order() {
    let stored = stored_grid(3, 2);
    for rotation in 0..4_u8 {
        for mirror in [None, Some(0_u8), Some(1)] {
            // irot: anticlockwise quarter turns; imir axis 0 exchanges top and
            // bottom, axis 1 exchanges left and right.
            let mut expected = stored.clone();
            for _ in 0..rotation {
                expected = rotate_ccw(&expected);
            }
            expected = match mirror {
                None => expected,
                Some(0) => flip_v(&expected),
                Some(_) => flip_h(&expected),
            };
            let orientation = Orientation::from_avif(rotation, mirror).unwrap();
            let mut source = OrientedSource::new(Box::new(GridSource::new(
                stored.clone(),
                orientation,
                false,
            )))
            .unwrap();
            let size = source.info().size;
            let budget = MemoryBudget::new(1 << 16);
            assert_eq!(
                read(
                    &mut source,
                    Rect::new(0, 0, size.width, size.height).unwrap(),
                    &budget
                ),
                expected,
                "irot {rotation}, imir {mirror:?}"
            );
        }
    }
    assert_eq!(Orientation::from_avif(4, None), None);
    assert_eq!(Orientation::from_avif(0, Some(2)), None);
}

#[test]
fn reorientation_is_budgeted_reported_and_bounds_checked() {
    let stored = stored_grid(4, 3);
    let orientation = Orientation::from_exif(6).unwrap();
    let mut source =
        OrientedSource::new(Box::new(GridSource::new(stored, orientation, false))).unwrap();
    let region = Rect::new(1, 1, 2, 2).unwrap();

    let tiny = MemoryBudget::new(4);
    assert!(matches!(
        source.read_region(region, &tiny, &mut |_, _| Ok(())),
        Err(Error::BudgetExceeded { .. })
    ));
    assert_eq!(tiny.snapshot().live, 0);

    let budget = MemoryBudget::new(1 << 10);
    let report = source
        .read_region(region, &budget, &mut |_, _| Ok(()))
        .unwrap();
    // The 2×2 display crop needs a 2×2 stored region of RGB8 samples.
    assert_eq!(report.engine_buffer_bytes, 2 * 2 * 3);
    assert_eq!(report.requested, region);
    assert_eq!(report.rows, 2);
    assert_eq!(budget.snapshot().live, 0);

    let outside = Rect::new(2, 3, 2, 2).unwrap();
    assert_eq!(
        source
            .read_region(outside, &budget, &mut |_, _| Ok(()))
            .err(),
        Some(Error::OutOfBounds)
    );
    assert_eq!(Orientation::from_exif(0), None);
    assert_eq!(Orientation::from_exif(9), None);
}

/// A stored-order source with `channels` distinct samples per pixel, so a
/// channel or alpha mix-up shows; it also carries non-default alpha and color
/// metadata that reorientation must pass through unchanged.
struct ChannelSource {
    info: DecoderInfo,
    grid: Grid,
    orientation: Orientation,
}

const LAYOUTS: [(ChannelLayout, AlphaMode); 4] = [
    (ChannelLayout::Gray, AlphaMode::Opaque),
    (ChannelLayout::GrayAlpha, AlphaMode::Straight),
    (ChannelLayout::Rgb, AlphaMode::Opaque),
    (ChannelLayout::Rgba, AlphaMode::Premultiplied),
];

fn pixel(id: u8, channels: usize) -> Vec<u8> {
    [id, 255 - id, id ^ 0x55, id / 2 + 1][..channels].to_vec()
}

impl DecodeSource for ChannelSource {
    fn info(&self) -> &DecoderInfo {
        &self.info
    }
    fn orientation(&self) -> Orientation {
        self.orientation
    }
    fn streams_rows(&self) -> bool {
        true
    }
    fn read_region(
        &mut self,
        region: Rect,
        _budget: &MemoryBudget,
        sink: &mut dyn FnMut(u32, DecodedRow<'_>) -> Result<(), Error>,
    ) -> Result<DecodeReport, Error> {
        let channels = usize::from(self.info.layout.channels());
        for y in region.y..region.bottom() {
            let row: Vec<u8> = self.grid[y as usize][region.x as usize..region.right() as usize]
                .iter()
                .flat_map(|&id| pixel(id, channels))
                .collect();
            if self.info.sample == SampleType::F32 {
                let floats: Vec<f32> = row.iter().map(|&b| f32::from(b)).collect();
                sink(y, DecodedRow::F32(&floats))?;
            } else {
                sink(y, DecodedRow::U8(&row))?;
            }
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

/// #68: every orientation keeps each pixel's channels together (including
/// alpha in gray+alpha and RGBA), maps every display crop to the correct
/// stored samples, and passes the alpha mode and rendered color through.
/// Gray+alpha rows failed with `UnsupportedCodecLayout` before 2026-11-12.
#[test]
fn every_orientation_keeps_channels_alpha_and_color_for_every_crop() {
    let stored = stored_grid(5, 3);
    let icc = vec![1, 2, 3];
    for (layout, alpha) in LAYOUTS {
        let channels = usize::from(layout.channels());
        for float in [false, true] {
            for value in 1..=8 {
                let expected = exif_reference(value, &stored);
                let source = ChannelSource {
                    info: DecoderInfo {
                        depth: 8,
                        size: Size::new(5, 3).unwrap(),
                        layout,
                        sample: if float {
                            SampleType::F32
                        } else {
                            SampleType::U8
                        },
                        access: DecodeAccess::CodecRegionRequest,
                        alpha,
                        rendered_icc: Some(icc.clone()),
                        rendered_cicp: Some([12, 13, 0, 1]),
                    },
                    grid: stored.clone(),
                    orientation: Orientation::from_exif(value).unwrap(),
                };
                let mut oriented = OrientedSource::new(Box::new(source)).unwrap();
                let info = oriented.info().clone();
                assert_eq!((info.layout, info.alpha), (layout, alpha));
                assert_eq!(info.rendered_icc.as_deref(), Some(icc.as_slice()));
                assert_eq!(info.rendered_cicp, Some([12, 13, 0, 1]));
                let (width, height) = (info.size.width, info.size.height);
                for y in 0..height {
                    for x in 0..width {
                        let region = Rect::new(x, y, width - x, height - y).unwrap();
                        let budget = MemoryBudget::new(1 << 12);
                        let mut next = y;
                        let report = oriented
                            .read_region(region, &budget, &mut |row_y, row| {
                                assert_eq!(row_y, next);
                                next += 1;
                                let samples: Vec<u8> = match row {
                                    DecodedRow::U8(samples) => samples.to_vec(),
                                    DecodedRow::F32(samples) => {
                                        samples.iter().map(|&v| v as u8).collect()
                                    }
                                };
                                let want: Vec<u8> = expected[row_y as usize]
                                    [x as usize..width as usize]
                                    .iter()
                                    .flat_map(|&id| pixel(id, channels))
                                    .collect();
                                assert_eq!(samples, want, "{layout:?} {value} {region:?}");
                                Ok(())
                            })
                            .unwrap();
                        assert_eq!(next, height);
                        let bytes = region.width as usize
                            * region.height as usize
                            * channels
                            * if float { 4 } else { 1 };
                        if value == 2
                            && u64::from(region.width) * u64::from(region.height)
                                > u64::from(info.size.width)
                        {
                            // Orientation 2 streams row by row when the crop exceeds one source
                            // scanline: zero region buffer, one copy.
                            assert_eq!(report.engine_buffer_bytes, 0);
                            assert_eq!(report.engine_copied_bytes, bytes as u64);
                        } else {
                            assert_eq!(report.engine_buffer_bytes, bytes);
                            assert_eq!(report.engine_copied_bytes, 2 * bytes as u64);
                        }
                        assert_eq!(budget.snapshot().live, 0);
                    }
                }
            }
        }
    }
}

/// #68 accounting at camera sizes, without decoding pixels: orientation 2
/// streams row by row in O(1 row) memory; orientations 3, 4 and 6 materialize
/// the stored region once (and only transposing orientation 6 uses parallel
/// gather blocks when `threads > 1`). One byte too few fails before decoding;
/// the reported bytes are exact.
#[test]
fn camera_size_orientation_costs_are_reported_exactly() {
    for (width, height) in [(6000_u32, 4000_u32), (8000, 6000)] {
        let frame = width as usize * height as usize * 3;
        for value in [2_u16, 3, 4, 6] {
            let orientation = Orientation::from_exif(value).unwrap();
            let display = orientation
                .display_size(Size::new(width, height).unwrap())
                .unwrap();
            let row = display.width as usize * 3;
            let make = || ConstantSource {
                info: DecoderInfo {
                    depth: 8,
                    size: Size::new(width, height).unwrap(),
                    layout: ChannelLayout::Rgb,
                    sample: SampleType::U8,
                    access: DecodeAccess::CodecRegionRequest,
                    alpha: AlphaMode::Opaque,
                    rendered_icc: None,
                    rendered_cicp: Some([1, 13, 0, 1]),
                },
                orientation,
                row: vec![7; width as usize * 3],
            };
            let full = Rect::new(0, 0, display.width, display.height).unwrap();
            let min_budget = if value == 2 { row } else { frame };
            let short = MemoryBudget::new(min_budget - 1);
            let mut oriented = OrientedSource::new(Box::new(make())).unwrap();
            assert!(matches!(
                oriented.read_region(full, &short, &mut |_, _| Ok(())),
                Err(Error::BudgetExceeded { .. })
            ));
            assert_eq!(short.snapshot().live, 0);
            for threads in [1, 8] {
                let budget = MemoryBudget::new(usize::MAX / 4);
                let mut oriented = OrientedSource::new(Box::new(make()))
                    .unwrap()
                    .with_threads(threads);
                let mut rows = 0_u32;
                let report = oriented
                    .read_region(full, &budget, &mut |_, _| {
                        rows += 1;
                        Ok(())
                    })
                    .unwrap();
                assert_eq!(rows, display.height);
                let peak = budget.snapshot().peak;
                if value == 2 {
                    // Streamed horizontal mirror: zero region buffer, one copy, one-row peak.
                    assert_eq!(report.engine_buffer_bytes, 0);
                    assert_eq!(report.engine_copied_bytes, frame as u64);
                    assert_eq!(peak, row, "{width}x{height} {value} t={threads}");
                } else {
                    assert_eq!(report.engine_buffer_bytes, frame);
                    assert_eq!(report.engine_copied_bytes, 2 * frame as u64);
                    // Non-transposing (3, 4) always hold one display row;
                    // transposing (6) holds 16 display rows sequentially or up
                    // to `2 * threads + 1` blocks of 16 rows in parallel.
                    if !orientation.transpose {
                        assert_eq!(peak, frame + row, "{width}x{height} {value} t={threads}");
                    } else if threads == 1 {
                        assert_eq!(peak, frame + 16 * row, "{width}x{height} {value}");
                    } else {
                        // Emitting block is dropped before submitting the next
                        // job, so at most `threads + 1` blocks are live at once.
                        assert!(peak > frame + row && peak <= frame + (threads + 1) * 16 * row);
                    }
                }
                assert_eq!(budget.snapshot().live, 0);
            }
        }
    }
}

/// Emits one constant row per stored row without allocating a frame.
struct ConstantSource {
    info: DecoderInfo,
    orientation: Orientation,
    row: Vec<u8>,
}

impl DecodeSource for ConstantSource {
    fn info(&self) -> &DecoderInfo {
        &self.info
    }
    fn orientation(&self) -> Orientation {
        self.orientation
    }
    fn streams_rows(&self) -> bool {
        true
    }
    fn read_region(
        &mut self,
        region: Rect,
        _budget: &MemoryBudget,
        sink: &mut dyn FnMut(u32, DecodedRow<'_>) -> Result<(), Error>,
    ) -> Result<DecodeReport, Error> {
        let start = region.x as usize * 3;
        for y in region.y..region.bottom() {
            sink(
                y,
                DecodedRow::U8(&self.row[start..start + region.width as usize * 3]),
            )?;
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

/// A stored grid tall and wide enough that every orientation has more
/// display rows than the parallel threshold, with a partial last block.
fn tall_grid() -> Grid {
    (0..90_u32)
        .map(|y| {
            (0..70_u32)
                .map(|x| ((x * 31 + y * 17) ^ (y >> 2)) as u8)
                .collect()
        })
        .collect()
}

#[test]
fn parallel_gather_matches_the_reference_for_every_orientation_and_thread_count() {
    let stored = tall_grid();
    for value in 1..=8 {
        let expected = exif_reference(value, &stored);
        let orientation = Orientation::from_exif(value).unwrap();
        let (width, height) = (expected[0].len() as u32, expected.len() as u32);
        let regions = [
            Rect::new(0, 0, width, height).unwrap(),
            Rect::new(3, 5, width - 7, height - 6).unwrap(),
            Rect::new(1, 0, 9, 64).unwrap(),
        ];
        for float in [false, true] {
            for region in regions {
                let want: Grid = expected[region.y as usize..region.bottom() as usize]
                    .iter()
                    .map(|row| row[region.x as usize..region.right() as usize].to_vec())
                    .collect();
                for threads in [1, 2, 3, 8] {
                    let mut source = OrientedSource::new(Box::new(GridSource::new(
                        stored.clone(),
                        orientation,
                        float,
                    )))
                    .unwrap()
                    .with_threads(threads);
                    let budget = MemoryBudget::new(1 << 20);
                    assert_eq!(
                        read(&mut source, region, &budget),
                        want,
                        "EXIF {value}, float {float}, {region:?}, {threads} threads"
                    );
                    assert_eq!(budget.snapshot().live, 0, "buffers are released");
                }
            }
        }
    }
}

#[test]
fn parallel_gather_cancels_and_fails_cleanly() {
    let orientation = Orientation::from_exif(6).unwrap();
    let make = || {
        OrientedSource::new(Box::new(GridSource::new(tall_grid(), orientation, false)))
            .unwrap()
            .with_threads(4)
    };
    let mut source = make();
    let full = Rect::new(0, 0, 90, 70).unwrap();
    // A sink that cancels after 20 rows stops the workers and frees memory.
    let budget = MemoryBudget::new(1 << 20);
    let mut rows = 0;
    let result = source.read_region(full, &budget, &mut |y, _| {
        if rows == 20 {
            return Err(Error::Cancelled);
        }
        assert_eq!(y, rows);
        rows += 1;
        Ok(())
    });
    assert_eq!(result.err(), Some(Error::Cancelled));
    assert_eq!(rows, 20);
    assert_eq!(budget.snapshot().live, 0);
    // Room for the stored region but not for a block of gathered rows: the
    // worker's allocation error reaches the caller.
    let region_bytes = 90 * 70 * 3;
    let budget = MemoryBudget::new(region_bytes + 100);
    assert!(matches!(
        make().read_region(full, &budget, &mut |_, _| Ok(())),
        Err(Error::BudgetExceeded { .. })
    ));
    assert_eq!(budget.snapshot().live, 0);
}

/// Compare an adapter's upright output with ImageMagick/libheif references
/// (`tests/fixtures/orientation/README.md`).
#[cfg(any(feature = "jpeg-read", feature = "avif-read"))]
fn assert_matches_reference(mut source: Box<dyn DecodeSource + '_>, reference: &[u8], name: &str) {
    if !source.orientation().is_identity() {
        source = Box::new(OrientedSource::new(source).unwrap());
    }
    let size = source.info().size;
    assert_eq!(
        reference.len(),
        size.width as usize * size.height as usize * 3,
        "{name}: upright dimensions"
    );
    let budget = MemoryBudget::new(1 << 20);
    let mut actual = Vec::new();
    source
        .read_region(
            Rect::new(0, 0, size.width, size.height).unwrap(),
            &budget,
            &mut |_, row| {
                match row {
                    DecodedRow::U8(samples) => actual.extend_from_slice(samples),
                    DecodedRow::F32(samples) => actual.extend(
                        samples
                            .iter()
                            .map(|&v| (v * 255.0).round().clamp(0.0, 255.0) as u8),
                    ),
                }
                Ok(())
            },
        )
        .unwrap();
    let errors: Vec<u32> = actual
        .iter()
        .zip(reference)
        .map(|(&a, &b)| u32::from(a.abs_diff(b)))
        .collect();
    let mean = f64::from(errors.iter().sum::<u32>()) / errors.len() as f64;
    // A wrong orientation swaps the distinct 4×4 color blocks: mean ≫ 20.
    assert!(mean < 2.0, "{name}: mean error {mean}");
    assert!(errors.iter().all(|&e| e <= 24), "{name}: max error");
}

#[cfg(feature = "jpeg-read")]
#[test]
fn jpeg_exif_orientations_match_imagemagick() {
    use crate::codecs::jpeg::JpegSource;
    let fixtures: [(&[u8], &[u8]); 8] = [
        (
            include_bytes!("../tests/fixtures/orientation/jpeg-1.jpg"),
            include_bytes!("../tests/fixtures/orientation/jpeg-1.rgb"),
        ),
        (
            include_bytes!("../tests/fixtures/orientation/jpeg-2.jpg"),
            include_bytes!("../tests/fixtures/orientation/jpeg-2.rgb"),
        ),
        (
            include_bytes!("../tests/fixtures/orientation/jpeg-3.jpg"),
            include_bytes!("../tests/fixtures/orientation/jpeg-3.rgb"),
        ),
        (
            include_bytes!("../tests/fixtures/orientation/jpeg-4.jpg"),
            include_bytes!("../tests/fixtures/orientation/jpeg-4.rgb"),
        ),
        (
            include_bytes!("../tests/fixtures/orientation/jpeg-5.jpg"),
            include_bytes!("../tests/fixtures/orientation/jpeg-5.rgb"),
        ),
        (
            include_bytes!("../tests/fixtures/orientation/jpeg-6.jpg"),
            include_bytes!("../tests/fixtures/orientation/jpeg-6.rgb"),
        ),
        (
            include_bytes!("../tests/fixtures/orientation/jpeg-7.jpg"),
            include_bytes!("../tests/fixtures/orientation/jpeg-7.rgb"),
        ),
        (
            include_bytes!("../tests/fixtures/orientation/jpeg-8.jpg"),
            include_bytes!("../tests/fixtures/orientation/jpeg-8.rgb"),
        ),
    ];
    for (index, (file, reference)) in fixtures.iter().enumerate() {
        let source = JpegSource::new(file).unwrap();
        assert_matches_reference(Box::new(source), reference, &format!("jpeg-{}", index + 1));
    }
}

#[cfg(feature = "avif-read")]
#[test]
fn avif_irot_imir_match_libheif() {
    use crate::codecs::avif::AvifSource;
    let fixtures: [(&[u8], &[u8]); 8] = [
        (
            include_bytes!("../tests/fixtures/orientation/avif-1.avif"),
            include_bytes!("../tests/fixtures/orientation/avif-1.rgb"),
        ),
        (
            include_bytes!("../tests/fixtures/orientation/avif-2.avif"),
            include_bytes!("../tests/fixtures/orientation/avif-2.rgb"),
        ),
        (
            include_bytes!("../tests/fixtures/orientation/avif-3.avif"),
            include_bytes!("../tests/fixtures/orientation/avif-3.rgb"),
        ),
        (
            include_bytes!("../tests/fixtures/orientation/avif-4.avif"),
            include_bytes!("../tests/fixtures/orientation/avif-4.rgb"),
        ),
        (
            include_bytes!("../tests/fixtures/orientation/avif-5.avif"),
            include_bytes!("../tests/fixtures/orientation/avif-5.rgb"),
        ),
        (
            include_bytes!("../tests/fixtures/orientation/avif-6.avif"),
            include_bytes!("../tests/fixtures/orientation/avif-6.rgb"),
        ),
        (
            include_bytes!("../tests/fixtures/orientation/avif-7.avif"),
            include_bytes!("../tests/fixtures/orientation/avif-7.rgb"),
        ),
        (
            include_bytes!("../tests/fixtures/orientation/avif-8.avif"),
            include_bytes!("../tests/fixtures/orientation/avif-8.rgb"),
        ),
    ];
    for (index, (file, reference)) in fixtures.iter().enumerate() {
        let source = AvifSource::new(file).unwrap();
        assert_matches_reference(Box::new(source), reference, &format!("avif-{}", index + 1));
    }
}

#[cfg(feature = "avif-read")]
fn avif_orientation_fixture(name: &str) -> Vec<u8> {
    let fixtures = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("codecs/libavif-rs/upstream/libavif/tests/data");
    std::fs::read(fixtures.join(name)).unwrap()
}

#[cfg(feature = "avif-read")]
fn avif_with_mirror_property(mut bytes: Vec<u8>) -> Vec<u8> {
    // Both boxes have one byte of payload. The quarter turn's value 1
    // becomes a left-right mirror.
    let tag = bytes.windows(4).position(|bytes| bytes == b"irot").unwrap();
    assert_eq!(bytes[tag + 4], 1);
    bytes[tag..tag + 4].copy_from_slice(b"imir");
    bytes
}

#[cfg(feature = "avif-read")]
#[test]
fn avif_mismatched_alpha_orientation_fails_before_pixel_decode() {
    use crate::codecs::avif::AvifSource;
    use crate::error::Error;
    use crate::pipeline::AvifDecoder;

    let missing_rotation = avif_orientation_fixture("abc_color_irot_alpha_NOirot.avif");
    let missing_rotation_with_unknown_properties = avif_orientation_fixture("clop_irot_imor.avif");
    let missing_mirror = avif_with_mirror_property(missing_rotation.clone());

    // Transfer the final color association (irot) to alpha in ipma, keeping
    // both items and their payloads intact. Upstream refuses this explicit
    // mismatch too, and Ferrisma should still give the specific diagnostic.
    let mut alpha_only_rotation = missing_rotation.clone();
    let entries = alpha_only_rotation
        .windows(4)
        .position(|bytes| bytes == b"ipma")
        .unwrap()
        + 12;
    let associations = &mut alpha_only_rotation[entries..entries + 15];
    assert_eq!(
        associations,
        &[0, 1, 5, 1, 2, 0x83, 4, 0x85, 0, 2, 4, 1, 6, 0x87, 8]
    );
    associations[7..].rotate_left(1);
    associations[2] -= 1;
    associations[9] += 1;

    for decoder in [AvifDecoder::Dav1d, AvifDecoder::Libaom] {
        for bytes in [
            &missing_rotation,
            &missing_rotation_with_unknown_properties,
            &missing_mirror,
            &alpha_only_rotation,
        ] {
            assert!(
                matches!(
                    AvifSource::new_bounded(bytes, 512 * 256, decoder),
                    Err(Error::AvifAlphaOrientationMismatch)
                ),
                "{decoder:?}"
            );
        }
    }
}

#[cfg(feature = "avif-read")]
#[test]
fn avif_unequal_alpha_orientation_values_and_order_are_rejected() {
    use crate::codecs::avif::AvifSource;
    use crate::error::Error;
    use crate::pipeline::AvifDecoder;

    fn with_transforms(
        primary_tag: [u8; 4],
        second_tag: [u8; 4],
        second_value: u8,
        associations: &[u8; 17],
    ) -> Vec<u8> {
        let mut bytes = avif_orientation_fixture("clop_irot_imor.avif");
        for (old, tag, value) in [
            (b"irot", primary_tag, 1),
            (b"imor", second_tag, second_value),
        ] {
            let at = bytes.windows(4).position(|bytes| bytes == old).unwrap();
            assert_eq!(bytes[at + 4], 1);
            bytes[at..at + 4].copy_from_slice(&tag);
            bytes[at + 4] = value;
        }
        let at = bytes.windows(4).position(|bytes| bytes == b"ipma").unwrap() + 12;
        let entries = &mut bytes[at..at + associations.len()];
        assert_eq!(
            entries,
            &[
                0, 1, 7, 1, 2, 0x83, 4, 5, 0x86, 7, 0, 2, 4, 1, 8, 0x89, 0x0a
            ]
        );
        entries.copy_from_slice(associations);
        bytes
    }

    // Both items carry one property of the same type. Color uses index 6,
    // and alpha uses the rewritten index 7.
    let separate_properties = [
        0, 1, 6, 1, 2, 0x83, 4, 5, 0x86, 0, 2, 5, 1, 8, 0x89, 0x0a, 0x87,
    ];
    // Both items carry the same rotation and mirror. Drop the redundant
    // colr and the unknown clop associations to fit both transforms in the
    // existing ipma box while retaining its size and the data offsets.
    let ordered = [
        0, 1, 5, 1, 2, 0x83, 0x86, 0x87, 0, 2, 6, 1, 8, 0x89, 0x0a, 0x86, 0x87,
    ];
    let mut reversed = ordered;
    reversed.swap(15, 16);

    for (matching, mismatched) in [
        (
            with_transforms(*b"irot", *b"irot", 1, &separate_properties),
            with_transforms(*b"irot", *b"irot", 2, &separate_properties),
        ),
        (
            with_transforms(*b"imir", *b"imir", 1, &separate_properties),
            with_transforms(*b"imir", *b"imir", 0, &separate_properties),
        ),
        (
            with_transforms(*b"irot", *b"imir", 1, &ordered),
            with_transforms(*b"irot", *b"imir", 1, &reversed),
        ),
    ] {
        for decoder in [AvifDecoder::Dav1d, AvifDecoder::Libaom] {
            assert!(AvifSource::new_bounded(&matching, 512 * 256, decoder).is_ok());
            assert!(
                matches!(
                    AvifSource::new_bounded(&mismatched, 512 * 256, decoder),
                    Err(Error::AvifAlphaOrientationMismatch)
                ),
                "{decoder:?}"
            );
        }
    }
}

#[cfg(feature = "avif-read")]
#[test]
fn avif_matching_alpha_orientation_is_applied_to_pixels() {
    use crate::codecs::avif::AvifSource;
    use crate::pipeline::AvifDecoder;

    fn alpha(mut source: impl DecodeSource) -> (Size, Vec<u32>) {
        let size = source.info().size;
        assert_eq!(source.info().layout, ChannelLayout::Rgba);
        let mut alpha = Vec::new();
        source
            .read_region(
                Rect::new(0, 0, size.width, size.height).unwrap(),
                &MemoryBudget::new(8 << 20),
                &mut |_, row| {
                    match row {
                        DecodedRow::U8(samples) => {
                            let (pixels, _) = samples.as_chunks::<4>();
                            alpha.extend(pixels.iter().map(|pixel| u32::from(pixel[3])));
                        }
                        DecodedRow::F32(samples) => {
                            let (pixels, _) = samples.as_chunks::<4>();
                            alpha.extend(pixels.iter().map(|pixel| pixel[3].to_bits()));
                        }
                    }
                    Ok(())
                },
            )
            .unwrap();
        assert_eq!(alpha.len(), (size.width * size.height) as usize);
        (size, alpha)
    }

    fn open(bytes: &[u8], decoder: AvifDecoder) -> AvifSource<'_> {
        AvifSource::new_bounded(bytes, 512 * 256, decoder).unwrap()
    }

    let matching_rotation = avif_orientation_fixture("abc_color_irot_alpha_irot.avif");
    let matching_mirror = avif_with_mirror_property(matching_rotation.clone());
    let no_orientation = avif_orientation_fixture("color_grid_alpha_nogrid.avif");

    for decoder in [AvifDecoder::Dav1d, AvifDecoder::Libaom] {
        let upright = |bytes| alpha(OrientedSource::new(Box::new(open(bytes, decoder))).unwrap());
        assert_eq!(
            upright(&no_orientation),
            alpha(open(&no_orientation, decoder))
        );

        for (bytes, rotated) in [(&matching_rotation, true), (&matching_mirror, false)] {
            let (stored_size, stored) = alpha(open(bytes, decoder));
            let (display_size, display) = upright(bytes);
            assert_eq!(
                (display_size.width, display_size.height),
                if rotated {
                    (stored_size.height, stored_size.width)
                } else {
                    (stored_size.width, stored_size.height)
                }
            );
            assert!(stored.iter().any(|&value| value != stored[0]));

            // Compare every sample after the anticlockwise quarter turn or
            // left-right mirror signaled by both items.
            for y in 0..stored_size.height {
                for x in 0..stored_size.width {
                    let from = (y * stored_size.width + x) as usize;
                    let flipped_x = stored_size.width - 1 - x;
                    let to = if rotated {
                        flipped_x * display_size.width + y
                    } else {
                        y * display_size.width + flipped_x
                    } as usize;
                    assert_eq!(display[to], stored[from], "{decoder:?} at ({x}, {y})");
                }
            }
        }
    }
}

#[cfg(feature = "jpeg-xl-read")]
#[test]
fn jpeg_xl_orientations_are_rendered_upright_for_every_crop() {
    use crate::codecs::jxl::JxlSource;
    let fixtures: [(&[u8], &[u8]); 8] = [
        (
            include_bytes!("../tests/fixtures/orientation/jxl-1.jxl"),
            include_bytes!("../tests/fixtures/orientation/jxl-1.rgb"),
        ),
        (
            include_bytes!("../tests/fixtures/orientation/jxl-2.jxl"),
            include_bytes!("../tests/fixtures/orientation/jxl-2.rgb"),
        ),
        (
            include_bytes!("../tests/fixtures/orientation/jxl-3.jxl"),
            include_bytes!("../tests/fixtures/orientation/jxl-3.rgb"),
        ),
        (
            include_bytes!("../tests/fixtures/orientation/jxl-4.jxl"),
            include_bytes!("../tests/fixtures/orientation/jxl-4.rgb"),
        ),
        (
            include_bytes!("../tests/fixtures/orientation/jxl-5.jxl"),
            include_bytes!("../tests/fixtures/orientation/jxl-5.rgb"),
        ),
        (
            include_bytes!("../tests/fixtures/orientation/jxl-6.jxl"),
            include_bytes!("../tests/fixtures/orientation/jxl-6.rgb"),
        ),
        (
            include_bytes!("../tests/fixtures/orientation/jxl-7.jxl"),
            include_bytes!("../tests/fixtures/orientation/jxl-7.rgb"),
        ),
        (
            include_bytes!("../tests/fixtures/orientation/jxl-8.jxl"),
            include_bytes!("../tests/fixtures/orientation/jxl-8.rgb"),
        ),
    ];
    for (index, (file, reference)) in fixtures.iter().enumerate() {
        let name = format!("jxl-{}", index + 1);
        let mut source = JxlSource::new(file).unwrap();
        assert!(
            source.orientation().is_identity(),
            "{name}: rendered upright"
        );
        let size = source.info().size;
        let width = size.width as usize;
        assert_eq!(reference.len(), width * size.height as usize * 3, "{name}");
        // Lossless fixtures: every display crop must match exactly. Since
        // the region-retaining callback (ADR-0032, 2026-11-12) also 1-pixel
        // crops at the corners, odd offsets and the far edges.
        let crops = [
            Rect::new(0, 0, size.width, size.height).unwrap(),
            Rect::new(3, 2, 5, 7).unwrap(),
            Rect::new(size.width - 6, size.height - 9, 6, 9).unwrap(),
            Rect::new(1, size.height - 1, size.width - 2, 1).unwrap(),
            Rect::new(0, 0, 1, 1).unwrap(),
            Rect::new(size.width - 1, size.height - 1, 1, 1).unwrap(),
            Rect::new(size.width - 1, 0, 1, size.height).unwrap(),
            Rect::new(5, 3, 3, 1).unwrap(),
            Rect::new(1, 1, size.width - 1, size.height - 1).unwrap(),
        ];
        for crop in crops {
            let budget = MemoryBudget::new(1 << 20);
            let mut next = crop.y;
            source
                .read_region(crop, &budget, &mut |y, row| {
                    assert_eq!(y, next);
                    next += 1;
                    let DecodedRow::F32(samples) = row else {
                        panic!("{name}: JPEG XL rows are float");
                    };
                    let start = (y as usize * width + crop.x as usize) * 3;
                    let want = &reference[start..start + crop.width as usize * 3];
                    for (got, &want) in samples.iter().zip(want) {
                        let got = (got * 255.0).round();
                        assert!(
                            (got - f32::from(want)).abs() <= 1.0,
                            "{name}: crop {crop:?} row {y}"
                        );
                    }
                    Ok(())
                })
                .unwrap();
            assert_eq!(next, crop.bottom(), "{name}: crop {crop:?}");
        }
    }
}

/// Lossy (`VarDCT`) JPEG XL files with every header orientation, written and
/// captured as upright RGBA8 by libjxl a16d32d (libjxl-rs
/// `decoder-geometry-fixtures.json`). All eight carry the same stored
/// codestream, so each upright output must be exactly the EXIF transform of
/// the orientation-1 output, and every display crop exactly a slice of it.
#[cfg(feature = "jpeg-xl-read")]
mod lossy_jpeg_xl {
    use super::{DecodeSource, DecodedRow, MemoryBudget, Rect, exif_reference, stored_grid};
    use crate::color::AlphaMode;
    use crate::decoder::ChannelLayout;

    /// RGB samples per pixel.
    const C: usize = 3;

    const FILES: [(&[u8], &[u8]); 8] = [
        (
            include_bytes!("../codecs/libjxl-rs/tests/data/decoder-geometry/orientation-1.jxl"),
            include_bytes!("../codecs/libjxl-rs/tests/data/decoder-geometry/orientation-1.rgba8"),
        ),
        (
            include_bytes!("../codecs/libjxl-rs/tests/data/decoder-geometry/orientation-2.jxl"),
            include_bytes!("../codecs/libjxl-rs/tests/data/decoder-geometry/orientation-2.rgba8"),
        ),
        (
            include_bytes!("../codecs/libjxl-rs/tests/data/decoder-geometry/orientation-3.jxl"),
            include_bytes!("../codecs/libjxl-rs/tests/data/decoder-geometry/orientation-3.rgba8"),
        ),
        (
            include_bytes!("../codecs/libjxl-rs/tests/data/decoder-geometry/orientation-4.jxl"),
            include_bytes!("../codecs/libjxl-rs/tests/data/decoder-geometry/orientation-4.rgba8"),
        ),
        (
            include_bytes!("../codecs/libjxl-rs/tests/data/decoder-geometry/orientation-5.jxl"),
            include_bytes!("../codecs/libjxl-rs/tests/data/decoder-geometry/orientation-5.rgba8"),
        ),
        (
            include_bytes!("../codecs/libjxl-rs/tests/data/decoder-geometry/orientation-6.jxl"),
            include_bytes!("../codecs/libjxl-rs/tests/data/decoder-geometry/orientation-6.rgba8"),
        ),
        (
            include_bytes!("../codecs/libjxl-rs/tests/data/decoder-geometry/orientation-7.jxl"),
            include_bytes!("../codecs/libjxl-rs/tests/data/decoder-geometry/orientation-7.rgba8"),
        ),
        (
            include_bytes!("../codecs/libjxl-rs/tests/data/decoder-geometry/orientation-8.jxl"),
            include_bytes!("../codecs/libjxl-rs/tests/data/decoder-geometry/orientation-8.rgba8"),
        ),
    ];

    fn read(source: &mut dyn DecodeSource, region: Rect) -> Vec<f32> {
        let mut samples = Vec::new();
        let mut next = region.y;
        let report = source
            .read_region(region, &MemoryBudget::new(1 << 20), &mut |y, row| {
                assert_eq!(y, next);
                next += 1;
                let DecodedRow::F32(row) = row else {
                    panic!("JPEG XL rows are float")
                };
                assert_eq!(row.len(), region.width as usize * C);
                samples.extend_from_slice(row);
                Ok(())
            })
            .unwrap();
        assert_eq!(next, region.bottom());
        assert_eq!(report.engine_buffer_bytes, 0, "decoder-side orientation");
        samples
    }

    /// Returns the largest 8-bit difference to libjxl's captures.
    pub(super) fn check(make: &dyn Fn(&'static [u8]) -> Box<dyn DecodeSource>) -> u8 {
        let stored = read(&mut *make(FILES[0].0), Rect::new(0, 0, 13, 11).unwrap());
        let ids = stored_grid(13, 11);
        let mut worst = 0;
        for (index, &(file, capture)) in FILES.iter().enumerate() {
            let value = u16::try_from(index + 1).unwrap();
            let mut source = make(file);
            assert!(source.orientation().is_identity(), "orientation {value}");
            // The files carry no alpha channel; libjxl captured opaque RGBA.
            assert_eq!(source.info().layout, ChannelLayout::Rgb);
            assert_eq!(source.info().alpha, AlphaMode::Opaque);
            let expected = exif_reference(value, &ids);
            let (width, height) = (expected[0].len(), expected.len());
            let size = source.info().size;
            assert_eq!((size.width as usize, size.height as usize), (width, height));
            let full = read(
                &mut *source,
                Rect::new(0, 0, size.width, size.height).unwrap(),
            );
            for (y, row) in expected.iter().enumerate() {
                for (x, &id) in row.iter().enumerate() {
                    let at = (y * width + x) * C;
                    let from = (usize::from(id) - 1) * C;
                    assert_eq!(
                        full[at..at + C],
                        stored[from..from + C],
                        "orientation {value}: pixel ({x}, {y})"
                    );
                    // libjxl's capture: 16 padding bytes after each row.
                    let captured = &capture[y * (width * 4 + 16) + x * 4..][..4];
                    assert_eq!(captured[3], 255, "opaque capture");
                    for (&got, &want) in full[at..at + C].iter().zip(captured) {
                        let got = (got * 255.0).round().clamp(0.0, 255.0) as u8;
                        worst = worst.max(got.abs_diff(want));
                    }
                }
            }
            for crop in [
                Rect::new(3, 2, 5, 7).unwrap(),
                Rect::new(size.width - 6, size.height - 9, 6, 9).unwrap(),
                Rect::new(1, size.height - 1, size.width - 2, 1).unwrap(),
            ] {
                let got = read(&mut *source, crop);
                for (row, y) in got.chunks(crop.width as usize * C).zip(crop.y..) {
                    let at = (y as usize * width + crop.x as usize) * C;
                    assert_eq!(
                        row,
                        &full[at..at + crop.width as usize * C],
                        "orientation {value}: crop {crop:?}"
                    );
                }
            }
        }
        worst
    }
}

#[cfg(feature = "jpeg-xl-read")]
#[test]
fn lossy_jpeg_xl_orientations_and_crops_through_libjxl_rs() {
    use crate::codecs::jxl::JxlSource;
    let worst = lossy_jpeg_xl::check(&|bytes| Box::new(JxlSource::new(bytes).unwrap()));
    assert_eq!(worst, 0, "libjxl-rs versus libjxl capture");
}

#[cfg(all(feature = "jpeg-xl-read", feature = "jpeg-xl-write"))]
fn rewrite_jxl_orientation(codestream: &[u8], orientation: u8) -> Vec<u8> {
    assert_eq!(&codestream[..2], b"\xff\x0a");
    let mut pos = 16_usize;
    let read = |pos: &mut usize, n: usize| -> u32 {
        let mut v = 0_u32;
        for i in 0..n {
            let b = codestream[(*pos + i) / 8];
            v |= u32::from((b >> ((*pos + i) % 8)) & 1) << i;
        }
        *pos += n;
        v
    };
    let skip_size = |pos: &mut usize| {
        let extra = [9, 13, 18, 30][read(pos, 2) as usize];
        read(pos, extra);
    };
    let div8 = read(&mut pos, 1) != 0;
    if div8 {
        read(&mut pos, 5);
    } else {
        skip_size(&mut pos);
    }
    let ratio = read(&mut pos, 3);
    if ratio == 0 {
        if div8 {
            read(&mut pos, 5);
        } else {
            skip_size(&mut pos);
        }
    }
    let meta_start = pos;
    assert_eq!(read(&mut pos, 1), 1);
    let aligned_end = pos.div_ceil(8);

    let mut bits = Vec::with_capacity(meta_start + 32);
    for i in 0..meta_start {
        bits.push((codestream[i / 8] >> (i % 8)) & 1);
    }
    let mut push = |n: usize, val: u32| {
        for i in 0..n {
            bits.push(((val >> i) & 1) as u8);
        }
    };
    push(1, 0); // all_default = false
    push(1, 1); // extra_fields = true
    push(3, u32::from(orientation - 1));
    push(1, 0); // have_intrinsic_size
    push(1, 0); // have_preview
    push(1, 0); // have_animation
    push(1, 0); // float_sample
    push(2, 0); // bits_per_sample = 8
    push(1, 1); // modular_16bit_buffers = true
    push(2, 0); // num_extra_channels = 0
    push(1, 1); // xyb_encoded = true
    push(1, 1); // colour_encoding.all_default = true
    push(1, 1); // tone_mapping.all_default = true
    push(2, 0); // extensions = 0
    push(1, 1); // default_m = true
    while bits.len() % 8 != 0 {
        bits.push(0);
    }
    let mut out = Vec::with_capacity(bits.len() / 8 + codestream.len() - aligned_end);
    for chunk in bits.as_chunks::<8>().0 {
        let mut byte = 0_u8;
        for (i, &bit) in chunk.iter().enumerate() {
            byte |= bit << i;
        }
        out.push(byte);
    }
    out.extend_from_slice(&codestream[aligned_end..]);
    out
}

#[cfg(all(feature = "jpeg-xl-read", feature = "jpeg-xl-write"))]
fn decode_jxl_rgb_f32(bytes: &[u8], region: Rect, threads: usize) -> Vec<f32> {
    use crate::codecs::jxl::JxlSource;

    let mut source = JxlSource::new(bytes).unwrap();
    source.set_decode_threads(threads);
    let mut out = Vec::with_capacity(region.width as usize * region.height as usize * 3);
    let mut next = region.y;
    let report = source
        .read_region(region, &MemoryBudget::new(32 << 20), &mut |y, row| {
            assert_eq!(y, next);
            next += 1;
            let DecodedRow::F32(samples) = row else {
                panic!("expected F32 rows");
            };
            out.extend_from_slice(samples);
            Ok(())
        })
        .unwrap();
    assert_eq!(next, region.bottom());
    assert_eq!(report.engine_buffer_bytes, 0);
    out
}

#[cfg(all(feature = "jpeg-xl-read", feature = "jpeg-xl-write"))]
fn assert_oriented_permutation(
    value: u8,
    base_size: (usize, usize),
    display_size: (usize, usize),
    base_pixels: &[f32],
    full: &[f32],
) {
    let (sw, sh) = base_size;
    let (dw, dh) = display_size;
    for dy in 0..dh {
        for dx in 0..dw {
            let (sx, sy) = match value {
                1 => (dx, dy),
                2 => (sw - 1 - dx, dy),
                3 => (sw - 1 - dx, sh - 1 - dy),
                4 => (dx, sh - 1 - dy),
                5 => (dy, dx),
                6 => (dy, sh - 1 - dx),
                7 => (sw - 1 - dy, sh - 1 - dx),
                8 => (sw - 1 - dy, dx),
                _ => unreachable!(),
            };
            let dst = (dy * dw + dx) * 3;
            let src = (sy * sw + sx) * 3;
            assert_eq!(
                [
                    full[dst].to_bits(),
                    full[dst + 1].to_bits(),
                    full[dst + 2].to_bits()
                ],
                [
                    base_pixels[src].to_bits(),
                    base_pixels[src + 1].to_bits(),
                    base_pixels[src + 2].to_bits()
                ],
                "orientation {value} pixel ({dx}, {dy}) <- ({sx}, {sy})"
            );
        }
    }
}

/// Issue #211: multi-group lossy `VarDCT` JPEG XL (304×272 = 2×2 = 4 groups of
/// 256×256, crossing both horizontal and vertical group boundaries) written by
/// Ferrisma's workspace encoder with every codestream orientation `1..=8`
/// rewritten in `ImageMetadata`. Verifies bit-identical EXIF permutations
/// across all 8 orientations, exact cross-group crop slices on 1 and 4 decode
/// threads, and independent `jxl-oxide` validation. (Streaming 9-group
/// 600×540 `decoder_work` and `FullFrameFallback` behavior is pinned in
/// `tests/decoder_work.rs`.)
#[cfg(all(feature = "jpeg-xl-read", feature = "jpeg-xl-write"))]
#[test]
fn multigroup_lossy_jpeg_xl_orientations_and_cross_group_crops() {
    use crate::codecs::jxl::JxlSource;
    use crate::jxl_sink::JxlSink;
    use crate::pipeline::{
        JpegXlLossy, JpegXlOptions, OutputGeometry, OutputSettings, Threads, TransformOptions,
    };

    let (w, h) = (304_u32, 272_u32);
    let mut rgba = vec![0_u8; w as usize * h as usize * 4];
    for y in 0..h as usize {
        for x in 0..w as usize {
            let at = (y * w as usize + x) * 4;
            rgba[at] = ((x * 255) / w as usize) as u8;
            rgba[at + 1] = ((y * 255) / h as usize) as u8;
            rgba[at + 2] = (((x / 32) * 23 + (y / 32) * 41) % 256) as u8;
            rgba[at + 3] = 255;
        }
    }
    let opts = TransformOptions::new(OutputGeometry::Exact {
        width: w,
        height: h,
    })
    .with_output(OutputSettings::JpegXl(JpegXlOptions::Lossy(
        JpegXlLossy::default().with_distance(1.5),
    )))
    .with_encoder_threads(Threads::ONE);
    let budget = MemoryBudget::new(64 << 20);
    let mut sink = JxlSink::new(Size::new(w, h).unwrap(), &opts, &budget).unwrap();
    for (y, row) in rgba.chunks_exact(w as usize * 4).enumerate() {
        sink.write_row(y as u32, row).unwrap();
    }
    let base_jxl = sink.finish().unwrap().bytes;
    let base_pixels = decode_jxl_rgb_f32(&base_jxl, Rect::new(0, 0, w, h).unwrap(), 1);

    for value in 1..=8_u8 {
        let oriented = rewrite_jxl_orientation(&base_jxl, value);
        let source = JxlSource::new(&oriented).unwrap();
        assert!(source.orientation().is_identity(), "orientation {value}");
        let orientation = Orientation::from_exif(u16::from(value)).unwrap();
        let expected_size = orientation.display_size(Size::new(w, h).unwrap()).unwrap();
        assert_eq!(source.info().size, expected_size, "orientation {value}");

        let full = decode_jxl_rgb_f32(
            &oriented,
            Rect::new(0, 0, expected_size.width, expected_size.height).unwrap(),
            1,
        );
        // Verify exact geometric permutation against orientation-1 decode on
        // every pixel across all 4 (256x256) groups.
        let (dw, dh) = (expected_size.width as usize, expected_size.height as usize);
        assert_oriented_permutation(
            value,
            (w as usize, h as usize),
            (dw, dh),
            &base_pixels,
            &full,
        );

        // Cross-group crop (crossing x=256 and y=256 boundaries) on 1 and 4
        // decode threads must match slicing `full` bit-for-bit.
        let crop = Rect::new(180, 180, 92, 92).unwrap();
        let thread_counts: &[usize] = if matches!(value, 3 | 6) {
            &[1, 4]
        } else {
            &[1]
        };
        for &threads in thread_counts {
            let got = decode_jxl_rgb_f32(&oriented, crop, threads);
            for (row, y) in got.chunks_exact(crop.width as usize * 3).zip(crop.y..) {
                let start = (y as usize * dw + crop.x as usize) * 3;
                let want = &full[start..start + crop.width as usize * 3];
                assert_eq!(
                    row.iter().map(|v| v.to_bits()).collect::<Vec<_>>(),
                    want.iter().map(|v| v.to_bits()).collect::<Vec<_>>(),
                    "orientation {value} threads {threads} row {y}"
                );
            }
        }

        // Independently validate transposing orientation 6 with jxl-oxide.
        if value == 6 {
            let oxide = jxl_oxide::JxlImage::builder()
                .read(oriented.as_slice())
                .unwrap();
            assert_eq!(
                (oxide.width(), oxide.height()),
                (expected_size.width, expected_size.height)
            );
            let render = oxide.render_frame(0).unwrap();
            let mut stream = render.stream();
            let mut oxide_u8 = vec![0_u8; full.len()];
            stream.write_to_buffer(&mut oxide_u8);
            let worst = full
                .iter()
                .map(|&v| (v * 255.0).round().clamp(0.0, 255.0) as u8)
                .zip(&oxide_u8)
                .map(|(a, b)| a.abs_diff(*b))
                .max()
                .unwrap();
            assert!(worst <= 2, "jxl-oxide orientation 6 max diff {worst}");
        }
    }
}

#[test]
fn partial_gather_worker_start_failure_releases_buffers_and_returns_error() {
    let orientation = Orientation::from_exif(6).unwrap();
    for successful in [0, 1, 3] {
        let _failure = crate::thread_spawn::fail_after(successful);
        let mut source =
            OrientedSource::new(Box::new(GridSource::new(tall_grid(), orientation, false)))
                .unwrap()
                .with_threads(4);
        let budget = MemoryBudget::new(1 << 20);
        let mut rows = 0;
        let result = source.read_region(Rect::new(0, 0, 90, 70).unwrap(), &budget, &mut |_, _| {
            rows += 1;
            Ok(())
        });
        assert!(matches!(result, Err(Error::ThreadSpawnFailed)));
        assert_eq!(rows, 0);
        assert_eq!(budget.snapshot().live, 0);
    }
}

/// Issue #68: EXIF orientation 2 (`flip_x` only) streams row by row in a
/// single-row budget, cancels cleanly mid-stream, and mirrors crop x-offsets.
#[test]
fn orientation_2_streams_in_one_row_budget_and_cancels_cleanly() {
    let stored = tall_grid();
    let expected = exif_reference(2, &stored);
    let orientation = Orientation::from_exif(2).unwrap();
    let crop = Rect::new(7, 11, 31, 45).unwrap();
    let row_bytes = crop.width as usize * 3;
    let exact_budget = MemoryBudget::new(row_bytes);
    let mut source = OrientedSource::new(Box::new(GridSource::new(
        stored.clone(),
        orientation,
        false,
    )))
    .unwrap()
    .with_threads(8);
    let got = read(&mut source, crop, &exact_budget);
    let want: Grid = expected[crop.y as usize..crop.bottom() as usize]
        .iter()
        .map(|row| row[crop.x as usize..crop.right() as usize].to_vec())
        .collect();
    assert_eq!(got, want);
    assert_eq!(exact_budget.snapshot().peak, row_bytes);
    assert_eq!(exact_budget.snapshot().live, 0);

    // Cancelling mid-stream stops immediately and releases the single row buffer.
    let mut seen = 0_u32;
    let err = source.read_region(crop, &exact_budget, &mut |y, _| {
        assert_eq!(y, crop.y + seen);
        if seen == 5 {
            return Err(Error::Cancelled);
        }
        seen += 1;
        Ok(())
    });
    assert_eq!(err.err(), Some(Error::Cancelled));
    assert_eq!(seen, 5);
    assert_eq!(exact_budget.snapshot().live, 0);
}

/// Issue #68: orientations 3 and 4 use fast whole-row copy/reverse on one
/// thread even when `threads > 1`, keeping peak memory at `frame + 1 row`.
#[test]
fn orientations_3_and_4_match_reference_and_avoid_parallel_gather_blocks() {
    let stored: Grid = (0..97_u32)
        .map(|y| {
            (0..103_u32)
                .map(|x| ((x * 29 + y * 13) ^ (x >> 1)) as u8)
                .collect()
        })
        .collect();
    for (layout, alpha) in LAYOUTS {
        let channels = usize::from(layout.channels());
        for float in [false, true] {
            let sample_bytes = if float { 4 } else { 1 };
            for value in [3_u16, 4] {
                let orientation = Orientation::from_exif(value).unwrap();
                let expected = exif_reference(value, &stored);
                let source = ChannelSource {
                    info: DecoderInfo {
                        depth: 8,
                        size: Size::new(103, 97).unwrap(),
                        layout,
                        sample: if float {
                            SampleType::F32
                        } else {
                            SampleType::U8
                        },
                        access: DecodeAccess::CodecRegionRequest,
                        alpha,
                        rendered_icc: None,
                        rendered_cicp: Some([1, 13, 0, 1]),
                    },
                    grid: stored.clone(),
                    orientation,
                };
                let mut oriented = OrientedSource::new(Box::new(source))
                    .unwrap()
                    .with_threads(8);
                let full = Rect::new(0, 0, 103, 97).unwrap();
                let budget = MemoryBudget::new(1 << 22);
                let mut next = 0_u32;
                let report = oriented
                    .read_region(full, &budget, &mut |y, row| {
                        assert_eq!(y, next);
                        next += 1;
                        let samples: Vec<u8> = match row {
                            DecodedRow::U8(s) => s.to_vec(),
                            DecodedRow::F32(s) => s.iter().map(|&v| v as u8).collect(),
                        };
                        let want: Vec<u8> = expected[y as usize]
                            .iter()
                            .flat_map(|&id| pixel(id, channels))
                            .collect();
                        assert_eq!(samples, want);
                        Ok(())
                    })
                    .unwrap();
                let frame = 103 * 97 * channels * sample_bytes;
                let row = 103 * channels * sample_bytes;
                assert_eq!(report.engine_buffer_bytes, frame);
                assert_eq!(report.engine_copied_bytes, 2 * frame as u64);
                assert_eq!(budget.snapshot().peak, frame + row);
                assert_eq!(budget.snapshot().live, 0);
            }
        }
    }
}

/// Issue #68 / ADR-0019: frame-backed sources (`streams_rows() == false`) keep
/// the region-buffered path for EXIF orientation 2 so the decoder releases its
/// decoded frame before downstream sink/resize allocations run.
#[test]
fn orientation_2_buffers_frame_backed_sources_instead_of_streaming() {
    struct FrameBackedSource {
        inner: GridSource,
        frame_bytes: usize,
    }
    impl DecodeSource for FrameBackedSource {
        fn info(&self) -> &DecoderInfo {
            self.inner.info()
        }
        fn orientation(&self) -> Orientation {
            self.inner.orientation()
        }
        fn read_region(
            &mut self,
            region: Rect,
            budget: &MemoryBudget,
            sink: &mut dyn FnMut(u32, DecodedRow<'_>) -> Result<(), Error>,
        ) -> Result<DecodeReport, Error> {
            let _frame = budget.allocate(self.frame_bytes)?;
            self.inner.read_region(region, budget, sink)
        }
    }

    let stored = tall_grid();
    let expected = exif_reference(2, &stored);
    let orientation = Orientation::from_exif(2).unwrap();
    let crop = Rect::new(5, 8, 20, 30).unwrap();
    let region_bytes = crop.width as usize * crop.height as usize * 3;
    let row_bytes = crop.width as usize * 3;
    let frame_bytes = 64 * 1024;
    let sink_bytes = 64 * 1024;
    // Budget fits `frame_bytes + region_bytes` and `region_bytes + row_bytes +
    // sink_bytes`, but NOT `frame_bytes + sink_bytes` simultaneously.
    let budget = MemoryBudget::new(frame_bytes + region_bytes + row_bytes);
    let mut source = OrientedSource::new(Box::new(FrameBackedSource {
        inner: GridSource::new(stored, orientation, false),
        frame_bytes,
    }))
    .unwrap();
    let mut rows = Vec::new();
    let report = source
        .read_region(crop, &budget, &mut |_, row| {
            let _downstream = budget.allocate(sink_bytes)?;
            let DecodedRow::U8(samples) = row else {
                panic!("expected u8");
            };
            rows.push(samples.chunks(3).map(|px| px[0]).collect::<Vec<u8>>());
            Ok(())
        })
        .unwrap();
    let want: Grid = expected[crop.y as usize..crop.bottom() as usize]
        .iter()
        .map(|row| row[crop.x as usize..crop.right() as usize].to_vec())
        .collect();
    assert_eq!(rows, want);
    assert_eq!(report.engine_buffer_bytes, region_bytes);
    assert_eq!(report.engine_copied_bytes, 2 * region_bytes as u64);
    assert_eq!(budget.snapshot().live, 0);
}

/// Regression for PR #297 review: a lossy WebP with EXIF orientation 2 holds
/// a decoded frame buffer inside `MemoryBudget` while emitting rows. Keeping
/// orientation 2 buffered for non-streaming sources releases that decoded
/// frame before `WorkingPrecision::F64Reference` resize buffers allocate,
/// fitting a 10 MiB budget for an `8×256` crop -> `1000×1`.
#[cfg(all(feature = "webp-read", feature = "webp-write"))]
#[test]
fn lossy_webp_orientation_2_crop_fits_tight_budget_without_overlapping_resize() {
    use crate::pipeline::{
        Crop, ImageFormat, InputProfilePolicy, OutputGeometry, OutputSettings, ResizeFilter,
        TransformOptions, WebpOptions, WorkingPrecision, transcode,
    };
    use crate::test_support::containers::{riff_chunk as chunk, tiff_orientation};
    use webp::api::encode::{PixelLayout, PixelRows, encode_lossy};

    let width = 1024_u32;
    let height = 512_u32;
    let mut rgb = vec![0_u8; width as usize * height as usize * 3];
    for y in 0..height as usize {
        for x in 0..width as usize {
            let at = (y * width as usize + x) * 3;
            rgb[at] = ((x * 3 + y) % 256) as u8;
            rgb[at + 1] = ((x + y * 5) % 256) as u8;
            rgb[at + 2] = ((x ^ y) % 256) as u8;
        }
    }
    let rows = PixelRows {
        layout: PixelLayout::Rgb,
        data: &rgb,
        width,
        height,
        stride: width as usize * 3,
    };
    let plain = encode_lossy(rows, 75.0).unwrap();
    let w1 = (width - 1).to_le_bytes();
    let h1 = (height - 1).to_le_bytes();
    let mut body = chunk(
        *b"VP8X",
        &[0x08, 0, 0, 0, w1[0], w1[1], w1[2], h1[0], h1[1], h1[2]],
    );
    body.extend_from_slice(&plain[12..]);
    body.extend(chunk(*b"EXIF", &tiff_orientation(2)));
    let mut webp = b"RIFF".to_vec();
    webp.extend_from_slice(&u32::try_from(body.len() + 4).unwrap().to_le_bytes());
    webp.extend_from_slice(b"WEBP");
    webp.extend(body);

    let make_opts = |budget: usize| {
        TransformOptions::new(OutputGeometry::Exact {
            width: 1000,
            height: 1,
        })
        .with_crop(Some(Crop::new(0, 0, 8, 256)))
        .with_filter(ResizeFilter::Area)
        .with_output(OutputSettings::WebP(WebpOptions::default()))
        .with_profile_policy(InputProfilePolicy::AssumeSrgbIfMissing)
        .with_precision(WorkingPrecision::F64Reference)
        .with_max_managed_bytes(budget)
    };
    let tight = transcode(&webp, ImageFormat::WebP, &make_opts(10 << 20)).unwrap();
    let generous = transcode(&webp, ImageFormat::WebP, &make_opts(64 << 20)).unwrap();
    assert_eq!(tight.report.orientation_buffer_bytes, 8 * 256 * 3);
    assert!(tight.report.peak_managed_bytes <= 10 << 20);
    assert_eq!(tight.bytes, generous.bytes);
}

/// Regression for PR #297 Round-7 review (Finding #2): for a tiny `1×1` crop
/// of an EXIF-2 JPEG (`stored.width * stored.height <= source.info().size.width`),
/// `OrientedSource` buffers the 3-byte crop rather than streaming so the JPEG
/// decoder releases its iMCU scanline buffer before downstream `F64Reference`
/// resize buffers allocate.
#[cfg(all(feature = "jpeg-read", feature = "webp-write"))]
#[test]
fn exif_orientation_2_tiny_crop_buffers_to_release_jpeg_scanline() {
    use crate::codecs::jpeg::JpegSource;
    use crate::pipeline::{
        Crop, ImageFormat, InputProfilePolicy, OutputGeometry, OutputSettings, Threads,
        TransformOptions, WebpLossy, WebpOptions, WorkingPrecision, transcode,
    };

    let paris = include_bytes!("../tests/fixtures/decoder-work/paris-420.jpg");
    // Minimal 36-byte EXIF APP1 segment setting Orientation = 2 (little-endian).
    let exif_app1: [u8; 36] = [
        0xff, 0xe1, 0x00, 0x22, b'E', b'x', b'i', b'f', 0x00, 0x00, b'I', b'I', 0x2a, 0x00, 0x08,
        0x00, 0x00, 0x00, 0x01, 0x00, 0x12, 0x01, 0x03, 0x00, 0x01, 0x00, 0x00, 0x00, 0x02, 0x00,
        0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    ];
    let mut exif2_jpeg = Vec::with_capacity(paris.len() + exif_app1.len());
    exif2_jpeg.extend_from_slice(&paris[..2]);
    exif2_jpeg.extend_from_slice(&exif_app1);
    exif2_jpeg.extend_from_slice(&paris[2..]);

    // Verify `OrientedSource` buffers the 1×1 crop (3 bytes) and releases the
    // JPEG scanline before invoking `sink`.
    let jpeg = JpegSource::new(&exif2_jpeg).unwrap();
    assert_eq!(jpeg.orientation(), Orientation::from_exif(2).unwrap());
    let mut oriented = OrientedSource::new(Box::new(jpeg)).unwrap();
    let probe_budget = MemoryBudget::new(64 * 1024);
    let report = oriented
        .read_region(
            Rect::new(0, 0, 1, 1).unwrap(),
            &probe_budget,
            &mut |_, _| Ok(()),
        )
        .unwrap();
    assert_eq!(report.engine_buffer_bytes, 3);
    assert_eq!(report.engine_copied_bytes, 6);
    let buffered_scanline_peak = probe_budget.snapshot().peak;

    // A downstream sink allocation that fits after the scanline is released
    // (but would overflow if the scanline stayed live) must succeed.
    let sink_bytes = buffered_scanline_peak / 2;
    let tight_budget = MemoryBudget::new(buffered_scanline_peak);
    oriented
        .read_region(
            Rect::new(0, 0, 1, 1).unwrap(),
            &tight_budget,
            &mut |_, _| {
                let _downstream = tight_budget.allocate(sink_bytes)?;
                Ok(())
            },
        )
        .unwrap();
    assert_eq!(tight_budget.snapshot().live, 0);

    // End-to-end F64Reference transcode of the 1×1 crop reports buffered
    // orientation (3 bytes) and succeeds at its exact buffered peak.
    let opts = TransformOptions::new(OutputGeometry::Exact {
        width: 1,
        height: 1,
    })
    .with_crop(Some(Crop::new(0, 0, 1, 1)))
    .with_output(OutputSettings::WebP(WebpOptions::Lossy(
        WebpLossy::default().with_method(0),
    )))
    .with_profile_policy(InputProfilePolicy::AssumeSrgbIfMissing)
    .with_precision(WorkingPrecision::F64Reference)
    .with_transform_threads(Threads::ONE)
    .with_encoder_threads(Threads::ONE);
    let generous = transcode(&exif2_jpeg, ImageFormat::Jpeg, &opts).unwrap();
    assert_eq!(generous.report.orientation_buffer_bytes, 3);
    let tight = transcode(
        &exif2_jpeg,
        ImageFormat::Jpeg,
        &opts.with_max_managed_bytes(generous.report.peak_managed_bytes),
    )
    .unwrap();
    assert_eq!(tight.bytes, generous.bytes);
}

#[test]
fn gather_worker_panic_returns_internal_without_deadlocking() {
    use std::sync::{Arc, mpsc};
    use std::thread;
    use std::time::Duration;

    use crate::pipeline::{ProcessingError, ProcessingErrorKind, contain_panic};

    let (tx, rx) = mpsc::channel();
    let handle = thread::spawn(move || {
        let orientation = Orientation::from_exif(6).unwrap();
        let mut source =
            OrientedSource::new(Box::new(GridSource::new(tall_grid(), orientation, false)))
                .unwrap()
                .with_threads(4)
                .with_gather_block_hook(Arc::new(|block| {
                    assert!(block != 2, "injected gather worker panic on block {block}");
                }));
        let budget = MemoryBudget::new(4 << 20);
        let result = contain_panic(|| {
            source
                .read_region(
                    Rect::new(0, 0, 90, 70).unwrap(),
                    &budget,
                    &mut |_, _| Ok(()),
                )
                .map_err(|err| {
                    ProcessingError::new(ProcessingErrorKind::MalformedInput, err.to_string())
                })
        });
        let _ = tx.send((result, budget.snapshot().live));
    });
    let (result, live_after) = rx
        .recv_timeout(Duration::from_secs(2))
        .expect("gather worker panic deadlocked instead of returning promptly");
    handle.join().expect("test runner thread panicked");

    let err = result.expect_err("gather worker panic must surface as Internal");
    assert_eq!(err.kind(), ProcessingErrorKind::Internal, "{err}");
    let msg = err.to_string();
    assert!(msg.contains("a panic was caught"), "{msg}");
    assert!(
        msg.contains("injected gather worker panic on block 2"),
        "original panic message must be preserved: {msg}"
    );
    assert_eq!(live_after, 0, "no managed memory reservation may leak");
}

#[test]
fn gather_worker_panic_across_transposing_orientations_and_concurrent_panics() {
    use std::sync::{Arc, mpsc};
    use std::thread;
    use std::time::Duration;

    use crate::pipeline::{ProcessingError, ProcessingErrorKind, contain_panic};

    // Exercise all transposing EXIF orientations (5–8), panic on block 0 while
    // `emit_blocks` may still be submitting the initial window, concurrent
    // panics across all workers, and an opaque non-string panic payload.
    for (exif, panic_all, opaque) in [
        (5_u16, false, false),
        (6, false, false),
        (7, false, false),
        (8, false, false),
        (6, true, false),
        (8, false, true),
    ] {
        let (tx, rx) = mpsc::channel();
        let handle = thread::spawn(move || {
            let orientation = Orientation::from_exif(exif).unwrap();
            let mut source =
                OrientedSource::new(Box::new(GridSource::new(tall_grid(), orientation, false)))
                    .unwrap()
                    .with_threads(4)
                    .with_gather_block_hook(Arc::new(move |block| {
                        if panic_all || block == 0 {
                            if opaque {
                                std::panic::panic_any(99_u32);
                            }
                            panic!("injected gather panic exif={exif} block={block}");
                        }
                    }));
            let budget = MemoryBudget::new(4 << 20);
            let result = contain_panic(|| {
                source
                    .read_region(
                        Rect::new(0, 0, 90, 70).unwrap(),
                        &budget,
                        &mut |_, _| Ok(()),
                    )
                    .map_err(|err| {
                        ProcessingError::new(ProcessingErrorKind::MalformedInput, err.to_string())
                    })
            });
            let _ = tx.send((result, budget.snapshot().live));
        });
        let (result, live_after) = rx
            .recv_timeout(Duration::from_secs(2))
            .unwrap_or_else(|_| panic!("exif={exif} panic_all={panic_all} opaque={opaque} hung"));
        handle.join().expect("test runner thread panicked");

        let err = result.expect_err("gather worker panic must surface as Internal");
        assert_eq!(err.kind(), ProcessingErrorKind::Internal, "{err}");
        let msg = err.to_string();
        assert!(msg.contains("a panic was caught"), "{msg}");
        if !opaque {
            assert!(
                msg.contains(&format!("injected gather panic exif={exif}")),
                "original panic message must be preserved: {msg}"
            );
        }
        assert_eq!(live_after, 0, "no managed memory reservation may leak");
    }
}

#[test]
fn gather_sink_panic_wakes_workers_and_releases_memory() {
    use std::sync::mpsc;
    use std::thread;
    use std::time::Duration;

    use crate::pipeline::{ProcessingError, ProcessingErrorKind, contain_panic};

    let (tx, rx) = mpsc::channel();
    let handle = thread::spawn(move || {
        let orientation = Orientation::from_exif(6).unwrap();
        let mut source =
            OrientedSource::new(Box::new(GridSource::new(tall_grid(), orientation, false)))
                .unwrap()
                .with_threads(4);
        let budget = MemoryBudget::new(4 << 20);
        let result = contain_panic(|| {
            source
                .read_region(Rect::new(0, 0, 90, 70).unwrap(), &budget, &mut |y, _| {
                    assert!(y != 5, "sink panicked mid-gather");
                    Ok(())
                })
                .map_err(|err| {
                    ProcessingError::new(ProcessingErrorKind::MalformedInput, err.to_string())
                })
        });
        let _ = tx.send((result, budget.snapshot().live));
    });
    let (result, live_after) = rx
        .recv_timeout(Duration::from_secs(2))
        .expect("sink panic during parallel gather deadlocked");
    handle.join().expect("test runner thread panicked");

    let err = result.expect_err("sink panic must surface as Internal");
    assert_eq!(err.kind(), ProcessingErrorKind::Internal, "{err}");
    assert!(
        err.to_string().contains("sink panicked mid-gather"),
        "{err}"
    );
    assert_eq!(live_after, 0, "no managed memory reservation may leak");
}

#[test]
fn d4_composition_matches_sequential_application_for_all_64_pairs() {
    let stored = stored_grid(5, 3);
    let stored_size = Size::new(5, 3).unwrap();
    let budget = MemoryBudget::new(1 << 16);

    for a_code in 1..=8_u16 {
        let a = Orientation::from_exif(a_code).unwrap();
        let after_a = exif_reference(a_code, &stored);
        // Identity and inverse axioms.
        assert_eq!(
            a.compose(Orientation::IDENTITY),
            a,
            "right identity {a_code}"
        );
        assert_eq!(
            Orientation::IDENTITY.compose(a),
            a,
            "left identity {a_code}"
        );
        assert_eq!(
            a.compose(a.inverse()),
            Orientation::IDENTITY,
            "right inverse {a_code}"
        );
        assert_eq!(
            a.inverse().compose(a),
            Orientation::IDENTITY,
            "left inverse {a_code}"
        );

        for b_code in 1..=8_u16 {
            let b = Orientation::from_exif(b_code).unwrap();
            let composed = a.compose(b);
            let expected = exif_reference(b_code, &after_a);

            // Pixel-by-pixel equivalence through `OrientedSource::new_with_orientation`.
            let mut source = OrientedSource::new_with_orientation(
                Box::new(GridSource::new(
                    stored.clone(),
                    Orientation::IDENTITY,
                    false,
                )),
                composed,
            )
            .unwrap();
            let display_size = source.info().size;
            assert_eq!(
                display_size,
                composed.display_size(stored_size).unwrap(),
                "a={a_code}, b={b_code}"
            );
            assert_eq!(display_size.width as usize, expected[0].len());
            assert_eq!(display_size.height as usize, expected.len());
            let actual = read(
                &mut source,
                Rect::new(0, 0, display_size.width, display_size.height).unwrap(),
                &budget,
            );
            assert_eq!(
                actual, expected,
                "D4 composition mismatch for EXIF {a_code} followed by EXIF {b_code}"
            );

            // Verify `display_normalized_region` also satisfies group homomorphism:
            // (a.compose(b))(r) == b(a(r)).
            let (ax, ay, aw, ah) = a.display_normalized_region(0.1, 0.2, 0.3, 0.25);
            let (bx, by, bw, bh) = b.display_normalized_region(ax, ay, aw, ah);
            let (cx, cy, cw, ch) = composed.display_normalized_region(0.1, 0.2, 0.3, 0.25);
            assert!(
                (bx - cx).abs() < 1e-5
                    && (by - cy).abs() < 1e-5
                    && (bw - cw).abs() < 1e-5
                    && (bh - ch).abs() < 1e-5,
                "display_normalized_region mismatch for a={a_code}, b={b_code}: seq=({bx},{by},{bw},{bh}) vs fused=({cx},{cy},{cw},{ch})"
            );

            // Verify associativity across a third element `c`.
            for c_code in 1..=8_u16 {
                let c = Orientation::from_exif(c_code).unwrap();
                assert_eq!(
                    a.compose(b).compose(c),
                    a.compose(b.compose(c)),
                    "associativity failed for ({a_code}, {b_code}, {c_code})"
                );
            }
        }
    }
    assert_eq!(budget.snapshot().live, 0);
}

#[test]
fn user_transform_composition_order_and_cancellations() {
    use super::Rotation;

    let stored = stored_grid(4, 3);
    let budget = MemoryBudget::new(1 << 16);

    // Canonical order: rotation (CW) -> flip (vertical) -> flop (horizontal).
    for rotation in [
        Rotation::None,
        Rotation::Deg90,
        Rotation::Deg180,
        Rotation::Deg270,
    ] {
        for vertical_flip in [false, true] {
            for horizontal_flop in [false, true] {
                let mut expected = match rotation {
                    Rotation::None => stored.clone(),
                    Rotation::Deg90 => rotate_cw(&stored),
                    Rotation::Deg180 => flip_v(&flip_h(&stored)),
                    Rotation::Deg270 => rotate_ccw(&stored),
                };
                if vertical_flip {
                    expected = flip_v(&expected);
                }
                if horizontal_flop {
                    expected = flip_h(&expected);
                }
                let orient =
                    Orientation::from_user_transform(rotation, vertical_flip, horizontal_flop);
                let mut source = OrientedSource::new_with_orientation(
                    Box::new(GridSource::new(
                        stored.clone(),
                        Orientation::IDENTITY,
                        false,
                    )),
                    orient,
                )
                .unwrap();
                let size = source.info().size;
                let got = read(
                    &mut source,
                    Rect::new(0, 0, size.width, size.height).unwrap(),
                    &budget,
                );
                assert_eq!(
                    got, expected,
                    "user transform mismatch for rot={rotation:?}, flip={vertical_flip}, flop={horizontal_flop}"
                );
            }
        }
    }

    // Key algebraic identities.
    assert_eq!(
        Orientation::from_user_transform(Rotation::None, true, true),
        Orientation::from_rotation(Rotation::Deg180)
    );
    assert_eq!(
        Orientation::from_user_transform(Rotation::Deg180, true, true),
        Orientation::IDENTITY
    );
    // Flip and flop commute.
    assert_eq!(
        Orientation::FLIP_VERTICAL.compose(Orientation::FLOP_HORIZONTAL),
        Orientation::FLOP_HORIZONTAL.compose(Orientation::FLIP_VERTICAL)
    );
    // EXIF 6 (90 CW) + user Deg270 cancels to identity; EXIF 8 + Deg90 cancels to identity.
    assert_eq!(
        Orientation::from_exif(6)
            .unwrap()
            .compose(Orientation::from_rotation(Rotation::Deg270)),
        Orientation::IDENTITY
    );
    assert_eq!(
        Orientation::from_exif(8)
            .unwrap()
            .compose(Orientation::from_rotation(Rotation::Deg90)),
        Orientation::IDENTITY
    );
    // All 8 D4 elements have distinct canonical names (None for Identity, 7 unique strings).
    let mut names = std::collections::BTreeSet::new();
    for code in 1..=8_u16 {
        let orient = Orientation::from_exif(code).unwrap();
        let name = orient.canonical_transform_name();
        if code == 1 {
            assert_eq!(name, None);
        } else {
            assert!(
                names.insert(name.expect("non-identity transform has canonical name")),
                "duplicate canonical name for EXIF {code}"
            );
        }
    }
    assert_eq!(names.len(), 7);
}

#[test]
fn display_normalized_point_respects_d4_composition_and_preserves_exact_midpoints() {
    // All 64 (a, b) D4 pairs satisfy b(a(p)) == (a.compose(b))(p).
    let samples = [(0.125_f64, 0.375_f64), (0.5_f64, 0.5_f64), (0.75, 0.25)];
    let stored = Size::new(24, 16).unwrap();
    let pixel_samples = [
        (13.0_f64, 4.0_f64),
        (10.0_f64, 8.0_f64),
        (12.0_f64, 8.0_f64),
    ];
    for a_code in 1..=8_u16 {
        let a = Orientation::from_exif(a_code).unwrap();
        let mid_size = a.display_size(stored).unwrap();
        for b_code in 1..=8_u16 {
            let b = Orientation::from_exif(b_code).unwrap();
            let composed = a.compose(b);
            for (sx, sy) in samples {
                let (mid_x, mid_y) = a.display_normalized_point(sx, sy);
                let seq = b.display_normalized_point(mid_x, mid_y);
                let fused = composed.display_normalized_point(sx, sy);
                assert_eq!(
                    seq, fused,
                    "point composition mismatch for EXIF {a_code} then {b_code} at ({sx}, {sy})"
                );
            }
            for (px, py) in pixel_samples {
                let (mid_x, mid_y) = a.display_pixel_point(px, py, stored);
                let seq = b.display_pixel_point(mid_x, mid_y, mid_size);
                let fused = composed.display_pixel_point(px, py, stored);
                assert_eq!(
                    seq, fused,
                    "pixel point composition mismatch for EXIF {a_code} then {b_code} at ({px}, {py})"
                );
            }
        }
    }

    // Exact midpoint preservation under all 8 D4 transforms (no floating-point drift).
    for code in 1..=8_u16 {
        let orient = Orientation::from_exif(code).unwrap();
        assert_eq!(orient.display_normalized_point(0.5, 0.5), (0.5, 0.5));
    }
    // Exact pixel mirror on 24×16 (e.g. rbX=5, rbW=16 -> stored center x=13 -> mirrored x=11).
    assert_eq!(
        Orientation::FLOP_HORIZONTAL.display_pixel_point(13.0, 4.0, stored),
        (11.0, 4.0)
    );
}
