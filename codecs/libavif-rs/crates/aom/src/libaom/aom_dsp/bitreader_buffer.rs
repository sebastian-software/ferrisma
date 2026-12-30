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

// Ported from upstream/aom/aom_dsp/bitreader_buffer.c.

use crate::aom_dsp::recenter::inv_recenter_finite_nonneg;
use crate::aom_ports::bitops::get_msb;
use crate::platform::c_assert;
use crate::types::*;

/// Safe slice-backed view over an uncompressed bit-reader buffer.
struct BitReadBuf<'a, F: FnMut()> {
    buf: &'a [u8],
    bit_offset: &'a mut u32,
    on_error: F,
}

impl<F: FnMut()> BitReadBuf<'_, F> {
    #[inline]
    fn read_bit(&mut self) -> i32 {
        let off = *self.bit_offset;
        let p = (off >> 3) as usize;
        let q = 7 - (off & 0x7) as i32;
        if p < self.buf.len() {
            let bit = (self.buf[p] as i32 >> q) & 1;
            *self.bit_offset = off.wrapping_add(1);
            bit
        } else {
            (self.on_error)();
            0
        }
    }

    #[inline]
    fn read_literal(&mut self, bits: i32) -> i32 {
        c_assert!(
            bits <= 31,
            c"bits <= 31",
            c"upstream/aom/aom_dsp/bitreader_buffer.c",
            40,
            c"aom_rb_read_literal"
        );
        let mut value = 0;
        let mut bit = bits - 1;
        while bit >= 0 {
            value |= self.read_bit() << bit;
            bit -= 1;
        }
        value
    }

    #[inline]
    fn read_unsigned_literal(&mut self, bits: i32) -> u32 {
        c_assert!(
            bits <= 32,
            c"bits <= 32",
            c"upstream/aom/aom_dsp/bitreader_buffer.c",
            48,
            c"aom_rb_read_unsigned_literal"
        );
        let mut value = 0u32;
        let mut bit = bits - 1;
        while bit >= 0 {
            value |= (self.read_bit() as u32) << bit;
            bit -= 1;
        }
        value
    }

    #[inline]
    fn read_inv_signed_literal(&mut self, bits: i32) -> i32 {
        let nbits = (core::mem::size_of::<u32>() * 8)
            .wrapping_sub(bits as usize)
            .wrapping_sub(1) as u32;
        let value = (self.read_literal(bits + 1) as u32) << nbits;
        (value as i32) >> nbits
    }

    #[inline]
    fn read_uvlc(&mut self) -> u32 {
        let mut leading_zeros = 0;
        while leading_zeros < 32 && self.read_bit() == 0 {
            leading_zeros += 1;
        }
        if leading_zeros == 32 {
            return u32::MAX;
        }
        let base = (1u32 << leading_zeros).wrapping_sub(1);
        let value = self.read_literal(leading_zeros) as u32;
        base.wrapping_add(value)
    }

    #[inline]
    fn read_primitive_quniform(&mut self, n: u16) -> u16 {
        if n <= 1 {
            return 0;
        }
        let l = get_msb(n as u32) + 1;
        let m = (1 << l) - n as i32;
        let v = self.read_literal(l - 1);
        (if v < m {
            v
        } else {
            (v << 1) - m + self.read_bit()
        }) as u16
    }

    #[inline]
    fn read_primitive_subexpfin(&mut self, n: u16, k: u16) -> u16 {
        let mut i = 0;
        let mut mk = 0;
        loop {
            let b = if i != 0 { k as i32 + i - 1 } else { k as i32 };
            let a = 1 << b;
            if n as i32 <= mk + 3 * a {
                return (self.read_primitive_quniform((n as i32 - mk) as u16) as i32 + mk) as u16;
            }
            if self.read_bit() == 0 {
                return (self.read_literal(b) + mk) as u16;
            }
            i += 1;
            mk += a;
        }
    }

    #[inline]
    fn read_primitive_refsubexpfin(&mut self, n: u16, k: u16, ref_0: u16) -> u16 {
        inv_recenter_finite_nonneg(n, ref_0, self.read_primitive_subexpfin(n, k))
    }

    #[inline]
    fn read_signed_primitive_refsubexpfin(&mut self, n: u16, k: u16, ref_0: i16) -> i16 {
        let shifted_ref = (ref_0 as i32 + (n as i32 - 1)) as i16;
        let scaled_n = (((n as i32) << 1) - 1) as u16;
        (self.read_primitive_refsubexpfin(scaled_n, k, shifted_ref as u16) as i32 - n as i32 + 1)
            as i16
    }
}

