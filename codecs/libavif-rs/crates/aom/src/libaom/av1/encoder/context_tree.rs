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
    use core::ffi::CStr;

    use super::square;
    use crate::av1::common::common_data::{block_size_high, block_size_wide, num_pels_log2_lookup};
    use crate::av1::encoder::types::*;
    use crate::platform::c_assert;
    use crate::types::*;

    pub(super) const SOURCE_FILE: &CStr = c"upstream/aom/av1/encoder/context_tree.c";

    #[derive(Clone, Copy)]
    pub(super) struct CoeffBufSpec {
        pub(super) plane: usize,
        pub(super) kind: u8, // 0 = coeff_buf, 1 = qcoeff_buf, 2 = dqcoeff_buf
        pub(super) bytes: usize,
    }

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
    pub(super) fn run_shared_coeff_alloc(
        seq_params: &SequenceHeader,
        setjmp: i32,
        mut alloc_and_store: impl FnMut(&CoeffBufSpec) -> bool,
        mut report_err: impl FnMut(&'static CStr, Option<i32>),
    ) {
        let (num_planes, max_sb_square_y, max_sb_square_uv) = shared_coeff_layout(
            seq_params.monochrome,
            seq_params.sb_size,
            seq_params.subsampling_x,
            seq_params.subsampling_y,
        );
        const KINDS: [(u8, &CStr, &CStr, i32); 3] = [
            (
                0,
                c"Failed to allocate shared_bufs->coeff_buf[i] at %s:%d",
                c"Failed to allocate shared_bufs->coeff_buf[i]",
                46,
            ),
            (
                1,
                c"Failed to allocate shared_bufs->qcoeff_buf[i] at %s:%d",
                c"Failed to allocate shared_bufs->qcoeff_buf[i]",
                48,
            ),
            (
                2,
                c"Failed to allocate shared_bufs->dqcoeff_buf[i] at %s:%d",
                c"Failed to allocate shared_bufs->dqcoeff_buf[i]",
                50,
            ),
        ];
        for plane in 0..num_planes {
            let max_num_pix = if plane == AOM_PLANE_Y as usize {
                max_sb_square_y
            } else {
                max_sb_square_uv
            };
            let bytes = max_num_pix.wrapping_mul(core::mem::size_of::<tran_low_t>());
            for &(kind, debug_fmt, release_msg, line) in &KINDS {
                c_assert!(
                    setjmp != 0,
                    c"(error)->setjmp",
                    SOURCE_FILE,
                    line as u32,
                    c"av1_setup_shared_coeff_buffer"
                );
                let spec = CoeffBufSpec { plane, kind, bytes };
                if !alloc_and_store(&spec) {
                    if cfg!(debug_assertions) {
                        report_err(debug_fmt, Some(line));
                    } else {
                        report_err(release_msg, None);
                    }
                }
            }
        }
    }

    #[inline]
    pub(super) fn take_shared_coeff_ptrs(
        shared_bufs: &mut PC_TREE_SHARED_BUFFERS,
    ) -> [*mut core::ffi::c_void; 9] {
        let mut ptrs = [core::ptr::null_mut(); 9];
        for i in 0..3 {
            ptrs[i * 3] = shared_bufs.coeff_buf[i].cast::<core::ffi::c_void>();
            ptrs[i * 3 + 1] = shared_bufs.qcoeff_buf[i].cast::<core::ffi::c_void>();
            ptrs[i * 3 + 2] = shared_bufs.dqcoeff_buf[i].cast::<core::ffi::c_void>();
            shared_bufs.coeff_buf[i] = core::ptr::null_mut();
            shared_bufs.qcoeff_buf[i] = core::ptr::null_mut();
            shared_bufs.dqcoeff_buf[i] = core::ptr::null_mut();
        }
        ptrs
    }

    #[inline]
    pub(super) fn copy_tree_context(
        dst: &mut PICK_MODE_CONTEXT,
        src: &PICK_MODE_CONTEXT,
        dst_map: &mut [u8],
        src_map: &[u8],
    ) {
        dst.mic = src.mic;
        dst.mbmi_ext_best = src.mbmi_ext_best;
        dst.num_4x4_blk = src.num_4x4_blk;
        dst.skippable = src.skippable;
        dst_map.copy_from_slice(src_map);
        dst.rd_stats = src.rd_stats;
        dst.rd_mode_is_ready = src.rd_mode_is_ready;
    }

    #[inline]
    pub(super) fn pmc_block_counts(bsize: BLOCK_SIZE) -> (usize, usize) {
        let num_pix =
            (block_size_wide[bsize as usize] as usize) * (block_size_high[bsize as usize] as usize);
        (num_pix, num_pix / 16)
    }

    #[inline]
    pub(super) fn init_pmc_fields(
        ctx: &mut PICK_MODE_CONTEXT,
        shared_bufs: &PC_TREE_SHARED_BUFFERS,
        num_planes: usize,
        bsize: BLOCK_SIZE,
        allow_sct: bool,
        mut alloc: impl FnMut(bool, usize) -> *mut core::ffi::c_void,
    ) -> bool {
        ctx.rd_mode_is_ready = 0;
        let (num_pix, num_blk) = pmc_block_counts(bsize);
        let tx_type_map = alloc(true, num_blk) as *mut u8;
        if tx_type_map.is_null() {
            return false;
        }
        ctx.tx_type_map = tx_type_map;
        ctx.num_4x4_blk = num_blk as i32;

        let eobs_bytes = num_blk.wrapping_mul(core::mem::size_of::<u16>());
        let entropy_bytes = num_blk.wrapping_mul(core::mem::size_of::<u8>());
        for i in 0..num_planes {
            ctx.coeff[i] = shared_bufs.coeff_buf[i];
            ctx.qcoeff[i] = shared_bufs.qcoeff_buf[i];
            ctx.dqcoeff[i] = shared_bufs.dqcoeff_buf[i];
            let eobs = alloc(false, eobs_bytes) as *mut u16;
            if eobs.is_null() {
                return false;
            }
            ctx.eobs[i] = eobs;
            let entropy_ctx = alloc(false, entropy_bytes) as *mut u8;
            if entropy_ctx.is_null() {
                return false;
            }
            ctx.txb_entropy_ctx[i] = entropy_ctx;
        }

        if num_pix <= MAX_PALETTE_SQUARE as usize {
            let color_bytes = num_pix.wrapping_mul(core::mem::size_of::<u8>());
            for i in 0..2 {
                if allow_sct {
                    let color_map = alloc(false, color_bytes) as *mut u8;
                    if color_map.is_null() {
                        return false;
                    }
                    ctx.color_index_map[i] = color_map;
                } else {
                    ctx.color_index_map[i] = core::ptr::null_mut();
                }
            }
        }
        true
    }

    #[inline]
    pub(super) fn take_pmc_ptrs(ctx: &mut PICK_MODE_CONTEXT) -> [*mut core::ffi::c_void; 9] {
        let mut ptrs = [core::ptr::null_mut(); 9];
        ptrs[0] = ctx.tx_type_map.cast::<core::ffi::c_void>();
        ctx.tx_type_map = core::ptr::null_mut();
        // Always free all `MAX_MB_PLANE` slots (`aom_free(null)` is a no-op) so a
        // dynamic `set_config` transition from color (3 planes) to monochrome (1
        // plane) does not leak chroma `eobs`/`txb_entropy_ctx` buffers.
        for i in 0..(MAX_MB_PLANE as usize) {
            ctx.coeff[i] = core::ptr::null_mut();
            ctx.qcoeff[i] = core::ptr::null_mut();
            ctx.dqcoeff[i] = core::ptr::null_mut();
            ptrs[1 + i * 2] = ctx.eobs[i].cast::<core::ffi::c_void>();
            ctx.eobs[i] = core::ptr::null_mut();
            ptrs[2 + i * 2] = ctx.txb_entropy_ctx[i].cast::<core::ffi::c_void>();
            ctx.txb_entropy_ctx[i] = core::ptr::null_mut();
        }
        for i in 0..2 {
            ptrs[7 + i] = ctx.color_index_map[i].cast::<core::ffi::c_void>();
            ctx.color_index_map[i] = core::ptr::null_mut();
        }
        ptrs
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

    pub(super) fn free_pc_tree_node(
        node: &mut PC_TREE,
        keep_best: i32,
        keep_none: i32,
        partition_search_type: PARTITION_SEARCH_TYPE,
        mut free_pmc: impl FnMut(*mut PICK_MODE_CONTEXT),
        mut free_split: impl FnMut(*mut PC_TREE),
    ) -> bool {
        let mask = pc_tree_free_mask(
            node.partitioning,
            keep_best,
            keep_none,
            partition_search_type,
        );
        if mask.free_none {
            let p = core::mem::replace(&mut node.none, core::ptr::null_mut());
            free_pmc(p);
        }
        for i in 0..2 {
            if mask.free_horz {
                let p = core::mem::replace(&mut node.horizontal[i], core::ptr::null_mut());
                free_pmc(p);
            }
            if mask.free_vert {
                let p = core::mem::replace(&mut node.vertical[i], core::ptr::null_mut());
                free_pmc(p);
            }
        }
        if mask.fast_var_based {
            #[cfg(debug_assertions)]
            {
                for i in 0..3 {
                    c_assert!(
                        node.horizontala[i].is_null(),
                        c"pc_tree->horizontala[i] == NULL",
                        SOURCE_FILE,
                        180,
                        c"av1_free_pc_tree_recursive"
                    );
                    c_assert!(
                        node.horizontalb[i].is_null(),
                        c"pc_tree->horizontalb[i] == NULL",
                        SOURCE_FILE,
                        181,
                        c"av1_free_pc_tree_recursive"
                    );
                    c_assert!(
                        node.verticala[i].is_null(),
                        c"pc_tree->verticala[i] == NULL",
                        SOURCE_FILE,
                        182,
                        c"av1_free_pc_tree_recursive"
                    );
                    c_assert!(
                        node.verticalb[i].is_null(),
                        c"pc_tree->verticalb[i] == NULL",
                        SOURCE_FILE,
                        183,
                        c"av1_free_pc_tree_recursive"
                    );
                }
                for i in 0..4 {
                    c_assert!(
                        node.horizontal4[i].is_null(),
                        c"pc_tree->horizontal4[i] == NULL",
                        SOURCE_FILE,
                        186,
                        c"av1_free_pc_tree_recursive"
                    );
                    c_assert!(
                        node.vertical4[i].is_null(),
                        c"pc_tree->vertical4[i] == NULL",
                        SOURCE_FILE,
                        187,
                        c"av1_free_pc_tree_recursive"
                    );
                }
            }
        } else {
            for i in 0..3 {
                if mask.free_horz_a {
                    let p = core::mem::replace(&mut node.horizontala[i], core::ptr::null_mut());
                    free_pmc(p);
                }
                if mask.free_horz_b {
                    let p = core::mem::replace(&mut node.horizontalb[i], core::ptr::null_mut());
                    free_pmc(p);
                }
                if mask.free_vert_a {
                    let p = core::mem::replace(&mut node.verticala[i], core::ptr::null_mut());
                    free_pmc(p);
                }
                if mask.free_vert_b {
                    let p = core::mem::replace(&mut node.verticalb[i], core::ptr::null_mut());
                    free_pmc(p);
                }
            }
            for i in 0..4 {
                if mask.free_horz_4 {
                    let p = core::mem::replace(&mut node.horizontal4[i], core::ptr::null_mut());
                    free_pmc(p);
                }
                if mask.free_vert_4 {
                    let p = core::mem::replace(&mut node.vertical4[i], core::ptr::null_mut());
                    free_pmc(p);
                }
            }
        }
        if mask.free_split {
            for i in 0..4 {
                let child = core::mem::replace(&mut node.split[i], core::ptr::null_mut());
                if !child.is_null() {
                    free_split(child);
                }
            }
        }
        mask.free_self
    }

    #[inline]
    pub(super) fn store_shared_coeff_ptr(
        bufs: &mut PC_TREE_SHARED_BUFFERS,
        spec: &CoeffBufSpec,
        p: *mut tran_low_t,
    ) -> bool {
        match spec.kind {
            0 => bufs.coeff_buf[spec.plane] = p,
            1 => bufs.qcoeff_buf[spec.plane] = p,
            _ => bufs.dqcoeff_buf[spec.plane] = p,
        }
        !p.is_null()
    }

    #[inline]
    pub(super) fn init_sms_tree_plan(
        len: usize,
        is_sb_128: bool,
        stat_gen: bool,
        mut set_node: impl FnMut(usize, BLOCK_SIZE, Option<[usize; 4]>),
    ) -> usize {
        if stat_gen {
            set_node(0, square[2], None);
            return len - 1;
        }
        let leaf_nodes = if is_sb_128 { 1024 } else { 256 };
        for idx in 0..leaf_nodes {
            set_node(idx, square[0], None);
        }
        let (mut idx, mut cc, mut sq, mut count) = (leaf_nodes, 0usize, 1usize, leaf_nodes >> 2);
        while count > 0 {
            let bsize = square[sq];
            for _ in 0..count {
                set_node(idx, bsize, Some([cc, cc + 1, cc + 2, cc + 3]));
                cc += 4;
                idx += 1;
            }
            sq += 1;
            count >>= 2;
        }
        len - 1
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
    dst: *mut PICK_MODE_CONTEXT,
    src: *mut PICK_MODE_CONTEXT,
) {
    let n = (*src).num_4x4_blk as usize;
    let sm = if n > 0 {
        core::slice::from_raw_parts((*src).tx_type_map, n)
    } else {
        &[]
    };
    let dm = if n > 0 {
        core::slice::from_raw_parts_mut((*dst).tx_type_map, n)
    } else {
        &mut []
    };
    safe::copy_tree_context(&mut *dst, &*src, dm, sm);
}

// SAFETY: caller guarantees `seq_params`, `shared_bufs`, and `error` point to
// valid structures, with `(*error).setjmp != 0` to catch `AOM_CODEC_MEM_ERROR`.
pub unsafe extern "C-unwind" fn av1_setup_shared_coeff_buffer(
    seq: *const SequenceHeader,
    bufs: *mut PC_TREE_SHARED_BUFFERS,
    err: *mut aom_internal_error_info,
) {
    let alloc = |s: &safe::CoeffBufSpec| {
        safe::store_shared_coeff_ptr(&mut *bufs, s, aom_memalign(32, s.bytes).cast())
    };
    let on_err = |m: &core::ffi::CStr, l: Option<i32>| match l {
        Some(l) => aom_internal_error(
            err,
            AOM_CODEC_MEM_ERROR,
            m.as_ptr(),
            safe::SOURCE_FILE.as_ptr(),
            l,
        ),
        None => aom_internal_error(err, AOM_CODEC_MEM_ERROR, m.as_ptr()),
    };
    safe::run_shared_coeff_alloc(&*seq, (*err).setjmp, alloc, on_err);
}

// SAFETY: caller guarantees `shared_bufs` points to a valid
// `PC_TREE_SHARED_BUFFERS` whose non-null pointers were allocated via `aom_memalign`.
pub unsafe extern "C-unwind" fn av1_free_shared_coeff_buffer(bufs: *mut PC_TREE_SHARED_BUFFERS) {
    for p in safe::take_shared_coeff_ptrs(&mut *bufs) {
        aom_free(p);
    }
}

// SAFETY: caller guarantees `cpi` and `shared_bufs` point to valid structures.
// On allocation failure, all partial allocations are freed via `av1_free_pmc`
// and null is returned.
pub unsafe extern "C-unwind" fn av1_alloc_pmc(
    cpi: *const AV1_COMP,
    bsize: BLOCK_SIZE,
    shared: *mut PC_TREE_SHARED_BUFFERS,
) -> *mut PICK_MODE_CONTEXT {
    let ctx = aom_calloc(1, size_of::<PICK_MODE_CONTEXT>()) as *mut PICK_MODE_CONTEXT;
    if ctx.is_null() {
        return core::ptr::null_mut();
    }
    let cm = &raw const (*cpi).common;
    let (np, sct) = (
        av1_num_planes(cm),
        (&raw const (*cm).features.allow_screen_content_tools).read(),
    );
    let alloc = |z, n| {
        if z {
            aom_calloc(n, 1)
        } else {
            aom_memalign(32, n)
        }
    };
    if !safe::init_pmc_fields(&mut *ctx, &*shared, np as usize, bsize, sct, alloc) {
        av1_free_pmc(ctx, np);
        return core::ptr::null_mut();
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
pub unsafe extern "C-unwind" fn av1_free_pmc(ctx: *mut PICK_MODE_CONTEXT, _num_planes: i32) {
    if ctx.is_null() {
        return;
    }
    for p in safe::take_pmc_ptrs(&mut *ctx) {
        aom_free(p);
    }
    aom_free(ctx.cast());
}

// SAFETY: allocates a zeroed `PC_TREE` via `aom_calloc` and returns null on OOM.
pub unsafe extern "C-unwind" fn av1_alloc_pc_tree_node(bsize: BLOCK_SIZE) -> *mut PC_TREE {
    let t = aom_calloc(1, core::mem::size_of::<PC_TREE>()) as *mut PC_TREE;
    if !t.is_null() {
        ((*t).partitioning, (*t).block_size) = (PARTITION_NONE as PARTITION_TYPE, bsize);
    }
    t
}

// SAFETY: caller guarantees `pc_tree` is null or a valid tree allocated by
// `av1_alloc_pc_tree_node` whose child `PICK_MODE_CONTEXT` and `PC_TREE` nodes
// are exclusively owned.
pub unsafe extern "C-unwind" fn av1_free_pc_tree_recursive(
    t: *mut PC_TREE,
    np: i32,
    kb: i32,
    kn: i32,
    pst: PARTITION_SEARCH_TYPE,
) {
    if t.is_null() {
        return;
    }
    if safe::free_pc_tree_node(
        &mut *t,
        kb,
        kn,
        pst,
        |p| av1_free_pmc(p, np),
        |c| av1_free_pc_tree_recursive(c, np, 0, 0, pst),
    ) {
        aom_free(t.cast());
    }
}

// SAFETY: caller guarantees `cpi` and `td` point to valid structures and `td`
// is exclusively accessible.
pub unsafe extern "C-unwind" fn av1_setup_sms_tree(cpi: *mut AV1_COMP, td: *mut ThreadData) -> i32 {
    if (*cpi).oxcf.kf_cfg.key_freq_max == 0 {
        return 0;
    }
    let sg = is_stat_generation_stage(cpi);
    let sb128 = i32::from((*(*cpi).common.seq_params).sb_size as i32 == BLOCK_128X128 as i32);
    let n = av1_get_pc_tree_nodes(sb128, sg) as usize;
    av1_free_sms_tree(td);
    let base = aom_calloc(n, size_of::<SIMPLE_MOTION_DATA_TREE>()) as *mut SIMPLE_MOTION_DATA_TREE;
    (*td).sms_tree = base;
    if base.is_null() {
        return -1;
    }
    let root_idx = safe::init_sms_tree_plan(n, sb128 != 0, sg != 0, |idx, bsize, kids| {
        let node = base.add(idx);
        (&raw mut (*node).block_size).write(bsize);
        if let Some(c) = kids {
            for j in 0..4 {
                (&raw mut (*node).split[j]).write(base.add(c[j]));
            }
        }
    });
    (*td).sms_root = base.add(root_idx);
    0
}

// SAFETY: caller guarantees `td` points to a valid, exclusively accessible
// `ThreadData` whose `sms_tree` is null or was allocated by `av1_setup_sms_tree`.
pub unsafe extern "C-unwind" fn av1_free_sms_tree(td: *mut ThreadData) {
    let old = core::mem::replace(&mut (*td).sms_tree, core::ptr::null_mut());
    (*td).sms_root = core::ptr::null_mut();
    aom_free(old.cast());
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::mem::MaybeUninit;

    #[test]
    fn pc_tree_node_counts_and_sms_links() {
        assert_eq!(av1_get_pc_tree_nodes(0, 0), 341);
        assert_eq!(av1_get_pc_tree_nodes(1, 0), 1365);
        assert_eq!(av1_get_pc_tree_nodes(1, 1), 1);

        // Exercise `av1_setup_sms_tree` directly and dereference `sms_root` and
        // its `split[]` children/descendants under Miri Stacked & Tree Borrows.
        // SAFETY: zeroed encoder/thread structs are valid initial states.
        let mut seq: SequenceHeader = unsafe { MaybeUninit::zeroed().assume_init() };
        seq.sb_size = BLOCK_64X64 as BLOCK_SIZE;
        let mut ppi: Box<AV1_PRIMARY> = Box::new(unsafe { MaybeUninit::zeroed().assume_init() });
        let mut cpi: Box<AV1_COMP> = Box::new(unsafe { MaybeUninit::zeroed().assume_init() });
        cpi.ppi = &raw mut *ppi;
        cpi.oxcf.kf_cfg.key_freq_max = 10;
        cpi.common.seq_params = &raw mut seq;
        let mut td: Box<ThreadData> = Box::new(unsafe { MaybeUninit::zeroed().assume_init() });
        // SAFETY: `cpi` and `td` are valid and exclusively owned.
        unsafe {
            assert_eq!(av1_setup_sms_tree(&raw mut *cpi, &raw mut *td), 0);
            assert!(!td.sms_tree.is_null());
            assert_eq!(td.sms_root, td.sms_tree.add(340));
            assert_eq!((*td.sms_root).block_size, BLOCK_64X64);
            for i in 0..4 {
                let child = (*td.sms_root).split[i];
                assert_eq!((*child).block_size, BLOCK_32X32);
                for j in 0..4 {
                    let gc = (*child).split[j];
                    assert_eq!((*gc).block_size, BLOCK_16X16);
                    let ggc = (*gc).split[0];
                    assert_eq!((*ggc).block_size, BLOCK_8X8);
                    let leaf = (*ggc).split[0];
                    assert_eq!((*leaf).block_size, BLOCK_4X4);
                }
            }
            av1_free_sms_tree(&raw mut *td);
            assert!(td.sms_tree.is_null());
            assert!(td.sms_root.is_null());
        }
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

    #[test]
    fn shared_coeff_and_pmc_lifecycle_miri() {
        // SAFETY: zeroed structs are valid initial states.
        let mut seq: SequenceHeader = unsafe { MaybeUninit::zeroed().assume_init() };
        seq.sb_size = BLOCK_64X64 as BLOCK_SIZE;
        seq.subsampling_x = 1;
        seq.subsampling_y = 1;
        let mut err: aom_internal_error_info = unsafe { MaybeUninit::zeroed().assume_init() };
        err.setjmp = 1;
        let mut shared: PC_TREE_SHARED_BUFFERS = unsafe { MaybeUninit::zeroed().assume_init() };
        let mut cpi: Box<AV1_COMP> = Box::new(unsafe { MaybeUninit::zeroed().assume_init() });
        cpi.common.seq_params = &raw mut seq;
        cpi.common.features.allow_screen_content_tools = true;
        // SAFETY: all pointers are live and exclusively owned.
        unsafe {
            av1_setup_shared_coeff_buffer(&raw const seq, &raw mut shared, &raw mut err);
            assert!(!shared.coeff_buf[0].is_null());
            let pmc1 = av1_alloc_pmc(&raw const *cpi, BLOCK_16X16 as BLOCK_SIZE, &raw mut shared);
            let pmc2 = av1_alloc_pmc(&raw const *cpi, BLOCK_16X16 as BLOCK_SIZE, &raw mut shared);
            assert!(!pmc1.is_null() && !pmc2.is_null());
            (*pmc1).skippable = 1;
            (*pmc1).tx_type_map.write(7);
            av1_copy_tree_context(pmc2, pmc1);
            assert_eq!((*pmc2).skippable, 1);
            assert_eq!((*pmc2).tx_type_map.read(), 7);
            av1_reset_pmc(pmc2);
            assert_eq!((*pmc2).tx_type_map.read(), 0);
            av1_free_pmc(pmc1, 3);
            av1_free_pmc(pmc2, 3);
            av1_free_shared_coeff_buffer(&raw mut shared);
            assert!(shared.coeff_buf[0].is_null());
        }
    }
}
