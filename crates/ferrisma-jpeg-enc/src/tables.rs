//! Standard ITU-T.81 Annex K quantization tables, zigzag order, and
//! progressive scan scripts.

/// Maps zigzag index `k` (`0..64`) to natural row-major 8×8 index `row * 8 + col`.
pub const UNZIGZAG: [usize; 64] = [
    0, 1, 8, 16, 9, 2, 3, 10, 17, 24, 32, 25, 18, 11, 4, 5, 12, 19, 26, 33, 40, 48, 41, 34, 27, 20,
    13, 6, 7, 14, 21, 28, 35, 42, 49, 56, 57, 50, 43, 36, 29, 22, 15, 23, 30, 37, 44, 51, 58, 59,
    52, 45, 38, 31, 39, 46, 53, 60, 61, 54, 47, 55, 62, 63,
];

/// ITU-T.81 Table K.1 luminance quantization table (natural row-major order).
pub const STD_LUMA_QUANT: [u8; 64] = [
    16, 11, 10, 16, 24, 40, 51, 61, 12, 12, 14, 19, 26, 58, 60, 55, 14, 13, 16, 24, 40, 57, 69, 56,
    14, 17, 22, 29, 51, 87, 80, 62, 18, 22, 37, 56, 68, 109, 103, 77, 24, 35, 55, 64, 81, 104, 113,
    92, 49, 64, 78, 87, 103, 121, 120, 101, 72, 92, 95, 98, 112, 100, 103, 99,
];

/// ITU-T.81 Table K.2 chrominance quantization table (natural row-major order).
pub const STD_CHROMA_QUANT: [u8; 64] = [
    17, 18, 24, 47, 99, 99, 99, 99, 18, 21, 26, 66, 99, 99, 99, 99, 24, 26, 56, 99, 99, 99, 99, 99,
    47, 66, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99,
    99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99,
];

/// Compute an 8-bit baseline-compatible quantization table in natural order
/// using the standard IJG quality mapping (`1..=100`).
#[must_use]
pub fn scale_quant_table(base: &[u8; 64], quality: u8) -> [u8; 64] {
    let q = u32::from(quality.clamp(1, 100));
    let scale = if q < 50 { 5000 / q } else { 200 - q * 2 };
    let mut out = [0u8; 64];
    for (dst, &src) in out.iter_mut().zip(base.iter()) {
        let scaled = (u32::from(src) * scale + 50) / 100;
        let clamped = scaled.clamp(1, 255);
        // `clamped` is in `1..=255`.
        #[allow(clippy::cast_possible_truncation)]
        {
            *dst = clamped as u8;
        }
    }
    out
}

/// One scan in a progressive JPEG (`SOF2`) script.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ProgressiveScan {
    /// Component indices (`0` = Y, `1` = Cb, `2` = Cr) included in this scan.
    pub components: &'static [u8],
    /// Start of spectral selection (`0..=63`).
    pub ss: u8,
    /// End of spectral selection (`0..=63`).
    pub se: u8,
    /// Successive approximation bit position high (`0` on first pass).
    pub ah: u8,
    /// Successive approximation bit position low.
    pub al: u8,
}

/// Standard 10-scan progressive JPEG script compatible with all baseline/progressive
/// ITU-T.81 decoders (matches `libjpeg` / `libjpeg-turbo` default progressive script).
pub const PROGRESSIVE_SCANS: [ProgressiveScan; 10] = [
    // Initial DC scan for all components (1 bit shifted).
    ProgressiveScan {
        components: &[0, 1, 2],
        ss: 0,
        se: 0,
        ah: 0,
        al: 1,
    },
    // Initial luma low-frequency AC scan (2 bits shifted).
    ProgressiveScan {
        components: &[0],
        ss: 1,
        se: 5,
        ah: 0,
        al: 2,
    },
    // Initial Cb AC scan (1 bit shifted).
    ProgressiveScan {
        components: &[1],
        ss: 1,
        se: 63,
        ah: 0,
        al: 1,
    },
    // Initial Cr AC scan (1 bit shifted).
    ProgressiveScan {
        components: &[2],
        ss: 1,
        se: 63,
        ah: 0,
        al: 1,
    },
    // Initial luma high-frequency AC scan (2 bits shifted).
    ProgressiveScan {
        components: &[0],
        ss: 6,
        se: 63,
        ah: 0,
        al: 2,
    },
    // First luma AC refinement pass (bit 1).
    ProgressiveScan {
        components: &[0],
        ss: 1,
        se: 63,
        ah: 2,
        al: 1,
    },
    // Final DC refinement pass (bit 0) for all components.
    ProgressiveScan {
        components: &[0, 1, 2],
        ss: 0,
        se: 0,
        ah: 1,
        al: 0,
    },
    // Final Cb AC refinement pass (bit 0).
    ProgressiveScan {
        components: &[1],
        ss: 1,
        se: 63,
        ah: 1,
        al: 0,
    },
    // Final Cr AC refinement pass (bit 0).
    ProgressiveScan {
        components: &[2],
        ss: 1,
        se: 63,
        ah: 1,
        al: 0,
    },
    // Final luma AC refinement pass (bit 0).
    ProgressiveScan {
        components: &[0],
        ss: 1,
        se: 63,
        ah: 1,
        al: 0,
    },
];
