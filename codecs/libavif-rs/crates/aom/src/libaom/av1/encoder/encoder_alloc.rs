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
    use core::ffi::CStr;

    use super::MAX_SB_SQUARE;
    use crate::av1::common::common_data::mi_size_wide;
    use crate::av1::encoder::types::*;
    use crate::platform::c_assert;
    use crate::types::*;

    pub(super) const HEADER_FILE: &CStr = c"upstream/aom/av1/encoder/encoder_alloc.h";

    #[derive(Clone, Copy)]
    pub(super) struct AllocSpec {
        pub(super) align: usize,
        pub(super) bytes: usize,
        pub(super) debug_fmt: &'static CStr,
        pub(super) release_msg: &'static CStr,
        pub(super) line: i32,
        pub(super) assert_expr: &'static CStr,
        pub(super) func: &'static CStr,
    }

    pub(super) const COMPOUND_RD_SPECS: [AllocSpec; 5] = [
        AllocSpec {
            align: 16,
            bytes: (2 * MAX_SB_SQUARE).wrapping_mul(core::mem::size_of::<u8>()),
            debug_fmt: c"Failed to allocate bufs->pred0 at %s:%d",
            release_msg: c"Failed to allocate bufs->pred0",
            line: 168,
            assert_expr: c"(error)->setjmp",
            func: c"alloc_compound_type_rd_buffers",
        },
        AllocSpec {
            align: 16,
            bytes: (2 * MAX_SB_SQUARE).wrapping_mul(core::mem::size_of::<u8>()),
            debug_fmt: c"Failed to allocate bufs->pred1 at %s:%d",
            release_msg: c"Failed to allocate bufs->pred1",
            line: 171,
            assert_expr: c"(error)->setjmp",
            func: c"alloc_compound_type_rd_buffers",
        },
        AllocSpec {
            align: 32,
            bytes: MAX_SB_SQUARE.wrapping_mul(core::mem::size_of::<i16>()),
            debug_fmt: c"Failed to allocate bufs->residual1 at %s:%d",
            release_msg: c"Failed to allocate bufs->residual1",
            line: 174,
            assert_expr: c"(error)->setjmp",
            func: c"alloc_compound_type_rd_buffers",
        },
        AllocSpec {
            align: 32,
            bytes: MAX_SB_SQUARE.wrapping_mul(core::mem::size_of::<i16>()),
            debug_fmt: c"Failed to allocate bufs->diff10 at %s:%d",
            release_msg: c"Failed to allocate bufs->diff10",
            line: 177,
            assert_expr: c"(error)->setjmp",
            func: c"alloc_compound_type_rd_buffers",
        },
        AllocSpec {
            align: 0,
            bytes: (2 * MAX_SB_SQUARE).wrapping_mul(core::mem::size_of::<u8>()),
            debug_fmt: c"Failed to allocate bufs->tmp_best_mask_buf at %s:%d",
            release_msg: c"Failed to allocate bufs->tmp_best_mask_buf",
            line: 180,
            assert_expr: c"(error)->setjmp",
            func: c"alloc_compound_type_rd_buffers",
        },
    ];

    pub(super) const OBMC_SPECS: [AllocSpec; 4] = [
        AllocSpec {
            align: 16,
            bytes: MAX_SB_SQUARE.wrapping_mul(core::mem::size_of::<i32>()),
            debug_fmt: c"Failed to allocate obmc_buffer->wsrc at %s:%d",
            release_msg: c"Failed to allocate obmc_buffer->wsrc",
            line: 138,
            assert_expr: c"(error)->setjmp",
            func: c"alloc_obmc_buffers",
        },
        AllocSpec {
            align: 16,
            bytes: MAX_SB_SQUARE.wrapping_mul(core::mem::size_of::<i32>()),
            debug_fmt: c"Failed to allocate obmc_buffer->mask at %s:%d",
            release_msg: c"Failed to allocate obmc_buffer->mask",
            line: 141,
            assert_expr: c"(error)->setjmp",
            func: c"alloc_obmc_buffers",
        },
        AllocSpec {
            align: 16,
            bytes: (3 * MAX_SB_SQUARE).wrapping_mul(core::mem::size_of::<u8>()),
            debug_fmt: c"Failed to allocate obmc_buffer->above_pred at %s:%d",
            release_msg: c"Failed to allocate obmc_buffer->above_pred",
            line: 145,
            assert_expr: c"(error)->setjmp",
            func: c"alloc_obmc_buffers",
        },
        AllocSpec {
            align: 16,
            bytes: (3 * MAX_SB_SQUARE).wrapping_mul(core::mem::size_of::<u8>()),
            debug_fmt: c"Failed to allocate obmc_buffer->left_pred at %s:%d",
            release_msg: c"Failed to allocate obmc_buffer->left_pred",
            line: 149,
            assert_expr: c"(error)->setjmp",
            func: c"alloc_obmc_buffers",
        },
    ];

    #[inline]
    pub(super) fn ext_mi_alloc_spec(count: usize) -> AllocSpec {
        AllocSpec {
            align: 0,
            bytes: count.wrapping_mul(core::mem::size_of::<MB_MODE_INFO_EXT_FRAME>()),
            debug_fmt: c"Failed to allocate mbmi_ext_info->frame_base at %s:%d",
            release_msg: c"Failed to allocate mbmi_ext_info->frame_base",
            line: 51,
            assert_expr: c"((cm)->error)->setjmp",
            func: c"alloc_context_buffers_ext",
        }
    }

    #[inline]
    pub(super) fn run_alloc_plan(
        setjmp: i32,
        specs: &[AllocSpec],
        mut alloc_and_store: impl FnMut(usize, usize, usize) -> bool,
        mut report_err: impl FnMut(&'static CStr, Option<i32>),
    ) {
        for (idx, spec) in specs.iter().enumerate() {
            c_assert!(
                setjmp != 0,
                spec.assert_expr,
                HEADER_FILE,
                spec.line as u32,
                spec.func
            );
            if !alloc_and_store(idx, spec.align, spec.bytes) {
                if cfg!(debug_assertions) {
                    report_err(spec.debug_fmt, Some(spec.line));
                } else {
                    report_err(spec.release_msg, None);
                }
            }
        }
    }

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

    #[inline]
    pub(super) fn for_each_worker_cleanup(
        num_workers: i32,
        tf_workers: i32,
        tpl_workers: i32,
        monochrome: u8,
        mut cleanup_one: impl FnMut(i32, bool, bool, i32),
    ) {
        let (num_tf_workers, num_tpl_workers, num_planes) =
            worker_cleanup_counts(num_workers, tf_workers, tpl_workers, monochrome);
        for t in 1..num_workers {
            cleanup_one(t, t < num_tf_workers, t < num_tpl_workers, num_planes);
        }
    }

    #[inline]
    pub(super) fn take_compound_rd_ptrs(
        bufs: &mut CompoundTypeRdBuffers,
    ) -> [*mut core::ffi::c_void; 5] {
        let ptrs = [
            bufs.pred0.cast::<core::ffi::c_void>(),
            bufs.pred1.cast::<core::ffi::c_void>(),
            bufs.residual1.cast::<core::ffi::c_void>(),
            bufs.diff10.cast::<core::ffi::c_void>(),
            bufs.tmp_best_mask_buf.cast::<core::ffi::c_void>(),
        ];
        bufs.pred0 = core::ptr::null_mut();
        bufs.pred1 = core::ptr::null_mut();
        bufs.residual1 = core::ptr::null_mut();
        bufs.diff10 = core::ptr::null_mut();
        bufs.tmp_best_mask_buf = core::ptr::null_mut();
        ptrs
    }

    #[inline]
    pub(super) fn take_obmc_ptrs(obmc_buffer: &mut OBMCBuffer) -> [*mut core::ffi::c_void; 4] {
        let ptrs = [
            obmc_buffer.mask.cast::<core::ffi::c_void>(),
            obmc_buffer.above_pred.cast::<core::ffi::c_void>(),
            obmc_buffer.left_pred.cast::<core::ffi::c_void>(),
            obmc_buffer.wsrc.cast::<core::ffi::c_void>(),
        ];
        obmc_buffer.mask = core::ptr::null_mut();
        obmc_buffer.above_pred = core::ptr::null_mut();
        obmc_buffer.left_pred = core::ptr::null_mut();
        obmc_buffer.wsrc = core::ptr::null_mut();
        ptrs
    }

    #[inline]
    pub(super) fn take_thread_data_raw_ptrs(td: &mut ThreadData) -> [*mut core::ffi::c_void; 16] {
        let ptrs = [
            td.tctx.cast::<core::ffi::c_void>(),
            td.palette_buffer.cast::<core::ffi::c_void>(),
            td.tmp_conv_dst.cast::<core::ffi::c_void>(),
            td.upsample_pred.cast::<core::ffi::c_void>(),
            td.tmp_pred_bufs[0].cast::<core::ffi::c_void>(),
            td.tmp_pred_bufs[1].cast::<core::ffi::c_void>(),
            td.pixel_gradient_info.cast::<core::ffi::c_void>(),
            td.src_var_info_of_4x4_sub_blocks
                .cast::<core::ffi::c_void>(),
            td.vt64x64.cast::<core::ffi::c_void>(),
            td.hash_value_buffer[0].cast::<core::ffi::c_void>(),
            td.hash_value_buffer[1].cast::<core::ffi::c_void>(),
            td.mv_costs_alloc.cast::<core::ffi::c_void>(),
            td.dv_costs_alloc.cast::<core::ffi::c_void>(),
            td.counts.cast::<core::ffi::c_void>(),
            td.mb.sb_stats_cache.cast::<core::ffi::c_void>(),
            td.mb.sb_fp_stats.cast::<core::ffi::c_void>(),
        ];
        td.tctx = core::ptr::null_mut();
        td.palette_buffer = core::ptr::null_mut();
        td.tmp_conv_dst = core::ptr::null_mut();
        td.upsample_pred = core::ptr::null_mut();
        td.tmp_pred_bufs = [core::ptr::null_mut(); 2];
        td.pixel_gradient_info = core::ptr::null_mut();
        td.src_var_info_of_4x4_sub_blocks = core::ptr::null_mut();
        td.vt64x64 = core::ptr::null_mut();
        td.hash_value_buffer = [core::ptr::null_mut(); 2];
        td.mv_costs_alloc = core::ptr::null_mut();
        td.dv_costs_alloc = core::ptr::null_mut();
        td.counts = core::ptr::null_mut();
        td.mb.sb_stats_cache = core::ptr::null_mut();
        td.mb.sb_fp_stats = core::ptr::null_mut();
        ptrs
    }

    #[inline]
    pub(super) fn needs_source_scaling(
        scaled_width: i32,
        scaled_height: i32,
        unscaled_width: i32,
        unscaled_height: i32,
    ) -> bool {
        scaled_width != unscaled_width || scaled_height != unscaled_height
    }

    #[inline]
    pub(super) fn assert_scaled_source_dims(
        crop_width: i32,
        crop_height: i32,
        scaled_width: i32,
        scaled_height: i32,
    ) {
        c_assert!(
            crop_width == scaled_width,
            c"cpi->scaled_source.y_crop_width == scaled_width",
            HEADER_FILE,
            460,
            c"realloc_and_scale_source"
        );
        c_assert!(
            crop_height == scaled_height,
            c"cpi->scaled_source.y_crop_height == scaled_height",
            HEADER_FILE,
            461,
            c"realloc_and_scale_source"
        );
    }

    #[inline]
    pub(super) fn store_compound_rd_ptr(
        bufs: &mut CompoundTypeRdBuffers,
        idx: usize,
        p: *mut core::ffi::c_void,
    ) -> bool {
        match idx {
            0 => bufs.pred0 = p as *mut u8,
            1 => bufs.pred1 = p as *mut u8,
            2 => bufs.residual1 = p as *mut i16,
            3 => bufs.diff10 = p as *mut i16,
            _ => bufs.tmp_best_mask_buf = p as *mut u8,
        }
        !p.is_null()
    }

    #[inline]
    pub(super) fn store_obmc_ptr(
        obmc: &mut OBMCBuffer,
        idx: usize,
        p: *mut core::ffi::c_void,
    ) -> bool {
        match idx {
            0 => obmc.wsrc = p as *mut i32,
            1 => obmc.mask = p as *mut i32,
            2 => obmc.above_pred = p as *mut u8,
            _ => obmc.left_pred = p as *mut u8,
        }
        !p.is_null()
    }

    #[inline]
    pub(super) fn alloc_context_ext_plan(
        mi: &CommonModeInfoParams,
        info: &mut MBMIExtFrameBufferInfo,
        setjmp: i32,
        mut dealloc: impl FnMut(&mut MBMIExtFrameBufferInfo),
        mut alloc_fn: impl FnMut(usize, usize) -> *mut core::ffi::c_void,
        report: impl FnMut(&'static CStr, Option<i32>),
    ) {
        let (new_sz, cols) = ext_mi_alloc_layout(mi.mi_rows, mi.mi_cols, mi.mi_alloc_bsize);
        if new_sz > info.alloc_size {
            dealloc(info);
            let spec = [ext_mi_alloc_spec(new_sz as usize)];
            run_alloc_plan(
                setjmp,
                &spec,
                |_, align, bytes| {
                    let p = alloc_fn(align, bytes) as *mut MB_MODE_INFO_EXT_FRAME;
                    info.frame_base = p;
                    !p.is_null()
                },
                report,
            );
            info.alloc_size = new_sz;
        }
        info.stride = cols;
    }

    #[inline]
    pub(super) fn take_worker_td(slot: &mut EncWorkerData) -> Option<*mut ThreadData> {
        let td = slot.original_td;
        slot.td = core::ptr::null_mut();
        slot.original_td = core::ptr::null_mut();
        (!td.is_null()).then_some(td)
    }

    #[inline]
    pub(super) fn take_td_cleanup_ptrs(
        td: &mut ThreadData,
    ) -> (
        [*mut core::ffi::c_void; 16],
        *mut PICK_MODE_CONTEXT,
        *mut PC_TREE,
    ) {
        (
            take_thread_data_raw_ptrs(td),
            core::mem::replace(&mut td.firstpass_ctx, core::ptr::null_mut()),
            core::mem::replace(&mut td.pc_root, core::ptr::null_mut()),
        )
    }

    #[inline]
    pub(super) fn check_scaled_source_result(
        rc: i32,
        cw: i32,
        ch: i32,
        sw: i32,
        sh: i32,
    ) -> Option<&'static CStr> {
        if rc != 0 {
            return Some(c"Failed to reallocate scaled source buffer");
        }
        assert_scaled_source_dims(cw, ch, sw, sh);
        None
    }

    #[inline]
    pub(super) fn check_resize_ok(ok: bool) -> Option<&'static CStr> {
        (!ok).then_some(c"Failed to reallocate buffers during resize")
    }
}

