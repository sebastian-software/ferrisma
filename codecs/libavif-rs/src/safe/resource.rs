//! Errors because the machine has not enough memory or threads.
//!
//! The decoder reports them like a broken file. The function here tells them apart, so a caller
//! does not refuse a file that is good.

use super::Resource;
use crate::decoder::Decoder;
use crate::types::*;

/// The resource that a decoder lacked, directly after it returned `result`.
pub(super) fn missing_for_decoding(decoder: &Decoder, result: avifResult) -> Option<Resource> {
    let category = match result {
        AVIF_RESULT_OUT_OF_MEMORY => return Some(Resource::Memory),
        AVIF_RESULT_DECODE_COLOR_FAILED => AVIF_ITEM_COLOR,
        AVIF_RESULT_DECODE_ALPHA_FAILED => AVIF_ITEM_ALPHA,
        _ => return None,
    };
    let message = decoder.diag.message().unwrap_or_default();
    if message.starts_with("Allocation of YUV planes failed:")
        || message.starts_with("Allocation of alpha plane failed:")
        || message == "ScalePlane() failed (1)"
        || message == "ScalePlane_12() failed (1)"
    {
        return Some(Resource::Memory);
    }
    let tiles = &decoder.data.as_ref()?.tiles;
    let info = &tiles.infos[category as usize];
    let codec = tiles.codec(info.first_tile + info.decoded_tile_count)?;
    codec.missing_resource()
}

#[cfg(test)]
mod tests {
    use super::super::Decoder;
    use super::*;
    use crate::codec::tests::Failing;
    use crate::codec::Codec;

    const COLOR: &[u8] =
        include_bytes!("../../upstream/libavif/tests/data/paris_icc_exif_xmp.avif");
    const ALPHA: &[u8] =
        include_bytes!("../../upstream/libavif/tests/data/abc_color_irot_alpha_irot.avif");

    /// A decoder that has a [`Failing`] codec for the first tile of a category.
    fn decoder(
        file: &'static [u8],
        category: avifItemCategory,
        resource: Option<Resource>,
    ) -> Decoder<'static> {
        let mut decoder = Decoder::new().unwrap();
        decoder.set_io_memory(file).unwrap().parse().unwrap();
        let tiles = &mut decoder.inner.data.as_mut().unwrap().tiles;
        let position = tiles.info(category).first_tile;
        assert!(tiles.codec(position).is_none());
        tiles.attach_codec(position, Codec::from_decoder(Box::new(Failing(resource))));
        decoder
    }

    #[test]
    fn a_codec_can_lack_memory_or_threads() {
        for resource in [Some(Resource::Memory), Some(Resource::Threads), None] {
            for (file, category, result) in [
                (COLOR, AVIF_ITEM_COLOR, AVIF_RESULT_DECODE_COLOR_FAILED),
                (ALPHA, AVIF_ITEM_ALPHA, AVIF_RESULT_DECODE_ALPHA_FAILED),
            ] {
                let decoder = decoder(file, category, resource);
                assert_eq!(missing_for_decoding(&decoder.inner, result), resource);
                for result in [AVIF_RESULT_BMFF_PARSE_FAILED, AVIF_RESULT_TRUNCATED_DATA] {
                    assert_eq!(missing_for_decoding(&decoder.inner, result), None);
                }
            }
        }
    }

    #[test]
    fn the_error_of_a_decoder_has_the_missing_resource() {
        let mut decoder = decoder(COLOR, AVIF_ITEM_COLOR, Some(Resource::Threads));
        let error = decoder.next_image().err().unwrap();
        assert_eq!(error.raw_result(), AVIF_RESULT_DECODE_COLOR_FAILED);
        assert_eq!(error.missing_resource(), Some(Resource::Threads));
    }

    #[test]
    fn other_parts_of_the_decoder_can_lack_memory() {
        let mut decoder = decoder(COLOR, AVIF_ITEM_COLOR, None);
        for message in [
            "Allocation of YUV planes failed: Out of memory",
            "Allocation of alpha plane failed: Out of memory",
            "ScalePlane() failed (1)",
            "ScalePlane_12() failed (1)",
        ] {
            decoder.inner.diag.clear();
            decoder.inner.diag.report(message);
            let resource = missing_for_decoding(&decoder.inner, AVIF_RESULT_DECODE_COLOR_FAILED);
            assert_eq!(resource, Some(Resource::Memory), "{message}");
        }
        assert_eq!(
            missing_for_decoding(&decoder.inner, AVIF_RESULT_OUT_OF_MEMORY),
            Some(Resource::Memory)
        );
    }
}
