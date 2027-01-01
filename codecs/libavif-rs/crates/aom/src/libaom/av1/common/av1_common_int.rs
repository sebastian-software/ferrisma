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

use core::ffi::{c_char, CStr};
use core::mem::{size_of, MaybeUninit};
use core::ptr;
use core::slice::{from_raw_parts, from_raw_parts_mut};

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
        (
            (*(*cm).cur_frame).ref_count -= 1,
            (*cm).cur_frame = ptr::null_mut(),
        );
    }
    let idx = get_free_fb(cm);
    if idx == INVALID_IDX {
        return ptr::null_mut();
    }
    let cur = (*(*cm).buffer_pool).frame_bufs.offset(idx as isize);
    (
        (*cm).cur_frame = cur,
        (*cur).interp_filter_selected = [0; 4],
    );
    (
        aom_invalidate_pyramid((*cur).buf.y_pyramid),
        av1_invalidate_corner_list((*cur).buf.corners),
    );
    cur
}

#[inline]
fn assert_ref_count_pos(rc: i32) {
    c_assert!(
        rc > 0,
        c"old_ptr->ref_count > 0",
        c"upstream/aom/av1/common/av1_common_int.h",
        1166,
        c"assign_frame_buffer_p"
    );
}

// SAFETY: caller guarantees `lhs_ptr` points to a valid writable `*mut RefCntBuffer`
// slot (null or live with `ref_count > 0`), and `rhs_ptr` points to a live `RefCntBuffer`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn assign_frame_buffer_p(
    lhs: *mut *mut RefCntBuffer,
    rhs: *mut RefCntBuffer,
) {
    let old = *lhs;
    if !old.is_null() {
        assert_ref_count_pos((*old).ref_count);
        (*old).ref_count -= 1;
    }
    (*lhs = rhs, (*rhs).ref_count += 1);
}

// SAFETY: caller guarantees `ctx` and `xd` are valid, `np` in `0..=MAX_MB_PLANE`,
// and each row-pointer array has a readable entry at `row`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn av1_init_above_context(
    ctx: *mut CommonContexts,
    np: i32,
    row: i32,
    xd: *mut MACROBLOCKD,
) {
    let r = row as isize;
    for i in 0..np as usize {
        (*xd).above_entropy_context[i] = *(*ctx).entropy[i].offset(r);
    }
    ((*xd).above_partition_context, (*xd).above_txfm_context) =
        (*(*ctx).partition.offset(r), *(*ctx).txfm.offset(r));
}

#[inline]
pub(crate) fn num_planes_from_seq(seq_params: &SequenceHeader) -> i32 {
    if seq_params.monochrome != 0 {
        1
    } else {
        MAX_MB_PLANE
    }
}

// SAFETY: caller guarantees `cm` and `cm.seq_params` point to initialized structs.
#[inline]
pub(crate) unsafe extern "C-unwind" fn av1_num_planes(cm: *const AV1_COMMON) -> i32 {
    if (*(*cm).seq_params).monochrome != 0 {
        1
    } else {
        MAX_MB_PLANE
    }
}

#[inline]
fn zero_left_context_fields(
    ent: &mut [[ENTROPY_CONTEXT; 32]; 3],
    part: &mut [PARTITION_CONTEXT; 32],
    txfm: &mut [TXFM_CONTEXT; 32],
) {
    *ent = [[0; 32]; 3];
    *part = [0; 32];
    txfm.fill(tx_size_high[TX_SIZES_LARGEST as usize] as TXFM_CONTEXT);
}

// SAFETY: caller guarantees `xd` points to a valid writable `MACROBLOCKD`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn av1_zero_left_context(xd: *mut MACROBLOCKD) {
    zero_left_context_fields(
        &mut *(&raw mut (*xd).left_entropy_context),
        &mut *(&raw mut (*xd).left_partition_context),
        &mut *(&raw mut (*xd).left_txfm_context_buffer),
    );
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

struct MvOomSpec {
    dbg: &'static CStr,
    rel: &'static CStr,
    line: u32,
}
const OOM_MVS: MvOomSpec = MvOomSpec {
    dbg: c"Failed to allocate buf->mvs at %s:%d",
    rel: c"Failed to allocate buf->mvs",
    line: 1250,
};
const OOM_SEG: MvOomSpec = MvOomSpec {
    dbg: c"Failed to allocate buf->seg_map at %s:%d",
    rel: c"Failed to allocate buf->seg_map",
    line: 1255,
};
const OOM_TPL: MvOomSpec = MvOomSpec {
    dbg: c"Failed to allocate cm->tpl_mvs at %s:%d",
    rel: c"Failed to allocate cm->tpl_mvs",
    line: 1264,
};

