//! Opt-in image compositing (watermarks, logos, and overlays) in linear light
//! (ADR-0057).
//!
//! Applies declared [`CompositeLayer`]s in order after crop, resize, and
//! optional post-downscale sharpening, and immediately before output
//! quantization. Blending runs row-by-row over the base pipeline's linear-light
//! working rows using Porter-Duff `source-over` (`ADR-0014`, `ADR-0021`),
//! skipping non-overlapping rows and columns at zero per-pixel cost. Every
//! decoded overlay buffer and decode scratch allocation is charged to the
//! engine's [`MemoryBudget`].

use std::fs::File;
use std::io::Read;
use std::path::PathBuf;
use std::sync::Arc;

use ferrisma_kernels::Kernels;

use crate::cancellation::ProcessingControl;
use crate::color::ColorEncoding;
use crate::decoder::{ChannelLayout, DecodedRow};
use crate::discarded::DiscardedSet;
use crate::error::Error;
use crate::fast_execute::{Primaries, linearize_row};
use crate::geometry::{Rect, Size};
use crate::memory::{ManagedBuffer, MemoryBudget};
use crate::pipeline::{
    AvifDecoder, HdrPolicy, ImageFormat, InputProfilePolicy, MetadataPolicy, PreparedSource,
    ProcessingError, ProcessingErrorKind, RefusalReason, SourceStackOptions, WorkingPrecision,
    open_source, prepare_source_stack,
};
use crate::working_color::{
    decode_straight_to_premultiplied_linear_srgb, decode_to_linear_srgb, p3_to_srgb_matrix,
};

/// Anchor point on the target output canvas used to position a
/// [`CompositeLayer`] before applying its signed `(offset_x, offset_y)` shift
/// (ADR-0057).
///
/// For a canvas of size `(W, H)` and an upright overlay of size `(w, h)`, the
/// anchor origin `(ax, ay)` in signed `i64` coordinates is:
/// - Left column: `ax = 0`
/// - Center column: `ax = (W - w).div_euclid(2)` (`floor((W - w) / 2)`)
/// - Right column: `ax = W - w`
/// - Top row: `ay = 0`
/// - Middle row: `ay = (H - h).div_euclid(2)` (`floor((H - h) / 2)`)
/// - Bottom row: `ay = H - h`
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum CompositeGravity {
    /// Align overlay top-left corner with canvas `(0, 0)` (default).
    #[default]
    TopLeft,
    /// Horizontally centered along the top edge.
    Top,
    /// Align overlay top-right corner with canvas top-right.
    TopRight,
    /// Vertically centered along the left edge.
    Left,
    /// Centered on both axes.
    Center,
    /// Vertically centered along the right edge.
    Right,
    /// Align overlay bottom-left corner with canvas bottom-left.
    BottomLeft,
    /// Horizontally centered along the bottom edge.
    Bottom,
    /// Align overlay bottom-right corner with canvas bottom-right.
    BottomRight,
}

impl CompositeGravity {
    /// Compute the signed top-left anchor `(ax, ay)` on a canvas of size
    /// `(canvas_w, canvas_h)` for an overlay of size `(overlay_w, overlay_h)`.
    #[must_use]
    pub(crate) fn anchor(self, canvas: Size, overlay: Size) -> (i64, i64) {
        let cw = i64::from(canvas.width);
        let ch = i64::from(canvas.height);
        let ow = i64::from(overlay.width);
        let oh = i64::from(overlay.height);
        let ax = match self {
            Self::TopLeft | Self::Left | Self::BottomLeft => 0,
            Self::Top | Self::Center | Self::Bottom => (cw - ow).div_euclid(2),
            Self::TopRight | Self::Right | Self::BottomRight => cw - ow,
        };
        let ay = match self {
            Self::TopLeft | Self::Top | Self::TopRight => 0,
            Self::Left | Self::Center | Self::Right => (ch - oh).div_euclid(2),
            Self::BottomLeft | Self::Bottom | Self::BottomRight => ch - oh,
        };
        (ax, ay)
    }

    /// Lowercase hyphenated canonical name for CLI and recipe hashing.
    #[must_use]
    pub(crate) const fn as_str(self) -> &'static str {
        match self {
            Self::TopLeft => "top-left",
            Self::Top => "top",
            Self::TopRight => "top-right",
            Self::Left => "left",
            Self::Center => "center",
            Self::Right => "right",
            Self::BottomLeft => "bottom-left",
            Self::Bottom => "bottom",
            Self::BottomRight => "bottom-right",
        }
    }
}

/// Blending operator applied when compositing an overlay onto the base image
/// (ADR-0057).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum CompositeBlendMode {
    /// Linear-light Porter-Duff `source-over` (default).
    #[default]
    SourceOver,
}

impl CompositeBlendMode {
    /// Lowercase hyphenated canonical name for recipe hashing.
    #[must_use]
    pub(crate) const fn as_str(self) -> &'static str {
        match self {
            Self::SourceOver => "source-over",
        }
    }
}

/// Owned compressed overlay image source for a [`CompositeLayer`] (ADR-0057).
///
/// Uses [`Arc<[u8]>`] for in-memory bytes so cloning [`TransformOptions`](crate::pipeline::TransformOptions)
/// and [`Recipe`](crate::recipe::Recipe) is `O(1)` and `'static`.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub enum CompositeSource {
    /// Owned compressed image bytes with an explicit [`ImageFormat`].
    Bytes {
        /// Compressed overlay image bytes.
        data: Arc<[u8]>,
        /// Container format of `data`.
        format: ImageFormat,
    },
    /// Path to a compressed overlay image on disk. Format is inferred from the
    /// file extension unless overridden via [`Self::path_with_format`].
    Path {
        /// Path to the overlay file.
        path: PathBuf,
        /// Optional explicit format overriding extension detection.
        format: Option<ImageFormat>,
    },
}

impl PartialEq for CompositeSource {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (
                Self::Bytes {
                    data: a_data,
                    format: a_fmt,
                },
                Self::Bytes {
                    data: b_data,
                    format: b_fmt,
                },
            ) => a_fmt == b_fmt && a_data == b_data,
            (
                Self::Path {
                    path: a_path,
                    format: a_fmt,
                },
                Self::Path {
                    path: b_path,
                    format: b_fmt,
                },
            ) => a_fmt == b_fmt && a_path.as_os_str() == b_path.as_os_str(),
            _ => false,
        }
    }
}

impl Eq for CompositeSource {}

impl std::hash::Hash for CompositeSource {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        std::mem::discriminant(self).hash(state);
        match self {
            Self::Bytes { data, format } => {
                std::mem::discriminant(format).hash(state);
                data.hash(state);
            }
            Self::Path { path, format } => {
                format.as_ref().map(std::mem::discriminant).hash(state);
                path.as_os_str().hash(state);
            }
        }
    }
}

impl CompositeSource {
    /// Construct an in-memory overlay source from bytes (`Vec<u8>`, `&[u8]`,
    /// `Arc<[u8]>`, or `Box<[u8]>`) and its [`ImageFormat`].
    #[must_use]
    pub fn bytes(data: impl Into<Arc<[u8]>>, format: ImageFormat) -> Self {
        Self::Bytes {
            data: data.into(),
            format,
        }
    }

    /// Construct a file-backed overlay source, inferring its [`ImageFormat`]
    /// from the file extension (`.jpg`, `.jpeg`, `.webp`, `.png`, `.jxl`, `.avif`).
    #[must_use]
    pub fn path(path: impl Into<PathBuf>) -> Self {
        Self::Path {
            path: path.into(),
            format: None,
        }
    }

    /// Construct a file-backed overlay source with an explicit [`ImageFormat`].
    #[must_use]
    pub fn path_with_format(path: impl Into<PathBuf>, format: ImageFormat) -> Self {
        Self::Path {
            path: path.into(),
            format: Some(format),
        }
    }

