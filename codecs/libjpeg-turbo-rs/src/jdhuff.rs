// libjpeg-turbo 3.2.1, src/jdhuff.h:
//
// /*
//  * jdhuff.h
//  *
//  * This file was part of the Independent JPEG Group's software:
//  * Copyright (C) 1991-1997, Thomas G. Lane.
//  * Lossless JPEG Modifications:
//  * Copyright (C) 1999, Ken Murchison.
//  * libjpeg-turbo Modifications:
//  * Copyright (C) 2010-2011, 2015-2016, 2021, D. R. Commander.
//  * Copyright (C) 2018, Matthias Räncker.
//  * For conditions of distribution and use, see the accompanying README.ijg
//  * file.
//  *
//  * This file contains declarations for Huffman entropy decoding routines
//  * that are shared between the sequential decoder (jdhuff.c), the progressive
//  * decoder (jdphuff.c), and the lossless decoder (jdlhuff.c).  No other modules
//  * need to see these.
//  */
// libjpeg-turbo 3.2.1, src/jdhuff.c:
//
// /*
//  * jdhuff.c
//  *
//  * This file was part of the Independent JPEG Group's software:
//  * Copyright (C) 1991-1997, Thomas G. Lane.
//  * Lossless JPEG Modifications:
//  * Copyright (C) 1999, Ken Murchison.
//  * libjpeg-turbo Modifications:
//  * Copyright (C) 2009-2011, 2016, 2018-2019, 2022, D. R. Commander.
//  * Copyright (C) 2018, Matthias Räncker.
//  * For conditions of distribution and use, see the accompanying README.ijg
//  * file.
//  *
//  * This file contains Huffman entropy decoding routines.
//  *
//  * Much of the complexity here has to do with supporting input suspension.
//  * If the data source module demands suspension, we want to be able to back
//  * up to the start of the current MCU.  To do this, we copy state variables
//  * into local working storage, and update them back to the permanent
//  * storage only upon successful completion of an MCU.
//  *
//  * NOTE: All referenced figures are from
//  * Recommendation ITU-T T.81 (1992) | ISO/IEC 10918-1:1994.
//  */
//! Translation of `src/jdhuff.h` and `src/jdhuff.c` from libjpeg-turbo 3.2.1.
//!
//! Work package: 3 (Entropy decoding).
//!
//! The bit-reading macros of `jdhuff.h` are functions over the locals that
//! `BITREAD_STATE_VARS` declares, passed by reference; a macro's `action`
//! is its return value. `bitread_working_state` has no back link to
//! `cinfo`, which the functions receive beside it, and its
//! `next_input_byte` is an offset into the source buffer. A derived table
//! keeps a copy of the public Huffman table it was derived from, where C
//! keeps a link: tables change only between scans, and every scan derives
//! its tables again in `start_pass`. The tables a block uses are numbers
//! into the derived-table arrays. The decoder takes its module out of
//! `cinfo.entropy` for the duration of `start_pass` and `decode_mcu`, and
//! keeps it across the source's `fill_input_buffer`, the error manager's
//! `emit_message` and the marker reader's `read_restart_marker`, none of
//! which reaches the entropy decoder; `jpeg_fill_bit_buffer`, which C lets
//! reach `cinfo->entropy`, receives the public part of the decoder (ADR
//! 0005, refinements from work package 3). Upstream exempts the DC prediction
//! sums from the undefined-behavior sanitizer because corrupt files
//! overflow them; they wrap here, as the compiled C does.
//!
//! On 64-bit targets, the hot fast-path Huffman decoder uses an MSB-aligned
//! 64-bit bit buffer with a branchless unmasked 8-byte SWAR refill (when none
//! of the 8 bytes is `0xFF`), a 10-bit `fast_lookup` table in `d_derived_tbl`,
//! a byte-sized zigzag table, and a row-level `FastMcuPlan` helper used by
//! `jdcoefct::decompress_onepass` above upstream's `BUFSIZE * blocks_in_MCU`
//! tail threshold. Within the tail (and when restart intervals are active),
//! `decode_mcu_slow` uses the shared `exact_refill_msb` / `exact_huff_decode_msb`
//! helpers which preserve upstream's exact `MIN_GET_BITS` (57-bit) byte-refill,
//! suspension, and warning semantics while keeping the 10-bit lookahead and
//! SWAR refill hot in registers. `start_pass_huff_decoder` skips redundant
//! re-derivation when multiple components in the same scan share a Huffman
//! table slot.

use core::ffi::c_char;

use crate::jerror::{ERREXIT, ERREXIT1, ErrorExit, J_MESSAGE_CODE, WARNMS};
use crate::jmemmgr::alloc_small_box;
use crate::jmorecfg::{C_BOOLEAN, C_INT, C_LONG, C_POINTER, C_SIZE_T, CLayout, JCOEF, JOCTET};
use crate::jpegint::{JLONG, jpeg_entropy_decoder, jpeg_entropy_decoder_impl};
use crate::jpeglib::{
    D_MAX_BLOCKS_IN_MCU, DCTSIZE2, JBLOCK, JHUFF_TBL, JPOOL_IMAGE, MAX_COMPS_IN_SCAN,
    NUM_HUFF_TBLS, call_fill_input_buffer, j_decompress_ptr, jpeg_decompress_struct,
};
use crate::jstdhuff::std_huff_tables;
#[cfg(not(target_pointer_width = "64"))]
use crate::jutils::jpeg_natural_order;

/* Derived data constructed for each Huffman table */

// upstream: src/jdhuff.h HUFF_LOOKAHEAD
/// Number of bits of lookahead.
pub const HUFF_LOOKAHEAD: i32 = 8;

/// Extended lookahead bit width for the 64-bit MSB fast Huffman decoder.
/// Covers 1..=10-bit codes in one `u16` load (2 KiB per table). Not an
/// upstream item.
#[cfg(target_pointer_width = "64")]
pub(crate) const FAST_LOOKAHEAD: u32 = 10;

// upstream: src/jdhuff.h d_derived_tbl
/// Derived data constructed for each Huffman table.
#[expect(non_camel_case_types, reason = "C type name")]
#[derive(Clone, Debug)]
pub struct d_derived_tbl {
    /* Basic tables: (element [0] of each array is unused) */
    /// Largest code of length k (-1 if none); `maxcode[17]` is a sentinel
    /// to ensure `jpeg_huff_decode` terminates.
    pub maxcode: [JLONG; 18],
    /// `huffval[]` offset for codes of length k: `valoffset[k]` is the
    /// `huffval[]` index of the first symbol of code length k, less the
    /// smallest code of length k, so given a code of length k, the
    /// corresponding symbol is `huffval[code + valoffset[k]]`.
    pub valoffset: [JLONG; 18],
    /// The public Huffman table (needed only in `jpeg_huff_decode`): a copy
    /// where C keeps a link.
    pub pub_: JHUFF_TBL,
    /// Lookahead table, indexed by the next `HUFF_LOOKAHEAD` bits of the
    /// input data stream. The lower 8 bits of each entry contain the number
    /// of bits in the corresponding Huffman code, or `HUFF_LOOKAHEAD + 1` if
    /// too long; the next 8 bits contain the symbol.
    pub lookup: [i32; 1 << HUFF_LOOKAHEAD],
    /// Extended 10-bit lookahead table for 64-bit MSB fast decoding: entry
    /// format `(nb << 8) | sym` for `nb <= FAST_LOOKAHEAD`, or
    /// `((FAST_LOOKAHEAD + 1) << 8)` when longer. Not an upstream item.
    #[cfg(target_pointer_width = "64")]
    pub(crate) fast_lookup: [u16; 1 << FAST_LOOKAHEAD],
}

/// `sizeof(d_derived_tbl)` on the target.
#[expect(non_upper_case_globals, reason = "C type name")]
pub const SIZEOF_d_derived_tbl: usize = CLayout::structure(&[
    C_LONG.array(18),
    C_LONG.array(18),
    C_POINTER,
    C_INT.array(1 << HUFF_LOOKAHEAD),
])
.size;

// upstream: src/jdhuff.c jpeg_make_d_derived_tbl
/// Computes the derived values for a Huffman table, allocating the
/// workspace in `pdtbl` if it is empty. This routine also performs some
/// validation checks on the table. Also used by `jdphuff.c`.
///
/// # Errors
///
/// `JERR_NO_HUFF_TABLE` or `JERR_BAD_HUFF_TABLE`, or what the memory
/// manager reports.
///
/// # Panics
///
/// When `cinfo.master` is absent.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    reason = "C's integer conversions"
)]
#[expect(clippy::too_many_lines, reason = "mirrors the C function")]
#[expect(non_snake_case, reason = "C names")]
#[allow(clippy::needless_range_loop, reason = "the C index loops")]
pub fn jpeg_make_d_derived_tbl(
    cinfo: j_decompress_ptr<'_, '_>,
    isDC: bool,
    tblno: i32,
    pdtbl: &mut Option<Box<d_derived_tbl>>,
) -> Result<(), ErrorExit> {
    let mut huffsize: [c_char; 257] = [0; 257];
    let mut huffcode: [u32; 257] = [0; 257];

    /* Note that huffsize[] and huffcode[] are filled in code-length order,
     * paralleling the order of the symbols themselves in htbl->huffval[].
     */

    /* Find the input Huffman table */
    if tblno < 0 || tblno >= NUM_HUFF_TBLS as i32 {
        return Err(ERREXIT1(cinfo, J_MESSAGE_CODE::JERR_NO_HUFF_TABLE, tblno));
    }
    let present = if isDC {
        cinfo.dc_huff_tbl_ptrs[tblno as usize].is_some()
    } else {
        cinfo.ac_huff_tbl_ptrs[tblno as usize].is_some()
    };
    if !present {
        return Err(ERREXIT1(cinfo, J_MESSAGE_CODE::JERR_NO_HUFF_TABLE, tblno));
    }

    /* Allocate a workspace if we haven't already done so. */
    if pdtbl.is_none() {
        *pdtbl = Some(alloc_small_box(
            cinfo,
            JPOOL_IMAGE,
            SIZEOF_d_derived_tbl,
            d_derived_tbl {
                maxcode: [0; 18],
                valoffset: [0; 18],
                pub_: JHUFF_TBL {
                    bits: [0; 17],
                    huffval: [0; 256],
                    sent_table: false,
                },
                lookup: [0; 1 << HUFF_LOOKAHEAD],
                #[cfg(target_pointer_width = "64")]
                fast_lookup: [0; 1 << FAST_LOOKAHEAD],
            },
        )?);
    }
    let dtbl = pdtbl.as_deref_mut().expect("allocated above");
    let htbl = if isDC {
        cinfo.dc_huff_tbl_ptrs[tblno as usize].as_deref()
    } else {
        cinfo.ac_huff_tbl_ptrs[tblno as usize].as_deref()
    }
    .expect("checked above");
    dtbl.pub_.clone_from(htbl); /* fill in back link */
    let htbl = &dtbl.pub_;

    /* Figure C.1: make table of Huffman code length for each symbol */

    let mut p: i32 = 0;
    for l in 1..=16 {
        let mut i = i32::from(htbl.bits[l]);
        if i < 0 || p + i > 256 {
            /* protect against table overrun */
            return Err(ERREXIT(cinfo, J_MESSAGE_CODE::JERR_BAD_HUFF_TABLE));
        }
        while i != 0 {
            i -= 1;
            huffsize[p as usize] = l as c_char;
            p += 1;
        }
    }
    huffsize[p as usize] = 0;
    let numsymbols = p;

    /* Figure C.2: generate the codes themselves */
    /* We also validate that the counts represent a legal Huffman code tree. */

    let mut code: u32 = 0;
    let mut si = i32::from(huffsize[0]);
    p = 0;
    while huffsize[p as usize] != 0 {
        while i32::from(huffsize[p as usize]) == si {
            huffcode[p as usize] = code;
            p += 1;
            code = code.wrapping_add(1);
        }
        /* code is now 1 more than the last code used for codelength si; but
         * it must still fit in si bits, since no code is allowed to be all ones.
         */
        if i64::from(code) >= 1_i64 << si {
            return Err(ERREXIT(cinfo, J_MESSAGE_CODE::JERR_BAD_HUFF_TABLE));
        }
        code <<= 1;
        si += 1;
    }

    /* Figure F.15: generate decoding tables for bit-sequential decoding */

    p = 0;
    for l in 1..=16 {
        if htbl.bits[l] != 0 {
            /* valoffset[l] = huffval[] index of 1st symbol of code length l,
             * minus the minimum code of length l
             */
            dtbl.valoffset[l] =
                JLONG::from(p) - crate::jmorecfg::u32_to_c_long(huffcode[p as usize]);
            p += i32::from(htbl.bits[l]);
            dtbl.maxcode[l] = crate::jmorecfg::u32_to_c_long(huffcode[(p - 1) as usize]); /* maximum code of length l */
        } else {
            dtbl.maxcode[l] = -1; /* -1 if no codes of this length */
        }
    }
    dtbl.valoffset[17] = 0;
    dtbl.maxcode[17] = 0xFFFFF; /* ensures jpeg_huff_decode terminates */

    /* Compute lookahead tables to speed up decoding.
     * First we set all the table entries to 0, indicating "too long";
     * then we iterate through the Huffman codes that are short enough and
     * fill in all the entries that correspond to bit sequences starting
     * with that code.
     */

    dtbl.lookup.fill((HUFF_LOOKAHEAD + 1) << HUFF_LOOKAHEAD);

    p = 0;
    for l in 1..=HUFF_LOOKAHEAD {
        let count = i32::from(htbl.bits[l as usize]);
        let shift = HUFF_LOOKAHEAD - l;
        let ctr = 1usize << shift;
        for _ in 0..count {
            /* l = current code's length, p = its index in huffcode[] & huffval[]. */
            /* Generate left-justified code followed by all possible bit sequences */
            let lookbits = (huffcode[p as usize] << shift) as usize;
            let entry = (l << HUFF_LOOKAHEAD) | i32::from(htbl.huffval[p as usize]);
            dtbl.lookup[lookbits..lookbits + ctr].fill(entry);
            p += 1;
        }
    }

    #[cfg(target_pointer_width = "64")]
    {
        dtbl.fast_lookup.fill(((FAST_LOOKAHEAD + 1) << 8) as u16);
        let mut fp: usize = 0;
        for l in 1..=FAST_LOOKAHEAD {
            let count = usize::from(htbl.bits[l as usize]);
            let shift = FAST_LOOKAHEAD - l;
            let ctr = 1usize << shift;
            for _ in 0..count {
                let lookbits = (huffcode[fp] << shift) as usize;
                let entry = ((l as u16) << 8) | u16::from(htbl.huffval[fp]);
                dtbl.fast_lookup[lookbits..lookbits + ctr].fill(entry);
                fp += 1;
            }
        }
    }

    /* Validate symbols as being reasonable.
     * For AC tables, we make no check, but accept all byte values 0..255.
     * For DC tables, we require the symbols to be in range 0..15 in lossy mode
     * and 0..16 in lossless mode.  (Tighter bounds could be applied depending on
     * the data depth and mode, but this is sufficient to ensure safe decoding.)
     */
    if isDC {
        let limit = if cinfo.master().pub_.lossless { 16 } else { 15 };
        for i in 0..numsymbols {
            let sym = i32::from(htbl.huffval[i as usize]);
            if sym < 0 || sym > limit {
                return Err(ERREXIT(cinfo, J_MESSAGE_CODE::JERR_BAD_HUFF_TABLE));
            }
        }
    }
    Ok(())
}

