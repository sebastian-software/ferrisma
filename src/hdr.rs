//! Explicit, opt-in HDR (BT.2100 PQ and HLG) handling: both HDR-to-HDR
//! linear-light preservation ([`HdrPolicy::Preserve`]) and HDR-to-SDR tone
//! mapping ([`HdrPolicy::ToneMapToSdr`]) with ITU-R BT.2408 reference white
//! (ADR-0047, issue #28).
//!
//! By default (`HdrPolicy::Refuse`), Ferrisma refuses PQ (H.273 transfer 16)
//! and HLG (H.273 transfer 18) inputs with [`RefusalReason::HdrTransfer`] so
//! dynamic range is never discarded silently (ADR-0016 rule 7, ADR-0042).
//!
//! - Under [`HdrPolicy::Preserve`], supported typed HDR inputs (full-range RGB
//!   or gray with BT.709/sRGB, Display P3, or BT.2020 D65 primaries and PQ or
//!   HLG transfer) decode into optical linear light in their native primaries
//!   via [`HdrLinearSource`], resample in linear light with premultiplied
//!   straight alpha, and re-encode with the exact same PQ/HLG transfer and
//!   primaries at 10+ bits into AVIF or JPEG XL. SDR-only or 8-bit outputs are
//!   refused explicitly.
//! - Under [`HdrPolicy::ToneMapToSdr`], supported typed HDR inputs stream row
//!   by row through [`HdrToneMapSource`] (or deferred [`RowConversion`] on
//!   parallel workers) into diffuse-white-relative linear-light sRGB
//!   (`[1, 8, 0, 1]`), recording [`Discarded::HdrDynamicRange`] and
//!   [`ProcessingReport::hdr_tone_mapping`] in the processing report.

use std::sync::{Arc, OnceLock};

use ferrisma_kernels::{KernelError, Kernels};

use crate::color::AlphaMode;
use crate::decoder::{
    ChannelLayout, DecodeReport, DecodeSource, DecodedRow, DecoderInfo, RowConversion, SampleType,
};
use crate::error::Error;
use crate::geometry::Rect;
use crate::memory::MemoryBudget;
use crate::output_depth::max_code;
use crate::pipeline::{OutputFormat, ProcessingError, ProcessingErrorKind};
use crate::working_color::{display_p3_linear_to_srgb_linear, xyz_d65_to_srgb_linear};

// ---------------------------------------------------------------------------
// Public HDR policy and report types (ADR-0040 style, ADR-0047).
// ---------------------------------------------------------------------------

/// Tone-mapping operator applied when converting HDR (PQ/HLG) inputs into the
/// engine's diffuse-white-relative SDR linear-light sRGB working space
/// (ADR-0047).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ToneMapOperator {
    /// ITU-R BT.2390 / BT.2408 Hermite roll-off spline EETF in perceptual PQ
    /// space (default). Preserves shadows and midtones 1:1 below the knee and
    /// smoothly compresses highlights up to `source_peak_nits` into SDR peak
    /// (`1.0` linear at `reference_white_nits`).
    #[default]
    Bt2408Eetf,
    /// Extended Reinhard luminance roll-off
    /// `L * (1 + L / L_max^2) / (1 + L)` in diffuse-white-relative linear
    /// light, mapping `source_peak_nits` smoothly to `1.0`.
    Reinhard,
    /// John Hable (Uncharted 2) filmic shoulder curve normalized by
    /// `source_peak_nits / reference_white_nits` so source peak maps to `1.0`.
    Hable,
}

/// How HLG (ITU-R BT.2100 / ARIB STD-B67, transfer 18) inputs are interpreted
/// before SDR tone mapping (ADR-0047).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum HlgReferenceMode {
    /// Display-referred HLG (default, ITU-R BT.2100-2 Table 5 & Note 5f):
    /// applies the BT.2100 inverse OETF followed by the scene-to-display OOTF
    /// `F_c = L_W * Y_S^(gamma - 1) * E_c` with
    /// `gamma = 1.2 * 1.111^(log2(L_W / 1000))` at `L_W = source_peak_nits`
    /// (default `1000.0` cd/m², mapping 75% HLG diffuse white to `203.15` cd/m²).
    #[default]
    DisplayReferred,
    /// Scene-referred HLG (ITU-R BT.2100 inverse OETF only, no display OOTF):
    /// keeps scene linear light proportional to `E` (`gamma = 1.0`), anchored
    /// so 75% HLG scene diffuse white (`hlg_inverse_oetf(0.75) ≈ 0.26496`)
    /// maps to `reference_white_nits` (default `203.0` cd/m²), giving a
    /// natural scene peak of `reference_white_nits / hlg_inverse_oetf(0.75)`
    /// (~`766.15` cd/m² at 203 nits) unless `source_peak_nits` overrides it.
    SceneReferred,
}

/// Parameters controlling opt-in HDR-to-SDR tone mapping
/// ([`HdrPolicy::ToneMapToSdr`], ADR-0047).
///
/// ```
/// use ferrisma::pipeline::{HdrPolicy, HdrToneMapOptions, HlgReferenceMode, ToneMapOperator};
///
/// let opts = HdrToneMapOptions::default()
///     .with_reference_white_nits(203.0)
///     .with_source_peak_nits(Some(1000.0))
///     .with_operator(ToneMapOperator::Bt2408Eetf)
///     .with_hlg_mode(HlgReferenceMode::DisplayReferred);
/// assert_eq!(opts.reference_white_nits(), 203.0);
/// assert_eq!(opts.source_peak_nits(), Some(1000.0));
/// assert_eq!(opts.operator(), ToneMapOperator::Bt2408Eetf);
/// assert_eq!(opts.hlg_mode(), HlgReferenceMode::DisplayReferred);
/// let _policy = HdrPolicy::ToneMapToSdr(opts);
/// ```
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct HdrToneMapOptions {
    reference_white_nits: f32,
    source_peak_nits: Option<f32>,
    operator: ToneMapOperator,
    hlg_mode: HlgReferenceMode,
}

impl HdrToneMapOptions {
    /// ITU-R BT.2408 reference diffuse white luminance in cd/m² (nits).
    pub const DEFAULT_REFERENCE_WHITE_NITS: f32 = 203.0;
    /// Nominal mastering/reference display peak luminance in cd/m² (nits) used
    /// when [`Self::source_peak_nits`] is `None` (ITU-R BT.2100 / BT.2408).
    pub const DEFAULT_SOURCE_PEAK_NITS: f32 = 1000.0;
    /// Smallest admitted [`Self::reference_white_nits`] in cd/m².
    pub const MIN_REFERENCE_WHITE_NITS: f32 = 10.0;
    /// Largest admitted [`Self::reference_white_nits`] in cd/m².
    pub const MAX_REFERENCE_WHITE_NITS: f32 = 10_000.0;
    /// Largest admitted [`Self::source_peak_nits`] in cd/m² (ST 2084 ceiling).
    pub const MAX_SOURCE_PEAK_NITS: f32 = 10_000.0;

    /// Diffuse / reference white luminance in cd/m² (default `203.0`, ITU-R
    /// BT.2408). Admitted: `10.0..=10_000.0`, finite.
    #[must_use]
    pub fn reference_white_nits(&self) -> f32 {
        self.reference_white_nits
    }

    /// The same options with another [`Self::reference_white_nits`].
    #[must_use]
    pub fn with_reference_white_nits(mut self, reference_white_nits: f32) -> Self {
        self.reference_white_nits = reference_white_nits;
        self
    }

    /// Explicit source peak luminance in cd/m², or `None` (the default) to use
    /// the ITU-R BT.2408 nominal peak (`1000.0` cd/m², raised to
    /// `reference_white_nits` if diffuse white exceeds 1000 cd/m²). When set,
    /// must be finite and within `reference_white_nits..=10_000.0`.
    #[must_use]
    pub fn source_peak_nits(&self) -> Option<f32> {
        self.source_peak_nits
    }

    /// The same options with another [`Self::source_peak_nits`].
    #[must_use]
    pub fn with_source_peak_nits(mut self, source_peak_nits: Option<f32>) -> Self {
        self.source_peak_nits = source_peak_nits;
        self
    }

    /// Tone-mapping operator; default [`ToneMapOperator::Bt2408Eetf`].
    #[must_use]
    pub fn operator(&self) -> ToneMapOperator {
        self.operator
    }

    /// The same options with another [`Self::operator`].
    #[must_use]
    pub fn with_operator(mut self, operator: ToneMapOperator) -> Self {
        self.operator = operator;
        self
    }

    /// How HLG inputs are interpreted before SDR tone mapping; default
    /// [`HlgReferenceMode::DisplayReferred`].
    #[must_use]
    pub fn hlg_mode(&self) -> HlgReferenceMode {
        self.hlg_mode
    }

    /// The same options with another [`Self::hlg_mode`].
    #[must_use]
    pub fn with_hlg_mode(mut self, hlg_mode: HlgReferenceMode) -> Self {
        self.hlg_mode = hlg_mode;
        self
    }

    /// Effective source peak luminance in cd/m² after resolving `None` for
    /// `transfer`.
    pub(crate) fn resolved_source_peak_nits_for(&self, transfer: HdrTransfer) -> f32 {
        if let Some(peak) = self.source_peak_nits {
            return peak;
        }
        if transfer == HdrTransfer::Hlg && self.hlg_mode == HlgReferenceMode::SceneReferred {
            let natural = f64::from(self.reference_white_nits) / hlg_inverse_oetf(0.75);
            #[allow(clippy::cast_possible_truncation)]
            return (natural as f32).clamp(self.reference_white_nits, Self::MAX_SOURCE_PEAK_NITS);
        }
        Self::DEFAULT_SOURCE_PEAK_NITS.max(self.reference_white_nits)
    }

    /// Validate option bounds before opening or decoding any input.
    pub(crate) fn validate(&self) -> Result<(), ProcessingError> {
        if !self.reference_white_nits.is_finite()
            || !(Self::MIN_REFERENCE_WHITE_NITS..=Self::MAX_REFERENCE_WHITE_NITS)
                .contains(&self.reference_white_nits)
        {
            return Err(ProcessingError::new(
                ProcessingErrorKind::InvalidOptions,
                format!(
                    "HDR reference_white_nits must be finite and within {}..={} cd/m^2",
                    Self::MIN_REFERENCE_WHITE_NITS,
                    Self::MAX_REFERENCE_WHITE_NITS
                ),
            ));
        }
        if let Some(peak) = self.source_peak_nits
            && (!peak.is_finite()
                || peak < self.reference_white_nits
                || peak > Self::MAX_SOURCE_PEAK_NITS)
        {
            return Err(ProcessingError::new(
                ProcessingErrorKind::InvalidOptions,
                format!(
                    "HDR source_peak_nits must be finite and within reference_white_nits ({})..={} cd/m^2",
                    self.reference_white_nits,
                    Self::MAX_SOURCE_PEAK_NITS
                ),
            ));
        }
        Ok(())
    }
}

impl Default for HdrToneMapOptions {
    /// ITU-R BT.2408 defaults: 203 cd/m² reference white, 1000 cd/m² nominal
    /// peak, display-referred HLG OOTF, and the BT.2390/BT.2408 Hermite EETF
    /// operator.
    fn default() -> Self {
        Self {
            reference_white_nits: Self::DEFAULT_REFERENCE_WHITE_NITS,
            source_peak_nits: None,
            operator: ToneMapOperator::Bt2408Eetf,
            hlg_mode: HlgReferenceMode::DisplayReferred,
        }
    }
}

/// How the pipeline handles HDR transfer functions (BT.2100 PQ and HLG)
/// (ADR-0047).
///
/// The default [`Self::Refuse`] fails closed with
/// [`RefusalReason::HdrTransfer`](crate::pipeline::RefusalReason::HdrTransfer)
/// so dynamic range is never silently discarded (ADR-0016 rule 7, ADR-0042).
///
/// ```
/// use ferrisma::pipeline::{HdrPolicy, HdrToneMapOptions};
///
/// assert_eq!(HdrPolicy::default(), HdrPolicy::Refuse);
/// assert_ne!(HdrPolicy::Preserve, HdrPolicy::Refuse);
/// let opt_in = HdrPolicy::ToneMapToSdr(HdrToneMapOptions::default());
/// assert!(matches!(opt_in, HdrPolicy::ToneMapToSdr(_)));
/// ```
#[derive(Clone, Copy, Debug, Default, PartialEq)]
#[non_exhaustive]
pub enum HdrPolicy {
    /// Refuse PQ and HLG inputs with
    /// [`RefusalReason::HdrTransfer`](crate::pipeline::RefusalReason::HdrTransfer)
    /// (default).
    #[default]
    Refuse,
    /// Preserve supported typed PQ (H.273 transfer 16) and HLG (H.273 transfer
    /// 18) inputs end-to-end as HDR output in formats that carry HDR signaling
    /// (AVIF 10/12-bit and JPEG XL 10–16-bit), resampling in optical linear
    /// light in the input's native primaries and writing the exact same
    /// primaries and transfer function.
    ///
    /// SDR-only outputs (WebP), 8/9-bit HDR requests, and external backends
    /// without HDR output support are refused explicitly with
    /// [`RefusalReason::HdrTransfer`](crate::pipeline::RefusalReason::HdrTransfer)
    /// rather than silently collapsing HDR into SDR (ADR-0042, ADR-0043).
    /// SDR inputs pass through unaffected.
    Preserve,
    /// Explicitly tone-map supported typed PQ (H.273 transfer 16) and HLG
    /// (H.273 transfer 18) inputs into the engine's linear-light sRGB working
    /// space, recording [`Discarded::HdrDynamicRange`](crate::pipeline::Discarded::HdrDynamicRange)
    /// and [`ProcessingReport::hdr_tone_mapping`](crate::pipeline::ProcessingReport::hdr_tone_mapping).
    ToneMapToSdr(HdrToneMapOptions),
}

impl HdrPolicy {
    /// Validate policy parameters before opening or decoding any input.
    pub(crate) fn validate(&self) -> Result<(), ProcessingError> {
        match self {
            Self::Refuse | Self::Preserve => Ok(()),
            Self::ToneMapToSdr(opts) => opts.validate(),
        }
    }

    /// True when the policy admits supported typed HDR inputs (either for
    /// pass-through preservation or SDR tone mapping).
    pub(crate) fn allows_hdr_input(self) -> bool {
        !matches!(self, Self::Refuse)
    }
}

/// Content Light Level Information (`clli`, CTA-861.3 / ISO/IEC 23000-22) in
/// cd/m² (nits).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct HdrContentLightLevel {
    /// Maximum Content Light Level (`MaxCLL`), cd/m².
    pub max_cll: u16,
    /// Maximum Frame-Average Light Level (`MaxFALL` / `maxPALL`), cd/m².
    pub max_fall: u16,
}

/// Observation recorded in [`ProcessingReport::hdr_output`](crate::pipeline::ProcessingReport::hdr_output)
/// whenever [`HdrPolicy::Preserve`] wrote an HDR output (ADR-0047).
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct HdrOutputReport {
    /// Preserved HDR transfer function written to the output.
    pub transfer: HdrTransfer,
    /// Preserved D65 RGB primaries written to the output.
    pub primaries: HdrPrimaries,
    /// Content Light Level Information (`clli`) carried into the output when
    /// supported by both input and output (AVIF-to-AVIF).
    pub clli: Option<HdrContentLightLevel>,
    /// JPEG XL `intensity_target` in cd/m² signaled on the output when writing
    /// HDR JPEG XL.
    pub intensity_target_nits: Option<f32>,
}

/// The HDR transfer function decoded from an input (ADR-0047).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum HdrTransfer {
    /// SMPTE ST 2084 / ITU-R BT.2100 Perceptual Quantizer (H.273 transfer 16).
    Pq,
    /// ARIB STD-B67 / ITU-R BT.2100 Hybrid Log-Gamma (H.273 transfer 18).
    Hlg,
}

impl HdrTransfer {
    /// ISO/IEC 23091-2 (H.273) transfer characteristics code point.
    #[cfg_attr(
        all(
            not(test),
            not(any(
                feature = "avif-write",
                feature = "jpeg-xl-write",
                feature = "png-write"
            ))
        ),
        allow(dead_code, reason = "used by HDR-capable encoder adapters")
    )]
    pub(crate) const fn h273(self) -> u16 {
        match self {
            Self::Pq => 16,
            Self::Hlg => 18,
        }
    }
}

/// The D65 RGB color primaries decoded from an HDR input (ADR-0047).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum HdrPrimaries {
    /// ITU-R BT.709 / sRGB primaries, D65 white point (H.273 primaries 1).
    Srgb,
    /// Display P3 primaries, D65 white point (H.273 primaries 12).
    DisplayP3,
    /// ITU-R BT.2020 / BT.2100 primaries, D65 white point (H.273 primaries 9).
    Bt2020,
}

impl HdrPrimaries {
    /// ISO/IEC 23091-2 (H.273) colour primaries code point.
    #[cfg_attr(
        all(
            not(test),
            not(any(
                feature = "avif-write",
                feature = "jpeg-xl-write",
                feature = "png-write"
            ))
        ),
        allow(dead_code, reason = "used by HDR-capable encoder adapters")
    )]
    pub(crate) const fn h273(self) -> u16 {
        match self {
            Self::Srgb => 1,
            Self::Bt2020 => 9,
            Self::DisplayP3 => 12,
        }
    }
}

/// Observation recorded in [`ProcessingReport::hdr_tone_mapping`](crate::pipeline::ProcessingReport::hdr_tone_mapping)
/// whenever HDR-to-SDR tone mapping ran for an input (ADR-0047).
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct HdrToneMappingReport {
    /// Source HDR transfer function that was decoded.
    pub transfer: HdrTransfer,
    /// Source RGB primaries converted into linear sRGB.
    pub primaries: HdrPrimaries,
    /// Tone-mapping operator applied.
    pub operator: ToneMapOperator,
    /// Reference diffuse white in cd/m² used for tone mapping.
    pub reference_white_nits: f32,
    /// Effective source peak luminance in cd/m² used for tone mapping.
    pub source_peak_nits: f32,
    /// HLG interpretation mode when `transfer == HdrTransfer::Hlg`; `None` for
    /// PQ inputs.
    pub hlg_mode: Option<HlgReferenceMode>,
}

/// HDR metadata inspected from a codec source before wrapping (ADR-0042,
/// ADR-0047).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct SourceHdrMetadata {
    /// Non-zero AVIF `clli` or PNG `cLLI` box/chunk on the primary item, if present.
    pub clli: Option<HdrContentLightLevel>,
    /// Mastering Display Colour Volume (`mdcv` / `mDCV`) property on a consumed item.
    pub has_mdcv: bool,
    /// Raw 24-byte PNG Third Edition `mDCV` payload when read from a PNG input,
    /// preserved verbatim on PNG-to-PNG HDR output (ADR-0050).
    pub mdcv_png: Option<[u8; 24]>,
    /// JPEG XL `JxlBasicInfo::intensity_target` in cd/m², if the input is JXL.
    pub jxl_intensity_target: Option<f32>,
}

/// Final output transfer encoding used by the executors (`fast_execute`,
/// `parallel_execute`, `quality_execute`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum OutputTransfer {
    /// Standard SDR sRGB OETF (H.273 transfer 13).
    #[default]
    Srgb,
    /// SMPTE ST 2084 PQ inverse EOTF (H.273 transfer 16, normalized to 10,000 cd/m²).
    Pq,
    /// ITU-R BT.2100 / ARIB STD-B67 HLG OETF (H.273 transfer 18, scene-referred).
    Hlg,
}

/// Preserved HDR output signaling passed to encoders (`LibavifBackend`,
/// `JxlSink`) under [`HdrPolicy::Preserve`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct HdrOutputSignal {
    pub primaries: HdrPrimaries,
    pub transfer: HdrTransfer,
    pub clli: Option<HdrContentLightLevel>,
    #[cfg_attr(
        not(feature = "png-write"),
        allow(dead_code, reason = "written by PngSink when png-write is enabled")
    )]
    pub mdcv_png: Option<[u8; 24]>,
    pub intensity_target_nits: Option<f32>,
}

impl HdrOutputSignal {
    pub(crate) fn output_transfer(self) -> OutputTransfer {
        match self.transfer {
            HdrTransfer::Pq => OutputTransfer::Pq,
            HdrTransfer::Hlg => OutputTransfer::Hlg,
        }
    }

    pub(crate) fn to_report(self) -> HdrOutputReport {
        HdrOutputReport {
            transfer: self.transfer,
            primaries: self.primaries,
            clli: self.clli,
            intensity_target_nits: self.intensity_target_nits,
        }
    }
}

/// Standard JPEG XL `intensity_target` in cd/m² for an HDR transfer per
/// ITU-R BT.2100 / SMPTE ST 2084 (`libjxl`'s `SetIntensityTarget`).
pub(crate) fn standard_jxl_intensity_target(transfer: HdrTransfer) -> f32 {
    match transfer {
        HdrTransfer::Pq => 10_000.0,
        HdrTransfer::Hlg => 1_000.0,
    }
}

/// Non-standard explicit HDR `intensity_target` on a JXL input (ignoring the
/// transfer's standard target and libjxl's 255-nit SDR default).
fn custom_jxl_intensity_target(metadata: SourceHdrMetadata, transfer: HdrTransfer) -> Option<f32> {
    let standard = standard_jxl_intensity_target(transfer);
    metadata.jxl_intensity_target.filter(|&t| {
        t.is_finite() && t > 0.0 && (t - standard).abs() > 0.5 && (t - 255.0).abs() > 0.5
    })
}

