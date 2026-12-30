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

// Ported from upstream/aom/av1/encoder/reconinter_enc.c.

use crate::aom::aom_codec::aom_internal_error;
use crate::aom_dsp::aom_convolve::{
    aom_convolve8_horiz_c, aom_convolve8_vert_c, aom_convolve_copy_c, aom_highbd_convolve8_horiz_c,
    aom_highbd_convolve8_vert_c, aom_highbd_convolve_copy_c,
};
use crate::aom_dsp::blend_a64_mask::{aom_blend_a64_mask_c, aom_highbd_blend_a64_mask_c};
use crate::aom_dsp::variance::{aom_comp_mask_pred_c, aom_highbd_comp_mask_pred_c};
use crate::aom_ports::mem::CONVERT_TO_SHORTPTR;
use crate::av1::common::av1_common_int::{
    av1_num_planes, get_ref_frame_buf, get_ref_scale_factors_const,
};
use crate::av1::common::blockd::{
    get_buf_by_bd, get_plane_block_size, is_cur_buf_hbd, is_global_mv_block, is_interintra_pred,
    is_masked_compound_type, max_neighbor_obmc,
};
use crate::av1::common::common_data::{
    block_size_high, block_size_wide, mi_size_high_log2, mi_size_wide_log2,
};
use crate::av1::common::convolve::{get_conv_params, get_conv_params_no_round};
use crate::av1::common::filter::{
    av1_broadcast_interp_filter, av1_get_interp_filter_subpel_kernel,
};
use crate::av1::common::filter::{av1_interp_4tap, av1_interp_filter_params_list};
use crate::av1::common::obmc::{foreach_overlappable_nb_above, foreach_overlappable_nb_left};
use crate::av1::common::reconinter::{
    av1_build_compound_diffwtd_mask_c, av1_build_compound_diffwtd_mask_highbd_c,
    av1_build_interintra_predictor, av1_build_obmc_inter_prediction,
    av1_dist_wtd_comp_weight_assign, av1_get_compound_type_mask, av1_init_comp_mode,
    av1_init_inter_params, av1_init_warp_params, av1_make_inter_predictor,
    av1_make_masked_inter_predictor, av1_setup_dst_planes, av1_setup_obmc_dst_bufs,
    av1_setup_pre_planes, av1_skip_u4x4_pred_in_obmc, init_interp_filter_params,
    init_subpel_params, is_sub8x8_inter, setup_pred_plane,
};
use crate::av1::common::scale::{av1_is_scaled, av1_is_valid_scale};
use crate::platform::c_assert;
use crate::types::*;

#[forbid(unsafe_code)]
mod core {
    use crate::aom_dsp::aom_dsp_common::clamp;
    use crate::av1::common::blockd::get_plane_block_size;
    use crate::av1::common::common_data::{
        block_size_high, block_size_wide, mi_size_high_log2, mi_size_wide_log2,
    };
    use crate::platform::c_assert;
    use crate::types::*;

    #[inline]
    pub(super) fn default_inter_pred_params() -> InterPredParams {
        InterPredParams {
            mode: TRANSLATION_PRED,
            comp_mode: UNIFORM_SINGLE,
            warp_params: WarpedMotionParams {
                wmmat: [0; 6],
                alpha: 0,
                beta: 0,
                gamma: 0,
                delta: 0,
                wmtype: 0,
                invalid: 0,
            },
            conv_params: ConvolveParams {
                do_average: 0,
                dst: ::core::ptr::null_mut(),
                dst_stride: 0,
                round_0: 0,
                round_1: 0,
                plane: 0,
                is_compound: 0,
                use_dist_wtd_comp_avg: 0,
                fwd_offset: 0,
                bck_offset: 0,
            },
            interp_filter_params: [::core::ptr::null(); 2],
            block_width: 0,
            block_height: 0,
            pix_row: 0,
            pix_col: 0,
            ref_frame_buf: buf_2d {
                buf: ::core::ptr::null_mut(),
                buf0: ::core::ptr::null_mut(),
                width: 0,
                height: 0,
                stride: 0,
            },
            subsampling_x: 0,
            subsampling_y: 0,
            scale_factors: ::core::ptr::null(),
            bit_depth: 0,
            use_hbd_buf: 0,
            mask_comp: INTERINTER_COMPOUND_DATA {
                seg_mask: ::core::ptr::null_mut(),
                wedge_index: 0,
                wedge_sign: 0,
                mask_type: 0,
                type_0: 0,
            },
            sb_type: BLOCK_4X4,
            is_intrabc: 0,
            top: 0,
            left: 0,
        }
    }

    #[derive(Copy, Clone, Debug, PartialEq, Eq)]
    pub(super) enum UpsampledFilterRef {
        Tap4(usize),
        Full(usize),
    }

    #[inline]
    pub(super) fn select_upsampled_filter(subpel_search: i32) -> Option<UpsampledFilterRef> {
        c_assert!(
            subpel_search >= USE_2_TAPS as i32,
            c"subpel_search >= USE_2_TAPS",
            c"upstream/aom/av1/common/filter.h",
            272,
            c"av1_get_filter"
        );
        match subpel_search {
            1 => Some(UpsampledFilterRef::Tap4(BILINEAR as usize)),
            2 => Some(UpsampledFilterRef::Tap4(EIGHTTAP_REGULAR as usize)),
            3 => Some(UpsampledFilterRef::Full(EIGHTTAP_REGULAR as usize)),
            _ => {
                c_assert!(
                    false,
                    c"0",
                    c"upstream/aom/av1/common/filter.h",
                    278,
                    c"av1_get_filter"
                );
                None
            }
        }
    }

    #[inline]
    pub(super) fn subpel_src_offset(pos_x: i32, pos_y: i32, stride: i32) -> isize {
        ((pos_y >> SCALE_SUBPEL_BITS) * stride) as isize + (pos_x >> SCALE_SUBPEL_BITS) as isize
    }

    #[derive(Copy, Clone, Debug, PartialEq, Eq)]
    pub(super) struct Sub8x8Geometry {
        pub b4_w: i32,
        pub b4_h: i32,
        pub b8_w: i32,
        pub b8_h: i32,
        pub row_start: i32,
        pub col_start: i32,
        pub pre_x: i32,
        pub pre_y: i32,
    }

    #[inline]
    pub(super) fn sub8x8_geometry(
        bsize: BLOCK_SIZE,
        ss_x: bool,
        ss_y: bool,
        mi_x: i32,
        mi_y: i32,
    ) -> Sub8x8Geometry {
        let ss_xi = i32::from(ss_x);
        let ss_yi = i32::from(ss_y);
        let bw = i32::from(block_size_wide[bsize as usize]);
        let bh = i32::from(block_size_high[bsize as usize]);
        let b4_w = bw >> ss_xi;
        let b4_h = bh >> ss_yi;
        let plane_bsize = get_plane_block_size(bsize, ss_xi, ss_yi);
        let b8_w = i32::from(block_size_wide[plane_bsize as usize]);
        let b8_h = i32::from(block_size_high[plane_bsize as usize]);
        let row_start = if bh == 4 && ss_y { -1 } else { 0 };
        let col_start = if bw == 4 && ss_x { -1 } else { 0 };
        let pre_x = (mi_x + MI_SIZE * col_start) >> ss_xi;
        let pre_y = (mi_y + MI_SIZE * row_start) >> ss_yi;
        Sub8x8Geometry {
            b4_w,
            b4_h,
            b8_w,
            b8_h,
            row_start,
            col_start,
            pre_x,
            pre_y,
        }
    }

    #[inline]
    pub(super) fn inter_8x8_origin(
        bsize: BLOCK_SIZE,
        ss_x: i32,
        ss_y: i32,
        build_for_obmc: i32,
        mi_x: i32,
        mi_y: i32,
    ) -> (i32, i32) {
        let row_start = if i32::from(block_size_high[bsize as usize]) == 4
            && ss_y != 0
            && build_for_obmc == 0
        {
            -1
        } else {
            0
        };
        let col_start = if i32::from(block_size_wide[bsize as usize]) == 4
            && ss_x != 0
            && build_for_obmc == 0
        {
            -1
        } else {
            0
        };
        let pre_x = (mi_x + MI_SIZE * col_start) >> ss_x;
        let pre_y = (mi_y + MI_SIZE * row_start) >> ss_y;
        (pre_x, pre_y)
    }