/*
 * Fetching the next N bits from the input stream is a time-critical operation
 * for the Huffman decoders.  We implement it with a combination of inline
 * macros and out-of-line subroutines.  Note that N (the number of bits
 * demanded at one time) never exceeds 15 for JPEG use.
 *
 * We read source bytes into get_buffer and dole out bits as needed.
 * If get_buffer already contains enough bits, they are fetched in-line
 * by the macros CHECK_BIT_BUFFER and GET_BITS.  When there aren't enough
 * bits, jpeg_fill_bit_buffer is called; it will attempt to fill get_buffer
 * as full as possible (not just to the number of bits needed; this
 * prefetching reduces the overhead cost of calling jpeg_fill_bit_buffer).
 * Note that jpeg_fill_bit_buffer may return FALSE to indicate suspension.
 * On TRUE return, jpeg_fill_bit_buffer guarantees that get_buffer contains
 * at least the requested number of bits --- dummy zeroes are inserted if
 * necessary.
 */

// upstream: src/jdhuff.h bit_buf_type
/// Type of the bit-extraction buffer: `size_t` where `SIZEOF_SIZE_T == 8`,
/// otherwise `unsigned long`, which has the width of `usize` on the
/// remaining targets.
#[expect(non_camel_case_types, reason = "C type name")]
pub type bit_buf_type = usize;

// upstream: src/jdhuff.h BIT_BUF_SIZE
/// Size of the bit buffer in bits.
#[cfg(target_pointer_width = "64")]
pub const BIT_BUF_SIZE: i32 = 64;
// upstream: src/jdhuff.h BIT_BUF_SIZE
/// Size of the bit buffer in bits.
#[cfg(not(target_pointer_width = "64"))]
pub const BIT_BUF_SIZE: i32 = 32;

// upstream: src/jdhuff.h bitread_perm_state
/// Bitreading state saved across MCUs.
#[expect(non_camel_case_types, reason = "C type name")]
#[derive(Clone, Copy, Debug, Default)]
pub struct bitread_perm_state {
    /// Current bit-extraction buffer.
    pub get_buffer: bit_buf_type,
    /// Number of unused bits in it.
    pub bits_left: i32,
}

// upstream: src/jdhuff.h bitread_working_state
/// Bitreading working state within an MCU. The data source location is a
/// copy, rather than the original, in case of suspension. C's back link to
/// `cinfo` is the functions' `cinfo` parameter.
#[expect(non_camel_case_types, reason = "C type name")]
#[derive(Clone, Copy, Debug)]
pub struct bitread_working_state {
    /// Offset of the next byte to read in the source buffer.
    pub next_input_byte: usize,
    /// Number of bytes remaining in the source buffer.
    pub bytes_in_buffer: usize,
    /// Current bit-extraction buffer.
    pub get_buffer: bit_buf_type,
    /// Number of unused bits in it.
    pub bits_left: i32,
}

// upstream: src/jdhuff.h BITREAD_LOAD_STATE
/// Loads the bitread locals: returns `get_buffer`, `bits_left` and
/// `br_state`.
#[inline]
#[expect(non_snake_case, reason = "C macro name")]
#[must_use]
pub fn BITREAD_LOAD_STATE(
    cinfop: &jpeg_decompress_struct<'_>,
    permstate: &bitread_perm_state,
) -> (bit_buf_type, i32, bitread_working_state) {
    let br_state = bitread_working_state {
        next_input_byte: cinfop.src().next_input_byte,
        bytes_in_buffer: cinfop.src().bytes_in_buffer,
        get_buffer: 0,
        bits_left: 0,
    };
    (permstate.get_buffer, permstate.bits_left, br_state)
}

// upstream: src/jdhuff.h BITREAD_SAVE_STATE
/// Saves the bitread locals.
#[inline]
#[expect(non_snake_case, reason = "C macro name")]
pub fn BITREAD_SAVE_STATE(
    cinfop: &mut jpeg_decompress_struct<'_>,
    permstate: &mut bitread_perm_state,
    get_buffer: bit_buf_type,
    bits_left: i32,
    br_state: &bitread_working_state,
) {
    cinfop.src_mut().next_input_byte = br_state.next_input_byte;
    cinfop.src_mut().bytes_in_buffer = br_state.bytes_in_buffer;
    permstate.get_buffer = get_buffer;
    permstate.bits_left = bits_left;
}

// upstream: src/jdhuff.h CHECK_BIT_BUFFER
/// Ensures there are `nbits` bits in `get_buffer`; `false` where the macro
/// takes its action (suspension).
///
/// # Errors
///
/// What `jpeg_fill_bit_buffer` reports.
#[inline]
#[expect(non_snake_case, reason = "C macro name")]
pub fn CHECK_BIT_BUFFER(
    cinfo: j_decompress_ptr<'_, '_>,
    entropy: &mut jpeg_entropy_decoder,
    state: &mut bitread_working_state,
    get_buffer: &mut bit_buf_type,
    bits_left: &mut i32,
    nbits: i32,
) -> Result<bool, ErrorExit> {
    if *bits_left < nbits {
        if !jpeg_fill_bit_buffer(cinfo, entropy, state, *get_buffer, *bits_left, nbits)? {
            return Ok(false);
        }
        *get_buffer = state.get_buffer;
        *bits_left = state.bits_left;
    }
    Ok(true)
}

// upstream: src/jdhuff.h GET_BITS
/// Fetches the next `nbits` bits.
#[inline]
#[expect(non_snake_case, reason = "C macro name")]
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    reason = "C's (int) cast"
)]
pub fn GET_BITS(get_buffer: bit_buf_type, bits_left: &mut i32, nbits: i32) -> i32 {
    *bits_left -= nbits;
    ((get_buffer >> *bits_left) as i32) & ((1 << nbits) - 1)
}

// upstream: src/jdhuff.h PEEK_BITS
/// Fetches the next `nbits` bits without removing them from the buffer.
#[inline]
#[expect(non_snake_case, reason = "C macro name")]
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    reason = "C's (int) cast"
)]
#[must_use]
pub fn PEEK_BITS(get_buffer: bit_buf_type, bits_left: i32, nbits: i32) -> i32 {
    ((get_buffer >> (bits_left - nbits)) as i32) & ((1 << nbits) - 1)
}

// upstream: src/jdhuff.h DROP_BITS
/// Discards the next `nbits` bits.
#[inline]
#[expect(non_snake_case, reason = "C macro name")]
pub fn DROP_BITS(bits_left: &mut i32, nbits: i32) {
    *bits_left -= nbits;
}

// upstream: src/jdhuff.c MIN_GET_BITS
/// The number of bits `jpeg_fill_bit_buffer` attempts to load
/// (`SLOW_SHIFT_32` is not defined).
const MIN_GET_BITS: i32 = BIT_BUF_SIZE - 7;

/// Reads the byte at `next_input_byte` and advances past it.
fn read_byte(cinfo: &jpeg_decompress_struct<'_>, next_input_byte: &mut usize) -> i32 {
    let c = i32::from(cinfo.src().buffer.bytes()[*next_input_byte]);
    *next_input_byte += 1;
    c
}

// upstream: src/jdhuff.c jpeg_fill_bit_buffer
/// Loads up the bit buffer to a depth of at least `nbits`; `false`
/// suspends. Current values of `get_buffer` and `bits_left` are passed as
/// parameters, but are returned in the corresponding fields of the state
/// struct. `entropy` is the public part of the decoder, which C reaches as
/// `cinfo->entropy`. Shared with `jdphuff.c`.
///
/// # Errors
///
/// What `fill_input_buffer` or the warning reports.
#[expect(clippy::cast_sign_loss, reason = "C's integer conversions")]
pub fn jpeg_fill_bit_buffer(
    cinfo: j_decompress_ptr<'_, '_>,
    entropy: &mut jpeg_entropy_decoder,
    state: &mut bitread_working_state,
    mut get_buffer: bit_buf_type,
    mut bits_left: i32,
    nbits: i32,
) -> Result<bool, ErrorExit> {
    /* Copy heavily used state fields into locals (hopefully registers) */
    let mut next_input_byte = state.next_input_byte;
    let mut bytes_in_buffer = state.bytes_in_buffer;

    /* Attempt to load at least MIN_GET_BITS bits into get_buffer. */
    /* (It is assumed that no request will be for more than that many bits.) */
    /* We fail to do so only if we hit a marker or are forced to suspend. */

    let mut no_more_bytes = cinfo.unread_marker != 0; /* cannot advance past a marker */
    if !no_more_bytes {
        #[cfg(target_pointer_width = "64")]
        if (0..MIN_GET_BITS).contains(&bits_left) && bytes_in_buffer >= 8 {
            let bytes = cinfo.src().buffer.bytes();
            if let Some(chunk) = bytes
                .get(next_input_byte..)
                .and_then(<[u8]>::first_chunk::<8>)
            {
                let raw = u64::from_be_bytes(*chunk);
                if bits_left == 0 {
                    if !has_0xff_u64(raw) {
                        get_buffer = u64_to_bitbuf(raw);
                        bits_left = 64;
                        next_input_byte += 8;
                        bytes_in_buffer -= 8;
                    }
                } else {
                    let nbytes = ((64 - bits_left) >> 3).cast_unsigned();
                    let nbits = nbytes * 8;
                    let v = raw >> (64 - nbits);
                    if !has_0xff_u64(v) {
                        get_buffer = (get_buffer << nbits) | u64_to_bitbuf(v);
                        bits_left += nbits.cast_signed();
                        next_input_byte += nbytes as usize;
                        bytes_in_buffer -= nbytes as usize;
                    }
                }
            }
        }
        while bits_left < MIN_GET_BITS {
            /* Attempt to read a byte */
            if bytes_in_buffer == 0 {
                if !call_fill_input_buffer(cinfo)? {
                    return Ok(false);
                }
                next_input_byte = cinfo.src().next_input_byte;
                bytes_in_buffer = cinfo.src().bytes_in_buffer;
            }
            bytes_in_buffer -= 1;
            let mut c = read_byte(cinfo, &mut next_input_byte);

            /* If it's 0xFF, check and discard stuffed zero byte */
            if c == 0xFF {
                /* Loop here to discard any padding FF's on terminating marker,
                 * so that we can save a valid unread_marker value.  NOTE: we will
                 * accept multiple FF's followed by a 0 as meaning a single FF data
                 * byte.  This data pattern is not valid according to the standard.
                 */
                loop {
                    if bytes_in_buffer == 0 {
                        if !call_fill_input_buffer(cinfo)? {
                            return Ok(false);
                        }
                        next_input_byte = cinfo.src().next_input_byte;
                        bytes_in_buffer = cinfo.src().bytes_in_buffer;
                    }
                    bytes_in_buffer -= 1;
                    c = read_byte(cinfo, &mut next_input_byte);
                    if c != 0xFF {
                        break;
                    }
                }

                if c == 0 {
                    /* Found FF/00, which represents an FF data byte */
                    c = 0xFF;
                } else {
                    /* Oops, it's actually a marker indicating end of compressed data.
                     * Save the marker code for later use.
                     * Fine point: it might appear that we should save the marker into
                     * bitread working state, not straight into permanent state.  But
                     * once we have hit a marker, we cannot need to suspend within the
                     * current MCU, because we will read no more bytes from the data
                     * source.  So it is OK to update permanent state right away.
                     */
                    cinfo.unread_marker = c;
                    /* See if we need to insert some fake zero bits. */
                    no_more_bytes = true;
                    break;
                }
            }

            /* OK, load c into get_buffer */
            get_buffer = (get_buffer << 8) | c as bit_buf_type;
            bits_left += 8;
        } /* end while */
    }
    if no_more_bytes {
        /* We get here if we've read the marker that terminates the compressed
         * data segment.  There should be enough bits in the buffer register
         * to satisfy the request; if so, no problem.
         */
        if nbits > bits_left {
            /* Uh-oh.  Report corrupted data to user and stuff zeroes into
             * the data stream, so that we can produce some kind of image.
             * We use a nonvolatile flag to ensure that only one warning message
             * appears per data segment.
             */
            if !entropy.insufficient_data {
                WARNMS(cinfo, J_MESSAGE_CODE::JWRN_HIT_MARKER)?;
                entropy.insufficient_data = true;
            }
            /* Fill the buffer with zero bits */
            get_buffer <<= MIN_GET_BITS - bits_left;
            bits_left = MIN_GET_BITS;
        }
    }

    /* Unload the local registers */
    state.next_input_byte = next_input_byte;
    state.bytes_in_buffer = bytes_in_buffer;
    state.get_buffer = get_buffer;
    state.bits_left = bits_left;

    Ok(true)
}

