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

// Ported from upstream/aom/av1/encoder/encoder_alloc.h: the functions and tables that more than one module uses.

use crate::aom::aom_codec::aom_internal_error;
use crate::aom_mem::aom_mem::{aom_free, aom_malloc, aom_memalign};
use crate::aom_scale::generic::yv12config::aom_realloc_frame_buffer;
use crate::av1::common::alloccommon::av1_alloc_context_buffers;
use crate::av1::common::av1_common_int::av1_num_planes;
use crate::av1::common::resize::av1_resize_and_extend_frame_nonnormative;
use crate::av1::encoder::allintra_vis::av1_dealloc_mb_wiener_var_pred_buf;
use crate::av1::encoder::context_tree::{
    av1_free_pc_tree_recursive, av1_free_pmc, av1_free_shared_coeff_buffer, av1_free_sms_tree,
};
use crate::av1::encoder::encodeframe_utils::av1_dealloc_mb_data;
use crate::av1::encoder::encoder::is_stat_generation_stage;
use crate::av1::encoder::global_motion_facade::gm_dealloc_data;
use crate::av1::encoder::temporal_filter::tf_dealloc_data;
use crate::av1::encoder::tpl_model::tpl_dealloc_temp_buffers;
use crate::av1::encoder::types::*;
use crate::types::*;

const MAX_SB_SQUARE: usize = (1 << 7) * (1 << 7);

#[forbid(unsafe_code)]
mod safe {
    use crate::av1::common::common_data::mi_size_wide;
    use crate::types::*;

    #[inline]
    pub(super) fn ext_mi_alloc_layout(
        mi_rows: i32,
        mi_cols: i32,
        mi_alloc_bsize: BLOCK_SIZE,
    ) -> (i32, i32) {
        let mi_alloc_size_1d = mi_size_wide[mi_alloc_bsize as usize] as i32;
        let mi_alloc_rows = (mi_rows + mi_alloc_size_1d - 1) / mi_alloc_size_1d;
        let mi_alloc_cols = (mi_cols + mi_alloc_size_1d - 1) / mi_alloc_size_1d;
        (mi_alloc_rows * mi_alloc_cols, mi_alloc_cols)
    }

    #[inline]
    pub(super) fn worker_cleanup_counts(
        num_workers: i32,
        tf_workers: i32,
        tpl_workers: i32,
        monochrome: u8,
    ) -> (i32, i32, i32) {
        let num_tf_workers = tf_workers.min(num_workers);
        let num_tpl_workers = tpl_workers.min(num_workers);
        let num_planes = if monochrome != 0 { 1 } else { MAX_MB_PLANE };
        (num_tf_workers, num_tpl_workers, num_planes)
    }

    pub(super) const ALLOC_FILE: &core::ffi::CStr = c"upstream/aom/av1/encoder/encoder_alloc.h";

    pub(super) struct AllocSpec {
        pub(super) align: usize,
        pub(super) bytes: usize,
        pub(super) line: u32,
        pub(super) assert_expr: &'static core::ffi::CStr,
        pub(super) func: &'static core::ffi::CStr,
        pub(super) dbg: &'static core::ffi::CStr,
        pub(super) rel: &'static core::ffi::CStr,
    }

