// Copyright (c) 2006, 2008 Edward Rosten
// All rights reserved.
//
// Redistribution and use in source and binary forms, with or without
// modification, are permitted provided that the following conditions
// are met:
//
//  *Redistributions of source code must retain the above copyright
//   notice, this list of conditions and the following disclaimer.
//
//  *Redistributions in binary form must reproduce the above copyright
//   notice, this list of conditions and the following disclaimer in the
//   documentation and/or other materials provided with the distribution.
//
//  *Neither the name of the University of Cambridge nor the names of
//   its contributors may be used to endorse or promote products derived
//   from this software without specific prior written permission.
//
// THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS
// "AS IS" AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT
// LIMITED TO, THE IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR
// A PARTICULAR PURPOSE ARE DISCLAIMED.  IN NO EVENT SHALL THE COPYRIGHT OWNER
// OR CONTRIBUTORS BE LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL,
// EXEMPLARY, OR CONSEQUENTIAL DAMAGES (INCLUDING, BUT NOT LIMITED TO,
// PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES; LOSS OF USE, DATA, OR
// PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND ON ANY THEORY OF
// LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT (INCLUDING
// NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE OF THIS
// SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.

// Ported from upstream/aom/third_party/fastfeat/fast_9.c.

#![forbid(unsafe_code)]

use crate::types::xy;

/// Checks whether a 16-bit circular mask contains at least 9 contiguous 1-bits.
#[inline]
fn has_contiguous_9(mask: u32) -> bool {
    let d = mask | (mask << 16);
    let d2 = d & (d >> 1);
    let d4 = d2 & (d2 >> 2);
    let d8 = d4 & (d4 >> 4);
    ((d8 & (d >> 8)) & 0xFFFF) != 0
}

/// Evaluates the FAST-9 corner predicate on a 16-pixel Bresenham ring around
/// `center` at threshold `b`.
///
/// Equivalent to the decision tree in upstream `fast_9.c`: true iff at least 9
/// contiguous ring pixels are strictly greater than `center + b` or strictly
/// less than `center - b` (with `> cb` taking precedence when `b < 0`, matching
/// the upstream branch order).
#[inline]
fn is_fast9_corner(center: i32, ring: &[u8; 16], b: i32) -> bool {
    let cb = center + b;
    let c_b = center - b;
    let r0 = ring[0] as i32;
    let r8 = ring[8] as i32;
    let r4 = ring[4] as i32;
    let r12 = ring[12] as i32;
    let may_bright = (r0 > cb || r8 > cb) && (r4 > cb || r12 > cb);
    let may_dark = (r0 < c_b || r8 < c_b) && (r4 < c_b || r12 < c_b);
    if !may_bright && !may_dark {
        return false;
    }
    let mut hi = 0u32;
    let mut lo = 0u32;
    for (k, &px) in ring.iter().enumerate() {
        let v = px as i32;
        if v > cb {
            hi |= 1u32 << k;
        } else if v < c_b {
            lo |= 1u32 << k;
        }
    }
    (may_bright && has_contiguous_9(hi)) || (may_dark && has_contiguous_9(lo))
}

#[inline]
fn load_ring(im: &[u8], x: usize, y: usize, stride: usize) -> [u8; 16] {
    let r_m3 = (y - 3) * stride;
    let r_m2 = (y - 2) * stride;
    let r_m1 = (y - 1) * stride;
    let r_0 = y * stride;
    let r_p1 = (y + 1) * stride;
    let r_p2 = (y + 2) * stride;
    let r_p3 = (y + 3) * stride;
    [
        im[r_p3 + x],
        im[r_p3 + x + 1],
        im[r_p2 + x + 2],
        im[r_p1 + x + 3],
        im[r_0 + x + 3],
        im[r_m1 + x + 3],
        im[r_m2 + x + 2],
        im[r_m3 + x + 1],
        im[r_m3 + x],
        im[r_m3 + x - 1],
        im[r_m2 + x - 2],
        im[r_m1 + x - 3],
        im[r_0 + x - 3],
        im[r_p1 + x - 3],
        im[r_p2 + x - 2],
        im[r_p3 + x - 1],
    ]
}

#[inline]
fn fast9_corner_score(center: i32, ring: &[u8; 16], bstart: i32) -> i32 {
    let mut bmin = bstart;
    let mut bmax = 255;
    let mut b = (bmax + bmin) / 2;
    loop {
        if is_fast9_corner(center, ring, b) {
            bmin = b;
        } else {
            bmax = b;
        }
        if bmin == bmax - 1 || bmin == bmax {
            return bmin;
        }
        b = (bmin + bmax) / 2;
    }
}

