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
// C ABI, ownership, pointer validity, and bounds follow the original headers.

#[cfg(feature = "decode")]
use crate::aom_dsp::entdec::od_ec_decode_cdf_q15;
use crate::aom_dsp::entdec::{
    od_ec_dec_init, od_ec_dec_tell, od_ec_dec_tell_frac, od_ec_decode_bool_q15,
};
#[cfg(feature = "decode")]
use crate::aom_dsp::prob::update_cdf;
use crate::types::*;

#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_reader_init")]
pub unsafe extern "C-unwind" fn aom_reader_init(
    r: *mut aom_reader,
    buffer: *const u8,
    size: usize,
) -> i32 {
    if size != 0 && buffer.is_null() {
        return 1;
    }
    (*r).buffer_end = buffer.offset(size as isize);
    (*r).buffer = buffer;
    od_ec_dec_init(&raw mut (*r).ec, buffer as *const u8, size as u32);
    return 0;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_reader_find_begin")]
pub unsafe extern "C-unwind" fn aom_reader_find_begin(r: *mut aom_reader) -> *const u8 {
    return (*r).buffer;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_reader_find_end")]
pub unsafe extern "C-unwind" fn aom_reader_find_end(r: *mut aom_reader) -> *const u8 {
    return (*r).buffer_end;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_reader_tell")]
pub unsafe extern "C-unwind" fn aom_reader_tell(r: *const aom_reader) -> u32 {
    return od_ec_dec_tell(&(*r).ec) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_reader_tell_frac")]
pub unsafe extern "C-unwind" fn aom_reader_tell_frac(r: *const aom_reader) -> u32 {
    return od_ec_dec_tell_frac(&(*r).ec);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_reader_has_overflowed"
)]
pub unsafe extern "C-unwind" fn aom_reader_has_overflowed(r: *const aom_reader) -> i32 {
    let tell_bits: u32 = aom_reader_tell(r) as u32;
    let tell_bytes: u32 = tell_bits.wrapping_add(7 as u32) >> 3;
    return (tell_bytes as isize > ((*r).buffer_end).offset_from((*r).buffer) as isize) as i32;
}

#[inline]
pub(crate) unsafe extern "C-unwind" fn aom_read_(r: *mut aom_reader, prob: i32) -> i32 {
    let p: i32 = 0x7fffff - (prob << 15) + prob >> 8;
    let bit: i32 = od_ec_decode_bool_q15(&raw mut (*r).ec, p as u32);
    return bit;
}

#[inline]
pub(crate) unsafe extern "C-unwind" fn aom_read_bit_(r: *mut aom_reader) -> i32 {
    let mut ret: i32 = 0;
    ret = aom_read_(r, 128);
    return ret;
}

#[cfg(feature = "decode")]
#[inline]
pub(crate) unsafe extern "C-unwind" fn aom_read_cdf_(
    r: *mut aom_reader,
    cdf: *const aom_cdf_prob,
    nsymbs: i32,
) -> i32 {
    let mut symb: i32 = 0;
    if cfg!(debug_assertions) as i32 != 0 && cdf.is_null() {
        crate::platform::ferrisma_assert_fail(
            b"cdf != NULL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/bitreader.h\0" as *const u8 as *const core::ffi::c_char,
            171 as u32,
            (::core::mem::transmute::<[u8; 14], [core::ffi::c_char; 14]>(*b"aom_read_cdf_\0"))
                .as_ptr(),
        );
    } else {
    };
    symb = od_ec_decode_cdf_q15(&raw mut (*r).ec, cdf as *const u16, nsymbs);
    return symb;
}

#[inline]
pub(crate) unsafe extern "C-unwind" fn aom_read_literal_(r: *mut aom_reader, bits: i32) -> i32 {
    let mut literal: i32 = 0;
    let mut bit: i32 = 0;
    bit = bits - 1;
    while bit >= 0 {
        literal |= aom_read_bit_(r) << bit;
        bit -= 1;
    }
    return literal;
}

#[cfg(feature = "decode")]
#[inline]
pub(crate) unsafe extern "C-unwind" fn aom_read_symbol_(
    r: *mut aom_reader,
    cdf: *mut aom_cdf_prob,
    nsymbs: i32,
) -> i32 {
    let mut ret: i32 = 0;
    ret = aom_read_cdf_(r, cdf, nsymbs);
    if (*r).allow_update_cdf != 0 {
        update_cdf(cdf, ret as i8, nsymbs);
    }
    return ret;
}
