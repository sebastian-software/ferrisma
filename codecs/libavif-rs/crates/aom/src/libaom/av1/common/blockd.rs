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

// Ported from upstream/aom/av1/common/blockd.c.

use core::mem::MaybeUninit;

use crate::av1::common::av1_common_int::{max_block_high_for_plane, max_block_wide_for_plane};
use crate::av1::common::common_data::{
    av1_ss_size_lookup, block_size_high, block_size_wide, max_txsize_lookup,
    max_txsize_rect_lookup, mi_size_high, mi_size_wide, subsize_lookup, tx_mode_to_biggest_tx_size,
    tx_size_2d, tx_size_high_unit, tx_size_wide_unit, txsize_sqr_map, txsize_sqr_up_map,
};
use crate::platform::c_assert;
use crate::types::*;

#[inline]
pub(crate) fn mbmi_is_intrabc(mbmi: &MB_MODE_INFO) -> bool {
    mbmi.use_intrabc() != 0
}

#[inline]
pub(crate) fn mbmi_is_inter(mbmi: &MB_MODE_INFO) -> bool {
    mbmi_is_intrabc(mbmi) || i32::from(mbmi.ref_frame[0]) > INTRA_FRAME as i32
}

#[inline]
fn mbmi_overlappable(mbmi: &MB_MODE_INFO) -> bool {
    mbmi.overlappable_neighbors != 0
}

#[inline]
fn mbmi_interintra_allowed(mbmi: &MB_MODE_INFO) -> bool {
    interintra_allowed_fields(mbmi.bsize, mbmi.mode, mbmi.ref_frame)
}

#[inline]
fn mbmi_interintra_pred(mbmi: &MB_MODE_INFO) -> bool {
    interintra_pred_fields(mbmi.bsize, mbmi.mode, mbmi.ref_frame)
}

macro_rules! define_mbmi_pred_shims {
    ($(($name:ident, $helper:ident)),* $(,)?) => {
        $(
            // SAFETY: caller guarantees `mbmi` points to an initialized `MB_MODE_INFO`.
            #[inline]
            pub(crate) unsafe extern "C-unwind" fn $name(mbmi: *const MB_MODE_INFO) -> i32 {
                i32::from($helper(&*mbmi))
            }
        )*
    };
}

define_mbmi_pred_shims!(
    (is_intrabc_block, mbmi_is_intrabc),
    (is_inter_block, mbmi_is_inter),
    (check_num_overlappable_neighbors, mbmi_overlappable),
    (has_second_ref, mbmi_has_second_ref),
    (has_uni_comp_refs, mbmi_has_uni_comp_refs),
    (is_interintra_allowed, mbmi_interintra_allowed),
    (is_interintra_pred, mbmi_interintra_pred),
    (is_neighbor_overlappable, mbmi_is_inter),
);

#[inline]
pub(crate) extern "C-unwind" fn get_plane_block_size(
    bsize: BLOCK_SIZE,
    subsampling_x: i32,
    subsampling_y: i32,
) -> BLOCK_SIZE {
    c_assert!(
        (bsize as i32) < BLOCK_SIZES_ALL as i32,
        c"bsize < BLOCK_SIZES_ALL",
        c"upstream/aom/av1/common/blockd.h",
        1194,
        c"get_plane_block_size"
    );
    c_assert!(
        (0..2).contains(&subsampling_x),
        c"subsampling_x >= 0 && subsampling_x < 2",
        c"upstream/aom/av1/common/blockd.h",
        1195,
        c"get_plane_block_size"
    );
    c_assert!(
        (0..2).contains(&subsampling_y),
        c"subsampling_y >= 0 && subsampling_y < 2",
        c"upstream/aom/av1/common/blockd.h",
        1196,
        c"get_plane_block_size"
    );
    av1_ss_size_lookup[bsize as usize][subsampling_x as usize][subsampling_y as usize]
}

#[inline]
pub(crate) extern "C-unwind" fn get_plane_type(plane: i32) -> PLANE_TYPE {
    (if plane == 0 {
        PLANE_TYPE_Y
    } else {
        PLANE_TYPE_UV
    }) as PLANE_TYPE
}

#[inline]
fn neighbor_block_mode(
    mi: Option<(bool, bool, PREDICTION_MODE)>,
    line: u32,
    cond: &core::ffi::CStr,
    func: &core::ffi::CStr,
) -> PREDICTION_MODE {
    let Some((is_inter, is_intrabc, mode)) = mi else {
        return DC_PRED as PREDICTION_MODE;
    };
    c_assert!(
        !is_inter || is_intrabc,
        cond,
        c"upstream/aom/av1/common/blockd.c",
        line,
        func
    );
    mode
}

#[inline]
fn left_mode_val(mi: Option<(bool, bool, PREDICTION_MODE)>) -> PREDICTION_MODE {
    neighbor_block_mode(
        mi,
        19,
        c"!is_inter_block(left_mi) || is_intrabc_block(left_mi)",
        c"av1_left_block_mode",
    )
}

#[inline]
fn above_mode_val(mi: Option<(bool, bool, PREDICTION_MODE)>) -> PREDICTION_MODE {
    neighbor_block_mode(
        mi,
        25,
        c"!is_inter_block(above_mi) || is_intrabc_block(above_mi)",
        c"av1_above_block_mode",
    )
}

#[inline]
fn left_mode_mbmi(mi: Option<&MB_MODE_INFO>) -> PREDICTION_MODE {
    left_mode_val(mi.map(|m| (mbmi_is_inter(m), mbmi_is_intrabc(m), m.mode)))
}

#[inline]
fn above_mode_mbmi(mi: Option<&MB_MODE_INFO>) -> PREDICTION_MODE {
    above_mode_val(mi.map(|m| (mbmi_is_inter(m), mbmi_is_intrabc(m), m.mode)))
}

macro_rules! define_neighbor_mode_shims {
    ($(($name:ident, $helper:ident)),* $(,)?) => {
        $(
            // SAFETY: caller guarantees `mi` is null or points to an initialized `MB_MODE_INFO`.
            pub unsafe extern "C-unwind" fn $name(mi: *const MB_MODE_INFO) -> PREDICTION_MODE {
                $helper(mi.as_ref())
            }
        )*
    };
}

define_neighbor_mode_shims!(
    (av1_left_block_mode, left_mode_mbmi),
    (av1_above_block_mode, above_mode_mbmi),
);

#[allow(clippy::too_many_arguments)]
pub(crate) fn set_entropy_contexts(
    above: &mut [MaybeUninit<ENTROPY_CONTEXT>],
    left: &mut [MaybeUninit<ENTROPY_CONTEXT>],
    mb_to_right_edge: i32,
    mb_to_bottom_edge: i32,
    subsampling_x: i32,
    subsampling_y: i32,
    plane_bsize: BLOCK_SIZE,
    tx_size: TX_SIZE,
    has_eob: i32,
    aoff: i32,
    loff: i32,
) {
    let txs_wide = tx_size_wide_unit[tx_size as usize];
    let txs_high = tx_size_high_unit[tx_size as usize];
    let val = MaybeUninit::new(has_eob as ENTROPY_CONTEXT);

    if has_eob != 0 && mb_to_right_edge < 0 {
        let blocks_wide = max_block_wide_for_plane(mb_to_right_edge, subsampling_x, plane_bsize);
        let above_contexts = txs_wide.min(blocks_wide - aoff) as usize;
        above[..above_contexts].fill(val);
        above[above_contexts..txs_wide as usize].fill(MaybeUninit::new(0));
    } else {
        above[..txs_wide as usize].fill(val);
    }

    if has_eob != 0 && mb_to_bottom_edge < 0 {
        let blocks_high = max_block_high_for_plane(mb_to_bottom_edge, subsampling_y, plane_bsize);
        let left_contexts = txs_high.min(blocks_high - loff) as usize;
        left[..left_contexts].fill(val);
        left[left_contexts..txs_high as usize].fill(MaybeUninit::new(0));
    } else {
        left[..txs_high as usize].fill(val);
    }
}

#[inline]
fn tx_unit_dims(ts: TX_SIZE) -> (usize, usize) {
    (
        tx_size_wide_unit[ts as usize] as usize,
        tx_size_high_unit[ts as usize] as usize,
    )
}

mod env {
    use core::marker::PhantomData;
    use core::mem::MaybeUninit;
    use core::slice::from_raw_parts_mut as slm;

    use crate::av1::common::common_data::{tx_size_high_unit, tx_size_wide_unit};
    use crate::av1::common::restoration::{set_default_sgrproj, set_default_wiener};
    use crate::av1::common::scale::av1_is_scaled;
    use crate::types::*;

    use super::{
        allowed_motion_mode_fields, for_each_txk_cell, mbmi_is_inter, motion_variation_eligible,
        reset_entropy_ctx_core, reset_entropy_plane_dims, reset_loop_filter_delta_fields,
        set_entropy_contexts, tx_type_core, tx_unit_dims, vartx_max_txsize_fields,
    };

    pub(super) enum BlockdOp {
        SetEnt(
            *const MACROBLOCKD,
            *mut macroblockd_plane,
            i32,
            BLOCK_SIZE,
            TX_SIZE,
            i32,
            i32,
            i32,
        ),
        ResetEnt(*mut MACROBLOCKD, BLOCK_SIZE, i32),
        ResetLf(*mut MACROBLOCKD, i32),
        ResetLr(*mut MACROBLOCKD, i32),
        UpdateTxk(*mut MACROBLOCKD, i32, i32, TX_SIZE, TX_TYPE),
        TxType(*const MACROBLOCKD, PLANE_TYPE, i32, i32, TX_SIZE, i32),
        VartxMax(*const MACROBLOCKD, BLOCK_SIZE, i32),
        MotionMode(
            *const WarpedMotionParams,
            *const MACROBLOCKD,
            *const MB_MODE_INFO,
            i32,
        ),
    }

    pub(super) enum BlockdRes {
        Unit,
        TxType(TX_TYPE),
        I32(i32),
        MotionMode(MOTION_MODE),
    }

    impl BlockdRes {
        #[inline(always)]
        pub(super) fn tx_type(self) -> TX_TYPE {
            match self {
                Self::TxType(t) => t,
                _ => unreachable!(),
            }
        }
        #[inline(always)]
        pub(super) fn i32(self) -> i32 {
            match self {
                Self::I32(v) => v,
                _ => unreachable!(),
            }
        }
        #[inline(always)]
        pub(super) fn motion_mode(self) -> MOTION_MODE {
            match self {
                Self::MotionMode(v) => v,
                _ => unreachable!(),
            }
        }
    }

