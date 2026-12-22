//! Recipe API: one source, several crops, several outputs (ADR-0045).
//!
//! A [`Recipe`] describes all desired variants (crops) and targets
//! (widths/densities × formats × quality) up front as a plain value.
//! [`Engine::run`](crate::pipeline::Engine::run) inspects and validates the
//! recipe against [`RecipeLimits`] before decoding, decodes the source once
//! covering the union region needed by all variants, and resizes each target
//! directly from the source (no cascading by default).
//!
//! ```no_run
//! use ferrisma::pipeline::{Engine, InputProfilePolicy, OutputFormat, Threads};
//! use ferrisma::recipe::{Crop, Focus, Layout, Quality, Recipe, Source};
//!
//! let recipe = Recipe::new()
//!     .variant(Crop::aspect(16, 9).focus(Focus::Metadata))
//!         .layout(Layout::css(480).densities([1, 2, 3]))
//!         .formats([OutputFormat::Avif, OutputFormat::WebP])
//!         .quality(Quality::High)
//!     .variant(Crop::aspect(4, 3).focus(Focus::Metadata))
//!         .widths([320, 640, 960])
//!         .formats([OutputFormat::Avif, OutputFormat::WebP])
//!     .with_profile_policy(InputProfilePolicy::AssumeSrgbIfMissing);
//!
//! let engine = Engine::new(Threads::Automatic)?;
//! let outputs = engine.run(Source::path("hero.jpg"), &recipe)?;
//! assert_eq!(outputs.report.decoder_requests, 1);
//! # Ok::<(), ferrisma::pipeline::ProcessingError>(())
//! ```

mod canonical;
pub(crate) mod execute;
mod xmp_focus;

use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use crate::geometry::{Rect, Size};
use crate::orientation::Orientation;
use crate::pipeline::{
    AvifDecoder, AvifOptions, CancellationToken, ChromaSubsampling, CompositeLayer, DecoderWork,
    ExtendOptions, FlattenOptions, HdrPolicy, ImageFormat, InputProfilePolicy, JpegOptions,
    JpegXlLossless, JpegXlLossy, JpegXlOptions, KernelLevel, MetadataPolicy, OutputFormat,
    PngCompression, PngOptions, ProcessingError, ProcessingErrorKind, ProcessingReport,
    ResizeFilter, Rotation, SharpenOptions, TransformOptions, WebpLossless, WebpLossy, WebpOptions,
    WorkingPrecision,
};

pub use crate::pipeline::OutputFormat as Format;
pub use canonical::RecipeHash;

/// Internal fuzzing entry point for the XMP focus parser (issue #489).
///
/// Not part of the public API; subject to removal or signature changes without
/// notice.
#[doc(hidden)]
#[must_use]
pub fn __fuzz_parse_xmp_focus(
    xmp: &str,
    stored_width: u32,
    stored_height: u32,
    exif_orientation: u16,
) -> Option<(f32, f32, f32, f32)> {
    let size = Size::new(stored_width, stored_height).ok()?;
    let orientation = crate::orientation::Orientation::from_exif(exif_orientation)
        .unwrap_or(crate::orientation::Orientation::IDENTITY);
    let focus = xmp_focus::parse_xmp_focus(xmp, size, orientation, Orientation::IDENTITY)?;
    Some((focus.x, focus.y, focus.width, focus.height))
}

/// Input image source for [`Engine::run`](crate::pipeline::Engine::run).
///
/// Streaming readers can be added as further variants without changing
/// signatures (ADR-0045 decision 3).
#[derive(Clone, Debug)]
#[non_exhaustive]
pub enum Source<'a> {
    /// Borrowed compressed bytes with an explicit [`ImageFormat`].
    Bytes {
        /// Compressed input bytes.
        data: &'a [u8],
        /// Container format of `data`.
        format: ImageFormat,
    },
    /// Path to an image on disk. Format is inferred from the file extension
    /// unless overridden via [`Source::path_with_format`].
    Path {
        /// Path to the compressed image file.
        path: PathBuf,
        /// Optional explicit format overriding extension detection.
        format: Option<ImageFormat>,
    },
}

impl<'a> Source<'a> {
    /// Borrow compressed image bytes with an explicit [`ImageFormat`].
    #[must_use]
    pub fn bytes(data: &'a [u8], format: ImageFormat) -> Self {
        Self::Bytes { data, format }
    }

    /// Read an image from `path`, inferring its format from the file extension
    /// (`.jpg`, `.jpeg`, `.webp`, `.png`, `.jxl`, `.avif`).
    #[must_use]
    pub fn path(path: impl Into<PathBuf>) -> Self {
        Self::Path {
            path: path.into(),
            format: None,
        }
    }

    /// Read an image from `path` with an explicit [`ImageFormat`].
    #[must_use]
    pub fn path_with_format(path: impl Into<PathBuf>, format: ImageFormat) -> Self {
        Self::Path {
            path: path.into(),
            format: Some(format),
        }
    }
}

/// Output destination for one target of
/// [`Engine::run_into`](crate::pipeline::Engine::run_into) (ADR-0045 decision 3).
#[non_exhaustive]
pub enum Sink<'a> {
    /// Return encoded bytes in [`TargetOutput::bytes`].
    Memory,
    /// Atomically stage, sync, and rename into `path` (ADR-0040 #255).
    File(PathBuf),
    /// Write encoded bytes to any [`Write`] sink.
    Writer(&'a mut dyn Write),
}

impl Sink<'_> {
    /// Construct an atomic file destination.
    #[must_use]
    pub fn file(path: impl Into<PathBuf>) -> Self {
        Self::File(path.into())
    }
}

/// One `(source, recipe)` work item for
/// [`Engine::run_batch`](crate::pipeline::Engine::run_batch).
#[derive(Clone, Debug)]
pub struct RecipeBatchItem<'a> {
    source: Source<'a>,
    recipe: &'a Recipe,
}

impl<'a> RecipeBatchItem<'a> {
    /// Pair `source` with `recipe` for multi-recipe batch execution.
    #[must_use]
    pub fn new(source: Source<'a>, recipe: &'a Recipe) -> Self {
        Self { source, recipe }
    }

    /// Input source for this batch item.
    #[must_use]
    pub fn source(&self) -> &Source<'a> {
        &self.source
    }

    /// Recipe to execute against [`Self::source`].
    #[must_use]
    pub fn recipe(&self) -> &'a Recipe {
        self.recipe
    }
}

/// Focus specification for aspect-ratio crops ([`Crop::aspect`], ADR-0045 decision 4).
///
/// Explicit normalized coordinates ([`Focus::Point`] and [`Focus::Region`]) use
/// top-left origin `(0.0, 0.0)` to bottom-right `(1.0, 1.0)` in post-transform
/// display coordinates (after source auto-orientation and any explicit
/// [`Recipe::with_rotation`], [`Recipe::with_flip`], or [`Recipe::with_flop`],
/// ADR-0055). [`Focus::Metadata`] automatically transforms IPTC and MWG XMP
/// regions into the same post-transform display coordinate system.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
#[non_exhaustive]
pub enum Focus {
    /// Center the crop within the image (default).
    #[default]
    Center,
    /// Focus on an explicit normalized point `(x, y)` in `[0.0, 1.0]`.
    Point {
        /// Horizontal normalized coordinate in `[0.0, 1.0]`.
        x: f32,
        /// Vertical normalized coordinate in `[0.0, 1.0]`.
        y: f32,
    },
    /// Focus on an explicit normalized rectangle in `[0.0, 1.0]`.
    Region {
        /// Left edge in `[0.0, 1.0]`.
        x: f32,
        /// Top edge in `[0.0, 1.0]`.
        y: f32,
        /// Width in `(0.0, 1.0]` with `x + width <= 1.0`.
        width: f32,
        /// Height in `(0.0, 1.0]` with `y + height <= 1.0`.
        height: f32,
    },
    /// Read an IPTC Image Region or MWG Region (Face/Focus) from embedded XMP
    /// metadata, falling back to [`Focus::Center`] when absent.
    Metadata,
}

/// Records how a variant's crop focus was resolved during execution
/// (ADR-0045 decision 4).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ResolvedFocus {
    /// Centered crop (explicit [`Focus::Center`] or non-aspect crop).
    Center,
    /// Explicit [`Focus::Point`] from the recipe.
    ExplicitPoint,
    /// Explicit [`Focus::Region`] from the recipe.
    ExplicitRegion,
    /// IPTC Image Region read from the input's XMP metadata.
    MetadataIptc,
    /// MWG Region (`Face` / `Focus`) read from the input's XMP metadata.
    MetadataMwg,
    /// [`Focus::Metadata`] was requested, no valid XMP region was present, and
    /// the engine fell back to the center.
    MetadataFallbackCenter,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum CropKind {
    Full {
        focus: Option<Focus>,
    },
    Aspect {
        width: u32,
        height: u32,
        focus: Focus,
    },
    Rect {
        x: u32,
        y: u32,
        width: u32,
        height: u32,
        focus: Option<Focus>,
    },
}

/// Crop specification for one [`Variant`] of a [`Recipe`].
///
/// ```
/// use ferrisma::recipe::{Crop, Focus};
///
/// let hero = Crop::aspect(16, 9).focus(Focus::Metadata);
/// let manual = Crop::rect(10, 20, 400, 300);
/// assert_ne!(hero, manual);
/// ```
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct Crop {
    pub(crate) kind: CropKind,
}

impl Default for Crop {
    fn default() -> Self {
        Self::full()
    }
}

impl Crop {
    /// Use the full post-transform display image without cropping (after
    /// source auto-orientation and any explicit rotation, flip, or flop).
    #[must_use]
    pub fn full() -> Self {
        Self {
            kind: CropKind::Full { focus: None },
        }
    }

    /// Compute the largest rectangle of aspect ratio `width : height` that
    /// fits inside the post-transform display image, placed around its
    /// [`Focus`] (default [`Focus::Center`]).
    #[must_use]
    pub fn aspect(width: u32, height: u32) -> Self {
        Self {
            kind: CropKind::Aspect {
                width,
                height,
                focus: Focus::Center,
            },
        }
    }

    /// Explicit crop rectangle in post-transform display pixel coordinates
    /// (after source auto-orientation and any explicit rotation, flip, or
    /// flop, ADR-0055).
    #[must_use]
    pub fn rect(x: u32, y: u32, width: u32, height: u32) -> Self {
        Self {
            kind: CropKind::Rect {
                x,
                y,
                width,
                height,
                focus: None,
            },
        }
    }

