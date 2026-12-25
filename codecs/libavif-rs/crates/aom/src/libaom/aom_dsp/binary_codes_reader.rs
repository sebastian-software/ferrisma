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
// C ABI, ownership, pointer validity, and bounds follow the original headers.

#[cfg(feature = "port-test-bridges")]
use crate::aom_dsp::bitreader::aom_read_;
use crate::aom_dsp::bitreader::{aom_read_bit_, aom_read_literal_};
use crate::aom_dsp::recenter::inv_recenter_finite_nonneg;
use crate::aom_ports::bitops::get_msb;
use crate::types::*;

unsafe extern "C-unwind" fn read_primitive_quniform_(r: *mut aom_reader, n: u16) -> u16 {
    if n as i32 <= 1 {
        return 0 as u16;
    }
    let l: i32 = get_msb(n as u32) as i32 + 1;
    let m: i32 = (1 << l) - n as i32;
    let v: i32 = aom_read_literal_(r, l - 1) as i32;
    return (if v < m {
        v
    } else {
        (v << 1) - m + aom_read_bit_(r)
    }) as u16;
}
unsafe extern "C-unwind" fn read_primitive_subexpfin_(r: *mut aom_reader, n: u16, k: u16) -> u16 {
    let mut i: i32 = 0;
    let mut mk: i32 = 0;
    loop {
        let b: i32 = if i != 0 { k as i32 + i - 1 } else { k as i32 };
        let a: i32 = 1 << b;
        if n as i32 <= mk + 3 * a {
            return (read_primitive_quniform_(r, (n as i32 - mk) as u16) as i32 + mk) as u16;
        }
        if aom_read_bit_(r) == 0 {
            return (aom_read_literal_(r, b) + mk) as u16;
        }
        i = i + 1;
        mk += a;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_read_primitive_refsubexpfin_"
)]
pub unsafe extern "C-unwind" fn aom_read_primitive_refsubexpfin_(
    r: *mut aom_reader,
    n: u16,
    k: u16,
    ref_0: u16,
) -> u16 {
    return inv_recenter_finite_nonneg(n, ref_0, read_primitive_subexpfin_(r, n, k));
}

#[cfg(feature = "port-test-bridges")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_port_aom_inline_aom_read_"
)]
pub unsafe extern "C-unwind" fn port_aom_inline_aom_read_(r: *mut aom_reader, prob: i32) -> i32 {
    aom_read_(r, prob)
}