/* Macro version of the above, which performs much better but does not
handle markers.  We have to hand off any blocks with markers to the
slower routines. */

// upstream: src/jdhuff.c GET_BYTE
/// Loads the byte at `buffer` (an offset into `bytes`, the source buffer).
#[cfg(not(target_pointer_width = "64"))]
#[inline]
#[expect(non_snake_case, reason = "C macro name")]
fn GET_BYTE(
    bytes: &[JOCTET],
    buffer: &mut usize,
    get_buffer: &mut bit_buf_type,
    bits_left: &mut i32,
    unread_marker: &mut i32,
) {
    let c0 = bytes[*buffer];
    *buffer += 1;
    let c1 = bytes[*buffer];
    /* Pre-execute most common case */
    *get_buffer = (*get_buffer << 8) | bit_buf_type::from(c0);
    *bits_left += 8;
    if c0 == 0xFF {
        /* Pre-execute case of FF/00, which represents an FF data byte */
        *buffer += 1;
        if c1 != 0 {
            /* Oops, it's actually a marker indicating end of compressed data. */
            *unread_marker = i32::from(c1);
            /* Back out pre-execution and fill the buffer with zero bits */
            *buffer -= 2;
            *get_buffer &= !0xFF;
        }
    }
}

/// Lossless conversion from `u64` to `bit_buf_type` (`usize`) on 64-bit targets.
/// Not an upstream item.
#[cfg(target_pointer_width = "64")]
#[inline]
#[expect(
    clippy::cast_possible_truncation,
    reason = "gated on target_pointer_width = \"64\" where usize is 64 bits"
)]
fn u64_to_bitbuf(v: u64) -> bit_buf_type {
    v as bit_buf_type
}

/// SWAR test: returns `true` if any byte of `v` is `0xFF`. Not an upstream item.
#[cfg(target_pointer_width = "64")]
#[inline(always)]
#[expect(
    clippy::inline_always,
    reason = "measured: SWAR 0xFF test in hot bit-buffer refill"
)]
pub(crate) fn has_0xff_u64(v: u64) -> bool {
    let x = !v;
    (x.wrapping_sub(0x0101_0101_0101_0101) & !x & 0x8080_8080_8080_8080) != 0
}

/// Compact byte-sized copy of `jpeg_natural_order` for the 64-bit fast AC
/// loop (values are all in `0..=63`, fitting in a single cache line on ARM64).
/// Not an upstream item.
#[cfg(target_pointer_width = "64")]
pub(crate) const ZIGZAG_U8: [u8; 80] = [
    0, 1, 8, 16, 9, 2, 3, 10, 17, 24, 32, 25, 18, 11, 4, 5, 12, 19, 26, 33, 40, 48, 41, 34, 27, 20,
    13, 6, 7, 14, 21, 28, 35, 42, 49, 56, 57, 50, 43, 36, 29, 22, 15, 23, 30, 37, 44, 51, 58, 59,
    52, 45, 38, 31, 39, 46, 53, 60, 61, 54, 47, 55, 62, 63, 63, 63, 63, 63, 63, 63, 63, 63, 63, 63,
    63, 63, 63, 63, 63, 63,
];

/// Flag bit set in `unread_marker` when `huff_decode_msb_slow` encounters a
/// corrupt >16-bit Huffman code; outside the upstream `BUFSIZE * blocks_in_MCU`
/// tail window this silently emits 0 like C's `HUFF_DECODE_FAST`, and inside
/// the tail window it falls back to `decode_mcu_slow` so `JWRN_HUFF_BAD_CODE`
/// matches upstream identically. Not an upstream item.
#[cfg(target_pointer_width = "64")]
const BAD_CODE_FLAG: i32 = 1 << 16;

// upstream: src/jdhuff.c FILL_BIT_BUFFER_FAST (0xFF/tail fallback, MSB bit buffer)
#[cfg(target_pointer_width = "64")]
#[cold]
fn refill_msb_slow(
    src_bytes: &[JOCTET],
    mut pos: usize,
    mut bit_buf: u64,
    mut bits_left: u32,
    unread_marker: &mut i32,
) -> (usize, u64, u32) {
    // Discard any unconsumed lookahead bits below `bits_left` left by the
    // unmasked 8-byte Variant-4 fast refill before inserting bytes.
    if bits_left == 0 {
        bit_buf = 0;
    } else {
        let shift = 64 - bits_left;
        bit_buf = (bit_buf >> shift) << shift;
    }
    while bits_left <= 55 {
        let Some(&[c0, c1]) = src_bytes.get(pos..).and_then(<[u8]>::first_chunk::<2>) else {
            *unread_marker |= 1;
            return (pos, bit_buf, bits_left | 0x38);
        };
        pos += 1;
        let byte = if c0 == 0xFF {
            pos += 1;
            if c1 != 0 {
                *unread_marker |= i32::from(c1);
                return (pos - 2, bit_buf, bits_left | 0x38);
            }
            0xFFu64
        } else {
            u64::from(c0)
        };
        bit_buf |= byte << (56 - bits_left);
        bits_left += 8;
    }
    (pos, bit_buf, bits_left)
}

// upstream: src/jdhuff.c FILL_BIT_BUFFER_FAST (MSB-aligned 64-bit fast refill)
/// Refills an MSB-aligned 64-bit bit buffer to 56..=63 valid bits when
/// `*bits_left < 32`.
///
/// Uses an unmasked 8-byte big-endian load when none of the 8 bytes is `0xFF`:
/// the `8 - (*bits_left & 7)` unconsumed bits of byte `nbytes` that land in
/// the low bits of `*bit_buf` are guaranteed non-`0xFF` and therefore identical
/// to the top bits of the next 8-byte load (idempotent under `|=`). Any cold
/// fallback or conversion back via `bitbuf_from_msb` clears those low bits.
#[cfg(target_pointer_width = "64")]
#[inline(always)]
#[expect(
    clippy::inline_always,
    reason = "measured: mirrors C's macro so the fast bits_left check stays in registers"
)]
fn refill_msb(
    src_bytes: &[JOCTET],
    pos: &mut usize,
    bit_buf: &mut u64,
    bits_left: &mut u32,
    unread_marker: &mut i32,
) {
    if *bits_left < 32 {
        if let Some(chunk) = src_bytes.get(*pos..).and_then(<[u8]>::first_chunk::<8>) {
            let raw = u64::from_be_bytes(*chunk);
            if !has_0xff_u64(raw) {
                *bit_buf |= raw >> *bits_left;
                *pos += ((63 - *bits_left) >> 3) as usize;
                *bits_left |= 0x38;
                return;
            }
        }
        (*pos, *bit_buf, *bits_left) =
            refill_msb_slow(src_bytes, *pos, *bit_buf, *bits_left, unread_marker);
    }
}

// upstream: src/jdhuff.h HUFF_DECODE_FAST (overlength slow path, MSB bit buffer)
#[cfg(target_pointer_width = "64")]
#[cold]
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    reason = "C's integer conversions"
)]
fn huff_decode_msb_slow(
    mut bit_buf: u64,
    mut bits_left: u32,
    htbl: &d_derived_tbl,
    mut nb: u32,
    unread_marker: &mut i32,
) -> (i32, u64, u32) {
    let mut code = (bit_buf >> (64 - nb)) as JLONG;
    while code > htbl.maxcode[nb as usize] {
        nb += 1;
        code = (bit_buf >> (64 - nb)) as JLONG;
    }
    bit_buf <<= nb;
    bits_left -= nb;
    let sym = if nb > 16 {
        *unread_marker |= BAD_CODE_FLAG;
        0
    } else {
        i32::from(htbl.pub_.huffval[((code + htbl.valoffset[nb as usize]) as i32 & 0xFF) as usize])
    };
    (sym, bit_buf, bits_left)
}

// upstream: src/jdhuff.h HUFF_DECODE_FAST (MSB bit buffer)
/// Decodes the next Huffman symbol from an MSB-aligned 64-bit buffer known to
/// hold at least 32 valid bits. Takes and returns `(bit_buf, bits_left)` by
/// value so LLVM keeps them in registers across the cold slow-path call.
#[cfg(target_pointer_width = "64")]
#[inline(always)]
#[expect(
    clippy::inline_always,
    reason = "measured: the hot Huffman fast path must inline like C's macro"
)]
fn huff_decode_msb(
    bit_buf: u64,
    bits_left: u32,
    htbl: &d_derived_tbl,
    unread_marker: &mut i32,
) -> (i32, u64, u32) {
    let entry = u32::from(htbl.fast_lookup[(bit_buf >> (64 - FAST_LOOKAHEAD)) as usize]);
    let nb = entry >> 8;
    if nb <= FAST_LOOKAHEAD {
        return ((entry & 0xFF).cast_signed(), bit_buf << nb, bits_left - nb);
    }
    huff_decode_msb_slow(bit_buf, bits_left, htbl, nb, unread_marker)
}

// upstream: src/jdhuff.h GET_BITS + HUFF_EXTEND (MSB bit buffer)
/// Extracts `s` (`1..=15`) bits from an MSB-aligned 64-bit buffer and applies
/// branchless Figure F.12 sign extension.
#[cfg(target_pointer_width = "64")]
#[inline(always)]
#[expect(
    clippy::inline_always,
    reason = "measured: hot coefficient sign-extension in Huffman loop"
)]
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    reason = "C's unsigned/signed bit extraction"
)]
fn get_bits_extend_msb(bit_buf: u64, bits_left: u32, s: u32) -> (i32, u64, u32) {
    let bits = (bit_buf >> (64 - s)) as i32;
    let neg_mask = !((bit_buf.cast_signed()) >> 63) as i32;
    let val = bits.wrapping_add(neg_mask & (NEG_1 << s).wrapping_add(1) as i32);
    (val, bit_buf << s, bits_left - s)
}

