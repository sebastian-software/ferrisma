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

use core::ffi::{c_char, c_void};
use core::mem::{size_of, MaybeUninit};
use core::ptr;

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
use crate::platform::c_assert;
use crate::types::*;

// SAFETY: caller guarantees `cm` points to an initialized writable `AV1_COMMON`
// with a valid `cm.buffer_pool` (and its `frame_bufs` array and `pool_mutex`),
// and `cm.cur_frame` is either null or points to a live `RefCntBuffer` with
// `ref_count > 0`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn assign_cur_frame_new_fb(
    cm: *mut AV1_COMMON,
) -> *mut RefCntBuffer {
    if !(*cm).cur_frame.is_null() {
        (*(*cm).cur_frame).ref_count -= 1;
        (*cm).cur_frame = ptr::null_mut();
    }
    let new_fb_idx = get_free_fb(cm);
    if new_fb_idx == INVALID_IDX {
        return ptr::null_mut();
    }
    let cur = (*(*cm).buffer_pool).frame_bufs.offset(new_fb_idx as isize);
    (*cm).cur_frame = cur;
    aom_invalidate_pyramid((*cur).buf.y_pyramid);
    av1_invalidate_corner_list((*cur).buf.corners);
    (*cur).interp_filter_selected = [0; 4];
    cur
}

// SAFETY: caller guarantees `lhs_ptr` points to a valid writable
// `*mut RefCntBuffer` slot whose current value is null or points to a live
// `RefCntBuffer` with `ref_count > 0`, and `rhs_ptr` points to a live
// `RefCntBuffer`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn assign_frame_buffer_p(
    lhs_ptr: *mut *mut RefCntBuffer,
    rhs_ptr: *mut RefCntBuffer,
) {
    let old_ptr = *lhs_ptr;
    if !old_ptr.is_null() {
        c_assert!(
            (*old_ptr).ref_count > 0,
            c"old_ptr->ref_count > 0",
            c"upstream/aom/av1/common/av1_common_int.h",
            1166,
            c"assign_frame_buffer_p"
        );
        (*old_ptr).ref_count -= 1;
    }
    *lhs_ptr = rhs_ptr;
    (*rhs_ptr).ref_count += 1;
}

// SAFETY: caller guarantees `above_contexts` and `xd` point to initialized
// structs, `num_planes` is in `0..=MAX_MB_PLANE`, and each row-pointer array
// (`entropy[0..num_planes]`, `partition`, `txfm`) has a readable entry at
// `tile_row`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn av1_init_above_context(
    above_contexts: *mut CommonContexts,
    num_planes: i32,
    tile_row: i32,
    xd: *mut MACROBLOCKD,
) {
    let ctx = &*above_contexts;
    let xd_ref = &mut *xd;
    let row = tile_row as isize;
    for i in 0..(num_planes as usize) {
        xd_ref.above_entropy_context[i] = *ctx.entropy[i].offset(row);
    }
    xd_ref.above_partition_context = *ctx.partition.offset(row);
    xd_ref.above_txfm_context = *ctx.txfm.offset(row);
}

#[inline]
pub(crate) fn num_planes_from_seq(seq_params: &SequenceHeader) -> i32 {
    if seq_params.monochrome != 0 {
        1
    } else {
        MAX_MB_PLANE
    }
}

// SAFETY: caller guarantees `cm` and `cm.seq_params` point to initialized
// structs.
#[inline]
pub(crate) unsafe extern "C-unwind" fn av1_num_planes(cm: *const AV1_COMMON) -> i32 {
    num_planes_from_seq(&*(*cm).seq_params)
}

#[inline]
pub(crate) fn zero_left_context(xd: &mut MACROBLOCKD) {
    xd.left_entropy_context = [[0; 32]; 3];
    xd.left_partition_context = [0; 32];
    xd.left_txfm_context_buffer
        .fill(tx_size_high[TX_SIZES_LARGEST as usize] as TXFM_CONTEXT);
}

// SAFETY: caller guarantees `xd` points to a valid writable `MACROBLOCKD`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn av1_zero_left_context(xd: *mut MACROBLOCKD) {
    zero_left_context(&mut *xd);
}

#[inline]
pub(crate) extern "C-unwind" fn calc_mi_size(len: i32) -> i32 {
    (len + ((1 << (7 - 2)) - 1)) & !((1 << (7 - 2)) - 1)
}

#[inline]
pub(crate) fn cdf_element_prob_slice(cdf: &[aom_cdf_prob], element: usize) -> aom_cdf_prob {
    let prev = if element > 0 {
        i32::from(cdf[element - 1])
    } else {
        CDF_PROB_TOP
    };
    (prev - i32::from(cdf[element])) as aom_cdf_prob
}

#[inline]
pub(crate) fn mv_buffer_counts(mi_rows: i32, mi_cols: i32, mi_stride: i32) -> (usize, usize, i32) {
    let mvs_count = (((mi_rows + 1) >> 1) as usize) * (((mi_cols + 1) >> 1) as usize);
    let seg_map_count = (mi_rows as usize) * (mi_cols as usize);
    let tpl_mem_size = ((mi_rows + MAX_MIB_SIZE) >> 1) * (mi_stride >> 1);
    (mvs_count, seg_map_count, tpl_mem_size)
}

// SAFETY: caller guarantees `buf` and `cm` point to initialized writable
// structs, `cm.error` points to a valid `aom_internal_error_info` with an
// active `setjmp` frame when allocations occur, and any existing `buf.mvs`,
// `buf.seg_map`, or `cm.tpl_mvs` pointers were allocated by `aom_calloc` (or
// are null).
#[inline]
pub(crate) unsafe extern "C-unwind" fn ensure_mv_buffer(
    buf: *mut RefCntBuffer,
    cm: *mut AV1_COMMON,
) {
    let buf_ref = &mut *buf;
    let cm_ref = &mut *cm;
    let mi_rows = cm_ref.mi_params.mi_rows;
    let mi_cols = cm_ref.mi_params.mi_cols;
    let mi_stride = cm_ref.mi_params.mi_stride;
    let (mvs_count, seg_map_count, mem_size) = mv_buffer_counts(mi_rows, mi_cols, mi_stride);

    if buf_ref.mvs.is_null()
        || buf_ref.seg_map.is_null()
        || buf_ref.mi_rows != mi_rows
        || buf_ref.mi_cols != mi_cols
    {
        aom_free(buf_ref.mvs.cast::<c_void>());
        buf_ref.mvs = ptr::null_mut();
        buf_ref.mi_rows = mi_rows;
        buf_ref.mi_cols = mi_cols;
        c_assert!(
            (*cm_ref.error).setjmp != 0,
            c"((cm)->error)->setjmp",
            c"upstream/aom/av1/common/av1_common_int.h",
            1250,
            c"ensure_mv_buffer"
        );
        buf_ref.mvs = aom_calloc(mvs_count, size_of::<MV_REF>()).cast::<MV_REF>();
        if buf_ref.mvs.is_null() {
            if cfg!(debug_assertions) {
                aom_internal_error(
                    cm_ref.error,
                    AOM_CODEC_MEM_ERROR,
                    c"Failed to allocate buf->mvs at %s:%d".as_ptr(),
                    c"upstream/aom/av1/common/av1_common_int.h".as_ptr(),
                    1250,
                );
            } else {
                aom_internal_error(
                    cm_ref.error,
                    AOM_CODEC_MEM_ERROR,
                    c"Failed to allocate buf->mvs".as_ptr(),
                );
            }
        }
        aom_free(buf_ref.seg_map.cast::<c_void>());
        buf_ref.seg_map = ptr::null_mut();
        c_assert!(
            (*cm_ref.error).setjmp != 0,
            c"((cm)->error)->setjmp",
            c"upstream/aom/av1/common/av1_common_int.h",
            1255,
            c"ensure_mv_buffer"
        );
        buf_ref.seg_map = aom_calloc(seg_map_count, size_of::<u8>()).cast::<u8>();
        if buf_ref.seg_map.is_null() {
            if cfg!(debug_assertions) {
                aom_internal_error(
                    cm_ref.error,
                    AOM_CODEC_MEM_ERROR,
                    c"Failed to allocate buf->seg_map at %s:%d".as_ptr(),
                    c"upstream/aom/av1/common/av1_common_int.h".as_ptr(),
                    1255,
                );
            } else {
                aom_internal_error(
                    cm_ref.error,
                    AOM_CODEC_MEM_ERROR,
                    c"Failed to allocate buf->seg_map".as_ptr(),
                );
            }
        }
    }

    if cm_ref.tpl_mvs.is_null() || cm_ref.tpl_mvs_mem_size < mem_size {
        aom_free(cm_ref.tpl_mvs.cast::<c_void>());
        cm_ref.tpl_mvs = ptr::null_mut();
        c_assert!(
            (*cm_ref.error).setjmp != 0,
            c"((cm)->error)->setjmp",
            c"upstream/aom/av1/common/av1_common_int.h",
            1264,
            c"ensure_mv_buffer"
        );
        cm_ref.tpl_mvs =
            aom_calloc(mem_size as usize, size_of::<TPL_MV_REF>()).cast::<TPL_MV_REF>();
        if cm_ref.tpl_mvs.is_null() {
            if cfg!(debug_assertions) {
                aom_internal_error(
                    cm_ref.error,
                    AOM_CODEC_MEM_ERROR,
                    c"Failed to allocate cm->tpl_mvs at %s:%d".as_ptr(),
                    c"upstream/aom/av1/common/av1_common_int.h".as_ptr(),
                    1264,
                );
            } else {
                aom_internal_error(
                    cm_ref.error,
                    AOM_CODEC_MEM_ERROR,
                    c"Failed to allocate cm->tpl_mvs".as_ptr(),
                );
            }
        }
        cm_ref.tpl_mvs_mem_size = mem_size;
    }
}

