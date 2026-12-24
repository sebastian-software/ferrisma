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

use crate::aom::aom_codec::{aom_internal_error, aom_set_error};
use crate::aom::aom_image::aom_img_metadata_array_free;
use crate::aom_dsp::aom_dsp_rtcd::aom_dsp_rtcd;
use crate::aom_dsp::flow_estimation::corner_detect::av1_invalidate_corner_list;
use crate::aom_dsp::pyramid::aom_invalidate_pyramid;
use crate::aom_mem::aom_mem::{aom_free, aom_memalign};
use crate::aom_scale::aom_scale_rtcd::aom_scale_rtcd;
use crate::aom_scale::generic::yv12config::aom_free_frame_buffer;
use crate::aom_scale::generic::yv12extend::aom_yv12_copy_frame_c;
use crate::aom_util::aom_thread::aom_get_worker_interface;
use crate::av1::common::alloccommon::av1_remove_common;
use crate::av1::common::av1_loopfilter::av1_loop_filter_init;
use crate::av1::common::av1_rtcd::av1_rtcd;
use crate::av1::common::quant_common::av1_qm_init;
use crate::av1::common::reconinter::av1_init_wedge_masks;
use crate::av1::common::reconintra::av1_init_intra_predictors;
use crate::av1::common::restoration::av1_loop_restoration_precal;
use crate::av1::common::thread_common::{av1_loop_filter_dealloc, av1_loop_restoration_dealloc};
use crate::av1::decoder::decodeframe::{av1_dec_row_mt_dealloc, av1_free_mc_tmp_buf};
use crate::av1::decoder::obu::aom_decode_frame_from_obus;
use crate::av1::decoder::types::*;
use crate::types::*;
use libc::memset;