    /// Resolve the overlay's [`ImageFormat`] without opening the file.
    pub(crate) fn resolved_format(&self) -> Result<ImageFormat, ProcessingError> {
        match self {
            Self::Bytes { format, .. }
            | Self::Path {
                format: Some(format),
                ..
            } => Ok(*format),
            Self::Path { path, format: None } => crate::recipe::infer_input_format(path),
        }
    }
}

/// One opt-in overlay layer composited onto the processed base image right
/// before output quantization (ADR-0057).
///
/// Constructed with [`CompositeLayer::new`] and configured via `with_*`
/// methods; read through its getters (ADR-0040 style).
///
/// ```
/// use ferrisma::pipeline::{
///     CompositeBlendMode, CompositeGravity, CompositeLayer, CompositeSource, ImageFormat,
/// };
///
/// let layer = CompositeLayer::new(CompositeSource::bytes(vec![0_u8; 4], ImageFormat::Png))
///     .with_gravity(CompositeGravity::BottomRight)
///     .with_offset(-16, -16)
///     .with_opacity(0.75)
///     .with_blend_mode(CompositeBlendMode::SourceOver);
/// assert_eq!(layer.gravity(), CompositeGravity::BottomRight);
/// assert_eq!(layer.offset(), (-16, -16));
/// assert_eq!(layer.opacity(), 0.75);
/// assert_eq!(layer.blend_mode(), CompositeBlendMode::SourceOver);
/// ```
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct CompositeLayer {
    source: CompositeSource,
    gravity: CompositeGravity,
    offset_x: i32,
    offset_y: i32,
    opacity: f32,
    blend_mode: CompositeBlendMode,
}

impl CompositeLayer {
    /// Minimum admitted layer opacity (`0.0`: validated and decoded, no-op blend).
    pub const MIN_OPACITY: f32 = 0.0;
    /// Maximum admitted layer opacity (`1.0`: full overlay alpha, default).
    pub const MAX_OPACITY: f32 = 1.0;

    /// Create a new composite layer from `source` at [`CompositeGravity::TopLeft`],
    /// offset `(0, 0)`, opacity `1.0`, and [`CompositeBlendMode::SourceOver`].
    #[must_use]
    pub fn new(source: CompositeSource) -> Self {
        Self {
            source,
            gravity: CompositeGravity::TopLeft,
            offset_x: 0,
            offset_y: 0,
            opacity: Self::MAX_OPACITY,
            blend_mode: CompositeBlendMode::SourceOver,
        }
    }

    /// Overlay image source.
    #[must_use]
    pub fn source(&self) -> &CompositeSource {
        &self.source
    }

    /// The same layer with another [`Self::source`].
    #[must_use]
    pub fn with_source(mut self, source: CompositeSource) -> Self {
        self.source = source;
        self
    }

    /// Anchor point on the target canvas; default [`CompositeGravity::TopLeft`].
    #[must_use]
    pub fn gravity(&self) -> CompositeGravity {
        self.gravity
    }

    /// The same layer with another [`Self::gravity`].
    #[must_use]
    pub fn with_gravity(mut self, gravity: CompositeGravity) -> Self {
        self.gravity = gravity;
        self
    }

    /// Signed `(offset_x, offset_y)` pixel shift applied relative to
    /// [`Self::gravity`]; default `(0, 0)`.
    #[must_use]
    pub fn offset(&self) -> (i32, i32) {
        (self.offset_x, self.offset_y)
    }

    /// Signed horizontal pixel offset relative to [`Self::gravity`].
    #[must_use]
    pub fn offset_x(&self) -> i32 {
        self.offset_x
    }

    /// Signed vertical pixel offset relative to [`Self::gravity`].
    #[must_use]
    pub fn offset_y(&self) -> i32 {
        self.offset_y
    }

    /// The same layer with signed `(x, y)` pixel offset relative to
    /// [`Self::gravity`]. Positive `x` shifts right, positive `y` shifts down;
    /// negative offsets shift left/up and clip cleanly at canvas boundaries.
    #[must_use]
    pub fn with_offset(mut self, x: i32, y: i32) -> Self {
        self.offset_x = x;
        self.offset_y = y;
        self
    }

    /// Layer opacity multiplier in `[0.0, 1.0]`; default `1.0`.
    #[must_use]
    pub fn opacity(&self) -> f32 {
        self.opacity
    }

    /// The same layer with another [`Self::opacity`] in `[0.0, 1.0]`.
    /// Non-finite or out-of-range values fail closed with
    /// [`ProcessingErrorKind::InvalidOptions`] before decoding.
    #[must_use]
    pub fn with_opacity(mut self, opacity: f32) -> Self {
        self.opacity = opacity;
        self
    }

    /// Blending mode; default [`CompositeBlendMode::SourceOver`].
    #[must_use]
    pub fn blend_mode(&self) -> CompositeBlendMode {
        self.blend_mode
    }

    /// The same layer with another [`Self::blend_mode`].
    #[must_use]
    pub fn with_blend_mode(mut self, blend_mode: CompositeBlendMode) -> Self {
        self.blend_mode = blend_mode;
        self
    }

    /// Validate layer parameters before opening or decoding any input.
    pub(crate) fn validate(&self) -> Result<(), ProcessingError> {
        if !self.opacity.is_finite()
            || !(Self::MIN_OPACITY..=Self::MAX_OPACITY).contains(&self.opacity)
        {
            return Err(ProcessingError::new(
                ProcessingErrorKind::InvalidOptions,
                format!(
                    "composite opacity must be a finite value in {}..={}",
                    Self::MIN_OPACITY,
                    Self::MAX_OPACITY
                ),
            ));
        }
        Ok(())
    }
}

/// Validate every layer in a slice before opening or decoding any input.
pub(crate) fn validate_layers(layers: &[CompositeLayer]) -> Result<(), ProcessingError> {
    for layer in layers {
        layer.validate()?;
    }
    Ok(())
}

/// Options governing overlay decoding, inherited from the parent pipeline or
/// recipe so every overlay honors the exact same color, HDR, limit, budget,
/// and cancellation contract as a primary input (ADR-0042, ADR-0043, ADR-0057).
#[derive(Clone, Copy)]
pub(crate) struct OverlayDecodeContext<'a> {
    pub(crate) max_input_bytes: usize,
    pub(crate) max_input_pixels: u64,
    pub(crate) profile_policy: InputProfilePolicy,
    pub(crate) hdr_policy: HdrPolicy,
    pub(crate) avif_decoder: AvifDecoder,
    pub(crate) kernels: &'a Kernels,
    pub(crate) budget: &'a MemoryBudget,
    pub(crate) control: ProcessingControl<'a>,
    #[cfg(feature = "icc")]
    pub(crate) icc_cache: Option<&'a crate::cms::IccTableCache>,
}

/// Decoded upright overlay stored in premultiplied linear-light sRGB RGBA
/// (`[r*a, g*a, b*a, a]` with `a == 1.0` for opaque overlays), backed by
/// [`MemoryBudget`]-charged storage.
pub(crate) struct DecodedOverlayF32 {
    pub(crate) size: Size,
    /// Interleaved premultiplied linear sRGB RGBA (`size.width * size.height * 4`).
    pixels: ManagedBuffer<f32>,
}

impl DecodedOverlayF32 {
    #[must_use]
    pub(crate) fn buffer_bytes(&self) -> usize {
        std::mem::size_of_val(self.pixels.as_slice())
    }
}

/// Double-precision counterpart of [`DecodedOverlayF32`] for
/// [`WorkingPrecision::F64Reference`].
pub(crate) struct DecodedOverlayF64 {
    pub(crate) size: Size,
    /// Interleaved premultiplied linear sRGB RGBA (`size.width * size.height * 4`).
    pixels: ManagedBuffer<f64>,
}

