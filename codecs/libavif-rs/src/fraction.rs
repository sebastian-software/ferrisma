// Copyright 2019 Joe Drago. All rights reserved.
// SPDX-License-Identifier: BSD-2-Clause

// Ported from upstream/libavif/src/utils.c.

#![forbid(unsafe_code)]
#![warn(nonstandard_style, unused, clippy::all)]

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Fraction {
    pub n: i32,
    pub d: i32,
}

fn gcd(a: i64, b: i64) -> i64 {
    let (mut a, mut b) = (a.abs(), b.abs());
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a
}

impl Fraction {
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

#[cfg(test)]
mod tests {
    use super::*;

    fn fraction(n: i32, d: i32) -> Fraction {
        Fraction { n, d }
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
}