    pub(super) const COMP_RD_SPECS: [AllocSpec; 5] = [
        AllocSpec {
            align: 16,
            bytes: 2 * super::MAX_SB_SQUARE,
            line: 168,
            assert_expr: c"(error)->setjmp",
            func: c"alloc_compound_type_rd_buffers",
            dbg: c"Failed to allocate bufs->pred0 at %s:%d",
            rel: c"Failed to allocate bufs->pred0",
        },
        AllocSpec {
            align: 16,
            bytes: 2 * super::MAX_SB_SQUARE,
            line: 171,
            assert_expr: c"(error)->setjmp",
            func: c"alloc_compound_type_rd_buffers",
            dbg: c"Failed to allocate bufs->pred1 at %s:%d",
            rel: c"Failed to allocate bufs->pred1",
        },
        AllocSpec {
            align: 32,
            bytes: super::MAX_SB_SQUARE * core::mem::size_of::<i16>(),
            line: 174,
            assert_expr: c"(error)->setjmp",
            func: c"alloc_compound_type_rd_buffers",
            dbg: c"Failed to allocate bufs->residual1 at %s:%d",
            rel: c"Failed to allocate bufs->residual1",
        },
        AllocSpec {
            align: 32,
            bytes: super::MAX_SB_SQUARE * core::mem::size_of::<i16>(),
            line: 177,
            assert_expr: c"(error)->setjmp",
            func: c"alloc_compound_type_rd_buffers",
            dbg: c"Failed to allocate bufs->diff10 at %s:%d",
            rel: c"Failed to allocate bufs->diff10",
        },
        AllocSpec {
            align: 0,
            bytes: 2 * super::MAX_SB_SQUARE,
            line: 180,
            assert_expr: c"(error)->setjmp",
            func: c"alloc_compound_type_rd_buffers",
            dbg: c"Failed to allocate bufs->tmp_best_mask_buf at %s:%d",
            rel: c"Failed to allocate bufs->tmp_best_mask_buf",
        },
    ];

    pub(super) const OBMC_SPECS: [AllocSpec; 4] = [
        AllocSpec {
            align: 16,
            bytes: super::MAX_SB_SQUARE * core::mem::size_of::<i32>(),
            line: 138,
            assert_expr: c"(error)->setjmp",
            func: c"alloc_obmc_buffers",
            dbg: c"Failed to allocate obmc_buffer->wsrc at %s:%d",
            rel: c"Failed to allocate obmc_buffer->wsrc",
        },
        AllocSpec {
            align: 16,
            bytes: super::MAX_SB_SQUARE * core::mem::size_of::<i32>(),
            line: 141,
            assert_expr: c"(error)->setjmp",
            func: c"alloc_obmc_buffers",
            dbg: c"Failed to allocate obmc_buffer->mask at %s:%d",
            rel: c"Failed to allocate obmc_buffer->mask",
        },
        AllocSpec {
            align: 16,
            bytes: 3 * super::MAX_SB_SQUARE,
            line: 145,
            assert_expr: c"(error)->setjmp",
            func: c"alloc_obmc_buffers",
            dbg: c"Failed to allocate obmc_buffer->above_pred at %s:%d",
            rel: c"Failed to allocate obmc_buffer->above_pred",
        },
        AllocSpec {
            align: 16,
            bytes: 3 * super::MAX_SB_SQUARE,
            line: 149,
            assert_expr: c"(error)->setjmp",
            func: c"alloc_obmc_buffers",
            dbg: c"Failed to allocate obmc_buffer->left_pred at %s:%d",
            rel: c"Failed to allocate obmc_buffer->left_pred",
        },
    ];

    pub(super) fn run_alloc_specs(
        specs: &[AllocSpec],
        setjmp: bool,
        mut alloc: impl FnMut(usize, usize, usize) -> bool,
        mut fail: impl FnMut(&'static core::ffi::CStr, &'static core::ffi::CStr, i32),
    ) {
        for (i, sp) in specs.iter().enumerate() {
            crate::platform::c_assert!(setjmp, sp.assert_expr, ALLOC_FILE, sp.line, sp.func);
            if !alloc(i, sp.align, sp.bytes) {
                fail(sp.dbg, sp.rel, sp.line as i32);
            }
        }
    }

