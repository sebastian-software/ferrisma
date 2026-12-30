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

// Ported from upstream/aom/av1/encoder/context_tree.c.

use crate::aom::aom_codec::aom_internal_error;
use crate::aom_mem::aom_mem::{aom_calloc, aom_free, aom_memalign};
use crate::av1::common::av1_common_int::av1_num_planes;
use crate::av1::encoder::encoder::is_stat_generation_stage;
use crate::av1::encoder::rd::av1_invalid_rd_stats;
use crate::av1::encoder::types::*;
use crate::platform::c_assert;
use crate::types::*;

pub(crate) static square: [BLOCK_SIZE; 6] = [
    BLOCK_4X4,
    BLOCK_8X8,
    BLOCK_16X16,
    BLOCK_32X32,
    BLOCK_64X64,
    BLOCK_128X128,
];

#[forbid(unsafe_code)]
mod safe {
    use super::square;
    use crate::av1::common::common_data::{block_size_high, block_size_wide, num_pels_log2_lookup};
    use crate::av1::encoder::types::*;
    use crate::types::*;

    #[inline]
    pub(super) fn shared_coeff_layout(
        monochrome: u8,
        sb_size: BLOCK_SIZE,
        subsampling_x: i32,
        subsampling_y: i32,
    ) -> (usize, usize, usize) {
        let num_planes = if monochrome != 0 {
            1
        } else {
            MAX_MB_PLANE as usize
        };
        let max_sb_square_y = 1usize << num_pels_log2_lookup[sb_size as usize];
        let max_sb_square_uv = max_sb_square_y >> (subsampling_x + subsampling_y);
        (num_planes, max_sb_square_y, max_sb_square_uv)
    }

    #[inline]
    pub(super) fn pmc_block_counts(bsize: BLOCK_SIZE) -> (usize, usize) {
        let num_pix =
            (block_size_wide[bsize as usize] as usize) * (block_size_high[bsize as usize] as usize);
        (num_pix, num_pix / 16)
    }

    #[derive(Clone, Copy)]
    pub(super) struct FreeMask {
        pub(super) fast_var_based: bool,
        pub(super) free_none: bool,
        pub(super) free_horz: bool,
        pub(super) free_vert: bool,
        pub(super) free_horz_a: bool,
        pub(super) free_horz_b: bool,
        pub(super) free_vert_a: bool,
        pub(super) free_vert_b: bool,
        pub(super) free_horz_4: bool,
        pub(super) free_vert_4: bool,
        pub(super) free_split: bool,
        pub(super) free_self: bool,
    }

    #[inline]
    pub(super) fn pc_tree_free_mask(
        partition: PARTITION_TYPE,
        keep_best: i32,
        keep_none: i32,
        partition_search_type: PARTITION_SEARCH_TYPE,
    ) -> FreeMask {
        if partition_search_type as i32 == VAR_BASED_PARTITION as i32
            && keep_best == 0
            && keep_none == 0
        {
            return FreeMask {
                fast_var_based: true,
                free_none: true,
                free_horz: true,
                free_vert: true,
                free_horz_a: false,
                free_horz_b: false,
                free_vert_a: false,
                free_vert_b: false,
                free_horz_4: false,
                free_vert_4: false,
                free_split: true,
                free_self: true,
            };
        }
        let p = partition as i32;
        FreeMask {
            fast_var_based: false,
            free_none: keep_none == 0 && (keep_best == 0 || p != PARTITION_NONE as i32),
            free_horz: keep_best == 0 || p != PARTITION_HORZ as i32,
            free_vert: keep_best == 0 || p != PARTITION_VERT as i32,
            free_horz_a: keep_best == 0 || p != PARTITION_HORZ_A as i32,
            free_horz_b: keep_best == 0 || p != PARTITION_HORZ_B as i32,
            free_vert_a: keep_best == 0 || p != PARTITION_VERT_A as i32,
            free_vert_b: keep_best == 0 || p != PARTITION_VERT_B as i32,
            free_horz_4: keep_best == 0 || p != PARTITION_HORZ_4 as i32,
            free_vert_4: keep_best == 0 || p != PARTITION_VERT_4 as i32,
            free_split: keep_best == 0 || p != PARTITION_SPLIT as i32,
            free_self: keep_best == 0 && keep_none == 0,
        }
    }