/// Decodes one block from an MSB-aligned 64-bit buffer into an optional output
/// block. When `ac_needed` is true and `block` is `Some`, the caller must have
/// zeroed the block (or cleared AC slots). Not an upstream item.
#[cfg(target_pointer_width = "64")]
#[inline(always)]
#[expect(
    clippy::inline_always,
    reason = "measured: shared hot block body for decode_mcu_fast and row-level fast path"
)]
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::too_many_arguments,
    reason = "C's integer conversions and register-held bit-buffer state"
)]
fn decode_block_msb(
    src_bytes: &[JOCTET],
    pos: &mut usize,
    bit_buf_ref: &mut u64,
    bits_left_ref: &mut u32,
    unread_marker: &mut i32,
    dctbl: &d_derived_tbl,
    actbl: &d_derived_tbl,
    dc_needed: bool,
    ac_needed: bool,
    ci: usize,
    last_dc_val: &mut [i32; MAX_COMPS_IN_SCAN],
    block: Option<&mut JBLOCK>,
) {
    let mut cur_pos = *pos;
    let mut bit_buf = *bit_buf_ref;
    let mut bits_left = *bits_left_ref;

    refill_msb(
        src_bytes,
        &mut cur_pos,
        &mut bit_buf,
        &mut bits_left,
        unread_marker,
    );
    let (mut s, nb_buf, nb_left) = huff_decode_msb(bit_buf, bits_left, dctbl, unread_marker);
    bit_buf = nb_buf;
    bits_left = nb_left;
    if s != 0 {
        (s, bit_buf, bits_left) = get_bits_extend_msb(bit_buf, bits_left, s as u32);
    }

    let mut block = block;
    if dc_needed {
        s = s.wrapping_add(last_dc_val[ci]);
        last_dc_val[ci] = s;
        if let Some(block) = block.as_deref_mut() {
            block[0] = s as JCOEF;
        }
    }

    if ac_needed && let Some(block) = block {
        let mut k: usize = 1;
        while k < DCTSIZE2 {
            refill_msb(
                src_bytes,
                &mut cur_pos,
                &mut bit_buf,
                &mut bits_left,
                unread_marker,
            );
            let sym;
            (sym, bit_buf, bits_left) = huff_decode_msb(bit_buf, bits_left, actbl, unread_marker);
            let r = ((sym >> 4) & 15) as usize;
            let s = (sym & 15) as u32;

            if s != 0 {
                k += r;
                let coef;
                (coef, bit_buf, bits_left) = get_bits_extend_msb(bit_buf, bits_left, s);
                block[usize::from(ZIGZAG_U8[k])] = coef as JCOEF;
            } else {
                if r != 15 {
                    break;
                }
                k += 15;
            }
            k += 1;
        }
    } else {
        let mut k: usize = 1;
        while k < DCTSIZE2 {
            refill_msb(
                src_bytes,
                &mut cur_pos,
                &mut bit_buf,
                &mut bits_left,
                unread_marker,
            );
            let sym;
            (sym, bit_buf, bits_left) = huff_decode_msb(bit_buf, bits_left, actbl, unread_marker);
            let r = ((sym >> 4) & 15) as usize;
            let s = (sym & 15) as u32;

            if s != 0 {
                k += r;
                bit_buf <<= s;
                bits_left -= s;
            } else {
                if r != 15 {
                    break;
                }
                k += 15;
            }
            k += 1;
        }
    }

    *pos = cur_pos;
    *bit_buf_ref = bit_buf;
    *bits_left_ref = bits_left;
}

/// Converts right-justified `(get_buffer, bits_left)` to MSB-aligned
/// `(bit_buf, bits_left)`. Returns `None` if `bits_left` is out of `0..=64`.
#[cfg(target_pointer_width = "64")]
#[inline]
pub(crate) fn bitbuf_to_msb(get_buffer: bit_buf_type, bits_left: i32) -> Option<(u64, u32)> {
    if !(0..=64).contains(&bits_left) {
        return None;
    }
    let bl = bits_left.cast_unsigned();
    let buf = if bl == 0 {
        0
    } else {
        (get_buffer as u64) << (64 - bl)
    };
    Some((buf, bl))
}

/// Converts MSB-aligned `(bit_buf, bits_left)` back to right-justified
/// `(get_buffer, bits_left)`.
#[cfg(target_pointer_width = "64")]
#[inline]
pub(crate) fn bitbuf_from_msb(bit_buf: u64, bits_left: u32) -> (bit_buf_type, i32) {
    let buf = if bits_left == 0 {
        0
    } else {
        u64_to_bitbuf(bit_buf >> (64 - bits_left))
    };
    (buf, bits_left.cast_signed())
}

/// Per-block pre-resolved Huffman tables and flags hoisted once per iMCU row
/// for `jdcoefct::decompress_onepass`. Not an upstream item.
#[cfg(target_pointer_width = "64")]
pub(crate) struct FastMcuPlan<'a> {
    pub(crate) blocks_in_mcu: usize,
    pub(crate) dc_tbls: [&'a d_derived_tbl; D_MAX_BLOCKS_IN_MCU],
    pub(crate) ac_tbls: [&'a d_derived_tbl; D_MAX_BLOCKS_IN_MCU],
    pub(crate) ci: [usize; D_MAX_BLOCKS_IN_MCU],
    pub(crate) dc_needed: [bool; D_MAX_BLOCKS_IN_MCU],
    pub(crate) ac_needed: [bool; D_MAX_BLOCKS_IN_MCU],
}

#[cfg(target_pointer_width = "64")]
impl<'a> FastMcuPlan<'a> {
    /// Resolves per-block tables and membership once per iMCU row.
    pub(crate) fn new(
        entropy: &'a huff_entropy_decoder,
        mcu_membership: &[i32; D_MAX_BLOCKS_IN_MCU],
        blocks_in_mcu: usize,
    ) -> Self {
        assert!(
            blocks_in_mcu > 0 && blocks_in_mcu <= D_MAX_BLOCKS_IN_MCU,
            "blocks_in_MCU out of range"
        );
        let dc0 = entropy.dc_derived_tbls[entropy.dc_cur_tbls[0] & (NUM_HUFF_TBLS - 1)]
            .as_deref()
            .expect("derived in start_pass");
        let ac0 = entropy.ac_derived_tbls[entropy.ac_cur_tbls[0] & (NUM_HUFF_TBLS - 1)]
            .as_deref()
            .expect("derived in start_pass");
        let mut dc_tbls = [dc0; D_MAX_BLOCKS_IN_MCU];
        let mut ac_tbls = [ac0; D_MAX_BLOCKS_IN_MCU];
        let mut ci = [0usize; D_MAX_BLOCKS_IN_MCU];
        for blkn in 0..blocks_in_mcu {
            dc_tbls[blkn] = entropy.dc_derived_tbls
                [entropy.dc_cur_tbls[blkn] & (NUM_HUFF_TBLS - 1)]
                .as_deref()
                .expect("derived in start_pass");
            ac_tbls[blkn] = entropy.ac_derived_tbls
                [entropy.ac_cur_tbls[blkn] & (NUM_HUFF_TBLS - 1)]
                .as_deref()
                .expect("derived in start_pass");
            ci[blkn] = (mcu_membership[blkn] & 3).cast_unsigned() as usize;
        }
        Self {
            blocks_in_mcu,
            dc_tbls,
            ac_tbls,
            ci,
            dc_needed: entropy.dc_needed,
            ac_needed: entropy.ac_needed,
        }
    }

    /// Decodes one MCU straight into `mcu_blocks[..self.blocks_in_mcu]`,
    /// zeroing each block that needs AC coefficients. Returns `false` if a
    /// marker was encountered, leaving `pos`/`bit_buf`/`bits_left`/`last_dc_val`
    /// unmodified so the caller can fall back to `decode_mcu_slow`.
    #[inline]
    pub(crate) fn decode_mcu(
        &self,
        src_bytes: &[JOCTET],
        pos: &mut usize,
        bit_buf: &mut u64,
        bits_left: &mut u32,
        last_dc_val: &mut [i32; MAX_COMPS_IN_SCAN],
        mcu_blocks: &mut [JBLOCK; D_MAX_BLOCKS_IN_MCU],
    ) -> bool {
        let mut cur_pos = *pos;
        let mut cur_buf = *bit_buf;
        let mut cur_bits = *bits_left;
        let mut cur_dc = *last_dc_val;
        let mut unread_marker = 0i32;

        for blkn in 0..self.blocks_in_mcu {
            let ac_needed = self.ac_needed[blkn];
            if ac_needed {
                mcu_blocks[blkn] = [0; DCTSIZE2];
            }
            decode_block_msb(
                src_bytes,
                &mut cur_pos,
                &mut cur_buf,
                &mut cur_bits,
                &mut unread_marker,
                self.dc_tbls[blkn],
                self.ac_tbls[blkn],
                self.dc_needed[blkn],
                ac_needed,
                self.ci[blkn],
                &mut cur_dc,
                Some(&mut mcu_blocks[blkn]),
            );
        }

        if unread_marker != 0
            && ((unread_marker & !BAD_CODE_FLAG) != 0
                || src_bytes.len() - *pos < BUFSIZE * self.blocks_in_mcu)
        {
            return false;
        }

        *pos = cur_pos;
        *bit_buf = cur_buf;
        *bits_left = cur_bits;
        *last_dc_val = cur_dc;
        true
    }

    /// Decodes one MCU straight into `out_blocks[..self.blocks_in_mcu]` (or
    /// discards coefficients when `out_blocks` is `None`), matching
    /// [`Self::decode_mcu`] and [`decode_mcu_fast`] on markers, short tails,
    /// and corrupt `>16`-bit Huffman codes. On `false`, `pos`/`bit_buf`/
    /// `bits_left`/`last_dc_val` are left untouched and `out_blocks` is zeroed
    /// so the caller can fall back to `decode_mcu`.
    #[inline]
    pub(crate) fn decode_mcu_slice(
        &self,
        src_bytes: &[JOCTET],
        pos: &mut usize,
        bit_buf: &mut u64,
        bits_left: &mut u32,
        last_dc_val: &mut [i32; MAX_COMPS_IN_SCAN],
        mut out_blocks: Option<&mut [JBLOCK]>,
    ) -> bool {
        let mut cur_pos = *pos;
        let mut cur_buf = *bit_buf;
        let mut cur_bits = *bits_left;
        let mut cur_dc = *last_dc_val;
        let mut unread_marker = 0i32;

        for blkn in 0..self.blocks_in_mcu {
            let ac_needed = self.ac_needed[blkn];
            let block = out_blocks.as_deref_mut().map(|blocks| {
                if ac_needed {
                    blocks[blkn] = [0; DCTSIZE2];
                }
                &mut blocks[blkn]
            });
            decode_block_msb(
                src_bytes,
                &mut cur_pos,
                &mut cur_buf,
                &mut cur_bits,
                &mut unread_marker,
                self.dc_tbls[blkn],
                self.ac_tbls[blkn],
                self.dc_needed[blkn],
                ac_needed,
                self.ci[blkn],
                &mut cur_dc,
                block,
            );
        }

        if unread_marker != 0
            && ((unread_marker & !BAD_CODE_FLAG) != 0
                || src_bytes.len() - *pos < BUFSIZE * self.blocks_in_mcu)
        {
            if let Some(blocks) = out_blocks {
                blocks[..self.blocks_in_mcu].fill([0; DCTSIZE2]);
            }
            return false;
        }

        *pos = cur_pos;
        *bit_buf = cur_buf;
        *bits_left = cur_bits;
        *last_dc_val = cur_dc;
        true
    }
}

/// Cold fallback for [`exact_refill_msb`] delegating to upstream
/// [`jpeg_fill_bit_buffer`]. Not an upstream item.
#[cfg(target_pointer_width = "64")]
#[cold]
fn exact_refill_msb_slow(
    cinfo: j_decompress_ptr<'_, '_>,
    entropy_pub: &mut jpeg_entropy_decoder,
    next_input_byte: &mut usize,
    bytes_in_buffer: &mut usize,
    bit_buf: u64,
    bits_left: u32,
    nbits: i32,
) -> Result<Option<(u64, u32)>, ErrorExit> {
    let (get_buffer, cur_bits) = bitbuf_from_msb(bit_buf, bits_left);
    let mut state = bitread_working_state {
        next_input_byte: *next_input_byte,
        bytes_in_buffer: *bytes_in_buffer,
        get_buffer: 0,
        bits_left: 0,
    };
    if !jpeg_fill_bit_buffer(cinfo, entropy_pub, &mut state, get_buffer, cur_bits, nbits)? {
        return Ok(None);
    }
    *next_input_byte = state.next_input_byte;
    *bytes_in_buffer = state.bytes_in_buffer;
    let (new_buf, new_bits) =
        bitbuf_to_msb(state.get_buffer, state.bits_left).expect("bits_left in 0..=64");
    Ok(Some((new_buf, new_bits)))
}

/// Refills an MSB-aligned 64-bit bit buffer with exact `MIN_GET_BITS` (57-bit)
/// upstream byte-consumption semantics. Uses a 64-bit SWAR fast path when
/// `unread_marker == 0` and at least 8 bytes remain without `0xFF`, falling
/// back to [`jpeg_fill_bit_buffer`] otherwise. Not an upstream item.
#[cfg(target_pointer_width = "64")]
#[inline(always)]
#[expect(
    clippy::inline_always,
    reason = "measured: hot bit-buffer refill in exact-semantics slow/progressive paths"
)]
pub(crate) fn exact_refill_msb(
    cinfo: j_decompress_ptr<'_, '_>,
    entropy_pub: &mut jpeg_entropy_decoder,
    next_input_byte: &mut usize,
    bytes_in_buffer: &mut usize,
    bit_buf: u64,
    bits_left: u32,
    nbits: i32,
) -> Result<Option<(u64, u32)>, ErrorExit> {
    if cinfo.unread_marker == 0 && *bytes_in_buffer >= 8 && bits_left < 57 {
        let bytes = cinfo.src().buffer.bytes();
        if let Some(chunk) = bytes
            .get(*next_input_byte..)
            .and_then(<[u8]>::first_chunk::<8>)
        {
            let raw = u64::from_be_bytes(*chunk);
            if bits_left == 0 {
                if !has_0xff_u64(raw) {
                    *next_input_byte += 8;
                    *bytes_in_buffer -= 8;
                    return Ok(Some((raw, 64)));
                }
            } else {
                let add_bytes = ((64 - bits_left) >> 3) as usize;
                let add_bits = (64 - bits_left) & !7;
                let masked = raw & !(!0u64 >> add_bits);
                if !has_0xff_u64(masked) {
                    *next_input_byte += add_bytes;
                    *bytes_in_buffer -= add_bytes;
                    return Ok(Some((
                        bit_buf | (masked >> bits_left),
                        bits_left + add_bits,
                    )));
                }
            }
        }
    }
    exact_refill_msb_slow(
        cinfo,
        entropy_pub,
        next_input_byte,
        bytes_in_buffer,
        bit_buf,
        bits_left,
        nbits,
    )
}