    #[inline]
    pub(super) fn obmc_plane_dims(
        bsize: BLOCK_SIZE,
        op_mi_size: u8,
        dir: i32,
        ss_x: i32,
        ss_y: i32,
    ) -> (i32, i32) {
        if dir != 0 {
            let bw = clamp(
                i32::from(block_size_wide[bsize as usize]) >> (ss_x + 1),
                4,
                i32::from(block_size_wide[BLOCK_64X64 as usize]) >> (ss_x + 1),
            );
            let bh = (i32::from(op_mi_size) << MI_SIZE_LOG2) >> ss_y;
            (bw, bh)
        } else {
            let bw = (i32::from(op_mi_size) * MI_SIZE) >> ss_x;
            let bh = clamp(
                i32::from(block_size_high[bsize as usize]) >> (ss_y + 1),
                4,
                i32::from(block_size_high[BLOCK_64X64 as usize]) >> (ss_y + 1),
            );
            (bw, bh)
        }
    }

    #[inline]
    pub(super) fn obmc_ref_bsize(bsize: BLOCK_SIZE) -> BLOCK_SIZE {
        if (BLOCK_8X8 as i32) > (bsize as i32) {
            BLOCK_8X8
        } else {
            bsize
        }
    }

    #[inline]
    pub(super) fn masked_compound_params(sb_type: BLOCK_SIZE, w: i32, h: i32) -> (i32, i32, u32) {
        let subh = i32::from((2 << mi_size_high_log2[sb_type as usize]) == h);
        let subw = i32::from((2 << mi_size_wide_log2[sb_type as usize]) == w);
        let mask_stride = u32::from(block_size_wide[sb_type as usize]);
        (subw, subh, mask_stride)
    }

    #[derive(Copy, Clone, Debug, PartialEq, Eq)]
    pub(super) enum UpsampledPlan {
        Copy,
        Horiz {
            subpel_x: i32,
        },
        Vert {
            subpel_y: i32,
        },
        Both {
            subpel_x: i32,
            subpel_y: i32,
            intermediate_height: i32,
            tap_offset: i32,
        },
    }

    #[inline]
    pub(super) fn plan_upsampled_pred(
        subpel_x_q3: i32,
        subpel_y_q3: i32,
        height: i32,
        taps: u16,
        line_no: u32,
        fn_name: &'static ::core::ffi::CStr,
    ) -> UpsampledPlan {
        if subpel_x_q3 == 0 && subpel_y_q3 == 0 {
            UpsampledPlan::Copy
        } else if subpel_y_q3 == 0 {
            UpsampledPlan::Horiz {
                subpel_x: subpel_x_q3 << 1,
            }
        } else if subpel_x_q3 == 0 {
            UpsampledPlan::Vert {
                subpel_y: subpel_y_q3 << 1,
            }
        } else {
            let intermediate_height = (((height - 1) * 8 + subpel_y_q3) >> 3) + i32::from(taps);
            c_assert!(
                intermediate_height <= (1 << 7) * 2 + 16 + 16,
                c"intermediate_height <= (MAX_SB_SIZE * 2 + 16) + 16",
                c"upstream/aom/av1/encoder/reconinter_enc.c",
                line_no,
                fn_name
            );
            UpsampledPlan::Both {
                subpel_x: subpel_x_q3 << 1,
                subpel_y: subpel_y_q3 << 1,
                intermediate_height,
                tap_offset: (i32::from(taps) >> 1) - 1,
            }
        }
    }

    #[inline]
    pub(super) fn avg_pred_u8(comp_pred: &mut [u8], pred: &[u8]) {
        for (dst, &src) in comp_pred.iter_mut().zip(pred.iter()) {
            *dst = ((i32::from(*dst) + i32::from(src) + 1) >> 1) as u8;
        }
    }

    #[inline]
    pub(super) fn avg_pred_u16(comp_pred: &mut [u16], pred: &[u16]) {
        for (dst, &src) in comp_pred.iter_mut().zip(pred.iter()) {
            *dst = ((i32::from(src) + i32::from(*dst) + 1) >> 1) as u16;
        }
    }
}

#[inline]
fn convert_to_byteptr(p: *const u16) -> *mut u8 {
    ((p as usize) >> 1) as *mut u8
}

// SAFETY: `av1_interp_4tap` and `av1_interp_filter_params_list` are read-only
// constant filter tables initialized at startup; `idx` is a valid `InterpFilter`.
#[inline]
unsafe fn resolve_upsampled_filter(subpel_search: i32) -> *const InterpFilterParams {
    match core::select_upsampled_filter(subpel_search) {
        Some(core::UpsampledFilterRef::Tap4(idx)) => (&raw const av1_interp_4tap)
            .cast::<InterpFilterParams>()
            .add(idx),
        Some(core::UpsampledFilterRef::Full(idx)) => (&raw const av1_interp_filter_params_list)
            .cast::<InterpFilterParams>()
            .add(idx),
        None => ::core::ptr::null(),
    }
}

// SAFETY: caller guarantees `src_mv` is valid and `inter_pred_params` has an
// initialized `ref_frame_buf` whose backing plane covers the clamped subpel
// position. `pre`, `subpel_params`, and `src_stride` must be valid for writes.
#[inline]
unsafe fn enc_calc_subpel_params(
    src_mv: *const MV,
    inter_pred_params: *mut InterPredParams,
    pre: *mut *mut u8,
    subpel_params: *mut SubpelParams,
    src_stride: *mut i32,
) {
    let pre_buf = &raw const (*inter_pred_params).ref_frame_buf;
    let width = *(&raw const (*pre_buf).width);
    let height = *(&raw const (*pre_buf).height);
    let stride = *(&raw const (*pre_buf).stride);
    let buf0 = *(&raw const (*pre_buf).buf0);
    init_subpel_params(src_mv, inter_pred_params, subpel_params, width, height);
    let off = core::subpel_src_offset(
        *(&raw const (*subpel_params).pos_x),
        *(&raw const (*subpel_params).pos_y),
        stride,
    );
    *pre = buf0.offset(off);
    *src_stride = stride;
}

// SAFETY: caller guarantees `dst` has room for `inter_pred_params`'s block
// dimensions at `dst_stride`, `src_mv` is valid, and `inter_pred_params` is
// initialized with a valid reference buffer.
pub unsafe extern "C-unwind" fn av1_enc_build_one_inter_predictor(
    dst: *mut u8,
    dst_stride: i32,
    src_mv: *const MV,
    inter_pred_params: *mut InterPredParams,
) {
    let mut subpel_params = SubpelParams {
        xs: 0,
        ys: 0,
        subpel_x: 0,
        subpel_y: 0,
        pos_x: 0,
        pos_y: 0,
    };
    let mut src: *mut u8 = ::core::ptr::null_mut();
    let mut src_stride: i32 = 0;
    enc_calc_subpel_params(
        src_mv,
        inter_pred_params,
        &raw mut src,
        &raw mut subpel_params,
        &raw mut src_stride,
    );
    let comp_mode = *(&raw const (*inter_pred_params).comp_mode);
    if comp_mode == UNIFORM_SINGLE || comp_mode == UNIFORM_COMP {
        av1_make_inter_predictor(
            src,
            src_stride,
            dst,
            dst_stride,
            inter_pred_params,
            &raw const subpel_params,
        );
    } else {
        av1_make_masked_inter_predictor(
            src,
            src_stride,
            dst,
            dst_stride,
            inter_pred_params,
            &raw const subpel_params,
        );
    }
}