#[inline]
fn ensure_mv_buffer_plan(
    need_buf: bool,
    need_tpl: bool,
    rows: i32,
    cols: i32,
    stride: i32,
    mut step: impl FnMut(usize, usize, usize, MvOomSpec),
) {
    let (mvs_n, seg_n, tpl_sz) = mv_buffer_counts(rows, cols, stride);
    if need_buf {
        step(0, mvs_n, size_of::<MV_REF>(), OOM_MVS);
        step(1, seg_n, size_of::<u8>(), OOM_SEG);
    }
    if need_tpl {
        step(2, tpl_sz as usize, size_of::<TPL_MV_REF>(), OOM_TPL);
    }
}

#[inline]
fn assert_mv_setjmp(setjmp: i32, line: u32) {
    c_assert!(
        setjmp != 0,
        c"((cm)->error)->setjmp",
        c"upstream/aom/av1/common/av1_common_int.h",
        line,
        c"ensure_mv_buffer"
    );
}

// SAFETY: caller guarantees `buf` and `cm` point to initialized writable structs,
// `cm.error` has an active `setjmp` frame when allocating, and any existing
// `buf.mvs`, `buf.seg_map`, or `cm.tpl_mvs` were allocated by `aom_calloc` (or null).
#[inline]
pub(crate) unsafe extern "C-unwind" fn ensure_mv_buffer(
    buf: *mut RefCntBuffer,
    cm: *mut AV1_COMMON,
) {
    let (r, c, st) = (
        (*cm).mi_params.mi_rows,
        (*cm).mi_params.mi_cols,
        (*cm).mi_params.mi_stride,
    );
    let nb = (*buf).mvs.is_null()
        || (*buf).seg_map.is_null()
        || (*buf).mi_rows != r
        || (*buf).mi_cols != c;
    let tpl_sz = mv_buffer_counts(r, c, st).2;
    let nt = (*cm).tpl_mvs.is_null() || (*cm).tpl_mvs_mem_size < tpl_sz;
    ensure_mv_buffer_plan(nb, nt, r, c, st, |k, n, sz, s| {
        let slot: *mut *mut core::ffi::c_void = match k {
            0 => {
                ((*buf).mi_rows, (*buf).mi_cols) = (r, c);
                (&raw mut (*buf).mvs).cast()
            }
            1 => (&raw mut (*buf).seg_map).cast(),
            _ => (&raw mut (*cm).tpl_mvs).cast(),
        };
        (aom_free(*slot), *slot = ptr::null_mut());
        assert_mv_setjmp((*(*cm).error).setjmp, s.line);
        let p = aom_calloc(n, sz);
        if p.is_null() {
            let f = c"upstream/aom/av1/common/av1_common_int.h".as_ptr();
            if cfg!(debug_assertions) {
                aom_internal_error((*cm).error, AOM_CODEC_MEM_ERROR, s.dbg.as_ptr(), f, s.line);
            } else {
                aom_internal_error((*cm).error, AOM_CODEC_MEM_ERROR, s.rel.as_ptr());
            }
        }
        *slot = p;
        if k == 2 {
            (*cm).tpl_mvs_mem_size = tpl_sz;
        }
    });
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
    i32::from(matches!(
        u32::from((*cm).current_frame.frame_type),
        KEY_FRAME | INTRA_ONLY_FRAME
    ))
}

#[inline]
pub(crate) fn is_sframe(cm: &AV1_COMMON) -> bool {
    u32::from(cm.current_frame.frame_type) == S_FRAME
}

// SAFETY: caller guarantees `cm` points to an initialized `AV1_COMMON`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn frame_is_sframe(cm: *const AV1_COMMON) -> i32 {
    i32::from(u32::from((*cm).current_frame.frame_type) == S_FRAME)
}

#[inline]
pub(crate) fn might_allow_ref_frame_mvs(cm: &AV1_COMMON, seq_params: &SequenceHeader) -> bool {
    !cm.features.error_resilient_mode
        && seq_params.order_hint_info.enable_ref_frame_mvs != 0
        && seq_params.order_hint_info.enable_order_hint != 0
        && !is_intra_only_frame(cm)
}