    pub(super) fn build_sms_tree_links(
        is_sb_size_128: bool,
        stat_generation_stage: bool,
        mut on_leaf: impl FnMut(usize, BLOCK_SIZE),
        mut on_internal: impl FnMut(usize, BLOCK_SIZE, [usize; 4]),
    ) {
        if stat_generation_stage {
            on_leaf(0, square[2]);
            return;
        }
        let leaf_nodes = if is_sb_size_128 { 1024 } else { 256 };
        let mut sms_tree_index = 0usize;
        while sms_tree_index < leaf_nodes {
            on_leaf(sms_tree_index, square[0]);
            sms_tree_index += 1;
        }
        let mut child_cursor = 0usize;
        let mut square_index = 1usize;
        let mut nodes = leaf_nodes >> 2;
        while nodes > 0 {
            let bsize = square[square_index];
            for _ in 0..nodes {
                let children = [
                    child_cursor,
                    child_cursor + 1,
                    child_cursor + 2,
                    child_cursor + 3,
                ];
                child_cursor += 4;
                on_internal(sms_tree_index, bsize, children);
                sms_tree_index += 1;
            }
            square_index += 1;
            nodes >>= 2;
        }
    }
}

#[inline]
pub(crate) extern "C-unwind" fn av1_get_pc_tree_nodes(
    is_sb_size_128: i32,
    stat_generation_stage: i32,
) -> i32 {
    let tree_nodes_inc: i32 = if is_sb_size_128 != 0 { 1024 } else { 0 };
    if stat_generation_stage != 0 {
        1
    } else {
        tree_nodes_inc + 256 + 64 + 16 + 4 + 1
    }
}

// SAFETY: caller guarantees `dst_ctx` and `src_ctx` point to distinct,
// initialized `PICK_MODE_CONTEXT` structs whose `tx_type_map` pointers each
// cover at least `(*src_ctx).num_4x4_blk` bytes.
pub unsafe extern "C-unwind" fn av1_copy_tree_context(
    dst_ctx: *mut PICK_MODE_CONTEXT,
    src_ctx: *mut PICK_MODE_CONTEXT,
) {
    (*dst_ctx).mic = (*src_ctx).mic;
    (*dst_ctx).mbmi_ext_best = (*src_ctx).mbmi_ext_best;
    (*dst_ctx).num_4x4_blk = (*src_ctx).num_4x4_blk;
    (*dst_ctx).skippable = (*src_ctx).skippable;
    let n = (*src_ctx).num_4x4_blk as usize;
    if n > 0 {
        let src_map = core::slice::from_raw_parts((*src_ctx).tx_type_map, n);
        let dst_map = core::slice::from_raw_parts_mut((*dst_ctx).tx_type_map, n);
        dst_map.copy_from_slice(src_map);
    }
    (*dst_ctx).rd_stats = (*src_ctx).rd_stats;
    (*dst_ctx).rd_mode_is_ready = (*src_ctx).rd_mode_is_ready;
}

