//! Bit-identity and edge-case tests for parallel JPEG decoding (#221).
//!
//! Every test compares `threads == 1` against `threads > 1` (2, 4, 8) byte for
//! byte across both [`Scanlines::read_rows`] and [`Scanlines::for_each_row`].

use jpeg::{DctMethod, Decoder, DecoderOptions, OutputOptions, PixelFormat, Scale, StreamError};

// ============================================================================
// Pure-Rust JPEG generator (Annex K standard Huffman tables)
// ============================================================================
//
// Generates real, high-entropy baseline (DRI and non-DRI) and progressive
// JPEGs at arbitrary dimensions and subsampling ratios without external tools.

const STD_DC_LUMA_BITS: [u8; 16] = [0, 1, 5, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0, 0, 0];
const STD_DC_LUMA_VALS: [u8; 12] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11];

const STD_AC_LUMA_BITS: [u8; 16] = [0, 2, 1, 3, 3, 2, 4, 3, 5, 5, 4, 4, 0, 0, 1, 0x7d];
const STD_AC_LUMA_VALS: [u8; 162] = [
    0x01, 0x02, 0x03, 0x00, 0x04, 0x11, 0x05, 0x12, 0x21, 0x31, 0x41, 0x06, 0x13, 0x51, 0x61, 0x07,
    0x22, 0x71, 0x14, 0x32, 0x81, 0x91, 0xa1, 0x08, 0x23, 0x42, 0xb1, 0xc1, 0x15, 0x52, 0xd1, 0xf0,
    0x24, 0x33, 0x62, 0x72, 0x82, 0x09, 0x0a, 0x16, 0x17, 0x18, 0x19, 0x1a, 0x25, 0x26, 0x27, 0x28,
    0x29, 0x2a, 0x34, 0x35, 0x36, 0x37, 0x38, 0x39, 0x3a, 0x43, 0x44, 0x45, 0x46, 0x47, 0x48, 0x49,
    0x4a, 0x53, 0x54, 0x55, 0x56, 0x57, 0x58, 0x59, 0x5a, 0x63, 0x64, 0x65, 0x66, 0x67, 0x68, 0x69,
    0x6a, 0x73, 0x74, 0x75, 0x76, 0x77, 0x78, 0x79, 0x7a, 0x83, 0x84, 0x85, 0x86, 0x87, 0x88, 0x89,
    0x8a, 0x92, 0x93, 0x94, 0x95, 0x96, 0x97, 0x98, 0x99, 0x9a, 0xa2, 0xa3, 0xa4, 0xa5, 0xa6, 0xa7,
    0xa8, 0xa9, 0xaa, 0xb2, 0xb3, 0xb4, 0xb5, 0xb6, 0xb7, 0xb8, 0xb9, 0xba, 0xc2, 0xc3, 0xc4, 0xc5,
    0xc6, 0xc7, 0xc8, 0xc9, 0xca, 0xd2, 0xd3, 0xd4, 0xd5, 0xd6, 0xd7, 0xd8, 0xd9, 0xda, 0xe1, 0xe2,
    0xe3, 0xe4, 0xe5, 0xe6, 0xe7, 0xe8, 0xe9, 0xea, 0xf1, 0xf2, 0xf3, 0xf4, 0xf5, 0xf6, 0xf7, 0xf8,
    0xf9, 0xfa,
];

const QUANT_TABLE: [u8; 64] = [
    8, 6, 5, 8, 12, 20, 26, 31, 6, 6, 7, 10, 13, 29, 30, 28, 7, 7, 8, 12, 20, 29, 35, 28, 7, 9, 11,
    15, 26, 44, 40, 31, 9, 11, 19, 28, 34, 55, 52, 39, 12, 18, 28, 32, 41, 52, 57, 46, 25, 32, 39,
    44, 52, 61, 60, 51, 36, 46, 48, 49, 56, 50, 52, 50,
];

struct HuffEnc {
    codes: [(u16, u8); 256],
}

impl HuffEnc {
    fn from_spec(bits: &[u8; 16], vals: &[u8]) -> Self {
        let mut codes = [(0u16, 0u8); 256];
        let mut code = 0u32;
        let mut idx = 0usize;
        for (len_minus_1, &count) in bits.iter().enumerate() {
            let len = u8::try_from(len_minus_1 + 1).unwrap();
            for _ in 0..count {
                let sym = usize::from(vals[idx]);
                codes[sym] = (u16::try_from(code).unwrap(), len);
                code += 1;
                idx += 1;
            }
            code <<= 1;
        }
        Self { codes }
    }
}

struct BitWriter<'a> {
    out: &'a mut Vec<u8>,
    buf: u32,
    bits: u8,
}

