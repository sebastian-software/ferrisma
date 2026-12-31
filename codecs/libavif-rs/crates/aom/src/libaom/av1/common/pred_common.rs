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

// Ported from upstream/aom/av1/common/pred_common.c and pred_common.h.

use crate::av1::common::av1_common_int::get_ref_frame_buf;
use crate::av1::common::filter::av1_extract_interp_filter;
use crate::av1::common::mvref_common::get_relative_dist;
use crate::types::*;

#[forbid(unsafe_code)]
mod core {
    use ::core::mem::MaybeUninit;

    use crate::av1::common::common_data::{
        block_size_high, block_size_wide, max_txsize_rect_lookup, mi_size_high, mi_size_wide,
        num_pels_log2_lookup, tx_size_high, tx_size_wide,
    };
    use crate::platform::c_assert;
    use crate::types::*;

    #[inline]
    fn is_inter(mbmi: &MB_MODE_INFO) -> bool {
        mbmi.use_intrabc() != 0 || i32::from(mbmi.ref_frame[0]) > INTRA_FRAME
    }

    #[inline]
    fn has_second_ref(mbmi: &MB_MODE_INFO) -> bool {
        i32::from(mbmi.ref_frame[1]) > INTRA_FRAME
    }

    #[inline]
    fn has_uni_comp_refs(mbmi: &MB_MODE_INFO) -> bool {
        has_second_ref(mbmi)
            && ((i32::from(mbmi.ref_frame[0]) >= BWDREF_FRAME)
                == (i32::from(mbmi.ref_frame[1]) >= BWDREF_FRAME))
    }

    #[inline]
    fn is_bwd_ref(ref_frame: MV_REFERENCE_FRAME) -> bool {
        (BWDREF_FRAME..=ALTREF_FRAME).contains(&i32::from(ref_frame))
    }

    #[inline]
    fn cmp_ref_counts(a: i32, b: i32) -> i32 {
        if a == b {
            1
        } else if a < b {
            0
        } else {
            2
        }
    }

    #[inline]
    fn palette_add_to_cache(
        cache: &mut [MaybeUninit<u16>],
        n: &mut usize,
        last: &mut Option<u16>,
        val: u16,
    ) {
        if *last == Some(val) {
            return;
        }
        cache[*n].write(val);
        *n += 1;
        *last = Some(val);
    }

    pub(super) fn palette_cache(
        above_colors: &[u16],
        left_colors: &[u16],
        cache: &mut [MaybeUninit<u16>],
    ) -> i32 {
        let mut above_idx = 0usize;
        let mut left_idx = 0usize;
        let mut n = 0usize;
        let mut last = None;

        while above_idx < above_colors.len() && left_idx < left_colors.len() {
            let v_above = above_colors[above_idx];
            let v_left = left_colors[left_idx];
            if v_left < v_above {
                palette_add_to_cache(cache, &mut n, &mut last, v_left);
                left_idx += 1;
            } else {
                palette_add_to_cache(cache, &mut n, &mut last, v_above);
                above_idx += 1;
                if v_left == v_above {
                    left_idx += 1;
                }
            }
        }
        for &val in &above_colors[above_idx..] {
            palette_add_to_cache(cache, &mut n, &mut last, val);
        }
        for &val in &left_colors[left_idx..] {
            palette_add_to_cache(cache, &mut n, &mut last, val);
        }
        c_assert!(
            n <= 2 * PALETTE_MAX_SIZE as usize,
            c"n <= 2 * PALETTE_MAX_SIZE",
            c"upstream/aom/av1/common/pred_common.c",
            113,
            c"av1_get_palette_cache"
        );
        n as i32
    }

    #[inline]
    pub(super) fn palette_neighbor_colors(mbmi: Option<&MB_MODE_INFO>, plane: i32) -> &[u16] {
        let Some(mi) = mbmi else {
            return &[];
        };
        let n = mi.palette_mode_info.palette_size[usize::from(plane != 0)] as usize;
        if n == 0 {
            return &[];
        }
        let start = (plane * PALETTE_MAX_SIZE) as usize;
        &mi.palette_mode_info.palette_colors[start..start + n]
    }

    pub(super) fn intra_inter_context(
        above: Option<&MB_MODE_INFO>,
        left: Option<&MB_MODE_INFO>,
    ) -> i32 {
        match (above, left) {
            (Some(a), Some(l)) => {
                let above_intra = !is_inter(a);
                let left_intra = !is_inter(l);
                if left_intra && above_intra {
                    3
                } else {
                    i32::from(left_intra || above_intra)
                }
            }
            (Some(edge), None) | (None, Some(edge)) => 2 * i32::from(!is_inter(edge)),
            (None, None) => 0,
        }
    }

    pub(super) fn reference_mode_context(
        above: Option<&MB_MODE_INFO>,
        left: Option<&MB_MODE_INFO>,
    ) -> i32 {
        let ctx = match (above, left) {
            (Some(a), Some(l)) => {
                if !has_second_ref(a) && !has_second_ref(l) {
                    i32::from(is_bwd_ref(a.ref_frame[0]) ^ is_bwd_ref(l.ref_frame[0]))
                } else if !has_second_ref(a) {
                    2 + i32::from(is_bwd_ref(a.ref_frame[0]) || !is_inter(a))
                } else if !has_second_ref(l) {
                    2 + i32::from(is_bwd_ref(l.ref_frame[0]) || !is_inter(l))
                } else {
                    4
                }
            }
            (Some(edge), None) | (None, Some(edge)) => {
                if !has_second_ref(edge) {
                    i32::from(is_bwd_ref(edge.ref_frame[0]))
                } else {
                    3
                }
            }
            (None, None) => 1,
        };
        c_assert!(
            (0..5).contains(&ctx),
            c"ctx >= 0 && ctx < COMP_INTER_CONTEXTS",
            c"upstream/aom/av1/common/pred_common.c",
            183,
            c"av1_get_reference_mode_context"
        );
        ctx
    }