macro_rules! alloc_ptr {
    ($align:expr, $bytes:expr) => {
        if $align == 0 {
            aom_malloc($bytes)
        } else {
            aom_memalign($align, $bytes)
        }
    };
}

macro_rules! report_error_with_line {
    ($error:expr, $msg:expr, $line:expr) => {
        match $line {
            Some(line) => aom_internal_error(
                $error,
                AOM_CODEC_MEM_ERROR,
                $msg.as_ptr(),
                safe::HEADER_FILE.as_ptr(),
                line,
            ),
            None => aom_internal_error($error, AOM_CODEC_MEM_ERROR, $msg.as_ptr()),
        }
    };
}

// SAFETY: caller guarantees `error` and `bufs` point to valid structures, with
// `(*error).setjmp != 0` installed to catch `AOM_CODEC_MEM_ERROR`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn alloc_compound_type_rd_buffers(
    err: *mut aom_internal_error_info,
    bufs: *mut CompoundTypeRdBuffers,
) {
    safe::run_alloc_plan(
        (*err).setjmp,
        &safe::COMPOUND_RD_SPECS,
        |i, a, b| safe::store_compound_rd_ptr(&mut *bufs, i, alloc_ptr!(a, b)),
        |m, l| report_error_with_line!(err, m, l),
    );
}

