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

// Ported from upstream/aom/av1/common/mvref_common.c and mvref_common.h.

use crate::av1::common::av1_common_int::av1_num_planes;
use crate::types::*;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct REF_FRAME_INFO {
    pub map_idx: i32,
    pub buf: *mut RefCntBuffer,
    pub sort_idx: i32,
}

pub const MAX_OFFSET_WIDTH: i32 = 64;
pub const MAX_OFFSET_HEIGHT: i32 = 0;

pub(crate) static ref_frame_map: [[MV_REFERENCE_FRAME; 2]; 21] = [
    [
        LAST_FRAME as i32 as MV_REFERENCE_FRAME,
        BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
    ],
    [
        LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
        BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
    ],
    [
        LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
        BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
    ],
    [
        GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
        BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
    ],
    [
        LAST_FRAME as i32 as MV_REFERENCE_FRAME,
        ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
    ],
    [
        LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
        ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
    ],
    [
        LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
        ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
    ],
    [
        GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
        ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
    ],
    [
        LAST_FRAME as i32 as MV_REFERENCE_FRAME,
        ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
    ],
    [
        LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
        ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
    ],
    [
        LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
        ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
    ],
    [
        GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
        ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
    ],
    [
        LAST_FRAME as i32 as MV_REFERENCE_FRAME,
        LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
    ],
    [
        LAST_FRAME as i32 as MV_REFERENCE_FRAME,
        LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
    ],
    [
        LAST_FRAME as i32 as MV_REFERENCE_FRAME,
        GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
    ],
    [
        BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
        ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
    ],
    [
        LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
        LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
    ],
    [
        LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
        GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
    ],
    [
        LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
        GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
    ],
    [
        BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
        ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
    ],
    [
        ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
        ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
    ],
];

pub(crate) static compound_mode_ctx_map: [[u16; 5]; 3] =
    [[0, 1, 1, 1, 1], [1, 2, 3, 4, 4], [4, 4, 5, 6, 7]];

#[forbid(unsafe_code)]
pub(crate) mod core {
    use super::{compound_mode_ctx_map, ref_frame_map, MAX_OFFSET_HEIGHT, MAX_OFFSET_WIDTH};
    use crate::aom_dsp::aom_dsp_common::clamp;
    use crate::av1::common::blockd::{comp_ref0, comp_ref1, have_newmv_in_inter_mode};
    use crate::av1::common::common_data::{
        block_size_high, block_size_wide, mi_size_high, mi_size_wide,
    };
    use crate::av1::common::mv::core as mv_core;
    use crate::platform::c_assert;
    use crate::types::*;

    const DIV_MULT: [i32; 32] = [
        0, 16384, 8192, 5461, 4096, 3276, 2730, 2340, 2048, 1820, 1638, 1489, 1365, 1260, 1170,
        1092, 1024, 963, 910, 862, 819, 780, 744, 712, 682, 655, 630, 606, 585, 564, 546, 528,
    ];

    const REF_FRAME_LIST: [MV_REFERENCE_FRAME; 5] = [
        LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
        LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
        BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
        ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
        ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
    ];

    #[derive(Copy, Clone)]
    pub(super) struct CandidateInfo {
        pub(super) bsize: BLOCK_SIZE,
        pub(super) mode: PREDICTION_MODE,
        pub(super) is_inter: bool,
        pub(super) ref_frame: [MV_REFERENCE_FRAME; 2],
        pub(super) mv: [MV; 2],
    }

    #[derive(Copy, Clone)]
    pub(super) struct CandidateMvPair {
        pub(super) this_mv: MV,
        pub(super) comp_mv: MV,
    }

    #[derive(Copy, Clone)]
    pub(super) struct RefMvStack {
        pub(super) entries: [CandidateMvPair; MAX_REF_MV_STACK_SIZE as usize],
        pub(super) weights: [u16; MAX_REF_MV_STACK_SIZE as usize],
        pub(super) count: usize,
    }

    impl RefMvStack {
        #[inline]
        pub(super) fn new() -> Self {
            const ZERO: CandidateMvPair = CandidateMvPair {
                this_mv: MV { row: 0, col: 0 },
                comp_mv: MV { row: 0, col: 0 },
            };
            Self {
                entries: [ZERO; MAX_REF_MV_STACK_SIZE as usize],
                weights: [0; MAX_REF_MV_STACK_SIZE as usize],
                count: 0,
            }
        }
    }

    #[derive(Copy, Clone)]
    pub(super) struct BlockGeom {
        pub(super) tile: TileInfo,
        pub(super) mi_row: i32,
        pub(super) mi_col: i32,
        pub(super) mi_rows: i32,
        pub(super) mi_cols: i32,
        pub(super) width: u8,
        pub(super) height: u8,
        pub(super) up_available: bool,
        pub(super) left_available: bool,
        pub(super) is_last_vertical_rect: bool,
        pub(super) is_first_horizontal_rect: bool,
        pub(super) partition: PARTITION_TYPE,
        pub(super) sb_size: BLOCK_SIZE,
        pub(super) mb_to_left_edge: i32,
        pub(super) mb_to_right_edge: i32,
        pub(super) mb_to_top_edge: i32,
        pub(super) mb_to_bottom_edge: i32,
    }

    #[derive(Copy, Clone)]
    pub(super) struct SetupRefMvConfig {
        pub(super) geom: BlockGeom,
        pub(super) ref_frame: MV_REFERENCE_FRAME,
        pub(super) rf: [MV_REFERENCE_FRAME; 2],
        pub(super) gm_mv: [MV; 2],
        pub(super) gm_wmtypes: [TransformationType; 8],
        pub(super) ref_frame_sign_bias: [i32; 8],
        pub(super) allow_ref_frame_mvs: bool,
        pub(super) allow_high_precision_mv: i32,
        pub(super) force_integer_mv: i32,
        pub(super) order_hint_info: OrderHintInfo,
        pub(super) cur_frame_order_hint: i32,
    }

    #[derive(Copy, Clone)]
    pub(super) struct RefMvListOutput {
        pub(super) stack: RefMvStack,
        pub(super) mode_context: i16,
        pub(super) mv_ref_list: [MV; MAX_MV_REF_CANDIDATES as usize],
    }

    #[derive(Copy, Clone)]
    pub(super) struct SampleNeighbor {
        pub(super) bsize: BLOCK_SIZE,
        pub(super) ref_frame: [MV_REFERENCE_FRAME; 2],
        pub(super) mv0: MV,
    }

    #[derive(Copy, Clone, Debug, PartialEq, Eq)]
    pub(super) enum FrameRefError {
        LookaheadLast,
        LookaheadGolden,
    }

    #[inline(always)]
    fn mv_eq(a: MV, b: MV) -> bool {
        a.row == b.row && a.col == b.col
    }

    #[inline]
    pub(crate) fn get_relative_dist(oh: &OrderHintInfo, a: i32, b: i32) -> i32 {
        if oh.enable_order_hint == 0 {
            return 0;
        }
        let bits = oh.order_hint_bits_minus_1 + 1;
        c_assert!(
            bits >= 1,
            c"bits >= 1",
            c"upstream/aom/av1/common/mvref_common.h",
            42,
            c"get_relative_dist"
        );
        c_assert!(
            a >= 0 && a < (1 << bits),
            c"a >= 0 && a < (1 << bits)",
            c"upstream/aom/av1/common/mvref_common.h",
            43,
            c"get_relative_dist"
        );
        c_assert!(
            b >= 0 && b < (1 << bits),
            c"b >= 0 && b < (1 << bits)",
            c"upstream/aom/av1/common/mvref_common.h",
            44,
            c"get_relative_dist"
        );
        let diff = a - b;
        let m = 1 << (bits - 1);
        (diff & (m - 1)) - (diff & m)
    }

    #[inline]
    pub(super) fn clamp_mv_ref(mv: &mut MV, bw: i32, bh: i32, geom: &BlockGeom) {
        let mv_limits = SubpelMvLimits {
            col_min: geom.mb_to_left_edge - bw * 8 - MV_BORDER,
            col_max: geom.mb_to_right_edge + bw * 8 + MV_BORDER,
            row_min: geom.mb_to_top_edge - bh * 8 - MV_BORDER,
            row_max: geom.mb_to_bottom_edge + bh * 8 + MV_BORDER,
        };
        mv_core::clamp_mv(mv, &mv_limits);
    }

    #[inline]
    pub(super) fn is_inside(tile: &TileInfo, mi_col: i32, mi_row: i32, row: i32, col: i32) -> bool {
        !(mi_row + row < tile.mi_row_start
            || mi_col + col < tile.mi_col_start
            || mi_row + row >= tile.mi_row_end
            || mi_col + col >= tile.mi_col_end)
    }

    #[inline]
    pub(super) fn find_valid_row_offset(tile: &TileInfo, mi_row: i32, row_offset: i32) -> i32 {
        clamp(
            row_offset,
            tile.mi_row_start - mi_row,
            tile.mi_row_end - mi_row - 1,
        )
    }

    #[inline]
    pub(super) fn find_valid_col_offset(tile: &TileInfo, mi_col: i32, col_offset: i32) -> i32 {
        clamp(
            col_offset,
            tile.mi_col_start - mi_col,
            tile.mi_col_end - mi_col - 1,
        )
    }

    #[inline]
    pub(super) fn lower_mv_precision(mv: &mut MV, allow_hp: i32, is_integer: i32) {
        if is_integer != 0 {
            mv_core::integer_mv_precision(mv);
        } else if allow_hp == 0 {
            if i32::from(mv.row) & 1 != 0 {
                mv.row = (i32::from(mv.row) + if mv.row > 0 { -1 } else { 1 }) as i16;
            }
            if i32::from(mv.col) & 1 != 0 {
                mv.col = (i32::from(mv.col) + if mv.col > 0 { -1 } else { 1 }) as i16;
            }
        }
    }

    #[inline]
    pub(super) fn set_ref_frame(ref_frame_type: MV_REFERENCE_FRAME) -> [MV_REFERENCE_FRAME; 2] {
        if i32::from(ref_frame_type) >= REF_FRAMES as i32 {
            ref_frame_map[(i32::from(ref_frame_type) - REF_FRAMES as i32) as usize]
        } else {
            c_assert!(
                i32::from(ref_frame_type) > NONE_FRAME as i32,
                c"ref_frame_type > NONE_FRAME",
                c"upstream/aom/av1/common/mvref_common.h",
                158,
                c"av1_set_ref_frame"
            );
            [ref_frame_type, NONE_FRAME as i32 as MV_REFERENCE_FRAME]
        }
    }

    #[inline]
    pub(super) fn get_mv_projection(ref_0: MV, mut num: i32, mut den: i32) -> MV {
        const MAX_DIST: i32 = (1 << 5) - 1;
        den = den.min(MAX_DIST);
        num = if num > 0 {
            num.min(MAX_DIST)
        } else {
            num.max(-MAX_DIST)
        };
        let dm = DIV_MULT[den as usize];
        let p_row = i32::from(ref_0.row) * num * dm;
        let mv_row = if p_row < 0 {
            -((-p_row + ((1 << 14) >> 1)) >> 14)
        } else {
            (p_row + ((1 << 14) >> 1)) >> 14
        };
        let p_col = i32::from(ref_0.col) * num * dm;
        let mv_col = if p_col < 0 {
            -((-p_col + ((1 << 14) >> 1)) >> 14)
        } else {
            (p_col + ((1 << 14) >> 1)) >> 14
        };
        let clamp_max = MV_UPP - 1;
        let clamp_min = MV_LOW + 1;
        MV {
            row: clamp(mv_row, clamp_min, clamp_max) as i16,
            col: clamp(mv_col, clamp_min, clamp_max) as i16,
        }
    }

    #[inline]
    pub(super) fn select_frame_mv_ref(
        mi_ref_frame: [MV_REFERENCE_FRAME; 2],
        mi_mv: [MV; 2],
        ref_frame_side: &[i8; 8],
    ) -> (MV_REFERENCE_FRAME, MV) {
        let mut out_rf = NONE_FRAME as i32 as MV_REFERENCE_FRAME;
        let mut out_mv = MV { row: 0, col: 0 };
        for idx in 0..2 {
            let rf = mi_ref_frame[idx];
            if i32::from(rf) > INTRA_FRAME as i32 {
                if ref_frame_side[rf as usize] == 0
                    && i32::from(mi_mv[idx].row).abs() <= REFMVS_LIMIT
                    && i32::from(mi_mv[idx].col).abs() <= REFMVS_LIMIT
                {
                    out_rf = rf;
                    out_mv = mi_mv[idx];
                }
            }
        }
        (out_rf, out_mv)
    }

    #[inline]
    fn is_global_mv_candidate(cand: &CandidateInfo, wmtype: TransformationType) -> bool {
        let min_dim = i32::from(block_size_wide[cand.bsize as usize])
            .min(i32::from(block_size_high[cand.bsize as usize]));
        (cand.mode as i32 == GLOBALMV as i32 || cand.mode as i32 == GLOBAL_GLOBALMV as i32)
            && wmtype as i32 > TRANSLATION as i32
            && min_dim >= 8
    }

    #[inline]
    fn add_ref_mv_candidate(
        cand: &CandidateInfo,
        rf: [MV_REFERENCE_FRAME; 2],
        stack: &mut RefMvStack,
        ref_match_count: &mut u8,
        newmv_count: &mut u8,
        gm_mv: [MV; 2],
        gm_wmtypes: &[TransformationType; 8],
        weight: u16,
    ) {
        if !cand.is_inter {
            return;
        }
        c_assert!(
            i32::from(weight) % 2 == 0,
            c"weight % 2 == 0",
            c"upstream/aom/av1/common/mvref_common.c",
            82,
            c"add_ref_mv_candidate"
        );
        if i32::from(rf[1]) == NONE_FRAME as i32 {
            for ref_0 in 0..2 {
                if cand.ref_frame[ref_0] == rf[0] {
                    let is_gm = is_global_mv_candidate(cand, gm_wmtypes[rf[0] as usize]);
                    let this_refmv = if is_gm { gm_mv[0] } else { cand.mv[ref_0] };
                    let mut index = 0usize;
                    while index < stack.count {
                        if mv_eq(stack.entries[index].this_mv, this_refmv) {
                            stack.weights[index] =
                                (i32::from(stack.weights[index]) + i32::from(weight)) as u16;
                            break;
                        }
                        index += 1;
                    }
                    if index == stack.count && stack.count < MAX_REF_MV_STACK_SIZE as usize {
                        stack.entries[index].this_mv = this_refmv;
                        stack.weights[index] = weight;
                        stack.count += 1;
                    }
                    if have_newmv_in_inter_mode(cand.mode) != 0 {
                        *newmv_count = newmv_count.wrapping_add(1);
                    }
                    *ref_match_count = ref_match_count.wrapping_add(1);
                }
            }
        } else if cand.ref_frame[0] == rf[0] && cand.ref_frame[1] == rf[1] {
            let mut this_refmv = [MV { row: 0, col: 0 }; 2];
            for ref_0 in 0..2 {
                if is_global_mv_candidate(cand, gm_wmtypes[rf[ref_0] as usize]) {
                    this_refmv[ref_0] = gm_mv[ref_0];
                } else {
                    this_refmv[ref_0] = cand.mv[ref_0];
                }
            }
            let mut index = 0usize;
            while index < stack.count {
                if mv_eq(stack.entries[index].this_mv, this_refmv[0])
                    && mv_eq(stack.entries[index].comp_mv, this_refmv[1])
                {
                    stack.weights[index] =
                        (i32::from(stack.weights[index]) + i32::from(weight)) as u16;
                    break;
                }
                index += 1;
            }
            if index == stack.count && stack.count < MAX_REF_MV_STACK_SIZE as usize {
                stack.entries[index].this_mv = this_refmv[0];
                stack.entries[index].comp_mv = this_refmv[1];
                stack.weights[index] = weight;
                stack.count += 1;
            }
            if have_newmv_in_inter_mode(cand.mode) != 0 {
                *newmv_count = newmv_count.wrapping_add(1);
            }
            *ref_match_count = ref_match_count.wrapping_add(1);
        }
    }

    #[inline]
    pub(super) fn has_top_right(geom: &BlockGeom, mut bs: i32) -> bool {
        let sb_mi_size = i32::from(mi_size_wide[geom.sb_size as usize]);
        let mask_row = geom.mi_row & (sb_mi_size - 1);
        let mask_col = geom.mi_col & (sb_mi_size - 1);
        if bs > i32::from(mi_size_wide[BLOCK_64X64 as usize]) {
            return false;
        }
        let mut has_tr = !(mask_row & bs != 0 && mask_col & bs != 0);
        c_assert!(
            bs > 0 && bs & (bs - 1) == 0,
            c"bs > 0 && !(bs & (bs - 1))",
            c"upstream/aom/av1/common/mvref_common.c",
            276,
            c"has_top_right"
        );
        while bs < sb_mi_size {
            if mask_col & bs == 0 {
                break;
            }
            if mask_col & (2 * bs) != 0 && mask_row & (2 * bs) != 0 {
                has_tr = false;
                break;
            }
            bs <<= 1;
        }
        if geom.width < geom.height && !geom.is_last_vertical_rect {
            has_tr = true;
        }
        if geom.width > geom.height && !geom.is_first_horizontal_rect {
            has_tr = false;
        }
        if geom.partition as i32 == PARTITION_VERT_A as i32
            && geom.width == geom.height
            && (mask_row & bs != 0)
        {
            has_tr = false;
        }
        has_tr
    }

    #[inline]
    pub(super) fn check_sb_border(
        mi_row: i32,
        mi_col: i32,
        row_offset: i32,
        col_offset: i32,
    ) -> bool {
        let sb_mi_size = i32::from(mi_size_wide[BLOCK_64X64 as usize]);
        let row = mi_row & (sb_mi_size - 1);
        let col = mi_col & (sb_mi_size - 1);
        !(row + row_offset < 0
            || row + row_offset >= sb_mi_size
            || col + col_offset < 0
            || col + col_offset >= sb_mi_size)
    }

