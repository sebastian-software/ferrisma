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

// Ported from upstream/aom/aom_dsp/bitwriter.c.

use crate::aom_dsp::entenc::{
    od_ec_enc_clear, od_ec_enc_done, od_ec_enc_init, od_ec_enc_tell, od_ec_encode_bool_q15,
    od_ec_encode_cdf_q15,
};
use crate::aom_dsp::prob::update_cdf_slice;
use crate::types::*;

pub fn aom_start_encode(w: &mut aom_writer, source: *mut u8, size: usize) {
    w.buffer = source;
    w.size = size;
    w.pos = 0;
    od_ec_enc_init(&mut w.ec, 62025);
}

// SAFETY: caller guarantees `w` is valid and, when `(*w).size > 0`,
// `(*w).buffer` points to at least `(*w).size` writable (possibly
// uninitialized) bytes that do not overlap `(*w).ec`'s internal buffer.
pub unsafe extern "C-unwind" fn aom_stop_encode(w: *mut aom_writer) -> i32 {
    let w = &mut *w;
    let Some(data) = od_ec_enc_done(&mut w.ec) else {
        od_ec_enc_clear(&mut w.ec);
        return -1;
    };
    let bytes = data.len();
    if bytes > w.size {
        od_ec_enc_clear(&mut w.ec);
        return -1;
    }
    if bytes > 0 {
        core::ptr::copy_nonoverlapping(data.as_ptr(), w.buffer, bytes);
    }
    let nb_bits = od_ec_enc_tell(&w.ec);
    w.pos = bytes as u32;
    od_ec_enc_clear(&mut w.ec);
    nb_bits
}

#[inline]
pub fn aom_tell_size(w: &aom_writer) -> i32 {
    od_ec_enc_tell(&w.ec)
}

#[inline]
pub(crate) fn write_bool(w: &mut aom_writer, bit: i32, probability: i32) {
    let p = (0x7fffff - (probability << 15) + probability) >> 8;
    od_ec_encode_bool_q15(&mut w.ec, bit, p as u32);
}

#[inline]
pub(crate) fn write_bit(w: &mut aom_writer, bit: i32) {
    write_bool(w, bit, 128);
}

#[inline]
pub(crate) fn write_cdf(w: &mut aom_writer, symb: i32, cdf: &[aom_cdf_prob]) {
    od_ec_encode_cdf_q15(&mut w.ec, symb, cdf);
}

#[inline]
pub(crate) fn write_literal(w: &mut aom_writer, data: i32, bits: i32) {
    let mut bit = bits - 1;
    while bit >= 0 {
        write_bit(w, 1 & (data >> bit));
        bit -= 1;
    }
}

// SAFETY: caller guarantees `w` points to a valid `aom_writer`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn aom_write_bit(w: *mut aom_writer, bit: i32) {
    write_bit(&mut *w, bit);
}

// SAFETY: caller guarantees `w` points to a valid `aom_writer` and `cdf` points
// to at least `nsymbs` readable `aom_cdf_prob` entries.
#[inline]
pub(crate) unsafe extern "C-unwind" fn aom_write_cdf(
    w: *mut aom_writer,
    symb: i32,
    cdf: *const aom_cdf_prob,
    nsymbs: i32,
) {
    let cdf_slice = core::slice::from_raw_parts(cdf, nsymbs as usize);
    write_cdf(&mut *w, symb, cdf_slice);
}

// SAFETY: caller guarantees `w` points to a valid `aom_writer`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn aom_write_literal(w: *mut aom_writer, data: i32, bits: i32) {
    write_literal(&mut *w, data, bits);
}

// SAFETY: caller guarantees `w` points to a valid `aom_writer` and `cdf` points
// to `nsymbs` readable entries (plus a writable count entry at index `nsymbs`
// when `(*w).allow_update_cdf != 0`).
#[inline]
pub(crate) unsafe extern "C-unwind" fn aom_write_symbol(
    w: *mut aom_writer,
    symb: i32,
    cdf: *mut aom_cdf_prob,
    nsymbs: i32,
) {
    let w = &mut *w;
    let n = nsymbs as usize;
    let cdf_read = core::slice::from_raw_parts(cdf, n);
    write_cdf(w, symb, cdf_read);
    if w.allow_update_cdf != 0 {
        let cdf_mut = core::slice::from_raw_parts_mut(cdf, n + 1);
        update_cdf_slice(cdf_mut, symb as i8, n);
    }
}
