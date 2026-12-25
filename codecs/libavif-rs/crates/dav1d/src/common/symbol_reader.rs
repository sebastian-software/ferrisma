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

//! The entropy decoder of `msac.c` with its state in locals.
//!
//! The functions of `msac.c` and their SIMD counterparts take a pointer to the
//! context, so every symbol loads and stores the window, the range and the bit
//! count. Reading the coefficients of a block is one long chain of symbols:
//! [`SymbolReader`] takes the state out of the context once, its methods inline
//! into the caller, and [`SymbolReader::finish`] stores it back.
//!
//! What limits the speed is how long a symbol waits for the previous one: for
//! the range and the window, and for the CDF if both use the same. So this is
//! scalar code. A comparison in vector registers costs a transfer in each
//! direction per symbol, and a store of the count next to a store of the
//! boundaries keeps the next load of the CDF from being served by the store
//! buffer.
//!
//! Every method that takes `&mut self` has to be inlined, closures in it as
//! well: one call by reference keeps the state in memory for the whole block.
//!
//! The values are those of the kernels in `simd/`, the bits below the valid
//! part of the window included: the refill is the same function.

use crate::simd::msac::refill;
use crate::types::MsacContext;

/// Adapts a CDF with `N` = 2 or 3 boundaries to `value`: the boundaries below
/// `value` move toward 32768, the others toward 0. `word` is the CDF as four
/// 16-bit lanes; the lane at `N` is the count. Both directions are computed for
/// all lanes, so that only the last step waits for `value`.
#[inline(always)]
fn adapt_word<const N: usize>(word: u64, value: u32) -> u64 {
    let ones: u64 = if N == 3 { 0x1_0001_0001 } else { 0x1_0001 };
    // The count is at most 32: its top bit decides whether it still grows.
    let count = word >> (16 * N);
    let base = word + (!(word >> 5) & 1 << (16 * N));
    let step = (count as usize >> 4) & 3;
    let rate = 4 + (N > 2) as usize + step;
    // The bits a lane keeps after a shift of the word.
    let lanes = LANES[N - 2][step];
    let up = base + ((ones * 32768).wrapping_sub(word) >> rate & lanes);
    let down = base - (word >> rate & lanes);
    up ^ ((up ^ down) & (!0 << (16 * value)))
}

/// `0xffff >> rate` in every lane below `N`, by `N` and the upper bits of the
/// count.
static LANES: [[u64; 4]; 2] = [
    [0x0fff_0fff, 0x07ff_07ff, 0x03ff_03ff, 0],
    [0x07ff_07ff_07ff, 0x03ff_03ff_03ff, 0x01ff_01ff_01ff, 0],
];

pub(crate) struct SymbolReader {
    context: *mut MsacContext,
    /// `dif`, `rng` and `cnt` of the context.
    window: u64,
    range: u32,
    count: u32,
    adapt: bool,
}

impl SymbolReader {
    /// Takes the state out of `context`, which is stale until `finish`.
    ///
    /// # Safety
    /// `context` is initialized (`dav1d_msac_init`), its buffer is readable,
    /// and both outlive the reader without another access through the context.
    #[inline(always)]
    pub(crate) unsafe fn new(context: *mut MsacContext) -> Self {
        // SAFETY: the context is live, as the caller guarantees.
        let state = unsafe { &*context };
        Self {
            context,
            window: state.dif as u64,
            range: state.rng,
            count: state.cnt as u32,
            adapt: state.allow_update_cdf != 0,
        }
    }

    /// Stores the state back.
    #[inline(always)]
    pub(crate) fn finish(self) {
        // SAFETY: the context is live, as the caller of `new` guarantees.
        let state = unsafe { &mut *self.context };
        state.dif = self.window as usize;
        state.rng = self.range;
        state.cnt = self.count as i32;
    }

