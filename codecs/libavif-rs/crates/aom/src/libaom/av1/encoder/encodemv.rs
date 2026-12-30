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

// Ported from upstream/aom/av1/encoder/encodemv.c.

use ::core::mem::MaybeUninit;

use crate::aom_ports::bitops::get_msb;
use crate::av1::common::mvref_common::{av1_ref_frame_type, lower_mv_precision};
use crate::av1::encoder::types::*;
use crate::types::*;

#[inline]
pub(crate) extern "C-unwind" fn av1_log_in_base_2(n: u32) -> u8 {
    (if n == 0 { 0 } else { get_msb(n) }) as u8
}

#[forbid(unsafe_code)]
mod core {
    use ::core::mem::MaybeUninit;

    use super::av1_log_in_base_2;
    use crate::aom_dsp::bitwriter::write_cdf;
    use crate::aom_dsp::prob::update_cdf_slice;
    use crate::av1::common::entropymv::{mv_joint_horizontal, mv_joint_vertical};
    use crate::av1::encoder::cost::av1_cost_symbol;
    use crate::platform::c_assert;
    use crate::types::*;

    #[inline]
    pub(super) fn get_mv_joint(mv: MV) -> MV_JOINT_TYPE {
        (i32::from(mv.col != 0) | (i32::from(mv.row != 0) << 1)) as MV_JOINT_TYPE
    }

    #[inline]
    fn mv_class_base(c: MV_CLASS_TYPE) -> i32 {
        if c != 0 {
            CLASS0_SIZE << (i32::from(c) + 2)
        } else {
            0
        }
    }

    #[inline]
    pub(super) fn get_mv_class(z: i32) -> (MV_CLASS_TYPE, i32) {
        c_assert!(
            z >= 0,
            c"z >= 0",
            c"upstream/aom/av1/encoder/encodemv.h",
            68,
            c"av1_get_mv_class"
        );
        let c = av1_log_in_base_2((z >> 3) as u32);
        c_assert!(
            i32::from(c) <= MV_CLASS_10 as i32,
            c"c <= MV_CLASS_10",
            c"upstream/aom/av1/encoder/encodemv.h",
            70,
            c"av1_get_mv_class"
        );
        (c, z - mv_class_base(c))
    }

    #[inline]
    fn write_symbol(w: &mut aom_writer, symb: i32, cdf: &mut [aom_cdf_prob], nsymbs: usize) {
        write_cdf(w, symb, &cdf[..nsymbs]);
        if w.allow_update_cdf != 0 {
            update_cdf_slice(cdf, symb as i8, nsymbs);
        }
    }

    pub(super) fn cost_tokens_from_cdf_uninit(
        costs: &mut [MaybeUninit<i32>],
        cdf: &[aom_cdf_prob],
    ) {
        let mut prev_cdf: i32 = 0;
        for (slot, &cdf_val) in costs.iter_mut().zip(cdf.iter()) {
            let cur = CDF_PROB_TOP - i32::from(cdf_val);
            let p15 = (cur - prev_cdf).max(EC_MIN_PROB) as aom_cdf_prob;
            prev_cdf = cur;
            slot.write(av1_cost_symbol(p15));
            if i32::from(cdf_val) == CDF_PROB_TOP - (1 << 15) {
                break;
            }
        }
    }

    fn cost_tokens_from_cdf(costs: &mut [i32], cdf: &[aom_cdf_prob]) {
        let mut prev_cdf: i32 = 0;
        for (slot, &cdf_val) in costs.iter_mut().zip(cdf.iter()) {
            let cur = CDF_PROB_TOP - i32::from(cdf_val);
            let p15 = (cur - prev_cdf).max(EC_MIN_PROB) as aom_cdf_prob;
            prev_cdf = cur;
            *slot = av1_cost_symbol(p15);
            if i32::from(cdf_val) == CDF_PROB_TOP - (1 << 15) {
                break;
            }
        }
    }