/// Resolve preserved HDR output signaling and whether any input HDR metadata
/// was discarded for `output_format` (ADR-0042, ADR-0047).
pub(crate) fn resolve_hdr_preserve_output(
    primaries: HdrPrimaries,
    transfer: HdrTransfer,
    metadata: SourceHdrMetadata,
    output_format: OutputFormat,
) -> (HdrOutputSignal, bool) {
    let custom_target = custom_jxl_intensity_target(metadata, transfer);
    match output_format {
        OutputFormat::Avif => {
            // AVIF carries `nclx` and `clli`; it cannot carry `mdcv` (not
            // exposed by libavif) or a custom JPEG XL `intensity_target`.
            let discard = metadata.has_mdcv || custom_target.is_some();
            (
                HdrOutputSignal {
                    primaries,
                    transfer,
                    clli: metadata.clli,
                    mdcv_png: None,
                    intensity_target_nits: None,
                },
                discard,
            )
        }
        OutputFormat::JpegXl => {
            // JPEG XL carries enum color encoding and `intensity_target`; it
            // has no `clli` or `mdcv` box.
            let target = custom_target.unwrap_or_else(|| standard_jxl_intensity_target(transfer));
            let discard = metadata.clli.is_some() || metadata.has_mdcv;
            (
                HdrOutputSignal {
                    primaries,
                    transfer,
                    clli: None,
                    mdcv_png: None,
                    intensity_target_nits: Some(target),
                },
                discard,
            )
        }
        OutputFormat::Png => {
            // PNG Third Edition carries `cICP`, `cLLI`, and `mDCV` (preserved
            // from PNG inputs; AVIF `mdcv` is opaque in libavif and reported as
            // discarded when dropped).
            let discard =
                (metadata.has_mdcv && metadata.mdcv_png.is_none()) || custom_target.is_some();
            (
                HdrOutputSignal {
                    primaries,
                    transfer,
                    clli: metadata.clli,
                    mdcv_png: metadata.mdcv_png,
                    intensity_target_nits: None,
                },
                discard,
            )
        }
        OutputFormat::WebP | OutputFormat::Jpeg => {
            // Unreachable when WebP/JPEG HDR Preserve is refused before execution, kept exhaustive.
            (
                HdrOutputSignal {
                    primaries,
                    transfer,
                    clli: None,
                    mdcv_png: None,
                    intensity_target_nits: None,
                },
                metadata.clli.is_some() || metadata.has_mdcv || custom_target.is_some(),
            )
        }
    }
}

/// True when any input HDR metadata (`clli`, `mdcv`, or non-standard HDR
/// `intensity_target`) is dropped by an SDR output (ADR-0042).
pub(crate) fn sdr_drops_hdr_metadata(
    metadata: SourceHdrMetadata,
    hdr_transfer: Option<HdrTransfer>,
) -> bool {
    let custom_target = hdr_transfer.and_then(|t| custom_jxl_intensity_target(metadata, t));
    metadata.clli.is_some() || metadata.has_mdcv || custom_target.is_some()
}

// ---------------------------------------------------------------------------
// CICP classification for supported typed HDR signals.
// ---------------------------------------------------------------------------

/// Classify an emitted full-range RGB/gray CICP tuple as a supported typed HDR
/// signal: primaries `1` (BT.709/sRGB), `9` (BT.2020/BT.2100), or `12`
/// (Display P3), transfer `16` (PQ) or `18` (HLG), identity matrix (`0`), full
/// range (`1`).
pub(crate) fn classify_hdr_cicp(cicp: [u8; 4]) -> Option<(HdrPrimaries, HdrTransfer)> {
    let [primaries, transfer, matrix, full_range] = cicp;
    if matrix != 0 || full_range != 1 {
        return None;
    }
    let primaries = match primaries {
        1 => HdrPrimaries::Srgb,
        9 => HdrPrimaries::Bt2020,
        12 => HdrPrimaries::DisplayP3,
        _ => return None,
    };
    let transfer = match transfer {
        16 => HdrTransfer::Pq,
        18 => HdrTransfer::Hlg,
        _ => return None,
    };
    Some((primaries, transfer))
}

/// True when `cicp` is a typed HDR signal supported by [`HdrToneMapSource`].
#[cfg(feature = "jpeg-xl-read")]
pub(crate) fn is_supported_hdr_cicp(cicp: [u8; 4]) -> bool {
    classify_hdr_cicp(cicp).is_some()
}

// ---------------------------------------------------------------------------
// Colorimetry: exact W3C CSS Color 4 / ITU-R BT.2020 rational matrices and
// CIE luminance weights (D65).
// ---------------------------------------------------------------------------

/// Exact W3C CSS Color 4 §19 ITU-R BT.2020 (D65) -> CIE XYZ (D65) rational
/// matrix, derived from BT.2020 primaries R(0.708, 0.292), G(0.170, 0.797),
/// B(0.131, 0.046) and D65 white (0.3127, 0.3290).
const BT2020_TO_XYZ_D65: [[f64; 3]; 3] = [
    [
        63_426_534.0 / 99_577_255.0,
        20_160_776.0 / 139_408_157.0,
        47_086_771.0 / 278_816_314.0,
    ],
    [
        26_158_966.0 / 99_577_255.0,
        472_592_308.0 / 697_040_785.0,
        8_267_143.0 / 139_408_157.0,
    ],
    [
        0.0,
        19_567_812.0 / 697_040_785.0,
        295_819_943.0 / 278_816_314.0,
    ],
];

/// CIE luminance (Y) weights for BT.709 / sRGB (W3C CSS Color 4 rational).
const SRGB_LUMA: [f64; 3] = [
    22_200_431.0 / 104_404_500.0,
    74_666_822.0 / 104_404_500.0,
    7_537_247.0 / 104_404_500.0,
];

/// CIE luminance (Y) weights for Display P3 (`P3_TO_XYZ_D65` row 1).
const P3_LUMA: [f64; 3] = [
    35_783.0 / 156_275.0,
    247_089.0 / 357_200.0,
    198_249.0 / 2_500_400.0,
];

/// CIE luminance (Y) weights for BT.2020 (`BT2020_TO_XYZ_D65` row 1).
const BT2020_LUMA: [f64; 3] = BT2020_TO_XYZ_D65[1];

fn luma_weights(primaries: HdrPrimaries) -> [f64; 3] {
    match primaries {
        HdrPrimaries::Srgb => SRGB_LUMA,
        HdrPrimaries::DisplayP3 => P3_LUMA,
        HdrPrimaries::Bt2020 => BT2020_LUMA,
    }
}

fn mat3_mul(matrix: [[f64; 3]; 3], rgb: [f64; 3]) -> [f64; 3] {
    matrix.map(|row| row[0].mul_add(rgb[0], row[1].mul_add(rgb[1], row[2] * rgb[2])))
}

/// Convert linear-light BT.2020 (D65) RGB to linear-light sRGB (D65) using the
/// exact two-step reference path (`BT2020_TO_XYZ_D65`, then `XYZ_D65_TO_SRGB`).
pub(crate) fn bt2020_linear_to_srgb_linear(linear_2020: [f64; 3]) -> [f64; 3] {
    let xyz = mat3_mul(BT2020_TO_XYZ_D65, linear_2020);
    xyz_d65_to_srgb_linear(xyz)
}

fn source_linear_to_srgb_linear(primaries: HdrPrimaries, rgb: [f64; 3]) -> [f64; 3] {
    match primaries {
        HdrPrimaries::Srgb => rgb,
        HdrPrimaries::DisplayP3 => display_p3_linear_to_srgb_linear(rgb),
        HdrPrimaries::Bt2020 => bt2020_linear_to_srgb_linear(rgb),
    }
}

// ---------------------------------------------------------------------------
// Transfer functions: SMPTE ST 2084 (PQ) and ARIB STD-B67 / BT.2100 (HLG).
// ---------------------------------------------------------------------------

const PQ_M1: f64 = 2610.0 / 16384.0;
const PQ_M2: f64 = (2523.0 / 4096.0) * 128.0;
const PQ_C1: f64 = 3424.0 / 4096.0;
const PQ_C2: f64 = (2413.0 / 4096.0) * 32.0;
const PQ_C3: f64 = (2392.0 / 4096.0) * 32.0;
const PQ_INV_M1: f64 = 1.0 / PQ_M1;
const PQ_INV_M2: f64 = 1.0 / PQ_M2;
const PQ_MAX_NITS: f64 = 10_000.0;

/// SMPTE ST 2084 / ITU-R BT.2100 PQ EOTF: maps encoded signal `E' in [0, 1]`
/// to absolute display luminance in cd/m² (`0.0..=10_000.0`). Finite inputs
/// slightly outside `[0, 1]` (such as lossy XYB overshoot) are clamped to the
/// physical ST 2084 domain `[0, 1]`.
pub(crate) fn pq_eotf_nits(encoded: f64) -> f64 {
    let e = encoded.clamp(0.0, 1.0);
    if e == 0.0 {
        return 0.0;
    }
    let p = e.powf(PQ_INV_M2);
    let num = (p - PQ_C1).max(0.0);
    let den = (PQ_C2 - PQ_C3 * p).max(f64::MIN_POSITIVE);
    PQ_MAX_NITS * (num / den).powf(PQ_INV_M1)
}

/// SMPTE ST 2084 / ITU-R BT.2100 inverse PQ EOTF: maps absolute luminance in
/// cd/m² (`0.0..=10_000.0`) to perceptual PQ code `E' in [0, 1]`.
pub(crate) fn pq_oetf_from_nits(nits: f64) -> f64 {
    let y = (nits / PQ_MAX_NITS).clamp(0.0, 1.0);
    if y == 0.0 {
        return 0.0;
    }
    let ym1 = y.powf(PQ_M1);
    ((PQ_C1 + PQ_C2 * ym1) / (1.0 + PQ_C3 * ym1)).powf(PQ_M2)
}

/// Normalized SMPTE ST 2084 PQ EOTF (`[0, 1] -> [0, 1]`, where `1.0` equals
/// `10_000.0` cd/m²), used for optical linear-light resampling under
/// [`HdrPolicy::Preserve`].
pub(crate) fn pq_eotf_unit(encoded: f64) -> f64 {
    pq_eotf_nits(encoded) / PQ_MAX_NITS
}

/// Normalized SMPTE ST 2084 inverse PQ EOTF (`[0, 1] -> [0, 1]`, where `1.0`
/// equals `10_000.0` cd/m²), exact inverse of [`pq_eotf_unit`].
pub(crate) fn pq_oetf_unit(linear: f64) -> f64 {
    pq_oetf_from_nits(linear * PQ_MAX_NITS)
}

const HLG_A: f64 = 0.178_832_77;
const HLG_B: f64 = 1.0 - 4.0 * HLG_A;
// Exact `0.5 - HLG_A * ln(4 * HLG_A)` from ITU-R BT.2100-2 Table 5.
const HLG_C: f64 = 0.559_910_729_529_562;

/// ITU-R BT.2100 / ARIB STD-B67 HLG inverse OETF: maps encoded signal
/// `E' in [0, 1]` to scene-referred linear light `E in [0, 1]`.
pub(crate) fn hlg_inverse_oetf(encoded: f64) -> f64 {
    let e = encoded.clamp(0.0, 1.0);
    if e <= 0.5 {
        (e * e) / 3.0
    } else {
        (((e - HLG_C) / HLG_A).exp() + HLG_B) / 12.0
    }
}

/// ITU-R BT.2100 / ARIB STD-B67 HLG OETF: maps scene-referred linear light
/// `E in [0, 1]` to encoded HLG signal `E' in [0, 1]`, exact inverse of
/// [`hlg_inverse_oetf`].
pub(crate) fn hlg_oetf(scene_linear: f64) -> f64 {
    let e = scene_linear.clamp(0.0, 1.0);
    if e <= 1.0 / 12.0 {
        (3.0 * e).sqrt()
    } else {
        (HLG_A * (12.0 * e - HLG_B).ln() + HLG_C).clamp(0.0, 1.0)
    }
}

/// Encode one normalized optical linear sample `[0, 1]` into an integer HDR
/// PQ or HLG codeword scaled to `0..=max` (`max = 2^depth - 1`), matching the
/// exact rounding convention of `working_color::encode_linear_srgb`.
pub(crate) fn encode_linear_hdr(
    linear: f64,
    transfer: HdrTransfer,
    max: u16,
) -> Result<u16, Error> {
    if !linear.is_finite() {
        return Err(Error::NonFinitePixelSample);
    }
    let encoded = match transfer {
        HdrTransfer::Pq => pq_oetf_unit(linear),
        HdrTransfer::Hlg => hlg_oetf(linear),
    };
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    Ok((encoded * f64::from(max)).round() as u16)
}

/// Pixels processed per stack-buffered SIMD chunk in HDR row decode, tone
/// mapping, and deep quantization (L1-resident with zero heap allocation).
const TRANSFER_CHUNK_PIXELS: usize = 64;

/// Largest unsigned magnitude bit pattern across `samples`. In IEEE-754
/// binary32, every finite sample has bits `< 0x7F80_0000` (`f32::INFINITY`).
/// Branchless so LLVM auto-vectorizes it with `umax`.
#[inline]
fn max_abs_bits(samples: &[f32]) -> u32 {
    let mut max_bits = 0_u32;
    for &sample in samples {
        max_bits = max_bits.max(sample.to_bits() & 0x7FFF_FFFF);
    }
    max_bits
}

fn kernel_error(error: KernelError) -> Error {
    match error {
        KernelError::NonFiniteSample => Error::NonFinitePixelSample,
        KernelError::UnsupportedLevel(_)
        | KernelError::InvalidTaps
        | KernelError::LengthMismatch => Error::PlanInvariant,
    }
}

/// Exact monotone threshold + IEEE-754 bit-prefix bucket encoder table for
/// 10-bit (`max = 1023`) and 12-bit (`max = 4095`) PQ and HLG output
/// quantization (issue #511).
///
/// Every finite `f32` produces the exact bit-identical `u16` code as
/// [`encode_linear_hdr`], using zero `powf` / `ln` calls at runtime.
struct HdrOutputTable {
    max: u16,
    shift: u32,
    base_bits: u32,
    bucket_code: Vec<u16>,
    /// `threshold[c]` is the smallest `f32` bit pattern in `0..=0x3F80_0000`
    /// whose reference `encode_linear_hdr` code is `>= c`; `threshold[0] = 0`,
    /// `threshold[max + 1] = u32::MAX`.
    threshold: Vec<u32>,
}

impl HdrOutputTable {
    /// Bit shift selecting ~7 mantissa bits per octave (`shift = 16`), giving
    /// 10–25 KiB L1-resident tables with max bucket span 1 (PQ 10-bit), 2
    /// (HLG 10-bit), 4 (PQ 12-bit), and 7 (HLG 12-bit).
    const SHIFT: u32 = 16;

    fn build(transfer: HdrTransfer, depth: u8) -> Self {
        let max = max_code(depth);
        let one_bits = 1.0_f32.to_bits();
        let reference = |bits: u32| -> u16 {
            let linear = f64::from(f32::from_bits(bits));
            let encoded = match transfer {
                HdrTransfer::Pq => pq_oetf_unit(linear),
                HdrTransfer::Hlg => hlg_oetf(linear),
            };
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            {
                (encoded * f64::from(max)).round() as u16
            }
        };

        let mut threshold = vec![0_u32; usize::from(max) + 2];
        threshold[usize::from(max) + 1] = u32::MAX;
        for code in 1..=max {
            // Seed from the analytical inverse at the exact half-code midpoint
            // `(code - 0.5) / max` and walk by 1 ULP to find the exact smallest
            // `f32` whose `f64` reference rounds to `>= code`.
            let mid = (f64::from(code) - 0.5) / f64::from(max);
            let approx = match transfer {
                HdrTransfer::Pq => pq_eotf_unit(mid),
                HdrTransfer::Hlg => hlg_inverse_oetf(mid),
            };
            #[allow(clippy::cast_possible_truncation)]
            let mut bits = (approx as f32).clamp(0.0, 1.0).to_bits();
            while bits > 0 && reference(bits - 1) >= code {
                bits -= 1;
            }
            while bits < one_bits && reference(bits) < code {
                bits += 1;
            }
            threshold[usize::from(code)] = bits;
        }

        let shift = Self::SHIFT;
        let base_bits = threshold[1] & !((1_u32 << shift) - 1);
        let num_buckets = usize::try_from(((one_bits - base_bits) >> shift) + 1)
            .expect("bucket count fits in usize");
        let mut bucket_code = Vec::with_capacity(num_buckets);
        let mut cur_code = 0_usize;
        for b in 0..num_buckets {
            let b_u32 = u32::try_from(b).expect("bucket index fits in u32");
            let edge_bits = base_bits + (b_u32 << shift);
            while edge_bits >= threshold[cur_code + 1] {
                cur_code += 1;
            }
            #[allow(clippy::cast_possible_truncation)]
            bucket_code.push(cur_code as u16);
        }

        Self {
            max,
            shift,
            base_bits,
            bucket_code,
            threshold,
        }
    }

    /// Encode one finite linear sample `value: f32` into the exact `u16` code
    /// matching [`encode_linear_hdr`]. Caller must reject non-finite values first.
    #[inline]
    fn encode(&self, value: f32) -> u16 {
        if value <= 0.0 {
            return 0;
        }
        if value >= 1.0 {
            return self.max;
        }
        let bits = value.to_bits();
        if bits < self.base_bits {
            return 0;
        }
        let bucket = ((bits - self.base_bits) >> self.shift) as usize;
        let mut code = usize::from(self.bucket_code[bucket]);
        while bits >= self.threshold[code + 1] {
            code += 1;
        }
        #[allow(clippy::cast_possible_truncation)]
        {
            code as u16
        }
    }
}

fn hdr_output_table(transfer: HdrTransfer, depth: u8) -> Option<&'static HdrOutputTable> {
    match (transfer, depth) {
        (HdrTransfer::Pq, 10) => {
            static TABLE: OnceLock<HdrOutputTable> = OnceLock::new();
            Some(TABLE.get_or_init(|| HdrOutputTable::build(HdrTransfer::Pq, 10)))
        }
        (HdrTransfer::Pq, 12) => {
            static TABLE: OnceLock<HdrOutputTable> = OnceLock::new();
            Some(TABLE.get_or_init(|| HdrOutputTable::build(HdrTransfer::Pq, 12)))
        }
        (HdrTransfer::Hlg, 10) => {
            static TABLE: OnceLock<HdrOutputTable> = OnceLock::new();
            Some(TABLE.get_or_init(|| HdrOutputTable::build(HdrTransfer::Hlg, 10)))
        }
        (HdrTransfer::Hlg, 12) => {
            static TABLE: OnceLock<HdrOutputTable> = OnceLock::new();
            Some(TABLE.get_or_init(|| HdrOutputTable::build(HdrTransfer::Hlg, 12)))
        }
        _ => None,
    }
}

fn hdr_u8_linear_f32_lut(transfer: HdrTransfer) -> &'static [f32; 256] {
    match transfer {
        HdrTransfer::Pq => {
            static LUT: OnceLock<[f32; 256]> = OnceLock::new();
            LUT.get_or_init(|| {
                std::array::from_fn(|i| {
                    #[allow(clippy::cast_possible_truncation)]
                    {
                        pq_eotf_unit(f64::from(u8::try_from(i).unwrap_or(u8::MAX)) / 255.0) as f32
                    }
                })
            })
        }
        HdrTransfer::Hlg => {
            static LUT: OnceLock<[f32; 256]> = OnceLock::new();
            LUT.get_or_init(|| {
                std::array::from_fn(|i| {
                    #[allow(clippy::cast_possible_truncation)]
                    {
                        hlg_inverse_oetf(f64::from(u8::try_from(i).unwrap_or(u8::MAX)) / 255.0)
                            as f32
                    }
                })
            })
        }
    }
}

fn hdr_u8_decode_f64_lut(transfer: HdrTransfer) -> &'static [f64; 256] {
    match transfer {
        HdrTransfer::Pq => {
            static LUT: OnceLock<[f64; 256]> = OnceLock::new();
            LUT.get_or_init(|| {
                std::array::from_fn(|i| {
                    pq_eotf_nits(f64::from(u8::try_from(i).unwrap_or(u8::MAX)) / 255.0)
                })
            })
        }
        HdrTransfer::Hlg => {
            static LUT: OnceLock<[f64; 256]> = OnceLock::new();
            LUT.get_or_init(|| {
                std::array::from_fn(|i| {
                    hlg_inverse_oetf(f64::from(u8::try_from(i).unwrap_or(u8::MAX)) / 255.0)
                })
            })
        }
    }
}