    pub(super) enum Step {
        SetEnt,
        Cr,
        Clear(usize),
        Lf,
        Lr(usize),
        TxkWr(usize, usize),
        TtInit,
        TtRd,
        VtLl,
        MmInit,
        MmGm,
        MmSc,
    }

    pub(super) enum Out<'a> {
        None,
        SetEnt(
            &'a mut [MaybeUninit<ENTROPY_CONTEXT>],
            &'a mut [MaybeUninit<ENTROPY_CONTEXT>],
            i32,
            i32,
            i32,
            i32,
        ),
        Bool(bool),
        Clear(
            &'a mut [MaybeUninit<ENTROPY_CONTEXT>],
            &'a mut [MaybeUninit<ENTROPY_CONTEXT>],
        ),
        Lf(&'a mut i8, &'a mut [i8; 4]),
        TtInit(bool, bool, i32, i32, PREDICTION_MODE, UV_PREDICTION_MODE),
        Tt(TX_TYPE),
        Mm(
            bool,
            i32,
            BLOCK_SIZE,
            PREDICTION_MODE,
            [MV_REFERENCE_FRAME; 2],
            u8,
        ),
        Wm(TransformationType),
    }

    pub(super) struct BlockdCall<'a>(BlockdOp, PhantomData<&'a ()>);

    impl<'a> BlockdCall<'a> {
        // SAFETY: caller guarantees pointers in `op` satisfy the selected entry point's preconditions.
        #[inline(always)]
        pub(super) unsafe fn new(op: BlockdOp) -> Self {
            Self(op, PhantomData)
        }

        #[inline(always)]
        pub(super) fn step(&mut self, s: Step) -> Out<'_> {
            enum R {
                SetEnt(
                    *const MACROBLOCKD,
                    *mut macroblockd_plane,
                    usize,
                    usize,
                    usize,
                    isize,
                    isize,
                ),
                Cr(*mut MACROBLOCKD),
                Clear(*mut MACROBLOCKD, BLOCK_SIZE, i32, usize),
                Lf(*mut MACROBLOCKD),
                Lr(*mut MACROBLOCKD, usize),
                TxkWr(*mut MACROBLOCKD, usize, usize, TX_TYPE),
                TtInit(*const MACROBLOCKD, usize),
                TtRd(*const MACROBLOCKD, PLANE_TYPE, i32, i32),
                VtLl(*const MACROBLOCKD),
                MmInit(*const MACROBLOCKD, *const MB_MODE_INFO),
                MmGm(*const WarpedMotionParams, *const MB_MODE_INFO),
                MmSc(*const MACROBLOCKD),
            }
            let r = match (&self.0, s) {
                (BlockdOp::SetEnt(xd, pd, p, _, ts, _, aoff, loff), Step::SetEnt) => {
                    let pu = usize::try_from(*p).expect("negative plane");
                    assert!(pu < MAX_MB_PLANE as usize && !xd.is_null() && !pd.is_null());
                    let (tw, th) = tx_unit_dims(*ts);
                    R::SetEnt(*xd, *pd, pu, tw, th, *aoff as isize, *loff as isize)
                }
                (BlockdOp::ResetEnt(xd, ..), Step::Cr) => {
                    assert!(!xd.is_null());
                    R::Cr(*xd)
                }
                (BlockdOp::ResetEnt(xd, bs, np), Step::Clear(i)) => {
                    assert!(!xd.is_null() && i < MAX_MB_PLANE as usize && *np >= 1);
                    R::Clear(*xd, *bs, *np, i)
                }
                (BlockdOp::ResetLf(xd, _), Step::Lf) => {
                    assert!(!xd.is_null());
                    R::Lf(*xd)
                }
                (BlockdOp::ResetLr(xd, np), Step::Lr(p)) => {
                    let max_p = usize::try_from(*np).expect("negative num_planes");
                    assert!(!xd.is_null() && p < max_p && p < MAX_MB_PLANE as usize);
                    R::Lr(*xd, p)
                }
                (BlockdOp::UpdateTxk(xd, br, bc, ts, tt), Step::TxkWr(r, c)) => {
                    let br_u = usize::try_from(*br).expect("negative blk_row");
                    let bc_u = usize::try_from(*bc).expect("negative blk_col");
                    let (txw, txh) = tx_unit_dims(*ts);
                    let is_64 = txw == tx_size_wide_unit[TX_64X64 as usize] as usize
                        || txh == tx_size_high_unit[TX_64X64 as usize] as usize;
                    let tx_unit = tx_size_wide_unit[TX_16X16 as usize] as usize;
                    assert!(
                        !xd.is_null()
                            && ((r == br_u && c == bc_u)
                                || (is_64
                                    && r >= br_u
                                    && c >= bc_u
                                    && r - br_u < txh
                                    && c - bc_u < txw
                                    && (r - br_u) % tx_unit == 0
                                    && (c - bc_u) % tx_unit == 0)),
                        "txk cell out of bounds"
                    );
                    R::TxkWr(*xd, r, c, *tt)
                }
                (BlockdOp::TxType(xd, pt, ..), Step::TtInit) => {
                    assert!(!xd.is_null() && (*pt as usize) < MAX_MB_PLANE as usize);
                    R::TtInit(*xd, *pt as usize)
                }
                (BlockdOp::TxType(xd, pt, r, c, ..), Step::TtRd) => {
                    assert!(
                        !xd.is_null()
                            && (*pt as usize) < MAX_MB_PLANE as usize
                            && *r >= 0
                            && *c >= 0
                    );
                    R::TtRd(*xd, *pt, *r, *c)
                }
                (BlockdOp::VartxMax(xd, ..), Step::VtLl) => {
                    assert!(!xd.is_null());
                    R::VtLl(*xd)
                }
                (BlockdOp::MotionMode(_, xd, m, _), Step::MmInit) => {
                    assert!(!xd.is_null() && !m.is_null());
                    R::MmInit(*xd, *m)
                }
                (BlockdOp::MotionMode(gm, _, m, _), Step::MmGm) => {
                    assert!(!gm.is_null() && !m.is_null());
                    R::MmGm(*gm, *m)
                }
                (BlockdOp::MotionMode(_, xd, ..), Step::MmSc) => {
                    assert!(!xd.is_null());
                    R::MmSc(*xd)
                }
                _ => panic!("mismatched BlockdCall Step"),
            };
            #[inline(always)]
            fn checked_txk_off(stride: i32, r: usize, c: usize) -> isize {
                let st = isize::try_from(stride)
                    .ok()
                    .filter(|&v| v >= 0)
                    .expect("invalid tx_type_map_stride");
                isize::try_from(r)
                    .ok()
                    .and_then(|rv| rv.checked_mul(st))
                    .and_then(|v| v.checked_add(isize::try_from(c).ok()?))
                    .expect("txk offset overflow")
            }
            #[inline(always)]
            fn checked_tt_off(
                pt: PLANE_TYPE,
                r: i32,
                c: i32,
                sx: i32,
                sy: i32,
                stride: i32,
                inter: bool,
            ) -> isize {
                let (y, x) = if u32::from(pt) == PLANE_TYPE_Y {
                    (r, c)
                } else {
                    assert!(inter && (0..2).contains(&sx) && (0..2).contains(&sy));
                    (
                        r.checked_shl(sy as u32).expect("txk y overflow"),
                        c.checked_shl(sx as u32).expect("txk x overflow"),
                    )
                };
                checked_txk_off(stride, y as usize, x as usize)
            }
            #[inline(always)]
            fn checked_clear_dims(
                bs: BLOCK_SIZE,
                np: i32,
                cr: bool,
                i: usize,
                sx: i32,
                sy: i32,
            ) -> (usize, usize) {
                assert!(i < (1 + (np - 1) * i32::from(cr)) as usize);
                reset_entropy_plane_dims(bs, sx, sy)
            }
            // SAFETY: `BlockdCall::new` guarantees pointers in `self.0` satisfy the selected op's preconditions;
            // bounds/indices were validated above and `&mut self` prevents aliasing `&mut` borrows.
            unsafe {
                match r {
                    R::SetEnt(xd, pd, p, tw, th, aoff, loff) => {
                        let (pl, ap, lp) = (
                            &(*xd).plane[p],
                            (*pd).above_entropy_context,
                            (*pd).left_entropy_context,
                        );
                        assert!(!ap.is_null() && !lp.is_null());
                        Out::SetEnt(
                            slm(ap.offset(aoff).cast(), tw),
                            slm(lp.offset(loff).cast(), th),
                            (*xd).mb_to_right_edge,
                            (*xd).mb_to_bottom_edge,
                            pl.subsampling_x,
                            pl.subsampling_y,
                        )
                    }
                    R::Cr(xd) => Out::Bool((*xd).is_chroma_ref),
                    R::Clear(xd, bs, np, i) => {
                        let pl = &(*xd).plane[i];
                        let (tw, th) = checked_clear_dims(
                            bs,
                            np,
                            (*xd).is_chroma_ref,
                            i,
                            pl.subsampling_x,
                            pl.subsampling_y,
                        );
                        assert!(
                            !pl.above_entropy_context.is_null()
                                && !pl.left_entropy_context.is_null()
                        );
                        Out::Clear(
                            slm(pl.above_entropy_context.cast(), tw),
                            slm(pl.left_entropy_context.cast(), th),
                        )
                    }
                    R::Lf(xd) => Out::Lf(
                        &mut *(&raw mut (*xd).delta_lf_from_base),
                        &mut *(&raw mut (*xd).delta_lf),
                    ),
                    R::Lr(xd, p) => {
                        (
                            (
                                set_default_wiener(&raw mut (*xd).wiener_info[p]),
                                set_default_sgrproj(&raw mut (*xd).sgrproj_info[p]),
                            ),
                            Out::None,
                        )
                            .1
                    }
                    R::TxkWr(xd, r, c, tt) => {
                        assert!(!(*xd).tx_type_map.is_null());
                        (*xd)
                            .tx_type_map
                            .offset(checked_txk_off((*xd).tx_type_map_stride, r, c))
                            .write(tt as u8);
                        Out::None
                    }
                    R::TtInit(xd, pt) => {
                        let (m, pl) = (&**(*xd).mi, &(*xd).plane[pt]);
                        Out::TtInit(
                            (*xd).lossless[m.segment_id() as usize] != 0,
                            mbmi_is_inter(m),
                            pl.subsampling_x,
                            pl.subsampling_y,
                            m.mode,
                            m.uv_mode,
                        )
                    }
                    R::TtRd(xd, pt, r, c) => {
                        let (m, pl) = (&**(*xd).mi, &(*xd).plane[pt as usize]);
                        assert!(!(*xd).tx_type_map.is_null());
                        Out::Tt(*(*xd).tx_type_map.offset(checked_tt_off(
                            pt,
                            r,
                            c,
                            pl.subsampling_x,
                            pl.subsampling_y,
                            (*xd).tx_type_map_stride,
                            mbmi_is_inter(m),
                        )) as TX_TYPE)
                    }
                    R::VtLl(xd) => {
                        Out::Bool((*xd).lossless[(**(*xd).mi).segment_id() as usize] != 0)
                    }
                    R::MmInit(xd, m) => Out::Mm(
                        (*m).overlappable_neighbors != 0,
                        (*xd).cur_frame_force_integer_mv,
                        (*m).bsize,
                        (*m).mode,
                        (*m).ref_frame,
                        (*m).num_proj_ref,
                    ),
                    R::MmGm(gm, m) => {
                        let r0 = i32::from((*m).ref_frame[0]);
                        assert!((0..REF_FRAMES as i32).contains(&r0));
                        Out::Wm((*gm.offset(r0 as isize)).wmtype)
                    }
                    R::MmSc(xd) => {
                        assert!(!(*xd).block_ref_scale_factors[0].is_null());
                        Out::Bool(av1_is_scaled((*xd).block_ref_scale_factors[0]) != 0)
                    }
                }
            }
        }

        #[inline(always)]
        pub(super) fn exec(mut self) -> BlockdRes {
            match self.0 {
                BlockdOp::SetEnt(_, _, _, pbs, ts, eob, aoff, loff) => {
                    let Out::SetEnt(a, l, re, be, sx, sy) = self.step(Step::SetEnt) else {
                        unreachable!()
                    };
                    set_entropy_contexts(a, l, re, be, sx, sy, pbs, ts, eob, aoff, loff);
                    BlockdRes::Unit
                }
                BlockdOp::ResetEnt(_, _, np) => {
                    let Out::Bool(cr) = self.step(Step::Cr) else {
                        unreachable!()
                    };
                    reset_entropy_ctx_core(np, cr, |i| {
                        let Out::Clear(a, l) = self.step(Step::Clear(i)) else {
                            unreachable!()
                        };
                        a.fill(MaybeUninit::new(0));
                        l.fill(MaybeUninit::new(0));
                    });
                    BlockdRes::Unit
                }
                BlockdOp::ResetLf(_, np) => {
                    let Out::Lf(b, lf) = self.step(Step::Lf) else {
                        unreachable!()
                    };
                    reset_loop_filter_delta_fields(b, lf, np);
                    BlockdRes::Unit
                }
                BlockdOp::ResetLr(_, np) => {
                    for p in 0..np as usize {
                        self.step(Step::Lr(p));
                    }
                    BlockdRes::Unit
                }
                BlockdOp::UpdateTxk(_, br, bc, ts, _) => {
                    for_each_txk_cell(br as usize, bc as usize, ts, |r, c| {
                        self.step(Step::TxkWr(r, c));
                    });
                    BlockdRes::Unit
                }
                BlockdOp::TxType(_, pt, r, c, ts, red) => {
                    let Out::TtInit(ll, inter, sx, sy, mode, uv_mode) = self.step(Step::TtInit)
                    else {
                        unreachable!()
                    };
                    BlockdRes::TxType(tx_type_core(
                        ll,
                        inter,
                        pt,
                        r,
                        c,
                        ts,
                        red,
                        sx,
                        sy,
                        mode,
                        uv_mode,
                        |_, _| {
                            let Out::Tt(t) = self.step(Step::TtRd) else {
                                unreachable!()
                            };
                            t
                        },
                    ))
                }
                BlockdOp::VartxMax(_, bs, p) => {
                    let Out::Bool(ll) = self.step(Step::VtLl) else {
                        unreachable!()
                    };
                    BlockdRes::I32(vartx_max_txsize_fields(ll, bs, p))
                }
                BlockdOp::MotionMode(_, _, _, allow_wm) => {
                    let Out::Mm(ov, fi, bs, md, rf, npr) = self.step(Step::MmInit) else {
                        unreachable!()
                    };
                    let gmt = if ov && fi == 0 {
                        let Out::Wm(w) = self.step(Step::MmGm) else {
                            unreachable!()
                        };
                        w
                    } else {
                        IDENTITY as TransformationType
                    };
                    let sc = ov && motion_variation_eligible(bs, md, rf[1], npr, allow_wm, fi) && {
                        let Out::Bool(s) = self.step(Step::MmSc) else {
                            unreachable!()
                        };
                        s
                    };
                    BlockdRes::MotionMode(allowed_motion_mode_fields(
                        gmt, fi, sc, ov, bs, md, rf[1], npr, allow_wm,
                    ))
                }
            }
        }
    }
}

