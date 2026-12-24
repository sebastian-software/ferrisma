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

// Ported from upstream/aom/av1/common/blockd.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::av1::common::common_data::{
    av1_ss_size_lookup, block_size_high, block_size_wide, mi_size_high, mi_size_wide,
    tx_size_high_unit, tx_size_wide_unit,
};
use crate::types::*;
use libc::memset;

#[inline]
pub(crate) unsafe extern "C-unwind" fn is_intrabc_block(mbmi: *const MB_MODE_INFO) -> i32 {
    return (*mbmi).use_intrabc() as i32;
}
#[inline]
pub(crate) unsafe extern "C-unwind" fn is_inter_block(mbmi: *const MB_MODE_INFO) -> i32 {
    return (is_intrabc_block(mbmi) != 0 || (*mbmi).ref_frame[0] as i32 > INTRA_FRAME as i32)
        as i32;
}
#[inline]
pub(crate) unsafe extern "C-unwind" fn get_plane_block_size(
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
extern "C-unwind" fn get_plane_type(plane: i32) -> PLANE_TYPE {
    return (if plane == 0 {
        PLANE_TYPE_Y as i32
    } else {
        PLANE_TYPE_UV as i32
    }) as PLANE_TYPE;
}
#[inline]
unsafe extern "C-unwind" fn set_default_sgrproj(sgrproj_info: *mut SgrprojInfo) {
    (*sgrproj_info).xqd[0] = (SGRPROJ_PRJ_MIN0 + SGRPROJ_PRJ_MAX0) / 2;
    (*sgrproj_info).xqd[1] = (SGRPROJ_PRJ_MIN1 + SGRPROJ_PRJ_MAX1) / 2;
}
#[inline]
unsafe extern "C-unwind" fn set_default_wiener(wiener_info: *mut WienerInfo) {
    (*wiener_info).hfilter[0] = WIENER_FILT_TAP0_MIDV as i16;
    (*wiener_info).vfilter[0] = (*wiener_info).hfilter[0];
    (*wiener_info).hfilter[1] = WIENER_FILT_TAP1_MIDV as i16;
    (*wiener_info).vfilter[1] = (*wiener_info).hfilter[1];
    (*wiener_info).hfilter[2] = WIENER_FILT_TAP2_MIDV as i16;
    (*wiener_info).vfilter[2] = (*wiener_info).hfilter[2];
    (*wiener_info).hfilter[WIENER_HALFWIN as usize] =
        (-2 * (WIENER_FILT_TAP2_MIDV + WIENER_FILT_TAP1_MIDV + WIENER_FILT_TAP0_MIDV)) as i16;
    (*wiener_info).vfilter[WIENER_HALFWIN as usize] =
        (*wiener_info).hfilter[WIENER_HALFWIN as usize];
    (*wiener_info).hfilter[4] = WIENER_FILT_TAP2_MIDV as i16;
    (*wiener_info).vfilter[4] = (*wiener_info).hfilter[4];
    (*wiener_info).hfilter[5] = WIENER_FILT_TAP1_MIDV as i16;
    (*wiener_info).vfilter[5] = (*wiener_info).hfilter[5];
    (*wiener_info).hfilter[6] = WIENER_FILT_TAP0_MIDV as i16;
    (*wiener_info).vfilter[6] = (*wiener_info).hfilter[6];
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
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_left_block_mode")]
pub unsafe extern "C-unwind" fn av1_left_block_mode(
    left_mi: *const MB_MODE_INFO,
) -> PREDICTION_MODE {
    if left_mi.is_null() {
        return DC_PRED as i32 as PREDICTION_MODE;
    }
    if cfg!(debug_assertions) as i32 != 0
        && !(is_inter_block(left_mi) == 0 || is_intrabc_block(left_mi) != 0)
    {
        crate::platform::ferrisma_assert_fail(
            b"!is_inter_block(left_mi) || is_intrabc_block(left_mi)\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/common/blockd.c\0" as *const u8 as *const core::ffi::c_char,
            19 as u32,
            (::core::mem::transmute::<[u8; 20], [core::ffi::c_char; 20]>(
                *b"av1_left_block_mode\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    return (*left_mi).mode;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_above_block_mode")]
pub unsafe extern "C-unwind" fn av1_above_block_mode(
    above_mi: *const MB_MODE_INFO,
) -> PREDICTION_MODE {
    if above_mi.is_null() {
        return DC_PRED as i32 as PREDICTION_MODE;
    }
    if cfg!(debug_assertions) as i32 != 0
        && !(is_inter_block(above_mi) == 0 || is_intrabc_block(above_mi) != 0)
    {
        crate::platform::ferrisma_assert_fail(
            b"!is_inter_block(above_mi) || is_intrabc_block(above_mi)\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/common/blockd.c\0" as *const u8 as *const core::ffi::c_char,
            25 as u32,
            (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                *b"av1_above_block_mode\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    return (*above_mi).mode;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_set_entropy_contexts"
)]
pub unsafe extern "C-unwind" fn av1_set_entropy_contexts(
    xd: *const MACROBLOCKD,
    pd: *mut macroblockd_plane,
    plane: i32,
    plane_bsize: BLOCK_SIZE,
    tx_size: TX_SIZE,
    has_eob: i32,
    aoff: i32,
    loff: i32,
) {
    let a: *mut ENTROPY_CONTEXT = ((*pd).above_entropy_context).offset(aoff as isize);
    let l: *mut ENTROPY_CONTEXT = ((*pd).left_entropy_context).offset(loff as isize);
    let txs_wide: i32 = tx_size_wide_unit[tx_size as usize];
    let txs_high: i32 = tx_size_high_unit[tx_size as usize];
    if has_eob != 0 && (*xd).mb_to_right_edge < 0 {
        let blocks_wide: i32 = max_block_wide(xd, plane_bsize, plane) as i32;
        let above_contexts: i32 = if txs_wide < blocks_wide - aoff {
            txs_wide
        } else {
            blocks_wide - aoff
        };
        memset(
            a as *mut core::ffi::c_void,
            has_eob,
            (::core::mem::size_of::<ENTROPY_CONTEXT>() as usize)
                .wrapping_mul(above_contexts as usize),
        );
        memset(
            a.offset(above_contexts as isize) as *mut core::ffi::c_void,
            0,
            (::core::mem::size_of::<ENTROPY_CONTEXT>() as usize)
                .wrapping_mul((txs_wide - above_contexts) as usize),
        );
    } else {
        memset(
            a as *mut core::ffi::c_void,
            has_eob,
            (::core::mem::size_of::<ENTROPY_CONTEXT>() as usize).wrapping_mul(txs_wide as usize),
        );
    }
    if has_eob != 0 && (*xd).mb_to_bottom_edge < 0 {
        let blocks_high: i32 = max_block_high(xd, plane_bsize, plane) as i32;
        let left_contexts: i32 = if txs_high < blocks_high - loff {
            txs_high
        } else {
            blocks_high - loff
        };
        memset(
            l as *mut core::ffi::c_void,
            has_eob,
            (::core::mem::size_of::<ENTROPY_CONTEXT>() as usize)
                .wrapping_mul(left_contexts as usize),
        );
        memset(
            l.offset(left_contexts as isize) as *mut core::ffi::c_void,
            0,
            (::core::mem::size_of::<ENTROPY_CONTEXT>() as usize)
                .wrapping_mul((txs_high - left_contexts) as usize),
        );
    } else {
        memset(
            l as *mut core::ffi::c_void,
            has_eob,
            (::core::mem::size_of::<ENTROPY_CONTEXT>() as usize).wrapping_mul(txs_high as usize),
        );
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_reset_entropy_context"
)]
pub unsafe extern "C-unwind" fn av1_reset_entropy_context(
    xd: *mut MACROBLOCKD,
    bsize: BLOCK_SIZE,
    num_planes: i32,
) {
    if cfg!(debug_assertions) as i32 != 0 && !((bsize as i32) < BLOCK_SIZES_ALL as i32) {
        crate::platform::ferrisma_assert_fail(
            b"bsize < BLOCK_SIZES_ALL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/blockd.c\0" as *const u8 as *const core::ffi::c_char,
            60 as u32,
            (::core::mem::transmute::<[u8; 26], [core::ffi::c_char; 26]>(
                *b"av1_reset_entropy_context\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let nplanes: i32 = 1 + (num_planes - 1) * (*xd).is_chroma_ref as i32;
    let mut i: i32 = 0;
    while i < nplanes {
        let pd: *mut macroblockd_plane =
            &raw mut *((*xd).plane).as_mut_ptr().offset(i as isize) as *mut macroblockd_plane;
        let plane_bsize: BLOCK_SIZE =
            get_plane_block_size(bsize, (*pd).subsampling_x, (*pd).subsampling_y) as BLOCK_SIZE;
        let txs_wide: i32 = mi_size_wide[plane_bsize as usize] as i32;
        let txs_high: i32 = mi_size_high[plane_bsize as usize] as i32;
        memset(
            (*pd).above_entropy_context as *mut core::ffi::c_void,
            0,
            (::core::mem::size_of::<ENTROPY_CONTEXT>() as usize).wrapping_mul(txs_wide as usize),
        );
        memset(
            (*pd).left_entropy_context as *mut core::ffi::c_void,
            0,
            (::core::mem::size_of::<ENTROPY_CONTEXT>() as usize).wrapping_mul(txs_high as usize),
        );
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_reset_loop_filter_delta"
)]
pub unsafe extern "C-unwind" fn av1_reset_loop_filter_delta(xd: *mut MACROBLOCKD, num_planes: i32) {
    (*xd).delta_lf_from_base = 0 as i8;
    let frame_lf_count: i32 = if num_planes > 1 {
        FRAME_LF_COUNT
    } else {
        FRAME_LF_COUNT - 2
    };
    let mut lf_id: i32 = 0;
    while lf_id < frame_lf_count {
        (*xd).delta_lf[lf_id as usize] = 0 as i8;
        lf_id += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_reset_loop_restoration"
)]
pub unsafe extern "C-unwind" fn av1_reset_loop_restoration(xd: *mut MACROBLOCKD, num_planes: i32) {
    let mut p: i32 = 0;
    while p < num_planes {
        set_default_wiener(((*xd).wiener_info).as_mut_ptr().offset(p as isize));
        set_default_sgrproj(((*xd).sgrproj_info).as_mut_ptr().offset(p as isize));
        p += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_setup_block_planes"
)]
pub unsafe extern "C-unwind" fn av1_setup_block_planes(
    xd: *mut MACROBLOCKD,
    ss_x: i32,
    ss_y: i32,
    num_planes: i32,
) {
    let mut i: i32 = 0;
    i = 0;
    while i < num_planes {
        (*xd).plane[i as usize].plane_type = get_plane_type(i);
        (*xd).plane[i as usize].subsampling_x = if i != 0 { ss_x } else { 0 };
        (*xd).plane[i as usize].subsampling_y = if i != 0 { ss_y } else { 0 };
        i += 1;
    }
    i = num_planes;
    while i < MAX_MB_PLANE {
        (*xd).plane[i as usize].subsampling_x = 1;
        (*xd).plane[i as usize].subsampling_y = 1;
        i += 1;
    }
}

pub(crate) static av1_ext_tx_set_lookup: [[TxSetType; 2]; 2] = [
    [
        EXT_TX_SET_DTT4_IDTX_1DDCT as i32 as TxSetType,
        EXT_TX_SET_DTT4_IDTX as i32 as TxSetType,
    ],
    [
        EXT_TX_SET_ALL16 as i32 as TxSetType,
        EXT_TX_SET_DTT9_IDTX_1DDCT as i32 as TxSetType,
    ],
];

pub(crate) static av1_ext_tx_used: [[i32; 16]; 6] = [
    [1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    [1, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0],
    [1, 1, 1, 1, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0],
    [1, 1, 1, 1, 0, 0, 0, 0, 0, 1, 1, 1, 0, 0, 0, 0],
    [1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0],
    [1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1],
];

pub(crate) static av1_num_ext_tx_set: [i32; 6] = [1, 2, 5, 7, 12, 16];

pub(crate) static ext_tx_set_index: [[i32; 6]; 2] = [[0, -1, 2, 1, -1, -1], [0, 3, -1, -1, 2, 1]];

pub(crate) static fimode_to_intradir: [PREDICTION_MODE; 5] = [
    DC_PRED as i32 as PREDICTION_MODE,
    V_PRED as i32 as PREDICTION_MODE,
    H_PRED as i32 as PREDICTION_MODE,
    D157_PRED as i32 as PREDICTION_MODE,
    DC_PRED as i32 as PREDICTION_MODE,
];

pub(crate) static max_neighbor_obmc: [i32; 6] = [0, 1, 2, 3, 4, 4];