// SAFETY: caller guarantees `cm`, `xd`, and `mi` are valid for sub-8x8 chroma
// inter prediction on `plane` (1 or 2).
unsafe fn build_inter_predictors_sub8x8(
    cm: *const AV1_COMMON,
    xd: *mut MACROBLOCKD,
    plane: i32,
    mi: *const MB_MODE_INFO,
    mi_x: i32,
    mi_y: i32,
) {
    let bsize = *(&raw const (*mi).bsize);
    let pd = &raw mut (*xd).plane[plane as usize];
    let ss_x = *(&raw const (*pd).subsampling_x) != 0;
    let ss_y = *(&raw const (*pd).subsampling_y) != 0;
    let is_compound = i32::from(i32::from(*(&raw const (*mi).ref_frame[1])) > INTRA_FRAME);
    let is_intrabc = i32::from((*mi).use_intrabc());
    c_assert!(
        is_compound == 0,
        c"!is_compound",
        c"upstream/aom/av1/common/reconinter_template.inc",
        108,
        c"build_inter_predictors_sub8x8"
    );
    c_assert!(
        is_intrabc == 0,
        c"!is_intrabc_block(mi)",
        c"upstream/aom/av1/common/reconinter_template.inc",
        109,
        c"build_inter_predictors_sub8x8"
    );
    let geom = core::sub8x8_geometry(bsize, ss_x, ss_y, mi_x, mi_y);
    let mi_grid = *(&raw const (*xd).mi);
    let mi_stride = *(&raw const (*xd).mi_stride);
    let dst_base = *(&raw const (*pd).dst.buf);
    let dst_stride = *(&raw const (*pd).dst.stride);
    let pd_ss_x = *(&raw const (*pd).subsampling_x);
    let pd_ss_y = *(&raw const (*pd).subsampling_y);
    let bd = *(&raw const (*xd).bd);
    let cur_hbd = is_cur_buf_hbd(xd);

    let mut row = geom.row_start;
    let mut y = 0;
    while y < geom.b8_h {
        let mut col = geom.col_start;
        let mut x = 0;
        while x < geom.b8_w {
            let this_mbmi = *mi_grid.offset((row * mi_stride + col) as isize);
            let dst = dst_base.offset((dst_stride * y + x) as isize);
            let ref_frame = *(&raw const (*this_mbmi).ref_frame[0]);
            let ref_buf = get_ref_frame_buf(cm, ref_frame);
            let sf = get_ref_scale_factors_const(cm, ref_frame);
            let pre_buf = buf_2d {
                buf: ::core::ptr::null_mut(),
                buf0: if plane == 1 {
                    *(&raw const (*ref_buf).buf.c2rust_unnamed_4.c2rust_unnamed.u_buffer)
                } else {
                    *(&raw const (*ref_buf).buf.c2rust_unnamed_4.c2rust_unnamed.v_buffer)
                },
                width: *(&raw const (*ref_buf).buf.c2rust_unnamed_1.c2rust_unnamed.uv_crop_width),
                height: *(&raw const (*ref_buf)
                    .buf
                    .c2rust_unnamed_2
                    .c2rust_unnamed
                    .uv_crop_height),
                stride: *(&raw const (*ref_buf).buf.c2rust_unnamed_3.c2rust_unnamed.uv_stride),
            };
            let mv = (*(&raw const (*this_mbmi).mv[0])).as_mv;
            let mut inter_pred_params = core::default_inter_pred_params();
            av1_init_inter_params(
                &raw mut inter_pred_params,
                geom.b4_w,
                geom.b4_h,
                geom.pre_y + y,
                geom.pre_x + x,
                pd_ss_x,
                pd_ss_y,
                bd,
                cur_hbd,
                is_intrabc,
                sf,
                &pre_buf,
                *(&raw const (*this_mbmi).interp_filters),
            );
            inter_pred_params.conv_params =
                get_conv_params_no_round(0, plane, ::core::ptr::null_mut(), 0, is_compound, bd);
            av1_enc_build_one_inter_predictor(dst, dst_stride, &mv, &raw mut inter_pred_params);
            col += 1;
            x += geom.b4_w;
        }
        row += 1;
        y += geom.b4_h;
    }
}

// SAFETY: caller guarantees `cm`, `xd`, and `mi` are valid for inter prediction
// on `plane` with block size `bw x bh`.
#[allow(clippy::too_many_arguments)]
unsafe fn build_inter_predictors_8x8_and_bigger(
    cm: *const AV1_COMMON,
    xd: *mut MACROBLOCKD,
    plane: i32,
    mi: *const MB_MODE_INFO,
    build_for_obmc: i32,
    bw: i32,
    bh: i32,
    mi_x: i32,
    mi_y: i32,
) {
    let ref_frames = *(&raw const (*mi).ref_frame);
    let is_compound = i32::from(i32::from(ref_frames[1]) > INTRA_FRAME);
    let is_intrabc = i32::from((*mi).use_intrabc());
    c_assert!(
        is_intrabc == 0 || is_compound == 0,
        c"IMPLIES(is_intrabc, !is_compound)",
        c"upstream/aom/av1/common/reconinter_template.inc",
        175,
        c"build_inter_predictors_8x8_and_bigger"
    );
    let pd = &raw mut (*xd).plane[plane as usize];
    let dst_buf = &raw mut (*pd).dst;
    let dst = *(&raw const (*dst_buf).buf);
    let dst_stride = *(&raw const (*dst_buf).stride);
    let global_motion = *(&raw const (*xd).global_motion);
    let mut is_global = [0_i32; 2];
    for ref_0 in 0..(1 + is_compound) as usize {
        let wm = global_motion.offset(ref_frames[ref_0] as isize);
        is_global[ref_0] = is_global_mv_block(mi, *(&raw const (*wm).wmtype));
    }

    let bsize = *(&raw const (*mi).bsize);
    let ss_x = *(&raw const (*pd).subsampling_x);
    let ss_y = *(&raw const (*pd).subsampling_y);
    let (pre_x, pre_y) = core::inter_8x8_origin(bsize, ss_x, ss_y, build_for_obmc, mi_x, mi_y);
    let bd = *(&raw const (*xd).bd);
    let cur_hbd = is_cur_buf_hbd(xd);
    let tmp_conv_dst = *(&raw const (*xd).tmp_conv_dst);
    let interp_filters = *(&raw const (*mi).interp_filters);
    let local_warp_allowed = i32::from(*(&raw const (*mi).motion_mode) == WARPED_CAUSAL as u8);
    let comp_data = *(&raw const (*mi).interinter_comp);
    let is_masked = is_masked_compound_type(comp_data.type_0) != 0;

    for ref_1 in 0..(1 + is_compound) {
        let sf = if is_intrabc != 0 {
            &raw const (*cm).sf_identity
        } else {
            *(&raw const (*xd).block_ref_scale_factors[ref_1 as usize])
        };
        let pre_buf: *const buf_2d = if is_intrabc != 0 {
            dst_buf
        } else {
            &raw const (*pd).pre[ref_1 as usize]
        };
        let mv = (*(&raw const (*mi).mv[ref_1 as usize])).as_mv;
        let warp_types = WarpTypesAllowed {
            global_warp_allowed: is_global[ref_1 as usize],
            local_warp_allowed,
        };
        let mut inter_pred_params = core::default_inter_pred_params();
        av1_init_inter_params(
            &raw mut inter_pred_params,
            bw,
            bh,
            pre_y,
            pre_x,
            ss_x,
            ss_y,
            bd,
            cur_hbd,
            is_intrabc,
            sf,
            pre_buf,
            interp_filters,
        );
        if is_compound != 0 {
            av1_init_comp_mode(&raw mut inter_pred_params);
        }
        inter_pred_params.conv_params =
            get_conv_params_no_round(ref_1, plane, tmp_conv_dst, MAX_SB_SIZE, is_compound, bd);
        av1_dist_wtd_comp_weight_assign(
            cm,
            mi,
            &raw mut inter_pred_params.conv_params.fwd_offset,
            &raw mut inter_pred_params.conv_params.bck_offset,
            &raw mut inter_pred_params.conv_params.use_dist_wtd_comp_avg,
            is_compound,
        );
        if build_for_obmc == 0 {
            av1_init_warp_params(&raw mut inter_pred_params, &warp_types, ref_1, xd, mi);
        }
        if is_masked {
            inter_pred_params.sb_type = bsize;
            inter_pred_params.mask_comp = comp_data;
            if ref_1 == 1 {
                inter_pred_params.conv_params.do_average = 0;
                inter_pred_params.comp_mode = MASK_COMP;
            }
            inter_pred_params.mask_comp.seg_mask = *(&raw const (*xd).seg_mask);
        }
        av1_enc_build_one_inter_predictor(dst, dst_stride, &mv, &raw mut inter_pred_params);
    }
}