    pub(super) fn comp_reference_type_context(
        above: Option<&MB_MODE_INFO>,
        left: Option<&MB_MODE_INFO>,
    ) -> i32 {
        let pred_context = match (above, left) {
            (Some(a), Some(l)) => {
                let above_intra = !is_inter(a);
                let left_intra = !is_inter(l);
                if above_intra && left_intra {
                    2
                } else if above_intra || left_intra {
                    let inter_mbmi = if above_intra { l } else { a };
                    if !has_second_ref(inter_mbmi) {
                        2
                    } else {
                        1 + 2 * i32::from(has_uni_comp_refs(inter_mbmi))
                    }
                } else {
                    let a_sg = !has_second_ref(a);
                    let l_sg = !has_second_ref(l);
                    let frfa = a.ref_frame[0];
                    let frfl = l.ref_frame[0];
                    if a_sg && l_sg {
                        1 + 2 * i32::from(is_bwd_ref(frfa) == is_bwd_ref(frfl))
                    } else if l_sg || a_sg {
                        let uni_rfc = if a_sg {
                            has_uni_comp_refs(l)
                        } else {
                            has_uni_comp_refs(a)
                        };
                        if !uni_rfc {
                            1
                        } else {
                            3 + i32::from(is_bwd_ref(frfa) == is_bwd_ref(frfl))
                        }
                    } else {
                        let a_uni = has_uni_comp_refs(a);
                        let l_uni = has_uni_comp_refs(l);
                        if !a_uni && !l_uni {
                            0
                        } else if !a_uni || !l_uni {
                            2
                        } else {
                            3 + i32::from(
                                (i32::from(frfa) == BWDREF_FRAME)
                                    == (i32::from(frfl) == BWDREF_FRAME),
                            )
                        }
                    }
                }
            }
            (Some(edge), None) | (None, Some(edge)) => {
                if !is_inter(edge) || !has_second_ref(edge) {
                    2
                } else {
                    4 * i32::from(has_uni_comp_refs(edge))
                }
            }
            (None, None) => 2,
        };
        c_assert!(
            (0..5).contains(&pred_context),
            c"pred_context >= 0 && pred_context < COMP_REF_TYPE_CONTEXTS",
            c"upstream/aom/av1/common/pred_common.c",
            253,
            c"av1_get_comp_reference_type_context"
        );
        pred_context
    }

    pub(super) fn pred_context_fwd_vs_bwd(ref_counts: &[u8; 8]) -> i32 {
        let frf_count = i32::from(ref_counts[LAST_FRAME as usize])
            + i32::from(ref_counts[LAST2_FRAME as usize])
            + i32::from(ref_counts[LAST3_FRAME as usize])
            + i32::from(ref_counts[GOLDEN_FRAME as usize]);
        let brf_count = i32::from(ref_counts[BWDREF_FRAME as usize])
            + i32::from(ref_counts[ALTREF2_FRAME as usize])
            + i32::from(ref_counts[ALTREF_FRAME as usize]);
        cmp_ref_counts(frf_count, brf_count)
    }

    pub(super) fn pred_context_uni_comp_ref_p1(ref_counts: &[u8; 8]) -> i32 {
        let last2_count = i32::from(ref_counts[LAST2_FRAME as usize]);
        let last3_or_gld_count = i32::from(ref_counts[LAST3_FRAME as usize])
            + i32::from(ref_counts[GOLDEN_FRAME as usize]);
        cmp_ref_counts(last2_count, last3_or_gld_count)
    }

    pub(super) fn pred_context_ll2_or_l3gld(ref_counts: &[u8; 8]) -> i32 {
        let last_last2_count = i32::from(ref_counts[LAST_FRAME as usize])
            + i32::from(ref_counts[LAST2_FRAME as usize]);
        let last3_gld_count = i32::from(ref_counts[LAST3_FRAME as usize])
            + i32::from(ref_counts[GOLDEN_FRAME as usize]);
        cmp_ref_counts(last_last2_count, last3_gld_count)
    }

    pub(super) fn pred_context_last_or_last2(ref_counts: &[u8; 8]) -> i32 {
        cmp_ref_counts(
            i32::from(ref_counts[LAST_FRAME as usize]),
            i32::from(ref_counts[LAST2_FRAME as usize]),
        )
    }

    pub(super) fn pred_context_last3_or_gld(ref_counts: &[u8; 8]) -> i32 {
        cmp_ref_counts(
            i32::from(ref_counts[LAST3_FRAME as usize]),
            i32::from(ref_counts[GOLDEN_FRAME as usize]),
        )
    }

    pub(super) fn pred_context_brfarf2_or_arf(ref_counts: &[u8; 8]) -> i32 {
        let brfarf2_count = i32::from(ref_counts[BWDREF_FRAME as usize])
            + i32::from(ref_counts[ALTREF2_FRAME as usize]);
        let arf_count = i32::from(ref_counts[ALTREF_FRAME as usize]);
        cmp_ref_counts(brfarf2_count, arf_count)
    }

    pub(super) fn pred_context_brf_or_arf2(ref_counts: &[u8; 8]) -> i32 {
        cmp_ref_counts(
            i32::from(ref_counts[BWDREF_FRAME as usize]),
            i32::from(ref_counts[ALTREF2_FRAME as usize]),
        )
    }

    #[inline]
    pub(super) fn palette_bsize_ctx(bsize: BLOCK_SIZE) -> i32 {
        c_assert!(
            (bsize as i32) < BLOCK_SIZES_ALL as i32,
            c"bsize < BLOCK_SIZES_ALL",
            c"upstream/aom/av1/common/pred_common.h",
            193,
            c"av1_get_palette_bsize_ctx"
        );
        i32::from(num_pels_log2_lookup[bsize as usize])
            - i32::from(num_pels_log2_lookup[BLOCK_8X8 as usize])
    }

    #[inline]
    pub(super) fn palette_mode_ctx(
        above: Option<&MB_MODE_INFO>,
        left: Option<&MB_MODE_INFO>,
    ) -> i32 {
        let above_has = above.map_or(0, |m| i32::from(m.palette_mode_info.palette_size[0] > 0));
        let left_has = left.map_or(0, |m| i32::from(m.palette_mode_info.palette_size[0] > 0));
        above_has + left_has
    }

    #[inline]
    pub(super) fn pred_context_seg_id(
        above: Option<&MB_MODE_INFO>,
        left: Option<&MB_MODE_INFO>,
    ) -> u8 {
        let above_sip = above.map_or(0, |m| i32::from(m.seg_id_predicted()));
        let left_sip = left.map_or(0, |m| i32::from(m.seg_id_predicted()));
        (above_sip + left_sip) as u8
    }

    #[inline]
    pub(super) fn skip_mode_context(
        above: Option<&MB_MODE_INFO>,
        left: Option<&MB_MODE_INFO>,
    ) -> i32 {
        let above_skip = above.map_or(0, |m| i32::from(m.skip_mode()));
        let left_skip = left.map_or(0, |m| i32::from(m.skip_mode()));
        above_skip + left_skip
    }

    #[inline]
    pub(super) fn skip_txfm_context(
        above: Option<&MB_MODE_INFO>,
        left: Option<&MB_MODE_INFO>,
    ) -> i32 {
        let above_skip = above.map_or(0, |m| i32::from(m.skip_txfm));
        let left_skip = left.map_or(0, |m| i32::from(m.skip_txfm));
        above_skip + left_skip
    }

    #[inline]
    pub(super) fn segment_id_bounds(
        mi_rows: i32,
        mi_cols: i32,
        bsize: BLOCK_SIZE,
        mi_row: i32,
        mi_col: i32,
    ) -> (usize, usize) {
        let bw = i32::from(mi_size_wide[bsize as usize]);
        let bh = i32::from(mi_size_high[bsize as usize]);
        let xmis = (mi_cols - mi_col).min(bw).max(0) as usize;
        let ymis = (mi_rows - mi_row).min(bh).max(0) as usize;
        (xmis, ymis)
    }

