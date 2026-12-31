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

// Ported from upstream/aom/av1/decoder/decoder.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use ::core::ffi::c_void;
use ::core::mem::size_of;
use ::core::ptr;

use crate::aom::aom_codec::{aom_internal_error, aom_set_error};
use crate::aom::aom_image::aom_img_metadata_array_free;
use crate::aom_dsp::aom_dsp_rtcd::aom_dsp_rtcd;
use crate::aom_mem::aom_mem::{aom_free, aom_memalign};
use crate::aom_scale::aom_scale_rtcd::aom_scale_rtcd;
use crate::aom_scale::generic::yv12config::aom_free_frame_buffer;
use crate::aom_scale::generic::yv12extend::aom_yv12_copy_frame_c;
use crate::aom_util::aom_thread::aom_get_worker_interface;
use crate::av1::common::alloccommon::av1_remove_common;
use crate::av1::common::av1_common_int::{
    assign_cur_frame_new_fb, av1_num_planes, get_ref_frame, get_ref_frame_buf, lock_buffer_pool,
    unlock_buffer_pool,
};
use crate::av1::common::av1_loopfilter::av1_loop_filter_init;
use crate::av1::common::av1_rtcd::av1_rtcd;
use crate::av1::common::blockd::is_inter_block;
use crate::av1::common::quant_common::av1_qm_init;
use crate::av1::common::reconinter::av1_init_wedge_masks;
use crate::av1::common::reconintra::av1_init_intra_predictors;
use crate::av1::common::restoration::av1_loop_restoration_precal;
use crate::av1::common::thread_common::{av1_loop_filter_dealloc, av1_loop_restoration_dealloc};
use crate::av1::decoder::decodeframe::{av1_dec_row_mt_dealloc, av1_free_mc_tmp_buf};
use crate::av1::decoder::obu::aom_decode_frame_from_obus;
use crate::av1::decoder::types::*;
use crate::av1::encoder::encoder_utils::equal_dimensions_and_border;
use crate::platform::c_assert;
use crate::types::*;