    /// Set the [`Focus`] used when placing an aspect crop.
    ///
    /// Applies only to [`Crop::aspect`]; calling `focus` on [`Crop::full`] or
    /// [`Crop::rect`] has no effect and is refused by [`Recipe::validate`] with
    /// [`ProcessingErrorKind::InvalidOptions`] (ADR-0042).
    #[must_use]
    pub fn focus(mut self, focus: Focus) -> Self {
        match &mut self.kind {
            CropKind::Aspect { focus: slot, .. } => *slot = focus,
            CropKind::Full { focus: slot } | CropKind::Rect { focus: slot, .. } => {
                *slot = Some(focus);
            }
        }
        self
    }

    /// The focus configured for an aspect crop, or `None` for full/rect crops.
    #[must_use]
    pub fn aspect_focus(&self) -> Option<Focus> {
        match self.kind {
            CropKind::Aspect { focus, .. } => Some(focus),
            CropKind::Full { .. } | CropKind::Rect { .. } => None,
        }
    }
}

/// Target widths for a [`Variant`] (ADR-0045 decisions 1 and 6).
///
/// - [`Layout::widths`] produces explicit pixel widths at 1× quality.
/// - [`Layout::css`] with [`Layout::densities`] declares a displayed CSS width
///   and screen pixel densities (e.g. `[1, 2, 3]`), producing `width * density`
///   pixel targets with density-aware quality scaling ("quality as displayed").
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Layout {
    /// Explicit pixel widths, each encoded at its stated quality (1× density).
    Widths(Vec<u32>),
    /// Displayed CSS width multiplied by screen pixel densities (`1..=4`).
    Css {
        /// Displayed CSS width in logical pixels.
        width: u32,
        /// Screen pixel densities (e.g. `[1, 2, 3]`).
        densities: Vec<u8>,
    },
    /// Internal marker recording that [`Layout::densities`] was called on a
    /// [`Layout::Widths`] layout so [`Recipe::validate`] refuses it instead of
    /// silently ignoring the densities (ADR-0042).
    #[doc(hidden)]
    WidthsWithIgnoredDensities {
        /// Explicit pixel widths originally supplied.
        widths: Vec<u32>,
        /// Screen pixel densities passed to [`Layout::densities`].
        densities: Vec<u8>,
    },
}

impl Layout {
    /// Start a density-aware layout for a displayed CSS `width` (defaults to
    /// `[1]`; chain [`Layout::densities`] for responsive `srcset` outputs).
    #[must_use]
    pub fn css(width: u32) -> Self {
        Self::Css {
            width,
            densities: vec![1],
        }
    }

    /// Set the pixel densities (`1..=4`) for a [`Layout::css`] layout.
    ///
    /// Applies only to [`Layout::css`]; calling `densities` on
    /// [`Layout::widths`] has no effect and is refused by [`Recipe::validate`]
    /// with [`ProcessingErrorKind::InvalidOptions`] (ADR-0042).
    #[must_use]
    pub fn densities(mut self, densities: impl IntoIterator<Item = u8>) -> Self {
        let collected: Vec<u8> = densities.into_iter().collect();
        match &mut self {
            Self::Css {
                densities: slot, ..
            }
            | Self::WidthsWithIgnoredDensities {
                densities: slot, ..
            } => {
                *slot = collected;
                self
            }
            Self::Widths(widths) => Self::WidthsWithIgnoredDensities {
                widths: std::mem::take(widths),
                densities: collected,
            },
        }
    }

    /// Explicit pixel widths with no density-based quality adjustment.
    #[must_use]
    pub fn widths(widths: impl IntoIterator<Item = u32>) -> Self {
        Self::Widths(widths.into_iter().collect())
    }

    /// Expand this layout into `(pixel_width, density)` pairs.
    pub(crate) fn expand(&self) -> Result<Vec<(u32, u8)>, ProcessingError> {
        match self {
            Self::Widths(widths) => {
                if widths.is_empty() {
                    return Err(ProcessingError::new(
                        ProcessingErrorKind::InvalidOptions,
                        "recipe variant must specify at least one target width",
                    ));
                }
                let mut out = Vec::with_capacity(widths.len());
                for &w in widths {
                    if w == 0 {
                        return Err(ProcessingError::new(
                            ProcessingErrorKind::InvalidOptions,
                            "recipe target widths must be nonzero",
                        ));
                    }
                    out.push((w, 1));
                }
                Ok(out)
            }
            Self::WidthsWithIgnoredDensities { .. } => Err(ProcessingError::new(
                ProcessingErrorKind::InvalidOptions,
                "Layout::densities applies only to Layout::css, not Layout::widths",
            )),
            Self::Css { width, densities } => {
                if *width == 0 {
                    return Err(ProcessingError::new(
                        ProcessingErrorKind::InvalidOptions,
                        "CSS layout width must be nonzero",
                    ));
                }
                if densities.is_empty() {
                    return Err(ProcessingError::new(
                        ProcessingErrorKind::InvalidOptions,
                        "CSS layout must specify at least one density",
                    ));
                }
                let mut out = Vec::with_capacity(densities.len());
                for &density in densities {
                    if !(1..=4).contains(&density) {
                        return Err(ProcessingError::new(
                            ProcessingErrorKind::InvalidOptions,
                            format!("CSS layout density {density} must be in 1..=4"),
                        ));
                    }
                    let px = width.checked_mul(u32::from(density)).ok_or_else(|| {
                        ProcessingError::new(
                            ProcessingErrorKind::InvalidOptions,
                            "CSS width * density overflows u32",
                        )
                    })?;
                    out.push((px, density));
                }
                Ok(out)
            }
        }
    }
}

/// Format-independent perceptual quality tier (ADR-0045 decision 5).
///
/// Maps deterministically to per-encoder settings calibrated against
/// **SSIMULACRA 2** (`docs/benchmarks/quality-calibration-2026-12-08.md`,
/// measured via `scripts/calibrate-quality.py` across photo, skin, graphics,
/// text, and gradient classes). When a variant uses [`Layout::css`] with
/// densities `>= 2`, the mapping applies density-aware compression ("quality
/// as displayed", ADR-0045 decision 6).
///
/// Native overrides in [`EncoderOverrides`] supersede this mapping.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Quality {
    /// Compact web delivery (~SSIMULACRA 2 score 60; JPEG XL sits at its `< 3.0` `VarDCT` distance floor).
    Low,
    /// Balanced web delivery (~SSIMULACRA 2 score 75).
    Medium,
    /// High visual fidelity, default (~SSIMULACRA 2 score 85; AVIF uses 4:4:4 chroma).
    #[default]
    High,
    /// Mathematically lossless encoding (SSIMULACRA 2 = 100).
    Lossless,
}

impl Quality {
    /// Resolve this quality level and screen `density` (`1` for standard widths,
    /// `>= 2` for high-DPI CSS layouts) into concrete
    /// [`OutputSettings`](crate::pipeline::OutputSettings).
    ///
    /// Any matching override in `overrides` replaces the table entry
    /// (ADR-0045 decision 7).
    ///
    /// The numeric tables are derived from the committed SSIMULACRA 2
    /// calibration runs (`docs/benchmarks/quality-calibration-2026-12-08.md`
    /// for AVIF, WebP, and JPEG XL; `docs/benchmarks/quality-calibration-jpeg-2026-12-22.md`
    /// for JPEG) and are fixed and deterministic across platforms.
    /// # Errors
    /// Returns [`ProcessingErrorKind::InvalidOptions`] when [`Quality::Lossless`]
    /// targets [`OutputFormat::Jpeg`] without an explicit
    /// [`EncoderOverrides::with_jpeg`] override (ADR-0042: JPEG is strictly lossy).
    pub fn resolve_settings(
        self,
        format: OutputFormat,
        density: u8,
        overrides: &EncoderOverrides,
    ) -> Result<crate::pipeline::OutputSettings, ProcessingError> {
        use crate::pipeline::OutputSettings;

        Ok(match format {
            OutputFormat::Avif => OutputSettings::Avif(
                overrides
                    .avif
                    .clone()
                    .unwrap_or_else(|| self.resolve_avif(density)),
            ),
            OutputFormat::WebP => OutputSettings::WebP(
                overrides
                    .webp
                    .clone()
                    .unwrap_or_else(|| self.resolve_webp(density)),
            ),
            OutputFormat::Png => OutputSettings::Png(overrides.png.clone().unwrap_or_default()),
            OutputFormat::Jpeg => {
                if let Some(jpeg) = &overrides.jpeg {
                    OutputSettings::Jpeg(jpeg.clone())
                } else {
                    OutputSettings::Jpeg(self.resolve_jpeg(density)?)
                }
            }
            OutputFormat::JpegXl => OutputSettings::JpegXl(
                overrides
                    .jpeg_xl
                    .clone()
                    .unwrap_or_else(|| self.resolve_jxl(density)),
            ),
        })
    }

    fn resolve_jpeg(self, density: u8) -> Result<JpegOptions, ProcessingError> {
        Ok(match self {
            Self::Low => JpegOptions::default()
                .with_quality(match density {
                    0 | 1 => 43,
                    2 => 18,
                    _ => 13,
                })
                .with_chroma(ChromaSubsampling::Yuv420),
            Self::Medium => JpegOptions::default()
                .with_quality(match density {
                    0 | 1 => 71,
                    2 => 33,
                    _ => 24,
                })
                .with_chroma(ChromaSubsampling::Yuv420),
            Self::High => JpegOptions::default()
                .with_quality(match density {
                    0 | 1 => 87,
                    2 => 52,
                    _ => 34,
                })
                .with_chroma(ChromaSubsampling::Yuv444),
            Self::Lossless => {
                return Err(ProcessingError::new(
                    ProcessingErrorKind::InvalidOptions,
                    "Quality::Lossless is not supported for OutputFormat::Jpeg; use PNG, WebP, JPEG XL, or AVIF for lossless output",
                ));
            }
        })
    }

    fn resolve_avif(self, density: u8) -> AvifOptions {
        match self {
            Self::Low => AvifOptions::default()
                .with_quality(match density {
                    0 | 1 => 43,
                    _ => 21,
                })
                .with_alpha_quality(55)
                .with_speed(6)
                .with_chroma(ChromaSubsampling::Yuv420),
            Self::Medium => AvifOptions::default()
                .with_quality(match density {
                    0 | 1 => 50,
                    2 => 38,
                    _ => 21,
                })
                .with_alpha_quality(65)
                .with_speed(6)
                .with_chroma(ChromaSubsampling::Yuv420),
            Self::High => AvifOptions::default()
                .with_quality(match density {
                    0 | 1 => 70,
                    2 => 53,
                    _ => 42,
                })
                .with_alpha_quality(80)
                .with_speed(6)
                .with_chroma(ChromaSubsampling::Yuv444),
            Self::Lossless => AvifOptions::default()
                .with_quality(100)
                .with_alpha_quality(100)
                .with_speed(6)
                .with_chroma(ChromaSubsampling::Yuv444),
        }
    }

