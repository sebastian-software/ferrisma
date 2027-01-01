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

// Ported from upstream/aom/av1/common/cdef.c.

use core::ptr::null_mut as nl;
use core::slice::{from_raw_parts as sr, from_raw_parts_mut as srm};

use crate::aom_ports::mem::CONVERT_TO_SHORTPTR;
use crate::av1::common::av1_common_int::av1_num_planes;
use crate::av1::common::av1_rtcd::{cdef_copy_rect8_16bit_to_16bit, cdef_copy_rect8_8bit_to_16bit};
use crate::av1::common::reconinter::av1_setup_dst_planes;
use crate::types::*;

mod env {
    use core::marker::PhantomData;
    use core::ptr;

    use crate::aom_ports::mem::CONVERT_TO_SHORTPTR;
    use crate::av1::common::av1_common_int::av1_num_planes;
    use crate::av1::common::cdef_block::{av1_cdef_filter_fb as flt, fill_rect};
    use crate::platform::{sync_op, SyncOp};
    use crate::types::*;

    use super::{
        av1_cdef_compute_sb_list as sbl, av1_cdef_copy_sb8_16_highbd, av1_cdef_copy_sb8_16_lowbd,
        copy_rect,
    };

    #[derive(Clone, Copy)]
    pub(super) struct PlaneInfo {
        pub dst_stride: i32,
        pub ss_x: i32,
        pub ss_y: i32,
    }

    #[derive(Clone, Copy)]
    pub(super) enum BufKind {
        Src,
        TopLine(usize),
        BotLine(usize),
        Col(usize),
    }

