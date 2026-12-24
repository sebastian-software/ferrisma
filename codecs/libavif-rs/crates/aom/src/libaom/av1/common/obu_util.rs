/*
 * Copyright (c) 2018, Alliance for Open Media. All rights reserved.
 *
 * This source code is subject to the terms of the BSD 2 Clause License and
 * the Alliance for Open Media Patent License 1.0. If the BSD 2 Clause License
 * was not distributed with this source code in the LICENSE file, you can
 * obtain it at www.aomedia.org/license/software. If the Alliance for Open
 * Media Patent License 1.0 was not distributed with this source code in the
 * PATENTS file, you can obtain it at www.aomedia.org/license/patent.
 */

// Ported from upstream/aom/av1/common/obu_util.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::aom::aom_integer::aom_uleb_decode;
use crate::aom_dsp::bitreader_buffer::{aom_rb_read_bit, aom_rb_read_literal};
use crate::types::*;

unsafe extern "C-unwind" fn read_obu_size(
    data: *const u8,
    bytes_available: usize,
    obu_size: *mut usize,
    length_field_size: *mut usize,
) -> aom_codec_err_t {
    let mut u_obu_size: u64 = 0 as u64;
    if aom_uleb_decode(
        data,
        bytes_available,
        &raw mut u_obu_size,
        length_field_size,
    ) != 0
    {
        return AOM_CODEC_CORRUPT_FRAME;
    }
    if u_obu_size > u32::MAX as u64 {
        return AOM_CODEC_CORRUPT_FRAME;
    }
    *obu_size = u_obu_size as usize;
    return AOM_CODEC_OK;
}
unsafe extern "C-unwind" fn read_obu_header(
    rb: *mut aom_read_bit_buffer,
    is_annexb: i32,
    header: *mut ObuHeader,
) -> aom_codec_err_t {
    if rb.is_null() || header.is_null() {
        return AOM_CODEC_INVALID_PARAM;
    }
    let bit_buffer_byte_length: isize =
        ((*rb).bit_buffer_end).offset_from((*rb).bit_buffer) as isize;
    if bit_buffer_byte_length < 1 as isize {
        return AOM_CODEC_CORRUPT_FRAME;
    }
    (*header).size = 1 as usize;
    if aom_rb_read_bit(rb) != 0 {
        return AOM_CODEC_CORRUPT_FRAME;
    }
    (*header).type_0 = aom_rb_read_literal(rb, 4) as OBU_TYPE;
    (*header).has_extension = aom_rb_read_bit(rb);
    (*header).has_size_field = aom_rb_read_bit(rb);
    if (*header).has_size_field == 0 && is_annexb == 0 {
        return AOM_CODEC_UNSUP_BITSTREAM;
    }
    aom_rb_read_bit(rb);
    if (*header).has_extension != 0 {
        if bit_buffer_byte_length == 1 as isize {
            return AOM_CODEC_CORRUPT_FRAME;
        }
        (*header).size = ((*header).size).wrapping_add(1 as usize);
        (*header).temporal_layer_id = aom_rb_read_literal(rb, 3);
        (*header).spatial_layer_id = aom_rb_read_literal(rb, 2);
        aom_rb_read_literal(rb, 3);
    } else {
        (*header).temporal_layer_id = 0;
        (*header).spatial_layer_id = 0;
    }
    return AOM_CODEC_OK;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_read_obu_header")]
pub unsafe extern "C-unwind" fn aom_read_obu_header(
    buffer: *mut u8,
    buffer_length: usize,
    consumed: *mut usize,
    header: *mut ObuHeader,
    is_annexb: i32,
) -> aom_codec_err_t {
    if buffer_length < 1 as usize || consumed.is_null() || header.is_null() {
        return AOM_CODEC_INVALID_PARAM;
    }
    let mut rb: aom_read_bit_buffer = {
        let init = aom_read_bit_buffer {
            bit_buffer: buffer,
            bit_buffer_end: buffer.offset(buffer_length as isize),
            bit_offset: 0 as u32,
            error_handler_data: core::ptr::null_mut::<core::ffi::c_void>(),
            error_handler: None,
        };
        init
    };
    let parse_result: aom_codec_err_t = read_obu_header(&raw mut rb, is_annexb, header);
    if parse_result as u32 == AOM_CODEC_OK as i32 as u32 {
        *consumed = (*header).size;
    }
    return parse_result;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_read_obu_header_and_size"
)]
pub unsafe extern "C-unwind" fn aom_read_obu_header_and_size(
    data: *const u8,
    bytes_available: usize,
    is_annexb: i32,
    obu_header: *mut ObuHeader,
    payload_size: *mut usize,
    bytes_read: *mut usize,
) -> aom_codec_err_t {
    let mut length_field_size_obu: usize = 0 as usize;
    let mut length_field_size_payload: usize = 0 as usize;
    let mut obu_size: usize = 0 as usize;
    let mut status: aom_codec_err_t = AOM_CODEC_OK;
    if is_annexb != 0 {
        status = read_obu_size(
            data,
            bytes_available,
            &raw mut obu_size,
            &raw mut length_field_size_obu,
        );
        if status as u32 != AOM_CODEC_OK as i32 as u32 {
            return status;
        }
    }
    let mut rb: aom_read_bit_buffer = {
        let init = aom_read_bit_buffer {
            bit_buffer: data.offset(length_field_size_obu as isize),
            bit_buffer_end: data.offset(bytes_available as isize),
            bit_offset: 0 as u32,
            error_handler_data: core::ptr::null_mut::<core::ffi::c_void>(),
            error_handler: None,
        };
        init
    };
    status = read_obu_header(&raw mut rb, is_annexb, obu_header);
    if status as u32 != AOM_CODEC_OK as i32 as u32 {
        return status;
    }
    if (*obu_header).has_size_field == 0 {
        if cfg!(debug_assertions) as i32 != 0 && is_annexb == 0 {
            crate::platform::ferrisma_assert_fail(
                b"is_annexb\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/common/obu_util.c\0" as *const u8 as *const core::ffi::c_char,
                116 as u32,
                (::core::mem::transmute::<[u8; 29], [core::ffi::c_char; 29]>(
                    *b"aom_read_obu_header_and_size\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        if obu_size < (*obu_header).size {
            return AOM_CODEC_CORRUPT_FRAME;
        }
        *payload_size = obu_size.wrapping_sub((*obu_header).size);
    } else {
        status = read_obu_size(
            data.offset(length_field_size_obu as isize)
                .offset((*obu_header).size as isize),
            bytes_available
                .wrapping_sub(length_field_size_obu)
                .wrapping_sub((*obu_header).size),
            payload_size,
            &raw mut length_field_size_payload,
        );
        if status as u32 != AOM_CODEC_OK as i32 as u32 {
            return status;
        }
    }
    *bytes_read = length_field_size_obu
        .wrapping_add((*obu_header).size)
        .wrapping_add(length_field_size_payload);
    return AOM_CODEC_OK;
}
