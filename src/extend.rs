//! Opt-in streaming canvas padding (`extend`) applied after crop, resize, and
//! post-downscale sharpening, immediately before output encoding (ADR-0056).
//!
//! [`ExtendStream`] operates strictly in `O(1 row)` managed memory charged to
//! [`MemoryBudget`] (`engine_full_frame_intermediates = 0`) and supports both
//! constant sRGB8 solid colors ([`ExtendBackground::Solid`]) and border-pixel
//! replication ([`ExtendBackground::Edge`]) across 8-bit (`u8`) and deeper
//! (`u16`, 9–16-bit) output rows.

use crate::error::Error;
use crate::geometry::Size;
use crate::memory::MemoryBudget;
use crate::output_depth::{EIGHT, OutputBuffer, OutputRow, max_code};
use crate::pipeline::{OutputFormat, ProcessingError, ProcessingErrorKind, RefusalReason};

/// Background fill strategy for canvas padding ([`ExtendOptions`], ADR-0056).
///
/// Defaults to opaque black (`ExtendBackground::black()`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ExtendBackground {
    /// Constant sRGB8 color with straight alpha (`0` = transparent,
    /// `255` = opaque).
    ///
    /// For outputs deeper than 8 bits (10-, 12-, or 16-bit SDR), each 8-bit
    /// channel `v` is scaled accurately to `0..=2^depth - 1` (`v * 257` at
    /// 16-bit, `round(v * (2^depth - 1) / 255)` at 10- and 12-bit, matching
    /// Ferrisma's exact sRGB identity depth scaling). Whenever `a == 0`, RGB
    /// channels are emitted as canonical transparent black (`[0, 0, 0, 0]`,
    /// ADR-0014).
    ///
    /// When `a < 255` and padding is non-zero, opaque RGB/gray outputs promote
    /// to RGBA on alpha-capable formats (PNG, WebP, AVIF, JPEG XL) and fail
    /// closed with [`RefusalReason::UnsupportedOutputAlpha`] on formats
    /// without alpha (JPEG, ADR-0053).
    ///
    /// Not supported on preserved HDR PQ/HLG output
    /// ([`HdrPolicy::Preserve`](crate::pipeline::HdrPolicy::Preserve) on HDR
    /// inputs); fails closed with [`RefusalReason::HdrTransfer`]. Use
    /// [`Self::Edge`] for preserved HDR or
    /// [`HdrPolicy::ToneMapToSdr`](crate::pipeline::HdrPolicy::ToneMapToSdr)
    /// for tone-mapped SDR output.
    Solid {
        /// Red channel in sRGB8 (`0..=255`).
        r: u8,
        /// Green channel in sRGB8 (`0..=255`).
        g: u8,
        /// Blue channel in sRGB8 (`0..=255`).
        b: u8,
        /// Straight alpha (`0` = fully transparent, `255` = fully opaque).
        a: u8,
    },
    /// Clamp / replicate border pixels of the processed image:
    /// top and bottom rows repeat the first and last inner row, left and right
    /// margins repeat the first and last pixel of each row, and corners
    /// replicate the corresponding corner pixel.
    ///
    /// Preserves alpha opacity, channel bit depth (8–16), and preserved HDR
    /// PQ/HLG codewords (`HdrPolicy::Preserve`) verbatim.
    Edge,
}

impl Default for ExtendBackground {
    /// Opaque black (`#000000ff`).
    fn default() -> Self {
        Self::black()
    }
}