    fn resolve_webp(self, density: u8) -> WebpOptions {
        match self {
            Self::Low => WebpOptions::Lossy(
                WebpLossy::default()
                    .with_quality(match density {
                        0 | 1 => 47.0,
                        2 => 31.0,
                        _ => 23.0,
                    })
                    .with_method(4),
            ),
            Self::Medium => WebpOptions::Lossy(
                WebpLossy::default()
                    .with_quality(match density {
                        0 | 1 => 78.0,
                        2 => 35.0,
                        _ => 26.0,
                    })
                    .with_method(4),
            ),
            Self::High => WebpOptions::Lossy(
                WebpLossy::default()
                    .with_quality(match density {
                        0 | 1 => 93.0,
                        2 => 72.0,
                        _ => 44.0,
                    })
                    .with_method(4),
            ),
            Self::Lossless => WebpOptions::Lossless(WebpLossless::new(6)),
        }
    }

    fn resolve_jxl(self, density: u8) -> JpegXlOptions {
        match self {
            Self::Low => JpegXlOptions::Lossy(JpegXlLossy::default().with_distance(2.90)),
            Self::Medium => {
                JpegXlOptions::Lossy(JpegXlLossy::default().with_distance(match density {
                    0 | 1 => 2.33,
                    2 => 2.78,
                    _ => 2.90,
                }))
            }
            Self::High => {
                JpegXlOptions::Lossy(JpegXlLossy::default().with_distance(match density {
                    0..=2 => 1.70,
                    _ => 2.29,
                }))
            }
            Self::Lossless => JpegXlOptions::Lossless(JpegXlLossless::default()),
        }
    }
}

/// Experimental per-encoder native option overrides (ADR-0045 decision 7).
///
/// Any populated field overrides what [`Quality`] would otherwise select for
/// that output format. Setting an override for a format that no recipe variant
/// emits has no effect and is refused by [`Recipe::validate`] with
/// [`ProcessingErrorKind::InvalidOptions`] (ADR-0042).
#[derive(Clone, Debug, Default, PartialEq)]
#[non_exhaustive]
pub struct EncoderOverrides {
    pub(crate) avif: Option<AvifOptions>,
    pub(crate) webp: Option<WebpOptions>,
    pub(crate) png: Option<PngOptions>,
    pub(crate) jpeg: Option<JpegOptions>,
    pub(crate) jpeg_xl: Option<JpegXlOptions>,
}

impl EncoderOverrides {
    /// Native AVIF encoder override, if set.
    #[must_use]
    pub fn avif(&self) -> Option<&AvifOptions> {
        self.avif.as_ref()
    }

    /// Override AVIF output with native [`AvifOptions`].
    #[must_use]
    pub fn with_avif(mut self, options: AvifOptions) -> Self {
        self.avif = Some(options);
        self
    }

    /// Native WebP encoder override, if set.
    #[must_use]
    pub fn webp(&self) -> Option<&WebpOptions> {
        self.webp.as_ref()
    }

    /// Override WebP output with native [`WebpOptions`].
    #[must_use]
    pub fn with_webp(mut self, options: WebpOptions) -> Self {
        self.webp = Some(options);
        self
    }

    /// Native PNG encoder override, if set.
    #[must_use]
    pub fn png(&self) -> Option<&PngOptions> {
        self.png.as_ref()
    }

    /// Override PNG output with native [`PngOptions`].
    #[must_use]
    pub fn with_png(mut self, options: PngOptions) -> Self {
        self.png = Some(options);
        self
    }

    /// Native JPEG encoder override, if set.
    #[must_use]
    pub fn jpeg(&self) -> Option<&JpegOptions> {
        self.jpeg.as_ref()
    }

    /// Override JPEG output with native [`JpegOptions`].
    #[must_use]
    pub fn with_jpeg(mut self, options: JpegOptions) -> Self {
        self.jpeg = Some(options);
        self
    }

    /// Native JPEG XL encoder override, if set.
    #[must_use]
    pub fn jpeg_xl(&self) -> Option<&JpegXlOptions> {
        self.jpeg_xl.as_ref()
    }

    /// Override JPEG XL output with native [`JpegXlOptions`].
    #[must_use]
    pub fn with_jpeg_xl(mut self, options: JpegXlOptions) -> Self {
        self.jpeg_xl = Some(options);
        self
    }
}

/// Per-variant alpha flattening resolution state: either inherit
/// [`Recipe::flatten`] or override it explicitly (including `None` to preserve
/// alpha on one variant while another variant flattens).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum VariantFlatten {
    #[default]
    Inherit,
    Override(Option<FlattenOptions>),
}

/// One crop branch of a [`Recipe`], producing `widths × formats` targets.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct Variant {
    pub(crate) crop: Crop,
    pub(crate) layout: Layout,
    pub(crate) formats: Vec<OutputFormat>,
    pub(crate) quality: Quality,
    pub(crate) quality_overrides: BTreeMap<u32, Quality>,
    pub(crate) without_enlargement: bool,
    pub(crate) composites: Vec<CompositeLayer>,
    pub(crate) extend: Option<ExtendOptions>,
    pub(crate) flatten: VariantFlatten,
}

impl Variant {
    /// Start a variant with `crop` and default quality ([`Quality::High`]).
    #[must_use]
    pub fn new(crop: Crop) -> Self {
        Self {
            crop,
            layout: Layout::Widths(Vec::new()),
            formats: Vec::new(),
            quality: Quality::High,
            quality_overrides: BTreeMap::new(),
            without_enlargement: false,
            composites: Vec::new(),
            extend: None,
            flatten: VariantFlatten::Inherit,
        }
    }

    /// Crop specification of this variant.
    #[must_use]
    pub fn crop(&self) -> Crop {
        self.crop
    }

    /// Width / density layout of this variant.
    #[must_use]
    pub fn layout(&self) -> &Layout {
        &self.layout
    }

    /// Set the target [`Layout`].
    #[must_use]
    pub fn with_layout(mut self, layout: Layout) -> Self {
        self.layout = layout;
        self
    }

    /// Set explicit target pixel widths (shorthand for `with_layout(Layout::widths(...))`).
    #[must_use]
    pub fn with_widths(mut self, widths: impl IntoIterator<Item = u32>) -> Self {
        self.layout = Layout::widths(widths);
        self
    }

    /// Output formats produced for every width in this variant.
    #[must_use]
    pub fn formats(&self) -> &[OutputFormat] {
        &self.formats
    }

    /// Set the output formats for this variant.
    #[must_use]
    pub fn with_formats(mut self, formats: impl IntoIterator<Item = OutputFormat>) -> Self {
        self.formats = formats.into_iter().collect();
        self
    }

    /// Base [`Quality`] level for this variant.
    #[must_use]
    pub fn quality(&self) -> Quality {
        self.quality
    }

    /// Set the base [`Quality`] level for this variant.
    #[must_use]
    pub fn with_quality(mut self, quality: Quality) -> Self {
        self.quality = quality;
        self
    }

    /// Override [`Quality`] for a specific expanded output pixel `width`
    /// (ADR-0045 decision 6).
    ///
    /// For [`Layout::css`], `width` is the expanded pixel width
    /// (`css_width * density`), not the CSS width. An override whose width
    /// matches no expanded target in this variant is refused by
    /// [`Recipe::validate`] with [`ProcessingErrorKind::InvalidOptions`]
    /// (ADR-0042).
    #[must_use]
    pub fn with_quality_for(mut self, width: u32, quality: Quality) -> Self {
        self.quality_overrides.insert(width, quality);
        self
    }

    /// Look up the effective [`Quality`] for pixel `width`.
    #[must_use]
    pub fn quality_for(&self, width: u32) -> Quality {
        self.quality_overrides
            .get(&width)
            .copied()
            .unwrap_or(self.quality)
    }

    /// Whether outputs are clamped to never enlarge beyond the cropped source.
    #[must_use]
    pub fn without_enlargement(&self) -> bool {
        self.without_enlargement
    }

    /// Clamp target dimensions so no target enlarges beyond the cropped source.
    #[must_use]
    pub fn with_without_enlargement(mut self, without_enlargement: bool) -> Self {
        self.without_enlargement = without_enlargement;
        self
    }

    /// Variant-specific composite overlay layers applied after any recipe-wide
    /// layers on every target of this variant (ADR-0057).
    ///
    /// Gravity anchors and signed pixel offsets are evaluated against each
    /// target's own output canvas `(width, height)`.
    #[must_use]
    pub fn composites(&self) -> &[CompositeLayer] {
        &self.composites
    }

    /// Append a variant-specific [`CompositeLayer`] applied on top of any
    /// recipe-wide layers and earlier variant layers (ADR-0057).
    #[must_use]
    pub fn with_composite(mut self, layer: CompositeLayer) -> Self {
        self.composites.push(layer);
        self
    }

    /// Replace this variant's composite layers with `layers` (ADR-0057).
    #[must_use]
    pub fn with_composites(mut self, layers: impl IntoIterator<Item = CompositeLayer>) -> Self {
        self.composites = layers.into_iter().collect();
        self
    }

    /// Optional per-variant canvas padding override (ADR-0056); `None`
    /// inherits the recipe-wide [`Recipe::extend`].
    #[must_use]
    pub fn extend(&self) -> Option<ExtendOptions> {
        self.extend
    }

    /// Override canvas padding for this variant (`None` inherits
    /// [`Recipe::extend`]; `Some(ExtendOptions::uniform(0))` disables padding
    /// for this variant even when a recipe-wide default is set).
    #[must_use]
    pub fn with_extend(mut self, extend: Option<ExtendOptions>) -> Self {
        self.extend = extend;
        self
    }

    /// Override alpha flattening for this variant (`Some(opts)` to flatten
    /// onto `opts`, or `None` to keep alpha even if [`Recipe::flatten`] is
    /// configured; ADR-0054).
    #[must_use]
    pub fn with_flatten(mut self, flatten: Option<FlattenOptions>) -> Self {
        self.flatten = VariantFlatten::Override(flatten);
        self
    }

    /// Resolve effective alpha flattening for this variant given the
    /// recipe-wide default (`recipe.flatten()`).
    #[must_use]
    pub fn effective_flatten(
        &self,
        recipe_flatten: Option<FlattenOptions>,
    ) -> Option<FlattenOptions> {
        match self.flatten {
            VariantFlatten::Inherit => recipe_flatten,
            VariantFlatten::Override(flatten) => flatten,
        }
    }
}

/// Resource and shape limits enforced before decoding and during execution
/// (ADR-0045 decision 8).
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
#[allow(clippy::struct_field_names)] // Matches TransformOptions/InspectionLimits `max_*` naming.
pub struct RecipeLimits {
    max_targets: usize,
    max_output_pixels: u64,
    max_input_bytes: usize,
    max_input_pixels: u64,
    max_managed_bytes: usize,
    max_output_bytes: usize,
}

