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

    pub(super) const CTX_TREE_FILE: &core::ffi::CStr = c"upstream/aom/av1/encoder/context_tree.c";

    pub(super) fn copy_tree_context_fields(dst: &mut PICK_MODE_CONTEXT, src: &PICK_MODE_CONTEXT) {
        dst.mic = src.mic;
        dst.mbmi_ext_best = src.mbmi_ext_best;
        dst.num_4x4_blk = src.num_4x4_blk;
        dst.skippable = src.skippable;
        dst.rd_stats = src.rd_stats;
        dst.rd_mode_is_ready = src.rd_mode_is_ready;
    }

    pub(super) enum CoeffSlot {
        Coeff(usize),
        Qcoeff(usize),
        Dqcoeff(usize),
    }

    pub(super) fn setup_shared_coeff_plan(
        seq: &SequenceHeader,
        setjmp: bool,
        mut alloc: impl FnMut(CoeffSlot, usize) -> bool,
        mut fail: impl FnMut(&'static core::ffi::CStr, &'static core::ffi::CStr, i32),
    ) {
        let (num_planes, max_y, max_uv) = shared_coeff_layout(
            seq.monochrome,
            seq.sb_size,
            seq.subsampling_x,
            seq.subsampling_y,
        );
        let specs = [
            (
                0u8,
                46u32,
                c"Failed to allocate shared_bufs->coeff_buf[i] at %s:%d",
                c"Failed to allocate shared_bufs->coeff_buf[i]",
            ),
            (
                1u8,
                48u32,
                c"Failed to allocate shared_bufs->qcoeff_buf[i] at %s:%d",
                c"Failed to allocate shared_bufs->qcoeff_buf[i]",
            ),
            (
                2u8,
                50u32,
                c"Failed to allocate shared_bufs->dqcoeff_buf[i] at %s:%d",
                c"Failed to allocate shared_bufs->dqcoeff_buf[i]",
            ),
        ];
        for i in 0..num_planes {
            let max_num_pix = if i == AOM_PLANE_Y as usize {
                max_y
            } else {
                max_uv
            };
            let bytes = max_num_pix.wrapping_mul(core::mem::size_of::<tran_low_t>());
            for (kind, line, dbg, rel) in specs {
                crate::platform::c_assert!(
                    setjmp,
                    c"(error)->setjmp",
                    c"upstream/aom/av1/encoder/context_tree.c",
                    line,
                    c"av1_setup_shared_coeff_buffer"
                );
                let slot = match kind {
                    0 => CoeffSlot::Coeff(i),
                    1 => CoeffSlot::Qcoeff(i),
                    _ => CoeffSlot::Dqcoeff(i),
                };
                if !alloc(slot, bytes) {
                    fail(dbg, rel, line as i32);
                }
            }
        }
    }

    pub(super) enum PmcAllocOp {
        TxTypeMap(usize),
        Plane(usize, usize, usize),
        ColorMap(usize, usize),
        ClearColorMap(usize),
    }

    pub(super) fn alloc_pmc_plan(
        bsize: BLOCK_SIZE,
        num_planes: i32,
        allow_sct: bool,
        mut step: impl FnMut(PmcAllocOp) -> bool,
    ) -> bool {
        let (num_pix, num_blk) = pmc_block_counts(bsize);
        if !step(PmcAllocOp::TxTypeMap(num_blk)) {
            return false;
        }
        let eob_bytes = num_blk.wrapping_mul(core::mem::size_of::<u16>());
        let ent_bytes = num_blk.wrapping_mul(core::mem::size_of::<u8>());
        for i in 0..(num_planes as usize) {
            if !step(PmcAllocOp::Plane(i, eob_bytes, ent_bytes)) {
                return false;
            }
        }
        if num_pix <= MAX_PALETTE_SQUARE as usize {
            let cmap_bytes = num_pix.wrapping_mul(core::mem::size_of::<u8>());
            for i in 0..2 {
                if allow_sct {
                    if !step(PmcAllocOp::ColorMap(i, cmap_bytes)) {
                        return false;
                    }
                } else {
                    step(PmcAllocOp::ClearColorMap(i));
                }
            }
        }
        true
    }

    #[derive(Clone, Copy)]
    pub(super) enum PcSlot {
        None,
        Horz(usize),
        Vert(usize),
        HorzA(usize),
        HorzB(usize),
        VertA(usize),
        VertB(usize),
        Horz4(usize),
        Vert4(usize),
    }

    pub(super) enum PcFreeOp {
        FreePmc(PcSlot),
        IsNull(PcSlot),
        FreeSplit(usize),
        FreeSelf,
    }

    pub(super) fn free_pc_tree_plan(
        partition: PARTITION_TYPE,
        keep_best: i32,
        keep_none: i32,
        partition_search_type: PARTITION_SEARCH_TYPE,
        mut run: impl FnMut(PcFreeOp) -> bool,
    ) {
        let mask = pc_tree_free_mask(partition, keep_best, keep_none, partition_search_type);
        if mask.free_none {
            run(PcFreeOp::FreePmc(PcSlot::None));
        }
        for i in 0..2 {
            if mask.free_horz {
                run(PcFreeOp::FreePmc(PcSlot::Horz(i)));
            }
            if mask.free_vert {
                run(PcFreeOp::FreePmc(PcSlot::Vert(i)));
            }
        }
        if mask.fast_var_based {
            #[cfg(debug_assertions)]
            {
                for i in 0..3 {
                    for (slot, expr, line) in [
                        (PcSlot::HorzA(i), c"pc_tree->horizontala[i] == NULL", 180u32),
                        (PcSlot::HorzB(i), c"pc_tree->horizontalb[i] == NULL", 181u32),
                        (PcSlot::VertA(i), c"pc_tree->verticala[i] == NULL", 182u32),
                        (PcSlot::VertB(i), c"pc_tree->verticalb[i] == NULL", 183u32),
                    ] {
                        crate::platform::c_assert!(
                            run(PcFreeOp::IsNull(slot)),
                            expr,
                            c"upstream/aom/av1/encoder/context_tree.c",
                            line,
                            c"av1_free_pc_tree_recursive"
                        );
                    }
                }
                for i in 0..4 {
                    for (slot, expr, line) in [
                        (PcSlot::Horz4(i), c"pc_tree->horizontal4[i] == NULL", 186u32),
                        (PcSlot::Vert4(i), c"pc_tree->vertical4[i] == NULL", 187u32),
                    ] {
                        crate::platform::c_assert!(
                            run(PcFreeOp::IsNull(slot)),
                            expr,
                            c"upstream/aom/av1/encoder/context_tree.c",
                            line,
                            c"av1_free_pc_tree_recursive"
                        );
                    }
                }
            }
        } else {
            for i in 0..3 {
                if mask.free_horz_a {
                    run(PcFreeOp::FreePmc(PcSlot::HorzA(i)));
                }
                if mask.free_horz_b {
                    run(PcFreeOp::FreePmc(PcSlot::HorzB(i)));
                }
                if mask.free_vert_a {
                    run(PcFreeOp::FreePmc(PcSlot::VertA(i)));
                }
                if mask.free_vert_b {
                    run(PcFreeOp::FreePmc(PcSlot::VertB(i)));
                }
            }
            for i in 0..4 {
                if mask.free_horz_4 {
                    run(PcFreeOp::FreePmc(PcSlot::Horz4(i)));
                }
                if mask.free_vert_4 {
                    run(PcFreeOp::FreePmc(PcSlot::Vert4(i)));
                }
            }
        }
        if mask.free_split {
            for i in 0..4 {
                run(PcFreeOp::FreeSplit(i));
            }
        }
        if mask.free_self {
            run(PcFreeOp::FreeSelf);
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
    d: *mut PICK_MODE_CONTEXT,
    s: *mut PICK_MODE_CONTEXT,
) {
    safe::copy_tree_context_fields(&mut *d, &*s);
    let n = (*s).num_4x4_blk as usize;
    if n > 0 {
        core::ptr::copy_nonoverlapping((*s).tx_type_map, (*d).tx_type_map, n);
    }
}

// SAFETY: caller guarantees `seq_params`, `shared_bufs`, and `error` point to
// valid structures, with `(*error).setjmp != 0` to catch `AOM_CODEC_MEM_ERROR`.
pub unsafe extern "C-unwind" fn av1_setup_shared_coeff_buffer(
    seq: *const SequenceHeader,
    sb: *mut PC_TREE_SHARED_BUFFERS,
    err: *mut aom_internal_error_info,
) {
    use aom_internal_error as ie;
    use safe::CoeffSlot as S;
    let al = |slot, bytes| {
        let p = aom_memalign(32, bytes).cast();
        match slot {
            S::Coeff(i) => (*sb).coeff_buf[i] = p,
            S::Qcoeff(i) => (*sb).qcoeff_buf[i] = p,
            S::Dqcoeff(i) => (*sb).dqcoeff_buf[i] = p,
        }
        !p.is_null()
    };
    let fl = |d: &core::ffi::CStr, r: &core::ffi::CStr, l| {
        if cfg!(debug_assertions) {
            ie(
                err,
                AOM_CODEC_MEM_ERROR,
                d.as_ptr(),
                safe::CTX_TREE_FILE.as_ptr(),
                l,
            );
        } else {
            ie(err, AOM_CODEC_MEM_ERROR, r.as_ptr());
        }
    };
    safe::setup_shared_coeff_plan(&*seq, (*err).setjmp != 0, al, fl);
}

// SAFETY: caller guarantees `shared_bufs` points to a valid
// `PC_TREE_SHARED_BUFFERS` whose non-null pointers were allocated via `aom_memalign`.
pub unsafe extern "C-unwind" fn av1_free_shared_coeff_buffer(sb: *mut PC_TREE_SHARED_BUFFERS) {
    let s = &mut *sb;
    for a in [&mut s.coeff_buf, &mut s.qcoeff_buf, &mut s.dqcoeff_buf] {
        for p in a.iter_mut() {
            aom_free((*p).cast());
            *p = core::ptr::null_mut();
        }
    }
}

// SAFETY: caller guarantees `cpi` and `shared_bufs` point to valid structures.
// On allocation failure, all partial allocations are freed via `av1_free_pmc`
// and null is returned.
pub unsafe extern "C-unwind" fn av1_alloc_pmc(
    c: *const AV1_COMP,
    bs: BLOCK_SIZE,
    sb: *mut PC_TREE_SHARED_BUFFERS,
) -> *mut PICK_MODE_CONTEXT {
    use core::ptr::null_mut as nm;
    use safe::PmcAllocOp as O;
    let (m, p) = (
        &raw const (*c).common,
        aom_calloc(1, size_of::<PICK_MODE_CONTEXT>()).cast::<PICK_MODE_CONTEXT>(),
    );
    if p.is_null() {
        return nm();
    }
    let (np, sct, x) = (
        av1_num_planes(m),
        (*m).features.allow_screen_content_tools,
        &mut *p,
    );
    x.rd_mode_is_ready = 0;
    let step = |op| match op {
        O::TxTypeMap(nb) => {
            x.tx_type_map = aom_calloc(nb, 1).cast();
            x.num_4x4_blk = nb as i32;
            !x.tx_type_map.is_null()
        }
        O::Plane(i, eb, tb) => {
            (x.coeff[i], x.qcoeff[i], x.dqcoeff[i]) = (
                (*sb).coeff_buf[i],
                (*sb).qcoeff_buf[i],
                (*sb).dqcoeff_buf[i],
            );
            x.eobs[i] = aom_memalign(32, eb).cast();
            x.txb_entropy_ctx[i] = if x.eobs[i].is_null() {
                nm()
            } else {
                aom_memalign(32, tb).cast()
            };
            !x.txb_entropy_ctx[i].is_null()
        }
        O::ColorMap(i, cb) => {
            x.color_index_map[i] = aom_memalign(32, cb).cast();
            !x.color_index_map[i].is_null()
        }
        O::ClearColorMap(i) => {
            x.color_index_map[i] = nm();
            true
        }
    };
    if !safe::alloc_pmc_plan(bs, np, sct, step) {
        av1_free_pmc(p, np);
        return nm();
    }
    av1_invalid_rd_stats(&raw mut (*p).rd_stats);
    p
}

// SAFETY: caller guarantees `ctx` points to a valid `PICK_MODE_CONTEXT` whose
// `tx_type_map` covers `num_4x4_blk` writable bytes.
pub unsafe extern "C-unwind" fn av1_reset_pmc(c: *mut PICK_MODE_CONTEXT) {
    let n = (*c).num_4x4_blk as usize;
    if n > 0 {
        core::ptr::write_bytes((*c).tx_type_map, 0, n);
    }
    av1_invalid_rd_stats(&raw mut (*c).rd_stats);
}

// SAFETY: caller guarantees `ctx` is either null or was allocated by `av1_alloc_pmc`.
pub unsafe extern "C-unwind" fn av1_free_pmc(c: *mut PICK_MODE_CONTEXT, _np: i32) {
    use core::ptr::null_mut as nm;
    if c.is_null() {
        return;
    }
    let x = &mut *c;
    aom_free(x.tx_type_map.cast());
    // Free all `MAX_MB_PLANE` slots so color-to-monochrome `set_config` cannot leak chroma.
    (x.coeff, x.qcoeff, x.dqcoeff) = ([nm(); 3], [nm(); 3], [nm(); 3]);
    for p in &mut x.eobs {
        aom_free((*p).cast());
        *p = nm();
    }
    for p in &mut x.txb_entropy_ctx {
        aom_free((*p).cast());
        *p = nm();
    }
    for p in &mut x.color_index_map {
        aom_free((*p).cast());
        *p = nm();
    }
    aom_free(c.cast());
}

// SAFETY: allocates a zeroed `PC_TREE` via `aom_calloc` and returns null on OOM.
pub unsafe extern "C-unwind" fn av1_alloc_pc_tree_node(bs: BLOCK_SIZE) -> *mut PC_TREE {
    let p = aom_calloc(1, size_of::<PC_TREE>()).cast::<PC_TREE>();
    if !p.is_null() {
        ((*p).partitioning, (*p).block_size) = (PARTITION_NONE as PARTITION_TYPE, bs);
    }
    p
}

// SAFETY: caller guarantees `pc_tree` is null or a valid tree allocated by
// `av1_alloc_pc_tree_node` whose child `PICK_MODE_CONTEXT` and `PC_TREE` nodes
// are exclusively owned.
pub unsafe extern "C-unwind" fn av1_free_pc_tree_recursive(
    pt: *mut PC_TREE,
    np: i32,
    kb: i32,
    kn: i32,
    pst: PARTITION_SEARCH_TYPE,
) {
    use safe::{PcFreeOp as O, PcSlot as S};
    if pt.is_null() {
        return;
    }
    let sl = |s: S| -> *mut *mut PICK_MODE_CONTEXT {
        match s {
            S::None => &raw mut (*pt).none,
            S::Horz(i) => &raw mut (*pt).horizontal[i],
            S::Vert(i) => &raw mut (*pt).vertical[i],
            S::HorzA(i) => &raw mut (*pt).horizontala[i],
            S::HorzB(i) => &raw mut (*pt).horizontalb[i],
            S::VertA(i) => &raw mut (*pt).verticala[i],
            S::VertB(i) => &raw mut (*pt).verticalb[i],
            S::Horz4(i) => &raw mut (*pt).horizontal4[i],
            S::Vert4(i) => &raw mut (*pt).vertical4[i],
        }
    };
    let run = |op| match op {
        O::FreePmc(s) => {
            let p = sl(s);
            av1_free_pmc(*p, np);
            *p = core::ptr::null_mut();
            true
        }
        O::IsNull(s) => (*sl(s)).is_null(),
        O::FreeSplit(i) => {
            if !(*pt).split[i].is_null() {
                av1_free_pc_tree_recursive((*pt).split[i], np, 0, 0, pst);
                (*pt).split[i] = core::ptr::null_mut();
            }
            true
        }
        O::FreeSelf => {
            aom_free(pt.cast());
            true
        }
    };
    safe::free_pc_tree_plan((*pt).partitioning, kb, kn, pst, run);
}

// SAFETY: caller guarantees `cpi` and `td` point to valid structures and `td`
// is exclusively accessible.
pub unsafe extern "C-unwind" fn av1_setup_sms_tree(c: *mut AV1_COMP, td: *mut ThreadData) -> i32 {
    if (*c).oxcf.kf_cfg.key_freq_max == 0 {
        return 0;
    }
    let (sg, s128) = (
        is_stat_generation_stage(c),
        i32::from((*(*c).common.seq_params).sb_size == BLOCK_128X128),
    );
    let n = av1_get_pc_tree_nodes(s128, sg);
    aom_free((*td).sms_tree.cast());
    let b = aom_calloc(n as usize, size_of::<SIMPLE_MOTION_DATA_TREE>())
        .cast::<SIMPLE_MOTION_DATA_TREE>();
    (*td).sms_tree = b;
    if b.is_null() {
        return -1;
    }
    let lf = |i, bs| (&raw mut (*b.add(i)).block_size).write(bs);
    let inn = |i, bs, ch: [usize; 4]| {
        let nd = b.add(i);
        (&raw mut (*nd).block_size).write(bs);
        for (j, ci) in ch.into_iter().enumerate() {
            (&raw mut (*nd).split[j]).write(b.add(ci));
        }
    };
    safe::build_sms_tree_links(s128 != 0, sg != 0, lf, inn);
    (*td).sms_root = b.add((n - 1) as usize);
    0
}

// SAFETY: caller guarantees `td` points to a valid, exclusively accessible
// `ThreadData` whose `sms_tree` is null or was allocated by `av1_setup_sms_tree`.
pub unsafe extern "C-unwind" fn av1_free_sms_tree(td: *mut ThreadData) {
    aom_free((*td).sms_tree.cast());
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