    pub(super) enum RowOp<'b> {
        CopySb {
            dst_src: bool,
            plane: usize,
            doff: isize,
            ds: i32,
            voff: i32,
            hoff: i32,
            v: i32,
            h: i32,
        },
        SetLinePtrs {
            plane: usize,
            top_off: isize,
            bot_off: isize,
            fb: &'b mut CdefBlockInfo,
        },
        CopyRect {
            dst: BufKind,
            doff: isize,
            ds: i32,
            src: BufKind,
            soff: isize,
            ss: i32,
            v: i32,
            h: i32,
        },
        FillSrc {
            off: isize,
            v: i32,
            h: i32,
        },
        FilterPlane {
            plane: usize,
            fb: &'b mut CdefBlockInfo,
        },
        SbList {
            fbr: i32,
            fbc: i32,
            fb: &'b mut CdefBlockInfo,
        },
        ReadStrength {
            fbr: i32,
            fbc: i32,
        },
        CheckMtExit,
    }

    fn check_rect_bounds(off: isize, stride: i32, v: i32, h: i32, cap: usize) {
        assert!(off >= 0 && stride >= 0 && v >= 0 && h >= 0);
        if v == 0 || h == 0 {
            return;
        }
        let end = (off as usize)
            .checked_add(
                (v as usize - 1)
                    .checked_mul(stride as usize)
                    .expect("stride overflow"),
            )
            .and_then(|x| x.checked_add(h as usize))
            .expect("rect offset overflow");
        assert!(end <= cap, "rect OOB: {end} > {cap}");
    }

    struct CdefMeta {
        mi_rows: i32,
        mi_cols: i32,
        mi_stride: i32,
        mi_grid_base: *mut *mut MB_MODE_INFO,
        num_planes: usize,
        subsampling_x: i32,
        use_highbd: bool,
        bit_depth: u32,
        cdef_damping: i32,
        allocated_num_workers: i32,
        cdef_strengths: [i32; 16],
        cdef_uv_strengths: [i32; 16],
        plane_dst: [*mut u8; 3],
        planes: [PlaneInfo; 3],
        plane_w: [i64; 3],
        plane_h: [i64; 3],
        line_cap: [usize; 3],
        col_cap: [usize; 3],
    }

    struct CdefBufs {
        lb: [*mut u16; 3],
        tl: [*mut u16; 3],
        bl: [*mut u16; 3],
        cb: [*mut u16; 3],
        tc: [usize; 3],
        bc: [usize; 3],
    }

    struct CdefPtrs {
        cm: *const AV1_COMMON,
        src: *mut u16,
        cs: *mut AV1CdefSyncData,
    }

    pub(super) struct CdefRowEnv<'a> {
        p: CdefPtrs,
        m: CdefMeta,
        b: CdefBufs,
        _marker: PhantomData<&'a AV1_COMMON>,
    }

    fn build_meta(
        mp: &CommonModeInfoParams,
        sq: &SequenceHeader,
        ci: &CdefInfo,
        xpl: &[macroblockd_plane; 3],
        np: usize,
        has_lb: bool,
        has_cb: bool,
    ) -> CdefMeta {
        let seq_ss_x = sq.subsampling_x;
        assert!((0..=1).contains(&seq_ss_x));
        let (mut plane_dst, mut plane_w, mut plane_h) =
            ([ptr::null_mut(); 3], [0i64; 3], [0i64; 3]);
        let (mut line_cap, mut col_cap) = ([0usize; 3], [0usize; 3]);
        let mut planes = [PlaneInfo {
            dst_stride: 0,
            ss_x: 0,
            ss_y: 0,
        }; 3];
        let luma_st = ((i64::from(mp.mi_cols.max(0)) << 2) + 15) & !15;
        let aligned_mi_rows = (i64::from(mp.mi_rows.max(0)) + 1) & !1;
        for p in 0..np {
            let d = &xpl[p];
            let (dst_stride, ss_x, ss_y) = (d.dst.stride, d.subsampling_x, d.subsampling_y);
            assert!((0..=1).contains(&ss_x) && (0..=1).contains(&ss_y) && dst_stride >= 0);
            plane_dst[p] = d.dst.buf;
            planes[p] = PlaneInfo {
                dst_stride,
                ss_x,
                ss_y,
            };
            plane_w[p] = luma_st >> ss_x;
            plane_h[p] = aligned_mi_rows << (MI_SIZE_LOG2 - ss_y);
            let st = (luma_st >> if p == 0 { 0 } else { seq_ss_x }) as usize;
            let (lb_sz, cb_sz) = (
                ci.allocated_linebuf_size[p] / 2,
                ci.allocated_colbuf_size[p] / 2,
            );
            if has_lb {
                line_cap[p] = if lb_sz > 0 {
                    lb_sz
                } else {
                    3 * CDEF_VBORDER as usize * st
                };
            }
            if has_cb {
                let bh = ((CDEF_BLOCKSIZE << (MI_SIZE_LOG2 - ss_y)) + 2 * CDEF_VBORDER) as usize;
                col_cap[p] = if cb_sz > 0 {
                    cb_sz
                } else {
                    bh * CDEF_HBORDER as usize
                };
            }
        }
        CdefMeta {
            mi_rows: mp.mi_rows,
            mi_cols: mp.mi_cols,
            mi_stride: mp.mi_stride,
            mi_grid_base: mp.mi_grid_base,
            num_planes: np,
            subsampling_x: seq_ss_x,
            use_highbd: sq.use_highbitdepth != 0,
            bit_depth: sq.bit_depth as u32,
            cdef_damping: ci.cdef_damping,
            allocated_num_workers: ci.allocated_num_workers,
            cdef_strengths: ci.cdef_strengths,
            cdef_uv_strengths: ci.cdef_uv_strengths,
            plane_dst,
            planes,
            plane_w,
            plane_h,
            line_cap,
            col_cap,
        }
    }

    fn copy_ptr_arr(s: &[*mut u16], n: usize) -> [*mut u16; 3] {
        let mut out = [ptr::null_mut(); 3];
        if !s.is_empty() {
            out[..n].copy_from_slice(&s[..n]);
        }
        out
    }

    fn build_bufs(
        lbs: &[*mut u16],
        cbs: &[*mut u16],
        lcap: &[usize; 3],
        np: usize,
        fb_ptrs: Option<(&[*mut u16; 3], &[*mut u16; 3])>,
    ) -> CdefBufs {
        let (lb, cb) = (copy_ptr_arr(lbs, np), copy_ptr_arr(cbs, np));
        let (mut tl, mut bl, mut tc, mut bc) =
            ([ptr::null_mut(); 3], [ptr::null_mut(); 3], [0; 3], [0; 3]);
        if let Some((t, b)) = fb_ptrs {
            let tail = |base: *mut u16, cap: usize, p_ptr: *mut u16| -> usize {
                if p_ptr.is_null() {
                    return 0;
                }
                assert!(!base.is_null() && p_ptr.addr() >= base.addr());
                let diff = p_ptr.addr() - base.addr();
                assert!(diff % core::mem::size_of::<u16>() == 0);
                let off = diff / core::mem::size_of::<u16>();
                assert!(off <= cap);
                cap - off
            };
            for p in 0..np {
                (tl[p], bl[p]) = (t[p], b[p]);
                (tc[p], bc[p]) = (tail(lb[p], lcap[p], t[p]), tail(lb[p], lcap[p], b[p]));
            }
        }
        CdefBufs {
            lb,
            tl,
            bl,
            cb,
            tc,
            bc,
        }
    }

    impl<'a> CdefRowEnv<'a> {
        // SAFETY: caller guarantees `cm` and `xd` are non-null and valid for
        // concurrent per-field read-only access for `'a` with non-null
        // `(*cm).seq_params`; when `(*cm).mi_params.mi_grid_base` is non-null,
        // it covers `mi_rows.max(0)` rows of `mi_cols.max(0)` `*mut MB_MODE_INFO`
        // pointers at `mi_stride`, each null or pointing to a readable `MB_MODE_INFO`;
        // for each `p < num_planes`, when `(*xd).plane[p].dst.buf` is non-null, it
        // covers at least `((mi_rows.max(0) + 1) & !1) << (MI_SIZE_LOG2 - ss_y)` rows
        // of `(((mi_cols.max(0) << 2) + 15) & !15) >> ss_x` elements at `dst.stride`
        // (`u8` for lowbd, `CONVERT_TO_BYTEPTR`-encoded `u16` for highbd) disjoint
        // from `src`/`linebuf`/`colbuf`; `src` (when non-null) is 16-byte aligned and
        // covers `CDEF_INBUF_SIZE` `u16`s; `linebuf`/`colbuf` (when non-null) hold
        // `num_planes` valid CDEF buffers matching `cm.cdef_info` sizes (or default
        // single-threaded sizes when `allocated_*_size[p] == 0`); `fb_ptrs` (when
        // `Some`) holds null or sub-slice pointers inside `linebuf[p]`; `cdef_sync`
        // (when non-null with `allocated_num_workers > 1`) has an initialized `mutex_`;
        // and CDEF RTCD dispatch pointers are initialized for `CopySb`/`FilterPlane`.
        #[inline]
        pub(super) unsafe fn new(
            cm: *const AV1_COMMON,
            xd: *const MACROBLOCKD,
            lbp: *mut *mut u16,
            cbp: *mut *mut u16,
            src: *mut u16,
            cs: *mut AV1CdefSyncData,
            fb: Option<(&[*mut u16; 3], &[*mut u16; 3])>,
        ) -> Self {
            assert!(!cm.is_null() && !xd.is_null() && !(*cm).seq_params.is_null());
            let n = usize::try_from(av1_num_planes(cm)).unwrap();
            assert!(n <= 3);
            let l = (!lbp.is_null()).then(|| super::sr(lbp, n)).unwrap_or(&[]);
            let c = (!cbp.is_null()).then(|| super::sr(cbp, n)).unwrap_or(&[]);
            let (mp, sq, ci) = (&(*cm).mi_params, &*(*cm).seq_params, &(*cm).cdef_info);
            let m = build_meta(mp, sq, ci, &(*xd).plane, n, !l.is_empty(), !c.is_empty());
            let (p, b) = (
                CdefPtrs { cm, src, cs },
                build_bufs(l, c, &m.line_cap, n, fb),
            );
            Self {
                p,
                m,
                b,
                _marker: PhantomData,
            }
        }

        pub(super) fn mi_rows(&self) -> i32 {
            self.m.mi_rows
        }
        pub(super) fn mi_cols(&self) -> i32 {
            self.m.mi_cols
        }
        pub(super) fn num_planes(&self) -> usize {
            self.m.num_planes
        }
        pub(super) fn subsampling_x(&self) -> i32 {
            self.m.subsampling_x
        }
        pub(super) fn bit_depth(&self) -> u32 {
            self.m.bit_depth
        }
        pub(super) fn cdef_damping(&self) -> i32 {
            self.m.cdef_damping
        }
        pub(super) fn strengths(&self) -> (&[i32; 16], &[i32; 16]) {
            (&self.m.cdef_strengths, &self.m.cdef_uv_strengths)
        }
        pub(super) fn src_ptr(&self) -> *mut u16 {
            self.p.src
        }
        pub(super) fn plane_info(&self, p: usize) -> PlaneInfo {
            assert!(p < self.m.num_planes);
            self.m.planes[p]
        }
        pub(super) fn plane_dst(&self, p: usize) -> *mut u8 {
            assert!(p < self.m.num_planes);
            self.m.plane_dst[p]
        }

        fn resolve_buf(&self, k: BufKind) -> (*mut u16, usize) {
            match k {
                BufKind::Src => {
                    assert!(!self.p.src.is_null());
                    (self.p.src, CDEF_INBUF_SIZE as usize)
                }
                BufKind::TopLine(p) => {
                    assert!(p < self.m.num_planes && !self.b.tl[p].is_null());
                    (self.b.tl[p], self.b.tc[p])
                }
                BufKind::BotLine(p) => {
                    assert!(p < self.m.num_planes && !self.b.bl[p].is_null());
                    (self.b.bl[p], self.b.bc[p])
                }
                BufKind::Col(p) => {
                    assert!(p < self.m.num_planes && !self.b.cb[p].is_null());
                    (self.b.cb[p], self.m.col_cap[p])
                }
            }
        }

        pub(super) fn exec(&self, op: RowOp<'_>) -> i32 {
            let m = &self.m;
            match &op {
                RowOp::CopySb {
                    dst_src,
                    plane: p,
                    doff,
                    ds,
                    voff,
                    hoff,
                    v,
                    h,
                } => {
                    assert!(
                        *p < m.num_planes
                            && !m.plane_dst[*p].is_null()
                            && *voff >= 0
                            && *hoff >= 0
                            && *v >= 0
                            && *h >= 0
                    );
                    let (bp, cap) = if *dst_src {
                        (self.p.src, CDEF_INBUF_SIZE as usize)
                    } else {
                        (self.b.lb[*p], m.line_cap[*p])
                    };
                    assert!(!bp.is_null());
                    check_rect_bounds(*doff, *ds, *v, *h, cap);
                    if *v == 0 || *h == 0 {
                        return 0;
                    }
                    let v_end = i64::from(*voff)
                        .checked_add(i64::from(*v))
                        .expect("plane_dst voff + v overflow");
                    let h_end = i64::from(*hoff)
                        .checked_add(i64::from(*h))
                        .expect("plane_dst hoff + h overflow");
                    assert!(
                        v_end <= m.plane_h[*p] && h_end <= m.plane_w[*p],
                        "CopySb plane_dst rect OOB"
                    );
                    let _ = (v_end - 1)
                        .checked_mul(i64::from(m.planes[*p].dst_stride))
                        .and_then(|o| o.checked_add(h_end))
                        .and_then(|o| isize::try_from(o).ok())
                        .expect("plane_dst offset overflow");
                }
                RowOp::SetLinePtrs {
                    plane: p,
                    top_off,
                    bot_off,
                    ..
                } => {
                    assert!(
                        *p < m.num_planes
                            && !self.b.lb[*p].is_null()
                            && *top_off >= 0
                            && *bot_off >= 0
                    );
                    assert!(
                        (*top_off as usize) <= m.line_cap[*p]
                            && (*bot_off as usize) <= m.line_cap[*p]
                    );
                }
                RowOp::CopyRect {
                    dst,
                    doff,
                    ds,
                    src,
                    soff,
                    ss,
                    v,
                    h,
                } => {
                    let ((dptr, dc), (sptr, sc)) = (self.resolve_buf(*dst), self.resolve_buf(*src));
                    check_rect_bounds(*doff, *ds, *v, *h, dc);
                    check_rect_bounds(*soff, *ss, *v, *h, sc);
                    if *v == 0 || *h == 0 {
                        return 0;
                    }
                    let elem = core::mem::size_of::<u16>() as u128;
                    let d_start = (dptr.addr() as u128) + (*doff as u128) * elem;
                    let d_end =
                        d_start + (((*v as u128 - 1) * (*ds as u128)) + (*h as u128)) * elem;
                    let s_start = (sptr.addr() as u128) + (*soff as u128) * elem;
                    let s_end =
                        s_start + (((*v as u128 - 1) * (*ss as u128)) + (*h as u128)) * elem;
                    assert!(
                        d_end <= s_start || s_end <= d_start,
                        "CopyRect src and dst overlap"
                    );
                }
                RowOp::FillSrc { off, v, h } => {
                    assert!(!self.p.src.is_null());
                    check_rect_bounds(*off, CDEF_BSTRIDE, *v, *h, CDEF_INBUF_SIZE as usize);
                    if *v == 0 || *h == 0 {
                        return 0;
                    }
                }
                RowOp::FilterPlane { plane: p, fb } => {
                    assert!(
                        *p < m.num_planes && !self.p.src.is_null() && !m.plane_dst[*p].is_null()
                    );
                    let pi = m.planes[*p];
                    assert!(fb.xdec == pi.ss_x && fb.ydec == pi.ss_y);
                    assert!(fb.cdef_count >= 0 && (fb.cdef_count as usize) <= fb.dlist.len());
                    assert!(fb.roffset >= 0 && fb.coffset >= 0);
                    assert!((0..=4).contains(&fb.coeff_shift) && (0..=16).contains(&fb.damping));
                    let max_str = i32::MAX >> fb.coeff_shift;
                    assert!(
                        (0..=max_str).contains(&fb.level)
                            && (0..=max_str).contains(&fb.sec_strength)
                    );
                    if fb.cdef_count == 0 {
                        return 0;
                    }
                    let (bw_l2, bh_l2) = (3 - fb.xdec, 3 - fb.ydec);
                    let (bw, bh) = (1i64 << bw_l2, 1i64 << bh_l2);
                    let _ = i64::from(pi.dst_stride)
                        .checked_mul(i64::from(fb.roffset))
                        .and_then(|o| o.checked_add(i64::from(fb.coffset)))
                        .and_then(|o| isize::try_from(o).ok())
                        .expect("filter dst offset overflow");
                    for e in &fb.dlist[..fb.cdef_count as usize] {
                        assert!(e.by < 16 && e.bx < 16);
                        assert!((0..8).contains(&fb.dir[usize::from(e.by)][usize::from(e.bx)]));
                        let r1 = i64::from(fb.roffset)
                            .checked_add(i64::from(e.by) << bh_l2)
                            .and_then(|r| r.checked_add(bh))
                            .expect("filter row overflow");
                        let c1 = i64::from(fb.coffset)
                            .checked_add(i64::from(e.bx) << bw_l2)
                            .and_then(|c| c.checked_add(bw))
                            .expect("filter col overflow");
                        assert!(
                            r1 <= m.plane_h[*p] && c1 <= m.plane_w[*p],
                            "FilterPlane block OOB"
                        );
                        let _ = (r1 - 1)
                            .checked_mul(i64::from(pi.dst_stride))
                            .and_then(|o| o.checked_add(c1))
                            .and_then(|o| isize::try_from(o).ok())
                            .expect("filter block dst offset overflow");
                        let in_y = i64::from(CDEF_VBORDER) + (i64::from(e.by) << bh_l2);
                        let in_x = i64::from(CDEF_HBORDER) + (i64::from(e.bx) << bw_l2);
                        let in_end = (in_y + bh + 1) * i64::from(CDEF_BSTRIDE) + (in_x + bw + 2);
                        assert!(in_end <= i64::from(CDEF_INBUF_SIZE));
                    }
                }
                RowOp::SbList { fbr, fbc, .. } | RowOp::ReadStrength { fbr, fbc } => {
                    assert!(
                        *fbr >= 0 && *fbc >= 0 && m.mi_stride >= 0 && !m.mi_grid_base.is_null()
                    );
                    let mr = i64::from(*fbr)
                        .checked_mul(i64::from(MI_SIZE_64X64))
                        .expect("fbr overflow");
                    let mc = i64::from(*fbc)
                        .checked_mul(i64::from(MI_SIZE_64X64))
                        .expect("fbc overflow");
                    assert!(mr < i64::from(m.mi_rows) && mc < i64::from(m.mi_cols));
                    let _ = (i64::from(m.mi_rows) - 1)
                        .checked_mul(i64::from(m.mi_stride))
                        .and_then(|o| o.checked_add(i64::from(m.mi_cols)))
                        .and_then(|o| isize::try_from(o).ok())
                        .expect("mi grid extent overflow");
                    let _ = mr
                        .checked_mul(i64::from(m.mi_stride))
                        .and_then(|o| o.checked_add(mc))
                        .and_then(|o| isize::try_from(o).ok())
                        .expect("mi grid offset overflow");
                }
                RowOp::CheckMtExit => {}
            }
            enum RawOp {
                CopySb(*mut u16, i32, *const u8, i32, i32, i32, i32, i32),
                CopyRect(*mut u16, i32, *const u16, i32, i32, i32),
                FillSrc(*mut u16, i32, i32),
                Filter(
                    *mut u8,
                    *mut u16,
                    i32,
                    *const u16,
                    [i32; 9],
                    *mut [i32; 16],
                    *mut [i32; 16],
                    *mut cdef_list,
                ),
                SbList(*const CommonModeInfoParams, i32, i32, *mut cdef_list),
                Strength(*const *mut MB_MODE_INFO),
                MtExit(*mut AV1CdefSyncData),
            }
            let copy_fn = if m.use_highbd {
                av1_cdef_copy_sb8_16_highbd
            } else {
                av1_cdef_copy_sb8_16_lowbd
            };
            let mut sb_out: Option<&mut i32> = None;
            let raw = match op {
                RowOp::CopySb {
                    dst_src,
                    plane: p,
                    doff,
                    ds,
                    voff,
                    hoff,
                    v,
                    h,
                } => {
                    let d = if dst_src { self.p.src } else { self.b.lb[p] }.wrapping_offset(doff);
                    RawOp::CopySb(
                        d,
                        ds,
                        m.plane_dst[p],
                        voff,
                        hoff,
                        m.planes[p].dst_stride,
                        v,
                        h,
                    )
                }
                RowOp::SetLinePtrs {
                    plane: p,
                    top_off,
                    bot_off,
                    fb,
                } => {
                    fb.top_linebuf[p] = self.b.lb[p].wrapping_offset(top_off);
                    fb.bot_linebuf[p] = self.b.lb[p].wrapping_offset(bot_off);
                    return 0;
                }
                RowOp::CopyRect {
                    dst,
                    doff,
                    ds,
                    src,
                    soff,
                    ss,
                    v,
                    h,
                } => RawOp::CopyRect(
                    self.resolve_buf(dst).0.wrapping_offset(doff),
                    ds,
                    self.resolve_buf(src).0.wrapping_offset(soff),
                    ss,
                    v,
                    h,
                ),
                RowOp::FillSrc { off, v, h } => {
                    RawOp::FillSrc(self.p.src.wrapping_offset(off), v, h)
                }
                RowOp::FilterPlane { plane: p, fb } => {
                    let st = m.planes[p].dst_stride;
                    let off = st as isize * fb.roffset as isize + fb.coffset as isize;
                    let inp = self
                        .p
                        .src
                        .wrapping_offset((CDEF_VBORDER * CDEF_BSTRIDE + CDEF_HBORDER) as isize);
                    let (d8, d16) = if m.use_highbd {
                        (
                            ptr::null_mut(),
                            CONVERT_TO_SHORTPTR(m.plane_dst[p]).wrapping_offset(off),
                        )
                    } else {
                        (m.plane_dst[p].wrapping_offset(off), ptr::null_mut())
                    };
                    let a = [
                        fb.xdec,
                        fb.ydec,
                        p as i32,
                        fb.cdef_count,
                        fb.level,
                        fb.sec_strength,
                        fb.damping,
                        fb.coeff_shift,
                        0,
                    ];
                    RawOp::Filter(
                        d8,
                        d16,
                        st,
                        inp,
                        a,
                        fb.dir.as_mut_ptr(),
                        fb.var.as_mut_ptr(),
                        fb.dlist.as_mut_ptr(),
                    )
                }
                RowOp::SbList { fbr, fbc, fb } => {
                    let mp = self
                        .p
                        .cm
                        .wrapping_byte_add(core::mem::offset_of!(AV1_COMMON, mi_params))
                        .cast();
                    let dl = fb.dlist.as_mut_ptr();
                    sb_out = Some(&mut fb.cdef_count);
                    RawOp::SbList(mp, fbr * MI_SIZE_64X64, fbc * MI_SIZE_64X64, dl)
                }
                RowOp::ReadStrength { fbr, fbc } => {
                    let o = (MI_SIZE_64X64 * fbr) as isize * m.mi_stride as isize
                        + (MI_SIZE_64X64 * fbc) as isize;
                    RawOp::Strength(m.mi_grid_base.wrapping_offset(o))
                }
                RowOp::CheckMtExit => {
                    if self.p.cs.is_null() || m.allocated_num_workers <= 1 {
                        return 0;
                    }
                    RawOp::MtExit(self.p.cs)
                }
            };
            let (nl, mut ret, bs, vl) = (ptr::null_mut(), 0, CDEF_BSTRIDE, CDEF_VERY_LARGE as u16);
            use RawOp as O;
            // SAFETY: `CdefRowEnv::new` guarantees buffer extents, alignment, and
            // disjointness; above checks verified plane indices, non-null pointers,
            // plane/linebuf/colbuf/src rect bounds, `CopyRect` non-overlap,
            // `FilterPlane` subsampling/dlist/dir/strength/damping bounds, and
            // `mi_grid_base` coordinates without overflow.
            unsafe {
                match raw {
                    O::CopySb(d, ds, s, vo, ho, ss, v, h) => copy_fn(d, ds, s, vo, ho, ss, v, h),
                    O::CopyRect(d, ds, s, ss, v, h) => copy_rect(d, ds, s, ss, v, h),
                    O::FillSrc(d, v, h) => fill_rect(d, bs, v, h, vl),
                    O::Filter(d8, d16, st, i, [x, y, p, n, lv, sc, dm, cs, _], dr, vr, dl) => {
                        flt(d8, d16, st, i, x, y, dr, nl, vr, p, dl, n, lv, sc, dm, cs)
                    }
                    O::SbList(mp, r, c, dl) => ret = sbl(mp, r, c, dl, BLOCK_64X64),
                    O::Strength(p) => {
                        ret = (!(*p).is_null())
                            .then(|| i32::from((**p).cdef_strength()))
                            .unwrap_or(-1)
                    }
                    O::MtExit(s) => {
                        let m = (*s).mutex_;
                        sync_op(SyncOp::MutexLock(m));
                        ret = i32::from((*s).cdef_mt_exit);
                        sync_op(SyncOp::MutexUnlock(m));
                    }
                }
            }
            if let Some(cnt) = sb_out {
                *cnt = ret;
            }
            ret
        }
    }
}

