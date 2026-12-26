//! Errors because the machine has not enough memory or threads.
//!
//! The codecs report them like a broken file. The functions here tell them apart, so a caller
//! does not refuse a file that is good.

use super::Resource;
use crate::codec::Codec;
use crate::reformat;
use crate::types::*;

/// The resource that a decoder lacked, directly after it returned `result`.
pub(super) fn missing_for_decoding(decoder: &avifDecoder, result: avifResult) -> Option<Resource> {
    let category = match result {
        AVIF_RESULT_OUT_OF_MEMORY => return Some(Resource::Memory),
        AVIF_RESULT_DECODE_COLOR_FAILED => AVIF_ITEM_COLOR,
        AVIF_RESULT_DECODE_ALPHA_FAILED => AVIF_ITEM_ALPHA,
        _ => return None,
    };
    let message = super::read_diagnostics_buf(&decoder.diag.error).unwrap_or_default();
    if message.starts_with("Allocation of YUV planes failed:")
        || message.starts_with("Allocation of alpha plane failed:")
        || message == "ScalePlane() failed (1)"
        || message == "ScalePlane_12() failed (1)"
        || message.contains("Memory allocation error")
    {
        return Some(Resource::Memory);
    }
    // SAFETY: the decoder owns its data, or has none.
    let tiles = &unsafe { decoder.data.as_ref() }?.tiles;
    let info = &tiles.infos[category as usize];
    let codec = tiles.codec(info.first_tile + info.decoded_tile_count)?;
    match codec.kind() {
        AVIF_CODEC_CHOICE_DAV1D => {
            // SAFETY: it is a codec of dav1d.
            let (is_open, max_threads) = unsafe { dav1d_state(codec) }?;
            // `dav1d_open` failed before it read anything. With the settings of libavif, only
            // memory or the threads can be the reason.
            (!is_open && message == "tile->codec->getNextImage() failed").then_some(
                if max_threads > 1 {
                    Resource::Threads
                } else {
                    Resource::Memory
                },
            )
        }
        #[cfg(feature = "codec-aom-decode")]
        AVIF_CODEC_CHOICE_AOM => {
            // SAFETY: it is a codec of libaom.
            unsafe { aom_is_out_of_memory(codec) }.then_some(Resource::Memory)
        }
        _ => None,
    }
}

/// Whether dav1d is open, and how many threads it may use.
///
/// # Safety
///
/// It must be a codec of dav1d.
unsafe fn dav1d_state(codec: &Codec) -> Option<(bool, i32)> {
    // SAFETY: the codec is valid, and the caller guarantees the type of the internal data.
    unsafe {
        let codec = codec.as_ptr();
        let internal = (*codec)
            .internal
            .cast::<crate::codec_dav1d::avifCodecInternal>();
        let is_open = !internal.as_ref()?.dav1dContext.is_null();
        Some((is_open, (*codec).maxThreads))
    }
}

/// # Safety
///
/// It must be a codec of libaom.
#[cfg(feature = "codec-aom-decode")]
unsafe fn aom_is_out_of_memory(codec: &Codec) -> bool {
    // SAFETY: the codec is valid, and the caller guarantees the type of the internal data.
    let internal = unsafe {
        (*codec.as_ptr())
            .internal
            .cast::<crate::codec_aom::avifCodecInternal>()
            .as_ref()
    };
    internal.is_some_and(|internal| internal.decoder.err == aom::raw::AOM_CODEC_MEM_ERROR)
}