    /// `ctx_norm`: `range` (never 0) becomes the range, shifted up to 16 bits.
    #[inline(always)]
    fn renormalize(&mut self, window: u64, range: u32) {
        // `bsr` needs a special case for 0, which the low bit removes without
        // changing the result.
        let bits = if cfg!(target_arch = "x86_64") {
            range | 1
        } else {
            range
        };
        let shift = bits.leading_zeros() ^ 16;
        self.window = window << shift;
        self.range = range << shift;
        let (count, below) = self.count.overflowing_sub(shift);
        self.count = count;
        if below {
            // SAFETY: the context and its buffer are live, as the caller of
            // `new` guarantees.
            (self.count, self.window) = unsafe { refill(self.context, self.count, self.window) };
        }
    }

    /// `dav1d_msac_decode_symbol_adapt4` for a CDF with `N` = 2 or 3 boundaries
    /// in one word. Without branches: which value comes is close to random.
    #[inline(always)]
    fn symbol<const N: usize>(&mut self, word: &mut u64) -> u32 {
        let code = (self.window >> 48) as u32;
        let scale = self.range >> 8;
        let bound =
            |i: usize| (scale * ((*word >> (16 * i + 6)) as u32 & 0x3ff) + 8 * (N - i) as u32) >> 1;
        let v0 = bound(0);
        let v1 = bound(1);
        let v2 = if N == 3 { bound(2) } else { 0 };
        let (below0, below1, below2) = (code < v0, code < v1, code < v2);
        // The interval `v..u`, a tree of selections.
        let (u_low, v_low) = if below0 { (v0, v1) } else { (self.range, v0) };
        let (u_high, v_high) = if below2 { (v2, 0) } else { (v1, v2) };
        let (u, v) = if below1 {
            (u_high, v_high)
        } else {
            (u_low, v_low)
        };
        self.renormalize(self.window - ((v as u64) << 48), u - v);
        let value = below0 as u32 + below1 as u32 + below2 as u32;
        if self.adapt {
            *word = adapt_word::<N>(*word, value);
        }
        value
    }

    /// `dav1d_msac_decode_symbol_adapt4(s, cdf, 2)`: one of three values.
    ///
    /// # Safety
    /// `cdf` points to a CDF of the tile that this reader decodes, which no
    /// other thread uses: decreasing boundaries, then the number of symbols it
    /// has adapted to.
    #[inline(always)]
    pub(crate) unsafe fn symbol3(&mut self, cdf: *mut [u16; 4]) -> u32 {
        // SAFETY: the four halfwords of the caller's CDF, which belongs to
        // this tile.
        let mut word = unsafe { cdf.cast::<u64>().read_unaligned() };
        let value = self.symbol::<2>(&mut word);
        // SAFETY: as above.
        unsafe { cdf.cast::<u64>().write_unaligned(word) };
        value
    }

    /// `dav1d_msac_decode_symbol_adapt4(s, cdf, 3)`: one of four values.
    ///
    /// # Safety
    /// `cdf` points to a CDF of the tile that this reader decodes, which no
    /// other thread uses: decreasing boundaries, then the number of symbols it
    /// has adapted to.
    #[inline(always)]
    pub(crate) unsafe fn symbol4(&mut self, cdf: *mut [u16; 4]) -> u32 {
        // SAFETY: the four halfwords of the caller's CDF, which belongs to
        // this tile.
        let mut word = unsafe { cdf.cast::<u64>().read_unaligned() };
        let value = self.symbol::<3>(&mut word);
        // SAFETY: as above.
        unsafe { cdf.cast::<u64>().write_unaligned(word) };
        value
    }

    /// `dav1d_msac_decode_hi_tok`: a token from 3 to 15.
    ///
    /// # Safety
    /// As `symbol4`.
    #[inline(always)]
    pub(crate) unsafe fn hi_tok(&mut self, cdf: *mut [u16; 4]) -> u32 {
        // SAFETY: the four halfwords of the caller's CDF, which belongs to
        // this tile.
        let mut word = unsafe { cdf.cast::<u64>().read_unaligned() };
        let mut token = 3;
        loop {
            let more = self.symbol::<3>(&mut word);
            token += more;
            if more < 3 || token == 15 {
                break;
            }
        }
        // SAFETY: as above.
        unsafe { cdf.cast::<u64>().write_unaligned(word) };
        token
    }

