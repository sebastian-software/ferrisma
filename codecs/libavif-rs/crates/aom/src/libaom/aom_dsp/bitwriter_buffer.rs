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

// Ported from upstream/aom/aom_dsp/bitwriter_buffer.c.

use crate::aom_dsp::recenter::recenter_finite_nonneg;
use crate::aom_ports::bitops::get_msb;
use crate::platform::c_assert;
use crate::types::*;

#[inline]
pub fn aom_wb_is_byte_aligned(wb: &aom_write_bit_buffer) -> i32 {
    i32::from(wb.bit_offset.wrapping_rem(8) == 0)
}

#[inline]
pub fn aom_wb_bytes_written(wb: &aom_write_bit_buffer) -> u32 {
    wb.bit_offset
        .wrapping_div(8)
        .wrapping_add(u32::from(wb.bit_offset.wrapping_rem(8) > 0))
}

#[inline]
fn set_bit_in_byte(prev: u8, q: i32, bit: i32) -> u8 {
    (((prev as i32) & !(1 << q)) | (bit << q)) as u8
}

#[inline]
fn write_literal_with(data: i32, bits: i32, write_bit: &mut impl FnMut(i32)) {
    c_assert!(
        bits <= 31,
        c"bits <= 31",
        c"upstream/aom/aom_dsp/bitwriter_buffer.c",
        55,
        c"aom_wb_write_literal"
    );
    let mut bit = bits - 1;
    while bit >= 0 {
        write_bit((data >> bit) & 1);
        bit -= 1;
    }
}

#[inline]
fn write_unsigned_literal_with(data: u32, bits: i32, write_bit: &mut impl FnMut(i32)) {
    c_assert!(
        bits <= 32,
        c"bits <= 32",
        c"upstream/aom/aom_dsp/bitwriter_buffer.c",
        62,
        c"aom_wb_write_unsigned_literal"
    );
    let mut bit = bits - 1;
    while bit >= 0 {
        write_bit(((data >> bit) & 1) as i32);
        bit -= 1;
    }
}

#[inline]
fn overwrite_literal_with(data: i32, bits: i32, overwrite_bit: &mut impl FnMut(i32)) {
    let mut bit = bits - 1;
    while bit >= 0 {
        overwrite_bit((data >> bit) & 1);
        bit -= 1;
    }
}

#[inline]
fn write_uvlc_with(mut v: u32, write_bit: &mut impl FnMut(i32)) {
    c_assert!(
        v != u32::MAX,
        c"v != UINT32_MAX",
        c"upstream/aom/aom_dsp/bitwriter_buffer.c",
        79,
        c"aom_wb_write_uvlc"
    );
    v = v.wrapping_add(1);
    let leading_zeroes = get_msb(v);
    write_literal_with(0, leading_zeroes, write_bit);
    write_unsigned_literal_with(v, leading_zeroes + 1, write_bit);
}

#[inline]
fn write_primitive_quniform_with(n: u16, v: u16, write_bit: &mut impl FnMut(i32)) {
    if n <= 1 {
        return;
    }
    let l = get_msb(n as u32) + 1;
    let m = (1 << l) - n as i32;
    if (v as i32) < m {
        write_literal_with(v as i32, l - 1, write_bit);
    } else {
        write_literal_with(m + ((v as i32 - m) >> 1), l - 1, write_bit);
        write_bit((v as i32 - m) & 1);
    }
}

#[inline]
fn write_primitive_subexpfin_with(n: u16, k: u16, v: u16, write_bit: &mut impl FnMut(i32)) {
    let mut i = 0;
    let mut mk = 0;
    loop {
        let b = if i != 0 { k as i32 + i - 1 } else { k as i32 };
        let a = 1 << b;
        if n as i32 <= mk + 3 * a {
            write_primitive_quniform_with(
                (n as i32 - mk) as u16,
                (v as i32 - mk) as u16,
                write_bit,
            );
            break;
        }
        let t = i32::from(v as i32 >= mk + a);
        write_bit(t);
        if t != 0 {
            i += 1;
            mk += a;
        } else {
            write_literal_with(v as i32 - mk, b, write_bit);
            break;
        }
    }
}

#[inline]
fn write_primitive_refsubexpfin_with(
    n: u16,
    k: u16,
    ref_0: u16,
    v: u16,
    write_bit: &mut impl FnMut(i32),
) {
    write_primitive_subexpfin_with(n, k, recenter_finite_nonneg(n, ref_0, v), write_bit);
}