#[forbid(unsafe_code)]
mod core {
    use crate::av1::common::av1_common_int::calc_mi_size;
    use crate::av1::common::common_data::{mi_size_high, mi_size_wide};
    use crate::platform::c_assert;
    use crate::types::*;

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub(super) struct DecMbMiLayout {
        pub(super) mi_cols: i32,
        pub(super) mi_rows: i32,
        pub(super) mi_stride: i32,
        pub(super) mb_cols: i32,
        pub(super) mb_rows: i32,
        pub(super) mbs: i32,
        pub(super) mi_alloc_bsize: BLOCK_SIZE,
        pub(super) mi_alloc_stride: i32,
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub(super) struct PlaneDims {
        pub(super) y_width: i32,
        pub(super) y_height: i32,
        pub(super) uv_width: i32,
        pub(super) uv_height: i32,
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub(super) enum OutputFrameSlot {
        Append(usize),
        Overflow,
        ReplaceFirst,
        SetFirst,
    }

    pub(super) fn compute_dec_mb_mi(width: i32, height: i32) -> DecMbMiLayout {
        let aligned_width = (width + ((1 << 3) - 1)) & !((1 << 3) - 1);
        let aligned_height = (height + ((1 << 3) - 1)) & !((1 << 3) - 1);
        let mi_cols = aligned_width >> MI_SIZE_LOG2;
        let mi_rows = aligned_height >> MI_SIZE_LOG2;
        let mi_stride = calc_mi_size(mi_cols);
        let mb_cols = (mi_cols + (1 << 2 >> 1)) >> 2;
        let mb_rows = (mi_rows + (1 << 2 >> 1)) >> 2;
        let mbs = mb_rows * mb_cols;
        let mi_alloc_bsize = BLOCK_4X4;
        c_assert!(
            mi_size_wide[mi_alloc_bsize as usize] as i32
                == mi_size_high[mi_alloc_bsize as usize] as i32,
            c"mi_size_wide[mi_params->mi_alloc_bsize] == mi_size_high[mi_params->mi_alloc_bsize]",
            c"upstream/aom/av1/decoder/decoder.c",
            69,
            c"dec_set_mb_mi"
        );
        DecMbMiLayout {
            mi_cols,
            mi_rows,
            mi_stride,
            mb_cols,
            mb_rows,
            mbs,
            mi_alloc_bsize,
            mi_alloc_stride: mi_stride,
        }
    }

    #[inline]
    pub(super) fn dec_mi_grid_count(mi_stride: i32, mi_rows: i32) -> usize {
        (mi_stride * calc_mi_size(mi_rows)) as usize
    }

    #[inline]
    pub(super) fn decrement_ref_count(ref_count: &mut i32, has_raw_data: bool) -> bool {
        *ref_count -= 1;
        c_assert!(
            *ref_count >= 0,
            c"buf->ref_count >= 0",
            c"upstream/aom/av1/decoder/decoder.h",
            473,
            c"decrease_ref_count"
        );
        *ref_count == 0 && has_raw_data
    }

    #[inline]
    pub(super) fn clear_raw_frame_buffer(fb: &mut aom_codec_frame_buffer_t) {
        fb.data = ::core::ptr::null_mut();
        fb.size = 0;
        fb.priv_0 = ::core::ptr::null_mut();
    }

    pub(super) fn palette_planes_to_visit(
        is_inter: bool,
        num_planes: i32,
        is_chroma_ref: bool,
        palette_sizes: [u8; 2],
    ) -> ([i32; 2], usize) {
        let mut planes = [0i32; 2];
        let mut count = 0usize;
        if is_inter {
            return (planes, 0);
        }
        let max_plane = num_planes.min(2);
        for plane in 0..max_plane {
            let size = palette_sizes[plane as usize];
            if plane == 0 || is_chroma_ref {
                if size != 0 {
                    planes[count] = plane;
                    count += 1;
                }
            } else {
                c_assert!(
                    size == 0,
                    c"xd->mi[0]->palette_mode_info.palette_size[plane] == 0",
                    c"upstream/aom/av1/decoder/decoder.c",
                    252,
                    c"av1_visit_palette"
                );
            }
        }
        (planes, count)
    }

    #[inline]
    pub(super) const fn equal_plane_dimensions(a: PlaneDims, b: PlaneDims) -> bool {
        a.y_height == b.y_height
            && a.y_width == b.y_width
            && a.uv_height == b.uv_height
            && a.uv_width == b.uv_width
    }

    pub(super) fn refresh_frame_slots(mask: i32) -> ([usize; REF_FRAMES as usize], usize) {
        let mut slots = [0usize; REF_FRAMES as usize];
        let mut count = 0usize;
        for ref_index in 0..REF_FRAMES as usize {
            if (mask >> ref_index) & 1 != 0 {
                slots[count] = ref_index;
                count += 1;
            }
        }
        (slots, count)
    }

    pub(super) fn plan_output_frame_slot(
        output_all_layers: bool,
        num_output_frames: usize,
    ) -> OutputFrameSlot {
        if output_all_layers {
            if num_output_frames >= MAX_NUM_SPATIAL_LAYERS as usize {
                OutputFrameSlot::Overflow
            } else {
                OutputFrameSlot::Append(num_output_frames)
            }
        } else {
            c_assert!(
                num_output_frames == 0 || num_output_frames == 1,
                c"pbi->num_output_frames == 0 || pbi->num_output_frames == 1",
                c"upstream/aom/av1/decoder/decoder.c",
                404,
                c"update_frame_buffers"
            );
            if num_output_frames > 0 {
                OutputFrameSlot::ReplaceFirst
            } else {
                OutputFrameSlot::SetFirst
            }
        }
    }

    #[inline]
    pub(super) const fn should_reuse_prev_seg_map(
        show_existing_frame: i32,
        seg_enabled: u8,
        has_prev_frame: bool,
        mi_rows: i32,
        mi_cols: i32,
        prev_mi_rows: i32,
        prev_mi_cols: i32,
    ) -> bool {
        show_existing_frame == 0
            && seg_enabled != 0
            && has_prev_frame
            && mi_rows == prev_mi_rows
            && mi_cols == prev_mi_cols
    }

    #[inline]
    pub(super) const fn valid_output_frame_index(
        index: usize,
        num_output_frames: usize,
    ) -> Option<usize> {
        if index < num_output_frames {
            Some(index)
        } else {
            None
        }
    }

    #[inline]
    pub(super) const fn last_output_frame_index(num_output_frames: usize) -> Option<usize> {
        num_output_frames.checked_sub(1)
    }
}

// SAFETY: caller guarantees `buf` is null or points to a live `RefCntBuffer`
// under `pool`'s buffer-pool lock, and when `buf->ref_count` reaches 0 with a
// non-null `raw_frame_buffer.data`, `pool->release_fb_cb` is valid to invoke
// with `pool->cb_priv`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn decrease_ref_count(
    buf: *mut RefCntBuffer,
    pool: *mut BufferPool,
) {
    if !buf.is_null() {
        let mut ref_count = (*buf).ref_count;
        let has_raw_data = !(*buf).raw_frame_buffer.data.is_null();
        let should_release = core::decrement_ref_count(&mut ref_count, has_raw_data);
        (*buf).ref_count = ref_count;
        if should_release {
            ((*pool).release_fb_cb).expect("non-null function pointer")(
                (*pool).cb_priv,
                &raw mut (*buf).raw_frame_buffer,
            );
            core::clear_raw_frame_buffer(&mut (*buf).raw_frame_buffer);
        }
    }
}

// SAFETY: caller guarantees `mi_params` points to a valid `CommonModeInfoParams`.
unsafe extern "C-unwind" fn dec_set_mb_mi(
    mi_params: *mut CommonModeInfoParams,
    width: i32,
    height: i32,
    _min_partition_size: BLOCK_SIZE,
) {
    let layout = core::compute_dec_mb_mi(width, height);
    (*mi_params).mi_cols = layout.mi_cols;
    (*mi_params).mi_rows = layout.mi_rows;
    (*mi_params).mi_stride = layout.mi_stride;
    (*mi_params).mb_cols = layout.mb_cols;
    (*mi_params).mb_rows = layout.mb_rows;
    (*mi_params).MBs = layout.mbs;
    (*mi_params).mi_alloc_bsize = layout.mi_alloc_bsize;
    (*mi_params).mi_alloc_stride = layout.mi_alloc_stride;
}

// SAFETY: caller guarantees `mi_params` points to a valid `CommonModeInfoParams`
// whose `mi_grid_base` buffer has room for `mi_stride * calc_mi_size(mi_rows)`
// pointers.
unsafe extern "C-unwind" fn dec_setup_mi(mi_params: *mut CommonModeInfoParams) {
    let count = core::dec_mi_grid_count((*mi_params).mi_stride, (*mi_params).mi_rows);
    if count > 0 && !(*mi_params).mi_grid_base.is_null() {
        ptr::write_bytes((*mi_params).mi_grid_base, 0, count);
    }
}

// SAFETY: caller guarantees `mi_params` points to a valid `CommonModeInfoParams`
// whose `mi_alloc`, `mi_grid_base`, and `tx_type_map` pointers are null or
// owned `aom_memalign`/`aom_malloc`/`aom_calloc` allocations.
unsafe extern "C-unwind" fn dec_free_mi(mi_params: *mut CommonModeInfoParams) {
    aom_free((*mi_params).mi_alloc.cast::<c_void>());
    (*mi_params).mi_alloc = ptr::null_mut();
    (*mi_params).mi_alloc_size = 0;
    aom_free((*mi_params).mi_grid_base.cast::<c_void>());
    (*mi_params).mi_grid_base = ptr::null_mut();
    (*mi_params).mi_grid_size = 0;
    aom_free((*mi_params).tx_type_map.cast::<c_void>());
    (*mi_params).tx_type_map = ptr::null_mut();
}

// SAFETY: caller guarantees `pool` is null or points to a live `BufferPool`
// that outlives the returned `AV1Decoder`.
pub unsafe extern "C-unwind" fn av1_decoder_create(pool: *mut BufferPool) -> *mut AV1Decoder {
    let pbi = aom_memalign(32, size_of::<AV1Decoder>()).cast::<AV1Decoder>();
    if pbi.is_null() {
        return ptr::null_mut();
    }
    ptr::write_bytes(pbi.cast::<u8>(), 0, size_of::<AV1Decoder>());
    let cm: *mut AV1_COMMON = &raw mut (*pbi).common;
    (*cm).seq_params = &raw mut (*pbi).seq_params;
    (*cm).error = &raw mut (*pbi).error;
    match crate::jump::scope((&raw mut (*pbi).error.jmp).cast(), || {
        (*pbi).error.setjmp = 1;
        c_assert!(
            (*(*cm).error).setjmp != 0,
            c"((cm)->error)->setjmp",
            c"upstream/aom/av1/decoder/decoder.c",
            111,
            c"av1_decoder_create"
        );
        (*cm).fc = aom_memalign(32, size_of::<FRAME_CONTEXT>()).cast::<FRAME_CONTEXT>();
        if (*cm).fc.is_null() {
            if cfg!(debug_assertions) {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_MEM_ERROR,
                    c"Failed to allocate cm->fc at %s:%d".as_ptr(),
                    c"upstream/aom/av1/decoder/decoder.c".as_ptr(),
                    111,
                );
            } else {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_MEM_ERROR,
                    c"Failed to allocate cm->fc".as_ptr(),
                );
            }
        }
        c_assert!(
            (*(*cm).error).setjmp != 0,
            c"((cm)->error)->setjmp",
            c"upstream/aom/av1/decoder/decoder.c",
            114,
            c"av1_decoder_create"
        );
        (*cm).default_frame_context =
            aom_memalign(32, size_of::<FRAME_CONTEXT>()).cast::<FRAME_CONTEXT>();
        if (*cm).default_frame_context.is_null() {
            if cfg!(debug_assertions) {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_MEM_ERROR,
                    c"Failed to allocate cm->default_frame_context at %s:%d".as_ptr(),
                    c"upstream/aom/av1/decoder/decoder.c".as_ptr(),
                    114,
                );
            } else {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_MEM_ERROR,
                    c"Failed to allocate cm->default_frame_context".as_ptr(),
                );
            }
        }
        ptr::write_bytes((*cm).fc.cast::<u8>(), 0, size_of::<FRAME_CONTEXT>());
        ptr::write_bytes(
            (*cm).default_frame_context.cast::<u8>(),
            0,
            size_of::<FRAME_CONTEXT>(),
        );
        (*pbi).need_resync = 1;
        av1_rtcd();
        aom_dsp_rtcd();
        aom_scale_rtcd();
        av1_init_intra_predictors();
        av1_init_wedge_masks();
        (*cm).ref_frame_map = [ptr::null_mut(); REF_FRAMES as usize];
        (*cm).current_frame.frame_number = 0;
        (*pbi).decoding_first_frame = 1;
        (*pbi).common.buffer_pool = pool;
        (*(*cm).seq_params).bit_depth = AOM_BITS_8;
        (*cm).mi_params.free_mi = Some(dec_free_mi);
        (*cm).mi_params.setup_mi = Some(dec_setup_mi);
        (*cm).mi_params.set_mb_mi = Some(dec_set_mb_mi);
        av1_loop_filter_init(cm);
        av1_qm_init(&raw mut (*cm).quant_params, av1_num_planes(cm));
        av1_loop_restoration_precal();
        (*pbi).error.setjmp = 0;
        ((*aom_get_worker_interface()).init).expect("non-null function pointer")(
            &raw mut (*pbi).lf_worker,
        );
        (*pbi).lf_worker.thread_name = c"aom lf worker".as_ptr();
        pbi
    }) {
        Some(value) => value,
        None => {
            (*pbi).error.setjmp = 0;
            av1_decoder_remove(pbi);
            ptr::null_mut()
        }
    }
}