    pub(super) fn ext_mi_alloc_plan(
        mi_rows: i32,
        mi_cols: i32,
        mi_alloc_bsize: BLOCK_SIZE,
        cur_alloc_size: i32,
        setjmp: bool,
        mut realloc: impl FnMut(usize, i32) -> bool,
        mut fail: impl FnMut(&'static core::ffi::CStr, &'static core::ffi::CStr, i32),
    ) -> i32 {
        let (new_sz, cols) = ext_mi_alloc_layout(mi_rows, mi_cols, mi_alloc_bsize);
        if new_sz > cur_alloc_size {
            crate::platform::c_assert!(
                setjmp,
                c"((cm)->error)->setjmp",
                ALLOC_FILE,
                51,
                c"alloc_context_buffers_ext"
            );
            let bytes = (new_sz as usize).wrapping_mul(core::mem::size_of::<
                crate::av1::encoder::types::MB_MODE_INFO_EXT_FRAME,
            >());
            if !realloc(bytes, new_sz) {
                fail(
                    c"Failed to allocate mbmi_ext_info->frame_base at %s:%d",
                    c"Failed to allocate mbmi_ext_info->frame_base",
                    51,
                );
            }
        }
        cols
    }

    pub(super) fn free_thread_data_plan(
        num_workers: i32,
        tf_workers: i32,
        tpl_workers: i32,
        monochrome: u8,
        mut free_worker: impl FnMut(i32, bool, bool, i32),
    ) {
        let (ntf, ntpl, np) =
            worker_cleanup_counts(num_workers, tf_workers, tpl_workers, monochrome);
        for t in 1..num_workers {
            free_worker(t, t < ntf, t < ntpl, np);
        }
    }

    pub(super) enum ScaleOp {
        Realloc,
        Resize,
        Fail(&'static core::ffi::CStr),
    }

    pub(super) fn realloc_and_scale_plan(
        unscaled_dims: (i32, i32),
        scaled_dims: (i32, i32),
        mut step: impl FnMut(ScaleOp) -> (bool, i32, i32),
    ) -> bool {
        if unscaled_dims == scaled_dims {
            return false;
        }
        let (ok, w, h) = step(ScaleOp::Realloc);
        if !ok {
            step(ScaleOp::Fail(c"Failed to reallocate scaled source buffer"));
        }
        crate::platform::c_assert!(
            w == scaled_dims.0,
            c"cpi->scaled_source.y_crop_width == scaled_width",
            ALLOC_FILE,
            460,
            c"realloc_and_scale_source"
        );
        crate::platform::c_assert!(
            h == scaled_dims.1,
            c"cpi->scaled_source.y_crop_height == scaled_height",
            ALLOC_FILE,
            461,
            c"realloc_and_scale_source"
        );
        if !step(ScaleOp::Resize).0 {
            step(ScaleOp::Fail(c"Failed to reallocate buffers during resize"));
        }
        true
    }
}

// SAFETY: caller guarantees `error` and `bufs` point to valid structures, with
// `(*error).setjmp != 0` installed to catch `AOM_CODEC_MEM_ERROR`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn alloc_compound_type_rd_buffers(
    e: *mut aom_internal_error_info,
    b: *mut CompoundTypeRdBuffers,
) {
    use aom_internal_error as ie;
    let al = |i, a, n| {
        let p = if a > 0 {
            aom_memalign(a, n)
        } else {
            aom_malloc(n)
        };
        match i {
            0 => (*b).pred0 = p.cast(),
            1 => (*b).pred1 = p.cast(),
            2 => (*b).residual1 = p.cast(),
            3 => (*b).diff10 = p.cast(),
            _ => (*b).tmp_best_mask_buf = p.cast(),
        }
        !p.is_null()
    };
    let fl = |d: &core::ffi::CStr, r: &core::ffi::CStr, l| {
        if cfg!(debug_assertions) {
            ie(
                e,
                AOM_CODEC_MEM_ERROR,
                d.as_ptr(),
                safe::ALLOC_FILE.as_ptr(),
                l,
            );
        } else {
            ie(e, AOM_CODEC_MEM_ERROR, r.as_ptr());
        }
    };
    safe::run_alloc_specs(&safe::COMP_RD_SPECS, (*e).setjmp != 0, al, fl);
}

