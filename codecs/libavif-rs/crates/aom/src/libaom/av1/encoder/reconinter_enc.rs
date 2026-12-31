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

#[inline]
fn convert_to_byteptr(p: *const u16) -> *mut u8 {
    ((p as usize) >> 1) as *mut u8
}

mod raw_recon {
    use super::core::{
        MiMeta, PredKind, ReconFfi as F, ReconOps, UpsampledFilterRef, UpsampledPlan, XdMeta,
    };
    use super::*;
    use crate::av1::common::blockd::is_masked_compound_type;
    use crate::av1::common::common_data::{block_size_high, block_size_wide};
    use ::core::ptr::{null, null_mut};

    pub(super) struct ReconArgs {
        cm: *const AV1_COMMON,
        xd: *mut MACROBLOCKD,
        ctx: *const BUFFER_SET,
        obmc_ctxt: *const build_prediction_ctxt,
        above_mbmi: *mut MB_MODE_INFO,
        ext_dst0: *mut *mut u8,
        ext_stride0: *mut i32,
        ext_dst1: *mut *mut u8,
        ext_stride1: *mut i32,
        ref_ptr: *const u8,
        ref_stride: i32,
        comp_pred: *mut u8,
        bd: i32,
        hbd: bool,
        max_w: i32,
        max_h: i32,
    }

    impl ReconArgs {
        const EMPTY: Self = Self {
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
            bd: 0,
            hbd: false,
            max_w: 0,
            max_h: 0,
        };
        #[inline]
        pub(super) fn for_xd(xd: *mut MACROBLOCKD) -> Self {
            Self { xd, ..Self::EMPTY }
        }
        #[inline]
        pub(super) fn for_inter(
            cm: *const AV1_COMMON,
            xd: *mut MACROBLOCKD,
            ctx: *const BUFFER_SET,
        ) -> Self {
            Self {
                cm,
                xd,
                ctx,
                ..Self::EMPTY
            }
        }
        #[inline]
        pub(super) fn for_obmc(
            cm: *const AV1_COMMON,
            xd: *mut MACROBLOCKD,
            obmc_ctxt: *const build_prediction_ctxt,
            above_mbmi: *mut MB_MODE_INFO,
        ) -> Self {
            Self {
                cm,
                xd,
                obmc_ctxt,
                above_mbmi,
                ..Self::EMPTY
            }
        }
        #[inline]
        pub(super) fn for_single(
            xd: *mut MACROBLOCKD,
            bsize: BLOCK_SIZE,
            ext_dst0: *mut *mut u8,
            ext_stride0: *mut i32,
        ) -> Self {
            let (max_w, max_h) = if (bsize as usize) < BLOCK_SIZES_ALL as usize {
                (
                    i32::from(block_size_wide[bsize as usize]),
                    i32::from(block_size_high[bsize as usize]),
                )
            } else {
                (0, 0)
            };
            Self {
                xd,
                ext_dst0,
                ext_stride0,
                max_w,
                max_h,
                ..Self::EMPTY
            }
        }
        #[inline]
        pub(super) fn for_wedge(
            xd: *mut MACROBLOCKD,
            bsize: BLOCK_SIZE,
            ext_dst0: *mut *mut u8,
            ext_stride0: *mut i32,
            ext_dst1: *mut *mut u8,
            ext_stride1: *mut i32,
        ) -> Self {
            let (max_w, max_h) = if (bsize as usize) < BLOCK_SIZES_ALL as usize {
                (
                    i32::from(block_size_wide[bsize as usize]),
                    i32::from(block_size_high[bsize as usize]),
                )
            } else {
                (0, 0)
            };
            Self {
                xd,
                ext_dst0,
                ext_stride0,
                ext_dst1,
                ext_stride1,
                max_w,
                max_h,
                ..Self::EMPTY
            }
        }
        #[inline]
        pub(super) fn for_scaled(
            cm: *const AV1_COMMON,
            xd: *mut MACROBLOCKD,
            comp_pred: *mut u8,
            max_w: i32,
            max_h: i32,
        ) -> Self {
            Self {
                cm,
                xd,
                comp_pred,
                max_w,
                max_h,
                ..Self::EMPTY
            }
        }
        #[inline]
        pub(super) fn for_upsampled(
            ref_ptr: *const u8,
            ref_stride: i32,
            comp_pred: *mut u8,
            max_w: i32,
            max_h: i32,
            bd: i32,
            hbd: bool,
        ) -> Self {
            Self {
                ref_ptr,
                ref_stride,
                comp_pred,
                bd,
                hbd,
                max_w,
                max_h,
                ..Self::EMPTY
            }
        }
    }

    pub(super) fn make_obmc_ctxt(
        cm: *const AV1_COMMON,
        tmp_buf: *mut *mut u8,
        tmp_width: *mut i32,
        tmp_height: *mut i32,
        tmp_stride: *mut i32,
        mb_to_far_edge: i32,
    ) -> build_prediction_ctxt {
        build_prediction_ctxt {
            cm,
            tmp_buf,
            tmp_width,
            tmp_height,
            tmp_stride,
            mb_to_far_edge,
            dcb: null_mut(),
        }
    }