    #[inline]
    fn process_compound_ref_mv_candidate(
        cand: &CandidateInfo,
        sign_bias: &[i32; 8],
        rf: [MV_REFERENCE_FRAME; 2],
        ref_id: &mut [[MV; 2]; 2],
        ref_id_count: &mut [usize; 2],
        ref_diff: &mut [[MV; 2]; 2],
        ref_diff_count: &mut [usize; 2],
    ) {
        for rf_idx in 0..2 {
            let can_rf = cand.ref_frame[rf_idx];
            for cmp_idx in 0..2 {
                if can_rf == rf[cmp_idx] && ref_id_count[cmp_idx] < 2 {
                    ref_id[cmp_idx][ref_id_count[cmp_idx]] = cand.mv[rf_idx];
                    ref_id_count[cmp_idx] += 1;
                } else if i32::from(can_rf) > INTRA_FRAME as i32 && ref_diff_count[cmp_idx] < 2 {
                    let mut this_mv = cand.mv[rf_idx];
                    if sign_bias[can_rf as usize] != sign_bias[rf[cmp_idx] as usize] {
                        this_mv.row = (-i32::from(this_mv.row)) as i16;
                        this_mv.col = (-i32::from(this_mv.col)) as i16;
                    }
                    ref_diff[cmp_idx][ref_diff_count[cmp_idx]] = this_mv;
                    ref_diff_count[cmp_idx] += 1;
                }
            }
        }
    }

    #[inline]
    fn process_single_ref_mv_candidate(
        cand: &CandidateInfo,
        sign_bias: &[i32; 8],
        ref_frame: MV_REFERENCE_FRAME,
        stack: &mut RefMvStack,
    ) {
        for rf_idx in 0..2 {
            let can_rf = cand.ref_frame[rf_idx];
            if i32::from(can_rf) > INTRA_FRAME as i32 {
                let mut this_mv = cand.mv[rf_idx];
                if sign_bias[can_rf as usize] != sign_bias[ref_frame as usize] {
                    this_mv.row = (-i32::from(this_mv.row)) as i16;
                    this_mv.col = (-i32::from(this_mv.col)) as i16;
                }
                let mut stack_idx = 0usize;
                while stack_idx < stack.count {
                    if mv_eq(this_mv, stack.entries[stack_idx].this_mv) {
                        break;
                    }
                    stack_idx += 1;
                }
                if stack_idx == stack.count {
                    stack.entries[stack_idx].this_mv = this_mv;
                    stack.weights[stack_idx] = 2;
                    stack.count += 1;
                }
            }
        }
    }

    #[inline]
    fn bubble_sort_desc(
        entries: &mut [CandidateMvPair],
        weights: &mut [u16],
        start: usize,
        end: usize,
    ) {
        let mut len = end;
        while len > start {
            let mut nr_len = start;
            let mut idx = start + 1;
            while idx < len {
                if weights[idx - 1] < weights[idx] {
                    entries.swap(idx - 1, idx);
                    weights.swap(idx - 1, idx);
                    nr_len = idx;
                }
                idx += 1;
            }
            len = nr_len;
        }
    }

    pub(super) enum RefMvQuery {
        Mi(i32, i32),
        Tpl(i32, i32),
        RefOh(MV_REFERENCE_FRAME),
    }

    pub(super) enum RefMvAnswer {
        Mi(CandidateInfo),
        Tpl(Option<(MV, u8)>),
        RefOh(i32),
    }

    #[inline]
    pub(super) fn setup_ref_mv_list(
        cfg: &SetupRefMvConfig,
        mut env_q: impl FnMut(RefMvQuery) -> RefMvAnswer,
    ) -> RefMvListOutput {
        let load_mi = |q: &mut dyn FnMut(RefMvQuery) -> RefMvAnswer, r: i32, c: i32| {
            let RefMvAnswer::Mi(v) = q(RefMvQuery::Mi(r, c)) else {
                unreachable!()
            };
            v
        };
        let geom = &cfg.geom;
        let bs = i32::from(geom.width.max(geom.height));
        let has_tr = has_top_right(geom, bs);
        let width_8x8 = i32::from(mi_size_wide[BLOCK_8X8 as usize]);
        let height_8x8 = i32::from(mi_size_high[BLOCK_8X8 as usize]);
        let width_16x16 = i32::from(mi_size_wide[BLOCK_16X16 as usize]);
        let height_16x16 = i32::from(mi_size_high[BLOCK_16X16 as usize]);
        let width_64x64 = i32::from(mi_size_wide[BLOCK_64X64 as usize]);
        let height_64x64 = i32::from(mi_size_high[BLOCK_64X64 as usize]);
        let xd_w = i32::from(geom.width);
        let xd_h = i32::from(geom.height);

        let row_adj = i32::from(xd_h < height_8x8 && (geom.mi_row & 0x1) != 0);
        let col_adj = i32::from(xd_w < width_8x8 && (geom.mi_col & 0x1) != 0);
        let mut max_row_offset = 0;
        let mut max_col_offset = 0;
        if geom.up_available {
            max_row_offset = -(MVREF_ROW_COLS << 1) + row_adj;
            if xd_h < height_8x8 {
                max_row_offset = -(2 << 1) + row_adj;
            }
            max_row_offset = find_valid_row_offset(&geom.tile, geom.mi_row, max_row_offset);
        }
        if geom.left_available {
            max_col_offset = -(MVREF_ROW_COLS << 1) + col_adj;
            if xd_w < width_8x8 {
                max_col_offset = -(2 << 1) + col_adj;
            }
            max_col_offset = find_valid_col_offset(&geom.tile, geom.mi_col, max_col_offset);
        }

        let mut stack = RefMvStack::new();
        let mut mode_ctx: i16 = 0;
        let mut processed_rows = 0;
        let mut processed_cols = 0;
        let mut col_match_count = 0u8;
        let mut row_match_count = 0u8;
        let mut newmv_count = 0u8;

        let scan_row = |q: &mut dyn FnMut(RefMvQuery) -> RefMvAnswer,
                        row_offset: i32,
                        stack: &mut RefMvStack,
                        row_match: &mut u8,
                        newmv: &mut u8,
                        processed: &mut i32| {
            let end_mi = xd_w.min(geom.mi_cols - geom.mi_col).min(width_64x64);
            let mut col_offset = 0;
            if row_offset.abs() > 1 {
                col_offset = 1;
                if (geom.mi_col & 0x1) != 0 && xd_w < width_8x8 {
                    col_offset -= 1;
                }
            }
            let use_step_16 = xd_w >= 16;
            let mut i = 0;
            while i < end_mi {
                let cand = load_mi(q, row_offset, col_offset + i);
                let n4_w = i32::from(mi_size_wide[cand.bsize as usize]);
                let mut len = xd_w.min(n4_w);
                if use_step_16 {
                    len = len.max(width_16x16);
                } else if row_offset.abs() > 1 {
                    len = len.max(width_8x8);
                }
                let mut weight = 2u16;
                if xd_w >= width_8x8 && xd_w <= n4_w {
                    let inc = (-max_row_offset + row_offset + 1)
                        .min(i32::from(mi_size_high[cand.bsize as usize]))
                        as u16;
                    weight = weight.max(inc);
                    *processed = i32::from(inc) - row_offset - 1;
                }
                add_ref_mv_candidate(
                    &cand,
                    cfg.rf,
                    stack,
                    row_match,
                    newmv,
                    cfg.gm_mv,
                    &cfg.gm_wmtypes,
                    (len * i32::from(weight)) as u16,
                );
                i += len;
            }
        };

        let scan_col = |q: &mut dyn FnMut(RefMvQuery) -> RefMvAnswer,
                        col_offset: i32,
                        stack: &mut RefMvStack,
                        col_match: &mut u8,
                        newmv: &mut u8,
                        processed: &mut i32| {
            let end_mi = xd_h.min(geom.mi_rows - geom.mi_row).min(height_64x64);
            let mut row_offset = 0;
            if col_offset.abs() > 1 {
                row_offset = 1;
                if (geom.mi_row & 0x1) != 0 && xd_h < height_8x8 {
                    row_offset -= 1;
                }
            }
            let use_step_16 = xd_h >= 16;
            let mut i = 0;
            while i < end_mi {
                let cand = load_mi(q, row_offset + i, col_offset);
                let n4_h = i32::from(mi_size_high[cand.bsize as usize]);
                let mut len = xd_h.min(n4_h);
                if use_step_16 {
                    len = len.max(height_16x16);
                } else if col_offset.abs() > 1 {
                    len = len.max(height_8x8);
                }
                let mut weight = 2;
                if xd_h >= height_8x8 && xd_h <= n4_h {
                    let inc = (-max_col_offset + col_offset + 1)
                        .min(i32::from(mi_size_wide[cand.bsize as usize]));
                    weight = weight.max(inc);
                    *processed = inc - col_offset - 1;
                }
                add_ref_mv_candidate(
                    &cand,
                    cfg.rf,
                    stack,
                    col_match,
                    newmv,
                    cfg.gm_mv,
                    &cfg.gm_wmtypes,
                    (len * weight) as u16,
                );
                i += len;
            }
        };

        if max_row_offset.abs() >= 1 {
            scan_row(
                &mut env_q,
                -1,
                &mut stack,
                &mut row_match_count,
                &mut newmv_count,
                &mut processed_rows,
            );
        }
        if max_col_offset.abs() >= 1 {
            scan_col(
                &mut env_q,
                -1,
                &mut stack,
                &mut col_match_count,
                &mut newmv_count,
                &mut processed_cols,
            );
        }
        if has_tr && is_inside(&geom.tile, geom.mi_col, geom.mi_row, -1, xd_w) {
            let cand = load_mi(&mut env_q, -1, xd_w);
            add_ref_mv_candidate(
                &cand,
                cfg.rf,
                &mut stack,
                &mut row_match_count,
                &mut newmv_count,
                cfg.gm_mv,
                &cfg.gm_wmtypes,
                (2 * width_8x8) as u16,
            );
        }

        let nearest_match = u8::from(row_match_count > 0) + u8::from(col_match_count > 0);
        let nearest_refmv_count = stack.count;
        for w in &mut stack.weights[..nearest_refmv_count] {
            *w = (i32::from(*w) + REF_CAT_LEVEL) as u16;
        }

        if cfg.allow_ref_frame_mvs {
            let add_tpl = |q: &mut dyn FnMut(RefMvQuery) -> RefMvAnswer,
                           blk_row: i32,
                           blk_col: i32,
                           stack: &mut RefMvStack,
                           mode_ctx: &mut i16|
             -> bool {
                let row_off = if (geom.mi_row & 0x1) != 0 {
                    blk_row
                } else {
                    blk_row + 1
                };
                let col_off = if (geom.mi_col & 0x1) != 0 {
                    blk_col
                } else {
                    blk_col + 1
                };
                if !is_inside(&geom.tile, geom.mi_col, geom.mi_row, row_off, col_off) {
                    return false;
                }
                let RefMvAnswer::Tpl(opt) = q(RefMvQuery::Tpl(row_off, col_off)) else {
                    unreachable!()
                };
                let Some((mfmv0, ref_frame_offset)) = opt else {
                    return false;
                };
                let RefMvAnswer::RefOh(frame0_index) = q(RefMvQuery::RefOh(cfg.rf[0])) else {
                    unreachable!()
                };
                let cur_offset_0 =
                    get_relative_dist(&cfg.order_hint_info, cfg.cur_frame_order_hint, frame0_index);
                let mut this_refmv =
                    get_mv_projection(mfmv0, cur_offset_0, i32::from(ref_frame_offset));
                lower_mv_precision(
                    &mut this_refmv,
                    cfg.allow_high_precision_mv,
                    cfg.force_integer_mv,
                );
                if i32::from(cfg.rf[1]) == NONE_FRAME as i32 {
                    if blk_row == 0
                        && blk_col == 0
                        && ((i32::from(this_refmv.row) - i32::from(cfg.gm_mv[0].row)).abs() >= 16
                            || (i32::from(this_refmv.col) - i32::from(cfg.gm_mv[0].col)).abs()
                                >= 16)
                    {
                        *mode_ctx = (i32::from(*mode_ctx) | (1 << GLOBALMV_OFFSET)) as i16;
                    }
                    let mut idx = 0usize;
                    while idx < stack.count {
                        if mv_eq(this_refmv, stack.entries[idx].this_mv) {
                            break;
                        }
                        idx += 1;
                    }
                    if idx < stack.count {
                        stack.weights[idx] = (i32::from(stack.weights[idx]) + 2) as u16;
                    } else if stack.count < MAX_REF_MV_STACK_SIZE as usize {
                        stack.entries[idx].this_mv = this_refmv;
                        stack.weights[idx] = 2;
                        stack.count += 1;
                    }
                } else {
                    let RefMvAnswer::RefOh(frame1_index) = q(RefMvQuery::RefOh(cfg.rf[1])) else {
                        unreachable!()
                    };
                    let cur_offset_1 = get_relative_dist(
                        &cfg.order_hint_info,
                        cfg.cur_frame_order_hint,
                        frame1_index,
                    );
                    let mut comp_refmv =
                        get_mv_projection(mfmv0, cur_offset_1, i32::from(ref_frame_offset));
                    lower_mv_precision(
                        &mut comp_refmv,
                        cfg.allow_high_precision_mv,
                        cfg.force_integer_mv,
                    );
                    if blk_row == 0
                        && blk_col == 0
                        && ((i32::from(this_refmv.row) - i32::from(cfg.gm_mv[0].row)).abs() >= 16
                            || (i32::from(this_refmv.col) - i32::from(cfg.gm_mv[0].col)).abs()
                                >= 16
                            || (i32::from(comp_refmv.row) - i32::from(cfg.gm_mv[1].row)).abs()
                                >= 16
                            || (i32::from(comp_refmv.col) - i32::from(cfg.gm_mv[1].col)).abs()
                                >= 16)
                    {
                        *mode_ctx = (i32::from(*mode_ctx) | (1 << GLOBALMV_OFFSET)) as i16;
                    }
                    let mut idx = 0usize;
                    while idx < stack.count {
                        if mv_eq(this_refmv, stack.entries[idx].this_mv)
                            && mv_eq(comp_refmv, stack.entries[idx].comp_mv)
                        {
                            break;
                        }
                        idx += 1;
                    }
                    if idx < stack.count {
                        stack.weights[idx] = (i32::from(stack.weights[idx]) + 2) as u16;
                    } else if stack.count < MAX_REF_MV_STACK_SIZE as usize {
                        stack.entries[idx].this_mv = this_refmv;
                        stack.entries[idx].comp_mv = comp_refmv;
                        stack.weights[idx] = 2;
                        stack.count += 1;
                    }
                }
                true
            };

            let mut is_available = false;
            let voffset = height_8x8.max(xd_h);
            let hoffset = width_8x8.max(xd_w);
            let blk_row_end = xd_h.min(height_64x64);
            let blk_col_end = xd_w.min(width_64x64);
            let tpl_sample_pos = [[voffset, -2], [voffset, hoffset], [voffset - 2, hoffset]];
            let allow_extension = xd_h >= height_8x8
                && xd_h < height_64x64
                && xd_w >= width_8x8
                && xd_w < width_64x64;
            let step_h = if xd_h >= height_64x64 {
                height_16x16
            } else {
                height_8x8
            };
            let step_w = if xd_w >= width_64x64 {
                width_16x16
            } else {
                width_8x8
            };
            let mut blk_row = 0;
            while blk_row < blk_row_end {
                let mut blk_col = 0;
                while blk_col < blk_col_end {
                    let ret = add_tpl(&mut env_q, blk_row, blk_col, &mut stack, &mut mode_ctx);
                    if blk_row == 0 && blk_col == 0 {
                        is_available = ret;
                    }
                    blk_col += step_w;
                }
                blk_row += step_h;
            }
            if !is_available {
                mode_ctx = (i32::from(mode_ctx) | (1 << GLOBALMV_OFFSET)) as i16;
            }
            if allow_extension {
                for &[r, c] in &tpl_sample_pos {
                    if check_sb_border(geom.mi_row, geom.mi_col, r, c) {
                        add_tpl(&mut env_q, r, c, &mut stack, &mut mode_ctx);
                    }
                }
            }
        }

        let mut dummy_newmv_count = 0u8;
        if is_inside(&geom.tile, geom.mi_col, geom.mi_row, -1, -1) {
            let cand = load_mi(&mut env_q, -1, -1);
            add_ref_mv_candidate(
                &cand,
                cfg.rf,
                &mut stack,
                &mut row_match_count,
                &mut dummy_newmv_count,
                cfg.gm_mv,
                &cfg.gm_wmtypes,
                (2 * width_8x8) as u16,
            );
        }

        for idx_0 in 2..=MVREF_ROW_COLS {
            let row_offset = -(idx_0 << 1) + 1 + row_adj;
            let col_offset = -(idx_0 << 1) + 1 + col_adj;
            if row_offset.abs() <= max_row_offset.abs() && row_offset.abs() > processed_rows {
                scan_row(
                    &mut env_q,
                    row_offset,
                    &mut stack,
                    &mut row_match_count,
                    &mut dummy_newmv_count,
                    &mut processed_rows,
                );
            }
            if col_offset.abs() <= max_col_offset.abs() && col_offset.abs() > processed_cols {
                scan_col(
                    &mut env_q,
                    col_offset,
                    &mut stack,
                    &mut col_match_count,
                    &mut dummy_newmv_count,
                    &mut processed_cols,
                );
            }
        }

        let ref_match_count = u8::from(row_match_count > 0) + u8::from(col_match_count > 0);
        match nearest_match {
            0 => {
                if ref_match_count >= 1 {
                    mode_ctx = (i32::from(mode_ctx) | 1) as i16;
                }
                if ref_match_count == 1 {
                    mode_ctx = (i32::from(mode_ctx) | (1 << REFMV_OFFSET)) as i16;
                } else if ref_match_count >= 2 {
                    mode_ctx = (i32::from(mode_ctx) | (2 << REFMV_OFFSET)) as i16;
                }
            }
            1 => {
                mode_ctx = (i32::from(mode_ctx) | if newmv_count > 0 { 2 } else { 3 }) as i16;
                if ref_match_count == 1 {
                    mode_ctx = (i32::from(mode_ctx) | (3 << REFMV_OFFSET)) as i16;
                } else if ref_match_count >= 2 {
                    mode_ctx = (i32::from(mode_ctx) | (4 << REFMV_OFFSET)) as i16;
                }
            }
            _ => {
                mode_ctx = (i32::from(mode_ctx) | if newmv_count >= 1 { 4 } else { 5 }) as i16;
                mode_ctx = (i32::from(mode_ctx) | (5 << REFMV_OFFSET)) as i16;
            }
        }

        bubble_sort_desc(
            &mut stack.entries,
            &mut stack.weights,
            0,
            nearest_refmv_count,
        );
        bubble_sort_desc(
            &mut stack.entries,
            &mut stack.weights,
            nearest_refmv_count,
            stack.count,
        );

        let mi_width = width_64x64.min(xd_w).min(geom.mi_cols - geom.mi_col);
        let mi_height = height_64x64.min(xd_h).min(geom.mi_rows - geom.mi_row);
        let mi_size = mi_width.min(mi_height);
        let bw_px = xd_w << MI_SIZE_LOG2;
        let bh_px = xd_h << MI_SIZE_LOG2;

        let mut mv_ref_list = [MV { row: 0, col: 0 }; MAX_MV_REF_CANDIDATES as usize];
        if i32::from(cfg.rf[1]) > NONE_FRAME as i32 {
            if stack.count < MAX_MV_REF_CANDIDATES as usize {
                let mut ref_id = [[MV { row: 0, col: 0 }; 2]; 2];
                let mut ref_diff = [[MV { row: 0, col: 0 }; 2]; 2];
                let mut ref_id_count = [0usize; 2];
                let mut ref_diff_count = [0usize; 2];
                let mut idx_3 = 0;
                while max_row_offset.abs() >= 1 && idx_3 < mi_size {
                    let cand = load_mi(&mut env_q, -1, idx_3);
                    process_compound_ref_mv_candidate(
                        &cand,
                        &cfg.ref_frame_sign_bias,
                        cfg.rf,
                        &mut ref_id,
                        &mut ref_id_count,
                        &mut ref_diff,
                        &mut ref_diff_count,
                    );
                    idx_3 += i32::from(mi_size_wide[cand.bsize as usize]);
                }
                let mut idx_4 = 0;
                while max_col_offset.abs() >= 1 && idx_4 < mi_size {
                    let cand = load_mi(&mut env_q, idx_4, -1);
                    process_compound_ref_mv_candidate(
                        &cand,
                        &cfg.ref_frame_sign_bias,
                        cfg.rf,
                        &mut ref_id,
                        &mut ref_id_count,
                        &mut ref_diff,
                        &mut ref_diff_count,
                    );
                    idx_4 += i32::from(mi_size_high[cand.bsize as usize]);
                }
                let mut comp_list = [[MV { row: 0, col: 0 }; 2]; 2];
                for idx_5 in 0..2 {
                    let mut comp_idx = 0usize;
                    let mut list_idx = 0usize;
                    while list_idx < ref_id_count[idx_5]
                        && comp_idx < MAX_MV_REF_CANDIDATES as usize
                    {
                        comp_list[comp_idx][idx_5] = ref_id[idx_5][list_idx];
                        list_idx += 1;
                        comp_idx += 1;
                    }
                    let mut list_idx_0 = 0usize;
                    while list_idx_0 < ref_diff_count[idx_5]
                        && comp_idx < MAX_MV_REF_CANDIDATES as usize
                    {
                        comp_list[comp_idx][idx_5] = ref_diff[idx_5][list_idx_0];
                        list_idx_0 += 1;
                        comp_idx += 1;
                    }
                    while comp_idx < MAX_MV_REF_CANDIDATES as usize {
                        comp_list[comp_idx][idx_5] = cfg.gm_mv[idx_5];
                        comp_idx += 1;
                    }
                }
                if stack.count != 0 {
                    c_assert!(
                        stack.count == 1,
                        c"*refmv_count == 1",
                        c"upstream/aom/av1/common/mvref_common.c",
                        724,
                        c"setup_ref_mv_list"
                    );
                    let pick = if mv_eq(comp_list[0][0], stack.entries[0].this_mv)
                        && mv_eq(comp_list[0][1], stack.entries[0].comp_mv)
                    {
                        1
                    } else {
                        0
                    };
                    stack.entries[stack.count].this_mv = comp_list[pick][0];
                    stack.entries[stack.count].comp_mv = comp_list[pick][1];
                    stack.weights[stack.count] = 2;
                    stack.count += 1;
                } else {
                    for pair in &comp_list[..MAX_MV_REF_CANDIDATES as usize] {
                        stack.entries[stack.count].this_mv = pair[0];
                        stack.entries[stack.count].comp_mv = pair[1];
                        stack.weights[stack.count] = 2;
                        stack.count += 1;
                    }
                }
            }
            c_assert!(
                stack.count >= 2,
                c"*refmv_count >= 2",
                c"upstream/aom/av1/common/mvref_common.c",
                745,
                c"setup_ref_mv_list"
            );
            for entry in &mut stack.entries[..stack.count] {
                clamp_mv_ref(&mut entry.this_mv, bw_px, bh_px, geom);
                clamp_mv_ref(&mut entry.comp_mv, bw_px, bh_px, geom);
            }
        } else {
            let mut idx_8 = 0;
            while max_row_offset.abs() >= 1
                && idx_8 < mi_size
                && stack.count < MAX_MV_REF_CANDIDATES as usize
            {
                let cand = load_mi(&mut env_q, -1, idx_8);
                process_single_ref_mv_candidate(
                    &cand,
                    &cfg.ref_frame_sign_bias,
                    cfg.ref_frame,
                    &mut stack,
                );
                idx_8 += i32::from(mi_size_wide[cand.bsize as usize]);
            }
            let mut idx_9 = 0;
            while max_col_offset.abs() >= 1
                && idx_9 < mi_size
                && stack.count < MAX_MV_REF_CANDIDATES as usize
            {
                let cand = load_mi(&mut env_q, idx_9, -1);
                process_single_ref_mv_candidate(
                    &cand,
                    &cfg.ref_frame_sign_bias,
                    cfg.ref_frame,
                    &mut stack,
                );
                idx_9 += i32::from(mi_size_high[cand.bsize as usize]);
            }
            for entry in &mut stack.entries[..stack.count] {
                clamp_mv_ref(&mut entry.this_mv, bw_px, bh_px, geom);
            }
            for slot in mv_ref_list
                .iter_mut()
                .take(MAX_MV_REF_CANDIDATES as usize)
                .skip(stack.count)
            {
                *slot = cfg.gm_mv[0];
            }
            for idx_12 in 0..stack.count.min(2) {
                mv_ref_list[idx_12] = stack.entries[idx_12].this_mv;
            }
        }

        RefMvListOutput {
            stack,
            mode_context: mode_ctx,
            mv_ref_list,
        }
    }

