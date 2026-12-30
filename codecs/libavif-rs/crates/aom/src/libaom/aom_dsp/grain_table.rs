/*
 * Copyright (c) 2016, Alliance for Open Media. All rights reserved.
 *
 * This source code is subject to the terms of the BSD 2 Clause License and
 * the Alliance for Open Media Patent License 1.0. If the BSD 2 Clause License
 * was not distributed with this source code in the LICENSE file, you can
 * obtain it at www.aomedia.org/license/software. If the Alliance for Open
 * Media Patent License 1.0 was not distributed with this source code in the
 * PATENTS file, you can obtain it at www.aomedia.org/license/patent.
 */

/*!\file
 * \brief This file has the implementation details of the grain table.
 *
 * The file format is an ascii representation for readability and
 * editability. Array parameters are separated from the non-array
 * parameters and prefixed with a few characters to make for easy
 * localization with a parameter set. Each entry is prefixed with "E"
 * and the other parameters are only specified if "update-parms" is
 * non-zero.
 *
 * filmgrn1
 * E <start-time> <end-time> <apply-grain> <random-seed> <update-parms>
 *  p <ar_coeff_lag> <ar_coeff_shift> <grain_scale_shift> ...
 *  sY <num_y_points> <point_0_x> <point_0_y> ...
 *  sCb <num_cb_points> <point_0_x> <point_0_y> ...
 *  sCr <num_cr_points> <point_0_x> <point_0_y> ...
 *  cY <ar_coeff_y_0> ....
 *  cCb <ar_coeff_cb_0> ....
 *  cCr <ar_coeff_cr_0> ....
 * E <start-time> ...
 */

// Ported from upstream/aom/aom_dsp/grain_table.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use ::core::ffi::CStr;

use crate::aom::aom_codec::aom_internal_error;
use crate::aom_mem::aom_mem::{aom_free, aom_malloc};
use crate::types::*;

#[forbid(unsafe_code)]
mod core {
    use ::core::ffi::CStr;
    use ::core::fmt::Write as _;

    use crate::types::aom_film_grain_t;

    const FILE_MAGIC: &[u8; 8] = b"filmgrn1";

    #[derive(Clone, Copy)]
    pub(super) struct ParsedEntry {
        pub start_time: i64,
        pub end_time: i64,
        pub params: aom_film_grain_t,
    }

    #[derive(Debug, PartialEq, Eq)]
    pub(super) enum ParseError {
        InvalidMagic,
        EntryHeader(i32),
        EntryParams(i32),
        NumYPoints,
        YScalingPoints,
        NumCbPoints,
        CbScalingPoints,
        NumCrPoints,
        CrScalingPoints,
        YCoeffsHeader,
        YCoeffs,
        CbCoeffsHeader,
        CbCoeffs,
        CrCoeffsHeader,
        CrCoeffs,
    }

    impl ParseError {
        pub(super) fn c_message(self) -> (&'static CStr, Option<i32>) {
            match self {
                Self::InvalidMagic => (c"Unable to read (or invalid) file magic", None),
                Self::EntryHeader(n) => (c"Unable to read entry header. Read %d != 5", Some(n)),
                Self::EntryParams(n) => (c"Unable to read entry params. Read %d != 12", Some(n)),
                Self::NumYPoints => (c"Unable to read num y points", None),
                Self::YScalingPoints => (c"Unable to read y scaling points", None),
                Self::NumCbPoints => (c"Unable to read num cb points", None),
                Self::CbScalingPoints => (c"Unable to read cb scaling points", None),
                Self::NumCrPoints => (c"Unable to read num cr points", None),
                Self::CrScalingPoints => (c"Unable to read cr scaling points", None),
                Self::YCoeffsHeader => (c"Unable to read Y coeffs header (cY)", None),
                Self::YCoeffs => (c"Unable to read Y coeffs", None),
                Self::CbCoeffsHeader => (c"Unable to read Cb coeffs header (cCb)", None),
                Self::CbCoeffs => (c"Unable to read Cb coeffs", None),
                Self::CrCoeffsHeader => (c"Unable read to Cr coeffs header (cCr)", None),
                Self::CrCoeffs => (c"Unable to read Cr coeffs", None),
            }
        }
    }

    #[cfg(test)]
    pub(super) fn zero_film_grain() -> aom_film_grain_t {
        aom_film_grain_t {
            apply_grain: 0,
            update_parameters: 0,
            scaling_points_y: [[0; 2]; 14],
            num_y_points: 0,
            scaling_points_cb: [[0; 2]; 10],
            num_cb_points: 0,
            scaling_points_cr: [[0; 2]; 10],
            num_cr_points: 0,
            scaling_shift: 0,
            ar_coeff_lag: 0,
            ar_coeffs_y: [0; 24],
            ar_coeffs_cb: [0; 25],
            ar_coeffs_cr: [0; 25],
            ar_coeff_shift: 0,
            cb_mult: 0,
            cb_luma_mult: 0,
            cb_offset: 0,
            cr_mult: 0,
            cr_luma_mult: 0,
            cr_offset: 0,
            overlap_flag: 0,
            clip_to_restricted_range: 0,
            bit_depth: 0,
            chroma_scaling_from_luma: 0,
            grain_scale_shift: 0,
            random_seed: 0,
        }
    }