// SAFETY: caller guarantees `xd` has valid luma plane destination, reference
// plane `pre[0]`, `block_ref_scale_factors[0]`, `mi[0]`, and `tmp_conv_dst`.
pub unsafe extern "C-unwind" fn av1_enc_build_inter_predictor_y(
    xd: *mut MACROBLOCKD,
    mi_row: i32,
    mi_col: i32,
) {
    let mi_x = mi_col * MI_SIZE;
    let mi_y = mi_row * MI_SIZE;
    let pd = &raw mut (*xd).plane[AOM_PLANE_Y as usize];
    let mbmi = *(*(&raw const (*xd).mi));
    let mut inter_pred_params = core::default_inter_pred_params();
    let dst = *(&raw const (*pd).dst.buf);
    let dst_stride = *(&raw const (*pd).dst.stride);
    let mv = (*(&raw const (*mbmi).mv[0])).as_mv;
    let sf = *(&raw const (*xd).block_ref_scale_factors[0]);
    let bd = *(&raw const (*xd).bd);
    av1_init_inter_params(
        &raw mut inter_pred_params,
        i32::from(*(&raw const (*pd).width)),
        i32::from(*(&raw const (*pd).height)),
        mi_y,
        mi_x,
        *(&raw const (*pd).subsampling_x),
        *(&raw const (*pd).subsampling_y),
        bd,
        is_cur_buf_hbd(xd),
        0,
        sf,
        &raw const (*pd).pre[0],
        *(&raw const (*mbmi).interp_filters),
    );
    inter_pred_params.conv_params = get_conv_params_no_round(
        0,
        AOM_PLANE_Y,
        *(&raw const (*xd).tmp_conv_dst),
        MAX_SB_SIZE,
        0,
        bd,
    );
    inter_pred_params.conv_params.use_dist_wtd_comp_avg = 0;
    av1_enc_build_one_inter_predictor(dst, dst_stride, &mv, &raw mut inter_pred_params);
}

// SAFETY: caller guarantees `xd`, `inter_pred_params`, and `subpel_params` are
// valid and `xd->plane[0].pre[0]` covers the subpel position in `subpel_params`.
pub unsafe extern "C-unwind" fn av1_enc_build_inter_predictor_y_nonrd(
    xd: *mut MACROBLOCKD,
    inter_pred_params: *mut InterPredParams,
    subpel_params: *const SubpelParams,
) {
    let pd = &raw const (*xd).plane[AOM_PLANE_Y as usize];
    let mbmi = *(*(&raw const (*xd).mi));
    let pre_buf = *(&raw const (*pd).pre[0]);
    let off = core::subpel_src_offset(
        *(&raw const (*subpel_params).pos_x),
        *(&raw const (*subpel_params).pos_y),
        pre_buf.stride,
    );
    let src = pre_buf.buf0.offset(off);
    let dst = *(&raw const (*pd).dst.buf);
    let dst_stride = *(&raw const (*pd).dst.stride);
    *(&raw mut (*inter_pred_params).ref_frame_buf) = pre_buf;
    let filters = (*(&raw const (*mbmi).interp_filters)).as_filters;
    init_interp_filter_params(
        (&raw mut (*inter_pred_params).interp_filter_params).cast::<*const InterpFilterParams>(),
        &filters,
        i32::from(*(&raw const (*pd).width)),
        i32::from(*(&raw const (*pd).height)),
        0,
    );
    av1_make_inter_predictor(
        src,
        pre_buf.stride,
        dst,
        dst_stride,
        inter_pred_params,
        subpel_params,
    );
}

// SAFETY: caller guarantees `cm` and `xd` are valid for inter prediction over
// `plane_from..=plane_to` and `ctx`, if non-null, is a valid `BUFFER_SET`.
pub unsafe extern "C-unwind" fn av1_enc_build_inter_predictor(
    cm: *const AV1_COMMON,
    xd: *mut MACROBLOCKD,
    mi_row: i32,
    mi_col: i32,
    mut ctx: *const BUFFER_SET,
    bsize: BLOCK_SIZE,
    plane_from: i32,
    plane_to: i32,
) {
    let mi_x = mi_col * MI_SIZE;
    let mi_y = mi_row * MI_SIZE;
    for plane in plane_from..=plane_to {
        if plane != 0 && !*(&raw const (*xd).is_chroma_ref) {
            break;
        }
        let mbmi = *(*(&raw const (*xd).mi));
        let bw = i32::from(*(&raw const (*xd).plane[plane as usize].width));
        let bh = i32::from(*(&raw const (*xd).plane[plane as usize].height));
        let mbmi_bsize = *(&raw const (*mbmi).bsize);
        let is_intrabc = i32::from((*mbmi).use_intrabc());
        if is_sub8x8_inter(xd, plane, mbmi_bsize, is_intrabc, 0) {
            c_assert!(
                bw < 8 || bh < 8,
                c"bw < 8 || bh < 8",
                c"upstream/aom/av1/common/reconinter_template.inc",
                263,
                c"build_inter_predictors"
            );
            build_inter_predictors_sub8x8(cm, xd, plane, mbmi, mi_x, mi_y);
        } else {
            build_inter_predictors_8x8_and_bigger(cm, xd, plane, mbmi, 0, bw, bh, mi_x, mi_y);
        }
        if is_interintra_pred(mbmi) != 0 {
            let default_ctx = BUFFER_SET {
                plane: [
                    *(&raw const (*xd).plane[0].dst.buf),
                    *(&raw const (*xd).plane[1].dst.buf),
                    *(&raw const (*xd).plane[2].dst.buf),
                ],
                stride: [
                    *(&raw const (*xd).plane[0].dst.stride),
                    *(&raw const (*xd).plane[1].dst.stride),
                    *(&raw const (*xd).plane[2].dst.stride),
                ],
            };
            if ctx.is_null() {
                ctx = &default_ctx;
            }
            av1_build_interintra_predictor(
                cm,
                xd,
                *(&raw const (*xd).plane[plane as usize].dst.buf),
                *(&raw const (*xd).plane[plane as usize].dst.stride),
                ctx,
                plane,
                bsize,
            );
        }
    }
}

// SAFETY: callback invoked by `foreach_overlappable_nb_above` /
// `foreach_overlappable_nb_left` with a valid `xd`, neighbor `above_mbmi`, and
// `fun_ctxt` pointing to a live `build_prediction_ctxt`.
unsafe extern "C-unwind" fn build_obmc_prediction(
    xd: *mut MACROBLOCKD,
    rel_mi_row: i32,
    rel_mi_col: i32,
    op_mi_size: u8,
    dir: i32,
    above_mbmi: *mut MB_MODE_INFO,
    fun_ctxt: *mut ::core::ffi::c_void,
    num_planes: i32,
) {
    let ctxt = fun_ctxt.cast::<build_prediction_ctxt>();
    let ref_bsize = core::obmc_ref_bsize(*(&raw const (*above_mbmi).bsize));
    let ref_mi_row = *(&raw const (*xd).mi_row) + rel_mi_row;
    let ref_mi_col = *(&raw const (*xd).mi_col) + rel_mi_col;
    let tmp_buf = *(&raw const (*ctxt).tmp_buf);
    let tmp_width = *(&raw const (*ctxt).tmp_width);
    let tmp_height = *(&raw const (*ctxt).tmp_height);
    let tmp_stride = *(&raw const (*ctxt).tmp_stride);
    for plane in 0..num_planes {
        let pd = &raw mut (*xd).plane[plane as usize];
        setup_pred_plane(
            &raw mut (*pd).dst,
            ref_bsize,
            *tmp_buf.offset(plane as isize),
            *tmp_width.offset(plane as isize),
            *tmp_height.offset(plane as isize),
            *tmp_stride.offset(plane as isize),
            rel_mi_row,
            rel_mi_col,
            ::core::ptr::null(),
            *(&raw const (*pd).subsampling_x),
            *(&raw const (*pd).subsampling_y),
        );
    }
    let cm = *(&raw const (*ctxt).cm);
    let frame = *(&raw const (*above_mbmi).ref_frame[0]);
    let ref_buf = get_ref_frame_buf(cm, frame);
    let sf = get_ref_scale_factors_const(cm, frame);
    *(&raw mut (*xd).block_ref_scale_factors[0]) = sf;
    if av1_is_valid_scale(sf) == 0 {
        aom_internal_error(
            *(&raw const (*xd).error_info),
            AOM_CODEC_UNSUP_BITSTREAM,
            c"Reference frame has invalid dimensions".as_ptr(),
        );
    }
    av1_setup_pre_planes(
        xd,
        0,
        &raw const (*ref_buf).buf,
        ref_mi_row,
        ref_mi_col,
        sf,
        num_planes,
    );

    let mi_x = ref_mi_col << MI_SIZE_LOG2;
    let mi_y = ref_mi_row << MI_SIZE_LOG2;
    let bsize = *(&raw const (**(*(&raw const (*xd).mi))).bsize);
    let bd = *(&raw const (*xd).bd);
    let cur_hbd = is_cur_buf_hbd(xd);
    let mv = (*(&raw const (*above_mbmi).mv[0])).as_mv;
    let interp_filters = *(&raw const (*above_mbmi).interp_filters);
    let mut inter_pred_params = core::default_inter_pred_params();
    for j in 0..num_planes {
        let pd = &raw const (*xd).plane[j as usize];
        let ss_x = *(&raw const (*pd).subsampling_x);
        let ss_y = *(&raw const (*pd).subsampling_y);
        let (bw, bh) = core::obmc_plane_dims(bsize, op_mi_size, dir, ss_x, ss_y);
        if av1_skip_u4x4_pred_in_obmc(bsize, pd, dir) == 0 {
            av1_init_inter_params(
                &raw mut inter_pred_params,
                bw,
                bh,
                mi_y >> ss_y,
                mi_x >> ss_x,
                ss_x,
                ss_y,
                bd,
                cur_hbd,
                0,
                *(&raw const (*xd).block_ref_scale_factors[0]),
                &raw const (*pd).pre[0],
                interp_filters,
            );
            inter_pred_params.conv_params = get_conv_params(0, j, bd);
            av1_enc_build_one_inter_predictor(
                *(&raw const (*pd).dst.buf),
                *(&raw const (*pd).dst.stride),
                &mv,
                &raw mut inter_pred_params,
            );
        }
    }
}