    fn update_mv_component_stats(
        comp: i32,
        mvcomp: &mut nmv_component,
        precision: MvSubpelPrecision,
    ) {
        c_assert!(
            comp != 0,
            c"comp != 0",
            c"upstream/aom/av1/encoder/encodemv.c",
            25,
            c"update_mv_component_stats"
        );
        let sign = i32::from(comp < 0);
        let mag = if sign != 0 { -comp } else { comp };
        let (mv_class_u8, offset) = get_mv_class(mag - 1);
        let mv_class = i32::from(mv_class_u8);
        let d = offset >> 3;
        let fr = (offset >> 1) & 3;
        let hp = offset & 1;

        update_cdf_slice(&mut mvcomp.sign_cdf, sign as i8, 2);
        update_cdf_slice(&mut mvcomp.classes_cdf, mv_class as i8, MV_CLASSES as usize);
        if mv_class == MV_CLASS_0 as i32 {
            update_cdf_slice(&mut mvcomp.class0_cdf, d as i8, CLASS0_SIZE as usize);
        } else {
            let n = (mv_class + CLASS0_BITS - 1) as usize;
            for i in 0..n {
                update_cdf_slice(&mut mvcomp.bits_cdf[i], ((d >> i) & 1) as i8, 2);
            }
        }
        if i32::from(precision) > MV_SUBPEL_NONE {
            let fp_cdf = if mv_class == MV_CLASS_0 as i32 {
                &mut mvcomp.class0_fp_cdf[d as usize]
            } else {
                &mut mvcomp.fp_cdf
            };
            update_cdf_slice(fp_cdf, fr as i8, MV_FP_SIZE as usize);
        }
        if i32::from(precision) > MV_SUBPEL_LOW_PRECISION {
            let hp_cdf = if mv_class == MV_CLASS_0 as i32 {
                &mut mvcomp.class0_hp_cdf
            } else {
                &mut mvcomp.hp_cdf
            };
            update_cdf_slice(hp_cdf, hp as i8, 2);
        }
    }

    pub(super) fn update_mv_stats(
        mv: MV,
        ref_mv: MV,
        mvctx: &mut nmv_context,
        precision: MvSubpelPrecision,
    ) {
        let diff = MV {
            row: (i32::from(mv.row) - i32::from(ref_mv.row)) as i16,
            col: (i32::from(mv.col) - i32::from(ref_mv.col)) as i16,
        };
        let j = get_mv_joint(diff);
        update_cdf_slice(&mut mvctx.joints_cdf, j as i8, MV_JOINTS as usize);
        if mv_joint_vertical(j) != 0 {
            update_mv_component_stats(i32::from(diff.row), &mut mvctx.comps[0], precision);
        }
        if mv_joint_horizontal(j) != 0 {
            update_mv_component_stats(i32::from(diff.col), &mut mvctx.comps[1], precision);
        }
    }

    fn encode_mv_component(
        w: &mut aom_writer,
        comp: i32,
        mvcomp: &mut nmv_component,
        precision: MvSubpelPrecision,
    ) {
        c_assert!(
            comp != 0,
            c"comp != 0",
            c"upstream/aom/av1/encoder/encodemv.c",
            79,
            c"encode_mv_component"
        );
        let sign = i32::from(comp < 0);
        let mag = if sign != 0 { -comp } else { comp };
        let (mv_class_u8, offset) = get_mv_class(mag - 1);
        let mv_class = i32::from(mv_class_u8);
        let d = offset >> 3;
        let fr = (offset >> 1) & 3;
        let hp = offset & 1;

        write_symbol(w, sign, &mut mvcomp.sign_cdf, 2);
        write_symbol(w, mv_class, &mut mvcomp.classes_cdf, MV_CLASSES as usize);
        if mv_class == MV_CLASS_0 as i32 {
            write_symbol(w, d, &mut mvcomp.class0_cdf, CLASS0_SIZE as usize);
        } else {
            let n = (mv_class + CLASS0_BITS - 1) as usize;
            for i in 0..n {
                write_symbol(w, (d >> i) & 1, &mut mvcomp.bits_cdf[i], 2);
            }
        }
        if i32::from(precision) > MV_SUBPEL_NONE {
            let fp_cdf = if mv_class == MV_CLASS_0 as i32 {
                &mut mvcomp.class0_fp_cdf[d as usize]
            } else {
                &mut mvcomp.fp_cdf
            };
            write_symbol(w, fr, fp_cdf, MV_FP_SIZE as usize);
        }
        if i32::from(precision) > MV_SUBPEL_LOW_PRECISION {
            let hp_cdf = if mv_class == MV_CLASS_0 as i32 {
                &mut mvcomp.class0_hp_cdf
            } else {
                &mut mvcomp.hp_cdf
            };
            write_symbol(w, hp, hp_cdf, 2);
        }
    }

