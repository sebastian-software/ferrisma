// Copyright (c) the JPEG XL Project Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license in LICENSE.

//! JPEG byte stream reader from `lib/jxl/jpeg/enc_jpeg_data_reader.{h,cc}`.
//!
//! Translates `JpegReadMode`, `ReadJpeg`, and all marker/scan/Huffman helpers
//! (`ProcessSOF`, `ProcessSOS`, `ProcessDHT`, `ProcessDQT`, `ProcessDRI`,
//! `ProcessAPP`, `ProcessCOM`, `BitReaderState`, `ReadSymbol`, `HuffExtend`,
//! `DecodeDCTBlock`, `RefineDCTBlock`, `ProcessRestart`, `ProcessScan`,
//! `FixupIndexes`, `FindNextMarker`).
//!
//! Language-required deviations:
//! - Slices and checked arithmetic replace raw pointers; coefficient buffer
//!   allocation uses `try_reserve_exact` so pathological malformed dimensions
//!   return `Err(StatusCode::GenericError)` instead of aborting on OOM or
//!   overflowing `usize` on 32-bit targets.
//! - The unused `JPEGData* jpg` parameter of `DecodeDCTBlock` and
//!   `RefineDCTBlock` is omitted.

use super::enc_jpeg_huffman_decode::{
    HuffmanTableEntry, JPEG_HUFFMAN_LUT_SIZE, build_jpeg_huffman_table,
};
use super::jpeg_data::{
    ExtraZeroRunInfo, JPEG_DC_ALPHABET_SIZE, JPEG_HUFFMAN_ALPHABET_SIZE,
    JPEG_HUFFMAN_MAX_BIT_LENGTH, JPEG_NATURAL_ORDER, JpegComponent, JpegData, JpegHuffmanCode,
    JpegQuantTable, JpegScanInfo, MAX_COMPONENTS, MAX_DHT_MARKERS, MAX_DIM_PIXELS,
    MAX_HUFFMAN_TABLES, MAX_QUANT_TABLES,
};
use crate::jxl::base::status::{Status, StatusCode};
use crate::jxl::frame_dimensions::DCT_BLOCK_SIZE;

const BRUNSLI_MAX_SAMPLING: i32 = 15;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum JpegReadMode {
    /// Only basic headers.
    ReadHeader,
    /// Headers and tables (quant, Huffman, ...).
    ReadTables,
    /// Everything.
    ReadAll,
}

#[inline]
fn verify_len(pos: usize, len: usize, n: usize) -> Status {
    if n > len.saturating_sub(pos) {
        Err(StatusCode::GenericError)
    } else {
        Ok(())
    }
}

#[inline]
fn verify_input_i32(val: i32, low: i32, high: i32) -> Status {
    if val < low || val > high {
        Err(StatusCode::GenericError)
    } else {
        Ok(())
    }
}

#[inline]
fn verify_input_usize(val: usize, low: usize, high: usize) -> Status {
    if val < low || val > high {
        Err(StatusCode::GenericError)
    } else {
        Ok(())
    }
}

#[inline]
fn verify_marker_end(start_pos: usize, marker_len: usize, pos: usize) -> Status {
    if start_pos.checked_add(marker_len) != Some(pos) {
        Err(StatusCode::GenericError)
    } else {
        Ok(())
    }
}

#[inline]
fn expect_marker(data: &[u8], pos: usize) -> Status {
    if pos.checked_add(2).is_none_or(|end| end > data.len()) || data[pos] != 0xff {
        Err(StatusCode::GenericError)
    } else {
        Ok(())
    }
}

#[inline]
fn read_uint8(data: &[u8], pos: &mut usize) -> i32 {
    let v = i32::from(data[*pos]);
    *pos += 1;
    v
}

#[inline]
fn read_uint16(data: &[u8], pos: &mut usize) -> i32 {
    let v = (i32::from(data[*pos]) << 8) + i32::from(data[*pos + 1]);
    *pos += 2;
    v
}

#[inline]
fn div_ceil_i32(a: i32, b: i32) -> i32 {
    (a + b - 1) / b
}