// SAFETY: caller guarantees `cm` and `mbmi_ext_info` point to valid structures,
// with `(*(*cm).error).setjmp != 0` installed to catch `AOM_CODEC_MEM_ERROR`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn alloc_context_buffers_ext(
    cm: *mut AV1_COMMON,
    info: *mut MBMIExtFrameBufferInfo,
) {
    let err = (*cm).error;
    safe::alloc_context_ext_plan(
        &(*cm).mi_params,
        &mut *info,
        (*err).setjmp,
        |x| dealloc_context_buffers_ext(x),
        |a, b| alloc_ptr!(a, b),
        |m, l| report_error_with_line!(err, m, l),
    );
}

// SAFETY: caller guarantees `cpi` points to a valid, exclusively accessible
// `AV1_COMP` during frame setup with `(*(*cpi).common.error).setjmp != 0`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn alloc_mb_mode_info_buffers(cpi: *mut AV1_COMP) {
    let cm = &raw mut (*cpi).common;
    if av1_alloc_context_buffers(
        cm as *mut AV1Common,
        (*cm).width,
        (*cm).height,
        (*cpi).sf.part_sf.default_min_partition_size,
    ) != 0
    {
        aom_internal_error(
            (*cm).error,
            AOM_CODEC_MEM_ERROR,
            c"Failed to allocate context buffers".as_ptr(),
        );
    }
    if is_stat_generation_stage(cpi) == 0 {
        alloc_context_buffers_ext(cm, &raw mut (*cpi).mbmi_ext_info);
    }
}