    pub(super) struct RawReconOps {
        a: ReconArgs,
    }

    impl RawReconOps {
        // SAFETY: caller guarantees any non-null pointers in `a` are valid and
        // non-aliasing for the operations issued by the corresponding `core::*_safe` driver.
        #[inline]
        pub(super) unsafe fn new(a: ReconArgs) -> Self {
            Self { a }
        }
    }

    impl ReconOps for RawReconOps {
        #[inline]
        fn xd_meta(&mut self) -> XdMeta {
            assert!(!self.a.xd.is_null(), "recon xd is null");
            // SAFETY: `self.a.xd` is non-null and validated in `new`; reads disjoint fields via raw pointers.
            unsafe {
                let xd = self.a.xd;
                let p0 = &raw const (*xd).plane[0];
                let p1 = &raw const (*xd).plane[1];
                let p2 = &raw const (*xd).plane[2];
                XdMeta {
                    is_chroma_ref: (*xd).is_chroma_ref,
                    bd: (*xd).bd,
                    mi_row: (*xd).mi_row,
                    mi_col: (*xd).mi_col,
                    tmp_conv_dst: (*xd).tmp_conv_dst,
                    width: [
                        i32::from((*p0).width),
                        i32::from((*p1).width),
                        i32::from((*p2).width),
                    ],
                    height: [
                        i32::from((*p0).height),
                        i32::from((*p1).height),
                        i32::from((*p2).height),
                    ],
                    ss_x: [
                        (*p0).subsampling_x,
                        (*p1).subsampling_x,
                        (*p2).subsampling_x,
                    ],
                    ss_y: [
                        (*p0).subsampling_y,
                        (*p1).subsampling_y,
                        (*p2).subsampling_y,
                    ],
                }
            }
        }

        #[inline]
        fn mi_meta(&mut self) -> MiMeta {
            assert!(!self.a.xd.is_null(), "recon xd is null");
            // SAFETY: `self.a.xd` is non-null; `(*xd).mi` and `*(*xd).mi` are null-checked before reading fields.
            unsafe {
                let mi_slot = (*self.a.xd).mi;
                assert!(!mi_slot.is_null(), "recon xd.mi is null");
                let mi = *mi_slot;
                assert!(!mi.is_null(), "recon xd.mi[0] is null");
                MiMeta {
                    bsize: (*mi).bsize,
                    mode: (*mi).mode,
                    ref_frame: (*mi).ref_frame,
                    use_intrabc: (*mi).use_intrabc() != 0,
                    comp_type: (*mi).interinter_comp.type_0,
                }
            }
        }

