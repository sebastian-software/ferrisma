//! The SIMD conversion against the port's own `avifImageYUVToRGB`, sample for
//! sample: synthetic images over every layout the kernels accept, the
//! committed AVIF corpus, and the images they must leave to the port.

use super::{ColorPlanes, MIN_PIXELS_PER_BAND, Sample, band_rows};
use crate::codec_identity_tests::corpus;
use crate::{Decoder, ReadError, Samples, api, reformat};
use std::fmt::Debug;

/// BT.709, FCC, BT.470BG, BT.601, SMPTE 240M, BT.2020 NCL, unspecified, and
/// chromaticity-derived NCL.
const MATRICES: [u16; 8] = [1, 4, 5, 6, 7, 9, 2, 12];
const FORMATS: [api::avifPixelFormat; 3] = [
    api::AVIF_PIXEL_FORMAT_YUV444,
    api::AVIF_PIXEL_FORMAT_YUV422,
    api::AVIF_PIXEL_FORMAT_YUV420,
];

/// Owned planes and an `avifImage` header that points into them.
struct Image<T> {
    header: reformat::avifImage,
    _planes: [Vec<T>; 4],
}

#[derive(Clone, Copy, Debug)]
struct Shape {
    width: u32,
    height: u32,
    depth: u32,
    format: api::avifPixelFormat,
    matrix: u16,
    full_range: bool,
    alpha: bool,
}

fn synthesize<T: Sample + TryFrom<u64, Error: Debug>>(shape: Shape, seed: u64) -> Image<T> {
    let mut state = seed | 1;
    let codes = 1_u64 << shape.depth;
    let mut plane = |stride: u32, rows: u32| -> Vec<T> {
        (0..stride * rows)
            .map(|_| {
                state ^= state << 13;
                state ^= state >> 7;
                state ^= state << 17;
                T::try_from((state >> 9) % codes).unwrap()
            })
            .collect()
    };
    let chroma_width = if shape.format == api::AVIF_PIXEL_FORMAT_YUV444 {
        shape.width
    } else {
        shape.width.div_ceil(2)
    };
    let chroma_height = if shape.format == api::AVIF_PIXEL_FORMAT_YUV420 {
        shape.height.div_ceil(2)
    } else {
        shape.height
    };
    let strides = [shape.width + 3, chroma_width + 1, chroma_width + 2];
    let alpha_stride = shape.width + 5;
    let mut planes = [
        plane(strides[0], shape.height),
        plane(strides[1], chroma_height),
        plane(strides[2], chroma_height),
        plane(alpha_stride, shape.height),
    ];
    let bytes = u32::try_from(size_of::<T>()).unwrap();
    // SAFETY: an all-zero `avifImage` is a valid value of the C struct:
    // numbers, C enums with a zero variant, and null pointers.
    let mut header: reformat::avifImage = unsafe { std::mem::zeroed() };
    header.width = shape.width;
    header.height = shape.height;
    header.depth = shape.depth;
    header.yuvFormat = shape.format;
    header.yuvRange = u32::from(shape.full_range);
    header.matrixCoefficients = shape.matrix;
    header.colorPrimaries = 1;
    for channel in 0..3 {
        header.yuvPlanes[channel] = planes[channel].as_mut_ptr().cast();
        header.yuvRowBytes[channel] = strides[channel] * bytes;
    }
    if shape.alpha {
        header.alphaPlane = planes[3].as_mut_ptr().cast();
        header.alphaRowBytes = alpha_stride * bytes;
    }
    Image {
        header,
        _planes: planes,
    }
}

/// `avifImageYUVToRGB` with the reader's settings, on one thread.
///
/// # Safety
/// `image` must be a valid image whose planes cover their rows.
unsafe fn port<T: Sample + Default>(image: &reformat::avifImage, samples: Samples) -> Vec<T> {
    let row = image.width as usize * samples.channels();
    let mut pixels = vec![T::default(); row * image.height as usize];
    // SAFETY: `rgb` is a writable plain C struct, `pixels` covers
    // `rowBytes * height` bytes, and the caller guarantees `image`.
    unsafe {
        let mut rgb: reformat::avifRGBImage = std::mem::zeroed();
        api::avifRGBImageSetDefaults((&raw mut rgb).cast(), std::ptr::from_ref(image).cast());
        rgb.depth = T::RGB_DEPTH;
        rgb.format = samples.format();
        rgb.alphaPremultiplied = 0;
        rgb.chromaUpsampling = api::AVIF_CHROMA_UPSAMPLING_NEAREST;
        rgb.maxThreads = 1;
        rgb.pixels = pixels.as_mut_ptr().cast();
        rgb.rowBytes = u32::try_from(row * size_of::<T>()).unwrap();
        assert_eq!(
            reformat::avifImageYUVToRGB(image, &raw mut rgb),
            api::AVIF_RESULT_OK
        );
    }
    pixels
}

