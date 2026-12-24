/*
 * Copyright (c) 2022, Alliance for Open Media. All rights reserved.
 *
 * This source code is subject to the terms of the BSD 2 Clause License and
 * the Alliance for Open Media Patent License 1.0. If the BSD 2 Clause License
 * was not distributed with this source code in the LICENSE file, you can
 * obtain it at www.aomedia.org/license/software. If the Alliance for Open
 * Media Patent License 1.0 was not distributed with this source code in the
 * PATENTS file, you can obtain it at www.aomedia.org/license/patent.
 */

// Ported from upstream/aom/av1/common/av1_common_int.h: the functions and tables that more than one module uses.

use crate::aom::aom_codec::aom_internal_error;
use crate::aom_dsp::flow_estimation::corner_detect::av1_invalidate_corner_list;
use crate::aom_dsp::pyramid::aom_invalidate_pyramid;
use crate::aom_mem::aom_mem::{aom_calloc, aom_free};
use crate::av1::common::blockd::{
    av1_above_block_mode, av1_left_block_mode, get_partition_subsize,
};
use crate::av1::common::common_data::{
    block_size_high, block_size_wide, intra_mode_context, mi_size_high, mi_size_high_log2,
    mi_size_wide, mi_size_wide_log2, partition_context_lookup, tx_size_high, tx_size_wide,
    txsize_sqr_up_map, txsize_to_bsize,
};
use crate::types::*;
use libc::memset;

#[inline]
pub(crate) unsafe extern "C-unwind" fn assign_cur_frame_new_fb(
    cm: *mut AV1_COMMON,
) -> *mut RefCntBuffer {
    if !((*cm).cur_frame).is_null() {
        (*(*cm).cur_frame).ref_count -= 1;
        (*cm).cur_frame = 0 as *mut RefCntBuffer;
    }
    let new_fb_idx: i32 = get_free_fb(cm) as i32;
    if new_fb_idx == INVALID_IDX {
        return 0 as *mut RefCntBuffer;
    }
    (*cm).cur_frame = &raw mut *((*(*cm).buffer_pool).frame_bufs).offset(new_fb_idx as isize)
        as *mut RefCntBuffer;
    aom_invalidate_pyramid((*(*cm).cur_frame).buf.y_pyramid as *mut ImagePyramid);
    av1_invalidate_corner_list((*(*cm).cur_frame).buf.corners as *mut CornerList);
    memset(
        &raw mut (*(*cm).cur_frame).interp_filter_selected as *mut [i32; 4]
            as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<[i32; 4]>() as usize,
    );
    return (*cm).cur_frame;
}