fn process_sof(data: &[u8], _mode: JpegReadMode, pos: &mut usize, jpg: &mut JpegData) -> Status {
    let len = data.len();
    if jpg.width != 0 {
        return Err(StatusCode::GenericError);
    }
    let start_pos = *pos;
    verify_len(*pos, len, 8)?;
    let marker_len = read_uint16(data, pos) as usize;
    let precision = read_uint8(data, pos);
    let height = read_uint16(data, pos);
    let width = read_uint16(data, pos);
    let num_components = read_uint8(data, pos);
    // 'jbrd' is hardcoded for 8 bits.
    verify_input_i32(precision, 8, 8)?;
    verify_input_i32(height, 1, MAX_DIM_PIXELS as i32)?;
    verify_input_i32(width, 1, MAX_DIM_PIXELS as i32)?;
    verify_input_i32(num_components, 1, MAX_COMPONENTS as i32)?;
    verify_len(*pos, len, 3 * num_components as usize)?;
    jpg.height = height;
    jpg.width = width;
    jpg.components
        .resize(num_components as usize, JpegComponent::default());

    let mut ids_seen = [false; 256];
    let mut max_h_samp_factor = 1i32;
    let mut max_v_samp_factor = 1i32;
    for component in &mut jpg.components {
        let id = read_uint8(data, pos);
        if ids_seen[id as usize] {
            return Err(StatusCode::GenericError);
        }
        ids_seen[id as usize] = true;
        component.id = id as u32;
        let factor = read_uint8(data, pos);
        let h_samp_factor = factor >> 4;
        let v_samp_factor = factor & 0xf;
        verify_input_i32(h_samp_factor, 1, BRUNSLI_MAX_SAMPLING)?;
        verify_input_i32(v_samp_factor, 1, BRUNSLI_MAX_SAMPLING)?;
        component.h_samp_factor = h_samp_factor;
        component.v_samp_factor = v_samp_factor;
        component.quant_idx = read_uint8(data, pos) as u32;
        max_h_samp_factor = max_h_samp_factor.max(h_samp_factor);
        max_v_samp_factor = max_v_samp_factor.max(v_samp_factor);
    }

    let mcu_rows = div_ceil_i32(jpg.height, max_v_samp_factor * 8);
    let mcu_cols = div_ceil_i32(jpg.width, max_h_samp_factor * 8);
    for c in &mut jpg.components {
        if max_h_samp_factor % c.h_samp_factor != 0 || max_v_samp_factor % c.v_samp_factor != 0 {
            return Err(StatusCode::GenericError);
        }
        c.width_in_blocks = (mcu_cols * c.h_samp_factor) as u32;
        c.height_in_blocks = (mcu_rows * c.v_samp_factor) as u32;
    }
    verify_marker_end(start_pos, marker_len, *pos)?;
    Ok(())
}

fn process_sos(data: &[u8], pos: &mut usize, jpg: &mut JpegData) -> Status {
    let len = data.len();
    let start_pos = *pos;
    verify_len(*pos, len, 3)?;
    let marker_len = read_uint16(data, pos) as usize;
    let comps_in_scan = read_uint8(data, pos) as usize;
    verify_input_usize(comps_in_scan, 1, jpg.components.len())?;

    let mut scan_info = JpegScanInfo {
        num_components: comps_in_scan as u32,
        ..JpegScanInfo::default()
    };
    verify_len(*pos, len, 2 * comps_in_scan)?;
    let mut ids_seen = [false; 256];
    for comp_scan in &mut scan_info.components[..comps_in_scan] {
        let id = read_uint8(data, pos) as u32;
        if ids_seen[id as usize] {
            return Err(StatusCode::GenericError);
        }
        ids_seen[id as usize] = true;
        let mut found_index = false;
        for (j, comp) in jpg.components.iter().enumerate() {
            if comp.id == id {
                comp_scan.comp_idx = j as u32;
                found_index = true;
            }
        }
        if !found_index {
            return Err(StatusCode::GenericError);
        }
        let c = read_uint8(data, pos);
        let dc_tbl_idx = c >> 4;
        let ac_tbl_idx = c & 0xf;
        verify_input_i32(dc_tbl_idx, 0, 3)?;
        verify_input_i32(ac_tbl_idx, 0, 3)?;
        comp_scan.dc_tbl_idx = dc_tbl_idx as u32;
        comp_scan.ac_tbl_idx = ac_tbl_idx as u32;
    }
    verify_len(*pos, len, 3)?;
    scan_info.ss = read_uint8(data, pos) as u32;
    scan_info.se = read_uint8(data, pos) as u32;
    verify_input_i32(scan_info.ss as i32, 0, 63)?;
    verify_input_usize(scan_info.se as usize, scan_info.ss as usize, 63)?;
    let c = read_uint8(data, pos);
    scan_info.ah = (c >> 4) as u32;
    scan_info.al = (c & 0xf) as u32;
    // Check that all the Huffman tables needed for this scan are defined.
    for i in 0..comps_in_scan {
        let mut found_dc_table = false;
        let mut found_ac_table = false;
        for code in &jpg.huffman_code {
            let slot_id = code.slot_id as u32;
            if slot_id == scan_info.components[i].dc_tbl_idx {
                found_dc_table = true;
            } else if slot_id == scan_info.components[i].ac_tbl_idx + 16 {
                found_ac_table = true;
            }
        }
        if scan_info.ss == 0 && !found_dc_table {
            return Err(StatusCode::GenericError);
        }
        if scan_info.se > 0 && !found_ac_table {
            return Err(StatusCode::GenericError);
        }
    }
    jpg.scan_info.push(scan_info);
    verify_marker_end(start_pos, marker_len, *pos)?;
    Ok(())
}