impl ExtendBackground {
    /// Opaque sRGB8 solid color (`a = 255`).
    #[must_use]
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self::Solid { r, g, b, a: 255 }
    }

    /// Straight-alpha sRGB8 solid color.
    #[must_use]
    pub const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self::Solid { r, g, b, a }
    }

    /// Fully transparent background (`#00000000`, canonical transparent black).
    #[must_use]
    pub const fn transparent() -> Self {
        Self::Solid {
            r: 0,
            g: 0,
            b: 0,
            a: 0,
        }
    }

    /// Opaque black (`#000000ff`).
    #[must_use]
    pub const fn black() -> Self {
        Self::Solid {
            r: 0,
            g: 0,
            b: 0,
            a: 255,
        }
    }

    /// Opaque white (`#ffffffff`).
    #[must_use]
    pub const fn white() -> Self {
        Self::Solid {
            r: 255,
            g: 255,
            b: 255,
            a: 255,
        }
    }

    /// Parse a CSS-style hex color string in `#RGB`, `#RGBA`, `#RRGGBB`, or
    /// `#RRGGBBAA` form (ASCII hex digits, case-insensitive, no surrounding
    /// whitespace).
    ///
    /// # Errors
    /// Returns [`ProcessingErrorKind::InvalidOptions`] when `hex` does not
    /// start with `#`, has an unsupported length, or contains non-hex
    /// characters.
    ///
    /// ```
    /// use ferrisma::pipeline::ExtendBackground;
    ///
    /// assert_eq!(ExtendBackground::from_hex("#f80").unwrap(), ExtendBackground::rgb(0xff, 0x88, 0x00));
    /// assert_eq!(ExtendBackground::from_hex("#11223380").unwrap(), ExtendBackground::rgba(0x11, 0x22, 0x33, 0x80));
    /// assert!(ExtendBackground::from_hex("112233").is_err());
    /// ```
    pub fn from_hex(hex: &str) -> Result<Self, ProcessingError> {
        let Some(digits) = hex.strip_prefix('#') else {
            return Err(ProcessingError::new(
                ProcessingErrorKind::InvalidOptions,
                format!("hex color must start with '#': {hex:?}"),
            ));
        };
        let bytes = digits.as_bytes();
        let nibble = |b: u8| -> Result<u8, ProcessingError> {
            match b {
                b'0'..=b'9' => Ok(b - b'0'),
                b'a'..=b'f' => Ok(b - b'a' + 10),
                b'A'..=b'F' => Ok(b - b'A' + 10),
                _ => Err(ProcessingError::new(
                    ProcessingErrorKind::InvalidOptions,
                    format!("invalid hex digit in color {hex:?}"),
                )),
            }
        };
        let pair = |hi: u8, lo: u8| -> Result<u8, ProcessingError> {
            Ok((nibble(hi)? << 4) | nibble(lo)?)
        };
        let expand = |d: u8| -> Result<u8, ProcessingError> {
            let n = nibble(d)?;
            Ok((n << 4) | n)
        };
        match bytes {
            [r, g, b] => Ok(Self::rgb(expand(*r)?, expand(*g)?, expand(*b)?)),
            [r, g, b, a] => Ok(Self::rgba(
                expand(*r)?,
                expand(*g)?,
                expand(*b)?,
                expand(*a)?,
            )),
            [r1, r2, g1, g2, b1, b2] => {
                Ok(Self::rgb(pair(*r1, *r2)?, pair(*g1, *g2)?, pair(*b1, *b2)?))
            }
            [r1, r2, g1, g2, b1, b2, a1, a2] => Ok(Self::rgba(
                pair(*r1, *r2)?,
                pair(*g1, *g2)?,
                pair(*b1, *b2)?,
                pair(*a1, *a2)?,
            )),
            _ => Err(ProcessingError::new(
                ProcessingErrorKind::InvalidOptions,
                format!("hex color {hex:?} must be #RGB, #RGBA, #RRGGBB, or #RRGGBBAA"),
            )),
        }
    }

    /// True when this background carries non-opaque alpha (`a < 255`).
    pub(crate) const fn adds_alpha(self) -> bool {
        matches!(self, Self::Solid { a, .. } if a < u8::MAX)
    }

    /// True when this background keeps an opaque grayscale image strictly
    /// achromatic (`Edge` replication, or an opaque solid fill with `r == g == b`).
    pub(crate) const fn preserves_grayscale(self) -> bool {
        match self {
            Self::Edge => true,
            Self::Solid { r, g, b, a } => a == u8::MAX && r == g && g == b,
        }
    }

    /// True when this background is a constant sRGB8 solid color.
    pub(crate) const fn is_solid(self) -> bool {
        matches!(self, Self::Solid { .. })
    }
}