// SAFETY: caller guarantees `cm` is initialized and `cm.seq_params` is valid when not error-resilient.
#[inline]
pub(crate) unsafe extern "C-unwind" fn frame_might_allow_ref_frame_mvs(
    cm: *const AV1_COMMON,
) -> i32 {
    if (*cm).features.error_resilient_mode {
        return 0;
    }
    let oh = (*(*cm).seq_params).order_hint_info;
    i32::from(
        oh.enable_ref_frame_mvs != 0 && oh.enable_order_hint != 0 && frame_is_intra_only(cm) == 0,
    )
}

#[inline]
pub(crate) fn might_allow_warped_motion(cm: &AV1_COMMON, seq_params: &SequenceHeader) -> bool {
    !cm.features.error_resilient_mode
        && !is_intra_only_frame(cm)
        && seq_params.enable_warped_motion != 0
}

// SAFETY: caller guarantees `cm` is initialized and `cm.seq_params` is valid when checked.
#[inline]
pub(crate) unsafe extern "C-unwind" fn frame_might_allow_warped_motion(
    cm: *const AV1_COMMON,
) -> i32 {
    i32::from(
        !(*cm).features.error_resilient_mode
            && frame_is_intra_only(cm) == 0
            && (*(*cm).seq_params).enable_warped_motion != 0,
    )
}

// SAFETY: caller guarantees `mp` points to an initialized `CommonModeInfoParams`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn get_alloc_mi_idx(
    mp: *const CommonModeInfoParams,
    r: i32,
    c: i32,
) -> i32 {
    let d = i32::from(mi_size_wide[(*mp).mi_alloc_bsize as usize]);
    (r / d) * (*mp).mi_alloc_stride + (c / d)
}

#[inline]
fn claim_free_fb(bufs: &mut [RefCntBuffer]) -> i32 {
    for (idx, fb) in bufs.iter_mut().enumerate() {
        if fb.ref_count == 0 {
            if fb.buf.use_external_reference_buffers != 0 {
                fb.buf.c2rust_unnamed_4 = yv12_buffer_config_buffers {
                    buffers: fb.buf.store_buf_adr,
                };
                fb.buf.use_external_reference_buffers = 0;
            }
            fb.ref_count = 1;
            return idx as i32;
        }
    }
    c_assert!(
        false,
        c"0 && \"Ran out of free frame buffers. Likely a reference leak.\"",
        c"upstream/aom/av1/common/av1_common_int.h",
        1131,
        c"get_free_fb"
    );
    INVALID_IDX
}

// SAFETY: caller guarantees `cm` has an initialized `buffer_pool` with `num_frame_bufs` entries.
#[inline]
pub(crate) unsafe extern "C-unwind" fn get_free_fb(cm: *mut AV1_COMMON) -> i32 {
    let pool = (*cm).buffer_pool;
    lock_buffer_pool(pool);
    let n = usize::from((*pool).num_frame_bufs);
    let found = claim_free_fb(if n == 0 {
        &mut []
    } else {
        from_raw_parts_mut((*pool).frame_bufs, n)
    });
    unlock_buffer_pool(pool);
    found
}

// SAFETY: caller guarantees `mp` points to an initialized `CommonModeInfoParams`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn get_mi_grid_idx(
    mp: *const CommonModeInfoParams,
    r: i32,
    c: i32,
) -> i32 {
    r * (*mp).mi_stride + c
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

#[inline]
fn partition_ext_check(
    bsize: BLOCK_SIZE,
    r: i32,
    c: i32,
    rows: i32,
    cols: i32,
) -> (i32, i32, bool) {
    let (bh, bw) = (
        i32::from(mi_size_high[bsize as usize]),
        i32::from(mi_size_wide[bsize as usize]),
    );
    (
        bh,
        bw,
        (bsize as i32) > BLOCK_8X8 as i32 && (r + bw / 2) < rows && (c + bh / 2) < cols,
    )
}

// SAFETY: caller guarantees `cm` is initialized and `mi_grid_base` covers `(r, c)` and half-block offsets.
#[inline]
pub(crate) unsafe extern "C-unwind" fn get_partition(
    cm: *const AV1_COMMON,
    r: i32,
    c: i32,
    bs: BLOCK_SIZE,
) -> PARTITION_TYPE {
    let mp = &raw const (*cm).mi_params;
    if r >= (*mp).mi_rows || c >= (*mp).mi_cols {
        return PARTITION_INVALID as PARTITION_TYPE;
    }
    let (st, (bh, bw, ext)) = (
        (*mp).mi_stride as isize,
        partition_ext_check(bs, r, c, (*mp).mi_rows, (*mp).mi_cols),
    );
    let mi = (*mp).mi_grid_base.offset(r as isize * st + c as isize);
    classify_partition(
        bs,
        (**mi).bsize,
        ext,
        || (**mi.offset((bw / 2) as isize)).bsize,
        || (**mi.offset((bh / 2) as isize * st)).bsize,
    )
}

// SAFETY: caller guarantees `cm` points to an initialized `AV1_COMMON`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn get_primary_ref_frame_buf(
    cm: *const AV1_COMMON,
) -> *mut RefCntBuffer {
    let p = (*cm).features.primary_ref_frame;
    if p == PRIMARY_REF_NONE {
        ptr::null_mut()
    } else {
        get_ref_frame_buf(cm, (p + 1) as MV_REFERENCE_FRAME)
    }
}