// SAFETY: caller guarantees `obmc_buffer` and `error` point to valid structures,
// with `(*error).setjmp != 0` installed to catch `AOM_CODEC_MEM_ERROR`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn alloc_obmc_buffers(
    obmc: *mut OBMCBuffer,
    err: *mut aom_internal_error_info,
) {
    safe::run_alloc_plan(
        (*err).setjmp,
        &safe::OBMC_SPECS,
        |i, a, b| safe::store_obmc_ptr(&mut *obmc, i, alloc_ptr!(a, b)),
        |m, l| report_error_with_line!(err, m, l),
    );
}

// SAFETY: caller guarantees `mbmi_ext_info` points to a valid struct whose
// `frame_base` is null or was allocated via `aom_malloc`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn dealloc_context_buffers_ext(
    info: *mut MBMIExtFrameBufferInfo,
) {
    let p = core::mem::replace(&mut (*info).frame_base, core::ptr::null_mut());
    (*info).alloc_size = 0;
    aom_free(p.cast());
}

// SAFETY: caller guarantees `ppi` points to an exclusively accessible
// `AV1_PRIMARY` after all worker threads have joined, with `tile_thr_data`
// covering `num_workers` entries.
#[inline]
pub(crate) unsafe extern "C-unwind" fn free_thread_data(ppi: *mut AV1_PRIMARY) {
    let (mt, hbd) = (
        &raw mut (*ppi).p_mt_info,
        (*ppi).seq_params.use_highbitdepth as i32,
    );
    safe::for_each_worker_cleanup(
        (*mt).num_workers,
        (*mt).num_mod_workers[MOD_TF as usize],
        (*mt).num_mod_workers[MOD_TPL as usize],
        (*ppi).seq_params.monochrome,
        |t, tf, tpl, np| {
            let Some(td) = safe::take_worker_td(&mut *(*mt).tile_thr_data.offset(t as isize))
            else {
                return;
            };
            let (ptrs, fp, pc) = safe::take_td_cleanup_ptrs(&mut *td);
            for p in ptrs {
                aom_free(p);
            }
            release_compound_type_rd_buffers(&raw mut (*td).comp_rd_buffer);
            release_obmc_buffers(&raw mut (*td).obmc_buffer);
            av1_free_pmc(fp, np);
            av1_free_shared_coeff_buffer(&raw mut (*td).shared_coeff_buf);
            av1_free_sms_tree(td);
            if tf {
                tf_dealloc_data(&raw mut (*td).tf_data, hbd);
            }
            if tpl {
                tpl_dealloc_temp_buffers(&raw mut (*td).tpl_tmp_buffers);
            }
            gm_dealloc_data(&raw mut (*td).gm_data);
            av1_dealloc_mb_data(&raw mut (*td).mb, np);
            av1_free_pc_tree_recursive(pc, np, 0, 0, SEARCH_PARTITION as PARTITION_SEARCH_TYPE);
            av1_dealloc_mb_wiener_var_pred_buf(td);
            aom_free(td.cast());
        },
    );
}