/// The resource that a conversion to RGB lacked, after it returned `result`.
pub(super) fn missing_for_conversion(
    image: &avifImage,
    rgb: &avifRGBImage,
    result: avifResult,
) -> Option<Resource> {
    match result {
        AVIF_RESULT_OUT_OF_MEMORY => Some(Resource::Memory),
        // Only a thread that did not start can stop a conversion that libavif supports.
        AVIF_RESULT_REFORMAT_FAILED if rgb.maxThreads > 1 => {
            // SAFETY: both images are valid.
            unsafe { reformat::can_convert_to_rgb(image, rgb) }.then_some(Resource::Threads)
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use std::ffi::c_char;
    use std::ptr::NonNull;

    use super::super::{Channel, RgbFormat, RgbImage};
    use super::super::{
        Cicp, CodecChoice, Decoder, Image, MatrixCoefficients, PixelFormat, Planes,
    };
    use super::*;

    const COLOR: &[u8] =
        include_bytes!("../../upstream/libavif/tests/data/paris_icc_exif_xmp.avif");
    const ALPHA: &[u8] =
        include_bytes!("../../upstream/libavif/tests/data/abc_color_irot_alpha_irot.avif");

    fn parsed(file: &'static [u8], choice: CodecChoice) -> Decoder<'static> {
        let mut decoder = Decoder::new().unwrap();
        decoder.set_codec_choice(choice);
        decoder.set_io_memory(file).unwrap().parse().unwrap();
        decoder
    }

    /// Gives the first tile of a category a new codec that has not decoded anything.
    fn attach(
        decoder: &mut Decoder,
        category: avifItemCategory,
        codec: *mut avifCodec,
        kind: avifCodecChoice,
    ) {
        // SAFETY: nothing else has the decoder or the codec.
        unsafe {
            let tiles = &mut (*decoder.raw.as_mut().data).tiles;
            let position = tiles.info(category).first_tile;
            assert!(tiles.codec(position).is_none());
            let codec = Codec::from_raw(NonNull::new(codec).unwrap(), kind);
            tiles.attach_codec(position, codec);
        }
    }

    fn missing(decoder: &mut Decoder, message: &str, result: avifResult) -> Option<Resource> {
        // SAFETY: the decoder is valid.
        let raw = unsafe { decoder.raw.as_mut() };
        raw.diag.error.fill(0);
        for (to, from) in raw.diag.error.iter_mut().zip(message.bytes()) {
            *to = from as c_char;
        }
        missing_for_decoding(raw, result)
    }

    #[test]
    fn dav1d_that_does_not_open_lacks_memory_or_threads() {
        // The setting can change after the decoder has its codecs, so it does not matter.
        for (file, choice, category, result) in [
            (
                COLOR,
                CodecChoice::Dav1d,
                AVIF_ITEM_COLOR,
                AVIF_RESULT_DECODE_COLOR_FAILED,
            ),
            (
                ALPHA,
                CodecChoice::Auto,
                AVIF_ITEM_ALPHA,
                AVIF_RESULT_DECODE_ALPHA_FAILED,
            ),
            (
                COLOR,
                CodecChoice::Aom,
                AVIF_ITEM_COLOR,
                AVIF_RESULT_DECODE_COLOR_FAILED,
            ),
        ] {
            let mut decoder = parsed(file, choice);
            // SAFETY: the function only makes a codec.
            let codec = unsafe { crate::codec_dav1d::avifCodecCreateDav1d() };
            attach(&mut decoder, category, codec, AVIF_CODEC_CHOICE_DAV1D);
            let failed = "tile->codec->getNextImage() failed";
            for (threads, resource) in [(1, Resource::Memory), (4, Resource::Threads)] {
                // SAFETY: the decoder owns the codec, which is valid.
                unsafe { (*codec).maxThreads = threads };
                assert_eq!(missing(&mut decoder, failed, result), Some(resource));
            }
            assert_eq!(missing(&mut decoder, "another reason", result), None);
            for result in [AVIF_RESULT_BMFF_PARSE_FAILED, AVIF_RESULT_TRUNCATED_DATA] {
                assert_eq!(missing(&mut decoder, failed, result), None);
            }
        }
    }

    #[cfg(feature = "codec-aom-decode")]
    #[test]
    fn libaom_and_the_scaler_report_missing_memory() {
        const FAILED: avifResult = AVIF_RESULT_DECODE_COLOR_FAILED;
        let mut decoder = parsed(COLOR, CodecChoice::Aom);
        // SAFETY: the function only makes a codec.
        let codec = unsafe { crate::codec_aom::avifCodecCreateAOM() };
        attach(&mut decoder, AVIF_ITEM_COLOR, codec, AVIF_CODEC_CHOICE_AOM);
        for message in [
            "aom_codec_dec_init() failed: Memory allocation error: no error detail",
            "Allocation of YUV planes failed: Out of memory",
            "Allocation of alpha plane failed: Out of memory",
            "ScalePlane() failed (1)",
            "ScalePlane_12() failed (1)",
        ] {
            let resource = missing(&mut decoder, message, FAILED);
            assert_eq!(resource, Some(Resource::Memory), "{message}");
        }
        let failed = "tile->codec->getNextImage() failed";
        assert_eq!(missing(&mut decoder, failed, FAILED), None);
        // SAFETY: the decoder owns the codec, which is one of libaom.
        unsafe {
            let internal = (*codec).internal;
            let internal = internal.cast::<crate::codec_aom::avifCodecInternal>();
            (*internal).decoder.err = aom::raw::AOM_CODEC_MEM_ERROR;
        }
        assert_eq!(
            missing(&mut decoder, failed, FAILED),
            Some(Resource::Memory)
        );
        assert_eq!(
            missing(&mut decoder, "", AVIF_RESULT_OUT_OF_MEMORY),
            Some(Resource::Memory)
        );
    }

    #[test]
    fn a_conversion_that_is_possible_lacks_threads() {
        let mut image = Image::new(16, 16, 8, PixelFormat::Yuv444).unwrap();
        image.allocate_planes(Planes::YUV).unwrap();
        let mut rgb = RgbImage::new(16, 16, 8, RgbFormat::Rgb).unwrap();
        let missing = |image: &Image, rgb: &mut RgbImage, result| {
            rgb.with_raw_mut(|rgb| {
                // SAFETY: both images are valid.
                Ok(unsafe { missing_for_conversion(image.raw.as_ref(), &*rgb, result) })
            })
            .unwrap()
        };
        const FAILED: avifResult = AVIF_RESULT_REFORMAT_FAILED;
        assert_eq!(missing(&image, &mut rgb, FAILED), None);
        rgb.set_max_threads(4);
        assert_eq!(missing(&image, &mut rgb, FAILED), Some(Resource::Threads));
        assert_eq!(
            missing(&image, &mut rgb, AVIF_RESULT_OUT_OF_MEMORY),
            Some(Resource::Memory)
        );
        image.set_cicp(Cicp {
            matrix_coefficients: MatrixCoefficients::BT2020_CL,
            ..Cicp::SRGB
        });
        assert_eq!(missing(&image, &mut rgb, FAILED), None);
        let error = image.to_rgb(&mut rgb).unwrap_err();
        assert_eq!(error.missing_resource(), None);
        assert!(image.as_ref().plane(Channel::Y).is_some());
    }
}
