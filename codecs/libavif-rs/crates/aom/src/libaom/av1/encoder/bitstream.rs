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

// Ported from upstream/aom/av1/encoder/bitstream.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::aom::aom_codec::aom_internal_error;
use crate::aom::aom_integer::{aom_uleb_decode, aom_uleb_encode, aom_uleb_size_in_bytes};
use crate::aom_dsp::binary_codes_writer::aom_write_primitive_refsubexpfin;
use crate::aom_dsp::bitwriter::{aom_start_encode, aom_stop_encode, aom_tell_size};
use crate::aom_dsp::bitwriter_buffer::{
    aom_wb_bytes_written, aom_wb_is_byte_aligned, aom_wb_overwrite_literal, aom_wb_write_bit,
    aom_wb_write_inv_signed_literal, aom_wb_write_literal,
    aom_wb_write_signed_primitive_refsubexpfin, aom_wb_write_unsigned_literal, aom_wb_write_uvlc,
};
use crate::aom_dsp::entenc::{od_ec_encode_bool_q15, od_ec_encode_cdf_q15};
use crate::av1::common::blockd::{
    av1_above_block_mode, av1_left_block_mode, av1_reset_loop_filter_delta,
    av1_reset_loop_restoration,
};
use crate::av1::common::common_data::av1_ss_size_lookup;
use crate::av1::common::debugmodes::av1_print_uncompressed_frame_header;
use crate::av1::common::entropymode::{av1_set_default_mode_deltas, av1_set_default_ref_deltas};
use crate::av1::common::mvref_common::av1_set_frame_refs;
use crate::av1::common::pred_common::{
    av1_get_comp_reference_type_context, av1_get_intra_inter_context, av1_get_palette_cache,
    av1_get_pred_context_comp_bwdref_p, av1_get_pred_context_comp_bwdref_p1,
    av1_get_pred_context_comp_ref_p, av1_get_pred_context_comp_ref_p1,
    av1_get_pred_context_comp_ref_p2, av1_get_pred_context_single_ref_p1,
    av1_get_pred_context_single_ref_p2, av1_get_pred_context_single_ref_p3,
    av1_get_pred_context_single_ref_p4, av1_get_pred_context_single_ref_p5,
    av1_get_pred_context_single_ref_p6, av1_get_pred_context_switchable_interp,
    av1_get_pred_context_uni_comp_ref_p, av1_get_pred_context_uni_comp_ref_p1,
    av1_get_pred_context_uni_comp_ref_p2, av1_get_reference_mode_context,
};
use crate::av1::common::reconinter::av1_wedge_params_lookup;
use crate::av1::common::restoration::{av1_loop_restoration_corners_in_sb, av1_sgr_params};
use crate::av1::common::seg_common::{av1_is_segfeature_signed, av1_seg_feature_data_max};
use crate::av1::common::tile_common::{av1_tile_set_col, av1_tile_set_row};
use crate::av1::encoder::encodemv::{av1_encode_dv, av1_encode_mv};
use crate::av1::encoder::encodetxb::{
    av1_get_cb_coeff_buffer, av1_write_coeffs_txb, av1_write_intra_coeffs_mb,
};
use crate::av1::encoder::ethread::av1_write_tile_obu_mt;
use crate::av1::encoder::palette::{av1_get_palette_delta_bits_v, av1_index_color_cache};
use crate::av1::encoder::types::*;
use crate::types::*;
use libc::{abs, memcmp, memcpy, memmove, memset};

#[derive(Copy, Clone)]
#[repr(C)]
pub struct PartitionContextLookup {
    pub above: PARTITION_CONTEXT,
    pub left: PARTITION_CONTEXT,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct LargeTileFrameOBU {
    pub tg_hdr_size: u32,
    pub frame_header_size: u32,
}
#[inline]
extern "C-unwind" fn clamp(value: i32, low: i32, high: i32) -> i32 {
    return if value < low {
        low
    } else if value > high {
        high
    } else {
        value
    };
}
#[inline]
unsafe extern "C-unwind" fn get_msb(n: u32) -> i32 {
    if cfg!(debug_assertions) as i32 != 0 && !(n != 0 as u32) {
        crate::platform::ferrisma_assert_fail(
            b"n != 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_ports/bitops.h\0" as *const u8 as *const core::ffi::c_char,
            43 as u32,
            (::core::mem::transmute::<[u8; 8], [core::ffi::c_char; 8]>(*b"get_msb\0")).as_ptr(),
        );
    } else {
    };
    return 31 ^ n.leading_zeros() as i32;
}
#[inline]
unsafe extern "C-unwind" fn aom_ceil_log2(n: i32) -> i32 {
    if n < 2 {
        return 0;
    }
    return get_msb((n - 1) as u32) + 1;
}
#[inline]
unsafe extern "C-unwind" fn update_cdf(cdf: *mut aom_cdf_prob, val: i8, nsymbs: i32) {
    if cfg!(debug_assertions) as i32 != 0 && !(nsymbs < 17) {
        crate::platform::ferrisma_assert_fail(
            b"nsymbs < 17\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/prob.h\0" as *const u8 as *const core::ffi::c_char,
            111 as u32,
            (::core::mem::transmute::<[u8; 11], [core::ffi::c_char; 11]>(*b"update_cdf\0"))
                .as_ptr(),
        );
    } else {
    };
    let count: i32 = *cdf.offset(nsymbs as isize) as i32;
    let rate: i32 = 4 + (count >> 4) + (nsymbs > 3) as i32;
    let mut i: i32 = 0;
    loop {
        if i < val as i32 {
            let fresh0 = &raw mut *cdf.offset(i as isize);
            *fresh0 = (*fresh0 as i32 + (CDF_PROB_TOP - *cdf.offset(i as isize) as i32 >> rate))
                as aom_cdf_prob;
        } else {
            let fresh1 = &raw mut *cdf.offset(i as isize);
            *fresh1 = (*fresh1 as i32 - (*cdf.offset(i as isize) as i32 >> rate)) as aom_cdf_prob;
        }
        i += 1;
        if !(i < nsymbs - 1) {
            break;
        }
    }
    let fresh2 = &raw mut *cdf.offset(nsymbs as isize);
    *fresh2 = (*fresh2 as i32 + (count < 32) as i32) as aom_cdf_prob;
}
#[inline]
unsafe extern "C-unwind" fn init_token_stats(token_stats: *mut TOKEN_STATS) {
    (*token_stats).cost = 0;
}
#[inline]
unsafe extern "C-unwind" fn aom_write(w: *mut aom_writer, bit: i32, probability: i32) {
    let p: i32 = 0x7fffff - (probability << 15) + probability >> 8;
    od_ec_encode_bool_q15(&raw mut (*w).ec, bit, p as u32);
}
#[inline]
unsafe extern "C-unwind" fn aom_write_bit(w: *mut aom_writer, bit: i32) {
    aom_write(w, bit, 128);
}
#[inline]
unsafe extern "C-unwind" fn aom_write_literal(w: *mut aom_writer, data: i32, bits: i32) {
    let mut bit: i32 = 0;
    bit = bits - 1;
    while bit >= 0 {
        aom_write_bit(w, 1 & data >> bit);
        bit -= 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn aom_write_cdf(
    w: *mut aom_writer,
    symb: i32,
    cdf: *const aom_cdf_prob,
    nsymbs: i32,
) {
    od_ec_encode_cdf_q15(&raw mut (*w).ec, symb, cdf as *const u16, nsymbs);
}
#[inline]
unsafe extern "C-unwind" fn aom_write_symbol(
    w: *mut aom_writer,
    symb: i32,
    cdf: *mut aom_cdf_prob,
    nsymbs: i32,
) {
    aom_write_cdf(w, symb, cdf, nsymbs);
    if (*w).allow_update_cdf != 0 {
        update_cdf(cdf, symb as i8, nsymbs);
    }
}
unsafe extern "C-unwind" fn mem_get_le32_as_int(vmem: *const core::ffi::c_void) -> u32 {
    let mut val: u32 = 0;
    let mem: *const u8 = vmem as *const u8;
    val = (*mem.offset(3) as u32) << 24;
    val |= ((*mem.offset(2) as i32) << 16) as u32;
    val |= ((*mem.offset(1) as i32) << 8) as u32;
    val |= *mem.offset(0) as u32;
    return val;
}
#[inline]
unsafe extern "C-unwind" fn mem_put_le16_as_int(vmem: *mut core::ffi::c_void, val: i32) {
    let mem: *mut u8 = vmem as *mut u8;
    *mem.offset(0) = (val >> 0 & 0xff) as u8;
    *mem.offset(1) = (val >> 8 & 0xff) as u8;
}
#[inline]
unsafe extern "C-unwind" fn mem_put_le24_as_int(vmem: *mut core::ffi::c_void, val: i32) {
    let mem: *mut u8 = vmem as *mut u8;
    *mem.offset(0) = (val >> 0 & 0xff) as u8;
    *mem.offset(1) = (val >> 8 & 0xff) as u8;
    *mem.offset(2) = (val >> 16 & 0xff) as u8;
}
#[inline]
unsafe extern "C-unwind" fn mem_put_le32_as_int(vmem: *mut core::ffi::c_void, val: i32) {
    let mem: *mut u8 = vmem as *mut u8;
    *mem.offset(0) = (val >> 0 & 0xff) as u8;
    *mem.offset(1) = (val >> 8 & 0xff) as u8;
    *mem.offset(2) = (val >> 16 & 0xff) as u8;
    *mem.offset(3) = (val >> 24 & 0xff) as u8;
}
static mi_size_wide_log2: [u8; 22] = [
    0, 0, 1, 1, 1, 2, 2, 2, 3, 3, 3, 4, 4, 4, 5, 5, 0, 2, 1, 3, 2, 4,
];
static mi_size_high_log2: [u8; 22] = [
    0, 1, 0, 1, 2, 1, 2, 3, 2, 3, 4, 3, 4, 5, 4, 5, 2, 0, 3, 1, 4, 2,
];
static mi_size_wide: [u8; 22] = [
    1, 1, 2, 2, 2, 4, 4, 4, 8, 8, 8, 16, 16, 16, 32, 32, 1, 4, 2, 8, 4, 16,
];
static mi_size_high: [u8; 22] = [
    1, 2, 1, 2, 4, 2, 4, 8, 4, 8, 16, 8, 16, 32, 16, 32, 4, 1, 8, 2, 16, 4,
];
static block_size_wide: [u8; 22] = [
    4, 4, 8, 8, 8, 16, 16, 16, 32, 32, 32, 64, 64, 64, 128, 128, 4, 16, 8, 32, 16, 64,
];
static block_size_high: [u8; 22] = [
    4, 8, 4, 8, 16, 8, 16, 32, 16, 32, 64, 32, 64, 128, 64, 128, 16, 4, 32, 8, 64, 16,
];
static size_group_lookup: [u8; 22] = [
    0, 0, 0, 1, 1, 1, 2, 2, 2, 3, 3, 3, 3, 3, 3, 3, 0, 0, 1, 1, 2, 2,
];
static num_pels_log2_lookup: [u8; 22] = [
    4, 5, 5, 6, 7, 7, 8, 9, 9, 10, 11, 11, 12, 13, 13, 14, 6, 6, 8, 8, 10, 10,
];
static subsize_lookup: [[BLOCK_SIZE; 6]; 10] = [
    [
        BLOCK_4X4,
        BLOCK_8X8,
        BLOCK_16X16,
        BLOCK_32X32,
        BLOCK_64X64,
        BLOCK_128X128,
    ],
    [
        BLOCK_INVALID,
        BLOCK_8X4,
        BLOCK_16X8,
        BLOCK_32X16,
        BLOCK_64X32,
        BLOCK_128X64,
    ],
    [
        BLOCK_INVALID,
        BLOCK_4X8,
        BLOCK_8X16,
        BLOCK_16X32,
        BLOCK_32X64,
        BLOCK_64X128,
    ],
    [
        BLOCK_INVALID,
        BLOCK_4X4,
        BLOCK_8X8,
        BLOCK_16X16,
        BLOCK_32X32,
        BLOCK_64X64,
    ],
    [
        BLOCK_INVALID,
        BLOCK_INVALID,
        BLOCK_16X8,
        BLOCK_32X16,
        BLOCK_64X32,
        BLOCK_128X64,
    ],
    [
        BLOCK_INVALID,
        BLOCK_INVALID,
        BLOCK_16X8,
        BLOCK_32X16,
        BLOCK_64X32,
        BLOCK_128X64,
    ],
    [
        BLOCK_INVALID,
        BLOCK_INVALID,
        BLOCK_8X16,
        BLOCK_16X32,
        BLOCK_32X64,
        BLOCK_64X128,
    ],
    [
        BLOCK_INVALID,
        BLOCK_INVALID,
        BLOCK_8X16,
        BLOCK_16X32,
        BLOCK_32X64,
        BLOCK_64X128,
    ],
    [
        BLOCK_INVALID,
        BLOCK_INVALID,
        BLOCK_16X4,
        BLOCK_32X8,
        BLOCK_64X16,
        BLOCK_INVALID,
    ],
    [
        BLOCK_INVALID,
        BLOCK_INVALID,
        BLOCK_4X16,
        BLOCK_8X32,
        BLOCK_16X64,
        BLOCK_INVALID,
    ],
];
static max_txsize_rect_lookup: [TX_SIZE; 22] = [
    TX_4X4 as i32 as TX_SIZE,
    TX_4X8 as i32 as TX_SIZE,
    TX_8X4 as i32 as TX_SIZE,
    TX_8X8 as i32 as TX_SIZE,
    TX_8X16 as i32 as TX_SIZE,
    TX_16X8 as i32 as TX_SIZE,
    TX_16X16 as i32 as TX_SIZE,
    TX_16X32 as i32 as TX_SIZE,
    TX_32X16 as i32 as TX_SIZE,
    TX_32X32 as i32 as TX_SIZE,
    TX_32X64 as i32 as TX_SIZE,
    TX_64X32 as i32 as TX_SIZE,
    TX_64X64 as i32 as TX_SIZE,
    TX_64X64 as i32 as TX_SIZE,
    TX_64X64 as i32 as TX_SIZE,
    TX_64X64 as i32 as TX_SIZE,
    TX_4X16 as i32 as TX_SIZE,
    TX_16X4 as i32 as TX_SIZE,
    TX_8X32 as i32 as TX_SIZE,
    TX_32X8 as i32 as TX_SIZE,
    TX_16X64 as i32 as TX_SIZE,
    TX_64X16 as i32 as TX_SIZE,
];
static sub_tx_size_map: [TX_SIZE; 19] = [
    TX_4X4 as i32 as TX_SIZE,
    TX_4X4 as i32 as TX_SIZE,
    TX_8X8 as i32 as TX_SIZE,
    TX_16X16 as i32 as TX_SIZE,
    TX_32X32 as i32 as TX_SIZE,
    TX_4X4 as i32 as TX_SIZE,
    TX_4X4 as i32 as TX_SIZE,
    TX_8X8 as i32 as TX_SIZE,
    TX_8X8 as i32 as TX_SIZE,
    TX_16X16 as i32 as TX_SIZE,
    TX_16X16 as i32 as TX_SIZE,
    TX_32X32 as i32 as TX_SIZE,
    TX_32X32 as i32 as TX_SIZE,
    TX_4X8 as i32 as TX_SIZE,
    TX_8X4 as i32 as TX_SIZE,
    TX_8X16 as i32 as TX_SIZE,
    TX_16X8 as i32 as TX_SIZE,
    TX_16X32 as i32 as TX_SIZE,
    TX_32X16 as i32 as TX_SIZE,
];
static tx_size_wide: [i32; 19] = [
    4, 8, 16, 32, 64, 4, 8, 8, 16, 16, 32, 32, 64, 4, 16, 8, 32, 16, 64,
];
static tx_size_high: [i32; 19] = [
    4, 8, 16, 32, 64, 8, 4, 16, 8, 32, 16, 64, 32, 16, 4, 32, 8, 64, 16,
];
static tx_size_wide_unit: [i32; 19] = [1, 2, 4, 8, 16, 1, 2, 2, 4, 4, 8, 8, 16, 1, 4, 2, 8, 4, 16];
static tx_size_high_unit: [i32; 19] = [1, 2, 4, 8, 16, 2, 1, 4, 2, 8, 4, 16, 8, 4, 1, 8, 2, 16, 4];
static txsize_to_bsize: [BLOCK_SIZE; 19] = [
    BLOCK_4X4,
    BLOCK_8X8,
    BLOCK_16X16,
    BLOCK_32X32,
    BLOCK_64X64,
    BLOCK_4X8,
    BLOCK_8X4,
    BLOCK_8X16,
    BLOCK_16X8,
    BLOCK_16X32,
    BLOCK_32X16,
    BLOCK_32X64,
    BLOCK_64X32,
    BLOCK_4X16,
    BLOCK_16X4,
    BLOCK_8X32,
    BLOCK_32X8,
    BLOCK_16X64,
    BLOCK_64X16,
];
static txsize_sqr_map: [TX_SIZE; 19] = [
    TX_4X4 as i32 as TX_SIZE,
    TX_8X8 as i32 as TX_SIZE,
    TX_16X16 as i32 as TX_SIZE,
    TX_32X32 as i32 as TX_SIZE,
    TX_64X64 as i32 as TX_SIZE,
    TX_4X4 as i32 as TX_SIZE,
    TX_4X4 as i32 as TX_SIZE,
    TX_8X8 as i32 as TX_SIZE,
    TX_8X8 as i32 as TX_SIZE,
    TX_16X16 as i32 as TX_SIZE,
    TX_16X16 as i32 as TX_SIZE,
    TX_32X32 as i32 as TX_SIZE,
    TX_32X32 as i32 as TX_SIZE,
    TX_4X4 as i32 as TX_SIZE,
    TX_4X4 as i32 as TX_SIZE,
    TX_8X8 as i32 as TX_SIZE,
    TX_8X8 as i32 as TX_SIZE,
    TX_16X16 as i32 as TX_SIZE,
    TX_16X16 as i32 as TX_SIZE,
];
static txsize_sqr_up_map: [TX_SIZE; 19] = [
    TX_4X4 as i32 as TX_SIZE,
    TX_8X8 as i32 as TX_SIZE,
    TX_16X16 as i32 as TX_SIZE,
    TX_32X32 as i32 as TX_SIZE,
    TX_64X64 as i32 as TX_SIZE,
    TX_8X8 as i32 as TX_SIZE,
    TX_8X8 as i32 as TX_SIZE,
    TX_16X16 as i32 as TX_SIZE,
    TX_16X16 as i32 as TX_SIZE,
    TX_32X32 as i32 as TX_SIZE,
    TX_32X32 as i32 as TX_SIZE,
    TX_64X64 as i32 as TX_SIZE,
    TX_64X64 as i32 as TX_SIZE,
    TX_16X16 as i32 as TX_SIZE,
    TX_16X16 as i32 as TX_SIZE,
    TX_32X32 as i32 as TX_SIZE,
    TX_32X32 as i32 as TX_SIZE,
    TX_64X64 as i32 as TX_SIZE,
    TX_64X64 as i32 as TX_SIZE,
];
static partition_context_lookup: [PartitionContextLookup; 22] = [
    {
        let init = PartitionContextLookup {
            above: 31 as PARTITION_CONTEXT,
            left: 31 as PARTITION_CONTEXT,
        };
        init
    },
    {
        let init = PartitionContextLookup {
            above: 31 as PARTITION_CONTEXT,
            left: 30 as PARTITION_CONTEXT,
        };
        init
    },
    {
        let init = PartitionContextLookup {
            above: 30 as PARTITION_CONTEXT,
            left: 31 as PARTITION_CONTEXT,
        };
        init
    },
    {
        let init = PartitionContextLookup {
            above: 30 as PARTITION_CONTEXT,
            left: 30 as PARTITION_CONTEXT,
        };
        init
    },
    {
        let init = PartitionContextLookup {
            above: 30 as PARTITION_CONTEXT,
            left: 28 as PARTITION_CONTEXT,
        };
        init
    },
    {
        let init = PartitionContextLookup {
            above: 28 as PARTITION_CONTEXT,
            left: 30 as PARTITION_CONTEXT,
        };
        init
    },
    {
        let init = PartitionContextLookup {
            above: 28 as PARTITION_CONTEXT,
            left: 28 as PARTITION_CONTEXT,
        };
        init
    },
    {
        let init = PartitionContextLookup {
            above: 28 as PARTITION_CONTEXT,
            left: 24 as PARTITION_CONTEXT,
        };
        init
    },
    {
        let init = PartitionContextLookup {
            above: 24 as PARTITION_CONTEXT,
            left: 28 as PARTITION_CONTEXT,
        };
        init
    },
    {
        let init = PartitionContextLookup {
            above: 24 as PARTITION_CONTEXT,
            left: 24 as PARTITION_CONTEXT,
        };
        init
    },
    {
        let init = PartitionContextLookup {
            above: 24 as PARTITION_CONTEXT,
            left: 16 as PARTITION_CONTEXT,
        };
        init
    },
    {
        let init = PartitionContextLookup {
            above: 16 as PARTITION_CONTEXT,
            left: 24 as PARTITION_CONTEXT,
        };
        init
    },
    {
        let init = PartitionContextLookup {
            above: 16 as PARTITION_CONTEXT,
            left: 16 as PARTITION_CONTEXT,
        };
        init
    },
    {
        let init = PartitionContextLookup {
            above: 16 as PARTITION_CONTEXT,
            left: 0 as PARTITION_CONTEXT,
        };
        init
    },
    {
        let init = PartitionContextLookup {
            above: 0 as PARTITION_CONTEXT,
            left: 16 as PARTITION_CONTEXT,
        };
        init
    },
    {
        let init = PartitionContextLookup {
            above: 0 as PARTITION_CONTEXT,
            left: 0 as PARTITION_CONTEXT,
        };
        init
    },
    {
        let init = PartitionContextLookup {
            above: 31 as PARTITION_CONTEXT,
            left: 28 as PARTITION_CONTEXT,
        };
        init
    },
    {
        let init = PartitionContextLookup {
            above: 28 as PARTITION_CONTEXT,
            left: 31 as PARTITION_CONTEXT,
        };
        init
    },
    {
        let init = PartitionContextLookup {
            above: 30 as PARTITION_CONTEXT,
            left: 24 as PARTITION_CONTEXT,
        };
        init
    },
    {
        let init = PartitionContextLookup {
            above: 24 as PARTITION_CONTEXT,
            left: 30 as PARTITION_CONTEXT,
        };
        init
    },
    {
        let init = PartitionContextLookup {
            above: 28 as PARTITION_CONTEXT,
            left: 16 as PARTITION_CONTEXT,
        };
        init
    },
    {
        let init = PartitionContextLookup {
            above: 16 as PARTITION_CONTEXT,
            left: 28 as PARTITION_CONTEXT,
        };
        init
    },
];
static intra_mode_context: [i32; 13] = [0, 1, 2, 3, 4, 4, 4, 4, 3, 0, 1, 2, 0];
#[inline]
unsafe extern "C-unwind" fn segfeature_active(
    seg: *const segmentation,
    segment_id: u8,
    feature_id: SEG_LVL_FEATURES,
) -> i32 {
    return ((*seg).enabled as i32 != 0
        && (*seg).feature_mask[segment_id as usize] & (1 << feature_id as i32) as u32 != 0)
        as i32;
}
#[inline]
unsafe extern "C-unwind" fn get_segdata(
    seg: *const segmentation,
    segment_id: i32,
    feature_id: SEG_LVL_FEATURES,
) -> i32 {
    return (*seg).feature_data[segment_id as usize][feature_id as usize] as i32;
}
#[inline]
unsafe extern "C-unwind" fn set_segment_id(
    mut segment_ids: *mut u8,
    mi_offset: i32,
    x_mis: i32,
    y_mis: i32,
    mi_stride: i32,
    segment_id: u8,
) {
    segment_ids = segment_ids.offset(mi_offset as isize);
    let mut y: i32 = 0;
    while y < y_mis {
        memset(
            &raw mut *segment_ids.offset((y * mi_stride) as isize) as *mut u8
                as *mut core::ffi::c_void,
            segment_id as i32,
            (x_mis as usize).wrapping_mul(::core::mem::size_of::<u8>() as usize),
        );
        y += 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn get_unsigned_bits(num_values: u32) -> i32 {
    return if num_values > 0 as u32 {
        get_msb(num_values) + 1
    } else {
        0
    };
}
static default_warp_params: WarpedMotionParams = {
    let init = WarpedMotionParams {
        wmmat: [
            0,
            0,
            1 << WARPEDMODEL_PREC_BITS,
            0,
            0,
            1 << WARPEDMODEL_PREC_BITS,
        ],
        alpha: 0,
        beta: 0,
        gamma: 0,
        delta: 0,
        wmtype: IDENTITY as i32 as TransformationType,
        invalid: 0,
    };
    init
};
#[inline]
unsafe extern "C-unwind" fn av1_extract_interp_filter(
    filters: int_interpfilters,
    dir: i32,
) -> InterpFilter {
    return (if dir != 0 {
        filters.as_filters.x_filter as i32
    } else {
        filters.as_filters.y_filter as i32
    }) as InterpFilter;
}
#[inline]
extern "C-unwind" fn av1_broadcast_interp_filter(filter: InterpFilter) -> int_interpfilters {
    let mut filters: int_interpfilters = int_interpfilters { as_int: 0 };
    filters.as_filters.x_filter = filter as u16;
    filters.as_filters.y_filter = filter as u16;
    return filters;
}
#[inline]
extern "C-unwind" fn av1_unswitchable_filter(filter: InterpFilter) -> InterpFilter {
    return (if filter as i32 == SWITCHABLE as i32 {
        EIGHTTAP_REGULAR as i32
    } else {
        filter as i32
    }) as InterpFilter;
}
static av1_ext_tx_ind: [[i32; 16]; 6] = [
    [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    [1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    [1, 3, 4, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    [1, 5, 6, 4, 0, 0, 0, 0, 0, 0, 2, 3, 0, 0, 0, 0],
    [3, 4, 5, 8, 6, 7, 9, 10, 11, 0, 1, 2, 0, 0, 0, 0],
    [7, 8, 9, 12, 10, 11, 13, 14, 15, 0, 1, 2, 3, 4, 5, 6],
];
#[inline]
unsafe extern "C-unwind" fn av1_is_valid_scale(sf: *const scale_factors) -> i32 {
    if cfg!(debug_assertions) as i32 != 0 && sf.is_null() {
        crate::platform::ferrisma_assert_fail(
            b"sf != NULL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/scale.h\0" as *const u8 as *const core::ffi::c_char,
            65 as u32,
            (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(*b"av1_is_valid_scale\0"))
                .as_ptr(),
        );
    } else {
    };
    return ((*sf).x_scale_fp != REF_INVALID_SCALE && (*sf).y_scale_fp != REF_INVALID_SCALE) as i32;
}
#[inline]
unsafe extern "C-unwind" fn av1_is_scaled(sf: *const scale_factors) -> i32 {
    if cfg!(debug_assertions) as i32 != 0 && sf.is_null() {
        crate::platform::ferrisma_assert_fail(
            b"sf != NULL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/scale.h\0" as *const u8 as *const core::ffi::c_char,
            71 as u32,
            (::core::mem::transmute::<[u8; 14], [core::ffi::c_char; 14]>(*b"av1_is_scaled\0"))
                .as_ptr(),
        );
    } else {
    };
    return (av1_is_valid_scale(sf) != 0
        && ((*sf).x_scale_fp != REF_NO_SCALE || (*sf).y_scale_fp != REF_NO_SCALE))
        as i32;
}
#[inline]
extern "C-unwind" fn is_comp_ref_allowed(bsize: BLOCK_SIZE) -> i32 {
    return ((if (block_size_wide[bsize as usize] as i32) < block_size_high[bsize as usize] as i32 {
        block_size_wide[bsize as usize] as i32
    } else {
        block_size_high[bsize as usize] as i32
    }) >= 8) as i32;
}
#[inline]
extern "C-unwind" fn is_inter_mode(mode: PREDICTION_MODE) -> i32 {
    return (mode as i32 >= INTER_MODE_START as i32 && (mode as i32) < INTER_MODE_END as i32)
        as i32;
}
#[inline]
extern "C-unwind" fn is_inter_singleref_mode(mode: PREDICTION_MODE) -> i32 {
    return (mode as i32 >= SINGLE_INTER_MODE_START as i32
        && (mode as i32) < SINGLE_INTER_MODE_END as i32) as i32;
}
#[inline]
extern "C-unwind" fn is_inter_compound_mode(mode: PREDICTION_MODE) -> i32 {
    return (mode as i32 >= COMP_INTER_MODE_START as i32
        && (mode as i32) < COMP_INTER_MODE_END as i32) as i32;
}
#[inline]
extern "C-unwind" fn have_nearmv_in_inter_mode(mode: PREDICTION_MODE) -> i32 {
    return (mode as i32 == NEARMV as i32
        || mode as i32 == NEAR_NEARMV as i32
        || mode as i32 == NEAR_NEWMV as i32
        || mode as i32 == NEW_NEARMV as i32) as i32;
}
#[inline]
extern "C-unwind" fn is_masked_compound_type(type_0: COMPOUND_TYPE) -> i32 {
    return (type_0 as i32 == COMPOUND_WEDGE as i32 || type_0 as i32 == COMPOUND_DIFFWTD as i32)
        as i32;
}
static fimode_to_intradir: [PREDICTION_MODE; 5] = [
    DC_PRED as i32 as PREDICTION_MODE,
    V_PRED as i32 as PREDICTION_MODE,
    H_PRED as i32 as PREDICTION_MODE,
    D157_PRED as i32 as PREDICTION_MODE,
    DC_PRED as i32 as PREDICTION_MODE,
];
#[inline]
unsafe extern "C-unwind" fn is_intrabc_block(mbmi: *const MB_MODE_INFO) -> i32 {
    return (*mbmi).use_intrabc() as i32;
}
#[inline]
unsafe extern "C-unwind" fn get_uv_mode(mode: UV_PREDICTION_MODE) -> PREDICTION_MODE {
    if cfg!(debug_assertions) as i32 != 0 && !((mode as i32) < UV_INTRA_MODES as i32) {
        crate::platform::ferrisma_assert_fail(
            b"mode < UV_INTRA_MODES\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
            350 as u32,
            (::core::mem::transmute::<[u8; 12], [core::ffi::c_char; 12]>(*b"get_uv_mode\0"))
                .as_ptr(),
        );
    } else {
    };
    static uv2y: [PREDICTION_MODE; 16] = [
        DC_PRED as i32 as PREDICTION_MODE,
        V_PRED as i32 as PREDICTION_MODE,
        H_PRED as i32 as PREDICTION_MODE,
        D45_PRED as i32 as PREDICTION_MODE,
        D135_PRED as i32 as PREDICTION_MODE,
        D113_PRED as i32 as PREDICTION_MODE,
        D157_PRED as i32 as PREDICTION_MODE,
        D203_PRED as i32 as PREDICTION_MODE,
        D67_PRED as i32 as PREDICTION_MODE,
        SMOOTH_PRED as i32 as PREDICTION_MODE,
        SMOOTH_V_PRED as i32 as PREDICTION_MODE,
        SMOOTH_H_PRED as i32 as PREDICTION_MODE,
        PAETH_PRED as i32 as PREDICTION_MODE,
        DC_PRED as i32 as PREDICTION_MODE,
        INTRA_INVALID as i32 as PREDICTION_MODE,
        INTRA_INVALID as i32 as PREDICTION_MODE,
    ];
    return uv2y[mode as usize];
}
#[inline]
unsafe extern "C-unwind" fn is_inter_block(mbmi: *const MB_MODE_INFO) -> i32 {
    return (is_intrabc_block(mbmi) != 0 || (*mbmi).ref_frame[0] as i32 > INTRA_FRAME as i32)
        as i32;
}
#[inline]
unsafe extern "C-unwind" fn has_second_ref(mbmi: *const MB_MODE_INFO) -> i32 {
    return ((*mbmi).ref_frame[1] as i32 > INTRA_FRAME as i32) as i32;
}
#[inline]
unsafe extern "C-unwind" fn has_uni_comp_refs(mbmi: *const MB_MODE_INFO) -> i32 {
    return (has_second_ref(mbmi) != 0
        && ((*mbmi).ref_frame[0] as i32 >= BWDREF_FRAME as i32) as i32
            ^ ((*mbmi).ref_frame[1] as i32 >= BWDREF_FRAME as i32) as i32
            == 0) as i32;
}
#[inline]
unsafe extern "C-unwind" fn comp_ref0(ref_idx: i32) -> MV_REFERENCE_FRAME {
    static lut: [MV_REFERENCE_FRAME; 9] = [
        LAST_FRAME as i32 as MV_REFERENCE_FRAME,
        LAST_FRAME as i32 as MV_REFERENCE_FRAME,
        LAST_FRAME as i32 as MV_REFERENCE_FRAME,
        BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
        LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
        LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
        LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
        BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
        ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
    ];
    if cfg!(debug_assertions) as i32 != 0
        && !((::core::mem::size_of::<[MV_REFERENCE_FRAME; 9]>() as usize)
            .wrapping_div(::core::mem::size_of::<MV_REFERENCE_FRAME>() as usize)
            as i32
            == TOTAL_UNIDIR_COMP_REFS as i32)
    {
        crate::platform::ferrisma_assert_fail(
            b"NELEMENTS(lut) == TOTAL_UNIDIR_COMP_REFS\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
            397 as u32,
            (::core::mem::transmute::<[u8; 10], [core::ffi::c_char; 10]>(*b"comp_ref0\0")).as_ptr(),
        );
    } else {
    };
    return lut[ref_idx as usize];
}
#[inline]
unsafe extern "C-unwind" fn comp_ref1(ref_idx: i32) -> MV_REFERENCE_FRAME {
    static lut: [MV_REFERENCE_FRAME; 9] = [
        LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
        LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
        GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
        ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
        LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
        GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
        GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
        ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
        ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
    ];
    if cfg!(debug_assertions) as i32 != 0
        && !((::core::mem::size_of::<[MV_REFERENCE_FRAME; 9]>() as usize)
            .wrapping_div(::core::mem::size_of::<MV_REFERENCE_FRAME>() as usize)
            as i32
            == TOTAL_UNIDIR_COMP_REFS as i32)
    {
        crate::platform::ferrisma_assert_fail(
            b"NELEMENTS(lut) == TOTAL_UNIDIR_COMP_REFS\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
            413 as u32,
            (::core::mem::transmute::<[u8; 10], [core::ffi::c_char; 10]>(*b"comp_ref1\0")).as_ptr(),
        );
    } else {
    };
    return lut[ref_idx as usize];
}
#[inline]
unsafe extern "C-unwind" fn is_global_mv_block(
    mbmi: *const MB_MODE_INFO,
    type_0: TransformationType,
) -> i32 {
    let mode: PREDICTION_MODE = (*mbmi).mode;
    let bsize: BLOCK_SIZE = (*mbmi).bsize;
    let block_size_allowed: i32 =
        ((if (block_size_wide[bsize as usize] as i32) < block_size_high[bsize as usize] as i32 {
            block_size_wide[bsize as usize] as i32
        } else {
            block_size_high[bsize as usize] as i32
        }) >= 8) as i32;
    return ((mode as i32 == GLOBALMV as i32 || mode as i32 == GLOBAL_GLOBALMV as i32)
        && type_0 as i32 > TRANSLATION as i32
        && block_size_allowed != 0) as i32;
}
#[inline]
extern "C-unwind" fn get_sqr_bsize_idx(bsize: BLOCK_SIZE) -> i32 {
    match bsize as i32 {
        0 => return 0,
        3 => return 1,
        6 => return 2,
        9 => return 3,
        12 => return 4,
        15 => return 5,
        _ => return SQR_BLOCK_SIZES,
    };
}
#[inline]
extern "C-unwind" fn get_partition_subsize(
    bsize: BLOCK_SIZE,
    partition: PARTITION_TYPE,
) -> BLOCK_SIZE {
    if partition as i32 == PARTITION_INVALID as i32 {
        return BLOCK_INVALID;
    } else {
        let sqr_bsize_idx: i32 = get_sqr_bsize_idx(bsize) as i32;
        return (if sqr_bsize_idx >= SQR_BLOCK_SIZES {
            BLOCK_INVALID as i32
        } else {
            subsize_lookup[partition as usize][sqr_bsize_idx as usize] as i32
        }) as BLOCK_SIZE;
    };
}
#[inline]
extern "C-unwind" fn is_rect_tx(tx_size: TX_SIZE) -> i32 {
    return (tx_size as i32 >= TX_SIZES as i32) as i32;
}
#[inline]
extern "C-unwind" fn block_signals_txsize(bsize: BLOCK_SIZE) -> i32 {
    return (bsize as i32 > BLOCK_4X4 as i32) as i32;
}
static av1_num_ext_tx_set: [i32; 6] = [1, 2, 5, 7, 12, 16];
static av1_ext_tx_used: [[i32; 16]; 6] = [
    [1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    [1, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0],
    [1, 1, 1, 1, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0],
    [1, 1, 1, 1, 0, 0, 0, 0, 0, 1, 1, 1, 0, 0, 0, 0],
    [1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0],
    [1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1],
];
static av1_ext_tx_set_lookup: [[TxSetType; 2]; 2] = [
    [
        EXT_TX_SET_DTT4_IDTX_1DDCT as i32 as TxSetType,
        EXT_TX_SET_DTT4_IDTX as i32 as TxSetType,
    ],
    [
        EXT_TX_SET_ALL16 as i32 as TxSetType,
        EXT_TX_SET_DTT9_IDTX_1DDCT as i32 as TxSetType,
    ],
];
#[inline]
extern "C-unwind" fn av1_get_ext_tx_set_type(
    tx_size: TX_SIZE,
    is_inter: i32,
    use_reduced_set: i32,
) -> TxSetType {
    let tx_size_sqr_up: TX_SIZE = txsize_sqr_up_map[tx_size as usize];
    if tx_size_sqr_up as i32 > TX_32X32 as i32 {
        return EXT_TX_SET_DCTONLY as i32 as TxSetType;
    }
    if tx_size_sqr_up as i32 == TX_32X32 as i32 {
        return (if is_inter != 0 {
            EXT_TX_SET_DCT_IDTX as i32
        } else {
            EXT_TX_SET_DCTONLY as i32
        }) as TxSetType;
    }
    if use_reduced_set != 0 {
        return (if is_inter != 0 {
            EXT_TX_SET_DCT_IDTX as i32
        } else {
            EXT_TX_SET_DTT4_IDTX as i32
        }) as TxSetType;
    }
    let tx_size_sqr: TX_SIZE = txsize_sqr_map[tx_size as usize];
    return av1_ext_tx_set_lookup[is_inter as usize]
        [(tx_size_sqr as i32 == TX_16X16 as i32) as i32 as usize];
}
static ext_tx_set_index: [[i32; 6]; 2] = [[0, -1, 2, 1, -1, -1], [0, 3, -1, -1, 2, 1]];
#[inline]
extern "C-unwind" fn get_ext_tx_set(tx_size: TX_SIZE, is_inter: i32, use_reduced_set: i32) -> i32 {
    let set_type: TxSetType =
        av1_get_ext_tx_set_type(tx_size, is_inter, use_reduced_set) as TxSetType;
    return ext_tx_set_index[is_inter as usize][set_type as usize];
}
#[inline]
extern "C-unwind" fn get_ext_tx_types(
    tx_size: TX_SIZE,
    is_inter: i32,
    use_reduced_set: i32,
) -> i32 {
    let set_type: i32 = av1_get_ext_tx_set_type(tx_size, is_inter, use_reduced_set) as i32;
    return av1_num_ext_tx_set[set_type as usize];
}
#[inline]
unsafe extern "C-unwind" fn get_plane_block_size(
    bsize: BLOCK_SIZE,
    subsampling_x: i32,
    subsampling_y: i32,
) -> BLOCK_SIZE {
    if cfg!(debug_assertions) as i32 != 0 && !((bsize as i32) < BLOCK_SIZES_ALL as i32) {
        crate::platform::ferrisma_assert_fail(
            b"bsize < BLOCK_SIZES_ALL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
            1194 as u32,
            (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                *b"get_plane_block_size\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(subsampling_x >= 0 && subsampling_x < 2) {
        crate::platform::ferrisma_assert_fail(
            b"subsampling_x >= 0 && subsampling_x < 2\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
            1195 as u32,
            (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                *b"get_plane_block_size\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(subsampling_y >= 0 && subsampling_y < 2) {
        crate::platform::ferrisma_assert_fail(
            b"subsampling_y >= 0 && subsampling_y < 2\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
            1196 as u32,
            (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                *b"get_plane_block_size\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    return av1_ss_size_lookup[bsize as usize][subsampling_x as usize][subsampling_y as usize];
}
#[inline]
unsafe extern "C-unwind" fn av1_get_txb_size_index(
    bsize: BLOCK_SIZE,
    blk_row: i32,
    blk_col: i32,
) -> i32 {
    static tw_w_log2_table: [u8; 22] = [
        0 as u8, 0 as u8, 0 as u8, 0 as u8, 1 as u8, 1 as u8, 1 as u8, 2 as u8, 2 as u8, 2 as u8,
        3 as u8, 3 as u8, 3 as u8, 3 as u8, 3 as u8, 3 as u8, 0 as u8, 1 as u8, 1 as u8, 2 as u8,
        2 as u8, 3 as u8,
    ];
    static tw_h_log2_table: [u8; 22] = [
        0 as u8, 0 as u8, 0 as u8, 0 as u8, 1 as u8, 1 as u8, 1 as u8, 2 as u8, 2 as u8, 2 as u8,
        3 as u8, 3 as u8, 3 as u8, 3 as u8, 3 as u8, 3 as u8, 1 as u8, 0 as u8, 2 as u8, 1 as u8,
        3 as u8, 2 as u8,
    ];
    static stride_log2_table: [u8; 22] = [
        0 as u8, 0 as u8, 1 as u8, 1 as u8, 0 as u8, 1 as u8, 1 as u8, 0 as u8, 1 as u8, 1 as u8,
        0 as u8, 1 as u8, 1 as u8, 1 as u8, 2 as u8, 2 as u8, 0 as u8, 1 as u8, 0 as u8, 1 as u8,
        0 as u8, 1 as u8,
    ];
    let index: i32 = ((blk_row >> tw_h_log2_table[bsize as usize] as i32)
        << stride_log2_table[bsize as usize] as i32)
        + (blk_col >> tw_w_log2_table[bsize as usize] as i32);
    if cfg!(debug_assertions) as i32 != 0 && !(index < 16) {
        crate::platform::ferrisma_assert_fail(
            b"index < INTER_TX_SIZE_BUF_LEN\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
            1225 as u32,
            (::core::mem::transmute::<[u8; 23], [core::ffi::c_char; 23]>(
                *b"av1_get_txb_size_index\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    return index;
}
#[inline]
extern "C-unwind" fn bsize_to_max_depth(bsize: BLOCK_SIZE) -> i32 {
    static bsize_to_max_depth_table: [u8; 22] = [
        0 as u8, 1 as u8, 1 as u8, 1 as u8, 2 as u8, 2 as u8, 2 as u8, 2 as u8, 2 as u8, 2 as u8,
        2 as u8, 2 as u8, 2 as u8, 2 as u8, 2 as u8, 2 as u8, 2 as u8, 2 as u8, 2 as u8, 2 as u8,
        2 as u8, 2 as u8,
    ];
    return bsize_to_max_depth_table[bsize as usize] as i32;
}
#[inline]
unsafe extern "C-unwind" fn bsize_to_tx_size_cat(bsize: BLOCK_SIZE) -> i32 {
    if cfg!(debug_assertions) as i32 != 0 && !((bsize as i32) < BLOCK_SIZES_ALL as i32) {
        crate::platform::ferrisma_assert_fail(
            b"bsize < BLOCK_SIZES_ALL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
            1350 as u32,
            (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                *b"bsize_to_tx_size_cat\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    static bsize_to_tx_size_depth_table: [u8; 22] = [
        0 as u8, 1 as u8, 1 as u8, 1 as u8, 2 as u8, 2 as u8, 2 as u8, 3 as u8, 3 as u8, 3 as u8,
        4 as u8, 4 as u8, 4 as u8, 4 as u8, 4 as u8, 4 as u8, 2 as u8, 2 as u8, 3 as u8, 3 as u8,
        4 as u8, 4 as u8,
    ];
    let depth: i32 = bsize_to_tx_size_depth_table[bsize as usize] as i32;
    if cfg!(debug_assertions) as i32 != 0 && !(depth <= TX_SIZES as i32 - (TX_4X4 as i32 + 1)) {
        crate::platform::ferrisma_assert_fail(
            b"depth <= MAX_TX_CATS\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
            1355 as u32,
            (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                *b"bsize_to_tx_size_cat\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    return depth - 1;
}
#[inline]
extern "C-unwind" fn av1_get_adjusted_tx_size(tx_size: TX_SIZE) -> TX_SIZE {
    match tx_size as i32 {
        4 | 12 | 11 => return TX_32X32 as i32 as TX_SIZE,
        18 => return TX_32X16 as i32 as TX_SIZE,
        17 => return TX_16X32 as i32 as TX_SIZE,
        _ => return tx_size,
    };
}
#[inline]
unsafe extern "C-unwind" fn av1_get_max_uv_txsize(
    bsize: BLOCK_SIZE,
    subsampling_x: i32,
    subsampling_y: i32,
) -> TX_SIZE {
    let plane_bsize: BLOCK_SIZE =
        get_plane_block_size(bsize, subsampling_x, subsampling_y) as BLOCK_SIZE;
    if cfg!(debug_assertions) as i32 != 0 && !((plane_bsize as i32) < BLOCK_SIZES_ALL as i32) {
        crate::platform::ferrisma_assert_fail(
            b"plane_bsize < BLOCK_SIZES_ALL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
            1381 as u32,
            (::core::mem::transmute::<[u8; 22], [core::ffi::c_char; 22]>(
                *b"av1_get_max_uv_txsize\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let uv_tx: TX_SIZE = max_txsize_rect_lookup[plane_bsize as usize];
    return av1_get_adjusted_tx_size(uv_tx);
}
#[inline]
extern "C-unwind" fn is_interintra_allowed_bsize(bsize: BLOCK_SIZE) -> i32 {
    return (bsize as i32 >= BLOCK_8X8 as i32 && bsize as i32 <= BLOCK_32X32 as i32) as i32;
}
#[inline]
extern "C-unwind" fn is_interintra_allowed_mode(mode: PREDICTION_MODE) -> i32 {
    return (mode as i32 >= SINGLE_INTER_MODE_START as i32
        && (mode as i32) < SINGLE_INTER_MODE_END as i32) as i32;
}
#[inline]
unsafe extern "C-unwind" fn is_interintra_allowed_ref(rf: *const MV_REFERENCE_FRAME) -> i32 {
    return (*rf.offset(0) as i32 > INTRA_FRAME as i32 && *rf.offset(1) as i32 <= INTRA_FRAME as i32)
        as i32;
}
#[inline]
unsafe extern "C-unwind" fn is_interintra_allowed(mbmi: *const MB_MODE_INFO) -> i32 {
    return (is_interintra_allowed_bsize((*mbmi).bsize) != 0
        && is_interintra_allowed_mode((*mbmi).mode) != 0
        && is_interintra_allowed_ref(((*mbmi).ref_frame).as_ptr()) != 0) as i32;
}
#[inline]
unsafe extern "C-unwind" fn get_vartx_max_txsize(
    xd: *const MACROBLOCKD,
    bsize: BLOCK_SIZE,
    plane: i32,
) -> i32 {
    if (*xd).lossless[(**((*xd).mi).offset(0)).segment_id() as usize] != 0 {
        return TX_4X4 as i32;
    }
    let max_txsize: TX_SIZE = max_txsize_rect_lookup[bsize as usize];
    if plane == 0 {
        return max_txsize as i32;
    }
    return av1_get_adjusted_tx_size(max_txsize) as i32;
}
#[inline]
unsafe extern "C-unwind" fn is_motion_variation_allowed_bsize(bsize: BLOCK_SIZE) -> i32 {
    if cfg!(debug_assertions) as i32 != 0 && !((bsize as i32) < BLOCK_SIZES_ALL as i32) {
        crate::platform::ferrisma_assert_fail(
            b"bsize < BLOCK_SIZES_ALL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
            1461 as u32,
            (::core::mem::transmute::<[u8; 34], [core::ffi::c_char; 34]>(
                *b"is_motion_variation_allowed_bsize\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    return ((if (block_size_wide[bsize as usize] as i32) < block_size_high[bsize as usize] as i32 {
        block_size_wide[bsize as usize] as i32
    } else {
        block_size_high[bsize as usize] as i32
    }) >= 8) as i32;
}
#[inline]
unsafe extern "C-unwind" fn is_motion_variation_allowed_compound(mbmi: *const MB_MODE_INFO) -> i32 {
    return (has_second_ref(mbmi) == 0) as i32;
}
#[inline]
unsafe extern "C-unwind" fn check_num_overlappable_neighbors(mbmi: *const MB_MODE_INFO) -> i32 {
    return ((*mbmi).overlappable_neighbors as i32 != 0) as i32;
}
#[inline]
unsafe extern "C-unwind" fn motion_mode_allowed(
    gm_params: *const WarpedMotionParams,
    xd: *const MACROBLOCKD,
    mbmi: *const MB_MODE_INFO,
    allow_warped_motion: i32,
) -> MOTION_MODE {
    if check_num_overlappable_neighbors(mbmi) == 0 {
        return SIMPLE_TRANSLATION as i32 as MOTION_MODE;
    }
    if (*xd).cur_frame_force_integer_mv == 0 {
        let gm_type: TransformationType = (*gm_params.offset((*mbmi).ref_frame[0] as isize)).wmtype;
        if is_global_mv_block(mbmi, gm_type) != 0 {
            return SIMPLE_TRANSLATION as i32 as MOTION_MODE;
        }
    }
    if is_motion_variation_allowed_bsize((*mbmi).bsize) != 0
        && is_inter_mode((*mbmi).mode) != 0
        && (*mbmi).ref_frame[1] as i32 != INTRA_FRAME as i32
        && is_motion_variation_allowed_compound(mbmi) != 0
    {
        if cfg!(debug_assertions) as i32 != 0 && has_second_ref(mbmi) != 0 {
            crate::platform::ferrisma_assert_fail(
                b"!has_second_ref(mbmi)\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
                1488 as u32,
                (::core::mem::transmute::<[u8; 20], [core::ffi::c_char; 20]>(
                    *b"motion_mode_allowed\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        if (*mbmi).num_proj_ref as i32 >= 1
            && allow_warped_motion != 0
            && (*xd).cur_frame_force_integer_mv == 0
            && av1_is_scaled((*xd).block_ref_scale_factors[0]) == 0
        {
            return WARPED_CAUSAL as i32 as MOTION_MODE;
        }
        return OBMC_CAUSAL as i32 as MOTION_MODE;
    }
    return SIMPLE_TRANSLATION as i32 as MOTION_MODE;
}
#[inline]
unsafe extern "C-unwind" fn av1_allow_palette(
    allow_screen_content_tools: i32,
    sb_type: BLOCK_SIZE,
) -> i32 {
    if cfg!(debug_assertions) as i32 != 0 && !((sb_type as i32) < BLOCK_SIZES_ALL as i32) {
        crate::platform::ferrisma_assert_fail(
            b"sb_type < BLOCK_SIZES_ALL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
            1505 as u32,
            (::core::mem::transmute::<[u8; 18], [core::ffi::c_char; 18]>(*b"av1_allow_palette\0"))
                .as_ptr(),
        );
    } else {
    };
    return (allow_screen_content_tools != 0
        && block_size_wide[sb_type as usize] as i32 <= MAX_PALETTE_BLOCK_WIDTH
        && block_size_high[sb_type as usize] as i32 <= MAX_PALETTE_BLOCK_HEIGHT
        && sb_type as i32 >= BLOCK_8X8 as i32) as i32;
}
#[inline]
unsafe extern "C-unwind" fn av1_get_block_dimensions(
    bsize: BLOCK_SIZE,
    plane: i32,
    xd: *const MACROBLOCKD,
    width: *mut i32,
    height: *mut i32,
    rows_within_bounds: *mut i32,
    cols_within_bounds: *mut i32,
) {
    let block_height: i32 = block_size_high[bsize as usize] as i32;
    let block_width: i32 = block_size_wide[bsize as usize] as i32;
    let block_rows: i32 = if (*xd).mb_to_bottom_edge >= 0 {
        block_height
    } else {
        ((*xd).mb_to_bottom_edge >> 3) + block_height
    };
    let block_cols: i32 = if (*xd).mb_to_right_edge >= 0 {
        block_width
    } else {
        ((*xd).mb_to_right_edge >> 3) + block_width
    };
    let pd: *const macroblockd_plane =
        &*((*xd).plane).as_ptr().offset(plane as isize) as *const macroblockd_plane;
    if cfg!(debug_assertions) as i32 != 0
        && !(!(plane == PLANE_TYPE_Y as i32) || (*pd).subsampling_x == 0)
    {
        crate::platform::ferrisma_assert_fail(
            b"IMPLIES(plane == PLANE_TYPE_Y, pd->subsampling_x == 0)\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
            1531 as u32,
            (::core::mem::transmute::<[u8; 25], [core::ffi::c_char; 25]>(
                *b"av1_get_block_dimensions\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0
        && !(!(plane == PLANE_TYPE_Y as i32) || (*pd).subsampling_y == 0)
    {
        crate::platform::ferrisma_assert_fail(
            b"IMPLIES(plane == PLANE_TYPE_Y, pd->subsampling_y == 0)\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
            1532 as u32,
            (::core::mem::transmute::<[u8; 25], [core::ffi::c_char; 25]>(
                *b"av1_get_block_dimensions\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(block_width >= block_cols) {
        crate::platform::ferrisma_assert_fail(
            b"block_width >= block_cols\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
            1533 as u32,
            (::core::mem::transmute::<[u8; 25], [core::ffi::c_char; 25]>(
                *b"av1_get_block_dimensions\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(block_height >= block_rows) {
        crate::platform::ferrisma_assert_fail(
            b"block_height >= block_rows\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
            1534 as u32,
            (::core::mem::transmute::<[u8; 25], [core::ffi::c_char; 25]>(
                *b"av1_get_block_dimensions\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let plane_block_width: i32 = block_width >> (*pd).subsampling_x;
    let plane_block_height: i32 = block_height >> (*pd).subsampling_y;
    let is_chroma_sub8_x: i32 = (plane > 0 && plane_block_width < 4) as i32;
    let is_chroma_sub8_y: i32 = (plane > 0 && plane_block_height < 4) as i32;
    if !width.is_null() {
        *width = plane_block_width + 2 * is_chroma_sub8_x;
        if cfg!(debug_assertions) as i32 != 0 && !(*width >= 0) {
            crate::platform::ferrisma_assert_fail(
                b"*width >= 0\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
                1542 as u32,
                (::core::mem::transmute::<[u8; 25], [core::ffi::c_char; 25]>(
                    *b"av1_get_block_dimensions\0",
                ))
                .as_ptr(),
            );
        } else {
        };
    }
    if !height.is_null() {
        *height = plane_block_height + 2 * is_chroma_sub8_y;
        if cfg!(debug_assertions) as i32 != 0 && !(*height >= 0) {
            crate::platform::ferrisma_assert_fail(
                b"*height >= 0\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
                1546 as u32,
                (::core::mem::transmute::<[u8; 25], [core::ffi::c_char; 25]>(
                    *b"av1_get_block_dimensions\0",
                ))
                .as_ptr(),
            );
        } else {
        };
    }
    if !rows_within_bounds.is_null() {
        *rows_within_bounds = (block_rows >> (*pd).subsampling_y) + 2 * is_chroma_sub8_y;
        if cfg!(debug_assertions) as i32 != 0 && !(*rows_within_bounds >= 0) {
            crate::platform::ferrisma_assert_fail(
                b"*rows_within_bounds >= 0\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
                1551 as u32,
                (::core::mem::transmute::<[u8; 25], [core::ffi::c_char; 25]>(
                    *b"av1_get_block_dimensions\0",
                ))
                .as_ptr(),
            );
        } else {
        };
    }
    if !cols_within_bounds.is_null() {
        *cols_within_bounds = (block_cols >> (*pd).subsampling_x) + 2 * is_chroma_sub8_x;
        if cfg!(debug_assertions) as i32 != 0 && !(*cols_within_bounds >= 0) {
            crate::platform::ferrisma_assert_fail(
                b"*cols_within_bounds >= 0\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
                1556 as u32,
                (::core::mem::transmute::<[u8; 25], [core::ffi::c_char; 25]>(
                    *b"av1_get_block_dimensions\0",
                ))
                .as_ptr(),
            );
        } else {
        };
    }
}
#[inline]
unsafe extern "C-unwind" fn is_nontrans_global_motion(
    xd: *const MACROBLOCKD,
    mbmi: *const MB_MODE_INFO,
) -> i32 {
    let mut ref_0: i32 = 0;
    if (*mbmi).mode as i32 != GLOBALMV as i32 && (*mbmi).mode as i32 != GLOBAL_GLOBALMV as i32 {
        return 0;
    }
    if (if (mi_size_wide[(*mbmi).bsize as usize] as i32)
        < mi_size_high[(*mbmi).bsize as usize] as i32
    {
        mi_size_wide[(*mbmi).bsize as usize] as i32
    } else {
        mi_size_high[(*mbmi).bsize as usize] as i32
    }) < 2
    {
        return 0;
    }
    ref_0 = 0;
    while ref_0 < 1 + has_second_ref(mbmi) {
        if (*((*xd).global_motion).offset((*mbmi).ref_frame[ref_0 as usize] as isize)).wmtype as i32
            == TRANSLATION as i32
        {
            return 0;
        }
        ref_0 += 1;
    }
    return 1;
}
#[inline]
unsafe extern "C-unwind" fn aom_check_grain_params_equiv(
    pa: *const aom_film_grain_t,
    pb: *const aom_film_grain_t,
) -> i32 {
    if (*pa).apply_grain != (*pb).apply_grain {
        return 0;
    }
    if (*pa).num_y_points != (*pb).num_y_points {
        return 0;
    }
    if memcmp(
        ((*pa).scaling_points_y).as_ptr() as *const core::ffi::c_void,
        ((*pb).scaling_points_y).as_ptr() as *const core::ffi::c_void,
        (((*pa).num_y_points * 2) as usize)
            .wrapping_mul(::core::mem::size_of::<[i32; 2]>() as usize),
    ) != 0
    {
        return 0;
    }
    if (*pa).num_cb_points != (*pb).num_cb_points {
        return 0;
    }
    if memcmp(
        ((*pa).scaling_points_cb).as_ptr() as *const core::ffi::c_void,
        ((*pb).scaling_points_cb).as_ptr() as *const core::ffi::c_void,
        (((*pa).num_cb_points * 2) as usize)
            .wrapping_mul(::core::mem::size_of::<[i32; 2]>() as usize),
    ) != 0
    {
        return 0;
    }
    if (*pa).num_cr_points != (*pb).num_cr_points {
        return 0;
    }
    if memcmp(
        ((*pa).scaling_points_cr).as_ptr() as *const core::ffi::c_void,
        ((*pb).scaling_points_cr).as_ptr() as *const core::ffi::c_void,
        (((*pa).num_cr_points * 2) as usize)
            .wrapping_mul(::core::mem::size_of::<[i32; 2]>() as usize),
    ) != 0
    {
        return 0;
    }
    if (*pa).scaling_shift != (*pb).scaling_shift {
        return 0;
    }
    if (*pa).ar_coeff_lag != (*pb).ar_coeff_lag {
        return 0;
    }
    let num_pos: i32 = 2 * (*pa).ar_coeff_lag * ((*pa).ar_coeff_lag + 1);
    if memcmp(
        ((*pa).ar_coeffs_y).as_ptr() as *const core::ffi::c_void,
        ((*pb).ar_coeffs_y).as_ptr() as *const core::ffi::c_void,
        (num_pos as usize).wrapping_mul(::core::mem::size_of::<i32>() as usize),
    ) != 0
    {
        return 0;
    }
    if memcmp(
        ((*pa).ar_coeffs_cb).as_ptr() as *const core::ffi::c_void,
        ((*pb).ar_coeffs_cb).as_ptr() as *const core::ffi::c_void,
        (num_pos as usize).wrapping_mul(::core::mem::size_of::<i32>() as usize),
    ) != 0
    {
        return 0;
    }
    if memcmp(
        ((*pa).ar_coeffs_cr).as_ptr() as *const core::ffi::c_void,
        ((*pb).ar_coeffs_cr).as_ptr() as *const core::ffi::c_void,
        (num_pos as usize).wrapping_mul(::core::mem::size_of::<i32>() as usize),
    ) != 0
    {
        return 0;
    }
    if (*pa).ar_coeff_shift != (*pb).ar_coeff_shift {
        return 0;
    }
    if (*pa).cb_mult != (*pb).cb_mult {
        return 0;
    }
    if (*pa).cb_luma_mult != (*pb).cb_luma_mult {
        return 0;
    }
    if (*pa).cb_offset != (*pb).cb_offset {
        return 0;
    }
    if (*pa).cr_mult != (*pb).cr_mult {
        return 0;
    }
    if (*pa).cr_luma_mult != (*pb).cr_luma_mult {
        return 0;
    }
    if (*pa).cr_offset != (*pb).cr_offset {
        return 0;
    }
    if (*pa).overlap_flag != (*pb).overlap_flag {
        return 0;
    }
    if (*pa).clip_to_restricted_range != (*pb).clip_to_restricted_range {
        return 0;
    }
    if (*pa).bit_depth != (*pb).bit_depth {
        return 0;
    }
    if (*pa).chroma_scaling_from_luma != (*pb).chroma_scaling_from_luma {
        return 0;
    }
    if (*pa).grain_scale_shift != (*pb).grain_scale_shift {
        return 0;
    }
    return 1;
}
#[inline]
unsafe extern "C-unwind" fn frame_is_intra_only(cm: *const AV1_COMMON) -> i32 {
    return ((*cm).current_frame.frame_type as i32 == KEY_FRAME as i32
        || (*cm).current_frame.frame_type as i32 == INTRA_ONLY_FRAME as i32) as i32;
}
#[inline]
unsafe extern "C-unwind" fn frame_is_sframe(cm: *const AV1_COMMON) -> i32 {
    return ((*cm).current_frame.frame_type as i32 == S_FRAME as i32) as i32;
}
#[inline]
unsafe extern "C-unwind" fn get_ref_frame_map_idx(
    cm: *const AV1_COMMON,
    ref_frame: MV_REFERENCE_FRAME,
) -> i32 {
    return if ref_frame as i32 >= LAST_FRAME as i32 && ref_frame as i32 <= EXTREF_FRAME as i32 {
        (*cm).remapped_ref_idx[(ref_frame as i32 - LAST_FRAME as i32) as usize]
    } else {
        INVALID_IDX
    };
}
#[inline]
unsafe extern "C-unwind" fn get_ref_frame_buf(
    cm: *const AV1_COMMON,
    ref_frame: MV_REFERENCE_FRAME,
) -> *mut RefCntBuffer {
    let map_idx: i32 = get_ref_frame_map_idx(cm, ref_frame) as i32;
    return if map_idx != INVALID_IDX {
        (*cm).ref_frame_map[map_idx as usize]
    } else {
        0 as *mut RefCntBuffer
    };
}
#[inline]
unsafe extern "C-unwind" fn get_ref_scale_factors_const(
    cm: *const AV1_COMMON,
    ref_frame: MV_REFERENCE_FRAME,
) -> *const scale_factors {
    let map_idx: i32 = get_ref_frame_map_idx(cm, ref_frame) as i32;
    return if map_idx != INVALID_IDX {
        &*((*cm).ref_scale_factors).as_ptr().offset(map_idx as isize) as *const scale_factors
    } else {
        0 as *const scale_factors
    };
}
#[inline]
unsafe extern "C-unwind" fn get_primary_ref_frame_buf(cm: *const AV1_COMMON) -> *mut RefCntBuffer {
    let primary_ref_frame: i32 = (*cm).features.primary_ref_frame;
    if primary_ref_frame == PRIMARY_REF_NONE {
        return 0 as *mut RefCntBuffer;
    }
    let map_idx: i32 =
        get_ref_frame_map_idx(cm, (primary_ref_frame + 1) as MV_REFERENCE_FRAME) as i32;
    return if map_idx != INVALID_IDX {
        (*cm).ref_frame_map[map_idx as usize]
    } else {
        0 as *mut RefCntBuffer
    };
}
#[inline]
unsafe extern "C-unwind" fn frame_might_allow_ref_frame_mvs(cm: *const AV1_COMMON) -> i32 {
    return (!(*cm).features.error_resilient_mode
        && (*(*cm).seq_params).order_hint_info.enable_ref_frame_mvs != 0
        && (*(*cm).seq_params).order_hint_info.enable_order_hint != 0
        && frame_is_intra_only(cm) == 0) as i32;
}
#[inline]
unsafe extern "C-unwind" fn frame_might_allow_warped_motion(cm: *const AV1_COMMON) -> i32 {
    return (!(*cm).features.error_resilient_mode
        && frame_is_intra_only(cm) == 0
        && (*(*cm).seq_params).enable_warped_motion as i32 != 0) as i32;
}
#[inline]
unsafe extern "C-unwind" fn av1_num_planes(cm: *const AV1_COMMON) -> i32 {
    return if (*(*cm).seq_params).monochrome as i32 != 0 {
        1
    } else {
        MAX_MB_PLANE
    };
}
#[inline]
unsafe extern "C-unwind" fn av1_init_above_context(
    above_contexts: *mut CommonContexts,
    num_planes: i32,
    tile_row: i32,
    xd: *mut MACROBLOCKD,
) {
    let mut i: i32 = 0;
    while i < num_planes {
        (*xd).above_entropy_context[i as usize] =
            *((*above_contexts).entropy[i as usize]).offset(tile_row as isize);
        i += 1;
    }
    (*xd).above_partition_context = *((*above_contexts).partition).offset(tile_row as isize);
    (*xd).above_txfm_context = *((*above_contexts).txfm).offset(tile_row as isize);
}
#[inline]
unsafe extern "C-unwind" fn set_mi_row_col(
    xd: *mut MACROBLOCKD,
    tile: *const TileInfo,
    mi_row: i32,
    bh: i32,
    mi_col: i32,
    bw: i32,
    mi_rows: i32,
    mi_cols: i32,
) {
    (*xd).mb_to_top_edge = -(mi_row * (1 << 2) * 8);
    (*xd).mb_to_bottom_edge = (mi_rows - bh - mi_row) * (1 << 2) * 8;
    (*xd).mb_to_left_edge = -(mi_col * (1 << 2) * 8);
    (*xd).mb_to_right_edge = (mi_cols - bw - mi_col) * (1 << 2) * 8;
    (*xd).mi_row = mi_row;
    (*xd).mi_col = mi_col;
    (*xd).up_available = mi_row > (*tile).mi_row_start;
    let ss_x: i32 = (*xd).plane[1].subsampling_x;
    let ss_y: i32 = (*xd).plane[1].subsampling_y;
    (*xd).left_available = mi_col > (*tile).mi_col_start;
    (*xd).chroma_up_available = (*xd).up_available;
    (*xd).chroma_left_available = (*xd).left_available;
    if ss_x != 0 && bw < mi_size_wide[BLOCK_8X8 as i32 as usize] as i32 {
        (*xd).chroma_left_available = mi_col - 1 > (*tile).mi_col_start;
    }
    if ss_y != 0 && bh < mi_size_high[BLOCK_8X8 as i32 as usize] as i32 {
        (*xd).chroma_up_available = mi_row - 1 > (*tile).mi_row_start;
    }
    if (*xd).up_available {
        (*xd).above_mbmi = *((*xd).mi).offset(-(*xd).mi_stride as isize);
    } else {
        (*xd).above_mbmi = 0 as *mut MB_MODE_INFO;
    }
    if (*xd).left_available {
        (*xd).left_mbmi = *((*xd).mi).offset(-1 as isize);
    } else {
        (*xd).left_mbmi = 0 as *mut MB_MODE_INFO;
    }
    let chroma_ref: i32 = ((mi_row & 0x1 != 0 || bh & 0x1 == 0 || ss_y == 0)
        && (mi_col & 0x1 != 0 || bw & 0x1 == 0 || ss_x == 0)) as i32;
    (*xd).is_chroma_ref = chroma_ref != 0;
    if chroma_ref != 0 {
        let base_mi: *mut *mut MB_MODE_INFO = &raw mut *((*xd).mi)
            .offset((-(mi_row & ss_y) * (*xd).mi_stride - (mi_col & ss_x)) as isize)
            as *mut *mut MB_MODE_INFO;
        let chroma_above_mi: *mut MB_MODE_INFO = if (*xd).chroma_up_available as i32 != 0 {
            *base_mi.offset((-(*xd).mi_stride + ss_x) as isize)
        } else {
            0 as *mut MB_MODE_INFO
        };
        (*xd).chroma_above_mbmi = chroma_above_mi;
        let chroma_left_mi: *mut MB_MODE_INFO = if (*xd).chroma_left_available as i32 != 0 {
            *base_mi.offset((ss_y * (*xd).mi_stride - 1) as isize)
        } else {
            0 as *mut MB_MODE_INFO
        };
        (*xd).chroma_left_mbmi = chroma_left_mi;
    }
    (*xd).height = bh as u8;
    (*xd).width = bw as u8;
    (*xd).is_last_vertical_rect = 0 != 0;
    if ((*xd).width as i32) < (*xd).height as i32 {
        if mi_col + (*xd).width as i32 & (*xd).height as i32 - 1 == 0 {
            (*xd).is_last_vertical_rect = 1 != 0;
        }
    }
    (*xd).is_first_horizontal_rect = 0 != 0;
    if (*xd).width as i32 > (*xd).height as i32 {
        if mi_row & (*xd).width as i32 - 1 == 0 {
            (*xd).is_first_horizontal_rect = 1 != 0;
        }
    }
}
#[inline]
unsafe extern "C-unwind" fn get_y_mode_cdf(
    tile_ctx: *mut FRAME_CONTEXT,
    above_mi: *const MB_MODE_INFO,
    left_mi: *const MB_MODE_INFO,
) -> *mut aom_cdf_prob {
    let above: PREDICTION_MODE = av1_above_block_mode(above_mi) as PREDICTION_MODE;
    let left: PREDICTION_MODE = av1_left_block_mode(left_mi) as PREDICTION_MODE;
    let above_ctx: i32 = intra_mode_context[above as usize];
    let left_ctx: i32 = intra_mode_context[left as usize];
    return ((*tile_ctx).kf_y_cdf[above_ctx as usize][left_ctx as usize]).as_mut_ptr();
}
#[inline]
unsafe extern "C-unwind" fn update_partition_context(
    xd: *mut MACROBLOCKD,
    mi_row: i32,
    mi_col: i32,
    subsize: BLOCK_SIZE,
    bsize: BLOCK_SIZE,
) {
    let above_ctx: *mut PARTITION_CONTEXT = ((*xd).above_partition_context).offset(mi_col as isize);
    let left_ctx: *mut PARTITION_CONTEXT = ((*xd).left_partition_context)
        .as_mut_ptr()
        .offset((mi_row & MAX_MIB_MASK) as isize);
    let bw: i32 = mi_size_wide[bsize as usize] as i32;
    let bh: i32 = mi_size_high[bsize as usize] as i32;
    memset(
        above_ctx as *mut core::ffi::c_void,
        partition_context_lookup[subsize as usize].above as i32,
        bw as usize,
    );
    memset(
        left_ctx as *mut core::ffi::c_void,
        partition_context_lookup[subsize as usize].left as i32,
        bh as usize,
    );
}
#[inline]
unsafe extern "C-unwind" fn cdf_element_prob(
    cdf: *const aom_cdf_prob,
    element: usize,
) -> aom_cdf_prob {
    if cfg!(debug_assertions) as i32 != 0 && cdf.is_null() {
        crate::platform::ferrisma_assert_fail(
            b"cdf != NULL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/av1_common_int.h\0" as *const u8 as *const core::ffi::c_char,
            1468 as u32,
            (::core::mem::transmute::<[u8; 17], [core::ffi::c_char; 17]>(*b"cdf_element_prob\0"))
                .as_ptr(),
        );
    } else {
    };
    return ((if element > 0 as usize {
        *cdf.offset(element.wrapping_sub(1 as usize) as isize) as i32
    } else {
        CDF_PROB_TOP
    }) - *cdf.offset(element as isize) as i32) as aom_cdf_prob;
}
#[inline]
unsafe extern "C-unwind" fn partition_gather_horz_alike(
    out: *mut aom_cdf_prob,
    in_0: *const aom_cdf_prob,
    bsize: BLOCK_SIZE,
) {
    *out.offset(0) = CDF_PROB_TOP as aom_cdf_prob;
    let fresh3 = &raw mut *out.offset(0);
    *fresh3 = (*fresh3 as i32 - cdf_element_prob(in_0, PARTITION_HORZ as i32 as usize) as i32)
        as aom_cdf_prob;
    let fresh4 = &raw mut *out.offset(0);
    *fresh4 = (*fresh4 as i32 - cdf_element_prob(in_0, PARTITION_SPLIT as i32 as usize) as i32)
        as aom_cdf_prob;
    let fresh5 = &raw mut *out.offset(0);
    *fresh5 = (*fresh5 as i32 - cdf_element_prob(in_0, PARTITION_HORZ_A as i32 as usize) as i32)
        as aom_cdf_prob;
    let fresh6 = &raw mut *out.offset(0);
    *fresh6 = (*fresh6 as i32 - cdf_element_prob(in_0, PARTITION_HORZ_B as i32 as usize) as i32)
        as aom_cdf_prob;
    let fresh7 = &raw mut *out.offset(0);
    *fresh7 = (*fresh7 as i32 - cdf_element_prob(in_0, PARTITION_VERT_A as i32 as usize) as i32)
        as aom_cdf_prob;
    if bsize as i32 != BLOCK_128X128 as i32 {
        let fresh8 = &raw mut *out.offset(0);
        *fresh8 = (*fresh8 as i32 - cdf_element_prob(in_0, PARTITION_HORZ_4 as i32 as usize) as i32)
            as aom_cdf_prob;
    }
    *out.offset(0) = (CDF_PROB_TOP - *out.offset(0) as i32) as aom_cdf_prob;
    *out.offset(1) = (CDF_PROB_TOP - (1 << 15)) as aom_cdf_prob;
}
#[inline]
unsafe extern "C-unwind" fn partition_gather_vert_alike(
    out: *mut aom_cdf_prob,
    in_0: *const aom_cdf_prob,
    bsize: BLOCK_SIZE,
) {
    *out.offset(0) = CDF_PROB_TOP as aom_cdf_prob;
    let fresh9 = &raw mut *out.offset(0);
    *fresh9 = (*fresh9 as i32 - cdf_element_prob(in_0, PARTITION_VERT as i32 as usize) as i32)
        as aom_cdf_prob;
    let fresh10 = &raw mut *out.offset(0);
    *fresh10 = (*fresh10 as i32 - cdf_element_prob(in_0, PARTITION_SPLIT as i32 as usize) as i32)
        as aom_cdf_prob;
    let fresh11 = &raw mut *out.offset(0);
    *fresh11 = (*fresh11 as i32 - cdf_element_prob(in_0, PARTITION_HORZ_A as i32 as usize) as i32)
        as aom_cdf_prob;
    let fresh12 = &raw mut *out.offset(0);
    *fresh12 = (*fresh12 as i32 - cdf_element_prob(in_0, PARTITION_VERT_A as i32 as usize) as i32)
        as aom_cdf_prob;
    let fresh13 = &raw mut *out.offset(0);
    *fresh13 = (*fresh13 as i32 - cdf_element_prob(in_0, PARTITION_VERT_B as i32 as usize) as i32)
        as aom_cdf_prob;
    if bsize as i32 != BLOCK_128X128 as i32 {
        let fresh14 = &raw mut *out.offset(0);
        *fresh14 = (*fresh14 as i32
            - cdf_element_prob(in_0, PARTITION_VERT_4 as i32 as usize) as i32)
            as aom_cdf_prob;
    }
    *out.offset(0) = (CDF_PROB_TOP - *out.offset(0) as i32) as aom_cdf_prob;
    *out.offset(1) = (CDF_PROB_TOP - (1 << 15)) as aom_cdf_prob;
}
#[inline]
unsafe extern "C-unwind" fn update_ext_partition_context(
    xd: *mut MACROBLOCKD,
    mi_row: i32,
    mi_col: i32,
    subsize: BLOCK_SIZE,
    bsize: BLOCK_SIZE,
    partition: PARTITION_TYPE,
) {
    if bsize as i32 >= BLOCK_8X8 as i32 {
        let hbs: i32 = mi_size_wide[bsize as usize] as i32 / 2;
        let bsize2: BLOCK_SIZE =
            get_partition_subsize(bsize, PARTITION_SPLIT as i32 as PARTITION_TYPE);
        let current_block_11: u64;
        match partition as i32 {
            3 => {
                if bsize as i32 != BLOCK_8X8 as i32 {
                    current_block_11 = 0;
                } else {
                    current_block_11 = 1;
                }
            }
            0 | 1 | 2 | 8 | 9 => {
                current_block_11 = 1;
            }
            4 => {
                update_partition_context(xd, mi_row, mi_col, bsize2, subsize);
                update_partition_context(xd, mi_row + hbs, mi_col, subsize, subsize);
                current_block_11 = 0;
            }
            5 => {
                update_partition_context(xd, mi_row, mi_col, subsize, subsize);
                update_partition_context(xd, mi_row + hbs, mi_col, bsize2, subsize);
                current_block_11 = 0;
            }
            6 => {
                update_partition_context(xd, mi_row, mi_col, bsize2, subsize);
                update_partition_context(xd, mi_row, mi_col + hbs, subsize, subsize);
                current_block_11 = 0;
            }
            7 => {
                update_partition_context(xd, mi_row, mi_col, subsize, subsize);
                update_partition_context(xd, mi_row, mi_col + hbs, bsize2, subsize);
                current_block_11 = 0;
            }
            _ => {
                if cfg!(debug_assertions) as i32 != 0 && !(0 != 0) {
                    crate::platform::ferrisma_assert_fail(
                        b"0 && \"Invalid partition type\"\0" as *const u8
                            as *const core::ffi::c_char,
                        b"upstream/aom/av1/common/av1_common_int.h\0" as *const u8
                            as *const core::ffi::c_char,
                        1536 as u32,
                        (::core::mem::transmute::<[u8; 29], [core::ffi::c_char; 29]>(
                            *b"update_ext_partition_context\0",
                        ))
                        .as_ptr(),
                    );
                } else {
                };
                current_block_11 = 0;
            }
        }
        match current_block_11 {
            1 => {
                update_partition_context(xd, mi_row, mi_col, subsize, bsize);
            }
            _ => {}
        }
    }
}
#[inline]
unsafe extern "C-unwind" fn partition_plane_context(
    xd: *const MACROBLOCKD,
    mi_row: i32,
    mi_col: i32,
    bsize: BLOCK_SIZE,
) -> i32 {
    let above_ctx: *const PARTITION_CONTEXT =
        ((*xd).above_partition_context).offset(mi_col as isize);
    let left_ctx: *const PARTITION_CONTEXT = ((*xd).left_partition_context)
        .as_ptr()
        .offset((mi_row & MAX_MIB_MASK) as isize);
    let bsl: i32 = mi_size_wide_log2[bsize as usize] as i32
        - mi_size_wide_log2[BLOCK_8X8 as i32 as usize] as i32;
    let above: i32 = *above_ctx as i32 >> bsl & 1;
    let left: i32 = *left_ctx as i32 >> bsl & 1;
    if cfg!(debug_assertions) as i32 != 0
        && !(mi_size_wide_log2[bsize as usize] as i32 == mi_size_high_log2[bsize as usize] as i32)
    {
        crate::platform::ferrisma_assert_fail(
            b"mi_size_wide_log2[bsize] == mi_size_high_log2[bsize]\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/common/av1_common_int.h\0" as *const u8 as *const core::ffi::c_char,
            1550 as u32,
            (::core::mem::transmute::<[u8; 24], [core::ffi::c_char; 24]>(
                *b"partition_plane_context\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(bsl >= 0) {
        crate::platform::ferrisma_assert_fail(
            b"bsl >= 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/av1_common_int.h\0" as *const u8 as *const core::ffi::c_char,
            1551 as u32,
            (::core::mem::transmute::<[u8; 24], [core::ffi::c_char; 24]>(
                *b"partition_plane_context\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    return left * 2 + above + bsl * PARTITION_PLOFFSET;
}
#[inline]
extern "C-unwind" fn partition_cdf_length(bsize: BLOCK_SIZE) -> i32 {
    if bsize as i32 <= BLOCK_8X8 as i32 {
        return PARTITION_TYPES as i32;
    } else if bsize as i32 == BLOCK_128X128 as i32 {
        return EXT_PARTITION_TYPES as i32 - 2;
    } else {
        return EXT_PARTITION_TYPES as i32;
    };
}
#[inline]
unsafe extern "C-unwind" fn max_block_wide(
    xd: *const MACROBLOCKD,
    bsize: BLOCK_SIZE,
    plane: i32,
) -> i32 {
    if cfg!(debug_assertions) as i32 != 0 && !((bsize as i32) < BLOCK_SIZES_ALL as i32) {
        crate::platform::ferrisma_assert_fail(
            b"bsize < BLOCK_SIZES_ALL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/av1_common_int.h\0" as *const u8 as *const core::ffi::c_char,
            1569 as u32,
            (::core::mem::transmute::<[u8; 15], [core::ffi::c_char; 15]>(*b"max_block_wide\0"))
                .as_ptr(),
        );
    } else {
    };
    let mut max_blocks_wide: i32 = block_size_wide[bsize as usize] as i32;
    if (*xd).mb_to_right_edge < 0 {
        let pd: *const macroblockd_plane =
            &*((*xd).plane).as_ptr().offset(plane as isize) as *const macroblockd_plane;
        max_blocks_wide += (*xd).mb_to_right_edge >> 3 + (*pd).subsampling_x;
    }
    return max_blocks_wide >> MI_SIZE_LOG2;
}
#[inline]
unsafe extern "C-unwind" fn max_block_high(
    xd: *const MACROBLOCKD,
    bsize: BLOCK_SIZE,
    plane: i32,
) -> i32 {
    let mut max_blocks_high: i32 = block_size_high[bsize as usize] as i32;
    if (*xd).mb_to_bottom_edge < 0 {
        let pd: *const macroblockd_plane =
            &*((*xd).plane).as_ptr().offset(plane as isize) as *const macroblockd_plane;
        max_blocks_high += (*xd).mb_to_bottom_edge >> 3 + (*pd).subsampling_y;
    }
    return max_blocks_high >> MI_SIZE_LOG2;
}
#[inline]
unsafe extern "C-unwind" fn av1_zero_above_context(
    cm: *mut AV1_COMMON,
    xd: *const MACROBLOCKD,
    mi_col_start: i32,
    mi_col_end: i32,
    tile_row: i32,
) {
    let seq_params: *const SequenceHeader = (*cm).seq_params;
    let num_planes: i32 = av1_num_planes(cm) as i32;
    let width: i32 = mi_col_end - mi_col_start;
    let aligned_width: i32 = width + ((1 << (*seq_params).mib_size_log2) - 1)
        & !((1 << (*seq_params).mib_size_log2) - 1);
    let offset_y: i32 = mi_col_start;
    let width_y: i32 = aligned_width;
    let offset_uv: i32 = offset_y >> (*seq_params).subsampling_x;
    let width_uv: i32 = width_y >> (*seq_params).subsampling_x;
    let above_contexts: *mut CommonContexts = &raw mut (*cm).above_contexts;
    memset(
        (*((*above_contexts).entropy[0]).offset(tile_row as isize)).offset(offset_y as isize)
            as *mut core::ffi::c_void,
        0,
        (width_y as usize).wrapping_mul(::core::mem::size_of::<ENTROPY_CONTEXT>() as usize),
    );
    if num_planes > 1 {
        if !(*((*above_contexts).entropy[1]).offset(tile_row as isize)).is_null()
            && !(*((*above_contexts).entropy[2]).offset(tile_row as isize)).is_null()
        {
            memset(
                (*((*above_contexts).entropy[1]).offset(tile_row as isize))
                    .offset(offset_uv as isize) as *mut core::ffi::c_void,
                0,
                (width_uv as usize)
                    .wrapping_mul(::core::mem::size_of::<ENTROPY_CONTEXT>() as usize),
            );
            memset(
                (*((*above_contexts).entropy[2]).offset(tile_row as isize))
                    .offset(offset_uv as isize) as *mut core::ffi::c_void,
                0,
                (width_uv as usize)
                    .wrapping_mul(::core::mem::size_of::<ENTROPY_CONTEXT>() as usize),
            );
        } else {
            aom_internal_error(
                (*xd).error_info as *mut aom_internal_error_info,
                AOM_CODEC_CORRUPT_FRAME,
                b"Invalid value of planes\0" as *const u8 as *const core::ffi::c_char,
            );
        }
    }
    memset(
        (*((*above_contexts).partition).offset(tile_row as isize)).offset(mi_col_start as isize)
            as *mut core::ffi::c_void,
        0,
        (aligned_width as usize).wrapping_mul(::core::mem::size_of::<PARTITION_CONTEXT>() as usize),
    );
    memset(
        (*((*above_contexts).txfm).offset(tile_row as isize)).offset(mi_col_start as isize)
            as *mut core::ffi::c_void,
        tx_size_wide[TX_SIZES_LARGEST as i32 as usize],
        (aligned_width as usize).wrapping_mul(::core::mem::size_of::<TXFM_CONTEXT>() as usize),
    );
}
#[inline]
unsafe extern "C-unwind" fn av1_zero_left_context(xd: *mut MACROBLOCKD) {
    memset(
        &raw mut (*xd).left_entropy_context as *mut [[ENTROPY_CONTEXT; 32]; 3]
            as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<[[ENTROPY_CONTEXT; 32]; 3]>() as usize,
    );
    memset(
        &raw mut (*xd).left_partition_context as *mut [PARTITION_CONTEXT; 32]
            as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<[PARTITION_CONTEXT; 32]>() as usize,
    );
    memset(
        ((*xd).left_txfm_context_buffer).as_mut_ptr() as *mut core::ffi::c_void,
        tx_size_high[TX_SIZES_LARGEST as i32 as usize],
        ::core::mem::size_of::<[TXFM_CONTEXT; 32]>() as usize,
    );
}
#[inline]
unsafe extern "C-unwind" fn set_txfm_ctx(txfm_ctx: *mut TXFM_CONTEXT, txs: u8, len: i32) {
    let mut i: i32 = 0;
    i = 0;
    while i < len {
        *txfm_ctx.offset(i as isize) = txs as TXFM_CONTEXT;
        i += 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn set_txfm_ctxs(
    tx_size: TX_SIZE,
    n4_w: i32,
    n4_h: i32,
    skip: i32,
    xd: *const MACROBLOCKD,
) {
    let mut bw: u8 = tx_size_wide[tx_size as usize] as u8;
    let mut bh: u8 = tx_size_high[tx_size as usize] as u8;
    if skip != 0 {
        bw = (n4_w * MI_SIZE) as u8;
        bh = (n4_h * MI_SIZE) as u8;
    }
    set_txfm_ctx((*xd).above_txfm_context, bw, n4_w);
    set_txfm_ctx((*xd).left_txfm_context, bh, n4_h);
}
#[inline]
unsafe extern "C-unwind" fn get_mi_grid_idx(
    mi_params: *const CommonModeInfoParams,
    mi_row: i32,
    mi_col: i32,
) -> i32 {
    return mi_row * (*mi_params).mi_stride + mi_col;
}
#[inline]
unsafe extern "C-unwind" fn txfm_partition_update(
    above_ctx: *mut TXFM_CONTEXT,
    left_ctx: *mut TXFM_CONTEXT,
    tx_size: TX_SIZE,
    txb_size: TX_SIZE,
) {
    let bsize: BLOCK_SIZE = txsize_to_bsize[txb_size as usize];
    let bh: i32 = mi_size_high[bsize as usize] as i32;
    let bw: i32 = mi_size_wide[bsize as usize] as i32;
    let txw: u8 = tx_size_wide[tx_size as usize] as u8;
    let txh: u8 = tx_size_high[tx_size as usize] as u8;
    let mut i: i32 = 0;
    i = 0;
    while i < bh {
        *left_ctx.offset(i as isize) = txh as TXFM_CONTEXT;
        i += 1;
    }
    i = 0;
    while i < bw {
        *above_ctx.offset(i as isize) = txw as TXFM_CONTEXT;
        i += 1;
    }
}
#[inline]
extern "C-unwind" fn get_sqr_tx_size(tx_dim: i32) -> TX_SIZE {
    match tx_dim {
        128 | 64 => return TX_64X64 as i32 as TX_SIZE,
        32 => return TX_32X32 as i32 as TX_SIZE,
        16 => return TX_16X16 as i32 as TX_SIZE,
        8 => return TX_8X8 as i32 as TX_SIZE,
        _ => return TX_4X4 as i32 as TX_SIZE,
    };
}
#[inline]
unsafe extern "C-unwind" fn txfm_partition_context(
    above_ctx: *const TXFM_CONTEXT,
    left_ctx: *const TXFM_CONTEXT,
    bsize: BLOCK_SIZE,
    tx_size: TX_SIZE,
) -> i32 {
    let txw: u8 = tx_size_wide[tx_size as usize] as u8;
    let txh: u8 = tx_size_high[tx_size as usize] as u8;
    let above: i32 = ((*above_ctx as i32) < txw as i32) as i32;
    let left: i32 = ((*left_ctx as i32) < txh as i32) as i32;
    let mut category: i32 = (TX_SIZES as i32 - TX_8X8 as i32) * 6 - 3;
    if tx_size as i32 <= TX_4X4 as i32 {
        return 0;
    }
    let max_tx_size: TX_SIZE = get_sqr_tx_size(
        if block_size_wide[bsize as usize] as i32 > block_size_high[bsize as usize] as i32 {
            block_size_wide[bsize as usize] as i32
        } else {
            block_size_high[bsize as usize] as i32
        },
    );
    if max_tx_size as i32 >= TX_8X8 as i32 {
        category = (txsize_sqr_up_map[tx_size as usize] as i32 != max_tx_size as i32
            && max_tx_size as i32 > TX_8X8 as i32) as i32
            + (TX_SIZES as i32 - 1 - max_tx_size as i32) * 2;
    }
    if cfg!(debug_assertions) as i32 != 0
        && !(category != (TX_SIZES as i32 - TX_8X8 as i32) * 6 - 3)
    {
        crate::platform::ferrisma_assert_fail(
            b"category != TXFM_PARTITION_CONTEXTS\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/av1_common_int.h\0" as *const u8 as *const core::ffi::c_char,
            1769 as u32,
            (::core::mem::transmute::<[u8; 23], [core::ffi::c_char; 23]>(
                *b"txfm_partition_context\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    return category * 3 + above + left;
}
#[inline]
unsafe extern "C-unwind" fn get_partition(
    cm: *const AV1_COMMON,
    mi_row: i32,
    mi_col: i32,
    bsize: BLOCK_SIZE,
) -> PARTITION_TYPE {
    let mi_params: *const CommonModeInfoParams = &(*cm).mi_params;
    if mi_row >= (*mi_params).mi_rows || mi_col >= (*mi_params).mi_cols {
        return PARTITION_INVALID as i32 as PARTITION_TYPE;
    }
    let offset: i32 = mi_row * (*mi_params).mi_stride + mi_col;
    let mi: *mut *mut MB_MODE_INFO = ((*mi_params).mi_grid_base).offset(offset as isize);
    let subsize: BLOCK_SIZE = (**mi.offset(0)).bsize;
    if cfg!(debug_assertions) as i32 != 0 && !((bsize as i32) < BLOCK_SIZES_ALL as i32) {
        crate::platform::ferrisma_assert_fail(
            b"bsize < BLOCK_SIZES_ALL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/av1_common_int.h\0" as *const u8 as *const core::ffi::c_char,
            1786 as u32,
            (::core::mem::transmute::<[u8; 14], [core::ffi::c_char; 14]>(*b"get_partition\0"))
                .as_ptr(),
        );
    } else {
    };
    if subsize as i32 == bsize as i32 {
        return PARTITION_NONE as i32 as PARTITION_TYPE;
    }
    let bhigh: i32 = mi_size_high[bsize as usize] as i32;
    let bwide: i32 = mi_size_wide[bsize as usize] as i32;
    let sshigh: i32 = mi_size_high[subsize as usize] as i32;
    let sswide: i32 = mi_size_wide[subsize as usize] as i32;
    if bsize as i32 > BLOCK_8X8 as i32
        && (mi_row + bwide / 2) < (*mi_params).mi_rows
        && (mi_col + bhigh / 2) < (*mi_params).mi_cols
    {
        let mbmi_right: *const MB_MODE_INFO = *mi.offset((bwide / 2) as isize);
        let mbmi_below: *const MB_MODE_INFO =
            *mi.offset((bhigh / 2 * (*mi_params).mi_stride) as isize);
        if sswide == bwide {
            if sshigh * 4 == bhigh {
                return PARTITION_HORZ_4 as i32 as PARTITION_TYPE;
            }
            if cfg!(debug_assertions) as i32 != 0 && !(sshigh * 2 == bhigh) {
                crate::platform::ferrisma_assert_fail(
                    b"sshigh * 2 == bhigh\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/common/av1_common_int.h\0" as *const u8
                        as *const core::ffi::c_char,
                    1807 as u32,
                    (::core::mem::transmute::<[u8; 14], [core::ffi::c_char; 14]>(
                        *b"get_partition\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            if (*mbmi_below).bsize as i32 == subsize as i32 {
                return PARTITION_HORZ as i32 as PARTITION_TYPE;
            } else {
                return PARTITION_HORZ_B as i32 as PARTITION_TYPE;
            }
        } else if sshigh == bhigh {
            if sswide * 4 == bwide {
                return PARTITION_VERT_4 as i32 as PARTITION_TYPE;
            }
            if cfg!(debug_assertions) as i32 != 0 && !(sswide * 2 == bwide) {
                crate::platform::ferrisma_assert_fail(
                    b"sswide * 2 == bwide\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/common/av1_common_int.h\0" as *const u8
                        as *const core::ffi::c_char,
                    1818 as u32,
                    (::core::mem::transmute::<[u8; 14], [core::ffi::c_char; 14]>(
                        *b"get_partition\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            if (*mbmi_right).bsize as i32 == subsize as i32 {
                return PARTITION_VERT as i32 as PARTITION_TYPE;
            } else {
                return PARTITION_VERT_B as i32 as PARTITION_TYPE;
            }
        } else {
            if sswide * 2 != bwide || sshigh * 2 != bhigh {
                return PARTITION_SPLIT as i32 as PARTITION_TYPE;
            }
            if mi_size_wide[(*mbmi_below).bsize as usize] as i32 == bwide {
                return PARTITION_HORZ_A as i32 as PARTITION_TYPE;
            }
            if mi_size_high[(*mbmi_right).bsize as usize] as i32 == bhigh {
                return PARTITION_VERT_A as i32 as PARTITION_TYPE;
            }
            return PARTITION_SPLIT as i32 as PARTITION_TYPE;
        }
    }
    let vert_split: i32 = (sswide < bwide) as i32;
    let horz_split: i32 = (sshigh < bhigh) as i32;
    let split_idx: i32 = vert_split << 1 | horz_split;
    if cfg!(debug_assertions) as i32 != 0 && !(split_idx != 0) {
        crate::platform::ferrisma_assert_fail(
            b"split_idx != 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/av1_common_int.h\0" as *const u8 as *const core::ffi::c_char,
            1843 as u32,
            (::core::mem::transmute::<[u8; 14], [core::ffi::c_char; 14]>(*b"get_partition\0"))
                .as_ptr(),
        );
    } else {
    };
    static base_partitions: [PARTITION_TYPE; 4] = [
        PARTITION_INVALID as i32 as PARTITION_TYPE,
        PARTITION_HORZ as i32 as PARTITION_TYPE,
        PARTITION_VERT as i32 as PARTITION_TYPE,
        PARTITION_SPLIT as i32 as PARTITION_TYPE,
    ];
    return base_partitions[split_idx as usize];
}
#[inline]
extern "C-unwind" fn is_valid_seq_level_idx(seq_level_idx: AV1_LEVEL) -> i32 {
    return (seq_level_idx as i32 == SEQ_LEVEL_MAX as i32
        || (seq_level_idx as i32) < SEQ_LEVELS as i32
            && seq_level_idx as i32 != SEQ_LEVEL_2_2 as i32
            && seq_level_idx as i32 != SEQ_LEVEL_2_3 as i32
            && seq_level_idx as i32 != SEQ_LEVEL_3_2 as i32
            && seq_level_idx as i32 != SEQ_LEVEL_3_3 as i32
            && seq_level_idx as i32 != SEQ_LEVEL_4_2 as i32
            && seq_level_idx as i32 != SEQ_LEVEL_4_3 as i32
            && seq_level_idx as i32 != SEQ_LEVEL_7_0 as i32
            && seq_level_idx as i32 != SEQ_LEVEL_7_1 as i32
            && seq_level_idx as i32 != SEQ_LEVEL_7_2 as i32
            && seq_level_idx as i32 != SEQ_LEVEL_7_3 as i32
            && seq_level_idx as i32 != SEQ_LEVEL_8_0 as i32
            && seq_level_idx as i32 != SEQ_LEVEL_8_1 as i32
            && seq_level_idx as i32 != SEQ_LEVEL_8_2 as i32
            && seq_level_idx as i32 != SEQ_LEVEL_8_3 as i32) as i32;
}
#[inline]
unsafe extern "C-unwind" fn is_cfl_allowed(xd: *const MACROBLOCKD) -> CFL_ALLOWED_TYPE {
    let mbmi: *const MB_MODE_INFO = *((*xd).mi).offset(0);
    let bsize: BLOCK_SIZE = (*mbmi).bsize;
    if cfg!(debug_assertions) as i32 != 0 && !((bsize as i32) < BLOCK_SIZES_ALL as i32) {
        crate::platform::ferrisma_assert_fail(
            b"bsize < BLOCK_SIZES_ALL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/cfl.h\0" as *const u8 as *const core::ffi::c_char,
            22 as u32,
            (::core::mem::transmute::<[u8; 15], [core::ffi::c_char; 15]>(*b"is_cfl_allowed\0"))
                .as_ptr(),
        );
    } else {
    };
    if (*xd).lossless[(*mbmi).segment_id() as usize] != 0 {
        let ssx: i32 = (*xd).plane[AOM_PLANE_U as usize].subsampling_x;
        let ssy: i32 = (*xd).plane[AOM_PLANE_U as usize].subsampling_y;
        let plane_bsize: i32 = get_plane_block_size(bsize, ssx, ssy) as i32;
        return (plane_bsize == BLOCK_4X4 as i32) as i32 as CFL_ALLOWED_TYPE;
    }
    return (block_size_wide[bsize as usize] as i32 <= 32
        && block_size_high[bsize as usize] as i32 <= 32) as i32 as CFL_ALLOWED_TYPE;
}
#[inline]
unsafe extern "C-unwind" fn get_relative_dist(oh: *const OrderHintInfo, a: i32, b: i32) -> i32 {
    if (*oh).enable_order_hint == 0 {
        return 0;
    }
    let bits: i32 = (*oh).order_hint_bits_minus_1 + 1;
    if cfg!(debug_assertions) as i32 != 0 && !(bits >= 1) {
        crate::platform::ferrisma_assert_fail(
            b"bits >= 1\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/mvref_common.h\0" as *const u8 as *const core::ffi::c_char,
            42 as u32,
            (::core::mem::transmute::<[u8; 18], [core::ffi::c_char; 18]>(*b"get_relative_dist\0"))
                .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(a >= 0 && a < 1 << bits) {
        crate::platform::ferrisma_assert_fail(
            b"a >= 0 && a < (1 << bits)\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/mvref_common.h\0" as *const u8 as *const core::ffi::c_char,
            43 as u32,
            (::core::mem::transmute::<[u8; 18], [core::ffi::c_char; 18]>(*b"get_relative_dist\0"))
                .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(b >= 0 && b < 1 << bits) {
        crate::platform::ferrisma_assert_fail(
            b"b >= 0 && b < (1 << bits)\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/mvref_common.h\0" as *const u8 as *const core::ffi::c_char,
            44 as u32,
            (::core::mem::transmute::<[u8; 18], [core::ffi::c_char; 18]>(*b"get_relative_dist\0"))
                .as_ptr(),
        );
    } else {
    };
    let mut diff: i32 = a - b;
    let m: i32 = 1 << bits - 1;
    diff = (diff & m - 1) - (diff & m);
    return diff;
}
#[inline]
unsafe extern "C-unwind" fn get_uni_comp_ref_idx(rf: *const MV_REFERENCE_FRAME) -> i8 {
    if *rf.offset(1) as i32 <= INTRA_FRAME as i32 {
        return -1 as i8;
    }
    if (*rf.offset(0) as i32) < BWDREF_FRAME as i32 && *rf.offset(1) as i32 >= BWDREF_FRAME as i32 {
        return -1 as i8;
    }
    let mut ref_idx: i8 = 0 as i8;
    while (ref_idx as i32) < TOTAL_UNIDIR_COMP_REFS as i32 {
        if *rf.offset(0) as i32 == comp_ref0(ref_idx as i32) as i32
            && *rf.offset(1) as i32 == comp_ref1(ref_idx as i32) as i32
        {
            return ref_idx;
        }
        ref_idx += 1;
    }
    return -1 as i8;
}
#[inline]
unsafe extern "C-unwind" fn av1_ref_frame_type(rf: *const MV_REFERENCE_FRAME) -> i8 {
    if *rf.offset(1) as i32 > INTRA_FRAME as i32 {
        let uni_comp_ref_idx: i8 = get_uni_comp_ref_idx(rf) as i8;
        if uni_comp_ref_idx as i32 >= 0 {
            if cfg!(debug_assertions) as i32 != 0
                && !((REF_FRAMES as i32
                    + FWD_REFS as i32 * BWD_REFS as i32
                    + uni_comp_ref_idx as i32)
                    < REF_FRAMES as i32
                        + (FWD_REFS as i32 * BWD_REFS as i32 + TOTAL_UNIDIR_COMP_REFS as i32))
            {
                crate::platform::ferrisma_assert_fail(
                    b"(REF_FRAMES + FWD_REFS * BWD_REFS + uni_comp_ref_idx) < MODE_CTX_REF_FRAMES\0"
                        as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/common/mvref_common.h\0" as *const u8
                        as *const core::ffi::c_char,
                    118 as u32,
                    (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(
                        *b"av1_ref_frame_type\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            return (REF_FRAMES as i32 + FWD_REFS as i32 * BWD_REFS as i32 + uni_comp_ref_idx as i32)
                as i8;
        } else {
            return (REF_FRAMES as i32
                + (*rf.offset(0) as i32 - LAST_FRAME as i32)
                + (*rf.offset(1) as i32 - BWDREF_FRAME as i32) * FWD_REFS as i32)
                as i8;
        }
    }
    return *rf.offset(0);
}
static compound_mode_ctx_map: [[u16; 5]; 3] = [[0, 1, 1, 1, 1], [1, 2, 3, 4, 4], [4, 4, 5, 6, 7]];
#[inline]
unsafe extern "C-unwind" fn av1_drl_ctx(ref_mv_weight: *const u16, ref_idx: i32) -> u8 {
    if *ref_mv_weight.offset(ref_idx as isize) as i32 >= REF_CAT_LEVEL
        && *ref_mv_weight.offset((ref_idx + 1) as isize) as i32 >= REF_CAT_LEVEL
    {
        return 0 as u8;
    }
    if *ref_mv_weight.offset(ref_idx as isize) as i32 >= REF_CAT_LEVEL
        && (*ref_mv_weight.offset((ref_idx + 1) as isize) as i32) < REF_CAT_LEVEL
    {
        return 1 as u8;
    }
    if (*ref_mv_weight.offset(ref_idx as isize) as i32) < REF_CAT_LEVEL
        && (*ref_mv_weight.offset((ref_idx + 1) as isize) as i32) < REF_CAT_LEVEL
    {
        return 2 as u8;
    }
    return 0 as u8;
}
#[inline]
unsafe extern "C-unwind" fn av1_collect_neighbors_ref_counts(xd: *mut MACROBLOCKD) {
    memset(
        &raw mut (*xd).neighbors_ref_counts as *mut [u8; 8] as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<[u8; 8]>() as usize,
    );
    let ref_counts: *mut u8 = ((*xd).neighbors_ref_counts).as_mut_ptr();
    let above_mbmi: *const MB_MODE_INFO = (*xd).above_mbmi;
    let left_mbmi: *const MB_MODE_INFO = (*xd).left_mbmi;
    let above_in_image: i32 = (*xd).up_available as i32;
    let left_in_image: i32 = (*xd).left_available as i32;
    if above_in_image != 0 && is_inter_block(above_mbmi) != 0 {
        let fresh15 = &raw mut *ref_counts.offset((*above_mbmi).ref_frame[0] as isize);
        *fresh15 = (*fresh15).wrapping_add(1);
        if has_second_ref(above_mbmi) != 0 {
            let fresh16 = &raw mut *ref_counts.offset((*above_mbmi).ref_frame[1] as isize);
            *fresh16 = (*fresh16).wrapping_add(1);
        }
    }
    if left_in_image != 0 && is_inter_block(left_mbmi) != 0 {
        let fresh17 = &raw mut *ref_counts.offset((*left_mbmi).ref_frame[0] as isize);
        *fresh17 = (*fresh17).wrapping_add(1);
        if has_second_ref(left_mbmi) != 0 {
            let fresh18 = &raw mut *ref_counts.offset((*left_mbmi).ref_frame[1] as isize);
            *fresh18 = (*fresh18).wrapping_add(1);
        }
    }
}
#[inline]
unsafe extern "C-unwind" fn get_segment_id(
    mi_params: *const CommonModeInfoParams,
    segment_ids: *const u8,
    bsize: BLOCK_SIZE,
    mi_row: i32,
    mi_col: i32,
) -> u8 {
    let mi_offset: i32 = mi_row * (*mi_params).mi_cols + mi_col;
    let bw: i32 = mi_size_wide[bsize as usize] as i32;
    let bh: i32 = mi_size_high[bsize as usize] as i32;
    let xmis: i32 = if (*mi_params).mi_cols - mi_col < bw {
        (*mi_params).mi_cols - mi_col
    } else {
        bw
    };
    let ymis: i32 = if (*mi_params).mi_rows - mi_row < bh {
        (*mi_params).mi_rows - mi_row
    } else {
        bh
    };
    let seg_stride: i32 = (*mi_params).mi_cols;
    let mut segment_id: u8 = MAX_SEGMENTS as u8;
    let mut y: i32 = 0;
    while y < ymis {
        let mut x: i32 = 0;
        while x < xmis {
            segment_id = (if (segment_id as i32)
                < *segment_ids.offset((mi_offset + y * seg_stride + x) as isize) as i32
            {
                segment_id as i32
            } else {
                *segment_ids.offset((mi_offset + y * seg_stride + x) as isize) as i32
            }) as u8;
            x += 1;
        }
        y += 1;
    }
    if cfg!(debug_assertions) as i32 != 0 && !((segment_id as i32) < 8) {
        crate::platform::ferrisma_assert_fail(
            b"segment_id < MAX_SEGMENTS\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/pred_common.h\0" as *const u8 as *const core::ffi::c_char,
            44 as u32,
            (::core::mem::transmute::<[u8; 15], [core::ffi::c_char; 15]>(*b"get_segment_id\0"))
                .as_ptr(),
        );
    } else {
    };
    return segment_id;
}
#[inline]
unsafe extern "C-unwind" fn av1_get_spatial_seg_pred(
    cm: *const AV1_COMMON,
    xd: *const MACROBLOCKD,
    cdf_index: *mut i32,
    skip_over4x4: i32,
) -> u8 {
    let step_size: i32 = if skip_over4x4 != 0 { 2 } else { 1 };
    let mut prev_ul: u8 = (u8::MAX as i32) as u8;
    let mut prev_l: u8 = (u8::MAX as i32) as u8;
    let mut prev_u: u8 = (u8::MAX as i32) as u8;
    let mi_row: i32 = (*xd).mi_row;
    let mi_col: i32 = (*xd).mi_col;
    let mi_params: *const CommonModeInfoParams = &(*cm).mi_params;
    let seg_map: *const u8 = (*(*cm).cur_frame).seg_map;
    if (*xd).up_available as i32 != 0 && (*xd).left_available as i32 != 0 {
        prev_ul = get_segment_id(
            mi_params,
            seg_map,
            BLOCK_4X4,
            mi_row - step_size,
            mi_col - step_size,
        );
    }
    if (*xd).up_available {
        prev_u = get_segment_id(
            mi_params,
            seg_map,
            BLOCK_4X4,
            mi_row - step_size,
            mi_col - 0,
        );
    }
    if (*xd).left_available {
        prev_l = get_segment_id(
            mi_params,
            seg_map,
            BLOCK_4X4,
            mi_row - 0,
            mi_col - step_size,
        );
    }
    if cfg!(debug_assertions) as i32 != 0
        && !(!(prev_ul as i32 != 255) || prev_u as i32 != 255 && prev_l as i32 != 255)
    {
        crate::platform::ferrisma_assert_fail(
            b"IMPLIES(prev_ul != UINT8_MAX, prev_u != UINT8_MAX && prev_l != UINT8_MAX)\0"
                as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/pred_common.h\0" as *const u8 as *const core::ffi::c_char,
            73 as u32,
            (::core::mem::transmute::<[u8; 25], [core::ffi::c_char; 25]>(
                *b"av1_get_spatial_seg_pred\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if prev_ul as i32 == (u8::MAX as i32) {
        *cdf_index = 0;
    } else if prev_ul as i32 == prev_u as i32 && prev_ul as i32 == prev_l as i32 {
        *cdf_index = 2;
    } else if prev_ul as i32 == prev_u as i32
        || prev_ul as i32 == prev_l as i32
        || prev_u as i32 == prev_l as i32
    {
        *cdf_index = 1;
    } else {
        *cdf_index = 0;
    }
    if prev_u as i32 == (u8::MAX as i32) {
        return (if prev_l as i32 == (u8::MAX as i32) {
            0
        } else {
            prev_l as i32
        }) as u8;
    }
    if prev_l as i32 == (u8::MAX as i32) {
        return prev_u;
    }
    return (if prev_ul as i32 == prev_u as i32 {
        prev_u as i32
    } else {
        prev_l as i32
    }) as u8;
}
#[inline]
unsafe extern "C-unwind" fn av1_get_pred_context_seg_id(xd: *const MACROBLOCKD) -> u8 {
    let above_mi: *const MB_MODE_INFO = (*xd).above_mbmi;
    let left_mi: *const MB_MODE_INFO = (*xd).left_mbmi;
    let above_sip: i32 = if !above_mi.is_null() {
        (*above_mi).seg_id_predicted() as i32
    } else {
        0
    };
    let left_sip: i32 = if !left_mi.is_null() {
        (*left_mi).seg_id_predicted() as i32
    } else {
        0
    };
    return (above_sip + left_sip) as u8;
}
#[inline]
unsafe extern "C-unwind" fn get_comp_index_context(
    cm: *const AV1_COMMON,
    xd: *const MACROBLOCKD,
) -> i32 {
    let mbmi: *mut MB_MODE_INFO = *((*xd).mi).offset(0);
    let bck_buf: *const RefCntBuffer = get_ref_frame_buf(cm, (*mbmi).ref_frame[0]);
    let fwd_buf: *const RefCntBuffer = get_ref_frame_buf(cm, (*mbmi).ref_frame[1]);
    let mut bck_frame_index: i32 = 0;
    let mut fwd_frame_index: i32 = 0;
    let cur_frame_index: i32 = (*(*cm).cur_frame).order_hint as i32;
    if !bck_buf.is_null() {
        bck_frame_index = (*bck_buf).order_hint as i32;
    }
    if !fwd_buf.is_null() {
        fwd_frame_index = (*fwd_buf).order_hint as i32;
    }
    let fwd: i32 = abs(get_relative_dist(
        &raw mut (*(*cm).seq_params).order_hint_info,
        fwd_frame_index,
        cur_frame_index,
    ));
    let bck: i32 = abs(get_relative_dist(
        &raw mut (*(*cm).seq_params).order_hint_info,
        cur_frame_index,
        bck_frame_index,
    ));
    let above_mi: *const MB_MODE_INFO = (*xd).above_mbmi;
    let left_mi: *const MB_MODE_INFO = (*xd).left_mbmi;
    let mut above_ctx: i32 = 0;
    let mut left_ctx: i32 = 0;
    let offset: i32 = (fwd == bck) as i32;
    if !above_mi.is_null() {
        if has_second_ref(above_mi) != 0 {
            above_ctx = (*above_mi).compound_idx() as i32;
        } else if (*above_mi).ref_frame[0] as i32 == ALTREF_FRAME as i32 {
            above_ctx = 1;
        }
    }
    if !left_mi.is_null() {
        if has_second_ref(left_mi) != 0 {
            left_ctx = (*left_mi).compound_idx() as i32;
        } else if (*left_mi).ref_frame[0] as i32 == ALTREF_FRAME as i32 {
            left_ctx = 1;
        }
    }
    return above_ctx + left_ctx + 3 * offset;
}
#[inline]
unsafe extern "C-unwind" fn get_comp_group_idx_context(xd: *const MACROBLOCKD) -> i32 {
    let above_mi: *const MB_MODE_INFO = (*xd).above_mbmi;
    let left_mi: *const MB_MODE_INFO = (*xd).left_mbmi;
    let mut above_ctx: i32 = 0;
    let mut left_ctx: i32 = 0;
    if !above_mi.is_null() {
        if has_second_ref(above_mi) != 0 {
            above_ctx = (*above_mi).comp_group_idx() as i32;
        } else if (*above_mi).ref_frame[0] as i32 == ALTREF_FRAME as i32 {
            above_ctx = 3;
        }
    }
    if !left_mi.is_null() {
        if has_second_ref(left_mi) != 0 {
            left_ctx = (*left_mi).comp_group_idx() as i32;
        } else if (*left_mi).ref_frame[0] as i32 == ALTREF_FRAME as i32 {
            left_ctx = 3;
        }
    }
    return if 5 < above_ctx + left_ctx {
        5
    } else {
        above_ctx + left_ctx
    };
}
#[inline]
unsafe extern "C-unwind" fn av1_get_pred_cdf_seg_id(
    segp: *mut segmentation_probs,
    xd: *const MACROBLOCKD,
) -> *mut aom_cdf_prob {
    return ((*segp).pred_cdf[av1_get_pred_context_seg_id(xd) as usize]).as_mut_ptr();
}
#[inline]
unsafe extern "C-unwind" fn av1_get_skip_mode_context(xd: *const MACROBLOCKD) -> i32 {
    let above_mi: *const MB_MODE_INFO = (*xd).above_mbmi;
    let left_mi: *const MB_MODE_INFO = (*xd).left_mbmi;
    let above_skip_mode: i32 = if !above_mi.is_null() {
        (*above_mi).skip_mode() as i32
    } else {
        0
    };
    let left_skip_mode: i32 = if !left_mi.is_null() {
        (*left_mi).skip_mode() as i32
    } else {
        0
    };
    return above_skip_mode + left_skip_mode;
}
#[inline]
unsafe extern "C-unwind" fn av1_get_skip_txfm_context(xd: *const MACROBLOCKD) -> i32 {
    let above_mi: *const MB_MODE_INFO = (*xd).above_mbmi;
    let left_mi: *const MB_MODE_INFO = (*xd).left_mbmi;
    let above_skip_txfm: i32 = if !above_mi.is_null() {
        (*above_mi).skip_txfm as i32
    } else {
        0
    };
    let left_skip_txfm: i32 = if !left_mi.is_null() {
        (*left_mi).skip_txfm as i32
    } else {
        0
    };
    return above_skip_txfm + left_skip_txfm;
}
#[inline]
unsafe extern "C-unwind" fn av1_get_palette_bsize_ctx(bsize: BLOCK_SIZE) -> i32 {
    if cfg!(debug_assertions) as i32 != 0 && !((bsize as i32) < BLOCK_SIZES_ALL as i32) {
        crate::platform::ferrisma_assert_fail(
            b"bsize < BLOCK_SIZES_ALL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/pred_common.h\0" as *const u8 as *const core::ffi::c_char,
            193 as u32,
            (::core::mem::transmute::<[u8; 26], [core::ffi::c_char; 26]>(
                *b"av1_get_palette_bsize_ctx\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    return num_pels_log2_lookup[bsize as usize] as i32
        - num_pels_log2_lookup[BLOCK_8X8 as i32 as usize] as i32;
}
#[inline]
unsafe extern "C-unwind" fn av1_get_palette_mode_ctx(xd: *const MACROBLOCKD) -> i32 {
    let above_mi: *const MB_MODE_INFO = (*xd).above_mbmi;
    let left_mi: *const MB_MODE_INFO = (*xd).left_mbmi;
    let mut ctx: i32 = 0;
    if !above_mi.is_null() {
        ctx += ((*above_mi).palette_mode_info.palette_size[0] as i32 > 0) as i32;
    }
    if !left_mi.is_null() {
        ctx += ((*left_mi).palette_mode_info.palette_size[0] as i32 > 0) as i32;
    }
    return ctx;
}
#[inline]
unsafe extern "C-unwind" fn av1_get_reference_mode_cdf(
    xd: *const MACROBLOCKD,
) -> *mut aom_cdf_prob {
    return ((*(*xd).tile_ctx).comp_inter_cdf[av1_get_reference_mode_context(xd) as usize])
        .as_mut_ptr();
}
#[inline]
unsafe extern "C-unwind" fn av1_get_comp_reference_type_cdf(
    xd: *const MACROBLOCKD,
) -> *mut aom_cdf_prob {
    let pred_context: i32 = av1_get_comp_reference_type_context(xd) as i32;
    return ((*(*xd).tile_ctx).comp_ref_type_cdf[pred_context as usize]).as_mut_ptr();
}
#[inline]
unsafe extern "C-unwind" fn av1_get_pred_cdf_uni_comp_ref_p(
    xd: *const MACROBLOCKD,
) -> *mut aom_cdf_prob {
    let pred_context: i32 = av1_get_pred_context_uni_comp_ref_p(xd) as i32;
    return ((*(*xd).tile_ctx).uni_comp_ref_cdf[pred_context as usize][0]).as_mut_ptr();
}
#[inline]
unsafe extern "C-unwind" fn av1_get_pred_cdf_uni_comp_ref_p1(
    xd: *const MACROBLOCKD,
) -> *mut aom_cdf_prob {
    let pred_context: i32 = av1_get_pred_context_uni_comp_ref_p1(xd) as i32;
    return ((*(*xd).tile_ctx).uni_comp_ref_cdf[pred_context as usize][1]).as_mut_ptr();
}
#[inline]
unsafe extern "C-unwind" fn av1_get_pred_cdf_uni_comp_ref_p2(
    xd: *const MACROBLOCKD,
) -> *mut aom_cdf_prob {
    let pred_context: i32 = av1_get_pred_context_uni_comp_ref_p2(xd) as i32;
    return ((*(*xd).tile_ctx).uni_comp_ref_cdf[pred_context as usize][2]).as_mut_ptr();
}
#[inline]
unsafe extern "C-unwind" fn av1_get_pred_cdf_comp_ref_p(
    xd: *const MACROBLOCKD,
) -> *mut aom_cdf_prob {
    let pred_context: i32 = av1_get_pred_context_comp_ref_p(xd) as i32;
    return ((*(*xd).tile_ctx).comp_ref_cdf[pred_context as usize][0]).as_mut_ptr();
}
#[inline]
unsafe extern "C-unwind" fn av1_get_pred_cdf_comp_ref_p1(
    xd: *const MACROBLOCKD,
) -> *mut aom_cdf_prob {
    let pred_context: i32 = av1_get_pred_context_comp_ref_p1(xd) as i32;
    return ((*(*xd).tile_ctx).comp_ref_cdf[pred_context as usize][1]).as_mut_ptr();
}
#[inline]
unsafe extern "C-unwind" fn av1_get_pred_cdf_comp_ref_p2(
    xd: *const MACROBLOCKD,
) -> *mut aom_cdf_prob {
    let pred_context: i32 = av1_get_pred_context_comp_ref_p2(xd) as i32;
    return ((*(*xd).tile_ctx).comp_ref_cdf[pred_context as usize][2]).as_mut_ptr();
}
#[inline]
unsafe extern "C-unwind" fn av1_get_pred_cdf_comp_bwdref_p(
    xd: *const MACROBLOCKD,
) -> *mut aom_cdf_prob {
    let pred_context: i32 = av1_get_pred_context_comp_bwdref_p(xd) as i32;
    return ((*(*xd).tile_ctx).comp_bwdref_cdf[pred_context as usize][0]).as_mut_ptr();
}
#[inline]
unsafe extern "C-unwind" fn av1_get_pred_cdf_comp_bwdref_p1(
    xd: *const MACROBLOCKD,
) -> *mut aom_cdf_prob {
    let pred_context: i32 = av1_get_pred_context_comp_bwdref_p1(xd) as i32;
    return ((*(*xd).tile_ctx).comp_bwdref_cdf[pred_context as usize][1]).as_mut_ptr();
}
#[inline]
unsafe extern "C-unwind" fn av1_get_pred_cdf_single_ref_p1(
    xd: *const MACROBLOCKD,
) -> *mut aom_cdf_prob {
    return ((*(*xd).tile_ctx).single_ref_cdf[av1_get_pred_context_single_ref_p1(xd) as usize][0])
        .as_mut_ptr();
}
#[inline]
unsafe extern "C-unwind" fn av1_get_pred_cdf_single_ref_p2(
    xd: *const MACROBLOCKD,
) -> *mut aom_cdf_prob {
    return ((*(*xd).tile_ctx).single_ref_cdf[av1_get_pred_context_single_ref_p2(xd) as usize][1])
        .as_mut_ptr();
}
#[inline]
unsafe extern "C-unwind" fn av1_get_pred_cdf_single_ref_p3(
    xd: *const MACROBLOCKD,
) -> *mut aom_cdf_prob {
    return ((*(*xd).tile_ctx).single_ref_cdf[av1_get_pred_context_single_ref_p3(xd) as usize][2])
        .as_mut_ptr();
}
#[inline]
unsafe extern "C-unwind" fn av1_get_pred_cdf_single_ref_p4(
    xd: *const MACROBLOCKD,
) -> *mut aom_cdf_prob {
    return ((*(*xd).tile_ctx).single_ref_cdf[av1_get_pred_context_single_ref_p4(xd) as usize][3])
        .as_mut_ptr();
}
#[inline]
unsafe extern "C-unwind" fn av1_get_pred_cdf_single_ref_p5(
    xd: *const MACROBLOCKD,
) -> *mut aom_cdf_prob {
    return ((*(*xd).tile_ctx).single_ref_cdf[av1_get_pred_context_single_ref_p5(xd) as usize][4])
        .as_mut_ptr();
}
#[inline]
unsafe extern "C-unwind" fn av1_get_pred_cdf_single_ref_p6(
    xd: *const MACROBLOCKD,
) -> *mut aom_cdf_prob {
    return ((*(*xd).tile_ctx).single_ref_cdf[av1_get_pred_context_single_ref_p6(xd) as usize][5])
        .as_mut_ptr();
}
#[inline]
unsafe extern "C-unwind" fn get_tx_size_context(xd: *const MACROBLOCKD) -> i32 {
    let mbmi: *const MB_MODE_INFO = *((*xd).mi).offset(0);
    let above_mbmi: *const MB_MODE_INFO = (*xd).above_mbmi;
    let left_mbmi: *const MB_MODE_INFO = (*xd).left_mbmi;
    let max_tx_size: TX_SIZE = max_txsize_rect_lookup[(*mbmi).bsize as usize];
    let max_tx_wide: i32 = tx_size_wide[max_tx_size as usize];
    let max_tx_high: i32 = tx_size_high[max_tx_size as usize];
    let has_above: i32 = (*xd).up_available as i32;
    let has_left: i32 = (*xd).left_available as i32;
    let mut above: i32 = (*((*xd).above_txfm_context).offset(0) as i32 >= max_tx_wide) as i32;
    let mut left: i32 = (*((*xd).left_txfm_context).offset(0) as i32 >= max_tx_high) as i32;
    if has_above != 0 {
        if is_inter_block(above_mbmi) != 0 {
            above = (block_size_wide[(*above_mbmi).bsize as usize] as i32 >= max_tx_wide) as i32;
        }
    }
    if has_left != 0 {
        if is_inter_block(left_mbmi) != 0 {
            left = (block_size_high[(*left_mbmi).bsize as usize] as i32 >= max_tx_high) as i32;
        }
    }
    if has_above != 0 && has_left != 0 {
        return above + left;
    } else if has_above != 0 {
        return above;
    } else if has_left != 0 {
        return left;
    } else {
        return 0;
    };
}
#[inline]
unsafe extern "C-unwind" fn is_interinter_compound_used(
    type_0: COMPOUND_TYPE,
    sb_type: BLOCK_SIZE,
) -> i32 {
    let comp_allowed: i32 = is_comp_ref_allowed(sb_type) as i32;
    match type_0 as i32 {
        0 | 1 | 3 => return comp_allowed,
        2 => {
            return (comp_allowed != 0 && av1_wedge_params_lookup[sb_type as usize].wedge_types > 0)
                as i32;
        }
        _ => {
            if cfg!(debug_assertions) as i32 != 0 && 0 == 0 {
                crate::platform::ferrisma_assert_fail(
                    b"0\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/common/reconinter.h\0" as *const u8
                        as *const core::ffi::c_char,
                    313 as u32,
                    (::core::mem::transmute::<[u8; 28], [core::ffi::c_char; 28]>(
                        *b"is_interinter_compound_used\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            return 0;
        }
    };
}
#[inline]
unsafe extern "C-unwind" fn is_any_masked_compound_used(sb_type: BLOCK_SIZE) -> i32 {
    let mut comp_type: COMPOUND_TYPE = 0;
    let mut i: i32 = 0;
    if is_comp_ref_allowed(sb_type) == 0 {
        return 0;
    }
    i = 0;
    while i < COMPOUND_TYPES as i32 {
        comp_type = i as COMPOUND_TYPE;
        if is_masked_compound_type(comp_type) != 0
            && is_interinter_compound_used(comp_type, sb_type) != 0
        {
            return 1;
        }
        i += 1;
    }
    return 0;
}
#[inline]
unsafe extern "C-unwind" fn av1_is_wedge_used(sb_type: BLOCK_SIZE) -> i32 {
    return (av1_wedge_params_lookup[sb_type as usize].wedge_types > 0) as i32;
}
#[inline]
unsafe extern "C-unwind" fn av1_is_interp_needed(xd: *const MACROBLOCKD) -> i32 {
    let mbmi: *const MB_MODE_INFO = *((*xd).mi).offset(0);
    if (*mbmi).skip_mode() != 0 {
        return 0;
    }
    if (*mbmi).motion_mode as i32 == WARPED_CAUSAL as i32 {
        return 0;
    }
    if is_nontrans_global_motion(xd, *((*xd).mi).offset(0)) != 0 {
        return 0;
    }
    return 1;
}
#[inline]
extern "C-unwind" fn av1_is_directional_mode(mode: PREDICTION_MODE) -> i32 {
    return (mode as i32 >= V_PRED as i32 && mode as i32 <= D67_PRED as i32) as i32;
}
#[inline]
extern "C-unwind" fn av1_use_angle_delta(bsize: BLOCK_SIZE) -> i32 {
    return (bsize as i32 >= BLOCK_8X8 as i32) as i32;
}
#[inline]
unsafe extern "C-unwind" fn av1_allow_intrabc(cm: *const AV1_COMMON) -> i32 {
    return (frame_is_intra_only(cm) != 0
        && (*cm).features.allow_screen_content_tools as i32 != 0
        && (*cm).features.allow_intrabc as i32 != 0) as i32;
}
#[inline]
unsafe extern "C-unwind" fn av1_filter_intra_allowed_bsize(
    cm: *const AV1_COMMON,
    bs: BLOCK_SIZE,
) -> i32 {
    if (*(*cm).seq_params).enable_filter_intra == 0 || bs as i32 == BLOCK_INVALID as i32 {
        return 0;
    }
    return (block_size_wide[bs as usize] as i32 <= 32 && block_size_high[bs as usize] as i32 <= 32)
        as i32;
}
#[inline]
unsafe extern "C-unwind" fn av1_filter_intra_allowed(
    cm: *const AV1_COMMON,
    mbmi: *const MB_MODE_INFO,
) -> i32 {
    return ((*mbmi).mode as i32 == DC_PRED as i32
        && (*mbmi).palette_mode_info.palette_size[0] as i32 == 0
        && av1_filter_intra_allowed_bsize(cm, (*mbmi).bsize) != 0) as i32;
}
#[inline]
unsafe extern "C-unwind" fn av1_superres_scaled(cm: *const AV1_COMMON) -> i32 {
    return ((*cm).width != (*cm).superres_upscaled_width) as i32;
}
#[inline]
extern "C-unwind" fn is_rect_tx_allowed_bsize(bsize: BLOCK_SIZE) -> i32 {
    static LUT: [core::ffi::c_char; 22] = [
        0 as core::ffi::c_char,
        1 as core::ffi::c_char,
        1 as core::ffi::c_char,
        0 as core::ffi::c_char,
        1 as core::ffi::c_char,
        1 as core::ffi::c_char,
        0 as core::ffi::c_char,
        1 as core::ffi::c_char,
        1 as core::ffi::c_char,
        0 as core::ffi::c_char,
        1 as core::ffi::c_char,
        1 as core::ffi::c_char,
        0 as core::ffi::c_char,
        0 as core::ffi::c_char,
        0 as core::ffi::c_char,
        0 as core::ffi::c_char,
        1 as core::ffi::c_char,
        1 as core::ffi::c_char,
        1 as core::ffi::c_char,
        1 as core::ffi::c_char,
        1 as core::ffi::c_char,
        1 as core::ffi::c_char,
    ];
    return LUT[bsize as usize] as i32;
}
#[inline]
unsafe extern "C-unwind" fn is_rect_tx_allowed(
    xd: *const MACROBLOCKD,
    mbmi: *const MB_MODE_INFO,
) -> i32 {
    return (is_rect_tx_allowed_bsize((*mbmi).bsize) != 0
        && (*xd).lossless[(*mbmi).segment_id() as usize] == 0) as i32;
}
#[inline]
unsafe extern "C-unwind" fn tx_size_to_depth(tx_size: TX_SIZE, bsize: BLOCK_SIZE) -> i32 {
    let mut ctx_size: TX_SIZE = max_txsize_rect_lookup[bsize as usize];
    let mut depth: i32 = 0;
    while tx_size as i32 != ctx_size as i32 {
        depth += 1;
        ctx_size = sub_tx_size_map[ctx_size as usize];
        if cfg!(debug_assertions) as i32 != 0 && !(depth <= 2) {
            crate::platform::ferrisma_assert_fail(
                b"depth <= MAX_TX_DEPTH\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/block.h\0" as *const u8 as *const core::ffi::c_char,
                1527 as u32,
                (::core::mem::transmute::<[u8; 17], [core::ffi::c_char; 17]>(
                    *b"tx_size_to_depth\0",
                ))
                .as_ptr(),
            );
        } else {
        };
    }
    return depth;
}
#[inline]
unsafe extern "C-unwind" fn is_token_info_allocated(token_info: *const TokenInfo) -> bool {
    return !((*token_info).tile_tok[0][0]).is_null() && !((*token_info).tplist[0][0]).is_null();
}
#[inline]
unsafe extern "C-unwind" fn get_ref_frame_yv12_buf(
    cm: *const AV1_COMMON,
    ref_frame: MV_REFERENCE_FRAME,
) -> *const YV12_BUFFER_CONFIG {
    let buf: *const RefCntBuffer = get_ref_frame_buf(cm, ref_frame);
    return if !buf.is_null() {
        &(*buf).buf
    } else {
        0 as *const YV12_BUFFER_CONFIG
    };
}
#[inline]
unsafe extern "C-unwind" fn set_ref_ptrs(
    cm: *const AV1_COMMON,
    xd: *mut MACROBLOCKD,
    ref0: MV_REFERENCE_FRAME,
    ref1: MV_REFERENCE_FRAME,
) {
    (*xd).block_ref_scale_factors[0] = get_ref_scale_factors_const(
        cm,
        (if ref0 as i32 >= LAST_FRAME as i32 {
            ref0 as i32
        } else {
            1
        }) as MV_REFERENCE_FRAME,
    );
    (*xd).block_ref_scale_factors[1] = get_ref_scale_factors_const(
        cm,
        (if ref1 as i32 >= LAST_FRAME as i32 {
            ref1 as i32
        } else {
            1
        }) as MV_REFERENCE_FRAME,
    );
}
#[inline]
unsafe extern "C-unwind" fn av1_resize_scaled(cm: *const AV1_COMMON) -> i32 {
    return ((*cm).superres_upscaled_width != (*cm).render_width
        || (*cm).superres_upscaled_height != (*cm).render_height) as i32;
}
#[inline]
unsafe extern "C-unwind" fn encode_show_existing_frame(cm: *const AV1_COMMON) -> i32 {
    return ((*cm).show_existing_frame != 0
        && (!(*cm).features.error_resilient_mode
            || (*cm).current_frame.frame_type as i32 == KEY_FRAME as i32)) as i32;
}
#[inline]
extern "C-unwind" fn get_mi_ext_idx(
    mi_row: i32,
    mi_col: i32,
    mi_alloc_bsize: BLOCK_SIZE,
    mbmi_ext_stride: i32,
) -> i32 {
    let mi_ext_size_1d: i32 = mi_size_wide[mi_alloc_bsize as usize] as i32;
    let mi_ext_row: i32 = mi_row / mi_ext_size_1d;
    let mi_ext_col: i32 = mi_col / mi_ext_size_1d;
    return mi_ext_row * mbmi_ext_stride + mi_ext_col;
}
pub const SETUP_TIME_OH_CONST: i32 = 5;
pub const JOB_DISP_TIME_OH_CONST: i32 = 1;
#[inline]
unsafe extern "C-unwind" fn write_uniform(w: *mut aom_writer, n: i32, v: i32) {
    let l: i32 = get_unsigned_bits(n as u32) as i32;
    let m: i32 = (1 << l) - n;
    if l == 0 {
        return;
    }
    if v < m {
        aom_write_literal(w, v, l - 1);
    } else {
        aom_write_literal(w, m + (v - m >> 1), l - 1);
        aom_write_literal(w, v - m & 1, 1);
    };
}
#[inline]
unsafe extern "C-unwind" fn write_intra_y_mode_kf(
    frame_ctx: *mut FRAME_CONTEXT,
    mi: *const MB_MODE_INFO,
    above_mi: *const MB_MODE_INFO,
    left_mi: *const MB_MODE_INFO,
    mode: PREDICTION_MODE,
    w: *mut aom_writer,
) {
    if cfg!(debug_assertions) as i32 != 0 && is_intrabc_block(mi) != 0 {
        crate::platform::ferrisma_assert_fail(
            b"!is_intrabc_block(mi)\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8 as *const core::ffi::c_char,
            81 as u32,
            (::core::mem::transmute::<[u8; 22], [core::ffi::c_char; 22]>(
                *b"write_intra_y_mode_kf\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    aom_write_symbol(
        w,
        mode as i32,
        get_y_mode_cdf(frame_ctx, above_mi, left_mi),
        INTRA_MODES as i32,
    );
}
#[inline]
unsafe extern "C-unwind" fn write_inter_mode(
    w: *mut aom_writer,
    mode: PREDICTION_MODE,
    ec_ctx: *mut FRAME_CONTEXT,
    mode_ctx: i16,
) {
    let newmv_ctx: i16 = (mode_ctx as i32 & NEWMV_CTX_MASK) as i16;
    aom_write_symbol(
        w,
        (mode as i32 != NEWMV as i32) as i32,
        ((*ec_ctx).newmv_cdf[newmv_ctx as usize]).as_mut_ptr(),
        2,
    );
    if mode as i32 != NEWMV as i32 {
        let zeromv_ctx: i16 = (mode_ctx as i32 >> GLOBALMV_OFFSET & GLOBALMV_CTX_MASK) as i16;
        aom_write_symbol(
            w,
            (mode as i32 != GLOBALMV as i32) as i32,
            ((*ec_ctx).zeromv_cdf[zeromv_ctx as usize]).as_mut_ptr(),
            2,
        );
        if mode as i32 != GLOBALMV as i32 {
            let refmv_ctx: i16 = (mode_ctx as i32 >> REFMV_OFFSET & REFMV_CTX_MASK) as i16;
            aom_write_symbol(
                w,
                (mode as i32 != NEARESTMV as i32) as i32,
                ((*ec_ctx).refmv_cdf[refmv_ctx as usize]).as_mut_ptr(),
                2,
            );
        }
    }
}
#[inline]
unsafe extern "C-unwind" fn write_drl_idx(
    ec_ctx: *mut FRAME_CONTEXT,
    mbmi: *const MB_MODE_INFO,
    mbmi_ext_frame: *const MB_MODE_INFO_EXT_FRAME,
    w: *mut aom_writer,
) {
    if cfg!(debug_assertions) as i32 != 0 && !(((*mbmi).ref_mv_idx() as i32) < 3) {
        crate::platform::ferrisma_assert_fail(
            b"mbmi->ref_mv_idx < 3\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8 as *const core::ffi::c_char,
            110 as u32,
            (::core::mem::transmute::<[u8; 14], [core::ffi::c_char; 14]>(*b"write_drl_idx\0"))
                .as_ptr(),
        );
    } else {
    };
    let new_mv: i32 =
        ((*mbmi).mode as i32 == NEWMV as i32 || (*mbmi).mode as i32 == NEW_NEWMV as i32) as i32;
    if new_mv != 0 {
        let mut idx: i32 = 0;
        idx = 0;
        while idx < 2 {
            if (*mbmi_ext_frame).ref_mv_count as i32 > idx + 1 {
                let drl_ctx: u8 = av1_drl_ctx(((*mbmi_ext_frame).weight).as_ptr(), idx);
                aom_write_symbol(
                    w,
                    ((*mbmi).ref_mv_idx() as i32 != idx) as i32,
                    ((*ec_ctx).drl_cdf[drl_ctx as usize]).as_mut_ptr(),
                    2,
                );
                if (*mbmi).ref_mv_idx() as i32 == idx {
                    return;
                }
            }
            idx += 1;
        }
        return;
    }
    if have_nearmv_in_inter_mode((*mbmi).mode) != 0 {
        let mut idx_0: i32 = 0;
        idx_0 = 1;
        while idx_0 < 3 {
            if (*mbmi_ext_frame).ref_mv_count as i32 > idx_0 + 1 {
                let drl_ctx_0: u8 = av1_drl_ctx(((*mbmi_ext_frame).weight).as_ptr(), idx_0);
                aom_write_symbol(
                    w,
                    ((*mbmi).ref_mv_idx() as i32 != idx_0 - 1) as i32,
                    ((*ec_ctx).drl_cdf[drl_ctx_0 as usize]).as_mut_ptr(),
                    2,
                );
                if (*mbmi).ref_mv_idx() as i32 == idx_0 - 1 {
                    return;
                }
            }
            idx_0 += 1;
        }
        return;
    }
}
#[inline]
unsafe extern "C-unwind" fn write_inter_compound_mode(
    xd: *mut MACROBLOCKD,
    w: *mut aom_writer,
    mode: PREDICTION_MODE,
    mode_ctx: i16,
) {
    if cfg!(debug_assertions) as i32 != 0 && is_inter_compound_mode(mode) == 0 {
        crate::platform::ferrisma_assert_fail(
            b"is_inter_compound_mode(mode)\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8 as *const core::ffi::c_char,
            145 as u32,
            (::core::mem::transmute::<[u8; 26], [core::ffi::c_char; 26]>(
                *b"write_inter_compound_mode\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    aom_write_symbol(
        w,
        (mode as i32 - NEAREST_NEARESTMV as i32) as u8 as i32,
        ((*(*xd).tile_ctx).inter_compound_mode_cdf[mode_ctx as usize]).as_mut_ptr(),
        1 + NEW_NEWMV as i32 - NEAREST_NEARESTMV as i32,
    );
}
#[inline]
unsafe extern "C-unwind" fn write_tx_size_vartx(
    xd: *mut MACROBLOCKD,
    mbmi: *const MB_MODE_INFO,
    tx_size: TX_SIZE,
    depth: i32,
    blk_row: i32,
    blk_col: i32,
    w: *mut aom_writer,
) {
    let ec_ctx: *mut FRAME_CONTEXT = (*xd).tile_ctx;
    let max_blocks_high: i32 = max_block_high(xd, (*mbmi).bsize, 0) as i32;
    let max_blocks_wide: i32 = max_block_wide(xd, (*mbmi).bsize, 0) as i32;
    if blk_row >= max_blocks_high || blk_col >= max_blocks_wide {
        return;
    }
    if depth == MAX_VARTX_DEPTH {
        txfm_partition_update(
            ((*xd).above_txfm_context).offset(blk_col as isize),
            ((*xd).left_txfm_context).offset(blk_row as isize),
            tx_size,
            tx_size,
        );
        return;
    }
    let ctx: i32 = txfm_partition_context(
        ((*xd).above_txfm_context).offset(blk_col as isize),
        ((*xd).left_txfm_context).offset(blk_row as isize),
        (*mbmi).bsize,
        tx_size,
    ) as i32;
    let txb_size_index: i32 = av1_get_txb_size_index((*mbmi).bsize, blk_row, blk_col) as i32;
    let write_txfm_partition: i32 =
        (tx_size as i32 == (*mbmi).inter_tx_size[txb_size_index as usize] as i32) as i32;
    if write_txfm_partition != 0 {
        aom_write_symbol(
            w,
            0,
            ((*ec_ctx).txfm_partition_cdf[ctx as usize]).as_mut_ptr(),
            2,
        );
        txfm_partition_update(
            ((*xd).above_txfm_context).offset(blk_col as isize),
            ((*xd).left_txfm_context).offset(blk_row as isize),
            tx_size,
            tx_size,
        );
    } else {
        let sub_txs: TX_SIZE = sub_tx_size_map[tx_size as usize];
        let bsw: i32 = tx_size_wide_unit[sub_txs as usize];
        let bsh: i32 = tx_size_high_unit[sub_txs as usize];
        aom_write_symbol(
            w,
            1,
            ((*ec_ctx).txfm_partition_cdf[ctx as usize]).as_mut_ptr(),
            2,
        );
        if sub_txs as i32 == TX_4X4 as i32 {
            txfm_partition_update(
                ((*xd).above_txfm_context).offset(blk_col as isize),
                ((*xd).left_txfm_context).offset(blk_row as isize),
                sub_txs,
                tx_size,
            );
            return;
        }
        if cfg!(debug_assertions) as i32 != 0 && !(bsw > 0 && bsh > 0) {
            crate::platform::ferrisma_assert_fail(
                b"bsw > 0 && bsh > 0\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8 as *const core::ffi::c_char,
                193 as u32,
                (::core::mem::transmute::<[u8; 20], [core::ffi::c_char; 20]>(
                    *b"write_tx_size_vartx\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        let mut row: i32 = 0;
        while row < tx_size_high_unit[tx_size as usize] {
            let offsetr: i32 = blk_row + row;
            let mut col: i32 = 0;
            while col < tx_size_wide_unit[tx_size as usize] {
                let offsetc: i32 = blk_col + col;
                write_tx_size_vartx(xd, mbmi, sub_txs, depth + 1, offsetr, offsetc, w);
                col += bsw;
            }
            row += bsh;
        }
    };
}
#[inline]
unsafe extern "C-unwind" fn write_selected_tx_size(xd: *const MACROBLOCKD, w: *mut aom_writer) {
    let mbmi: *const MB_MODE_INFO = *((*xd).mi).offset(0);
    let bsize: BLOCK_SIZE = (*mbmi).bsize;
    let ec_ctx: *mut FRAME_CONTEXT = (*xd).tile_ctx;
    if block_signals_txsize(bsize) != 0 {
        let tx_size: TX_SIZE = (*mbmi).tx_size;
        let tx_size_ctx: i32 = get_tx_size_context(xd) as i32;
        let depth: i32 = tx_size_to_depth(tx_size, bsize) as i32;
        let max_depths: i32 = bsize_to_max_depth(bsize) as i32;
        let tx_size_cat: i32 = bsize_to_tx_size_cat(bsize) as i32;
        if cfg!(debug_assertions) as i32 != 0 && !(depth >= 0 && depth <= max_depths) {
            crate::platform::ferrisma_assert_fail(
                b"depth >= 0 && depth <= max_depths\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8 as *const core::ffi::c_char,
                216 as u32,
                (::core::mem::transmute::<[u8; 23], [core::ffi::c_char; 23]>(
                    *b"write_selected_tx_size\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        if cfg!(debug_assertions) as i32 != 0 && is_inter_block(mbmi) != 0 {
            crate::platform::ferrisma_assert_fail(
                b"!is_inter_block(mbmi)\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8 as *const core::ffi::c_char,
                217 as u32,
                (::core::mem::transmute::<[u8; 23], [core::ffi::c_char; 23]>(
                    *b"write_selected_tx_size\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        if cfg!(debug_assertions) as i32 != 0
            && !(is_rect_tx(tx_size) == 0 || is_rect_tx_allowed(xd, mbmi) != 0)
        {
            crate::platform::ferrisma_assert_fail(
                b"IMPLIES(is_rect_tx(tx_size), is_rect_tx_allowed(xd, mbmi))\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8 as *const core::ffi::c_char,
                218 as u32,
                (::core::mem::transmute::<[u8; 23], [core::ffi::c_char; 23]>(
                    *b"write_selected_tx_size\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        aom_write_symbol(
            w,
            depth,
            ((*ec_ctx).tx_size_cdf[tx_size_cat as usize][tx_size_ctx as usize]).as_mut_ptr(),
            max_depths + 1,
        );
    }
}
unsafe extern "C-unwind" fn write_skip(
    cm: *const AV1_COMMON,
    xd: *const MACROBLOCKD,
    segment_id: u8,
    mi: *const MB_MODE_INFO,
    w: *mut aom_writer,
) -> i32 {
    if segfeature_active(
        &(*cm).seg,
        segment_id,
        SEG_LVL_SKIP as i32 as SEG_LVL_FEATURES,
    ) != 0
    {
        return 1;
    } else {
        let skip_txfm: i32 = (*mi).skip_txfm as i32;
        let ctx: i32 = av1_get_skip_txfm_context(xd) as i32;
        let ec_ctx: *mut FRAME_CONTEXT = (*xd).tile_ctx;
        aom_write_symbol(
            w,
            skip_txfm,
            ((*ec_ctx).skip_txfm_cdfs[ctx as usize]).as_mut_ptr(),
            2,
        );
        return skip_txfm;
    };
}
unsafe extern "C-unwind" fn write_skip_mode(
    cm: *const AV1_COMMON,
    xd: *const MACROBLOCKD,
    segment_id: u8,
    mi: *const MB_MODE_INFO,
    w: *mut aom_writer,
) -> i32 {
    if (*cm).current_frame.skip_mode_info.skip_mode_flag == 0 {
        return 0;
    }
    if segfeature_active(
        &(*cm).seg,
        segment_id,
        SEG_LVL_SKIP as i32 as SEG_LVL_FEATURES,
    ) != 0
    {
        return 0;
    }
    let skip_mode: i32 = (*mi).skip_mode() as i32;
    if is_comp_ref_allowed((*mi).bsize) == 0 {
        if cfg!(debug_assertions) as i32 != 0 && skip_mode != 0 {
            crate::platform::ferrisma_assert_fail(
                b"!skip_mode\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8 as *const core::ffi::c_char,
                248 as u32,
                (::core::mem::transmute::<[u8; 16], [core::ffi::c_char; 16]>(
                    *b"write_skip_mode\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        return 0;
    }
    if segfeature_active(
        &(*cm).seg,
        segment_id,
        SEG_LVL_REF_FRAME as i32 as SEG_LVL_FEATURES,
    ) != 0
        || segfeature_active(
            &(*cm).seg,
            segment_id,
            SEG_LVL_GLOBALMV as i32 as SEG_LVL_FEATURES,
        ) != 0
    {
        if cfg!(debug_assertions) as i32 != 0 && skip_mode != 0 {
            crate::platform::ferrisma_assert_fail(
                b"!skip_mode\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8 as *const core::ffi::c_char,
                256 as u32,
                (::core::mem::transmute::<[u8; 16], [core::ffi::c_char; 16]>(
                    *b"write_skip_mode\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        return 0;
    }
    let ctx: i32 = av1_get_skip_mode_context(xd) as i32;
    aom_write_symbol(
        w,
        skip_mode,
        ((*(*xd).tile_ctx).skip_mode_cdfs[ctx as usize]).as_mut_ptr(),
        2,
    );
    return skip_mode;
}
#[inline]
unsafe extern "C-unwind" fn write_is_inter(
    cm: *const AV1_COMMON,
    xd: *const MACROBLOCKD,
    segment_id: u8,
    w: *mut aom_writer,
    is_inter: i32,
) {
    if segfeature_active(
        &(*cm).seg,
        segment_id,
        SEG_LVL_REF_FRAME as i32 as SEG_LVL_FEATURES,
    ) == 0
    {
        if segfeature_active(
            &(*cm).seg,
            segment_id,
            SEG_LVL_GLOBALMV as i32 as SEG_LVL_FEATURES,
        ) != 0
        {
            if cfg!(debug_assertions) as i32 != 0 && is_inter == 0 {
                crate::platform::ferrisma_assert_fail(
                    b"is_inter\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8
                        as *const core::ffi::c_char,
                    269 as u32,
                    (::core::mem::transmute::<[u8; 15], [core::ffi::c_char; 15]>(
                        *b"write_is_inter\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            return;
        }
        let ctx: i32 = av1_get_intra_inter_context(xd) as i32;
        let ec_ctx: *mut FRAME_CONTEXT = (*xd).tile_ctx;
        aom_write_symbol(
            w,
            is_inter,
            ((*ec_ctx).intra_inter_cdf[ctx as usize]).as_mut_ptr(),
            2,
        );
    }
}
#[inline]
unsafe extern "C-unwind" fn write_motion_mode(
    cm: *const AV1_COMMON,
    xd: *mut MACROBLOCKD,
    mbmi: *const MB_MODE_INFO,
    w: *mut aom_writer,
) {
    let last_motion_mode_allowed: MOTION_MODE =
        (if (*cm).features.switchable_motion_mode as i32 != 0 {
            motion_mode_allowed(
                ((*cm).global_motion).as_ptr(),
                xd,
                mbmi,
                (*cm).features.allow_warped_motion as i32,
            ) as i32
        } else {
            SIMPLE_TRANSLATION as i32
        }) as MOTION_MODE;
    if cfg!(debug_assertions) as i32 != 0
        && !((*mbmi).motion_mode as i32 <= last_motion_mode_allowed as i32)
    {
        crate::platform::ferrisma_assert_fail(
            b"mbmi->motion_mode <= last_motion_mode_allowed\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8 as *const core::ffi::c_char,
            285 as u32,
            (::core::mem::transmute::<[u8; 18], [core::ffi::c_char; 18]>(*b"write_motion_mode\0"))
                .as_ptr(),
        );
    } else {
    };
    match last_motion_mode_allowed as i32 {
        0 => {}
        1 => {
            aom_write_symbol(
                w,
                ((*mbmi).motion_mode as i32 == OBMC_CAUSAL as i32) as i32,
                ((*(*xd).tile_ctx).obmc_cdf[(*mbmi).bsize as usize]).as_mut_ptr(),
                2,
            );
        }
        _ => {
            aom_write_symbol(
                w,
                (*mbmi).motion_mode as i32,
                ((*(*xd).tile_ctx).motion_mode_cdf[(*mbmi).bsize as usize]).as_mut_ptr(),
                MOTION_MODES as i32,
            );
        }
    };
}
#[inline]
unsafe extern "C-unwind" fn write_delta_qindex(
    xd: *const MACROBLOCKD,
    delta_qindex: i32,
    w: *mut aom_writer,
) {
    let sign: i32 = (delta_qindex < 0) as i32;
    let abs_0: i32 = if sign != 0 {
        -delta_qindex
    } else {
        delta_qindex
    };
    let mut rem_bits: i32 = 0;
    let mut thr: i32 = 0;
    let smallval: i32 = if abs_0 < DELTA_Q_SMALL { 1 } else { 0 };
    let ec_ctx: *mut FRAME_CONTEXT = (*xd).tile_ctx;
    aom_write_symbol(
        w,
        if abs_0 < 3 { abs_0 } else { 3 },
        ((*ec_ctx).delta_q_cdf).as_mut_ptr(),
        DELTA_Q_PROBS + 1,
    );
    if smallval == 0 {
        rem_bits = get_msb((abs_0 - 1) as u32);
        thr = (1 << rem_bits) + 1;
        aom_write_literal(w, rem_bits - 1, 3);
        aom_write_literal(w, abs_0 - thr, rem_bits);
    }
    if abs_0 > 0 {
        aom_write_bit(w, sign);
    }
}
#[inline]
unsafe extern "C-unwind" fn write_delta_lflevel(
    cm: *const AV1_COMMON,
    xd: *const MACROBLOCKD,
    lf_id: i32,
    delta_lflevel: i32,
    delta_lf_multi: i32,
    w: *mut aom_writer,
) {
    let sign: i32 = (delta_lflevel < 0) as i32;
    let abs_0: i32 = if sign != 0 {
        -delta_lflevel
    } else {
        delta_lflevel
    };
    let mut rem_bits: i32 = 0;
    let mut thr: i32 = 0;
    let smallval: i32 = if abs_0 < DELTA_LF_SMALL { 1 } else { 0 };
    let ec_ctx: *mut FRAME_CONTEXT = (*xd).tile_ctx;
    if delta_lf_multi != 0 {
        if cfg!(debug_assertions) as i32 != 0
            && !(lf_id >= 0 && lf_id < (if av1_num_planes(cm) > 1 { 4 } else { 4 - 2 }))
        {
            crate::platform::ferrisma_assert_fail(
                b"lf_id >= 0 && lf_id < (av1_num_planes(cm) > 1 ? FRAME_LF_COUNT : FRAME_LF_COUNT - 2)\0"
                    as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8
                    as *const core::ffi::c_char,
                334 as u32,
                (::core::mem::transmute::<
                    [u8; 20],
                    [core::ffi::c_char; 20],
                >(*b"write_delta_lflevel\0"))
                    .as_ptr(),
            );
        } else {
        };
        aom_write_symbol(
            w,
            if abs_0 < 3 { abs_0 } else { 3 },
            ((*ec_ctx).delta_lf_multi_cdf[lf_id as usize]).as_mut_ptr(),
            DELTA_LF_PROBS + 1,
        );
    } else {
        aom_write_symbol(
            w,
            if abs_0 < 3 { abs_0 } else { 3 },
            ((*ec_ctx).delta_lf_cdf).as_mut_ptr(),
            DELTA_LF_PROBS + 1,
        );
    }
    if smallval == 0 {
        rem_bits = get_msb((abs_0 - 1) as u32);
        thr = (1 << rem_bits) + 1;
        aom_write_literal(w, rem_bits - 1, 3);
        aom_write_literal(w, abs_0 - thr, rem_bits);
    }
    if abs_0 > 0 {
        aom_write_bit(w, sign);
    }
}
#[inline]
unsafe extern "C-unwind" fn pack_map_tokens(
    w: *mut aom_writer,
    tp: *mut *const TokenExtra,
    n: i32,
    mut num: i32,
    map_pb_cdf: MapCdf,
) {
    let mut p: *const TokenExtra = *tp;
    let palette_size_idx: i32 = n - PALETTE_MIN_SIZE;
    write_uniform(w, n, (*p).token() as i32);
    p = p.offset(1);
    num -= 1;
    let mut i: i32 = 0;
    while i < num {
        if cfg!(debug_assertions) as i32 != 0
            && !((*p).color_ctx() as i32 >= 0 && ((*p).color_ctx() as i32) < 5)
        {
            crate::platform::ferrisma_assert_fail(
                b"(p->color_ctx >= 0) && (p->color_ctx < PALETTE_COLOR_INDEX_CONTEXTS)\0"
                    as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8 as *const core::ffi::c_char,
                362 as u32,
                (::core::mem::transmute::<[u8; 16], [core::ffi::c_char; 16]>(
                    *b"pack_map_tokens\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        let color_map_cdf: *mut aom_cdf_prob = ((*map_pb_cdf.offset(palette_size_idx as isize))
            [(*p).color_ctx() as usize])
            .as_mut_ptr();
        aom_write_symbol(w, (*p).token() as i32, color_map_cdf, n);
        p = p.offset(1);
        i += 1;
    }
    *tp = p;
}
#[inline]
unsafe extern "C-unwind" fn pack_txb_tokens(
    w: *mut aom_writer,
    cm: *mut AV1_COMMON,
    x: *mut MACROBLOCK,
    tp: *mut *const TokenExtra,
    tok_end: *const TokenExtra,
    xd: *mut MACROBLOCKD,
    mbmi: *mut MB_MODE_INFO,
    plane: i32,
    plane_bsize: BLOCK_SIZE,
    bit_depth: aom_bit_depth_t,
    mut block: i32,
    blk_row: i32,
    blk_col: i32,
    tx_size: TX_SIZE,
    token_stats: *mut TOKEN_STATS,
) {
    let max_blocks_high: i32 = max_block_high(xd, plane_bsize, plane) as i32;
    let max_blocks_wide: i32 = max_block_wide(xd, plane_bsize, plane) as i32;
    if blk_row >= max_blocks_high || blk_col >= max_blocks_wide {
        return;
    }
    let pd: *const macroblockd_plane =
        &raw mut *((*xd).plane).as_mut_ptr().offset(plane as isize) as *mut macroblockd_plane;
    let plane_tx_size: TX_SIZE = (if plane != 0 {
        av1_get_max_uv_txsize((*mbmi).bsize, (*pd).subsampling_x, (*pd).subsampling_y) as i32
    } else {
        (*mbmi).inter_tx_size[av1_get_txb_size_index(plane_bsize, blk_row, blk_col) as usize] as i32
    }) as TX_SIZE;
    if tx_size as i32 == plane_tx_size as i32 || plane != 0 {
        av1_write_coeffs_txb(cm, x, w, blk_row, blk_col, plane, block, tx_size);
    } else {
        let sub_txs: TX_SIZE = sub_tx_size_map[tx_size as usize];
        let bsw: i32 = tx_size_wide_unit[sub_txs as usize];
        let bsh: i32 = tx_size_high_unit[sub_txs as usize];
        let step: i32 = bsh * bsw;
        let row_end: i32 = if tx_size_high_unit[tx_size as usize] < max_blocks_high - blk_row {
            tx_size_high_unit[tx_size as usize]
        } else {
            max_blocks_high - blk_row
        };
        let col_end: i32 = if tx_size_wide_unit[tx_size as usize] < max_blocks_wide - blk_col {
            tx_size_wide_unit[tx_size as usize]
        } else {
            max_blocks_wide - blk_col
        };
        if cfg!(debug_assertions) as i32 != 0 && !(bsw > 0 && bsh > 0) {
            crate::platform::ferrisma_assert_fail(
                b"bsw > 0 && bsh > 0\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8 as *const core::ffi::c_char,
                404 as u32,
                (::core::mem::transmute::<[u8; 16], [core::ffi::c_char; 16]>(
                    *b"pack_txb_tokens\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        let mut r: i32 = 0;
        while r < row_end {
            let offsetr: i32 = blk_row + r;
            let mut c: i32 = 0;
            while c < col_end {
                let offsetc: i32 = blk_col + c;
                pack_txb_tokens(
                    w,
                    cm,
                    x,
                    tp,
                    tok_end,
                    xd,
                    mbmi,
                    plane,
                    plane_bsize,
                    bit_depth,
                    block,
                    offsetr,
                    offsetc,
                    sub_txs,
                    token_stats,
                );
                block += step;
                c += bsw;
            }
            r += bsh;
        }
    };
}
#[inline]
unsafe extern "C-unwind" fn set_spatial_segment_id(
    mi_params: *const CommonModeInfoParams,
    segment_ids: *mut u8,
    bsize: BLOCK_SIZE,
    mi_row: i32,
    mi_col: i32,
    segment_id: u8,
) {
    let mi_offset: i32 = mi_row * (*mi_params).mi_cols + mi_col;
    let bw: i32 = mi_size_wide[bsize as usize] as i32;
    let bh: i32 = mi_size_high[bsize as usize] as i32;
    let xmis: i32 = if (*mi_params).mi_cols - mi_col < bw {
        (*mi_params).mi_cols - mi_col
    } else {
        bw
    };
    let ymis: i32 = if (*mi_params).mi_rows - mi_row < bh {
        (*mi_params).mi_rows - mi_row
    } else {
        bh
    };
    let mi_stride: i32 = (*mi_params).mi_cols;
    set_segment_id(segment_ids, mi_offset, xmis, ymis, mi_stride, segment_id);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_neg_interleave")]
pub unsafe extern "C-unwind" fn av1_neg_interleave(x: i32, ref_0: i32, max: i32) -> i32 {
    if cfg!(debug_assertions) as i32 != 0 && !(x < max) {
        crate::platform::ferrisma_assert_fail(
            b"x < max\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8 as *const core::ffi::c_char,
            434 as u32,
            (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(*b"av1_neg_interleave\0"))
                .as_ptr(),
        );
    } else {
    };
    let diff: i32 = x - ref_0;
    if ref_0 == 0 {
        return x;
    }
    if ref_0 >= max - 1 {
        return -x + max - 1;
    }
    if 2 * ref_0 < max {
        if abs(diff) <= ref_0 {
            if diff > 0 {
                return (diff << 1) - 1;
            } else {
                return -diff << 1;
            }
        }
        return x;
    } else {
        if abs(diff) < max - ref_0 {
            if diff > 0 {
                return (diff << 1) - 1;
            } else {
                return -diff << 1;
            }
        }
        return max - x - 1;
    };
}
#[inline]
unsafe extern "C-unwind" fn write_segment_id(
    cpi: *mut AV1_COMP,
    xd: *mut MACROBLOCKD,
    mbmi: *const MB_MODE_INFO,
    w: *mut aom_writer,
    seg: *const segmentation,
    segp: *mut segmentation_probs,
    skip_txfm: i32,
) {
    if (*seg).enabled == 0 || (*seg).update_map == 0 {
        return;
    }
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let mut cdf_num: i32 = 0;
    let pred: u8 = av1_get_spatial_seg_pred(
        cm,
        xd,
        &raw mut cdf_num,
        (*(*cpi).cyclic_refresh).skip_over4x4,
    ) as u8;
    let mi_row: i32 = (*xd).mi_row;
    let mi_col: i32 = (*xd).mi_col;
    if skip_txfm != 0 {
        if cfg!(debug_assertions) as i32 != 0
            && !(is_inter_block(mbmi) != 0 || !(*cpi).enc_seg.has_lossless_segment)
        {
            crate::platform::ferrisma_assert_fail(
                b"is_inter_block(mbmi) || !cpi->enc_seg.has_lossless_segment\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8 as *const core::ffi::c_char,
                476 as u32,
                (::core::mem::transmute::<[u8; 17], [core::ffi::c_char; 17]>(
                    *b"write_segment_id\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        set_spatial_segment_id(
            &raw mut (*cm).mi_params,
            (*(*cm).cur_frame).seg_map,
            (*mbmi).bsize,
            mi_row,
            mi_col,
            pred,
        );
        set_spatial_segment_id(
            &raw mut (*cm).mi_params,
            (*cpi).enc_seg.map,
            (*mbmi).bsize,
            mi_row,
            mi_col,
            pred,
        );
        let fresh19 = &raw mut *(mbmi as *mut MB_MODE_INFO);
        (*fresh19).set_segment_id(pred as u8);
        return;
    }
    let coded_id: i32 = av1_neg_interleave(
        (*mbmi).segment_id() as i32,
        pred as i32,
        (*seg).last_active_segid + 1,
    ) as i32;
    let pred_cdf: *mut aom_cdf_prob = ((*segp).spatial_pred_seg_cdf[cdf_num as usize]).as_mut_ptr();
    aom_write_symbol(w, coded_id, pred_cdf, MAX_SEGMENTS);
    set_spatial_segment_id(
        &raw mut (*cm).mi_params,
        (*(*cm).cur_frame).seg_map,
        (*mbmi).bsize,
        mi_row,
        mi_col,
        (*mbmi).segment_id(),
    );
}
#[inline]
unsafe extern "C-unwind" fn write_ref_frames(
    cm: *const AV1_COMMON,
    xd: *const MACROBLOCKD,
    w: *mut aom_writer,
) {
    let mbmi: *const MB_MODE_INFO = *((*xd).mi).offset(0);
    let is_compound: i32 = has_second_ref(mbmi) as i32;
    let segment_id: u8 = (*mbmi).segment_id();
    if segfeature_active(
        &(*cm).seg,
        segment_id,
        SEG_LVL_REF_FRAME as i32 as SEG_LVL_FEATURES,
    ) != 0
    {
        if cfg!(debug_assertions) as i32 != 0 && is_compound != 0 {
            crate::platform::ferrisma_assert_fail(
                b"!is_compound\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8 as *const core::ffi::c_char,
                508 as u32,
                (::core::mem::transmute::<[u8; 17], [core::ffi::c_char; 17]>(
                    *b"write_ref_frames\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        if cfg!(debug_assertions) as i32 != 0
            && !((*mbmi).ref_frame[0] as i32
                == get_segdata(
                    &(*cm).seg,
                    segment_id as i32,
                    SEG_LVL_REF_FRAME as i32 as SEG_LVL_FEATURES,
                ))
        {
            crate::platform::ferrisma_assert_fail(
                b"mbmi->ref_frame[0] == get_segdata(&cm->seg, segment_id, SEG_LVL_REF_FRAME)\0"
                    as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8 as *const core::ffi::c_char,
                510 as u32,
                (::core::mem::transmute::<[u8; 17], [core::ffi::c_char; 17]>(
                    *b"write_ref_frames\0",
                ))
                .as_ptr(),
            );
        } else {
        };
    } else if segfeature_active(
        &(*cm).seg,
        segment_id,
        SEG_LVL_SKIP as i32 as SEG_LVL_FEATURES,
    ) != 0
        || segfeature_active(
            &(*cm).seg,
            segment_id,
            SEG_LVL_GLOBALMV as i32 as SEG_LVL_FEATURES,
        ) != 0
    {
        if cfg!(debug_assertions) as i32 != 0 && is_compound != 0 {
            crate::platform::ferrisma_assert_fail(
                b"!is_compound\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8 as *const core::ffi::c_char,
                513 as u32,
                (::core::mem::transmute::<[u8; 17], [core::ffi::c_char; 17]>(
                    *b"write_ref_frames\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        if cfg!(debug_assertions) as i32 != 0 && !((*mbmi).ref_frame[0] as i32 == LAST_FRAME as i32)
        {
            crate::platform::ferrisma_assert_fail(
                b"mbmi->ref_frame[0] == LAST_FRAME\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8 as *const core::ffi::c_char,
                514 as u32,
                (::core::mem::transmute::<[u8; 17], [core::ffi::c_char; 17]>(
                    *b"write_ref_frames\0",
                ))
                .as_ptr(),
            );
        } else {
        };
    } else {
        if (*cm).current_frame.reference_mode as i32 == REFERENCE_MODE_SELECT as i32 {
            if is_comp_ref_allowed((*mbmi).bsize) != 0 {
                aom_write_symbol(w, is_compound, av1_get_reference_mode_cdf(xd), 2);
            }
        } else {
            if cfg!(debug_assertions) as i32 != 0
                && !((is_compound == 0) as i32
                    == ((*cm).current_frame.reference_mode as i32 == SINGLE_REFERENCE as i32)
                        as i32)
            {
                crate::platform::ferrisma_assert_fail(
                    b"(!is_compound) == (cm->current_frame.reference_mode == SINGLE_REFERENCE)\0"
                        as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8
                        as *const core::ffi::c_char,
                    523 as u32,
                    (::core::mem::transmute::<[u8; 17], [core::ffi::c_char; 17]>(
                        *b"write_ref_frames\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
        }
        if is_compound != 0 {
            let comp_ref_type: COMP_REFERENCE_TYPE = (if has_uni_comp_refs(mbmi) != 0 {
                UNIDIR_COMP_REFERENCE as i32
            } else {
                BIDIR_COMP_REFERENCE as i32
            }) as COMP_REFERENCE_TYPE;
            aom_write_symbol(
                w,
                comp_ref_type as i32,
                av1_get_comp_reference_type_cdf(xd),
                2,
            );
            if comp_ref_type as i32 == UNIDIR_COMP_REFERENCE as i32 {
                let bit: i32 = ((*mbmi).ref_frame[0] as i32 == BWDREF_FRAME as i32) as i32;
                aom_write_symbol(w, bit, av1_get_pred_cdf_uni_comp_ref_p(xd), 2);
                if bit == 0 {
                    if cfg!(debug_assertions) as i32 != 0
                        && !((*mbmi).ref_frame[0] as i32 == LAST_FRAME as i32)
                    {
                        crate::platform::ferrisma_assert_fail(
                            b"mbmi->ref_frame[0] == LAST_FRAME\0" as *const u8
                                as *const core::ffi::c_char,
                            b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8
                                as *const core::ffi::c_char,
                            538 as u32,
                            (::core::mem::transmute::<[u8; 17], [core::ffi::c_char; 17]>(
                                *b"write_ref_frames\0",
                            ))
                            .as_ptr(),
                        );
                    } else {
                    };
                    let bit1: i32 = ((*mbmi).ref_frame[1] as i32 == LAST3_FRAME as i32
                        || (*mbmi).ref_frame[1] as i32 == GOLDEN_FRAME as i32)
                        as i32;
                    aom_write_symbol(w, bit1, av1_get_pred_cdf_uni_comp_ref_p1(xd), 2);
                    if bit1 != 0 {
                        let bit2: i32 = ((*mbmi).ref_frame[1] as i32 == GOLDEN_FRAME as i32) as i32;
                        aom_write_symbol(w, bit2, av1_get_pred_cdf_uni_comp_ref_p2(xd), 2);
                    }
                } else {
                    if cfg!(debug_assertions) as i32 != 0
                        && !((*mbmi).ref_frame[1] as i32 == ALTREF_FRAME as i32)
                    {
                        crate::platform::ferrisma_assert_fail(
                            b"mbmi->ref_frame[1] == ALTREF_FRAME\0" as *const u8
                                as *const core::ffi::c_char,
                            b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8
                                as *const core::ffi::c_char,
                            547 as u32,
                            (::core::mem::transmute::<[u8; 17], [core::ffi::c_char; 17]>(
                                *b"write_ref_frames\0",
                            ))
                            .as_ptr(),
                        );
                    } else {
                    };
                }
                return;
            }
            if cfg!(debug_assertions) as i32 != 0
                && !(comp_ref_type as i32 == BIDIR_COMP_REFERENCE as i32)
            {
                crate::platform::ferrisma_assert_fail(
                    b"comp_ref_type == BIDIR_COMP_REFERENCE\0" as *const u8
                        as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8
                        as *const core::ffi::c_char,
                    553 as u32,
                    (::core::mem::transmute::<[u8; 17], [core::ffi::c_char; 17]>(
                        *b"write_ref_frames\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            let bit_0: i32 = ((*mbmi).ref_frame[0] as i32 == GOLDEN_FRAME as i32
                || (*mbmi).ref_frame[0] as i32 == LAST3_FRAME as i32)
                as i32;
            aom_write_symbol(w, bit_0, av1_get_pred_cdf_comp_ref_p(xd), 2);
            if bit_0 == 0 {
                let bit1_0: i32 = ((*mbmi).ref_frame[0] as i32 == LAST2_FRAME as i32) as i32;
                aom_write_symbol(w, bit1_0, av1_get_pred_cdf_comp_ref_p1(xd), 2);
            } else {
                let bit2_0: i32 = ((*mbmi).ref_frame[0] as i32 == GOLDEN_FRAME as i32) as i32;
                aom_write_symbol(w, bit2_0, av1_get_pred_cdf_comp_ref_p2(xd), 2);
            }
            let bit_bwd: i32 = ((*mbmi).ref_frame[1] as i32 == ALTREF_FRAME as i32) as i32;
            aom_write_symbol(w, bit_bwd, av1_get_pred_cdf_comp_bwdref_p(xd), 2);
            if bit_bwd == 0 {
                aom_write_symbol(
                    w,
                    ((*mbmi).ref_frame[1] as i32 == ALTREF2_FRAME as i32) as i32,
                    av1_get_pred_cdf_comp_bwdref_p1(xd),
                    2,
                );
            }
        } else {
            let bit0: i32 = ((*mbmi).ref_frame[0] as i32 <= ALTREF_FRAME as i32
                && (*mbmi).ref_frame[0] as i32 >= BWDREF_FRAME as i32)
                as i32;
            aom_write_symbol(w, bit0, av1_get_pred_cdf_single_ref_p1(xd), 2);
            if bit0 != 0 {
                let bit1_1: i32 = ((*mbmi).ref_frame[0] as i32 == ALTREF_FRAME as i32) as i32;
                aom_write_symbol(w, bit1_1, av1_get_pred_cdf_single_ref_p2(xd), 2);
                if bit1_1 == 0 {
                    aom_write_symbol(
                        w,
                        ((*mbmi).ref_frame[0] as i32 == ALTREF2_FRAME as i32) as i32,
                        av1_get_pred_cdf_single_ref_p6(xd),
                        2,
                    );
                }
            } else {
                let bit2_1: i32 = ((*mbmi).ref_frame[0] as i32 == LAST3_FRAME as i32
                    || (*mbmi).ref_frame[0] as i32 == GOLDEN_FRAME as i32)
                    as i32;
                aom_write_symbol(w, bit2_1, av1_get_pred_cdf_single_ref_p3(xd), 2);
                if bit2_1 == 0 {
                    let bit3: i32 = ((*mbmi).ref_frame[0] as i32 != LAST_FRAME as i32) as i32;
                    aom_write_symbol(w, bit3, av1_get_pred_cdf_single_ref_p4(xd), 2);
                } else {
                    let bit4: i32 = ((*mbmi).ref_frame[0] as i32 != LAST3_FRAME as i32) as i32;
                    aom_write_symbol(w, bit4, av1_get_pred_cdf_single_ref_p5(xd), 2);
                }
            }
        }
    };
}
#[inline]
unsafe extern "C-unwind" fn write_filter_intra_mode_info(
    cm: *const AV1_COMMON,
    xd: *const MACROBLOCKD,
    mbmi: *const MB_MODE_INFO,
    w: *mut aom_writer,
) {
    if av1_filter_intra_allowed(cm, mbmi) != 0 {
        aom_write_symbol(
            w,
            (*mbmi).filter_intra_mode_info.use_filter_intra as i32,
            ((*(*xd).tile_ctx).filter_intra_cdfs[(*mbmi).bsize as usize]).as_mut_ptr(),
            2,
        );
        if (*mbmi).filter_intra_mode_info.use_filter_intra != 0 {
            let mode: FILTER_INTRA_MODE = (*mbmi).filter_intra_mode_info.filter_intra_mode;
            aom_write_symbol(
                w,
                mode as i32,
                ((*(*xd).tile_ctx).filter_intra_mode_cdf).as_mut_ptr(),
                FILTER_INTRA_MODES as i32,
            );
        }
    }
}
#[inline]
unsafe extern "C-unwind" fn write_angle_delta(
    w: *mut aom_writer,
    angle_delta: i32,
    cdf: *mut aom_cdf_prob,
) {
    aom_write_symbol(
        w,
        angle_delta + MAX_ANGLE_DELTA,
        cdf,
        2 * MAX_ANGLE_DELTA + 1,
    );
}
#[inline]
unsafe extern "C-unwind" fn write_mb_interp_filter(
    cm: *mut AV1_COMMON,
    td: *mut ThreadData,
    w: *mut aom_writer,
) {
    let xd: *const MACROBLOCKD = &raw mut (*td).mb.e_mbd;
    let mbmi: *const MB_MODE_INFO = *((*xd).mi).offset(0);
    let ec_ctx: *mut FRAME_CONTEXT = (*xd).tile_ctx;
    if av1_is_interp_needed(xd) == 0 {
        let filters: int_interpfilters =
            av1_broadcast_interp_filter(av1_unswitchable_filter((*cm).features.interp_filter));
        if cfg!(debug_assertions) as i32 != 0 && !((*mbmi).interp_filters.as_int == filters.as_int)
        {
            crate::platform::ferrisma_assert_fail(
                b"mbmi->interp_filters.as_int == filters.as_int\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8 as *const core::ffi::c_char,
                634 as u32,
                (::core::mem::transmute::<[u8; 23], [core::ffi::c_char; 23]>(
                    *b"write_mb_interp_filter\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        return;
    }
    if (*cm).features.interp_filter as i32 == SWITCHABLE as i32 {
        let mut dir: i32 = 0;
        dir = 0;
        while dir < 2 {
            let ctx: i32 = av1_get_pred_context_switchable_interp(xd, dir) as i32;
            let filter: InterpFilter = av1_extract_interp_filter((*mbmi).interp_filters, dir);
            aom_write_symbol(
                w,
                filter as i32,
                ((*ec_ctx).switchable_interp_cdf[ctx as usize]).as_mut_ptr(),
                SWITCHABLE_FILTERS as i32,
            );
            (*td).interp_filter_selected[filter as usize] += 1;
            if (*(*cm).seq_params).enable_dual_filter as i32 == 0 {
                return;
            }
            dir += 1;
        }
    }
}
#[inline]
unsafe extern "C-unwind" fn delta_encode_palette_colors(
    colors: *const i32,
    num: i32,
    bit_depth: i32,
    min_val: i32,
    w: *mut aom_writer,
) {
    if num <= 0 {
        return;
    }
    if cfg!(debug_assertions) as i32 != 0 && !(*colors.offset(0) < 1 << bit_depth) {
        crate::platform::ferrisma_assert_fail(
            b"colors[0] < (1 << bit_depth)\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8 as *const core::ffi::c_char,
            659 as u32,
            (::core::mem::transmute::<[u8; 28], [core::ffi::c_char; 28]>(
                *b"delta_encode_palette_colors\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    aom_write_literal(w, *colors.offset(0), bit_depth);
    if num == 1 {
        return;
    }
    let mut max_delta: i32 = 0;
    let mut deltas: [i32; 8] = [0; 8];
    memset(
        deltas.as_mut_ptr() as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<[i32; 8]>() as usize,
    );
    let mut i: i32 = 1;
    while i < num {
        if cfg!(debug_assertions) as i32 != 0 && !(*colors.offset(i as isize) < 1 << bit_depth) {
            crate::platform::ferrisma_assert_fail(
                b"colors[i] < (1 << bit_depth)\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8 as *const core::ffi::c_char,
                666 as u32,
                (::core::mem::transmute::<[u8; 28], [core::ffi::c_char; 28]>(
                    *b"delta_encode_palette_colors\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        let delta: i32 = *colors.offset(i as isize) - *colors.offset((i - 1) as isize);
        deltas[(i - 1) as usize] = delta;
        if cfg!(debug_assertions) as i32 != 0 && !(delta >= min_val) {
            crate::platform::ferrisma_assert_fail(
                b"delta >= min_val\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8 as *const core::ffi::c_char,
                669 as u32,
                (::core::mem::transmute::<[u8; 28], [core::ffi::c_char; 28]>(
                    *b"delta_encode_palette_colors\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        if delta > max_delta {
            max_delta = delta;
        }
        i += 1;
    }
    let min_bits: i32 = bit_depth - 3;
    let mut bits: i32 = if aom_ceil_log2(max_delta + 1 - min_val) > min_bits {
        aom_ceil_log2(max_delta + 1 - min_val)
    } else {
        min_bits
    };
    if cfg!(debug_assertions) as i32 != 0 && !(bits <= bit_depth) {
        crate::platform::ferrisma_assert_fail(
            b"bits <= bit_depth\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8 as *const core::ffi::c_char,
            674 as u32,
            (::core::mem::transmute::<[u8; 28], [core::ffi::c_char; 28]>(
                *b"delta_encode_palette_colors\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let mut range: i32 = (1 << bit_depth) - *colors.offset(0) - min_val;
    aom_write_literal(w, bits - min_bits, 2);
    let mut i_0: i32 = 0;
    while i_0 < num - 1 {
        aom_write_literal(w, deltas[i_0 as usize] - min_val, bits);
        range -= deltas[i_0 as usize];
        bits = if bits < aom_ceil_log2(range) {
            bits
        } else {
            aom_ceil_log2(range)
        };
        i_0 += 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn write_palette_colors_y(
    xd: *const MACROBLOCKD,
    pmi: *const PALETTE_MODE_INFO,
    bit_depth: i32,
    w: *mut aom_writer,
) {
    let n: i32 = (*pmi).palette_size[0] as i32;
    let mut color_cache: [u16; 16] = [0; 16];
    let n_cache: i32 = av1_get_palette_cache(xd, 0, color_cache.as_mut_ptr()) as i32;
    let mut out_cache_colors: [i32; 8] = [0; 8];
    let mut cache_color_found: [u8; 16] = [0; 16];
    let n_out_cache: i32 = av1_index_color_cache(
        color_cache.as_mut_ptr(),
        n_cache,
        ((*pmi).palette_colors).as_ptr(),
        n,
        cache_color_found.as_mut_ptr(),
        out_cache_colors.as_mut_ptr(),
    ) as i32;
    let mut n_in_cache: i32 = 0;
    let mut i: i32 = 0;
    while i < n_cache && n_in_cache < n {
        let found: i32 = cache_color_found[i as usize] as i32;
        aom_write_bit(w, found);
        n_in_cache += found;
        i += 1;
    }
    if cfg!(debug_assertions) as i32 != 0 && !(n_in_cache + n_out_cache == n) {
        crate::platform::ferrisma_assert_fail(
            b"n_in_cache + n_out_cache == n\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8 as *const core::ffi::c_char,
            704 as u32,
            (::core::mem::transmute::<[u8; 23], [core::ffi::c_char; 23]>(
                *b"write_palette_colors_y\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    delta_encode_palette_colors(out_cache_colors.as_mut_ptr(), n_out_cache, bit_depth, 1, w);
}
#[inline]
unsafe extern "C-unwind" fn write_palette_colors_uv(
    xd: *const MACROBLOCKD,
    pmi: *const PALETTE_MODE_INFO,
    bit_depth: i32,
    w: *mut aom_writer,
) {
    let n: i32 = (*pmi).palette_size[1] as i32;
    let colors_u: *const u16 = ((*pmi).palette_colors)
        .as_ptr()
        .offset(PALETTE_MAX_SIZE as isize);
    let colors_v: *const u16 = ((*pmi).palette_colors)
        .as_ptr()
        .offset((2 * PALETTE_MAX_SIZE) as isize);
    let mut color_cache: [u16; 16] = [0; 16];
    let n_cache: i32 = av1_get_palette_cache(xd, 1, color_cache.as_mut_ptr()) as i32;
    let mut out_cache_colors: [i32; 8] = [0; 8];
    let mut cache_color_found: [u8; 16] = [0; 16];
    let n_out_cache: i32 = av1_index_color_cache(
        color_cache.as_mut_ptr(),
        n_cache,
        colors_u,
        n,
        cache_color_found.as_mut_ptr(),
        out_cache_colors.as_mut_ptr(),
    ) as i32;
    let mut n_in_cache: i32 = 0;
    let mut i: i32 = 0;
    while i < n_cache && n_in_cache < n {
        let found: i32 = cache_color_found[i as usize] as i32;
        aom_write_bit(w, found);
        n_in_cache += found;
        i += 1;
    }
    delta_encode_palette_colors(out_cache_colors.as_mut_ptr(), n_out_cache, bit_depth, 0, w);
    let max_val: i32 = 1 << bit_depth;
    let mut zero_count: i32 = 0;
    let mut min_bits_v: i32 = 0;
    let bits_v: i32 =
        av1_get_palette_delta_bits_v(pmi, bit_depth, &raw mut zero_count, &raw mut min_bits_v);
    let rate_using_delta: i32 = 2 + bit_depth + (bits_v + 1) * (n - 1) - zero_count;
    let rate_using_raw: i32 = bit_depth * n;
    if rate_using_delta < rate_using_raw {
        if cfg!(debug_assertions) as i32 != 0 && !((*colors_v.offset(0) as i32) < 1 << bit_depth) {
            crate::platform::ferrisma_assert_fail(
                b"colors_v[0] < (1 << bit_depth)\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8 as *const core::ffi::c_char,
                741 as u32,
                (::core::mem::transmute::<[u8; 24], [core::ffi::c_char; 24]>(
                    *b"write_palette_colors_uv\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        aom_write_bit(w, 1);
        aom_write_literal(w, bits_v - min_bits_v, 2);
        aom_write_literal(w, *colors_v.offset(0) as i32, bit_depth);
        let mut i_0: i32 = 1;
        while i_0 < n {
            if cfg!(debug_assertions) as i32 != 0
                && !((*colors_v.offset(i_0 as isize) as i32) < 1 << bit_depth)
            {
                crate::platform::ferrisma_assert_fail(
                    b"colors_v[i] < (1 << bit_depth)\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8
                        as *const core::ffi::c_char,
                    746 as u32,
                    (::core::mem::transmute::<[u8; 24], [core::ffi::c_char; 24]>(
                        *b"write_palette_colors_uv\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            if *colors_v.offset(i_0 as isize) as i32 == *colors_v.offset((i_0 - 1) as isize) as i32
            {
                aom_write_literal(w, 0, bits_v);
            } else {
                let delta: i32 = abs(*colors_v.offset(i_0 as isize) as i32
                    - *colors_v.offset((i_0 - 1) as isize) as i32)
                    as i32;
                let sign_bit: i32 = ((*colors_v.offset(i_0 as isize) as i32)
                    < *colors_v.offset((i_0 - 1) as isize) as i32)
                    as i32;
                if delta <= max_val - delta {
                    aom_write_literal(w, delta, bits_v);
                    aom_write_bit(w, sign_bit);
                } else {
                    aom_write_literal(w, max_val - delta, bits_v);
                    aom_write_bit(w, (sign_bit == 0) as i32);
                }
            }
            i_0 += 1;
        }
    } else {
        aom_write_bit(w, 0);
        let mut i_1: i32 = 0;
        while i_1 < n {
            if cfg!(debug_assertions) as i32 != 0
                && !((*colors_v.offset(i_1 as isize) as i32) < 1 << bit_depth)
            {
                crate::platform::ferrisma_assert_fail(
                    b"colors_v[i] < (1 << bit_depth)\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8
                        as *const core::ffi::c_char,
                    764 as u32,
                    (::core::mem::transmute::<[u8; 24], [core::ffi::c_char; 24]>(
                        *b"write_palette_colors_uv\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            aom_write_literal(w, *colors_v.offset(i_1 as isize) as i32, bit_depth);
            i_1 += 1;
        }
    };
}
#[inline]
unsafe extern "C-unwind" fn write_palette_mode_info(
    cm: *const AV1_COMMON,
    xd: *const MACROBLOCKD,
    mbmi: *const MB_MODE_INFO,
    w: *mut aom_writer,
) {
    let num_planes: i32 = av1_num_planes(cm) as i32;
    let bsize: BLOCK_SIZE = (*mbmi).bsize;
    if cfg!(debug_assertions) as i32 != 0
        && av1_allow_palette((*cm).features.allow_screen_content_tools as i32, bsize) == 0
    {
        crate::platform::ferrisma_assert_fail(
            b"av1_allow_palette(cm->features.allow_screen_content_tools, bsize)\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8 as *const core::ffi::c_char,
            776 as u32,
            (::core::mem::transmute::<[u8; 24], [core::ffi::c_char; 24]>(
                *b"write_palette_mode_info\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let pmi: *const PALETTE_MODE_INFO = &(*mbmi).palette_mode_info;
    let bsize_ctx: i32 = av1_get_palette_bsize_ctx(bsize) as i32;
    if (*mbmi).mode as i32 == DC_PRED as i32 {
        let n: i32 = (*pmi).palette_size[0] as i32;
        let palette_y_mode_ctx: i32 = av1_get_palette_mode_ctx(xd) as i32;
        aom_write_symbol(
            w,
            (n > 0) as i32,
            ((*(*xd).tile_ctx).palette_y_mode_cdf[bsize_ctx as usize][palette_y_mode_ctx as usize])
                .as_mut_ptr(),
            2,
        );
        if n > 0 {
            aom_write_symbol(
                w,
                n - PALETTE_MIN_SIZE,
                ((*(*xd).tile_ctx).palette_y_size_cdf[bsize_ctx as usize]).as_mut_ptr(),
                PALETTE_SIZES as i32,
            );
            write_palette_colors_y(xd, pmi, (*(*cm).seq_params).bit_depth as i32, w);
        }
    }
    let uv_dc_pred: i32 = (num_planes > 1
        && (*mbmi).uv_mode as i32 == UV_DC_PRED as i32
        && (*xd).is_chroma_ref as i32 != 0) as i32;
    if uv_dc_pred != 0 {
        let n_0: i32 = (*pmi).palette_size[1] as i32;
        let palette_uv_mode_ctx: i32 = ((*pmi).palette_size[0] as i32 > 0) as i32;
        aom_write_symbol(
            w,
            (n_0 > 0) as i32,
            ((*(*xd).tile_ctx).palette_uv_mode_cdf[palette_uv_mode_ctx as usize]).as_mut_ptr(),
            2,
        );
        if n_0 > 0 {
            aom_write_symbol(
                w,
                n_0 - PALETTE_MIN_SIZE,
                ((*(*xd).tile_ctx).palette_uv_size_cdf[bsize_ctx as usize]).as_mut_ptr(),
                PALETTE_SIZES as i32,
            );
            write_palette_colors_uv(xd, pmi, (*(*cm).seq_params).bit_depth as i32, w);
        }
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_write_tx_type")]
pub unsafe extern "C-unwind" fn av1_write_tx_type(
    cm: *const AV1_COMMON,
    xd: *const MACROBLOCKD,
    tx_type: TX_TYPE,
    tx_size: TX_SIZE,
    w: *mut aom_writer,
) {
    let mbmi: *mut MB_MODE_INFO = *((*xd).mi).offset(0);
    let features: *const FeatureFlags = &(*cm).features;
    let is_inter: i32 = is_inter_block(mbmi) as i32;
    if get_ext_tx_types(tx_size, is_inter, (*features).reduced_tx_set_used as i32) > 1
        && ((*cm).seg.enabled == 0 && (*cm).quant_params.base_qindex > 0
            || (*cm).seg.enabled as i32 != 0 && (*xd).qindex[(*mbmi).segment_id() as usize] > 0)
        && (*mbmi).skip_txfm == 0
        && segfeature_active(
            &(*cm).seg,
            (*mbmi).segment_id(),
            SEG_LVL_SKIP as i32 as SEG_LVL_FEATURES,
        ) == 0
    {
        let ec_ctx: *mut FRAME_CONTEXT = (*xd).tile_ctx;
        let square_tx_size: TX_SIZE = txsize_sqr_map[tx_size as usize];
        let tx_set_type: TxSetType =
            av1_get_ext_tx_set_type(tx_size, is_inter, (*features).reduced_tx_set_used as i32)
                as TxSetType;
        let eset: i32 =
            get_ext_tx_set(tx_size, is_inter, (*features).reduced_tx_set_used as i32) as i32;
        if cfg!(debug_assertions) as i32 != 0 && !(eset > 0) {
            crate::platform::ferrisma_assert_fail(
                b"eset > 0\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8 as *const core::ffi::c_char,
                828 as u32,
                (::core::mem::transmute::<[u8; 18], [core::ffi::c_char; 18]>(
                    *b"av1_write_tx_type\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        if cfg!(debug_assertions) as i32 != 0
            && av1_ext_tx_used[tx_set_type as usize][tx_type as usize] == 0
        {
            crate::platform::ferrisma_assert_fail(
                b"av1_ext_tx_used[tx_set_type][tx_type]\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8 as *const core::ffi::c_char,
                829 as u32,
                (::core::mem::transmute::<[u8; 18], [core::ffi::c_char; 18]>(
                    *b"av1_write_tx_type\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        if is_inter != 0 {
            aom_write_symbol(
                w,
                av1_ext_tx_ind[tx_set_type as usize][tx_type as usize],
                ((*ec_ctx).inter_ext_tx_cdf[eset as usize][square_tx_size as usize]).as_mut_ptr(),
                av1_num_ext_tx_set[tx_set_type as usize],
            );
        } else {
            let mut intra_dir: PREDICTION_MODE = 0;
            if (*mbmi).filter_intra_mode_info.use_filter_intra != 0 {
                intra_dir =
                    fimode_to_intradir[(*mbmi).filter_intra_mode_info.filter_intra_mode as usize];
            } else {
                intra_dir = (*mbmi).mode;
            }
            aom_write_symbol(
                w,
                av1_ext_tx_ind[tx_set_type as usize][tx_type as usize],
                ((*ec_ctx).intra_ext_tx_cdf[eset as usize][square_tx_size as usize]
                    [intra_dir as usize])
                    .as_mut_ptr(),
                av1_num_ext_tx_set[tx_set_type as usize],
            );
        }
    }
}
#[inline]
unsafe extern "C-unwind" fn write_intra_y_mode_nonkf(
    frame_ctx: *mut FRAME_CONTEXT,
    bsize: BLOCK_SIZE,
    mode: PREDICTION_MODE,
    w: *mut aom_writer,
) {
    aom_write_symbol(
        w,
        mode as i32,
        ((*frame_ctx).y_mode_cdf[size_group_lookup[bsize as usize] as usize]).as_mut_ptr(),
        INTRA_MODES as i32,
    );
}
#[inline]
unsafe extern "C-unwind" fn write_intra_uv_mode(
    frame_ctx: *mut FRAME_CONTEXT,
    uv_mode: UV_PREDICTION_MODE,
    y_mode: PREDICTION_MODE,
    cfl_allowed: CFL_ALLOWED_TYPE,
    w: *mut aom_writer,
) {
    aom_write_symbol(
        w,
        uv_mode as i32,
        ((*frame_ctx).uv_mode_cdf[cfl_allowed as usize][y_mode as usize]).as_mut_ptr(),
        UV_INTRA_MODES as i32 - (cfl_allowed == 0) as i32,
    );
}
#[inline]
unsafe extern "C-unwind" fn write_cfl_alphas(
    ec_ctx: *mut FRAME_CONTEXT,
    idx: u8,
    joint_sign: i8,
    w: *mut aom_writer,
) {
    aom_write_symbol(
        w,
        joint_sign as i32,
        ((*ec_ctx).cfl_sign_cdf).as_mut_ptr(),
        CFL_SIGNS as i32 * CFL_SIGNS as i32 - 1,
    );
    if (joint_sign as i32 + 1) * 11 >> 5 != CFL_SIGN_ZERO as i32 {
        let cdf_u: *mut aom_cdf_prob = ((*ec_ctx).cfl_alpha_cdf
            [(joint_sign as i32 + 1 - CFL_SIGNS as i32) as usize])
            .as_mut_ptr();
        aom_write_symbol(
            w,
            idx as i32 >> CFL_ALPHABET_SIZE_LOG2,
            cdf_u,
            CFL_ALPHABET_SIZE,
        );
    }
    if joint_sign as i32 + 1 - CFL_SIGNS as i32 * ((joint_sign as i32 + 1) * 11 >> 5)
        != CFL_SIGN_ZERO as i32
    {
        let cdf_v: *mut aom_cdf_prob = ((*ec_ctx).cfl_alpha_cdf[((joint_sign as i32 + 1
            - CFL_SIGNS as i32 * ((joint_sign as i32 + 1) * 11 >> 5))
            * CFL_SIGNS as i32
            + ((joint_sign as i32 + 1) * 11 >> 5)
            - CFL_SIGNS as i32)
            as usize])
            .as_mut_ptr();
        aom_write_symbol(
            w,
            idx as i32 & CFL_ALPHABET_SIZE - 1,
            cdf_v,
            CFL_ALPHABET_SIZE,
        );
    }
}
#[inline]
unsafe extern "C-unwind" fn write_cdef(
    cm: *mut AV1_COMMON,
    xd: *mut MACROBLOCKD,
    w: *mut aom_writer,
    skip: i32,
) {
    if (*cm).features.coded_lossless as i32 != 0 || (*cm).features.allow_intrabc as i32 != 0 {
        return;
    }
    let sb_mask: i32 = (*(*cm).seq_params).mib_size - 1;
    let mi_row_in_sb: i32 = (*xd).mi_row & sb_mask;
    let mi_col_in_sb: i32 = (*xd).mi_col & sb_mask;
    if mi_row_in_sb == 0 && mi_col_in_sb == 0 {
        (*xd).cdef_transmitted[3] = 0 != 0;
        (*xd).cdef_transmitted[2] = (*xd).cdef_transmitted[3];
        (*xd).cdef_transmitted[1] = (*xd).cdef_transmitted[2];
        (*xd).cdef_transmitted[0] = (*xd).cdef_transmitted[1];
    }
    let cdef_size: i32 = 1 << 6 - MI_SIZE_LOG2;
    let index_mask: i32 = cdef_size;
    let cdef_unit_row_in_sb: i32 = ((*xd).mi_row & index_mask != 0) as i32;
    let cdef_unit_col_in_sb: i32 = ((*xd).mi_col & index_mask != 0) as i32;
    let index: i32 = if (*(*cm).seq_params).sb_size as i32 == BLOCK_128X128 as i32 {
        cdef_unit_col_in_sb + 2 * cdef_unit_row_in_sb
    } else {
        0
    };
    if !(*xd).cdef_transmitted[index as usize] && skip == 0 {
        let first_block_mask: i32 = !(cdef_size - 1);
        let mi_params: *const CommonModeInfoParams = &raw mut (*cm).mi_params;
        let grid_idx: i32 = get_mi_grid_idx(
            mi_params,
            (*xd).mi_row & first_block_mask,
            (*xd).mi_col & first_block_mask,
        ) as i32;
        let mbmi: *const MB_MODE_INFO = *((*mi_params).mi_grid_base).offset(grid_idx as isize);
        aom_write_literal(w, (*mbmi).cdef_strength() as i32, (*cm).cdef_info.cdef_bits);
        (*xd).cdef_transmitted[index as usize] = 1 != 0;
    }
}
#[inline]
unsafe extern "C-unwind" fn write_inter_segment_id(
    cpi: *mut AV1_COMP,
    xd: *mut MACROBLOCKD,
    w: *mut aom_writer,
    seg: *const segmentation,
    segp: *mut segmentation_probs,
    skip: i32,
    preskip: i32,
) {
    let mbmi: *mut MB_MODE_INFO = *((*xd).mi).offset(0);
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let mi_row: i32 = (*xd).mi_row;
    let mi_col: i32 = (*xd).mi_col;
    if (*seg).update_map != 0 {
        if preskip != 0 {
            if (*seg).segid_preskip == 0 {
                return;
            }
        } else {
            if (*seg).segid_preskip != 0 {
                return;
            }
            if skip != 0 {
                write_segment_id(cpi, xd, mbmi, w, seg, segp, 1);
                if (*seg).temporal_update != 0 {
                    (*mbmi).set_seg_id_predicted(0 as u8 as u8);
                }
                return;
            }
        }
        if (*seg).temporal_update != 0 {
            let pred_flag: i32 = (*mbmi).seg_id_predicted() as i32;
            let pred_cdf: *mut aom_cdf_prob = av1_get_pred_cdf_seg_id(segp, xd);
            aom_write_symbol(w, pred_flag, pred_cdf, 2);
            if pred_flag == 0 {
                write_segment_id(cpi, xd, mbmi, w, seg, segp, 0);
            }
            if pred_flag != 0 {
                set_spatial_segment_id(
                    &raw mut (*cm).mi_params,
                    (*(*cm).cur_frame).seg_map,
                    (*mbmi).bsize,
                    mi_row,
                    mi_col,
                    (*mbmi).segment_id(),
                );
            }
        } else {
            write_segment_id(cpi, xd, mbmi, w, seg, segp, 0);
        }
    }
}
#[inline]
unsafe extern "C-unwind" fn write_delta_q_params(
    cm: *mut AV1_COMMON,
    xd: *mut MACROBLOCKD,
    skip: i32,
    w: *mut aom_writer,
) {
    let delta_q_info: *const DeltaQInfo = &raw mut (*cm).delta_q_info;
    if (*delta_q_info).delta_q_present_flag != 0 {
        let mbmi: *const MB_MODE_INFO = *((*xd).mi).offset(0);
        let bsize: BLOCK_SIZE = (*mbmi).bsize;
        let super_block_upper_left: i32 = ((*xd).mi_row & (*(*cm).seq_params).mib_size - 1 == 0
            && (*xd).mi_col & (*(*cm).seq_params).mib_size - 1 == 0)
            as i32;
        if (bsize as i32 != (*(*cm).seq_params).sb_size as i32 || skip == 0)
            && super_block_upper_left != 0
        {
            if cfg!(debug_assertions) as i32 != 0 && !((*mbmi).current_qindex > 0) {
                crate::platform::ferrisma_assert_fail(
                    b"mbmi->current_qindex > 0\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8
                        as *const core::ffi::c_char,
                    974 as u32,
                    (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                        *b"write_delta_q_params\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            let reduced_delta_qindex: i32 =
                ((*mbmi).current_qindex - (*xd).current_base_qindex) / (*delta_q_info).delta_q_res;
            write_delta_qindex(xd, reduced_delta_qindex, w);
            (*xd).current_base_qindex = (*mbmi).current_qindex;
            if (*delta_q_info).delta_lf_present_flag != 0 {
                if (*delta_q_info).delta_lf_multi != 0 {
                    let frame_lf_count: i32 = if av1_num_planes(cm) > 1 {
                        FRAME_LF_COUNT
                    } else {
                        FRAME_LF_COUNT - 2
                    };
                    let mut lf_id: i32 = 0;
                    while lf_id < frame_lf_count {
                        let reduced_delta_lflevel: i32 = ((*mbmi).delta_lf[lf_id as usize] as i32
                            - (*xd).delta_lf[lf_id as usize] as i32)
                            / (*delta_q_info).delta_lf_res;
                        write_delta_lflevel(cm, xd, lf_id, reduced_delta_lflevel, 1, w);
                        (*xd).delta_lf[lf_id as usize] = (*mbmi).delta_lf[lf_id as usize];
                        lf_id += 1;
                    }
                } else {
                    let reduced_delta_lflevel_0: i32 = ((*mbmi).delta_lf_from_base as i32
                        - (*xd).delta_lf_from_base as i32)
                        / (*delta_q_info).delta_lf_res;
                    write_delta_lflevel(cm, xd, -1, reduced_delta_lflevel_0, 0, w);
                    (*xd).delta_lf_from_base = (*mbmi).delta_lf_from_base;
                }
            }
        }
    }
}
#[inline]
unsafe extern "C-unwind" fn write_intra_prediction_modes(
    cm: *const AV1_COMMON,
    xd: *mut MACROBLOCKD,
    is_keyframe: i32,
    w: *mut aom_writer,
) {
    let ec_ctx: *mut FRAME_CONTEXT = (*xd).tile_ctx;
    let mbmi: *const MB_MODE_INFO = *((*xd).mi).offset(0);
    let mode: PREDICTION_MODE = (*mbmi).mode;
    let bsize: BLOCK_SIZE = (*mbmi).bsize;
    if is_keyframe != 0 {
        let above_mi: *const MB_MODE_INFO = (*xd).above_mbmi;
        let left_mi: *const MB_MODE_INFO = (*xd).left_mbmi;
        write_intra_y_mode_kf(ec_ctx, mbmi, above_mi, left_mi, mode, w);
    } else {
        write_intra_y_mode_nonkf(ec_ctx, bsize, mode, w);
    }
    let use_angle_delta: i32 = av1_use_angle_delta(bsize) as i32;
    if use_angle_delta != 0 && av1_is_directional_mode(mode) != 0 {
        write_angle_delta(
            w,
            (*mbmi).angle_delta[PLANE_TYPE_Y as i32 as usize] as i32,
            ((*ec_ctx).angle_delta_cdf[(mode as i32 - V_PRED as i32) as usize]).as_mut_ptr(),
        );
    }
    if (*(*cm).seq_params).monochrome == 0 && (*xd).is_chroma_ref as i32 != 0 {
        let uv_mode: UV_PREDICTION_MODE = (*mbmi).uv_mode;
        write_intra_uv_mode(ec_ctx, uv_mode, mode, is_cfl_allowed(xd), w);
        if uv_mode as i32 == UV_CFL_PRED as i32 {
            write_cfl_alphas(ec_ctx, (*mbmi).cfl_alpha_idx, (*mbmi).cfl_alpha_signs, w);
        }
        let intra_mode: PREDICTION_MODE = get_uv_mode(uv_mode) as PREDICTION_MODE;
        if use_angle_delta != 0 && av1_is_directional_mode(intra_mode) != 0 {
            write_angle_delta(
                w,
                (*mbmi).angle_delta[PLANE_TYPE_UV as i32 as usize] as i32,
                ((*ec_ctx).angle_delta_cdf[(intra_mode as i32 - V_PRED as i32) as usize])
                    .as_mut_ptr(),
            );
        }
    }
    if av1_allow_palette((*cm).features.allow_screen_content_tools as i32, bsize) != 0 {
        write_palette_mode_info(cm, xd, mbmi, w);
    }
    write_filter_intra_mode_info(cm, xd, mbmi, w);
}
#[inline]
unsafe extern "C-unwind" fn mode_context_analyzer(
    mode_context: i16,
    rf: *const MV_REFERENCE_FRAME,
) -> i16 {
    if *rf.offset(1) as i32 <= INTRA_FRAME as i32 {
        return mode_context;
    }
    let newmv_ctx: i16 = (mode_context as i32 & NEWMV_CTX_MASK) as i16;
    let refmv_ctx: i16 = (mode_context as i32 >> REFMV_OFFSET & REFMV_CTX_MASK) as i16;
    let comp_ctx: i16 =
        compound_mode_ctx_map[(refmv_ctx as i32 >> 1) as usize][(if (newmv_ctx as i32) < 5 - 1 {
            newmv_ctx as i32
        } else {
            5 - 1
        }) as usize] as i16;
    return comp_ctx;
}
#[inline]
unsafe extern "C-unwind" fn get_ref_mv_from_stack(
    ref_idx: i32,
    ref_frame: *const MV_REFERENCE_FRAME,
    ref_mv_idx: i32,
    mbmi_ext_frame: *const MB_MODE_INFO_EXT_FRAME,
) -> int_mv {
    let ref_frame_type: i8 = av1_ref_frame_type(ref_frame) as i8;
    let curr_ref_mv_stack: *const CANDIDATE_MV = ((*mbmi_ext_frame).ref_mv_stack).as_ptr();
    if *ref_frame.offset(1) as i32 > INTRA_FRAME as i32 {
        if cfg!(debug_assertions) as i32 != 0 && !(ref_idx == 0 || ref_idx == 1) {
            crate::platform::ferrisma_assert_fail(
                b"ref_idx == 0 || ref_idx == 1\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8 as *const core::ffi::c_char,
                1069 as u32,
                (::core::mem::transmute::<[u8; 22], [core::ffi::c_char; 22]>(
                    *b"get_ref_mv_from_stack\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        return if ref_idx != 0 {
            (*curr_ref_mv_stack.offset(ref_mv_idx as isize)).comp_mv
        } else {
            (*curr_ref_mv_stack.offset(ref_mv_idx as isize)).this_mv
        };
    }
    if cfg!(debug_assertions) as i32 != 0 && !(ref_idx == 0) {
        crate::platform::ferrisma_assert_fail(
            b"ref_idx == 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8 as *const core::ffi::c_char,
            1074 as u32,
            (::core::mem::transmute::<[u8; 22], [core::ffi::c_char; 22]>(
                *b"get_ref_mv_from_stack\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    return if ref_mv_idx < (*mbmi_ext_frame).ref_mv_count as i32 {
        (*curr_ref_mv_stack.offset(ref_mv_idx as isize)).this_mv
    } else {
        (*mbmi_ext_frame).global_mvs[ref_frame_type as usize]
    };
}
#[inline]
unsafe extern "C-unwind" fn get_ref_mv(x: *const MACROBLOCK, ref_idx: i32) -> int_mv {
    let xd: *const MACROBLOCKD = &(*x).e_mbd;
    let mbmi: *const MB_MODE_INFO = *((*xd).mi).offset(0);
    let mut ref_mv_idx: i32 = (*mbmi).ref_mv_idx() as i32;
    if (*mbmi).mode as i32 == NEAR_NEWMV as i32 || (*mbmi).mode as i32 == NEW_NEARMV as i32 {
        if cfg!(debug_assertions) as i32 != 0 && has_second_ref(mbmi) == 0 {
            crate::platform::ferrisma_assert_fail(
                b"has_second_ref(mbmi)\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8 as *const core::ffi::c_char,
                1085 as u32,
                (::core::mem::transmute::<[u8; 11], [core::ffi::c_char; 11]>(*b"get_ref_mv\0"))
                    .as_ptr(),
            );
        } else {
        };
        ref_mv_idx += 1;
    }
    return get_ref_mv_from_stack(
        ref_idx,
        ((*mbmi).ref_frame).as_ptr(),
        ref_mv_idx,
        (*x).mbmi_ext_frame,
    );
}
#[inline]
unsafe extern "C-unwind" fn pack_inter_mode_mvs(
    cpi: *mut AV1_COMP,
    td: *mut ThreadData,
    w: *mut aom_writer,
) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let x: *mut MACROBLOCK = &raw mut (*td).mb;
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let ec_ctx: *mut FRAME_CONTEXT = (*xd).tile_ctx;
    let seg: *const segmentation = &raw mut (*cm).seg;
    let segp: *mut segmentation_probs = &raw mut (*ec_ctx).seg;
    let mbmi: *const MB_MODE_INFO = *((*xd).mi).offset(0);
    let mbmi_ext_frame: *const MB_MODE_INFO_EXT_FRAME = (*x).mbmi_ext_frame;
    let mode: PREDICTION_MODE = (*mbmi).mode;
    let segment_id: u8 = (*mbmi).segment_id();
    let bsize: BLOCK_SIZE = (*mbmi).bsize;
    let allow_hp: i32 = (*cm).features.allow_high_precision_mv as i32;
    let is_inter: i32 = is_inter_block(mbmi) as i32;
    let is_compound: i32 = has_second_ref(mbmi) as i32;
    let mut ref_0: i32 = 0;
    write_inter_segment_id(cpi, xd, w, seg, segp, 0, 1);
    write_skip_mode(cm, xd, segment_id, mbmi, w);
    if cfg!(debug_assertions) as i32 != 0
        && !((*mbmi).skip_mode() == 0 || (*mbmi).skip_txfm as i32 != 0)
    {
        crate::platform::ferrisma_assert_fail(
            b"IMPLIES(mbmi->skip_mode, mbmi->skip_txfm)\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8 as *const core::ffi::c_char,
            1114 as u32,
            (::core::mem::transmute::<[u8; 20], [core::ffi::c_char; 20]>(
                *b"pack_inter_mode_mvs\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let skip: i32 = if (*mbmi).skip_mode() as i32 != 0 {
        1
    } else {
        write_skip(cm, xd, segment_id, mbmi, w) as i32
    };
    write_inter_segment_id(cpi, xd, w, seg, segp, skip, 0);
    write_cdef(cm, xd, w, skip);
    write_delta_q_params(cm, xd, skip, w);
    if (*mbmi).skip_mode() == 0 {
        write_is_inter(cm, xd, (*mbmi).segment_id(), w, is_inter);
    }
    if (*mbmi).skip_mode() != 0 {
        return;
    }
    if is_inter == 0 {
        write_intra_prediction_modes(cm, xd, 0, w);
    } else {
        let mut mode_ctx: i16 = 0;
        av1_collect_neighbors_ref_counts(xd);
        write_ref_frames(cm, xd, w);
        mode_ctx =
            mode_context_analyzer((*mbmi_ext_frame).mode_context, ((*mbmi).ref_frame).as_ptr());
        if segfeature_active(seg, segment_id, SEG_LVL_SKIP as i32 as SEG_LVL_FEATURES) == 0 {
            if is_inter_compound_mode(mode) != 0 {
                write_inter_compound_mode(xd, w, mode, mode_ctx);
            } else if is_inter_singleref_mode(mode) != 0 {
                write_inter_mode(w, mode, ec_ctx, mode_ctx);
            }
            if mode as i32 == NEWMV as i32
                || mode as i32 == NEW_NEWMV as i32
                || have_nearmv_in_inter_mode(mode) != 0
            {
                write_drl_idx(ec_ctx, mbmi, mbmi_ext_frame, w);
            } else {
                if cfg!(debug_assertions) as i32 != 0 && !((*mbmi).ref_mv_idx() as i32 == 0) {
                    crate::platform::ferrisma_assert_fail(
                        b"mbmi->ref_mv_idx == 0\0" as *const u8 as *const core::ffi::c_char,
                        b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8
                            as *const core::ffi::c_char,
                        1150 as u32,
                        (::core::mem::transmute::<[u8; 20], [core::ffi::c_char; 20]>(
                            *b"pack_inter_mode_mvs\0",
                        ))
                        .as_ptr(),
                    );
                } else {
                };
            }
        }
        if mode as i32 == NEWMV as i32 || mode as i32 == NEW_NEWMV as i32 {
            ref_0 = 0;
            while ref_0 < 1 + is_compound {
                let nmvc: *mut nmv_context = &raw mut (*ec_ctx).nmvc;
                let ref_mv: int_mv = get_ref_mv(x, ref_0) as int_mv;
                av1_encode_mv(
                    cpi,
                    w,
                    td,
                    &(*((*mbmi).mv).as_ptr().offset(ref_0 as isize)).as_mv,
                    &ref_mv.as_mv,
                    nmvc,
                    allow_hp,
                );
                ref_0 += 1;
            }
        } else if mode as i32 == NEAREST_NEWMV as i32 || mode as i32 == NEAR_NEWMV as i32 {
            let nmvc_0: *mut nmv_context = &raw mut (*ec_ctx).nmvc;
            let ref_mv_0: int_mv = get_ref_mv(x, 1) as int_mv;
            av1_encode_mv(
                cpi,
                w,
                td,
                &(*((*mbmi).mv).as_ptr().offset(1)).as_mv,
                &ref_mv_0.as_mv,
                nmvc_0,
                allow_hp,
            );
        } else if mode as i32 == NEW_NEARESTMV as i32 || mode as i32 == NEW_NEARMV as i32 {
            let nmvc_1: *mut nmv_context = &raw mut (*ec_ctx).nmvc;
            let ref_mv_1: int_mv = get_ref_mv(x, 0) as int_mv;
            av1_encode_mv(
                cpi,
                w,
                td,
                &(*((*mbmi).mv).as_ptr().offset(0)).as_mv,
                &ref_mv_1.as_mv,
                nmvc_1,
                allow_hp,
            );
        }
        if (*cpi).common.current_frame.reference_mode as i32 != COMPOUND_REFERENCE as i32
            && (*(*cpi).common.seq_params).enable_interintra_compound as i32 != 0
            && is_interintra_allowed(mbmi) != 0
        {
            let interintra: i32 = ((*mbmi).ref_frame[1] as i32 == INTRA_FRAME as i32) as i32;
            let bsize_group: i32 = size_group_lookup[bsize as usize] as i32;
            aom_write_symbol(
                w,
                interintra,
                ((*ec_ctx).interintra_cdf[bsize_group as usize]).as_mut_ptr(),
                2,
            );
            if interintra != 0 {
                aom_write_symbol(
                    w,
                    (*mbmi).interintra_mode as i32,
                    ((*ec_ctx).interintra_mode_cdf[bsize_group as usize]).as_mut_ptr(),
                    INTERINTRA_MODES as i32,
                );
                if av1_is_wedge_used(bsize) != 0 {
                    aom_write_symbol(
                        w,
                        (*mbmi).use_wedge_interintra() as i32,
                        ((*ec_ctx).wedge_interintra_cdf[bsize as usize]).as_mut_ptr(),
                        2,
                    );
                    if (*mbmi).use_wedge_interintra() != 0 {
                        aom_write_symbol(
                            w,
                            (*mbmi).interintra_wedge_index as i32,
                            ((*ec_ctx).wedge_idx_cdf[bsize as usize]).as_mut_ptr(),
                            MAX_WEDGE_TYPES,
                        );
                    }
                }
            }
        }
        if (*mbmi).ref_frame[1] as i32 != INTRA_FRAME as i32 {
            write_motion_mode(cm, xd, mbmi, w);
        }
        if has_second_ref(mbmi) != 0 {
            let masked_compound_used: i32 = (is_any_masked_compound_used(bsize) != 0
                && (*(*cm).seq_params).enable_masked_compound as i32 != 0)
                as i32;
            if masked_compound_used != 0 {
                let ctx_comp_group_idx: i32 = get_comp_group_idx_context(xd) as i32;
                aom_write_symbol(
                    w,
                    (*mbmi).comp_group_idx() as i32,
                    ((*ec_ctx).comp_group_idx_cdf[ctx_comp_group_idx as usize]).as_mut_ptr(),
                    2,
                );
            } else {
                if cfg!(debug_assertions) as i32 != 0 && !((*mbmi).comp_group_idx() as i32 == 0) {
                    crate::platform::ferrisma_assert_fail(
                        b"mbmi->comp_group_idx == 0\0" as *const u8 as *const core::ffi::c_char,
                        b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8
                            as *const core::ffi::c_char,
                        1207 as u32,
                        (::core::mem::transmute::<[u8; 20], [core::ffi::c_char; 20]>(
                            *b"pack_inter_mode_mvs\0",
                        ))
                        .as_ptr(),
                    );
                } else {
                };
            }
            if (*mbmi).comp_group_idx() as i32 == 0 {
                if (*mbmi).compound_idx() != 0 {
                    if cfg!(debug_assertions) as i32 != 0
                        && !((*mbmi).interinter_comp.type_0 as i32 == COMPOUND_AVERAGE as i32)
                    {
                        crate::platform::ferrisma_assert_fail(
                            b"mbmi->interinter_comp.type == COMPOUND_AVERAGE\0" as *const u8
                                as *const core::ffi::c_char,
                            b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8
                                as *const core::ffi::c_char,
                            1212 as u32,
                            (::core::mem::transmute::<[u8; 20], [core::ffi::c_char; 20]>(
                                *b"pack_inter_mode_mvs\0",
                            ))
                            .as_ptr(),
                        );
                    } else {
                    };
                }
                if (*(*cm).seq_params).order_hint_info.enable_dist_wtd_comp != 0 {
                    let comp_index_ctx: i32 = get_comp_index_context(cm, xd) as i32;
                    aom_write_symbol(
                        w,
                        (*mbmi).compound_idx() as i32,
                        ((*ec_ctx).compound_index_cdf[comp_index_ctx as usize]).as_mut_ptr(),
                        2,
                    );
                } else {
                    if cfg!(debug_assertions) as i32 != 0 && !((*mbmi).compound_idx() as i32 == 1) {
                        crate::platform::ferrisma_assert_fail(
                            b"mbmi->compound_idx == 1\0" as *const u8 as *const core::ffi::c_char,
                            b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8
                                as *const core::ffi::c_char,
                            1219 as u32,
                            (::core::mem::transmute::<[u8; 20], [core::ffi::c_char; 20]>(
                                *b"pack_inter_mode_mvs\0",
                            ))
                            .as_ptr(),
                        );
                    } else {
                    };
                }
            } else {
                if cfg!(debug_assertions) as i32 != 0
                    && !((*cpi).common.current_frame.reference_mode as i32
                        != SINGLE_REFERENCE as i32
                        && is_inter_compound_mode((*mbmi).mode) != 0
                        && (*mbmi).motion_mode as i32 == SIMPLE_TRANSLATION as i32)
                {
                    crate::platform::ferrisma_assert_fail(
                        b"cpi->common.current_frame.reference_mode != SINGLE_REFERENCE && is_inter_compound_mode(mbmi->mode) && mbmi->motion_mode == SIMPLE_TRANSLATION\0"
                            as *const u8 as *const core::ffi::c_char,
                        b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8
                            as *const core::ffi::c_char,
                        1224 as u32,
                        (::core::mem::transmute::<
                            [u8; 20],
                            [core::ffi::c_char; 20],
                        >(*b"pack_inter_mode_mvs\0"))
                            .as_ptr(),
                    );
                } else {
                };
                if cfg!(debug_assertions) as i32 != 0 && masked_compound_used == 0 {
                    crate::platform::ferrisma_assert_fail(
                        b"masked_compound_used\0" as *const u8 as *const core::ffi::c_char,
                        b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8
                            as *const core::ffi::c_char,
                        1225 as u32,
                        (::core::mem::transmute::<[u8; 20], [core::ffi::c_char; 20]>(
                            *b"pack_inter_mode_mvs\0",
                        ))
                        .as_ptr(),
                    );
                } else {
                };
                if cfg!(debug_assertions) as i32 != 0
                    && !((*mbmi).interinter_comp.type_0 as i32 == COMPOUND_WEDGE as i32
                        || (*mbmi).interinter_comp.type_0 as i32 == COMPOUND_DIFFWTD as i32)
                {
                    crate::platform::ferrisma_assert_fail(
                        b"mbmi->interinter_comp.type == COMPOUND_WEDGE || mbmi->interinter_comp.type == COMPOUND_DIFFWTD\0"
                            as *const u8 as *const core::ffi::c_char,
                        b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8
                            as *const core::ffi::c_char,
                        1228 as u32,
                        (::core::mem::transmute::<
                            [u8; 20],
                            [core::ffi::c_char; 20],
                        >(*b"pack_inter_mode_mvs\0"))
                            .as_ptr(),
                    );
                } else {
                };
                if is_interinter_compound_used(COMPOUND_WEDGE as i32 as COMPOUND_TYPE, bsize) != 0 {
                    aom_write_symbol(
                        w,
                        (*mbmi).interinter_comp.type_0 as i32 - COMPOUND_WEDGE as i32,
                        ((*ec_ctx).compound_type_cdf[bsize as usize]).as_mut_ptr(),
                        MASKED_COMPOUND_TYPES as i32,
                    );
                }
                if (*mbmi).interinter_comp.type_0 as i32 == COMPOUND_WEDGE as i32 {
                    if cfg!(debug_assertions) as i32 != 0
                        && is_interinter_compound_used(
                            COMPOUND_WEDGE as i32 as COMPOUND_TYPE,
                            bsize,
                        ) == 0
                    {
                        crate::platform::ferrisma_assert_fail(
                            b"is_interinter_compound_used(COMPOUND_WEDGE, bsize)\0" as *const u8
                                as *const core::ffi::c_char,
                            b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8
                                as *const core::ffi::c_char,
                            1236 as u32,
                            (::core::mem::transmute::<[u8; 20], [core::ffi::c_char; 20]>(
                                *b"pack_inter_mode_mvs\0",
                            ))
                            .as_ptr(),
                        );
                    } else {
                    };
                    aom_write_symbol(
                        w,
                        (*mbmi).interinter_comp.wedge_index as i32,
                        ((*ec_ctx).wedge_idx_cdf[bsize as usize]).as_mut_ptr(),
                        MAX_WEDGE_TYPES,
                    );
                    aom_write_bit(w, (*mbmi).interinter_comp.wedge_sign as i32);
                } else {
                    if cfg!(debug_assertions) as i32 != 0
                        && !((*mbmi).interinter_comp.type_0 as i32 == COMPOUND_DIFFWTD as i32)
                    {
                        crate::platform::ferrisma_assert_fail(
                            b"mbmi->interinter_comp.type == COMPOUND_DIFFWTD\0" as *const u8
                                as *const core::ffi::c_char,
                            b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8
                                as *const core::ffi::c_char,
                            1241 as u32,
                            (::core::mem::transmute::<[u8; 20], [core::ffi::c_char; 20]>(
                                *b"pack_inter_mode_mvs\0",
                            ))
                            .as_ptr(),
                        );
                    } else {
                    };
                    aom_write_literal(
                        w,
                        (*mbmi).interinter_comp.mask_type as i32,
                        MAX_DIFFWTD_MASK_BITS,
                    );
                }
            }
        }
        write_mb_interp_filter(cm, td, w);
    };
}
#[inline]
unsafe extern "C-unwind" fn write_intrabc_info(
    xd: *mut MACROBLOCKD,
    mbmi_ext_frame: *const MB_MODE_INFO_EXT_FRAME,
    w: *mut aom_writer,
) {
    let mbmi: *const MB_MODE_INFO = *((*xd).mi).offset(0);
    let use_intrabc: i32 = is_intrabc_block(mbmi);
    let ec_ctx: *mut FRAME_CONTEXT = (*xd).tile_ctx;
    aom_write_symbol(w, use_intrabc, ((*ec_ctx).intrabc_cdf).as_mut_ptr(), 2);
    if use_intrabc != 0 {
        if cfg!(debug_assertions) as i32 != 0 && !((*mbmi).mode as i32 == DC_PRED as i32) {
            crate::platform::ferrisma_assert_fail(
                b"mbmi->mode == DC_PRED\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8 as *const core::ffi::c_char,
                1259 as u32,
                (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(
                    *b"write_intrabc_info\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        if cfg!(debug_assertions) as i32 != 0 && !((*mbmi).uv_mode as i32 == UV_DC_PRED as i32) {
            crate::platform::ferrisma_assert_fail(
                b"mbmi->uv_mode == UV_DC_PRED\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8 as *const core::ffi::c_char,
                1260 as u32,
                (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(
                    *b"write_intrabc_info\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        if cfg!(debug_assertions) as i32 != 0
            && !((*mbmi).motion_mode as i32 == SIMPLE_TRANSLATION as i32)
        {
            crate::platform::ferrisma_assert_fail(
                b"mbmi->motion_mode == SIMPLE_TRANSLATION\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8 as *const core::ffi::c_char,
                1261 as u32,
                (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(
                    *b"write_intrabc_info\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        let mut dv_ref: int_mv = (*mbmi_ext_frame).ref_mv_stack[0].this_mv;
        av1_encode_dv(
            w,
            &(*((*mbmi).mv).as_ptr().offset(0)).as_mv,
            &raw mut dv_ref.as_mv,
            &raw mut (*ec_ctx).ndvc,
        );
    }
}
#[inline]
unsafe extern "C-unwind" fn write_mb_modes_kf(
    cpi: *mut AV1_COMP,
    xd: *mut MACROBLOCKD,
    mbmi_ext_frame: *const MB_MODE_INFO_EXT_FRAME,
    w: *mut aom_writer,
) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let ec_ctx: *mut FRAME_CONTEXT = (*xd).tile_ctx;
    let seg: *const segmentation = &raw mut (*cm).seg;
    let segp: *mut segmentation_probs = &raw mut (*ec_ctx).seg;
    let mbmi: *const MB_MODE_INFO = *((*xd).mi).offset(0);
    if (*seg).segid_preskip as i32 != 0 && (*seg).update_map as i32 != 0 {
        write_segment_id(cpi, xd, mbmi, w, seg, segp, 0);
    }
    let skip: i32 = write_skip(cm, xd, (*mbmi).segment_id(), mbmi, w) as i32;
    if (*seg).segid_preskip == 0 && (*seg).update_map as i32 != 0 {
        write_segment_id(cpi, xd, mbmi, w, seg, segp, skip);
    }
    write_cdef(cm, xd, w, skip);
    write_delta_q_params(cm, xd, skip, w);
    if av1_allow_intrabc(cm) != 0 {
        write_intrabc_info(xd, mbmi_ext_frame, w);
        if is_intrabc_block(mbmi) != 0 {
            return;
        }
    }
    write_intra_prediction_modes(cm, xd, 1, w);
}
#[inline]
unsafe extern "C-unwind" fn write_mbmi_b(
    cpi: *mut AV1_COMP,
    td: *mut ThreadData,
    w: *mut aom_writer,
) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let xd: *mut MACROBLOCKD = &raw mut (*td).mb.e_mbd;
    let m: *mut MB_MODE_INFO = *((*xd).mi).offset(0);
    if frame_is_intra_only(cm) != 0 {
        write_mb_modes_kf(cpi, xd, (*td).mb.mbmi_ext_frame, w);
    } else {
        set_ref_ptrs(cm, xd, (*m).ref_frame[0], (*m).ref_frame[1]);
        pack_inter_mode_mvs(cpi, td, w);
    };
}
#[inline]
unsafe extern "C-unwind" fn write_inter_txb_coeff(
    cm: *mut AV1_COMMON,
    x: *mut MACROBLOCK,
    mbmi: *mut MB_MODE_INFO,
    w: *mut aom_writer,
    tok: *mut *const TokenExtra,
    tok_end: *const TokenExtra,
    token_stats: *mut TOKEN_STATS,
    row: i32,
    col: i32,
    block: *mut i32,
    plane: i32,
) {
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let pd: *const macroblockd_plane =
        &raw mut *((*xd).plane).as_mut_ptr().offset(plane as isize) as *mut macroblockd_plane;
    let bsize: BLOCK_SIZE = (*mbmi).bsize;
    if cfg!(debug_assertions) as i32 != 0 && !((bsize as i32) < BLOCK_SIZES_ALL as i32) {
        crate::platform::ferrisma_assert_fail(
            b"bsize < BLOCK_SIZES_ALL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8 as *const core::ffi::c_char,
            1403 as u32,
            (::core::mem::transmute::<[u8; 22], [core::ffi::c_char; 22]>(
                *b"write_inter_txb_coeff\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let ss_x: i32 = (*pd).subsampling_x;
    let ss_y: i32 = (*pd).subsampling_y;
    let plane_bsize: BLOCK_SIZE = get_plane_block_size(bsize, ss_x, ss_y) as BLOCK_SIZE;
    if cfg!(debug_assertions) as i32 != 0 && !((plane_bsize as i32) < BLOCK_SIZES_ALL as i32) {
        crate::platform::ferrisma_assert_fail(
            b"plane_bsize < BLOCK_SIZES_ALL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8 as *const core::ffi::c_char,
            1407 as u32,
            (::core::mem::transmute::<[u8; 22], [core::ffi::c_char; 22]>(
                *b"write_inter_txb_coeff\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let max_tx_size: TX_SIZE = get_vartx_max_txsize(xd, plane_bsize, plane) as TX_SIZE;
    let step: i32 =
        tx_size_wide_unit[max_tx_size as usize] * tx_size_high_unit[max_tx_size as usize];
    let bkw: i32 = tx_size_wide_unit[max_tx_size as usize];
    let bkh: i32 = tx_size_high_unit[max_tx_size as usize];
    let max_unit_bsize: BLOCK_SIZE = get_plane_block_size(BLOCK_64X64, ss_x, ss_y) as BLOCK_SIZE;
    let num_4x4_w: i32 = mi_size_wide[plane_bsize as usize] as i32;
    let num_4x4_h: i32 = mi_size_high[plane_bsize as usize] as i32;
    let mu_blocks_wide: i32 = mi_size_wide[max_unit_bsize as usize] as i32;
    let mu_blocks_high: i32 = mi_size_high[max_unit_bsize as usize] as i32;
    let unit_height: i32 = if mu_blocks_high + (row >> ss_y) < num_4x4_h {
        mu_blocks_high + (row >> ss_y)
    } else {
        num_4x4_h
    };
    let unit_width: i32 = if mu_blocks_wide + (col >> ss_x) < num_4x4_w {
        mu_blocks_wide + (col >> ss_x)
    } else {
        num_4x4_w
    };
    let mut blk_row: i32 = row >> ss_y;
    while blk_row < unit_height {
        let mut blk_col: i32 = col >> ss_x;
        while blk_col < unit_width {
            pack_txb_tokens(
                w,
                cm,
                x,
                tok,
                tok_end,
                xd,
                mbmi,
                plane,
                plane_bsize,
                (*(*cm).seq_params).bit_depth,
                *block,
                blk_row,
                blk_col,
                max_tx_size,
                token_stats,
            );
            *block += step;
            blk_col += bkw;
        }
        blk_row += bkh;
    }
}
#[inline]
unsafe extern "C-unwind" fn write_tokens_b(
    cpi: *mut AV1_COMP,
    x: *mut MACROBLOCK,
    w: *mut aom_writer,
    tok: *mut *const TokenExtra,
    tok_end: *const TokenExtra,
) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let mbmi: *mut MB_MODE_INFO = *((*xd).mi).offset(0);
    let bsize: BLOCK_SIZE = (*mbmi).bsize;
    if cfg!(debug_assertions) as i32 != 0 && (*mbmi).skip_txfm != 0 {
        crate::platform::ferrisma_assert_fail(
            b"!mbmi->skip_txfm\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8 as *const core::ffi::c_char,
            1439 as u32,
            (::core::mem::transmute::<[u8; 15], [core::ffi::c_char; 15]>(*b"write_tokens_b\0"))
                .as_ptr(),
        );
    } else {
    };
    let is_inter: i32 = is_inter_block(mbmi) as i32;
    if is_inter == 0 {
        av1_write_intra_coeffs_mb(cm, x, w, bsize);
    } else {
        let mut block: [i32; 3] = [0; 3];
        if cfg!(debug_assertions) as i32 != 0
            && !(bsize as i32
                == get_plane_block_size(
                    bsize,
                    (*xd).plane[0].subsampling_x,
                    (*xd).plane[0].subsampling_y,
                ) as i32)
        {
            crate::platform::ferrisma_assert_fail(
                b"bsize == get_plane_block_size(bsize, xd->plane[0].subsampling_x, xd->plane[0].subsampling_y)\0"
                    as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8
                    as *const core::ffi::c_char,
                1447 as u32,
                (::core::mem::transmute::<
                    [u8; 15],
                    [core::ffi::c_char; 15],
                >(*b"write_tokens_b\0"))
                    .as_ptr(),
            );
        } else {
        };
        let num_4x4_w: i32 = mi_size_wide[bsize as usize] as i32;
        let num_4x4_h: i32 = mi_size_high[bsize as usize] as i32;
        let mut token_stats: TOKEN_STATS = TOKEN_STATS { cost: 0 };
        init_token_stats(&raw mut token_stats);
        let max_unit_bsize: BLOCK_SIZE = BLOCK_64X64;
        if cfg!(debug_assertions) as i32 != 0
            && !(max_unit_bsize as i32
                == get_plane_block_size(
                    BLOCK_64X64,
                    (*xd).plane[0].subsampling_x,
                    (*xd).plane[0].subsampling_y,
                ) as i32)
        {
            crate::platform::ferrisma_assert_fail(
                b"max_unit_bsize == get_plane_block_size(BLOCK_64X64, xd->plane[0].subsampling_x, xd->plane[0].subsampling_y)\0"
                    as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8
                    as *const core::ffi::c_char,
                1456 as u32,
                (::core::mem::transmute::<
                    [u8; 15],
                    [core::ffi::c_char; 15],
                >(*b"write_tokens_b\0"))
                    .as_ptr(),
            );
        } else {
        };
        let mut mu_blocks_wide: i32 = mi_size_wide[max_unit_bsize as usize] as i32;
        let mut mu_blocks_high: i32 = mi_size_high[max_unit_bsize as usize] as i32;
        mu_blocks_wide = if num_4x4_w < mu_blocks_wide {
            num_4x4_w
        } else {
            mu_blocks_wide
        };
        mu_blocks_high = if num_4x4_h < mu_blocks_high {
            num_4x4_h
        } else {
            mu_blocks_high
        };
        let num_planes: i32 = av1_num_planes(cm) as i32;
        let mut row: i32 = 0;
        while row < num_4x4_h {
            let mut col: i32 = 0;
            while col < num_4x4_w {
                let mut plane: i32 = 0;
                while plane < num_planes {
                    if plane != 0 && !(*xd).is_chroma_ref {
                        break;
                    }
                    write_inter_txb_coeff(
                        cm,
                        x,
                        mbmi,
                        w,
                        tok,
                        tok_end,
                        &raw mut token_stats,
                        row,
                        col,
                        &raw mut *block.as_mut_ptr().offset(plane as isize),
                        plane,
                    );
                    plane += 1;
                }
                col += mu_blocks_wide;
            }
            row += mu_blocks_high;
        }
    };
}
#[inline]
unsafe extern "C-unwind" fn write_modes_b(
    cpi: *mut AV1_COMP,
    td: *mut ThreadData,
    tile: *const TileInfo,
    w: *mut aom_writer,
    tok: *mut *const TokenExtra,
    tok_end: *const TokenExtra,
    mi_row: i32,
    mi_col: i32,
) {
    let cm: *const AV1_COMMON = &raw mut (*cpi).common;
    let mi_params: *const CommonModeInfoParams = &(*cm).mi_params;
    let xd: *mut MACROBLOCKD = &raw mut (*td).mb.e_mbd;
    let tile_ctx: *mut FRAME_CONTEXT = (*xd).tile_ctx;
    let grid_idx: i32 = mi_row * (*mi_params).mi_stride + mi_col;
    (*xd).mi = ((*mi_params).mi_grid_base).offset(grid_idx as isize);
    (*td).mb.mbmi_ext_frame = ((*cpi).mbmi_ext_info.frame_base).offset(get_mi_ext_idx(
        mi_row,
        mi_col,
        (*cm).mi_params.mi_alloc_bsize,
        (*cpi).mbmi_ext_info.stride,
    ) as isize);
    (*xd).tx_type_map = ((*mi_params).tx_type_map).offset(grid_idx as isize) as *mut u8;
    (*xd).tx_type_map_stride = (*mi_params).mi_stride;
    let mbmi: *const MB_MODE_INFO = *((*xd).mi).offset(0);
    let bsize: BLOCK_SIZE = (*mbmi).bsize;
    if cfg!(debug_assertions) as i32 != 0
        && !(bsize as i32 <= (*(*cm).seq_params).sb_size as i32
            || bsize as i32 >= BLOCK_SIZES as i32 && (bsize as i32) < BLOCK_SIZES_ALL as i32)
    {
        crate::platform::ferrisma_assert_fail(
            b"bsize <= cm->seq_params->sb_size || (bsize >= BLOCK_SIZES && bsize < BLOCK_SIZES_ALL)\0"
                as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8
                as *const core::ffi::c_char,
            1505 as u32,
            (::core::mem::transmute::<
                [u8; 14],
                [core::ffi::c_char; 14],
            >(*b"write_modes_b\0"))
                .as_ptr(),
        );
    } else {
    };
    let bh: i32 = mi_size_high[bsize as usize] as i32;
    let bw: i32 = mi_size_wide[bsize as usize] as i32;
    set_mi_row_col(
        xd,
        tile,
        mi_row,
        bh,
        mi_col,
        bw,
        (*mi_params).mi_rows,
        (*mi_params).mi_cols,
    );
    (*xd).above_txfm_context =
        (*((*cm).above_contexts.txfm).offset((*tile).tile_row as isize)).offset(mi_col as isize);
    (*xd).left_txfm_context = ((*xd).left_txfm_context_buffer)
        .as_mut_ptr()
        .offset((mi_row & MAX_MIB_MASK) as isize);
    write_mbmi_b(cpi, td, w);
    let mut plane: i32 = 0;
    while plane
        < (if 2 < av1_num_planes(cm) {
            2
        } else {
            av1_num_planes(cm)
        })
    {
        let palette_size_plane: u8 = (*mbmi).palette_mode_info.palette_size[plane as usize];
        if cfg!(debug_assertions) as i32 != 0
            && !((*mbmi).skip_mode() == 0 || palette_size_plane == 0)
        {
            crate::platform::ferrisma_assert_fail(
                b"!mbmi->skip_mode || !palette_size_plane\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8 as *const core::ffi::c_char,
                1521 as u32,
                (::core::mem::transmute::<[u8; 14], [core::ffi::c_char; 14]>(*b"write_modes_b\0"))
                    .as_ptr(),
            );
        } else {
        };
        if palette_size_plane as i32 > 0 {
            if cfg!(debug_assertions) as i32 != 0 && !((*mbmi).use_intrabc() as i32 == 0) {
                crate::platform::ferrisma_assert_fail(
                    b"mbmi->use_intrabc == 0\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8
                        as *const core::ffi::c_char,
                    1523 as u32,
                    (::core::mem::transmute::<[u8; 14], [core::ffi::c_char; 14]>(
                        *b"write_modes_b\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            if cfg!(debug_assertions) as i32 != 0
                && av1_allow_palette(
                    (*cm).features.allow_screen_content_tools as i32,
                    (*mbmi).bsize,
                ) == 0
            {
                crate::platform::ferrisma_assert_fail(
                    b"av1_allow_palette(cm->features.allow_screen_content_tools, mbmi->bsize)\0"
                        as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8
                        as *const core::ffi::c_char,
                    1525 as u32,
                    (::core::mem::transmute::<[u8; 14], [core::ffi::c_char; 14]>(
                        *b"write_modes_b\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            if cfg!(debug_assertions) as i32 != 0
                && !(plane == 0 || (*xd).is_chroma_ref as i32 != 0)
            {
                crate::platform::ferrisma_assert_fail(
                    b"!plane || xd->is_chroma_ref\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8
                        as *const core::ffi::c_char,
                    1526 as u32,
                    (::core::mem::transmute::<[u8; 14], [core::ffi::c_char; 14]>(
                        *b"write_modes_b\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            let mut rows: i32 = 0;
            let mut cols: i32 = 0;
            av1_get_block_dimensions(
                (*mbmi).bsize,
                plane,
                xd,
                0 as *mut i32,
                0 as *mut i32,
                &raw mut rows,
                &raw mut cols,
            );
            if cfg!(debug_assertions) as i32 != 0 && !(*tok < tok_end) {
                crate::platform::ferrisma_assert_fail(
                    b"*tok < tok_end\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8
                        as *const core::ffi::c_char,
                    1530 as u32,
                    (::core::mem::transmute::<[u8; 14], [core::ffi::c_char; 14]>(
                        *b"write_modes_b\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            let map_pb_cdf: MapCdf = if plane != 0 {
                ((*tile_ctx).palette_uv_color_index_cdf).as_mut_ptr() as MapCdf
            } else {
                ((*tile_ctx).palette_y_color_index_cdf).as_mut_ptr() as MapCdf
            };
            pack_map_tokens(w, tok, palette_size_plane as i32, rows * cols, map_pb_cdf);
        }
        plane += 1;
    }
    let is_inter_tx: i32 = is_inter_block(mbmi) as i32;
    let skip_txfm: i32 = (*mbmi).skip_txfm as i32;
    let segment_id: u8 = (*mbmi).segment_id();
    if (*cm).features.tx_mode as i32 == TX_MODE_SELECT as i32
        && block_signals_txsize(bsize) != 0
        && !(is_inter_tx != 0 && skip_txfm != 0)
        && (*xd).lossless[segment_id as usize] == 0
    {
        if is_inter_tx != 0 {
            let max_tx_size: TX_SIZE = get_vartx_max_txsize(xd, bsize, 0) as TX_SIZE;
            let txbh: i32 = tx_size_high_unit[max_tx_size as usize];
            let txbw: i32 = tx_size_wide_unit[max_tx_size as usize];
            let width: i32 = mi_size_wide[bsize as usize] as i32;
            let height: i32 = mi_size_high[bsize as usize] as i32;
            let mut idy: i32 = 0;
            while idy < height {
                let mut idx: i32 = 0;
                while idx < width {
                    write_tx_size_vartx(xd, mbmi, max_tx_size, 0, idy, idx, w);
                    idx += txbw;
                }
                idy += txbh;
            }
        } else {
            write_selected_tx_size(xd, w);
            set_txfm_ctxs(
                (*mbmi).tx_size,
                (*xd).width as i32,
                (*xd).height as i32,
                0,
                xd,
            );
        }
    } else {
        set_txfm_ctxs(
            (*mbmi).tx_size,
            (*xd).width as i32,
            (*xd).height as i32,
            (skip_txfm != 0 && is_inter_tx != 0) as i32,
            xd,
        );
    }
    if (*mbmi).skip_txfm == 0 {
        let start: i32 = aom_tell_size(w);
        write_tokens_b(cpi, &raw mut (*td).mb, w, tok, tok_end);
        let end: i32 = aom_tell_size(w) as i32;
        (*td).coefficient_size += end - start;
    }
}
#[inline]
unsafe extern "C-unwind" fn write_partition(
    cm: *const AV1_COMMON,
    xd: *const MACROBLOCKD,
    hbs: i32,
    mi_row: i32,
    mi_col: i32,
    p: PARTITION_TYPE,
    bsize: BLOCK_SIZE,
    w: *mut aom_writer,
) {
    let is_partition_point: i32 = (bsize as i32 >= BLOCK_8X8 as i32) as i32;
    if is_partition_point == 0 {
        return;
    }
    let has_rows: i32 = (mi_row + hbs < (*cm).mi_params.mi_rows) as i32;
    let has_cols: i32 = (mi_col + hbs < (*cm).mi_params.mi_cols) as i32;
    let ctx: i32 = partition_plane_context(xd, mi_row, mi_col, bsize) as i32;
    let ec_ctx: *mut FRAME_CONTEXT = (*xd).tile_ctx;
    if has_rows == 0 && has_cols == 0 {
        if cfg!(debug_assertions) as i32 != 0 && !(p as i32 == PARTITION_SPLIT as i32) {
            crate::platform::ferrisma_assert_fail(
                b"p == PARTITION_SPLIT\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8 as *const core::ffi::c_char,
                1586 as u32,
                (::core::mem::transmute::<[u8; 16], [core::ffi::c_char; 16]>(
                    *b"write_partition\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        return;
    }
    if has_rows != 0 && has_cols != 0 {
        aom_write_symbol(
            w,
            p as i32,
            ((*ec_ctx).partition_cdf[ctx as usize]).as_mut_ptr(),
            partition_cdf_length(bsize),
        );
    } else if has_rows == 0 && has_cols != 0 {
        if cfg!(debug_assertions) as i32 != 0
            && !(p as i32 == PARTITION_SPLIT as i32 || p as i32 == PARTITION_HORZ as i32)
        {
            crate::platform::ferrisma_assert_fail(
                b"p == PARTITION_SPLIT || p == PARTITION_HORZ\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8 as *const core::ffi::c_char,
                1594 as u32,
                (::core::mem::transmute::<[u8; 16], [core::ffi::c_char; 16]>(
                    *b"write_partition\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        if cfg!(debug_assertions) as i32 != 0 && !(bsize as i32 > BLOCK_8X8 as i32) {
            crate::platform::ferrisma_assert_fail(
                b"bsize > BLOCK_8X8\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8 as *const core::ffi::c_char,
                1595 as u32,
                (::core::mem::transmute::<[u8; 16], [core::ffi::c_char; 16]>(
                    *b"write_partition\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        let mut cdf: [aom_cdf_prob; 2] = [0; 2];
        partition_gather_vert_alike(
            cdf.as_mut_ptr(),
            ((*ec_ctx).partition_cdf[ctx as usize]).as_mut_ptr(),
            bsize,
        );
        aom_write_cdf(
            w,
            (p as i32 == PARTITION_SPLIT as i32) as i32,
            cdf.as_mut_ptr(),
            2,
        );
    } else {
        if cfg!(debug_assertions) as i32 != 0 && !(has_rows != 0 && has_cols == 0) {
            crate::platform::ferrisma_assert_fail(
                b"has_rows && !has_cols\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8 as *const core::ffi::c_char,
                1600 as u32,
                (::core::mem::transmute::<[u8; 16], [core::ffi::c_char; 16]>(
                    *b"write_partition\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        if cfg!(debug_assertions) as i32 != 0
            && !(p as i32 == PARTITION_SPLIT as i32 || p as i32 == PARTITION_VERT as i32)
        {
            crate::platform::ferrisma_assert_fail(
                b"p == PARTITION_SPLIT || p == PARTITION_VERT\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8 as *const core::ffi::c_char,
                1601 as u32,
                (::core::mem::transmute::<[u8; 16], [core::ffi::c_char; 16]>(
                    *b"write_partition\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        if cfg!(debug_assertions) as i32 != 0 && !(bsize as i32 > BLOCK_8X8 as i32) {
            crate::platform::ferrisma_assert_fail(
                b"bsize > BLOCK_8X8\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8 as *const core::ffi::c_char,
                1602 as u32,
                (::core::mem::transmute::<[u8; 16], [core::ffi::c_char; 16]>(
                    *b"write_partition\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        let mut cdf_0: [aom_cdf_prob; 2] = [0; 2];
        partition_gather_horz_alike(
            cdf_0.as_mut_ptr(),
            ((*ec_ctx).partition_cdf[ctx as usize]).as_mut_ptr(),
            bsize,
        );
        aom_write_cdf(
            w,
            (p as i32 == PARTITION_SPLIT as i32) as i32,
            cdf_0.as_mut_ptr(),
            2,
        );
    };
}
#[inline]
unsafe extern "C-unwind" fn write_modes_sb(
    cpi: *mut AV1_COMP,
    td: *mut ThreadData,
    tile: *const TileInfo,
    w: *mut aom_writer,
    tok: *mut *const TokenExtra,
    tok_end: *const TokenExtra,
    mi_row: i32,
    mi_col: i32,
    bsize: BLOCK_SIZE,
) {
    let cm: *const AV1_COMMON = &raw mut (*cpi).common;
    let mi_params: *const CommonModeInfoParams = &(*cm).mi_params;
    let xd: *mut MACROBLOCKD = &raw mut (*td).mb.e_mbd;
    if cfg!(debug_assertions) as i32 != 0 && !((bsize as i32) < BLOCK_SIZES_ALL as i32) {
        crate::platform::ferrisma_assert_fail(
            b"bsize < BLOCK_SIZES_ALL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8 as *const core::ffi::c_char,
            1617 as u32,
            (::core::mem::transmute::<[u8; 15], [core::ffi::c_char; 15]>(*b"write_modes_sb\0"))
                .as_ptr(),
        );
    } else {
    };
    let hbs: i32 = mi_size_wide[bsize as usize] as i32 / 2;
    let quarter_step: i32 = mi_size_wide[bsize as usize] as i32 / 4;
    let mut i: i32 = 0;
    let partition: PARTITION_TYPE = get_partition(cm, mi_row, mi_col, bsize) as PARTITION_TYPE;
    let subsize: BLOCK_SIZE = get_partition_subsize(bsize, partition) as BLOCK_SIZE;
    if mi_row >= (*mi_params).mi_rows || mi_col >= (*mi_params).mi_cols {
        return;
    }
    let num_planes: i32 = av1_num_planes(cm) as i32;
    let mut plane: i32 = 0;
    while plane < num_planes {
        let mut rcol0: i32 = 0;
        let mut rcol1: i32 = 0;
        let mut rrow0: i32 = 0;
        let mut rrow1: i32 = 0;
        if !((*cm).rst_info[plane as usize].frame_restoration_type as u32
            == RESTORE_NONE as i32 as u32)
        {
            if av1_loop_restoration_corners_in_sb(
                cm as *const AV1Common,
                plane,
                mi_row,
                mi_col,
                bsize,
                &raw mut rcol0,
                &raw mut rcol1,
                &raw mut rrow0,
                &raw mut rrow1,
            ) != 0
            {
                let rstride: i32 = (*cm).rst_info[plane as usize].horz_units;
                let mut rrow: i32 = rrow0;
                while rrow < rrow1 {
                    let mut rcol: i32 = rcol0;
                    while rcol < rcol1 {
                        let runit_idx: i32 = rcol + rrow * rstride;
                        loop_restoration_write_sb_coeffs(cm, xd, runit_idx, w, plane, (*td).counts);
                        rcol += 1;
                    }
                    rrow += 1;
                }
            }
        }
        plane += 1;
    }
    write_partition(cm, xd, hbs, mi_row, mi_col, partition, bsize, w);
    match partition as i32 {
        0 => {
            write_modes_b(cpi, td, tile, w, tok, tok_end, mi_row, mi_col);
        }
        1 => {
            write_modes_b(cpi, td, tile, w, tok, tok_end, mi_row, mi_col);
            if mi_row + hbs < (*mi_params).mi_rows {
                write_modes_b(cpi, td, tile, w, tok, tok_end, mi_row + hbs, mi_col);
            }
        }
        2 => {
            write_modes_b(cpi, td, tile, w, tok, tok_end, mi_row, mi_col);
            if mi_col + hbs < (*mi_params).mi_cols {
                write_modes_b(cpi, td, tile, w, tok, tok_end, mi_row, mi_col + hbs);
            }
        }
        3 => {
            write_modes_sb(cpi, td, tile, w, tok, tok_end, mi_row, mi_col, subsize);
            write_modes_sb(
                cpi,
                td,
                tile,
                w,
                tok,
                tok_end,
                mi_row,
                mi_col + hbs,
                subsize,
            );
            write_modes_sb(
                cpi,
                td,
                tile,
                w,
                tok,
                tok_end,
                mi_row + hbs,
                mi_col,
                subsize,
            );
            write_modes_sb(
                cpi,
                td,
                tile,
                w,
                tok,
                tok_end,
                mi_row + hbs,
                mi_col + hbs,
                subsize,
            );
        }
        4 => {
            write_modes_b(cpi, td, tile, w, tok, tok_end, mi_row, mi_col);
            write_modes_b(cpi, td, tile, w, tok, tok_end, mi_row, mi_col + hbs);
            write_modes_b(cpi, td, tile, w, tok, tok_end, mi_row + hbs, mi_col);
        }
        5 => {
            write_modes_b(cpi, td, tile, w, tok, tok_end, mi_row, mi_col);
            write_modes_b(cpi, td, tile, w, tok, tok_end, mi_row + hbs, mi_col);
            write_modes_b(cpi, td, tile, w, tok, tok_end, mi_row + hbs, mi_col + hbs);
        }
        6 => {
            write_modes_b(cpi, td, tile, w, tok, tok_end, mi_row, mi_col);
            write_modes_b(cpi, td, tile, w, tok, tok_end, mi_row + hbs, mi_col);
            write_modes_b(cpi, td, tile, w, tok, tok_end, mi_row, mi_col + hbs);
        }
        7 => {
            write_modes_b(cpi, td, tile, w, tok, tok_end, mi_row, mi_col);
            write_modes_b(cpi, td, tile, w, tok, tok_end, mi_row, mi_col + hbs);
            write_modes_b(cpi, td, tile, w, tok, tok_end, mi_row + hbs, mi_col + hbs);
        }
        8 => {
            i = 0;
            while i < 4 {
                let this_mi_row: i32 = mi_row + i * quarter_step;
                if i > 0 && this_mi_row >= (*mi_params).mi_rows {
                    break;
                }
                write_modes_b(cpi, td, tile, w, tok, tok_end, this_mi_row, mi_col);
                i += 1;
            }
        }
        9 => {
            i = 0;
            while i < 4 {
                let this_mi_col: i32 = mi_col + i * quarter_step;
                if i > 0 && this_mi_col >= (*mi_params).mi_cols {
                    break;
                }
                write_modes_b(cpi, td, tile, w, tok, tok_end, mi_row, this_mi_col);
                i += 1;
            }
        }
        _ => {
            if cfg!(debug_assertions) as i32 != 0 && 0 == 0 {
                crate::platform::ferrisma_assert_fail(
                    b"0\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8
                        as *const core::ffi::c_char,
                    1708 as u32,
                    (::core::mem::transmute::<[u8; 15], [core::ffi::c_char; 15]>(
                        *b"write_modes_sb\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
        }
    }
    update_ext_partition_context(xd, mi_row, mi_col, subsize, bsize, partition);
}
#[inline]
unsafe extern "C-unwind" fn get_token_pointers(
    token_info: *const TokenInfo,
    tile_row: i32,
    tile_col: i32,
    sb_row_in_tile: i32,
    tok: *mut *const TokenExtra,
    tok_end: *mut *const TokenExtra,
) {
    if !is_token_info_allocated(token_info) {
        *tok = 0 as *const TokenExtra;
        *tok_end = 0 as *const TokenExtra;
        return;
    }
    *tok = (*((*token_info).tplist[tile_row as usize][tile_col as usize])
        .offset(sb_row_in_tile as isize))
    .start;
    *tok_end = (*tok).offset(
        (*((*token_info).tplist[tile_row as usize][tile_col as usize])
            .offset(sb_row_in_tile as isize))
        .count as isize,
    );
}
#[inline]
unsafe extern "C-unwind" fn write_modes(
    cpi: *mut AV1_COMP,
    td: *mut ThreadData,
    tile: *const TileInfo,
    w: *mut aom_writer,
    tile_row: i32,
    tile_col: i32,
) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let xd: *mut MACROBLOCKD = &raw mut (*td).mb.e_mbd;
    let mi_row_start: i32 = (*tile).mi_row_start;
    let mi_row_end: i32 = (*tile).mi_row_end;
    let mi_col_start: i32 = (*tile).mi_col_start;
    let mi_col_end: i32 = (*tile).mi_col_end;
    let num_planes: i32 = av1_num_planes(cm) as i32;
    av1_zero_above_context(cm, xd, mi_col_start, mi_col_end, (*tile).tile_row);
    av1_init_above_context(
        &raw mut (*cm).above_contexts,
        num_planes,
        (*tile).tile_row,
        xd,
    );
    if (*cpi).common.delta_q_info.delta_q_present_flag != 0 {
        (*xd).current_base_qindex = (*cpi).common.quant_params.base_qindex;
        if (*cpi).common.delta_q_info.delta_lf_present_flag != 0 {
            av1_reset_loop_filter_delta(xd, num_planes);
        }
    }
    let mut mi_row: i32 = mi_row_start;
    while mi_row < mi_row_end {
        let sb_row_in_tile: i32 =
            mi_row - (*tile).mi_row_start >> (*(*cm).seq_params).mib_size_log2;
        let token_info: *const TokenInfo = &raw mut (*cpi).token_info;
        let mut tok: *const TokenExtra = 0 as *const TokenExtra;
        let mut tok_end: *const TokenExtra = 0 as *const TokenExtra;
        get_token_pointers(
            token_info,
            tile_row,
            tile_col,
            sb_row_in_tile,
            &raw mut tok,
            &raw mut tok_end,
        );
        av1_zero_left_context(xd);
        let mut mi_col: i32 = mi_col_start;
        while mi_col < mi_col_end {
            (*td).mb.cb_coef_buff = av1_get_cb_coeff_buffer(cpi, mi_row, mi_col);
            write_modes_sb(
                cpi,
                td,
                tile,
                w,
                &raw mut tok,
                tok_end,
                mi_row,
                mi_col,
                (*(*cm).seq_params).sb_size,
            );
            mi_col += (*(*cm).seq_params).mib_size;
        }
        if cfg!(debug_assertions) as i32 != 0 && !(tok == tok_end) {
            crate::platform::ferrisma_assert_fail(
                b"tok == tok_end\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8 as *const core::ffi::c_char,
                1770 as u32,
                (::core::mem::transmute::<[u8; 12], [core::ffi::c_char; 12]>(*b"write_modes\0"))
                    .as_ptr(),
            );
        } else {
        };
        mi_row += (*(*cm).seq_params).mib_size;
    }
}
#[inline]
unsafe extern "C-unwind" fn encode_restoration_mode(
    cm: *mut AV1_COMMON,
    wb: *mut aom_write_bit_buffer,
) {
    if cfg!(debug_assertions) as i32 != 0 && (*cm).features.all_lossless {
        crate::platform::ferrisma_assert_fail(
            b"!cm->features.all_lossless\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8 as *const core::ffi::c_char,
            1776 as u32,
            (::core::mem::transmute::<[u8; 24], [core::ffi::c_char; 24]>(
                *b"encode_restoration_mode\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if (*(*cm).seq_params).enable_restoration == 0 {
        return;
    }
    if (*cm).features.allow_intrabc {
        return;
    }
    let num_planes: i32 = av1_num_planes(cm) as i32;
    let mut all_none: i32 = 1;
    let mut chroma_none: i32 = 1;
    let mut p: i32 = 0;
    while p < num_planes {
        let rsi: *mut RestorationInfo =
            &raw mut *((*cm).rst_info).as_mut_ptr().offset(p as isize) as *mut RestorationInfo;
        if (*rsi).frame_restoration_type as u32 != RESTORE_NONE as i32 as u32 {
            all_none = 0;
            chroma_none &= (p == 0) as i32;
        }
        match (*rsi).frame_restoration_type as u32 {
            0 => {
                aom_wb_write_bit(wb, 0);
                aom_wb_write_bit(wb, 0);
            }
            1 => {
                aom_wb_write_bit(wb, 1);
                aom_wb_write_bit(wb, 0);
            }
            2 => {
                aom_wb_write_bit(wb, 1);
                aom_wb_write_bit(wb, 1);
            }
            3 => {
                aom_wb_write_bit(wb, 0);
                aom_wb_write_bit(wb, 1);
            }
            _ => {
                if cfg!(debug_assertions) as i32 != 0 && 0 == 0 {
                    crate::platform::ferrisma_assert_fail(
                        b"0\0" as *const u8 as *const core::ffi::c_char,
                        b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8
                            as *const core::ffi::c_char,
                        1804 as u32,
                        (::core::mem::transmute::<[u8; 24], [core::ffi::c_char; 24]>(
                            *b"encode_restoration_mode\0",
                        ))
                        .as_ptr(),
                    );
                } else {
                };
            }
        }
        p += 1;
    }
    if all_none == 0 {
        if cfg!(debug_assertions) as i32 != 0
            && !((*(*cm).seq_params).sb_size as i32 == BLOCK_64X64 as i32
                || (*(*cm).seq_params).sb_size as i32 == BLOCK_128X128 as i32)
        {
            crate::platform::ferrisma_assert_fail(
                b"cm->seq_params->sb_size == BLOCK_64X64 || cm->seq_params->sb_size == BLOCK_128X128\0"
                    as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8
                    as *const core::ffi::c_char,
                1809 as u32,
                (::core::mem::transmute::<
                    [u8; 24],
                    [core::ffi::c_char; 24],
                >(*b"encode_restoration_mode\0"))
                    .as_ptr(),
            );
        } else {
        };
        let sb_size: i32 = if (*(*cm).seq_params).sb_size as i32 == BLOCK_128X128 as i32 {
            128
        } else {
            64
        };
        let rsi_0: *mut RestorationInfo =
            &raw mut *((*cm).rst_info).as_mut_ptr().offset(0) as *mut RestorationInfo;
        if cfg!(debug_assertions) as i32 != 0 && !((*rsi_0).restoration_unit_size >= sb_size) {
            crate::platform::ferrisma_assert_fail(
                b"rsi->restoration_unit_size >= sb_size\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8 as *const core::ffi::c_char,
                1814 as u32,
                (::core::mem::transmute::<[u8; 24], [core::ffi::c_char; 24]>(
                    *b"encode_restoration_mode\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        if cfg!(debug_assertions) as i32 != 0 && !(256 == 256) {
            crate::platform::ferrisma_assert_fail(
                b"RESTORATION_UNITSIZE_MAX == 256\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8 as *const core::ffi::c_char,
                1815 as u32,
                (::core::mem::transmute::<[u8; 24], [core::ffi::c_char; 24]>(
                    *b"encode_restoration_mode\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        if sb_size == 64 {
            aom_wb_write_bit(wb, ((*rsi_0).restoration_unit_size > 64) as i32);
        }
        if (*rsi_0).restoration_unit_size > 64 {
            aom_wb_write_bit(wb, ((*rsi_0).restoration_unit_size > 128) as i32);
        }
    }
    if num_planes > 1 {
        let s: i32 = if (*(*cm).seq_params).subsampling_x < (*(*cm).seq_params).subsampling_y {
            (*(*cm).seq_params).subsampling_x
        } else {
            (*(*cm).seq_params).subsampling_y
        };
        if s != 0 && chroma_none == 0 {
            aom_wb_write_bit(
                wb,
                ((*cm).rst_info[1].restoration_unit_size != (*cm).rst_info[0].restoration_unit_size)
                    as i32,
            );
            if cfg!(debug_assertions) as i32 != 0
                && !((*cm).rst_info[1].restoration_unit_size
                    == (*cm).rst_info[0].restoration_unit_size
                    || (*cm).rst_info[1].restoration_unit_size
                        == (*cm).rst_info[0].restoration_unit_size >> s)
            {
                crate::platform::ferrisma_assert_fail(
                    b"cm->rst_info[1].restoration_unit_size == cm->rst_info[0].restoration_unit_size || cm->rst_info[1].restoration_unit_size == (cm->rst_info[0].restoration_unit_size >> s)\0"
                        as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8
                        as *const core::ffi::c_char,
                    1834 as u32,
                    (::core::mem::transmute::<
                        [u8; 24],
                        [core::ffi::c_char; 24],
                    >(*b"encode_restoration_mode\0"))
                        .as_ptr(),
                );
            } else {
            };
            if cfg!(debug_assertions) as i32 != 0
                && !((*cm).rst_info[2].restoration_unit_size
                    == (*cm).rst_info[1].restoration_unit_size)
            {
                crate::platform::ferrisma_assert_fail(
                    b"cm->rst_info[2].restoration_unit_size == cm->rst_info[1].restoration_unit_size\0"
                        as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8
                        as *const core::ffi::c_char,
                    1836 as u32,
                    (::core::mem::transmute::<
                        [u8; 24],
                        [core::ffi::c_char; 24],
                    >(*b"encode_restoration_mode\0"))
                        .as_ptr(),
                );
            } else {
            };
        } else if s == 0 {
            if cfg!(debug_assertions) as i32 != 0
                && !((*cm).rst_info[1].restoration_unit_size
                    == (*cm).rst_info[0].restoration_unit_size)
            {
                crate::platform::ferrisma_assert_fail(
                    b"cm->rst_info[1].restoration_unit_size == cm->rst_info[0].restoration_unit_size\0"
                        as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8
                        as *const core::ffi::c_char,
                    1839 as u32,
                    (::core::mem::transmute::<
                        [u8; 24],
                        [core::ffi::c_char; 24],
                    >(*b"encode_restoration_mode\0"))
                        .as_ptr(),
                );
            } else {
            };
            if cfg!(debug_assertions) as i32 != 0
                && !((*cm).rst_info[2].restoration_unit_size
                    == (*cm).rst_info[1].restoration_unit_size)
            {
                crate::platform::ferrisma_assert_fail(
                    b"cm->rst_info[2].restoration_unit_size == cm->rst_info[1].restoration_unit_size\0"
                        as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8
                        as *const core::ffi::c_char,
                    1841 as u32,
                    (::core::mem::transmute::<
                        [u8; 24],
                        [core::ffi::c_char; 24],
                    >(*b"encode_restoration_mode\0"))
                        .as_ptr(),
                );
            } else {
            };
        }
    }
}
#[inline]
unsafe extern "C-unwind" fn write_wiener_filter(
    wiener_win: i32,
    wiener_info: *const WienerInfo,
    ref_wiener_info: *mut WienerInfo,
    wb: *mut aom_writer,
) {
    if wiener_win == WIENER_WIN {
        aom_write_primitive_refsubexpfin(
            wb,
            (WIENER_FILT_TAP0_MAXV - WIENER_FILT_TAP0_MINV + 1) as u16,
            WIENER_FILT_TAP0_SUBEXP_K as u16,
            ((*ref_wiener_info).vfilter[0] as i32 - WIENER_FILT_TAP0_MINV) as u16,
            ((*wiener_info).vfilter[0] as i32 - WIENER_FILT_TAP0_MINV) as u16,
        );
    } else {
        if cfg!(debug_assertions) as i32 != 0
            && !((*wiener_info).vfilter[0] as i32 == 0
                && (*wiener_info).vfilter[(2 * 3 + 1 - 1) as usize] as i32 == 0)
        {
            crate::platform::ferrisma_assert_fail(
                b"wiener_info->vfilter[0] == 0 && wiener_info->vfilter[WIENER_WIN - 1] == 0\0"
                    as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8 as *const core::ffi::c_char,
                1859 as u32,
                (::core::mem::transmute::<[u8; 20], [core::ffi::c_char; 20]>(
                    *b"write_wiener_filter\0",
                ))
                .as_ptr(),
            );
        } else {
        };
    }
    aom_write_primitive_refsubexpfin(
        wb,
        (WIENER_FILT_TAP1_MAXV - WIENER_FILT_TAP1_MINV + 1) as u16,
        WIENER_FILT_TAP1_SUBEXP_K as u16,
        ((*ref_wiener_info).vfilter[1] as i32 - WIENER_FILT_TAP1_MINV) as u16,
        ((*wiener_info).vfilter[1] as i32 - WIENER_FILT_TAP1_MINV) as u16,
    );
    aom_write_primitive_refsubexpfin(
        wb,
        (WIENER_FILT_TAP2_MAXV - WIENER_FILT_TAP2_MINV + 1) as u16,
        WIENER_FILT_TAP2_SUBEXP_K as u16,
        ((*ref_wiener_info).vfilter[2] as i32 - WIENER_FILT_TAP2_MINV) as u16,
        ((*wiener_info).vfilter[2] as i32 - WIENER_FILT_TAP2_MINV) as u16,
    );
    if wiener_win == WIENER_WIN {
        aom_write_primitive_refsubexpfin(
            wb,
            (WIENER_FILT_TAP0_MAXV - WIENER_FILT_TAP0_MINV + 1) as u16,
            WIENER_FILT_TAP0_SUBEXP_K as u16,
            ((*ref_wiener_info).hfilter[0] as i32 - WIENER_FILT_TAP0_MINV) as u16,
            ((*wiener_info).hfilter[0] as i32 - WIENER_FILT_TAP0_MINV) as u16,
        );
    } else {
        if cfg!(debug_assertions) as i32 != 0
            && !((*wiener_info).hfilter[0] as i32 == 0
                && (*wiener_info).hfilter[(2 * 3 + 1 - 1) as usize] as i32 == 0)
        {
            crate::platform::ferrisma_assert_fail(
                b"wiener_info->hfilter[0] == 0 && wiener_info->hfilter[WIENER_WIN - 1] == 0\0"
                    as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8 as *const core::ffi::c_char,
                1878 as u32,
                (::core::mem::transmute::<[u8; 20], [core::ffi::c_char; 20]>(
                    *b"write_wiener_filter\0",
                ))
                .as_ptr(),
            );
        } else {
        };
    }
    aom_write_primitive_refsubexpfin(
        wb,
        (WIENER_FILT_TAP1_MAXV - WIENER_FILT_TAP1_MINV + 1) as u16,
        WIENER_FILT_TAP1_SUBEXP_K as u16,
        ((*ref_wiener_info).hfilter[1] as i32 - WIENER_FILT_TAP1_MINV) as u16,
        ((*wiener_info).hfilter[1] as i32 - WIENER_FILT_TAP1_MINV) as u16,
    );
    aom_write_primitive_refsubexpfin(
        wb,
        (WIENER_FILT_TAP2_MAXV - WIENER_FILT_TAP2_MINV + 1) as u16,
        WIENER_FILT_TAP2_SUBEXP_K as u16,
        ((*ref_wiener_info).hfilter[2] as i32 - WIENER_FILT_TAP2_MINV) as u16,
        ((*wiener_info).hfilter[2] as i32 - WIENER_FILT_TAP2_MINV) as u16,
    );
    *ref_wiener_info = *wiener_info;
}
#[inline]
unsafe extern "C-unwind" fn write_sgrproj_filter(
    sgrproj_info: *const SgrprojInfo,
    ref_sgrproj_info: *mut SgrprojInfo,
    wb: *mut aom_writer,
) {
    aom_write_literal(wb, (*sgrproj_info).ep, SGRPROJ_PARAMS_BITS);
    let params: *const sgr_params_type =
        &*av1_sgr_params.as_ptr().offset((*sgrproj_info).ep as isize) as *const sgr_params_type;
    if (*params).r[0] == 0 {
        if cfg!(debug_assertions) as i32 != 0 && !((*sgrproj_info).xqd[0] == 0) {
            crate::platform::ferrisma_assert_fail(
                b"sgrproj_info->xqd[0] == 0\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8 as *const core::ffi::c_char,
                1899 as u32,
                (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                    *b"write_sgrproj_filter\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        aom_write_primitive_refsubexpfin(
            wb,
            (SGRPROJ_PRJ_MAX1 - SGRPROJ_PRJ_MIN1 + 1) as u16,
            SGRPROJ_PRJ_SUBEXP_K as u16,
            ((*ref_sgrproj_info).xqd[1] - SGRPROJ_PRJ_MIN1) as u16,
            ((*sgrproj_info).xqd[1] - SGRPROJ_PRJ_MIN1) as u16,
        );
    } else if (*params).r[1] == 0 {
        aom_write_primitive_refsubexpfin(
            wb,
            (SGRPROJ_PRJ_MAX0 - SGRPROJ_PRJ_MIN0 + 1) as u16,
            SGRPROJ_PRJ_SUBEXP_K as u16,
            ((*ref_sgrproj_info).xqd[0] - SGRPROJ_PRJ_MIN0) as u16,
            ((*sgrproj_info).xqd[0] - SGRPROJ_PRJ_MIN0) as u16,
        );
    } else {
        aom_write_primitive_refsubexpfin(
            wb,
            (SGRPROJ_PRJ_MAX0 - SGRPROJ_PRJ_MIN0 + 1) as u16,
            SGRPROJ_PRJ_SUBEXP_K as u16,
            ((*ref_sgrproj_info).xqd[0] - SGRPROJ_PRJ_MIN0) as u16,
            ((*sgrproj_info).xqd[0] - SGRPROJ_PRJ_MIN0) as u16,
        );
        aom_write_primitive_refsubexpfin(
            wb,
            (SGRPROJ_PRJ_MAX1 - SGRPROJ_PRJ_MIN1 + 1) as u16,
            SGRPROJ_PRJ_SUBEXP_K as u16,
            ((*ref_sgrproj_info).xqd[1] - SGRPROJ_PRJ_MIN1) as u16,
            ((*sgrproj_info).xqd[1] - SGRPROJ_PRJ_MIN1) as u16,
        );
    }
    *ref_sgrproj_info = *sgrproj_info;
}
#[inline]
unsafe extern "C-unwind" fn loop_restoration_write_sb_coeffs(
    cm: *const AV1_COMMON,
    xd: *mut MACROBLOCKD,
    runit_idx: i32,
    w: *mut aom_writer,
    plane: i32,
    counts: *mut FRAME_COUNTS,
) {
    let rui: *const RestorationUnitInfo =
        &raw mut *((*((*cm).rst_info).as_ptr().offset(plane as isize)).unit_info)
            .offset(runit_idx as isize) as *mut RestorationUnitInfo;
    let rsi: *const RestorationInfo = ((*cm).rst_info).as_ptr().offset(plane as isize);
    let frame_rtype: RestorationType = (*rsi).frame_restoration_type;
    if cfg!(debug_assertions) as i32 != 0 && !(frame_rtype as u32 != RESTORE_NONE as i32 as u32) {
        crate::platform::ferrisma_assert_fail(
            b"frame_rtype != RESTORE_NONE\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8 as *const core::ffi::c_char,
            1929 as u32,
            (::core::mem::transmute::<[u8; 33], [core::ffi::c_char; 33]>(
                *b"loop_restoration_write_sb_coeffs\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && (*cm).features.all_lossless {
        crate::platform::ferrisma_assert_fail(
            b"!cm->features.all_lossless\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8 as *const core::ffi::c_char,
            1932 as u32,
            (::core::mem::transmute::<[u8; 33], [core::ffi::c_char; 33]>(
                *b"loop_restoration_write_sb_coeffs\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let wiener_win: i32 = if plane > 0 {
        WIENER_WIN_CHROMA
    } else {
        WIENER_WIN
    };
    let ref_wiener_info: *mut WienerInfo =
        &raw mut *((*xd).wiener_info).as_mut_ptr().offset(plane as isize) as *mut WienerInfo;
    let ref_sgrproj_info: *mut SgrprojInfo =
        &raw mut *((*xd).sgrproj_info).as_mut_ptr().offset(plane as isize) as *mut SgrprojInfo;
    let unit_rtype: RestorationType = (*rui).restoration_type;
    if frame_rtype as u32 == RESTORE_SWITCHABLE as i32 as u32 {
        aom_write_symbol(
            w,
            unit_rtype as i32,
            ((*(*xd).tile_ctx).switchable_restore_cdf).as_mut_ptr(),
            RESTORE_SWITCHABLE_TYPES as i32,
        );
        match unit_rtype as u32 {
            1 => {
                write_wiener_filter(wiener_win, &(*rui).wiener_info, ref_wiener_info, w);
            }
            2 => {
                write_sgrproj_filter(&(*rui).sgrproj_info, ref_sgrproj_info, w);
            }
            _ => {
                if cfg!(debug_assertions) as i32 != 0
                    && !(unit_rtype as u32 == RESTORE_NONE as i32 as u32)
                {
                    crate::platform::ferrisma_assert_fail(
                        b"unit_rtype == RESTORE_NONE\0" as *const u8 as *const core::ffi::c_char,
                        b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8
                            as *const core::ffi::c_char,
                        1964 as u32,
                        (::core::mem::transmute::<[u8; 33], [core::ffi::c_char; 33]>(
                            *b"loop_restoration_write_sb_coeffs\0",
                        ))
                        .as_ptr(),
                    );
                } else {
                };
            }
        }
    } else if frame_rtype as u32 == RESTORE_WIENER as i32 as u32 {
        aom_write_symbol(
            w,
            (unit_rtype as u32 != RESTORE_NONE as i32 as u32) as i32,
            ((*(*xd).tile_ctx).wiener_restore_cdf).as_mut_ptr(),
            2,
        );
        if unit_rtype as u32 != RESTORE_NONE as i32 as u32 {
            write_wiener_filter(wiener_win, &(*rui).wiener_info, ref_wiener_info, w);
        }
    } else if frame_rtype as u32 == RESTORE_SGRPROJ as i32 as u32 {
        aom_write_symbol(
            w,
            (unit_rtype as u32 != RESTORE_NONE as i32 as u32) as i32,
            ((*(*xd).tile_ctx).sgrproj_restore_cdf).as_mut_ptr(),
            2,
        );
        if unit_rtype as u32 != RESTORE_NONE as i32 as u32 {
            write_sgrproj_filter(&(*rui).sgrproj_info, ref_sgrproj_info, w);
        }
    }
}
unsafe extern "C-unwind" fn is_mode_ref_delta_meaningful(cm: *mut AV1_COMMON) -> bool {
    let lf: *mut loopfilter = &raw mut (*cm).lf;
    if (*lf).mode_ref_delta_update == 0 {
        return 0 != 0;
    }
    let buf: *const RefCntBuffer = get_primary_ref_frame_buf(cm);
    let mut last_ref_deltas: [i8; 8] = [0; 8];
    let mut last_mode_deltas: [i8; 2] = [0; 2];
    if buf.is_null() {
        av1_set_default_ref_deltas(last_ref_deltas.as_mut_ptr());
        av1_set_default_mode_deltas(last_mode_deltas.as_mut_ptr());
    } else {
        memcpy(
            last_ref_deltas.as_mut_ptr() as *mut core::ffi::c_void,
            ((*buf).ref_deltas).as_ptr() as *const core::ffi::c_void,
            REF_FRAMES as i32 as usize,
        );
        memcpy(
            last_mode_deltas.as_mut_ptr() as *mut core::ffi::c_void,
            ((*buf).mode_deltas).as_ptr() as *const core::ffi::c_void,
            MAX_MODE_LF_DELTAS as usize,
        );
    }
    let mut i: i32 = 0;
    while i < REF_FRAMES as i32 {
        if (*lf).ref_deltas[i as usize] as i32 != last_ref_deltas[i as usize] as i32 {
            return 1 != 0;
        }
        i += 1;
    }
    let mut i_0: i32 = 0;
    while i_0 < MAX_MODE_LF_DELTAS {
        if (*lf).mode_deltas[i_0 as usize] as i32 != last_mode_deltas[i_0 as usize] as i32 {
            return 1 != 0;
        }
        i_0 += 1;
    }
    return 0 != 0;
}
#[inline]
unsafe extern "C-unwind" fn encode_loopfilter(cm: *mut AV1_COMMON, wb: *mut aom_write_bit_buffer) {
    if cfg!(debug_assertions) as i32 != 0 && (*cm).features.coded_lossless {
        crate::platform::ferrisma_assert_fail(
            b"!cm->features.coded_lossless\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8 as *const core::ffi::c_char,
            2032 as u32,
            (::core::mem::transmute::<[u8; 18], [core::ffi::c_char; 18]>(*b"encode_loopfilter\0"))
                .as_ptr(),
        );
    } else {
    };
    if (*cm).features.allow_intrabc {
        return;
    }
    let num_planes: i32 = av1_num_planes(cm) as i32;
    let lf: *mut loopfilter = &raw mut (*cm).lf;
    aom_wb_write_literal(wb, (*lf).filter_level[0], 6);
    aom_wb_write_literal(wb, (*lf).filter_level[1], 6);
    if num_planes > 1 {
        if (*lf).filter_level[0] != 0 || (*lf).filter_level[1] != 0 {
            aom_wb_write_literal(wb, (*lf).filter_level_u, 6);
            aom_wb_write_literal(wb, (*lf).filter_level_v, 6);
        }
    }
    aom_wb_write_literal(wb, (*lf).sharpness_level, 3);
    aom_wb_write_bit(wb, (*lf).mode_ref_delta_enabled as i32);
    if (*lf).mode_ref_delta_enabled != 0 {
        let mode_ref_delta_update: i32 = is_mode_ref_delta_meaningful(cm) as i32;
        aom_wb_write_bit(wb, mode_ref_delta_update);
        if mode_ref_delta_update == 0 {
            return;
        }
        let buf: *const RefCntBuffer = get_primary_ref_frame_buf(cm);
        let mut last_ref_deltas: [i8; 8] = [0; 8];
        let mut last_mode_deltas: [i8; 2] = [0; 2];
        if buf.is_null() {
            av1_set_default_ref_deltas(last_ref_deltas.as_mut_ptr());
            av1_set_default_mode_deltas(last_mode_deltas.as_mut_ptr());
        } else {
            memcpy(
                last_ref_deltas.as_mut_ptr() as *mut core::ffi::c_void,
                ((*buf).ref_deltas).as_ptr() as *const core::ffi::c_void,
                REF_FRAMES as i32 as usize,
            );
            memcpy(
                last_mode_deltas.as_mut_ptr() as *mut core::ffi::c_void,
                ((*buf).mode_deltas).as_ptr() as *const core::ffi::c_void,
                MAX_MODE_LF_DELTAS as usize,
            );
        }
        let mut i: i32 = 0;
        while i < REF_FRAMES as i32 {
            let delta: i32 = (*lf).ref_deltas[i as usize] as i32;
            let changed: i32 = (delta != last_ref_deltas[i as usize] as i32) as i32;
            aom_wb_write_bit(wb, changed);
            if changed != 0 {
                aom_wb_write_inv_signed_literal(wb, delta, 6);
            }
            i += 1;
        }
        let mut i_0: i32 = 0;
        while i_0 < MAX_MODE_LF_DELTAS {
            let delta_0: i32 = (*lf).mode_deltas[i_0 as usize] as i32;
            let changed_0: i32 = (delta_0 != last_mode_deltas[i_0 as usize] as i32) as i32;
            aom_wb_write_bit(wb, changed_0);
            if changed_0 != 0 {
                aom_wb_write_inv_signed_literal(wb, delta_0, 6);
            }
            i_0 += 1;
        }
    }
}
#[inline]
unsafe extern "C-unwind" fn encode_cdef(cm: *const AV1_COMMON, wb: *mut aom_write_bit_buffer) {
    if cfg!(debug_assertions) as i32 != 0 && (*cm).features.coded_lossless {
        crate::platform::ferrisma_assert_fail(
            b"!cm->features.coded_lossless\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8 as *const core::ffi::c_char,
            2088 as u32,
            (::core::mem::transmute::<[u8; 12], [core::ffi::c_char; 12]>(*b"encode_cdef\0"))
                .as_ptr(),
        );
    } else {
    };
    if (*(*cm).seq_params).enable_cdef == 0 {
        return;
    }
    if (*cm).features.allow_intrabc {
        return;
    }
    let num_planes: i32 = av1_num_planes(cm) as i32;
    let mut i: i32 = 0;
    aom_wb_write_literal(wb, (*cm).cdef_info.cdef_damping - 3, 2);
    aom_wb_write_literal(wb, (*cm).cdef_info.cdef_bits, 2);
    i = 0;
    while i < (*cm).cdef_info.nb_cdef_strengths {
        aom_wb_write_literal(
            wb,
            (*cm).cdef_info.cdef_strengths[i as usize],
            CDEF_STRENGTH_BITS,
        );
        if num_planes > 1 {
            aom_wb_write_literal(
                wb,
                (*cm).cdef_info.cdef_uv_strengths[i as usize],
                CDEF_STRENGTH_BITS,
            );
        }
        i += 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn write_delta_q(wb: *mut aom_write_bit_buffer, delta_q: i32) {
    if delta_q != 0 {
        aom_wb_write_bit(wb, 1);
        aom_wb_write_inv_signed_literal(wb, delta_q, 6);
    } else {
        aom_wb_write_bit(wb, 0);
    };
}
#[inline]
unsafe extern "C-unwind" fn encode_quantization(
    quant_params: *const CommonQuantParams,
    num_planes: i32,
    separate_uv_delta_q: bool,
    wb: *mut aom_write_bit_buffer,
) {
    aom_wb_write_literal(wb, (*quant_params).base_qindex, QINDEX_BITS);
    write_delta_q(wb, (*quant_params).y_dc_delta_q);
    if num_planes > 1 {
        let diff_uv_delta: i32 = ((*quant_params).u_dc_delta_q != (*quant_params).v_dc_delta_q
            || (*quant_params).u_ac_delta_q != (*quant_params).v_ac_delta_q)
            as i32;
        if separate_uv_delta_q {
            aom_wb_write_bit(wb, diff_uv_delta);
        }
        write_delta_q(wb, (*quant_params).u_dc_delta_q);
        write_delta_q(wb, (*quant_params).u_ac_delta_q);
        if diff_uv_delta != 0 {
            write_delta_q(wb, (*quant_params).v_dc_delta_q);
            write_delta_q(wb, (*quant_params).v_ac_delta_q);
        }
    }
    aom_wb_write_bit(wb, (*quant_params).using_qmatrix as i32);
    if (*quant_params).using_qmatrix {
        aom_wb_write_literal(wb, (*quant_params).qmatrix_level_y, QM_LEVEL_BITS);
        aom_wb_write_literal(wb, (*quant_params).qmatrix_level_u, QM_LEVEL_BITS);
        if !separate_uv_delta_q {
            if cfg!(debug_assertions) as i32 != 0
                && !((*quant_params).qmatrix_level_u == (*quant_params).qmatrix_level_v)
            {
                crate::platform::ferrisma_assert_fail(
                    b"quant_params->qmatrix_level_u == quant_params->qmatrix_level_v\0" as *const u8
                        as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8
                        as *const core::ffi::c_char,
                    2135 as u32,
                    (::core::mem::transmute::<[u8; 20], [core::ffi::c_char; 20]>(
                        *b"encode_quantization\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
        } else {
            aom_wb_write_literal(wb, (*quant_params).qmatrix_level_v, QM_LEVEL_BITS);
        }
    }
}
#[inline]
unsafe extern "C-unwind" fn encode_segmentation(
    cm: *mut AV1_COMMON,
    wb: *mut aom_write_bit_buffer,
) {
    let mut i: i32 = 0;
    let mut j: i32 = 0;
    let seg: *mut segmentation = &raw mut (*cm).seg;
    aom_wb_write_bit(wb, (*seg).enabled as i32);
    if (*seg).enabled == 0 {
        return;
    }
    if (*cm).features.primary_ref_frame != PRIMARY_REF_NONE {
        aom_wb_write_bit(wb, (*seg).update_map as i32);
        if (*seg).update_map != 0 {
            aom_wb_write_bit(wb, (*seg).temporal_update as i32);
        }
        aom_wb_write_bit(wb, (*seg).update_data as i32);
    }
    if (*seg).update_data != 0 {
        i = 0;
        while i < MAX_SEGMENTS {
            j = 0;
            while j < SEG_LVL_MAX as i32 {
                let active: i32 = segfeature_active(seg, i as u8, j as SEG_LVL_FEATURES) as i32;
                aom_wb_write_bit(wb, active);
                if active != 0 {
                    let data_max: i32 = av1_seg_feature_data_max(j as SEG_LVL_FEATURES) as i32;
                    let data_min: i32 = -data_max;
                    let ubits: i32 = get_unsigned_bits(data_max as u32) as i32;
                    let data: i32 = clamp(
                        get_segdata(seg, i, j as SEG_LVL_FEATURES),
                        data_min,
                        data_max,
                    ) as i32;
                    if av1_is_segfeature_signed(j as SEG_LVL_FEATURES) != 0 {
                        aom_wb_write_inv_signed_literal(wb, data, ubits);
                    } else {
                        aom_wb_write_literal(wb, data, ubits);
                    }
                }
                j += 1;
            }
            i += 1;
        }
    }
}
#[inline]
unsafe extern "C-unwind" fn write_frame_interp_filter(
    filter: InterpFilter,
    wb: *mut aom_write_bit_buffer,
) {
    aom_wb_write_bit(wb, (filter as i32 == SWITCHABLE as i32) as i32);
    if filter as i32 != SWITCHABLE as i32 {
        aom_wb_write_literal(wb, filter as i32, LOG_SWITCHABLE_FILTERS);
    }
}
#[inline]
unsafe extern "C-unwind" fn wb_write_uniform(wb: *mut aom_write_bit_buffer, n: i32, v: i32) {
    let l: i32 = get_unsigned_bits(n as u32) as i32;
    let m: i32 = (1 << l) - n;
    if l == 0 {
        return;
    }
    if v < m {
        aom_wb_write_literal(wb, v, l - 1);
    } else {
        aom_wb_write_literal(wb, m + (v - m >> 1), l - 1);
        aom_wb_write_literal(wb, v - m & 1, 1);
    };
}
#[inline]
unsafe extern "C-unwind" fn write_tile_info_max_tile(
    cm: *const AV1_COMMON,
    wb: *mut aom_write_bit_buffer,
) {
    let mut width_sb: i32 = (*cm).mi_params.mi_cols + (1 << (*(*cm).seq_params).mib_size_log2) - 1
        >> (*(*cm).seq_params).mib_size_log2;
    let mut height_sb: i32 = (*cm).mi_params.mi_rows + (1 << (*(*cm).seq_params).mib_size_log2) - 1
        >> (*(*cm).seq_params).mib_size_log2;
    let mut size_sb: i32 = 0;
    let mut i: i32 = 0;
    let tiles: *const CommonTileParams = &(*cm).tiles;
    aom_wb_write_bit(wb, (*tiles).uniform_spacing);
    if (*tiles).uniform_spacing != 0 {
        let mut ones: i32 = (*tiles).log2_cols - (*tiles).min_log2_cols;
        loop {
            let fresh20 = ones;
            ones = ones - 1;
            if !(fresh20 != 0) {
                break;
            }
            aom_wb_write_bit(wb, 1);
        }
        if (*tiles).log2_cols < (*tiles).max_log2_cols {
            aom_wb_write_bit(wb, 0);
        }
        ones = (*tiles).log2_rows - (*tiles).min_log2_rows;
        loop {
            let fresh21 = ones;
            ones = ones - 1;
            if !(fresh21 != 0) {
                break;
            }
            aom_wb_write_bit(wb, 1);
        }
        if (*tiles).log2_rows < (*tiles).max_log2_rows {
            aom_wb_write_bit(wb, 0);
        }
    } else {
        i = 0;
        while i < (*tiles).cols {
            size_sb = (*tiles).col_start_sb[(i + 1) as usize] - (*tiles).col_start_sb[i as usize];
            wb_write_uniform(
                wb,
                if width_sb < (*tiles).max_width_sb {
                    width_sb
                } else {
                    (*tiles).max_width_sb
                },
                size_sb - 1,
            );
            width_sb -= size_sb;
            i += 1;
        }
        if cfg!(debug_assertions) as i32 != 0 && !(width_sb == 0) {
            crate::platform::ferrisma_assert_fail(
                b"width_sb == 0\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8 as *const core::ffi::c_char,
                2236 as u32,
                (::core::mem::transmute::<[u8; 25], [core::ffi::c_char; 25]>(
                    *b"write_tile_info_max_tile\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        i = 0;
        while i < (*tiles).rows {
            size_sb = (*tiles).row_start_sb[(i + 1) as usize] - (*tiles).row_start_sb[i as usize];
            wb_write_uniform(
                wb,
                if height_sb < (*tiles).max_height_sb {
                    height_sb
                } else {
                    (*tiles).max_height_sb
                },
                size_sb - 1,
            );
            height_sb -= size_sb;
            i += 1;
        }
        if cfg!(debug_assertions) as i32 != 0 && !(height_sb == 0) {
            crate::platform::ferrisma_assert_fail(
                b"height_sb == 0\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8 as *const core::ffi::c_char,
                2245 as u32,
                (::core::mem::transmute::<[u8; 25], [core::ffi::c_char; 25]>(
                    *b"write_tile_info_max_tile\0",
                ))
                .as_ptr(),
            );
        } else {
        };
    };
}
#[inline]
unsafe extern "C-unwind" fn write_tile_info(
    cm: *const AV1_COMMON,
    saved_wb: *mut aom_write_bit_buffer,
    wb: *mut aom_write_bit_buffer,
) {
    write_tile_info_max_tile(cm, wb);
    *saved_wb = *wb;
    if (*cm).tiles.rows * (*cm).tiles.cols > 1 {
        aom_wb_write_literal(wb, 0, (*cm).tiles.log2_cols + (*cm).tiles.log2_rows);
        aom_wb_write_literal(wb, 3, 2);
    }
}
#[inline]
unsafe extern "C-unwind" fn write_ext_tile_info(
    cm: *const AV1_COMMON,
    saved_wb: *mut aom_write_bit_buffer,
    wb: *mut aom_write_bit_buffer,
) {
    let mod_0: i32 = ((*wb).bit_offset).wrapping_rem(8 as u32) as i32;
    if mod_0 > 0 {
        aom_wb_write_literal(wb, 0, 8 - mod_0);
    }
    if cfg!(debug_assertions) as i32 != 0 && aom_wb_is_byte_aligned(wb) == 0 {
        crate::platform::ferrisma_assert_fail(
            b"aom_wb_is_byte_aligned(wb)\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8 as *const core::ffi::c_char,
            2269 as u32,
            (::core::mem::transmute::<[u8; 20], [core::ffi::c_char; 20]>(
                *b"write_ext_tile_info\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    *saved_wb = *wb;
    if (*cm).tiles.rows * (*cm).tiles.cols > 1 {
        aom_wb_write_literal(wb, 0, 2);
        aom_wb_write_literal(wb, 0, 2);
    }
}
#[inline]
unsafe extern "C-unwind" fn find_identical_tile(
    tile_row: i32,
    tile_col: i32,
    tile_buffers: *mut [TileBufferEnc; 64],
) -> i32 {
    let candidate_offset: [MV32; 1] = [{
        let init = mv32 { row: 1, col: 0 };
        init
    }];
    let cur_tile_data: *const u8 =
        ((*tile_buffers.offset(tile_row as isize))[tile_col as usize].data).offset(4);
    let cur_tile_size: usize = (*tile_buffers.offset(tile_row as isize))[tile_col as usize].size;
    let mut i: i32 = 0;
    if tile_row == 0 {
        return 0;
    }
    i = 0;
    while i < 1 {
        let mut row_offset: i32 = candidate_offset[0].row as i32;
        let col_offset: i32 = candidate_offset[0].col as i32;
        let mut row: i32 = tile_row - row_offset;
        let col: i32 = tile_col - col_offset;
        let mut tile_data: *const u8 = 0 as *const u8;
        let mut candidate: *mut TileBufferEnc = 0 as *mut TileBufferEnc;
        if !(row < 0 || col < 0) {
            let tile_hdr: u32 = mem_get_le32_as_int(
                (*tile_buffers.offset(row as isize))[col as usize].data as *const core::ffi::c_void,
            ) as u32;
            if tile_hdr >> 31 == 1 as u32 {
                row_offset =
                    (row_offset as u32).wrapping_add(tile_hdr >> 24 & 0x7f as u32) as i32 as i32;
                row = tile_row - row_offset;
            }
            candidate = &raw mut *(*tile_buffers.offset(row as isize))
                .as_mut_ptr()
                .offset(col as isize) as *mut TileBufferEnc;
            if !(row_offset >= 128 || (*candidate).size != cur_tile_size) {
                tile_data = ((*candidate).data).offset(4);
                if !(memcmp(
                    tile_data as *const core::ffi::c_void,
                    cur_tile_data as *const core::ffi::c_void,
                    cur_tile_size,
                ) != 0)
                {
                    if cfg!(debug_assertions) as i32 != 0 && !(row_offset > 0) {
                        crate::platform::ferrisma_assert_fail(
                            b"row_offset > 0\0" as *const u8 as *const core::ffi::c_char,
                            b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8
                                as *const core::ffi::c_char,
                            2325 as u32,
                            (::core::mem::transmute::<[u8; 20], [core::ffi::c_char; 20]>(
                                *b"find_identical_tile\0",
                            ))
                            .as_ptr(),
                        );
                    } else {
                    };
                    return row_offset;
                }
            }
        }
        i += 1;
    }
    return 0;
}
#[inline]
unsafe extern "C-unwind" fn write_render_size(
    cm: *const AV1_COMMON,
    wb: *mut aom_write_bit_buffer,
) {
    let scaling_active: i32 = av1_resize_scaled(cm) as i32;
    aom_wb_write_bit(wb, scaling_active);
    if scaling_active != 0 {
        aom_wb_write_literal(wb, (*cm).render_width - 1, 16);
        aom_wb_write_literal(wb, (*cm).render_height - 1, 16);
    }
}
#[inline]
unsafe extern "C-unwind" fn write_superres_scale(
    cm: *const AV1_COMMON,
    wb: *mut aom_write_bit_buffer,
) {
    let seq_params: *const SequenceHeader = (*cm).seq_params;
    if (*seq_params).enable_superres == 0 {
        if cfg!(debug_assertions) as i32 != 0 && !((*cm).superres_scale_denominator as i32 == 8) {
            crate::platform::ferrisma_assert_fail(
                b"cm->superres_scale_denominator == SCALE_NUMERATOR\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8 as *const core::ffi::c_char,
                2347 as u32,
                (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                    *b"write_superres_scale\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        return;
    }
    if (*cm).superres_scale_denominator as i32 == SCALE_NUMERATOR {
        aom_wb_write_bit(wb, 0);
    } else {
        aom_wb_write_bit(wb, 1);
        if cfg!(debug_assertions) as i32 != 0 && !((*cm).superres_scale_denominator as i32 >= 8 + 1)
        {
            crate::platform::ferrisma_assert_fail(
                b"cm->superres_scale_denominator >= SUPERRES_SCALE_DENOMINATOR_MIN\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8 as *const core::ffi::c_char,
                2356 as u32,
                (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                    *b"write_superres_scale\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        if cfg!(debug_assertions) as i32 != 0
            && !(((*cm).superres_scale_denominator as i32) < 8 + 1 + (1 << 3))
        {
            crate::platform::ferrisma_assert_fail(
                b"cm->superres_scale_denominator < SUPERRES_SCALE_DENOMINATOR_MIN + (1 << SUPERRES_SCALE_BITS)\0"
                    as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8
                    as *const core::ffi::c_char,
                2358 as u32,
                (::core::mem::transmute::<
                    [u8; 21],
                    [core::ffi::c_char; 21],
                >(*b"write_superres_scale\0"))
                    .as_ptr(),
            );
        } else {
        };
        aom_wb_write_literal(
            wb,
            (*cm).superres_scale_denominator as i32 - SUPERRES_SCALE_DENOMINATOR_MIN,
            SUPERRES_SCALE_BITS,
        );
    };
}
#[inline]
unsafe extern "C-unwind" fn write_frame_size(
    cm: *const AV1_COMMON,
    frame_size_override: i32,
    wb: *mut aom_write_bit_buffer,
) {
    let coded_width: i32 = (*cm).superres_upscaled_width - 1;
    let coded_height: i32 = (*cm).superres_upscaled_height - 1;
    let seq_params: *const SequenceHeader = (*cm).seq_params;
    if frame_size_override != 0 {
        let num_bits_width: i32 = (*seq_params).num_bits_width;
        let num_bits_height: i32 = (*seq_params).num_bits_height;
        aom_wb_write_literal(wb, coded_width, num_bits_width);
        aom_wb_write_literal(wb, coded_height, num_bits_height);
    } else if (*cm).superres_upscaled_width != (*seq_params).max_frame_width
        || (*cm).superres_upscaled_height != (*seq_params).max_frame_height
    {
        aom_internal_error(
            (*cm).error,
            AOM_CODEC_UNSUP_BITSTREAM,
            b"Frame dimensions are different from the maximum values when frame_size_override_flag is 0\0"
                as *const u8 as *const core::ffi::c_char,
        );
    }
    write_superres_scale(cm, wb);
    write_render_size(cm, wb);
}
#[inline]
unsafe extern "C-unwind" fn write_frame_size_with_refs(
    cm: *const AV1_COMMON,
    wb: *mut aom_write_bit_buffer,
) {
    let mut found: i32 = 0;
    let mut ref_frame: MV_REFERENCE_FRAME = 0;
    ref_frame = LAST_FRAME as i32 as MV_REFERENCE_FRAME;
    while ref_frame as i32 <= ALTREF_FRAME as i32 {
        let cfg: *const YV12_BUFFER_CONFIG = get_ref_frame_yv12_buf(cm, ref_frame);
        if !cfg.is_null() {
            found = ((*cm).superres_upscaled_width
                == (*cfg).c2rust_unnamed_1.c2rust_unnamed.y_crop_width
                && (*cm).superres_upscaled_height
                    == (*cfg).c2rust_unnamed_2.c2rust_unnamed.y_crop_height)
                as i32;
            found &= ((*cm).render_width == (*cfg).render_width
                && (*cm).render_height == (*cfg).render_height) as i32;
        }
        aom_wb_write_bit(wb, found);
        if found != 0 {
            write_superres_scale(cm, wb);
            break;
        } else {
            ref_frame += 1;
        }
    }
    if found == 0 {
        let frame_size_override: i32 = 1;
        write_frame_size(cm, frame_size_override, wb);
    }
}
#[inline]
unsafe extern "C-unwind" fn write_profile(
    profile: BITSTREAM_PROFILE,
    wb: *mut aom_write_bit_buffer,
) {
    if cfg!(debug_assertions) as i32 != 0
        && !(profile as i32 >= PROFILE_0 as i32 && (profile as i32) < MAX_PROFILES as i32)
    {
        crate::platform::ferrisma_assert_fail(
            b"profile >= PROFILE_0 && profile < MAX_PROFILES\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8 as *const core::ffi::c_char,
            2419 as u32,
            (::core::mem::transmute::<[u8; 14], [core::ffi::c_char; 14]>(*b"write_profile\0"))
                .as_ptr(),
        );
    } else {
    };
    aom_wb_write_literal(wb, profile as i32, PROFILE_BITS);
}
#[inline]
unsafe extern "C-unwind" fn write_bitdepth(
    seq_params: *const SequenceHeader,
    wb: *mut aom_write_bit_buffer,
) {
    aom_wb_write_bit(
        wb,
        if (*seq_params).bit_depth as u32 == AOM_BITS_8 as i32 as u32 {
            0
        } else {
            1
        },
    );
    if (*seq_params).profile as i32 == PROFILE_2 as i32
        && (*seq_params).bit_depth as u32 != AOM_BITS_8 as i32 as u32
    {
        aom_wb_write_bit(
            wb,
            if (*seq_params).bit_depth as u32 == AOM_BITS_10 as i32 as u32 {
                0
            } else {
                1
            },
        );
    }
}
#[inline]
unsafe extern "C-unwind" fn write_color_config(
    seq_params: *const SequenceHeader,
    wb: *mut aom_write_bit_buffer,
) {
    write_bitdepth(seq_params, wb);
    let is_monochrome: i32 = (*seq_params).monochrome as i32;
    if (*seq_params).profile as i32 != PROFILE_1 as i32 {
        aom_wb_write_bit(wb, is_monochrome);
    } else {
        if cfg!(debug_assertions) as i32 != 0 && is_monochrome != 0 {
            crate::platform::ferrisma_assert_fail(
                b"!is_monochrome\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8 as *const core::ffi::c_char,
                2441 as u32,
                (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(
                    *b"write_color_config\0",
                ))
                .as_ptr(),
            );
        } else {
        };
    }
    if (*seq_params).color_primaries as u32 == AOM_CICP_CP_UNSPECIFIED as i32 as u32
        && (*seq_params).transfer_characteristics as u32 == AOM_CICP_TC_UNSPECIFIED as i32 as u32
        && (*seq_params).matrix_coefficients as u32 == AOM_CICP_MC_UNSPECIFIED as i32 as u32
    {
        aom_wb_write_bit(wb, 0);
    } else {
        aom_wb_write_bit(wb, 1);
        aom_wb_write_literal(wb, (*seq_params).color_primaries as i32, 8);
        aom_wb_write_literal(wb, (*seq_params).transfer_characteristics as i32, 8);
        aom_wb_write_literal(wb, (*seq_params).matrix_coefficients as i32, 8);
    }
    if is_monochrome != 0 {
        aom_wb_write_bit(wb, (*seq_params).color_range);
        return;
    }
    if (*seq_params).color_primaries as u32 == AOM_CICP_CP_BT_709 as i32 as u32
        && (*seq_params).transfer_characteristics as u32 == AOM_CICP_TC_SRGB as i32 as u32
        && (*seq_params).matrix_coefficients as u32 == AOM_CICP_MC_IDENTITY as i32 as u32
    {
        if cfg!(debug_assertions) as i32 != 0
            && !((*seq_params).subsampling_x == 0 && (*seq_params).subsampling_y == 0)
        {
            crate::platform::ferrisma_assert_fail(
                b"seq_params->subsampling_x == 0 && seq_params->subsampling_y == 0\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8 as *const core::ffi::c_char,
                2460 as u32,
                (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(
                    *b"write_color_config\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        if cfg!(debug_assertions) as i32 != 0
            && !((*seq_params).profile as i32 == PROFILE_1 as i32
                || (*seq_params).profile as i32 == PROFILE_2 as i32
                    && (*seq_params).bit_depth as u32 == AOM_BITS_12 as i32 as u32)
        {
            crate::platform::ferrisma_assert_fail(
                b"seq_params->profile == PROFILE_1 || (seq_params->profile == PROFILE_2 && seq_params->bit_depth == AOM_BITS_12)\0"
                    as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8
                    as *const core::ffi::c_char,
                2463 as u32,
                (::core::mem::transmute::<
                    [u8; 19],
                    [core::ffi::c_char; 19],
                >(*b"write_color_config\0"))
                    .as_ptr(),
            );
        } else {
        };
    } else {
        aom_wb_write_bit(wb, (*seq_params).color_range);
        if (*seq_params).profile as i32 == PROFILE_0 as i32 {
            if cfg!(debug_assertions) as i32 != 0
                && !((*seq_params).subsampling_x == 1 && (*seq_params).subsampling_y == 1)
            {
                crate::platform::ferrisma_assert_fail(
                    b"seq_params->subsampling_x == 1 && seq_params->subsampling_y == 1\0"
                        as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8
                        as *const core::ffi::c_char,
                    2469 as u32,
                    (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(
                        *b"write_color_config\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
        } else if (*seq_params).profile as i32 == PROFILE_1 as i32 {
            if cfg!(debug_assertions) as i32 != 0
                && !((*seq_params).subsampling_x == 0 && (*seq_params).subsampling_y == 0)
            {
                crate::platform::ferrisma_assert_fail(
                    b"seq_params->subsampling_x == 0 && seq_params->subsampling_y == 0\0"
                        as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8
                        as *const core::ffi::c_char,
                    2472 as u32,
                    (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(
                        *b"write_color_config\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
        } else if (*seq_params).profile as i32 == PROFILE_2 as i32 {
            if (*seq_params).bit_depth as u32 == AOM_BITS_12 as i32 as u32 {
                aom_wb_write_bit(wb, (*seq_params).subsampling_x);
                if (*seq_params).subsampling_x == 0 {
                    if cfg!(debug_assertions) as i32 != 0 && !((*seq_params).subsampling_y == 0) {
                        crate::platform::ferrisma_assert_fail(
                            b"seq_params->subsampling_y == 0 && \"4:4:0 subsampling not allowed in AV1\"\0"
                                as *const u8 as *const core::ffi::c_char,
                            b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8
                                as *const core::ffi::c_char,
                            2479 as u32,
                            (::core::mem::transmute::<
                                [u8; 19],
                                [core::ffi::c_char; 19],
                            >(*b"write_color_config\0"))
                                .as_ptr(),
                        );
                    } else {
                    };
                } else {
                    aom_wb_write_bit(wb, (*seq_params).subsampling_y);
                }
            } else {
                if cfg!(debug_assertions) as i32 != 0
                    && !((*seq_params).subsampling_x == 1 && (*seq_params).subsampling_y == 0)
                {
                    crate::platform::ferrisma_assert_fail(
                        b"seq_params->subsampling_x == 1 && seq_params->subsampling_y == 0\0"
                            as *const u8 as *const core::ffi::c_char,
                        b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8
                            as *const core::ffi::c_char,
                        2486 as u32,
                        (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(
                            *b"write_color_config\0",
                        ))
                        .as_ptr(),
                    );
                } else {
                };
            }
        }
        if (*seq_params).matrix_coefficients as u32 == AOM_CICP_MC_IDENTITY as i32 as u32 {
            if cfg!(debug_assertions) as i32 != 0
                && !((*seq_params).subsampling_x == 0 && (*seq_params).subsampling_y == 0)
            {
                crate::platform::ferrisma_assert_fail(
                    b"seq_params->subsampling_x == 0 && seq_params->subsampling_y == 0\0"
                        as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8
                        as *const core::ffi::c_char,
                    2490 as u32,
                    (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(
                        *b"write_color_config\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
        }
        if (*seq_params).subsampling_x == 1 && (*seq_params).subsampling_y == 1 {
            aom_wb_write_literal(wb, (*seq_params).chroma_sample_position as i32, 2);
        }
    }
    aom_wb_write_bit(wb, (*seq_params).separate_uv_delta_q as i32);
}
#[inline]
unsafe extern "C-unwind" fn write_timing_info_header(
    timing_info: *const aom_timing_info_t,
    wb: *mut aom_write_bit_buffer,
) {
    aom_wb_write_unsigned_literal(wb, (*timing_info).num_units_in_display_tick, 32);
    aom_wb_write_unsigned_literal(wb, (*timing_info).time_scale, 32);
    aom_wb_write_bit(wb, (*timing_info).equal_picture_interval);
    if (*timing_info).equal_picture_interval != 0 {
        aom_wb_write_uvlc(
            wb,
            ((*timing_info).num_ticks_per_picture).wrapping_sub(1 as u32),
        );
    }
}
#[inline]
unsafe extern "C-unwind" fn write_decoder_model_info(
    decoder_model_info: *const aom_dec_model_info_t,
    wb: *mut aom_write_bit_buffer,
) {
    aom_wb_write_literal(
        wb,
        (*decoder_model_info).encoder_decoder_buffer_delay_length - 1,
        5,
    );
    aom_wb_write_unsigned_literal(wb, (*decoder_model_info).num_units_in_decoding_tick, 32);
    aom_wb_write_literal(wb, (*decoder_model_info).buffer_removal_time_length - 1, 5);
    aom_wb_write_literal(
        wb,
        (*decoder_model_info).frame_presentation_time_length - 1,
        5,
    );
}
#[inline]
unsafe extern "C-unwind" fn write_dec_model_op_parameters(
    op_params: *const aom_dec_model_op_parameters_t,
    buffer_delay_length: i32,
    wb: *mut aom_write_bit_buffer,
) {
    aom_wb_write_unsigned_literal(wb, (*op_params).decoder_buffer_delay, buffer_delay_length);
    aom_wb_write_unsigned_literal(wb, (*op_params).encoder_buffer_delay, buffer_delay_length);
    aom_wb_write_bit(wb, (*op_params).low_delay_mode_flag);
}
#[inline]
unsafe extern "C-unwind" fn write_tu_pts_info(cm: *mut AV1_COMMON, wb: *mut aom_write_bit_buffer) {
    aom_wb_write_unsigned_literal(
        wb,
        (*cm).frame_presentation_time,
        (*(*cm).seq_params)
            .decoder_model_info
            .frame_presentation_time_length,
    );
}
#[inline]
unsafe extern "C-unwind" fn write_film_grain_params(
    cpi: *const AV1_COMP,
    wb: *mut aom_write_bit_buffer,
) {
    let cm: *const AV1_COMMON = &(*cpi).common;
    let pars: *const aom_film_grain_t = &raw mut (*(*cm).cur_frame).film_grain_params;
    aom_wb_write_bit(wb, (*pars).apply_grain);
    if (*pars).apply_grain == 0 {
        return;
    }
    aom_wb_write_literal(wb, (*pars).random_seed as i32, 16);
    if (*cm).current_frame.frame_type as i32 == INTER_FRAME as i32 {
        aom_wb_write_bit(wb, (*pars).update_parameters);
    }
    if (*pars).update_parameters == 0 {
        let mut ref_frame: i32 = 0;
        let mut ref_idx: i32 = 0;
        ref_frame = LAST_FRAME as i32;
        while ref_frame < REF_FRAMES as i32 {
            ref_idx = get_ref_frame_map_idx(cm, ref_frame as MV_REFERENCE_FRAME);
            if cfg!(debug_assertions) as i32 != 0 && !(ref_idx != -1) {
                crate::platform::ferrisma_assert_fail(
                    b"ref_idx != INVALID_IDX\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8
                        as *const core::ffi::c_char,
                    2556 as u32,
                    (::core::mem::transmute::<[u8; 24], [core::ffi::c_char; 24]>(
                        *b"write_film_grain_params\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            let buf: *const RefCntBuffer = (*cm).ref_frame_map[ref_idx as usize];
            if (*buf).film_grain_params_present as i32 != 0
                && aom_check_grain_params_equiv(pars, &(*buf).film_grain_params) != 0
            {
                break;
            }
            ref_frame += 1;
        }
        if cfg!(debug_assertions) as i32 != 0 && !(ref_frame < REF_FRAMES as i32) {
            crate::platform::ferrisma_assert_fail(
                b"ref_frame < REF_FRAMES\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8 as *const core::ffi::c_char,
                2563 as u32,
                (::core::mem::transmute::<[u8; 24], [core::ffi::c_char; 24]>(
                    *b"write_film_grain_params\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        aom_wb_write_literal(wb, ref_idx, 3);
        return;
    }
    aom_wb_write_literal(wb, (*pars).num_y_points, 4);
    let mut i: i32 = 0;
    while i < (*pars).num_y_points {
        aom_wb_write_literal(wb, (*pars).scaling_points_y[i as usize][0], 8);
        aom_wb_write_literal(wb, (*pars).scaling_points_y[i as usize][1], 8);
        i += 1;
    }
    if (*(*cm).seq_params).monochrome == 0 {
        aom_wb_write_bit(wb, (*pars).chroma_scaling_from_luma);
    } else {
        if cfg!(debug_assertions) as i32 != 0 && (*pars).chroma_scaling_from_luma != 0 {
            crate::platform::ferrisma_assert_fail(
                b"!pars->chroma_scaling_from_luma\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8 as *const core::ffi::c_char,
                2578 as u32,
                (::core::mem::transmute::<[u8; 24], [core::ffi::c_char; 24]>(
                    *b"write_film_grain_params\0",
                ))
                .as_ptr(),
            );
        } else {
        };
    }
    if (*(*cm).seq_params).monochrome as i32 != 0
        || (*pars).chroma_scaling_from_luma != 0
        || (*(*cm).seq_params).subsampling_x == 1
            && (*(*cm).seq_params).subsampling_y == 1
            && (*pars).num_y_points == 0
    {
        if cfg!(debug_assertions) as i32 != 0
            && !((*pars).num_cb_points == 0 && (*pars).num_cr_points == 0)
        {
            crate::platform::ferrisma_assert_fail(
                b"pars->num_cb_points == 0 && pars->num_cr_points == 0\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8 as *const core::ffi::c_char,
                2584 as u32,
                (::core::mem::transmute::<[u8; 24], [core::ffi::c_char; 24]>(
                    *b"write_film_grain_params\0",
                ))
                .as_ptr(),
            );
        } else {
        };
    } else {
        aom_wb_write_literal(wb, (*pars).num_cb_points, 4);
        let mut i_0: i32 = 0;
        while i_0 < (*pars).num_cb_points {
            aom_wb_write_literal(wb, (*pars).scaling_points_cb[i_0 as usize][0], 8);
            aom_wb_write_literal(wb, (*pars).scaling_points_cb[i_0 as usize][1], 8);
            i_0 += 1;
        }
        aom_wb_write_literal(wb, (*pars).num_cr_points, 4);
        let mut i_1: i32 = 0;
        while i_1 < (*pars).num_cr_points {
            aom_wb_write_literal(wb, (*pars).scaling_points_cr[i_1 as usize][0], 8);
            aom_wb_write_literal(wb, (*pars).scaling_points_cr[i_1 as usize][1], 8);
            i_1 += 1;
        }
    }
    aom_wb_write_literal(wb, (*pars).scaling_shift - 8, 2);
    aom_wb_write_literal(wb, (*pars).ar_coeff_lag, 2);
    let num_pos_luma: i32 = 2 * (*pars).ar_coeff_lag * ((*pars).ar_coeff_lag + 1);
    let mut num_pos_chroma: i32 = num_pos_luma;
    if (*pars).num_y_points > 0 {
        num_pos_chroma += 1;
    }
    if (*pars).num_y_points != 0 {
        let mut i_2: i32 = 0;
        while i_2 < num_pos_luma {
            aom_wb_write_literal(wb, (*pars).ar_coeffs_y[i_2 as usize] + 128, 8);
            i_2 += 1;
        }
    }
    if (*pars).num_cb_points != 0 || (*pars).chroma_scaling_from_luma != 0 {
        let mut i_3: i32 = 0;
        while i_3 < num_pos_chroma {
            aom_wb_write_literal(wb, (*pars).ar_coeffs_cb[i_3 as usize] + 128, 8);
            i_3 += 1;
        }
    }
    if (*pars).num_cr_points != 0 || (*pars).chroma_scaling_from_luma != 0 {
        let mut i_4: i32 = 0;
        while i_4 < num_pos_chroma {
            aom_wb_write_literal(wb, (*pars).ar_coeffs_cr[i_4 as usize] + 128, 8);
            i_4 += 1;
        }
    }
    aom_wb_write_literal(wb, (*pars).ar_coeff_shift - 6, 2);
    aom_wb_write_literal(wb, (*pars).grain_scale_shift, 2);
    if (*pars).num_cb_points != 0 {
        aom_wb_write_literal(wb, (*pars).cb_mult, 8);
        aom_wb_write_literal(wb, (*pars).cb_luma_mult, 8);
        aom_wb_write_literal(wb, (*pars).cb_offset, 9);
    }
    if (*pars).num_cr_points != 0 {
        aom_wb_write_literal(wb, (*pars).cr_mult, 8);
        aom_wb_write_literal(wb, (*pars).cr_luma_mult, 8);
        aom_wb_write_literal(wb, (*pars).cr_offset, 9);
    }
    aom_wb_write_bit(wb, (*pars).overlap_flag);
    aom_wb_write_bit(wb, (*pars).clip_to_restricted_range);
}
#[inline]
unsafe extern "C-unwind" fn write_sb_size(
    seq_params: *const SequenceHeader,
    wb: *mut aom_write_bit_buffer,
) {
    if cfg!(debug_assertions) as i32 != 0
        && !((*seq_params).mib_size == mi_size_wide[(*seq_params).sb_size as usize] as i32)
    {
        crate::platform::ferrisma_assert_fail(
            b"seq_params->mib_size == mi_size_wide[seq_params->sb_size]\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8 as *const core::ffi::c_char,
            2648 as u32,
            (::core::mem::transmute::<[u8; 14], [core::ffi::c_char; 14]>(*b"write_sb_size\0"))
                .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0
        && !((*seq_params).mib_size == 1 << (*seq_params).mib_size_log2)
    {
        crate::platform::ferrisma_assert_fail(
            b"seq_params->mib_size == 1 << seq_params->mib_size_log2\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8 as *const core::ffi::c_char,
            2649 as u32,
            (::core::mem::transmute::<[u8; 14], [core::ffi::c_char; 14]>(*b"write_sb_size\0"))
                .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0
        && !((*seq_params).sb_size as i32 == BLOCK_128X128 as i32
            || (*seq_params).sb_size as i32 == BLOCK_64X64 as i32)
    {
        crate::platform::ferrisma_assert_fail(
            b"seq_params->sb_size == BLOCK_128X128 || seq_params->sb_size == BLOCK_64X64\0"
                as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8 as *const core::ffi::c_char,
            2651 as u32,
            (::core::mem::transmute::<[u8; 14], [core::ffi::c_char; 14]>(*b"write_sb_size\0"))
                .as_ptr(),
        );
    } else {
    };
    aom_wb_write_bit(
        wb,
        if (*seq_params).sb_size as i32 == BLOCK_128X128 as i32 {
            1
        } else {
            0
        },
    );
}
#[inline]
unsafe extern "C-unwind" fn write_sequence_header(
    seq_params: *const SequenceHeader,
    wb: *mut aom_write_bit_buffer,
) {
    aom_wb_write_literal(wb, (*seq_params).num_bits_width - 1, 4);
    aom_wb_write_literal(wb, (*seq_params).num_bits_height - 1, 4);
    aom_wb_write_literal(
        wb,
        (*seq_params).max_frame_width - 1,
        (*seq_params).num_bits_width,
    );
    aom_wb_write_literal(
        wb,
        (*seq_params).max_frame_height - 1,
        (*seq_params).num_bits_height,
    );
    if (*seq_params).reduced_still_picture_hdr == 0 {
        aom_wb_write_bit(wb, (*seq_params).frame_id_numbers_present_flag as i32);
        if (*seq_params).frame_id_numbers_present_flag != 0 {
            aom_wb_write_literal(wb, (*seq_params).delta_frame_id_length - 2, 4);
            aom_wb_write_literal(
                wb,
                (*seq_params).frame_id_length - (*seq_params).delta_frame_id_length - 1,
                3,
            );
        }
    }
    write_sb_size(seq_params, wb);
    aom_wb_write_bit(wb, (*seq_params).enable_filter_intra as i32);
    aom_wb_write_bit(wb, (*seq_params).enable_intra_edge_filter as i32);
    if (*seq_params).reduced_still_picture_hdr == 0 {
        aom_wb_write_bit(wb, (*seq_params).enable_interintra_compound as i32);
        aom_wb_write_bit(wb, (*seq_params).enable_masked_compound as i32);
        aom_wb_write_bit(wb, (*seq_params).enable_warped_motion as i32);
        aom_wb_write_bit(wb, (*seq_params).enable_dual_filter as i32);
        aom_wb_write_bit(wb, (*seq_params).order_hint_info.enable_order_hint);
        if (*seq_params).order_hint_info.enable_order_hint != 0 {
            aom_wb_write_bit(wb, (*seq_params).order_hint_info.enable_dist_wtd_comp);
            aom_wb_write_bit(wb, (*seq_params).order_hint_info.enable_ref_frame_mvs);
        }
        if (*seq_params).force_screen_content_tools as i32 == 2 {
            aom_wb_write_bit(wb, 1);
        } else {
            aom_wb_write_bit(wb, 0);
            aom_wb_write_bit(wb, (*seq_params).force_screen_content_tools as i32);
        }
        if (*seq_params).force_screen_content_tools as i32 > 0 {
            if (*seq_params).force_integer_mv as i32 == 2 {
                aom_wb_write_bit(wb, 1);
            } else {
                aom_wb_write_bit(wb, 0);
                aom_wb_write_bit(wb, (*seq_params).force_integer_mv as i32);
            }
        } else {
            if cfg!(debug_assertions) as i32 != 0 && !((*seq_params).force_integer_mv as i32 == 2) {
                crate::platform::ferrisma_assert_fail(
                    b"seq_params->force_integer_mv == 2\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8
                        as *const core::ffi::c_char,
                    2709 as u32,
                    (::core::mem::transmute::<[u8; 22], [core::ffi::c_char; 22]>(
                        *b"write_sequence_header\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
        }
        if (*seq_params).order_hint_info.enable_order_hint != 0 {
            aom_wb_write_literal(wb, (*seq_params).order_hint_info.order_hint_bits_minus_1, 3);
        }
    }
    aom_wb_write_bit(wb, (*seq_params).enable_superres as i32);
    aom_wb_write_bit(wb, (*seq_params).enable_cdef as i32);
    aom_wb_write_bit(wb, (*seq_params).enable_restoration as i32);
}
#[inline]
unsafe extern "C-unwind" fn write_global_motion_params(
    params: *const WarpedMotionParams,
    ref_params: *const WarpedMotionParams,
    wb: *mut aom_write_bit_buffer,
    allow_hp: i32,
) {
    let type_0: TransformationType = (*params).wmtype;
    if cfg!(debug_assertions) as i32 != 0 && !(type_0 as i32 != TRANSLATION as i32) {
        crate::platform::ferrisma_assert_fail(
            b"type != TRANSLATION\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8 as *const core::ffi::c_char,
            2730 as u32,
            (::core::mem::transmute::<[u8; 27], [core::ffi::c_char; 27]>(
                *b"write_global_motion_params\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    aom_wb_write_bit(wb, (type_0 as i32 != IDENTITY as i32) as i32);
    if type_0 as i32 != IDENTITY as i32 {
        aom_wb_write_bit(wb, (type_0 as i32 == ROTZOOM as i32) as i32);
        if type_0 as i32 != ROTZOOM as i32 {
            aom_wb_write_bit(wb, (type_0 as i32 == TRANSLATION as i32) as i32);
        }
    }
    if type_0 as i32 >= ROTZOOM as i32 {
        aom_wb_write_signed_primitive_refsubexpfin(
            wb,
            (GM_ALPHA_MAX + 1) as u16,
            SUBEXPFIN_K as u16,
            (((*ref_params).wmmat[2] >> GM_ALPHA_PREC_DIFF) - (1 << GM_ALPHA_PREC_BITS)) as i16,
            (((*params).wmmat[2] >> GM_ALPHA_PREC_DIFF) - (1 << GM_ALPHA_PREC_BITS)) as i16,
        );
        aom_wb_write_signed_primitive_refsubexpfin(
            wb,
            (GM_ALPHA_MAX + 1) as u16,
            SUBEXPFIN_K as u16,
            ((*ref_params).wmmat[3] >> GM_ALPHA_PREC_DIFF) as i16,
            ((*params).wmmat[3] >> GM_ALPHA_PREC_DIFF) as i16,
        );
    }
    if type_0 as i32 >= AFFINE as i32 {
        aom_wb_write_signed_primitive_refsubexpfin(
            wb,
            (GM_ALPHA_MAX + 1) as u16,
            SUBEXPFIN_K as u16,
            ((*ref_params).wmmat[4] >> GM_ALPHA_PREC_DIFF) as i16,
            ((*params).wmmat[4] >> GM_ALPHA_PREC_DIFF) as i16,
        );
        aom_wb_write_signed_primitive_refsubexpfin(
            wb,
            (GM_ALPHA_MAX + 1) as u16,
            SUBEXPFIN_K as u16,
            (((*ref_params).wmmat[5] >> GM_ALPHA_PREC_DIFF) - (1 << GM_ALPHA_PREC_BITS)) as i16,
            (((*params).wmmat[5] >> GM_ALPHA_PREC_DIFF) - (1 << GM_ALPHA_PREC_BITS)) as i16,
        );
    }
    if type_0 as i32 >= TRANSLATION as i32 {
        let trans_bits: i32 = if type_0 as i32 == TRANSLATION as i32 {
            GM_ABS_TRANS_ONLY_BITS - (allow_hp == 0) as i32
        } else {
            GM_ABS_TRANS_BITS
        };
        let trans_prec_diff: i32 = if type_0 as i32 == TRANSLATION as i32 {
            GM_TRANS_ONLY_PREC_DIFF + (allow_hp == 0) as i32
        } else {
            GM_TRANS_PREC_DIFF
        };
        aom_wb_write_signed_primitive_refsubexpfin(
            wb,
            ((1 << trans_bits) + 1) as u16,
            SUBEXPFIN_K as u16,
            ((*ref_params).wmmat[0] >> trans_prec_diff) as i16,
            ((*params).wmmat[0] >> trans_prec_diff) as i16,
        );
        aom_wb_write_signed_primitive_refsubexpfin(
            wb,
            ((1 << trans_bits) + 1) as u16,
            SUBEXPFIN_K as u16,
            ((*ref_params).wmmat[1] >> trans_prec_diff) as i16,
            ((*params).wmmat[1] >> trans_prec_diff) as i16,
        );
    }
}
#[inline]
unsafe extern "C-unwind" fn write_global_motion(cpi: *mut AV1_COMP, wb: *mut aom_write_bit_buffer) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let mut frame: i32 = 0;
    frame = LAST_FRAME as i32;
    while frame <= ALTREF_FRAME as i32 {
        let ref_params: *const WarpedMotionParams = if !((*cm).prev_frame).is_null() {
            &raw mut *((*(*cm).prev_frame).global_motion)
                .as_mut_ptr()
                .offset(frame as isize) as *mut WarpedMotionParams
                as *const WarpedMotionParams
        } else {
            &raw const default_warp_params
        };
        write_global_motion_params(
            &raw mut *((*cm).global_motion).as_mut_ptr().offset(frame as isize),
            ref_params,
            wb,
            (*cm).features.allow_high_precision_mv as i32,
        );
        frame += 1;
    }
}
unsafe extern "C-unwind" fn check_frame_refs_short_signaling(
    cm: *mut AV1_COMMON,
    enable_ref_short_signaling: bool,
) -> i32 {
    if enable_ref_short_signaling {
        let gld_map_idx: i32 =
            get_ref_frame_map_idx(cm, GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME) as i32;
        let base: i32 = 1 << (*(*cm).seq_params).order_hint_info.order_hint_bits_minus_1 + 1;
        let order_hint_group_cur: i32 =
            ((*cm).current_frame.display_order_hint).wrapping_div(base as u32) as i32;
        let order_hint_group_gld: i32 = ((*(*cm).ref_frame_map[gld_map_idx as usize])
            .display_order_hint)
            .wrapping_div(base as u32) as i32;
        let relative_dist: i32 = ((*cm).current_frame.order_hint)
            .wrapping_sub((*(*cm).ref_frame_map[gld_map_idx as usize]).order_hint)
            as i32;
        if order_hint_group_cur == order_hint_group_gld && relative_dist >= 0 && relative_dist <= 64
        {
            return 1;
        }
        return 0;
    }
    let mut seen_bufs: [*const RefCntBuffer; 7] = [
        0 as *const RefCntBuffer,
        0 as *const RefCntBuffer,
        0 as *const RefCntBuffer,
        0 as *const RefCntBuffer,
        0 as *const RefCntBuffer,
        0 as *const RefCntBuffer,
        0 as *const RefCntBuffer,
    ];
    let mut num_refs: i32 = 0;
    let mut ref_frame: i32 = LAST_FRAME as i32;
    while ref_frame <= ALTREF_FRAME as i32 {
        let buf: *const RefCntBuffer = get_ref_frame_buf(cm, ref_frame as MV_REFERENCE_FRAME);
        if !buf.is_null() {
            let mut seen: i32 = 0;
            let mut i: i32 = 0;
            while i < num_refs {
                if seen_bufs[i as usize] == buf {
                    seen = 1;
                    break;
                } else {
                    i += 1;
                }
            }
            if seen == 0 {
                let fresh22 = num_refs;
                num_refs = num_refs + 1;
                seen_bufs[fresh22 as usize] = buf;
            }
        }
        ref_frame += 1;
    }
    if num_refs < INTER_REFS_PER_FRAME as i32 {
        return 0;
    }
    let mut remapped_ref_idx_decoder: [i32; 8] = [0; 8];
    let lst_map_idx: i32 =
        get_ref_frame_map_idx(cm, LAST_FRAME as i32 as MV_REFERENCE_FRAME) as i32;
    let gld_map_idx_0: i32 =
        get_ref_frame_map_idx(cm, GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME) as i32;
    av1_set_frame_refs(
        cm,
        remapped_ref_idx_decoder.as_mut_ptr(),
        lst_map_idx,
        gld_map_idx_0,
    );
    let mut frame_refs_short_signaling: i32 = 1;
    let mut ref_idx: i32 = 0;
    while ref_idx < INTER_REFS_PER_FRAME as i32 {
        let mut ref_frame_buf_new: *mut RefCntBuffer = 0 as *mut RefCntBuffer;
        if remapped_ref_idx_decoder[ref_idx as usize] != INVALID_IDX {
            ref_frame_buf_new =
                (*cm).ref_frame_map[remapped_ref_idx_decoder[ref_idx as usize] as usize];
        }
        if get_ref_frame_buf(cm, (LAST_FRAME as i32 + ref_idx) as MV_REFERENCE_FRAME)
            != ref_frame_buf_new
        {
            frame_refs_short_signaling = 0;
            break;
        } else {
            ref_idx += 1;
        }
    }
    return frame_refs_short_signaling;
}
#[inline]
unsafe extern "C-unwind" fn write_uncompressed_header_obu(
    cpi: *mut AV1_COMP,
    xd: *mut MACROBLOCKD,
    saved_wb: *mut aom_write_bit_buffer,
    wb: *mut aom_write_bit_buffer,
) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let seq_params: *const SequenceHeader = (*cm).seq_params;
    let quant_params: *const CommonQuantParams = &raw mut (*cm).quant_params;
    let current_frame: *mut CurrentFrame = &raw mut (*cm).current_frame;
    let features: *mut FeatureFlags = &raw mut (*cm).features;
    if !(*cpi).sf.rt_sf.enable_ref_short_signaling
        || (*seq_params).order_hint_info.enable_order_hint == 0
        || (*seq_params).order_hint_info.enable_ref_frame_mvs != 0
    {
        (*current_frame).frame_refs_short_signaling = 0;
    } else {
        (*current_frame).frame_refs_short_signaling = 1;
    }
    if (*seq_params).still_picture != 0 {
        if cfg!(debug_assertions) as i32 != 0 && !((*cm).show_existing_frame == 0) {
            crate::platform::ferrisma_assert_fail(
                b"cm->show_existing_frame == 0\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8 as *const core::ffi::c_char,
                2926 as u32,
                (::core::mem::transmute::<[u8; 30], [core::ffi::c_char; 30]>(
                    *b"write_uncompressed_header_obu\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        if cfg!(debug_assertions) as i32 != 0 && !((*cm).show_frame == 1) {
            crate::platform::ferrisma_assert_fail(
                b"cm->show_frame == 1\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8 as *const core::ffi::c_char,
                2927 as u32,
                (::core::mem::transmute::<[u8; 30], [core::ffi::c_char; 30]>(
                    *b"write_uncompressed_header_obu\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        if cfg!(debug_assertions) as i32 != 0
            && !((*current_frame).frame_type as i32 == KEY_FRAME as i32)
        {
            crate::platform::ferrisma_assert_fail(
                b"current_frame->frame_type == KEY_FRAME\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8 as *const core::ffi::c_char,
                2928 as u32,
                (::core::mem::transmute::<[u8; 30], [core::ffi::c_char; 30]>(
                    *b"write_uncompressed_header_obu\0",
                ))
                .as_ptr(),
            );
        } else {
        };
    }
    if (*seq_params).reduced_still_picture_hdr == 0 {
        if encode_show_existing_frame(cm) != 0 {
            aom_wb_write_bit(wb, 1);
            aom_wb_write_literal(wb, (*cpi).existing_fb_idx_to_show, 3);
            if (*seq_params).decoder_model_info_present_flag as i32 != 0
                && (*seq_params).timing_info.equal_picture_interval == 0
            {
                write_tu_pts_info(cm, wb);
            }
            if (*seq_params).frame_id_numbers_present_flag != 0 {
                let frame_id_len: i32 = (*seq_params).frame_id_length;
                let display_frame_id: i32 =
                    (*cm).ref_frame_id[(*cpi).existing_fb_idx_to_show as usize];
                aom_wb_write_literal(wb, display_frame_id, frame_id_len);
            }
            return;
        } else {
            aom_wb_write_bit(wb, 0);
        }
        aom_wb_write_literal(wb, (*current_frame).frame_type as i32, 2);
        aom_wb_write_bit(wb, (*cm).show_frame);
        if (*cm).show_frame != 0 {
            if (*seq_params).decoder_model_info_present_flag as i32 != 0
                && (*seq_params).timing_info.equal_picture_interval == 0
            {
                write_tu_pts_info(cm, wb);
            }
        } else {
            aom_wb_write_bit(wb, (*cm).showable_frame);
        }
        if frame_is_sframe(cm) != 0 {
            if cfg!(debug_assertions) as i32 != 0 && !(*features).error_resilient_mode {
                crate::platform::ferrisma_assert_fail(
                    b"features->error_resilient_mode\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8
                        as *const core::ffi::c_char,
                    2960 as u32,
                    (::core::mem::transmute::<[u8; 30], [core::ffi::c_char; 30]>(
                        *b"write_uncompressed_header_obu\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
        } else if !((*current_frame).frame_type as i32 == KEY_FRAME as i32 && (*cm).show_frame != 0)
        {
            aom_wb_write_bit(wb, (*features).error_resilient_mode as i32);
        }
    }
    aom_wb_write_bit(wb, (*features).disable_cdf_update as i32);
    if (*seq_params).force_screen_content_tools as i32 == 2 {
        aom_wb_write_bit(wb, (*features).allow_screen_content_tools as i32);
    } else {
        if cfg!(debug_assertions) as i32 != 0
            && !((*features).allow_screen_content_tools as i32
                == (*seq_params).force_screen_content_tools as i32)
        {
            crate::platform::ferrisma_assert_fail(
                b"features->allow_screen_content_tools == seq_params->force_screen_content_tools\0"
                    as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8 as *const core::ffi::c_char,
                2971 as u32,
                (::core::mem::transmute::<[u8; 30], [core::ffi::c_char; 30]>(
                    *b"write_uncompressed_header_obu\0",
                ))
                .as_ptr(),
            );
        } else {
        };
    }
    if (*features).allow_screen_content_tools {
        if (*seq_params).force_integer_mv as i32 == 2 {
            aom_wb_write_bit(wb, (*features).cur_frame_force_integer_mv as i32);
        } else {
            if cfg!(debug_assertions) as i32 != 0
                && !((*features).cur_frame_force_integer_mv as i32
                    == (*seq_params).force_integer_mv as i32)
            {
                crate::platform::ferrisma_assert_fail(
                    b"features->cur_frame_force_integer_mv == seq_params->force_integer_mv\0"
                        as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8
                        as *const core::ffi::c_char,
                    2979 as u32,
                    (::core::mem::transmute::<[u8; 30], [core::ffi::c_char; 30]>(
                        *b"write_uncompressed_header_obu\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
        }
    } else {
        if cfg!(debug_assertions) as i32 != 0
            && !((*features).cur_frame_force_integer_mv as i32 == 0)
        {
            crate::platform::ferrisma_assert_fail(
                b"features->cur_frame_force_integer_mv == 0\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8 as *const core::ffi::c_char,
                2982 as u32,
                (::core::mem::transmute::<[u8; 30], [core::ffi::c_char; 30]>(
                    *b"write_uncompressed_header_obu\0",
                ))
                .as_ptr(),
            );
        } else {
        };
    }
    let mut frame_size_override_flag: i32 = 0;
    if (*seq_params).reduced_still_picture_hdr == 0 {
        if (*seq_params).frame_id_numbers_present_flag != 0 {
            let frame_id_len_0: i32 = (*seq_params).frame_id_length;
            aom_wb_write_literal(wb, (*cm).current_frame_id, frame_id_len_0);
        }
        if (*cm).superres_upscaled_width > (*seq_params).max_frame_width
            || (*cm).superres_upscaled_height > (*seq_params).max_frame_height
        {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_UNSUP_BITSTREAM,
                b"Frame dimensions are larger than the maximum values\0" as *const u8
                    as *const core::ffi::c_char,
            );
        }
        frame_size_override_flag = if frame_is_sframe(cm) != 0 {
            1
        } else {
            ((*cm).superres_upscaled_width != (*seq_params).max_frame_width
                || (*cm).superres_upscaled_height != (*seq_params).max_frame_height)
                as i32
        };
        if frame_is_sframe(cm) == 0 {
            aom_wb_write_bit(wb, frame_size_override_flag);
        }
        if (*seq_params).order_hint_info.enable_order_hint != 0 {
            aom_wb_write_literal(
                wb,
                (*current_frame).order_hint as i32,
                (*seq_params).order_hint_info.order_hint_bits_minus_1 + 1,
            );
        }
        if !(*features).error_resilient_mode && frame_is_intra_only(cm) == 0 {
            aom_wb_write_literal(wb, (*features).primary_ref_frame, PRIMARY_REF_BITS);
        }
    }
    if (*seq_params).decoder_model_info_present_flag != 0 {
        aom_wb_write_bit(wb, (*(*cpi).ppi).buffer_removal_time_present as i32);
        if (*(*cpi).ppi).buffer_removal_time_present {
            let mut op_num: i32 = 0;
            while op_num < (*seq_params).operating_points_cnt_minus_1 + 1 {
                if (*seq_params).op_params[op_num as usize].decoder_model_param_present_flag != 0 {
                    if (*seq_params).operating_point_idc[op_num as usize] == 0
                        || (*seq_params).operating_point_idc[op_num as usize]
                            >> (*cm).temporal_layer_id
                            & 0x1
                            != 0
                            && (*seq_params).operating_point_idc[op_num as usize]
                                >> (*cm).spatial_layer_id + 8
                                & 0x1
                                != 0
                    {
                        aom_wb_write_unsigned_literal(
                            wb,
                            (*cm).buffer_removal_times[op_num as usize],
                            (*seq_params).decoder_model_info.buffer_removal_time_length,
                        );
                        (*cm).buffer_removal_times[op_num as usize] =
                            ((*cm).buffer_removal_times[op_num as usize]).wrapping_add(1);
                        if (*cm).buffer_removal_times[op_num as usize] == 0 as u32 {
                            aom_internal_error(
                                (*cm).error,
                                AOM_CODEC_UNSUP_BITSTREAM,
                                b"buffer_removal_time overflowed\0" as *const u8
                                    as *const core::ffi::c_char,
                            );
                        }
                    }
                }
                op_num += 1;
            }
        }
    }
    if (*current_frame).frame_type as i32 == KEY_FRAME as i32 && (*cm).show_frame == 0
        || (*current_frame).frame_type as i32 == INTER_FRAME as i32
        || (*current_frame).frame_type as i32 == INTRA_ONLY_FRAME as i32
    {
        aom_wb_write_literal(wb, (*current_frame).refresh_frame_flags, REF_FRAMES as i32);
    }
    if frame_is_intra_only(cm) == 0 || (*current_frame).refresh_frame_flags != 0xff {
        if (*features).error_resilient_mode as i32 != 0
            && (*seq_params).order_hint_info.enable_order_hint != 0
        {
            let mut ref_idx: i32 = 0;
            while ref_idx < REF_FRAMES as i32 {
                aom_wb_write_literal(
                    wb,
                    (*(*cm).ref_frame_map[ref_idx as usize]).order_hint as i32,
                    (*seq_params).order_hint_info.order_hint_bits_minus_1 + 1,
                );
                ref_idx += 1;
            }
        }
    }
    if (*current_frame).frame_type as i32 == KEY_FRAME as i32 {
        write_frame_size(cm, frame_size_override_flag, wb);
        if cfg!(debug_assertions) as i32 != 0
            && !(av1_superres_scaled(cm) == 0 || !(*features).allow_intrabc)
        {
            crate::platform::ferrisma_assert_fail(
                b"!av1_superres_scaled(cm) || !features->allow_intrabc\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8 as *const core::ffi::c_char,
                3064 as u32,
                (::core::mem::transmute::<[u8; 30], [core::ffi::c_char; 30]>(
                    *b"write_uncompressed_header_obu\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        if (*features).allow_screen_content_tools as i32 != 0 && av1_superres_scaled(cm) == 0 {
            aom_wb_write_bit(wb, (*features).allow_intrabc as i32);
        }
    } else if (*current_frame).frame_type as i32 == INTRA_ONLY_FRAME as i32 {
        write_frame_size(cm, frame_size_override_flag, wb);
        if cfg!(debug_assertions) as i32 != 0
            && !(av1_superres_scaled(cm) == 0 || !(*features).allow_intrabc)
        {
            crate::platform::ferrisma_assert_fail(
                b"!av1_superres_scaled(cm) || !features->allow_intrabc\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8 as *const core::ffi::c_char,
                3070 as u32,
                (::core::mem::transmute::<[u8; 30], [core::ffi::c_char; 30]>(
                    *b"write_uncompressed_header_obu\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        if (*features).allow_screen_content_tools as i32 != 0 && av1_superres_scaled(cm) == 0 {
            aom_wb_write_bit(wb, (*features).allow_intrabc as i32);
        }
    } else if (*current_frame).frame_type as i32 == INTER_FRAME as i32 || frame_is_sframe(cm) != 0 {
        let mut ref_frame: MV_REFERENCE_FRAME = 0;
        if (*current_frame).frame_refs_short_signaling != 0 {
            (*current_frame).frame_refs_short_signaling =
                check_frame_refs_short_signaling(cm, (*cpi).sf.rt_sf.enable_ref_short_signaling);
        }
        if (*seq_params).order_hint_info.enable_order_hint != 0 {
            aom_wb_write_bit(wb, (*current_frame).frame_refs_short_signaling);
        }
        if (*current_frame).frame_refs_short_signaling != 0 {
            let lst_ref: i32 =
                get_ref_frame_map_idx(cm, LAST_FRAME as i32 as MV_REFERENCE_FRAME) as i32;
            aom_wb_write_literal(wb, lst_ref, REF_FRAMES_LOG2);
            let gld_ref: i32 =
                get_ref_frame_map_idx(cm, GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME) as i32;
            aom_wb_write_literal(wb, gld_ref, REF_FRAMES_LOG2);
        }
        let mut first_ref_map_idx: i32 = INVALID_IDX;
        if (*(*cpi).ppi).rtc_ref.set_ref_frame_config != 0 {
            ref_frame = LAST_FRAME as i32 as MV_REFERENCE_FRAME;
            while ref_frame as i32 <= ALTREF_FRAME as i32 {
                if (*(*cpi).ppi).rtc_ref.reference[(ref_frame as i32 - 1) as usize] == 1 {
                    first_ref_map_idx =
                        (*(*cpi).ppi).rtc_ref.ref_idx[(ref_frame as i32 - 1) as usize];
                    break;
                } else {
                    ref_frame += 1;
                }
            }
        }
        ref_frame = LAST_FRAME as i32 as MV_REFERENCE_FRAME;
        while ref_frame as i32 <= ALTREF_FRAME as i32 {
            if cfg!(debug_assertions) as i32 != 0 && !(get_ref_frame_map_idx(cm, ref_frame) != -1) {
                crate::platform::ferrisma_assert_fail(
                    b"get_ref_frame_map_idx(cm, ref_frame) != INVALID_IDX\0" as *const u8
                        as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8
                        as *const core::ffi::c_char,
                    3122 as u32,
                    (::core::mem::transmute::<[u8; 30], [core::ffi::c_char; 30]>(
                        *b"write_uncompressed_header_obu\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            if (*current_frame).frame_refs_short_signaling == 0 {
                if (*(*cpi).ppi).rtc_ref.set_ref_frame_config != 0
                    && first_ref_map_idx != INVALID_IDX
                    && (*cpi).svc.number_spatial_layers == 1
                    && (*seq_params).order_hint_info.enable_order_hint == 0
                {
                    let map_idx: i32 =
                        if (*(*cpi).ppi).rtc_ref.reference[(ref_frame as i32 - 1) as usize] != 0 {
                            get_ref_frame_map_idx(cm, ref_frame) as i32
                        } else {
                            first_ref_map_idx
                        };
                    aom_wb_write_literal(wb, map_idx, REF_FRAMES_LOG2);
                } else {
                    aom_wb_write_literal(wb, get_ref_frame_map_idx(cm, ref_frame), REF_FRAMES_LOG2);
                }
            }
            if (*seq_params).frame_id_numbers_present_flag != 0 {
                let i: i32 = get_ref_frame_map_idx(cm, ref_frame);
                let frame_id_len_1: i32 = (*seq_params).frame_id_length;
                let diff_len: i32 = (*seq_params).delta_frame_id_length;
                let delta_frame_id_minus_1: i32 = ((*cm).current_frame_id
                    - (*cm).ref_frame_id[i as usize]
                    + (1 << frame_id_len_1))
                    % (1 << frame_id_len_1)
                    - 1;
                if delta_frame_id_minus_1 < 0 || delta_frame_id_minus_1 >= 1 << diff_len {
                    aom_internal_error(
                        (*cm).error,
                        AOM_CODEC_ERROR,
                        b"Invalid delta_frame_id_minus_1\0" as *const u8
                            as *const core::ffi::c_char,
                    );
                }
                aom_wb_write_literal(wb, delta_frame_id_minus_1, diff_len);
            }
            ref_frame += 1;
        }
        if !(*features).error_resilient_mode && frame_size_override_flag != 0 {
            write_frame_size_with_refs(cm, wb);
        } else {
            write_frame_size(cm, frame_size_override_flag, wb);
        }
        if !(*features).cur_frame_force_integer_mv {
            aom_wb_write_bit(wb, (*features).allow_high_precision_mv as i32);
        }
        write_frame_interp_filter((*features).interp_filter, wb);
        aom_wb_write_bit(wb, (*features).switchable_motion_mode as i32);
        if frame_might_allow_ref_frame_mvs(cm) != 0 {
            aom_wb_write_bit(wb, (*features).allow_ref_frame_mvs as i32);
        } else {
            if cfg!(debug_assertions) as i32 != 0 && !((*features).allow_ref_frame_mvs as i32 == 0)
            {
                crate::platform::ferrisma_assert_fail(
                    b"features->allow_ref_frame_mvs == 0\0" as *const u8
                        as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8
                        as *const core::ffi::c_char,
                    3171 as u32,
                    (::core::mem::transmute::<[u8; 30], [core::ffi::c_char; 30]>(
                        *b"write_uncompressed_header_obu\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
        }
    }
    let might_bwd_adapt: i32 =
        ((*seq_params).reduced_still_picture_hdr == 0 && !(*features).disable_cdf_update) as i32;
    if (*cm).tiles.large_scale != 0 {
        if cfg!(debug_assertions) as i32 != 0
            && !((*features).refresh_frame_context as i32 == REFRESH_FRAME_CONTEXT_DISABLED as i32)
        {
            crate::platform::ferrisma_assert_fail(
                b"features->refresh_frame_context == REFRESH_FRAME_CONTEXT_DISABLED\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8 as *const core::ffi::c_char,
                3179 as u32,
                (::core::mem::transmute::<[u8; 30], [core::ffi::c_char; 30]>(
                    *b"write_uncompressed_header_obu\0",
                ))
                .as_ptr(),
            );
        } else {
        };
    }
    if might_bwd_adapt != 0 {
        aom_wb_write_bit(
            wb,
            ((*features).refresh_frame_context as i32 == REFRESH_FRAME_CONTEXT_DISABLED as i32)
                as i32,
        );
    }
    write_tile_info(cm, saved_wb, wb);
    encode_quantization(
        quant_params,
        av1_num_planes(cm),
        (*(*cm).seq_params).separate_uv_delta_q != 0,
        wb,
    );
    encode_segmentation(cm, wb);
    let delta_q_info: *const DeltaQInfo = &raw mut (*cm).delta_q_info;
    if (*delta_q_info).delta_q_present_flag != 0 {
        if cfg!(debug_assertions) as i32 != 0 && !((*quant_params).base_qindex > 0) {
            crate::platform::ferrisma_assert_fail(
                b"quant_params->base_qindex > 0\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8 as *const core::ffi::c_char,
                3192 as u32,
                (::core::mem::transmute::<[u8; 30], [core::ffi::c_char; 30]>(
                    *b"write_uncompressed_header_obu\0",
                ))
                .as_ptr(),
            );
        } else {
        };
    }
    if (*quant_params).base_qindex > 0 {
        aom_wb_write_bit(wb, (*delta_q_info).delta_q_present_flag);
        if (*delta_q_info).delta_q_present_flag != 0 {
            aom_wb_write_literal(wb, get_msb((*delta_q_info).delta_q_res as u32), 2);
            (*xd).current_base_qindex = (*quant_params).base_qindex;
            if (*features).allow_intrabc {
                if cfg!(debug_assertions) as i32 != 0
                    && !((*delta_q_info).delta_lf_present_flag == 0)
                {
                    crate::platform::ferrisma_assert_fail(
                        b"delta_q_info->delta_lf_present_flag == 0\0" as *const u8
                            as *const core::ffi::c_char,
                        b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8
                            as *const core::ffi::c_char,
                        3199 as u32,
                        (::core::mem::transmute::<[u8; 30], [core::ffi::c_char; 30]>(
                            *b"write_uncompressed_header_obu\0",
                        ))
                        .as_ptr(),
                    );
                } else {
                };
            } else {
                aom_wb_write_bit(wb, (*delta_q_info).delta_lf_present_flag);
            }
            if (*delta_q_info).delta_lf_present_flag != 0 {
                aom_wb_write_literal(wb, get_msb((*delta_q_info).delta_lf_res as u32), 2);
                aom_wb_write_bit(wb, (*delta_q_info).delta_lf_multi);
                av1_reset_loop_filter_delta(xd, av1_num_planes(cm));
            }
        }
    }
    if (*features).all_lossless {
        if cfg!(debug_assertions) as i32 != 0 && av1_superres_scaled(cm) != 0 {
            crate::platform::ferrisma_assert_fail(
                b"!av1_superres_scaled(cm)\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8 as *const core::ffi::c_char,
                3211 as u32,
                (::core::mem::transmute::<[u8; 30], [core::ffi::c_char; 30]>(
                    *b"write_uncompressed_header_obu\0",
                ))
                .as_ptr(),
            );
        } else {
        };
    } else {
        if !(*features).coded_lossless {
            encode_loopfilter(cm, wb);
            encode_cdef(cm, wb);
        }
        encode_restoration_mode(cm, wb);
    }
    if (*features).coded_lossless {
        if cfg!(debug_assertions) as i32 != 0 && !((*features).tx_mode as i32 == ONLY_4X4 as i32) {
            crate::platform::ferrisma_assert_fail(
                b"features->tx_mode == ONLY_4X4\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8 as *const core::ffi::c_char,
                3222 as u32,
                (::core::mem::transmute::<[u8; 30], [core::ffi::c_char; 30]>(
                    *b"write_uncompressed_header_obu\0",
                ))
                .as_ptr(),
            );
        } else {
        };
    } else {
        aom_wb_write_bit(
            wb,
            ((*features).tx_mode as i32 == TX_MODE_SELECT as i32) as i32,
        );
    }
    if frame_is_intra_only(cm) == 0 {
        let use_hybrid_pred: i32 =
            ((*current_frame).reference_mode as i32 == REFERENCE_MODE_SELECT as i32) as i32;
        aom_wb_write_bit(wb, use_hybrid_pred);
    }
    if (*current_frame).skip_mode_info.skip_mode_allowed != 0 {
        aom_wb_write_bit(wb, (*current_frame).skip_mode_info.skip_mode_flag);
    }
    if frame_might_allow_warped_motion(cm) != 0 {
        aom_wb_write_bit(wb, (*features).allow_warped_motion as i32);
    } else {
        if cfg!(debug_assertions) as i32 != 0 && (*features).allow_warped_motion {
            crate::platform::ferrisma_assert_fail(
                b"!features->allow_warped_motion\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8 as *const core::ffi::c_char,
                3239 as u32,
                (::core::mem::transmute::<[u8; 30], [core::ffi::c_char; 30]>(
                    *b"write_uncompressed_header_obu\0",
                ))
                .as_ptr(),
            );
        } else {
        };
    }
    aom_wb_write_bit(wb, (*features).reduced_tx_set_used as i32);
    if frame_is_intra_only(cm) == 0 {
        write_global_motion(cpi, wb);
    }
    if (*seq_params).film_grain_params_present as i32 != 0
        && ((*cm).show_frame != 0 || (*cm).showable_frame != 0)
    {
        write_film_grain_params(cpi, wb);
    }
    if (*cm).tiles.large_scale != 0 {
        write_ext_tile_info(cm, saved_wb, wb);
    }
}
extern "C-unwind" fn choose_size_bytes(mut size: u32, spare_msbs: i32) -> i32 {
    if spare_msbs > 0 && size >> 32 - spare_msbs != 0 as u32 {
        return -1;
    }
    size <<= spare_msbs;
    if size >> 24 != 0 as u32 {
        return 4;
    } else if size >> 16 != 0 as u32 {
        return 3;
    } else if size >> 8 != 0 as u32 {
        return 2;
    } else {
        return 1;
    };
}
#[inline]
unsafe extern "C-unwind" fn mem_put_varsize(dst: *mut u8, sz: i32, val: i32) {
    match sz {
        1 => {
            *dst.offset(0) = (val & 0xff) as u8;
        }
        2 => {
            mem_put_le16_as_int(dst as *mut core::ffi::c_void, val);
        }
        3 => {
            mem_put_le24_as_int(dst as *mut core::ffi::c_void, val);
        }
        4 => {
            mem_put_le32_as_int(dst as *mut core::ffi::c_void, val);
        }
        _ => {
            if cfg!(debug_assertions) as i32 != 0 && !(0 != 0) {
                crate::platform::ferrisma_assert_fail(
                    b"0 && \"Invalid size\"\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8
                        as *const core::ffi::c_char,
                    3279 as u32,
                    (::core::mem::transmute::<[u8; 16], [core::ffi::c_char; 16]>(
                        *b"mem_put_varsize\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
        }
    };
}
unsafe extern "C-unwind" fn remux_tiles(
    tiles: *const CommonTileParams,
    dst: *mut u8,
    data_size: u32,
    max_tile_size: u32,
    max_tile_col_size: u32,
    tile_size_bytes: *mut i32,
    tile_col_size_bytes: *mut i32,
) -> i32 {
    let mut tsb: i32 = 0;
    let mut tcsb: i32 = 0;
    if (*tiles).large_scale != 0 {
        tsb = choose_size_bytes(max_tile_size, 1);
        tcsb = choose_size_bytes(max_tile_col_size, 0);
    } else {
        tsb = choose_size_bytes(max_tile_size, 0);
        tcsb = 4;
    }
    if cfg!(debug_assertions) as i32 != 0 && !(tsb > 0) {
        crate::platform::ferrisma_assert_fail(
            b"tsb > 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8 as *const core::ffi::c_char,
            3303 as u32,
            (::core::mem::transmute::<[u8; 12], [core::ffi::c_char; 12]>(*b"remux_tiles\0"))
                .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(tcsb > 0) {
        crate::platform::ferrisma_assert_fail(
            b"tcsb > 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8 as *const core::ffi::c_char,
            3304 as u32,
            (::core::mem::transmute::<[u8; 12], [core::ffi::c_char; 12]>(*b"remux_tiles\0"))
                .as_ptr(),
        );
    } else {
    };
    *tile_size_bytes = tsb;
    *tile_col_size_bytes = tcsb;
    if tsb == 4 && tcsb == 4 {
        return data_size as i32;
    }
    let mut wpos: u32 = 0 as u32;
    let mut rpos: u32 = 0 as u32;
    if (*tiles).large_scale != 0 {
        let mut tile_row: i32 = 0;
        let mut tile_col: i32 = 0;
        tile_col = 0;
        while tile_col < (*tiles).cols {
            if tile_col < (*tiles).cols - 1 {
                let mut tile_col_size: u32 =
                    mem_get_le32_as_int(dst.offset(rpos as isize) as *const core::ffi::c_void)
                        as u32;
                rpos = rpos.wrapping_add(4 as u32);
                tile_col_size = tile_col_size.wrapping_sub(((4 - tsb) * (*tiles).rows) as u32);
                mem_put_varsize(dst.offset(wpos as isize), tcsb, tile_col_size as i32);
                wpos = wpos.wrapping_add(tcsb as u32);
            }
            tile_row = 0;
            while tile_row < (*tiles).rows {
                let mut tile_header: u32 =
                    mem_get_le32_as_int(dst.offset(rpos as isize) as *const core::ffi::c_void)
                        as u32;
                rpos = rpos.wrapping_add(4 as u32);
                if tile_header >> 31 != 0 as u32 {
                    if tsb < 4 {
                        tile_header >>= 32 - 8 * tsb;
                    }
                    mem_put_varsize(dst.offset(wpos as isize), tsb, tile_header as i32);
                    wpos = wpos.wrapping_add(tsb as u32);
                } else {
                    mem_put_varsize(dst.offset(wpos as isize), tsb, tile_header as i32);
                    wpos = wpos.wrapping_add(tsb as u32);
                    tile_header = tile_header.wrapping_add(AV1_MIN_TILE_SIZE_BYTES as u32);
                    memmove(
                        dst.offset(wpos as isize) as *mut core::ffi::c_void,
                        dst.offset(rpos as isize) as *const core::ffi::c_void,
                        tile_header as usize,
                    );
                    rpos = rpos.wrapping_add(tile_header);
                    wpos = wpos.wrapping_add(tile_header);
                }
                tile_row += 1;
            }
            tile_col += 1;
        }
        if cfg!(debug_assertions) as i32 != 0 && !(rpos > wpos) {
            crate::platform::ferrisma_assert_fail(
                b"rpos > wpos\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8 as *const core::ffi::c_char,
                3354 as u32,
                (::core::mem::transmute::<[u8; 12], [core::ffi::c_char; 12]>(*b"remux_tiles\0"))
                    .as_ptr(),
            );
        } else {
        };
        if cfg!(debug_assertions) as i32 != 0 && !(rpos == data_size) {
            crate::platform::ferrisma_assert_fail(
                b"rpos == data_size\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8 as *const core::ffi::c_char,
                3355 as u32,
                (::core::mem::transmute::<[u8; 12], [core::ffi::c_char; 12]>(*b"remux_tiles\0"))
                    .as_ptr(),
            );
        } else {
        };
        return wpos as i32;
    }
    let n_tiles: i32 = (*tiles).cols * (*tiles).rows;
    let mut n: i32 = 0;
    n = 0;
    while n < n_tiles {
        let mut tile_size: i32 = 0;
        if n == n_tiles - 1 {
            tile_size = data_size.wrapping_sub(rpos) as i32;
        } else {
            tile_size =
                mem_get_le32_as_int(dst.offset(rpos as isize) as *const core::ffi::c_void) as i32;
            rpos = rpos.wrapping_add(4 as u32);
            mem_put_varsize(dst.offset(wpos as isize), tsb, tile_size);
            tile_size += AV1_MIN_TILE_SIZE_BYTES;
            wpos = wpos.wrapping_add(tsb as u32);
        }
        memmove(
            dst.offset(wpos as isize) as *mut core::ffi::c_void,
            dst.offset(rpos as isize) as *const core::ffi::c_void,
            tile_size as usize,
        );
        rpos = rpos.wrapping_add(tile_size as u32);
        wpos = wpos.wrapping_add(tile_size as u32);
        n += 1;
    }
    if cfg!(debug_assertions) as i32 != 0 && !(rpos > wpos) {
        crate::platform::ferrisma_assert_fail(
            b"rpos > wpos\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8 as *const core::ffi::c_char,
            3381 as u32,
            (::core::mem::transmute::<[u8; 12], [core::ffi::c_char; 12]>(*b"remux_tiles\0"))
                .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(rpos == data_size) {
        crate::platform::ferrisma_assert_fail(
            b"rpos == data_size\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8 as *const core::ffi::c_char,
            3382 as u32,
            (::core::mem::transmute::<[u8; 12], [core::ffi::c_char; 12]>(*b"remux_tiles\0"))
                .as_ptr(),
        );
    } else {
    };
    return wpos as i32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_write_obu_header")]
pub unsafe extern "C-unwind" fn av1_write_obu_header(
    level_params: *mut AV1LevelParams,
    frame_header_count: *mut i32,
    obu_type: OBU_TYPE,
    has_nonzero_operating_point_idc: bool,
    is_layer_specific_obu: bool,
    obu_extension: i32,
    dst: *mut u8,
) -> u32 {
    if cfg!(debug_assertions) as i32 != 0
        && !(has_nonzero_operating_point_idc || obu_extension == 0)
    {
        crate::platform::ferrisma_assert_fail(
            b"IMPLIES(!has_nonzero_operating_point_idc, obu_extension == 0)\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8 as *const core::ffi::c_char,
            3392 as u32,
            (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                *b"av1_write_obu_header\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if (*level_params).keep_level_stats != 0
        && (obu_type as i32 == OBU_FRAME as i32 || obu_type as i32 == OBU_FRAME_HEADER as i32)
    {
        *frame_header_count += 1;
    }
    let mut size: u32 = 0 as u32;
    let obu_extension_flag: i32 =
        (has_nonzero_operating_point_idc as i32 != 0 && is_layer_specific_obu as i32 != 0) as i32;
    let obu_has_size_field: i32 = 1;
    *dst.offset(0) =
        ((obu_type as i32) << 3 | obu_extension_flag << 2 | obu_has_size_field << 1) as u8;
    size = size.wrapping_add(1);
    if obu_extension_flag != 0 {
        *dst.offset(1) = (obu_extension & 0xff) as u8;
        size = size.wrapping_add(1);
    }
    return size;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_write_uleb_obu_size"
)]
pub unsafe extern "C-unwind" fn av1_write_uleb_obu_size(
    obu_payload_size: usize,
    dest: *mut u8,
    dest_size: usize,
) -> i32 {
    let mut coded_obu_size: usize = 0 as usize;
    if aom_uleb_encode(
        obu_payload_size as u64,
        dest_size,
        dest,
        &raw mut coded_obu_size,
    ) != 0
    {
        return AOM_CODEC_ERROR as i32;
    }
    if coded_obu_size != dest_size {
        return AOM_CODEC_ERROR as i32;
    }
    return AOM_CODEC_OK as i32;
}
unsafe extern "C-unwind" fn av1_write_uleb_obu_size_unsafe(
    obu_payload_size: usize,
    dest: *mut u8,
) -> i32 {
    let mut coded_obu_size: usize = 0 as usize;
    if aom_uleb_encode(
        obu_payload_size as u64,
        ::core::mem::size_of::<u32>() as usize,
        dest,
        &raw mut coded_obu_size,
    ) != 0
    {
        return AOM_CODEC_ERROR as i32;
    }
    return AOM_CODEC_OK as i32;
}
unsafe extern "C-unwind" fn obu_memmove(
    obu_header_size: usize,
    obu_payload_size: usize,
    data: *mut u8,
    data_size: usize,
) -> usize {
    let length_field_size: usize = aom_uleb_size_in_bytes(obu_payload_size as u64) as usize;
    let move_dst_offset: usize = obu_header_size.wrapping_add(length_field_size);
    let move_src_offset: usize = obu_header_size;
    let move_size: usize = obu_payload_size;
    if move_size > data_size || move_src_offset > data_size.wrapping_sub(move_size) {
        if cfg!(debug_assertions) as i32 != 0 && !(0 != 0) {
            crate::platform::ferrisma_assert_fail(
                b"0 && \"obu_memmove: output buffer overflow\"\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8 as *const core::ffi::c_char,
                3466 as u32,
                (::core::mem::transmute::<[u8; 12], [core::ffi::c_char; 12]>(*b"obu_memmove\0"))
                    .as_ptr(),
            );
        } else {
        };
        return 0 as usize;
    }
    if move_dst_offset > data_size.wrapping_sub(move_size) {
        return 0 as usize;
    }
    memmove(
        data.offset(move_dst_offset as isize) as *mut core::ffi::c_void,
        data.offset(move_src_offset as isize) as *const core::ffi::c_void,
        move_size,
    );
    return length_field_size;
}
unsafe extern "C-unwind" fn obu_memmove_unsafe(
    obu_header_size: usize,
    obu_payload_size: usize,
    data: *mut u8,
) -> usize {
    let length_field_size: usize = aom_uleb_size_in_bytes(obu_payload_size as u64) as usize;
    let move_dst_offset: usize = obu_header_size.wrapping_add(length_field_size);
    let move_src_offset: usize = obu_header_size;
    let move_size: usize = obu_payload_size;
    memmove(
        data.offset(move_dst_offset as isize) as *mut core::ffi::c_void,
        data.offset(move_src_offset as isize) as *const core::ffi::c_void,
        move_size,
    );
    return length_field_size;
}
#[inline]
unsafe extern "C-unwind" fn add_trailing_bits(wb: *mut aom_write_bit_buffer) {
    if aom_wb_is_byte_aligned(wb) != 0 {
        aom_wb_write_literal(wb, 0x80, 8);
    } else {
        aom_wb_write_bit(wb, 1);
    };
}
#[inline]
unsafe extern "C-unwind" fn write_bitstream_level(
    seq_level_idx: AV1_LEVEL,
    wb: *mut aom_write_bit_buffer,
) {
    if cfg!(debug_assertions) as i32 != 0 && is_valid_seq_level_idx(seq_level_idx) == 0 {
        crate::platform::ferrisma_assert_fail(
            b"is_valid_seq_level_idx(seq_level_idx)\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8 as *const core::ffi::c_char,
            3499 as u32,
            (::core::mem::transmute::<[u8; 22], [core::ffi::c_char; 22]>(
                *b"write_bitstream_level\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    aom_wb_write_literal(wb, seq_level_idx as i32, LEVEL_BITS);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_write_sequence_header_obu"
)]
pub unsafe extern "C-unwind" fn av1_write_sequence_header_obu(
    seq_params: *const SequenceHeader,
    dst: *mut u8,
    dst_size: usize,
) -> u32 {
    let mut wb: aom_write_bit_buffer = {
        let init = aom_write_bit_buffer {
            bit_buffer: dst,
            bit_offset: 0 as u32,
        };
        init
    };
    let mut size: u32 = 0 as u32;
    write_profile((*seq_params).profile, &raw mut wb);
    aom_wb_write_bit(&raw mut wb, (*seq_params).still_picture as i32);
    if cfg!(debug_assertions) as i32 != 0
        && !((*seq_params).still_picture != 0 || (*seq_params).reduced_still_picture_hdr == 0)
    {
        crate::platform::ferrisma_assert_fail(
            b"IMPLIES(!seq_params->still_picture, !seq_params->reduced_still_picture_hdr)\0"
                as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8 as *const core::ffi::c_char,
            3515 as u32,
            (::core::mem::transmute::<[u8; 30], [core::ffi::c_char; 30]>(
                *b"av1_write_sequence_header_obu\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    aom_wb_write_bit(&raw mut wb, (*seq_params).reduced_still_picture_hdr as i32);
    if (*seq_params).reduced_still_picture_hdr != 0 {
        if cfg!(debug_assertions) as i32 != 0 && !((*seq_params).timing_info_present == 0) {
            crate::platform::ferrisma_assert_fail(
                b"seq_params->timing_info_present == 0\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8 as *const core::ffi::c_char,
                3520 as u32,
                (::core::mem::transmute::<[u8; 30], [core::ffi::c_char; 30]>(
                    *b"av1_write_sequence_header_obu\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        if cfg!(debug_assertions) as i32 != 0
            && !((*seq_params).decoder_model_info_present_flag as i32 == 0)
        {
            crate::platform::ferrisma_assert_fail(
                b"seq_params->decoder_model_info_present_flag == 0\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8 as *const core::ffi::c_char,
                3521 as u32,
                (::core::mem::transmute::<[u8; 30], [core::ffi::c_char; 30]>(
                    *b"av1_write_sequence_header_obu\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        if cfg!(debug_assertions) as i32 != 0
            && !((*seq_params).display_model_info_present_flag as i32 == 0)
        {
            crate::platform::ferrisma_assert_fail(
                b"seq_params->display_model_info_present_flag == 0\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8 as *const core::ffi::c_char,
                3522 as u32,
                (::core::mem::transmute::<[u8; 30], [core::ffi::c_char; 30]>(
                    *b"av1_write_sequence_header_obu\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        write_bitstream_level((*seq_params).seq_level_idx[0], &raw mut wb);
    } else {
        aom_wb_write_bit(&raw mut wb, (*seq_params).timing_info_present);
        if (*seq_params).timing_info_present != 0 {
            write_timing_info_header(&(*seq_params).timing_info, &raw mut wb);
            aom_wb_write_bit(
                &raw mut wb,
                (*seq_params).decoder_model_info_present_flag as i32,
            );
            if (*seq_params).decoder_model_info_present_flag != 0 {
                write_decoder_model_info(&(*seq_params).decoder_model_info, &raw mut wb);
            }
        }
        aom_wb_write_bit(
            &raw mut wb,
            (*seq_params).display_model_info_present_flag as i32,
        );
        aom_wb_write_literal(
            &raw mut wb,
            (*seq_params).operating_points_cnt_minus_1,
            OP_POINTS_CNT_MINUS_1_BITS,
        );
        let mut i: i32 = 0;
        i = 0;
        while i < (*seq_params).operating_points_cnt_minus_1 + 1 {
            aom_wb_write_literal(
                &raw mut wb,
                (*seq_params).operating_point_idc[i as usize],
                OP_POINTS_IDC_BITS,
            );
            write_bitstream_level((*seq_params).seq_level_idx[i as usize], &raw mut wb);
            if (*seq_params).seq_level_idx[i as usize] as i32 >= SEQ_LEVEL_4_0 as i32 {
                aom_wb_write_bit(&raw mut wb, (*seq_params).tier[i as usize] as i32);
            }
            if (*seq_params).decoder_model_info_present_flag != 0 {
                aom_wb_write_bit(
                    &raw mut wb,
                    (*seq_params).op_params[i as usize].decoder_model_param_present_flag,
                );
                if (*seq_params).op_params[i as usize].decoder_model_param_present_flag != 0 {
                    write_dec_model_op_parameters(
                        &*((*seq_params).op_params).as_ptr().offset(i as isize),
                        (*seq_params)
                            .decoder_model_info
                            .encoder_decoder_buffer_delay_length,
                        &raw mut wb,
                    );
                }
            }
            if (*seq_params).display_model_info_present_flag != 0 {
                aom_wb_write_bit(
                    &raw mut wb,
                    (*seq_params).op_params[i as usize].display_model_param_present_flag,
                );
                if (*seq_params).op_params[i as usize].display_model_param_present_flag != 0 {
                    if cfg!(debug_assertions) as i32 != 0
                        && !((*seq_params).op_params[i as usize].initial_display_delay >= 1)
                    {
                        crate::platform::ferrisma_assert_fail(
                            b"seq_params->op_params[i].initial_display_delay >= 1\0" as *const u8
                                as *const core::ffi::c_char,
                            b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8
                                as *const core::ffi::c_char,
                            3561 as u32,
                            (::core::mem::transmute::<[u8; 30], [core::ffi::c_char; 30]>(
                                *b"av1_write_sequence_header_obu\0",
                            ))
                            .as_ptr(),
                        );
                    } else {
                    };
                    if cfg!(debug_assertions) as i32 != 0
                        && !((*seq_params).op_params[i as usize].initial_display_delay <= 10)
                    {
                        crate::platform::ferrisma_assert_fail(
                            b"seq_params->op_params[i].initial_display_delay <= 10\0" as *const u8
                                as *const core::ffi::c_char,
                            b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8
                                as *const core::ffi::c_char,
                            3562 as u32,
                            (::core::mem::transmute::<[u8; 30], [core::ffi::c_char; 30]>(
                                *b"av1_write_sequence_header_obu\0",
                            ))
                            .as_ptr(),
                        );
                    } else {
                    };
                    aom_wb_write_literal(
                        &raw mut wb,
                        (*seq_params).op_params[i as usize].initial_display_delay - 1,
                        4,
                    );
                }
            }
            i += 1;
        }
    }
    write_sequence_header(seq_params, &raw mut wb);
    write_color_config(seq_params, &raw mut wb);
    aom_wb_write_bit(&raw mut wb, (*seq_params).film_grain_params_present as i32);
    add_trailing_bits(&raw mut wb);
    size = aom_wb_bytes_written(&raw mut wb);
    return size;
}
unsafe extern "C-unwind" fn write_frame_header_obu(
    cpi: *mut AV1_COMP,
    xd: *mut MACROBLOCKD,
    saved_wb: *mut aom_write_bit_buffer,
    dst: *mut u8,
    append_trailing_bits: i32,
) -> u32 {
    let mut wb: aom_write_bit_buffer = {
        let init = aom_write_bit_buffer {
            bit_buffer: dst,
            bit_offset: 0 as u32,
        };
        init
    };
    write_uncompressed_header_obu(cpi, xd, saved_wb, &raw mut wb);
    if append_trailing_bits != 0 {
        add_trailing_bits(&raw mut wb);
    }
    return aom_wb_bytes_written(&raw mut wb);
}
unsafe extern "C-unwind" fn write_tile_group_header(
    dst: *mut u8,
    start_tile: i32,
    end_tile: i32,
    tiles_log2: i32,
    tile_start_and_end_present_flag: i32,
) -> u32 {
    let mut wb: aom_write_bit_buffer = {
        let init = aom_write_bit_buffer {
            bit_buffer: dst,
            bit_offset: 0 as u32,
        };
        init
    };
    let mut size: u32 = 0 as u32;
    if tiles_log2 == 0 {
        return size;
    }
    aom_wb_write_bit(&raw mut wb, tile_start_and_end_present_flag);
    if tile_start_and_end_present_flag != 0 {
        aom_wb_write_literal(&raw mut wb, start_tile, tiles_log2);
        aom_wb_write_literal(&raw mut wb, end_tile, tiles_log2);
    }
    size = aom_wb_bytes_written(&raw mut wb);
    return size;
}
unsafe extern "C-unwind" fn init_large_scale_tile_obu_header(
    cpi: *mut AV1_COMP,
    data: *mut *mut u8,
    saved_wb: *mut aom_write_bit_buffer,
    obu_extension_header: u8,
    lst_obu: *mut LargeTileFrameOBU,
) -> u32 {
    let level_params: *mut AV1LevelParams = &raw mut (*(*cpi).ppi).level_params;
    let current_frame: *mut CurrentFrame = &raw mut (*cpi).common.current_frame;
    let obu_type: OBU_TYPE = OBU_FRAME;
    (*lst_obu).tg_hdr_size = av1_write_obu_header(
        level_params,
        &raw mut (*cpi).frame_header_count,
        obu_type,
        (*(*cpi).common.seq_params).has_nonzero_operating_point_idc,
        1 != 0,
        obu_extension_header as i32,
        *data,
    );
    *data = (*data).offset((*lst_obu).tg_hdr_size as isize);
    let frame_header_size: u32 =
        write_frame_header_obu(cpi, &raw mut (*cpi).td.mb.e_mbd, saved_wb, *data, 0) as u32;
    *data = (*data).offset(frame_header_size as isize);
    (*lst_obu).frame_header_size = frame_header_size;
    if (*cpi).oxcf.tile_cfg.enable_ext_tile_debug {
        let mut fn_0: [core::ffi::c_char; 20] = ::core::mem::transmute::<
            [u8; 20],
            [core::ffi::c_char; 20],
        >(*b"./fh\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0");
        fn_0[4] = ((*current_frame).frame_number)
            .wrapping_div(100 as u32)
            .wrapping_add('0' as i32 as u32) as core::ffi::c_char;
        fn_0[5] = ((*current_frame).frame_number)
            .wrapping_rem(100 as u32)
            .wrapping_div(10 as u32)
            .wrapping_add('0' as i32 as u32) as core::ffi::c_char;
        fn_0[6] = ((*current_frame).frame_number)
            .wrapping_rem(10 as u32)
            .wrapping_add('0' as i32 as u32) as core::ffi::c_char;
        fn_0[7] = '\0' as i32 as core::ffi::c_char;
        av1_print_uncompressed_frame_header(
            (*data).offset(-(frame_header_size as isize)),
            frame_header_size as i32,
            fn_0.as_mut_ptr(),
        );
    }
    return frame_header_size;
}
unsafe extern "C-unwind" fn write_large_scale_tile_obu_size(
    tiles: *const CommonTileParams,
    dst: *mut u8,
    dst_size: usize,
    data: *mut u8,
    saved_wb: *mut aom_write_bit_buffer,
    lst_obu: *mut LargeTileFrameOBU,
    have_tiles: i32,
    total_size: *mut u32,
    max_tile_size: i32,
    max_tile_col_size: i32,
) {
    let mut tile_size_bytes: i32 = 0;
    let mut tile_col_size_bytes: i32 = 0;
    if have_tiles != 0 {
        *total_size = remux_tiles(
            tiles,
            data,
            (*total_size).wrapping_sub((*lst_obu).frame_header_size),
            max_tile_size as u32,
            max_tile_col_size as u32,
            &raw mut tile_size_bytes,
            &raw mut tile_col_size_bytes,
        ) as u32;
        *total_size = (*total_size).wrapping_add((*lst_obu).frame_header_size);
    }
    *total_size = (*total_size).wrapping_add((*lst_obu).tg_hdr_size);
    let obu_payload_size: u32 = (*total_size).wrapping_sub((*lst_obu).tg_hdr_size);
    let length_field_size: usize = obu_memmove_unsafe(
        (*lst_obu).tg_hdr_size as usize,
        obu_payload_size as usize,
        dst,
    ) as usize;
    if av1_write_uleb_obu_size_unsafe(
        obu_payload_size as usize,
        dst.offset((*lst_obu).tg_hdr_size as isize),
    ) != AOM_CODEC_OK as i32
    {
        if cfg!(debug_assertions) as i32 != 0 && 0 == 0 {
            crate::platform::ferrisma_assert_fail(
                b"0\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8 as *const core::ffi::c_char,
                3674 as u32,
                (::core::mem::transmute::<[u8; 32], [core::ffi::c_char; 32]>(
                    *b"write_large_scale_tile_obu_size\0",
                ))
                .as_ptr(),
            );
        } else {
        };
    }
    *total_size = (*total_size).wrapping_add(length_field_size as u32);
    (*saved_wb).bit_buffer = ((*saved_wb).bit_buffer).offset(length_field_size as isize);
    if have_tiles != 0 {
        if cfg!(debug_assertions) as i32 != 0
            && !(tile_col_size_bytes >= 1 && tile_col_size_bytes <= 4)
        {
            crate::platform::ferrisma_assert_fail(
                b"tile_col_size_bytes >= 1 && tile_col_size_bytes <= 4\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8 as *const core::ffi::c_char,
                3681 as u32,
                (::core::mem::transmute::<[u8; 32], [core::ffi::c_char; 32]>(
                    *b"write_large_scale_tile_obu_size\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        aom_wb_overwrite_literal(saved_wb, tile_col_size_bytes - 1, 2);
        if cfg!(debug_assertions) as i32 != 0 && !(tile_size_bytes >= 1 && tile_size_bytes <= 4) {
            crate::platform::ferrisma_assert_fail(
                b"tile_size_bytes >= 1 && tile_size_bytes <= 4\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8 as *const core::ffi::c_char,
                3684 as u32,
                (::core::mem::transmute::<[u8; 32], [core::ffi::c_char; 32]>(
                    *b"write_large_scale_tile_obu_size\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        aom_wb_overwrite_literal(saved_wb, tile_size_bytes - 1, 2);
    }
}
unsafe extern "C-unwind" fn write_large_scale_tile_obu(
    cpi: *mut AV1_COMP,
    dst: *mut u8,
    dst_size: usize,
    lst_obu: *mut LargeTileFrameOBU,
    largest_tile_id: *mut i32,
    total_size: *mut u32,
    have_tiles: i32,
    max_tile_size: *mut u32,
    max_tile_col_size: *mut u32,
) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let tiles: *const CommonTileParams = &raw mut (*cm).tiles;
    let mut tile_buffers: [[TileBufferEnc; 64]; 64] = [[TileBufferEnc {
        data: 0 as *mut u8,
        size: 0,
    }; 64]; 64];
    let tile_cols: i32 = (*tiles).cols;
    let tile_rows: i32 = (*tiles).rows;
    let mut tile_size: u32 = 0 as u32;
    av1_reset_pack_bs_thread_data(&raw mut (*cpi).td);
    let mut tile_col: i32 = 0;
    while tile_col < tile_cols {
        let mut tile_info: TileInfo = TileInfo {
            mi_row_start: 0,
            mi_row_end: 0,
            mi_col_start: 0,
            mi_col_end: 0,
            tile_row: 0,
            tile_col: 0,
        };
        let is_last_col: i32 = (tile_col == tile_cols - 1) as i32;
        let col_offset: u32 = *total_size;
        av1_tile_set_col(&raw mut tile_info, cm, tile_col);
        if is_last_col == 0 {
            *total_size = (*total_size).wrapping_add(4 as u32);
        }
        let mut tile_row: i32 = 0;
        while tile_row < tile_rows {
            let buf: *mut TileBufferEnc =
                &raw mut *(*tile_buffers.as_mut_ptr().offset(tile_row as isize))
                    .as_mut_ptr()
                    .offset(tile_col as isize) as *mut TileBufferEnc;
            let data_offset: u32 = (if have_tiles != 0 { 4 } else { 0 }) as u32;
            let tile_idx: i32 = tile_row * tile_cols + tile_col;
            let this_tile: *mut TileDataEnc =
                &raw mut *((*cpi).tile_data).offset(tile_idx as isize) as *mut TileDataEnc;
            av1_tile_set_row(&raw mut tile_info, cm, tile_row);
            let mut mode_bc: aom_writer = aom_writer {
                pos: 0,
                buffer: 0 as *mut u8,
                size: 0,
                ec: od_ec_enc {
                    buf: 0 as *mut u8,
                    storage: 0,
                    offs: 0,
                    low: 0,
                    rng: 0,
                    cnt: 0,
                    error: 0,
                },
                allow_update_cdf: 0,
            };
            if *total_size as usize > dst_size
                || (*lst_obu).tg_hdr_size as usize > dst_size.wrapping_sub(*total_size as usize)
                || data_offset as usize
                    >= dst_size
                        .wrapping_sub(*total_size as usize)
                        .wrapping_sub((*lst_obu).tg_hdr_size as usize)
            {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_ERROR,
                    b"Error writing modes\0" as *const u8 as *const core::ffi::c_char,
                );
            }
            (*buf).data = dst
                .offset(*total_size as isize)
                .offset((*lst_obu).tg_hdr_size as isize);
            if *total_size > (u32::MAX as u32).wrapping_sub(data_offset) {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_ERROR,
                    b"Error writing modes\0" as *const u8 as *const core::ffi::c_char,
                );
            }
            *total_size = (*total_size).wrapping_add(data_offset);
            (*cpi).td.mb.e_mbd.tile_ctx = &raw mut (*this_tile).tctx;
            mode_bc.allow_update_cdf = ((*tiles).large_scale == 0) as i32 as u8;
            mode_bc.allow_update_cdf = (mode_bc.allow_update_cdf as i32 != 0
                && !(*cm).features.disable_cdf_update) as i32
                as u8;
            aom_start_encode(
                &raw mut mode_bc,
                ((*buf).data).offset(data_offset as isize),
                dst_size
                    .wrapping_sub(*total_size as usize)
                    .wrapping_sub((*lst_obu).tg_hdr_size as usize)
                    .wrapping_sub(data_offset as usize),
            );
            write_modes(
                cpi,
                &raw mut (*cpi).td,
                &raw mut tile_info,
                &raw mut mode_bc,
                tile_row,
                tile_col,
            );
            if aom_stop_encode(&raw mut mode_bc) < 0 {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_ERROR,
                    b"Error writing modes\0" as *const u8 as *const core::ffi::c_char,
                );
            }
            tile_size = mode_bc.pos;
            (*buf).size = tile_size as usize;
            if tile_size > *max_tile_size {
                *max_tile_size = tile_size;
                *largest_tile_id = tile_cols * tile_row + tile_col;
            }
            if have_tiles != 0 {
                let mut tile_header: u32 =
                    (tile_size as u32).wrapping_sub(AV1_MIN_TILE_SIZE_BYTES as u32);
                let tile_copy_mode: i32 = if (if (*tiles).width > (*tiles).height {
                    (*tiles).width
                } else {
                    (*tiles).height
                }) << MI_SIZE_LOG2
                    <= 256
                {
                    1
                } else {
                    0
                };
                if (*cm).current_frame.frame_type as i32 != KEY_FRAME as i32 && tile_copy_mode != 0
                {
                    let identical_tile_offset: i32 = find_identical_tile(
                        tile_row,
                        tile_col,
                        tile_buffers.as_mut_ptr() as *mut [TileBufferEnc; 64],
                    ) as i32;
                    if identical_tile_offset > 0 {
                        tile_size = 0 as u32;
                        tile_header = (identical_tile_offset | 0x80) as u32;
                        tile_header <<= 24;
                    }
                }
                mem_put_le32_as_int((*buf).data as *mut core::ffi::c_void, tile_header as i32);
            }
            *total_size = (*total_size as u32).wrapping_add(tile_size) as u32 as u32;
            tile_row += 1;
        }
        if is_last_col == 0 {
            let col_size: u32 = (*total_size)
                .wrapping_sub(col_offset)
                .wrapping_sub(4 as u32);
            mem_put_le32_as_int(
                dst.offset(col_offset as isize)
                    .offset((*lst_obu).tg_hdr_size as isize)
                    as *mut core::ffi::c_void,
                col_size as i32,
            );
            *max_tile_col_size = (if *max_tile_col_size > col_size {
                *max_tile_col_size
            } else {
                col_size
            }) as u32;
        }
        tile_col += 1;
    }
    av1_accumulate_pack_bs_thread_data(cpi, &raw mut (*cpi).td);
}
#[inline]
unsafe extern "C-unwind" fn pack_large_scale_tiles_in_tg_obus(
    cpi: *mut AV1_COMP,
    dst: *mut u8,
    dst_size: usize,
    saved_wb: *mut aom_write_bit_buffer,
    obu_extension_header: u8,
    largest_tile_id: *mut i32,
) -> u32 {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let tiles: *const CommonTileParams = &raw mut (*cm).tiles;
    let mut total_size: u32 = 0 as u32;
    let mut max_tile_size: u32 = 0 as u32;
    let mut max_tile_col_size: u32 = 0 as u32;
    let have_tiles: i32 = ((*tiles).cols * (*tiles).rows > 1) as i32;
    let mut data: *mut u8 = dst;
    let mut lst_obu: LargeTileFrameOBU = LargeTileFrameOBU {
        tg_hdr_size: 0,
        frame_header_size: 0,
    };
    total_size = total_size.wrapping_add(init_large_scale_tile_obu_header(
        cpi,
        &raw mut data,
        saved_wb,
        obu_extension_header,
        &raw mut lst_obu,
    ));
    write_large_scale_tile_obu(
        cpi,
        dst,
        dst_size,
        &raw mut lst_obu,
        largest_tile_id,
        &raw mut total_size,
        have_tiles,
        &raw mut max_tile_size,
        &raw mut max_tile_col_size,
    );
    write_large_scale_tile_obu_size(
        tiles,
        dst,
        dst_size,
        data,
        saved_wb,
        &raw mut lst_obu,
        have_tiles,
        &raw mut total_size,
        max_tile_size as i32,
        max_tile_col_size as i32,
    );
    return total_size;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_write_obu_tg_tile_headers"
)]
pub unsafe extern "C-unwind" fn av1_write_obu_tg_tile_headers(
    cpi: *mut AV1_COMP,
    xd: *mut MACROBLOCKD,
    pack_bs_params: *mut PackBSParams,
    tile_idx: i32,
) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let tiles: *const CommonTileParams = &raw mut (*cm).tiles;
    let curr_tg_hdr_size: *mut i32 = &raw mut (*pack_bs_params).curr_tg_hdr_size;
    let tg_size: i32 = ((*tiles).rows * (*tiles).cols + (*cpi).num_tg - 1) / (*cpi).num_tg;
    let obu_type: OBU_TYPE = (if (*cpi).num_tg == 1 {
        OBU_FRAME as i32
    } else {
        OBU_TILE_GROUP as i32
    }) as OBU_TYPE;
    *curr_tg_hdr_size = av1_write_obu_header(
        &raw mut (*(*cpi).ppi).level_params,
        &raw mut (*cpi).frame_header_count,
        obu_type,
        (*(*cm).seq_params).has_nonzero_operating_point_idc,
        1 != 0,
        (*pack_bs_params).obu_extn_header as i32,
        (*pack_bs_params).tile_data_curr,
    ) as i32;
    (*pack_bs_params).obu_header_size = *curr_tg_hdr_size as u32;
    if (*cpi).num_tg == 1 {
        *curr_tg_hdr_size = (*curr_tg_hdr_size as u32).wrapping_add(write_frame_header_obu(
            cpi,
            xd,
            (*pack_bs_params).saved_wb,
            ((*pack_bs_params).tile_data_curr).offset(*curr_tg_hdr_size as isize),
            0,
        )) as i32 as i32;
    }
    *curr_tg_hdr_size = (*curr_tg_hdr_size as u32).wrapping_add(write_tile_group_header(
        ((*pack_bs_params).tile_data_curr).offset(*curr_tg_hdr_size as isize),
        tile_idx,
        if (tile_idx + tg_size - 1) < (*tiles).cols * (*tiles).rows - 1 {
            tile_idx + tg_size - 1
        } else {
            (*tiles).cols * (*tiles).rows - 1
        },
        (*tiles).log2_rows + (*tiles).log2_cols,
        ((*cpi).num_tg > 1) as i32,
    )) as i32 as i32;
    *(*pack_bs_params).total_size =
        (*(*pack_bs_params).total_size).wrapping_add(*curr_tg_hdr_size as u32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_pack_tile_info")]
pub unsafe extern "C-unwind" fn av1_pack_tile_info(
    cpi: *mut AV1_COMP,
    td: *mut ThreadData,
    pack_bs_params: *mut PackBSParams,
) {
    let mut mode_bc: aom_writer = aom_writer {
        pos: 0,
        buffer: 0 as *mut u8,
        size: 0,
        ec: od_ec_enc {
            buf: 0 as *mut u8,
            storage: 0,
            offs: 0,
            low: 0,
            rng: 0,
            cnt: 0,
            error: 0,
        },
        allow_update_cdf: 0,
    };
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let tile_row: i32 = (*pack_bs_params).tile_row;
    let tile_col: i32 = (*pack_bs_params).tile_col;
    let total_size: *mut u32 = (*pack_bs_params).total_size;
    let mut tile_info: TileInfo = TileInfo {
        mi_row_start: 0,
        mi_row_end: 0,
        mi_col_start: 0,
        mi_col_end: 0,
        tile_row: 0,
        tile_col: 0,
    };
    av1_tile_set_col(&raw mut tile_info, cm, tile_col);
    av1_tile_set_row(&raw mut tile_info, cm, tile_row);
    mode_bc.allow_update_cdf = 1 as u8;
    mode_bc.allow_update_cdf =
        (mode_bc.allow_update_cdf as i32 != 0 && !(*cm).features.disable_cdf_update) as i32 as u8;
    let mut tile_size: u32 = 0;
    let num_planes: i32 = av1_num_planes(cm) as i32;
    av1_reset_loop_restoration(&raw mut (*td).mb.e_mbd, num_planes);
    (*pack_bs_params).buf.data = ((*pack_bs_params).dst).offset(*total_size as isize);
    if (*pack_bs_params).is_last_tile_in_tg == 0 {
        *total_size = (*total_size).wrapping_add(4 as u32);
    }
    if (*pack_bs_params).tile_buf_size <= *total_size as usize {
        aom_internal_error(
            (*td).mb.e_mbd.error_info as *mut aom_internal_error_info,
            AOM_CODEC_ERROR,
            b"Error writing modes\0" as *const u8 as *const core::ffi::c_char,
        );
    }
    aom_start_encode(
        &raw mut mode_bc,
        ((*pack_bs_params).dst).offset(*total_size as isize),
        ((*pack_bs_params).tile_buf_size).wrapping_sub(*total_size as usize),
    );
    write_modes(
        cpi,
        td,
        &raw mut tile_info,
        &raw mut mode_bc,
        tile_row,
        tile_col,
    );
    if aom_stop_encode(&raw mut mode_bc) < 0 {
        aom_internal_error(
            (*td).mb.e_mbd.error_info as *mut aom_internal_error_info,
            AOM_CODEC_ERROR,
            b"Error writing modes\0" as *const u8 as *const core::ffi::c_char,
        );
    }
    tile_size = mode_bc.pos;
    if cfg!(debug_assertions) as i32 != 0 && !(tile_size >= 1 as u32) {
        crate::platform::ferrisma_assert_fail(
            b"tile_size >= AV1_MIN_TILE_SIZE_BYTES\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8 as *const core::ffi::c_char,
            3896 as u32,
            (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(*b"av1_pack_tile_info\0"))
                .as_ptr(),
        );
    } else {
    };
    (*pack_bs_params).buf.size = tile_size as usize;
    if (*pack_bs_params).is_last_tile_in_tg == 0 {
        mem_put_le32_as_int(
            (*pack_bs_params).buf.data as *mut core::ffi::c_void,
            tile_size.wrapping_sub(AV1_MIN_TILE_SIZE_BYTES as u32) as i32,
        );
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_write_last_tile_info"
)]
pub unsafe extern "C-unwind" fn av1_write_last_tile_info(
    cpi: *mut AV1_COMP,
    fh_info: *const FrameHeaderInfo,
    saved_wb: *mut aom_write_bit_buffer,
    curr_tg_data_size: *mut usize,
    curr_tg_start: *mut u8,
    total_size: *mut u32,
    tile_data_start: *mut *mut u8,
    largest_tile_id: *mut i32,
    is_first_tg: *mut i32,
    obu_header_size: u32,
    obu_extn_header: u8,
) {
    let obu_payload_size: usize = (*curr_tg_data_size).wrapping_sub(obu_header_size as usize);
    let length_field_size: usize =
        obu_memmove_unsafe(obu_header_size as usize, obu_payload_size, curr_tg_start) as usize;
    if av1_write_uleb_obu_size_unsafe(
        obu_payload_size,
        curr_tg_start.offset(obu_header_size as isize),
    ) != AOM_CODEC_OK as i32
    {
        aom_internal_error(
            (*cpi).common.error,
            AOM_CODEC_ERROR,
            b"av1_write_last_tile_info: output buffer full\0" as *const u8
                as *const core::ffi::c_char,
        );
    }
    *curr_tg_data_size = (*curr_tg_data_size).wrapping_add(length_field_size);
    *total_size = (*total_size).wrapping_add(length_field_size as u32);
    *tile_data_start = (*tile_data_start).offset(length_field_size as isize);
    if (*cpi).num_tg == 1 {
        (*saved_wb).bit_buffer = ((*saved_wb).bit_buffer).offset(length_field_size as isize);
    }
    if *is_first_tg == 0 && (*cpi).common.features.error_resilient_mode as i32 != 0 {
        memmove(
            curr_tg_start.offset((*fh_info).total_length as isize) as *mut core::ffi::c_void,
            curr_tg_start as *const core::ffi::c_void,
            *curr_tg_data_size,
        );
        memcpy(
            curr_tg_start as *mut core::ffi::c_void,
            (*fh_info).frame_header as *const core::ffi::c_void,
            (*fh_info).total_length,
        );
        *largest_tile_id = 0;
        av1_write_obu_header(
            &raw mut (*(*cpi).ppi).level_params,
            &raw mut (*cpi).frame_header_count,
            OBU_REDUNDANT_FRAME_HEADER,
            (*(*cpi).common.seq_params).has_nonzero_operating_point_idc,
            1 != 0,
            obu_extn_header as i32,
            &raw mut *curr_tg_start.offset((*fh_info).obu_header_byte_offset as isize),
        );
        *curr_tg_data_size = (*curr_tg_data_size).wrapping_add((*fh_info).total_length);
        *total_size = (*total_size).wrapping_add((*fh_info).total_length as u32);
    }
    *is_first_tg = 0;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_reset_pack_bs_thread_data"
)]
pub unsafe extern "C-unwind" fn av1_reset_pack_bs_thread_data(td: *mut ThreadData) {
    (*td).coefficient_size = 0;
    (*td).max_mv_magnitude = 0;
    memset(
        &raw mut (*td).interp_filter_selected as *mut [i32; 4] as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<[i32; 4]>() as usize,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_accumulate_pack_bs_thread_data"
)]
pub unsafe extern "C-unwind" fn av1_accumulate_pack_bs_thread_data(
    cpi: *mut AV1_COMP,
    td: *const ThreadData,
) {
    let mut do_max_mv_magnitude_update: i32 = 1;
    (*cpi).rc.coefficient_size += (*td).coefficient_size;
    if !(*cpi).do_frame_data_update {
        do_max_mv_magnitude_update = 0;
    }
    if (*cpi).sf.mv_sf.auto_mv_step_size != 0 && do_max_mv_magnitude_update != 0 {
        (*cpi).mv_search_params.max_mv_magnitude =
            if (*cpi).mv_search_params.max_mv_magnitude > (*td).max_mv_magnitude {
                (*cpi).mv_search_params.max_mv_magnitude
            } else {
                (*td).max_mv_magnitude
            };
    }
    let mut filter: InterpFilter = EIGHTTAP_REGULAR;
    while (filter as i32) < SWITCHABLE as i32 {
        (*(*cpi).common.cur_frame).interp_filter_selected[filter as usize] +=
            (*td).interp_filter_selected[filter as usize];
        filter += 1;
    }
}
unsafe extern "C-unwind" fn write_tile_obu(
    cpi: *mut AV1_COMP,
    dst: *mut u8,
    dst_size: usize,
    total_size: *mut u32,
    saved_wb: *mut aom_write_bit_buffer,
    obu_extn_header: u8,
    fh_info: *const FrameHeaderInfo,
    largest_tile_id: *mut i32,
    max_tile_size: *mut u32,
    obu_header_size: *mut u32,
    tile_data_start: *mut *mut u8,
) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let xd: *mut MACROBLOCKD = &raw mut (*cpi).td.mb.e_mbd;
    let tiles: *const CommonTileParams = &raw mut (*cm).tiles;
    let tile_cols: i32 = (*tiles).cols;
    let tile_rows: i32 = (*tiles).rows;
    let num_tg_hdrs: i32 = (*cpi).num_tg;
    let tg_size: i32 = (tile_rows * tile_cols + num_tg_hdrs - 1) / num_tg_hdrs;
    let mut tile_count: i32 = 0;
    let mut curr_tg_data_size: usize = 0 as usize;
    let mut tile_data_curr: *mut u8 = dst;
    let mut new_tg: i32 = 1;
    let mut is_first_tg: i32 = 1;
    av1_reset_pack_bs_thread_data(&raw mut (*cpi).td);
    let mut tile_row: i32 = 0;
    while tile_row < tile_rows {
        let mut tile_col: i32 = 0;
        while tile_col < tile_cols {
            let tile_idx: i32 = tile_row * tile_cols + tile_col;
            let this_tile: *mut TileDataEnc =
                &raw mut *((*cpi).tile_data).offset(tile_idx as isize) as *mut TileDataEnc;
            let mut is_last_tile_in_tg: i32 = 0;
            if new_tg != 0 {
                tile_data_curr = dst.offset(*total_size as isize);
                tile_count = 0;
            }
            tile_count += 1;
            if tile_count == tg_size || tile_idx == tile_cols * tile_rows - 1 {
                is_last_tile_in_tg = 1;
            }
            (*xd).tile_ctx = &raw mut (*this_tile).tctx;
            let mut pack_bs_params: PackBSParams = PackBSParams {
                saved_wb: 0 as *mut aom_write_bit_buffer,
                buf: TileBufferEnc {
                    data: 0 as *mut u8,
                    size: 0,
                },
                total_size: 0 as *mut u32,
                dst: 0 as *mut u8,
                tile_data_curr: 0 as *mut u8,
                tile_buf_size: 0,
                obu_extn_header: 0,
                obu_header_size: 0,
                curr_tg_hdr_size: 0,
                tile_size_mi: 0,
                tile_row: 0,
                tile_col: 0,
                is_last_tile_in_tg: 0,
                new_tg: 0,
            };
            pack_bs_params.dst = dst;
            pack_bs_params.tile_buf_size = dst_size;
            pack_bs_params.curr_tg_hdr_size = 0;
            pack_bs_params.is_last_tile_in_tg = is_last_tile_in_tg;
            pack_bs_params.new_tg = new_tg;
            pack_bs_params.obu_extn_header = obu_extn_header;
            pack_bs_params.obu_header_size = 0 as u32;
            pack_bs_params.saved_wb = saved_wb;
            pack_bs_params.tile_col = tile_col;
            pack_bs_params.tile_row = tile_row;
            pack_bs_params.tile_data_curr = tile_data_curr;
            pack_bs_params.total_size = total_size;
            if new_tg != 0 {
                av1_write_obu_tg_tile_headers(cpi, xd, &raw mut pack_bs_params, tile_idx);
            }
            av1_pack_tile_info(cpi, &raw mut (*cpi).td, &raw mut pack_bs_params);
            if new_tg != 0 {
                curr_tg_data_size = pack_bs_params.curr_tg_hdr_size as usize;
                *tile_data_start =
                    (*tile_data_start).offset(pack_bs_params.curr_tg_hdr_size as isize);
                *obu_header_size = pack_bs_params.obu_header_size;
                new_tg = 0;
            }
            if is_last_tile_in_tg != 0 {
                new_tg = 1;
            }
            curr_tg_data_size = curr_tg_data_size.wrapping_add(
                (pack_bs_params.buf.size)
                    .wrapping_add((if is_last_tile_in_tg != 0 { 0 } else { 4 }) as usize),
            );
            if pack_bs_params.buf.size > *max_tile_size as usize {
                *largest_tile_id = tile_idx;
                *max_tile_size = pack_bs_params.buf.size as u32;
            }
            if is_last_tile_in_tg != 0 {
                av1_write_last_tile_info(
                    cpi,
                    fh_info,
                    saved_wb,
                    &raw mut curr_tg_data_size,
                    tile_data_curr,
                    total_size,
                    tile_data_start,
                    largest_tile_id,
                    &raw mut is_first_tg,
                    *obu_header_size,
                    obu_extn_header,
                );
            }
            *total_size = (*total_size).wrapping_add(pack_bs_params.buf.size as u32);
            tile_col += 1;
        }
        tile_row += 1;
    }
    av1_accumulate_pack_bs_thread_data(cpi, &raw mut (*cpi).td);
}
unsafe extern "C-unwind" fn write_tile_obu_size(
    cpi: *mut AV1_COMP,
    dst: *mut u8,
    dst_size: usize,
    saved_wb: *mut aom_write_bit_buffer,
    largest_tile_id: i32,
    total_size: *mut u32,
    max_tile_size: u32,
    obu_header_size: u32,
    tile_data_start: *mut u8,
) {
    let tiles: *const CommonTileParams = &raw mut (*cpi).common.tiles;
    aom_wb_overwrite_literal(
        saved_wb,
        largest_tile_id,
        (*tiles).log2_cols + (*tiles).log2_rows,
    );
    if (*cpi).num_tg != 1 {
        return;
    }
    let mut tile_size_bytes: i32 = 4;
    let mut unused: i32 = 0;
    let tile_data_offset: u32 = tile_data_start.offset_from(dst) as isize as u32;
    let tile_data_size: u32 = (*total_size).wrapping_sub(tile_data_offset);
    *total_size = remux_tiles(
        tiles,
        tile_data_start,
        tile_data_size,
        max_tile_size as u32,
        0 as u32,
        &raw mut tile_size_bytes,
        &raw mut unused,
    ) as u32;
    *total_size = (*total_size).wrapping_add(tile_data_offset);
    if cfg!(debug_assertions) as i32 != 0 && !(tile_size_bytes >= 1 && tile_size_bytes <= 4) {
        crate::platform::ferrisma_assert_fail(
            b"tile_size_bytes >= 1 && tile_size_bytes <= 4\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8 as *const core::ffi::c_char,
            4098 as u32,
            (::core::mem::transmute::<[u8; 20], [core::ffi::c_char; 20]>(
                *b"write_tile_obu_size\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    aom_wb_overwrite_literal(saved_wb, tile_size_bytes - 1, 2);
    let mut payload_size: u64 = 0;
    let mut length_field_size: usize = 0;
    let mut res: i32 = aom_uleb_decode(
        dst.offset(obu_header_size as isize),
        (*total_size).wrapping_sub(obu_header_size) as usize,
        &raw mut payload_size,
        &raw mut length_field_size,
    );
    if cfg!(debug_assertions) as i32 != 0 && !(res == 0) {
        crate::platform::ferrisma_assert_fail(
            b"res == 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8 as *const core::ffi::c_char,
            4108 as u32,
            (::core::mem::transmute::<[u8; 20], [core::ffi::c_char; 20]>(
                *b"write_tile_obu_size\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let new_payload_size: u64 = ((*total_size).wrapping_sub(obu_header_size) as usize)
        .wrapping_sub(length_field_size) as u64;
    if new_payload_size != payload_size {
        let mut new_length_field_size: usize = 0;
        res = aom_uleb_encode(
            new_payload_size,
            length_field_size,
            dst.offset(obu_header_size as isize),
            &raw mut new_length_field_size,
        );
        if cfg!(debug_assertions) as i32 != 0 && !(res == 0) {
            crate::platform::ferrisma_assert_fail(
                b"res == 0\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8 as *const core::ffi::c_char,
                4117 as u32,
                (::core::mem::transmute::<[u8; 20], [core::ffi::c_char; 20]>(
                    *b"write_tile_obu_size\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        if new_length_field_size < length_field_size {
            let src_offset: usize = (obu_header_size as usize).wrapping_add(length_field_size);
            let dst_offset: usize = (obu_header_size as usize).wrapping_add(new_length_field_size);
            memmove(
                dst.offset(dst_offset as isize) as *mut core::ffi::c_void,
                dst.offset(src_offset as isize) as *const core::ffi::c_void,
                payload_size as usize,
            );
            *total_size = (*total_size)
                .wrapping_sub(length_field_size.wrapping_sub(new_length_field_size) as i32 as u32);
        }
    }
}
unsafe extern "C-unwind" fn calc_pack_bs_mt_workers(
    tile_data: *const TileDataEnc,
    num_tiles: i32,
    avail_workers: i32,
    pack_bs_mt_enabled: bool,
) -> i32 {
    if !pack_bs_mt_enabled {
        return 1;
    }
    let mut frame_abs_sum_level: u64 = 0 as u64;
    let mut idx: i32 = 0;
    while idx < num_tiles {
        frame_abs_sum_level =
            frame_abs_sum_level.wrapping_add((*tile_data.offset(idx as isize)).abs_sum_level);
        idx += 1;
    }
    let mut ideal_num_workers: i32 = 1;
    let job_disp_time_const: f32 = num_tiles as f32 * JOB_DISP_TIME_OH_CONST as f32;
    let mut max_sum: f32 = 0.0f32;
    let mut num_workers: i32 = avail_workers;
    while num_workers > 1 {
        let fas_per_worker_const: f32 =
            (num_workers - 1) as f32 / num_workers as f32 * frame_abs_sum_level as f32;
        let setup_time_const: f32 = num_workers as f32 * SETUP_TIME_OH_CONST as f32;
        let this_sum: f32 =
            fas_per_worker_const - setup_time_const - job_disp_time_const / num_workers as f32;
        if this_sum > max_sum {
            max_sum = this_sum;
            ideal_num_workers = num_workers;
        }
        num_workers -= 1;
    }
    return ideal_num_workers;
}
#[inline]
unsafe extern "C-unwind" fn pack_tiles_in_tg_obus(
    cpi: *mut AV1_COMP,
    dst: *mut u8,
    dst_size: usize,
    saved_wb: *mut aom_write_bit_buffer,
    obu_extension_header: u8,
    fh_info: *const FrameHeaderInfo,
    largest_tile_id: *mut i32,
) -> u32 {
    let tiles: *const CommonTileParams = &raw mut (*cpi).common.tiles;
    let mut total_size: u32 = 0 as u32;
    let mut max_tile_size: u32 = 0 as u32;
    let mut obu_header_size: u32 = 0 as u32;
    let mut tile_data_start: *mut u8 = dst;
    let tile_cols: i32 = (*tiles).cols;
    let tile_rows: i32 = (*tiles).rows;
    let num_tiles: i32 = tile_rows * tile_cols;
    let num_workers: i32 = calc_pack_bs_mt_workers(
        (*cpi).tile_data,
        num_tiles,
        (*cpi).mt_info.num_mod_workers[MOD_PACK_BS as i32 as usize],
        (*cpi).mt_info.pack_bs_mt_enabled,
    ) as i32;
    if num_workers > 1 {
        av1_write_tile_obu_mt(
            cpi,
            dst,
            dst_size,
            &raw mut total_size,
            saved_wb,
            obu_extension_header,
            fh_info,
            largest_tile_id,
            &raw mut max_tile_size,
            &raw mut obu_header_size,
            &raw mut tile_data_start,
            num_workers,
        );
    } else {
        write_tile_obu(
            cpi,
            dst,
            dst_size,
            &raw mut total_size,
            saved_wb,
            obu_extension_header,
            fh_info,
            largest_tile_id,
            &raw mut max_tile_size,
            &raw mut obu_header_size,
            &raw mut tile_data_start,
        );
    }
    if num_tiles > 1 {
        write_tile_obu_size(
            cpi,
            dst,
            dst_size,
            saved_wb,
            *largest_tile_id,
            &raw mut total_size,
            max_tile_size,
            obu_header_size,
            tile_data_start,
        );
    }
    return total_size;
}
unsafe extern "C-unwind" fn write_tiles_in_tg_obus(
    cpi: *mut AV1_COMP,
    dst: *mut u8,
    dst_size: usize,
    saved_wb: *mut aom_write_bit_buffer,
    obu_extension_header: u8,
    fh_info: *const FrameHeaderInfo,
    largest_tile_id: *mut i32,
) -> u32 {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let tiles: *const CommonTileParams = &raw mut (*cm).tiles;
    *largest_tile_id = 0;
    if (*cm).seg.enabled as i32 != 0 && (*cm).seg.update_map as i32 != 0 {
        if (*cm).features.primary_ref_frame == PRIMARY_REF_NONE {
            (*cm).seg.temporal_update = 0 as u8;
        } else {
            (*cm).seg.temporal_update = 1 as u8;
            if (*cpi).td.rd_counts.seg_tmp_pred_cost[0] < (*cpi).td.rd_counts.seg_tmp_pred_cost[1] {
                (*cm).seg.temporal_update = 0 as u8;
            }
        }
    }
    if (*tiles).large_scale != 0 {
        return pack_large_scale_tiles_in_tg_obus(
            cpi,
            dst,
            dst_size,
            saved_wb,
            obu_extension_header,
            largest_tile_id,
        );
    }
    return pack_tiles_in_tg_obus(
        cpi,
        dst,
        dst_size,
        saved_wb,
        obu_extension_header,
        fh_info,
        largest_tile_id,
    );
}
unsafe extern "C-unwind" fn av1_write_metadata_obu(
    metadata: *const aom_metadata_t,
    dst: *mut u8,
    dst_size: usize,
) -> usize {
    let mut coded_metadata_size: usize = 0 as usize;
    let metadata_type: u64 = (*metadata).type_0 as u64;
    if aom_uleb_encode(metadata_type, dst_size, dst, &raw mut coded_metadata_size) != 0 {
        return 0 as usize;
    }
    if coded_metadata_size
        .wrapping_add((*metadata).sz)
        .wrapping_add(1 as usize)
        > dst_size
    {
        return 0 as usize;
    }
    memcpy(
        dst.offset(coded_metadata_size as isize) as *mut core::ffi::c_void,
        (*metadata).payload as *const core::ffi::c_void,
        (*metadata).sz,
    );
    *dst.offset(coded_metadata_size.wrapping_add((*metadata).sz) as isize) = 0x80 as u8;
    return coded_metadata_size
        .wrapping_add((*metadata).sz)
        .wrapping_add(1 as usize);
}
unsafe extern "C-unwind" fn av1_write_metadata_array(
    cpi: *mut AV1_COMP,
    mut dst: *mut u8,
    mut dst_size: usize,
) -> usize {
    if ((*cpi).source).is_null() {
        return 0 as usize;
    }
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let arr: *mut aom_metadata_array_t = (*(*cpi).source).metadata;
    if arr.is_null() {
        return 0 as usize;
    }
    let mut obu_header_size: usize = 0 as usize;
    let mut obu_payload_size: usize = 0 as usize;
    let mut total_bytes_written: usize = 0 as usize;
    let mut length_field_size: usize = 0 as usize;
    let mut i: usize = 0 as usize;
    while i < (*arr).sz {
        let current_metadata: *mut aom_metadata_t = *((*arr).metadata_array).offset(i as isize);
        if !current_metadata.is_null() && !((*current_metadata).payload).is_null() {
            let metadata_insert_location: i32 = ((*current_metadata).insert_flag as u32
                & AOM_MIF_INSERT_LOCATION_MASK as u32)
                as i32;
            if (*cm).current_frame.frame_type as i32 == KEY_FRAME as i32
                && metadata_insert_location == AOM_MIF_KEY_FRAME as i32
                || (*cm).current_frame.frame_type as i32 != KEY_FRAME as i32
                    && metadata_insert_location == AOM_MIF_NON_KEY_FRAME as i32
                || metadata_insert_location == AOM_MIF_ANY_FRAME as i32
            {
                if dst_size < 2 as usize {
                    aom_internal_error(
                        (*cm).error,
                        AOM_CODEC_ERROR,
                        b"av1_write_metadata_array: output buffer full\0" as *const u8
                            as *const core::ffi::c_char,
                    );
                }
                let is_layer_specific_obu: bool = (*current_metadata).insert_flag as u32
                    & AOM_MIF_LAYER_SPECIFIC as u32
                    != 0 as u32;
                obu_header_size = av1_write_obu_header(
                    &raw mut (*(*cpi).ppi).level_params,
                    &raw mut (*cpi).frame_header_count,
                    OBU_METADATA,
                    (*(*cm).seq_params).has_nonzero_operating_point_idc,
                    is_layer_specific_obu,
                    0,
                    dst,
                ) as usize;
                if cfg!(debug_assertions) as i32 != 0 && !(obu_header_size <= 2 as usize) {
                    crate::platform::ferrisma_assert_fail(
                        b"obu_header_size <= 2\0" as *const u8 as *const core::ffi::c_char,
                        b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8
                            as *const core::ffi::c_char,
                        4275 as u32,
                        (::core::mem::transmute::<[u8; 25], [core::ffi::c_char; 25]>(
                            *b"av1_write_metadata_array\0",
                        ))
                        .as_ptr(),
                    );
                } else {
                };
                obu_payload_size = av1_write_metadata_obu(
                    current_metadata,
                    dst.offset(obu_header_size as isize),
                    dst_size.wrapping_sub(obu_header_size),
                );
                if obu_payload_size == 0 as usize {
                    aom_internal_error(
                        (*cm).error,
                        AOM_CODEC_ERROR,
                        b"av1_write_metadata_array: output buffer full\0" as *const u8
                            as *const core::ffi::c_char,
                    );
                }
                length_field_size = obu_memmove(obu_header_size, obu_payload_size, dst, dst_size);
                if length_field_size == 0 as usize {
                    aom_internal_error(
                        (*cm).error,
                        AOM_CODEC_ERROR,
                        b"av1_write_metadata_array: output buffer full\0" as *const u8
                            as *const core::ffi::c_char,
                    );
                }
                if av1_write_uleb_obu_size(
                    obu_payload_size,
                    dst.offset(obu_header_size as isize),
                    length_field_size,
                ) == AOM_CODEC_OK as i32
                {
                    let obu_size: usize = obu_header_size
                        .wrapping_add(length_field_size)
                        .wrapping_add(obu_payload_size);
                    dst = dst.offset(obu_size as isize);
                    dst_size = dst_size.wrapping_sub(obu_size);
                    total_bytes_written = total_bytes_written.wrapping_add(obu_size);
                } else {
                    aom_internal_error(
                        (*cpi).common.error,
                        AOM_CODEC_ERROR,
                        b"av1_write_metadata_array: output buffer full\0" as *const u8
                            as *const core::ffi::c_char,
                    );
                }
            }
        }
        i = i.wrapping_add(1);
    }
    return total_bytes_written;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_pack_bitstream")]
pub unsafe extern "C-unwind" fn av1_pack_bitstream(
    cpi: *mut AV1_COMP,
    dst: *mut u8,
    dst_size: usize,
    size: *mut usize,
    largest_tile_id: *mut i32,
) -> i32 {
    let mut data: *mut u8 = dst;
    let mut data_size: usize = dst_size;
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let level_params: *mut AV1LevelParams = &raw mut (*(*cpi).ppi).level_params;
    let mut obu_header_size: u32 = 0 as u32;
    let mut obu_payload_size: u32 = 0 as u32;
    let mut fh_info: FrameHeaderInfo = {
        let init = FrameHeaderInfo {
            frame_header: 0 as *mut u8,
            obu_header_byte_offset: 0 as usize,
            total_length: 0 as usize,
        };
        init
    };
    let obu_extension_header: u8 =
        ((*cm).temporal_layer_id << 5 | (*cm).spatial_layer_id << 3 | 0) as u8;
    if (*cm).delta_q_info.delta_q_present_flag != 0 && (*cpi).deltaq_used == 0 {
        (*cm).delta_q_info.delta_q_present_flag = 0;
    }
    (*cpi).frame_header_count = 0;
    if (*cm).current_frame.frame_type as i32 == INTRA_ONLY_FRAME as i32
        || (*cm).current_frame.frame_type as i32 == KEY_FRAME as i32
    {
        if data_size < 2 as usize {
            return AOM_CODEC_ERROR as i32;
        }
        obu_header_size = av1_write_obu_header(
            level_params,
            &raw mut (*cpi).frame_header_count,
            OBU_SEQUENCE_HEADER,
            (*(*cm).seq_params).has_nonzero_operating_point_idc,
            0 != 0,
            0,
            data,
        );
        if cfg!(debug_assertions) as i32 != 0 && !(obu_header_size <= 2 as u32) {
            crate::platform::ferrisma_assert_fail(
                b"obu_header_size <= 2\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/bitstream.c\0" as *const u8 as *const core::ffi::c_char,
                4343 as u32,
                (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(
                    *b"av1_pack_bitstream\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        obu_payload_size = av1_write_sequence_header_obu(
            (*cm).seq_params,
            data.offset(obu_header_size as isize),
            data_size.wrapping_sub(obu_header_size as usize),
        );
        let length_field_size: usize = obu_memmove(
            obu_header_size as usize,
            obu_payload_size as usize,
            data,
            data_size,
        ) as usize;
        if length_field_size == 0 as usize {
            return AOM_CODEC_ERROR as i32;
        }
        if av1_write_uleb_obu_size(
            obu_payload_size as usize,
            data.offset(obu_header_size as isize),
            length_field_size,
        ) != AOM_CODEC_OK as i32
        {
            return AOM_CODEC_ERROR as i32;
        }
        let bytes_written: usize = (obu_header_size as usize)
            .wrapping_add(length_field_size)
            .wrapping_add(obu_payload_size as usize);
        data = data.offset(bytes_written as isize);
        data_size = data_size.wrapping_sub(bytes_written);
    }
    if (*cm).show_frame != 0 {
        let bytes_written_0: usize = av1_write_metadata_array(cpi, data, data_size) as usize;
        data = data.offset(bytes_written_0 as isize);
        data_size = data_size.wrapping_sub(bytes_written_0);
    }
    let write_frame_header: i32 = ((*cpi).num_tg > 1 || encode_show_existing_frame(cm) != 0) as i32;
    let mut saved_wb: aom_write_bit_buffer = {
        let init = aom_write_bit_buffer {
            bit_buffer: 0 as *mut u8,
            bit_offset: 0 as u32,
        };
        init
    };
    let mut length_field: usize = 0 as usize;
    if write_frame_header != 0 {
        fh_info.frame_header = data;
        if data_size < 2 as usize {
            return AOM_CODEC_ERROR as i32;
        }
        obu_header_size = av1_write_obu_header(
            level_params,
            &raw mut (*cpi).frame_header_count,
            OBU_FRAME_HEADER,
            (*(*cm).seq_params).has_nonzero_operating_point_idc,
            1 != 0,
            obu_extension_header as i32,
            data,
        );
        obu_payload_size = write_frame_header_obu(
            cpi,
            &raw mut (*cpi).td.mb.e_mbd,
            &raw mut saved_wb,
            data.offset(obu_header_size as isize),
            1,
        );
        length_field = obu_memmove(
            obu_header_size as usize,
            obu_payload_size as usize,
            data,
            data_size,
        );
        if length_field == 0 as usize {
            return AOM_CODEC_ERROR as i32;
        }
        if av1_write_uleb_obu_size(
            obu_payload_size as usize,
            data.offset(obu_header_size as isize),
            length_field,
        ) != AOM_CODEC_OK as i32
        {
            return AOM_CODEC_ERROR as i32;
        }
        fh_info.obu_header_byte_offset = 0 as usize;
        fh_info.total_length = (obu_header_size as usize)
            .wrapping_add(length_field)
            .wrapping_add(obu_payload_size as usize);
        if fh_info.total_length > u32::MAX as usize {
            return AOM_CODEC_ERROR as i32;
        }
        data = data.offset(fh_info.total_length as isize);
        data_size = data_size.wrapping_sub(fh_info.total_length);
    }
    if encode_show_existing_frame(cm) == 0 {
        if !(saved_wb.bit_buffer).is_null() {
            saved_wb.bit_buffer = (saved_wb.bit_buffer).offset(length_field as isize);
        }
        let bytes_written_1: usize = write_tiles_in_tg_obus(
            cpi,
            data,
            data_size,
            &raw mut saved_wb,
            obu_extension_header,
            &raw mut fh_info,
            largest_tile_id,
        ) as usize;
        data = data.offset(bytes_written_1 as isize);
        data_size = data_size.wrapping_sub(bytes_written_1);
    }
    *size = data.offset_from(dst) as isize as usize;
    return AOM_CODEC_OK as i32;
}
