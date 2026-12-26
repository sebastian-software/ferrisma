//! The SIMD conversion against the port's own `avifImageYUVToRGB`, sample for
//! sample: synthetic images over every layout the kernels accept, the
//! committed AVIF corpus, and the images they must leave to the port.

use super::{ColorPlanes, MIN_PIXELS_PER_BAND, Sample, band_rows, convert_with_port};
use crate::codec_identity_tests::corpus;
use crate::{Decoder, ReadError, Samples};
use avif::safe::{
    Channel, Cicp, Image, ImageRef, MatrixCoefficients, PixelFormat, Planes, YuvRange,
};
use std::sync::atomic::{AtomicUsize, Ordering};

/// BT.709, FCC, BT.470BG, BT.601, SMPTE 240M, BT.2020 NCL, unspecified, and
/// chromaticity-derived NCL.
const MATRICES: [u16; 8] = [1, 4, 5, 6, 7, 9, 2, 12];
const FORMATS: [PixelFormat; 3] = [
    PixelFormat::Yuv444,
    PixelFormat::Yuv422,
    PixelFormat::Yuv420,
];

#[derive(Clone, Copy, Debug)]
struct Shape {
    width: u32,
    height: u32,
    depth: u32,
    format: PixelFormat,
    matrix: u16,
    full_range: bool,
    alpha: bool,
}

/// An image with random samples.
fn synthesize(shape: Shape, seed: u64) -> Image {
    let mut state = seed | 1;
    let codes = 1_u64 << shape.depth;
    let mut sample = || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state >> 9) % codes
    };
    let mut image = Image::new(shape.width, shape.height, shape.depth, shape.format).unwrap();
    let planes = if shape.alpha {
        Planes::ALL
    } else {
        Planes::YUV
    };
    image.allocate_planes(planes).unwrap();
    image.set_yuv_range(if shape.full_range {
        YuvRange::Full
    } else {
        YuvRange::Limited
    });
    set_matrix(&mut image, shape.matrix);
    for channel in [Channel::Y, Channel::U, Channel::V, Channel::A] {
        for y in 0..image.plane_height(channel) {
            if let Some(row) = image.plane_row_u8_mut(channel, y) {
                row.fill_with(|| sample().try_into().unwrap());
            } else if let Some(row) = image.plane_row_u16_mut(channel, y) {
                row.fill_with(|| sample().try_into().unwrap());
            }
        }
    }
    image
}

fn set_matrix(image: &mut Image, matrix: u16) {
    image.set_cicp(Cicp {
        matrix_coefficients: MatrixCoefficients(matrix),
        ..Cicp::SRGB
    });
}

/// libavif's converter with the reader's settings, on one thread.
fn port<T: Sample + Default>(image: ImageRef<'_>, samples: Samples) -> Vec<T> {
    let row = image.width() as usize * samples.channels();
    let len = row * image.height() as usize;
    // Allocate one extra pixel of slack so libavif's RGB/alpha loops (which
    // advance channel pointers by `pixelBytes` after writing the final pixel)
    // stay within the allocation instead of stepping past one-past-end.
    let mut pixels = vec![T::default(); len + samples.channels()];
    let row_bytes = u32::try_from(row * size_of::<T>()).unwrap();
    convert_with_port(image, &mut pixels, row_bytes, samples, 1).unwrap();
    pixels.truncate(len);
    pixels
}

/// The kernels' output, or `None` if they leave the image to the port.
fn simd<T: Sample + Default>(
    image: ImageRef<'_>,
    samples: Samples,
    threads: u32,
) -> Option<Vec<T>> {
    let planes = ColorPlanes::<T>::new(image, samples)?;
    let len = image.width() as usize * image.height() as usize * samples.channels();
    let mut pixels = vec![T::default(); len];
    planes
        .convert(&mut pixels, threads)
        .unwrap()
        .then_some(pixels)
}

fn check<T>(shape: Shape, threads: &[u32])
where
    T: Sample + Default + PartialEq,
{
    let seed = u64::from(shape.width) << 32 | u64::from(shape.height) << 8;
    let image = synthesize(shape, seed | u64::from(shape.matrix));
    let samples: &[Samples] = if shape.alpha {
        &[Samples::Rgba]
    } else {
        &[Samples::Rgb, Samples::Rgba]
    };
    for &samples in samples {
        let expected = port::<T>(image.as_ref(), samples);
        for &threads in threads {
            let actual = simd::<T>(image.as_ref(), samples, threads);
            assert!(
                actual.expect("the kernels convert this image") == expected,
                "{shape:?} {samples:?} {threads} threads"
            );
        }
    }
}