/// Opt-in canvas padding (`top`, `right`, `bottom`, `left` pixels) applied
/// after crop, resize, and post-downscale sharpening, immediately before
/// output encoding (ADR-0056).
///
/// Output dimensions equal `(inner_width + left + right, inner_height + top + bottom)`.
/// When all four edges are `0`, padding is treated as a zero-overhead no-op.
///
/// ```
/// use ferrisma::pipeline::{ExtendBackground, ExtendOptions, OutputGeometry, TransformOptions};
///
/// let extend = ExtendOptions::new(10, 20, 30, 40)
///     .with_background(ExtendBackground::white());
/// let options = TransformOptions::new(OutputGeometry::Exact { width: 100, height: 80 })
///     .with_extend(Some(extend));
/// assert_eq!(options.extend(), Some(extend));
/// ```
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub struct ExtendOptions {
    top: u32,
    right: u32,
    bottom: u32,
    left: u32,
    background: ExtendBackground,
}

impl ExtendOptions {
    /// Construct asymmetric padding (`top`, `right`, `bottom`, `left` in
    /// output pixels) with the default opaque black background
    /// ([`ExtendBackground::black`]).
    #[must_use]
    pub const fn new(top: u32, right: u32, bottom: u32, left: u32) -> Self {
        Self {
            top,
            right,
            bottom,
            left,
            background: ExtendBackground::black(),
        }
    }

    /// Construct equal padding of `px` pixels on all four sides with the
    /// default opaque black background ([`ExtendBackground::black`]).
    #[must_use]
    pub const fn uniform(px: u32) -> Self {
        Self::new(px, px, px, px)
    }

    /// Padding pixels added above the processed image.
    #[must_use]
    pub const fn top(&self) -> u32 {
        self.top
    }

    /// The same value with another [`Self::top`].
    #[must_use]
    pub const fn with_top(mut self, top: u32) -> Self {
        self.top = top;
        self
    }

    /// Padding pixels added to the right of the processed image.
    #[must_use]
    pub const fn right(&self) -> u32 {
        self.right
    }

    /// The same value with another [`Self::right`].
    #[must_use]
    pub const fn with_right(mut self, right: u32) -> Self {
        self.right = right;
        self
    }

    /// Padding pixels added below the processed image.
    #[must_use]
    pub const fn bottom(&self) -> u32 {
        self.bottom
    }

    /// The same value with another [`Self::bottom`].
    #[must_use]
    pub const fn with_bottom(mut self, bottom: u32) -> Self {
        self.bottom = bottom;
        self
    }

    /// Padding pixels added to the left of the processed image.
    #[must_use]
    pub const fn left(&self) -> u32 {
        self.left
    }

    /// The same value with another [`Self::left`].
    #[must_use]
    pub const fn with_left(mut self, left: u32) -> Self {
        self.left = left;
        self
    }

    /// Fill strategy for the padded border pixels; default
    /// [`ExtendBackground::black`].
    #[must_use]
    pub const fn background(&self) -> ExtendBackground {
        self.background
    }

    /// The same value with another [`Self::background`].
    #[must_use]
    pub const fn with_background(mut self, background: ExtendBackground) -> Self {
        self.background = background;
        self
    }

    /// True when all four edge widths are zero (a zero-overhead no-op).
    #[must_use]
    pub const fn is_zero(&self) -> bool {
        self.top == 0 && self.right == 0 && self.bottom == 0 && self.left == 0
    }

    /// True when non-zero padding emits border pixels with alpha `< 255`.
    pub(crate) const fn adds_alpha(self) -> bool {
        !self.is_zero() && self.background.adds_alpha()
    }

