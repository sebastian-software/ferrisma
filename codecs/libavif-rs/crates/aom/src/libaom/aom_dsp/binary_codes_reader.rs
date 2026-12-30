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

// Ported from upstream/aom/aom_dsp/binary_codes_reader.c.

#![forbid(unsafe_code)]

use crate::aom_dsp::bitreader::{read_bit, read_literal};
use crate::aom_dsp::recenter::inv_recenter_finite_nonneg;
use crate::aom_ports::bitops::get_msb;
use crate::types::OdEcDecCore;

#[inline]
fn read_primitive_quniform(ec: &mut OdEcDecCore, buf: &[u8], n: u16) -> u16 {
    if n <= 1 {
        return 0;
    }
    let l = get_msb(n as u32) + 1;
    let m = (1 << l) - n as i32;
    let v = read_literal(ec, buf, l - 1);
    (if v < m {
        v
    } else {
        (v << 1) - m + read_bit(ec, buf)
    }) as u16
}

#[inline]
fn read_primitive_subexpfin(ec: &mut OdEcDecCore, buf: &[u8], n: u16, k: u16) -> u16 {
    let mut i = 0;
    let mut mk = 0;
    loop {
        let b = if i != 0 { k as i32 + i - 1 } else { k as i32 };
        let a = 1 << b;
        if n as i32 <= mk + 3 * a {
            return (read_primitive_quniform(ec, buf, (n as i32 - mk) as u16) as i32 + mk) as u16;
        }
        if read_bit(ec, buf) == 0 {
            return (read_literal(ec, buf, b) + mk) as u16;
        }
        i += 1;
        mk += a;
    }
}

pub fn aom_read_primitive_refsubexpfin_(
    ec: &mut OdEcDecCore,
    buf: &[u8],
    n: u16,
    k: u16,
    ref_0: u16,
) -> u16 {
    inv_recenter_finite_nonneg(n, ref_0, read_primitive_subexpfin(ec, buf, n, k))
}