    pub(super) fn build_nmv_component_cost_table(
        mvcost_table: &mut [MaybeUninit<i32>],
        mvcomp: &nmv_component,
        precision: MvSubpelPrecision,
    ) {
        let mut sign_cost = [0_i32; 2];
        let mut class_cost = [0_i32; 11];
        let mut class0_cost = [0_i32; 2];
        let mut bits_cost = [[0_i32; 2]; 10];
        let mut class0_fp_cost = [[0_i32; 4]; 2];
        let mut fp_cost = [0_i32; 4];
        let mut class0_hp_cost = [0_i32; 2];
        let mut hp_cost = [0_i32; 2];

        cost_tokens_from_cdf(&mut sign_cost, &mvcomp.sign_cdf);
        cost_tokens_from_cdf(&mut class_cost, &mvcomp.classes_cdf);
        cost_tokens_from_cdf(&mut class0_cost, &mvcomp.class0_cdf);
        for i in 0..MV_OFFSET_BITS as usize {
            cost_tokens_from_cdf(&mut bits_cost[i], &mvcomp.bits_cdf[i]);
        }
        if i32::from(precision) > MV_SUBPEL_NONE {
            for i in 0..CLASS0_SIZE as usize {
                cost_tokens_from_cdf(&mut class0_fp_cost[i], &mvcomp.class0_fp_cdf[i]);
            }
            cost_tokens_from_cdf(&mut fp_cost, &mvcomp.fp_cdf);
        }
        if i32::from(precision) > MV_SUBPEL_LOW_PRECISION {
            cost_tokens_from_cdf(&mut class0_hp_cost, &mvcomp.class0_hp_cdf);
            cost_tokens_from_cdf(&mut hp_cost, &mvcomp.hp_cdf);
        }

        // Maintain positive-side initialized costs in a safe scratch array up to
        // `exponent_0` (8192) so reads of `mvcost[mantissa + 1]` never touch `MaybeUninit`.
        const EXP_TOP: usize = (2 * MV_FP_SIZE as usize) << MV_OFFSET_BITS as usize;
        let center = MV_MAX as usize;
        let mut pos_costs = [0_i32; EXP_TOP];

        let mut cost_swap = [0_i32; 10];
        let negate_sign = sign_cost[1] - sign_cost[0];
        for i in 1..MV_OFFSET_BITS as usize {
            cost_swap[i] = bits_cost[i - 1][1];
            if i > CLASS0_BITS as usize {
                cost_swap[i] -= class_cost[i - CLASS0_BITS as usize];
            }
        }

        for o in 0..MV_FP_SIZE as usize {
            for hp in 0..2 {
                let v = 2 * o + hp + 1;
                let cost = fp_cost[o] + hp_cost[hp] + sign_cost[0];
                pos_costs[v] = cost;
                mvcost_table[center + v].write(cost);
            }
        }
        mvcost_table[center].write(0);

        for i in 0..MV_OFFSET_BITS as usize {
            let exponent = (2 * MV_FP_SIZE as usize) << i;
            let class = if i >= CLASS0_BITS as usize {
                class_cost[i - CLASS0_BITS as usize + 1]
            } else {
                0
            };
            let mut mantissa = 0usize;
            for j in 0..=i {
                let limit = (2 * MV_FP_SIZE as usize) << j;
                while mantissa < limit {
                    let cost = pos_costs[mantissa + 1] + class + cost_swap[j];
                    let v = exponent + mantissa + 1;
                    if v < EXP_TOP {
                        pos_costs[v] = cost;
                    }
                    mvcost_table[center + v].write(cost);
                    mvcost_table[center - v].write(cost + negate_sign);
                    mantissa += 1;
                }
                cost_swap[j] += bits_cost[i][0];
            }
        }

        let class_top = class_cost[(MV_CLASSES - 1) as usize];
        let mut mantissa = 0usize;
        for j in 0..MV_OFFSET_BITS as usize {
            let limit = (2 * MV_FP_SIZE as usize) << j;
            while mantissa < limit {
                let cost = pos_costs[mantissa + 1] + class_top + cost_swap[j];
                let v = EXP_TOP + mantissa + 1;
                mvcost_table[center + v].write(cost);
                mvcost_table[center - v].write(cost + negate_sign);
                mantissa += 1;
            }
        }
        let cost_swap_hi =
            bits_cost[(MV_OFFSET_BITS - 1) as usize][1] - class_cost[(MV_CLASSES - 2) as usize];
        while mantissa < EXP_TOP - 1 {
            let cost = pos_costs[mantissa + 1] + class_top + cost_swap_hi;
            let v = EXP_TOP + mantissa + 1;
            mvcost_table[center + v].write(cost);
            mvcost_table[center - v].write(cost + negate_sign);
            mantissa += 1;
        }

        for i in 0..CLASS0_SIZE as usize {
            let top = i * 2 * MV_FP_SIZE as usize;
            for o in 0..MV_FP_SIZE as usize {
                let base_cost = class0_fp_cost[i][o] + class_cost[0] + class0_cost[i];
                for hp in 0..2 {
                    let v = top + 2 * o + hp + 1;
                    mvcost_table[center + v].write(base_cost + class0_hp_cost[hp] + sign_cost[0]);
                    mvcost_table[center - v].write(base_cost + class0_hp_cost[hp] + sign_cost[1]);
                }
            }
        }
    }

