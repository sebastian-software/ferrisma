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
use crate::av1::common::common_data::mi_size_wide;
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
use libc::memset;

#[inline]
pub(crate) unsafe extern "C-unwind" fn alloc_compound_type_rd_buffers(
    error: *mut aom_internal_error_info,
    bufs: *mut CompoundTypeRdBuffers,
) {
    if cfg!(debug_assertions) as i32 != 0 && (*error).setjmp == 0 {
        crate::platform::ferrisma_assert_fail(
            b"(error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encoder_alloc.h\0" as *const u8 as *const core::ffi::c_char,
            168 as u32,
            (::core::mem::transmute::<[u8; 31], [core::ffi::c_char; 31]>(
                *b"alloc_compound_type_rd_buffers\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    (*bufs).pred0 = aom_memalign(
        16 as usize,
        ((2 * ((1 << 7) * (1 << 7))) as usize).wrapping_mul(::core::mem::size_of::<u8>() as usize),
    ) as *mut u8;
    if ((*bufs).pred0).is_null() {
        if cfg!(debug_assertions) {
            aom_internal_error(
                error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate bufs->pred0 at %s:%d\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/encoder_alloc.h\0" as *const u8
                    as *const core::ffi::c_char,
                168,
            );
        } else {
            aom_internal_error(
                error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate bufs->pred0\0" as *const u8 as *const core::ffi::c_char,
            );
        }
    }
    if cfg!(debug_assertions) as i32 != 0 && (*error).setjmp == 0 {
        crate::platform::ferrisma_assert_fail(
            b"(error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encoder_alloc.h\0" as *const u8 as *const core::ffi::c_char,
            171 as u32,
            (::core::mem::transmute::<[u8; 31], [core::ffi::c_char; 31]>(
                *b"alloc_compound_type_rd_buffers\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    (*bufs).pred1 = aom_memalign(
        16 as usize,
        ((2 * ((1 << 7) * (1 << 7))) as usize).wrapping_mul(::core::mem::size_of::<u8>() as usize),
    ) as *mut u8;
    if ((*bufs).pred1).is_null() {
        if cfg!(debug_assertions) {
            aom_internal_error(
                error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate bufs->pred1 at %s:%d\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/encoder_alloc.h\0" as *const u8
                    as *const core::ffi::c_char,
                171,
            );
        } else {
            aom_internal_error(
                error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate bufs->pred1\0" as *const u8 as *const core::ffi::c_char,
            );
        }
    }
    if cfg!(debug_assertions) as i32 != 0 && (*error).setjmp == 0 {
        crate::platform::ferrisma_assert_fail(
            b"(error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encoder_alloc.h\0" as *const u8 as *const core::ffi::c_char,
            174 as u32,
            (::core::mem::transmute::<[u8; 31], [core::ffi::c_char; 31]>(
                *b"alloc_compound_type_rd_buffers\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    (*bufs).residual1 = aom_memalign(
        32 as usize,
        (((1 << 7) * (1 << 7)) as usize).wrapping_mul(::core::mem::size_of::<i16>() as usize),
    ) as *mut i16;
    if ((*bufs).residual1).is_null() {
        if cfg!(debug_assertions) {
            aom_internal_error(
                error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate bufs->residual1 at %s:%d\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/encoder_alloc.h\0" as *const u8
                    as *const core::ffi::c_char,
                174,
            );
        } else {
            aom_internal_error(
                error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate bufs->residual1\0" as *const u8 as *const core::ffi::c_char,
            );
        }
    }
    if cfg!(debug_assertions) as i32 != 0 && (*error).setjmp == 0 {
        crate::platform::ferrisma_assert_fail(
            b"(error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encoder_alloc.h\0" as *const u8 as *const core::ffi::c_char,
            177 as u32,
            (::core::mem::transmute::<[u8; 31], [core::ffi::c_char; 31]>(
                *b"alloc_compound_type_rd_buffers\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    (*bufs).diff10 = aom_memalign(
        32 as usize,
        (((1 << 7) * (1 << 7)) as usize).wrapping_mul(::core::mem::size_of::<i16>() as usize),
    ) as *mut i16;
    if ((*bufs).diff10).is_null() {
        if cfg!(debug_assertions) {
            aom_internal_error(
                error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate bufs->diff10 at %s:%d\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/encoder_alloc.h\0" as *const u8
                    as *const core::ffi::c_char,
                177,
            );
        } else {
            aom_internal_error(
                error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate bufs->diff10\0" as *const u8 as *const core::ffi::c_char,
            );
        }
    }
    if cfg!(debug_assertions) as i32 != 0 && (*error).setjmp == 0 {
        crate::platform::ferrisma_assert_fail(
            b"(error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encoder_alloc.h\0" as *const u8 as *const core::ffi::c_char,
            180 as u32,
            (::core::mem::transmute::<[u8; 31], [core::ffi::c_char; 31]>(
                *b"alloc_compound_type_rd_buffers\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    (*bufs).tmp_best_mask_buf = aom_malloc(
        ((2 * ((1 << 7) * (1 << 7))) as usize).wrapping_mul(::core::mem::size_of::<u8>() as usize),
    ) as *mut u8;
    if ((*bufs).tmp_best_mask_buf).is_null() {
        if cfg!(debug_assertions) {
            aom_internal_error(
                error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate bufs->tmp_best_mask_buf at %s:%d\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/encoder_alloc.h\0" as *const u8
                    as *const core::ffi::c_char,
                180,
            );
        } else {
            aom_internal_error(
                error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate bufs->tmp_best_mask_buf\0" as *const u8
                    as *const core::ffi::c_char,
            );
        }
    }
}

#[inline]
pub(crate) unsafe extern "C-unwind" fn alloc_context_buffers_ext(
    cm: *mut AV1_COMMON,
    mbmi_ext_info: *mut MBMIExtFrameBufferInfo,
) {
    let mi_params: *const CommonModeInfoParams = &raw mut (*cm).mi_params;
    let mi_alloc_size_1d: i32 = mi_size_wide[(*mi_params).mi_alloc_bsize as usize] as i32;
    let mi_alloc_rows: i32 = ((*mi_params).mi_rows + mi_alloc_size_1d - 1) / mi_alloc_size_1d;
    let mi_alloc_cols: i32 = ((*mi_params).mi_cols + mi_alloc_size_1d - 1) / mi_alloc_size_1d;
    let new_ext_mi_size: i32 = mi_alloc_rows * mi_alloc_cols;
    if new_ext_mi_size > (*mbmi_ext_info).alloc_size {
        dealloc_context_buffers_ext(mbmi_ext_info);
        if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
            crate::platform::ferrisma_assert_fail(
                b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/encoder_alloc.h\0" as *const u8
                    as *const core::ffi::c_char,
                51 as u32,
                (::core::mem::transmute::<[u8; 26], [core::ffi::c_char; 26]>(
                    *b"alloc_context_buffers_ext\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        (*mbmi_ext_info).frame_base = aom_malloc(
            (new_ext_mi_size as usize)
                .wrapping_mul(::core::mem::size_of::<MB_MODE_INFO_EXT_FRAME>() as usize),
        ) as *mut MB_MODE_INFO_EXT_FRAME;
        if ((*mbmi_ext_info).frame_base).is_null() {
            if cfg!(debug_assertions) {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate mbmi_ext_info->frame_base at %s:%d\0" as *const u8
                        as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/encoder_alloc.h\0" as *const u8
                        as *const core::ffi::c_char,
                    51,
                );
            } else {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate mbmi_ext_info->frame_base\0" as *const u8
                        as *const core::ffi::c_char,
                );
            }
        }
        (*mbmi_ext_info).alloc_size = new_ext_mi_size;
    }
    (*mbmi_ext_info).stride = mi_alloc_cols;
}

#[inline]
pub(crate) unsafe extern "C-unwind" fn alloc_mb_mode_info_buffers(cpi: *mut AV1_COMP) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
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
            b"Failed to allocate context buffers\0" as *const u8 as *const core::ffi::c_char,
        );
    }
    if is_stat_generation_stage(cpi) == 0 {
        alloc_context_buffers_ext(cm, &raw mut (*cpi).mbmi_ext_info);
    }
}

#[inline]
pub(crate) unsafe extern "C-unwind" fn alloc_obmc_buffers(
    obmc_buffer: *mut OBMCBuffer,
    error: *mut aom_internal_error_info,
) {
    if cfg!(debug_assertions) as i32 != 0 && (*error).setjmp == 0 {
        crate::platform::ferrisma_assert_fail(
            b"(error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encoder_alloc.h\0" as *const u8 as *const core::ffi::c_char,
            138 as u32,
            (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(*b"alloc_obmc_buffers\0"))
                .as_ptr(),
        );
    } else {
    };
    (*obmc_buffer).wsrc = aom_memalign(
        16 as usize,
        (((1 << 7) * (1 << 7)) as usize).wrapping_mul(::core::mem::size_of::<i32>() as usize),
    ) as *mut i32;
    if ((*obmc_buffer).wsrc).is_null() {
        if cfg!(debug_assertions) {
            aom_internal_error(
                error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate obmc_buffer->wsrc at %s:%d\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/encoder_alloc.h\0" as *const u8
                    as *const core::ffi::c_char,
                138,
            );
        } else {
            aom_internal_error(
                error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate obmc_buffer->wsrc\0" as *const u8 as *const core::ffi::c_char,
            );
        }
    }
    if cfg!(debug_assertions) as i32 != 0 && (*error).setjmp == 0 {
        crate::platform::ferrisma_assert_fail(
            b"(error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encoder_alloc.h\0" as *const u8 as *const core::ffi::c_char,
            141 as u32,
            (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(*b"alloc_obmc_buffers\0"))
                .as_ptr(),
        );
    } else {
    };
    (*obmc_buffer).mask = aom_memalign(
        16 as usize,
        (((1 << 7) * (1 << 7)) as usize).wrapping_mul(::core::mem::size_of::<i32>() as usize),
    ) as *mut i32;
    if ((*obmc_buffer).mask).is_null() {
        if cfg!(debug_assertions) {
            aom_internal_error(
                error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate obmc_buffer->mask at %s:%d\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/encoder_alloc.h\0" as *const u8
                    as *const core::ffi::c_char,
                141,
            );
        } else {
            aom_internal_error(
                error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate obmc_buffer->mask\0" as *const u8 as *const core::ffi::c_char,
            );
        }
    }
    if cfg!(debug_assertions) as i32 != 0 && (*error).setjmp == 0 {
        crate::platform::ferrisma_assert_fail(
            b"(error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encoder_alloc.h\0" as *const u8 as *const core::ffi::c_char,
            145 as u32,
            (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(*b"alloc_obmc_buffers\0"))
                .as_ptr(),
        );
    } else {
    };
    (*obmc_buffer).above_pred = aom_memalign(
        16 as usize,
        ((3 * ((1 << 7) * (1 << 7))) as usize).wrapping_mul(::core::mem::size_of::<u8>() as usize),
    ) as *mut u8;
    if ((*obmc_buffer).above_pred).is_null() {
        if cfg!(debug_assertions) {
            aom_internal_error(
                error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate obmc_buffer->above_pred at %s:%d\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/encoder_alloc.h\0" as *const u8
                    as *const core::ffi::c_char,
                145,
            );
        } else {
            aom_internal_error(
                error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate obmc_buffer->above_pred\0" as *const u8
                    as *const core::ffi::c_char,
            );
        }
    }
    if cfg!(debug_assertions) as i32 != 0 && (*error).setjmp == 0 {
        crate::platform::ferrisma_assert_fail(
            b"(error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encoder_alloc.h\0" as *const u8 as *const core::ffi::c_char,
            149 as u32,
            (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(*b"alloc_obmc_buffers\0"))
                .as_ptr(),
        );
    } else {
    };
    (*obmc_buffer).left_pred = aom_memalign(
        16 as usize,
        ((3 * ((1 << 7) * (1 << 7))) as usize).wrapping_mul(::core::mem::size_of::<u8>() as usize),
    ) as *mut u8;
    if ((*obmc_buffer).left_pred).is_null() {
        if cfg!(debug_assertions) {
            aom_internal_error(
                error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate obmc_buffer->left_pred at %s:%d\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/encoder_alloc.h\0" as *const u8
                    as *const core::ffi::c_char,
                149,
            );
        } else {
            aom_internal_error(
                error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate obmc_buffer->left_pred\0" as *const u8
                    as *const core::ffi::c_char,
            );
        }
    }
}

#[inline]
pub(crate) unsafe extern "C-unwind" fn dealloc_context_buffers_ext(
    mbmi_ext_info: *mut MBMIExtFrameBufferInfo,
) {
    aom_free((*mbmi_ext_info).frame_base as *mut core::ffi::c_void);
    (*mbmi_ext_info).frame_base = 0 as *mut MB_MODE_INFO_EXT_FRAME;
    (*mbmi_ext_info).alloc_size = 0;
}

#[inline]
pub(crate) unsafe extern "C-unwind" fn free_thread_data(ppi: *mut AV1_PRIMARY) {
    let p_mt_info: *mut PrimaryMultiThreadInfo = &raw mut (*ppi).p_mt_info;
    let num_tf_workers: i32 =
        if (*p_mt_info).num_mod_workers[MOD_TF as i32 as usize] < (*p_mt_info).num_workers {
            (*p_mt_info).num_mod_workers[MOD_TF as i32 as usize]
        } else {
            (*p_mt_info).num_workers
        };
    let num_tpl_workers: i32 =
        if (*p_mt_info).num_mod_workers[MOD_TPL as i32 as usize] < (*p_mt_info).num_workers {
            (*p_mt_info).num_mod_workers[MOD_TPL as i32 as usize]
        } else {
            (*p_mt_info).num_workers
        };
    let is_highbitdepth: i32 = (*ppi).seq_params.use_highbitdepth as i32;
    let num_planes: i32 = if (*ppi).seq_params.monochrome as i32 != 0 {
        1
    } else {
        MAX_MB_PLANE
    };
    let mut t: i32 = 1;
    while t < (*p_mt_info).num_workers {
        let thread_data: *mut EncWorkerData =
            &raw mut *((*p_mt_info).tile_thr_data).offset(t as isize) as *mut EncWorkerData;
        (*thread_data).td = (*thread_data).original_td;
        let td: *mut ThreadData = (*thread_data).td as *mut ThreadData;
        if !td.is_null() {
            aom_free((*td).tctx as *mut core::ffi::c_void);
            aom_free((*td).palette_buffer as *mut core::ffi::c_void);
            aom_free((*td).tmp_conv_dst as *mut core::ffi::c_void);
            aom_free((*td).upsample_pred as *mut core::ffi::c_void);
            release_compound_type_rd_buffers(&raw mut (*td).comp_rd_buffer);
            let mut j: i32 = 0;
            while j < 2 {
                aom_free((*td).tmp_pred_bufs[j as usize] as *mut core::ffi::c_void);
                j += 1;
            }
            aom_free((*td).pixel_gradient_info as *mut core::ffi::c_void);
            aom_free((*td).src_var_info_of_4x4_sub_blocks as *mut core::ffi::c_void);
            release_obmc_buffers(&raw mut (*td).obmc_buffer);
            aom_free((*td).vt64x64 as *mut core::ffi::c_void);
            let mut x: i32 = 0;
            while x < 2 {
                aom_free((*td).hash_value_buffer[x as usize] as *mut core::ffi::c_void);
                (*td).hash_value_buffer[x as usize] = 0 as *mut u32;
                x += 1;
            }
            aom_free((*td).mv_costs_alloc as *mut core::ffi::c_void);
            (*td).mv_costs_alloc = 0 as *mut MvCosts;
            aom_free((*td).dv_costs_alloc as *mut core::ffi::c_void);
            (*td).dv_costs_alloc = 0 as *mut IntraBCMVCosts;
            aom_free((*td).counts as *mut core::ffi::c_void);
            av1_free_pmc((*td).firstpass_ctx, num_planes);
            (*td).firstpass_ctx = 0 as *mut PICK_MODE_CONTEXT;
            av1_free_shared_coeff_buffer(&raw mut (*td).shared_coeff_buf);
            av1_free_sms_tree(td as *mut ThreadData);
            if t < num_tf_workers {
                tf_dealloc_data(&raw mut (*td).tf_data, is_highbitdepth);
            }
            if t < num_tpl_workers {
                tpl_dealloc_temp_buffers(&raw mut (*td).tpl_tmp_buffers);
            }
            gm_dealloc_data(&raw mut (*td).gm_data);
            av1_dealloc_mb_data(&raw mut (*td).mb, num_planes);
            aom_free((*td).mb.sb_stats_cache as *mut core::ffi::c_void);
            (*td).mb.sb_stats_cache = 0 as *mut SB_FIRST_PASS_STATS;
            aom_free((*td).mb.sb_fp_stats as *mut core::ffi::c_void);
            (*td).mb.sb_fp_stats = 0 as *mut SB_FIRST_PASS_STATS;
            av1_free_pc_tree_recursive(
                (*td).pc_root,
                num_planes,
                0,
                0,
                SEARCH_PARTITION as i32 as PARTITION_SEARCH_TYPE,
            );
            (*td).pc_root = 0 as *mut PC_TREE;
            av1_dealloc_mb_wiener_var_pred_buf(td);
            aom_free(td as *mut core::ffi::c_void);
            (*thread_data).td = 0 as *mut ThreadData;
            (*thread_data).original_td = 0 as *mut ThreadData;
        }
        t += 1;
    }
}

#[inline]
pub(crate) unsafe extern "C-unwind" fn realloc_and_scale_source(
    cpi: *mut AV1_COMP,
    scaled_width: i32,
    scaled_height: i32,
) -> *mut YV12_BUFFER_CONFIG {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let num_planes: i32 = av1_num_planes(cm) as i32;
    if scaled_width
        == (*(*cpi).unscaled_source)
            .c2rust_unnamed_1
            .c2rust_unnamed
            .y_crop_width
        && scaled_height
            == (*(*cpi).unscaled_source)
                .c2rust_unnamed_2
                .c2rust_unnamed
                .y_crop_height
    {
        return (*cpi).unscaled_source;
    }
    if aom_realloc_frame_buffer(
        &raw mut (*cpi).scaled_source,
        scaled_width,
        scaled_height,
        (*(*cm).seq_params).subsampling_x,
        (*(*cm).seq_params).subsampling_y,
        (*(*cm).seq_params).use_highbitdepth as i32,
        AOM_BORDER_IN_PIXELS,
        (*cm).features.byte_alignment,
        0 as *mut aom_codec_frame_buffer_t,
        None,
        core::ptr::null_mut::<core::ffi::c_void>(),
        (*cpi).alloc_pyramid,
        0,
    ) != 0
    {
        aom_internal_error(
            (*cm).error,
            AOM_CODEC_MEM_ERROR,
            b"Failed to reallocate scaled source buffer\0" as *const u8 as *const core::ffi::c_char,
        );
    }
    if cfg!(debug_assertions) as i32 != 0
        && !((*cpi)
            .scaled_source
            .c2rust_unnamed_1
            .c2rust_unnamed
            .y_crop_width
            == scaled_width)
    {
        crate::platform::ferrisma_assert_fail(
            b"cpi->scaled_source.y_crop_width == scaled_width\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encoder_alloc.h\0" as *const u8 as *const core::ffi::c_char,
            460 as u32,
            (::core::mem::transmute::<[u8; 25], [core::ffi::c_char; 25]>(
                *b"realloc_and_scale_source\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0
        && !((*cpi)
            .scaled_source
            .c2rust_unnamed_2
            .c2rust_unnamed
            .y_crop_height
            == scaled_height)
    {
        crate::platform::ferrisma_assert_fail(
            b"cpi->scaled_source.y_crop_height == scaled_height\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encoder_alloc.h\0" as *const u8 as *const core::ffi::c_char,
            461 as u32,
            (::core::mem::transmute::<[u8; 25], [core::ffi::c_char; 25]>(
                *b"realloc_and_scale_source\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if !av1_resize_and_extend_frame_nonnormative(
        (*cpi).unscaled_source,
        &raw mut (*cpi).scaled_source,
        (*(*cm).seq_params).bit_depth as i32,
        num_planes,
    ) {
        aom_internal_error(
            (*cm).error,
            AOM_CODEC_MEM_ERROR,
            b"Failed to reallocate buffers during resize\0" as *const u8
                as *const core::ffi::c_char,
        );
    }
    return &raw mut (*cpi).scaled_source;
}

#[inline]
pub(crate) unsafe extern "C-unwind" fn release_compound_type_rd_buffers(
    bufs: *mut CompoundTypeRdBuffers,
) {
    aom_free((*bufs).pred0 as *mut core::ffi::c_void);
    aom_free((*bufs).pred1 as *mut core::ffi::c_void);
    aom_free((*bufs).residual1 as *mut core::ffi::c_void);
    aom_free((*bufs).diff10 as *mut core::ffi::c_void);
    aom_free((*bufs).tmp_best_mask_buf as *mut core::ffi::c_void);
    memset(
        bufs as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<CompoundTypeRdBuffers>() as usize,
    );
}

#[inline]
pub(crate) unsafe extern "C-unwind" fn release_obmc_buffers(obmc_buffer: *mut OBMCBuffer) {
    aom_free((*obmc_buffer).mask as *mut core::ffi::c_void);
    aom_free((*obmc_buffer).above_pred as *mut core::ffi::c_void);
    aom_free((*obmc_buffer).left_pred as *mut core::ffi::c_void);
    aom_free((*obmc_buffer).wsrc as *mut core::ffi::c_void);
    (*obmc_buffer).mask = 0 as *mut i32;
    (*obmc_buffer).above_pred = 0 as *mut u8;
    (*obmc_buffer).left_pred = 0 as *mut u8;
    (*obmc_buffer).wsrc = 0 as *mut i32;
}