#[inline]
pub(crate) fn is_intra_only_frame(cm: &AV1_COMMON) -> bool {
    matches!(
        u32::from(cm.current_frame.frame_type),
        KEY_FRAME | INTRA_ONLY_FRAME
    )
}

// SAFETY: caller guarantees `cm` points to an initialized `AV1_COMMON`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn frame_is_intra_only(cm: *const AV1_COMMON) -> i32 {
    i32::from(is_intra_only_frame(&*cm))
}

#[inline]
pub(crate) fn is_sframe(cm: &AV1_COMMON) -> bool {
    u32::from(cm.current_frame.frame_type) == S_FRAME
}

// SAFETY: caller guarantees `cm` points to an initialized `AV1_COMMON`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn frame_is_sframe(cm: *const AV1_COMMON) -> i32 {
    i32::from(is_sframe(&*cm))
}

#[inline]
pub(crate) fn might_allow_ref_frame_mvs(cm: &AV1_COMMON, seq_params: &SequenceHeader) -> bool {
    !cm.features.error_resilient_mode
        && seq_params.order_hint_info.enable_ref_frame_mvs != 0
        && seq_params.order_hint_info.enable_order_hint != 0
        && !is_intra_only_frame(cm)
}

// SAFETY: caller guarantees `cm` points to an initialized `AV1_COMMON` and,
// when `!cm.features.error_resilient_mode`, `cm.seq_params` points to an
// initialized `SequenceHeader`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn frame_might_allow_ref_frame_mvs(
    cm: *const AV1_COMMON,
) -> i32 {
    let cm_ref = &*cm;
    if cm_ref.features.error_resilient_mode {
        return 0;
    }
    i32::from(might_allow_ref_frame_mvs(cm_ref, &*cm_ref.seq_params))
}

#[inline]
pub(crate) fn might_allow_warped_motion(cm: &AV1_COMMON, seq_params: &SequenceHeader) -> bool {
    !cm.features.error_resilient_mode
        && !is_intra_only_frame(cm)
        && seq_params.enable_warped_motion != 0
}

// SAFETY: caller guarantees `cm` points to an initialized `AV1_COMMON` and,
// when `!cm.features.error_resilient_mode && !is_intra_only_frame(cm)`,
// `cm.seq_params` points to an initialized `SequenceHeader`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn frame_might_allow_warped_motion(
    cm: *const AV1_COMMON,
) -> i32 {
    let cm_ref = &*cm;
    if cm_ref.features.error_resilient_mode || is_intra_only_frame(cm_ref) {
        return 0;
    }
    i32::from(might_allow_warped_motion(cm_ref, &*cm_ref.seq_params))
}

#[inline]
pub(crate) fn alloc_mi_idx(mi_params: &CommonModeInfoParams, mi_row: i32, mi_col: i32) -> i32 {
    let mi_alloc_size_1d = i32::from(mi_size_wide[mi_params.mi_alloc_bsize as usize]);
    let mi_alloc_row = mi_row / mi_alloc_size_1d;
    let mi_alloc_col = mi_col / mi_alloc_size_1d;
    mi_alloc_row * mi_params.mi_alloc_stride + mi_alloc_col
}

// SAFETY: caller guarantees `mi_params` points to an initialized
// `CommonModeInfoParams`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn get_alloc_mi_idx(
    mi_params: *const CommonModeInfoParams,
    mi_row: i32,
    mi_col: i32,
) -> i32 {
    alloc_mi_idx(&*mi_params, mi_row, mi_col)
}

// SAFETY: caller guarantees `cm` points to an initialized `AV1_COMMON` whose
// `buffer_pool` points to an initialized `BufferPool` with `num_frame_bufs`
// entries in `frame_bufs` and an initialized `pool_mutex`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn get_free_fb(cm: *mut AV1_COMMON) -> i32 {
    let pool = (*cm).buffer_pool;
    lock_buffer_pool(pool);
    let num_frame_bufs = usize::from((*pool).num_frame_bufs);
    let bufs = if num_frame_bufs == 0 {
        &mut [][..]
    } else {
        core::slice::from_raw_parts_mut((*pool).frame_bufs, num_frame_bufs)
    };
    let mut found = INVALID_IDX;
    for (idx, fb) in bufs.iter_mut().enumerate() {
        if fb.ref_count == 0 {
            if fb.buf.use_external_reference_buffers != 0 {
                let ybf = &mut fb.buf;
                ybf.c2rust_unnamed_4.c2rust_unnamed.y_buffer = ybf.store_buf_adr[0];
                ybf.c2rust_unnamed_4.c2rust_unnamed.u_buffer = ybf.store_buf_adr[1];
                ybf.c2rust_unnamed_4.c2rust_unnamed.v_buffer = ybf.store_buf_adr[2];
                ybf.use_external_reference_buffers = 0;
            }
            fb.ref_count = 1;
            found = idx as i32;
            break;
        }
    }
    if found == INVALID_IDX {
        c_assert!(
            false,
            c"0 && \"Ran out of free frame buffers. Likely a reference leak.\"",
            c"upstream/aom/av1/common/av1_common_int.h",
            1131,
            c"get_free_fb"
        );
    }
    unlock_buffer_pool(pool);
    found
}

#[inline]
pub(crate) fn mi_grid_idx(mi_params: &CommonModeInfoParams, mi_row: i32, mi_col: i32) -> i32 {
    mi_row * mi_params.mi_stride + mi_col
}

// SAFETY: caller guarantees `mi_params` points to an initialized
// `CommonModeInfoParams`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn get_mi_grid_idx(
    mi_params: *const CommonModeInfoParams,
    mi_row: i32,
    mi_col: i32,
) -> i32 {
    mi_grid_idx(&*mi_params, mi_row, mi_col)
}

#[inline]
pub(crate) fn classify_partition(
    bsize: BLOCK_SIZE,
    subsize: BLOCK_SIZE,
    check_ext: bool,
    mut right_bsize: impl FnMut() -> BLOCK_SIZE,
    mut below_bsize: impl FnMut() -> BLOCK_SIZE,
) -> PARTITION_TYPE {
    c_assert!(
        (bsize as i32) < BLOCK_SIZES_ALL as i32,
        c"bsize < BLOCK_SIZES_ALL",
        c"upstream/aom/av1/common/av1_common_int.h",
        1786,
        c"get_partition"
    );
    if subsize == bsize {
        return PARTITION_NONE as PARTITION_TYPE;
    }
    let bhigh = i32::from(mi_size_high[bsize as usize]);
    let bwide = i32::from(mi_size_wide[bsize as usize]);
    let sshigh = i32::from(mi_size_high[subsize as usize]);
    let sswide = i32::from(mi_size_wide[subsize as usize]);

    if check_ext {
        if sswide == bwide {
            if sshigh * 4 == bhigh {
                return PARTITION_HORZ_4 as PARTITION_TYPE;
            }
            c_assert!(
                sshigh * 2 == bhigh,
                c"sshigh * 2 == bhigh",
                c"upstream/aom/av1/common/av1_common_int.h",
                1807,
                c"get_partition"
            );
            return if below_bsize() == subsize {
                PARTITION_HORZ as PARTITION_TYPE
            } else {
                PARTITION_HORZ_B as PARTITION_TYPE
            };
        } else if sshigh == bhigh {
            if sswide * 4 == bwide {
                return PARTITION_VERT_4 as PARTITION_TYPE;
            }
            c_assert!(
                sswide * 2 == bwide,
                c"sswide * 2 == bwide",
                c"upstream/aom/av1/common/av1_common_int.h",
                1818,
                c"get_partition"
            );
            return if right_bsize() == subsize {
                PARTITION_VERT as PARTITION_TYPE
            } else {
                PARTITION_VERT_B as PARTITION_TYPE
            };
        } else {
            if sswide * 2 != bwide || sshigh * 2 != bhigh {
                return PARTITION_SPLIT as PARTITION_TYPE;
            }
            if i32::from(mi_size_wide[below_bsize() as usize]) == bwide {
                return PARTITION_HORZ_A as PARTITION_TYPE;
            }
            if i32::from(mi_size_high[right_bsize() as usize]) == bhigh {
                return PARTITION_VERT_A as PARTITION_TYPE;
            }
            return PARTITION_SPLIT as PARTITION_TYPE;
        }
    }

    let vert_split = usize::from(sswide < bwide);
    let horz_split = usize::from(sshigh < bhigh);
    let split_idx = (vert_split << 1) | horz_split;
    c_assert!(
        split_idx != 0,
        c"split_idx != 0",
        c"upstream/aom/av1/common/av1_common_int.h",
        1843,
        c"get_partition"
    );
    static BASE_PARTITIONS: [PARTITION_TYPE; 4] = [
        PARTITION_INVALID as PARTITION_TYPE,
        PARTITION_HORZ as PARTITION_TYPE,
        PARTITION_VERT as PARTITION_TYPE,
        PARTITION_SPLIT as PARTITION_TYPE,
    ];
    BASE_PARTITIONS[split_idx]
}