    /// True when non-zero padding uses [`ExtendBackground::Solid`].
    pub(crate) const fn is_solid(self) -> bool {
        !self.is_zero() && self.background.is_solid()
    }

    /// Fail closed before decoding if `left + right` or `top + bottom`
    /// already overflows `u32`.
    pub(crate) fn validate_padding_sums(self) -> Result<(), Error> {
        self.left
            .checked_add(self.right)
            .ok_or(Error::GeometryOverflow)?;
        self.top
            .checked_add(self.bottom)
            .ok_or(Error::GeometryOverflow)?;
        Ok(())
    }

    /// Compute the overflow-checked extended output dimensions
    /// `(inner.width + left + right, inner.height + top + bottom)`.
    pub(crate) fn extended_size(self, inner: Size) -> Result<Size, Error> {
        let width = inner
            .width
            .checked_add(self.left)
            .and_then(|w| w.checked_add(self.right))
            .ok_or(Error::GeometryOverflow)?;
        let height = inner
            .height
            .checked_add(self.top)
            .and_then(|h| h.checked_add(self.bottom))
            .ok_or(Error::GeometryOverflow)?;
        Size::new(width, height)
    }

    /// Managed-memory bytes required by [`ExtendStream`] (`O(1 row)`).
    pub(crate) fn stream_buffer_bytes(self, inner_width: u32, depth: u8) -> Result<usize, Error> {
        if self.is_zero() {
            return Ok(0);
        }
        let extended_width = inner_width
            .checked_add(self.left)
            .and_then(|w| w.checked_add(self.right))
            .ok_or(Error::GeometryOverflow)?;
        let sample_bytes = if depth > EIGHT {
            std::mem::size_of::<u16>()
        } else {
            1
        };
        usize::try_from(extended_width)
            .map_err(|_| Error::GeometryOverflow)?
            .checked_mul(4)
            .and_then(|s| s.checked_mul(sample_bytes))
            .ok_or(Error::GeometryOverflow)
    }

    /// Fail closed when non-zero `ExtendBackground::Solid` targets preserved
    /// HDR PQ/HLG output (`HdrPolicy::Preserve` on an HDR input).
    pub(crate) fn validate_hdr_preserve(self, hdr_preserving: bool) -> Result<(), ProcessingError> {
        if hdr_preserving && self.is_solid() {
            return Err(ProcessingError::refused(
                ProcessingErrorKind::UnsupportedColor,
                Some(RefusalReason::HdrTransfer),
                "ExtendBackground::Solid uses sRGB8 color and cannot pad preserved HDR PQ/HLG \
                 output; use ExtendBackground::Edge or HdrPolicy::ToneMapToSdr",
            ));
        }
        Ok(())
    }

    /// Fail closed before decoding when non-zero padding with `a < 255`
    /// targets a built-in output format without an alpha channel (JPEG).
    pub(crate) fn validate_output_alpha(
        self,
        format: OutputFormat,
        has_external_backend: bool,
    ) -> Result<(), ProcessingError> {
        if !has_external_backend && format == OutputFormat::Jpeg && self.adds_alpha() {
            return Err(Error::UnsupportedOutputAlpha.into());
        }
        Ok(())
    }
}

/// Convert an 8-bit sRGB/straight-alpha sample into a canonical 8-bit RGBA
/// pixel (ADR-0014: zero RGB whenever `a == 0`).
#[inline]
pub(crate) const fn solid_pixel_u8(r: u8, g: u8, b: u8, a: u8) -> [u8; 4] {
    if a == 0 { [0, 0, 0, 0] } else { [r, g, b, a] }
}

/// Scale one 8-bit sRGB/alpha code to `0..=2^depth - 1` (`depth` in `9..=16`),
/// matching `fast_execute`'s exact sRGB identity table (`v * 257` at 16-bit).
#[inline]
pub(crate) fn scale_u8_to_depth(value: u8, depth: u8) -> u16 {
    if depth == 16 {
        return u16::from(value) * 257;
    }
    let max = f64::from(max_code(depth));
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "value in 0..=255 scaled to 0..=max_code(depth) fits in u16"
    )]
    {
        ((f64::from(value) / 255.0) * max).round() as u16
    }
}