/// Quantize one row of filtered premultiplied linear HDR samples (`f32` RGBA)
/// into straight-alpha `u16` PQ or HLG codewords at `depth` bits (`10..=16`).
///
/// Uses L1-resident exact monotone threshold tables for 10-bit and 12-bit
/// outputs and `ferrisma_kernels::{linear_to_pq_u16, linear_to_hlg_u16}`
/// (`LanesF64` SIMD with exact half-code tie refinement) for 11-bit and
/// 13–16-bit outputs, guaranteeing bit-identical codes to [`encode_linear_hdr`]
/// for every finite `f32`.
#[allow(clippy::too_many_lines)]
pub(crate) fn quantize_row_hdr<const C: usize>(
    acc: &[f32],
    output: &mut [u16],
    depth: u8,
    transfer: HdrTransfer,
    kernels: &Kernels,
) -> Result<(), Error> {
    if max_abs_bits(acc) >= 0x7F80_0000 {
        return Err(Error::NonFinitePixelSample);
    }
    let max = max_code(depth);
    let scale = f32::from(max);
    let in_pixels = acc.as_chunks::<4>().0;
    let out_pixels = output.as_chunks_mut::<4>().0;

    if let Some(table) = hdr_output_table(transfer, depth) {
        if C == 3 {
            for (pixel, rgba) in in_pixels.iter().zip(out_pixels.iter_mut()) {
                *rgba = [
                    table.encode(pixel[0]),
                    table.encode(pixel[1]),
                    table.encode(pixel[2]),
                    max,
                ];
            }
        } else {
            for (pixel, rgba) in in_pixels.iter().zip(out_pixels.iter_mut()) {
                let alpha = pixel[3].clamp(0.0, 1.0);
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                let alpha_code = (alpha * scale).round() as u16;
                if alpha_code == 0 {
                    *rgba = [0, 0, 0, 0];
                } else {
                    *rgba = [
                        table.encode((pixel[0] / alpha).clamp(0.0, 1.0)),
                        table.encode((pixel[1] / alpha).clamp(0.0, 1.0)),
                        table.encode((pixel[2] / alpha).clamp(0.0, 1.0)),
                        alpha_code,
                    ];
                }
            }
        }
        return Ok(());
    }

    // 11-bit and 13..=16-bit HDR outputs (JPEG XL): chunked `LanesF64` SIMD
    // with exact half-code tie refinement.
    let mut rgb_in = [0.0_f32; TRANSFER_CHUNK_PIXELS * 3];
    let mut rgb_out = [0_u16; TRANSFER_CHUNK_PIXELS * 3];
    for (chunk_in, chunk_out) in in_pixels
        .chunks(TRANSFER_CHUNK_PIXELS)
        .zip(out_pixels.chunks_mut(TRANSFER_CHUNK_PIXELS))
    {
        if C == 3 {
            let rgb_len = chunk_in.len() * 3;
            for (i, pixel) in chunk_in.iter().enumerate() {
                rgb_in[i * 3] = pixel[0];
                rgb_in[i * 3 + 1] = pixel[1];
                rgb_in[i * 3 + 2] = pixel[2];
            }
            match transfer {
                HdrTransfer::Pq => {
                    kernels.linear_to_pq_u16(&rgb_in[..rgb_len], max, &mut rgb_out[..rgb_len])
                }
                HdrTransfer::Hlg => {
                    kernels.linear_to_hlg_u16(&rgb_in[..rgb_len], max, &mut rgb_out[..rgb_len])
                }
            }
            .map_err(kernel_error)?;
            for (encoded, rgba) in rgb_out[..rgb_len]
                .as_chunks::<3>()
                .0
                .iter()
                .zip(chunk_out.iter_mut())
            {
                *rgba = [encoded[0], encoded[1], encoded[2], max];
            }
        } else {
            let mut visible_idx = [0_u8; TRANSFER_CHUNK_PIXELS];
            let mut visible = 0_usize;
            for ((i, pixel), rgba) in chunk_in.iter().enumerate().zip(chunk_out.iter_mut()) {
                let alpha = pixel[3].clamp(0.0, 1.0);
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                let alpha_code = (alpha * scale).round() as u16;
                if alpha_code == 0 {
                    *rgba = [0, 0, 0, 0];
                } else {
                    rgba[3] = alpha_code;
                    rgb_in[visible * 3] = (pixel[0] / alpha).clamp(0.0, 1.0);
                    rgb_in[visible * 3 + 1] = (pixel[1] / alpha).clamp(0.0, 1.0);
                    rgb_in[visible * 3 + 2] = (pixel[2] / alpha).clamp(0.0, 1.0);
                    #[allow(clippy::cast_possible_truncation)]
                    {
                        visible_idx[visible] = i as u8;
                    }
                    visible += 1;
                }
            }
            if visible == 0 {
                continue;
            }
            let visible_rgb = visible * 3;
            match transfer {
                HdrTransfer::Pq => kernels.linear_to_pq_u16(
                    &rgb_in[..visible_rgb],
                    max,
                    &mut rgb_out[..visible_rgb],
                ),
                HdrTransfer::Hlg => kernels.linear_to_hlg_u16(
                    &rgb_in[..visible_rgb],
                    max,
                    &mut rgb_out[..visible_rgb],
                ),
            }
            .map_err(kernel_error)?;
            let encoded_pixels = rgb_out[..visible_rgb].as_chunks::<3>().0;
            if visible == chunk_in.len() {
                for (encoded, rgba) in encoded_pixels.iter().zip(chunk_out.iter_mut()) {
                    rgba[0] = encoded[0];
                    rgba[1] = encoded[1];
                    rgba[2] = encoded[2];
                }
            } else {
                for (encoded, &out_idx) in encoded_pixels.iter().zip(&visible_idx[..visible]) {
                    let rgba = &mut chunk_out[usize::from(out_idx)];
                    rgba[0] = encoded[0];
                    rgba[1] = encoded[1];
                    rgba[2] = encoded[2];
                }
            }
        }
    }
    Ok(())
}

/// Scene-referred HLG luminance mapping (no display OOTF): maps 75% HLG scene
/// diffuse white (`hlg_inverse_oetf(0.75)`) to `reference_white_nits` cd/m².
pub(crate) fn hlg_scene_nits(encoded_rgb: [f64; 3], reference_white_nits: f64) -> [f64; 3] {
    let scene = encoded_rgb.map(hlg_inverse_oetf);
    let scale = reference_white_nits / hlg_inverse_oetf(0.75);
    [scene[0] * scale, scene[1] * scale, scene[2] * scale]
}

/// ITU-R BT.2100-2 Note 5f HLG system gamma `gamma(L_W)` for nominal display
/// peak `peak_nits`. Evaluates to exactly `1.2` at `1000.0` cd/m² and stays
/// strictly positive and smooth across all valid peak luminances.
pub(crate) fn hlg_system_gamma(peak_nits: f64) -> f64 {
    1.2 * 1.111_f64.powf((peak_nits / 1000.0).log2())
}

/// ITU-R BT.2100 HLG EOTF (inverse OETF followed by scene-to-display OOTF):
/// maps encoded HLG RGB (`[0, 1]^3`) to display-referred linear RGB in cd/m²
/// (`[0, peak_nits]^3`).
pub(crate) fn hlg_eotf_nits(
    encoded_rgb: [f64; 3],
    primaries: HdrPrimaries,
    peak_nits: f64,
) -> [f64; 3] {
    let scene = encoded_rgb.map(hlg_inverse_oetf);
    let w = luma_weights(primaries);
    let y_scene = w[0].mul_add(scene[0], w[1].mul_add(scene[1], w[2] * scene[2]));
    if y_scene <= 0.0 {
        return [0.0, 0.0, 0.0];
    }
    let gamma = hlg_system_gamma(peak_nits);
    let gain = peak_nits * y_scene.powf(gamma - 1.0);
    [scene[0] * gain, scene[1] * gain, scene[2] * gain]
}

// ---------------------------------------------------------------------------
// Tone-mapping operators (scalar luminance / max-RGB gain curve in f64).
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug)]
pub(crate) struct ToneMapParams {
    pub operator: ToneMapOperator,
    pub hlg_mode: HlgReferenceMode,
    pub reference_white_nits: f64,
    pub source_peak_nits: f64,
    // Precomputed BT.2390 / BT.2408 EETF constants in normalized PQ space.
    pq_peak: f64,
    inv_pq_peak: f64,
    max_lum: f64,
    knee_start: f64,
    knee_slope: f64,
    inv_one_minus_knee: f64,
    knee_pq: f64,
    knee_nits: f64,
    inv_reference_white: f64,
    // Precomputed HLG system gamma and scene-referred diffuse white scale.
    hlg_gamma: f64,
    hlg_gamma_minus_1: f64,
    hlg_scene_scale: f64,
    // Precomputed Reinhard / Hable constants.
    peak_ratio: f64,
    inv_white_sq: f64,
    hable_white_inv: f64,
}

fn hable_partial(x: f64) -> f64 {
    const A: f64 = 0.15;
    const B: f64 = 0.50;
    const C: f64 = 0.10;
    const D: f64 = 0.20;
    const E: f64 = 0.02;
    const F: f64 = 0.30;
    ((x * (A * x + C * B) + D * E) / (x * (A * x + B) + D * F)) - (E / F)
}

impl ToneMapParams {
    pub(crate) fn from_options_for(options: HdrToneMapOptions, transfer: HdrTransfer) -> Self {
        let reference_white_nits = f64::from(options.reference_white_nits);
        let source_peak_nits = f64::from(options.resolved_source_peak_nits_for(transfer));
        let pq_peak = pq_oetf_from_nits(source_peak_nits).max(f64::MIN_POSITIVE);
        let pq_white = pq_oetf_from_nits(reference_white_nits);
        let max_lum = (pq_white / pq_peak).clamp(0.0, 1.0);
        let knee_start = (1.5 * max_lum - 0.5).clamp(0.0, max_lum);
        // When `max_lum >= 1/3` (all standard HDR-to-SDR settings),
        // `3 * (max_lum - knee_start) == 1 - knee_start`, yielding the exact
        // ITU-R BT.2390 unit tangent at `KS`. Clamping to `3 * (max_lum - KS)`
        // preserves strict monotonicity with zero overshoot even for extreme
        // low-white / 10,000-nit configurations.
        let knee_slope = (1.0 - knee_start).min(3.0 * (max_lum - knee_start));
        let knee_pq = knee_start * pq_peak;
        let knee_nits = pq_eotf_nits(knee_pq);
        let peak_ratio = (source_peak_nits / reference_white_nits).max(1.0);
        let hable_white = hable_partial(2.0 * peak_ratio).max(f64::MIN_POSITIVE);
        let hlg_gamma = hlg_system_gamma(source_peak_nits);
        Self {
            operator: options.operator,
            hlg_mode: options.hlg_mode,
            reference_white_nits,
            source_peak_nits,
            pq_peak,
            inv_pq_peak: 1.0 / pq_peak,
            max_lum,
            knee_start,
            knee_slope,
            inv_one_minus_knee: 1.0 / (1.0 - knee_start).max(f64::MIN_POSITIVE),
            knee_pq,
            knee_nits,
            inv_reference_white: 1.0 / reference_white_nits,
            hlg_gamma,
            hlg_gamma_minus_1: hlg_gamma - 1.0,
            hlg_scene_scale: reference_white_nits / hlg_inverse_oetf(0.75),
            peak_ratio,
            inv_white_sq: 1.0 / (peak_ratio * peak_ratio),
            hable_white_inv: 1.0 / hable_white,
        }
    }

    #[cfg(test)]
    pub(crate) fn from_options(options: HdrToneMapOptions) -> Self {
        Self::from_options_for(options, HdrTransfer::Pq)
    }

    /// Evaluate the BT.2390 / BT.2408 Hermite shoulder spline for normalized
    /// PQ coordinate `e1 > self.knee_start`, returning `e2 * self.pq_peak`.
    #[inline]
    fn bt2408_hermite_pq(self, e1: f64) -> f64 {
        let t = ((e1 - self.knee_start) * self.inv_one_minus_knee).clamp(0.0, 1.0);
        let t2 = t * t;
        let t3 = t2 * t;
        let h00 = 2.0 * t3 - 3.0 * t2 + 1.0;
        let h10 = t3 - 2.0 * t2 + t;
        let h01 = -2.0 * t3 + 3.0 * t2;
        let e2 = h00 * self.knee_start + h10 * self.knee_slope + h01 * self.max_lum;
        e2 * self.pq_peak
    }

    /// Map a single display-linear luminance `nits >= 0` into diffuse-white-
    /// relative SDR linear light in `[0.0, 1.0]`.
    pub(crate) fn map_nits_to_sdr_linear(self, nits: f64) -> f64 {
        if nits <= 0.0 {
            return 0.0;
        }
        match self.operator {
            ToneMapOperator::Bt2408Eetf => {
                if self.source_peak_nits <= self.reference_white_nits {
                    return (nits * self.inv_reference_white).clamp(0.0, 1.0);
                }
                let e1 = (pq_oetf_from_nits(nits) / self.pq_peak).clamp(0.0, 1.0);
                let e2 = if e1 <= self.knee_start || self.knee_start >= 1.0 {
                    e1
                } else {
                    let denom = (1.0 - self.knee_start).max(f64::MIN_POSITIVE);
                    let t = ((e1 - self.knee_start) / denom).clamp(0.0, 1.0);
                    let t2 = t * t;
                    let t3 = t2 * t;
                    let h00 = 2.0 * t3 - 3.0 * t2 + 1.0;
                    let h10 = t3 - 2.0 * t2 + t;
                    let h01 = -2.0 * t3 + 3.0 * t2;
                    h00 * self.knee_start + h10 * self.knee_slope + h01 * self.max_lum
                };
                let target_nits = pq_eotf_nits(e2 * self.pq_peak);
                (target_nits * self.inv_reference_white).clamp(0.0, 1.0)
            }
            ToneMapOperator::Reinhard => {
                let x = (nits * self.inv_reference_white).min(self.peak_ratio);
                (x * (1.0 + x * self.inv_white_sq) / (1.0 + x)).clamp(0.0, 1.0)
            }
            ToneMapOperator::Hable => {
                let x = (nits * self.inv_reference_white).min(self.peak_ratio);
                (hable_partial(2.0 * x) * self.hable_white_inv).clamp(0.0, 1.0)
            }
        }
    }
}

/// Convert one encoded PQ or HLG RGB triple (in source primaries) into
/// diffuse-white-relative linear-light sRGB (`f64`).
///
/// Uses max-RGB scalar gain (`T(M) / M`) in source linear space so:
/// - neutral D65 colors follow `T(L)` identically across all primaries;
/// - chromaticity ratios (`R : G : B`) are preserved with zero hue shift;
/// - source channels stay bounded in `[0, 1]` before the exact D65 3×3
///   primaries matrix into linear sRGB (out-of-sRGB-gamut values remain
///   unclipped through linear-light resampling per ADR-0016 rule 5 and are
///   bounded at the final sRGB output quantization stage).
pub(crate) fn tone_map_rgb_to_linear_srgb(
    encoded_rgb: [f64; 3],
    transfer: HdrTransfer,
    primaries: HdrPrimaries,
    params: ToneMapParams,
) -> Result<[f64; 3], Error> {
    if encoded_rgb.iter().any(|sample| !sample.is_finite()) {
        return Err(Error::NonFinitePixelSample);
    }
    let display_nits = match transfer {
        HdrTransfer::Pq => encoded_rgb.map(pq_eotf_nits),
        HdrTransfer::Hlg => match params.hlg_mode {
            HlgReferenceMode::DisplayReferred => {
                hlg_eotf_nits(encoded_rgb, primaries, params.source_peak_nits)
            }
            HlgReferenceMode::SceneReferred => {
                hlg_scene_nits(encoded_rgb, params.reference_white_nits)
            }
        },
    };
    let max_channel = display_nits[0].max(display_nits[1]).max(display_nits[2]);
    if max_channel <= 0.0 {
        return Ok([0.0, 0.0, 0.0]);
    }
    let mapped_peak = params.map_nits_to_sdr_linear(max_channel);
    let scale = mapped_peak / max_channel;
    let mapped_src = [
        display_nits[0] * scale,
        display_nits[1] * scale,
        display_nits[2] * scale,
    ];
    let srgb = source_linear_to_srgb_linear(primaries, mapped_src);
    if srgb.iter().any(|sample| !sample.is_finite()) {
        return Err(Error::NonFinitePixelSample);
    }
    Ok(srgb)
}

/// Guard half-width in `f64` ULPs around the `f32` round-to-nearest-even tie
/// (`low29 == 0x1000_0000`) for `Kernels::pq_eotf_unit` and
/// `Kernels::hlg_inverse_oetf`. For values `>= 2^-80` (`f64` biased exponent
/// `>= 943`), relative error is `< 2e-13` (`< 2000` `f64` ULPs); `0x0002_0000`
/// (`131,072` ULPs, `~1.45e-11` relative) gives a `> 70×` safety margin while
/// triggering refinement on `< 0.05%` of pixels.
const HDR_F32_TIE_GUARD: u32 = 0x0002_0000;

/// Relative error guard applied to SIMD-computed linear-sRGB tone-mapped
/// outputs before narrowing to `f32`: worst-case error of `pq_eotf_unit` /
/// `pq_oetf_unit` / `hlg_inverse_oetf` / `pow_positive_f64` + BT.2408 +
/// BT.2020→sRGB matrix (`L1 <= 2.6`) is `< 1e-12 * peak` for `peak >= 1e-18`,
/// so `1e-10 * peak` gives a `> 100×` margin while triggering `< 0.1%` of pixels.
const TONEMAP_ERR_GUARD: f64 = 1.0e-10;

#[cold]
#[inline(never)]
fn refine_hdr_linear_sample(raw: f32, transfer: HdrTransfer) -> f32 {
    let encoded = f64::from(raw);
    let exact = match transfer {
        HdrTransfer::Pq => pq_eotf_unit(encoded),
        HdrTransfer::Hlg => hlg_inverse_oetf(encoded),
    };
    #[allow(clippy::cast_possible_truncation)]
    {
        exact as f32
    }
}

/// Narrow one SIMD-decoded optical linear HDR sample (`f64`) to `f32`,
/// guaranteeing bit-identity with exact `pq_eotf_unit` / `hlg_inverse_oetf`.
#[inline]
fn narrow_hdr_linear_sample(raw: f32, decoded: f64, transfer: HdrTransfer) -> f32 {
    if decoded == 0.0 {
        return 0.0;
    }
    let bits = decoded.to_bits();
    #[allow(clippy::cast_possible_truncation)]
    let exp = ((bits >> 52) & 0x7FF) as u32;
    #[allow(clippy::cast_possible_truncation)]
    let low29 = (bits as u32) & 0x1FFF_FFFF;
    if exp.wrapping_sub(943) <= (1150 - 943)
        && low29.wrapping_sub(0x1000_0000 - HDR_F32_TIE_GUARD) >= 2 * HDR_F32_TIE_GUARD
    {
        #[allow(clippy::cast_possible_truncation)]
        return decoded as f32;
    }
    refine_hdr_linear_sample(raw, transfer)
}

#[cold]
#[inline(never)]
fn refine_tonemap_rgb(
    encoded: [f64; 3],
    transfer: HdrTransfer,
    primaries: HdrPrimaries,
    params: ToneMapParams,
) -> Result<[f32; 3], Error> {
    let exact = tone_map_rgb_to_linear_srgb(encoded, transfer, primaries, params)?;
    #[allow(clippy::cast_possible_truncation)]
    Ok([exact[0] as f32, exact[1] as f32, exact[2] as f32])
}

/// Narrow a SIMD-computed linear-sRGB tone-mapped triple to `[f32; 3]`,
/// refining via exact scalar `tone_map_rgb_to_linear_srgb` only when the
/// error interval could straddle an `f32` rounding boundary or near-zero cutoff.
#[inline]
#[allow(clippy::too_many_arguments)]
fn narrow_tonemap_rgb(
    encoded_at: impl Fn(usize) -> [f64; 3],
    index: usize,
    srgb: [f64; 3],
    peak: f64,
    transfer: HdrTransfer,
    primaries: HdrPrimaries,
    params: ToneMapParams,
) -> Result<[f32; 3], Error> {
    if peak == 0.0 {
        return Ok([0.0, 0.0, 0.0]);
    }
    if peak >= 1.0e-18 {
        let eps = peak * TONEMAP_ERR_GUARD;
        #[allow(clippy::cast_possible_truncation)]
        let (lo0, hi0) = ((srgb[0] - eps) as f32, (srgb[0] + eps) as f32);
        #[allow(clippy::cast_possible_truncation)]
        let (lo1, hi1) = ((srgb[1] - eps) as f32, (srgb[1] + eps) as f32);
        #[allow(clippy::cast_possible_truncation)]
        let (lo2, hi2) = ((srgb[2] - eps) as f32, (srgb[2] + eps) as f32);
        if lo0.to_bits() == hi0.to_bits()
            && lo1.to_bits() == hi1.to_bits()
            && lo2.to_bits() == hi2.to_bits()
        {
            return Ok([lo0, lo1, lo2]);
        }
    }
    refine_tonemap_rgb(encoded_at(index), transfer, primaries, params)
}

#[cold]
#[inline(never)]
fn refine_tonemap_gray(encoded: f64, transfer: HdrTransfer, params: ToneMapParams) -> f32 {
    let nits = match transfer {
        HdrTransfer::Pq => pq_eotf_nits(encoded),
        HdrTransfer::Hlg => {
            let scene = hlg_inverse_oetf(encoded);
            if scene <= 0.0 {
                0.0
            } else {
                match params.hlg_mode {
                    HlgReferenceMode::DisplayReferred => {
                        params.source_peak_nits * scene.powf(params.hlg_gamma)
                    }
                    HlgReferenceMode::SceneReferred => scene * params.hlg_scene_scale,
                }
            }
        }
    };
    let mapped = params.map_nits_to_sdr_linear(nits);
    #[allow(clippy::cast_possible_truncation)]
    {
        mapped as f32
    }
}

#[inline]
fn narrow_tonemap_gray(
    encoded: f64,
    mapped: f64,
    transfer: HdrTransfer,
    params: ToneMapParams,
) -> f32 {
    if mapped == 0.0 {
        return 0.0;
    }
    if mapped >= 1.0e-18 {
        let eps = mapped * TONEMAP_ERR_GUARD;
        #[allow(clippy::cast_possible_truncation)]
        let (lo, hi) = ((mapped - eps) as f32, (mapped + eps) as f32);
        if lo.to_bits() == hi.to_bits() {
            return lo;
        }
    }
    refine_tonemap_gray(encoded, transfer, params)
}

