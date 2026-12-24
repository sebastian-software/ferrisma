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
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::aom::aom_codec::aom_internal_error;
use crate::aom_mem::aom_mem::{aom_calloc, aom_free, aom_memalign};
use crate::av1::encoder::types::*;
use crate::types::*;
use libc::{memcpy, memset};

static block_size_wide: [u8; 22] = [
    4, 4, 8, 8, 8, 16, 16, 16, 32, 32, 32, 64, 64, 64, 128, 128, 4, 16, 8, 32, 16, 64,
];
static block_size_high: [u8; 22] = [
    4, 8, 4, 8, 16, 8, 16, 32, 16, 32, 64, 32, 64, 128, 64, 128, 16, 4, 32, 8, 64, 16,
];
static num_pels_log2_lookup: [u8; 22] = [
    4, 5, 5, 6, 7, 7, 8, 9, 9, 10, 11, 11, 12, 13, 13, 14, 6, 6, 8, 8, 10, 10,
];
#[inline]
unsafe extern "C-unwind" fn av1_num_planes(cm: *const AV1_COMMON) -> i32 {
    return if (*(*cm).seq_params).monochrome as i32 != 0 {
        1
    } else {
        MAX_MB_PLANE
    };
}
#[inline]
unsafe extern "C-unwind" fn av1_invalid_rd_stats(rd_stats: *mut RD_STATS) {
    (*rd_stats).rate = i32::MAX;
    (*rd_stats).dist = i64::MAX as i64;
    (*rd_stats).rdcost = i64::MAX as i64;
    (*rd_stats).sse = i64::MAX as i64;
    (*rd_stats).skip_txfm = 0 as u8;
    (*rd_stats).zero_rate = 0;
}
static square: [BLOCK_SIZE; 6] = [
    BLOCK_4X4,
    BLOCK_8X8,
    BLOCK_16X16,
    BLOCK_32X32,
    BLOCK_64X64,
    BLOCK_128X128,
];
#[inline]
extern "C-unwind" fn av1_get_pc_tree_nodes(is_sb_size_128: i32, stat_generation_stage: i32) -> i32 {
    let tree_nodes_inc: i32 = if is_sb_size_128 != 0 { 1024 } else { 0 };
    let tree_nodes: i32 = if stat_generation_stage != 0 {
        1
    } else {
        tree_nodes_inc + 256 + 64 + 16 + 4 + 1
    };
    return tree_nodes;
}
#[inline]
unsafe extern "C-unwind" fn is_stat_generation_stage(cpi: *const AV1_COMP) -> i32 {
    if cfg!(debug_assertions) as i32 != 0
        && !(!((*cpi).compressor_stage as i32 == LAP_STAGE as i32)
            || (*cpi).oxcf.pass as u32 == AOM_RC_ONE_PASS as i32 as u32
                && (*(*cpi).ppi).lap_enabled != 0)
    {
        crate::platform::ferrisma_assert_fail(
            b"IMPLIES(cpi->compressor_stage == LAP_STAGE, cpi->oxcf.pass == AOM_RC_ONE_PASS && cpi->ppi->lap_enabled)\0"
                as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encoder.h\0" as *const u8
                as *const core::ffi::c_char,
            4142 as u32,
            (::core::mem::transmute::<
                [u8; 25],
                [core::ffi::c_char; 25],
            >(*b"is_stat_generation_stage\0"))
                .as_ptr(),
        );
    } else {
    };
    return ((*cpi).oxcf.pass as u32 == AOM_RC_FIRST_PASS as i32 as u32
        || (*cpi).compressor_stage as i32 == LAP_STAGE as i32) as i32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_copy_tree_context")]
pub unsafe extern "C-unwind" fn av1_copy_tree_context(
    dst_ctx: *mut PICK_MODE_CONTEXT,
    src_ctx: *mut PICK_MODE_CONTEXT,
) {
    (*dst_ctx).mic = (*src_ctx).mic;
    (*dst_ctx).mbmi_ext_best = (*src_ctx).mbmi_ext_best;
    (*dst_ctx).num_4x4_blk = (*src_ctx).num_4x4_blk;
    (*dst_ctx).skippable = (*src_ctx).skippable;
    memcpy(
        (*dst_ctx).tx_type_map as *mut core::ffi::c_void,
        (*src_ctx).tx_type_map as *const core::ffi::c_void,
        ((*src_ctx).num_4x4_blk as usize).wrapping_mul(::core::mem::size_of::<u8>() as usize),
    );
    (*dst_ctx).rd_stats = (*src_ctx).rd_stats;
    (*dst_ctx).rd_mode_is_ready = (*src_ctx).rd_mode_is_ready;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_setup_shared_coeff_buffer"
)]
pub unsafe extern "C-unwind" fn av1_setup_shared_coeff_buffer(
    seq_params: *const SequenceHeader,
    shared_bufs: *mut PC_TREE_SHARED_BUFFERS,
    error: *mut aom_internal_error_info,
) {
    let num_planes: i32 = if (*seq_params).monochrome as i32 != 0 {
        1
    } else {
        MAX_MB_PLANE
    };
    let max_sb_square_y: i32 = 1 << num_pels_log2_lookup[(*seq_params).sb_size as usize] as i32;
    let max_sb_square_uv: i32 =
        max_sb_square_y >> (*seq_params).subsampling_x + (*seq_params).subsampling_y;
    let mut i: i32 = 0;
    while i < num_planes {
        let max_num_pix: i32 = if i == AOM_PLANE_Y {
            max_sb_square_y
        } else {
            max_sb_square_uv
        };
        if cfg!(debug_assertions) as i32 != 0 && (*error).setjmp == 0 {
            crate::platform::ferrisma_assert_fail(
                b"(error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/context_tree.c\0" as *const u8
                    as *const core::ffi::c_char,
                46 as u32,
                (::core::mem::transmute::<[u8; 30], [core::ffi::c_char; 30]>(
                    *b"av1_setup_shared_coeff_buffer\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        (*shared_bufs).coeff_buf[i as usize] = aom_memalign(
            32 as usize,
            (max_num_pix as usize).wrapping_mul(::core::mem::size_of::<tran_low_t>() as usize),
        ) as *mut tran_low_t;
        if ((*shared_bufs).coeff_buf[i as usize]).is_null() {
            if cfg!(debug_assertions) {
                aom_internal_error(
                    error,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate shared_bufs->coeff_buf[i] at %s:%d\0" as *const u8
                        as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/context_tree.c\0" as *const u8
                        as *const core::ffi::c_char,
                    46,
                );
            } else {
                aom_internal_error(
                    error,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate shared_bufs->coeff_buf[i]\0" as *const u8
                        as *const core::ffi::c_char,
                );
            }
        }
        if cfg!(debug_assertions) as i32 != 0 && (*error).setjmp == 0 {
            crate::platform::ferrisma_assert_fail(
                b"(error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/context_tree.c\0" as *const u8
                    as *const core::ffi::c_char,
                48 as u32,
                (::core::mem::transmute::<[u8; 30], [core::ffi::c_char; 30]>(
                    *b"av1_setup_shared_coeff_buffer\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        (*shared_bufs).qcoeff_buf[i as usize] = aom_memalign(
            32 as usize,
            (max_num_pix as usize).wrapping_mul(::core::mem::size_of::<tran_low_t>() as usize),
        ) as *mut tran_low_t;
        if ((*shared_bufs).qcoeff_buf[i as usize]).is_null() {
            if cfg!(debug_assertions) {
                aom_internal_error(
                    error,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate shared_bufs->qcoeff_buf[i] at %s:%d\0" as *const u8
                        as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/context_tree.c\0" as *const u8
                        as *const core::ffi::c_char,
                    48,
                );
            } else {
                aom_internal_error(
                    error,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate shared_bufs->qcoeff_buf[i]\0" as *const u8
                        as *const core::ffi::c_char,
                );
            }
        }
        if cfg!(debug_assertions) as i32 != 0 && (*error).setjmp == 0 {
            crate::platform::ferrisma_assert_fail(
                b"(error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/context_tree.c\0" as *const u8
                    as *const core::ffi::c_char,
                50 as u32,
                (::core::mem::transmute::<[u8; 30], [core::ffi::c_char; 30]>(
                    *b"av1_setup_shared_coeff_buffer\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        (*shared_bufs).dqcoeff_buf[i as usize] = aom_memalign(
            32 as usize,
            (max_num_pix as usize).wrapping_mul(::core::mem::size_of::<tran_low_t>() as usize),
        ) as *mut tran_low_t;
        if ((*shared_bufs).dqcoeff_buf[i as usize]).is_null() {
            if cfg!(debug_assertions) {
                aom_internal_error(
                    error,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate shared_bufs->dqcoeff_buf[i] at %s:%d\0" as *const u8
                        as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/context_tree.c\0" as *const u8
                        as *const core::ffi::c_char,
                    50,
                );
            } else {
                aom_internal_error(
                    error,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate shared_bufs->dqcoeff_buf[i]\0" as *const u8
                        as *const core::ffi::c_char,
                );
            }
        }
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_free_shared_coeff_buffer"
)]
pub unsafe extern "C-unwind" fn av1_free_shared_coeff_buffer(
    shared_bufs: *mut PC_TREE_SHARED_BUFFERS,
) {
    let mut i: i32 = 0;
    while i < 3 {
        aom_free((*shared_bufs).coeff_buf[i as usize] as *mut core::ffi::c_void);
        aom_free((*shared_bufs).qcoeff_buf[i as usize] as *mut core::ffi::c_void);
        aom_free((*shared_bufs).dqcoeff_buf[i as usize] as *mut core::ffi::c_void);
        (*shared_bufs).coeff_buf[i as usize] = 0 as *mut tran_low_t;
        (*shared_bufs).qcoeff_buf[i as usize] = 0 as *mut tran_low_t;
        (*shared_bufs).dqcoeff_buf[i as usize] = 0 as *mut tran_low_t;
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_alloc_pmc")]
pub unsafe extern "C-unwind" fn av1_alloc_pmc(
    cpi: *const AV1_COMP,
    bsize: BLOCK_SIZE,
    shared_bufs: *mut PC_TREE_SHARED_BUFFERS,
) -> *mut PICK_MODE_CONTEXT {
    let mut ctx: *mut PICK_MODE_CONTEXT = 0 as *mut PICK_MODE_CONTEXT;
    let cm: *const AV1_COMMON = &(*cpi).common;
    let mut error: aom_internal_error_info = aom_internal_error_info {
        error_code: AOM_CODEC_OK,
        has_detail: 0,
        detail: [0; 200],
        setjmp: 0,
        jmp: core::mem::zeroed(),
    };
    loop {
        match crate::jump::scope(((error.jmp).as_mut_ptr()).cast(), || {
            error.setjmp = 1;
            if cfg!(debug_assertions) as i32 != 0 && error.setjmp == 0 {
                crate::platform::ferrisma_assert_fail(
                    b"(&error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/context_tree.c\0" as *const u8
                        as *const core::ffi::c_char,
                    78 as u32,
                    (::core::mem::transmute::<[u8; 14], [core::ffi::c_char; 14]>(
                        *b"av1_alloc_pmc\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            ::core::ptr::write_volatile(
                &raw mut ctx as *mut *mut PICK_MODE_CONTEXT,
                aom_calloc(
                    1 as usize,
                    ::core::mem::size_of::<PICK_MODE_CONTEXT>() as usize,
                ) as *mut PICK_MODE_CONTEXT,
            );
            if ctx.is_null() {
                if cfg!(debug_assertions) {
                    aom_internal_error(
                        &raw mut error as *mut aom_internal_error_info,
                        AOM_CODEC_MEM_ERROR,
                        b"Failed to allocate ctx at %s:%d\0" as *const u8
                            as *const core::ffi::c_char,
                        b"upstream/aom/av1/encoder/context_tree.c\0" as *const u8
                            as *const core::ffi::c_char,
                        78,
                    );
                } else {
                    aom_internal_error(
                        &raw mut error as *mut aom_internal_error_info,
                        AOM_CODEC_MEM_ERROR,
                        b"Failed to allocate ctx\0" as *const u8 as *const core::ffi::c_char,
                    );
                }
            }
            (*ctx).rd_mode_is_ready = 0;
            let num_planes: i32 = av1_num_planes(cm) as i32;
            let num_pix: i32 =
                block_size_wide[bsize as usize] as i32 * block_size_high[bsize as usize] as i32;
            let num_blk: i32 = num_pix / 16;
            if cfg!(debug_assertions) as i32 != 0 && error.setjmp == 0 {
                crate::platform::ferrisma_assert_fail(
                    b"(&error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/context_tree.c\0" as *const u8
                        as *const core::ffi::c_char,
                    86 as u32,
                    (::core::mem::transmute::<[u8; 14], [core::ffi::c_char; 14]>(
                        *b"av1_alloc_pmc\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            (*ctx).tx_type_map =
                aom_calloc(num_blk as usize, ::core::mem::size_of::<u8>() as usize) as *mut u8;
            if ((*ctx).tx_type_map).is_null() {
                if cfg!(debug_assertions) {
                    aom_internal_error(
                        &raw mut error as *mut aom_internal_error_info,
                        AOM_CODEC_MEM_ERROR,
                        b"Failed to allocate ctx->tx_type_map at %s:%d\0" as *const u8
                            as *const core::ffi::c_char,
                        b"upstream/aom/av1/encoder/context_tree.c\0" as *const u8
                            as *const core::ffi::c_char,
                        86,
                    );
                } else {
                    aom_internal_error(
                        &raw mut error as *mut aom_internal_error_info,
                        AOM_CODEC_MEM_ERROR,
                        b"Failed to allocate ctx->tx_type_map\0" as *const u8
                            as *const core::ffi::c_char,
                    );
                }
            }
            (*ctx).num_4x4_blk = num_blk;
            let mut i: i32 = 0;
            while i < num_planes {
                (*ctx).coeff[i as usize] = (*shared_bufs).coeff_buf[i as usize];
                (*ctx).qcoeff[i as usize] = (*shared_bufs).qcoeff_buf[i as usize];
                (*ctx).dqcoeff[i as usize] = (*shared_bufs).dqcoeff_buf[i as usize];
                if cfg!(debug_assertions) as i32 != 0 && error.setjmp == 0 {
                    crate::platform::ferrisma_assert_fail(
                        b"(&error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
                        b"upstream/aom/av1/encoder/context_tree.c\0" as *const u8
                            as *const core::ffi::c_char,
                        94 as u32,
                        (::core::mem::transmute::<[u8; 14], [core::ffi::c_char; 14]>(
                            *b"av1_alloc_pmc\0",
                        ))
                        .as_ptr(),
                    );
                } else {
                };
                (*ctx).eobs[i as usize] = aom_memalign(
                    32 as usize,
                    (num_blk as usize).wrapping_mul(::core::mem::size_of::<u16>() as usize),
                ) as *mut u16;
                if ((*ctx).eobs[i as usize]).is_null() {
                    if cfg!(debug_assertions) {
                        aom_internal_error(
                            &raw mut error as *mut aom_internal_error_info,
                            AOM_CODEC_MEM_ERROR,
                            b"Failed to allocate ctx->eobs[i] at %s:%d\0" as *const u8
                                as *const core::ffi::c_char,
                            b"upstream/aom/av1/encoder/context_tree.c\0" as *const u8
                                as *const core::ffi::c_char,
                            94,
                        );
                    } else {
                        aom_internal_error(
                            &raw mut error as *mut aom_internal_error_info,
                            AOM_CODEC_MEM_ERROR,
                            b"Failed to allocate ctx->eobs[i]\0" as *const u8
                                as *const core::ffi::c_char,
                        );
                    }
                }
                if cfg!(debug_assertions) as i32 != 0 && error.setjmp == 0 {
                    crate::platform::ferrisma_assert_fail(
                        b"(&error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
                        b"upstream/aom/av1/encoder/context_tree.c\0" as *const u8
                            as *const core::ffi::c_char,
                        97 as u32,
                        (::core::mem::transmute::<[u8; 14], [core::ffi::c_char; 14]>(
                            *b"av1_alloc_pmc\0",
                        ))
                        .as_ptr(),
                    );
                } else {
                };
                (*ctx).txb_entropy_ctx[i as usize] = aom_memalign(
                    32 as usize,
                    (num_blk as usize).wrapping_mul(::core::mem::size_of::<u8>() as usize),
                ) as *mut u8;
                if ((*ctx).txb_entropy_ctx[i as usize]).is_null() {
                    if cfg!(debug_assertions) {
                        aom_internal_error(
                            &raw mut error as *mut aom_internal_error_info,
                            AOM_CODEC_MEM_ERROR,
                            b"Failed to allocate ctx->txb_entropy_ctx[i] at %s:%d\0" as *const u8
                                as *const core::ffi::c_char,
                            b"upstream/aom/av1/encoder/context_tree.c\0" as *const u8
                                as *const core::ffi::c_char,
                            97,
                        );
                    } else {
                        aom_internal_error(
                            &raw mut error as *mut aom_internal_error_info,
                            AOM_CODEC_MEM_ERROR,
                            b"Failed to allocate ctx->txb_entropy_ctx[i]\0" as *const u8
                                as *const core::ffi::c_char,
                        );
                    }
                }
                i += 1;
            }
            if num_pix <= MAX_PALETTE_SQUARE {
                let mut i_0: i32 = 0;
                while i_0 < 2 {
                    if (*cm).features.allow_screen_content_tools {
                        if cfg!(debug_assertions) as i32 != 0 && error.setjmp == 0 {
                            crate::platform::ferrisma_assert_fail(
                                b"(&error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
                                b"upstream/aom/av1/encoder/context_tree.c\0" as *const u8
                                    as *const core::ffi::c_char,
                                105 as u32,
                                (::core::mem::transmute::<[u8; 14], [core::ffi::c_char; 14]>(
                                    *b"av1_alloc_pmc\0",
                                ))
                                .as_ptr(),
                            );
                        } else {
                        };
                        (*ctx).color_index_map[i_0 as usize] = aom_memalign(
                            32 as usize,
                            (num_pix as usize).wrapping_mul(::core::mem::size_of::<u8>() as usize),
                        ) as *mut u8;
                        if ((*ctx).color_index_map[i_0 as usize]).is_null() {
                            if cfg!(debug_assertions) {
                                aom_internal_error(
                                    &raw mut error as *mut aom_internal_error_info,
                                    AOM_CODEC_MEM_ERROR,
                                    b"Failed to allocate ctx->color_index_map[i] at %s:%d\0"
                                        as *const u8
                                        as *const core::ffi::c_char,
                                    b"upstream/aom/av1/encoder/context_tree.c\0" as *const u8
                                        as *const core::ffi::c_char,
                                    105,
                                );
                            } else {
                                aom_internal_error(
                                    &raw mut error as *mut aom_internal_error_info,
                                    AOM_CODEC_MEM_ERROR,
                                    b"Failed to allocate ctx->color_index_map[i]\0" as *const u8
                                        as *const core::ffi::c_char,
                                );
                            }
                        }
                    } else {
                        (*ctx).color_index_map[i_0 as usize] = 0 as *mut u8;
                    }
                    i_0 += 1;
                }
            }
            av1_invalid_rd_stats(&raw mut (*ctx).rd_stats);
            return ctx;
        }) {
            Some(value) => return value,
            None => {
                av1_free_pmc(ctx, av1_num_planes(cm));
                return 0 as *mut PICK_MODE_CONTEXT;
            }
        }
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_reset_pmc")]
pub unsafe extern "C-unwind" fn av1_reset_pmc(ctx: *mut PICK_MODE_CONTEXT) {
    memset(
        (*ctx).tx_type_map as *mut core::ffi::c_void,
        0,
        ((*ctx).num_4x4_blk as usize).wrapping_mul(::core::mem::size_of::<u8>() as usize),
    );
    av1_invalid_rd_stats(&raw mut (*ctx).rd_stats);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_free_pmc")]
pub unsafe extern "C-unwind" fn av1_free_pmc(ctx: *mut PICK_MODE_CONTEXT, num_planes: i32) {
    if ctx.is_null() {
        return;
    }
    aom_free((*ctx).tx_type_map as *mut core::ffi::c_void);
    let mut i: i32 = 0;
    while i < num_planes {
        (*ctx).coeff[i as usize] = 0 as *mut tran_low_t;
        (*ctx).qcoeff[i as usize] = 0 as *mut tran_low_t;
        (*ctx).dqcoeff[i as usize] = 0 as *mut tran_low_t;
        aom_free((*ctx).eobs[i as usize] as *mut core::ffi::c_void);
        (*ctx).eobs[i as usize] = 0 as *mut u16;
        aom_free((*ctx).txb_entropy_ctx[i as usize] as *mut core::ffi::c_void);
        (*ctx).txb_entropy_ctx[i as usize] = 0 as *mut u8;
        i += 1;
    }
    let mut i_0: i32 = 0;
    while i_0 < 2 {
        if !((*ctx).color_index_map[i_0 as usize]).is_null() {
            aom_free((*ctx).color_index_map[i_0 as usize] as *mut core::ffi::c_void);
            (*ctx).color_index_map[i_0 as usize] = 0 as *mut u8;
        }
        i_0 += 1;
    }
    aom_free(ctx as *mut core::ffi::c_void);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_alloc_pc_tree_node"
)]
pub unsafe extern "C-unwind" fn av1_alloc_pc_tree_node(bsize: BLOCK_SIZE) -> *mut PC_TREE {
    let pc_tree: *mut PC_TREE =
        aom_calloc(1 as usize, ::core::mem::size_of::<PC_TREE>() as usize) as *mut PC_TREE;
    if pc_tree.is_null() {
        return 0 as *mut PC_TREE;
    }
    (*pc_tree).partitioning = PARTITION_NONE as i32 as PARTITION_TYPE;
    (*pc_tree).block_size = bsize;
    return pc_tree;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_free_pc_tree_recursive"
)]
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
    if partition_search_type as i32 == VAR_BASED_PARTITION as i32
        && keep_best == 0
        && keep_none == 0
    {
        av1_free_pmc((*pc_tree).none, num_planes);
        (*pc_tree).none = 0 as *mut PICK_MODE_CONTEXT;
        let mut i: i32 = 0;
        while i < 2 {
            av1_free_pmc((*pc_tree).horizontal[i as usize], num_planes);
            (*pc_tree).horizontal[i as usize] = 0 as *mut PICK_MODE_CONTEXT;
            av1_free_pmc((*pc_tree).vertical[i as usize], num_planes);
            (*pc_tree).vertical[i as usize] = 0 as *mut PICK_MODE_CONTEXT;
            i += 1;
        }
        #[cfg(debug_assertions)]
        {
            let mut i_0: i32 = 0;
            while i_0 < 3 {
                if cfg!(debug_assertions) as i32 != 0
                    && !((*pc_tree).horizontala[i_0 as usize]).is_null()
                {
                    crate::platform::ferrisma_assert_fail(
                        b"pc_tree->horizontala[i] == NULL\0" as *const u8
                            as *const core::ffi::c_char,
                        b"upstream/aom/av1/encoder/context_tree.c\0" as *const u8
                            as *const core::ffi::c_char,
                        180 as u32,
                        (::core::mem::transmute::<[u8; 27], [core::ffi::c_char; 27]>(
                            *b"av1_free_pc_tree_recursive\0",
                        ))
                        .as_ptr(),
                    );
                } else {
                };
                if cfg!(debug_assertions) as i32 != 0
                    && !((*pc_tree).horizontalb[i_0 as usize]).is_null()
                {
                    crate::platform::ferrisma_assert_fail(
                        b"pc_tree->horizontalb[i] == NULL\0" as *const u8
                            as *const core::ffi::c_char,
                        b"upstream/aom/av1/encoder/context_tree.c\0" as *const u8
                            as *const core::ffi::c_char,
                        181 as u32,
                        (::core::mem::transmute::<[u8; 27], [core::ffi::c_char; 27]>(
                            *b"av1_free_pc_tree_recursive\0",
                        ))
                        .as_ptr(),
                    );
                } else {
                };
                if cfg!(debug_assertions) as i32 != 0
                    && !((*pc_tree).verticala[i_0 as usize]).is_null()
                {
                    crate::platform::ferrisma_assert_fail(
                        b"pc_tree->verticala[i] == NULL\0" as *const u8 as *const core::ffi::c_char,
                        b"upstream/aom/av1/encoder/context_tree.c\0" as *const u8
                            as *const core::ffi::c_char,
                        182 as u32,
                        (::core::mem::transmute::<[u8; 27], [core::ffi::c_char; 27]>(
                            *b"av1_free_pc_tree_recursive\0",
                        ))
                        .as_ptr(),
                    );
                } else {
                };
                if cfg!(debug_assertions) as i32 != 0
                    && !((*pc_tree).verticalb[i_0 as usize]).is_null()
                {
                    crate::platform::ferrisma_assert_fail(
                        b"pc_tree->verticalb[i] == NULL\0" as *const u8 as *const core::ffi::c_char,
                        b"upstream/aom/av1/encoder/context_tree.c\0" as *const u8
                            as *const core::ffi::c_char,
                        183 as u32,
                        (::core::mem::transmute::<[u8; 27], [core::ffi::c_char; 27]>(
                            *b"av1_free_pc_tree_recursive\0",
                        ))
                        .as_ptr(),
                    );
                } else {
                };
                i_0 += 1;
            }
            let mut i_1: i32 = 0;
            while i_1 < 4 {
                if cfg!(debug_assertions) as i32 != 0
                    && !((*pc_tree).horizontal4[i_1 as usize]).is_null()
                {
                    crate::platform::ferrisma_assert_fail(
                        b"pc_tree->horizontal4[i] == NULL\0" as *const u8
                            as *const core::ffi::c_char,
                        b"upstream/aom/av1/encoder/context_tree.c\0" as *const u8
                            as *const core::ffi::c_char,
                        186 as u32,
                        (::core::mem::transmute::<[u8; 27], [core::ffi::c_char; 27]>(
                            *b"av1_free_pc_tree_recursive\0",
                        ))
                        .as_ptr(),
                    );
                } else {
                };
                if cfg!(debug_assertions) as i32 != 0
                    && !((*pc_tree).vertical4[i_1 as usize]).is_null()
                {
                    crate::platform::ferrisma_assert_fail(
                        b"pc_tree->vertical4[i] == NULL\0" as *const u8 as *const core::ffi::c_char,
                        b"upstream/aom/av1/encoder/context_tree.c\0" as *const u8
                            as *const core::ffi::c_char,
                        187 as u32,
                        (::core::mem::transmute::<[u8; 27], [core::ffi::c_char; 27]>(
                            *b"av1_free_pc_tree_recursive\0",
                        ))
                        .as_ptr(),
                    );
                } else {
                };
                i_1 += 1;
            }
        }
        let mut i_2: i32 = 0;
        while i_2 < 4 {
            if !((*pc_tree).split[i_2 as usize]).is_null() {
                av1_free_pc_tree_recursive(
                    (*pc_tree).split[i_2 as usize],
                    num_planes,
                    0,
                    0,
                    partition_search_type,
                );
                (*pc_tree).split[i_2 as usize] = 0 as *mut PC_TREE;
            }
            i_2 += 1;
        }
        aom_free(pc_tree as *mut core::ffi::c_void);
        return;
    }
    let partition: PARTITION_TYPE = (*pc_tree).partitioning;
    if keep_none == 0 && (keep_best == 0 || partition as i32 != PARTITION_NONE as i32) {
        av1_free_pmc((*pc_tree).none, num_planes);
        (*pc_tree).none = 0 as *mut PICK_MODE_CONTEXT;
    }
    let mut i_3: i32 = 0;
    while i_3 < 2 {
        if keep_best == 0 || partition as i32 != PARTITION_HORZ as i32 {
            av1_free_pmc((*pc_tree).horizontal[i_3 as usize], num_planes);
            (*pc_tree).horizontal[i_3 as usize] = 0 as *mut PICK_MODE_CONTEXT;
        }
        if keep_best == 0 || partition as i32 != PARTITION_VERT as i32 {
            av1_free_pmc((*pc_tree).vertical[i_3 as usize], num_planes);
            (*pc_tree).vertical[i_3 as usize] = 0 as *mut PICK_MODE_CONTEXT;
        }
        i_3 += 1;
    }
    let mut i_4: i32 = 0;
    while i_4 < 3 {
        if keep_best == 0 || partition as i32 != PARTITION_HORZ_A as i32 {
            av1_free_pmc((*pc_tree).horizontala[i_4 as usize], num_planes);
            (*pc_tree).horizontala[i_4 as usize] = 0 as *mut PICK_MODE_CONTEXT;
        }
        if keep_best == 0 || partition as i32 != PARTITION_HORZ_B as i32 {
            av1_free_pmc((*pc_tree).horizontalb[i_4 as usize], num_planes);
            (*pc_tree).horizontalb[i_4 as usize] = 0 as *mut PICK_MODE_CONTEXT;
        }
        if keep_best == 0 || partition as i32 != PARTITION_VERT_A as i32 {
            av1_free_pmc((*pc_tree).verticala[i_4 as usize], num_planes);
            (*pc_tree).verticala[i_4 as usize] = 0 as *mut PICK_MODE_CONTEXT;
        }
        if keep_best == 0 || partition as i32 != PARTITION_VERT_B as i32 {
            av1_free_pmc((*pc_tree).verticalb[i_4 as usize], num_planes);
            (*pc_tree).verticalb[i_4 as usize] = 0 as *mut PICK_MODE_CONTEXT;
        }
        i_4 += 1;
    }
    let mut i_5: i32 = 0;
    while i_5 < 4 {
        if keep_best == 0 || partition as i32 != PARTITION_HORZ_4 as i32 {
            av1_free_pmc((*pc_tree).horizontal4[i_5 as usize], num_planes);
            (*pc_tree).horizontal4[i_5 as usize] = 0 as *mut PICK_MODE_CONTEXT;
        }
        if keep_best == 0 || partition as i32 != PARTITION_VERT_4 as i32 {
            av1_free_pmc((*pc_tree).vertical4[i_5 as usize], num_planes);
            (*pc_tree).vertical4[i_5 as usize] = 0 as *mut PICK_MODE_CONTEXT;
        }
        i_5 += 1;
    }
    if keep_best == 0 || partition as i32 != PARTITION_SPLIT as i32 {
        let mut i_6: i32 = 0;
        while i_6 < 4 {
            if !((*pc_tree).split[i_6 as usize]).is_null() {
                av1_free_pc_tree_recursive(
                    (*pc_tree).split[i_6 as usize],
                    num_planes,
                    0,
                    0,
                    partition_search_type,
                );
                (*pc_tree).split[i_6 as usize] = 0 as *mut PC_TREE;
            }
            i_6 += 1;
        }
    }
    if keep_best == 0 && keep_none == 0 {
        aom_free(pc_tree as *mut core::ffi::c_void);
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_setup_sms_tree")]
pub unsafe extern "C-unwind" fn av1_setup_sms_tree(cpi: *mut AV1_COMP, td: *mut ThreadData) -> i32 {
    if (*cpi).oxcf.kf_cfg.key_freq_max == 0 {
        return 0;
    }
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let stat_generation_stage: i32 = is_stat_generation_stage(cpi) as i32;
    let is_sb_size_128: i32 = ((*(*cm).seq_params).sb_size as i32 == BLOCK_128X128 as i32) as i32;
    let tree_nodes: i32 = av1_get_pc_tree_nodes(is_sb_size_128, stat_generation_stage) as i32;
    let mut sms_tree_index: i32 = 0;
    let mut this_sms: *mut SIMPLE_MOTION_DATA_TREE = 0 as *mut SIMPLE_MOTION_DATA_TREE;
    let mut square_index: i32 = 1;
    let mut nodes: i32 = 0;
    aom_free((*td).sms_tree as *mut core::ffi::c_void);
    (*td).sms_tree = aom_calloc(
        tree_nodes as usize,
        ::core::mem::size_of::<SIMPLE_MOTION_DATA_TREE>() as usize,
    ) as *mut SIMPLE_MOTION_DATA_TREE;
    if ((*td).sms_tree).is_null() {
        return -1;
    }
    this_sms = &raw mut *((*td).sms_tree).offset(0) as *mut SIMPLE_MOTION_DATA_TREE;
    if stat_generation_stage == 0 {
        let leaf_factor: i32 = if is_sb_size_128 != 0 { 4 } else { 1 };
        let leaf_nodes: i32 = 256 * leaf_factor;
        sms_tree_index = 0;
        while sms_tree_index < leaf_nodes {
            let tree: *mut SIMPLE_MOTION_DATA_TREE = &raw mut *((*td).sms_tree)
                .offset(sms_tree_index as isize)
                as *mut SIMPLE_MOTION_DATA_TREE;
            (*tree).block_size = square[0];
            sms_tree_index += 1;
        }
        nodes = leaf_nodes >> 2;
        while nodes > 0 {
            let mut i: i32 = 0;
            while i < nodes {
                let tree_0: *mut SIMPLE_MOTION_DATA_TREE = &raw mut *((*td).sms_tree)
                    .offset(sms_tree_index as isize)
                    as *mut SIMPLE_MOTION_DATA_TREE;
                (*tree_0).block_size = square[square_index as usize];
                let mut j: i32 = 0;
                while j < 4 {
                    let fresh0 = this_sms;
                    this_sms = this_sms.offset(1);
                    (*tree_0).split[j as usize] = fresh0 as *mut SIMPLE_MOTION_DATA_TREE;
                    j += 1;
                }
                sms_tree_index += 1;
                i += 1;
            }
            square_index += 1;
            nodes >>= 2;
        }
    } else {
        let tree_1: *mut SIMPLE_MOTION_DATA_TREE = &raw mut *((*td).sms_tree)
            .offset(sms_tree_index as isize)
            as *mut SIMPLE_MOTION_DATA_TREE;
        square_index = 2;
        (*tree_1).block_size = square[square_index as usize];
    }
    (*td).sms_root = &raw mut *((*td).sms_tree).offset((tree_nodes - 1) as isize)
        as *mut SIMPLE_MOTION_DATA_TREE;
    return 0;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_free_sms_tree")]
pub unsafe extern "C-unwind" fn av1_free_sms_tree(td: *mut ThreadData) {
    aom_free((*td).sms_tree as *mut core::ffi::c_void);
    (*td).sms_tree = 0 as *mut SIMPLE_MOTION_DATA_TREE;
}
