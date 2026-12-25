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

// Ported from upstream/aom/av1/encoder/encodetxb.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::aom::aom_codec::aom_internal_error;
use crate::aom_dsp::aom_dsp_common::clamp;
use crate::aom_dsp::bitwriter::{aom_write_bit, aom_write_symbol};
use crate::aom_dsp::prob::update_cdf;
use crate::aom_mem::aom_mem::{aom_free, aom_malloc, aom_memalign};
use crate::av1::common::av1_common_int::{av1_num_planes, max_block_high, max_block_wide};
use crate::av1::common::av1_rtcd::{av1_get_nz_map_contexts, av1_txb_init_levels};
use crate::av1::common::blockd::{
    av1_get_ext_tx_set_type, av1_get_max_eob, av1_get_tx_size, av1_get_tx_type, av1_num_ext_tx_set,
    av1_reset_entropy_context, av1_set_entropy_contexts, fimode_to_intradir, get_default_tx_type,
    get_ext_tx_set, get_ext_tx_types, get_plane_block_size, get_plane_type, is_inter_block,
};
use crate::av1::common::common_data::{
    mi_size_high, mi_size_wide, num_pels_log2_lookup, tx_size_high_unit, tx_size_wide_unit,
    txsize_log2_minus4, txsize_sqr_map,
};
use crate::av1::common::entropy::get_txsize_entropy_ctx;
use crate::av1::common::entropymode::av1_ext_tx_ind;
use crate::av1::common::scan::get_scan;
use crate::av1::common::seg_common::segfeature_active;
use crate::av1::common::txb_common::{
    av1_eob_group_start, av1_eob_offset_bits, get_br_ctx, get_nz_mag, get_nz_map_ctx_from_stats,
    get_padded_idx, get_txb_bhl, get_txb_ctx, get_txb_high, get_txb_wide, set_dc_sign, set_levels,
    tx_type_to_class,
};
use crate::av1::encoder::bitstream::av1_write_tx_type;
use crate::av1::encoder::encodemb::av1_foreach_transformed_block_in_plane;
use crate::av1::encoder::encoder_utils::size_in_mi;
use crate::av1::encoder::types::*;
use crate::types::*;
use libc::{abs, memcpy, memset};