impl<'a> BitWriter<'a> {
    fn new(out: &'a mut Vec<u8>) -> Self {
        Self {
            out,
            buf: 0,
            bits: 0,
        }
    }

    fn write_bits(&mut self, value: u32, count: u8) {
        if count == 0 {
            return;
        }
        self.buf = (self.buf << count) | (value & ((1u32 << count) - 1));
        self.bits += count;
        while self.bits >= 8 {
            self.bits -= 8;
            let byte = ((self.buf >> self.bits) & 0xFF) as u8;
            self.out.push(byte);
            if byte == 0xFF {
                self.out.push(0x00);
            }
        }
    }

    fn write_huff(&mut self, table: &HuffEnc, sym: u8) {
        let (code, len) = table.codes[usize::from(sym)];
        self.write_bits(u32::from(code), len);
    }

    fn flush_pad_ones(&mut self) {
        if self.bits > 0 {
            let pad = 8 - self.bits;
            self.write_bits((1u32 << pad) - 1, pad);
        }
    }
}

fn category_and_bits(val: i16) -> (u8, u32) {
    if val == 0 {
        return (0, 0);
    }
    let abs = val.unsigned_abs();
    let cat = u8::try_from(16 - abs.leading_zeros()).unwrap();
    let bits = if val > 0 {
        u32::from(abs)
    } else {
        u32::from(abs ^ ((1u16 << cat) - 1))
    };
    (cat, bits)
}

fn encode_block_sequential(
    bw: &mut BitWriter<'_>,
    dc_tbl: &HuffEnc,
    ac_tbl: &HuffEnc,
    last_dc: &mut i16,
    block: &[i16; 64],
) {
    let diff = block[0] - *last_dc;
    *last_dc = block[0];
    let (dc_cat, dc_bits) = category_and_bits(diff);
    bw.write_huff(dc_tbl, dc_cat);
    bw.write_bits(dc_bits, dc_cat);

    let mut run = 0u8;
    for &coef in &block[1..] {
        if coef == 0 {
            run += 1;
        } else {
            while run >= 16 {
                bw.write_huff(ac_tbl, 0xF0);
                run -= 16;
            }
            let (cat, bits) = category_and_bits(coef);
            bw.write_huff(ac_tbl, (run << 4) | cat);
            bw.write_bits(bits, cat);
            run = 0;
        }
    }
    if run > 0 {
        bw.write_huff(ac_tbl, 0x00);
    }
}

#[derive(Clone, Copy)]
enum Subsampling {
    Gray,
    Yuv444,
    Yuv422,
    Yuv440,
    Yuv420,
}

impl Subsampling {
    fn components(self) -> &'static [(u8, u8, u8)] {
        // (id, h_samp, v_samp)
        match self {
            Self::Gray => &[(1, 1, 1)],
            Self::Yuv444 => &[(1, 1, 1), (2, 1, 1), (3, 1, 1)],
            Self::Yuv422 => &[(1, 2, 1), (2, 1, 1), (3, 1, 1)],
            Self::Yuv440 => &[(1, 1, 2), (2, 1, 1), (3, 1, 1)],
            Self::Yuv420 => &[(1, 2, 2), (2, 1, 1), (3, 1, 1)],
        }
    }
}

