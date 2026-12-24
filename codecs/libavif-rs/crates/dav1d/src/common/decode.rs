/*
 * Copyright © 2018-2021, VideoLAN and dav1d authors
 * Copyright © 2018, Two Orioles, LLC
 * All rights reserved.
 *
 * Redistribution and use in source and binary forms, with or without
 * modification, are permitted provided that the following conditions are met:
 *
 * 1. Redistributions of source code must retain the above copyright notice, this
 *    list of conditions and the following disclaimer.
 *
 * 2. Redistributions in binary form must reproduce the above copyright notice,
 *    this list of conditions and the following disclaimer in the documentation
 *    and/or other materials provided with the distribution.
 *
 * THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS" AND
 * ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE IMPLIED
 * WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
 * DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT OWNER OR CONTRIBUTORS BE LIABLE FOR
 * ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES
 * (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES;
 * LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND
 * ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT
 * (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE OF THIS
 * SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
 */

// Mechanically translated from upstream/dav1d/src/decode.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::b16::cdef_tmpl::dav1d_cdef_dsp_init_16bpc;
use crate::b16::filmgrain_tmpl::dav1d_film_grain_dsp_init_16bpc;
use crate::b16::ipred_tmpl::dav1d_intra_pred_dsp_init_16bpc;
use crate::b16::itx_tmpl::dav1d_itx_dsp_init_16bpc;
use crate::b16::loopfilter_tmpl::dav1d_loop_filter_dsp_init_16bpc;
use crate::b16::looprestoration_tmpl::dav1d_loop_restoration_dsp_init_16bpc;
use crate::b16::mc_tmpl::dav1d_mc_dsp_init_16bpc;
use crate::b16::recon_tmpl::{
    dav1d_backup_ipred_edge_16bpc, dav1d_copy_pal_block_uv_16bpc, dav1d_copy_pal_block_y_16bpc,
    dav1d_filter_sbrow_16bpc, dav1d_filter_sbrow_cdef_16bpc, dav1d_filter_sbrow_deblock_cols_16bpc,
    dav1d_filter_sbrow_deblock_rows_16bpc, dav1d_filter_sbrow_lr_16bpc,
    dav1d_filter_sbrow_resize_16bpc, dav1d_read_coef_blocks_16bpc, dav1d_read_pal_plane_16bpc,
    dav1d_read_pal_uv_16bpc, dav1d_recon_b_inter_16bpc, dav1d_recon_b_intra_16bpc,
};
use crate::b8::cdef_tmpl::dav1d_cdef_dsp_init_8bpc;
use crate::b8::filmgrain_tmpl::dav1d_film_grain_dsp_init_8bpc;
use crate::b8::ipred_tmpl::dav1d_intra_pred_dsp_init_8bpc;
use crate::b8::itx_tmpl::dav1d_itx_dsp_init_8bpc;
use crate::b8::loopfilter_tmpl::dav1d_loop_filter_dsp_init_8bpc;
use crate::b8::looprestoration_tmpl::dav1d_loop_restoration_dsp_init_8bpc;
use crate::b8::mc_tmpl::dav1d_mc_dsp_init_8bpc;
use crate::b8::recon_tmpl::{
    dav1d_backup_ipred_edge_8bpc, dav1d_copy_pal_block_uv_8bpc, dav1d_copy_pal_block_y_8bpc,
    dav1d_filter_sbrow_8bpc, dav1d_filter_sbrow_cdef_8bpc, dav1d_filter_sbrow_deblock_cols_8bpc,
    dav1d_filter_sbrow_deblock_rows_8bpc, dav1d_filter_sbrow_lr_8bpc,
    dav1d_filter_sbrow_resize_8bpc, dav1d_read_coef_blocks_8bpc, dav1d_read_pal_plane_8bpc,
    dav1d_read_pal_uv_8bpc, dav1d_recon_b_inter_8bpc, dav1d_recon_b_intra_8bpc,
};
use crate::common::cdf::{
    dav1d_cdf_thread_alloc, dav1d_cdf_thread_copy, dav1d_cdf_thread_init_static,
    dav1d_cdf_thread_ref, dav1d_cdf_thread_unref, dav1d_cdf_thread_update,
};
use crate::common::ctx::dav1d_memset_pow2;
use crate::common::data::{dav1d_data_props_copy, dav1d_data_unref_internal};
use crate::common::dequant_tables::dav1d_dq_tbl;
use crate::common::intra_edge::dav1d_intra_edge_tree;
use crate::common::lf_mask::{
    dav1d_calc_eih, dav1d_calc_lf_values, dav1d_create_lf_mask_inter, dav1d_create_lf_mask_intra,
};
use crate::common::log::dav1d_log;
use crate::common::msac::{dav1d_msac_decode_subexp, dav1d_msac_init};
use crate::common::picture::{
    dav1d_picture_alloc_copy, dav1d_picture_get_event_flags, dav1d_picture_ref,
    dav1d_picture_unref_internal, dav1d_thread_picture_alloc, dav1d_thread_picture_ref,
    dav1d_thread_picture_unref,
};
use crate::common::qm::dav1d_qm_tbl;
use crate::common::r#ref::{dav1d_ref_create_using_pool, dav1d_ref_dec};
use crate::common::refmvs::{
    dav1d_refmvs_find, dav1d_refmvs_init_frame, dav1d_refmvs_tile_sbrow_init,
};
use crate::common::tables::{
    dav1d_al_part_ctx, dav1d_block_dimensions, dav1d_block_sizes, dav1d_comp_inter_pred_modes,
    dav1d_filter_2d, dav1d_filter_dir, dav1d_intra_mode_context, dav1d_max_txfm_size_for_bs,
    dav1d_partition_type_count, dav1d_sgr_params, dav1d_txfm_dimensions, dav1d_wedge_ctx_lut,
    dav1d_ymode_size_context,
};
use crate::common::thread_task::{dav1d_task_create_tile_sbrow, dav1d_task_frame_init};
use crate::common::warpmv::{dav1d_find_affine_int, dav1d_get_shear_params, dav1d_set_affine_mv2d};
use crate::types::*;
use libc::{free, malloc, memcpy, memset, printf};

use crate::platform::{
    pthread_cond_signal, pthread_cond_wait, pthread_mutex_lock, pthread_mutex_unlock,
};
extern "C" {
    fn abs(_: i32) -> i32;
    fn llabs(_: i64) -> i64;
}
#[inline]
unsafe extern "C" fn ctz(mask: u32) -> i32 {
    return mask.trailing_zeros() as i32;
}
#[inline]
unsafe extern "C" fn clz(mask: u32) -> i32 {
    return mask.leading_zeros() as i32;
}
#[inline]
unsafe extern "C" fn imax(a: i32, b: i32) -> i32 {
    return if a > b { a } else { b };
}
#[inline]
unsafe extern "C" fn imin(a: i32, b: i32) -> i32 {
    return if a < b { a } else { b };
}
#[inline]
unsafe extern "C" fn iclip(v: i32, min: i32, max: i32) -> i32 {
    return if v < min {
        min
    } else if v > max {
        max
    } else {
        v
    };
}
#[inline]
unsafe extern "C" fn iclip_u8(v: i32) -> i32 {
    return iclip(v, 0, 255);
}
#[inline]
unsafe extern "C" fn apply_sign(v: i32, s: i32) -> i32 {
    return if s < 0 { -v } else { v };
}
#[inline]
unsafe extern "C" fn apply_sign64(v: i32, s: i64) -> i32 {
    return if s < 0 as i64 { -v } else { v };
}
#[inline]
unsafe extern "C" fn ulog2(v: u32) -> i32 {
    return 31 ^ clz(v);
}
#[inline]
unsafe extern "C" fn dav1d_alloc_aligned_internal(
    sz: usize,
    align: usize,
) -> *mut core::ffi::c_void {
    if (align & align.wrapping_sub(1 as usize) != 0) as i32 as core::ffi::c_long != 0 {
        crate::platform::assertion(
            (::core::mem::transmute::<[u8; 29], [core::ffi::c_char; 29]>(
                *b"dav1d_alloc_aligned_internal\0",
            ))
            .as_ptr(),
            b"mem.h\0" as *const u8 as *const core::ffi::c_char,
            90,
            b"!(align & (align - 1))\0" as *const u8 as *const core::ffi::c_char,
        );
    } else {
    };
    return crate::platform::alloc_aligned(sz, align);
}
#[inline]
unsafe extern "C" fn dav1d_free_aligned_internal(mut ptr: *mut core::ffi::c_void) {
    crate::platform::free_aligned(ptr);
}
#[inline]
unsafe extern "C" fn dav1d_freep_aligned(mut ptr: *mut core::ffi::c_void) {
    let mut mem: *mut *mut core::ffi::c_void = ptr as *mut *mut core::ffi::c_void;
    if !(*mem).is_null() {
        dav1d_free_aligned_internal(*mem);
        *mem = core::ptr::null_mut::<core::ffi::c_void>();
    }
}
#[inline]
unsafe extern "C" fn dav1d_ref_inc(ref_0: *mut Dav1dRef) {
    crate::platform::atomic_xadd_relaxed(&raw mut (*ref_0).ref_cnt, 1);
}
static cfl_allowed_mask: u32 = (1 << BS_32x32 as i32
    | 1 << BS_32x16 as i32
    | 1 << BS_32x8 as i32
    | 1 << BS_16x32 as i32
    | 1 << BS_16x16 as i32
    | 1 << BS_16x8 as i32
    | 1 << BS_16x4 as i32
    | 1 << BS_8x32 as i32
    | 1 << BS_8x16 as i32
    | 1 << BS_8x8 as i32
    | 1 << BS_8x4 as i32
    | 1 << BS_4x16 as i32
    | 1 << BS_4x8 as i32
    | 1 << BS_4x4 as i32) as u32;
static wedge_allowed_mask: u32 = (1 << BS_32x32 as i32
    | 1 << BS_32x16 as i32
    | 1 << BS_32x8 as i32
    | 1 << BS_16x32 as i32
    | 1 << BS_16x16 as i32
    | 1 << BS_16x8 as i32
    | 1 << BS_8x32 as i32
    | 1 << BS_8x16 as i32
    | 1 << BS_8x8 as i32) as u32;
static interintra_allowed_mask: u32 = (1 << BS_32x32 as i32
    | 1 << BS_32x16 as i32
    | 1 << BS_16x32 as i32
    | 1 << BS_16x16 as i32
    | 1 << BS_16x8 as i32
    | 1 << BS_8x16 as i32
    | 1 << BS_8x8 as i32) as u32;
#[inline]
unsafe extern "C" fn dav1d_refmvs_save_tmvs(
    dsp: *const Dav1dRefmvsDSPContext,
    rt: *const refmvs_tile,
    col_start8: i32,
    mut col_end8: i32,
    row_start8: i32,
    mut row_end8: i32,
) {
    let rf: *const refmvs_frame = (*rt).rf;
    if !(row_start8 >= 0) as i32 as core::ffi::c_long != 0 {
        crate::platform::assertion(
            (::core::mem::transmute::<[u8; 23], [core::ffi::c_char; 23]>(
                *b"dav1d_refmvs_save_tmvs\0",
            ))
            .as_ptr(),
            b"refmvs.h\0" as *const u8 as *const core::ffi::c_char,
            148,
            b"row_start8 >= 0\0" as *const u8 as *const core::ffi::c_char,
        );
    } else {
    };
    if !((row_end8 - row_start8) as u32 <= 16 as u32) as i32 as core::ffi::c_long != 0 {
        crate::platform::assertion(
            (::core::mem::transmute::<[u8; 23], [core::ffi::c_char; 23]>(
                *b"dav1d_refmvs_save_tmvs\0",
            ))
            .as_ptr(),
            b"refmvs.h\0" as *const u8 as *const core::ffi::c_char,
            149,
            b"(unsigned) (row_end8 - row_start8) <= 16U\0" as *const u8 as *const core::ffi::c_char,
        );
    } else {
    };
    row_end8 = imin(row_end8, (*rf).ih8);
    col_end8 = imin(col_end8, (*rf).iw8);
    let stride: isize = (*rf).rp_stride;
    let ref_sign: *const u8 = ((*rf).mfmv_sign).as_ptr();
    let mut rp: *mut refmvs_temporal_block = &raw mut *((*rf).rp)
        .offset((row_start8 as isize * stride) as isize)
        as *mut refmvs_temporal_block;
    ((*dsp).save_tmvs).expect("non-null function pointer")(
        rp,
        stride,
        ((*rt).r).as_ptr().offset(6),
        ref_sign,
        col_end8,
        row_end8,
        col_start8,
        row_start8,
    );
}
#[inline]
unsafe extern "C" fn get_intra_ctx(
    a: *const BlockContext,
    l: *const BlockContext,
    yb4: i32,
    xb4: i32,
    have_top: i32,
    have_left: i32,
) -> i32 {
    if have_left != 0 {
        if have_top != 0 {
            let ctx: i32 = (*l).intra[yb4 as usize] as i32 + (*a).intra[xb4 as usize] as i32;
            return ctx + (ctx == 2) as i32;
        } else {
            return (*l).intra[yb4 as usize] as i32 * 2;
        }
    } else {
        return if have_top != 0 {
            (*a).intra[xb4 as usize] as i32 * 2
        } else {
            0
        };
    };
}
#[inline]
unsafe extern "C" fn get_tx_ctx(
    a: *const BlockContext,
    l: *const BlockContext,
    max_tx: *const TxfmInfo,
    yb4: i32,
    xb4: i32,
) -> i32 {
    return ((*l).tx_intra[yb4 as usize] as i32 >= (*max_tx).lh as i32) as i32
        + ((*a).tx_intra[xb4 as usize] as i32 >= (*max_tx).lw as i32) as i32;
}
#[inline]
unsafe extern "C" fn get_partition_ctx(
    a: *const BlockContext,
    l: *const BlockContext,
    bl: BlockLevel,
    yb8: i32,
    xb8: i32,
) -> i32 {
    return ((*a).partition[xb8 as usize] as i32 >> (4 as u32).wrapping_sub(bl as u32) & 1)
        + (((*l).partition[yb8 as usize] as i32 >> (4 as u32).wrapping_sub(bl as u32) & 1) << 1);
}
#[inline]
unsafe extern "C" fn gather_left_partition_prob(in_0: *const u16, bl: BlockLevel) -> u32 {
    let mut out: u32 = (*in_0.offset((PARTITION_H as i32 - 1) as isize) as i32
        - *in_0.offset(PARTITION_H as i32 as isize) as i32) as u32;
    out = out.wrapping_add(
        (*in_0.offset((PARTITION_SPLIT as i32 - 1) as isize) as i32
            - *in_0.offset(PARTITION_T_LEFT_SPLIT as i32 as isize) as i32) as u32,
    );
    if bl as u32 != BL_128X128 as i32 as u32 {
        out = out.wrapping_add(
            (*in_0.offset((PARTITION_H4 as i32 - 1) as isize) as i32
                - *in_0.offset(PARTITION_H4 as i32 as isize) as i32) as u32,
        );
    }
    return out;
}
#[inline]
unsafe extern "C" fn gather_top_partition_prob(in_0: *const u16, bl: BlockLevel) -> u32 {
    let mut out: u32 = (*in_0.offset((PARTITION_V as i32 - 1) as isize) as i32
        - *in_0.offset(PARTITION_T_TOP_SPLIT as i32 as isize) as i32) as u32;
    out = out.wrapping_add(*in_0.offset((PARTITION_T_LEFT_SPLIT as i32 - 1) as isize) as u32);
    if bl as u32 != BL_128X128 as i32 as u32 {
        out = out.wrapping_add(
            (*in_0.offset((PARTITION_V4 as i32 - 1) as isize) as i32
                - *in_0.offset(PARTITION_T_RIGHT_SPLIT as i32 as isize) as i32) as u32,
        );
    }
    return out;
}
#[inline]
unsafe extern "C" fn get_filter_ctx(
    a: *const BlockContext,
    l: *const BlockContext,
    comp: i32,
    dir: i32,
    ref_0: i32,
    yb4: i32,
    xb4: i32,
) -> i32 {
    let a_filter: i32 = if (*a).ref_0[0][xb4 as usize] as i32 == ref_0
        || (*a).ref_0[1][xb4 as usize] as i32 == ref_0
    {
        (*a).filter[dir as usize][xb4 as usize] as i32
    } else {
        DAV1D_N_SWITCHABLE_FILTERS as i32 as i32
    };
    let l_filter: i32 = if (*l).ref_0[0][yb4 as usize] as i32 == ref_0
        || (*l).ref_0[1][yb4 as usize] as i32 == ref_0
    {
        (*l).filter[dir as usize][yb4 as usize] as i32
    } else {
        DAV1D_N_SWITCHABLE_FILTERS as i32 as i32
    };
    if a_filter == l_filter {
        return comp * 4 + a_filter;
    } else if a_filter == DAV1D_N_SWITCHABLE_FILTERS as i32 {
        return comp * 4 + l_filter;
    } else if l_filter == DAV1D_N_SWITCHABLE_FILTERS as i32 {
        return comp * 4 + a_filter;
    } else {
        return comp * 4 + DAV1D_N_SWITCHABLE_FILTERS as i32;
    };
}
#[inline]
unsafe extern "C" fn get_comp_ctx(
    a: *const BlockContext,
    l: *const BlockContext,
    yb4: i32,
    xb4: i32,
    have_top: i32,
    have_left: i32,
) -> i32 {
    if have_top != 0 {
        if have_left != 0 {
            if (*a).comp_type[xb4 as usize] != 0 {
                if (*l).comp_type[yb4 as usize] != 0 {
                    return 4;
                } else {
                    return 2 + ((*l).ref_0[0][yb4 as usize] as u32 >= 4 as u32) as i32;
                }
            } else if (*l).comp_type[yb4 as usize] != 0 {
                return 2 + ((*a).ref_0[0][xb4 as usize] as u32 >= 4 as u32) as i32;
            } else {
                return ((*l).ref_0[0][yb4 as usize] as i32 >= 4) as i32
                    ^ ((*a).ref_0[0][xb4 as usize] as i32 >= 4) as i32;
            }
        } else {
            return if (*a).comp_type[xb4 as usize] as i32 != 0 {
                3
            } else {
                ((*a).ref_0[0][xb4 as usize] as i32 >= 4) as i32
            };
        }
    } else if have_left != 0 {
        return if (*l).comp_type[yb4 as usize] as i32 != 0 {
            3
        } else {
            ((*l).ref_0[0][yb4 as usize] as i32 >= 4) as i32
        };
    } else {
        return 1;
    };
}
#[inline]
unsafe extern "C" fn get_comp_dir_ctx(
    a: *const BlockContext,
    l: *const BlockContext,
    yb4: i32,
    xb4: i32,
    have_top: i32,
    have_left: i32,
) -> i32 {
    if have_top != 0 && have_left != 0 {
        let a_intra: i32 = (*a).intra[xb4 as usize] as i32;
        let l_intra: i32 = (*l).intra[yb4 as usize] as i32;
        if a_intra != 0 && l_intra != 0 {
            return 2;
        }
        if a_intra != 0 || l_intra != 0 {
            let edge: *const BlockContext = if a_intra != 0 { l } else { a };
            let off: i32 = if a_intra != 0 { yb4 } else { xb4 };
            if (*edge).comp_type[off as usize] as i32 == COMP_INTER_NONE as i32 {
                return 2;
            }
            return 1 + 2
                * ((((*edge).ref_0[0][off as usize] as i32) < 4) as i32
                    == (((*edge).ref_0[1][off as usize] as i32) < 4) as i32)
                    as i32;
        }
        let a_comp: i32 = ((*a).comp_type[xb4 as usize] as i32 != COMP_INTER_NONE as i32) as i32;
        let l_comp: i32 = ((*l).comp_type[yb4 as usize] as i32 != COMP_INTER_NONE as i32) as i32;
        let a_ref0: i32 = (*a).ref_0[0][xb4 as usize] as i32;
        let l_ref0: i32 = (*l).ref_0[0][yb4 as usize] as i32;
        if a_comp == 0 && l_comp == 0 {
            return 1 + 2 * ((a_ref0 >= 4) as i32 == (l_ref0 >= 4) as i32) as i32;
        } else if a_comp == 0 || l_comp == 0 {
            let edge_0: *const BlockContext = if a_comp != 0 { a } else { l };
            let off_0: i32 = if a_comp != 0 { xb4 } else { yb4 };
            if !((((*edge_0).ref_0[0][off_0 as usize] as i32) < 4) as i32
                == (((*edge_0).ref_0[1][off_0 as usize] as i32) < 4) as i32)
            {
                return 1;
            }
            return 3 + ((a_ref0 >= 4) as i32 == (l_ref0 >= 4) as i32) as i32;
        } else {
            let a_uni: i32 = ((((*a).ref_0[0][xb4 as usize] as i32) < 4) as i32
                == (((*a).ref_0[1][xb4 as usize] as i32) < 4) as i32)
                as i32;
            let l_uni: i32 = ((((*l).ref_0[0][yb4 as usize] as i32) < 4) as i32
                == (((*l).ref_0[1][yb4 as usize] as i32) < 4) as i32)
                as i32;
            if a_uni == 0 && l_uni == 0 {
                return 0;
            }
            if a_uni == 0 || l_uni == 0 {
                return 2;
            }
            return 3 + ((a_ref0 == 4) as i32 == (l_ref0 == 4) as i32) as i32;
        }
    } else if have_top != 0 || have_left != 0 {
        let edge_1: *const BlockContext = if have_left != 0 { l } else { a };
        let off_1: i32 = if have_left != 0 { yb4 } else { xb4 };
        if (*edge_1).intra[off_1 as usize] != 0 {
            return 2;
        }
        if (*edge_1).comp_type[off_1 as usize] as i32 == COMP_INTER_NONE as i32 {
            return 2;
        }
        return 4
            * ((((*edge_1).ref_0[0][off_1 as usize] as i32) < 4) as i32
                == (((*edge_1).ref_0[1][off_1 as usize] as i32) < 4) as i32) as i32;
    } else {
        return 2;
    };
}
#[inline]
unsafe extern "C" fn get_poc_diff(order_hint_n_bits: i32, poc0: i32, poc1: i32) -> i32 {
    if order_hint_n_bits == 0 {
        return 0;
    }
    let mask: i32 = 1 << order_hint_n_bits - 1;
    let diff: i32 = poc0 - poc1;
    return (diff & mask - 1) - (diff & mask);
}
#[inline]
unsafe extern "C" fn get_jnt_comp_ctx(
    order_hint_n_bits: i32,
    poc: i32,
    ref0poc: i32,
    ref1poc: i32,
    a: *const BlockContext,
    l: *const BlockContext,
    yb4: i32,
    xb4: i32,
) -> i32 {
    let d0: i32 = abs(get_poc_diff(order_hint_n_bits, ref0poc, poc)) as i32;
    let d1: i32 = abs(get_poc_diff(order_hint_n_bits, poc, ref1poc)) as i32;
    let offset: i32 = (d0 == d1) as i32;
    let a_ctx: i32 = ((*a).comp_type[xb4 as usize] as i32 >= COMP_INTER_AVG as i32
        || (*a).ref_0[0][xb4 as usize] as i32 == 6) as i32;
    let l_ctx: i32 = ((*l).comp_type[yb4 as usize] as i32 >= COMP_INTER_AVG as i32
        || (*l).ref_0[0][yb4 as usize] as i32 == 6) as i32;
    return 3 * offset + a_ctx + l_ctx;
}
#[inline]
unsafe extern "C" fn get_mask_comp_ctx(
    a: *const BlockContext,
    l: *const BlockContext,
    yb4: i32,
    xb4: i32,
) -> i32 {
    let a_ctx: i32 = if (*a).comp_type[xb4 as usize] as i32 >= COMP_INTER_SEG as i32 {
        1
    } else if (*a).ref_0[0][xb4 as usize] as i32 == 6 {
        3
    } else {
        0
    };
    let l_ctx: i32 = if (*l).comp_type[yb4 as usize] as i32 >= COMP_INTER_SEG as i32 {
        1
    } else if (*l).ref_0[0][yb4 as usize] as i32 == 6 {
        3
    } else {
        0
    };
    return imin(a_ctx + l_ctx, 5);
}
#[inline]
unsafe extern "C" fn av1_get_ref_ctx(
    a: *const BlockContext,
    l: *const BlockContext,
    yb4: i32,
    xb4: i32,
    mut have_top: i32,
    mut have_left: i32,
) -> i32 {
    let mut cnt: [i32; 2] = [0; 2];
    if have_top != 0 && (*a).intra[xb4 as usize] == 0 {
        cnt[((*a).ref_0[0][xb4 as usize] as i32 >= 4) as i32 as usize] += 1;
        if (*a).comp_type[xb4 as usize] != 0 {
            cnt[((*a).ref_0[1][xb4 as usize] as i32 >= 4) as i32 as usize] += 1;
        }
    }
    if have_left != 0 && (*l).intra[yb4 as usize] == 0 {
        cnt[((*l).ref_0[0][yb4 as usize] as i32 >= 4) as i32 as usize] += 1;
        if (*l).comp_type[yb4 as usize] != 0 {
            cnt[((*l).ref_0[1][yb4 as usize] as i32 >= 4) as i32 as usize] += 1;
        }
    }
    return if cnt[0] == cnt[1] {
        1
    } else if cnt[0] < cnt[1] {
        0
    } else {
        2
    };
}
#[inline]
unsafe extern "C" fn av1_get_fwd_ref_ctx(
    a: *const BlockContext,
    l: *const BlockContext,
    yb4: i32,
    xb4: i32,
    have_top: i32,
    have_left: i32,
) -> i32 {
    let mut cnt: [i32; 4] = [0; 4];
    if have_top != 0 && (*a).intra[xb4 as usize] == 0 {
        if ((*a).ref_0[0][xb4 as usize] as i32) < 4 {
            cnt[(*a).ref_0[0][xb4 as usize] as usize] += 1;
        }
        if (*a).comp_type[xb4 as usize] as i32 != 0 && ((*a).ref_0[1][xb4 as usize] as i32) < 4 {
            cnt[(*a).ref_0[1][xb4 as usize] as usize] += 1;
        }
    }
    if have_left != 0 && (*l).intra[yb4 as usize] == 0 {
        if ((*l).ref_0[0][yb4 as usize] as i32) < 4 {
            cnt[(*l).ref_0[0][yb4 as usize] as usize] += 1;
        }
        if (*l).comp_type[yb4 as usize] as i32 != 0 && ((*l).ref_0[1][yb4 as usize] as i32) < 4 {
            cnt[(*l).ref_0[1][yb4 as usize] as usize] += 1;
        }
    }
    cnt[0] += cnt[1];
    cnt[2] += cnt[3];
    return if cnt[0] == cnt[2] {
        1
    } else if cnt[0] < cnt[2] {
        0
    } else {
        2
    };
}
#[inline]
unsafe extern "C" fn av1_get_fwd_ref_1_ctx(
    a: *const BlockContext,
    l: *const BlockContext,
    yb4: i32,
    xb4: i32,
    have_top: i32,
    have_left: i32,
) -> i32 {
    let mut cnt: [i32; 2] = [0; 2];
    if have_top != 0 && (*a).intra[xb4 as usize] == 0 {
        if ((*a).ref_0[0][xb4 as usize] as i32) < 2 {
            cnt[(*a).ref_0[0][xb4 as usize] as usize] += 1;
        }
        if (*a).comp_type[xb4 as usize] as i32 != 0 && ((*a).ref_0[1][xb4 as usize] as i32) < 2 {
            cnt[(*a).ref_0[1][xb4 as usize] as usize] += 1;
        }
    }
    if have_left != 0 && (*l).intra[yb4 as usize] == 0 {
        if ((*l).ref_0[0][yb4 as usize] as i32) < 2 {
            cnt[(*l).ref_0[0][yb4 as usize] as usize] += 1;
        }
        if (*l).comp_type[yb4 as usize] as i32 != 0 && ((*l).ref_0[1][yb4 as usize] as i32) < 2 {
            cnt[(*l).ref_0[1][yb4 as usize] as usize] += 1;
        }
    }
    return if cnt[0] == cnt[1] {
        1
    } else if cnt[0] < cnt[1] {
        0
    } else {
        2
    };
}
#[inline]
unsafe extern "C" fn av1_get_fwd_ref_2_ctx(
    a: *const BlockContext,
    l: *const BlockContext,
    yb4: i32,
    xb4: i32,
    have_top: i32,
    have_left: i32,
) -> i32 {
    let mut cnt: [i32; 2] = [0; 2];
    if have_top != 0 && (*a).intra[xb4 as usize] == 0 {
        if ((*a).ref_0[0][xb4 as usize] as u32 ^ 2 as u32) < 2 as u32 {
            cnt[((*a).ref_0[0][xb4 as usize] as i32 - 2) as usize] += 1;
        }
        if (*a).comp_type[xb4 as usize] as i32 != 0
            && ((*a).ref_0[1][xb4 as usize] as u32 ^ 2 as u32) < 2 as u32
        {
            cnt[((*a).ref_0[1][xb4 as usize] as i32 - 2) as usize] += 1;
        }
    }
    if have_left != 0 && (*l).intra[yb4 as usize] == 0 {
        if ((*l).ref_0[0][yb4 as usize] as u32 ^ 2 as u32) < 2 as u32 {
            cnt[((*l).ref_0[0][yb4 as usize] as i32 - 2) as usize] += 1;
        }
        if (*l).comp_type[yb4 as usize] as i32 != 0
            && ((*l).ref_0[1][yb4 as usize] as u32 ^ 2 as u32) < 2 as u32
        {
            cnt[((*l).ref_0[1][yb4 as usize] as i32 - 2) as usize] += 1;
        }
    }
    return if cnt[0] == cnt[1] {
        1
    } else if cnt[0] < cnt[1] {
        0
    } else {
        2
    };
}
#[inline]
unsafe extern "C" fn av1_get_bwd_ref_ctx(
    a: *const BlockContext,
    l: *const BlockContext,
    yb4: i32,
    xb4: i32,
    have_top: i32,
    have_left: i32,
) -> i32 {
    let mut cnt: [i32; 3] = [0; 3];
    if have_top != 0 && (*a).intra[xb4 as usize] == 0 {
        if (*a).ref_0[0][xb4 as usize] as i32 >= 4 {
            cnt[((*a).ref_0[0][xb4 as usize] as i32 - 4) as usize] += 1;
        }
        if (*a).comp_type[xb4 as usize] as i32 != 0 && (*a).ref_0[1][xb4 as usize] as i32 >= 4 {
            cnt[((*a).ref_0[1][xb4 as usize] as i32 - 4) as usize] += 1;
        }
    }
    if have_left != 0 && (*l).intra[yb4 as usize] == 0 {
        if (*l).ref_0[0][yb4 as usize] as i32 >= 4 {
            cnt[((*l).ref_0[0][yb4 as usize] as i32 - 4) as usize] += 1;
        }
        if (*l).comp_type[yb4 as usize] as i32 != 0 && (*l).ref_0[1][yb4 as usize] as i32 >= 4 {
            cnt[((*l).ref_0[1][yb4 as usize] as i32 - 4) as usize] += 1;
        }
    }
    cnt[1] += cnt[0];
    return if cnt[2] == cnt[1] {
        1
    } else if cnt[1] < cnt[2] {
        0
    } else {
        2
    };
}
#[inline]
unsafe extern "C" fn av1_get_bwd_ref_1_ctx(
    a: *const BlockContext,
    l: *const BlockContext,
    yb4: i32,
    xb4: i32,
    have_top: i32,
    have_left: i32,
) -> i32 {
    let mut cnt: [i32; 3] = [0; 3];
    if have_top != 0 && (*a).intra[xb4 as usize] == 0 {
        if (*a).ref_0[0][xb4 as usize] as i32 >= 4 {
            cnt[((*a).ref_0[0][xb4 as usize] as i32 - 4) as usize] += 1;
        }
        if (*a).comp_type[xb4 as usize] as i32 != 0 && (*a).ref_0[1][xb4 as usize] as i32 >= 4 {
            cnt[((*a).ref_0[1][xb4 as usize] as i32 - 4) as usize] += 1;
        }
    }
    if have_left != 0 && (*l).intra[yb4 as usize] == 0 {
        if (*l).ref_0[0][yb4 as usize] as i32 >= 4 {
            cnt[((*l).ref_0[0][yb4 as usize] as i32 - 4) as usize] += 1;
        }
        if (*l).comp_type[yb4 as usize] as i32 != 0 && (*l).ref_0[1][yb4 as usize] as i32 >= 4 {
            cnt[((*l).ref_0[1][yb4 as usize] as i32 - 4) as usize] += 1;
        }
    }
    return if cnt[0] == cnt[1] {
        1
    } else if cnt[0] < cnt[1] {
        0
    } else {
        2
    };
}
#[inline]
unsafe extern "C" fn av1_get_uni_p1_ctx(
    a: *const BlockContext,
    l: *const BlockContext,
    yb4: i32,
    xb4: i32,
    have_top: i32,
    have_left: i32,
) -> i32 {
    let mut cnt: [i32; 3] = [0; 3];
    if have_top != 0 && (*a).intra[xb4 as usize] == 0 {
        if ((*a).ref_0[0][xb4 as usize] as u32).wrapping_sub(1 as u32) < 3 as u32 {
            cnt[((*a).ref_0[0][xb4 as usize] as i32 - 1) as usize] += 1;
        }
        if (*a).comp_type[xb4 as usize] as i32 != 0
            && ((*a).ref_0[1][xb4 as usize] as u32).wrapping_sub(1 as u32) < 3 as u32
        {
            cnt[((*a).ref_0[1][xb4 as usize] as i32 - 1) as usize] += 1;
        }
    }
    if have_left != 0 && (*l).intra[yb4 as usize] == 0 {
        if ((*l).ref_0[0][yb4 as usize] as u32).wrapping_sub(1 as u32) < 3 as u32 {
            cnt[((*l).ref_0[0][yb4 as usize] as i32 - 1) as usize] += 1;
        }
        if (*l).comp_type[yb4 as usize] as i32 != 0
            && ((*l).ref_0[1][yb4 as usize] as u32).wrapping_sub(1 as u32) < 3 as u32
        {
            cnt[((*l).ref_0[1][yb4 as usize] as i32 - 1) as usize] += 1;
        }
    }
    cnt[1] += cnt[2];
    return if cnt[0] == cnt[1] {
        1
    } else if cnt[0] < cnt[1] {
        0
    } else {
        2
    };
}
#[inline]
unsafe extern "C" fn get_drl_context(ref_mv_stack: *const refmvs_candidate, ref_idx: i32) -> i32 {
    if (*ref_mv_stack.offset(ref_idx as isize)).weight >= 640 {
        return ((*ref_mv_stack.offset((ref_idx + 1) as isize)).weight < 640) as i32;
    }
    return if (*ref_mv_stack.offset((ref_idx + 1) as isize)).weight < 640 {
        2
    } else {
        0
    };
}
#[inline]
unsafe extern "C" fn get_cur_frame_segid(
    by: i32,
    bx: i32,
    have_top: i32,
    have_left: i32,
    seg_ctx: *mut i32,
    mut cur_seg_map: *const u8,
    stride: isize,
) -> u32 {
    cur_seg_map = cur_seg_map.offset((bx as isize + by as isize * stride) as isize);
    if have_left != 0 && have_top != 0 {
        let l: i32 = *cur_seg_map.offset(-1 as isize) as i32;
        let a: i32 = *cur_seg_map.offset(-stride as isize) as i32;
        let al: i32 = *cur_seg_map.offset(-(stride + 1 as isize) as isize) as i32;
        if l == a && al == l {
            *seg_ctx = 2;
        } else if l == a || al == l || a == al {
            *seg_ctx = 1;
        } else {
            *seg_ctx = 0;
        }
        return (if a == al { a } else { l }) as u32;
    } else {
        *seg_ctx = 0;
        return (if have_left != 0 {
            *cur_seg_map.offset(-1 as isize) as i32
        } else if have_top != 0 {
            *cur_seg_map.offset(-stride as isize) as i32
        } else {
            0
        }) as u32;
    };
}
#[inline]
unsafe extern "C" fn fix_int_mv_precision(mv: *mut mv) {
    (*mv).c2rust_unnamed.x =
        (((*mv).c2rust_unnamed.x as i32 - ((*mv).c2rust_unnamed.x as i32 >> 15) + 3) as u32
            & !(7 as u32)) as i16;
    (*mv).c2rust_unnamed.y =
        (((*mv).c2rust_unnamed.y as i32 - ((*mv).c2rust_unnamed.y as i32 >> 15) + 3) as u32
            & !(7 as u32)) as i16;
}
#[inline]
unsafe extern "C" fn fix_mv_precision(hdr: *const Dav1dFrameHeader, mv: *mut mv) {
    if (*hdr).force_integer_mv != 0 {
        fix_int_mv_precision(mv);
    } else if (*hdr).hp == 0 {
        (*mv).c2rust_unnamed.x = (((*mv).c2rust_unnamed.x as i32
            - ((*mv).c2rust_unnamed.x as i32 >> 15)) as u32
            & !(1 as u32)) as i16;
        (*mv).c2rust_unnamed.y = (((*mv).c2rust_unnamed.y as i32
            - ((*mv).c2rust_unnamed.y as i32 >> 15)) as u32
            & !(1 as u32)) as i16;
    }
}
#[inline]
unsafe extern "C" fn get_gmv_2d(
    gmv: *const Dav1dWarpedMotionParams,
    bx4: i32,
    by4: i32,
    bw4: i32,
    bh4: i32,
    hdr: *const Dav1dFrameHeader,
) -> mv {
    match (*gmv).type_0 as u32 {
        2 => {
            if !((*gmv).matrix[5] == (*gmv).matrix[2]) as i32 as core::ffi::c_long != 0 {
                crate::platform::assertion(
                    (::core::mem::transmute::<[u8; 11], [core::ffi::c_char; 11]>(*b"get_gmv_2d\0"))
                        .as_ptr(),
                    b"env.h\0" as *const u8 as *const core::ffi::c_char,
                    485,
                    b"gmv->matrix[5] == gmv->matrix[2]\0" as *const u8 as *const core::ffi::c_char,
                );
            } else {
            };
            if !((*gmv).matrix[4] == -(*gmv).matrix[3]) as i32 as core::ffi::c_long != 0 {
                crate::platform::assertion(
                    (::core::mem::transmute::<[u8; 11], [core::ffi::c_char; 11]>(*b"get_gmv_2d\0"))
                        .as_ptr(),
                    b"env.h\0" as *const u8 as *const core::ffi::c_char,
                    486,
                    b"gmv->matrix[4] == -gmv->matrix[3]\0" as *const u8 as *const core::ffi::c_char,
                );
            } else {
            };
        }
        1 => {
            let mut res_0: mv = mv {
                c2rust_unnamed: {
                    let mut init = mv_yx {
                        y: ((*gmv).matrix[0] >> 13) as i16,
                        x: ((*gmv).matrix[1] >> 13) as i16,
                    };
                    init
                },
            };
            if (*hdr).force_integer_mv != 0 {
                fix_int_mv_precision(&raw mut res_0);
            }
            return res_0;
        }
        0 => {
            return mv {
                c2rust_unnamed: {
                    let mut init = mv_yx {
                        y: 0 as i16,
                        x: 0 as i16,
                    };
                    init
                },
            };
        }
        3 | _ => {}
    }
    let x: i32 = bx4 * 4 + bw4 * 2 - 1;
    let y: i32 = by4 * 4 + bh4 * 2 - 1;
    let xc: i32 = ((*gmv).matrix[2] - (1 << 16)) * x + (*gmv).matrix[3] * y + (*gmv).matrix[0];
    let yc: i32 = ((*gmv).matrix[5] - (1 << 16)) * y + (*gmv).matrix[4] * x + (*gmv).matrix[1];
    let shift: i32 = 16 - (3 - ((*hdr).hp == 0) as i32);
    let round: i32 = 1 << shift >> 1;
    let mut res: mv = mv {
        c2rust_unnamed: {
            let mut init = mv_yx {
                y: apply_sign(abs(yc) + round >> shift << ((*hdr).hp == 0) as i32, yc) as i16,
                x: apply_sign(abs(xc) + round >> shift << ((*hdr).hp == 0) as i32, xc) as i16,
            };
            init
        },
    };
    if (*hdr).force_integer_mv != 0 {
        fix_int_mv_precision(&raw mut res);
    }
    return res;
}
#[inline]
unsafe extern "C" fn dav1d_msac_decode_bools(s: *mut MsacContext, mut n: u32) -> u32 {
    let mut v: u32 = 0 as u32;
    loop {
        let fresh0 = n;
        n = n.wrapping_sub(1);
        if !(fresh0 != 0) {
            break;
        }
        v = v << 1 | crate::simd::msac::dav1d_msac_decode_bool_equi(s);
    }
    return v;
}
#[inline]
unsafe extern "C" fn dav1d_msac_decode_uniform(s: *mut MsacContext, n: u32) -> i32 {
    if !(n > 0 as u32) as i32 as core::ffi::c_long != 0 {
        crate::platform::assertion(
            (::core::mem::transmute::<[u8; 26], [core::ffi::c_char; 26]>(
                *b"dav1d_msac_decode_uniform\0",
            ))
            .as_ptr(),
            b"msac.h\0" as *const u8 as *const core::ffi::c_char,
            102,
            b"n > 0\0" as *const u8 as *const core::ffi::c_char,
        );
    } else {
    };
    let l: i32 = ulog2(n) as i32 + 1;
    if !(l > 1) as i32 as core::ffi::c_long != 0 {
        crate::platform::assertion(
            (::core::mem::transmute::<[u8; 26], [core::ffi::c_char; 26]>(
                *b"dav1d_msac_decode_uniform\0",
            ))
            .as_ptr(),
            b"msac.h\0" as *const u8 as *const core::ffi::c_char,
            104,
            b"l > 1\0" as *const u8 as *const core::ffi::c_char,
        );
    } else {
    };
    let m: u32 = ((1 << l) as u32).wrapping_sub(n);
    let v: u32 = dav1d_msac_decode_bools(s, (l - 1) as u32) as u32;
    return (if v < m {
        v
    } else {
        (v << 1 as i32)
            .wrapping_sub(m)
            .wrapping_add(crate::simd::msac::dav1d_msac_decode_bool_equi(s))
    }) as i32;
}
unsafe extern "C" fn init_quant_tables(
    seq_hdr: *const Dav1dSequenceHeader,
    frame_hdr: *const Dav1dFrameHeader,
    qidx: i32,
    mut dq: *mut [[u16; 2]; 3],
) {
    let mut i: i32 = 0;
    while i
        < (if (*frame_hdr).segmentation.enabled as i32 != 0 {
            8
        } else {
            1
        })
    {
        let yac: i32 = if (*frame_hdr).segmentation.enabled as i32 != 0 {
            iclip_u8(qidx + (*frame_hdr).segmentation.seg_data.d[i as usize].delta_q as i32) as i32
        } else {
            qidx
        };
        let ydc: i32 = iclip_u8(yac + (*frame_hdr).quant.ydc_delta as i32) as i32;
        let uac: i32 = iclip_u8(yac + (*frame_hdr).quant.uac_delta as i32) as i32;
        let udc: i32 = iclip_u8(yac + (*frame_hdr).quant.udc_delta as i32) as i32;
        let vac: i32 = iclip_u8(yac + (*frame_hdr).quant.vac_delta as i32) as i32;
        let vdc: i32 = iclip_u8(yac + (*frame_hdr).quant.vdc_delta as i32) as i32;
        (*dq.offset(i as isize))[0][0] = dav1d_dq_tbl[(*seq_hdr).hbd as usize][ydc as usize][0];
        (*dq.offset(i as isize))[0][1] = dav1d_dq_tbl[(*seq_hdr).hbd as usize][yac as usize][1];
        (*dq.offset(i as isize))[1][0] = dav1d_dq_tbl[(*seq_hdr).hbd as usize][udc as usize][0];
        (*dq.offset(i as isize))[1][1] = dav1d_dq_tbl[(*seq_hdr).hbd as usize][uac as usize][1];
        (*dq.offset(i as isize))[2][0] = dav1d_dq_tbl[(*seq_hdr).hbd as usize][vdc as usize][0];
        (*dq.offset(i as isize))[2][1] = dav1d_dq_tbl[(*seq_hdr).hbd as usize][vac as usize][1];
        i += 1;
    }
}
unsafe extern "C" fn read_mv_component_diff(
    msac: *mut MsacContext,
    mv_comp: *mut CdfMvComponent,
    mv_prec: i32,
) -> i32 {
    let sign: i32 =
        crate::simd::msac::dav1d_msac_decode_bool_adapt(msac, ((*mv_comp).sign).as_mut_ptr())
            as i32;
    let cl: i32 = crate::simd::msac::dav1d_msac_decode_symbol_adapt16(
        msac,
        ((*mv_comp).classes).as_mut_ptr(),
        10 as usize,
    ) as i32;
    let mut up: i32 = 0;
    let mut fp: i32 = 3;
    let mut hp: i32 = 1;
    if cl == 0 {
        up = crate::simd::msac::dav1d_msac_decode_bool_adapt(msac, ((*mv_comp).class0).as_mut_ptr())
            as i32;
        if mv_prec >= 0 {
            fp = crate::simd::msac::dav1d_msac_decode_symbol_adapt4(
                msac,
                ((*mv_comp).class0_fp[up as usize]).as_mut_ptr(),
                3 as usize,
            ) as i32;
            if mv_prec > 0 {
                hp = crate::simd::msac::dav1d_msac_decode_bool_adapt(
                    msac,
                    ((*mv_comp).class0_hp).as_mut_ptr(),
                ) as i32;
            }
        }
    } else {
        up = 1 << cl;
        let mut n: i32 = 0;
        while n < cl {
            up = (up as u32
                | crate::simd::msac::dav1d_msac_decode_bool_adapt(
                    msac,
                    ((*mv_comp).classN[n as usize]).as_mut_ptr(),
                ) << n) as i32;
            n += 1;
        }
        if mv_prec >= 0 {
            fp = crate::simd::msac::dav1d_msac_decode_symbol_adapt4(
                msac,
                ((*mv_comp).classN_fp).as_mut_ptr(),
                3 as usize,
            ) as i32;
            if mv_prec > 0 {
                hp = crate::simd::msac::dav1d_msac_decode_bool_adapt(
                    msac,
                    ((*mv_comp).classN_hp).as_mut_ptr(),
                ) as i32;
            }
        }
    }
    let diff: i32 = (up << 3 | fp << 1 | hp) + 1;
    return if sign != 0 { -diff } else { diff };
}
unsafe extern "C" fn read_mv_residual(ts: *mut Dav1dTileState, ref_mv: *mut mv, mv_prec: i32) {
    let msac: *mut MsacContext = &raw mut (*ts).msac;
    let mv_joint: MVJoint = crate::simd::msac::dav1d_msac_decode_symbol_adapt4(
        msac,
        ((*ts).cdf.mv.joint).as_mut_ptr(),
        (N_MV_JOINTS as i32 - 1) as usize,
    ) as MVJoint;
    if mv_joint as u32 & MV_JOINT_V as i32 as u32 != 0 {
        (*ref_mv).c2rust_unnamed.y = ((*ref_mv).c2rust_unnamed.y as i32
            + read_mv_component_diff(
                msac,
                &raw mut *((*ts).cdf.mv.comp).as_mut_ptr().offset(0),
                mv_prec,
            )) as i16;
    }
    if mv_joint as u32 & MV_JOINT_H as i32 as u32 != 0 {
        (*ref_mv).c2rust_unnamed.x = ((*ref_mv).c2rust_unnamed.x as i32
            + read_mv_component_diff(
                msac,
                &raw mut *((*ts).cdf.mv.comp).as_mut_ptr().offset(1),
                mv_prec,
            )) as i16;
    }
}
unsafe extern "C" fn read_tx_tree(
    t: *mut Dav1dTaskContext,
    from: RectTxfmSize,
    depth: i32,
    masks: *mut u16,
    x_off: i32,
    y_off: i32,
) {
    let f: *const Dav1dFrameContext = (*t).f;
    let bx4: i32 = (*t).bx & 31;
    let by4: i32 = (*t).by & 31;
    let t_dim: *const TxfmInfo =
        &*dav1d_txfm_dimensions.as_ptr().offset(from as isize) as *const TxfmInfo;
    let txw: i32 = (*t_dim).lw as i32;
    let txh: i32 = (*t_dim).lh as i32;
    let mut is_split: i32 = 0;
    if depth < 2 && from as u32 > TX_4X4 as i32 as u32 {
        let cat: i32 = 2 * (TX_64X64 as i32 as i32 - (*t_dim).max as i32) - depth;
        let a: i32 = (((*(*t).a).tx[bx4 as usize] as i32) < txw) as i32;
        let l: i32 = (((*t).l.tx[by4 as usize] as i32) < txh) as i32;
        is_split = crate::simd::msac::dav1d_msac_decode_bool_adapt(
            &raw mut (*(*t).ts).msac,
            ((*(*t).ts).cdf.m.txpart[cat as usize][(a + l) as usize]).as_mut_ptr(),
        ) as i32;
        if is_split != 0 {
            let fresh8 = &raw mut *masks.offset(depth as isize);
            *fresh8 = (*fresh8 as i32 | 1 << y_off * 4 + x_off) as u16;
        }
    } else {
        is_split = 0;
    }
    if is_split != 0 && (*t_dim).max as i32 > TX_8X8 as i32 {
        let sub: RectTxfmSize = (*t_dim).sub as RectTxfmSize;
        let sub_t_dim: *const TxfmInfo =
            &*dav1d_txfm_dimensions.as_ptr().offset(sub as isize) as *const TxfmInfo;
        let txsw: i32 = (*sub_t_dim).w as i32;
        let txsh: i32 = (*sub_t_dim).h as i32;
        read_tx_tree(t, sub, depth + 1, masks, x_off * 2 + 0, y_off * 2 + 0);
        (*t).bx += txsw;
        if txw >= txh && (*t).bx < (*f).bw {
            read_tx_tree(t, sub, depth + 1, masks, x_off * 2 + 1, y_off * 2 + 0);
        }
        (*t).bx -= txsw;
        (*t).by += txsh;
        if txh >= txw && (*t).by < (*f).bh {
            read_tx_tree(t, sub, depth + 1, masks, x_off * 2 + 0, y_off * 2 + 1);
            (*t).bx += txsw;
            if txw >= txh && (*t).bx < (*f).bw {
                read_tx_tree(t, sub, depth + 1, masks, x_off * 2 + 1, y_off * 2 + 1);
            }
            (*t).bx -= txsw;
        }
        (*t).by -= txsh;
    } else {
        (dav1d_memset_pow2[(*t_dim).lw as usize]).expect("non-null function pointer")(
            &raw mut *((*(*t).a).tx).as_mut_ptr().offset(bx4 as isize) as *mut i8
                as *mut core::ffi::c_void,
            if is_split != 0 { TX_4X4 as i32 } else { txw },
        );
        (dav1d_memset_pow2[(*t_dim).lh as usize]).expect("non-null function pointer")(
            &raw mut *((*t).l.tx).as_mut_ptr().offset(by4 as isize) as *mut i8
                as *mut core::ffi::c_void,
            if is_split != 0 { TX_4X4 as i32 } else { txh },
        );
    };
}
unsafe extern "C" fn neg_deinterleave(mut diff: i32, mut ref_0: i32, mut max: i32) -> i32 {
    if ref_0 == 0 {
        return diff;
    }
    if ref_0 >= max - 1 {
        return max - diff - 1;
    }
    if 2 * ref_0 < max {
        if diff <= 2 * ref_0 {
            if diff & 1 != 0 {
                return ref_0 + (diff + 1 >> 1);
            } else {
                return ref_0 - (diff >> 1);
            }
        }
        return diff;
    } else {
        if diff <= 2 * (max - ref_0 - 1) {
            if diff & 1 != 0 {
                return ref_0 + (diff + 1 >> 1);
            } else {
                return ref_0 - (diff >> 1);
            }
        }
        return max - (diff + 1);
    };
}
unsafe extern "C" fn find_matching_ref(
    t: *const Dav1dTaskContext,
    intra_edge_flags: EdgeFlags,
    bw4: i32,
    bh4: i32,
    w4: i32,
    h4: i32,
    have_left: i32,
    have_top: i32,
    ref_0: i32,
    mut masks: *mut u64,
) {
    let mut r: *const *mut refmvs_block =
        &*((*t).rt.r).as_ptr().offset((((*t).by & 31) + 5) as isize) as *const *mut refmvs_block;
    let mut count: i32 = 0;
    let mut have_topleft: i32 = (have_top != 0 && have_left != 0) as i32;
    let mut have_topright: i32 = (imax(bw4, bh4) < 32
        && have_top != 0
        && (*t).bx + bw4 < (*(*t).ts).tiling.col_end
        && intra_edge_flags as u32 & EDGE_I444_TOP_HAS_RIGHT as i32 as u32 != 0)
        as i32;
    if have_top != 0 {
        let mut r2: *const refmvs_block =
            &raw mut *(*r.offset(-1 as isize)).offset((*t).bx as isize) as *mut refmvs_block;
        if (*r2).ref_0.ref_0[0] as i32 == ref_0 + 1 && (*r2).ref_0.ref_0[1] as i32 == -1 {
            *masks.offset(0) |= 1 as u64;
            count = 1;
        }
        let mut aw4: i32 = dav1d_block_dimensions[(*r2).bs as usize][0] as i32;
        if aw4 >= bw4 {
            let off: i32 = (*t).bx & aw4 - 1;
            if off != 0 {
                have_topleft = 0;
            }
            if aw4 - off > bw4 {
                have_topright = 0;
            }
        } else {
            let mut mask: u32 = (1 << aw4) as u32;
            let mut x: i32 = aw4;
            while x < w4 {
                r2 = r2.offset(aw4 as isize);
                if (*r2).ref_0.ref_0[0] as i32 == ref_0 + 1 && (*r2).ref_0.ref_0[1] as i32 == -1 {
                    *masks.offset(0) |= mask as u64;
                    count += 1;
                    if count >= 8 {
                        return;
                    }
                }
                aw4 = dav1d_block_dimensions[(*r2).bs as usize][0] as i32;
                mask <<= aw4;
                x += aw4;
            }
        }
    }
    if have_left != 0 {
        let mut r2_0: *const *mut refmvs_block = r;
        if (*(*r2_0.offset(0)).offset(((*t).bx - 1) as isize))
            .ref_0
            .ref_0[0] as i32
            == ref_0 + 1
            && (*(*r2_0.offset(0)).offset(((*t).bx - 1) as isize))
                .ref_0
                .ref_0[1] as i32
                == -1
        {
            *masks.offset(1) |= 1 as u64;
            count += 1;
            if count >= 8 {
                return;
            }
        }
        let mut lh4: i32 = dav1d_block_dimensions
            [(*(*r2_0.offset(0)).offset(((*t).bx - 1) as isize)).bs as usize][1]
            as i32;
        if lh4 >= bh4 {
            if (*t).by & lh4 - 1 != 0 {
                have_topleft = 0;
            }
        } else {
            let mut mask_0: u32 = (1 << lh4) as u32;
            let mut y: i32 = lh4;
            while y < h4 {
                r2_0 = r2_0.offset(lh4 as isize);
                if (*(*r2_0.offset(0)).offset(((*t).bx - 1) as isize))
                    .ref_0
                    .ref_0[0] as i32
                    == ref_0 + 1
                    && (*(*r2_0.offset(0)).offset(((*t).bx - 1) as isize))
                        .ref_0
                        .ref_0[1] as i32
                        == -1
                {
                    *masks.offset(1) |= mask_0 as u64;
                    count += 1;
                    if count >= 8 {
                        return;
                    }
                }
                lh4 = dav1d_block_dimensions
                    [(*(*r2_0.offset(0)).offset(((*t).bx - 1) as isize)).bs as usize][1]
                    as i32;
                mask_0 <<= lh4;
                y += lh4;
            }
        }
    }
    if have_topleft != 0
        && ((*(*r.offset(-1 as isize)).offset(((*t).bx - 1) as isize))
            .ref_0
            .ref_0[0] as i32
            == ref_0 + 1
            && (*(*r.offset(-1 as isize)).offset(((*t).bx - 1) as isize))
                .ref_0
                .ref_0[1] as i32
                == -1)
    {
        let fresh9 = &raw mut *masks.offset(1);
        *fresh9 = (*fresh9 as u64 | (1 as u64) << 32) as u64;
        count += 1;
        if count >= 8 {
            return;
        }
    }
    if have_topright != 0
        && ((*(*r.offset(-1 as isize)).offset(((*t).bx + bw4) as isize))
            .ref_0
            .ref_0[0] as i32
            == ref_0 + 1
            && (*(*r.offset(-1 as isize)).offset(((*t).bx + bw4) as isize))
                .ref_0
                .ref_0[1] as i32
                == -1)
    {
        let fresh10 = &raw mut *masks.offset(0);
        *fresh10 = (*fresh10 as u64 | (1 as u64) << 32) as u64;
    }
}
unsafe extern "C" fn derive_warpmv(
    t: *const Dav1dTaskContext,
    bw4: i32,
    bh4: i32,
    mut masks: *const u64,
    mv: mv,
    wmp: *mut Dav1dWarpedMotionParams,
) {
    let mut pts: [[[i32; 2]; 2]; 8] = [[[0; 2]; 2]; 8];
    let mut np: i32 = 0;
    let mut r: *const *mut refmvs_block =
        &*((*t).rt.r).as_ptr().offset((((*t).by & 31) + 5) as isize) as *const *mut refmvs_block;
    if *masks.offset(0) as u32 == 1 as u32 && *masks.offset(1) >> 32 == 0 {
        let off: i32 = (*t).bx
            & dav1d_block_dimensions
                [(*(*r.offset(-1 as isize)).offset((*t).bx as isize)).bs as usize][0]
                as i32
                - 1;
        pts[np as usize][0][0] = 16
            * (2 * -off
                + 1 * dav1d_block_dimensions
                    [(*(*r.offset(-1 as isize)).offset((*t).bx as isize)).bs as usize][0]
                    as i32)
            - 8;
        pts[np as usize][0][1] = 16
            * (2 * 0
                + -1 * dav1d_block_dimensions
                    [(*(*r.offset(-1 as isize)).offset((*t).bx as isize)).bs as usize][1]
                    as i32)
            - 8;
        pts[np as usize][1][0] = pts[np as usize][0][0]
            + (*(*r.offset(-1 as isize)).offset((*t).bx as isize)).mv.mv[0]
                .c2rust_unnamed
                .x as i32;
        pts[np as usize][1][1] = pts[np as usize][0][1]
            + (*(*r.offset(-1 as isize)).offset((*t).bx as isize)).mv.mv[0]
                .c2rust_unnamed
                .y as i32;
        np += 1;
    } else {
        let mut off_0: u32 = 0 as u32;
        let mut xmask: u32 = *masks.offset(0) as u32;
        while np < 8 && xmask != 0 {
            let tz: i32 = ctz(xmask) as i32;
            off_0 = off_0.wrapping_add(tz as u32);
            xmask >>= tz;
            pts[np as usize][0][0] = (16 as u32)
                .wrapping_mul(
                    (2 as u32).wrapping_mul(off_0).wrapping_add(
                        (1 * dav1d_block_dimensions[(*(*r.offset(-1 as isize))
                            .offset(((*t).bx as u32).wrapping_add(off_0) as isize))
                        .bs as usize][0] as i32) as u32,
                    ),
                )
                .wrapping_sub(8 as u32) as i32;
            pts[np as usize][0][1] = 16
                * (2 * 0
                    + -1 * dav1d_block_dimensions[(*(*r.offset(-1 as isize))
                        .offset(((*t).bx as u32).wrapping_add(off_0) as isize))
                    .bs as usize][1] as i32)
                - 8;
            pts[np as usize][1][0] = pts[np as usize][0][0]
                + (*(*r.offset(-1 as isize)).offset(((*t).bx as u32).wrapping_add(off_0) as isize))
                    .mv
                    .mv[0]
                    .c2rust_unnamed
                    .x as i32;
            pts[np as usize][1][1] = pts[np as usize][0][1]
                + (*(*r.offset(-1 as isize)).offset(((*t).bx as u32).wrapping_add(off_0) as isize))
                    .mv
                    .mv[0]
                    .c2rust_unnamed
                    .y as i32;
            np += 1;
            xmask &= !(1) as u32;
        }
    }
    if np < 8 && *masks.offset(1) == 1 as u64 {
        let off_1: i32 = (*t).by
            & dav1d_block_dimensions[(*(*r.offset(0)).offset(((*t).bx - 1) as isize)).bs as usize]
                [1] as i32
                - 1;
        pts[np as usize][0][0] = 16
            * (2 * 0
                + -1 * dav1d_block_dimensions
                    [(*(*r.offset(-off_1 as isize)).offset(((*t).bx - 1) as isize)).bs as usize][0]
                    as i32)
            - 8;
        pts[np as usize][0][1] = 16
            * (2 * -off_1
                + 1 * dav1d_block_dimensions
                    [(*(*r.offset(-off_1 as isize)).offset(((*t).bx - 1) as isize)).bs as usize][1]
                    as i32)
            - 8;
        pts[np as usize][1][0] = pts[np as usize][0][0]
            + (*(*r.offset(-off_1 as isize)).offset(((*t).bx - 1) as isize))
                .mv
                .mv[0]
                .c2rust_unnamed
                .x as i32;
        pts[np as usize][1][1] = pts[np as usize][0][1]
            + (*(*r.offset(-off_1 as isize)).offset(((*t).bx - 1) as isize))
                .mv
                .mv[0]
                .c2rust_unnamed
                .y as i32;
        np += 1;
    } else {
        let mut off_2: u32 = 0 as u32;
        let mut ymask: u32 = *masks.offset(1) as u32;
        while np < 8 && ymask != 0 {
            let tz_0: i32 = ctz(ymask) as i32;
            off_2 = off_2.wrapping_add(tz_0 as u32);
            ymask >>= tz_0;
            pts[np as usize][0][0] = 16
                * (2 * 0
                    + -1 * dav1d_block_dimensions
                        [(*(*r.offset(off_2 as isize)).offset(((*t).bx - 1) as isize)).bs as usize]
                        [0] as i32)
                - 8;
            pts[np as usize][0][1] = (16 as u32)
                .wrapping_mul((2 as u32).wrapping_mul(off_2).wrapping_add(
                    (1 * dav1d_block_dimensions
                        [(*(*r.offset(off_2 as isize)).offset(((*t).bx - 1) as isize)).bs as usize]
                        [1] as i32) as u32,
                ))
                .wrapping_sub(8 as u32) as i32;
            pts[np as usize][1][0] = pts[np as usize][0][0]
                + (*(*r.offset(off_2 as isize)).offset(((*t).bx - 1) as isize))
                    .mv
                    .mv[0]
                    .c2rust_unnamed
                    .x as i32;
            pts[np as usize][1][1] = pts[np as usize][0][1]
                + (*(*r.offset(off_2 as isize)).offset(((*t).bx - 1) as isize))
                    .mv
                    .mv[0]
                    .c2rust_unnamed
                    .y as i32;
            np += 1;
            ymask &= !(1) as u32;
        }
    }
    if np < 8 && *masks.offset(1) >> 32 != 0 {
        pts[np as usize][0][0] = 16
            * (2 * 0
                + -1 * dav1d_block_dimensions
                    [(*(*r.offset(-1 as isize)).offset(((*t).bx - 1) as isize)).bs as usize][0]
                    as i32)
            - 8;
        pts[np as usize][0][1] = 16
            * (2 * 0
                + -1 * dav1d_block_dimensions
                    [(*(*r.offset(-1 as isize)).offset(((*t).bx - 1) as isize)).bs as usize][1]
                    as i32)
            - 8;
        pts[np as usize][1][0] = pts[np as usize][0][0]
            + (*(*r.offset(-1 as isize)).offset(((*t).bx - 1) as isize))
                .mv
                .mv[0]
                .c2rust_unnamed
                .x as i32;
        pts[np as usize][1][1] = pts[np as usize][0][1]
            + (*(*r.offset(-1 as isize)).offset(((*t).bx - 1) as isize))
                .mv
                .mv[0]
                .c2rust_unnamed
                .y as i32;
        np += 1;
    }
    if np < 8 && *masks.offset(0) >> 32 != 0 {
        pts[np as usize][0][0] = 16
            * (2 * bw4
                + 1 * dav1d_block_dimensions
                    [(*(*r.offset(-1 as isize)).offset(((*t).bx + bw4) as isize)).bs as usize][0]
                    as i32)
            - 8;
        pts[np as usize][0][1] = 16
            * (2 * 0
                + -1 * dav1d_block_dimensions
                    [(*(*r.offset(-1 as isize)).offset(((*t).bx + bw4) as isize)).bs as usize][1]
                    as i32)
            - 8;
        pts[np as usize][1][0] = pts[np as usize][0][0]
            + (*(*r.offset(-1 as isize)).offset(((*t).bx + bw4) as isize))
                .mv
                .mv[0]
                .c2rust_unnamed
                .x as i32;
        pts[np as usize][1][1] = pts[np as usize][0][1]
            + (*(*r.offset(-1 as isize)).offset(((*t).bx + bw4) as isize))
                .mv
                .mv[0]
                .c2rust_unnamed
                .y as i32;
        np += 1;
    }
    if !(np > 0 && np <= 8) as i32 as core::ffi::c_long != 0 {
        crate::platform::assertion(
            (::core::mem::transmute::<[u8; 14], [core::ffi::c_char; 14]>(*b"derive_warpmv\0"))
                .as_ptr(),
            b"decode.c\0" as *const u8 as *const core::ffi::c_char,
            305,
            b"np > 0 && np <= 8\0" as *const u8 as *const core::ffi::c_char,
        );
    } else {
    };
    let mut mvd: [i32; 8] = [0; 8];
    let mut ret: i32 = 0;
    let thresh: i32 = 4 * iclip(imax(bw4, bh4), 4, 28) as i32;
    let mut i: i32 = 0;
    while i < np {
        mvd[i as usize] =
            abs(pts[i as usize][1][0] - pts[i as usize][0][0] - mv.c2rust_unnamed.x as i32)
                + abs(pts[i as usize][1][1] - pts[i as usize][0][1] - mv.c2rust_unnamed.y as i32);
        if mvd[i as usize] > thresh {
            mvd[i as usize] = -1;
        } else {
            ret += 1;
        }
        i += 1;
    }
    if ret == 0 {
        ret = 1;
    } else {
        let mut i_0: i32 = 0;
        let mut j: i32 = np - 1;
        let mut k: i32 = 0;
        while k < np - ret {
            while mvd[i_0 as usize] != -1 {
                i_0 += 1;
            }
            while mvd[j as usize] == -1 {
                j -= 1;
            }
            if !(i_0 != j) as i32 as core::ffi::c_long != 0 {
                crate::platform::assertion(
                    (::core::mem::transmute::<[u8; 14], [core::ffi::c_char; 14]>(
                        *b"derive_warpmv\0",
                    ))
                    .as_ptr(),
                    b"decode.c\0" as *const u8 as *const core::ffi::c_char,
                    324,
                    b"i != j\0" as *const u8 as *const core::ffi::c_char,
                );
            } else {
            };
            if i_0 > j {
                break;
            }
            mvd[i_0 as usize] = mvd[j as usize];
            memcpy(
                (pts[i_0 as usize]).as_mut_ptr() as *mut core::ffi::c_void,
                (pts[j as usize]).as_mut_ptr() as *const core::ffi::c_void,
                ::core::mem::size_of::<[[i32; 2]; 2]>() as usize,
            );
            k += 1;
            i_0 += 1;
            j -= 1;
        }
    }
    if dav1d_find_affine_int(
        pts.as_mut_ptr() as *const [[i32; 2]; 2],
        ret,
        bw4,
        bh4,
        mv as mv,
        wmp,
        (*t).bx,
        (*t).by,
    ) == 0
        && dav1d_get_shear_params(wmp) == 0
    {
        (*wmp).type_0 = DAV1D_WM_TYPE_AFFINE;
    } else {
        (*wmp).type_0 = DAV1D_WM_TYPE_IDENTITY;
    };
}
#[inline]
unsafe extern "C" fn findoddzero(mut buf: *const u8, mut len: i32) -> i32 {
    let mut n: i32 = 0;
    while n < len {
        if *buf.offset((n * 2) as isize) == 0 {
            return 1;
        }
        n += 1;
    }
    return 0;
}
unsafe extern "C" fn order_palette(
    mut pal_idx: *const u8,
    stride: isize,
    i: i32,
    first: i32,
    last: i32,
    order: *mut [u8; 8],
    ctx: *mut u8,
) {
    let mut have_top: i32 = (i > first) as i32;
    if pal_idx.is_null() as i32 as core::ffi::c_long != 0 {
        crate::platform::assertion(
            (::core::mem::transmute::<[u8; 14], [core::ffi::c_char; 14]>(*b"order_palette\0"))
                .as_ptr(),
            b"decode.c\0" as *const u8 as *const core::ffi::c_char,
            359,
            b"pal_idx\0" as *const u8 as *const core::ffi::c_char,
        );
    } else {
    };
    pal_idx = pal_idx.offset((first as isize + (i - first) as isize * stride) as isize);
    let mut j: i32 = first;
    let mut n: i32 = 0;
    while j >= last {
        let have_left: i32 = (j > 0) as i32;
        if !(have_left != 0 || have_top != 0) as i32 as core::ffi::c_long != 0 {
            crate::platform::assertion(
                (::core::mem::transmute::<[u8; 14], [core::ffi::c_char; 14]>(*b"order_palette\0"))
                    .as_ptr(),
                b"decode.c\0" as *const u8 as *const core::ffi::c_char,
                364,
                b"have_left || have_top\0" as *const u8 as *const core::ffi::c_char,
            );
        } else {
        };
        let mut mask: u32 = 0 as u32;
        let mut o_idx: i32 = 0;
        if have_left == 0 {
            *ctx.offset(n as isize) = 0 as u8;
            let v: i32 = *pal_idx.offset(-stride as isize) as i32;
            if !((v as u32) < 8 as u32) as i32 as core::ffi::c_long != 0 {
                crate::platform::assertion(
                    (::core::mem::transmute::<[u8; 14], [core::ffi::c_char; 14]>(
                        *b"order_palette\0",
                    ))
                    .as_ptr(),
                    b"decode.c\0" as *const u8 as *const core::ffi::c_char,
                    377,
                    b"(unsigned)v < 8U\0" as *const u8 as *const core::ffi::c_char,
                );
            } else {
            };
            let fresh11 = o_idx;
            o_idx = o_idx + 1;
            (*order.offset(n as isize))[fresh11 as usize] = v as u8;
            mask |= (1 << v) as u32;
        } else if have_top == 0 {
            *ctx.offset(n as isize) = 0 as u8;
            let v_0: i32 = *pal_idx.offset(-1 as isize) as i32;
            if !((v_0 as u32) < 8 as u32) as i32 as core::ffi::c_long != 0 {
                crate::platform::assertion(
                    (::core::mem::transmute::<[u8; 14], [core::ffi::c_char; 14]>(
                        *b"order_palette\0",
                    ))
                    .as_ptr(),
                    b"decode.c\0" as *const u8 as *const core::ffi::c_char,
                    380,
                    b"(unsigned)v < 8U\0" as *const u8 as *const core::ffi::c_char,
                );
            } else {
            };
            let fresh12 = o_idx;
            o_idx = o_idx + 1;
            (*order.offset(n as isize))[fresh12 as usize] = v_0 as u8;
            mask |= (1 << v_0) as u32;
        } else {
            let l: i32 = *pal_idx.offset(-1 as isize) as i32;
            let t: i32 = *pal_idx.offset(-stride as isize) as i32;
            let tl: i32 = *pal_idx.offset(-(stride + 1 as isize) as isize) as i32;
            let same_t_l: i32 = (t == l) as i32;
            let same_t_tl: i32 = (t == tl) as i32;
            let same_l_tl: i32 = (l == tl) as i32;
            let same_all: i32 = same_t_l & same_t_tl & same_l_tl;
            if same_all != 0 {
                *ctx.offset(n as isize) = 4 as u8;
                let v_1: i32 = t;
                if !((v_1 as u32) < 8 as u32) as i32 as core::ffi::c_long != 0 {
                    crate::platform::assertion(
                        (::core::mem::transmute::<[u8; 14], [core::ffi::c_char; 14]>(
                            *b"order_palette\0",
                        ))
                        .as_ptr(),
                        b"decode.c\0" as *const u8 as *const core::ffi::c_char,
                        390,
                        b"(unsigned)v < 8U\0" as *const u8 as *const core::ffi::c_char,
                    );
                } else {
                };
                let fresh13 = o_idx;
                o_idx = o_idx + 1;
                (*order.offset(n as isize))[fresh13 as usize] = v_1 as u8;
                mask |= (1 << v_1) as u32;
            } else if same_t_l != 0 {
                *ctx.offset(n as isize) = 3 as u8;
                let v_2: i32 = t;
                if !((v_2 as u32) < 8 as u32) as i32 as core::ffi::c_long != 0 {
                    crate::platform::assertion(
                        (::core::mem::transmute::<[u8; 14], [core::ffi::c_char; 14]>(
                            *b"order_palette\0",
                        ))
                        .as_ptr(),
                        b"decode.c\0" as *const u8 as *const core::ffi::c_char,
                        393,
                        b"(unsigned)v < 8U\0" as *const u8 as *const core::ffi::c_char,
                    );
                } else {
                };
                let fresh14 = o_idx;
                o_idx = o_idx + 1;
                (*order.offset(n as isize))[fresh14 as usize] = v_2 as u8;
                mask |= (1 << v_2) as u32;
                let v_3: i32 = tl;
                if !((v_3 as u32) < 8 as u32) as i32 as core::ffi::c_long != 0 {
                    crate::platform::assertion(
                        (::core::mem::transmute::<[u8; 14], [core::ffi::c_char; 14]>(
                            *b"order_palette\0",
                        ))
                        .as_ptr(),
                        b"decode.c\0" as *const u8 as *const core::ffi::c_char,
                        394,
                        b"(unsigned)v < 8U\0" as *const u8 as *const core::ffi::c_char,
                    );
                } else {
                };
                let fresh15 = o_idx;
                o_idx = o_idx + 1;
                (*order.offset(n as isize))[fresh15 as usize] = v_3 as u8;
                mask |= (1 << v_3) as u32;
            } else if same_t_tl | same_l_tl != 0 {
                *ctx.offset(n as isize) = 2 as u8;
                let v_4: i32 = tl;
                if !((v_4 as u32) < 8 as u32) as i32 as core::ffi::c_long != 0 {
                    crate::platform::assertion(
                        (::core::mem::transmute::<[u8; 14], [core::ffi::c_char; 14]>(
                            *b"order_palette\0",
                        ))
                        .as_ptr(),
                        b"decode.c\0" as *const u8 as *const core::ffi::c_char,
                        397,
                        b"(unsigned)v < 8U\0" as *const u8 as *const core::ffi::c_char,
                    );
                } else {
                };
                let fresh16 = o_idx;
                o_idx = o_idx + 1;
                (*order.offset(n as isize))[fresh16 as usize] = v_4 as u8;
                mask |= (1 << v_4) as u32;
                let v_5: i32 = if same_t_tl != 0 { l } else { t };
                if !((v_5 as u32) < 8 as u32) as i32 as core::ffi::c_long != 0 {
                    crate::platform::assertion(
                        (::core::mem::transmute::<[u8; 14], [core::ffi::c_char; 14]>(
                            *b"order_palette\0",
                        ))
                        .as_ptr(),
                        b"decode.c\0" as *const u8 as *const core::ffi::c_char,
                        398,
                        b"(unsigned)v < 8U\0" as *const u8 as *const core::ffi::c_char,
                    );
                } else {
                };
                let fresh17 = o_idx;
                o_idx = o_idx + 1;
                (*order.offset(n as isize))[fresh17 as usize] = v_5 as u8;
                mask |= (1 << v_5) as u32;
            } else {
                *ctx.offset(n as isize) = 1 as u8;
                let v_6: i32 = imin(t, l) as i32;
                if !((v_6 as u32) < 8 as u32) as i32 as core::ffi::c_long != 0 {
                    crate::platform::assertion(
                        (::core::mem::transmute::<[u8; 14], [core::ffi::c_char; 14]>(
                            *b"order_palette\0",
                        ))
                        .as_ptr(),
                        b"decode.c\0" as *const u8 as *const core::ffi::c_char,
                        401,
                        b"(unsigned)v < 8U\0" as *const u8 as *const core::ffi::c_char,
                    );
                } else {
                };
                let fresh18 = o_idx;
                o_idx = o_idx + 1;
                (*order.offset(n as isize))[fresh18 as usize] = v_6 as u8;
                mask |= (1 << v_6) as u32;
                let v_7: i32 = imax(t, l) as i32;
                if !((v_7 as u32) < 8 as u32) as i32 as core::ffi::c_long != 0 {
                    crate::platform::assertion(
                        (::core::mem::transmute::<[u8; 14], [core::ffi::c_char; 14]>(
                            *b"order_palette\0",
                        ))
                        .as_ptr(),
                        b"decode.c\0" as *const u8 as *const core::ffi::c_char,
                        402,
                        b"(unsigned)v < 8U\0" as *const u8 as *const core::ffi::c_char,
                    );
                } else {
                };
                let fresh19 = o_idx;
                o_idx = o_idx + 1;
                (*order.offset(n as isize))[fresh19 as usize] = v_7 as u8;
                mask |= (1 << v_7) as u32;
                let v_8: i32 = tl;
                if !((v_8 as u32) < 8 as u32) as i32 as core::ffi::c_long != 0 {
                    crate::platform::assertion(
                        (::core::mem::transmute::<[u8; 14], [core::ffi::c_char; 14]>(
                            *b"order_palette\0",
                        ))
                        .as_ptr(),
                        b"decode.c\0" as *const u8 as *const core::ffi::c_char,
                        403,
                        b"(unsigned)v < 8U\0" as *const u8 as *const core::ffi::c_char,
                    );
                } else {
                };
                let fresh20 = o_idx;
                o_idx = o_idx + 1;
                (*order.offset(n as isize))[fresh20 as usize] = v_8 as u8;
                mask |= (1 << v_8) as u32;
            }
        }
        let mut m: u32 = 1 as u32;
        let mut bit: u32 = 0 as u32;
        while m < 0x100 as u32 {
            if mask & m == 0 {
                let fresh21 = o_idx;
                o_idx = o_idx + 1;
                (*order.offset(n as isize))[fresh21 as usize] = bit as u8;
            }
            m <<= 1;
            bit = bit.wrapping_add(1);
        }
        if !(o_idx == 8) as i32 as core::ffi::c_long != 0 {
            crate::platform::assertion(
                (::core::mem::transmute::<[u8; 14], [core::ffi::c_char; 14]>(*b"order_palette\0"))
                    .as_ptr(),
                b"decode.c\0" as *const u8 as *const core::ffi::c_char,
                409,
                b"o_idx == 8\0" as *const u8 as *const core::ffi::c_char,
            );
        } else {
        };
        have_top = 1;
        j -= 1;
        n += 1;
        pal_idx = pal_idx.offset((stride - 1 as isize) as isize);
    }
}
unsafe extern "C" fn read_pal_indices(
    t: *mut Dav1dTaskContext,
    pal_idx: *mut u8,
    pal_sz: i32,
    pl: i32,
    w4: i32,
    h4: i32,
    bw4: i32,
    bh4: i32,
) {
    let ts: *mut Dav1dTileState = (*t).ts;
    let stride: isize = (bw4 * 4) as isize;
    if pal_idx.is_null() as i32 as core::ffi::c_long != 0 {
        crate::platform::assertion(
            (::core::mem::transmute::<[u8; 17], [core::ffi::c_char; 17]>(*b"read_pal_indices\0"))
                .as_ptr(),
            b"decode.c\0" as *const u8 as *const core::ffi::c_char,
            422,
            b"pal_idx\0" as *const u8 as *const core::ffi::c_char,
        );
    } else {
    };
    let pal_tmp: *mut u8 = ((*t).scratch.c2rust_unnamed_0.pal_idx_uv).as_mut_ptr();
    *pal_tmp.offset(0) = dav1d_msac_decode_uniform(&raw mut (*ts).msac, pal_sz as u32) as u8;
    let color_map_cdf: *mut [u16; 8] =
        ((*ts).cdf.m.color_map[pl as usize][(pal_sz - 2) as usize]).as_mut_ptr() as *mut [u16; 8];
    let order: *mut [u8; 8] = ((*t)
        .scratch
        .c2rust_unnamed_0
        .c2rust_unnamed
        .c2rust_unnamed
        .pal_order)
        .as_mut_ptr() as *mut [u8; 8];
    let ctx: *mut u8 = ((*t)
        .scratch
        .c2rust_unnamed_0
        .c2rust_unnamed
        .c2rust_unnamed
        .pal_ctx)
        .as_mut_ptr();
    let mut i: i32 = 1;
    while i < 4 * (w4 + h4) - 1 {
        let first: i32 = imin(i, w4 * 4 - 1) as i32;
        let last: i32 = imax(0, i - h4 * 4 + 1) as i32;
        order_palette(pal_tmp, stride, i, first, last, order, ctx);
        let mut j: i32 = first;
        let mut m: i32 = 0;
        while j >= last {
            let color_idx: i32 = crate::simd::msac::dav1d_msac_decode_symbol_adapt8(
                &raw mut (*ts).msac,
                (*color_map_cdf.offset(*ctx.offset(m as isize) as isize)).as_mut_ptr(),
                (pal_sz - 1) as usize,
            ) as i32;
            *pal_tmp.offset(((i - j) as isize * stride + j as isize) as isize) =
                (*order.offset(m as isize))[color_idx as usize];
            j -= 1;
            m += 1;
        }
        i += 1;
    }
    ((*(*t).c).pal_dsp.pal_idx_finish).expect("non-null function pointer")(
        pal_idx,
        pal_tmp,
        bw4 * 4,
        bh4 * 4,
        w4 * 4,
        h4 * 4,
    );
}
unsafe extern "C" fn read_vartx_tree(
    t: *mut Dav1dTaskContext,
    b: *mut Av1Block,
    bs: BlockSize,
    bx4: i32,
    by4: i32,
) {
    let f: *const Dav1dFrameContext = (*t).f;
    let b_dim: *const u8 = (dav1d_block_dimensions[bs as usize]).as_ptr();
    let bw4: i32 = *b_dim.offset(0) as i32;
    let bh4: i32 = *b_dim.offset(1) as i32;
    let mut tx_split: [u16; 2] = [0 as u16, 0];
    (*b).c2rust_unnamed.c2rust_unnamed_0.max_ytx = dav1d_max_txfm_size_for_bs[bs as usize][0];
    if (*b).skip == 0
        && ((*(*f).frame_hdr).segmentation.lossless[(*b).seg_id as usize] as i32 != 0
            || (*b).c2rust_unnamed.c2rust_unnamed_0.max_ytx as i32 == TX_4X4 as i32)
    {
        (*b).uvtx = TX_4X4 as i32 as u8;
        (*b).c2rust_unnamed.c2rust_unnamed_0.max_ytx = (*b).uvtx;
        if (*(*f).frame_hdr).txfm_mode as u32 == DAV1D_TX_SWITCHABLE as i32 as u32 {
            (dav1d_memset_pow2[*b_dim.offset(2) as usize]).expect("non-null function pointer")(
                &raw mut *((*(*t).a).tx).as_mut_ptr().offset(bx4 as isize) as *mut i8
                    as *mut core::ffi::c_void,
                TX_4X4 as i32,
            );
            (dav1d_memset_pow2[*b_dim.offset(3) as usize]).expect("non-null function pointer")(
                &raw mut *((*t).l.tx).as_mut_ptr().offset(by4 as isize) as *mut i8
                    as *mut core::ffi::c_void,
                TX_4X4 as i32,
            );
        }
    } else if (*(*f).frame_hdr).txfm_mode as u32 != DAV1D_TX_SWITCHABLE as i32 as u32
        || (*b).skip as i32 != 0
    {
        if (*(*f).frame_hdr).txfm_mode as u32 == DAV1D_TX_SWITCHABLE as i32 as u32 {
            (dav1d_memset_pow2[*b_dim.offset(2) as usize]).expect("non-null function pointer")(
                &raw mut *((*(*t).a).tx).as_mut_ptr().offset(bx4 as isize) as *mut i8
                    as *mut core::ffi::c_void,
                *b_dim.offset((2 + 0) as isize) as i32,
            );
            (dav1d_memset_pow2[*b_dim.offset(3) as usize]).expect("non-null function pointer")(
                &raw mut *((*t).l.tx).as_mut_ptr().offset(by4 as isize) as *mut i8
                    as *mut core::ffi::c_void,
                *b_dim.offset((2 + 1) as isize) as i32,
            );
        }
        (*b).uvtx = dav1d_max_txfm_size_for_bs[bs as usize][(*f).cur.p.layout as usize];
    } else {
        if !(bw4 <= 16
            || bh4 <= 16
            || (*b).c2rust_unnamed.c2rust_unnamed_0.max_ytx as i32 == TX_64X64 as i32)
            as i32 as core::ffi::c_long
            != 0
        {
            crate::platform::assertion(
                (::core::mem::transmute::<[u8; 16], [core::ffi::c_char; 16]>(
                    *b"read_vartx_tree\0",
                ))
                .as_ptr(),
                b"decode.c\0" as *const u8 as *const core::ffi::c_char,
                471,
                b"bw4 <= 16 || bh4 <= 16 || b->max_ytx == TX_64X64\0" as *const u8
                    as *const core::ffi::c_char,
            );
        } else {
        };
        let mut y: i32 = 0;
        let mut x: i32 = 0;
        let mut y_off: i32 = 0;
        let mut x_off: i32 = 0;
        let ytx: *const TxfmInfo = &*dav1d_txfm_dimensions
            .as_ptr()
            .offset((*b).c2rust_unnamed.c2rust_unnamed_0.max_ytx as isize)
            as *const TxfmInfo;
        y = 0;
        y_off = 0;
        while y < bh4 {
            x = 0;
            x_off = 0;
            while x < bw4 {
                read_tx_tree(
                    t,
                    (*b).c2rust_unnamed.c2rust_unnamed_0.max_ytx as RectTxfmSize,
                    0,
                    tx_split.as_mut_ptr(),
                    x_off,
                    y_off,
                );
                (*t).bx += (*ytx).w as i32;
                x += (*ytx).w as i32;
                x_off += 1;
            }
            (*t).bx -= x;
            (*t).by += (*ytx).h as i32;
            y += (*ytx).h as i32;
            y_off += 1;
        }
        (*t).by -= y;
        if 0 != 0
            && (*(*f).frame_hdr).frame_offset as i32 == 2
            && (*t).by >= 0
            && (*t).by < 4
            && (*t).bx >= 8
            && (*t).bx < 12
        {
            printf(
                b"Post-vartxtree[%x/%x]: r=%d\n\0" as *const u8 as *const core::ffi::c_char,
                tx_split[0] as i32,
                tx_split[1] as i32,
                (*(*t).ts).msac.rng,
            );
        }
        (*b).uvtx = dav1d_max_txfm_size_for_bs[bs as usize][(*f).cur.p.layout as usize];
    }
    if (tx_split[0] as i32 & !(0x33) != 0) as i32 as core::ffi::c_long != 0 {
        crate::platform::assertion(
            (::core::mem::transmute::<[u8; 16], [core::ffi::c_char; 16]>(*b"read_vartx_tree\0"))
                .as_ptr(),
            b"decode.c\0" as *const u8 as *const core::ffi::c_char,
            489,
            b"!(tx_split[0] & ~0x33)\0" as *const u8 as *const core::ffi::c_char,
        );
    } else {
    };
    (*b).c2rust_unnamed.c2rust_unnamed_0.tx_split0 = tx_split[0] as u8;
    (*b).c2rust_unnamed.c2rust_unnamed_0.tx_split1 = tx_split[1];
}
#[inline]
unsafe extern "C" fn get_prev_frame_segid(
    f: *const Dav1dFrameContext,
    by: i32,
    bx: i32,
    w4: i32,
    mut h4: i32,
    mut ref_seg_map: *const u8,
    stride: isize,
) -> u32 {
    if !((*(*f).frame_hdr).primary_ref_frame as i32 != 7) as i32 as core::ffi::c_long != 0 {
        crate::platform::assertion(
            (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                *b"get_prev_frame_segid\0",
            ))
            .as_ptr(),
            b"decode.c\0" as *const u8 as *const core::ffi::c_char,
            500,
            b"f->frame_hdr->primary_ref_frame != DAV1D_PRIMARY_REF_NONE\0" as *const u8
                as *const core::ffi::c_char,
        );
    } else {
    };
    let mut seg_id: u32 = 8 as u32;
    ref_seg_map = ref_seg_map.offset((by as isize * stride + bx as isize) as isize);
    loop {
        let mut x: i32 = 0;
        while x < w4 {
            seg_id = imin(seg_id as i32, *ref_seg_map.offset(x as isize) as i32) as u32;
            x += 1;
        }
        ref_seg_map = ref_seg_map.offset(stride as isize);
        h4 -= 1;
        if !(h4 > 0 && seg_id != 0) {
            break;
        }
    }
    if !(seg_id < 8 as u32) as i32 as core::ffi::c_long != 0 {
        crate::platform::assertion(
            (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                *b"get_prev_frame_segid\0",
            ))
            .as_ptr(),
            b"decode.c\0" as *const u8 as *const core::ffi::c_char,
            509,
            b"seg_id < 8\0" as *const u8 as *const core::ffi::c_char,
        );
    } else {
    };
    return seg_id;
}
#[inline]
unsafe extern "C" fn splat_oneref_mv(
    c: *const Dav1dContext,
    t: *mut Dav1dTaskContext,
    bs: BlockSize,
    b: *const Av1Block,
    bw4: i32,
    bh4: i32,
) {
    let mode: InterPredMode = (*b).c2rust_unnamed.c2rust_unnamed_0.inter_mode as InterPredMode;
    let tmpl: crate::platform::Aligned16<refmvs_block> = crate::platform::Aligned16({
        let mut init = refmvs_block {
            mv: refmvs_mvpair {
                mv: [
                    (*b).c2rust_unnamed
                        .c2rust_unnamed_0
                        .c2rust_unnamed
                        .c2rust_unnamed
                        .mv[0],
                    mv {
                        c2rust_unnamed: mv_yx { y: 0, x: 0 },
                    },
                ],
            },
            ref_0: refmvs_refpair {
                ref_0: [
                    ((*b).c2rust_unnamed.c2rust_unnamed_0.ref_0[0] as i32 + 1) as i8,
                    (if (*b).c2rust_unnamed.c2rust_unnamed_0.interintra_type as i32 != 0 {
                        0
                    } else {
                        -1
                    }) as i8,
                ],
            },
            bs: bs as u8,
            mf: ((mode as u32 == GLOBALMV as i32 as u32 && imin(bw4, bh4) >= 2) as i32
                | (mode as u32 == NEWMV as i32 as u32) as i32 * 2) as u8,
        };
        init
    });
    ((*c).refmvs_dsp.splat_mv).expect("non-null function pointer")(
        &raw mut *((*t).rt.r)
            .as_mut_ptr()
            .offset((((*t).by & 31) + 5) as isize),
        &tmpl.0,
        (*t).bx,
        bw4,
        bh4,
    );
}
#[inline]
unsafe extern "C" fn splat_intrabc_mv(
    c: *const Dav1dContext,
    t: *mut Dav1dTaskContext,
    bs: BlockSize,
    b: *const Av1Block,
    bw4: i32,
    bh4: i32,
) {
    let tmpl: crate::platform::Aligned16<refmvs_block> = crate::platform::Aligned16({
        let mut init = refmvs_block {
            mv: refmvs_mvpair {
                mv: [
                    (*b).c2rust_unnamed
                        .c2rust_unnamed_0
                        .c2rust_unnamed
                        .c2rust_unnamed
                        .mv[0],
                    mv {
                        c2rust_unnamed: mv_yx { y: 0, x: 0 },
                    },
                ],
            },
            ref_0: refmvs_refpair {
                ref_0: [0 as i8, -1 as i8],
            },
            bs: bs as u8,
            mf: 0 as u8,
        };
        init
    });
    ((*c).refmvs_dsp.splat_mv).expect("non-null function pointer")(
        &raw mut *((*t).rt.r)
            .as_mut_ptr()
            .offset((((*t).by & 31) + 5) as isize),
        &tmpl.0,
        (*t).bx,
        bw4,
        bh4,
    );
}
#[inline]
unsafe extern "C" fn splat_tworef_mv(
    c: *const Dav1dContext,
    t: *mut Dav1dTaskContext,
    bs: BlockSize,
    b: *const Av1Block,
    bw4: i32,
    bh4: i32,
) {
    if !(bw4 >= 2 && bh4 >= 2) as i32 as core::ffi::c_long != 0 {
        crate::platform::assertion(
            (::core::mem::transmute::<[u8; 16], [core::ffi::c_char; 16]>(*b"splat_tworef_mv\0"))
                .as_ptr(),
            b"decode.c\0" as *const u8 as *const core::ffi::c_char,
            551,
            b"bw4 >= 2 && bh4 >= 2\0" as *const u8 as *const core::ffi::c_char,
        );
    } else {
    };
    let mode: CompInterPredMode =
        (*b).c2rust_unnamed.c2rust_unnamed_0.inter_mode as CompInterPredMode;
    let tmpl: crate::platform::Aligned16<refmvs_block> = crate::platform::Aligned16({
        let mut init = refmvs_block {
            mv: refmvs_mvpair {
                mv: [
                    (*b).c2rust_unnamed
                        .c2rust_unnamed_0
                        .c2rust_unnamed
                        .c2rust_unnamed
                        .mv[0],
                    (*b).c2rust_unnamed
                        .c2rust_unnamed_0
                        .c2rust_unnamed
                        .c2rust_unnamed
                        .mv[1],
                ],
            },
            ref_0: refmvs_refpair {
                ref_0: [
                    ((*b).c2rust_unnamed.c2rust_unnamed_0.ref_0[0] as i32 + 1) as i8,
                    ((*b).c2rust_unnamed.c2rust_unnamed_0.ref_0[1] as i32 + 1) as i8,
                ],
            },
            bs: bs as u8,
            mf: ((mode as u32 == GLOBALMV_GLOBALMV as i32 as u32) as i32
                | (1 << mode as u32 & 0xbc != 0) as i32 * 2) as u8,
        };
        init
    });
    ((*c).refmvs_dsp.splat_mv).expect("non-null function pointer")(
        &raw mut *((*t).rt.r)
            .as_mut_ptr()
            .offset((((*t).by & 31) + 5) as isize),
        &tmpl.0,
        (*t).bx,
        bw4,
        bh4,
    );
}
#[inline]
unsafe extern "C" fn splat_intraref(
    c: *const Dav1dContext,
    t: *mut Dav1dTaskContext,
    bs: BlockSize,
    bw4: i32,
    bh4: i32,
) {
    let tmpl: crate::platform::Aligned16<refmvs_block> = crate::platform::Aligned16({
        let mut init = refmvs_block {
            mv: refmvs_mvpair {
                mv: [
                    mv { n: INVALID_MV },
                    mv {
                        c2rust_unnamed: mv_yx { y: 0, x: 0 },
                    },
                ],
            },
            ref_0: refmvs_refpair {
                ref_0: [0 as i8, -1 as i8],
            },
            bs: bs as u8,
            mf: 0 as u8,
        };
        init
    });
    ((*c).refmvs_dsp.splat_mv).expect("non-null function pointer")(
        &raw mut *((*t).rt.r)
            .as_mut_ptr()
            .offset((((*t).by & 31) + 5) as isize),
        &tmpl.0,
        (*t).bx,
        bw4,
        bh4,
    );
}
unsafe extern "C" fn mc_lowest_px(
    dst: *mut i32,
    by4: i32,
    bh4: i32,
    mvy: i32,
    ss_ver: i32,
    smp: *const ScalableMotionParams,
) {
    let v_mul: i32 = 4 >> ss_ver;
    if (*smp).scale == 0 {
        let my: i32 = mvy >> 3 + ss_ver;
        let dy: i32 = mvy & 15 >> (ss_ver == 0) as i32;
        *dst = imax(*dst, (by4 + bh4) * v_mul + my + 4 * (dy != 0) as i32);
    } else {
        let mut y: i32 = (by4 * v_mul << 4) + mvy * (1 << (ss_ver == 0) as i32);
        let tmp: i64 = y as i64 * (*smp).scale as i64 + (((*smp).scale - 0x4000) * 8) as i64;
        y = apply_sign64((llabs(tmp as i64) + 128 as i64 >> 8) as i32, tmp) + 32;
        let bottom: i32 = (y + (bh4 * v_mul - 1) * (*smp).step >> 10) + 1 + 4;
        *dst = imax(*dst, bottom);
    };
}
#[inline(always)]
unsafe extern "C" fn affine_lowest_px(
    t: *mut Dav1dTaskContext,
    dst: *mut i32,
    b_dim: *const u8,
    wmp: *const Dav1dWarpedMotionParams,
    ss_ver: i32,
    ss_hor: i32,
) {
    let h_mul: i32 = 4 >> ss_hor;
    let v_mul: i32 = 4 >> ss_ver;
    if !(*b_dim.offset(0) as i32 * h_mul & 7 == 0 && *b_dim.offset(1) as i32 * v_mul & 7 == 0)
        as i32 as core::ffi::c_long
        != 0
    {
        crate::platform::assertion(
            (::core::mem::transmute::<[u8; 17], [core::ffi::c_char; 17]>(*b"affine_lowest_px\0"))
                .as_ptr(),
            b"decode.c\0" as *const u8 as *const core::ffi::c_char,
            599,
            b"!((b_dim[0] * h_mul) & 7) && !((b_dim[1] * v_mul) & 7)\0" as *const u8
                as *const core::ffi::c_char,
        );
    } else {
    };
    let mat: *const i32 = ((*wmp).matrix).as_ptr();
    let y: i32 = *b_dim.offset(1) as i32 * v_mul - 8;
    let src_y: i32 = (*t).by * 4 + ((y + 4) << ss_ver);
    let mat5_y: i64 = *mat.offset(5) as i64 * src_y as i64 + *mat.offset(1) as i64;
    let mut x: i32 = 0;
    while x < *b_dim.offset(0) as i32 * h_mul {
        let src_x: i32 = (*t).bx * 4 + ((x + 4) << ss_hor);
        let mvy: i64 = *mat.offset(4) as i64 * src_x as i64 + mat5_y >> ss_ver;
        let dy: i32 = (mvy >> 16) as i32 - 4;
        *dst = imax(*dst, dy + 4 + 8);
        x += imax(8, *b_dim.offset(0) as i32 * h_mul - 8);
    }
}
#[inline(never)]
unsafe extern "C" fn affine_lowest_px_luma(
    t: *mut Dav1dTaskContext,
    dst: *mut i32,
    b_dim: *const u8,
    wmp: *const Dav1dWarpedMotionParams,
) {
    affine_lowest_px(t, dst, b_dim, wmp, 0, 0);
}
#[inline(never)]
unsafe extern "C" fn affine_lowest_px_chroma(
    t: *mut Dav1dTaskContext,
    dst: *mut i32,
    b_dim: *const u8,
    wmp: *const Dav1dWarpedMotionParams,
) {
    let f: *const Dav1dFrameContext = (*t).f;
    if !((*f).cur.p.layout as u32 != DAV1D_PIXEL_LAYOUT_I400 as i32 as u32) as i32
        as core::ffi::c_long
        != 0
    {
        crate::platform::assertion(
            (::core::mem::transmute::<[u8; 24], [core::ffi::c_char; 24]>(
                *b"affine_lowest_px_chroma\0",
            ))
            .as_ptr(),
            b"decode.c\0" as *const u8 as *const core::ffi::c_char,
            628,
            b"f->cur.p.layout != DAV1D_PIXEL_LAYOUT_I400\0" as *const u8
                as *const core::ffi::c_char,
        );
    } else {
    };
    if (*f).cur.p.layout as u32 == DAV1D_PIXEL_LAYOUT_I444 as i32 as u32 {
        affine_lowest_px_luma(t, dst, b_dim, wmp);
    } else {
        affine_lowest_px(
            t,
            dst,
            b_dim,
            wmp,
            ((*f).cur.p.layout as u32 & DAV1D_PIXEL_LAYOUT_I420 as i32 as u32) as i32,
            1,
        );
    };
}
unsafe extern "C" fn obmc_lowest_px(
    t: *mut Dav1dTaskContext,
    dst: *mut [i32; 2],
    is_chroma: i32,
    b_dim: *const u8,
    bx4: i32,
    by4: i32,
    w4: i32,
    h4: i32,
) {
    if !((*t).bx & 1 == 0 && (*t).by & 1 == 0) as i32 as core::ffi::c_long != 0 {
        crate::platform::assertion(
            (::core::mem::transmute::<[u8; 15], [core::ffi::c_char; 15]>(*b"obmc_lowest_px\0"))
                .as_ptr(),
            b"decode.c\0" as *const u8 as *const core::ffi::c_char,
            640,
            b"!(t->bx & 1) && !(t->by & 1)\0" as *const u8 as *const core::ffi::c_char,
        );
    } else {
    };
    let f: *const Dav1dFrameContext = (*t).f;
    let mut r: *mut *mut refmvs_block = &raw mut *((*t).rt.r)
        .as_mut_ptr()
        .offset((((*t).by & 31) + 5) as isize)
        as *mut *mut refmvs_block;
    let ss_ver: i32 = (is_chroma != 0
        && (*f).cur.p.layout as u32 == DAV1D_PIXEL_LAYOUT_I420 as i32 as u32)
        as i32;
    let ss_hor: i32 = (is_chroma != 0
        && (*f).cur.p.layout as u32 != DAV1D_PIXEL_LAYOUT_I444 as i32 as u32)
        as i32;
    let h_mul: i32 = 4 >> ss_hor;
    let v_mul: i32 = 4 >> ss_ver;
    if (*t).by > (*(*t).ts).tiling.row_start
        && (is_chroma == 0
            || *b_dim.offset(0) as i32 * h_mul + *b_dim.offset(1) as i32 * v_mul >= 16)
    {
        let mut i: i32 = 0;
        let mut x: i32 = 0;
        while x < w4 && i < imin(*b_dim.offset(2) as i32, 4) {
            let a_r: *const refmvs_block = &raw mut *(*r.offset(-1 as isize))
                .offset(((*t).bx + x + 1) as isize)
                as *mut refmvs_block;
            let a_b_dim: *const u8 = (dav1d_block_dimensions[(*a_r).bs as usize]).as_ptr();
            if (*a_r).ref_0.ref_0[0] as i32 > 0 {
                let oh4: i32 = imin(*b_dim.offset(1) as i32, 16) as i32 >> 1;
                mc_lowest_px(
                    &raw mut *(*dst
                        .offset((*((*a_r).ref_0.ref_0).as_ptr().offset(0) as i32 - 1) as isize))
                    .as_mut_ptr()
                    .offset(is_chroma as isize),
                    (*t).by,
                    oh4 * 3 + 3 >> 2,
                    (*a_r).mv.mv[0].c2rust_unnamed.y as i32,
                    ss_ver,
                    &*(*((*f).svc)
                        .as_ptr()
                        .offset((*((*a_r).ref_0.ref_0).as_ptr().offset(0) as i32 - 1) as isize))
                    .as_ptr()
                    .offset(1),
                );
                i += 1;
            }
            x += imax(*a_b_dim.offset(0) as i32, 2);
        }
    }
    if (*t).bx > (*(*t).ts).tiling.col_start {
        let mut i_0: i32 = 0;
        let mut y: i32 = 0;
        while y < h4 && i_0 < imin(*b_dim.offset(3) as i32, 4) {
            let l_r: *const refmvs_block = &raw mut *(*r.offset((y + 1) as isize))
                .offset(((*t).bx - 1) as isize)
                as *mut refmvs_block;
            let l_b_dim: *const u8 = (dav1d_block_dimensions[(*l_r).bs as usize]).as_ptr();
            if (*l_r).ref_0.ref_0[0] as i32 > 0 {
                let oh4_0: i32 =
                    iclip(*l_b_dim.offset(1) as i32, 2, *b_dim.offset(1) as i32) as i32;
                mc_lowest_px(
                    &raw mut *(*dst
                        .offset((*((*l_r).ref_0.ref_0).as_ptr().offset(0) as i32 - 1) as isize))
                    .as_mut_ptr()
                    .offset(is_chroma as isize),
                    (*t).by + y,
                    oh4_0,
                    (*l_r).mv.mv[0].c2rust_unnamed.y as i32,
                    ss_ver,
                    &*(*((*f).svc)
                        .as_ptr()
                        .offset((*((*l_r).ref_0.ref_0).as_ptr().offset(0) as i32 - 1) as isize))
                    .as_ptr()
                    .offset(1),
                );
                i_0 += 1;
            }
            y += imax(*l_b_dim.offset(1) as i32, 2);
        }
    }
}
unsafe extern "C" fn decode_b(
    t: *mut Dav1dTaskContext,
    bl: BlockLevel,
    bs: BlockSize,
    bp: BlockPartition,
    intra_edge_flags: EdgeFlags,
) -> i32 {
    let ts: *mut Dav1dTileState = (*t).ts;
    let f: *const Dav1dFrameContext = (*t).f;
    let mut b_mem: Av1Block = Av1Block {
        bl: 0,
        bs: 0,
        bp: 0,
        intra: 0,
        seg_id: 0,
        skip_mode: 0,
        skip: 0,
        uvtx: 0,
        c2rust_unnamed: Av1BlockPrediction {
            c2rust_unnamed: Av1BlockIntra {
                y_mode: 0,
                uv_mode: 0,
                tx: 0,
                pal_sz: [0; 2],
                y_angle: 0,
                uv_angle: 0,
                cfl_alpha: [0; 2],
            },
        },
    };
    let b: *mut Av1Block = if (*t).frame_thread.pass != 0 {
        &raw mut *((*f).frame_thread.b)
            .offset(((*t).by as isize * (*f).b4_stride + (*t).bx as isize) as isize)
            as *mut Av1Block
    } else {
        &raw mut b_mem
    };
    let b_dim: *const u8 = (dav1d_block_dimensions[bs as usize]).as_ptr();
    let bx4: i32 = (*t).bx & 31;
    let by4: i32 = (*t).by & 31;
    let ss_ver: i32 = ((*f).cur.p.layout as u32 == DAV1D_PIXEL_LAYOUT_I420 as i32 as u32) as i32;
    let ss_hor: i32 = ((*f).cur.p.layout as u32 != DAV1D_PIXEL_LAYOUT_I444 as i32 as u32) as i32;
    let cbx4: i32 = bx4 >> ss_hor;
    let cby4: i32 = by4 >> ss_ver;
    let bw4: i32 = *b_dim.offset(0) as i32;
    let bh4: i32 = *b_dim.offset(1) as i32;
    let w4: i32 = imin(bw4, (*f).bw - (*t).bx) as i32;
    let h4: i32 = imin(bh4, (*f).bh - (*t).by) as i32;
    let cbw4: i32 = bw4 + ss_hor >> ss_hor;
    let cbh4: i32 = bh4 + ss_ver >> ss_ver;
    let have_left: i32 = ((*t).bx > (*ts).tiling.col_start) as i32;
    let have_top: i32 = ((*t).by > (*ts).tiling.row_start) as i32;
    let has_chroma: i32 = ((*f).cur.p.layout as u32 != DAV1D_PIXEL_LAYOUT_I400 as i32 as u32
        && (bw4 > ss_hor || (*t).bx & 1 != 0)
        && (bh4 > ss_ver || (*t).by & 1 != 0)) as i32;
    if (*t).frame_thread.pass == 2 {
        if (*b).intra != 0 {
            ((*f).bd_fn.recon_b_intra).expect("non-null function pointer")(
                t,
                bs,
                intra_edge_flags,
                b,
            );
            let y_mode_nofilt: IntraPredMode =
                (if (*b).c2rust_unnamed.c2rust_unnamed.y_mode as i32 == FILTER_PRED as i32 {
                    DC_PRED as i32
                } else {
                    (*b).c2rust_unnamed.c2rust_unnamed.y_mode as i32
                }) as IntraPredMode;
            let mut edge: *mut BlockContext = (*t).a;
            let mut i: i32 = 0;
            let mut off: i32 = bx4;
            while i < 2 {
                match *b_dim.offset((2 + i) as isize) as i32 {
                    0 => {
                        (*(&raw mut *((*edge).mode).as_mut_ptr().offset(off as isize) as *mut u8
                            as *mut alias8))
                            .u8_0 = (y_mode_nofilt as u32).wrapping_mul(0x1 as u32) as u8;
                        (*(&raw mut *((*edge).intra).as_mut_ptr().offset(off as isize) as *mut u8
                            as *mut alias8))
                            .u8_0 = (1 * 0x1) as u8;
                    }
                    1 => {
                        (*(&raw mut *((*edge).mode).as_mut_ptr().offset(off as isize) as *mut u8
                            as *mut alias16))
                            .u16_0 = (y_mode_nofilt as u32).wrapping_mul(0x101 as u32) as u16;
                        (*(&raw mut *((*edge).intra).as_mut_ptr().offset(off as isize) as *mut u8
                            as *mut alias16))
                            .u16_0 = (1 * 0x101) as u16;
                    }
                    2 => {
                        (*(&raw mut *((*edge).mode).as_mut_ptr().offset(off as isize) as *mut u8
                            as *mut alias32))
                            .u32_0 = (y_mode_nofilt as u32).wrapping_mul(0x1010101 as u32) as u32;
                        (*(&raw mut *((*edge).intra).as_mut_ptr().offset(off as isize) as *mut u8
                            as *mut alias32))
                            .u32_0 = (1 as u32).wrapping_mul(0x1010101 as u32) as u32;
                    }
                    3 => {
                        (*(&raw mut *((*edge).mode).as_mut_ptr().offset(off as isize) as *mut u8
                            as *mut alias64))
                            .u64_0 =
                            (y_mode_nofilt as u64).wrapping_mul(0x101010101010101 as u64) as u64;
                        (*(&raw mut *((*edge).intra).as_mut_ptr().offset(off as isize) as *mut u8
                            as *mut alias64))
                            .u64_0 = (1 as u64).wrapping_mul(0x101010101010101 as u64) as u64;
                    }
                    4 => {
                        memset(
                            &raw mut *((*edge).mode).as_mut_ptr().offset(off as isize) as *mut u8
                                as *mut core::ffi::c_void,
                            y_mode_nofilt as i32,
                            16 as usize,
                        );
                        memset(
                            &raw mut *((*edge).intra).as_mut_ptr().offset(off as isize) as *mut u8
                                as *mut core::ffi::c_void,
                            1,
                            16 as usize,
                        );
                    }
                    5 => {
                        memset(
                            &raw mut *((*edge).mode).as_mut_ptr().offset(off as isize) as *mut u8
                                as *mut core::ffi::c_void,
                            y_mode_nofilt as i32,
                            32 as usize,
                        );
                        memset(
                            &raw mut *((*edge).intra).as_mut_ptr().offset(off as isize) as *mut u8
                                as *mut core::ffi::c_void,
                            1,
                            32 as usize,
                        );
                    }
                    _ => {
                        if (0 == 0) as i32 as core::ffi::c_long != 0 {
                            crate::platform::assertion(
                                (::core::mem::transmute::<[u8; 9], [core::ffi::c_char; 9]>(
                                    *b"decode_b\0",
                                ))
                                .as_ptr(),
                                b"decode.c\0" as *const u8 as *const core::ffi::c_char,
                                717,
                                b"0\0" as *const u8 as *const core::ffi::c_char,
                            );
                        } else {
                        };
                    }
                }
                i += 1;
                off = by4;
                edge = &raw mut (*t).l;
            }
            if (*(*f).frame_hdr).frame_type as u32 & 1 as u32 != 0 {
                let r: *mut refmvs_block = &raw mut *(*((*t).rt.r)
                    .as_mut_ptr()
                    .offset((((*t).by & 31) + 5 + bh4 - 1) as isize))
                .offset((*t).bx as isize)
                    as *mut refmvs_block;
                let mut x: i32 = 0;
                while x < bw4 {
                    (*r.offset(x as isize)).ref_0.ref_0[0] = 0 as i8;
                    (*r.offset(x as isize)).bs = bs as u8;
                    x += 1;
                }
                let mut rr: *const *mut refmvs_block = &raw mut *((*t).rt.r)
                    .as_mut_ptr()
                    .offset((((*t).by & 31) + 5) as isize)
                    as *mut *mut refmvs_block;
                let mut y: i32 = 0;
                while y < bh4 - 1 {
                    (*(*rr.offset(y as isize)).offset(((*t).bx + bw4 - 1) as isize))
                        .ref_0
                        .ref_0[0] = 0 as i8;
                    (*(*rr.offset(y as isize)).offset(((*t).bx + bw4 - 1) as isize)).bs = bs as u8;
                    y += 1;
                }
            }
            if has_chroma != 0 {
                let mut uv_mode: u8 = (*b).c2rust_unnamed.c2rust_unnamed.uv_mode;
                (dav1d_memset_pow2[ulog2(cbw4 as u32) as usize])
                    .expect("non-null function pointer")(
                    &raw mut *((*(*t).a).uvmode).as_mut_ptr().offset(cbx4 as isize) as *mut u8
                        as *mut core::ffi::c_void,
                    uv_mode as i32,
                );
                (dav1d_memset_pow2[ulog2(cbh4 as u32) as usize])
                    .expect("non-null function pointer")(
                    &raw mut *((*t).l.uvmode).as_mut_ptr().offset(cby4 as isize) as *mut u8
                        as *mut core::ffi::c_void,
                    uv_mode as i32,
                );
            }
        } else {
            if (*(*f).frame_hdr).frame_type as u32 & 1 as u32 != 0
                && (*b).c2rust_unnamed.c2rust_unnamed_0.comp_type as i32 == COMP_INTER_NONE as i32
                && (*b).c2rust_unnamed.c2rust_unnamed_0.motion_mode as i32 == MM_WARP as i32
            {
                if (*b)
                    .c2rust_unnamed
                    .c2rust_unnamed_0
                    .c2rust_unnamed
                    .c2rust_unnamed_0
                    .matrix[0] as i32
                    == (i16::MIN as i32)
                {
                    (*t).warpmv.type_0 = DAV1D_WM_TYPE_IDENTITY;
                } else {
                    (*t).warpmv.type_0 = DAV1D_WM_TYPE_AFFINE;
                    (*t).warpmv.matrix[2] = ((*b)
                        .c2rust_unnamed
                        .c2rust_unnamed_0
                        .c2rust_unnamed
                        .c2rust_unnamed_0
                        .matrix[0] as i32
                        + 0x10000) as i32;
                    (*t).warpmv.matrix[3] = (*b)
                        .c2rust_unnamed
                        .c2rust_unnamed_0
                        .c2rust_unnamed
                        .c2rust_unnamed_0
                        .matrix[1] as i32;
                    (*t).warpmv.matrix[4] = (*b)
                        .c2rust_unnamed
                        .c2rust_unnamed_0
                        .c2rust_unnamed
                        .c2rust_unnamed_0
                        .matrix[2] as i32;
                    (*t).warpmv.matrix[5] = ((*b)
                        .c2rust_unnamed
                        .c2rust_unnamed_0
                        .c2rust_unnamed
                        .c2rust_unnamed_0
                        .matrix[3] as i32
                        + 0x10000) as i32;
                    dav1d_set_affine_mv2d(
                        bw4,
                        bh4,
                        (*b).c2rust_unnamed
                            .c2rust_unnamed_0
                            .c2rust_unnamed
                            .c2rust_unnamed_0
                            .mv2d as mv,
                        &raw mut (*t).warpmv,
                        (*t).bx,
                        (*t).by,
                    );
                    dav1d_get_shear_params(&raw mut (*t).warpmv);
                    if 0 != 0
                        && (*(*f).frame_hdr).frame_offset as i32 == 2
                        && (*t).by >= 0
                        && (*t).by < 4
                        && (*t).bx >= 8
                        && (*t).bx < 12
                    {
                        printf(
                            b"[ %c%x %c%x %c%x\n  %c%x %c%x %c%x ]\nalpha=%c%x, beta=%c%x, gamma=%c%x, delta=%c%x, mv=y:%d,x:%d\n\0"
                                as *const u8 as *const core::ffi::c_char,
                            if (*t).warpmv.matrix[0]
                                < 0
                            {
                                '-' as i32
                            } else {
                                ' ' as i32
                            },
                            abs((*t).warpmv.matrix[0]),
                            if (*t).warpmv.matrix[1]
                                < 0
                            {
                                '-' as i32
                            } else {
                                ' ' as i32
                            },
                            abs((*t).warpmv.matrix[1]),
                            if (*t).warpmv.matrix[2]
                                < 0
                            {
                                '-' as i32
                            } else {
                                ' ' as i32
                            },
                            abs((*t).warpmv.matrix[2]),
                            if (*t).warpmv.matrix[3]
                                < 0
                            {
                                '-' as i32
                            } else {
                                ' ' as i32
                            },
                            abs((*t).warpmv.matrix[3]),
                            if (*t).warpmv.matrix[4]
                                < 0
                            {
                                '-' as i32
                            } else {
                                ' ' as i32
                            },
                            abs((*t).warpmv.matrix[4]),
                            if (*t).warpmv.matrix[5]
                                < 0
                            {
                                '-' as i32
                            } else {
                                ' ' as i32
                            },
                            abs((*t).warpmv.matrix[5]),
                            if ((*t).warpmv.u.p.alpha as i32)
                                < 0
                            {
                                '-' as i32
                            } else {
                                ' ' as i32
                            },
                            abs((*t).warpmv.u.p.alpha as i32),
                            if ((*t).warpmv.u.p.beta as i32)
                                < 0
                            {
                                '-' as i32
                            } else {
                                ' ' as i32
                            },
                            abs((*t).warpmv.u.p.beta as i32),
                            if ((*t).warpmv.u.p.gamma as i32)
                                < 0
                            {
                                '-' as i32
                            } else {
                                ' ' as i32
                            },
                            abs((*t).warpmv.u.p.gamma as i32),
                            if ((*t).warpmv.u.p.delta as i32)
                                < 0
                            {
                                '-' as i32
                            } else {
                                ' ' as i32
                            },
                            abs((*t).warpmv.u.p.delta as i32),
                            (*b)
                                .c2rust_unnamed
                                .c2rust_unnamed_0
                                .c2rust_unnamed
                                .c2rust_unnamed_0
                                .mv2d
                                .c2rust_unnamed
                                .y as i32,
                            (*b)
                                .c2rust_unnamed
                                .c2rust_unnamed_0
                                .c2rust_unnamed
                                .c2rust_unnamed_0
                                .mv2d
                                .c2rust_unnamed
                                .x as i32,
                        );
                    }
                }
            }
            if ((*f).bd_fn.recon_b_inter).expect("non-null function pointer")(t, bs, b) != 0 {
                return -1;
            }
            let filter: *const u8 =
                (dav1d_filter_dir[(*b).c2rust_unnamed.c2rust_unnamed_0.filter2d as usize]).as_ptr();
            let mut edge_0: *mut BlockContext = (*t).a;
            let mut i_0: i32 = 0;
            let mut off_0: i32 = bx4;
            while i_0 < 2 {
                match *b_dim.offset((2 + i_0) as isize) as i32 {
                    0 => {
                        (*(&raw mut *(*((*edge_0).filter).as_mut_ptr().offset(0))
                            .as_mut_ptr()
                            .offset(off_0 as isize) as *mut u8
                            as *mut alias8))
                            .u8_0 = (*filter.offset(0) as i32 * 0x1) as u8;
                        (*(&raw mut *(*((*edge_0).filter).as_mut_ptr().offset(1))
                            .as_mut_ptr()
                            .offset(off_0 as isize) as *mut u8
                            as *mut alias8))
                            .u8_0 = (*filter.offset(1) as i32 * 0x1) as u8;
                        (*(&raw mut *((*edge_0).intra).as_mut_ptr().offset(off_0 as isize)
                            as *mut u8 as *mut alias8))
                            .u8_0 = (0 * 0x1) as u8;
                    }
                    1 => {
                        (*(&raw mut *(*((*edge_0).filter).as_mut_ptr().offset(0))
                            .as_mut_ptr()
                            .offset(off_0 as isize) as *mut u8
                            as *mut alias16))
                            .u16_0 = (*filter.offset(0) as i32 * 0x101) as u16;
                        (*(&raw mut *(*((*edge_0).filter).as_mut_ptr().offset(1))
                            .as_mut_ptr()
                            .offset(off_0 as isize) as *mut u8
                            as *mut alias16))
                            .u16_0 = (*filter.offset(1) as i32 * 0x101) as u16;
                        (*(&raw mut *((*edge_0).intra).as_mut_ptr().offset(off_0 as isize)
                            as *mut u8 as *mut alias16))
                            .u16_0 = (0 * 0x101) as u16;
                    }
                    2 => {
                        (*(&raw mut *(*((*edge_0).filter).as_mut_ptr().offset(0))
                            .as_mut_ptr()
                            .offset(off_0 as isize) as *mut u8
                            as *mut alias32))
                            .u32_0 =
                            (*filter.offset(0) as u32).wrapping_mul(0x1010101 as u32) as u32;
                        (*(&raw mut *(*((*edge_0).filter).as_mut_ptr().offset(1))
                            .as_mut_ptr()
                            .offset(off_0 as isize) as *mut u8
                            as *mut alias32))
                            .u32_0 =
                            (*filter.offset(1) as u32).wrapping_mul(0x1010101 as u32) as u32;
                        (*(&raw mut *((*edge_0).intra).as_mut_ptr().offset(off_0 as isize)
                            as *mut u8 as *mut alias32))
                            .u32_0 = (0 as u32).wrapping_mul(0x1010101 as u32) as u32;
                    }
                    3 => {
                        (*(&raw mut *(*((*edge_0).filter).as_mut_ptr().offset(0))
                            .as_mut_ptr()
                            .offset(off_0 as isize) as *mut u8
                            as *mut alias64))
                            .u64_0 = (*filter.offset(0) as u64)
                            .wrapping_mul(0x101010101010101 as u64)
                            as u64;
                        (*(&raw mut *(*((*edge_0).filter).as_mut_ptr().offset(1))
                            .as_mut_ptr()
                            .offset(off_0 as isize) as *mut u8
                            as *mut alias64))
                            .u64_0 = (*filter.offset(1) as u64)
                            .wrapping_mul(0x101010101010101 as u64)
                            as u64;
                        (*(&raw mut *((*edge_0).intra).as_mut_ptr().offset(off_0 as isize)
                            as *mut u8 as *mut alias64))
                            .u64_0 = (0 as u64).wrapping_mul(0x101010101010101 as u64) as u64;
                    }
                    4 => {
                        memset(
                            &raw mut *(*((*edge_0).filter).as_mut_ptr().offset(0))
                                .as_mut_ptr()
                                .offset(off_0 as isize) as *mut u8
                                as *mut core::ffi::c_void,
                            *filter.offset(0) as i32,
                            16 as usize,
                        );
                        memset(
                            &raw mut *(*((*edge_0).filter).as_mut_ptr().offset(1))
                                .as_mut_ptr()
                                .offset(off_0 as isize) as *mut u8
                                as *mut core::ffi::c_void,
                            *filter.offset(1) as i32,
                            16 as usize,
                        );
                        memset(
                            &raw mut *((*edge_0).intra).as_mut_ptr().offset(off_0 as isize)
                                as *mut u8 as *mut core::ffi::c_void,
                            0,
                            16 as usize,
                        );
                    }
                    5 => {
                        memset(
                            &raw mut *(*((*edge_0).filter).as_mut_ptr().offset(0))
                                .as_mut_ptr()
                                .offset(off_0 as isize) as *mut u8
                                as *mut core::ffi::c_void,
                            *filter.offset(0) as i32,
                            32 as usize,
                        );
                        memset(
                            &raw mut *(*((*edge_0).filter).as_mut_ptr().offset(1))
                                .as_mut_ptr()
                                .offset(off_0 as isize) as *mut u8
                                as *mut core::ffi::c_void,
                            *filter.offset(1) as i32,
                            32 as usize,
                        );
                        memset(
                            &raw mut *((*edge_0).intra).as_mut_ptr().offset(off_0 as isize)
                                as *mut u8 as *mut core::ffi::c_void,
                            0,
                            32 as usize,
                        );
                    }
                    _ => {
                        if (0 == 0) as i32 as core::ffi::c_long != 0 {
                            crate::platform::assertion(
                                (::core::mem::transmute::<[u8; 9], [core::ffi::c_char; 9]>(
                                    *b"decode_b\0",
                                ))
                                .as_ptr(),
                                b"decode.c\0" as *const u8 as *const core::ffi::c_char,
                                780,
                                b"0\0" as *const u8 as *const core::ffi::c_char,
                            );
                        } else {
                        };
                    }
                }
                i_0 += 1;
                off_0 = by4;
                edge_0 = &raw mut (*t).l;
            }
            if (*(*f).frame_hdr).frame_type as u32 & 1 as u32 != 0 {
                let r_0: *mut refmvs_block = &raw mut *(*((*t).rt.r)
                    .as_mut_ptr()
                    .offset((((*t).by & 31) + 5 + bh4 - 1) as isize))
                .offset((*t).bx as isize)
                    as *mut refmvs_block;
                let ref1: i32 = (*b).c2rust_unnamed.c2rust_unnamed_0.ref_0[0] as i32 + 1;
                let mv1: mv = (*b)
                    .c2rust_unnamed
                    .c2rust_unnamed_0
                    .c2rust_unnamed
                    .c2rust_unnamed
                    .mv[0];
                let mut x_0: i32 = 0;
                while x_0 < bw4 {
                    (*r_0.offset(x_0 as isize)).ref_0.ref_0[0] = ref1 as i8;
                    (*r_0.offset(x_0 as isize)).mv.mv[0] = mv1 as mv;
                    (*r_0.offset(x_0 as isize)).bs = bs as u8;
                    x_0 += 1;
                }
                let mut rr_0: *const *mut refmvs_block = &raw mut *((*t).rt.r)
                    .as_mut_ptr()
                    .offset((((*t).by & 31) + 5) as isize)
                    as *mut *mut refmvs_block;
                let mut y_0: i32 = 0;
                while y_0 < bh4 - 1 {
                    (*(*rr_0.offset(y_0 as isize)).offset(((*t).bx + bw4 - 1) as isize))
                        .ref_0
                        .ref_0[0] = ref1 as i8;
                    (*(*rr_0.offset(y_0 as isize)).offset(((*t).bx + bw4 - 1) as isize))
                        .mv
                        .mv[0] = mv1 as mv;
                    (*(*rr_0.offset(y_0 as isize)).offset(((*t).bx + bw4 - 1) as isize)).bs =
                        bs as u8;
                    y_0 += 1;
                }
            }
            if has_chroma != 0 {
                (dav1d_memset_pow2[ulog2(cbw4 as u32) as usize])
                    .expect("non-null function pointer")(
                    &raw mut *((*(*t).a).uvmode).as_mut_ptr().offset(cbx4 as isize) as *mut u8
                        as *mut core::ffi::c_void,
                    DC_PRED as i32,
                );
                (dav1d_memset_pow2[ulog2(cbh4 as u32) as usize])
                    .expect("non-null function pointer")(
                    &raw mut *((*t).l.uvmode).as_mut_ptr().offset(cby4 as isize) as *mut u8
                        as *mut core::ffi::c_void,
                    DC_PRED as i32,
                );
            }
        }
        return 0;
    }
    let cw4: i32 = w4 + ss_hor >> ss_hor;
    let ch4: i32 = h4 + ss_ver >> ss_ver;
    (*b).bl = bl as u8;
    (*b).bp = bp as u8;
    (*b).bs = bs as u8;
    let mut seg: *const Dav1dSegmentationData = 0 as *const Dav1dSegmentationData;
    let mut seg_pred: i32 = 0;
    if (*(*f).frame_hdr).segmentation.enabled != 0 {
        if (*(*f).frame_hdr).segmentation.update_map == 0 {
            if !((*f).prev_segmap).is_null() {
                let mut seg_id: u32 = get_prev_frame_segid(
                    f,
                    (*t).by,
                    (*t).bx,
                    w4,
                    h4,
                    (*f).prev_segmap,
                    (*f).b4_stride,
                );
                if seg_id >= 8 as u32 {
                    return -1;
                }
                (*b).seg_id = seg_id as u8;
            } else {
                (*b).seg_id = 0 as u8;
            }
            seg = &raw mut *((*(*f).frame_hdr).segmentation.seg_data.d)
                .as_mut_ptr()
                .offset((*b).seg_id as isize) as *mut Dav1dSegmentationData;
        } else if (*(*f).frame_hdr).segmentation.seg_data.preskip != 0 {
            if (*(*f).frame_hdr).segmentation.temporal as i32 != 0 && {
                seg_pred = crate::simd::msac::dav1d_msac_decode_bool_adapt(
                    &raw mut (*ts).msac,
                    ((*ts).cdf.m.seg_pred[((*(*t).a).seg_pred[bx4 as usize] as i32
                        + (*t).l.seg_pred[by4 as usize] as i32)
                        as usize])
                        .as_mut_ptr(),
                ) as i32;
                seg_pred != 0
            } {
                if !((*f).prev_segmap).is_null() {
                    let mut seg_id_0: u32 = get_prev_frame_segid(
                        f,
                        (*t).by,
                        (*t).bx,
                        w4,
                        h4,
                        (*f).prev_segmap,
                        (*f).b4_stride,
                    );
                    if seg_id_0 >= 8 as u32 {
                        return -1;
                    }
                    (*b).seg_id = seg_id_0 as u8;
                } else {
                    (*b).seg_id = 0 as u8;
                }
            } else {
                let mut seg_ctx: i32 = 0;
                let pred_seg_id: u32 = get_cur_frame_segid(
                    (*t).by,
                    (*t).bx,
                    have_top,
                    have_left,
                    &raw mut seg_ctx,
                    (*f).cur_segmap,
                    (*f).b4_stride,
                ) as u32;
                let diff: u32 = crate::simd::msac::dav1d_msac_decode_symbol_adapt8(
                    &raw mut (*ts).msac,
                    ((*ts).cdf.m.seg_id[seg_ctx as usize]).as_mut_ptr(),
                    (DAV1D_MAX_SEGMENTS - 1) as usize,
                ) as u32;
                let last_active_seg_id: u32 =
                    (*(*f).frame_hdr).segmentation.seg_data.last_active_segid as u32;
                (*b).seg_id = neg_deinterleave(
                    diff as i32,
                    pred_seg_id as i32,
                    last_active_seg_id.wrapping_add(1 as u32) as i32,
                ) as u8;
                if (*b).seg_id as u32 > last_active_seg_id {
                    (*b).seg_id = 0 as u8;
                }
                if (*b).seg_id as i32 >= DAV1D_MAX_SEGMENTS {
                    (*b).seg_id = 0 as u8;
                }
            }
            if 0 != 0
                && (*(*f).frame_hdr).frame_offset as i32 == 2
                && (*t).by >= 0
                && (*t).by < 4
                && (*t).bx >= 8
                && (*t).bx < 12
            {
                printf(
                    b"Post-segid[preskip;%d]: r=%d\n\0" as *const u8 as *const core::ffi::c_char,
                    (*b).seg_id as i32,
                    (*ts).msac.rng,
                );
            }
            seg = &raw mut *((*(*f).frame_hdr).segmentation.seg_data.d)
                .as_mut_ptr()
                .offset((*b).seg_id as isize) as *mut Dav1dSegmentationData;
        }
    } else {
        (*b).seg_id = 0 as u8;
    }
    if (seg.is_null() || (*seg).globalmv == 0 && (*seg).ref_0 as i32 == -1 && (*seg).skip == 0)
        && (*(*f).frame_hdr).skip_mode_enabled as i32 != 0
        && imin(bw4, bh4) > 1
    {
        let smctx: i32 =
            (*(*t).a).skip_mode[bx4 as usize] as i32 + (*t).l.skip_mode[by4 as usize] as i32;
        (*b).skip_mode = crate::simd::msac::dav1d_msac_decode_bool_adapt(
            &raw mut (*ts).msac,
            ((*ts).cdf.m.skip_mode[smctx as usize]).as_mut_ptr(),
        ) as u8;
        if 0 != 0
            && (*(*f).frame_hdr).frame_offset as i32 == 2
            && (*t).by >= 0
            && (*t).by < 4
            && (*t).bx >= 8
            && (*t).bx < 12
        {
            printf(
                b"Post-skipmode[%d]: r=%d\n\0" as *const u8 as *const core::ffi::c_char,
                (*b).skip_mode as i32,
                (*ts).msac.rng,
            );
        }
    } else {
        (*b).skip_mode = 0 as u8;
    }
    if (*b).skip_mode as i32 != 0 || !seg.is_null() && (*seg).skip as i32 != 0 {
        (*b).skip = 1 as u8;
    } else {
        let sctx: i32 = (*(*t).a).skip[bx4 as usize] as i32 + (*t).l.skip[by4 as usize] as i32;
        (*b).skip = crate::simd::msac::dav1d_msac_decode_bool_adapt(
            &raw mut (*ts).msac,
            ((*ts).cdf.m.skip[sctx as usize]).as_mut_ptr(),
        ) as u8;
        if 0 != 0
            && (*(*f).frame_hdr).frame_offset as i32 == 2
            && (*t).by >= 0
            && (*t).by < 4
            && (*t).bx >= 8
            && (*t).bx < 12
        {
            printf(
                b"Post-skip[%d]: r=%d\n\0" as *const u8 as *const core::ffi::c_char,
                (*b).skip as i32,
                (*ts).msac.rng,
            );
        }
    }
    if (*(*f).frame_hdr).segmentation.enabled as i32 != 0
        && (*(*f).frame_hdr).segmentation.update_map as i32 != 0
        && (*(*f).frame_hdr).segmentation.seg_data.preskip == 0
    {
        if (*b).skip == 0 && (*(*f).frame_hdr).segmentation.temporal as i32 != 0 && {
            seg_pred = crate::simd::msac::dav1d_msac_decode_bool_adapt(
                &raw mut (*ts).msac,
                ((*ts).cdf.m.seg_pred[((*(*t).a).seg_pred[bx4 as usize] as i32
                    + (*t).l.seg_pred[by4 as usize] as i32)
                    as usize])
                    .as_mut_ptr(),
            ) as i32;
            seg_pred != 0
        } {
            if !((*f).prev_segmap).is_null() {
                let mut seg_id_1: u32 = get_prev_frame_segid(
                    f,
                    (*t).by,
                    (*t).bx,
                    w4,
                    h4,
                    (*f).prev_segmap,
                    (*f).b4_stride,
                );
                if seg_id_1 >= 8 as u32 {
                    return -1;
                }
                (*b).seg_id = seg_id_1 as u8;
            } else {
                (*b).seg_id = 0 as u8;
            }
        } else {
            let mut seg_ctx_0: i32 = 0;
            let pred_seg_id_0: u32 = get_cur_frame_segid(
                (*t).by,
                (*t).bx,
                have_top,
                have_left,
                &raw mut seg_ctx_0,
                (*f).cur_segmap,
                (*f).b4_stride,
            ) as u32;
            if (*b).skip != 0 {
                (*b).seg_id = pred_seg_id_0 as u8;
            } else {
                let diff_0: u32 = crate::simd::msac::dav1d_msac_decode_symbol_adapt8(
                    &raw mut (*ts).msac,
                    ((*ts).cdf.m.seg_id[seg_ctx_0 as usize]).as_mut_ptr(),
                    (DAV1D_MAX_SEGMENTS - 1) as usize,
                ) as u32;
                let last_active_seg_id_0: u32 =
                    (*(*f).frame_hdr).segmentation.seg_data.last_active_segid as u32;
                (*b).seg_id = neg_deinterleave(
                    diff_0 as i32,
                    pred_seg_id_0 as i32,
                    last_active_seg_id_0.wrapping_add(1 as u32) as i32,
                ) as u8;
                if (*b).seg_id as u32 > last_active_seg_id_0 {
                    (*b).seg_id = 0 as u8;
                }
            }
            if (*b).seg_id as i32 >= DAV1D_MAX_SEGMENTS {
                (*b).seg_id = 0 as u8;
            }
        }
        seg = &raw mut *((*(*f).frame_hdr).segmentation.seg_data.d)
            .as_mut_ptr()
            .offset((*b).seg_id as isize) as *mut Dav1dSegmentationData;
        if 0 != 0
            && (*(*f).frame_hdr).frame_offset as i32 == 2
            && (*t).by >= 0
            && (*t).by < 4
            && (*t).bx >= 8
            && (*t).bx < 12
        {
            printf(
                b"Post-segid[postskip;%d]: r=%d\n\0" as *const u8 as *const core::ffi::c_char,
                (*b).seg_id as i32,
                (*ts).msac.rng,
            );
        }
    }
    if (*b).skip == 0 {
        let idx: i32 = if (*(*f).seq_hdr).sb128 as i32 != 0 {
            (((*t).bx & 16) >> 4) + (((*t).by & 16) >> 3)
        } else {
            0
        };
        if *((*t).cur_sb_cdef_idx_ptr).offset(idx as isize) as i32 == -1 {
            let v: i32 =
                dav1d_msac_decode_bools(&raw mut (*ts).msac, (*(*f).frame_hdr).cdef.n_bits as u32)
                    as i32;
            *((*t).cur_sb_cdef_idx_ptr).offset(idx as isize) = v as i8;
            if bw4 > 16 {
                *((*t).cur_sb_cdef_idx_ptr).offset((idx + 1) as isize) = v as i8;
            }
            if bh4 > 16 {
                *((*t).cur_sb_cdef_idx_ptr).offset((idx + 2) as isize) = v as i8;
            }
            if bw4 == 32 && bh4 == 32 {
                *((*t).cur_sb_cdef_idx_ptr).offset((idx + 3) as isize) = v as i8;
            }
            if 0 != 0
                && (*(*f).frame_hdr).frame_offset as i32 == 2
                && (*t).by >= 0
                && (*t).by < 4
                && (*t).bx >= 8
                && (*t).bx < 12
            {
                printf(
                    b"Post-cdef_idx[%d]: r=%d\n\0" as *const u8 as *const core::ffi::c_char,
                    *(*t).cur_sb_cdef_idx_ptr as i32,
                    (*ts).msac.rng,
                );
            }
        }
    }
    if ((*t).bx | (*t).by) & 31 >> ((*(*f).seq_hdr).sb128 == 0) as i32 == 0 {
        let prev_qidx: i32 = (*ts).last_qidx;
        let have_delta_q: i32 = ((*(*f).frame_hdr).delta.q.present as i32 != 0
            && (bs as u32
                != (if (*(*f).seq_hdr).sb128 as i32 != 0 {
                    BS_128x128 as i32
                } else {
                    BS_64x64 as i32
                }) as u32
                || (*b).skip == 0)) as i32;
        let mut prev_delta_lf: u32 = (*ts).last_delta_lf.u32_0;
        if have_delta_q != 0 {
            let mut delta_q: i32 = crate::simd::msac::dav1d_msac_decode_symbol_adapt4(
                &raw mut (*ts).msac,
                ((*ts).cdf.m.delta_q).as_mut_ptr(),
                3 as usize,
            ) as i32;
            if delta_q == 3 {
                let n_bits: i32 = (1 as u32)
                    .wrapping_add(dav1d_msac_decode_bools(&raw mut (*ts).msac, 3 as u32))
                    as i32;
                delta_q = (dav1d_msac_decode_bools(&raw mut (*ts).msac, n_bits as u32))
                    .wrapping_add(1 as u32)
                    .wrapping_add((1 << n_bits) as u32) as i32;
            }
            if delta_q != 0 {
                if crate::simd::msac::dav1d_msac_decode_bool_equi(&raw mut (*ts).msac) != 0 {
                    delta_q = -delta_q;
                }
                delta_q *= 1 << (*(*f).frame_hdr).delta.q.res_log2 as i32;
            }
            (*ts).last_qidx = iclip((*ts).last_qidx + delta_q, 1, 255);
            if have_delta_q != 0
                && 0 != 0
                && (*(*f).frame_hdr).frame_offset as i32 == 2
                && (*t).by >= 0
                && (*t).by < 4
                && (*t).bx >= 8
                && (*t).bx < 12
            {
                printf(
                    b"Post-delta_q[%d->%d]: r=%d\n\0" as *const u8 as *const core::ffi::c_char,
                    delta_q,
                    (*ts).last_qidx,
                    (*ts).msac.rng,
                );
            }
            if (*(*f).frame_hdr).delta.lf.present != 0 {
                let n_lfs: i32 = if (*(*f).frame_hdr).delta.lf.multi as i32 != 0 {
                    if (*f).cur.p.layout as u32 != DAV1D_PIXEL_LAYOUT_I400 as i32 as u32 {
                        4
                    } else {
                        2
                    }
                } else {
                    1
                };
                let mut i_1: i32 = 0;
                while i_1 < n_lfs {
                    let mut delta_lf: i32 = crate::simd::msac::dav1d_msac_decode_symbol_adapt4(
                        &raw mut (*ts).msac,
                        ((*ts).cdf.m.delta_lf
                            [(i_1 + (*(*f).frame_hdr).delta.lf.multi as i32) as usize])
                            .as_mut_ptr(),
                        3 as usize,
                    ) as i32;
                    if delta_lf == 3 {
                        let n_bits_0: i32 = (1 as u32)
                            .wrapping_add(dav1d_msac_decode_bools(&raw mut (*ts).msac, 3 as u32))
                            as i32;
                        delta_lf = (dav1d_msac_decode_bools(&raw mut (*ts).msac, n_bits_0 as u32))
                            .wrapping_add(1 as u32)
                            .wrapping_add((1 << n_bits_0) as u32)
                            as i32;
                    }
                    if delta_lf != 0 {
                        if crate::simd::msac::dav1d_msac_decode_bool_equi(&raw mut (*ts).msac) != 0
                        {
                            delta_lf = -delta_lf;
                        }
                        delta_lf *= 1 << (*(*f).frame_hdr).delta.lf.res_log2 as i32;
                    }
                    (*ts).last_delta_lf.i8_0[i_1 as usize] = iclip(
                        (*ts).last_delta_lf.i8_0[i_1 as usize] as i32 + delta_lf,
                        -63,
                        63,
                    ) as i8;
                    if have_delta_q != 0
                        && 0 != 0
                        && (*(*f).frame_hdr).frame_offset as i32 == 2
                        && (*t).by >= 0
                        && (*t).by < 4
                        && (*t).bx >= 8
                        && (*t).bx < 12
                    {
                        printf(
                            b"Post-delta_lf[%d:%d]: r=%d\n\0" as *const u8
                                as *const core::ffi::c_char,
                            i_1,
                            delta_lf,
                            (*ts).msac.rng,
                        );
                    }
                    i_1 += 1;
                }
            }
        }
        if (*ts).last_qidx == (*(*f).frame_hdr).quant.yac as i32 {
            (*ts).dq = ((*f).dq).as_ptr() as *const [[u16; 2]; 3];
        } else if (*ts).last_qidx != prev_qidx {
            init_quant_tables(
                (*f).seq_hdr,
                (*f).frame_hdr,
                (*ts).last_qidx,
                ((*ts).dqmem).as_mut_ptr() as *mut [[u16; 2]; 3],
            );
            (*ts).dq = ((*ts).dqmem).as_mut_ptr() as *const [[u16; 2]; 3];
        }
        if (*ts).last_delta_lf.u32_0 == 0 {
            (*ts).lflvl = ((*f).lf.lvl).as_ptr() as *const [[[u8; 2]; 8]; 4];
        } else if (*ts).last_delta_lf.u32_0 != prev_delta_lf {
            (*ts).lflvl = ((*ts).lflvlmem).as_mut_ptr() as *const [[[u8; 2]; 8]; 4];
            dav1d_calc_lf_values(
                ((*ts).lflvlmem).as_mut_ptr() as *mut [[[u8; 2]; 8]; 4],
                (*f).frame_hdr,
                ((*ts).last_delta_lf.i8_0).as_mut_ptr() as *const i8,
            );
        }
    }
    if (*b).skip_mode != 0 {
        (*b).intra = 0 as u8;
    } else if (*(*f).frame_hdr).frame_type as u32 & 1 as u32 != 0 {
        if !seg.is_null() && ((*seg).ref_0 as i32 >= 0 || (*seg).globalmv as i32 != 0) {
            (*b).intra = ((*seg).ref_0 == 0) as i32 as u8;
        } else {
            let ictx: i32 =
                get_intra_ctx((*t).a, &raw mut (*t).l, by4, bx4, have_top, have_left) as i32;
            (*b).intra = (crate::simd::msac::dav1d_msac_decode_bool_adapt(
                &raw mut (*ts).msac,
                ((*ts).cdf.m.intra[ictx as usize]).as_mut_ptr(),
            ) == 0) as i32 as u8;
            if 0 != 0
                && (*(*f).frame_hdr).frame_offset as i32 == 2
                && (*t).by >= 0
                && (*t).by < 4
                && (*t).bx >= 8
                && (*t).bx < 12
            {
                printf(
                    b"Post-intra[%d]: r=%d\n\0" as *const u8 as *const core::ffi::c_char,
                    (*b).intra as i32,
                    (*ts).msac.rng,
                );
            }
        }
    } else if (*(*f).frame_hdr).allow_intrabc != 0 {
        (*b).intra = (crate::simd::msac::dav1d_msac_decode_bool_adapt(
            &raw mut (*ts).msac,
            ((*ts).cdf.m.intrabc).as_mut_ptr(),
        ) == 0) as i32 as u8;
        if 0 != 0
            && (*(*f).frame_hdr).frame_offset as i32 == 2
            && (*t).by >= 0
            && (*t).by < 4
            && (*t).bx >= 8
            && (*t).bx < 12
        {
            printf(
                b"Post-intrabcflag[%d]: r=%d\n\0" as *const u8 as *const core::ffi::c_char,
                (*b).intra as i32,
                (*ts).msac.rng,
            );
        }
    } else {
        (*b).intra = 1 as u8;
    }
    if (*b).intra != 0 {
        let ymode_cdf: *mut u16 = if (*(*f).frame_hdr).frame_type as u32 & 1 as u32 != 0 {
            ((*ts).cdf.m.y_mode[dav1d_ymode_size_context[bs as usize] as usize]).as_mut_ptr()
        } else {
            ((*ts).cdf.kfym
                [dav1d_intra_mode_context[(*(*t).a).mode[bx4 as usize] as usize] as usize]
                [dav1d_intra_mode_context[(*t).l.mode[by4 as usize] as usize] as usize])
                .as_mut_ptr()
        };
        (*b).c2rust_unnamed.c2rust_unnamed.y_mode =
            crate::simd::msac::dav1d_msac_decode_symbol_adapt16(
                &raw mut (*ts).msac,
                ymode_cdf,
                (N_INTRA_PRED_MODES as i32 - 1) as usize,
            ) as u8;
        if 0 != 0
            && (*(*f).frame_hdr).frame_offset as i32 == 2
            && (*t).by >= 0
            && (*t).by < 4
            && (*t).bx >= 8
            && (*t).bx < 12
        {
            printf(
                b"Post-ymode[%d]: r=%d\n\0" as *const u8 as *const core::ffi::c_char,
                (*b).c2rust_unnamed.c2rust_unnamed.y_mode as i32,
                (*ts).msac.rng,
            );
        }
        if *b_dim.offset(2) as i32 + *b_dim.offset(3) as i32 >= 2
            && (*b).c2rust_unnamed.c2rust_unnamed.y_mode as i32 >= VERT_PRED as i32
            && (*b).c2rust_unnamed.c2rust_unnamed.y_mode as i32 <= VERT_LEFT_PRED as i32
        {
            let acdf: *mut u16 = ((*ts).cdf.m.angle_delta
                [((*b).c2rust_unnamed.c2rust_unnamed.y_mode as i32 - VERT_PRED as i32) as usize])
                .as_mut_ptr();
            let angle: i32 = crate::simd::msac::dav1d_msac_decode_symbol_adapt8(
                &raw mut (*ts).msac,
                acdf,
                6 as usize,
            ) as i32;
            (*b).c2rust_unnamed.c2rust_unnamed.y_angle = (angle - 3) as i8;
        } else {
            (*b).c2rust_unnamed.c2rust_unnamed.y_angle = 0 as i8;
        }
        if has_chroma != 0 {
            let cfl_allowed: i32 =
                if (*(*f).frame_hdr).segmentation.lossless[(*b).seg_id as usize] as i32 != 0 {
                    (cbw4 == 1 && cbh4 == 1) as i32
                } else {
                    (cfl_allowed_mask & (1 << bs as u32) as u32 != 0) as i32
                };
            let uvmode_cdf: *mut u16 = ((*ts).cdf.m.uv_mode[cfl_allowed as usize]
                [(*b).c2rust_unnamed.c2rust_unnamed.y_mode as usize])
                .as_mut_ptr();
            (*b).c2rust_unnamed.c2rust_unnamed.uv_mode =
                crate::simd::msac::dav1d_msac_decode_symbol_adapt16(
                    &raw mut (*ts).msac,
                    uvmode_cdf,
                    (N_UV_INTRA_PRED_MODES as i32 - 1 - (cfl_allowed == 0) as i32) as usize,
                ) as u8;
            if 0 != 0
                && (*(*f).frame_hdr).frame_offset as i32 == 2
                && (*t).by >= 0
                && (*t).by < 4
                && (*t).bx >= 8
                && (*t).bx < 12
            {
                printf(
                    b"Post-uvmode[%d]: r=%d\n\0" as *const u8 as *const core::ffi::c_char,
                    (*b).c2rust_unnamed.c2rust_unnamed.uv_mode as i32,
                    (*ts).msac.rng,
                );
            }
            (*b).c2rust_unnamed.c2rust_unnamed.uv_angle = 0 as i8;
            if (*b).c2rust_unnamed.c2rust_unnamed.uv_mode as i32 == CFL_PRED as i32 {
                let sign: i32 = (crate::simd::msac::dav1d_msac_decode_symbol_adapt8(
                    &raw mut (*ts).msac,
                    ((*ts).cdf.m.cfl_sign).as_mut_ptr(),
                    7 as usize,
                ))
                .wrapping_add(1 as u32) as i32;
                let sign_u: i32 = sign * 0x56 >> 8;
                let sign_v: i32 = sign - sign_u * 3;
                if !(sign_u == sign / 3) as i32 as core::ffi::c_long != 0 {
                    crate::platform::assertion(
                        (::core::mem::transmute::<[u8; 9], [core::ffi::c_char; 9]>(*b"decode_b\0"))
                            .as_ptr(),
                        b"decode.c\0" as *const u8 as *const core::ffi::c_char,
                        1088,
                        b"sign_u == sign / 3\0" as *const u8 as *const core::ffi::c_char,
                    );
                } else {
                };
                if sign_u != 0 {
                    let ctx: i32 = (sign_u == 2) as i32 * 3 + sign_v;
                    (*b).c2rust_unnamed.c2rust_unnamed.cfl_alpha[0] =
                        (crate::simd::msac::dav1d_msac_decode_symbol_adapt16(
                            &raw mut (*ts).msac,
                            ((*ts).cdf.m.cfl_alpha[ctx as usize]).as_mut_ptr(),
                            15 as usize,
                        ))
                        .wrapping_add(1 as u32) as i8;
                    if sign_u == 1 {
                        (*b).c2rust_unnamed.c2rust_unnamed.cfl_alpha[0] =
                            -((*b).c2rust_unnamed.c2rust_unnamed.cfl_alpha[0] as i32) as i8;
                    }
                } else {
                    (*b).c2rust_unnamed.c2rust_unnamed.cfl_alpha[0] = 0 as i8;
                }
                if sign_v != 0 {
                    let ctx_0: i32 = (sign_v == 2) as i32 * 3 + sign_u;
                    (*b).c2rust_unnamed.c2rust_unnamed.cfl_alpha[1] =
                        (crate::simd::msac::dav1d_msac_decode_symbol_adapt16(
                            &raw mut (*ts).msac,
                            ((*ts).cdf.m.cfl_alpha[ctx_0 as usize]).as_mut_ptr(),
                            15 as usize,
                        ))
                        .wrapping_add(1 as u32) as i8;
                    if sign_v == 1 {
                        (*b).c2rust_unnamed.c2rust_unnamed.cfl_alpha[1] =
                            -((*b).c2rust_unnamed.c2rust_unnamed.cfl_alpha[1] as i32) as i8;
                    }
                } else {
                    (*b).c2rust_unnamed.c2rust_unnamed.cfl_alpha[1] = 0 as i8;
                }
                if 0 != 0
                    && (*(*f).frame_hdr).frame_offset as i32 == 2
                    && (*t).by >= 0
                    && (*t).by < 4
                    && (*t).bx >= 8
                    && (*t).bx < 12
                {
                    printf(
                        b"Post-uvalphas[%d/%d]: r=%d\n\0" as *const u8 as *const core::ffi::c_char,
                        (*b).c2rust_unnamed.c2rust_unnamed.cfl_alpha[0] as i32,
                        (*b).c2rust_unnamed.c2rust_unnamed.cfl_alpha[1] as i32,
                        (*ts).msac.rng,
                    );
                }
            } else if *b_dim.offset(2) as i32 + *b_dim.offset(3) as i32 >= 2
                && (*b).c2rust_unnamed.c2rust_unnamed.uv_mode as i32 >= VERT_PRED as i32
                && (*b).c2rust_unnamed.c2rust_unnamed.uv_mode as i32 <= VERT_LEFT_PRED as i32
            {
                let acdf_0: *mut u16 =
                    ((*ts).cdf.m.angle_delta[((*b).c2rust_unnamed.c2rust_unnamed.uv_mode as i32
                        - VERT_PRED as i32) as usize])
                        .as_mut_ptr();
                let angle_0: i32 = crate::simd::msac::dav1d_msac_decode_symbol_adapt8(
                    &raw mut (*ts).msac,
                    acdf_0,
                    6 as usize,
                ) as i32;
                (*b).c2rust_unnamed.c2rust_unnamed.uv_angle = (angle_0 - 3) as i8;
            }
        }
        (*b).c2rust_unnamed.c2rust_unnamed.pal_sz[1] = 0 as u8;
        (*b).c2rust_unnamed.c2rust_unnamed.pal_sz[0] = (*b).c2rust_unnamed.c2rust_unnamed.pal_sz[1];
        if (*(*f).frame_hdr).allow_screen_content_tools as i32 != 0
            && imax(bw4, bh4) <= 16
            && bw4 + bh4 >= 4
        {
            let sz_ctx: i32 = *b_dim.offset(2) as i32 + *b_dim.offset(3) as i32 - 2;
            if (*b).c2rust_unnamed.c2rust_unnamed.y_mode as i32 == DC_PRED as i32 {
                let pal_ctx: i32 = ((*(*t).a).pal_sz[bx4 as usize] as i32 > 0) as i32
                    + ((*t).l.pal_sz[by4 as usize] as i32 > 0) as i32;
                let use_y_pal: i32 = crate::simd::msac::dav1d_msac_decode_bool_adapt(
                    &raw mut (*ts).msac,
                    ((*ts).cdf.m.pal_y[sz_ctx as usize][pal_ctx as usize]).as_mut_ptr(),
                ) as i32;
                if 0 != 0
                    && (*(*f).frame_hdr).frame_offset as i32 == 2
                    && (*t).by >= 0
                    && (*t).by < 4
                    && (*t).bx >= 8
                    && (*t).bx < 12
                {
                    printf(
                        b"Post-y_pal[%d]: r=%d\n\0" as *const u8 as *const core::ffi::c_char,
                        use_y_pal,
                        (*ts).msac.rng,
                    );
                }
                if use_y_pal != 0 {
                    ((*f).bd_fn.read_pal_plane).expect("non-null function pointer")(
                        t, b, 0, sz_ctx, bx4, by4,
                    );
                }
            }
            if has_chroma != 0
                && (*b).c2rust_unnamed.c2rust_unnamed.uv_mode as i32 == DC_PRED as i32
            {
                let pal_ctx_0: i32 =
                    ((*b).c2rust_unnamed.c2rust_unnamed.pal_sz[0] as i32 > 0) as i32;
                let use_uv_pal: i32 = crate::simd::msac::dav1d_msac_decode_bool_adapt(
                    &raw mut (*ts).msac,
                    ((*ts).cdf.m.pal_uv[pal_ctx_0 as usize]).as_mut_ptr(),
                ) as i32;
                if 0 != 0
                    && (*(*f).frame_hdr).frame_offset as i32 == 2
                    && (*t).by >= 0
                    && (*t).by < 4
                    && (*t).bx >= 8
                    && (*t).bx < 12
                {
                    printf(
                        b"Post-uv_pal[%d]: r=%d\n\0" as *const u8 as *const core::ffi::c_char,
                        use_uv_pal,
                        (*ts).msac.rng,
                    );
                }
                if use_uv_pal != 0 {
                    ((*f).bd_fn.read_pal_uv).expect("non-null function pointer")(
                        t, b, sz_ctx, bx4, by4,
                    );
                }
            }
        }
        if (*b).c2rust_unnamed.c2rust_unnamed.y_mode as i32 == DC_PRED as i32
            && (*b).c2rust_unnamed.c2rust_unnamed.pal_sz[0] == 0
            && imax(*b_dim.offset(2) as i32, *b_dim.offset(3) as i32) <= 3
            && (*(*f).seq_hdr).filter_intra as i32 != 0
        {
            let is_filter: i32 = crate::simd::msac::dav1d_msac_decode_bool_adapt(
                &raw mut (*ts).msac,
                ((*ts).cdf.m.use_filter_intra[bs as usize]).as_mut_ptr(),
            ) as i32;
            if is_filter != 0 {
                (*b).c2rust_unnamed.c2rust_unnamed.y_mode = FILTER_PRED as i32 as u8;
                (*b).c2rust_unnamed.c2rust_unnamed.y_angle =
                    crate::simd::msac::dav1d_msac_decode_symbol_adapt8(
                        &raw mut (*ts).msac,
                        ((*ts).cdf.m.filter_intra).as_mut_ptr(),
                        4 as usize,
                    ) as i8;
            }
            if 0 != 0
                && (*(*f).frame_hdr).frame_offset as i32 == 2
                && (*t).by >= 0
                && (*t).by < 4
                && (*t).bx >= 8
                && (*t).bx < 12
            {
                printf(
                    b"Post-filterintramode[%d/%d]: r=%d\n\0" as *const u8
                        as *const core::ffi::c_char,
                    (*b).c2rust_unnamed.c2rust_unnamed.y_mode as i32,
                    (*b).c2rust_unnamed.c2rust_unnamed.y_angle as i32,
                    (*ts).msac.rng,
                );
            }
        }
        if (*b).c2rust_unnamed.c2rust_unnamed.pal_sz[0] != 0 {
            let mut pal_idx: *mut u8 = 0 as *mut u8;
            if (*t).frame_thread.pass != 0 {
                let p: i32 = (*t).frame_thread.pass & 1;
                if ((*ts).frame_thread[p as usize].pal_idx).is_null() as i32 as core::ffi::c_long
                    != 0
                {
                    crate::platform::assertion(
                        (::core::mem::transmute::<[u8; 9], [core::ffi::c_char; 9]>(*b"decode_b\0"))
                            .as_ptr(),
                        b"decode.c\0" as *const u8 as *const core::ffi::c_char,
                        1163,
                        b"ts->frame_thread[p].pal_idx\0" as *const u8 as *const core::ffi::c_char,
                    );
                } else {
                };
                pal_idx = (*ts).frame_thread[p as usize].pal_idx;
                (*ts).frame_thread[p as usize].pal_idx =
                    ((*ts).frame_thread[p as usize].pal_idx).offset((bw4 * bh4 * 8) as isize);
            } else {
                pal_idx = ((*t).scratch.c2rust_unnamed_0.pal_idx_y).as_mut_ptr();
            }
            read_pal_indices(
                t,
                pal_idx,
                (*b).c2rust_unnamed.c2rust_unnamed.pal_sz[0] as i32,
                0,
                w4,
                h4,
                bw4,
                bh4,
            );
            if 0 != 0
                && (*(*f).frame_hdr).frame_offset as i32 == 2
                && (*t).by >= 0
                && (*t).by < 4
                && (*t).bx >= 8
                && (*t).bx < 12
            {
                printf(
                    b"Post-y-pal-indices: r=%d\n\0" as *const u8 as *const core::ffi::c_char,
                    (*ts).msac.rng,
                );
            }
        }
        if has_chroma != 0 && (*b).c2rust_unnamed.c2rust_unnamed.pal_sz[1] as i32 != 0 {
            let mut pal_idx_0: *mut u8 = 0 as *mut u8;
            if (*t).frame_thread.pass != 0 {
                let p_0: i32 = (*t).frame_thread.pass & 1;
                if ((*ts).frame_thread[p_0 as usize].pal_idx).is_null() as i32 as core::ffi::c_long
                    != 0
                {
                    crate::platform::assertion(
                        (::core::mem::transmute::<[u8; 9], [core::ffi::c_char; 9]>(*b"decode_b\0"))
                            .as_ptr(),
                        b"decode.c\0" as *const u8 as *const core::ffi::c_char,
                        1177,
                        b"ts->frame_thread[p].pal_idx\0" as *const u8 as *const core::ffi::c_char,
                    );
                } else {
                };
                pal_idx_0 = (*ts).frame_thread[p_0 as usize].pal_idx;
                (*ts).frame_thread[p_0 as usize].pal_idx =
                    ((*ts).frame_thread[p_0 as usize].pal_idx).offset((cbw4 * cbh4 * 8) as isize);
            } else {
                pal_idx_0 = ((*t).scratch.c2rust_unnamed_0.pal_idx_uv).as_mut_ptr();
            }
            read_pal_indices(
                t,
                pal_idx_0,
                (*b).c2rust_unnamed.c2rust_unnamed.pal_sz[1] as i32,
                1,
                cw4,
                ch4,
                cbw4,
                cbh4,
            );
            if 0 != 0
                && (*(*f).frame_hdr).frame_offset as i32 == 2
                && (*t).by >= 0
                && (*t).by < 4
                && (*t).bx >= 8
                && (*t).bx < 12
            {
                printf(
                    b"Post-uv-pal-indices: r=%d\n\0" as *const u8 as *const core::ffi::c_char,
                    (*ts).msac.rng,
                );
            }
        }
        let mut t_dim: *const TxfmInfo = 0 as *const TxfmInfo;
        if (*(*f).frame_hdr).segmentation.lossless[(*b).seg_id as usize] != 0 {
            (*b).uvtx = TX_4X4 as i32 as u8;
            (*b).c2rust_unnamed.c2rust_unnamed.tx = (*b).uvtx;
            t_dim = &*dav1d_txfm_dimensions
                .as_ptr()
                .offset(TX_4X4 as i32 as isize) as *const TxfmInfo;
        } else {
            (*b).c2rust_unnamed.c2rust_unnamed.tx = dav1d_max_txfm_size_for_bs[bs as usize][0];
            (*b).uvtx = dav1d_max_txfm_size_for_bs[bs as usize][(*f).cur.p.layout as usize];
            t_dim = &*dav1d_txfm_dimensions
                .as_ptr()
                .offset((*b).c2rust_unnamed.c2rust_unnamed.tx as isize)
                as *const TxfmInfo;
            if (*(*f).frame_hdr).txfm_mode as u32 == DAV1D_TX_SWITCHABLE as i32 as u32
                && (*t_dim).max as i32 > TX_4X4 as i32
            {
                let tctx: i32 = get_tx_ctx((*t).a, &raw mut (*t).l, t_dim, by4, bx4) as i32;
                let tx_cdf: *mut u16 = ((*ts).cdf.m.txsz[((*t_dim).max as i32 - 1) as usize]
                    [tctx as usize])
                    .as_mut_ptr();
                let mut depth: i32 = crate::simd::msac::dav1d_msac_decode_symbol_adapt4(
                    &raw mut (*ts).msac,
                    tx_cdf,
                    imin((*t_dim).max as i32, 2) as usize,
                ) as i32;
                loop {
                    let fresh7 = depth;
                    depth = depth - 1;
                    if !(fresh7 != 0) {
                        break;
                    }
                    (*b).c2rust_unnamed.c2rust_unnamed.tx = (*t_dim).sub;
                    t_dim = &*dav1d_txfm_dimensions
                        .as_ptr()
                        .offset((*b).c2rust_unnamed.c2rust_unnamed.tx as isize)
                        as *const TxfmInfo;
                }
            }
            if 0 != 0
                && (*(*f).frame_hdr).frame_offset as i32 == 2
                && (*t).by >= 0
                && (*t).by < 4
                && (*t).bx >= 8
                && (*t).bx < 12
            {
                printf(
                    b"Post-tx[%d]: r=%d\n\0" as *const u8 as *const core::ffi::c_char,
                    (*b).c2rust_unnamed.c2rust_unnamed.tx as i32,
                    (*ts).msac.rng,
                );
            }
        }
        if (*t).frame_thread.pass == 1 {
            ((*f).bd_fn.read_coef_blocks).expect("non-null function pointer")(t, bs, b);
        } else {
            ((*f).bd_fn.recon_b_intra).expect("non-null function pointer")(
                t,
                bs,
                intra_edge_flags,
                b,
            );
        }
        if (*(*f).frame_hdr).loopfilter.level_y[0] as i32 != 0
            || (*(*f).frame_hdr).loopfilter.level_y[1] as i32 != 0
        {
            dav1d_create_lf_mask_intra(
                (*t).lf_mask,
                (*f).lf.level,
                (*f).b4_stride,
                &*(*(*(*((*ts).lflvl).offset((*b).seg_id as isize))
                    .as_ptr()
                    .offset(0))
                .as_ptr()
                .offset(0))
                .as_ptr()
                .offset(0) as *const u8 as *const [[u8; 2]; 8],
                (*t).bx,
                (*t).by,
                (*f).w4,
                (*f).h4,
                bs,
                (*b).c2rust_unnamed.c2rust_unnamed.tx as RectTxfmSize,
                (*b).uvtx as RectTxfmSize,
                (*f).cur.p.layout,
                &raw mut *((*(*t).a).tx_lpf_y).as_mut_ptr().offset(bx4 as isize),
                &raw mut *((*t).l.tx_lpf_y).as_mut_ptr().offset(by4 as isize),
                if has_chroma != 0 {
                    &raw mut *((*(*t).a).tx_lpf_uv).as_mut_ptr().offset(cbx4 as isize)
                } else {
                    0 as *mut u8
                },
                if has_chroma != 0 {
                    &raw mut *((*t).l.tx_lpf_uv).as_mut_ptr().offset(cby4 as isize)
                } else {
                    0 as *mut u8
                },
            );
        }
        let y_mode_nofilt_0: IntraPredMode =
            (if (*b).c2rust_unnamed.c2rust_unnamed.y_mode as i32 == FILTER_PRED as i32 {
                DC_PRED as i32
            } else {
                (*b).c2rust_unnamed.c2rust_unnamed.y_mode as i32
            }) as IntraPredMode;
        let mut edge_1: *mut BlockContext = (*t).a;
        let mut i_2: i32 = 0;
        let mut off_1: i32 = bx4;
        while i_2 < 2 {
            let mut t_lsz: i32 =
                *(&(*t_dim).lw as *const u8 as *mut u8).offset(i_2 as isize) as i32;
            match *b_dim.offset((2 + i_2) as isize) as i32 {
                0 => {
                    (*(&raw mut *((*edge_1).tx_intra).as_mut_ptr().offset(off_1 as isize)
                        as *mut i8 as *mut alias8))
                        .u8_0 = (t_lsz * 0x1) as u8;
                    (*(&raw mut *((*edge_1).tx).as_mut_ptr().offset(off_1 as isize) as *mut i8
                        as *mut alias8))
                        .u8_0 = (t_lsz * 0x1) as u8;
                    (*(&raw mut *((*edge_1).mode).as_mut_ptr().offset(off_1 as isize) as *mut u8
                        as *mut alias8))
                        .u8_0 = (y_mode_nofilt_0 as u32).wrapping_mul(0x1 as u32) as u8;
                    (*(&raw mut *((*edge_1).pal_sz).as_mut_ptr().offset(off_1 as isize)
                        as *mut u8 as *mut alias8))
                        .u8_0 = ((*b)
                        .c2rust_unnamed
                        .c2rust_unnamed
                        .pal_sz[0] as i32
                        * 0x1) as u8;
                    (*(&raw mut *((*edge_1).seg_pred).as_mut_ptr().offset(off_1 as isize)
                        as *mut u8 as *mut alias8))
                        .u8_0 = (seg_pred * 0x1) as u8;
                    (*(&raw mut *((*edge_1).skip_mode).as_mut_ptr().offset(off_1 as isize)
                        as *mut u8 as *mut alias8))
                        .u8_0 = (0 * 0x1) as u8;
                    (*(&raw mut *((*edge_1).intra).as_mut_ptr().offset(off_1 as isize) as *mut u8
                        as *mut alias8))
                        .u8_0 = (1 * 0x1) as u8;
                    (*(&raw mut *((*edge_1).skip).as_mut_ptr().offset(off_1 as isize) as *mut u8
                        as *mut alias8))
                        .u8_0 = ((*b).skip as i32 * 0x1) as u8;
                    (*(&raw mut *(*((*t).pal_sz_uv).as_mut_ptr().offset(i_2 as isize))
                        .as_mut_ptr()
                        .offset(off_1 as isize) as *mut u8
                        as *mut alias8))
                        .u8_0 = ((if has_chroma != 0 {
                        (*b).c2rust_unnamed.c2rust_unnamed.pal_sz[1] as i32
                    } else {
                        0
                    }) * 0x1) as u8;
                    if (*(*f).frame_hdr).frame_type as u32 & 1 as u32 != 0 {
                        (*(&raw mut *((*edge_1).comp_type).as_mut_ptr().offset(off_1 as isize)
                            as *mut u8 as *mut alias8))
                            .u8_0 = (COMP_INTER_NONE as i32 * 0x1) as u8;
                        (*(&raw mut *(*((*edge_1).ref_0).as_mut_ptr().offset(0))
                            .as_mut_ptr()
                            .offset(off_1 as isize) as *mut i8
                            as *mut alias8))
                            .u8_0 = (u8::MAX as i32 * 0x1) as u8;
                        (*(&raw mut *(*((*edge_1).ref_0).as_mut_ptr().offset(1))
                            .as_mut_ptr()
                            .offset(off_1 as isize) as *mut i8
                            as *mut alias8))
                            .u8_0 = (u8::MAX as i32 * 0x1) as u8;
                        (*(&raw mut *(*((*edge_1).filter).as_mut_ptr().offset(0))
                            .as_mut_ptr()
                            .offset(off_1 as isize) as *mut u8
                            as *mut alias8))
                            .u8_0 = (DAV1D_N_SWITCHABLE_FILTERS as i32 * 0x1) as u8;
                        (*(&raw mut *(*((*edge_1).filter).as_mut_ptr().offset(1))
                            .as_mut_ptr()
                            .offset(off_1 as isize) as *mut u8
                            as *mut alias8))
                            .u8_0 = (DAV1D_N_SWITCHABLE_FILTERS as i32 * 0x1) as u8;
                    }
                }
                1 => {
                    (*(&raw mut *((*edge_1).tx_intra).as_mut_ptr().offset(off_1 as isize)
                        as *mut i8 as *mut alias16))
                        .u16_0 = (t_lsz * 0x101) as u16;
                    (*(&raw mut *((*edge_1).tx).as_mut_ptr().offset(off_1 as isize) as *mut i8
                        as *mut alias16))
                        .u16_0 = (t_lsz * 0x101) as u16;
                    (*(&raw mut *((*edge_1).mode).as_mut_ptr().offset(off_1 as isize) as *mut u8
                        as *mut alias16))
                        .u16_0 = (y_mode_nofilt_0 as u32).wrapping_mul(0x101 as u32) as u16;
                    (*(&raw mut *((*edge_1).pal_sz).as_mut_ptr().offset(off_1 as isize)
                        as *mut u8 as *mut alias16))
                        .u16_0 = ((*b)
                        .c2rust_unnamed
                        .c2rust_unnamed
                        .pal_sz[0] as i32
                        * 0x101) as u16;
                    (*(&raw mut *((*edge_1).seg_pred).as_mut_ptr().offset(off_1 as isize)
                        as *mut u8 as *mut alias16))
                        .u16_0 = (seg_pred * 0x101) as u16;
                    (*(&raw mut *((*edge_1).skip_mode).as_mut_ptr().offset(off_1 as isize)
                        as *mut u8 as *mut alias16))
                        .u16_0 = (0 * 0x101) as u16;
                    (*(&raw mut *((*edge_1).intra).as_mut_ptr().offset(off_1 as isize) as *mut u8
                        as *mut alias16))
                        .u16_0 = (1 * 0x101) as u16;
                    (*(&raw mut *((*edge_1).skip).as_mut_ptr().offset(off_1 as isize) as *mut u8
                        as *mut alias16))
                        .u16_0 = ((*b).skip as i32 * 0x101) as u16;
                    (*(&raw mut *(*((*t).pal_sz_uv).as_mut_ptr().offset(i_2 as isize))
                        .as_mut_ptr()
                        .offset(off_1 as isize) as *mut u8
                        as *mut alias16))
                        .u16_0 = ((if has_chroma != 0 {
                        (*b).c2rust_unnamed.c2rust_unnamed.pal_sz[1] as i32
                    } else {
                        0
                    }) * 0x101) as u16;
                    if (*(*f).frame_hdr).frame_type as u32 & 1 as u32 != 0 {
                        (*(&raw mut *((*edge_1).comp_type).as_mut_ptr().offset(off_1 as isize)
                            as *mut u8 as *mut alias16))
                            .u16_0 = (COMP_INTER_NONE as i32 * 0x101) as u16;
                        (*(&raw mut *(*((*edge_1).ref_0).as_mut_ptr().offset(0))
                            .as_mut_ptr()
                            .offset(off_1 as isize) as *mut i8
                            as *mut alias16))
                            .u16_0 = (u8::MAX as i32 * 0x101) as u16;
                        (*(&raw mut *(*((*edge_1).ref_0).as_mut_ptr().offset(1))
                            .as_mut_ptr()
                            .offset(off_1 as isize) as *mut i8
                            as *mut alias16))
                            .u16_0 = (u8::MAX as i32 * 0x101) as u16;
                        (*(&raw mut *(*((*edge_1).filter).as_mut_ptr().offset(0))
                            .as_mut_ptr()
                            .offset(off_1 as isize) as *mut u8
                            as *mut alias16))
                            .u16_0 = (DAV1D_N_SWITCHABLE_FILTERS as i32 * 0x101) as u16;
                        (*(&raw mut *(*((*edge_1).filter).as_mut_ptr().offset(1))
                            .as_mut_ptr()
                            .offset(off_1 as isize) as *mut u8
                            as *mut alias16))
                            .u16_0 = (DAV1D_N_SWITCHABLE_FILTERS as i32 * 0x101) as u16;
                    }
                }
                2 => {
                    (*(&raw mut *((*edge_1).tx_intra).as_mut_ptr().offset(off_1 as isize)
                        as *mut i8 as *mut alias32))
                        .u32_0 = (t_lsz as u32)
                        .wrapping_mul(0x1010101 as u32) as u32;
                    (*(&raw mut *((*edge_1).tx).as_mut_ptr().offset(off_1 as isize) as *mut i8
                        as *mut alias32))
                        .u32_0 = (t_lsz as u32).wrapping_mul(0x1010101 as u32) as u32;
                    (*(&raw mut *((*edge_1).mode).as_mut_ptr().offset(off_1 as isize) as *mut u8
                        as *mut alias32))
                        .u32_0 = (y_mode_nofilt_0 as u32).wrapping_mul(0x1010101 as u32) as u32;
                    (*(&raw mut *((*edge_1).pal_sz).as_mut_ptr().offset(off_1 as isize)
                        as *mut u8 as *mut alias32))
                        .u32_0 = ((*b)
                        .c2rust_unnamed
                        .c2rust_unnamed
                        .pal_sz[0] as u32)
                        .wrapping_mul(0x1010101 as u32) as u32;
                    (*(&raw mut *((*edge_1).seg_pred).as_mut_ptr().offset(off_1 as isize)
                        as *mut u8 as *mut alias32))
                        .u32_0 = (seg_pred as u32)
                        .wrapping_mul(0x1010101 as u32) as u32;
                    (*(&raw mut *((*edge_1).skip_mode).as_mut_ptr().offset(off_1 as isize)
                        as *mut u8 as *mut alias32))
                        .u32_0 = (0 as u32).wrapping_mul(0x1010101 as u32) as u32;
                    (*(&raw mut *((*edge_1).intra).as_mut_ptr().offset(off_1 as isize) as *mut u8
                        as *mut alias32))
                        .u32_0 = (1 as u32).wrapping_mul(0x1010101 as u32) as u32;
                    (*(&raw mut *((*edge_1).skip).as_mut_ptr().offset(off_1 as isize) as *mut u8
                        as *mut alias32))
                        .u32_0 = ((*b).skip as u32).wrapping_mul(0x1010101 as u32) as u32;
                    (*(&raw mut *(*((*t).pal_sz_uv).as_mut_ptr().offset(i_2 as isize))
                        .as_mut_ptr()
                        .offset(off_1 as isize) as *mut u8
                        as *mut alias32))
                        .u32_0 = ((if has_chroma != 0 {
                        (*b).c2rust_unnamed.c2rust_unnamed.pal_sz[1] as i32
                    } else {
                        0
                    }) as u32)
                        .wrapping_mul(0x1010101 as u32) as u32;
                    if (*(*f).frame_hdr).frame_type as u32 & 1 as u32 != 0 {
                        (*(&raw mut *((*edge_1).comp_type).as_mut_ptr().offset(off_1 as isize)
                            as *mut u8 as *mut alias32))
                            .u32_0 =
                            (COMP_INTER_NONE as i32 as u32).wrapping_mul(0x1010101 as u32) as u32;
                        (*(&raw mut *(*((*edge_1).ref_0).as_mut_ptr().offset(0))
                            .as_mut_ptr()
                            .offset(off_1 as isize) as *mut i8
                            as *mut alias32))
                            .u32_0 = (u8::MAX as u32).wrapping_mul(0x1010101 as u32) as u32;
                        (*(&raw mut *(*((*edge_1).ref_0).as_mut_ptr().offset(1))
                            .as_mut_ptr()
                            .offset(off_1 as isize) as *mut i8
                            as *mut alias32))
                            .u32_0 = (u8::MAX as u32).wrapping_mul(0x1010101 as u32) as u32;
                        (*(&raw mut *(*((*edge_1).filter).as_mut_ptr().offset(0))
                            .as_mut_ptr()
                            .offset(off_1 as isize) as *mut u8
                            as *mut alias32))
                            .u32_0 = (DAV1D_N_SWITCHABLE_FILTERS as i32 as u32)
                            .wrapping_mul(0x1010101 as u32)
                            as u32;
                        (*(&raw mut *(*((*edge_1).filter).as_mut_ptr().offset(1))
                            .as_mut_ptr()
                            .offset(off_1 as isize) as *mut u8
                            as *mut alias32))
                            .u32_0 = (DAV1D_N_SWITCHABLE_FILTERS as i32 as u32)
                            .wrapping_mul(0x1010101 as u32)
                            as u32;
                    }
                }
                3 => {
                    (*(&raw mut *((*edge_1).tx_intra).as_mut_ptr().offset(off_1 as isize)
                        as *mut i8 as *mut alias64))
                        .u64_0 = (t_lsz as u64)
                        .wrapping_mul(0x101010101010101 as u64)
                        as u64;
                    (*(&raw mut *((*edge_1).tx).as_mut_ptr().offset(off_1 as isize) as *mut i8
                        as *mut alias64))
                        .u64_0 = (t_lsz as u64).wrapping_mul(0x101010101010101 as u64) as u64;
                    (*(&raw mut *((*edge_1).mode).as_mut_ptr().offset(off_1 as isize) as *mut u8
                        as *mut alias64))
                        .u64_0 =
                        (y_mode_nofilt_0 as u64).wrapping_mul(0x101010101010101 as u64) as u64;
                    (*(&raw mut *((*edge_1).pal_sz).as_mut_ptr().offset(off_1 as isize)
                        as *mut u8 as *mut alias64))
                        .u64_0 = ((*b)
                        .c2rust_unnamed
                        .c2rust_unnamed
                        .pal_sz[0]
                        as u64)
                        .wrapping_mul(0x101010101010101 as u64)
                        as u64;
                    (*(&raw mut *((*edge_1).seg_pred).as_mut_ptr().offset(off_1 as isize)
                        as *mut u8 as *mut alias64))
                        .u64_0 = (seg_pred as u64)
                        .wrapping_mul(0x101010101010101 as u64)
                        as u64;
                    (*(&raw mut *((*edge_1).skip_mode).as_mut_ptr().offset(off_1 as isize)
                        as *mut u8 as *mut alias64))
                        .u64_0 = (0 as u64).wrapping_mul(0x101010101010101 as u64) as u64;
                    (*(&raw mut *((*edge_1).intra).as_mut_ptr().offset(off_1 as isize) as *mut u8
                        as *mut alias64))
                        .u64_0 = (1 as u64).wrapping_mul(0x101010101010101 as u64) as u64;
                    (*(&raw mut *((*edge_1).skip).as_mut_ptr().offset(off_1 as isize) as *mut u8
                        as *mut alias64))
                        .u64_0 = ((*b).skip as u64).wrapping_mul(0x101010101010101 as u64) as u64;
                    (*(&raw mut *(*((*t).pal_sz_uv).as_mut_ptr().offset(i_2 as isize))
                        .as_mut_ptr()
                        .offset(off_1 as isize) as *mut u8
                        as *mut alias64))
                        .u64_0 = ((if has_chroma != 0 {
                        (*b).c2rust_unnamed.c2rust_unnamed.pal_sz[1] as i32
                    } else {
                        0
                    }) as u64)
                        .wrapping_mul(0x101010101010101 as u64)
                        as u64;
                    if (*(*f).frame_hdr).frame_type as u32 & 1 as u32 != 0 {
                        (*(&raw mut *((*edge_1).comp_type).as_mut_ptr().offset(off_1 as isize)
                            as *mut u8 as *mut alias64))
                            .u64_0 = (COMP_INTER_NONE as i32 as u64)
                            .wrapping_mul(0x101010101010101 as u64)
                            as u64;
                        (*(&raw mut *(*((*edge_1).ref_0).as_mut_ptr().offset(0))
                            .as_mut_ptr()
                            .offset(off_1 as isize) as *mut i8
                            as *mut alias64))
                            .u64_0 = (u8::MAX as u64).wrapping_mul(0x101010101010101 as u64) as u64;
                        (*(&raw mut *(*((*edge_1).ref_0).as_mut_ptr().offset(1))
                            .as_mut_ptr()
                            .offset(off_1 as isize) as *mut i8
                            as *mut alias64))
                            .u64_0 = (u8::MAX as u64).wrapping_mul(0x101010101010101 as u64) as u64;
                        (*(&raw mut *(*((*edge_1).filter).as_mut_ptr().offset(0))
                            .as_mut_ptr()
                            .offset(off_1 as isize) as *mut u8
                            as *mut alias64))
                            .u64_0 = (DAV1D_N_SWITCHABLE_FILTERS as i32 as u64)
                            .wrapping_mul(0x101010101010101 as u64)
                            as u64;
                        (*(&raw mut *(*((*edge_1).filter).as_mut_ptr().offset(1))
                            .as_mut_ptr()
                            .offset(off_1 as isize) as *mut u8
                            as *mut alias64))
                            .u64_0 = (DAV1D_N_SWITCHABLE_FILTERS as i32 as u64)
                            .wrapping_mul(0x101010101010101 as u64)
                            as u64;
                    }
                }
                4 => {
                    memset(
                        &raw mut *((*edge_1).tx_intra).as_mut_ptr().offset(off_1 as isize)
                            as *mut i8 as *mut core::ffi::c_void,
                        t_lsz,
                        16 as usize,
                    );
                    memset(
                        &raw mut *((*edge_1).tx).as_mut_ptr().offset(off_1 as isize) as *mut i8
                            as *mut core::ffi::c_void,
                        t_lsz,
                        16 as usize,
                    );
                    memset(
                        &raw mut *((*edge_1).mode).as_mut_ptr().offset(off_1 as isize) as *mut u8
                            as *mut core::ffi::c_void,
                        y_mode_nofilt_0 as i32,
                        16 as usize,
                    );
                    memset(
                        &raw mut *((*edge_1).pal_sz).as_mut_ptr().offset(off_1 as isize) as *mut u8
                            as *mut core::ffi::c_void,
                        (*b).c2rust_unnamed.c2rust_unnamed.pal_sz[0] as i32,
                        16 as usize,
                    );
                    memset(
                        &raw mut *((*edge_1).seg_pred).as_mut_ptr().offset(off_1 as isize)
                            as *mut u8 as *mut core::ffi::c_void,
                        seg_pred,
                        16 as usize,
                    );
                    memset(
                        &raw mut *((*edge_1).skip_mode).as_mut_ptr().offset(off_1 as isize)
                            as *mut u8 as *mut core::ffi::c_void,
                        0,
                        16 as usize,
                    );
                    memset(
                        &raw mut *((*edge_1).intra).as_mut_ptr().offset(off_1 as isize) as *mut u8
                            as *mut core::ffi::c_void,
                        1,
                        16 as usize,
                    );
                    memset(
                        &raw mut *((*edge_1).skip).as_mut_ptr().offset(off_1 as isize) as *mut u8
                            as *mut core::ffi::c_void,
                        (*b).skip as i32,
                        16 as usize,
                    );
                    memset(
                        &raw mut *(*((*t).pal_sz_uv).as_mut_ptr().offset(i_2 as isize))
                            .as_mut_ptr()
                            .offset(off_1 as isize) as *mut u8
                            as *mut core::ffi::c_void,
                        if has_chroma != 0 {
                            (*b).c2rust_unnamed.c2rust_unnamed.pal_sz[1] as i32
                        } else {
                            0
                        },
                        16 as usize,
                    );
                    if (*(*f).frame_hdr).frame_type as u32 & 1 as u32 != 0 {
                        memset(
                            &raw mut *((*edge_1).comp_type).as_mut_ptr().offset(off_1 as isize)
                                as *mut u8 as *mut core::ffi::c_void,
                            COMP_INTER_NONE as i32,
                            16 as usize,
                        );
                        memset(
                            &raw mut *(*((*edge_1).ref_0).as_mut_ptr().offset(0))
                                .as_mut_ptr()
                                .offset(off_1 as isize) as *mut i8
                                as *mut core::ffi::c_void,
                            u8::MAX as i32,
                            16 as usize,
                        );
                        memset(
                            &raw mut *(*((*edge_1).ref_0).as_mut_ptr().offset(1))
                                .as_mut_ptr()
                                .offset(off_1 as isize) as *mut i8
                                as *mut core::ffi::c_void,
                            u8::MAX as i32,
                            16 as usize,
                        );
                        memset(
                            &raw mut *(*((*edge_1).filter).as_mut_ptr().offset(0))
                                .as_mut_ptr()
                                .offset(off_1 as isize) as *mut u8
                                as *mut core::ffi::c_void,
                            DAV1D_N_SWITCHABLE_FILTERS as i32,
                            16 as usize,
                        );
                        memset(
                            &raw mut *(*((*edge_1).filter).as_mut_ptr().offset(1))
                                .as_mut_ptr()
                                .offset(off_1 as isize) as *mut u8
                                as *mut core::ffi::c_void,
                            DAV1D_N_SWITCHABLE_FILTERS as i32,
                            16 as usize,
                        );
                    }
                }
                5 => {
                    memset(
                        &raw mut *((*edge_1).tx_intra).as_mut_ptr().offset(off_1 as isize)
                            as *mut i8 as *mut core::ffi::c_void,
                        t_lsz,
                        32 as usize,
                    );
                    memset(
                        &raw mut *((*edge_1).tx).as_mut_ptr().offset(off_1 as isize) as *mut i8
                            as *mut core::ffi::c_void,
                        t_lsz,
                        32 as usize,
                    );
                    memset(
                        &raw mut *((*edge_1).mode).as_mut_ptr().offset(off_1 as isize) as *mut u8
                            as *mut core::ffi::c_void,
                        y_mode_nofilt_0 as i32,
                        32 as usize,
                    );
                    memset(
                        &raw mut *((*edge_1).pal_sz).as_mut_ptr().offset(off_1 as isize) as *mut u8
                            as *mut core::ffi::c_void,
                        (*b).c2rust_unnamed.c2rust_unnamed.pal_sz[0] as i32,
                        32 as usize,
                    );
                    memset(
                        &raw mut *((*edge_1).seg_pred).as_mut_ptr().offset(off_1 as isize)
                            as *mut u8 as *mut core::ffi::c_void,
                        seg_pred,
                        32 as usize,
                    );
                    memset(
                        &raw mut *((*edge_1).skip_mode).as_mut_ptr().offset(off_1 as isize)
                            as *mut u8 as *mut core::ffi::c_void,
                        0,
                        32 as usize,
                    );
                    memset(
                        &raw mut *((*edge_1).intra).as_mut_ptr().offset(off_1 as isize) as *mut u8
                            as *mut core::ffi::c_void,
                        1,
                        32 as usize,
                    );
                    memset(
                        &raw mut *((*edge_1).skip).as_mut_ptr().offset(off_1 as isize) as *mut u8
                            as *mut core::ffi::c_void,
                        (*b).skip as i32,
                        32 as usize,
                    );
                    memset(
                        &raw mut *(*((*t).pal_sz_uv).as_mut_ptr().offset(i_2 as isize))
                            .as_mut_ptr()
                            .offset(off_1 as isize) as *mut u8
                            as *mut core::ffi::c_void,
                        if has_chroma != 0 {
                            (*b).c2rust_unnamed.c2rust_unnamed.pal_sz[1] as i32
                        } else {
                            0
                        },
                        32 as usize,
                    );
                    if (*(*f).frame_hdr).frame_type as u32 & 1 as u32 != 0 {
                        memset(
                            &raw mut *((*edge_1).comp_type).as_mut_ptr().offset(off_1 as isize)
                                as *mut u8 as *mut core::ffi::c_void,
                            COMP_INTER_NONE as i32,
                            32 as usize,
                        );
                        memset(
                            &raw mut *(*((*edge_1).ref_0).as_mut_ptr().offset(0))
                                .as_mut_ptr()
                                .offset(off_1 as isize) as *mut i8
                                as *mut core::ffi::c_void,
                            u8::MAX as i32,
                            32 as usize,
                        );
                        memset(
                            &raw mut *(*((*edge_1).ref_0).as_mut_ptr().offset(1))
                                .as_mut_ptr()
                                .offset(off_1 as isize) as *mut i8
                                as *mut core::ffi::c_void,
                            u8::MAX as i32,
                            32 as usize,
                        );
                        memset(
                            &raw mut *(*((*edge_1).filter).as_mut_ptr().offset(0))
                                .as_mut_ptr()
                                .offset(off_1 as isize) as *mut u8
                                as *mut core::ffi::c_void,
                            DAV1D_N_SWITCHABLE_FILTERS as i32,
                            32 as usize,
                        );
                        memset(
                            &raw mut *(*((*edge_1).filter).as_mut_ptr().offset(1))
                                .as_mut_ptr()
                                .offset(off_1 as isize) as *mut u8
                                as *mut core::ffi::c_void,
                            DAV1D_N_SWITCHABLE_FILTERS as i32,
                            32 as usize,
                        );
                    }
                }
                _ => {
                    if (0 == 0) as i32 as core::ffi::c_long != 0 {
                        crate::platform::assertion(
                            (::core::mem::transmute::<[u8; 9], [core::ffi::c_char; 9]>(
                                *b"decode_b\0",
                            ))
                            .as_ptr(),
                            b"decode.c\0" as *const u8 as *const core::ffi::c_char,
                            1253,
                            b"0\0" as *const u8 as *const core::ffi::c_char,
                        );
                    } else {
                    };
                }
            }
            i_2 += 1;
            off_1 = by4;
            edge_1 = &raw mut (*t).l;
        }
        if (*b).c2rust_unnamed.c2rust_unnamed.pal_sz[0] != 0 {
            ((*f).bd_fn.copy_pal_block_y).expect("non-null function pointer")(
                t, bx4, by4, bw4, bh4,
            );
        }
        if has_chroma != 0 {
            let mut uv_mode_0: u8 = (*b).c2rust_unnamed.c2rust_unnamed.uv_mode;
            (dav1d_memset_pow2[ulog2(cbw4 as u32) as usize]).expect("non-null function pointer")(
                &raw mut *((*(*t).a).uvmode).as_mut_ptr().offset(cbx4 as isize) as *mut u8
                    as *mut core::ffi::c_void,
                uv_mode_0 as i32,
            );
            (dav1d_memset_pow2[ulog2(cbh4 as u32) as usize]).expect("non-null function pointer")(
                &raw mut *((*t).l.uvmode).as_mut_ptr().offset(cby4 as isize) as *mut u8
                    as *mut core::ffi::c_void,
                uv_mode_0 as i32,
            );
            if (*b).c2rust_unnamed.c2rust_unnamed.pal_sz[1] != 0 {
                ((*f).bd_fn.copy_pal_block_uv).expect("non-null function pointer")(
                    t, bx4, by4, bw4, bh4,
                );
            }
        }
        if (*(*f).frame_hdr).frame_type as u32 & 1 as u32 != 0
            || (*(*f).frame_hdr).allow_intrabc as i32 != 0
        {
            splat_intraref((*f).c, t, bs, bw4, bh4);
        }
    } else if (*(*f).frame_hdr).frame_type as u32 & 1 as u32 == 0 {
        let mut mvstack: [refmvs_candidate; 8] = [refmvs_candidate {
            mv: refmvs_mvpair {
                mv: [mv {
                    c2rust_unnamed: mv_yx { y: 0, x: 0 },
                }; 2],
            },
            weight: 0,
        }; 8];
        let mut n_mvs: i32 = 0;
        let mut ctx_1: i32 = 0;
        dav1d_refmvs_find(
            &raw mut (*t).rt,
            mvstack.as_mut_ptr(),
            &raw mut n_mvs,
            &raw mut ctx_1,
            refmvs_refpair {
                ref_0: [0 as i8, -1 as i8],
            },
            bs,
            intra_edge_flags,
            (*t).by,
            (*t).bx,
        );
        if mvstack[0].mv.mv[0].n != 0 {
            (*b).c2rust_unnamed
                .c2rust_unnamed_0
                .c2rust_unnamed
                .c2rust_unnamed
                .mv[0] = mvstack[0].mv.mv[0] as mv;
        } else if mvstack[1].mv.mv[0].n != 0 {
            (*b).c2rust_unnamed
                .c2rust_unnamed_0
                .c2rust_unnamed
                .c2rust_unnamed
                .mv[0] = mvstack[1].mv.mv[0] as mv;
        } else if (*t).by - (16 << (*(*f).seq_hdr).sb128 as i32) < (*ts).tiling.row_start {
            (*b).c2rust_unnamed
                .c2rust_unnamed_0
                .c2rust_unnamed
                .c2rust_unnamed
                .mv[0]
                .c2rust_unnamed
                .y = 0 as i16;
            (*b).c2rust_unnamed
                .c2rust_unnamed_0
                .c2rust_unnamed
                .c2rust_unnamed
                .mv[0]
                .c2rust_unnamed
                .x = (-(512 << (*(*f).seq_hdr).sb128 as i32) - 2048) as i16;
        } else {
            (*b).c2rust_unnamed
                .c2rust_unnamed_0
                .c2rust_unnamed
                .c2rust_unnamed
                .mv[0]
                .c2rust_unnamed
                .y = -(512 << (*(*f).seq_hdr).sb128 as i32) as i16;
            (*b).c2rust_unnamed
                .c2rust_unnamed_0
                .c2rust_unnamed
                .c2rust_unnamed
                .mv[0]
                .c2rust_unnamed
                .x = 0 as i16;
        }
        let ref_0: mv = (*b)
            .c2rust_unnamed
            .c2rust_unnamed_0
            .c2rust_unnamed
            .c2rust_unnamed
            .mv[0];
        read_mv_residual(
            ts,
            &raw mut *((*b)
                .c2rust_unnamed
                .c2rust_unnamed_0
                .c2rust_unnamed
                .c2rust_unnamed
                .mv)
                .as_mut_ptr()
                .offset(0),
            -1,
        );
        let mut border_left: i32 = (*ts).tiling.col_start * 4;
        let mut border_top: i32 = (*ts).tiling.row_start * 4;
        if has_chroma != 0 {
            if bw4 < 2 && ss_hor != 0 {
                border_left += 4;
            }
            if bh4 < 2 && ss_ver != 0 {
                border_top += 4;
            }
        }
        let mut src_left: i32 = (*t).bx * 4
            + ((*b)
                .c2rust_unnamed
                .c2rust_unnamed_0
                .c2rust_unnamed
                .c2rust_unnamed
                .mv[0]
                .c2rust_unnamed
                .x as i32
                >> 3);
        let mut src_top: i32 = (*t).by * 4
            + ((*b)
                .c2rust_unnamed
                .c2rust_unnamed_0
                .c2rust_unnamed
                .c2rust_unnamed
                .mv[0]
                .c2rust_unnamed
                .y as i32
                >> 3);
        let mut src_right: i32 = src_left + bw4 * 4;
        let mut src_bottom: i32 = src_top + bh4 * 4;
        let border_right: i32 = ((*ts).tiling.col_end + (bw4 - 1) & !(bw4 - 1)) * 4;
        if src_left < border_left {
            src_right += border_left - src_left;
            src_left += border_left - src_left;
        } else if src_right > border_right {
            src_left -= src_right - border_right;
            src_right -= src_right - border_right;
        }
        if src_top < border_top {
            src_bottom += border_top - src_top;
            src_top += border_top - src_top;
        }
        let sbx: i32 =
            ((*t).bx >> 4 + (*(*f).seq_hdr).sb128 as i32) << 6 + (*(*f).seq_hdr).sb128 as i32;
        let sby: i32 =
            ((*t).by >> 4 + (*(*f).seq_hdr).sb128 as i32) << 6 + (*(*f).seq_hdr).sb128 as i32;
        let sb_size: i32 = 1 << 6 + (*(*f).seq_hdr).sb128 as i32;
        if src_bottom > sby && src_right > sbx {
            if src_top - border_top >= src_bottom - sby {
                src_top -= src_bottom - sby;
                src_bottom -= src_bottom - sby;
            } else if src_left - border_left >= src_right - sbx {
                src_left -= src_right - sbx;
                src_right -= src_right - sbx;
            }
        }
        if src_bottom > sby + sb_size {
            src_top -= src_bottom - (sby + sb_size);
            src_bottom -= src_bottom - (sby + sb_size);
        }
        if src_bottom > sby && src_right > sbx {
            return -1;
        }
        (*b).c2rust_unnamed
            .c2rust_unnamed_0
            .c2rust_unnamed
            .c2rust_unnamed
            .mv[0]
            .c2rust_unnamed
            .x = ((src_left - (*t).bx * 4) * 8) as i16;
        (*b).c2rust_unnamed
            .c2rust_unnamed_0
            .c2rust_unnamed
            .c2rust_unnamed
            .mv[0]
            .c2rust_unnamed
            .y = ((src_top - (*t).by * 4) * 8) as i16;
        if 0 != 0
            && (*(*f).frame_hdr).frame_offset as i32 == 2
            && (*t).by >= 0
            && (*t).by < 4
            && (*t).bx >= 8
            && (*t).bx < 12
        {
            printf(
                b"Post-dmv[%d/%d,ref=%d/%d|%d/%d]: r=%d\n\0" as *const u8
                    as *const core::ffi::c_char,
                (*b).c2rust_unnamed
                    .c2rust_unnamed_0
                    .c2rust_unnamed
                    .c2rust_unnamed
                    .mv[0]
                    .c2rust_unnamed
                    .y as i32,
                (*b).c2rust_unnamed
                    .c2rust_unnamed_0
                    .c2rust_unnamed
                    .c2rust_unnamed
                    .mv[0]
                    .c2rust_unnamed
                    .x as i32,
                ref_0.c2rust_unnamed.y as i32,
                ref_0.c2rust_unnamed.x as i32,
                mvstack[0].mv.mv[0].c2rust_unnamed.y as i32,
                mvstack[0].mv.mv[0].c2rust_unnamed.x as i32,
                (*ts).msac.rng,
            );
        }
        read_vartx_tree(t, b, bs, bx4, by4);
        if (*t).frame_thread.pass == 1 {
            ((*f).bd_fn.read_coef_blocks).expect("non-null function pointer")(t, bs, b);
            (*b).c2rust_unnamed.c2rust_unnamed_0.filter2d = FILTER_2D_BILINEAR as i32 as u8;
        } else if ((*f).bd_fn.recon_b_inter).expect("non-null function pointer")(t, bs, b) != 0 {
            return -1;
        }
        splat_intrabc_mv((*f).c, t, bs, b, bw4, bh4);
        let mut edge_2: *mut BlockContext = (*t).a;
        let mut i_3: i32 = 0;
        let mut off_2: i32 = bx4;
        while i_3 < 2 {
            match *b_dim.offset((2 + i_3) as isize) as i32 {
                0 => {
                    (*(&raw mut *((*edge_2).tx_intra).as_mut_ptr().offset(off_2 as isize)
                        as *mut i8 as *mut alias8))
                        .u8_0 = (*b_dim.offset((2 + i_3) as isize)
                        as i32 * 0x1) as u8;
                    (*(&raw mut *((*edge_2).mode).as_mut_ptr().offset(off_2 as isize) as *mut u8
                        as *mut alias8))
                        .u8_0 = (DC_PRED as i32 * 0x1) as u8;
                    (*(&raw mut *((*edge_2).pal_sz).as_mut_ptr().offset(off_2 as isize)
                        as *mut u8 as *mut alias8))
                        .u8_0 = (0 * 0x1)
                        as u8;
                    (*(&raw mut *(*((*t).pal_sz_uv).as_mut_ptr().offset(i_3 as isize))
                        .as_mut_ptr()
                        .offset(off_2 as isize) as *mut u8
                        as *mut alias8))
                        .u8_0 = (0 * 0x1) as u8;
                    (*(&raw mut *((*edge_2).seg_pred).as_mut_ptr().offset(off_2 as isize)
                        as *mut u8 as *mut alias8))
                        .u8_0 = (seg_pred * 0x1) as u8;
                    (*(&raw mut *((*edge_2).skip_mode).as_mut_ptr().offset(off_2 as isize)
                        as *mut u8 as *mut alias8))
                        .u8_0 = (0 * 0x1) as u8;
                    (*(&raw mut *((*edge_2).intra).as_mut_ptr().offset(off_2 as isize) as *mut u8
                        as *mut alias8))
                        .u8_0 = (0 * 0x1) as u8;
                    (*(&raw mut *((*edge_2).skip).as_mut_ptr().offset(off_2 as isize) as *mut u8
                        as *mut alias8))
                        .u8_0 = ((*b).skip as i32 * 0x1) as u8;
                }
                1 => {
                    (*(&raw mut *((*edge_2).tx_intra).as_mut_ptr().offset(off_2 as isize)
                        as *mut i8 as *mut alias16))
                        .u16_0 = (*b_dim.offset((2 + i_3) as isize)
                        as i32 * 0x101) as u16;
                    (*(&raw mut *((*edge_2).mode).as_mut_ptr().offset(off_2 as isize) as *mut u8
                        as *mut alias16))
                        .u16_0 = (DC_PRED as i32 * 0x101) as u16;
                    (*(&raw mut *((*edge_2).pal_sz).as_mut_ptr().offset(off_2 as isize)
                        as *mut u8 as *mut alias16))
                        .u16_0 = (0 * 0x101)
                        as u16;
                    (*(&raw mut *(*((*t).pal_sz_uv).as_mut_ptr().offset(i_3 as isize))
                        .as_mut_ptr()
                        .offset(off_2 as isize) as *mut u8
                        as *mut alias16))
                        .u16_0 = (0 * 0x101) as u16;
                    (*(&raw mut *((*edge_2).seg_pred).as_mut_ptr().offset(off_2 as isize)
                        as *mut u8 as *mut alias16))
                        .u16_0 = (seg_pred * 0x101) as u16;
                    (*(&raw mut *((*edge_2).skip_mode).as_mut_ptr().offset(off_2 as isize)
                        as *mut u8 as *mut alias16))
                        .u16_0 = (0 * 0x101) as u16;
                    (*(&raw mut *((*edge_2).intra).as_mut_ptr().offset(off_2 as isize) as *mut u8
                        as *mut alias16))
                        .u16_0 = (0 * 0x101) as u16;
                    (*(&raw mut *((*edge_2).skip).as_mut_ptr().offset(off_2 as isize) as *mut u8
                        as *mut alias16))
                        .u16_0 = ((*b).skip as i32 * 0x101) as u16;
                }
                2 => {
                    (*(&raw mut *((*edge_2).tx_intra).as_mut_ptr().offset(off_2 as isize)
                        as *mut i8 as *mut alias32))
                        .u32_0 = (*b_dim.offset((2 + i_3) as isize)
                        as u32)
                        .wrapping_mul(0x1010101 as u32) as u32;
                    (*(&raw mut *((*edge_2).mode).as_mut_ptr().offset(off_2 as isize) as *mut u8
                        as *mut alias32))
                        .u32_0 = (DC_PRED as i32 as u32).wrapping_mul(0x1010101 as u32) as u32;
                    (*(&raw mut *((*edge_2).pal_sz).as_mut_ptr().offset(off_2 as isize)
                        as *mut u8 as *mut alias32))
                        .u32_0 = (0 as u32)
                        .wrapping_mul(0x1010101 as u32) as u32;
                    (*(&raw mut *(*((*t).pal_sz_uv).as_mut_ptr().offset(i_3 as isize))
                        .as_mut_ptr()
                        .offset(off_2 as isize) as *mut u8
                        as *mut alias32))
                        .u32_0 = (0 as u32).wrapping_mul(0x1010101 as u32) as u32;
                    (*(&raw mut *((*edge_2).seg_pred).as_mut_ptr().offset(off_2 as isize)
                        as *mut u8 as *mut alias32))
                        .u32_0 = (seg_pred as u32)
                        .wrapping_mul(0x1010101 as u32) as u32;
                    (*(&raw mut *((*edge_2).skip_mode).as_mut_ptr().offset(off_2 as isize)
                        as *mut u8 as *mut alias32))
                        .u32_0 = (0 as u32).wrapping_mul(0x1010101 as u32) as u32;
                    (*(&raw mut *((*edge_2).intra).as_mut_ptr().offset(off_2 as isize) as *mut u8
                        as *mut alias32))
                        .u32_0 = (0 as u32).wrapping_mul(0x1010101 as u32) as u32;
                    (*(&raw mut *((*edge_2).skip).as_mut_ptr().offset(off_2 as isize) as *mut u8
                        as *mut alias32))
                        .u32_0 = ((*b).skip as u32).wrapping_mul(0x1010101 as u32) as u32;
                }
                3 => {
                    (*(&raw mut *((*edge_2).tx_intra).as_mut_ptr().offset(off_2 as isize)
                        as *mut i8 as *mut alias64))
                        .u64_0 = (*b_dim.offset((2 + i_3) as isize)
                        as u64)
                        .wrapping_mul(0x101010101010101 as u64)
                        as u64;
                    (*(&raw mut *((*edge_2).mode).as_mut_ptr().offset(off_2 as isize) as *mut u8
                        as *mut alias64))
                        .u64_0 =
                        (DC_PRED as i32 as u64).wrapping_mul(0x101010101010101 as u64) as u64;
                    (*(&raw mut *((*edge_2).pal_sz).as_mut_ptr().offset(off_2 as isize)
                        as *mut u8 as *mut alias64))
                        .u64_0 = (0 as u64)
                        .wrapping_mul(0x101010101010101 as u64)
                        as u64;
                    (*(&raw mut *(*((*t).pal_sz_uv).as_mut_ptr().offset(i_3 as isize))
                        .as_mut_ptr()
                        .offset(off_2 as isize) as *mut u8
                        as *mut alias64))
                        .u64_0 = (0 as u64).wrapping_mul(0x101010101010101 as u64) as u64;
                    (*(&raw mut *((*edge_2).seg_pred).as_mut_ptr().offset(off_2 as isize)
                        as *mut u8 as *mut alias64))
                        .u64_0 = (seg_pred as u64)
                        .wrapping_mul(0x101010101010101 as u64)
                        as u64;
                    (*(&raw mut *((*edge_2).skip_mode).as_mut_ptr().offset(off_2 as isize)
                        as *mut u8 as *mut alias64))
                        .u64_0 = (0 as u64).wrapping_mul(0x101010101010101 as u64) as u64;
                    (*(&raw mut *((*edge_2).intra).as_mut_ptr().offset(off_2 as isize) as *mut u8
                        as *mut alias64))
                        .u64_0 = (0 as u64).wrapping_mul(0x101010101010101 as u64) as u64;
                    (*(&raw mut *((*edge_2).skip).as_mut_ptr().offset(off_2 as isize) as *mut u8
                        as *mut alias64))
                        .u64_0 = ((*b).skip as u64).wrapping_mul(0x101010101010101 as u64) as u64;
                }
                4 => {
                    memset(
                        &raw mut *((*edge_2).tx_intra).as_mut_ptr().offset(off_2 as isize)
                            as *mut i8 as *mut core::ffi::c_void,
                        *b_dim.offset((2 + i_3) as isize) as i32,
                        16 as usize,
                    );
                    memset(
                        &raw mut *((*edge_2).mode).as_mut_ptr().offset(off_2 as isize) as *mut u8
                            as *mut core::ffi::c_void,
                        DC_PRED as i32,
                        16 as usize,
                    );
                    memset(
                        &raw mut *((*edge_2).pal_sz).as_mut_ptr().offset(off_2 as isize) as *mut u8
                            as *mut core::ffi::c_void,
                        0,
                        16 as usize,
                    );
                    memset(
                        &raw mut *(*((*t).pal_sz_uv).as_mut_ptr().offset(i_3 as isize))
                            .as_mut_ptr()
                            .offset(off_2 as isize) as *mut u8
                            as *mut core::ffi::c_void,
                        0,
                        16 as usize,
                    );
                    memset(
                        &raw mut *((*edge_2).seg_pred).as_mut_ptr().offset(off_2 as isize)
                            as *mut u8 as *mut core::ffi::c_void,
                        seg_pred,
                        16 as usize,
                    );
                    memset(
                        &raw mut *((*edge_2).skip_mode).as_mut_ptr().offset(off_2 as isize)
                            as *mut u8 as *mut core::ffi::c_void,
                        0,
                        16 as usize,
                    );
                    memset(
                        &raw mut *((*edge_2).intra).as_mut_ptr().offset(off_2 as isize) as *mut u8
                            as *mut core::ffi::c_void,
                        0,
                        16 as usize,
                    );
                    memset(
                        &raw mut *((*edge_2).skip).as_mut_ptr().offset(off_2 as isize) as *mut u8
                            as *mut core::ffi::c_void,
                        (*b).skip as i32,
                        16 as usize,
                    );
                }
                5 => {
                    memset(
                        &raw mut *((*edge_2).tx_intra).as_mut_ptr().offset(off_2 as isize)
                            as *mut i8 as *mut core::ffi::c_void,
                        *b_dim.offset((2 + i_3) as isize) as i32,
                        32 as usize,
                    );
                    memset(
                        &raw mut *((*edge_2).mode).as_mut_ptr().offset(off_2 as isize) as *mut u8
                            as *mut core::ffi::c_void,
                        DC_PRED as i32,
                        32 as usize,
                    );
                    memset(
                        &raw mut *((*edge_2).pal_sz).as_mut_ptr().offset(off_2 as isize) as *mut u8
                            as *mut core::ffi::c_void,
                        0,
                        32 as usize,
                    );
                    memset(
                        &raw mut *(*((*t).pal_sz_uv).as_mut_ptr().offset(i_3 as isize))
                            .as_mut_ptr()
                            .offset(off_2 as isize) as *mut u8
                            as *mut core::ffi::c_void,
                        0,
                        32 as usize,
                    );
                    memset(
                        &raw mut *((*edge_2).seg_pred).as_mut_ptr().offset(off_2 as isize)
                            as *mut u8 as *mut core::ffi::c_void,
                        seg_pred,
                        32 as usize,
                    );
                    memset(
                        &raw mut *((*edge_2).skip_mode).as_mut_ptr().offset(off_2 as isize)
                            as *mut u8 as *mut core::ffi::c_void,
                        0,
                        32 as usize,
                    );
                    memset(
                        &raw mut *((*edge_2).intra).as_mut_ptr().offset(off_2 as isize) as *mut u8
                            as *mut core::ffi::c_void,
                        0,
                        32 as usize,
                    );
                    memset(
                        &raw mut *((*edge_2).skip).as_mut_ptr().offset(off_2 as isize) as *mut u8
                            as *mut core::ffi::c_void,
                        (*b).skip as i32,
                        32 as usize,
                    );
                }
                _ => {
                    if (0 == 0) as i32 as core::ffi::c_long != 0 {
                        crate::platform::assertion(
                            (::core::mem::transmute::<[u8; 9], [core::ffi::c_char; 9]>(
                                *b"decode_b\0",
                            ))
                            .as_ptr(),
                            b"decode.c\0" as *const u8 as *const core::ffi::c_char,
                            1375,
                            b"0\0" as *const u8 as *const core::ffi::c_char,
                        );
                    } else {
                    };
                }
            }
            i_3 += 1;
            off_2 = by4;
            edge_2 = &raw mut (*t).l;
        }
        if has_chroma != 0 {
            (dav1d_memset_pow2[ulog2(cbw4 as u32) as usize]).expect("non-null function pointer")(
                &raw mut *((*(*t).a).uvmode).as_mut_ptr().offset(cbx4 as isize) as *mut u8
                    as *mut core::ffi::c_void,
                DC_PRED as i32,
            );
            (dav1d_memset_pow2[ulog2(cbh4 as u32) as usize]).expect("non-null function pointer")(
                &raw mut *((*t).l.uvmode).as_mut_ptr().offset(cby4 as isize) as *mut u8
                    as *mut core::ffi::c_void,
                DC_PRED as i32,
            );
        }
    } else {
        let mut is_comp: i32 = 0;
        let mut has_subpel_filter: i32 = 0;
        if (*b).skip_mode != 0 {
            is_comp = 1;
        } else if (seg.is_null()
            || (*seg).ref_0 as i32 == -1 && (*seg).globalmv == 0 && (*seg).skip == 0)
            && (*(*f).frame_hdr).switchable_comp_refs as i32 != 0
            && imin(bw4, bh4) > 1
        {
            let ctx_2: i32 =
                get_comp_ctx((*t).a, &raw mut (*t).l, by4, bx4, have_top, have_left) as i32;
            is_comp = crate::simd::msac::dav1d_msac_decode_bool_adapt(
                &raw mut (*ts).msac,
                ((*ts).cdf.m.comp[ctx_2 as usize]).as_mut_ptr(),
            ) as i32;
            if 0 != 0
                && (*(*f).frame_hdr).frame_offset as i32 == 2
                && (*t).by >= 0
                && (*t).by < 4
                && (*t).bx >= 8
                && (*t).bx < 12
            {
                printf(
                    b"Post-compflag[%d]: r=%d\n\0" as *const u8 as *const core::ffi::c_char,
                    is_comp,
                    (*ts).msac.rng,
                );
            }
        } else {
            is_comp = 0;
        }
        if (*b).skip_mode != 0 {
            (*b).c2rust_unnamed.c2rust_unnamed_0.ref_0[0] = (*(*f).frame_hdr).skip_mode_refs[0];
            (*b).c2rust_unnamed.c2rust_unnamed_0.ref_0[1] = (*(*f).frame_hdr).skip_mode_refs[1];
            (*b).c2rust_unnamed.c2rust_unnamed_0.comp_type = COMP_INTER_AVG as i32 as u8;
            (*b).c2rust_unnamed.c2rust_unnamed_0.inter_mode = NEARESTMV_NEARESTMV as i32 as u8;
            (*b).c2rust_unnamed.c2rust_unnamed_0.drl_idx = NEAREST_DRL as i32 as u8;
            has_subpel_filter = 0;
            let mut mvstack_0: [refmvs_candidate; 8] = [refmvs_candidate {
                mv: refmvs_mvpair {
                    mv: [mv {
                        c2rust_unnamed: mv_yx { y: 0, x: 0 },
                    }; 2],
                },
                weight: 0,
            }; 8];
            let mut n_mvs_0: i32 = 0;
            let mut ctx_3: i32 = 0;
            dav1d_refmvs_find(
                &raw mut (*t).rt,
                mvstack_0.as_mut_ptr(),
                &raw mut n_mvs_0,
                &raw mut ctx_3,
                refmvs_refpair {
                    ref_0: [
                        ((*b).c2rust_unnamed.c2rust_unnamed_0.ref_0[0] as i32 + 1) as i8,
                        ((*b).c2rust_unnamed.c2rust_unnamed_0.ref_0[1] as i32 + 1) as i8,
                    ],
                },
                bs,
                intra_edge_flags,
                (*t).by,
                (*t).bx,
            );
            (*b).c2rust_unnamed
                .c2rust_unnamed_0
                .c2rust_unnamed
                .c2rust_unnamed
                .mv[0] = mvstack_0[0].mv.mv[0] as mv;
            (*b).c2rust_unnamed
                .c2rust_unnamed_0
                .c2rust_unnamed
                .c2rust_unnamed
                .mv[1] = mvstack_0[0].mv.mv[1] as mv;
            fix_mv_precision(
                (*f).frame_hdr,
                &raw mut *((*b)
                    .c2rust_unnamed
                    .c2rust_unnamed_0
                    .c2rust_unnamed
                    .c2rust_unnamed
                    .mv)
                    .as_mut_ptr()
                    .offset(0),
            );
            fix_mv_precision(
                (*f).frame_hdr,
                &raw mut *((*b)
                    .c2rust_unnamed
                    .c2rust_unnamed_0
                    .c2rust_unnamed
                    .c2rust_unnamed
                    .mv)
                    .as_mut_ptr()
                    .offset(1),
            );
            if 0 != 0
                && (*(*f).frame_hdr).frame_offset as i32 == 2
                && (*t).by >= 0
                && (*t).by < 4
                && (*t).bx >= 8
                && (*t).bx < 12
            {
                printf(
                    b"Post-skipmodeblock[mv=1:y=%d,x=%d,2:y=%d,x=%d,refs=%d+%d\n\0" as *const u8
                        as *const core::ffi::c_char,
                    (*b).c2rust_unnamed
                        .c2rust_unnamed_0
                        .c2rust_unnamed
                        .c2rust_unnamed
                        .mv[0]
                        .c2rust_unnamed
                        .y as i32,
                    (*b).c2rust_unnamed
                        .c2rust_unnamed_0
                        .c2rust_unnamed
                        .c2rust_unnamed
                        .mv[0]
                        .c2rust_unnamed
                        .x as i32,
                    (*b).c2rust_unnamed
                        .c2rust_unnamed_0
                        .c2rust_unnamed
                        .c2rust_unnamed
                        .mv[1]
                        .c2rust_unnamed
                        .y as i32,
                    (*b).c2rust_unnamed
                        .c2rust_unnamed_0
                        .c2rust_unnamed
                        .c2rust_unnamed
                        .mv[1]
                        .c2rust_unnamed
                        .x as i32,
                    (*b).c2rust_unnamed.c2rust_unnamed_0.ref_0[0] as i32,
                    (*b).c2rust_unnamed.c2rust_unnamed_0.ref_0[1] as i32,
                );
            }
        } else if is_comp != 0 {
            let dir_ctx: i32 =
                get_comp_dir_ctx((*t).a, &raw mut (*t).l, by4, bx4, have_top, have_left) as i32;
            if crate::simd::msac::dav1d_msac_decode_bool_adapt(
                &raw mut (*ts).msac,
                ((*ts).cdf.m.comp_dir[dir_ctx as usize]).as_mut_ptr(),
            ) != 0
            {
                let ctx1: i32 =
                    av1_get_fwd_ref_ctx((*t).a, &raw mut (*t).l, by4, bx4, have_top, have_left)
                        as i32;
                if crate::simd::msac::dav1d_msac_decode_bool_adapt(
                    &raw mut (*ts).msac,
                    ((*ts).cdf.m.comp_fwd_ref[0][ctx1 as usize]).as_mut_ptr(),
                ) != 0
                {
                    let ctx2: i32 = av1_get_fwd_ref_2_ctx(
                        (*t).a,
                        &raw mut (*t).l,
                        by4,
                        bx4,
                        have_top,
                        have_left,
                    ) as i32;
                    (*b).c2rust_unnamed.c2rust_unnamed_0.ref_0[0] =
                        (2 as u32).wrapping_add(crate::simd::msac::dav1d_msac_decode_bool_adapt(
                            &raw mut (*ts).msac,
                            ((*ts).cdf.m.comp_fwd_ref[2][ctx2 as usize]).as_mut_ptr(),
                        )) as i8;
                } else {
                    let ctx2_0: i32 = av1_get_fwd_ref_1_ctx(
                        (*t).a,
                        &raw mut (*t).l,
                        by4,
                        bx4,
                        have_top,
                        have_left,
                    ) as i32;
                    (*b).c2rust_unnamed.c2rust_unnamed_0.ref_0[0] =
                        crate::simd::msac::dav1d_msac_decode_bool_adapt(
                            &raw mut (*ts).msac,
                            ((*ts).cdf.m.comp_fwd_ref[1][ctx2_0 as usize]).as_mut_ptr(),
                        ) as i8;
                }
                let ctx3: i32 =
                    av1_get_bwd_ref_ctx((*t).a, &raw mut (*t).l, by4, bx4, have_top, have_left)
                        as i32;
                if crate::simd::msac::dav1d_msac_decode_bool_adapt(
                    &raw mut (*ts).msac,
                    ((*ts).cdf.m.comp_bwd_ref[0][ctx3 as usize]).as_mut_ptr(),
                ) != 0
                {
                    (*b).c2rust_unnamed.c2rust_unnamed_0.ref_0[1] = 6 as i8;
                } else {
                    let ctx4: i32 = av1_get_bwd_ref_1_ctx(
                        (*t).a,
                        &raw mut (*t).l,
                        by4,
                        bx4,
                        have_top,
                        have_left,
                    ) as i32;
                    (*b).c2rust_unnamed.c2rust_unnamed_0.ref_0[1] =
                        (4 as u32).wrapping_add(crate::simd::msac::dav1d_msac_decode_bool_adapt(
                            &raw mut (*ts).msac,
                            ((*ts).cdf.m.comp_bwd_ref[1][ctx4 as usize]).as_mut_ptr(),
                        )) as i8;
                }
            } else {
                let uctx_p: i32 =
                    av1_get_ref_ctx((*t).a, &raw mut (*t).l, by4, bx4, have_top, have_left) as i32;
                if crate::simd::msac::dav1d_msac_decode_bool_adapt(
                    &raw mut (*ts).msac,
                    ((*ts).cdf.m.comp_uni_ref[0][uctx_p as usize]).as_mut_ptr(),
                ) != 0
                {
                    (*b).c2rust_unnamed.c2rust_unnamed_0.ref_0[0] = 4 as i8;
                    (*b).c2rust_unnamed.c2rust_unnamed_0.ref_0[1] = 6 as i8;
                } else {
                    let uctx_p1: i32 =
                        av1_get_uni_p1_ctx((*t).a, &raw mut (*t).l, by4, bx4, have_top, have_left)
                            as i32;
                    (*b).c2rust_unnamed.c2rust_unnamed_0.ref_0[0] = 0 as i8;
                    (*b).c2rust_unnamed.c2rust_unnamed_0.ref_0[1] =
                        (1 as u32).wrapping_add(crate::simd::msac::dav1d_msac_decode_bool_adapt(
                            &raw mut (*ts).msac,
                            ((*ts).cdf.m.comp_uni_ref[1][uctx_p1 as usize]).as_mut_ptr(),
                        )) as i8;
                    if (*b).c2rust_unnamed.c2rust_unnamed_0.ref_0[1] as i32 == 2 {
                        let uctx_p2: i32 = av1_get_fwd_ref_2_ctx(
                            (*t).a,
                            &raw mut (*t).l,
                            by4,
                            bx4,
                            have_top,
                            have_left,
                        ) as i32;
                        (*b).c2rust_unnamed.c2rust_unnamed_0.ref_0[1] =
                            ((*b).c2rust_unnamed.c2rust_unnamed_0.ref_0[1] as u32).wrapping_add(
                                crate::simd::msac::dav1d_msac_decode_bool_adapt(
                                    &raw mut (*ts).msac,
                                    ((*ts).cdf.m.comp_uni_ref[2][uctx_p2 as usize]).as_mut_ptr(),
                                ),
                            ) as i8 as i8;
                    }
                }
            }
            if 0 != 0
                && (*(*f).frame_hdr).frame_offset as i32 == 2
                && (*t).by >= 0
                && (*t).by < 4
                && (*t).bx >= 8
                && (*t).bx < 12
            {
                printf(
                    b"Post-refs[%d/%d]: r=%d\n\0" as *const u8 as *const core::ffi::c_char,
                    (*b).c2rust_unnamed.c2rust_unnamed_0.ref_0[0] as i32,
                    (*b).c2rust_unnamed.c2rust_unnamed_0.ref_0[1] as i32,
                    (*ts).msac.rng,
                );
            }
            let mut mvstack_1: [refmvs_candidate; 8] = [refmvs_candidate {
                mv: refmvs_mvpair {
                    mv: [mv {
                        c2rust_unnamed: mv_yx { y: 0, x: 0 },
                    }; 2],
                },
                weight: 0,
            }; 8];
            let mut n_mvs_1: i32 = 0;
            let mut ctx_4: i32 = 0;
            dav1d_refmvs_find(
                &raw mut (*t).rt,
                mvstack_1.as_mut_ptr(),
                &raw mut n_mvs_1,
                &raw mut ctx_4,
                refmvs_refpair {
                    ref_0: [
                        ((*b).c2rust_unnamed.c2rust_unnamed_0.ref_0[0] as i32 + 1) as i8,
                        ((*b).c2rust_unnamed.c2rust_unnamed_0.ref_0[1] as i32 + 1) as i8,
                    ],
                },
                bs,
                intra_edge_flags,
                (*t).by,
                (*t).bx,
            );
            (*b).c2rust_unnamed.c2rust_unnamed_0.inter_mode =
                crate::simd::msac::dav1d_msac_decode_symbol_adapt8(
                    &raw mut (*ts).msac,
                    ((*ts).cdf.m.comp_inter_mode[ctx_4 as usize]).as_mut_ptr(),
                    (N_COMP_INTER_PRED_MODES as i32 - 1) as usize,
                ) as u8;
            if 0 != 0
                && (*(*f).frame_hdr).frame_offset as i32 == 2
                && (*t).by >= 0
                && (*t).by < 4
                && (*t).bx >= 8
                && (*t).bx < 12
            {
                printf(
                    b"Post-compintermode[%d,ctx=%d,n_mvs=%d]: r=%d\n\0" as *const u8
                        as *const core::ffi::c_char,
                    (*b).c2rust_unnamed.c2rust_unnamed_0.inter_mode as i32,
                    ctx_4,
                    n_mvs_1,
                    (*ts).msac.rng,
                );
            }
            let im: *const u8 = (dav1d_comp_inter_pred_modes
                [(*b).c2rust_unnamed.c2rust_unnamed_0.inter_mode as usize])
                .as_ptr();
            (*b).c2rust_unnamed.c2rust_unnamed_0.drl_idx = NEAREST_DRL as i32 as u8;
            if (*b).c2rust_unnamed.c2rust_unnamed_0.inter_mode as i32 == NEWMV_NEWMV as i32 {
                if n_mvs_1 > 1 {
                    let drl_ctx_v1: i32 = get_drl_context(mvstack_1.as_mut_ptr(), 0) as i32;
                    (*b).c2rust_unnamed.c2rust_unnamed_0.drl_idx =
                        ((*b).c2rust_unnamed.c2rust_unnamed_0.drl_idx as u32).wrapping_add(
                            crate::simd::msac::dav1d_msac_decode_bool_adapt(
                                &raw mut (*ts).msac,
                                ((*ts).cdf.m.drl_bit[drl_ctx_v1 as usize]).as_mut_ptr(),
                            ),
                        ) as u8 as u8;
                    if (*b).c2rust_unnamed.c2rust_unnamed_0.drl_idx as i32 == NEARER_DRL as i32
                        && n_mvs_1 > 2
                    {
                        let drl_ctx_v2: i32 = get_drl_context(mvstack_1.as_mut_ptr(), 1) as i32;
                        (*b).c2rust_unnamed.c2rust_unnamed_0.drl_idx =
                            ((*b).c2rust_unnamed.c2rust_unnamed_0.drl_idx as u32).wrapping_add(
                                crate::simd::msac::dav1d_msac_decode_bool_adapt(
                                    &raw mut (*ts).msac,
                                    ((*ts).cdf.m.drl_bit[drl_ctx_v2 as usize]).as_mut_ptr(),
                                ),
                            ) as u8 as u8;
                    }
                    if 0 != 0
                        && (*(*f).frame_hdr).frame_offset as i32 == 2
                        && (*t).by >= 0
                        && (*t).by < 4
                        && (*t).bx >= 8
                        && (*t).bx < 12
                    {
                        printf(
                            b"Post-drlidx[%d,n_mvs=%d]: r=%d\n\0" as *const u8
                                as *const core::ffi::c_char,
                            (*b).c2rust_unnamed.c2rust_unnamed_0.drl_idx as i32,
                            n_mvs_1,
                            (*ts).msac.rng,
                        );
                    }
                }
            } else if *im.offset(0) as i32 == NEARMV as i32 || *im.offset(1) as i32 == NEARMV as i32
            {
                (*b).c2rust_unnamed.c2rust_unnamed_0.drl_idx = NEARER_DRL as i32 as u8;
                if n_mvs_1 > 2 {
                    let drl_ctx_v2_0: i32 = get_drl_context(mvstack_1.as_mut_ptr(), 1) as i32;
                    (*b).c2rust_unnamed.c2rust_unnamed_0.drl_idx =
                        ((*b).c2rust_unnamed.c2rust_unnamed_0.drl_idx as u32).wrapping_add(
                            crate::simd::msac::dav1d_msac_decode_bool_adapt(
                                &raw mut (*ts).msac,
                                ((*ts).cdf.m.drl_bit[drl_ctx_v2_0 as usize]).as_mut_ptr(),
                            ),
                        ) as u8 as u8;
                    if (*b).c2rust_unnamed.c2rust_unnamed_0.drl_idx as i32 == NEAR_DRL as i32
                        && n_mvs_1 > 3
                    {
                        let drl_ctx_v3: i32 = get_drl_context(mvstack_1.as_mut_ptr(), 2) as i32;
                        (*b).c2rust_unnamed.c2rust_unnamed_0.drl_idx =
                            ((*b).c2rust_unnamed.c2rust_unnamed_0.drl_idx as u32).wrapping_add(
                                crate::simd::msac::dav1d_msac_decode_bool_adapt(
                                    &raw mut (*ts).msac,
                                    ((*ts).cdf.m.drl_bit[drl_ctx_v3 as usize]).as_mut_ptr(),
                                ),
                            ) as u8 as u8;
                    }
                    if 0 != 0
                        && (*(*f).frame_hdr).frame_offset as i32 == 2
                        && (*t).by >= 0
                        && (*t).by < 4
                        && (*t).bx >= 8
                        && (*t).bx < 12
                    {
                        printf(
                            b"Post-drlidx[%d,n_mvs=%d]: r=%d\n\0" as *const u8
                                as *const core::ffi::c_char,
                            (*b).c2rust_unnamed.c2rust_unnamed_0.drl_idx as i32,
                            n_mvs_1,
                            (*ts).msac.rng,
                        );
                    }
                }
            }
            if !((*b).c2rust_unnamed.c2rust_unnamed_0.drl_idx as i32 >= NEAREST_DRL as i32
                && (*b).c2rust_unnamed.c2rust_unnamed_0.drl_idx as i32 <= NEARISH_DRL as i32)
                as i32 as core::ffi::c_long
                != 0
            {
                crate::platform::assertion(
                    (::core::mem::transmute::<[u8; 9], [core::ffi::c_char; 9]>(*b"decode_b\0"))
                        .as_ptr(),
                    b"decode.c\0" as *const u8 as *const core::ffi::c_char,
                    1533,
                    b"b->drl_idx >= NEAREST_DRL && b->drl_idx <= NEARISH_DRL\0" as *const u8
                        as *const core::ffi::c_char,
                );
            } else {
            };
            has_subpel_filter = (imin(bw4, bh4) == 1
                || (*b).c2rust_unnamed.c2rust_unnamed_0.inter_mode as i32
                    != GLOBALMV_GLOBALMV as i32) as i32;
            match *im.offset(0) as i32 {
                1 | 0 => {
                    (*b).c2rust_unnamed
                        .c2rust_unnamed_0
                        .c2rust_unnamed
                        .c2rust_unnamed
                        .mv[0] = mvstack_1[(*b).c2rust_unnamed.c2rust_unnamed_0.drl_idx as usize]
                        .mv
                        .mv[0] as mv;
                    fix_mv_precision(
                        (*f).frame_hdr,
                        &raw mut *((*b)
                            .c2rust_unnamed
                            .c2rust_unnamed_0
                            .c2rust_unnamed
                            .c2rust_unnamed
                            .mv)
                            .as_mut_ptr()
                            .offset(0),
                    );
                }
                2 => {
                    has_subpel_filter |= ((*(*f).frame_hdr).gmv
                        [(*b).c2rust_unnamed.c2rust_unnamed_0.ref_0[0] as usize]
                        .type_0 as u32
                        == DAV1D_WM_TYPE_TRANSLATION as i32 as u32)
                        as i32;
                    (*b).c2rust_unnamed
                        .c2rust_unnamed_0
                        .c2rust_unnamed
                        .c2rust_unnamed
                        .mv[0] = get_gmv_2d(
                        &raw mut *((*(*f).frame_hdr).gmv).as_mut_ptr().offset(
                            *((*b).c2rust_unnamed.c2rust_unnamed_0.ref_0)
                                .as_mut_ptr()
                                .offset(0) as isize,
                        ),
                        (*t).bx,
                        (*t).by,
                        bw4,
                        bh4,
                        (*f).frame_hdr,
                    ) as mv;
                }
                3 => {
                    (*b).c2rust_unnamed
                        .c2rust_unnamed_0
                        .c2rust_unnamed
                        .c2rust_unnamed
                        .mv[0] = mvstack_1[(*b).c2rust_unnamed.c2rust_unnamed_0.drl_idx as usize]
                        .mv
                        .mv[0] as mv;
                    let mv_prec: i32 =
                        (*(*f).frame_hdr).hp as i32 - (*(*f).frame_hdr).force_integer_mv as i32;
                    read_mv_residual(
                        ts,
                        &raw mut *((*b)
                            .c2rust_unnamed
                            .c2rust_unnamed_0
                            .c2rust_unnamed
                            .c2rust_unnamed
                            .mv)
                            .as_mut_ptr()
                            .offset(0),
                        mv_prec,
                    );
                }
                _ => {}
            }
            match *im.offset(1) as i32 {
                1 | 0 => {
                    (*b).c2rust_unnamed
                        .c2rust_unnamed_0
                        .c2rust_unnamed
                        .c2rust_unnamed
                        .mv[1] = mvstack_1[(*b).c2rust_unnamed.c2rust_unnamed_0.drl_idx as usize]
                        .mv
                        .mv[1] as mv;
                    fix_mv_precision(
                        (*f).frame_hdr,
                        &raw mut *((*b)
                            .c2rust_unnamed
                            .c2rust_unnamed_0
                            .c2rust_unnamed
                            .c2rust_unnamed
                            .mv)
                            .as_mut_ptr()
                            .offset(1),
                    );
                }
                2 => {
                    has_subpel_filter |= ((*(*f).frame_hdr).gmv
                        [(*b).c2rust_unnamed.c2rust_unnamed_0.ref_0[1] as usize]
                        .type_0 as u32
                        == DAV1D_WM_TYPE_TRANSLATION as i32 as u32)
                        as i32;
                    (*b).c2rust_unnamed
                        .c2rust_unnamed_0
                        .c2rust_unnamed
                        .c2rust_unnamed
                        .mv[1] = get_gmv_2d(
                        &raw mut *((*(*f).frame_hdr).gmv).as_mut_ptr().offset(
                            *((*b).c2rust_unnamed.c2rust_unnamed_0.ref_0)
                                .as_mut_ptr()
                                .offset(1) as isize,
                        ),
                        (*t).bx,
                        (*t).by,
                        bw4,
                        bh4,
                        (*f).frame_hdr,
                    ) as mv;
                }
                3 => {
                    (*b).c2rust_unnamed
                        .c2rust_unnamed_0
                        .c2rust_unnamed
                        .c2rust_unnamed
                        .mv[1] = mvstack_1[(*b).c2rust_unnamed.c2rust_unnamed_0.drl_idx as usize]
                        .mv
                        .mv[1] as mv;
                    let mv_prec_0: i32 =
                        (*(*f).frame_hdr).hp as i32 - (*(*f).frame_hdr).force_integer_mv as i32;
                    read_mv_residual(
                        ts,
                        &raw mut *((*b)
                            .c2rust_unnamed
                            .c2rust_unnamed_0
                            .c2rust_unnamed
                            .c2rust_unnamed
                            .mv)
                            .as_mut_ptr()
                            .offset(1),
                        mv_prec_0,
                    );
                }
                _ => {}
            }
            if 0 != 0
                && (*(*f).frame_hdr).frame_offset as i32 == 2
                && (*t).by >= 0
                && (*t).by < 4
                && (*t).bx >= 8
                && (*t).bx < 12
            {
                printf(
                    b"Post-residual_mv[1:y=%d,x=%d,2:y=%d,x=%d]: r=%d\n\0" as *const u8
                        as *const core::ffi::c_char,
                    (*b).c2rust_unnamed
                        .c2rust_unnamed_0
                        .c2rust_unnamed
                        .c2rust_unnamed
                        .mv[0]
                        .c2rust_unnamed
                        .y as i32,
                    (*b).c2rust_unnamed
                        .c2rust_unnamed_0
                        .c2rust_unnamed
                        .c2rust_unnamed
                        .mv[0]
                        .c2rust_unnamed
                        .x as i32,
                    (*b).c2rust_unnamed
                        .c2rust_unnamed_0
                        .c2rust_unnamed
                        .c2rust_unnamed
                        .mv[1]
                        .c2rust_unnamed
                        .y as i32,
                    (*b).c2rust_unnamed
                        .c2rust_unnamed_0
                        .c2rust_unnamed
                        .c2rust_unnamed
                        .mv[1]
                        .c2rust_unnamed
                        .x as i32,
                    (*ts).msac.rng,
                );
            }
            let mut is_segwedge: i32 = 0;
            if (*(*f).seq_hdr).masked_compound != 0 {
                let mask_ctx: i32 = get_mask_comp_ctx((*t).a, &raw mut (*t).l, by4, bx4) as i32;
                is_segwedge = crate::simd::msac::dav1d_msac_decode_bool_adapt(
                    &raw mut (*ts).msac,
                    ((*ts).cdf.m.mask_comp[mask_ctx as usize]).as_mut_ptr(),
                ) as i32;
                if 0 != 0
                    && (*(*f).frame_hdr).frame_offset as i32 == 2
                    && (*t).by >= 0
                    && (*t).by < 4
                    && (*t).bx >= 8
                    && (*t).bx < 12
                {
                    printf(
                        b"Post-segwedge_vs_jntavg[%d,ctx=%d]: r=%d\n\0" as *const u8
                            as *const core::ffi::c_char,
                        is_segwedge,
                        mask_ctx,
                        (*ts).msac.rng,
                    );
                }
            }
            if is_segwedge == 0 {
                if (*(*f).seq_hdr).jnt_comp != 0 {
                    let jnt_ctx: i32 = get_jnt_comp_ctx(
                        (*(*f).seq_hdr).order_hint_n_bits as i32,
                        (*(*f).cur.frame_hdr).frame_offset as i32,
                        (*(*f).refp[(*b).c2rust_unnamed.c2rust_unnamed_0.ref_0[0] as usize]
                            .p
                            .frame_hdr)
                            .frame_offset as i32,
                        (*(*f).refp[(*b).c2rust_unnamed.c2rust_unnamed_0.ref_0[1] as usize]
                            .p
                            .frame_hdr)
                            .frame_offset as i32,
                        (*t).a,
                        &raw mut (*t).l,
                        by4,
                        bx4,
                    ) as i32;
                    (*b).c2rust_unnamed.c2rust_unnamed_0.comp_type = (COMP_INTER_WEIGHTED_AVG as i32
                        as u32)
                        .wrapping_add(crate::simd::msac::dav1d_msac_decode_bool_adapt(
                            &raw mut (*ts).msac,
                            ((*ts).cdf.m.jnt_comp[jnt_ctx as usize]).as_mut_ptr(),
                        ))
                        as u8;
                    if 0 != 0
                        && (*(*f).frame_hdr).frame_offset as i32 == 2
                        && (*t).by >= 0
                        && (*t).by < 4
                        && (*t).bx >= 8
                        && (*t).bx < 12
                    {
                        printf(
                            b"Post-jnt_comp[%d,ctx=%d[ac:%d,ar:%d,lc:%d,lr:%d]]: r=%d\n\0"
                                as *const u8
                                as *const core::ffi::c_char,
                            ((*b).c2rust_unnamed.c2rust_unnamed_0.comp_type as i32
                                == COMP_INTER_AVG as i32) as i32,
                            jnt_ctx,
                            (*(*t).a).comp_type[bx4 as usize] as i32,
                            (*(*t).a).ref_0[0][bx4 as usize] as i32,
                            (*t).l.comp_type[by4 as usize] as i32,
                            (*t).l.ref_0[0][by4 as usize] as i32,
                            (*ts).msac.rng,
                        );
                    }
                } else {
                    (*b).c2rust_unnamed.c2rust_unnamed_0.comp_type = COMP_INTER_AVG as i32 as u8;
                }
            } else {
                if wedge_allowed_mask & (1 << bs as u32) as u32 != 0 {
                    let ctx_5: i32 = dav1d_wedge_ctx_lut[bs as usize] as i32;
                    (*b).c2rust_unnamed.c2rust_unnamed_0.comp_type = (COMP_INTER_WEDGE as i32
                        as u32)
                        .wrapping_sub(crate::simd::msac::dav1d_msac_decode_bool_adapt(
                            &raw mut (*ts).msac,
                            ((*ts).cdf.m.wedge_comp[ctx_5 as usize]).as_mut_ptr(),
                        ))
                        as u8;
                    if (*b).c2rust_unnamed.c2rust_unnamed_0.comp_type as i32
                        == COMP_INTER_WEDGE as i32
                    {
                        (*b).c2rust_unnamed
                            .c2rust_unnamed_0
                            .c2rust_unnamed
                            .c2rust_unnamed
                            .wedge_idx = crate::simd::msac::dav1d_msac_decode_symbol_adapt16(
                            &raw mut (*ts).msac,
                            ((*ts).cdf.m.wedge_idx[ctx_5 as usize]).as_mut_ptr(),
                            15 as usize,
                        ) as u8;
                    }
                } else {
                    (*b).c2rust_unnamed.c2rust_unnamed_0.comp_type = COMP_INTER_SEG as i32 as u8;
                }
                (*b).c2rust_unnamed
                    .c2rust_unnamed_0
                    .c2rust_unnamed
                    .c2rust_unnamed
                    .mask_sign =
                    crate::simd::msac::dav1d_msac_decode_bool_equi(&raw mut (*ts).msac) as u8;
                if 0 != 0
                    && (*(*f).frame_hdr).frame_offset as i32 == 2
                    && (*t).by >= 0
                    && (*t).by < 4
                    && (*t).bx >= 8
                    && (*t).bx < 12
                {
                    printf(
                        b"Post-seg/wedge[%d,wedge_idx=%d,sign=%d]: r=%d\n\0" as *const u8
                            as *const core::ffi::c_char,
                        ((*b).c2rust_unnamed.c2rust_unnamed_0.comp_type as i32
                            == COMP_INTER_WEDGE as i32) as i32,
                        (*b).c2rust_unnamed
                            .c2rust_unnamed_0
                            .c2rust_unnamed
                            .c2rust_unnamed
                            .wedge_idx as i32,
                        (*b).c2rust_unnamed
                            .c2rust_unnamed_0
                            .c2rust_unnamed
                            .c2rust_unnamed
                            .mask_sign as i32,
                        (*ts).msac.rng,
                    );
                }
            }
        } else {
            (*b).c2rust_unnamed.c2rust_unnamed_0.comp_type = COMP_INTER_NONE as i32 as u8;
            if !seg.is_null() && (*seg).ref_0 as i32 > 0 {
                (*b).c2rust_unnamed.c2rust_unnamed_0.ref_0[0] = ((*seg).ref_0 as i32 - 1) as i8;
            } else if !seg.is_null() && ((*seg).globalmv as i32 != 0 || (*seg).skip as i32 != 0) {
                (*b).c2rust_unnamed.c2rust_unnamed_0.ref_0[0] = 0 as i8;
            } else {
                let ctx1_0: i32 =
                    av1_get_ref_ctx((*t).a, &raw mut (*t).l, by4, bx4, have_top, have_left) as i32;
                if crate::simd::msac::dav1d_msac_decode_bool_adapt(
                    &raw mut (*ts).msac,
                    ((*ts).cdf.m.ref_0[0][ctx1_0 as usize]).as_mut_ptr(),
                ) != 0
                {
                    let ctx2_1: i32 =
                        av1_get_bwd_ref_ctx((*t).a, &raw mut (*t).l, by4, bx4, have_top, have_left)
                            as i32;
                    if crate::simd::msac::dav1d_msac_decode_bool_adapt(
                        &raw mut (*ts).msac,
                        ((*ts).cdf.m.ref_0[1][ctx2_1 as usize]).as_mut_ptr(),
                    ) != 0
                    {
                        (*b).c2rust_unnamed.c2rust_unnamed_0.ref_0[0] = 6 as i8;
                    } else {
                        let ctx3_0: i32 = av1_get_bwd_ref_1_ctx(
                            (*t).a,
                            &raw mut (*t).l,
                            by4,
                            bx4,
                            have_top,
                            have_left,
                        ) as i32;
                        (*b).c2rust_unnamed.c2rust_unnamed_0.ref_0[0] = (4 as u32).wrapping_add(
                            crate::simd::msac::dav1d_msac_decode_bool_adapt(
                                &raw mut (*ts).msac,
                                ((*ts).cdf.m.ref_0[5][ctx3_0 as usize]).as_mut_ptr(),
                            ),
                        )
                            as i8;
                    }
                } else {
                    let ctx2_2: i32 =
                        av1_get_fwd_ref_ctx((*t).a, &raw mut (*t).l, by4, bx4, have_top, have_left)
                            as i32;
                    if crate::simd::msac::dav1d_msac_decode_bool_adapt(
                        &raw mut (*ts).msac,
                        ((*ts).cdf.m.ref_0[2][ctx2_2 as usize]).as_mut_ptr(),
                    ) != 0
                    {
                        let ctx3_1: i32 = av1_get_fwd_ref_2_ctx(
                            (*t).a,
                            &raw mut (*t).l,
                            by4,
                            bx4,
                            have_top,
                            have_left,
                        ) as i32;
                        (*b).c2rust_unnamed.c2rust_unnamed_0.ref_0[0] = (2 as u32).wrapping_add(
                            crate::simd::msac::dav1d_msac_decode_bool_adapt(
                                &raw mut (*ts).msac,
                                ((*ts).cdf.m.ref_0[4][ctx3_1 as usize]).as_mut_ptr(),
                            ),
                        )
                            as i8;
                    } else {
                        let ctx3_2: i32 = av1_get_fwd_ref_1_ctx(
                            (*t).a,
                            &raw mut (*t).l,
                            by4,
                            bx4,
                            have_top,
                            have_left,
                        ) as i32;
                        (*b).c2rust_unnamed.c2rust_unnamed_0.ref_0[0] =
                            crate::simd::msac::dav1d_msac_decode_bool_adapt(
                                &raw mut (*ts).msac,
                                ((*ts).cdf.m.ref_0[3][ctx3_2 as usize]).as_mut_ptr(),
                            ) as i8;
                    }
                }
                if 0 != 0
                    && (*(*f).frame_hdr).frame_offset as i32 == 2
                    && (*t).by >= 0
                    && (*t).by < 4
                    && (*t).bx >= 8
                    && (*t).bx < 12
                {
                    printf(
                        b"Post-ref[%d]: r=%d\n\0" as *const u8 as *const core::ffi::c_char,
                        (*b).c2rust_unnamed.c2rust_unnamed_0.ref_0[0] as i32,
                        (*ts).msac.rng,
                    );
                }
            }
            (*b).c2rust_unnamed.c2rust_unnamed_0.ref_0[1] = -1 as i8;
            let mut mvstack_2: [refmvs_candidate; 8] = [refmvs_candidate {
                mv: refmvs_mvpair {
                    mv: [mv {
                        c2rust_unnamed: mv_yx { y: 0, x: 0 },
                    }; 2],
                },
                weight: 0,
            }; 8];
            let mut n_mvs_2: i32 = 0;
            let mut ctx_6: i32 = 0;
            dav1d_refmvs_find(
                &raw mut (*t).rt,
                mvstack_2.as_mut_ptr(),
                &raw mut n_mvs_2,
                &raw mut ctx_6,
                refmvs_refpair {
                    ref_0: [
                        ((*b).c2rust_unnamed.c2rust_unnamed_0.ref_0[0] as i32 + 1) as i8,
                        -1 as i8,
                    ],
                },
                bs,
                intra_edge_flags,
                (*t).by,
                (*t).bx,
            );
            if !seg.is_null() && ((*seg).skip as i32 != 0 || (*seg).globalmv as i32 != 0)
                || crate::simd::msac::dav1d_msac_decode_bool_adapt(
                    &raw mut (*ts).msac,
                    ((*ts).cdf.m.newmv_mode[(ctx_6 & 7) as usize]).as_mut_ptr(),
                ) != 0
            {
                if !seg.is_null() && ((*seg).skip as i32 != 0 || (*seg).globalmv as i32 != 0)
                    || crate::simd::msac::dav1d_msac_decode_bool_adapt(
                        &raw mut (*ts).msac,
                        ((*ts).cdf.m.globalmv_mode[(ctx_6 >> 3 & 1) as usize]).as_mut_ptr(),
                    ) == 0
                {
                    (*b).c2rust_unnamed.c2rust_unnamed_0.inter_mode = GLOBALMV as i32 as u8;
                    (*b).c2rust_unnamed
                        .c2rust_unnamed_0
                        .c2rust_unnamed
                        .c2rust_unnamed
                        .mv[0] = get_gmv_2d(
                        &raw mut *((*(*f).frame_hdr).gmv).as_mut_ptr().offset(
                            *((*b).c2rust_unnamed.c2rust_unnamed_0.ref_0)
                                .as_mut_ptr()
                                .offset(0) as isize,
                        ),
                        (*t).bx,
                        (*t).by,
                        bw4,
                        bh4,
                        (*f).frame_hdr,
                    ) as mv;
                    has_subpel_filter = (imin(bw4, bh4) == 1
                        || (*(*f).frame_hdr).gmv
                            [(*b).c2rust_unnamed.c2rust_unnamed_0.ref_0[0] as usize]
                            .type_0 as u32
                            == DAV1D_WM_TYPE_TRANSLATION as i32 as u32)
                        as i32;
                } else {
                    has_subpel_filter = 1;
                    if crate::simd::msac::dav1d_msac_decode_bool_adapt(
                        &raw mut (*ts).msac,
                        ((*ts).cdf.m.refmv_mode[(ctx_6 >> 4 & 15) as usize]).as_mut_ptr(),
                    ) != 0
                    {
                        (*b).c2rust_unnamed.c2rust_unnamed_0.inter_mode = NEARMV as i32 as u8;
                        (*b).c2rust_unnamed.c2rust_unnamed_0.drl_idx = NEARER_DRL as i32 as u8;
                        if n_mvs_2 > 2 {
                            let drl_ctx_v2_1: i32 =
                                get_drl_context(mvstack_2.as_mut_ptr(), 1) as i32;
                            (*b).c2rust_unnamed.c2rust_unnamed_0.drl_idx =
                                ((*b).c2rust_unnamed.c2rust_unnamed_0.drl_idx as u32).wrapping_add(
                                    crate::simd::msac::dav1d_msac_decode_bool_adapt(
                                        &raw mut (*ts).msac,
                                        ((*ts).cdf.m.drl_bit[drl_ctx_v2_1 as usize]).as_mut_ptr(),
                                    ),
                                ) as u8 as u8;
                            if (*b).c2rust_unnamed.c2rust_unnamed_0.drl_idx as i32
                                == NEAR_DRL as i32
                                && n_mvs_2 > 3
                            {
                                let drl_ctx_v3_0: i32 =
                                    get_drl_context(mvstack_2.as_mut_ptr(), 2) as i32;
                                (*b).c2rust_unnamed.c2rust_unnamed_0.drl_idx =
                                    ((*b).c2rust_unnamed.c2rust_unnamed_0.drl_idx as u32)
                                        .wrapping_add(
                                            crate::simd::msac::dav1d_msac_decode_bool_adapt(
                                                &raw mut (*ts).msac,
                                                ((*ts).cdf.m.drl_bit[drl_ctx_v3_0 as usize])
                                                    .as_mut_ptr(),
                                            ),
                                        ) as u8 as u8;
                            }
                        }
                    } else {
                        (*b).c2rust_unnamed.c2rust_unnamed_0.inter_mode = NEARESTMV as i32 as u8;
                        (*b).c2rust_unnamed.c2rust_unnamed_0.drl_idx = NEAREST_DRL as i32 as u8;
                    }
                    if !((*b).c2rust_unnamed.c2rust_unnamed_0.drl_idx as i32 >= NEAREST_DRL as i32
                        && (*b).c2rust_unnamed.c2rust_unnamed_0.drl_idx as i32
                            <= NEARISH_DRL as i32) as i32
                        as core::ffi::c_long
                        != 0
                    {
                        crate::platform::assertion(
                            (::core::mem::transmute::<[u8; 9], [core::ffi::c_char; 9]>(
                                *b"decode_b\0",
                            ))
                            .as_ptr(),
                            b"decode.c\0" as *const u8 as *const core::ffi::c_char,
                            1704,
                            b"b->drl_idx >= NEAREST_DRL && b->drl_idx <= NEARISH_DRL\0" as *const u8
                                as *const core::ffi::c_char,
                        );
                    } else {
                    };
                    (*b).c2rust_unnamed
                        .c2rust_unnamed_0
                        .c2rust_unnamed
                        .c2rust_unnamed
                        .mv[0] = mvstack_2[(*b).c2rust_unnamed.c2rust_unnamed_0.drl_idx as usize]
                        .mv
                        .mv[0] as mv;
                    if ((*b).c2rust_unnamed.c2rust_unnamed_0.drl_idx as i32) < NEAR_DRL as i32 {
                        fix_mv_precision(
                            (*f).frame_hdr,
                            &raw mut *((*b)
                                .c2rust_unnamed
                                .c2rust_unnamed_0
                                .c2rust_unnamed
                                .c2rust_unnamed
                                .mv)
                                .as_mut_ptr()
                                .offset(0),
                        );
                    }
                }
                if 0 != 0
                    && (*(*f).frame_hdr).frame_offset as i32 == 2
                    && (*t).by >= 0
                    && (*t).by < 4
                    && (*t).bx >= 8
                    && (*t).bx < 12
                {
                    printf(
                        b"Post-intermode[%d,drl=%d,mv=y:%d,x:%d,n_mvs=%d]: r=%d\n\0" as *const u8
                            as *const core::ffi::c_char,
                        (*b).c2rust_unnamed.c2rust_unnamed_0.inter_mode as i32,
                        (*b).c2rust_unnamed.c2rust_unnamed_0.drl_idx as i32,
                        (*b).c2rust_unnamed
                            .c2rust_unnamed_0
                            .c2rust_unnamed
                            .c2rust_unnamed
                            .mv[0]
                            .c2rust_unnamed
                            .y as i32,
                        (*b).c2rust_unnamed
                            .c2rust_unnamed_0
                            .c2rust_unnamed
                            .c2rust_unnamed
                            .mv[0]
                            .c2rust_unnamed
                            .x as i32,
                        n_mvs_2,
                        (*ts).msac.rng,
                    );
                }
            } else {
                has_subpel_filter = 1;
                (*b).c2rust_unnamed.c2rust_unnamed_0.inter_mode = NEWMV as i32 as u8;
                (*b).c2rust_unnamed.c2rust_unnamed_0.drl_idx = NEAREST_DRL as i32 as u8;
                if n_mvs_2 > 1 {
                    let drl_ctx_v1_0: i32 = get_drl_context(mvstack_2.as_mut_ptr(), 0) as i32;
                    (*b).c2rust_unnamed.c2rust_unnamed_0.drl_idx =
                        ((*b).c2rust_unnamed.c2rust_unnamed_0.drl_idx as u32).wrapping_add(
                            crate::simd::msac::dav1d_msac_decode_bool_adapt(
                                &raw mut (*ts).msac,
                                ((*ts).cdf.m.drl_bit[drl_ctx_v1_0 as usize]).as_mut_ptr(),
                            ),
                        ) as u8 as u8;
                    if (*b).c2rust_unnamed.c2rust_unnamed_0.drl_idx as i32 == NEARER_DRL as i32
                        && n_mvs_2 > 2
                    {
                        let drl_ctx_v2_2: i32 = get_drl_context(mvstack_2.as_mut_ptr(), 1) as i32;
                        (*b).c2rust_unnamed.c2rust_unnamed_0.drl_idx =
                            ((*b).c2rust_unnamed.c2rust_unnamed_0.drl_idx as u32).wrapping_add(
                                crate::simd::msac::dav1d_msac_decode_bool_adapt(
                                    &raw mut (*ts).msac,
                                    ((*ts).cdf.m.drl_bit[drl_ctx_v2_2 as usize]).as_mut_ptr(),
                                ),
                            ) as u8 as u8;
                    }
                }
                if !((*b).c2rust_unnamed.c2rust_unnamed_0.drl_idx as i32 >= NEAREST_DRL as i32
                    && (*b).c2rust_unnamed.c2rust_unnamed_0.drl_idx as i32 <= NEARISH_DRL as i32)
                    as i32 as core::ffi::c_long
                    != 0
                {
                    crate::platform::assertion(
                        (::core::mem::transmute::<[u8; 9], [core::ffi::c_char; 9]>(*b"decode_b\0"))
                            .as_ptr(),
                        b"decode.c\0" as *const u8 as *const core::ffi::c_char,
                        1728,
                        b"b->drl_idx >= NEAREST_DRL && b->drl_idx <= NEARISH_DRL\0" as *const u8
                            as *const core::ffi::c_char,
                    );
                } else {
                };
                if n_mvs_2 > 1 {
                    (*b).c2rust_unnamed
                        .c2rust_unnamed_0
                        .c2rust_unnamed
                        .c2rust_unnamed
                        .mv[0] = mvstack_2[(*b).c2rust_unnamed.c2rust_unnamed_0.drl_idx as usize]
                        .mv
                        .mv[0] as mv;
                } else {
                    if ((*b).c2rust_unnamed.c2rust_unnamed_0.drl_idx != 0) as i32
                        as core::ffi::c_long
                        != 0
                    {
                        crate::platform::assertion(
                            (::core::mem::transmute::<[u8; 9], [core::ffi::c_char; 9]>(
                                *b"decode_b\0",
                            ))
                            .as_ptr(),
                            b"decode.c\0" as *const u8 as *const core::ffi::c_char,
                            1732,
                            b"!b->drl_idx\0" as *const u8 as *const core::ffi::c_char,
                        );
                    } else {
                    };
                    (*b).c2rust_unnamed
                        .c2rust_unnamed_0
                        .c2rust_unnamed
                        .c2rust_unnamed
                        .mv[0] = mvstack_2[0].mv.mv[0] as mv;
                    fix_mv_precision(
                        (*f).frame_hdr,
                        &raw mut *((*b)
                            .c2rust_unnamed
                            .c2rust_unnamed_0
                            .c2rust_unnamed
                            .c2rust_unnamed
                            .mv)
                            .as_mut_ptr()
                            .offset(0),
                    );
                }
                if 0 != 0
                    && (*(*f).frame_hdr).frame_offset as i32 == 2
                    && (*t).by >= 0
                    && (*t).by < 4
                    && (*t).bx >= 8
                    && (*t).bx < 12
                {
                    printf(
                        b"Post-intermode[%d,drl=%d]: r=%d\n\0" as *const u8
                            as *const core::ffi::c_char,
                        (*b).c2rust_unnamed.c2rust_unnamed_0.inter_mode as i32,
                        (*b).c2rust_unnamed.c2rust_unnamed_0.drl_idx as i32,
                        (*ts).msac.rng,
                    );
                }
                let mv_prec_1: i32 =
                    (*(*f).frame_hdr).hp as i32 - (*(*f).frame_hdr).force_integer_mv as i32;
                read_mv_residual(
                    ts,
                    &raw mut *((*b)
                        .c2rust_unnamed
                        .c2rust_unnamed_0
                        .c2rust_unnamed
                        .c2rust_unnamed
                        .mv)
                        .as_mut_ptr()
                        .offset(0),
                    mv_prec_1,
                );
                if 0 != 0
                    && (*(*f).frame_hdr).frame_offset as i32 == 2
                    && (*t).by >= 0
                    && (*t).by < 4
                    && (*t).bx >= 8
                    && (*t).bx < 12
                {
                    printf(
                        b"Post-residualmv[mv=y:%d,x:%d]: r=%d\n\0" as *const u8
                            as *const core::ffi::c_char,
                        (*b).c2rust_unnamed
                            .c2rust_unnamed_0
                            .c2rust_unnamed
                            .c2rust_unnamed
                            .mv[0]
                            .c2rust_unnamed
                            .y as i32,
                        (*b).c2rust_unnamed
                            .c2rust_unnamed_0
                            .c2rust_unnamed
                            .c2rust_unnamed
                            .mv[0]
                            .c2rust_unnamed
                            .x as i32,
                        (*ts).msac.rng,
                    );
                }
            }
            let ii_sz_grp: i32 = dav1d_ymode_size_context[bs as usize] as i32;
            if (*(*f).seq_hdr).inter_intra as i32 != 0
                && interintra_allowed_mask & (1 << bs as u32) as u32 != 0
                && crate::simd::msac::dav1d_msac_decode_bool_adapt(
                    &raw mut (*ts).msac,
                    ((*ts).cdf.m.interintra[ii_sz_grp as usize]).as_mut_ptr(),
                ) != 0
            {
                (*b).c2rust_unnamed
                    .c2rust_unnamed_0
                    .c2rust_unnamed
                    .c2rust_unnamed
                    .interintra_mode = crate::simd::msac::dav1d_msac_decode_symbol_adapt4(
                    &raw mut (*ts).msac,
                    ((*ts).cdf.m.interintra_mode[ii_sz_grp as usize]).as_mut_ptr(),
                    (N_INTER_INTRA_PRED_MODES as i32 - 1) as usize,
                ) as u8;
                let wedge_ctx: i32 = dav1d_wedge_ctx_lut[bs as usize] as i32;
                (*b).c2rust_unnamed.c2rust_unnamed_0.interintra_type = (INTER_INTRA_BLEND as i32
                    as u32)
                    .wrapping_add(crate::simd::msac::dav1d_msac_decode_bool_adapt(
                        &raw mut (*ts).msac,
                        ((*ts).cdf.m.interintra_wedge[wedge_ctx as usize]).as_mut_ptr(),
                    )) as u8;
                if (*b).c2rust_unnamed.c2rust_unnamed_0.interintra_type as i32
                    == INTER_INTRA_WEDGE as i32
                {
                    (*b).c2rust_unnamed
                        .c2rust_unnamed_0
                        .c2rust_unnamed
                        .c2rust_unnamed
                        .wedge_idx = crate::simd::msac::dav1d_msac_decode_symbol_adapt16(
                        &raw mut (*ts).msac,
                        ((*ts).cdf.m.wedge_idx[wedge_ctx as usize]).as_mut_ptr(),
                        15 as usize,
                    ) as u8;
                }
            } else {
                (*b).c2rust_unnamed.c2rust_unnamed_0.interintra_type =
                    INTER_INTRA_NONE as i32 as u8;
            }
            if 0 != 0
                && (*(*f).frame_hdr).frame_offset as i32 == 2
                && (*t).by >= 0
                && (*t).by < 4
                && (*t).bx >= 8
                && (*t).bx < 12
                && (*(*f).seq_hdr).inter_intra as i32 != 0
                && interintra_allowed_mask & (1 << bs as u32) as u32 != 0
            {
                printf(
                    b"Post-interintra[t=%d,m=%d,w=%d]: r=%d\n\0" as *const u8
                        as *const core::ffi::c_char,
                    (*b).c2rust_unnamed.c2rust_unnamed_0.interintra_type as i32,
                    (*b).c2rust_unnamed
                        .c2rust_unnamed_0
                        .c2rust_unnamed
                        .c2rust_unnamed
                        .interintra_mode as i32,
                    (*b).c2rust_unnamed
                        .c2rust_unnamed_0
                        .c2rust_unnamed
                        .c2rust_unnamed
                        .wedge_idx as i32,
                    (*ts).msac.rng,
                );
            }
            if (*(*f).frame_hdr).switchable_motion_mode as i32 != 0
                && (*b).c2rust_unnamed.c2rust_unnamed_0.interintra_type as i32
                    == INTER_INTRA_NONE as i32
                && imin(bw4, bh4) >= 2
                && !((*(*f).frame_hdr).force_integer_mv == 0
                    && (*b).c2rust_unnamed.c2rust_unnamed_0.inter_mode as i32 == GLOBALMV as i32
                    && (*(*f).frame_hdr).gmv[(*b).c2rust_unnamed.c2rust_unnamed_0.ref_0[0] as usize]
                        .type_0 as u32
                        > DAV1D_WM_TYPE_TRANSLATION as i32 as u32)
                && (have_left != 0
                    && findoddzero(
                        &raw mut *((*t).l.intra).as_mut_ptr().offset((by4 + 1) as isize),
                        h4 >> 1,
                    ) != 0
                    || have_top != 0
                        && findoddzero(
                            &raw mut *((*(*t).a).intra).as_mut_ptr().offset((bx4 + 1) as isize),
                            w4 >> 1,
                        ) != 0)
            {
                let mut mask: [u64; 2] = [0 as u64, 0 as u64];
                find_matching_ref(
                    t,
                    intra_edge_flags,
                    bw4,
                    bh4,
                    w4,
                    h4,
                    have_left,
                    have_top,
                    (*b).c2rust_unnamed.c2rust_unnamed_0.ref_0[0] as i32,
                    mask.as_mut_ptr(),
                );
                let allow_warp: i32 =
                    ((*f).svc[(*b).c2rust_unnamed.c2rust_unnamed_0.ref_0[0] as usize][0].scale == 0
                        && (*(*f).frame_hdr).force_integer_mv == 0
                        && (*(*f).frame_hdr).warp_motion as i32 != 0
                        && mask[0] | mask[1] != 0) as i32;
                (*b).c2rust_unnamed.c2rust_unnamed_0.motion_mode = (if allow_warp != 0 {
                    crate::simd::msac::dav1d_msac_decode_symbol_adapt4(
                        &raw mut (*ts).msac,
                        ((*ts).cdf.m.motion_mode[bs as usize]).as_mut_ptr(),
                        2 as usize,
                    )
                } else {
                    crate::simd::msac::dav1d_msac_decode_bool_adapt(
                        &raw mut (*ts).msac,
                        ((*ts).cdf.m.obmc[bs as usize]).as_mut_ptr(),
                    )
                }) as u8;
                if (*b).c2rust_unnamed.c2rust_unnamed_0.motion_mode as i32 == MM_WARP as i32 {
                    has_subpel_filter = 0;
                    derive_warpmv(
                        t,
                        bw4,
                        bh4,
                        mask.as_mut_ptr() as *const u64,
                        (*b).c2rust_unnamed
                            .c2rust_unnamed_0
                            .c2rust_unnamed
                            .c2rust_unnamed
                            .mv[0],
                        &raw mut (*t).warpmv,
                    );
                    if 0 != 0
                        && (*(*f).frame_hdr).frame_offset as i32 == 2
                        && (*t).by >= 0
                        && (*t).by < 4
                        && (*t).bx >= 8
                        && (*t).bx < 12
                    {
                        printf(
                            b"[ %c%x %c%x %c%x\n  %c%x %c%x %c%x ]\nalpha=%c%x, beta=%c%x, gamma=%c%x, delta=%c%x, mv=y:%d,x:%d\n\0"
                                as *const u8 as *const core::ffi::c_char,
                            if (*t).warpmv.matrix[0]
                                < 0
                            {
                                '-' as i32
                            } else {
                                ' ' as i32
                            },
                            abs((*t).warpmv.matrix[0]),
                            if (*t).warpmv.matrix[1]
                                < 0
                            {
                                '-' as i32
                            } else {
                                ' ' as i32
                            },
                            abs((*t).warpmv.matrix[1]),
                            if (*t).warpmv.matrix[2]
                                < 0
                            {
                                '-' as i32
                            } else {
                                ' ' as i32
                            },
                            abs((*t).warpmv.matrix[2]),
                            if (*t).warpmv.matrix[3]
                                < 0
                            {
                                '-' as i32
                            } else {
                                ' ' as i32
                            },
                            abs((*t).warpmv.matrix[3]),
                            if (*t).warpmv.matrix[4]
                                < 0
                            {
                                '-' as i32
                            } else {
                                ' ' as i32
                            },
                            abs((*t).warpmv.matrix[4]),
                            if (*t).warpmv.matrix[5]
                                < 0
                            {
                                '-' as i32
                            } else {
                                ' ' as i32
                            },
                            abs((*t).warpmv.matrix[5]),
                            if ((*t).warpmv.u.p.alpha as i32)
                                < 0
                            {
                                '-' as i32
                            } else {
                                ' ' as i32
                            },
                            abs((*t).warpmv.u.p.alpha as i32),
                            if ((*t).warpmv.u.p.beta as i32)
                                < 0
                            {
                                '-' as i32
                            } else {
                                ' ' as i32
                            },
                            abs((*t).warpmv.u.p.beta as i32),
                            if ((*t).warpmv.u.p.gamma as i32)
                                < 0
                            {
                                '-' as i32
                            } else {
                                ' ' as i32
                            },
                            abs((*t).warpmv.u.p.gamma as i32),
                            if ((*t).warpmv.u.p.delta as i32)
                                < 0
                            {
                                '-' as i32
                            } else {
                                ' ' as i32
                            },
                            abs((*t).warpmv.u.p.delta as i32),
                            (*b)
                                .c2rust_unnamed
                                .c2rust_unnamed_0
                                .c2rust_unnamed
                                .c2rust_unnamed
                                .mv[0]
                                .c2rust_unnamed
                                .y as i32,
                            (*b)
                                .c2rust_unnamed
                                .c2rust_unnamed_0
                                .c2rust_unnamed
                                .c2rust_unnamed
                                .mv[0]
                                .c2rust_unnamed
                                .x as i32,
                        );
                    }
                    if (*t).frame_thread.pass != 0 {
                        if (*t).warpmv.type_0 as u32 == DAV1D_WM_TYPE_AFFINE as i32 as u32 {
                            (*b).c2rust_unnamed
                                .c2rust_unnamed_0
                                .c2rust_unnamed
                                .c2rust_unnamed_0
                                .matrix[0] = ((*t).warpmv.matrix[2] - 0x10000) as i16;
                            (*b).c2rust_unnamed
                                .c2rust_unnamed_0
                                .c2rust_unnamed
                                .c2rust_unnamed_0
                                .matrix[1] = (*t).warpmv.matrix[3] as i16;
                            (*b).c2rust_unnamed
                                .c2rust_unnamed_0
                                .c2rust_unnamed
                                .c2rust_unnamed_0
                                .matrix[2] = (*t).warpmv.matrix[4] as i16;
                            (*b).c2rust_unnamed
                                .c2rust_unnamed_0
                                .c2rust_unnamed
                                .c2rust_unnamed_0
                                .matrix[3] = ((*t).warpmv.matrix[5] - 0x10000) as i16;
                        } else {
                            (*b).c2rust_unnamed
                                .c2rust_unnamed_0
                                .c2rust_unnamed
                                .c2rust_unnamed_0
                                .matrix[0] = (i16::MIN as i32) as i16;
                        }
                    }
                }
                if 0 != 0
                    && (*(*f).frame_hdr).frame_offset as i32 == 2
                    && (*t).by >= 0
                    && (*t).by < 4
                    && (*t).bx >= 8
                    && (*t).bx < 12
                {
                    printf(
                        b"Post-motionmode[%d]: r=%d [mask: 0x%llx/0x%llx]\n\0" as *const u8
                            as *const core::ffi::c_char,
                        (*b).c2rust_unnamed.c2rust_unnamed_0.motion_mode as i32,
                        (*ts).msac.rng,
                        mask[0],
                        mask[1],
                    );
                }
            } else {
                (*b).c2rust_unnamed.c2rust_unnamed_0.motion_mode = MM_TRANSLATION as i32 as u8;
            }
        }
        let mut filter_0: [Dav1dFilterMode; 2] = [DAV1D_FILTER_8TAP_REGULAR; 2];
        if (*(*f).frame_hdr).subpel_filter_mode as u32 == DAV1D_FILTER_SWITCHABLE as i32 as u32 {
            if has_subpel_filter != 0 {
                let comp: i32 = ((*b).c2rust_unnamed.c2rust_unnamed_0.comp_type as i32
                    != COMP_INTER_NONE as i32) as i32;
                let ctx1_1: i32 = get_filter_ctx(
                    (*t).a,
                    &raw mut (*t).l,
                    comp,
                    0,
                    (*b).c2rust_unnamed.c2rust_unnamed_0.ref_0[0] as i32,
                    by4,
                    bx4,
                ) as i32;
                filter_0[0] = crate::simd::msac::dav1d_msac_decode_symbol_adapt4(
                    &raw mut (*ts).msac,
                    ((*ts).cdf.m.filter[0][ctx1_1 as usize]).as_mut_ptr(),
                    (DAV1D_N_SWITCHABLE_FILTERS as i32 - 1) as usize,
                ) as Dav1dFilterMode;
                if (*(*f).seq_hdr).dual_filter != 0 {
                    let ctx2_3: i32 = get_filter_ctx(
                        (*t).a,
                        &raw mut (*t).l,
                        comp,
                        1,
                        (*b).c2rust_unnamed.c2rust_unnamed_0.ref_0[0] as i32,
                        by4,
                        bx4,
                    ) as i32;
                    if 0 != 0
                        && (*(*f).frame_hdr).frame_offset as i32 == 2
                        && (*t).by >= 0
                        && (*t).by < 4
                        && (*t).bx >= 8
                        && (*t).bx < 12
                    {
                        printf(
                            b"Post-subpel_filter1[%d,ctx=%d]: r=%d\n\0" as *const u8
                                as *const core::ffi::c_char,
                            filter_0[0] as u32,
                            ctx1_1,
                            (*ts).msac.rng,
                        );
                    }
                    filter_0[1] = crate::simd::msac::dav1d_msac_decode_symbol_adapt4(
                        &raw mut (*ts).msac,
                        ((*ts).cdf.m.filter[1][ctx2_3 as usize]).as_mut_ptr(),
                        (DAV1D_N_SWITCHABLE_FILTERS as i32 - 1) as usize,
                    ) as Dav1dFilterMode;
                    if 0 != 0
                        && (*(*f).frame_hdr).frame_offset as i32 == 2
                        && (*t).by >= 0
                        && (*t).by < 4
                        && (*t).bx >= 8
                        && (*t).bx < 12
                    {
                        printf(
                            b"Post-subpel_filter2[%d,ctx=%d]: r=%d\n\0" as *const u8
                                as *const core::ffi::c_char,
                            filter_0[1] as u32,
                            ctx2_3,
                            (*ts).msac.rng,
                        );
                    }
                } else {
                    filter_0[1] = filter_0[0];
                    if 0 != 0
                        && (*(*f).frame_hdr).frame_offset as i32 == 2
                        && (*t).by >= 0
                        && (*t).by < 4
                        && (*t).bx >= 8
                        && (*t).bx < 12
                    {
                        printf(
                            b"Post-subpel_filter[%d,ctx=%d]: r=%d\n\0" as *const u8
                                as *const core::ffi::c_char,
                            filter_0[0] as u32,
                            ctx1_1,
                            (*ts).msac.rng,
                        );
                    }
                }
            } else {
                filter_0[1] = DAV1D_FILTER_8TAP_REGULAR;
                filter_0[0] = filter_0[1];
            }
        } else {
            filter_0[1] = (*(*f).frame_hdr).subpel_filter_mode;
            filter_0[0] = filter_0[1];
        }
        (*b).c2rust_unnamed.c2rust_unnamed_0.filter2d =
            dav1d_filter_2d[filter_0[1] as usize][filter_0[0] as usize];
        read_vartx_tree(t, b, bs, bx4, by4);
        if (*t).frame_thread.pass == 1 {
            ((*f).bd_fn.read_coef_blocks).expect("non-null function pointer")(t, bs, b);
        } else if ((*f).bd_fn.recon_b_inter).expect("non-null function pointer")(t, bs, b) != 0 {
            return -1;
        }
        if (*(*f).frame_hdr).loopfilter.level_y[0] as i32 != 0
            || (*(*f).frame_hdr).loopfilter.level_y[1] as i32 != 0
        {
            let is_globalmv: i32 = ((*b).c2rust_unnamed.c2rust_unnamed_0.inter_mode as i32
                == (if is_comp != 0 {
                    GLOBALMV_GLOBALMV as i32
                } else {
                    GLOBALMV as i32
                })) as i32;
            let lf_lvls: *const [[u8; 2]; 8] = &*(*(*(*((*ts).lflvl).offset((*b).seg_id as isize))
                .as_ptr()
                .offset(0))
            .as_ptr()
            .offset(
                (*((*b).c2rust_unnamed.c2rust_unnamed_0.ref_0)
                    .as_mut_ptr()
                    .offset(0) as i32
                    + 1) as isize,
            ))
            .as_ptr()
            .offset((is_globalmv == 0) as i32 as isize)
                as *const u8 as *const [[u8; 2]; 8];
            let tx_split: [u16; 2] = [
                (*b).c2rust_unnamed.c2rust_unnamed_0.tx_split0 as u16,
                (*b).c2rust_unnamed.c2rust_unnamed_0.tx_split1,
            ];
            let mut ytx: RectTxfmSize =
                (*b).c2rust_unnamed.c2rust_unnamed_0.max_ytx as RectTxfmSize;
            let mut uvtx: RectTxfmSize = (*b).uvtx as RectTxfmSize;
            if (*(*f).frame_hdr).segmentation.lossless[(*b).seg_id as usize] != 0 {
                ytx = TX_4X4 as i32 as RectTxfmSize;
                uvtx = TX_4X4 as i32 as RectTxfmSize;
            }
            dav1d_create_lf_mask_inter(
                (*t).lf_mask,
                (*f).lf.level,
                (*f).b4_stride,
                lf_lvls,
                (*t).bx,
                (*t).by,
                (*f).w4,
                (*f).h4,
                (*b).skip as i32,
                bs,
                ytx,
                tx_split.as_ptr(),
                uvtx,
                (*f).cur.p.layout,
                &raw mut *((*(*t).a).tx_lpf_y).as_mut_ptr().offset(bx4 as isize),
                &raw mut *((*t).l.tx_lpf_y).as_mut_ptr().offset(by4 as isize),
                if has_chroma != 0 {
                    &raw mut *((*(*t).a).tx_lpf_uv).as_mut_ptr().offset(cbx4 as isize)
                } else {
                    0 as *mut u8
                },
                if has_chroma != 0 {
                    &raw mut *((*t).l.tx_lpf_uv).as_mut_ptr().offset(cby4 as isize)
                } else {
                    0 as *mut u8
                },
            );
        }
        if is_comp != 0 {
            splat_tworef_mv((*f).c, t, bs, b, bw4, bh4);
        } else {
            splat_oneref_mv((*f).c, t, bs, b, bw4, bh4);
        }
        let mut edge_3: *mut BlockContext = (*t).a;
        let mut i_4: i32 = 0;
        let mut off_3: i32 = bx4;
        while i_4 < 2 {
            match *b_dim.offset((2 + i_4) as isize) as i32 {
                0 => {
                    (*(&raw mut *((*edge_3).seg_pred).as_mut_ptr().offset(off_3 as isize)
                        as *mut u8 as *mut alias8))
                        .u8_0 = (seg_pred * 0x1) as u8;
                    (*(&raw mut *((*edge_3).skip_mode).as_mut_ptr().offset(off_3 as isize)
                        as *mut u8 as *mut alias8))
                        .u8_0 = ((*b).skip_mode as i32 * 0x1) as u8;
                    (*(&raw mut *((*edge_3).intra).as_mut_ptr().offset(off_3 as isize) as *mut u8
                        as *mut alias8))
                        .u8_0 = (0 * 0x1) as u8;
                    (*(&raw mut *((*edge_3).skip).as_mut_ptr().offset(off_3 as isize) as *mut u8
                        as *mut alias8))
                        .u8_0 = ((*b).skip as i32 * 0x1) as u8;
                    (*(&raw mut *((*edge_3).pal_sz).as_mut_ptr().offset(off_3 as isize)
                        as *mut u8 as *mut alias8))
                        .u8_0 = (0 * 0x1)
                        as u8;
                    (*(&raw mut *(*((*t).pal_sz_uv).as_mut_ptr().offset(i_4 as isize))
                        .as_mut_ptr()
                        .offset(off_3 as isize) as *mut u8
                        as *mut alias8))
                        .u8_0 = (0 * 0x1) as u8;
                    (*(&raw mut *((*edge_3).tx_intra).as_mut_ptr().offset(off_3 as isize)
                        as *mut i8 as *mut alias8))
                        .u8_0 = (*b_dim.offset((2 + i_4) as isize)
                        as i32 * 0x1) as u8;
                    (*(&raw mut *((*edge_3).comp_type).as_mut_ptr().offset(off_3 as isize)
                        as *mut u8 as *mut alias8))
                        .u8_0 = ((*b).c2rust_unnamed.c2rust_unnamed_0.comp_type as i32 * 0x1) as u8;
                    (*(&raw mut *(*((*edge_3).filter).as_mut_ptr().offset(0))
                        .as_mut_ptr()
                        .offset(off_3 as isize) as *mut u8
                        as *mut alias8))
                        .u8_0 = (filter_0[0] as u32).wrapping_mul(0x1 as u32) as u8;
                    (*(&raw mut *(*((*edge_3).filter).as_mut_ptr().offset(1))
                        .as_mut_ptr()
                        .offset(off_3 as isize) as *mut u8
                        as *mut alias8))
                        .u8_0 = (filter_0[1] as u32).wrapping_mul(0x1 as u32) as u8;
                    (*(&raw mut *((*edge_3).mode).as_mut_ptr().offset(off_3 as isize) as *mut u8
                        as *mut alias8))
                        .u8_0 =
                        ((*b).c2rust_unnamed.c2rust_unnamed_0.inter_mode as i32 * 0x1) as u8;
                    (*(&raw mut *(*((*edge_3).ref_0).as_mut_ptr().offset(0))
                        .as_mut_ptr()
                        .offset(off_3 as isize) as *mut i8
                        as *mut alias8))
                        .u8_0 = ((*b).c2rust_unnamed.c2rust_unnamed_0.ref_0[0] as i32 * 0x1) as u8;
                    (*(&raw mut *(*((*edge_3).ref_0).as_mut_ptr().offset(1))
                        .as_mut_ptr()
                        .offset(off_3 as isize) as *mut i8
                        as *mut alias8))
                        .u8_0 =
                        ((*b).c2rust_unnamed.c2rust_unnamed_0.ref_0[1] as u8 as i32 * 0x1) as u8;
                }
                1 => {
                    (*(&raw mut *((*edge_3).seg_pred).as_mut_ptr().offset(off_3 as isize)
                        as *mut u8 as *mut alias16))
                        .u16_0 = (seg_pred * 0x101) as u16;
                    (*(&raw mut *((*edge_3).skip_mode).as_mut_ptr().offset(off_3 as isize)
                        as *mut u8 as *mut alias16))
                        .u16_0 = ((*b).skip_mode as i32 * 0x101) as u16;
                    (*(&raw mut *((*edge_3).intra).as_mut_ptr().offset(off_3 as isize) as *mut u8
                        as *mut alias16))
                        .u16_0 = (0 * 0x101) as u16;
                    (*(&raw mut *((*edge_3).skip).as_mut_ptr().offset(off_3 as isize) as *mut u8
                        as *mut alias16))
                        .u16_0 = ((*b).skip as i32 * 0x101) as u16;
                    (*(&raw mut *((*edge_3).pal_sz).as_mut_ptr().offset(off_3 as isize)
                        as *mut u8 as *mut alias16))
                        .u16_0 = (0 * 0x101)
                        as u16;
                    (*(&raw mut *(*((*t).pal_sz_uv).as_mut_ptr().offset(i_4 as isize))
                        .as_mut_ptr()
                        .offset(off_3 as isize) as *mut u8
                        as *mut alias16))
                        .u16_0 = (0 * 0x101) as u16;
                    (*(&raw mut *((*edge_3).tx_intra).as_mut_ptr().offset(off_3 as isize)
                        as *mut i8 as *mut alias16))
                        .u16_0 = (*b_dim.offset((2 + i_4) as isize)
                        as i32 * 0x101) as u16;
                    (*(&raw mut *((*edge_3).comp_type).as_mut_ptr().offset(off_3 as isize)
                        as *mut u8 as *mut alias16))
                        .u16_0 =
                        ((*b).c2rust_unnamed.c2rust_unnamed_0.comp_type as i32 * 0x101) as u16;
                    (*(&raw mut *(*((*edge_3).filter).as_mut_ptr().offset(0))
                        .as_mut_ptr()
                        .offset(off_3 as isize) as *mut u8
                        as *mut alias16))
                        .u16_0 = (filter_0[0] as u32).wrapping_mul(0x101 as u32) as u16;
                    (*(&raw mut *(*((*edge_3).filter).as_mut_ptr().offset(1))
                        .as_mut_ptr()
                        .offset(off_3 as isize) as *mut u8
                        as *mut alias16))
                        .u16_0 = (filter_0[1] as u32).wrapping_mul(0x101 as u32) as u16;
                    (*(&raw mut *((*edge_3).mode).as_mut_ptr().offset(off_3 as isize) as *mut u8
                        as *mut alias16))
                        .u16_0 =
                        ((*b).c2rust_unnamed.c2rust_unnamed_0.inter_mode as i32 * 0x101) as u16;
                    (*(&raw mut *(*((*edge_3).ref_0).as_mut_ptr().offset(0))
                        .as_mut_ptr()
                        .offset(off_3 as isize) as *mut i8
                        as *mut alias16))
                        .u16_0 =
                        ((*b).c2rust_unnamed.c2rust_unnamed_0.ref_0[0] as i32 * 0x101) as u16;
                    (*(&raw mut *(*((*edge_3).ref_0).as_mut_ptr().offset(1))
                        .as_mut_ptr()
                        .offset(off_3 as isize) as *mut i8
                        as *mut alias16))
                        .u16_0 =
                        ((*b).c2rust_unnamed.c2rust_unnamed_0.ref_0[1] as u8 as i32 * 0x101) as u16;
                }
                2 => {
                    (*(&raw mut *((*edge_3).seg_pred).as_mut_ptr().offset(off_3 as isize)
                        as *mut u8 as *mut alias32))
                        .u32_0 = (seg_pred as u32)
                        .wrapping_mul(0x1010101 as u32) as u32;
                    (*(&raw mut *((*edge_3).skip_mode).as_mut_ptr().offset(off_3 as isize)
                        as *mut u8 as *mut alias32))
                        .u32_0 = ((*b).skip_mode as u32).wrapping_mul(0x1010101 as u32) as u32;
                    (*(&raw mut *((*edge_3).intra).as_mut_ptr().offset(off_3 as isize) as *mut u8
                        as *mut alias32))
                        .u32_0 = (0 as u32).wrapping_mul(0x1010101 as u32) as u32;
                    (*(&raw mut *((*edge_3).skip).as_mut_ptr().offset(off_3 as isize) as *mut u8
                        as *mut alias32))
                        .u32_0 = ((*b).skip as u32).wrapping_mul(0x1010101 as u32) as u32;
                    (*(&raw mut *((*edge_3).pal_sz).as_mut_ptr().offset(off_3 as isize)
                        as *mut u8 as *mut alias32))
                        .u32_0 = (0 as u32)
                        .wrapping_mul(0x1010101 as u32) as u32;
                    (*(&raw mut *(*((*t).pal_sz_uv).as_mut_ptr().offset(i_4 as isize))
                        .as_mut_ptr()
                        .offset(off_3 as isize) as *mut u8
                        as *mut alias32))
                        .u32_0 = (0 as u32).wrapping_mul(0x1010101 as u32) as u32;
                    (*(&raw mut *((*edge_3).tx_intra).as_mut_ptr().offset(off_3 as isize)
                        as *mut i8 as *mut alias32))
                        .u32_0 = (*b_dim.offset((2 + i_4) as isize)
                        as u32)
                        .wrapping_mul(0x1010101 as u32) as u32;
                    (*(&raw mut *((*edge_3).comp_type).as_mut_ptr().offset(off_3 as isize)
                        as *mut u8 as *mut alias32))
                        .u32_0 = ((*b).c2rust_unnamed.c2rust_unnamed_0.comp_type as u32)
                        .wrapping_mul(0x1010101 as u32) as u32;
                    (*(&raw mut *(*((*edge_3).filter).as_mut_ptr().offset(0))
                        .as_mut_ptr()
                        .offset(off_3 as isize) as *mut u8
                        as *mut alias32))
                        .u32_0 = (filter_0[0] as u32).wrapping_mul(0x1010101 as u32) as u32;
                    (*(&raw mut *(*((*edge_3).filter).as_mut_ptr().offset(1))
                        .as_mut_ptr()
                        .offset(off_3 as isize) as *mut u8
                        as *mut alias32))
                        .u32_0 = (filter_0[1] as u32).wrapping_mul(0x1010101 as u32) as u32;
                    (*(&raw mut *((*edge_3).mode).as_mut_ptr().offset(off_3 as isize) as *mut u8
                        as *mut alias32))
                        .u32_0 = ((*b).c2rust_unnamed.c2rust_unnamed_0.inter_mode as u32)
                        .wrapping_mul(0x1010101 as u32) as u32;
                    (*(&raw mut *(*((*edge_3).ref_0).as_mut_ptr().offset(0))
                        .as_mut_ptr()
                        .offset(off_3 as isize) as *mut i8
                        as *mut alias32))
                        .u32_0 = ((*b).c2rust_unnamed.c2rust_unnamed_0.ref_0[0] as u32)
                        .wrapping_mul(0x1010101 as u32) as u32;
                    (*(&raw mut *(*((*edge_3).ref_0).as_mut_ptr().offset(1))
                        .as_mut_ptr()
                        .offset(off_3 as isize) as *mut i8
                        as *mut alias32))
                        .u32_0 = ((*b).c2rust_unnamed.c2rust_unnamed_0.ref_0[1] as u8 as u32)
                        .wrapping_mul(0x1010101 as u32) as u32;
                }
                3 => {
                    (*(&raw mut *((*edge_3).seg_pred).as_mut_ptr().offset(off_3 as isize)
                        as *mut u8 as *mut alias64))
                        .u64_0 = (seg_pred as u64)
                        .wrapping_mul(0x101010101010101 as u64)
                        as u64;
                    (*(&raw mut *((*edge_3).skip_mode).as_mut_ptr().offset(off_3 as isize)
                        as *mut u8 as *mut alias64))
                        .u64_0 =
                        ((*b).skip_mode as u64).wrapping_mul(0x101010101010101 as u64) as u64;
                    (*(&raw mut *((*edge_3).intra).as_mut_ptr().offset(off_3 as isize) as *mut u8
                        as *mut alias64))
                        .u64_0 = (0 as u64).wrapping_mul(0x101010101010101 as u64) as u64;
                    (*(&raw mut *((*edge_3).skip).as_mut_ptr().offset(off_3 as isize) as *mut u8
                        as *mut alias64))
                        .u64_0 = ((*b).skip as u64).wrapping_mul(0x101010101010101 as u64) as u64;
                    (*(&raw mut *((*edge_3).pal_sz).as_mut_ptr().offset(off_3 as isize)
                        as *mut u8 as *mut alias64))
                        .u64_0 = (0 as u64)
                        .wrapping_mul(0x101010101010101 as u64)
                        as u64;
                    (*(&raw mut *(*((*t).pal_sz_uv).as_mut_ptr().offset(i_4 as isize))
                        .as_mut_ptr()
                        .offset(off_3 as isize) as *mut u8
                        as *mut alias64))
                        .u64_0 = (0 as u64).wrapping_mul(0x101010101010101 as u64) as u64;
                    (*(&raw mut *((*edge_3).tx_intra).as_mut_ptr().offset(off_3 as isize)
                        as *mut i8 as *mut alias64))
                        .u64_0 = (*b_dim.offset((2 + i_4) as isize)
                        as u64)
                        .wrapping_mul(0x101010101010101 as u64)
                        as u64;
                    (*(&raw mut *((*edge_3).comp_type).as_mut_ptr().offset(off_3 as isize)
                        as *mut u8 as *mut alias64))
                        .u64_0 = ((*b).c2rust_unnamed.c2rust_unnamed_0.comp_type as u64)
                        .wrapping_mul(0x101010101010101 as u64)
                        as u64;
                    (*(&raw mut *(*((*edge_3).filter).as_mut_ptr().offset(0))
                        .as_mut_ptr()
                        .offset(off_3 as isize) as *mut u8
                        as *mut alias64))
                        .u64_0 = (filter_0[0] as u64).wrapping_mul(0x101010101010101 as u64) as u64;
                    (*(&raw mut *(*((*edge_3).filter).as_mut_ptr().offset(1))
                        .as_mut_ptr()
                        .offset(off_3 as isize) as *mut u8
                        as *mut alias64))
                        .u64_0 = (filter_0[1] as u64).wrapping_mul(0x101010101010101 as u64) as u64;
                    (*(&raw mut *((*edge_3).mode).as_mut_ptr().offset(off_3 as isize) as *mut u8
                        as *mut alias64))
                        .u64_0 = ((*b).c2rust_unnamed.c2rust_unnamed_0.inter_mode as u64)
                        .wrapping_mul(0x101010101010101 as u64)
                        as u64;
                    (*(&raw mut *(*((*edge_3).ref_0).as_mut_ptr().offset(0))
                        .as_mut_ptr()
                        .offset(off_3 as isize) as *mut i8
                        as *mut alias64))
                        .u64_0 = ((*b).c2rust_unnamed.c2rust_unnamed_0.ref_0[0] as u64)
                        .wrapping_mul(0x101010101010101 as u64)
                        as u64;
                    (*(&raw mut *(*((*edge_3).ref_0).as_mut_ptr().offset(1))
                        .as_mut_ptr()
                        .offset(off_3 as isize) as *mut i8
                        as *mut alias64))
                        .u64_0 = ((*b).c2rust_unnamed.c2rust_unnamed_0.ref_0[1] as u8 as u64)
                        .wrapping_mul(0x101010101010101 as u64)
                        as u64;
                }
                4 => {
                    memset(
                        &raw mut *((*edge_3).seg_pred).as_mut_ptr().offset(off_3 as isize)
                            as *mut u8 as *mut core::ffi::c_void,
                        seg_pred,
                        16 as usize,
                    );
                    memset(
                        &raw mut *((*edge_3).skip_mode).as_mut_ptr().offset(off_3 as isize)
                            as *mut u8 as *mut core::ffi::c_void,
                        (*b).skip_mode as i32,
                        16 as usize,
                    );
                    memset(
                        &raw mut *((*edge_3).intra).as_mut_ptr().offset(off_3 as isize) as *mut u8
                            as *mut core::ffi::c_void,
                        0,
                        16 as usize,
                    );
                    memset(
                        &raw mut *((*edge_3).skip).as_mut_ptr().offset(off_3 as isize) as *mut u8
                            as *mut core::ffi::c_void,
                        (*b).skip as i32,
                        16 as usize,
                    );
                    memset(
                        &raw mut *((*edge_3).pal_sz).as_mut_ptr().offset(off_3 as isize) as *mut u8
                            as *mut core::ffi::c_void,
                        0,
                        16 as usize,
                    );
                    memset(
                        &raw mut *(*((*t).pal_sz_uv).as_mut_ptr().offset(i_4 as isize))
                            .as_mut_ptr()
                            .offset(off_3 as isize) as *mut u8
                            as *mut core::ffi::c_void,
                        0,
                        16 as usize,
                    );
                    memset(
                        &raw mut *((*edge_3).tx_intra).as_mut_ptr().offset(off_3 as isize)
                            as *mut i8 as *mut core::ffi::c_void,
                        *b_dim.offset((2 + i_4) as isize) as i32,
                        16 as usize,
                    );
                    memset(
                        &raw mut *((*edge_3).comp_type).as_mut_ptr().offset(off_3 as isize)
                            as *mut u8 as *mut core::ffi::c_void,
                        (*b).c2rust_unnamed.c2rust_unnamed_0.comp_type as i32,
                        16 as usize,
                    );
                    memset(
                        &raw mut *(*((*edge_3).filter).as_mut_ptr().offset(0))
                            .as_mut_ptr()
                            .offset(off_3 as isize) as *mut u8
                            as *mut core::ffi::c_void,
                        filter_0[0] as i32,
                        16 as usize,
                    );
                    memset(
                        &raw mut *(*((*edge_3).filter).as_mut_ptr().offset(1))
                            .as_mut_ptr()
                            .offset(off_3 as isize) as *mut u8
                            as *mut core::ffi::c_void,
                        filter_0[1] as i32,
                        16 as usize,
                    );
                    memset(
                        &raw mut *((*edge_3).mode).as_mut_ptr().offset(off_3 as isize) as *mut u8
                            as *mut core::ffi::c_void,
                        (*b).c2rust_unnamed.c2rust_unnamed_0.inter_mode as i32,
                        16 as usize,
                    );
                    memset(
                        &raw mut *(*((*edge_3).ref_0).as_mut_ptr().offset(0))
                            .as_mut_ptr()
                            .offset(off_3 as isize) as *mut i8
                            as *mut core::ffi::c_void,
                        (*b).c2rust_unnamed.c2rust_unnamed_0.ref_0[0] as i32,
                        16 as usize,
                    );
                    memset(
                        &raw mut *(*((*edge_3).ref_0).as_mut_ptr().offset(1))
                            .as_mut_ptr()
                            .offset(off_3 as isize) as *mut i8
                            as *mut core::ffi::c_void,
                        (*b).c2rust_unnamed.c2rust_unnamed_0.ref_0[1] as u8 as i32,
                        16 as usize,
                    );
                }
                5 => {
                    memset(
                        &raw mut *((*edge_3).seg_pred).as_mut_ptr().offset(off_3 as isize)
                            as *mut u8 as *mut core::ffi::c_void,
                        seg_pred,
                        32 as usize,
                    );
                    memset(
                        &raw mut *((*edge_3).skip_mode).as_mut_ptr().offset(off_3 as isize)
                            as *mut u8 as *mut core::ffi::c_void,
                        (*b).skip_mode as i32,
                        32 as usize,
                    );
                    memset(
                        &raw mut *((*edge_3).intra).as_mut_ptr().offset(off_3 as isize) as *mut u8
                            as *mut core::ffi::c_void,
                        0,
                        32 as usize,
                    );
                    memset(
                        &raw mut *((*edge_3).skip).as_mut_ptr().offset(off_3 as isize) as *mut u8
                            as *mut core::ffi::c_void,
                        (*b).skip as i32,
                        32 as usize,
                    );
                    memset(
                        &raw mut *((*edge_3).pal_sz).as_mut_ptr().offset(off_3 as isize) as *mut u8
                            as *mut core::ffi::c_void,
                        0,
                        32 as usize,
                    );
                    memset(
                        &raw mut *(*((*t).pal_sz_uv).as_mut_ptr().offset(i_4 as isize))
                            .as_mut_ptr()
                            .offset(off_3 as isize) as *mut u8
                            as *mut core::ffi::c_void,
                        0,
                        32 as usize,
                    );
                    memset(
                        &raw mut *((*edge_3).tx_intra).as_mut_ptr().offset(off_3 as isize)
                            as *mut i8 as *mut core::ffi::c_void,
                        *b_dim.offset((2 + i_4) as isize) as i32,
                        32 as usize,
                    );
                    memset(
                        &raw mut *((*edge_3).comp_type).as_mut_ptr().offset(off_3 as isize)
                            as *mut u8 as *mut core::ffi::c_void,
                        (*b).c2rust_unnamed.c2rust_unnamed_0.comp_type as i32,
                        32 as usize,
                    );
                    memset(
                        &raw mut *(*((*edge_3).filter).as_mut_ptr().offset(0))
                            .as_mut_ptr()
                            .offset(off_3 as isize) as *mut u8
                            as *mut core::ffi::c_void,
                        filter_0[0] as i32,
                        32 as usize,
                    );
                    memset(
                        &raw mut *(*((*edge_3).filter).as_mut_ptr().offset(1))
                            .as_mut_ptr()
                            .offset(off_3 as isize) as *mut u8
                            as *mut core::ffi::c_void,
                        filter_0[1] as i32,
                        32 as usize,
                    );
                    memset(
                        &raw mut *((*edge_3).mode).as_mut_ptr().offset(off_3 as isize) as *mut u8
                            as *mut core::ffi::c_void,
                        (*b).c2rust_unnamed.c2rust_unnamed_0.inter_mode as i32,
                        32 as usize,
                    );
                    memset(
                        &raw mut *(*((*edge_3).ref_0).as_mut_ptr().offset(0))
                            .as_mut_ptr()
                            .offset(off_3 as isize) as *mut i8
                            as *mut core::ffi::c_void,
                        (*b).c2rust_unnamed.c2rust_unnamed_0.ref_0[0] as i32,
                        32 as usize,
                    );
                    memset(
                        &raw mut *(*((*edge_3).ref_0).as_mut_ptr().offset(1))
                            .as_mut_ptr()
                            .offset(off_3 as isize) as *mut i8
                            as *mut core::ffi::c_void,
                        (*b).c2rust_unnamed.c2rust_unnamed_0.ref_0[1] as u8 as i32,
                        32 as usize,
                    );
                }
                _ => {
                    if (0 == 0) as i32 as core::ffi::c_long != 0 {
                        crate::platform::assertion(
                            (::core::mem::transmute::<[u8; 9], [core::ffi::c_char; 9]>(
                                *b"decode_b\0",
                            ))
                            .as_ptr(),
                            b"decode.c\0" as *const u8 as *const core::ffi::c_char,
                            1926,
                            b"0\0" as *const u8 as *const core::ffi::c_char,
                        );
                    } else {
                    };
                }
            }
            i_4 += 1;
            off_3 = by4;
            edge_3 = &raw mut (*t).l;
        }
        if has_chroma != 0 {
            (dav1d_memset_pow2[ulog2(cbw4 as u32) as usize]).expect("non-null function pointer")(
                &raw mut *((*(*t).a).uvmode).as_mut_ptr().offset(cbx4 as isize) as *mut u8
                    as *mut core::ffi::c_void,
                DC_PRED as i32,
            );
            (dav1d_memset_pow2[ulog2(cbh4 as u32) as usize]).expect("non-null function pointer")(
                &raw mut *((*t).l.uvmode).as_mut_ptr().offset(cby4 as isize) as *mut u8
                    as *mut core::ffi::c_void,
                DC_PRED as i32,
            );
        }
    }
    if (*(*f).frame_hdr).segmentation.enabled as i32 != 0
        && (*(*f).frame_hdr).segmentation.update_map as i32 != 0
    {
        let mut seg_ptr: *mut u8 = &raw mut *((*f).cur_segmap)
            .offset(((*t).by as isize * (*f).b4_stride + (*t).bx as isize) as isize)
            as *mut u8;
        match *b_dim.offset(2) as i32 {
            0 => {
                let mut y_1: i32 = 0;
                while y_1 < bh4 {
                    (*(&raw mut *seg_ptr.offset(0) as *mut u8 as *mut alias8)).u8_0 =
                        ((*b).seg_id as i32 * 0x1) as u8;
                    seg_ptr = seg_ptr.offset((*f).b4_stride as isize);
                    y_1 += 1;
                }
            }
            1 => {
                let mut y_2: i32 = 0;
                while y_2 < bh4 {
                    (*(&raw mut *seg_ptr.offset(0) as *mut u8 as *mut alias16)).u16_0 =
                        ((*b).seg_id as i32 * 0x101) as u16;
                    seg_ptr = seg_ptr.offset((*f).b4_stride as isize);
                    y_2 += 1;
                }
            }
            2 => {
                let mut y_3: i32 = 0;
                while y_3 < bh4 {
                    (*(&raw mut *seg_ptr.offset(0) as *mut u8 as *mut alias32)).u32_0 =
                        ((*b).seg_id as u32).wrapping_mul(0x1010101 as u32) as u32;
                    seg_ptr = seg_ptr.offset((*f).b4_stride as isize);
                    y_3 += 1;
                }
            }
            3 => {
                let mut y_4: i32 = 0;
                while y_4 < bh4 {
                    (*(&raw mut *seg_ptr.offset(0) as *mut u8 as *mut alias64)).u64_0 =
                        ((*b).seg_id as u64).wrapping_mul(0x101010101010101 as u64) as u64;
                    seg_ptr = seg_ptr.offset((*f).b4_stride as isize);
                    y_4 += 1;
                }
            }
            4 => {
                let mut y_5: i32 = 0;
                while y_5 < bh4 {
                    memset(
                        &raw mut *seg_ptr.offset(0) as *mut u8 as *mut core::ffi::c_void,
                        (*b).seg_id as i32,
                        16 as usize,
                    );
                    seg_ptr = seg_ptr.offset((*f).b4_stride as isize);
                    y_5 += 1;
                }
            }
            5 => {
                let mut y_6: i32 = 0;
                while y_6 < bh4 {
                    memset(
                        &raw mut *seg_ptr.offset(0) as *mut u8 as *mut core::ffi::c_void,
                        (*b).seg_id as i32,
                        32 as usize,
                    );
                    seg_ptr = seg_ptr.offset((*f).b4_stride as isize);
                    y_6 += 1;
                }
            }
            _ => {
                if (0 == 0) as i32 as core::ffi::c_long != 0 {
                    crate::platform::assertion(
                        (::core::mem::transmute::<[u8; 9], [core::ffi::c_char; 9]>(*b"decode_b\0"))
                            .as_ptr(),
                        b"decode.c\0" as *const u8 as *const core::ffi::c_char,
                        1945,
                        b"0\0" as *const u8 as *const core::ffi::c_char,
                    );
                } else {
                };
            }
        }
    }
    if (*b).skip == 0 {
        let mut noskip_mask: *mut [u16; 2] = &raw mut *((*(*t).lf_mask).noskip_mask)
            .as_mut_ptr()
            .offset((by4 >> 1) as isize)
            as *mut [u16; 2];
        let mask_0: u32 = !(0 as u32) >> 32 - bw4 << (bx4 & 15);
        let bx_idx: i32 = (bx4 & 16) >> 4;
        let mut y_7: i32 = 0;
        while y_7 < bh4 {
            (*noskip_mask)[bx_idx as usize] =
                ((*noskip_mask)[bx_idx as usize] as u32 | mask_0) as u16;
            if bw4 == 32 {
                (*noskip_mask)[1] = ((*noskip_mask)[1] as u32 | mask_0) as u16;
            }
            y_7 += 2;
            noskip_mask = noskip_mask.offset(1);
        }
    }
    if (*t).frame_thread.pass == 1
        && (*b).intra == 0
        && (*(*f).frame_hdr).frame_type as u32 & 1 as u32 != 0
    {
        let sby_0: i32 = (*t).by - (*ts).tiling.row_start >> (*f).sb_shift;
        let lowest_px: *mut [i32; 2] =
            (*((*ts).lowest_pixel).offset(sby_0 as isize)).as_mut_ptr() as *mut [i32; 2];
        if (*b).c2rust_unnamed.c2rust_unnamed_0.comp_type as i32 == COMP_INTER_NONE as i32 {
            if imin(bw4, bh4) > 1
                && ((*b).c2rust_unnamed.c2rust_unnamed_0.inter_mode as i32 == GLOBALMV as i32
                    && (*f).gmv_warp_allowed[(*b).c2rust_unnamed.c2rust_unnamed_0.ref_0[0] as usize]
                        as i32
                        != 0
                    || (*b).c2rust_unnamed.c2rust_unnamed_0.motion_mode as i32 == MM_WARP as i32
                        && (*t).warpmv.type_0 as u32 > DAV1D_WM_TYPE_TRANSLATION as i32 as u32)
            {
                affine_lowest_px_luma(
                    t,
                    &raw mut *(*lowest_px.offset(
                        *((*b).c2rust_unnamed.c2rust_unnamed_0.ref_0)
                            .as_mut_ptr()
                            .offset(0) as isize,
                    ))
                    .as_mut_ptr()
                    .offset(0),
                    b_dim,
                    if (*b).c2rust_unnamed.c2rust_unnamed_0.motion_mode as i32 == MM_WARP as i32 {
                        &raw mut (*t).warpmv
                    } else {
                        &raw mut *((*(*f).frame_hdr).gmv).as_mut_ptr().offset(
                            *((*b).c2rust_unnamed.c2rust_unnamed_0.ref_0)
                                .as_mut_ptr()
                                .offset(0) as isize,
                        )
                    },
                );
            } else {
                mc_lowest_px(
                    &raw mut *(*lowest_px.offset(
                        *((*b).c2rust_unnamed.c2rust_unnamed_0.ref_0)
                            .as_mut_ptr()
                            .offset(0) as isize,
                    ))
                    .as_mut_ptr()
                    .offset(0),
                    (*t).by,
                    bh4,
                    (*b).c2rust_unnamed
                        .c2rust_unnamed_0
                        .c2rust_unnamed
                        .c2rust_unnamed
                        .mv[0]
                        .c2rust_unnamed
                        .y as i32,
                    0,
                    &*(*((*f).svc).as_ptr().offset(
                        *((*b).c2rust_unnamed.c2rust_unnamed_0.ref_0)
                            .as_mut_ptr()
                            .offset(0) as isize,
                    ))
                    .as_ptr()
                    .offset(1),
                );
                if (*b).c2rust_unnamed.c2rust_unnamed_0.motion_mode as i32 == MM_OBMC as i32 {
                    obmc_lowest_px(t, lowest_px, 0, b_dim, bx4, by4, w4, h4);
                }
            }
            if has_chroma != 0 {
                let mut is_sub8x8: i32 = (bw4 == ss_hor || bh4 == ss_ver) as i32;
                let mut r_1: *const *mut refmvs_block = 0 as *const *mut refmvs_block;
                if is_sub8x8 != 0 {
                    if !(ss_hor == 1) as i32 as core::ffi::c_long != 0 {
                        crate::platform::assertion(
                            (::core::mem::transmute::<[u8; 9], [core::ffi::c_char; 9]>(
                                *b"decode_b\0",
                            ))
                            .as_ptr(),
                            b"decode.c\0" as *const u8 as *const core::ffi::c_char,
                            1987,
                            b"ss_hor == 1\0" as *const u8 as *const core::ffi::c_char,
                        );
                    } else {
                    };
                    r_1 = &raw mut *((*t).rt.r)
                        .as_mut_ptr()
                        .offset((((*t).by & 31) + 5) as isize)
                        as *mut *mut refmvs_block;
                    if bw4 == 1 {
                        is_sub8x8 &= ((*(*r_1.offset(0)).offset(((*t).bx - 1) as isize))
                            .ref_0
                            .ref_0[0] as i32
                            > 0) as i32;
                    }
                    if bh4 == ss_ver {
                        is_sub8x8 &= ((*(*r_1.offset(-1 as isize)).offset((*t).bx as isize))
                            .ref_0
                            .ref_0[0] as i32
                            > 0) as i32;
                    }
                    if bw4 == 1 && bh4 == ss_ver {
                        is_sub8x8 &= ((*(*r_1.offset(-1 as isize)).offset(((*t).bx - 1) as isize))
                            .ref_0
                            .ref_0[0] as i32
                            > 0) as i32;
                    }
                }
                if is_sub8x8 != 0 {
                    if !(ss_hor == 1) as i32 as core::ffi::c_long != 0 {
                        crate::platform::assertion(
                            (::core::mem::transmute::<[u8; 9], [core::ffi::c_char; 9]>(
                                *b"decode_b\0",
                            ))
                            .as_ptr(),
                            b"decode.c\0" as *const u8 as *const core::ffi::c_char,
                            1997,
                            b"ss_hor == 1\0" as *const u8 as *const core::ffi::c_char,
                        );
                    } else {
                    };
                    if bw4 == 1 && bh4 == ss_ver {
                        let rr_1: *const refmvs_block = &raw mut *(*r_1.offset(-1 as isize))
                            .offset(((*t).bx - 1) as isize)
                            as *mut refmvs_block;
                        mc_lowest_px(
                            &raw mut *(*lowest_px.offset(
                                (*((*rr_1).ref_0.ref_0).as_ptr().offset(0) as i32 - 1) as isize,
                            ))
                            .as_mut_ptr()
                            .offset(1),
                            (*t).by - 1,
                            bh4,
                            (*rr_1).mv.mv[0].c2rust_unnamed.y as i32,
                            ss_ver,
                            &*(*((*f).svc).as_ptr().offset(
                                (*((*rr_1).ref_0.ref_0).as_ptr().offset(0) as i32 - 1) as isize,
                            ))
                            .as_ptr()
                            .offset(1),
                        );
                    }
                    if bw4 == 1 {
                        let rr_2: *const refmvs_block = &raw mut *(*r_1.offset(0))
                            .offset(((*t).bx - 1) as isize)
                            as *mut refmvs_block;
                        mc_lowest_px(
                            &raw mut *(*lowest_px.offset(
                                (*((*rr_2).ref_0.ref_0).as_ptr().offset(0) as i32 - 1) as isize,
                            ))
                            .as_mut_ptr()
                            .offset(1),
                            (*t).by,
                            bh4,
                            (*rr_2).mv.mv[0].c2rust_unnamed.y as i32,
                            ss_ver,
                            &*(*((*f).svc).as_ptr().offset(
                                (*((*rr_2).ref_0.ref_0).as_ptr().offset(0) as i32 - 1) as isize,
                            ))
                            .as_ptr()
                            .offset(1),
                        );
                    }
                    if bh4 == ss_ver {
                        let rr_3: *const refmvs_block = &raw mut *(*r_1.offset(-1 as isize))
                            .offset((*t).bx as isize)
                            as *mut refmvs_block;
                        mc_lowest_px(
                            &raw mut *(*lowest_px.offset(
                                (*((*rr_3).ref_0.ref_0).as_ptr().offset(0) as i32 - 1) as isize,
                            ))
                            .as_mut_ptr()
                            .offset(1),
                            (*t).by - 1,
                            bh4,
                            (*rr_3).mv.mv[0].c2rust_unnamed.y as i32,
                            ss_ver,
                            &*(*((*f).svc).as_ptr().offset(
                                (*((*rr_3).ref_0.ref_0).as_ptr().offset(0) as i32 - 1) as isize,
                            ))
                            .as_ptr()
                            .offset(1),
                        );
                    }
                    mc_lowest_px(
                        &raw mut *(*lowest_px.offset(
                            *((*b).c2rust_unnamed.c2rust_unnamed_0.ref_0)
                                .as_mut_ptr()
                                .offset(0) as isize,
                        ))
                        .as_mut_ptr()
                        .offset(1),
                        (*t).by,
                        bh4,
                        (*b).c2rust_unnamed
                            .c2rust_unnamed_0
                            .c2rust_unnamed
                            .c2rust_unnamed
                            .mv[0]
                            .c2rust_unnamed
                            .y as i32,
                        ss_ver,
                        &*(*((*f).svc).as_ptr().offset(
                            *((*b).c2rust_unnamed.c2rust_unnamed_0.ref_0)
                                .as_mut_ptr()
                                .offset(0) as isize,
                        ))
                        .as_ptr()
                        .offset(1),
                    );
                } else if imin(cbw4, cbh4) > 1
                    && ((*b).c2rust_unnamed.c2rust_unnamed_0.inter_mode as i32 == GLOBALMV as i32
                        && (*f).gmv_warp_allowed
                            [(*b).c2rust_unnamed.c2rust_unnamed_0.ref_0[0] as usize]
                            as i32
                            != 0
                        || (*b).c2rust_unnamed.c2rust_unnamed_0.motion_mode as i32
                            == MM_WARP as i32
                            && (*t).warpmv.type_0 as u32 > DAV1D_WM_TYPE_TRANSLATION as i32 as u32)
                {
                    affine_lowest_px_chroma(
                        t,
                        &raw mut *(*lowest_px.offset(
                            *((*b).c2rust_unnamed.c2rust_unnamed_0.ref_0)
                                .as_mut_ptr()
                                .offset(0) as isize,
                        ))
                        .as_mut_ptr()
                        .offset(1),
                        b_dim,
                        if (*b).c2rust_unnamed.c2rust_unnamed_0.motion_mode as i32 == MM_WARP as i32
                        {
                            &raw mut (*t).warpmv
                        } else {
                            &raw mut *((*(*f).frame_hdr).gmv).as_mut_ptr().offset(
                                *((*b).c2rust_unnamed.c2rust_unnamed_0.ref_0)
                                    .as_mut_ptr()
                                    .offset(0) as isize,
                            )
                        },
                    );
                } else {
                    mc_lowest_px(
                        &raw mut *(*lowest_px.offset(
                            *((*b).c2rust_unnamed.c2rust_unnamed_0.ref_0)
                                .as_mut_ptr()
                                .offset(0) as isize,
                        ))
                        .as_mut_ptr()
                        .offset(1),
                        (*t).by & !ss_ver,
                        bh4 << (bh4 == ss_ver) as i32,
                        (*b).c2rust_unnamed
                            .c2rust_unnamed_0
                            .c2rust_unnamed
                            .c2rust_unnamed
                            .mv[0]
                            .c2rust_unnamed
                            .y as i32,
                        ss_ver,
                        &*(*((*f).svc).as_ptr().offset(
                            *((*b).c2rust_unnamed.c2rust_unnamed_0.ref_0)
                                .as_mut_ptr()
                                .offset(0) as isize,
                        ))
                        .as_ptr()
                        .offset(1),
                    );
                    if (*b).c2rust_unnamed.c2rust_unnamed_0.motion_mode as i32 == MM_OBMC as i32 {
                        obmc_lowest_px(t, lowest_px, 1, b_dim, bx4, by4, w4, h4);
                    }
                }
            }
        } else {
            let mut i_5: i32 = 0;
            while i_5 < 2 {
                if (*b).c2rust_unnamed.c2rust_unnamed_0.inter_mode as i32
                    == GLOBALMV_GLOBALMV as i32
                    && (*f).gmv_warp_allowed
                        [(*b).c2rust_unnamed.c2rust_unnamed_0.ref_0[i_5 as usize] as usize]
                        as i32
                        != 0
                {
                    affine_lowest_px_luma(
                        t,
                        &raw mut *(*lowest_px.offset(
                            *((*b).c2rust_unnamed.c2rust_unnamed_0.ref_0)
                                .as_mut_ptr()
                                .offset(i_5 as isize) as isize,
                        ))
                        .as_mut_ptr()
                        .offset(0),
                        b_dim,
                        &raw mut *((*(*f).frame_hdr).gmv).as_mut_ptr().offset(
                            *((*b).c2rust_unnamed.c2rust_unnamed_0.ref_0)
                                .as_mut_ptr()
                                .offset(i_5 as isize) as isize,
                        ),
                    );
                } else {
                    mc_lowest_px(
                        &raw mut *(*lowest_px.offset(
                            *((*b).c2rust_unnamed.c2rust_unnamed_0.ref_0)
                                .as_mut_ptr()
                                .offset(i_5 as isize) as isize,
                        ))
                        .as_mut_ptr()
                        .offset(0),
                        (*t).by,
                        bh4,
                        (*b).c2rust_unnamed
                            .c2rust_unnamed_0
                            .c2rust_unnamed
                            .c2rust_unnamed
                            .mv[i_5 as usize]
                            .c2rust_unnamed
                            .y as i32,
                        0,
                        &*(*((*f).svc).as_ptr().offset(
                            *((*b).c2rust_unnamed.c2rust_unnamed_0.ref_0)
                                .as_mut_ptr()
                                .offset(i_5 as isize) as isize,
                        ))
                        .as_ptr()
                        .offset(1),
                    );
                }
                i_5 += 1;
            }
            if has_chroma != 0 {
                let mut i_6: i32 = 0;
                while i_6 < 2 {
                    if (*b).c2rust_unnamed.c2rust_unnamed_0.inter_mode as i32
                        == GLOBALMV_GLOBALMV as i32
                        && imin(cbw4, cbh4) > 1
                        && (*f).gmv_warp_allowed
                            [(*b).c2rust_unnamed.c2rust_unnamed_0.ref_0[i_6 as usize] as usize]
                            as i32
                            != 0
                    {
                        affine_lowest_px_chroma(
                            t,
                            &raw mut *(*lowest_px.offset(
                                *((*b).c2rust_unnamed.c2rust_unnamed_0.ref_0)
                                    .as_mut_ptr()
                                    .offset(i_6 as isize) as isize,
                            ))
                            .as_mut_ptr()
                            .offset(1),
                            b_dim,
                            &raw mut *((*(*f).frame_hdr).gmv).as_mut_ptr().offset(
                                *((*b).c2rust_unnamed.c2rust_unnamed_0.ref_0)
                                    .as_mut_ptr()
                                    .offset(i_6 as isize) as isize,
                            ),
                        );
                    } else {
                        mc_lowest_px(
                            &raw mut *(*lowest_px.offset(
                                *((*b).c2rust_unnamed.c2rust_unnamed_0.ref_0)
                                    .as_mut_ptr()
                                    .offset(i_6 as isize) as isize,
                            ))
                            .as_mut_ptr()
                            .offset(1),
                            (*t).by,
                            bh4,
                            (*b).c2rust_unnamed
                                .c2rust_unnamed_0
                                .c2rust_unnamed
                                .c2rust_unnamed
                                .mv[i_6 as usize]
                                .c2rust_unnamed
                                .y as i32,
                            ss_ver,
                            &*(*((*f).svc).as_ptr().offset(
                                *((*b).c2rust_unnamed.c2rust_unnamed_0.ref_0)
                                    .as_mut_ptr()
                                    .offset(i_6 as isize) as isize,
                            ))
                            .as_ptr()
                            .offset(1),
                        );
                    }
                    i_6 += 1;
                }
            }
        }
    }
    return 0;
}
unsafe extern "C" fn decode_sb(
    t: *mut Dav1dTaskContext,
    bl: BlockLevel,
    node: *const EdgeNode,
) -> i32 {
    let f: *const Dav1dFrameContext = (*t).f;
    let ts: *mut Dav1dTileState = (*t).ts;
    let hsz: i32 = 16 >> bl as u32;
    let have_h_split: i32 = ((*f).bw > (*t).bx + hsz) as i32;
    let have_v_split: i32 = ((*f).bh > (*t).by + hsz) as i32;
    if have_h_split == 0 && have_v_split == 0 {
        if !((bl as u32) < BL_8X8 as i32 as u32) as i32 as core::ffi::c_long != 0 {
            crate::platform::assertion(
                (::core::mem::transmute::<[u8; 10], [core::ffi::c_char; 10]>(*b"decode_sb\0"))
                    .as_ptr(),
                b"decode.c\0" as *const u8 as *const core::ffi::c_char,
                2129,
                b"bl < BL_8X8\0" as *const u8 as *const core::ffi::c_char,
            );
        } else {
        };
        return decode_sb(
            t,
            (bl as u32).wrapping_add(1 as u32) as BlockLevel,
            (node as usize).wrapping_add((*(node as *const EdgeBranch)).split_offset[0] as usize)
                as *const EdgeNode,
        );
    }
    let mut pc: *mut u16 = 0 as *mut u16;
    let mut bp: BlockPartition = PARTITION_NONE;
    let mut ctx: i32 = 0;
    let mut bx8: i32 = 0;
    let mut by8: i32 = 0;
    if (*t).frame_thread.pass != 2 {
        if 0 != 0 && bl as u32 == BL_64X64 as i32 as u32 {
            printf(
                b"poc=%d,y=%d,x=%d,bl=%d,r=%d\n\0" as *const u8 as *const core::ffi::c_char,
                (*(*f).frame_hdr).frame_offset as i32,
                (*t).by,
                (*t).bx,
                bl as u32,
                (*ts).msac.rng,
            );
        }
        bx8 = ((*t).bx & 31) >> 1;
        by8 = ((*t).by & 31) >> 1;
        ctx = get_partition_ctx((*t).a, &raw mut (*t).l, bl, by8, bx8);
        pc = ((*ts).cdf.m.partition[bl as usize][ctx as usize]).as_mut_ptr();
    }
    if have_h_split != 0 && have_v_split != 0 {
        if (*t).frame_thread.pass == 2 {
            let b: *const Av1Block = &raw mut *((*f).frame_thread.b)
                .offset(((*t).by as isize * (*f).b4_stride + (*t).bx as isize) as isize)
                as *mut Av1Block;
            bp = (if (*b).bl as u32 == bl as u32 {
                (*b).bp as i32
            } else {
                PARTITION_SPLIT as i32
            }) as BlockPartition;
        } else {
            bp = crate::simd::msac::dav1d_msac_decode_symbol_adapt16(
                &raw mut (*ts).msac,
                pc,
                dav1d_partition_type_count[bl as usize] as usize,
            ) as BlockPartition;
            if (*f).cur.p.layout as u32 == DAV1D_PIXEL_LAYOUT_I422 as i32 as u32
                && (bp as u32 == PARTITION_V as i32 as u32
                    || bp as u32 == PARTITION_V4 as i32 as u32
                    || bp as u32 == PARTITION_T_LEFT_SPLIT as i32 as u32
                    || bp as u32 == PARTITION_T_RIGHT_SPLIT as i32 as u32)
            {
                return 1;
            }
            if 0 != 0
                && (*(*f).frame_hdr).frame_offset as i32 == 2
                && (*t).by >= 0
                && (*t).by < 4
                && (*t).bx >= 8
                && (*t).bx < 12
            {
                printf(
                    b"poc=%d,y=%d,x=%d,bl=%d,ctx=%d,bp=%d: r=%d\n\0" as *const u8
                        as *const core::ffi::c_char,
                    (*(*f).frame_hdr).frame_offset as i32,
                    (*t).by,
                    (*t).bx,
                    bl as u32,
                    ctx,
                    bp as u32,
                    (*ts).msac.rng,
                );
            }
        }
        let b_0: *const u8 = (dav1d_block_sizes[bl as usize][bp as usize]).as_ptr();
        match bp as u32 {
            0 => {
                if decode_b(
                    t,
                    bl,
                    *b_0.offset(0) as BlockSize,
                    PARTITION_NONE,
                    (*node).o as EdgeFlags,
                ) != 0
                {
                    return -1;
                }
            }
            1 => {
                if decode_b(
                    t,
                    bl,
                    *b_0.offset(0) as BlockSize,
                    PARTITION_H,
                    (*node).h[0] as EdgeFlags,
                ) != 0
                {
                    return -1;
                }
                (*t).by += hsz;
                if decode_b(
                    t,
                    bl,
                    *b_0.offset(0) as BlockSize,
                    PARTITION_H,
                    (*node).h[1] as EdgeFlags,
                ) != 0
                {
                    return -1;
                }
                (*t).by -= hsz;
            }
            2 => {
                if decode_b(
                    t,
                    bl,
                    *b_0.offset(0) as BlockSize,
                    PARTITION_V,
                    (*node).v[0] as EdgeFlags,
                ) != 0
                {
                    return -1;
                }
                (*t).bx += hsz;
                if decode_b(
                    t,
                    bl,
                    *b_0.offset(0) as BlockSize,
                    PARTITION_V,
                    (*node).v[1] as EdgeFlags,
                ) != 0
                {
                    return -1;
                }
                (*t).bx -= hsz;
            }
            3 => {
                if bl as u32 == BL_8X8 as i32 as u32 {
                    let tip: *const EdgeTip = node as *const EdgeTip;
                    if !(hsz == 1) as i32 as core::ffi::c_long != 0 {
                        crate::platform::assertion(
                            (::core::mem::transmute::<[u8; 10], [core::ffi::c_char; 10]>(
                                *b"decode_sb\0",
                            ))
                            .as_ptr(),
                            b"decode.c\0" as *const u8 as *const core::ffi::c_char,
                            2190,
                            b"hsz == 1\0" as *const u8 as *const core::ffi::c_char,
                        );
                    } else {
                    };
                    if decode_b(t, bl, BS_4x4, PARTITION_SPLIT, EDGE_ALL_TR_AND_BL) != 0 {
                        return -1;
                    }
                    let tl_filter: Filter2d = (*t).tl_4x4_filter;
                    (*t).bx += 1;
                    if decode_b(t, bl, BS_4x4, PARTITION_SPLIT, (*tip).split[0] as EdgeFlags) != 0 {
                        return -1;
                    }
                    (*t).bx -= 1;
                    (*t).by += 1;
                    if decode_b(t, bl, BS_4x4, PARTITION_SPLIT, (*tip).split[1] as EdgeFlags) != 0 {
                        return -1;
                    }
                    (*t).bx += 1;
                    (*t).tl_4x4_filter = tl_filter;
                    if decode_b(t, bl, BS_4x4, PARTITION_SPLIT, (*tip).split[2] as EdgeFlags) != 0 {
                        return -1;
                    }
                    (*t).bx -= 1;
                    (*t).by -= 1;
                } else {
                    if decode_sb(
                        t,
                        (bl as u32).wrapping_add(1 as u32) as BlockLevel,
                        (node as usize)
                            .wrapping_add((*(node as *const EdgeBranch)).split_offset[0] as usize)
                            as *const EdgeNode,
                    ) != 0
                    {
                        return 1;
                    }
                    (*t).bx += hsz;
                    if decode_sb(
                        t,
                        (bl as u32).wrapping_add(1 as u32) as BlockLevel,
                        (node as usize)
                            .wrapping_add((*(node as *const EdgeBranch)).split_offset[1] as usize)
                            as *const EdgeNode,
                    ) != 0
                    {
                        return 1;
                    }
                    (*t).bx -= hsz;
                    (*t).by += hsz;
                    if decode_sb(
                        t,
                        (bl as u32).wrapping_add(1 as u32) as BlockLevel,
                        (node as usize)
                            .wrapping_add((*(node as *const EdgeBranch)).split_offset[2] as usize)
                            as *const EdgeNode,
                    ) != 0
                    {
                        return 1;
                    }
                    (*t).bx += hsz;
                    if decode_sb(
                        t,
                        (bl as u32).wrapping_add(1 as u32) as BlockLevel,
                        (node as usize)
                            .wrapping_add((*(node as *const EdgeBranch)).split_offset[3] as usize)
                            as *const EdgeNode,
                    ) != 0
                    {
                        return 1;
                    }
                    (*t).bx -= hsz;
                    (*t).by -= hsz;
                }
            }
            4 => {
                if decode_b(
                    t,
                    bl,
                    *b_0.offset(0) as BlockSize,
                    PARTITION_T_TOP_SPLIT,
                    EDGE_ALL_TR_AND_BL,
                ) != 0
                {
                    return -1;
                }
                (*t).bx += hsz;
                if decode_b(
                    t,
                    bl,
                    *b_0.offset(0) as BlockSize,
                    PARTITION_T_TOP_SPLIT,
                    (*node).v[1] as EdgeFlags,
                ) != 0
                {
                    return -1;
                }
                (*t).bx -= hsz;
                (*t).by += hsz;
                if decode_b(
                    t,
                    bl,
                    *b_0.offset(1) as BlockSize,
                    PARTITION_T_TOP_SPLIT,
                    (*node).h[1] as EdgeFlags,
                ) != 0
                {
                    return -1;
                }
                (*t).by -= hsz;
            }
            5 => {
                if decode_b(
                    t,
                    bl,
                    *b_0.offset(0) as BlockSize,
                    PARTITION_T_BOTTOM_SPLIT,
                    (*node).h[0] as EdgeFlags,
                ) != 0
                {
                    return -1;
                }
                (*t).by += hsz;
                if decode_b(
                    t,
                    bl,
                    *b_0.offset(1) as BlockSize,
                    PARTITION_T_BOTTOM_SPLIT,
                    (*node).v[0] as EdgeFlags,
                ) != 0
                {
                    return -1;
                }
                (*t).bx += hsz;
                if decode_b(
                    t,
                    bl,
                    *b_0.offset(1) as BlockSize,
                    PARTITION_T_BOTTOM_SPLIT,
                    0 as EdgeFlags,
                ) != 0
                {
                    return -1;
                }
                (*t).bx -= hsz;
                (*t).by -= hsz;
            }
            6 => {
                if decode_b(
                    t,
                    bl,
                    *b_0.offset(0) as BlockSize,
                    PARTITION_T_LEFT_SPLIT,
                    EDGE_ALL_TR_AND_BL,
                ) != 0
                {
                    return -1;
                }
                (*t).by += hsz;
                if decode_b(
                    t,
                    bl,
                    *b_0.offset(0) as BlockSize,
                    PARTITION_T_LEFT_SPLIT,
                    (*node).h[1] as EdgeFlags,
                ) != 0
                {
                    return -1;
                }
                (*t).by -= hsz;
                (*t).bx += hsz;
                if decode_b(
                    t,
                    bl,
                    *b_0.offset(1) as BlockSize,
                    PARTITION_T_LEFT_SPLIT,
                    (*node).v[1] as EdgeFlags,
                ) != 0
                {
                    return -1;
                }
                (*t).bx -= hsz;
            }
            7 => {
                if decode_b(
                    t,
                    bl,
                    *b_0.offset(0) as BlockSize,
                    PARTITION_T_RIGHT_SPLIT,
                    (*node).v[0] as EdgeFlags,
                ) != 0
                {
                    return -1;
                }
                (*t).bx += hsz;
                if decode_b(
                    t,
                    bl,
                    *b_0.offset(1) as BlockSize,
                    PARTITION_T_RIGHT_SPLIT,
                    (*node).h[0] as EdgeFlags,
                ) != 0
                {
                    return -1;
                }
                (*t).by += hsz;
                if decode_b(
                    t,
                    bl,
                    *b_0.offset(1) as BlockSize,
                    PARTITION_T_RIGHT_SPLIT,
                    0 as EdgeFlags,
                ) != 0
                {
                    return -1;
                }
                (*t).by -= hsz;
                (*t).bx -= hsz;
            }
            8 => {
                let branch: *const EdgeBranch = node as *const EdgeBranch;
                if decode_b(
                    t,
                    bl,
                    *b_0.offset(0) as BlockSize,
                    PARTITION_H4,
                    (*node).h[0] as EdgeFlags,
                ) != 0
                {
                    return -1;
                }
                (*t).by += hsz >> 1;
                if decode_b(
                    t,
                    bl,
                    *b_0.offset(0) as BlockSize,
                    PARTITION_H4,
                    (*branch).h4 as EdgeFlags,
                ) != 0
                {
                    return -1;
                }
                (*t).by += hsz >> 1;
                if decode_b(
                    t,
                    bl,
                    *b_0.offset(0) as BlockSize,
                    PARTITION_H4,
                    EDGE_ALL_LEFT_HAS_BOTTOM,
                ) != 0
                {
                    return -1;
                }
                (*t).by += hsz >> 1;
                if (*t).by < (*f).bh {
                    if decode_b(
                        t,
                        bl,
                        *b_0.offset(0) as BlockSize,
                        PARTITION_H4,
                        (*node).h[1] as EdgeFlags,
                    ) != 0
                    {
                        return -1;
                    }
                }
                (*t).by -= hsz * 3 >> 1;
            }
            9 => {
                let branch_0: *const EdgeBranch = node as *const EdgeBranch;
                if decode_b(
                    t,
                    bl,
                    *b_0.offset(0) as BlockSize,
                    PARTITION_V4,
                    (*node).v[0] as EdgeFlags,
                ) != 0
                {
                    return -1;
                }
                (*t).bx += hsz >> 1;
                if decode_b(
                    t,
                    bl,
                    *b_0.offset(0) as BlockSize,
                    PARTITION_V4,
                    (*branch_0).v4 as EdgeFlags,
                ) != 0
                {
                    return -1;
                }
                (*t).bx += hsz >> 1;
                if decode_b(
                    t,
                    bl,
                    *b_0.offset(0) as BlockSize,
                    PARTITION_V4,
                    EDGE_ALL_TOP_HAS_RIGHT,
                ) != 0
                {
                    return -1;
                }
                (*t).bx += hsz >> 1;
                if (*t).bx < (*f).bw {
                    if decode_b(
                        t,
                        bl,
                        *b_0.offset(0) as BlockSize,
                        PARTITION_V4,
                        (*node).v[1] as EdgeFlags,
                    ) != 0
                    {
                        return -1;
                    }
                }
                (*t).bx -= hsz * 3 >> 1;
            }
            _ => {
                if (0 == 0) as i32 as core::ffi::c_long != 0 {
                    crate::platform::assertion(
                        (::core::mem::transmute::<[u8; 10], [core::ffi::c_char; 10]>(
                            *b"decode_sb\0",
                        ))
                        .as_ptr(),
                        b"decode.c\0" as *const u8 as *const core::ffi::c_char,
                        2320,
                        b"0\0" as *const u8 as *const core::ffi::c_char,
                    );
                } else {
                };
            }
        }
    } else if have_h_split != 0 {
        let mut is_split: u32 = 0;
        if (*t).frame_thread.pass == 2 {
            let b_1: *const Av1Block = &raw mut *((*f).frame_thread.b)
                .offset(((*t).by as isize * (*f).b4_stride + (*t).bx as isize) as isize)
                as *mut Av1Block;
            is_split = ((*b_1).bl as u32 != bl as u32) as i32 as u32;
        } else {
            is_split = crate::simd::msac::dav1d_msac_decode_bool(
                &raw mut (*ts).msac,
                gather_top_partition_prob(pc, bl),
            );
            if 0 != 0
                && (*(*f).frame_hdr).frame_offset as i32 == 2
                && (*t).by >= 0
                && (*t).by < 4
                && (*t).bx >= 8
                && (*t).bx < 12
            {
                printf(
                    b"poc=%d,y=%d,x=%d,bl=%d,ctx=%d,bp=%d: r=%d\n\0" as *const u8
                        as *const core::ffi::c_char,
                    (*(*f).frame_hdr).frame_offset as i32,
                    (*t).by,
                    (*t).bx,
                    bl as u32,
                    ctx,
                    if is_split != 0 {
                        PARTITION_SPLIT as i32
                    } else {
                        PARTITION_H as i32
                    },
                    (*ts).msac.rng,
                );
            }
        }
        if !((bl as u32) < BL_8X8 as i32 as u32) as i32 as core::ffi::c_long != 0 {
            crate::platform::assertion(
                (::core::mem::transmute::<[u8; 10], [core::ffi::c_char; 10]>(*b"decode_sb\0"))
                    .as_ptr(),
                b"decode.c\0" as *const u8 as *const core::ffi::c_char,
                2336,
                b"bl < BL_8X8\0" as *const u8 as *const core::ffi::c_char,
            );
        } else {
        };
        if is_split != 0 {
            bp = PARTITION_SPLIT;
            if decode_sb(
                t,
                (bl as u32).wrapping_add(1 as u32) as BlockLevel,
                (node as usize)
                    .wrapping_add((*(node as *const EdgeBranch)).split_offset[0] as usize)
                    as *const EdgeNode,
            ) != 0
            {
                return 1;
            }
            (*t).bx += hsz;
            if decode_sb(
                t,
                (bl as u32).wrapping_add(1 as u32) as BlockLevel,
                (node as usize)
                    .wrapping_add((*(node as *const EdgeBranch)).split_offset[1] as usize)
                    as *const EdgeNode,
            ) != 0
            {
                return 1;
            }
            (*t).bx -= hsz;
        } else {
            bp = PARTITION_H;
            if decode_b(
                t,
                bl,
                dav1d_block_sizes[bl as usize][PARTITION_H as i32 as usize][0] as BlockSize,
                PARTITION_H,
                (*node).h[0] as EdgeFlags,
            ) != 0
            {
                return -1;
            }
        }
    } else {
        if (have_v_split == 0) as i32 as core::ffi::c_long != 0 {
            crate::platform::assertion(
                (::core::mem::transmute::<[u8; 10], [core::ffi::c_char; 10]>(*b"decode_sb\0"))
                    .as_ptr(),
                b"decode.c\0" as *const u8 as *const core::ffi::c_char,
                2350,
                b"have_v_split\0" as *const u8 as *const core::ffi::c_char,
            );
        } else {
        };
        let mut is_split_0: u32 = 0;
        if (*t).frame_thread.pass == 2 {
            let b_2: *const Av1Block = &raw mut *((*f).frame_thread.b)
                .offset(((*t).by as isize * (*f).b4_stride + (*t).bx as isize) as isize)
                as *mut Av1Block;
            is_split_0 = ((*b_2).bl as u32 != bl as u32) as i32 as u32;
        } else {
            is_split_0 = crate::simd::msac::dav1d_msac_decode_bool(
                &raw mut (*ts).msac,
                gather_left_partition_prob(pc, bl),
            );
            if (*f).cur.p.layout as u32 == DAV1D_PIXEL_LAYOUT_I422 as i32 as u32 && is_split_0 == 0
            {
                return 1;
            }
            if 0 != 0
                && (*(*f).frame_hdr).frame_offset as i32 == 2
                && (*t).by >= 0
                && (*t).by < 4
                && (*t).bx >= 8
                && (*t).bx < 12
            {
                printf(
                    b"poc=%d,y=%d,x=%d,bl=%d,ctx=%d,bp=%d: r=%d\n\0" as *const u8
                        as *const core::ffi::c_char,
                    (*(*f).frame_hdr).frame_offset as i32,
                    (*t).by,
                    (*t).bx,
                    bl as u32,
                    ctx,
                    if is_split_0 != 0 {
                        PARTITION_SPLIT as i32
                    } else {
                        PARTITION_V as i32
                    },
                    (*ts).msac.rng,
                );
            }
        }
        if !((bl as u32) < BL_8X8 as i32 as u32) as i32 as core::ffi::c_long != 0 {
            crate::platform::assertion(
                (::core::mem::transmute::<[u8; 10], [core::ffi::c_char; 10]>(*b"decode_sb\0"))
                    .as_ptr(),
                b"decode.c\0" as *const u8 as *const core::ffi::c_char,
                2366,
                b"bl < BL_8X8\0" as *const u8 as *const core::ffi::c_char,
            );
        } else {
        };
        if is_split_0 != 0 {
            bp = PARTITION_SPLIT;
            if decode_sb(
                t,
                (bl as u32).wrapping_add(1 as u32) as BlockLevel,
                (node as usize)
                    .wrapping_add((*(node as *const EdgeBranch)).split_offset[0] as usize)
                    as *const EdgeNode,
            ) != 0
            {
                return 1;
            }
            (*t).by += hsz;
            if decode_sb(
                t,
                (bl as u32).wrapping_add(1 as u32) as BlockLevel,
                (node as usize)
                    .wrapping_add((*(node as *const EdgeBranch)).split_offset[2] as usize)
                    as *const EdgeNode,
            ) != 0
            {
                return 1;
            }
            (*t).by -= hsz;
        } else {
            bp = PARTITION_V;
            if decode_b(
                t,
                bl,
                dav1d_block_sizes[bl as usize][PARTITION_V as i32 as usize][0] as BlockSize,
                PARTITION_V,
                (*node).v[0] as EdgeFlags,
            ) != 0
            {
                return -1;
            }
        }
    }
    if (*t).frame_thread.pass != 2
        && (bp as u32 != PARTITION_SPLIT as i32 as u32 || bl as u32 == BL_8X8 as i32 as u32)
    {
        match ulog2(hsz as u32) {
            0 => {
                (*(&raw mut *((*(*t).a).partition).as_mut_ptr().offset(bx8 as isize) as *mut u8
                    as *mut alias8))
                    .u8_0 = (dav1d_al_part_ctx[0][bl as usize][bp as usize] as i32 * 0x1) as u8;
                (*(&raw mut *((*t).l.partition).as_mut_ptr().offset(by8 as isize) as *mut u8
                    as *mut alias8))
                    .u8_0 = (dav1d_al_part_ctx[1][bl as usize][bp as usize] as i32 * 0x1) as u8;
            }
            1 => {
                (*(&raw mut *((*(*t).a).partition).as_mut_ptr().offset(bx8 as isize) as *mut u8
                    as *mut alias16))
                    .u16_0 = (dav1d_al_part_ctx[0][bl as usize][bp as usize] as i32 * 0x101) as u16;
                (*(&raw mut *((*t).l.partition).as_mut_ptr().offset(by8 as isize) as *mut u8
                    as *mut alias16))
                    .u16_0 = (dav1d_al_part_ctx[1][bl as usize][bp as usize] as i32 * 0x101) as u16;
            }
            2 => {
                (*(&raw mut *((*(*t).a).partition).as_mut_ptr().offset(bx8 as isize) as *mut u8
                    as *mut alias32))
                    .u32_0 = (dav1d_al_part_ctx[0][bl as usize][bp as usize] as u32)
                    .wrapping_mul(0x1010101 as u32) as u32;
                (*(&raw mut *((*t).l.partition).as_mut_ptr().offset(by8 as isize) as *mut u8
                    as *mut alias32))
                    .u32_0 = (dav1d_al_part_ctx[1][bl as usize][bp as usize] as u32)
                    .wrapping_mul(0x1010101 as u32) as u32;
            }
            3 => {
                (*(&raw mut *((*(*t).a).partition).as_mut_ptr().offset(bx8 as isize) as *mut u8
                    as *mut alias64))
                    .u64_0 = (dav1d_al_part_ctx[0][bl as usize][bp as usize] as u64)
                    .wrapping_mul(0x101010101010101 as u64) as u64;
                (*(&raw mut *((*t).l.partition).as_mut_ptr().offset(by8 as isize) as *mut u8
                    as *mut alias64))
                    .u64_0 = (dav1d_al_part_ctx[1][bl as usize][bp as usize] as u64)
                    .wrapping_mul(0x101010101010101 as u64) as u64;
            }
            4 => {
                memset(
                    &raw mut *((*(*t).a).partition).as_mut_ptr().offset(bx8 as isize) as *mut u8
                        as *mut core::ffi::c_void,
                    dav1d_al_part_ctx[0][bl as usize][bp as usize] as i32,
                    16 as usize,
                );
                memset(
                    &raw mut *((*t).l.partition).as_mut_ptr().offset(by8 as isize) as *mut u8
                        as *mut core::ffi::c_void,
                    dav1d_al_part_ctx[1][bl as usize][bp as usize] as i32,
                    16 as usize,
                );
            }
            _ => {
                if (0 == 0) as i32 as core::ffi::c_long != 0 {
                    crate::platform::assertion(
                        (::core::mem::transmute::<[u8; 10], [core::ffi::c_char; 10]>(
                            *b"decode_sb\0",
                        ))
                        .as_ptr(),
                        b"decode.c\0" as *const u8 as *const core::ffi::c_char,
                        2385,
                        b"0\0" as *const u8 as *const core::ffi::c_char,
                    );
                } else {
                };
            }
        }
    }
    return 0;
}
unsafe extern "C" fn reset_context(ctx: *mut BlockContext, keyframe: i32, pass: i32) {
    memset(
        ((*ctx).intra).as_mut_ptr() as *mut core::ffi::c_void,
        keyframe,
        ::core::mem::size_of::<[u8; 32]>() as usize,
    );
    memset(
        ((*ctx).uvmode).as_mut_ptr() as *mut core::ffi::c_void,
        DC_PRED as i32,
        ::core::mem::size_of::<[u8; 32]>() as usize,
    );
    if keyframe != 0 {
        memset(
            ((*ctx).mode).as_mut_ptr() as *mut core::ffi::c_void,
            DC_PRED as i32,
            ::core::mem::size_of::<[u8; 32]>() as usize,
        );
    }
    if pass == 2 {
        return;
    }
    memset(
        ((*ctx).partition).as_mut_ptr() as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<[u8; 16]>() as usize,
    );
    memset(
        ((*ctx).skip).as_mut_ptr() as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<[u8; 32]>() as usize,
    );
    memset(
        ((*ctx).skip_mode).as_mut_ptr() as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<[u8; 32]>() as usize,
    );
    memset(
        ((*ctx).tx_lpf_y).as_mut_ptr() as *mut core::ffi::c_void,
        2,
        ::core::mem::size_of::<[u8; 32]>() as usize,
    );
    memset(
        ((*ctx).tx_lpf_uv).as_mut_ptr() as *mut core::ffi::c_void,
        1,
        ::core::mem::size_of::<[u8; 32]>() as usize,
    );
    memset(
        ((*ctx).tx_intra).as_mut_ptr() as *mut core::ffi::c_void,
        -1,
        ::core::mem::size_of::<[i8; 32]>() as usize,
    );
    memset(
        ((*ctx).tx).as_mut_ptr() as *mut core::ffi::c_void,
        TX_64X64 as i32,
        ::core::mem::size_of::<[i8; 32]>() as usize,
    );
    if keyframe == 0 {
        memset(
            ((*ctx).ref_0).as_mut_ptr() as *mut core::ffi::c_void,
            -1,
            ::core::mem::size_of::<[[i8; 32]; 2]>() as usize,
        );
        memset(
            ((*ctx).comp_type).as_mut_ptr() as *mut core::ffi::c_void,
            0,
            ::core::mem::size_of::<[u8; 32]>() as usize,
        );
        memset(
            ((*ctx).mode).as_mut_ptr() as *mut core::ffi::c_void,
            NEARESTMV as i32,
            ::core::mem::size_of::<[u8; 32]>() as usize,
        );
    }
    memset(
        ((*ctx).lcoef).as_mut_ptr() as *mut core::ffi::c_void,
        0x40,
        ::core::mem::size_of::<[u8; 32]>() as usize,
    );
    memset(
        ((*ctx).ccoef).as_mut_ptr() as *mut core::ffi::c_void,
        0x40,
        ::core::mem::size_of::<[[u8; 32]; 2]>() as usize,
    );
    memset(
        ((*ctx).filter).as_mut_ptr() as *mut core::ffi::c_void,
        DAV1D_N_SWITCHABLE_FILTERS as i32,
        ::core::mem::size_of::<[[u8; 32]; 2]>() as usize,
    );
    memset(
        ((*ctx).seg_pred).as_mut_ptr() as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<[u8; 32]>() as usize,
    );
    memset(
        ((*ctx).pal_sz).as_mut_ptr() as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<[u8; 32]>() as usize,
    );
}
static ss_size_mul: [[u8; 2]; 4] = [[4, 4], [6, 5], [8, 6], [12, 8]];
unsafe extern "C" fn setup_tile(
    ts: *mut Dav1dTileState,
    f: *const Dav1dFrameContext,
    data: *const u8,
    sz: usize,
    tile_row: i32,
    tile_col: i32,
    tile_start_off: u32,
) {
    let col_sb_start: i32 = (*(*f).frame_hdr).tiling.col_start_sb[tile_col as usize] as i32;
    let col_sb128_start: i32 = col_sb_start >> ((*(*f).seq_hdr).sb128 == 0) as i32;
    let col_sb_end: i32 = (*(*f).frame_hdr).tiling.col_start_sb[(tile_col + 1) as usize] as i32;
    let row_sb_start: i32 = (*(*f).frame_hdr).tiling.row_start_sb[tile_row as usize] as i32;
    let row_sb_end: i32 = (*(*f).frame_hdr).tiling.row_start_sb[(tile_row + 1) as usize] as i32;
    let sb_shift: i32 = (*f).sb_shift;
    let size_mul: *const u8 = (ss_size_mul[(*f).cur.p.layout as usize]).as_ptr();
    let mut p: i32 = 0;
    while p < 2 {
        (*ts).frame_thread[p as usize].pal_idx = if !((*f).frame_thread.pal_idx).is_null() {
            &raw mut *((*f).frame_thread.pal_idx).offset(
                (tile_start_off as usize)
                    .wrapping_mul(*size_mul.offset(1) as usize)
                    .wrapping_div(8 as usize) as isize,
            ) as *mut u8
        } else {
            0 as *mut u8
        };
        (*ts).frame_thread[p as usize].cbi = if !((*f).frame_thread.cbi).is_null() {
            &raw mut *((*f).frame_thread.cbi).offset(
                (tile_start_off as usize)
                    .wrapping_mul(*size_mul.offset(0) as usize)
                    .wrapping_div(64 as usize) as isize,
            ) as *mut i16
        } else {
            0 as *mut i16
        };
        (*ts).frame_thread[p as usize].cf = BitDepthPtr::new(
            (if !((*f).frame_thread.cf).is_null() {
                ((*f).frame_thread.cf.cast::<u8>()).offset(
                    ((tile_start_off as usize).wrapping_mul(*size_mul.offset(0) as usize)
                        >> ((*(*f).seq_hdr).hbd == 0) as i32) as isize,
                )
            } else {
                0 as *mut u8
            }) as *mut core::ffi::c_void,
        );
        p += 1;
    }
    dav1d_cdf_thread_copy(&raw mut (*ts).cdf, &(*f).in_cdf);
    (*ts).last_qidx = (*(*f).frame_hdr).quant.yac as i32;
    (*ts).last_delta_lf.u32_0 = 0 as u32;
    dav1d_msac_init(
        &raw mut (*ts).msac,
        data,
        sz,
        (*(*f).frame_hdr).disable_cdf_update as i32,
    );
    (*ts).tiling.row = tile_row;
    (*ts).tiling.col = tile_col;
    (*ts).tiling.col_start = col_sb_start << sb_shift;
    (*ts).tiling.col_end = imin(col_sb_end << sb_shift, (*f).bw);
    (*ts).tiling.row_start = row_sb_start << sb_shift;
    (*ts).tiling.row_end = imin(row_sb_end << sb_shift, (*f).bh);
    let mut sb_idx: i32 = 0;
    let mut unit_idx: i32 = 0;
    if (*(*f).frame_hdr).width[0] != (*(*f).frame_hdr).width[1] {
        sb_idx = ((*ts).tiling.row_start >> 5) * (*f).sr_sb128w;
        unit_idx = ((*ts).tiling.row_start & 16) >> 3;
    } else {
        sb_idx = ((*ts).tiling.row_start >> 5) * (*f).sb128w + col_sb128_start;
        unit_idx = (((*ts).tiling.row_start & 16) >> 3) + (((*ts).tiling.col_start & 16) >> 4);
    }
    let mut current_block_32: u64;
    let mut p_0: i32 = 0;
    while p_0 < 3 {
        if !(((*f).lf.restore_planes >> p_0) as u32 & 1 as u32 == 0) {
            if (*(*f).frame_hdr).width[0] != (*(*f).frame_hdr).width[1] {
                let ss_hor: i32 = (p_0 != 0
                    && (*f).cur.p.layout as u32 != DAV1D_PIXEL_LAYOUT_I444 as i32 as u32)
                    as i32;
                let d: i32 = (*(*f).frame_hdr).super_res.width_scale_denominator as i32;
                let unit_size_log2: i32 =
                    (*(*f).frame_hdr).restoration.unit_size[(p_0 != 0) as i32 as usize] as i32;
                let rnd: i32 = (8 << unit_size_log2) - 1;
                let shift: i32 = unit_size_log2 + 3;
                let x: i32 = (4 * (*ts).tiling.col_start * d >> ss_hor) + rnd >> shift;
                let px_x: i32 = x << unit_size_log2 + ss_hor;
                let u_idx: i32 = unit_idx + ((px_x & 64) >> 6);
                let sb128x: i32 = px_x >> 7;
                if sb128x >= (*f).sr_sb128w {
                    current_block_32 = 0;
                } else {
                    (*ts).lr_ref[p_0 as usize] =
                        &raw mut *(*((*((*f).lf.lr_mask).offset((sb_idx + sb128x) as isize)).lr)
                            .as_mut_ptr()
                            .offset(p_0 as isize))
                        .as_mut_ptr()
                        .offset(u_idx as isize) as *mut Av1RestorationUnit;
                    current_block_32 = 1;
                }
            } else {
                (*ts).lr_ref[p_0 as usize] =
                    &raw mut *(*((*((*f).lf.lr_mask).offset(sb_idx as isize)).lr)
                        .as_mut_ptr()
                        .offset(p_0 as isize))
                    .as_mut_ptr()
                    .offset(unit_idx as isize) as *mut Av1RestorationUnit;
                current_block_32 = 1;
            }
            match current_block_32 {
                0 => {}
                _ => {
                    (*(*ts).lr_ref[p_0 as usize]).filter_v[0] = 3 as i8;
                    (*(*ts).lr_ref[p_0 as usize]).filter_v[1] = -7 as i8;
                    (*(*ts).lr_ref[p_0 as usize]).filter_v[2] = 15 as i8;
                    (*(*ts).lr_ref[p_0 as usize]).filter_h[0] = 3 as i8;
                    (*(*ts).lr_ref[p_0 as usize]).filter_h[1] = -7 as i8;
                    (*(*ts).lr_ref[p_0 as usize]).filter_h[2] = 15 as i8;
                    (*(*ts).lr_ref[p_0 as usize]).sgr_weights[0] = -32 as i8;
                    (*(*ts).lr_ref[p_0 as usize]).sgr_weights[1] = 31 as i8;
                }
            }
        }
        p_0 += 1;
    }
    if (*(*f).c).n_tc > 1 as u32 {
        let mut p_1: i32 = 0;
        while p_1 < 2 {
            *(&raw mut *((*ts).progress).as_mut_ptr().offset(p_1 as isize) as *mut atomic_int) =
                row_sb_start;
            p_1 += 1;
        }
    }
}
unsafe extern "C" fn read_restoration_info(
    t: *mut Dav1dTaskContext,
    lr: *mut Av1RestorationUnit,
    p: i32,
    frame_type: Dav1dRestorationType,
) {
    let f: *const Dav1dFrameContext = (*t).f;
    let ts: *mut Dav1dTileState = (*t).ts;
    let lr_ref: *const Av1RestorationUnit = (*ts).lr_ref[p as usize];
    if frame_type as u32 == DAV1D_RESTORATION_SWITCHABLE as i32 as u32 {
        let filter: i32 = crate::simd::msac::dav1d_msac_decode_symbol_adapt4(
            &raw mut (*ts).msac,
            ((*ts).cdf.m.restore_switchable).as_mut_ptr(),
            2 as usize,
        ) as i32;
        (*lr).type_0 = (filter + (filter != 0) as i32) as u8;
    } else {
        let type_0: u32 = crate::simd::msac::dav1d_msac_decode_bool_adapt(
            &raw mut (*ts).msac,
            if frame_type as u32 == DAV1D_RESTORATION_WIENER as i32 as u32 {
                ((*ts).cdf.m.restore_wiener).as_mut_ptr()
            } else {
                ((*ts).cdf.m.restore_sgrproj).as_mut_ptr()
            },
        ) as u32;
        (*lr).type_0 = (if type_0 != 0 {
            frame_type as u32
        } else {
            DAV1D_RESTORATION_NONE as i32 as u32
        }) as u8;
    }
    if (*lr).type_0 as i32 == DAV1D_RESTORATION_WIENER as i32 {
        (*lr).filter_v[0] = (if p != 0 {
            0
        } else {
            dav1d_msac_decode_subexp(
                &raw mut (*ts).msac,
                (*lr_ref).filter_v[0] as i32 + 5,
                16,
                1 as u32,
            ) - 5
        }) as i8;
        (*lr).filter_v[1] = (dav1d_msac_decode_subexp(
            &raw mut (*ts).msac,
            (*lr_ref).filter_v[1] as i32 + 23,
            32,
            2 as u32,
        ) - 23) as i8;
        (*lr).filter_v[2] = (dav1d_msac_decode_subexp(
            &raw mut (*ts).msac,
            (*lr_ref).filter_v[2] as i32 + 17,
            64,
            3 as u32,
        ) - 17) as i8;
        (*lr).filter_h[0] = (if p != 0 {
            0
        } else {
            dav1d_msac_decode_subexp(
                &raw mut (*ts).msac,
                (*lr_ref).filter_h[0] as i32 + 5,
                16,
                1 as u32,
            ) - 5
        }) as i8;
        (*lr).filter_h[1] = (dav1d_msac_decode_subexp(
            &raw mut (*ts).msac,
            (*lr_ref).filter_h[1] as i32 + 23,
            32,
            2 as u32,
        ) - 23) as i8;
        (*lr).filter_h[2] = (dav1d_msac_decode_subexp(
            &raw mut (*ts).msac,
            (*lr_ref).filter_h[2] as i32 + 17,
            64,
            3 as u32,
        ) - 17) as i8;
        memcpy(
            ((*lr).sgr_weights).as_mut_ptr() as *mut core::ffi::c_void,
            ((*lr_ref).sgr_weights).as_ptr() as *const core::ffi::c_void,
            ::core::mem::size_of::<[i8; 2]>() as usize,
        );
        (*ts).lr_ref[p as usize] = lr;
        if 0 != 0
            && (*(*f).frame_hdr).frame_offset as i32 == 2
            && (*t).by >= 0
            && (*t).by < 4
            && (*t).bx >= 8
            && (*t).bx < 12
        {
            printf(
                b"Post-lr_wiener[pl=%d,v[%d,%d,%d],h[%d,%d,%d]]: r=%d\n\0" as *const u8
                    as *const core::ffi::c_char,
                p,
                (*lr).filter_v[0] as i32,
                (*lr).filter_v[1] as i32,
                (*lr).filter_v[2] as i32,
                (*lr).filter_h[0] as i32,
                (*lr).filter_h[1] as i32,
                (*lr).filter_h[2] as i32,
                (*ts).msac.rng,
            );
        }
    } else if (*lr).type_0 as i32 == DAV1D_RESTORATION_SGRPROJ as i32 {
        let idx: u32 = dav1d_msac_decode_bools(&raw mut (*ts).msac, 4 as u32) as u32;
        let sgr_params: *const u16 = (dav1d_sgr_params.0[idx as usize]).as_ptr();
        (*lr).type_0 = ((*lr).type_0 as u32).wrapping_add(idx) as u8 as u8;
        (*lr).sgr_weights[0] = (if *sgr_params.offset(0) as i32 != 0 {
            dav1d_msac_decode_subexp(
                &raw mut (*ts).msac,
                (*lr_ref).sgr_weights[0] as i32 + 96,
                128,
                4 as u32,
            ) - 96
        } else {
            0
        }) as i8;
        (*lr).sgr_weights[1] = (if *sgr_params.offset(1) as i32 != 0 {
            dav1d_msac_decode_subexp(
                &raw mut (*ts).msac,
                (*lr_ref).sgr_weights[1] as i32 + 32,
                128,
                4 as u32,
            ) - 32
        } else {
            95
        }) as i8;
        memcpy(
            ((*lr).filter_v).as_mut_ptr() as *mut core::ffi::c_void,
            ((*lr_ref).filter_v).as_ptr() as *const core::ffi::c_void,
            ::core::mem::size_of::<[i8; 3]>() as usize,
        );
        memcpy(
            ((*lr).filter_h).as_mut_ptr() as *mut core::ffi::c_void,
            ((*lr_ref).filter_h).as_ptr() as *const core::ffi::c_void,
            ::core::mem::size_of::<[i8; 3]>() as usize,
        );
        (*ts).lr_ref[p as usize] = lr;
        if 0 != 0
            && (*(*f).frame_hdr).frame_offset as i32 == 2
            && (*t).by >= 0
            && (*t).by < 4
            && (*t).bx >= 8
            && (*t).bx < 12
        {
            printf(
                b"Post-lr_sgrproj[pl=%d,idx=%d,w[%d,%d]]: r=%d\n\0" as *const u8
                    as *const core::ffi::c_char,
                p,
                idx,
                (*lr).sgr_weights[0] as i32,
                (*lr).sgr_weights[1] as i32,
                (*ts).msac.rng,
            );
        }
    }
}
unsafe extern "C" fn check_trailing_bits_after_symbol_coder(msac: *const MsacContext) -> i32 {
    let n_bits: i32 = -((*msac).cnt + 14);
    if !(n_bits <= 0) as i32 as core::ffi::c_long != 0 {
        crate::platform::assertion(
            (::core::mem::transmute::<[u8; 39], [core::ffi::c_char; 39]>(
                *b"check_trailing_bits_after_symbol_coder\0",
            ))
            .as_ptr(),
            b"decode.c\0" as *const u8 as *const core::ffi::c_char,
            2582,
            b"n_bits <= 0\0" as *const u8 as *const core::ffi::c_char,
        );
    } else {
    };
    let n_bytes: i32 = n_bits + 7 >> 3;
    let mut p: *const u8 = &*((*msac).buf_pos).offset(n_bytes as isize) as *const u8;
    let pattern: i32 = 128 >> (n_bits - 1 & 7);
    if *p.offset(-1 as isize) as i32 & 2 * pattern - 1 != pattern {
        return 1;
    }
    while p < (*msac).buf_end {
        if *p != 0 {
            return 1;
        }
        p = p.offset(1);
    }
    return 0;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_dav1d_decode_tile_sbrow"
)]
pub unsafe extern "C" fn dav1d_decode_tile_sbrow(t: *mut Dav1dTaskContext) -> i32 {
    let f: *const Dav1dFrameContext = (*t).f;
    let root_bl: BlockLevel = (if (*(*f).seq_hdr).sb128 as i32 != 0 {
        BL_128X128 as i32
    } else {
        BL_64X64 as i32
    }) as BlockLevel;
    let ts: *mut Dav1dTileState = (*t).ts;
    let c: *const Dav1dContext = (*f).c;
    let sb_step: i32 = (*f).sb_step;
    let tile_row: i32 = (*ts).tiling.row;
    let tile_col: i32 = (*ts).tiling.col;
    let col_sb_start: i32 = (*(*f).frame_hdr).tiling.col_start_sb[tile_col as usize] as i32;
    let col_sb128_start: i32 = col_sb_start >> ((*(*f).seq_hdr).sb128 == 0) as i32;
    if (*(*f).frame_hdr).frame_type as u32 & 1 as u32 != 0
        || (*(*f).frame_hdr).allow_intrabc as i32 != 0
    {
        dav1d_refmvs_tile_sbrow_init(
            &raw mut (*t).rt,
            &(*f).rf,
            (*ts).tiling.col_start,
            (*ts).tiling.col_end,
            (*ts).tiling.row_start,
            (*ts).tiling.row_end,
            (*t).by >> (*f).sb_shift,
            (*ts).tiling.row,
            (*t).frame_thread.pass,
        );
    }
    if (*(*f).frame_hdr).frame_type as u32 & 1 as u32 != 0 && (*c).n_fc > 1 as u32 {
        let sby: i32 = (*t).by - (*ts).tiling.row_start >> (*f).sb_shift;
        let lowest_px: *mut [i32; 2] =
            (*((*ts).lowest_pixel).offset(sby as isize)).as_mut_ptr() as *mut [i32; 2];
        let mut n: i32 = 0;
        while n < 7 {
            let mut m: i32 = 0;
            while m < 2 {
                (*lowest_px.offset(n as isize))[m as usize] = i32::MIN;
                m += 1;
            }
            n += 1;
        }
    }
    reset_context(
        &raw mut (*t).l,
        ((*(*f).frame_hdr).frame_type as u32 & 1 as u32 == 0) as i32,
        (*t).frame_thread.pass,
    );
    if (*t).frame_thread.pass == 2 {
        let off_2pass: i32 = if (*c).n_tc > 1 as u32 {
            (*f).sb128w * (*(*f).frame_hdr).tiling.rows as i32
        } else {
            0
        };
        (*t).bx = (*ts).tiling.col_start;
        (*t).a = ((*f).a)
            .offset(off_2pass as isize)
            .offset(col_sb128_start as isize)
            .offset((tile_row * (*f).sb128w) as isize);
        while (*t).bx < (*ts).tiling.col_end {
            if crate::platform::atomic_load_acquire((*c).flush) != 0 {
                return 1;
            }
            if decode_sb(t, root_bl, dav1d_intra_edge_tree[root_bl as usize]) != 0 {
                return 1;
            }
            if (*t).bx & 16 != 0 || (*(*f).seq_hdr).sb128 as i32 != 0 {
                (*t).a = ((*t).a).offset(1);
            }
            (*t).bx += sb_step;
        }
        ((*f).bd_fn.backup_ipred_edge).expect("non-null function pointer")(t);
        return 0;
    }
    if (*(*f).c).n_tc > 1 as u32 && (*(*f).frame_hdr).use_ref_frame_mvs as i32 != 0 {
        ((*(*f).c).refmvs_dsp.load_tmvs).expect("non-null function pointer")(
            &(*f).rf,
            (*ts).tiling.row,
            (*ts).tiling.col_start >> 1,
            (*ts).tiling.col_end >> 1,
            (*t).by >> 1,
            (*t).by + sb_step >> 1,
        );
    }
    memset(
        ((*t).pal_sz_uv[1]).as_mut_ptr() as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<[u8; 32]>() as usize,
    );
    let sb128y: i32 = (*t).by >> 5;
    (*t).bx = (*ts).tiling.col_start;
    (*t).a = ((*f).a)
        .offset(col_sb128_start as isize)
        .offset((tile_row * (*f).sb128w) as isize);
    (*t).lf_mask = ((*f).lf.mask)
        .offset((sb128y * (*f).sb128w) as isize)
        .offset(col_sb128_start as isize);
    while (*t).bx < (*ts).tiling.col_end {
        if crate::platform::atomic_load_acquire((*c).flush) != 0 {
            return 1;
        }
        if root_bl as u32 == BL_128X128 as i32 as u32 {
            (*t).cur_sb_cdef_idx_ptr = ((*(*t).lf_mask).cdef_idx).as_mut_ptr();
            *((*t).cur_sb_cdef_idx_ptr).offset(0) = -1 as i8;
            *((*t).cur_sb_cdef_idx_ptr).offset(1) = -1 as i8;
            *((*t).cur_sb_cdef_idx_ptr).offset(2) = -1 as i8;
            *((*t).cur_sb_cdef_idx_ptr).offset(3) = -1 as i8;
        } else {
            (*t).cur_sb_cdef_idx_ptr = &raw mut *((*(*t).lf_mask).cdef_idx)
                .as_mut_ptr()
                .offset(((((*t).bx & 16) >> 4) + (((*t).by & 16) >> 3)) as isize)
                as *mut i8;
            *((*t).cur_sb_cdef_idx_ptr).offset(0) = -1 as i8;
        }
        let mut p: i32 = 0;
        while p < 3 {
            if !(((*f).lf.restore_planes >> p) as u32 & 1 as u32 == 0) {
                let ss_ver: i32 = (p != 0
                    && (*f).cur.p.layout as u32 == DAV1D_PIXEL_LAYOUT_I420 as i32 as u32)
                    as i32;
                let ss_hor: i32 = (p != 0
                    && (*f).cur.p.layout as u32 != DAV1D_PIXEL_LAYOUT_I444 as i32 as u32)
                    as i32;
                let unit_size_log2: i32 =
                    (*(*f).frame_hdr).restoration.unit_size[(p != 0) as i32 as usize] as i32;
                let y: i32 = (*t).by * 4 >> ss_ver;
                let h: i32 = (*f).cur.p.h + ss_ver >> ss_ver;
                let unit_size: i32 = 1 << unit_size_log2;
                let mask: u32 = (unit_size - 1) as u32;
                if !(y as u32 & mask != 0) {
                    let half_unit: i32 = unit_size >> 1;
                    if !(y != 0 && y + half_unit > h) {
                        let frame_type: Dav1dRestorationType =
                            (*(*f).frame_hdr).restoration.type_0[p as usize];
                        if (*(*f).frame_hdr).width[0] != (*(*f).frame_hdr).width[1] {
                            let w: i32 = (*f).sr_cur.p.p.w + ss_hor >> ss_hor;
                            let n_units: i32 = imax(1, w + half_unit >> unit_size_log2) as i32;
                            let d: i32 = (*(*f).frame_hdr).super_res.width_scale_denominator as i32;
                            let rnd: i32 = unit_size * 8 - 1;
                            let shift: i32 = unit_size_log2 + 3;
                            let x0: i32 = (4 * (*t).bx * d >> ss_hor) + rnd >> shift;
                            let x1: i32 = (4 * ((*t).bx + sb_step) * d >> ss_hor) + rnd >> shift;
                            let mut x: i32 = x0;
                            while x < imin(x1, n_units) {
                                let px_x: i32 = x << unit_size_log2 + ss_hor;
                                let sb_idx: i32 = ((*t).by >> 5) * (*f).sr_sb128w + (px_x >> 7);
                                let unit_idx: i32 = (((*t).by & 16) >> 3) + ((px_x & 64) >> 6);
                                let lr: *mut Av1RestorationUnit =
                                    &raw mut *(*((*((*f).lf.lr_mask).offset(sb_idx as isize)).lr)
                                        .as_mut_ptr()
                                        .offset(p as isize))
                                    .as_mut_ptr()
                                    .offset(unit_idx as isize)
                                        as *mut Av1RestorationUnit;
                                read_restoration_info(t, lr, p, frame_type);
                                x += 1;
                            }
                        } else {
                            let x_0: i32 = 4 * (*t).bx >> ss_hor;
                            if !(x_0 as u32 & mask != 0) {
                                let w_0: i32 = (*f).cur.p.w + ss_hor >> ss_hor;
                                if !(x_0 != 0 && x_0 + half_unit > w_0) {
                                    let sb_idx_0: i32 =
                                        ((*t).by >> 5) * (*f).sr_sb128w + ((*t).bx >> 5);
                                    let unit_idx_0: i32 =
                                        (((*t).by & 16) >> 3) + (((*t).bx & 16) >> 4);
                                    let lr_0: *mut Av1RestorationUnit =
                                        &raw mut *(*((*((*f).lf.lr_mask)
                                            .offset(sb_idx_0 as isize))
                                        .lr)
                                            .as_mut_ptr()
                                            .offset(p as isize))
                                        .as_mut_ptr()
                                        .offset(unit_idx_0 as isize)
                                            as *mut Av1RestorationUnit;
                                    read_restoration_info(t, lr_0, p, frame_type);
                                }
                            }
                        }
                    }
                }
            }
            p += 1;
        }
        if decode_sb(t, root_bl, dav1d_intra_edge_tree[root_bl as usize]) != 0 {
            return 1;
        }
        if (*t).bx & 16 != 0 || (*(*f).seq_hdr).sb128 as i32 != 0 {
            (*t).a = ((*t).a).offset(1);
            (*t).lf_mask = ((*t).lf_mask).offset(1);
        }
        (*t).bx += sb_step;
    }
    if (*(*f).seq_hdr).ref_frame_mvs as i32 != 0
        && (*(*f).c).n_tc > 1 as u32
        && (*(*f).frame_hdr).frame_type as u32 & 1 as u32 != 0
    {
        dav1d_refmvs_save_tmvs(
            &(*(*f).c).refmvs_dsp,
            &raw mut (*t).rt,
            (*ts).tiling.col_start >> 1,
            (*ts).tiling.col_end >> 1,
            (*t).by >> 1,
            (*t).by + sb_step >> 1,
        );
    }
    if (*t).frame_thread.pass != 1 {
        ((*f).bd_fn.backup_ipred_edge).expect("non-null function pointer")(t);
    }
    let mut align_h: i32 = (*f).bh + 31 & !(31);
    memcpy(
        &raw mut *(*((*f).lf.tx_lpf_right_edge).as_ptr().offset(0))
            .offset((align_h * tile_col + (*t).by) as isize) as *mut u8
            as *mut core::ffi::c_void,
        &raw mut *((*t).l.tx_lpf_y)
            .as_mut_ptr()
            .offset(((*t).by & 16) as isize) as *mut u8 as *const core::ffi::c_void,
        sb_step as usize,
    );
    let ss_ver_0: i32 = ((*f).cur.p.layout as u32 == DAV1D_PIXEL_LAYOUT_I420 as i32 as u32) as i32;
    align_h >>= ss_ver_0;
    memcpy(
        &raw mut *(*((*f).lf.tx_lpf_right_edge).as_ptr().offset(1))
            .offset((align_h * tile_col + ((*t).by >> ss_ver_0)) as isize) as *mut u8
            as *mut core::ffi::c_void,
        &raw mut *((*t).l.tx_lpf_uv)
            .as_mut_ptr()
            .offset((((*t).by & 16) >> ss_ver_0) as isize) as *mut u8
            as *const core::ffi::c_void,
        (sb_step >> ss_ver_0) as usize,
    );
    if (*ts).msac.cnt <= -15 {
        return 1;
    }
    return ((*c).strict_std_compliance != 0
        && ((*t).by >> (*f).sb_shift) + 1
            >= (*(*f).frame_hdr).tiling.row_start_sb[(tile_row + 1) as usize] as i32
        && check_trailing_bits_after_symbol_coder(&raw mut (*ts).msac) != 0) as i32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_dav1d_decode_frame_init"
)]
pub unsafe extern "C" fn dav1d_decode_frame_init(f: *mut Dav1dFrameContext) -> i32 {
    let mut sby: i32 = 0;
    let mut n_ts: i32 = 0;
    let mut a_sz: i32 = 0;
    let mut num_sb128: i32 = 0;
    let mut size_mul: *const u8 = 0 as *const u8;
    let mut hbd: i32 = 0;
    let mut y_stride: isize = 0;
    let mut uv_stride: isize = 0;
    let mut has_resize: i32 = 0;
    let mut need_cdef_lpf_copy: i32 = 0;
    let mut sb128: i32 = 0;
    let mut num_lines: i32 = 0;
    let mut lr_mask_sz: i32 = 0;
    let mut ipred_edge_sz: i32 = 0;
    let mut re_sz: i32 = 0;
    let mut has_chroma: i32 = 0;
    let mut current_block: u64;
    let c: *const Dav1dContext = (*f).c;
    let mut retval: i32 = -12;
    if (*f).sbh > (*f).lf.start_of_tile_row_sz {
        free((*f).lf.start_of_tile_row as *mut core::ffi::c_void);
        (*f).lf.start_of_tile_row =
            malloc(((*f).sbh as usize).wrapping_mul(::core::mem::size_of::<u8>() as usize))
                as *mut u8;
        if ((*f).lf.start_of_tile_row).is_null() {
            (*f).lf.start_of_tile_row_sz = 0;
            current_block = 2;
        } else {
            (*f).lf.start_of_tile_row_sz = (*f).sbh;
            current_block = 3;
        }
    } else {
        current_block = 3;
    }
    match current_block {
        3 => {
            sby = 0;
            let mut tile_row: i32 = 0;
            while tile_row < (*(*f).frame_hdr).tiling.rows as i32 {
                let fresh3 = sby;
                sby = sby + 1;
                *((*f).lf.start_of_tile_row).offset(fresh3 as isize) = tile_row as u8;
                while sby < (*(*f).frame_hdr).tiling.row_start_sb[(tile_row + 1) as usize] as i32 {
                    let fresh4 = sby;
                    sby = sby + 1;
                    *((*f).lf.start_of_tile_row).offset(fresh4 as isize) = 0 as u8;
                }
                tile_row += 1;
            }
            n_ts = (*(*f).frame_hdr).tiling.cols as i32 * (*(*f).frame_hdr).tiling.rows as i32;
            if n_ts != (*f).n_ts {
                if (*c).n_fc > 1 as u32 {
                    free((*f).frame_thread.tile_start_off as *mut core::ffi::c_void);
                    (*f).frame_thread.tile_start_off = malloc(
                        (::core::mem::size_of::<u32>() as usize).wrapping_mul(n_ts as usize),
                    ) as *mut u32;
                    if ((*f).frame_thread.tile_start_off).is_null() {
                        (*f).n_ts = 0;
                        current_block = 2;
                    } else {
                        current_block = 4;
                    }
                } else {
                    current_block = 4;
                }
                match current_block {
                    2 => {}
                    _ => {
                        dav1d_free_aligned_internal((*f).ts as *mut core::ffi::c_void);
                        (*f).ts = dav1d_alloc_aligned_internal(
                            (::core::mem::size_of::<Dav1dTileState>() as usize)
                                .wrapping_mul(n_ts as usize),
                            32 as usize,
                        ) as *mut Dav1dTileState;
                        if ((*f).ts).is_null() {
                            current_block = 2;
                        } else {
                            (*f).n_ts = n_ts;
                            current_block = 5;
                        }
                    }
                }
            } else {
                current_block = 5;
            }
            match current_block {
                2 => {}
                _ => {
                    a_sz = (*f).sb128w
                        * (*(*f).frame_hdr).tiling.rows as i32
                        * (1 + ((*c).n_fc > 1 as u32 && (*c).n_tc > 1 as u32) as i32);
                    if a_sz != (*f).a_sz {
                        free((*f).a as *mut core::ffi::c_void);
                        (*f).a = malloc(
                            (::core::mem::size_of::<BlockContext>() as usize)
                                .wrapping_mul(a_sz as usize),
                        ) as *mut BlockContext;
                        if ((*f).a).is_null() {
                            (*f).a_sz = 0;
                            current_block = 2;
                        } else {
                            (*f).a_sz = a_sz;
                            current_block = 6;
                        }
                    } else {
                        current_block = 6;
                    }
                    match current_block {
                        2 => {}
                        _ => {
                            num_sb128 = (*f).sb128w * (*f).sb128h;
                            size_mul = (ss_size_mul[(*f).cur.p.layout as usize]).as_ptr();
                            hbd = ((*(*f).seq_hdr).hbd != 0) as i32;
                            if (*c).n_fc > 1 as u32 {
                                let sb_step4: u32 = ((*f).sb_step * 4) as u32;
                                let mut tile_idx: i32 = 0;
                                let mut tile_row_0: i32 = 0;
                                while tile_row_0 < (*(*f).frame_hdr).tiling.rows as i32 {
                                    let row_off: u32 = ((*(*f).frame_hdr).tiling.row_start_sb
                                        [tile_row_0 as usize]
                                        as u32)
                                        .wrapping_mul(sb_step4)
                                        .wrapping_mul((*f).sb128w as u32)
                                        .wrapping_mul(128 as u32);
                                    let b_diff: u32 = (((*(*f).frame_hdr).tiling.row_start_sb
                                        [(tile_row_0 + 1) as usize]
                                        as i32
                                        - (*(*f).frame_hdr).tiling.row_start_sb[tile_row_0 as usize]
                                            as i32)
                                        as u32)
                                        .wrapping_mul(sb_step4);
                                    let mut tile_col: i32 = 0;
                                    while tile_col < (*(*f).frame_hdr).tiling.cols as i32 {
                                        let fresh5 = tile_idx;
                                        tile_idx = tile_idx + 1;
                                        *((*f).frame_thread.tile_start_off)
                                            .offset(fresh5 as isize) = row_off.wrapping_add(
                                            b_diff
                                                .wrapping_mul(
                                                    (*(*f).frame_hdr).tiling.col_start_sb
                                                        [tile_col as usize]
                                                        as u32,
                                                )
                                                .wrapping_mul(sb_step4),
                                        );
                                        tile_col += 1;
                                    }
                                    tile_row_0 += 1;
                                }
                                let lowest_pixel_mem_sz: i32 =
                                    (*(*f).frame_hdr).tiling.cols as i32 * (*f).sbh;
                                if lowest_pixel_mem_sz != (*f).tile_thread.lowest_pixel_mem_sz {
                                    free(
                                        (*f).tile_thread.lowest_pixel_mem as *mut core::ffi::c_void,
                                    );
                                    (*f).tile_thread.lowest_pixel_mem =
                                        malloc((lowest_pixel_mem_sz as usize).wrapping_mul(
                                            ::core::mem::size_of::<[[i32; 2]; 7]>() as usize,
                                        ))
                                            as *mut [[i32; 2]; 7];
                                    if ((*f).tile_thread.lowest_pixel_mem).is_null() {
                                        (*f).tile_thread.lowest_pixel_mem_sz = 0;
                                        current_block = 2;
                                    } else {
                                        (*f).tile_thread.lowest_pixel_mem_sz = lowest_pixel_mem_sz;
                                        current_block = 7;
                                    }
                                } else {
                                    current_block = 7;
                                }
                                match current_block {
                                    2 => {}
                                    _ => {
                                        let mut lowest_pixel_ptr: *mut [[i32; 2]; 7] =
                                            (*f).tile_thread.lowest_pixel_mem;
                                        let mut tile_row_1: i32 = 0;
                                        let mut tile_row_base: i32 = 0;
                                        while tile_row_1 < (*(*f).frame_hdr).tiling.rows as i32 {
                                            let tile_row_sb_h: i32 =
                                                (*(*f).frame_hdr).tiling.row_start_sb
                                                    [(tile_row_1 + 1) as usize]
                                                    as i32
                                                    - (*(*f).frame_hdr).tiling.row_start_sb
                                                        [tile_row_1 as usize]
                                                        as i32;
                                            let mut tile_col_0: i32 = 0;
                                            while tile_col_0 < (*(*f).frame_hdr).tiling.cols as i32
                                            {
                                                let fresh6 = &raw mut (*((*f).ts)
                                                    .offset((tile_row_base + tile_col_0) as isize))
                                                .lowest_pixel;
                                                *fresh6 = lowest_pixel_ptr;
                                                lowest_pixel_ptr =
                                                    lowest_pixel_ptr.offset(tile_row_sb_h as isize);
                                                tile_col_0 += 1;
                                            }
                                            tile_row_1 += 1;
                                            tile_row_base += (*(*f).frame_hdr).tiling.cols as i32;
                                        }
                                        let cbi_sz: i32 = num_sb128 * *size_mul.offset(0) as i32;
                                        if cbi_sz != (*f).frame_thread.cbi_sz {
                                            dav1d_free_aligned_internal(
                                                (*f).frame_thread.cbi as *mut core::ffi::c_void,
                                            );
                                            (*f).frame_thread.cbi = dav1d_alloc_aligned_internal(
                                                (::core::mem::size_of::<i16>() as usize)
                                                    .wrapping_mul(cbi_sz as usize)
                                                    .wrapping_mul(32 as usize)
                                                    .wrapping_mul(32 as usize)
                                                    .wrapping_div(4 as usize),
                                                64 as usize,
                                            )
                                                as *mut i16;
                                            if ((*f).frame_thread.cbi).is_null() {
                                                (*f).frame_thread.cbi_sz = 0;
                                                current_block = 2;
                                            } else {
                                                (*f).frame_thread.cbi_sz = cbi_sz;
                                                current_block = 8;
                                            }
                                        } else {
                                            current_block = 8;
                                        }
                                        match current_block {
                                            2 => {}
                                            _ => {
                                                let cf_sz: i32 =
                                                    (num_sb128 * *size_mul.offset(0) as i32) << hbd;
                                                if cf_sz != (*f).frame_thread.cf_sz {
                                                    dav1d_free_aligned_internal(
                                                        (*f).frame_thread
                                                            .cf
                                                            .cast::<core::ffi::c_void>(),
                                                    );
                                                    (*f).frame_thread.cf = BitDepthPtr::new(
                                                        dav1d_alloc_aligned_internal(
                                                            (cf_sz as usize)
                                                                .wrapping_mul(128 as usize)
                                                                .wrapping_mul(128 as usize)
                                                                .wrapping_div(2 as usize),
                                                            64 as usize,
                                                        )
                                                            as *mut core::ffi::c_void,
                                                    );
                                                    if ((*f).frame_thread.cf).is_null() {
                                                        (*f).frame_thread.cf_sz = 0;
                                                        current_block = 2;
                                                    } else {
                                                        memset(
                                                            (*f).frame_thread
                                                                .cf
                                                                .cast::<core::ffi::c_void>(),
                                                            0,
                                                            (cf_sz as usize)
                                                                .wrapping_mul(128 as usize)
                                                                .wrapping_mul(128 as usize)
                                                                .wrapping_div(2 as usize),
                                                        );
                                                        (*f).frame_thread.cf_sz = cf_sz;
                                                        current_block = 9;
                                                    }
                                                } else {
                                                    current_block = 9;
                                                }
                                                match current_block {
                                                    2 => {}
                                                    _ => {
                                                        if (*(*f).frame_hdr)
                                                            .allow_screen_content_tools
                                                            != 0
                                                        {
                                                            let pal_sz: i32 = num_sb128 << hbd;
                                                            if pal_sz != (*f).frame_thread.pal_sz {
                                                                dav1d_free_aligned_internal(
                                                                    (*f).frame_thread.pal.cast::<core::ffi::c_void>(),
                                                                );
                                                                (*f).frame_thread.pal = BitDepthPtr::new(dav1d_alloc_aligned_internal(
                                                                    (::core::mem::size_of::<[[u8; 8]; 3]>() as usize)
                                                                        .wrapping_mul(pal_sz as usize)
                                                                        .wrapping_mul(16 as usize)
                                                                        .wrapping_mul(16 as usize),
                                                                    64 as usize,
                                                                ) as *mut [[u8; 8]; 3]);
                                                                if ((*f).frame_thread.pal).is_null()
                                                                {
                                                                    (*f).frame_thread.pal_sz = 0;
                                                                    current_block = 2;
                                                                } else {
                                                                    (*f).frame_thread.pal_sz =
                                                                        pal_sz;
                                                                    current_block = 10;
                                                                }
                                                            } else {
                                                                current_block = 10;
                                                            }
                                                            match current_block {
                                                                2 => {}
                                                                _ => {
                                                                    let pal_idx_sz: i32 = num_sb128
                                                                        * *size_mul.offset(1)
                                                                            as i32;
                                                                    if pal_idx_sz
                                                                        != (*f)
                                                                            .frame_thread
                                                                            .pal_idx_sz
                                                                    {
                                                                        dav1d_free_aligned_internal(
                                                                            (*f).frame_thread.pal_idx as *mut core::ffi::c_void,
                                                                        );
                                                                        (*f).frame_thread.pal_idx = dav1d_alloc_aligned_internal(
                                                                            (::core::mem::size_of::<u8>() as usize)
                                                                                .wrapping_mul(pal_idx_sz as usize)
                                                                                .wrapping_mul(128 as usize)
                                                                                .wrapping_mul(128 as usize)
                                                                                .wrapping_div(8 as usize),
                                                                            64 as usize,
                                                                        ) as *mut u8;
                                                                        if ((*f)
                                                                            .frame_thread
                                                                            .pal_idx)
                                                                            .is_null()
                                                                        {
                                                                            (*f).frame_thread
                                                                                .pal_idx_sz = 0;
                                                                            current_block = 2;
                                                                        } else {
                                                                            (*f).frame_thread
                                                                                .pal_idx_sz =
                                                                                pal_idx_sz;
                                                                            current_block = 11;
                                                                        }
                                                                    } else {
                                                                        current_block = 11;
                                                                    }
                                                                }
                                                            }
                                                        } else {
                                                            if !((*f).frame_thread.pal).is_null() {
                                                                dav1d_freep_aligned(
                                                                    &raw mut (*f).frame_thread.pal
                                                                        as *mut *mut [[u8; 8]; 3]
                                                                        as *mut core::ffi::c_void,
                                                                );
                                                                dav1d_freep_aligned(
                                                                    &raw mut (*f)
                                                                        .frame_thread
                                                                        .pal_idx
                                                                        as *mut *mut u8
                                                                        as *mut core::ffi::c_void,
                                                                );
                                                                (*f).frame_thread.pal_idx_sz = 0;
                                                                (*f).frame_thread.pal_sz =
                                                                    (*f).frame_thread.pal_idx_sz;
                                                            }
                                                            current_block = 11;
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                            } else {
                                current_block = 11;
                            }
                            match current_block {
                                2 => {}
                                _ => {
                                    y_stride = (*f).cur.stride[0];
                                    uv_stride = (*f).cur.stride[1];
                                    has_resize = ((*(*f).frame_hdr).width[0]
                                        != (*(*f).frame_hdr).width[1])
                                        as i32;
                                    need_cdef_lpf_copy =
                                        ((*c).n_tc > 1 as u32 && has_resize != 0) as i32;
                                    if y_stride * (*f).sbh as isize * 4 as isize
                                        != (*f).lf.cdef_buf_plane_sz[0] as isize
                                        || uv_stride * (*f).sbh as isize * 8 as isize
                                            != (*f).lf.cdef_buf_plane_sz[1] as isize
                                        || need_cdef_lpf_copy != (*f).lf.need_cdef_lpf_copy
                                        || (*f).sbh != (*f).lf.cdef_buf_sbh
                                    {
                                        dav1d_free_aligned_internal(
                                            (*f).lf.cdef_line_buf as *mut core::ffi::c_void,
                                        );
                                        let mut alloc_sz: usize = 64 as usize;
                                        alloc_sz = alloc_sz.wrapping_add(
                                            (llabs(y_stride as i64) as usize)
                                                .wrapping_mul(4 as usize)
                                                .wrapping_mul((*f).sbh as usize)
                                                << need_cdef_lpf_copy,
                                        );
                                        alloc_sz = alloc_sz.wrapping_add(
                                            (llabs(uv_stride as i64) as usize)
                                                .wrapping_mul(8 as usize)
                                                .wrapping_mul((*f).sbh as usize)
                                                << need_cdef_lpf_copy,
                                        );
                                        (*f).lf.cdef_line_buf =
                                            dav1d_alloc_aligned_internal(alloc_sz, 32 as usize)
                                                as *mut u8;
                                        let mut ptr: *mut u8 = (*f).lf.cdef_line_buf;
                                        if ptr.is_null() {
                                            (*f).lf.cdef_buf_plane_sz[1] = 0;
                                            (*f).lf.cdef_buf_plane_sz[0] =
                                                (*f).lf.cdef_buf_plane_sz[1];
                                            current_block = 2;
                                        } else {
                                            ptr = ptr.offset(32);
                                            if y_stride < 0 as isize {
                                                (*f).lf.cdef_line[0][0] =
                                                    BitDepthPtr::new(ptr.offset(
                                                        -((y_stride * ((*f).sbh * 4 - 1) as isize)
                                                            as isize),
                                                    )
                                                        as *mut u8);
                                                (*f).lf.cdef_line[1][0] =
                                                    BitDepthPtr::new(ptr.offset(
                                                        -((y_stride * ((*f).sbh * 4 - 3) as isize)
                                                            as isize),
                                                    )
                                                        as *mut u8);
                                            } else {
                                                (*f).lf.cdef_line[0][0] = BitDepthPtr::new(
                                                    ptr.offset((y_stride * 0 as isize) as isize)
                                                        as *mut u8,
                                                );
                                                (*f).lf.cdef_line[1][0] = BitDepthPtr::new(
                                                    ptr.offset((y_stride * 2 as isize) as isize)
                                                        as *mut u8,
                                                );
                                            }
                                            ptr = ptr.offset(
                                                (llabs(y_stride as i64)
                                                    * (*f).sbh as i64
                                                    * 4 as i64)
                                                    as isize,
                                            );
                                            if uv_stride < 0 as isize {
                                                (*f).lf.cdef_line[0][1] =
                                                    BitDepthPtr::new(ptr.offset(
                                                        -((uv_stride * ((*f).sbh * 8 - 1) as isize)
                                                            as isize),
                                                    )
                                                        as *mut u8);
                                                (*f).lf.cdef_line[0][2] =
                                                    BitDepthPtr::new(ptr.offset(
                                                        -((uv_stride * ((*f).sbh * 8 - 3) as isize)
                                                            as isize),
                                                    )
                                                        as *mut u8);
                                                (*f).lf.cdef_line[1][1] =
                                                    BitDepthPtr::new(ptr.offset(
                                                        -((uv_stride * ((*f).sbh * 8 - 5) as isize)
                                                            as isize),
                                                    )
                                                        as *mut u8);
                                                (*f).lf.cdef_line[1][2] =
                                                    BitDepthPtr::new(ptr.offset(
                                                        -((uv_stride * ((*f).sbh * 8 - 7) as isize)
                                                            as isize),
                                                    )
                                                        as *mut u8);
                                            } else {
                                                (*f).lf.cdef_line[0][1] = BitDepthPtr::new(
                                                    ptr.offset((uv_stride * 0 as isize) as isize)
                                                        as *mut u8,
                                                );
                                                (*f).lf.cdef_line[0][2] = BitDepthPtr::new(
                                                    ptr.offset((uv_stride * 2 as isize) as isize)
                                                        as *mut u8,
                                                );
                                                (*f).lf.cdef_line[1][1] = BitDepthPtr::new(
                                                    ptr.offset((uv_stride * 4 as isize) as isize)
                                                        as *mut u8,
                                                );
                                                (*f).lf.cdef_line[1][2] = BitDepthPtr::new(
                                                    ptr.offset((uv_stride * 6 as isize) as isize)
                                                        as *mut u8,
                                                );
                                            }
                                            if need_cdef_lpf_copy != 0 {
                                                ptr = ptr.offset(
                                                    (llabs(uv_stride as i64)
                                                        * (*f).sbh as i64
                                                        * 8 as i64)
                                                        as isize,
                                                );
                                                if y_stride < 0 as isize {
                                                    (*f).lf.cdef_lpf_line[0] =
                                                        BitDepthPtr::new(ptr.offset(
                                                            -((y_stride
                                                                * ((*f).sbh * 4 - 1) as isize)
                                                                as isize),
                                                        )
                                                            as *mut u8);
                                                } else {
                                                    (*f).lf.cdef_lpf_line[0] =
                                                        BitDepthPtr::new(ptr as *mut u8);
                                                }
                                                ptr = ptr.offset(
                                                    (llabs(y_stride as i64)
                                                        * (*f).sbh as i64
                                                        * 4 as i64)
                                                        as isize,
                                                );
                                                if uv_stride < 0 as isize {
                                                    (*f).lf.cdef_lpf_line[1] =
                                                        BitDepthPtr::new(ptr.offset(
                                                            -((uv_stride
                                                                * ((*f).sbh * 4 - 1) as isize)
                                                                as isize),
                                                        )
                                                            as *mut u8);
                                                    (*f).lf.cdef_lpf_line[2] =
                                                        BitDepthPtr::new(ptr.offset(
                                                            -((uv_stride
                                                                * ((*f).sbh * 8 - 1) as isize)
                                                                as isize),
                                                        )
                                                            as *mut u8);
                                                } else {
                                                    (*f).lf.cdef_lpf_line[1] =
                                                        BitDepthPtr::new(ptr as *mut u8);
                                                    (*f).lf.cdef_lpf_line[2] =
                                                        BitDepthPtr::new(ptr.offset(
                                                            (uv_stride
                                                                * (*f).sbh as isize
                                                                * 4 as isize)
                                                                as isize,
                                                        )
                                                            as *mut u8);
                                                }
                                            }
                                            (*f).lf.cdef_buf_plane_sz[0] =
                                                y_stride as i32 * (*f).sbh * 4;
                                            (*f).lf.cdef_buf_plane_sz[1] =
                                                uv_stride as i32 * (*f).sbh * 8;
                                            (*f).lf.need_cdef_lpf_copy = need_cdef_lpf_copy;
                                            (*f).lf.cdef_buf_sbh = (*f).sbh;
                                            current_block = 12;
                                        }
                                    } else {
                                        current_block = 12;
                                    }
                                    match current_block {
                                        2 => {}
                                        _ => {
                                            sb128 = (*(*f).seq_hdr).sb128 as i32;
                                            num_lines = if (*c).n_tc > 1 as u32 {
                                                ((*f).sbh * 4) << sb128
                                            } else {
                                                12
                                            };
                                            y_stride = (*f).sr_cur.p.stride[0];
                                            uv_stride = (*f).sr_cur.p.stride[1];
                                            if y_stride * num_lines as isize
                                                != (*f).lf.lr_buf_plane_sz[0] as isize
                                                || uv_stride * num_lines as isize * 2 as isize
                                                    != (*f).lf.lr_buf_plane_sz[1] as isize
                                            {
                                                dav1d_free_aligned_internal(
                                                    (*f).lf.lr_line_buf as *mut core::ffi::c_void,
                                                );
                                                let mut alloc_sz_0: usize = 128 as usize;
                                                alloc_sz_0 = alloc_sz_0.wrapping_add(
                                                    (llabs(y_stride as i64) as usize)
                                                        .wrapping_mul(num_lines as usize),
                                                );
                                                alloc_sz_0 = alloc_sz_0.wrapping_add(
                                                    (llabs(uv_stride as i64) as usize)
                                                        .wrapping_mul(num_lines as usize)
                                                        .wrapping_mul(2 as usize),
                                                );
                                                (*f).lf.lr_line_buf = dav1d_alloc_aligned_internal(
                                                    alloc_sz_0,
                                                    64 as usize,
                                                )
                                                    as *mut u8;
                                                let mut ptr_0: *mut u8 = (*f).lf.lr_line_buf;
                                                if ptr_0.is_null() {
                                                    (*f).lf.lr_buf_plane_sz[1] = 0;
                                                    (*f).lf.lr_buf_plane_sz[0] =
                                                        (*f).lf.lr_buf_plane_sz[1];
                                                    current_block = 2;
                                                } else {
                                                    ptr_0 = ptr_0.offset(64);
                                                    if y_stride < 0 as isize {
                                                        (*f).lf.lr_lpf_line[0] =
                                                            BitDepthPtr::new(ptr_0.offset(
                                                                -((y_stride
                                                                    * (num_lines - 1) as isize)
                                                                    as isize),
                                                            )
                                                                as *mut u8);
                                                    } else {
                                                        (*f).lf.lr_lpf_line[0] =
                                                            BitDepthPtr::new(ptr_0 as *mut u8);
                                                    }
                                                    ptr_0 = ptr_0.offset(
                                                        (llabs(y_stride as i64) * num_lines as i64)
                                                            as isize,
                                                    );
                                                    if uv_stride < 0 as isize {
                                                        (*f).lf.lr_lpf_line[1] =
                                                            BitDepthPtr::new(ptr_0.offset(
                                                                -((uv_stride
                                                                    * (num_lines * 1 - 1) as isize)
                                                                    as isize),
                                                            )
                                                                as *mut u8);
                                                        (*f).lf.lr_lpf_line[2] =
                                                            BitDepthPtr::new(ptr_0.offset(
                                                                -((uv_stride
                                                                    * (num_lines * 2 - 1) as isize)
                                                                    as isize),
                                                            )
                                                                as *mut u8);
                                                    } else {
                                                        (*f).lf.lr_lpf_line[1] =
                                                            BitDepthPtr::new(ptr_0 as *mut u8);
                                                        (*f).lf.lr_lpf_line[2] =
                                                            BitDepthPtr::new(ptr_0.offset(
                                                                (uv_stride * num_lines as isize)
                                                                    as isize,
                                                            )
                                                                as *mut u8);
                                                    }
                                                    (*f).lf.lr_buf_plane_sz[0] =
                                                        y_stride as i32 * num_lines;
                                                    (*f).lf.lr_buf_plane_sz[1] =
                                                        uv_stride as i32 * num_lines * 2;
                                                    current_block = 13;
                                                }
                                            } else {
                                                current_block = 13;
                                            }
                                            match current_block {
                                                2 => {}
                                                _ => {
                                                    if num_sb128 != (*f).lf.mask_sz {
                                                        free(
                                                            (*f).lf.mask as *mut core::ffi::c_void,
                                                        );
                                                        free(
                                                            (*f).lf.level as *mut core::ffi::c_void,
                                                        );
                                                        (*f).lf.mask = malloc(
                                                            (::core::mem::size_of::<Av1Filter>()
                                                                as usize)
                                                                .wrapping_mul(num_sb128 as usize),
                                                        )
                                                            as *mut Av1Filter;
                                                        (*f).lf.level = malloc(
                                                            (::core::mem::size_of::<[u8; 4]>()
                                                                as usize)
                                                                .wrapping_mul(num_sb128 as usize)
                                                                .wrapping_mul(32 as usize)
                                                                .wrapping_mul(32 as usize)
                                                                .wrapping_add(3 as usize),
                                                        )
                                                            as *mut [u8; 4];
                                                        if ((*f).lf.mask).is_null()
                                                            || ((*f).lf.level).is_null()
                                                        {
                                                            (*f).lf.mask_sz = 0;
                                                            current_block = 2;
                                                        } else {
                                                            if (*c).n_fc > 1 as u32 {
                                                                free(
                                                                    (*f).frame_thread.b
                                                                        as *mut core::ffi::c_void,
                                                                );
                                                                (*f).frame_thread.b =
                                                                    malloc(
                                                                        (::core::mem::size_of::<
                                                                            Av1Block,
                                                                        >(
                                                                        )
                                                                            as usize)
                                                                            .wrapping_mul(
                                                                                num_sb128 as usize,
                                                                            )
                                                                            .wrapping_mul(
                                                                                32 as usize,
                                                                            )
                                                                            .wrapping_mul(
                                                                                32 as usize,
                                                                            ),
                                                                    )
                                                                        as *mut Av1Block;
                                                                if ((*f).frame_thread.b).is_null() {
                                                                    (*f).lf.mask_sz = 0;
                                                                    current_block = 2;
                                                                } else {
                                                                    current_block = 14;
                                                                }
                                                            } else {
                                                                current_block = 14;
                                                            }
                                                            match current_block {
                                                                2 => {}
                                                                _ => {
                                                                    (*f).lf.mask_sz = num_sb128;
                                                                    current_block = 15;
                                                                }
                                                            }
                                                        }
                                                    } else {
                                                        current_block = 15;
                                                    }
                                                    match current_block {
                                                        2 => {}
                                                        _ => {
                                                            (*f).sr_sb128w =
                                                                (*f).sr_cur.p.p.w + 127 >> 7;
                                                            lr_mask_sz =
                                                                (*f).sr_sb128w * (*f).sb128h;
                                                            if lr_mask_sz != (*f).lf.lr_mask_sz {
                                                                free(
                                                                    (*f).lf.lr_mask
                                                                        as *mut core::ffi::c_void,
                                                                );
                                                                (*f).lf.lr_mask = malloc(
                                                                    (::core::mem::size_of::<
                                                                        Av1Restoration,
                                                                    >(
                                                                    )
                                                                        as usize)
                                                                        .wrapping_mul(
                                                                            lr_mask_sz as usize,
                                                                        ),
                                                                )
                                                                    as *mut Av1Restoration;
                                                                if ((*f).lf.lr_mask).is_null() {
                                                                    (*f).lf.lr_mask_sz = 0;
                                                                    current_block = 2;
                                                                } else {
                                                                    (*f).lf.lr_mask_sz = lr_mask_sz;
                                                                    current_block = 16;
                                                                }
                                                            } else {
                                                                current_block = 16;
                                                            }
                                                            match current_block {
                                                                2 => {}
                                                                _ => {
                                                                    (*f).lf.restore_planes = ((((*(*f).frame_hdr)
                                                                        .restoration
                                                                        .type_0[0] as u32
                                                                        != DAV1D_RESTORATION_NONE as i32
                                                                            as u32) as i32)
                                                                        << 0)
                                                                        + ((((*(*f).frame_hdr)
                                                                            .restoration
                                                                            .type_0[1] as u32
                                                                            != DAV1D_RESTORATION_NONE as i32
                                                                                as u32) as i32)
                                                                            << 1)
                                                                        + ((((*(*f).frame_hdr)
                                                                            .restoration
                                                                            .type_0[2] as u32
                                                                            != DAV1D_RESTORATION_NONE as i32
                                                                                as u32) as i32)
                                                                            << 2);
                                                                    if (*(*f).frame_hdr)
                                                                        .loopfilter
                                                                        .sharpness
                                                                        as i32
                                                                        != (*f).lf.last_sharpness
                                                                    {
                                                                        dav1d_calc_eih(
                                                                            &raw mut (*f)
                                                                                .lf
                                                                                .lim_lut,
                                                                            (*(*f).frame_hdr)
                                                                                .loopfilter
                                                                                .sharpness
                                                                                as i32,
                                                                        );
                                                                        (*f).lf.last_sharpness =
                                                                            (*(*f).frame_hdr)
                                                                                .loopfilter
                                                                                .sharpness
                                                                                as i32;
                                                                    }
                                                                    dav1d_calc_lf_values(
                                                                        ((*f).lf.lvl).as_mut_ptr()
                                                                            as *mut [[[u8; 2]; 8];
                                                                                4],
                                                                        (*f).frame_hdr,
                                                                        [
                                                                            0 as i8, 0 as i8,
                                                                            0 as i8, 0 as i8,
                                                                        ]
                                                                        .as_mut_ptr()
                                                                            as *const i8,
                                                                    );
                                                                    memset(
                                                                        (*f).lf.mask as *mut core::ffi::c_void,
                                                                        0,
                                                                        (::core::mem::size_of::<Av1Filter>() as usize)
                                                                            .wrapping_mul(num_sb128 as usize),
                                                                    );
                                                                    ipred_edge_sz = (*f).sbh
                                                                        * (*f).sb128w
                                                                        << hbd;
                                                                    if ipred_edge_sz
                                                                        != (*f).ipred_edge_sz
                                                                    {
                                                                        dav1d_free_aligned_internal(
                                                                            (*f).ipred_edge[0].cast::<core::ffi::c_void>(),
                                                                        );
                                                                        (*f).ipred_edge[0] = BitDepthPtr::new(dav1d_alloc_aligned_internal(
                                                                            (ipred_edge_sz * 128
                                                                                * 3) as usize,
                                                                            64 as usize,
                                                                        ) as *mut u8);
                                                                        let mut ptr_1: *mut u8 =
                                                                            (*f).ipred_edge[0]
                                                                                .cast::<u8>();
                                                                        if ptr_1.is_null() {
                                                                            (*f).ipred_edge_sz = 0;
                                                                            current_block = 2;
                                                                        } else {
                                                                            (*f).ipred_edge[1] = BitDepthPtr::new(ptr_1
                                                                                .offset(
                                                                                    (ipred_edge_sz * 128
                                                                                        * 1) as isize,
                                                                                ) as *mut u8);
                                                                            (*f).ipred_edge[2] = BitDepthPtr::new(ptr_1
                                                                                .offset(
                                                                                    (ipred_edge_sz * 128
                                                                                        * 2) as isize,
                                                                                ) as *mut u8);
                                                                            (*f).ipred_edge_sz =
                                                                                ipred_edge_sz;
                                                                            current_block = 17;
                                                                        }
                                                                    } else {
                                                                        current_block = 17;
                                                                    }
                                                                    match current_block {
                                                                        2 => {}
                                                                        _ => {
                                                                            re_sz = (*f).sb128h
                                                                                * (*(*f).frame_hdr)
                                                                                    .tiling
                                                                                    .cols
                                                                                    as i32;
                                                                            if re_sz
                                                                                != (*f).lf.re_sz
                                                                            {
                                                                                free(
                                                                                    (*f).lf.tx_lpf_right_edge[0]
                                                                                        as *mut core::ffi::c_void,
                                                                                );
                                                                                (*f).lf.tx_lpf_right_edge[0] = malloc(
                                                                                    (re_sz * 32 * 2)
                                                                                        as usize,
                                                                                ) as *mut u8;
                                                                                if ((*f)
                                                                                    .lf
                                                                                    .tx_lpf_right_edge[0])
                                                                                    .is_null()
                                                                                {
                                                                                    (*f).lf.re_sz = 0;
                                                                                    current_block = 2;
                                                                                } else {
                                                                                    (*f).lf.tx_lpf_right_edge[1] = ((*f)
                                                                                        .lf
                                                                                        .tx_lpf_right_edge[0])
                                                                                        .offset((re_sz * 32) as isize);
                                                                                    (*f).lf.re_sz = re_sz;
                                                                                    current_block = 18;
                                                                                }
                                                                            } else {
                                                                                current_block = 18;
                                                                            }
                                                                            match current_block {
                                                                                2 => {}
                                                                                _ => {
                                                                                    if (*(*f).frame_hdr).frame_type as u32
                                                                                        & 1 as u32 != 0
                                                                                        || (*(*f).frame_hdr).allow_intrabc as i32 != 0
                                                                                    {
                                                                                        let ret: i32 = dav1d_refmvs_init_frame(
                                                                                            &raw mut (*f).rf,
                                                                                            (*f).seq_hdr,
                                                                                            (*f).frame_hdr,
                                                                                            ((*f).refpoc).as_mut_ptr() as *const u8,
                                                                                            (*f).mvs,
                                                                                            ((*f).refrefpoc).as_mut_ptr() as *const [u8; 7],
                                                                                            ((*f).ref_mvs).as_mut_ptr()
                                                                                                as *const *mut refmvs_temporal_block,
                                                                                            (*(*f).c).n_tc as i32,
                                                                                            (*(*f).c).n_fc as i32,
                                                                                        ) as i32;
                                                                                        if ret < 0 {
                                                                                            current_block = 2;
                                                                                        } else {
                                                                                            current_block = 19;
                                                                                        }
                                                                                    } else {
                                                                                        current_block = 19;
                                                                                    }
                                                                                    match current_block {
                                                                                        2 => {}
                                                                                        _ => {
                                                                                            init_quant_tables(
                                                                                                (*f).seq_hdr,
                                                                                                (*f).frame_hdr,
                                                                                                (*(*f).frame_hdr).quant.yac as i32,
                                                                                                ((*f).dq).as_mut_ptr() as *mut [[u16; 2]; 3],
                                                                                            );
                                                                                            if (*(*f).frame_hdr).quant.qm != 0 {
                                                                                                let mut i: i32 = 0;
                                                                                                while i < N_RECT_TX_SIZES as i32 {
                                                                                                    (*f).qm[i as usize][0] = dav1d_qm_tbl[(*(*f)
                                                                                                        .frame_hdr)
                                                                                                        .quant
                                                                                                        .qm_y as usize][0][i as usize];
                                                                                                    (*f).qm[i as usize][1] = dav1d_qm_tbl[(*(*f)
                                                                                                        .frame_hdr)
                                                                                                        .quant
                                                                                                        .qm_u as usize][1][i as usize];
                                                                                                    (*f).qm[i as usize][2] = dav1d_qm_tbl[(*(*f)
                                                                                                        .frame_hdr)
                                                                                                        .quant
                                                                                                        .qm_v as usize][1][i as usize];
                                                                                                    i += 1;
                                                                                                }
                                                                                            } else {
                                                                                                memset(
                                                                                                    ((*f).qm).as_mut_ptr() as *mut core::ffi::c_void,
                                                                                                    0,
                                                                                                    ::core::mem::size_of::<[[*const u8; 3]; 19]>()
                                                                                                        as usize,
                                                                                                );
                                                                                            }
                                                                                            if (*(*f).frame_hdr).switchable_comp_refs != 0 {
                                                                                                let mut i_0: i32 = 0;
                                                                                                while i_0 < 7 {
                                                                                                    let ref0poc: u32 = (*(*f)
                                                                                                        .refp[i_0 as usize]
                                                                                                        .p
                                                                                                        .frame_hdr)
                                                                                                        .frame_offset as u32;
                                                                                                    let mut j: i32 = i_0 + 1;
                                                                                                    while j < 7 {
                                                                                                        let ref1poc: u32 = (*(*f)
                                                                                                            .refp[j as usize]
                                                                                                            .p
                                                                                                            .frame_hdr)
                                                                                                            .frame_offset as u32;
                                                                                                        let d1: u32 = imin(
                                                                                                            abs(
                                                                                                                get_poc_diff(
                                                                                                                    (*(*f).seq_hdr).order_hint_n_bits as i32,
                                                                                                                    ref0poc as i32,
                                                                                                                    (*(*f).cur.frame_hdr).frame_offset as i32,
                                                                                                                ),
                                                                                                            ),
                                                                                                            31,
                                                                                                        ) as u32;
                                                                                                        let d0: u32 = imin(
                                                                                                            abs(
                                                                                                                get_poc_diff(
                                                                                                                    (*(*f).seq_hdr).order_hint_n_bits as i32,
                                                                                                                    ref1poc as i32,
                                                                                                                    (*(*f).cur.frame_hdr).frame_offset as i32,
                                                                                                                ),
                                                                                                            ),
                                                                                                            31,
                                                                                                        ) as u32;
                                                                                                        let order: i32 = (d0 <= d1)
                                                                                                            as i32;
                                                                                                        static quant_dist_weight: [[u8; 2]; 3] = [
                                                                                                            [
                                                                                                                2,
                                                                                                                3,
                                                                                                            ],
                                                                                                            [
                                                                                                                2,
                                                                                                                5,
                                                                                                            ],
                                                                                                            [
                                                                                                                2,
                                                                                                                7,
                                                                                                            ],
                                                                                                        ];
                                                                                                        static quant_dist_lookup_table: [[u8; 2]; 4] = [
                                                                                                            [
                                                                                                                9,
                                                                                                                7,
                                                                                                            ],
                                                                                                            [
                                                                                                                11,
                                                                                                                5,
                                                                                                            ],
                                                                                                            [
                                                                                                                12,
                                                                                                                4,
                                                                                                            ],
                                                                                                            [
                                                                                                                13,
                                                                                                                3,
                                                                                                            ],
                                                                                                        ];
                                                                                                        let mut k: i32 = 0;
                                                                                                        k = 0;
                                                                                                        while k < 3 {
                                                                                                            let c0: i32 = quant_dist_weight[k
                                                                                                                as usize][order as usize] as i32;
                                                                                                            let c1: i32 = quant_dist_weight[k
                                                                                                                as usize][(order == 0) as i32 as usize]
                                                                                                                as i32;
                                                                                                            let d0_c0: i32 = d0
                                                                                                                .wrapping_mul(c0 as u32) as i32;
                                                                                                            let d1_c1: i32 = d1
                                                                                                                .wrapping_mul(c1 as u32) as i32;
                                                                                                            if d0 > d1 && d0_c0 < d1_c1 || d0 <= d1 && d0_c0 > d1_c1 {
                                                                                                                break;
                                                                                                            }
                                                                                                            k += 1;
                                                                                                        }
                                                                                                        (*f).jnt_weights[i_0 as usize][j as usize] = quant_dist_lookup_table[k
                                                                                                            as usize][order as usize];
                                                                                                        j += 1;
                                                                                                    }
                                                                                                    i_0 += 1;
                                                                                                }
                                                                                            }
                                                                                            has_chroma = ((*f).cur.p.layout as u32
                                                                                                != DAV1D_PIXEL_LAYOUT_I400 as i32
                                                                                                    as u32) as i32;
                                                                                            (*f).lf.p[0] = BitDepthPtr::new((*f)
                                                                                                .cur
                                                                                                .data[0] as *mut u8);
                                                                                            (*f).lf.p[1] = BitDepthPtr::new((*f)
                                                                                                .cur
                                                                                                .data[(if has_chroma != 0 {
                                                                                                1
                                                                                            } else {
                                                                                                0
                                                                                            }) as usize] as *mut u8);
                                                                                            (*f).lf.p[2] = BitDepthPtr::new((*f)
                                                                                                .cur
                                                                                                .data[(if has_chroma != 0 {
                                                                                                2
                                                                                            } else {
                                                                                                0
                                                                                            }) as usize] as *mut u8);
                                                                                            (*f).lf.sr_p[0] = BitDepthPtr::new((*f)
                                                                                                .sr_cur
                                                                                                .p
                                                                                                .data[0] as *mut u8);
                                                                                            (*f).lf.sr_p[1] = BitDepthPtr::new((*f)
                                                                                                .sr_cur
                                                                                                .p
                                                                                                .data[(if has_chroma != 0 {
                                                                                                1
                                                                                            } else {
                                                                                                0
                                                                                            }) as usize] as *mut u8);
                                                                                            (*f).lf.sr_p[2] = BitDepthPtr::new((*f)
                                                                                                .sr_cur
                                                                                                .p
                                                                                                .data[(if has_chroma != 0 {
                                                                                                2
                                                                                            } else {
                                                                                                0
                                                                                            }) as usize] as *mut u8);
                                                                                            retval = 0;
                                                                                        }
                                                                                    }
                                                                                }
                                                                            }
                                                                        }
                                                                    }
                                                                }
                                                            }
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        _ => {}
    }
    return retval;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_dav1d_decode_frame_init_cdf"
)]
pub unsafe extern "C" fn dav1d_decode_frame_init_cdf(f: *mut Dav1dFrameContext) -> i32 {
    let mut current_block: u64;
    let c: *const Dav1dContext = (*f).c;
    let mut retval: i32 = -22;
    if (*(*f).frame_hdr).refresh_context != 0 {
        dav1d_cdf_thread_copy((*f).out_cdf.data.cdf, &raw mut (*f).in_cdf);
    }
    let mut tile_row: i32 = 0;
    let mut tile_col: i32 = 0;
    (*f).task_thread.update_set = 0;
    let mut i: i32 = 0;
    's_19: loop {
        if !(i < (*f).n_tile_data) {
            current_block = 20;
            break;
        }
        let mut data: *const u8 = (*((*f).tile).offset(i as isize)).data.data;
        let mut size: usize = (*((*f).tile).offset(i as isize)).data.sz;
        let mut j: i32 = (*((*f).tile).offset(i as isize)).start;
        while j <= (*((*f).tile).offset(i as isize)).end {
            let mut tile_sz: usize = 0;
            if j == (*((*f).tile).offset(i as isize)).end {
                tile_sz = size;
            } else {
                if (*(*f).frame_hdr).tiling.n_bytes as usize > size {
                    current_block = 21;
                    break 's_19;
                }
                tile_sz = 0 as usize;
                let mut k: u32 = 0 as u32;
                while k < (*(*f).frame_hdr).tiling.n_bytes as u32 {
                    let fresh22 = data;
                    data = data.offset(1);
                    tile_sz |= ((*fresh22 as u32) << k.wrapping_mul(8 as u32)) as usize;
                    k = k.wrapping_add(1);
                }
                tile_sz = tile_sz.wrapping_add(1);
                size = size.wrapping_sub((*(*f).frame_hdr).tiling.n_bytes as usize);
                if tile_sz > size {
                    current_block = 21;
                    break 's_19;
                }
            }
            let fresh23 = tile_col;
            tile_col = tile_col + 1;
            setup_tile(
                &raw mut *((*f).ts).offset(j as isize),
                f,
                data,
                tile_sz,
                tile_row,
                fresh23,
                if (*c).n_fc > 1 as u32 {
                    *((*f).frame_thread.tile_start_off).offset(j as isize)
                } else {
                    0 as u32
                },
            );
            if tile_col == (*(*f).frame_hdr).tiling.cols as i32 {
                tile_col = 0;
                tile_row += 1;
            }
            if j == (*(*f).frame_hdr).tiling.update as i32
                && (*(*f).frame_hdr).refresh_context as i32 != 0
            {
                (*f).task_thread.update_set = 1;
            }
            data = data.offset(tile_sz as isize);
            size = size.wrapping_sub(tile_sz);
            j += 1;
        }
        i += 1;
    }
    match current_block {
        20 => {
            if (*c).n_tc > 1 as u32 {
                let uses_2pass: i32 = ((*c).n_fc > 1 as u32) as i32;
                let mut n: i32 = 0;
                while n < (*f).sb128w * (*(*f).frame_hdr).tiling.rows as i32 * (1 + uses_2pass) {
                    reset_context(
                        &raw mut *((*f).a).offset(n as isize),
                        ((*(*f).frame_hdr).frame_type as u32 & 1 as u32 == 0) as i32,
                        if uses_2pass != 0 {
                            1 + (n >= (*f).sb128w * (*(*f).frame_hdr).tiling.rows as i32) as i32
                        } else {
                            0
                        },
                    );
                    n += 1;
                }
            }
            retval = 0;
        }
        _ => {}
    }
    return retval;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_dav1d_decode_frame_main"
)]
pub unsafe extern "C" fn dav1d_decode_frame_main(f: *mut Dav1dFrameContext) -> i32 {
    let mut current_block: u64;
    let c: *const Dav1dContext = (*f).c;
    let mut retval: i32 = -22;
    if !((*(*f).c).n_tc == 1 as u32) as i32 as core::ffi::c_long != 0 {
        crate::platform::assertion(
            (::core::mem::transmute::<[u8; 24], [core::ffi::c_char; 24]>(
                *b"dav1d_decode_frame_main\0",
            ))
            .as_ptr(),
            b"decode.c\0" as *const u8 as *const core::ffi::c_char,
            3203,
            b"f->c->n_tc == 1\0" as *const u8 as *const core::ffi::c_char,
        );
    } else {
    };
    let t: *mut Dav1dTaskContext = &raw mut *((*c).tc)
        .offset(f.offset_from((*c).fc) as core::ffi::c_long as isize)
        as *mut Dav1dTaskContext;
    (*t).f = f;
    (*t).frame_thread.pass = 0;
    let mut n: i32 = 0;
    while n < (*f).sb128w * (*(*f).frame_hdr).tiling.rows as i32 {
        reset_context(
            &raw mut *((*f).a).offset(n as isize),
            ((*(*f).frame_hdr).frame_type as u32 & 1 as u32 == 0) as i32,
            0,
        );
        n += 1;
    }
    let mut tile_row: i32 = 0;
    's_30: loop {
        if !(tile_row < (*(*f).frame_hdr).tiling.rows as i32) {
            current_block = 22;
            break;
        }
        let sbh_end: i32 = imin(
            (*(*f).frame_hdr).tiling.row_start_sb[(tile_row + 1) as usize] as i32,
            (*f).sbh,
        ) as i32;
        let mut sby: i32 = (*(*f).frame_hdr).tiling.row_start_sb[tile_row as usize] as i32;
        while sby < sbh_end {
            (*t).by = sby << 4 + (*(*f).seq_hdr).sb128 as i32;
            let by_end: i32 = (*t).by + (*f).sb_step >> 1;
            if (*(*f).frame_hdr).use_ref_frame_mvs != 0 {
                ((*(*f).c).refmvs_dsp.load_tmvs).expect("non-null function pointer")(
                    &raw mut (*f).rf,
                    tile_row,
                    0,
                    (*f).bw >> 1,
                    (*t).by >> 1,
                    by_end,
                );
            }
            let mut tile_col: i32 = 0;
            while tile_col < (*(*f).frame_hdr).tiling.cols as i32 {
                (*t).ts = &raw mut *((*f).ts)
                    .offset((tile_row * (*(*f).frame_hdr).tiling.cols as i32 + tile_col) as isize)
                    as *mut Dav1dTileState;
                if dav1d_decode_tile_sbrow(t) != 0 {
                    current_block = 23;
                    break 's_30;
                }
                tile_col += 1;
            }
            if (*(*f).frame_hdr).frame_type as u32 & 1 as u32 != 0 {
                dav1d_refmvs_save_tmvs(
                    &(*(*f).c).refmvs_dsp,
                    &raw mut (*t).rt,
                    0,
                    (*f).bw >> 1,
                    (*t).by >> 1,
                    by_end,
                );
            }
            ((*f).bd_fn.filter_sbrow).expect("non-null function pointer")(f, sby);
            sby += 1;
        }
        tile_row += 1;
    }
    match current_block {
        22 => {
            retval = 0;
        }
        _ => {}
    }
    return retval;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_dav1d_decode_frame_exit"
)]
pub unsafe extern "C" fn dav1d_decode_frame_exit(f: *mut Dav1dFrameContext, mut retval: i32) {
    let c: *const Dav1dContext = (*f).c;
    if !((*f).sr_cur.p.data[0]).is_null() {
        *&raw mut (*f).task_thread.error = 0;
    }
    if (*c).n_fc > 1 as u32 && retval != 0 && !((*f).frame_thread.cf).is_null() {
        memset(
            (*f).frame_thread.cf.cast::<core::ffi::c_void>(),
            0,
            ((*f).frame_thread.cf_sz as usize)
                .wrapping_mul(128 as usize)
                .wrapping_mul(128 as usize)
                .wrapping_div(2 as usize),
        );
    }
    let mut i: i32 = 0;
    while i < 7 {
        if !((*f).refp[i as usize].p.frame_hdr).is_null() {
            if retval == 0
                && (*c).n_fc > 1 as u32
                && (*c).strict_std_compliance != 0
                && crate::platform::atomic_load_seqcst(
                    &raw mut *((*((*f).refp).as_mut_ptr().offset(i as isize)).progress).offset(1)
                        as *mut atomic_uint,
                ) == FRAME_ERROR
            {
                retval = -22;
                crate::platform::atomic_store_seqcst(&raw mut (*f).task_thread.error, 1);
                crate::platform::atomic_store_seqcst(
                    &raw mut *((*f).sr_cur.progress).offset(1) as *mut atomic_uint,
                    (2147483647 as u32)
                        .wrapping_mul(2 as u32)
                        .wrapping_add(1 as u32)
                        .wrapping_sub(1 as u32),
                );
            }
            dav1d_thread_picture_unref(&raw mut *((*f).refp).as_mut_ptr().offset(i as isize));
        }
        dav1d_ref_dec(&raw mut *((*f).ref_mvs_ref).as_mut_ptr().offset(i as isize));
        i += 1;
    }
    dav1d_picture_unref_internal(&raw mut (*f).cur);
    dav1d_thread_picture_unref(&raw mut (*f).sr_cur);
    dav1d_cdf_thread_unref(&raw mut (*f).in_cdf);
    if !((*f).frame_hdr).is_null() && (*(*f).frame_hdr).refresh_context as i32 != 0 {
        if !((*f).out_cdf.progress).is_null() {
            crate::platform::atomic_store_seqcst(
                (*f).out_cdf.progress,
                (if retval == 0 { 1 } else { 2147483647 - 1 }) as u32,
            );
        }
        dav1d_cdf_thread_unref(&raw mut (*f).out_cdf);
    }
    dav1d_ref_dec(&raw mut (*f).cur_segmap_ref);
    dav1d_ref_dec(&raw mut (*f).prev_segmap_ref);
    dav1d_ref_dec(&raw mut (*f).mvs_ref);
    dav1d_ref_dec(&raw mut (*f).seq_hdr_ref);
    dav1d_ref_dec(&raw mut (*f).frame_hdr_ref);
    let mut i_0: i32 = 0;
    while i_0 < (*f).n_tile_data {
        dav1d_data_unref_internal(&raw mut (*((*f).tile).offset(i_0 as isize)).data);
        i_0 += 1;
    }
    (*f).task_thread.retval = retval;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_dav1d_decode_frame")]
pub unsafe extern "C" fn dav1d_decode_frame(f: *mut Dav1dFrameContext) -> i32 {
    if !((*(*f).c).n_fc == 1 as u32) as i32 as core::ffi::c_long != 0 {
        crate::platform::assertion(
            (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(*b"dav1d_decode_frame\0"))
                .as_ptr(),
            b"decode.c\0" as *const u8 as *const core::ffi::c_char,
            3289,
            b"f->c->n_fc == 1\0" as *const u8 as *const core::ffi::c_char,
        );
    } else {
    };
    let mut res: i32 = dav1d_decode_frame_init(f);
    if res == 0 {
        res = dav1d_decode_frame_init_cdf(f);
    }
    if res == 0 {
        if (*(*f).c).n_tc > 1 as u32 {
            res = dav1d_task_create_tile_sbrow(f, 0, 1);
            pthread_mutex_lock(&raw mut (*(*f).task_thread.ttd).lock);
            pthread_cond_signal(&raw mut (*(*f).task_thread.ttd).cond);
            if res == 0 {
                while (*f).task_thread.done[0] == 0
                    || crate::platform::atomic_load_seqcst(
                        &raw mut (*f).task_thread.task_counter as *mut atomic_int,
                    ) > 0
                {
                    pthread_cond_wait(
                        &raw mut (*f).task_thread.cond,
                        &raw mut (*(*f).task_thread.ttd).lock,
                    );
                }
            }
            pthread_mutex_unlock(&raw mut (*(*f).task_thread.ttd).lock);
            res = (*f).task_thread.retval;
        } else {
            res = dav1d_decode_frame_main(f);
            if res == 0
                && (*(*f).frame_hdr).refresh_context as i32 != 0
                && (*f).task_thread.update_set != 0
            {
                dav1d_cdf_thread_update(
                    (*f).frame_hdr,
                    (*f).out_cdf.data.cdf,
                    &raw mut (*((*f).ts).offset((*(*f).frame_hdr).tiling.update as isize)).cdf,
                );
            }
        }
    }
    dav1d_decode_frame_exit(f, res);
    res = (*f).task_thread.retval;
    (*f).n_tile_data = 0;
    return res;
}
unsafe extern "C" fn get_upscale_x0(in_w: i32, out_w: i32, step: i32) -> i32 {
    let err: i32 = out_w * step - (in_w << 14);
    let x0: i32 = (-(out_w - in_w << 13) + (out_w >> 1)) / out_w + 128 - err / 2;
    return x0 & 0x3fff;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_dav1d_submit_frame")]
pub unsafe extern "C" fn dav1d_submit_frame(c: *mut Dav1dContext) -> i32 {
    let mut ref_coded_width: [i32; 7] = [0; 7];
    let mut uses_2pass: i32 = 0;
    let mut cols: i32 = 0;
    let mut rows: i32 = 0;
    let mut refresh_frame_flags: u32 = 0;
    let mut current_block: u64;
    let mut f: *mut Dav1dFrameContext = 0 as *mut Dav1dFrameContext;
    let mut res: i32 = -1;
    let mut out_delayed: *mut Dav1dThreadPicture = 0 as *mut Dav1dThreadPicture;
    if (*c).n_fc > 1 as u32 {
        pthread_mutex_lock(&raw mut (*c).task_thread.lock);
        let fresh1 = (*c).frame_thread.next;
        (*c).frame_thread.next = ((*c).frame_thread.next).wrapping_add(1);
        let next: u32 = fresh1;
        if (*c).frame_thread.next == (*c).n_fc {
            (*c).frame_thread.next = 0 as u32;
        }
        f = &raw mut *((*c).fc).offset(next as isize) as *mut Dav1dFrameContext;
        while (*f).n_tile_data > 0 {
            pthread_cond_wait(
                &raw mut (*f).task_thread.cond,
                &raw mut (*c).task_thread.lock,
            );
        }
        out_delayed = &raw mut *((*c).frame_thread.out_delayed).offset(next as isize)
            as *mut Dav1dThreadPicture;
        if !((*out_delayed).p.data[0]).is_null()
            || crate::platform::atomic_load_seqcst(
                &raw mut (*f).task_thread.error as *mut atomic_int,
            ) != 0
        {
            let mut first: u32 =
                crate::platform::atomic_load_seqcst(&raw mut (*c).task_thread.first);
            if first.wrapping_add(1 as u32) < (*c).n_fc {
                crate::platform::atomic_xadd_seqcst(&raw mut (*c).task_thread.first, 1 as u32);
            } else {
                crate::platform::atomic_store_seqcst(&raw mut (*c).task_thread.first, 0 as u32);
            }
            let fresh2 = crate::platform::atomic_cxchg_seqcst_seqcst(
                &raw mut (*c).task_thread.reset_task_cur,
                *&raw mut first,
                (2147483647 as u32)
                    .wrapping_mul(2 as u32)
                    .wrapping_add(1 as u32),
            );
            *&raw mut first = fresh2.0;
            fresh2.1;
            if (*c).task_thread.cur != 0 && (*c).task_thread.cur < (*c).n_fc {
                (*c).task_thread.cur = ((*c).task_thread.cur).wrapping_sub(1);
            }
        }
        let error: i32 = (*f).task_thread.retval;
        if error != 0 {
            (*f).task_thread.retval = 0;
            (*c).cached_error = error;
            dav1d_data_props_copy(
                &raw mut (*c).cached_error_props,
                &raw mut (*out_delayed).p.m,
            );
            dav1d_thread_picture_unref(out_delayed);
        } else if !((*out_delayed).p.data[0]).is_null() {
            let progress: u32 = crate::platform::atomic_load_relaxed(
                &raw mut *((*out_delayed).progress).offset(1) as *mut atomic_uint,
            );
            if ((*out_delayed).visible != 0 || (*c).output_invisible_frames != 0)
                && progress != FRAME_ERROR
            {
                dav1d_thread_picture_ref(&raw mut (*c).out, out_delayed);
                (*c).event_flags = ::core::mem::transmute::<u32, Dav1dEventFlags>(
                    (*c).event_flags as u32 | dav1d_picture_get_event_flags(out_delayed) as u32,
                );
            }
            dav1d_thread_picture_unref(out_delayed);
        }
    } else {
        f = (*c).fc;
    }
    (*f).seq_hdr = (*c).seq_hdr;
    (*f).seq_hdr_ref = (*c).seq_hdr_ref;
    dav1d_ref_inc((*f).seq_hdr_ref);
    (*f).frame_hdr = (*c).frame_hdr;
    (*f).frame_hdr_ref = (*c).frame_hdr_ref;
    (*c).frame_hdr = 0 as *mut Dav1dFrameHeader;
    (*c).frame_hdr_ref = 0 as *mut Dav1dRef;
    (*f).dsp = (&raw mut (*c).dsp[(*(*f).seq_hdr).hbd as usize]).cast_const();
    let bpc: i32 = 8 + 2 * (*(*f).seq_hdr).hbd as i32;
    if (*(*f).dsp).b8.ipred.intra_pred[DC_PRED as usize].is_none() {
        let dsp: *mut Dav1dDSPTables = &raw mut (*c).dsp[(*(*f).seq_hdr).hbd as usize];
        match bpc {
            8 => {
                dav1d_cdef_dsp_init_8bpc(&raw mut (*dsp).b8.cdef);
                dav1d_intra_pred_dsp_init_8bpc(&raw mut (*dsp).b8.ipred);
                dav1d_itx_dsp_init_8bpc(&raw mut (*dsp).b8.itx, bpc);
                dav1d_loop_filter_dsp_init_8bpc(&raw mut (*dsp).b8.lf);
                dav1d_loop_restoration_dsp_init_8bpc(&raw mut (*dsp).b8.lr, bpc);
                dav1d_mc_dsp_init_8bpc(&raw mut (*dsp).b8.mc);
                dav1d_film_grain_dsp_init_8bpc(&raw mut (*dsp).b8.fg);
                current_block = 24;
            }
            10 | 12 => {
                dav1d_cdef_dsp_init_16bpc(&raw mut (*dsp).b16.cdef);
                dav1d_intra_pred_dsp_init_16bpc(&raw mut (*dsp).b16.ipred);
                dav1d_itx_dsp_init_16bpc(&raw mut (*dsp).b16.itx, bpc);
                dav1d_loop_filter_dsp_init_16bpc(&raw mut (*dsp).b16.lf);
                dav1d_loop_restoration_dsp_init_16bpc(&raw mut (*dsp).b16.lr, bpc);
                dav1d_mc_dsp_init_16bpc(&raw mut (*dsp).b16.mc);
                dav1d_film_grain_dsp_init_16bpc(&raw mut (*dsp).b16.fg);
                current_block = 24;
            }
            _ => {
                dav1d_log(
                    c,
                    b"Compiled without support for %d-bit decoding\n\0" as *const u8
                        as *const core::ffi::c_char,
                    8 + 2 * (*(*f).seq_hdr).hbd as i32,
                );
                res = -libc::ENOPROTOOPT;
                current_block = 25;
            }
        }
    } else {
        current_block = 24;
    }
    match current_block {
        24 => {
            if (*(*f).seq_hdr).hbd == 0 {
                (*f).bd_fn.recon_b_inter = Some(dav1d_recon_b_inter_8bpc);
                (*f).bd_fn.recon_b_intra = Some(dav1d_recon_b_intra_8bpc);
                (*f).bd_fn.filter_sbrow = Some(dav1d_filter_sbrow_8bpc);
                (*f).bd_fn.filter_sbrow_deblock_cols = Some(dav1d_filter_sbrow_deblock_cols_8bpc);
                (*f).bd_fn.filter_sbrow_deblock_rows = Some(dav1d_filter_sbrow_deblock_rows_8bpc);
                (*f).bd_fn.filter_sbrow_cdef = Some(dav1d_filter_sbrow_cdef_8bpc);
                (*f).bd_fn.filter_sbrow_resize = Some(dav1d_filter_sbrow_resize_8bpc);
                (*f).bd_fn.filter_sbrow_lr = Some(dav1d_filter_sbrow_lr_8bpc);
                (*f).bd_fn.backup_ipred_edge = Some(dav1d_backup_ipred_edge_8bpc);
                (*f).bd_fn.read_coef_blocks = Some(dav1d_read_coef_blocks_8bpc);
                (*f).bd_fn.copy_pal_block_y = Some(dav1d_copy_pal_block_y_8bpc);
                (*f).bd_fn.copy_pal_block_uv = Some(dav1d_copy_pal_block_uv_8bpc);
                (*f).bd_fn.read_pal_plane = Some(dav1d_read_pal_plane_8bpc);
                (*f).bd_fn.read_pal_uv = Some(dav1d_read_pal_uv_8bpc);
            } else {
                (*f).bd_fn.recon_b_inter = Some(dav1d_recon_b_inter_16bpc);
                (*f).bd_fn.recon_b_intra = Some(dav1d_recon_b_intra_16bpc);
                (*f).bd_fn.filter_sbrow = Some(dav1d_filter_sbrow_16bpc);
                (*f).bd_fn.filter_sbrow_deblock_cols = Some(dav1d_filter_sbrow_deblock_cols_16bpc);
                (*f).bd_fn.filter_sbrow_deblock_rows = Some(dav1d_filter_sbrow_deblock_rows_16bpc);
                (*f).bd_fn.filter_sbrow_cdef = Some(dav1d_filter_sbrow_cdef_16bpc);
                (*f).bd_fn.filter_sbrow_resize = Some(dav1d_filter_sbrow_resize_16bpc);
                (*f).bd_fn.filter_sbrow_lr = Some(dav1d_filter_sbrow_lr_16bpc);
                (*f).bd_fn.backup_ipred_edge = Some(dav1d_backup_ipred_edge_16bpc);
                (*f).bd_fn.read_coef_blocks = Some(dav1d_read_coef_blocks_16bpc);
                (*f).bd_fn.copy_pal_block_y = Some(dav1d_copy_pal_block_y_16bpc);
                (*f).bd_fn.copy_pal_block_uv = Some(dav1d_copy_pal_block_uv_16bpc);
                (*f).bd_fn.read_pal_plane = Some(dav1d_read_pal_plane_16bpc);
                (*f).bd_fn.read_pal_uv = Some(dav1d_read_pal_uv_16bpc);
            }
            ref_coded_width = [0; 7];
            if (*(*f).frame_hdr).frame_type as u32 & 1 as u32 != 0 {
                if (*(*f).frame_hdr).primary_ref_frame as i32 != DAV1D_PRIMARY_REF_NONE {
                    let pri_ref: i32 = (*(*f).frame_hdr).refidx
                        [(*(*f).frame_hdr).primary_ref_frame as usize]
                        as i32;
                    if ((*c).refs[pri_ref as usize].p.p.data[0]).is_null() {
                        res = -22;
                        current_block = 25;
                    } else {
                        current_block = 26;
                    }
                } else {
                    current_block = 26;
                }
                match current_block {
                    25 => {}
                    _ => {
                        let mut i: i32 = 0;
                        loop {
                            if !(i < 7) {
                                current_block = 27;
                                break;
                            }
                            let refidx: i32 = (*(*f).frame_hdr).refidx[i as usize] as i32;
                            if ((*c).refs[refidx as usize].p.p.data[0]).is_null()
                                || ((*(*f).frame_hdr).width[0] * 2)
                                    < (*c).refs[refidx as usize].p.p.p.w
                                || ((*(*f).frame_hdr).height * 2)
                                    < (*c).refs[refidx as usize].p.p.p.h
                                || (*(*f).frame_hdr).width[0]
                                    > (*c).refs[refidx as usize].p.p.p.w * 16
                                || (*(*f).frame_hdr).height
                                    > (*c).refs[refidx as usize].p.p.p.h * 16
                                || (*(*f).seq_hdr).layout as u32
                                    != (*c).refs[refidx as usize].p.p.p.layout as u32
                                || bpc != (*c).refs[refidx as usize].p.p.p.bpc
                            {
                                let mut j: i32 = 0;
                                while j < i {
                                    dav1d_thread_picture_unref(
                                        &raw mut *((*f).refp).as_mut_ptr().offset(j as isize),
                                    );
                                    j += 1;
                                }
                                res = -22;
                                current_block = 25;
                                break;
                            } else {
                                dav1d_thread_picture_ref(
                                    &raw mut *((*f).refp).as_mut_ptr().offset(i as isize),
                                    &raw mut (*((*c).refs).as_mut_ptr().offset(refidx as isize)).p,
                                );
                                ref_coded_width[i as usize] =
                                    (*(*c).refs[refidx as usize].p.p.frame_hdr).width[0];
                                if (*(*f).frame_hdr).width[0] != (*c).refs[refidx as usize].p.p.p.w
                                    || (*(*f).frame_hdr).height
                                        != (*c).refs[refidx as usize].p.p.p.h
                                {
                                    (*f).svc[i as usize][0].scale =
                                        (((*c).refs[refidx as usize].p.p.p.w << 14)
                                            + ((*(*f).frame_hdr).width[0] >> 1))
                                            / (*(*f).frame_hdr).width[0];
                                    (*f).svc[i as usize][1].scale =
                                        (((*c).refs[refidx as usize].p.p.p.h << 14)
                                            + ((*(*f).frame_hdr).height >> 1))
                                            / (*(*f).frame_hdr).height;
                                    (*f).svc[i as usize][0].step =
                                        (*f).svc[i as usize][0].scale + 8 >> 4;
                                    (*f).svc[i as usize][1].step =
                                        (*f).svc[i as usize][1].scale + 8 >> 4;
                                } else {
                                    (*f).svc[i as usize][1].scale = 0;
                                    (*f).svc[i as usize][0].scale = (*f).svc[i as usize][1].scale;
                                }
                                (*f).gmv_warp_allowed[i as usize] =
                                    ((*(*f).frame_hdr).gmv[i as usize].type_0 as u32
                                        > DAV1D_WM_TYPE_TRANSLATION as i32 as u32
                                        && (*(*f).frame_hdr).force_integer_mv == 0
                                        && dav1d_get_shear_params(
                                            &raw mut *((*(*f).frame_hdr).gmv)
                                                .as_mut_ptr()
                                                .offset(i as isize),
                                        ) == 0
                                        && (*f).svc[i as usize][0].scale == 0)
                                        as i32 as u8;
                                i += 1;
                            }
                        }
                    }
                }
            } else {
                current_block = 27;
            }
            match current_block {
                25 => {}
                _ => {
                    if (*(*f).frame_hdr).primary_ref_frame as i32 == DAV1D_PRIMARY_REF_NONE {
                        dav1d_cdf_thread_init_static(
                            &raw mut (*f).in_cdf,
                            (*(*f).frame_hdr).quant.yac as u32,
                        );
                    } else {
                        let pri_ref_0: i32 = (*(*f).frame_hdr).refidx
                            [(*(*f).frame_hdr).primary_ref_frame as usize]
                            as i32;
                        dav1d_cdf_thread_ref(
                            &raw mut (*f).in_cdf,
                            &raw mut *((*c).cdf).as_mut_ptr().offset(pri_ref_0 as isize),
                        );
                    }
                    if (*(*f).frame_hdr).refresh_context != 0 {
                        res = dav1d_cdf_thread_alloc(
                            c,
                            &raw mut (*f).out_cdf,
                            ((*c).n_fc > 1 as u32) as i32,
                        );
                        if res < 0 {
                            current_block = 25;
                        } else {
                            current_block = 28;
                        }
                    } else {
                        current_block = 28;
                    }
                    match current_block {
                        25 => {}
                        _ => {
                            if (*f).n_tile_data_alloc < (*c).n_tile_data {
                                free((*f).tile as *mut core::ffi::c_void);
                                if !((*c).n_tile_data
                                    < 2147483647 / ::core::mem::size_of::<Dav1dTileGroup>() as i32)
                                    as i32 as core::ffi::c_long
                                    != 0
                                {
                                    crate::platform::assertion(
                                        (::core::mem::transmute::<
                                            [u8; 19],
                                            [core::ffi::c_char; 19],
                                        >(*b"dav1d_submit_frame\0"))
                                            .as_ptr(),
                                        b"decode.c\0" as *const u8 as *const core::ffi::c_char,
                                        3509,
                                        b"c->n_tile_data < INT_MAX / (int)sizeof(*f->tile)\0"
                                            as *const u8 as *const core::ffi::c_char,
                                    );
                                } else {
                                };
                                (*f).tile =
                                    malloc(((*c).n_tile_data as usize).wrapping_mul(
                                        ::core::mem::size_of::<Dav1dTileGroup>() as usize,
                                    )) as *mut Dav1dTileGroup;
                                if ((*f).tile).is_null() {
                                    (*f).n_tile_data = 0;
                                    (*f).n_tile_data_alloc = (*f).n_tile_data;
                                    res = -12;
                                    current_block = 25;
                                } else {
                                    (*f).n_tile_data_alloc = (*c).n_tile_data;
                                    current_block = 29;
                                }
                            } else {
                                current_block = 29;
                            }
                            match current_block {
                                25 => {}
                                _ => {
                                    memcpy(
                                        (*f).tile as *mut core::ffi::c_void,
                                        (*c).tile as *const core::ffi::c_void,
                                        ((*c).n_tile_data as usize).wrapping_mul(
                                            ::core::mem::size_of::<Dav1dTileGroup>() as usize,
                                        ),
                                    );
                                    memset(
                                        (*c).tile as *mut core::ffi::c_void,
                                        0,
                                        ((*c).n_tile_data as usize).wrapping_mul(
                                            ::core::mem::size_of::<Dav1dTileGroup>() as usize,
                                        ),
                                    );
                                    (*f).n_tile_data = (*c).n_tile_data;
                                    (*c).n_tile_data = 0;
                                    res = dav1d_thread_picture_alloc(c, f, bpc);
                                    if !(res < 0) {
                                        if (*(*f).frame_hdr).width[0] != (*(*f).frame_hdr).width[1]
                                        {
                                            res = dav1d_picture_alloc_copy(
                                                c,
                                                &raw mut (*f).cur,
                                                (*(*f).frame_hdr).width[0],
                                                &raw mut (*f).sr_cur.p,
                                            );
                                            if res < 0 {
                                                current_block = 25;
                                            } else {
                                                current_block = 30;
                                            }
                                        } else {
                                            dav1d_picture_ref(
                                                &raw mut (*f).cur,
                                                &raw mut (*f).sr_cur.p,
                                            );
                                            current_block = 30;
                                        }
                                        match current_block {
                                            25 => {}
                                            _ => {
                                                if (*(*f).frame_hdr).width[0]
                                                    != (*(*f).frame_hdr).width[1]
                                                {
                                                    (*f).resize_step[0] = (((*f).cur.p.w << 14)
                                                        + ((*f).sr_cur.p.p.w >> 1))
                                                        / (*f).sr_cur.p.p.w;
                                                    let ss_hor: i32 = ((*f).cur.p.layout as u32
                                                        != DAV1D_PIXEL_LAYOUT_I444 as i32 as u32)
                                                        as i32;
                                                    let in_cw: i32 =
                                                        (*f).cur.p.w + ss_hor >> ss_hor;
                                                    let out_cw: i32 =
                                                        (*f).sr_cur.p.p.w + ss_hor >> ss_hor;
                                                    (*f).resize_step[1] =
                                                        ((in_cw << 14) + (out_cw >> 1)) / out_cw;
                                                    (*f).resize_start[0] = get_upscale_x0(
                                                        (*f).cur.p.w,
                                                        (*f).sr_cur.p.p.w,
                                                        (*f).resize_step[0],
                                                    );
                                                    (*f).resize_start[1] = get_upscale_x0(
                                                        in_cw,
                                                        out_cw,
                                                        (*f).resize_step[1],
                                                    );
                                                }
                                                if (*c).n_fc == 1 as u32 {
                                                    if (*(*f).frame_hdr).show_frame as i32 != 0
                                                        || (*c).output_invisible_frames != 0
                                                    {
                                                        dav1d_thread_picture_ref(
                                                            &raw mut (*c).out,
                                                            &raw mut (*f).sr_cur,
                                                        );
                                                        (*c).event_flags = ::core::mem::transmute::<
                                                            u32,
                                                            Dav1dEventFlags,
                                                        >(
                                                            (*c).event_flags as u32
                                                                | dav1d_picture_get_event_flags(
                                                                    &raw mut (*f).sr_cur,
                                                                )
                                                                    as u32,
                                                        );
                                                    }
                                                } else {
                                                    dav1d_thread_picture_ref(
                                                        out_delayed,
                                                        &raw mut (*f).sr_cur,
                                                    );
                                                }
                                                (*f).w4 = (*(*f).frame_hdr).width[0] + 3 >> 2;
                                                (*f).h4 = (*(*f).frame_hdr).height + 3 >> 2;
                                                (*f).bw =
                                                    ((*(*f).frame_hdr).width[0] + 7 >> 3) << 1;
                                                (*f).bh = ((*(*f).frame_hdr).height + 7 >> 3) << 1;
                                                (*f).sb128w = (*f).bw + 31 >> 5;
                                                (*f).sb128h = (*f).bh + 31 >> 5;
                                                (*f).sb_shift = 4 + (*(*f).seq_hdr).sb128 as i32;
                                                (*f).sb_step = 16 << (*(*f).seq_hdr).sb128 as i32;
                                                (*f).sbh =
                                                    (*f).bh + (*f).sb_step - 1 >> (*f).sb_shift;
                                                (*f).b4_stride = ((*f).bw + 31 & !(31)) as isize;
                                                (*f).bitdepth_max = (1 << (*f).cur.p.bpc) - 1;
                                                *&raw mut (*f).task_thread.error = 0;
                                                uses_2pass = ((*c).n_fc > 1 as u32) as i32;
                                                cols = (*(*f).frame_hdr).tiling.cols as i32;
                                                rows = (*(*f).frame_hdr).tiling.rows as i32;
                                                crate::platform::atomic_store_seqcst(
                                                    &raw mut (*f).task_thread.task_counter,
                                                    cols * rows + (*f).sbh << uses_2pass,
                                                );
                                                if (*(*f).frame_hdr).frame_type as u32 & 1 as u32
                                                    != 0
                                                    || (*(*f).frame_hdr).allow_intrabc as i32 != 0
                                                {
                                                    (*f).mvs_ref =
                                                        dav1d_ref_create_using_pool(
                                                            (*c).refmvs_pool,
                                                            (::core::mem::size_of::<
                                                                refmvs_temporal_block,
                                                            >(
                                                            )
                                                                as usize)
                                                                .wrapping_mul((*f).sb128h as usize)
                                                                .wrapping_mul(16 as usize)
                                                                .wrapping_mul(
                                                                    ((*f).b4_stride >> 1) as usize,
                                                                ),
                                                        );
                                                    if ((*f).mvs_ref).is_null() {
                                                        res = -12;
                                                        current_block = 25;
                                                    } else {
                                                        (*f).mvs = (*(*f).mvs_ref).data
                                                            as *mut refmvs_temporal_block;
                                                        if (*(*f).frame_hdr).allow_intrabc == 0 {
                                                            let mut i_0: i32 = 0;
                                                            while i_0 < 7 {
                                                                (*f).refpoc[i_0 as usize] =
                                                                    (*(*f).refp[i_0 as usize]
                                                                        .p
                                                                        .frame_hdr)
                                                                        .frame_offset;
                                                                i_0 += 1;
                                                            }
                                                        } else {
                                                            memset(
                                                                ((*f).refpoc).as_mut_ptr()
                                                                    as *mut core::ffi::c_void,
                                                                0,
                                                                ::core::mem::size_of::<[u8; 7]>()
                                                                    as usize,
                                                            );
                                                        }
                                                        if (*(*f).frame_hdr).use_ref_frame_mvs != 0
                                                        {
                                                            let mut i_1: i32 = 0;
                                                            while i_1 < 7 {
                                                                let refidx_0: i32 =
                                                                    (*(*f).frame_hdr).refidx
                                                                        [i_1 as usize]
                                                                        as i32;
                                                                let ref_w: i32 = (ref_coded_width
                                                                    [i_1 as usize]
                                                                    + 7
                                                                    >> 3)
                                                                    << 1;
                                                                let ref_h: i32 =
                                                                    ((*f).refp[i_1 as usize].p.p.h
                                                                        + 7
                                                                        >> 3)
                                                                        << 1;
                                                                if !((*c).refs[refidx_0 as usize]
                                                                    .refmvs)
                                                                    .is_null()
                                                                    && ref_w == (*f).bw
                                                                    && ref_h == (*f).bh
                                                                {
                                                                    (*f).ref_mvs_ref
                                                                        [i_1 as usize] = (*c).refs
                                                                        [refidx_0 as usize]
                                                                        .refmvs;
                                                                    dav1d_ref_inc(
                                                                        (*f).ref_mvs_ref
                                                                            [i_1 as usize],
                                                                    );
                                                                    (*f).ref_mvs[i_1 as usize] = (*(*c)
                                                                        .refs[refidx_0 as usize]
                                                                        .refmvs)
                                                                        .data as *mut refmvs_temporal_block;
                                                                } else {
                                                                    (*f).ref_mvs[i_1 as usize] = 0
                                                                        as *mut refmvs_temporal_block;
                                                                    (*f).ref_mvs_ref
                                                                        [i_1 as usize] =
                                                                        0 as *mut Dav1dRef;
                                                                }
                                                                memcpy(
                                                                    ((*f).refrefpoc[i_1 as usize])
                                                                        .as_mut_ptr()
                                                                        as *mut core::ffi::c_void,
                                                                    ((*c).refs[refidx_0 as usize]
                                                                        .refpoc)
                                                                        .as_mut_ptr()
                                                                        as *const core::ffi::c_void,
                                                                    ::core::mem::size_of::<[u8; 7]>(
                                                                    )
                                                                        as usize,
                                                                );
                                                                i_1 += 1;
                                                            }
                                                        } else {
                                                            memset(
                                                                ((*f).ref_mvs_ref).as_mut_ptr()
                                                                    as *mut core::ffi::c_void,
                                                                0,
                                                                ::core::mem::size_of::<
                                                                    [*mut Dav1dRef; 7],
                                                                >(
                                                                )
                                                                    as usize,
                                                            );
                                                        }
                                                        current_block = 31;
                                                    }
                                                } else {
                                                    (*f).mvs_ref = 0 as *mut Dav1dRef;
                                                    memset(
                                                        ((*f).ref_mvs_ref).as_mut_ptr()
                                                            as *mut core::ffi::c_void,
                                                        0,
                                                        ::core::mem::size_of::<[*mut Dav1dRef; 7]>()
                                                            as usize,
                                                    );
                                                    current_block = 31;
                                                }
                                                match current_block {
                                                    25 => {}
                                                    _ => {
                                                        if (*(*f).frame_hdr).segmentation.enabled
                                                            != 0
                                                        {
                                                            (*f).prev_segmap_ref =
                                                                0 as *mut Dav1dRef;
                                                            (*f).prev_segmap = 0 as *const u8;
                                                            if (*(*f).frame_hdr)
                                                                .segmentation
                                                                .temporal
                                                                as i32
                                                                != 0
                                                                || (*(*f).frame_hdr)
                                                                    .segmentation
                                                                    .update_map
                                                                    == 0
                                                            {
                                                                let pri_ref_1: i32 = (*(*f)
                                                                    .frame_hdr)
                                                                    .primary_ref_frame
                                                                    as i32;
                                                                if !(pri_ref_1 != 7) as i32
                                                                    as core::ffi::c_long
                                                                    != 0
                                                                {
                                                                    crate::platform::assertion(
                                                                        (::core::mem::transmute::<
                                                                            [u8; 19],
                                                                            [core::ffi::c_char; 19],
                                                                        >(*b"dav1d_submit_frame\0"))
                                                                            .as_ptr(),
                                                                        b"decode.c\0" as *const u8 as *const core::ffi::c_char,
                                                                        3624,
                                                                        b"pri_ref != DAV1D_PRIMARY_REF_NONE\0" as *const u8
                                                                            as *const core::ffi::c_char,
                                                                    );
                                                                } else {
                                                                };
                                                                let ref_w_0: i32 = (ref_coded_width
                                                                    [pri_ref_1 as usize]
                                                                    + 7
                                                                    >> 3)
                                                                    << 1;
                                                                let ref_h_0: i32 = ((*f).refp
                                                                    [pri_ref_1 as usize]
                                                                    .p
                                                                    .p
                                                                    .h
                                                                    + 7
                                                                    >> 3)
                                                                    << 1;
                                                                if ref_w_0 == (*f).bw
                                                                    && ref_h_0 == (*f).bh
                                                                {
                                                                    (*f).prev_segmap_ref = (*c)
                                                                        .refs
                                                                        [(*(*f).frame_hdr).refidx
                                                                            [pri_ref_1 as usize]
                                                                            as usize]
                                                                        .segmap;
                                                                    if !((*f).prev_segmap_ref)
                                                                        .is_null()
                                                                    {
                                                                        dav1d_ref_inc(
                                                                            (*f).prev_segmap_ref,
                                                                        );
                                                                        (*f).prev_segmap = (*(*f)
                                                                            .prev_segmap_ref)
                                                                            .data
                                                                            as *const u8;
                                                                    }
                                                                }
                                                            }
                                                            if (*(*f).frame_hdr)
                                                                .segmentation
                                                                .update_map
                                                                != 0
                                                            {
                                                                (*f).cur_segmap_ref = dav1d_ref_create_using_pool(
                                                                    (*c).segmap_pool,
                                                                    (::core::mem::size_of::<u8>() as usize)
                                                                        .wrapping_mul((*f).b4_stride as usize)
                                                                        .wrapping_mul(32 as usize)
                                                                        .wrapping_mul((*f).sb128h as usize),
                                                                );
                                                                if ((*f).cur_segmap_ref).is_null() {
                                                                    dav1d_ref_dec(
                                                                        &raw mut (*f)
                                                                            .prev_segmap_ref,
                                                                    );
                                                                    res = -12;
                                                                    current_block = 25;
                                                                } else {
                                                                    (*f).cur_segmap =
                                                                        (*(*f).cur_segmap_ref).data
                                                                            as *mut u8;
                                                                    current_block = 32;
                                                                }
                                                            } else if !((*f).prev_segmap_ref)
                                                                .is_null()
                                                            {
                                                                (*f).cur_segmap_ref =
                                                                    (*f).prev_segmap_ref;
                                                                dav1d_ref_inc((*f).cur_segmap_ref);
                                                                (*f).cur_segmap =
                                                                    (*(*f).prev_segmap_ref).data
                                                                        as *mut u8;
                                                                current_block = 32;
                                                            } else {
                                                                let segmap_size: usize =
                                                                    (::core::mem::size_of::<u8>()
                                                                        as usize)
                                                                        .wrapping_mul(
                                                                            (*f).b4_stride as usize,
                                                                        )
                                                                        .wrapping_mul(32 as usize)
                                                                        .wrapping_mul(
                                                                            (*f).sb128h as usize,
                                                                        );
                                                                (*f).cur_segmap_ref =
                                                                    dav1d_ref_create_using_pool(
                                                                        (*c).segmap_pool,
                                                                        segmap_size,
                                                                    );
                                                                if ((*f).cur_segmap_ref).is_null() {
                                                                    res = -12;
                                                                    current_block = 25;
                                                                } else {
                                                                    (*f).cur_segmap =
                                                                        (*(*f).cur_segmap_ref).data
                                                                            as *mut u8;
                                                                    memset(
                                                                        (*f).cur_segmap as *mut core::ffi::c_void,
                                                                        0,
                                                                        segmap_size,
                                                                    );
                                                                    current_block = 32;
                                                                }
                                                            }
                                                        } else {
                                                            (*f).cur_segmap = 0 as *mut u8;
                                                            (*f).cur_segmap_ref =
                                                                0 as *mut Dav1dRef;
                                                            (*f).prev_segmap_ref =
                                                                0 as *mut Dav1dRef;
                                                            current_block = 32;
                                                        }
                                                        match current_block {
                                                            25 => {}
                                                            _ => {
                                                                refresh_frame_flags = (*(*f)
                                                                    .frame_hdr)
                                                                    .refresh_frame_flags
                                                                    as u32;
                                                                let mut i_2: i32 = 0;
                                                                while i_2 < 8 {
                                                                    if refresh_frame_flags
                                                                        & (1 << i_2) as u32
                                                                        != 0
                                                                    {
                                                                        if !((*c).refs
                                                                            [i_2 as usize]
                                                                            .p
                                                                            .p
                                                                            .frame_hdr)
                                                                            .is_null()
                                                                        {
                                                                            dav1d_thread_picture_unref(
                                                                                &raw mut (*((*c).refs).as_mut_ptr().offset(i_2 as isize)).p,
                                                                            );
                                                                        }
                                                                        dav1d_thread_picture_ref(
                                                                            &raw mut (*((*c).refs)
                                                                                .as_mut_ptr()
                                                                                .offset(
                                                                                    i_2 as isize,
                                                                                ))
                                                                            .p,
                                                                            &raw mut (*f).sr_cur,
                                                                        );
                                                                        dav1d_cdf_thread_unref(
                                                                            &raw mut *((*c).cdf)
                                                                                .as_mut_ptr()
                                                                                .offset(
                                                                                    i_2 as isize,
                                                                                ),
                                                                        );
                                                                        if (*(*f).frame_hdr)
                                                                            .refresh_context
                                                                            != 0
                                                                        {
                                                                            dav1d_cdf_thread_ref(
                                                                                &raw mut *((*c).cdf).as_mut_ptr().offset(i_2 as isize),
                                                                                &raw mut (*f).out_cdf,
                                                                            );
                                                                        } else {
                                                                            dav1d_cdf_thread_ref(
                                                                                &raw mut *((*c).cdf).as_mut_ptr().offset(i_2 as isize),
                                                                                &raw mut (*f).in_cdf,
                                                                            );
                                                                        }
                                                                        dav1d_ref_dec(
                                                                            &raw mut (*((*c).refs)
                                                                                .as_mut_ptr()
                                                                                .offset(
                                                                                    i_2 as isize,
                                                                                ))
                                                                            .segmap,
                                                                        );
                                                                        (*c).refs[i_2 as usize]
                                                                            .segmap =
                                                                            (*f).cur_segmap_ref;
                                                                        if !((*f).cur_segmap_ref)
                                                                            .is_null()
                                                                        {
                                                                            dav1d_ref_inc(
                                                                                (*f).cur_segmap_ref,
                                                                            );
                                                                        }
                                                                        dav1d_ref_dec(
                                                                            &raw mut (*((*c).refs)
                                                                                .as_mut_ptr()
                                                                                .offset(
                                                                                    i_2 as isize,
                                                                                ))
                                                                            .refmvs,
                                                                        );
                                                                        if (*(*f).frame_hdr)
                                                                            .allow_intrabc
                                                                            == 0
                                                                        {
                                                                            (*c).refs
                                                                                [i_2 as usize]
                                                                                .refmvs =
                                                                                (*f).mvs_ref;
                                                                            if !((*f).mvs_ref)
                                                                                .is_null()
                                                                            {
                                                                                dav1d_ref_inc(
                                                                                    (*f).mvs_ref,
                                                                                );
                                                                            }
                                                                        }
                                                                        memcpy(
                                                                            ((*c).refs[i_2 as usize].refpoc).as_mut_ptr()
                                                                                as *mut core::ffi::c_void,
                                                                            ((*f).refpoc).as_mut_ptr() as *const core::ffi::c_void,
                                                                            ::core::mem::size_of::<[u8; 7]>() as usize,
                                                                        );
                                                                    }
                                                                    i_2 += 1;
                                                                }
                                                                if (*c).n_fc == 1 as u32 {
                                                                    res = dav1d_decode_frame(f);
                                                                    if res < 0 {
                                                                        dav1d_thread_picture_unref(
                                                                            &raw mut (*c).out,
                                                                        );
                                                                        let mut i_3: i32 = 0;
                                                                        while i_3 < 8 {
                                                                            if refresh_frame_flags
                                                                                & (1 << i_3) as u32
                                                                                != 0
                                                                            {
                                                                                if !((*c).refs
                                                                                    [i_3 as usize]
                                                                                    .p
                                                                                    .p
                                                                                    .frame_hdr)
                                                                                    .is_null()
                                                                                {
                                                                                    dav1d_thread_picture_unref(
                                                                                        &raw mut (*((*c).refs).as_mut_ptr().offset(i_3 as isize)).p,
                                                                                    );
                                                                                }
                                                                                dav1d_cdf_thread_unref(
                                                                                    &raw mut *((*c).cdf).as_mut_ptr().offset(i_3 as isize),
                                                                                );
                                                                                dav1d_ref_dec(
                                                                                    &raw mut (*((*c).refs).as_mut_ptr().offset(i_3 as isize)).segmap,
                                                                                );
                                                                                dav1d_ref_dec(
                                                                                    &raw mut (*((*c).refs).as_mut_ptr().offset(i_3 as isize)).refmvs,
                                                                                );
                                                                            }
                                                                            i_3 += 1;
                                                                        }
                                                                        current_block = 25;
                                                                    } else {
                                                                        current_block = 33;
                                                                    }
                                                                } else {
                                                                    dav1d_task_frame_init(f);
                                                                    pthread_mutex_unlock(
                                                                        &raw mut (*c)
                                                                            .task_thread
                                                                            .lock,
                                                                    );
                                                                    current_block = 33;
                                                                }
                                                                match current_block {
                                                                    25 => {}
                                                                    _ => return 0,
                                                                }
                                                            }
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        _ => {}
    }
    *&raw mut (*f).task_thread.error = 1;
    dav1d_cdf_thread_unref(&raw mut (*f).in_cdf);
    if (*(*f).frame_hdr).refresh_context != 0 {
        dav1d_cdf_thread_unref(&raw mut (*f).out_cdf);
    }
    let mut i_4: i32 = 0;
    while i_4 < 7 {
        if !((*f).refp[i_4 as usize].p.frame_hdr).is_null() {
            dav1d_thread_picture_unref(&raw mut *((*f).refp).as_mut_ptr().offset(i_4 as isize));
        }
        dav1d_ref_dec(&raw mut *((*f).ref_mvs_ref).as_mut_ptr().offset(i_4 as isize));
        i_4 += 1;
    }
    if (*c).n_fc == 1 as u32 {
        dav1d_thread_picture_unref(&raw mut (*c).out);
    } else {
        dav1d_thread_picture_unref(out_delayed);
    }
    dav1d_picture_unref_internal(&raw mut (*f).cur);
    dav1d_thread_picture_unref(&raw mut (*f).sr_cur);
    dav1d_ref_dec(&raw mut (*f).mvs_ref);
    dav1d_ref_dec(&raw mut (*f).seq_hdr_ref);
    dav1d_ref_dec(&raw mut (*f).frame_hdr_ref);
    dav1d_data_props_copy(&raw mut (*c).cached_error_props, &raw mut (*c).in_0.m);
    let mut i_5: i32 = 0;
    while i_5 < (*f).n_tile_data {
        dav1d_data_unref_internal(&raw mut (*((*f).tile).offset(i_5 as isize)).data);
        i_5 += 1;
    }
    (*f).n_tile_data = 0;
    if (*c).n_fc > 1 as u32 {
        pthread_mutex_unlock(&raw mut (*c).task_thread.lock);
    }
    return res;
}