fn process_dht(
    data: &[u8],
    mode: JpegReadMode,
    dc_huff_lut: &mut [HuffmanTableEntry],
    ac_huff_lut: &mut [HuffmanTableEntry],
    pos: &mut usize,
    jpg: &mut JpegData,
) -> Status {
    let len = data.len();
    let start_pos = *pos;
    verify_len(*pos, len, 2)?;
    let marker_len = read_uint16(data, pos) as usize;
    if marker_len == 2 {
        // Empty DHT marker. Useless but does seem to occur in the wild.
        let huff = JpegHuffmanCode {
            is_last: true,
            ..JpegHuffmanCode::default()
        };
        jpg.huffman_code.push(huff);
        return Ok(());
    }
    while *pos < start_pos.saturating_add(marker_len) {
        verify_len(*pos, len, 1 + JPEG_HUFFMAN_MAX_BIT_LENGTH)?;
        let mut huff = JpegHuffmanCode {
            slot_id: read_uint8(data, pos),
            ..JpegHuffmanCode::default()
        };
        let mut huffman_index = huff.slot_id;
        let is_ac_table = (huff.slot_id & 0x10) != 0;
        let huff_lut: &mut [HuffmanTableEntry] = if is_ac_table {
            huffman_index -= 0x10;
            verify_input_i32(huffman_index, 0, 3)?;
            let base = huffman_index as usize * JPEG_HUFFMAN_LUT_SIZE;
            &mut ac_huff_lut[base..base + JPEG_HUFFMAN_LUT_SIZE]
        } else {
            verify_input_i32(huffman_index, 0, 3)?;
            let base = huffman_index as usize * JPEG_HUFFMAN_LUT_SIZE;
            &mut dc_huff_lut[base..base + JPEG_HUFFMAN_LUT_SIZE]
        };
        huff.counts[0] = 0;
        let mut total_count = 0i32;
        let mut space = 1i32 << JPEG_HUFFMAN_MAX_BIT_LENGTH;
        let mut max_depth = 1usize;
        for (i, count_slot) in huff
            .counts
            .iter_mut()
            .enumerate()
            .take(JPEG_HUFFMAN_MAX_BIT_LENGTH + 1)
            .skip(1)
        {
            let count = read_uint8(data, pos);
            if count != 0 {
                max_depth = i;
            }
            *count_slot = count as u32;
            total_count += count;
            space -= count * (1 << (JPEG_HUFFMAN_MAX_BIT_LENGTH - i));
        }
        if is_ac_table {
            verify_input_i32(total_count, 0, JPEG_HUFFMAN_ALPHABET_SIZE as i32)?;
        } else {
            verify_input_i32(total_count, 0, JPEG_DC_ALPHABET_SIZE as i32)?;
        }
        verify_len(*pos, len, total_count as usize)?;
        let mut values_seen = [false; 256];
        for value_slot in &mut huff.values[..total_count as usize] {
            let value = read_uint8(data, pos);
            if !is_ac_table {
                verify_input_i32(value, 0, (JPEG_DC_ALPHABET_SIZE - 1) as i32)?;
            }
            if values_seen[value as usize] {
                return Err(StatusCode::GenericError);
            }
            values_seen[value as usize] = true;
            *value_slot = value as u32;
        }
        // Add an invalid symbol that will have the all-1 code.
        huff.counts[max_depth] += 1;
        huff.values[total_count as usize] = JPEG_HUFFMAN_ALPHABET_SIZE as u32;
        space -= 1 << (JPEG_HUFFMAN_MAX_BIT_LENGTH - max_depth);
        if space < 0 {
            return Err(StatusCode::GenericError);
        } else if space > 0 && huff_lut[0].value != 0xffff {
            // Re-initialize the values to an invalid symbol so that we can recognize
            // it when reading the bit stream using a Huffman code with space > 0.
            for entry in huff_lut.iter_mut() {
                entry.bits = 0;
                entry.value = 0xffff;
            }
        }
        huff.is_last = *pos == start_pos.saturating_add(marker_len);
        if mode == JpegReadMode::ReadAll {
            build_jpeg_huffman_table(&huff.counts, &huff.values, huff_lut);
        }
        jpg.huffman_code.push(huff);
    }
    verify_marker_end(start_pos, marker_len, *pos)?;
    Ok(())
}

fn process_dqt(data: &[u8], pos: &mut usize, jpg: &mut JpegData) -> Status {
    let len = data.len();
    let start_pos = *pos;
    verify_len(*pos, len, 2)?;
    let marker_len = read_uint16(data, pos) as usize;
    if marker_len == 2 {
        return Err(StatusCode::GenericError);
    }
    while *pos < start_pos.saturating_add(marker_len) && jpg.quant.len() < MAX_QUANT_TABLES {
        verify_len(*pos, len, 1)?;
        let mut quant_table_index = read_uint8(data, pos);
        let quant_table_precision = quant_table_index >> 4;
        verify_input_i32(quant_table_precision, 0, 1)?;
        quant_table_index &= 0xf;
        verify_input_i32(quant_table_index, 0, 3)?;
        verify_len(
            *pos,
            len,
            (quant_table_precision as usize + 1) * DCT_BLOCK_SIZE,
        )?;
        let mut table = JpegQuantTable {
            index: quant_table_index as u32,
            precision: quant_table_precision as u32,
            ..JpegQuantTable::default()
        };
        for &nat in &JPEG_NATURAL_ORDER[..DCT_BLOCK_SIZE] {
            let quant_val = if quant_table_precision != 0 {
                read_uint16(data, pos)
            } else {
                read_uint8(data, pos)
            };
            verify_input_i32(quant_val, 1, 65535)?;
            table.values[nat] = quant_val;
        }
        table.is_last = *pos == start_pos.saturating_add(marker_len);
        jpg.quant.push(table);
    }
    verify_marker_end(start_pos, marker_len, *pos)?;
    Ok(())
}

