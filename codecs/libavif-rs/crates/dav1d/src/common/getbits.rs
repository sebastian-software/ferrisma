/*
 * Copyright © 2018, VideoLAN and dav1d authors
 * Copyright © 2018, Two Orioles, LLC
 * All rights reserved.
 *
 * Redistribution and use in source and binary forms, with or without
 * modification, are permitted provided that the following conditions are met:
 *
 * 1. Redistributions of source code must retain the above copyright notice, this
 *    list of conditions and the following disclaimer.
 *
 * 2. Redistributions in binary form must reproduce the above copyright notice,
 *    this list of conditions and the following disclaimer in the documentation
 *    and/or other materials provided with the distribution.
 *
 * THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS" AND
 * ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE IMPLIED
 * WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
 * DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT OWNER OR CONTRIBUTORS BE LIABLE FOR
 * ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES
 * (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES;
 * LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND
 * ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT
 * (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE OF THIS
 * SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
 */

// Ported from upstream/dav1d/src/getbits.c and src/getbits.h.

#![forbid(unsafe_code)]

/// Slice-backed AV1 OBU bitstream reader.
#[derive(Copy, Clone)]
pub(crate) struct GetBits<'a> {
    data: &'a [u8],
    pos: usize,
    state: u64,
    bits_left: i32,
    error: bool,
}

#[inline]
fn ulog2(v: u32) -> i32 {
    31 ^ (v.leading_zeros() as i32)
}

#[inline]
fn inv_recenter(r: u32, v: u32) -> u32 {
    if v > (r << 1) {
        v
    } else if v & 1 == 0 {
        (v >> 1).wrapping_add(r)
    } else {
        r.wrapping_sub(v.wrapping_add(1) >> 1)
    }
}

impl<'a> GetBits<'a> {
    /// Initializes a reader over `data`. Matches upstream's non-empty contract.
    #[inline]
    pub(crate) fn new(data: &'a [u8]) -> Self {
        debug_assert!(!data.is_empty());
        Self {
            data,
            pos: 0,
            state: 0,
            bits_left: 0,
            error: false,
        }
    }

    #[inline]
    pub(crate) fn has_error(&self) -> bool {
        self.error
    }

    #[inline]
    pub(crate) fn state(&self) -> u64 {
        self.state
    }

    #[inline]
    pub(crate) fn bits_left(&self) -> i32 {
        self.bits_left
    }

    #[inline]
    pub(crate) fn pos(&self) -> usize {
        self.pos
    }

    #[inline]
    pub(crate) fn len(&self) -> usize {
        self.data.len()
    }