impl Default for RecipeLimits {
    fn default() -> Self {
        Self {
            max_targets: 64,
            max_output_pixels: 200_000_000,
            max_input_bytes: TransformOptions::DEFAULT_MAX_INPUT_BYTES,
            max_input_pixels: TransformOptions::DEFAULT_MAX_INPUT_PIXELS,
            max_managed_bytes: TransformOptions::DEFAULT_MAX_MANAGED_BYTES,
            max_output_bytes: TransformOptions::DEFAULT_MAX_OUTPUT_BYTES,
        }
    }
}

impl RecipeLimits {
    /// Maximum number of expanded output targets across all variants (default 64).
    #[must_use]
    pub fn max_targets(&self) -> usize {
        self.max_targets
    }

    /// Set [`Self::max_targets`]; must be nonzero.
    #[must_use]
    pub fn with_max_targets(mut self, max_targets: usize) -> Self {
        self.max_targets = max_targets;
        self
    }

    /// Maximum total output pixels summed across all targets (default 200M).
    #[must_use]
    pub fn max_output_pixels(&self) -> u64 {
        self.max_output_pixels
    }

    /// Set [`Self::max_output_pixels`]; must be nonzero.
    #[must_use]
    pub fn with_max_output_pixels(mut self, max_output_pixels: u64) -> Self {
        self.max_output_pixels = max_output_pixels;
        self
    }

    /// Maximum compressed input size in bytes (default 64 MiB).
    #[must_use]
    pub fn max_input_bytes(&self) -> usize {
        self.max_input_bytes
    }

    /// Set [`Self::max_input_bytes`]; must be nonzero.
    #[must_use]
    pub fn with_max_input_bytes(mut self, max_input_bytes: usize) -> Self {
        self.max_input_bytes = max_input_bytes;
        self
    }

    /// Maximum decoded source pixels (default 100M).
    #[must_use]
    pub fn max_input_pixels(&self) -> u64 {
        self.max_input_pixels
    }

    /// Set [`Self::max_input_pixels`]; must be nonzero.
    #[must_use]
    pub fn with_max_input_pixels(mut self, max_input_pixels: u64) -> Self {
        self.max_input_pixels = max_input_pixels;
        self
    }

    /// Maximum engine-managed memory budget in bytes (default 2 GiB).
    #[must_use]
    pub fn max_managed_bytes(&self) -> usize {
        self.max_managed_bytes
    }

    /// Set [`Self::max_managed_bytes`]; must be nonzero.
    #[must_use]
    pub fn with_max_managed_bytes(mut self, max_managed_bytes: usize) -> Self {
        self.max_managed_bytes = max_managed_bytes;
        self
    }

    /// Maximum encoded output size in bytes per target (default 256 MiB).
    #[must_use]
    pub fn max_output_bytes(&self) -> usize {
        self.max_output_bytes
    }

    /// Set [`Self::max_output_bytes`]; must be nonzero.
    #[must_use]
    pub fn with_max_output_bytes(mut self, max_output_bytes: usize) -> Self {
        self.max_output_bytes = max_output_bytes;
        self
    }
}

/// Complete, declarative image processing recipe (ADR-0045).
///
/// Built fluently with [`Recipe::variant`], [`Recipe::layout`],
/// [`Recipe::widths`], [`Recipe::formats`], and [`Recipe::quality`], or from
/// explicit [`Variant`] structs via [`Recipe::with_variant`].
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct Recipe {
    pub(crate) variants: Vec<Variant>,
    pub(crate) rotation: Rotation,
    pub(crate) flip: bool,
    pub(crate) flop: bool,
    pub(crate) profile_policy: InputProfilePolicy,
    pub(crate) hdr_policy: HdrPolicy,
    pub(crate) metadata_policy: MetadataPolicy,
    pub(crate) filter: ResizeFilter,
    pub(crate) sharpen: Option<SharpenOptions>,
    pub(crate) composites: Vec<CompositeLayer>,
    pub(crate) extend: Option<ExtendOptions>,
    pub(crate) flatten: Option<FlattenOptions>,
    pub(crate) precision: WorkingPrecision,
    pub(crate) avif_decoder: AvifDecoder,
    pub(crate) kernel_level_ceiling: Option<KernelLevel>,
    pub(crate) encoder_overrides: EncoderOverrides,
    pub(crate) limits: RecipeLimits,
    pub(crate) cancellation_token: Option<CancellationToken>,
    pub(crate) deadline: Option<Instant>,
}

impl Default for Recipe {
    fn default() -> Self {
        Self::new()
    }
}

impl Recipe {
    /// Create an empty recipe with Ferrisma's defaults (`Strict` color policy,
    /// `Lanczos3` filter, `F32` working precision, default [`RecipeLimits`]).
    #[must_use]
    pub fn new() -> Self {
        Self {
            variants: Vec::new(),
            rotation: Rotation::None,
            flip: false,
            flop: false,
            profile_policy: InputProfilePolicy::Strict,
            hdr_policy: HdrPolicy::Refuse,
            metadata_policy: MetadataPolicy::DropAll,
            filter: ResizeFilter::Lanczos3,
            sharpen: None,
            composites: Vec::new(),
            extend: None,
            flatten: None,
            precision: WorkingPrecision::F32,
            avif_decoder: AvifDecoder::Dav1d,
            kernel_level_ceiling: None,
            encoder_overrides: EncoderOverrides::default(),
            limits: RecipeLimits::default(),
            cancellation_token: None,
            deadline: None,
        }
    }

    /// Append a new variant with `crop`; subsequent `.layout()`, `.widths()`,
    /// `.formats()`, `.quality()`, and `.quality_for()` calls configure it.
    #[must_use]
    pub fn variant(mut self, crop: Crop) -> Self {
        self.variants.push(Variant::new(crop));
        self
    }

    /// Append a pre-built [`Variant`].
    #[must_use]
    pub fn with_variant(mut self, variant: Variant) -> Self {
        self.variants.push(variant);
        self
    }

    fn current_variant_mut(&mut self) -> &mut Variant {
        if self.variants.is_empty() {
            self.variants.push(Variant::new(Crop::full()));
        }
        // Unwrap is infallible because we just ensured `!self.variants.is_empty()`.
        self.variants.last_mut().expect("variant present")
    }

    /// Set the [`Layout`] on the current variant (creating a full-frame variant
    /// if none has been added yet).
    #[must_use]
    pub fn layout(mut self, layout: Layout) -> Self {
        self.current_variant_mut().layout = layout;
        self
    }

    /// Set explicit target widths on the current variant (creating a full-frame
    /// variant if none has been added yet).
    #[must_use]
    pub fn widths(mut self, widths: impl IntoIterator<Item = u32>) -> Self {
        self.current_variant_mut().layout = Layout::widths(widths);
        self
    }

    /// Set output formats on the current variant.
    #[must_use]
    pub fn formats(mut self, formats: impl IntoIterator<Item = OutputFormat>) -> Self {
        self.current_variant_mut().formats = formats.into_iter().collect();
        self
    }

    /// Set the base [`Quality`] on the current variant.
    #[must_use]
    pub fn quality(mut self, quality: Quality) -> Self {
        self.current_variant_mut().quality = quality;
        self
    }

    /// Override [`Quality`] for a specific expanded output pixel `width` on the
    /// current variant (ADR-0045 decision 6).
    ///
    /// For [`Layout::css`], `width` is the expanded pixel width
    /// (`css_width * density`), not the CSS width. An override whose width
    /// matches no expanded target in the variant is refused by
    /// [`Recipe::validate`] with [`ProcessingErrorKind::InvalidOptions`]
    /// (ADR-0042).
    #[must_use]
    pub fn quality_for(mut self, width: u32, quality: Quality) -> Self {
        self.current_variant_mut()
            .quality_overrides
            .insert(width, quality);
        self
    }

    /// Clamp target dimensions on the current variant so outputs never enlarge
    /// beyond the cropped source.
    #[must_use]
    pub fn without_enlargement(mut self, without_enlargement: bool) -> Self {
        self.current_variant_mut().without_enlargement = without_enlargement;
        self
    }

    /// Append a [`CompositeLayer`] to the current variant (applied after any
    /// recipe-wide composites on each target of this variant; ADR-0057).
    ///
    /// Gravity and pixel offsets are evaluated per target canvas
    /// `(target_width, target_height)`.
    #[must_use]
    pub fn variant_composite(mut self, layer: CompositeLayer) -> Self {
        self.current_variant_mut().composites.push(layer);
        self
    }

    /// Replace the current variant's composite layers with `layers` (ADR-0057).
    #[must_use]
    pub fn variant_composites(mut self, layers: impl IntoIterator<Item = CompositeLayer>) -> Self {
        self.current_variant_mut().composites = layers.into_iter().collect();
        self
    }

    /// Override canvas padding on the current variant (`None` inherits
    /// [`Self::extend`]; `Some(ExtendOptions::uniform(0))` disables padding
    /// for this variant even when a recipe-wide default is set).
    #[must_use]
    pub fn variant_extend(mut self, extend: Option<ExtendOptions>) -> Self {
        self.current_variant_mut().extend = extend;
        self
    }

    /// Override alpha flattening on the current variant (`Some(opts)` to
    /// flatten onto `opts`, or `None` to keep alpha even when
    /// [`Recipe::with_flatten`] is set; ADR-0054).
    #[must_use]
    pub fn variant_flatten(mut self, flatten: Option<FlattenOptions>) -> Self {
        self.current_variant_mut().flatten = VariantFlatten::Override(flatten);
        self
    }

    /// Variants declared in this recipe.
    #[must_use]
    pub fn variants(&self) -> &[Variant] {
        &self.variants
    }

    /// Explicit clockwise orthogonal rotation applied after source EXIF/AVIF
    /// auto-orientation and before [`Self::flip`], [`Self::flop`], and variant
    /// crops (ADR-0055); default [`Rotation::None`].
    #[must_use]
    pub fn rotation(&self) -> Rotation {
        self.rotation
    }

    /// Set [`Self::rotation`].
    #[must_use]
    pub fn with_rotation(mut self, rotation: Rotation) -> Self {
        self.rotation = rotation;
        self
    }

    /// Mirror vertically (top-to-bottom) after source auto-orientation and
    /// [`Self::rotation`], and before variant crops (ADR-0055); default
    /// `false`. Commutes with [`Self::flop`].
    #[must_use]
    pub fn flip(&self) -> bool {
        self.flip
    }

    /// Set [`Self::flip`].
    #[must_use]
    pub fn with_flip(mut self, flip: bool) -> Self {
        self.flip = flip;
        self
    }

    /// Mirror horizontally (left-to-right) after source auto-orientation and
    /// [`Self::rotation`], and before variant crops (ADR-0055); default
    /// `false`. Commutes with [`Self::flip`].
    #[must_use]
    pub fn flop(&self) -> bool {
        self.flop
    }

