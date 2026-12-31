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
use crate::types::*;

#[inline]
fn build_reader(buffer: *const u8, buffer_end: *const u8, size: usize, slice: &[u8]) -> aom_reader {
    let mut core = OdEcDecCore::default();
    od_ec_dec_init(&mut core, slice);
    aom_reader {
        buffer,
        buffer_end,
        buffer_len: size,
        ec: od_ec_dec {
            buf: buffer,
            len: slice.len(),
            core,
        },
        allow_update_cdf: 0,
    }
}

use core::slice::from_raw_parts as sl;

// SAFETY: caller guarantees `r` is valid for writes (it may point to
// uninitialized `aom_reader` storage) and, when `size != 0`, `buffer` points
// to at least `size` readable bytes that remain valid for the reader's
// lifetime.
pub unsafe extern "C-unwind" fn aom_reader_init(
    r: *mut aom_reader,
    b: *const u8,
    sz: usize,
) -> i32 {
    if sz != 0 && b.is_null() {
        return 1;
    }
    let n = (sz as u32) as usize;
    let s = (n > 0).then(|| sl(b, n)).unwrap_or(&[]);
    let end = if sz == 0 { b } else { b.add(sz) };
    r.write(build_reader(b, end, sz, s));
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
    (
        &mut r.ec.core,
        (r.ec.len > 0)
            .then(|| sl(r.ec.buf, r.ec.len))
            .unwrap_or(&[]),
    )
}

#[cfg(test)]
mod tests {
    use core::mem::MaybeUninit;

    use super::*;

    #[test]
    fn reader_init_handles_empty_null_and_non_empty_buffers() {
        let mut slot = MaybeUninit::<aom_reader>::uninit();
        // SAFETY: tests valid initialization and error handling on local storage.
        unsafe {
            assert_eq!(aom_reader_init(slot.as_mut_ptr(), core::ptr::null(), 4), 1);
            assert_eq!(aom_reader_init(slot.as_mut_ptr(), core::ptr::null(), 0), 0);
            let empty = slot.assume_init_read();
            assert!(aom_reader_find_begin(&empty).is_null());
            assert!(aom_reader_find_end(&empty).is_null());

            let buf = [0xAAu8, 0x55, 0x12, 0x34];
            assert_eq!(
                aom_reader_init(slot.as_mut_ptr(), buf.as_ptr(), buf.len()),
                0
            );
            let r = slot.assume_init_mut();
            assert_eq!(aom_reader_find_begin(r), buf.as_ptr());
            assert_eq!(aom_reader_find_end(r), buf.as_ptr().add(buf.len()));
            assert_eq!(aom_reader_has_overflowed(r), 0);
        }
    }

    #[cfg(feature = "decode")]
    #[test]
    fn reader_parts_and_safe_decoders_work_under_miri() {
        let buf = [0x5Au8, 0xC3, 0x0F, 0xF0];
        let mut slot = MaybeUninit::<aom_reader>::uninit();
        // SAFETY: exercises `reader_parts` with `read_cdf`, `read_bit`, and `read_literal`.
        unsafe {
            assert_eq!(
                aom_reader_init(slot.as_mut_ptr(), buf.as_ptr(), buf.len()),
                0
            );
            let r = slot.assume_init_mut();
            let (ec, data) = reader_parts(r);
            let cdf: [aom_cdf_prob; 2] = [16384, 0];
            let sym = read_cdf(ec, data, &cdf);
            assert!((0..2).contains(&sym));
            let bit = read_bit(ec, data);
            assert!((0..=1).contains(&bit));
            let lit = read_literal(ec, data, 3);
            assert!((0..8).contains(&lit));
        }
    }
}