    #[inline]
    pub(super) fn compute_frame_sign_bias(
        oh: &OrderHintInfo,
        cur_order_hint: i32,
        ref_order_hints: &[Option<u32>; 7],
    ) -> [i32; 8] {
        let mut bias = [0i32; 8];
        for (i, &opt_oh) in ref_order_hints.iter().enumerate() {
            let rf = (LAST_FRAME as i32 + i as i32) as usize;
            if oh.enable_order_hint != 0 {
                if let Some(ref_oh) = opt_oh {
                    bias[rf] = i32::from(get_relative_dist(oh, ref_oh as i32, cur_order_hint) > 0);
                }
            }
        }
        bias
    }

    #[inline]
    pub(super) fn compute_ref_frame_side(
        oh: &OrderHintInfo,
        cur_order_hint: i32,
        ref_order_hints: &[Option<u32>; 7],
    ) -> [i8; 8] {
        let mut side = [0i8; 8];
        if oh.enable_order_hint == 0 {
            return side;
        }
        for (i, &opt_oh) in ref_order_hints.iter().enumerate() {
            let rf = (LAST_FRAME as i32 + i as i32) as usize;
            let order_hint = opt_oh.map_or(0, |v| v as i32);
            if get_relative_dist(oh, order_hint, cur_order_hint) > 0 {
                side[rf] = 1;
            } else if order_hint == cur_order_hint {
                side[rf] = -1;
            }
        }
        side
    }

    #[inline]
    pub(super) fn get_block_position(
        mi_rows: i32,
        mi_cols: i32,
        blk_row: i32,
        blk_col: i32,
        mv: MV,
        sign_bias: i32,
    ) -> Option<(i32, i32)> {
        let base_blk_row = (blk_row >> 3) << 3;
        let base_blk_col = (blk_col >> 3) << 3;
        let row_offset = if mv.row >= 0 {
            i32::from(mv.row) >> (4 + MI_SIZE_LOG2)
        } else {
            -((-i32::from(mv.row)) >> (4 + MI_SIZE_LOG2))
        };
        let col_offset = if mv.col >= 0 {
            i32::from(mv.col) >> (4 + MI_SIZE_LOG2)
        } else {
            -((-i32::from(mv.col)) >> (4 + MI_SIZE_LOG2))
        };
        let row = if sign_bias == 1 {
            blk_row - row_offset
        } else {
            blk_row + row_offset
        };
        let col = if sign_bias == 1 {
            blk_col - col_offset
        } else {
            blk_col + col_offset
        };
        if row < 0 || row >= (mi_rows >> 1) || col < 0 || col >= (mi_cols >> 1) {
            return None;
        }
        if row < base_blk_row - (MAX_OFFSET_HEIGHT >> 3)
            || row >= base_blk_row + 8 + (MAX_OFFSET_HEIGHT >> 3)
            || col < base_blk_col - (MAX_OFFSET_WIDTH >> 3)
            || col >= base_blk_col + 8 + (MAX_OFFSET_WIDTH >> 3)
        {
            return None;
        }
        Some((row, col))
    }

    pub(super) enum MfIo {
        Read(isize),
        Write(usize, TPL_MV_REF),
    }

    #[inline]
    pub(super) fn project_motion_field_row(
        blk_row: i32,
        mvs_cols: i32,
        mi_rows: i32,
        mi_cols: i32,
        mi_stride_half: i32,
        start_to_cur_offset: i32,
        ref_offset: &[i32; 8],
        dir: i32,
        mut io: impl FnMut(MfIo) -> Option<(MV_REFERENCE_FRAME, MV)>,
    ) {
        let sign_bias = dir >> 1;
        let row_base = (blk_row * mvs_cols) as isize;
        for blk_col in 0..mvs_cols {
            let Some((rf, fwd_mv)) = io(MfIo::Read(row_base + blk_col as isize)) else {
                unreachable!()
            };
            if i32::from(rf) > INTRA_FRAME as i32 {
                let ref_frame_offset = ref_offset[rf as usize];
                if ref_frame_offset.abs() <= MAX_FRAME_DISTANCE
                    && ref_frame_offset > 0
                    && start_to_cur_offset.abs() <= MAX_FRAME_DISTANCE
                {
                    let this_mv = get_mv_projection(fwd_mv, start_to_cur_offset, ref_frame_offset);
                    if let Some((mi_r, mi_c)) =
                        get_block_position(mi_rows, mi_cols, blk_row, blk_col, this_mv, sign_bias)
                    {
                        let mi_offset = (mi_r * mi_stride_half + mi_c) as usize;
                        io(MfIo::Write(
                            mi_offset,
                            TPL_MV_REF {
                                mfmv0: int_mv { as_mv: fwd_mv },
                                ref_frame_offset: ref_frame_offset as u8,
                            },
                        ));
                    }
                }
            }
        }
    }

    #[inline]
    fn record_sample(
        cand: &SampleNeighbor,
        pts: &mut [i32; 2 * LEAST_SQUARES_SAMPLES_MAX as usize],
        pts_inref: &mut [i32; 2 * LEAST_SQUARES_SAMPLES_MAX as usize],
        np: usize,
        row_offset: i32,
        sign_r: i32,
        col_offset: i32,
        sign_c: i32,
    ) {
        let bw = i32::from(block_size_wide[cand.bsize as usize]);
        let bh = i32::from(block_size_high[cand.bsize as usize]);
        let x = col_offset * MI_SIZE + sign_c * bw / 2 - 1;
        let y = row_offset * MI_SIZE + sign_r * bh / 2 - 1;
        pts[2 * np] = x * 8;
        pts[2 * np + 1] = y * 8;
        pts_inref[2 * np] = pts[2 * np] + i32::from(cand.mv0.col);
        pts_inref[2 * np + 1] = pts[2 * np + 1] + i32::from(cand.mv0.row);
    }

    #[inline]
    pub(super) fn select_samples(
        mv: MV,
        pts: &mut [i32],
        pts_inref: &mut [i32],
        len: usize,
        bsize: BLOCK_SIZE,
    ) -> u8 {
        let bw = i32::from(block_size_wide[bsize as usize]);
        let bh = i32::from(block_size_high[bsize as usize]);
        let thresh = clamp(bw.max(bh), 16, 112);
        let mut ret = 0usize;
        c_assert!(
            len <= (1 << 3),
            c"len <= LEAST_SQUARES_SAMPLES_MAX",
            c"upstream/aom/av1/common/mvref_common.c",
            1098,
            c"av1_selectSamples"
        );
        for i in 0..len {
            let diff = (pts_inref[2 * i] - pts[2 * i] - i32::from(mv.col)).abs()
                + (pts_inref[2 * i + 1] - pts[2 * i + 1] - i32::from(mv.row)).abs();
            if diff <= thresh {
                if ret != i {
                    pts[2 * ret] = pts[2 * i];
                    pts[2 * ret + 1] = pts[2 * i + 1];
                    pts_inref[2 * ret] = pts_inref[2 * i];
                    pts_inref[2 * ret + 1] = pts_inref[2 * i + 1];
                }
                ret += 1;
            }
        }
        ret.max(1) as u8
    }

    #[inline]
    pub(super) fn find_samples(
        geom: &BlockGeom,
        ref_frame: i32,
        pts: &mut [i32; 2 * LEAST_SQUARES_SAMPLES_MAX as usize],
        pts_inref: &mut [i32; 2 * LEAST_SQUARES_SAMPLES_MAX as usize],
        mut load_neighbor: impl FnMut(i32, i32) -> SampleNeighbor,
    ) -> u8 {
        let mut np = 0usize;
        let mut do_tl = true;
        let mut do_tr = true;
        let xd_w = i32::from(geom.width);
        let xd_h = i32::from(geom.height);
        let max_samples = LEAST_SQUARES_SAMPLES_MAX as usize;

        if geom.up_available {
            let mbmi = load_neighbor(-1, 0);
            let sb_w = i32::from(mi_size_wide[mbmi.bsize as usize]);
            if xd_w <= sb_w {
                let col_offset = (-geom.mi_col) % sb_w;
                if col_offset < 0 {
                    do_tl = false;
                }
                if col_offset + sb_w > xd_w {
                    do_tr = false;
                }
                if i32::from(mbmi.ref_frame[0]) == ref_frame
                    && i32::from(mbmi.ref_frame[1]) == NONE_FRAME as i32
                {
                    record_sample(&mbmi, pts, pts_inref, np, 0, -1, col_offset, 1);
                    np += 1;
                    if np >= max_samples {
                        return max_samples as u8;
                    }
                }
            } else {
                let limit = xd_w.min(geom.mi_cols - geom.mi_col);
                let mut i = 0;
                while i < limit {
                    let nb = load_neighbor(-1, i);
                    let w = i32::from(mi_size_wide[nb.bsize as usize]);
                    if i32::from(nb.ref_frame[0]) == ref_frame
                        && i32::from(nb.ref_frame[1]) == NONE_FRAME as i32
                    {
                        record_sample(&nb, pts, pts_inref, np, 0, -1, i, 1);
                        np += 1;
                        if np >= max_samples {
                            return max_samples as u8;
                        }
                    }
                    i += w;
                }
            }
        }
        c_assert!(
            np <= (1 << 3),
            c"np <= LEAST_SQUARES_SAMPLES_MAX",
            c"upstream/aom/av1/common/mvref_common.c",
            1168,
            c"av1_findSamples"
        );

        if geom.left_available {
            let mbmi = load_neighbor(0, -1);
            let sb_h = i32::from(mi_size_high[mbmi.bsize as usize]);
            if xd_h <= sb_h {
                let row_offset = (-geom.mi_row) % sb_h;
                if row_offset < 0 {
                    do_tl = false;
                }
                if i32::from(mbmi.ref_frame[0]) == ref_frame
                    && i32::from(mbmi.ref_frame[1]) == NONE_FRAME as i32
                {
                    record_sample(&mbmi, pts, pts_inref, np, row_offset, 1, 0, -1);
                    np += 1;
                    if np >= max_samples {
                        return max_samples as u8;
                    }
                }
            } else {
                let limit = xd_h.min(geom.mi_rows - geom.mi_row);
                let mut i = 0;
                while i < limit {
                    let nb = load_neighbor(i, -1);
                    let h = i32::from(mi_size_high[nb.bsize as usize]);
                    if i32::from(nb.ref_frame[0]) == ref_frame
                        && i32::from(nb.ref_frame[1]) == NONE_FRAME as i32
                    {
                        record_sample(&nb, pts, pts_inref, np, i, 1, 0, -1);
                        np += 1;
                        if np >= max_samples {
                            return max_samples as u8;
                        }
                    }
                    i += h;
                }
            }
        }
        c_assert!(
            np <= (1 << 3),
            c"np <= LEAST_SQUARES_SAMPLES_MAX",
            c"upstream/aom/av1/common/mvref_common.c",
            1207,
            c"av1_findSamples"
        );

        if do_tl && geom.left_available && geom.up_available {
            let nb = load_neighbor(-1, -1);
            if i32::from(nb.ref_frame[0]) == ref_frame
                && i32::from(nb.ref_frame[1]) == NONE_FRAME as i32
            {
                record_sample(&nb, pts, pts_inref, np, 0, -1, 0, -1);
                np += 1;
                if np >= max_samples {
                    return max_samples as u8;
                }
            }
        }
        c_assert!(
            np <= (1 << 3),
            c"np <= LEAST_SQUARES_SAMPLES_MAX",
            c"upstream/aom/av1/common/mvref_common.c",
            1222,
            c"av1_findSamples"
        );

        if do_tr
            && has_top_right(geom, xd_w.max(xd_h))
            && is_inside(&geom.tile, geom.mi_col, geom.mi_row, -1, xd_w)
        {
            let nb = load_neighbor(-1, xd_w);
            if i32::from(nb.ref_frame[0]) == ref_frame
                && i32::from(nb.ref_frame[1]) == NONE_FRAME as i32
            {
                record_sample(&nb, pts, pts_inref, np, 0, -1, xd_w, 1);
                np += 1;
                if np >= max_samples {
                    return max_samples as u8;
                }
            }
        }
        c_assert!(
            np <= (1 << 3),
            c"np <= LEAST_SQUARES_SAMPLES_MAX",
            c"upstream/aom/av1/common/mvref_common.c",
            1241,
            c"av1_findSamples"
        );
        np as u8
    }