pub(crate) fn fast9_score(im: &[u8], stride: usize, corners: &[xy], b: i32) -> Option<Vec<i32>> {
    let mut scores = Vec::new();
    scores.try_reserve_exact(corners.len()).ok()?;
    for c in corners {
        let x = c.x as usize;
        let y = c.y as usize;
        let center = im[y * stride + x] as i32;
        let ring = load_ring(im, x, y, stride);
        scores.push(fast9_corner_score(center, &ring, b));
    }
    Some(scores)
}

pub(crate) fn fast9_detect(
    im: &[u8],
    xsize: usize,
    ysize: usize,
    stride: usize,
    b: i32,
) -> Option<Vec<xy>> {
    let mut ret_corners = Vec::new();
    ret_corners.try_reserve(512).ok()?;
    if xsize <= 6 || ysize <= 6 {
        return Some(ret_corners);
    }
    for y in 3..ysize - 3 {
        let r_m3 = (y - 3) * stride;
        let r_0 = y * stride;
        let r_p3 = (y + 3) * stride;
        for x in 3..xsize - 3 {
            let center = im[r_0 + x] as i32;
            let cb = center + b;
            let c_b = center - b;
            let r0 = im[r_p3 + x] as i32;
            let r8 = im[r_m3 + x] as i32;
            let may_bright0 = r0 > cb || r8 > cb;
            let may_dark0 = r0 < c_b || r8 < c_b;
            if !may_bright0 && !may_dark0 {
                continue;
            }
            let r4 = im[r_0 + x + 3] as i32;
            let r12 = im[r_0 + x - 3] as i32;
            let may_bright = may_bright0 && (r4 > cb || r12 > cb);
            let may_dark = may_dark0 && (r4 < c_b || r12 < c_b);
            if !may_bright && !may_dark {
                continue;
            }
            let ring = load_ring(im, x, y, stride);
            let mut hi = 0u32;
            let mut lo = 0u32;
            for (k, &px) in ring.iter().enumerate() {
                let v = px as i32;
                if v > cb {
                    hi |= 1u32 << k;
                } else if v < c_b {
                    lo |= 1u32 << k;
                }
            }
            if (may_bright && has_contiguous_9(hi)) || (may_dark && has_contiguous_9(lo)) {
                ret_corners.try_reserve(1).ok()?;
                ret_corners.push(xy {
                    x: x as i32,
                    y: y as i32,
                });
            }
        }
    }
    Some(ret_corners)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn brute_force_fast9(center: i32, ring: &[u8; 16], b: i32) -> bool {
        let cb = center + b;
        let c_b = center - b;
        for start in 0..16 {
            let mut all_hi = true;
            let mut all_lo = true;
            for off in 0..9 {
                let v = ring[(start + off) & 15] as i32;
                if v <= cb {
                    all_hi = false;
                }
                if v >= c_b {
                    all_lo = false;
                }
            }
            if all_hi || all_lo {
                return true;
            }
        }
        false
    }

    #[test]
    fn fast9_predicate_matches_bruteforce_all_16bit_masks() {
        // Test all 2^16 bright-only and dark-only patterns natively; sample under Miri.
        let center = 128;
        let b = 20;
        let step = if cfg!(miri) { 257usize } else { 1usize };
        for mask in (0u32..(1u32 << 16)).step_by(step) {
            let mut bright_ring = [128u8; 16];
            let mut dark_ring = [128u8; 16];
            for k in 0..16 {
                if (mask >> k) & 1 != 0 {
                    bright_ring[k] = 200;
                    dark_ring[k] = 50;
                }
            }
            assert_eq!(
                is_fast9_corner(center, &bright_ring, b),
                brute_force_fast9(center, &bright_ring, b)
            );
            assert_eq!(
                is_fast9_corner(center, &dark_ring, b),
                brute_force_fast9(center, &dark_ring, b)
            );
        }
    }

    #[test]
    fn fast9_detect_and_score_synthetic_corner() {
        let w = 24usize;
        let h = 24usize;
        let stride = 28usize;
        let mut img = vec![20u8; h * stride];
        // Bright square in bottom-right quadrant produces sharp corners.
        for y in 10..h {
            for x in 10..w {
                img[y * stride + x] = 220;
            }
        }
        let corners = fast9_detect(&img, w, h, stride, 18).unwrap();
        assert!(!corners.is_empty());
        let scores = fast9_score(&img, stride, &corners, 18).unwrap();
        assert_eq!(scores.len(), corners.len());
        for (&c, &s) in corners.iter().zip(scores.iter()) {
            assert!(c.x >= 3 && c.x < (w - 3) as i32);
            assert!(c.y >= 3 && c.y < (h - 3) as i32);
            assert!((18..=255).contains(&s));
        }
        // Small images below 7x7 yield zero corners.
        assert!(fast9_detect(&[0u8; 36], 6, 6, 6, 18).unwrap().is_empty());
    }
}