use env::{BlockdCall as BC, BlockdOp as BO};

// SAFETY: caller guarantees `xd` and `pd` point to initialized structs, `p`
// is in `0..MAX_MB_PLANE`, and `pd.{above,left}_entropy_context` shifted by
// `aoff`/`loff` have `tx_size_{wide,high}_unit[ts]` non-overlapping writable entries.
pub unsafe extern "C-unwind" fn av1_set_entropy_contexts(
    xd: *const MACROBLOCKD,
    pd: *mut macroblockd_plane,
    p: i32,
    pbs: BLOCK_SIZE,
    ts: TX_SIZE,
    eob: i32,
    aoff: i32,
    loff: i32,
) {
    BC::new(BO::SetEnt(xd, pd, p, pbs, ts, eob, aoff, loff)).exec();
}

#[inline]
fn reset_entropy_plane_dims(bsize: BLOCK_SIZE, ss_x: i32, ss_y: i32) -> (usize, usize) {
    c_assert!(
        (bsize as i32) < BLOCK_SIZES_ALL as i32,
        c"bsize < BLOCK_SIZES_ALL",
        c"upstream/aom/av1/common/blockd.c",
        60,
        c"av1_reset_entropy_context"
    );
    let pbs = get_plane_block_size(bsize, ss_x, ss_y);
    (
        usize::from(mi_size_wide[pbs as usize]),
        usize::from(mi_size_high[pbs as usize]),
    )
}

#[inline]
fn reset_entropy_ctx_core(np: i32, is_chroma_ref: bool, mut clear_plane: impl FnMut(usize)) {
    let n = (1 + (np - 1) * i32::from(is_chroma_ref)) as usize;
    for i in 0..n {
        clear_plane(i);
    }
}

// SAFETY: caller guarantees `xd` points to an initialized `MACROBLOCKD`,
// `np` is in `1..=MAX_MB_PLANE`, and each active plane's entropy context
// pointers cover the plane's MI width and height in writable entries.
pub unsafe extern "C-unwind" fn av1_reset_entropy_context(
    xd: *mut MACROBLOCKD,
    bs: BLOCK_SIZE,
    np: i32,
) {
    BC::new(BO::ResetEnt(xd, bs, np)).exec();
}

pub(crate) fn reset_loop_filter_delta_fields(
    delta_lf_from_base: &mut i8,
    delta_lf: &mut [i8; FRAME_LF_COUNT as usize],
    num_planes: i32,
) {
    *delta_lf_from_base = 0;
    let frame_lf_count = if num_planes > 1 {
        FRAME_LF_COUNT
    } else {
        FRAME_LF_COUNT - 2
    } as usize;
    delta_lf[..frame_lf_count].fill(0);
}

// SAFETY: caller guarantees `xd` points to a valid writable `MACROBLOCKD`.
pub unsafe extern "C-unwind" fn av1_reset_loop_filter_delta(xd: *mut MACROBLOCKD, np: i32) {
    BC::new(BO::ResetLf(xd, np)).exec();
}

// SAFETY: caller guarantees `xd` points to a valid writable `MACROBLOCKD` and
// `num_planes` is in `0..=MAX_MB_PLANE`.
pub unsafe extern "C-unwind" fn av1_reset_loop_restoration(xd: *mut MACROBLOCKD, np: i32) {
    BC::new(BO::ResetLr(xd, np)).exec();
}

pub(crate) fn setup_block_planes_arr(
    planes_arr: &mut [macroblockd_plane; 3],
    ss_x: i32,
    ss_y: i32,
    num_planes: i32,
) {
    let planes = num_planes as usize;
    for i in 0..planes {
        planes_arr[i].plane_type = get_plane_type(i as i32);
        planes_arr[i].subsampling_x = if i != 0 { ss_x } else { 0 };
        planes_arr[i].subsampling_y = if i != 0 { ss_y } else { 0 };
    }
    for p in &mut planes_arr[planes..(MAX_MB_PLANE as usize)] {
        p.subsampling_x = 1;
        p.subsampling_y = 1;
    }
}

// SAFETY: caller guarantees `xd` points to a valid writable `MACROBLOCKD` and
// `num_planes` is in `0..=MAX_MB_PLANE`.
pub unsafe extern "C-unwind" fn av1_setup_block_planes(
    xd: *mut MACROBLOCKD,
    sx: i32,
    sy: i32,
    np: i32,
) {
    setup_block_planes_arr(&mut *(&raw mut (*xd).plane), sx, sy, np);
}

pub(crate) static av1_ext_tx_set_lookup: [[TxSetType; 2]; 2] = [
    [
        EXT_TX_SET_DTT4_IDTX_1DDCT as TxSetType,
        EXT_TX_SET_DTT4_IDTX as TxSetType,
    ],
    [
        EXT_TX_SET_ALL16 as TxSetType,
        EXT_TX_SET_DTT9_IDTX_1DDCT as TxSetType,
    ],
];

