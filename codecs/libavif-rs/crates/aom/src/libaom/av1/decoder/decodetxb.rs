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

// Ported from upstream/aom/av1/decoder/decodetxb.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::aom::aom_codec::aom_internal_error;
use crate::aom_dsp::aom_dsp_common::clamp;
use crate::aom_dsp::bitreader::{aom_read_bit_, aom_read_symbol_};
use crate::av1::common::blockd::{
    av1_get_tx_type, av1_set_entropy_contexts, get_plane_block_size, get_plane_type, is_inter_block,
};
use crate::av1::common::common_data::{tx_size_high_unit, tx_size_wide_unit, txsize_log2_minus4};
use crate::av1::common::entropy::get_txsize_entropy_ctx;
use crate::av1::common::idct::av1_get_tx_scale;
use crate::av1::common::quant_common::av1_get_iqmatrix;
#[cfg(feature = "port-test-bridges")]
use crate::av1::common::scan::get_default_scan;
use crate::av1::common::scan::get_scan;
use crate::av1::common::txb_common::{
    av1_eob_group_start, av1_eob_offset_bits, av1_nz_map_ctx_offset, get_br_ctx, get_br_ctx_eob,
    get_lower_levels_ctx, get_lower_levels_ctx_eob, get_padded_idx, get_txb_bhl, get_txb_ctx,
    get_txb_high, get_txb_wide, set_dc_sign, set_levels, tx_type_to_class,
};
use crate::av1::decoder::decodemv::av1_read_tx_type;
use crate::av1::decoder::types::*;
use crate::av1::encoder::txb_rdopt_utils::get_dqv;
use crate::types::*;
use libc::memset;