/// Deterministic, non-trivial DCT block with rich DC and AC content (including
/// patterns that trigger `0xFF 0x00` byte stuffing).
fn synth_block(seed: u64, ci: usize, bx: usize, by: usize) -> [i16; 64] {
    let mut s = seed
        ^ (ci as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ (bx as u64).wrapping_mul(0xBF58_476D_1CE4_E5B9)
        ^ (by as u64).wrapping_mul(0x94D0_49BB_1331_11EB);
    let mut next = || {
        s ^= s >> 30;
        s = s.wrapping_mul(0xBF58_476D_1CE4_E5B9);
        s ^= s >> 27;
        s = s.wrapping_mul(0x94D0_49BB_1331_11EB);
        s ^ (s >> 31)
    };
    let mut block = [0i16; 64];
    // Spatial gradient + noise in DC so fancy upsampling edges really matter.
    let dc = (((bx * 3 + by * 5 + ci * 17) as i32 % 41) - 20) + ((next() % 17) as i32 - 8);
    block[0] = dc as i16;
    for (k, slot) in block.iter_mut().enumerate().take(20).skip(1) {
        let r = next();
        if r % 3 != 0 {
            let amp = (14 - (k as i32 / 2)).max(2);
            *slot = ((r % (2 * amp as u64 + 1)) as i32 - amp) as i16;
        }
    }
    block
}

fn write_dqt_and_dht(out: &mut Vec<u8>) {
    // DQT table 0
    out.extend_from_slice(&[0xFF, 0xDB, 0x00, 67, 0x00]);
    out.extend_from_slice(&QUANT_TABLE);
    // DHT DC table 0
    let dc_len = u16::try_from(2 + 1 + 16 + STD_DC_LUMA_VALS.len()).unwrap();
    out.extend_from_slice(&[0xFF, 0xC4]);
    out.extend_from_slice(&dc_len.to_be_bytes());
    out.push(0x00);
    out.extend_from_slice(&STD_DC_LUMA_BITS);
    out.extend_from_slice(&STD_DC_LUMA_VALS);
    // DHT AC table 0
    let ac_len = u16::try_from(2 + 1 + 16 + STD_AC_LUMA_VALS.len()).unwrap();
    out.extend_from_slice(&[0xFF, 0xC4]);
    out.extend_from_slice(&ac_len.to_be_bytes());
    out.push(0x10);
    out.extend_from_slice(&STD_AC_LUMA_BITS);
    out.extend_from_slice(&STD_AC_LUMA_VALS);
}

fn build_baseline_jpeg(
    width: u16,
    height: u16,
    sub: Subsampling,
    restart_interval: u16,
    seed: u64,
) -> Vec<u8> {
    let comps = sub.components();
    let max_h = comps.iter().map(|c| usize::from(c.1)).max().unwrap();
    let max_v = comps.iter().map(|c| usize::from(c.2)).max().unwrap();
    let mcu_cols = usize::from(width).div_ceil(max_h * 8);
    let mcu_rows = usize::from(height).div_ceil(max_v * 8);

    let dc_tbl = HuffEnc::from_spec(&STD_DC_LUMA_BITS, &STD_DC_LUMA_VALS);
    let ac_tbl = HuffEnc::from_spec(&STD_AC_LUMA_BITS, &STD_AC_LUMA_VALS);

    let mut out = Vec::new();
    out.extend_from_slice(&[0xFF, 0xD8]); // SOI
    write_dqt_and_dht(&mut out);

    // SOF0
    let sof_len = u16::try_from(8 + 3 * comps.len()).unwrap();
    out.extend_from_slice(&[0xFF, 0xC0]);
    out.extend_from_slice(&sof_len.to_be_bytes());
    out.push(8);
    out.extend_from_slice(&height.to_be_bytes());
    out.extend_from_slice(&width.to_be_bytes());
    out.push(u8::try_from(comps.len()).unwrap());
    for &(id, h, v) in comps {
        out.extend_from_slice(&[id, (h << 4) | v, 0]);
    }

    if restart_interval > 0 {
        out.extend_from_slice(&[0xFF, 0xDD, 0x00, 0x04]);
        out.extend_from_slice(&restart_interval.to_be_bytes());
    }

    // SOS (all components interleaved)
    let sos_len = u16::try_from(6 + 2 * comps.len()).unwrap();
    out.extend_from_slice(&[0xFF, 0xDA]);
    out.extend_from_slice(&sos_len.to_be_bytes());
    out.push(u8::try_from(comps.len()).unwrap());
    for &(id, _, _) in comps {
        out.extend_from_slice(&[id, 0x00]);
    }
    out.extend_from_slice(&[0x00, 0x3F, 0x00]);

    let total_mcus = mcu_cols * mcu_rows;
    let mut mcu_idx = 0usize;
    let mut rst_num = 0u8;
    let mut last_dc = [0i16; 4];
    let mut bw = BitWriter::new(&mut out);

    for my in 0..mcu_rows {
        for mx in 0..mcu_cols {
            for (ci, &(_, h, v)) in comps.iter().enumerate() {
                for dy in 0..usize::from(v) {
                    for dx in 0..usize::from(h) {
                        let block = synth_block(
                            seed,
                            ci,
                            mx * usize::from(h) + dx,
                            my * usize::from(v) + dy,
                        );
                        encode_block_sequential(
                            &mut bw,
                            &dc_tbl,
                            &ac_tbl,
                            &mut last_dc[ci],
                            &block,
                        );
                    }
                }
            }
            mcu_idx += 1;
            if restart_interval > 0
                && mcu_idx < total_mcus
                && mcu_idx.is_multiple_of(usize::from(restart_interval))
            {
                bw.flush_pad_ones();
                bw.out.push(0xFF);
                bw.out.push(0xD0 + (rst_num & 7));
                rst_num = (rst_num + 1) & 7;
                last_dc = [0; 4];
            }
        }
    }
    bw.flush_pad_ones();
    out.extend_from_slice(&[0xFF, 0xD9]); // EOI
    out
}

/// Builds a multi-scan progressive JPEG (1 interleaved DC scan + 1 non-interleaved
/// AC scan per component, plus optional partial AC scan to trigger block smoothing!).
fn build_progressive_jpeg(
    width: u16,
    height: u16,
    sub: Subsampling,
    ac_end: u8,
    seed: u64,
) -> Vec<u8> {
    let comps = sub.components();
    let max_h = comps.iter().map(|c| usize::from(c.1)).max().unwrap();
    let max_v = comps.iter().map(|c| usize::from(c.2)).max().unwrap();
    let mcu_cols = usize::from(width).div_ceil(max_h * 8);
    let mcu_rows = usize::from(height).div_ceil(max_v * 8);

    let dc_tbl = HuffEnc::from_spec(&STD_DC_LUMA_BITS, &STD_DC_LUMA_VALS);
    let ac_tbl = HuffEnc::from_spec(&STD_AC_LUMA_BITS, &STD_AC_LUMA_VALS);

    let mut out = Vec::new();
    out.extend_from_slice(&[0xFF, 0xD8]); // SOI
    write_dqt_and_dht(&mut out);

    // SOF2 (progressive)
    let sof_len = u16::try_from(8 + 3 * comps.len()).unwrap();
    out.extend_from_slice(&[0xFF, 0xC2]);
    out.extend_from_slice(&sof_len.to_be_bytes());
    out.push(8);
    out.extend_from_slice(&height.to_be_bytes());
    out.extend_from_slice(&width.to_be_bytes());
    out.push(u8::try_from(comps.len()).unwrap());
    for &(id, h, v) in comps {
        out.extend_from_slice(&[id, (h << 4) | v, 0]);
    }

    // Scan 1: interleaved DC (Ss=0, Se=0, Ah=0, Al=0)
    let sos_len = u16::try_from(6 + 2 * comps.len()).unwrap();
    out.extend_from_slice(&[0xFF, 0xDA]);
    out.extend_from_slice(&sos_len.to_be_bytes());
    out.push(u8::try_from(comps.len()).unwrap());
    for &(id, _, _) in comps {
        out.extend_from_slice(&[id, 0x00]);
    }
    out.extend_from_slice(&[0x00, 0x00, 0x00]);
    {
        let mut last_dc = [0i16; 4];
        let mut bw = BitWriter::new(&mut out);
        for my in 0..mcu_rows {
            for mx in 0..mcu_cols {
                for (ci, &(_, h, v)) in comps.iter().enumerate() {
                    for dy in 0..usize::from(v) {
                        for dx in 0..usize::from(h) {
                            let block = synth_block(
                                seed,
                                ci,
                                mx * usize::from(h) + dx,
                                my * usize::from(v) + dy,
                            );
                            let diff = block[0] - last_dc[ci];
                            last_dc[ci] = block[0];
                            let (cat, bits) = category_and_bits(diff);
                            bw.write_huff(&dc_tbl, cat);
                            bw.write_bits(bits, cat);
                        }
                    }
                }
            }
        }
        bw.flush_pad_ones();
    }

    // AC scans (one non-interleaved scan per component for Ss=1..=ac_end)
    if ac_end >= 1 {
        for (ci, &(id, h, v)) in comps.iter().enumerate() {
            let w_blocks = (usize::from(width) * usize::from(h)).div_ceil(max_h * 8);
            let h_blocks = (usize::from(height) * usize::from(v)).div_ceil(max_v * 8);
            out.extend_from_slice(&[0xFF, 0xDA, 0x00, 0x08, 0x01, id, 0x00, 0x01, ac_end, 0x00]);
            let mut bw = BitWriter::new(&mut out);
            for by in 0..h_blocks {
                for bx in 0..w_blocks {
                    let block = synth_block(seed, ci, bx, by);
                    let mut run = 0u8;
                    for &coef in &block[1..=usize::from(ac_end)] {
                        if coef == 0 {
                            run += 1;
                        } else {
                            while run >= 16 {
                                bw.write_huff(&ac_tbl, 0xF0);
                                run -= 16;
                            }
                            let (cat, bits) = category_and_bits(coef);
                            bw.write_huff(&ac_tbl, (run << 4) | cat);
                            bw.write_bits(bits, cat);
                            run = 0;
                        }
                    }
                    if run > 0 {
                        bw.write_huff(&ac_tbl, 0x00);
                    }
                }
            }
            bw.flush_pad_ones();
        }
    }

    out.extend_from_slice(&[0xFF, 0xD9]); // EOI
    out
}

// ============================================================================
// Comparison helpers
// ============================================================================

fn decode_read_rows(
    data: &[u8],
    options: &OutputOptions,
    crop: Option<(u32, u32, u32, u32)>,
    threads: usize,
    mem_limit: Option<usize>,
) -> Vec<u8> {
    let mut scanlines = Decoder::with_options(
        data,
        &DecoderOptions {
            fail_on_warning: true,
            ..DecoderOptions::default()
        },
    )
    .unwrap()
    .start(options)
    .unwrap();
    scanlines.set_threads(threads);
    scanlines.set_parallel_memory_limit(mem_limit);

    let height = scanlines.info().height;
    let (y0, rows_to_read) = if let Some((x, y, w, h)) = crop {
        scanlines.crop(x, w).unwrap();
        let skipped = scanlines.skip_rows(y).unwrap();
        assert_eq!(skipped, y);
        (y, h)
    } else {
        (0, height)
    };

    let row_bytes = scanlines.info().row_bytes();
    let mut out = vec![0u8; row_bytes * rows_to_read as usize];
    let got = scanlines.read_rows(&mut out).unwrap();
    assert_eq!(got, rows_to_read);

    // Validate the tail (just like Ferrisma's JpegSource::finish_with_tail).
    let remaining = height - (y0 + rows_to_read);
    if remaining > 0 {
        let skipped = scanlines.skip_rows(remaining - 1).unwrap();
        assert_eq!(skipped, remaining - 1);
        let mut last_row = vec![0u8; row_bytes];
        assert_eq!(scanlines.read_rows(&mut last_row).unwrap(), 1);
    }
    let report = scanlines.finish().unwrap();
    assert_eq!(report.warning_count, 0);
    out
}

fn decode_for_each_row(
    data: &[u8],
    options: &OutputOptions,
    crop: Option<(u32, u32, u32, u32)>,
    threads: usize,
    mem_limit: Option<usize>,
) -> Vec<u8> {
    let mut scanlines = Decoder::with_options(
        data,
        &DecoderOptions {
            fail_on_warning: true,
            ..DecoderOptions::default()
        },
    )
    .unwrap()
    .start(options)
    .unwrap();
    scanlines.set_threads(threads);
    scanlines.set_parallel_memory_limit(mem_limit);

    let height = scanlines.info().height;
    let (y0, rows_to_read) = if let Some((x, y, w, h)) = crop {
        scanlines.crop(x, w).unwrap();
        let skipped = scanlines.skip_rows(y).unwrap();
        assert_eq!(skipped, y);
        (y, h)
    } else {
        (0, height)
    };

    let row_bytes = scanlines.info().row_bytes();
    let mut out = Vec::with_capacity(row_bytes * rows_to_read as usize);
    let mut expected_y = y0;
    let got = scanlines
        .for_each_row::<()>(rows_to_read, |y, row| {
            assert_eq!(y, expected_y);
            assert_eq!(row.len(), row_bytes);
            out.extend_from_slice(row);
            expected_y += 1;
            Ok(())
        })
        .unwrap();
    assert_eq!(got, rows_to_read);

    let remaining = height - (y0 + rows_to_read);
    if remaining > 0 {
        let skipped = scanlines.skip_rows(remaining - 1).unwrap();
        assert_eq!(skipped, remaining - 1);
        let mut last_row = vec![0u8; row_bytes];
        assert_eq!(scanlines.read_rows(&mut last_row).unwrap(), 1);
    }
    let report = scanlines.finish().unwrap();
    assert_eq!(report.warning_count, 0);
    out
}

fn assert_bit_identical(
    label: &str,
    data: &[u8],
    options: &OutputOptions,
    crop: Option<(u32, u32, u32, u32)>,
) {
    let ref_pixels = decode_read_rows(data, options, crop, 1, None);
    for threads in [2, 4, 8] {
        let par_read = decode_read_rows(data, options, crop, threads, None);
        assert_eq!(
            par_read, ref_pixels,
            "{label}: read_rows mismatch at threads={threads}"
        );
        let par_stream = decode_for_each_row(data, options, crop, threads, None);
        assert_eq!(
            par_stream, ref_pixels,
            "{label}: for_each_row mismatch at threads={threads}"
        );
    }
}

// ============================================================================
// Test cases
// ============================================================================

#[test]
fn non_dri_all_subsamplings_and_odd_dimensions_are_bit_identical() {
    let cases = [
        ("420-even", 640, 512, Subsampling::Yuv420),
        ("420-odd", 641, 513, Subsampling::Yuv420),
        ("420-odd-tail", 655, 527, Subsampling::Yuv420),
        ("422-odd", 643, 515, Subsampling::Yuv422),
        ("440-odd", 639, 517, Subsampling::Yuv440),
        ("444-odd", 645, 519, Subsampling::Yuv444),
        ("gray-odd", 647, 521, Subsampling::Gray),
    ];

    for (name, w, h, sub) in cases {
        let data = build_baseline_jpeg(w, h, sub, 0, 0x1234_5678);
        // Fancy upsampling ON (default)
        assert_bit_identical(
            &format!("{name}-fancy"),
            &data,
            &OutputOptions::default(),
            None,
        );
        // Fancy upsampling OFF (exercises merged upsampling for 4:2:0/4:2:2!)
        assert_bit_identical(
            &format!("{name}-nofancy"),
            &data,
            &OutputOptions {
                fancy_upsampling: false,
                ..OutputOptions::default()
            },
            None,
        );
    }
}

#[test]
fn dri_row_aligned_and_arbitrary_intervals_are_bit_identical() {
    // 641x513 4:2:0 => 41 MCUs per row, 33 MCU rows => 1353 MCUs total.
    let cases = [
        ("dri-420-1row", 641, 513, Subsampling::Yuv420, 41),
        ("dri-420-3rows", 641, 513, Subsampling::Yuv420, 123),
        ("dri-420-odd-17mcu", 641, 513, Subsampling::Yuv420, 17),
        ("dri-420-odd-100mcu", 655, 527, Subsampling::Yuv420, 100),
        ("dri-422-1row", 643, 515, Subsampling::Yuv422, 41),
        ("dri-422-odd-23mcu", 643, 515, Subsampling::Yuv422, 23),
        ("dri-440-1row", 639, 517, Subsampling::Yuv440, 80),
        ("dri-444-1row", 645, 519, Subsampling::Yuv444, 81),
        ("dri-444-odd-37mcu", 645, 519, Subsampling::Yuv444, 37),
        ("dri-gray-1row", 647, 521, Subsampling::Gray, 81),
        ("dri-gray-odd-19mcu", 647, 521, Subsampling::Gray, 19),
    ];

    for (name, w, h, sub, dri) in cases {
        let data = build_baseline_jpeg(w, h, sub, dri, 0xDEAD_BEEF);
        assert_bit_identical(
            &format!("{name}-fancy"),
            &data,
            &OutputOptions::default(),
            None,
        );
        assert_bit_identical(
            &format!("{name}-nofancy"),
            &data,
            &OutputOptions {
                fancy_upsampling: false,
                ..OutputOptions::default()
            },
            None,
        );
    }
}

#[test]
fn progressive_with_and_without_block_smoothing_is_bit_identical() {
    for (name, w, h, sub, ac_end) in [
        ("prog-420-full", 641, 513, Subsampling::Yuv420, 63),
        ("prog-420-dc-only-smooth", 641, 513, Subsampling::Yuv420, 0),
        (
            "prog-420-partial-ac-smooth",
            655,
            527,
            Subsampling::Yuv420,
            5,
        ),
        ("prog-422-full", 643, 515, Subsampling::Yuv422, 63),
        ("prog-444-partial-smooth", 645, 519, Subsampling::Yuv444, 3),
        ("prog-gray-dc-smooth", 647, 521, Subsampling::Gray, 0),
    ] {
        let data = build_progressive_jpeg(w, h, sub, ac_end, 0xCAFE_BABE);
        for smooth in [true, false] {
            for fancy in [true, false] {
                let opts = OutputOptions {
                    fancy_upsampling: fancy,
                    block_smoothing: smooth,
                    ..OutputOptions::default()
                };
                assert_bit_identical(
                    &format!("{name}-smooth={smooth}-fancy={fancy}"),
                    &data,
                    &opts,
                    None,
                );
            }
        }
    }
}

#[test]
fn crops_at_odd_offsets_and_edges_are_bit_identical() {
    let baseline_420 = build_baseline_jpeg(701, 613, Subsampling::Yuv420, 0, 1);
    let dri_420 = build_baseline_jpeg(701, 613, Subsampling::Yuv420, 44, 2);
    let dri_420_odd = build_baseline_jpeg(701, 613, Subsampling::Yuv420, 19, 3);
    let prog_420 = build_progressive_jpeg(701, 613, Subsampling::Yuv420, 5, 4);
    let baseline_444 = build_baseline_jpeg(701, 613, Subsampling::Yuv444, 0, 5);

    let crops = [
        (0, 0, 701, 450),     // top region stopping mid-iMCU
        (0, 13, 701, 590),    // odd top skip, stops mid-iMCU before bottom
        (0, 17, 701, 596),    // odd top skip all the way to bottom
        (33, 29, 600, 500),   // interior odd x, y, w, h
        (17, 0, 650, 613),    // horizontal crop, full height (hits DRI fast path!)
        (100, 100, 550, 513), // bottom-right region
    ];

    for (name, data) in [
        ("baseline-420", &baseline_420),
        ("dri-420-row", &dri_420),
        ("dri-420-odd", &dri_420_odd),
        ("prog-420-smooth", &prog_420),
        ("baseline-444", &baseline_444),
    ] {
        for crop in crops {
            assert_bit_identical(
                &format!("{name}-{crop:?}"),
                data,
                &OutputOptions::default(),
                Some(crop),
            );
            assert_bit_identical(
                &format!("{name}-nofancy-{crop:?}"),
                data,
                &OutputOptions {
                    fancy_upsampling: false,
                    ..OutputOptions::default()
                },
                Some(crop),
            );
        }
    }
}

#[test]
fn pixel_formats_dct_methods_and_scaling_are_bit_identical() {
    let data_non_dri = build_baseline_jpeg(641, 513, Subsampling::Yuv420, 0, 99);
    let data_dri = build_baseline_jpeg(641, 513, Subsampling::Yuv420, 41, 100);

    for (name, data) in [("non-dri", &data_non_dri), ("dri", &data_dri)] {
        for format in [
            PixelFormat::Rgb,
            PixelFormat::Rgba,
            PixelFormat::Bgr,
            PixelFormat::Bgra,
            PixelFormat::Grayscale,
            PixelFormat::YCbCr,
        ] {
            let opts = OutputOptions {
                format: Some(format),
                ..OutputOptions::default()
            };
            assert_bit_identical(&format!("{name}-{format:?}"), data, &opts, None);
        }
        for dct in [DctMethod::IntSlow, DctMethod::IntFast, DctMethod::Float] {
            let opts = OutputOptions {
                dct_method: dct,
                ..OutputOptions::default()
            };
            assert_bit_identical(&format!("{name}-{dct:?}"), data, &opts, None);
        }
        // Scaled decodes (1/2 scale on a 1024x1024 image -> 512x512 >= threshold).
        let big = build_baseline_jpeg(1025, 1027, Subsampling::Yuv420, 65, 101);
        for scale in [Scale { num: 1, denom: 2 }, Scale { num: 3, denom: 4 }] {
            let opts = OutputOptions {
                scale,
                ..OutputOptions::default()
            };
            assert_bit_identical(&format!("scaled-{scale:?}"), &big, &opts, None);
        }
    }
}

#[test]
fn tight_memory_limit_and_small_images_fall_back_bit_identically() {
    // Small image below threshold.
    let small = build_baseline_jpeg(127, 99, Subsampling::Yuv420, 8, 7);
    assert_bit_identical("small-dri", &small, &OutputOptions::default(), None);

    // Large image with tight parallel memory ceiling (forces small bands or fallback).
    let large = build_baseline_jpeg(641, 513, Subsampling::Yuv420, 0, 8);
    let ref_pixels = decode_read_rows(&large, &OutputOptions::default(), None, 1, None);
    for limit in [1024, 64 * 1024, 512 * 1024, 2 * 1024 * 1024] {
        let got = decode_for_each_row(&large, &OutputOptions::default(), None, 4, Some(limit));
        assert_eq!(got, ref_pixels, "mismatch at limit={limit}");
    }
}

#[test]
fn sink_cancellation_and_corrupt_dri_fallback_behave_identically() {
    // Sink returning an error partway through stops cleanly and returns StreamError::Sink.
    let data = build_baseline_jpeg(641, 513, Subsampling::Yuv420, 41, 55);
    let mut scanlines = Decoder::new(&data)
        .unwrap()
        .start(&OutputOptions::default())
        .unwrap();
    scanlines.set_threads(4);
    let mut seen = 0u32;
    let err = scanlines
        .for_each_row(513, |y, _| {
            seen += 1;
            if y == 100 { Err("stop") } else { Ok(()) }
        })
        .unwrap_err();
    assert_eq!(err, StreamError::Sink("stop"));
    assert_eq!(seen, 101);

    // Corrupt a restart marker byte (turn RST3 into RST4) -> scanner rejects DRI
    // and falls back cleanly to single-threaded, matching exact error/warning behavior.
    let mut corrupt = data.clone();
    if let Some(pos) = corrupt.windows(2).position(|w| w == [0xFF, 0xD3]) {
        corrupt[pos + 1] = 0xD4;
    }
    let run_strict = |threads: usize| {
        let mut s = Decoder::with_options(
            &corrupt,
            &DecoderOptions {
                fail_on_warning: true,
                ..DecoderOptions::default()
            },
        )
        .unwrap()
        .start(&OutputOptions::default())
        .unwrap();
        s.set_threads(threads);
        let mut buf = vec![0u8; s.info().row_bytes() * s.info().height as usize];
        s.read_rows(&mut buf)
    };
    assert_eq!(run_strict(1), run_strict(4));

    // Also verify non-strict recovery pixels match bit-for-bit on corrupt DRI!
    let run_lenient = |threads: usize| {
        let mut s = Decoder::new(&corrupt)
            .unwrap()
            .start(&OutputOptions::default())
            .unwrap();
        s.set_threads(threads);
        let mut buf = vec![0u8; s.info().row_bytes() * s.info().height as usize];
        let n = s.read_rows(&mut buf).unwrap();
        let report = s.finish().unwrap();
        (n, buf, report)
    };
    assert_eq!(run_lenient(1), run_lenient(4));
}

#[test]
fn arithmetic_coded_fixture_falls_back_cleanly() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("upstream/libjpeg-turbo/testimages/testimgari.jpg");
    let Ok(data) = std::fs::read(&path) else {
        return;
    };
    let ref_pixels = decode_read_rows(&data, &OutputOptions::default(), None, 1, None);
    let par_pixels = decode_read_rows(&data, &OutputOptions::default(), None, 4, None);
    assert_eq!(par_pixels, ref_pixels);
}

