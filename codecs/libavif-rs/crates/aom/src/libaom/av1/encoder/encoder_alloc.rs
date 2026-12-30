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
use crate::platform::c_assert;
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
}

macro_rules! report_mem_error {
    ($error:expr, $debug_fmt:expr, $release_msg:expr, $line:expr) => {
        if cfg!(debug_assertions) {
            aom_internal_error(
                $error,
                AOM_CODEC_MEM_ERROR,
                $debug_fmt.as_ptr(),
                c"upstream/aom/av1/encoder/encoder_alloc.h".as_ptr(),
                $line,
            );
        } else {
            aom_internal_error($error, AOM_CODEC_MEM_ERROR, $release_msg.as_ptr());
        }
    };
}

macro_rules! alloc_memalign_checked {
    ($ty:ty, $error:expr, $align:expr, $count:expr, $debug_fmt:expr, $release_msg:expr, $line:expr, $func:expr) => {{
        c_assert!(
            (*$error).setjmp != 0,
            c"(error)->setjmp",
            c"upstream/aom/av1/encoder/encoder_alloc.h",
            $line,
            $func
        );
        let ptr =
            aom_memalign($align, ($count).wrapping_mul(core::mem::size_of::<$ty>())) as *mut $ty;
        if ptr.is_null() {
            report_mem_error!($error, $debug_fmt, $release_msg, $line);
        }
        ptr
    }};
}

macro_rules! alloc_malloc_checked {
    ($ty:ty, $error:expr, $count:expr, $debug_fmt:expr, $release_msg:expr, $line:expr, $assert_expr:expr, $func:expr) => {{
        c_assert!(
            (*$error).setjmp != 0,
            $assert_expr,
            c"upstream/aom/av1/encoder/encoder_alloc.h",
            $line,
            $func
        );
        let ptr = aom_malloc(($count).wrapping_mul(core::mem::size_of::<$ty>())) as *mut $ty;
        if ptr.is_null() {
            report_mem_error!($error, $debug_fmt, $release_msg, $line);
        }
        ptr
    }};
}

// SAFETY: caller guarantees `error` and `bufs` point to valid structures, with
// `(*error).setjmp != 0` installed to catch `AOM_CODEC_MEM_ERROR`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn alloc_compound_type_rd_buffers(
    error: *mut aom_internal_error_info,
    bufs: *mut CompoundTypeRdBuffers,
) {
    let f = c"alloc_compound_type_rd_buffers";
    (*bufs).pred0 = alloc_memalign_checked!(
        u8,
        error,
        16,
        2 * MAX_SB_SQUARE,
        c"Failed to allocate bufs->pred0 at %s:%d",
        c"Failed to allocate bufs->pred0",
        168,
        f
    );
    (*bufs).pred1 = alloc_memalign_checked!(
        u8,
        error,
        16,
        2 * MAX_SB_SQUARE,
        c"Failed to allocate bufs->pred1 at %s:%d",
        c"Failed to allocate bufs->pred1",
        171,
        f
    );
    (*bufs).residual1 = alloc_memalign_checked!(
        i16,
        error,
        32,
        MAX_SB_SQUARE,
        c"Failed to allocate bufs->residual1 at %s:%d",
        c"Failed to allocate bufs->residual1",
        174,
        f
    );
    (*bufs).diff10 = alloc_memalign_checked!(
        i16,
        error,
        32,
        MAX_SB_SQUARE,
        c"Failed to allocate bufs->diff10 at %s:%d",
        c"Failed to allocate bufs->diff10",
        177,
        f
    );
    (*bufs).tmp_best_mask_buf = alloc_malloc_checked!(
        u8,
        error,
        2 * MAX_SB_SQUARE,
        c"Failed to allocate bufs->tmp_best_mask_buf at %s:%d",
        c"Failed to allocate bufs->tmp_best_mask_buf",
        180,
        c"(error)->setjmp",
        f
    );
}