#[forbid(unsafe_code)]
mod core_impl {
    use core::mem::MaybeUninit;

    use crate::av1::common::blockd::get_plane_type;
    use crate::types::*;

    use super::env::{BufKind, CdefRowEnv, RowOp};

    #[inline]
    pub(super) fn cdef_sb_list_bounds(
        mi_rows: i32,
        mi_cols: i32,
        mi_row: i32,
        mi_col: i32,
        bs: BLOCK_SIZE,
    ) -> (i32, i32) {
        let maxc_cap = if bs == BLOCK_128X128 || bs == BLOCK_128X64 {
            128 >> 2
        } else {
            64 >> 2
        };
        let maxr_cap = if bs == BLOCK_128X128 || bs == BLOCK_64X128 {
            128 >> 2
        } else {
            64 >> 2
        };
        (
            (mi_rows - mi_row).min(maxr_cap),
            (mi_cols - mi_col).min(maxc_cap),
        )
    }

    #[inline]
    pub(super) fn copy_u8_to_u16_row(src: &[u8], dst: &mut [MaybeUninit<u16>]) {
        for (d, &s) in dst.iter_mut().zip(src) {
            d.write(u16::from(s));
        }
    }

    #[inline]
    pub(super) fn copy_u16_to_u16_row(src: &[u16], dst: &mut [MaybeUninit<u16>]) {
        for (d, &s) in dst.iter_mut().zip(src) {
            d.write(s);
        }
    }

    struct CdefPrepLayout {
        nvfb: i32,
        nhfb: i32,
        cstart: i32,
        cend: i32,
        rend: i32,
        hsize: i32,
        vsize: i32,
        bot_offset: i32,
        stride: i32,
    }

    #[inline]
    #[allow(clippy::too_many_arguments)]
    fn compute_cdef_prep_layout(
        mi_rows: i32,
        mi_cols: i32,
        subsampling_x: i32,
        mi_wide_l2: i32,
        mi_high_l2: i32,
        cdef_left: i32,
        fbc: i32,
        fbr: i32,
        plane: usize,
    ) -> CdefPrepLayout {
        let luma_stride = ((mi_cols << 2) + ((1 << 4) - 1)) & !((1 << 4) - 1);
        let nvfb = (mi_rows + MI_SIZE_64X64 - 1) / MI_SIZE_64X64;
        let nhfb = (mi_cols + MI_SIZE_64X64 - 1) / MI_SIZE_64X64;
        let cstart = if cdef_left == 0 { -CDEF_HBORDER } else { 0 };
        let nhb = (64 >> 2).min(mi_cols - (64 >> 2) * fbc);
        let nvb = (64 >> 2).min(mi_rows - (64 >> 2) * fbr);
        let hsize = nhb << mi_wide_l2;
        let vsize = nvb << mi_high_l2;
        let bot_offset = (vsize + CDEF_VBORDER) * CDEF_BSTRIDE;
        let stride = luma_stride
            >> if plane == AOM_PLANE_Y as usize {
                0
            } else {
                subsampling_x
            };
        let cend = if fbc == nhfb - 1 {
            hsize
        } else {
            hsize + CDEF_HBORDER
        };
        let rend = if fbr == nvfb - 1 {
            vsize
        } else {
            vsize + CDEF_VBORDER
        };
        CdefPrepLayout {
            nvfb,
            nhfb,
            cstart,
            cend,
            rend,
            hsize,
            vsize,
            bot_offset,
            stride,
        }
    }