        #[inline]
        fn ffi(&mut self, op: F<'_>) -> i32 {
            let (xd, cm, a) = (self.a.xd, self.a.cm, &self.a);
            let fp_ptr = |f: UpsampledFilterRef| match f {
                UpsampledFilterRef::Tap4(i) => {
                    assert!(i < 4, "av1_interp_4tap index out of bounds");
                    (&raw const av1_interp_4tap)
                        .cast::<InterpFilterParams>()
                        .wrapping_add(i)
                }
                UpsampledFilterRef::Full(i) => {
                    assert!(i < 5, "av1_interp_filter_params_list index out of bounds");
                    (&raw const av1_interp_filter_params_list)
                        .cast::<InterpFilterParams>()
                        .wrapping_add(i)
                }
            };
            match &op {
                F::IsSub8x8(pl, bs, _) => {
                    assert!(
                        !xd.is_null()
                            && (0..3).contains(pl)
                            && (*bs as usize) < BLOCK_SIZES_ALL as usize
                    );
                }
                F::IsCurBufHbd | F::SyncWedgeSegMask => {
                    assert!(!xd.is_null(), "recon xd is null");
                }
                F::ObmcAboveBsize => {
                    assert!(!a.above_mbmi.is_null(), "recon above_mbmi is null");
                }
                F::FilterTaps(f) => {
                    let _ = fp_ptr(*f);
                }
                F::Sub8x8Pred(pl, row, col, y, x, bw, bh, _, _, _, _) => {
                    assert!(
                        !xd.is_null()
                            && !cm.is_null()
                            && (1..3).contains(pl)
                            && (-1..=0).contains(row)
                            && (-1..=0).contains(col)
                            && *bw > 0
                            && *bh > 0
                            && *bw <= MAX_SB_SIZE
                            && *bh <= MAX_SB_SIZE
                            && *x >= 0
                            && *y >= 0
                    );
                }
                F::BuildPred(r) => {
                    assert!(
                        !xd.is_null()
                            && (0..3).contains(&r.plane)
                            && (0..2).contains(&r.ref_idx)
                            && r.bw > 0
                            && r.bh > 0
                            && r.bw <= MAX_SB_SIZE
                            && r.bh <= MAX_SB_SIZE
                    );
                    match r.kind {
                        PredKind::BigInter { .. } => assert!(!cm.is_null(), "recon cm is null"),
                        PredKind::LumaOnly => assert!(r.plane == 0),
                        PredKind::Obmc { .. } => {
                            assert!(!cm.is_null() && !a.above_mbmi.is_null());
                        }
                        PredKind::SingleBuf => {
                            assert!(
                                !a.ext_dst0.is_null()
                                    && !a.ext_stride0.is_null()
                                    && r.bw <= a.max_w
                                    && r.bh <= a.max_h
                            );
                        }
                        PredKind::Scaled { .. } => {
                            assert!(
                                !cm.is_null()
                                    && !a.comp_pred.is_null()
                                    && r.bw <= a.max_w
                                    && r.bh <= a.max_h
                            );
                        }
                    }
                }
                F::InterIntra(pl, bs) => {
                    assert!(
                        !cm.is_null()
                            && !xd.is_null()
                            && (0..3).contains(pl)
                            && (*bs as usize) < BLOCK_SIZES_ALL as usize
                    );
                }
                F::ObmcSetupDst(pl, rb, _, _) => {
                    assert!(
                        !xd.is_null()
                            && !a.obmc_ctxt.is_null()
                            && (0..3).contains(pl)
                            && (*rb as usize) < BLOCK_SIZES_ALL as usize
                    );
                }
                F::ObmcSetupPre(_, _, np) => {
                    assert!(
                        !xd.is_null()
                            && !cm.is_null()
                            && !a.above_mbmi.is_null()
                            && (1..=3).contains(np)
                    );
                }
                F::Wedge(k, pl, st, w, h, sw, sh, ms, _) => {
                    assert!(
                        !xd.is_null()
                            && !a.ext_dst0.is_null()
                            && !a.ext_stride0.is_null()
                            && (0..=2).contains(k)
                            && (0..3).contains(pl)
                            && (*st as usize) < BLOCK_SIZES_ALL as usize
                            && *w > 0
                            && *h > 0
                            && *w <= a.max_w
                            && *h <= a.max_h
                            && *w <= MAX_SB_SIZE
                            && *h <= MAX_SB_SIZE
                    );
                    if *k != 2 {
                        assert!(!a.ext_dst1.is_null() && !a.ext_stride1.is_null());
                    }
                    if *k == 1 {
                        let (exp_sw, exp_sh, exp_ms) = core::masked_compound_params(*st, *w, *h);
                        assert!(
                            *sw == exp_sw
                                && *sh == exp_sh
                                && *ms == exp_ms
                                && (*w << *sw) <= i32::from(block_size_wide[*st as usize])
                                && (*h << *sh) <= i32::from(block_size_high[*st as usize]),
                            "Wedge subsampling or mask stride out of bounds"
                        );
                    }
                }
                F::Upsampled(plan, fl, w, h, hbd) => {
                    let _ = fp_ptr(*fl);
                    assert_eq!(*hbd, a.hbd, "Upsampled hbd mismatch with adapter buffers");
                    assert!(
                        !a.ref_ptr.is_null()
                            && !a.comp_pred.is_null()
                            && a.ref_stride >= *w
                            && *w > 0
                            && *h > 0
                            && *w <= a.max_w
                            && *h <= a.max_h
                            && *w <= MAX_SB_SIZE
                            && *h <= MAX_SB_SIZE
                    );
                    match *plan {
                        UpsampledPlan::Copy => {}
                        UpsampledPlan::Horiz { subpel_x } => {
                            assert!((0..16).contains(&subpel_x));
                        }
                        UpsampledPlan::Vert { subpel_y } => {
                            assert!((0..16).contains(&subpel_y));
                        }
                        UpsampledPlan::Both {
                            subpel_x,
                            subpel_y,
                            intermediate_height,
                            tap_offset,
                        } => {
                            assert!(
                                (0..16).contains(&subpel_x)
                                    && (0..16).contains(&subpel_y)
                                    && (0..=4).contains(&tap_offset)
                                    && intermediate_height >= *h
                                    && intermediate_height <= *h + 2 * tap_offset + 2
                                    && intermediate_height <= MAX_SB_SIZE * 2 + 32
                            );
                        }
                    }
                }
            }
            let mut p = core::default_inter_pred_params();
            // SAFETY: required adapter pointers, filter table indices, plane/ref indices, bit
            // depth (`a.hbd`), and block/plan dimensions are checked above; `xd.mi`, `*xd.mi`,
            // destination buffers, and per-plane limits are checked before dereference; remaining
            // buffer allocations and strides follow `RawReconOps::new`.
            unsafe {
                match op {
                    F::IsSub8x8(pl, bs, ibc) => {
                        assert!(!(*xd).mi.is_null() && !(*(*xd).mi).is_null());
                        i32::from(is_sub8x8_inter(xd, pl, bs, ibc, 0))
                    }
                    F::IsCurBufHbd => is_cur_buf_hbd(xd),
                    F::SyncWedgeSegMask => {
                        assert!(!(*xd).mi.is_null() && !(*(*xd).mi).is_null());
                        (**(*xd).mi).interinter_comp.seg_mask = (*xd).seg_mask;
                        0
                    }
                    F::ObmcAboveBsize => (*a.above_mbmi).bsize as i32,
                    F::FilterTaps(f) => i32::from((*fp_ptr(f)).taps),
                    F::Sub8x8Pred(pl, row, col, y, x, bw, bh, px, py, ibc, cp) => {
                        let pd = &raw const (*xd).plane[pl as usize];
                        assert!(
                            !(*pd).dst.buf.is_null()
                                && !(*xd).mi.is_null()
                                && x.checked_add(bw)
                                    .is_some_and(|e| e <= i32::from((*pd).width))
                                && y.checked_add(bh)
                                    .is_some_and(|e| e <= i32::from((*pd).height))
                        );
                        let mio = (row * (*xd).mi_stride + col) as isize;
                        let mi = *(*xd).mi.offset(mio);
                        assert!(!mi.is_null());
                        let rf = (*mi).ref_frame[0];
                        let rb = &raw const (*get_ref_frame_buf(cm, rf)).buf;
                        let b0 = if pl == 1 {
                            (*rb).c2rust_unnamed_4.c2rust_unnamed.u_buffer
                        } else {
                            (*rb).c2rust_unnamed_4.c2rust_unnamed.v_buffer
                        };
                        let pre = buf_2d {
                            buf: null_mut(),
                            buf0: b0,
                            width: (*rb).c2rust_unnamed_1.c2rust_unnamed.uv_crop_width,
                            height: (*rb).c2rust_unnamed_2.c2rust_unnamed.uv_crop_height,
                            stride: (*rb).c2rust_unnamed_3.c2rust_unnamed.uv_stride,
                        };
                        av1_init_inter_params(
                            &raw mut p,
                            bw,
                            bh,
                            py + y,
                            px + x,
                            (*pd).subsampling_x,
                            (*pd).subsampling_y,
                            (*xd).bd,
                            is_cur_buf_hbd(xd),
                            ibc,
                            get_ref_scale_factors_const(cm, rf),
                            &pre,
                            (*mi).interp_filters,
                        );
                        p.conv_params = cp;
                        let ds = (*pd).dst.stride;
                        let dst = (*pd).dst.buf.wrapping_offset((ds * y + x) as isize);
                        av1_enc_build_one_inter_predictor(dst, ds, &(*mi).mv[0].as_mv, &raw mut p);
                        0
                    }
                    F::BuildPred(r) => {
                        assert!(!(*xd).mi.is_null() && !(*(*xd).mi).is_null());
                        let (pd, ri, mi) = (
                            &raw const (*xd).plane[r.plane as usize],
                            r.ref_idx as usize,
                            *(*xd).mi,
                        );
                        let (sx, sy, bd, db, ds, sf_ri, seg_mask) = (
                            (*pd).subsampling_x,
                            (*pd).subsampling_y,
                            (*xd).bd,
                            (*pd).dst.buf,
                            (*pd).dst.stride,
                            (*xd).block_ref_scale_factors[ri],
                            (*xd).seg_mask,
                        );
                        let (bs, lw, comp) = (
                            (*mi).bsize,
                            (*mi).motion_mode == WARPED_CAUSAL as u8,
                            (*mi).interinter_comp,
                        );
                        let ibc = match r.kind {
                            PredKind::BigInter { is_intrabc, .. }
                            | PredKind::Scaled { is_intrabc, .. } => is_intrabc,
                            _ => 0,
                        };
                        if let PredKind::Obmc { dir } = r.kind {
                            if av1_skip_u4x4_pred_in_obmc(bs, pd, dir) != 0 {
                                return 0;
                            }
                        }
                        if matches!(r.kind, PredKind::BigInter { .. } | PredKind::LumaOnly) {
                            assert!(
                                !db.is_null()
                                    && ds >= r.bw
                                    && r.bw <= i32::from((*pd).width)
                                    && r.bh <= i32::from((*pd).height)
                            );
                        } else if matches!(r.kind, PredKind::Obmc { .. }) {
                            assert!(!db.is_null() && ds >= r.bw);
                        }
                        let sf = if ibc != 0 {
                            &raw const (*cm).sf_identity
                        } else {
                            sf_ri
                        };
                        if matches!(r.kind, PredKind::Scaled { .. }) && av1_is_scaled(sf) == 0 {
                            return 0;
                        }
                        let pre: *const buf_2d = if ibc != 0 {
                            &raw const (*pd).dst
                        } else {
                            &raw const (*pd).pre[ri]
                        };
                        let fl = match r.kind {
                            PredKind::Obmc { .. } => (*a.above_mbmi).interp_filters,
                            PredKind::Scaled { .. } => {
                                av1_broadcast_interp_filter(EIGHTTAP_REGULAR)
                            }
                            _ => (*mi).interp_filters,
                        };
                        av1_init_inter_params(
                            &raw mut p,
                            r.bw,
                            r.bh,
                            r.pre_y,
                            r.pre_x,
                            sx,
                            sy,
                            bd,
                            is_cur_buf_hbd(xd),
                            ibc,
                            sf,
                            pre,
                            fl,
                        );
                        p.conv_params = r.conv_params;
                        let wp = || WarpTypesAllowed {
                            global_warp_allowed: is_global_mv_block(
                                mi,
                                (*(*xd).global_motion.offset((*mi).ref_frame[ri] as isize)).wmtype,
                            ),
                            local_warp_allowed: i32::from(lw),
                        };
                        let (dst, dstr, mv) = match r.kind {
                            PredKind::BigInter {
                                build_for_obmc: bo,
                                is_compound: ic,
                                is_masked: im,
                                ..
                            } => {
                                if ic != 0 {
                                    av1_init_comp_mode(&raw mut p);
                                }
                                let c = &raw mut p.conv_params;
                                av1_dist_wtd_comp_weight_assign(
                                    cm,
                                    mi,
                                    &raw mut (*c).fwd_offset,
                                    &raw mut (*c).bck_offset,
                                    &raw mut (*c).use_dist_wtd_comp_avg,
                                    ic,
                                );
                                if bo == 0 {
                                    av1_init_warp_params(&raw mut p, &wp(), r.ref_idx, xd, mi);
                                }
                                if im {
                                    (p.sb_type, p.mask_comp) = (bs, comp);
                                    if r.ref_idx == 1 {
                                        (p.conv_params.do_average, p.comp_mode) = (0, MASK_COMP);
                                    }
                                    p.mask_comp.seg_mask = seg_mask;
                                }
                                (db, ds, (*mi).mv[ri].as_mv)
                            }
                            PredKind::LumaOnly => (db, ds, (*mi).mv[0].as_mv),
                            PredKind::Obmc { .. } => (db, ds, (*a.above_mbmi).mv[0].as_mv),
                            PredKind::SingleBuf => {
                                let d0 = *a.ext_dst0.offset(r.plane as isize);
                                let s0 = *a.ext_stride0.offset(r.plane as isize);
                                assert!(!d0.is_null() && s0 >= r.bw);
                                av1_init_warp_params(&raw mut p, &wp(), r.ref_idx, xd, mi);
                                (get_buf_by_bd(xd, d0), s0, (*mi).mv[ri].as_mv)
                            }
                            PredKind::Scaled { mv, .. } => (a.comp_pred, r.bw, mv),
                        };
                        av1_enc_build_one_inter_predictor(dst, dstr, &mv, &raw mut p);
                        1
                    }
                    F::InterIntra(pl, bs) => {
                        let dc = BUFFER_SET {
                            plane: [
                                (*xd).plane[0].dst.buf,
                                (*xd).plane[1].dst.buf,
                                (*xd).plane[2].dst.buf,
                            ],
                            stride: [
                                (*xd).plane[0].dst.stride,
                                (*xd).plane[1].dst.stride,
                                (*xd).plane[2].dst.stride,
                            ],
                        };
                        let pd = &raw const (*xd).plane[pl as usize];
                        assert!(!(*pd).dst.buf.is_null());
                        av1_build_interintra_predictor(
                            cm,
                            xd,
                            (*pd).dst.buf,
                            (*pd).dst.stride,
                            if a.ctx.is_null() { &dc } else { a.ctx },
                            pl,
                            bs,
                        );
                        0
                    }
                    F::ObmcSetupDst(pl, rb, rr, rc) => {
                        let (c, i) = (a.obmc_ctxt, pl as isize);
                        assert!(
                            !(*c).tmp_buf.is_null()
                                && !(*c).tmp_width.is_null()
                                && !(*c).tmp_height.is_null()
                                && !(*c).tmp_stride.is_null()
                        );
                        let pd = &raw mut (*xd).plane[pl as usize];
                        setup_pred_plane(
                            &raw mut (*pd).dst,
                            rb,
                            *(*c).tmp_buf.offset(i),
                            *(*c).tmp_width.offset(i),
                            *(*c).tmp_height.offset(i),
                            *(*c).tmp_stride.offset(i),
                            rr,
                            rc,
                            null(),
                            (*pd).subsampling_x,
                            (*pd).subsampling_y,
                        );
                        0
                    }
                    F::ObmcSetupPre(rr, rc, np) => {
                        let f = (*a.above_mbmi).ref_frame[0];
                        let (rb, sf) =
                            (get_ref_frame_buf(cm, f), get_ref_scale_factors_const(cm, f));
                        (*xd).block_ref_scale_factors[0] = sf;
                        if av1_is_valid_scale(sf) == 0 {
                            aom_internal_error(
                                (*xd).error_info,
                                AOM_CODEC_UNSUP_BITSTREAM,
                                c"Reference frame has invalid dimensions".as_ptr(),
                            );
                        }
                        av1_setup_pre_planes(xd, 0, &raw const (*rb).buf, rr, rc, sf, np);
                        0
                    }
                    F::Wedge(k, pl, st, w, h, sw, sh, ms, hbd) => {
                        assert_eq!(hbd, is_cur_buf_hbd(xd) != 0, "Wedge hbd mismatch");
                        let i = pl as isize;
                        let pd = &raw const (*xd).plane[pl as usize];
                        let (db, ds, bd) = ((*pd).dst.buf, (*pd).dst.stride, (*xd).bd);
                        assert!(!db.is_null() && ds >= w);
                        if k == 2 {
                            let (s0, st0) =
                                (*a.ext_dst0.offset(i), *a.ext_stride0.offset(i) as isize);
                            assert!(!s0.is_null() && st0 >= w as isize);
                            if hbd {
                                aom_highbd_convolve_copy_c(
                                    CONVERT_TO_SHORTPTR(s0),
                                    st0,
                                    CONVERT_TO_SHORTPTR(db),
                                    ds as isize,
                                    w,
                                    h,
                                );
                            } else {
                                aom_convolve_copy_c(s0, st0, db, ds as isize, w, h);
                            }
                        } else {
                            assert!(!(*xd).mi.is_null() && !(*(*xd).mi).is_null());
                            let mi = *(*xd).mi;
                            assert_eq!(st, (*mi).bsize, "Wedge sb_type mismatch with mbmi.bsize");
                            let (s0, st0, s1, st1, ic) = (
                                *a.ext_dst0.offset(i),
                                *a.ext_stride0.offset(i),
                                *a.ext_dst1.offset(i),
                                *a.ext_stride1.offset(i),
                                &raw const (*mi).interinter_comp,
                            );
                            assert!(!s0.is_null() && !s1.is_null() && st0 >= w && st1 >= w);
                            let (b0, b1) = if hbd {
                                (convert_to_byteptr(s0.cast()), convert_to_byteptr(s1.cast()))
                            } else {
                                (s0, s1)
                            };
                            if k == 0 {
                                assert!(
                                    pl == 0
                                        && u32::from((*ic).type_0) == COMPOUND_DIFFWTD
                                        && !(*ic).seg_mask.is_null(),
                                    "Wedge diffwtd mask op requires plane 0 COMPOUND_DIFFWTD with non-null seg_mask"
                                );
                                if hbd {
                                    av1_build_compound_diffwtd_mask_highbd_c(
                                        (*ic).seg_mask,
                                        (*ic).mask_type,
                                        b0,
                                        st0,
                                        b1,
                                        st1,
                                        h,
                                        w,
                                        bd,
                                    );
                                } else {
                                    av1_build_compound_diffwtd_mask_c(
                                        (*ic).seg_mask,
                                        (*ic).mask_type,
                                        b0,
                                        st0,
                                        b1,
                                        st1,
                                        h,
                                        w,
                                    );
                                }
                            } else {
                                assert!(
                                    is_masked_compound_type((*ic).type_0) != 0,
                                    "Wedge blend requires masked compound type"
                                );
                                let m = av1_get_compound_type_mask(ic, st);
                                assert!(!m.is_null(), "Wedge compound type mask is null");
                                if hbd {
                                    aom_highbd_blend_a64_mask_c(
                                        db, ds as u32, b0, st0 as u32, b1, st1 as u32, m, ms, w, h,
                                        sw, sh, bd,
                                    );
                                } else {
                                    aom_blend_a64_mask_c(
                                        db, ds as u32, b0, st0 as u32, b1, st1 as u32, m, ms, w, h,
                                        sw, sh,
                                    );
                                }
                            }
                        }
                        0
                    }
                    F::Upsampled(pl, fl, w, h, hbd) => {
                        let (f, r, d, bd, rs, ws, sb) = (
                            fp_ptr(fl),
                            a.ref_ptr,
                            a.comp_pred,
                            a.bd,
                            a.ref_stride as isize,
                            w as isize,
                            MAX_SB_SIZE as isize,
                        );
                        let run_h = |s, ss, dst, ds, k, hh| {
                            if hbd {
                                aom_highbd_convolve8_horiz_c(
                                    s,
                                    ss,
                                    dst,
                                    ds,
                                    k,
                                    16,
                                    null(),
                                    -1,
                                    w,
                                    hh,
                                    bd,
                                )
                            } else {
                                aom_convolve8_horiz_c(s, ss, dst, ds, k, 16, null(), -1, w, hh)
                            }
                        };
                        let run_v = |s, ss, dst, ds, k| {
                            if hbd {
                                aom_highbd_convolve8_vert_c(
                                    s,
                                    ss,
                                    dst,
                                    ds,
                                    null(),
                                    -1,
                                    k,
                                    16,
                                    w,
                                    h,
                                    bd,
                                )
                            } else {
                                aom_convolve8_vert_c(s, ss, dst, ds, null(), -1, k, 16, w, h)
                            }
                        };
                        match pl {
                            UpsampledPlan::Copy if hbd => aom_highbd_convolve_copy_c(
                                CONVERT_TO_SHORTPTR(r),
                                rs,
                                CONVERT_TO_SHORTPTR(d),
                                ws,
                                w,
                                h,
                            ),
                            UpsampledPlan::Copy => aom_convolve_copy_c(r, rs, d, ws, w, h),
                            UpsampledPlan::Horiz { subpel_x: sx } => {
                                run_h(r, rs, d, ws, av1_get_interp_filter_subpel_kernel(f, sx), h)
                            }
                            UpsampledPlan::Vert { subpel_y: sy } => {
                                run_v(r, rs, d, ws, av1_get_interp_filter_subpel_kernel(f, sy))
                            }
                            UpsampledPlan::Both {
                                subpel_x: sx,
                                subpel_y: sy,
                                intermediate_height: ih,
                                tap_offset: to,
                            } => {
                                let taps = i32::from((*f).taps);
                                assert!(
                                    to == (taps >> 1) - 1
                                        && ih == (((h - 1) * 8 + (sy >> 1)) >> 3) + taps,
                                    "Upsampled Both plan parameters mismatch filter taps"
                                );
                                let (kx, ky, ro, t_off) = (
                                    av1_get_interp_filter_subpel_kernel(f, sx),
                                    av1_get_interp_filter_subpel_kernel(f, sy),
                                    -((a.ref_stride * to) as isize),
                                    (MAX_SB_SIZE * to) as isize,
                                );
                                if hbd {
                                    let (t, r1) = (CONVERT_TO_SHORTPTR(d), CONVERT_TO_SHORTPTR(r));
                                    run_h(
                                        convert_to_byteptr(r1.offset(ro)),
                                        rs,
                                        convert_to_byteptr(t),
                                        sb,
                                        kx,
                                        ih,
                                    );
                                    run_v(convert_to_byteptr(t.offset(t_off)), sb, d, ws, ky);
                                } else {
                                    run_h(r.offset(ro), rs, d, sb, kx, ih);
                                    run_v(d.offset(t_off), sb, d, ws, ky);
                                }
                            }
                        }
                        0
                    }
                }
            }
        }
    }
}