    /// Set [`Self::flop`].
    #[must_use]
    pub fn with_flop(mut self, flop: bool) -> Self {
        self.flop = flop;
        self
    }

    /// The explicit user-requested orthogonal transform fused in `D4`
    /// (`rotation` -> `flip` -> `flop`, ADR-0055).
    pub(crate) fn user_orientation(&self) -> Orientation {
        Orientation::from_user_transform(self.rotation, self.flip, self.flop)
    }

    /// Input color profile policy; default [`InputProfilePolicy::Strict`].
    #[must_use]
    pub fn profile_policy(&self) -> InputProfilePolicy {
        self.profile_policy
    }

    /// Set [`Self::profile_policy`].
    #[must_use]
    pub fn with_profile_policy(mut self, profile_policy: InputProfilePolicy) -> Self {
        self.profile_policy = profile_policy;
        self
    }

    /// HDR handling policy (ADR-0047); default [`HdrPolicy::Refuse`].
    #[must_use]
    pub fn hdr_policy(&self) -> HdrPolicy {
        self.hdr_policy
    }

    /// Set [`Self::hdr_policy`].
    #[must_use]
    pub fn with_hdr_policy(mut self, hdr_policy: HdrPolicy) -> Self {
        self.hdr_policy = hdr_policy;
        self
    }

    /// Selective metadata preservation policy (ADR-0052); default
    /// [`MetadataPolicy::DropAll`].
    #[must_use]
    pub fn metadata_policy(&self) -> MetadataPolicy {
        self.metadata_policy
    }

    /// Set [`Self::metadata_policy`].
    #[must_use]
    pub fn with_metadata_policy(mut self, metadata_policy: MetadataPolicy) -> Self {
        self.metadata_policy = metadata_policy;
        self
    }

    /// Resampling filter; default [`ResizeFilter::Lanczos3`].
    #[must_use]
    pub fn filter(&self) -> ResizeFilter {
        self.filter
    }

    /// Set [`Self::filter`].
    #[must_use]
    pub fn with_filter(mut self, filter: ResizeFilter) -> Self {
        self.filter = filter;
        self
    }

    /// Optional post-downscale unsharp-mask sharpening applied in linear light
    /// after vertical resampling and before quantization (ADR-0051); default
    /// `None` (disabled).
    #[must_use]
    pub fn sharpen(&self) -> Option<SharpenOptions> {
        self.sharpen
    }

    /// Set [`Self::sharpen`].
    #[must_use]
    pub fn with_sharpen(mut self, sharpen: Option<SharpenOptions>) -> Self {
        self.sharpen = sharpen;
        self
    }

    /// Recipe-wide composite overlay layers applied in declared order to every
    /// target across all variants (before any per-variant layers; ADR-0057).
    ///
    /// Gravity anchors and signed pixel offsets are evaluated against each
    /// target's own output canvas `(target_width, target_height)`. Overlays
    /// reused across multiple targets are decoded once per [`Engine::run`](crate::pipeline::Engine::run).
    #[must_use]
    pub fn composites(&self) -> &[CompositeLayer] {
        &self.composites
    }

    /// Append a recipe-wide [`CompositeLayer`] applied to every target across
    /// all variants (ADR-0057).
    #[must_use]
    pub fn with_composite(mut self, layer: CompositeLayer) -> Self {
        self.composites.push(layer);
        self
    }

    /// Replace the recipe-wide composite layers with `layers` (ADR-0057).
    #[must_use]
    pub fn with_composites(mut self, layers: impl IntoIterator<Item = CompositeLayer>) -> Self {
        self.composites = layers.into_iter().collect();
        self
    }

    /// Optional recipe-wide default linear-light alpha flattening background
    /// color (ADR-0054); default `None` (disabled). Applied after compositing
    /// and before quantization / canvas extension. Individual variants may
    /// override this via [`Variant::with_flatten`] or [`Recipe::variant_flatten`].
    #[must_use]
    pub fn flatten(&self) -> Option<FlattenOptions> {
        self.flatten
    }

    /// Set [`Self::flatten`].
    #[must_use]
    pub fn with_flatten(mut self, flatten: Option<FlattenOptions>) -> Self {
        self.flatten = flatten;
        self
    }

    /// Optional recipe-wide canvas padding applied after crop, resize,
    /// sharpening, compositing, and alpha flattening, before encoding
    /// (ADR-0056); default `None` (disabled). Individual variants may override
    /// this via [`Variant::with_extend`] or [`Recipe::variant_extend`].
    #[must_use]
    pub fn extend(&self) -> Option<ExtendOptions> {
        self.extend
    }

    /// Set [`Self::extend`].
    #[must_use]
    pub fn with_extend(mut self, extend: Option<ExtendOptions>) -> Self {
        self.extend = extend;
        self
    }

    /// Resolve effective non-zero canvas padding for `variant`.
    pub(crate) fn effective_extend(&self, variant: &Variant) -> Option<ExtendOptions> {
        variant.extend.or(self.extend).filter(|ext| !ext.is_zero())
    }
    /// Working precision; default [`WorkingPrecision::F32`].
    #[must_use]
    pub fn precision(&self) -> WorkingPrecision {
        self.precision
    }

    /// Set [`Self::precision`].
    #[must_use]
    pub fn with_precision(mut self, precision: WorkingPrecision) -> Self {
        self.precision = precision;
        self
    }

    /// AV1 decoder used for AVIF inputs; default [`AvifDecoder::Dav1d`].
    #[must_use]
    pub fn avif_decoder(&self) -> AvifDecoder {
        self.avif_decoder
    }

    /// Set [`Self::avif_decoder`].
    #[must_use]
    pub fn with_avif_decoder(mut self, avif_decoder: AvifDecoder) -> Self {
        self.avif_decoder = avif_decoder;
        self
    }

    /// Optional SIMD kernel level ceiling (diagnostic, experimental).
    #[must_use]
    pub fn kernel_level_ceiling(&self) -> Option<KernelLevel> {
        self.kernel_level_ceiling
    }

    /// Set [`Self::kernel_level_ceiling`].
    #[must_use]
    pub fn with_kernel_level_ceiling(mut self, ceiling: Option<KernelLevel>) -> Self {
        self.kernel_level_ceiling = ceiling;
        self
    }

    /// Experimental per-encoder native option overrides.
    #[must_use]
    pub fn encoder_overrides(&self) -> &EncoderOverrides {
        &self.encoder_overrides
    }

    /// Set [`Self::encoder_overrides`].
    ///
    /// Overrides for formats that no variant emits are refused by
    /// [`Recipe::validate`] with [`ProcessingErrorKind::InvalidOptions`].
    #[must_use]
    pub fn with_encoder_overrides(mut self, overrides: EncoderOverrides) -> Self {
        self.encoder_overrides = overrides;
        self
    }

    /// Convenience helper to override AVIF output with native [`AvifOptions`].
    ///
    /// Refused by [`Recipe::validate`] with [`ProcessingErrorKind::InvalidOptions`]
    /// when no variant emits [`OutputFormat::Avif`].
    #[must_use]
    pub fn with_avif_options(mut self, options: AvifOptions) -> Self {
        self.encoder_overrides.avif = Some(options);
        self
    }

    /// Convenience helper to override WebP output with native [`WebpOptions`].
    ///
    /// Refused by [`Recipe::validate`] with [`ProcessingErrorKind::InvalidOptions`]
    /// when no variant emits [`OutputFormat::WebP`].
    #[must_use]
    pub fn with_webp_options(mut self, options: WebpOptions) -> Self {
        self.encoder_overrides.webp = Some(options);
        self
    }

    /// Convenience helper to override JPEG XL output with native [`JpegXlOptions`].
    ///
    /// Refused by [`Recipe::validate`] with [`ProcessingErrorKind::InvalidOptions`]
    /// when no variant emits [`OutputFormat::JpegXl`].
    #[must_use]
    pub fn with_jpeg_xl_options(mut self, options: JpegXlOptions) -> Self {
        self.encoder_overrides.jpeg_xl = Some(options);
        self
    }

    /// Resource and target-count limits enforced before decoding.
    #[must_use]
    pub fn limits(&self) -> &RecipeLimits {
        &self.limits
    }

    /// Set [`Self::limits`].
    #[must_use]
    pub fn with_limits(mut self, limits: RecipeLimits) -> Self {
        self.limits = limits;
        self
    }

    /// Optional cooperative cancellation token.
    #[must_use]
    pub fn cancellation_token(&self) -> Option<&CancellationToken> {
        self.cancellation_token.as_ref()
    }

    /// Set [`Self::cancellation_token`].
    #[must_use]
    pub fn with_cancellation_token(mut self, token: Option<CancellationToken>) -> Self {
        self.cancellation_token = token;
        self
    }

    /// Optional monotonic execution deadline.
    #[must_use]
    pub fn deadline(&self) -> Option<Instant> {
        self.deadline
    }

    /// Set [`Self::deadline`].
    #[must_use]
    pub fn with_deadline(mut self, deadline: Option<Instant>) -> Self {
        self.deadline = deadline;
        self
    }

    /// Total number of targets this recipe expands to.
    #[must_use]
    pub fn target_count(&self) -> usize {
        self.variants
            .iter()
            .map(|v| {
                let widths = match &v.layout {
                    Layout::Widths(w) | Layout::WidthsWithIgnoredDensities { widths: w, .. } => {
                        w.len()
                    }
                    Layout::Css { densities, .. } => densities.len(),
                };
                widths.saturating_mul(v.formats.len())
            })
            .fold(0_usize, usize::saturating_add)
    }

    /// Canonical JSON representation of this recipe (ADR-0045 decision 8,
    /// schema version `2`).
    ///
    /// Object keys, aspect-ratio GCDs, and `-0.0` are normalized, while list
    /// order and multiplicity (`variants`, `widths`, `densities`, `formats`)
    /// are preserved to match execution order and target count.
    #[must_use]
    pub fn canonical_json(&self) -> String {
        canonical::canonical_json(self)
    }

    /// Stable cross-platform SHA-256 hash of [`Self::canonical_json`].
    ///
    /// Covers only the recipe specification—not input image bytes, engine
    /// version, or quality-table revisions. For
    /// [`CompositeSource::Path`](crate::pipeline::CompositeSource::Path),
    /// canonical JSON records only the overlay path (not its file contents),
    /// whereas [`CompositeSource::Bytes`](crate::pipeline::CompositeSource::Bytes)
    /// embeds the overlay's SHA-256 content digest directly. Caches storing
    /// encoded bytes should pair this hash with the input digest, any
    /// file-backed overlay content digests, and the Ferrisma version.
    #[must_use]
    pub fn hash(&self) -> RecipeHash {
        let json = self.canonical_json();
        RecipeHash::sha256(json.as_bytes())
    }

