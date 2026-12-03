//! A mechanical Rust port of libwebp v1.6.0, the WebP reference implementation.
//!
//! The modules mirror the upstream source tree: one module per upstream C file,
//! with the same name, and translated functions carry `// upstream:` references
//! to the C function they translate. See `docs/PORTING.md` for the porting
//! contract; a module that holds only its provenance header has not been
//! ported yet, and each module's documentation names its deviations from
//! upstream.
//!
//! Ordinary builds compile and link no C. The safe Rust API in [`api`] wraps
//! the translation for Rust callers (ADR 0006). `unsafe` code is confined to
//! the SIMD modules of ADR 0008 (ADR 0005); the C ABI of the public headers,
//! which only the upstream test harnesses use, is the separate crate in `abi/`
//! (ADR 0004).

#![deny(unsafe_code)]
#![warn(clippy::all, clippy::pedantic)]

pub mod api;
pub mod dec;
pub mod demux;
pub mod dsp;
pub mod enc;
pub mod mux;
pub mod sharpyuv;
pub mod utils;
pub mod webp;

/// The crate-private items that the C ABI crate (`abi/`, ADR 0004) needs to
/// lend caller memory to the translation, to read its state back and to
/// rebuild the demuxer's iterators from their C mirrors. Compiled only with
/// the `abi-internals` feature, which only that crate enables; not part of the
/// API, and without a compatibility promise. Each function forwards to the
/// crate-private item it names.
#[cfg(feature = "abi-internals")]
#[doc(hidden)]
pub mod abi_internals {
    use crate::dec::idec_dec::WebPIDecoder;
    use crate::demux::anim_decode::WebPAnimDecoder;
    use crate::demux::demux::WebPDemuxer;
    use crate::mux::anim_encode::WebPAnimEncoder;
    use crate::webp::decode::WebPDecBuffer;
    use crate::webp::demux::{WebPChunkIterator, WebPIterator};
    use crate::webp::mux_types::{WebPData, WebPMuxAnimBlend, WebPMuxAnimDispose};

    /// `WebPIDecoder::has_user_output`.
    #[must_use]
    pub fn idec_has_user_output(idec: &WebPIDecoder<'_, '_>) -> bool {
        idec.has_user_output()
    }

    /// `WebPIDecoder::own_output_mut`.
    pub fn idec_own_output_mut<'i, 'b>(
        idec: &'i mut WebPIDecoder<'_, 'b>,
    ) -> &'i mut WebPDecBuffer<'b> {
        idec.own_output_mut()
    }

    /// `WebPIDecoder::was_slow`.
    #[must_use]
    pub fn idec_was_slow(idec: &WebPIDecoder<'_, '_>) -> bool {
        idec.was_slow()
    }

    /// `WebPIDecoder::caller_output_mut`.
    pub fn idec_caller_output_mut<'i, 'b>(
        idec: &'i mut WebPIDecoder<'_, 'b>,
    ) -> Option<&'i mut WebPDecBuffer<'b>> {
        idec.caller_output_mut()
    }

    /// `WebPDemuxer::input`.
    #[must_use]
    pub fn demuxer_input<'a>(dmux: &WebPDemuxer<'a>) -> &'a [u8] {
        dmux.input()
    }

    /// A zeroed `WebPIterator` over `dmux`, its crate-private field.
    #[must_use]
    pub fn iterator<'d>(dmux: &'d WebPDemuxer<'d>) -> WebPIterator<'d> {
        WebPIterator {
            frame_num: 0,
            num_frames: 0,
            x_offset: 0,
            y_offset: 0,
            width: 0,
            height: 0,
            duration: 0,
            dispose_method: WebPMuxAnimDispose::default(),
            complete: 0,
            fragment: WebPData::default(),
            has_alpha: 0,
            blend_method: WebPMuxAnimBlend::default(),
            pad: [0; 2],
            dmux,
        }
    }

    /// A zeroed `WebPChunkIterator` over `dmux` with the tag `fourcc`, its
    /// crate-private fields.
    #[must_use]
    pub fn chunk_iterator<'d>(dmux: &'d WebPDemuxer<'d>, fourcc: [u8; 4]) -> WebPChunkIterator<'d> {
        WebPChunkIterator {
            chunk_num: 0,
            num_chunks: 0,
            chunk: WebPData::default(),
            pad: [0; 6],
            dmux,
            fourcc,
        }
    }

    /// `WebPAnimDecoder::canvas_mut`.
    pub fn anim_decoder_canvas_mut<'d>(dec: &'d mut WebPAnimDecoder<'_>) -> &'d mut [u8] {
        dec.canvas_mut()
    }

    /// `mux::anim_encode::mark_error`.
    pub fn anim_encoder_mark_error(enc: &mut WebPAnimEncoder<'_>, str: &str) {
        crate::mux::anim_encode::mark_error(enc, str);
    }
}