// SAFETY: caller guarantees `cpi` points to a valid, exclusively accessible
// `AV1_COMP` with initialized `unscaled_source`, `common.seq_params`, and
// `(*(*cpi).common.error).setjmp != 0`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn realloc_and_scale_source(
    cpi: *mut AV1_COMP,
    sw: i32,
    sh: i32,
) -> *mut YV12_BUFFER_CONFIG {
    let (cm, u, s) = (
        &raw mut (*cpi).common,
        (*cpi).unscaled_source,
        &raw mut (*cpi).scaled_source,
    );
    let (uw, uh) = (
        (*u).c2rust_unnamed_1.c2rust_unnamed.y_crop_width,
        (*u).c2rust_unnamed_2.c2rust_unnamed.y_crop_height,
    );
    if !safe::needs_source_scaling(sw, sh, uw, uh) {
        return u;
    }
    let (sq, err) = (&*(*cm).seq_params, (*cm).error);
    let rc = aom_realloc_frame_buffer(
        s,
        sw,
        sh,
        sq.subsampling_x,
        sq.subsampling_y,
        sq.use_highbitdepth as i32,
        AOM_BORDER_IN_PIXELS,
        (*cm).features.byte_alignment,
        core::ptr::null_mut(),
        None,
        core::ptr::null_mut(),
        (*cpi).alloc_pyramid,
        0,
    );
    let (cw, ch) = (
        (*s).c2rust_unnamed_1.c2rust_unnamed.y_crop_width,
        (*s).c2rust_unnamed_2.c2rust_unnamed.y_crop_height,
    );
    if let Some(m) = safe::check_scaled_source_result(rc, cw, ch, sw, sh) {
        aom_internal_error(err, AOM_CODEC_MEM_ERROR, m.as_ptr());
    }
    let ok =
        av1_resize_and_extend_frame_nonnormative(u, s, sq.bit_depth as i32, av1_num_planes(cm));
    if let Some(m) = safe::check_resize_ok(ok) {
        aom_internal_error(err, AOM_CODEC_MEM_ERROR, m.as_ptr());
    }
    s
}