// ---------------------------------------------------------------------------
// Streaming row wrapper and deferred parallel RowConversion.
// ---------------------------------------------------------------------------

struct HdrRowConversion {
    input: SampleType,
    channels: usize,
    output_channels: usize,
    transfer: HdrTransfer,
    primaries: HdrPrimaries,
    params: ToneMapParams,
}

impl HdrRowConversion {
    #[inline]
    fn validate_alpha(alpha: f32) -> Result<f32, Error> {
        if !alpha.is_finite() || !(0.0..=1.0).contains(&alpha) {
            return Err(Error::InvalidAlphaValue);
        }
        Ok(alpha)
    }

    /// Map a chunk (`n <= TRANSFER_CHUNK_PIXELS`) of peak display luminances
    /// `max_nits[..n]` into diffuse-white-relative SDR linear light in `[0, 1]`,
    /// using `pq_e_max[..n]` to bypass `pq_oetf` for PQ inputs and batching
    /// highlight roll-off evaluations through `kernels`.
    #[allow(clippy::too_many_lines)]
    fn map_nits_chunk(
        &self,
        n: usize,
        max_nits: &[f64],
        pq_e_max: &[f64],
        kernels: &Kernels,
        mapped_peak: &mut [f64],
    ) -> Result<(), Error> {
        match self.params.operator {
            ToneMapOperator::Bt2408Eetf => {
                if self.params.source_peak_nits <= self.params.reference_white_nits
                    || self.params.knee_start >= 1.0
                {
                    for i in 0..n {
                        let m = max_nits[i];
                        mapped_peak[i] = if m <= 0.0 {
                            0.0
                        } else {
                            (m * self.params.inv_reference_white).clamp(0.0, 1.0)
                        };
                    }
                } else if self.transfer == HdrTransfer::Pq {
                    let mut bright_idx = [0_u8; TRANSFER_CHUNK_PIXELS];
                    let mut bright_e2_pq = [0.0_f64; TRANSFER_CHUNK_PIXELS];
                    let mut bright_count = 0_usize;
                    for i in 0..n {
                        let m = max_nits[i];
                        if m <= 0.0 {
                            mapped_peak[i] = 0.0;
                        } else {
                            let e_max = pq_e_max[i];
                            if e_max <= self.params.knee_pq {
                                mapped_peak[i] =
                                    (m * self.params.inv_reference_white).clamp(0.0, 1.0);
                            } else if e_max >= self.params.pq_peak {
                                mapped_peak[i] = 1.0;
                            } else {
                                let e1 = (e_max * self.params.inv_pq_peak).clamp(0.0, 1.0);
                                #[allow(clippy::cast_possible_truncation)]
                                {
                                    bright_idx[bright_count] = i as u8;
                                }
                                bright_e2_pq[bright_count] = self.params.bt2408_hermite_pq(e1);
                                bright_count += 1;
                            }
                        }
                    }
                    if bright_count > 0 {
                        let mut bright_unit = [0.0_f64; TRANSFER_CHUNK_PIXELS];
                        kernels
                            .pq_eotf_unit_f64(
                                &bright_e2_pq[..bright_count],
                                &mut bright_unit[..bright_count],
                            )
                            .map_err(kernel_error)?;
                        let scale_nits = PQ_MAX_NITS * self.params.inv_reference_white;
                        for k in 0..bright_count {
                            mapped_peak[usize::from(bright_idx[k])] =
                                (bright_unit[k] * scale_nits).clamp(0.0, 1.0);
                        }
                    }
                } else {
                    let mut bright_idx = [0_u8; TRANSFER_CHUNK_PIXELS];
                    let mut bright_in = [0.0_f64; TRANSFER_CHUNK_PIXELS];
                    let mut bright_count = 0_usize;
                    for i in 0..n {
                        let m = max_nits[i];
                        if m <= 0.0 {
                            mapped_peak[i] = 0.0;
                        } else if m <= self.params.knee_nits {
                            mapped_peak[i] = (m * self.params.inv_reference_white).clamp(0.0, 1.0);
                        } else if m >= self.params.source_peak_nits {
                            mapped_peak[i] = 1.0;
                        } else {
                            #[allow(clippy::cast_possible_truncation)]
                            {
                                bright_idx[bright_count] = i as u8;
                            }
                            bright_in[bright_count] = m * (1.0 / PQ_MAX_NITS);
                            bright_count += 1;
                        }
                    }
                    if bright_count > 0 {
                        let mut bright_pq = [0.0_f64; TRANSFER_CHUNK_PIXELS];
                        let mut bright_e2_pq = [0.0_f64; TRANSFER_CHUNK_PIXELS];
                        let mut bright_unit = [0.0_f64; TRANSFER_CHUNK_PIXELS];
                        kernels
                            .pq_oetf_unit_f64(
                                &bright_in[..bright_count],
                                &mut bright_pq[..bright_count],
                            )
                            .map_err(kernel_error)?;
                        for k in 0..bright_count {
                            let e1 = (bright_pq[k] * self.params.inv_pq_peak).clamp(0.0, 1.0);
                            bright_e2_pq[k] = if e1 <= self.params.knee_start {
                                e1 * self.params.pq_peak
                            } else {
                                self.params.bt2408_hermite_pq(e1)
                            };
                        }
                        kernels
                            .pq_eotf_unit_f64(
                                &bright_e2_pq[..bright_count],
                                &mut bright_unit[..bright_count],
                            )
                            .map_err(kernel_error)?;
                        let scale_nits = PQ_MAX_NITS * self.params.inv_reference_white;
                        for k in 0..bright_count {
                            mapped_peak[usize::from(bright_idx[k])] =
                                (bright_unit[k] * scale_nits).clamp(0.0, 1.0);
                        }
                    }
                }
            }
            ToneMapOperator::Reinhard => {
                for i in 0..n {
                    let m = max_nits[i];
                    mapped_peak[i] = if m <= 0.0 {
                        0.0
                    } else {
                        let x = (m * self.params.inv_reference_white).min(self.params.peak_ratio);
                        (x * (1.0 + x * self.params.inv_white_sq) / (1.0 + x)).clamp(0.0, 1.0)
                    };
                }
            }
            ToneMapOperator::Hable => {
                for i in 0..n {
                    let m = max_nits[i];
                    mapped_peak[i] = if m <= 0.0 {
                        0.0
                    } else {
                        let x = (m * self.params.inv_reference_white).min(self.params.peak_ratio);
                        (hable_partial(2.0 * x) * self.params.hable_white_inv).clamp(0.0, 1.0)
                    };
                }
            }
        }
        Ok(())
    }

    /// Map a chunk (`n <= TRANSFER_CHUNK_PIXELS`) of linear-light RGB triples
    /// `lin_rgb[..n]` (with per-pixel peak display luminance `max_nits[..n]`)
    /// into linear-sRGB `[f32; 3]` via batched SIMD BT.2408 / Reinhard / Hable
    /// tone mapping and exact D65 primaries conversion.
    ///
    /// Because display-linear RGB is a positive scalar multiple of `lin_rgb`
    /// (`display = lin_rgb * k`), the factor `k` cancels out in
    /// `display * (mapped_peak / max_nits) == lin_rgb * (mapped_peak / max_lin)`,
    /// avoiding a redundant per-channel rescale copy. `encoded_at(i)` is only
    /// invoked on the cold tie-refinement path.
    #[allow(clippy::too_many_arguments)]
    fn map_linear_chunk_rgb(
        &self,
        n: usize,
        lin_rgb: &[[f64; 3]],
        max_lin: &[f64],
        max_nits: &[f64],
        pq_e_max: &[f64],
        encoded_at: impl Fn(usize) -> [f64; 3],
        kernels: &Kernels,
        out_rgb: &mut [[f32; 3]],
    ) -> Result<(), Error> {
        let mut mapped_peak = [0.0_f64; TRANSFER_CHUNK_PIXELS];
        self.map_nits_chunk(n, max_nits, pq_e_max, kernels, &mut mapped_peak)?;
        for i in 0..n {
            let m = max_nits[i];
            if m <= 0.0 {
                out_rgb[i] = [0.0, 0.0, 0.0];
                continue;
            }
            let peak = mapped_peak[i];
            let scale = peak / max_lin[i];
            let lin = lin_rgb[i];
            let mapped_src = [lin[0] * scale, lin[1] * scale, lin[2] * scale];
            let srgb = source_linear_to_srgb_linear(self.primaries, mapped_src);
            out_rgb[i] = narrow_tonemap_rgb(
                &encoded_at,
                i,
                srgb,
                peak,
                self.transfer,
                self.primaries,
                self.params,
            )?;
        }
        Ok(())
    }

    /// Decode a chunk (`n <= TRANSFER_CHUNK_PIXELS`) of packed `f32` RGB values
    /// (`rgb_in.len() == n * 3`) into linear-sRGB `[f32; 3]`.
    fn tone_map_f32_rgb_chunk(
        &self,
        rgb_in: &[f32],
        kernels: &Kernels,
        out_rgb: &mut [[f32; 3]],
    ) -> Result<(), Error> {
        let n = out_rgb.len();
        let rgb_len = n * 3;
        let mut lin_buf = [0.0_f64; TRANSFER_CHUNK_PIXELS * 3];
        let mut max_lin = [0.0_f64; TRANSFER_CHUNK_PIXELS];
        let mut max_nits = [0.0_f64; TRANSFER_CHUNK_PIXELS];
        let mut pq_e_max = [0.0_f64; TRANSFER_CHUNK_PIXELS];
        let rgb_triples = rgb_in.as_chunks::<3>().0;

        match self.transfer {
            HdrTransfer::Pq => {
                kernels
                    .pq_eotf_unit(rgb_in, &mut lin_buf[..rgb_len])
                    .map_err(kernel_error)?;
                let lin_triples = lin_buf.as_chunks::<3>().0;
                for i in 0..n {
                    let px = rgb_triples[i];
                    pq_e_max[i] = f64::from(px[0].max(px[1]).max(px[2])).clamp(0.0, 1.0);
                    let lin = lin_triples[i];
                    let ml = lin[0].max(lin[1]).max(lin[2]);
                    max_lin[i] = ml;
                    max_nits[i] = ml * PQ_MAX_NITS;
                }
            }
            HdrTransfer::Hlg => {
                kernels
                    .hlg_inverse_oetf(rgb_in, &mut lin_buf[..rgb_len])
                    .map_err(kernel_error)?;
                let lin_triples = lin_buf.as_chunks::<3>().0;
                match self.params.hlg_mode {
                    HlgReferenceMode::DisplayReferred => {
                        let w = luma_weights(self.primaries);
                        let mut y_scene = [0.0_f64; TRANSFER_CHUNK_PIXELS];
                        for i in 0..n {
                            let s = lin_triples[i];
                            max_lin[i] = s[0].max(s[1]).max(s[2]);
                            y_scene[i] = w[0].mul_add(s[0], w[1].mul_add(s[1], w[2] * s[2]));
                        }
                        let mut y_pow = [0.0_f64; TRANSFER_CHUNK_PIXELS];
                        kernels
                            .pow_positive_f64(
                                &y_scene[..n],
                                self.params.hlg_gamma_minus_1,
                                &mut y_pow[..n],
                            )
                            .map_err(kernel_error)?;
                        for i in 0..n {
                            max_nits[i] = if y_scene[i] <= 0.0 {
                                0.0
                            } else {
                                max_lin[i] * (self.params.source_peak_nits * y_pow[i])
                            };
                        }
                    }
                    HlgReferenceMode::SceneReferred => {
                        let scale = self.params.hlg_scene_scale;
                        for i in 0..n {
                            let s = lin_triples[i];
                            let ml = s[0].max(s[1]).max(s[2]);
                            max_lin[i] = ml;
                            max_nits[i] = ml * scale;
                        }
                    }
                }
            }
        }

        let lin_triples = lin_buf.as_chunks::<3>().0;
        self.map_linear_chunk_rgb(
            n,
            &lin_triples[..n],
            &max_lin[..n],
            &max_nits[..n],
            &pq_e_max[..n],
            |i| {
                let px = rgb_triples[i];
                [f64::from(px[0]), f64::from(px[1]), f64::from(px[2])]
            },
            kernels,
            out_rgb,
        )
    }

    /// Decode a chunk (`n <= TRANSFER_CHUNK_PIXELS`) of packed `u8` RGB triples
    /// using the 256-entry exact `f64` LUT plus batched SIMD tone mapping.
    fn tone_map_u8_rgb_chunk(
        &self,
        rgb_u8: &[[u8; 3]],
        kernels: &Kernels,
        out_rgb: &mut [[f32; 3]],
    ) -> Result<(), Error> {
        let n = rgb_u8.len();
        let lut = hdr_u8_decode_f64_lut(self.transfer);
        let mut lin_rgb = [[0.0_f64; 3]; TRANSFER_CHUNK_PIXELS];
        let mut max_lin = [0.0_f64; TRANSFER_CHUNK_PIXELS];
        let mut max_nits = [0.0_f64; TRANSFER_CHUNK_PIXELS];
        let mut pq_e_max = [0.0_f64; TRANSFER_CHUNK_PIXELS];

        match self.transfer {
            HdrTransfer::Pq => {
                for (i, px) in rgb_u8.iter().enumerate() {
                    pq_e_max[i] = f64::from(px[0].max(px[1]).max(px[2])) / 255.0;
                    let d = [
                        lut[usize::from(px[0])],
                        lut[usize::from(px[1])],
                        lut[usize::from(px[2])],
                    ];
                    lin_rgb[i] = d;
                    let m = d[0].max(d[1]).max(d[2]);
                    max_lin[i] = m;
                    max_nits[i] = m;
                }
            }
            HdrTransfer::Hlg => match self.params.hlg_mode {
                HlgReferenceMode::DisplayReferred => {
                    let w = luma_weights(self.primaries);
                    let mut y_scene = [0.0_f64; TRANSFER_CHUNK_PIXELS];
                    for (i, px) in rgb_u8.iter().enumerate() {
                        let s = [
                            lut[usize::from(px[0])],
                            lut[usize::from(px[1])],
                            lut[usize::from(px[2])],
                        ];
                        lin_rgb[i] = s;
                        max_lin[i] = s[0].max(s[1]).max(s[2]);
                        y_scene[i] = w[0].mul_add(s[0], w[1].mul_add(s[1], w[2] * s[2]));
                    }
                    let mut y_pow = [0.0_f64; TRANSFER_CHUNK_PIXELS];
                    kernels
                        .pow_positive_f64(
                            &y_scene[..n],
                            self.params.hlg_gamma_minus_1,
                            &mut y_pow[..n],
                        )
                        .map_err(kernel_error)?;
                    for i in 0..n {
                        max_nits[i] = if y_scene[i] <= 0.0 {
                            0.0
                        } else {
                            max_lin[i] * (self.params.source_peak_nits * y_pow[i])
                        };
                    }
                }
                HlgReferenceMode::SceneReferred => {
                    let scale = self.params.hlg_scene_scale;
                    for (i, px) in rgb_u8.iter().enumerate() {
                        let s = [
                            lut[usize::from(px[0])],
                            lut[usize::from(px[1])],
                            lut[usize::from(px[2])],
                        ];
                        lin_rgb[i] = s;
                        let ml = s[0].max(s[1]).max(s[2]);
                        max_lin[i] = ml;
                        max_nits[i] = ml * scale;
                    }
                }
            },
        }

        self.map_linear_chunk_rgb(
            n,
            &lin_rgb[..n],
            &max_lin[..n],
            &max_nits[..n],
            &pq_e_max[..n],
            |i| {
                let px = rgb_u8[i];
                [
                    f64::from(px[0]) / 255.0,
                    f64::from(px[1]) / 255.0,
                    f64::from(px[2]) / 255.0,
                ]
            },
            kernels,
            out_rgb,
        )
    }

    /// Map a chunk (`n <= TRANSFER_CHUNK_PIXELS`) of gray `f32` samples through
    /// SIMD EOTF + BT.2408 / Reinhard / Hable tone mapping.
    fn tone_map_f32_gray_chunk(
        &self,
        gray_in: &[f32],
        kernels: &Kernels,
        out_gray: &mut [f32],
    ) -> Result<(), Error> {
        let n = gray_in.len();
        let mut lin_buf = [0.0_f64; TRANSFER_CHUNK_PIXELS];
        let mut nits_buf = [0.0_f64; TRANSFER_CHUNK_PIXELS];
        let mut pq_e_max = [0.0_f64; TRANSFER_CHUNK_PIXELS];
        for i in 0..n {
            pq_e_max[i] = f64::from(gray_in[i]).clamp(0.0, 1.0);
        }
        match self.transfer {
            HdrTransfer::Pq => {
                kernels
                    .pq_eotf_unit(gray_in, &mut lin_buf[..n])
                    .map_err(kernel_error)?;
                for i in 0..n {
                    nits_buf[i] = lin_buf[i] * PQ_MAX_NITS;
                }
            }
            HdrTransfer::Hlg => {
                kernels
                    .hlg_inverse_oetf(gray_in, &mut lin_buf[..n])
                    .map_err(kernel_error)?;
                match self.params.hlg_mode {
                    HlgReferenceMode::DisplayReferred => {
                        let mut pow_buf = [0.0_f64; TRANSFER_CHUNK_PIXELS];
                        kernels
                            .pow_positive_f64(
                                &lin_buf[..n],
                                self.params.hlg_gamma,
                                &mut pow_buf[..n],
                            )
                            .map_err(kernel_error)?;
                        for i in 0..n {
                            nits_buf[i] = if lin_buf[i] <= 0.0 {
                                0.0
                            } else {
                                self.params.source_peak_nits * pow_buf[i]
                            };
                        }
                    }
                    HlgReferenceMode::SceneReferred => {
                        let scale = self.params.hlg_scene_scale;
                        for i in 0..n {
                            nits_buf[i] = lin_buf[i] * scale;
                        }
                    }
                }
            }
        }
        let mut mapped = [0.0_f64; TRANSFER_CHUNK_PIXELS];
        self.map_nits_chunk(n, &nits_buf, &pq_e_max, kernels, &mut mapped)?;
        for i in 0..n {
            out_gray[i] =
                narrow_tonemap_gray(f64::from(gray_in[i]), mapped[i], self.transfer, self.params);
        }
        Ok(())
    }

    fn convert_f32_with_kernels(
        &self,
        values: &[f32],
        out: &mut [f32],
        kernels: &Kernels,
    ) -> Result<(), Error> {
        let mut rgb_out = [[0.0_f32; 3]; TRANSFER_CHUNK_PIXELS];
        let mut rgb_in = [0.0_f32; TRANSFER_CHUNK_PIXELS * 3];
        let mut gray_in = [0.0_f32; TRANSFER_CHUNK_PIXELS];
        let mut gray_out = [0.0_f32; TRANSFER_CHUNK_PIXELS];
        match self.channels {
            3 => {
                if max_abs_bits(values) >= 0x7F80_0000 {
                    return Err(Error::NonFinitePixelSample);
                }
                for (dst_chunk, src_chunk) in out
                    .as_chunks_mut::<3>()
                    .0
                    .chunks_mut(TRANSFER_CHUNK_PIXELS)
                    .zip(values.chunks(TRANSFER_CHUNK_PIXELS * 3))
                {
                    let n = dst_chunk.len();
                    self.tone_map_f32_rgb_chunk(src_chunk, kernels, &mut rgb_out[..n])?;
                    dst_chunk.copy_from_slice(&rgb_out[..n]);
                }
            }
            4 => {
                for (dst_chunk, src_chunk) in out
                    .as_chunks_mut::<4>()
                    .0
                    .chunks_mut(TRANSFER_CHUNK_PIXELS)
                    .zip(values.as_chunks::<4>().0.chunks(TRANSFER_CHUNK_PIXELS))
                {
                    let n = src_chunk.len();
                    for (i, px) in src_chunk.iter().enumerate() {
                        Self::validate_alpha(px[3])?;
                        if !px[0].is_finite() || !px[1].is_finite() || !px[2].is_finite() {
                            return Err(Error::NonFinitePixelSample);
                        }
                        rgb_in[i * 3] = px[0];
                        rgb_in[i * 3 + 1] = px[1];
                        rgb_in[i * 3 + 2] = px[2];
                    }
                    self.tone_map_f32_rgb_chunk(&rgb_in[..n * 3], kernels, &mut rgb_out[..n])?;
                    for i in 0..n {
                        dst_chunk[i] =
                            [rgb_out[i][0], rgb_out[i][1], rgb_out[i][2], src_chunk[i][3]];
                    }
                }
            }
            1 => {
                if max_abs_bits(values) >= 0x7F80_0000 {
                    return Err(Error::NonFinitePixelSample);
                }
                for (dst_chunk, src_chunk) in out
                    .as_chunks_mut::<3>()
                    .0
                    .chunks_mut(TRANSFER_CHUNK_PIXELS)
                    .zip(values.chunks(TRANSFER_CHUNK_PIXELS))
                {
                    let n = src_chunk.len();
                    self.tone_map_f32_gray_chunk(src_chunk, kernels, &mut gray_out[..n])?;
                    for i in 0..n {
                        let g = gray_out[i];
                        dst_chunk[i] = [g, g, g];
                    }
                }
            }
            2 => {
                for (dst_chunk, src_chunk) in out
                    .as_chunks_mut::<4>()
                    .0
                    .chunks_mut(TRANSFER_CHUNK_PIXELS)
                    .zip(values.as_chunks::<2>().0.chunks(TRANSFER_CHUNK_PIXELS))
                {
                    let n = src_chunk.len();
                    for (i, px) in src_chunk.iter().enumerate() {
                        Self::validate_alpha(px[1])?;
                        if !px[0].is_finite() {
                            return Err(Error::NonFinitePixelSample);
                        }
                        gray_in[i] = px[0];
                    }
                    self.tone_map_f32_gray_chunk(&gray_in[..n], kernels, &mut gray_out[..n])?;
                    for i in 0..n {
                        let g = gray_out[i];
                        dst_chunk[i] = [g, g, g, src_chunk[i][1]];
                    }
                }
            }
            _ => return Err(Error::UnsupportedLayout),
        }
        Ok(())
    }