// SAFETY: caller guarantees `seq_params`, `shared_bufs`, and `error` point to
// valid structures, with `(*error).setjmp != 0` to catch `AOM_CODEC_MEM_ERROR`.
pub unsafe extern "C-unwind" fn av1_setup_shared_coeff_buffer(
    seq_params: *const SequenceHeader,
    shared_bufs: *mut PC_TREE_SHARED_BUFFERS,
    error: *mut aom_internal_error_info,
) {
    let (num_planes, max_sb_square_y, max_sb_square_uv) = safe::shared_coeff_layout(
        (*seq_params).monochrome,
        (*seq_params).sb_size,
        (*seq_params).subsampling_x,
        (*seq_params).subsampling_y,
    );
    macro_rules! alloc_coeff_plane {
        ($count:expr, $debug_fmt:expr, $release_msg:expr, $line:expr) => {{
            c_assert!(
                (*error).setjmp != 0,
                c"(error)->setjmp",
                c"upstream/aom/av1/encoder/context_tree.c",
                $line,
                c"av1_setup_shared_coeff_buffer"
            );
            let ptr = aom_memalign(
                32,
                ($count).wrapping_mul(core::mem::size_of::<tran_low_t>()),
            ) as *mut tran_low_t;
            if ptr.is_null() {
                if cfg!(debug_assertions) {
                    aom_internal_error(
                        error,
                        AOM_CODEC_MEM_ERROR,
                        $debug_fmt.as_ptr(),
                        c"upstream/aom/av1/encoder/context_tree.c".as_ptr(),
                        $line,
                    );
                } else {
                    aom_internal_error(error, AOM_CODEC_MEM_ERROR, $release_msg.as_ptr());
                }
            }
            ptr
        }};
    }
    for i in 0..num_planes {
        let max_num_pix = if i == AOM_PLANE_Y as usize {
            max_sb_square_y
        } else {
            max_sb_square_uv
        };
        (*shared_bufs).coeff_buf[i] = alloc_coeff_plane!(
            max_num_pix,
            c"Failed to allocate shared_bufs->coeff_buf[i] at %s:%d",
            c"Failed to allocate shared_bufs->coeff_buf[i]",
            46
        );
        (*shared_bufs).qcoeff_buf[i] = alloc_coeff_plane!(
            max_num_pix,
            c"Failed to allocate shared_bufs->qcoeff_buf[i] at %s:%d",
            c"Failed to allocate shared_bufs->qcoeff_buf[i]",
            48
        );
        (*shared_bufs).dqcoeff_buf[i] = alloc_coeff_plane!(
            max_num_pix,
            c"Failed to allocate shared_bufs->dqcoeff_buf[i] at %s:%d",
            c"Failed to allocate shared_bufs->dqcoeff_buf[i]",
            50
        );
    }
}

// SAFETY: caller guarantees `shared_bufs` points to a valid
// `PC_TREE_SHARED_BUFFERS` whose non-null pointers were allocated via `aom_memalign`.
pub unsafe extern "C-unwind" fn av1_free_shared_coeff_buffer(
    shared_bufs: *mut PC_TREE_SHARED_BUFFERS,
) {
    for i in 0..3 {
        aom_free((*shared_bufs).coeff_buf[i].cast::<core::ffi::c_void>());
        aom_free((*shared_bufs).qcoeff_buf[i].cast::<core::ffi::c_void>());
        aom_free((*shared_bufs).dqcoeff_buf[i].cast::<core::ffi::c_void>());
        (*shared_bufs).coeff_buf[i] = core::ptr::null_mut();
        (*shared_bufs).qcoeff_buf[i] = core::ptr::null_mut();
        (*shared_bufs).dqcoeff_buf[i] = core::ptr::null_mut();
    }
}

// SAFETY: caller guarantees `cpi` and `shared_bufs` point to valid structures.
// On allocation failure, all partial allocations are freed via `av1_free_pmc`
// and null is returned.
pub unsafe extern "C-unwind" fn av1_alloc_pmc(
    cpi: *const AV1_COMP,
    bsize: BLOCK_SIZE,
    shared_bufs: *mut PC_TREE_SHARED_BUFFERS,
) -> *mut PICK_MODE_CONTEXT {
    let cm = &raw const (*cpi).common;
    let num_planes = av1_num_planes(cm);
    let ctx = aom_calloc(1, core::mem::size_of::<PICK_MODE_CONTEXT>()) as *mut PICK_MODE_CONTEXT;
    if ctx.is_null() {
        return core::ptr::null_mut();
    }
    (*ctx).rd_mode_is_ready = 0;

    let (num_pix, num_blk) = safe::pmc_block_counts(bsize);
    let tx_type_map = aom_calloc(num_blk, core::mem::size_of::<u8>()) as *mut u8;
    if tx_type_map.is_null() {
        av1_free_pmc(ctx, num_planes);
        return core::ptr::null_mut();
    }
    (*ctx).tx_type_map = tx_type_map;
    (*ctx).num_4x4_blk = num_blk as i32;

    for i in 0..(num_planes as usize) {
        (*ctx).coeff[i] = (*shared_bufs).coeff_buf[i];
        (*ctx).qcoeff[i] = (*shared_bufs).qcoeff_buf[i];
        (*ctx).dqcoeff[i] = (*shared_bufs).dqcoeff_buf[i];
        let eobs = aom_memalign(32, num_blk.wrapping_mul(core::mem::size_of::<u16>())) as *mut u16;
        if eobs.is_null() {
            av1_free_pmc(ctx, num_planes);
            return core::ptr::null_mut();
        }
        (*ctx).eobs[i] = eobs;
        let entropy_ctx =
            aom_memalign(32, num_blk.wrapping_mul(core::mem::size_of::<u8>())) as *mut u8;
        if entropy_ctx.is_null() {
            av1_free_pmc(ctx, num_planes);
            return core::ptr::null_mut();
        }
        (*ctx).txb_entropy_ctx[i] = entropy_ctx;
    }

    if num_pix <= MAX_PALETTE_SQUARE as usize {
        let allow_sct = (&raw const (*cm).features.allow_screen_content_tools).read();
        for i in 0..2 {
            if allow_sct {
                let color_map =
                    aom_memalign(32, num_pix.wrapping_mul(core::mem::size_of::<u8>())) as *mut u8;
                if color_map.is_null() {
                    av1_free_pmc(ctx, num_planes);
                    return core::ptr::null_mut();
                }
                (*ctx).color_index_map[i] = color_map;
            } else {
                (*ctx).color_index_map[i] = core::ptr::null_mut();
            }
        }
    }

    av1_invalid_rd_stats(&raw mut (*ctx).rd_stats);
    ctx
}

