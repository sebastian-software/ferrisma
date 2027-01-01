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
    aom_convolve_copy_c, aom_convolve8_horiz_c, aom_convolve8_vert_c, aom_highbd_convolve_copy_c,
    aom_highbd_convolve8_horiz_c, aom_highbd_convolve8_vert_c,
};
use crate::aom_dsp::blend_a64_mask::{aom_blend_a64_mask_c, aom_highbd_blend_a64_mask_c};
use crate::aom_dsp::variance::{aom_comp_mask_pred_c, aom_highbd_comp_mask_pred_c};
use crate::aom_ports::mem::CONVERT_TO_SHORTPTR;
use crate::av1::common::av1_common_int::{
    av1_num_planes, get_ref_frame_buf, get_ref_scale_factors_const,
};
use crate::av1::common::blockd::{
    get_buf_by_bd, is_cur_buf_hbd, is_global_mv_block, max_neighbor_obmc,
};
use crate::av1::common::common_data::{mi_size_high_log2, mi_size_wide_log2};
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
use crate::types::*;

#[forbid(unsafe_code)]
mod core {
    use crate::aom_dsp::aom_dsp_common::clamp;
    use crate::av1::common::blockd::{
        get_plane_block_size, interintra_allowed_ref, is_interintra_allowed_bsize,
        is_interintra_allowed_mode, is_masked_compound_type,
    };
    use crate::av1::common::common_data::{
        block_size_high, block_size_wide, mi_size_high_log2, mi_size_wide_log2,
    };
    use crate::av1::common::convolve::{get_conv_params, get_conv_params_no_round};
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

    #[derive(Copy, Clone)]
    pub(super) enum PredKind {
        BigInter {
            build_for_obmc: i32,
            is_compound: i32,
            is_intrabc: i32,
            is_masked: bool,
        },
        LumaOnly,
        Obmc {
            dir: i32,
        },
        SingleBuf,
        Scaled {
            mv: MV,
            is_intrabc: i32,
        },
    }

    pub(super) struct PredReq {
        pub plane: i32,
        pub ref_idx: i32,
        pub bw: i32,
        pub bh: i32,
        pub pre_x: i32,
        pub pre_y: i32,
        pub conv_params: ConvolveParams,
        pub kind: PredKind,
    }

    pub(super) struct XdMeta {
        pub is_chroma_ref: bool,
        pub bd: i32,
        pub mi_row: i32,
        pub mi_col: i32,
        pub tmp_conv_dst: *mut u16,
        pub width: [i32; 3],
        pub height: [i32; 3],
        pub ss_x: [i32; 3],
        pub ss_y: [i32; 3],
    }

    pub(super) struct MiMeta {
        pub bsize: BLOCK_SIZE,
        pub mode: PREDICTION_MODE,
        pub ref_frame: [MV_REFERENCE_FRAME; 2],
        pub use_intrabc: bool,
        pub comp_type: COMPOUND_TYPE,
    }

    pub(super) enum ReconFfi<'a> {
        IsSub8x8(i32, BLOCK_SIZE, i32),
        IsCurBufHbd,
        Sub8x8Pred(
            i32,
            i32,
            i32,
            i32,
            i32,
            i32,
            i32,
            i32,
            i32,
            i32,
            ConvolveParams,
        ),
        BuildPred(&'a PredReq),
        InterIntra(i32, BLOCK_SIZE),
        ObmcAboveBsize,
        ObmcSetupDst(i32, BLOCK_SIZE, i32, i32),
        ObmcSetupPre(i32, i32, i32),
        SyncWedgeSegMask,
        Wedge(u8, i32, BLOCK_SIZE, i32, i32, i32, i32, u32, bool),
        FilterTaps(UpsampledFilterRef),
        Upsampled(UpsampledPlan, UpsampledFilterRef, i32, i32, bool),
    }

    pub(super) trait ReconOps {
        fn xd_meta(&mut self) -> XdMeta;
        fn mi_meta(&mut self) -> MiMeta;
        fn ffi(&mut self, op: ReconFfi<'_>) -> i32;
    }

    #[inline]
    pub(super) fn build_inter_predictor_y_safe(ops: &mut impl ReconOps, mi_row: i32, mi_col: i32) {
        let xd = ops.xd_meta();
        let mut conv_params =
            get_conv_params_no_round(0, AOM_PLANE_Y, xd.tmp_conv_dst, MAX_SB_SIZE, 0, xd.bd);
        conv_params.use_dist_wtd_comp_avg = 0;
        let req = PredReq {
            plane: AOM_PLANE_Y,
            ref_idx: 0,
            bw: xd.width[AOM_PLANE_Y as usize],
            bh: xd.height[AOM_PLANE_Y as usize],
            pre_x: mi_col * MI_SIZE,
            pre_y: mi_row * MI_SIZE,
            conv_params,
            kind: PredKind::LumaOnly,
        };
        ops.ffi(ReconFfi::BuildPred(&req));
    }