// SAFETY: caller guarantees `cm` is initialized and any non-null `ref_frame_map` entry is live.
#[inline]
pub(crate) unsafe extern "C-unwind" fn get_ref_frame(
    cm: *mut AV1_COMMON,
    idx: i32,
) -> *mut YV12_BUFFER_CONFIG {
    if !(0..REF_FRAMES as i32).contains(&idx) {
        return ptr::null_mut();
    }
    let fb = (*cm).ref_frame_map[idx as usize];
    if fb.is_null() {
        ptr::null_mut()
    } else {
        &raw mut (*fb).buf
    }
}

// SAFETY: caller guarantees `cm` points to an initialized `AV1_COMMON`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn get_ref_frame_buf(
    cm: *const AV1_COMMON,
    rf: MV_REFERENCE_FRAME,
) -> *mut RefCntBuffer {
    let i = get_ref_frame_map_idx(cm, rf);
    if i != INVALID_IDX {
        (*cm).ref_frame_map[i as usize]
    } else {
        ptr::null_mut()
    }
}

#[inline]
pub(crate) fn ref_frame_map_idx(cm: &AV1_COMMON, ref_frame: MV_REFERENCE_FRAME) -> i32 {
    let rf = i32::from(ref_frame);
    if (LAST_FRAME..=EXTREF_FRAME).contains(&rf) {
        cm.remapped_ref_idx[(rf - LAST_FRAME) as usize]
    } else {
        INVALID_IDX
    }
}

// SAFETY: caller guarantees `cm` points to an initialized `AV1_COMMON`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn get_ref_frame_map_idx(
    cm: *const AV1_COMMON,
    rf: MV_REFERENCE_FRAME,
) -> i32 {
    let r = i32::from(rf);
    if (LAST_FRAME..=EXTREF_FRAME).contains(&r) {
        (*cm).remapped_ref_idx[(r - LAST_FRAME) as usize]
    } else {
        INVALID_IDX
    }
}

// SAFETY: caller guarantees `cm` points to an initialized `AV1_COMMON`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn get_ref_scale_factors(
    cm: *mut AV1_COMMON,
    rf: MV_REFERENCE_FRAME,
) -> *mut scale_factors {
    let i = get_ref_frame_map_idx(cm, rf);
    if i != INVALID_IDX {
        &raw mut (*cm).ref_scale_factors[i as usize]
    } else {
        ptr::null_mut()
    }
}