static mi_size_wide: [u8; 22] = [
    1, 1, 2, 2, 2, 4, 4, 4, 8, 8, 8, 16, 16, 16, 32, 32, 1, 4, 2, 8, 4, 16,
];
static mi_size_high: [u8; 22] = [
    1, 2, 1, 2, 4, 2, 4, 8, 4, 8, 16, 8, 16, 32, 16, 32, 4, 1, 8, 2, 16, 4,
];
#[inline]
unsafe extern "C-unwind" fn is_intrabc_block(mbmi: *const MB_MODE_INFO) -> i32 {
    return (*mbmi).use_intrabc() as i32;
}
#[inline]
unsafe extern "C-unwind" fn is_inter_block(mbmi: *const MB_MODE_INFO) -> i32 {
    return (is_intrabc_block(mbmi) != 0 || (*mbmi).ref_frame[0] as i32 > INTRA_FRAME as i32)
        as i32;
}
unsafe extern "C-unwind" fn lock_buffer_pool(pool: *mut BufferPool) {
    crate::platform::sync_op(crate::platform::SyncOp::MutexLock(
        &raw mut (*pool).pool_mutex,
    ));
}
unsafe extern "C-unwind" fn unlock_buffer_pool(pool: *mut BufferPool) {
    crate::platform::sync_op(crate::platform::SyncOp::MutexUnlock(
        &raw mut (*pool).pool_mutex,
    ));
}
#[inline]
unsafe extern "C-unwind" fn get_ref_frame(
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
unsafe extern "C-unwind" fn get_free_fb(cm: *mut AV1_COMMON) -> i32 {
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
unsafe extern "C-unwind" fn assign_cur_frame_new_fb(cm: *mut AV1_COMMON) -> *mut RefCntBuffer {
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
unsafe extern "C-unwind" fn get_ref_frame_map_idx(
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
unsafe extern "C-unwind" fn get_ref_frame_buf(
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
unsafe extern "C-unwind" fn av1_num_planes(cm: *const AV1_COMMON) -> i32 {
    return if (*(*cm).seq_params).monochrome as i32 != 0 {
        1
    } else {
        MAX_MB_PLANE
    };
}
#[inline]
extern "C-unwind" fn calc_mi_size(len: i32) -> i32 {
    return len + ((1 << 7 - 2) - 1) & !((1 << 7 - 2) - 1);
}
#[inline]
unsafe extern "C-unwind" fn decrease_ref_count(buf: *mut RefCntBuffer, pool: *mut BufferPool) {
    if !buf.is_null() {
        (*buf).ref_count -= 1;
        if cfg!(debug_assertions) as i32 != 0 && !((*buf).ref_count >= 0) {
            crate::platform::ferrisma_assert_fail(
                b"buf->ref_count >= 0\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/decoder/decoder.h\0" as *const u8 as *const core::ffi::c_char,
                473 as u32,
                (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(
                    *b"decrease_ref_count\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        if (*buf).ref_count == 0 && !((*buf).raw_frame_buffer.data).is_null() {
            ((*pool).release_fb_cb).expect("non-null function pointer")(
                (*pool).cb_priv,
                &raw mut (*buf).raw_frame_buffer,
            );
            (*buf).raw_frame_buffer.data = 0 as *mut u8;
            (*buf).raw_frame_buffer.size = 0 as usize;
            (*buf).raw_frame_buffer.priv_0 = core::ptr::null_mut::<core::ffi::c_void>();
        }
    }
}
unsafe extern "C-unwind" fn initialize_dec() {
    av1_rtcd();
    aom_dsp_rtcd();
    aom_scale_rtcd();
    av1_init_intra_predictors();
    av1_init_wedge_masks();
}
unsafe extern "C-unwind" fn dec_set_mb_mi(
    mi_params: *mut CommonModeInfoParams,
    width: i32,
    height: i32,
    min_partition_size: BLOCK_SIZE,
) {
    let aligned_width: i32 = width + ((1 << 3) - 1) & !((1 << 3) - 1);
    let aligned_height: i32 = height + ((1 << 3) - 1) & !((1 << 3) - 1);
    (*mi_params).mi_cols = aligned_width >> MI_SIZE_LOG2;
    (*mi_params).mi_rows = aligned_height >> MI_SIZE_LOG2;
    (*mi_params).mi_stride = calc_mi_size((*mi_params).mi_cols);
    (*mi_params).mb_cols = (*mi_params).mi_cols + (1 << 2 >> 1) >> 2;
    (*mi_params).mb_rows = (*mi_params).mi_rows + (1 << 2 >> 1) >> 2;
    (*mi_params).MBs = (*mi_params).mb_rows * (*mi_params).mb_cols;
    (*mi_params).mi_alloc_bsize = BLOCK_4X4;
    (*mi_params).mi_alloc_stride = (*mi_params).mi_stride;
    if cfg!(debug_assertions) as i32 != 0
        && !(mi_size_wide[(*mi_params).mi_alloc_bsize as usize] as i32
            == mi_size_high[(*mi_params).mi_alloc_bsize as usize] as i32)
    {
        crate::platform::ferrisma_assert_fail(
            b"mi_size_wide[mi_params->mi_alloc_bsize] == mi_size_high[mi_params->mi_alloc_bsize]\0"
                as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/decoder/decoder.c\0" as *const u8 as *const core::ffi::c_char,
            69 as u32,
            (::core::mem::transmute::<[u8; 14], [core::ffi::c_char; 14]>(*b"dec_set_mb_mi\0"))
                .as_ptr(),
        );
    } else {
    };
}
unsafe extern "C-unwind" fn dec_setup_mi(mi_params: *mut CommonModeInfoParams) {
    let mi_grid_size: i32 = (*mi_params).mi_stride * calc_mi_size((*mi_params).mi_rows) as i32;
    memset(
        (*mi_params).mi_grid_base as *mut core::ffi::c_void,
        0,
        (mi_grid_size as usize).wrapping_mul(::core::mem::size_of::<*mut MB_MODE_INFO>() as usize),
    );
}
unsafe extern "C-unwind" fn dec_free_mi(mi_params: *mut CommonModeInfoParams) {
    aom_free((*mi_params).mi_alloc as *mut core::ffi::c_void);
    (*mi_params).mi_alloc = 0 as *mut MB_MODE_INFO;
    (*mi_params).mi_alloc_size = 0;
    aom_free((*mi_params).mi_grid_base as *mut core::ffi::c_void);
    (*mi_params).mi_grid_base = 0 as *mut *mut MB_MODE_INFO;
    (*mi_params).mi_grid_size = 0;
    aom_free((*mi_params).tx_type_map as *mut core::ffi::c_void);
    (*mi_params).tx_type_map = 0 as *mut TX_TYPE;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_decoder_create")]
pub unsafe extern "C-unwind" fn av1_decoder_create(pool: *mut BufferPool) -> *mut AV1Decoder {
    let pbi: *mut AV1Decoder =
        aom_memalign(32 as usize, ::core::mem::size_of::<AV1Decoder>() as usize) as *mut AV1Decoder;
    if pbi.is_null() {
        return 0 as *mut AV1Decoder;
    }
    memset(
        pbi as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<AV1Decoder>() as usize,
    );
    let cm: *mut AV1_COMMON = &raw mut (*pbi).common;
    (*cm).seq_params = &raw mut (*pbi).seq_params;
    (*cm).error = &raw mut (*pbi).error;
    loop {
        match crate::jump::scope((((*pbi).error.jmp).as_mut_ptr()).cast(), || {
            (*pbi).error.setjmp = 1;
            if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
                crate::platform::ferrisma_assert_fail(
                    b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/decoder/decoder.c\0" as *const u8
                        as *const core::ffi::c_char,
                    111 as u32,
                    (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(
                        *b"av1_decoder_create\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            (*cm).fc = aom_memalign(
                32 as usize,
                ::core::mem::size_of::<FRAME_CONTEXT>() as usize,
            ) as *mut FRAME_CONTEXT;
            if ((*cm).fc).is_null() {
                if cfg!(debug_assertions) {
                    aom_internal_error(
                        (*cm).error,
                        AOM_CODEC_MEM_ERROR,
                        b"Failed to allocate cm->fc at %s:%d\0" as *const u8
                            as *const core::ffi::c_char,
                        b"upstream/aom/av1/decoder/decoder.c\0" as *const u8
                            as *const core::ffi::c_char,
                        111,
                    );
                } else {
                    aom_internal_error(
                        (*cm).error,
                        AOM_CODEC_MEM_ERROR,
                        b"Failed to allocate cm->fc\0" as *const u8 as *const core::ffi::c_char,
                    );
                }
            }
            if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
                crate::platform::ferrisma_assert_fail(
                    b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/decoder/decoder.c\0" as *const u8
                        as *const core::ffi::c_char,
                    114 as u32,
                    (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(
                        *b"av1_decoder_create\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            (*cm).default_frame_context = aom_memalign(
                32 as usize,
                ::core::mem::size_of::<FRAME_CONTEXT>() as usize,
            ) as *mut FRAME_CONTEXT;
            if ((*cm).default_frame_context).is_null() {
                if cfg!(debug_assertions) {
                    aom_internal_error(
                        (*cm).error,
                        AOM_CODEC_MEM_ERROR,
                        b"Failed to allocate cm->default_frame_context at %s:%d\0" as *const u8
                            as *const core::ffi::c_char,
                        b"upstream/aom/av1/decoder/decoder.c\0" as *const u8
                            as *const core::ffi::c_char,
                        114,
                    );
                } else {
                    aom_internal_error(
                        (*cm).error,
                        AOM_CODEC_MEM_ERROR,
                        b"Failed to allocate cm->default_frame_context\0" as *const u8
                            as *const core::ffi::c_char,
                    );
                }
            }
            memset(
                (*cm).fc as *mut core::ffi::c_void,
                0,
                ::core::mem::size_of::<FRAME_CONTEXT>() as usize,
            );
            memset(
                (*cm).default_frame_context as *mut core::ffi::c_void,
                0,
                ::core::mem::size_of::<FRAME_CONTEXT>() as usize,
            );
            (*pbi).need_resync = 1;
            initialize_dec();
            let mut i: i32 = 0;
            while i < REF_FRAMES as i32 {
                (*cm).ref_frame_map[i as usize] = 0 as *mut RefCntBuffer;
                i += 1;
            }
            (*cm).current_frame.frame_number = 0 as u32;
            (*pbi).decoding_first_frame = 1;
            (*pbi).common.buffer_pool = pool;
            (*(*cm).seq_params).bit_depth = AOM_BITS_8;
            (*cm).mi_params.free_mi = Some(dec_free_mi);
            (*cm).mi_params.setup_mi = Some(dec_setup_mi);
            (*cm).mi_params.set_mb_mi = Some(dec_set_mb_mi);
            av1_loop_filter_init(cm as *mut AV1Common);
            av1_qm_init(&raw mut (*cm).quant_params, av1_num_planes(cm));
            av1_loop_restoration_precal();
            (*pbi).error.setjmp = 0;
            ((*aom_get_worker_interface()).init).expect("non-null function pointer")(
                &raw mut (*pbi).lf_worker,
            );
            (*pbi).lf_worker.thread_name =
                b"aom lf worker\0" as *const u8 as *const core::ffi::c_char;
            return pbi as *mut AV1Decoder;
        }) {
            Some(value) => return value,
            None => {
                (*pbi).error.setjmp = 0;
                av1_decoder_remove(pbi);
                return 0 as *mut AV1Decoder;
            }
        }
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_dealloc_dec_jobs")]
pub unsafe extern "C-unwind" fn av1_dealloc_dec_jobs(tile_mt_info: *mut AV1DecTileMTData) {
    if !tile_mt_info.is_null() {
        if !((*tile_mt_info).job_mutex).is_null() {
            crate::platform::sync_op(crate::platform::SyncOp::MutexDestroy(
                (*tile_mt_info).job_mutex,
            ));
            aom_free((*tile_mt_info).job_mutex as *mut core::ffi::c_void);
        }
        aom_free((*tile_mt_info).job_queue as *mut core::ffi::c_void);
        memset(
            tile_mt_info as *mut core::ffi::c_void,
            0,
            ::core::mem::size_of::<AV1DecTileMTData>() as usize,
        );
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_dec_free_cb_buf")]
pub unsafe extern "C-unwind" fn av1_dec_free_cb_buf(pbi: *mut AV1Decoder) {
    aom_free((*pbi).cb_buffer_base as *mut core::ffi::c_void);
    (*pbi).cb_buffer_base = 0 as *mut CB_BUFFER;
    (*pbi).cb_buffer_alloc_size = 0;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_decoder_remove")]
pub unsafe extern "C-unwind" fn av1_decoder_remove(pbi: *mut AV1Decoder) {
    let mut i: i32 = 0;
    if pbi.is_null() {
        return;
    }
    aom_free_frame_buffer(&raw mut (*pbi).tile_list_outbuf);
    ((*aom_get_worker_interface()).end).expect("non-null function pointer")(
        &raw mut (*pbi).lf_worker,
    );
    aom_free((*pbi).lf_worker.data1);
    if !((*pbi).thread_data).is_null() {
        let mut worker_idx: i32 = 1;
        while worker_idx < (*pbi).num_workers {
            let thread_data: *mut DecWorkerData = ((*pbi).thread_data).offset(worker_idx as isize);
            if !((*thread_data).td).is_null() {
                av1_free_mc_tmp_buf((*thread_data).td);
                aom_free((*thread_data).td as *mut core::ffi::c_void);
            }
            worker_idx += 1;
        }
        aom_free((*pbi).thread_data as *mut core::ffi::c_void);
    }
    aom_free((*pbi).dcb.xd.seg_mask as *mut core::ffi::c_void);
    i = 0;
    while i < (*pbi).num_workers {
        let worker: *mut AVxWorker =
            &raw mut *((*pbi).tile_workers).offset(i as isize) as *mut AVxWorker;
        ((*aom_get_worker_interface()).end).expect("non-null function pointer")(worker);
        i += 1;
    }
    if !((*pbi).row_mt_mutex_).is_null() {
        crate::platform::sync_op(crate::platform::SyncOp::MutexDestroy((*pbi).row_mt_mutex_));
        aom_free((*pbi).row_mt_mutex_ as *mut core::ffi::c_void);
    }
    if !((*pbi).row_mt_cond_).is_null() {
        crate::platform::sync_op(crate::platform::SyncOp::CondDestroy((*pbi).row_mt_cond_));
        aom_free((*pbi).row_mt_cond_ as *mut core::ffi::c_void);
    }
    i = 0;
    while i < (*pbi).allocated_tiles {
        let tile_data: *mut TileDataDec = ((*pbi).tile_data).offset(i as isize);
        av1_dec_row_mt_dealloc(&raw mut (*tile_data).dec_row_mt_sync);
        i += 1;
    }
    aom_free((*pbi).tile_data as *mut core::ffi::c_void);
    aom_free((*pbi).tile_workers as *mut core::ffi::c_void);
    if (*pbi).num_workers > 0 {
        av1_loop_filter_dealloc(&raw mut (*pbi).lf_row_sync);
        av1_loop_restoration_dealloc(&raw mut (*pbi).lr_row_sync);
        av1_dealloc_dec_jobs(&raw mut (*pbi).tile_mt_info);
    }
    av1_dec_free_cb_buf(pbi);
    av1_free_mc_tmp_buf(&raw mut (*pbi).td);
    aom_img_metadata_array_free((*pbi).metadata);
    av1_remove_common(&raw mut (*pbi).common);
    aom_free(pbi as *mut core::ffi::c_void);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_visit_palette")]
pub unsafe extern "C-unwind" fn av1_visit_palette(
    pbi: *mut AV1Decoder,
    xd: *mut MACROBLOCKD,
    r: *mut aom_reader,
    visit: palette_visitor_fn_t,
) {
    if is_inter_block(*((*xd).mi).offset(0)) == 0 {
        let mut plane: i32 = 0;
        while plane
            < (if 2 < av1_num_planes(&raw mut (*pbi).common) {
                2
            } else {
                av1_num_planes(&raw mut (*pbi).common)
            })
        {
            if plane == 0 || (*xd).is_chroma_ref as i32 != 0 {
                if (**((*xd).mi).offset(0)).palette_mode_info.palette_size[plane as usize] != 0 {
                    visit.expect("non-null function pointer")(xd, plane, r);
                }
            } else {
                if cfg!(debug_assertions) as i32 != 0
                    && !((**((*xd).mi).offset(0)).palette_mode_info.palette_size[plane as usize]
                        as i32
                        == 0)
                {
                    crate::platform::ferrisma_assert_fail(
                        b"xd->mi[0]->palette_mode_info.palette_size[plane] == 0\0" as *const u8
                            as *const core::ffi::c_char,
                        b"upstream/aom/av1/decoder/decoder.c\0" as *const u8
                            as *const core::ffi::c_char,
                        252 as u32,
                        (::core::mem::transmute::<[u8; 18], [core::ffi::c_char; 18]>(
                            *b"av1_visit_palette\0",
                        ))
                        .as_ptr(),
                    );
                } else {
                };
            }
            plane += 1;
        }
    }
}
unsafe extern "C-unwind" fn equal_dimensions(
    a: *const YV12_BUFFER_CONFIG,
    b: *const YV12_BUFFER_CONFIG,
) -> i32 {
    return ((*a).c2rust_unnamed_0.c2rust_unnamed.y_height
        == (*b).c2rust_unnamed_0.c2rust_unnamed.y_height
        && (*a).c2rust_unnamed.c2rust_unnamed.y_width == (*b).c2rust_unnamed.c2rust_unnamed.y_width
        && (*a).c2rust_unnamed_0.c2rust_unnamed.uv_height
            == (*b).c2rust_unnamed_0.c2rust_unnamed.uv_height
        && (*a).c2rust_unnamed.c2rust_unnamed.uv_width
            == (*b).c2rust_unnamed.c2rust_unnamed.uv_width) as i32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_copy_reference_dec"
)]
pub unsafe extern "C-unwind" fn av1_copy_reference_dec(
    pbi: *mut AV1Decoder,
    idx: i32,
    sd: *mut YV12_BUFFER_CONFIG,
) -> aom_codec_err_t {
    let cm: *mut AV1_COMMON = &raw mut (*pbi).common;
    let num_planes: i32 = av1_num_planes(cm) as i32;
    let cfg: *const YV12_BUFFER_CONFIG = get_ref_frame(cm, idx);
    if cfg.is_null() {
        aom_set_error(
            &raw mut (*pbi).error as *mut aom_internal_error_info,
            AOM_CODEC_ERROR,
            b"No reference frame\0" as *const u8 as *const core::ffi::c_char,
        );
        return (*pbi).error.error_code;
    }
    if equal_dimensions(cfg, sd) == 0 {
        aom_set_error(
            &raw mut (*pbi).error as *mut aom_internal_error_info,
            AOM_CODEC_ERROR,
            b"Incorrect buffer dimensions\0" as *const u8 as *const core::ffi::c_char,
        );
        return (*pbi).error.error_code;
    }
    aom_yv12_copy_frame_c(
        cfg as *const yv12_buffer_config,
        sd as *mut yv12_buffer_config,
        num_planes,
    );
    return AOM_CODEC_OK;
}
unsafe extern "C-unwind" fn equal_dimensions_and_border(
    a: *const YV12_BUFFER_CONFIG,
    b: *const YV12_BUFFER_CONFIG,
) -> i32 {
    return ((*a).c2rust_unnamed_0.c2rust_unnamed.y_height
        == (*b).c2rust_unnamed_0.c2rust_unnamed.y_height
        && (*a).c2rust_unnamed.c2rust_unnamed.y_width == (*b).c2rust_unnamed.c2rust_unnamed.y_width
        && (*a).c2rust_unnamed_0.c2rust_unnamed.uv_height
            == (*b).c2rust_unnamed_0.c2rust_unnamed.uv_height
        && (*a).c2rust_unnamed.c2rust_unnamed.uv_width
            == (*b).c2rust_unnamed.c2rust_unnamed.uv_width
        && (*a).c2rust_unnamed_3.c2rust_unnamed.y_stride
            == (*b).c2rust_unnamed_3.c2rust_unnamed.y_stride
        && (*a).c2rust_unnamed_3.c2rust_unnamed.uv_stride
            == (*b).c2rust_unnamed_3.c2rust_unnamed.uv_stride
        && (*a).border == (*b).border
        && (*a).flags & YV12_FLAG_HIGHBITDEPTH == (*b).flags & YV12_FLAG_HIGHBITDEPTH)
        as i32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_set_reference_dec")]
pub unsafe extern "C-unwind" fn av1_set_reference_dec(
    cm: *mut AV1_COMMON,
    idx: i32,
    use_external_ref: i32,
    sd: *mut YV12_BUFFER_CONFIG,
) -> aom_codec_err_t {
    let num_planes: i32 = av1_num_planes(cm) as i32;
    if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
        crate::platform::ferrisma_assert_fail(
            b"cm->error->setjmp\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/decoder/decoder.c\0" as *const u8 as *const core::ffi::c_char,
            299 as u32,
            (::core::mem::transmute::<[u8; 22], [core::ffi::c_char; 22]>(
                *b"av1_set_reference_dec\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let ref_buf: *mut YV12_BUFFER_CONFIG = get_ref_frame(cm, idx);
    if ref_buf.is_null() {
        aom_internal_error(
            (*cm).error,
            AOM_CODEC_ERROR,
            b"No reference frame\0" as *const u8 as *const core::ffi::c_char,
        );
    }
    if use_external_ref == 0 {
        if equal_dimensions(ref_buf, sd) == 0 {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_ERROR,
                b"Incorrect buffer dimensions\0" as *const u8 as *const core::ffi::c_char,
            );
        }
        aom_yv12_copy_frame_c(sd, ref_buf as *mut yv12_buffer_config, num_planes);
    } else {
        if equal_dimensions_and_border(ref_buf, sd) == 0 {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_ERROR,
                b"Incorrect buffer dimensions\0" as *const u8 as *const core::ffi::c_char,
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
    return AOM_CODEC_OK;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_copy_new_frame_dec"
)]
pub unsafe extern "C-unwind" fn av1_copy_new_frame_dec(
    cm: *mut AV1_COMMON,
    new_frame: *mut YV12_BUFFER_CONFIG,
    sd: *mut YV12_BUFFER_CONFIG,
) -> aom_codec_err_t {
    let num_planes: i32 = av1_num_planes(cm) as i32;
    if equal_dimensions_and_border(new_frame, sd) == 0 {
        aom_set_error(
            (*cm).error,
            AOM_CODEC_ERROR,
            b"Incorrect buffer dimensions\0" as *const u8 as *const core::ffi::c_char,
        );
        return (*(*cm).error).error_code;
    }
    aom_yv12_copy_frame_c(new_frame, sd as *mut yv12_buffer_config, num_planes);
    return AOM_CODEC_OK;
}
unsafe extern "C-unwind" fn release_current_frame(pbi: *mut AV1Decoder) {
    let cm: *mut AV1_COMMON = &raw mut (*pbi).common;
    let pool: *mut BufferPool = (*cm).buffer_pool;
    (*(*cm).cur_frame).buf.corrupted = 1;
    lock_buffer_pool(pool);
    decrease_ref_count((*cm).cur_frame, pool);
    unlock_buffer_pool(pool);
    (*cm).cur_frame = 0 as *mut RefCntBuffer;
}
unsafe extern "C-unwind" fn update_frame_buffers(pbi: *mut AV1Decoder, frame_decoded: i32) {
    let mut ref_index: i32 = 0;
    let mut mask: i32 = 0;
    let cm: *mut AV1_COMMON = &raw mut (*pbi).common;
    let pool: *mut BufferPool = (*cm).buffer_pool;
    if frame_decoded != 0 {
        lock_buffer_pool(pool);
        if (*pbi).camera_frame_header_ready == 0 {
            mask = (*cm).current_frame.refresh_frame_flags;
            while mask != 0 {
                if mask & 1 != 0 {
                    decrease_ref_count((*cm).ref_frame_map[ref_index as usize], pool);
                    (*cm).ref_frame_map[ref_index as usize] = (*cm).cur_frame;
                    (*(*cm).cur_frame).ref_count += 1;
                }
                ref_index += 1;
                mask >>= 1;
            }
        }
        if (*cm).show_existing_frame != 0 || (*cm).show_frame != 0 {
            if (*pbi).output_all_layers != 0 {
                if (*pbi).num_output_frames >= MAX_NUM_SPATIAL_LAYERS as usize {
                    (*(*cm).cur_frame).buf.corrupted = 1;
                    decrease_ref_count((*cm).cur_frame, pool);
                    (*pbi).error.error_code = AOM_CODEC_UNSUP_BITSTREAM;
                } else {
                    (*pbi).output_frames[(*pbi).num_output_frames as usize] = (*cm).cur_frame;
                    (*pbi).num_output_frames = ((*pbi).num_output_frames).wrapping_add(1);
                }
            } else {
                if cfg!(debug_assertions) as i32 != 0
                    && !((*pbi).num_output_frames == 0 as usize
                        || (*pbi).num_output_frames == 1 as usize)
                {
                    crate::platform::ferrisma_assert_fail(
                        b"pbi->num_output_frames == 0 || pbi->num_output_frames == 1\0" as *const u8
                            as *const core::ffi::c_char,
                        b"upstream/aom/av1/decoder/decoder.c\0" as *const u8
                            as *const core::ffi::c_char,
                        404 as u32,
                        (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                            *b"update_frame_buffers\0",
                        ))
                        .as_ptr(),
                    );
                } else {
                };
                if (*pbi).num_output_frames > 0 as usize {
                    decrease_ref_count((*pbi).output_frames[0], pool);
                }
                (*pbi).output_frames[0] = (*cm).cur_frame;
                (*pbi).num_output_frames = 1 as usize;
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
    (*cm).cur_frame = 0 as *mut RefCntBuffer;
    if (*pbi).camera_frame_header_ready == 0 {
        ref_index = 0;
        while ref_index < INTER_REFS_PER_FRAME as i32 {
            (*cm).remapped_ref_idx[ref_index as usize] = INVALID_IDX;
            ref_index += 1;
        }
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_receive_compressed_data"
)]
pub unsafe extern "C-unwind" fn av1_receive_compressed_data(
    pbi: *mut AV1Decoder,
    size: usize,
    psource: *mut *const u8,
) -> i32 {
    let cm: *mut AV1_COMMON = &raw mut (*pbi).common;
    let source: *const u8 = *psource;
    (*pbi).error.error_code = AOM_CODEC_OK;
    (*pbi).error.has_detail = 0;
    if size == 0 as usize {
        let ref_buf: *mut RefCntBuffer =
            get_ref_frame_buf(cm, LAST_FRAME as i32 as MV_REFERENCE_FRAME);
        if !ref_buf.is_null() {
            (*ref_buf).buf.corrupted = 1;
        }
    }
    if (assign_cur_frame_new_fb(cm)).is_null() {
        (*pbi).error.error_code = AOM_CODEC_MEM_ERROR;
        return 1;
    }
    loop {
        match crate::jump::scope((((*pbi).error.jmp).as_mut_ptr()).cast(), || {
            (*pbi).error.setjmp = 1;
            let frame_decoded: i32 = aom_decode_frame_from_obus(
                pbi as *mut AV1Decoder,
                source,
                source.offset(size as isize),
                psource,
            );
            if frame_decoded < 0 {
                if cfg!(debug_assertions) as i32 != 0
                    && !((*pbi).error.error_code as u32 != AOM_CODEC_OK as i32 as u32)
                {
                    crate::platform::ferrisma_assert_fail(
                        b"pbi->error.error_code != AOM_CODEC_OK\0" as *const u8
                            as *const core::ffi::c_char,
                        b"upstream/aom/av1/decoder/decoder.c\0" as *const u8
                            as *const core::ffi::c_char,
                        483 as u32,
                        (::core::mem::transmute::<[u8; 28], [core::ffi::c_char; 28]>(
                            *b"av1_receive_compressed_data\0",
                        ))
                        .as_ptr(),
                    );
                } else {
                };
                release_current_frame(pbi);
                (*pbi).error.setjmp = 0;
                return 1;
            }
            update_frame_buffers(pbi, frame_decoded);
            if frame_decoded != 0 {
                (*pbi).decoding_first_frame = 0;
            }
            if (*pbi).error.error_code as u32 != AOM_CODEC_OK as i32 as u32 {
                (*pbi).error.setjmp = 0;
                return 1;
            }
            if (*cm).show_existing_frame == 0 {
                if (*cm).seg.enabled != 0 {
                    if !((*cm).prev_frame).is_null()
                        && (*cm).mi_params.mi_rows == (*(*cm).prev_frame).mi_rows
                        && (*cm).mi_params.mi_cols == (*(*cm).prev_frame).mi_cols
                    {
                        (*cm).last_frame_seg_map = (*(*cm).prev_frame).seg_map;
                    } else {
                        (*cm).last_frame_seg_map = 0 as *mut u8;
                    }
                }
            }
            (*pbi).error.setjmp = 0;
            return 0;
        }) {
            Some(value) => return value,
            None => {
                let winterface: *const AVxWorkerInterface =
                    aom_get_worker_interface() as *const AVxWorkerInterface;
                let mut i: i32 = 0;
                (*pbi).error.setjmp = 0;
                ((*winterface).sync).expect("non-null function pointer")(&raw mut (*pbi).lf_worker);
                i = 0;
                while i < (*pbi).num_workers {
                    ((*winterface).sync).expect("non-null function pointer")(
                        &raw mut *((*pbi).tile_workers).offset(i as isize),
                    );
                    i += 1;
                }
                release_current_frame(pbi);
                return -1;
            }
        }
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_get_raw_frame")]
pub unsafe extern "C-unwind" fn av1_get_raw_frame(
    pbi: *mut AV1Decoder,
    index: usize,
    sd: *mut *mut YV12_BUFFER_CONFIG,
    grain_params: *mut *mut aom_film_grain_t,
) -> i32 {
    if index >= (*pbi).num_output_frames {
        return -1;
    }
    *sd = &raw mut (**((*pbi).output_frames).as_mut_ptr().offset(index as isize)).buf;
    *grain_params =
        &raw mut (**((*pbi).output_frames).as_mut_ptr().offset(index as isize)).film_grain_params;
    return 0;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_get_frame_to_show")]
pub unsafe extern "C-unwind" fn av1_get_frame_to_show(
    pbi: *mut AV1Decoder,
    frame: *mut YV12_BUFFER_CONFIG,
) -> i32 {
    if (*pbi).num_output_frames == 0 as usize {
        return -1;
    }
    *frame =
        (*(*pbi).output_frames[((*pbi).num_output_frames).wrapping_sub(1 as usize) as usize]).buf;
    return 0;
}