    #[inline]
    pub(super) fn decode_cdef_strengths(
        strengths: &[i32; 16],
        uv_strengths: &[i32; 16],
        idx: usize,
        num_planes: usize,
    ) -> ([i32; 2], [i32; 2], [bool; 2]) {
        let (mut level, mut sec, mut is_zero) = ([0i32; 2], [0i32; 2], [true; 2]);
        let y = PLANE_TYPE_Y as usize;
        level[y] = strengths[idx] / CDEF_SEC_STRENGTHS;
        sec[y] = strengths[idx] % CDEF_SEC_STRENGTHS;
        sec[y] += i32::from(sec[y] == 3);
        is_zero[y] = level[y] == 0 && sec[y] == 0;
        if num_planes > 1 {
            let uv = PLANE_TYPE_UV as usize;
            level[uv] = uv_strengths[idx] / CDEF_SEC_STRENGTHS;
            sec[uv] = uv_strengths[idx] % CDEF_SEC_STRENGTHS;
            sec[uv] += i32::from(sec[uv] == 3);
            is_zero[uv] = level[uv] == 0 && sec[uv] == 0;
        }
        (level, sec, is_zero)
    }

    #[inline]
    fn copy_or_fill_border(
        env: &CdefRowEnv<'_>,
        cond: bool,
        src_kind: BufKind,
        doff: isize,
        soff: isize,
        ss: i32,
        v: i32,
        h: i32,
    ) {
        if cond {
            env.exec(RowOp::CopyRect {
                dst: BufKind::Src,
                doff,
                ds: CDEF_BSTRIDE,
                src: src_kind,
                soff,
                ss,
                v,
                h,
            });
        } else {
            env.exec(RowOp::FillSrc { off: doff, v, h });
        }
    }

    fn prepare_fb(
        env: &CdefRowEnv<'_>,
        fb: &CdefBlockInfo,
        cdef_left: i32,
        fbc: i32,
        fbr: i32,
        plane: usize,
    ) {
        let l = compute_cdef_prep_layout(
            env.mi_rows(),
            env.mi_cols(),
            env.subsampling_x(),
            fb.mi_wide_l2,
            fb.mi_high_l2,
            cdef_left,
            fbc,
            fbr,
            plane,
        );
        let (bo, hs, vs, st, co) = (
            l.bot_offset as isize,
            l.hsize,
            l.vsize,
            l.stride,
            fb.coffset,
        );
        let (hb, vb) = (CDEF_HBORDER, CDEF_VBORDER);
        env.exec(RowOp::CopySb {
            dst_src: true,
            plane,
            doff: (vb * CDEF_BSTRIDE + hb + l.cstart) as isize,
            ds: CDEF_BSTRIDE,
            voff: fb.roffset,
            hoff: co + l.cstart,
            v: vs,
            h: l.cend - l.cstart,
        });
        let (has_bot, has_top, has_l, has_r) =
            (fbr < l.nvfb - 1, fbr > 0, fbc > 0, fbc < l.nhfb - 1);
        copy_or_fill_border(
            env,
            has_bot,
            BufKind::BotLine(plane),
            bo + hb as isize,
            co as isize,
            st,
            vb,
            hs,
        );
        copy_or_fill_border(
            env,
            has_bot && has_l,
            BufKind::BotLine(plane),
            bo,
            (co - hb) as isize,
            st,
            vb,
            hb,
        );
        copy_or_fill_border(
            env,
            has_bot && has_r,
            BufKind::BotLine(plane),
            bo + (hs + hb) as isize,
            (co + hs) as isize,
            st,
            vb,
            hb,
        );
        copy_or_fill_border(
            env,
            has_top,
            BufKind::TopLine(plane),
            hb as isize,
            co as isize,
            st,
            vb,
            hs,
        );
        copy_or_fill_border(
            env,
            has_top && has_l,
            BufKind::TopLine(plane),
            0,
            (co - hb) as isize,
            st,
            vb,
            hb,
        );
        copy_or_fill_border(
            env,
            has_top && has_r,
            BufKind::TopLine(plane),
            (hs + hb) as isize,
            (co + hs) as isize,
            st,
            vb,
            hb,
        );
        if cdef_left != 0 {
            env.exec(RowOp::CopyRect {
                dst: BufKind::Src,
                doff: 0,
                ds: CDEF_BSTRIDE,
                src: BufKind::Col(plane),
                soff: 0,
                ss: hb,
                v: l.rend + vb,
                h: hb,
            });
        }
        env.exec(RowOp::CopyRect {
            dst: BufKind::Col(plane),
            doff: 0,
            ds: hb,
            src: BufKind::Src,
            soff: hs as isize,
            ss: CDEF_BSTRIDE,
            v: l.rend + vb,
            h: hb,
        });
        if fb.frame_boundary[LEFT as usize] != 0 {
            env.exec(RowOp::FillSrc {
                off: 0,
                v: vs + 2 * vb,
                h: hb,
            });
        }
        if fb.frame_boundary[RIGHT as usize] != 0 {
            env.exec(RowOp::FillSrc {
                off: (hs + hb) as isize,
                v: vs + 2 * vb,
                h: hb,
            });
        }
    }

    pub(super) fn init_fb_row(env: &CdefRowEnv<'_>, fb: &mut CdefBlockInfo, fbr: i32) {
        let (mi_rows, mi_cols) = (env.mi_rows(), env.mi_cols());
        let luma_stride = ((mi_cols << 2) + ((1 << 4) - 1)) & !((1 << 4) - 1);
        let nvfb = (mi_rows + MI_SIZE_64X64 - 1) / MI_SIZE_64X64;
        let ping_pong = (fbr & 1) != 0;
        fb.frame_boundary[TOP as usize] = i32::from(MI_SIZE_64X64 * fbr == 0);
        fb.frame_boundary[BOTTOM as usize] = if fbr != nvfb - 1 {
            i32::from(MI_SIZE_64X64 * (fbr + 1) == mi_rows)
        } else {
            1
        };
        fb.src = env.src_ptr();
        fb.damping = env.cdef_damping();
        fb.coeff_shift = env.bit_depth().saturating_sub(8) as i32;
        fb.dir = [[0; 16]; 16];
        fb.var = [[0; 16]; 16];
        for p in 0..env.num_planes() {
            let pi = env.plane_info(p);
            let offset = (MI_SIZE_64X64 * (fbr + 1)) << (MI_SIZE_LOG2 - pi.ss_y);
            let stride = luma_stride >> pi.ss_x;
            let write_top_off = isize::from(ping_pong) * CDEF_VBORDER as isize * stride as isize;
            let read_top_off = isize::from(!ping_pong) * CDEF_VBORDER as isize * stride as isize;
            let bot_off = ((CDEF_VBORDER << 1) as isize) * stride as isize;
            env.exec(RowOp::SetLinePtrs {
                plane: p,
                top_off: read_top_off,
                bot_off,
                fb,
            });
            if fbr != nvfb - 1 {
                env.exec(RowOp::CopySb {
                    dst_src: false,
                    plane: p,
                    doff: write_top_off,
                    ds: stride,
                    voff: offset - CDEF_VBORDER,
                    hoff: 0,
                    v: CDEF_VBORDER,
                    h: stride,
                });
                env.exec(RowOp::CopySb {
                    dst_src: false,
                    plane: p,
                    doff: bot_off,
                    ds: stride,
                    voff: offset,
                    hoff: 0,
                    v: CDEF_VBORDER,
                    h: stride,
                });
            }
        }
    }

    pub(super) fn run_fb_row_cols(env: &CdefRowEnv<'_>, fb: &mut CdefBlockInfo, fbr: i32) {
        if env.exec(RowOp::CheckMtExit) != 0 {
            return;
        }
        let mi_cols = env.mi_cols();
        let nhfb = (mi_cols + MI_SIZE_64X64 - 1) / MI_SIZE_64X64;
        let np = env.num_planes();
        let mut cdef_left = [1i32; 3];
        for fbc in 0..nhfb {
            fb.frame_boundary[LEFT as usize] = i32::from(MI_SIZE_64X64 * fbc == 0);
            fb.frame_boundary[RIGHT as usize] = if fbc != nhfb - 1 {
                i32::from(MI_SIZE_64X64 * (fbc + 1) == mi_cols)
            } else {
                1
            };
            let str_idx = env.exec(RowOp::ReadStrength { fbr, fbc });
            if str_idx == -1 {
                cdef_left[..np].fill(0);
                continue;
            }
            let (s_y, s_uv) = env.strengths();
            let (level, sec, is_zero) = decode_cdef_strengths(s_y, s_uv, str_idx as usize, np);
            if is_zero[PLANE_TYPE_Y as usize] && is_zero[PLANE_TYPE_UV as usize] {
                cdef_left[..np].fill(0);
                continue;
            }
            if env.exec(RowOp::SbList { fbr, fbc, fb }) == 0 {
                cdef_left[..np].fill(0);
                continue;
            }
            for p in 0..np {
                let ptype = get_plane_type(p as i32) as usize;
                if p != 0 && is_zero[ptype] {
                    cdef_left[p] = 0;
                    continue;
                }
                let pi = env.plane_info(p);
                fb.level = level[ptype];
                fb.sec_strength = sec[ptype];
                fb.dst = env.plane_dst(p);
                fb.dst_stride = pi.dst_stride;
                fb.xdec = pi.ss_x;
                fb.ydec = pi.ss_y;
                fb.mi_wide_l2 = MI_SIZE_LOG2 - pi.ss_x;
                fb.mi_high_l2 = MI_SIZE_LOG2 - pi.ss_y;
                fb.roffset = (MI_SIZE_64X64 * fbr) << fb.mi_high_l2;
                fb.coffset = (MI_SIZE_64X64 * fbc) << fb.mi_wide_l2;
                prepare_fb(env, fb, cdef_left[p], fbc, fbr, p);
                env.exec(RowOp::FilterPlane { plane: p, fb });
                cdef_left[p] = 1;
            }
        }
    }