pub(crate) static av1_ext_tx_used: [[i32; 16]; 6] = [
    [1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    [1, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0],
    [1, 1, 1, 1, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0],
    [1, 1, 1, 1, 0, 0, 0, 0, 0, 1, 1, 1, 0, 0, 0, 0],
    [1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0],
    [1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1],
];

pub(crate) static av1_num_ext_tx_set: [i32; 6] = [1, 2, 5, 7, 12, 16];

pub(crate) static ext_tx_set_index: [[i32; 6]; 2] = [[0, -1, 2, 1, -1, -1], [0, 3, -1, -1, 2, 1]];

pub(crate) static fimode_to_intradir: [PREDICTION_MODE; 5] = [
    DC_PRED as PREDICTION_MODE,
    V_PRED as PREDICTION_MODE,
    H_PRED as PREDICTION_MODE,
    D157_PRED as PREDICTION_MODE,
    DC_PRED as PREDICTION_MODE,
];

pub(crate) static max_neighbor_obmc: [i32; 6] = [0, 1, 2, 3, 4, 4];

#[inline]
pub(crate) extern "C-unwind" fn av1_allow_palette(
    allow_screen_content_tools: i32,
    sb_type: BLOCK_SIZE,
) -> i32 {
    c_assert!(
        (sb_type as i32) < BLOCK_SIZES_ALL as i32,
        c"sb_type < BLOCK_SIZES_ALL",
        c"upstream/aom/av1/common/blockd.h",
        1505,
        c"av1_allow_palette"
    );
    i32::from(
        allow_screen_content_tools != 0
            && i32::from(block_size_wide[sb_type as usize]) <= MAX_PALETTE_BLOCK_WIDTH
            && i32::from(block_size_high[sb_type as usize]) <= MAX_PALETTE_BLOCK_HEIGHT
            && (sb_type as i32) >= BLOCK_8X8 as i32,
    )
}

#[inline]
pub(crate) extern "C-unwind" fn av1_get_adjusted_tx_size(tx_size: TX_SIZE) -> TX_SIZE {
    match u32::from(tx_size) {
        TX_64X64 | TX_64X32 | TX_32X64 => TX_32X32 as TX_SIZE,
        TX_64X16 => TX_32X16 as TX_SIZE,
        TX_16X64 => TX_16X32 as TX_SIZE,
        _ => tx_size,
    }
}

#[derive(Copy, Clone, Debug, Eq, PartialEq)]
pub(crate) struct BlockDimensions {
    pub width: i32,
    pub height: i32,
    pub rows_within_bounds: i32,
    pub cols_within_bounds: i32,
}

#[inline]
fn block_dimensions_fields(
    bsize: BLOCK_SIZE,
    plane: i32,
    mb_to_bottom_edge: i32,
    mb_to_right_edge: i32,
    ss_x: i32,
    ss_y: i32,
    check: [bool; 4],
) -> BlockDimensions {
    let block_height = i32::from(block_size_high[bsize as usize]);
    let block_width = i32::from(block_size_wide[bsize as usize]);
    let block_rows = if mb_to_bottom_edge >= 0 {
        block_height
    } else {
        (mb_to_bottom_edge >> 3) + block_height
    };
    let block_cols = if mb_to_right_edge >= 0 {
        block_width
    } else {
        (mb_to_right_edge >> 3) + block_width
    };
    c_assert!(
        !(plane == PLANE_TYPE_Y as i32) || ss_x == 0,
        c"IMPLIES(plane == PLANE_TYPE_Y, pd->subsampling_x == 0)",
        c"upstream/aom/av1/common/blockd.h",
        1531,
        c"av1_get_block_dimensions"
    );
    c_assert!(
        !(plane == PLANE_TYPE_Y as i32) || ss_y == 0,
        c"IMPLIES(plane == PLANE_TYPE_Y, pd->subsampling_y == 0)",
        c"upstream/aom/av1/common/blockd.h",
        1532,
        c"av1_get_block_dimensions"
    );
    c_assert!(
        block_width >= block_cols,
        c"block_width >= block_cols",
        c"upstream/aom/av1/common/blockd.h",
        1533,
        c"av1_get_block_dimensions"
    );
    c_assert!(
        block_height >= block_rows,
        c"block_height >= block_rows",
        c"upstream/aom/av1/common/blockd.h",
        1534,
        c"av1_get_block_dimensions"
    );
    let plane_block_width = block_width >> ss_x;
    let plane_block_height = block_height >> ss_y;
    let sub8_x = i32::from(plane > 0 && plane_block_width < 4);
    let sub8_y = i32::from(plane > 0 && plane_block_height < 4);
    let dims = BlockDimensions {
        width: plane_block_width + 2 * sub8_x,
        height: plane_block_height + 2 * sub8_y,
        rows_within_bounds: (block_rows >> ss_y) + 2 * sub8_y,
        cols_within_bounds: (block_cols >> ss_x) + 2 * sub8_x,
    };
    if check[0] {
        c_assert!(
            dims.width >= 0,
            c"*width >= 0",
            c"upstream/aom/av1/common/blockd.h",
            1542,
            c"av1_get_block_dimensions"
        );
    }
    if check[1] {
        c_assert!(
            dims.height >= 0,
            c"*height >= 0",
            c"upstream/aom/av1/common/blockd.h",
            1546,
            c"av1_get_block_dimensions"
        );
    }
    if check[2] {
        c_assert!(
            dims.rows_within_bounds >= 0,
            c"*rows_within_bounds >= 0",
            c"upstream/aom/av1/common/blockd.h",
            1551,
            c"av1_get_block_dimensions"
        );
    }
    if check[3] {
        c_assert!(
            dims.cols_within_bounds >= 0,
            c"*cols_within_bounds >= 0",
            c"upstream/aom/av1/common/blockd.h",
            1556,
            c"av1_get_block_dimensions"
        );
    }
    dims
}

#[inline]
fn block_dimensions_out(
    bs: BLOCK_SIZE,
    p: i32,
    xd: &MACROBLOCKD,
    outs: [*mut i32; 4],
    mut write_out: impl FnMut(*mut i32, i32),
) {
    let pl = &xd.plane[p as usize];
    let d = block_dimensions_fields(
        bs,
        p,
        xd.mb_to_bottom_edge,
        xd.mb_to_right_edge,
        pl.subsampling_x,
        pl.subsampling_y,
        outs.map(|o| !o.is_null()),
    );
    for (o, v) in [
        (outs[0], d.width),
        (outs[1], d.height),
        (outs[2], d.rows_within_bounds),
        (outs[3], d.cols_within_bounds),
    ] {
        if !o.is_null() {
            write_out(o, v);
        }
    }
}

// SAFETY: caller guarantees `xd` points to an initialized `MACROBLOCKD`,
// `plane` is in `0..MAX_MB_PLANE`, and each non-null out-pointer is valid for writes.
#[inline]
pub(crate) unsafe extern "C-unwind" fn av1_get_block_dimensions(
    bs: BLOCK_SIZE,
    p: i32,
    xd: *const MACROBLOCKD,
    w: *mut i32,
    h: *mut i32,
    rb: *mut i32,
    cb: *mut i32,
) {
    block_dimensions_out(bs, p, &*xd, [w, h, rb, cb], |o, v| o.write(v));
}

#[inline]
pub(crate) extern "C-unwind" fn av1_get_ext_tx_set_type(
    tx_size: TX_SIZE,
    is_inter: i32,
    use_reduced_set: i32,
) -> TxSetType {
    let tx_size_sqr_up = u32::from(txsize_sqr_up_map[tx_size as usize]);
    if tx_size_sqr_up > TX_32X32 {
        return EXT_TX_SET_DCTONLY as TxSetType;
    }
    if tx_size_sqr_up == TX_32X32 {
        return (if is_inter != 0 {
            EXT_TX_SET_DCT_IDTX
        } else {
            EXT_TX_SET_DCTONLY
        }) as TxSetType;
    }
    if use_reduced_set != 0 {
        return (if is_inter != 0 {
            EXT_TX_SET_DCT_IDTX
        } else {
            EXT_TX_SET_DTT4_IDTX
        }) as TxSetType;
    }
    let tx_size_sqr = u32::from(txsize_sqr_map[tx_size as usize]);
    av1_ext_tx_set_lookup[is_inter as usize][usize::from(tx_size_sqr == TX_16X16)]
}

#[inline]
pub(crate) extern "C-unwind" fn av1_get_max_eob(tx_size: TX_SIZE) -> i32 {
    if matches!(u32::from(tx_size), TX_64X64 | TX_64X32 | TX_32X64) {
        return 1024;
    }
    if matches!(u32::from(tx_size), TX_16X64 | TX_64X16) {
        return 512;
    }
    tx_size_2d[tx_size as usize]
}

#[inline]
pub(crate) extern "C-unwind" fn av1_get_max_uv_txsize(
    bsize: BLOCK_SIZE,
    subsampling_x: i32,
    subsampling_y: i32,
) -> TX_SIZE {
    let plane_bsize = get_plane_block_size(bsize, subsampling_x, subsampling_y);
    c_assert!(
        (plane_bsize as i32) < BLOCK_SIZES_ALL as i32,
        c"plane_bsize < BLOCK_SIZES_ALL",
        c"upstream/aom/av1/common/blockd.h",
        1381,
        c"av1_get_max_uv_txsize"
    );
    let uv_tx = max_txsize_rect_lookup[plane_bsize as usize];
    av1_get_adjusted_tx_size(uv_tx)
}

#[inline]
fn tx_size_fields(
    plane: i32,
    lossless: bool,
    tx: TX_SIZE,
    bs: BLOCK_SIZE,
    sx: i32,
    sy: i32,
) -> TX_SIZE {
    if lossless {
        TX_4X4 as TX_SIZE
    } else if plane == 0 {
        tx
    } else {
        av1_get_max_uv_txsize(bs, sx, sy)
    }
}

#[inline]
fn tx_size_from_xd(p: i32, xd: &MACROBLOCKD, m: &MB_MODE_INFO) -> TX_SIZE {
    let pl = &xd.plane[p as usize];
    tx_size_fields(
        p,
        xd.lossless[m.segment_id() as usize] != 0,
        m.tx_size,
        m.bsize,
        pl.subsampling_x,
        pl.subsampling_y,
    )
}

// SAFETY: caller guarantees `xd` points to an initialized `MACROBLOCKD`,
// `plane` is in `0..MAX_MB_PLANE`, and `*xd.mi` points to an initialized `MB_MODE_INFO`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn av1_get_tx_size(p: i32, xd: *const MACROBLOCKD) -> TX_SIZE {
    tx_size_from_xd(p, &*xd, &**(*xd).mi)
}