// SAFETY: caller guarantees `dst` has room for `ip`'s block dimensions at
// `dst_stride`, `src_mv` is valid, and `ip` has a valid reference buffer.
pub unsafe extern "C-unwind" fn av1_enc_build_one_inter_predictor(
    dst: *mut u8,
    dst_stride: i32,
    src_mv: *const MV,
    ip: *mut InterPredParams,
) {
    let (mut sp, pre) = (core::default_subpel_params(), (*ip).ref_frame_buf);
    init_subpel_params(src_mv, ip, &raw mut sp, pre.width, pre.height);
    let src = pre
        .buf0
        .offset(core::subpel_src_offset(sp.pos_x, sp.pos_y, pre.stride));
    let f = if (*ip).comp_mode == UNIFORM_SINGLE || (*ip).comp_mode == UNIFORM_COMP {
        av1_make_inter_predictor
    } else {
        av1_make_masked_inter_predictor
    };
    f(src, pre.stride, dst, dst_stride, ip, &raw const sp);
}

// SAFETY: caller guarantees `xd` has valid luma plane destination, reference
// plane `pre[0]`, `block_ref_scale_factors[0]`, `mi[0]`, and `tmp_conv_dst`.
pub unsafe extern "C-unwind" fn av1_enc_build_inter_predictor_y(
    xd: *mut MACROBLOCKD,
    r: i32,
    c: i32,
) {
    core::build_inter_predictor_y_safe(
        &mut raw_recon::RawReconOps::new(raw_recon::ReconArgs::for_xd(xd)),
        r,
        c,
    );
}