// SAFETY: caller guarantees `cm`, `xd`, and the per-plane `tmp_*` arrays (at
// least `av1_num_planes(cm)` entries) are valid for OBMC above-neighbor prediction.
pub unsafe extern "C-unwind" fn av1_build_prediction_by_above_preds(
    cm: *const AV1_COMMON,
    xd: *mut MACROBLOCKD,
    tmp_buf: *mut *mut u8,
    tmp_width: *mut i32,
    tmp_height: *mut i32,
    tmp_stride: *mut i32,
) {
    if !*(&raw const (*xd).up_available) {
        return;
    }
    let mut ctxt = build_prediction_ctxt {
        cm,
        tmp_buf,
        tmp_width,
        tmp_height,
        tmp_stride,
        mb_to_far_edge: *(&raw const (*xd).mb_to_right_edge),
        dcb: ::core::ptr::null_mut(),
    };
    let bsize = *(&raw const (**(*(&raw const (*xd).mi))).bsize);
    foreach_overlappable_nb_above(
        cm,
        xd,
        max_neighbor_obmc[mi_size_wide_log2[bsize as usize] as usize],
        Some(build_obmc_prediction),
        (&raw mut ctxt).cast::<::core::ffi::c_void>(),
    );
}

// SAFETY: caller guarantees `cm`, `xd`, and the per-plane `tmp_*` arrays (at
// least `av1_num_planes(cm)` entries) are valid for OBMC left-neighbor prediction.
pub unsafe extern "C-unwind" fn av1_build_prediction_by_left_preds(
    cm: *const AV1_COMMON,
    xd: *mut MACROBLOCKD,
    tmp_buf: *mut *mut u8,
    tmp_width: *mut i32,
    tmp_height: *mut i32,
    tmp_stride: *mut i32,
) {
    if !*(&raw const (*xd).left_available) {
        return;
    }
    let mut ctxt = build_prediction_ctxt {
        cm,
        tmp_buf,
        tmp_width,
        tmp_height,
        tmp_stride,
        mb_to_far_edge: *(&raw const (*xd).mb_to_bottom_edge),
        dcb: ::core::ptr::null_mut(),
    };
    let bsize = *(&raw const (**(*(&raw const (*xd).mi))).bsize);
    foreach_overlappable_nb_left(
        cm,
        xd,
        max_neighbor_obmc[mi_size_high_log2[bsize as usize] as usize],
        Some(build_obmc_prediction),
        (&raw mut ctxt).cast::<::core::ffi::c_void>(),
    );
}

// SAFETY: caller guarantees `cm` and `xd` are valid encoder contexts with
// initialized OBMC scratch buffers and `cm->cur_frame`.
pub unsafe extern "C-unwind" fn av1_build_obmc_inter_predictors_sb(
    cm: *const AV1_COMMON,
    xd: *mut MACROBLOCKD,
) {
    let num_planes = av1_num_planes(cm);
    let mut dst_buf1 = [::core::ptr::null_mut::<u8>(); 3];
    let mut dst_buf2 = [::core::ptr::null_mut::<u8>(); 3];
    let mut dst_stride1 = [MAX_SB_SIZE; 3];
    let mut dst_stride2 = [MAX_SB_SIZE; 3];
    let mut dst_width1 = [MAX_SB_SIZE; 3];
    let mut dst_width2 = [MAX_SB_SIZE; 3];
    let mut dst_height1 = [MAX_SB_SIZE; 3];
    let mut dst_height2 = [MAX_SB_SIZE; 3];
    av1_setup_obmc_dst_bufs(xd, dst_buf1.as_mut_ptr(), dst_buf2.as_mut_ptr());
    let mi_row = *(&raw const (*xd).mi_row);
    let mi_col = *(&raw const (*xd).mi_col);
    av1_build_prediction_by_above_preds(
        cm,
        xd,
        dst_buf1.as_mut_ptr(),
        dst_width1.as_mut_ptr(),
        dst_height1.as_mut_ptr(),
        dst_stride1.as_mut_ptr(),
    );
    av1_build_prediction_by_left_preds(
        cm,
        xd,
        dst_buf2.as_mut_ptr(),
        dst_width2.as_mut_ptr(),
        dst_height2.as_mut_ptr(),
        dst_stride2.as_mut_ptr(),
    );
    let bsize = *(&raw const (**(*(&raw const (*xd).mi))).bsize);
    let cur_frame = *(&raw const (*cm).cur_frame);
    av1_setup_dst_planes(
        (&raw mut (*xd).plane).cast::<macroblockd_plane>(),
        bsize,
        &raw const (*cur_frame).buf,
        mi_row,
        mi_col,
        0,
        num_planes,
    );
    av1_build_obmc_inter_prediction(
        cm,
        xd,
        dst_buf1.as_mut_ptr(),
        dst_stride1.as_mut_ptr(),
        dst_buf2.as_mut_ptr(),
        dst_stride2.as_mut_ptr(),
    );
}

// SAFETY: caller guarantees `xd` is valid and `ext_dst` / `ext_dst_stride` have
// valid destination buffers covering `plane_from..=plane_to` for `bsize`.
pub unsafe extern "C-unwind" fn av1_build_inter_predictors_for_planes_single_buf(
    xd: *mut MACROBLOCKD,
    bsize: BLOCK_SIZE,
    plane_from: i32,
    plane_to: i32,
    ref_0: i32,
    ext_dst: *mut *mut u8,
    ext_dst_stride: *mut i32,
) {
    c_assert!(
        (bsize as i32) < BLOCK_SIZES_ALL as i32,
        c"bsize < BLOCK_SIZES_ALL",
        c"upstream/aom/av1/encoder/reconinter_enc.c",
        274,
        c"av1_build_inter_predictors_for_planes_single_buf"
    );
    let mi = *(*(&raw const (*xd).mi));
    let mi_x = *(&raw const (*xd).mi_col) * MI_SIZE;
    let mi_y = *(&raw const (*xd).mi_row) * MI_SIZE;
    let ref_frame = *(&raw const (*mi).ref_frame[ref_0 as usize]);
    let wm = (*(&raw const (*xd).global_motion)).offset(ref_frame as isize);
    let warp_types = WarpTypesAllowed {
        global_warp_allowed: is_global_mv_block(mi, *(&raw const (*wm).wmtype)),
        local_warp_allowed: i32::from(*(&raw const (*mi).motion_mode) == WARPED_CAUSAL as u8),
    };
    let bd = *(&raw const (*xd).bd);
    let cur_hbd = is_cur_buf_hbd(xd);
    let sf = *(&raw const (*xd).block_ref_scale_factors[ref_0 as usize]);
    let interp_filters = *(&raw const (*mi).interp_filters);
    let mv = (*(&raw const (*mi).mv[ref_0 as usize])).as_mv;

    for plane in plane_from..=plane_to {
        let pd = &raw const (*xd).plane[plane as usize];
        let ss_x = *(&raw const (*pd).subsampling_x);
        let ss_y = *(&raw const (*pd).subsampling_y);
        let plane_bsize = get_plane_block_size(bsize, ss_x, ss_y);
        let bw = i32::from(block_size_wide[plane_bsize as usize]);
        let bh = i32::from(block_size_high[plane_bsize as usize]);
        let mut inter_pred_params = core::default_inter_pred_params();
        av1_init_inter_params(
            &raw mut inter_pred_params,
            bw,
            bh,
            mi_y >> ss_y,
            mi_x >> ss_x,
            ss_x,
            ss_y,
            bd,
            cur_hbd,
            0,
            sf,
            &raw const (*pd).pre[ref_0 as usize],
            interp_filters,
        );
        inter_pred_params.conv_params = get_conv_params(0, plane, bd);
        av1_init_warp_params(&raw mut inter_pred_params, &warp_types, ref_0, xd, mi);
        let dst = get_buf_by_bd(xd, *ext_dst.offset(plane as isize));
        av1_enc_build_one_inter_predictor(
            dst,
            *ext_dst_stride.offset(plane as isize),
            &mv,
            &raw mut inter_pred_params,
        );
    }
}