    pub(super) fn encode_mv(
        w: &mut aom_writer,
        mv: MV,
        ref_mv: MV,
        mvctx: &mut nmv_context,
        mut usehp: i32,
        cur_frame_force_integer_mv: bool,
        auto_mv_step_size: bool,
        max_mv_magnitude: &mut i32,
    ) {
        let diff = MV {
            row: (i32::from(mv.row) - i32::from(ref_mv.row)) as i16,
            col: (i32::from(mv.col) - i32::from(ref_mv.col)) as i16,
        };
        let j = get_mv_joint(diff);
        c_assert!(
            i32::from(j) != MV_JOINT_ZERO as i32,
            c"j != MV_JOINT_ZERO",
            c"upstream/aom/av1/encoder/encodemv.c",
            257,
            c"av1_encode_mv"
        );
        if cur_frame_force_integer_mv {
            usehp = MV_SUBPEL_NONE;
        }
        write_symbol(w, i32::from(j), &mut mvctx.joints_cdf, MV_JOINTS as usize);
        if mv_joint_vertical(j) != 0 {
            encode_mv_component(
                w,
                i32::from(diff.row),
                &mut mvctx.comps[0],
                usehp as MvSubpelPrecision,
            );
        }
        if mv_joint_horizontal(j) != 0 {
            encode_mv_component(
                w,
                i32::from(diff.col),
                &mut mvctx.comps[1],
                usehp as MvSubpelPrecision,
            );
        }
        if auto_mv_step_size {
            let maxv = i32::from(mv.row).abs().max(i32::from(mv.col).abs()) >> 3;
            if maxv > *max_mv_magnitude {
                *max_mv_magnitude = maxv;
            }
        }
    }

    pub(super) fn encode_dv(w: &mut aom_writer, mv: MV, ref_mv: MV, mvctx: &mut nmv_context) {
        c_assert!(
            i32::from(mv.col) & 7 == 0,
            c"(mv->col & 7) == 0",
            c"upstream/aom/av1/encoder/encodemv.c",
            279,
            c"av1_encode_dv"
        );
        c_assert!(
            i32::from(mv.row) & 7 == 0,
            c"(mv->row & 7) == 0",
            c"upstream/aom/av1/encoder/encodemv.c",
            280,
            c"av1_encode_dv"
        );
        c_assert!(
            i32::from(ref_mv.col) & 7 == 0,
            c"(ref->col & 7) == 0",
            c"upstream/aom/av1/encoder/encodemv.c",
            281,
            c"av1_encode_dv"
        );
        c_assert!(
            i32::from(ref_mv.row) & 7 == 0,
            c"(ref->row & 7) == 0",
            c"upstream/aom/av1/encoder/encodemv.c",
            282,
            c"av1_encode_dv"
        );
        let diff = MV {
            row: (i32::from(mv.row) - i32::from(ref_mv.row)) as i16,
            col: (i32::from(mv.col) - i32::from(ref_mv.col)) as i16,
        };
        let j = get_mv_joint(diff);
        write_symbol(w, i32::from(j), &mut mvctx.joints_cdf, MV_JOINTS as usize);
        if mv_joint_vertical(j) != 0 {
            encode_mv_component(
                w,
                i32::from(diff.row),
                &mut mvctx.comps[0],
                MV_SUBPEL_NONE as MvSubpelPrecision,
            );
        }
        if mv_joint_horizontal(j) != 0 {
            encode_mv_component(
                w,
                i32::from(diff.col),
                &mut mvctx.comps[1],
                MV_SUBPEL_NONE as MvSubpelPrecision,
            );
        }
    }