    #[inline]
    pub(super) fn compute_skip_mode_info(
        oh: &OrderHintInfo,
        is_intra_only: bool,
        reference_mode: REFERENCE_MODE,
        cur_order_hint: i32,
        ref_order_hints_opt: &[Option<i32>; 7],
    ) -> (i32, i32, i32) {
        if oh.enable_order_hint == 0
            || is_intra_only
            || reference_mode as i32 == SINGLE_REFERENCE as i32
        {
            return (0, INVALID_IDX, INVALID_IDX);
        }
        let mut ref_order_hints = [-1i32, i32::MAX];
        let mut ref_idx = [INVALID_IDX, INVALID_IDX];
        for (i, &opt_oh) in ref_order_hints_opt.iter().enumerate() {
            if let Some(ref_oh) = opt_oh {
                let dist = get_relative_dist(oh, ref_oh, cur_order_hint);
                if dist < 0 {
                    if ref_order_hints[0] == -1
                        || get_relative_dist(oh, ref_oh, ref_order_hints[0]) > 0
                    {
                        ref_order_hints[0] = ref_oh;
                        ref_idx[0] = i as i32;
                    }
                } else if dist > 0
                    && (ref_order_hints[1] == i32::MAX
                        || get_relative_dist(oh, ref_oh, ref_order_hints[1]) < 0)
                {
                    ref_order_hints[1] = ref_oh;
                    ref_idx[1] = i as i32;
                }
            }
        }
        if ref_idx[0] != INVALID_IDX && ref_idx[1] != INVALID_IDX {
            return (1, ref_idx[0].min(ref_idx[1]), ref_idx[0].max(ref_idx[1]));
        }
        if ref_idx[0] != INVALID_IDX && ref_idx[1] == INVALID_IDX {
            ref_order_hints[1] = -1;
            for (i, &opt_oh) in ref_order_hints_opt.iter().enumerate() {
                if let Some(ref_oh) = opt_oh {
                    if ref_order_hints[0] != -1
                        && get_relative_dist(oh, ref_oh, ref_order_hints[0]) < 0
                        && (ref_order_hints[1] == -1
                            || get_relative_dist(oh, ref_oh, ref_order_hints[1]) > 0)
                    {
                        ref_order_hints[1] = ref_oh;
                        ref_idx[1] = i as i32;
                    }
                }
            }
            if ref_order_hints[1] != -1 {
                return (1, ref_idx[0].min(ref_idx[1]), ref_idx[0].max(ref_idx[1]));
            }
        }
        (0, INVALID_IDX, INVALID_IDX)
    }

    #[inline]
    pub(super) fn compute_frame_refs(
        oh: &OrderHintInfo,
        cur_order_hint: i32,
        slot_order_hints: &[Option<i32>; 8],
        lst_map_idx: i32,
        gld_map_idx: i32,
    ) -> Result<[i32; 7], FrameRefError> {
        c_assert!(
            oh.enable_order_hint != 0,
            c"cm->seq_params->order_hint_info.enable_order_hint",
            c"upstream/aom/av1/common/mvref_common.c",
            1351,
            c"av1_set_frame_refs"
        );
        c_assert!(
            oh.order_hint_bits_minus_1 >= 0,
            c"cm->seq_params->order_hint_info.order_hint_bits_minus_1 >= 0",
            c"upstream/aom/av1/common/mvref_common.c",
            1352,
            c"av1_set_frame_refs"
        );
        let cur_frame_sort_idx = 1 << oh.order_hint_bits_minus_1;
        let mut info: [(i32, i32); 8] = [(0, -1); 8]; // (map_idx, sort_idx)
        let mut lst_frame_sort_idx = -1;
        let mut gld_frame_sort_idx = -1;
        for (i, &opt_offset) in slot_order_hints.iter().enumerate() {
            let map_idx = i as i32;
            let mut sort_idx = -1;
            if let Some(offset) = opt_offset {
                sort_idx = if offset == -1 {
                    -1
                } else {
                    cur_frame_sort_idx + get_relative_dist(oh, offset, cur_order_hint)
                };
                c_assert!(
                    sort_idx >= -1,
                    c"ref_frame_info[i].sort_idx >= -1",
                    c"upstream/aom/av1/common/mvref_common.c",
                    1379,
                    c"av1_set_frame_refs"
                );
                if map_idx == lst_map_idx {
                    lst_frame_sort_idx = sort_idx;
                }
                if map_idx == gld_map_idx {
                    gld_frame_sort_idx = sort_idx;
                }
            }
            info[i] = (map_idx, sort_idx);
        }
        if lst_frame_sort_idx == -1 || lst_frame_sort_idx >= cur_frame_sort_idx {
            return Err(FrameRefError::LookaheadLast);
        }
        if gld_frame_sort_idx == -1 || gld_frame_sort_idx >= cur_frame_sort_idx {
            return Err(FrameRefError::LookaheadGolden);
        }
        // Exact match with `compare_ref_frame_info`: sort by `(sort_idx, map_idx)`.
        info.sort_by_key(|&(map_idx, sort_idx)| (sort_idx, map_idx));

        let mut remapped = [0i32; 7];
        let mut ref_flag_list = [false; 7];
        let mut fwd_start_idx: i32 = 0;
        let mut fwd_end_idx: i32 = REF_FRAMES as i32 - 1;
        for (i, &(_, sort_idx)) in info.iter().enumerate() {
            if sort_idx == -1 {
                fwd_start_idx += 1;
            } else if sort_idx >= cur_frame_sort_idx {
                fwd_end_idx = i as i32 - 1;
                break;
            }
        }
        let mut bwd_start_idx = fwd_end_idx + 1;
        let mut bwd_end_idx = REF_FRAMES as i32 - 1;
        if bwd_start_idx <= bwd_end_idx {
            let slot = (ALTREF_FRAME as i32 - LAST_FRAME as i32) as usize;
            remapped[slot] = info[bwd_end_idx as usize].0;
            ref_flag_list[slot] = true;
            bwd_end_idx -= 1;
        }
        if bwd_start_idx <= bwd_end_idx {
            let slot = (BWDREF_FRAME as i32 - LAST_FRAME as i32) as usize;
            remapped[slot] = info[bwd_start_idx as usize].0;
            ref_flag_list[slot] = true;
            bwd_start_idx += 1;
        }
        if bwd_start_idx <= bwd_end_idx {
            let slot = (ALTREF2_FRAME as i32 - LAST_FRAME as i32) as usize;
            remapped[slot] = info[bwd_start_idx as usize].0;
            ref_flag_list[slot] = true;
        }
        for i in fwd_start_idx..=fwd_end_idx {
            let map_idx = info[i as usize].0;
            if map_idx == lst_map_idx {
                let slot = (LAST_FRAME as i32 - LAST_FRAME as i32) as usize;
                remapped[slot] = map_idx;
                ref_flag_list[slot] = true;
            }
            if map_idx == gld_map_idx {
                let slot = (GOLDEN_FRAME as i32 - LAST_FRAME as i32) as usize;
                remapped[slot] = map_idx;
                ref_flag_list[slot] = true;
            }
        }
        c_assert!(
            ref_flag_list[(LAST_FRAME as i32 - LAST_FRAME as i32) as usize]
                && ref_flag_list[(GOLDEN_FRAME as i32 - LAST_FRAME as i32) as usize],
            c"ref_flag_list[LAST_FRAME - LAST_FRAME] == 1 && ref_flag_list[GOLDEN_FRAME - LAST_FRAME] == 1",
            c"upstream/aom/av1/common/mvref_common.c",
            1464,
            c"av1_set_frame_refs"
        );
        let mut ref_idx = 0usize;
        while ref_idx < (INTER_REFS_PER_FRAME as usize - 2) {
            let slot = (i32::from(REF_FRAME_LIST[ref_idx]) - LAST_FRAME as i32) as usize;
            if !ref_flag_list[slot] {
                while fwd_start_idx <= fwd_end_idx
                    && (info[fwd_end_idx as usize].0 == lst_map_idx
                        || info[fwd_end_idx as usize].0 == gld_map_idx)
                {
                    fwd_end_idx -= 1;
                }
                if fwd_start_idx > fwd_end_idx {
                    break;
                }
                remapped[slot] = info[fwd_end_idx as usize].0;
                ref_flag_list[slot] = true;
                fwd_end_idx -= 1;
            }
            ref_idx += 1;
        }
        while ref_idx < (INTER_REFS_PER_FRAME as usize - 2) {
            let slot = (i32::from(REF_FRAME_LIST[ref_idx]) - LAST_FRAME as i32) as usize;
            if !ref_flag_list[slot] {
                remapped[slot] = info[fwd_start_idx as usize].0;
                ref_flag_list[slot] = true;
            }
            ref_idx += 1;
        }
        for &flag in &ref_flag_list {
            c_assert!(
                flag,
                c"ref_flag_list[i] == 1",
                c"upstream/aom/av1/common/mvref_common.c",
                1508,
                c"av1_set_frame_refs"
            );
        }
        Ok(remapped)
    }

    #[inline]
    pub(super) fn collect_neighbors_ref_counts(
        above: Option<[MV_REFERENCE_FRAME; 2]>,
        left: Option<[MV_REFERENCE_FRAME; 2]>,
    ) -> [u8; 8] {
        let mut counts = [0u8; 8];
        for nb in [above, left].into_iter().flatten() {
            let r0 = nb[0] as usize;
            counts[r0] = counts[r0].wrapping_add(1);
            if i32::from(nb[1]) > INTRA_FRAME as i32 {
                let r1 = nb[1] as usize;
                counts[r1] = counts[r1].wrapping_add(1);
            }
        }
        counts
    }

    #[inline]
    pub(super) fn drl_ctx(w0: u16, w1: u16) -> u8 {
        let w0 = i32::from(w0);
        let w1 = i32::from(w1);
        if w0 >= REF_CAT_LEVEL && w1 >= REF_CAT_LEVEL {
            0
        } else if w0 >= REF_CAT_LEVEL && w1 < REF_CAT_LEVEL {
            1
        } else if w0 < REF_CAT_LEVEL && w1 < REF_CAT_LEVEL {
            2
        } else {
            0
        }
    }

    #[inline]
    pub(super) fn find_ref_dv(tile: &TileInfo, mib_size: i32, mi_row: i32) -> MV {
        let full = if mi_row - mib_size < tile.mi_row_start {
            FULLPEL_MV {
                row: 0,
                col: (-MI_SIZE * mib_size - INTRABC_DELAY_PIXELS) as i16,
            }
        } else {
            FULLPEL_MV {
                row: (-MI_SIZE * mib_size) as i16,
                col: 0,
            }
        };
        mv_core::get_mv_from_fullmv(&full)
    }

    #[inline]
    #[allow(clippy::too_many_arguments)]
    pub(super) fn is_dv_valid(
        dv: MV,
        tile: &TileInfo,
        is_chroma_ref: bool,
        num_planes: i32,
        chroma_ssx: i32,
        chroma_ssy: i32,
        mi_row: i32,
        mi_col: i32,
        bsize: BLOCK_SIZE,
        mib_size_log2: i32,
    ) -> i32 {
        let bw = i32::from(block_size_wide[bsize as usize]);
        let bh = i32::from(block_size_high[bsize as usize]);
        const SCALE_PX_TO_MV: i32 = 8;
        if (i32::from(dv.row) & (SCALE_PX_TO_MV - 1)) != 0
            || (i32::from(dv.col) & (SCALE_PX_TO_MV - 1)) != 0
        {
            return 0;
        }
        let src_top_edge = mi_row * MI_SIZE * SCALE_PX_TO_MV + i32::from(dv.row);
        let tile_top_edge = tile.mi_row_start * MI_SIZE * SCALE_PX_TO_MV;
        if src_top_edge < tile_top_edge {
            return 0;
        }
        let src_left_edge = mi_col * MI_SIZE * SCALE_PX_TO_MV + i32::from(dv.col);
        let tile_left_edge = tile.mi_col_start * MI_SIZE * SCALE_PX_TO_MV;
        if src_left_edge < tile_left_edge {
            return 0;
        }
        let src_bottom_edge = (mi_row * MI_SIZE + bh) * SCALE_PX_TO_MV + i32::from(dv.row);
        let tile_bottom_edge = tile.mi_row_end * MI_SIZE * SCALE_PX_TO_MV;
        if src_bottom_edge > tile_bottom_edge {
            return 0;
        }
        let src_right_edge = (mi_col * MI_SIZE + bw) * SCALE_PX_TO_MV + i32::from(dv.col);
        let tile_right_edge = tile.mi_col_end * MI_SIZE * SCALE_PX_TO_MV;
        if src_right_edge > tile_right_edge {
            return 0;
        }
        if is_chroma_ref && num_planes > 1 {
            if bw < 8 && chroma_ssx != 0 && src_left_edge < tile_left_edge + 4 * SCALE_PX_TO_MV {
                return 0;
            }
            if bh < 8 && chroma_ssy != 0 && src_top_edge < tile_top_edge + 4 * SCALE_PX_TO_MV {
                return 0;
            }
        }
        let max_mib_size = 1 << mib_size_log2;
        let active_sb_row = mi_row >> mib_size_log2;
        let active_sb64_col = (mi_col * MI_SIZE) >> 6;
        let sb_size = max_mib_size * MI_SIZE;
        let src_sb_row = ((src_bottom_edge >> 3) - 1) / sb_size;
        let src_sb64_col = ((src_right_edge >> 3) - 1) >> 6;
        let total_sb64_per_row = ((tile.mi_col_end - tile.mi_col_start - 1) >> 4) + 1;
        let active_sb64 = active_sb_row * total_sb64_per_row + active_sb64_col;
        let src_sb64 = src_sb_row * total_sb64_per_row + src_sb64_col;
        if src_sb64 >= active_sb64 - INTRABC_DELAY_SB64 {
            return 0;
        }
        let gradient = 1 + INTRABC_DELAY_SB64 + i32::from(sb_size > 64);
        let wf_offset = gradient * (active_sb_row - src_sb_row);
        if src_sb_row > active_sb_row
            || src_sb64_col >= active_sb64_col - INTRABC_DELAY_SB64 + wf_offset
        {
            return 0;
        }
        1
    }

    #[inline]
    pub(super) fn get_uni_comp_ref_idx(rf: [MV_REFERENCE_FRAME; 2]) -> i8 {
        if i32::from(rf[1]) <= INTRA_FRAME as i32 {
            return -1;
        }
        if i32::from(rf[0]) < BWDREF_FRAME as i32 && i32::from(rf[1]) >= BWDREF_FRAME as i32 {
            return -1;
        }
        for ref_idx in 0..TOTAL_UNIDIR_COMP_REFS as i32 {
            if rf[0] == comp_ref0(ref_idx) && rf[1] == comp_ref1(ref_idx) {
                return ref_idx as i8;
            }
        }
        -1
    }

    #[inline]
    pub(super) fn ref_frame_type(rf: [MV_REFERENCE_FRAME; 2]) -> i8 {
        if i32::from(rf[1]) > INTRA_FRAME as i32 {
            let uni_comp_ref_idx = get_uni_comp_ref_idx(rf);
            if uni_comp_ref_idx >= 0 {
                let idx = REF_FRAMES as i32
                    + FWD_REFS as i32 * BWD_REFS as i32
                    + i32::from(uni_comp_ref_idx);
                c_assert!(
                    idx < REF_FRAMES as i32
                        + (FWD_REFS as i32 * BWD_REFS as i32 + TOTAL_UNIDIR_COMP_REFS as i32),
                    c"(REF_FRAMES + FWD_REFS * BWD_REFS + uni_comp_ref_idx) < MODE_CTX_REF_FRAMES",
                    c"upstream/aom/av1/common/mvref_common.h",
                    118,
                    c"av1_ref_frame_type"
                );
                return idx as i8;
            }
            return (REF_FRAMES as i32
                + (i32::from(rf[0]) - LAST_FRAME as i32)
                + (i32::from(rf[1]) - BWDREF_FRAME as i32) * FWD_REFS as i32)
                as i8;
        }
        rf[0]
    }

    #[inline]
    pub(super) fn compute_gm_mvs(
        gm: &[WarpedMotionParams; 8],
        ref_frame: MV_REFERENCE_FRAME,
        rf: [MV_REFERENCE_FRAME; 2],
        allow_hp: i32,
        bsize: BLOCK_SIZE,
        mi_col: i32,
        mi_row: i32,
        force_int: i32,
    ) -> ([int_mv; 2], Option<int_mv>) {
        let z = int_mv {
            as_mv: MV { row: 0, col: 0 },
        };
        if i32::from(ref_frame) == INTRA_FRAME as i32 {
            return ([z, z], Some(int_mv { as_int: INVALID_MV }));
        }
        if i32::from(ref_frame) < REF_FRAMES as i32 {
            let imv = mv_core::gm_get_motion_vector(
                &gm[ref_frame as usize],
                allow_hp,
                bsize,
                mi_col,
                mi_row,
                force_int,
            );
            ([imv, z], Some(imv))
        } else {
            let m0 = mv_core::gm_get_motion_vector(
                &gm[rf[0] as usize],
                allow_hp,
                bsize,
                mi_col,
                mi_row,
                force_int,
            );
            let m1 = mv_core::gm_get_motion_vector(
                &gm[rf[1] as usize],
                allow_hp,
                bsize,
                mi_col,
                mi_row,
                force_int,
            );
            ([m0, m1], None)
        }
    }