/// Convert an 8-bit sRGB/straight-alpha color into a depth-scaled `u16` RGBA
/// pixel (`0..=2^depth - 1`), preserving ADR-0014 transparent black when
/// `a == 0`.
#[inline]
pub(crate) fn solid_pixel_u16(r: u8, g: u8, b: u8, a: u8, depth: u8) -> [u16; 4] {
    if a == 0 {
        [0, 0, 0, 0]
    } else {
        [
            scale_u8_to_depth(r, depth),
            scale_u8_to_depth(g, depth),
            scale_u8_to_depth(b, depth),
            scale_u8_to_depth(a, depth),
        ]
    }
}

/// Fill a slice of tightly packed 4-channel RGBA samples with `pixel`.
#[inline]
fn fill_rgba<T: Copy>(slice: &mut [T], pixel: [T; 4]) {
    for dst in slice.as_chunks_mut::<4>().0 {
        *dst = pixel;
    }
}

/// Pad one inner row into `dst` by replicating its first pixel across `left`
/// leading columns and its last pixel across `right` trailing columns.
#[inline]
fn pad_edge_row<T: Copy>(src: &[T], dst: &mut [T], left_samples: usize, right: usize) {
    let expected_samples = src.len();
    let middle_end = left_samples + expected_samples;
    let first = [src[0], src[1], src[2], src[3]];
    let last_start = expected_samples - 4;
    let last = [
        src[last_start],
        src[last_start + 1],
        src[last_start + 2],
        src[last_start + 3],
    ];
    if left_samples > 0 {
        fill_rgba(&mut dst[..left_samples], first);
    }
    dst[left_samples..middle_end].copy_from_slice(src);
    if right > 0 {
        fill_rgba(&mut dst[middle_end..], last);
    }
}

/// Streaming `O(1 row)` canvas extender wrapping an output row sink.
///
/// Allocates a single budgeted output row (`extended_width * 4` samples) from
/// [`MemoryBudget`], emitting `top` header rows, `inner_height` horizontally
/// padded rows, and `bottom` footer rows in exact top-to-bottom scanline order.
pub(crate) struct ExtendStream {
    inner_width: usize,
    inner_height: u32,
    top: u32,
    right: usize,
    bottom: u32,
    left: usize,
    background: ExtendBackground,
    depth: u8,
    next_inner_y: u32,
    work_row: OutputBuffer,
}

impl ExtendStream {
    /// Allocate the single budgeted work row for extending `inner_size` by
    /// `options` at `depth` bits per channel.
    pub(crate) fn new(
        inner_size: Size,
        options: ExtendOptions,
        depth: u8,
        budget: &MemoryBudget,
    ) -> Result<Self, Error> {
        let extended = options.extended_size(inner_size)?;
        let inner_width = usize::try_from(inner_size.width).map_err(|_| Error::GeometryOverflow)?;
        let left = usize::try_from(options.left).map_err(|_| Error::GeometryOverflow)?;
        let right = usize::try_from(options.right).map_err(|_| Error::GeometryOverflow)?;
        let extended_width =
            usize::try_from(extended.width).map_err(|_| Error::GeometryOverflow)?;
        let row_samples = extended_width
            .checked_mul(4)
            .ok_or(Error::GeometryOverflow)?;
        let work_row = OutputBuffer::allocate(depth, row_samples, budget)?;
        Ok(Self {
            inner_width,
            inner_height: inner_size.height,
            top: options.top,
            right,
            bottom: options.bottom,
            left,
            background: options.background,
            depth,
            next_inner_y: 0,
            work_row,
        })
    }