    #[inline]
    pub(super) fn segment_id_min_row(mut seg_id: u8, row: &[u8]) -> u8 {
        for &v in row {
            if v < seg_id {
                seg_id = v;
            }
        }
        seg_id
    }

    #[inline]
    pub(super) fn segment_id_finish(seg_id: u8) -> u8 {
        c_assert!(
            (seg_id as i32) < MAX_SEGMENTS,
            c"segment_id < MAX_SEGMENTS",
            c"upstream/aom/av1/common/pred_common.h",
            44,
            c"get_segment_id"
        );
        seg_id
    }

    #[inline]
    pub(super) fn spatial_seg_step(skip_over4x4: i32) -> i32 {
        if skip_over4x4 != 0 {
            2
        } else {
            1
        }
    }

    #[inline]
    pub(super) fn spatial_seg_pred_from_neighbors(
        prev_ul: u8,
        prev_u: u8,
        prev_l: u8,
    ) -> (u8, i32) {
        c_assert!(
            prev_ul == u8::MAX || (prev_u != u8::MAX && prev_l != u8::MAX),
            c"IMPLIES(prev_ul != UINT8_MAX, prev_u != UINT8_MAX && prev_l != UINT8_MAX)",
            c"upstream/aom/av1/common/pred_common.h",
            73,
            c"av1_get_spatial_seg_pred"
        );
        let cdf_index = if prev_ul == u8::MAX {
            0
        } else if prev_ul == prev_u && prev_ul == prev_l {
            2
        } else if prev_ul == prev_u || prev_ul == prev_l || prev_u == prev_l {
            1
        } else {
            0
        };
        let pred = if prev_u == u8::MAX {
            if prev_l == u8::MAX {
                0
            } else {
                prev_l
            }
        } else if prev_l == u8::MAX {
            prev_u
        } else if prev_ul == prev_u {
            prev_u
        } else {
            prev_l
        };
        (pred, cdf_index)
    }

    #[inline]
    pub(super) fn comp_group_idx_context(
        above: Option<&MB_MODE_INFO>,
        left: Option<&MB_MODE_INFO>,
    ) -> i32 {
        let mut above_ctx = 0;
        let mut left_ctx = 0;
        if let Some(a) = above {
            if has_second_ref(a) {
                above_ctx = i32::from(a.comp_group_idx());
            } else if i32::from(a.ref_frame[0]) == ALTREF_FRAME {
                above_ctx = 3;
            }
        }
        if let Some(l) = left {
            if has_second_ref(l) {
                left_ctx = i32::from(l.comp_group_idx());
            } else if i32::from(l.ref_frame[0]) == ALTREF_FRAME {
                left_ctx = 3;
            }
        }
        (above_ctx + left_ctx).min(5)
    }

    #[inline]
    pub(super) fn comp_index_context(
        fwd: i32,
        bck: i32,
        above: Option<&MB_MODE_INFO>,
        left: Option<&MB_MODE_INFO>,
    ) -> i32 {
        let mut above_ctx = 0;
        let mut left_ctx = 0;
        let offset = i32::from(fwd == bck);
        if let Some(a) = above {
            if has_second_ref(a) {
                above_ctx = i32::from(a.compound_idx());
            } else if i32::from(a.ref_frame[0]) == ALTREF_FRAME {
                above_ctx = 1;
            }
        }
        if let Some(l) = left {
            if has_second_ref(l) {
                left_ctx = i32::from(l.compound_idx());
            } else if i32::from(l.ref_frame[0]) == ALTREF_FRAME {
                left_ctx = 1;
            }
        }
        above_ctx + left_ctx + 3 * offset
    }

    #[inline]
    pub(super) fn spatial_seg_coords(
        up: bool,
        left: bool,
        mi_row: i32,
        mi_col: i32,
        skip_over4x4: i32,
    ) -> [Option<(i32, i32)>; 3] {
        let s = spatial_seg_step(skip_over4x4);
        [
            (up && left).then_some((mi_row - s, mi_col - s)),
            up.then_some((mi_row - s, mi_col)),
            left.then_some((mi_row, mi_col - s)),
        ]
    }

    #[inline]
    pub(super) fn pred_context_switchable_interp_rf(
        rf: [MV_REFERENCE_FRAME; 2],
        left: Option<([MV_REFERENCE_FRAME; 2], InterpFilter)>,
        above: Option<([MV_REFERENCE_FRAME; 2], InterpFilter)>,
        dir: i32,
    ) -> i32 {
        let ctx_offset =
            i32::from(i32::from(rf[1]) > INTRA_FRAME) * (SWITCHABLE_FILTERS as i32 + 1);
        c_assert!(
            dir == 0 || dir == 1,
            c"dir == 0 || dir == 1",
            c"upstream/aom/av1/common/pred_common.c",
            34,
            c"av1_get_pred_context_switchable_interp"
        );
        let r0 = rf[0];
        let mut ctx = ctx_offset + (dir & 0x1) * ((SWITCHABLE_FILTERS as i32 + 1) * 2);
        let lt = left.map_or(SWITCHABLE_FILTERS as i32, |(m, f)| {
            if m[0] == r0 || m[1] == r0 {
                f as i32
            } else {
                SWITCHABLE_FILTERS as i32
            }
        });
        let at = above.map_or(SWITCHABLE_FILTERS as i32, |(m, f)| {
            if m[0] == r0 || m[1] == r0 {
                f as i32
            } else {
                SWITCHABLE_FILTERS as i32
            }
        });
        if lt == at {
            ctx += lt;
        } else if lt == SWITCHABLE_FILTERS as i32 {
            c_assert!(
                at != SWITCHABLE_FILTERS as i32,
                c"above_type != SWITCHABLE_FILTERS",
                c"upstream/aom/av1/common/pred_common.c",
                54,
                c"av1_get_pred_context_switchable_interp"
            );
            ctx += at;
        } else if at == SWITCHABLE_FILTERS as i32 {
            c_assert!(
                lt != SWITCHABLE_FILTERS as i32,
                c"left_type != SWITCHABLE_FILTERS",
                c"upstream/aom/av1/common/pred_common.c",
                57,
                c"av1_get_pred_context_switchable_interp"
            );
            ctx += lt;
        } else {
            ctx += SWITCHABLE_FILTERS as i32;
        }
        ctx
    }

    #[inline]
    pub(super) fn tx_size_context_vals(
        bsize: BLOCK_SIZE,
        above: Option<(bool, BLOCK_SIZE, u8)>,
        left: Option<(bool, BLOCK_SIZE, u8)>,
    ) -> i32 {
        let max_tx = max_txsize_rect_lookup[bsize as usize];
        let (mw, mh) = (tx_size_wide[max_tx as usize], tx_size_high[max_tx as usize]);
        let a = above.map_or(0, |(inter, bs, tc)| {
            i32::from(
                if inter {
                    i32::from(block_size_wide[bs as usize])
                } else {
                    i32::from(tc)
                } >= mw,
            )
        });
        let l = left.map_or(0, |(inter, bs, tc)| {
            i32::from(
                if inter {
                    i32::from(block_size_high[bs as usize])
                } else {
                    i32::from(tc)
                } >= mh,
            )
        });
        a + l
    }