// SAFETY: caller guarantees `cm` points to an initialized `AV1_COMMON` and,
// when `mi_row < mi_rows && mi_col < mi_cols`, `cm.mi_params.mi_grid_base`
// contains a valid `MB_MODE_INFO` pointer at `(mi_row, mi_col)` and valid
// pointers at the half-block right/below offsets whenever required by the
// block's partition shape.
#[inline]
pub(crate) unsafe extern "C-unwind" fn get_partition(
    cm: *const AV1_COMMON,
    mi_row: i32,
    mi_col: i32,
    bsize: BLOCK_SIZE,
) -> PARTITION_TYPE {
    let mi_params = &(*cm).mi_params;
    if mi_row >= mi_params.mi_rows || mi_col >= mi_params.mi_cols {
        return PARTITION_INVALID as PARTITION_TYPE;
    }
    let stride = mi_params.mi_stride as isize;
    let offset = (mi_row as isize) * stride + (mi_col as isize);
    let mi = mi_params.mi_grid_base.offset(offset);
    let subsize = (**mi).bsize;
    let bhigh = i32::from(mi_size_high[bsize as usize]);
    let bwide = i32::from(mi_size_wide[bsize as usize]);
    let check_ext = (bsize as i32) > BLOCK_8X8 as i32
        && (mi_row + bwide / 2) < mi_params.mi_rows
        && (mi_col + bhigh / 2) < mi_params.mi_cols;
    classify_partition(
        bsize,
        subsize,
        check_ext,
        || (**mi.offset((bwide / 2) as isize)).bsize,
        || (**mi.offset(((bhigh / 2) as isize) * stride)).bsize,
    )
}

#[inline]
pub(crate) fn primary_ref_frame_buf(cm: &AV1_COMMON) -> *mut RefCntBuffer {
    let primary_ref_frame = cm.features.primary_ref_frame;
    if primary_ref_frame == PRIMARY_REF_NONE {
        return ptr::null_mut();
    }
    let map_idx = ref_frame_map_idx(cm, (primary_ref_frame + 1) as MV_REFERENCE_FRAME);
    if map_idx != INVALID_IDX {
        cm.ref_frame_map[map_idx as usize]
    } else {
        ptr::null_mut()
    }
}

// SAFETY: caller guarantees `cm` points to an initialized `AV1_COMMON`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn get_primary_ref_frame_buf(
    cm: *const AV1_COMMON,
) -> *mut RefCntBuffer {
    primary_ref_frame_buf(&*cm)
}

// SAFETY: caller guarantees `cm` points to an initialized `AV1_COMMON` and any
// non-null entry in `cm.ref_frame_map` points to a live `RefCntBuffer`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn get_ref_frame(
    cm: *mut AV1_COMMON,
    index: i32,
) -> *mut YV12_BUFFER_CONFIG {
    if index < 0 || index >= REF_FRAMES as i32 {
        return ptr::null_mut();
    }
    let fb = (*cm).ref_frame_map[index as usize];
    if fb.is_null() {
        return ptr::null_mut();
    }
    &raw mut (*fb).buf
}

#[inline]
pub(crate) fn ref_frame_buf(cm: &AV1_COMMON, ref_frame: MV_REFERENCE_FRAME) -> *mut RefCntBuffer {
    let map_idx = ref_frame_map_idx(cm, ref_frame);
    if map_idx != INVALID_IDX {
        cm.ref_frame_map[map_idx as usize]
    } else {
        ptr::null_mut()
    }
}

// SAFETY: caller guarantees `cm` points to an initialized `AV1_COMMON`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn get_ref_frame_buf(
    cm: *const AV1_COMMON,
    ref_frame: MV_REFERENCE_FRAME,
) -> *mut RefCntBuffer {
    ref_frame_buf(&*cm, ref_frame)
}

#[inline]
pub(crate) fn ref_frame_map_idx(cm: &AV1_COMMON, ref_frame: MV_REFERENCE_FRAME) -> i32 {
    let rf = i32::from(ref_frame);
    if rf >= LAST_FRAME as i32 && rf <= EXTREF_FRAME as i32 {
        cm.remapped_ref_idx[(rf - LAST_FRAME as i32) as usize]
    } else {
        INVALID_IDX
    }
}

// SAFETY: caller guarantees `cm` points to an initialized `AV1_COMMON`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn get_ref_frame_map_idx(
    cm: *const AV1_COMMON,
    ref_frame: MV_REFERENCE_FRAME,
) -> i32 {
    ref_frame_map_idx(&*cm, ref_frame)
}

// SAFETY: caller guarantees `cm` points to an initialized `AV1_COMMON`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn get_ref_scale_factors(
    cm: *mut AV1_COMMON,
    ref_frame: MV_REFERENCE_FRAME,
) -> *mut scale_factors {
    let map_idx = ref_frame_map_idx(&*cm, ref_frame);
    if map_idx != INVALID_IDX {
        &raw mut (*cm).ref_scale_factors[map_idx as usize]
    } else {
        ptr::null_mut()
    }
}

#[inline]
pub(crate) fn ref_scale_factors_const(
    cm: &AV1_COMMON,
    ref_frame: MV_REFERENCE_FRAME,
) -> *const scale_factors {
    let map_idx = ref_frame_map_idx(cm, ref_frame);
    if map_idx != INVALID_IDX {
        &cm.ref_scale_factors[map_idx as usize]
    } else {
        ptr::null()
    }
}

// SAFETY: caller guarantees `cm` points to an initialized `AV1_COMMON`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn get_ref_scale_factors_const(
    cm: *const AV1_COMMON,
    ref_frame: MV_REFERENCE_FRAME,
) -> *const scale_factors {
    ref_scale_factors_const(&*cm, ref_frame)
}

#[inline]
pub(crate) extern "C-unwind" fn get_sqr_tx_size(tx_dim: i32) -> TX_SIZE {
    (match tx_dim {
        128 | 64 => TX_64X64,
        32 => TX_32X32,
        16 => TX_16X16,
        8 => TX_8X8,
        _ => TX_4X4,
    }) as TX_SIZE
}

// SAFETY: caller guarantees `tile_ctx` points to a valid `FRAME_CONTEXT` and
// `above_mi`/`left_mi` are null or point to initialized `MB_MODE_INFO` structs.
#[inline]
pub(crate) unsafe extern "C-unwind" fn get_y_mode_cdf(
    tile_ctx: *mut FRAME_CONTEXT,
    above_mi: *const MB_MODE_INFO,
    left_mi: *const MB_MODE_INFO,
) -> *mut aom_cdf_prob {
    let above = av1_above_block_mode(above_mi);
    let left = av1_left_block_mode(left_mi);
    let above_ctx = intra_mode_context[above as usize] as usize;
    let left_ctx = intra_mode_context[left as usize] as usize;
    (*tile_ctx).kf_y_cdf[above_ctx][left_ctx].as_mut_ptr()
}

#[inline]
pub(crate) fn coded_lossless(cm: &AV1_COMMON, xd: &MACROBLOCKD) -> bool {
    if cm.seg.enabled != 0 {
        xd.lossless[..(MAX_SEGMENTS as usize)]
            .iter()
            .all(|&v| v != 0)
    } else {
        xd.lossless[0] != 0
    }
}

// SAFETY: caller guarantees `cm` and `xd` point to initialized structs.
#[inline]
pub(crate) unsafe extern "C-unwind" fn is_coded_lossless(
    cm: *const AV1_COMMON,
    xd: *const MACROBLOCKD,
) -> i32 {
    i32::from(coded_lossless(&*cm, &*xd))
}

#[inline]
pub(crate) extern "C-unwind" fn is_valid_seq_level_idx(seq_level_idx: AV1_LEVEL) -> i32 {
    let idx = u32::from(seq_level_idx);
    let valid = idx == SEQ_LEVEL_MAX
        || (idx < SEQ_LEVELS
            && !matches!(
                idx,
                SEQ_LEVEL_2_2
                    | SEQ_LEVEL_2_3
                    | SEQ_LEVEL_3_2
                    | SEQ_LEVEL_3_3
                    | SEQ_LEVEL_4_2
                    | SEQ_LEVEL_4_3
                    | SEQ_LEVEL_7_0
                    | SEQ_LEVEL_7_1
                    | SEQ_LEVEL_7_2
                    | SEQ_LEVEL_7_3
                    | SEQ_LEVEL_8_0
                    | SEQ_LEVEL_8_1
                    | SEQ_LEVEL_8_2
                    | SEQ_LEVEL_8_3
            ));
    i32::from(valid)
}

// SAFETY: caller guarantees `pool` points to an initialized `BufferPool` whose
// `pool_mutex` is initialized and not currently locked by this thread.
pub(crate) unsafe extern "C-unwind" fn lock_buffer_pool(pool: *mut BufferPool) {
    crate::platform::sync_op(crate::platform::SyncOp::MutexLock(
        &raw mut (*pool).pool_mutex,
    ));
}