    /// Validate all recipe parameters, crops, focus coordinates, encoder
    /// overrides, and static limits before opening or decoding any input
    /// (ADR-0045 decision 8).
    ///
    /// # Errors
    /// Returns [`ProcessingErrorKind::InvalidOptions`] for invalid geometry,
    /// focus, or limits, or [`ProcessingErrorKind::ResourceExhausted`] when
    /// target count exceeds [`RecipeLimits::max_targets`].
    #[allow(clippy::too_many_lines)]
    pub fn validate(&self) -> Result<(), ProcessingError> {
        self.hdr_policy.validate()?;
        if let Some(sharpen) = self.sharpen {
            sharpen.validate()?;
        }
        crate::composite::validate_layers(&self.composites)?;
        if let Some(extend) = self.extend {
            extend.validate_padding_sums()?;
        }
        if self.limits.max_targets == 0
            || self.limits.max_output_pixels == 0
            || self.limits.max_input_bytes == 0
            || self.limits.max_input_pixels == 0
            || self.limits.max_managed_bytes == 0
            || self.limits.max_output_bytes == 0
        {
            return Err(ProcessingError::new(
                ProcessingErrorKind::InvalidOptions,
                "recipe limits must all be nonzero",
            ));
        }
        if self.variants.is_empty() {
            return Err(ProcessingError::new(
                ProcessingErrorKind::InvalidOptions,
                "recipe must declare at least one variant",
            ));
        }

        let mut emitted = EmittedFormats::default();
        let mut total_targets = 0_usize;
        for variant in &self.variants {
            let count = validate_variant(
                variant,
                self.effective_extend(variant),
                &self.encoder_overrides,
                &mut emitted,
            )?;
            total_targets = total_targets.checked_add(count).ok_or_else(|| {
                ProcessingError::new(
                    ProcessingErrorKind::ResourceExhausted,
                    "recipe target count overflow",
                )
            })?;
        }

        if total_targets > self.limits.max_targets {
            return Err(ProcessingError::new(
                ProcessingErrorKind::ResourceExhausted,
                format!(
                    "recipe expands to {total_targets} targets; configured max_targets is {}",
                    self.limits.max_targets
                ),
            ));
        }

        validate_encoder_overrides(&self.encoder_overrides, emitted)?;
        Ok(())
    }
}

fn validate_variant(
    variant: &Variant,
    effective_extend: Option<ExtendOptions>,
    encoder_overrides: &EncoderOverrides,
    emitted: &mut EmittedFormats,
) -> Result<usize, ProcessingError> {
    validate_crop(variant.crop)?;
    crate::composite::validate_layers(&variant.composites)?;
    if let Some(extend) = variant.extend {
        extend.validate_padding_sums()?;
    }
    let widths = variant.layout.expand()?;
    if variant.formats.is_empty() {
        return Err(ProcessingError::new(
            ProcessingErrorKind::InvalidOptions,
            "recipe variant must specify at least one output format",
        ));
    }
    for &override_width in variant.quality_overrides.keys() {
        if !widths
            .iter()
            .any(|&(target_width, _)| target_width == override_width)
        {
            return Err(ProcessingError::new(
                ProcessingErrorKind::InvalidOptions,
                format!(
                    "quality_for width {override_width} does not match any expanded target pixel width in this variant"
                ),
            ));
        }
    }
    for &format in &variant.formats {
        match format {
            OutputFormat::Avif => emitted.avif = true,
            OutputFormat::WebP => emitted.webp = true,
            OutputFormat::Png => emitted.png = true,
            OutputFormat::Jpeg => {
                emitted.jpeg = true;
                if let Some(extend) = effective_extend {
                    extend.validate_output_alpha(OutputFormat::Jpeg, false)?;
                }
                if encoder_overrides.jpeg.is_none() {
                    for &(target_width, _) in &widths {
                        let eff = variant
                            .quality_overrides
                            .get(&target_width)
                            .copied()
                            .unwrap_or(variant.quality);
                        if eff == Quality::Lossless {
                            return Err(ProcessingError::new(
                                ProcessingErrorKind::InvalidOptions,
                                "Quality::Lossless is not supported for OutputFormat::Jpeg; use PNG, WebP, JPEG XL, or AVIF for lossless output",
                            ));
                        }
                    }
                }
            }
            OutputFormat::JpegXl => emitted.jpeg_xl = true,
        }
    }
    widths
        .len()
        .checked_mul(variant.formats.len())
        .ok_or_else(|| {
            ProcessingError::new(
                ProcessingErrorKind::ResourceExhausted,
                "recipe target count overflow",
            )
        })
}

/// One encoded output produced by [`Engine::run`](crate::pipeline::Engine::run).
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct TargetOutput {
    /// Zero-based index of the [`Variant`] in the recipe.
    pub variant_index: usize,
    /// Encoded output format.
    pub format: OutputFormat,
    /// Output width in pixels.
    pub width: u32,
    /// Output height in pixels.
    pub height: u32,
    /// Screen pixel density (`1` for [`Layout::Widths`], or the density from [`Layout::Css`]).
    pub density: u8,
    /// Resolved crop rectangle in post-transform display coordinates used for
    /// this variant.
    pub crop: crate::pipeline::Crop,
    /// How this variant's crop focus was resolved.
    pub focus_used: ResolvedFocus,
    /// Encoded output bytes (empty when written only to a file/writer sink via `run_into`).
    pub bytes: Vec<u8>,
    /// Per-target processing report.
    pub report: ProcessingReport,
}

impl TargetOutput {
    /// Write [`Self::bytes`] to any [`Write`] sink.
    ///
    /// # Errors
    /// Propagates any I/O error from `writer`.
    pub fn write_to(&self, writer: &mut impl Write) -> std::io::Result<()> {
        writer.write_all(&self.bytes)
    }
}

/// Summary report for an entire [`Engine::run`](crate::pipeline::Engine::run) execution.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct RecipeReport {
    /// Number of decode requests sent to the underlying codec (`1` for every
    /// successful recipe execution).
    pub decoder_requests: u32,
    /// Work performed by the single decode covering [`Self::union_crop`].
    pub decoder_work: DecoderWork,
    /// Bounding rectangle in post-transform display coordinates covering all
    /// variants.
    pub union_crop: crate::pipeline::Crop,
    /// Peak engine-managed memory observed across the single decode and target
    /// executions.
    pub peak_managed_bytes: usize,
    /// Engine-managed bytes materialized to buffer the decoded [`Self::union_crop`]
    /// for multi-target reuse (`0` for single-target recipes that stream directly).
    pub source_buffer_bytes: usize,
    /// Number of resize/transform executions performed across the recipe.
    ///
    /// When multiple targets share identical `(crop, width, height, filter)`
    /// geometry, the engine executes the resize once and reuses the shared
    /// intermediate across the remaining targets, so
    /// `resize_executions + shared_intermediate_reuses == targets.len() as u32`.
    pub resize_executions: u32,
    /// Number of resized intermediate frames materialized for reuse across
    /// targets sharing identical `(crop, width, height, filter)` geometry.
    pub shared_intermediates_materialized: u32,
    /// Number of target encodes that reused an already-materialized shared
    /// intermediate instead of recomputing the resize.
    pub shared_intermediate_reuses: u32,
    /// Peak engine-managed bytes simultaneously held in materialized resized
    /// intermediate frames (`0` when no shared intermediate was materialized).
    pub shared_intermediate_peak_bytes: usize,
    /// Number of distinct composite overlay decode requests performed across
    /// the recipe (`0` when no composite layers are configured; proves each
    /// unique overlay decodes once per [`Engine::run`](crate::pipeline::Engine::run)).
    pub overlay_decoder_requests: u32,
    /// Total engine-managed linear overlay pixel buffer bytes retained in the
    /// recipe's deduplicated overlay cache (`0` when no composites are
    /// configured).
    pub overlay_buffer_bytes: usize,
    /// Unenforced estimate of codec-internal working memory allocated inside
    /// the single decode outside [`Self::peak_managed_bytes`] (ADR-0004,
    /// issue #48).
    pub decoder_internal_memory: crate::pipeline::CodecMemoryEstimate,
    /// Stable SHA-256 hash of the executed recipe.
    pub recipe_hash: RecipeHash,
    /// Total wall-clock duration of the recipe run.
    pub total_duration: Duration,
}

/// Complete output returned by [`Engine::run`](crate::pipeline::Engine::run).
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct RecipeOutput {
    /// Encoded targets in variant × width × format order.
    pub targets: Vec<TargetOutput>,
    /// Execution summary including the single-decode proof (`decoder_requests == 1`).
    pub report: RecipeReport,
}

fn validate_crop(crop: Crop) -> Result<(), ProcessingError> {
    match crop.kind {
        CropKind::Full { focus } => {
            if focus.is_some() {
                return Err(ProcessingError::new(
                    ProcessingErrorKind::InvalidOptions,
                    "Crop::focus applies only to Crop::aspect, not Crop::full",
                ));
            }
            Ok(())
        }
        CropKind::Rect {
            x,
            y,
            width,
            height,
            focus,
        } => {
            if focus.is_some() {
                return Err(ProcessingError::new(
                    ProcessingErrorKind::InvalidOptions,
                    "Crop::focus applies only to Crop::aspect, not Crop::rect",
                ));
            }
            Rect::new(x, y, width, height)?;
            Ok(())
        }
        CropKind::Aspect {
            width,
            height,
            focus,
        } => {
            if width == 0 || height == 0 {
                return Err(ProcessingError::new(
                    ProcessingErrorKind::InvalidOptions,
                    "aspect ratio dimensions must be nonzero",
                ));
            }
            validate_focus(focus)
        }
    }
}

fn validate_focus(focus: Focus) -> Result<(), ProcessingError> {
    match focus {
        Focus::Center | Focus::Metadata => Ok(()),
        Focus::Point { x, y } => {
            if !x.is_finite()
                || !y.is_finite()
                || !(0.0..=1.0).contains(&x)
                || !(0.0..=1.0).contains(&y)
            {
                return Err(ProcessingError::new(
                    ProcessingErrorKind::InvalidOptions,
                    "focus point coordinates must be finite values in 0.0..=1.0",
                ));
            }
            Ok(())
        }
        Focus::Region {
            x,
            y,
            width,
            height,
        } => {
            if !x.is_finite()
                || !y.is_finite()
                || !width.is_finite()
                || !height.is_finite()
                || !(0.0..=1.0).contains(&x)
                || !(0.0..=1.0).contains(&y)
                || width <= 0.0
                || height <= 0.0
                || x + width > 1.0001
                || y + height > 1.0001
            {
                return Err(ProcessingError::new(
                    ProcessingErrorKind::InvalidOptions,
                    "focus region must be finite and within 0.0..=1.0 with nonzero extent",
                ));
            }
            Ok(())
        }
    }
}