// SAFETY: caller guarantees `tile_mt_info` is null or points to a valid
// `AV1DecTileMTData` whose `job_mutex` and `job_queue` are owned allocations
// with no workers still using them.
pub unsafe extern "C-unwind" fn av1_dealloc_dec_jobs(tile_mt_info: *mut AV1DecTileMTData) {
    if !tile_mt_info.is_null() {
        if !(*tile_mt_info).job_mutex.is_null() {
            crate::platform::sync_op(crate::platform::SyncOp::MutexDestroy(
                (*tile_mt_info).job_mutex,
            ));
            aom_free((*tile_mt_info).job_mutex.cast::<c_void>());
        }
        aom_free((*tile_mt_info).job_queue.cast::<c_void>());
        ptr::write_bytes(tile_mt_info.cast::<u8>(), 0, size_of::<AV1DecTileMTData>());
    }
}

// SAFETY: caller guarantees `pbi` points to a valid `AV1Decoder` whose
// `cb_buffer_base` is null or an owned `aom_memalign`/`aom_malloc` allocation.
pub unsafe extern "C-unwind" fn av1_dec_free_cb_buf(pbi: *mut AV1Decoder) {
    aom_free((*pbi).cb_buffer_base.cast::<c_void>());
    (*pbi).cb_buffer_base = ptr::null_mut();
    (*pbi).cb_buffer_alloc_size = 0;
}