    #[cfg(test)]
    #[inline]
    pub(super) fn tx_size_context(
        mbmi: &MB_MODE_INFO,
        above: Option<(&MB_MODE_INFO, u8)>,
        left: Option<(&MB_MODE_INFO, u8)>,
    ) -> i32 {
        let max_tx_size = max_txsize_rect_lookup[mbmi.bsize as usize];
        let max_tx_wide = tx_size_wide[max_tx_size as usize];
        let max_tx_high = tx_size_high[max_tx_size as usize];

        let above_ctx = above.map(|(a_mi, txfm_ctx)| {
            if is_inter(a_mi) {
                i32::from(i32::from(block_size_wide[a_mi.bsize as usize]) >= max_tx_wide)
            } else {
                i32::from(i32::from(txfm_ctx) >= max_tx_wide)
            }
        });
        let left_ctx = left.map(|(l_mi, txfm_ctx)| {
            if is_inter(l_mi) {
                i32::from(i32::from(block_size_high[l_mi.bsize as usize]) >= max_tx_high)
            } else {
                i32::from(i32::from(txfm_ctx) >= max_tx_high)
            }
        });
        above_ctx.unwrap_or(0) + left_ctx.unwrap_or(0)
    }
}

// SAFETY: caller guarantees `xd` is valid and `xd.mi` points to a valid `MB_MODE_INFO` pointer;
// neighbor pointers at `-1` and `-mi_stride` are valid when `left_available`/`up_available`.
pub unsafe extern "C-unwind" fn av1_get_pred_context_switchable_interp(
    xd: *const MACROBLOCKD,
    dir: i32,
) -> i32 {
    let (mi, ms) = ((*xd).mi, (*xd).mi_stride as isize);
    let rd = |o: isize| {
        let p = *mi.offset(o);
        (
            (*p).ref_frame,
            av1_extract_interp_filter((*p).interp_filters, dir & 1),
        )
    };
    let (l, a) = (
        (*xd).left_available.then(|| rd(-1)),
        (*xd).up_available.then(|| rd(-ms)),
    );
    core::pred_context_switchable_interp_rf((**mi).ref_frame, l, a, dir)
}

// SAFETY: caller guarantees `xd` is valid, any non-null `above_mbmi`/`left_mbmi`
// are valid, and `cache` is writable for `above_n + left_n` `u16`s when non-empty.
pub unsafe extern "C-unwind" fn av1_get_palette_cache(
    xd: *const MACROBLOCKD,
    plane: i32,
    cache: *mut u16,
) -> i32 {
    let a = if (-((*xd).mb_to_top_edge) >> 3) % (1 << MIN_SB_SIZE_LOG2) != 0 {
        (*xd).above_mbmi.as_ref()
    } else {
        None
    };
    let (ac, lc) = (
        core::palette_neighbor_colors(a, plane),
        core::palette_neighbor_colors((*xd).left_mbmi.as_ref(), plane),
    );
    let n = ac.len() + lc.len();
    if n == 0 {
        0
    } else {
        core::palette_cache(ac, lc, ::core::slice::from_raw_parts_mut(cache.cast(), n))
    }
}

// SAFETY: caller guarantees `xd` is valid, and `above_mbmi`/`left_mbmi` are valid when available.
pub unsafe extern "C-unwind" fn av1_get_intra_inter_context(xd: *const MACROBLOCKD) -> i32 {
    core::intra_inter_context(
        (*xd).up_available.then(|| &*(*xd).above_mbmi),
        (*xd).left_available.then(|| &*(*xd).left_mbmi),
    )
}

// SAFETY: caller guarantees `xd` is valid, and `above_mbmi`/`left_mbmi` are valid when available.
pub unsafe extern "C-unwind" fn av1_get_reference_mode_context(xd: *const MACROBLOCKD) -> i32 {
    core::reference_mode_context(
        (*xd).up_available.then(|| &*(*xd).above_mbmi),
        (*xd).left_available.then(|| &*(*xd).left_mbmi),
    )
}

// SAFETY: caller guarantees `xd` is valid, and `above_mbmi`/`left_mbmi` are valid when available.
pub unsafe extern "C-unwind" fn av1_get_comp_reference_type_context(xd: *const MACROBLOCKD) -> i32 {
    core::comp_reference_type_context(
        (*xd).up_available.then(|| &*(*xd).above_mbmi),
        (*xd).left_available.then(|| &*(*xd).left_mbmi),
    )
}

// SAFETY: caller guarantees `xd` points to a valid `MACROBLOCKD`.
pub unsafe extern "C-unwind" fn av1_get_pred_context_uni_comp_ref_p(xd: *const MACROBLOCKD) -> i32 {
    core::pred_context_fwd_vs_bwd(&(*xd).neighbors_ref_counts)
}

// SAFETY: caller guarantees `xd` points to a valid `MACROBLOCKD`.
pub unsafe extern "C-unwind" fn av1_get_pred_context_uni_comp_ref_p1(
    xd: *const MACROBLOCKD,
) -> i32 {
    core::pred_context_uni_comp_ref_p1(&(*xd).neighbors_ref_counts)
}

// SAFETY: caller guarantees `xd` points to a valid `MACROBLOCKD`.
pub unsafe extern "C-unwind" fn av1_get_pred_context_uni_comp_ref_p2(
    xd: *const MACROBLOCKD,
) -> i32 {
    core::pred_context_last3_or_gld(&(*xd).neighbors_ref_counts)
}

// SAFETY: caller guarantees `xd` points to a valid `MACROBLOCKD`.
pub unsafe extern "C-unwind" fn av1_get_pred_context_comp_ref_p(xd: *const MACROBLOCKD) -> i32 {
    core::pred_context_ll2_or_l3gld(&(*xd).neighbors_ref_counts)
}

// SAFETY: caller guarantees `xd` points to a valid `MACROBLOCKD`.
pub unsafe extern "C-unwind" fn av1_get_pred_context_comp_ref_p1(xd: *const MACROBLOCKD) -> i32 {
    core::pred_context_last_or_last2(&(*xd).neighbors_ref_counts)
}

// SAFETY: caller guarantees `xd` points to a valid `MACROBLOCKD`.
pub unsafe extern "C-unwind" fn av1_get_pred_context_comp_ref_p2(xd: *const MACROBLOCKD) -> i32 {
    core::pred_context_last3_or_gld(&(*xd).neighbors_ref_counts)
}

// SAFETY: caller guarantees `xd` points to a valid `MACROBLOCKD`.
pub unsafe extern "C-unwind" fn av1_get_pred_context_comp_bwdref_p(xd: *const MACROBLOCKD) -> i32 {
    core::pred_context_brfarf2_or_arf(&(*xd).neighbors_ref_counts)
}