// SAFETY: caller guarantees `cm` and `mbmi_ext_info` point to valid structures,
// with `(*(*cm).error).setjmp != 0` installed to catch `AOM_CODEC_MEM_ERROR`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn alloc_context_buffers_ext(
    cm: *mut AV1_COMMON,
    mbmi_ext_info: *mut MBMIExtFrameBufferInfo,
) {
    let mi_params = &raw const (*cm).mi_params;
    let (new_ext_mi_size, mi_alloc_cols) = safe::ext_mi_alloc_layout(
        (*mi_params).mi_rows,
        (*mi_params).mi_cols,
        (*mi_params).mi_alloc_bsize,
    );
    if new_ext_mi_size > (*mbmi_ext_info).alloc_size {
        dealloc_context_buffers_ext(mbmi_ext_info);
        (*mbmi_ext_info).frame_base = alloc_malloc_checked!(
            MB_MODE_INFO_EXT_FRAME,
            (*cm).error,
            new_ext_mi_size as usize,
            c"Failed to allocate mbmi_ext_info->frame_base at %s:%d",
            c"Failed to allocate mbmi_ext_info->frame_base",
            51,
            c"((cm)->error)->setjmp",
            c"alloc_context_buffers_ext"
        );
        (*mbmi_ext_info).alloc_size = new_ext_mi_size;
    }
    (*mbmi_ext_info).stride = mi_alloc_cols;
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
    obmc_buffer: *mut OBMCBuffer,
    error: *mut aom_internal_error_info,
) {
    let f = c"alloc_obmc_buffers";
    (*obmc_buffer).wsrc = alloc_memalign_checked!(
        i32,
        error,
        16,
        MAX_SB_SQUARE,
        c"Failed to allocate obmc_buffer->wsrc at %s:%d",
        c"Failed to allocate obmc_buffer->wsrc",
        138,
        f
    );
    (*obmc_buffer).mask = alloc_memalign_checked!(
        i32,
        error,
        16,
        MAX_SB_SQUARE,
        c"Failed to allocate obmc_buffer->mask at %s:%d",
        c"Failed to allocate obmc_buffer->mask",
        141,
        f
    );
    (*obmc_buffer).above_pred = alloc_memalign_checked!(
        u8,
        error,
        16,
        3 * MAX_SB_SQUARE,
        c"Failed to allocate obmc_buffer->above_pred at %s:%d",
        c"Failed to allocate obmc_buffer->above_pred",
        145,
        f
    );
    (*obmc_buffer).left_pred = alloc_memalign_checked!(
        u8,
        error,
        16,
        3 * MAX_SB_SQUARE,
        c"Failed to allocate obmc_buffer->left_pred at %s:%d",
        c"Failed to allocate obmc_buffer->left_pred",
        149,
        f
    );
}

// SAFETY: caller guarantees `mbmi_ext_info` points to a valid struct whose
// `frame_base` is null or was allocated via `aom_malloc`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn dealloc_context_buffers_ext(
    mbmi_ext_info: *mut MBMIExtFrameBufferInfo,
) {
    aom_free((*mbmi_ext_info).frame_base.cast::<core::ffi::c_void>());
    (*mbmi_ext_info).frame_base = core::ptr::null_mut();
    (*mbmi_ext_info).alloc_size = 0;
}