// SAFETY: caller guarantees `pbi` is null or an exclusively owned `AV1Decoder`
// allocated by `av1_decoder_create`, with all external references finished.
pub unsafe extern "C-unwind" fn av1_decoder_remove(pbi: *mut AV1Decoder) {
    if pbi.is_null() {
        return;
    }
    let winterface = aom_get_worker_interface();
    aom_free_frame_buffer(&raw mut (*pbi).tile_list_outbuf);
    ((*winterface).end).expect("non-null function pointer")(&raw mut (*pbi).lf_worker);
    aom_free((*pbi).lf_worker.data1);
    let num_workers = (*pbi).num_workers;
    if !(*pbi).thread_data.is_null() {
        for worker_idx in 1..num_workers {
            let thread_data = (*pbi).thread_data.add(worker_idx as usize);
            if !(*thread_data).td.is_null() {
                av1_free_mc_tmp_buf((*thread_data).td);
                aom_free((*thread_data).td.cast::<c_void>());
            }
        }
        aom_free((*pbi).thread_data.cast::<c_void>());
    }
    aom_free((*pbi).dcb.xd.seg_mask.cast::<c_void>());
    if !(*pbi).tile_workers.is_null() {
        for i in 0..num_workers {
            let worker = (*pbi).tile_workers.add(i as usize);
            ((*winterface).end).expect("non-null function pointer")(worker);
        }
    }
    if !(*pbi).row_mt_mutex_.is_null() {
        crate::platform::sync_op(crate::platform::SyncOp::MutexDestroy((*pbi).row_mt_mutex_));
        aom_free((*pbi).row_mt_mutex_.cast::<c_void>());
    }
    if !(*pbi).row_mt_cond_.is_null() {
        crate::platform::sync_op(crate::platform::SyncOp::CondDestroy((*pbi).row_mt_cond_));
        aom_free((*pbi).row_mt_cond_.cast::<c_void>());
    }
    if !(*pbi).tile_data.is_null() {
        for i in 0..(*pbi).allocated_tiles {
            let tile_data = (*pbi).tile_data.add(i as usize);
            av1_dec_row_mt_dealloc(&raw mut (*tile_data).dec_row_mt_sync);
        }
    }
    aom_free((*pbi).tile_data.cast::<c_void>());
    aom_free((*pbi).tile_workers.cast::<c_void>());
    if num_workers > 0 {
        av1_loop_filter_dealloc(&raw mut (*pbi).lf_row_sync);
        av1_loop_restoration_dealloc(&raw mut (*pbi).lr_row_sync);
        av1_dealloc_dec_jobs(&raw mut (*pbi).tile_mt_info);
    }
    av1_dec_free_cb_buf(pbi);
    av1_free_mc_tmp_buf(&raw mut (*pbi).td);
    aom_img_metadata_array_free((*pbi).metadata);
    av1_remove_common(&raw mut (*pbi).common);
    aom_free(pbi.cast::<c_void>());
}