#[inline]
pub(crate) fn max_block_high_for_plane(
    mb_to_bottom_edge: i32,
    subsampling_y: i32,
    bsize: BLOCK_SIZE,
) -> i32 {
    let mut max_blocks_high = i32::from(block_size_high[bsize as usize]);
    if mb_to_bottom_edge < 0 {
        max_blocks_high += mb_to_bottom_edge >> (3 + subsampling_y);
    }
    max_blocks_high >> MI_SIZE_LOG2
}

// SAFETY: caller guarantees `xd` points to an initialized `MACROBLOCKD` and
// `plane` is in `0..MAX_MB_PLANE`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn max_block_high(
    xd: *const MACROBLOCKD,
    bsize: BLOCK_SIZE,
    plane: i32,
) -> i32 {
    let xd_ref = &*xd;
    max_block_high_for_plane(
        xd_ref.mb_to_bottom_edge,
        xd_ref.plane[plane as usize].subsampling_y,
        bsize,
    )
}

#[inline]
pub(crate) fn max_block_wide_for_plane(
    mb_to_right_edge: i32,
    subsampling_x: i32,
    bsize: BLOCK_SIZE,
) -> i32 {
    c_assert!(
        (bsize as i32) < BLOCK_SIZES_ALL as i32,
        c"bsize < BLOCK_SIZES_ALL",
        c"upstream/aom/av1/common/av1_common_int.h",
        1569,
        c"max_block_wide"
    );
    let mut max_blocks_wide = i32::from(block_size_wide[bsize as usize]);
    if mb_to_right_edge < 0 {
        max_blocks_wide += mb_to_right_edge >> (3 + subsampling_x);
    }
    max_blocks_wide >> MI_SIZE_LOG2
}

// SAFETY: caller guarantees `xd` points to an initialized `MACROBLOCKD` and
// `plane` is in `0..MAX_MB_PLANE`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn max_block_wide(
    xd: *const MACROBLOCKD,
    bsize: BLOCK_SIZE,
    plane: i32,
) -> i32 {
    let xd_ref = &*xd;
    max_block_wide_for_plane(
        xd_ref.mb_to_right_edge,
        xd_ref.plane[plane as usize].subsampling_x,
        bsize,
    )
}

#[inline]
pub(crate) extern "C-unwind" fn partition_cdf_length(bsize: BLOCK_SIZE) -> i32 {
    if (bsize as i32) <= BLOCK_8X8 as i32 {
        PARTITION_TYPES as i32
    } else if bsize == BLOCK_128X128 {
        EXT_PARTITION_TYPES as i32 - 2
    } else {
        EXT_PARTITION_TYPES as i32
    }
}

#[inline]
pub(crate) fn partition_gather_horz_alike_slice(
    out: &mut [MaybeUninit<aom_cdf_prob>; 2],
    in_0: &[aom_cdf_prob],
    bsize: BLOCK_SIZE,
) {
    let mut acc = CDF_PROB_TOP;
    acc -= i32::from(cdf_element_prob_slice(in_0, PARTITION_HORZ as usize));
    acc -= i32::from(cdf_element_prob_slice(in_0, PARTITION_SPLIT as usize));
    acc -= i32::from(cdf_element_prob_slice(in_0, PARTITION_HORZ_A as usize));
    acc -= i32::from(cdf_element_prob_slice(in_0, PARTITION_HORZ_B as usize));
    acc -= i32::from(cdf_element_prob_slice(in_0, PARTITION_VERT_A as usize));
    if bsize != BLOCK_128X128 {
        acc -= i32::from(cdf_element_prob_slice(in_0, PARTITION_HORZ_4 as usize));
    }
    let acc_u16 = acc as aom_cdf_prob;
    out[0].write((CDF_PROB_TOP - i32::from(acc_u16)) as aom_cdf_prob);
    out[1].write((CDF_PROB_TOP - (1 << 15)) as aom_cdf_prob);
}

// SAFETY: caller guarantees `out` points to 2 writable (possibly uninitialized)
// `aom_cdf_prob` entries and `in_0` points to at least 8 (for `BLOCK_128X128`)
// or 10 (otherwise) readable `aom_cdf_prob` entries.
#[inline]
pub(crate) unsafe extern "C-unwind" fn partition_gather_horz_alike(
    out: *mut aom_cdf_prob,
    in_0: *const aom_cdf_prob,
    bsize: BLOCK_SIZE,
) {
    let in_len = if bsize == BLOCK_128X128 { 8 } else { 10 };
    let in_slice = core::slice::from_raw_parts(in_0, in_len);
    let out_arr = &mut *out.cast::<[MaybeUninit<aom_cdf_prob>; 2]>();
    partition_gather_horz_alike_slice(out_arr, in_slice, bsize);
}

#[inline]
pub(crate) fn partition_gather_vert_alike_slice(
    out: &mut [MaybeUninit<aom_cdf_prob>; 2],
    in_0: &[aom_cdf_prob],
    bsize: BLOCK_SIZE,
) {
    let mut acc = CDF_PROB_TOP;
    acc -= i32::from(cdf_element_prob_slice(in_0, PARTITION_VERT as usize));
    acc -= i32::from(cdf_element_prob_slice(in_0, PARTITION_SPLIT as usize));
    acc -= i32::from(cdf_element_prob_slice(in_0, PARTITION_HORZ_A as usize));
    acc -= i32::from(cdf_element_prob_slice(in_0, PARTITION_VERT_A as usize));
    acc -= i32::from(cdf_element_prob_slice(in_0, PARTITION_VERT_B as usize));
    if bsize != BLOCK_128X128 {
        acc -= i32::from(cdf_element_prob_slice(in_0, PARTITION_VERT_4 as usize));
    }
    let acc_u16 = acc as aom_cdf_prob;
    out[0].write((CDF_PROB_TOP - i32::from(acc_u16)) as aom_cdf_prob);
    out[1].write((CDF_PROB_TOP - (1 << 15)) as aom_cdf_prob);
}

// SAFETY: caller guarantees `out` points to 2 writable (possibly uninitialized)
// `aom_cdf_prob` entries and `in_0` points to at least 8 (for `BLOCK_128X128`)
// or 10 (otherwise) readable `aom_cdf_prob` entries.
#[inline]
pub(crate) unsafe extern "C-unwind" fn partition_gather_vert_alike(
    out: *mut aom_cdf_prob,
    in_0: *const aom_cdf_prob,
    bsize: BLOCK_SIZE,
) {
    let in_len = if bsize == BLOCK_128X128 { 8 } else { 10 };
    let in_slice = core::slice::from_raw_parts(in_0, in_len);
    let out_arr = &mut *out.cast::<[MaybeUninit<aom_cdf_prob>; 2]>();
    partition_gather_vert_alike_slice(out_arr, in_slice, bsize);
}

#[inline]
pub(crate) fn partition_plane_context_from_vals(
    above_val: PARTITION_CONTEXT,
    left_val: PARTITION_CONTEXT,
    bsize: BLOCK_SIZE,
) -> i32 {
    let bsl = i32::from(mi_size_wide_log2[bsize as usize])
        - i32::from(mi_size_wide_log2[BLOCK_8X8 as usize]);
    c_assert!(
        mi_size_wide_log2[bsize as usize] == mi_size_high_log2[bsize as usize],
        c"mi_size_wide_log2[bsize] == mi_size_high_log2[bsize]",
        c"upstream/aom/av1/common/av1_common_int.h",
        1550,
        c"partition_plane_context"
    );
    c_assert!(
        bsl >= 0,
        c"bsl >= 0",
        c"upstream/aom/av1/common/av1_common_int.h",
        1551,
        c"partition_plane_context"
    );
    let above = (i32::from(above_val) >> bsl) & 1;
    let left = (i32::from(left_val) >> bsl) & 1;
    left * 2 + above + bsl * PARTITION_PLOFFSET
}

// SAFETY: caller guarantees `xd` points to an initialized `MACROBLOCKD` and
// `xd.above_partition_context.offset(mi_col as isize)` is readable.
#[inline]
pub(crate) unsafe extern "C-unwind" fn partition_plane_context(
    xd: *const MACROBLOCKD,
    mi_row: i32,
    mi_col: i32,
    bsize: BLOCK_SIZE,
) -> i32 {
    let xd_ref = &*xd;
    let above_val = *xd_ref.above_partition_context.offset(mi_col as isize);
    let left_val = xd_ref.left_partition_context[(mi_row & MAX_MIB_MASK) as usize];
    partition_plane_context_from_vals(above_val, left_val, bsize)
}