// SAFETY: caller guarantees `xd` points to a valid `MACROBLOCKD`.
pub unsafe extern "C-unwind" fn av1_get_pred_context_comp_bwdref_p1(xd: *const MACROBLOCKD) -> i32 {
    core::pred_context_brf_or_arf2(&(*xd).neighbors_ref_counts)
}

// SAFETY: caller guarantees `xd` points to a valid `MACROBLOCKD`.
pub unsafe extern "C-unwind" fn av1_get_pred_context_single_ref_p1(xd: *const MACROBLOCKD) -> i32 {
    core::pred_context_fwd_vs_bwd(&(*xd).neighbors_ref_counts)
}

// SAFETY: caller guarantees `xd` points to a valid `MACROBLOCKD`.
pub unsafe extern "C-unwind" fn av1_get_pred_context_single_ref_p2(xd: *const MACROBLOCKD) -> i32 {
    core::pred_context_brfarf2_or_arf(&(*xd).neighbors_ref_counts)
}

// SAFETY: caller guarantees `xd` points to a valid `MACROBLOCKD`.
pub unsafe extern "C-unwind" fn av1_get_pred_context_single_ref_p3(xd: *const MACROBLOCKD) -> i32 {
    core::pred_context_ll2_or_l3gld(&(*xd).neighbors_ref_counts)
}

// SAFETY: caller guarantees `xd` points to a valid `MACROBLOCKD`.
pub unsafe extern "C-unwind" fn av1_get_pred_context_single_ref_p4(xd: *const MACROBLOCKD) -> i32 {
    core::pred_context_last_or_last2(&(*xd).neighbors_ref_counts)
}

// SAFETY: caller guarantees `xd` points to a valid `MACROBLOCKD`.
pub unsafe extern "C-unwind" fn av1_get_pred_context_single_ref_p5(xd: *const MACROBLOCKD) -> i32 {
    core::pred_context_last3_or_gld(&(*xd).neighbors_ref_counts)
}

// SAFETY: caller guarantees `xd` points to a valid `MACROBLOCKD`.
pub unsafe extern "C-unwind" fn av1_get_pred_context_single_ref_p6(xd: *const MACROBLOCKD) -> i32 {
    core::pred_context_brf_or_arf2(&(*xd).neighbors_ref_counts)
}

// SAFETY: caller guarantees `xd` and `xd.tile_ctx` are valid, and `above_mbmi`/`left_mbmi` when available.
#[inline]
pub(crate) unsafe extern "C-unwind" fn av1_get_comp_reference_type_cdf(
    xd: *const MACROBLOCKD,
) -> *mut aom_cdf_prob {
    let c = av1_get_comp_reference_type_context(xd) as usize;
    (&raw mut (*(*xd).tile_ctx).comp_ref_type_cdf[c]).cast()
}

#[inline]
pub(crate) extern "C-unwind" fn av1_get_palette_bsize_ctx(bsize: BLOCK_SIZE) -> i32 {
    core::palette_bsize_ctx(bsize)
}

// SAFETY: caller guarantees `xd` is valid and any non-null `above_mbmi`/`left_mbmi` are valid.
#[inline]
pub(crate) unsafe extern "C-unwind" fn av1_get_palette_mode_ctx(xd: *const MACROBLOCKD) -> i32 {
    core::palette_mode_ctx((*xd).above_mbmi.as_ref(), (*xd).left_mbmi.as_ref())
}

// SAFETY: caller guarantees `xd` and `xd.tile_ctx` are valid.
#[inline]
pub(crate) unsafe extern "C-unwind" fn av1_get_pred_cdf_comp_bwdref_p(
    xd: *const MACROBLOCKD,
) -> *mut aom_cdf_prob {
    let c = av1_get_pred_context_comp_bwdref_p(xd) as usize;
    (&raw mut (*(*xd).tile_ctx).comp_bwdref_cdf[c][0]).cast()
}

// SAFETY: caller guarantees `xd` and `xd.tile_ctx` are valid.
#[inline]
pub(crate) unsafe extern "C-unwind" fn av1_get_pred_cdf_comp_bwdref_p1(
    xd: *const MACROBLOCKD,
) -> *mut aom_cdf_prob {
    let c = av1_get_pred_context_comp_bwdref_p1(xd) as usize;
    (&raw mut (*(*xd).tile_ctx).comp_bwdref_cdf[c][1]).cast()
}

// SAFETY: caller guarantees `xd` and `xd.tile_ctx` are valid.
#[inline]
pub(crate) unsafe extern "C-unwind" fn av1_get_pred_cdf_comp_ref_p(
    xd: *const MACROBLOCKD,
) -> *mut aom_cdf_prob {
    let c = av1_get_pred_context_comp_ref_p(xd) as usize;
    (&raw mut (*(*xd).tile_ctx).comp_ref_cdf[c][0]).cast()
}

// SAFETY: caller guarantees `xd` and `xd.tile_ctx` are valid.
#[inline]
pub(crate) unsafe extern "C-unwind" fn av1_get_pred_cdf_comp_ref_p1(
    xd: *const MACROBLOCKD,
) -> *mut aom_cdf_prob {
    let c = av1_get_pred_context_comp_ref_p1(xd) as usize;
    (&raw mut (*(*xd).tile_ctx).comp_ref_cdf[c][1]).cast()
}

// SAFETY: caller guarantees `xd` and `xd.tile_ctx` are valid.
#[inline]
pub(crate) unsafe extern "C-unwind" fn av1_get_pred_cdf_comp_ref_p2(
    xd: *const MACROBLOCKD,
) -> *mut aom_cdf_prob {
    let c = av1_get_pred_context_comp_ref_p2(xd) as usize;
    (&raw mut (*(*xd).tile_ctx).comp_ref_cdf[c][2]).cast()
}

// SAFETY: caller guarantees `xd` and `xd.tile_ctx` are valid.
#[inline]
pub(crate) unsafe extern "C-unwind" fn av1_get_pred_cdf_single_ref_p1(
    xd: *const MACROBLOCKD,
) -> *mut aom_cdf_prob {
    let c = av1_get_pred_context_single_ref_p1(xd) as usize;
    (&raw mut (*(*xd).tile_ctx).single_ref_cdf[c][0]).cast()
}

// SAFETY: caller guarantees `xd` and `xd.tile_ctx` are valid.
#[inline]
pub(crate) unsafe extern "C-unwind" fn av1_get_pred_cdf_single_ref_p2(
    xd: *const MACROBLOCKD,
) -> *mut aom_cdf_prob {
    let c = av1_get_pred_context_single_ref_p2(xd) as usize;
    (&raw mut (*(*xd).tile_ctx).single_ref_cdf[c][1]).cast()
}

// SAFETY: caller guarantees `xd` and `xd.tile_ctx` are valid.
#[inline]
pub(crate) unsafe extern "C-unwind" fn av1_get_pred_cdf_single_ref_p3(
    xd: *const MACROBLOCKD,
) -> *mut aom_cdf_prob {
    let c = av1_get_pred_context_single_ref_p3(xd) as usize;
    (&raw mut (*(*xd).tile_ctx).single_ref_cdf[c][2]).cast()
}