// SAFETY: caller guarantees `ctx` points to a valid `PICK_MODE_CONTEXT` whose
// `tx_type_map` covers `num_4x4_blk` writable bytes.
pub unsafe extern "C-unwind" fn av1_reset_pmc(ctx: *mut PICK_MODE_CONTEXT) {
    let n = (*ctx).num_4x4_blk as usize;
    if n > 0 {
        core::slice::from_raw_parts_mut((*ctx).tx_type_map, n).fill(0);
    }
    av1_invalid_rd_stats(&raw mut (*ctx).rd_stats);
}

// SAFETY: caller guarantees `ctx` is either null or was allocated by `av1_alloc_pmc`.
pub unsafe extern "C-unwind" fn av1_free_pmc(ctx: *mut PICK_MODE_CONTEXT, num_planes: i32) {
    if ctx.is_null() {
        return;
    }
    aom_free((*ctx).tx_type_map.cast::<core::ffi::c_void>());
    let _ = num_planes;
    // Always free all `MAX_MB_PLANE` slots (`aom_free(null)` is a no-op) so a
    // dynamic `set_config` transition from color (3 planes) to monochrome (1
    // plane) does not leak chroma `eobs`/`txb_entropy_ctx` buffers.
    for i in 0..(MAX_MB_PLANE as usize) {
        (*ctx).coeff[i] = core::ptr::null_mut();
        (*ctx).qcoeff[i] = core::ptr::null_mut();
        (*ctx).dqcoeff[i] = core::ptr::null_mut();
        aom_free((*ctx).eobs[i].cast::<core::ffi::c_void>());
        (*ctx).eobs[i] = core::ptr::null_mut();
        aom_free((*ctx).txb_entropy_ctx[i].cast::<core::ffi::c_void>());
        (*ctx).txb_entropy_ctx[i] = core::ptr::null_mut();
    }
    for i in 0..2 {
        if !(*ctx).color_index_map[i].is_null() {
            aom_free((*ctx).color_index_map[i].cast::<core::ffi::c_void>());
            (*ctx).color_index_map[i] = core::ptr::null_mut();
        }
    }
    aom_free(ctx.cast::<core::ffi::c_void>());
}

// SAFETY: allocates a zeroed `PC_TREE` via `aom_calloc` and returns null on OOM.
pub unsafe extern "C-unwind" fn av1_alloc_pc_tree_node(bsize: BLOCK_SIZE) -> *mut PC_TREE {
    let pc_tree = aom_calloc(1, core::mem::size_of::<PC_TREE>()) as *mut PC_TREE;
    if pc_tree.is_null() {
        return core::ptr::null_mut();
    }
    (*pc_tree).partitioning = PARTITION_NONE as PARTITION_TYPE;
    (*pc_tree).block_size = bsize;
    pc_tree
}