// SAFETY: caller guarantees `ppi` points to an exclusively accessible
// `AV1_PRIMARY` after all worker threads have joined, with `tile_thr_data`
// covering `num_workers` entries.
#[inline]
pub(crate) unsafe extern "C-unwind" fn free_thread_data(ppi: *mut AV1_PRIMARY) {
    let p_mt_info = &raw mut (*ppi).p_mt_info;
    let num_workers = (*p_mt_info).num_workers;
    let (num_tf_workers, num_tpl_workers, num_planes) = safe::worker_cleanup_counts(
        num_workers,
        (*p_mt_info).num_mod_workers[MOD_TF as usize],
        (*p_mt_info).num_mod_workers[MOD_TPL as usize],
        (*ppi).seq_params.monochrome,
    );
    let is_highbitdepth = (*ppi).seq_params.use_highbitdepth as i32;

    for t in 1..num_workers {
        let thread_data = (*p_mt_info).tile_thr_data.offset(t as isize);
        (*thread_data).td = (*thread_data).original_td;
        let td = (*thread_data).td;
        if td.is_null() {
            continue;
        }
        aom_free((*td).tctx.cast::<core::ffi::c_void>());
        aom_free((*td).palette_buffer.cast::<core::ffi::c_void>());
        aom_free((*td).tmp_conv_dst.cast::<core::ffi::c_void>());
        aom_free((*td).upsample_pred.cast::<core::ffi::c_void>());
        release_compound_type_rd_buffers(&raw mut (*td).comp_rd_buffer);
        for j in 0..2 {
            aom_free((*td).tmp_pred_bufs[j].cast::<core::ffi::c_void>());
        }
        aom_free((*td).pixel_gradient_info.cast::<core::ffi::c_void>());
        aom_free(
            (*td)
                .src_var_info_of_4x4_sub_blocks
                .cast::<core::ffi::c_void>(),
        );
        release_obmc_buffers(&raw mut (*td).obmc_buffer);
        aom_free((*td).vt64x64.cast::<core::ffi::c_void>());
        for x in 0..2 {
            aom_free((*td).hash_value_buffer[x].cast::<core::ffi::c_void>());
            (*td).hash_value_buffer[x] = core::ptr::null_mut();
        }
        aom_free((*td).mv_costs_alloc.cast::<core::ffi::c_void>());
        (*td).mv_costs_alloc = core::ptr::null_mut();
        aom_free((*td).dv_costs_alloc.cast::<core::ffi::c_void>());
        (*td).dv_costs_alloc = core::ptr::null_mut();
        aom_free((*td).counts.cast::<core::ffi::c_void>());
        av1_free_pmc((*td).firstpass_ctx, num_planes);
        (*td).firstpass_ctx = core::ptr::null_mut();
        av1_free_shared_coeff_buffer(&raw mut (*td).shared_coeff_buf);
        av1_free_sms_tree(td);
        if t < num_tf_workers {
            tf_dealloc_data(&raw mut (*td).tf_data, is_highbitdepth);
        }
        if t < num_tpl_workers {
            tpl_dealloc_temp_buffers(&raw mut (*td).tpl_tmp_buffers);
        }
        gm_dealloc_data(&raw mut (*td).gm_data);
        av1_dealloc_mb_data(&raw mut (*td).mb, num_planes);
        aom_free((*td).mb.sb_stats_cache.cast::<core::ffi::c_void>());
        (*td).mb.sb_stats_cache = core::ptr::null_mut();
        aom_free((*td).mb.sb_fp_stats.cast::<core::ffi::c_void>());
        (*td).mb.sb_fp_stats = core::ptr::null_mut();
        av1_free_pc_tree_recursive(
            (*td).pc_root,
            num_planes,
            0,
            0,
            SEARCH_PARTITION as PARTITION_SEARCH_TYPE,
        );
        (*td).pc_root = core::ptr::null_mut();
        av1_dealloc_mb_wiener_var_pred_buf(td);
        aom_free(td.cast::<core::ffi::c_void>());
        (*thread_data).td = core::ptr::null_mut();
        (*thread_data).original_td = core::ptr::null_mut();
    }
}