// SAFETY: caller guarantees `cm` and `mbmi_ext_info` point to valid structures,
// with `(*(*cm).error).setjmp != 0` installed to catch `AOM_CODEC_MEM_ERROR`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn alloc_context_buffers_ext(
    cm: *mut AV1_COMMON,
    info: *mut MBMIExtFrameBufferInfo,
) {
    use aom_internal_error as ie;
    let (mp, e) = (&raw const (*cm).mi_params, (*cm).error);
    let al = |n, sz| {
        dealloc_context_buffers_ext(info);
        (*info).frame_base = aom_malloc(n).cast();
        if !(*info).frame_base.is_null() {
            (*info).alloc_size = sz;
            true
        } else {
            false
        }
    };
    let fl = |d: &core::ffi::CStr, r: &core::ffi::CStr, l| {
        if cfg!(debug_assertions) {
            ie(
                e,
                AOM_CODEC_MEM_ERROR,
                d.as_ptr(),
                safe::ALLOC_FILE.as_ptr(),
                l,
            );
        } else {
            ie(e, AOM_CODEC_MEM_ERROR, r.as_ptr());
        }
    };
    (*info).stride = safe::ext_mi_alloc_plan(
        (*mp).mi_rows,
        (*mp).mi_cols,
        (*mp).mi_alloc_bsize,
        (*info).alloc_size,
        (*e).setjmp != 0,
        al,
        fl,
    );
}

// SAFETY: caller guarantees `cpi` points to a valid, exclusively accessible
// `AV1_COMP` during frame setup with `(*(*cpi).common.error).setjmp != 0`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn alloc_mb_mode_info_buffers(c: *mut AV1_COMP) {
    let m = &raw mut (*c).common;
    if av1_alloc_context_buffers(
        m as *mut AV1Common,
        (*m).width,
        (*m).height,
        (*c).sf.part_sf.default_min_partition_size,
    ) != 0
    {
        aom_internal_error(
            (*m).error,
            AOM_CODEC_MEM_ERROR,
            c"Failed to allocate context buffers".as_ptr(),
        );
    }
    if is_stat_generation_stage(c) == 0 {
        alloc_context_buffers_ext(m, &raw mut (*c).mbmi_ext_info);
    }
}

// SAFETY: caller guarantees `obmc_buffer` and `error` point to valid structures,
// with `(*error).setjmp != 0` installed to catch `AOM_CODEC_MEM_ERROR`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn alloc_obmc_buffers(
    b: *mut OBMCBuffer,
    e: *mut aom_internal_error_info,
) {
    use aom_internal_error as ie;
    let al = |i, a, n| {
        let p = aom_memalign(a, n);
        match i {
            0 => (*b).wsrc = p.cast(),
            1 => (*b).mask = p.cast(),
            2 => (*b).above_pred = p.cast(),
            _ => (*b).left_pred = p.cast(),
        }
        !p.is_null()
    };
    let fl = |d: &core::ffi::CStr, r: &core::ffi::CStr, l| {
        if cfg!(debug_assertions) {
            ie(
                e,
                AOM_CODEC_MEM_ERROR,
                d.as_ptr(),
                safe::ALLOC_FILE.as_ptr(),
                l,
            );
        } else {
            ie(e, AOM_CODEC_MEM_ERROR, r.as_ptr());
        }
    };
    safe::run_alloc_specs(&safe::OBMC_SPECS, (*e).setjmp != 0, al, fl);
}

// SAFETY: caller guarantees `mbmi_ext_info` points to a valid struct whose
// `frame_base` is null or was allocated via `aom_malloc`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn dealloc_context_buffers_ext(b: *mut MBMIExtFrameBufferInfo) {
    aom_free((*b).frame_base.cast());
    ((*b).frame_base, (*b).alloc_size) = (core::ptr::null_mut(), 0);
}