impl DecodedOverlayF64 {
    #[must_use]
    pub(crate) fn buffer_bytes(&self) -> usize {
        std::mem::size_of_val(self.pixels.as_slice())
    }
}

/// Cached decoded overlay holding `f32` and/or `f64` linear pixels depending
/// on which working precisions the targets referencing this source require.
pub(crate) struct DecodedOverlayEntry {
    pub(crate) source: CompositeSource,
    pub(crate) f32_overlay: Option<Arc<DecodedOverlayF32>>,
    pub(crate) f64_overlay: Option<Arc<DecodedOverlayF64>>,
    pub(crate) input_depth: u8,
    pub(crate) discarded: DiscardedSet,
}

/// Deduplicated pool of decoded overlays shared across all targets of a single
/// `transcode` or `Engine::run` execution. Dropping the pool releases all
/// budgeted overlay buffers back to [`MemoryBudget`].
pub(crate) struct DecodedOverlayCache {
    entries: Vec<DecodedOverlayEntry>,
}

impl DecodedOverlayCache {
    /// Decode every distinct overlay referenced by `source_precisions` once
    /// under `ctx`, allocating ONLY the `f32` and/or `f64` premultiplied
    /// linear buffer(s) required by targets that use that specific source.
    pub(crate) fn decode_unique_with_precisions<'a>(
        source_precisions: impl IntoIterator<Item = (&'a CompositeSource, bool, bool)>,
        ctx: OverlayDecodeContext<'_>,
    ) -> Result<Self, ProcessingError> {
        let mut unique: Vec<(&'a CompositeSource, bool, bool)> = Vec::new();
        for (source, need_f32, need_f64) in source_precisions {
            if !need_f32 && !need_f64 {
                continue;
            }
            if let Some((_, f32_flag, f64_flag)) = unique
                .iter_mut()
                .find(|(existing, _, _)| *existing == source)
            {
                *f32_flag |= need_f32;
                *f64_flag |= need_f64;
            } else {
                unique.push((source, need_f32, need_f64));
            }
        }
        let mut entries = Vec::with_capacity(unique.len());
        for (source, need_f32, need_f64) in unique {
            ctx.control.check()?;
            let entry = decode_overlay_entry(source, need_f32, need_f64, ctx)?;
            entries.push(entry);
        }
        Ok(Self { entries })
    }

    /// Number of distinct overlay decode requests performed to populate this
    /// cache.
    #[must_use]
    pub(crate) fn overlay_decoder_requests(&self) -> u32 {
        u32::try_from(self.entries.len()).unwrap_or(u32::MAX)
    }

    /// Total engine-managed linear pixel buffer bytes currently held in this
    /// cache across all decoded overlays and precisions.
    #[must_use]
    pub(crate) fn total_buffer_bytes(&self) -> usize {
        self.entries
            .iter()
            .map(|entry| {
                entry
                    .f32_overlay
                    .as_ref()
                    .map_or(0, |o| o.buffer_bytes())
                    .saturating_add(entry.f64_overlay.as_ref().map_or(0, |o| o.buffer_bytes()))
            })
            .fold(0_usize, usize::saturating_add)
    }

    /// Per-target overlay decode count (distinct sources in `layers`) and
    /// linear pixel buffer bytes for `precision`.
    pub(crate) fn target_overlay_stats(
        &self,
        layers: &[CompositeLayer],
        precision: WorkingPrecision,
    ) -> Result<(u32, usize), ProcessingError> {
        let mut seen: Vec<&CompositeSource> = Vec::with_capacity(layers.len());
        let mut bytes = 0_usize;
        for layer in layers {
            let src = layer.source();
            if seen.contains(&src) {
                continue;
            }
            seen.push(src);
            let entry = self.find(src).ok_or_else(|| {
                ProcessingError::new(
                    ProcessingErrorKind::Internal,
                    "composite overlay missing from decoded cache",
                )
            })?;
            let layer_bytes = match precision {
                WorkingPrecision::F32 => entry.f32_overlay.as_ref().map_or(0, |o| o.buffer_bytes()),
                WorkingPrecision::F64Reference => {
                    entry.f64_overlay.as_ref().map_or(0, |o| o.buffer_bytes())
                }
            };
            bytes = bytes.saturating_add(layer_bytes);
        }
        Ok((u32::try_from(seen.len()).unwrap_or(u32::MAX), bytes))
    }

    fn find(&self, source: &CompositeSource) -> Option<&DecodedOverlayEntry> {
        self.entries.iter().find(|e| &e.source == source)
    }

    /// Build a clipped [`CompositePlanF32`] for `canvas` from `layers`.
    pub(crate) fn plan_f32(
        &self,
        canvas: Size,
        layers: &[CompositeLayer],
    ) -> Result<Option<Arc<CompositePlanF32>>, ProcessingError> {
        if layers.is_empty() {
            return Ok(None);
        }
        let mut placed = Vec::with_capacity(layers.len());
        for layer in layers {
            let entry = self.find(layer.source()).ok_or_else(|| {
                ProcessingError::new(
                    ProcessingErrorKind::Internal,
                    "composite overlay missing from decoded cache",
                )
            })?;
            let overlay = entry.f32_overlay.as_ref().ok_or_else(|| {
                ProcessingError::new(
                    ProcessingErrorKind::Internal,
                    "f32 composite overlay not populated",
                )
            })?;
            let opacity = normalize_opacity(layer.opacity());
            if opacity == 0.0 {
                continue;
            }
            if let Some(clip) = compute_clip(
                canvas,
                overlay.size,
                layer.gravity(),
                layer.offset_x(),
                layer.offset_y(),
            ) {
                placed.push(PlacedLayerF32 {
                    overlay: Arc::clone(overlay),
                    clip,
                    opacity,
                    blend_mode: layer.blend_mode(),
                });
            }
        }
        Ok(Some(Arc::new(CompositePlanF32 { layers: placed })))
    }

    /// Build a clipped [`CompositePlanF64`] for `canvas` from `layers`.
    pub(crate) fn plan_f64(
        &self,
        canvas: Size,
        layers: &[CompositeLayer],
    ) -> Result<Option<CompositePlanF64>, ProcessingError> {
        if layers.is_empty() {
            return Ok(None);
        }
        let mut placed = Vec::with_capacity(layers.len());
        for layer in layers {
            let entry = self.find(layer.source()).ok_or_else(|| {
                ProcessingError::new(
                    ProcessingErrorKind::Internal,
                    "composite overlay missing from decoded cache",
                )
            })?;
            let overlay = entry.f64_overlay.as_ref().ok_or_else(|| {
                ProcessingError::new(
                    ProcessingErrorKind::Internal,
                    "f64 composite overlay not populated",
                )
            })?;
            let opacity = normalize_opacity(layer.opacity());
            if opacity == 0.0 {
                continue;
            }
            if let Some(clip) = compute_clip(
                canvas,
                overlay.size,
                layer.gravity(),
                layer.offset_x(),
                layer.offset_y(),
            ) {
                placed.push(PlacedLayerF64 {
                    overlay: Arc::clone(overlay),
                    clip,
                    opacity: f64::from(opacity),
                    blend_mode: layer.blend_mode(),
                });
            }
        }
        Ok(Some(CompositePlanF64 { layers: placed }))
    }

    /// Collect merged [`DiscardedSet`] and maximum overlay input depth across
    /// `layers` (even for layers that are clipped out of bounds or at opacity 0).
    pub(crate) fn metadata_for_layers(
        &self,
        layers: &[CompositeLayer],
    ) -> Result<(DiscardedSet, u8), ProcessingError> {
        let mut discarded = DiscardedSet::default();
        let mut max_input_depth = 0_u8;
        for layer in layers {
            let entry = self.find(layer.source()).ok_or_else(|| {
                ProcessingError::new(
                    ProcessingErrorKind::Internal,
                    "composite overlay missing from decoded cache",
                )
            })?;
            discarded = union_discarded(discarded, entry.discarded);
            max_input_depth = max_input_depth.max(entry.input_depth);
        }
        Ok((discarded, max_input_depth))
    }
}

#[inline]
fn normalize_opacity(opacity: f32) -> f32 {
    if opacity == 0.0 { 0.0 } else { opacity }
}

pub(crate) fn union_discarded(mut a: DiscardedSet, b: DiscardedSet) -> DiscardedSet {
    for item in b.iter() {
        a.insert(item);
    }
    a
}

/// Precomputed clipped intersection between an overlay and the output canvas.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ClippedPlacement {
    /// First overlapping destination row (inclusive, `0 <= dst_y0 < dst_y1 <= canvas.height`).
    pub(crate) dst_y0: u32,
    /// One past last overlapping destination row (exclusive).
    pub(crate) dst_y1: u32,
    /// First overlapping destination column (inclusive, `0 <= dst_x0 < dst_x1 <= canvas.width`).
    pub(crate) dst_x0: usize,
    /// One past last overlapping destination column (exclusive).
    pub(crate) dst_x1: usize,
    /// Overlay source row corresponding to `dst_y0`.
    pub(crate) src_y0: usize,
    /// Overlay source column corresponding to `dst_x0`.
    pub(crate) src_x0: usize,
}

