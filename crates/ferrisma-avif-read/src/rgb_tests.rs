//! The SIMD conversion against the port's own `avifImageYUVToRGB`, sample for
//! sample: synthetic images over every layout the kernels accept, the
//! committed AVIF corpus, and the images they must leave to the port.

use super::{ColorPlanes, MIN_PIXELS_PER_BAND, Sample, band_rows};
use crate::codec_identity_tests::corpus;
use crate::{Decoder, ReadError, Samples, api, build_yuv_plane, reformat};
use std::fmt::Debug;
use std::mem::MaybeUninit;
use std::sync::atomic::{AtomicUsize, Ordering};

/// BT.709, FCC, BT.470BG, BT.601, SMPTE 240M, BT.2020 NCL, unspecified, and
/// chromaticity-derived NCL.
const MATRICES: [u16; 8] = [1, 4, 5, 6, 7, 9, 2, 12];
const FORMATS: [api::avifPixelFormat; 3] = [
    api::AVIF_PIXEL_FORMAT_YUV444,
    api::AVIF_PIXEL_FORMAT_YUV422,
    api::AVIF_PIXEL_FORMAT_YUV420,
];

/// Owned planes and an `avifImage` header that points into them. As in dav1d's
/// pictures, the stride padding is never initialized.
struct Image<T> {
    header: reformat::avifImage,
    planes: [Vec<MaybeUninit<T>>; 4],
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
    let mut plane = |stride: u32, width: u32, rows: u32| -> Vec<MaybeUninit<T>> {
        (0..stride * rows)
            .map(|at| {
                if at % stride >= width {
                    return MaybeUninit::uninit();
                }
                state ^= state << 13;
                state ^= state >> 7;
                state ^= state << 17;
                MaybeUninit::new(T::try_from((state >> 9) % codes).unwrap())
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
        plane(strides[0], shape.width, shape.height),
        plane(strides[1], chroma_width, chroma_height),
        plane(strides[2], chroma_width, chroma_height),
        plane(alpha_stride, shape.width, shape.height),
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
    Image { header, planes }
}

/// `avifImageYUVToRGB` with the reader's settings, on one thread.
///
/// # Safety
/// `image` must be a valid image whose planes cover their rows.
unsafe fn port<T: Sample + Default>(image: &reformat::avifImage, samples: Samples) -> Vec<T> {
    let row = image.width as usize * samples.channels();
    let len = row * image.height as usize;
    // Allocate one extra pixel of slack so libavif's RGB/alpha loops (which
    // advance channel pointers by `pixelBytes` after writing the final pixel)
    // stay within the allocation instead of stepping past one-past-end.
    let mut pixels = vec![T::default(); len + samples.channels()];
    // SAFETY: `rgb` is a writable plain C struct, `pixels` covers
    // `rowBytes * height` bytes (plus one pixel of slack), and the caller
    // guarantees `image`.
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
    pixels.truncate(len);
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

/// The stride padding of a decoded picture is uninitialized memory. Neither the
/// conversion nor a borrowed plane may cover it with a slice of samples. Miri
/// reports a violation (docs/fuzzing.md); natively this checks the values.
#[test]
fn uninitialized_stride_padding_is_never_read() {
    fn planes_and_pixels<T>(depth: u32, format: api::avifPixelFormat)
    where
        T: Sample + Default + PartialEq + Debug + TryFrom<u64, Error: Debug>,
    {
        let (width, height) = (37, 3);
        let shape = Shape {
            width,
            height,
            depth,
            format,
            matrix: 6,
            full_range: false,
            alpha: true,
        };
        let image = synthesize::<T>(shape, 0x5EED);
        let header = &image.header;
        // SAFETY: `synthesize` points the header at planes it owns and
        // initializes their active samples.
        let actual = unsafe { simd::<T>(header, Samples::Rgba, 1) }.unwrap();
        // Miri rejects the port's pointer steps past the end of a buffer.
        if !cfg!(miri) {
            // SAFETY: as above.
            assert_eq!(actual, unsafe { port::<T>(header, Samples::Rgba) });
        }

        let row_bytes = header.yuvRowBytes[0];
        // SAFETY: as above; the luma plane outlives `plane`.
        let plane = unsafe {
            build_yuv_plane(
                header.yuvPlanes[0],
                row_bytes,
                width,
                height,
                size_of::<T>(),
            )
        }
        .unwrap();
        assert!(row_bytes as usize > width as usize * size_of::<T>());
        for y in 0..height {
            let row = plane.row(y).unwrap();
            assert_eq!(row.len(), width as usize * size_of::<T>());
            let start = (y * (width + 3)) as usize;
            for (x, bytes) in row.chunks_exact(size_of::<T>()).enumerate() {
                // SAFETY: `x < width`, so the sample is initialized.
                let sample = unsafe { image.planes[0][start + x].assume_init() };
                assert_eq!(T::samples(bytes), Some([sample].as_slice()));
            }
            let tail = plane.row_slice(y, width - 2, 2).unwrap();
            assert_eq!(tail, &row[row.len() - 2 * size_of::<T>()..]);
            // Nothing past the last active column can be borrowed.
            assert_eq!(plane.row_slice(y, width - 1, 2), None);
            assert_eq!(plane.row_slice(y, width, 1), None);
        }
        assert_eq!(plane.row(height), None);
    }
    for format in FORMATS {
        planes_and_pixels::<u8>(8, format);
        planes_and_pixels::<u16>(10, format);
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

/// Decode `bytes` like the public calls do, but always convert with the port.
fn reference_decode<T: Sample + Default>(bytes: &[u8]) -> Result<Vec<T>, ReadError> {
    let (mut decoder, info) = Decoder::parse(bytes, 100_000_000)?;
    let image = decoder.next_image()?.cast_const().cast();
    // SAFETY: the decoder owns the decoded image and outlives the call.
    Ok(unsafe { port::<T>(&*image, Samples::rgb(info.alpha)) })
}

/// The public decode path, and whether the kernels take the image.
fn candidate_decode<T: Sample + Default>(bytes: &[u8]) -> Result<(Vec<T>, bool), ReadError> {
    let (mut decoder, info) = Decoder::parse(bytes, 100_000_000)?;
    let samples = Samples::rgb(info.alpha);
    let len = info.width as usize * info.height as usize * samples.channels();
    let mut pixels = vec![T::default(); len];
    decoder.set_threads(4);
    decoder.rgb(&mut pixels, info.width, info.height, samples)?;
    let image = decoder.next_image()?.cast_const().cast();
    // SAFETY: the decoder owns the decoded image and outlives the call.
    let planes = unsafe { ColorPlanes::<T>::new(&*image, samples) };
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