// SAFETY: caller guarantees `xd` points to an initialized `MACROBLOCKD`,
// `*xd.mi` points to an initialized `MB_MODE_INFO`, `num_planes` is in
// `0..=MAX_MB_PLANE`, and `xd.above_entropy_context[i]` has valid storage at
// the plane's subsampled column offset.
#[inline]
pub(crate) unsafe extern "C-unwind" fn set_entropy_context(
    xd: *mut MACROBLOCKD,
    mi_row: i32,
    mi_col: i32,
    num_planes: i32,
) {
    let bsize = (**(*xd).mi).bsize;
    let mut row_offset = mi_row;
    let mut col_offset = mi_col;
    for i in 0..(num_planes as usize) {
        let ss_x = (*xd).plane[i].subsampling_x;
        let ss_y = (*xd).plane[i].subsampling_y;
        if ss_y != 0 && (mi_row & 0x1) != 0 && mi_size_high[bsize as usize] == 1 {
            row_offset = mi_row - 1;
        }
        if ss_x != 0 && (mi_col & 0x1) != 0 && mi_size_wide[bsize as usize] == 1 {
            col_offset = mi_col - 1;
        }
        let above_idx = (col_offset >> ss_x) as isize;
        let left_idx = ((row_offset & MAX_MIB_MASK) >> ss_y) as usize;
        (*xd).plane[i].above_entropy_context = (*xd).above_entropy_context[i].offset(above_idx);
        (*xd).plane[i].left_entropy_context = (&raw mut (*xd).left_entropy_context[i])
            .cast::<ENTROPY_CONTEXT>()
            .add(left_idx);
    }
}

// SAFETY: caller guarantees `mi_params` and `xd` point to initialized structs,
// and `mi_grid_base`, `mi_alloc`, and `tx_type_map` cover `(mi_row, mi_col)`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn set_mi_offsets(
    mi_params: *const CommonModeInfoParams,
    xd: *mut MACROBLOCKD,
    mi_row: i32,
    mi_col: i32,
) {
    let mp = &*mi_params;
    let xd_ref = &mut *xd;
    let mi_grid_offset = (mi_row as isize) * (mp.mi_stride as isize) + (mi_col as isize);
    let mi_alloc_offset = alloc_mi_idx(mp, mi_row, mi_col) as isize;
    let grid_slot = mp.mi_grid_base.offset(mi_grid_offset);
    *grid_slot = mp.mi_alloc.offset(mi_alloc_offset);
    xd_ref.mi = grid_slot;
    xd_ref.tx_type_map = mp.tx_type_map.offset(mi_grid_offset).cast::<u8>();
    xd_ref.tx_type_map_stride = mp.mi_stride;
}

#[allow(clippy::too_many_arguments)]
#[inline]
pub(crate) fn set_mi_row_col_fields(
    xd: &mut MACROBLOCKD,
    tile: &TileInfo,
    mi_row: i32,
    bh: i32,
    mi_col: i32,
    bw: i32,
    mi_rows: i32,
    mi_cols: i32,
) -> (i32, i32, bool) {
    xd.mb_to_top_edge = -(mi_row * (1 << 2) * 8);
    xd.mb_to_bottom_edge = (mi_rows - bh - mi_row) * (1 << 2) * 8;
    xd.mb_to_left_edge = -(mi_col * (1 << 2) * 8);
    xd.mb_to_right_edge = (mi_cols - bw - mi_col) * (1 << 2) * 8;
    xd.mi_row = mi_row;
    xd.mi_col = mi_col;
    xd.up_available = mi_row > tile.mi_row_start;
    let ss_x = xd.plane[1].subsampling_x;
    let ss_y = xd.plane[1].subsampling_y;
    xd.left_available = mi_col > tile.mi_col_start;
    xd.chroma_up_available = xd.up_available;
    xd.chroma_left_available = xd.left_available;
    if ss_x != 0 && bw < i32::from(mi_size_wide[BLOCK_8X8 as usize]) {
        xd.chroma_left_available = mi_col - 1 > tile.mi_col_start;
    }
    if ss_y != 0 && bh < i32::from(mi_size_high[BLOCK_8X8 as usize]) {
        xd.chroma_up_available = mi_row - 1 > tile.mi_row_start;
    }
    let chroma_ref = ((mi_row & 0x1) != 0 || (bh & 0x1) == 0 || ss_y == 0)
        && ((mi_col & 0x1) != 0 || (bw & 0x1) == 0 || ss_x == 0);
    xd.is_chroma_ref = chroma_ref;
    xd.height = bh as u8;
    xd.width = bw as u8;
    xd.is_last_vertical_rect = (xd.width < xd.height) && (((mi_col + bw) & (bh - 1)) == 0);
    xd.is_first_horizontal_rect = (xd.width > xd.height) && ((mi_row & (bw - 1)) == 0);
    (ss_x, ss_y, chroma_ref)
}

// SAFETY: caller guarantees `xd` and `tile` point to initialized structs, and
// `xd.mi` points into a valid MI grid with stride `xd.mi_stride` covering the
// above, left, and chroma neighbor positions whenever the corresponding
// availability flags hold.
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
    let xd_ref = &mut *xd;
    let (ss_x, ss_y, chroma_ref) =
        set_mi_row_col_fields(xd_ref, &*tile, mi_row, bh, mi_col, bw, mi_rows, mi_cols);
    let stride = xd_ref.mi_stride as isize;
    xd_ref.above_mbmi = if xd_ref.up_available {
        *xd_ref.mi.offset(-stride)
    } else {
        ptr::null_mut()
    };
    xd_ref.left_mbmi = if xd_ref.left_available {
        *xd_ref.mi.offset(-1)
    } else {
        ptr::null_mut()
    };
    if chroma_ref {
        let base_off = -((mi_row & ss_y) as isize) * stride - ((mi_col & ss_x) as isize);
        let base_mi = xd_ref.mi.offset(base_off);
        xd_ref.chroma_above_mbmi = if xd_ref.chroma_up_available {
            *base_mi.offset(-stride + ss_x as isize)
        } else {
            ptr::null_mut()
        };
        xd_ref.chroma_left_mbmi = if xd_ref.chroma_left_available {
            *base_mi.offset((ss_y as isize) * stride - 1)
        } else {
            ptr::null_mut()
        };
    }
}

#[inline]
pub(crate) fn set_plane_n4_ref(xd: &mut MACROBLOCKD, bw: i32, bh: i32, num_planes: i32) {
    for i in 0..(num_planes as usize) {
        let w = ((bw * MI_SIZE) >> xd.plane[i].subsampling_x) as u8;
        let h = ((bh * MI_SIZE) >> xd.plane[i].subsampling_y) as u8;
        xd.plane[i].width = w.max(4);
        xd.plane[i].height = h.max(4);
    }
}

// SAFETY: caller guarantees `xd` points to an initialized writable
// `MACROBLOCKD` and `num_planes` is in `0..=MAX_MB_PLANE`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn set_plane_n4(
    xd: *mut MACROBLOCKD,
    bw: i32,
    bh: i32,
    num_planes: i32,
) {
    set_plane_n4_ref(&mut *xd, bw, bh, num_planes);
}

#[inline]
pub(crate) fn set_sb_size_ref(seq_params: &mut SequenceHeader, sb_size: BLOCK_SIZE) {
    seq_params.sb_size = sb_size;
    seq_params.mib_size = i32::from(mi_size_wide[sb_size as usize]);
    seq_params.mib_size_log2 = i32::from(mi_size_wide_log2[sb_size as usize]);
}

// SAFETY: caller guarantees `seq_params` points to a valid writable
// `SequenceHeader`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn set_sb_size(
    seq_params: *mut SequenceHeader,
    sb_size: BLOCK_SIZE,
) {
    set_sb_size_ref(&mut *seq_params, sb_size);
}

// SAFETY: caller guarantees that when `len > 0`, `txfm_ctx` points to at least
// `len` writable (possibly uninitialized) `TXFM_CONTEXT` entries.
#[inline]
pub(crate) unsafe extern "C-unwind" fn set_txfm_ctx(
    txfm_ctx: *mut TXFM_CONTEXT,
    txs: u8,
    len: i32,
) {
    if len <= 0 {
        return;
    }
    let slice =
        core::slice::from_raw_parts_mut(txfm_ctx.cast::<MaybeUninit<TXFM_CONTEXT>>(), len as usize);
    slice.fill(MaybeUninit::new(txs as TXFM_CONTEXT));
}

#[inline]
pub(crate) fn txfm_ctx_dims(tx_size: TX_SIZE, n4_w: i32, n4_h: i32, skip: i32) -> (u8, u8) {
    if skip != 0 {
        ((n4_w * MI_SIZE) as u8, (n4_h * MI_SIZE) as u8)
    } else {
        (
            tx_size_wide[tx_size as usize] as u8,
            tx_size_high[tx_size as usize] as u8,
        )
    }
}

// SAFETY: caller guarantees `xd` points to an initialized `MACROBLOCKD` whose
// `above_txfm_context` has `n4_w` writable entries and `left_txfm_context` has
// `n4_h` writable entries.
#[inline]
pub(crate) unsafe extern "C-unwind" fn set_txfm_ctxs(
    tx_size: TX_SIZE,
    n4_w: i32,
    n4_h: i32,
    skip: i32,
    xd: *const MACROBLOCKD,
) {
    let (bw, bh) = txfm_ctx_dims(tx_size, n4_w, n4_h, skip);
    set_txfm_ctx((*xd).above_txfm_context, bw, n4_w);
    set_txfm_ctx((*xd).left_txfm_context, bh, n4_h);
}

