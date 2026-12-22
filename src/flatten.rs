//! Opt-in alpha flattening (`source-over` compositing onto an explicit opaque
//! sRGB background color) in linear light (ADR-0054).
//!
//! Runs after resampling and post-downscale sharpening and immediately before
//! final SDR sRGB output quantization, producing opaque output samples without
//! allocating extra frame buffers (`O(1)` in-place / fused per pixel).

use std::fmt;

use crate::error::Error;
use crate::pipeline::{ProcessingError, ProcessingErrorKind};
use crate::working_color::decode_srgb;

/// Opt-in alpha flattening configuration: composites transparent and
/// semi-transparent pixels onto an explicit opaque sRGB background color using
/// linear-light Porter-Duff `source-over` ([ADR-0054](https://github.com/sebastian-software/ferrisma/blob/main/docs/adr/0054-alpha-flattening.md)).
///
/// Off by default (`None` on [`TransformOptions`](crate::pipeline::TransformOptions)
/// and [`Recipe`](crate::recipe::Recipe)), preserving alpha channels and
/// failing closed with [`RefusalReason::UnsupportedOutputAlpha`](crate::pipeline::RefusalReason::UnsupportedOutputAlpha)
/// when targeting no-alpha outputs such as JPEG.
///
/// When enabled:
/// - **SDR opaque inputs** (no alpha channel) are a strict no-op (pass through
///   unchanged, leaving output format layout identical to `flatten: None`).
/// - **Transparent inputs** are composited in linear-light sRGB after resizing
///   and post-downscale sharpening (`c_out = c_premul + bg_linear * (1 - a)`
///   with `a_out = 1.0`), emitting opaque output samples across every output
///   format (including JPEG). `GrayAlpha` inputs flattened onto an achromatic
///   background (`r == g == b`) emit 1-channel `ColorType::Grayscale` in PNG
///   (including after neutral HDR tone mapping or standard TRC gray ICC
///   conversion), while chromatic backgrounds promote to RGB.
/// - **Any HDR input (opaque or transparent) under
///   [`HdrPolicy::Preserve`](crate::pipeline::HdrPolicy::Preserve)** fails
///   closed with [`RefusalReason::HdrTransfer`](crate::pipeline::RefusalReason::HdrTransfer)
///   rather than mixing SDR sRGB background semantics into PQ/HLG optical
///   light (except when [`NativeYuvPolicy::GammaDomainStrict`](crate::pipeline::NativeYuvPolicy::GammaDomainStrict)
///   is also active on an AVIF input, in which case
///   [`RefusalReason::NativeYuvPrecondition`](crate::pipeline::RefusalReason::NativeYuvPrecondition)
///   takes precedence). Use [`HdrPolicy::ToneMapToSdr`](crate::pipeline::HdrPolicy::ToneMapToSdr)
///   to tone-map into SDR linear sRGB before flattening.
///
/// ```
/// use ferrisma::pipeline::{FlattenOptions, OutputGeometry, TransformOptions};
///
/// let white = FlattenOptions::white();
/// assert_eq!(white.to_rgb(), [255, 255, 255]);
/// assert_eq!(FlattenOptions::from_hex("#fff").unwrap(), white);
/// assert_eq!(FlattenOptions::from_hex("1a2b3c").unwrap(), FlattenOptions::rgb(0x1a, 0x2b, 0x3c));
///
/// let options = TransformOptions::new(OutputGeometry::Exact { width: 800, height: 600 })
///     .with_flatten(Some(white));
/// assert_eq!(options.flatten(), Some(white));
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[non_exhaustive]
pub struct FlattenOptions {
    r: u8,
    g: u8,
    b: u8,
}

