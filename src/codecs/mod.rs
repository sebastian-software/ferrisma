//! Optional read-only codec adapters; no codec depends on the graph itself.
#[cfg(any(feature = "jpeg-read", feature = "webp-read"))]
mod exif;
#[cfg(feature = "jpeg-read")]
pub(crate) mod jpeg;
#[cfg(feature = "jpeg-xl-read")]
pub(crate) mod jxl;
#[cfg(feature = "jpeg-xl-read")]
mod jxl_container;
pub(crate) mod memory;

#[cfg(feature = "avif-read")]
pub(crate) mod avif;
#[cfg(feature = "avif-read")]
mod avif_meta;
#[cfg(feature = "webp-read")]
pub(crate) mod webp;

#[cfg(test)]
#[cfg(any(
    feature = "jpeg-read",
    feature = "webp-read",
    feature = "jpeg-xl-read",
    feature = "avif-read"
))]
mod tests {
    use crate::error::Error;
    use crate::pipeline::{
        EncodeError, EncodeRequest, EncodedImage, EncoderBackend, ImageFormat, InputProfilePolicy,
        OutputFormat, OutputGeometry, OutputSettings, ProcessingError, ProcessingErrorKind,
        RowEncoder, Threads, TransformOptions, transcode_with,
    };

    struct Discard;
    struct DiscardRows;

    impl EncoderBackend for Discard {
        fn format(&self) -> OutputFormat {
            OutputFormat::WebP
        }
        fn name(&self) -> &'static str {
            "test-resource-parity"
        }
        fn begin(&self, _: &EncodeRequest) -> Result<Box<dyn RowEncoder + '_>, EncodeError> {
            Ok(Box::new(DiscardRows))
        }
    }

    impl RowEncoder for DiscardRows {
        fn write_row(&mut self, _: u32, _: &[u8]) -> Result<(), EncodeError> {
            Ok(())
        }
        fn finish(self: Box<Self>) -> Result<EncodedImage, EncodeError> {
            Ok(EncodedImage::new(OutputFormat::WebP, Vec::new(), 0, false))
        }
    }

    /// Cross-format resource-failure parity (#491, #541, ADR-0042 D3, ADR-0043 D3):
    /// every compiled adapter maps both codec allocation failure and worker
    /// thread-spawn failure to `ResourceExhausted` with `refusal_reason() == None`,
    /// and every format reports an injected engine worker thread-spawn failure
    /// identically through `transcode_with`.
    #[test]
    fn resource_failure_parity_across_adapters() {
        let mut cases: Vec<(&str, Error)> = Vec::new();
        #[cfg(feature = "jpeg-read")]
        {
            cases.push((
                "jpeg allocation",
                super::jpeg::map_jpeg_error(::jpeg::decode::Error::Library(
                    ::jpeg::decode::Message {
                        code: ::jpeg::jerror::J_MESSAGE_CODE::JERR_OUT_OF_MEMORY,
                        text: "Insufficient memory".to_owned(),
                    },
                )),
            ));
            cases.push((
                "jpeg thread spawn",
                super::jpeg::map_jpeg_error(::jpeg::decode::Error::ThreadSpawn),
            ));
        }
        #[cfg(feature = "webp-read")]
        {
            // libwebp uses `VP8_STATUS_OUT_OF_MEMORY` for both allocation
            // failures and worker thread creation failures (ADR-0042 D3).
            cases.push((
                "webp allocation / thread spawn",
                super::webp::decode_error(::webp::api::decode::DecodeError::OutOfMemory),
            ));
        }
        #[cfg(feature = "jpeg-xl-read")]
        {
            cases.push((
                "jxl allocation",
                super::jxl::map_error(ferrisma_jxl_decoder::Error::Allocation),
            ));
            cases.push((
                "jxl thread spawn",
                super::jxl::map_error(ferrisma_jxl_decoder::Error::ThreadSpawn),
            ));
        }
        #[cfg(feature = "avif-read")]
        {
            cases.push((
                "avif allocation",
                super::avif::bridge_error(ferrisma_avif_read::ReadError::Allocation),
            ));
            cases.push((
                "avif thread spawn",
                super::avif::bridge_error(ferrisma_avif_read::ReadError::ThreadSpawn),
            ));
        }
        assert_ne!(cases.len(), 0);
        for (label, err) in cases {
            let public = ProcessingError::from(err);
            assert_eq!(
                (public.kind(), public.refusal_reason()),
                (ProcessingErrorKind::ResourceExhausted, None),
                "{label}"
            );
        }

        // End-to-end thread-spawn failure through `transcode_with` via the
        // crate-internal worker-spawn fault hook (`src/thread_spawn.rs`),
        // triggered identically across every compiled format by parallel
        // resampling at >= 2 transform threads on inputs with height >= 64
        // (`fast_execute::PARALLEL_MIN_ROWS`).
        let inputs: Vec<(&str, ImageFormat, &[u8])> = vec![
            #[cfg(feature = "jpeg-read")]
            (
                "paris-420.jpg",
                ImageFormat::Jpeg,
                include_bytes!("../../tests/fixtures/decoder-work/paris-420.jpg"),
            ),
            #[cfg(feature = "webp-read")]
            (
                "reference-lossy.webp",
                ImageFormat::WebP,
                include_bytes!("../../tests/fixtures/webp/reference-lossy.webp"),
            ),
            #[cfg(feature = "jpeg-xl-read")]
            (
                "rgb-300x260.jxl",
                ImageFormat::JpegXl,
                include_bytes!("../../tests/fixtures/jxl-lossless/rgb-300x260.jxl"),
            ),
            #[cfg(feature = "avif-read")]
            (
                "colors_sdr_srgb.avif",
                ImageFormat::Avif,
                include_bytes!(
                    "../../codecs/libavif-rs/upstream/libavif/tests/data/colors_sdr_srgb.avif"
                ),
            ),
        ];
        let options = TransformOptions::new(OutputGeometry::Exact {
            width: 64,
            height: 64,
        })
        .with_output(OutputSettings::default_for(OutputFormat::WebP))
        .with_profile_policy(InputProfilePolicy::AssumeSrgbIfMissing)
        .with_transform_threads(Threads::Count(std::num::NonZeroUsize::new(2).unwrap()));
        for (name, format, bytes) in inputs {
            let _guard = crate::thread_spawn::fail_after(0);
            let error = transcode_with(bytes, format, &options, &Discard)
                .expect_err("injected thread spawn failure must fail closed");
            assert_eq!(
                (error.kind(), error.refusal_reason()),
                (ProcessingErrorKind::ResourceExhausted, None),
                "{name} ({format:?})"
            );
        }
    }
}
