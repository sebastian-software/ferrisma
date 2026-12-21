//! 2-pass optimal canonical Huffman table builder with ITU-T.81 Annex K.2
//! 16-bit code-length limiting (zero heap allocations).

/// Canonical Huffman table ready for `DHT` emission and fast symbol encoding.
#[derive(Clone, Debug)]
pub struct HuffmanTable {
    /// `bits[1..=16]`: number of symbols of length `i` bits (`bits[0]` unused).
    pub bits: [u8; 17],
    /// Symbols ordered by increasing code length, then ascending symbol value
    /// (active prefix `0..huffval_len`).
    huffval: [u8; 256],
    huffval_len: usize,
    /// Bit code (right-aligned) for each symbol `0..256`.
    pub codes: [u16; 256],
    /// Code length in bits (`0` if symbol absent, `1..=16` otherwise).
    pub sizes: [u8; 256],
}

impl HuffmanTable {
    /// Active ordered symbol slice (`0..=256` bytes) for `DHT` emission.
    #[must_use]
    pub fn huffval(&self) -> &[u8] {
        &self.huffval[..self.huffval_len]
    }

    /// Build an optimal 16-bit-limited canonical JPEG Huffman table from symbol
    /// frequency counts `freq[0..256]` (ITU-T.81 Annex K.2, Figures K.1–K.3).
    ///
    /// Preserves the full intermediate tree depth up to 256 (exact upper bound
    /// for 257 leaves) before running the Figure K.3 16-bit reduction, never
    /// allocates on the heap, and never assigns the all-1s codeword to any
    /// valid symbol (reserves dummy symbol `256` with frequency 1).
    #[must_use]
    #[allow(
        clippy::too_many_lines,
        reason = "ITU-T.81 Annex K.2 tree build, 16-bit limit, and canonical code assignment"
    )]
    pub fn from_frequencies(freq: &[u64; 256]) -> Self {
        let mut counts = [0u64; 257];
        counts[..256].copy_from_slice(freq);
        // Reserve pseudo-symbol 256 so no real symbol gets an all-1s codeword.
        counts[256] = 1;

        let mut codesize = [0u32; 257];
        let mut others = [-1i32; 257];

        // ITU-T.81 Figure K.1: repeated minimum-pair merge.
        loop {
            let mut c1: Option<usize> = None;
            let mut v1 = u64::MAX;
            for (i, &c) in counts.iter().enumerate() {
                if c > 0 && c <= v1 {
                    v1 = c;
                    c1 = Some(i);
                }
            }
            let Some(i1) = c1 else {
                break;
            };

            let mut c2: Option<usize> = None;
            let mut v2 = u64::MAX;
            for (i, &c) in counts.iter().enumerate() {
                if c > 0 && i != i1 && c <= v2 {
                    v2 = c;
                    c2 = Some(i);
                }
            }
            let Some(i2) = c2 else {
                break;
            };

            counts[i1] = counts[i1].saturating_add(counts[i2]);
            counts[i2] = 0;

            let mut cur = i1;
            codesize[cur] += 1;
            while others[cur] >= 0 {
                cur = usize::try_from(others[cur]).unwrap_or(0);
                codesize[cur] += 1;
            }
            others[cur] = i32::try_from(i2).unwrap_or(-1);

            let mut cur2 = i2;
            codesize[cur2] += 1;
            while others[cur2] >= 0 {
                cur2 = usize::try_from(others[cur2]).unwrap_or(0);
                codesize[cur2] += 1;
            }
        }

        // ITU-T.81 Figure K.2: count symbols per bit length without clamping.
        // A binary tree with at most 257 leaves has height at most 256, so
        // every leaf depth fits strictly in `1..=256` and the deepest level
        // always has an even leaf count (required by Figure K.3).
        let mut bits = [0u32; 257];
        let mut max_depth = 0usize;
        for &sz in &codesize {
            if sz > 0 {
                let idx = usize::try_from(sz).unwrap_or(256);
                debug_assert!(idx <= 256);
                bits[idx] += 1;
                max_depth = max_depth.max(idx);
            }
        }

        // ITU-T.81 Figure K.3: adjust tree so maximum code length is <= 16.
        for i in (17..=max_depth).rev() {
            while bits[i] > 0 {
                let mut j = i - 2;
                while j > 0 && bits[j] == 0 {
                    j -= 1;
                }
                bits[i] -= 2;
                bits[i - 1] += 1;
                bits[j + 1] += 2;
                bits[j] -= 1;
            }
        }

        // Remove the single longest codeword reserved for dummy symbol 256.
        let mut max_len = 16;
        while max_len > 0 && bits[max_len] == 0 {
            max_len -= 1;
        }
        if max_len > 0 {
            bits[max_len] -= 1;
        }

        let mut bits_u8 = [0u8; 17];
        for len in 1..=16 {
            #[allow(clippy::cast_possible_truncation)]
            {
                bits_u8[len] = bits[len] as u8;
            }
        }

        // ITU-T.81 Figure K.4: sort active real symbols (0..256) by codesize
        // (then ascending symbol value) in fixed stack storage (zero heap).
        let mut symbols = [(0u32, 0u8); 256];
        let mut huffval_len = 0usize;
        for (sym, &sz) in codesize[..256].iter().enumerate() {
            if sz > 0 {
                #[allow(clippy::cast_possible_truncation)]
                {
                    symbols[huffval_len] = (sz, sym as u8);
                }
                huffval_len += 1;
            }
        }
        symbols[..huffval_len].sort_unstable();
        let mut huffval = [0u8; 256];
        for (dst, &(_, sym)) in huffval[..huffval_len]
            .iter_mut()
            .zip(symbols[..huffval_len].iter())
        {
            *dst = sym;
        }

        // ITU-T.81 Annex C: assign canonical codes.
        let mut codes = [0u16; 256];
        let mut sizes = [0u8; 256];
        let mut code: u32 = 0;
        let mut idx = 0usize;
        for len in 1..=16u8 {
            let count = usize::from(bits_u8[usize::from(len)]);
            for _ in 0..count {
                let sym = usize::from(huffval[idx]);
                #[allow(clippy::cast_possible_truncation)]
                {
                    codes[sym] = code as u16;
                }
                sizes[sym] = len;
                code += 1;
                idx += 1;
            }
            code <<= 1;
        }
        debug_assert_eq!(idx, huffval_len);

        Self {
            bits: bits_u8,
            huffval,
            huffval_len,
            codes,
            sizes,
        }
    }
}

/// Bit category (`0..=11`) and amplitude bits for a signed JPEG coefficient or
/// DC difference (`v in -2047..=2047`).
#[inline]
#[must_use]
pub const fn category_and_bits(v: i32) -> (u8, u16) {
    if v == 0 {
        return (0, 0);
    }
    let abs = v.unsigned_abs();
    #[allow(clippy::cast_possible_truncation)]
    let cat = (32 - abs.leading_zeros()) as u8;
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let bits = if v > 0 {
        v as u16
    } else {
        ((v - 1) & ((1 << cat) - 1)) as u16
    };
    (cat, bits)
}