fn process_dri(data: &[u8], pos: &mut usize, found_dri: &mut bool, jpg: &mut JpegData) -> Status {
    let len = data.len();
    if *found_dri {
        return Err(StatusCode::GenericError);
    }
    *found_dri = true;
    let start_pos = *pos;
    verify_len(*pos, len, 4)?;
    let marker_len = read_uint16(data, pos) as usize;
    let restart_interval = read_uint16(data, pos);
    jpg.restart_interval = restart_interval as u32;
    verify_marker_end(start_pos, marker_len, *pos)?;
    Ok(())
}

fn process_app(data: &[u8], pos: &mut usize, jpg: &mut JpegData) -> Status {
    let len = data.len();
    verify_len(*pos, len, 2)?;
    let marker_len = read_uint16(data, pos) as usize;
    verify_input_usize(marker_len, 2, 65535)?;
    verify_len(*pos, len, marker_len - 2)?;
    if *pos < 3 {
        return Err(StatusCode::GenericError);
    }
    // Save the marker type together with the app data.
    let app_str_start = *pos - 3;
    let app_str = data[app_str_start..app_str_start + marker_len + 1].to_vec();
    *pos += marker_len - 2;
    jpg.app_data.push(app_str);
    Ok(())
}

fn process_com(data: &[u8], pos: &mut usize, jpg: &mut JpegData) -> Status {
    let len = data.len();
    verify_len(*pos, len, 2)?;
    let marker_len = read_uint16(data, pos) as usize;
    verify_input_usize(marker_len, 2, 65535)?;
    verify_len(*pos, len, marker_len - 2)?;
    if *pos < 3 {
        return Err(StatusCode::GenericError);
    }
    let com_str_start = *pos - 3;
    let com_str = data[com_str_start..com_str_start + marker_len + 1].to_vec();
    *pos += marker_len - 2;
    jpg.com_data.push(com_str);
    Ok(())
}

struct BitReaderState<'a> {
    data: &'a [u8],
    pos: usize,
    val: u64,
    bits_left: i32,
    next_marker_pos: usize,
}

impl<'a> BitReaderState<'a> {
    fn new(data: &'a [u8], pos: usize) -> Self {
        let mut s = Self {
            data,
            pos: 0,
            val: 0,
            bits_left: 0,
            next_marker_pos: 0,
        };
        s.reset(pos);
        s
    }

    fn reset(&mut self, pos: usize) {
        self.pos = pos;
        self.val = 0;
        self.bits_left = 0;
        self.next_marker_pos = self.data.len() - 2;
        self.fill_bit_window();
    }

    fn get_next_byte(&mut self) -> u8 {
        if self.pos >= self.next_marker_pos {
            self.pos += 1;
            return 0;
        }
        let c = self.data[self.pos];
        self.pos += 1;
        if c == 0xff {
            let escape = self.data[self.pos];
            if escape == 0 {
                self.pos += 1;
            } else {
                // 0xff followed by a non-zero byte: start of the next marker segment.
                self.next_marker_pos = self.pos - 1;
            }
        }
        c
    }

    fn fill_bit_window(&mut self) {
        if self.bits_left <= 16 {
            while self.bits_left <= 56 {
                self.val <<= 8;
                self.val |= u64::from(self.get_next_byte());
                self.bits_left += 8;
            }
        }
    }

    fn read_bits(&mut self, nbits: i32) -> i32 {
        self.fill_bit_window();
        let val = (self.val >> (self.bits_left - nbits)) & ((1u64 << nbits) - 1);
        self.bits_left -= nbits;
        val as i32
    }

    fn finish_stream(&mut self, jpg: &mut JpegData, pos: &mut usize) -> Status {
        let npadbits = self.bits_left & 7;
        if npadbits > 0 {
            let padmask = (1u64 << npadbits) - 1;
            let padbits = (self.val >> (self.bits_left - npadbits)) & padmask;
            if padbits != padmask {
                jpg.has_zero_padding_bit = true;
            }
            for i in (0..npadbits).rev() {
                jpg.padding_bits.push(((padbits >> i) & 1) as u8);
            }
        }
        // Give back bytes that we did not use.
        let mut unused_bytes_left = self.bits_left >> 3;
        while unused_bytes_left > 0 {
            unused_bytes_left -= 1;
            self.pos -= 1;
            // If we give back a 0 byte, check if it was a 0xff/0x00 escape sequence.
            if self.pos > 0
                && self.pos < self.next_marker_pos
                && self.data[self.pos] == 0
                && self.data[self.pos - 1] == 0xff
            {
                self.pos -= 1;
            }
        }
        if self.pos > self.next_marker_pos {
            return Err(StatusCode::GenericError);
        }
        *pos = self.pos;
        Ok(())
    }
}