    #[inline]
    pub(super) fn enc_build_inter_predictor_safe(
        ops: &mut impl ReconOps,
        mi_row: i32,
        mi_col: i32,
        bsize: BLOCK_SIZE,
        plane_from: i32,
        plane_to: i32,
    ) {
        let mi_x = mi_col * MI_SIZE;
        let mi_y = mi_row * MI_SIZE;
        let xd = ops.xd_meta();
        let m = ops.mi_meta();
        let mbmi_bsize = m.bsize;
        let is_compound = i32::from(i32::from(m.ref_frame[1]) > INTRA_FRAME);
        let is_interintra = i32::from(m.ref_frame[0]) > INTRA_FRAME as i32
            && i32::from(m.ref_frame[1]) == INTRA_FRAME as i32
            && is_interintra_allowed_bsize(m.bsize) != 0
            && is_interintra_allowed_mode(m.mode) != 0
            && interintra_allowed_ref(&m.ref_frame);
        let is_intrabc = i32::from(m.use_intrabc);
        let is_masked = is_masked_compound_type(m.comp_type) != 0;
        for plane in plane_from..=plane_to {
            if plane != 0 && !xd.is_chroma_ref {
                break;
            }
            let p = plane as usize;
            let (bw, bh, ss_x, ss_y) = (xd.width[p], xd.height[p], xd.ss_x[p], xd.ss_y[p]);
            let is_sub8x8 = ops.ffi(ReconFfi::IsSub8x8(plane, mbmi_bsize, is_intrabc)) != 0;
            if is_sub8x8 {
                c_assert!(
                    bw < 8 || bh < 8,
                    c"bw < 8 || bh < 8",
                    c"upstream/aom/av1/common/reconinter_template.inc",
                    263,
                    c"build_inter_predictors"
                );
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
                let geom = sub8x8_geometry(mbmi_bsize, ss_x != 0, ss_y != 0, mi_x, mi_y);
                let conv_params = get_conv_params_no_round(
                    0,
                    plane,
                    ::core::ptr::null_mut(),
                    0,
                    is_compound,
                    xd.bd,
                );
                let (mut row, mut y) = (geom.row_start, 0);
                while y < geom.b8_h {
                    let (mut col, mut x) = (geom.col_start, 0);
                    while x < geom.b8_w {
                        ops.ffi(ReconFfi::Sub8x8Pred(
                            plane,
                            row,
                            col,
                            y,
                            x,
                            geom.b4_w,
                            geom.b4_h,
                            geom.pre_x,
                            geom.pre_y,
                            is_intrabc,
                            conv_params,
                        ));
                        col += 1;
                        x += geom.b4_w;
                    }
                    row += 1;
                    y += geom.b4_h;
                }
            } else {
                c_assert!(
                    is_intrabc == 0 || is_compound == 0,
                    c"IMPLIES(is_intrabc, !is_compound)",
                    c"upstream/aom/av1/common/reconinter_template.inc",
                    175,
                    c"build_inter_predictors_8x8_and_bigger"
                );
                let (pre_x, pre_y) = inter_8x8_origin(mbmi_bsize, ss_x, ss_y, 0, mi_x, mi_y);
                for ref_idx in 0..(1 + is_compound) {
                    let req = PredReq {
                        plane,
                        ref_idx,
                        bw,
                        bh,
                        pre_x,
                        pre_y,
                        conv_params: get_conv_params_no_round(
                            ref_idx,
                            plane,
                            xd.tmp_conv_dst,
                            MAX_SB_SIZE,
                            is_compound,
                            xd.bd,
                        ),
                        kind: PredKind::BigInter {
                            build_for_obmc: 0,
                            is_compound,
                            is_intrabc,
                            is_masked,
                        },
                    };
                    ops.ffi(ReconFfi::BuildPred(&req));
                }
            }
            if is_interintra {
                ops.ffi(ReconFfi::InterIntra(plane, bsize));
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn build_obmc_prediction_safe(
        ops: &mut impl ReconOps,
        rel_mi_row: i32,
        rel_mi_col: i32,
        op_mi_size: u8,
        dir: i32,
        num_planes: i32,
    ) {
        let above_bsize = ops.ffi(ReconFfi::ObmcAboveBsize) as BLOCK_SIZE;
        let cur_bsize = ops.mi_meta().bsize;
        let xd = ops.xd_meta();
        let ref_bsize = obmc_ref_bsize(above_bsize);
        let (ref_mi_row, ref_mi_col) = (xd.mi_row + rel_mi_row, xd.mi_col + rel_mi_col);
        for plane in 0..num_planes {
            ops.ffi(ReconFfi::ObmcSetupDst(
                plane, ref_bsize, rel_mi_row, rel_mi_col,
            ));
        }
        ops.ffi(ReconFfi::ObmcSetupPre(ref_mi_row, ref_mi_col, num_planes));
        let (mi_x, mi_y) = (ref_mi_col << MI_SIZE_LOG2, ref_mi_row << MI_SIZE_LOG2);
        for plane in 0..num_planes {
            let p = plane as usize;
            let (bw, bh) = obmc_plane_dims(cur_bsize, op_mi_size, dir, xd.ss_x[p], xd.ss_y[p]);
            let req = PredReq {
                plane,
                ref_idx: 0,
                bw,
                bh,
                pre_x: mi_x >> xd.ss_x[p],
                pre_y: mi_y >> xd.ss_y[p],
                conv_params: get_conv_params(0, plane, xd.bd),
                kind: PredKind::Obmc { dir },
            };
            ops.ffi(ReconFfi::BuildPred(&req));
        }
    }

    pub(super) fn build_inter_predictors_for_planes_single_buf_safe(
        ops: &mut impl ReconOps,
        bsize: BLOCK_SIZE,
        plane_from: i32,
        plane_to: i32,
        ref_0: i32,
    ) {
        c_assert!(
            (bsize as i32) < BLOCK_SIZES_ALL as i32,
            c"bsize < BLOCK_SIZES_ALL",
            c"upstream/aom/av1/encoder/reconinter_enc.c",
            274,
            c"av1_build_inter_predictors_for_planes_single_buf"
        );
        let xd = ops.xd_meta();
        let (mi_x, mi_y) = (xd.mi_col * MI_SIZE, xd.mi_row * MI_SIZE);
        for plane in plane_from..=plane_to {
            let p = plane as usize;
            let pb = get_plane_block_size(bsize, xd.ss_x[p], xd.ss_y[p]);
            let req = PredReq {
                plane,
                ref_idx: ref_0,
                bw: i32::from(block_size_wide[pb as usize]),
                bh: i32::from(block_size_high[pb as usize]),
                pre_x: mi_x >> xd.ss_x[p],
                pre_y: mi_y >> xd.ss_y[p],
                conv_params: get_conv_params(0, plane, xd.bd),
                kind: PredKind::SingleBuf,
            };
            ops.ffi(ReconFfi::BuildPred(&req));
        }
    }

    pub(super) fn build_wedge_inter_predictor_from_buf_safe(
        ops: &mut impl ReconOps,
        bsize: BLOCK_SIZE,
        plane_from: i32,
        plane_to: i32,
    ) {
        c_assert!(
            (bsize as i32) < BLOCK_SIZES_ALL as i32,
            c"bsize < BLOCK_SIZES_ALL",
            c"upstream/aom/av1/encoder/reconinter_enc.c",
            412,
            c"av1_build_wedge_inter_predictor_from_buf"
        );
        let xd = ops.xd_meta();
        ops.ffi(ReconFfi::SyncWedgeSegMask);
        let m = ops.mi_meta();
        let sb_type = m.bsize;
        let is_compound = i32::from(m.ref_frame[1]) > INTRA_FRAME;
        let comp_type = m.comp_type;
        let is_masked = is_masked_compound_type(comp_type) != 0;
        let is_hbd = ops.ffi(ReconFfi::IsCurBufHbd) != 0;
        for plane in plane_from..=plane_to {
            let p = plane as usize;
            let pb = get_plane_block_size(bsize, xd.ss_x[p], xd.ss_y[p]);
            let (w, h) = (
                i32::from(block_size_wide[pb as usize]),
                i32::from(block_size_high[pb as usize]),
            );
            if is_compound && is_masked {
                if plane == 0 && u32::from(comp_type) == COMPOUND_DIFFWTD {
                    ops.ffi(ReconFfi::Wedge(0, plane, sb_type, w, h, 0, 0, 0, is_hbd));
                }
                let (subw, subh, ms) = masked_compound_params(sb_type, w, h);
                ops.ffi(ReconFfi::Wedge(
                    1, plane, sb_type, w, h, subw, subh, ms, is_hbd,
                ));
            } else {
                ops.ffi(ReconFfi::Wedge(2, plane, sb_type, w, h, 0, 0, 0, is_hbd));
            }
        }
    }

    pub(super) fn upsampled_pred_scaled_safe(
        ops: &mut impl ReconOps,
        mi_row: i32,
        mi_col: i32,
        mv: MV,
        width: i32,
        height: i32,
    ) -> bool {
        let is_intrabc = i32::from(ops.mi_meta().use_intrabc);
        let xd = ops.xd_meta();
        let req = PredReq {
            plane: 0,
            ref_idx: 0,
            bw: width,
            bh: height,
            pre_x: (mi_col * MI_SIZE) >> xd.ss_x[0],
            pre_y: (mi_row * MI_SIZE) >> xd.ss_y[0],
            conv_params: get_conv_params(0, 0, xd.bd),
            kind: PredKind::Scaled { mv, is_intrabc },
        };
        ops.ffi(ReconFfi::BuildPred(&req)) != 0
    }

    pub(super) fn default_subpel_params() -> SubpelParams {
        SubpelParams {
            xs: 0,
            ys: 0,
            subpel_x: 0,
            subpel_y: 0,
            pos_x: 0,
            pos_y: 0,
        }
    }

    pub(super) fn upsampled_pred_safe(
        ops: &mut impl ReconOps,
        width: i32,
        height: i32,
        subpel_x_q3: i32,
        subpel_y_q3: i32,
        subpel_search: i32,
        is_hbd: bool,
    ) {
        let Some(filter) = select_upsampled_filter(subpel_search) else {
            return;
        };
        let taps = ops.ffi(ReconFfi::FilterTaps(filter)) as u16;
        let (line_no, fn_name) = if is_hbd {
            (577, c"aom_highbd_upsampled_pred_c")
        } else {
            (494, c"aom_upsampled_pred_c")
        };
        let plan = plan_upsampled_pred(subpel_x_q3, subpel_y_q3, height, taps, line_no, fn_name);
        ops.ffi(ReconFfi::Upsampled(plan, filter, width, height, is_hbd));
    }
}

fn recon_brw<'a>(s: &'a mut raw_recon::RawReconOps, op: raw_recon::Brw) -> raw_recon::BrwOut<'a> {
    use ::core::slice::{from_raw_parts as rp, from_raw_parts_mut as rpm};
    use CONVERT_TO_SHORTPTR as s2p;
    use raw_recon::{Brw as B, BrwOut as O};
    let (xd, cm, ab, oc) = (s.a.xd, s.a.cm, s.a.above_mbmi, s.a.obmc_ctxt);
    let (e0, s0, e1, s1, ip, sp) = (
        s.a.ext_dst0,
        s.a.ext_stride0,
        s.a.ext_dst1,
        s.a.ext_stride1,
        s.a.ip,
        s.a.sp,
    );
    let (cp, pr, mp) = (s.a.comp_pred, s.a.pred_ptr, s.a.mv_ptr);
    let fp = |f| match f {
        core::UpsampledFilterRef::Tap4(i) => (&raw const av1_interp_4tap)
            .cast::<InterpFilterParams>()
            .wrapping_add(i),
        core::UpsampledFilterRef::Full(i) => (&raw const av1_interp_filter_params_list)
            .cast::<InterpFilterParams>()
            .wrapping_add(i),
    };
    // SAFETY: `s` satisfies `RawReconOps::new` invariants; callers in `RawReconOps` validate
    // nullness, plane/ref/filter indices, and offset bounds before calling `recon_brw`.
    unsafe {
        match op {
            B::Xd => O::Xd(&mut *xd),
            B::MiOk => O::Bool(!(*xd).mi.is_null() && !(*(*xd).mi).is_null()),
            B::Mi => O::Mi(&mut **(*xd).mi),
            B::SubMiOk(o) => O::Bool(!(*xd).mi.is_null() && !(*(*xd).mi.offset(o)).is_null()),
            B::SubMi(o) => O::Mi(&mut *(*(*xd).mi.offset(o))),
            B::Above => O::Mi(&mut *ab),
            B::Obmc => O::Obmc(&*oc),
            B::Taps(f) => O::I32((*fp(f)).taps as i32),
            B::GmType(rf) => O::Wm((*(*xd).global_motion.offset(rf as isize)).wmtype),
            B::Ext0Ok(i, w) => O::Bool(!(*e0.offset(i)).is_null() && *s0.offset(i) >= w),
            B::Ext1Ok(i, w) => O::Bool(!(*e1.offset(i)).is_null() && *s1.offset(i) >= w),
            B::SyncMask => O::Unit((**(*xd).mi).interinter_comp.seg_mask = (*xd).seg_mask),
            B::SetSf0(rf) => {
                O::Unit((*xd).block_ref_scale_factors[0] = get_ref_scale_factors_const(cm, rf))
            }
            B::ValidSf0 => O::Bool(av1_is_valid_scale((*xd).block_ref_scale_factors[0]) != 0),
            B::Ip => O::Ip(&mut *ip),
            B::Sp => O::Sp(&*sp),
            B::Mv => O::Mv(*mp),
            B::Avg8(n) => O::Avg8(rpm(cp, n), rp(pr, n)),
            B::Avg16(n) => O::Avg16(rpm(s2p(cp), n), rp(s2p(pr), n)),
            B::RefPre(rf, pl) => {
                let b = &(*get_ref_frame_buf(cm, rf)).buf;
                O::Pre(buf_2d {
                    buf: ::core::ptr::null_mut(),
                    buf0: b.c2rust_unnamed_4.buffers[pl],
                    width: b.c2rust_unnamed_1.crop_widths[1],
                    height: b.c2rust_unnamed_2.crop_heights[1],
                    stride: b.c2rust_unnamed_3.strides[1],
                })
            }
            B::MaskOk(st) => O::Bool(
                !av1_get_compound_type_mask(&raw const (**(*xd).mi).interinter_comp, st).is_null(),
            ),
        }
    }
}

fn recon_ffi(s: &mut raw_recon::RawReconOps, op: raw_recon::Ffi<'_>) -> i32 {
    use ::core::ptr::null as nl;
    use CONVERT_TO_SHORTPTR as s2p;
    use aom_blend_a64_mask_c as lbm;
    use aom_convolve_copy_c as lcc;
    use aom_convolve8_horiz_c as lch;
    use aom_convolve8_vert_c as lcv;
    use aom_highbd_blend_a64_mask_c as hbm;
    use aom_highbd_convolve_copy_c as hcc;
    use aom_highbd_convolve8_horiz_c as hch;
    use aom_highbd_convolve8_vert_c as hcv;
    use av1_build_compound_diffwtd_mask_c as dm8;
    use av1_build_compound_diffwtd_mask_highbd_c as dm16;
    use av1_build_interintra_predictor as biip;
    use av1_build_obmc_inter_prediction as boip2;
    use av1_build_prediction_by_above_preds as bpab;
    use av1_build_prediction_by_left_preds as bplf;
    use av1_dist_wtd_comp_weight_assign as dwc;
    use av1_enc_build_one_inter_predictor as boip;
    use av1_get_compound_type_mask as gcm;
    use av1_get_interp_filter_subpel_kernel as gsk;
    use av1_init_comp_mode as icm;
    use av1_init_inter_params as iip;
    use av1_init_warp_params as iwp;
    use av1_make_inter_predictor as mip;
    use av1_make_masked_inter_predictor as mmip;
    use av1_setup_dst_planes as sdp;
    use av1_setup_obmc_dst_bufs as sodb;
    use av1_setup_pre_planes as spp;
    use av1_skip_u4x4_pred_in_obmc as skob;
    use get_ref_frame_buf as grb;
    use get_ref_scale_factors_const as gsf;
    use raw_recon::Ffi as F;
    use setup_pred_plane as spp0;
    let (a, xd, cm) = (&s.a, s.a.xd, s.a.cm);
    let (rp, cp, rs, abd, sb) = (
        a.ref_ptr,
        a.comp_pred,
        a.ref_stride as isize,
        a.bd,
        MAX_SB_SIZE as isize,
    );
    let (e0, s0, e1, s1, oc, ip, sp) = (
        a.ext_dst0,
        a.ext_stride0,
        a.ext_dst1,
        a.ext_stride1,
        a.obmc_ctxt,
        a.ip,
        a.sp,
    );
    let emsg = c"Reference frame has invalid dimensions".as_ptr();
    let fp = |f| match f {
        core::UpsampledFilterRef::Tap4(i) => (&raw const av1_interp_4tap)
            .cast::<InterpFilterParams>()
            .wrapping_add(i),
        core::UpsampledFilterRef::Full(i) => (&raw const av1_interp_filter_params_list)
            .cast::<InterpFilterParams>()
            .wrapping_add(i),
    };
    let b2p = |p: *const u8| ((p as usize) >> 1) as *mut u8;
    let mut r = 0i32;
    // SAFETY: `s` satisfies `RawReconOps::new` invariants; `RawReconOps` validates
    // every pointer, plane/ref/filter index, bit depth, mask stride, and dimension before call.
    unsafe {
        match op {
            F::Sub8(pl, bs, ib) => r = is_sub8x8_inter(xd, pl, bs, ib, 0) as i32,
            F::Hbd => r = is_cur_buf_hbd(xd),
            F::SkipObmc(bs, p, d) => r = skob(bs, &raw const (*xd).plane[p], d),
            F::ScaledId => r = av1_is_scaled(&raw const (*cm).sf_identity),
            F::ScaledRef(i) => r = av1_is_scaled((*xd).block_ref_scale_factors[i]),
            F::S8(rf, g, b, pr, fl, p) => iip(
                p,
                g.0,
                g.1,
                g.2,
                g.3,
                g.4,
                g.5,
                b.0,
                b.1,
                b.2,
                gsf(cm, rf),
                pr,
                fl,
            ),
            F::BigIbc(pl, g, b, fl, p) => {
                let (sf, pr) = (&raw const (*cm).sf_identity, &raw const (*xd).plane[pl].dst);
                iip(p, g.0, g.1, g.2, g.3, g.4, g.5, b.0, b.1, 1, sf, pr, fl)
            }
            F::BigRef(pl, ri, g, b, fl, p) => {
                let (sf, pr) = (
                    (*xd).block_ref_scale_factors[ri],
                    &raw const (*xd).plane[pl].pre[ri],
                );
                iip(p, g.0, g.1, g.2, g.3, g.4, g.5, b.0, b.1, 0, sf, pr, fl)
            }
            F::CompMode(p) => icm(p),
            F::DistWtd(ic, fo, bo, u) => dwc(cm, *(*xd).mi, fo, bo, u, ic),
            F::Warp(wp, ri, p) => iwp(p, wp, ri, xd, *(*xd).mi),
            F::OneDst(p, o, mv, ip0) => boip(
                (*xd).plane[p].dst.buf.wrapping_offset(o),
                (*xd).plane[p].dst.stride,
                mv,
                ip0,
            ),
            F::OneSingle(p, mv, ip0) => {
                boip(get_buf_by_bd(xd, *e0.offset(p)), *s0.offset(p), mv, ip0)
            }
            F::OneScaled(w, mv, ip0) => boip(cp, w, mv, ip0),
            F::InterIntra(p, bs, dc) => {
                let d = &raw const (*xd).plane[p].dst;
                biip(
                    cm,
                    xd,
                    (*d).buf,
                    (*d).stride,
                    if a.ctx.is_null() { dc } else { a.ctx },
                    p as i32,
                    bs,
                )
            }
            F::ObmcDst(p, rb, rr, rc, sx, sy) => {
                let (tb, tw, th, ts) = (
                    *(*oc).tmp_buf.add(p),
                    *(*oc).tmp_width.add(p),
                    *(*oc).tmp_height.add(p),
                    *(*oc).tmp_stride.add(p),
                );
                spp0(
                    &raw mut (*xd).plane[p].dst,
                    rb,
                    tb,
                    tw,
                    th,
                    ts,
                    rr,
                    rc,
                    nl(),
                    sx,
                    sy,
                )
            }
            F::ObmcPre(rf, rr, rc, np) => spp(
                xd,
                0,
                &raw const (*grb(cm, rf)).buf,
                rr,
                rc,
                (*xd).block_ref_scale_factors[0],
                np,
            ),
            F::BadScale => aom_internal_error((*xd).error_info, AOM_CODEC_UNSUP_BITSTREAM, emsg),
            F::WCopy8(p, w, h) => lcc(
                *e0.add(p),
                *s0.add(p) as _,
                (*xd).plane[p].dst.buf,
                (*xd).plane[p].dst.stride as _,
                w,
                h,
            ),
            F::WCopy16(p, w, h) => hcc(
                s2p(*e0.add(p)),
                *s0.add(p) as _,
                s2p((*xd).plane[p].dst.buf),
                (*xd).plane[p].dst.stride as _,
                w,
                h,
            ),
            F::WMask8(p, sm, mt, w, h) => {
                dm8(sm, mt, *e0.add(p), *s0.add(p), *e1.add(p), *s1.add(p), h, w)
            }
            F::WMask16(p, sm, mt, w, h, bd) => dm16(
                sm,
                mt,
                b2p(*e0.add(p)),
                *s0.add(p),
                b2p(*e1.add(p)),
                *s1.add(p),
                h,
                w,
                bd,
            ),
            F::WBlend8(p, st, g) => {
                let (d, mk) = (
                    &raw const (*xd).plane[p].dst,
                    gcm(&raw const (**(*xd).mi).interinter_comp, st),
                );
                lbm(
                    (*d).buf,
                    (*d).stride as u32,
                    *e0.add(p),
                    *s0.add(p) as u32,
                    *e1.add(p),
                    *s1.add(p) as u32,
                    mk,
                    g.0,
                    g.1,
                    g.2,
                    g.3,
                    g.4,
                )
            }
            F::WBlend16(p, st, g, bd) => {
                let (d, mk) = (
                    &raw const (*xd).plane[p].dst,
                    gcm(&raw const (**(*xd).mi).interinter_comp, st),
                );
                hbm(
                    (*d).buf,
                    (*d).stride as u32,
                    b2p(*e0.add(p)),
                    *s0.add(p) as u32,
                    b2p(*e1.add(p)),
                    *s1.add(p) as u32,
                    mk,
                    g.0,
                    g.1,
                    g.2,
                    g.3,
                    g.4,
                    bd,
                )
            }
            F::UCopy8(w, h) => lcc(rp, rs, cp, w as isize, w, h),
            F::UCopy16(w, h) => hcc(s2p(rp), rs, s2p(cp), w as isize, w, h),
            F::UH8(fl, sx, ro, w, hh, ds) => lch(
                rp.offset(ro),
                rs,
                cp,
                ds,
                gsk(fp(fl), sx),
                16,
                nl(),
                -1,
                w,
                hh,
            ),
            F::UH16(fl, sx, ro, w, hh, ds) => hch(
                b2p(s2p(rp).offset(ro).cast()),
                rs,
                b2p(s2p(cp).cast()),
                ds,
                gsk(fp(fl), sx),
                16,
                nl(),
                -1,
                w,
                hh,
                abd,
            ),
            F::UV8(fl, sy, to, w, h) => lcv(
                cp.offset(to),
                sb,
                cp,
                w as isize,
                nl(),
                -1,
                gsk(fp(fl), sy),
                16,
                w,
                h,
            ),
            F::UV16(fl, sy, to, w, h) => hcv(
                b2p(s2p(cp).offset(to).cast()),
                sb,
                cp,
                w as isize,
                nl(),
                -1,
                gsk(fp(fl), sy),
                16,
                w,
                h,
                abd,
            ),
            F::InitSp(spp1, w, h) => init_subpel_params(a.mv_ptr, ip, spp1, w, h),
            F::MakePred(off, st, ds, m, s1p) => (if m { mmip } else { mip })(
                (*ip).ref_frame_buf.buf0.offset(off),
                st,
                cp,
                ds,
                ip,
                s1p,
            ),
            F::NonrdInit(fl, w, h) => {
                init_interp_filter_params((&raw mut (*ip).interp_filter_params).cast(), fl, w, h, 0)
            }
            F::NonrdPred(o) => {
                let d = &raw const (*xd).plane[0];
                mip(
                    (*d).pre[0].buf0.offset(o),
                    (*d).pre[0].stride,
                    (*d).dst.buf,
                    (*d).dst.stride,
                    ip,
                    sp,
                )
            }
            F::ObmcAb(n, c) => foreach_overlappable_nb_above(
                cm,
                xd,
                n,
                Some(build_obmc_prediction),
                (c as *mut build_prediction_ctxt).cast(),
            ),
            F::ObmcLf(n, c) => foreach_overlappable_nb_left(
                cm,
                xd,
                n,
                Some(build_obmc_prediction),
                (c as *mut build_prediction_ctxt).cast(),
            ),
            F::NumPlanes => r = av1_num_planes(cm),
            F::ObmcSetup(b1, b2) => sodb(xd, b1.as_mut_ptr(), b2.as_mut_ptr()),
            F::ObmcAbCall(b, w, h, st) => bpab(
                cm,
                xd,
                b.as_mut_ptr(),
                w.as_mut_ptr(),
                h.as_mut_ptr(),
                st.as_mut_ptr(),
            ),
            F::ObmcLfCall(b, w, h, st) => bplf(
                cm,
                xd,
                b.as_mut_ptr(),
                w.as_mut_ptr(),
                h.as_mut_ptr(),
                st.as_mut_ptr(),
            ),
            F::ObmcDstPl(np) => sdp(
                (&raw mut (*xd).plane).cast(),
                (**(*xd).mi).bsize,
                &raw const (*(*cm).cur_frame).buf,
                (*xd).mi_row,
                (*xd).mi_col,
                0,
                np,
            ),
            F::ObmcFinal(b1, s1a, b2, s2a) => boip2(
                cm,
                xd,
                b1.as_mut_ptr(),
                s1a.as_mut_ptr(),
                b2.as_mut_ptr(),
                s2a.as_mut_ptr(),
            ),
        }
    }
    r
}

mod raw_recon {
    use super::core::{
        MiMeta, PredKind, PredReq, ReconFfi as F, ReconOps, UpsampledFilterRef, UpsampledPlan,
        XdMeta,
    };
    use super::*;
    use crate::av1::common::blockd::is_masked_compound_type;
    use crate::av1::common::common_data::{block_size_high, block_size_wide};
    use ::core::ptr::{null, null_mut};