#[inline]
fn intra_mode_to_tx_type_vals(
    mode: PREDICTION_MODE,
    uv_mode: UV_PREDICTION_MODE,
    pt: PLANE_TYPE,
) -> TX_TYPE {
    static LUT: [TX_TYPE; 13] = [
        DCT_DCT as TX_TYPE,
        ADST_DCT as TX_TYPE,
        DCT_ADST as TX_TYPE,
        DCT_DCT as TX_TYPE,
        ADST_ADST as TX_TYPE,
        ADST_DCT as TX_TYPE,
        DCT_ADST as TX_TYPE,
        DCT_ADST as TX_TYPE,
        ADST_DCT as TX_TYPE,
        ADST_ADST as TX_TYPE,
        ADST_DCT as TX_TYPE,
        DCT_ADST as TX_TYPE,
        ADST_ADST as TX_TYPE,
    ];
    let m = if u32::from(pt) == PLANE_TYPE_Y {
        mode
    } else {
        get_uv_mode(uv_mode)
    };
    c_assert!(
        (m as i32) < INTRA_MODES as i32,
        c"mode < INTRA_MODES",
        c"upstream/aom/av1/common/blockd.h",
        1026,
        c"intra_mode_to_tx_type"
    );
    LUT[m as usize]
}

#[inline]
fn validate_tx_type_flags(
    is_inter: bool,
    tx_size: TX_SIZE,
    reduced: i32,
    mut tt: TX_TYPE,
    clamp_to_set: bool,
) -> TX_TYPE {
    let set = av1_get_ext_tx_set_type(tx_size, i32::from(is_inter), reduced);
    if clamp_to_set && av1_ext_tx_used[set as usize][tt as usize] == 0 {
        tt = DCT_DCT as TX_TYPE;
    }
    c_assert!(
        (tt as i32) < TX_TYPES as i32,
        c"tx_type < TX_TYPES",
        c"upstream/aom/av1/common/blockd.h",
        1311,
        c"av1_get_tx_type"
    );
    c_assert!(av1_ext_tx_used[set as usize][tt as usize] != 0, c"av1_ext_tx_used[av1_get_ext_tx_set_type(tx_size, is_inter_block(mbmi), reduced_tx_set)][tx_type]", c"upstream/aom/av1/common/blockd.h", 1313, c"av1_get_tx_type");
    tt
}

#[inline]
#[allow(clippy::too_many_arguments)]
fn tx_type_core(
    lossless: bool,
    inter: bool,
    pt: PLANE_TYPE,
    r: i32,
    c: i32,
    ts: TX_SIZE,
    red: i32,
    sx: i32,
    sy: i32,
    mode: PREDICTION_MODE,
    uv_mode: UV_PREDICTION_MODE,
    read_map: impl FnOnce(isize, isize) -> TX_TYPE,
) -> TX_TYPE {
    if lossless || (txsize_sqr_up_map[ts as usize] as i32) > TX_32X32 as i32 {
        return DCT_DCT as TX_TYPE;
    }
    let (tt, cl) = if u32::from(pt) == PLANE_TYPE_Y {
        (read_map(r as isize, c as isize), false)
    } else if inter {
        (read_map((r << sy) as isize, (c << sx) as isize), true)
    } else {
        (
            intra_mode_to_tx_type_vals(mode, uv_mode, PLANE_TYPE_UV as PLANE_TYPE),
            true,
        )
    };
    validate_tx_type_flags(inter, ts, red, tt, cl)
}

// SAFETY: caller guarantees `xd` and `*xd.mi` point to initialized structs and
// `xd.tx_type_map` covers `(r, c)` when reading the transform-type map.
#[inline]
pub(crate) unsafe extern "C-unwind" fn av1_get_tx_type(
    xd: *const MACROBLOCKD,
    pt: PLANE_TYPE,
    r: i32,
    c: i32,
    ts: TX_SIZE,
    red: i32,
) -> TX_TYPE {
    BC::new(BO::TxType(xd, pt, r, c, ts, red)).exec().tx_type()
}

#[inline]
pub(crate) extern "C-unwind" fn av1_get_txb_size_index(
    bsize: BLOCK_SIZE,
    blk_row: i32,
    blk_col: i32,
) -> i32 {
    static TW_W_LOG2_TABLE: [u8; 22] = [
        0, 0, 0, 0, 1, 1, 1, 2, 2, 2, 3, 3, 3, 3, 3, 3, 0, 1, 1, 2, 2, 3,
    ];
    static TW_H_LOG2_TABLE: [u8; 22] = [
        0, 0, 0, 0, 1, 1, 1, 2, 2, 2, 3, 3, 3, 3, 3, 3, 1, 0, 2, 1, 3, 2,
    ];
    static STRIDE_LOG2_TABLE: [u8; 22] = [
        0, 0, 1, 1, 0, 1, 1, 0, 1, 1, 0, 1, 1, 1, 2, 2, 0, 1, 0, 1, 0, 1,
    ];
    let idx = bsize as usize;
    let index = ((blk_row >> i32::from(TW_H_LOG2_TABLE[idx])) << i32::from(STRIDE_LOG2_TABLE[idx]))
        + (blk_col >> i32::from(TW_W_LOG2_TABLE[idx]));
    c_assert!(
        index < 16,
        c"index < INTER_TX_SIZE_BUF_LEN",
        c"upstream/aom/av1/common/blockd.h",
        1225,
        c"av1_get_txb_size_index"
    );
    index
}

#[inline]
pub(crate) extern "C-unwind" fn block_signals_txsize(bsize: BLOCK_SIZE) -> i32 {
    i32::from((bsize as i32) > BLOCK_4X4 as i32)
}

#[inline]
pub(crate) extern "C-unwind" fn bsize_to_max_depth(bsize: BLOCK_SIZE) -> i32 {
    static BSIZE_TO_MAX_DEPTH_TABLE: [u8; 22] = [
        0, 1, 1, 1, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2,
    ];
    i32::from(BSIZE_TO_MAX_DEPTH_TABLE[bsize as usize])
}

#[inline]
pub(crate) extern "C-unwind" fn bsize_to_tx_size_cat(bsize: BLOCK_SIZE) -> i32 {
    c_assert!(
        (bsize as i32) < BLOCK_SIZES_ALL as i32,
        c"bsize < BLOCK_SIZES_ALL",
        c"upstream/aom/av1/common/blockd.h",
        1350,
        c"bsize_to_tx_size_cat"
    );
    static BSIZE_TO_TX_SIZE_DEPTH_TABLE: [u8; 22] = [
        0, 1, 1, 1, 2, 2, 2, 3, 3, 3, 4, 4, 4, 4, 4, 4, 2, 2, 3, 3, 4, 4,
    ];
    let depth = i32::from(BSIZE_TO_TX_SIZE_DEPTH_TABLE[bsize as usize]);
    c_assert!(
        depth <= TX_SIZES as i32 - (TX_4X4 as i32 + 1),
        c"depth <= MAX_TX_CATS",
        c"upstream/aom/av1/common/blockd.h",
        1355,
        c"bsize_to_tx_size_cat"
    );
    depth - 1
}

#[inline]
pub(crate) extern "C-unwind" fn comp_ref0(ref_idx: i32) -> MV_REFERENCE_FRAME {
    static LUT: [MV_REFERENCE_FRAME; 9] = [
        LAST_FRAME as MV_REFERENCE_FRAME,
        LAST_FRAME as MV_REFERENCE_FRAME,
        LAST_FRAME as MV_REFERENCE_FRAME,
        BWDREF_FRAME as MV_REFERENCE_FRAME,
        LAST2_FRAME as MV_REFERENCE_FRAME,
        LAST2_FRAME as MV_REFERENCE_FRAME,
        LAST3_FRAME as MV_REFERENCE_FRAME,
        BWDREF_FRAME as MV_REFERENCE_FRAME,
        ALTREF2_FRAME as MV_REFERENCE_FRAME,
    ];
    c_assert!(
        LUT.len() as i32 == TOTAL_UNIDIR_COMP_REFS as i32,
        c"NELEMENTS(lut) == TOTAL_UNIDIR_COMP_REFS",
        c"upstream/aom/av1/common/blockd.h",
        397,
        c"comp_ref0"
    );
    LUT[ref_idx as usize]
}

#[inline]
pub(crate) extern "C-unwind" fn comp_ref1(ref_idx: i32) -> MV_REFERENCE_FRAME {
    static LUT: [MV_REFERENCE_FRAME; 9] = [
        LAST2_FRAME as MV_REFERENCE_FRAME,
        LAST3_FRAME as MV_REFERENCE_FRAME,
        GOLDEN_FRAME as MV_REFERENCE_FRAME,
        ALTREF_FRAME as MV_REFERENCE_FRAME,
        LAST3_FRAME as MV_REFERENCE_FRAME,
        GOLDEN_FRAME as MV_REFERENCE_FRAME,
        GOLDEN_FRAME as MV_REFERENCE_FRAME,
        ALTREF2_FRAME as MV_REFERENCE_FRAME,
        ALTREF_FRAME as MV_REFERENCE_FRAME,
    ];
    c_assert!(
        LUT.len() as i32 == TOTAL_UNIDIR_COMP_REFS as i32,
        c"NELEMENTS(lut) == TOTAL_UNIDIR_COMP_REFS",
        c"upstream/aom/av1/common/blockd.h",
        413,
        c"comp_ref1"
    );
    LUT[ref_idx as usize]
}

#[inline]
pub(crate) extern "C-unwind" fn compound_ref0_mode(mode: PREDICTION_MODE) -> PREDICTION_MODE {
    static LUT: [PREDICTION_MODE; 25] = [
        DC_PRED as PREDICTION_MODE,
        V_PRED as PREDICTION_MODE,
        H_PRED as PREDICTION_MODE,
        D45_PRED as PREDICTION_MODE,
        D135_PRED as PREDICTION_MODE,
        D113_PRED as PREDICTION_MODE,
        D157_PRED as PREDICTION_MODE,
        D203_PRED as PREDICTION_MODE,
        D67_PRED as PREDICTION_MODE,
        SMOOTH_PRED as PREDICTION_MODE,
        SMOOTH_V_PRED as PREDICTION_MODE,
        SMOOTH_H_PRED as PREDICTION_MODE,
        PAETH_PRED as PREDICTION_MODE,
        NEARESTMV as PREDICTION_MODE,
        NEARMV as PREDICTION_MODE,
        GLOBALMV as PREDICTION_MODE,
        NEWMV as PREDICTION_MODE,
        NEARESTMV as PREDICTION_MODE,
        NEARMV as PREDICTION_MODE,
        NEARESTMV as PREDICTION_MODE,
        NEWMV as PREDICTION_MODE,
        NEARMV as PREDICTION_MODE,
        NEWMV as PREDICTION_MODE,
        GLOBALMV as PREDICTION_MODE,
        NEWMV as PREDICTION_MODE,
    ];
    c_assert!(
        LUT.len() as i32 == MB_MODE_COUNT as i32,
        c"NELEMENTS(lut) == MB_MODE_COUNT",
        c"upstream/aom/av1/common/blockd.h",
        113,
        c"compound_ref0_mode"
    );
    c_assert!(
        is_inter_compound_mode(mode) != 0 || is_inter_singleref_mode(mode) != 0,
        c"is_inter_compound_mode(mode) || is_inter_singleref_mode(mode)",
        c"upstream/aom/av1/common/blockd.h",
        114,
        c"compound_ref0_mode"
    );
    LUT[mode as usize]
}