#[test]
fn corrupt_huffman_warning_count_matches_serial_in_pipelined_path() {
    // 640x512 4:2:0 baseline JPEG whose DC and AC tables contain only the 1-bit
    // code `0 -> 0` (so any `1` bit produces a >16-bit corrupt Huffman code).
    // Regression for #599 and #600 where `parallel.rs`'s 48-bit fast bit reader
    // drifted from `jdhuff.rs`'s 64-bit MSB `FastMcuPlan` around `0xFF` markers
    // and the `BUFSIZE * blocks_in_MCU` tail window.
    #[rustfmt::skip]
    const HEADER: [u8; 148] = [
        255, 216,
        255, 219, 0, 67, 0,
        16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16,
        16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16,
        16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16,
        16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16,
        255, 196, 0, 20, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        255, 196, 0, 20, 16, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        255, 192, 0, 17, 8, 2, 0, 2, 128, 3, 1, 34, 0, 2, 17, 0, 3, 17, 0,
        255, 218, 0, 12, 3, 1, 0, 2, 0, 3, 0, 0, 63, 0,
    ];

    let build_case = |scan_len: usize, patches: &[(usize, &[u8])]| -> Vec<u8> {
        let mut out = Vec::with_capacity(HEADER.len() + scan_len + 2);
        out.extend_from_slice(&HEADER);
        let base = out.len();
        out.resize(base + scan_len, 0);
        for &(offset, bytes) in patches {
            out[base + offset..base + offset + bytes.len()].copy_from_slice(bytes);
        }
        out.extend_from_slice(&[255, 217]);
        out
    };

    // Case 1: exact reproducer from #600 (serial_warnings=2, parallel_warnings=1).
    let case_600 = build_case(
        3622,
        &[(386, &[246, 255, 255, 255]), (2062, &[246, 255, 255, 255])],
    );
    // Case 2: corrupt >16-bit Huffman codes well before, right across, and
    // inside the `BUFSIZE * 6 = 3072` tail window (covering #599 as well).
    let case_boundary = build_case(
        4096,
        &[
            (114, &[8]),
            (286, &[2]),
            (443, &[149; 16]),
            (1011, &[250, 255, 255, 255, 255, 255, 255, 255]),
            (1024, &[0x80]),
            (1030, &[0xFF, 0x00, 0x80]),
        ],
    );

    let opts = OutputOptions {
        dct_method: DctMethod::IntFast,
        fancy_upsampling: false,
        block_smoothing: false,
        ..OutputOptions::default()
    };

    for (name, data) in [("issue-600", &case_600), ("huff-boundary", &case_boundary)] {
        let run = |threads: usize| {
            let mut s = Decoder::new(data).unwrap().start(&opts).unwrap();
            s.set_threads(threads);
            let mut buf = vec![0u8; s.info().row_bytes() * s.info().height as usize];
            let n = s.read_rows(&mut buf).unwrap();
            let report = s.finish().unwrap();
            (n, buf, report)
        };
        let (sn, sbuf, sreport) = run(1);
        let (pn, pbuf, preport) = run(4);
        assert_eq!(pn, sn, "{name}: row count mismatch");
        assert_eq!(
            preport, sreport,
            "{name}: report mismatch (serial={sreport:?}, parallel={preport:?})"
        );
        assert_eq!(pbuf, sbuf, "{name}: pixel mismatch");
    }
}