// SAFETY: caller guarantees `pc_tree` is null or a valid tree allocated by
// `av1_alloc_pc_tree_node` whose child `PICK_MODE_CONTEXT` and `PC_TREE` nodes
// are exclusively owned.
pub unsafe extern "C-unwind" fn av1_free_pc_tree_recursive(
    pc_tree: *mut PC_TREE,
    num_planes: i32,
    keep_best: i32,
    keep_none: i32,
    partition_search_type: PARTITION_SEARCH_TYPE,
) {
    if pc_tree.is_null() {
        return;
    }
    let mask = safe::pc_tree_free_mask(
        (*pc_tree).partitioning,
        keep_best,
        keep_none,
        partition_search_type,
    );
    if mask.free_none {
        av1_free_pmc((*pc_tree).none, num_planes);
        (*pc_tree).none = core::ptr::null_mut();
    }
    for i in 0..2 {
        if mask.free_horz {
            av1_free_pmc((*pc_tree).horizontal[i], num_planes);
            (*pc_tree).horizontal[i] = core::ptr::null_mut();
        }
        if mask.free_vert {
            av1_free_pmc((*pc_tree).vertical[i], num_planes);
            (*pc_tree).vertical[i] = core::ptr::null_mut();
        }
    }
    if mask.fast_var_based {
        #[cfg(debug_assertions)]
        {
            for i in 0..3 {
                c_assert!(
                    (*pc_tree).horizontala[i].is_null(),
                    c"pc_tree->horizontala[i] == NULL",
                    c"upstream/aom/av1/encoder/context_tree.c",
                    180,
                    c"av1_free_pc_tree_recursive"
                );
                c_assert!(
                    (*pc_tree).horizontalb[i].is_null(),
                    c"pc_tree->horizontalb[i] == NULL",
                    c"upstream/aom/av1/encoder/context_tree.c",
                    181,
                    c"av1_free_pc_tree_recursive"
                );
                c_assert!(
                    (*pc_tree).verticala[i].is_null(),
                    c"pc_tree->verticala[i] == NULL",
                    c"upstream/aom/av1/encoder/context_tree.c",
                    182,
                    c"av1_free_pc_tree_recursive"
                );
                c_assert!(
                    (*pc_tree).verticalb[i].is_null(),
                    c"pc_tree->verticalb[i] == NULL",
                    c"upstream/aom/av1/encoder/context_tree.c",
                    183,
                    c"av1_free_pc_tree_recursive"
                );
            }
            for i in 0..4 {
                c_assert!(
                    (*pc_tree).horizontal4[i].is_null(),
                    c"pc_tree->horizontal4[i] == NULL",
                    c"upstream/aom/av1/encoder/context_tree.c",
                    186,
                    c"av1_free_pc_tree_recursive"
                );
                c_assert!(
                    (*pc_tree).vertical4[i].is_null(),
                    c"pc_tree->vertical4[i] == NULL",
                    c"upstream/aom/av1/encoder/context_tree.c",
                    187,
                    c"av1_free_pc_tree_recursive"
                );
            }
        }
    } else {
        for i in 0..3 {
            if mask.free_horz_a {
                av1_free_pmc((*pc_tree).horizontala[i], num_planes);
                (*pc_tree).horizontala[i] = core::ptr::null_mut();
            }
            if mask.free_horz_b {
                av1_free_pmc((*pc_tree).horizontalb[i], num_planes);
                (*pc_tree).horizontalb[i] = core::ptr::null_mut();
            }
            if mask.free_vert_a {
                av1_free_pmc((*pc_tree).verticala[i], num_planes);
                (*pc_tree).verticala[i] = core::ptr::null_mut();
            }
            if mask.free_vert_b {
                av1_free_pmc((*pc_tree).verticalb[i], num_planes);
                (*pc_tree).verticalb[i] = core::ptr::null_mut();
            }
        }
        for i in 0..4 {
            if mask.free_horz_4 {
                av1_free_pmc((*pc_tree).horizontal4[i], num_planes);
                (*pc_tree).horizontal4[i] = core::ptr::null_mut();
            }
            if mask.free_vert_4 {
                av1_free_pmc((*pc_tree).vertical4[i], num_planes);
                (*pc_tree).vertical4[i] = core::ptr::null_mut();
            }
        }
    }
    if mask.free_split {
        for i in 0..4 {
            if !(*pc_tree).split[i].is_null() {
                av1_free_pc_tree_recursive(
                    (*pc_tree).split[i],
                    num_planes,
                    0,
                    0,
                    partition_search_type,
                );
                (*pc_tree).split[i] = core::ptr::null_mut();
            }
        }
    }
    if mask.free_self {
        aom_free(pc_tree.cast::<core::ffi::c_void>());
    }
}