    /// Ingest inner row `inner_y` (`0..inner_height`) and emit the
    /// corresponding extended row(s) to `emit`.
    pub(crate) fn push_row(
        &mut self,
        inner_y: u32,
        row: OutputRow<'_>,
        mut emit: impl FnMut(u32, OutputRow<'_>) -> Result<(), Error>,
    ) -> Result<(), Error> {
        let expected_samples = self
            .inner_width
            .checked_mul(4)
            .ok_or(Error::GeometryOverflow)?;
        let row_len = match row {
            OutputRow::U8(bytes) => bytes.len(),
            OutputRow::U16(samples) => samples.len(),
        };
        if inner_y != self.next_inner_y
            || self.next_inner_y >= self.inner_height
            || row_len != expected_samples
        {
            return Err(Error::IncompleteOutput);
        }

        let left_samples = self.left * 4;
        let middle_end = left_samples + expected_samples;

        match self.background {
            ExtendBackground::Solid { r, g, b, a } => {
                if inner_y == 0 {
                    self.init_solid_margins(r, g, b, a, left_samples, middle_end);
                    for out_y in 0..self.top {
                        emit(out_y, self.work_row.row())?;
                    }
                }
                match (&mut self.work_row, row) {
                    (OutputBuffer::U8(dst), OutputRow::U8(src)) => {
                        dst.as_mut_slice()[left_samples..middle_end].copy_from_slice(src);
                    }
                    (OutputBuffer::U16(dst), OutputRow::U16(src)) => {
                        dst.as_mut_slice()[left_samples..middle_end].copy_from_slice(src);
                    }
                    _ => return Err(Error::IncompleteOutput),
                }
                emit(self.top + inner_y, self.work_row.row())?;
            }
            ExtendBackground::Edge => {
                match (&mut self.work_row, row) {
                    (OutputBuffer::U8(dst), OutputRow::U8(src)) => {
                        pad_edge_row(src, dst.as_mut_slice(), left_samples, self.right);
                    }
                    (OutputBuffer::U16(dst), OutputRow::U16(src)) => {
                        pad_edge_row(src, dst.as_mut_slice(), left_samples, self.right);
                    }
                    _ => return Err(Error::IncompleteOutput),
                }
                if inner_y == 0 {
                    for out_y in 0..self.top {
                        emit(out_y, self.work_row.row())?;
                    }
                }
                emit(self.top + inner_y, self.work_row.row())?;
            }
        }

        self.next_inner_y += 1;
        Ok(())
    }

    fn init_solid_margins(
        &mut self,
        r: u8,
        g: u8,
        b: u8,
        a: u8,
        left_samples: usize,
        middle_end: usize,
    ) {
        match &mut self.work_row {
            OutputBuffer::U8(buf) => {
                let fill = solid_pixel_u8(r, g, b, a);
                if self.top > 0 {
                    fill_rgba(buf.as_mut_slice(), fill);
                } else {
                    let dst = buf.as_mut_slice();
                    fill_rgba(&mut dst[..left_samples], fill);
                    fill_rgba(&mut dst[middle_end..], fill);
                }
            }
            OutputBuffer::U16(buf) => {
                let fill = solid_pixel_u16(r, g, b, a, self.depth);
                if self.top > 0 {
                    fill_rgba(buf.as_mut_slice(), fill);
                } else {
                    let dst = buf.as_mut_slice();
                    fill_rgba(&mut dst[..left_samples], fill);
                    fill_rgba(&mut dst[middle_end..], fill);
                }
            }
        }
    }

    /// Emit the remaining `bottom` rows after all `inner_height` inner rows
    /// have arrived, releasing the work buffer when dropped.
    pub(crate) fn finish(
        mut self,
        mut emit: impl FnMut(u32, OutputRow<'_>) -> Result<(), Error>,
    ) -> Result<(), Error> {
        if self.next_inner_y != self.inner_height {
            return Err(Error::IncompleteOutput);
        }
        if self.bottom == 0 {
            return Ok(());
        }
        if let ExtendBackground::Solid { r, g, b, a } = self.background {
            let left_samples = self.left * 4;
            let middle_end = left_samples + self.inner_width * 4;
            match &mut self.work_row {
                OutputBuffer::U8(buf) => {
                    let fill = solid_pixel_u8(r, g, b, a);
                    fill_rgba(&mut buf.as_mut_slice()[left_samples..middle_end], fill);
                }
                OutputBuffer::U16(buf) => {
                    let fill = solid_pixel_u16(r, g, b, a, self.depth);
                    fill_rgba(&mut buf.as_mut_slice()[left_samples..middle_end], fill);
                }
            }
        }
        // For `Edge`, `self.work_row` already holds the padded last inner row.
        let base_y = self.top + self.inner_height;
        for dy in 0..self.bottom {
            emit(base_y + dy, self.work_row.row())?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn from_hex_parses_all_four_shorthand_and_full_forms_strictly() {
        assert_eq!(
            ExtendBackground::from_hex("#f80").unwrap(),
            ExtendBackground::rgb(0xff, 0x88, 0x00)
        );
        assert_eq!(
            ExtendBackground::from_hex("#1234").unwrap(),
            ExtendBackground::rgba(0x11, 0x22, 0x33, 0x44)
        );
        assert_eq!(
            ExtendBackground::from_hex("#aBcDeF").unwrap(),
            ExtendBackground::rgb(0xab, 0xcd, 0xef)
        );
        assert_eq!(
            ExtendBackground::from_hex("#10203040").unwrap(),
            ExtendBackground::rgba(0x10, 0x20, 0x30, 0x40)
        );

        for invalid in [
            "",
            "#",
            "ffffff",
            "#12",
            "#12345",
            "#1234567",
            "#123456789",
            "#ggg",
            " #fff",
            "#fff ",
            "transparent",
        ] {
            let err = ExtendBackground::from_hex(invalid).unwrap_err();
            assert_eq!(
                err.kind(),
                ProcessingErrorKind::InvalidOptions,
                "{invalid:?}"
            );
        }
    }

    #[test]
    fn depth_scaling_matches_srgb_identity_and_transparent_black() {
        for depth in [10_u8, 12, 16] {
            let max = max_code(depth);
            assert_eq!(scale_u8_to_depth(0, depth), 0);
            assert_eq!(scale_u8_to_depth(255, depth), max);
            for v in 0..=255_u8 {
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                let expected = ((f64::from(v) / 255.0) * f64::from(max)).round() as u16;
                assert_eq!(scale_u8_to_depth(v, depth), expected);
                if depth == 16 {
                    assert_eq!(scale_u8_to_depth(v, depth), u16::from(v) * 257);
                }
            }
            // Transparent pixel must always zero RGB (ADR-0014).
            assert_eq!(solid_pixel_u16(200, 100, 50, 0, depth), [0, 0, 0, 0]);
        }
        assert_eq!(solid_pixel_u8(200, 100, 50, 0), [0, 0, 0, 0]);
    }

    #[test]
    fn extend_stream_solid_asymmetric_u8_and_o1_memory() {
        let inner = Size::new(2, 2).unwrap();
        let opts =
            ExtendOptions::new(1, 2, 1, 1).with_background(ExtendBackground::rgba(10, 20, 30, 128));
        let budget = MemoryBudget::new(1024);
        let mut stream = ExtendStream::new(inner, opts, 8, &budget).unwrap();
        // Exactly one extended row (width 5 * 4 bytes = 20 bytes).
        assert_eq!(budget.snapshot().live, 20);

        let mut rows: Vec<(u32, Vec<u8>)> = Vec::new();
        let r0 = [1, 2, 3, 255, 4, 5, 6, 255];
        let r1 = [7, 8, 9, 255, 11, 12, 13, 255];
        stream
            .push_row(0, OutputRow::U8(&r0), |y, row| {
                if let OutputRow::U8(b) = row {
                    rows.push((y, b.to_vec()));
                }
                Ok(())
            })
            .unwrap();
        stream
            .push_row(1, OutputRow::U8(&r1), |y, row| {
                if let OutputRow::U8(b) = row {
                    rows.push((y, b.to_vec()));
                }
                Ok(())
            })
            .unwrap();
        stream
            .finish(|y, row| {
                if let OutputRow::U8(b) = row {
                    rows.push((y, b.to_vec()));
                }
                Ok(())
            })
            .unwrap();
        assert_eq!(budget.snapshot().live, 0);
        assert_eq!(budget.snapshot().peak, 20);

        let bg = [10, 20, 30, 128];
        let solid_row = [bg, bg, bg, bg, bg].concat();
        assert_eq!(rows.len(), 4);
        assert_eq!(rows[0], (0, solid_row.clone()));
        assert_eq!(
            rows[1],
            (1, [bg, [1, 2, 3, 255], [4, 5, 6, 255], bg, bg].concat())
        );
        assert_eq!(
            rows[2],
            (2, [bg, [7, 8, 9, 255], [11, 12, 13, 255], bg, bg].concat())
        );
        assert_eq!(rows[3], (3, solid_row));
    }

    #[test]
    fn extend_stream_edge_replicates_borders_and_corners_at_u16() {
        let inner = Size::new(2, 2).unwrap();
        let opts = ExtendOptions::new(2, 1, 2, 1).with_background(ExtendBackground::Edge);
        let budget = MemoryBudget::new(1024);
        let mut stream = ExtendStream::new(inner, opts, 16, &budget).unwrap();
        // Exactly one extended u16 row (width 4 * 4 samples * 2 bytes = 32 bytes).
        assert_eq!(budget.snapshot().live, 32);

        let tl = [100_u16, 200, 300, 65535];
        let tr = [400_u16, 500, 600, 32768];
        let bl = [700_u16, 800, 900, 16384];
        let br = [1000_u16, 1100, 1200, 65535];
        let r0 = [tl, tr].concat();
        let r1 = [bl, br].concat();

        let mut rows: Vec<(u32, Vec<u16>)> = Vec::new();
        stream
            .push_row(0, OutputRow::U16(&r0), |y, row| {
                if let OutputRow::U16(s) = row {
                    rows.push((y, s.to_vec()));
                }
                Ok(())
            })
            .unwrap();
        stream
            .push_row(1, OutputRow::U16(&r1), |y, row| {
                if let OutputRow::U16(s) = row {
                    rows.push((y, s.to_vec()));
                }
                Ok(())
            })
            .unwrap();
        stream
            .finish(|y, row| {
                if let OutputRow::U16(s) = row {
                    rows.push((y, s.to_vec()));
                }
                Ok(())
            })
            .unwrap();
        assert_eq!(budget.snapshot().live, 0);
        assert_eq!(budget.snapshot().peak, 32);

        let top_row = [tl, tl, tr, tr].concat();
        let bot_row = [bl, bl, br, br].concat();
        assert_eq!(rows.len(), 6);
        assert_eq!(rows[0], (0, top_row.clone()));
        assert_eq!(rows[1], (1, top_row.clone()));
        assert_eq!(rows[2], (2, top_row));
        assert_eq!(rows[3], (3, bot_row.clone()));
        assert_eq!(rows[4], (4, bot_row.clone()));
        assert_eq!(rows[5], (5, bot_row));
    }

    #[test]
    fn extend_options_overflow_is_caught_safely() {
        let huge = ExtendOptions::new(u32::MAX, 0, 1, 0);
        assert_eq!(huge.validate_padding_sums(), Err(Error::GeometryOverflow));
        let inner = Size::new(10, 10).unwrap();
        let edge_overflow = ExtendOptions::new(0, u32::MAX - 5, 0, 0);
        assert_eq!(
            edge_overflow.extended_size(inner),
            Err(Error::GeometryOverflow)
        );
    }
}