#[inline]
pub(crate) fn txfm_partition_context_from_vals(
    above_val: TXFM_CONTEXT,
    left_val: TXFM_CONTEXT,
    bsize: BLOCK_SIZE,
    tx_size: TX_SIZE,
) -> i32 {
    let txw = tx_size_wide[tx_size as usize] as u8;
    let txh = tx_size_high[tx_size as usize] as u8;
    let above = i32::from(i32::from(above_val) < i32::from(txw));
    let left = i32::from(i32::from(left_val) < i32::from(txh));
    let mut category = (TX_SIZES as i32 - TX_8X8 as i32) * 6 - 3;
    if (tx_size as i32) <= TX_4X4 as i32 {
        return 0;
    }
    let max_dim = i32::from(block_size_wide[bsize as usize].max(block_size_high[bsize as usize]));
    let max_tx_size = get_sqr_tx_size(max_dim);
    if (max_tx_size as i32) >= TX_8X8 as i32 {
        category = i32::from(
            txsize_sqr_up_map[tx_size as usize] != max_tx_size
                && (max_tx_size as i32) > TX_8X8 as i32,
        ) + (TX_SIZES as i32 - 1 - max_tx_size as i32) * 2;
    }
    c_assert!(
        category != (TX_SIZES as i32 - TX_8X8 as i32) * 6 - 3,
        c"category != TXFM_PARTITION_CONTEXTS",
        c"upstream/aom/av1/common/av1_common_int.h",
        1769,
        c"txfm_partition_context"
    );
    category * 3 + above + left
}

// SAFETY: caller guarantees `above_ctx` and `left_ctx` point to readable
// `TXFM_CONTEXT` values.
#[inline]
pub(crate) unsafe extern "C-unwind" fn txfm_partition_context(
    above_ctx: *const TXFM_CONTEXT,
    left_ctx: *const TXFM_CONTEXT,
    bsize: BLOCK_SIZE,
    tx_size: TX_SIZE,
) -> i32 {
    txfm_partition_context_from_vals(*above_ctx, *left_ctx, bsize, tx_size)
}

// SAFETY: caller guarantees `above_ctx` has `mi_size_wide[txsize_to_bsize[txb_size]]`
// writable entries and `left_ctx` has `mi_size_high[txsize_to_bsize[txb_size]]`
// writable entries.
#[inline]
pub(crate) unsafe extern "C-unwind" fn txfm_partition_update(
    above_ctx: *mut TXFM_CONTEXT,
    left_ctx: *mut TXFM_CONTEXT,
    tx_size: TX_SIZE,
    txb_size: TX_SIZE,
) {
    let bsize = txsize_to_bsize[txb_size as usize];
    let bh = i32::from(mi_size_high[bsize as usize]);
    let bw = i32::from(mi_size_wide[bsize as usize]);
    let txw = tx_size_wide[tx_size as usize] as u8;
    let txh = tx_size_high[tx_size as usize] as u8;
    set_txfm_ctx(left_ctx, txh, bh);
    set_txfm_ctx(above_ctx, txw, bw);
}

// SAFETY: caller guarantees `pool` points to an initialized `BufferPool` whose
// `pool_mutex` is currently locked by this thread.
pub(crate) unsafe extern "C-unwind" fn unlock_buffer_pool(pool: *mut BufferPool) {
    crate::platform::sync_op(crate::platform::SyncOp::MutexUnlock(
        &raw mut (*pool).pool_mutex,
    ));
}

// SAFETY: caller guarantees `xd` points to an initialized writable
// `MACROBLOCKD` whose `above_partition_context` covers `mi_col..mi_col + bw`
// and `left_partition_context` covers `(mi_row & MAX_MIB_MASK)..+bh`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn update_ext_partition_context(
    xd: *mut MACROBLOCKD,
    mi_row: i32,
    mi_col: i32,
    subsize: BLOCK_SIZE,
    bsize: BLOCK_SIZE,
    partition: PARTITION_TYPE,
) {
    if (bsize as i32) < BLOCK_8X8 as i32 {
        return;
    }
    let hbs = i32::from(mi_size_wide[bsize as usize]) / 2;
    let bsize2 = get_partition_subsize(bsize, PARTITION_SPLIT as PARTITION_TYPE);
    match u32::from(partition) {
        PARTITION_SPLIT => {
            if bsize == BLOCK_8X8 {
                update_partition_context(xd, mi_row, mi_col, subsize, bsize);
            }
        }
        PARTITION_NONE | PARTITION_HORZ | PARTITION_VERT | PARTITION_HORZ_4 | PARTITION_VERT_4 => {
            update_partition_context(xd, mi_row, mi_col, subsize, bsize);
        }
        PARTITION_HORZ_A => {
            update_partition_context(xd, mi_row, mi_col, bsize2, subsize);
            update_partition_context(xd, mi_row + hbs, mi_col, subsize, subsize);
        }
        PARTITION_HORZ_B => {
            update_partition_context(xd, mi_row, mi_col, subsize, subsize);
            update_partition_context(xd, mi_row + hbs, mi_col, bsize2, subsize);
        }
        PARTITION_VERT_A => {
            update_partition_context(xd, mi_row, mi_col, bsize2, subsize);
            update_partition_context(xd, mi_row, mi_col + hbs, subsize, subsize);
        }
        PARTITION_VERT_B => {
            update_partition_context(xd, mi_row, mi_col, subsize, subsize);
            update_partition_context(xd, mi_row, mi_col + hbs, bsize2, subsize);
        }
        _ => {
            c_assert!(
                false,
                c"0 && \"Invalid partition type\"",
                c"upstream/aom/av1/common/av1_common_int.h",
                1536,
                c"update_ext_partition_context"
            );
        }
    }
}

// SAFETY: caller guarantees `xd` points to an initialized writable
// `MACROBLOCKD`, `xd.above_partition_context.offset(mi_col as isize)` has
// `mi_size_wide[bsize]` writable entries, and
// `(mi_row & MAX_MIB_MASK) + mi_size_high[bsize] <= 32`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn update_partition_context(
    xd: *mut MACROBLOCKD,
    mi_row: i32,
    mi_col: i32,
    subsize: BLOCK_SIZE,
    bsize: BLOCK_SIZE,
) {
    let xd_ref = &mut *xd;
    let bw = usize::from(mi_size_wide[bsize as usize]);
    let bh = usize::from(mi_size_high[bsize as usize]);
    let entry = partition_context_lookup[subsize as usize];
    if bw > 0 {
        let above = core::slice::from_raw_parts_mut(
            xd_ref
                .above_partition_context
                .offset(mi_col as isize)
                .cast::<MaybeUninit<PARTITION_CONTEXT>>(),
            bw,
        );
        above.fill(MaybeUninit::new(entry.above as c_char));
    }
    let left_start = (mi_row & MAX_MIB_MASK) as usize;
    xd_ref.left_partition_context[left_start..left_start + bh].fill(entry.left as c_char);
}

#[derive(Copy, Clone, Debug, Eq, PartialEq)]
pub(crate) struct AboveContextZeroLayout {
    pub aligned_width: usize,
    pub offset_y: isize,
    pub width_y: usize,
    pub offset_uv: isize,
    pub width_uv: usize,
}

#[inline]
pub(crate) fn above_context_zero_layout(
    mi_col_start: i32,
    mi_col_end: i32,
    mib_size_log2: i32,
    subsampling_x: i32,
) -> AboveContextZeroLayout {
    let width = mi_col_end - mi_col_start;
    let mask = (1 << mib_size_log2) - 1;
    let aligned_width = (width + mask) & !mask;
    let offset_y = mi_col_start;
    let width_y = aligned_width;
    let offset_uv = offset_y >> subsampling_x;
    let width_uv = width_y >> subsampling_x;
    AboveContextZeroLayout {
        aligned_width: aligned_width as usize,
        offset_y: offset_y as isize,
        width_y: width_y as usize,
        offset_uv: offset_uv as isize,
        width_uv: width_uv as usize,
    }
}