/// Cold fallback for [`exact_huff_decode_msb`] when a Huffman code exceeds the
/// lookahead table or fewer than `HUFF_LOOKAHEAD` bits remain. Handles valid
/// 9..=16-bit codes inline when `bits_left >= 16`, delegating bad codes and
/// short buffers to upstream [`jpeg_huff_decode`]. Not an upstream item.
#[cfg(target_pointer_width = "64")]
#[cold]
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::too_many_arguments,
    reason = "C's integer conversions and register-held state"
)]
fn exact_huff_decode_msb_slow(
    cinfo: j_decompress_ptr<'_, '_>,
    entropy_pub: &mut jpeg_entropy_decoder,
    next_input_byte: &mut usize,
    bytes_in_buffer: &mut usize,
    bit_buf: u64,
    bits_left: u32,
    tbl: &d_derived_tbl,
    min_bits: i32,
) -> Result<Option<(i32, u64, u32)>, ErrorExit> {
    if min_bits > HUFF_LOOKAHEAD && bits_left >= 16 {
        let mut l = min_bits as u32;
        let mut code: JLONG = crate::jmorecfg::u32_to_c_long((bit_buf >> (64 - l)) as u32);
        while l <= 16 && code > tbl.maxcode[l as usize] {
            l += 1;
            code = crate::jmorecfg::u32_to_c_long((bit_buf >> (64 - l)) as u32);
        }
        if l <= 16 {
            let sym =
                i32::from(tbl.pub_.huffval[(code + tbl.valoffset[l as usize]) as i32 as usize]);
            return Ok(Some((sym, bit_buf << l, bits_left - l)));
        }
    }
    let (get_buffer, cur_bits) = bitbuf_from_msb(bit_buf, bits_left);
    let mut state = bitread_working_state {
        next_input_byte: *next_input_byte,
        bytes_in_buffer: *bytes_in_buffer,
        get_buffer: 0,
        bits_left: 0,
    };
    let result = jpeg_huff_decode(
        cinfo,
        entropy_pub,
        &mut state,
        get_buffer,
        cur_bits,
        tbl,
        min_bits.min(HUFF_LOOKAHEAD + 1),
    )?;
    if result < 0 {
        return Ok(None);
    }
    *next_input_byte = state.next_input_byte;
    *bytes_in_buffer = state.bytes_in_buffer;
    let (new_buf, new_bits) =
        bitbuf_to_msb(state.get_buffer, state.bits_left).expect("bits_left in 0..=64");
    Ok(Some((result, new_buf, new_bits)))
}

/// Decodes one Huffman symbol from an MSB-aligned 64-bit buffer with exact
/// upstream refill/suspension semantics. Returns `Ok(None)` on suspension.
/// Not an upstream item.
#[cfg(target_pointer_width = "64")]
#[inline(always)]
#[expect(
    clippy::inline_always,
    reason = "measured: hot Huffman decode in exact-semantics slow/progressive paths"
)]
#[expect(clippy::cast_sign_loss, reason = "lookup code lengths are positive")]
pub(crate) fn exact_huff_decode_msb(
    cinfo: j_decompress_ptr<'_, '_>,
    entropy_pub: &mut jpeg_entropy_decoder,
    next_input_byte: &mut usize,
    bytes_in_buffer: &mut usize,
    mut bit_buf: u64,
    mut bits_left: u32,
    tbl: &d_derived_tbl,
) -> Result<Option<(i32, u64, u32)>, ErrorExit> {
    if bits_left < HUFF_LOOKAHEAD as u32 {
        let Some((b, bl)) = exact_refill_msb(
            cinfo,
            entropy_pub,
            next_input_byte,
            bytes_in_buffer,
            bit_buf,
            bits_left,
            0,
        )?
        else {
            return Ok(None);
        };
        bit_buf = b;
        bits_left = bl;
        if bits_left < HUFF_LOOKAHEAD as u32 {
            return exact_huff_decode_msb_slow(
                cinfo,
                entropy_pub,
                next_input_byte,
                bytes_in_buffer,
                bit_buf,
                bits_left,
                tbl,
                1,
            );
        }
    }
    if bits_left >= FAST_LOOKAHEAD {
        let entry = u32::from(tbl.fast_lookup[(bit_buf >> (64 - FAST_LOOKAHEAD)) as usize]);
        let nb = entry >> 8;
        if nb <= FAST_LOOKAHEAD {
            return Ok(Some((
                (entry & 0xFF).cast_signed(),
                bit_buf << nb,
                bits_left - nb,
            )));
        }
        return exact_huff_decode_msb_slow(
            cinfo,
            entropy_pub,
            next_input_byte,
            bytes_in_buffer,
            bit_buf,
            bits_left,
            tbl,
            nb.cast_signed(),
        );
    }
    let entry = tbl.lookup[(bit_buf >> 56) as usize];
    let nb = (entry >> HUFF_LOOKAHEAD) as u32;
    if nb <= HUFF_LOOKAHEAD as u32 {
        return Ok(Some((
            entry & ((1 << HUFF_LOOKAHEAD) - 1),
            bit_buf << nb,
            bits_left - nb,
        )));
    }
    exact_huff_decode_msb_slow(
        cinfo,
        entropy_pub,
        next_input_byte,
        bytes_in_buffer,
        bit_buf,
        bits_left,
        tbl,
        nb.cast_signed(),
    )
}

/// Minimum bytes required in the source buffer per block to enter the fast
/// path (mirrors upstream `BUFSIZE` so fast/slow switchover and trailing
/// buffer state match C identically).
#[cfg(target_pointer_width = "64")]
pub(crate) const FAST_MIN_BYTES_PER_BLOCK: usize = BUFSIZE;

// upstream: src/jdhuff.c FILL_BIT_BUFFER_FAST
/// Pre-fetches 16 bits, because the holding register is 32-bit.
#[cfg(not(target_pointer_width = "64"))]
#[inline]
#[expect(non_snake_case, reason = "C macro name")]
fn FILL_BIT_BUFFER_FAST(
    bytes: &[JOCTET],
    buffer: &mut usize,
    get_buffer: &mut bit_buf_type,
    bits_left: &mut i32,
    unread_marker: &mut i32,
) {
    if *bits_left <= 16 {
        for _ in 0..2 {
            GET_BYTE(bytes, buffer, get_buffer, bits_left, unread_marker);
        }
    }
}

/*
 * Code for extracting next Huffman-coded symbol from input bit stream.
 * Again, this is time-critical and we make the main paths be macros.
 *
 * We use a lookahead table to process codes of up to HUFF_LOOKAHEAD bits
 * without looping.  Usually, more than 95% of the Huffman codes will be 8
 * or fewer bits long.  The few overlength codes are handled with a loop,
 * which need not be inline code.
 *
 * Notes about the HUFF_DECODE macro:
 * 1. Near the end of the data segment, we may fail to get enough bits
 *    for a lookahead.  In that case, we do it the hard way.
 * 2. If the lookahead table contains no entry, the next code must be
 *    more than HUFF_LOOKAHEAD bits long.
 * 3. jpeg_huff_decode returns -1 if forced to suspend.
 */

// upstream: src/jdhuff.h HUFF_DECODE
/// Decodes the next Huffman-coded symbol; `None` where the macro takes its
/// `failaction` (suspension). The `slowlabel` jump is the shared
/// `jpeg_huff_decode` branch.
///
/// # Errors
///
/// What `jpeg_fill_bit_buffer` or `jpeg_huff_decode` reports.
#[inline]
#[expect(non_snake_case, reason = "C macro name")]
#[expect(clippy::cast_sign_loss, reason = "C's array index")]
pub fn HUFF_DECODE(
    cinfo: j_decompress_ptr<'_, '_>,
    entropy: &mut jpeg_entropy_decoder,
    state: &mut bitread_working_state,
    get_buffer: &mut bit_buf_type,
    bits_left: &mut i32,
    htbl: &d_derived_tbl,
) -> Result<Option<i32>, ErrorExit> {
    let mut slow = false;
    if *bits_left < HUFF_LOOKAHEAD {
        if !jpeg_fill_bit_buffer(cinfo, entropy, state, *get_buffer, *bits_left, 0)? {
            return Ok(None);
        }
        *get_buffer = state.get_buffer;
        *bits_left = state.bits_left;
        if *bits_left < HUFF_LOOKAHEAD {
            slow = true;
        }
    }
    let nb = if slow {
        1
    } else {
        let look = PEEK_BITS(*get_buffer, *bits_left, HUFF_LOOKAHEAD);
        let nb = htbl.lookup[look as usize] >> HUFF_LOOKAHEAD;
        if nb <= HUFF_LOOKAHEAD {
            DROP_BITS(bits_left, nb);
            return Ok(Some(
                htbl.lookup[look as usize] & ((1 << HUFF_LOOKAHEAD) - 1),
            ));
        }
        nb
    };
    /* slowlabel: */
    let result = jpeg_huff_decode(cinfo, entropy, state, *get_buffer, *bits_left, htbl, nb)?;
    if result < 0 {
        return Ok(None);
    }
    *get_buffer = state.get_buffer;
    *bits_left = state.bits_left;
    Ok(Some(result))
}

// upstream: src/jdhuff.h HUFF_DECODE_FAST
/// Decodes the next Huffman-coded symbol from a buffer known to hold
/// enough bytes, setting `nb` to its code length.
// C's HUFF_DECODE_FAST is a macro. With plain `#[inline]` LLVM keeps this
// call out of line, so the `&mut` bit-buffer state lives in memory instead of
// registers; forcing it inline made baseline decodes 23-40 % faster with
// identical output (ADR 0004, 2026-11-12 amendment).
#[cfg(not(target_pointer_width = "64"))]
#[inline(always)]
#[expect(
    clippy::inline_always,
    reason = "measured: the hot Huffman fast path must inline like C's macro"
)]
#[expect(non_snake_case, reason = "C macro name")]
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    reason = "C's integer conversions"
)]
fn HUFF_DECODE_FAST(
    bytes: &[JOCTET],
    buffer: &mut usize,
    get_buffer: &mut bit_buf_type,
    bits_left: &mut i32,
    unread_marker: &mut i32,
    nb: &mut i32,
    htbl: &d_derived_tbl,
) -> i32 {
    FILL_BIT_BUFFER_FAST(bytes, buffer, get_buffer, bits_left, unread_marker);
    let mut s = PEEK_BITS(*get_buffer, *bits_left, HUFF_LOOKAHEAD);
    s = htbl.lookup[s as usize];
    *nb = s >> HUFF_LOOKAHEAD;
    /* Pre-execute the common case of nb <= HUFF_LOOKAHEAD */
    DROP_BITS(bits_left, *nb);
    s &= (1 << HUFF_LOOKAHEAD) - 1;
    if *nb > HUFF_LOOKAHEAD {
        /* Equivalent of jpeg_huff_decode() */
        /* Don't use GET_BITS() here because we don't want to modify bits_left */
        s = ((*get_buffer >> *bits_left) & ((1 << *nb) - 1)) as i32;
        while JLONG::from(s) > htbl.maxcode[*nb as usize] {
            s <<= 1;
            s |= GET_BITS(*get_buffer, bits_left, 1);
            *nb += 1;
        }
        if *nb > 16 {
            s = 0;
        } else {
            s = i32::from(
                htbl.pub_.huffval
                    [((JLONG::from(s) + htbl.valoffset[*nb as usize]) as i32 & 0xFF) as usize],
            );
        }
    }
    s
}