    /// The common part of the binary symbols: 1 below `v`, 0 from there on.
    #[inline(always)]
    fn bit(&mut self, v: u32) -> u32 {
        let bound = (v as u64) << 48;
        let below = self.window < bound;
        let (window, range) = if below {
            (self.window, v)
        } else {
            (self.window.wrapping_sub(bound), self.range.wrapping_sub(v))
        };
        self.renormalize(window, range);
        below as u32
    }

    /// `dav1d_msac_decode_bool_equi`
    #[inline(always)]
    pub(crate) fn bool_equi(&mut self) -> u32 {
        self.bit(((self.range >> 8) << 7) + 4)
    }

    /// `dav1d_msac_decode_bools`: `n` equiprobable bits.
    #[inline(always)]
    pub(crate) fn bools(&mut self, n: u32) -> u32 {
        let mut value = 0;
        for _ in 0..n {
            value = value << 1 | self.bool_equi();
        }
        value
    }

    /// `dav1d_msac_decode_bool_adapt`
    ///
    /// # Safety
    /// `cdf` points to a CDF of the tile that this reader decodes, which no
    /// other thread uses, with one boundary.
    #[inline(always)]
    pub(crate) unsafe fn bool_adapt(&mut self, cdf: *mut [u16; 2]) -> u32 {
        // SAFETY: the contract of this function.
        let [probability, adapted] = unsafe { &mut *cdf };
        let value = self.bit((((self.range >> 8) * (*probability as u32 >> 6)) >> 1) + 4);
        if self.adapt {
            let rate = 4 + (*adapted >> 4);
            if value != 0 {
                *probability += (32768 - *probability) >> rate;
            } else {
                *probability -= *probability >> rate;
            }
            *adapted += (*adapted < 32) as u16;
        }
        value
    }

    /// `read_golomb`
    #[inline(always)]
    pub(crate) fn golomb(&mut self) -> u32 {
        let value;
        // SAFETY: the context and its buffer are live, as the caller of `new`
        // guarantees.
        (self.window, self.range, self.count, value) =
            unsafe { read_golomb(self.context, self.window, self.range, self.count) };
        value
    }
}