// SAFETY: caller guarantees `cm` (including `cm.seq_params`) and `xd` point to
// initialized structs, and `cm.above_contexts` buffers for `tile_row` cover
// the aligned tile column range `[mi_col_start, mi_col_start + aligned_width)`
// (and subsampled range for chroma planes when `num_planes > 1` and non-null).
// Only shared references to `seq_params` and `above_contexts` are formed so
// concurrent tile workers may zero disjoint ranges in `cm.above_contexts`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn av1_zero_above_context(
    cm: *mut AV1_COMMON,
    xd: *const MACROBLOCKD,
    mi_col_start: i32,
    mi_col_end: i32,
    tile_row: i32,
) {
    let seq_params = &*(*cm).seq_params;
    let num_planes = num_planes_from_seq(seq_params);
    let layout = above_context_zero_layout(
        mi_col_start,
        mi_col_end,
        seq_params.mib_size_log2,
        seq_params.subsampling_x,
    );
    let row = tile_row as isize;
    let above_contexts = &(*cm).above_contexts;

    if layout.width_y > 0 {
        let y_ent = core::slice::from_raw_parts_mut(
            (*above_contexts.entropy[0].offset(row))
                .offset(layout.offset_y)
                .cast::<MaybeUninit<ENTROPY_CONTEXT>>(),
            layout.width_y,
        );
        y_ent.fill(MaybeUninit::new(0));
    }

    if num_planes > 1 {
        let u_ptr = *above_contexts.entropy[1].offset(row);
        let v_ptr = *above_contexts.entropy[2].offset(row);
        if !u_ptr.is_null() && !v_ptr.is_null() {
            if layout.width_uv > 0 {
                let u_ent = core::slice::from_raw_parts_mut(
                    u_ptr
                        .offset(layout.offset_uv)
                        .cast::<MaybeUninit<ENTROPY_CONTEXT>>(),
                    layout.width_uv,
                );
                u_ent.fill(MaybeUninit::new(0));
                let v_ent = core::slice::from_raw_parts_mut(
                    v_ptr
                        .offset(layout.offset_uv)
                        .cast::<MaybeUninit<ENTROPY_CONTEXT>>(),
                    layout.width_uv,
                );
                v_ent.fill(MaybeUninit::new(0));
            }
        } else {
            aom_internal_error(
                (*xd).error_info,
                AOM_CODEC_CORRUPT_FRAME,
                c"Invalid value of planes".as_ptr(),
            );
        }
    }

    if layout.aligned_width > 0 {
        let part = core::slice::from_raw_parts_mut(
            (*above_contexts.partition.offset(row))
                .offset(mi_col_start as isize)
                .cast::<MaybeUninit<PARTITION_CONTEXT>>(),
            layout.aligned_width,
        );
        part.fill(MaybeUninit::new(0));
        let txfm = core::slice::from_raw_parts_mut(
            (*above_contexts.txfm.offset(row))
                .offset(mi_col_start as isize)
                .cast::<MaybeUninit<TXFM_CONTEXT>>(),
            layout.aligned_width,
        );
        txfm.fill(MaybeUninit::new(
            tx_size_wide[TX_SIZES_LARGEST as usize] as TXFM_CONTEXT,
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mi_size_and_sqr_tx_size() {
        assert_eq!(calc_mi_size(0), 0);
        assert_eq!(calc_mi_size(1), 32);
        assert_eq!(calc_mi_size(32), 32);
        assert_eq!(calc_mi_size(33), 64);
        assert_eq!(get_sqr_tx_size(128), TX_64X64 as TX_SIZE);
        assert_eq!(get_sqr_tx_size(64), TX_64X64 as TX_SIZE);
        assert_eq!(get_sqr_tx_size(32), TX_32X32 as TX_SIZE);
        assert_eq!(get_sqr_tx_size(16), TX_16X16 as TX_SIZE);
        assert_eq!(get_sqr_tx_size(8), TX_8X8 as TX_SIZE);
        assert_eq!(get_sqr_tx_size(4), TX_4X4 as TX_SIZE);
    }

    #[test]
    fn seq_level_and_partition_helpers() {
        assert_eq!(is_valid_seq_level_idx(SEQ_LEVEL_2_0 as AV1_LEVEL), 1);
        assert_eq!(is_valid_seq_level_idx(SEQ_LEVEL_2_2 as AV1_LEVEL), 0);
        assert_eq!(is_valid_seq_level_idx(SEQ_LEVEL_5_0 as AV1_LEVEL), 1);
        assert_eq!(is_valid_seq_level_idx(SEQ_LEVEL_7_0 as AV1_LEVEL), 0);
        assert_eq!(is_valid_seq_level_idx(SEQ_LEVEL_MAX as AV1_LEVEL), 1);

        assert_eq!(partition_cdf_length(BLOCK_8X8), 4);
        assert_eq!(partition_cdf_length(BLOCK_16X16), 10);
        assert_eq!(partition_cdf_length(BLOCK_128X128), 8);

        assert_eq!(
            classify_partition(
                BLOCK_16X16,
                BLOCK_16X16,
                false,
                || unreachable!(),
                || unreachable!(),
            ),
            PARTITION_NONE as PARTITION_TYPE
        );
        assert_eq!(
            classify_partition(
                BLOCK_16X16,
                BLOCK_16X8,
                true,
                || unreachable!(),
                || BLOCK_16X8,
            ),
            PARTITION_HORZ as PARTITION_TYPE
        );
        assert_eq!(
            classify_partition(
                BLOCK_16X16,
                BLOCK_16X8,
                true,
                || unreachable!(),
                || BLOCK_8X8,
            ),
            PARTITION_HORZ_B as PARTITION_TYPE
        );
        assert_eq!(
            classify_partition(
                BLOCK_16X16,
                BLOCK_8X8,
                true,
                || unreachable!(),
                || BLOCK_16X8,
            ),
            PARTITION_HORZ_A as PARTITION_TYPE
        );
        assert_eq!(
            classify_partition(BLOCK_16X16, BLOCK_8X8, true, || BLOCK_8X16, || BLOCK_8X8,),
            PARTITION_VERT_A as PARTITION_TYPE
        );
        assert_eq!(
            classify_partition(
                BLOCK_16X16,
                BLOCK_8X16,
                true,
                || BLOCK_8X8,
                || unreachable!(),
            ),
            PARTITION_VERT_B as PARTITION_TYPE
        );
        assert_eq!(
            classify_partition(
                BLOCK_16X16,
                BLOCK_16X4,
                true,
                || unreachable!(),
                || unreachable!(),
            ),
            PARTITION_HORZ_4 as PARTITION_TYPE
        );
        assert_eq!(
            classify_partition(
                BLOCK_16X16,
                BLOCK_4X16,
                true,
                || unreachable!(),
                || unreachable!(),
            ),
            PARTITION_VERT_4 as PARTITION_TYPE
        );
    }

    #[test]
    fn cdf_and_gather_alike() {
        let cdf: [aom_cdf_prob; 10] = [
            30000, 27000, 24000, 20000, 17000, 14000, 11000, 8000, 4000, 0,
        ];
        assert_eq!(cdf_element_prob_slice(&cdf, 0), 2768);
        assert_eq!(cdf_element_prob_slice(&cdf, 1), 3000);
        assert_eq!(cdf_element_prob_slice(&cdf, 9), 4000);

        let mut out = [MaybeUninit::uninit(); 2];
        partition_gather_horz_alike_slice(&mut out, &cdf, BLOCK_16X16);
        // Sum of HORZ(3000) + SPLIT(4000) + HORZ_A(3000) + HORZ_B(3000) + VERT_A(3000) + HORZ_4(4000) = 20000
        assert_eq!(unsafe { out[0].assume_init() }, 20000);
        assert_eq!(unsafe { out[1].assume_init() }, 0);

        partition_gather_vert_alike_slice(&mut out, &cdf, BLOCK_128X128);
        // Sum of VERT(3000) + SPLIT(4000) + HORZ_A(3000) + VERT_A(3000) + VERT_B(3000) = 16000
        assert_eq!(unsafe { out[0].assume_init() }, 16000);
        assert_eq!(unsafe { out[1].assume_init() }, 0);
    }

    #[test]
    fn above_context_layout_alignment() {
        let layout = above_context_zero_layout(16, 30, 4, 1);
        assert_eq!(
            layout,
            AboveContextZeroLayout {
                aligned_width: 16,
                offset_y: 16,
                width_y: 16,
                offset_uv: 8,
                width_uv: 8,
            }
        );
    }

    #[test]
    fn av1_zero_above_context_concurrent_tile_workers() {
        #[derive(Copy, Clone)]
        struct SendCm(*mut AV1_COMMON);
        impl SendCm {
            fn as_ptr(self) -> *mut AV1_COMMON {
                self.0
            }
        }
        // SAFETY: test threads zero strictly disjoint column slices inside `above_contexts`.
        unsafe impl Send for SendCm {}

        #[derive(Copy, Clone)]
        struct SendXd(*const MACROBLOCKD);
        impl SendXd {
            fn as_ptr(self) -> *const MACROBLOCKD {
                self.0
            }
        }
        // SAFETY: `xd` is read-only and never mutated during the test.
        unsafe impl Send for SendXd {}

        // SAFETY: `SequenceHeader`, `AV1_COMMON`, and `MACROBLOCKD` are C-layout POD structs.
        let mut seq: SequenceHeader = unsafe { core::mem::zeroed() };
        seq.mib_size_log2 = 4; // 16 MIs per superblock
        seq.subsampling_x = 1;
        seq.monochrome = 0;

        let mut y_ent = [9 as ENTROPY_CONTEXT; 32];
        let mut u_ent = [9 as ENTROPY_CONTEXT; 16];
        let mut v_ent = [9 as ENTROPY_CONTEXT; 16];
        let mut part = [9 as PARTITION_CONTEXT; 32];
        let mut txfm = [9 as TXFM_CONTEXT; 32];

        let mut y_rows = [y_ent.as_mut_ptr()];
        let mut u_rows = [u_ent.as_mut_ptr()];
        let mut v_rows = [v_ent.as_mut_ptr()];
        let mut part_rows = [part.as_mut_ptr()];
        let mut txfm_rows = [txfm.as_mut_ptr()];

        let mut cm: AV1_COMMON = unsafe { core::mem::zeroed() };
        cm.seq_params = &raw mut seq;
        cm.above_contexts.entropy[0] = y_rows.as_mut_ptr();
        cm.above_contexts.entropy[1] = u_rows.as_mut_ptr();
        cm.above_contexts.entropy[2] = v_rows.as_mut_ptr();
        cm.above_contexts.partition = part_rows.as_mut_ptr();
        cm.above_contexts.txfm = txfm_rows.as_mut_ptr();

        let xd: MACROBLOCKD = unsafe { core::mem::zeroed() };
        let cm_ptr = SendCm(&raw mut cm);
        let xd_ptr = SendXd(&raw const xd);

        std::thread::scope(|s| {
            let t1 = s.spawn(move || {
                // SAFETY: columns 0..16 are disjoint from columns 16..32.
                unsafe { av1_zero_above_context(cm_ptr.as_ptr(), xd_ptr.as_ptr(), 0, 16, 0) };
            });
            let t2 = s.spawn(move || {
                // SAFETY: columns 16..32 are disjoint from columns 0..16.
                unsafe { av1_zero_above_context(cm_ptr.as_ptr(), xd_ptr.as_ptr(), 16, 32, 0) };
            });
            t1.join().unwrap();
            t2.join().unwrap();
        });

        assert_eq!(y_ent, [0 as ENTROPY_CONTEXT; 32]);
        assert_eq!(u_ent, [0 as ENTROPY_CONTEXT; 16]);
        assert_eq!(v_ent, [0 as ENTROPY_CONTEXT; 16]);
        assert_eq!(part, [0 as PARTITION_CONTEXT; 32]);
        assert_eq!(
            txfm,
            [tx_size_wide[TX_SIZES_LARGEST as usize] as TXFM_CONTEXT; 32]
        );
    }

    #[test]
    fn set_entropy_context_preserves_multi_element_provenance() {
        // SAFETY: `MACROBLOCKD` and `MB_MODE_INFO` are C-layout POD structs.
        let mut xd: MACROBLOCKD = unsafe { core::mem::zeroed() };
        let mut mbmi: MB_MODE_INFO = unsafe { core::mem::zeroed() };
        mbmi.bsize = BLOCK_16X16;
        let mut mi_ptr: *mut MB_MODE_INFO = &raw mut mbmi;
        xd.mi = &raw mut mi_ptr;
        xd.plane[1].subsampling_x = 1;
        xd.plane[1].subsampling_y = 1;
        xd.plane[2].subsampling_x = 1;
        xd.plane[2].subsampling_y = 1;

        let mut above_y = [0 as ENTROPY_CONTEXT; 32];
        let mut above_u = [0 as ENTROPY_CONTEXT; 16];
        let mut above_v = [0 as ENTROPY_CONTEXT; 16];
        let above_y_ptr = above_y.as_mut_ptr();
        let above_u_ptr = above_u.as_mut_ptr();
        let above_v_ptr = above_v.as_mut_ptr();
        xd.above_entropy_context[0] = above_y_ptr;
        xd.above_entropy_context[1] = above_u_ptr;
        xd.above_entropy_context[2] = above_v_ptr;
        xd.is_chroma_ref = true;

        let xd_ptr = &raw mut xd;
        // SAFETY: `xd_ptr` has valid `mi` and above/left context buffers; all
        // accesses before `av1_reset_entropy_context` go through `xd_ptr` and
        // `above_y_ptr` so raw-pointer provenance stays valid under Miri.
        unsafe {
            set_entropy_context(xd_ptr, 4, 8, 3);
            // Write 4 consecutive entries through the stored `left_entropy_context` pointer
            // (which starts at index 4 in `xd.left_entropy_context[0]`).
            for k in 0..4isize {
                *(*xd_ptr).plane[0].left_entropy_context.offset(k) = (10 + k) as ENTROPY_CONTEXT;
            }
            // Write 2 consecutive chroma entries starting at index 2 in `xd.left_entropy_context[1]`.
            for k in 0..2isize {
                *(*xd_ptr).plane[1].left_entropy_context.offset(k) = (20 + k) as ENTROPY_CONTEXT;
            }
            assert_eq!(
                core::slice::from_raw_parts((*xd_ptr).plane[0].left_entropy_context, 4),
                &[10, 11, 12, 13]
            );
            assert_eq!(
                core::slice::from_raw_parts((*xd_ptr).plane[1].left_entropy_context, 2),
                &[20, 21]
            );

            // Also exercise `av1_set_entropy_contexts` and `av1_reset_entropy_context`
            // writing through `xd.plane[i].left_entropy_context` back into `xd`.
            crate::av1::common::blockd::av1_set_entropy_contexts(
                xd_ptr.cast_const(),
                &raw mut (*xd_ptr).plane[0],
                0,
                BLOCK_16X16,
                TX_8X8 as TX_SIZE,
                1,
                0,
                0,
            );
            assert_eq!(
                core::slice::from_raw_parts((*xd_ptr).plane[0].left_entropy_context, 2),
                &[1, 1]
            );
            assert_eq!(core::slice::from_raw_parts(above_y_ptr.add(8), 2), &[1, 1]);
            crate::av1::common::blockd::av1_reset_entropy_context(xd_ptr, BLOCK_16X16, 3);
        }
        assert_eq!(&xd.left_entropy_context[0][4..8], &[0, 0, 0, 0]);
        assert_eq!(&xd.left_entropy_context[1][2..4], &[0, 0]);
        assert_eq!(&above_y[8..12], &[0, 0, 0, 0]);
    }

    #[test]
    fn get_partition_lazily_dereferences_neighbors() {
        // SAFETY: `AV1_COMMON` and `MB_MODE_INFO` are C-layout POD structs.
        let mut cm: AV1_COMMON = unsafe { core::mem::zeroed() };
        let mut mbmi: MB_MODE_INFO = unsafe { core::mem::zeroed() };
        let mbmi_ptr = &raw mut mbmi;
        // Fill unused neighbor slots with a non-null dangling pointer to verify
        // those slots are never dereferenced on branches that do not inspect them.
        let mut grid = [core::ptr::without_provenance_mut::<MB_MODE_INFO>(0x10); 64];
        grid[0] = mbmi_ptr;
        cm.mi_params.mi_rows = 8;
        cm.mi_params.mi_cols = 8;
        cm.mi_params.mi_stride = 8;
        cm.mi_params.mi_grid_base = grid.as_mut_ptr();

        // SAFETY: slot (0, 0) points to `mbmi_ptr`; unused right/below slots are
        // never read for `PARTITION_NONE`, `PARTITION_HORZ_4`, or `PARTITION_VERT_4`.
        unsafe {
            (*mbmi_ptr).bsize = BLOCK_16X16;
            assert_eq!(
                get_partition(&raw const cm, 0, 0, BLOCK_16X16),
                PARTITION_NONE as PARTITION_TYPE
            );
            (*mbmi_ptr).bsize = BLOCK_16X4;
            assert_eq!(
                get_partition(&raw const cm, 0, 0, BLOCK_16X16),
                PARTITION_HORZ_4 as PARTITION_TYPE
            );
            (*mbmi_ptr).bsize = BLOCK_4X16;
            assert_eq!(
                get_partition(&raw const cm, 0, 0, BLOCK_16X16),
                PARTITION_VERT_4 as PARTITION_TYPE
            );
        }
    }

    #[test]
    fn assign_cur_frame_new_fb_updates_refcounts_without_aliasing() {
        // SAFETY: `AV1_COMMON`, `BufferPool`, and `RefCntBuffer` are C-layout POD structs.
        let mut pool: BufferPool = unsafe { core::mem::zeroed() };
        let mut bufs: [RefCntBuffer; 2] = unsafe { core::mem::zeroed() };
        bufs[0].ref_count = 1;
        bufs[1].ref_count = 0;
        bufs[1].interp_filter_selected = [1, 2, 3, 4];
        let bufs_ptr = bufs.as_mut_ptr();
        pool.frame_bufs = bufs_ptr;
        pool.num_frame_bufs = 2;

        let pool_ptr = &raw mut pool;
        let mut cm: AV1_COMMON = unsafe { core::mem::zeroed() };
        cm.buffer_pool = pool_ptr;
        cm.cur_frame = bufs_ptr;

        // SAFETY: initialize `pool_mutex`, call `assign_cur_frame_new_fb`, and destroy the mutex,
        // accessing `bufs` and `pool` solely through `bufs_ptr` and `pool_ptr`.
        unsafe {
            crate::platform::sync_op(crate::platform::SyncOp::MutexInit(
                &raw mut (*pool_ptr).pool_mutex,
                ptr::null(),
            ));
            let new_fb = assign_cur_frame_new_fb(&raw mut cm);
            assert_eq!(new_fb, bufs_ptr);
            // Note: buffer 0 had its ref_count decremented to 0 first, so `get_free_fb`
            // picks buffer 0 again with ref_count == 1. Now keep buffer 0 referenced twice
            // so `assign_cur_frame_new_fb` moves `cur_frame` to buffer 1.
            (*bufs_ptr).ref_count = 2;
            let second_fb = assign_cur_frame_new_fb(&raw mut cm);
            let buf1_ptr = bufs_ptr.add(1);
            assert_eq!(second_fb, buf1_ptr);
            assert_eq!(cm.cur_frame, buf1_ptr);
            assert_eq!((*bufs_ptr).ref_count, 1);
            assert_eq!((*buf1_ptr).ref_count, 1);
            assert_eq!((*buf1_ptr).interp_filter_selected, [0; 4]);
            crate::platform::sync_op(crate::platform::SyncOp::MutexDestroy(
                &raw mut (*pool_ptr).pool_mutex,
            ));
        }
    }
}