    #[inline]
    pub(super) fn prepare_mf_projection(
        oh: &OrderHintInfo,
        cur_oh: i32,
        frame_type: FRAME_TYPE,
        buf_rows: i32,
        buf_cols: i32,
        mi_rows: i32,
        mi_cols: i32,
        start_oh: i32,
        ref_ohs: [u32; 7],
        dir: i32,
    ) -> Option<(i32, [i32; 8], i32, i32)> {
        if frame_type as i32 == KEY_FRAME as i32
            || frame_type as i32 == INTRA_ONLY_FRAME as i32
            || buf_rows != mi_rows
            || buf_cols != mi_cols
        {
            return None;
        }
        let mut s2c = get_relative_dist(oh, start_oh, cur_oh);
        if dir == 2 {
            s2c = -s2c;
        }
        let mut roff = [0i32; 8];
        for rf in LAST_FRAME as i32..=INTER_REFS_PER_FRAME as i32 {
            roff[rf as usize] = get_relative_dist(
                oh,
                start_oh,
                ref_ohs[(rf - LAST_FRAME as i32) as usize] as i32,
            );
        }
        Some((s2c, roff, (mi_rows + 1) >> 1, (mi_cols + 1) >> 1))
    }

    #[inline]
    pub(super) fn run_motion_field_schedule(
        oh: &OrderHintInfo,
        cur_oh: i32,
        has_last: bool,
        alt_of_lst: i32,
        ref_oh: &[i32; 7],
        mut project: impl FnMut(MV_REFERENCE_FRAME, i32) -> bool,
    ) {
        let mut stamp = MFMV_STACK_SIZE - 1;
        let gld = (GOLDEN_FRAME as i32 - LAST_FRAME as i32) as usize;
        let bwd = (BWDREF_FRAME as i32 - LAST_FRAME as i32) as usize;
        let alt2 = (ALTREF2_FRAME as i32 - LAST_FRAME as i32) as usize;
        let alt = (ALTREF_FRAME as i32 - LAST_FRAME as i32) as usize;
        if has_last {
            if alt_of_lst != ref_oh[gld] {
                let _ = project(LAST_FRAME as i32 as MV_REFERENCE_FRAME, 2);
            }
            stamp -= 1;
        }
        if get_relative_dist(oh, ref_oh[bwd], cur_oh) > 0
            && project(BWDREF_FRAME as i32 as MV_REFERENCE_FRAME, 0)
        {
            stamp -= 1;
        }
        if get_relative_dist(oh, ref_oh[alt2], cur_oh) > 0
            && project(ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME, 0)
        {
            stamp -= 1;
        }
        if get_relative_dist(oh, ref_oh[alt], cur_oh) > 0
            && stamp >= 0
            && project(ALTREF_FRAME as i32 as MV_REFERENCE_FRAME, 0)
        {
            stamp -= 1;
        }
        if stamp >= 0 {
            let _ = project(LAST2_FRAME as i32 as MV_REFERENCE_FRAME, 2);
        }
    }

    #[inline]
    pub(super) fn assert_ref_buf_live(ref_count: i32) {
        c_assert!(
            ref_count > 0,
            c"buf->ref_count > 0",
            c"upstream/aom/av1/common/mvref_common.c",
            1371,
            c"av1_set_frame_refs"
        );
    }

    #[inline]
    pub(super) fn frame_ref_error_msg(err: FrameRefError) -> &'static ::core::ffi::CStr {
        match err {
            FrameRefError::LookaheadLast => c"Inter frame requests a look-ahead frame as LAST",
            FrameRefError::LookaheadGolden => c"Inter frame requests a look-ahead frame as GOLDEN",
        }
    }

    #[inline]
    pub(super) fn mode_context_analyzer(rf1: MV_REFERENCE_FRAME, ctx: i16) -> i16 {
        if i32::from(rf1) <= INTRA_FRAME as i32 {
            return ctx;
        }
        let newmv_ctx = i32::from(ctx) & NEWMV_CTX_MASK;
        let refmv_ctx = (i32::from(ctx) >> REFMV_OFFSET) & REFMV_CTX_MASK;
        compound_mode_ctx_map[(refmv_ctx >> 1) as usize][newmv_ctx.min(4) as usize] as i16
    }

    pub(super) fn run_copy_frame_mvs(
        xm: i32,
        ym: i32,
        rf: [MV_REFERENCE_FRAME; 2],
        mvs: [MV; 2],
        side: &[i8; 8],
        mut fill_row: impl FnMut(usize, MV_REF),
    ) {
        let (xh, yh) = ((xm + 1) >> 1, (ym + 1) >> 1);
        if xh <= 0 || yh <= 0 {
            return;
        }
        let (out_rf, out_mv) = select_frame_mv_ref(rf, mvs, side);
        let entry = MV_REF {
            mv: int_mv { as_mv: out_mv },
            ref_frame: out_rf,
        };
        for h in 0..yh as usize {
            fill_row(h, entry);
        }
    }

    pub(super) fn run_mf_projection(
        oh: &OrderHintInfo,
        cur_oh: i32,
        frame_type: FRAME_TYPE,
        b_rows: i32,
        b_cols: i32,
        mr: i32,
        mc: i32,
        ms: i32,
        b_oh: i32,
        b_rohs: [u32; 7],
        dir: i32,
        mut io: impl FnMut(MfIo) -> Option<(MV_REFERENCE_FRAME, MV)>,
    ) -> bool {
        let Some((s2c, roff, mrows, mcols)) = prepare_mf_projection(
            oh, cur_oh, frame_type, b_rows, b_cols, mr, mc, b_oh, b_rohs, dir,
        ) else {
            return false;
        };
        for br in 0..mrows {
            project_motion_field_row(br, mcols, mr, mc, ms, s2c, &roff, dir, &mut io);
        }
        true
    }

    pub(super) fn init_tpl_mvs(buf: &mut [::core::mem::MaybeUninit<TPL_MV_REF>]) {
        buf.fill(::core::mem::MaybeUninit::new(TPL_MV_REF {
            mfmv0: int_mv { as_int: INVALID_MV },
            ref_frame_offset: 0,
        }));
    }

    pub(super) fn tpl_mvs_len(mi_rows: i32, mi_stride: i32) -> usize {
        (((mi_rows + MAX_MIB_SIZE) >> 1) * (mi_stride >> 1)) as usize
    }

    #[inline]
    pub(super) fn mbmi_is_inter(c: &MB_MODE_INFO) -> bool {
        c.use_intrabc() != 0 || i32::from(c.ref_frame[0]) > INTRA_FRAME
    }

    #[inline]
    pub(super) fn candidate_info_from_mbmi(c: &MB_MODE_INFO, mv: [MV; 2]) -> CandidateInfo {
        CandidateInfo {
            bsize: c.bsize,
            mode: c.mode,
            is_inter: mbmi_is_inter(c),
            ref_frame: c.ref_frame,
            mv,
        }
    }

    #[inline]
    pub(super) fn best_ref_mvs(mut m: [MV; 2], hp: i32, is_int: i32) -> (int_mv, int_mv) {
        lower_mv_precision(&mut m[0], hp, is_int);
        lower_mv_precision(&mut m[1], hp, is_int);
        (int_mv { as_mv: m[0] }, int_mv { as_mv: m[1] })
    }

    #[inline]
    pub(super) fn apply_frame_buf_refs(
        cf: &mut RefCntBuffer,
        cur: &CurrentFrame,
        base_qindex: i32,
        refs: [Option<(u32, u32)>; 7],
    ) {
        cf.order_hint = cur.order_hint;
        cf.display_order_hint = cur.display_order_hint;
        cf.pyramid_level = cur.pyramid_level;
        cf.base_qindex = base_qindex;
        cf.filter_level = [-1, -1];
        for (s, entry) in refs.into_iter().enumerate() {
            if let Some((oh, doh)) = entry {
                cf.ref_order_hints[s] = oh;
                cf.ref_display_order_hint[s] = doh;
            }
        }
    }

    #[inline]
    pub(super) fn mf_ref_meta_from_buf(b: &RefCntBuffer) -> (MfRefMeta, u32) {
        (
            MfRefMeta {
                frame_type: b.frame_type,
                mi_rows: b.mi_rows,
                mi_cols: b.mi_cols,
                order_hint: b.order_hint as i32,
                ref_order_hints: b.ref_order_hints,
            },
            b.display_order_hint,
        )
    }

    #[inline]
    pub(super) fn collect_neighbors_from_opt(
        above: Option<&MB_MODE_INFO>,
        left: Option<&MB_MODE_INFO>,
    ) -> [u8; 8] {
        let rf = |m: &MB_MODE_INFO| mbmi_is_inter(m).then_some(m.ref_frame);
        collect_neighbors_ref_counts(above.and_then(rf), left.and_then(rf))
    }

    #[inline]
    pub(super) fn is_dv_valid_from_xd(
        dv: MV,
        xd: &MACROBLOCKD,
        num_planes: i32,
        r: i32,
        c: i32,
        bs: BLOCK_SIZE,
        ml2: i32,
    ) -> i32 {
        let (sx, sy) = if xd.is_chroma_ref && num_planes > 1 {
            (xd.plane[1].subsampling_x, xd.plane[1].subsampling_y)
        } else {
            (0, 0)
        };
        is_dv_valid(
            dv,
            &xd.tile,
            xd.is_chroma_ref,
            num_planes,
            sx,
            sy,
            r,
            c,
            bs,
            ml2,
        )
    }

    #[derive(Clone, Copy)]
    pub(super) struct MfRefMeta {
        pub frame_type: FRAME_TYPE,
        pub mi_rows: i32,
        pub mi_cols: i32,
        pub order_hint: i32,
        pub ref_order_hints: [u32; 7],
    }
}

mod env {
    use ::core::mem::MaybeUninit;

    use crate::aom::aom_codec::aom_internal_error;
    use crate::av1::common::av1_common_int::{frame_is_intra_only, get_ref_frame_buf};
    use crate::types::*;

    use super::core;

    const MODE_CTX_SLOTS: i32 = (REF_FRAMES as i32)
        + (FWD_REFS as i32) * (BWD_REFS as i32)
        + (TOTAL_UNIDIR_COMP_REFS as i32);

    #[derive(Clone, Copy)]
    pub(super) enum CmMutKind {
        BufRefs,
        SignBias,
        RefSide,
        MotionField,
        SkipMode,
    }

    pub(super) enum MvOp {
        CmMut(*mut AV1_COMMON, CmMutKind),
        CopyMvs(*const AV1_COMMON, *const MB_MODE_INFO, i32, i32, i32, i32),
        FindMv(
            *const AV1_COMMON,
            *const MACROBLOCKD,
            *mut MB_MODE_INFO,
            MV_REFERENCE_FRAME,
            *mut u8,
            *mut [CANDIDATE_MV; 8],
            *mut [u16; 8],
            *mut [int_mv; 2],
            *mut int_mv,
            *mut i16,
        ),
        FindSamp(*const AV1_COMMON, *mut MACROBLOCKD, *mut i32, *mut i32),
        SetRefs(*mut AV1_COMMON, *mut i32, i32, i32),
    }