    pub(super) struct ReconArgs {
        pub(super) cm: *const AV1_COMMON,
        pub(super) xd: *mut MACROBLOCKD,
        pub(super) ctx: *const BUFFER_SET,
        pub(super) obmc_ctxt: *const build_prediction_ctxt,
        pub(super) above_mbmi: *mut MB_MODE_INFO,
        pub(super) ext_dst0: *mut *mut u8,
        pub(super) ext_stride0: *mut i32,
        pub(super) ext_dst1: *mut *mut u8,
        pub(super) ext_stride1: *mut i32,
        pub(super) ref_ptr: *const u8,
        pub(super) ref_stride: i32,
        pub(super) comp_pred: *mut u8,
        pub(super) pred_ptr: *const u8,
        pub(super) mv_ptr: *const MV,
        pub(super) ip: *mut InterPredParams,
        pub(super) sp: *const SubpelParams,
        pub(super) bd: i32,
        pub(super) hbd: bool,
        pub(super) max_w: i32,
        pub(super) max_h: i32,
    }

    impl ReconArgs {
        pub(super) const EMPTY: Self = Self {
            cm: null(),
            xd: null_mut(),
            ctx: null(),
            obmc_ctxt: null(),
            above_mbmi: null_mut(),
            ext_dst0: null_mut(),
            ext_stride0: null_mut(),
            ext_dst1: null_mut(),
            ext_stride1: null_mut(),
            ref_ptr: null(),
            ref_stride: 0,
            comp_pred: null_mut(),
            pred_ptr: null(),
            mv_ptr: null(),
            ip: null_mut(),
            sp: null(),
            bd: 0,
            hbd: false,
            max_w: 0,
            max_h: 0,
        };
    }

