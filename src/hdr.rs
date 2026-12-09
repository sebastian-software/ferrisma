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

use std::sync::Arc;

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
    /// Non-zero AVIF `clli` box on the primary item, if present.
    pub clli: Option<HdrContentLightLevel>,
    /// Mastering Display Colour Volume (`mdcv`) property on a consumed AVIF item.
    pub has_mdcv: bool,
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
                    intensity_target_nits: Some(target),
                },
                discard,
            )
        }
        OutputFormat::WebP => {
            // Unreachable when WebP is refused before execution, kept exhaustive.
            (
                HdrOutputSignal {
                    primaries,
                    transfer,
                    clli: None,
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

/// Quantize one row of filtered premultiplied linear HDR samples (`f32` RGBA)
/// into straight-alpha `u16` PQ or HLG codewords at `depth` bits (`10..=16`).
pub(crate) fn quantize_row_hdr<const C: usize>(
    acc: &[f32],
    output: &mut [u16],
    depth: u8,
    transfer: HdrTransfer,
) -> Result<(), Error> {
    let max = max_code(depth);
    let scale = f32::from(max);
    for (pixel, rgba) in acc
        .as_chunks::<4>()
        .0
        .iter()
        .zip(output.as_chunks_mut::<4>().0)
    {
        if pixel.iter().any(|sample| !sample.is_finite()) {
            return Err(Error::NonFinitePixelSample);
        }
        if C == 3 {
            for channel in 0..3 {
                rgba[channel] = encode_linear_hdr(f64::from(pixel[channel]), transfer, max)?;
            }
            rgba[3] = max;
        } else {
            let alpha = pixel[3].clamp(0.0, 1.0);
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let alpha_code = (alpha * scale).round() as u16;
            if alpha_code == 0 {
                *rgba = [0, 0, 0, 0];
            } else {
                rgba[3] = alpha_code;
                for channel in 0..3 {
                    let linear = f64::from((pixel[channel] / alpha).clamp(0.0, 1.0));
                    rgba[channel] = encode_linear_hdr(linear, transfer, max)?;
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
    max_lum: f64,
    knee_start: f64,
    knee_slope: f64,
    // Precomputed Hable normalization factor at `source_peak_nits / reference_white_nits`.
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
        let peak_ratio = (source_peak_nits / reference_white_nits).max(1.0);
        let hable_white = hable_partial(2.0 * peak_ratio).max(f64::MIN_POSITIVE);
        Self {
            operator: options.operator,
            hlg_mode: options.hlg_mode,
            reference_white_nits,
            source_peak_nits,
            pq_peak,
            max_lum,
            knee_start,
            knee_slope,
            hable_white_inv: 1.0 / hable_white,
        }
    }

    #[cfg(test)]
    pub(crate) fn from_options(options: HdrToneMapOptions) -> Self {
        Self::from_options_for(options, HdrTransfer::Pq)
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
                    return (nits / self.reference_white_nits).clamp(0.0, 1.0);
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
                (target_nits / self.reference_white_nits).clamp(0.0, 1.0)
            }
            ToneMapOperator::Reinhard => {
                let peak_ratio = (self.source_peak_nits / self.reference_white_nits).max(1.0);
                let x = (nits / self.reference_white_nits).min(peak_ratio);
                let white_sq = peak_ratio * peak_ratio;
                (x * (1.0 + x / white_sq) / (1.0 + x)).clamp(0.0, 1.0)
            }
            ToneMapOperator::Hable => {
                let peak_ratio = (self.source_peak_nits / self.reference_white_nits).max(1.0);
                let x = (nits / self.reference_white_nits).min(peak_ratio);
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
    fn map_pixel_rgb(&self, encoded: [f64; 3]) -> Result<[f32; 3], Error> {
        let srgb =
            tone_map_rgb_to_linear_srgb(encoded, self.transfer, self.primaries, self.params)?;
        #[allow(clippy::cast_possible_truncation)]
        Ok([srgb[0] as f32, srgb[1] as f32, srgb[2] as f32])
    }

    #[inline]
    fn map_gray_scalar(&self, encoded: f64) -> Result<f32, Error> {
        if !encoded.is_finite() {
            return Err(Error::NonFinitePixelSample);
        }
        let nits = match self.transfer {
            HdrTransfer::Pq => pq_eotf_nits(encoded),
            HdrTransfer::Hlg => {
                let scene = hlg_inverse_oetf(encoded);
                if scene <= 0.0 {
                    0.0
                } else {
                    match self.params.hlg_mode {
                        HlgReferenceMode::DisplayReferred => {
                            self.params.source_peak_nits
                                * scene.powf(hlg_system_gamma(self.params.source_peak_nits))
                        }
                        HlgReferenceMode::SceneReferred => {
                            scene * (self.params.reference_white_nits / hlg_inverse_oetf(0.75))
                        }
                    }
                }
            }
        };
        let mapped = self.params.map_nits_to_sdr_linear(nits);
        #[allow(clippy::cast_possible_truncation)]
        Ok(mapped as f32)
    }

    #[inline]
    fn validate_alpha(alpha: f32) -> Result<f32, Error> {
        if !alpha.is_finite() || !(0.0..=1.0).contains(&alpha) {
            return Err(Error::InvalidAlphaValue);
        }
        Ok(alpha)
    }

    fn convert_f32(&self, values: &[f32], out: &mut [f32]) -> Result<(), Error> {
        match self.channels {
            3 => {
                for (dst, src) in out
                    .as_chunks_mut::<3>()
                    .0
                    .iter_mut()
                    .zip(values.as_chunks::<3>().0)
                {
                    *dst = self.map_pixel_rgb([
                        f64::from(src[0]),
                        f64::from(src[1]),
                        f64::from(src[2]),
                    ])?;
                }
            }
            4 => {
                for (dst, src) in out
                    .as_chunks_mut::<4>()
                    .0
                    .iter_mut()
                    .zip(values.as_chunks::<4>().0)
                {
                    let alpha = Self::validate_alpha(src[3])?;
                    let rgb = self.map_pixel_rgb([
                        f64::from(src[0]),
                        f64::from(src[1]),
                        f64::from(src[2]),
                    ])?;
                    *dst = [rgb[0], rgb[1], rgb[2], alpha];
                }
            }
            1 => {
                for (dst, &v) in out.as_chunks_mut::<3>().0.iter_mut().zip(values) {
                    let g = self.map_gray_scalar(f64::from(v))?;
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
                    let alpha = Self::validate_alpha(src[1])?;
                    let g = self.map_gray_scalar(f64::from(src[0]))?;
                    *dst = [g, g, g, alpha];
                }
            }
            _ => return Err(Error::UnsupportedLayout),
        }
        Ok(())
    }

    fn convert_u8(&self, values: &[u8], out: &mut [f32]) -> Result<(), Error> {
        match self.channels {
            3 => {
                for (dst, src) in out
                    .as_chunks_mut::<3>()
                    .0
                    .iter_mut()
                    .zip(values.as_chunks::<3>().0)
                {
                    *dst = self.map_pixel_rgb([
                        f64::from(src[0]) / 255.0,
                        f64::from(src[1]) / 255.0,
                        f64::from(src[2]) / 255.0,
                    ])?;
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
                    let rgb = self.map_pixel_rgb([
                        f64::from(src[0]) / 255.0,
                        f64::from(src[1]) / 255.0,
                        f64::from(src[2]) / 255.0,
                    ])?;
                    *dst = [rgb[0], rgb[1], rgb[2], alpha];
                }
            }
            1 => {
                for (dst, &v) in out.as_chunks_mut::<3>().0.iter_mut().zip(values) {
                    let g = self.map_gray_scalar(f64::from(v) / 255.0)?;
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
                    let g = self.map_gray_scalar(f64::from(src[0]) / 255.0)?;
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

    fn convert_to_linear_rgba(
        &self,
        row: DecodedRow<'_>,
        linear: &mut [f32],
    ) -> Result<bool, Error> {
        if row.sample_type() != self.input || !row.len().is_multiple_of(self.channels) {
            return Err(Error::IncompleteDecoderOutput);
        }
        let pixels = row.len() / self.channels;
        if linear.len() != pixels * 4 {
            return Err(Error::IncompleteDecoderOutput);
        }
        let out_pixels = linear.as_chunks_mut::<4>().0;
        match (self.channels, row) {
            (3, DecodedRow::F32(values)) => {
                for (dst, src) in out_pixels.iter_mut().zip(values.as_chunks::<3>().0) {
                    let rgb = self.map_pixel_rgb([
                        f64::from(src[0]),
                        f64::from(src[1]),
                        f64::from(src[2]),
                    ])?;
                    *dst = [rgb[0], rgb[1], rgb[2], 0.0];
                }
            }
            (4, DecodedRow::F32(values)) => {
                for (dst, src) in out_pixels.iter_mut().zip(values.as_chunks::<4>().0) {
                    let alpha = Self::validate_alpha(src[3])?;
                    let rgb = self.map_pixel_rgb([
                        f64::from(src[0]),
                        f64::from(src[1]),
                        f64::from(src[2]),
                    ])?;
                    *dst = [rgb[0] * alpha, rgb[1] * alpha, rgb[2] * alpha, alpha];
                }
            }
            (1, DecodedRow::F32(values)) => {
                for (dst, &v) in out_pixels.iter_mut().zip(values) {
                    let g = self.map_gray_scalar(f64::from(v))?;
                    *dst = [g, g, g, 0.0];
                }
            }
            (2, DecodedRow::F32(values)) => {
                for (dst, src) in out_pixels.iter_mut().zip(values.as_chunks::<2>().0) {
                    let alpha = Self::validate_alpha(src[1])?;
                    let g = self.map_gray_scalar(f64::from(src[0]))?;
                    let ga = g * alpha;
                    *dst = [ga, ga, ga, alpha];
                }
            }
            (3, DecodedRow::U8(values)) => {
                for (dst, src) in out_pixels.iter_mut().zip(values.as_chunks::<3>().0) {
                    let rgb = self.map_pixel_rgb([
                        f64::from(src[0]) / 255.0,
                        f64::from(src[1]) / 255.0,
                        f64::from(src[2]) / 255.0,
                    ])?;
                    *dst = [rgb[0], rgb[1], rgb[2], 0.0];
                }
            }
            (4, DecodedRow::U8(values)) => {
                for (dst, src) in out_pixels.iter_mut().zip(values.as_chunks::<4>().0) {
                    let alpha = f32::from(src[3]) / 255.0;
                    let rgb = self.map_pixel_rgb([
                        f64::from(src[0]) / 255.0,
                        f64::from(src[1]) / 255.0,
                        f64::from(src[2]) / 255.0,
                    ])?;
                    *dst = [rgb[0] * alpha, rgb[1] * alpha, rgb[2] * alpha, alpha];
                }
            }
            (1, DecodedRow::U8(values)) => {
                for (dst, &v) in out_pixels.iter_mut().zip(values) {
                    let g = self.map_gray_scalar(f64::from(v) / 255.0)?;
                    *dst = [g, g, g, 0.0];
                }
            }
            (2, DecodedRow::U8(values)) => {
                for (dst, src) in out_pixels.iter_mut().zip(values.as_chunks::<2>().0) {
                    let alpha = f32::from(src[1]) / 255.0;
                    let g = self.map_gray_scalar(f64::from(src[0]) / 255.0)?;
                    let ga = g * alpha;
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
        match row {
            DecodedRow::F32(values) => self.convert_f32(values, out),
            DecodedRow::U8(values) => self.convert_u8(values, out),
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
    fn decode_sample(&self, encoded: f64) -> Result<f32, Error> {
        if !encoded.is_finite() {
            return Err(Error::NonFinitePixelSample);
        }
        let linear = match self.transfer {
            HdrTransfer::Pq => pq_eotf_unit(encoded),
            HdrTransfer::Hlg => hlg_inverse_oetf(encoded),
        };
        if !linear.is_finite() {
            return Err(Error::NonFinitePixelSample);
        }
        #[allow(clippy::cast_possible_truncation)]
        Ok(linear as f32)
    }

    #[inline]
    fn validate_alpha(alpha: f32) -> Result<f32, Error> {
        if !alpha.is_finite() || !(0.0..=1.0).contains(&alpha) {
            return Err(Error::InvalidAlphaValue);
        }
        Ok(alpha)
    }

    fn convert_f32(&self, values: &[f32], out: &mut [f32]) -> Result<(), Error> {
        match self.channels {
            3 => {
                for (dst, src) in out
                    .as_chunks_mut::<3>()
                    .0
                    .iter_mut()
                    .zip(values.as_chunks::<3>().0)
                {
                    *dst = [
                        self.decode_sample(f64::from(src[0]))?,
                        self.decode_sample(f64::from(src[1]))?,
                        self.decode_sample(f64::from(src[2]))?,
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
                    let alpha = Self::validate_alpha(src[3])?;
                    *dst = [
                        self.decode_sample(f64::from(src[0]))?,
                        self.decode_sample(f64::from(src[1]))?,
                        self.decode_sample(f64::from(src[2]))?,
                        alpha,
                    ];
                }
            }
            1 => {
                for (dst, &v) in out.as_chunks_mut::<3>().0.iter_mut().zip(values) {
                    let g = self.decode_sample(f64::from(v))?;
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
                    let alpha = Self::validate_alpha(src[1])?;
                    let g = self.decode_sample(f64::from(src[0]))?;
                    *dst = [g, g, g, alpha];
                }
            }
            _ => return Err(Error::UnsupportedLayout),
        }
        Ok(())
    }

    fn convert_u8(&self, values: &[u8], out: &mut [f32]) -> Result<(), Error> {
        match self.channels {
            3 => {
                for (dst, src) in out
                    .as_chunks_mut::<3>()
                    .0
                    .iter_mut()
                    .zip(values.as_chunks::<3>().0)
                {
                    *dst = [
                        self.decode_sample(f64::from(src[0]) / 255.0)?,
                        self.decode_sample(f64::from(src[1]) / 255.0)?,
                        self.decode_sample(f64::from(src[2]) / 255.0)?,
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
                        self.decode_sample(f64::from(src[0]) / 255.0)?,
                        self.decode_sample(f64::from(src[1]) / 255.0)?,
                        self.decode_sample(f64::from(src[2]) / 255.0)?,
                        alpha,
                    ];
                }
            }
            1 => {
                for (dst, &v) in out.as_chunks_mut::<3>().0.iter_mut().zip(values) {
                    let g = self.decode_sample(f64::from(v) / 255.0)?;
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
                    let g = self.decode_sample(f64::from(src[0]) / 255.0)?;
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

    fn convert_to_linear_rgba(
        &self,
        row: DecodedRow<'_>,
        linear: &mut [f32],
    ) -> Result<bool, Error> {
        if row.sample_type() != self.input || !row.len().is_multiple_of(self.channels) {
            return Err(Error::IncompleteDecoderOutput);
        }
        let pixels = row.len() / self.channels;
        if linear.len() != pixels * 4 {
            return Err(Error::IncompleteDecoderOutput);
        }
        let out_pixels = linear.as_chunks_mut::<4>().0;
        match (self.channels, row) {
            (3, DecodedRow::F32(values)) => {
                for (dst, src) in out_pixels.iter_mut().zip(values.as_chunks::<3>().0) {
                    *dst = [
                        self.decode_sample(f64::from(src[0]))?,
                        self.decode_sample(f64::from(src[1]))?,
                        self.decode_sample(f64::from(src[2]))?,
                        0.0,
                    ];
                }
            }
            (4, DecodedRow::F32(values)) => {
                for (dst, src) in out_pixels.iter_mut().zip(values.as_chunks::<4>().0) {
                    let alpha = Self::validate_alpha(src[3])?;
                    let r = self.decode_sample(f64::from(src[0]))?;
                    let g = self.decode_sample(f64::from(src[1]))?;
                    let b = self.decode_sample(f64::from(src[2]))?;
                    *dst = [r * alpha, g * alpha, b * alpha, alpha];
                }
            }
            (1, DecodedRow::F32(values)) => {
                for (dst, &v) in out_pixels.iter_mut().zip(values) {
                    let g = self.decode_sample(f64::from(v))?;
                    *dst = [g, g, g, 0.0];
                }
            }
            (2, DecodedRow::F32(values)) => {
                for (dst, src) in out_pixels.iter_mut().zip(values.as_chunks::<2>().0) {
                    let alpha = Self::validate_alpha(src[1])?;
                    let g = self.decode_sample(f64::from(src[0]))?;
                    let ga = g * alpha;
                    *dst = [ga, ga, ga, alpha];
                }
            }
            (3, DecodedRow::U8(values)) => {
                for (dst, src) in out_pixels.iter_mut().zip(values.as_chunks::<3>().0) {
                    *dst = [
                        self.decode_sample(f64::from(src[0]) / 255.0)?,
                        self.decode_sample(f64::from(src[1]) / 255.0)?,
                        self.decode_sample(f64::from(src[2]) / 255.0)?,
                        0.0,
                    ];
                }
            }
            (4, DecodedRow::U8(values)) => {
                for (dst, src) in out_pixels.iter_mut().zip(values.as_chunks::<4>().0) {
                    let alpha = f32::from(src[3]) / 255.0;
                    let r = self.decode_sample(f64::from(src[0]) / 255.0)?;
                    let g = self.decode_sample(f64::from(src[1]) / 255.0)?;
                    let b = self.decode_sample(f64::from(src[2]) / 255.0)?;
                    *dst = [r * alpha, g * alpha, b * alpha, alpha];
                }
            }
            (1, DecodedRow::U8(values)) => {
                for (dst, &v) in out_pixels.iter_mut().zip(values) {
                    let g = self.decode_sample(f64::from(v) / 255.0)?;
                    *dst = [g, g, g, 0.0];
                }
            }
            (2, DecodedRow::U8(values)) => {
                for (dst, src) in out_pixels.iter_mut().zip(values.as_chunks::<2>().0) {
                    let alpha = f32::from(src[1]) / 255.0;
                    let g = self.decode_sample(f64::from(src[0]) / 255.0)?;
                    let ga = g * alpha;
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
        match row {
            DecodedRow::F32(values) => self.convert_f32(values, out),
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
        let mut linear_out = vec![0.0_f32; 3 * 4];
        deferred
            .read_region(region, &budget, &mut |_, row| {
                assert!(conv.convert_to_linear_rgba(row, &mut linear_out)?);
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
                let mut linear_out = vec![0.0_f32; 3 * 4];
                deferred
                    .read_region(region, &budget, &mut |_, row| {
                        assert!(conv.convert_to_linear_rgba(row, &mut linear_out)?);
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
}