/// The kernels' output, or `None` if they leave the image to the port.
///
/// # Safety
/// As for [`port`].
unsafe fn simd<T: Sample + Default>(
    image: &reformat::avifImage,
    samples: Samples,
    threads: u32,
) -> Option<Vec<T>> {
    // SAFETY: guaranteed by the caller.
    let planes = unsafe { ColorPlanes::<T>::new(image, samples) }?;
    let len = image.width as usize * image.height as usize * samples.channels();
    let mut pixels = vec![T::default(); len];
    planes
        .convert(&mut pixels, threads)
        .unwrap()
        .then_some(pixels)
}

fn check<T>(shape: Shape, threads: &[u32])
where
    T: Sample + Default + PartialEq + TryFrom<u64, Error: Debug>,
{
    let seed = u64::from(shape.width) << 32 | u64::from(shape.height) << 8;
    let image = synthesize::<T>(shape, seed | u64::from(shape.matrix));
    let samples: &[Samples] = if shape.alpha {
        &[Samples::Rgba]
    } else {
        &[Samples::Rgb, Samples::Rgba]
    };
    for &samples in samples {
        // SAFETY: `synthesize` points the header at planes it owns, sized for
        // their strides and rows.
        let expected = unsafe { port::<T>(&image.header, samples) };
        for &threads in threads {
            // SAFETY: as above.
            let actual = unsafe { simd::<T>(&image.header, samples, threads) };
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
        format: api::AVIF_PIXEL_FORMAT_YUV444,
        matrix: 6,
        full_range: true,
        alpha: true,
    };
    let accepts = |image: &Image<u8>, samples| {
        // SAFETY: `synthesize` points the header at planes it owns.
        unsafe { ColorPlanes::<u8>::new(&image.header, samples) }.is_some()
    };
    let mut image = synthesize::<u8>(base, 1);
    assert!(accepts(&image, Samples::Rgba));
    for samples in [Samples::Rgb, Samples::Gray, Samples::GrayAlpha] {
        assert!(!accepts(&image, samples), "{samples:?}");
    }
    image.header.alphaPremultiplied = 1;
    assert!(!accepts(&image, Samples::Rgba));
    image.header.alphaPremultiplied = 0;
    // Identity, YCgCo, YCgCo-Re, YCgCo-Ro, and matrices libavif refuses.
    for matrix in [0, 8, 16, 17, 3, 10, 11, 13, 14] {
        image.header.matrixCoefficients = matrix;
        assert!(!accepts(&image, Samples::Rgba), "matrix {matrix}");
    }
    image.header.matrixCoefficients = 6;
    image.header.yuvFormat = api::AVIF_PIXEL_FORMAT_YUV400;
    assert!(!accepts(&image, Samples::Rgba));
    image.header.yuvFormat = base.format;
    // A 10-bit header needs the 16-bit output, and the reverse.
    image.header.depth = 10;
    assert!(!accepts(&image, Samples::Rgba));
    image.header.depth = 8;
    // SAFETY: refused by depth before any plane is read.
    assert!(unsafe { ColorPlanes::<u16>::new(&image.header, Samples::Rgba) }.is_none());
    image.header.yuvPlanes[1] = std::ptr::null_mut();
    assert!(!accepts(&image, Samples::Rgba));
}

/// Every file of the corpus through the public decode calls, whichever path
/// they take, against the port's converter.
#[test]
fn the_corpus_decodes_to_the_ports_samples() {
    fn decode<T: Sample + Default + PartialEq>(bytes: &[u8], name: &str) -> Option<bool> {
        let (mut decoder, info) = Decoder::parse(bytes, 100_000_000).ok()?;
        let samples = Samples::rgb(info.alpha);
        let mut pixels =
            vec![T::default(); info.width as usize * info.height as usize * samples.channels()];
        decoder.set_threads(4);
        decoder
            .rgb(&mut pixels, info.width, info.height, samples)
            .ok()?;
        let image = decoder.next_image().unwrap().cast_const().cast();
        // SAFETY: the decoder owns the decoded image and outlives both calls.
        let (expected, planes) = unsafe {
            let image: &reformat::avifImage = &*image;
            (
                port::<T>(image, samples),
                ColorPlanes::<T>::new(image, samples).is_some(),
            )
        };
        assert!(pixels == expected, "{name}");
        Some(planes)
    }
    let (mut converted, mut left) = (0, 0);
    for path in corpus() {
        let bytes = std::fs::read(&path).unwrap();
        let name = path.display().to_string();
        let results = [decode::<u8>(&bytes, &name), decode::<u16>(&bytes, &name)];
        for simd in results.into_iter().flatten() {
            if simd {
                converted += 1;
            } else {
                left += 1;
            }
        }
    }
    println!("{converted} conversions by the kernels, {left} by the port");
    assert!(converted >= 20, "only {converted} files used the kernels");
    assert!(left >= 20, "only {left} files used the port");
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