// upstream: src/jdhuff.c jpeg_huff_decode
/// Out-of-line code for Huffman code decoding: returns the symbol, or -1
/// if forced to suspend. See [`jpeg_fill_bit_buffer`] for the parameters.
///
/// # Errors
///
/// What `jpeg_fill_bit_buffer` or the warning reports.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "C's integer conversions"
)]
pub fn jpeg_huff_decode(
    cinfo: j_decompress_ptr<'_, '_>,
    entropy: &mut jpeg_entropy_decoder,
    state: &mut bitread_working_state,
    mut get_buffer: bit_buf_type,
    mut bits_left: i32,
    htbl: &d_derived_tbl,
    min_bits: i32,
) -> Result<i32, ErrorExit> {
    let mut l = min_bits;

    /* HUFF_DECODE has determined that the code is at least min_bits */
    /* bits long, so fetch that many bits in one swoop. */

    if !CHECK_BIT_BUFFER(cinfo, entropy, state, &mut get_buffer, &mut bits_left, l)? {
        return Ok(-1);
    }
    let mut code = JLONG::from(GET_BITS(get_buffer, &mut bits_left, l));

    /* Collect the rest of the Huffman code one bit at a time. */
    /* This is per Figure F.16. */

    while code > htbl.maxcode[l as usize] {
        code <<= 1;
        if !CHECK_BIT_BUFFER(cinfo, entropy, state, &mut get_buffer, &mut bits_left, 1)? {
            return Ok(-1);
        }
        code |= JLONG::from(GET_BITS(get_buffer, &mut bits_left, 1));
        l += 1;
    }

    /* Unload the local registers */
    state.get_buffer = get_buffer;
    state.bits_left = bits_left;

    /* With garbage input we may reach the sentinel value l = 17. */

    if l > 16 {
        WARNMS(cinfo, J_MESSAGE_CODE::JWRN_HUFF_BAD_CODE)?;
        return Ok(0); /* fake a zero as the safest result */
    }

    Ok(i32::from(
        htbl.pub_.huffval[(code + htbl.valoffset[l as usize]) as i32 as usize],
    ))
}

// upstream: src/jdhuff.c NEG_1
const NEG_1: u32 = u32::MAX;

// upstream: src/jdhuff.c HUFF_EXTEND
/// Figure F.12: extends the sign bit (the `AVOID_TABLES` form, which
/// upstream defines).
#[inline]
#[expect(non_snake_case, reason = "C macro name")]
#[expect(
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    reason = "C's unsigned arithmetic"
)]
#[must_use]
pub fn HUFF_EXTEND(x: i32, s: i32) -> i32 {
    (x as u32).wrapping_add((((x - (1 << (s - 1))) >> 31) as u32) & (NEG_1 << s).wrapping_add(1))
        as i32
}

// upstream: src/jdhuff.c savable_state
/// The state that changes within an MCU, but must not be updated
/// permanently until we complete the MCU.
#[expect(non_camel_case_types, reason = "C type name")]
#[derive(Clone, Copy, Debug, Default)]
pub struct savable_state {
    /// Last DC coefficient for each component.
    pub last_dc_val: [i32; MAX_COMPS_IN_SCAN],
}

// upstream: src/jdhuff.c huff_entropy_decoder
/// Expanded entropy decoder object for Huffman decoding.
#[expect(non_camel_case_types, reason = "C type name")]
#[derive(Debug)]
pub struct huff_entropy_decoder {
    /// Public fields.
    pub pub_: jpeg_entropy_decoder,

    /* These fields are loaded into local variables at start of each MCU.
     * In case of suspension, we exit WITHOUT updating them.
     */
    /// Bit buffer at start of MCU.
    pub bitstate: bitread_perm_state,
    /// Other state at start of MCU.
    pub saved: savable_state,

    /* These fields are NOT loaded into local working state. */
    /// MCUs left in this restart interval.
    pub restarts_to_go: u32,

    /* Pointers to derived tables (these workspaces have image lifespan) */
    /// Derived DC tables.
    pub dc_derived_tbls: [Option<Box<d_derived_tbl>>; NUM_HUFF_TBLS],
    /// Derived AC tables.
    pub ac_derived_tbls: [Option<Box<d_derived_tbl>>; NUM_HUFF_TBLS],

    /* Precalculated info set up by start_pass for use in decode_mcu: */
    /// The number of the derived DC table to use for each block within an
    /// MCU.
    pub dc_cur_tbls: [usize; D_MAX_BLOCKS_IN_MCU],
    /// The number of the derived AC table to use for each block.
    pub ac_cur_tbls: [usize; D_MAX_BLOCKS_IN_MCU],
    /// Whether we care about the DC coefficient values for each block.
    pub dc_needed: [bool; D_MAX_BLOCKS_IN_MCU],
    /// Whether we care about the AC coefficient values for each block.
    pub ac_needed: [bool; D_MAX_BLOCKS_IN_MCU],
}

/// `sizeof(huff_entropy_decoder)` on the target.
#[expect(non_upper_case_globals, reason = "C type name")]
pub const SIZEOF_huff_entropy_decoder: usize = CLayout::structure(&[
    // struct jpeg_entropy_decoder
    CLayout::structure(&[C_POINTER.array(4), C_BOOLEAN]),
    // bitread_perm_state
    CLayout::structure(&[C_SIZE_T, C_INT]),
    // savable_state
    CLayout::structure(&[C_INT.array(MAX_COMPS_IN_SCAN)]),
    C_INT,
    C_POINTER.array(NUM_HUFF_TBLS),
    C_POINTER.array(NUM_HUFF_TBLS),
    C_POINTER.array(D_MAX_BLOCKS_IN_MCU),
    C_POINTER.array(D_MAX_BLOCKS_IN_MCU),
    C_BOOLEAN.array(D_MAX_BLOCKS_IN_MCU),
    C_BOOLEAN.array(D_MAX_BLOCKS_IN_MCU),
])
.size;

/// Runs `body` with the Huffman decoder taken out of `cinfo.entropy`, and
/// puts it back afterwards, also when `body` fails. Not an upstream item.
///
/// # Panics
///
/// When `cinfo.entropy` does not hold a Huffman decoder.
fn with_entropy<R>(
    cinfo: j_decompress_ptr<'_, '_>,
    body: impl FnOnce(j_decompress_ptr<'_, '_>, &mut huff_entropy_decoder) -> Result<R, ErrorExit>,
) -> Result<R, ErrorExit> {
    let mut slot = cinfo.entropy.take().expect("cinfo->entropy is NULL");
    let result = match &mut *slot {
        jpeg_entropy_decoder_impl::huff_entropy_decoder(entropy) => body(cinfo, entropy),
        _ => unreachable!("cinfo->entropy is not a huff_entropy_decoder"),
    };
    cinfo.entropy = Some(slot);
    result
}

// upstream: src/jdhuff.c start_pass_huff_decoder
/// Initializes for a Huffman-compressed scan.
///
/// # Errors
///
/// What the warning or `jpeg_make_d_derived_tbl` reports.
///
/// # Panics
///
/// When `cinfo.entropy` does not hold a Huffman decoder, or a component
/// of the scan is absent.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    reason = "C's integer conversions"
)]
pub fn start_pass_huff_decoder(cinfo: j_decompress_ptr<'_, '_>) -> Result<(), ErrorExit> {
    with_entropy(cinfo, |cinfo, entropy| {
        /* Check that the scan parameters Ss, Se, Ah/Al are OK for sequential JPEG.
         * This ought to be an error condition, but we make it a warning because
         * there are some baseline files out there with all zeroes in these bytes.
         */
        if cinfo.Ss != 0 || cinfo.Se != DCTSIZE2 as i32 - 1 || cinfo.Ah != 0 || cinfo.Al != 0 {
            WARNMS(cinfo, J_MESSAGE_CODE::JWRN_NOT_SEQUENTIAL)?;
        }

        let mut dc_done: u8 = 0;
        let mut ac_done: u8 = 0;
        for ci in 0..cinfo.comps_in_scan.unsigned_abs() as usize {
            let index = cinfo.cur_comp_info[ci].expect("cur_comp_info[ci] is NULL");
            let compptr = &cinfo.comp_info()[index];
            let dctbl = compptr.dc_tbl_no;
            let actbl = compptr.ac_tbl_no;
            /* Compute derived values for Huffman tables; skip duplicate tables
             * already derived in this scan (e.g. Cb and Cr sharing table 1).
             */
            // C forms the slot pointer before jpeg_make_d_derived_tbl rejects
            // an out-of-range number; the remainder only keeps that slot in
            // bounds until then.
            if !(0..NUM_HUFF_TBLS as i32).contains(&dctbl) || (dc_done & (1u8 << dctbl)) == 0 {
                jpeg_make_d_derived_tbl(
                    cinfo,
                    true,
                    dctbl,
                    &mut entropy.dc_derived_tbls[dctbl.unsigned_abs() as usize % NUM_HUFF_TBLS],
                )?;
                dc_done |= 1u8 << dctbl;
            }
            if !(0..NUM_HUFF_TBLS as i32).contains(&actbl) || (ac_done & (1u8 << actbl)) == 0 {
                jpeg_make_d_derived_tbl(
                    cinfo,
                    false,
                    actbl,
                    &mut entropy.ac_derived_tbls[actbl.unsigned_abs() as usize % NUM_HUFF_TBLS],
                )?;
                ac_done |= 1u8 << actbl;
            }
            /* Initialize DC predictions to 0 */
            entropy.saved.last_dc_val[ci] = 0;
        }

        /* Precalculate decoding info for each block in an MCU of this scan */
        for blkn in 0..cinfo.blocks_in_MCU.unsigned_abs() as usize {
            let ci = cinfo.MCU_membership[blkn].unsigned_abs() as usize;
            let index = cinfo.cur_comp_info[ci].expect("cur_comp_info[ci] is NULL");
            let compptr = &cinfo.comp_info()[index];
            /* Precalculate which table to use for each block */
            entropy.dc_cur_tbls[blkn] = compptr.dc_tbl_no.unsigned_abs() as usize;
            entropy.ac_cur_tbls[blkn] = compptr.ac_tbl_no.unsigned_abs() as usize;
            /* Decide whether we really care about the coefficient values */
            if compptr.component_needed {
                entropy.dc_needed[blkn] = true;
                /* we don't need the ACs if producing a 1/8th-size image */
                entropy.ac_needed[blkn] = compptr.DCT_scaled_size > 1;
            } else {
                entropy.dc_needed[blkn] = false;
                entropy.ac_needed[blkn] = false;
            }
        }

        /* Initialize bitread state variables */
        entropy.bitstate.bits_left = 0;
        entropy.bitstate.get_buffer = 0; /* unnecessary, but keeps Purify quiet */
        entropy.pub_.insufficient_data = false;

        /* Initialize restart counter */
        entropy.restarts_to_go = cinfo.restart_interval;
        Ok(())
    })
}

// upstream: src/jdhuff.c process_restart
/// Checks for a restart marker and resynchronizes the decoder; `false` if
/// it must suspend.
///
/// # Errors
///
/// What `read_restart_marker` reports.
#[expect(clippy::cast_sign_loss, reason = "C's unsigned arithmetic")]
#[allow(clippy::needless_range_loop, reason = "the C index loops")]
fn process_restart(
    cinfo: j_decompress_ptr<'_, '_>,
    entropy: &mut huff_entropy_decoder,
) -> Result<bool, ErrorExit> {
    /* Throw away any unused bits remaining in bit buffer; */
    /* include any full bytes in next_marker's count of discarded bytes */
    let marker = &mut cinfo.marker_mut().pub_;
    marker.discarded_bytes = marker
        .discarded_bytes
        .wrapping_add((entropy.bitstate.bits_left / 8) as u32);
    entropy.bitstate.bits_left = 0;

    /* Advance past the RSTn marker */
    let read_restart_marker = cinfo.marker().pub_.read_restart_marker;
    if !read_restart_marker(cinfo)? {
        return Ok(false);
    }

    /* Re-initialize DC predictions to 0 */
    for ci in 0..cinfo.comps_in_scan.unsigned_abs() as usize {
        entropy.saved.last_dc_val[ci] = 0;
    }

    /* Reset restart counter */
    entropy.restarts_to_go = cinfo.restart_interval;

    /* Reset out-of-data flag, unless read_restart_marker left us smack up
     * against a marker.  In that case we will end up treating the next data
     * segment as empty, and we can avoid producing bogus output pixels by
     * leaving the flag set.
     */
    if cinfo.unread_marker == 0 {
        entropy.pub_.insufficient_data = false;
    }

    Ok(true)
}