// SAFETY: caller guarantees `rb` is valid, `bit_buffer..bit_buffer_end` (when
// `bit_buffer < bit_buffer_end`) is readable for the call, and `error_handler`
// (when `Some`) may be called with `error_handler_data` without aliasing `rb`.
#[inline]
unsafe fn raw_read_buf<'a>(rb: *mut aom_read_bit_buffer) -> BitReadBuf<'a, impl FnMut()> {
    let rb = &mut *rb;
    let buf = if rb.bit_buffer < rb.bit_buffer_end {
        let len = rb.bit_buffer_end.offset_from(rb.bit_buffer) as usize;
        core::slice::from_raw_parts(rb.bit_buffer, len)
    } else {
        &[]
    };
    let handler = rb.error_handler;
    let data = rb.error_handler_data;
    BitReadBuf {
        buf,
        bit_offset: &mut rb.bit_offset,
        on_error: move || {
            if let Some(f) = handler {
                f(data);
            }
        },
    }
}

#[inline]
pub fn aom_rb_bytes_read(rb: &aom_read_bit_buffer) -> usize {
    (rb.bit_offset.wrapping_add(7) >> 3) as usize
}

// SAFETY: caller guarantees `rb` points to a valid `aom_read_bit_buffer` with
// readable `bit_buffer..bit_buffer_end` and a sound optional `error_handler`.
pub unsafe extern "C-unwind" fn aom_rb_read_bit(rb: *mut aom_read_bit_buffer) -> i32 {
    raw_read_buf(rb).read_bit()
}

// SAFETY: caller guarantees `rb` points to a valid `aom_read_bit_buffer` with
// readable `bit_buffer..bit_buffer_end` and a sound optional `error_handler`.
pub unsafe extern "C-unwind" fn aom_rb_read_literal(
    rb: *mut aom_read_bit_buffer,
    bits: i32,
) -> i32 {
    raw_read_buf(rb).read_literal(bits)
}

// SAFETY: caller guarantees `rb` points to a valid `aom_read_bit_buffer` with
// readable `bit_buffer..bit_buffer_end` and a sound optional `error_handler`.
pub unsafe extern "C-unwind" fn aom_rb_read_unsigned_literal(
    rb: *mut aom_read_bit_buffer,
    bits: i32,
) -> u32 {
    raw_read_buf(rb).read_unsigned_literal(bits)
}

// SAFETY: caller guarantees `rb` points to a valid `aom_read_bit_buffer` with
// readable `bit_buffer..bit_buffer_end` and a sound optional `error_handler`.
pub unsafe extern "C-unwind" fn aom_rb_read_inv_signed_literal(
    rb: *mut aom_read_bit_buffer,
    bits: i32,
) -> i32 {
    raw_read_buf(rb).read_inv_signed_literal(bits)
}

// SAFETY: caller guarantees `rb` points to a valid `aom_read_bit_buffer` with
// readable `bit_buffer..bit_buffer_end` and a sound optional `error_handler`.
pub unsafe extern "C-unwind" fn aom_rb_read_uvlc(rb: *mut aom_read_bit_buffer) -> u32 {
    raw_read_buf(rb).read_uvlc()
}

// SAFETY: caller guarantees `rb` points to a valid `aom_read_bit_buffer` with
// readable `bit_buffer..bit_buffer_end` and a sound optional `error_handler`.
pub unsafe extern "C-unwind" fn aom_rb_read_signed_primitive_refsubexpfin(
    rb: *mut aom_read_bit_buffer,
    n: u16,
    k: u16,
    ref_0: i16,
) -> i16 {
    raw_read_buf(rb).read_signed_primitive_refsubexpfin(n, k, ref_0)
}