    /// Field-by-field comparison of `aom_film_grain_t` without reading struct
    /// padding bytes.
    pub(super) fn film_grain_eq(a: &aom_film_grain_t, b: &aom_film_grain_t) -> bool {
        a.apply_grain == b.apply_grain
            && a.update_parameters == b.update_parameters
            && a.scaling_points_y == b.scaling_points_y
            && a.num_y_points == b.num_y_points
            && a.scaling_points_cb == b.scaling_points_cb
            && a.num_cb_points == b.num_cb_points
            && a.scaling_points_cr == b.scaling_points_cr
            && a.num_cr_points == b.num_cr_points
            && a.scaling_shift == b.scaling_shift
            && a.ar_coeff_lag == b.ar_coeff_lag
            && a.ar_coeffs_y == b.ar_coeffs_y
            && a.ar_coeffs_cb == b.ar_coeffs_cb
            && a.ar_coeffs_cr == b.ar_coeffs_cr
            && a.ar_coeff_shift == b.ar_coeff_shift
            && a.cb_mult == b.cb_mult
            && a.cb_luma_mult == b.cb_luma_mult
            && a.cb_offset == b.cb_offset
            && a.cr_mult == b.cr_mult
            && a.cr_luma_mult == b.cr_luma_mult
            && a.cr_offset == b.cr_offset
            && a.overlap_flag == b.overlap_flag
            && a.clip_to_restricted_range == b.clip_to_restricted_range
            && a.bit_depth == b.bit_depth
            && a.chroma_scaling_from_luma == b.chroma_scaling_from_luma
            && a.grain_scale_shift == b.grain_scale_shift
            && a.random_seed == b.random_seed
    }

    #[derive(Debug, PartialEq, Eq)]
    enum ScanIntErr {
        Eof,
        Mismatch,
    }