// SAFETY: caller guarantees `ppi` points to an exclusively accessible
// `AV1_PRIMARY` after all worker threads have joined, with `tile_thr_data`
// covering `num_workers` entries.
#[inline]
pub(crate) unsafe extern "C-unwind" fn free_thread_data(ppi: *mut AV1_PRIMARY) {
    use aom_free as af;
    use core::ptr::null_mut as nm;
    let (pmi, hbd) = (
        &raw mut (*ppi).p_mt_info,
        (*ppi).seq_params.use_highbitdepth as i32,
    );
    let fw = |t: i32, do_tf, do_tpl, np| {
        let th = &mut *(*pmi).tile_thr_data.offset(t as isize);
        th.td = th.original_td;
        let td_p = th.td;
        if td_p.is_null() {
            return;
        }
        let d = &mut *td_p;
        for p in [
            d.tctx.cast(),
            d.palette_buffer.cast(),
            d.tmp_conv_dst.cast(),
            d.upsample_pred.cast(),
        ] {
            af(p);
        }
        for p in [
            d.tmp_pred_bufs[0].cast(),
            d.tmp_pred_bufs[1].cast(),
            d.pixel_gradient_info.cast(),
        ] {
            af(p);
        }
        for p in [
            d.src_var_info_of_4x4_sub_blocks.cast(),
            d.vt64x64.cast(),
            d.counts.cast(),
        ] {
            af(p);
        }
        for p in [
            d.hash_value_buffer[0].cast(),
            d.hash_value_buffer[1].cast(),
            d.mv_costs_alloc.cast(),
        ] {
            af(p);
        }
        for p in [
            d.dv_costs_alloc.cast(),
            d.mb.sb_stats_cache.cast(),
            d.mb.sb_fp_stats.cast(),
        ] {
            af(p);
        }
        (d.hash_value_buffer, d.mv_costs_alloc, d.dv_costs_alloc) = ([nm(); 2], nm(), nm());
        (d.mb.sb_stats_cache, d.mb.sb_fp_stats) = (nm(), nm());
        release_compound_type_rd_buffers(&raw mut d.comp_rd_buffer);
        release_obmc_buffers(&raw mut d.obmc_buffer);
        av1_free_pmc(d.firstpass_ctx, np);
        d.firstpass_ctx = nm();
        av1_free_shared_coeff_buffer(&raw mut d.shared_coeff_buf);
        av1_free_sms_tree(td_p);
        if do_tf {
            tf_dealloc_data(&raw mut d.tf_data, hbd);
        }
        if do_tpl {
            tpl_dealloc_temp_buffers(&raw mut d.tpl_tmp_buffers);
        }
        gm_dealloc_data(&raw mut d.gm_data);
        av1_dealloc_mb_data(&raw mut d.mb, np);
        av1_free_pc_tree_recursive(
            d.pc_root,
            np,
            0,
            0,
            SEARCH_PARTITION as PARTITION_SEARCH_TYPE,
        );
        d.pc_root = nm();
        av1_dealloc_mb_wiener_var_pred_buf(td_p);
        af(td_p.cast());
        (th.td, th.original_td) = (nm(), nm());
    };
    safe::free_thread_data_plan(
        (*pmi).num_workers,
        (*pmi).num_mod_workers[MOD_TF as usize],
        (*pmi).num_mod_workers[MOD_TPL as usize],
        (*ppi).seq_params.monochrome,
        fw,
    );
}

