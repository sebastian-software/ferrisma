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
// C ABI, ownership, pointer validity, and bounds follow the original headers.

#[cfg(feature = "port-test-bridges")]
use crate::aom_dsp::bitwriter::aom_write;
use crate::aom_dsp::bitwriter::{aom_write_bit, aom_write_literal};
use crate::aom_dsp::recenter::recenter_finite_nonneg;
use crate::aom_ports::bitops::get_msb;
use crate::types::*;

unsafe extern "C-unwind" fn write_primitive_quniform(w: *mut aom_writer, n: u16, v: u16) {
    if n as i32 <= 1 {
        return;
    }
    let l: i32 = get_msb(n as u32) as i32 + 1;
    let m: i32 = (1 << l) - n as i32;
    if (v as i32) < m {
        aom_write_literal(w, v as i32, l - 1);
    } else {
        aom_write_literal(w, m + (v as i32 - m >> 1), l - 1);
        aom_write_bit(w, v as i32 - m & 1);
    };
}
unsafe extern "C-unwind" fn count_primitive_quniform(n: u16, v: u16) -> i32 {
    if n as i32 <= 1 {
        return 0;
    }
    let l: i32 = get_msb(n as u32) as i32 + 1;
    let m: i32 = (1 << l) - n as i32;
    return if (v as i32) < m { l - 1 } else { l };
}
unsafe extern "C-unwind" fn write_primitive_subexpfin(w: *mut aom_writer, n: u16, k: u16, v: u16) {
    let mut i: i32 = 0;
    let mut mk: i32 = 0;
    loop {
        let b: i32 = if i != 0 { k as i32 + i - 1 } else { k as i32 };
        let a: i32 = 1 << b;
        if n as i32 <= mk + 3 * a {
            write_primitive_quniform(w, (n as i32 - mk) as u16, (v as i32 - mk) as u16);
            break;
        } else {
            let t: i32 = (v as i32 >= mk + a) as i32;
            aom_write_bit(w, t);
            if t != 0 {
                i = i + 1;
                mk += a;
            } else {
                aom_write_literal(w, v as i32 - mk, b);
                break;
            }
        }
    }
}
unsafe extern "C-unwind" fn count_primitive_subexpfin(n: u16, k: u16, v: u16) -> i32 {
    let mut count: i32 = 0;
    let mut i: i32 = 0;
    let mut mk: i32 = 0;
    loop {
        let b: i32 = if i != 0 { k as i32 + i - 1 } else { k as i32 };
        let a: i32 = 1 << b;
        if n as i32 <= mk + 3 * a {
            count += count_primitive_quniform((n as i32 - mk) as u16, (v as i32 - mk) as u16);
            break;
        } else {
            let t: i32 = (v as i32 >= mk + a) as i32;
            count += 1;
            if t != 0 {
                i = i + 1;
                mk += a;
            } else {
                count += b;
                break;
            }
        }
    }
    return count;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_write_primitive_refsubexpfin"
)]
pub unsafe extern "C-unwind" fn aom_write_primitive_refsubexpfin(
    w: *mut aom_writer,
    n: u16,
    k: u16,
    ref_0: u16,
    v: u16,
) {
    write_primitive_subexpfin(w, n, k, recenter_finite_nonneg(n, ref_0, v));
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_count_primitive_refsubexpfin"
)]
pub unsafe extern "C-unwind" fn aom_count_primitive_refsubexpfin(
    n: u16,
    k: u16,
    ref_0: u16,
    v: u16,
) -> i32 {
    return count_primitive_subexpfin(n, k, recenter_finite_nonneg(n, ref_0, v));
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_count_signed_primitive_refsubexpfin"
)]
pub unsafe extern "C-unwind" fn aom_count_signed_primitive_refsubexpfin(
    n: u16,
    k: u16,
    mut ref_0: i16,
    mut v: i16,
) -> i32 {
    ref_0 = (ref_0 as i32 + (n as i32 - 1)) as i16;
    v = (v as i32 + (n as i32 - 1)) as i16;
    let scaled_n: u16 = (((n as i32) << 1) - 1) as u16;
    return aom_count_primitive_refsubexpfin(scaled_n, k, ref_0 as u16, v as u16);
}

#[cfg(feature = "port-test-bridges")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_port_aom_inline_aom_write"
)]
pub unsafe extern "C-unwind" fn port_aom_inline_aom_write(
    w: *mut aom_writer,
    bit: i32,
    probability: i32,
) {
    aom_write(w, bit, probability)
}