    pub(super) struct GrainTableScanner<'a> {
        bytes: &'a [u8],
        pos: usize,
    }

    impl<'a> GrainTableScanner<'a> {
        pub(super) fn new(bytes: &'a [u8]) -> Result<Self, ParseError> {
            if bytes.len() < 9 || &bytes[..8] != FILE_MAGIC {
                return Err(ParseError::InvalidMagic);
            }
            Ok(Self { bytes, pos: 9 })
        }

        #[inline]
        pub(super) fn is_eof(&self) -> bool {
            self.pos >= self.bytes.len()
        }

        #[inline]
        fn is_c_space(b: u8) -> bool {
            matches!(b, b' ' | b'\t' | b'\n' | b'\r' | 0x0b | 0x0c)
        }

        fn skip_ws(&mut self) {
            while self.pos < self.bytes.len() && Self::is_c_space(self.bytes[self.pos]) {
                self.pos += 1;
            }
        }

        fn expect_lit(&mut self, lit: &[u8]) -> Result<(), ScanIntErr> {
            for &b in lit {
                if self.is_eof() {
                    return Err(ScanIntErr::Eof);
                }
                if self.bytes[self.pos] == b {
                    self.pos += 1;
                } else {
                    return Err(ScanIntErr::Mismatch);
                }
            }
            Ok(())
        }

        /// Mirrors C `fscanf(file, "\n\t<lit>")` for literal-only format strings:
        /// skips whitespace, consumes matching literal bytes, returns `Err(())`
        /// only on EOF (where C `fscanf` returns `EOF = -1 != 0`), and returns
        /// `Ok(())` on a non-EOF byte mismatch (where C `fscanf` returns `0`).
        fn scan_ws_and_optional_literal(&mut self, lit: &[u8]) -> Result<(), ()> {
            self.skip_ws();
            for &b in lit {
                if self.is_eof() {
                    return Err(());
                }
                if self.bytes[self.pos] == b {
                    self.pos += 1;
                } else {
                    return Ok(());
                }
            }
            Ok(())
        }

        /// Parses a signed decimal integer saturating to `i64::MIN..=i64::MAX`,
        /// matching C `strtoll` / `fscanf("%lld")` overflow clamping so large
        /// timestamps such as `2^63` or `2^64 - 1` stay positive (`i64::MAX`).
        fn parse_signed_i64(&mut self) -> Result<i64, ScanIntErr> {
            self.skip_ws();
            if self.is_eof() {
                return Err(ScanIntErr::Eof);
            }
            let start = self.pos;
            let neg = match self.bytes[self.pos] {
                b'-' => {
                    self.pos += 1;
                    true
                }
                b'+' => {
                    self.pos += 1;
                    false
                }
                _ => false,
            };
            let digit_start = self.pos;
            let mut acc = 0i64;
            while self.pos < self.bytes.len() && self.bytes[self.pos].is_ascii_digit() {
                let d = (self.bytes[self.pos] - b'0') as i64;
                acc = if neg {
                    acc.saturating_mul(10).saturating_sub(d)
                } else {
                    acc.saturating_mul(10).saturating_add(d)
                };
                self.pos += 1;
            }
            if self.pos == digit_start {
                self.pos = start;
                return Err(ScanIntErr::Mismatch);
            }
            Ok(acc)
        }

        fn parse_i32(&mut self) -> Result<i32, ScanIntErr> {
            self.parse_signed_i64().map(|v| v as i32)
        }

        fn parse_u16(&mut self) -> Result<u16, ScanIntErr> {
            self.parse_signed_i64().map(|v| v as u16)
        }

        /// Reads a single grain table entry directly into `(start_time, end_time, pars)`.
        ///
        /// Matches upstream `grain_table_entry_read` `fscanf` semantics, with one
        /// intentional safety guard: negative or out-of-bounds scaling-point counts
        /// (`num_y_points > 14`, `num_cb_points > 10`, `num_cr_points > 10`) and
        /// AR lag values whose coefficient count exceeds the fixed `aom_film_grain_t`
        /// arrays (`ar_coeffs_y[24]`, `ar_coeffs_cb[25]`, `ar_coeffs_cr[25]`) are
        /// rejected with `AOM_CODEC_ERROR` rather than overflowing the struct arrays
        /// or panicking later in `bitstream.rs`.
        pub(super) fn read_entry(
            &mut self,
            start_time_out: &mut i64,
            end_time_out: &mut i64,
            pars: &mut aom_film_grain_t,
        ) -> Result<(), ParseError> {
            match self.expect_lit(b"E") {
                Ok(()) => {}
                Err(ScanIntErr::Eof) => return Err(ParseError::EntryHeader(-1)),
                Err(ScanIntErr::Mismatch) => return Err(ParseError::EntryHeader(0)),
            }
            let start_time = match self.parse_signed_i64() {
                Ok(v) => v,
                Err(ScanIntErr::Eof) => return Err(ParseError::EntryHeader(-1)),
                Err(ScanIntErr::Mismatch) => return Err(ParseError::EntryHeader(0)),
            };
            *start_time_out = start_time;
            let Ok(end_time) = self.parse_signed_i64() else {
                return Err(ParseError::EntryHeader(1));
            };
            *end_time_out = end_time;
            let Ok(apply_grain) = self.parse_i32() else {
                return Err(ParseError::EntryHeader(2));
            };
            pars.apply_grain = apply_grain;
            let Ok(random_seed) = self.parse_u16() else {
                return Err(ParseError::EntryHeader(3));
            };
            pars.random_seed = random_seed;
            let Ok(update_parameters) = self.parse_i32() else {
                return Err(ParseError::EntryHeader(4));
            };
            pars.update_parameters = update_parameters;
            self.skip_ws();

            if update_parameters != 0 {
                match self.expect_lit(b"p") {
                    Ok(()) => {}
                    Err(ScanIntErr::Eof) => return Err(ParseError::EntryParams(-1)),
                    Err(ScanIntErr::Mismatch) => return Err(ParseError::EntryParams(0)),
                }
                let param_slots: [&mut i32; 12] = [
                    &mut pars.ar_coeff_lag,
                    &mut pars.ar_coeff_shift,
                    &mut pars.grain_scale_shift,
                    &mut pars.scaling_shift,
                    &mut pars.chroma_scaling_from_luma,
                    &mut pars.overlap_flag,
                    &mut pars.cb_mult,
                    &mut pars.cb_luma_mult,
                    &mut pars.cb_offset,
                    &mut pars.cr_mult,
                    &mut pars.cr_luma_mult,
                    &mut pars.cr_offset,
                ];
                for (k, slot) in param_slots.into_iter().enumerate() {
                    match self.parse_i32() {
                        Ok(v) => *slot = v,
                        Err(ScanIntErr::Eof) if k == 0 => return Err(ParseError::EntryParams(-1)),
                        Err(_) => return Err(ParseError::EntryParams(k as i32)),
                    }
                }
                self.skip_ws();

                self.skip_ws();
                if self.expect_lit(b"sY").is_err() {
                    return Err(ParseError::NumYPoints);
                }
                let Ok(num_y_points) = self.parse_i32() else {
                    return Err(ParseError::NumYPoints);
                };
                self.skip_ws();
                // Intentional safety guard: reject negative or oversized counts
                // that would overflow `scaling_points_y[14]` or panic in `bitstream.rs`.
                if num_y_points < 0 || num_y_points as usize > pars.scaling_points_y.len() {
                    return Err(ParseError::YScalingPoints);
                }
                pars.num_y_points = num_y_points;
                for i in 0..num_y_points as usize {
                    let Ok(x) = self.parse_i32() else {
                        return Err(ParseError::YScalingPoints);
                    };
                    pars.scaling_points_y[i][0] = x;
                    let Ok(y) = self.parse_i32() else {
                        return Err(ParseError::YScalingPoints);
                    };
                    pars.scaling_points_y[i][1] = y;
                }

                self.skip_ws();
                if self.expect_lit(b"sCb").is_err() {
                    return Err(ParseError::NumCbPoints);
                }
                let Ok(num_cb_points) = self.parse_i32() else {
                    return Err(ParseError::NumCbPoints);
                };
                // Intentional safety guard: reject negative or oversized counts
                // that would overflow `scaling_points_cb[10]` or panic in `bitstream.rs`.
                if num_cb_points < 0 || num_cb_points as usize > pars.scaling_points_cb.len() {
                    return Err(ParseError::CbScalingPoints);
                }
                pars.num_cb_points = num_cb_points;
                for i in 0..num_cb_points as usize {
                    let Ok(x) = self.parse_i32() else {
                        return Err(ParseError::CbScalingPoints);
                    };
                    pars.scaling_points_cb[i][0] = x;
                    let Ok(y) = self.parse_i32() else {
                        return Err(ParseError::CbScalingPoints);
                    };
                    pars.scaling_points_cb[i][1] = y;
                }

                self.skip_ws();
                if self.expect_lit(b"sCr").is_err() {
                    return Err(ParseError::NumCrPoints);
                }
                let Ok(num_cr_points) = self.parse_i32() else {
                    return Err(ParseError::NumCrPoints);
                };
                // Intentional safety guard: reject negative or oversized counts
                // that would overflow `scaling_points_cr[10]` or panic in `bitstream.rs`.
                if num_cr_points < 0 || num_cr_points as usize > pars.scaling_points_cr.len() {
                    return Err(ParseError::CrScalingPoints);
                }
                pars.num_cr_points = num_cr_points;
                for i in 0..num_cr_points as usize {
                    let Ok(x) = self.parse_i32() else {
                        return Err(ParseError::CrScalingPoints);
                    };
                    pars.scaling_points_cr[i][0] = x;
                    let Ok(y) = self.parse_i32() else {
                        return Err(ParseError::CrScalingPoints);
                    };
                    pars.scaling_points_cr[i][1] = y;
                }

                if self.scan_ws_and_optional_literal(b"cY").is_err() {
                    return Err(ParseError::YCoeffsHeader);
                }
                let Some(n) = pars
                    .ar_coeff_lag
                    .checked_add(1)
                    .and_then(|v| pars.ar_coeff_lag.checked_mul(v))
                    .and_then(|v| v.checked_mul(2))
                else {
                    return Err(ParseError::YCoeffs);
                };
                if n < 0 || n as usize > pars.ar_coeffs_y.len() {
                    return Err(ParseError::YCoeffs);
                }
                for i in 0..n as usize {
                    let Ok(v) = self.parse_i32() else {
                        return Err(ParseError::YCoeffs);
                    };
                    pars.ar_coeffs_y[i] = v;
                }

                if self.scan_ws_and_optional_literal(b"cCb").is_err() {
                    return Err(ParseError::CbCoeffsHeader);
                }
                for i in 0..n as usize + 1 {
                    let Ok(v) = self.parse_i32() else {
                        return Err(ParseError::CbCoeffs);
                    };
                    pars.ar_coeffs_cb[i] = v;
                }

                if self.scan_ws_and_optional_literal(b"cCr").is_err() {
                    return Err(ParseError::CrCoeffsHeader);
                }
                for i in 0..n as usize + 1 {
                    let Ok(v) = self.parse_i32() else {
                        return Err(ParseError::CrCoeffs);
                    };
                    pars.ar_coeffs_cr[i] = v;
                }
                self.skip_ws();
            }

            Ok(())
        }
    }

    pub(super) fn format_grain_table(entries: &[ParsedEntry]) -> String {
        let mut out = String::from("filmgrn1\n");
        for entry in entries {
            let pars = &entry.params;
            let _ = writeln!(
                out,
                "E {} {} {} {} {}",
                entry.start_time,
                entry.end_time,
                pars.apply_grain,
                pars.random_seed as i32,
                pars.update_parameters,
            );
            if pars.update_parameters != 0 {
                let _ = writeln!(
                    out,
                    "\tp {} {} {} {} {} {} {} {} {} {} {} {}",
                    pars.ar_coeff_lag,
                    pars.ar_coeff_shift,
                    pars.grain_scale_shift,
                    pars.scaling_shift,
                    pars.chroma_scaling_from_luma,
                    pars.overlap_flag,
                    pars.cb_mult,
                    pars.cb_luma_mult,
                    pars.cb_offset,
                    pars.cr_mult,
                    pars.cr_luma_mult,
                    pars.cr_offset,
                );
                let _ = write!(out, "\tsY {} ", pars.num_y_points);
                for i in 0..pars.num_y_points.max(0) as usize {
                    let _ = write!(
                        out,
                        " {} {}",
                        pars.scaling_points_y[i][0], pars.scaling_points_y[i][1]
                    );
                }
                let _ = write!(out, "\n\tsCb {}", pars.num_cb_points);
                for i in 0..pars.num_cb_points.max(0) as usize {
                    let _ = write!(
                        out,
                        " {} {}",
                        pars.scaling_points_cb[i][0], pars.scaling_points_cb[i][1]
                    );
                }
                let _ = write!(out, "\n\tsCr {}", pars.num_cr_points);
                for i in 0..pars.num_cr_points.max(0) as usize {
                    let _ = write!(
                        out,
                        " {} {}",
                        pars.scaling_points_cr[i][0], pars.scaling_points_cr[i][1]
                    );
                }
                let _ = write!(out, "\n\tcY");
                let n = 2 * pars.ar_coeff_lag * (pars.ar_coeff_lag + 1);
                for i in 0..n.max(0) as usize {
                    let _ = write!(out, " {}", pars.ar_coeffs_y[i]);
                }
                let _ = write!(out, "\n\tcCb");
                for i in 0..n.max(0) as usize + 1 {
                    let _ = write!(out, " {}", pars.ar_coeffs_cb[i]);
                }
                let _ = write!(out, "\n\tcCr");
                for i in 0..n.max(0) as usize + 1 {
                    let _ = write!(out, " {}", pars.ar_coeffs_cr[i]);
                }
                out.push('\n');
            }
        }
        out
    }

    pub(super) fn path_from_c_bytes(bytes: &[u8]) -> Option<std::path::PathBuf> {
        #[cfg(unix)]
        {
            use std::ffi::OsStr;
            use std::os::unix::ffi::OsStrExt;
            Some(std::path::PathBuf::from(OsStr::from_bytes(bytes)))
        }
        #[cfg(not(unix))]
        {
            ::core::str::from_utf8(bytes)
                .ok()
                .map(std::path::PathBuf::from)
        }
    }
    /// Drives incremental grain-table parsing so each entry slot is allocated
    /// and linked before its contents are parsed (matching upstream
    /// `grain_table.c`, where earlier valid entries survive a later parse error
    /// or trailing garbage).
    pub(super) fn parse_grain_table_stream<E>(
        bytes: &[u8],
        mut on_entry: impl FnMut(&mut GrainTableScanner<'_>) -> Result<(), E>,
    ) -> Result<(), E>
    where
        E: From<ParseError>,
    {
        let mut scanner = GrainTableScanner::new(bytes)?;
        while !scanner.is_eof() {
            on_entry(&mut scanner)?;
        }
        Ok(())
    }
}