// SAFETY: caller guarantees `cpi` and `td` point to valid structures and `td`
// is exclusively accessible.
pub unsafe extern "C-unwind" fn av1_setup_sms_tree(cpi: *mut AV1_COMP, td: *mut ThreadData) -> i32 {
    if (*cpi).oxcf.kf_cfg.key_freq_max == 0 {
        return 0;
    }
    let cm = &raw mut (*cpi).common;
    let stat_generation_stage = is_stat_generation_stage(cpi);
    let is_sb_size_128 = i32::from((*(*cm).seq_params).sb_size as i32 == BLOCK_128X128 as i32);
    let tree_nodes = av1_get_pc_tree_nodes(is_sb_size_128, stat_generation_stage);
    aom_free((*td).sms_tree.cast::<core::ffi::c_void>());
    let base = aom_calloc(
        tree_nodes as usize,
        core::mem::size_of::<SIMPLE_MOTION_DATA_TREE>(),
    ) as *mut SIMPLE_MOTION_DATA_TREE;
    (*td).sms_tree = base;
    if base.is_null() {
        return -1;
    }
    safe::build_sms_tree_links(
        is_sb_size_128 != 0,
        stat_generation_stage != 0,
        |idx, bsize| {
            (&raw mut (*base.add(idx)).block_size).write(bsize);
        },
        |idx, bsize, children| {
            let node = base.add(idx);
            (&raw mut (*node).block_size).write(bsize);
            for (j, child_idx) in children.into_iter().enumerate() {
                (&raw mut (*node).split[j]).write(base.add(child_idx));
            }
        },
    );
    (*td).sms_root = base.add((tree_nodes - 1) as usize);
    0
}

// SAFETY: caller guarantees `td` points to a valid, exclusively accessible
// `ThreadData` whose `sms_tree` is null or was allocated by `av1_setup_sms_tree`.
pub unsafe extern "C-unwind" fn av1_free_sms_tree(td: *mut ThreadData) {
    aom_free((*td).sms_tree.cast::<core::ffi::c_void>());
    (*td).sms_tree = core::ptr::null_mut();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pc_tree_node_counts_and_sms_links() {
        assert_eq!(av1_get_pc_tree_nodes(0, 0), 341);
        assert_eq!(av1_get_pc_tree_nodes(1, 0), 1365);
        assert_eq!(av1_get_pc_tree_nodes(1, 1), 1);

        let mut leaves = 0usize;
        let mut internals = 0usize;
        let mut max_leaf = 0usize;
        let mut max_internal = 0usize;
        safe::build_sms_tree_links(
            false,
            false,
            |idx, bsize| {
                leaves += 1;
                max_leaf = max_leaf.max(idx);
                assert_eq!(bsize, BLOCK_4X4);
            },
            |idx, _bsize, children| {
                internals += 1;
                max_internal = max_internal.max(idx);
                assert!(children.iter().all(|&c| c < idx));
            },
        );
        assert_eq!(leaves, 256);
        assert_eq!(internals, 64 + 16 + 4 + 1);
        assert_eq!(max_leaf.max(max_internal), 340);
    }

    #[test]
    fn pc_tree_node_alloc_and_free() {
        // SAFETY: allocates and immediately frees a `PC_TREE` node.
        unsafe {
            let root = av1_alloc_pc_tree_node(BLOCK_64X64 as BLOCK_SIZE);
            assert!(!root.is_null());
            assert_eq!((*root).block_size, BLOCK_64X64 as BLOCK_SIZE);
            assert_eq!((*root).partitioning, PARTITION_NONE as PARTITION_TYPE);
            let child = av1_alloc_pc_tree_node(BLOCK_32X32 as BLOCK_SIZE);
            (*root).split[0] = child;
            av1_free_pc_tree_recursive(root, 3, 0, 0, SEARCH_PARTITION as PARTITION_SEARCH_TYPE);
        }
    }
}