    pub(super) fn empty_fb_info() -> CdefBlockInfo {
        CdefBlockInfo {
            src: core::ptr::null_mut(),
            top_linebuf: [core::ptr::null_mut(); 3],
            bot_linebuf: [core::ptr::null_mut(); 3],
            dst: core::ptr::null_mut(),
            dlist: [cdef_list { by: 0, bx: 0 }; 256],
            xdec: 0,
            ydec: 0,
            mi_wide_l2: 0,
            mi_high_l2: 0,
            frame_boundary: [0; 4],
            damping: 0,
            coeff_shift: 0,
            level: 0,
            sec_strength: 0,
            cdef_count: 0,
            dir: [[0; 16]; 16],
            var: [[0; 16]; 16],
            dst_stride: 0,
            coffset: 0,
            roffset: 0,
        }
    }

    pub(super) fn compute_sb_list(
        mi_rows: i32,
        mi_cols: i32,
        mi_row: i32,
        mi_col: i32,
        bs: BLOCK_SIZE,
        mut is_skip: impl FnMut(i32, i32) -> bool,
        mut push: impl FnMut(i32, cdef_list),
    ) -> i32 {
        let (maxr, maxc) = cdef_sb_list_bounds(mi_rows, mi_cols, mi_row, mi_col, bs);
        let (bh, bw) = (
            i32::from(crate::av1::common::common_data::mi_size_high[BLOCK_8X8 as usize]),
            i32::from(crate::av1::common::common_data::mi_size_wide[BLOCK_8X8 as usize]),
        );
        let (mut count, mut r) = (0i32, 0);
        while r < maxr {
            let r_lim = (maxr - r).min(bh);
            let mut c = 0;
            while c < maxc {
                let c_lim = (maxc - c).min(bw);
                let mut all_skip = true;
                'chk: for dr in 0..r_lim {
                    for dc in 0..c_lim {
                        if !is_skip(mi_row + r + dr, mi_col + c + dc) {
                            all_skip = false;
                            break 'chk;
                        }
                    }
                }
                if !all_skip {
                    push(
                        count,
                        cdef_list {
                            by: (r >> 1) as u8,
                            bx: (c >> 1) as u8,
                        },
                    );
                    count += 1;
                }
                c += 2;
            }
            r += 2;
        }
        count
    }
}

#[inline]
fn mp_grid(mp: &CommonModeInfoParams) -> (*const *mut MB_MODE_INFO, isize, i32, i32) {
    (
        mp.mi_grid_base,
        mp.mi_stride as isize,
        mp.mi_rows,
        mp.mi_cols,
    )
}

#[inline]
fn rect_dims(ds: i32, ss: i32, w: i32, h: i32) -> (isize, isize, usize, isize) {
    let wu = w.max(0) as usize;
    (
        ds as isize,
        ss as isize,
        wu,
        if wu > 0 { h.max(0) as isize } else { 0 },
    )
}

type CopySbFn = unsafe extern "C-unwind" fn(*mut u16, i32, *const u8, i32, i32, i32, i32, i32);

#[inline]
fn select_copy_sb(hbd: u8) -> CopySbFn {
    if hbd != 0 {
        av1_cdef_copy_sb8_16_highbd
    } else {
        av1_cdef_copy_sb8_16_lowbd
    }
}

// SAFETY: caller guarantees `mp` points to a valid `CommonModeInfoParams` whose
// `mi_grid_base` covers `(mi_row..mi_row+maxr, mi_col..mi_col+maxc)` with null
// or valid `MB_MODE_INFO` pointers at `mi_stride`, and `dlist` has enough
// writable entries for the superblock (up to 256).
pub unsafe extern "C-unwind" fn av1_cdef_compute_sb_list(
    mp: *const CommonModeInfoParams,
    r0: i32,
    c0: i32,
    dl: *mut cdef_list,
    bs: BLOCK_SIZE,
) -> i32 {
    let (g, ms, mr, mc) = mp_grid(&*mp);
    let skip = |r, c| {
        let m = *g.offset(r as isize * ms + c as isize);
        m.is_null() || (*m).skip_txfm != 0
    };
    core_impl::compute_sb_list(mr, mc, r0, c0, bs, skip, |i, e| {
        dl.offset(i as isize).write(e)
    })
}

// SAFETY: caller guarantees `dst` is aligned for `u16` and, when `w > 0 && h > 0`,
// covers `h` writable rows of `w` `u16` at `ds`, and `src` covers `h` readable
// `u8` rows of `w` at `ss` not aliasing `dst`.
pub unsafe extern "C-unwind" fn cdef_copy_rect8_8bit_to_16bit_c(
    dst: *mut u16,
    ds: i32,
    src: *const u8,
    ss: i32,
    w: i32,
    h: i32,
) {
    let (ds, ss, wu, hh) = rect_dims(ds, ss, w, h);
    for i in 0..hh {
        let (s, d) = (
            sr(src.offset(i * ss), wu),
            srm(dst.offset(i * ds).cast(), wu),
        );
        core_impl::copy_u8_to_u16_row(s, d);
    }
}

// SAFETY: caller guarantees `dst` and `src` are aligned for `u16` and, when
// `w > 0 && h > 0`, cover `h` rows of `w` `u16` at `ds`/`ss` without aliasing.
pub unsafe extern "C-unwind" fn cdef_copy_rect8_16bit_to_16bit_c(
    dst: *mut u16,
    ds: i32,
    src: *const u16,
    ss: i32,
    w: i32,
    h: i32,
) {
    let (ds, ss, wu, hh) = rect_dims(ds, ss, w, h);
    for i in 0..hh {
        let (s, d) = (
            sr(src.offset(i * ss), wu),
            srm(dst.offset(i * ds).cast(), wu),
        );
        core_impl::copy_u16_to_u16_row(s, d);
    }
}

// SAFETY: caller guarantees `dst` covers `v x h` writable `u16` at `ds`, `src`
// shifted by `(vo, ho)` covers `v x h` readable `u8` at `ss`, and RTCD is init.
pub unsafe extern "C-unwind" fn av1_cdef_copy_sb8_16_lowbd(
    dst: *mut u16,
    ds: i32,
    src: *const u8,
    vo: i32,
    ho: i32,
    ss: i32,
    v: i32,
    h: i32,
) {
    let s = src.offset(vo as isize * ss as isize + ho as isize);
    cdef_copy_rect8_8bit_to_16bit.expect("non-null")(dst, ds, s, ss, h, v);
}

// SAFETY: caller guarantees `dst` covers `v x h` writable `u16` at `ds`, `src`
// is a `CONVERT_TO_BYTEPTR` handle covering `v x h` readable `u16` at `(vo, ho)`
// with stride `ss`, and RTCD is initialized.
pub unsafe extern "C-unwind" fn av1_cdef_copy_sb8_16_highbd(
    dst: *mut u16,
    ds: i32,
    src: *const u8,
    vo: i32,
    ho: i32,
    ss: i32,
    v: i32,
    h: i32,
) {
    let s = CONVERT_TO_SHORTPTR(src).offset(vo as isize * ss as isize + ho as isize);
    cdef_copy_rect8_16bit_to_16bit.expect("non-null")(dst, ds, s, ss, h, v);
}

// SAFETY: caller guarantees `cm` and `(*cm).seq_params` are valid for reading,
// and `dst`/`src` satisfy the lowbd or highbd contract matching `use_highbitdepth`.
pub unsafe extern "C-unwind" fn av1_cdef_copy_sb8_16(
    cm: *const AV1_COMMON,
    dst: *mut u16,
    ds: i32,
    src: *const u8,
    vo: i32,
    ho: i32,
    ss: i32,
    v: i32,
    h: i32,
) {
    select_copy_sb((*(*cm).seq_params).use_highbitdepth)(dst, ds, src, vo, ho, ss, v, h);
}

// SAFETY: caller guarantees `dst` and `src` are aligned for `u16` and, when
// `v > 0 && h > 0`, cover `v` rows of `h` `u16` at `ds`/`ss` without aliasing.
#[inline]
unsafe fn copy_rect(dst: *mut u16, ds: i32, src: *const u16, ss: i32, v: i32, h: i32) {
    let (ds, ss, wu, hh) = rect_dims(ds, ss, h, v);
    for i in 0..hh {
        let (s, d) = (
            sr(src.offset(i * ss), wu),
            srm(dst.offset(i * ds).cast(), wu),
        );
        core_impl::copy_u16_to_u16_row(s, d);
    }
}

// SAFETY: caller guarantees `cm`, `xd`, and `fb` are valid (`fb` uniquely owned
// for this row), `lb` holds `num_planes` ping-pong row buffers, and `src`
// points to the row's CDEF input scratch buffer.
pub unsafe extern "C-unwind" fn av1_cdef_init_fb_row(
    cm: *const AV1_COMMON,
    xd: *const MACROBLOCKD,
    fb: *mut CdefBlockInfo,
    lb: *mut *mut u16,
    src: *mut u16,
    _sync: *mut AV1CdefSyncData,
    fbr: i32,
) {
    let e = env::CdefRowEnv::new(cm, xd, lb, nl(), src, nl(), None);
    core_impl::init_fb_row(&e, &mut *fb, fbr);
}