#[derive(Default, Clone, Copy)]
#[allow(clippy::struct_excessive_bools)]
struct EmittedFormats {
    avif: bool,
    webp: bool,
    png: bool,
    jpeg: bool,
    jpeg_xl: bool,
}

#[allow(
    clippy::too_many_lines,
    reason = "validates native encoder overrides for all five output formats in one place"
)]
fn validate_encoder_overrides(
    overrides: &EncoderOverrides,
    emitted: EmittedFormats,
) -> Result<(), ProcessingError> {
    if let Some(webp) = &overrides.webp {
        if !emitted.webp {
            return Err(ProcessingError::new(
                ProcessingErrorKind::InvalidOptions,
                "WebP encoder override is set, but no recipe variant emits OutputFormat::WebP",
            ));
        }
        match webp {
            WebpOptions::Lossy(lossy) => {
                if !lossy.quality().is_finite() || !(1.0..=100.0).contains(&lossy.quality()) {
                    return Err(ProcessingError::new(
                        ProcessingErrorKind::InvalidOptions,
                        "WebP lossy quality must be between 1 and 100",
                    ));
                }
                if lossy.method() > WebpOptions::MAX_METHOD {
                    return Err(ProcessingError::new(
                        ProcessingErrorKind::InvalidOptions,
                        "WebP lossy method must be between 0 and 6",
                    ));
                }
            }
            WebpOptions::Lossless(lossless) => {
                if lossless.level() > 9 {
                    return Err(ProcessingError::new(
                        ProcessingErrorKind::InvalidOptions,
                        "WebP lossless level must be between 0 and 9",
                    ));
                }
            }
        }
    }
    if let Some(jxl) = &overrides.jpeg_xl {
        if !emitted.jpeg_xl {
            return Err(ProcessingError::new(
                ProcessingErrorKind::InvalidOptions,
                "JPEG XL encoder override is set, but no recipe variant emits OutputFormat::JpegXl",
            ));
        }
        match jxl {
            JpegXlOptions::Lossless(lossless) => {
                if lossless.effort() != 2 {
                    return Err(ProcessingError::new(
                        ProcessingErrorKind::InvalidOptions,
                        "JPEG XL lossless effort must be 2",
                    ));
                }
            }
            JpegXlOptions::Lossy(lossy) => {
                let d = lossy.distance();
                if !d.is_finite()
                    || d < JpegXlOptions::MIN_LOSSY_DISTANCE
                    || d >= JpegXlOptions::MAX_LOSSY_DISTANCE
                {
                    return Err(ProcessingError::new(
                        ProcessingErrorKind::InvalidOptions,
                        "JPEG XL lossy distance must be in [0.05, 3.0)",
                    ));
                }
            }
        }
    }
    if let Some(avif) = &overrides.avif {
        if !emitted.avif {
            return Err(ProcessingError::new(
                ProcessingErrorKind::InvalidOptions,
                "AVIF encoder override is set, but no recipe variant emits OutputFormat::Avif",
            ));
        }
        if avif.quality() > 100 || avif.alpha_quality() > 100 || avif.speed() > 10 {
            return Err(ProcessingError::new(
                ProcessingErrorKind::InvalidOptions,
                "AVIF quality/alpha_quality must be 0..=100 and speed 0..=10",
            ));
        }
    }
    if let Some(png) = &overrides.png {
        if !emitted.png {
            return Err(ProcessingError::new(
                ProcessingErrorKind::InvalidOptions,
                "PNG encoder override is set, but no recipe variant emits OutputFormat::Png",
            ));
        }
        if let PngCompression::Level(level) = png.compression()
            && level > 9
        {
            return Err(ProcessingError::new(
                ProcessingErrorKind::InvalidOptions,
                "PNG compression level must be in 0..=9",
            ));
        }
    }
    if let Some(jpeg) = &overrides.jpeg {
        if !emitted.jpeg {
            return Err(ProcessingError::new(
                ProcessingErrorKind::InvalidOptions,
                "JPEG encoder override is set, but no recipe variant emits OutputFormat::Jpeg",
            ));
        }
        if jpeg.quality() == 0 || jpeg.quality() > 100 {
            return Err(ProcessingError::new(
                ProcessingErrorKind::InvalidOptions,
                "JPEG quality must be in 1..=100",
            ));
        }
    }
    Ok(())
}

/// Resolve a variant's [`Crop`] against an upright image of `size`, using
/// optional XMP metadata focus if `Focus::Metadata` is requested.
pub(crate) fn resolve_variant_crop(
    crop: Crop,
    size: Size,
    metadata_focus: Option<xmp_focus::MetadataFocus>,
) -> Result<(Rect, ResolvedFocus), ProcessingError> {
    match crop.kind {
        CropKind::Full { .. } => Ok((
            Rect::new(0, 0, size.width, size.height)?,
            ResolvedFocus::Center,
        )),
        CropKind::Rect {
            x,
            y,
            width,
            height,
            ..
        } => {
            let rect = Rect::new(x, y, width, height)?;
            if !rect.fits(size) {
                return Err(crate::error::Error::OutOfBounds.into());
            }
            Ok((rect, ResolvedFocus::Center))
        }
        CropKind::Aspect {
            width: aw,
            height: ah,
            focus,
        } => {
            let (crop_w, crop_h) = aspect_crop_dimensions(size, aw, ah)?;
            let (focus_center, resolved) = match focus {
                Focus::Center => (None, ResolvedFocus::Center),
                Focus::Point { x, y } => (
                    Some(xmp_focus::FocusCenter::Normalized {
                        x: f64::from(x),
                        y: f64::from(y),
                    }),
                    ResolvedFocus::ExplicitPoint,
                ),
                Focus::Region {
                    x,
                    y,
                    width,
                    height,
                } => (
                    Some(xmp_focus::FocusCenter::Normalized {
                        x: f64::from(x + width * 0.5),
                        y: f64::from(y + height * 0.5),
                    }),
                    ResolvedFocus::ExplicitRegion,
                ),
                Focus::Metadata => match metadata_focus {
                    Some(mf) => (
                        Some(mf.center),
                        match mf.source {
                            xmp_focus::MetadataFocusSource::Iptc => ResolvedFocus::MetadataIptc,
                            xmp_focus::MetadataFocusSource::Mwg => ResolvedFocus::MetadataMwg,
                        },
                    ),
                    None => (None, ResolvedFocus::MetadataFallbackCenter),
                },
            };
            let snap_metadata_ulp = matches!(
                resolved,
                ResolvedFocus::MetadataIptc | ResolvedFocus::MetadataMwg
            );
            let (x, y) = match focus_center {
                None => ((size.width - crop_w) / 2, (size.height - crop_h) / 2),
                Some(xmp_focus::FocusCenter::Normalized { x: fx, y: fy }) => (
                    place_axis(size.width, crop_w, fx, snap_metadata_ulp),
                    place_axis(size.height, crop_h, fy, snap_metadata_ulp),
                ),
                Some(xmp_focus::FocusCenter::DisplayPixels { x: px, y: py }) => (
                    place_axis_pixels(size.width, crop_w, px, snap_metadata_ulp),
                    place_axis_pixels(size.height, crop_h, py, snap_metadata_ulp),
                ),
            };
            Ok((Rect::new(x, y, crop_w, crop_h)?, resolved))
        }
    }
}

fn aspect_crop_dimensions(size: Size, aw: u32, ah: u32) -> Result<(u32, u32), ProcessingError> {
    let lhs = u64::from(size.width) * u64::from(ah);
    let rhs = u64::from(size.height) * u64::from(aw);
    match lhs.cmp(&rhs) {
        std::cmp::Ordering::Greater => {
            // Source is wider than aspect: full height, floor width.
            let w = ((u64::from(size.height) * u64::from(aw)) / u64::from(ah))
                .max(1)
                .min(u64::from(size.width));
            let crop_w = u32::try_from(w).map_err(|_| crate::error::Error::GeometryOverflow)?;
            Ok((crop_w, size.height))
        }
        std::cmp::Ordering::Less => {
            // Source is taller than aspect: full width, floor height.
            let h = ((u64::from(size.width) * u64::from(ah)) / u64::from(aw))
                .max(1)
                .min(u64::from(size.height));
            let crop_h = u32::try_from(h).map_err(|_| crate::error::Error::GeometryOverflow)?;
            Ok((size.width, crop_h))
        }
        std::cmp::Ordering::Equal => Ok((size.width, size.height)),
    }
}

fn place_axis(total: u32, crop: u32, normalized_center: f64, snap_metadata_ulp: bool) -> u32 {
    place_axis_pixels(
        total,
        crop,
        normalized_center * f64::from(total),
        snap_metadata_ulp,
    )
}

fn place_axis_pixels(total: u32, crop: u32, center_px: f64, snap_metadata_ulp: bool) -> u32 {
    let max_origin = total.saturating_sub(crop);
    if max_origin == 0 {
        return 0;
    }
    // For metadata-derived centers (`Focus::Metadata`), absorb a few f64 ULPs
    // of decimal/mirror rounding error (e.g.
    // `(1.0 - (0.37 + 0.4 * 0.5)) * 100.0 - 20.0 == 22.999999999999993`) so
    // exact integer crop origins never floor to `N - 1`. Explicit
    // `Focus::Point` and `Focus::Region` keep strict `.floor()` (zero
    // tolerance) for exact compatibility across all `f32` bit patterns.
    let tol = if snap_metadata_ulp {
        64.0 * f64::EPSILON * f64::from(total).max(1.0)
    } else {
        0.0
    };
    let desired = (center_px - f64::from(crop) * 0.5 + tol).floor();
    if desired <= 0.0 {
        return 0;
    }
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let origin = desired as u64;
    u32::try_from(origin.min(u64::from(max_origin))).unwrap_or(max_origin)
}

