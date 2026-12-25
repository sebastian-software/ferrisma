// Copyright 2019 Joe Drago. All rights reserved.
// SPDX-License-Identifier: BSD-2-Clause

// Ported from upstream/libavif/src/utils.c.

#![forbid(unsafe_code)]
#![warn(nonstandard_style, unused, clippy::all)]

use crate::types::{avifFraction, avifSignedFraction, avifUnsignedFraction};

fn gcd(a: i64, b: i64) -> i64 {
    let (mut a, mut b) = (a.abs(), b.abs());
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a
}

impl avifFraction {
    pub(crate) fn simplified(self) -> Self {
        let (n, d) = (i64::from(self.n), i64::from(self.d));
        let gcd = gcd(n, d);
        if gcd > 1 {
            Self {
                n: (n / gcd) as i32,
                d: (d / gcd) as i32,
            }
        } else {
            self
        }
    }

    /// Simplifies both fractions and gives them the same denominator. `None` if
    /// that overflows.
    pub(crate) fn with_common_denominator(self, other: Self) -> Option<(Self, Self)> {
        let (a, b) = (self.simplified(), other.simplified());
        if a.d == b.d {
            return Some((a, b));
        }
        let scaled = |f: Self, factor: i32| {
            Some(Self {
                n: f.n.checked_mul(factor)?,
                d: f.d.checked_mul(factor)?,
            })
        };
        Some((scaled(a, b.d)?, scaled(b, a.d)?))
    }

    /// `None` if the sum overflows.
    pub(crate) fn checked_add(self, other: Self) -> Option<Self> {
        let (a, b) = self.with_common_denominator(other)?;
        let n = a.n.checked_add(b.n)?;
        Some(Self { n, d: a.d }.simplified())
    }

    /// `None` if the difference overflows.
    pub(crate) fn checked_sub(self, other: Self) -> Option<Self> {
        let (a, b) = self.with_common_denominator(other)?;
        let n = a.n.checked_sub(b.n)?;
        Some(Self { n, d: a.d }.simplified())
    }
}

impl avifSignedFraction {
    /// Returns the closest fraction, or `None` if the value is out of range.
    pub(crate) fn from_f64(value: f64) -> Option<Self> {
        let (n, d) = closest_fraction(value.abs(), i32::MAX as u32)?;
        let n = n as i32;
        Some(Self {
            n: if value < 0.0 { -n } else { n },
            d,
        })
    }
}

impl avifUnsignedFraction {
    /// Returns the closest fraction, or `None` if the value is out of range.
    pub(crate) fn from_f64(value: f64) -> Option<Self> {
        let (n, d) = closest_fraction(value, u32::MAX)?;
        Some(Self { n, d })
    }
}

/// Finds the best numerator and denominator with continued fractions, see
/// <https://en.wikipedia.org/wiki/Continued_fraction>.
fn closest_fraction(value: f64, max_numerator: u32) -> Option<(u32, u32)> {
    // Most numbers converge in fewer than about 20 iterations. The golden ratio
    // is the worst case.
    const MAX_ITERATIONS: usize = 39;

    let max_numerator = f64::from(max_numerator);
    // This excludes NaN too.
    if !(0.0..=max_numerator).contains(&value) {
        return None;
    }
    // Keeps the numerator within `max_numerator`.
    let max_denominator = if value <= 1.0 {
        f64::from(u32::MAX)
    } else {
        (max_numerator / value).floor()
    };

    let mut denominator = 1;
    let mut previous_denominator = 0;
    let mut remainder = value - value.floor();
    for _ in 0..MAX_ITERATIONS {
        let exact_numerator = f64::from(denominator) * value;
        let numerator = exact_numerator.round() as u32;
        if exact_numerator == f64::from(numerator) {
            return Some((numerator, denominator));
        }
        remainder = 1.0 / remainder;
        let next_denominator =
            f64::from(previous_denominator) + remainder.floor() * f64::from(denominator);
        if next_denominator > max_denominator {
            return Some((numerator, denominator));
        }
        previous_denominator = denominator;
        denominator = next_denominator as u32;
        remainder -= remainder.floor();
    }
    let numerator = (f64::from(denominator) * value).round() as u32;
    Some((numerator, denominator))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fraction(n: i32, d: i32) -> avifFraction {
        avifFraction { n, d }
    }

    #[test]
    fn sums_are_simplified_and_refuse_to_overflow() {
        let sum = fraction(1, 6).checked_add(fraction(1, 3)).unwrap();
        assert_eq!((sum.n, sum.d), (1, 2));
        let difference = fraction(1, 6).checked_sub(fraction(2, 3)).unwrap();
        assert_eq!((difference.n, difference.d), (-1, 2));
        assert!(fraction(i32::MAX, 1).checked_add(fraction(1, 1)).is_none());
        assert!(fraction(i32::MIN, 1).checked_sub(fraction(1, 1)).is_none());
        assert!(fraction(1, i32::MAX).checked_add(fraction(1, 2)).is_none());
    }

    #[test]
    fn numbers_become_the_closest_fraction() {
        let signed = |value| avifSignedFraction::from_f64(value).map(|f| (f.n, f.d));
        assert_eq!(signed(-0.75), Some((-3, 4)));
        assert_eq!(signed(0.0), Some((0, 1)));
        assert_eq!(signed(f64::from(i32::MAX) + 1.0), None);
        assert_eq!(signed(f64::NAN), None);
        let unsigned = |value| avifUnsignedFraction::from_f64(value).map(|f| (f.n, f.d));
        assert_eq!(unsigned(1.0 / 3.0), Some((1, 3)));
        assert_eq!(unsigned(f64::from(u32::MAX)), Some((u32::MAX, 1)));
        assert_eq!(unsigned(-0.5), None);
    }
}
