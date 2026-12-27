//! Conversions between YUV and RGB, premultiplied alpha and scaling

use avif::safe::*;
use oracle::c::{avifRGBImage, AVIF_RESULT_OK};
use oracle::original::{self, NO_DIAGNOSTICS};
use oracle::{assert_often, for_each_case, outcome, port, random_image, Look, Outcome, Random};

const FORMATS: [RgbFormat; 10] = [
    RgbFormat::Rgb,
    RgbFormat::Rgba,
    RgbFormat::Argb,
    RgbFormat::Bgr,
    RgbFormat::Bgra,
    RgbFormat::Abgr,
    RgbFormat::Rgb565,
    RgbFormat::Gray,
    RgbFormat::GrayAlpha,
    RgbFormat::AGray,
];
const UPSAMPLING: [ChromaUpsampling; 5] = [
    ChromaUpsampling::Automatic,
    ChromaUpsampling::Fastest,
    ChromaUpsampling::BestQuality,
    ChromaUpsampling::Nearest,
    ChromaUpsampling::Bilinear,
];
const DOWNSAMPLING: [ChromaDownsampling; 5] = [
    ChromaDownsampling::Automatic,
    ChromaDownsampling::Fastest,
    ChromaDownsampling::BestQuality,
    ChromaDownsampling::Average,
    ChromaDownsampling::SharpYuv,
];

/// The pixels as 16-bit units, which are aligned for each depth, and how to use them. The
/// numbers are those of the C API.
#[derive(Clone, Debug, PartialEq)]
struct Rgb {
    size: (u32, u32),
    depth: u32,
    format: usize,
    upsampling: usize,
    downsampling: usize,
    avoid_libyuv: bool,
    ignore_alpha: bool,
    premultiplied: bool,
    float: bool,
    threads: u32,
    row_bytes: u32,
    pixels: Vec<u16>,
}

impl Rgb {
    fn random(random: &mut Random, size: (u32, u32)) -> Self {
        let format = random.below(10) as usize;
        let depth = if FORMATS[format] == RgbFormat::Rgb565 {
            8
        } else {
            random.pick(&[8, 8, 8, 10, 12, 16])
        };
        let packed = size.0 * FORMATS[format].pixel_size(depth);
        let row_bytes = packed + random.pick(&[0, 0, 2, 16]);
        let max = if depth == 8 {
            u16::MAX
        } else {
            ((1_u32 << depth) - 1) as u16
        };
        let count = (row_bytes * size.1).div_ceil(2) as usize;
        let pixels = (0..count).map(|_| random.bits() as u16 & max).collect();
        Self {
            size,
            depth,
            format,
            upsampling: random.below(5) as usize,
            downsampling: random.below(5) as usize,
            avoid_libyuv: random.once_in(2),
            ignore_alpha: random.once_in(5),
            premultiplied: random.once_in(4),
            float: false,
            threads: random.pick(&[1, 1, 2, 3]),
            row_bytes,
            pixels,
        }
    }

    fn with_original<T>(&mut self, run: impl FnOnce(&mut avifRGBImage) -> T) -> T {
        run(&mut avifRGBImage {
            width: self.size.0,
            height: self.size.1,
            depth: self.depth,
            format: self.format as u32,
            chromaUpsampling: self.upsampling as u32,
            chromaDownsampling: self.downsampling as u32,
            avoidLibYUV: self.avoid_libyuv.into(),
            ignoreAlpha: self.ignore_alpha.into(),
            alphaPremultiplied: self.premultiplied.into(),
            isFloat: self.float.into(),
            maxThreads: self.threads as i32,
            pixels: self.pixels.as_mut_ptr().cast(),
            rowBytes: self.row_bytes,
        })
    }