// SAFETY: caller guarantees `pbi`, `xd`, and `r` are valid, `(*xd).mi` points
// to a valid `MB_MODE_INFO` pointer, and `visit` is non-null whenever a plane
// has a non-zero palette size.
pub unsafe extern "C-unwind" fn av1_visit_palette(
    pbi: *mut AV1Decoder,
    xd: *mut MACROBLOCKD,
    r: *mut aom_reader,
    visit: palette_visitor_fn_t,
) {
    let mbmi = *(*xd).mi;
    let is_inter = is_inter_block(mbmi) != 0;
    let num_planes = av1_num_planes(&raw mut (*pbi).common);
    let palette_sizes = (*mbmi).palette_mode_info.palette_size;
    let (planes, count) =
        core::palette_planes_to_visit(is_inter, num_planes, (*xd).is_chroma_ref, palette_sizes);
    for &plane in &planes[..count] {
        visit.expect("non-null function pointer")(xd, plane, r);
    }
}

// SAFETY: caller guarantees `pbi` is a valid `AV1Decoder` and `sd` points to a
// valid destination `YV12_BUFFER_CONFIG` whose planes match `idx`'s reference
// buffer when dimensions match.
pub unsafe extern "C-unwind" fn av1_copy_reference_dec(
    pbi: *mut AV1Decoder,
    idx: i32,
    sd: *mut YV12_BUFFER_CONFIG,
) -> aom_codec_err_t {
    let cm: *mut AV1_COMMON = &raw mut (*pbi).common;
    let num_planes = av1_num_planes(cm);
    let cfg: *const YV12_BUFFER_CONFIG = get_ref_frame(cm, idx);
    if cfg.is_null() {
        aom_set_error(
            &raw mut (*pbi).error,
            AOM_CODEC_ERROR,
            c"No reference frame".as_ptr(),
        );
        return (*pbi).error.error_code;
    }
    let cfg_dims = core::PlaneDims {
        y_width: (*cfg).c2rust_unnamed.c2rust_unnamed.y_width,
        y_height: (*cfg).c2rust_unnamed_0.c2rust_unnamed.y_height,
        uv_width: (*cfg).c2rust_unnamed.c2rust_unnamed.uv_width,
        uv_height: (*cfg).c2rust_unnamed_0.c2rust_unnamed.uv_height,
    };
    let sd_dims = core::PlaneDims {
        y_width: (*sd).c2rust_unnamed.c2rust_unnamed.y_width,
        y_height: (*sd).c2rust_unnamed_0.c2rust_unnamed.y_height,
        uv_width: (*sd).c2rust_unnamed.c2rust_unnamed.uv_width,
        uv_height: (*sd).c2rust_unnamed_0.c2rust_unnamed.uv_height,
    };
    if !core::equal_plane_dimensions(cfg_dims, sd_dims) {
        aom_set_error(
            &raw mut (*pbi).error,
            AOM_CODEC_ERROR,
            c"Incorrect buffer dimensions".as_ptr(),
        );
        return (*pbi).error.error_code;
    }
    aom_yv12_copy_frame_c(cfg, sd, num_planes);
    AOM_CODEC_OK
}