impl FlattenOptions {
    /// Construct an opaque sRGB8 background color from `(r, g, b)` channels.
    #[must_use]
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }

    /// Opaque white (`#ffffff`, `rgb(255, 255, 255)`).
    #[must_use]
    pub const fn white() -> Self {
        Self::rgb(255, 255, 255)
    }

    /// Opaque black (`#000000`, `rgb(0, 0, 0)`).
    #[must_use]
    pub const fn black() -> Self {
        Self::rgb(0, 0, 0)
    }

    /// Parse an opaque hex sRGB background color (`#RGB`, `RGB`, `#RRGGBB`, or
    /// `RRGGBB`, case-insensitive ASCII hex without surrounding whitespace).
    ///
    /// # Errors
    /// Returns [`ProcessingErrorKind::InvalidOptions`] for any malformed,
    /// empty, alpha-bearing (`#RGBA`/`#RRGGBBAA`), or out-of-range string.
    pub fn from_hex(hex: &str) -> Result<Self, ProcessingError> {
        let digits = hex.strip_prefix('#').unwrap_or(hex);
        let bytes = digits.as_bytes();
        let invalid = || {
            ProcessingError::new(
                ProcessingErrorKind::InvalidOptions,
                format!(
                    "invalid flatten hex color {hex:?}: expected #RGB, RGB, #RRGGBB, or RRGGBB"
                ),
            )
        };
        match bytes.len() {
            3 => {
                let r = hex_nibble(bytes[0]).ok_or_else(invalid)?;
                let g = hex_nibble(bytes[1]).ok_or_else(invalid)?;
                let b = hex_nibble(bytes[2]).ok_or_else(invalid)?;
                Ok(Self::rgb(r * 17, g * 17, b * 17))
            }
            6 => {
                let r = hex_byte(bytes[0], bytes[1]).ok_or_else(invalid)?;
                let g = hex_byte(bytes[2], bytes[3]).ok_or_else(invalid)?;
                let b = hex_byte(bytes[4], bytes[5]).ok_or_else(invalid)?;
                Ok(Self::rgb(r, g, b))
            }
            _ => Err(invalid()),
        }
    }

    /// Parse a CLI `--flatten=<color>` value: `"white"`, `"black"`, or any
    /// [`Self::from_hex`] color (`#RGB`, `RGB`, `#RRGGBB`, `RRGGBB`).
    pub(crate) fn parse_cli_color(value: &str) -> Result<Self, ProcessingError> {
        match value {
            "white" => Ok(Self::white()),
            "black" => Ok(Self::black()),
            _ => Self::from_hex(value).map_err(|_| {
                ProcessingError::new(
                    ProcessingErrorKind::InvalidOptions,
                    format!(
                        "invalid flatten color {value:?}: expected white, black, #RGB, RGB, #RRGGBB, or RRGGBB"
                    ),
                )
            }),
        }
    }

    /// Red sRGB8 channel (`0..=255`).
    #[must_use]
    pub const fn r(&self) -> u8 {
        self.r
    }

    /// The same background color with another [`Self::r`].
    #[must_use]
    pub const fn with_r(mut self, r: u8) -> Self {
        self.r = r;
        self
    }

    /// Green sRGB8 channel (`0..=255`).
    #[must_use]
    pub const fn g(&self) -> u8 {
        self.g
    }

    /// The same background color with another [`Self::g`].
    #[must_use]
    pub const fn with_g(mut self, g: u8) -> Self {
        self.g = g;
        self
    }

    /// Blue sRGB8 channel (`0..=255`).
    #[must_use]
    pub const fn b(&self) -> u8 {
        self.b
    }

    /// The same background color with another [`Self::b`].
    #[must_use]
    pub const fn with_b(mut self, b: u8) -> Self {
        self.b = b;
        self
    }

    /// Opaque sRGB8 channels as `[r, g, b]`.
    #[must_use]
    pub const fn to_rgb(&self) -> [u8; 3] {
        [self.r, self.g, self.b]
    }

    /// The same value with another `(r, g, b)` sRGB8 background color.
    #[must_use]
    pub const fn with_rgb(mut self, r: u8, g: u8, b: u8) -> Self {
        self.r = r;
        self.g = g;
        self.b = b;
        self
    }

    /// True when the background color is neutral gray (`r == g && g == b`), so
    /// flattening a `GrayAlpha` image preserves grayscale without promoting to
    /// chromatic RGB.
    #[must_use]
    pub const fn is_achromatic(self) -> bool {
        self.r == self.g && self.g == self.b
    }

    /// Convert the sRGB8 background color to linear-light sRGB `[0.0, 1.0]` in
    /// exact `f64` precision using Ferrisma's piecewise sRGB EOTF.
    #[inline]
    pub(crate) fn linear_rgb_f64(self) -> [f64; 3] {
        [
            decode_srgb(f64::from(self.r) / 255.0),
            decode_srgb(f64::from(self.g) / 255.0),
            decode_srgb(f64::from(self.b) / 255.0),
        ]
    }
}

impl Default for FlattenOptions {
    /// Opaque white (`#ffffff`).
    fn default() -> Self {
        Self::white()
    }
}

impl fmt::Display for FlattenOptions {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "#{:02x}{:02x}{:02x}", self.r, self.g, self.b)
    }
}