pub const INT8_MAX: i32 = 127;
#[inline]
unsafe extern "C-unwind" fn av1_get_tx_eob(
    seg: *const segmentation,
    segment_id: i32,
    tx_size: TX_SIZE,
) -> i32 {
    let eob_max: i32 = av1_get_max_eob(tx_size) as i32;
    return if segfeature_active(
        seg,
        segment_id as u8,
        SEG_LVL_SKIP as i32 as SEG_LVL_FEATURES,
    ) != 0
    {
        0
    } else {
        eob_max
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_alloc_txb_buf")]
pub unsafe extern "C-unwind" fn av1_alloc_txb_buf(cpi: *mut AV1_COMP) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let coeff_buf_pool: *mut CoeffBufferPool = &raw mut (*cpi).coeff_buffer_pool;
    let mut mi_rows: i32 = (*cm).mi_params.mi_rows;
    let mut mi_cols: i32 = (*cm).mi_params.mi_cols;
    if (*cpi).oxcf.frm_dim_cfg.forced_max_frame_width != 0 {
        mi_cols = size_in_mi((*cpi).oxcf.frm_dim_cfg.forced_max_frame_width);
    }
    if (*cpi).oxcf.frm_dim_cfg.forced_max_frame_height != 0 {
        mi_rows = size_in_mi((*cpi).oxcf.frm_dim_cfg.forced_max_frame_height);
    }
    let num_sb_rows: i32 =
        mi_rows + (1 << (*(*cm).seq_params).mib_size_log2) - 1 >> (*(*cm).seq_params).mib_size_log2;
    let num_sb_cols: i32 =
        mi_cols + (1 << (*(*cm).seq_params).mib_size_log2) - 1 >> (*(*cm).seq_params).mib_size_log2;
    let size: i32 = num_sb_rows * num_sb_cols;
    let num_planes: i32 = av1_num_planes(cm) as i32;
    let subsampling_x: i32 = (*(*cm).seq_params).subsampling_x;
    let subsampling_y: i32 = (*(*cm).seq_params).subsampling_y;
    let luma_max_sb_square: i32 =
        1 << num_pels_log2_lookup[(*(*cm).seq_params).sb_size as usize] as i32;
    let chroma_max_sb_square: i32 = luma_max_sb_square >> subsampling_x + subsampling_y;
    let total_max_sb_square: i32 = luma_max_sb_square + (num_planes - 1) * chroma_max_sb_square;
    if size as usize > (usize::MAX as usize).wrapping_div(total_max_sb_square as usize) {
        aom_internal_error(
            (*cm).error,
            AOM_CODEC_ERROR,
            b"A multiplication would overflow size_t\0" as *const u8 as *const core::ffi::c_char,
        );
    }
    let num_tcoeffs: usize = (size as usize).wrapping_mul(total_max_sb_square as usize);
    let txb_unit_size: i32 = TX_SIZE_W_MIN * TX_SIZE_H_MIN;
    av1_free_txb_buf(cpi);
    if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
        crate::platform::ferrisma_assert_fail(
            b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encodetxb.c\0" as *const u8 as *const core::ffi::c_char,
            64 as u32,
            (::core::mem::transmute::<[u8; 18], [core::ffi::c_char; 18]>(*b"av1_alloc_txb_buf\0"))
                .as_ptr(),
        );
    } else {
    };
    (*cpi).coeff_buffer_base = aom_malloc(
        (::core::mem::size_of::<CB_COEFF_BUFFER>() as usize).wrapping_mul(size as usize),
    ) as *mut CB_COEFF_BUFFER;
    if ((*cpi).coeff_buffer_base).is_null() {
        if cfg!(debug_assertions) {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate cpi->coeff_buffer_base at %s:%d\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/encodetxb.c\0" as *const u8 as *const core::ffi::c_char,
                64,
            );
        } else {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate cpi->coeff_buffer_base\0" as *const u8
                    as *const core::ffi::c_char,
            );
        }
    }
    if ::core::mem::size_of::<tran_low_t>() as usize
        > (usize::MAX as usize).wrapping_div(num_tcoeffs)
    {
        aom_internal_error(
            (*cm).error,
            AOM_CODEC_ERROR,
            b"A multiplication would overflow size_t\0" as *const u8 as *const core::ffi::c_char,
        );
    }
    if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
        crate::platform::ferrisma_assert_fail(
            b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encodetxb.c\0" as *const u8 as *const core::ffi::c_char,
            71 as u32,
            (::core::mem::transmute::<[u8; 18], [core::ffi::c_char; 18]>(*b"av1_alloc_txb_buf\0"))
                .as_ptr(),
        );
    } else {
    };
    (*coeff_buf_pool).tcoeff = aom_memalign(
        32 as usize,
        (::core::mem::size_of::<tran_low_t>() as usize).wrapping_mul(num_tcoeffs),
    ) as *mut tran_low_t;
    if ((*coeff_buf_pool).tcoeff).is_null() {
        if cfg!(debug_assertions) {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate coeff_buf_pool->tcoeff at %s:%d\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/encodetxb.c\0" as *const u8 as *const core::ffi::c_char,
                71,
            );
        } else {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate coeff_buf_pool->tcoeff\0" as *const u8
                    as *const core::ffi::c_char,
            );
        }
    }
    if ::core::mem::size_of::<u16>() as usize > (usize::MAX as usize).wrapping_div(num_tcoeffs) {
        aom_internal_error(
            (*cm).error,
            AOM_CODEC_ERROR,
            b"A multiplication would overflow size_t\0" as *const u8 as *const core::ffi::c_char,
        );
    }
    if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
        crate::platform::ferrisma_assert_fail(
            b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encodetxb.c\0" as *const u8 as *const core::ffi::c_char,
            78 as u32,
            (::core::mem::transmute::<[u8; 18], [core::ffi::c_char; 18]>(*b"av1_alloc_txb_buf\0"))
                .as_ptr(),
        );
    } else {
    };
    (*coeff_buf_pool).eobs = aom_malloc(
        (::core::mem::size_of::<u16>() as usize)
            .wrapping_mul(num_tcoeffs)
            .wrapping_div(txb_unit_size as usize),
    ) as *mut u16;
    if ((*coeff_buf_pool).eobs).is_null() {
        if cfg!(debug_assertions) {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate coeff_buf_pool->eobs at %s:%d\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/encodetxb.c\0" as *const u8 as *const core::ffi::c_char,
                78,
            );
        } else {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate coeff_buf_pool->eobs\0" as *const u8
                    as *const core::ffi::c_char,
            );
        }
    }
    if ::core::mem::size_of::<u8>() as usize > (usize::MAX as usize).wrapping_div(num_tcoeffs) {
        aom_internal_error(
            (*cm).error,
            AOM_CODEC_ERROR,
            b"A multiplication would overflow size_t\0" as *const u8 as *const core::ffi::c_char,
        );
    }
    if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
        crate::platform::ferrisma_assert_fail(
            b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encodetxb.c\0" as *const u8 as *const core::ffi::c_char,
            85 as u32,
            (::core::mem::transmute::<[u8; 18], [core::ffi::c_char; 18]>(*b"av1_alloc_txb_buf\0"))
                .as_ptr(),
        );
    } else {
    };
    (*coeff_buf_pool).entropy_ctx = aom_malloc(
        (::core::mem::size_of::<u8>() as usize)
            .wrapping_mul(num_tcoeffs)
            .wrapping_div(txb_unit_size as usize),
    ) as *mut u8;
    if ((*coeff_buf_pool).entropy_ctx).is_null() {
        if cfg!(debug_assertions) {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate coeff_buf_pool->entropy_ctx at %s:%d\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/encodetxb.c\0" as *const u8 as *const core::ffi::c_char,
                85,
            );
        } else {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate coeff_buf_pool->entropy_ctx\0" as *const u8
                    as *const core::ffi::c_char,
            );
        }
    }
    let mut tcoeff_ptr: *mut tran_low_t = (*coeff_buf_pool).tcoeff;
    let mut eob_ptr: *mut u16 = (*coeff_buf_pool).eobs;
    let mut entropy_ctx_ptr: *mut u8 = (*coeff_buf_pool).entropy_ctx;
    let mut i: i32 = 0;
    while i < size {
        let mut plane: i32 = 0;
        while plane < num_planes {
            let max_sb_square: i32 = if plane == AOM_PLANE_Y {
                luma_max_sb_square
            } else {
                chroma_max_sb_square
            };
            let fresh5 =
                &raw mut (*((*cpi).coeff_buffer_base).offset(i as isize)).tcoeff[plane as usize];
            *fresh5 = tcoeff_ptr;
            let fresh6 =
                &raw mut (*((*cpi).coeff_buffer_base).offset(i as isize)).eobs[plane as usize];
            *fresh6 = eob_ptr;
            let fresh7 = &raw mut (*((*cpi).coeff_buffer_base).offset(i as isize)).entropy_ctx
                [plane as usize];
            *fresh7 = entropy_ctx_ptr;
            tcoeff_ptr = tcoeff_ptr.offset(max_sb_square as isize);
            eob_ptr = eob_ptr.offset((max_sb_square / txb_unit_size) as isize);
            entropy_ctx_ptr = entropy_ctx_ptr.offset((max_sb_square / txb_unit_size) as isize);
            plane += 1;
        }
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_free_txb_buf")]
pub unsafe extern "C-unwind" fn av1_free_txb_buf(cpi: *mut AV1_COMP) {
    let coeff_buf_pool: *mut CoeffBufferPool = &raw mut (*cpi).coeff_buffer_pool;
    aom_free((*cpi).coeff_buffer_base as *mut core::ffi::c_void);
    (*cpi).coeff_buffer_base = 0 as *mut CB_COEFF_BUFFER;
    aom_free((*coeff_buf_pool).tcoeff as *mut core::ffi::c_void);
    (*coeff_buf_pool).tcoeff = 0 as *mut tran_low_t;
    aom_free((*coeff_buf_pool).eobs as *mut core::ffi::c_void);
    (*coeff_buf_pool).eobs = 0 as *mut u16;
    aom_free((*coeff_buf_pool).entropy_ctx as *mut core::ffi::c_void);
    (*coeff_buf_pool).entropy_ctx = 0 as *mut u8;
}
unsafe extern "C-unwind" fn write_golomb(w: *mut aom_writer, level: i32) {
    let x: i32 = level + 1;
    let mut i: i32 = x;
    let mut length: i32 = 0;
    while i != 0 {
        i >>= 1;
        length += 1;
    }
    if cfg!(debug_assertions) as i32 != 0 && !(length > 0) {
        crate::platform::ferrisma_assert_fail(
            b"length > 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encodetxb.c\0" as *const u8 as *const core::ffi::c_char,
            125 as u32,
            (::core::mem::transmute::<[u8; 13], [core::ffi::c_char; 13]>(*b"write_golomb\0"))
                .as_ptr(),
        );
    } else {
    };
    i = 0;
    while i < length - 1 {
        aom_write_bit(w, 0);
        i += 1;
    }
    i = length - 1;
    while i >= 0 {
        aom_write_bit(w, x >> i & 0x1);
        i -= 1;
    }
}
static eob_to_pos_small: [i8; 33] = [
    0, 1, 2, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 5, 5, 5, 5, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6,
    6,
];
static eob_to_pos_large: [i8; 17] = [6, 7, 8, 8, 9, 9, 9, 9, 10, 10, 10, 10, 10, 10, 10, 10, 11];
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_get_eob_pos_token")]
pub unsafe extern "C-unwind" fn av1_get_eob_pos_token(eob: i32, extra: *mut i32) -> i32 {
    let (t, eob_extra) = eob_pos_token(eob);
    *extra = eob_extra;
    return t;
}
/// `av1_get_eob_pos_token` with its second result by value.
pub(crate) fn eob_pos_token(eob: i32) -> (i32, i32) {
    let t: i32 = if eob < 33 {
        eob_to_pos_small[eob as usize] as i32
    } else {
        let e: i32 = if (eob - 1 >> 5) < 16 {
            eob - 1 >> 5
        } else {
            16
        };
        eob_to_pos_large[e as usize] as i32
    };
    return (t, eob - av1_eob_group_start[t as usize] as i32);
}
unsafe extern "C-unwind" fn update_eob_context(
    eob: i32,
    tx_size: TX_SIZE,
    tx_class: TX_CLASS,
    plane: PLANE_TYPE,
    ec_ctx: *mut FRAME_CONTEXT,
    allow_update_cdf: u8,
) {
    let mut eob_extra: i32 = 0;
    let eob_pt: i32 = av1_get_eob_pos_token(eob, &raw mut eob_extra) as i32;
    let txs_ctx: TX_SIZE = get_txsize_entropy_ctx(tx_size);
    let eob_multi_size: i32 = txsize_log2_minus4[tx_size as usize] as i32;
    let eob_multi_ctx: i32 = if tx_class as i32 == TX_CLASS_2D as i32 {
        0
    } else {
        1
    };
    match eob_multi_size {
        0 => {
            if allow_update_cdf != 0 {
                update_cdf(
                    ((*ec_ctx).eob_flag_cdf16[plane as usize][eob_multi_ctx as usize]).as_mut_ptr(),
                    (eob_pt - 1) as i8,
                    5,
                );
            }
        }
        1 => {
            if allow_update_cdf != 0 {
                update_cdf(
                    ((*ec_ctx).eob_flag_cdf32[plane as usize][eob_multi_ctx as usize]).as_mut_ptr(),
                    (eob_pt - 1) as i8,
                    6,
                );
            }
        }
        2 => {
            if allow_update_cdf != 0 {
                update_cdf(
                    ((*ec_ctx).eob_flag_cdf64[plane as usize][eob_multi_ctx as usize]).as_mut_ptr(),
                    (eob_pt - 1) as i8,
                    7,
                );
            }
        }
        3 => {
            if allow_update_cdf != 0 {
                update_cdf(
                    ((*ec_ctx).eob_flag_cdf128[plane as usize][eob_multi_ctx as usize])
                        .as_mut_ptr(),
                    (eob_pt - 1) as i8,
                    8,
                );
            }
        }
        4 => {
            if allow_update_cdf != 0 {
                update_cdf(
                    ((*ec_ctx).eob_flag_cdf256[plane as usize][eob_multi_ctx as usize])
                        .as_mut_ptr(),
                    (eob_pt - 1) as i8,
                    9,
                );
            }
        }
        5 => {
            if allow_update_cdf != 0 {
                update_cdf(
                    ((*ec_ctx).eob_flag_cdf512[plane as usize][eob_multi_ctx as usize])
                        .as_mut_ptr(),
                    (eob_pt - 1) as i8,
                    10,
                );
            }
        }
        6 | _ => {
            if allow_update_cdf != 0 {
                update_cdf(
                    ((*ec_ctx).eob_flag_cdf1024[plane as usize][eob_multi_ctx as usize])
                        .as_mut_ptr(),
                    (eob_pt - 1) as i8,
                    11,
                );
            }
        }
    }
    if av1_eob_offset_bits[eob_pt as usize] as i32 > 0 {
        let eob_ctx: i32 = eob_pt - 3;
        let eob_shift: i32 = av1_eob_offset_bits[eob_pt as usize] as i32 - 1;
        let bit: i32 = if eob_extra & 1 << eob_shift != 0 {
            1
        } else {
            0
        };
        if allow_update_cdf != 0 {
            update_cdf(
                ((*ec_ctx).eob_extra_cdf[txs_ctx as usize][plane as usize][eob_ctx as usize])
                    .as_mut_ptr(),
                bit as i8,
                2,
            );
        }
    }
}
#[inline]
unsafe extern "C-unwind" fn get_nz_map_ctx(
    levels: *const u8,
    coeff_idx: i32,
    bhl: i32,
    width: i32,
    scan_idx: i32,
    is_eob: i32,
    tx_size: TX_SIZE,
    tx_class: TX_CLASS,
) -> i32 {
    if is_eob != 0 {
        if scan_idx == 0 {
            return 0;
        }
        if scan_idx <= (width << bhl) / 8 {
            return 1;
        }
        if scan_idx <= (width << bhl) / 4 {
            return 2;
        }
        return 3;
    }
    let stats: i32 = get_nz_mag(
        levels.offset(get_padded_idx(coeff_idx, bhl) as isize),
        bhl,
        tx_class,
    ) as i32;
    return get_nz_map_ctx_from_stats(stats, coeff_idx, bhl, tx_size, tx_class);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_txb_init_levels_c")]
pub unsafe extern "C-unwind" fn av1_txb_init_levels_c(
    coeff: *const tran_low_t,
    width: i32,
    height: i32,
    levels: *mut u8,
) {
    let stride: i32 = height + TX_PAD_HOR;
    let mut ls: *mut u8 = levels;
    memset(
        levels.offset((stride * width) as isize) as *mut core::ffi::c_void,
        0,
        (::core::mem::size_of::<u8>() as usize)
            .wrapping_mul((TX_PAD_BOTTOM * stride + TX_PAD_END) as usize),
    );
    let mut i: i32 = 0;
    while i < width {
        let mut j: i32 = 0;
        while j < height {
            let fresh3 = ls;
            ls = ls.offset(1);
            *fresh3 = clamp(abs(*coeff.offset((i * height + j) as isize)), 0, INT8_MAX) as u8;
            j += 1;
        }
        let mut j_0: i32 = 0;
        while j_0 < TX_PAD_HOR {
            let fresh4 = ls;
            ls = ls.offset(1);
            *fresh4 = 0 as u8;
            j_0 += 1;
        }
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_get_nz_map_contexts_c"
)]
pub unsafe extern "C-unwind" fn av1_get_nz_map_contexts_c(
    levels: *const u8,
    scan: *const i16,
    eob: i32,
    tx_size: TX_SIZE,
    tx_class: TX_CLASS,
    coeff_contexts: *mut i8,
) {
    let bhl: i32 = get_txb_bhl(tx_size) as i32;
    let width: i32 = get_txb_wide(tx_size) as i32;
    let mut i: i32 = 0;
    while i < eob {
        let pos: i32 = *scan.offset(i as isize) as i32;
        *coeff_contexts.offset(pos as isize) = get_nz_map_ctx(
            levels,
            pos,
            bhl,
            width,
            i,
            (i == eob - 1) as i32,
            tx_size,
            tx_class,
        ) as i8;
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_write_coeffs_txb")]
pub unsafe extern "C-unwind" fn av1_write_coeffs_txb(
    cm: *const AV1_COMMON,
    x: *mut MACROBLOCK,
    w: *mut aom_writer,
    blk_row: i32,
    blk_col: i32,
    plane: i32,
    block: i32,
    tx_size: TX_SIZE,
) {
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let cb_coef_buff: *const CB_COEFF_BUFFER = (*x).cb_coef_buff;
    let plane_type: PLANE_TYPE = get_plane_type(plane) as PLANE_TYPE;
    let txb_offset: i32 = (*(*x).mbmi_ext_frame).cb_offset[plane_type as usize] as i32
        / (TX_SIZE_W_MIN * TX_SIZE_H_MIN);
    let eob_txb: *const u16 = ((*cb_coef_buff).eobs[plane as usize]).offset(txb_offset as isize);
    let eob: u16 = *eob_txb.offset(block as isize);
    let entropy_ctx: *const u8 =
        ((*cb_coef_buff).entropy_ctx[plane as usize]).offset(txb_offset as isize);
    let txb_skip_ctx: i32 = *entropy_ctx.offset(block as isize) as i32 & TXB_SKIP_CTX_MASK;
    let txs_ctx: TX_SIZE = get_txsize_entropy_ctx(tx_size) as TX_SIZE;
    let ec_ctx: *mut FRAME_CONTEXT = (*xd).tile_ctx;
    aom_write_symbol(
        w,
        (eob as i32 == 0) as i32,
        ((*ec_ctx).txb_skip_cdf[txs_ctx as usize][txb_skip_ctx as usize]).as_mut_ptr(),
        2,
    );
    if eob as i32 == 0 {
        return;
    }
    let tx_type: TX_TYPE = av1_get_tx_type(
        xd,
        plane_type,
        blk_row,
        blk_col,
        tx_size,
        (*cm).features.reduced_tx_set_used as i32,
    ) as TX_TYPE;
    if plane == 0 {
        av1_write_tx_type(cm, xd, tx_type, tx_size, w);
    }
    let mut eob_extra: i32 = 0;
    let eob_pt: i32 = av1_get_eob_pos_token(eob as i32, &raw mut eob_extra) as i32;
    let eob_multi_size: i32 = txsize_log2_minus4[tx_size as usize] as i32;
    let tx_class: TX_CLASS = tx_type_to_class[tx_type as usize];
    let eob_multi_ctx: i32 = if tx_class as i32 == TX_CLASS_2D as i32 {
        0
    } else {
        1
    };
    match eob_multi_size {
        0 => {
            aom_write_symbol(
                w,
                eob_pt - 1,
                ((*ec_ctx).eob_flag_cdf16[plane_type as usize][eob_multi_ctx as usize])
                    .as_mut_ptr(),
                5,
            );
        }
        1 => {
            aom_write_symbol(
                w,
                eob_pt - 1,
                ((*ec_ctx).eob_flag_cdf32[plane_type as usize][eob_multi_ctx as usize])
                    .as_mut_ptr(),
                6,
            );
        }
        2 => {
            aom_write_symbol(
                w,
                eob_pt - 1,
                ((*ec_ctx).eob_flag_cdf64[plane_type as usize][eob_multi_ctx as usize])
                    .as_mut_ptr(),
                7,
            );
        }
        3 => {
            aom_write_symbol(
                w,
                eob_pt - 1,
                ((*ec_ctx).eob_flag_cdf128[plane_type as usize][eob_multi_ctx as usize])
                    .as_mut_ptr(),
                8,
            );
        }
        4 => {
            aom_write_symbol(
                w,
                eob_pt - 1,
                ((*ec_ctx).eob_flag_cdf256[plane_type as usize][eob_multi_ctx as usize])
                    .as_mut_ptr(),
                9,
            );
        }
        5 => {
            aom_write_symbol(
                w,
                eob_pt - 1,
                ((*ec_ctx).eob_flag_cdf512[plane_type as usize][eob_multi_ctx as usize])
                    .as_mut_ptr(),
                10,
            );
        }
        _ => {
            aom_write_symbol(
                w,
                eob_pt - 1,
                ((*ec_ctx).eob_flag_cdf1024[plane_type as usize][eob_multi_ctx as usize])
                    .as_mut_ptr(),
                11,
            );
        }
    }
    let eob_offset_bits: i32 = av1_eob_offset_bits[eob_pt as usize] as i32;
    if eob_offset_bits > 0 {
        let eob_ctx: i32 = eob_pt - 3;
        let mut eob_shift: i32 = eob_offset_bits - 1;
        let mut bit: i32 = if eob_extra & 1 << eob_shift != 0 {
            1
        } else {
            0
        };
        aom_write_symbol(
            w,
            bit,
            ((*ec_ctx).eob_extra_cdf[txs_ctx as usize][plane_type as usize][eob_ctx as usize])
                .as_mut_ptr(),
            2,
        );
        let mut i: i32 = 1;
        while i < eob_offset_bits {
            eob_shift = eob_offset_bits - 1 - i;
            bit = if eob_extra & 1 << eob_shift != 0 {
                1
            } else {
                0
            };
            aom_write_bit(w, bit);
            i += 1;
        }
    }
    let width: i32 = get_txb_wide(tx_size) as i32;
    let height: i32 = get_txb_high(tx_size) as i32;
    let mut levels_buf = core::mem::MaybeUninit::<[u8; 1312]>::uninit();
    let levels: *mut u8 = set_levels(levels_buf.as_mut_ptr() as *mut u8, height) as *mut u8;
    let tcoeff_txb: *const tran_low_t = ((*cb_coef_buff).tcoeff[plane as usize])
        .offset((*(*x).mbmi_ext_frame).cb_offset[plane_type as usize] as i32 as isize);
    let tcoeff: *const tran_low_t = tcoeff_txb.offset((block << 4) as isize);
    av1_txb_init_levels.expect("non-null function pointer")(tcoeff, width, height, levels);
    let scan_order: *const SCAN_ORDER = get_scan(tx_size, tx_type) as *const SCAN_ORDER;
    let scan: *const i16 = (*scan_order).scan;
    let mut coeff_contexts =
        crate::platform::Aligned16(core::mem::MaybeUninit::<[i8; 4096]>::uninit());
    av1_get_nz_map_contexts.expect("non-null function pointer")(
        levels,
        scan,
        eob as i32,
        tx_size,
        tx_class,
        coeff_contexts.0.as_mut_ptr() as *mut i8,
    );
    let bhl: i32 = get_txb_bhl(tx_size) as i32;
    let mut c: i32 = eob as i32 - 1;
    while c >= 0 {
        let pos: i32 = *scan.offset(c as isize) as i32;
        let coeff_ctx: i32 = *(coeff_contexts.0.as_ptr() as *const i8).offset(pos as isize) as i32;
        let v: tran_low_t = *tcoeff.offset(pos as isize);
        let level: tran_low_t = abs(v as i32) as tran_low_t;
        if c == eob as i32 - 1 {
            aom_write_symbol(
                w,
                (if level < 3 as tran_low_t {
                    level as i32
                } else {
                    3
                }) - 1,
                ((*ec_ctx).coeff_base_eob_cdf[txs_ctx as usize][plane_type as usize]
                    [coeff_ctx as usize])
                    .as_mut_ptr(),
                3,
            );
        } else {
            aom_write_symbol(
                w,
                if level < 3 as tran_low_t {
                    level as i32
                } else {
                    3
                },
                ((*ec_ctx).coeff_base_cdf[txs_ctx as usize][plane_type as usize]
                    [coeff_ctx as usize])
                    .as_mut_ptr(),
                4,
            );
        }
        if level > NUM_BASE_LEVELS as tran_low_t {
            let base_range: i32 = level as i32 - 1 - NUM_BASE_LEVELS;
            let br_ctx: i32 = get_br_ctx(levels, pos, bhl, tx_class) as i32;
            let cdf: *mut aom_cdf_prob =
                ((*ec_ctx).coeff_br_cdf[(if (txs_ctx as i32) < TX_32X32 as i32 {
                    txs_ctx as i32
                } else {
                    TX_32X32 as i32
                }) as usize][plane_type as usize][br_ctx as usize])
                    .as_mut_ptr();
            let mut idx: i32 = 0;
            while idx < COEFF_BASE_RANGE {
                let k: i32 = if base_range - idx < 4 - 1 {
                    base_range - idx
                } else {
                    4 - 1
                };
                aom_write_symbol(w, k, cdf, BR_CDF_SIZE);
                if k < BR_CDF_SIZE - 1 {
                    break;
                }
                idx += BR_CDF_SIZE - 1;
            }
        }
        c -= 1;
    }
    let mut c_0: i32 = 0;
    while c_0 < eob as i32 {
        let v_0: tran_low_t = *tcoeff.offset(*scan.offset(c_0 as isize) as isize);
        let level_0: tran_low_t = abs(v_0 as i32) as tran_low_t;
        let sign: i32 = if v_0 < 0 as tran_low_t { 1 } else { 0 };
        if level_0 != 0 {
            if c_0 == 0 {
                let dc_sign_ctx: i32 = *entropy_ctx.offset(block as isize) as i32
                    >> DC_SIGN_CTX_SHIFT
                    & DC_SIGN_CTX_MASK;
                aom_write_symbol(
                    w,
                    sign,
                    ((*ec_ctx).dc_sign_cdf[plane_type as usize][dc_sign_ctx as usize]).as_mut_ptr(),
                    2,
                );
            } else {
                aom_write_bit(w, sign);
            }
            if level_0 > COEFF_BASE_RANGE as tran_low_t + NUM_BASE_LEVELS as tran_low_t {
                write_golomb(w, level_0 as i32 - COEFF_BASE_RANGE - 1 - NUM_BASE_LEVELS);
            }
        }
        c_0 += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_write_intra_coeffs_mb"
)]
pub unsafe extern "C-unwind" fn av1_write_intra_coeffs_mb(
    cm: *const AV1_COMMON,
    x: *mut MACROBLOCK,
    w: *mut aom_writer,
    bsize: BLOCK_SIZE,
) {
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let num_planes: i32 = av1_num_planes(cm) as i32;
    let mut block: [i32; 3] = [0; 3];
    let mut row: i32 = 0;
    let mut col: i32 = 0;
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
            b"upstream/aom/av1/encoder/encodetxb.c\0" as *const u8
                as *const core::ffi::c_char,
            447 as u32,
            (::core::mem::transmute::<
                [u8; 26],
                [core::ffi::c_char; 26],
            >(*b"av1_write_intra_coeffs_mb\0"))
                .as_ptr(),
        );
    } else {
    };
    let max_blocks_wide: i32 = max_block_wide(xd, bsize, 0) as i32;
    let max_blocks_high: i32 = max_block_high(xd, bsize, 0) as i32;
    let max_unit_bsize: BLOCK_SIZE = BLOCK_64X64;
    let mut mu_blocks_wide: i32 = mi_size_wide[max_unit_bsize as usize] as i32;
    let mut mu_blocks_high: i32 = mi_size_high[max_unit_bsize as usize] as i32;
    mu_blocks_wide = if max_blocks_wide < mu_blocks_wide {
        max_blocks_wide
    } else {
        mu_blocks_wide
    };
    mu_blocks_high = if max_blocks_high < mu_blocks_high {
        max_blocks_high
    } else {
        mu_blocks_high
    };
    row = 0;
    while row < max_blocks_high {
        col = 0;
        while col < max_blocks_wide {
            let mut plane: i32 = 0;
            while plane < num_planes {
                if plane != 0 && !(*xd).is_chroma_ref {
                    break;
                }
                let tx_size: TX_SIZE = av1_get_tx_size(plane, xd) as TX_SIZE;
                let stepr: i32 = tx_size_high_unit[tx_size as usize];
                let stepc: i32 = tx_size_wide_unit[tx_size as usize];
                let step: i32 = stepr * stepc;
                let pd: *const macroblockd_plane =
                    &raw mut *((*xd).plane).as_mut_ptr().offset(plane as isize)
                        as *mut macroblockd_plane;
                let unit_height: i32 = (if mu_blocks_high + row < max_blocks_high {
                    mu_blocks_high + row
                } else {
                    max_blocks_high
                }) + (1 << (*pd).subsampling_y >> 1)
                    >> (*pd).subsampling_y;
                let unit_width: i32 = (if mu_blocks_wide + col < max_blocks_wide {
                    mu_blocks_wide + col
                } else {
                    max_blocks_wide
                }) + (1 << (*pd).subsampling_x >> 1)
                    >> (*pd).subsampling_x;
                let mut blk_row: i32 = row >> (*pd).subsampling_y;
                while blk_row < unit_height {
                    let mut blk_col: i32 = col >> (*pd).subsampling_x;
                    while blk_col < unit_width {
                        av1_write_coeffs_txb(
                            cm,
                            x,
                            w,
                            blk_row,
                            blk_col,
                            plane,
                            block[plane as usize],
                            tx_size,
                        );
                        block[plane as usize] += step;
                        blk_col += stepc;
                    }
                    blk_row += stepr;
                }
                plane += 1;
            }
            col += mu_blocks_wide;
        }
        row += mu_blocks_high;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_get_txb_entropy_context"
)]
pub unsafe extern "C-unwind" fn av1_get_txb_entropy_context(
    qcoeff: *const tran_low_t,
    scan_order: *const SCAN_ORDER,
    eob: i32,
) -> u8 {
    let scan: *const i16 = (*scan_order).scan;
    let mut cul_level: i32 = 0;
    let mut c: i32 = 0;
    if eob == 0 {
        return 0 as u8;
    }
    c = 0;
    while c < eob {
        let v: i32 = *qcoeff.offset(*scan.offset(c as isize) as isize);
        if !(v == 0) {
            cul_level += abs(v as i32);
            if cul_level > COEFF_CONTEXT_MASK {
                break;
            }
        }
        c += 1;
    }
    cul_level = if ((1 << 3) - 1) < cul_level {
        (1 << 3) - 1
    } else {
        cul_level
    };
    set_dc_sign(&raw mut cul_level, *qcoeff.offset(0));
    return cul_level as u8;
}
unsafe extern "C-unwind" fn update_tx_type_count(
    cpi: *const AV1_COMP,
    cm: *const AV1_COMMON,
    xd: *mut MACROBLOCKD,
    blk_row: i32,
    blk_col: i32,
    plane: i32,
    tx_size: TX_SIZE,
    counts: *mut FRAME_COUNTS,
    allow_update_cdf: u8,
) {
    let mbmi: *mut MB_MODE_INFO = *((*xd).mi).offset(0);
    let is_inter: i32 = is_inter_block(mbmi);
    let reduced_tx_set_used: i32 = (*cm).features.reduced_tx_set_used as i32;
    let fc: *mut FRAME_CONTEXT = (*xd).tile_ctx;
    if plane > 0 {
        return;
    }
    let tx_type: TX_TYPE = av1_get_tx_type(
        xd,
        PLANE_TYPE_Y as i32 as PLANE_TYPE,
        blk_row,
        blk_col,
        tx_size,
        reduced_tx_set_used,
    ) as TX_TYPE;
    if is_inter != 0 {
        if (*cpi).oxcf.txfm_cfg.use_inter_dct_only {
            if cfg!(debug_assertions) as i32 != 0 && !(tx_type as i32 == DCT_DCT as i32) {
                crate::platform::ferrisma_assert_fail(
                    b"tx_type == DCT_DCT\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/encodetxb.c\0" as *const u8
                        as *const core::ffi::c_char,
                    522 as u32,
                    (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                        *b"update_tx_type_count\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
        }
    } else if (*cpi).oxcf.txfm_cfg.use_intra_dct_only {
        if cfg!(debug_assertions) as i32 != 0 && !(tx_type as i32 == DCT_DCT as i32) {
            crate::platform::ferrisma_assert_fail(
                b"tx_type == DCT_DCT\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/encodetxb.c\0" as *const u8 as *const core::ffi::c_char,
                526 as u32,
                (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                    *b"update_tx_type_count\0",
                ))
                .as_ptr(),
            );
        } else {
        };
    } else if (*cpi).oxcf.txfm_cfg.use_intra_default_tx_only {
        let default_type: TX_TYPE = get_default_tx_type(
            PLANE_TYPE_Y as i32 as PLANE_TYPE,
            xd,
            tx_size,
            (*cpi).use_screen_content_tools,
        ) as TX_TYPE;
        if cfg!(debug_assertions) as i32 != 0
            && !(tx_type as i32 == default_type as i32
                || (*cpi).sf.rt_sf.use_nonrd_pick_mode != 0
                || (*cpi).oxcf.mode as i32 == REALTIME as i32)
        {
            crate::platform::ferrisma_assert_fail(
                b"tx_type == default_type || cpi->sf.rt_sf.use_nonrd_pick_mode || cpi->oxcf.mode == REALTIME\0"
                    as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/encodetxb.c\0" as *const u8
                    as *const core::ffi::c_char,
                538 as u32,
                (::core::mem::transmute::<
                    [u8; 21],
                    [core::ffi::c_char; 21],
                >(*b"update_tx_type_count\0"))
                    .as_ptr(),
            );
        } else {
        };
    }
    if get_ext_tx_types(tx_size, is_inter, reduced_tx_set_used) > 1
        && (*cm).quant_params.base_qindex > 0
        && (*mbmi).skip_txfm == 0
        && segfeature_active(
            &(*cm).seg,
            (*mbmi).segment_id(),
            SEG_LVL_SKIP as i32 as SEG_LVL_FEATURES,
        ) == 0
    {
        let eset: i32 = get_ext_tx_set(tx_size, is_inter, reduced_tx_set_used) as i32;
        if eset > 0 {
            let tx_set_type: TxSetType =
                av1_get_ext_tx_set_type(tx_size, is_inter, reduced_tx_set_used) as TxSetType;
            if is_inter != 0 {
                if allow_update_cdf != 0 {
                    update_cdf(
                        ((*fc).inter_ext_tx_cdf[eset as usize]
                            [txsize_sqr_map[tx_size as usize] as usize])
                            .as_mut_ptr(),
                        av1_ext_tx_ind[tx_set_type as usize][tx_type as usize] as i8,
                        av1_num_ext_tx_set[tx_set_type as usize],
                    );
                }
            } else {
                let mut intra_dir: PREDICTION_MODE = 0;
                if (*mbmi).filter_intra_mode_info.use_filter_intra != 0 {
                    intra_dir = fimode_to_intradir
                        [(*mbmi).filter_intra_mode_info.filter_intra_mode as usize];
                } else {
                    intra_dir = (*mbmi).mode;
                }
                if allow_update_cdf != 0 {
                    update_cdf(
                        ((*fc).intra_ext_tx_cdf[eset as usize]
                            [txsize_sqr_map[tx_size as usize] as usize]
                            [intra_dir as usize])
                            .as_mut_ptr(),
                        av1_ext_tx_ind[tx_set_type as usize][tx_type as usize] as i8,
                        av1_num_ext_tx_set[tx_set_type as usize],
                    );
                }
            }
        }
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_update_and_record_txb_context"
)]
pub unsafe extern "C-unwind" fn av1_update_and_record_txb_context(
    plane: i32,
    block: i32,
    blk_row: i32,
    blk_col: i32,
    plane_bsize: BLOCK_SIZE,
    tx_size: TX_SIZE,
    arg: *mut core::ffi::c_void,
) {
    let args: *mut tokenize_b_args = arg as *mut tokenize_b_args;
    let cpi: *const AV1_COMP = (*args).cpi as *const AV1_COMP;
    let cm: *const AV1_COMMON = &(*cpi).common;
    let td: *mut ThreadData = (*args).td as *mut ThreadData;
    let x: *mut MACROBLOCK = &raw mut (*td).mb;
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let p: *mut macroblock_plane =
        &raw mut *((*x).plane).as_mut_ptr().offset(plane as isize) as *mut macroblock_plane;
    let pd: *mut macroblockd_plane =
        &raw mut *((*xd).plane).as_mut_ptr().offset(plane as isize) as *mut macroblockd_plane;
    let eob: i32 = *((*p).eobs).offset(block as isize) as i32;
    let block_offset: i32 = block << 4;
    let qcoeff: *mut tran_low_t = ((*p).qcoeff).offset(block_offset as isize);
    let plane_type: PLANE_TYPE = (*pd).plane_type;
    let tx_type: TX_TYPE = av1_get_tx_type(
        xd,
        plane_type,
        blk_row,
        blk_col,
        tx_size,
        (*cm).features.reduced_tx_set_used as i32,
    ) as TX_TYPE;
    let scan_order: *const SCAN_ORDER = get_scan(tx_size, tx_type) as *const SCAN_ORDER;
    let mut tcoeff: *mut tran_low_t = 0 as *mut tran_low_t;
    if cfg!(debug_assertions) as i32 != 0 && !((*args).dry_run as i32 != DRY_RUN_COSTCOEFFS as i32)
    {
        crate::platform::ferrisma_assert_fail(
            b"args->dry_run != DRY_RUN_COSTCOEFFS\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encodetxb.c\0" as *const u8 as *const core::ffi::c_char,
            601 as u32,
            (::core::mem::transmute::<[u8; 34], [core::ffi::c_char; 34]>(
                *b"av1_update_and_record_txb_context\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if (*args).dry_run as i32 == OUTPUT_ENABLED as i32 {
        let mbmi: *mut MB_MODE_INFO = *((*xd).mi).offset(0);
        let mut txb_ctx: TXB_CTX = txb_ctx {
            txb_skip_ctx: 0,
            dc_sign_ctx: 0,
        };
        get_txb_ctx(
            plane_bsize,
            tx_size,
            plane,
            ((*pd).above_entropy_context).offset(blk_col as isize),
            ((*pd).left_entropy_context).offset(blk_row as isize),
            &raw mut txb_ctx,
        );
        let bhl: i32 = get_txb_bhl(tx_size) as i32;
        let width: i32 = get_txb_wide(tx_size) as i32;
        let height: i32 = get_txb_high(tx_size) as i32;
        let allow_update_cdf: u8 = (*args).allow_update_cdf;
        let txsize_ctx: TX_SIZE = get_txsize_entropy_ctx(tx_size) as TX_SIZE;
        let ec_ctx: *mut FRAME_CONTEXT = (*xd).tile_ctx;
        if allow_update_cdf != 0 {
            update_cdf(
                ((*ec_ctx).txb_skip_cdf[txsize_ctx as usize][txb_ctx.txb_skip_ctx as usize])
                    .as_mut_ptr(),
                (eob == 0) as i32 as i8,
                2,
            );
        }
        let cb_coef_buff: *mut CB_COEFF_BUFFER = (*x).cb_coef_buff;
        let txb_offset: i32 = (*(*x).mbmi_ext_frame).cb_offset[plane_type as usize] as i32
            / (TX_SIZE_W_MIN * TX_SIZE_H_MIN);
        let eob_txb: *mut u16 = ((*cb_coef_buff).eobs[plane as usize]).offset(txb_offset as isize);
        let entropy_ctx: *mut u8 =
            ((*cb_coef_buff).entropy_ctx[plane as usize]).offset(txb_offset as isize);
        *entropy_ctx.offset(block as isize) = txb_ctx.txb_skip_ctx as u8;
        *eob_txb.offset(block as isize) = eob as u16;
        if eob == 0 {
            av1_set_entropy_contexts(xd, pd, plane, plane_bsize, tx_size, 0, blk_col, blk_row);
            return;
        }
        let segment_id: i32 = (*mbmi).segment_id() as i32;
        let seg_eob: i32 = av1_get_tx_eob(&(*cpi).common.seg, segment_id, tx_size) as i32;
        let tcoeff_txb: *mut tran_low_t = ((*cb_coef_buff).tcoeff[plane as usize])
            .offset((*(*x).mbmi_ext_frame).cb_offset[plane_type as usize] as i32 as isize);
        tcoeff = tcoeff_txb.offset(block_offset as isize);
        memcpy(
            tcoeff as *mut core::ffi::c_void,
            qcoeff as *const core::ffi::c_void,
            (::core::mem::size_of::<tran_low_t>() as usize).wrapping_mul(seg_eob as usize),
        );
        let mut levels_buf = core::mem::MaybeUninit::<[u8; 1312]>::uninit();
        let levels: *mut u8 = set_levels(levels_buf.as_mut_ptr() as *mut u8, height) as *mut u8;
        av1_txb_init_levels.expect("non-null function pointer")(tcoeff, width, height, levels);
        update_tx_type_count(
            cpi,
            cm,
            xd,
            blk_row,
            blk_col,
            plane,
            tx_size,
            (*td).counts,
            allow_update_cdf,
        );
        let tx_class: TX_CLASS = tx_type_to_class[tx_type as usize];
        let scan: *const i16 = (*scan_order).scan;
        (*td).rd_counts.tx_type_used[tx_size as usize][tx_type as usize] += 1;
        update_eob_context(eob, tx_size, tx_class, plane_type, ec_ctx, allow_update_cdf);
        let mut coeff_contexts =
            crate::platform::Aligned16(core::mem::MaybeUninit::<[i8; 4096]>::uninit());
        av1_get_nz_map_contexts.expect("non-null function pointer")(
            levels,
            scan,
            eob,
            tx_size,
            tx_class,
            coeff_contexts.0.as_mut_ptr() as *mut i8,
        );
        let mut c: i32 = eob - 1;
        while c >= 0 {
            let pos: i32 = *scan.offset(c as isize) as i32;
            let coeff_ctx: i32 =
                *(coeff_contexts.0.as_ptr() as *const i8).offset(pos as isize) as i32;
            let v: tran_low_t = *qcoeff.offset(pos as isize);
            let level: tran_low_t = abs(v as i32) as tran_low_t;
            if (*cpi).mt_info.pack_bs_mt_enabled {
                (*td).abs_sum_level = ((*td).abs_sum_level).wrapping_add(level as u64);
            }
            if allow_update_cdf != 0 {
                if c == eob - 1 {
                    if cfg!(debug_assertions) as i32 != 0 && !(coeff_ctx < 4) {
                        crate::platform::ferrisma_assert_fail(
                            b"coeff_ctx < 4\0" as *const u8 as *const core::ffi::c_char,
                            b"upstream/aom/av1/encoder/encodetxb.c\0" as *const u8
                                as *const core::ffi::c_char,
                            679 as u32,
                            (::core::mem::transmute::<[u8; 34], [core::ffi::c_char; 34]>(
                                *b"av1_update_and_record_txb_context\0",
                            ))
                            .as_ptr(),
                        );
                    } else {
                    };
                    update_cdf(
                        ((*ec_ctx).coeff_base_eob_cdf[txsize_ctx as usize][plane_type as usize]
                            [coeff_ctx as usize])
                            .as_mut_ptr(),
                        ((if level < 3 as tran_low_t {
                            level
                        } else {
                            3 as tran_low_t
                        }) - 1 as tran_low_t) as i8,
                        3,
                    );
                } else {
                    update_cdf(
                        ((*ec_ctx).coeff_base_cdf[txsize_ctx as usize][plane_type as usize]
                            [coeff_ctx as usize])
                            .as_mut_ptr(),
                        (if level < 3 as tran_low_t {
                            level
                        } else {
                            3 as tran_low_t
                        }) as i8,
                        4,
                    );
                }
            }
            if c == eob - 1 {
                if cfg!(debug_assertions) as i32 != 0 && !(coeff_ctx < 4) {
                    crate::platform::ferrisma_assert_fail(
                        b"coeff_ctx < 4\0" as *const u8 as *const core::ffi::c_char,
                        b"upstream/aom/av1/encoder/encodetxb.c\0" as *const u8
                            as *const core::ffi::c_char,
                        689 as u32,
                        (::core::mem::transmute::<[u8; 34], [core::ffi::c_char; 34]>(
                            *b"av1_update_and_record_txb_context\0",
                        ))
                        .as_ptr(),
                    );
                } else {
                };
            }
            if level > NUM_BASE_LEVELS as tran_low_t {
                let base_range: i32 = level as i32 - 1 - NUM_BASE_LEVELS;
                let br_ctx: i32 = get_br_ctx(levels, pos, bhl, tx_class) as i32;
                let mut idx: i32 = 0;
                while idx < COEFF_BASE_RANGE {
                    let k: i32 = if base_range - idx < 4 - 1 {
                        base_range - idx
                    } else {
                        4 - 1
                    };
                    if allow_update_cdf != 0 {
                        update_cdf(
                            ((*ec_ctx).coeff_br_cdf[(if (txsize_ctx as i32) < TX_32X32 as i32 {
                                txsize_ctx as i32
                            } else {
                                TX_32X32 as i32
                            }) as usize][plane_type as usize][br_ctx as usize])
                                .as_mut_ptr(),
                            k as i8,
                            BR_CDF_SIZE,
                        );
                    }
                    let mut lps: i32 = 0;
                    while lps < BR_CDF_SIZE - 1 {
                        if lps == k {
                            break;
                        }
                        lps += 1;
                    }
                    if k < BR_CDF_SIZE - 1 {
                        break;
                    }
                    idx += BR_CDF_SIZE - 1;
                }
            }
            c -= 1;
        }
        if *tcoeff.offset(0) != 0 as tran_low_t {
            let dc_sign: i32 = if *tcoeff.offset(0) < 0 as tran_low_t {
                1
            } else {
                0
            };
            let dc_sign_ctx: i32 = txb_ctx.dc_sign_ctx;
            if allow_update_cdf != 0 {
                update_cdf(
                    ((*ec_ctx).dc_sign_cdf[plane_type as usize][dc_sign_ctx as usize]).as_mut_ptr(),
                    dc_sign as i8,
                    2,
                );
            }
            let fresh9 = &raw mut *entropy_ctx.offset(block as isize);
            *fresh9 = (*fresh9 as i32 | dc_sign_ctx << DC_SIGN_CTX_SHIFT) as u8;
        }
    } else {
        tcoeff = qcoeff;
    }
    let cul_level: u8 = av1_get_txb_entropy_context(tcoeff, scan_order, eob) as u8;
    av1_set_entropy_contexts(
        xd,
        pd,
        plane,
        plane_bsize,
        tx_size,
        cul_level as i32,
        blk_col,
        blk_row,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_record_txb_context"
)]
pub unsafe extern "C-unwind" fn av1_record_txb_context(
    plane: i32,
    block: i32,
    blk_row: i32,
    blk_col: i32,
    plane_bsize: BLOCK_SIZE,
    tx_size: TX_SIZE,
    arg: *mut core::ffi::c_void,
) {
    let args: *mut tokenize_b_args = arg as *mut tokenize_b_args;
    let cpi: *const AV1_COMP = (*args).cpi as *const AV1_COMP;
    let cm: *const AV1_COMMON = &(*cpi).common;
    let td: *mut ThreadData = (*args).td as *mut ThreadData;
    let x: *mut MACROBLOCK = &raw mut (*td).mb;
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let p: *mut macroblock_plane =
        &raw mut *((*x).plane).as_mut_ptr().offset(plane as isize) as *mut macroblock_plane;
    let pd: *mut macroblockd_plane =
        &raw mut *((*xd).plane).as_mut_ptr().offset(plane as isize) as *mut macroblockd_plane;
    let eob: i32 = *((*p).eobs).offset(block as isize) as i32;
    let block_offset: i32 = block << 4;
    let qcoeff: *mut tran_low_t = ((*p).qcoeff).offset(block_offset as isize);
    let plane_type: PLANE_TYPE = (*pd).plane_type;
    let tx_type: TX_TYPE = av1_get_tx_type(
        xd,
        plane_type,
        blk_row,
        blk_col,
        tx_size,
        (*cm).features.reduced_tx_set_used as i32,
    ) as TX_TYPE;
    let scan_order: *const SCAN_ORDER = get_scan(tx_size, tx_type) as *const SCAN_ORDER;
    let mut tcoeff: *mut tran_low_t = 0 as *mut tran_low_t;
    if cfg!(debug_assertions) as i32 != 0 && !((*args).dry_run as i32 != DRY_RUN_COSTCOEFFS as i32)
    {
        crate::platform::ferrisma_assert_fail(
            b"args->dry_run != DRY_RUN_COSTCOEFFS\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encodetxb.c\0" as *const u8 as *const core::ffi::c_char,
            763 as u32,
            (::core::mem::transmute::<[u8; 23], [core::ffi::c_char; 23]>(
                *b"av1_record_txb_context\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if (*args).dry_run as i32 == OUTPUT_ENABLED as i32 {
        let mbmi: *mut MB_MODE_INFO = *((*xd).mi).offset(0);
        let mut txb_ctx: TXB_CTX = txb_ctx {
            txb_skip_ctx: 0,
            dc_sign_ctx: 0,
        };
        get_txb_ctx(
            plane_bsize,
            tx_size,
            plane,
            ((*pd).above_entropy_context).offset(blk_col as isize),
            ((*pd).left_entropy_context).offset(blk_row as isize),
            &raw mut txb_ctx,
        );
        let cb_coef_buff: *mut CB_COEFF_BUFFER = (*x).cb_coef_buff;
        let txb_offset: i32 = (*(*x).mbmi_ext_frame).cb_offset[plane_type as usize] as i32
            / (TX_SIZE_W_MIN * TX_SIZE_H_MIN);
        let eob_txb: *mut u16 = ((*cb_coef_buff).eobs[plane as usize]).offset(txb_offset as isize);
        let entropy_ctx: *mut u8 =
            ((*cb_coef_buff).entropy_ctx[plane as usize]).offset(txb_offset as isize);
        *entropy_ctx.offset(block as isize) = txb_ctx.txb_skip_ctx as u8;
        *eob_txb.offset(block as isize) = eob as u16;
        if eob == 0 {
            av1_set_entropy_contexts(xd, pd, plane, plane_bsize, tx_size, 0, blk_col, blk_row);
            return;
        }
        let segment_id: i32 = (*mbmi).segment_id() as i32;
        let seg_eob: i32 = av1_get_tx_eob(&(*cpi).common.seg, segment_id, tx_size) as i32;
        let tcoeff_txb: *mut tran_low_t = ((*cb_coef_buff).tcoeff[plane as usize])
            .offset((*(*x).mbmi_ext_frame).cb_offset[plane_type as usize] as i32 as isize);
        tcoeff = tcoeff_txb.offset(block_offset as isize);
        memcpy(
            tcoeff as *mut core::ffi::c_void,
            qcoeff as *const core::ffi::c_void,
            (::core::mem::size_of::<tran_low_t>() as usize).wrapping_mul(seg_eob as usize),
        );
        let do_coeff_scan: bool = (*cpi).mt_info.pack_bs_mt_enabled;
        let scan: *const i16 = (*scan_order).scan;
        (*td).rd_counts.tx_type_used[tx_size as usize][tx_type as usize] += 1;
        let mut c: i32 = eob - 1;
        while c >= 0 && do_coeff_scan as i32 != 0 {
            let pos: i32 = *scan.offset(c as isize) as i32;
            let v: tran_low_t = *qcoeff.offset(pos as isize);
            let level: tran_low_t = abs(v as i32) as tran_low_t;
            if (*cpi).mt_info.pack_bs_mt_enabled {
                (*td).abs_sum_level = ((*td).abs_sum_level).wrapping_add(level as u64);
            }
            c -= 1;
        }
        if *tcoeff.offset(0) != 0 as tran_low_t {
            let dc_sign_ctx: i32 = txb_ctx.dc_sign_ctx;
            let fresh8 = &raw mut *entropy_ctx.offset(block as isize);
            *fresh8 = (*fresh8 as i32 | dc_sign_ctx << DC_SIGN_CTX_SHIFT) as u8;
        }
    } else {
        tcoeff = qcoeff;
    }
    let cul_level: u8 = av1_get_txb_entropy_context(tcoeff, scan_order, eob) as u8;
    av1_set_entropy_contexts(
        xd,
        pd,
        plane,
        plane_bsize,
        tx_size,
        cul_level as i32,
        blk_col,
        blk_row,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_update_intra_mb_txb_context"
)]
pub unsafe extern "C-unwind" fn av1_update_intra_mb_txb_context(
    cpi: *const AV1_COMP,
    td: *mut ThreadData,
    dry_run: RUN_TYPE,
    bsize: BLOCK_SIZE,
    allow_update_cdf: u8,
) {
    let cm: *const AV1_COMMON = &(*cpi).common;
    let num_planes: i32 = av1_num_planes(cm) as i32;
    let x: *mut MACROBLOCK = &raw mut (*td).mb;
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let mbmi: *mut MB_MODE_INFO = *((*xd).mi).offset(0);
    let mut arg: tokenize_b_args = {
        let init = tokenize_b_args {
            cpi: cpi as *const AV1_COMP,
            td: td as *mut ThreadData,
            this_rate: 0,
            allow_update_cdf: allow_update_cdf,
            dry_run: dry_run,
        };
        init
    };
    if (*mbmi).skip_txfm != 0 {
        av1_reset_entropy_context(xd, bsize, num_planes);
        return;
    }
    let visit: foreach_transformed_block_visitor = if allow_update_cdf as i32 != 0 {
        Some(
            av1_update_and_record_txb_context
                as unsafe extern "C-unwind" fn(
                    i32,
                    i32,
                    i32,
                    i32,
                    BLOCK_SIZE,
                    TX_SIZE,
                    *mut core::ffi::c_void,
                ) -> (),
        )
    } else {
        Some(
            av1_record_txb_context
                as unsafe extern "C-unwind" fn(
                    i32,
                    i32,
                    i32,
                    i32,
                    BLOCK_SIZE,
                    TX_SIZE,
                    *mut core::ffi::c_void,
                ) -> (),
        )
    };
    let mut plane: i32 = 0;
    while plane < num_planes {
        if plane != 0 && !(*xd).is_chroma_ref {
            break;
        }
        let pd: *const macroblockd_plane =
            &raw mut *((*xd).plane).as_mut_ptr().offset(plane as isize) as *mut macroblockd_plane;
        let ss_x: i32 = (*pd).subsampling_x;
        let ss_y: i32 = (*pd).subsampling_y;
        let plane_bsize: BLOCK_SIZE = get_plane_block_size(bsize, ss_x, ss_y) as BLOCK_SIZE;
        av1_foreach_transformed_block_in_plane(
            xd,
            plane_bsize,
            plane,
            visit,
            &raw mut arg as *mut tokenize_b_args as *mut core::ffi::c_void,
        );
        plane += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_get_cb_coeff_buffer"
)]
pub unsafe extern "C-unwind" fn av1_get_cb_coeff_buffer(
    cpi: *const AV1_COMP,
    mi_row: i32,
    mi_col: i32,
) -> *mut CB_COEFF_BUFFER {
    let cm: *const AV1_COMMON = &(*cpi).common;
    let mib_size_log2: i32 = (*(*cm).seq_params).mib_size_log2;
    let mut mi_cols: i32 = (*cm).mi_params.mi_cols;
    if (*cpi).oxcf.frm_dim_cfg.forced_max_frame_width != 0 {
        mi_cols = size_in_mi((*cpi).oxcf.frm_dim_cfg.forced_max_frame_width);
    }
    let stride: i32 =
        mi_cols + (1 << (*(*cm).seq_params).mib_size_log2) - 1 >> (*(*cm).seq_params).mib_size_log2;
    let offset: i32 = (mi_row >> mib_size_log2) * stride + (mi_col >> mib_size_log2);
    return ((*cpi).coeff_buffer_base).offset(offset as isize);
}
