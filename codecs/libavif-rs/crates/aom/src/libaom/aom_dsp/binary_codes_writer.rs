/*
 * Copyright (c) 2017, Alliance for Open Media. All rights reserved.
 *
 * This source code is subject to the terms of the BSD 2 Clause License and
 * the Alliance for Open Media Patent License 1.0. If the BSD 2 Clause License
 * was not distributed with this source code in the LICENSE file, you can
 * obtain it at www.aomedia.org/license/software. If the Alliance for Open
 * Media Patent License 1.0 was not distributed with this source code in the
 * PATENTS file, you can obtain it at www.aomedia.org/license/patent.
 */

// Ported from upstream/aom/aom_dsp/binary_codes_writer.c.

#![forbid(unsafe_code)]

use crate::aom_dsp::bitwriter::{write_bit, write_literal};
use crate::aom_dsp::recenter::recenter_finite_nonneg;
use crate::aom_ports::bitops::get_msb;
use crate::types::aom_writer;

#[inline]
fn write_primitive_quniform(w: &mut aom_writer, n: u16, v: u16) {
    if n <= 1 {
        return;
    }
    let l = get_msb(n as u32) + 1;
    let m = (1 << l) - n as i32;
    if (v as i32) < m {
        write_literal(w, v as i32, l - 1);
    } else {
        write_literal(w, m + ((v as i32 - m) >> 1), l - 1);
        write_bit(w, (v as i32 - m) & 1);
    }
}

#[inline]
fn count_primitive_quniform(n: u16, v: u16) -> i32 {
    if n <= 1 {
        return 0;
    }
    let l = get_msb(n as u32) + 1;
    let m = (1 << l) - n as i32;
    if (v as i32) < m {
        l - 1
    } else {
        l
    }
}

#[inline]
fn write_primitive_subexpfin(w: &mut aom_writer, n: u16, k: u16, v: u16) {
    let mut i = 0;
    let mut mk = 0;
    loop {
        let b = if i != 0 { k as i32 + i - 1 } else { k as i32 };
        let a = 1 << b;
        if n as i32 <= mk + 3 * a {
            write_primitive_quniform(w, (n as i32 - mk) as u16, (v as i32 - mk) as u16);
            break;
        }
        let t = i32::from(v as i32 >= mk + a);
        write_bit(w, t);
        if t != 0 {
            i += 1;
            mk += a;
        } else {
            write_literal(w, v as i32 - mk, b);
            break;
        }
    }
}

#[inline]
fn count_primitive_subexpfin(n: u16, k: u16, v: u16) -> i32 {
    let mut count = 0;
    let mut i = 0;
    let mut mk = 0;
    loop {
        let b = if i != 0 { k as i32 + i - 1 } else { k as i32 };
        let a = 1 << b;
        if n as i32 <= mk + 3 * a {
            count += count_primitive_quniform((n as i32 - mk) as u16, (v as i32 - mk) as u16);
            break;
        }
        let t = i32::from(v as i32 >= mk + a);
        count += 1;
        if t != 0 {
            i += 1;
            mk += a;
        } else {
            count += b;
            break;
        }
    }
    count
}

pub fn aom_write_primitive_refsubexpfin(w: &mut aom_writer, n: u16, k: u16, ref_0: u16, v: u16) {
    write_primitive_subexpfin(w, n, k, recenter_finite_nonneg(n, ref_0, v));
}

pub fn aom_count_primitive_refsubexpfin(n: u16, k: u16, ref_0: u16, v: u16) -> i32 {
    count_primitive_subexpfin(n, k, recenter_finite_nonneg(n, ref_0, v))
}

pub fn aom_count_signed_primitive_refsubexpfin(n: u16, k: u16, ref_0: i16, v: i16) -> i32 {
    let shifted_ref = (ref_0 as i32 + (n as i32 - 1)) as i16;
    let shifted_v = (v as i32 + (n as i32 - 1)) as i16;
    let scaled_n = (((n as i32) << 1) - 1) as u16;
    aom_count_primitive_refsubexpfin(scaled_n, k, shifted_ref as u16, shifted_v as u16)
}