// SAFETY: caller guarantees `cm` and `xd` are valid for concurrent read-only
// access to frame/plane metadata, `lb`, `cb`, and `src` are valid per-row/
// per-worker CDEF buffers, `init_fn` is non-null, and `sync` (when non-null
// with `allocated_num_workers > 1`) has an initialized `mutex_`.
pub unsafe extern "C-unwind" fn av1_cdef_fb_row(
    cm: *const AV1_COMMON,
    xd: *mut MACROBLOCKD,
    lb: *mut *mut u16,
    cb: *mut *mut u16,
    src: *mut u16,
    fbr: i32,
    init_fn: cdef_init_fb_row_t,
    sync: *mut AV1CdefSyncData,
    _err: *mut aom_internal_error_info,
) {
    let mut fb = core_impl::empty_fb_info();
    init_fn.expect("non-null")(cm, xd, &raw mut fb, lb, src, sync, fbr);
    let tb = Some((&fb.top_linebuf, &fb.bot_linebuf));
    let e = env::CdefRowEnv::new(cm, xd, lb, cb, src, sync, tb);
    core_impl::run_fb_row_cols(&e, &mut fb, fbr);
}

#[inline]
fn cdef_fb_row_count(mi_rows: i32) -> i32 {
    (mi_rows + MI_SIZE_64X64 - 1) / MI_SIZE_64X64
}

#[inline]
fn run_cdef_frame_rows(mi_rows: i32, mut f: impl FnMut(i32)) {
    for r in 0..cdef_fb_row_count(mi_rows) {
        f(r);
    }
}

// SAFETY: caller guarantees `frame`, `cm`, and `xd` are valid, `cm.cdef_info`'s
// `linebuf`, `colbuf`, and `srcbuf` are allocated for the frame dimensions, and
// `init_fn` is non-null.
pub unsafe extern "C-unwind" fn av1_cdef_frame(
    frame: *mut YV12_BUFFER_CONFIG,
    cm: *mut AV1_COMMON,
    xd: *mut MACROBLOCKD,
    init_fn: cdef_init_fb_row_t,
) {
    av1_setup_dst_planes(
        (&raw mut (*xd).plane).cast(),
        (*(*cm).seq_params).sb_size,
        frame,
        0,
        0,
        0,
        av1_num_planes(cm),
    );
    let (ci, er) = (&raw mut (*cm).cdef_info, (*xd).error_info.cast());
    let (lb, cb, src) = (
        (&raw mut (*ci).linebuf).cast(),
        (&raw mut (*ci).colbuf).cast(),
        (*ci).srcbuf,
    );
    run_cdef_frame_rows((*cm).mi_params.mi_rows, |r| {
        av1_cdef_fb_row(cm, xd, lb, cb, src, r, init_fn, nl(), er)
    });
}

#[cfg(test)]
mod tests {
    use core::mem::MaybeUninit;

    use super::*;
    #[cfg(not(miri))]
    use crate::av1::common::av1_rtcd::av1_rtcd;

    #[test]
    fn cdef_copy_rect_and_row_helpers_handle_uninit_and_negative_stride() {
        const SSTRIDE: usize = 12;
        const DSTRIDE: usize = 16;
        let mut src8 = [0u8; 4 * SSTRIDE];
        let mut src16 = [0u16; 4 * SSTRIDE];
        for r in 0..4 {
            for c in 0..8 {
                src8[r * SSTRIDE + c] = (r * 23 + c * 7 + 5) as u8;
                src16[r * SSTRIDE + c] = (r * 300 + c * 41 + 17) as u16;
            }
        }
        let mut row8 = [MaybeUninit::<u16>::uninit(); 8];
        let mut row16 = [MaybeUninit::<u16>::uninit(); 8];
        core_impl::copy_u8_to_u16_row(&src8[..8], &mut row8);
        core_impl::copy_u16_to_u16_row(&src16[..8], &mut row16);
        for c in 0..8 {
            // SAFETY: initialized by `copy_u8_to_u16_row` and `copy_u16_to_u16_row`.
            unsafe {
                assert_eq!(row8[c].assume_init(), u16::from(src8[c]));
                assert_eq!(row16[c].assume_init(), src16[c]);
            }
        }

        let mut rect_pos = [MaybeUninit::<u16>::uninit(); 4 * DSTRIDE];
        let mut rect_neg = [MaybeUninit::<u16>::uninit(); 4 * DSTRIDE];
        // SAFETY: source and destination buffers each hold 4 rows of 6 elements at their
        // respective strides; negative-stride calls start at row 3.
        unsafe {
            copy_rect(
                rect_pos.as_mut_ptr().cast(),
                DSTRIDE as i32,
                src16.as_ptr(),
                SSTRIDE as i32,
                4,
                6,
            );
            copy_rect(
                rect_neg.as_mut_ptr().add(3 * DSTRIDE).cast(),
                -(DSTRIDE as i32),
                src16.as_ptr().add(3 * SSTRIDE),
                -(SSTRIDE as i32),
                4,
                6,
            );
            // Zero-dimension calls must be no-ops.
            copy_rect(core::ptr::null_mut(), 0, core::ptr::null(), 0, 0, 4);
            copy_rect(core::ptr::null_mut(), 0, core::ptr::null(), 0, 4, 0);
        }
        for r in 0..4 {
            for c in 0..6 {
                // SAFETY: initialized by `copy_rect`.
                let rp = unsafe { rect_pos[r * DSTRIDE + c].assume_init() };
                let rn = unsafe { rect_neg[r * DSTRIDE + c].assume_init() };
                assert_eq!(rp, src16[r * SSTRIDE + c]);
                assert_eq!(rn, rp);
            }
        }
    }

    #[cfg(not(miri))]
    #[test]
    fn cdef_copy_rect8_8bit_and_16bit_handle_uninit_and_negative_stride() {
        av1_rtcd();
        const SSTRIDE: usize = 12;
        const DSTRIDE: usize = 16;
        let mut src8 = [0u8; 4 * SSTRIDE];
        let mut src16 = [0u16; 4 * SSTRIDE];
        for r in 0..4 {
            for c in 0..8 {
                src8[r * SSTRIDE + c] = (r * 23 + c * 7 + 5) as u8;
                src16[r * SSTRIDE + c] = (r * 300 + c * 41 + 17) as u16;
            }
        }
        let mut dst_pos8 = [MaybeUninit::<u16>::uninit(); 4 * DSTRIDE];
        let mut dst_neg8 = [MaybeUninit::<u16>::uninit(); 4 * DSTRIDE];
        let mut dst_pos16 = [MaybeUninit::<u16>::uninit(); 4 * DSTRIDE];
        let mut dst_neg16 = [MaybeUninit::<u16>::uninit(); 4 * DSTRIDE];
        // SAFETY: source and destination buffers each hold 4 rows of 8 elements at their
        // respective strides; negative-stride calls start at row 3.
        unsafe {
            let copy8 = cdef_copy_rect8_8bit_to_16bit.expect("rtcd initialized");
            let copy16 = cdef_copy_rect8_16bit_to_16bit.expect("rtcd initialized");
            copy8(
                dst_pos8.as_mut_ptr().cast(),
                DSTRIDE as i32,
                src8.as_ptr(),
                SSTRIDE as i32,
                8,
                4,
            );
            copy8(
                dst_neg8.as_mut_ptr().add(3 * DSTRIDE).cast(),
                -(DSTRIDE as i32),
                src8.as_ptr().add(3 * SSTRIDE),
                -(SSTRIDE as i32),
                8,
                4,
            );
            copy16(
                dst_pos16.as_mut_ptr().cast(),
                DSTRIDE as i32,
                src16.as_ptr(),
                SSTRIDE as i32,
                8,
                4,
            );
            copy16(
                dst_neg16.as_mut_ptr().add(3 * DSTRIDE).cast(),
                -(DSTRIDE as i32),
                src16.as_ptr().add(3 * SSTRIDE),
                -(SSTRIDE as i32),
                8,
                4,
            );
        }
        for r in 0..4 {
            for c in 0..8 {
                // SAFETY: initialized by the copy calls above.
                let p8 = unsafe { dst_pos8[r * DSTRIDE + c].assume_init() };
                let n8 = unsafe { dst_neg8[r * DSTRIDE + c].assume_init() };
                assert_eq!(p8, u16::from(src8[r * SSTRIDE + c]));
                assert_eq!(n8, p8);

                let p16 = unsafe { dst_pos16[r * DSTRIDE + c].assume_init() };
                let n16 = unsafe { dst_neg16[r * DSTRIDE + c].assume_init() };
                assert_eq!(p16, src16[r * SSTRIDE + c]);
                assert_eq!(n16, p16);
            }
        }
    }

    #[test]
    fn cdef_strengths_and_sb_list_skip_filtering() {
        assert_eq!(
            core_impl::cdef_sb_list_bounds(20, 24, 0, 0, BLOCK_64X64 as BLOCK_SIZE),
            (16, 16)
        );
        assert_eq!(
            core_impl::cdef_sb_list_bounds(20, 24, 0, 0, BLOCK_128X128 as BLOCK_SIZE),
            (20, 24)
        );

        // SAFETY: zero-initialized POD `CdefInfo`.
        let mut info: CdefInfo = unsafe { core::mem::zeroed() };
        info.cdef_strengths[0] = 5 * CDEF_SEC_STRENGTHS + 3; // sec_strength 3 maps to 4
        info.cdef_uv_strengths[0] = 0;
        let (lvl, sec, is_zero) =
            core_impl::decode_cdef_strengths(&info.cdef_strengths, &info.cdef_uv_strengths, 0, 3);
        assert_eq!(lvl[PLANE_TYPE_Y as usize], 5);
        assert_eq!(sec[PLANE_TYPE_Y as usize], 4);
        assert!(!is_zero[PLANE_TYPE_Y as usize]);
        assert_eq!(lvl[PLANE_TYPE_UV as usize], 0);
        assert_eq!(sec[PLANE_TYPE_UV as usize], 0);
        assert!(is_zero[PLANE_TYPE_UV as usize]);

        // Build a 4x4 MI (16x16 luma = 2x2 8x8 blocks) grid where only (r=0,c=2) is non-skip.
        // SAFETY: zero-initialized POD structs.
        let mut skip_mi: MB_MODE_INFO = unsafe { core::mem::zeroed() };
        skip_mi.skip_txfm = 1;
        let mut active_mi: MB_MODE_INFO = unsafe { core::mem::zeroed() };
        active_mi.skip_txfm = 0;
        let mut grid = [&raw mut skip_mi; 16];
        grid[2] = &raw mut active_mi;
        let mut mi_params: CommonModeInfoParams = unsafe { core::mem::zeroed() };
        mi_params.mi_rows = 4;
        mi_params.mi_cols = 4;
        mi_params.mi_stride = 4;
        mi_params.mi_grid_base = grid.as_mut_ptr();
        let mut dlist = [MaybeUninit::<cdef_list>::uninit(); 4];
        // SAFETY: `mi_params` references a valid 4x4 `MB_MODE_INFO` pointer grid and `dlist` has
        // space for 4 entries.
        let count = unsafe {
            av1_cdef_compute_sb_list(
                &raw const mi_params,
                0,
                0,
                dlist.as_mut_ptr().cast(),
                BLOCK_64X64 as BLOCK_SIZE,
            )
        };
        assert_eq!(count, 1);
        // SAFETY: `count == 1` guarantees `dlist[0]` was initialized.
        let entry = unsafe { dlist[0].assume_init() };
        assert_eq!((entry.by, entry.bx), (0, 1));
    }

