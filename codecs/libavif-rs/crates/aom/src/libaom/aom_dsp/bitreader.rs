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

// Ported from upstream/aom/aom_dsp/bitreader.c.

#[cfg(feature = "decode")]
use crate::aom_dsp::entdec::od_ec_decode_cdf_q15;
use crate::aom_dsp::entdec::{
    od_ec_dec_init, od_ec_dec_tell, od_ec_dec_tell_frac, od_ec_decode_bool_q15,
};
#[cfg(feature = "decode")]
use crate::aom_dsp::prob::update_cdf_slice;
#[cfg(feature = "decode")]
use crate::platform::c_assert;
use crate::types::*;

// SAFETY: caller guarantees `r` is valid for writes (it may point to
// uninitialized `aom_reader` storage) and, when `size != 0`, `buffer` points
// to at least `size` readable bytes that remain valid for the reader's
// lifetime.
pub unsafe extern "C-unwind" fn aom_reader_init(
    r: *mut aom_reader,
    buffer: *const u8,
    size: usize,
) -> i32 {
    if size != 0 && buffer.is_null() {
        return 1;
    }
    let ec_len = (size as u32) as usize;
    let slice = if ec_len == 0 {
        &[]
    } else {
        core::slice::from_raw_parts(buffer, ec_len)
    };
    let mut core = OdEcDecCore::default();
    od_ec_dec_init(&mut core, slice);
    r.write(aom_reader {
        buffer,
        buffer_end: buffer.offset(size as isize),
        buffer_len: size,
        ec: od_ec_dec {
            buf: buffer,
            len: ec_len,
            core,
        },
        allow_update_cdf: 0,
    });
    0
}

#[inline]
pub fn aom_reader_find_begin(r: &aom_reader) -> *const u8 {
    r.buffer
}

#[inline]
pub fn aom_reader_find_end(r: &aom_reader) -> *const u8 {
    r.buffer_end
}

#[inline]
pub fn aom_reader_tell(r: &aom_reader) -> u32 {
    od_ec_dec_tell(&r.ec.core) as u32
}

#[inline]
pub fn aom_reader_tell_frac(r: &aom_reader) -> u32 {
    od_ec_dec_tell_frac(&r.ec.core)
}

#[inline]
pub fn aom_reader_has_overflowed(r: &aom_reader) -> i32 {
    let tell_bits = aom_reader_tell(r);
    let tell_bytes = tell_bits.wrapping_add(7) >> 3;
    i32::from((tell_bytes as usize) > r.buffer_len)
}

#[inline]
pub(crate) fn read_bool(ec: &mut OdEcDecCore, buf: &[u8], prob: i32) -> i32 {
    let p = (0x7fffff - (prob << 15) + prob) >> 8;
    od_ec_decode_bool_q15(ec, buf, p as u32)
}

#[inline]
pub(crate) fn read_bit(ec: &mut OdEcDecCore, buf: &[u8]) -> i32 {
    read_bool(ec, buf, 128)
}

#[inline]
pub(crate) fn read_literal(ec: &mut OdEcDecCore, buf: &[u8], bits: i32) -> i32 {
    let mut literal = 0;
    let mut bit = bits - 1;
    while bit >= 0 {
        literal |= read_bit(ec, buf) << bit;
        bit -= 1;
    }
    literal
}

#[cfg(feature = "decode")]
#[inline]
pub(crate) fn read_cdf(ec: &mut OdEcDecCore, buf: &[u8], cdf: &[aom_cdf_prob]) -> i32 {
    od_ec_decode_cdf_q15(ec, buf, cdf)
}

// SAFETY: caller guarantees `r` points to an initialized `aom_reader` whose
// underlying buffer (`ec.buf[..ec.len]`) remains valid and readable for `'a`.
#[cfg(feature = "decode")]
#[inline]
pub(crate) unsafe fn reader_parts<'a>(r: *mut aom_reader) -> (&'a mut OdEcDecCore, &'a [u8]) {
    let r = &mut *r;
    let buf = if r.ec.len == 0 {
        &[]
    } else {
        core::slice::from_raw_parts(r.ec.buf, r.ec.len)
    };
    (&mut r.ec.core, buf)
}

// SAFETY: caller guarantees `r` points to an initialized `aom_reader` with a
// live backing buffer.
#[cfg(feature = "decode")]
#[inline]
pub(crate) unsafe extern "C-unwind" fn aom_read_bit_(r: *mut aom_reader) -> i32 {
    let (ec, buf) = reader_parts(r);
    read_bit(ec, buf)
}

// SAFETY: caller guarantees `r` points to an initialized `aom_reader` with a
// live backing buffer and `cdf` points to at least `nsymbs` readable entries.
#[cfg(feature = "decode")]
#[inline]
pub(crate) unsafe extern "C-unwind" fn aom_read_cdf_(
    r: *mut aom_reader,
    cdf: *const aom_cdf_prob,
    nsymbs: i32,
) -> i32 {
    c_assert!(
        !cdf.is_null(),
        c"cdf != NULL",
        c"upstream/aom/aom_dsp/bitreader.h",
        171,
        c"aom_read_cdf_"
    );
    let (ec, buf) = reader_parts(r);
    let cdf_slice = core::slice::from_raw_parts(cdf, nsymbs as usize);
    read_cdf(ec, buf, cdf_slice)
}

// SAFETY: caller guarantees `r` points to an initialized `aom_reader` with a
// live backing buffer.
#[cfg(feature = "decode")]
#[inline]
pub(crate) unsafe extern "C-unwind" fn aom_read_literal_(r: *mut aom_reader, bits: i32) -> i32 {
    let (ec, buf) = reader_parts(r);
    read_literal(ec, buf, bits)
}

// SAFETY: caller guarantees `r` points to an initialized `aom_reader` with a
// live backing buffer, and `cdf` points to `nsymbs` readable entries (plus a
// writable count entry at index `nsymbs` when `(*r).allow_update_cdf != 0`).
#[cfg(feature = "decode")]
#[inline]
pub(crate) unsafe extern "C-unwind" fn aom_read_symbol_(
    r: *mut aom_reader,
    cdf: *mut aom_cdf_prob,
    nsymbs: i32,
) -> i32 {
    let ret = aom_read_cdf_(r, cdf, nsymbs);
    if (*r).allow_update_cdf != 0 {
        let n = nsymbs as usize;
        let cdf_slice = core::slice::from_raw_parts_mut(cdf, n + 1);
        update_cdf_slice(cdf_slice, ret as i8, n);
    }
    ret
}