// SAFETY: caller guarantees `cpi` points to a valid, exclusively accessible
// `AV1_COMP` with initialized `unscaled_source`, `common.seq_params`, and
// `(*(*cpi).common.error).setjmp != 0`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn realloc_and_scale_source(
    c: *mut AV1_COMP,
    sw: i32,
    sh: i32,
) -> *mut YV12_BUFFER_CONFIG {
    use aom_realloc_frame_buffer as rfb;
    use av1_resize_and_extend_frame_nonnormative as rsz;
    use core::ptr::null_mut as nm;
    use safe::ScaleOp as O;
    let (m, u, q) = (
        &raw mut (*c).common,
        (*c).unscaled_source,
        *(*c).common.seq_params,
    );
    let (np, ss) = (av1_num_planes(m), &raw mut (*c).scaled_source);
    let ud = (
        (*u).c2rust_unnamed_1.crop_widths[0],
        (*u).c2rust_unnamed_2.crop_heights[0],
    );
    let (sx, sy, hb, ba, ap) = (
        q.subsampling_x,
        q.subsampling_y,
        q.use_highbitdepth as i32,
        (*m).features.byte_alignment,
        (*c).alloc_pyramid,
    );
    let run = |op| match op {
        O::Realloc => {
            let ok = rfb(
                ss,
                sw,
                sh,
                sx,
                sy,
                hb,
                AOM_BORDER_IN_PIXELS,
                ba,
                nm(),
                None,
                nm(),
                ap,
                0,
            ) == 0;
            (
                ok,
                (*ss).c2rust_unnamed_1.crop_widths[0],
                (*ss).c2rust_unnamed_2.crop_heights[0],
            )
        }
        O::Resize => (rsz(u, ss, q.bit_depth as i32, np), 0, 0),
        O::Fail(msg) => {
            aom_internal_error((*m).error, AOM_CODEC_MEM_ERROR, msg.as_ptr());
            (false, 0, 0)
        }
    };
    if safe::realloc_and_scale_plan(ud, (sw, sh), run) {
        ss
    } else {
        u
    }
}

// SAFETY: caller guarantees `bufs` points to a valid `CompoundTypeRdBuffers`
// whose non-null pointers were allocated via `aom_memalign`/`aom_malloc`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn release_compound_type_rd_buffers(
    b: *mut CompoundTypeRdBuffers,
) {
    let x = &*b;
    for p in [
        x.pred0.cast(),
        x.pred1.cast(),
        x.residual1.cast(),
        x.diff10.cast(),
        x.tmp_best_mask_buf.cast(),
    ] {
        aom_free(p);
    }
    core::ptr::write_bytes(b, 0, 1);
}

// SAFETY: caller guarantees `obmc_buffer` points to a valid `OBMCBuffer` whose
// non-null pointers were allocated via `aom_memalign`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn release_obmc_buffers(b: *mut OBMCBuffer) {
    let x = &*b;
    for p in [
        x.mask.cast(),
        x.above_pred.cast(),
        x.left_pred.cast(),
        x.wsrc.cast(),
    ] {
        aom_free(p);
    }
    core::ptr::write_bytes(b, 0, 1);
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::mem::MaybeUninit;

    #[test]
    fn ext_mi_layout_and_worker_counts() {
        assert_eq!(
            safe::ext_mi_alloc_layout(17, 33, BLOCK_8X8 as BLOCK_SIZE),
            (153, 17)
        );
        assert_eq!(
            safe::worker_cleanup_counts(4, 8, 2, 0),
            (4, 2, MAX_MB_PLANE)
        );
        assert_eq!(safe::worker_cleanup_counts(4, 1, 2, 1), (1, 2, 1));
    }

    #[test]
    fn release_compound_and_obmc_buffers_zero_nulls() {
        // SAFETY: zeroed structs contain only null pointers.
        let mut comp: CompoundTypeRdBuffers = unsafe { MaybeUninit::zeroed().assume_init() };
        let mut obmc: OBMCBuffer = unsafe { MaybeUninit::zeroed().assume_init() };
        // SAFETY: freeing null pointers is a no-op.
        unsafe {
            release_compound_type_rd_buffers(&raw mut comp);
            release_obmc_buffers(&raw mut obmc);
        }
        assert!(comp.pred0.is_null());
        assert!(comp.tmp_best_mask_buf.is_null());
        assert!(obmc.wsrc.is_null());
        assert!(obmc.left_pred.is_null());
    }
}