    fn with_port<T>(&mut self, run: impl FnOnce(&mut RgbImage<'_>) -> T) -> T {
        let (width, height) = self.size;
        let format = FORMATS[self.format];
        let count = self.pixels.len() * 2;
        let mut image = if self.depth == 8 && format != RgbFormat::Rgb565 {
            // SAFETY: two bytes have the size of a unit, and every value is valid.
            let bytes = unsafe {
                std::slice::from_raw_parts_mut(self.pixels.as_mut_ptr().cast::<u8>(), count)
            };
            RgbImage::from_borrowed_u8_mut(width, height, format, bytes, self.row_bytes)
        } else {
            let (depth, stride) = (self.depth, self.row_bytes);
            RgbImage::from_borrowed_u16_mut(width, height, depth, format, &mut self.pixels, stride)
        }
        .unwrap();
        image
            .set_chroma_upsampling(UPSAMPLING[self.upsampling])
            .set_chroma_downsampling(DOWNSAMPLING[self.downsampling])
            .set_ignore_alpha(self.ignore_alpha)
            .set_alpha_premultiplied(self.premultiplied)
            .set_max_threads(self.threads)
            .set_is_float(self.float)
            .unwrap();
        run(&mut image)
    }
}

/// A matrix that has a conversion or not
fn random_matrix(random: &mut Random, image: &mut Look) {
    image.cicp.0 = random.pick(&[1, 2, 5, 6, 9, 12, 22]);
    image.cicp.2 = random.pick(&[0, 1, 2, 4, 5, 6, 7, 8, 9, 10, 12, 14, 16, 17]);
}

fn random_size(random: &mut Random) -> (u32, u32) {
    (1 + random.below(40), 1 + random.below(40))
}

#[test]
fn yuv_to_rgb() {
    let successes = std::cell::Cell::new(0);
    for_each_case(20000, |random| {
        let size = random_size(random);
        let mut look = random_image(random, size);
        random_matrix(random, &mut look);
        let mut rgb = Rgb::random(random, size);
        rgb.float = rgb.depth == 16 && random.once_in(3);
        let mut other = rgb.clone();
        let image = original::Image::new(&look);
        let expected = rgb.with_original(|rgb| {
            // SAFETY: the images are valid.
            unsafe { original::avifImageYUVToRGB(image.as_ptr(), rgb) }
        });
        let image = port::image(&look);
        let result = other.with_port(|rgb| image.to_rgb(rgb));
        assert_eq!(
            outcome(expected, None),
            port::check(&result),
            "{look:?}\n{rgb:?}"
        );
        assert!(rgb == other, "different pixels");
        successes.set(successes.get() + u32::from(result.is_ok()));
    });
    assert_often("successes", &successes, 1000);
}

#[test]
fn rgb_to_yuv() {
    let successes = std::cell::Cell::new(0);
    let sharp_conversions = std::cell::Cell::new(0);
    for_each_case(20000, |random| {
        let size = random_size(random);
        let mut look = random_image(random, size);
        random_matrix(random, &mut look);
        // All functions that SharpYUV has, and "unspecified"
        look.cicp.1 = random.pick(&[1, 2, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18]);
        if random.once_in(2) {
            // The conversion makes the planes.
            look.planes = [const { None }; 4];
        }
        let mut rgb = Rgb::random(random, size);
        if random.once_in(3) {
            // SharpYUV has special cases for gray.
            let gray = random.below(1 << rgb.depth) as u16;
            rgb.pixels.fill(if rgb.depth == 8 {
                gray << 8 | gray
            } else {
                gray
            });
        }
        let mut other = rgb.clone();
        let image = original::Image::new(&look);
        let expected = rgb.with_original(|rgb| {
            // SAFETY: the images are valid.
            unsafe { original::avifImageRGBToYUV(image.as_ptr(), rgb) }
        });
        let mut converted = port::image(&look);
        let result = other.with_port(|rgb| converted.from_rgb(rgb));
        assert_eq!(
            outcome(expected, None),
            port::check(&result),
            "{look:?}\n{rgb:?}"
        );
        if result.is_ok() {
            let converted = port::look(converted.as_ref(), u32::MAX);
            assert_eq!(image.look(), converted);
            successes.set(successes.get() + 1);
            let is_sharp = DOWNSAMPLING[rgb.downsampling] == ChromaDownsampling::SharpYuv
                && look.format == 3
                && rgb.format < 6;
            sharp_conversions.set(sharp_conversions.get() + u32::from(is_sharp));
        }
    });
    assert_often("successes", &successes, 1000);
    assert_often("conversions with SharpYUV", &sharp_conversions, 200);
}

#[test]
fn premultiplied_alpha() {
    let successes = std::cell::Cell::new(0);
    for_each_case(8000, |random| {
        let size = random_size(random);
        let mut rgb = Rgb::random(random, size);
        let mut other = rgb.clone();
        let multiply = random.once_in(2);
        let expected: Outcome = rgb.with_original(|rgb| {
            // SAFETY: the image is valid.
            let result = unsafe {
                if multiply {
                    original::avifRGBImagePremultiplyAlpha(rgb)
                } else {
                    original::avifRGBImageUnpremultiplyAlpha(rgb)
                }
            };
            outcome(result, None)
        });
        let result = other.with_port(|rgb| {
            if multiply {
                rgb.premultiply_alpha()
            } else {
                rgb.unpremultiply_alpha()
            }
        });
        assert_eq!(expected, port::check(&result), "{rgb:?}");
        assert!(rgb == other, "different pixels");
        successes.set(successes.get() + u32::from(result.is_ok()));
    });
    assert_often("successes", &successes, 1000);
}

/// The scaler has special cases for some factors.
fn new_length(random: &mut Random, length: u32) -> u32 {
    match random.below(16) {
        0 if random.once_in(4) => 0,
        0 | 1 => 1,
        2..=4 => length,
        5 | 6 => 2 * length,
        7 | 8 => 2 * length - 1,
        9 => 4 * length - 3,
        10 | 11 => length / 3,
        12 => length.div_ceil(2),
        _ => random.below(90),
    }
}

#[test]
fn scaling() {
    let successes = std::cell::Cell::new(0);
    let high_boxes = std::cell::Cell::new(0);
    for_each_case(10000, |random| {
        let mut size = random_size(random);
        if random.once_in(3) {
            size.0 = size.0.next_multiple_of(3);
            size.1 = size.1.next_multiple_of(3);
        }
        let (mut width, mut height) = (new_length(random, size.0), new_length(random, size.1));
        let is_high = random.once_in(100);
        if is_high {
            // This is one box or a row of them. The sum of 1000 samples does not fit in 16 bits.
            size = (size.0.max(3), size.1 + 1000);
            (width, height) = (size.0 / 3, 1);
        }
        let look = random_image(random, size);
        high_boxes.set(high_boxes.get() + u32::from(is_high && look.depth == 8));
        let mut diag = NO_DIAGNOSTICS;
        let image = original::Image::new(&look);
        // SAFETY: the pointers are valid.
        let expected =
            unsafe { original::avifImageScale(image.as_ptr(), width, height, &mut diag) };
        let mut scaled = port::image(&look);
        let result = scaled.scale(width, height);
        let message = original::message(&diag);
        assert_eq!(outcome(expected, message), port::check(&result));
        assert_eq!(image.look(), port::look(scaled.as_ref(), u32::MAX));
        successes.set(successes.get() + u32::from(expected == AVIF_RESULT_OK));
    });
    assert_often("successes", &successes, 1000);
    assert_often("high boxes with 8 bits", &high_boxes, 20);
}