    pub(super) enum RawCmd<'a> {
        CopyInit,
        CopyFill(usize, MV_REF),
        SetRefs,
        RefBuf(usize),
        WriteRefs([i32; 7]),
        ErrRef(core::FrameRefError),
        ReadCm,
        RefMeta(MV_REFERENCE_FRAME),
        WriteBufRefs(i32, [Option<(u32, u32)>; 7]),
        WriteBias([i32; 8]),
        WriteSide([i8; 8]),
        WriteSkip((i32, i32, i32)),
        TplInit,
        TplWr(usize, TPL_MV_REF),
        MfCell(usize, isize),
        FsInit,
        FsNb(i32, i32, i32),
        FsCopy(&'a [i32], &'a [i32]),
        FmInit,
        FmCand(i32, i32),
        FmTpl(i32, i32),
        FmRefOh(MV_REFERENCE_FRAME),
        WrGm(int_mv),
        WrHdr(u8, i16),
        WrSlot(usize, int_mv, Option<int_mv>, u16),
        WrList(int_mv, int_mv),
    }

    pub(super) enum RawRes {
        None,
        CopyMeta([MV_REFERENCE_FRAME; 2], [MV; 2], [i8; 8]),
        SetRefs(OrderHintInfo, i32, [bool; 8]),
        RefBuf(i32, i32),
        Cm(
            OrderHintInfo,
            i32,
            i32,
            bool,
            i32,
            REFERENCE_MODE,
            i32,
            i32,
            i32,
        ),
        RefMeta(Option<(core::MfRefMeta, u32)>),
        MfCell(MV_REFERENCE_FRAME, MV),
        FsInit(core::BlockGeom, i32),
        FsNb(core::SampleNeighbor),
        FmInit(core::SetupRefMvConfig, Option<int_mv>),
        FmCand(core::CandidateInfo),
        Tpl(Option<(MV, u8)>),
        Oh(i32),
    }

    pub(super) struct MvCall(MvOp);

    #[inline(always)]
    fn checked_mi_offset(
        tile: TileInfo,
        mi_row: i32,
        mi_col: i32,
        mi_rows: i32,
        mi_cols: i32,
        mi_stride: i32,
        ro: i32,
        co: i32,
    ) -> isize {
        let nr = mi_row.checked_add(ro).expect("mi row overflow");
        let nc = mi_col.checked_add(co).expect("mi col overflow");
        assert!(
            nr >= tile.mi_row_start
                && nr < tile.mi_row_end
                && nr >= 0
                && nr < mi_rows
                && nc >= tile.mi_col_start
                && nc < tile.mi_col_end
                && nc >= 0
                && nc < mi_cols,
            "neighbor mi offset out of bounds"
        );
        (ro as isize)
            .checked_mul(mi_stride as isize)
            .and_then(|v| v.checked_add(co as isize))
            .expect("mi stride offset overflow")
    }

    #[inline(always)]
    fn checked_copy_fill(
        r: i32,
        c: i32,
        xm: i32,
        ym: i32,
        mi_cols: i32,
        h: usize,
    ) -> (isize, usize) {
        let (xh, yh, st) = ((xm + 1) >> 1, (ym + 1) >> 1, (mi_cols + 1) >> 1);
        assert!(xh > 0 && yh > 0 && r >= 0 && c >= 0 && st >= 0);
        assert!(h < yh as usize, "copy_mvs row out of bounds");
        let row = isize::try_from(r >> 1)
            .ok()
            .and_then(|v| v.checked_add(isize::try_from(h).ok()?))
            .expect("copy_mvs row overflow");
        let off = row
            .checked_mul(st as isize)
            .and_then(|v| v.checked_add((c >> 1) as isize))
            .expect("copy_mvs offset overflow");
        (off, xh as usize)
    }

    #[inline(always)]
    fn checked_mf_idx(mi_rows: i32, mi_cols: i32, i: isize) -> usize {
        let iu = usize::try_from(i).expect("negative MfCell idx");
        let cap = usize::try_from((mi_rows + 1) >> 1)
            .ok()
            .and_then(|r| usize::try_from((mi_cols + 1) >> 1).ok()?.checked_mul(r))
            .expect("invalid mvs cap");
        assert!(iu < cap);
        iu
    }

    #[inline(always)]
    fn checked_tpl_off(
        mi_row: i32,
        mi_col: i32,
        ro: i32,
        co: i32,
        mi_rows: i32,
        mi_stride: i32,
    ) -> isize {
        let tr = mi_row.checked_add(ro).expect("tpl row overflow") >> 1;
        let tc = mi_col.checked_add(co).expect("tpl col overflow") >> 1;
        let (max_r, max_c) = ((mi_rows + MAX_MIB_SIZE) >> 1, mi_stride >> 1);
        assert!(tr >= 0 && tr < max_r && tc >= 0 && tc < max_c);
        (tr as isize)
            .checked_mul(max_c as isize)
            .and_then(|v| v.checked_add(tc as isize))
            .expect("tpl offset overflow")
    }

    #[inline(always)]
    fn build_cm_res(cm: &AV1_COMMON, seq: &SequenceHeader, coh: i32, intra: bool) -> RawRes {
        RawRes::Cm(
            seq.order_hint_info,
            coh,
            cm.current_frame.order_hint as i32,
            intra,
            cm.quant_params.base_qindex,
            cm.current_frame.reference_mode,
            cm.mi_params.mi_rows,
            cm.mi_params.mi_cols,
            cm.mi_params.mi_stride,
        )
    }

    #[inline(always)]
    fn build_fm_init(
        cm: &AV1_COMMON,
        seq: &SequenceHeader,
        geom: core::BlockGeom,
        bs: BLOCK_SIZE,
        rf_in: MV_REFERENCE_FRAME,
        cur_oh: i32,
        unbox: impl Fn(int_mv) -> MV,
    ) -> RawRes {
        let f = &cm.features;
        let rf = core::set_ref_frame(rf_in);
        let (hp, fi) = (
            i32::from(f.allow_high_precision_mv),
            i32::from(f.cur_frame_force_integer_mv),
        );
        let (gm_imv, gm_out) = core::compute_gm_mvs(
            &cm.global_motion,
            rf_in,
            rf,
            hp,
            bs,
            geom.mi_col,
            geom.mi_row,
            fi,
        );
        RawRes::FmInit(
            core::SetupRefMvConfig {
                geom,
                ref_frame: rf_in,
                rf,
                gm_mv: [unbox(gm_imv[0]), unbox(gm_imv[1])],
                gm_wmtypes: cm.global_motion.map(|g| g.wmtype),
                ref_frame_sign_bias: cm.ref_frame_sign_bias,
                allow_ref_frame_mvs: f.allow_ref_frame_mvs,
                allow_high_precision_mv: hp,
                force_integer_mv: fi,
                order_hint_info: seq.order_hint_info,
                cur_frame_order_hint: cur_oh,
            },
            gm_out,
        )
    }

    // SAFETY: caller guarantees `x` points to valid `MACROBLOCKD` geometry fields;
    // reads each field individually via raw pointers without creating `&*x`.
    #[inline(always)]
    unsafe fn read_xd_geom(
        x: *const MACROBLOCKD,
        mp: &CommonModeInfoParams,
        partition: PARTITION_TYPE,
        sb_size: BLOCK_SIZE,
    ) -> core::BlockGeom {
        core::BlockGeom {
            tile: (*x).tile,
            mi_row: (*x).mi_row,
            mi_col: (*x).mi_col,
            mi_rows: mp.mi_rows,
            mi_cols: mp.mi_cols,
            width: (*x).width,
            height: (*x).height,
            up_available: (*x).up_available,
            left_available: (*x).left_available,
            is_last_vertical_rect: (*x).is_last_vertical_rect,
            is_first_horizontal_rect: (*x).is_first_horizontal_rect,
            partition,
            sb_size,
            mb_to_left_edge: (*x).mb_to_left_edge,
            mb_to_right_edge: (*x).mb_to_right_edge,
            mb_to_top_edge: (*x).mb_to_top_edge,
            mb_to_bottom_edge: (*x).mb_to_bottom_edge,
        }
    }

    // SAFETY: caller guarantees `cm` and `x` have valid geometry and `(*x).mi` covers tile bounds.
    #[inline(always)]
    unsafe fn read_xd_nb<'a>(
        cm: *const AV1_COMMON,
        x: *const MACROBLOCKD,
        ro: i32,
        co: i32,
    ) -> &'a MB_MODE_INFO {
        let mp = &(*cm).mi_params;
        let off = checked_mi_offset(
            (*x).tile,
            (*x).mi_row,
            (*x).mi_col,
            mp.mi_rows,
            mp.mi_cols,
            (*x).mi_stride,
            ro,
            co,
        );
        let p = *(*x).mi.offset(off);
        assert!(!p.is_null());
        &*p
    }

    impl MvCall {
        // SAFETY: caller guarantees all raw pointers in `op` satisfy the selected entry point's preconditions.
        #[inline(always)]
        pub(super) unsafe fn new(op: MvOp) -> Self {
            Self(op)
        }

        // Each unoptimized copy costs about 9 KiB of stack; inlining every call site
        // overflows the 512 KiB default stack of macOS worker threads in debug builds.
        #[cfg_attr(debug_assertions, inline(never))]
        #[cfg_attr(not(debug_assertions), inline(always))]
        pub(super) fn step(&mut self, cmd: RawCmd<'_>) -> RawRes {
            use ::core::slice::from_raw_parts_mut as slm;
            enum R<'a> {
                CopyInit(*const AV1_COMMON, *const MB_MODE_INFO),
                CopyFill(*const AV1_COMMON, i32, i32, i32, i32, usize, MV_REF),
                SetRefs(*mut AV1_COMMON),
                RefBuf(*mut AV1_COMMON, usize),
                WriteRefs(*mut i32, [i32; 7]),
                ErrRef(*mut AV1_COMMON, core::FrameRefError),
                ReadCm(*mut AV1_COMMON),
                RefMeta(*mut AV1_COMMON, MV_REFERENCE_FRAME),
                WriteBufRefs(*mut AV1_COMMON, i32, [Option<(u32, u32)>; 7]),
                WriteBias(*mut AV1_COMMON, [i32; 8]),
                WriteSide(*mut AV1_COMMON, [i8; 8]),
                WriteSkip(*mut AV1_COMMON, (i32, i32, i32)),
                TplInit(*mut AV1_COMMON),
                TplWr(*mut AV1_COMMON, usize, TPL_MV_REF),
                MfCell(*mut AV1_COMMON, usize, isize),
                FsInit(*const AV1_COMMON, *const MACROBLOCKD),
                FsNb(*const AV1_COMMON, *const MACROBLOCKD, i32, i32, i32),
                FsCopy(*mut i32, *mut i32, &'a [i32], &'a [i32]),
                FmInit(
                    *const AV1_COMMON,
                    *const MACROBLOCKD,
                    *mut MB_MODE_INFO,
                    MV_REFERENCE_FRAME,
                ),
                FmCand(*const AV1_COMMON, *const MACROBLOCKD, i32, i32),
                FmTpl(*const AV1_COMMON, *const MACROBLOCKD, i32, i32),
                FmRefOh(*const AV1_COMMON, MV_REFERENCE_FRAME),
                WrGm(*mut int_mv, isize, int_mv),
                WrHdr(*mut u8, *mut i16, isize, u8, i16),
                WrSlot(
                    *mut [CANDIDATE_MV; 8],
                    *mut [u16; 8],
                    isize,
                    usize,
                    int_mv,
                    Option<int_mv>,
                    u16,
                ),
                WrList(*mut [int_mv; 2], isize, int_mv, int_mv),
            }
            let r = match (&self.0, cmd) {
                (MvOp::CopyMvs(cm, mi, ..), RawCmd::CopyInit) => R::CopyInit(*cm, *mi),
                (MvOp::CopyMvs(cm, _, r, c, xm, ym), RawCmd::CopyFill(h, e)) => {
                    R::CopyFill(*cm, *r, *c, *xm, *ym, h, e)
                }
                (MvOp::SetRefs(cm, ..), RawCmd::SetRefs) => R::SetRefs(*cm),
                (MvOp::SetRefs(cm, ..), RawCmd::RefBuf(i)) => R::RefBuf(*cm, i),
                (MvOp::SetRefs(_, d, ..), RawCmd::WriteRefs(v)) => {
                    assert!(!d.is_null());
                    R::WriteRefs(*d, v)
                }
                (MvOp::SetRefs(cm, ..), RawCmd::ErrRef(e)) => R::ErrRef(*cm, e),
                (MvOp::CmMut(cm, _), RawCmd::ReadCm) => R::ReadCm(*cm),
                (MvOp::CmMut(cm, _), RawCmd::RefMeta(rf)) => {
                    assert!((LAST_FRAME as i32..=ALTREF_FRAME as i32).contains(&i32::from(rf)));
                    R::RefMeta(*cm, rf)
                }
                (MvOp::CmMut(cm, _), RawCmd::WriteBufRefs(q, p)) => R::WriteBufRefs(*cm, q, p),
                (MvOp::CmMut(cm, _), RawCmd::WriteBias(b)) => R::WriteBias(*cm, b),
                (MvOp::CmMut(cm, _), RawCmd::WriteSide(s)) => R::WriteSide(*cm, s),
                (MvOp::CmMut(cm, _), RawCmd::WriteSkip(s)) => R::WriteSkip(*cm, s),
                (MvOp::CmMut(cm, _), RawCmd::TplInit) => R::TplInit(*cm),
                (MvOp::CmMut(cm, _), RawCmd::TplWr(idx, val)) => R::TplWr(*cm, idx, val),
                (MvOp::CmMut(cm, _), RawCmd::MfCell(rf, i)) => {
                    assert!((LAST_FRAME as i32..=ALTREF_FRAME as i32).contains(&(rf as i32)));
                    R::MfCell(*cm, rf, i)
                }
                (MvOp::FindSamp(cm, xd, ..), RawCmd::FsInit) => R::FsInit(*cm, (*xd).cast_const()),
                (MvOp::FindSamp(cm, xd, ..), RawCmd::FsNb(ro, co, rf0)) => {
                    R::FsNb(*cm, (*xd).cast_const(), ro, co, rf0)
                }
                (MvOp::FindSamp(_, _, pts, pts_r), RawCmd::FsCopy(lp, lr)) => {
                    let max = 2 * LEAST_SQUARES_SAMPLES_MAX as usize;
                    assert!(
                        lp.len() <= max
                            && lr.len() <= max
                            && (lp.is_empty() || !pts.is_null())
                            && (lr.is_empty() || !pts_r.is_null())
                    );
                    R::FsCopy(*pts, *pts_r, lp, lr)
                }
                (MvOp::FindMv(cm, xd, mi, rf, ..), RawCmd::FmInit) => R::FmInit(*cm, *xd, *mi, *rf),
                (MvOp::FindMv(cm, xd, ..), RawCmd::FmCand(ro, co)) => R::FmCand(*cm, *xd, ro, co),
                (MvOp::FindMv(cm, xd, ..), RawCmd::FmTpl(ro, co)) => R::FmTpl(*cm, *xd, ro, co),
                (MvOp::FindMv(cm, ..), RawCmd::FmRefOh(rf)) => {
                    assert!((LAST_FRAME as i32..=ALTREF_FRAME as i32).contains(&i32::from(rf)));
                    R::FmRefOh(*cm, rf)
                }
                (MvOp::FindMv(_, _, _, rf, _, _, _, _, g, _), RawCmd::WrGm(v)) => {
                    assert!(!g.is_null() && (0..REF_FRAMES as i32).contains(&i32::from(*rf)));
                    R::WrGm(*g, *rf as isize, v)
                }
                (MvOp::FindMv(_, _, _, rf, c, _, _, _, _, m), RawCmd::WrHdr(n, mc)) => {
                    assert!(
                        !c.is_null()
                            && !m.is_null()
                            && usize::from(n) <= MAX_REF_MV_STACK_SIZE as usize
                            && (0..MODE_CTX_SLOTS).contains(&i32::from(*rf))
                    );
                    R::WrHdr(*c, *m, *rf as isize, n, mc)
                }
                (MvOp::FindMv(_, _, _, rf, _, s, w, ..), RawCmd::WrSlot(i, tm, cmv, wt)) => {
                    assert!(
                        !s.is_null()
                            && !w.is_null()
                            && (0..MODE_CTX_SLOTS).contains(&i32::from(*rf))
                    );
                    assert!(
                        i < MAX_REF_MV_STACK_SIZE as usize,
                        "ref mv stack slot out of bounds"
                    );
                    R::WrSlot(*s, *w, *rf as isize, i, tm, cmv, wt)
                }
                (MvOp::FindMv(_, _, _, rf, _, _, _, l, ..), RawCmd::WrList(m0, m1)) => {
                    assert!(!l.is_null() && (0..MODE_CTX_SLOTS).contains(&i32::from(*rf)));
                    R::WrList(*l, *rf as isize, m0, m1)
                }
                _ => panic!("mismatched MvCall RawCmd"),
            };
            let z = MV { row: 0, col: 0 };
            let mut out = RawRes::None;
            // SAFETY: `MvCall::new` guarantees pointers in `self.0` satisfy its entry point's preconditions;
            // bounds/indices are validated via checked helpers and `&mut self` prevents aliasing borrows.
            unsafe {
                match r {
                    R::CopyInit(cm, mi) => {
                        let (rf, mv) = ((*mi).ref_frame, (*mi).mv);
                        let mvs = [0, 1].map(|i| {
                            if i32::from(rf[i]) > INTRA_FRAME {
                                mv[i].as_mv
                            } else {
                                z
                            }
                        });
                        out = RawRes::CopyMeta(rf, mvs, (*cm).ref_frame_side);
                    }
                    R::CopyFill(cm, r, c, xm, ym, h, e) => {
                        let (off, n) = checked_copy_fill(r, c, xm, ym, (*cm).mi_params.mi_cols, h);
                        let mvs = (*(*cm).cur_frame).mvs;
                        assert!(!mvs.is_null());
                        slm(mvs.offset(off).cast(), n).fill(MaybeUninit::new(e));
                    }
                    R::SetRefs(cm) => {
                        let oh = (*(*cm).seq_params).order_hint_info;
                        out = RawRes::SetRefs(
                            oh,
                            (*cm).current_frame.order_hint as i32,
                            (*cm).ref_frame_map.map(|p| !p.is_null()),
                        );
                    }
                    R::RefBuf(cm, i) => {
                        let p = (*cm).ref_frame_map[i];
                        assert!(!p.is_null());
                        out = RawRes::RefBuf((*p).ref_count, (*p).order_hint as i32);
                    }
                    R::WriteRefs(d, v) => ::core::ptr::copy_nonoverlapping(v.as_ptr(), d, 7),
                    R::ErrRef(cm, e) => aom_internal_error(
                        (*cm).error,
                        AOM_CODEC_CORRUPT_FRAME,
                        core::frame_ref_error_msg(e).as_ptr(),
                    ),
                    R::ReadCm(cm) => {
                        let seq = &*(*cm).seq_params;
                        let coh = if seq.order_hint_info.enable_order_hint != 0 {
                            (*(*cm).cur_frame).order_hint as i32
                        } else {
                            0
                        };
                        out = build_cm_res(&*cm, seq, coh, frame_is_intra_only(cm) != 0);
                    }
                    R::RefMeta(cm, rf) => {
                        out = RawRes::RefMeta(
                            get_ref_frame_buf(cm, rf)
                                .as_ref()
                                .map(core::mf_ref_meta_from_buf),
                        )
                    }
                    R::WriteBufRefs(cm, q, p) => {
                        assert!(!(*cm).cur_frame.is_null());
                        core::apply_frame_buf_refs(
                            &mut *(*cm).cur_frame,
                            &(*cm).current_frame,
                            q,
                            p,
                        );
                    }
                    R::WriteBias(cm, b) => (&mut *(&raw mut (*cm).ref_frame_sign_bias))[1..=7]
                        .copy_from_slice(&b[1..=7]),
                    R::WriteSide(cm, s) => (*cm).ref_frame_side = s,
                    R::WriteSkip(cm, s) => {
                        let sm = &mut (*cm).current_frame.skip_mode_info;
                        (sm.skip_mode_allowed, sm.ref_frame_idx_0, sm.ref_frame_idx_1) = s;
                    }
                    R::TplInit(cm) => {
                        let sz =
                            core::tpl_mvs_len((*cm).mi_params.mi_rows, (*cm).mi_params.mi_stride);
                        if sz > 0 {
                            assert!(!(*cm).tpl_mvs.is_null());
                            core::init_tpl_mvs(slm((*cm).tpl_mvs.cast(), sz));
                        }
                    }
                    R::TplWr(cm, idx, val) => {
                        let sz =
                            core::tpl_mvs_len((*cm).mi_params.mi_rows, (*cm).mi_params.mi_stride);
                        assert!(idx < sz && !(*cm).tpl_mvs.is_null());
                        (*cm).tpl_mvs.add(idx).write(val);
                    }
                    R::MfCell(cm, rf, i) => {
                        let b = get_ref_frame_buf(cm, rf as MV_REFERENCE_FRAME);
                        assert!(!b.is_null() && !(*b).mvs.is_null());
                        let c = &*(*b).mvs.add(checked_mf_idx((*b).mi_rows, (*b).mi_cols, i));
                        out = RawRes::MfCell(
                            c.ref_frame,
                            if i32::from(c.ref_frame) > INTRA_FRAME {
                                c.mv.as_mv
                            } else {
                                z
                            },
                        );
                    }
                    R::FsInit(cm, x) => {
                        let (mp, seq, m0) = (&(*cm).mi_params, &*(*cm).seq_params, &**(*x).mi);
                        out = RawRes::FsInit(
                            read_xd_geom(x, mp, m0.partition, seq.sb_size),
                            i32::from(m0.ref_frame[0]),
                        );
                    }
                    R::FsNb(cm, x, ro, co, rf0) => {
                        let nb = read_xd_nb(cm, x, ro, co);
                        let mv0 = if i32::from(nb.ref_frame[0]) == rf0
                            && i32::from(nb.ref_frame[1]) == NONE_FRAME
                        {
                            nb.mv[0].as_mv
                        } else {
                            z
                        };
                        out = RawRes::FsNb(core::SampleNeighbor {
                            bsize: nb.bsize,
                            ref_frame: nb.ref_frame,
                            mv0,
                        });
                    }
                    R::FsCopy(pts, pts_r, lp, lr) => {
                        if !lp.is_empty() {
                            ::core::ptr::copy_nonoverlapping(lp.as_ptr(), pts, lp.len());
                        }
                        if !lr.is_empty() {
                            ::core::ptr::copy_nonoverlapping(lr.as_ptr(), pts_r, lr.len());
                        }
                    }
                    R::FmInit(cm, x, mi, rf_in) => {
                        let (seq, cur) = (&*(*cm).seq_params, (*cm).cur_frame);
                        let cur_oh = if (*cm).features.allow_ref_frame_mvs && !cur.is_null() {
                            (*cur).order_hint as i32
                        } else {
                            0
                        };
                        let geom =
                            read_xd_geom(x, &(*cm).mi_params, (**(*x).mi).partition, seq.sb_size);
                        out = build_fm_init(&*cm, seq, geom, (*mi).bsize, rf_in, cur_oh, |imv| {
                            imv.as_mv
                        });
                    }
                    R::FmCand(cm, x, ro, co) => {
                        let c = read_xd_nb(cm, x, ro, co);
                        let inter = core::mbmi_is_inter(c);
                        let m0 = if inter { c.mv[0].as_mv } else { z };
                        let m1 = if inter && i32::from(c.ref_frame[1]) > INTRA_FRAME {
                            c.mv[1].as_mv
                        } else {
                            z
                        };
                        out = RawRes::FmCand(core::candidate_info_from_mbmi(c, [m0, m1]));
                    }
                    R::FmTpl(cm, x, ro, co) => {
                        let mp = &(*cm).mi_params;
                        let off = checked_tpl_off(
                            (*x).mi_row,
                            (*x).mi_col,
                            ro,
                            co,
                            mp.mi_rows,
                            mp.mi_stride,
                        );
                        assert!(!(*cm).tpl_mvs.is_null());
                        let c = *(*cm).tpl_mvs.offset(off);
                        out = RawRes::Tpl(
                            (c.mfmv0.as_int != INVALID_MV)
                                .then(|| (c.mfmv0.as_mv, c.ref_frame_offset)),
                        );
                    }
                    R::FmRefOh(cm, rf) => {
                        let b = get_ref_frame_buf(cm, rf);
                        assert!(!b.is_null());
                        out = RawRes::Oh((*b).order_hint as i32);
                    }
                    R::WrGm(g, rf, v) => g.offset(rf).write(v),
                    R::WrHdr(c, m, rf, n, mc) => (c.offset(rf).write(n), m.offset(rf).write(mc)).0,
                    R::WrSlot(s, w, rf, i, tm, cmv, wt) => {
                        let sd = s.offset(rf).cast::<CANDIDATE_MV>().add(i);
                        (
                            (*sd).this_mv = tm,
                            w.offset(rf).cast::<u16>().add(i).write(wt),
                        );
                        if let Some(c) = cmv {
                            (*sd).comp_mv = c;
                        }
                    }
                    R::WrList(l, rf, m0, m1) => {
                        let p = l.offset(rf).cast::<int_mv>();
                        (p.write(m0), p.add(1).write(m1));
                    }
                }
            }
            out
        }

        #[inline(always)]
        pub(super) fn run_u8(mut self) -> u8 {
            let RawRes::FsInit(geom, rf0) = self.step(RawCmd::FsInit) else {
                unreachable!()
            };
            let (mut lp, mut lr) = (
                [0i32; 2 * LEAST_SQUARES_SAMPLES_MAX as usize],
                [0i32; 2 * LEAST_SQUARES_SAMPLES_MAX as usize],
            );
            let np = core::find_samples(&geom, rf0, &mut lp, &mut lr, |r, c| {
                let RawRes::FsNb(nb) = self.step(RawCmd::FsNb(r, c, rf0)) else {
                    unreachable!()
                };
                nb
            });
            let cnt = 2 * usize::from(np);
            if cnt > 0 {
                self.step(RawCmd::FsCopy(&lp[..cnt], &lr[..cnt]));
            }
            np
        }

        #[inline(always)]
        pub(super) fn run(mut self) {
            match self.0 {
                MvOp::CopyMvs(_, _, _, _, xm, ym) => {
                    let RawRes::CopyMeta(rf, mvs, side) = self.step(RawCmd::CopyInit) else {
                        unreachable!()
                    };
                    core::run_copy_frame_mvs(xm, ym, rf, mvs, &side, |h, e| {
                        self.step(RawCmd::CopyFill(h, e));
                    });
                }
                MvOp::SetRefs(_, _, lst, gld) => {
                    let RawRes::SetRefs(oh, cur_oh, present) = self.step(RawCmd::SetRefs) else {
                        unreachable!()
                    };
                    let sohs = ::core::array::from_fn(|i| {
                        present[i].then(|| {
                            let RawRes::RefBuf(rc, o) = self.step(RawCmd::RefBuf(i)) else {
                                unreachable!()
                            };
                            core::assert_ref_buf_live(rc);
                            o
                        })
                    });
                    match core::compute_frame_refs(&oh, cur_oh, &sohs, lst, gld) {
                        Ok(r) => self.step(RawCmd::WriteRefs(r)),
                        Err(e) => self.step(RawCmd::ErrRef(e)),
                    };
                }
                MvOp::CmMut(_, kind) => {
                    let RawRes::Cm(oh, cur_oh, c_oh, intra_only, base_q, rm, mr, mc, ms) =
                        self.step(RawCmd::ReadCm)
                    else {
                        unreachable!()
                    };
                    let refs_full: [Option<(core::MfRefMeta, u32)>; 7] =
                        ::core::array::from_fn(|i| {
                            let RawRes::RefMeta(m) = self.step(RawCmd::RefMeta(
                                (LAST_FRAME + i as i32) as MV_REFERENCE_FRAME,
                            )) else {
                                unreachable!()
                            };
                            m
                        });
                    let refs = refs_full.map(|x| x.map(|(m, _)| m));
                    match kind {
                        CmMutKind::BufRefs => {
                            let pairs = refs_full.map(|x| x.map(|(m, d)| (m.order_hint as u32, d)));
                            self.step(RawCmd::WriteBufRefs(base_q, pairs));
                        }
                        CmMutKind::SignBias => {
                            let rohs = refs.map(|x| x.map(|m| m.order_hint as u32));
                            self.step(RawCmd::WriteBias(core::compute_frame_sign_bias(
                                &oh, c_oh, &rohs,
                            )));
                        }
                        CmMutKind::RefSide => {
                            let rohs = refs.map(|x| {
                                (oh.enable_order_hint != 0)
                                    .then_some(x)
                                    .flatten()
                                    .map(|m| m.order_hint as u32)
                            });
                            self.step(RawCmd::WriteSide(core::compute_ref_frame_side(
                                &oh, cur_oh, &rohs,
                            )));
                        }
                        CmMutKind::SkipMode => {
                            let rohs = refs.map(|x| x.map(|m| m.order_hint));
                            self.step(RawCmd::WriteSkip(core::compute_skip_mode_info(
                                &oh, intra_only, rm, c_oh, &rohs,
                            )));
                        }
                        CmMutKind::MotionField => {
                            if oh.enable_order_hint == 0 {
                                return;
                            }
                            self.step(RawCmd::TplInit);
                            let roh = refs.map(|r| r.map_or(0, |m| m.order_hint));
                            let alt = refs[0].map_or(0, |m| {
                                m.ref_order_hints[(ALTREF_FRAME - LAST_FRAME) as usize] as i32
                            });
                            core::run_motion_field_schedule(
                                &oh,
                                cur_oh,
                                refs[0].is_some(),
                                alt,
                                &roh,
                                |rf, dir| {
                                    let Some(m) = refs[(rf as i32 - LAST_FRAME) as usize] else {
                                        return false;
                                    };
                                    core::run_mf_projection(
                                        &oh,
                                        cur_oh,
                                        m.frame_type,
                                        m.mi_rows,
                                        m.mi_cols,
                                        mr,
                                        mc,
                                        ms >> 1,
                                        m.order_hint,
                                        m.ref_order_hints,
                                        dir,
                                        |io| match io {
                                            core::MfIo::Read(idx) => {
                                                let RawRes::MfCell(r, mv) =
                                                    self.step(RawCmd::MfCell(rf as usize, idx))
                                                else {
                                                    unreachable!()
                                                };
                                                Some((r, mv))
                                            }
                                            core::MfIo::Write(idx, val) => {
                                                self.step(RawCmd::TplWr(idx, val));
                                                None
                                            }
                                        },
                                    )
                                },
                            );
                        }
                    }
                }
                MvOp::FindMv(_, _, _, _, _, _, _, list, gmvs, _) => {
                    let RawRes::FmInit(cfg, gm_out) = self.step(RawCmd::FmInit) else {
                        unreachable!()
                    };
                    if let Some(imv) = gm_out {
                        if !gmvs.is_null() {
                            self.step(RawCmd::WrGm(imv));
                        }
                    }
                    let out = core::setup_ref_mv_list(&cfg, |q| match q {
                        core::RefMvQuery::Mi(ro, co) => {
                            let RawRes::FmCand(c) = self.step(RawCmd::FmCand(ro, co)) else {
                                unreachable!()
                            };
                            core::RefMvAnswer::Mi(c)
                        }
                        core::RefMvQuery::Tpl(ro, co) => {
                            let RawRes::Tpl(t) = self.step(RawCmd::FmTpl(ro, co)) else {
                                unreachable!()
                            };
                            core::RefMvAnswer::Tpl(t)
                        }
                        core::RefMvQuery::RefOh(r) => {
                            let RawRes::Oh(o) = self.step(RawCmd::FmRefOh(r)) else {
                                unreachable!()
                            };
                            core::RefMvAnswer::RefOh(o)
                        }
                    });
                    let n = out.stack.count;
                    let comp = i32::from(cfg.rf[1]) > NONE_FRAME;
                    self.step(RawCmd::WrHdr(n as u8, out.mode_context));
                    for (i, e) in out.stack.entries[..n].iter().enumerate() {
                        self.step(RawCmd::WrSlot(
                            i,
                            int_mv { as_mv: e.this_mv },
                            comp.then_some(int_mv { as_mv: e.comp_mv }),
                            out.stack.weights[i],
                        ));
                    }
                    if !comp && !list.is_null() {
                        self.step(RawCmd::WrList(
                            int_mv {
                                as_mv: out.mv_ref_list[0],
                            },
                            int_mv {
                                as_mv: out.mv_ref_list[1],
                            },
                        ));
                    }
                }
                MvOp::FindSamp(..) => unreachable!(),
            }
        }
    }
}