#[inline]
pub(crate) extern "C-unwind" fn compound_ref1_mode(mode: PREDICTION_MODE) -> PREDICTION_MODE {
    static LUT: [PREDICTION_MODE; 25] = [
        MB_MODE_COUNT as PREDICTION_MODE,
        MB_MODE_COUNT as PREDICTION_MODE,
        MB_MODE_COUNT as PREDICTION_MODE,
        MB_MODE_COUNT as PREDICTION_MODE,
        MB_MODE_COUNT as PREDICTION_MODE,
        MB_MODE_COUNT as PREDICTION_MODE,
        MB_MODE_COUNT as PREDICTION_MODE,
        MB_MODE_COUNT as PREDICTION_MODE,
        MB_MODE_COUNT as PREDICTION_MODE,
        MB_MODE_COUNT as PREDICTION_MODE,
        MB_MODE_COUNT as PREDICTION_MODE,
        MB_MODE_COUNT as PREDICTION_MODE,
        MB_MODE_COUNT as PREDICTION_MODE,
        MB_MODE_COUNT as PREDICTION_MODE,
        MB_MODE_COUNT as PREDICTION_MODE,
        MB_MODE_COUNT as PREDICTION_MODE,
        MB_MODE_COUNT as PREDICTION_MODE,
        NEARESTMV as PREDICTION_MODE,
        NEARMV as PREDICTION_MODE,
        NEWMV as PREDICTION_MODE,
        NEARESTMV as PREDICTION_MODE,
        NEWMV as PREDICTION_MODE,
        NEARMV as PREDICTION_MODE,
        GLOBALMV as PREDICTION_MODE,
        NEWMV as PREDICTION_MODE,
    ];
    c_assert!(
        LUT.len() as i32 == MB_MODE_COUNT as i32,
        c"NELEMENTS(lut) == MB_MODE_COUNT",
        c"upstream/aom/av1/common/blockd.h",
        146,
        c"compound_ref1_mode"
    );
    c_assert!(
        is_inter_compound_mode(mode) != 0,
        c"is_inter_compound_mode(mode)",
        c"upstream/aom/av1/common/blockd.h",
        147,
        c"compound_ref1_mode"
    );
    LUT[mode as usize]
}

#[inline]
pub(crate) fn bit_depth_info(bd: i32, use_highbitdepth_buf: bool) -> BitDepthInfo {
    let info = BitDepthInfo {
        bit_depth: bd,
        use_highbitdepth_buf: i32::from(use_highbitdepth_buf),
    };
    c_assert!(
        info.use_highbitdepth_buf != 0 || info.bit_depth == 8,
        c"IMPLIES(!bit_depth_info.use_highbitdepth_buf, bit_depth_info.bit_depth == 8)",
        c"upstream/aom/av1/common/blockd.h",
        972,
        c"get_bit_depth_info"
    );
    info
}

// SAFETY: caller guarantees `xd` and `xd.cur_buf` point to initialized structs.
#[inline]
pub(crate) unsafe extern "C-unwind" fn get_bit_depth_info(xd: *const MACROBLOCKD) -> BitDepthInfo {
    bit_depth_info((*xd).bd, is_cur_buf_hbd(xd) != 0)
}

// SAFETY: caller guarantees `xd` and `xd.cur_buf` point to initialized structs.
#[inline]
pub(crate) unsafe extern "C-unwind" fn get_buf_by_bd(
    xd: *const MACROBLOCKD,
    b: *mut u8,
) -> *mut u8 {
    if is_cur_buf_hbd(xd) != 0 {
        (b as usize >> 1) as *mut u8
    } else {
        b
    }
}

#[inline]
fn default_tx_type_vals(
    inter: bool,
    pt: PLANE_TYPE,
    lossless: bool,
    ts: TX_SIZE,
    sct: i32,
    mode: PREDICTION_MODE,
    uv_mode: UV_PREDICTION_MODE,
) -> TX_TYPE {
    if inter
        || u32::from(pt) != PLANE_TYPE_Y
        || lossless
        || (ts as i32) >= TX_32X32 as i32
        || sct != 0
    {
        return DCT_DCT as TX_TYPE;
    }
    intra_mode_to_tx_type_vals(mode, uv_mode, pt)
}

#[inline]
fn default_tx_type_from_xd(
    pt: PLANE_TYPE,
    xd: &MACROBLOCKD,
    m: &MB_MODE_INFO,
    ts: TX_SIZE,
    sct: i32,
) -> TX_TYPE {
    default_tx_type_vals(
        mbmi_is_inter(m),
        pt,
        xd.lossless[m.segment_id() as usize] != 0,
        ts,
        sct,
        m.mode,
        m.uv_mode,
    )
}

// SAFETY: caller guarantees `xd` and `*xd.mi` point to initialized structs.
#[inline]
pub(crate) unsafe extern "C-unwind" fn get_default_tx_type(
    pt: PLANE_TYPE,
    xd: *const MACROBLOCKD,
    ts: TX_SIZE,
    sct: i32,
) -> TX_TYPE {
    default_tx_type_from_xd(pt, &*xd, &**(*xd).mi, ts, sct)
}

#[inline]
pub(crate) extern "C-unwind" fn get_ext_tx_set(
    tx_size: TX_SIZE,
    is_inter: i32,
    use_reduced_set: i32,
) -> i32 {
    let set_type = av1_get_ext_tx_set_type(tx_size, is_inter, use_reduced_set);
    ext_tx_set_index[is_inter as usize][set_type as usize]
}

#[inline]
pub(crate) extern "C-unwind" fn get_ext_tx_types(
    tx_size: TX_SIZE,
    is_inter: i32,
    use_reduced_set: i32,
) -> i32 {
    let set_type = av1_get_ext_tx_set_type(tx_size, is_inter, use_reduced_set);
    av1_num_ext_tx_set[set_type as usize]
}

#[inline]
pub(crate) extern "C-unwind" fn get_partition_subsize(
    bsize: BLOCK_SIZE,
    partition: PARTITION_TYPE,
) -> BLOCK_SIZE {
    if partition as u32 == PARTITION_INVALID {
        return BLOCK_INVALID;
    }
    let sqr_bsize_idx = get_sqr_bsize_idx(bsize);
    if sqr_bsize_idx >= SQR_BLOCK_SIZES {
        BLOCK_INVALID
    } else {
        subsize_lookup[partition as usize][sqr_bsize_idx as usize]
    }
}

#[inline]
pub(crate) extern "C-unwind" fn get_sqr_bsize_idx(bsize: BLOCK_SIZE) -> i32 {
    match bsize {
        BLOCK_4X4 => 0,
        BLOCK_8X8 => 1,
        BLOCK_16X16 => 2,
        BLOCK_32X32 => 3,
        BLOCK_64X64 => 4,
        BLOCK_128X128 => 5,
        _ => SQR_BLOCK_SIZES,
    }
}

#[inline]
pub(crate) extern "C-unwind" fn get_uv_mode(mode: UV_PREDICTION_MODE) -> PREDICTION_MODE {
    c_assert!(
        (mode as i32) < UV_INTRA_MODES as i32,
        c"mode < UV_INTRA_MODES",
        c"upstream/aom/av1/common/blockd.h",
        350,
        c"get_uv_mode"
    );
    static UV2Y: [PREDICTION_MODE; 16] = [
        DC_PRED as PREDICTION_MODE,
        V_PRED as PREDICTION_MODE,
        H_PRED as PREDICTION_MODE,
        D45_PRED as PREDICTION_MODE,
        D135_PRED as PREDICTION_MODE,
        D113_PRED as PREDICTION_MODE,
        D157_PRED as PREDICTION_MODE,
        D203_PRED as PREDICTION_MODE,
        D67_PRED as PREDICTION_MODE,
        SMOOTH_PRED as PREDICTION_MODE,
        SMOOTH_V_PRED as PREDICTION_MODE,
        SMOOTH_H_PRED as PREDICTION_MODE,
        PAETH_PRED as PREDICTION_MODE,
        DC_PRED as PREDICTION_MODE,
        INTRA_INVALID as PREDICTION_MODE,
        INTRA_INVALID as PREDICTION_MODE,
    ];
    UV2Y[mode as usize]
}

#[inline]
fn vartx_max_txsize_fields(lossless: bool, bsize: BLOCK_SIZE, plane: i32) -> i32 {
    if lossless {
        return TX_4X4 as i32;
    }
    let m = max_txsize_rect_lookup[bsize as usize];
    if plane == 0 {
        m as i32
    } else {
        av1_get_adjusted_tx_size(m) as i32
    }
}

// SAFETY: caller guarantees `xd` and `*xd.mi` point to initialized structs.
#[inline]
pub(crate) unsafe extern "C-unwind" fn get_vartx_max_txsize(
    xd: *const MACROBLOCKD,
    bs: BLOCK_SIZE,
    p: i32,
) -> i32 {
    BC::new(BO::VartxMax(xd, bs, p)).exec().i32()
}

#[inline]
pub(crate) fn mbmi_has_second_ref(mbmi: &MB_MODE_INFO) -> bool {
    i32::from(mbmi.ref_frame[1]) > INTRA_FRAME as i32
}

#[inline]
fn uni_comp_refs_arr(rf: [MV_REFERENCE_FRAME; 2]) -> bool {
    i32::from(rf[1]) > INTRA_FRAME
        && ((i32::from(rf[0]) >= BWDREF_FRAME) == (i32::from(rf[1]) >= BWDREF_FRAME))
}