fn check_depth(shape: Shape, threads: &[u32]) {
    if shape.depth == 8 {
        check::<u8>(shape, threads);
    } else {
        check::<u16>(shape, threads);
    }
}

#[test]
fn simd_conversion_matches_the_port_on_every_layout() {
    for depth in [8, 10, 12] {
        for format in FORMATS {
            for matrix in MATRICES {
                for full_range in [false, true] {
                    for alpha in [false, true] {
                        for (width, height) in [(1, 1), (34, 3), (67, 6), (128, 5), (333, 2)] {
                            let shape = Shape {
                                width,
                                height,
                                depth,
                                format,
                                matrix,
                                full_range,
                                alpha,
                            };
                            check_depth(shape, &[1]);
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn row_bands_match_the_port() {
    // Odd dimensions, and enough pixels for four bands.
    let (width, height) = (2049, 1031);
    assert!(width as usize * height as usize / MIN_PIXELS_PER_BAND >= 4);
    std::thread::scope(|scope| {
        for depth in [8, 10] {
            for format in FORMATS {
                scope.spawn(move || {
                    let shape = Shape {
                        width,
                        height,
                        depth,
                        format,
                        matrix: 6,
                        full_range: false,
                        alpha: true,
                    };
                    check_depth(shape, &[1, 2, 3, 4, 64]);
                });
            }
        }
    });
}

#[test]
fn bands_are_even_bounded_and_worth_a_thread() {
    assert_eq!(band_rows(3024, 4032, 1), 4032);
    assert_eq!(band_rows(3024, 4032, 4), 1008);
    assert_eq!(band_rows(3024, 4032, 64), 504);
    assert_eq!(band_rows(2049, 1031, 4), 258);
    // One pixel short of two bands stays on the calling thread.
    assert!(band_rows(1024, 1023, 8) >= 1023);
    assert_eq!(band_rows(1024, 1024, 8), 512);
    assert_eq!(band_rows(1, 1, 8), 2);
}

/// Images whose result the kernels would not reproduce go to the port.
#[test]
fn other_images_are_left_to_the_port() {
    let base = Shape {
        width: 40,
        height: 4,
        depth: 8,
        format: PixelFormat::Yuv444,
        matrix: 6,
        full_range: true,
        alpha: true,
    };
    let accepts =
        |image: &Image, samples| ColorPlanes::<u8>::new(image.as_ref(), samples).is_some();
    let mut image = synthesize(base, 1);
    assert!(accepts(&image, Samples::Rgba));
    for samples in [Samples::Rgb, Samples::Gray, Samples::GrayAlpha] {
        assert!(!accepts(&image, samples), "{samples:?}");
    }
    image.set_alpha_premultiplied(true);
    assert!(!accepts(&image, Samples::Rgba));
    image.set_alpha_premultiplied(false);
    // Identity, YCgCo, YCgCo-Re, YCgCo-Ro, and matrices libavif refuses.
    for matrix in [0, 8, 16, 17, 3, 10, 11, 13, 14] {
        set_matrix(&mut image, matrix);
        assert!(!accepts(&image, Samples::Rgba), "matrix {matrix}");
    }
    set_matrix(&mut image, base.matrix);
    // 10-bit samples need the 16-bit output, and the reverse.
    assert!(ColorPlanes::<u16>::new(image.as_ref(), Samples::Rgba).is_none());
    let deep = synthesize(Shape { depth: 10, ..base }, 1);
    assert!(!accepts(&deep, Samples::Rgba));
    assert!(ColorPlanes::<u16>::new(deep.as_ref(), Samples::Rgba).is_some());
    let gray = Shape {
        format: PixelFormat::Yuv400,
        ..base
    };
    assert!(!accepts(&synthesize(gray, 1), Samples::Rgba));
    image.free_planes(Planes::YUV);
    assert!(!accepts(&image, Samples::Rgba));
}

/// Decode `bytes` like the public calls do, but always convert with the port.
fn reference_decode<T: Sample + Default>(bytes: &[u8]) -> Result<Vec<T>, ReadError> {
    let (mut decoder, info) = Decoder::parse(bytes, 100_000_000)?;
    Ok(port::<T>(decoder.next_image()?, Samples::rgb(info.alpha)))
}

/// The public decode path, and whether the kernels take the image.
fn candidate_decode<T: Sample + Default>(bytes: &[u8]) -> Result<(Vec<T>, bool), ReadError> {
    let (mut decoder, info) = Decoder::parse(bytes, 100_000_000)?;
    let samples = Samples::rgb(info.alpha);
    let len = info.width as usize * info.height as usize * samples.channels();
    let mut pixels = vec![T::default(); len];
    decoder.set_threads(4);
    decoder.rgb(&mut pixels, info.width, info.height, samples)?;
    let planes = ColorPlanes::<T>::new(decoder.next_image()?, samples);
    Ok((pixels, planes.is_some()))
}

/// Every file of the corpus through the public decode calls, whichever path
/// they take, against the port's converter: both succeed with the same samples,
/// or both fail with the same error.
#[test]
fn the_corpus_decodes_to_the_ports_samples() {
    #[derive(Default)]
    struct Outcomes {
        kernels: u32,
        port: u32,
        failed: Vec<String>,
    }
    fn compare<T>(bytes: &[u8], name: &str, outcomes: &mut Outcomes)
    where
        T: Sample + Default + PartialEq,
    {
        match (reference_decode::<T>(bytes), candidate_decode::<T>(bytes)) {
            (Ok(expected), Ok((actual, by_kernels))) => {
                assert!(actual == expected, "{name} ({} bits)", T::RGB_DEPTH);
                if by_kernels {
                    outcomes.kernels += 1;
                } else {
                    outcomes.port += 1;
                }
            }
            (Err(expected), Err(actual)) => {
                assert_eq!(actual, expected, "{name} ({} bits)", T::RGB_DEPTH);
                outcomes.failed.push(format!("{name}: {actual:?}"));
            }
            (expected, actual) => panic!(
                "{name} ({} bits): the port returned {:?}, the decode call {:?}",
                T::RGB_DEPTH,
                expected.map(|pixels| pixels.len()),
                actual.map(|(pixels, _)| pixels.len()),
            ),
        }
    }
    let files = corpus();
    let next = AtomicUsize::new(0);
    let compare_files = || {
        let mut outcomes = Outcomes::default();
        while let Some(path) = files.get(next.fetch_add(1, Ordering::Relaxed)) {
            let bytes = std::fs::read(path).unwrap();
            let name = path.file_name().unwrap().to_string_lossy();
            compare::<u8>(&bytes, &name, &mut outcomes);
            compare::<u16>(&bytes, &name, &mut outcomes);
        }
        outcomes
    };
    let Outcomes {
        kernels,
        port,
        mut failed,
    } = std::thread::scope(|scope| {
        let workers = [(); 4].map(|()| scope.spawn(compare_files));
        workers
            .into_iter()
            .fold(Outcomes::default(), |mut all, worker| {
                let part = worker.join().expect("every file compares equal");
                all.kernels += part.kernels;
                all.port += part.port;
                all.failed.extend(part.failed);
                all
            })
    });
    failed.sort();
    println!("{kernels} conversions by the kernels, {port} by the port, failed: {failed:#?}");
    assert_eq!(
        (kernels + port) as usize + failed.len(),
        2 * files.len(),
        "every file is counted"
    );
    assert!(kernels >= 20, "only {kernels} conversions by the kernels");
    assert!(port >= 20, "only {port} conversions by the port");
}

#[test]
fn wrong_buffer_sizes_are_refused_before_decoding() {
    let path = corpus().into_iter().find(|path| {
        path.file_name()
            .is_some_and(|name| name == "white_1x1.avif")
    });
    let bytes = std::fs::read(path.expect("corpus file")).unwrap();
    let (mut decoder, _) = Decoder::parse(&bytes, 100).unwrap();
    for (len, width, height) in [(2, 1, 1), (4, 1, 1), (6, 2, 1)] {
        assert_eq!(
            decoder.decode_u8(&mut vec![0; len], width, height, false),
            Err(ReadError::OutputSize)
        );
    }
}