    pub(super) enum RawInit {
        Xd(*mut MACROBLOCKD),
        Inter(*const AV1_COMMON, *mut MACROBLOCKD, *const BUFFER_SET),
        Obmc(
            *const AV1_COMMON,
            *mut MACROBLOCKD,
            *const build_prediction_ctxt,
            *mut MB_MODE_INFO,
        ),
        Single(*mut MACROBLOCKD, BLOCK_SIZE, *mut *mut u8, *mut i32),
        Wedge(
            *mut MACROBLOCKD,
            BLOCK_SIZE,
            *mut *mut u8,
            *mut i32,
            *mut *mut u8,
            *mut i32,
        ),
        Scaled(
            *const AV1_COMMON,
            *mut MACROBLOCKD,
            *mut u8,
            *const MV,
            i32,
            i32,
        ),
        Ups(*const u8, i32, *mut u8, i32, bool, i32, i32),
        One(*mut u8, *const MV, *mut InterPredParams),
        Nonrd(*mut MACROBLOCKD, *mut InterPredParams, *const SubpelParams),
        ObmcDir(
            *const AV1_COMMON,
            *mut MACROBLOCKD,
            *mut *mut u8,
            *mut i32,
            *mut i32,
            *mut i32,
        ),
        ObmcSb(*const AV1_COMMON, *mut MACROBLOCKD),
        Avg(*mut u8, *const u8),
    }

    #[inline]
    pub(super) fn bsize_max_dims(bsize: BLOCK_SIZE) -> (i32, i32) {
        if (bsize as usize) < BLOCK_SIZES_ALL as usize {
            (
                i32::from(block_size_wide[bsize as usize]),
                i32::from(block_size_high[bsize as usize]),
            )
        } else {
            (0, 0)
        }
    }

    pub(super) enum Brw {
        Xd,
        MiOk,
        Mi,
        SubMiOk(isize),
        SubMi(isize),
        Above,
        Obmc,
        Taps(UpsampledFilterRef),
        GmType(MV_REFERENCE_FRAME),
        Ext0Ok(isize, i32),
        Ext1Ok(isize, i32),
        SyncMask,
        SetSf0(MV_REFERENCE_FRAME),
        ValidSf0,
        Ip,
        Sp,
        Mv,
        Avg8(usize),
        Avg16(usize),
        RefPre(MV_REFERENCE_FRAME, usize),
        MaskOk(BLOCK_SIZE),
    }