// SAFETY: caller guarantees `xd` is valid and `ext_dst0`/`ext_dst1` (with their
// strides) cover `plane_from..=plane_to` for `bsize` in the bit-depth convention
// expected by masked-compound vs non-masked paths.
pub unsafe extern "C-unwind" fn av1_build_wedge_inter_predictor_from_buf(
    xd: *mut MACROBLOCKD,
    bsize: BLOCK_SIZE,
    plane_from: i32,
    plane_to: i32,
    ext_dst0: *mut *mut u8,
    ext_dst_stride0: *mut i32,
    ext_dst1: *mut *mut u8,
    ext_dst_stride1: *mut i32,
) {
    c_assert!(
        (bsize as i32) < BLOCK_SIZES_ALL as i32,
        c"bsize < BLOCK_SIZES_ALL",
        c"upstream/aom/av1/encoder/reconinter_enc.c",
        412,
        c"av1_build_wedge_inter_predictor_from_buf"
    );
    let mbmi = *(*(&raw const (*xd).mi));
    let is_compound = i32::from(*(&raw const (*mbmi).ref_frame[1])) > INTRA_FRAME;
    let is_hbd = is_cur_buf_hbd(xd) != 0;
    let bd = *(&raw const (*xd).bd);
    let sb_type = *(&raw const (*mbmi).bsize);

    for plane in plane_from..=plane_to {
        let pd = &raw mut (*xd).plane[plane as usize];
        let plane_bsize = get_plane_block_size(
            bsize,
            *(&raw const (*pd).subsampling_x),
            *(&raw const (*pd).subsampling_y),
        );
        let w = i32::from(block_size_wide[plane_bsize as usize]);
        let h = i32::from(block_size_high[plane_bsize as usize]);
        let dst = *(&raw const (*pd).dst.buf);
        let dst_stride = *(&raw const (*pd).dst.stride);
        let src0 = *ext_dst0.offset(plane as isize);
        let src0_stride = *ext_dst_stride0.offset(plane as isize);
        let src1 = *ext_dst1.offset(plane as isize);
        let src1_stride = *ext_dst_stride1.offset(plane as isize);

        *(&raw mut (*mbmi).interinter_comp.seg_mask) = *(&raw const (*xd).seg_mask);
        let comp_data = &raw const (*mbmi).interinter_comp;
        let comp_type = *(&raw const (*comp_data).type_0);
        if is_compound && is_masked_compound_type(comp_type) != 0 {
            if plane == 0 && u32::from(comp_type) == COMPOUND_DIFFWTD {
                let seg_mask = *(&raw const (*comp_data).seg_mask);
                let mask_type = *(&raw const (*comp_data).mask_type);
                if is_hbd {
                    av1_build_compound_diffwtd_mask_highbd_c(
                        seg_mask,
                        mask_type,
                        convert_to_byteptr(src0.cast::<u16>()),
                        src0_stride,
                        convert_to_byteptr(src1.cast::<u16>()),
                        src1_stride,
                        h,
                        w,
                        bd,
                    );
                } else {
                    av1_build_compound_diffwtd_mask_c(
                        seg_mask,
                        mask_type,
                        src0,
                        src0_stride,
                        src1,
                        src1_stride,
                        h,
                        w,
                    );
                }
            }
            let (subw, subh, mask_stride) = core::masked_compound_params(sb_type, w, h);
            let mask = av1_get_compound_type_mask(comp_data, sb_type);
            if is_hbd {
                aom_highbd_blend_a64_mask_c(
                    dst,
                    dst_stride as u32,
                    convert_to_byteptr(src0.cast::<u16>()),
                    src0_stride as u32,
                    convert_to_byteptr(src1.cast::<u16>()),
                    src1_stride as u32,
                    mask,
                    mask_stride,
                    w,
                    h,
                    subw,
                    subh,
                    bd,
                );
            } else {
                aom_blend_a64_mask_c(
                    dst,
                    dst_stride as u32,
                    src0,
                    src0_stride as u32,
                    src1,
                    src1_stride as u32,
                    mask,
                    mask_stride,
                    w,
                    h,
                    subw,
                    subh,
                );
            }
        } else if is_hbd {
            aom_highbd_convolve_copy_c(
                CONVERT_TO_SHORTPTR(src0),
                src0_stride as isize,
                CONVERT_TO_SHORTPTR(dst),
                dst_stride as isize,
                w,
                h,
            );
        } else {
            aom_convolve_copy_c(src0, src0_stride as isize, dst, dst_stride as isize, w, h);
        }
    }
}

// SAFETY: caller guarantees either `xd` is null or `xd`, `cm`, `mv`, and
// `comp_pred` (at stride `width` for `height` rows) are valid for scaled inter
// prediction.
pub unsafe extern "C-unwind" fn aom_upsampled_pred_scaled(
    xd: *mut MACROBLOCKD,
    cm: *const AV1_COMMON,
    mi_row: i32,
    mi_col: i32,
    mv: *const MV,
    comp_pred: *mut u8,
    width: i32,
    height: i32,
) -> bool {
    if xd.is_null() {
        return false;
    }
    let mi = *(*(&raw const (*xd).mi));
    let is_intrabc = i32::from((*mi).use_intrabc());
    let sf = if is_intrabc != 0 {
        &raw const (*cm).sf_identity
    } else {
        *(&raw const (*xd).block_ref_scale_factors[0])
    };
    if av1_is_scaled(sf) == 0 {
        return false;
    }
    let mi_x = mi_col * MI_SIZE;
    let mi_y = mi_row * MI_SIZE;
    let pd = &raw const (*xd).plane[0];
    let pre_buf = if is_intrabc != 0 {
        &raw const (*pd).dst
    } else {
        &raw const (*pd).pre[0]
    };
    let ss_x = *(&raw const (*pd).subsampling_x);
    let ss_y = *(&raw const (*pd).subsampling_y);
    let bd = *(&raw const (*xd).bd);
    let mut inter_pred_params = core::default_inter_pred_params();
    inter_pred_params.conv_params = get_conv_params(0, 0, bd);
    let filters = av1_broadcast_interp_filter(EIGHTTAP_REGULAR);
    av1_init_inter_params(
        &raw mut inter_pred_params,
        width,
        height,
        mi_y >> ss_y,
        mi_x >> ss_x,
        ss_x,
        ss_y,
        bd,
        is_cur_buf_hbd(xd),
        is_intrabc,
        sf,
        pre_buf,
        filters,
    );
    av1_enc_build_one_inter_predictor(comp_pred, width, mv, &raw mut inter_pred_params);
    true
}