/// Compute the clipped overlap between `overlay` placed at `(gravity, offset_x, offset_y)`
/// and `canvas`, returning `None` when the overlay lies completely outside the canvas.
#[must_use]
pub(crate) fn compute_clip(
    canvas: Size,
    overlay: Size,
    gravity: CompositeGravity,
    offset_x: i32,
    offset_y: i32,
) -> Option<ClippedPlacement> {
    let (ax, ay) = gravity.anchor(canvas, overlay);
    let origin_x = ax.checked_add(i64::from(offset_x))?;
    let origin_y = ay.checked_add(i64::from(offset_y))?;

    let cw = i64::from(canvas.width);
    let ch = i64::from(canvas.height);
    let ow = i64::from(overlay.width);
    let oh = i64::from(overlay.height);

    let end_x = origin_x.saturating_add(ow);
    let end_y = origin_y.saturating_add(oh);

    let col_start = origin_x.clamp(0, cw);
    let col_end = end_x.clamp(0, cw);
    let row_start = origin_y.clamp(0, ch);
    let row_end = end_y.clamp(0, ch);

    if col_start >= col_end || row_start >= row_end {
        return None;
    }

    let src_col_start = usize::try_from(col_start - origin_x).ok()?;
    let src_row_start = usize::try_from(row_start - origin_y).ok()?;
    Some(ClippedPlacement {
        dst_y0: u32::try_from(row_start).ok()?,
        dst_y1: u32::try_from(row_end).ok()?,
        dst_x0: usize::try_from(col_start).ok()?,
        dst_x1: usize::try_from(col_end).ok()?,
        src_x0: src_col_start,
        src_y0: src_row_start,
    })
}

struct PlacedLayerF32 {
    overlay: Arc<DecodedOverlayF32>,
    clip: ClippedPlacement,
    opacity: f32,
    blend_mode: CompositeBlendMode,
}

/// Immutable, thread-safe (`Send + Sync`) compositing plan for the `f32`
/// sequential and parallel executors.
pub(crate) struct CompositePlanF32 {
    layers: Vec<PlacedLayerF32>,
}

impl CompositePlanF32 {
    /// True when at least one active clipped layer overlaps output row `y`.
    #[inline]
    pub(crate) fn row_has_overlap(&self, y: u32) -> bool {
        self.layers
            .iter()
            .any(|layer| y >= layer.clip.dst_y0 && y < layer.clip.dst_y1)
    }

    /// Composite all overlapping layers onto premultiplied linear-light `f32`
    /// RGBA row `row` (4 floats per pixel) at output row `y`.
    ///
    /// When `C == 3`, the base is opaque (`a_d == 1.0`, lane 3 ignored by
    /// downstream opaque quantization); when `C == 4`, `row` carries
    /// premultiplied linear RGBA `[r*a, g*a, b*a, a]` and output remains
    /// premultiplied linear RGBA ready for final quantization.
    pub(crate) fn blend_row<const C: usize>(&self, y: u32, row: &mut [f32]) -> Result<(), Error> {
        let dst_pixels = row.as_chunks_mut::<4>().0;
        for layer in &self.layers {
            let clip = layer.clip;
            if y < clip.dst_y0 || y >= clip.dst_y1 {
                continue;
            }
            let src_y = clip.src_y0
                + usize::try_from(y - clip.dst_y0).map_err(|_| Error::GeometryOverflow)?;
            let overlay_w =
                usize::try_from(layer.overlay.size.width).map_err(|_| Error::GeometryOverflow)?;
            let src_row_start = src_y
                .checked_mul(overlay_w)
                .and_then(|p| p.checked_mul(4))
                .ok_or(Error::GeometryOverflow)?;
            let span = clip.dst_x1 - clip.dst_x0;
            let src_slice_start = src_row_start + clip.src_x0 * 4;
            let src_slice =
                &layer.overlay.pixels.as_slice()[src_slice_start..src_slice_start + span * 4];
            let src_pixels = src_slice.as_chunks::<4>().0;
            let dst_span = &mut dst_pixels[clip.dst_x0..clip.dst_x1];
            let opacity = layer.opacity;
            match layer.blend_mode {
                CompositeBlendMode::SourceOver => {
                    if C == 3 {
                        blend_source_over_opaque_f32(dst_span, src_pixels, opacity)?;
                    } else {
                        blend_source_over_alpha_f32(dst_span, src_pixels, opacity)?;
                    }
                }
            }
        }
        Ok(())
    }
}

fn blend_source_over_opaque_f32(
    dst_pixels: &mut [[f32; 4]],
    src_pixels: &[[f32; 4]],
    opacity: f32,
) -> Result<(), Error> {
    for (dst, src) in dst_pixels.iter_mut().zip(src_pixels.iter()) {
        let a_s = src[3] * opacity;
        if a_s <= 0.0 {
            continue;
        }
        if !dst[0].is_finite() || !dst[1].is_finite() || !dst[2].is_finite() {
            return Err(Error::NonFinitePixelSample);
        }
        let r_s = src[0] * opacity;
        let g_s = src[1] * opacity;
        let b_s = src[2] * opacity;
        if a_s >= 1.0 {
            dst[0] = r_s;
            dst[1] = g_s;
            dst[2] = b_s;
        } else {
            let inv = 1.0 - a_s;
            dst[0] = dst[0].mul_add(inv, r_s);
            dst[1] = dst[1].mul_add(inv, g_s);
            dst[2] = dst[2].mul_add(inv, b_s);
        }
    }
    Ok(())
}

fn blend_source_over_alpha_f32(
    dst_pixels: &mut [[f32; 4]],
    src_pixels: &[[f32; 4]],
    opacity: f32,
) -> Result<(), Error> {
    for (dst, src) in dst_pixels.iter_mut().zip(src_pixels.iter()) {
        let a_s = src[3] * opacity;
        if a_s <= 0.0 {
            continue;
        }
        if !dst[0].is_finite() || !dst[1].is_finite() || !dst[2].is_finite() || !dst[3].is_finite()
        {
            return Err(Error::NonFinitePixelSample);
        }
        let r_s = src[0] * opacity;
        let g_s = src[1] * opacity;
        let b_s = src[2] * opacity;
        let a_d = dst[3].clamp(0.0, 1.0);
        if a_s >= 1.0 {
            *dst = [r_s, g_s, b_s, a_s];
        } else {
            let inv = 1.0 - a_s;
            dst[0] = dst[0].mul_add(inv, r_s);
            dst[1] = dst[1].mul_add(inv, g_s);
            dst[2] = dst[2].mul_add(inv, b_s);
            dst[3] = a_d.mul_add(inv, a_s);
        }
    }
    Ok(())
}