#[inline]
fn write_signed_primitive_refsubexpfin_with(
    n: u16,
    k: u16,
    ref_0: i16,
    v: i16,
    write_bit: &mut impl FnMut(i32),
) {
    let shifted_ref = (ref_0 as i32 + (n as i32 - 1)) as i16;
    let shifted_v = (v as i32 + (n as i32 - 1)) as i16;
    let scaled_n = (((n as i32) << 1) - 1) as u16;
    write_primitive_refsubexpfin_with(scaled_n, k, shifted_ref as u16, shifted_v as u16, write_bit);
}

// SAFETY: caller guarantees `wb` is valid and `(*wb).bit_buffer` has writable
// space at byte offset `(*wb).bit_offset / 8`. When `overwrite` is true or
// `(*wb).bit_offset % 8 != 0`, that byte must already be initialized; when
// `!overwrite && (*wb).bit_offset % 8 == 0`, the byte may be uninitialized.
#[inline]
unsafe fn write_bit_raw(wb: *mut aom_write_bit_buffer, bit: i32, overwrite: bool) {
    let wb = &mut *wb;
    let off = wb.bit_offset as i32;
    let p = off / 8;
    let q = 7 - off % 8;
    let byte_ptr = wb.bit_buffer.offset(p as isize);
    if !overwrite && q == 7 {
        byte_ptr.write((bit << q) as u8);
    } else {
        let prev = byte_ptr.read();
        byte_ptr.write(set_bit_in_byte(prev, q, bit));
    }
    wb.bit_offset = (off + 1) as u32;
}

// SAFETY: caller guarantees `wb` is valid and its backing buffer has room for
// the bit being written.
pub unsafe extern "C-unwind" fn aom_wb_write_bit(wb: *mut aom_write_bit_buffer, bit: i32) {
    write_bit_raw(wb, bit, false);
}

// SAFETY: caller guarantees `wb` is valid and its backing buffer has room for
// `bits` written bits.
pub unsafe extern "C-unwind" fn aom_wb_write_literal(
    wb: *mut aom_write_bit_buffer,
    data: i32,
    bits: i32,
) {
    write_literal_with(data, bits, &mut |b| write_bit_raw(wb, b, false));
}

// SAFETY: caller guarantees `wb` is valid and its backing buffer has room for
// `bits` written bits.
pub unsafe extern "C-unwind" fn aom_wb_write_unsigned_literal(
    wb: *mut aom_write_bit_buffer,
    data: u32,
    bits: i32,
) {
    write_unsigned_literal_with(data, bits, &mut |b| write_bit_raw(wb, b, false));
}

// SAFETY: caller guarantees `wb` is valid and its backing buffer covers the
// `bits` bit positions being overwritten.
pub unsafe extern "C-unwind" fn aom_wb_overwrite_literal(
    wb: *mut aom_write_bit_buffer,
    data: i32,
    bits: i32,
) {
    overwrite_literal_with(data, bits, &mut |b| write_bit_raw(wb, b, true));
}

// SAFETY: caller guarantees `wb` is valid and its backing buffer has room for
// `bits + 1` written bits.
pub unsafe extern "C-unwind" fn aom_wb_write_inv_signed_literal(
    wb: *mut aom_write_bit_buffer,
    data: i32,
    bits: i32,
) {
    write_literal_with(data, bits + 1, &mut |b| write_bit_raw(wb, b, false));
}

// SAFETY: caller guarantees `wb` is valid and its backing buffer has room for
// the UVLC codeword.
pub unsafe extern "C-unwind" fn aom_wb_write_uvlc(wb: *mut aom_write_bit_buffer, v: u32) {
    write_uvlc_with(v, &mut |b| write_bit_raw(wb, b, false));
}

// SAFETY: caller guarantees `wb` is valid and its backing buffer has room for
// the encoded primitive.
pub unsafe extern "C-unwind" fn aom_wb_write_signed_primitive_refsubexpfin(
    wb: *mut aom_write_bit_buffer,
    n: u16,
    k: u16,
    ref_0: i16,
    v: i16,
) {
    write_signed_primitive_refsubexpfin_with(n, k, ref_0, v, &mut |b| write_bit_raw(wb, b, false));
}