/// `MCU_data ? MCU_data[blkn] : NULL`. Not an upstream item.
#[expect(non_snake_case, reason = "C names")]
fn mcu_block<'a>(
    MCU_data: &'a mut Option<&mut [&mut JBLOCK]>,
    blkn: usize,
) -> Option<&'a mut JBLOCK> {
    match MCU_data {
        Some(blocks) => Some(&mut *blocks[blkn]),
        None => None,
    }
}

// upstream: src/jdhuff.c decode_mcu_slow
/// Decodes one MCU with the marker-aware bit reader; `false` suspends.
///
/// # Errors
///
/// What the bit reader reports.
#[cfg(target_pointer_width = "64")]
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "C's integer conversions"
)]
#[expect(clippy::too_many_lines, reason = "mirrors the C function")]
#[expect(non_snake_case, reason = "C names")]
fn decode_mcu_slow(
    cinfo: j_decompress_ptr<'_, '_>,
    entropy: &mut huff_entropy_decoder,
    mut MCU_data: Option<&mut [&mut JBLOCK]>,
) -> Result<bool, ErrorExit> {
    let huff_entropy_decoder {
        pub_,
        bitstate,
        saved,
        dc_derived_tbls,
        ac_derived_tbls,
        dc_cur_tbls,
        ac_cur_tbls,
        dc_needed,
        ac_needed,
        ..
    } = entropy;

    let (mut bit_buf, mut bits_left) =
        bitbuf_to_msb(bitstate.get_buffer, bitstate.bits_left).expect("bits_left in 0..=64");
    let mut next_input_byte = cinfo.src().next_input_byte;
    let mut bytes_in_buffer = cinfo.src().bytes_in_buffer;
    let mut state = *saved;
    let blocks_in_mcu = cinfo.blocks_in_MCU.unsigned_abs() as usize;

    for blkn in 0..blocks_in_mcu {
        let mut block = mcu_block(&mut MCU_data, blkn);
        let dctbl = dc_derived_tbls[dc_cur_tbls[blkn]]
            .as_deref()
            .expect("derived in start_pass");
        let actbl = ac_derived_tbls[ac_cur_tbls[blkn]]
            .as_deref()
            .expect("derived in start_pass");

        /* Section F.2.2.1: decode the DC coefficient difference */
        let Some((mut s, next_buf, next_bits)) = exact_huff_decode_msb(
            cinfo,
            pub_,
            &mut next_input_byte,
            &mut bytes_in_buffer,
            bit_buf,
            bits_left,
            dctbl,
        )?
        else {
            return Ok(false);
        };
        bit_buf = next_buf;
        bits_left = next_bits;
        if s != 0 {
            let su = s as u32;
            if bits_left < su {
                let Some((refill_buf, refill_bits)) = exact_refill_msb(
                    cinfo,
                    pub_,
                    &mut next_input_byte,
                    &mut bytes_in_buffer,
                    bit_buf,
                    bits_left,
                    s,
                )?
                else {
                    return Ok(false);
                };
                bit_buf = refill_buf;
                bits_left = refill_bits;
            }
            (s, bit_buf, bits_left) = get_bits_extend_msb(bit_buf, bits_left, su);
        }

        if dc_needed[blkn] {
            let ci = cinfo.MCU_membership[blkn].unsigned_abs() as usize;
            s = s.wrapping_add(state.last_dc_val[ci]);
            state.last_dc_val[ci] = s;
            if let Some(block) = block.as_deref_mut() {
                block[0] = s as JCOEF;
            }
        }

        if ac_needed[blkn]
            && let Some(block) = block
        {
            let mut k: usize = 1;
            while k < DCTSIZE2 {
                let Some((sym, next_buf, next_bits)) = exact_huff_decode_msb(
                    cinfo,
                    pub_,
                    &mut next_input_byte,
                    &mut bytes_in_buffer,
                    bit_buf,
                    bits_left,
                    actbl,
                )?
                else {
                    return Ok(false);
                };
                bit_buf = next_buf;
                bits_left = next_bits;
                let run = ((sym >> 4) & 15) as usize;
                let s = sym & 15;

                if s != 0 {
                    k += run;
                    let su = s as u32;
                    if bits_left < su {
                        let Some((refill_buf, refill_bits)) = exact_refill_msb(
                            cinfo,
                            pub_,
                            &mut next_input_byte,
                            &mut bytes_in_buffer,
                            bit_buf,
                            bits_left,
                            s,
                        )?
                        else {
                            return Ok(false);
                        };
                        bit_buf = refill_buf;
                        bits_left = refill_bits;
                    }
                    let coef;
                    (coef, bit_buf, bits_left) = get_bits_extend_msb(bit_buf, bits_left, su);
                    block[usize::from(ZIGZAG_U8[k])] = coef as JCOEF;
                } else {
                    if run != 15 {
                        break;
                    }
                    k += 15;
                }
                k += 1;
            }
        } else {
            let mut k: usize = 1;
            while k < DCTSIZE2 {
                let Some((sym, next_buf, next_bits)) = exact_huff_decode_msb(
                    cinfo,
                    pub_,
                    &mut next_input_byte,
                    &mut bytes_in_buffer,
                    bit_buf,
                    bits_left,
                    actbl,
                )?
                else {
                    return Ok(false);
                };
                bit_buf = next_buf;
                bits_left = next_bits;
                let run = ((sym >> 4) & 15) as usize;
                let s = sym & 15;

                if s != 0 {
                    k += run;
                    let su = s as u32;
                    if bits_left < su {
                        let Some((refill_buf, refill_bits)) = exact_refill_msb(
                            cinfo,
                            pub_,
                            &mut next_input_byte,
                            &mut bytes_in_buffer,
                            bit_buf,
                            bits_left,
                            s,
                        )?
                        else {
                            return Ok(false);
                        };
                        bit_buf = refill_buf;
                        bits_left = refill_bits;
                    }
                    bit_buf <<= su;
                    bits_left -= su;
                } else {
                    if run != 15 {
                        break;
                    }
                    k += 15;
                }
                k += 1;
            }
        }
    }

    let (get_buffer, saved_bits) = bitbuf_from_msb(bit_buf, bits_left);
    cinfo.src_mut().next_input_byte = next_input_byte;
    cinfo.src_mut().bytes_in_buffer = bytes_in_buffer;
    bitstate.get_buffer = get_buffer;
    bitstate.bits_left = saved_bits;
    *saved = state;
    Ok(true)
}

// upstream: src/jdhuff.c decode_mcu_slow
/// Decodes one MCU with the marker-aware bit reader; `false` suspends.
///
/// # Errors
///
/// What the bit reader reports.
#[cfg(not(target_pointer_width = "64"))]
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    reason = "C's integer conversions"
)]
#[expect(clippy::too_many_lines, reason = "mirrors the C function")]
#[expect(non_snake_case, reason = "C names")]
fn decode_mcu_slow(
    cinfo: j_decompress_ptr<'_, '_>,
    entropy: &mut huff_entropy_decoder,
    mut MCU_data: Option<&mut [&mut JBLOCK]>,
) -> Result<bool, ErrorExit> {
    let huff_entropy_decoder {
        pub_,
        bitstate,
        saved,
        dc_derived_tbls,
        ac_derived_tbls,
        dc_cur_tbls,
        ac_cur_tbls,
        dc_needed,
        ac_needed,
        ..
    } = entropy;
    /* Outer loop handles each block in the MCU */

    /* Load up working state */
    let (mut get_buffer, mut bits_left, mut br_state) = BITREAD_LOAD_STATE(cinfo, bitstate);
    let mut state = *saved;

    for blkn in 0..cinfo.blocks_in_MCU.unsigned_abs() as usize {
        let mut block = mcu_block(&mut MCU_data, blkn);
        let dctbl = dc_derived_tbls[dc_cur_tbls[blkn]]
            .as_deref()
            .expect("derived in start_pass");
        let actbl = ac_derived_tbls[ac_cur_tbls[blkn]]
            .as_deref()
            .expect("derived in start_pass");

        /* Decode a single block's worth of coefficients */

        /* Section F.2.2.1: decode the DC coefficient difference */
        let Some(mut s) = HUFF_DECODE(
            cinfo,
            pub_,
            &mut br_state,
            &mut get_buffer,
            &mut bits_left,
            dctbl,
        )?
        else {
            return Ok(false);
        };
        if s != 0 {
            if !CHECK_BIT_BUFFER(
                cinfo,
                pub_,
                &mut br_state,
                &mut get_buffer,
                &mut bits_left,
                s,
            )? {
                return Ok(false);
            }
            let r = GET_BITS(get_buffer, &mut bits_left, s);
            s = HUFF_EXTEND(r, s);
        }

        if dc_needed[blkn] {
            /* Convert DC difference to actual value, update last_dc_val */
            let ci = cinfo.MCU_membership[blkn].unsigned_abs() as usize;
            /* Certain malformed JPEG images produce repeated DC coefficient
             * differences of 2047 or -2047, which causes state.last_dc_val[ci] to
             * grow until it overflows or underflows a 32-bit signed integer.  This
             * behavior is, to the best of our understanding, innocuous, and it is
             * unclear how to work around it without potentially affecting
             * performance.  Thus, we (hopefully temporarily) suppress UBSan integer
             * overflow errors for this function and decode_mcu_fast().
             */
            s = s.wrapping_add(state.last_dc_val[ci]);
            state.last_dc_val[ci] = s;
            if let Some(block) = block.as_deref_mut() {
                /* Output the DC coefficient (assumes jpeg_natural_order[0] = 0) */
                block[0] = s as JCOEF;
            }
        }

        if ac_needed[blkn]
            && let Some(block) = block
        {
            /* Section F.2.2.2: decode the AC coefficients */
            /* Since zeroes are skipped, output area must be cleared beforehand */
            let mut k: i32 = 1;
            while k < DCTSIZE2 as i32 {
                let Some(mut s) = HUFF_DECODE(
                    cinfo,
                    pub_,
                    &mut br_state,
                    &mut get_buffer,
                    &mut bits_left,
                    actbl,
                )?
                else {
                    return Ok(false);
                };

                let mut r = s >> 4;
                s &= 15;

                if s != 0 {
                    k += r;
                    if !CHECK_BIT_BUFFER(
                        cinfo,
                        pub_,
                        &mut br_state,
                        &mut get_buffer,
                        &mut bits_left,
                        s,
                    )? {
                        return Ok(false);
                    }
                    r = GET_BITS(get_buffer, &mut bits_left, s);
                    s = HUFF_EXTEND(r, s);
                    /* Output coefficient in natural (dezigzagged) order.
                     * Note: the extra entries in jpeg_natural_order[] will save us
                     * if k >= DCTSIZE2, which could happen if the data is corrupted.
                     */
                    block[jpeg_natural_order[k as usize] as usize] = s as JCOEF;
                } else {
                    if r != 15 {
                        break;
                    }
                    k += 15;
                }
                k += 1;
            }
        } else {
            /* Section F.2.2.2: decode the AC coefficients */
            /* In this path we just discard the values */
            let mut k: i32 = 1;
            while k < DCTSIZE2 as i32 {
                let Some(mut s) = HUFF_DECODE(
                    cinfo,
                    pub_,
                    &mut br_state,
                    &mut get_buffer,
                    &mut bits_left,
                    actbl,
                )?
                else {
                    return Ok(false);
                };

                let r = s >> 4;
                s &= 15;

                if s != 0 {
                    k += r;
                    if !CHECK_BIT_BUFFER(
                        cinfo,
                        pub_,
                        &mut br_state,
                        &mut get_buffer,
                        &mut bits_left,
                        s,
                    )? {
                        return Ok(false);
                    }
                    DROP_BITS(&mut bits_left, s);
                } else {
                    if r != 15 {
                        break;
                    }
                    k += 15;
                }
                k += 1;
            }
        }
    }

    /* Completed MCU, so update state */
    BITREAD_SAVE_STATE(cinfo, bitstate, get_buffer, bits_left, &br_state);
    *saved = state;
    Ok(true)
}