// SAFETY: caller guarantees `cm` is a valid `AV1_COMMON` with `(*(*cm).error).setjmp != 0`,
// and `sd` points to a valid `YV12_BUFFER_CONFIG` (which must outlive the reference
// when `use_external_ref != 0`).
pub unsafe extern "C-unwind" fn av1_set_reference_dec(
    cm: *mut AV1_COMMON,
    idx: i32,
    use_external_ref: i32,
    sd: *mut YV12_BUFFER_CONFIG,
) -> aom_codec_err_t {
    let num_planes = av1_num_planes(cm);
    c_assert!(
        (*(*cm).error).setjmp != 0,
        c"cm->error->setjmp",
        c"upstream/aom/av1/decoder/decoder.c",
        299,
        c"av1_set_reference_dec"
    );
    let ref_buf: *mut YV12_BUFFER_CONFIG = get_ref_frame(cm, idx);
    if ref_buf.is_null() {
        aom_internal_error((*cm).error, AOM_CODEC_ERROR, c"No reference frame".as_ptr());
    }
    if use_external_ref == 0 {
        let ref_dims = core::PlaneDims {
            y_width: (*ref_buf).c2rust_unnamed.c2rust_unnamed.y_width,
            y_height: (*ref_buf).c2rust_unnamed_0.c2rust_unnamed.y_height,
            uv_width: (*ref_buf).c2rust_unnamed.c2rust_unnamed.uv_width,
            uv_height: (*ref_buf).c2rust_unnamed_0.c2rust_unnamed.uv_height,
        };
        let sd_dims = core::PlaneDims {
            y_width: (*sd).c2rust_unnamed.c2rust_unnamed.y_width,
            y_height: (*sd).c2rust_unnamed_0.c2rust_unnamed.y_height,
            uv_width: (*sd).c2rust_unnamed.c2rust_unnamed.uv_width,
            uv_height: (*sd).c2rust_unnamed_0.c2rust_unnamed.uv_height,
        };
        if !core::equal_plane_dimensions(ref_dims, sd_dims) {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_ERROR,
                c"Incorrect buffer dimensions".as_ptr(),
            );
        }
        aom_yv12_copy_frame_c(sd, ref_buf, num_planes);
    } else {
        if equal_dimensions_and_border(ref_buf, sd) == 0 {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_ERROR,
                c"Incorrect buffer dimensions".as_ptr(),
            );
        }
        (*ref_buf).store_buf_adr[0] = (*ref_buf).c2rust_unnamed_4.c2rust_unnamed.y_buffer;
        (*ref_buf).store_buf_adr[1] = (*ref_buf).c2rust_unnamed_4.c2rust_unnamed.u_buffer;
        (*ref_buf).store_buf_adr[2] = (*ref_buf).c2rust_unnamed_4.c2rust_unnamed.v_buffer;
        (*ref_buf).c2rust_unnamed_4.c2rust_unnamed.y_buffer =
            (*sd).c2rust_unnamed_4.c2rust_unnamed.y_buffer;
        (*ref_buf).c2rust_unnamed_4.c2rust_unnamed.u_buffer =
            (*sd).c2rust_unnamed_4.c2rust_unnamed.u_buffer;
        (*ref_buf).c2rust_unnamed_4.c2rust_unnamed.v_buffer =
            (*sd).c2rust_unnamed_4.c2rust_unnamed.v_buffer;
        (*ref_buf).use_external_reference_buffers = 1;
    }
    AOM_CODEC_OK
}

// SAFETY: caller guarantees `cm`, `new_frame`, and `sd` point to valid
// `AV1_COMMON` and `YV12_BUFFER_CONFIG` instances.
pub unsafe extern "C-unwind" fn av1_copy_new_frame_dec(
    cm: *mut AV1_COMMON,
    new_frame: *mut YV12_BUFFER_CONFIG,
    sd: *mut YV12_BUFFER_CONFIG,
) -> aom_codec_err_t {
    let num_planes = av1_num_planes(cm);
    if equal_dimensions_and_border(new_frame, sd) == 0 {
        aom_set_error(
            (*cm).error,
            AOM_CODEC_ERROR,
            c"Incorrect buffer dimensions".as_ptr(),
        );
        return (*(*cm).error).error_code;
    }
    aom_yv12_copy_frame_c(new_frame, sd, num_planes);
    AOM_CODEC_OK
}

// SAFETY: caller guarantees `pbi` is a valid `AV1Decoder` whose `common.cur_frame`
// is an active reference-counted frame buffer in `common.buffer_pool`.
unsafe fn update_frame_buffers(pbi: *mut AV1Decoder, frame_decoded: i32) {
    let cm: *mut AV1_COMMON = &raw mut (*pbi).common;
    let pool: *mut BufferPool = (*cm).buffer_pool;
    if frame_decoded != 0 {
        lock_buffer_pool(pool);
        if (*pbi).camera_frame_header_ready == 0 {
            let (slots, count) = core::refresh_frame_slots((*cm).current_frame.refresh_frame_flags);
            for &ref_index in &slots[..count] {
                decrease_ref_count((*cm).ref_frame_map[ref_index], pool);
                (*cm).ref_frame_map[ref_index] = (*cm).cur_frame;
                (*(*cm).cur_frame).ref_count += 1;
            }
        }
        if (*cm).show_existing_frame != 0 || (*cm).show_frame != 0 {
            match core::plan_output_frame_slot(
                (*pbi).output_all_layers != 0,
                (*pbi).num_output_frames,
            ) {
                core::OutputFrameSlot::Overflow => {
                    (*(*cm).cur_frame).buf.corrupted = 1;
                    decrease_ref_count((*cm).cur_frame, pool);
                    (*pbi).error.error_code = AOM_CODEC_UNSUP_BITSTREAM;
                }
                core::OutputFrameSlot::Append(slot) => {
                    (*pbi).output_frames[slot] = (*cm).cur_frame;
                    (*pbi).num_output_frames = slot + 1;
                }
                core::OutputFrameSlot::ReplaceFirst => {
                    decrease_ref_count((*pbi).output_frames[0], pool);
                    (*pbi).output_frames[0] = (*cm).cur_frame;
                    (*pbi).num_output_frames = 1;
                }
                core::OutputFrameSlot::SetFirst => {
                    (*pbi).output_frames[0] = (*cm).cur_frame;
                    (*pbi).num_output_frames = 1;
                }
            }
        } else {
            decrease_ref_count((*cm).cur_frame, pool);
        }
        unlock_buffer_pool(pool);
    } else {
        lock_buffer_pool(pool);
        decrease_ref_count((*cm).cur_frame, pool);
        unlock_buffer_pool(pool);
    }
    (*cm).cur_frame = ptr::null_mut();
    if (*pbi).camera_frame_header_ready == 0 {
        let remapped = (&raw mut (*cm).remapped_ref_idx).cast::<i32>();
        for i in 0..INTER_REFS_PER_FRAME as usize {
            remapped.add(i).write(INVALID_IDX);
        }
    }
}