// SAFETY: caller guarantees `xd` and `xd.tile_ctx` are valid.
#[inline]
pub(crate) unsafe extern "C-unwind" fn av1_get_pred_cdf_single_ref_p4(
    xd: *const MACROBLOCKD,
) -> *mut aom_cdf_prob {
    let c = av1_get_pred_context_single_ref_p4(xd) as usize;
    (&raw mut (*(*xd).tile_ctx).single_ref_cdf[c][3]).cast()
}

// SAFETY: caller guarantees `xd` and `xd.tile_ctx` are valid.
#[inline]
pub(crate) unsafe extern "C-unwind" fn av1_get_pred_cdf_single_ref_p5(
    xd: *const MACROBLOCKD,
) -> *mut aom_cdf_prob {
    let c = av1_get_pred_context_single_ref_p5(xd) as usize;
    (&raw mut (*(*xd).tile_ctx).single_ref_cdf[c][4]).cast()
}

// SAFETY: caller guarantees `xd` and `xd.tile_ctx` are valid.
#[inline]
pub(crate) unsafe extern "C-unwind" fn av1_get_pred_cdf_single_ref_p6(
    xd: *const MACROBLOCKD,
) -> *mut aom_cdf_prob {
    let c = av1_get_pred_context_single_ref_p6(xd) as usize;
    (&raw mut (*(*xd).tile_ctx).single_ref_cdf[c][5]).cast()
}

// SAFETY: caller guarantees `xd` and `xd.tile_ctx` are valid.
#[inline]
pub(crate) unsafe extern "C-unwind" fn av1_get_pred_cdf_uni_comp_ref_p(
    xd: *const MACROBLOCKD,
) -> *mut aom_cdf_prob {
    let c = av1_get_pred_context_uni_comp_ref_p(xd) as usize;
    (&raw mut (*(*xd).tile_ctx).uni_comp_ref_cdf[c][0]).cast()
}

// SAFETY: caller guarantees `xd` and `xd.tile_ctx` are valid.
#[inline]
pub(crate) unsafe extern "C-unwind" fn av1_get_pred_cdf_uni_comp_ref_p1(
    xd: *const MACROBLOCKD,
) -> *mut aom_cdf_prob {
    let c = av1_get_pred_context_uni_comp_ref_p1(xd) as usize;
    (&raw mut (*(*xd).tile_ctx).uni_comp_ref_cdf[c][1]).cast()
}

// SAFETY: caller guarantees `xd` and `xd.tile_ctx` are valid.
#[inline]
pub(crate) unsafe extern "C-unwind" fn av1_get_pred_cdf_uni_comp_ref_p2(
    xd: *const MACROBLOCKD,
) -> *mut aom_cdf_prob {
    let c = av1_get_pred_context_uni_comp_ref_p2(xd) as usize;
    (&raw mut (*(*xd).tile_ctx).uni_comp_ref_cdf[c][2]).cast()
}

// SAFETY: caller guarantees `xd` is valid and any non-null `above_mbmi`/`left_mbmi` are valid.
#[inline]
pub(crate) unsafe extern "C-unwind" fn av1_get_pred_context_seg_id(xd: *const MACROBLOCKD) -> u8 {
    core::pred_context_seg_id((*xd).above_mbmi.as_ref(), (*xd).left_mbmi.as_ref())
}

// SAFETY: caller guarantees `xd` and `xd.tile_ctx` are valid, and `above_mbmi`/`left_mbmi` when available.
#[inline]
pub(crate) unsafe extern "C-unwind" fn av1_get_reference_mode_cdf(
    xd: *const MACROBLOCKD,
) -> *mut aom_cdf_prob {
    let c = av1_get_reference_mode_context(xd) as usize;
    (&raw mut (*(*xd).tile_ctx).comp_inter_cdf[c]).cast()
}

// SAFETY: caller guarantees `xd` is valid and any non-null `above_mbmi`/`left_mbmi` are valid.
#[inline]
pub(crate) unsafe extern "C-unwind" fn av1_get_skip_mode_context(xd: *const MACROBLOCKD) -> i32 {
    core::skip_mode_context((*xd).above_mbmi.as_ref(), (*xd).left_mbmi.as_ref())
}

// SAFETY: caller guarantees `xd` is valid and any non-null `above_mbmi`/`left_mbmi` are valid.
#[inline]
pub(crate) unsafe extern "C-unwind" fn av1_get_skip_txfm_context(xd: *const MACROBLOCKD) -> i32 {
    core::skip_txfm_context((*xd).above_mbmi.as_ref(), (*xd).left_mbmi.as_ref())
}

// SAFETY: caller guarantees `cm`, `cm.cur_frame`, and `xd` are valid, `cdf_index` is writable,
// and each available neighbor cell in `cm.cur_frame.seg_map` is valid with no concurrent writers.
#[inline]
pub(crate) unsafe extern "C-unwind" fn av1_get_spatial_seg_pred(
    cm: *const AV1_COMMON,
    xd: *const MACROBLOCKD,
    cdf_index: *mut i32,
    skip_over4x4: i32,
) -> u8 {
    let (sm, mp) = ((*(*cm).cur_frame).seg_map, &raw const (*cm).mi_params);
    let cs = core::spatial_seg_coords(
        (*xd).up_available,
        (*xd).left_available,
        (*xd).mi_row,
        (*xd).mi_col,
        skip_over4x4,
    );
    let p = cs.map(|c| {
        c.map_or(u8::MAX, |(r, col)| {
            get_segment_id(mp, sm, BLOCK_4X4, r, col)
        })
    });
    let (pred, idx) = core::spatial_seg_pred_from_neighbors(p[0], p[1], p[2]);
    cdf_index.write(idx);
    pred
}

// SAFETY: caller guarantees `xd` is valid and any non-null `above_mbmi`/`left_mbmi` are valid.
#[inline]
pub(crate) unsafe extern "C-unwind" fn get_comp_group_idx_context(xd: *const MACROBLOCKD) -> i32 {
    core::comp_group_idx_context((*xd).above_mbmi.as_ref(), (*xd).left_mbmi.as_ref())
}

// SAFETY: caller guarantees `cm`, `cm.cur_frame`, `cm.seq_params`, `xd`, and `*xd.mi` are valid,
// and any non-null `above_mbmi`/`left_mbmi` point to valid `MB_MODE_INFO` structs.
#[inline]
pub(crate) unsafe extern "C-unwind" fn get_comp_index_context(
    cm: *const AV1_COMMON,
    xd: *const MACROBLOCKD,
) -> i32 {
    let rf = (**(*xd).mi).ref_frame;
    let (bb, fb) = (get_ref_frame_buf(cm, rf[0]), get_ref_frame_buf(cm, rf[1]));
    let (cur, oh) = (
        (*(*cm).cur_frame).order_hint as i32,
        &raw const (*(*cm).seq_params).order_hint_info,
    );
    let (bi, fi) = (
        if bb.is_null() {
            0
        } else {
            (*bb).order_hint as i32
        },
        if fb.is_null() {
            0
        } else {
            (*fb).order_hint as i32
        },
    );
    let (fwd, bck) = (
        get_relative_dist(oh, fi, cur).wrapping_abs(),
        get_relative_dist(oh, cur, bi).wrapping_abs(),
    );
    core::comp_index_context(
        fwd,
        bck,
        (*xd).above_mbmi.as_ref(),
        (*xd).left_mbmi.as_ref(),
    )
}