// SAFETY: caller guarantees `t` points to a valid `aom_film_grain_table_t` and
// `grain` points to an initialized `aom_film_grain_t`.
pub unsafe extern "C-unwind" fn aom_film_grain_table_append(
    t: *mut aom_film_grain_table_t,
    time_stamp: i64,
    end_time: i64,
    grain: *const aom_film_grain_t,
) {
    let tail = (*t).tail;
    if tail.is_null() || !core::film_grain_eq(&*grain, &(*tail).params) {
        let new_tail = aom_malloc(::core::mem::size_of::<aom_film_grain_table_entry_t>())
            as *mut aom_film_grain_table_entry_t;
        if new_tail.is_null() {
            return;
        }
        ::core::ptr::write_bytes(new_tail, 0, 1);
        if !tail.is_null() {
            (*tail).next = new_tail;
        }
        if (*t).head.is_null() {
            (*t).head = new_tail;
        }
        (*t).tail = new_tail;
        (*new_tail).start_time = time_stamp;
        (*new_tail).end_time = end_time;
        (*new_tail).params = *grain;
    } else {
        if end_time > (*tail).end_time {
            (*tail).end_time = end_time;
        }
        if time_stamp < (*tail).start_time {
            (*tail).start_time = time_stamp;
        }
    }
}