// SAFETY: caller guarantees `ref_0` has sufficient filter padding around
// `width x height` at `ref_stride`, `comp_pred` has room for `width * height`
// (or `intermediate_height * MAX_SB_SIZE` when both subpel offsets are nonzero),
// and if `xd` is non-null, `xd`, `cm`, and `mv` are valid.
pub unsafe extern "C-unwind" fn aom_upsampled_pred_c(
    xd: *mut MACROBLOCKD,
    cm: *const AV1_COMMON,
    mi_row: i32,
    mi_col: i32,
    mv: *const MV,
    comp_pred: *mut u8,
    width: i32,
    height: i32,
    subpel_x_q3: i32,
    subpel_y_q3: i32,
    ref_0: *const u8,
    ref_stride: i32,
    subpel_search: i32,
) {
    if aom_upsampled_pred_scaled(xd, cm, mi_row, mi_col, mv, comp_pred, width, height) {
        return;
    }
    let filter_ptr = resolve_upsampled_filter(subpel_search);
    if filter_ptr.is_null() {
        return;
    }
    let taps = *(&raw const (*filter_ptr).taps);
    match core::plan_upsampled_pred(
        subpel_x_q3,
        subpel_y_q3,
        height,
        taps,
        494,
        c"aom_upsampled_pred_c",
    ) {
        core::UpsampledPlan::Copy => {
            aom_convolve_copy_c(
                ref_0,
                ref_stride as isize,
                comp_pred,
                width as isize,
                width,
                height,
            );
        }
        core::UpsampledPlan::Horiz { subpel_x } => {
            let kernel = av1_get_interp_filter_subpel_kernel(filter_ptr, subpel_x);
            aom_convolve8_horiz_c(
                ref_0,
                ref_stride as isize,
                comp_pred,
                width as isize,
                kernel,
                16,
                ::core::ptr::null(),
                -1,
                width,
                height,
            );
        }
        core::UpsampledPlan::Vert { subpel_y } => {
            let kernel = av1_get_interp_filter_subpel_kernel(filter_ptr, subpel_y);
            aom_convolve8_vert_c(
                ref_0,
                ref_stride as isize,
                comp_pred,
                width as isize,
                ::core::ptr::null(),
                -1,
                kernel,
                16,
                width,
                height,
            );
        }
        core::UpsampledPlan::Both {
            subpel_x,
            subpel_y,
            intermediate_height,
            tap_offset,
        } => {
            let kernel_x = av1_get_interp_filter_subpel_kernel(filter_ptr, subpel_x);
            let kernel_y = av1_get_interp_filter_subpel_kernel(filter_ptr, subpel_y);
            aom_convolve8_horiz_c(
                ref_0.offset(-((ref_stride * tap_offset) as isize)),
                ref_stride as isize,
                comp_pred,
                MAX_SB_SIZE as isize,
                kernel_x,
                16,
                ::core::ptr::null(),
                -1,
                width,
                intermediate_height,
            );
            aom_convolve8_vert_c(
                comp_pred.offset((MAX_SB_SIZE * tap_offset) as isize),
                MAX_SB_SIZE as isize,
                comp_pred,
                width as isize,
                ::core::ptr::null(),
                -1,
                kernel_y,
                16,
                width,
                height,
            );
        }
    }
}

// SAFETY: caller guarantees the preconditions of `aom_upsampled_pred_c`, and
// `pred` points to `width * height` initialized `u8` samples not aliasing `comp_pred`.
pub unsafe extern "C-unwind" fn aom_comp_avg_upsampled_pred_c(
    xd: *mut MACROBLOCKD,
    cm: *const AV1_COMMON,
    mi_row: i32,
    mi_col: i32,
    mv: *const MV,
    comp_pred: *mut u8,
    pred: *const u8,
    width: i32,
    height: i32,
    subpel_x_q3: i32,
    subpel_y_q3: i32,
    ref_0: *const u8,
    ref_stride: i32,
    subpel_search: i32,
) {
    aom_upsampled_pred_c(
        xd,
        cm,
        mi_row,
        mi_col,
        mv,
        comp_pred,
        width,
        height,
        subpel_x_q3,
        subpel_y_q3,
        ref_0,
        ref_stride,
        subpel_search,
    );
    let len = (width * height) as usize;
    if len > 0 {
        let comp_slice = ::core::slice::from_raw_parts_mut(comp_pred, len);
        let pred_slice = ::core::slice::from_raw_parts(pred, len);
        core::avg_pred_u8(comp_slice, pred_slice);
    }
}

// SAFETY: caller guarantees the preconditions of `aom_upsampled_pred_c`, plus
// `pred` covers `width * height` samples and `mask` covers `height` rows of
// `width` weights at `mask_stride`.
pub unsafe extern "C-unwind" fn aom_comp_mask_upsampled_pred(
    xd: *mut MACROBLOCKD,
    cm: *const AV1_COMMON,
    mi_row: i32,
    mi_col: i32,
    mv: *const MV,
    comp_pred: *mut u8,
    pred: *const u8,
    width: i32,
    height: i32,
    subpel_x_q3: i32,
    subpel_y_q3: i32,
    ref_0: *const u8,
    ref_stride: i32,
    mask: *const u8,
    mask_stride: i32,
    invert_mask: i32,
    subpel_search: i32,
) {
    aom_upsampled_pred_c(
        xd,
        cm,
        mi_row,
        mi_col,
        mv,
        comp_pred,
        width,
        height,
        subpel_x_q3,
        subpel_y_q3,
        ref_0,
        ref_stride,
        subpel_search,
    );
    aom_comp_mask_pred_c(
        comp_pred,
        pred,
        width,
        height,
        comp_pred,
        width,
        mask,
        mask_stride,
        invert_mask,
    );
}

// SAFETY: caller guarantees `ref8` and `comp_pred8` are `CONVERT_TO_BYTEPTR`-encoded
// pointers to 16-bit sample buffers with the padding and capacity required by
// `aom_upsampled_pred_c`, and `xd`, `cm`, `mv` are valid when `xd` is non-null.
pub unsafe extern "C-unwind" fn aom_highbd_upsampled_pred_c(
    xd: *mut MACROBLOCKD,
    cm: *const AV1Common,
    mi_row: i32,
    mi_col: i32,
    mv: *const MV,
    comp_pred8: *mut u8,
    width: i32,
    height: i32,
    subpel_x_q3: i32,
    subpel_y_q3: i32,
    ref8: *const u8,
    ref_stride: i32,
    bd: i32,
    subpel_search: i32,
) {
    if aom_upsampled_pred_scaled(xd, cm, mi_row, mi_col, mv, comp_pred8, width, height) {
        return;
    }
    let filter_ptr = resolve_upsampled_filter(subpel_search);
    if filter_ptr.is_null() {
        return;
    }
    let taps = *(&raw const (*filter_ptr).taps);
    match core::plan_upsampled_pred(
        subpel_x_q3,
        subpel_y_q3,
        height,
        taps,
        577,
        c"aom_highbd_upsampled_pred_c",
    ) {
        core::UpsampledPlan::Copy => {
            let ref_0 = CONVERT_TO_SHORTPTR(ref8);
            let comp_pred = CONVERT_TO_SHORTPTR(comp_pred8);
            aom_highbd_convolve_copy_c(
                ref_0,
                ref_stride as isize,
                comp_pred,
                width as isize,
                width,
                height,
            );
        }
        core::UpsampledPlan::Horiz { subpel_x } => {
            let kernel = av1_get_interp_filter_subpel_kernel(filter_ptr, subpel_x);
            aom_highbd_convolve8_horiz_c(
                ref8,
                ref_stride as isize,
                comp_pred8,
                width as isize,
                kernel,
                16,
                ::core::ptr::null(),
                -1,
                width,
                height,
                bd,
            );
        }
        core::UpsampledPlan::Vert { subpel_y } => {
            let kernel = av1_get_interp_filter_subpel_kernel(filter_ptr, subpel_y);
            aom_highbd_convolve8_vert_c(
                ref8,
                ref_stride as isize,
                comp_pred8,
                width as isize,
                ::core::ptr::null(),
                -1,
                kernel,
                16,
                width,
                height,
                bd,
            );
        }
        core::UpsampledPlan::Both {
            subpel_x,
            subpel_y,
            intermediate_height,
            tap_offset,
        } => {
            let temp = CONVERT_TO_SHORTPTR(comp_pred8);
            let ref_1 = CONVERT_TO_SHORTPTR(ref8);
            let kernel_x = av1_get_interp_filter_subpel_kernel(filter_ptr, subpel_x);
            let kernel_y = av1_get_interp_filter_subpel_kernel(filter_ptr, subpel_y);
            aom_highbd_convolve8_horiz_c(
                convert_to_byteptr(ref_1.offset(-((ref_stride * tap_offset) as isize))),
                ref_stride as isize,
                convert_to_byteptr(temp),
                MAX_SB_SIZE as isize,
                kernel_x,
                16,
                ::core::ptr::null(),
                -1,
                width,
                intermediate_height,
                bd,
            );
            aom_highbd_convolve8_vert_c(
                convert_to_byteptr(temp.offset((MAX_SB_SIZE * tap_offset) as isize)),
                MAX_SB_SIZE as isize,
                comp_pred8,
                width as isize,
                ::core::ptr::null(),
                -1,
                kernel_y,
                16,
                width,
                height,
                bd,
            );
        }
    }
}