use env::{CmMutKind as CMK, MvCall as E, MvOp as EO};

macro_rules! define_cm_mut_shims {
    ($(($name:ident, $kind:ident)),* $(,)?) => {
        $(
            // SAFETY: caller guarantees `cm` and its referenced frame/sequence buffers are valid.
            pub unsafe extern "C-unwind" fn $name(cm: *mut AV1_COMMON) {
                E::new(EO::CmMut(cm, CMK::$kind)).run();
            }
        )*
    };
}

define_cm_mut_shims!(
    (av1_setup_frame_buf_refs, BufRefs),
    (av1_setup_frame_sign_bias, SignBias),
    (av1_calculate_ref_frame_side, RefSide),
    (av1_setup_motion_field, MotionField),
    (av1_setup_skip_mode_allowed, SkipMode),
);

// SAFETY: caller guarantees `oh` points to an initialized readable `OrderHintInfo`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn get_relative_dist(
    oh: *const OrderHintInfo,
    a: i32,
    b: i32,
) -> i32 {
    core::get_relative_dist(&*oh, a, b)
}

// SAFETY: caller guarantees `mv` points to an initialized writable `MV`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn lower_mv_precision(mv: *mut MV, allow_hp: i32, is_int: i32) {
    core::lower_mv_precision(&mut *mv, allow_hp, is_int);
}

// SAFETY: caller guarantees `rf` points to 2 writable `MV_REFERENCE_FRAME` slots.
#[inline]
pub(crate) unsafe extern "C-unwind" fn av1_set_ref_frame(
    rf: *mut MV_REFERENCE_FRAME,
    ty: MV_REFERENCE_FRAME,
) {
    let p = core::set_ref_frame(ty);
    (rf.write(p[0]), rf.add(1).write(p[1]));
}

// SAFETY: caller guarantees `out` points to a writable `MV`.
pub unsafe extern "C-unwind" fn av1_get_mv_projection(out: *mut MV, ref_0: MV, num: i32, den: i32) {
    out.write(core::get_mv_projection(ref_0, num, den));
}

// SAFETY: caller guarantees `cm` and `mi` are valid and `cur_frame.mvs` has
// disjointly writable storage for the half-resolution block region.
pub unsafe extern "C-unwind" fn av1_copy_frame_mvs(
    cm: *const AV1_COMMON,
    mi: *const MB_MODE_INFO,
    r: i32,
    c: i32,
    xm: i32,
    ym: i32,
) {
    E::new(EO::CopyMvs(cm, mi, r, c, xm, ym)).run();
}

// SAFETY: caller guarantees `cm`, `xd`, and `mi` are valid readable pointers and
// all output arrays have writable slots at index `rf_in`.
pub unsafe extern "C-unwind" fn av1_find_mv_refs(
    cm: *const AV1_COMMON,
    xd: *const MACROBLOCKD,
    mi: *mut MB_MODE_INFO,
    rf_in: MV_REFERENCE_FRAME,
    cnt: *mut u8,
    stack: *mut [CANDIDATE_MV; 8],
    wt: *mut [u16; 8],
    list: *mut [int_mv; 2],
    gmvs: *mut int_mv,
    mctx: *mut i16,
) {
    E::new(EO::FindMv(
        cm, xd, mi, rf_in, cnt, stack, wt, list, gmvs, mctx,
    ))
    .run();
}

// SAFETY: caller guarantees `mvlist` has 2 initialized writable `int_mv`s and
// `nearest`/`near` point to writable `int_mv` slots.
pub unsafe extern "C-unwind" fn av1_find_best_ref_mvs(
    hp: i32,
    mvlist: *mut int_mv,
    nearest: *mut int_mv,
    near: *mut int_mv,
    is_int: i32,
) {
    let (m0, m1) = core::best_ref_mvs([(*mvlist).as_mv, (*mvlist.add(1)).as_mv], hp, is_int);
    (
        mvlist.write(m0),
        mvlist.add(1).write(m1),
        nearest.write(m0),
        near.write(m1),
    );
}

// SAFETY: caller guarantees `mv` is readable, `0 <= len <= 8`, and `pts`/`pts_r`
// point to disjoint initialized arrays of `2 * len` writable `i32`s.
pub unsafe extern "C-unwind" fn av1_selectSamples(
    mv: *mut MV,
    pts: *mut i32,
    pts_r: *mut i32,
    len: i32,
    bs: BLOCK_SIZE,
) -> u8 {
    let n = len.max(0) as usize;
    let (a, b) = if n > 0 {
        (
            ::core::slice::from_raw_parts_mut(pts, 2 * n),
            ::core::slice::from_raw_parts_mut(pts_r, 2 * n),
        )
    } else {
        (&mut [][..], &mut [][..])
    };
    core::select_samples(*mv, a, b, n, bs)
}

// SAFETY: caller guarantees `cm` and `xd` are valid with valid neighbor pointers
// and `pts`/`pts_r` each cover `2 * LEAST_SQUARES_SAMPLES_MAX` writable `i32`s.
pub unsafe extern "C-unwind" fn av1_findSamples(
    cm: *const AV1_COMMON,
    xd: *mut MACROBLOCKD,
    pts: *mut i32,
    pts_r: *mut i32,
) -> u8 {
    E::new(EO::FindSamp(cm, xd, pts, pts_r)).run_u8()
}

// SAFETY: caller guarantees `cm`, `seq_params`, `error` are valid, `ref_frame_map`
// entries are null or live, and `remapped` covers 7 writable `i32`s.
pub unsafe extern "C-unwind" fn av1_set_frame_refs(
    cm: *mut AV1_COMMON,
    remapped: *mut i32,
    lst: i32,
    gld: i32,
) {
    E::new(EO::SetRefs(cm, remapped, lst, gld)).run();
}

// SAFETY: caller guarantees `xd` is valid and `above_mbmi`/`left_mbmi` are readable when available.
#[inline]
pub(crate) unsafe extern "C-unwind" fn av1_collect_neighbors_ref_counts(xd: *mut MACROBLOCKD) {
    (*xd).neighbors_ref_counts = core::collect_neighbors_from_opt(
        (*xd).up_available.then(|| &*(*xd).above_mbmi),
        (*xd).left_available.then(|| &*(*xd).left_mbmi),
    );
}

// SAFETY: caller guarantees `w` has readable entries at `idx` and `idx + 1`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn av1_drl_ctx(w: *const u16, idx: i32) -> u8 {
    core::drl_ctx(*w.offset(idx as isize), *w.offset((idx + 1) as isize))
}

// SAFETY: caller guarantees `tile` is readable and `ref_dv` is writable.
#[inline]
pub(crate) unsafe extern "C-unwind" fn av1_find_ref_dv(
    ref_dv: *mut int_mv,
    tile: *const TileInfo,
    mib: i32,
    r: i32,
) {
    ref_dv.write(int_mv {
        as_mv: core::find_ref_dv(&*tile, mib, r),
    });
}

// SAFETY: caller guarantees `cm` and `xd` point to valid readable structs.
#[inline]
pub(crate) unsafe extern "C-unwind" fn av1_is_dv_valid(
    dv: MV,
    cm: *const AV1_COMMON,
    xd: *const MACROBLOCKD,
    r: i32,
    c: i32,
    bs: BLOCK_SIZE,
    ml2: i32,
) -> i32 {
    core::is_dv_valid_from_xd(dv, &*xd, av1_num_planes(cm), r, c, bs, ml2)
}

// SAFETY: caller guarantees `rf` points to 2 readable `MV_REFERENCE_FRAME`s and `mctx` covers `ref_frame_type(rf)`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn av1_mode_context_analyzer(
    mctx: *const i16,
    rf: *const MV_REFERENCE_FRAME,
) -> i16 {
    let p = [*rf, *rf.add(1)];
    core::mode_context_analyzer(p[1], *mctx.offset(core::ref_frame_type(p) as isize))
}

// SAFETY: caller guarantees `rf` points to 2 readable `MV_REFERENCE_FRAME`s.
#[inline]
pub(crate) unsafe extern "C-unwind" fn av1_ref_frame_type(rf: *const MV_REFERENCE_FRAME) -> i8 {
    core::ref_frame_type([*rf, *rf.add(1)])
}

#[cfg(test)]
mod tests {
    use ::core::mem::MaybeUninit;

    use super::*;

    fn order_hint_7bit() -> OrderHintInfo {
        OrderHintInfo {
            enable_order_hint: 1,
            enable_dist_wtd_comp: 1,
            enable_ref_frame_mvs: 1,
            order_hint_bits_minus_1: 6, // 7 bits, wrap at 128
        }
    }

    #[test]
    fn relative_dist_mv_projection_and_ref_frame_helpers() {
        let oh = order_hint_7bit();
        assert_eq!(core::get_relative_dist(&oh, 10, 5), 5);
        assert_eq!(core::get_relative_dist(&oh, 2, 126), 4);
        assert_eq!(core::get_relative_dist(&oh, 126, 2), -4);

        // MV projection: ref=(16, -32), num=2, den=4 -> (8, -16).
        let proj = core::get_mv_projection(MV { row: 16, col: -32 }, 2, 4);
        assert_eq!((proj.row, proj.col), (8, -16));

        // Single and compound ref-frame mapping round-trip.
        let single = [LAST_FRAME as i8, NONE_FRAME as i8];
        assert_eq!(core::ref_frame_type(single), LAST_FRAME as i8);
        assert_eq!(core::set_ref_frame(LAST_FRAME as i8), single);

        let comp = [LAST_FRAME as i8, ALTREF_FRAME as i8];
        let comp_type = core::ref_frame_type(comp);
        assert!(i32::from(comp_type) >= REF_FRAMES as i32);
        assert_eq!(core::set_ref_frame(comp_type), comp);

        let uni = [LAST_FRAME as i8, LAST2_FRAME as i8];
        assert_eq!(core::get_uni_comp_ref_idx(uni), 0);
        assert_eq!(core::set_ref_frame(core::ref_frame_type(uni)), uni);

        // DRL context tiers.
        assert_eq!(core::drl_ctx(REF_CAT_LEVEL as u16, REF_CAT_LEVEL as u16), 0);
        assert_eq!(core::drl_ctx(REF_CAT_LEVEL as u16, 4), 1);
        assert_eq!(core::drl_ctx(4, 4), 2);
    }