/// Infer [`ImageFormat`] from a path extension.
pub(crate) fn infer_input_format(path: &Path) -> Result<ImageFormat, ProcessingError> {
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    match ext.as_str() {
        "jpg" | "jpeg" => Ok(ImageFormat::Jpeg),
        "webp" => Ok(ImageFormat::WebP),
        "png" => Ok(ImageFormat::Png),
        "jxl" => Ok(ImageFormat::JpegXl),
        "avif" => Ok(ImageFormat::Avif),
        _ => Err(ProcessingError::new(
            ProcessingErrorKind::UnsupportedInput,
            format!(
                "unsupported input file extension for {}; expected .jpg, .jpeg, .webp, .png, .jxl or .avif",
                path.display()
            ),
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_invalid(recipe: &Recipe, expected_substr: &str) {
        let err = recipe
            .validate()
            .expect_err("expected recipe validation to fail");
        assert_eq!(
            err.kind(),
            ProcessingErrorKind::InvalidOptions,
            "unexpected error kind for {err}"
        );
        let msg = err.to_string();
        assert!(
            msg.contains(expected_substr),
            "expected error message {msg:?} to contain {expected_substr:?}"
        );
    }

    #[test]
    fn focus_on_non_aspect_crop_is_refused() {
        for focus in [
            Focus::Center,
            Focus::Point { x: 0.9, y: 0.9 },
            Focus::Region {
                x: 0.1,
                y: 0.2,
                width: 0.3,
                height: 0.4,
            },
            Focus::Metadata,
        ] {
            let rect_crop = Crop::rect(0, 0, 100, 100).focus(focus);
            assert_eq!(rect_crop.aspect_focus(), None);
            let rect_recipe = Recipe::new()
                .variant(rect_crop)
                .widths([64])
                .formats([Format::WebP]);
            assert_invalid(&rect_recipe, "Crop::aspect");

            let full_crop = Crop::full().focus(focus);
            assert_eq!(full_crop.aspect_focus(), None);
            let full_recipe = Recipe::new()
                .variant(full_crop)
                .widths([64])
                .formats([Format::WebP]);
            assert_invalid(&full_recipe, "Crop::aspect");
        }

        // Valid aspect crops with any valid focus and full/rect crops without focus pass.
        for crop in [
            Crop::full(),
            Crop::rect(0, 0, 100, 100),
            Crop::aspect(16, 9),
            Crop::aspect(16, 9).focus(Focus::Center),
            Crop::aspect(16, 9).focus(Focus::Point { x: 0.9, y: 0.9 }),
            Crop::aspect(16, 9).focus(Focus::Metadata),
        ] {
            let valid = Recipe::new()
                .variant(crop)
                .widths([64])
                .formats([Format::WebP]);
            valid.validate().expect("valid crop should pass validation");
        }
    }

    #[test]
    fn quality_for_unmatched_width_is_refused() {
        // CSS 480 @ 2x expands to 960 px; keying on 480 matches no target.
        let css_unmatched = Recipe::new()
            .variant(Crop::full())
            .layout(Layout::css(480).densities([2]))
            .formats([Format::WebP])
            .quality_for(480, Quality::Lossless);
        assert_invalid(&css_unmatched, "480");

        // Matching the expanded pixel width (960) succeeds, regardless of builder order.
        let css_matched = Recipe::new()
            .variant(Crop::full())
            .quality_for(960, Quality::Lossless)
            .layout(Layout::css(480).densities([2]))
            .formats([Format::WebP]);
        css_matched
            .validate()
            .expect("expanded pixel width 960 should match");

        // Explicit widths: unmatched key is refused, matched key passes.
        let widths_unmatched = Recipe::new()
            .variant(Crop::full())
            .widths([320, 640])
            .formats([Format::WebP])
            .quality_for(960, Quality::Low);
        assert_invalid(&widths_unmatched, "960");

        let zero_key = Recipe::new()
            .variant(Crop::full())
            .widths([320])
            .formats([Format::WebP])
            .quality_for(0, Quality::Low);
        assert_invalid(&zero_key, "0");

        // Scoped per variant: variant 0 only has width 320 even though variant 1 has 640.
        let cross_variant = Recipe::new()
            .variant(Crop::full())
            .widths([320])
            .formats([Format::WebP])
            .quality_for(640, Quality::Low)
            .variant(Crop::aspect(4, 3))
            .widths([640])
            .formats([Format::WebP]);
        assert_invalid(&cross_variant, "640");
    }

    #[test]
    fn densities_on_widths_layout_is_refused() {
        for densities in [vec![1, 2], vec![1], vec![]] {
            let recipe = Recipe::new()
                .variant(Crop::full())
                .layout(Layout::widths([320]).densities(densities))
                .formats([Format::WebP]);
            assert_invalid(&recipe, "Layout::css");
        }

        // Chaining densities twice on a Widths layout still fails validation.
        let chained = Recipe::new()
            .variant(Crop::full())
            .layout(Layout::widths([320]).densities([2]).densities([1]))
            .formats([Format::WebP]);
        assert_invalid(&chained, "Layout::css");

        // Plain Layout::widths without densities still passes.
        let valid = Recipe::new()
            .variant(Crop::full())
            .layout(Layout::widths([320, 640]))
            .formats([Format::WebP]);
        valid.validate().expect("plain widths layout should pass");
    }

    #[test]
    fn css_density_outside_one_to_four_is_refused() {
        for bad in [0_u8, 5, 8, 255] {
            let recipe = Recipe::new()
                .variant(Crop::full())
                .layout(Layout::css(480).densities([bad]))
                .formats([Format::WebP]);
            assert_invalid(&recipe, "1..=4");
        }

        let mixed = Recipe::new()
            .variant(Crop::full())
            .layout(Layout::Css {
                width: 480,
                densities: vec![1, 2, 5],
            })
            .formats([Format::WebP]);
        assert_invalid(&mixed, "1..=4");

        // Full documented range 1..=4 is accepted.
        let valid = Recipe::new()
            .variant(Crop::full())
            .layout(Layout::css(480).densities([1, 2, 3, 4]))
            .formats([Format::WebP]);
        valid.validate().expect("densities 1..=4 should pass");
    }

    #[test]
    fn unused_encoder_overrides_are_refused() {
        let unused_avif = Recipe::new()
            .variant(Crop::full())
            .widths([320])
            .formats([Format::WebP])
            .with_avif_options(AvifOptions::default());
        assert_invalid(&unused_avif, "AVIF");

        let unused_webp = Recipe::new()
            .variant(Crop::full())
            .widths([320])
            .formats([Format::Avif])
            .with_webp_options(WebpOptions::default());
        assert_invalid(&unused_webp, "WebP");

        let unused_jxl = Recipe::new()
            .variant(Crop::full())
            .widths([320])
            .formats([Format::WebP])
            .with_jpeg_xl_options(JpegXlOptions::default());
        assert_invalid(&unused_jxl, "JPEG XL");

        let via_struct = Recipe::new()
            .variant(Crop::full())
            .widths([320])
            .formats([Format::JpegXl])
            .with_encoder_overrides(EncoderOverrides::default().with_avif(AvifOptions::default()));
        assert_invalid(&via_struct, "AVIF");

        // Multi-variant: overrides used by at least one variant are accepted.
        let multi_used = Recipe::new()
            .variant(Crop::full())
            .widths([320])
            .formats([Format::WebP])
            .variant(Crop::aspect(16, 9))
            .widths([640])
            .formats([Format::Avif])
            .with_webp_options(WebpOptions::default())
            .with_avif_options(AvifOptions::default());
        multi_used
            .validate()
            .expect("overrides matching emitted formats should pass");

        // Adding an unused third override to the multi-variant recipe fails.
        let multi_extra = multi_used.with_jpeg_xl_options(JpegXlOptions::default());
        assert_invalid(&multi_extra, "JPEG XL");

        // Empty EncoderOverrides passes.
        let empty = Recipe::new()
            .variant(Crop::full())
            .widths([320])
            .formats([Format::WebP])
            .with_encoder_overrides(EncoderOverrides::default());
        empty
            .validate()
            .expect("empty encoder overrides should pass");
    }

    #[test]
    fn resolve_variant_crop_preserves_integer_boundaries_for_explicit_and_metadata_focus() {
        use crate::orientation::Orientation;

        // 1. Explicit Focus::Region { x: 0.45, width: 0.1 } on 24×16 (center = 0.5)
        //    must stay at x = 4 (matching pre-ADR-0055 behavior).
        let (rect, resolved) = resolve_variant_crop(
            Crop::aspect(1, 1).focus(Focus::Region {
                x: 0.45,
                y: 0.0,
                width: 0.1,
                height: 1.0,
            }),
            Size::new(24, 16).unwrap(),
            None,
        )
        .unwrap();
        assert_eq!(resolved, ResolvedFocus::ExplicitRegion);
        assert_eq!(rect, Rect::new(4, 0, 16, 16).unwrap());

        // 2. Explicit Focus::Point keeps strict `.floor()` with zero tolerance,
        //    even for `f32` values landing within `64 * f64::EPSILON * total`
        //    below an integer boundary (e.g. `8851×16` with `0x3ab1_b465`).
        let (sub_rect, _) = resolve_variant_crop(
            Crop::aspect(1, 1).focus(Focus::Point {
                x: 0.5_f32.next_down(),
                y: 0.5,
            }),
            Size::new(24, 16).unwrap(),
            None,
        )
        .unwrap();
        assert_eq!(sub_rect, Rect::new(3, 0, 16, 16).unwrap());

        let (strict_point_rect, strict_point_resolved) = resolve_variant_crop(
            Crop::aspect(1, 1).focus(Focus::Point {
                x: f32::from_bits(0x3ab1_b465),
                y: 0.5,
            }),
            Size::new(8851, 16).unwrap(),
            None,
        )
        .unwrap();
        assert_eq!(strict_point_resolved, ResolvedFocus::ExplicitPoint);
        assert_eq!(strict_point_rect, Rect::new(3, 0, 16, 16).unwrap());

        // 3. IPTC relative region x=0.37, w=0.4 on 100×40 (center = 0.57, mirrored
        //    under flop to 0.43 -> 43 - 20 = 23) must not floor to 22 from f64 ULP drift.
        let iptc_xmp = r#"<x:xmpmeta><rdf:RDF><rdf:Description>
          <Iptc4xmpExt:RegionBoundary Iptc4xmpExt:rbShape="rectangle" Iptc4xmpExt:rbUnit="relative"
            Iptc4xmpExt:rbX="0.37" Iptc4xmpExt:rbY="0.0" Iptc4xmpExt:rbW="0.4" Iptc4xmpExt:rbH="1.0"/>
        </rdf:Description></rdf:RDF></x:xmpmeta>"#;
        let mf_id = xmp_focus::parse_xmp_focus(
            iptc_xmp,
            Size::new(100, 40).unwrap(),
            Orientation::IDENTITY,
            Orientation::IDENTITY,
        );
        let (rect_id, _) = resolve_variant_crop(
            Crop::aspect(1, 1).focus(Focus::Metadata),
            Size::new(100, 40).unwrap(),
            mf_id,
        )
        .unwrap();
        assert_eq!(rect_id, Rect::new(37, 0, 40, 40).unwrap());

        let mf_flop = xmp_focus::parse_xmp_focus(
            iptc_xmp,
            Size::new(100, 40).unwrap(),
            Orientation::IDENTITY,
            Orientation::FLOP_HORIZONTAL,
        );
        let (rect_flop, resolved_flop) = resolve_variant_crop(
            Crop::aspect(1, 1).focus(Focus::Metadata),
            Size::new(100, 40).unwrap(),
            mf_flop,
        )
        .unwrap();
        assert_eq!(resolved_flop, ResolvedFocus::MetadataIptc);
        assert_eq!(rect_flop, Rect::new(23, 0, 40, 40).unwrap());
    }
}