// upstream: src/jdhuff.c decode_mcu_fast
/// Decodes one MCU straight from a source buffer that holds enough bytes;
/// `false` when it meets a marker, so that the slow path redoes the MCU.
#[cfg(target_pointer_width = "64")]
#[expect(non_snake_case, reason = "C names")]
fn decode_mcu_fast(
    cinfo: j_decompress_ptr<'_, '_>,
    entropy: &mut huff_entropy_decoder,
    mut MCU_data: Option<&mut [&mut JBLOCK]>,
) -> bool {
    let (get_buffer, bits_left, mut br_state) = BITREAD_LOAD_STATE(cinfo, &entropy.bitstate);
    let Some((mut bit_buf, mut bits_left)) = bitbuf_to_msb(get_buffer, bits_left) else {
        return false;
    };
    let start = br_state.next_input_byte;
    let avail = br_state.bytes_in_buffer;
    let mut pos = 0usize;
    let mut state = entropy.saved;
    let mut local_unread_marker = 0i32;
    let blocks_in_mcu;

    {
        let jpeg_decompress_struct {
            src,
            blocks_in_MCU,
            MCU_membership,
            ..
        } = &*cinfo;
        let bytes =
            &src.as_deref().expect("cinfo->src is NULL").buffer.bytes()[start..start + avail];
        blocks_in_mcu = blocks_in_MCU.unsigned_abs() as usize;
        assert!(
            blocks_in_mcu <= D_MAX_BLOCKS_IN_MCU,
            "blocks_in_MCU exceeds D_MAX_BLOCKS_IN_MCU"
        );
        for blkn in 0..blocks_in_mcu {
            let block = mcu_block(&mut MCU_data, blkn);
            let dctbl = entropy.dc_derived_tbls[entropy.dc_cur_tbls[blkn] & (NUM_HUFF_TBLS - 1)]
                .as_deref()
                .expect("derived in start_pass");
            let actbl = entropy.ac_derived_tbls[entropy.ac_cur_tbls[blkn] & (NUM_HUFF_TBLS - 1)]
                .as_deref()
                .expect("derived in start_pass");
            let ci = (MCU_membership[blkn] & 3).cast_unsigned() as usize;
            decode_block_msb(
                bytes,
                &mut pos,
                &mut bit_buf,
                &mut bits_left,
                &mut local_unread_marker,
                dctbl,
                actbl,
                entropy.dc_needed[blkn],
                entropy.ac_needed[blkn],
                ci,
                &mut state.last_dc_val,
                block,
            );
        }
    }

    if local_unread_marker != 0
        && ((local_unread_marker & !BAD_CODE_FLAG) != 0 || avail < BUFSIZE * blocks_in_mcu)
    {
        return false;
    }

    let (get_buffer, bits_left) = bitbuf_from_msb(bit_buf, bits_left);
    br_state.bytes_in_buffer -= pos;
    br_state.next_input_byte += pos;
    BITREAD_SAVE_STATE(
        cinfo,
        &mut entropy.bitstate,
        get_buffer,
        bits_left,
        &br_state,
    );
    entropy.saved = state;
    true
}

// upstream: src/jdhuff.c decode_mcu_fast
/// Decodes one MCU straight from a source buffer that holds enough bytes;
/// `false` when it meets a marker, so that the slow path redoes the MCU.
#[cfg(not(target_pointer_width = "64"))]
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "C's integer conversions"
)]
#[expect(clippy::too_many_lines, reason = "mirrors the C function")]
#[allow(clippy::needless_range_loop, reason = "C's loop over the blocks")]
#[expect(non_snake_case, reason = "C names")]
fn decode_mcu_fast(
    cinfo: j_decompress_ptr<'_, '_>,
    entropy: &mut huff_entropy_decoder,
    mut MCU_data: Option<&mut [&mut JBLOCK]>,
) -> bool {
    /* Outer loop handles each block in the MCU */

    /* Load up working state */
    let (mut get_buffer, mut bits_left, mut br_state) =
        BITREAD_LOAD_STATE(cinfo, &entropy.bitstate);
    let mut buffer = br_state.next_input_byte;
    let mut state = entropy.saved;

    {
        let jpeg_decompress_struct {
            src,
            unread_marker,
            blocks_in_MCU,
            MCU_membership,
            ..
        } = &mut *cinfo;
        let bytes = src.as_deref().expect("cinfo->src is NULL").buffer.bytes();

        let blocks_in_mcu = blocks_in_MCU.unsigned_abs() as usize;
        assert!(
            blocks_in_mcu <= D_MAX_BLOCKS_IN_MCU,
            "blocks_in_MCU exceeds D_MAX_BLOCKS_IN_MCU"
        );
        for blkn in 0..blocks_in_mcu {
            let mut block = mcu_block(&mut MCU_data, blkn);
            let dctbl = entropy.dc_derived_tbls[entropy.dc_cur_tbls[blkn] & (NUM_HUFF_TBLS - 1)]
                .as_deref()
                .expect("derived in start_pass");
            let actbl = entropy.ac_derived_tbls[entropy.ac_cur_tbls[blkn] & (NUM_HUFF_TBLS - 1)]
                .as_deref()
                .expect("derived in start_pass");
            let mut l: i32 = 0;

            let mut s = HUFF_DECODE_FAST(
                bytes,
                &mut buffer,
                &mut get_buffer,
                &mut bits_left,
                unread_marker,
                &mut l,
                dctbl,
            );
            if s != 0 {
                FILL_BIT_BUFFER_FAST(
                    bytes,
                    &mut buffer,
                    &mut get_buffer,
                    &mut bits_left,
                    unread_marker,
                );
                let r = GET_BITS(get_buffer, &mut bits_left, s);
                s = HUFF_EXTEND(r, s);
            }

            if entropy.dc_needed[blkn] {
                let ci = (MCU_membership[blkn] & 3) as usize;
                /* Refer to the comment in decode_mcu_slow() regarding the supression of
                 * a UBSan integer overflow error in this line of code.
                 */
                s = s.wrapping_add(state.last_dc_val[ci]);
                state.last_dc_val[ci] = s;
                if let Some(block) = block.as_deref_mut() {
                    block[0] = s as JCOEF;
                }
            }

            if entropy.ac_needed[blkn]
                && let Some(block) = block
            {
                let mut k: usize = 1;
                while k < DCTSIZE2 {
                    let mut s = HUFF_DECODE_FAST(
                        bytes,
                        &mut buffer,
                        &mut get_buffer,
                        &mut bits_left,
                        unread_marker,
                        &mut l,
                        actbl,
                    );
                    let r = ((s >> 4) & 15) as usize;
                    s &= 15;

                    if s != 0 {
                        k += r;
                        FILL_BIT_BUFFER_FAST(
                            bytes,
                            &mut buffer,
                            &mut get_buffer,
                            &mut bits_left,
                            unread_marker,
                        );
                        let bits = GET_BITS(get_buffer, &mut bits_left, s);
                        s = HUFF_EXTEND(bits, s);
                        block[(jpeg_natural_order[k] & 63) as usize] = s as JCOEF;
                    } else {
                        if r != 15 {
                            break;
                        }
                        k += 15;
                    }
                    k += 1;
                }
            } else {
                let mut k: usize = 1;
                while k < DCTSIZE2 {
                    let mut s = HUFF_DECODE_FAST(
                        bytes,
                        &mut buffer,
                        &mut get_buffer,
                        &mut bits_left,
                        unread_marker,
                        &mut l,
                        actbl,
                    );
                    let r = ((s >> 4) & 15) as usize;
                    s &= 15;

                    if s != 0 {
                        k += r;
                        FILL_BIT_BUFFER_FAST(
                            bytes,
                            &mut buffer,
                            &mut get_buffer,
                            &mut bits_left,
                            unread_marker,
                        );
                        DROP_BITS(&mut bits_left, s);
                    } else {
                        if r != 15 {
                            break;
                        }
                        k += 15;
                    }
                    k += 1;
                }
            }
        }
    }

    if cinfo.unread_marker != 0 {
        cinfo.unread_marker = 0;
        return false;
    }

    br_state.bytes_in_buffer -= buffer - br_state.next_input_byte;
    br_state.next_input_byte = buffer;
    BITREAD_SAVE_STATE(
        cinfo,
        &mut entropy.bitstate,
        get_buffer,
        bits_left,
        &br_state,
    );
    entropy.saved = state;
    true
}

// upstream: src/jdhuff.c BUFSIZE
const BUFSIZE: usize = DCTSIZE2 * 8;

// upstream: src/jdhuff.c decode_mcu
/// Decodes and returns one MCU's worth of Huffman-compressed coefficients.
/// The coefficients are reordered from zigzag order into natural array
/// order, but are not dequantized.
///
/// The i'th block of the MCU is stored into the block `MCU_data[i]`, which
/// the caller has zeroed. Returns `false` if the data source requested
/// suspension. In that case no changes have been made to permanent state
/// (exception: some output coefficients may already have been assigned,
/// which is harmless, since they are assigned again on the next call).
///
/// # Errors
///
/// What the bit reader or `read_restart_marker` reports.
#[expect(clippy::cast_sign_loss, reason = "C's (size_t) cast")]
#[expect(non_snake_case, reason = "C names")]
pub fn decode_mcu(
    cinfo: j_decompress_ptr<'_, '_>,
    mut MCU_data: Option<&mut [&mut JBLOCK]>,
) -> Result<bool, ErrorExit> {
    with_entropy(cinfo, |cinfo, entropy| {
        let mut usefast = true;

        /* Process restart marker if needed; may have to suspend */
        if cinfo.restart_interval != 0 {
            if entropy.restarts_to_go == 0 && !process_restart(cinfo, entropy)? {
                return Ok(false);
            }
            usefast = false;
        }

        if cinfo.src().bytes_in_buffer < BUFSIZE * cinfo.blocks_in_MCU as usize
            || cinfo.unread_marker != 0
        {
            usefast = false;
        }

        /* If we've run out of data, just leave the MCU set to zeroes.
         * This way, we return uniform gray for the remainder of the segment.
         */
        if !entropy.pub_.insufficient_data {
            let mut need_slow = !usefast;
            if usefast && !decode_mcu_fast(cinfo, entropy, MCU_data.as_deref_mut()) {
                // Fast path aborted on a marker, short tail, or tail bad code;
                // clear any partial writes before decode_mcu_slow retries.
                if let Some(blocks) = MCU_data.as_deref_mut() {
                    for b in blocks.iter_mut() {
                        **b = [0; DCTSIZE2];
                    }
                }
                need_slow = true;
            }
            if need_slow && !decode_mcu_slow(cinfo, entropy, MCU_data)? {
                return Ok(false);
            }
        }

        /* Account for restart interval (no-op if not using restarts) */
        if cinfo.restart_interval != 0 {
            entropy.restarts_to_go = entropy.restarts_to_go.wrapping_sub(1);
        }

        Ok(true)
    })
}

// upstream: src/jdhuff.c jinit_huff_decoder
/// Module initialization routine for Huffman entropy decoding.
///
/// # Errors
///
/// What `std_huff_tables` or the memory manager reports.
pub fn jinit_huff_decoder(cinfo: j_decompress_ptr<'_, '_>) -> Result<(), ErrorExit> {
    /* Motion JPEG frames typically do not include the Huffman tables if they
    are the default tables.  Thus, if the tables are not set by the time
    the Huffman decoder is initialized (usually within the body of
    jpeg_start_decompress()), we set them to default values. */
    std_huff_tables(cinfo)?;

    let entropy = huff_entropy_decoder {
        pub_: jpeg_entropy_decoder {
            start_pass: start_pass_huff_decoder,
            decode_mcu: Some(decode_mcu),
            insufficient_data: false,
        },
        bitstate: bitread_perm_state::default(),
        saved: savable_state::default(),
        restarts_to_go: 0,
        /* Mark tables unallocated */
        dc_derived_tbls: [const { None }; NUM_HUFF_TBLS],
        ac_derived_tbls: [const { None }; NUM_HUFF_TBLS],
        dc_cur_tbls: [0; D_MAX_BLOCKS_IN_MCU],
        ac_cur_tbls: [0; D_MAX_BLOCKS_IN_MCU],
        dc_needed: [false; D_MAX_BLOCKS_IN_MCU],
        ac_needed: [false; D_MAX_BLOCKS_IN_MCU],
    };
    cinfo.entropy = Some(alloc_small_box(
        cinfo,
        JPOOL_IMAGE,
        SIZEOF_huff_entropy_decoder,
        jpeg_entropy_decoder_impl::huff_entropy_decoder(entropy),
    )?);
    Ok(())
}
