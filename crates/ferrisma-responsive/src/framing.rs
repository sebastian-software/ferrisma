//! Resolve normalized inputs against the upright image once for all output widths.

use crate::{Request, Result};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Crop {
    pub left: u32,
    pub top: u32,
    pub width: u32,
    pub height: u32,
}

/// Required square, expressed as a center and a fraction of the shorter edge.
#[derive(Clone, Copy, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Core {
    pub x: f64,
    pub y: f64,
    pub size: f64,
}

/// Preferred rectangle, expressed as a normalized origin and dimensions.
#[derive(Clone, Copy, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Frame {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl Core {
    fn pixels(self, width: u32, height: u32) -> Result<Crop> {
        let half = self.size * f64::from(width.min(height)) / 2.0;
        let x = self.x * f64::from(width);
        let y = self.y * f64::from(height);
        let left = (x - half).floor();
        let top = (y - half).floor();
        let right = (x + half).ceil();
        let bottom = (y + half).ceil();
        if !half.is_finite()
            || half <= 0.0
            || !x.is_finite()
            || !y.is_finite()
            || left < 0.0
            || top < 0.0
            || right > f64::from(width)
            || bottom > f64::from(height)
            || right <= left
            || bottom <= top
        {
            return Err("core must lie inside the image".into());
        }
        Ok(Crop {
            left: left as u32,
            top: top as u32,
            width: (right - left) as u32,
            height: (bottom - top) as u32,
        })
    }
}

impl Frame {
    fn pixels(self, width: u32, height: u32) -> Result<Crop> {
        if !(self.x >= 0.0
            && self.y >= 0.0
            && self.width > 0.0
            && self.height > 0.0
            && self.x + self.width <= 1.0
            && self.y + self.height <= 1.0)
        {
            return Err("frame must lie inside the image".into());
        }
        Ok(Crop {
            left: (self.x * f64::from(width)).floor() as u32,
            top: (self.y * f64::from(height)).floor() as u32,
            width: (self.width * f64::from(width)).ceil() as u32,
            height: (self.height * f64::from(height)).ceil() as u32,
        })
    }
}

fn gcd(mut a: u32, mut b: u32) -> u32 {
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a
}

// Legal origins include the complete subject and stay inside the source.
fn origin(source: u32, length: u32, desired: (u32, u32), required: Option<(u32, u32)>) -> u32 {
    let (lo, hi) = required.map_or((0, source - length), |(start, size)| {
        (
            (start + size).saturating_sub(length),
            start.min(source - length),
        )
    });
    let (start, size) = desired;
    (2 * start + size)
        .saturating_sub(length)
        .div_ceil(2)
        .clamp(lo, hi)
}

impl Request {
    /// Resolve against metadata dimensions after orientation, before encoding.
    pub fn resolve_crop(&self, width: u32, height: u32) -> Result<Crop> {
        if width == 0
            || height == 0
            || u64::from(width) * u64::from(height) > crate::MAX_INPUT_PIXELS
        {
            return Err("invalid source dimensions".into());
        }
        if let Some(crop) = self.crop {
            if self.ratio.is_some()
                || self.core.is_some()
                || self.frame.is_some()
                || self.margin.is_some()
            {
                return Err("explicit crop cannot be combined with framing options".into());
            }
            if crop.width == 0
                || crop.height == 0
                || crop.width > width
                || crop.height > height
                || crop.left > width - crop.width
                || crop.top > height - crop.height
            {
                return Err("crop must lie inside the image".into());
            }
            return Ok(crop);
        }
        let [rw, rh] = self.ratio.unwrap_or([width, height]);
        let margin = self.margin.unwrap_or(0.15);
        if rw == 0 || rh == 0 || !(0.0..0.5).contains(&margin) {
            return Err("expected a positive ratio and margin in [0, 0.5)".into());
        }
        let factor = gcd(rw, rh);
        let (rw, rh) = (rw / factor, rh / factor);
        let core = self.core.map(|c| c.pixels(width, height)).transpose()?;
        let frame = self.frame.map(|f| f.pixels(width, height)).transpose()?;
        let min = core.map_or(1, |c| c.width.div_ceil(rw).max(c.height.div_ceil(rh)));
        let max = (width / rw).min(height / rh);
        if min > max {
            return Err(
                "ratio cannot fit inside the source while preserving the complete core".into(),
            );
        }
        let desired = frame.or(core).unwrap_or(Crop {
            left: 0,
            top: 0,
            width,
            height,
        });
        let fill = if frame.is_none() {
            1.0 - 2.0 * margin
        } else {
            1.0
        };
        let scale = (f64::from(desired.width) / fill / f64::from(rw))
            .max(f64::from(desired.height) / fill / f64::from(rh))
            .ceil() as u32;
        let scale = scale.clamp(min, max);
        let (w, h) = (scale * rw, scale * rh);
        Ok(Crop {
            left: origin(
                width,
                w,
                (desired.left, desired.width),
                core.map(|c| (c.left, c.width)),
            ),
            top: origin(
                height,
                h,
                (desired.top, desired.height),
                core.map(|c| (c.top, c.height)),
            ),
            width: w,
            height: h,
        })
    }
}