#[inline]
pub(crate) fn mbmi_has_uni_comp_refs(mbmi: &MB_MODE_INFO) -> bool {
    uni_comp_refs_arr(mbmi.ref_frame)
}

#[inline]
pub(crate) extern "C-unwind" fn have_nearmv_in_inter_mode(mode: PREDICTION_MODE) -> i32 {
    i32::from(matches!(
        mode as u32,
        NEARMV | NEAR_NEARMV | NEAR_NEWMV | NEW_NEARMV
    ))
}

#[inline]
pub(crate) extern "C-unwind" fn have_newmv_in_inter_mode(mode: PREDICTION_MODE) -> i32 {
    i32::from(matches!(
        mode as u32,
        NEWMV | NEW_NEWMV | NEAREST_NEWMV | NEW_NEARESTMV | NEAR_NEWMV | NEW_NEARMV
    ))
}

#[inline]
pub(crate) extern "C-unwind" fn is_comp_ref_allowed(bsize: BLOCK_SIZE) -> i32 {
    i32::from(block_size_wide[bsize as usize].min(block_size_high[bsize as usize]) >= 8)
}

// SAFETY: caller guarantees `xd` and `xd.cur_buf` point to initialized structs.
#[inline]
pub(crate) unsafe extern "C-unwind" fn is_cur_buf_hbd(xd: *const MACROBLOCKD) -> i32 {
    i32::from(((*(*xd).cur_buf).flags & YV12_FLAG_HIGHBITDEPTH) != 0)
}

#[inline]
fn is_global_mv_fields(
    bsize: BLOCK_SIZE,
    mode: PREDICTION_MODE,
    wmtype: TransformationType,
) -> bool {
    matches!(mode as u32, GLOBALMV | GLOBAL_GLOBALMV)
        && (wmtype as i32) > TRANSLATION as i32
        && block_size_wide[bsize as usize].min(block_size_high[bsize as usize]) >= 8
}

// SAFETY: caller guarantees `mbmi` points to an initialized `MB_MODE_INFO`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn is_global_mv_block(
    m: *const MB_MODE_INFO,
    ty: TransformationType,
) -> i32 {
    i32::from(is_global_mv_fields((*m).bsize, (*m).mode, ty))
}

#[inline]
pub(crate) extern "C-unwind" fn is_inter_compound_mode(mode: PREDICTION_MODE) -> i32 {
    i32::from(
        (mode as i32) >= COMP_INTER_MODE_START as i32 && (mode as i32) < COMP_INTER_MODE_END as i32,
    )
}

#[inline]
pub(crate) extern "C-unwind" fn is_inter_mode(mode: PREDICTION_MODE) -> i32 {
    i32::from((mode as i32) >= INTER_MODE_START as i32 && (mode as i32) < INTER_MODE_END as i32)
}

#[inline]
pub(crate) extern "C-unwind" fn is_inter_singleref_mode(mode: PREDICTION_MODE) -> i32 {
    i32::from(
        (mode as i32) >= SINGLE_INTER_MODE_START as i32
            && (mode as i32) < SINGLE_INTER_MODE_END as i32,
    )
}

#[inline]
fn interintra_allowed_fields(
    bsize: BLOCK_SIZE,
    mode: PREDICTION_MODE,
    rf: [MV_REFERENCE_FRAME; 2],
) -> bool {
    is_interintra_allowed_bsize(bsize) != 0
        && is_interintra_allowed_mode(mode) != 0
        && interintra_allowed_ref(&rf)
}

#[inline]
pub(crate) extern "C-unwind" fn is_interintra_allowed_bsize(bsize: BLOCK_SIZE) -> i32 {
    i32::from((bsize as i32) >= BLOCK_8X8 as i32 && (bsize as i32) <= BLOCK_32X32 as i32)
}

#[inline]
pub(crate) extern "C-unwind" fn is_interintra_allowed_mode(mode: PREDICTION_MODE) -> i32 {
    i32::from(
        (mode as i32) >= SINGLE_INTER_MODE_START as i32
            && (mode as i32) < SINGLE_INTER_MODE_END as i32,
    )
}

#[inline]
pub(crate) fn interintra_allowed_ref(rf: &[MV_REFERENCE_FRAME; 2]) -> bool {
    i32::from(rf[0]) > INTRA_FRAME as i32 && i32::from(rf[1]) <= INTRA_FRAME as i32
}

#[inline]
fn interintra_pred_fields(
    bsize: BLOCK_SIZE,
    mode: PREDICTION_MODE,
    rf: [MV_REFERENCE_FRAME; 2],
) -> bool {
    i32::from(rf[0]) > INTRA_FRAME
        && i32::from(rf[1]) == INTRA_FRAME
        && interintra_allowed_fields(bsize, mode, rf)
}

#[inline]
pub(crate) extern "C-unwind" fn is_masked_compound_type(type_0: COMPOUND_TYPE) -> i32 {
    i32::from(matches!(type_0 as u32, COMPOUND_WEDGE | COMPOUND_DIFFWTD))
}

#[inline]
pub(crate) extern "C-unwind" fn is_motion_variation_allowed_bsize(bsize: BLOCK_SIZE) -> i32 {
    c_assert!(
        (bsize as i32) < BLOCK_SIZES_ALL as i32,
        c"bsize < BLOCK_SIZES_ALL",
        c"upstream/aom/av1/common/blockd.h",
        1461,
        c"is_motion_variation_allowed_bsize"
    );
    i32::from(block_size_wide[bsize as usize].min(block_size_high[bsize as usize]) >= 8)
}

#[inline]
fn is_nontrans_gm_candidate(mode: PREDICTION_MODE, bsize: BLOCK_SIZE) -> bool {
    matches!(mode as u32, GLOBALMV | GLOBAL_GLOBALMV)
        && mi_size_wide[bsize as usize].min(mi_size_high[bsize as usize]) >= 2
}

#[inline]
fn nontrans_gm_core(
    mode: PREDICTION_MODE,
    bsize: BLOCK_SIZE,
    rf: [MV_REFERENCE_FRAME; 2],
    mut wmtype_at: impl FnMut(usize) -> TransformationType,
) -> i32 {
    if !is_nontrans_gm_candidate(mode, bsize) {
        return 0;
    }
    let n = 1 + usize::from(i32::from(rf[1]) > INTRA_FRAME);
    i32::from((0..n).all(|i| u32::from(wmtype_at(rf[i] as usize)) != TRANSLATION))
}

// SAFETY: caller guarantees `xd` and `mbmi` point to initialized structs, and
// `xd.global_motion` covers `REF_FRAMES` entries when `mbmi` is >=8x8 global motion.
#[inline]
pub(crate) unsafe extern "C-unwind" fn is_nontrans_global_motion(
    xd: *const MACROBLOCKD,
    m: *const MB_MODE_INFO,
) -> i32 {
    nontrans_gm_core((*m).mode, (*m).bsize, (*m).ref_frame, |r| {
        (*(*xd).global_motion.add(r)).wmtype
    })
}

#[inline]
pub(crate) extern "C-unwind" fn is_rect_tx(tx_size: TX_SIZE) -> i32 {
    i32::from((tx_size as i32) >= TX_SIZES as i32)
}

#[inline]
fn motion_variation_eligible(
    bsize: BLOCK_SIZE,
    mode: PREDICTION_MODE,
    rf1: MV_REFERENCE_FRAME,
    num_proj_ref: u8,
    allow_wm: i32,
    force_int: i32,
) -> bool {
    is_motion_variation_allowed_bsize(bsize) != 0
        && is_inter_mode(mode) != 0
        && i32::from(rf1) != INTRA_FRAME as i32
        && i32::from(rf1) <= INTRA_FRAME as i32
        && num_proj_ref >= 1
        && allow_wm != 0
        && force_int == 0
}

#[inline]
fn allowed_motion_mode_fields(
    gm_type: TransformationType,
    force_int: i32,
    is_scaled: bool,
    overlappable: bool,
    bsize: BLOCK_SIZE,
    mode: PREDICTION_MODE,
    rf1: MV_REFERENCE_FRAME,
    num_proj_ref: u8,
    allow_wm: i32,
) -> MOTION_MODE {
    if !overlappable || (force_int == 0 && is_global_mv_fields(bsize, mode, gm_type)) {
        return SIMPLE_TRANSLATION as MOTION_MODE;
    }
    if is_motion_variation_allowed_bsize(bsize) != 0
        && is_inter_mode(mode) != 0
        && i32::from(rf1) != INTRA_FRAME
        && i32::from(rf1) <= INTRA_FRAME
    {
        c_assert!(
            i32::from(rf1) <= INTRA_FRAME,
            c"!has_second_ref(mbmi)",
            c"upstream/aom/av1/common/blockd.h",
            1488,
            c"motion_mode_allowed"
        );
        if num_proj_ref >= 1 && allow_wm != 0 && force_int == 0 && !is_scaled {
            return WARPED_CAUSAL as MOTION_MODE;
        }
        return OBMC_CAUSAL as MOTION_MODE;
    }
    SIMPLE_TRANSLATION as MOTION_MODE
}

// SAFETY: caller guarantees `xd` and `m` point to initialized structs, `gm`
// covers `m.ref_frame[0]` when `cur_frame_force_integer_mv == 0`, and
// `xd.block_ref_scale_factors[0]` is valid when warped motion is checked.
#[inline]
pub(crate) unsafe extern "C-unwind" fn motion_mode_allowed(
    gm: *const WarpedMotionParams,
    xd: *const MACROBLOCKD,
    m: *const MB_MODE_INFO,
    allow_wm: i32,
) -> MOTION_MODE {
    BC::new(BO::MotionMode(gm, xd, m, allow_wm))
        .exec()
        .motion_mode()
}

#[inline]
pub(crate) extern "C-unwind" fn tx_size_from_tx_mode(
    bsize: BLOCK_SIZE,
    tx_mode: TX_MODE,
) -> TX_SIZE {
    let largest_tx_size = tx_mode_to_biggest_tx_size[tx_mode as usize];
    let max_rect_tx_size = max_txsize_rect_lookup[bsize as usize];
    if bsize == BLOCK_4X4 {
        return max_txsize_lookup[bsize as usize].min(largest_tx_size);
    }
    if (txsize_sqr_map[max_rect_tx_size as usize] as i32) <= largest_tx_size as i32 {
        max_rect_tx_size
    } else {
        largest_tx_size
    }
}