struct PlacedLayerF64 {
    overlay: Arc<DecodedOverlayF64>,
    clip: ClippedPlacement,
    opacity: f64,
    blend_mode: CompositeBlendMode,
}

/// Double-precision compositing plan for [`WorkingPrecision::F64Reference`].
pub(crate) struct CompositePlanF64 {
    layers: Vec<PlacedLayerF64>,
}

impl CompositePlanF64 {
    /// True when at least one active clipped layer overlaps output row `y`.
    #[inline]
    pub(crate) fn row_has_overlap(&self, y: u32) -> bool {
        self.layers
            .iter()
            .any(|layer| y >= layer.clip.dst_y0 && y < layer.clip.dst_y1)
    }

    /// Composite all overlapping layers onto premultiplied linear-light `f64`
    /// RGBA row `row` (4 floats per pixel) at output row `y`.
    pub(crate) fn blend_row(&self, y: u32, opaque: bool, row: &mut [f64]) -> Result<(), Error> {
        let dst_pixels = row.as_chunks_mut::<4>().0;
        for layer in &self.layers {
            let clip = layer.clip;
            if y < clip.dst_y0 || y >= clip.dst_y1 {
                continue;
            }
            let src_y = clip.src_y0
                + usize::try_from(y - clip.dst_y0).map_err(|_| Error::GeometryOverflow)?;
            let overlay_w =
                usize::try_from(layer.overlay.size.width).map_err(|_| Error::GeometryOverflow)?;
            let src_row_start = src_y
                .checked_mul(overlay_w)
                .and_then(|p| p.checked_mul(4))
                .ok_or(Error::GeometryOverflow)?;
            let span = clip.dst_x1 - clip.dst_x0;
            let src_slice_start = src_row_start + clip.src_x0 * 4;
            let src_slice =
                &layer.overlay.pixels.as_slice()[src_slice_start..src_slice_start + span * 4];
            let src_pixels = src_slice.as_chunks::<4>().0;
            let dst_span = &mut dst_pixels[clip.dst_x0..clip.dst_x1];
            let opacity = layer.opacity;
            match layer.blend_mode {
                CompositeBlendMode::SourceOver => {
                    if opaque {
                        blend_source_over_opaque_f64(dst_span, src_pixels, opacity)?;
                    } else {
                        blend_source_over_alpha_f64(dst_span, src_pixels, opacity)?;
                    }
                }
            }
        }
        Ok(())
    }
}

fn blend_source_over_opaque_f64(
    dst_pixels: &mut [[f64; 4]],
    src_pixels: &[[f64; 4]],
    opacity: f64,
) -> Result<(), Error> {
    for (dst, src) in dst_pixels.iter_mut().zip(src_pixels.iter()) {
        let a_s = src[3] * opacity;
        if a_s <= 0.0 {
            continue;
        }
        if !dst[0].is_finite() || !dst[1].is_finite() || !dst[2].is_finite() {
            return Err(Error::NonFinitePixelSample);
        }
        let r_s = src[0] * opacity;
        let g_s = src[1] * opacity;
        let b_s = src[2] * opacity;
        if a_s >= 1.0 {
            dst[0] = r_s;
            dst[1] = g_s;
            dst[2] = b_s;
        } else {
            let inv = 1.0 - a_s;
            dst[0] = dst[0].mul_add(inv, r_s);
            dst[1] = dst[1].mul_add(inv, g_s);
            dst[2] = dst[2].mul_add(inv, b_s);
        }
        dst[3] = 1.0;
    }
    Ok(())
}

fn blend_source_over_alpha_f64(
    dst_pixels: &mut [[f64; 4]],
    src_pixels: &[[f64; 4]],
    opacity: f64,
) -> Result<(), Error> {
    for (dst, src) in dst_pixels.iter_mut().zip(src_pixels.iter()) {
        let a_s = src[3] * opacity;
        if a_s <= 0.0 {
            continue;
        }
        if !dst[0].is_finite() || !dst[1].is_finite() || !dst[2].is_finite() || !dst[3].is_finite()
        {
            return Err(Error::NonFinitePixelSample);
        }
        let r_s = src[0] * opacity;
        let g_s = src[1] * opacity;
        let b_s = src[2] * opacity;
        let a_d = dst[3].clamp(0.0, 1.0);
        if a_s >= 1.0 {
            *dst = [r_s, g_s, b_s, a_s];
        } else {
            let inv = 1.0 - a_s;
            dst[0] = dst[0].mul_add(inv, r_s);
            dst[1] = dst[1].mul_add(inv, g_s);
            dst[2] = dst[2].mul_add(inv, b_s);
            dst[3] = a_d.mul_add(inv, a_s);
        }
    }
    Ok(())
}

/// Fail closed when `HdrPolicy::Preserve` encounters an HDR base image with
/// any composite layers configured (ADR-0047, ADR-0057).
pub(crate) fn refuse_hdr_preserve_composite(reason_target: &str) -> ProcessingError {
    ProcessingError::refused(
        ProcessingErrorKind::UnsupportedColor,
        Some(RefusalReason::HdrTransfer),
        format!(
            "image compositing is not supported under HdrPolicy::Preserve on {reason_target}; \
             use HdrPolicy::ToneMapToSdr to composite in SDR linear sRGB"
        ),
    )
}

enum LoadedOverlayBytes<'a> {
    Borrowed(&'a [u8]),
    Owned(ManagedBuffer<u8>),
}

impl LoadedOverlayBytes<'_> {
    fn as_slice(&self) -> &[u8] {
        match self {
            Self::Borrowed(bytes) => bytes,
            Self::Owned(bytes) => bytes.as_slice(),
        }
    }
}

/// Chunk size used when streaming file-backed overlays into a
/// [`MemoryBudget`]-charged buffer with cancellation checks between reads.
const OVERLAY_READ_CHUNK_BYTES: usize = 16 * 1024;

fn read_overlay_bounded(
    reader: &mut impl Read,
    known_len: Option<usize>,
    max_input_bytes: usize,
    budget: &MemoryBudget,
    control: ProcessingControl<'_>,
    label: impl Fn() -> String,
) -> Result<ManagedBuffer<u8>, ProcessingError> {
    let mut data = match known_len {
        Some(len) if len > 0 => budget.allocate_with_capacity::<u8>(len)?,
        _ => budget.allocate_empty::<u8>(),
    };
    let mut chunk = [0_u8; OVERLAY_READ_CHUNK_BYTES];
    loop {
        control.check()?;
        let remaining = max_input_bytes.saturating_sub(data.as_slice().len());
        let max_read = chunk.len().min(remaining.saturating_add(1));
        let read_len = loop {
            match reader.read(&mut chunk[..max_read]) {
                Ok(n) => break n,
                Err(error) if error.kind() == std::io::ErrorKind::Interrupted => {}
                Err(error) => {
                    return Err(ProcessingError::io(
                        format!("cannot read composite overlay {}: {error}", label()),
                        error,
                    ));
                }
            }
        };
        if read_len == 0 {
            break;
        }
        if data.as_slice().len().saturating_add(read_len) > max_input_bytes {
            return Err(ProcessingError::new(
                ProcessingErrorKind::InputLimitExceeded,
                format!("compressed composite overlay exceeds the {max_input_bytes}-byte limit"),
            ));
        }
        data.try_extend_budgeted(budget, &chunk[..read_len])?;
    }
    data.shrink_to_fit_budgeted();
    Ok(data)
}