// SAFETY: caller guarantees `pbi` is an initialized `AV1Decoder`, `psource` is
// valid for read/write, and when `size > 0`, `*psource` points to at least
// `size` readable bytes.
pub unsafe extern "C-unwind" fn av1_receive_compressed_data(
    pbi: *mut AV1Decoder,
    size: usize,
    psource: *mut *const u8,
) -> i32 {
    let cm: *mut AV1_COMMON = &raw mut (*pbi).common;
    let source: *const u8 = *psource;
    (*pbi).error.error_code = AOM_CODEC_OK;
    (*pbi).error.has_detail = 0;
    if size == 0 {
        let ref_buf: *mut RefCntBuffer = get_ref_frame_buf(cm, LAST_FRAME as MV_REFERENCE_FRAME);
        if !ref_buf.is_null() {
            (*ref_buf).buf.corrupted = 1;
        }
    }
    if assign_cur_frame_new_fb(cm).is_null() {
        (*pbi).error.error_code = AOM_CODEC_MEM_ERROR;
        return 1;
    }
    let release_cur = || {
        let pool: *mut BufferPool = (*cm).buffer_pool;
        if !(*cm).cur_frame.is_null() {
            (*(*cm).cur_frame).buf.corrupted = 1;
            lock_buffer_pool(pool);
            decrease_ref_count((*cm).cur_frame, pool);
            unlock_buffer_pool(pool);
            (*cm).cur_frame = ptr::null_mut();
        }
    };
    match crate::jump::scope((&raw mut (*pbi).error.jmp).cast(), || {
        (*pbi).error.setjmp = 1;
        let frame_decoded: i32 = aom_decode_frame_from_obus(pbi, source, source.add(size), psource);
        if frame_decoded < 0 {
            c_assert!(
                (*pbi).error.error_code != AOM_CODEC_OK,
                c"pbi->error.error_code != AOM_CODEC_OK",
                c"upstream/aom/av1/decoder/decoder.c",
                483,
                c"av1_receive_compressed_data"
            );
            release_cur();
            (*pbi).error.setjmp = 0;
            return 1;
        }
        update_frame_buffers(pbi, frame_decoded);
        if frame_decoded != 0 {
            (*pbi).decoding_first_frame = 0;
        }
        if (*pbi).error.error_code != AOM_CODEC_OK {
            (*pbi).error.setjmp = 0;
            return 1;
        }
        if (*cm).show_existing_frame == 0 && (*cm).seg.enabled != 0 {
            let prev = (*cm).prev_frame;
            let (prev_rows, prev_cols) = if !prev.is_null() {
                ((*prev).mi_rows, (*prev).mi_cols)
            } else {
                (0, 0)
            };
            if core::should_reuse_prev_seg_map(
                (*cm).show_existing_frame,
                (*cm).seg.enabled,
                !prev.is_null(),
                (*cm).mi_params.mi_rows,
                (*cm).mi_params.mi_cols,
                prev_rows,
                prev_cols,
            ) {
                (*cm).last_frame_seg_map = (*prev).seg_map;
            } else {
                (*cm).last_frame_seg_map = ptr::null_mut();
            }
        }
        (*pbi).error.setjmp = 0;
        0
    }) {
        Some(value) => value,
        None => {
            let winterface = aom_get_worker_interface();
            (*pbi).error.setjmp = 0;
            ((*winterface).sync).expect("non-null function pointer")(&raw mut (*pbi).lf_worker);
            if !(*pbi).tile_workers.is_null() {
                for i in 0..(*pbi).num_workers {
                    ((*winterface).sync).expect("non-null function pointer")(
                        (*pbi).tile_workers.add(i as usize),
                    );
                }
            }
            release_cur();
            -1
        }
    }
}

// SAFETY: caller guarantees `pbi` is an initialized `AV1Decoder` whose
// `output_frames[..num_output_frames]` are valid `RefCntBuffer` pointers, and
// `sd` and `grain_params` are valid for writes.
pub unsafe extern "C-unwind" fn av1_get_raw_frame(
    pbi: *mut AV1Decoder,
    index: usize,
    sd: *mut *mut YV12_BUFFER_CONFIG,
    grain_params: *mut *mut aom_film_grain_t,
) -> i32 {
    let Some(slot) = core::valid_output_frame_index(index, (*pbi).num_output_frames) else {
        return -1;
    };
    let frame = (*pbi).output_frames[slot];
    *sd = &raw mut (*frame).buf;
    *grain_params = &raw mut (*frame).film_grain_params;
    0
}