#[inline]
pub(crate) fn for_each_txk_cell(
    blk_row: usize,
    blk_col: usize,
    tx_size: TX_SIZE,
    mut f: impl FnMut(usize, usize),
) {
    f(blk_row, blk_col);
    let txw = tx_size_wide_unit[tx_size as usize] as usize;
    let txh = tx_size_high_unit[tx_size as usize] as usize;
    if txw == tx_size_wide_unit[TX_64X64 as usize] as usize
        || txh == tx_size_high_unit[TX_64X64 as usize] as usize
    {
        let tx_unit = tx_size_wide_unit[TX_16X16 as usize] as usize;
        let mut idy = 0;
        while idy < txh {
            let mut idx = 0;
            while idx < txw {
                f(blk_row + idy, blk_col + idx);
                idx += tx_unit;
            }
            idy += tx_unit;
        }
    }
}

// SAFETY: caller guarantees `xd` points to an initialized `MACROBLOCKD` with
// non-negative `tx_type_map_stride`, `blk_row`, and `blk_col`, and
// `xd.tx_type_map` covers `(blk_row, blk_col)` and, for 64-wide/high
// transforms, all `(blk_row + idy, blk_col + idx)` cells written at stride
// `xd.tx_type_map_stride`. Writes strictly the target block's cells via raw
// pointers so concurrent workers may update disjoint blocks in the frame-wide
// `tx_type_map`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn update_txk_array(
    xd: *mut MACROBLOCKD,
    blk_row: i32,
    blk_col: i32,
    tx_size: TX_SIZE,
    tx_type: TX_TYPE,
) {
    BC::new(BO::UpdateTxk(xd, blk_row, blk_col, tx_size, tx_type)).exec();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tx_size_and_eob_helpers() {
        assert_eq!(
            av1_get_adjusted_tx_size(TX_64X64 as TX_SIZE),
            TX_32X32 as TX_SIZE
        );
        assert_eq!(
            av1_get_adjusted_tx_size(TX_64X32 as TX_SIZE),
            TX_32X32 as TX_SIZE
        );
        assert_eq!(
            av1_get_adjusted_tx_size(TX_32X64 as TX_SIZE),
            TX_32X32 as TX_SIZE
        );
        assert_eq!(
            av1_get_adjusted_tx_size(TX_64X16 as TX_SIZE),
            TX_32X16 as TX_SIZE
        );
        assert_eq!(
            av1_get_adjusted_tx_size(TX_16X64 as TX_SIZE),
            TX_16X32 as TX_SIZE
        );
        assert_eq!(
            av1_get_adjusted_tx_size(TX_16X16 as TX_SIZE),
            TX_16X16 as TX_SIZE
        );

        assert_eq!(av1_get_max_eob(TX_64X64 as TX_SIZE), 1024);
        assert_eq!(av1_get_max_eob(TX_64X32 as TX_SIZE), 1024);
        assert_eq!(av1_get_max_eob(TX_16X64 as TX_SIZE), 512);
        assert_eq!(av1_get_max_eob(TX_8X8 as TX_SIZE), 64);

        assert_eq!(
            av1_get_ext_tx_set_type(TX_64X64 as TX_SIZE, 1, 0),
            EXT_TX_SET_DCTONLY as TxSetType
        );
        assert_eq!(
            av1_get_ext_tx_set_type(TX_32X32 as TX_SIZE, 1, 0),
            EXT_TX_SET_DCT_IDTX as TxSetType
        );
        assert_eq!(
            av1_get_ext_tx_set_type(TX_32X32 as TX_SIZE, 0, 0),
            EXT_TX_SET_DCTONLY as TxSetType
        );
        assert_eq!(
            av1_get_ext_tx_set_type(TX_8X8 as TX_SIZE, 1, 0),
            EXT_TX_SET_ALL16 as TxSetType
        );
        assert_eq!(
            av1_get_ext_tx_set_type(TX_16X16 as TX_SIZE, 0, 0),
            EXT_TX_SET_DTT4_IDTX as TxSetType
        );
    }

    #[test]
    fn palette_partition_and_txk_map() {
        assert_eq!(av1_allow_palette(1, BLOCK_4X4), 0);
        assert_eq!(av1_allow_palette(1, BLOCK_8X8), 1);
        assert_eq!(av1_allow_palette(1, BLOCK_64X64), 1);
        assert_eq!(av1_allow_palette(1, BLOCK_128X128), 0);
        assert_eq!(av1_allow_palette(0, BLOCK_16X16), 0);

        assert_eq!(
            get_partition_subsize(BLOCK_16X16, PARTITION_SPLIT as PARTITION_TYPE),
            BLOCK_8X8
        );
        assert_eq!(
            get_partition_subsize(BLOCK_16X16, PARTITION_INVALID as PARTITION_TYPE),
            BLOCK_INVALID
        );

        #[derive(Copy, Clone)]
        struct SendMap(*mut u8);
        impl SendMap {
            fn as_ptr(self) -> *mut u8 {
                self.0
            }
        }
        // SAFETY: test threads write strictly disjoint blocks inside `buf`.
        unsafe impl Send for SendMap {}

        let stride = 32usize;
        let mut buf = vec![0u8; stride * 20];
        let base = SendMap(buf.as_mut_ptr());

        std::thread::scope(|s| {
            let t1 = s.spawn(move || {
                // SAFETY: `MACROBLOCKD` is a C-layout POD struct.
                let mut xd: MACROBLOCKD = unsafe { core::mem::zeroed() };
                xd.tx_type_map = base.as_ptr();
                xd.tx_type_map_stride = stride as i32;
                // SAFETY: writes block `(2, 0..16)` and `(1, 3)` (disjoint from column 16..32).
                unsafe {
                    update_txk_array(&raw mut xd, 2, 0, TX_64X16 as TX_SIZE, IDTX as TX_TYPE);
                    update_txk_array(&raw mut xd, 1, 3, TX_8X8 as TX_SIZE, ADST_DCT as TX_TYPE);
                }
            });
            let t2 = s.spawn(move || {
                // SAFETY: `MACROBLOCKD` is a C-layout POD struct.
                let mut xd: MACROBLOCKD = unsafe { core::mem::zeroed() };
                xd.tx_type_map = base.as_ptr();
                xd.tx_type_map_stride = stride as i32;
                // SAFETY: writes block `(2, 16..32)` and `(1, 19)` (disjoint from column 0..16).
                unsafe {
                    update_txk_array(&raw mut xd, 2, 16, TX_64X16 as TX_SIZE, V_DCT as TX_TYPE);
                    update_txk_array(&raw mut xd, 1, 19, TX_8X8 as TX_SIZE, H_DCT as TX_TYPE);
                }
            });
            t1.join().unwrap();
            t2.join().unwrap();
        });

        for dx in (0..16).step_by(4) {
            assert_eq!(buf[2 * stride + dx], IDTX as u8);
            assert_eq!(buf[2 * stride + 16 + dx], V_DCT as u8);
        }
        assert_eq!(buf[2 * stride + 1], 0);
        assert_eq!(buf[2 * stride + 17], 0);
        assert_eq!(buf[stride + 3], ADST_DCT as u8);
        assert_eq!(buf[stride + 19], H_DCT as u8);
    }

    #[test]
    fn reset_lf_and_tx_type_under_miri() {
        // SAFETY: zeroed C structs are valid for the fields exercised.
        let mut xd: MACROBLOCKD = unsafe { core::mem::zeroed() };
        xd.delta_lf_from_base = 9;
        xd.delta_lf = [1, 2, 3, 4];
        // SAFETY: `xd` is initialized and exclusively owned here.
        unsafe { av1_reset_loop_filter_delta(&raw mut xd, 3) };
        assert_eq!(xd.delta_lf_from_base, 0);
        assert_eq!(xd.delta_lf, [0, 0, 0, 0]);

        let mut map = [DCT_DCT as u8; 16];
        map[5] = ADST_DCT as u8;
        let mut mi: MB_MODE_INFO = unsafe { core::mem::zeroed() };
        mi.ref_frame = [LAST_FRAME as i8, NONE_FRAME as i8];
        let mut mi_ptr: *mut MB_MODE_INFO = &raw mut mi;
        xd.mi = &raw mut mi_ptr;
        xd.tx_type_map = map.as_mut_ptr();
        xd.tx_type_map_stride = 4;
        // SAFETY: `xd`, `*xd.mi`, and `xd.tx_type_map` cover `(1, 1)`.
        let tt = unsafe {
            av1_get_tx_type(
                &raw const xd,
                PLANE_TYPE_Y as PLANE_TYPE,
                1,
                1,
                TX_8X8 as TX_SIZE,
                0,
            )
        };
        assert_eq!(tt, ADST_DCT as TX_TYPE);
    }

    #[test]
    #[should_panic]
    fn blockd_call_rejects_oob_txk_write() {
        let mut map = [0u8; 16];
        let mut xd: MACROBLOCKD = unsafe { core::mem::zeroed() };
        xd.tx_type_map = map.as_mut_ptr();
        xd.tx_type_map_stride = 4;
        // SAFETY: valid `UpdateTxk` op for cell `(0, 0)` of `TX_8X8`.
        let mut call = unsafe {
            BC::new(BO::UpdateTxk(
                &raw mut xd,
                0,
                0,
                TX_8X8 as TX_SIZE,
                IDTX as TX_TYPE,
            ))
        };
        let _ = call.step(env::Step::TxkWr(4096, 0));
    }

    #[test]
    #[should_panic]
    fn blockd_call_rejects_oob_clear_plane() {
        let mut xd: MACROBLOCKD = unsafe { core::mem::zeroed() };
        xd.is_chroma_ref = false;
        // SAFETY: valid `ResetEnt` op for 1 active plane (`is_chroma_ref == false`).
        let mut call = unsafe { BC::new(BO::ResetEnt(&raw mut xd, BLOCK_8X8, 3)) };
        let _ = call.step(env::Step::Clear(1));
    }

    #[test]
    #[should_panic]
    fn blockd_call_rejects_oob_lr_plane() {
        let mut xd: MACROBLOCKD = unsafe { core::mem::zeroed() };
        // SAFETY: valid `ResetLr` op for `np = 1`.
        let mut call = unsafe { BC::new(BO::ResetLr(&raw mut xd, 1)) };
        let _ = call.step(env::Step::Lr(2));
    }
}