fn read_symbol(table: &[HuffmanTableEntry], br: &mut BitReaderState<'_>) -> i32 {
    br.fill_bit_window();
    let val = ((br.val >> (br.bits_left - 8)) & 0xff) as usize;
    let mut idx = val;
    let nbits = i32::from(table[idx].bits) - 8;
    if nbits > 0 {
        br.bits_left -= 8;
        idx += usize::from(table[idx].value);
        let val2 = ((br.val >> (br.bits_left - nbits)) & ((1u64 << nbits) - 1)) as usize;
        idx += val2;
    }
    br.bits_left -= i32::from(table[idx].bits);
    i32::from(table[idx].value)
}

#[inline]
fn huff_extend(x: i32, s: i32) -> i32 {
    debug_assert!(s >= 1);
    let half = 1 << (s - 1);
    if x >= half {
        debug_assert!(x < (1 << s));
        x
    } else {
        x - (1 << s) + 1
    }
}

#[expect(
    clippy::too_many_arguments,
    reason = "Preserve the source DecodeDCTBlock parameters."
)]
fn decode_dct_block(
    dc_huff: &[HuffmanTableEntry],
    ac_huff: &[HuffmanTableEntry],
    mut ss: i32,
    se: i32,
    al: i32,
    eobrun: &mut i32,
    reset_state: &mut bool,
    num_zero_runs: &mut i32,
    br: &mut BitReaderState<'_>,
    last_dc_coeff: &mut i16,
    coeffs: &mut [i16],
) -> Status {
    let am = 1i32 << al;
    let eobrun_allowed = ss > 0;
    if ss == 0 {
        let s = read_symbol(dc_huff, br);
        if s >= JPEG_DC_ALPHABET_SIZE as i32 {
            return Err(StatusCode::GenericError);
        }
        let diff = if s > 0 {
            let bits = br.read_bits(s);
            huff_extend(bits, s)
        } else {
            0
        };
        let coeff = diff + i32::from(*last_dc_coeff);
        let dc_coeff = coeff * am;
        coeffs[0] = dc_coeff as i16;
        if dc_coeff != i32::from(coeffs[0]) {
            return Err(StatusCode::GenericError);
        }
        *last_dc_coeff = coeff as i16;
        ss += 1;
    }
    if ss > se {
        return Ok(());
    }
    if *eobrun > 0 {
        *eobrun -= 1;
        return Ok(());
    }
    *num_zero_runs = 0;
    let mut k = ss;
    while k <= se {
        let sr = read_symbol(ac_huff, br);
        if sr >= JPEG_HUFFMAN_ALPHABET_SIZE as i32 {
            return Err(StatusCode::GenericError);
        }
        let r = sr >> 4;
        let s = sr & 15;
        if s > 0 {
            k += r;
            if k > se {
                return Err(StatusCode::GenericError);
            }
            if s + al >= JPEG_DC_ALPHABET_SIZE as i32 {
                return Err(StatusCode::GenericError);
            }
            let bits = br.read_bits(s);
            let coeff = huff_extend(bits, s);
            coeffs[JPEG_NATURAL_ORDER[k as usize]] = (coeff * am) as i16;
            *num_zero_runs = 0;
        } else if r == 15 {
            k += 15;
            *num_zero_runs += 1;
        } else {
            if eobrun_allowed && k == ss && *eobrun == 0 {
                // Two end-of-block runs right after each other: force a state reset.
                *reset_state = true;
            }
            *eobrun = 1 << r;
            if r > 0 {
                if !eobrun_allowed {
                    return Err(StatusCode::GenericError);
                }
                *eobrun += br.read_bits(r);
            }
            break;
        }
        k += 1;
    }
    *eobrun = eobrun.wrapping_sub(1);
    Ok(())
}

