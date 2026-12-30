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

use ::core::mem::MaybeUninit;

use crate::aom::aom_codec::aom_internal_error;
use crate::av1::common::av1_common_int::{av1_num_planes, frame_is_intra_only, get_ref_frame_buf};
use crate::av1::common::mv::core as mv_core;
use crate::platform::c_assert;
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

    #[inline]
    pub(super) fn setup_ref_mv_list(
        cfg: &SetupRefMvConfig,
        load_mi: impl Fn(i32, i32) -> CandidateInfo,
        mut load_tpl: impl FnMut(i32, i32) -> Option<(MV, u8)>,
        mut load_ref_order_hint: impl FnMut(MV_REFERENCE_FRAME) -> i32,
    ) -> RefMvListOutput {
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

        let scan_row = |row_offset: i32,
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
                let cand = load_mi(row_offset, col_offset + i);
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

        let scan_col = |col_offset: i32,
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
                let cand = load_mi(row_offset + i, col_offset);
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
                -1,
                &mut stack,
                &mut row_match_count,
                &mut newmv_count,
                &mut processed_rows,
            );
        }
        if max_col_offset.abs() >= 1 {
            scan_col(
                -1,
                &mut stack,
                &mut col_match_count,
                &mut newmv_count,
                &mut processed_cols,
            );
        }
        if has_tr && is_inside(&geom.tile, geom.mi_col, geom.mi_row, -1, xd_w) {
            let cand = load_mi(-1, xd_w);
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
            let mut add_tpl = |blk_row: i32,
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
                let Some((mfmv0, ref_frame_offset)) = load_tpl(row_off, col_off) else {
                    return false;
                };
                let frame0_index = load_ref_order_hint(cfg.rf[0]);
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
                    let frame1_index = load_ref_order_hint(cfg.rf[1]);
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
                    let ret = add_tpl(blk_row, blk_col, &mut stack, &mut mode_ctx);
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
                        add_tpl(r, c, &mut stack, &mut mode_ctx);
                    }
                }
            }
        }

        let mut dummy_newmv_count = 0u8;
        if is_inside(&geom.tile, geom.mi_col, geom.mi_row, -1, -1) {
            let cand = load_mi(-1, -1);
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
                    row_offset,
                    &mut stack,
                    &mut row_match_count,
                    &mut dummy_newmv_count,
                    &mut processed_rows,
                );
            }
            if col_offset.abs() <= max_col_offset.abs() && col_offset.abs() > processed_cols {
                scan_col(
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
                    let cand = load_mi(-1, idx_3);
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
                    let cand = load_mi(idx_4, -1);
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
                let cand = load_mi(-1, idx_8);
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
                let cand = load_mi(idx_9, -1);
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
        mut load_mv_ref: impl FnMut(i32) -> (MV_REFERENCE_FRAME, MV),
        tpl_mvs: &mut [TPL_MV_REF],
    ) {
        let sign_bias = dir >> 1;
        for blk_col in 0..mvs_cols {
            let (rf, fwd_mv) = load_mv_ref(blk_col);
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
                        tpl_mvs[mi_offset] = TPL_MV_REF {
                            mfmv0: int_mv { as_mv: fwd_mv },
                            ref_frame_offset: ref_frame_offset as u8,
                        };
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
    pub(super) fn mode_context_analyzer(rf1: MV_REFERENCE_FRAME, ctx: i16) -> i16 {
        if i32::from(rf1) <= INTRA_FRAME as i32 {
            return ctx;
        }
        let newmv_ctx = i32::from(ctx) & NEWMV_CTX_MASK;
        let refmv_ctx = (i32::from(ctx) >> REFMV_OFFSET) & REFMV_CTX_MASK;
        compound_mode_ctx_map[(refmv_ctx >> 1) as usize][newmv_ctx.min(4) as usize] as i16
    }
}

// SAFETY: caller guarantees `candidate` points to a readable `MB_MODE_INFO`.
#[inline]
unsafe fn read_candidate_info(candidate: *const MB_MODE_INFO) -> core::CandidateInfo {
    let bsize = *(&raw const (*candidate).bsize);
    let mode = *(&raw const (*candidate).mode);
    let ref_frame = *(&raw const (*candidate).ref_frame);
    let is_intrabc = (*candidate).use_intrabc() != 0;
    let is_inter = is_intrabc || i32::from(ref_frame[0]) > INTRA_FRAME as i32;
    let mv0 = if is_inter {
        (*(&raw const (*candidate).mv[0])).as_mv
    } else {
        MV { row: 0, col: 0 }
    };
    let mv1 = if is_inter && i32::from(ref_frame[1]) > INTRA_FRAME as i32 {
        (*(&raw const (*candidate).mv[1])).as_mv
    } else {
        MV { row: 0, col: 0 }
    };
    core::CandidateInfo {
        bsize,
        mode,
        is_inter,
        ref_frame,
        mv: [mv0, mv1],
    }
}

// SAFETY: caller guarantees `cm` and `xd` point to valid initialized structs
// whose `seq_params`, `mi_params`, `tile`, `mi[0]` fields are readable.
#[inline]
unsafe fn read_block_geom(cm: *const AV1_COMMON, xd: *const MACROBLOCKD) -> core::BlockGeom {
    let mi0 = *(*(&raw const (*xd).mi));
    core::BlockGeom {
        tile: *(&raw const (*xd).tile),
        mi_row: *(&raw const (*xd).mi_row),
        mi_col: *(&raw const (*xd).mi_col),
        mi_rows: *(&raw const (*cm).mi_params.mi_rows),
        mi_cols: *(&raw const (*cm).mi_params.mi_cols),
        width: *(&raw const (*xd).width),
        height: *(&raw const (*xd).height),
        up_available: *(&raw const (*xd).up_available),
        left_available: *(&raw const (*xd).left_available),
        is_last_vertical_rect: *(&raw const (*xd).is_last_vertical_rect),
        is_first_horizontal_rect: *(&raw const (*xd).is_first_horizontal_rect),
        partition: *(&raw const (*mi0).partition),
        sb_size: *(&raw const (*(*(&raw const (*cm).seq_params))).sb_size),
        mb_to_left_edge: *(&raw const (*xd).mb_to_left_edge),
        mb_to_right_edge: *(&raw const (*xd).mb_to_right_edge),
        mb_to_top_edge: *(&raw const (*xd).mb_to_top_edge),
        mb_to_bottom_edge: *(&raw const (*xd).mb_to_bottom_edge),
    }
}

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
pub(crate) unsafe extern "C-unwind" fn lower_mv_precision(
    mv: *mut MV,
    allow_hp: i32,
    is_integer: i32,
) {
    core::lower_mv_precision(&mut *mv, allow_hp, is_integer);
}

// SAFETY: caller guarantees `rf` points to 2 writable `MV_REFERENCE_FRAME` slots.
#[inline]
pub(crate) unsafe extern "C-unwind" fn av1_set_ref_frame(
    rf: *mut MV_REFERENCE_FRAME,
    ref_frame_type: MV_REFERENCE_FRAME,
) {
    let pair = core::set_ref_frame(ref_frame_type);
    rf.write(pair[0]);
    rf.add(1).write(pair[1]);
}

// SAFETY: caller guarantees `output` points to a writable (possibly
// uninitialized) `MV` and `den` is in `0..32` when clamped.
pub unsafe extern "C-unwind" fn av1_get_mv_projection(
    output: *mut MV,
    ref_0: MV,
    num: i32,
    den: i32,
) {
    output.write(core::get_mv_projection(ref_0, num, den));
}

// SAFETY: caller guarantees `cm` and `mi` are valid readable pointers and
// `(*(*cm).cur_frame).mvs` has disjointly writable storage for the
// `(y_mis + 1) >> 1` by `(x_mis + 1) >> 1` region at `(mi_row >> 1, mi_col >> 1)`
// with stride `(mi_cols + 1) >> 1`. Only per-row slices covering the current
// block's columns are formed so concurrent tile threads never alias.
pub unsafe extern "C-unwind" fn av1_copy_frame_mvs(
    cm: *const AV1_COMMON,
    mi: *const MB_MODE_INFO,
    mi_row: i32,
    mi_col: i32,
    x_mis: i32,
    y_mis: i32,
) {
    let mi_cols = *(&raw const (*cm).mi_params.mi_cols);
    let frame_mvs_stride = ((mi_cols + 1) >> 1) as isize;
    let x_half = (x_mis + 1) >> 1;
    let y_half = (y_mis + 1) >> 1;
    if x_half <= 0 || y_half <= 0 {
        return;
    }
    let mi_ref_frame = *(&raw const (*mi).ref_frame);
    let mi_mv = [
        if i32::from(mi_ref_frame[0]) > INTRA_FRAME as i32 {
            (*(&raw const (*mi).mv[0])).as_mv
        } else {
            MV { row: 0, col: 0 }
        },
        if i32::from(mi_ref_frame[1]) > INTRA_FRAME as i32 {
            (*(&raw const (*mi).mv[1])).as_mv
        } else {
            MV { row: 0, col: 0 }
        },
    ];
    let ref_frame_side = *(&raw const (*cm).ref_frame_side);
    let (out_rf, out_mv) = core::select_frame_mv_ref(mi_ref_frame, mi_mv, &ref_frame_side);
    let entry = MV_REF {
        mv: int_mv { as_mv: out_mv },
        ref_frame: out_rf,
    };
    let cur_frame = *(&raw const (*cm).cur_frame);
    let base = (*(&raw const (*cur_frame).mvs))
        .offset((mi_row >> 1) as isize * frame_mvs_stride + (mi_col >> 1) as isize);
    let x_len = x_half as usize;
    for h in 0..y_half as isize {
        let row = ::core::slice::from_raw_parts_mut(
            base.offset(h * frame_mvs_stride)
                .cast::<MaybeUninit<MV_REF>>(),
            x_len,
        );
        for slot in row {
            slot.write(entry);
        }
    }
}

// SAFETY: caller guarantees `cm`, `xd`, and `mi` are valid readable pointers
// (with `(*xd).mi` indexing valid neighbors within `(*xd).tile` and
// `(*cm).tpl_mvs` valid when `allow_ref_frame_mvs` is true), and `ref_mv_count`,
// `ref_mv_stack`, `ref_mv_weight`, `mode_context` (and non-null `mv_ref_list` /
// `global_mvs`) have writable entries at index `ref_frame`.
pub unsafe extern "C-unwind" fn av1_find_mv_refs(
    cm: *const AV1_COMMON,
    xd: *const MACROBLOCKD,
    mi: *mut MB_MODE_INFO,
    ref_frame: MV_REFERENCE_FRAME,
    ref_mv_count: *mut u8,
    ref_mv_stack: *mut [CANDIDATE_MV; 8],
    ref_mv_weight: *mut [u16; 8],
    mv_ref_list: *mut [int_mv; 2],
    global_mvs: *mut int_mv,
    mode_context: *mut i16,
) {
    let geom = read_block_geom(cm, xd);
    let allow_hp = i32::from(*(&raw const (*cm).features.allow_high_precision_mv));
    let force_int = i32::from(*(&raw const (*cm).features.cur_frame_force_integer_mv));
    let rf = core::set_ref_frame(ref_frame);
    let mut gm_mv = [MV { row: 0, col: 0 }; 2];
    if i32::from(ref_frame) == INTRA_FRAME as i32 {
        if !global_mvs.is_null() {
            global_mvs
                .offset(ref_frame as isize)
                .write(int_mv { as_int: INVALID_MV });
        }
    } else {
        let bsize = *(&raw const (*mi).bsize);
        let gm_ptr = (&raw const (*cm).global_motion).cast::<WarpedMotionParams>();
        if i32::from(ref_frame) < REF_FRAMES as i32 {
            let imv = mv_core::gm_get_motion_vector(
                &*gm_ptr.offset(ref_frame as isize),
                allow_hp,
                bsize,
                geom.mi_col,
                geom.mi_row,
                force_int,
            );
            gm_mv[0] = imv.as_mv;
            if !global_mvs.is_null() {
                global_mvs.offset(ref_frame as isize).write(imv);
            }
        } else {
            gm_mv[0] = mv_core::gm_get_motion_vector(
                &*gm_ptr.offset(rf[0] as isize),
                allow_hp,
                bsize,
                geom.mi_col,
                geom.mi_row,
                force_int,
            )
            .as_mv;
            gm_mv[1] = mv_core::gm_get_motion_vector(
                &*gm_ptr.offset(rf[1] as isize),
                allow_hp,
                bsize,
                geom.mi_col,
                geom.mi_row,
                force_int,
            )
            .as_mv;
        }
    }

    let gm_ptr = (&raw const (*cm).global_motion).cast::<WarpedMotionParams>();
    let gm_wmtypes: [TransformationType; 8] =
        ::core::array::from_fn(|i| *(&raw const (*gm_ptr.add(i)).wmtype));
    let allow_ref_frame_mvs = *(&raw const (*cm).features.allow_ref_frame_mvs);
    let seq_params = *(&raw const (*cm).seq_params);
    let order_hint_info = *(&raw const (*seq_params).order_hint_info);
    let cur_frame = *(&raw const (*cm).cur_frame);
    let cur_frame_order_hint = if allow_ref_frame_mvs && !cur_frame.is_null() {
        *(&raw const (*cur_frame).order_hint) as i32
    } else {
        0
    };
    let cfg = core::SetupRefMvConfig {
        geom,
        ref_frame,
        rf,
        gm_mv,
        gm_wmtypes,
        ref_frame_sign_bias: *(&raw const (*cm).ref_frame_sign_bias),
        allow_ref_frame_mvs,
        allow_high_precision_mv: allow_hp,
        force_integer_mv: force_int,
        order_hint_info,
        cur_frame_order_hint,
    };

    let xd_mi = *(&raw const (*xd).mi);
    let xd_mi_stride = *(&raw const (*xd).mi_stride) as isize;
    let tpl_mvs = *(&raw const (*cm).tpl_mvs);
    let tpl_stride = (*(&raw const (*cm).mi_params.mi_stride) >> 1) as isize;

    let out = core::setup_ref_mv_list(
        &cfg,
        |row_off, col_off| {
            let mi_ptr = *xd_mi.offset(row_off as isize * xd_mi_stride + col_off as isize);
            read_candidate_info(mi_ptr)
        },
        |row_off, col_off| {
            let cell = tpl_mvs.offset(
                ((geom.mi_row + row_off) >> 1) as isize * tpl_stride
                    + ((geom.mi_col + col_off) >> 1) as isize,
            );
            if (*(&raw const (*cell).mfmv0)).as_int == INVALID_MV {
                None
            } else {
                Some((
                    (*(&raw const (*cell).mfmv0)).as_mv,
                    *(&raw const (*cell).ref_frame_offset),
                ))
            }
        },
        |r| {
            let buf = get_ref_frame_buf(cm, r);
            *(&raw const (*buf).order_hint) as i32
        },
    );

    ref_mv_count
        .offset(ref_frame as isize)
        .write(out.stack.count as u8);
    mode_context
        .offset(ref_frame as isize)
        .write(out.mode_context);

    let stack_dst = ref_mv_stack
        .offset(ref_frame as isize)
        .cast::<CANDIDATE_MV>();
    let weight_dst = ref_mv_weight.offset(ref_frame as isize).cast::<u16>();
    let is_compound = i32::from(rf[1]) > NONE_FRAME as i32;
    for i in 0..out.stack.count {
        let slot = stack_dst.add(i);
        (&raw mut (*slot).this_mv).write(int_mv {
            as_mv: out.stack.entries[i].this_mv,
        });
        if is_compound {
            (&raw mut (*slot).comp_mv).write(int_mv {
                as_mv: out.stack.entries[i].comp_mv,
            });
        }
        weight_dst.add(i).write(out.stack.weights[i]);
    }
    if !is_compound && !mv_ref_list.is_null() {
        let list_dst = mv_ref_list.offset(ref_frame as isize).cast::<int_mv>();
        for i in 0..MAX_MV_REF_CANDIDATES as usize {
            list_dst.add(i).write(int_mv {
                as_mv: out.mv_ref_list[i],
            });
        }
    }
}

// SAFETY: caller guarantees `mvlist` points to 2 initialized writable `int_mv`
// entries and `nearest_mv`/`near_mv` point to writable (possibly uninitialized)
// `int_mv` slots.
pub unsafe extern "C-unwind" fn av1_find_best_ref_mvs(
    allow_hp: i32,
    mvlist: *mut int_mv,
    nearest_mv: *mut int_mv,
    near_mv: *mut int_mv,
    is_integer: i32,
) {
    let mut mvs = [(*mvlist).as_mv, (*mvlist.add(1)).as_mv];
    for mv in &mut mvs {
        core::lower_mv_precision(mv, allow_hp, is_integer);
    }
    mvlist.write(int_mv { as_mv: mvs[0] });
    mvlist.add(1).write(int_mv { as_mv: mvs[1] });
    nearest_mv.write(int_mv { as_mv: mvs[0] });
    near_mv.write(int_mv { as_mv: mvs[1] });
}

// SAFETY: caller guarantees `cm` and `(*cm).cur_frame` are valid writable
// pointers with valid reference buffer slots.
pub unsafe extern "C-unwind" fn av1_setup_frame_buf_refs(cm: *mut AV1_COMMON) {
    let cur_frame = *(&raw const (*cm).cur_frame);
    (&raw mut (*cur_frame).order_hint).write(*(&raw const (*cm).current_frame.order_hint));
    (&raw mut (*cur_frame).display_order_hint)
        .write(*(&raw const (*cm).current_frame.display_order_hint));
    (&raw mut (*cur_frame).pyramid_level).write(*(&raw const (*cm).current_frame.pyramid_level));
    (&raw mut (*cur_frame).base_qindex).write(*(&raw const (*cm).quant_params.base_qindex));
    (&raw mut (*cur_frame).filter_level[0]).write(-1);
    (&raw mut (*cur_frame).filter_level[1]).write(-1);
    for rf in LAST_FRAME as i32..=ALTREF_FRAME as i32 {
        let buf = get_ref_frame_buf(cm, rf as MV_REFERENCE_FRAME);
        if !buf.is_null() {
            let slot = (rf - LAST_FRAME as i32) as usize;
            (&raw mut (*cur_frame).ref_order_hints[slot]).write(*(&raw const (*buf).order_hint));
            (&raw mut (*cur_frame).ref_display_order_hint[slot])
                .write(*(&raw const (*buf).display_order_hint));
        }
    }
}

// SAFETY: caller guarantees `cm` and `(*cm).seq_params` are valid and
// `(*cm).ref_frame_sign_bias` is writable.
pub unsafe extern "C-unwind" fn av1_setup_frame_sign_bias(cm: *mut AV1_COMMON) {
    let oh = *(&raw const (*(*(&raw const (*cm).seq_params))).order_hint_info);
    let cur_oh = *(&raw const (*cm).current_frame.order_hint) as i32;
    let ref_ohs: [Option<u32>; 7] = ::core::array::from_fn(|i| {
        let buf = get_ref_frame_buf(cm, (LAST_FRAME as i32 + i as i32) as MV_REFERENCE_FRAME);
        if buf.is_null() {
            None
        } else {
            Some(*(&raw const (*buf).order_hint))
        }
    });
    let bias = core::compute_frame_sign_bias(&oh, cur_oh, &ref_ohs);
    for rf in LAST_FRAME as i32..=ALTREF_FRAME as i32 {
        (&raw mut (*cm).ref_frame_sign_bias[rf as usize]).write(bias[rf as usize]);
    }
}

// SAFETY: caller guarantees `cm`, `(*cm).seq_params`, and `(*cm).cur_frame` are
// valid and `(*cm).ref_frame_side` is writable.
pub unsafe extern "C-unwind" fn av1_calculate_ref_frame_side(cm: *mut AV1_COMMON) {
    let oh = *(&raw const (*(*(&raw const (*cm).seq_params))).order_hint_info);
    let cur_oh = if oh.enable_order_hint != 0 {
        *(&raw const (*(*(&raw const (*cm).cur_frame))).order_hint) as i32
    } else {
        0
    };
    let ref_ohs: [Option<u32>; 7] = ::core::array::from_fn(|i| {
        if oh.enable_order_hint == 0 {
            return None;
        }
        let buf = get_ref_frame_buf(cm, (LAST_FRAME as i32 + i as i32) as MV_REFERENCE_FRAME);
        if buf.is_null() {
            None
        } else {
            Some(*(&raw const (*buf).order_hint))
        }
    });
    (&raw mut (*cm).ref_frame_side).write(core::compute_ref_frame_side(&oh, cur_oh, &ref_ohs));
}

// SAFETY: caller guarantees `cm` is valid, `tpl_mvs` covers the frame's
// initialized `TPL_MV_REF` buffer, and `start_frame`'s reference buffer (when
// non-null and inter with matching dimensions) has valid `mvs` storage.
unsafe fn motion_field_projection(
    cm: *const AV1_COMMON,
    oh: &OrderHintInfo,
    cur_order_hint: i32,
    start_frame: MV_REFERENCE_FRAME,
    dir: i32,
    tpl_mvs: &mut [TPL_MV_REF],
) -> bool {
    let start_frame_buf = get_ref_frame_buf(cm, start_frame);
    if start_frame_buf.is_null() {
        return false;
    }
    let frame_type = *(&raw const (*start_frame_buf).frame_type);
    if frame_type as i32 == KEY_FRAME as i32 || frame_type as i32 == INTRA_ONLY_FRAME as i32 {
        return false;
    }
    let mi_rows = *(&raw const (*cm).mi_params.mi_rows);
    let mi_cols = *(&raw const (*cm).mi_params.mi_cols);
    if *(&raw const (*start_frame_buf).mi_rows) != mi_rows
        || *(&raw const (*start_frame_buf).mi_cols) != mi_cols
    {
        return false;
    }
    let start_oh = *(&raw const (*start_frame_buf).order_hint) as i32;
    let ref_ohs = *(&raw const (*start_frame_buf).ref_order_hints);
    let mut start_to_cur = core::get_relative_dist(oh, start_oh, cur_order_hint);
    if dir == 2 {
        start_to_cur = -start_to_cur;
    }
    let mut ref_offset = [0i32; 8];
    for rf in LAST_FRAME as i32..=INTER_REFS_PER_FRAME as i32 {
        ref_offset[rf as usize] = core::get_relative_dist(
            oh,
            start_oh,
            ref_ohs[(rf - LAST_FRAME as i32) as usize] as i32,
        );
    }
    let mv_ref_base = *(&raw const (*start_frame_buf).mvs);
    let mvs_rows = (mi_rows + 1) >> 1;
    let mvs_cols = (mi_cols + 1) >> 1;
    let mi_stride_half = *(&raw const (*cm).mi_params.mi_stride) >> 1;
    for blk_row in 0..mvs_rows {
        let row_ptr = mv_ref_base.offset((blk_row * mvs_cols) as isize);
        core::project_motion_field_row(
            blk_row,
            mvs_cols,
            mi_rows,
            mi_cols,
            mi_stride_half,
            start_to_cur,
            &ref_offset,
            dir,
            |blk_col| {
                let cell = row_ptr.offset(blk_col as isize);
                let rf = *(&raw const (*cell).ref_frame);
                let mv = if i32::from(rf) > INTRA_FRAME as i32 {
                    (*(&raw const (*cell).mv)).as_mv
                } else {
                    MV { row: 0, col: 0 }
                };
                (rf, mv)
            },
            tpl_mvs,
        );
    }
    true
}

// SAFETY: caller guarantees `cm` is valid, single-threaded for frame setup, and
// when `enable_order_hint != 0`, `(*cm).tpl_mvs` points to
// `((mi_rows + MAX_MIB_SIZE) >> 1) * (mi_stride >> 1)` writable (possibly
// uninitialized) `TPL_MV_REF` entries.
pub unsafe extern "C-unwind" fn av1_setup_motion_field(cm: *mut AV1_COMMON) {
    let oh = *(&raw const (*(*(&raw const (*cm).seq_params))).order_hint_info);
    if oh.enable_order_hint == 0 {
        return;
    }
    let mi_rows = *(&raw const (*cm).mi_params.mi_rows);
    let mi_stride = *(&raw const (*cm).mi_params.mi_stride);
    let size = (((mi_rows + MAX_MIB_SIZE) >> 1) * (mi_stride >> 1)) as usize;
    let tpl_mvs_base = *(&raw const (*cm).tpl_mvs);
    let init_val = TPL_MV_REF {
        mfmv0: int_mv { as_int: INVALID_MV },
        ref_frame_offset: 0,
    };
    let tpl_uninit =
        ::core::slice::from_raw_parts_mut(tpl_mvs_base.cast::<MaybeUninit<TPL_MV_REF>>(), size);
    for slot in tpl_uninit.iter_mut() {
        slot.write(init_val);
    }
    // Every element of `tpl_mvs_base[..size]` is now initialized.
    let tpl_mvs = ::core::slice::from_raw_parts_mut(tpl_mvs_base, size);

    let cur_order_hint = *(&raw const (*(*(&raw const (*cm).cur_frame))).order_hint) as i32;
    let mut ref_buf = [::core::ptr::null::<RefCntBuffer>(); 7];
    let mut ref_order_hint = [0i32; 7];
    for i in 0..7usize {
        let buf = get_ref_frame_buf(cm, (LAST_FRAME as i32 + i as i32) as MV_REFERENCE_FRAME);
        ref_buf[i] = buf;
        if !buf.is_null() {
            ref_order_hint[i] = *(&raw const (*buf).order_hint) as i32;
        }
    }

    let mut ref_stamp = MFMV_STACK_SIZE - 1;
    let last_idx = (LAST_FRAME as i32 - LAST_FRAME as i32) as usize;
    let golden_idx = (GOLDEN_FRAME as i32 - LAST_FRAME as i32) as usize;
    let bwd_idx = (BWDREF_FRAME as i32 - LAST_FRAME as i32) as usize;
    let alt2_idx = (ALTREF2_FRAME as i32 - LAST_FRAME as i32) as usize;
    let alt_idx = (ALTREF_FRAME as i32 - LAST_FRAME as i32) as usize;

    if !ref_buf[last_idx].is_null() {
        let alt_of_lst = *(&raw const (*ref_buf[last_idx]).ref_order_hints[alt_idx]) as i32;
        if alt_of_lst != ref_order_hint[golden_idx] {
            motion_field_projection(
                cm,
                &oh,
                cur_order_hint,
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                2,
                tpl_mvs,
            );
        }
        ref_stamp -= 1;
    }
    if core::get_relative_dist(&oh, ref_order_hint[bwd_idx], cur_order_hint) > 0
        && motion_field_projection(
            cm,
            &oh,
            cur_order_hint,
            BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
            0,
            tpl_mvs,
        )
    {
        ref_stamp -= 1;
    }
    if core::get_relative_dist(&oh, ref_order_hint[alt2_idx], cur_order_hint) > 0
        && motion_field_projection(
            cm,
            &oh,
            cur_order_hint,
            ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
            0,
            tpl_mvs,
        )
    {
        ref_stamp -= 1;
    }
    if core::get_relative_dist(&oh, ref_order_hint[alt_idx], cur_order_hint) > 0
        && ref_stamp >= 0
        && motion_field_projection(
            cm,
            &oh,
            cur_order_hint,
            ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
            0,
            tpl_mvs,
        )
    {
        ref_stamp -= 1;
    }
    if ref_stamp >= 0 {
        motion_field_projection(
            cm,
            &oh,
            cur_order_hint,
            LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
            2,
            tpl_mvs,
        );
    }
}

// SAFETY: caller guarantees `mv` points to a readable `MV`, `len >= 0 && len <= 8`,
// and `pts` and `pts_inref` point to disjoint initialized arrays of `2 * len`
// writable `i32` entries.
pub unsafe extern "C-unwind" fn av1_selectSamples(
    mv: *mut MV,
    pts: *mut i32,
    pts_inref: *mut i32,
    len: i32,
    bsize: BLOCK_SIZE,
) -> u8 {
    let mv_val = *mv;
    let len_usize = len.max(0) as usize;
    if len_usize == 0 {
        return core::select_samples(mv_val, &mut [], &mut [], 0, bsize);
    }
    let pts_slice = ::core::slice::from_raw_parts_mut(pts, 2 * len_usize);
    let ref_slice = ::core::slice::from_raw_parts_mut(pts_inref, 2 * len_usize);
    core::select_samples(mv_val, pts_slice, ref_slice, len_usize, bsize)
}

// SAFETY: caller guarantees `cm` and `xd` are valid readable pointers with
// valid neighbor pointers in `(*xd).mi` and `pts`/`pts_inref` each point to
// `2 * LEAST_SQUARES_SAMPLES_MAX` writable (possibly uninitialized) `i32` slots.
pub unsafe extern "C-unwind" fn av1_findSamples(
    cm: *const AV1_COMMON,
    xd: *mut MACROBLOCKD,
    pts: *mut i32,
    pts_inref: *mut i32,
) -> u8 {
    let geom = read_block_geom(cm, xd);
    let xd_mi = *(&raw const (*xd).mi);
    let mi_stride = *(&raw const (*xd).mi_stride) as isize;
    let mbmi0 = *xd_mi;
    let ref_frame = i32::from(*(&raw const (*mbmi0).ref_frame[0]));

    let mut local_pts = [0i32; 2 * LEAST_SQUARES_SAMPLES_MAX as usize];
    let mut local_ref = [0i32; 2 * LEAST_SQUARES_SAMPLES_MAX as usize];
    let np = core::find_samples(&geom, ref_frame, &mut local_pts, &mut local_ref, |r, c| {
        let nb = *xd_mi.offset(r as isize * mi_stride + c as isize);
        let rf = *(&raw const (*nb).ref_frame);
        let mv0 = if i32::from(rf[0]) == ref_frame && i32::from(rf[1]) == NONE_FRAME as i32 {
            (*(&raw const (*nb).mv[0])).as_mv
        } else {
            MV { row: 0, col: 0 }
        };
        core::SampleNeighbor {
            bsize: *(&raw const (*nb).bsize),
            ref_frame: rf,
            mv0,
        }
    });
    let count = 2 * usize::from(np);
    if count > 0 {
        ::core::ptr::copy_nonoverlapping(local_pts.as_ptr(), pts, count);
        ::core::ptr::copy_nonoverlapping(local_ref.as_ptr(), pts_inref, count);
    }
    np
}

// SAFETY: caller guarantees `cm` and `(*cm).seq_params` are valid and
// `(*cm).current_frame.skip_mode_info` is writable.
pub unsafe extern "C-unwind" fn av1_setup_skip_mode_allowed(cm: *mut AV1_COMMON) {
    let oh = *(&raw const (*(*(&raw const (*cm).seq_params))).order_hint_info);
    let is_intra_only = frame_is_intra_only(cm) != 0;
    let ref_mode = *(&raw const (*cm).current_frame.reference_mode);
    let cur_oh = *(&raw const (*cm).current_frame.order_hint) as i32;
    let ref_ohs: [Option<i32>; 7] = ::core::array::from_fn(|i| {
        let buf = get_ref_frame_buf(cm, (LAST_FRAME as i32 + i as i32) as MV_REFERENCE_FRAME);
        if buf.is_null() {
            None
        } else {
            Some(*(&raw const (*buf).order_hint) as i32)
        }
    });
    let (allowed, idx0, idx1) =
        core::compute_skip_mode_info(&oh, is_intra_only, ref_mode, cur_oh, &ref_ohs);
    let skip = &raw mut (*cm).current_frame.skip_mode_info;
    (&raw mut (*skip).skip_mode_allowed).write(allowed);
    (&raw mut (*skip).ref_frame_idx_0).write(idx0);
    (&raw mut (*skip).ref_frame_idx_1).write(idx1);
}

// SAFETY: caller guarantees `cm`, `(*cm).seq_params`, and `(*cm).error` are
// valid, `(*cm).ref_frame_map` entries are null or live `RefCntBuffer`s, and
// `remapped_ref_idx` points to `INTER_REFS_PER_FRAME` (7) writable `i32` slots.
pub unsafe extern "C-unwind" fn av1_set_frame_refs(
    cm: *mut AV1_COMMON,
    remapped_ref_idx: *mut i32,
    lst_map_idx: i32,
    gld_map_idx: i32,
) {
    let oh = *(&raw const (*(*(&raw const (*cm).seq_params))).order_hint_info);
    let cur_oh = *(&raw const (*cm).current_frame.order_hint) as i32;
    let ref_map = *(&raw const (*cm).ref_frame_map);
    let slot_ohs: [Option<i32>; 8] = ::core::array::from_fn(|i| {
        let buf = ref_map[i];
        if buf.is_null() {
            None
        } else {
            c_assert!(
                *(&raw const (*buf).ref_count) > 0,
                c"buf->ref_count > 0",
                c"upstream/aom/av1/common/mvref_common.c",
                1371,
                c"av1_set_frame_refs"
            );
            Some(*(&raw const (*buf).order_hint) as i32)
        }
    });
    match core::compute_frame_refs(&oh, cur_oh, &slot_ohs, lst_map_idx, gld_map_idx) {
        Ok(remapped) => {
            ::core::ptr::copy_nonoverlapping(remapped.as_ptr(), remapped_ref_idx, remapped.len());
        }
        Err(core::FrameRefError::LookaheadLast) => {
            aom_internal_error(
                *(&raw const (*cm).error),
                AOM_CODEC_CORRUPT_FRAME,
                b"Inter frame requests a look-ahead frame as LAST\0"
                    .as_ptr()
                    .cast(),
            );
        }
        Err(core::FrameRefError::LookaheadGolden) => {
            aom_internal_error(
                *(&raw const (*cm).error),
                AOM_CODEC_CORRUPT_FRAME,
                b"Inter frame requests a look-ahead frame as GOLDEN\0"
                    .as_ptr()
                    .cast(),
            );
        }
    }
}

// SAFETY: caller guarantees `xd` is valid and `above_mbmi`/`left_mbmi` are
// readable whenever `up_available`/`left_available` is true.
#[inline]
pub(crate) unsafe extern "C-unwind" fn av1_collect_neighbors_ref_counts(xd: *mut MACROBLOCKD) {
    let read_inter_refs = |mbmi: *const MB_MODE_INFO| -> Option<[MV_REFERENCE_FRAME; 2]> {
        let rf = *(&raw const (*mbmi).ref_frame);
        if (*mbmi).use_intrabc() != 0 || i32::from(rf[0]) > INTRA_FRAME as i32 {
            Some(rf)
        } else {
            None
        }
    };
    let above = if *(&raw const (*xd).up_available) {
        read_inter_refs(*(&raw const (*xd).above_mbmi))
    } else {
        None
    };
    let left = if *(&raw const (*xd).left_available) {
        read_inter_refs(*(&raw const (*xd).left_mbmi))
    } else {
        None
    };
    (&raw mut (*xd).neighbors_ref_counts).write(core::collect_neighbors_ref_counts(above, left));
}

// SAFETY: caller guarantees `ref_mv_weight` has readable entries at `ref_idx`
// and `ref_idx + 1`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn av1_drl_ctx(ref_mv_weight: *const u16, ref_idx: i32) -> u8 {
    let w0 = *ref_mv_weight.offset(ref_idx as isize);
    let w1 = *ref_mv_weight.offset((ref_idx + 1) as isize);
    core::drl_ctx(w0, w1)
}

// SAFETY: caller guarantees `tile` is readable and `ref_dv` is writable
// (possibly uninitialized).
#[inline]
pub(crate) unsafe extern "C-unwind" fn av1_find_ref_dv(
    ref_dv: *mut int_mv,
    tile: *const TileInfo,
    mib_size: i32,
    mi_row: i32,
) {
    ref_dv.write(int_mv {
        as_mv: core::find_ref_dv(&*tile, mib_size, mi_row),
    });
}

// SAFETY: caller guarantees `cm` and `xd` point to valid readable structs.
#[inline]
pub(crate) unsafe extern "C-unwind" fn av1_is_dv_valid(
    dv: MV,
    cm: *const AV1_COMMON,
    xd: *const MACROBLOCKD,
    mi_row: i32,
    mi_col: i32,
    bsize: BLOCK_SIZE,
    mib_size_log2: i32,
) -> i32 {
    let tile = *(&raw const (*xd).tile);
    let is_chroma_ref = *(&raw const (*xd).is_chroma_ref);
    let num_planes = av1_num_planes(cm);
    let (ssx, ssy) = if is_chroma_ref && num_planes > 1 {
        let pd = (&raw const (*xd).plane[1]);
        (
            *(&raw const (*pd).subsampling_x),
            *(&raw const (*pd).subsampling_y),
        )
    } else {
        (0, 0)
    };
    core::is_dv_valid(
        dv,
        &tile,
        is_chroma_ref,
        num_planes,
        ssx,
        ssy,
        mi_row,
        mi_col,
        bsize,
        mib_size_log2,
    )
}

// SAFETY: caller guarantees `rf` points to 2 readable `MV_REFERENCE_FRAME`
// values and `mode_context` has a readable entry at `av1_ref_frame_type(rf)`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn av1_mode_context_analyzer(
    mode_context: *const i16,
    rf: *const MV_REFERENCE_FRAME,
) -> i16 {
    let rf_pair = [*rf, *rf.add(1)];
    let ref_frame = core::ref_frame_type(rf_pair);
    let ctx = *mode_context.offset(ref_frame as isize);
    core::mode_context_analyzer(rf_pair[1], ctx)
}

// SAFETY: caller guarantees `rf` points to 2 readable `MV_REFERENCE_FRAME` values.
#[inline]
pub(crate) unsafe extern "C-unwind" fn av1_ref_frame_type(rf: *const MV_REFERENCE_FRAME) -> i8 {
    core::ref_frame_type([*rf, *rf.add(1)])
}

#[cfg(test)]
mod tests {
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
}