// SAFETY: caller guarantees the preconditions of `aom_highbd_upsampled_pred_c`,
// and `pred8` is a `CONVERT_TO_BYTEPTR`-encoded pointer to `width * height`
// initialized `u16` samples not aliasing `comp_pred8`.
pub unsafe extern "C-unwind" fn aom_highbd_comp_avg_upsampled_pred_c(
    xd: *mut MACROBLOCKD,
    cm: *const AV1Common,
    mi_row: i32,
    mi_col: i32,
    mv: *const MV,
    comp_pred8: *mut u8,
    pred8: *const u8,
    width: i32,
    height: i32,
    subpel_x_q3: i32,
    subpel_y_q3: i32,
    ref8: *const u8,
    ref_stride: i32,
    bd: i32,
    subpel_search: i32,
) {
    aom_highbd_upsampled_pred_c(
        xd,
        cm,
        mi_row,
        mi_col,
        mv,
        comp_pred8,
        width,
        height,
        subpel_x_q3,
        subpel_y_q3,
        ref8,
        ref_stride,
        bd,
        subpel_search,
    );
    let len = (width * height) as usize;
    if len > 0 {
        let comp_slice = ::core::slice::from_raw_parts_mut(CONVERT_TO_SHORTPTR(comp_pred8), len);
        let pred_slice = ::core::slice::from_raw_parts(CONVERT_TO_SHORTPTR(pred8), len);
        core::avg_pred_u16(comp_slice, pred_slice);
    }
}

// SAFETY: caller guarantees the preconditions of `aom_highbd_upsampled_pred_c`,
// plus `pred8` covers `width * height` `u16` samples (`CONVERT_TO_BYTEPTR`-encoded)
// and `mask` covers `height` rows of `width` weights at `mask_stride`.
pub unsafe extern "C-unwind" fn aom_highbd_comp_mask_upsampled_pred(
    xd: *mut MACROBLOCKD,
    cm: *const AV1Common,
    mi_row: i32,
    mi_col: i32,
    mv: *const MV,
    comp_pred8: *mut u8,
    pred8: *const u8,
    width: i32,
    height: i32,
    subpel_x_q3: i32,
    subpel_y_q3: i32,
    ref8: *const u8,
    ref_stride: i32,
    mask: *const u8,
    mask_stride: i32,
    invert_mask: i32,
    bd: i32,
    subpel_search: i32,
) {
    aom_highbd_upsampled_pred_c(
        xd,
        cm,
        mi_row,
        mi_col,
        mv,
        comp_pred8,
        width,
        height,
        subpel_x_q3,
        subpel_y_q3,
        ref8,
        ref_stride,
        bd,
        subpel_search,
    );
    aom_highbd_comp_mask_pred_c(
        comp_pred8,
        pred8,
        width,
        height,
        comp_pred8,
        width,
        mask,
        mask_stride,
        invert_mask,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sub8x8_and_obmc_geometry_math() {
        let g = core::sub8x8_geometry(BLOCK_4X4, true, true, 16, 12);
        assert_eq!((g.b4_w, g.b4_h, g.b8_w, g.b8_h), (2, 2, 4, 4));
        assert_eq!((g.row_start, g.col_start, g.pre_x, g.pre_y), (-1, -1, 6, 4));

        assert_eq!(core::obmc_plane_dims(BLOCK_16X16, 2, 0, 0, 0), (8, 8));
        assert_eq!(core::obmc_plane_dims(BLOCK_128X128, 4, 1, 0, 0), (32, 16));
        assert_eq!(core::obmc_ref_bsize(BLOCK_4X4), BLOCK_8X8);
        assert_eq!(core::obmc_ref_bsize(BLOCK_16X16), BLOCK_16X16);
    }

    // `aom_dsp::aom_convolve::aom_convolve_copy_c` (outside L7a-1) calls libc `memmove`.
    #[test]
    #[cfg(not(miri))]
    fn upsampled_pred_copy_and_comp_avg_lowbd() {
        let stride = 32usize;
        let mut ref_buf = [0u8; 32 * 32];
        for r in 0..32 {
            for c in 0..32 {
                ref_buf[r * stride + c] = ((r * 7 + c * 3) & 0xff) as u8;
            }
        }
        let mut comp_pred = [0u8; 64];
        let pred = [100u8; 64];
        unsafe {
            aom_comp_avg_upsampled_pred_c(
                ::core::ptr::null_mut(),
                ::core::ptr::null(),
                0,
                0,
                ::core::ptr::null(),
                comp_pred.as_mut_ptr(),
                pred.as_ptr(),
                8,
                8,
                0,
                0,
                ref_buf.as_ptr().add(8 * stride + 8),
                stride as i32,
                USE_8_TAPS as i32,
            );
        }
        for r in 0..8 {
            for c in 0..8 {
                let s = ref_buf[(r + 8) * stride + (c + 8)];
                assert_eq!(comp_pred[r * 8 + c], ((i32::from(s) + 100 + 1) >> 1) as u8);
            }
        }
    }

    // `aom_dsp::aom_convolve::convolve_horiz` (outside L7a-1) still uses C2Rust
    // `&*src.offset(...)` provenance narrowing; run natively while keeping Miri
    // focused on `reconinter_enc` itself.
    #[test]
    #[cfg(not(miri))]
    fn upsampled_pred_2d_subpel_lowbd() {
        let stride = 32usize;
        let ref_buf = [120u8; 32 * 32];
        let mut comp_pred = vec![0u8; (MAX_SB_SIZE as usize) * 32];
        unsafe {
            aom_upsampled_pred_c(
                ::core::ptr::null_mut(),
                ::core::ptr::null(),
                0,
                0,
                ::core::ptr::null(),
                comp_pred.as_mut_ptr(),
                8,
                8,
                4,
                4,
                ref_buf.as_ptr().add(8 * stride + 8),
                stride as i32,
                USE_8_TAPS as i32,
            );
        }
        // Constant 120 input under normalized 8-tap filter yields constant 120 output.
        assert!(comp_pred[..64].iter().all(|&v| v == 120));
    }

    #[test]
    fn upsampled_filter_lookup_and_avg_pred_u8() {
        assert_eq!(
            core::select_upsampled_filter(USE_2_TAPS as i32),
            Some(core::UpsampledFilterRef::Tap4(BILINEAR as usize))
        );
        assert_eq!(
            core::select_upsampled_filter(USE_4_TAPS as i32),
            Some(core::UpsampledFilterRef::Tap4(EIGHTTAP_REGULAR as usize))
        );
        assert_eq!(
            core::select_upsampled_filter(USE_8_TAPS as i32),
            Some(core::UpsampledFilterRef::Full(EIGHTTAP_REGULAR as usize))
        );
        let f4 = unsafe { resolve_upsampled_filter(USE_4_TAPS as i32) };
        let f8 = unsafe { resolve_upsampled_filter(USE_8_TAPS as i32) };
        assert!(!f4.is_null() && !f8.is_null());

        assert_eq!(
            core::plan_upsampled_pred(0, 0, 8, 8, 0, c"test"),
            core::UpsampledPlan::Copy
        );
        assert_eq!(
            core::plan_upsampled_pred(4, 4, 8, 8, 0, c"test"),
            core::UpsampledPlan::Both {
                subpel_x: 8,
                subpel_y: 8,
                intermediate_height: 15,
                tap_offset: 3,
            }
        );

        let mut comp = [10u8, 11, 255, 0];
        let pred = [10u8, 12, 255, 1];
        core::avg_pred_u8(&mut comp, &pred);
        assert_eq!(comp, [10, 12, 255, 1]);
    }

    #[test]
    fn avg_pred_u16_rounds_up() {
        let mut comp = [10u16, 11, 1023, 0];
        let pred = [10u16, 12, 1023, 1];
        core::avg_pred_u16(&mut comp, &pred);
        assert_eq!(comp, [10, 12, 1023, 1]);
    }
}