    fn convert_u8_with_kernels(
        &self,
        values: &[u8],
        out: &mut [f32],
        kernels: &Kernels,
    ) -> Result<(), Error> {
        let mut rgb_out = [[0.0_f32; 3]; TRANSFER_CHUNK_PIXELS];
        let mut rgb_u8 = [[0_u8; 3]; TRANSFER_CHUNK_PIXELS];
        match self.channels {
            3 => {
                for (dst_chunk, src_chunk) in out
                    .as_chunks_mut::<3>()
                    .0
                    .chunks_mut(TRANSFER_CHUNK_PIXELS)
                    .zip(values.as_chunks::<3>().0.chunks(TRANSFER_CHUNK_PIXELS))
                {
                    let n = src_chunk.len();
                    self.tone_map_u8_rgb_chunk(src_chunk, kernels, &mut rgb_out[..n])?;
                    dst_chunk.copy_from_slice(&rgb_out[..n]);
                }
            }
            4 => {
                for (dst_chunk, src_chunk) in out
                    .as_chunks_mut::<4>()
                    .0
                    .chunks_mut(TRANSFER_CHUNK_PIXELS)
                    .zip(values.as_chunks::<4>().0.chunks(TRANSFER_CHUNK_PIXELS))
                {
                    let n = src_chunk.len();
                    for (i, px) in src_chunk.iter().enumerate() {
                        rgb_u8[i] = [px[0], px[1], px[2]];
                    }
                    self.tone_map_u8_rgb_chunk(&rgb_u8[..n], kernels, &mut rgb_out[..n])?;
                    for i in 0..n {
                        let alpha = f32::from(src_chunk[i][3]) / 255.0;
                        dst_chunk[i] = [rgb_out[i][0], rgb_out[i][1], rgb_out[i][2], alpha];
                    }
                }
            }
            1 => {
                let gray_lut: [f32; 256] = std::array::from_fn(|i| {
                    refine_tonemap_gray(
                        f64::from(u8::try_from(i).unwrap_or(u8::MAX)) / 255.0,
                        self.transfer,
                        self.params,
                    )
                });
                for (dst, &v) in out.as_chunks_mut::<3>().0.iter_mut().zip(values) {
                    let g = gray_lut[usize::from(v)];
                    *dst = [g, g, g];
                }
            }
            2 => {
                let gray_lut: [f32; 256] = std::array::from_fn(|i| {
                    refine_tonemap_gray(
                        f64::from(u8::try_from(i).unwrap_or(u8::MAX)) / 255.0,
                        self.transfer,
                        self.params,
                    )
                });
                for (dst, src) in out
                    .as_chunks_mut::<4>()
                    .0
                    .iter_mut()
                    .zip(values.as_chunks::<2>().0)
                {
                    let alpha = f32::from(src[1]) / 255.0;
                    let g = gray_lut[usize::from(src[0])];
                    *dst = [g, g, g, alpha];
                }
            }
            _ => return Err(Error::UnsupportedLayout),
        }
        Ok(())
    }
}

impl RowConversion for HdrRowConversion {
    fn input_sample(&self) -> SampleType {
        self.input
    }

    fn input_channels(&self) -> usize {
        self.channels
    }

    fn scratch_channels(&self) -> (usize, usize) {
        // `convert_to_linear_rgba` writes directly into `linear` with zero
        // per-thread scratch or converted-row heap allocations.
        (0, 0)
    }

    #[allow(clippy::too_many_lines)]
    fn convert_to_linear_rgba(
        &self,
        row: DecodedRow<'_>,
        linear: &mut [f32],
        kernels: &Kernels,
    ) -> Result<bool, Error> {
        if row.sample_type() != self.input || !row.len().is_multiple_of(self.channels) {
            return Err(Error::IncompleteDecoderOutput);
        }
        let pixels = row.len() / self.channels;
        if linear.len() != pixels * 4 {
            return Err(Error::IncompleteDecoderOutput);
        }
        let out_pixels = linear.as_chunks_mut::<4>().0;
        let mut rgb_out = [[0.0_f32; 3]; TRANSFER_CHUNK_PIXELS];
        let mut rgb_in = [0.0_f32; TRANSFER_CHUNK_PIXELS * 3];
        let mut rgb_u8 = [[0_u8; 3]; TRANSFER_CHUNK_PIXELS];
        let mut gray_in = [0.0_f32; TRANSFER_CHUNK_PIXELS];
        let mut gray_out = [0.0_f32; TRANSFER_CHUNK_PIXELS];

        match (self.channels, row) {
            (3, DecodedRow::F32(values)) => {
                if max_abs_bits(values) >= 0x7F80_0000 {
                    return Err(Error::NonFinitePixelSample);
                }
                for (dst_chunk, src_chunk) in out_pixels
                    .chunks_mut(TRANSFER_CHUNK_PIXELS)
                    .zip(values.chunks(TRANSFER_CHUNK_PIXELS * 3))
                {
                    let n = dst_chunk.len();
                    self.tone_map_f32_rgb_chunk(src_chunk, kernels, &mut rgb_out[..n])?;
                    for i in 0..n {
                        dst_chunk[i] = [rgb_out[i][0], rgb_out[i][1], rgb_out[i][2], 0.0];
                    }
                }
            }
            (4, DecodedRow::F32(values)) => {
                for (dst_chunk, src_chunk) in out_pixels
                    .chunks_mut(TRANSFER_CHUNK_PIXELS)
                    .zip(values.as_chunks::<4>().0.chunks(TRANSFER_CHUNK_PIXELS))
                {
                    let n = src_chunk.len();
                    for (i, px) in src_chunk.iter().enumerate() {
                        Self::validate_alpha(px[3])?;
                        if !px[0].is_finite() || !px[1].is_finite() || !px[2].is_finite() {
                            return Err(Error::NonFinitePixelSample);
                        }
                        rgb_in[i * 3] = px[0];
                        rgb_in[i * 3 + 1] = px[1];
                        rgb_in[i * 3 + 2] = px[2];
                    }
                    self.tone_map_f32_rgb_chunk(&rgb_in[..n * 3], kernels, &mut rgb_out[..n])?;
                    for i in 0..n {
                        let alpha = src_chunk[i][3];
                        dst_chunk[i] = [
                            rgb_out[i][0] * alpha,
                            rgb_out[i][1] * alpha,
                            rgb_out[i][2] * alpha,
                            alpha,
                        ];
                    }
                }
            }
            (1, DecodedRow::F32(values)) => {
                if max_abs_bits(values) >= 0x7F80_0000 {
                    return Err(Error::NonFinitePixelSample);
                }
                for (dst_chunk, src_chunk) in out_pixels
                    .chunks_mut(TRANSFER_CHUNK_PIXELS)
                    .zip(values.chunks(TRANSFER_CHUNK_PIXELS))
                {
                    let n = src_chunk.len();
                    self.tone_map_f32_gray_chunk(src_chunk, kernels, &mut gray_out[..n])?;
                    for i in 0..n {
                        let g = gray_out[i];
                        dst_chunk[i] = [g, g, g, 0.0];
                    }
                }
            }
            (2, DecodedRow::F32(values)) => {
                for (dst_chunk, src_chunk) in out_pixels
                    .chunks_mut(TRANSFER_CHUNK_PIXELS)
                    .zip(values.as_chunks::<2>().0.chunks(TRANSFER_CHUNK_PIXELS))
                {
                    let n = src_chunk.len();
                    for (i, px) in src_chunk.iter().enumerate() {
                        Self::validate_alpha(px[1])?;
                        if !px[0].is_finite() {
                            return Err(Error::NonFinitePixelSample);
                        }
                        gray_in[i] = px[0];
                    }
                    self.tone_map_f32_gray_chunk(&gray_in[..n], kernels, &mut gray_out[..n])?;
                    for i in 0..n {
                        let alpha = src_chunk[i][1];
                        let ga = gray_out[i] * alpha;
                        dst_chunk[i] = [ga, ga, ga, alpha];
                    }
                }
            }
            (3, DecodedRow::U8(values)) => {
                for (dst_chunk, src_chunk) in out_pixels
                    .chunks_mut(TRANSFER_CHUNK_PIXELS)
                    .zip(values.as_chunks::<3>().0.chunks(TRANSFER_CHUNK_PIXELS))
                {
                    let n = src_chunk.len();
                    self.tone_map_u8_rgb_chunk(src_chunk, kernels, &mut rgb_out[..n])?;
                    for i in 0..n {
                        dst_chunk[i] = [rgb_out[i][0], rgb_out[i][1], rgb_out[i][2], 0.0];
                    }
                }
            }
            (4, DecodedRow::U8(values)) => {
                for (dst_chunk, src_chunk) in out_pixels
                    .chunks_mut(TRANSFER_CHUNK_PIXELS)
                    .zip(values.as_chunks::<4>().0.chunks(TRANSFER_CHUNK_PIXELS))
                {
                    let n = src_chunk.len();
                    for (i, px) in src_chunk.iter().enumerate() {
                        rgb_u8[i] = [px[0], px[1], px[2]];
                    }
                    self.tone_map_u8_rgb_chunk(&rgb_u8[..n], kernels, &mut rgb_out[..n])?;
                    for i in 0..n {
                        let alpha = f32::from(src_chunk[i][3]) / 255.0;
                        dst_chunk[i] = [
                            rgb_out[i][0] * alpha,
                            rgb_out[i][1] * alpha,
                            rgb_out[i][2] * alpha,
                            alpha,
                        ];
                    }
                }
            }
            (1, DecodedRow::U8(values)) => {
                let gray_table: [f32; 256] = std::array::from_fn(|i| {
                    refine_tonemap_gray(
                        f64::from(u8::try_from(i).unwrap_or(u8::MAX)) / 255.0,
                        self.transfer,
                        self.params,
                    )
                });
                for (dst, &v) in out_pixels.iter_mut().zip(values) {
                    let g = gray_table[usize::from(v)];
                    *dst = [g, g, g, 0.0];
                }
            }
            (2, DecodedRow::U8(values)) => {
                let gray_table: [f32; 256] = std::array::from_fn(|i| {
                    refine_tonemap_gray(
                        f64::from(u8::try_from(i).unwrap_or(u8::MAX)) / 255.0,
                        self.transfer,
                        self.params,
                    )
                });
                for (dst, src) in out_pixels.iter_mut().zip(values.as_chunks::<2>().0) {
                    let alpha = f32::from(src[1]) / 255.0;
                    let ga = gray_table[usize::from(src[0])] * alpha;
                    *dst = [ga, ga, ga, alpha];
                }
            }
            _ => return Err(Error::UnsupportedLayout),
        }
        Ok(true)
    }

    fn convert(
        &self,
        row: DecodedRow<'_>,
        _scratch: &mut [f32],
        out: &mut [f32],
    ) -> Result<(), Error> {
        if row.sample_type() != self.input || !row.len().is_multiple_of(self.channels) {
            return Err(Error::IncompleteDecoderOutput);
        }
        let pixels = row.len() / self.channels;
        if out.len() != pixels * self.output_channels {
            return Err(Error::IncompleteDecoderOutput);
        }
        let kernels = Kernels::best();
        match row {
            DecodedRow::F32(values) => self.convert_f32_with_kernels(values, out, &kernels),
            DecodedRow::U8(values) => self.convert_u8_with_kernels(values, out, &kernels),
        }
    }
}

/// Streaming [`DecodeSource`] wrapper that decodes typed HDR (PQ/HLG) rows
/// into diffuse-white-relative linear-light sRGB (`[1, 8, 0, 1]`, `F32`)
/// without allocating a full-frame intermediate buffer.
///
/// Supports [`DecodeSource::defer_conversion`] so the parallel row executor
/// (`execute_fast` / `parallel_execute`) executes the EOTF, tone mapping, and
/// primaries matrix directly on worker threads with zero scratch allocations.
pub(crate) struct HdrToneMapSource<'a> {
    source: Box<dyn DecodeSource + 'a>,
    output: DecoderInfo,
    conversion: Arc<HdrRowConversion>,
    deferred: bool,
}

impl<'a> HdrToneMapSource<'a> {
    /// Wrap a typed HDR source for streaming tone mapping into linear-light
    /// sRGB, returning the wrapped source and its [`HdrToneMappingReport`].
    pub(crate) fn new(
        source: Box<dyn DecodeSource + 'a>,
        primaries: HdrPrimaries,
        transfer: HdrTransfer,
        options: HdrToneMapOptions,
    ) -> Result<(Self, HdrToneMappingReport), Error> {
        let info = source.info();
        let (channels, output_channels, output_layout) = match (info.layout, info.alpha) {
            (ChannelLayout::Rgb, AlphaMode::Opaque) => (3, 3, ChannelLayout::Rgb),
            (ChannelLayout::Rgba, AlphaMode::Straight) => (4, 4, ChannelLayout::Rgba),
            (ChannelLayout::Gray, AlphaMode::Opaque) => (1, 3, ChannelLayout::Rgb),
            (ChannelLayout::GrayAlpha, AlphaMode::Straight) => (2, 4, ChannelLayout::Rgba),
            (ChannelLayout::Rgba | ChannelLayout::GrayAlpha, _) => {
                return Err(Error::UnsupportedAlphaMode);
            }
            _ => return Err(Error::UnsupportedLayout),
        };
        let params = ToneMapParams::from_options_for(options, transfer);
        let report = HdrToneMappingReport {
            transfer,
            primaries,
            operator: options.operator,
            reference_white_nits: options.reference_white_nits,
            source_peak_nits: options.resolved_source_peak_nits_for(transfer),
            hlg_mode: (transfer == HdrTransfer::Hlg).then_some(options.hlg_mode),
        };
        let mut output = info.clone();
        output.layout = output_layout;
        output.sample = SampleType::F32;
        output.rendered_icc = None;
        output.rendered_cicp = Some([1, 8, 0, 1]);
        let conversion = Arc::new(HdrRowConversion {
            input: info.sample,
            channels,
            output_channels,
            transfer,
            primaries,
            params,
        });
        Ok((
            Self {
                source,
                output,
                conversion,
                deferred: false,
            },
            report,
        ))
    }
}

impl DecodeSource for HdrToneMapSource<'_> {
    fn info(&self) -> &DecoderInfo {
        &self.output
    }

    fn set_orientation_threads(&mut self, threads: usize) {
        self.source.set_orientation_threads(threads);
    }

    fn has_transposing_orientation(&self) -> bool {
        self.source.has_transposing_orientation()
    }

    fn streams_rows(&self) -> bool {
        self.source.streams_rows()
    }

    fn defer_conversion(&mut self) -> Option<Arc<dyn RowConversion>> {
        self.deferred = true;
        Some(Arc::clone(&self.conversion) as Arc<dyn RowConversion>)
    }

    fn set_downstream_headroom(&mut self, bytes: usize) {
        self.source.set_downstream_headroom(bytes);
    }

    fn read_region(
        &mut self,
        region: Rect,
        budget: &MemoryBudget,
        sink: &mut dyn FnMut(u32, DecodedRow<'_>) -> Result<(), Error>,
    ) -> Result<DecodeReport, Error> {
        let width = usize::try_from(region.width).map_err(|_| Error::GeometryOverflow)?;
        let input_len = width
            .checked_mul(self.conversion.channels)
            .ok_or(Error::GeometryOverflow)?;
        let output_channels = self.conversion.output_channels;
        let output_len = width
            .checked_mul(output_channels)
            .ok_or(Error::GeometryOverflow)?;
        let expected_sample = self.source.info().sample;
        let mut report = if self.deferred {
            self.source.read_region(region, budget, &mut |y, row| {
                if row.len() != input_len || row.sample_type() != expected_sample {
                    return Err(Error::IncompleteDecoderOutput);
                }
                sink(y, row)
            })?
        } else {
            let mut output = budget.allocate_typed::<f32>(output_len)?;
            let conversion = Arc::clone(&self.conversion);
            self.source.read_region(region, budget, &mut |y, row| {
                conversion.convert(row, &mut [], output.as_mut_slice())?;
                sink(y, DecodedRow::F32(output.as_slice()))
            })?
        };
        let pixel_bytes =
            u64::try_from(4 * output_channels).map_err(|_| Error::GeometryOverflow)?;
        report.output_sample_bytes = report
            .rows
            .checked_mul(u64::from(region.width))
            .and_then(|n| n.checked_mul(pixel_bytes))
            .ok_or(Error::GeometryOverflow)?;
        report.peak_engine_managed_bytes = budget.snapshot().peak;
        Ok(report)
    }
}

// ---------------------------------------------------------------------------
// Streaming HDR-to-HDR optical linear source (`HdrPolicy::Preserve`, ADR-0047).
// ---------------------------------------------------------------------------

struct HdrLinearRowConversion {
    input: SampleType,
    channels: usize,
    output_channels: usize,
    transfer: HdrTransfer,
}

impl HdrLinearRowConversion {
    #[inline]
    fn validate_alpha(alpha: f32) -> Result<f32, Error> {
        if !alpha.is_finite() || !(0.0..=1.0).contains(&alpha) {
            return Err(Error::InvalidAlphaValue);
        }
        Ok(alpha)
    }

    #[inline]
    fn decode_f32_slice(
        &self,
        src: &[f32],
        kernels: &Kernels,
        lin_buf: &mut [f64],
        out: &mut [f32],
    ) -> Result<(), Error> {
        match self.transfer {
            HdrTransfer::Pq => kernels.pq_eotf_unit(src, lin_buf),
            HdrTransfer::Hlg => kernels.hlg_inverse_oetf(src, lin_buf),
        }
        .map_err(kernel_error)?;
        for ((&raw, &decoded), dst) in src.iter().zip(lin_buf.iter()).zip(out.iter_mut()) {
            *dst = narrow_hdr_linear_sample(raw, decoded, self.transfer);
        }
        Ok(())
    }

    #[allow(clippy::too_many_lines)]
    fn convert_f32_with_kernels(
        &self,
        values: &[f32],
        out: &mut [f32],
        kernels: &Kernels,
    ) -> Result<(), Error> {
        let mut lin_buf = [0.0_f64; TRANSFER_CHUNK_PIXELS * 3];
        let mut rgb_in = [0.0_f32; TRANSFER_CHUNK_PIXELS * 3];
        let mut rgb_out = [0.0_f32; TRANSFER_CHUNK_PIXELS * 3];
        let mut gray_in = [0.0_f32; TRANSFER_CHUNK_PIXELS];
        let mut gray_out = [0.0_f32; TRANSFER_CHUNK_PIXELS];
        match self.channels {
            3 => {
                if max_abs_bits(values) >= 0x7F80_0000 {
                    return Err(Error::NonFinitePixelSample);
                }
                for (dst_chunk, src_chunk) in out
                    .chunks_mut(TRANSFER_CHUNK_PIXELS * 3)
                    .zip(values.chunks(TRANSFER_CHUNK_PIXELS * 3))
                {
                    let len = src_chunk.len();
                    self.decode_f32_slice(src_chunk, kernels, &mut lin_buf[..len], dst_chunk)?;
                }
            }
            4 => {
                for (dst_chunk, src_chunk) in out
                    .as_chunks_mut::<4>()
                    .0
                    .chunks_mut(TRANSFER_CHUNK_PIXELS)
                    .zip(values.as_chunks::<4>().0.chunks(TRANSFER_CHUNK_PIXELS))
                {
                    let n = src_chunk.len();
                    for (i, px) in src_chunk.iter().enumerate() {
                        Self::validate_alpha(px[3])?;
                        if !px[0].is_finite() || !px[1].is_finite() || !px[2].is_finite() {
                            return Err(Error::NonFinitePixelSample);
                        }
                        rgb_in[i * 3] = px[0];
                        rgb_in[i * 3 + 1] = px[1];
                        rgb_in[i * 3 + 2] = px[2];
                    }
                    let rgb_len = n * 3;
                    self.decode_f32_slice(
                        &rgb_in[..rgb_len],
                        kernels,
                        &mut lin_buf[..rgb_len],
                        &mut rgb_out[..rgb_len],
                    )?;
                    for i in 0..n {
                        dst_chunk[i] = [
                            rgb_out[i * 3],
                            rgb_out[i * 3 + 1],
                            rgb_out[i * 3 + 2],
                            src_chunk[i][3],
                        ];
                    }
                }
            }
            1 => {
                if max_abs_bits(values) >= 0x7F80_0000 {
                    return Err(Error::NonFinitePixelSample);
                }
                for (dst_chunk, src_chunk) in out
                    .as_chunks_mut::<3>()
                    .0
                    .chunks_mut(TRANSFER_CHUNK_PIXELS)
                    .zip(values.chunks(TRANSFER_CHUNK_PIXELS))
                {
                    let n = src_chunk.len();
                    self.decode_f32_slice(
                        src_chunk,
                        kernels,
                        &mut lin_buf[..n],
                        &mut gray_out[..n],
                    )?;
                    for i in 0..n {
                        let g = gray_out[i];
                        dst_chunk[i] = [g, g, g];
                    }
                }
            }
            2 => {
                for (dst_chunk, src_chunk) in out
                    .as_chunks_mut::<4>()
                    .0
                    .chunks_mut(TRANSFER_CHUNK_PIXELS)
                    .zip(values.as_chunks::<2>().0.chunks(TRANSFER_CHUNK_PIXELS))
                {
                    let n = src_chunk.len();
                    for (i, px) in src_chunk.iter().enumerate() {
                        Self::validate_alpha(px[1])?;
                        if !px[0].is_finite() {
                            return Err(Error::NonFinitePixelSample);
                        }
                        gray_in[i] = px[0];
                    }
                    self.decode_f32_slice(
                        &gray_in[..n],
                        kernels,
                        &mut lin_buf[..n],
                        &mut gray_out[..n],
                    )?;
                    for i in 0..n {
                        let g = gray_out[i];
                        dst_chunk[i] = [g, g, g, src_chunk[i][1]];
                    }
                }
            }
            _ => return Err(Error::UnsupportedLayout),
        }
        Ok(())
    }