    #[test]
    #[should_panic]
    fn cdef_row_env_rejects_null_cm() {
        let _ = unsafe {
            env::CdefRowEnv::new(
                core::ptr::null(),
                core::ptr::null(),
                core::ptr::null_mut(),
                core::ptr::null_mut(),
                core::ptr::null_mut(),
                core::ptr::null_mut(),
                None,
            )
        };
    }

    #[test]
    #[should_panic]
    fn cdef_row_env_rejects_oob_plane() {
        let mut seq: SequenceHeader = unsafe { core::mem::zeroed() };
        seq.monochrome = 1;
        let mut cm: AV1_COMMON = unsafe { core::mem::zeroed() };
        cm.seq_params = &raw mut seq;
        let xd: MACROBLOCKD = unsafe { core::mem::zeroed() };
        let e = unsafe {
            env::CdefRowEnv::new(
                &raw const cm,
                &raw const xd,
                core::ptr::null_mut(),
                core::ptr::null_mut(),
                core::ptr::null_mut(),
                core::ptr::null_mut(),
                None,
            )
        };
        let _ = e.plane_info(1);
    }

    #[test]
    #[should_panic]
    fn cdef_row_env_rejects_oob_fill_src() {
        let mut seq: SequenceHeader = unsafe { core::mem::zeroed() };
        seq.monochrome = 1;
        let mut cm: AV1_COMMON = unsafe { core::mem::zeroed() };
        cm.seq_params = &raw mut seq;
        let xd: MACROBLOCKD = unsafe { core::mem::zeroed() };
        let mut src = [0u16; 4];
        let e = unsafe {
            env::CdefRowEnv::new(
                &raw const cm,
                &raw const xd,
                core::ptr::null_mut(),
                core::ptr::null_mut(),
                src.as_mut_ptr(),
                core::ptr::null_mut(),
                None,
            )
        };
        let _ = e.exec(env::RowOp::FillSrc {
            off: CDEF_INBUF_SIZE as isize,
            v: 1,
            h: 1,
        });
    }

    #[test]
    #[should_panic]
    fn cdef_row_env_rejects_fbr_mul_overflow() {
        let mut seq: SequenceHeader = unsafe { core::mem::zeroed() };
        seq.monochrome = 1;
        let mut mi: MB_MODE_INFO = unsafe { core::mem::zeroed() };
        let mut grid = [&raw mut mi; 1];
        let mut cm: AV1_COMMON = unsafe { core::mem::zeroed() };
        cm.seq_params = &raw mut seq;
        cm.mi_params.mi_rows = 16;
        cm.mi_params.mi_cols = 16;
        cm.mi_params.mi_stride = 16;
        cm.mi_params.mi_grid_base = grid.as_mut_ptr();
        let xd: MACROBLOCKD = unsafe { core::mem::zeroed() };
        let e = unsafe {
            env::CdefRowEnv::new(
                &raw const cm,
                &raw const xd,
                core::ptr::null_mut(),
                core::ptr::null_mut(),
                core::ptr::null_mut(),
                core::ptr::null_mut(),
                None,
            )
        };
        // 0x1000_0000 * 16 wraps to 0 in i32 when overflow-checks = false.
        let _ = e.exec(env::RowOp::ReadStrength {
            fbr: 0x1000_0000,
            fbc: 0,
        });
    }

    #[test]
    fn sb_list_treats_null_mi_entries_as_skip() {
        let mut active_mi: MB_MODE_INFO = unsafe { core::mem::zeroed() };
        active_mi.skip_txfm = 0;
        let mut grid: [*mut MB_MODE_INFO; 16] = [core::ptr::null_mut(); 16];
        grid[2] = &raw mut active_mi;
        let mut mi_params: CommonModeInfoParams = unsafe { core::mem::zeroed() };
        mi_params.mi_rows = 4;
        mi_params.mi_cols = 4;
        mi_params.mi_stride = 4;
        mi_params.mi_grid_base = grid.as_mut_ptr();
        let mut dlist = [MaybeUninit::<cdef_list>::uninit(); 4];
        let count = unsafe {
            av1_cdef_compute_sb_list(
                &raw const mi_params,
                0,
                0,
                dlist.as_mut_ptr().cast(),
                BLOCK_64X64 as BLOCK_SIZE,
            )
        };
        assert_eq!(count, 1);
    }

    #[test]
    #[should_panic]
    fn cdef_row_env_rejects_oob_copy_sb() {
        // Probe A1: CopySb with voff + v past plane_h must panic.
        let mut seq: SequenceHeader = unsafe { core::mem::zeroed() };
        seq.monochrome = 1;
        let mut cm: AV1_COMMON = unsafe { core::mem::zeroed() };
        cm.seq_params = &raw mut seq;
        cm.mi_params.mi_rows = 4; // plane_h[0] = 16
        cm.mi_params.mi_cols = 4; // plane_w[0] = 16
        let mut dst = [0u8; 16 * 16];
        let mut xd: MACROBLOCKD = unsafe { core::mem::zeroed() };
        xd.plane[0].dst.buf = dst.as_mut_ptr();
        xd.plane[0].dst.stride = 16;
        let mut src = vec![0u16; CDEF_INBUF_SIZE as usize];
        let e = unsafe {
            env::CdefRowEnv::new(
                &raw const cm,
                &raw const xd,
                core::ptr::null_mut(),
                core::ptr::null_mut(),
                src.as_mut_ptr(),
                core::ptr::null_mut(),
                None,
            )
        };
        let _ = e.exec(env::RowOp::CopySb {
            dst_src: true,
            plane: 0,
            doff: 0,
            ds: CDEF_BSTRIDE,
            voff: 16,
            hoff: 0,
            v: 4,
            h: 4,
        });
    }

    #[test]
    #[should_panic]
    fn cdef_row_env_rejects_oob_shifted_linebuf_copy_rect() {
        // Probe A2: shifted top_lb must have remaining tail capacity `line_cap - off`.
        let mut seq: SequenceHeader = unsafe { core::mem::zeroed() };
        seq.monochrome = 1;
        let mut cm: AV1_COMMON = unsafe { core::mem::zeroed() };
        cm.seq_params = &raw mut seq;
        cm.mi_params.mi_rows = 4;
        cm.mi_params.mi_cols = 4; // luma_st = 16, default line_cap = 3 * 2 * 16 = 96
        let xd: MACROBLOCKD = unsafe { core::mem::zeroed() };
        let mut lb_storage = vec![0u16; 96];
        let mut lb_ptrs = [
            lb_storage.as_mut_ptr(),
            core::ptr::null_mut(),
            core::ptr::null_mut(),
        ];
        // Shift top_lb to 80 (only 16 elements remain), bot_lb to 64 (32 remain).
        let top_ptrs = [
            unsafe { lb_storage.as_mut_ptr().add(80) },
            core::ptr::null_mut(),
            core::ptr::null_mut(),
        ];
        let bot_ptrs = [
            unsafe { lb_storage.as_mut_ptr().add(64) },
            core::ptr::null_mut(),
            core::ptr::null_mut(),
        ];
        let mut src = vec![0u16; CDEF_INBUF_SIZE as usize];
        let e = unsafe {
            env::CdefRowEnv::new(
                &raw const cm,
                &raw const xd,
                lb_ptrs.as_mut_ptr(),
                core::ptr::null_mut(),
                src.as_mut_ptr(),
                core::ptr::null_mut(),
                Some((&top_ptrs, &bot_ptrs)),
            )
        };
        // Asking for 2 rows of 16 (32 elements) from top_lb where only 16 remain must panic.
        let _ = e.exec(env::RowOp::CopyRect {
            dst: env::BufKind::Src,
            doff: 0,
            ds: CDEF_BSTRIDE,
            src: env::BufKind::TopLine(0),
            soff: 0,
            ss: 16,
            v: 2,
            h: 16,
        });
    }

    #[test]
    #[should_panic]
    fn cdef_row_env_rejects_overlapping_copy_rect() {
        // Probe A3: CopyRect with overlapping Src->Src spans must panic.
        let mut seq: SequenceHeader = unsafe { core::mem::zeroed() };
        seq.monochrome = 1;
        let mut cm: AV1_COMMON = unsafe { core::mem::zeroed() };
        cm.seq_params = &raw mut seq;
        let xd: MACROBLOCKD = unsafe { core::mem::zeroed() };
        let mut src = vec![0u16; CDEF_INBUF_SIZE as usize];
        let e = unsafe {
            env::CdefRowEnv::new(
                &raw const cm,
                &raw const xd,
                core::ptr::null_mut(),
                core::ptr::null_mut(),
                src.as_mut_ptr(),
                core::ptr::null_mut(),
                None,
            )
        };
        let _ = e.exec(env::RowOp::CopyRect {
            dst: env::BufKind::Src,
            doff: 4,
            ds: CDEF_BSTRIDE,
            src: env::BufKind::Src,
            soff: 0,
            ss: CDEF_BSTRIDE,
            v: 2,
            h: 8,
        });
    }