#[inline]
const fn hex_nibble(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

#[inline]
const fn hex_byte(hi: u8, lo: u8) -> Option<u8> {
    match (hex_nibble(hi), hex_nibble(lo)) {
        (Some(h), Some(l)) => Some((h << 4) | l),
        _ => None,
    }
}

/// Composite one premultiplied linear-light `f64` RGBA pixel over linear sRGB
/// `bg` using Porter-Duff `source-over` (`c_out = c_premul + bg * (1 - a)`).
///
/// Alpha is clamped to `[0.0, 1.0]` first (ADR-0014):
/// - `a <= 0.0` (including negative Lanczos3 alpha lobes) emits pure `bg`,
///   preventing ringing from darkening or discoloring transparent background
///   areas.
/// - `a >= 1.0` emits `acc[0..3]` verbatim (`1 - a == 0`), matching the opaque
///   path identically.
#[inline]
pub(crate) fn composite_premultiplied_f64(acc: [f64; 4], bg: [f64; 3]) -> Result<[f64; 3], Error> {
    if acc.iter().any(|sample| !sample.is_finite()) {
        return Err(Error::NonFinitePixelSample);
    }
    let alpha = acc[3].clamp(0.0, 1.0);
    if alpha <= 0.0 {
        return Ok(bg);
    }
    let inv_alpha = 1.0 - alpha;
    Ok([
        acc[0] + bg[0] * inv_alpha,
        acc[1] + bg[1] * inv_alpha,
        acc[2] + bg[2] * inv_alpha,
    ])
}

/// Composite one premultiplied linear-light `f32` RGBA pixel over exact `f64`
/// linear sRGB `bg`, returning the flattened opaque linear-light `f32` RGB.
#[inline]
pub(crate) fn composite_premultiplied_f32_to_f32(
    pixel: [f32; 4],
    bg: [f64; 3],
) -> Result<[f32; 3], Error> {
    if pixel.iter().any(|sample| !sample.is_finite()) {
        return Err(Error::NonFinitePixelSample);
    }
    let alpha = f64::from(pixel[3]).clamp(0.0, 1.0);
    if alpha <= 0.0 {
        #[allow(clippy::cast_possible_truncation)]
        return Ok([bg[0] as f32, bg[1] as f32, bg[2] as f32]);
    }
    let inv_alpha = 1.0 - alpha;
    #[allow(clippy::cast_possible_truncation)]
    Ok([
        (f64::from(pixel[0]) + bg[0] * inv_alpha) as f32,
        (f64::from(pixel[1]) + bg[1] * inv_alpha) as f32,
        (f64::from(pixel[2]) + bg[2] * inv_alpha) as f32,
    ])
}

/// Composite an entire premultiplied linear-light `f32` RGBA row in place over
/// `options`, producing opaque `[r, g, b, 1.0]` linear-light samples.
pub(crate) fn flatten_linear_row_f32_in_place(
    row: &mut [f32],
    options: FlattenOptions,
) -> Result<(), Error> {
    let bg = options.linear_rgb_f64();
    for pixel in row.as_chunks_mut::<4>().0 {
        let rgb = composite_premultiplied_f32_to_f32(*pixel, bg)?;
        *pixel = [rgb[0], rgb[1], rgb[2], 1.0];
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::working_color::{encode_linear_srgb, encode_linear_srgb8};

    #[test]
    fn hex_and_cli_parsing_accept_valid_and_reject_invalid_inputs() {
        assert_eq!(FlattenOptions::white(), FlattenOptions::rgb(255, 255, 255));
        assert_eq!(FlattenOptions::black(), FlattenOptions::rgb(0, 0, 0));
        assert_eq!(FlattenOptions::default(), FlattenOptions::white());
        assert_eq!(FlattenOptions::white().to_string(), "#ffffff");
        assert_eq!(FlattenOptions::black().to_string(), "#000000");
        assert_eq!(FlattenOptions::rgb(0x0a, 0xbc, 0x05).to_string(), "#0abc05");

        assert_eq!(
            FlattenOptions::from_hex("#fff").unwrap(),
            FlattenOptions::white()
        );
        assert_eq!(
            FlattenOptions::from_hex("000").unwrap(),
            FlattenOptions::black()
        );
        assert_eq!(
            FlattenOptions::from_hex("#aB3").unwrap(),
            FlattenOptions::rgb(0xaa, 0xbb, 0x33)
        );
        assert_eq!(
            FlattenOptions::from_hex("#1a2B3c").unwrap(),
            FlattenOptions::rgb(0x1a, 0x2b, 0x3c)
        );
        assert_eq!(
            FlattenOptions::from_hex("deadbe").unwrap(),
            FlattenOptions::rgb(0xde, 0xad, 0xbe)
        );

        assert_eq!(
            FlattenOptions::parse_cli_color("white").unwrap(),
            FlattenOptions::white()
        );
        assert_eq!(
            FlattenOptions::parse_cli_color("black").unwrap(),
            FlattenOptions::black()
        );
        assert_eq!(
            FlattenOptions::parse_cli_color("#123456").unwrap(),
            FlattenOptions::rgb(0x12, 0x34, 0x56)
        );

        for bad in [
            "",
            "#",
            "#ff",
            "#ffff",
            "#fffff",
            "#fffffff",
            "#ffffffff",
            "#gggggg",
            " #fff",
            "#fff ",
            "##fff",
            "red",
            "WHITE",
            "rgb(255,0,0)",
        ] {
            let err = FlattenOptions::from_hex(bad).unwrap_err();
            assert_eq!(
                err.kind(),
                ProcessingErrorKind::InvalidOptions,
                "from_hex({bad:?})"
            );
            let cli_err = FlattenOptions::parse_cli_color(bad).unwrap_err();
            assert_eq!(
                cli_err.kind(),
                ProcessingErrorKind::InvalidOptions,
                "parse_cli_color({bad:?})"
            );
        }
        assert!(FlattenOptions::from_hex("white").is_err());
        assert!(FlattenOptions::from_hex("black").is_err());
    }

    #[test]
    fn builders_getters_and_achromatic_classification() {
        let color = FlattenOptions::black().with_r(10).with_g(20).with_b(30);
        assert_eq!((color.r(), color.g(), color.b()), (10, 20, 30));
        assert_eq!(color.to_rgb(), [10, 20, 30]);
        assert!(!color.is_achromatic());

        let gray = color.with_rgb(128, 128, 128);
        assert!(gray.is_achromatic());
        assert!(FlattenOptions::white().is_achromatic());
        assert!(FlattenOptions::black().is_achromatic());
    }

    #[test]
    fn linear_light_source_over_fifty_percent_white_over_black_is_188() {
        // 50% white (premul linear [0.5, 0.5, 0.5, 0.5]) over black -> linear 0.5 -> sRGB8 188.
        let bg_black = FlattenOptions::black().linear_rgb_f64();
        let out_f64 = composite_premultiplied_f64([0.5, 0.5, 0.5, 0.5], bg_black).unwrap();
        let out_f32 = composite_premultiplied_f32_to_f32([0.5, 0.5, 0.5, 0.5], bg_black).unwrap();
        for c in 0..3 {
            assert_eq!(encode_linear_srgb8(out_f64[c]).unwrap(), 188);
            assert_eq!(encode_linear_srgb8(f64::from(out_f32[c])).unwrap(), 188);
        }

        // 50% black (premul linear [0.0, 0.0, 0.0, 0.5]) over white -> linear 0.5 -> sRGB8 188.
        let bg_white = FlattenOptions::white().linear_rgb_f64();
        let out_f64 = composite_premultiplied_f64([0.0, 0.0, 0.0, 0.5], bg_white).unwrap();
        let out_f32 = composite_premultiplied_f32_to_f32([0.0, 0.0, 0.0, 0.5], bg_white).unwrap();
        for c in 0..3 {
            assert_eq!(encode_linear_srgb8(out_f64[c]).unwrap(), 188);
            assert_eq!(encode_linear_srgb8(f64::from(out_f32[c])).unwrap(), 188);
        }
    }

    #[test]
    fn every_srgb8_background_round_trips_exactly_at_8bit_and_16bit() {
        for code in 0..=255_u8 {
            let bg = FlattenOptions::rgb(code, code, code).linear_rgb_f64();
            let f64_out = composite_premultiplied_f64([0.0, 0.0, 0.0, 0.0], bg).unwrap();
            let f32_out = composite_premultiplied_f32_to_f32([0.0, 0.0, 0.0, 0.0], bg).unwrap();
            assert_eq!(encode_linear_srgb8(f64_out[0]).unwrap(), code);
            assert_eq!(encode_linear_srgb8(f64::from(f32_out[0])).unwrap(), code);
            let expected_16 = u16::from(code) * 257;
            assert_eq!(encode_linear_srgb(f64_out[0], 65535).unwrap(), expected_16);
            assert_eq!(
                encode_linear_srgb(f64::from(f32_out[0]), 65535).unwrap(),
                expected_16
            );
        }
    }

    #[test]
    fn negative_and_overshoot_alpha_clamping_and_non_finite_rejection() {
        let bg = FlattenOptions::rgb(100, 150, 200).linear_rgb_f64();
        // Negative alpha lobe from Lanczos3 emits pure background without ringing subtraction.
        let neg = composite_premultiplied_f64([-0.05, -0.05, -0.05, -0.05], bg).unwrap();
        assert_eq!(neg, bg);
        // Alpha > 1.0 overshoot emits premul color unchanged (1 - clamp(a) == 0).
        let over = composite_premultiplied_f64([0.8, 0.4, 0.2, 1.1], bg).unwrap();
        assert_eq!(over, [0.8, 0.4, 0.2]);
        // Non-finite samples fail closed.
        assert_eq!(
            composite_premultiplied_f64([f64::NAN, 0.0, 0.0, 0.5], bg),
            Err(Error::NonFinitePixelSample)
        );
        assert_eq!(
            composite_premultiplied_f32_to_f32([0.0, 0.0, 0.0, f32::INFINITY], bg),
            Err(Error::NonFinitePixelSample)
        );
    }
}