    pub(super) fn get_ref_mv_from_stack(
        ref_idx: i32,
        is_compound: bool,
        ref_mv_idx: i32,
        ref_mv_count: u8,
        curr_ref_mv_stack: &[CANDIDATE_MV],
        global_mv: int_mv,
    ) -> int_mv {
        if is_compound {
            c_assert!(
                ref_idx == 0 || ref_idx == 1,
                c"ref_idx == 0 || ref_idx == 1",
                c"upstream/aom/av1/encoder/encodemv.c",
                311,
                c"av1_get_ref_mv_from_stack"
            );
            let cand = curr_ref_mv_stack[ref_mv_idx as usize];
            return if ref_idx != 0 {
                cand.comp_mv
            } else {
                cand.this_mv
            };
        }
        c_assert!(
            ref_idx == 0,
            c"ref_idx == 0",
            c"upstream/aom/av1/encoder/encodemv.c",
            316,
            c"av1_get_ref_mv_from_stack"
        );
        if ref_mv_idx < i32::from(ref_mv_count) {
            curr_ref_mv_stack[ref_mv_idx as usize].this_mv
        } else {
            global_mv
        }
    }

    pub(super) fn adjusted_ref_mv_idx(
        mode: PREDICTION_MODE,
        ref_mv_idx: i32,
        has_second_ref: bool,
    ) -> i32 {
        if i32::from(mode) == NEAR_NEWMV as i32 || i32::from(mode) == NEW_NEARMV as i32 {
            c_assert!(
                has_second_ref,
                c"has_second_ref(mbmi)",
                c"upstream/aom/av1/encoder/encodemv.c",
                327,
                c"av1_get_ref_mv"
            );
            ref_mv_idx + 1
        } else {
            ref_mv_idx
        }
    }
}

#[inline]
pub(crate) fn mv_joint(mv: MV) -> MV_JOINT_TYPE {
    core::get_mv_joint(mv)
}

#[inline]
pub(crate) fn mv_class_and_offset(z: i32) -> (MV_CLASS_TYPE, i32) {
    core::get_mv_class(z)
}

// SAFETY: caller guarantees `mv` and `ref_0` point to initialized `MV`s and
// `mvctx` points to an exclusively-accessible initialized `nmv_context`.
pub unsafe extern "C-unwind" fn av1_update_mv_stats(
    mv: *const MV,
    ref_0: *const MV,
    mvctx: *mut nmv_context,
    precision: MvSubpelPrecision,
) {
    core::update_mv_stats(*mv, *ref_0, &mut *mvctx, precision);
}

// SAFETY: caller guarantees `mvcost` points to the center (`index MV_MAX`) of a
// writable (possibly uninitialized) `i32` buffer spanning `[-MV_MAX..=MV_MAX]`
// (`2 * MV_MAX + 1` entries), and `mvcomp` points to an initialized `nmv_component`.
pub unsafe extern "C-unwind" fn av1_build_nmv_component_cost_table(
    mvcost: *mut i32,
    mvcomp: *const nmv_component,
    precision: MvSubpelPrecision,
) {
    let table_len = 2 * MV_MAX as usize + 1;
    let base = mvcost.offset(-(MV_MAX as isize)).cast::<MaybeUninit<i32>>();
    let mvcost_table = ::core::slice::from_raw_parts_mut(base, table_len);
    core::build_nmv_component_cost_table(mvcost_table, &*mvcomp, precision);
}