// SAFETY: caller guarantees `xd`, `ip`, and `sp` are valid and `xd->plane[0].pre[0]`
// covers the subpel position in `sp`.
pub unsafe extern "C-unwind" fn av1_enc_build_inter_predictor_y_nonrd(
    xd: *mut MACROBLOCKD,
    ip: *mut InterPredParams,
    sp: *const SubpelParams,
) {
    let (pd, mbmi) = (&raw const (*xd).plane[AOM_PLANE_Y as usize], *(*xd).mi);
    let pre = (*pd).pre[0];
    let src = pre.buf0.offset(core::subpel_src_offset(
        (*sp).pos_x,
        (*sp).pos_y,
        pre.stride,
    ));
    (*ip).ref_frame_buf = pre;
    let fl = (*mbmi).interp_filters.as_filters;
    init_interp_filter_params(
        (&raw mut (*ip).interp_filter_params).cast(),
        &fl,
        i32::from((*pd).width),
        i32::from((*pd).height),
        0,
    );
    av1_make_inter_predictor(src, pre.stride, (*pd).dst.buf, (*pd).dst.stride, ip, sp);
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
    core::enc_build_inter_predictor_safe(
        &mut raw_recon::RawReconOps::new(raw_recon::ReconArgs::for_inter(cm, xd, ctx)),
        r,
        c,
        bs,
        pf,
        pt,
    );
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
    let ct = fc.cast::<build_prediction_ctxt>();
    core::build_obmc_prediction_safe(
        &mut raw_recon::RawReconOps::new(raw_recon::ReconArgs::for_obmc((*ct).cm, xd, ct, am)),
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
    if !(*xd).up_available {
        return;
    }
    let mut c = raw_recon::make_obmc_ctxt(cm, tb, tw, th, ts, (*xd).mb_to_right_edge);
    let n = max_neighbor_obmc[mi_size_wide_log2[(**(*xd).mi).bsize as usize] as usize];
    foreach_overlappable_nb_above(cm, xd, n, Some(build_obmc_prediction), (&raw mut c).cast());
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
    if !(*xd).left_available {
        return;
    }
    let mut c = raw_recon::make_obmc_ctxt(cm, tb, tw, th, ts, (*xd).mb_to_bottom_edge);
    let n = max_neighbor_obmc[mi_size_high_log2[(**(*xd).mi).bsize as usize] as usize];
    foreach_overlappable_nb_left(cm, xd, n, Some(build_obmc_prediction), (&raw mut c).cast());
}

// SAFETY: caller guarantees `cm` and `xd` are valid encoder contexts with
// initialized OBMC scratch buffers and `cm->cur_frame`.
pub unsafe extern "C-unwind" fn av1_build_obmc_inter_predictors_sb(
    cm: *const AV1_COMMON,
    xd: *mut MACROBLOCKD,
) {
    let (np, mut b1, mut b2) = (
        av1_num_planes(cm),
        [::core::ptr::null_mut::<u8>(); 3],
        [::core::ptr::null_mut::<u8>(); 3],
    );
    let (mut s1, mut s2, mut w1, mut w2, mut h1, mut h2) = (
        [MAX_SB_SIZE; 3],
        [MAX_SB_SIZE; 3],
        [MAX_SB_SIZE; 3],
        [MAX_SB_SIZE; 3],
        [MAX_SB_SIZE; 3],
        [MAX_SB_SIZE; 3],
    );
    let (p1, p2, ps1, ps2) = (
        b1.as_mut_ptr(),
        b2.as_mut_ptr(),
        s1.as_mut_ptr(),
        s2.as_mut_ptr(),
    );
    av1_setup_obmc_dst_bufs(xd, p1, p2);
    av1_build_prediction_by_above_preds(cm, xd, p1, w1.as_mut_ptr(), h1.as_mut_ptr(), ps1);
    av1_build_prediction_by_left_preds(cm, xd, p2, w2.as_mut_ptr(), h2.as_mut_ptr(), ps2);
    av1_setup_dst_planes(
        (&raw mut (*xd).plane).cast(),
        (**(*xd).mi).bsize,
        &raw const (*(*cm).cur_frame).buf,
        (*xd).mi_row,
        (*xd).mi_col,
        0,
        np,
    );
    av1_build_obmc_inter_prediction(cm, xd, p1, ps1, p2, ps2);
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
    core::build_inter_predictors_for_planes_single_buf_safe(
        &mut raw_recon::RawReconOps::new(raw_recon::ReconArgs::for_single(xd, bs, d0, s0)),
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
    core::build_wedge_inter_predictor_from_buf_safe(
        &mut raw_recon::RawReconOps::new(raw_recon::ReconArgs::for_wedge(xd, bs, d0, s0, d1, s1)),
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
    !xd.is_null()
        && core::upsampled_pred_scaled_safe(
            &mut raw_recon::RawReconOps::new(raw_recon::ReconArgs::for_scaled(cm, xd, cp, w, h)),
            mr,
            mc,
            *mv,
            w,
            h,
        )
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
    if !aom_upsampled_pred_scaled(xd, cm, mr, mc, mv, cp, w, h) {
        core::upsampled_pred_safe(
            &mut raw_recon::RawReconOps::new(raw_recon::ReconArgs::for_upsampled(
                r, rs, cp, w, h, 0, false,
            )),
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
    aom_upsampled_pred_c(xd, cm, mr, mc, mv, cp, w, h, sx, sy, r, rs, ss);
    let n = (w * h) as usize;
    if n > 0 {
        core::avg_pred_u8(
            ::core::slice::from_raw_parts_mut(cp, n),
            ::core::slice::from_raw_parts(pred, n),
        );
    }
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
    if !aom_upsampled_pred_scaled(xd, cm, mr, mc, mv, cp, w, h) {
        core::upsampled_pred_safe(
            &mut raw_recon::RawReconOps::new(raw_recon::ReconArgs::for_upsampled(
                r, rs, cp, w, h, bd, true,
            )),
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
    aom_highbd_upsampled_pred_c(xd, cm, mr, mc, mv, cp, w, h, sx, sy, r, rs, bd, ss);
    let n = (w * h) as usize;
    if n > 0 {
        core::avg_pred_u16(
            ::core::slice::from_raw_parts_mut(CONVERT_TO_SHORTPTR(cp), n),
            ::core::slice::from_raw_parts(CONVERT_TO_SHORTPTR(pred), n),
        );
    }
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
        let mut xd_ops =
            unsafe { raw_recon::RawReconOps::new(raw_recon::ReconArgs::for_xd(&raw mut *xd)) };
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
            raw_recon::RawReconOps::new(raw_recon::ReconArgs::for_upsampled(
                ref_buf.as_ptr(),
                8,
                comp_buf.as_mut_ptr(),
                8,
                8,
                8,
                false,
            ))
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
            raw_recon::RawReconOps::new(raw_recon::ReconArgs::for_wedge(
                &raw mut *xd,
                BLOCK_8X8,
                ext_d0.as_mut_ptr(),
                ext_s0.as_mut_ptr(),
                ext_d1.as_mut_ptr(),
                ext_s1.as_mut_ptr(),
            ))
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