    #[test]
    fn frame_refs_and_skip_mode_deterministic_sort() {
        let oh = order_hint_7bit();
        // Current frame order_hint = 16; slots have past and future frames.
        let slots = [
            Some(12), // slot 0 (LAST)
            Some(4),  // slot 1 (GOLDEN)
            Some(8),  // slot 2
            Some(20), // slot 3 (future)
            Some(24), // slot 4 (future)
            Some(10), // slot 5
            Some(6),  // slot 6
            Some(2),  // slot 7
        ];
        let remapped = core::compute_frame_refs(&oh, 16, &slots, 0, 1).expect("valid refs");
        assert_eq!(
            remapped[(LAST_FRAME as i32 - LAST_FRAME as i32) as usize],
            0
        );
        assert_eq!(
            remapped[(GOLDEN_FRAME as i32 - LAST_FRAME as i32) as usize],
            1
        );
        // Furthest future (slot 4, oh=24) -> ALTREF; nearest future (slot 3, oh=20) -> BWDREF.
        assert_eq!(
            remapped[(ALTREF_FRAME as i32 - LAST_FRAME as i32) as usize],
            4
        );
        assert_eq!(
            remapped[(BWDREF_FRAME as i32 - LAST_FRAME as i32) as usize],
            3
        );
        // Reject future frame as LAST.
        assert_eq!(
            core::compute_frame_refs(&oh, 16, &slots, 3, 1),
            Err(core::FrameRefError::LookaheadLast)
        );

        // Skip mode with one past (12) and one future (20) picks those two indices.
        let ref_ohs = [
            Some(12),
            Some(8),
            Some(4),
            Some(2),
            Some(20),
            None,
            Some(24),
        ];
        let (allowed, idx0, idx1) = core::compute_skip_mode_info(
            &oh,
            false,
            REFERENCE_MODE_SELECT as REFERENCE_MODE,
            16,
            &ref_ohs,
        );
        assert_eq!((allowed, idx0, idx1), (1, 0, 4));
    }

    #[test]
    fn select_samples_and_copy_frame_mvs_under_miri() {
        let mut pts = [0, 0, 80, 0, 160, 0];
        let mut pts_ref = [4, 4, 80 + 200, 0, 160 + 2, -2];
        let mut mv = MV { row: 0, col: 0 };
        // SAFETY: 3 samples in 6-element disjoint arrays; `mv` is initialized.
        let kept = unsafe {
            av1_selectSamples(
                &raw mut mv,
                pts.as_mut_ptr(),
                pts_ref.as_mut_ptr(),
                3,
                BLOCK_16X16,
            )
        };
        // Sample 0 (diff=8 <= 16) and sample 2 (diff=4 <= 16) kept; sample 1 (diff=200) dropped.
        assert_eq!(kept, 2);
        assert_eq!(&pts[..4], &[0, 0, 160, 0]);
        assert_eq!(&pts_ref[..4], &[4, 4, 162, -2]);

        // Exercise `av1_copy_frame_mvs` writing into uninitialized `MV_REF` buffer.
        // SAFETY: zeroed C structs are valid for the fields read by `av1_copy_frame_mvs`.
        let mut mvs_buf = [MaybeUninit::<MV_REF>::uninit(); 16];
        let mut cur_frame: RefCntBuffer = unsafe { ::core::mem::zeroed() };
        cur_frame.mvs = mvs_buf.as_mut_ptr().cast();
        let mut cm: AV1_COMMON = unsafe { ::core::mem::zeroed() };
        cm.mi_params.mi_cols = 8; // stride = 4
        cm.cur_frame = &raw mut cur_frame;
        cm.ref_frame_side[LAST_FRAME as usize] = 0;
        let mut mi: MB_MODE_INFO = unsafe { ::core::mem::zeroed() };
        mi.ref_frame = [LAST_FRAME as i8, NONE_FRAME as i8];
        mi.mv[0] = int_mv {
            as_mv: MV { row: 12, col: -24 },
        };
        // SAFETY: writes 2x2 block at (1, 1) inside 4x4 `mvs_buf`.
        unsafe {
            av1_copy_frame_mvs(&raw const cm, &raw const mi, 2, 2, 4, 4);
            for r in 1..3 {
                for c in 1..3 {
                    let cell = mvs_buf[r * 4 + c].assume_init();
                    assert_eq!(cell.ref_frame, LAST_FRAME as i8);
                    assert_eq!((cell.mv.as_mv.row, cell.mv.as_mv.col), (12, -24));
                }
            }
        }
    }

    #[test]
    fn find_mv_refs_and_dv_helpers_under_miri() {
        // SAFETY: zeroed structs are valid for all fields read by `av1_find_mv_refs`.
        let mut seq: SequenceHeader = unsafe { ::core::mem::zeroed() };
        seq.sb_size = BLOCK_64X64;
        let mut cm: AV1_COMMON = unsafe { ::core::mem::zeroed() };
        cm.seq_params = &raw mut seq;
        cm.mi_params.mi_rows = 8;
        cm.mi_params.mi_cols = 8;
        cm.mi_params.mi_stride = 8;
        cm.features.allow_high_precision_mv = true;
        for gm in &mut cm.global_motion {
            *gm = crate::av1::common::mv::default_warp_params;
        }

        let mut above_mi: MB_MODE_INFO = unsafe { ::core::mem::zeroed() };
        above_mi.bsize = BLOCK_8X8;
        above_mi.mode = NEWMV as PREDICTION_MODE;
        above_mi.ref_frame = [LAST_FRAME as i8, NONE_FRAME as i8];
        above_mi.mv[0] = int_mv {
            as_mv: MV { row: 16, col: -8 },
        };

        let mut cur_mi: MB_MODE_INFO = unsafe { ::core::mem::zeroed() };
        cur_mi.bsize = BLOCK_8X8;
        cur_mi.ref_frame = [LAST_FRAME as i8, NONE_FRAME as i8];

        let mut grid: [*mut MB_MODE_INFO; 64] = [&raw mut above_mi; 64];
        grid[2 * 8 + 2] = &raw mut cur_mi;

        let mut xd: MACROBLOCKD = unsafe { ::core::mem::zeroed() };
        xd.mi_row = 2;
        xd.mi_col = 2;
        xd.width = 2;
        xd.height = 2;
        xd.mi_stride = 8;
        xd.up_available = true;
        xd.left_available = true;
        xd.tile = TileInfo {
            mi_row_start: 0,
            mi_row_end: 8,
            mi_col_start: 0,
            mi_col_end: 8,
            tile_row: 0,
            tile_col: 0,
        };
        xd.mb_to_left_edge = -64;
        xd.mb_to_right_edge = 192;
        xd.mb_to_top_edge = -64;
        xd.mb_to_bottom_edge = 192;
        // SAFETY: (2, 2) lies inside the 8x8 grid.
        xd.mi = unsafe { grid.as_mut_ptr().add(2 * 8 + 2) };

        const MODE_CTX_SLOTS: usize = (REF_FRAMES as usize)
            + (FWD_REFS as usize) * (BWD_REFS as usize)
            + (TOTAL_UNIDIR_COMP_REFS as usize);
        let mut ref_mv_count = [MaybeUninit::<u8>::uninit(); MODE_CTX_SLOTS];
        let mut ref_mv_stack = [MaybeUninit::<[CANDIDATE_MV; 8]>::uninit(); MODE_CTX_SLOTS];
        let mut ref_mv_weight = [MaybeUninit::<[u16; 8]>::uninit(); MODE_CTX_SLOTS];
        let mut mv_ref_list = [MaybeUninit::<[int_mv; 2]>::uninit(); MODE_CTX_SLOTS];
        let mut global_mvs = [MaybeUninit::<int_mv>::uninit(); REF_FRAMES as usize];
        let mut mode_context = [MaybeUninit::<i16>::uninit(); MODE_CTX_SLOTS];

        // SAFETY: all input pointers and grid neighbors are valid; output arrays
        // have capacity for `LAST_FRAME`.
        unsafe {
            av1_find_mv_refs(
                &raw const cm,
                &raw const xd,
                &raw mut cur_mi,
                LAST_FRAME as i8,
                ref_mv_count.as_mut_ptr().cast(),
                ref_mv_stack.as_mut_ptr().cast(),
                ref_mv_weight.as_mut_ptr().cast(),
                mv_ref_list.as_mut_ptr().cast(),
                global_mvs.as_mut_ptr().cast(),
                mode_context.as_mut_ptr().cast(),
            );
            let count = ref_mv_count[LAST_FRAME as usize].assume_init();
            assert_eq!(count, 1);
            let stack_ptr = ref_mv_stack[LAST_FRAME as usize]
                .as_ptr()
                .cast::<CANDIDATE_MV>();
            let first = (*(&raw const (*stack_ptr).this_mv)).as_mv;
            assert_eq!((first.row, first.col), (16, -8));
        }

        // Exercise `av1_find_ref_dv` and `av1_is_dv_valid`.
        let mut ref_dv = MaybeUninit::<int_mv>::uninit();
        let tile = TileInfo {
            mi_row_start: 0,
            mi_row_end: 64,
            mi_col_start: 0,
            mi_col_end: 64,
            tile_row: 0,
            tile_col: 0,
        };
        // SAFETY: `tile` is valid and `ref_dv` is writable.
        unsafe {
            av1_find_ref_dv(ref_dv.as_mut_ptr(), &raw const tile, 16, 0);
            let dv = ref_dv.assume_init().as_mv;
            assert_eq!(
                (dv.row, dv.col),
                (0, ((-MI_SIZE * 16 - INTRABC_DELAY_PIXELS) * 8) as i16)
            );
        }
    }

    #[test]
    fn find_mv_refs_writes_into_xd_fields_under_miri() {
        // SAFETY: zeroed structs are valid for all fields read by `av1_find_mv_refs`.
        let mut seq: SequenceHeader = unsafe { ::core::mem::zeroed() };
        seq.sb_size = BLOCK_64X64;
        let mut cm: AV1_COMMON = unsafe { ::core::mem::zeroed() };
        cm.seq_params = &raw mut seq;
        cm.mi_params.mi_rows = 8;
        cm.mi_params.mi_cols = 8;
        cm.mi_params.mi_stride = 8;
        cm.features.allow_high_precision_mv = true;
        for gm in &mut cm.global_motion {
            *gm = crate::av1::common::mv::default_warp_params;
        }

        let mut above_mi: MB_MODE_INFO = unsafe { ::core::mem::zeroed() };
        above_mi.bsize = BLOCK_8X8;
        above_mi.mode = NEWMV as PREDICTION_MODE;
        above_mi.ref_frame = [LAST_FRAME as i8, NONE_FRAME as i8];
        above_mi.mv[0] = int_mv {
            as_mv: MV { row: 16, col: -8 },
        };

        let mut cur_mi: MB_MODE_INFO = unsafe { ::core::mem::zeroed() };
        cur_mi.bsize = BLOCK_8X8;
        cur_mi.ref_frame = [LAST_FRAME as i8, NONE_FRAME as i8];

        let mut grid: [*mut MB_MODE_INFO; 64] = [&raw mut above_mi; 64];
        grid[2 * 8 + 2] = &raw mut cur_mi;

        let mut xd: MACROBLOCKD = unsafe { ::core::mem::zeroed() };
        xd.mi_row = 2;
        xd.mi_col = 2;
        xd.width = 2;
        xd.height = 2;
        xd.mi_stride = 8;
        xd.up_available = true;
        xd.left_available = true;
        xd.tile = TileInfo {
            mi_row_start: 0,
            mi_row_end: 8,
            mi_col_start: 0,
            mi_col_end: 8,
            tile_row: 0,
            tile_col: 0,
        };
        xd.mb_to_left_edge = -64;
        xd.mb_to_right_edge = 192;
        xd.mb_to_top_edge = -64;
        xd.mb_to_bottom_edge = 192;
        // SAFETY: (2, 2) lies inside the 8x8 grid.
        xd.mi = unsafe { grid.as_mut_ptr().add(2 * 8 + 2) };

        const MODE_CTX_SLOTS: usize = (REF_FRAMES as usize)
            + (FWD_REFS as usize) * (BWD_REFS as usize)
            + (TOTAL_UNIDIR_COMP_REFS as usize);
        let mut ref_mv_count = [MaybeUninit::<u8>::uninit(); MODE_CTX_SLOTS];
        let mut global_mvs = [MaybeUninit::<int_mv>::uninit(); REF_FRAMES as usize];
        let mut mode_context = [MaybeUninit::<i16>::uninit(); MODE_CTX_SLOTS];

        // Pass `ref_mv_stack` and `weight` pointers derived from inside `xd`
        // (matching `nonrd_opt`, `rdopt`, `nonrd_pickmode`, `decodemv`).
        let xd_ptr: *mut MACROBLOCKD = &raw mut xd;
        // SAFETY: all pointers are valid and `ref_mv_stack`/`weight` live inside `*xd_ptr`.
        unsafe {
            av1_find_mv_refs(
                &raw const cm,
                xd_ptr.cast_const(),
                &raw mut cur_mi,
                LAST_FRAME as i8,
                ref_mv_count.as_mut_ptr().cast(),
                (&raw mut (*xd_ptr).ref_mv_stack).cast(),
                (&raw mut (*xd_ptr).weight).cast(),
                ::core::ptr::null_mut(),
                global_mvs.as_mut_ptr().cast(),
                mode_context.as_mut_ptr().cast(),
            );
            assert_eq!(ref_mv_count[LAST_FRAME as usize].assume_init(), 1);
            let first = (*xd_ptr).ref_mv_stack[LAST_FRAME as usize][0].this_mv.as_mv;
            assert_eq!((first.row, first.col), (16, -8));
            assert!((*xd_ptr).weight[LAST_FRAME as usize][0] > 0);
        }
    }

    #[test]
    #[should_panic(expected = "copy_mvs row out of bounds")]
    fn mv_call_rejects_oob_copy_fill() {
        let mut mvs_buf = [MaybeUninit::<MV_REF>::uninit(); 16];
        let mut cur_frame: RefCntBuffer = unsafe { ::core::mem::zeroed() };
        cur_frame.mvs = mvs_buf.as_mut_ptr().cast();
        let mut cm: AV1_COMMON = unsafe { ::core::mem::zeroed() };
        cm.mi_params.mi_cols = 8;
        cm.cur_frame = &raw mut cur_frame;
        let mi: MB_MODE_INFO = unsafe { ::core::mem::zeroed() };
        // SAFETY: valid 2x2 `CopyMvs` op.
        let mut call = unsafe { E::new(EO::CopyMvs(&raw const cm, &raw const mi, 2, 2, 4, 4)) };
        let e = MV_REF {
            mv: int_mv { as_int: 0 },
            ref_frame: NONE_FRAME as i8,
        };
        let _ = call.step(env::RawCmd::CopyFill(4096, e));
    }

    #[test]
    #[should_panic(expected = "ref mv stack slot out of bounds")]
    fn mv_call_rejects_oob_wr_slot() {
        let cm: AV1_COMMON = unsafe { ::core::mem::zeroed() };
        let xd: MACROBLOCKD = unsafe { ::core::mem::zeroed() };
        let mut mi: MB_MODE_INFO = unsafe { ::core::mem::zeroed() };
        let mut cnt = [0u8; 40];
        let mut stack: [[CANDIDATE_MV; 8]; 40] = unsafe { ::core::mem::zeroed() };
        let mut wt = [[0u16; 8]; 40];
        let mut mctx = [0i16; 40];
        // SAFETY: pointers cover `LAST_FRAME` slot.
        let mut call = unsafe {
            E::new(EO::FindMv(
                &raw const cm,
                &raw const xd,
                &raw mut mi,
                LAST_FRAME as i8,
                cnt.as_mut_ptr(),
                stack.as_mut_ptr(),
                wt.as_mut_ptr(),
                ::core::ptr::null_mut(),
                ::core::ptr::null_mut(),
                mctx.as_mut_ptr(),
            ))
        };
        let _ = call.step(env::RawCmd::WrSlot(8, int_mv { as_int: 0 }, None, 0));
    }

    #[test]
    #[should_panic(expected = "neighbor mi offset out of bounds")]
    fn mv_call_rejects_oob_fm_cand() {
        let mut cm: AV1_COMMON = unsafe { ::core::mem::zeroed() };
        cm.mi_params.mi_rows = 8;
        cm.mi_params.mi_cols = 8;
        let mut xd: MACROBLOCKD = unsafe { ::core::mem::zeroed() };
        xd.mi_row = 2;
        xd.mi_col = 2;
        xd.mi_stride = 8;
        xd.tile = TileInfo {
            mi_row_start: 0,
            mi_row_end: 8,
            mi_col_start: 0,
            mi_col_end: 8,
            tile_row: 0,
            tile_col: 0,
        };
        let mut mi: MB_MODE_INFO = unsafe { ::core::mem::zeroed() };
        let mut grid = [&raw mut mi; 64];
        xd.mi = unsafe { grid.as_mut_ptr().add(2 * 8 + 2) };
        // SAFETY: valid `FindMv` geometry pointers.
        let mut call = unsafe {
            E::new(EO::FindMv(
                &raw const cm,
                &raw const xd,
                &raw mut mi,
                LAST_FRAME as i8,
                ::core::ptr::null_mut(),
                ::core::ptr::null_mut(),
                ::core::ptr::null_mut(),
                ::core::ptr::null_mut(),
                ::core::ptr::null_mut(),
                ::core::ptr::null_mut(),
            ))
        };
        let _ = call.step(env::RawCmd::FmCand(4096, 0));
    }

    #[test]
    #[should_panic(expected = "index out of bounds: the len is 8")]
    fn mv_call_rejects_oob_ref_buf() {
        let mut cm: AV1_COMMON = unsafe { ::core::mem::zeroed() };
        let mut remapped = [0i32; 7];
        // SAFETY: valid `SetRefs` pointers.
        let mut call = unsafe { E::new(EO::SetRefs(&raw mut cm, remapped.as_mut_ptr(), 0, 1)) };
        let _ = call.step(env::RawCmd::RefBuf(8));
    }
}