    fn convert_u8(&self, values: &[u8], out: &mut [f32]) -> Result<(), Error> {
        let lut = hdr_u8_linear_f32_lut(self.transfer);
        match self.channels {
            3 => {
                for (dst, src) in out
                    .as_chunks_mut::<3>()
                    .0
                    .iter_mut()
                    .zip(values.as_chunks::<3>().0)
                {
                    *dst = [
                        lut[usize::from(src[0])],
                        lut[usize::from(src[1])],
                        lut[usize::from(src[2])],
                    ];
                }
            }
            4 => {
                for (dst, src) in out
                    .as_chunks_mut::<4>()
                    .0
                    .iter_mut()
                    .zip(values.as_chunks::<4>().0)
                {
                    let alpha = f32::from(src[3]) / 255.0;
                    *dst = [
                        lut[usize::from(src[0])],
                        lut[usize::from(src[1])],
                        lut[usize::from(src[2])],
                        alpha,
                    ];
                }
            }
            1 => {
                for (dst, &v) in out.as_chunks_mut::<3>().0.iter_mut().zip(values) {
                    let g = lut[usize::from(v)];
                    *dst = [g, g, g];
                }
            }
            2 => {
                for (dst, src) in out
                    .as_chunks_mut::<4>()
                    .0
                    .iter_mut()
                    .zip(values.as_chunks::<2>().0)
                {
                    let alpha = f32::from(src[1]) / 255.0;
                    let g = lut[usize::from(src[0])];
                    *dst = [g, g, g, alpha];
                }
            }
            _ => return Err(Error::UnsupportedLayout),
        }
        Ok(())
    }
}

impl RowConversion for HdrLinearRowConversion {
    fn input_sample(&self) -> SampleType {
        self.input
    }

    fn input_channels(&self) -> usize {
        self.channels
    }

    fn scratch_channels(&self) -> (usize, usize) {
        (0, 0)
    }

    #[allow(clippy::too_many_lines)]
    fn convert_to_linear_rgba(
        &self,
        row: DecodedRow<'_>,
        linear: &mut [f32],
        kernels: &Kernels,
    ) -> Result<bool, Error> {
        if row.sample_type() != self.input || !row.len().is_multiple_of(self.channels) {
            return Err(Error::IncompleteDecoderOutput);
        }
        let pixels = row.len() / self.channels;
        if linear.len() != pixels * 4 {
            return Err(Error::IncompleteDecoderOutput);
        }
        let out_pixels = linear.as_chunks_mut::<4>().0;
        let mut lin_buf = [0.0_f64; TRANSFER_CHUNK_PIXELS * 3];
        let mut rgb_in = [0.0_f32; TRANSFER_CHUNK_PIXELS * 3];
        let mut rgb_out = [0.0_f32; TRANSFER_CHUNK_PIXELS * 3];
        let mut gray_in = [0.0_f32; TRANSFER_CHUNK_PIXELS];
        let mut gray_out = [0.0_f32; TRANSFER_CHUNK_PIXELS];

        match (self.channels, row) {
            (3, DecodedRow::F32(values)) => {
                if max_abs_bits(values) >= 0x7F80_0000 {
                    return Err(Error::NonFinitePixelSample);
                }
                for (dst_chunk, src_chunk) in out_pixels
                    .chunks_mut(TRANSFER_CHUNK_PIXELS)
                    .zip(values.chunks(TRANSFER_CHUNK_PIXELS * 3))
                {
                    let n = dst_chunk.len();
                    let rgb_len = n * 3;
                    self.decode_f32_slice(
                        src_chunk,
                        kernels,
                        &mut lin_buf[..rgb_len],
                        &mut rgb_out[..rgb_len],
                    )?;
                    for i in 0..n {
                        dst_chunk[i] =
                            [rgb_out[i * 3], rgb_out[i * 3 + 1], rgb_out[i * 3 + 2], 0.0];
                    }
                }
            }
            (4, DecodedRow::F32(values)) => {
                for (dst_chunk, src_chunk) in out_pixels
                    .chunks_mut(TRANSFER_CHUNK_PIXELS)
                    .zip(values.as_chunks::<4>().0.chunks(TRANSFER_CHUNK_PIXELS))
                {
                    let n = src_chunk.len();
                    for (i, px) in src_chunk.iter().enumerate() {
                        Self::validate_alpha(px[3])?;
                        if !px[0].is_finite() || !px[1].is_finite() || !px[2].is_finite() {
                            return Err(Error::NonFinitePixelSample);
                        }
                        rgb_in[i * 3] = px[0];
                        rgb_in[i * 3 + 1] = px[1];
                        rgb_in[i * 3 + 2] = px[2];
                    }
                    let rgb_len = n * 3;
                    self.decode_f32_slice(
                        &rgb_in[..rgb_len],
                        kernels,
                        &mut lin_buf[..rgb_len],
                        &mut rgb_out[..rgb_len],
                    )?;
                    for i in 0..n {
                        let alpha = src_chunk[i][3];
                        dst_chunk[i] = [
                            rgb_out[i * 3] * alpha,
                            rgb_out[i * 3 + 1] * alpha,
                            rgb_out[i * 3 + 2] * alpha,
                            alpha,
                        ];
                    }
                }
            }
            (1, DecodedRow::F32(values)) => {
                if max_abs_bits(values) >= 0x7F80_0000 {
                    return Err(Error::NonFinitePixelSample);
                }
                for (dst_chunk, src_chunk) in out_pixels
                    .chunks_mut(TRANSFER_CHUNK_PIXELS)
                    .zip(values.chunks(TRANSFER_CHUNK_PIXELS))
                {
                    let n = src_chunk.len();
                    self.decode_f32_slice(
                        src_chunk,
                        kernels,
                        &mut lin_buf[..n],
                        &mut gray_out[..n],
                    )?;
                    for i in 0..n {
                        let g = gray_out[i];
                        dst_chunk[i] = [g, g, g, 0.0];
                    }
                }
            }
            (2, DecodedRow::F32(values)) => {
                for (dst_chunk, src_chunk) in out_pixels
                    .chunks_mut(TRANSFER_CHUNK_PIXELS)
                    .zip(values.as_chunks::<2>().0.chunks(TRANSFER_CHUNK_PIXELS))
                {
                    let n = src_chunk.len();
                    for (i, px) in src_chunk.iter().enumerate() {
                        Self::validate_alpha(px[1])?;
                        if !px[0].is_finite() {
                            return Err(Error::NonFinitePixelSample);
                        }
                        gray_in[i] = px[0];
                    }
                    self.decode_f32_slice(
                        &gray_in[..n],
                        kernels,
                        &mut lin_buf[..n],
                        &mut gray_out[..n],
                    )?;
                    for i in 0..n {
                        let alpha = src_chunk[i][1];
                        let ga = gray_out[i] * alpha;
                        dst_chunk[i] = [ga, ga, ga, alpha];
                    }
                }
            }
            (3, DecodedRow::U8(values)) => {
                let lut = hdr_u8_linear_f32_lut(self.transfer);
                for (dst, src) in out_pixels.iter_mut().zip(values.as_chunks::<3>().0) {
                    *dst = [
                        lut[usize::from(src[0])],
                        lut[usize::from(src[1])],
                        lut[usize::from(src[2])],
                        0.0,
                    ];
                }
            }
            (4, DecodedRow::U8(values)) => {
                let lut = hdr_u8_linear_f32_lut(self.transfer);
                for (dst, src) in out_pixels.iter_mut().zip(values.as_chunks::<4>().0) {
                    let alpha = f32::from(src[3]) / 255.0;
                    *dst = [
                        lut[usize::from(src[0])] * alpha,
                        lut[usize::from(src[1])] * alpha,
                        lut[usize::from(src[2])] * alpha,
                        alpha,
                    ];
                }
            }
            (1, DecodedRow::U8(values)) => {
                let lut = hdr_u8_linear_f32_lut(self.transfer);
                for (dst, &v) in out_pixels.iter_mut().zip(values) {
                    let g = lut[usize::from(v)];
                    *dst = [g, g, g, 0.0];
                }
            }
            (2, DecodedRow::U8(values)) => {
                let lut = hdr_u8_linear_f32_lut(self.transfer);
                for (dst, src) in out_pixels.iter_mut().zip(values.as_chunks::<2>().0) {
                    let alpha = f32::from(src[1]) / 255.0;
                    let ga = lut[usize::from(src[0])] * alpha;
                    *dst = [ga, ga, ga, alpha];
                }
            }
            _ => return Err(Error::UnsupportedLayout),
        }
        Ok(true)
    }

    fn convert(
        &self,
        row: DecodedRow<'_>,
        _scratch: &mut [f32],
        out: &mut [f32],
    ) -> Result<(), Error> {
        if row.sample_type() != self.input || !row.len().is_multiple_of(self.channels) {
            return Err(Error::IncompleteDecoderOutput);
        }
        let pixels = row.len() / self.channels;
        if out.len() != pixels * self.output_channels {
            return Err(Error::IncompleteDecoderOutput);
        }
        let kernels = Kernels::best();
        match row {
            DecodedRow::F32(values) => self.convert_f32_with_kernels(values, out, &kernels),
            DecodedRow::U8(values) => self.convert_u8(values, out),
        }
    }
}

/// Streaming [`DecodeSource`] wrapper for [`HdrPolicy::Preserve`] that decodes
/// typed HDR (PQ/HLG) rows into normalized optical linear light (`[0, 1]`,
/// `F32`) in the input's native primaries so resampling runs in true linear
/// light without tone mapping or gamut collapse (ADR-0047).
pub(crate) struct HdrLinearSource<'a> {
    source: Box<dyn DecodeSource + 'a>,
    output: DecoderInfo,
    conversion: Arc<HdrLinearRowConversion>,
    deferred: bool,
}

impl<'a> HdrLinearSource<'a> {
    pub(crate) fn new(
        source: Box<dyn DecodeSource + 'a>,
        transfer: HdrTransfer,
    ) -> Result<Self, Error> {
        let info = source.info();
        let (channels, output_channels, output_layout) = match (info.layout, info.alpha) {
            (ChannelLayout::Rgb, AlphaMode::Opaque) => (3, 3, ChannelLayout::Rgb),
            (ChannelLayout::Rgba, AlphaMode::Straight) => (4, 4, ChannelLayout::Rgba),
            (ChannelLayout::Gray, AlphaMode::Opaque) => (1, 3, ChannelLayout::Rgb),
            (ChannelLayout::GrayAlpha, AlphaMode::Straight) => (2, 4, ChannelLayout::Rgba),
            (ChannelLayout::Rgba | ChannelLayout::GrayAlpha, _) => {
                return Err(Error::UnsupportedAlphaMode);
            }
            _ => return Err(Error::UnsupportedLayout),
        };
        let mut output = info.clone();
        output.layout = output_layout;
        output.sample = SampleType::F32;
        output.rendered_icc = None;
        // Internal linear-light tag so the private graph passes linear samples
        // straight through to the resampler without applying an sRGB transfer
        // or primaries matrix; the executors re-encode with `OutputTransfer`.
        output.rendered_cicp = Some([1, 8, 0, 1]);
        let conversion = Arc::new(HdrLinearRowConversion {
            input: info.sample,
            channels,
            output_channels,
            transfer,
        });
        Ok(Self {
            source,
            output,
            conversion,
            deferred: false,
        })
    }
}