#[inline]
pub(crate) unsafe extern "C-unwind" fn assign_frame_buffer_p(
    lhs_ptr: *mut *mut RefCntBuffer,
    rhs_ptr: *mut RefCntBuffer,
) {
    let old_ptr: *mut RefCntBuffer = *lhs_ptr;
    if !old_ptr.is_null() {
        if cfg!(debug_assertions) as i32 != 0 && !((*old_ptr).ref_count > 0) {
            crate::platform::ferrisma_assert_fail(
                b"old_ptr->ref_count > 0\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/common/av1_common_int.h\0" as *const u8
                    as *const core::ffi::c_char,
                1166 as u32,
                (::core::mem::transmute::<[u8; 22], [core::ffi::c_char; 22]>(
                    *b"assign_frame_buffer_p\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        (*old_ptr).ref_count -= 1;
    }
    *lhs_ptr = rhs_ptr;
    (*rhs_ptr).ref_count += 1;
}

#[inline]
pub(crate) unsafe extern "C-unwind" fn av1_init_above_context(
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
pub(crate) unsafe extern "C-unwind" fn av1_num_planes(cm: *const AV1_COMMON) -> i32 {
    return if (*(*cm).seq_params).monochrome as i32 != 0 {
        1
    } else {
        MAX_MB_PLANE
    };
}

#[inline]
pub(crate) unsafe extern "C-unwind" fn av1_zero_left_context(xd: *mut MACROBLOCKD) {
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
pub(crate) extern "C-unwind" fn calc_mi_size(len: i32) -> i32 {
    return len + ((1 << 7 - 2) - 1) & !((1 << 7 - 2) - 1);
}

#[inline]
pub(crate) unsafe extern "C-unwind" fn cdf_element_prob(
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
pub(crate) unsafe extern "C-unwind" fn ensure_mv_buffer(
    buf: *mut RefCntBuffer,
    cm: *mut AV1_COMMON,
) {
    let buf_rows: i32 = (*buf).mi_rows;
    let buf_cols: i32 = (*buf).mi_cols;
    let mi_params: *const CommonModeInfoParams = &raw mut (*cm).mi_params;
    if ((*buf).mvs).is_null()
        || buf_rows != (*mi_params).mi_rows
        || buf_cols != (*mi_params).mi_cols
    {
        aom_free((*buf).mvs as *mut core::ffi::c_void);
        (*buf).mi_rows = (*mi_params).mi_rows;
        (*buf).mi_cols = (*mi_params).mi_cols;
        if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
            crate::platform::ferrisma_assert_fail(
                b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/common/av1_common_int.h\0" as *const u8
                    as *const core::ffi::c_char,
                1250 as u32,
                (::core::mem::transmute::<[u8; 17], [core::ffi::c_char; 17]>(
                    *b"ensure_mv_buffer\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        (*buf).mvs = aom_calloc(
            (((*mi_params).mi_rows + 1 >> 1) * ((*mi_params).mi_cols + 1 >> 1)) as usize,
            ::core::mem::size_of::<MV_REF>() as usize,
        ) as *mut MV_REF;
        if ((*buf).mvs).is_null() {
            if cfg!(debug_assertions) {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate buf->mvs at %s:%d\0" as *const u8
                        as *const core::ffi::c_char,
                    b"upstream/aom/av1/common/av1_common_int.h\0" as *const u8
                        as *const core::ffi::c_char,
                    1250,
                );
            } else {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate buf->mvs\0" as *const u8 as *const core::ffi::c_char,
                );
            }
        }
        aom_free((*buf).seg_map as *mut core::ffi::c_void);
        if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
            crate::platform::ferrisma_assert_fail(
                b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/common/av1_common_int.h\0" as *const u8
                    as *const core::ffi::c_char,
                1255 as u32,
                (::core::mem::transmute::<[u8; 17], [core::ffi::c_char; 17]>(
                    *b"ensure_mv_buffer\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        (*buf).seg_map = aom_calloc(
            ((*mi_params).mi_rows * (*mi_params).mi_cols) as usize,
            ::core::mem::size_of::<u8>() as usize,
        ) as *mut u8;
        if ((*buf).seg_map).is_null() {
            if cfg!(debug_assertions) {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate buf->seg_map at %s:%d\0" as *const u8
                        as *const core::ffi::c_char,
                    b"upstream/aom/av1/common/av1_common_int.h\0" as *const u8
                        as *const core::ffi::c_char,
                    1255,
                );
            } else {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate buf->seg_map\0" as *const u8 as *const core::ffi::c_char,
                );
            }
        }
    }
    let mem_size: i32 = ((*mi_params).mi_rows + MAX_MIB_SIZE >> 1) * ((*mi_params).mi_stride >> 1);
    if ((*cm).tpl_mvs).is_null() || (*cm).tpl_mvs_mem_size < mem_size {
        aom_free((*cm).tpl_mvs as *mut core::ffi::c_void);
        if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
            crate::platform::ferrisma_assert_fail(
                b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/common/av1_common_int.h\0" as *const u8
                    as *const core::ffi::c_char,
                1264 as u32,
                (::core::mem::transmute::<[u8; 17], [core::ffi::c_char; 17]>(
                    *b"ensure_mv_buffer\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        (*cm).tpl_mvs = aom_calloc(
            mem_size as usize,
            ::core::mem::size_of::<TPL_MV_REF>() as usize,
        ) as *mut TPL_MV_REF;
        if ((*cm).tpl_mvs).is_null() {
            if cfg!(debug_assertions) {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate cm->tpl_mvs at %s:%d\0" as *const u8
                        as *const core::ffi::c_char,
                    b"upstream/aom/av1/common/av1_common_int.h\0" as *const u8
                        as *const core::ffi::c_char,
                    1264,
                );
            } else {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate cm->tpl_mvs\0" as *const u8 as *const core::ffi::c_char,
                );
            }
        }
        (*cm).tpl_mvs_mem_size = mem_size;
    }
}

#[inline]
pub(crate) unsafe extern "C-unwind" fn frame_is_intra_only(cm: *const AV1_COMMON) -> i32 {
    return ((*cm).current_frame.frame_type as i32 == KEY_FRAME as i32
        || (*cm).current_frame.frame_type as i32 == INTRA_ONLY_FRAME as i32) as i32;
}

#[inline]
pub(crate) unsafe extern "C-unwind" fn frame_is_sframe(cm: *const AV1_COMMON) -> i32 {
    return ((*cm).current_frame.frame_type as i32 == S_FRAME as i32) as i32;
}

#[inline]
pub(crate) unsafe extern "C-unwind" fn frame_might_allow_ref_frame_mvs(
    cm: *const AV1_COMMON,
) -> i32 {
    return (!(*cm).features.error_resilient_mode
        && (*(*cm).seq_params).order_hint_info.enable_ref_frame_mvs != 0
        && (*(*cm).seq_params).order_hint_info.enable_order_hint != 0
        && frame_is_intra_only(cm) == 0) as i32;
}

#[inline]
pub(crate) unsafe extern "C-unwind" fn frame_might_allow_warped_motion(
    cm: *const AV1_COMMON,
) -> i32 {
    return (!(*cm).features.error_resilient_mode
        && frame_is_intra_only(cm) == 0
        && (*(*cm).seq_params).enable_warped_motion as i32 != 0) as i32;
}

#[inline]
pub(crate) unsafe extern "C-unwind" fn get_alloc_mi_idx(
    mi_params: *const CommonModeInfoParams,
    mi_row: i32,
    mi_col: i32,
) -> i32 {
    let mi_alloc_size_1d: i32 = mi_size_wide[(*mi_params).mi_alloc_bsize as usize] as i32;
    let mi_alloc_row: i32 = mi_row / mi_alloc_size_1d;
    let mi_alloc_col: i32 = mi_col / mi_alloc_size_1d;
    return mi_alloc_row * (*mi_params).mi_alloc_stride + mi_alloc_col;
}

#[inline]
pub(crate) unsafe extern "C-unwind" fn get_free_fb(cm: *mut AV1_COMMON) -> i32 {
    let frame_bufs: *mut RefCntBuffer = (*(*cm).buffer_pool).frame_bufs;
    let mut i: i32 = 0;
    lock_buffer_pool((*cm).buffer_pool);
    let num_frame_bufs: i32 = (*(*cm).buffer_pool).num_frame_bufs as i32;
    i = 0;
    while i < num_frame_bufs {
        if (*frame_bufs.offset(i as isize)).ref_count == 0 {
            break;
        }
        i += 1;
    }
    if i != num_frame_bufs {
        if (*frame_bufs.offset(i as isize))
            .buf
            .use_external_reference_buffers
            != 0
        {
            let ybf: *mut YV12_BUFFER_CONFIG = &raw mut (*frame_bufs.offset(i as isize)).buf;
            (*ybf).c2rust_unnamed_4.c2rust_unnamed.y_buffer = (*ybf).store_buf_adr[0];
            (*ybf).c2rust_unnamed_4.c2rust_unnamed.u_buffer = (*ybf).store_buf_adr[1];
            (*ybf).c2rust_unnamed_4.c2rust_unnamed.v_buffer = (*ybf).store_buf_adr[2];
            (*ybf).use_external_reference_buffers = 0;
        }
        (*frame_bufs.offset(i as isize)).ref_count = 1;
    } else {
        if cfg!(debug_assertions) as i32 != 0 && !(0 != 0) {
            crate::platform::ferrisma_assert_fail(
                b"0 && \"Ran out of free frame buffers. Likely a reference leak.\"\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/common/av1_common_int.h\0" as *const u8
                    as *const core::ffi::c_char,
                1131 as u32,
                (::core::mem::transmute::<[u8; 12], [core::ffi::c_char; 12]>(*b"get_free_fb\0"))
                    .as_ptr(),
            );
        } else {
        };
        i = INVALID_IDX;
    }
    unlock_buffer_pool((*cm).buffer_pool);
    return i;
}

#[inline]
pub(crate) unsafe extern "C-unwind" fn get_mi_grid_idx(
    mi_params: *const CommonModeInfoParams,
    mi_row: i32,
    mi_col: i32,
) -> i32 {
    return mi_row * (*mi_params).mi_stride + mi_col;
}

#[inline]
pub(crate) unsafe extern "C-unwind" fn get_partition(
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
pub(crate) unsafe extern "C-unwind" fn get_primary_ref_frame_buf(
    cm: *const AV1_COMMON,
) -> *mut RefCntBuffer {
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
pub(crate) unsafe extern "C-unwind" fn get_ref_frame(
    cm: *mut AV1_COMMON,
    index: i32,
) -> *mut YV12_BUFFER_CONFIG {
    if index < 0 || index >= REF_FRAMES as i32 {
        return 0 as *mut YV12_BUFFER_CONFIG;
    }
    if ((*cm).ref_frame_map[index as usize]).is_null() {
        return 0 as *mut YV12_BUFFER_CONFIG;
    }
    return &raw mut (**((*cm).ref_frame_map).as_mut_ptr().offset(index as isize)).buf;
}

#[inline]
pub(crate) unsafe extern "C-unwind" fn get_ref_frame_buf(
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
pub(crate) unsafe extern "C-unwind" fn get_ref_frame_map_idx(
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
pub(crate) unsafe extern "C-unwind" fn get_ref_scale_factors(
    cm: *mut AV1_COMMON,
    ref_frame: MV_REFERENCE_FRAME,
) -> *mut scale_factors {
    let map_idx: i32 = get_ref_frame_map_idx(cm, ref_frame) as i32;
    return if map_idx != INVALID_IDX {
        &raw mut *((*cm).ref_scale_factors)
            .as_mut_ptr()
            .offset(map_idx as isize) as *mut scale_factors
    } else {
        0 as *mut scale_factors
    };
}

#[inline]
pub(crate) unsafe extern "C-unwind" fn get_ref_scale_factors_const(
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
pub(crate) extern "C-unwind" fn get_sqr_tx_size(tx_dim: i32) -> TX_SIZE {
    match tx_dim {
        128 | 64 => return TX_64X64 as i32 as TX_SIZE,
        32 => return TX_32X32 as i32 as TX_SIZE,
        16 => return TX_16X16 as i32 as TX_SIZE,
        8 => return TX_8X8 as i32 as TX_SIZE,
        _ => return TX_4X4 as i32 as TX_SIZE,
    };
}

#[inline]
pub(crate) unsafe extern "C-unwind" fn get_y_mode_cdf(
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
pub(crate) unsafe extern "C-unwind" fn is_coded_lossless(
    cm: *const AV1_COMMON,
    xd: *const MACROBLOCKD,
) -> i32 {
    let mut coded_lossless: i32 = 1;
    if (*cm).seg.enabled != 0 {
        let mut i: i32 = 0;
        while i < MAX_SEGMENTS {
            if (*xd).lossless[i as usize] == 0 {
                coded_lossless = 0;
                break;
            } else {
                i += 1;
            }
        }
    } else {
        coded_lossless = (*xd).lossless[0];
    }
    return coded_lossless;
}

#[inline]
pub(crate) extern "C-unwind" fn is_valid_seq_level_idx(seq_level_idx: AV1_LEVEL) -> i32 {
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

pub(crate) unsafe extern "C-unwind" fn lock_buffer_pool(pool: *mut BufferPool) {
    crate::platform::sync_op(crate::platform::SyncOp::MutexLock(
        &raw mut (*pool).pool_mutex,
    ));
}

#[inline]
pub(crate) unsafe extern "C-unwind" fn max_block_high(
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
pub(crate) unsafe extern "C-unwind" fn max_block_wide(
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
pub(crate) extern "C-unwind" fn partition_cdf_length(bsize: BLOCK_SIZE) -> i32 {
    if bsize as i32 <= BLOCK_8X8 as i32 {
        return PARTITION_TYPES as i32;
    } else if bsize as i32 == BLOCK_128X128 as i32 {
        return EXT_PARTITION_TYPES as i32 - 2;
    } else {
        return EXT_PARTITION_TYPES as i32;
    };
}

#[inline]
pub(crate) unsafe extern "C-unwind" fn partition_gather_horz_alike(
    out: *mut aom_cdf_prob,
    in_0: *const aom_cdf_prob,
    bsize: BLOCK_SIZE,
) {
    *out.offset(0) = CDF_PROB_TOP as aom_cdf_prob;
    let fresh4 = &raw mut *out.offset(0);
    *fresh4 = (*fresh4 as i32 - cdf_element_prob(in_0, PARTITION_HORZ as i32 as usize) as i32)
        as aom_cdf_prob;
    let fresh5 = &raw mut *out.offset(0);
    *fresh5 = (*fresh5 as i32 - cdf_element_prob(in_0, PARTITION_SPLIT as i32 as usize) as i32)
        as aom_cdf_prob;
    let fresh6 = &raw mut *out.offset(0);
    *fresh6 = (*fresh6 as i32 - cdf_element_prob(in_0, PARTITION_HORZ_A as i32 as usize) as i32)
        as aom_cdf_prob;
    let fresh7 = &raw mut *out.offset(0);
    *fresh7 = (*fresh7 as i32 - cdf_element_prob(in_0, PARTITION_HORZ_B as i32 as usize) as i32)
        as aom_cdf_prob;
    let fresh8 = &raw mut *out.offset(0);
    *fresh8 = (*fresh8 as i32 - cdf_element_prob(in_0, PARTITION_VERT_A as i32 as usize) as i32)
        as aom_cdf_prob;
    if bsize as i32 != BLOCK_128X128 as i32 {
        let fresh9 = &raw mut *out.offset(0);
        *fresh9 = (*fresh9 as i32 - cdf_element_prob(in_0, PARTITION_HORZ_4 as i32 as usize) as i32)
            as aom_cdf_prob;
    }
    *out.offset(0) = (CDF_PROB_TOP - *out.offset(0) as i32) as aom_cdf_prob;
    *out.offset(1) = (CDF_PROB_TOP - (1 << 15)) as aom_cdf_prob;
}

#[inline]
pub(crate) unsafe extern "C-unwind" fn partition_gather_vert_alike(
    out: *mut aom_cdf_prob,
    in_0: *const aom_cdf_prob,
    bsize: BLOCK_SIZE,
) {
    *out.offset(0) = CDF_PROB_TOP as aom_cdf_prob;
    let fresh10 = &raw mut *out.offset(0);
    *fresh10 = (*fresh10 as i32 - cdf_element_prob(in_0, PARTITION_VERT as i32 as usize) as i32)
        as aom_cdf_prob;
    let fresh11 = &raw mut *out.offset(0);
    *fresh11 = (*fresh11 as i32 - cdf_element_prob(in_0, PARTITION_SPLIT as i32 as usize) as i32)
        as aom_cdf_prob;
    let fresh12 = &raw mut *out.offset(0);
    *fresh12 = (*fresh12 as i32 - cdf_element_prob(in_0, PARTITION_HORZ_A as i32 as usize) as i32)
        as aom_cdf_prob;
    let fresh13 = &raw mut *out.offset(0);
    *fresh13 = (*fresh13 as i32 - cdf_element_prob(in_0, PARTITION_VERT_A as i32 as usize) as i32)
        as aom_cdf_prob;
    let fresh14 = &raw mut *out.offset(0);
    *fresh14 = (*fresh14 as i32 - cdf_element_prob(in_0, PARTITION_VERT_B as i32 as usize) as i32)
        as aom_cdf_prob;
    if bsize as i32 != BLOCK_128X128 as i32 {
        let fresh15 = &raw mut *out.offset(0);
        *fresh15 = (*fresh15 as i32
            - cdf_element_prob(in_0, PARTITION_VERT_4 as i32 as usize) as i32)
            as aom_cdf_prob;
    }
    *out.offset(0) = (CDF_PROB_TOP - *out.offset(0) as i32) as aom_cdf_prob;
    *out.offset(1) = (CDF_PROB_TOP - (1 << 15)) as aom_cdf_prob;
}

#[inline]
pub(crate) unsafe extern "C-unwind" fn partition_plane_context(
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
pub(crate) unsafe extern "C-unwind" fn set_entropy_context(
    xd: *mut MACROBLOCKD,
    mi_row: i32,
    mi_col: i32,
    num_planes: i32,
) {
    let mut i: i32 = 0;
    let mut row_offset: i32 = mi_row;
    let mut col_offset: i32 = mi_col;
    i = 0;
    while i < num_planes {
        let pd: *mut macroblockd_plane =
            &raw mut *((*xd).plane).as_mut_ptr().offset(i as isize) as *mut macroblockd_plane;
        let bsize: BLOCK_SIZE = (**((*xd).mi).offset(0)).bsize;
        if (*pd).subsampling_y != 0 && mi_row & 0x1 != 0 && mi_size_high[bsize as usize] as i32 == 1
        {
            row_offset = mi_row - 1;
        }
        if (*pd).subsampling_x != 0 && mi_col & 0x1 != 0 && mi_size_wide[bsize as usize] as i32 == 1
        {
            col_offset = mi_col - 1;
        }
        let above_idx: i32 = col_offset;
        let left_idx: i32 = row_offset & MAX_MIB_MASK;
        (*pd).above_entropy_context = &raw mut *(*((*xd).above_entropy_context)
            .as_mut_ptr()
            .offset(i as isize))
        .offset((above_idx >> (*pd).subsampling_x) as isize)
            as *mut ENTROPY_CONTEXT;
        (*pd).left_entropy_context =
            &raw mut *(*((*xd).left_entropy_context).as_mut_ptr().offset(i as isize))
                .as_mut_ptr()
                .offset((left_idx >> (*pd).subsampling_y) as isize)
                as *mut ENTROPY_CONTEXT;
        i += 1;
    }
}

#[inline]
pub(crate) unsafe extern "C-unwind" fn set_mi_offsets(
    mi_params: *const CommonModeInfoParams,
    xd: *mut MACROBLOCKD,
    mi_row: i32,
    mi_col: i32,
) {
    let mi_grid_idx: i32 = get_mi_grid_idx(mi_params, mi_row, mi_col) as i32;
    let mi_alloc_idx: i32 = get_alloc_mi_idx(mi_params, mi_row, mi_col) as i32;
    let fresh16 = &raw mut *((*mi_params).mi_grid_base).offset(mi_grid_idx as isize);
    *fresh16 = &raw mut *((*mi_params).mi_alloc).offset(mi_alloc_idx as isize) as *mut MB_MODE_INFO;
    (*xd).mi = ((*mi_params).mi_grid_base).offset(mi_grid_idx as isize);
    (*xd).tx_type_map = ((*mi_params).tx_type_map).offset(mi_grid_idx as isize) as *mut u8;
    (*xd).tx_type_map_stride = (*mi_params).mi_stride;
}

#[inline]
pub(crate) unsafe extern "C-unwind" fn set_mi_row_col(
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
pub(crate) unsafe extern "C-unwind" fn set_plane_n4(
    xd: *mut MACROBLOCKD,
    bw: i32,
    bh: i32,
    num_planes: i32,
) {
    let mut i: i32 = 0;
    i = 0;
    while i < num_planes {
        (*xd).plane[i as usize].width =
            (bw * MI_SIZE >> (*xd).plane[i as usize].subsampling_x) as u8;
        (*xd).plane[i as usize].height =
            (bh * MI_SIZE >> (*xd).plane[i as usize].subsampling_y) as u8;
        (*xd).plane[i as usize].width = (if (*xd).plane[i as usize].width as i32 > 4 {
            (*xd).plane[i as usize].width as i32
        } else {
            4
        }) as u8;
        (*xd).plane[i as usize].height = (if (*xd).plane[i as usize].height as i32 > 4 {
            (*xd).plane[i as usize].height as i32
        } else {
            4
        }) as u8;
        i += 1;
    }
}

#[inline]
pub(crate) unsafe extern "C-unwind" fn set_sb_size(
    seq_params: *mut SequenceHeader,
    sb_size: BLOCK_SIZE,
) {
    (*seq_params).sb_size = sb_size;
    (*seq_params).mib_size = mi_size_wide[(*seq_params).sb_size as usize] as i32;
    (*seq_params).mib_size_log2 = mi_size_wide_log2[(*seq_params).sb_size as usize] as i32;
}

#[inline]
pub(crate) unsafe extern "C-unwind" fn set_txfm_ctx(
    txfm_ctx: *mut TXFM_CONTEXT,
    txs: u8,
    len: i32,
) {
    let mut i: i32 = 0;
    i = 0;
    while i < len {
        *txfm_ctx.offset(i as isize) = txs as TXFM_CONTEXT;
        i += 1;
    }
}

#[inline]
pub(crate) unsafe extern "C-unwind" fn set_txfm_ctxs(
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
pub(crate) unsafe extern "C-unwind" fn txfm_partition_context(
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
pub(crate) unsafe extern "C-unwind" fn txfm_partition_update(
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

pub(crate) unsafe extern "C-unwind" fn unlock_buffer_pool(pool: *mut BufferPool) {
    crate::platform::sync_op(crate::platform::SyncOp::MutexUnlock(
        &raw mut (*pool).pool_mutex,
    ));
}

#[inline]
pub(crate) unsafe extern "C-unwind" fn update_ext_partition_context(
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
pub(crate) unsafe extern "C-unwind" fn update_partition_context(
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
pub(crate) unsafe extern "C-unwind" fn av1_zero_above_context(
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
                (*xd).error_info,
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