pub type br_cdf_arr = *mut [aom_cdf_prob; 5];
pub type base_cdf_arr = *mut [aom_cdf_prob; 5];
#[inline]
unsafe extern "C-unwind" fn get_br_ctx_2d(levels: *const u8, c: i32, bhl: i32) -> i32 {
    if cfg!(debug_assertions) as i32 != 0 && !(c > 0) {
        crate::platform::ferrisma_assert_fail(
            b"c > 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/txb_common.h\0" as *const u8 as *const core::ffi::c_char,
            76 as u32,
            (::core::mem::transmute::<[u8; 14], [core::ffi::c_char; 14]>(*b"get_br_ctx_2d\0"))
                .as_ptr(),
        );
    } else {
    };
    let col: i32 = c >> bhl;
    let row: i32 = c - (col << bhl);
    let stride: i32 = (1 << bhl) + TX_PAD_HOR;
    let pos: i32 = col * stride + row;
    let mut mag: i32 =
        (if (*levels.offset((pos + 1) as isize) as i32) < 4 * (4 - 1) + 2 + 1 {
            *levels.offset((pos + 1) as isize) as i32
        } else {
            4 * (4 - 1) + 2 + 1
        }) + (if (*levels.offset((pos + stride) as isize) as i32) < 4 * (4 - 1) + 2 + 1 {
            *levels.offset((pos + stride) as isize) as i32
        } else {
            4 * (4 - 1) + 2 + 1
        }) + (if (*levels.offset((pos + 1 + stride) as isize) as i32) < 4 * (4 - 1) + 2 + 1 {
            *levels.offset((pos + 1 + stride) as isize) as i32
        } else {
            4 * (4 - 1) + 2 + 1
        });
    mag = if (mag + 1 >> 1) < 6 { mag + 1 >> 1 } else { 6 };
    if row | col < 2 {
        return mag + 7;
    }
    return mag + 14;
}
#[inline]
unsafe extern "C-unwind" fn get_lower_levels_ctx_2d(
    mut levels: *const u8,
    coeff_idx: i32,
    bhl: i32,
    tx_size: TX_SIZE,
) -> i32 {
    if cfg!(debug_assertions) as i32 != 0 && !(coeff_idx > 0) {
        crate::platform::ferrisma_assert_fail(
            b"coeff_idx > 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/txb_common.h\0" as *const u8 as *const core::ffi::c_char,
            238 as u32,
            (::core::mem::transmute::<[u8; 24], [core::ffi::c_char; 24]>(
                *b"get_lower_levels_ctx_2d\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let mut mag: i32 = 0;
    levels = levels.offset(get_padded_idx(coeff_idx, bhl) as isize);
    mag = if (*levels.offset(((1 << bhl) + 4) as isize) as i32) < 3 {
        *levels.offset(((1 << bhl) + 4) as isize) as i32
    } else {
        3
    };
    mag += if (*levels.offset(1) as i32) < 3 {
        *levels.offset(1) as i32
    } else {
        3
    };
    mag += if (*levels.offset(((1 << bhl) + 4 + 1) as isize) as i32) < 3 {
        *levels.offset(((1 << bhl) + 4 + 1) as isize) as i32
    } else {
        3
    };
    mag += if (*levels.offset(((2 << bhl) + (2 << 2)) as isize) as i32) < 3 {
        *levels.offset(((2 << bhl) + (2 << 2)) as isize) as i32
    } else {
        3
    };
    mag += if (*levels.offset(2) as i32) < 3 {
        *levels.offset(2) as i32
    } else {
        3
    };
    let ctx: i32 = if (mag + 1 >> 1) < 4 { mag + 1 >> 1 } else { 4 };
    return ctx + *(av1_nz_map_ctx_offset[tx_size as usize]).offset(coeff_idx as isize) as i32;
}
unsafe extern "C-unwind" fn read_golomb(xd: *mut MACROBLOCKD, r: *mut aom_reader) -> i32 {
    let mut x: i32 = 1;
    let mut length: i32 = 0;
    let mut i: i32 = 0;
    while i == 0 {
        i = aom_read_bit_(r);
        length += 1;
        if length > 20 {
            aom_internal_error(
                (*xd).error_info as *mut aom_internal_error_info,
                AOM_CODEC_CORRUPT_FRAME,
                b"Invalid length in read_golomb\0" as *const u8 as *const core::ffi::c_char,
            );
        }
    }
    i = 0;
    while i < length - 1 {
        x <<= 1;
        x += aom_read_bit_(r);
        i += 1;
    }
    return x - 1;
}
#[inline]
extern "C-unwind" fn rec_eob_pos(eob_token: i32, extra: i32) -> i32 {
    let mut eob: i32 = av1_eob_group_start[eob_token as usize] as i32;
    if eob > 2 {
        eob += extra;
    }
    return eob;
}
#[inline]
unsafe extern "C-unwind" fn read_coeffs_reverse_2d(
    r: *mut aom_reader,
    tx_size: TX_SIZE,
    start_si: i32,
    end_si: i32,
    scan: *const i16,
    bhl: i32,
    levels: *mut u8,
    base_cdf: base_cdf_arr,
    br_cdf: br_cdf_arr,
) {
    let mut c: i32 = end_si;
    while c >= start_si {
        let pos: i32 = *scan.offset(c as isize) as i32;
        let coeff_ctx: i32 = get_lower_levels_ctx_2d(levels, pos, bhl, tx_size) as i32;
        let nsymbs: i32 = 4;
        let mut level: i32 = aom_read_symbol_(
            r,
            (*base_cdf.offset(coeff_ctx as isize)).as_mut_ptr(),
            nsymbs,
        );
        if level > NUM_BASE_LEVELS {
            let br_ctx: i32 = get_br_ctx_2d(levels, pos, bhl) as i32;
            let cdf: *mut aom_cdf_prob = (*br_cdf.offset(br_ctx as isize)).as_mut_ptr();
            let mut idx: i32 = 0;
            while idx < COEFF_BASE_RANGE {
                let k: i32 = aom_read_symbol_(r, cdf, 4) as i32;
                level += k;
                if k < BR_CDF_SIZE - 1 {
                    break;
                }
                idx += BR_CDF_SIZE - 1;
            }
        }
        *levels.offset(get_padded_idx(pos, bhl) as isize) = level as u8;
        c -= 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn read_coeffs_reverse(
    r: *mut aom_reader,
    tx_size: TX_SIZE,
    tx_class: TX_CLASS,
    start_si: i32,
    end_si: i32,
    scan: *const i16,
    bhl: i32,
    levels: *mut u8,
    base_cdf: base_cdf_arr,
    br_cdf: br_cdf_arr,
) {
    let mut c: i32 = end_si;
    while c >= start_si {
        let pos: i32 = *scan.offset(c as isize) as i32;
        let coeff_ctx: i32 = get_lower_levels_ctx(levels, pos, bhl, tx_size, tx_class) as i32;
        let nsymbs: i32 = 4;
        let mut level: i32 = aom_read_symbol_(
            r,
            (*base_cdf.offset(coeff_ctx as isize)).as_mut_ptr(),
            nsymbs,
        );
        if level > NUM_BASE_LEVELS {
            let br_ctx: i32 = get_br_ctx(levels, pos, bhl, tx_class) as i32;
            let cdf: *mut aom_cdf_prob = (*br_cdf.offset(br_ctx as isize)).as_mut_ptr();
            let mut idx: i32 = 0;
            while idx < COEFF_BASE_RANGE {
                let k: i32 = aom_read_symbol_(r, cdf, 4) as i32;
                level += k;
                if k < BR_CDF_SIZE - 1 {
                    break;
                }
                idx += BR_CDF_SIZE - 1;
            }
        }
        *levels.offset(get_padded_idx(pos, bhl) as isize) = level as u8;
        c -= 1;
    }
}
unsafe extern "C-unwind" fn read_coeffs_txb(
    cm: *const AV1_COMMON,
    dcb: *mut DecoderCodingBlock,
    r: *mut aom_reader,
    blk_row: i32,
    blk_col: i32,
    plane: i32,
    txb_ctx: *const TXB_CTX,
    tx_size: TX_SIZE,
) -> u8 {
    let xd: *mut MACROBLOCKD = &raw mut (*dcb).xd;
    let ec_ctx: *mut FRAME_CONTEXT = (*xd).tile_ctx;
    let max_value: i32 = (1 << 7 + (*xd).bd) - 1;
    let min_value: i32 = -(1 << 7 + (*xd).bd);
    let txs_ctx: TX_SIZE = get_txsize_entropy_ctx(tx_size) as TX_SIZE;
    let plane_type: PLANE_TYPE = get_plane_type(plane) as PLANE_TYPE;
    let mbmi: *mut MB_MODE_INFO = *((*xd).mi).offset(0);
    let pd: *mut macroblockd_plane =
        &raw mut *((*xd).plane).as_mut_ptr().offset(plane as isize) as *mut macroblockd_plane;
    let dequant: *const i16 = ((*pd).seg_dequant_QTX[(*mbmi).segment_id() as usize]).as_mut_ptr();
    let tcoeffs: *mut tran_low_t = ((*dcb).dqcoeff_block[plane as usize])
        .offset((*dcb).cb_offset[plane as usize] as i32 as isize);
    let shift: i32 = av1_get_tx_scale(tx_size) as i32;
    let bhl: i32 = get_txb_bhl(tx_size) as i32;
    let width: i32 = get_txb_wide(tx_size) as i32;
    let height: i32 = get_txb_high(tx_size) as i32;
    let mut cul_level: i32 = 0;
    let mut dc_val: i32 = 0;
    let mut levels_buf: [u8; 1312] = [0; 1312];
    let levels: *mut u8 = set_levels(levels_buf.as_mut_ptr(), height) as *mut u8;
    let all_zero: i32 = aom_read_symbol_(
        r,
        ((*ec_ctx).txb_skip_cdf[txs_ctx as usize][(*txb_ctx).txb_skip_ctx as usize]).as_mut_ptr(),
        2,
    ) as i32;
    let eob_data: *mut eob_info =
        ((*dcb).eob_data[plane as usize]).offset((*dcb).txb_offset[plane as usize] as i32 as isize);
    let eob: *mut u16 = &raw mut (*eob_data).eob;
    let max_scan_line: *mut u16 = &raw mut (*eob_data).max_scan_line;
    *max_scan_line = 0 as u16;
    *eob = 0 as u16;
    if all_zero != 0 {
        *max_scan_line = 0 as u16;
        if plane == 0 {
            *((*xd).tx_type_map).offset((blk_row * (*xd).tx_type_map_stride + blk_col) as isize) =
                DCT_DCT as i32 as u8;
        }
        return 0 as u8;
    }
    if plane == AOM_PLANE_Y {
        av1_read_tx_type(cm, xd, blk_row, blk_col, tx_size, r);
    }
    let tx_type: TX_TYPE = av1_get_tx_type(
        xd,
        plane_type,
        blk_row,
        blk_col,
        tx_size,
        (*cm).features.reduced_tx_set_used as i32,
    ) as TX_TYPE;
    let tx_class: TX_CLASS = tx_type_to_class[tx_type as usize];
    let iqmatrix: *const qm_val_t =
        av1_get_iqmatrix(&(*cm).quant_params, xd, plane, tx_size, tx_type);
    let scan_order: *const SCAN_ORDER = get_scan(tx_size, tx_type) as *const SCAN_ORDER;
    let scan: *const i16 = (*scan_order).scan;
    let mut eob_extra: i32 = 0;
    let mut eob_pt: i32 = 1;
    let eob_multi_size: i32 = txsize_log2_minus4[tx_size as usize] as i32;
    let eob_multi_ctx: i32 = if tx_class as i32 == TX_CLASS_2D as i32 {
        0
    } else {
        1
    };
    match eob_multi_size {
        0 => {
            eob_pt = aom_read_symbol_(
                r,
                ((*ec_ctx).eob_flag_cdf16[plane_type as usize][eob_multi_ctx as usize])
                    .as_mut_ptr(),
                5,
            ) + 1;
        }
        1 => {
            eob_pt = aom_read_symbol_(
                r,
                ((*ec_ctx).eob_flag_cdf32[plane_type as usize][eob_multi_ctx as usize])
                    .as_mut_ptr(),
                6,
            ) + 1;
        }
        2 => {
            eob_pt = aom_read_symbol_(
                r,
                ((*ec_ctx).eob_flag_cdf64[plane_type as usize][eob_multi_ctx as usize])
                    .as_mut_ptr(),
                7,
            ) + 1;
        }
        3 => {
            eob_pt = aom_read_symbol_(
                r,
                ((*ec_ctx).eob_flag_cdf128[plane_type as usize][eob_multi_ctx as usize])
                    .as_mut_ptr(),
                8,
            ) + 1;
        }
        4 => {
            eob_pt = aom_read_symbol_(
                r,
                ((*ec_ctx).eob_flag_cdf256[plane_type as usize][eob_multi_ctx as usize])
                    .as_mut_ptr(),
                9,
            ) + 1;
        }
        5 => {
            eob_pt = aom_read_symbol_(
                r,
                ((*ec_ctx).eob_flag_cdf512[plane_type as usize][eob_multi_ctx as usize])
                    .as_mut_ptr(),
                10,
            ) + 1;
        }
        6 | _ => {
            eob_pt = aom_read_symbol_(
                r,
                ((*ec_ctx).eob_flag_cdf1024[plane_type as usize][eob_multi_ctx as usize])
                    .as_mut_ptr(),
                11,
            ) + 1;
        }
    }
    let eob_offset_bits: i32 = av1_eob_offset_bits[eob_pt as usize] as i32;
    if eob_offset_bits > 0 {
        let eob_ctx: i32 = eob_pt - 3;
        let mut bit: i32 = aom_read_symbol_(
            r,
            ((*ec_ctx).eob_extra_cdf[txs_ctx as usize][plane_type as usize][eob_ctx as usize])
                .as_mut_ptr(),
            2,
        );
        if bit != 0 {
            eob_extra += 1 << eob_offset_bits - 1;
        }
        let mut i: i32 = 1;
        while i < eob_offset_bits {
            bit = aom_read_bit_(r);
            if bit != 0 {
                eob_extra += 1 << eob_offset_bits - 1 - i;
            }
            i += 1;
        }
    }
    *eob = rec_eob_pos(eob_pt, eob_extra) as u16;
    if *eob as i32 > 1 {
        memset(
            levels_buf.as_mut_ptr() as *mut core::ffi::c_void,
            0,
            (::core::mem::size_of::<u8>() as usize)
                .wrapping_mul(((height + TX_PAD_HOR) * (width + TX_PAD_VER) + TX_PAD_END) as usize),
        );
    }
    let c: i32 = *eob as i32 - 1;
    let pos: i32 = *scan.offset(c as isize) as i32;
    let coeff_ctx: i32 = get_lower_levels_ctx_eob(bhl, width, c) as i32;
    let nsymbs: i32 = 3;
    let mut cdf: *mut aom_cdf_prob = ((*ec_ctx).coeff_base_eob_cdf[txs_ctx as usize]
        [plane_type as usize][coeff_ctx as usize])
        .as_mut_ptr();
    let mut level: i32 = aom_read_symbol_(r, cdf, nsymbs) + 1;
    if level > NUM_BASE_LEVELS {
        let br_ctx: i32 = get_br_ctx_eob(pos, bhl, tx_class) as i32;
        cdf = ((*ec_ctx).coeff_br_cdf[(if (txs_ctx as i32) < TX_32X32 as i32 {
            txs_ctx as i32
        } else {
            TX_32X32 as i32
        }) as usize][plane_type as usize][br_ctx as usize])
            .as_mut_ptr();
        let mut idx: i32 = 0;
        while idx < COEFF_BASE_RANGE {
            let k: i32 = aom_read_symbol_(r, cdf, 4) as i32;
            level += k;
            if k < BR_CDF_SIZE - 1 {
                break;
            }
            idx += BR_CDF_SIZE - 1;
        }
    }
    *levels.offset(get_padded_idx(pos, bhl) as isize) = level as u8;
    if *eob as i32 > 1 {
        let base_cdf: base_cdf_arr = ((*ec_ctx).coeff_base_cdf[txs_ctx as usize]
            [plane_type as usize])
            .as_mut_ptr() as base_cdf_arr;
        let br_cdf: br_cdf_arr = ((*ec_ctx).coeff_br_cdf[(if (txs_ctx as i32) < TX_32X32 as i32 {
            txs_ctx as i32
        } else {
            TX_32X32 as i32
        }) as usize][plane_type as usize])
            .as_mut_ptr() as br_cdf_arr;
        if tx_class as i32 == TX_CLASS_2D as i32 {
            read_coeffs_reverse_2d(
                r,
                tx_size,
                1,
                *eob as i32 - 1 - 1,
                scan,
                bhl,
                levels,
                base_cdf,
                br_cdf,
            );
            read_coeffs_reverse(
                r, tx_size, tx_class, 0, 0, scan, bhl, levels, base_cdf, br_cdf,
            );
        } else {
            read_coeffs_reverse(
                r,
                tx_size,
                tx_class,
                0,
                *eob as i32 - 1 - 1,
                scan,
                bhl,
                levels,
                base_cdf,
                br_cdf,
            );
        }
    }
    let mut c_0: i32 = 0;
    while c_0 < *eob as i32 {
        let pos_0: i32 = *scan.offset(c_0 as isize) as i32;
        let mut sign: u8 = 0;
        let mut level_0: tran_low_t =
            *levels.offset(get_padded_idx(pos_0, bhl) as isize) as tran_low_t;
        if level_0 != 0 {
            *max_scan_line = (if *max_scan_line as i32 > pos_0 {
                *max_scan_line as i32
            } else {
                pos_0
            }) as u16;
            if c_0 == 0 {
                let dc_sign_ctx: i32 = (*txb_ctx).dc_sign_ctx;
                sign = aom_read_symbol_(
                    r,
                    ((*ec_ctx).dc_sign_cdf[plane_type as usize][dc_sign_ctx as usize]).as_mut_ptr(),
                    2,
                ) as u8;
            } else {
                sign = aom_read_bit_(r) as u8;
            }
            if level_0 >= MAX_BASE_BR_RANGE as tran_low_t {
                level_0 = (level_0 as i32 + read_golomb(xd, r)) as tran_low_t;
            }
            if c_0 == 0 {
                dc_val = (if sign as i32 != 0 { -level_0 } else { level_0 }) as i32;
            }
            level_0 = (level_0 as i32 & 0xfffff) as tran_low_t;
            cul_level += level_0 as i32;
            let mut dq_coeff: tran_low_t = 0;
            dq_coeff = (level_0 as i64
                * get_dqv(dequant, *scan.offset(c_0 as isize) as i32, iqmatrix) as i64
                & 0xffffff as i64) as tran_low_t;
            dq_coeff = dq_coeff >> shift;
            if sign != 0 {
                dq_coeff = -dq_coeff;
            }
            *tcoeffs.offset(pos_0 as isize) =
                clamp(dq_coeff as i32, min_value as i32, max_value as i32) as tran_low_t;
        }
        c_0 += 1;
    }
    cul_level = if ((1 << 3) - 1) < cul_level {
        (1 << 3) - 1
    } else {
        cul_level
    };
    set_dc_sign(&raw mut cul_level, dc_val);
    return cul_level as u8;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_read_coeffs_txb")]
pub unsafe extern "C-unwind" fn av1_read_coeffs_txb(
    cm: *const AV1_COMMON,
    dcb: *mut DecoderCodingBlock,
    r: *mut aom_reader,
    plane: i32,
    row: i32,
    col: i32,
    tx_size: TX_SIZE,
) {
    let xd: *mut MACROBLOCKD = &raw mut (*dcb).xd;
    let mbmi: *mut MB_MODE_INFO = *((*xd).mi).offset(0);
    let pd: *mut macroblockd_plane =
        &raw mut *((*xd).plane).as_mut_ptr().offset(plane as isize) as *mut macroblockd_plane;
    let bsize: BLOCK_SIZE = (*mbmi).bsize;
    if cfg!(debug_assertions) as i32 != 0 && !((bsize as i32) < BLOCK_SIZES_ALL as i32) {
        crate::platform::ferrisma_assert_fail(
            b"bsize < BLOCK_SIZES_ALL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/decoder/decodetxb.c\0" as *const u8 as *const core::ffi::c_char,
            336 as u32,
            (::core::mem::transmute::<[u8; 20], [core::ffi::c_char; 20]>(
                *b"av1_read_coeffs_txb\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let plane_bsize: BLOCK_SIZE =
        get_plane_block_size(bsize, (*pd).subsampling_x, (*pd).subsampling_y) as BLOCK_SIZE;
    let mut txb_ctx: TXB_CTX = txb_ctx {
        txb_skip_ctx: 0,
        dc_sign_ctx: 0,
    };
    get_txb_ctx(
        plane_bsize,
        tx_size,
        plane,
        ((*pd).above_entropy_context).offset(col as isize),
        ((*pd).left_entropy_context).offset(row as isize),
        &raw mut txb_ctx,
    );
    if cfg!(debug_assertions) as i32 != 0 && (*(*dcb).xd.error_info).setjmp == 0 {
        crate::platform::ferrisma_assert_fail(
            b"dcb->xd.error_info->setjmp\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/decoder/decodetxb.c\0" as *const u8 as *const core::ffi::c_char,
            344 as u32,
            (::core::mem::transmute::<[u8; 20], [core::ffi::c_char; 20]>(
                *b"av1_read_coeffs_txb\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let cul_level: u8 =
        read_coeffs_txb(cm, dcb, r, row, col, plane, &raw mut txb_ctx, tx_size) as u8;
    av1_set_entropy_contexts(
        xd,
        pd,
        plane,
        plane_bsize,
        tx_size,
        cul_level as i32,
        col,
        row,
    );
    if is_inter_block(mbmi) != 0 {
        let plane_type: PLANE_TYPE = get_plane_type(plane) as PLANE_TYPE;
        let tx_type: TX_TYPE = av1_get_tx_type(
            xd,
            plane_type,
            row,
            col,
            tx_size,
            (*cm).features.reduced_tx_set_used as i32,
        ) as TX_TYPE;
        if plane == 0 {
            let txw: i32 = tx_size_wide_unit[tx_size as usize];
            let txh: i32 = tx_size_high_unit[tx_size as usize];
            if txw == tx_size_wide_unit[TX_64X64 as i32 as usize]
                || txh == tx_size_high_unit[TX_64X64 as i32 as usize]
            {
                let tx_unit: i32 = tx_size_wide_unit[TX_16X16 as i32 as usize];
                let stride: i32 = (*xd).tx_type_map_stride;
                let mut idy: i32 = 0;
                while idy < txh {
                    let mut idx: i32 = 0;
                    while idx < txw {
                        *((*xd).tx_type_map).offset(((row + idy) * stride + col + idx) as isize) =
                            tx_type as u8;
                        idx += tx_unit;
                    }
                    idy += tx_unit;
                }
            }
        }
    }
}

#[cfg(feature = "port-test-bridges")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_port_aom_inline_get_default_scan"
)]
pub unsafe extern "C-unwind" fn port_aom_inline_get_default_scan(
    tx_size: TX_SIZE,
    tx_type: TX_TYPE,
) -> *const SCAN_ORDER {
    get_default_scan(tx_size, tx_type)
}