// SAFETY: caller guarantees `bufs` points to a valid `CompoundTypeRdBuffers`
// whose non-null pointers were allocated via `aom_memalign`/`aom_malloc`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn release_compound_type_rd_buffers(
    bufs: *mut CompoundTypeRdBuffers,
) {
    for p in safe::take_compound_rd_ptrs(&mut *bufs) {
        aom_free(p);
    }
}

// SAFETY: caller guarantees `obmc_buffer` points to a valid `OBMCBuffer` whose
// non-null pointers were allocated via `aom_memalign`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn release_obmc_buffers(obmc: *mut OBMCBuffer) {
    for p in safe::take_obmc_ptrs(&mut *obmc) {
        aom_free(p);
    }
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

    #[test]
    fn alloc_and_release_compound_and_obmc_buffers_miri() {
        // SAFETY: zeroed structs are valid initial states for alloc/release.
        let mut err: aom_internal_error_info = unsafe { MaybeUninit::zeroed().assume_init() };
        err.setjmp = 1;
        let mut comp: CompoundTypeRdBuffers = unsafe { MaybeUninit::zeroed().assume_init() };
        let mut obmc: OBMCBuffer = unsafe { MaybeUninit::zeroed().assume_init() };
        // SAFETY: `err`, `comp`, and `obmc` are live and exclusively owned.
        unsafe {
            alloc_compound_type_rd_buffers(&raw mut err, &raw mut comp);
            assert!(!comp.pred0.is_null());
            assert!(!comp.pred1.is_null());
            assert!(!comp.residual1.is_null());
            assert!(!comp.diff10.is_null());
            assert!(!comp.tmp_best_mask_buf.is_null());
            release_compound_type_rd_buffers(&raw mut comp);
            assert!(comp.pred0.is_null());
            assert!(comp.pred1.is_null());
            assert!(comp.residual1.is_null());
            assert!(comp.diff10.is_null());
            assert!(comp.tmp_best_mask_buf.is_null());
            // Idempotent second release.
            release_compound_type_rd_buffers(&raw mut comp);

            alloc_obmc_buffers(&raw mut obmc, &raw mut err);
            assert!(!obmc.wsrc.is_null());
            assert!(!obmc.mask.is_null());
            assert!(!obmc.above_pred.is_null());
            assert!(!obmc.left_pred.is_null());
            release_obmc_buffers(&raw mut obmc);
            assert!(obmc.wsrc.is_null());
            assert!(obmc.mask.is_null());
            assert!(obmc.above_pred.is_null());
            assert!(obmc.left_pred.is_null());
            release_obmc_buffers(&raw mut obmc);
        }
    }

    #[test]
    fn alloc_and_dealloc_context_buffers_ext_miri() {
        // SAFETY: zeroed structs are valid initial states for ext MI setup.
        let mut err: aom_internal_error_info = unsafe { MaybeUninit::zeroed().assume_init() };
        err.setjmp = 1;
        let mut cm: Box<AV1_COMMON> = Box::new(unsafe { MaybeUninit::zeroed().assume_init() });
        cm.error = &raw mut err;
        cm.mi_params.mi_rows = 16;
        cm.mi_params.mi_cols = 16;
        cm.mi_params.mi_alloc_bsize = BLOCK_8X8 as BLOCK_SIZE;
        let mut ext: MBMIExtFrameBufferInfo = unsafe { MaybeUninit::zeroed().assume_init() };
        // SAFETY: `cm` and `ext` are live and exclusively owned.
        unsafe {
            alloc_context_buffers_ext(&raw mut *cm, &raw mut ext);
            assert!(!ext.frame_base.is_null());
            assert_eq!(ext.alloc_size, 64);
            assert_eq!(ext.stride, 8);
            // Grow triggers free-null-then-realloc.
            cm.mi_params.mi_rows = 32;
            alloc_context_buffers_ext(&raw mut *cm, &raw mut ext);
            assert!(!ext.frame_base.is_null());
            assert_eq!(ext.alloc_size, 128);
            dealloc_context_buffers_ext(&raw mut ext);
            assert!(ext.frame_base.is_null());
            assert_eq!(ext.alloc_size, 0);
        }
    }
}