// SAFETY: caller guarantees `mp` is valid and the clipped block's rows in `seg_ids`
// are valid initialized `u8` entries with no concurrent writers.
#[inline]
pub(crate) unsafe extern "C-unwind" fn get_segment_id(
    mp: *const CommonModeInfoParams,
    seg_ids: *const u8,
    bsize: BLOCK_SIZE,
    r: i32,
    c: i32,
) -> u8 {
    let cols = (*mp).mi_cols;
    let (xm, ym) = core::segment_id_bounds((*mp).mi_rows, cols, bsize, r, c);
    let mut seg = MAX_SEGMENTS as u8;
    for y in 0..ym {
        if xm > 0 {
            seg = core::segment_id_min_row(
                seg,
                ::core::slice::from_raw_parts(
                    seg_ids.offset((r as isize + y as isize) * cols as isize + c as isize),
                    xm,
                ),
            );
        }
    }
    core::segment_id_finish(seg)
}

// SAFETY: caller guarantees `xd` and `*xd.mi` are valid, and neighbor pointers are valid when available.
#[inline]
pub(crate) unsafe extern "C-unwind" fn get_tx_size_context(xd: *const MACROBLOCKD) -> i32 {
    let rd = |p: *mut MB_MODE_INFO, tc: *mut TXFM_CONTEXT| {
        (
            (*p).use_intrabc() != 0 || i32::from((*p).ref_frame[0]) > INTRA_FRAME,
            (*p).bsize,
            *tc as u8,
        )
    };
    let a = (*xd)
        .up_available
        .then(|| rd((*xd).above_mbmi, (*xd).above_txfm_context));
    let l = (*xd)
        .left_available
        .then(|| rd((*xd).left_mbmi, (*xd).left_txfm_context));
    core::tx_size_context_vals((**(*xd).mi).bsize, a, l)
}

#[cfg(test)]
mod tests {
    use ::core::mem::MaybeUninit;

    use super::*;

    fn zero_mbmi() -> MB_MODE_INFO {
        // SAFETY: `MB_MODE_INFO` is a plain C data struct where all-zeroes is valid.
        unsafe { ::core::mem::zeroed() }
    }

    #[test]
    fn palette_cache_merges_and_deduplicates_sorted_neighbors() {
        let above = [10u16, 20, 30, 30, 50];
        let left = [5u16, 20, 40, 50, 60];
        let mut out = [MaybeUninit::<u16>::uninit(); 16];
        let n = core::palette_cache(&above, &left, &mut out) as usize;
        assert_eq!(n, 7);
        let vals: Vec<u16> = out[..n]
            .iter()
            .map(|v| unsafe { v.assume_init() })
            .collect();
        assert_eq!(vals, vec![5, 10, 20, 30, 40, 50, 60]);
    }

    #[test]
    fn intra_inter_and_reference_mode_contexts() {
        let mut intra = zero_mbmi();
        intra.ref_frame = [INTRA_FRAME as i8, NONE_FRAME as i8];

        let mut single_fwd = zero_mbmi();
        single_fwd.ref_frame = [LAST_FRAME as i8, NONE_FRAME as i8];

        let mut single_bwd = zero_mbmi();
        single_bwd.ref_frame = [ALTREF_FRAME as i8, NONE_FRAME as i8];

        let mut comp_bidir = zero_mbmi();
        comp_bidir.ref_frame = [LAST_FRAME as i8, ALTREF_FRAME as i8];

        let mut comp_uni = zero_mbmi();
        comp_uni.ref_frame = [LAST_FRAME as i8, GOLDEN_FRAME as i8];

        assert_eq!(core::intra_inter_context(None, None), 0);
        assert_eq!(core::intra_inter_context(Some(&intra), None), 2);
        assert_eq!(core::intra_inter_context(Some(&single_fwd), None), 0);
        assert_eq!(core::intra_inter_context(Some(&intra), Some(&intra)), 3);
        assert_eq!(
            core::intra_inter_context(Some(&intra), Some(&single_fwd)),
            1
        );
        assert_eq!(
            core::intra_inter_context(Some(&single_fwd), Some(&single_bwd)),
            0
        );

        assert_eq!(core::reference_mode_context(None, None), 1);
        assert_eq!(core::reference_mode_context(Some(&single_fwd), None), 0);
        assert_eq!(core::reference_mode_context(Some(&single_bwd), None), 1);
        assert_eq!(core::reference_mode_context(Some(&comp_bidir), None), 3);
        assert_eq!(
            core::reference_mode_context(Some(&single_fwd), Some(&single_bwd)),
            1
        );
        assert_eq!(
            core::reference_mode_context(Some(&comp_bidir), Some(&comp_uni)),
            4
        );

        assert_eq!(core::comp_reference_type_context(None, None), 2);
        assert_eq!(core::comp_reference_type_context(Some(&comp_uni), None), 4);
        assert_eq!(
            core::comp_reference_type_context(Some(&comp_bidir), None),
            0
        );
        assert_eq!(
            core::comp_reference_type_context(Some(&comp_bidir), Some(&comp_bidir)),
            0
        );
        assert_eq!(
            core::comp_reference_type_context(Some(&comp_bidir), Some(&comp_uni)),
            2
        );
        assert_eq!(
            core::comp_reference_type_context(Some(&comp_uni), Some(&comp_uni)),
            4
        );
    }