    #[inline]
    pub(crate) fn remaining(&self) -> &'a [u8] {
        &self.data[self.pos..]
    }

    /// Limits the unread tail to `len` bytes if enough bytes remain.
    #[inline]
    pub(crate) fn truncate_remaining(&mut self, len: usize) -> bool {
        let Some(end) = self.pos.checked_add(len) else {
            return false;
        };
        if end > self.data.len() {
            return false;
        }
        self.data = &self.data[..end];
        true
    }

    /// Advances the byte cursor to `pos` (used between concatenated OBUs).
    #[inline]
    pub(crate) fn seek(&mut self, pos: usize) {
        debug_assert!(pos <= self.data.len());
        self.pos = pos;
    }

    #[inline]
    pub(crate) fn bytealign(&mut self) {
        debug_assert!(self.bits_left <= 7);
        self.bits_left = 0;
        self.state = 0;
    }

    #[inline]
    fn refill(&mut self, n: i32) {
        debug_assert!(self.bits_left >= 0 && self.bits_left < 32);
        let mut state: u32 = 0;
        loop {
            if self.pos >= self.data.len() {
                self.error = true;
                if state != 0 {
                    break;
                }
                return;
            }
            let byte = self.data[self.pos];
            self.pos += 1;
            state = (state << 8) | (byte as u32);
            self.bits_left += 8;
            if n <= self.bits_left {
                break;
            }
        }
        self.state |= (state as u64) << (64 - self.bits_left);
    }

    pub(crate) fn get_bit(&mut self) -> u32 {
        if self.bits_left == 0 {
            if self.pos >= self.data.len() {
                self.error = true;
            } else {
                let state = self.data[self.pos] as u32;
                self.pos += 1;
                self.bits_left = 7;
                self.state = (state as u64) << 57;
                return state >> 7;
            }
        }
        let state = self.state;
        self.bits_left = self.bits_left.wrapping_sub(1);
        self.state = state << 1;
        (state >> 63) as u32
    }

    pub(crate) fn get_bits(&mut self, n: i32) -> u32 {
        debug_assert!(n > 0 && n <= 32);
        // Unsigned comparison intentionally skips `refill` once `bits_left` has
        // gone negative after hitting EOF, matching upstream's `refill` contract.
        if (n as u32) > (self.bits_left as u32) {
            self.refill(n);
        }
        let state = self.state;
        self.bits_left = self.bits_left.wrapping_sub(n);
        self.state = state << n;
        (state >> (64 - n)) as u32
    }

    pub(crate) fn get_sbits(&mut self, n: i32) -> i32 {
        debug_assert!(n > 0 && n <= 32);
        if (n as u32) > (self.bits_left as u32) {
            self.refill(n);
        }
        let state = self.state;
        self.bits_left = self.bits_left.wrapping_sub(n);
        self.state = state << n;
        ((state as i64) >> (64 - n)) as i32
    }

    pub(crate) fn get_uleb128(&mut self) -> u32 {
        let mut val: u64 = 0;
        let mut i: u32 = 0;
        let mut more: u32;
        loop {
            let v = self.get_bits(8);
            more = v & 0x80;
            val |= ((v & 0x7f) as u64) << i;
            i = i.wrapping_add(7);
            if !(more != 0 && i < 56) {
                break;
            }
        }
        if val > u32::MAX as u64 || more != 0 {
            self.error = true;
            return 0;
        }
        val as u32
    }

    pub(crate) fn get_uniform(&mut self, max: u32) -> u32 {
        debug_assert!(max > 1);
        let l = ulog2(max) + 1;
        debug_assert!(l > 1);
        let m = ((1u64 << l) - (max as u64)) as u32;
        let v = self.get_bits(l - 1);
        if v < m {
            v
        } else {
            (v << 1).wrapping_sub(m).wrapping_add(self.get_bit())
        }
    }

    pub(crate) fn get_vlc(&mut self) -> u32 {
        if self.get_bit() != 0 {
            return 0;
        }
        let mut n_bits: i32 = 0;
        loop {
            n_bits += 1;
            if n_bits == 32 {
                return u32::MAX;
            }
            if self.get_bit() != 0 {
                break;
            }
        }
        ((1u32 << n_bits) - 1).wrapping_add(self.get_bits(n_bits))
    }

    fn get_bits_subexp_u(&mut self, ref_0: u32, n: u32) -> u32 {
        let mut v: u32 = 0;
        let mut i: i32 = 0;
        loop {
            let b = if i != 0 { 3 + i - 1 } else { 3 };
            if n < v.wrapping_add(3u32.wrapping_mul(1u32 << b)) {
                v = v.wrapping_add(self.get_uniform(n.wrapping_sub(v).wrapping_add(1)));
                break;
            } else if self.get_bit() == 0 {
                v = v.wrapping_add(self.get_bits(b));
                break;
            } else {
                v = v.wrapping_add(1u32 << b);
                i += 1;
            }
        }
        if ref_0.wrapping_mul(2) <= n {
            inv_recenter(ref_0, v)
        } else {
            n.wrapping_sub(inv_recenter(n.wrapping_sub(ref_0), v))
        }
    }

    pub(crate) fn get_bits_subexp(&mut self, ref_0: i32, n: u32) -> i32 {
        let bias = 1i32 << n;
        self.get_bits_subexp_u(ref_0.wrapping_add(bias) as u32, 2u32 << n)
            .wrapping_sub(bias as u32) as i32
    }
}

#[inline]
pub(crate) fn dav1d_get_bit(c: &mut GetBits<'_>) -> u32 {
    c.get_bit()
}