fn load_overlay_source<'a>(
    source: &'a CompositeSource,
    max_input_bytes: usize,
    budget: &MemoryBudget,
    control: ProcessingControl<'_>,
) -> Result<(LoadedOverlayBytes<'a>, ImageFormat), ProcessingError> {
    control.check()?;
    match source {
        CompositeSource::Bytes { data, format } => {
            if data.len() > max_input_bytes {
                return Err(ProcessingError::new(
                    ProcessingErrorKind::InputLimitExceeded,
                    "compressed composite overlay exceeds max_input_bytes",
                ));
            }
            Ok((LoadedOverlayBytes::Borrowed(data), *format))
        }
        CompositeSource::Path { path, format } => {
            let format = match format {
                Some(fmt) => *fmt,
                None => crate::recipe::infer_input_format(path)?,
            };
            let mut file = File::open(path).map_err(|error| {
                ProcessingError::io(
                    format!("cannot read composite overlay {}: {error}", path.display()),
                    error,
                )
            })?;
            let known_len = match file.metadata() {
                Ok(meta) => {
                    let len = meta.len();
                    if len > max_input_bytes as u64 {
                        return Err(ProcessingError::new(
                            ProcessingErrorKind::InputLimitExceeded,
                            format!(
                                "compressed composite overlay exceeds the {max_input_bytes}-byte limit"
                            ),
                        ));
                    }
                    usize::try_from(len).ok()
                }
                Err(_) => None,
            };
            let data = read_overlay_bounded(
                &mut file,
                known_len,
                max_input_bytes,
                budget,
                control,
                || path.display().to_string(),
            )?;
            Ok((LoadedOverlayBytes::Owned(data), format))
        }
    }
}

#[allow(clippy::too_many_lines)]
fn decode_overlay_entry(
    source: &CompositeSource,
    need_f32: bool,
    need_f64: bool,
    ctx: OverlayDecodeContext<'_>,
) -> Result<DecodedOverlayEntry, ProcessingError> {
    let (loaded, format) =
        load_overlay_source(source, ctx.max_input_bytes, ctx.budget, ctx.control)?;
    let bytes = loaded.as_slice();
    ctx.control.check()?;

    let raw_source = open_source(
        bytes,
        format,
        ctx.max_input_pixels,
        ctx.avif_decoder,
        ctx.hdr_policy.allows_hdr_input(),
    )?;
    ctx.control.check()?;

    let PreparedSource {
        source: mut actual,
        base_discarded,
        hidden_color,
        hdr,
        ..
    } = prepare_source_stack(
        raw_source,
        SourceStackOptions {
            decode_threads: 1,
            max_input_pixels: ctx.max_input_pixels,
            pixel_count_override: None,
            user_orientation: crate::orientation::Orientation::IDENTITY,
            profile_policy: ctx.profile_policy,
            hdr_policy: ctx.hdr_policy,
            metadata_policy: MetadataPolicy::DropAll,
            budget: ctx.budget,
            control: ctx.control,
            #[cfg(feature = "icc")]
            icc_cache: ctx.icc_cache,
        },
    )?;

    if hdr.is_preserving() {
        return Err(refuse_hdr_preserve_composite("HDR overlays"));
    }

    let size = actual.info().size;
    let input_depth = actual.info().depth;
    let layout = actual.info().layout;
    let color = actual.info().semantics().color;
    let is_rgba = match layout {
        ChannelLayout::Rgb => false,
        ChannelLayout::Rgba => true,
        _ => return Err(Error::UnsupportedPixelOperation.into()),
    };

    let pixels_u64 = u64::from(size.width) * u64::from(size.height);
    actual.prepare_conversion(pixels_u64, ctx.budget)?;
    ctx.control.check()?;

    let width = usize::try_from(size.width).map_err(|_| Error::GeometryOverflow)?;
    let height = usize::try_from(size.height).map_err(|_| Error::GeometryOverflow)?;
    let row_samples = width.checked_mul(4).ok_or(Error::GeometryOverflow)?;
    let total_samples = height
        .checked_mul(row_samples)
        .ok_or(Error::GeometryOverflow)?;

    let mut buf_f32 = if need_f32 {
        Some(ctx.budget.allocate_typed::<f32>(total_samples)?)
    } else {
        None
    };
    let mut buf_f64 = if need_f64 {
        Some(ctx.budget.allocate_typed::<f64>(total_samples)?)
    } else {
        None
    };

    let primaries = match color {
        ColorEncoding::Cicp([1, 13, 0, 1]) => Primaries::Srgb,
        ColorEncoding::Cicp([12, 13, 0, 1]) => Primaries::DisplayP3,
        ColorEncoding::Cicp([1, 8, 0, 1]) => Primaries::LinearSrgb,
        _ => return Err(Error::UnsupportedColorEncoding.into()),
    };
    #[allow(clippy::cast_possible_truncation)]
    let p3_f32 = p3_to_srgb_matrix().map(|row| row.map(|v| v as f32));

    let full_rect = Rect::new(0, 0, size.width, size.height)?;
    let channels = if is_rgba { 4_usize } else { 3_usize };
    let expected_row_len = width.checked_mul(channels).ok_or(Error::GeometryOverflow)?;
    let expected_sample = actual.info().sample;
    let mut expected_y = 0_u32;
    let kernels = ctx.kernels;
    let control = ctx.control;

    let report = actual.read_region(full_rect, ctx.budget, &mut |y, row| {
        control.check()?;
        if y != expected_y || row.len() != expected_row_len || row.sample_type() != expected_sample
        {
            return Err(Error::IncompleteDecoderOutput);
        }
        let row_idx = usize::try_from(y).map_err(|_| Error::GeometryOverflow)?;
        let dst_start = row_idx * row_samples;
        let dst_end = dst_start + row_samples;

        if let Some(ref mut f32_pixels) = buf_f32 {
            let dst_row = &mut f32_pixels.as_mut_slice()[dst_start..dst_end];
            if is_rgba {
                linearize_row::<4>(row, primaries, &p3_f32, kernels, dst_row)?;
            } else {
                linearize_row::<3>(row, primaries, &p3_f32, kernels, dst_row)?;
                for px in dst_row.as_chunks_mut::<4>().0 {
                    px[3] = 1.0;
                }
            }
        }
        if let Some(ref mut f64_pixels) = buf_f64 {
            let dst_row = &mut f64_pixels.as_mut_slice()[dst_start..dst_end];
            linearize_overlay_row_f64(row, channels, &color, dst_row)?;
        }

        expected_y = expected_y.checked_add(1).ok_or(Error::GeometryOverflow)?;
        Ok(())
    })?;
    drop(actual);
    drop(loaded);

    if expected_y != size.height || report.rows != u64::from(size.height) {
        return Err(Error::IncompleteDecoderOutput.into());
    }

    let mut discarded = base_discarded;
    let (_, drops_hdr_meta) = hdr.resolve_target_output(crate::pipeline::OutputFormat::Png);
    discarded.insert_if(drops_hdr_meta, crate::pipeline::Discarded::HdrMetadata);
    discarded.insert_if(
        hidden_color.load(std::sync::atomic::Ordering::Relaxed),
        crate::pipeline::Discarded::HiddenColor,
    );

    let f32_overlay = buf_f32.map(|pixels| Arc::new(DecodedOverlayF32 { size, pixels }));
    let f64_overlay = buf_f64.map(|pixels| Arc::new(DecodedOverlayF64 { size, pixels }));

    Ok(DecodedOverlayEntry {
        source: source.clone(),
        f32_overlay,
        f64_overlay,
        input_depth,
        discarded,
    })
}

