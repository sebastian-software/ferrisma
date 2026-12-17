//! Codec-independent description of the samples emitted by a decoder.
//!
//! This records provenance and alpha semantics, not an implicit color-space
//! conversion. Unknown metadata must never silently become sRGB. ICC bytes are
//! reference counted so a graph can share the exact profile across nodes.

use std::sync::Arc;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum ColorEncoding {
    Unspecified,
    Icc(Arc<[u8]>),
    Cicp([u8; 4]),
    IccAndCicp { icc: Arc<[u8]>, cicp: [u8; 4] },
}

impl ColorEncoding {
    /// The planner owns color classification; a profile is never discarded
    /// merely because a second CICP hint resembles sRGB.
    pub(crate) fn linear_srgb_readiness(&self) -> crate::color_contract::LinearSrgbReadiness {
        crate::color_contract::plan_to_linear_srgb(self)
    }

    pub(crate) fn from_metadata(icc: Option<&[u8]>, cicp: Option<[u8; 4]>) -> Self {
        match (icc, cicp) {
            (Some(icc), Some(cicp)) => Self::IccAndCicp {
                icc: Arc::from(icc),
                cicp,
            },
            (Some(icc), None) => Self::Icc(Arc::from(icc)),
            (None, Some(cicp)) => Self::Cicp(cicp),
            (None, None) => Self::Unspecified,
        }
    }
}

/// Association modes reserved for future alpha-capable codec adapters.
#[allow(dead_code)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AlphaMode {
    Opaque,
    // `Unspecified` (an alpha channel whose association was not
    // established) was produced only by the jxl-oxide reader, removed from
    // the runtime on 2026-11-15; no reader produces it, so it was removed
    // with the premultiplied-alpha decision of that day (ADR-0043).
    Straight,
    Premultiplied,
}

impl AlphaMode {
    /// Straight alpha for layouts with an alpha channel, opaque otherwise.
    #[cfg_attr(
        not(any(
            feature = "jpeg-read",
            feature = "webp-read",
            feature = "jpeg-xl-read",
            feature = "avif-read"
        )),
        allow(dead_code, reason = "used by codec decoder adapters")
    )]
    pub(crate) const fn for_layout(layout: crate::surface::ChannelLayout) -> Self {
        if layout.has_alpha() {
            Self::Straight
        } else {
            Self::Opaque
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ImageSemantics {
    pub color: ColorEncoding,
    pub alpha: AlphaMode,
}

impl ImageSemantics {
    #[cfg_attr(
        not(test),
        allow(dead_code, reason = "used by test-only architecture experiments")
    )]
    pub(crate) fn unspecified_opaque() -> Self {
        Self {
            color: ColorEncoding::Unspecified,
            alpha: AlphaMode::Opaque,
        }
    }
}