// SAFETY: caller guarantees `t` points to a valid `aom_film_grain_table_t` and
// `grain` is either null or points to a writable `aom_film_grain_t` whose
// `random_seed` field is initialized.
pub unsafe extern "C-unwind" fn aom_film_grain_table_lookup(
    t: *mut aom_film_grain_table_t,
    time_stamp: i64,
    end_time: i64,
    erase: i32,
    grain: *mut aom_film_grain_t,
) -> i32 {
    let mut entry = (*t).head;
    let mut prev_entry: *mut aom_film_grain_table_entry_t = ::core::ptr::null_mut();
    let random_seed = if !grain.is_null() {
        let seed = (&raw const (*grain).random_seed).read();
        ::core::ptr::write_bytes(grain, 0, 1);
        seed
    } else {
        0u16
    };

    while !entry.is_null() {
        let next = (*entry).next;
        if time_stamp >= (*entry).start_time && time_stamp < (*entry).end_time {
            if !grain.is_null() {
                *grain = (*entry).params;
                if time_stamp != 0 {
                    (*grain).random_seed = random_seed;
                }
            }
            if erase == 0 {
                return 1;
            }
            let entry_end_time = (*entry).end_time;
            if time_stamp <= (*entry).start_time && end_time >= (*entry).end_time {
                if (*t).tail == entry {
                    (*t).tail = prev_entry;
                }
                if !prev_entry.is_null() {
                    (*prev_entry).next = next;
                } else {
                    (*t).head = next;
                }
                aom_free(entry.cast());
            } else if time_stamp <= (*entry).start_time && end_time < (*entry).end_time {
                (*entry).start_time = end_time;
            } else if time_stamp > (*entry).start_time && end_time >= (*entry).end_time {
                (*entry).end_time = time_stamp;
            } else {
                let new_entry = aom_malloc(::core::mem::size_of::<aom_film_grain_table_entry_t>())
                    as *mut aom_film_grain_table_entry_t;
                if new_entry.is_null() {
                    return 0;
                }
                (*new_entry).next = next;
                (*new_entry).start_time = end_time;
                (*new_entry).end_time = (*entry).end_time;
                (*new_entry).params = (*entry).params;
                (*entry).next = new_entry;
                (*entry).end_time = time_stamp;
                if (*t).tail == entry {
                    (*t).tail = new_entry;
                }
            }
            if end_time > entry_end_time {
                aom_film_grain_table_lookup(
                    t,
                    entry_end_time,
                    end_time,
                    1,
                    ::core::ptr::null_mut(),
                );
            }
            return 1;
        }
        prev_entry = entry;
        entry = next;
    }
    0
}

// SAFETY: caller guarantees `t` points to a valid `aom_film_grain_table_t`,
// `filename` points to a NUL-terminated path string, and `error_info` points
// to a valid `aom_internal_error_info`.
pub unsafe extern "C-unwind" fn aom_film_grain_table_read(
    t: *mut aom_film_grain_table_t,
    filename: *const ::core::ffi::c_char,
    error_info: *mut aom_internal_error_info,
) -> aom_codec_err_t {
    (*error_info).error_code = AOM_CODEC_OK;
    if filename.is_null() {
        (*error_info).error_code = AOM_CODEC_ERROR;
        return AOM_CODEC_ERROR;
    }
    let Some(path) = core::path_from_c_bytes(CStr::from_ptr(filename).to_bytes()) else {
        (*error_info).error_code = AOM_CODEC_ERROR;
        return AOM_CODEC_ERROR;
    };
    let Ok(bytes) = std::fs::read(&path) else {
        (*error_info).error_code = AOM_CODEC_ERROR;
        return AOM_CODEC_ERROR;
    };
    (*error_info).setjmp = 1;
    let _ = crate::jump::scope((&raw mut (*error_info).jmp).cast(), || {
        let mut prev_entry: *mut aom_film_grain_table_entry_t = ::core::ptr::null_mut();
        let res: Result<(), core::ParseError> = core::parse_grain_table_stream(&bytes, |scanner| {
            // Allocate and link each entry incrementally before parsing, matching
            // upstream `grain_table.c` so earlier valid entries survive if a later
            // entry is malformed or followed by trailing garbage.
            let entry = aom_malloc(::core::mem::size_of::<aom_film_grain_table_entry_t>())
                as *mut aom_film_grain_table_entry_t;
            if entry.is_null() {
                aom_internal_error(
                    error_info,
                    AOM_CODEC_MEM_ERROR,
                    c"Unable to allocate grain table entry".as_ptr(),
                );
            }
            ::core::ptr::write_bytes(entry, 0, 1);
            (*entry).next = ::core::ptr::null_mut();
            if !prev_entry.is_null() {
                (*prev_entry).next = entry;
            }
            if (*t).head.is_null() {
                (*t).head = entry;
            }
            (*t).tail = entry;
            prev_entry = entry;

            let entry_ref = &mut *entry;
            scanner.read_entry(
                &mut entry_ref.start_time,
                &mut entry_ref.end_time,
                &mut entry_ref.params,
            )
        });
        if let Err(err) = res {
            let (msg, count) = err.c_message();
            match count {
                Some(n) => aom_internal_error(error_info, AOM_CODEC_ERROR, msg.as_ptr(), n),
                None => aom_internal_error(error_info, AOM_CODEC_ERROR, msg.as_ptr()),
            }
        }
    });
    (*error_info).setjmp = 0;
    (*error_info).error_code
}

// SAFETY: caller guarantees `t` points to a valid `aom_film_grain_table_t`,
// `filename` points to a NUL-terminated path string, and `error_info` points
// to a valid `aom_internal_error_info`.
pub unsafe extern "C-unwind" fn aom_film_grain_table_write(
    t: *const aom_film_grain_table_t,
    filename: *const ::core::ffi::c_char,
    error_info: *mut aom_internal_error_info,
) -> aom_codec_err_t {
    (*error_info).error_code = AOM_CODEC_OK;
    if filename.is_null() {
        (*error_info).error_code = AOM_CODEC_ERROR;
        return AOM_CODEC_ERROR;
    }
    let Some(path) = core::path_from_c_bytes(CStr::from_ptr(filename).to_bytes()) else {
        (*error_info).error_code = AOM_CODEC_ERROR;
        return AOM_CODEC_ERROR;
    };
    let mut entries = Vec::new();
    let mut cur = (*t).head;
    while !cur.is_null() {
        entries.push(core::ParsedEntry {
            start_time: (*cur).start_time,
            end_time: (*cur).end_time,
            params: (*cur).params,
        });
        cur = (*cur).next;
    }
    let formatted = core::format_grain_table(&entries);
    if std::fs::write(&path, formatted.as_bytes()).is_err() {
        (*error_info).error_code = AOM_CODEC_ERROR;
        return AOM_CODEC_ERROR;
    }
    (*error_info).error_code
}