// SAFETY: caller guarantees `cm` points to an initialized `AV1_COMMON`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn get_ref_scale_factors_const(
    cm: *const AV1_COMMON,
    rf: MV_REFERENCE_FRAME,
) -> *const scale_factors {
    let i = get_ref_frame_map_idx(cm, rf);
    if i != INVALID_IDX {
        &raw const (*cm).ref_scale_factors[i as usize]
    } else {
        ptr::null()
    }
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

// SAFETY: caller guarantees `tile_ctx` is valid and `above_mi`/`left_mi` are null or valid.
#[inline]
pub(crate) unsafe extern "C-unwind" fn get_y_mode_cdf(
    tile_ctx: *mut FRAME_CONTEXT,
    above_mi: *const MB_MODE_INFO,
    left_mi: *const MB_MODE_INFO,
) -> *mut aom_cdf_prob {
    let (ac, lc) = (
        intra_mode_context[av1_above_block_mode(above_mi) as usize] as usize,
        intra_mode_context[av1_left_block_mode(left_mi) as usize] as usize,
    );
    (&raw mut (*tile_ctx).kf_y_cdf[ac][lc]).cast()
}

#[inline]
fn coded_lossless_vals(seg_enabled: u8, lossless: &[i32; 8]) -> bool {
    if seg_enabled != 0 {
        lossless[..(MAX_SEGMENTS as usize)].iter().all(|&v| v != 0)
    } else {
        lossless[0] != 0
    }
}

// SAFETY: caller guarantees `cm` and `xd` point to initialized structs.
#[inline]
pub(crate) unsafe extern "C-unwind" fn is_coded_lossless(
    cm: *const AV1_COMMON,
    xd: *const MACROBLOCKD,
) -> i32 {
    i32::from(coded_lossless_vals((*cm).seg.enabled, &(*xd).lossless))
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

// SAFETY: caller guarantees `xd` points to an initialized `MACROBLOCKD` and `p` is in `0..MAX_MB_PLANE`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn max_block_high(
    xd: *const MACROBLOCKD,
    bs: BLOCK_SIZE,
    p: i32,
) -> i32 {
    max_block_high_for_plane(
        (*xd).mb_to_bottom_edge,
        (*xd).plane[p as usize].subsampling_y,
        bs,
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

// SAFETY: caller guarantees `xd` points to an initialized `MACROBLOCKD` and `p` is in `0..MAX_MB_PLANE`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn max_block_wide(
    xd: *const MACROBLOCKD,
    bs: BLOCK_SIZE,
    p: i32,
) -> i32 {
    max_block_wide_for_plane(
        (*xd).mb_to_right_edge,
        (*xd).plane[p as usize].subsampling_x,
        bs,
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

// SAFETY: caller guarantees `out` points to 2 writable `aom_cdf_prob` entries
// and `in_0` points to at least 8 (`BLOCK_128X128`) or 10 readable entries.
#[inline]
pub(crate) unsafe extern "C-unwind" fn partition_gather_horz_alike(
    out: *mut aom_cdf_prob,
    in_0: *const aom_cdf_prob,
    bs: BLOCK_SIZE,
) {
    partition_gather_horz_alike_slice(
        &mut *out.cast(),
        from_raw_parts(in_0, if bs == BLOCK_128X128 { 8 } else { 10 }),
        bs,
    );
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

// SAFETY: caller guarantees `out` points to 2 writable `aom_cdf_prob` entries
// and `in_0` points to at least 8 (`BLOCK_128X128`) or 10 readable entries.
#[inline]
pub(crate) unsafe extern "C-unwind" fn partition_gather_vert_alike(
    out: *mut aom_cdf_prob,
    in_0: *const aom_cdf_prob,
    bs: BLOCK_SIZE,
) {
    partition_gather_vert_alike_slice(
        &mut *out.cast(),
        from_raw_parts(in_0, if bs == BLOCK_128X128 { 8 } else { 10 }),
        bs,
    );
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

// SAFETY: caller guarantees `xd` is initialized and `above_partition_context.offset(c)` is readable.
#[inline]
pub(crate) unsafe extern "C-unwind" fn partition_plane_context(
    xd: *const MACROBLOCKD,
    r: i32,
    c: i32,
    bs: BLOCK_SIZE,
) -> i32 {
    partition_plane_context_from_vals(
        *(*xd).above_partition_context.offset(c as isize),
        (*xd).left_partition_context[(r & MAX_MIB_MASK) as usize],
        bs,
    )
}

#[inline]
fn entropy_ctx_step(
    bsize: BLOCK_SIZE,
    r: i32,
    c: i32,
    ss_x: i32,
    ss_y: i32,
    ro: &mut i32,
    co: &mut i32,
) -> (isize, usize) {
    if ss_y != 0 && (r & 1) != 0 && mi_size_high[bsize as usize] == 1 {
        *ro = r - 1;
    }
    if ss_x != 0 && (c & 1) != 0 && mi_size_wide[bsize as usize] == 1 {
        *co = c - 1;
    }
    (
        (*co >> ss_x) as isize,
        ((*ro & MAX_MIB_MASK) >> ss_y) as usize,
    )
}

// SAFETY: caller guarantees `xd` and `*xd.mi` are valid, `np` in `0..=MAX_MB_PLANE`,
// and `above_entropy_context[i]` covers the plane's subsampled column offset.
#[inline]
pub(crate) unsafe extern "C-unwind" fn set_entropy_context(
    xd: *mut MACROBLOCKD,
    r: i32,
    c: i32,
    np: i32,
) {
    let (bs, mut ro, mut co) = ((**(*xd).mi).bsize, r, c);
    for i in 0..np as usize {
        let pl = &raw mut (*xd).plane[i];
        let (ai, li) = entropy_ctx_step(
            bs,
            r,
            c,
            (*pl).subsampling_x,
            (*pl).subsampling_y,
            &mut ro,
            &mut co,
        );
        ((*pl).above_entropy_context, (*pl).left_entropy_context) = (
            (*xd).above_entropy_context[i].offset(ai),
            (&raw mut (*xd).left_entropy_context[i])
                .cast::<ENTROPY_CONTEXT>()
                .add(li),
        );
    }
}

// SAFETY: caller guarantees `mp` and `xd` are valid and grid/alloc/tx_type_map cover `(r, c)`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn set_mi_offsets(
    mp: *const CommonModeInfoParams,
    xd: *mut MACROBLOCKD,
    r: i32,
    c: i32,
) {
    let (st, go, ao) = (
        (*mp).mi_stride,
        r as isize * (*mp).mi_stride as isize + c as isize,
        get_alloc_mi_idx(mp, r, c) as isize,
    );
    let slot = (*mp).mi_grid_base.offset(go);
    (*slot = (*mp).mi_alloc.offset(ao), (*xd).mi = slot);
    ((*xd).tx_type_map, (*xd).tx_type_map_stride) = ((*mp).tx_type_map.offset(go).cast(), st);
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
// `xd.mi` covers the above, left, and chroma neighbor positions when available.
#[inline]
pub(crate) unsafe extern "C-unwind" fn set_mi_row_col(
    xd: *mut MACROBLOCKD,
    tile: *const TileInfo,
    r: i32,
    bh: i32,
    c: i32,
    bw: i32,
    rows: i32,
    cols: i32,
) {
    // Callers pass `&(*xd).tile`, so the tile is copied before `&mut *xd` is formed.
    let tile = *tile;
    let x = &mut *xd;
    let ((sx, sy, cref), st) = (
        set_mi_row_col_fields(x, &tile, r, bh, c, bw, rows, cols),
        x.mi_stride as isize,
    );
    let rd = |ok, off| {
        if ok {
            *x.mi.offset(off)
        } else {
            ptr::null_mut()
        }
    };
    (x.above_mbmi, x.left_mbmi) = (rd(x.up_available, -st), rd(x.left_available, -1));
    if cref {
        let base = -((r & sy) as isize) * st - ((c & sx) as isize);
        x.chroma_above_mbmi = rd(x.chroma_up_available, base - st + sx as isize);
        x.chroma_left_mbmi = rd(x.chroma_left_available, base + sy as isize * st - 1);
    }
}

#[inline]
fn set_plane_n4_arr(planes: &mut [macroblockd_plane; 3], bw: i32, bh: i32, num_planes: i32) {
    for p in &mut planes[..(num_planes as usize)] {
        p.width = (((bw * MI_SIZE) >> p.subsampling_x) as u8).max(4);
        p.height = (((bh * MI_SIZE) >> p.subsampling_y) as u8).max(4);
    }
}

// SAFETY: caller guarantees `xd` points to an initialized writable
// `MACROBLOCKD` and `num_planes` is in `0..=MAX_MB_PLANE`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn set_plane_n4(
    xd: *mut MACROBLOCKD,
    bw: i32,
    bh: i32,
    np: i32,
) {
    set_plane_n4_arr(&mut *(&raw mut (*xd).plane), bw, bh, np);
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
    if len > 0 {
        txfm_ctx.write_bytes(txs, len as usize);
    }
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

#[inline]
fn txfm_partition_update_dims(tx_size: TX_SIZE, txb_size: TX_SIZE) -> (u8, i32, u8, i32) {
    let bsize = txsize_to_bsize[txb_size as usize];
    (
        tx_size_high[tx_size as usize] as u8,
        i32::from(mi_size_high[bsize as usize]),
        tx_size_wide[tx_size as usize] as u8,
        i32::from(mi_size_wide[bsize as usize]),
    )
}

// SAFETY: caller guarantees `above_ctx` has `mi_size_wide[txsize_to_bsize[txb_size]]`
// writable entries and `left_ctx` has `mi_size_high[txsize_to_bsize[txb_size]]`
// writable entries.
#[inline]
pub(crate) unsafe extern "C-unwind" fn txfm_partition_update(
    above: *mut TXFM_CONTEXT,
    left: *mut TXFM_CONTEXT,
    ts: TX_SIZE,
    tbs: TX_SIZE,
) {
    let (txh, bh, txw, bw) = txfm_partition_update_dims(ts, tbs);
    (set_txfm_ctx(left, txh, bh), set_txfm_ctx(above, txw, bw));
}

// SAFETY: caller guarantees `pool` points to an initialized `BufferPool` whose
// `pool_mutex` is currently locked by this thread.
pub(crate) unsafe extern "C-unwind" fn unlock_buffer_pool(pool: *mut BufferPool) {
    crate::platform::sync_op(crate::platform::SyncOp::MutexUnlock(
        &raw mut (*pool).pool_mutex,
    ));
}

#[inline]
fn ext_partition_updates(
    r: i32,
    c: i32,
    sub: BLOCK_SIZE,
    bs: BLOCK_SIZE,
    part: PARTITION_TYPE,
) -> [Option<(i32, i32, BLOCK_SIZE, BLOCK_SIZE)>; 2] {
    if (bs as i32) < BLOCK_8X8 as i32 {
        return [None, None];
    }
    let hbs = i32::from(mi_size_wide[bs as usize]) / 2;
    let bs2 = get_partition_subsize(bs, PARTITION_SPLIT as PARTITION_TYPE);
    match u32::from(part) {
        PARTITION_SPLIT => [(bs == BLOCK_8X8).then_some((r, c, sub, bs)), None],
        PARTITION_NONE | PARTITION_HORZ | PARTITION_VERT | PARTITION_HORZ_4 | PARTITION_VERT_4 => {
            [Some((r, c, sub, bs)), None]
        }
        PARTITION_HORZ_A => [Some((r, c, bs2, sub)), Some((r + hbs, c, sub, sub))],
        PARTITION_HORZ_B => [Some((r, c, sub, sub)), Some((r + hbs, c, bs2, sub))],
        PARTITION_VERT_A => [Some((r, c, bs2, sub)), Some((r, c + hbs, sub, sub))],
        PARTITION_VERT_B => [Some((r, c, sub, sub)), Some((r, c + hbs, bs2, sub))],
        _ => {
            c_assert!(
                false,
                c"0 && \"Invalid partition type\"",
                c"upstream/aom/av1/common/av1_common_int.h",
                1536,
                c"update_ext_partition_context"
            );
            [None, None]
        }
    }
}

// SAFETY: caller guarantees `xd` is valid and `above_partition_context`/`left_partition_context` cover the block.
#[inline]
pub(crate) unsafe extern "C-unwind" fn update_ext_partition_context(
    xd: *mut MACROBLOCKD,
    r: i32,
    c: i32,
    sub: BLOCK_SIZE,
    bs: BLOCK_SIZE,
    part: PARTITION_TYPE,
) {
    for (mr, mc, s, b) in ext_partition_updates(r, c, sub, bs, part)
        .into_iter()
        .flatten()
    {
        update_partition_context(xd, mr, mc, s, b);
    }
}

// SAFETY: caller guarantees `xd` is valid and `above_partition_context`/`left_partition_context` cover `bsize`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn update_partition_context(
    xd: *mut MACROBLOCKD,
    r: i32,
    c: i32,
    sub: BLOCK_SIZE,
    bs: BLOCK_SIZE,
) {
    let (bw, bh, e, ls) = (
        usize::from(mi_size_wide[bs as usize]),
        usize::from(mi_size_high[bs as usize]),
        partition_context_lookup[sub as usize],
        (r & MAX_MIB_MASK) as usize,
    );
    if bw > 0 {
        (*xd)
            .above_partition_context
            .offset(c as isize)
            .write_bytes(e.above as u8, bw);
    }
    (&mut *(&raw mut (*xd).left_partition_context))[ls..ls + bh].fill(e.left as c_char);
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

#[inline]
fn zero_above_context_plan(
    col0: i32,
    col1: i32,
    monochrome: bool,
    mib_size_log2: i32,
    subsampling_x: i32,
    mut exec: impl FnMut(usize, isize, usize, u8) -> bool,
    mut on_invalid_planes: impl FnMut(),
) {
    let np = if monochrome { 1 } else { MAX_MB_PLANE };
    let l = above_context_zero_layout(col0, col1, mib_size_log2, subsampling_x);
    if l.width_y > 0 {
        exec(0, l.offset_y, l.width_y, 0);
    }
    if np > 1 && !exec(1, l.offset_uv, l.width_uv, 0) {
        on_invalid_planes();
    }
    if l.aligned_width > 0 {
        let tv = tx_size_wide[TX_SIZES_LARGEST as usize] as u8;
        exec(2, col0 as isize, l.aligned_width, tv);
    }
}

// SAFETY: caller guarantees `cm` (`cm.seq_params`, `cm.above_contexts`) and `xd`
// are valid, and `cm.above_contexts` buffers for `tile_row` cover the aligned
// tile column range. Uses strictly per-field raw reads so concurrent tile
// workers never form whole-struct borrows on `cm` or `above_contexts`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn av1_zero_above_context(
    cm: *mut AV1_COMMON,
    xd: *const MACROBLOCKD,
    col0: i32,
    col1: i32,
    row: i32,
) {
    let (seq, r, ac) = (
        (*cm).seq_params,
        row as isize,
        &raw const (*cm).above_contexts,
    );
    zero_above_context_plan(
        col0,
        col1,
        (*seq).monochrome != 0,
        (*seq).mib_size_log2,
        (*seq).subsampling_x,
        |k, o, n, tv| match k {
            0 => {
                (*(*ac).entropy[0].offset(r)).offset(o).write_bytes(0, n);
                true
            }
            1 => {
                let (u, v) = (*(*ac).entropy[1].offset(r), *(*ac).entropy[2].offset(r));
                if u.is_null() || v.is_null() {
                    return false;
                }
                if n > 0 {
                    (u.offset(o).write_bytes(0, n), v.offset(o).write_bytes(0, n));
                }
                true
            }
            _ => {
                (*(*ac).partition.offset(r)).offset(o).write_bytes(0, n);
                (*(*ac).txfm.offset(r)).offset(o).write_bytes(tv, n);
                true
            }
        },
        || {
            aom_internal_error(
                (*xd).error_info,
                AOM_CODEC_CORRUPT_FRAME,
                c"Invalid value of planes".as_ptr(),
            )
        },
    );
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

    #[test]
    fn set_mi_row_col_allows_self_tile_pointer() {
        // SAFETY: `MACROBLOCKD` and `MB_MODE_INFO` are C-layout POD structs.
        let mut xd: MACROBLOCKD = unsafe { core::mem::zeroed() };
        let mut mbmis: [MB_MODE_INFO; 16] = unsafe { core::mem::zeroed() };
        let mut grid: [*mut MB_MODE_INFO; 16] = core::array::from_fn(|i| &raw mut mbmis[i]);
        let sentinel: *mut MB_MODE_INFO = &raw mut mbmis[15];

        xd.mi_stride = 4;
        xd.tile.mi_row_start = 0;
        xd.tile.mi_col_start = 0;
        xd.plane[1].subsampling_x = 1;
        xd.plane[1].subsampling_y = 1;
        // Position at (row=2, col=2) inside a 4x4 grid with 4:2:0 chroma.
        xd.mi = unsafe { grid.as_mut_ptr().add(2 * 4 + 2) };
        xd.chroma_above_mbmi = sentinel;
        xd.chroma_left_mbmi = sentinel;

        let xd_ptr = &raw mut xd;
        // SAFETY: `tile` intentionally aliases `(*xd_ptr).tile` (the real C call
        // pattern in decodeframe/partition_search) to prove Stacked Borrows and
        // Tree Borrows soundness.
        unsafe {
            set_mi_row_col(xd_ptr, &raw const (*xd_ptr).tile, 2, 2, 2, 2, 4, 4);
        }
        assert!(xd.up_available);
        assert!(xd.left_available);
        assert!(xd.is_chroma_ref);
        assert_eq!(xd.above_mbmi, &raw mut mbmis[1 * 4 + 2]);
        assert_eq!(xd.left_mbmi, &raw mut mbmis[2 * 4 + 1]);
        assert_eq!(xd.chroma_above_mbmi, &raw mut mbmis[1 * 4 + 3]);
        assert_eq!(xd.chroma_left_mbmi, &raw mut mbmis[3 * 4 + 1]);

        // Also test a non-chroma-ref 4x4 block at (row=2, col=2) so `chroma_*_mbmi`
        // must remain untouched when `is_chroma_ref == false`.
        xd.chroma_above_mbmi = sentinel;
        xd.chroma_left_mbmi = sentinel;
        // The writes above end the life of the first `xd_ptr`.
        let xd_ptr = &raw mut xd;
        unsafe {
            set_mi_row_col(xd_ptr, &raw const (*xd_ptr).tile, 2, 1, 2, 1, 4, 4);
        }
        assert!(!xd.is_chroma_ref);
        assert_eq!(xd.above_mbmi, &raw mut mbmis[1 * 4 + 2]);
        assert_eq!(xd.left_mbmi, &raw mut mbmis[2 * 4 + 1]);
        assert_eq!(xd.chroma_above_mbmi, sentinel);
        assert_eq!(xd.chroma_left_mbmi, sentinel);
    }
}