// SAFETY: caller guarantees `cpi` points to a valid, exclusively accessible
// `AV1_COMP` with initialized `unscaled_source`, `common.seq_params`, and
// `(*(*cpi).common.error).setjmp != 0`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn realloc_and_scale_source(
    cpi: *mut AV1_COMP,
    scaled_width: i32,
    scaled_height: i32,
) -> *mut YV12_BUFFER_CONFIG {
    let cm = &raw mut (*cpi).common;
    let num_planes = av1_num_planes(cm);
    let unscaled = (*cpi).unscaled_source;
    if scaled_width == (*unscaled).c2rust_unnamed_1.c2rust_unnamed.y_crop_width
        && scaled_height == (*unscaled).c2rust_unnamed_2.c2rust_unnamed.y_crop_height
    {
        return unscaled;
    }
    let seq = (*cm).seq_params;
    if aom_realloc_frame_buffer(
        &raw mut (*cpi).scaled_source,
        scaled_width,
        scaled_height,
        (*seq).subsampling_x,
        (*seq).subsampling_y,
        (*seq).use_highbitdepth as i32,
        AOM_BORDER_IN_PIXELS,
        (*cm).features.byte_alignment,
        core::ptr::null_mut(),
        None,
        core::ptr::null_mut(),
        (*cpi).alloc_pyramid,
        0,
    ) != 0
    {
        aom_internal_error(
            (*cm).error,
            AOM_CODEC_MEM_ERROR,
            c"Failed to reallocate scaled source buffer".as_ptr(),
        );
    }
    c_assert!(
        (*cpi)
            .scaled_source
            .c2rust_unnamed_1
            .c2rust_unnamed
            .y_crop_width
            == scaled_width,
        c"cpi->scaled_source.y_crop_width == scaled_width",
        c"upstream/aom/av1/encoder/encoder_alloc.h",
        460,
        c"realloc_and_scale_source"
    );
    c_assert!(
        (*cpi)
            .scaled_source
            .c2rust_unnamed_2
            .c2rust_unnamed
            .y_crop_height
            == scaled_height,
        c"cpi->scaled_source.y_crop_height == scaled_height",
        c"upstream/aom/av1/encoder/encoder_alloc.h",
        461,
        c"realloc_and_scale_source"
    );
    if !av1_resize_and_extend_frame_nonnormative(
        unscaled,
        &raw mut (*cpi).scaled_source,
        (*seq).bit_depth as i32,
        num_planes,
    ) {
        aom_internal_error(
            (*cm).error,
            AOM_CODEC_MEM_ERROR,
            c"Failed to reallocate buffers during resize".as_ptr(),
        );
    }
    &raw mut (*cpi).scaled_source
}

// SAFETY: caller guarantees `bufs` points to a valid `CompoundTypeRdBuffers`
// whose non-null pointers were allocated via `aom_memalign`/`aom_malloc`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn release_compound_type_rd_buffers(
    bufs: *mut CompoundTypeRdBuffers,
) {
    aom_free((*bufs).pred0.cast::<core::ffi::c_void>());
    aom_free((*bufs).pred1.cast::<core::ffi::c_void>());
    aom_free((*bufs).residual1.cast::<core::ffi::c_void>());
    aom_free((*bufs).diff10.cast::<core::ffi::c_void>());
    aom_free((*bufs).tmp_best_mask_buf.cast::<core::ffi::c_void>());
    (*bufs).pred0 = core::ptr::null_mut();
    (*bufs).pred1 = core::ptr::null_mut();
    (*bufs).residual1 = core::ptr::null_mut();
    (*bufs).diff10 = core::ptr::null_mut();
    (*bufs).tmp_best_mask_buf = core::ptr::null_mut();
}

// SAFETY: caller guarantees `obmc_buffer` points to a valid `OBMCBuffer` whose
// non-null pointers were allocated via `aom_memalign`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn release_obmc_buffers(obmc_buffer: *mut OBMCBuffer) {
    aom_free((*obmc_buffer).mask.cast::<core::ffi::c_void>());
    aom_free((*obmc_buffer).above_pred.cast::<core::ffi::c_void>());
    aom_free((*obmc_buffer).left_pred.cast::<core::ffi::c_void>());
    aom_free((*obmc_buffer).wsrc.cast::<core::ffi::c_void>());
    (*obmc_buffer).mask = core::ptr::null_mut();
    (*obmc_buffer).above_pred = core::ptr::null_mut();
    (*obmc_buffer).left_pred = core::ptr::null_mut();
    (*obmc_buffer).wsrc = core::ptr::null_mut();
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