fn linearize_overlay_row_f64(
    row: DecodedRow<'_>,
    channels: usize,
    color: &ColorEncoding,
    out: &mut [f64],
) -> Result<(), Error> {
    let out_pixels = out.as_chunks_mut::<4>().0;
    for (x, dst) in out_pixels.iter_mut().enumerate() {
        let base = x * channels;
        let component = |c: usize| match row {
            DecodedRow::U8(bytes) => f64::from(bytes[base + c]) / 255.0,
            DecodedRow::F32(floats) => f64::from(floats[base + c]),
        };
        let rgb = [component(0), component(1), component(2)];
        if channels == 4 {
            let premul = decode_straight_to_premultiplied_linear_srgb(color, rgb, component(3))?;
            *dst = [premul.rgb[0], premul.rgb[1], premul.rgb[2], premul.alpha];
        } else {
            let linear = decode_to_linear_srgb(color, rgb)?;
            *dst = [linear.rgb[0], linear.rgb[1], linear.rgb[2], 1.0];
        }
    }
    Ok(())
}

/// Resolve whether any layer in `layers` requires an AVIF decoder (used to
/// validate `avif_decoder` options under ADR-0042).
pub(crate) fn any_layer_is_avif(layers: &[CompositeLayer]) -> bool {
    layers
        .iter()
        .any(|layer| matches!(layer.source().resolved_format(), Ok(ImageFormat::Avif)))
}

/// Prepared compositing plan and reporting stats for a single target.
pub(crate) struct SingleTargetComposite {
    pub(crate) plan_f32: Option<Arc<CompositePlanF32>>,
    pub(crate) plan_f64: Option<CompositePlanF64>,
    pub(crate) discarded: DiscardedSet,
    pub(crate) max_depth: u8,
    pub(crate) overlay_decoder_requests: u32,
    pub(crate) overlay_buffer_bytes: usize,
}