#[inline]
pub(crate) fn dav1d_get_bits(c: &mut GetBits<'_>, n: i32) -> u32 {
    c.get_bits(n)
}

#[inline]
pub(crate) fn dav1d_get_sbits(c: &mut GetBits<'_>, n: i32) -> i32 {
    c.get_sbits(n)
}

#[inline]
pub(crate) fn dav1d_get_uleb128(c: &mut GetBits<'_>) -> u32 {
    c.get_uleb128()
}

#[inline]
pub(crate) fn dav1d_get_uniform(c: &mut GetBits<'_>, max: u32) -> u32 {
    c.get_uniform(max)
}

#[inline]
pub(crate) fn dav1d_get_vlc(c: &mut GetBits<'_>) -> u32 {
    c.get_vlc()
}

#[inline]
pub(crate) fn dav1d_get_bits_subexp(c: &mut GetBits<'_>, ref_0: i32, n: u32) -> i32 {
    c.get_bits_subexp(ref_0, n)
}

#[inline]
pub(crate) fn dav1d_bytealign_get_bits(c: &mut GetBits<'_>) {
    c.bytealign();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_bits_sbits_and_tracks_eof_without_panicking() {
        let data = [0b1011_0100, 0x80, 0x00, 0x00, 0x01];
        let mut gb = GetBits::new(&data);
        assert_eq!(gb.get_bit(), 1);
        assert_eq!(gb.get_bits(3), 0b011);
        assert_eq!(gb.get_sbits(4), 0b0100);
        assert_eq!(gb.get_sbits(32), i32::MIN + 1);
        assert!(!gb.has_error());

        // Reading past EOF sets error and returns zeros without panicking.
        assert_eq!(gb.get_bit(), 0);
        assert!(gb.has_error());
        assert_eq!(gb.get_bits(32), 0);
        assert_eq!(gb.get_sbits(32), 0);
    }

    #[test]
    fn decodes_uleb128_and_rejects_overflow() {
        let mut gb = GetBits::new(&[0x80, 0x01]);
        assert_eq!(gb.get_uleb128(), 128);
        assert!(!gb.has_error());

        // Value > u32::MAX (5 bytes with high bit set on top nibble).
        let mut gb = GetBits::new(&[0xff, 0xff, 0xff, 0xff, 0x10]);
        assert_eq!(gb.get_uleb128(), 0);
        assert!(gb.has_error());

        // Unterminated 8-byte ULEB128.
        let mut gb = GetBits::new(&[0x80; 8]);
        assert_eq!(gb.get_uleb128(), 0);
        assert!(gb.has_error());
    }

    #[test]
    fn decodes_uniform_vlc_and_subexp() {
        // Uniform with max=5 (l=3, m=3): 00 -> 0, 01 -> 1, 10 -> 2, 110 -> 3, 111 -> 4.
        let mut gb = GetBits::new(&[0b00_01_10_11, 0b0_111_0000]);
        assert_eq!(gb.get_uniform(5), 0);
        assert_eq!(gb.get_uniform(5), 1);
        assert_eq!(gb.get_uniform(5), 2);
        assert_eq!(gb.get_uniform(5), 3);
        assert_eq!(gb.get_uniform(5), 4);
        assert!(!gb.has_error());

        // VLC: 1 -> 0; 01_0 -> 1; 01_1 -> 2; 32 zeros -> u32::MAX.
        let mut gb = GetBits::new(&[0b1_010_011_0, 0, 0, 0, 0]);
        assert_eq!(gb.get_vlc(), 0);
        assert_eq!(gb.get_vlc(), 1);
        assert_eq!(gb.get_vlc(), 2);
        assert_eq!(gb.get_vlc(), u32::MAX);

        // Subexp centered at ref=0 with n=6 (range -64..=64): bit 0 + 3 bits = 0 -> ref.
        let mut gb = GetBits::new(&[0b0_000_0000]);
        assert_eq!(gb.get_bits_subexp(0, 6), 0);
        assert!(!gb.has_error());
    }
}