    #[test]
    fn spatial_seg_pred_and_segment_id_cover_all_cdf_cases() {
        // 4x4 MI grid
        let mut seg_map: [u8; 16] = [
            2, 2, 1, 0, // row 0
            2, 3, 1, 0, // row 1
            4, 1, 5, 0, // row 2
            6, 7, 0, 0, // row 3
        ];
        // SAFETY: zeroed C structs are valid for the fields inspected by `av1_get_spatial_seg_pred`
        // and `get_segment_id`.
        let mut cur_frame: RefCntBuffer = unsafe { ::core::mem::zeroed() };
        cur_frame.seg_map = seg_map.as_mut_ptr();
        let mut cm: AV1_COMMON = unsafe { ::core::mem::zeroed() };
        cm.mi_params.mi_rows = 4;
        cm.mi_params.mi_cols = 4;
        cm.cur_frame = &mut cur_frame;
        let mut xd: MACROBLOCKD = unsafe { ::core::mem::zeroed() };

        let call_spatial = |xd: &mut MACROBLOCKD, r: i32, c: i32, up: bool, left: bool| {
            xd.mi_row = r;
            xd.mi_col = c;
            xd.up_available = up;
            xd.left_available = left;
            let mut cdf_index = -1;
            // SAFETY: `cm`, `xd`, `cdf_index`, and the addressed `seg_map` cells are valid.
            let pred = unsafe { av1_get_spatial_seg_pred(&cm, xd, &mut cdf_index, 0) };
            (pred, cdf_index)
        };

        // Block at (1, 1): prev_ul=2, prev_u=2, prev_l=2 -> all equal => cdf=2, pred=2
        assert_eq!(call_spatial(&mut xd, 1, 1, true, true), (2, 2));
        // Block at (1, 2): prev_ul=2, prev_u=1, prev_l=3 -> all distinct => cdf=0, pred=3 (prev_l)
        assert_eq!(call_spatial(&mut xd, 1, 2, true, true), (3, 0));
        // Block at (2, 2): prev_ul=3, prev_u=1, prev_l=1 -> prev_u == prev_l => cdf=1, pred=1
        assert_eq!(call_spatial(&mut xd, 2, 2, true, true), (1, 1));
        // Top-left corner (no neighbors) => cdf=0, pred=0
        assert_eq!(call_spatial(&mut xd, 0, 0, false, false), (0, 0));
        // BLOCK_8X8 (2x2 MI) at (1, 1): min of {3, 1, 1, 5} = 1
        // SAFETY: `cm.mi_params` and the 2x2 block at (1, 1) in `seg_map` are valid.
        let min_id = unsafe { get_segment_id(&cm.mi_params, seg_map.as_ptr(), BLOCK_8X8, 1, 1) };
        assert_eq!(min_id, 1);
    }

    #[test]
    fn two_tile_concurrent_seg_map_reads_and_writes_are_disjoint() {
        // Shared 8x8 MI grid split into two side-by-side 4-column tiles:
        // Tile 0 owns columns 0..4, Tile 1 owns columns 4..8.
        struct SharedSegMap(::core::cell::UnsafeCell<[u8; 64]>);
        impl SharedSegMap {
            fn as_mut_ptr(&self) -> *mut u8 {
                self.0.get().cast::<u8>()
            }
        }
        // SAFETY: test threads access strictly disjoint column ranges (0..4 vs 4..8).
        unsafe impl Sync for SharedSegMap {}

        let shared = SharedSegMap(::core::cell::UnsafeCell::new([0u8; 64]));

        let run_tile = |tile_col0: i32, tile_id_base: u8| {
            let base_ptr = shared.as_mut_ptr();
            // SAFETY: zeroed C structs are valid for the fields inspected below.
            let mut cur_frame: RefCntBuffer = unsafe { ::core::mem::zeroed() };
            cur_frame.seg_map = base_ptr;
            let mut cm: AV1_COMMON = unsafe { ::core::mem::zeroed() };
            cm.mi_params.mi_rows = 8;
            cm.mi_params.mi_cols = 8;
            cm.cur_frame = &mut cur_frame;
            let mut xd: MACROBLOCKD = unsafe { ::core::mem::zeroed() };

            for iter in 0..128u8 {
                let val = (tile_id_base + (iter & 3)) % (MAX_SEGMENTS as u8);
                // Write every cell in this tile's 8x4 region.
                for r in 0..8isize {
                    for c in 0..4isize {
                        // SAFETY: disjoint columns per tile thread inside the 64-byte buffer.
                        unsafe {
                            base_ptr.offset(r * 8 + tile_col0 as isize + c).write(val);
                        }
                    }
                }
                // Query both tile-boundary (left_available = false) and interior blocks.
                xd.mi_row = 2;
                xd.mi_col = tile_col0;
                xd.up_available = true;
                xd.left_available = false;
                let mut cdf_idx = -1;
                // SAFETY: only reads `(1, tile_col0)` inside this thread's tile.
                let pred = unsafe { av1_get_spatial_seg_pred(&cm, &xd, &mut cdf_idx, 0) };
                assert_eq!((pred, cdf_idx), (val, 0));

                xd.mi_row = 3;
                xd.mi_col = tile_col0 + 2;
                xd.up_available = true;
                xd.left_available = true;
                // SAFETY: only reads neighbors inside this thread's tile.
                let pred2 = unsafe { av1_get_spatial_seg_pred(&cm, &xd, &mut cdf_idx, 0) };
                assert_eq!((pred2, cdf_idx), (val, 2));

                // SAFETY: 4x4 block (BLOCK_16X16 = 4x4 MI) lies strictly inside this tile.
                let block_seg =
                    unsafe { get_segment_id(&cm.mi_params, base_ptr, BLOCK_16X16, 4, tile_col0) };
                assert_eq!(block_seg, val);
            }
        };

        std::thread::scope(|s| {
            let t0 = s.spawn(|| run_tile(0, 0));
            let t1 = s.spawn(|| run_tile(4, 4));
            t0.join().unwrap();
            t1.join().unwrap();
        });
    }

    #[test]
    fn ref_count_contexts_and_tx_size_context() {
        let mut counts = [0u8; 8];
        counts[LAST_FRAME as usize] = 2;
        counts[LAST2_FRAME as usize] = 1;
        counts[LAST3_FRAME as usize] = 0;
        counts[GOLDEN_FRAME as usize] = 3;
        counts[BWDREF_FRAME as usize] = 1;
        counts[ALTREF2_FRAME as usize] = 2;
        counts[ALTREF_FRAME as usize] = 3;
        // fwd = 6, bwd = 6 -> 1
        assert_eq!(core::pred_context_fwd_vs_bwd(&counts), 1);
        // last2 (1) < last3+gld (3) -> 0
        assert_eq!(core::pred_context_uni_comp_ref_p1(&counts), 0);
        // last+last2 (3) == last3+gld (3) -> 1
        assert_eq!(core::pred_context_ll2_or_l3gld(&counts), 1);
        // last (2) > last2 (1) -> 2
        assert_eq!(core::pred_context_last_or_last2(&counts), 2);
        // last3 (0) < gld (3) -> 0
        assert_eq!(core::pred_context_last3_or_gld(&counts), 0);
        // brf+arf2 (3) == arf (3) -> 1
        assert_eq!(core::pred_context_brfarf2_or_arf(&counts), 1);
        // brf (1) < arf2 (2) -> 0
        assert_eq!(core::pred_context_brf_or_arf2(&counts), 0);

        let mut mbmi = zero_mbmi();
        mbmi.bsize = BLOCK_16X16;
        let mut above = zero_mbmi();
        above.ref_frame = [LAST_FRAME as i8, NONE_FRAME as i8];
        above.bsize = BLOCK_16X16; // inter block width 16 >= max_tx_wide 16 -> 1
        let mut left = zero_mbmi();
        left.ref_frame = [INTRA_FRAME as i8, NONE_FRAME as i8];
        assert_eq!(
            core::tx_size_context(&mbmi, Some((&above, 4)), Some((&left, 16))),
            2
        );
        assert_eq!(
            core::tx_size_context(&mbmi, Some((&above, 4)), Some((&left, 8))),
            1
        );
        assert_eq!(core::tx_size_context(&mbmi, None, None), 0);
    }
}