/// Convenience helper for `pipeline::transcode`: decode overlays for a single
/// target precision and build its plan.
pub(crate) fn prepare_single_target_composite(
    layers: &[CompositeLayer],
    canvas: Size,
    precision: WorkingPrecision,
    ctx: OverlayDecodeContext<'_>,
) -> Result<SingleTargetComposite, ProcessingError> {
    if layers.is_empty() {
        return Ok(SingleTargetComposite {
            plan_f32: None,
            plan_f64: None,
            discarded: DiscardedSet::default(),
            max_depth: 0,
            overlay_decoder_requests: 0,
            overlay_buffer_bytes: 0,
        });
    }
    let need_f32 = precision == WorkingPrecision::F32;
    let need_f64 = precision == WorkingPrecision::F64Reference;
    let cache = DecodedOverlayCache::decode_unique_with_precisions(
        layers
            .iter()
            .map(|layer| (layer.source(), need_f32, need_f64)),
        ctx,
    )?;
    let (discarded, max_depth) = cache.metadata_for_layers(layers)?;
    let overlay_decoder_requests = cache.overlay_decoder_requests();
    let overlay_buffer_bytes = cache.total_buffer_bytes();
    let plan_f32 = if need_f32 {
        cache.plan_f32(canvas, layers)?
    } else {
        None
    };
    let plan_f64 = if need_f64 {
        cache.plan_f64(canvas, layers)?
    } else {
        None
    };
    Ok(SingleTargetComposite {
        plan_f32,
        plan_f64,
        discarded,
        max_depth,
        overlay_decoder_requests,
        overlay_buffer_bytes,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::working_color::{decode_srgb, encode_linear_srgb, encode_linear_srgb8};

    #[test]
    fn gravity_anchors_cover_all_nine_positions_and_oversized_overlays() {
        let canvas = Size::new(100, 80).unwrap();
        let overlay = Size::new(20, 10).unwrap();
        assert_eq!(CompositeGravity::TopLeft.anchor(canvas, overlay), (0, 0));
        assert_eq!(CompositeGravity::Top.anchor(canvas, overlay), (40, 0));
        assert_eq!(CompositeGravity::TopRight.anchor(canvas, overlay), (80, 0));
        assert_eq!(CompositeGravity::Left.anchor(canvas, overlay), (0, 35));
        assert_eq!(CompositeGravity::Center.anchor(canvas, overlay), (40, 35));
        assert_eq!(CompositeGravity::Right.anchor(canvas, overlay), (80, 35));
        assert_eq!(
            CompositeGravity::BottomLeft.anchor(canvas, overlay),
            (0, 70)
        );
        assert_eq!(CompositeGravity::Bottom.anchor(canvas, overlay), (40, 70));
        assert_eq!(
            CompositeGravity::BottomRight.anchor(canvas, overlay),
            (80, 70)
        );

        // Oversized overlay: floor((10 - 13) / 2) = -2
        let small_canvas = Size::new(10, 10).unwrap();
        let big_overlay = Size::new(13, 15).unwrap();
        assert_eq!(
            CompositeGravity::Center.anchor(small_canvas, big_overlay),
            (-2, -3)
        );
        assert_eq!(
            CompositeGravity::BottomRight.anchor(small_canvas, big_overlay),
            (-3, -5)
        );
    }

    #[test]
    fn clipping_handles_partial_complete_and_extreme_offsets_without_overflow() {
        let canvas = Size::new(10, 10).unwrap();
        let overlay = Size::new(4, 4).unwrap();

        // Partial top-left overlap
        let clip = compute_clip(canvas, overlay, CompositeGravity::TopLeft, -2, -3).unwrap();
        assert_eq!(
            clip,
            ClippedPlacement {
                dst_y0: 0,
                dst_y1: 1,
                dst_x0: 0,
                dst_x1: 2,
                src_y0: 3,
                src_x0: 2,
            }
        );

        // Partial bottom-right overlap
        let clip = compute_clip(canvas, overlay, CompositeGravity::BottomRight, 2, 3).unwrap();
        assert_eq!(
            clip,
            ClippedPlacement {
                dst_y0: 9,
                dst_y1: 10,
                dst_x0: 8,
                dst_x1: 10,
                src_y0: 0,
                src_x0: 0,
            }
        );

        // Completely outside
        assert!(compute_clip(canvas, overlay, CompositeGravity::TopLeft, -4, 0).is_none());
        assert!(compute_clip(canvas, overlay, CompositeGravity::TopLeft, 10, 0).is_none());
        assert!(
            compute_clip(
                canvas,
                overlay,
                CompositeGravity::TopLeft,
                i32::MIN,
                i32::MIN
            )
            .is_none()
        );
        assert!(
            compute_clip(
                canvas,
                overlay,
                CompositeGravity::BottomRight,
                i32::MAX,
                i32::MAX
            )
            .is_none()
        );
    }

    #[test]
    fn opacity_validation_rejects_invalid_values() {
        let src = CompositeSource::bytes(vec![0_u8], ImageFormat::Png);
        for valid in [0.0, -0.0, 0.25, 0.5, 1.0] {
            assert!(
                CompositeLayer::new(src.clone())
                    .with_opacity(valid)
                    .validate()
                    .is_ok()
            );
        }
        for invalid in [-0.001, 1.001, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let err = CompositeLayer::new(src.clone())
                .with_opacity(invalid)
                .validate()
                .unwrap_err();
            assert_eq!(err.kind(), ProcessingErrorKind::InvalidOptions);
        }
    }

    #[test]
    fn linear_source_over_fifty_percent_white_over_black_is_srgb_188() {
        let mut dst_f32 = [[0.0_f32, 0.0, 0.0, 0.0]];
        let src_f32 = [[1.0_f32, 1.0, 1.0, 1.0]];
        blend_source_over_opaque_f32(&mut dst_f32, &src_f32, 0.5).unwrap();
        assert!((dst_f32[0][0] - 0.5).abs() < 1e-6);
        assert_eq!(encode_linear_srgb8(f64::from(dst_f32[0][0])).unwrap(), 188);

        let mut dst_f64 = [[0.0_f64, 0.0, 0.0, 1.0]];
        let src_f64 = [[1.0_f64, 1.0, 1.0, 1.0]];
        blend_source_over_opaque_f64(&mut dst_f64, &src_f64, 0.5).unwrap();
        assert!((dst_f64[0][0] - 0.5).abs() < 1e-12);
        assert_eq!(encode_linear_srgb8(dst_f64[0][0]).unwrap(), 188);
    }

    #[test]
    fn near_zero_alpha_f32_and_f64_agree_within_one_code_at_16_bit() {
        // Test tiny destination and source alphas down to 1/65535.
        let alphas = [0.0_f64, 1.0 / 65535.0, 2.0 / 65535.0, 1.0 / 255.0, 0.5, 1.0];
        let colors = [0.0_f64, decode_srgb(1.0 / 65535.0), 0.01, 0.25, 0.75, 1.0];
        for &a_d in &alphas {
            for &a_s in &alphas {
                for &c_d in &colors {
                    for &c_s in &colors {
                        #[allow(clippy::cast_possible_truncation)]
                        let mut d32 = [[
                            (c_d * a_d) as f32,
                            (c_d * a_d) as f32,
                            (c_d * a_d) as f32,
                            a_d as f32,
                        ]];
                        #[allow(clippy::cast_possible_truncation)]
                        let s32 = [[
                            (c_s * a_s) as f32,
                            (c_s * a_s) as f32,
                            (c_s * a_s) as f32,
                            a_s as f32,
                        ]];
                        blend_source_over_alpha_f32(&mut d32, &s32, 1.0).unwrap();

                        let mut d64 = [[c_d * a_d, c_d * a_d, c_d * a_d, a_d]];
                        let s64 = [[c_s * a_s, c_s * a_s, c_s * a_s, a_s]];
                        blend_source_over_alpha_f64(&mut d64, &s64, 1.0).unwrap();

                        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                        let a32_code = (d32[0][3].clamp(0.0, 1.0) * 65535.0).round() as u16;
                        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                        let a64_code = (d64[0][3].clamp(0.0, 1.0) * 65535.0).round() as u16;
                        assert!(
                            a32_code.abs_diff(a64_code) <= 1,
                            "alpha mismatch: a_d={a_d}, a_s={a_s}, a32={a32_code}, a64={a64_code}"
                        );
                        if a32_code > 0 && a64_code > 0 {
                            let c32_code = encode_linear_srgb(
                                f64::from(d32[0][0] / d32[0][3].clamp(0.0, 1.0)),
                                65535,
                            )
                            .unwrap();
                            let c64_code =
                                encode_linear_srgb(d64[0][0] / d64[0][3].clamp(0.0, 1.0), 65535)
                                    .unwrap();
                            assert!(
                                c32_code.abs_diff(c64_code) <= 1,
                                "color mismatch: a_d={a_d}, a_s={a_s}, c_d={c_d}, c_s={c_s}, c32={c32_code}, c64={c64_code}"
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn zero_crossing_lanczos_alpha_has_no_discontinuity_between_f32_and_f64() {
        // Simulates Lanczos3 ringing where premultiplied red is positive while
        // resampled alpha crosses zero (-4.4360e-9 in f32 vs +4.9895e-10 in f64).
        let mut d32 = [[0.07_f32, 0.0, 0.0, -4.436_0e-9]];
        let s32 = [[0.0_f32, 0.0, 0.0, 1.0]];
        blend_source_over_alpha_f32(&mut d32, &s32, 0.5).unwrap();

        let mut d64 = [[0.07_f64, 0.0, 0.0, 4.989_5e-10]];
        let s64 = [[0.0_f64, 0.0, 0.0, 1.0]];
        blend_source_over_alpha_f64(&mut d64, &s64, 0.5).unwrap();

        let r32_8 = encode_linear_srgb8(f64::from(d32[0][0] / d32[0][3])).unwrap();
        let r64_8 = encode_linear_srgb8(d64[0][0] / d64[0][3]).unwrap();
        assert_eq!(r32_8, r64_8);

        let r32_16 = encode_linear_srgb(f64::from(d32[0][0] / d32[0][3]), 65535).unwrap();
        let r64_16 = encode_linear_srgb(d64[0][0] / d64[0][3], 65535).unwrap();
        assert!(r32_16.abs_diff(r64_16) <= 1, "r32={r32_16} vs r64={r64_16}");
    }

    #[test]
    fn composite_source_path_compares_raw_os_str_preserving_trailing_slashes() {
        use std::collections::hash_map::DefaultHasher;
        use std::hash::{Hash, Hasher};

        let hash_of = |src: &CompositeSource| {
            let mut hasher = DefaultHasher::new();
            src.hash(&mut hasher);
            hasher.finish()
        };

        let plain = CompositeSource::path("mark.png");
        let trailing = CompositeSource::path("mark.png/");
        let same = CompositeSource::path("mark.png");

        assert_eq!(plain, same);
        assert_eq!(hash_of(&plain), hash_of(&same));
        assert_ne!(plain, trailing);
        assert_ne!(hash_of(&plain), hash_of(&trailing));
    }

    #[test]
    fn chunked_overlay_reader_aborts_on_mid_stream_cancellation_and_releases_budget() {
        use crate::cancellation::CancellationToken;

        struct CancelAfterFirstChunk {
            token: CancellationToken,
            chunks_read: usize,
            total_chunks: usize,
        }

        impl Read for CancelAfterFirstChunk {
            fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
                if self.chunks_read >= self.total_chunks {
                    return Ok(0);
                }
                self.chunks_read += 1;
                buf.fill(0x5A);
                if self.chunks_read == 1 {
                    self.token.cancel();
                }
                Ok(buf.len())
            }
        }

        let token = CancellationToken::new();
        let mut reader = CancelAfterFirstChunk {
            token: token.clone(),
            chunks_read: 0,
            total_chunks: 8,
        };
        let budget = MemoryBudget::new(1024 * 1024);
        let control = ProcessingControl {
            token: Some(&token),
            deadline: None,
        };
        let err = read_overlay_bounded(
            &mut reader,
            Some(8 * OVERLAY_READ_CHUNK_BYTES),
            1024 * 1024,
            &budget,
            control,
            || "stream.png".to_owned(),
        )
        .unwrap_err();
        assert_eq!(err.kind(), ProcessingErrorKind::Cancelled);
        assert_eq!(
            reader.chunks_read, 1,
            "cancellation must abort between chunks before reading chunk 2"
        );
        assert_eq!(
            budget.snapshot().live,
            0,
            "partial buffer reservation must be released on cancellation"
        );
    }

    #[test]
    fn known_file_length_above_power_of_two_reserves_exact_bytes_without_geometric_spike() {
        // 128 KiB + 1 byte file inside a 160 KiB budget: geometric doubling
        // would try to claim all 160 KiB, whereas exact pre-reservation leaves
        // ~32 KiB free for subsequent decode allocations.
        let exact_len = 128 * 1024 + 1;
        let payload = vec![0xAB_u8; exact_len];
        let mut cursor = std::io::Cursor::new(payload);
        let budget = MemoryBudget::new(160 * 1024);
        let control = ProcessingControl {
            token: None,
            deadline: None,
        };
        let buf = read_overlay_bounded(
            &mut cursor,
            Some(exact_len),
            1024 * 1024,
            &budget,
            control,
            || "exact.png".to_owned(),
        )
        .unwrap();
        assert_eq!(buf.as_slice().len(), exact_len);
        assert_eq!(budget.snapshot().live, exact_len);
        assert_eq!(budget.snapshot().peak, exact_len);
        assert_eq!(budget.available(), 160 * 1024 - exact_len);
        drop(buf);
        assert_eq!(budget.snapshot().live, 0);
    }
}