#[expect(
    clippy::too_many_arguments,
    reason = "Preserve the source RefineDCTBlock parameters."
)]
fn refine_dct_block(
    ac_huff: &[HuffmanTableEntry],
    mut ss: i32,
    se: i32,
    al: i32,
    eobrun: &mut i32,
    reset_state: &mut bool,
    br: &mut BitReaderState<'_>,
    coeffs: &mut [i16],
) -> Status {
    let am = 1i32 << al;
    let eobrun_allowed = ss > 0;
    if ss == 0 {
        let s = br.read_bits(1);
        coeffs[0] |= (s * am) as i16;
        ss += 1;
    }
    if ss > se {
        return Ok(());
    }
    let p1 = am as i16;
    let m1 = (-am) as i16;
    let mut k = ss;
    let mut in_zero_run = false;
    if *eobrun <= 0 {
        while k <= se {
            let mut s = read_symbol(ac_huff, br);
            if s >= JPEG_HUFFMAN_ALPHABET_SIZE as i32 {
                return Err(StatusCode::GenericError);
            }
            let mut r = s >> 4;
            s &= 15;
            if s != 0 {
                if s != 1 {
                    return Err(StatusCode::GenericError);
                }
                s = if br.read_bits(1) != 0 {
                    i32::from(p1)
                } else {
                    i32::from(m1)
                };
                in_zero_run = false;
            } else {
                if r != 15 {
                    if eobrun_allowed && k == ss && *eobrun == 0 {
                        *reset_state = true;
                    }
                    *eobrun = 1 << r;
                    if r > 0 {
                        if !eobrun_allowed {
                            return Err(StatusCode::GenericError);
                        }
                        *eobrun += br.read_bits(r);
                    }
                    break;
                }
                in_zero_run = true;
            }
            loop {
                let nat = JPEG_NATURAL_ORDER[k as usize];
                let mut thiscoef = coeffs[nat];
                if thiscoef != 0 {
                    if br.read_bits(1) != 0 && (thiscoef & p1) == 0 {
                        if thiscoef >= 0 {
                            thiscoef = thiscoef.wrapping_add(p1);
                        } else {
                            thiscoef = thiscoef.wrapping_add(m1);
                        }
                    }
                    coeffs[nat] = thiscoef;
                } else {
                    r -= 1;
                    if r < 0 {
                        break;
                    }
                }
                k += 1;
                if k > se {
                    break;
                }
            }
            if s != 0 {
                if k > se {
                    return Err(StatusCode::GenericError);
                }
                coeffs[JPEG_NATURAL_ORDER[k as usize]] = s as i16;
            }
            k += 1;
        }
    }
    if in_zero_run {
        return Err(StatusCode::GenericError);
    }
    if *eobrun > 0 {
        while k <= se {
            let nat = JPEG_NATURAL_ORDER[k as usize];
            let mut thiscoef = coeffs[nat];
            if thiscoef != 0 {
                if br.read_bits(1) != 0 && (thiscoef & p1) == 0 {
                    if thiscoef >= 0 {
                        thiscoef = thiscoef.wrapping_add(p1);
                    } else {
                        thiscoef = thiscoef.wrapping_add(m1);
                    }
                }
                coeffs[nat] = thiscoef;
            }
            k += 1;
        }
    }
    *eobrun = eobrun.wrapping_sub(1);
    Ok(())
}

fn process_restart(
    data: &[u8],
    next_restart_marker: &mut i32,
    br: &mut BitReaderState<'_>,
    jpg: &mut JpegData,
) -> Status {
    let mut pos = 0usize;
    br.finish_stream(jpg, &mut pos)?;
    let expected_marker = 0xd0 + *next_restart_marker;
    expect_marker(data, pos)?;
    let marker = i32::from(data[pos + 1]);
    if marker != expected_marker {
        return Err(StatusCode::GenericError);
    }
    br.reset(pos + 2);
    *next_restart_marker = (*next_restart_marker + 1) & 0x7;
    Ok(())
}