impl DecodeSource for HdrLinearSource<'_> {
    fn info(&self) -> &DecoderInfo {
        &self.output
    }

    fn set_orientation_threads(&mut self, threads: usize) {
        self.source.set_orientation_threads(threads);
    }

    fn has_transposing_orientation(&self) -> bool {
        self.source.has_transposing_orientation()
    }

    fn streams_rows(&self) -> bool {
        self.source.streams_rows()
    }

    fn defer_conversion(&mut self) -> Option<Arc<dyn RowConversion>> {
        self.deferred = true;
        Some(Arc::clone(&self.conversion) as Arc<dyn RowConversion>)
    }

    fn set_downstream_headroom(&mut self, bytes: usize) {
        self.source.set_downstream_headroom(bytes);
    }

    fn read_region(
        &mut self,
        region: Rect,
        budget: &MemoryBudget,
        sink: &mut dyn FnMut(u32, DecodedRow<'_>) -> Result<(), Error>,
    ) -> Result<DecodeReport, Error> {
        let width = usize::try_from(region.width).map_err(|_| Error::GeometryOverflow)?;
        let input_len = width
            .checked_mul(self.conversion.channels)
            .ok_or(Error::GeometryOverflow)?;
        let output_channels = self.conversion.output_channels;
        let output_len = width
            .checked_mul(output_channels)
            .ok_or(Error::GeometryOverflow)?;
        let expected_sample = self.source.info().sample;
        let mut report = if self.deferred {
            self.source.read_region(region, budget, &mut |y, row| {
                if row.len() != input_len || row.sample_type() != expected_sample {
                    return Err(Error::IncompleteDecoderOutput);
                }
                sink(y, row)
            })?
        } else {
            let mut output = budget.allocate_typed::<f32>(output_len)?;
            let conversion = Arc::clone(&self.conversion);
            self.source.read_region(region, budget, &mut |y, row| {
                conversion.convert(row, &mut [], output.as_mut_slice())?;
                sink(y, DecodedRow::F32(output.as_slice()))
            })?
        };
        let pixel_bytes =
            u64::try_from(4 * output_channels).map_err(|_| Error::GeometryOverflow)?;
        report.output_sample_bytes = report
            .rows
            .checked_mul(u64::from(region.width))
            .and_then(|n| n.checked_mul(pixel_bytes))
            .ok_or(Error::GeometryOverflow)?;
        report.peak_engine_managed_bytes = budget.snapshot().peak;
        Ok(report)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::decoder::{CodecWork, DecodeAccess};
    use crate::geometry::Size;

    #[test]
    fn pq_eotf_and_oetf_match_st2084_reference_points() {
        assert_eq!(pq_eotf_nits(0.0), 0.0);
        assert_eq!(pq_oetf_from_nits(0.0), 0.0);
        assert!((pq_eotf_nits(1.0) - 10_000.0).abs() < 1e-6);
        assert!((pq_oetf_from_nits(10_000.0) - 1.0).abs() < 1e-12);
        // ITU-R BT.2408 Table 1: 203 nits <-> 0.58068888 PQ signal.
        let pq_203 = pq_oetf_from_nits(203.0);
        assert!((pq_203 - 0.580_688_88).abs() < 1e-6, "pq_203={pq_203}");
        assert!((pq_eotf_nits(pq_203) - 203.0).abs() < 1e-9);
        // Round-trip across the entire [0, 1] signal domain.
        for step in 0..=1000 {
            let e = f64::from(step) / 1000.0;
            let nits = pq_eotf_nits(e);
            let back = pq_oetf_from_nits(nits);
            assert!((back - e).abs() < 1e-11, "e={e} nits={nits} back={back}");
        }
        // Slight out-of-range finite values clamp safely without NaN.
        assert_eq!(pq_eotf_nits(-0.05), 0.0);
        assert!((pq_eotf_nits(1.05) - 10_000.0).abs() < 1e-6);
    }

    #[test]
    fn hlg_inverse_oetf_and_ootf_match_bt2100_and_bt2408() {
        assert_eq!(hlg_inverse_oetf(0.0), 0.0);
        // Continuity at E' = 0.5 (scene light = 1/12).
        let at_half = hlg_inverse_oetf(0.5);
        let above_half = hlg_inverse_oetf(0.5 + 1e-12);
        assert!((at_half - 1.0 / 12.0).abs() < 1e-12);
        assert!((above_half - at_half).abs() < 1e-9);
        assert!((hlg_inverse_oetf(1.0) - 1.0).abs() < 1e-7);
        // System gamma is exact 1.2 at 1000 nits.
        assert!((hlg_system_gamma(1000.0) - 1.2).abs() < 1e-12);
        // ITU-R BT.2408: 75% HLG signal at 1000-nit peak display is ~203.15 cd/m^2
        // (rounded to 203 cd/m^2 as the nominal diffuse reference white).
        for primaries in [
            HdrPrimaries::Srgb,
            HdrPrimaries::DisplayP3,
            HdrPrimaries::Bt2020,
        ] {
            let nits = hlg_eotf_nits([0.75, 0.75, 0.75], primaries, 1000.0);
            for ch in nits {
                assert!((ch - 203.152_146).abs() < 1e-4, "{primaries:?}: {nits:?}");
                assert!((ch - 203.0).abs() < 0.2, "{primaries:?}: {nits:?}");
            }
            let peak = hlg_eotf_nits([1.0, 1.0, 1.0], primaries, 1000.0);
            for ch in peak {
                assert!((ch - 1000.0).abs() < 1e-4, "{primaries:?}: {peak:?}");
            }
            assert_eq!(
                hlg_eotf_nits([0.0, 0.0, 0.0], primaries, 1000.0),
                [0.0, 0.0, 0.0]
            );
        }
    }

    #[test]
    fn bt2020_to_srgb_preserves_d65_white_and_matches_expected_primaries() {
        let white = bt2020_linear_to_srgb_linear([1.0, 1.0, 1.0]);
        for c in white {
            assert!((c - 1.0).abs() < 1e-12, "white={white:?}");
        }
        // Known W3C CSS Color 4 Rec.2020 -> linear sRGB matrix entries:
        // R: [ 1.6604910, -0.1245505, -0.0181508]
        let red = bt2020_linear_to_srgb_linear([1.0, 0.0, 0.0]);
        assert!((red[0] - 1.660_491_0).abs() < 1e-5, "red={red:?}");
        assert!((red[1] - (-0.124_550_5)).abs() < 1e-5, "red={red:?}");
        assert!((red[2] - (-0.018_150_8)).abs() < 1e-5, "red={red:?}");
        // Luma weights sum to 1.0 for every primary set.
        for primaries in [
            HdrPrimaries::Srgb,
            HdrPrimaries::DisplayP3,
            HdrPrimaries::Bt2020,
        ] {
            let w = luma_weights(primaries);
            let sum = w[0] + w[1] + w[2];
            assert!((sum - 1.0).abs() < 1e-12, "{primaries:?}: sum={sum}");
        }
    }

    #[test]
    fn all_operators_are_strictly_monotonic_bounded_and_black_white_anchored() {
        let configs = [
            HdrToneMapOptions::default(),
            HdrToneMapOptions::default()
                .with_reference_white_nits(100.0)
                .with_source_peak_nits(Some(4000.0)),
            // Extreme ratio where knee_start clamps to 0.0; slope clamp must keep monotonicity.
            HdrToneMapOptions::default()
                .with_reference_white_nits(10.0)
                .with_source_peak_nits(Some(10_000.0)),
            // Equal white and peak: no highlight compression above white.
            HdrToneMapOptions::default()
                .with_reference_white_nits(203.0)
                .with_source_peak_nits(Some(203.0)),
        ];
        for base in configs {
            for op in [
                ToneMapOperator::Bt2408Eetf,
                ToneMapOperator::Reinhard,
                ToneMapOperator::Hable,
            ] {
                let opts = base.with_operator(op);
                opts.validate().unwrap();
                let params = ToneMapParams::from_options(opts);
                assert_eq!(params.map_nits_to_sdr_linear(0.0), 0.0);
                let at_peak = params.map_nits_to_sdr_linear(params.source_peak_nits);
                assert!((at_peak - 1.0).abs() < 1e-6, "{opts:?}: at_peak={at_peak}");
                let mut prev = 0.0;
                for i in 1..=200 {
                    let frac = f64::from(i) / 200.0;
                    let nits = params.source_peak_nits * frac;
                    let mapped = params.map_nits_to_sdr_linear(nits);
                    assert!(mapped.is_finite(), "{opts:?} nits={nits}");
                    assert!(
                        (0.0..=1.0).contains(&mapped),
                        "{opts:?} nits={nits} mapped={mapped}"
                    );
                    assert!(
                        mapped >= prev - 1e-12,
                        "non-monotonic {opts:?}: prev={prev} mapped={mapped} at nits={nits}"
                    );
                    prev = mapped;
                }
            }
        }
        // BT.2408 preserves 18% diffuse mid-gray (36.54 nits) 1:1 below the knee.
        let bt = ToneMapParams::from_options(HdrToneMapOptions::default());
        let mid_gray = bt.map_nits_to_sdr_linear(0.18 * 203.0);
        assert!((mid_gray - 0.18).abs() < 1e-9, "mid_gray={mid_gray}");
        // Diffuse white (203 nits) rolls smoothly onto the shoulder (~0.785 linear).
        let white = bt.map_nits_to_sdr_linear(203.0);
        assert!(white > 0.70 && white < 0.90, "white={white}");
    }

    #[test]
    fn option_validation_rejects_invalid_and_non_finite_nits() {
        for bad in [
            HdrToneMapOptions::default().with_reference_white_nits(0.0),
            HdrToneMapOptions::default().with_reference_white_nits(-100.0),
            HdrToneMapOptions::default().with_reference_white_nits(5.0),
            HdrToneMapOptions::default().with_reference_white_nits(10_001.0),
            HdrToneMapOptions::default().with_reference_white_nits(f32::NAN),
            HdrToneMapOptions::default().with_reference_white_nits(f32::INFINITY),
            HdrToneMapOptions::default().with_source_peak_nits(Some(100.0)), // < 203
            HdrToneMapOptions::default().with_source_peak_nits(Some(10_001.0)),
            HdrToneMapOptions::default().with_source_peak_nits(Some(f32::NAN)),
            HdrToneMapOptions::default().with_source_peak_nits(Some(f32::INFINITY)),
        ] {
            let err = bad.validate().unwrap_err();
            assert_eq!(err.kind(), ProcessingErrorKind::InvalidOptions, "{bad:?}");
        }
    }

    struct MemHdrSource {
        info: DecoderInfo,
        u8_row: Vec<u8>,
        f32_row: Vec<f32>,
    }

    impl DecodeSource for MemHdrSource {
        fn info(&self) -> &DecoderInfo {
            &self.info
        }
        fn read_region(
            &mut self,
            region: Rect,
            _budget: &MemoryBudget,
            sink: &mut dyn FnMut(u32, DecodedRow<'_>) -> Result<(), Error>,
        ) -> Result<DecodeReport, Error> {
            let row = match self.info.sample {
                SampleType::U8 => DecodedRow::U8(&self.u8_row),
                SampleType::F32 => DecodedRow::F32(&self.f32_row),
            };
            sink(region.y, row)?;
            Ok(DecodeReport {
                requested: region,
                access: DecodeAccess::CodecRegionRequest,
                rows: 1,
                output_sample_bytes: 0,
                known_full_frame_buffers: 0,
                peak_engine_managed_bytes: 0,
                opaque_codec_memory_unbounded: false,
                engine_buffer_bytes: 0,
                engine_copied_bytes: 0,
                work: CodecWork::region_at_least(region),
            })
        }
    }

    fn assert_direct_matches_deferred(
        layout: ChannelLayout,
        alpha: AlphaMode,
        sample: SampleType,
        u8_row: Vec<u8>,
        f32_row: Vec<f32>,
    ) {
        let opts = HdrToneMapOptions::default();
        let info = DecoderInfo {
            size: Size::new(3, 1).unwrap(),
            layout,
            sample,
            depth: 10,
            access: DecodeAccess::CodecRegionRequest,
            alpha,
            rendered_icc: None,
            rendered_cicp: Some([9, 16, 0, 1]),
        };
        let budget = MemoryBudget::new(1 << 20);
        let region = Rect::new(0, 0, 3, 1).unwrap();
        let (mut direct, _) = HdrToneMapSource::new(
            Box::new(MemHdrSource {
                info: info.clone(),
                u8_row: u8_row.clone(),
                f32_row: f32_row.clone(),
            }),
            HdrPrimaries::Bt2020,
            HdrTransfer::Pq,
            opts,
        )
        .unwrap();
        let mut direct_out = Vec::new();
        direct
            .read_region(region, &budget, &mut |_, row| {
                let DecodedRow::F32(s) = row else {
                    panic!("expected F32");
                };
                direct_out.extend_from_slice(s);
                Ok(())
            })
            .unwrap();

        let (mut deferred, _) = HdrToneMapSource::new(
            Box::new(MemHdrSource {
                info,
                u8_row,
                f32_row,
            }),
            HdrPrimaries::Bt2020,
            HdrTransfer::Pq,
            opts,
        )
        .unwrap();
        let conv = deferred.defer_conversion().unwrap();
        let kernels = Kernels::best();
        let mut linear_out = vec![0.0_f32; 3 * 4];
        deferred
            .read_region(region, &budget, &mut |_, row| {
                assert!(conv.convert_to_linear_rgba(row, &mut linear_out, &kernels)?);
                Ok(())
            })
            .unwrap();

        let out_ch = usize::from(direct.info().layout.channels());
        for px in 0..3 {
            if out_ch == 3 {
                assert_eq!(linear_out[px * 4].to_bits(), direct_out[px * 3].to_bits());
                assert_eq!(
                    linear_out[px * 4 + 1].to_bits(),
                    direct_out[px * 3 + 1].to_bits()
                );
                assert_eq!(
                    linear_out[px * 4 + 2].to_bits(),
                    direct_out[px * 3 + 2].to_bits()
                );
                assert_eq!(linear_out[px * 4 + 3].to_bits(), 0.0_f32.to_bits());
            } else {
                let a = direct_out[px * 4 + 3];
                assert_eq!(
                    linear_out[px * 4].to_bits(),
                    (direct_out[px * 4] * a).to_bits()
                );
                assert_eq!(
                    linear_out[px * 4 + 1].to_bits(),
                    (direct_out[px * 4 + 1] * a).to_bits()
                );
                assert_eq!(
                    linear_out[px * 4 + 2].to_bits(),
                    (direct_out[px * 4 + 2] * a).to_bits()
                );
                assert_eq!(linear_out[px * 4 + 3].to_bits(), a.to_bits());
            }
        }
    }

    #[test]
    fn deferred_and_direct_conversions_are_bit_identical_across_layouts() {
        assert_direct_matches_deferred(
            ChannelLayout::Rgb,
            AlphaMode::Opaque,
            SampleType::F32,
            vec![],
            vec![0.0, 0.0, 0.0, 0.58, 0.58, 0.58, 0.75, 0.4, 0.2],
        );
        assert_direct_matches_deferred(
            ChannelLayout::Rgba,
            AlphaMode::Straight,
            SampleType::F32,
            vec![],
            vec![
                0.0, 0.0, 0.0, 0.0, 0.58, 0.58, 0.58, 0.5, 0.75, 0.4, 0.2, 1.0,
            ],
        );
        assert_direct_matches_deferred(
            ChannelLayout::Gray,
            AlphaMode::Opaque,
            SampleType::U8,
            vec![0, 148, 255],
            vec![],
        );
        assert_direct_matches_deferred(
            ChannelLayout::GrayAlpha,
            AlphaMode::Straight,
            SampleType::U8,
            vec![0, 0, 148, 128, 255, 255],
            vec![],
        );
    }

    #[test]
    fn pq_and_hlg_round_trip_every_10bit_and_12bit_codeword_through_f32() {
        for transfer in [HdrTransfer::Pq, HdrTransfer::Hlg] {
            for depth in [10_u8, 12_u8] {
                let max = max_code(depth);
                for code in 0..=max {
                    let e = f64::from(code) / f64::from(max);
                    #[allow(clippy::cast_possible_truncation)]
                    let linear_f32 = match transfer {
                        HdrTransfer::Pq => pq_eotf_unit(e) as f32,
                        HdrTransfer::Hlg => hlg_inverse_oetf(e) as f32,
                    };
                    let back = encode_linear_hdr(f64::from(linear_f32), transfer, max).unwrap();
                    assert_eq!(
                        back, code,
                        "{transfer:?} {depth}-bit codeword {code} drifted to {back}"
                    );
                }
            }
        }
    }

    #[test]
    fn hlg_scene_referred_anchors_75_percent_at_reference_white_without_ootf() {
        let scene_203 = hlg_scene_nits([0.75, 0.75, 0.75], 203.0);
        for ch in scene_203 {
            assert!((ch - 203.0).abs() < 1e-9, "{scene_203:?}");
        }
        // Without OOTF (gamma=1.0 vs display gamma=1.2), mid-tones below 75%
        // are brighter in scene-referred mode than after display OOTF contrast
        // expansion.
        let opts_display =
            HdrToneMapOptions::default().with_hlg_mode(HlgReferenceMode::DisplayReferred);
        let opts_scene =
            HdrToneMapOptions::default().with_hlg_mode(HlgReferenceMode::SceneReferred);
        let params_display = ToneMapParams::from_options_for(opts_display, HdrTransfer::Hlg);
        let params_scene = ToneMapParams::from_options_for(opts_scene, HdrTransfer::Hlg);
        let mid_display = tone_map_rgb_to_linear_srgb(
            [0.5, 0.5, 0.5],
            HdrTransfer::Hlg,
            HdrPrimaries::Bt2020,
            params_display,
        )
        .unwrap();
        let mid_scene = tone_map_rgb_to_linear_srgb(
            [0.5, 0.5, 0.5],
            HdrTransfer::Hlg,
            HdrPrimaries::Bt2020,
            params_scene,
        )
        .unwrap();
        assert!(
            mid_scene[0] > mid_display[0] + 0.05,
            "scene={mid_scene:?} display={mid_display:?}"
        );
        // Peak HLG 1.0 maps to 1.0 SDR linear white in both modes.
        let peak_scene = tone_map_rgb_to_linear_srgb(
            [1.0, 1.0, 1.0],
            HdrTransfer::Hlg,
            HdrPrimaries::Bt2020,
            params_scene,
        )
        .unwrap();
        assert!((peak_scene[0] - 1.0).abs() < 1e-5, "{peak_scene:?}");
    }

    #[test]
    #[allow(clippy::too_many_lines)]
    fn hdr_linear_source_direct_matches_deferred_across_layouts() {
        for transfer in [HdrTransfer::Pq, HdrTransfer::Hlg] {
            for (layout, alpha, sample, u8_row, f32_row) in [
                (
                    ChannelLayout::Rgb,
                    AlphaMode::Opaque,
                    SampleType::F32,
                    vec![],
                    vec![0.0, 0.0, 0.0, 0.58, 0.58, 0.58, 0.85, 0.4, 0.2],
                ),
                (
                    ChannelLayout::Rgba,
                    AlphaMode::Straight,
                    SampleType::F32,
                    vec![],
                    vec![
                        0.0, 0.0, 0.0, 0.0, 0.58, 0.58, 0.58, 0.5, 0.85, 0.4, 0.2, 1.0,
                    ],
                ),
                (
                    ChannelLayout::Gray,
                    AlphaMode::Opaque,
                    SampleType::U8,
                    vec![0, 148, 255],
                    vec![],
                ),
                (
                    ChannelLayout::GrayAlpha,
                    AlphaMode::Straight,
                    SampleType::U8,
                    vec![0, 0, 148, 128, 255, 255],
                    vec![],
                ),
            ] {
                let info = DecoderInfo {
                    size: Size::new(3, 1).unwrap(),
                    layout,
                    sample,
                    depth: 10,
                    access: DecodeAccess::CodecRegionRequest,
                    alpha,
                    rendered_icc: None,
                    rendered_cicp: Some([
                        9,
                        if transfer == HdrTransfer::Pq { 16 } else { 18 },
                        0,
                        1,
                    ]),
                };
                let budget = MemoryBudget::new(1 << 20);
                let region = Rect::new(0, 0, 3, 1).unwrap();
                let mut direct = HdrLinearSource::new(
                    Box::new(MemHdrSource {
                        info: info.clone(),
                        u8_row: u8_row.clone(),
                        f32_row: f32_row.clone(),
                    }),
                    transfer,
                )
                .unwrap();
                let mut direct_out = Vec::new();
                direct
                    .read_region(region, &budget, &mut |_, row| {
                        let DecodedRow::F32(s) = row else {
                            panic!("expected F32");
                        };
                        direct_out.extend_from_slice(s);
                        Ok(())
                    })
                    .unwrap();

                let mut deferred = HdrLinearSource::new(
                    Box::new(MemHdrSource {
                        info,
                        u8_row,
                        f32_row,
                    }),
                    transfer,
                )
                .unwrap();
                let conv = deferred.defer_conversion().unwrap();
                let kernels = Kernels::best();
                let mut linear_out = vec![0.0_f32; 3 * 4];
                deferred
                    .read_region(region, &budget, &mut |_, row| {
                        assert!(conv.convert_to_linear_rgba(row, &mut linear_out, &kernels)?);
                        Ok(())
                    })
                    .unwrap();

                let out_ch = usize::from(direct.info().layout.channels());
                for px in 0..3 {
                    if out_ch == 3 {
                        assert_eq!(linear_out[px * 4].to_bits(), direct_out[px * 3].to_bits());
                        assert_eq!(
                            linear_out[px * 4 + 1].to_bits(),
                            direct_out[px * 3 + 1].to_bits()
                        );
                        assert_eq!(
                            linear_out[px * 4 + 2].to_bits(),
                            direct_out[px * 3 + 2].to_bits()
                        );
                        assert_eq!(linear_out[px * 4 + 3].to_bits(), 0.0_f32.to_bits());
                    } else {
                        let a = direct_out[px * 4 + 3];
                        assert_eq!(
                            linear_out[px * 4].to_bits(),
                            (direct_out[px * 4] * a).to_bits()
                        );
                        assert_eq!(
                            linear_out[px * 4 + 1].to_bits(),
                            (direct_out[px * 4 + 1] * a).to_bits()
                        );
                        assert_eq!(
                            linear_out[px * 4 + 2].to_bits(),
                            (direct_out[px * 4 + 2] * a).to_bits()
                        );
                        assert_eq!(linear_out[px * 4 + 3].to_bits(), a.to_bits());
                    }
                }
            }
        }
    }

    #[test]
    #[allow(clippy::too_many_lines)]
    fn hdr_output_tables_match_reference_on_every_threshold_and_edge_case() {
        for transfer in [HdrTransfer::Pq, HdrTransfer::Hlg] {
            for depth in [10_u8, 12_u8] {
                let table = hdr_output_table(transfer, depth).expect("10/12-bit table exists");
                let max = max_code(depth);
                assert_eq!(table.max, max);
                // Every single threshold boundary: `t - 1` must encode to `c - 1`,
                // `t` must encode to `c`, and `t + 1` must match reference.
                for code in 1..=max {
                    let t = table.threshold[usize::from(code)];
                    assert!(t > 0, "{transfer:?} {depth}-bit threshold[{code}] == 0");
                    assert!(
                        t >= table.threshold[usize::from(code) - 1],
                        "{transfer:?} {depth}-bit threshold[{code}] not monotone"
                    );
                    for delta in -2_i32..=2 {
                        let bits = t.wrapping_add_signed(delta);
                        let val = f32::from_bits(bits);
                        if val.is_finite() {
                            let expected =
                                encode_linear_hdr(f64::from(val), transfer, max).unwrap();
                            let actual = table.encode(val);
                            assert_eq!(
                                actual, expected,
                                "{transfer:?} {depth}b code={code} delta={delta} bits={bits:#010x} val={val}"
                            );
                        }
                    }
                }
                // Edge cases: negative, -0, +0, subnormals, MIN_POSITIVE, 1.0, overshoot.
                for val in [
                    -100.0_f32,
                    -f32::MIN_POSITIVE,
                    -0.0,
                    0.0,
                    f32::from_bits(1),
                    f32::from_bits(0x0040_0000),
                    f32::MIN_POSITIVE,
                    1.0_f32.next_down(),
                    1.0,
                    1.0_f32.next_up(),
                    2.5,
                ] {
                    let expected = encode_linear_hdr(f64::from(val), transfer, max).unwrap();
                    assert_eq!(
                        table.encode(val),
                        expected,
                        "{transfer:?} {depth}b val={val}"
                    );
                }
            }
        }

        // Verify `quantize_row_hdr` across all depths 10..=16, opaque & straight alpha,
        // including zero alpha, alpha overflow (`c / alpha = +inf`), and non-finite rejection.
        let acc = [
            -0.1_f32, 0.0, 0.5, 1.0, 0.01, 0.25, 1.2, 0.5, 0.9, 0.8, 0.7, 0.0, 1.0, 1e-4, 0.5,
            1e-30,
        ];
        for kernels in Kernels::available() {
            for transfer in [HdrTransfer::Pq, HdrTransfer::Hlg] {
                for depth in 10..=16_u8 {
                    let max = max_code(depth);
                    let scale = f32::from(max);
                    let mut out_rgb = vec![0_u16; acc.len()];
                    quantize_row_hdr::<3>(&acc, &mut out_rgb, depth, transfer, &kernels).unwrap();
                    let mut out_rgba = vec![0_u16; acc.len()];
                    quantize_row_hdr::<4>(&acc, &mut out_rgba, depth, transfer, &kernels).unwrap();
                    for (px, (got_rgb, got_rgba)) in acc.as_chunks::<4>().0.iter().zip(
                        out_rgb
                            .as_chunks::<4>()
                            .0
                            .iter()
                            .zip(out_rgba.as_chunks::<4>().0.iter()),
                    ) {
                        assert_eq!(got_rgb[3], max);
                        for c in 0..3 {
                            assert_eq!(
                                got_rgb[c],
                                encode_linear_hdr(f64::from(px[c]), transfer, max).unwrap(),
                                "{} {transfer:?} {depth}b opaque c={c}",
                                kernels.level()
                            );
                        }
                        let alpha = px[3].clamp(0.0, 1.0);
                        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                        let alpha_code = (alpha * scale).round() as u16;
                        if alpha_code == 0 {
                            assert_eq!(*got_rgba, [0, 0, 0, 0]);
                        } else {
                            assert_eq!(got_rgba[3], alpha_code);
                            for c in 0..3 {
                                let lin = f64::from((px[c] / alpha).clamp(0.0, 1.0));
                                assert_eq!(
                                    got_rgba[c],
                                    encode_linear_hdr(lin, transfer, max).unwrap(),
                                    "{} {transfer:?} {depth}b rgba c={c}",
                                    kernels.level()
                                );
                            }
                        }
                    }
                    // Non-finite rejection.
                    for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
                        let bad_row = [0.25, bad, 0.5, 1.0];
                        let mut dst = [0_u16; 4];
                        assert_eq!(
                            quantize_row_hdr::<3>(&bad_row, &mut dst, depth, transfer, &kernels),
                            Err(Error::NonFinitePixelSample)
                        );
                    }
                }
            }
        }
    }

    #[test]
    #[ignore = "exhaustive 1,065,353,217-value f32 sweep across all 4 HDR output tables (~1s in --release)"]
    fn hdr_output_tables_match_reference_exhaustively_over_all_unit_f32() {
        let one_bits = 1.0_f32.to_bits();
        for transfer in [HdrTransfer::Pq, HdrTransfer::Hlg] {
            for depth in [10_u8, 12_u8] {
                let table = hdr_output_table(transfer, depth).unwrap();
                let max = max_code(depth);
                // Verify strict monotonicity of reference and 0 mismatches across
                // every single `f32` bit pattern in `0x0000_0000..=0x3F80_0000`.
                // Because `threshold[c]` is exact and both curves are strictly
                // monotone, checking `threshold[c] - 1` and `threshold[c]` plus
                // verifying `encode(bits) == expected_code` over the entire
                // `0..=one_bits` domain proves 0 mismatches across all 1.065B f32s.
                let mut expected_code = 0_u16;
                for bits in 0..=one_bits {
                    while expected_code < max
                        && bits >= table.threshold[usize::from(expected_code) + 1]
                    {
                        expected_code += 1;
                    }
                    let got = table.encode(f32::from_bits(bits));
                    assert_eq!(
                        got, expected_code,
                        "{transfer:?} {depth}b mismatch at bits={bits:#010x}"
                    );
                }
                // Cross-check the exact reference function at every single
                // threshold transition and 1M evenly spaced bit patterns.
                for c in 1..=max {
                    let t = table.threshold[usize::from(c)];
                    assert_eq!(
                        encode_linear_hdr(f64::from(f32::from_bits(t - 1)), transfer, max).unwrap(),
                        c - 1
                    );
                    assert_eq!(
                        encode_linear_hdr(f64::from(f32::from_bits(t)), transfer, max).unwrap(),
                        c
                    );
                }
                for step in 0..1_000_000_u32 {
                    let bits =
                        u32::try_from((u64::from(step) * u64::from(one_bits)) / 1_000_000).unwrap();
                    let val = f32::from_bits(bits);
                    assert_eq!(
                        table.encode(val),
                        encode_linear_hdr(f64::from(val), transfer, max).unwrap()
                    );
                }
            }
        }
    }

    #[test]
    #[allow(clippy::too_many_lines, clippy::cast_precision_loss)]
    fn accelerated_hdr_conversions_are_bit_identical_to_scalar_f64_reference() {
        let available = Kernels::available();
        // Mix darks, near-cutoff PQ values, midtones below BT.2408 knee,
        // highlights across the shoulder, peak, overshoot, and negative values.
        let mut rgb_f32: Vec<f32> = vec![
            -0.05,
            0.0,
            0.0,
            0.0,
            0.0,
            0.0,
            6.26e-7,
            1.0e-6,
            1.0e-5,
            0.1,
            0.2,
            0.3,
            0.495,
            0.495,
            0.495,
            0.5,
            0.5,
            0.5,
            0.580_688_9,
            0.580_688_9,
            0.580_688_9,
            0.75,
            0.5,
            0.25,
            0.7518,
            0.7518,
            0.7518,
            0.85,
            0.4,
            0.1,
            1.0,
            1.0,
            1.0,
            1.05,
            0.9,
            -0.02,
        ];
        for i in 0..200_u32 {
            let r = (i * 17 % 257) as f32 / 256.0;
            let g = (i * 43 % 257) as f32 / 256.0;
            let b = (i * 89 % 257) as f32 / 256.0;
            rgb_f32.extend_from_slice(&[r, g, b]);
        }
        let pixels = rgb_f32.len() / 3;
        let straight_alpha_f32: Vec<f32> = rgb_f32
            .as_chunks::<3>()
            .0
            .iter()
            .enumerate()
            .flat_map(|(i, px)| {
                let a = match i % 5 {
                    0 => 0.0,
                    1 => 1.0,
                    _ => ((i % 101) as f32) / 100.0,
                };
                [px[0], px[1], px[2], a]
            })
            .collect();
        let gray_f32: Vec<f32> = rgb_f32.iter().step_by(3).copied().collect();

        let configs = [
            HdrToneMapOptions::default(),
            HdrToneMapOptions::default().with_operator(ToneMapOperator::Reinhard),
            HdrToneMapOptions::default().with_operator(ToneMapOperator::Hable),
            HdrToneMapOptions::default().with_hlg_mode(HlgReferenceMode::SceneReferred),
            HdrToneMapOptions::default()
                .with_reference_white_nits(100.0)
                .with_source_peak_nits(Some(4000.0)),
            HdrToneMapOptions::default()
                .with_reference_white_nits(203.0)
                .with_source_peak_nits(Some(203.0)),
            HdrToneMapOptions::default()
                .with_reference_white_nits(10.0)
                .with_source_peak_nits(Some(10_000.0)),
        ];

        for kernels in &available {
            for transfer in [HdrTransfer::Pq, HdrTransfer::Hlg] {
                // 1. `HdrLinearRowConversion` (Preserve) bit-identity vs scalar reference.
                let lin_rgb = HdrLinearRowConversion {
                    input: SampleType::F32,
                    channels: 3,
                    output_channels: 3,
                    transfer,
                };
                let mut out_lin = vec![0.0_f32; pixels * 4];
                lin_rgb
                    .convert_to_linear_rgba(DecodedRow::F32(&rgb_f32), &mut out_lin, kernels)
                    .unwrap();
                for (i, src) in rgb_f32.as_chunks::<3>().0.iter().enumerate() {
                    for c in 0..3 {
                        #[allow(clippy::cast_possible_truncation)]
                        let expected = match transfer {
                            HdrTransfer::Pq => pq_eotf_unit(f64::from(src[c])) as f32,
                            HdrTransfer::Hlg => hlg_inverse_oetf(f64::from(src[c])) as f32,
                        };
                        assert_eq!(
                            out_lin[i * 4 + c].to_bits(),
                            expected.to_bits(),
                            "{} HdrLinear {transfer:?} px={i} c={c} raw={}",
                            kernels.level(),
                            src[c]
                        );
                    }
                    assert_eq!(out_lin[i * 4 + 3].to_bits(), 0.0_f32.to_bits());
                }

                // 2. `HdrRowConversion` (ToneMapToSdr) bit-identity vs scalar `tone_map_rgb_to_linear_srgb`.
                for primaries in [
                    HdrPrimaries::Srgb,
                    HdrPrimaries::DisplayP3,
                    HdrPrimaries::Bt2020,
                ] {
                    for &opts in &configs {
                        let params = ToneMapParams::from_options_for(opts, transfer);
                        let conv_rgb = HdrRowConversion {
                            input: SampleType::F32,
                            channels: 3,
                            output_channels: 3,
                            transfer,
                            primaries,
                            params,
                        };
                        let mut out = vec![0.0_f32; pixels * 4];
                        conv_rgb
                            .convert_to_linear_rgba(DecodedRow::F32(&rgb_f32), &mut out, kernels)
                            .unwrap();
                        for (i, src) in rgb_f32.as_chunks::<3>().0.iter().enumerate() {
                            let expected = tone_map_rgb_to_linear_srgb(
                                [f64::from(src[0]), f64::from(src[1]), f64::from(src[2])],
                                transfer,
                                primaries,
                                params,
                            )
                            .unwrap();
                            for c in 0..3 {
                                #[allow(clippy::cast_possible_truncation)]
                                let exp_f32 = expected[c] as f32;
                                assert_eq!(
                                    out[i * 4 + c].to_bits(),
                                    exp_f32.to_bits(),
                                    "{} ToneMap RGB {transfer:?} {primaries:?} {opts:?} px={i} c={c} src={src:?}",
                                    kernels.level()
                                );
                            }
                        }

                        // RGBA straight-alpha check.
                        let conv_rgba = HdrRowConversion {
                            input: SampleType::F32,
                            channels: 4,
                            output_channels: 4,
                            transfer,
                            primaries,
                            params,
                        };
                        let mut out_a = vec![0.0_f32; pixels * 4];
                        conv_rgba
                            .convert_to_linear_rgba(
                                DecodedRow::F32(&straight_alpha_f32),
                                &mut out_a,
                                kernels,
                            )
                            .unwrap();
                        for (i, src) in straight_alpha_f32.as_chunks::<4>().0.iter().enumerate() {
                            let a = src[3];
                            for c in 0..3 {
                                assert_eq!(
                                    out_a[i * 4 + c].to_bits(),
                                    (out[i * 4 + c] * a).to_bits(),
                                    "{} ToneMap RGBA premul mismatch px={i} c={c}",
                                    kernels.level()
                                );
                            }
                            assert_eq!(out_a[i * 4 + 3].to_bits(), a.to_bits());
                        }
                    }
                }

                // 3. Gray F32 bit-identity vs scalar reference.
                for &opts in &configs {
                    let params = ToneMapParams::from_options_for(opts, transfer);
                    let conv_gray = HdrRowConversion {
                        input: SampleType::F32,
                        channels: 1,
                        output_channels: 3,
                        transfer,
                        primaries: HdrPrimaries::Bt2020,
                        params,
                    };
                    let mut out_g = vec![0.0_f32; gray_f32.len() * 4];
                    conv_gray
                        .convert_to_linear_rgba(DecodedRow::F32(&gray_f32), &mut out_g, kernels)
                        .unwrap();
                    for (i, &v) in gray_f32.iter().enumerate() {
                        let exp = refine_tonemap_gray(f64::from(v), transfer, params);
                        assert_eq!(
                            out_g[i * 4].to_bits(),
                            exp.to_bits(),
                            "{} ToneMap Gray {transfer:?} {opts:?} px={i} v={v}",
                            kernels.level()
                        );
                    }
                }
            }
        }
    }

    #[test]
    #[ignore = "manual benchmark for issue #511 (run with --release -- --ignored --nocapture)"]
    #[allow(
        clippy::too_many_lines,
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        clippy::items_after_statements
    )]
    fn bench_issue_511_hdr_transfer_and_tonemap() {
        use std::hint::black_box;
        use std::time::{Duration, Instant};

        use ferrisma_kernels::Kernels;

        use crate::color::{ColorEncoding, ImageSemantics};
        use crate::fast_execute::{
            execute_fast_with_transfer, linearize_row, quantize_row, quantize_row_deep, tables,
        };
        use crate::graph::Graph;
        use crate::output_depth::OutputRow;
        use crate::quality::Filter;
        use crate::surface::PixelFormat;
        use crate::working_color::p3_to_srgb_matrix;

        fn best_of<F: FnMut()>(runs: usize, mut body: F) -> Duration {
            (0..runs)
                .map(|_| {
                    let t0 = Instant::now();
                    body();
                    t0.elapsed()
                })
                .min()
                .unwrap()
        }

        let ms = |d: Duration| d.as_secs_f64() * 1e3;
        let kernels = Kernels::best();
        let tables = tables();
        let p3 = p3_to_srgb_matrix().map(|row| row.map(|v| v as f32));

        const SRC_W: usize = 6000;
        const SRC_H: usize = 4000;
        const OUT_W: usize = 1600;
        const OUT_H: usize = 1067;

        // Realistic HDR encoded row spanning darks, midtones (below knee ~0.50),
        // and specular highlights (up to ~0.78 PQ / ~1400 nits).
        let hdr_mixed_row: Vec<f32> = (0..SRC_W * 3)
            .map(|i| {
                let x = ((i * 37 + 13) % 1024) as f32 / 1023.0;
                // Skew slightly toward midtones while keeping ~40% above knee.
                x * 0.78
            })
            .collect();
        // Highlight-heavy PQ row (every pixel above the 90-nit BT.2408 knee).
        let hdr_bright_row: Vec<f32> = (0..SRC_W * 3)
            .map(|i| 0.52 + 0.35 * (((i * 29 + 7) % 1024) as f32 / 1023.0))
            .collect();
        // Linear HDR row for output quantization (1600 RGBA pixels).
        let out_acc_row: Vec<f32> = (0..OUT_W * 4)
            .map(|i| {
                if i % 4 == 3 {
                    1.0
                } else {
                    // Exponential-like distribution spanning 1e-5..1.0 linear.
                    let t = ((i * 53 + 11) % 4096) as f32 / 4095.0;
                    t * t * t
                }
            })
            .collect();

        println!(
            "issue #511 HDR benchmarks (level: {}, best of 3):",
            kernels.level()
        );
        println!();
        println!("### Output quantization (1067 rows x 1600 px = 1.71 MP, opaque RGB)");
        println!("| case | ms |");
        println!("| --- | ---: |");
        let mut out_u16 = vec![0_u16; OUT_W * 4];
        let mut out_u8 = vec![0_u8; OUT_W * 4];
        for (label, transfer, depth) in [
            ("quantize_row_hdr PQ 10-bit", HdrTransfer::Pq, 10_u8),
            ("quantize_row_hdr PQ 12-bit", HdrTransfer::Pq, 12_u8),
            ("quantize_row_hdr PQ 16-bit", HdrTransfer::Pq, 16_u8),
            ("quantize_row_hdr HLG 10-bit", HdrTransfer::Hlg, 10_u8),
            ("quantize_row_hdr HLG 12-bit", HdrTransfer::Hlg, 12_u8),
            ("quantize_row_hdr HLG 16-bit", HdrTransfer::Hlg, 16_u8),
        ] {
            let d = best_of(3, || {
                for _ in 0..OUT_H {
                    quantize_row_hdr::<3>(
                        black_box(&out_acc_row),
                        &mut out_u16,
                        depth,
                        transfer,
                        &kernels,
                    )
                    .unwrap();
                    black_box(&out_u16);
                }
            });
            println!("| {label} | {:.2} |", ms(d));
        }
        for (label, depth) in [
            ("quantize_row_deep SDR sRGB 10-bit (ref)", 10_u8),
            ("quantize_row_deep SDR sRGB 12-bit (ref)", 12_u8),
        ] {
            let d = best_of(3, || {
                for _ in 0..OUT_H {
                    quantize_row_deep::<3>(
                        black_box(&out_acc_row),
                        &mut out_u16,
                        depth,
                        None,
                        &kernels,
                    )
                    .unwrap();
                    black_box(&out_u16);
                }
            });
            println!("| {label} | {:.2} |", ms(d));
        }
        let d_srgb8 = best_of(3, || {
            for _ in 0..OUT_H {
                quantize_row::<3>(black_box(&out_acc_row), &mut out_u8, None, tables).unwrap();
                black_box(&out_u8);
            }
        });
        println!("| quantize_row SDR sRGB 8-bit (ref) | {:.2} |", ms(d_srgb8));

        println!();
        println!("### Input decode / tone mapping (4000 rows x 6000 px = 24.0 MP, F32 RGB)");
        println!("| case | ms |");
        println!("| --- | ---: |");
        let mut linear_rgba = vec![0.0_f32; SRC_W * 4];
        let tonemap_cases: &[(&str, HdrTransfer, HdrToneMapOptions, &[f32])] = &[
            (
                "PQ BT.2020 -> sRGB BT.2408 (mixed)",
                HdrTransfer::Pq,
                HdrToneMapOptions::default(),
                &hdr_mixed_row,
            ),
            (
                "PQ BT.2020 -> sRGB BT.2408 (bright)",
                HdrTransfer::Pq,
                HdrToneMapOptions::default(),
                &hdr_bright_row,
            ),
            (
                "HLG Display BT.2020 -> sRGB BT.2408 (mixed)",
                HdrTransfer::Hlg,
                HdrToneMapOptions::default(),
                &hdr_mixed_row,
            ),
            (
                "HLG Scene BT.2020 -> sRGB BT.2408 (mixed)",
                HdrTransfer::Hlg,
                HdrToneMapOptions::default().with_hlg_mode(HlgReferenceMode::SceneReferred),
                &hdr_mixed_row,
            ),
            (
                "PQ BT.2020 -> sRGB Reinhard (mixed)",
                HdrTransfer::Pq,
                HdrToneMapOptions::default().with_operator(ToneMapOperator::Reinhard),
                &hdr_mixed_row,
            ),
        ];
        for &(label, transfer, opts, row) in tonemap_cases {
            let conv = HdrRowConversion {
                input: SampleType::F32,
                channels: 3,
                output_channels: 3,
                transfer,
                primaries: HdrPrimaries::Bt2020,
                params: ToneMapParams::from_options_for(opts, transfer),
            };
            let d = best_of(3, || {
                for _ in 0..SRC_H {
                    conv.convert_to_linear_rgba(
                        DecodedRow::F32(black_box(row)),
                        &mut linear_rgba,
                        &kernels,
                    )
                    .unwrap();
                    black_box(&linear_rgba);
                }
            });
            println!("| {label} | {:.2} |", ms(d));
        }
        for (label, transfer) in [
            ("HdrLinear PQ Preserve (mixed)", HdrTransfer::Pq),
            ("HdrLinear HLG Preserve (mixed)", HdrTransfer::Hlg),
        ] {
            let conv = HdrLinearRowConversion {
                input: SampleType::F32,
                channels: 3,
                output_channels: 3,
                transfer,
            };
            let d = best_of(3, || {
                for _ in 0..SRC_H {
                    conv.convert_to_linear_rgba(
                        DecodedRow::F32(black_box(&hdr_mixed_row)),
                        &mut linear_rgba,
                        &kernels,
                    )
                    .unwrap();
                    black_box(&linear_rgba);
                }
            });
            println!("| {label} | {:.2} |", ms(d));
        }
        for (label, prim) in [
            (
                "linearize_row SDR F32 sRGB (ref)",
                crate::fast_execute::Primaries::Srgb,
            ),
            (
                "linearize_row SDR F32 P3 (ref)",
                crate::fast_execute::Primaries::DisplayP3,
            ),
        ] {
            let d = best_of(3, || {
                for _ in 0..SRC_H {
                    linearize_row::<3>(
                        DecodedRow::F32(black_box(&hdr_mixed_row)),
                        prim,
                        &p3,
                        &kernels,
                        &mut linear_rgba,
                    )
                    .unwrap();
                    black_box(&linear_rgba);
                }
            });
            println!("| {label} | {:.2} |", ms(d));
        }

        // Synthetic 24 MP -> 1600x1067 transform-stage benchmarks (zero-copy repeating row source).
        struct RepeatRowSource {
            info: DecoderInfo,
            row: Vec<f32>,
        }
        impl DecodeSource for RepeatRowSource {
            fn info(&self) -> &DecoderInfo {
                &self.info
            }
            fn read_region(
                &mut self,
                region: Rect,
                _budget: &MemoryBudget,
                sink: &mut dyn FnMut(u32, DecodedRow<'_>) -> Result<(), Error>,
            ) -> Result<DecodeReport, Error> {
                let start = region.x as usize * 3;
                let end = start + region.width as usize * 3;
                let slice = &self.row[start..end];
                for y in region.y..region.y + region.height {
                    sink(y, DecodedRow::F32(slice))?;
                }
                Ok(DecodeReport {
                    requested: region,
                    access: DecodeAccess::CodecRegionRequest,
                    rows: u64::from(region.height),
                    output_sample_bytes: u64::from(region.height) * u64::from(region.width) * 12,
                    known_full_frame_buffers: 0,
                    peak_engine_managed_bytes: 0,
                    opaque_codec_memory_unbounded: false,
                    engine_buffer_bytes: 0,
                    engine_copied_bytes: 0,
                    work: CodecWork::region_at_least(region),
                })
            }
        }

        let in_size = Size::new(SRC_W as u32, SRC_H as u32).unwrap();
        let out_size = Size::new(OUT_W as u32, OUT_H as u32).unwrap();
        let out_rect = Rect::new(0, 0, OUT_W as u32, OUT_H as u32).unwrap();
        let make_graph = |color: ColorEncoding| {
            let mut g = Graph::new();
            let src = g
                .decoded_source(
                    in_size,
                    PixelFormat::InterleavedF32(ChannelLayout::Rgb),
                    ImageSemantics {
                        color,
                        alpha: AlphaMode::Opaque,
                    },
                )
                .unwrap();
            let lin = g.add_linear_srgb(src).unwrap();
            let res = g.resize_working(lin, out_size, Filter::Lanczos3).unwrap();
            let out = g.add_srgb8(res).unwrap();
            (g, src, out)
        };

        println!();
        println!("### Full transform stage: 6000x4000 -> 1600x1067 Lanczos3 (synthetic F32 RGB)");
        println!("| case | t=1 ms | t=8 ms | peak_managed MiB |");
        println!("| --- | ---: | ---: | ---: |");
        for (label, mode) in [
            ("PQ BT.2020 -> SDR 8-bit (BT.2408)", 0_u8),
            ("HLG BT.2020 -> SDR 8-bit (BT.2408)", 1_u8),
            ("PQ BT.2020 Preserve -> PQ 10-bit", 2_u8),
            ("HLG BT.2020 Preserve -> HLG 10-bit", 3_u8),
            ("SDR sRGB F32 -> SDR 10-bit (ref)", 4_u8),
        ] {
            let mut peak_bytes = 0_usize;
            let mut run_threads = |threads: usize| -> Duration {
                best_of(3, || {
                    let budget = MemoryBudget::new(128 * 1024 * 1024);
                    let (cicp, depth, transfer_out, graph_color) = match mode {
                        0 => (
                            [9, 16, 0, 1],
                            8_u8,
                            OutputTransfer::Srgb,
                            ColorEncoding::Cicp([1, 8, 0, 1]),
                        ),
                        1 => (
                            [9, 18, 0, 1],
                            8_u8,
                            OutputTransfer::Srgb,
                            ColorEncoding::Cicp([1, 8, 0, 1]),
                        ),
                        2 => (
                            [9, 16, 0, 1],
                            10_u8,
                            OutputTransfer::Pq,
                            ColorEncoding::Cicp([1, 8, 0, 1]),
                        ),
                        3 => (
                            [9, 18, 0, 1],
                            10_u8,
                            OutputTransfer::Hlg,
                            ColorEncoding::Cicp([1, 8, 0, 1]),
                        ),
                        _ => (
                            [1, 13, 0, 1],
                            10_u8,
                            OutputTransfer::Srgb,
                            ColorEncoding::Cicp([1, 13, 0, 1]),
                        ),
                    };
                    let info = DecoderInfo {
                        size: in_size,
                        layout: ChannelLayout::Rgb,
                        sample: SampleType::F32,
                        depth: 10,
                        access: DecodeAccess::CodecRegionRequest,
                        alpha: AlphaMode::Opaque,
                        rendered_icc: None,
                        rendered_cicp: Some(cicp),
                    };
                    let raw = Box::new(RepeatRowSource {
                        info,
                        row: hdr_mixed_row.clone(),
                    });
                    let mut source: Box<dyn DecodeSource> = match mode {
                        0 => Box::new(
                            HdrToneMapSource::new(
                                raw,
                                HdrPrimaries::Bt2020,
                                HdrTransfer::Pq,
                                HdrToneMapOptions::default(),
                            )
                            .unwrap()
                            .0,
                        ),
                        1 => Box::new(
                            HdrToneMapSource::new(
                                raw,
                                HdrPrimaries::Bt2020,
                                HdrTransfer::Hlg,
                                HdrToneMapOptions::default(),
                            )
                            .unwrap()
                            .0,
                        ),
                        2 => Box::new(HdrLinearSource::new(raw, HdrTransfer::Pq).unwrap()),
                        3 => Box::new(HdrLinearSource::new(raw, HdrTransfer::Hlg).unwrap()),
                        _ => raw,
                    };
                    let (graph, src_id, out_id) = make_graph(graph_color);
                    let mut sink_checksum = 0_u64;
                    let report = execute_fast_with_transfer(
                        &graph,
                        out_id,
                        src_id,
                        source.as_mut(),
                        out_rect,
                        &budget,
                        &kernels,
                        threads,
                        depth,
                        transfer_out,
                        None,
                        None,
                        None,
                        |_, row: OutputRow<'_>| {
                            match row {
                                OutputRow::U8(s) => {
                                    sink_checksum = sink_checksum.wrapping_add(u64::from(s[0]));
                                }
                                OutputRow::U16(s) => {
                                    sink_checksum = sink_checksum.wrapping_add(u64::from(s[0]));
                                }
                            }
                            Ok(())
                        },
                    )
                    .unwrap();
                    black_box(sink_checksum);
                    peak_bytes = peak_bytes.max(report.peak_engine_managed_bytes);
                })
            };
            let t1 = run_threads(1);
            let t8 = run_threads(8);
            println!(
                "| {label} | {:.2} | {:.2} | {:.2} |",
                ms(t1),
                ms(t8),
                peak_bytes as f64 / (1024.0 * 1024.0)
            );
        }
    }

    #[test]
    fn hdr_h273_code_points_round_trip_with_classify_hdr_cicp() {
        for primaries in [
            HdrPrimaries::Srgb,
            HdrPrimaries::DisplayP3,
            HdrPrimaries::Bt2020,
        ] {
            for transfer in [HdrTransfer::Pq, HdrTransfer::Hlg] {
                let cicp = [
                    u8::try_from(primaries.h273()).unwrap(),
                    u8::try_from(transfer.h273()).unwrap(),
                    0,
                    1,
                ];
                assert_eq!(classify_hdr_cicp(cicp), Some((primaries, transfer)));
            }
        }
    }
}