    #[test]
    #[should_panic]
    fn cdef_row_env_rejects_oob_filter_plane_dlist() {
        // Probe A4: FilterPlane with dlist entry past plane_h must panic.
        let mut seq: SequenceHeader = unsafe { core::mem::zeroed() };
        seq.monochrome = 1;
        let mut cm: AV1_COMMON = unsafe { core::mem::zeroed() };
        cm.seq_params = &raw mut seq;
        cm.mi_params.mi_rows = 4; // plane_h[0] = 16
        cm.mi_params.mi_cols = 4; // plane_w[0] = 16
        let mut dst = [0u8; 16 * 16];
        let mut xd: MACROBLOCKD = unsafe { core::mem::zeroed() };
        xd.plane[0].dst.buf = dst.as_mut_ptr();
        xd.plane[0].dst.stride = 16;
        let mut src = vec![0u16; CDEF_INBUF_SIZE as usize];
        let e = unsafe {
            env::CdefRowEnv::new(
                &raw const cm,
                &raw const xd,
                core::ptr::null_mut(),
                core::ptr::null_mut(),
                src.as_mut_ptr(),
                core::ptr::null_mut(),
                None,
            )
        };
        let mut fb = core_impl::empty_fb_info();
        fb.cdef_count = 1;
        fb.dlist[0] = cdef_list { by: 15, bx: 0 };
        let _ = e.exec(env::RowOp::FilterPlane {
            plane: 0,
            fb: &mut fb,
        });
    }

    #[test]
    #[should_panic]
    fn cdef_row_env_rejects_filter_plane_xdec_mismatch() {
        // Probe A4 (xdec): mismatched subsampling must panic.
        let mut seq: SequenceHeader = unsafe { core::mem::zeroed() };
        seq.monochrome = 1;
        let mut cm: AV1_COMMON = unsafe { core::mem::zeroed() };
        cm.seq_params = &raw mut seq;
        cm.mi_params.mi_rows = 4;
        cm.mi_params.mi_cols = 4;
        let mut dst = [0u8; 16 * 16];
        let mut xd: MACROBLOCKD = unsafe { core::mem::zeroed() };
        xd.plane[0].dst.buf = dst.as_mut_ptr();
        xd.plane[0].dst.stride = 16;
        let mut src = vec![0u16; CDEF_INBUF_SIZE as usize];
        let e = unsafe {
            env::CdefRowEnv::new(
                &raw const cm,
                &raw const xd,
                core::ptr::null_mut(),
                core::ptr::null_mut(),
                src.as_mut_ptr(),
                core::ptr::null_mut(),
                None,
            )
        };
        let mut fb = core_impl::empty_fb_info();
        fb.xdec = 1;
        let _ = e.exec(env::RowOp::FilterPlane {
            plane: 0,
            fb: &mut fb,
        });
    }

    #[test]
    #[should_panic]
    fn cdef_row_env_rejects_filter_plane_invalid_dir() {
        // Probe A4 (dir): out-of-range direction index must panic.
        let mut seq: SequenceHeader = unsafe { core::mem::zeroed() };
        seq.monochrome = 1;
        let mut cm: AV1_COMMON = unsafe { core::mem::zeroed() };
        cm.seq_params = &raw mut seq;
        cm.mi_params.mi_rows = 4;
        cm.mi_params.mi_cols = 4;
        let mut dst = [0u8; 16 * 16];
        let mut xd: MACROBLOCKD = unsafe { core::mem::zeroed() };
        xd.plane[0].dst.buf = dst.as_mut_ptr();
        xd.plane[0].dst.stride = 16;
        let mut src = vec![0u16; CDEF_INBUF_SIZE as usize];
        let e = unsafe {
            env::CdefRowEnv::new(
                &raw const cm,
                &raw const xd,
                core::ptr::null_mut(),
                core::ptr::null_mut(),
                src.as_mut_ptr(),
                core::ptr::null_mut(),
                None,
            )
        };
        let mut fb = core_impl::empty_fb_info();
        fb.cdef_count = 1;
        fb.dlist[0] = cdef_list { by: 0, bx: 0 };
        fb.dir[0][0] = 8;
        let _ = e.exec(env::RowOp::FilterPlane {
            plane: 0,
            fb: &mut fb,
        });
    }

    #[test]
    fn cdef_row_env_empty_ops_with_huge_offsets_are_noops() {
        // Probe B2: empty CopyRect (v==0/h==0), FillSrc (v==0/h==0), CopySb (v==0/h==0),
        // and FilterPlane (cdef_count==0) must return early before any pointer arithmetic.
        let mut seq: SequenceHeader = unsafe { core::mem::zeroed() };
        seq.monochrome = 1;
        let mut cm: AV1_COMMON = unsafe { core::mem::zeroed() };
        cm.seq_params = &raw mut seq;
        cm.mi_params.mi_rows = 4;
        cm.mi_params.mi_cols = 4;
        let mut dst = [0u8; 16 * 16];
        let mut xd: MACROBLOCKD = unsafe { core::mem::zeroed() };
        xd.plane[0].dst.buf = dst.as_mut_ptr();
        xd.plane[0].dst.stride = 16;
        let mut src = vec![0u16; CDEF_INBUF_SIZE as usize];
        let e = unsafe {
            env::CdefRowEnv::new(
                &raw const cm,
                &raw const xd,
                core::ptr::null_mut(),
                core::ptr::null_mut(),
                src.as_mut_ptr(),
                core::ptr::null_mut(),
                None,
            )
        };
        assert_eq!(
            e.exec(env::RowOp::CopyRect {
                dst: env::BufKind::Src,
                doff: 1_000_000,
                ds: CDEF_BSTRIDE,
                src: env::BufKind::Src,
                soff: 1_000_000,
                ss: CDEF_BSTRIDE,
                v: 0,
                h: 4,
            }),
            0
        );
        assert_eq!(
            e.exec(env::RowOp::CopyRect {
                dst: env::BufKind::Src,
                doff: 1_000_000,
                ds: CDEF_BSTRIDE,
                src: env::BufKind::Src,
                soff: 1_000_000,
                ss: CDEF_BSTRIDE,
                v: 4,
                h: 0,
            }),
            0
        );
        assert_eq!(
            e.exec(env::RowOp::FillSrc {
                off: 1_000_000,
                v: 0,
                h: 4,
            }),
            0
        );
        assert_eq!(
            e.exec(env::RowOp::FillSrc {
                off: 1_000_000,
                v: 4,
                h: 0,
            }),
            0
        );
        assert_eq!(
            e.exec(env::RowOp::CopySb {
                dst_src: true,
                plane: 0,
                doff: 1_000_000,
                ds: CDEF_BSTRIDE,
                voff: 1_000_000,
                hoff: 1_000_000,
                v: 0,
                h: 4,
            }),
            0
        );
        assert_eq!(
            e.exec(env::RowOp::CopySb {
                dst_src: true,
                plane: 0,
                doff: 1_000_000,
                ds: CDEF_BSTRIDE,
                voff: 1_000_000,
                hoff: 1_000_000,
                v: 4,
                h: 0,
            }),
            0
        );
        let mut fb = core_impl::empty_fb_info();
        fb.cdef_count = 0;
        fb.roffset = 1_000_000;
        fb.coffset = 1_000_000;
        assert_eq!(
            e.exec(env::RowOp::FilterPlane {
                plane: 0,
                fb: &mut fb,
            }),
            0
        );
    }

    #[test]
    fn cdef_row_env_sb_list_odd_grid_does_not_read_oob() {
        // Probe B2 (`SbList` on odd 3x3 grid): must not read row 3 or col 3 past the 3x3 slice.
        let mut seq: SequenceHeader = unsafe { core::mem::zeroed() };
        seq.monochrome = 1;
        let mut skip_mi: MB_MODE_INFO = unsafe { core::mem::zeroed() };
        skip_mi.skip_txfm = 1;
        let mut active_mi: MB_MODE_INFO = unsafe { core::mem::zeroed() };
        active_mi.skip_txfm = 0;
        let mut grid = [&raw mut skip_mi; 9];
        grid[8] = &raw mut active_mi; // (r=2, c=2) in a 3x3 grid
        let mut cm: AV1_COMMON = unsafe { core::mem::zeroed() };
        cm.seq_params = &raw mut seq;
        cm.mi_params.mi_rows = 3;
        cm.mi_params.mi_cols = 3;
        cm.mi_params.mi_stride = 3;
        cm.mi_params.mi_grid_base = grid.as_mut_ptr();
        let xd: MACROBLOCKD = unsafe { core::mem::zeroed() };
        let e = unsafe {
            env::CdefRowEnv::new(
                &raw const cm,
                &raw const xd,
                core::ptr::null_mut(),
                core::ptr::null_mut(),
                core::ptr::null_mut(),
                core::ptr::null_mut(),
                None,
            )
        };
        let mut fb = core_impl::empty_fb_info();
        let count = e.exec(env::RowOp::SbList {
            fbr: 0,
            fbc: 0,
            fb: &mut fb,
        });
        assert_eq!(count, 1);
        assert_eq!((fb.dlist[0].by, fb.dlist[0].bx), (1, 1));
    }

    #[test]
    #[should_panic]
    fn cdef_row_env_rejects_negative_empty_copy_rect_offset() {
        let mut seq: SequenceHeader = unsafe { core::mem::zeroed() };
        seq.monochrome = 1;
        let mut cm: AV1_COMMON = unsafe { core::mem::zeroed() };
        cm.seq_params = &raw mut seq;
        let xd: MACROBLOCKD = unsafe { core::mem::zeroed() };
        let mut src = vec![0u16; CDEF_INBUF_SIZE as usize];
        let e = unsafe {
            env::CdefRowEnv::new(
                &raw const cm,
                &raw const xd,
                core::ptr::null_mut(),
                core::ptr::null_mut(),
                src.as_mut_ptr(),
                core::ptr::null_mut(),
                None,
            )
        };
        let _ = e.exec(env::RowOp::CopyRect {
            dst: env::BufKind::Src,
            doff: -1,
            ds: CDEF_BSTRIDE,
            src: env::BufKind::Src,
            soff: 0,
            ss: CDEF_BSTRIDE,
            v: 0,
            h: 4,
        });
    }
}