fn process_scan(
    data: &[u8],
    dc_huff_lut: &[HuffmanTableEntry],
    ac_huff_lut: &[HuffmanTableEntry],
    scan_progression: &mut [[u16; DCT_BLOCK_SIZE]; MAX_COMPONENTS],
    is_progressive: bool,
    pos: &mut usize,
    jpg: &mut JpegData,
) -> Status {
    let len = data.len();
    process_sos(data, pos, jpg)?;
    let scan_idx = jpg.scan_info.len() - 1;
    let scan_num_components = jpg.scan_info[scan_idx].num_components as usize;
    let scan_components = jpg.scan_info[scan_idx].components;
    let is_interleaved = scan_num_components > 1;
    let mut max_h_samp_factor = 1i32;
    let mut max_v_samp_factor = 1i32;
    for component in &jpg.components {
        max_h_samp_factor = max_h_samp_factor.max(component.h_samp_factor);
        max_v_samp_factor = max_v_samp_factor.max(component.v_samp_factor);
    }

    let (mcus_per_row, mcu_rows) = if !is_interleaved {
        let c = &jpg.components[scan_components[0].comp_idx as usize];
        (
            div_ceil_i32(jpg.width * c.h_samp_factor, 8 * max_h_samp_factor),
            div_ceil_i32(jpg.height * c.v_samp_factor, 8 * max_v_samp_factor),
        )
    } else {
        (
            div_ceil_i32(jpg.width, max_h_samp_factor * 8),
            div_ceil_i32(jpg.height, max_v_samp_factor * 8),
        )
    };

    let mut last_dc_coeff = [0i16; MAX_COMPONENTS];
    let mut br = BitReaderState::new(data, *pos);
    let mut restarts_to_go = jpg.restart_interval as i32;
    let mut next_restart_marker = 0i32;
    let mut eobrun = -1i32;
    let mut block_scan_index = 0u32;
    let al = if is_progressive {
        jpg.scan_info[scan_idx].al as i32
    } else {
        0
    };
    let ah = if is_progressive {
        jpg.scan_info[scan_idx].ah as i32
    } else {
        0
    };
    let ss = if is_progressive {
        jpg.scan_info[scan_idx].ss as i32
    } else {
        0
    };
    let se = if is_progressive {
        jpg.scan_info[scan_idx].se as i32
    } else {
        63
    };
    let scan_bitmask: u16 = if ah == 0 {
        0xffffu16.wrapping_shl(al as u32)
    } else {
        1u16.wrapping_shl(al as u32)
    };
    let refinement_bitmask: u16 = ((1u32 << (al as u32)) - 1) as u16;
    for comp in &scan_components[..scan_num_components] {
        let comp_idx = comp.comp_idx as usize;
        for slot in &mut scan_progression[comp_idx][(ss as usize)..=(se as usize)] {
            if (*slot & scan_bitmask) != 0 {
                return Err(StatusCode::GenericError);
            }
            if (*slot & refinement_bitmask) != 0 {
                return Err(StatusCode::GenericError);
            }
            *slot |= scan_bitmask;
        }
    }
    if al > 10 {
        return Err(StatusCode::GenericError);
    }

    for c in &mut jpg.components {
        if c.coeffs.is_empty() {
            let num_blocks = u64::from(c.width_in_blocks) * u64::from(c.height_in_blocks);
            let total_coeffs = num_blocks
                .checked_mul(DCT_BLOCK_SIZE as u64)
                .and_then(|n| usize::try_from(n).ok())
                .ok_or(StatusCode::GenericError)?;
            c.coeffs
                .try_reserve_exact(total_coeffs)
                .map_err(|_| StatusCode::GenericError)?;
            c.coeffs.resize(total_coeffs, 0);
        }
    }

    for mcu_y in 0..mcu_rows {
        for mcu_x in 0..mcus_per_row {
            // Handle restart intervals.
            if jpg.restart_interval > 0 {
                if restarts_to_go == 0 {
                    process_restart(data, &mut next_restart_marker, &mut br, jpg)?;
                    restarts_to_go = jpg.restart_interval as i32;
                    last_dc_coeff = [0i16; MAX_COMPONENTS];
                    if eobrun > 0 {
                        return Err(StatusCode::GenericError);
                    }
                    eobrun = -1;
                }
                restarts_to_go -= 1;
            }
            // Decode one MCU.
            for si in &scan_components[..scan_num_components] {
                let comp_idx = si.comp_idx as usize;
                let dc_base = si.dc_tbl_idx as usize * JPEG_HUFFMAN_LUT_SIZE;
                let ac_base = si.ac_tbl_idx as usize * JPEG_HUFFMAN_LUT_SIZE;
                let dc_lut = &dc_huff_lut[dc_base..dc_base + JPEG_HUFFMAN_LUT_SIZE];
                let ac_lut = &ac_huff_lut[ac_base..ac_base + JPEG_HUFFMAN_LUT_SIZE];
                let (nblocks_x, nblocks_y, width_in_blocks) = {
                    let c = &jpg.components[comp_idx];
                    (
                        if is_interleaved { c.h_samp_factor } else { 1 },
                        if is_interleaved { c.v_samp_factor } else { 1 },
                        c.width_in_blocks as usize,
                    )
                };
                for iy in 0..nblocks_y {
                    for ix in 0..nblocks_x {
                        let block_y = (mcu_y * nblocks_y + iy) as usize;
                        let block_x = (mcu_x * nblocks_x + ix) as usize;
                        let block_idx = block_y * width_in_blocks + block_x;
                        let mut reset_state = false;
                        let mut num_zero_runs = 0i32;
                        let coeff_start = block_idx * DCT_BLOCK_SIZE;
                        let coeffs = &mut jpg.components[comp_idx].coeffs
                            [coeff_start..coeff_start + DCT_BLOCK_SIZE];
                        if ah == 0 {
                            decode_dct_block(
                                dc_lut,
                                ac_lut,
                                ss,
                                se,
                                al,
                                &mut eobrun,
                                &mut reset_state,
                                &mut num_zero_runs,
                                &mut br,
                                &mut last_dc_coeff[comp_idx],
                                coeffs,
                            )?;
                        } else {
                            refine_dct_block(
                                ac_lut,
                                ss,
                                se,
                                al,
                                &mut eobrun,
                                &mut reset_state,
                                &mut br,
                                coeffs,
                            )?;
                        }
                        if reset_state {
                            jpg.scan_info[scan_idx].reset_points.push(block_scan_index);
                        }
                        if num_zero_runs > 0 {
                            jpg.scan_info[scan_idx]
                                .extra_zero_runs
                                .push(ExtraZeroRunInfo {
                                    block_idx: block_scan_index,
                                    num_extra_zero_runs: num_zero_runs as u32,
                                });
                        }
                        block_scan_index = block_scan_index.wrapping_add(1);
                    }
                }
            }
        }
    }
    if eobrun > 0 {
        return Err(StatusCode::GenericError);
    }
    br.finish_stream(jpg, pos)?;
    if *pos > len {
        return Err(StatusCode::GenericError);
    }
    Ok(())
}