// SAFETY: caller guarantees `cpi` has initialized `common.features.cur_frame_force_integer_mv`
// and `sf.mv_sf.auto_mv_step_size`, `w` points to a valid `aom_writer`, `td` has an
// exclusively-writable `max_mv_magnitude` field, `mv` and `ref_0` point to initialized `MV`s,
// and `mvctx` points to an exclusively-accessible initialized `nmv_context`.
pub unsafe extern "C-unwind" fn av1_encode_mv(
    cpi: *mut AV1_COMP,
    w: *mut aom_writer,
    td: *mut ThreadData,
    mv: *const MV,
    ref_0: *const MV,
    mvctx: *mut nmv_context,
    usehp: i32,
) {
    let force_integer = *(&raw const (*cpi).common.features.cur_frame_force_integer_mv);
    let auto_step = *(&raw const (*cpi).sf.mv_sf.auto_mv_step_size) != 0;
    let max_mag = &mut *(&raw mut (*td).max_mv_magnitude);
    core::encode_mv(
        &mut *w,
        *mv,
        *ref_0,
        &mut *mvctx,
        usehp,
        force_integer,
        auto_step,
        max_mag,
    );
}

// SAFETY: caller guarantees `w` points to a valid `aom_writer`, `mv` and `ref_0`
// point to initialized `MV`s with multiples of 8, and `mvctx` points to an
// exclusively-accessible initialized `nmv_context`.
pub unsafe extern "C-unwind" fn av1_encode_dv(
    w: *mut aom_writer,
    mv: *const MV,
    ref_0: *const MV,
    mvctx: *mut nmv_context,
) {
    core::encode_dv(&mut *w, *mv, *ref_0, &mut *mvctx);
}

// SAFETY: caller guarantees `mvjoint` points to `MV_JOINTS` writable (possibly
// uninitialized) `i32` entries, `mvcost` points to 2 pointers each centered at
// `MV_MAX` inside a `2 * MV_MAX + 1` writable `i32` buffer, and `ctx` points to
// an initialized `nmv_context`.
pub unsafe extern "C-unwind" fn av1_build_nmv_cost_table(
    mvjoint: *mut i32,
    mvcost: *mut *mut i32,
    ctx: *const nmv_context,
    precision: MvSubpelPrecision,
) {
    let mvjoint_slice =
        ::core::slice::from_raw_parts_mut(mvjoint.cast::<MaybeUninit<i32>>(), MV_JOINTS as usize);
    let joints_cdf = &*(&raw const (*ctx).joints_cdf);
    core::cost_tokens_from_cdf_uninit(mvjoint_slice, joints_cdf);
    let comps = &*(&raw const (*ctx).comps);
    for idx in 0..2 {
        let center = *mvcost.add(idx);
        let base = center.offset(-(MV_MAX as isize)).cast::<MaybeUninit<i32>>();
        let table = ::core::slice::from_raw_parts_mut(base, 2 * MV_MAX as usize + 1);
        core::build_nmv_component_cost_table(table, &comps[idx], precision);
    }
}

// SAFETY: caller guarantees `ref_frame` points to 2 initialized `MV_REFERENCE_FRAME`
// entries, `mbmi_ext` has initialized `ref_mv_stack`, `ref_mv_count`, and
// `global_mvs` for the resulting `ref_frame_type`, and `ref_mv_idx` is in bounds
// when accessing the stack.
pub unsafe extern "C-unwind" fn av1_get_ref_mv_from_stack(
    ref_idx: i32,
    ref_frame: *const MV_REFERENCE_FRAME,
    ref_mv_idx: i32,
    mbmi_ext: *const MB_MODE_INFO_EXT,
) -> int_mv {
    let rft = av1_ref_frame_type(ref_frame) as usize;
    let is_compound = i32::from(*ref_frame.add(1)) > INTRA_FRAME;
    let stack = &*(&raw const (*mbmi_ext).ref_mv_stack[rft]);
    let count = *(&raw const (*mbmi_ext).ref_mv_count[rft]);
    // `global_mvs` is indexed by single reference frame (`0..REF_FRAMES`); compound
    // reference frame types (`rft >= REF_FRAMES`) never consult `global_mvs`.
    let global_mv = if is_compound {
        int_mv { as_int: 0 }
    } else {
        *(&raw const (*mbmi_ext).global_mvs[rft])
    };
    core::get_ref_mv_from_stack(ref_idx, is_compound, ref_mv_idx, count, stack, global_mv)
}

