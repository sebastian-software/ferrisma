// Copyright 2019 Joe Drago. All rights reserved.
// SPDX-License-Identifier: BSD-2-Clause

// Ported from upstream/libavif/src/codec_aom.c.

//! The decoder of libaom.

use core::mem;
use core::ptr::{self, NonNull};

use aom::raw::{
    aom_codec_av1_dx, aom_codec_dec_cfg_t, aom_codec_dec_init_ver, aom_codec_decode,
    aom_codec_get_frame, aom_codec_iter_t, aom_image_t, AOM_CODEC_MEM_ERROR, AOM_CR_STUDIO_RANGE,
    AOM_DECODER_ABI_VERSION, AOM_IMG_FMT_HIGHBITDEPTH, AOM_IMG_FMT_I420, AOM_IMG_FMT_I422,
    AOM_IMG_FMT_I444,
};

use super::{controls, Context, Failure};
use crate::boxes::Nclx;
use crate::codec::{CodecImage, CodecPlane, DecodeError, Layers, Limits, Resource, SampleDecoder};
use crate::colr::{ColorPrimaries, MatrixCoefficients, TransferCharacteristics, YuvRange};
use crate::diag::Diagnostics;
use crate::image::{ChromaSamplePosition, Header, PixelFormat};
use crate::input::Sample;

controls! {
    AOMD_SET_FRAME_SIZE_LIMIT
    AV1D_SET_OPERATING_POINT
    AV1D_SET_OUTPUT_ALL_LAYERS
}

pub(crate) struct AomDecoder {
    layers: Layers,
    session: Option<Session>,
    missing_resource: Option<Resource>,
}

struct Session {
    context: Context,
    /// The position in the images of the last sample
    position: aom_codec_iter_t,
}

impl AomDecoder {
    pub fn new(layers: Layers) -> Self {
        Self {
            layers,
            session: None,
            missing_resource: None,
        }
    }

    /// Returns `Err(None)` if there is no other image, but also no error of libaom.
    ///
    /// # Safety
    ///
    /// The data of the sample must be valid as long as the decoder.
    unsafe fn next_image(
        &mut self,
        sample: &Sample,
        limits: &Limits,
    ) -> Result<&aom_image_t, Option<Failure>> {
        let session = match &mut self.session {
            Some(session) => session,
            None => self.session.insert(Session::open(self.layers, limits)?),
        };
        // The last sample can have more images than those that the caller got.
        let mut spatial_id = None;
        let mut is_decoded = false;
        let image = loop {
            match session.get_image() {
                Some(image) => {
                    // SAFETY: the image is valid until the context decodes another sample or
                    // returns the next image.
                    let image_id = unsafe { image.as_ref() }.spatial_id;
                    if spatial_id.is_none_or(|id| i32::from(id) == image_id) {
                        break image;
                    }
                }
                // C returns the last image again if it is for alpha. But libaom may have used
                // its memory for another image that is not shown, or may have freed it.
                None if is_decoded => return Err(None),
                None => {
                    // SAFETY: the caller guarantees it.
                    unsafe { session.decode(sample.data.as_slice())? };
                    spatial_id = sample.spatial_id;
                    is_decoded = true;
                }
            }
        };
        // SAFETY: as above. The result borrows the decoder.
        Ok(unsafe { image.as_ref() })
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
        // SAFETY: the caller guarantees it.
        let result = unsafe { self.next_image(sample, limits) };
        let failure = match result {
            Ok(image) => return codec_image(image).ok_or(DecodeError::Failed),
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
    if failure.code == AOM_CODEC_MEM_ERROR {
        Some(Resource::Memory)
    } else if failure.message.ends_with("thread creation failed") {
        // libaom has no code for this error.
        Some(Resource::Threads)
    } else {
        None
    }
}

impl Session {
    fn open(layers: Layers, limits: &Limits) -> Result<Self, Failure> {
        let configuration = aom_codec_dec_cfg_t {
            threads: limits.max_threads as u32,
            w: 0,
            h: 0,
            allow_lowbitdepth: 1,
        };
        // SAFETY: zeros are valid for a context without a codec, and libaom initializes it. It
        // copies the configuration.
        let mut context = unsafe {
            let mut context = mem::zeroed();
            let interface = aom_codec_av1_dx();
            let version = AOM_DECODER_ABI_VERSION;
            match aom_codec_dec_init_ver(&mut context, interface, &configuration, 0, version) {
                0 => Context(context),
                _ => return Err(Failure::new("aom_codec_dec_init()", &context)),
            }
        };
        if limits.size_limit != 0 {
            context.set(AOMD_SET_FRAME_SIZE_LIMIT, limits.size_limit as i32)?;
        }
        context.set(AV1D_SET_OUTPUT_ALL_LAYERS, layers.all.into())?;
        context.set(AV1D_SET_OPERATING_POINT, layers.operating_point.into())?;
        Ok(Self {
            context,
            position: ptr::null(),
        })
    }

    /// # Safety
    ///
    /// The data must be valid as long as the context.
    unsafe fn decode(&mut self, data: &[u8]) -> Result<(), Failure> {
        self.position = ptr::null();
        let context = &mut self.context.0;
        // SAFETY: the context is valid. The caller guarantees the rest.
        let result =
            unsafe { aom_codec_decode(context, data.as_ptr(), data.len(), ptr::null_mut()) };
        self.context.check("aom_codec_decode()", result)
    }

    /// The next image of the last sample. It is valid until the next call of a function, but
    /// its planes are valid until the context decodes another sample or is dropped.
    fn get_image(&mut self) -> Option<NonNull<aom_image_t>> {
        // SAFETY: the context is valid, and the position belongs to its last sample.
        NonNull::new(unsafe { aom_codec_get_frame(&mut self.context.0, &mut self.position) })
    }
}

/// `None` if AV1 does not have the format.
fn codec_image(image: &aom_image_t) -> Option<CodecImage> {
    let format = match image.fmt & !AOM_IMG_FMT_HIGHBITDEPTH {
        AOM_IMG_FMT_I420 if image.monochrome != 0 => PixelFormat::Yuv400,
        AOM_IMG_FMT_I420 => PixelFormat::Yuv420,
        AOM_IMG_FMT_I422 => PixelFormat::Yuv422,
        AOM_IMG_FMT_I444 => PixelFormat::Yuv444,
        _ => return None,
    };
    let plane = |index: usize| {
        Some(CodecPlane {
            data: NonNull::new(image.planes[index])?,
            row_bytes: image.stride[index] as u32,
        })
    };
    Some(CodecImage {
        header: Header {
            width: image.d_w,
            height: image.d_h,
            depth: image.bit_depth,
            format,
            chroma_sample_position: ChromaSamplePosition::from_code(image.csp),
            is_premultiplied: false,
            color: Nclx {
                primaries: ColorPrimaries(image.cp as u16),
                transfer: TransferCharacteristics(image.tc as u16),
                matrix: MatrixCoefficients(image.mc as u16),
                range: match image.range {
                    AOM_CR_STUDIO_RANGE => YuvRange::Limited,
                    _ => YuvRange::Full,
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
            (AOM_CODEC_MEM_ERROR, "Failed", Some(Resource::Memory)),
            (
                1,
                "Tile decoder thread creation failed",
                Some(Resource::Threads),
            ),
            (1, "Failed", None),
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