// SAFETY: caller guarantees `t` points to a valid `aom_film_grain_table_t`
// whose linked entries were allocated via `aom_malloc`.
pub unsafe extern "C-unwind" fn aom_film_grain_table_free(t: *mut aom_film_grain_table_t) {
    let mut entry = (*t).head;
    while !entry.is_null() {
        let next = (*entry).next;
        aom_free(entry.cast());
        entry = next;
    }
    ::core::ptr::write_bytes(t, 0, 1);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_grain() -> aom_film_grain_t {
        let mut g = core::zero_film_grain();
        g.apply_grain = 1;
        g.update_parameters = 1;
        g.random_seed = 7391;
        g.ar_coeff_lag = 1;
        g.ar_coeff_shift = 7;
        g.scaling_shift = 8;
        g.num_y_points = 2;
        g.scaling_points_y[0] = [0, 10];
        g.scaling_points_y[1] = [255, 20];
        g.num_cb_points = 1;
        g.scaling_points_cb[0] = [0, 5];
        g.num_cr_points = 1;
        g.scaling_points_cr[0] = [0, 6];
        g.ar_coeffs_y[..4].copy_from_slice(&[1, -2, 3, -4]);
        g.ar_coeffs_cb[..5].copy_from_slice(&[0, 1, -1, 2, -2]);
        g.ar_coeffs_cr[..5].copy_from_slice(&[-1, 0, 1, -2, 3]);
        g
    }

    #[cfg(not(miri))]
    fn zero_error_info() -> aom_internal_error_info {
        // SAFETY: all-zero `aom_internal_error_info` is valid.
        unsafe { ::core::mem::zeroed() }
    }

    #[cfg(not(miri))]
    fn error_detail_str(info: &aom_internal_error_info) -> &str {
        // SAFETY: `info.detail` is NUL-terminated when `has_detail != 0`.
        unsafe { CStr::from_ptr(info.detail.as_ptr()).to_str().unwrap() }
    }

    // SAFETY: test helper mirroring `aom_film_grain_table_read`'s in-memory parse loop
    // so Miri can exercise incremental linking and `aom_malloc` without filesystem I/O
    // or C `vsnprintf`.
    unsafe fn read_grain_table_bytes(
        t: *mut aom_film_grain_table_t,
        bytes: &[u8],
    ) -> Result<(), core::ParseError> {
        let mut prev_entry: *mut aom_film_grain_table_entry_t = ::core::ptr::null_mut();
        core::parse_grain_table_stream(bytes, |scanner| {
            let entry = aom_malloc(::core::mem::size_of::<aom_film_grain_table_entry_t>())
                as *mut aom_film_grain_table_entry_t;
            assert!(!entry.is_null());
            ::core::ptr::write_bytes(entry, 0, 1);
            (*entry).next = ::core::ptr::null_mut();
            if !prev_entry.is_null() {
                (*prev_entry).next = entry;
            }
            if (*t).head.is_null() {
                (*t).head = entry;
            }
            (*t).tail = entry;
            prev_entry = entry;

            let entry_ref = &mut *entry;
            scanner.read_entry(
                &mut entry_ref.start_time,
                &mut entry_ref.end_time,
                &mut entry_ref.params,
            )
        })
    }

    #[test]
    fn grain_table_format_parse_append_and_lookup_miri_clean() {
        let g = sample_grain();

        // Roundtrip text parser/formatter in pure safe Rust.
        let text = core::format_grain_table(&[core::ParsedEntry {
            start_time: 0,
            end_time: 100,
            params: g,
        }]);
        let mut sc = core::GrainTableScanner::new(text.as_bytes()).unwrap();
        let mut start = 0i64;
        let mut end = 0i64;
        let mut parsed_params = core::zero_film_grain();
        sc.read_entry(&mut start, &mut end, &mut parsed_params)
            .unwrap();
        assert!(sc.is_eof());
        assert_eq!((start, end), (0, 100));
        assert!(core::film_grain_eq(&parsed_params, &g));

        // Append, coalesce, lookup, split-erase, and free.
        let mut tbl = aom_film_grain_table_t {
            head: ::core::ptr::null_mut(),
            tail: ::core::ptr::null_mut(),
        };
        // SAFETY: valid local `aom_film_grain_table_t` and `aom_film_grain_t`.
        unsafe {
            aom_film_grain_table_append(&raw mut tbl, 0, 50, &raw const g);
            aom_film_grain_table_append(&raw mut tbl, 50, 100, &raw const g);
            assert_eq!(tbl.head, tbl.tail);
            assert_eq!((*tbl.head).start_time, 0);
            assert_eq!((*tbl.head).end_time, 100);

            let mut out = core::zero_film_grain();
            out.random_seed = 42;
            assert_eq!(
                aom_film_grain_table_lookup(&raw mut tbl, 25, 75, 1, &raw mut out),
                1
            );
            assert_eq!(out.random_seed, 42);
            assert_eq!(
                aom_film_grain_table_lookup(&raw mut tbl, 50, 60, 0, &raw mut out),
                0
            );
            assert_eq!(
                aom_film_grain_table_lookup(&raw mut tbl, 80, 90, 0, &raw mut out),
                1
            );
            aom_film_grain_table_free(&raw mut tbl);
            assert!(tbl.head.is_null());
        }
    }

    #[test]
    fn grain_table_incremental_linking_preserves_valid_entries_on_later_error() {
        let g = sample_grain();
        let valid_first = core::format_grain_table(&[core::ParsedEntry {
            start_time: 0,
            end_time: 100,
            params: g,
        }]);

        // Case 1: Second entry is malformed (missing params after `update_parameters = 1`).
        let second_malformed = format!("{valid_first}E 100 200 1 7391 1\np 1 2 3\n");
        let mut tbl = aom_film_grain_table_t {
            head: ::core::ptr::null_mut(),
            tail: ::core::ptr::null_mut(),
        };
        // SAFETY: valid local table.
        unsafe {
            assert_eq!(
                read_grain_table_bytes(&raw mut tbl, second_malformed.as_bytes()),
                Err(core::ParseError::EntryParams(3))
            );
            let mut out = core::zero_film_grain();
            assert_eq!(
                aom_film_grain_table_lookup(&raw mut tbl, 50, 60, 0, &raw mut out),
                1
            );
            assert_eq!(out.apply_grain, 1);
            assert_eq!(out.num_y_points, 2);
            aom_film_grain_table_free(&raw mut tbl);
        }

        // Case 2: Trailing garbage after a valid entry still preserves the first entry.
        let trailing_garbage = format!("{valid_first}trailing_garbage\n");
        let mut tbl2 = aom_film_grain_table_t {
            head: ::core::ptr::null_mut(),
            tail: ::core::ptr::null_mut(),
        };
        // SAFETY: valid local table.
        unsafe {
            assert_eq!(
                read_grain_table_bytes(&raw mut tbl2, trailing_garbage.as_bytes()),
                Err(core::ParseError::EntryHeader(0))
            );
            let mut out = core::zero_film_grain();
            assert_eq!(
                aom_film_grain_table_lookup(&raw mut tbl2, 10, 20, 0, &raw mut out),
                1
            );
            assert_eq!(out.num_y_points, 2);
            aom_film_grain_table_free(&raw mut tbl2);
        }
    }

    #[test]
    fn grain_table_matches_c_fscanf_literal_saturation_eof_and_bounds_guards() {
        // Missing `cY` / `cCb` literals still parse coefficients (C `fscanf` returns 0).
        let missing_literals = "\
filmgrn1\n\
E 0 100 1 7391 1\n\
\tp 1 7 0 8 0 1 128 192 256 128 192 256\n\
\tsY 1  0 10\n\
\tsCb 1 0 5\n\
\tsCr 1 0 6\n\
\t1 -2 3 -4\n\
\t0 1 -1 2 -2\n\
\tcCr -1 0 1 -2 3\n";
        let mut sc = core::GrainTableScanner::new(missing_literals.as_bytes()).unwrap();
        let (mut st, mut en, mut pars) = (0i64, 0i64, core::zero_film_grain());
        sc.read_entry(&mut st, &mut en, &mut pars).unwrap();
        assert_eq!(&pars.ar_coeffs_y[..4], &[1, -2, 3, -4]);
        assert_eq!(&pars.ar_coeffs_cb[..5], &[0, 1, -1, 2, -2]);
        assert_eq!(&pars.ar_coeffs_cr[..5], &[-1, 0, 1, -2, 3]);

        // Timestamp overflow saturates to `i64::MAX` for both 2^63 and 2^64 - 1.
        for huge in ["9223372036854775808", "18446744073709551615"] {
            let text = format!("filmgrn1\nE 0 {huge} 1 7391 0\n");
            let mut tbl = aom_film_grain_table_t {
                head: ::core::ptr::null_mut(),
                tail: ::core::ptr::null_mut(),
            };
            // SAFETY: valid local table.
            unsafe {
                assert_eq!(
                    read_grain_table_bytes(&raw mut tbl, text.as_bytes()),
                    Ok(())
                );
                assert_eq!((*tbl.head).end_time, i64::MAX);
                let mut out = core::zero_film_grain();
                assert_eq!(
                    aom_film_grain_table_lookup(&raw mut tbl, 1000, 1001, 0, &raw mut out),
                    1
                );
                aom_film_grain_table_free(&raw mut tbl);
            }
        }

        // EOF at entry header or params reports `Read -1`, matching C `fscanf` returning `EOF`.
        for (input, expected_err, expected_fmt) in [
            (
                "filmgrn1\nE",
                core::ParseError::EntryHeader(-1),
                c"Unable to read entry header. Read %d != 5",
            ),
            (
                "filmgrn1\nE 0 10 1 7 1\n",
                core::ParseError::EntryParams(-1),
                c"Unable to read entry params. Read %d != 12",
            ),
            (
                "filmgrn1\nE 0 10 1 7 1\np   ",
                core::ParseError::EntryParams(-1),
                c"Unable to read entry params. Read %d != 12",
            ),
        ] {
            let mut tbl = aom_film_grain_table_t {
                head: ::core::ptr::null_mut(),
                tail: ::core::ptr::null_mut(),
            };
            // SAFETY: valid local table.
            unsafe {
                let err = read_grain_table_bytes(&raw mut tbl, input.as_bytes()).unwrap_err();
                assert_eq!(err, expected_err);
                assert_eq!(err.c_message(), (expected_fmt, Some(-1)));
                aom_film_grain_table_free(&raw mut tbl);
            }
        }

        // Intentional safety guard rejects negative and oversized scaling-point counts.
        for bad_y in ["-1", "15"] {
            let text = format!(
                "filmgrn1\nE 0 10 1 7 1\n\tp 0 7 0 8 0 1 128 192 256 128 192 256\n\tsY {bad_y} \n"
            );
            let mut sc = core::GrainTableScanner::new(text.as_bytes()).unwrap();
            let (mut st, mut en, mut pars) = (0i64, 0i64, core::zero_film_grain());
            assert_eq!(
                sc.read_entry(&mut st, &mut en, &mut pars),
                Err(core::ParseError::YScalingPoints)
            );
        }
    }

    #[test]
    fn grain_table_stores_partial_p_and_scaling_point_prefixes_like_fscanf() {
        // `partial_p`: first 5 fields on `p` line convert before `x` fails; all 5
        // must already be stored in the linked entry, matching C `fscanf`.
        let partial_p = "filmgrn1\nE 0 100 1 7391 1\n\tp 1 7 0 11 0 x\n";
        let mut tbl = aom_film_grain_table_t {
            head: ::core::ptr::null_mut(),
            tail: ::core::ptr::null_mut(),
        };
        // SAFETY: valid local table.
        unsafe {
            assert_eq!(
                read_grain_table_bytes(&raw mut tbl, partial_p.as_bytes()),
                Err(core::ParseError::EntryParams(5))
            );
            let mut out = core::zero_film_grain();
            assert_eq!(
                aom_film_grain_table_lookup(&raw mut tbl, 10, 20, 0, &raw mut out),
                1
            );
            assert_eq!(out.ar_coeff_lag, 1);
            assert_eq!(out.ar_coeff_shift, 7);
            assert_eq!(out.grain_scale_shift, 0);
            assert_eq!(out.scaling_shift, 11);
            assert_eq!(out.chroma_scaling_from_luma, 0);
            assert_eq!(out.overlap_flag, 0);
            aom_film_grain_table_free(&raw mut tbl);
        }

        // `partial_sY`: first pair `(0, 60)` and x-coordinate `255` of second pair
        // must already be written before `x` fails the second pair's y-coordinate.
        let partial_sy = "\
filmgrn1\n\
E 0 100 1 7391 1\n\
\tp 1 7 0 11 0 1 128 192 256 128 192 256\n\
\tsY 2 0 60 255 x\n";
        let mut tbl_y = aom_film_grain_table_t {
            head: ::core::ptr::null_mut(),
            tail: ::core::ptr::null_mut(),
        };
        // SAFETY: valid local table.
        unsafe {
            assert_eq!(
                read_grain_table_bytes(&raw mut tbl_y, partial_sy.as_bytes()),
                Err(core::ParseError::YScalingPoints)
            );
            let mut out = core::zero_film_grain();
            assert_eq!(
                aom_film_grain_table_lookup(&raw mut tbl_y, 10, 20, 0, &raw mut out),
                1
            );
            assert_eq!(out.num_y_points, 2);
            assert_eq!(out.scaling_points_y[0], [0, 60]);
            assert_eq!(out.scaling_points_y[1], [255, 0]);
            aom_film_grain_table_free(&raw mut tbl_y);
        }

        // `partial_sCb`: x-coordinate `9` must be written before `x` fails y.
        let partial_scb = "\
filmgrn1\n\
E 0 100 1 7391 1\n\
\tp 1 7 0 11 0 1 128 192 256 128 192 256\n\
\tsY 1 0 60\n\
\tsCb 1 9 x\n";
        let mut tbl_cb = aom_film_grain_table_t {
            head: ::core::ptr::null_mut(),
            tail: ::core::ptr::null_mut(),
        };
        // SAFETY: valid local table.
        unsafe {
            assert_eq!(
                read_grain_table_bytes(&raw mut tbl_cb, partial_scb.as_bytes()),
                Err(core::ParseError::CbScalingPoints)
            );
            let mut out = core::zero_film_grain();
            assert_eq!(
                aom_film_grain_table_lookup(&raw mut tbl_cb, 10, 20, 0, &raw mut out),
                1
            );
            assert_eq!(out.num_cb_points, 1);
            assert_eq!(out.scaling_points_cb[0], [9, 0]);
            aom_film_grain_table_free(&raw mut tbl_cb);
        }

        // `partial_sCr`: x-coordinate `12` must be written before `x` fails y.
        let partial_scr = "\
filmgrn1\n\
E 0 100 1 7391 1\n\
\tp 1 7 0 11 0 1 128 192 256 128 192 256\n\
\tsY 1 0 60\n\
\tsCb 1 0 5\n\
\tsCr 1 12 x\n";
        let mut tbl_cr = aom_film_grain_table_t {
            head: ::core::ptr::null_mut(),
            tail: ::core::ptr::null_mut(),
        };
        // SAFETY: valid local table.
        unsafe {
            assert_eq!(
                read_grain_table_bytes(&raw mut tbl_cr, partial_scr.as_bytes()),
                Err(core::ParseError::CrScalingPoints)
            );
            let mut out = core::zero_film_grain();
            assert_eq!(
                aom_film_grain_table_lookup(&raw mut tbl_cr, 10, 20, 0, &raw mut out),
                1
            );
            assert_eq!(out.num_cr_points, 1);
            assert_eq!(out.scaling_points_cr[0], [12, 0]);
            aom_film_grain_table_free(&raw mut tbl_cr);
        }
    }

    #[cfg(not(miri))]
    #[test]
    fn grain_table_read_file_reports_eof_minus_one_and_preserves_valid_prefix() {
        let g = sample_grain();
        let valid_first = core::format_grain_table(&[core::ParsedEntry {
            start_time: 0,
            end_time: 100,
            params: g,
        }]);
        let pid = std::process::id();
        let dir = std::env::temp_dir();

        // End-to-end file read: EOF reports `Read -1 != 5` and preserves earlier valid entry.
        let path = dir.join(format!("ferrisma_grain_table_test_{pid}.tbl"));
        let content = format!("{valid_first}E");
        std::fs::write(&path, content.as_bytes()).unwrap();
        let c_path = std::ffi::CString::new(path.to_str().unwrap()).unwrap();

        let mut tbl = aom_film_grain_table_t {
            head: ::core::ptr::null_mut(),
            tail: ::core::ptr::null_mut(),
        };
        let mut err = zero_error_info();
        // SAFETY: valid local table, NUL-terminated path, and error info.
        unsafe {
            assert_eq!(
                aom_film_grain_table_read(&raw mut tbl, c_path.as_ptr(), &raw mut err),
                AOM_CODEC_ERROR
            );
            assert_eq!(
                error_detail_str(&err),
                "Unable to read entry header. Read -1 != 5"
            );
            let mut out = core::zero_film_grain();
            assert_eq!(
                aom_film_grain_table_lookup(&raw mut tbl, 50, 60, 0, &raw mut out),
                1
            );
            assert_eq!(out.num_y_points, 2);
            aom_film_grain_table_free(&raw mut tbl);
        }
        let _ = std::fs::remove_file(&path);
    }
}