/// Changes `quant_idx` of each component to refer to its index in `jpg.quant`.
fn fixup_indexes(jpg: &mut JpegData) -> Status {
    for c in &mut jpg.components {
        let mut found_index = false;
        for (j, q) in jpg.quant.iter().enumerate() {
            if q.index == c.quant_idx {
                c.quant_idx = j as u32;
                found_index = true;
                break;
            }
        }
        if !found_index {
            return Err(StatusCode::GenericError);
        }
    }
    Ok(())
}

fn find_next_marker(data: &[u8], mut pos: usize) -> usize {
    // kIsValidMarker[i] == 1 means (0xc0 + i) is a valid marker.
    const IS_VALID_MARKER: [u8; 64] = [
        1, 1, 1, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 1, 1, 1, 1, 0, 1, 1, 1, 0, 1,
        0, 0, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 1, 0,
    ];
    let len = data.len();
    let mut num_skipped = 0usize;
    while pos + 1 < len
        && (data[pos] != 0xff
            || data[pos + 1] < 0xc0
            || IS_VALID_MARKER[usize::from(data[pos + 1] - 0xc0)] == 0)
    {
        pos += 1;
        num_skipped += 1;
    }
    num_skipped
}

/// Parses the JPEG stream in `data` and fills `*jpg` with the parsed
/// information (`ReadJpeg` from `enc_jpeg_data_reader.cc`).
pub fn read_jpeg(data: &[u8], mode: JpegReadMode, jpg: &mut JpegData) -> Status {
    let len = data.len();
    let mut pos = 0usize;
    // Check SOI marker.
    expect_marker(data, pos)?;
    let mut marker = data[pos + 1];
    pos += 2;
    if marker != 0xd8 {
        return Err(StatusCode::GenericError);
    }
    let lut_size = MAX_HUFFMAN_TABLES * JPEG_HUFFMAN_LUT_SIZE;
    let mut dc_huff_lut = vec![HuffmanTableEntry::default(); lut_size];
    let mut ac_huff_lut = vec![HuffmanTableEntry::default(); lut_size];
    let mut found_sof = false;
    let mut found_sos = false;
    let mut found_dri = false;
    let mut scan_progression = [[0u16; DCT_BLOCK_SIZE]; MAX_COMPONENTS];

    jpg.padding_bits.clear();
    let mut is_progressive = false;
    loop {
        // Read next marker.
        let num_skipped = find_next_marker(data, pos);
        if num_skipped > 0 {
            // Fake marker indicating arbitrary in-between-markers data.
            jpg.marker_order.push(0xff);
            jpg.inter_marker_data
                .push(data[pos..pos + num_skipped].to_vec());
            pos += num_skipped;
        }
        expect_marker(data, pos)?;
        marker = data[pos + 1];
        pos += 2;
        match marker {
            0xc0..=0xc2 => {
                is_progressive = marker == 0xc2;
                process_sof(data, mode, &mut pos, jpg)?;
                found_sof = true;
            }
            0xc4 => {
                process_dht(
                    data,
                    mode,
                    &mut dc_huff_lut,
                    &mut ac_huff_lut,
                    &mut pos,
                    jpg,
                )?;
            }
            0xd0..=0xd7 => {
                // RST markers do not have any data.
            }
            0xd9 => {
                // Found end marker.
            }
            0xda => {
                if mode == JpegReadMode::ReadAll {
                    process_scan(
                        data,
                        &dc_huff_lut,
                        &ac_huff_lut,
                        &mut scan_progression,
                        is_progressive,
                        &mut pos,
                        jpg,
                    )?;
                }
                found_sos = true;
            }
            0xdb => {
                process_dqt(data, &mut pos, jpg)?;
            }
            0xdd => {
                process_dri(data, &mut pos, &mut found_dri, jpg)?;
            }
            0xe0..=0xef => {
                if mode != JpegReadMode::ReadTables {
                    process_app(data, &mut pos, jpg)?;
                }
            }
            0xfe => {
                if mode != JpegReadMode::ReadTables {
                    process_com(data, &mut pos, jpg)?;
                }
            }
            _ => {
                return Err(StatusCode::GenericError);
            }
        }
        jpg.marker_order.push(marker);
        if mode == JpegReadMode::ReadHeader && found_sof {
            break;
        }
        if marker == 0xd9 {
            break;
        }
    }

    if !found_sof || !found_sos {
        return Err(StatusCode::GenericError);
    }

    // Supplemental checks.
    if mode == JpegReadMode::ReadAll {
        if pos < len {
            jpg.tail_data = data[pos..len].to_vec();
        }
        fixup_indexes(jpg)?;
        if jpg.huffman_code.is_empty() {
            return Err(StatusCode::GenericError);
        }
        if jpg.huffman_code.len() >= MAX_DHT_MARKERS {
            return Err(StatusCode::GenericError);
        }
    }
    Ok(())
}