// SAFETY: caller guarantees `x` has valid `e_mbd.mi[0]` pointing to an initialized
// `MB_MODE_INFO` and valid `mbmi_ext` entries for its `ref_frame`.
pub unsafe extern "C-unwind" fn av1_get_ref_mv(x: *const MACROBLOCK, ref_idx: i32) -> int_mv {
    let mi_ptr = *(&raw const (*x).e_mbd.mi);
    let mbmi = *mi_ptr;
    let mode = *(&raw const (*mbmi).mode);
    let ref_frame = *(&raw const (*mbmi).ref_frame);
    let has_second = i32::from(ref_frame[1]) > INTRA_FRAME;
    let ref_mv_idx = core::adjusted_ref_mv_idx(mode, i32::from((*mbmi).ref_mv_idx()), has_second);
    av1_get_ref_mv_from_stack(
        ref_idx,
        ref_frame.as_ptr(),
        ref_mv_idx,
        &raw const (*x).mbmi_ext,
    )
}

// SAFETY: caller guarantees `mbmi_ext` has valid reference-MV stack entries for
// `ref_frame`, and `nearest_mv` and `near_mv` are valid for writes.
pub unsafe extern "C-unwind" fn av1_find_best_ref_mvs_from_stack(
    allow_hp: i32,
    mbmi_ext: *const MB_MODE_INFO_EXT,
    ref_frame: MV_REFERENCE_FRAME,
    nearest_mv: *mut int_mv,
    near_mv: *mut int_mv,
    is_integer: i32,
) {
    let ref_frames = [ref_frame, NONE_FRAME as MV_REFERENCE_FRAME];
    let mut nearest = av1_get_ref_mv_from_stack(0, ref_frames.as_ptr(), 0, mbmi_ext);
    lower_mv_precision(&raw mut nearest.as_mv, allow_hp, is_integer);
    *nearest_mv = nearest;
    let mut near = av1_get_ref_mv_from_stack(0, ref_frames.as_ptr(), 1, mbmi_ext);
    lower_mv_precision(&raw mut near.as_mv, allow_hp, is_integer);
    *near_mv = near;
}

#[cfg(test)]
mod tests {
    use ::core::mem::MaybeUninit;

    use super::*;
    use crate::aom_dsp::bitwriter::{aom_start_encode, aom_stop_encode};

    fn default_nmv_context() -> nmv_context {
        let comp = nmv_component {
            classes_cdf: [
                28672, 24576, 20480, 16384, 12288, 8192, 6144, 4096, 2048, 1024, 0, 0,
            ],
            class0_fp_cdf: [[24576, 16384, 8192, 0, 0], [24576, 16384, 8192, 0, 0]],
            fp_cdf: [24576, 16384, 8192, 0, 0],
            sign_cdf: [16384, 0, 0],
            class0_hp_cdf: [16384, 0, 0],
            hp_cdf: [16384, 0, 0],
            class0_cdf: [16384, 0, 0],
            bits_cdf: [[16384, 0, 0]; 10],
        };
        nmv_context {
            joints_cdf: [24576, 16384, 8192, 0, 0],
            comps: [comp, comp],
        }
    }

    #[test]
    fn mv_joint_and_class_classification() {
        assert_eq!(mv_joint(MV { row: 0, col: 0 }), MV_JOINT_ZERO as u8);
        assert_eq!(mv_joint(MV { row: 0, col: 3 }), MV_JOINT_HNZVZ as u8);
        assert_eq!(mv_joint(MV { row: -4, col: 0 }), MV_JOINT_HZVNZ as u8);
        assert_eq!(mv_joint(MV { row: 5, col: -2 }), MV_JOINT_HNZVNZ as u8);

        let (cls0, off0) = mv_class_and_offset(7);
        assert_eq!(cls0, MV_CLASS_0 as u8);
        assert_eq!(off0, 7);

        let (cls1, off1) = mv_class_and_offset(16);
        assert_eq!(cls1, MV_CLASS_1 as u8);
        assert_eq!(off1, 0);
    }