/// Out of line, because it is rare; the state goes in and out as values.
///
/// # Safety
/// As `SymbolReader::new`; the other arguments are the state of that reader.
#[inline(never)]
unsafe fn read_golomb(
    context: *mut MsacContext,
    window: u64,
    range: u32,
    count: u32,
) -> (u64, u32, u32, u32) {
    let mut reader = SymbolReader {
        context,
        window,
        range,
        count,
        adapt: false,
    };
    let mut len = 0;
    while reader.bool_equi() == 0 && len < 32 {
        len += 1;
    }
    let mut value = 1u32;
    for _ in 0..len {
        value = (value << 1).wrapping_add(reader.bool_equi());
    }
    (
        reader.window,
        reader.range,
        reader.count,
        value.wrapping_sub(1),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::common::msac as c;
    use crate::simd::msac as kernels;

    fn random(seed: &mut u32) -> u32 {
        *seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        *seed >> 8
    }

    /// A CDF with `n` boundaries that has adapted to `count` symbols.
    fn random_cdf(n: usize, count: u16, seed: &mut u32) -> [u16; 4] {
        let mut bounds: Vec<u16> = (0..n).map(|_| (random(seed) % 32767 + 1) as u16).collect();
        bounds.sort_by(|a, b| b.cmp(a));
        let mut cdf = [0; 4];
        cdf[..n].copy_from_slice(&bounds);
        cdf[n] = count;
        cdf
    }

    /// Every method decodes what the C function and the kernel of the target
    /// decode from the same stream, and leaves the same CDF. The context equals
    /// the kernel's in every bit, also far behind the end of the buffer; the C
    /// function pads differently there and is compared up to the end.
    #[test]
    fn follows_the_c_functions_and_the_kernels() {
        const KINDS: usize = 6;
        let mut seed = 0x1234_5678;
        for round in 0..400 {
            let buffer: Vec<u8> = (0..random(&mut seed) as usize % 64 + 1)
                .map(|_| random(&mut seed) as u8)
                .collect();
            // Mostly single kinds of symbols, then all of them mixed.
            let only = (round % 8 < KINDS).then_some(round % 8);
            let mut cdfs = [[0u16; 4]; KINDS];
            for (kind, cdf) in cdfs.iter_mut().enumerate() {
                let count = (random(&mut seed) % 33) as u16;
                *cdf = random_cdf([2, 3, 3, 1, 0, 0][kind], count, &mut seed);
            }
            // SAFETY: a zeroed context is what `dav1d_msac_init` fills, and the
            // buffer and the CDFs outlive the contexts.
            unsafe {
                let mut context: MsacContext = core::mem::zeroed();
                c::dav1d_msac_init(
                    &mut context,
                    buffer.as_ptr(),
                    buffer.len(),
                    (round % 5 == 0) as i32,
                );
                let (mut by_c, mut by_kernel) = (context, context);
                let (mut c_cdfs, mut kernel_cdfs) = (cdfs, cdfs);
                for _ in 0..buffer.len() * 8 + 200 {
                    let kind = only.unwrap_or(random(&mut seed) as usize % KINDS);
                    let cdf = &raw mut cdfs[kind];
                    let mut reader = SymbolReader::new(&mut context);
                    let value = match kind {
                        0 => reader.symbol3(cdf),
                        1 => reader.symbol4(cdf),
                        2 => reader.hi_tok(cdf),
                        3 => reader.bool_adapt(cdf.cast()),
                        4 => reader.bools(3),
                        _ => reader.golomb(),
                    };
                    reader.finish();

                    let s = &raw mut by_kernel;
                    let cdf = kernel_cdfs[kind].as_mut_ptr();
                    let bit = || kernels::dav1d_msac_decode_bool_equi(s);
                    let expected = match kind {
                        0 => kernels::dav1d_msac_decode_symbol_adapt4(s, cdf, 2),
                        1 => kernels::dav1d_msac_decode_symbol_adapt4(s, cdf, 3),
                        2 => kernels::dav1d_msac_decode_hi_tok(s, cdf),
                        3 => kernels::dav1d_msac_decode_bool_adapt(s, cdf),
                        4 => bit() << 2 | bit() << 1 | bit(),
                        _ => golomb(bit),
                    };
                    assert_eq!(value, expected, "kind {kind}");
                    assert_eq!(
                        (context.buf_pos, context.dif, context.rng, context.cnt),
                        (
                            by_kernel.buf_pos,
                            by_kernel.dif,
                            by_kernel.rng,
                            by_kernel.cnt
                        ),
                        "kind {kind}"
                    );
                    // The kernels scribble on the unused lane of three values.
                    let used = [3, 4, 4, 2, 0, 0][kind];
                    assert_eq!(cdfs[kind][..used], kernel_cdfs[kind][..used], "kind {kind}");

                    if by_c.cnt < 0 {
                        continue;
                    }
                    let s = &raw mut by_c;
                    let cdf = c_cdfs[kind].as_mut_ptr();
                    let bit = || c::dav1d_msac_decode_bool_equi_c(s);
                    let expected = match kind {
                        0 => c::dav1d_msac_decode_symbol_adapt_c(s, cdf, 2),
                        1 => c::dav1d_msac_decode_symbol_adapt_c(s, cdf, 3),
                        2 => c::dav1d_msac_decode_hi_tok_c(s, cdf),
                        3 => c::dav1d_msac_decode_bool_adapt_c(s, cdf),
                        4 => bit() << 2 | bit() << 1 | bit(),
                        _ => golomb(bit),
                    };
                    assert_eq!((value, cdfs[kind]), (expected, c_cdfs[kind]), "kind {kind}");
                }
            }
        }
    }

    /// `read_golomb` of the original.
    fn golomb(bit: impl Fn() -> u32) -> u32 {
        let mut len = 0;
        while bit() == 0 && len < 32 {
            len += 1;
        }
        (0..len)
            .fold(1u32, |value, _| (value << 1).wrapping_add(bit()))
            .wrapping_sub(1)
    }
}