// SAFETY: caller guarantees `pbi` is an initialized `AV1Decoder` whose
// `output_frames[..num_output_frames]` are valid `RefCntBuffer` pointers, and
// `frame` is valid for writes.
pub unsafe extern "C-unwind" fn av1_get_frame_to_show(
    pbi: *mut AV1Decoder,
    frame: *mut YV12_BUFFER_CONFIG,
) -> i32 {
    let Some(slot) = core::last_output_frame_index((*pbi).num_output_frames) else {
        return -1;
    };
    *frame = (*(*pbi).output_frames[slot]).buf;
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dec_mb_mi_and_output_frame_slot_logic() {
        let layout = core::compute_dec_mb_mi(17, 9);
        assert_eq!(layout.mi_cols, 6);
        assert_eq!(layout.mi_rows, 4);
        assert_eq!(layout.mb_cols, 2);
        assert_eq!(layout.mb_rows, 1);
        assert_eq!(layout.mbs, 2);
        assert_eq!(layout.mi_alloc_bsize, BLOCK_4X4);
        assert_eq!(layout.mi_alloc_stride, layout.mi_stride);
        assert!(core::dec_mi_grid_count(layout.mi_stride, layout.mi_rows) > 0);

        assert_eq!(
            core::plan_output_frame_slot(false, 0),
            core::OutputFrameSlot::SetFirst
        );
        assert_eq!(
            core::plan_output_frame_slot(false, 1),
            core::OutputFrameSlot::ReplaceFirst
        );
        assert_eq!(
            core::plan_output_frame_slot(true, 0),
            core::OutputFrameSlot::Append(0)
        );
        assert_eq!(
            core::plan_output_frame_slot(true, MAX_NUM_SPATIAL_LAYERS as usize),
            core::OutputFrameSlot::Overflow
        );
        assert_eq!(core::valid_output_frame_index(0, 0), None);
        assert_eq!(core::valid_output_frame_index(1, 2), Some(1));
        assert_eq!(core::last_output_frame_index(0), None);
        assert_eq!(core::last_output_frame_index(3), Some(2));
    }

    #[test]
    fn refresh_slots_palette_and_seg_map_helpers() {
        let (slots, count) = core::refresh_frame_slots(0b1010_0101);
        assert_eq!(&slots[..count], &[0, 2, 5, 7]);
        let (_, empty_count) = core::refresh_frame_slots(0);
        assert_eq!(empty_count, 0);

        let (planes, pcount) = core::palette_planes_to_visit(false, 3, true, [4, 2]);
        assert_eq!(&planes[..pcount], &[0, 1]);
        let (planes_mono, pcount_mono) = core::palette_planes_to_visit(false, 1, false, [4, 0]);
        assert_eq!(&planes_mono[..pcount_mono], &[0]);
        let (_, pcount_inter) = core::palette_planes_to_visit(true, 3, true, [4, 2]);
        assert_eq!(pcount_inter, 0);

        assert!(core::should_reuse_prev_seg_map(0, 1, true, 16, 16, 16, 16));
        assert!(!core::should_reuse_prev_seg_map(1, 1, true, 16, 16, 16, 16));
        assert!(!core::should_reuse_prev_seg_map(0, 1, true, 16, 16, 16, 32));
        assert!(!core::should_reuse_prev_seg_map(
            0, 1, false, 16, 16, 16, 16
        ));

        let a = core::PlaneDims {
            y_width: 64,
            y_height: 48,
            uv_width: 32,
            uv_height: 24,
        };
        let b = core::PlaneDims { y_width: 32, ..a };
        assert!(core::equal_plane_dimensions(a, a));
        assert!(!core::equal_plane_dimensions(a, b));
    }

    #[test]
    fn ref_count_decrement_and_clear_under_miri() {
        unsafe extern "C-unwind" fn release_cb(
            priv_0: *mut c_void,
            fb: *mut aom_codec_frame_buffer_t,
        ) -> i32 {
            assert!(!(*fb).data.is_null());
            let released = priv_0.cast::<usize>();
            *released += 1;
            0
        }

        // SAFETY: `RefCntBuffer` and `BufferPool` are plain C structs valid zeroed.
        let mut buf: RefCntBuffer = unsafe { ::core::mem::zeroed() };
        let mut pool: BufferPool = unsafe { ::core::mem::zeroed() };
        let mut released: usize = 0;
        let mut byte = 0u8;
        buf.ref_count = 2;
        buf.raw_frame_buffer.data = &raw mut byte;
        buf.raw_frame_buffer.size = 1;
        pool.release_fb_cb = Some(release_cb);
        pool.cb_priv = (&raw mut released).cast::<c_void>();

        // SAFETY: `buf` and `pool` are valid local structs.
        unsafe {
            decrease_ref_count(&raw mut buf, &raw mut pool);
            assert_eq!(buf.ref_count, 1);
            assert!(!buf.raw_frame_buffer.data.is_null());
            decrease_ref_count(&raw mut buf, &raw mut pool);
            assert_eq!(buf.ref_count, 0);
            assert!(buf.raw_frame_buffer.data.is_null());
            assert_eq!(buf.raw_frame_buffer.size, 0);
            assert_eq!(released, 1);
            decrease_ref_count(ptr::null_mut(), &raw mut pool);
        }
    }
}