    #[test]
    fn get_ref_mv_from_stack_handles_compound_ref_frame_type() {
        let mut ext: MB_MODE_INFO_EXT = unsafe { ::core::mem::zeroed() };
        let comp_refs = [
            LAST_FRAME as MV_REFERENCE_FRAME,
            GOLDEN_FRAME as MV_REFERENCE_FRAME,
        ];
        let rft = unsafe { av1_ref_frame_type(comp_refs.as_ptr()) } as usize;
        assert!(rft >= REF_FRAMES as usize);
        ext.ref_mv_stack[rft][0].this_mv = int_mv {
            as_mv: MV { row: 12, col: -8 },
        };
        ext.ref_mv_stack[rft][0].comp_mv = int_mv {
            as_mv: MV { row: -4, col: 16 },
        };
        let mv0 = unsafe { av1_get_ref_mv_from_stack(0, comp_refs.as_ptr(), 0, &raw const ext) };
        let mv1 = unsafe { av1_get_ref_mv_from_stack(1, comp_refs.as_ptr(), 0, &raw const ext) };
        unsafe {
            assert_eq!((mv0.as_mv.row, mv0.as_mv.col), (12, -8));
            assert_eq!((mv1.as_mv.row, mv1.as_mv.col), (-4, 16));
        }

        let single_refs = [
            LAST_FRAME as MV_REFERENCE_FRAME,
            NONE_FRAME as MV_REFERENCE_FRAME,
        ];
        ext.global_mvs[LAST_FRAME as usize] = int_mv {
            as_mv: MV { row: 2, col: 6 },
        };
        let gm = unsafe { av1_get_ref_mv_from_stack(0, single_refs.as_ptr(), 0, &raw const ext) };
        unsafe {
            assert_eq!((gm.as_mv.row, gm.as_mv.col), (2, 6));
        }
    }

    #[test]
    fn build_nmv_cost_table_initializes_uninit_buffers_symmetrically() {
        let ctx = default_nmv_context();
        let mut mvjoint = [MaybeUninit::<i32>::uninit(); MV_JOINTS as usize];
        let table_len = 2 * MV_MAX as usize + 1;
        let mut row_buf = vec![MaybeUninit::<i32>::uninit(); table_len];
        let mut col_buf = vec![MaybeUninit::<i32>::uninit(); table_len];
        let mut ptrs = [
            unsafe { row_buf.as_mut_ptr().add(MV_MAX as usize).cast::<i32>() },
            unsafe { col_buf.as_mut_ptr().add(MV_MAX as usize).cast::<i32>() },
        ];
        unsafe {
            av1_build_nmv_cost_table(
                mvjoint.as_mut_ptr().cast::<i32>(),
                ptrs.as_mut_ptr(),
                &ctx,
                MV_SUBPEL_HIGH_PRECISION as MvSubpelPrecision,
            );
        }
        // Symmetric sign_cdf ([16384, 0, 0]) yields equal +v and -v costs.
        let center = MV_MAX as usize;
        assert_eq!(unsafe { row_buf[center].assume_init() }, 0);
        for v in [1usize, 8, 9, 16, 17, 100, 8192, MV_MAX as usize] {
            let pos = unsafe { row_buf[center + v].assume_init() };
            let neg = unsafe { row_buf[center - v].assume_init() };
            assert_eq!(pos, neg);
            assert!(pos > 0);
        }
        let joint0 = unsafe { mvjoint[0].assume_init() };
        assert!(joint0 > 0);
    }

    #[test]
    fn update_mv_stats_and_encode_dv_update_cdfs() {
        let mut ctx = default_nmv_context();
        let mv = MV { row: 24, col: -16 };
        let ref_mv = MV { row: 8, col: 0 };
        unsafe {
            av1_update_mv_stats(
                &mv,
                &ref_mv,
                &raw mut ctx,
                MV_SUBPEL_HIGH_PRECISION as MvSubpelPrecision,
            );
        }
        assert_eq!(ctx.joints_cdf[MV_JOINTS as usize], 1);
        assert_eq!(ctx.comps[0].sign_cdf[2], 1);
        assert_eq!(ctx.comps[1].sign_cdf[2], 1);

        let mut out_buf = [0u8; 64];
        let mut w = aom_writer {
            pos: 0,
            buffer: ::core::ptr::null_mut(),
            size: 0,
            ec: od_ec_enc {
                buf: Vec::new(),
                offs: 0,
                low: 0,
                rng: 0,
                cnt: 0,
                error: 0,
            },
            allow_update_cdf: 1,
        };
        aom_start_encode(&mut w, out_buf.as_mut_ptr(), out_buf.len());
        unsafe {
            av1_encode_dv(&raw mut w, &mv, &ref_mv, &raw mut ctx);
        }
        let bits = unsafe { aom_stop_encode(&raw mut w) };
        assert!(bits >= 0);
        assert_eq!(ctx.joints_cdf[MV_JOINTS as usize], 2);
    }
}