    pub(super) enum BrwOut<'a> {
        Unit(()),
        Bool(bool),
        I32(i32),
        Wm(TransformationType),
        Xd(&'a mut MACROBLOCKD),
        Mi(&'a mut MB_MODE_INFO),
        Obmc(&'a build_prediction_ctxt),
        Ip(&'a mut InterPredParams),
        Sp(&'a SubpelParams),
        Mv(MV),
        Avg8(&'a mut [u8], &'a [u8]),
        Avg16(&'a mut [u16], &'a [u16]),
        Pre(buf_2d),
    }

    pub(super) enum Ffi<'a> {
        Sub8(i32, BLOCK_SIZE, i32),
        Hbd,
        SkipObmc(BLOCK_SIZE, usize, i32),
        ScaledId,
        ScaledRef(usize),
        S8(
            MV_REFERENCE_FRAME,
            (i32, i32, i32, i32, i32, i32),
            (i32, i32, i32),
            &'a buf_2d,
            int_interpfilters,
            &'a mut InterPredParams,
        ),
        BigIbc(
            usize,
            (i32, i32, i32, i32, i32, i32),
            (i32, i32),
            int_interpfilters,
            &'a mut InterPredParams,
        ),
        BigRef(
            usize,
            usize,
            (i32, i32, i32, i32, i32, i32),
            (i32, i32),
            int_interpfilters,
            &'a mut InterPredParams,
        ),
        CompMode(&'a mut InterPredParams),
        DistWtd(i32, &'a mut i32, &'a mut i32, &'a mut i32),
        Warp(&'a WarpTypesAllowed, i32, &'a mut InterPredParams),
        OneDst(usize, isize, &'a MV, &'a mut InterPredParams),
        OneSingle(isize, &'a MV, &'a mut InterPredParams),
        OneScaled(i32, &'a MV, &'a mut InterPredParams),
        InterIntra(usize, BLOCK_SIZE, &'a BUFFER_SET),
        ObmcDst(usize, BLOCK_SIZE, i32, i32, i32, i32),
        ObmcPre(MV_REFERENCE_FRAME, i32, i32, i32),
        BadScale,
        WCopy8(usize, i32, i32),
        WCopy16(usize, i32, i32),
        WMask8(usize, *mut u8, DIFFWTD_MASK_TYPE, i32, i32),
        WMask16(usize, *mut u8, DIFFWTD_MASK_TYPE, i32, i32, i32),
        WBlend8(usize, BLOCK_SIZE, (u32, i32, i32, i32, i32)),
        WBlend16(usize, BLOCK_SIZE, (u32, i32, i32, i32, i32), i32),
        UCopy8(i32, i32),
        UCopy16(i32, i32),
        UH8(UpsampledFilterRef, i32, isize, i32, i32, isize),
        UH16(UpsampledFilterRef, i32, isize, i32, i32, isize),
        UV8(UpsampledFilterRef, i32, isize, i32, i32),
        UV16(UpsampledFilterRef, i32, isize, i32, i32),
        InitSp(&'a mut SubpelParams, i32, i32),
        MakePred(isize, i32, i32, bool, &'a SubpelParams),
        NonrdInit(&'a InterpFilters, i32, i32),
        NonrdPred(isize),
        ObmcAb(u8, &'a mut build_prediction_ctxt),
        ObmcLf(u8, &'a mut build_prediction_ctxt),
        NumPlanes,
        ObmcSetup(&'a mut [*mut u8; 3], &'a mut [*mut u8; 3]),
        ObmcAbCall(
            &'a mut [*mut u8; 3],
            &'a mut [i32; 3],
            &'a mut [i32; 3],
            &'a mut [i32; 3],
        ),
        ObmcLfCall(
            &'a mut [*mut u8; 3],
            &'a mut [i32; 3],
            &'a mut [i32; 3],
            &'a mut [i32; 3],
        ),
        ObmcDstPl(i32),
        ObmcFinal(
            &'a mut [*mut u8; 3],
            &'a mut [i32; 3],
            &'a mut [*mut u8; 3],
            &'a mut [i32; 3],
        ),
    }

    pub(super) struct RawReconOps {
        pub(super) a: ReconArgs,
    }

    impl RawReconOps {
        // SAFETY: caller guarantees any non-null pointers in `init` are valid and
        // non-aliasing for the operations issued by the corresponding driver.
        #[inline]
        pub(super) unsafe fn new(init: RawInit) -> Self {
            let a = match init {
                RawInit::Xd(xd) => ReconArgs {
                    xd,
                    ..ReconArgs::EMPTY
                },
                RawInit::Inter(cm, xd, ctx) => ReconArgs {
                    cm,
                    xd,
                    ctx,
                    ..ReconArgs::EMPTY
                },
                RawInit::Obmc(cm, xd, obmc_ctxt, above_mbmi) => ReconArgs {
                    cm,
                    xd,
                    obmc_ctxt,
                    above_mbmi,
                    ..ReconArgs::EMPTY
                },
                RawInit::Single(xd, bs, ext_dst0, ext_stride0) => {
                    let (max_w, max_h) = bsize_max_dims(bs);
                    ReconArgs {
                        xd,
                        ext_dst0,
                        ext_stride0,
                        max_w,
                        max_h,
                        ..ReconArgs::EMPTY
                    }
                }
                RawInit::Wedge(xd, bs, ext_dst0, ext_stride0, ext_dst1, ext_stride1) => {
                    let (max_w, max_h) = bsize_max_dims(bs);
                    ReconArgs {
                        xd,
                        ext_dst0,
                        ext_stride0,
                        ext_dst1,
                        ext_stride1,
                        max_w,
                        max_h,
                        ..ReconArgs::EMPTY
                    }
                }
                RawInit::Scaled(cm, xd, comp_pred, mv_ptr, max_w, max_h) => ReconArgs {
                    cm,
                    xd,
                    comp_pred,
                    mv_ptr,
                    max_w,
                    max_h,
                    ..ReconArgs::EMPTY
                },
                RawInit::Ups(ref_ptr, ref_stride, comp_pred, bd, hbd, max_w, max_h) => ReconArgs {
                    ref_ptr,
                    ref_stride,
                    comp_pred,
                    bd,
                    hbd,
                    max_w,
                    max_h,
                    ..ReconArgs::EMPTY
                },
                RawInit::One(comp_pred, mv_ptr, ip) => ReconArgs {
                    comp_pred,
                    mv_ptr,
                    ip,
                    ..ReconArgs::EMPTY
                },
                RawInit::Nonrd(xd, ip, sp) => ReconArgs {
                    xd,
                    ip,
                    sp,
                    ..ReconArgs::EMPTY
                },
                RawInit::ObmcDir(cm, xd, ext_dst0, ext_stride0, ext_stride1, ts) => ReconArgs {
                    cm,
                    xd,
                    ext_dst0,
                    ext_stride0,
                    ext_stride1,
                    ext_dst1: ts.cast(),
                    ..ReconArgs::EMPTY
                },
                RawInit::ObmcSb(cm, xd) => ReconArgs {
                    cm,
                    xd,
                    ..ReconArgs::EMPTY
                },
                RawInit::Avg(comp_pred, pred_ptr) => ReconArgs {
                    comp_pred,
                    pred_ptr,
                    ..ReconArgs::EMPTY
                },
            };
            Self { a }
        }

        // SAFETY: caller guarantees any non-null pointers in `a` are valid for this adapter.
        #[cfg(test)]
        pub(super) unsafe fn from_args(a: ReconArgs) -> Self {
            Self { a }
        }

        fn xd(&mut self) -> &mut MACROBLOCKD {
            let BrwOut::Xd(xd) = recon_brw(self, Brw::Xd) else {
                unreachable!()
            };
            xd
        }

        fn check_mi(&mut self) {
            let BrwOut::Bool(ok) = recon_brw(self, Brw::MiOk) else {
                unreachable!()
            };
            assert!(ok, "recon xd.mi is null");
        }

        fn mi(&mut self) -> &mut MB_MODE_INFO {
            self.check_mi();
            let BrwOut::Mi(m) = recon_brw(self, Brw::Mi) else {
                unreachable!()
            };
            m
        }

        pub(super) fn run_one_pred(&mut self, dst_stride: i32) {
            let (pre, masked) = {
                let BrwOut::Ip(ip) = recon_brw(self, Brw::Ip) else {
                    unreachable!()
                };
                (
                    ip.ref_frame_buf,
                    !(ip.comp_mode == UNIFORM_SINGLE || ip.comp_mode == UNIFORM_COMP),
                )
            };
            let mut sp = core::default_subpel_params();
            recon_ffi(self, Ffi::InitSp(&mut sp, pre.width, pre.height));
            let off = core::subpel_src_offset(sp.pos_x, sp.pos_y, pre.stride);
            recon_ffi(
                self,
                Ffi::MakePred(off, pre.stride, dst_stride, masked, &sp),
            );
        }

        pub(super) fn run_nonrd(&mut self) {
            let (pre, pw, ph) = {
                let xd = self.xd();
                let pd = &xd.plane[0];
                (pd.pre[0], i32::from(pd.width), i32::from(pd.height))
            };
            let (px, py) = {
                let BrwOut::Sp(sp) = recon_brw(self, Brw::Sp) else {
                    unreachable!()
                };
                (sp.pos_x, sp.pos_y)
            };
            let fl = self.mi().interp_filters.as_filters;
            {
                let BrwOut::Ip(ip) = recon_brw(self, Brw::Ip) else {
                    unreachable!()
                };
                ip.ref_frame_buf = pre;
            }
            recon_ffi(self, Ffi::NonrdInit(&fl, pw, ph));
            recon_ffi(
                self,
                Ffi::NonrdPred(core::subpel_src_offset(px, py, pre.stride)),
            );
        }

        pub(super) fn run_obmc_dir(&mut self, left: bool) {
            let (avail, far) = {
                let xd = self.xd();
                if left {
                    (xd.left_available, xd.mb_to_bottom_edge)
                } else {
                    (xd.up_available, xd.mb_to_right_edge)
                }
            };
            if !avail {
                return;
            }
            let bs = self.mi().bsize as usize;
            let n = if left {
                max_neighbor_obmc[mi_size_high_log2[bs] as usize]
            } else {
                max_neighbor_obmc[mi_size_wide_log2[bs] as usize]
            };
            let mut c = build_prediction_ctxt {
                cm: self.a.cm,
                tmp_buf: self.a.ext_dst0,
                tmp_width: self.a.ext_stride0,
                tmp_height: self.a.ext_stride1,
                tmp_stride: self.a.ext_dst1.cast(),
                mb_to_far_edge: far,
                dcb: null_mut(),
            };
            recon_ffi(
                self,
                if left {
                    Ffi::ObmcLf(n, &mut c)
                } else {
                    Ffi::ObmcAb(n, &mut c)
                },
            );
        }

        pub(super) fn run_obmc_sb(&mut self) {
            let np = recon_ffi(self, Ffi::NumPlanes);
            let (mut b1, mut b2) = ([null_mut::<u8>(); 3], [null_mut::<u8>(); 3]);
            let (mut s1, mut s2, mut w1, mut w2, mut h1, mut h2) = (
                [MAX_SB_SIZE; 3],
                [MAX_SB_SIZE; 3],
                [MAX_SB_SIZE; 3],
                [MAX_SB_SIZE; 3],
                [MAX_SB_SIZE; 3],
                [MAX_SB_SIZE; 3],
            );
            recon_ffi(self, Ffi::ObmcSetup(&mut b1, &mut b2));
            recon_ffi(self, Ffi::ObmcAbCall(&mut b1, &mut w1, &mut h1, &mut s1));
            recon_ffi(self, Ffi::ObmcLfCall(&mut b2, &mut w2, &mut h2, &mut s2));
            recon_ffi(self, Ffi::ObmcDstPl(np));
            recon_ffi(self, Ffi::ObmcFinal(&mut b1, &mut s1, &mut b2, &mut s2));
        }

        pub(super) fn run_scaled(&mut self, mr: i32, mc: i32, w: i32, h: i32) -> bool {
            if self.a.xd.is_null() {
                return false;
            }
            let BrwOut::Mv(mv) = recon_brw(self, Brw::Mv) else {
                unreachable!()
            };
            core::upsampled_pred_scaled_safe(self, mr, mc, mv, w, h)
        }

        pub(super) fn run_avg8(&mut self, w: i32, h: i32) {
            let n = (w * h) as usize;
            if n > 0 {
                let BrwOut::Avg8(c, p) = recon_brw(self, Brw::Avg8(n)) else {
                    unreachable!()
                };
                core::avg_pred_u8(c, p);
            }
        }

        pub(super) fn run_avg16(&mut self, w: i32, h: i32) {
            let n = (w * h) as usize;
            if n > 0 {
                let BrwOut::Avg16(c, p) = recon_brw(self, Brw::Avg16(n)) else {
                    unreachable!()
                };
                core::avg_pred_u16(c, p);
            }
        }
    }

    impl ReconOps for RawReconOps {
        #[inline]
        fn xd_meta(&mut self) -> XdMeta {
            assert!(!self.a.xd.is_null(), "recon xd is null");
            let xd = self.xd();
            XdMeta {
                is_chroma_ref: xd.is_chroma_ref,
                bd: xd.bd,
                mi_row: xd.mi_row,
                mi_col: xd.mi_col,
                tmp_conv_dst: xd.tmp_conv_dst,
                width: [
                    i32::from(xd.plane[0].width),
                    i32::from(xd.plane[1].width),
                    i32::from(xd.plane[2].width),
                ],
                height: [
                    i32::from(xd.plane[0].height),
                    i32::from(xd.plane[1].height),
                    i32::from(xd.plane[2].height),
                ],
                ss_x: [
                    xd.plane[0].subsampling_x,
                    xd.plane[1].subsampling_x,
                    xd.plane[2].subsampling_x,
                ],
                ss_y: [
                    xd.plane[0].subsampling_y,
                    xd.plane[1].subsampling_y,
                    xd.plane[2].subsampling_y,
                ],
            }
        }

        #[inline]
        fn mi_meta(&mut self) -> MiMeta {
            assert!(!self.a.xd.is_null(), "recon xd is null");
            let m = self.mi();
            MiMeta {
                bsize: m.bsize,
                mode: m.mode,
                ref_frame: m.ref_frame,
                use_intrabc: m.use_intrabc() != 0,
                comp_type: m.interinter_comp.type_0,
            }
        }

        #[inline]
        fn ffi(&mut self, op: F<'_>) -> i32 {
            let (xd_p, cm_p) = (self.a.xd, self.a.cm);
            let check_fp = |f: UpsampledFilterRef| match f {
                UpsampledFilterRef::Tap4(i) => {
                    assert!(i < 4, "av1_interp_4tap index out of bounds")
                }
                UpsampledFilterRef::Full(i) => {
                    assert!(i < 5, "av1_interp_filter_params_list index out of bounds")
                }
            };
            match op {
                F::IsSub8x8(pl, bs, ib) => {
                    assert!(
                        !xd_p.is_null()
                            && (0..3).contains(&pl)
                            && (bs as usize) < BLOCK_SIZES_ALL as usize
                    );
                    self.check_mi();
                    recon_ffi(self, Ffi::Sub8(pl, bs, ib))
                }
                F::IsCurBufHbd => {
                    assert!(!xd_p.is_null(), "recon xd is null");
                    recon_ffi(self, Ffi::Hbd)
                }
                F::SyncWedgeSegMask => {
                    assert!(!xd_p.is_null(), "recon xd is null");
                    self.check_mi();
                    let _ = recon_brw(self, Brw::SyncMask);
                    0
                }
                F::ObmcAboveBsize => {
                    assert!(!self.a.above_mbmi.is_null(), "recon above_mbmi is null");
                    let BrwOut::Mi(ab) = recon_brw(self, Brw::Above) else {
                        unreachable!()
                    };
                    ab.bsize as i32
                }
                F::FilterTaps(f) => {
                    check_fp(f);
                    let BrwOut::I32(t) = recon_brw(self, Brw::Taps(f)) else {
                        unreachable!()
                    };
                    t
                }
                F::Sub8x8Pred(pl, row, col, y, x, bw, bh, px, py, ib, cp) => {
                    assert!(
                        !xd_p.is_null()
                            && !cm_p.is_null()
                            && (1..3).contains(&pl)
                            && (-1..=0).contains(&row)
                            && (-1..=0).contains(&col)
                            && bw > 0
                            && bh > 0
                            && bw <= MAX_SB_SIZE
                            && bh <= MAX_SB_SIZE
                            && x >= 0
                            && y >= 0
                    );
                    let pu = pl as usize;
                    let (mi_st, ds, sx, sy, bd) = {
                        let xd = self.xd();
                        let pd = &xd.plane[pu];
                        assert!(
                            !pd.dst.buf.is_null()
                                && x.checked_add(bw).is_some_and(|e| e <= i32::from(pd.width))
                                && y.checked_add(bh).is_some_and(|e| e <= i32::from(pd.height))
                        );
                        (
                            xd.mi_stride,
                            pd.dst.stride,
                            pd.subsampling_x,
                            pd.subsampling_y,
                            xd.bd,
                        )
                    };
                    let mio = row
                        .checked_mul(mi_st)
                        .and_then(|v| v.checked_add(col))
                        .expect("sub8x8 mi off") as isize;
                    let BrwOut::Bool(ok) = recon_brw(self, Brw::SubMiOk(mio)) else {
                        unreachable!()
                    };
                    assert!(ok, "sub8x8 mi is null");
                    let (rf, fl, mv) = {
                        let BrwOut::Mi(m) = recon_brw(self, Brw::SubMi(mio)) else {
                            unreachable!()
                        };
                        (m.ref_frame[0], m.interp_filters, m.mv[0].as_mv)
                    };
                    let hb = recon_ffi(self, Ffi::Hbd);
                    let BrwOut::Pre(pre) = recon_brw(self, Brw::RefPre(rf, pu)) else {
                        unreachable!()
                    };
                    let mut p = core::default_inter_pred_params();
                    recon_ffi(
                        self,
                        Ffi::S8(
                            rf,
                            (bw, bh, py + y, px + x, sx, sy),
                            (bd, hb, ib),
                            &pre,
                            fl,
                            &mut p,
                        ),
                    );
                    p.conv_params = cp;
                    let off = ds
                        .checked_mul(y)
                        .and_then(|v| v.checked_add(x))
                        .expect("sub8x8 dst off") as isize;
                    recon_ffi(self, Ffi::OneDst(pu, off, &mv, &mut p));
                    0
                }
                F::BuildPred(r) => {
                    assert!(
                        !xd_p.is_null()
                            && (0..3).contains(&r.plane)
                            && (0..2).contains(&r.ref_idx)
                            && r.bw > 0
                            && r.bh > 0
                            && r.bw <= MAX_SB_SIZE
                            && r.bh <= MAX_SB_SIZE
                    );
                    let ib = match r.kind {
                        PredKind::BigInter { is_intrabc, .. } => {
                            assert!(!cm_p.is_null(), "recon cm is null");
                            is_intrabc
                        }
                        PredKind::LumaOnly => {
                            assert!(r.plane == 0);
                            0
                        }
                        PredKind::Obmc { .. } => {
                            assert!(!cm_p.is_null() && !self.a.above_mbmi.is_null());
                            0
                        }
                        PredKind::SingleBuf => {
                            assert!(
                                !self.a.ext_dst0.is_null()
                                    && !self.a.ext_stride0.is_null()
                                    && r.bw <= self.a.max_w
                                    && r.bh <= self.a.max_h
                            );
                            0
                        }
                        PredKind::Scaled { is_intrabc, .. } => {
                            assert!(
                                !cm_p.is_null()
                                    && !self.a.comp_pred.is_null()
                                    && r.bw <= self.a.max_w
                                    && r.bh <= self.a.max_h
                            );
                            is_intrabc
                        }
                    };
                    let (pu, ri) = (r.plane as usize, r.ref_idx as usize);
                    let (bs, lw, comp, rf_ri, mi_fl, mv_ri, mv0) = {
                        let m = self.mi();
                        (
                            m.bsize,
                            m.motion_mode == WARPED_CAUSAL as u8,
                            m.interinter_comp,
                            m.ref_frame[ri],
                            m.interp_filters,
                            m.mv[ri].as_mv,
                            m.mv[0].as_mv,
                        )
                    };
                    if let PredKind::Obmc { dir } = r.kind {
                        if recon_ffi(self, Ffi::SkipObmc(bs, pu, dir)) != 0 {
                            return 0;
                        }
                    }
                    let (seg_mask, sx, sy, bd) = {
                        let xd = self.xd();
                        let pd = &xd.plane[pu];
                        if matches!(r.kind, PredKind::BigInter { .. } | PredKind::LumaOnly) {
                            assert!(
                                !pd.dst.buf.is_null()
                                    && pd.dst.stride >= r.bw
                                    && r.bw <= i32::from(pd.width)
                                    && r.bh <= i32::from(pd.height)
                            );
                        } else if matches!(r.kind, PredKind::Obmc { .. }) {
                            assert!(!pd.dst.buf.is_null() && pd.dst.stride >= r.bw);
                        }
                        (xd.seg_mask, pd.subsampling_x, pd.subsampling_y, xd.bd)
                    };
                    if matches!(r.kind, PredKind::Scaled { .. }) {
                        let sc = recon_ffi(
                            self,
                            if ib != 0 {
                                Ffi::ScaledId
                            } else {
                                Ffi::ScaledRef(ri)
                            },
                        );
                        if sc == 0 {
                            return 0;
                        }
                    }
                    let (ab_fl, ab_mv) = if matches!(r.kind, PredKind::Obmc { .. }) {
                        let BrwOut::Mi(ab) = recon_brw(self, Brw::Above) else {
                            unreachable!()
                        };
                        (ab.interp_filters, ab.mv[0].as_mv)
                    } else {
                        (mi_fl, mv0)
                    };
                    let fl = match r.kind {
                        PredKind::Obmc { .. } => ab_fl,
                        PredKind::Scaled { .. } => av1_broadcast_interp_filter(EIGHTTAP_REGULAR),
                        _ => mi_fl,
                    };
                    let hb = recon_ffi(self, Ffi::Hbd);
                    let mut p = core::default_inter_pred_params();
                    let g = (r.bw, r.bh, r.pre_y, r.pre_x, sx, sy);
                    recon_ffi(
                        self,
                        if ib != 0 {
                            Ffi::BigIbc(pu, g, (bd, hb), fl, &mut p)
                        } else {
                            Ffi::BigRef(pu, ri, g, (bd, hb), fl, &mut p)
                        },
                    );
                    p.conv_params = r.conv_params;
                    let make_wp = |s: &mut Self| {
                        let BrwOut::Wm(wt) = recon_brw(s, Brw::GmType(rf_ri)) else {
                            unreachable!()
                        };
                        let m = s.mi();
                        WarpTypesAllowed {
                            global_warp_allowed: is_global_mv_block(m, wt),
                            local_warp_allowed: i32::from(lw),
                        }
                    };
                    match r.kind {
                        PredKind::BigInter {
                            build_for_obmc: bo,
                            is_compound: ic,
                            is_masked: im,
                            ..
                        } => {
                            if ic != 0 {
                                recon_ffi(self, Ffi::CompMode(&mut p));
                            }
                            recon_ffi(
                                self,
                                Ffi::DistWtd(
                                    ic,
                                    &mut p.conv_params.fwd_offset,
                                    &mut p.conv_params.bck_offset,
                                    &mut p.conv_params.use_dist_wtd_comp_avg,
                                ),
                            );
                            if bo == 0 {
                                let wp = make_wp(self);
                                recon_ffi(self, Ffi::Warp(&wp, r.ref_idx, &mut p));
                            }
                            if im {
                                p.sb_type = bs;
                                p.mask_comp = comp;
                                if r.ref_idx == 1 {
                                    p.conv_params.do_average = 0;
                                    p.comp_mode = MASK_COMP;
                                }
                                p.mask_comp.seg_mask = seg_mask;
                            }
                            recon_ffi(self, Ffi::OneDst(pu, 0, &mv_ri, &mut p));
                        }
                        PredKind::LumaOnly => {
                            recon_ffi(self, Ffi::OneDst(pu, 0, &mv0, &mut p));
                        }
                        PredKind::Obmc { .. } => {
                            recon_ffi(self, Ffi::OneDst(pu, 0, &ab_mv, &mut p));
                        }
                        PredKind::SingleBuf => {
                            let BrwOut::Bool(ok) =
                                recon_brw(self, Brw::Ext0Ok(r.plane as isize, r.bw))
                            else {
                                unreachable!()
                            };
                            assert!(ok);
                            let wp = make_wp(self);
                            recon_ffi(self, Ffi::Warp(&wp, r.ref_idx, &mut p));
                            recon_ffi(self, Ffi::OneSingle(r.plane as isize, &mv_ri, &mut p));
                        }
                        PredKind::Scaled { mv, .. } => {
                            recon_ffi(self, Ffi::OneScaled(r.bw, &mv, &mut p));
                        }
                    }
                    1
                }
                F::InterIntra(pl, bs) => {
                    assert!(
                        !cm_p.is_null()
                            && !xd_p.is_null()
                            && (0..3).contains(&pl)
                            && (bs as usize) < BLOCK_SIZES_ALL as usize
                    );
                    let pu = pl as usize;
                    let dc = {
                        let xd = self.xd();
                        assert!(!xd.plane[pu].dst.buf.is_null());
                        BUFFER_SET {
                            plane: [
                                xd.plane[0].dst.buf,
                                xd.plane[1].dst.buf,
                                xd.plane[2].dst.buf,
                            ],
                            stride: [
                                xd.plane[0].dst.stride,
                                xd.plane[1].dst.stride,
                                xd.plane[2].dst.stride,
                            ],
                        }
                    };
                    recon_ffi(self, Ffi::InterIntra(pu, bs, &dc));
                    0
                }
                F::ObmcSetupDst(pl, rb, rr, rc) => {
                    assert!(
                        !xd_p.is_null()
                            && !self.a.obmc_ctxt.is_null()
                            && (0..3).contains(&pl)
                            && (rb as usize) < BLOCK_SIZES_ALL as usize
                    );
                    {
                        let BrwOut::Obmc(c) = recon_brw(self, Brw::Obmc) else {
                            unreachable!()
                        };
                        assert!(
                            !c.tmp_buf.is_null()
                                && !c.tmp_width.is_null()
                                && !c.tmp_height.is_null()
                                && !c.tmp_stride.is_null()
                        );
                    }
                    let pu = pl as usize;
                    let (sx, sy) = {
                        let xd = self.xd();
                        (xd.plane[pu].subsampling_x, xd.plane[pu].subsampling_y)
                    };
                    recon_ffi(self, Ffi::ObmcDst(pu, rb, rr, rc, sx, sy));
                    0
                }
                F::ObmcSetupPre(rr, rc, np) => {
                    assert!(
                        !xd_p.is_null()
                            && !cm_p.is_null()
                            && !self.a.above_mbmi.is_null()
                            && (1..=3).contains(&np)
                    );
                    let rf = {
                        let BrwOut::Mi(ab) = recon_brw(self, Brw::Above) else {
                            unreachable!()
                        };
                        ab.ref_frame[0]
                    };
                    let _ = recon_brw(self, Brw::SetSf0(rf));
                    let BrwOut::Bool(valid) = recon_brw(self, Brw::ValidSf0) else {
                        unreachable!()
                    };
                    if !valid {
                        recon_ffi(self, Ffi::BadScale);
                    }
                    recon_ffi(self, Ffi::ObmcPre(rf, rr, rc, np));
                    0
                }
                F::Wedge(k, pl, st, w, h, sw, sh, ms, hbd) => {
                    assert!(
                        !xd_p.is_null()
                            && !self.a.ext_dst0.is_null()
                            && !self.a.ext_stride0.is_null()
                            && (0..=2).contains(&k)
                            && (0..3).contains(&pl)
                            && (st as usize) < BLOCK_SIZES_ALL as usize
                            && w > 0
                            && h > 0
                            && w <= self.a.max_w
                            && h <= self.a.max_h
                            && w <= MAX_SB_SIZE
                            && h <= MAX_SB_SIZE
                    );
                    assert_eq!(hbd, recon_ffi(self, Ffi::Hbd) != 0, "Wedge hbd mismatch");
                    let pu = pl as usize;
                    let bd = {
                        let xd = self.xd();
                        assert!(!xd.plane[pu].dst.buf.is_null() && xd.plane[pu].dst.stride >= w);
                        xd.bd
                    };
                    let BrwOut::Bool(ok0) = recon_brw(self, Brw::Ext0Ok(pl as isize, w)) else {
                        unreachable!()
                    };
                    assert!(ok0);
                    if k == 2 {
                        recon_ffi(
                            self,
                            if hbd {
                                Ffi::WCopy16(pu, w, h)
                            } else {
                                Ffi::WCopy8(pu, w, h)
                            },
                        );
                    } else {
                        assert!(!self.a.ext_dst1.is_null() && !self.a.ext_stride1.is_null());
                        let BrwOut::Bool(ok1) = recon_brw(self, Brw::Ext1Ok(pl as isize, w)) else {
                            unreachable!()
                        };
                        assert!(ok1);
                        let (m_bs, ic_type, sm, mt) = {
                            let m = self.mi();
                            (
                                m.bsize,
                                m.interinter_comp.type_0,
                                m.interinter_comp.seg_mask,
                                m.interinter_comp.mask_type,
                            )
                        };
                        assert_eq!(st, m_bs, "Wedge sb_type mismatch with mbmi.bsize");
                        if k == 0 {
                            assert!(
                                pl == 0 && u32::from(ic_type) == COMPOUND_DIFFWTD && !sm.is_null(),
                                "Wedge diffwtd mask op requires plane 0 COMPOUND_DIFFWTD with non-null seg_mask"
                            );
                            recon_ffi(
                                self,
                                if hbd {
                                    Ffi::WMask16(pu, sm, mt, w, h, bd)
                                } else {
                                    Ffi::WMask8(pu, sm, mt, w, h)
                                },
                            );
                        } else {
                            let (exp_sw, exp_sh, exp_ms) = core::masked_compound_params(st, w, h);
                            assert!(
                                sw == exp_sw
                                    && sh == exp_sh
                                    && ms == exp_ms
                                    && (w << sw) <= i32::from(block_size_wide[st as usize])
                                    && (h << sh) <= i32::from(block_size_high[st as usize]),
                                "Wedge subsampling or mask stride out of bounds"
                            );
                            assert!(
                                is_masked_compound_type(ic_type) != 0,
                                "Wedge blend requires masked compound type"
                            );
                            let BrwOut::Bool(mok) = recon_brw(self, Brw::MaskOk(st)) else {
                                unreachable!()
                            };
                            assert!(mok, "Wedge compound type mask is null");
                            recon_ffi(
                                self,
                                if hbd {
                                    Ffi::WBlend16(pu, st, (ms, w, h, sw, sh), bd)
                                } else {
                                    Ffi::WBlend8(pu, st, (ms, w, h, sw, sh))
                                },
                            );
                        }
                    }
                    0
                }
                F::Upsampled(plan, fl, w, h, hbd) => {
                    check_fp(fl);
                    assert_eq!(
                        hbd, self.a.hbd,
                        "Upsampled hbd mismatch with adapter buffers"
                    );
                    assert!(
                        !self.a.ref_ptr.is_null()
                            && !self.a.comp_pred.is_null()
                            && self.a.ref_stride >= w
                            && w > 0
                            && h > 0
                            && w <= self.a.max_w
                            && h <= self.a.max_h
                            && w <= MAX_SB_SIZE
                            && h <= MAX_SB_SIZE
                    );
                    match plan {
                        UpsampledPlan::Copy => {
                            recon_ffi(
                                self,
                                if hbd {
                                    Ffi::UCopy16(w, h)
                                } else {
                                    Ffi::UCopy8(w, h)
                                },
                            );
                        }
                        UpsampledPlan::Horiz { subpel_x } => {
                            assert!((0..16).contains(&subpel_x));
                            recon_ffi(
                                self,
                                if hbd {
                                    Ffi::UH16(fl, subpel_x, 0, w, h, w as isize)
                                } else {
                                    Ffi::UH8(fl, subpel_x, 0, w, h, w as isize)
                                },
                            );
                        }
                        UpsampledPlan::Vert { subpel_y } => {
                            assert!((0..16).contains(&subpel_y));
                            recon_ffi(
                                self,
                                if hbd {
                                    Ffi::UV16(fl, subpel_y, 0, w, h)
                                } else {
                                    Ffi::UV8(fl, subpel_y, 0, w, h)
                                },
                            );
                        }
                        UpsampledPlan::Both {
                            subpel_x,
                            subpel_y,
                            intermediate_height: ih,
                            tap_offset: to,
                        } => {
                            let BrwOut::I32(taps) = recon_brw(self, Brw::Taps(fl)) else {
                                unreachable!()
                            };
                            assert!(
                                (0..16).contains(&subpel_x)
                                    && (0..16).contains(&subpel_y)
                                    && (0..=4).contains(&to)
                                    && ih >= h
                                    && ih <= h + 2 * to + 2
                                    && ih <= MAX_SB_SIZE * 2 + 32
                                    && to == (taps >> 1) - 1
                                    && ih == (((h - 1) * 8 + (subpel_y >> 1)) >> 3) + taps,
                                "Upsampled Both plan parameters mismatch filter taps"
                            );
                            let ro = -self
                                .a
                                .ref_stride
                                .checked_mul(to)
                                .expect("upsampled ref off")
                                as isize;
                            let toff =
                                MAX_SB_SIZE.checked_mul(to).expect("upsampled tmp off") as isize;
                            recon_ffi(
                                self,
                                if hbd {
                                    Ffi::UH16(fl, subpel_x, ro, w, ih, MAX_SB_SIZE as isize)
                                } else {
                                    Ffi::UH8(fl, subpel_x, ro, w, ih, MAX_SB_SIZE as isize)
                                },
                            );
                            recon_ffi(
                                self,
                                if hbd {
                                    Ffi::UV16(fl, subpel_y, toff, w, h)
                                } else {
                                    Ffi::UV8(fl, subpel_y, toff, w, h)
                                },
                            );
                        }
                    }
                    0
                }
            }
        }
    }
}

// SAFETY: caller guarantees `dst` has room for `ip`'s block dimensions at
// `dst_stride`, `src_mv` is valid, and `ip` has a valid reference buffer.
pub unsafe extern "C-unwind" fn av1_enc_build_one_inter_predictor(
    d: *mut u8,
    ds: i32,
    mv: *const MV,
    ip: *mut InterPredParams,
) {
    use raw_recon::{RawInit as I, RawReconOps as O};
    O::new(I::One(d, mv, ip)).run_one_pred(ds);
}

// SAFETY: caller guarantees `xd` has valid luma plane destination, reference
// plane `pre[0]`, `block_ref_scale_factors[0]`, `mi[0]`, and `tmp_conv_dst`.
pub unsafe extern "C-unwind" fn av1_enc_build_inter_predictor_y(
    xd: *mut MACROBLOCKD,
    r: i32,
    c: i32,
) {
    use raw_recon::{RawInit as I, RawReconOps as O};
    core::build_inter_predictor_y_safe(&mut O::new(I::Xd(xd)), r, c);
}

// SAFETY: caller guarantees `xd`, `ip`, and `sp` are valid and `xd->plane[0].pre[0]`
// covers the subpel position in `sp`.
pub unsafe extern "C-unwind" fn av1_enc_build_inter_predictor_y_nonrd(
    xd: *mut MACROBLOCKD,
    ip: *mut InterPredParams,
    sp: *const SubpelParams,
) {
    use raw_recon::{RawInit as I, RawReconOps as O};
    O::new(I::Nonrd(xd, ip, sp)).run_nonrd();
}

// SAFETY: caller guarantees `cm` and `xd` are valid for inter prediction over
// `pf..=pt` and `ctx`, if non-null, is a valid `BUFFER_SET`.
pub unsafe extern "C-unwind" fn av1_enc_build_inter_predictor(
    cm: *const AV1_COMMON,
    xd: *mut MACROBLOCKD,
    r: i32,
    c: i32,
    ctx: *const BUFFER_SET,
    bs: BLOCK_SIZE,
    pf: i32,
    pt: i32,
) {
    use raw_recon::{RawInit as I, RawReconOps as O};
    core::enc_build_inter_predictor_safe(&mut O::new(I::Inter(cm, xd, ctx)), r, c, bs, pf, pt);
}

// SAFETY: callback invoked by `foreach_overlappable_nb_above` /
// `foreach_overlappable_nb_left` with a valid `xd`, neighbor `am`, and `fc`
// pointing to a live `build_prediction_ctxt`.
unsafe extern "C-unwind" fn build_obmc_prediction(
    xd: *mut MACROBLOCKD,
    rr: i32,
    rc: i32,
    sz: u8,
    dir: i32,
    am: *mut MB_MODE_INFO,
    fc: *mut ::core::ffi::c_void,
    np: i32,
) {
    use raw_recon::{RawInit as I, RawReconOps as O};
    let ct = fc.cast::<build_prediction_ctxt>();
    core::build_obmc_prediction_safe(
        &mut O::new(I::Obmc((*ct).cm, xd, ct, am)),
        rr,
        rc,
        sz,
        dir,
        np,
    );
}

// SAFETY: caller guarantees `cm`, `xd`, and the per-plane `tmp_*` arrays (at
// least `av1_num_planes(cm)` entries) are valid for OBMC above-neighbor prediction.
pub unsafe extern "C-unwind" fn av1_build_prediction_by_above_preds(
    cm: *const AV1_COMMON,
    xd: *mut MACROBLOCKD,
    tb: *mut *mut u8,
    tw: *mut i32,
    th: *mut i32,
    ts: *mut i32,
) {
    use raw_recon::{RawInit as I, RawReconOps as O};
    O::new(I::ObmcDir(cm, xd, tb, tw, th, ts)).run_obmc_dir(false);
}

// SAFETY: caller guarantees `cm`, `xd`, and the per-plane `tmp_*` arrays (at
// least `av1_num_planes(cm)` entries) are valid for OBMC left-neighbor prediction.
pub unsafe extern "C-unwind" fn av1_build_prediction_by_left_preds(
    cm: *const AV1_COMMON,
    xd: *mut MACROBLOCKD,
    tb: *mut *mut u8,
    tw: *mut i32,
    th: *mut i32,
    ts: *mut i32,
) {
    use raw_recon::{RawInit as I, RawReconOps as O};
    O::new(I::ObmcDir(cm, xd, tb, tw, th, ts)).run_obmc_dir(true);
}

// SAFETY: caller guarantees `cm` and `xd` are valid encoder contexts with
// initialized OBMC scratch buffers and `cm->cur_frame`.
pub unsafe extern "C-unwind" fn av1_build_obmc_inter_predictors_sb(
    cm: *const AV1_COMMON,
    xd: *mut MACROBLOCKD,
) {
    use raw_recon::{RawInit as I, RawReconOps as O};
    O::new(I::ObmcSb(cm, xd)).run_obmc_sb();
}

// SAFETY: caller guarantees `xd` is valid and `d0` / `s0` have valid destination
// buffers covering `pf..=pt` for `bs`.
pub unsafe extern "C-unwind" fn av1_build_inter_predictors_for_planes_single_buf(
    xd: *mut MACROBLOCKD,
    bs: BLOCK_SIZE,
    pf: i32,
    pt: i32,
    rf: i32,
    d0: *mut *mut u8,
    s0: *mut i32,
) {
    use raw_recon::{RawInit as I, RawReconOps as O};
    core::build_inter_predictors_for_planes_single_buf_safe(
        &mut O::new(I::Single(xd, bs, d0, s0)),
        bs,
        pf,
        pt,
        rf,
    );
}

// SAFETY: caller guarantees `xd` is valid and `d0`/`d1` (with their strides)
// cover `pf..=pt` for `bs` in the bit-depth convention expected by masked vs non-masked paths.
pub unsafe extern "C-unwind" fn av1_build_wedge_inter_predictor_from_buf(
    xd: *mut MACROBLOCKD,
    bs: BLOCK_SIZE,
    pf: i32,
    pt: i32,
    d0: *mut *mut u8,
    s0: *mut i32,
    d1: *mut *mut u8,
    s1: *mut i32,
) {
    use raw_recon::{RawInit as I, RawReconOps as O};
    core::build_wedge_inter_predictor_from_buf_safe(
        &mut O::new(I::Wedge(xd, bs, d0, s0, d1, s1)),
        bs,
        pf,
        pt,
    );
}

// SAFETY: caller guarantees either `xd` is null or `xd`, `cm`, `mv`, and `cp`
// (at stride `w` for `h` rows) are valid for scaled inter prediction.
pub unsafe extern "C-unwind" fn aom_upsampled_pred_scaled(
    xd: *mut MACROBLOCKD,
    cm: *const AV1_COMMON,
    mr: i32,
    mc: i32,
    mv: *const MV,
    cp: *mut u8,
    w: i32,
    h: i32,
) -> bool {
    use raw_recon::{RawInit as I, RawReconOps as O};
    O::new(I::Scaled(cm, xd, cp, mv, w, h)).run_scaled(mr, mc, w, h)
}

// SAFETY: caller guarantees `r` has sufficient filter padding around `w x h` at `rs`,
// `cp` has room for `w * h` (or `intermediate_height * MAX_SB_SIZE` when both subpel
// offsets are nonzero), and if `xd` is non-null, `xd`, `cm`, and `mv` are valid.
pub unsafe extern "C-unwind" fn aom_upsampled_pred_c(
    xd: *mut MACROBLOCKD,
    cm: *const AV1_COMMON,
    mr: i32,
    mc: i32,
    mv: *const MV,
    cp: *mut u8,
    w: i32,
    h: i32,
    sx: i32,
    sy: i32,
    r: *const u8,
    rs: i32,
    ss: i32,
) {
    use raw_recon::{RawInit as I, RawReconOps as O};
    if !aom_upsampled_pred_scaled(xd, cm, mr, mc, mv, cp, w, h) {
        core::upsampled_pred_safe(
            &mut O::new(I::Ups(r, rs, cp, 0, false, w, h)),
            w,
            h,
            sx,
            sy,
            ss,
            false,
        );
    }
}

// SAFETY: caller guarantees the preconditions of `aom_upsampled_pred_c`, and
// `pred` points to `w * h` initialized `u8` samples not aliasing `cp`.
pub unsafe extern "C-unwind" fn aom_comp_avg_upsampled_pred_c(
    xd: *mut MACROBLOCKD,
    cm: *const AV1_COMMON,
    mr: i32,
    mc: i32,
    mv: *const MV,
    cp: *mut u8,
    pred: *const u8,
    w: i32,
    h: i32,
    sx: i32,
    sy: i32,
    r: *const u8,
    rs: i32,
    ss: i32,
) {
    use raw_recon::{RawInit as I, RawReconOps as O};
    aom_upsampled_pred_c(xd, cm, mr, mc, mv, cp, w, h, sx, sy, r, rs, ss);
    O::new(I::Avg(cp, pred)).run_avg8(w, h);
}

// SAFETY: caller guarantees the preconditions of `aom_upsampled_pred_c`, plus
// `pred` covers `w * h` samples and `m` covers `h` rows of `w` weights at `ms`.
pub unsafe extern "C-unwind" fn aom_comp_mask_upsampled_pred(
    xd: *mut MACROBLOCKD,
    cm: *const AV1_COMMON,
    mr: i32,
    mc: i32,
    mv: *const MV,
    cp: *mut u8,
    pred: *const u8,
    w: i32,
    h: i32,
    sx: i32,
    sy: i32,
    r: *const u8,
    rs: i32,
    m: *const u8,
    ms: i32,
    inv: i32,
    ss: i32,
) {
    aom_upsampled_pred_c(xd, cm, mr, mc, mv, cp, w, h, sx, sy, r, rs, ss);
    aom_comp_mask_pred_c(cp, pred, w, h, cp, w, m, ms, inv);
}

// SAFETY: caller guarantees `r` and `cp` are `CONVERT_TO_BYTEPTR`-encoded pointers
// to 16-bit sample buffers with the padding and capacity required by
// `aom_upsampled_pred_c`, and `xd`, `cm`, `mv` are valid when `xd` is non-null.
pub unsafe extern "C-unwind" fn aom_highbd_upsampled_pred_c(
    xd: *mut MACROBLOCKD,
    cm: *const AV1Common,
    mr: i32,
    mc: i32,
    mv: *const MV,
    cp: *mut u8,
    w: i32,
    h: i32,
    sx: i32,
    sy: i32,
    r: *const u8,
    rs: i32,
    bd: i32,
    ss: i32,
) {
    use raw_recon::{RawInit as I, RawReconOps as O};
    if !aom_upsampled_pred_scaled(xd, cm, mr, mc, mv, cp, w, h) {
        core::upsampled_pred_safe(
            &mut O::new(I::Ups(r, rs, cp, bd, true, w, h)),
            w,
            h,
            sx,
            sy,
            ss,
            true,
        );
    }
}

// SAFETY: caller guarantees the preconditions of `aom_highbd_upsampled_pred_c`,
// and `pred` is a `CONVERT_TO_BYTEPTR`-encoded pointer to `w * h` initialized
// `u16` samples not aliasing `cp`.
pub unsafe extern "C-unwind" fn aom_highbd_comp_avg_upsampled_pred_c(
    xd: *mut MACROBLOCKD,
    cm: *const AV1Common,
    mr: i32,
    mc: i32,
    mv: *const MV,
    cp: *mut u8,
    pred: *const u8,
    w: i32,
    h: i32,
    sx: i32,
    sy: i32,
    r: *const u8,
    rs: i32,
    bd: i32,
    ss: i32,
) {
    use raw_recon::{RawInit as I, RawReconOps as O};
    aom_highbd_upsampled_pred_c(xd, cm, mr, mc, mv, cp, w, h, sx, sy, r, rs, bd, ss);
    O::new(I::Avg(cp, pred)).run_avg16(w, h);
}

// SAFETY: caller guarantees the preconditions of `aom_highbd_upsampled_pred_c`,
// plus `pred` covers `w * h` `u16` samples (`CONVERT_TO_BYTEPTR`-encoded) and
// `m` covers `h` rows of `w` weights at `ms`.
pub unsafe extern "C-unwind" fn aom_highbd_comp_mask_upsampled_pred(
    xd: *mut MACROBLOCKD,
    cm: *const AV1Common,
    mr: i32,
    mc: i32,
    mv: *const MV,
    cp: *mut u8,
    pred: *const u8,
    w: i32,
    h: i32,
    sx: i32,
    sy: i32,
    r: *const u8,
    rs: i32,
    m: *const u8,
    ms: i32,
    inv: i32,
    bd: i32,
    ss: i32,
) {
    aom_highbd_upsampled_pred_c(xd, cm, mr, mc, mv, cp, w, h, sx, sy, r, rs, bd, ss);
    aom_highbd_comp_mask_pred_c(cp, pred, w, h, cp, w, m, ms, inv);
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

    #[test]
    fn raw_recon_rejects_null_and_mismatched_adapter_ops_miri_clean() {
        use super::core::{
            PredKind, PredReq, ReconFfi, ReconOps, UpsampledFilterRef, UpsampledPlan,
        };

        let mut xd: Box<MACROBLOCKD> = unsafe { Box::new_zeroed().assume_init() };

        // Probe 6: mi_meta with null xd.mi.
        let mut xd_ops = unsafe {
            raw_recon::RawReconOps::from_args(raw_recon::ReconArgs {
                xd: &raw mut *xd,
                ..raw_recon::ReconArgs::EMPTY
            })
        };
        let p6 = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _ = xd_ops.mi_meta();
        }));
        assert!(p6.is_err());

        // Probe 7: ObmcAboveBsize on for_xd (above_mbmi is null).
        let p7 = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _ = xd_ops.ffi(ReconFfi::ObmcAboveBsize);
        }));
        assert!(p7.is_err());

        // Extra: BuildPred(SingleBuf) with null ext_dst0 on for_xd.
        let req = PredReq {
            plane: 0,
            ref_idx: 0,
            bw: 8,
            bh: 8,
            pre_x: 0,
            pre_y: 0,
            conv_params: crate::av1::common::convolve::get_conv_params(0, 0, 8),
            kind: PredKind::SingleBuf,
        };
        let p_single = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _ = xd_ops.ffi(ReconFfi::BuildPred(&req));
        }));
        assert!(p_single.is_err());

        // Probe 8: IsCurBufHbd on for_upsampled (xd is null), plus Round 2 Probes 5, 6, 7.
        let ref_buf = [0_u8; 64];
        let mut comp_buf = [0_u8; 64];
        let mut ups_ops = unsafe {
            raw_recon::RawReconOps::from_args(raw_recon::ReconArgs {
                ref_ptr: ref_buf.as_ptr(),
                ref_stride: 8,
                comp_pred: comp_buf.as_mut_ptr(),
                bd: 8,
                hbd: false,
                max_w: 8,
                max_h: 8,
                ..raw_recon::ReconArgs::EMPTY
            })
        };
        let p8 = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _ = ups_ops.ffi(ReconFfi::IsCurBufHbd);
        }));
        assert!(p8.is_err());
        // Round 2 Probe 5: FilterTaps(Full(1000)) OOB filter table index.
        let r2_p5 = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _ = ups_ops.ffi(ReconFfi::FilterTaps(UpsampledFilterRef::Full(1000)));
        }));
        assert!(r2_p5.is_err());
        // Round 2 Probe 6: Upsampled with forged intermediate_height = 4096.
        let r2_p6 = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _ = ups_ops.ffi(ReconFfi::Upsampled(
                UpsampledPlan::Both {
                    subpel_x: 4,
                    subpel_y: 4,
                    intermediate_height: 4096,
                    tap_offset: 3,
                },
                UpsampledFilterRef::Full(0),
                8,
                8,
                false,
            ));
        }));
        assert!(r2_p6.is_err());
        // Round 2 Probe 7: Upsampled(..., hbd = true) on 8-bit adapter buffers.
        let r2_p7 = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _ = ups_ops.ffi(ReconFfi::Upsampled(
                UpsampledPlan::Copy,
                UpsampledFilterRef::Tap4(0),
                8,
                8,
                true,
            ));
        }));
        assert!(r2_p7.is_err());
        let p_ups_oob = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _ = ups_ops.ffi(ReconFfi::Upsampled(
                UpsampledPlan::Copy,
                UpsampledFilterRef::Tap4(0),
                64,
                64,
                false,
            ));
        }));
        assert!(p_ups_oob.is_err());

        // Round 3 Probe F: Wedge with forged mask_stride = 1 << 20 (or mismatched sw/sh).
        let cur_buf: Box<YV12_BUFFER_CONFIG> = unsafe { Box::new_zeroed().assume_init() };
        let mut mi_w: MB_MODE_INFO = unsafe { ::core::mem::zeroed() };
        mi_w.bsize = BLOCK_8X8;
        mi_w.interinter_comp.type_0 = COMPOUND_DIFFWTD as COMPOUND_TYPE;
        let mut seg_mask = [32_u8; 8 * 8];
        mi_w.interinter_comp.seg_mask = seg_mask.as_mut_ptr();
        let mut mi_ptr = &raw mut mi_w;
        let mut dst_w = [0_u8; 8 * 8];
        let mut src0_w = [0_u8; 8 * 8];
        let mut src1_w = [0_u8; 8 * 8];
        let mut ext_d0 = [
            src0_w.as_mut_ptr(),
            ::core::ptr::null_mut(),
            ::core::ptr::null_mut(),
        ];
        let mut ext_d1 = [
            src1_w.as_mut_ptr(),
            ::core::ptr::null_mut(),
            ::core::ptr::null_mut(),
        ];
        let mut ext_s0 = [8_i32; 3];
        let mut ext_s1 = [8_i32; 3];
        xd.cur_buf = &raw const *cur_buf;
        xd.mi = &raw mut mi_ptr;
        xd.plane[0].dst.buf = dst_w.as_mut_ptr();
        xd.plane[0].dst.stride = 8;
        let mut wedge_ops = unsafe {
            let (max_w, max_h) = raw_recon::bsize_max_dims(BLOCK_8X8);
            raw_recon::RawReconOps::from_args(raw_recon::ReconArgs {
                xd: &raw mut *xd,
                ext_dst0: ext_d0.as_mut_ptr(),
                ext_stride0: ext_s0.as_mut_ptr(),
                ext_dst1: ext_d1.as_mut_ptr(),
                ext_stride1: ext_s1.as_mut_ptr(),
                max_w,
                max_h,
                ..raw_recon::ReconArgs::EMPTY
            })
        };
        let r3_pf = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _ = wedge_ops.ffi(ReconFfi::Wedge(1, 0, BLOCK_8X8, 8, 8, 0, 0, 1 << 20, false));
        }));
        assert!(r3_pf.is_err());
        let r3_pf_sub = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _ = wedge_ops.ffi(ReconFfi::Wedge(1, 0, BLOCK_8X8, 8, 8, 1, 0, 8, false));
        }));
        assert!(r3_pf_sub.is_err());
    }
}
