// Copyright 2019 Joe Drago. All rights reserved.
// SPDX-License-Identifier: BSD-2-Clause

// Ported from upstream/libavif/src/codec_aom.c.

//! The decoder of libaom.

use aom::{
    ColorRange, DecodeConfig, Decoder, DecoderControl, ErrorCode, Picture,
    PixelFormat as AomPixelFormat,
};

use super::Failure;
use crate::boxes::Nclx;
use crate::codec::{CodecImage, CodecPlane, DecodeError, Layers, Limits, Resource, SampleDecoder};
use crate::colr::{ColorPrimaries, MatrixCoefficients, TransferCharacteristics, YuvRange};
use crate::diag::Diagnostics;
use crate::image::{ChromaSamplePosition, Header, PixelFormat};
use crate::input::Sample;

pub(crate) struct AomDecoder {
    layers: Layers,
    decoder: Option<Decoder>,
    missing_resource: Option<Resource>,
}

impl AomDecoder {
    pub fn new(layers: Layers) -> Self {
        Self {
            layers,
            decoder: None,
            missing_resource: None,
        }
    }

    /// Returns `Err(None)` if there is no other image, but also no error of libaom.
    fn next_image(
        &mut self,
        sample: &Sample,
        limits: &Limits,
    ) -> Result<CodecImage, Option<Failure>> {
        let decoder = match &mut self.decoder {
            Some(decoder) => decoder,
            None => self.decoder.insert(open_decoder(self.layers, limits)?),
        };
        // The last sample can have more images than those that the caller got.
        let mut spatial_id = None;
        let mut is_decoded = false;
        loop {
            match decoder
                .next_picture()
                .map_err(|err| Some(Failure::new("aom_codec_get_frame()", err)))?
            {
                Some(picture) => {
                    let image_id = picture.spatial_id();
                    if spatial_id.is_none_or(|id| i32::from(id) == image_id) {
                        return codec_image(&picture).ok_or(None);
                    }
                }
                // C returns the last image again if it is for alpha. But libaom may have used
                // its memory for another image that is not shown, or may have freed it.
                None if is_decoded => return Err(None),
                None => {
                    decoder
                        .decode(sample.data.as_slice())
                        .map_err(|err| Some(Failure::new("aom_codec_decode()", err)))?;
                    spatial_id = sample.spatial_id;
                    is_decoded = true;
                }
            }
        }
    }
}

impl SampleDecoder for AomDecoder {
    unsafe fn decode(
        &mut self,
        sample: &Sample,
        limits: &Limits,
        diag: &mut Diagnostics,
    ) -> Result<CodecImage, DecodeError> {
        self.missing_resource = None;
        let failure = match self.next_image(sample, limits) {
            Ok(image) => return Ok(image),
            Err(failure) => failure,
        };
        if let Some(failure) = failure {
            self.missing_resource = missing(&failure);
            diag.report(failure.message);
        }
        Err(DecodeError::Failed)
    }

    fn missing_resource(&self) -> Option<Resource> {
        self.missing_resource
    }
}

fn missing(failure: &Failure) -> Option<Resource> {
    if failure.code == ErrorCode::OutOfMemory {
        Some(Resource::Memory)
    } else if failure.message.ends_with("thread creation failed") {
        // libaom has no code for this error.
        Some(Resource::Threads)
    } else {
        None
    }
}

fn open_decoder(layers: Layers, limits: &Limits) -> Result<Decoder, Failure> {
    let mut decoder = Decoder::open(DecodeConfig {
        threads: limits.max_threads as u32,
        allow_lowbitdepth: true,
    })
    .map_err(|err| Failure::new("aom_codec_dec_init()", err))?;
    if limits.size_limit != 0 {
        decoder
            .set_control(DecoderControl::FrameSizeLimit(limits.size_limit))
            .map_err(|err| Failure::new("aom_codec_control(AOMD_SET_FRAME_SIZE_LIMIT)", err))?;
    }
    decoder
        .set_control(DecoderControl::OutputAllLayers(layers.all))
        .map_err(|err| Failure::new("aom_codec_control(AV1D_SET_OUTPUT_ALL_LAYERS)", err))?;
    decoder
        .set_control(DecoderControl::OperatingPoint(
            layers.operating_point.into(),
        ))
        .map_err(|err| Failure::new("aom_codec_control(AV1D_SET_OPERATING_POINT)", err))?;
    Ok(decoder)
}

/// `None` if AV1 does not have the format.
fn codec_image(picture: &Picture<'_>) -> Option<CodecImage> {
    let format = match picture.format()? {
        AomPixelFormat::I400 => PixelFormat::Yuv400,
        AomPixelFormat::I420 => PixelFormat::Yuv420,
        AomPixelFormat::I422 => PixelFormat::Yuv422,
        AomPixelFormat::I444 => PixelFormat::Yuv444,
    };
    let color = picture.color();
    let plane = |index: usize| {
        let p = picture.plane(index)?;
        Some(CodecPlane {
            data: p.data(),
            row_bytes: p.stride() as u32,
        })
    };
    Some(CodecImage {
        header: Header {
            width: picture.width(),
            height: picture.height(),
            depth: picture.bit_depth(),
            format,
            chroma_sample_position: ChromaSamplePosition::from_code(color.chroma_sample_position),
            is_premultiplied: false,
            color: Nclx {
                primaries: ColorPrimaries(color.primaries),
                transfer: TransferCharacteristics(color.transfer),
                matrix: MatrixCoefficients(color.matrix),
                range: match color.range {
                    ColorRange::Studio => YuvRange::Limited,
                    ColorRange::Full => YuvRange::Full,
                },
            },
        },
        planes: match format {
            PixelFormat::Yuv400 => [plane(0), None, None],
            _ => [plane(0), plane(1), plane(2)],
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::decoder::Decoder;
    use crate::input::{Bytes, Input};

    #[test]
    fn libaom_can_lack_memory_or_threads() {
        for (code, detail, resource) in [
            (ErrorCode::OutOfMemory, "Failed", Some(Resource::Memory)),
            (
                ErrorCode::Unspecified,
                "Tile decoder thread creation failed",
                Some(Resource::Threads),
            ),
            (ErrorCode::Unspecified, "Failed", None),
        ] {
            let message = format!("aom_codec_decode() failed: Unspecified: {detail}");
            assert_eq!(missing(&Failure { code, message }), resource);
        }
    }

    #[test]
    fn a_sample_without_an_image_does_not_give_the_last_image() {
        let file = include_bytes!("../../upstream/libavif/tests/data/white_1x1.avif");
        let mut container = Decoder::default();
        container.set_input(Some(Input::Memory(file)));
        container.parse().unwrap();
        let extent = container.data.unwrap().image_extent(0).unwrap();
        let image = &file[extent.offset as usize..][..extent.size];

        let limits = Limits {
            max_threads: 1,
            size_limit: 0,
            dimension_limit: 0,
        };
        let mut decoder = AomDecoder::new(Layers {
            operating_point: 0,
            all: false,
        });
        let mut sample = Sample::in_file(0, image.len());
        // The second one only has a temporal delimiter.
        for (data, is_image) in [(image, true), (&[0x12, 0], false), (image, true)] {
            sample.data = Bytes::Borrowed(data);
            let mut diag = Diagnostics::default();
            // SAFETY: the data is a constant.
            let result = unsafe { decoder.decode(&sample, &limits, &mut diag) };
            let size = result.ok().map(|image| image.header.size());
            assert_eq!(size, is_image.then_some((1, 1)), "{:?}", diag.message());
            assert_eq!(decoder.missing_resource(), None);
        }
    }
}
