/*
 *
 * Copyright (c) 2016, Alliance for Open Media. All rights reserved.
 *
 * This source code is subject to the terms of the BSD 2 Clause License and
 * the Alliance for Open Media Patent License 1.0. If the BSD 2 Clause License
 * was not distributed with this source code in the LICENSE file, you can
 * obtain it at www.aomedia.org/license/software. If the Alliance for Open
 * Media Patent License 1.0 was not distributed with this source code in the
 * PATENTS file, you can obtain it at www.aomedia.org/license/patent.
 */

// Ported from upstream/aom/av1/common/alloccommon.c.

use core::mem::size_of;
use core::ptr;

use crate::aom_mem::aom_mem::{aom_calloc, aom_free};
use crate::aom_scale::generic::yv12config::aom_free_frame_buffer;
use crate::av1::common::av1_common_int::calc_mi_size;
use crate::av1::common::common_data::mi_size_wide;
use crate::types::*;

const RESTORATION_TMPBUF_ELEMS: usize =
    ((256 * 3 / 2 + 2 * 3 + 16) * (256 * 3 / 2 + 2 * 3 + 8) * 2) as usize;

pub extern "C-unwind" fn av1_get_MBs(width: i32, height: i32) -> i32 {
    let aligned_width = (width + ((1 << 3) - 1)) & !((1 << 3) - 1);
    let aligned_height = (height + ((1 << 3) - 1)) & !((1 << 3) - 1);
    let mi_cols = aligned_width >> MI_SIZE_LOG2;
    let mi_rows = aligned_height >> MI_SIZE_LOG2;
    let mb_cols = (mi_cols + ((1 << 2) >> 1)) >> 2;
    let mb_rows = (mi_rows + ((1 << 2) >> 1)) >> 2;
    mb_rows * mb_cols
}

#[derive(Copy, Clone, Debug, Eq, PartialEq)]
pub(crate) struct CdefBufferSizes {
    pub num_mi_rows: i32,
    pub srcbuf_size: usize,
    pub linebuf_size: [usize; 3],
    pub colbuf_size: [usize; 3],
}

pub(crate) fn compute_cdef_buffer_sizes(
    mi_rows: i32,
    mi_cols: i32,
    subsampling_x: i32,
    num_planes: i32,
    num_workers: i32,
    is_cdef_enabled: bool,
) -> CdefBufferSizes {
    let num_mi_rows = (mi_rows + MI_SIZE_64X64 - 1) / MI_SIZE_64X64;
    let num_bufs = if num_workers > 1 { num_mi_rows } else { 3 };
    let mut srcbuf_size = 0usize;
    let mut linebuf_size = [0usize; 3];
    let mut colbuf_size = [0usize; 3];

    if is_cdef_enabled {
        srcbuf_size = size_of::<u16>() * (CDEF_INBUF_SIZE as usize);
        let luma_stride = ((mi_cols << 2) + ((1 << 4) - 1)) & !((1 << 4) - 1);
        for plane in 0..(num_planes as usize) {
            let shift = if plane == AOM_PLANE_Y as usize {
                0
            } else {
                subsampling_x
            };
            linebuf_size[plane] = size_of::<*mut u16>()
                * (num_bufs as usize)
                * ((CDEF_VBORDER << 1) as usize)
                * ((luma_stride >> shift) as usize);
            let block_height = (CDEF_BLOCKSIZE << (MI_SIZE_LOG2 - shift)) * 2 * CDEF_VBORDER;
            colbuf_size[plane] =
                size_of::<u16>() * (block_height as usize) * (CDEF_HBORDER as usize);
        }
    }

    CdefBufferSizes {
        num_mi_rows,
        srcbuf_size,
        linebuf_size,
        colbuf_size,
    }
}

/// Extra bytes behind the stripe boundaries of each plane.
///
/// After a change to a wider but lower frame, the encoder can keep the boundary buffers and the
/// stride of the old size. The last row then ends up to a few bytes behind the buffer. In the
/// original these bytes are in the padding of `aom_memalign`, which has at most 31 bytes there.
const STRIPE_BOUNDARY_PADDING: i32 = 32;

#[inline]
pub(crate) fn restoration_stripe_boundary_layout(
    mi_rows: i32,
    frame_w: i32,
    use_highbd: i32,
    subsampling_x: i32,
    plane: i32,
) -> (i32, i32) {
    let ext_h = RESTORATION_UNIT_OFFSET + (mi_rows << MI_SIZE_LOG2);
    let num_stripes = (ext_h + 63) / 64;
    let ss_x = i32::from(plane > 0 && subsampling_x != 0);
    let plane_w = ((frame_w + ss_x) >> ss_x) + 2 * RESTORATION_EXTRA_HORZ;
    let stride = (plane_w + ((1 << 5) - 1)) & !((1 << 5) - 1);
    let buf_size = (num_stripes * stride * RESTORATION_CTX_VERT) << use_highbd;
    (stride, buf_size)
}

#[inline]
pub(crate) fn align_above_context_mi_cols(num_mi_cols: i32) -> i32 {
    (num_mi_cols + ((1 << (7 - 2)) - 1)) & !((1 << (7 - 2)) - 1)
}

#[inline]
pub(crate) fn mi_buffer_sizes(mi_params: &CommonModeInfoParams) -> (i32, i32) {
    let aligned_mi_rows = calc_mi_size(mi_params.mi_rows);
    let mi_grid_size = mi_params.mi_stride * aligned_mi_rows;
    let alloc_size_1d = i32::from(mi_size_wide[mi_params.mi_alloc_bsize as usize]);
    let alloc_mi_size = mi_params.mi_alloc_stride * (aligned_mi_rows / alloc_size_1d);
    (mi_grid_size, alloc_mi_size)
}

mod env {
    use core::ffi::{c_void, CStr};
    use core::marker::PhantomData;
    use core::mem::size_of;
    use core::ptr;

    #[cfg(all(not(miri), debug_assertions))]
    use crate::aom::aom_codec::aom_internal_error;
    use crate::aom_mem::aom_mem::{aom_calloc, aom_free, aom_malloc, aom_memalign};
    use crate::aom_scale::generic::yv12config::aom_free_frame_buffer;
    use crate::av1::common::av1_common_int::av1_num_planes;
    use crate::av1::common::restoration::av1_free_restoration_struct;
    use crate::platform::{c_assert, pthread_cond_t, pthread_mutex_t, sync_op, SyncOp};
    use crate::types::*;

    use super::{CdefBufferSizes, RESTORATION_TMPBUF_ELEMS};

    enum AllocKind {
        M(usize),
        A(usize, usize),
        C(usize, usize),
    }

    #[derive(Clone, Copy)]
    #[allow(dead_code)]
    struct OomSpec {
        dbg: &'static CStr,
        rel: &'static CStr,
        line: u32,
        func: &'static CStr,
    }

    const OOM_LINEBUF: OomSpec = OomSpec {
        dbg: c"Failed to allocate linebuf[plane] at %s:%d",
        rel: c"Failed to allocate linebuf[plane]",
        line: 154,
        func: c"alloc_cdef_linebuf",
    };
    const OOM_SRCBUF: OomSpec = OomSpec {
        dbg: c"Failed to allocate *srcbuf at %s:%d",
        rel: c"Failed to allocate *srcbuf",
        line: 163,
        func: c"alloc_cdef_bufs",
    };
    const OOM_COLBUF: OomSpec = OomSpec {
        dbg: c"Failed to allocate colbuf[plane] at %s:%d",
        rel: c"Failed to allocate colbuf[plane]",
        line: 168,
        func: c"alloc_cdef_bufs",
    };
    const OOM_ROWMT: OomSpec = OomSpec {
        dbg: c"Failed to allocate *cdef_row_mt at %s:%d",
        rel: c"Failed to allocate *cdef_row_mt",
        line: 178,
        func: c"alloc_cdef_row_sync",
    };
    const OOM_MUTEX: OomSpec = OomSpec {
        dbg: c"Failed to allocate (*cdef_row_mt)[row_idx].row_mutex_ at %s:%d",
        rel: c"Failed to allocate (*cdef_row_mt)[row_idx].row_mutex_",
        line: 182,
        func: c"alloc_cdef_row_sync",
    };
    const OOM_COND: OomSpec = OomSpec {
        dbg: c"Failed to allocate (*cdef_row_mt)[row_idx].row_cond_ at %s:%d",
        rel: c"Failed to allocate (*cdef_row_mt)[row_idx].row_cond_",
        line: 186,
        func: c"alloc_cdef_row_sync",
    };
    const OOM_WORKER: OomSpec = OomSpec {
        dbg: c"Failed to allocate *cdef_worker at %s:%d",
        rel: c"Failed to allocate *cdef_worker",
        line: 285,
        func: c"av1_alloc_cdef_buffers",
    };
    const OOM_RST_TMP: OomSpec = OomSpec {
        dbg: c"Failed to allocate cm->rst_tmpbuf at %s:%d",
        rel: c"Failed to allocate cm->rst_tmpbuf",
        line: 304,
        func: c"av1_alloc_restoration_buffers",
    };
    const OOM_RLBS: OomSpec = OomSpec {
        dbg: c"Failed to allocate cm->rlbs at %s:%d",
        rel: c"Failed to allocate cm->rlbs",
        line: 308,
        func: c"av1_alloc_restoration_buffers",
    };
    const OOM_ABOVE: OomSpec = OomSpec {
        dbg: c"Failed to allocate boundaries->stripe_boundary_above at %s:%d",
        rel: c"Failed to allocate boundaries->stripe_boundary_above",
        line: 340,
        func: c"av1_alloc_restoration_buffers",
    };
    const OOM_BELOW: OomSpec = OomSpec {
        dbg: c"Failed to allocate boundaries->stripe_boundary_below at %s:%d",
        rel: c"Failed to allocate boundaries->stripe_boundary_below",
        line: 342,
        func: c"av1_alloc_restoration_buffers",
    };

    #[inline]
    fn assert_setjmp(setjmp: i32, s: OomSpec) {
        c_assert!(
            setjmp != 0,
            c"((cm)->error)->setjmp",
            c"upstream/aom/av1/common/alloccommon.c",
            s.line,
            s.func
        );
    }

    // SAFETY: caller guarantees `err` is non-null and initialized with an active setjmp frame.
    #[inline]
    unsafe fn alloc_or_oom(
        err: *mut aom_internal_error_info,
        k: AllocKind,
        s: OomSpec,
    ) -> *mut c_void {
        assert_setjmp((*err).setjmp, s);
        let p = match k {
            AllocKind::M(n) => aom_malloc(n),
            AllocKind::A(a, n) => aom_memalign(a, n),
            AllocKind::C(n, sz) => aom_calloc(n, sz),
        };
        if p.is_null() {
            #[cfg(all(not(miri), debug_assertions))]
            {
                let f = c"upstream/aom/av1/common/alloccommon.c".as_ptr();
                aom_internal_error(err, AOM_CODEC_MEM_ERROR, s.dbg.as_ptr(), f, s.line);
            }
            #[cfg(any(miri, not(debug_assertions)))]
            crate::aom::aom_codec::aom_internal_error_static(
                err,
                AOM_CODEC_MEM_ERROR,
                Some(s.rel.to_bytes()),
            );
        }
        p
    }

    #[derive(Clone, Copy)]
    pub(super) struct CdefAllocState {
        pub num_planes: i32,
        pub mi_rows: i32,
        pub mi_cols: i32,
        pub subsampling_x: i32,
        pub is_cdef_enabled: bool,
        pub old_srcbuf_size: usize,
        pub old_colbuf_size: [usize; 3],
        pub old_linebuf_size: [usize; 3],
        pub old_mi_rows: i32,
        pub old_num_workers: i32,
        pub has_worker: bool,
    }

    #[derive(Clone, Copy)]
    pub(super) enum CdefSlot {
        Line(usize),
        Src(Option<usize>),
        Col(Option<usize>, usize),
        Workers,
        RowSync,
    }

    pub(super) enum CdefOp {
        Free(CdefSlot),
        AllocLinebuf(usize, usize),
        AllocSrc(Option<usize>, usize),
        AllocCol(Option<usize>, usize, usize),
        AllocWorkers(usize),
        AllocRowSync(usize),
        FreeRowSyncSlot(usize),
        InitRowSyncSlot(usize),
        CommitSizes(CdefBufferSizes, i32),
    }

    pub(super) struct CdefEnv<'a> {
        cm: *mut AV1_COMMON,
        cw: *mut *mut AV1CdefWorkerData,
        cs: *mut AV1CdefSync,
        state: Option<CdefAllocState>,
        old_mi_rows: i32,
        old_num_workers: i32,
        owns_workers: bool,
        worker_cap: Option<usize>,
        row_sync_cap: Option<usize>,
        _marker: PhantomData<&'a mut AV1_COMMON>,
    }

    impl CdefAllocState {
        fn new(cm: &AV1_COMMON, seq: &SequenceHeader, num_planes: i32, has_worker: bool) -> Self {
            assert!((0..=3).contains(&num_planes));
            let ci = &cm.cdef_info;
            Self {
                num_planes,
                mi_rows: cm.mi_params.mi_rows,
                mi_cols: cm.mi_params.mi_cols,
                subsampling_x: seq.subsampling_x,
                is_cdef_enabled: seq.enable_cdef != 0 && cm.tiles.single_tile_decoding == 0,
                old_srcbuf_size: ci.allocated_srcbuf_size,
                old_colbuf_size: ci.allocated_colbuf_size,
                old_linebuf_size: ci.allocated_linebuf_size,
                old_mi_rows: ci.allocated_mi_rows,
                old_num_workers: ci.allocated_num_workers,
                has_worker,
            }
        }
    }

    impl<'a> CdefEnv<'a> {
        fn check_slot(&self, s: CdefSlot) {
            match s {
                CdefSlot::Line(p) => assert!(p < 3),
                CdefSlot::Src(Some(i)) => {
                    assert!(self.owns_workers && self.worker_cap.is_some_and(|c| i < c));
                }
                CdefSlot::Col(w, p) => {
                    assert!(p < 3);
                    if let Some(i) = w {
                        assert!(self.owns_workers && self.worker_cap.is_some_and(|c| i < c));
                    }
                }
                CdefSlot::Workers => assert!(self.owns_workers),
                _ => {}
            }
        }

        // SAFETY: caller guarantees `cm`, `cw`, and `cs` are non-null, aligned,
        // and valid for `'a` (`cm` and `cs` exclusively owned; `cw` exclusively
        // owned when `owns_workers` is `true`, otherwise externally shared and
        // never read/mutated/freed by this env), containing only null or
        // libaom-allocated CDEF buffers/sync objects; whenever `owns_workers` is
        // `true` and `*cw` is non-null, `*cw` points to at least
        // `(*cm).cdef_info.allocated_num_workers.max(0)` `AV1CdefWorkerData`
        // entries; whenever `(*cs).cdef_row_mt` is non-null, it points to at least
        // `(*cm).cdef_info.allocated_mi_rows.max(0)` `AV1CdefRowSync` entries; when
        // `with_seq`, `seq_params` and `error` are non-null/valid.
        #[inline]
        pub(super) unsafe fn new(
            cm: *mut AV1_COMMON,
            cw: *mut *mut AV1CdefWorkerData,
            cs: *mut AV1CdefSync,
            with_seq: bool,
            owns_workers: bool,
        ) -> Self {
            assert!(!cm.is_null() && !cw.is_null() && !cs.is_null());
            let (r, hw) = (&*cm, !(*cw).is_null());
            let (omr, onw) = (
                r.cdef_info.allocated_mi_rows,
                r.cdef_info.allocated_num_workers,
            );
            let worker_cap = if owns_workers && hw {
                Some(onw.max(0) as usize)
            } else {
                None
            };
            let row_sync_cap = if !(*cs).cdef_row_mt.is_null() {
                Some(omr.max(0) as usize)
            } else {
                None
            };
            let state = with_seq.then(|| {
                assert!(!r.seq_params.is_null() && !r.error.is_null());
                CdefAllocState::new(r, &*r.seq_params, av1_num_planes(cm), hw)
            });
            Self {
                cm,
                cw,
                cs,
                state,
                old_mi_rows: omr,
                old_num_workers: onw,
                owns_workers,
                worker_cap,
                row_sync_cap,
                _marker: PhantomData,
            }
        }

        pub(super) fn state(&self) -> CdefAllocState {
            self.state.expect("CdefEnv constructed without seq state")
        }
        pub(super) fn free_meta(&self) -> (i32, i32, bool) {
            (
                self.old_mi_rows,
                self.old_num_workers,
                self.worker_cap.is_some_and(|c| c > 0),
            )
        }
        pub(super) fn row_sync_cap(&self) -> usize {
            self.row_sync_cap.unwrap_or(0)
        }

        pub(super) fn exec(&mut self, op: CdefOp) -> bool {
            let mut cap_upd: Option<(bool, Option<usize>)> = None;
            let alloc_spec: Option<(CdefSlot, AllocKind, OomSpec)> = match &op {
                CdefOp::Free(s) => {
                    self.check_slot(*s);
                    if matches!(s, CdefSlot::Workers) {
                        cap_upd = Some((true, None));
                    }
                    if matches!(s, CdefSlot::RowSync) {
                        cap_upd = Some((false, None));
                    }
                    None
                }
                CdefOp::AllocLinebuf(p, sz) => {
                    assert!(self.state.is_some(), "alloc requires seq/error state");
                    let s = CdefSlot::Line(*p);
                    self.check_slot(s);
                    Some((s, AllocKind::M(*sz), OOM_LINEBUF))
                }
                CdefOp::AllocSrc(w, sz) => {
                    assert!(self.state.is_some(), "alloc requires seq/error state");
                    let s = CdefSlot::Src(*w);
                    self.check_slot(s);
                    Some((s, AllocKind::A(16, *sz), OOM_SRCBUF))
                }
                CdefOp::AllocCol(w, p, sz) => {
                    assert!(self.state.is_some(), "alloc requires seq/error state");
                    let s = CdefSlot::Col(*w, *p);
                    self.check_slot(s);
                    Some((s, AllocKind::M(*sz), OOM_COLBUF))
                }
                CdefOp::AllocWorkers(n) => {
                    assert!(self.state.is_some(), "alloc requires seq/error state");
                    assert!(self.owns_workers, "AllocWorkers requires worker ownership");
                    assert!(i32::try_from(*n).is_ok(), "worker count overflow");
                    cap_upd = Some((true, Some(*n)));
                    Some((
                        CdefSlot::Workers,
                        AllocKind::C(*n, size_of::<AV1CdefWorkerData>()),
                        OOM_WORKER,
                    ))
                }
                CdefOp::AllocRowSync(n) => {
                    assert!(self.state.is_some(), "alloc requires seq/error state");
                    assert!(i32::try_from(*n).is_ok(), "row sync count overflow");
                    cap_upd = Some((false, Some(*n)));
                    Some((
                        CdefSlot::RowSync,
                        AllocKind::C(*n, size_of::<AV1CdefRowSync>()),
                        OOM_ROWMT,
                    ))
                }
                CdefOp::FreeRowSyncSlot(r) => {
                    assert!(self.row_sync_cap.is_some_and(|c| *r < c));
                    None
                }
                CdefOp::InitRowSyncSlot(r) => {
                    assert!(self.state.is_some() && self.row_sync_cap.is_some_and(|c| *r < c));
                    None
                }
                CdefOp::CommitSizes(s, nw) => {
                    assert!(s.num_mi_rows >= 0 && *nw >= 0);
                    if let Some(cap) = self.worker_cap {
                        assert!(
                            (*nw as usize) <= cap,
                            "CommitSizes worker count exceeds live allocation"
                        );
                    }
                    if let Some(cap) = self.row_sync_cap {
                        assert!(
                            (s.num_mi_rows as usize) <= cap,
                            "CommitSizes row count exceeds live allocation"
                        );
                    }
                    None
                }
            };
            // SAFETY: all slot/worker/row bounds, ownership, element sizes, and `error`
            // non-null invariants were established above; freed pointers are nulled
            // immediately, allocated pointers are stored before any subsequent fallible
            // allocation, and `worker_cap`/`row_sync_cap` become `Some(n)` only when the
            // returned pointer is non-null.
            let ok = unsafe {
                let (ci, err, cw, cs) = (
                    &mut (*self.cm).cdef_info,
                    (*self.cm).error,
                    self.cw,
                    self.cs,
                );
                let mut slot = |s: CdefSlot| -> *mut *mut c_void {
                    match s {
                        CdefSlot::Line(p) => (&raw mut ci.linebuf[p]).cast(),
                        CdefSlot::Src(None) => (&raw mut ci.srcbuf).cast(),
                        CdefSlot::Src(Some(i)) => (&raw mut (*(*cw).add(i)).srcbuf).cast(),
                        CdefSlot::Col(None, p) => (&raw mut ci.colbuf[p]).cast(),
                        CdefSlot::Col(Some(i), p) => (&raw mut (*(*cw).add(i)).colbuf[p]).cast(),
                        CdefSlot::Workers => cw.cast(),
                        CdefSlot::RowSync => (&raw mut (*cs).cdef_row_mt).cast(),
                    }
                };
                if let Some((s, k, oom)) = alloc_spec {
                    let p = slot(s);
                    let was_null = (*p).is_null();
                    if was_null {
                        *p = alloc_or_oom(err, k, oom);
                    }
                    let allocated = was_null && !(*p).is_null();
                    if allocated {
                        if let Some((is_w, Some(n))) = cap_upd {
                            if is_w {
                                ci.allocated_num_workers = n as i32;
                            } else {
                                ci.allocated_mi_rows = n as i32;
                            }
                        }
                    }
                    allocated
                } else {
                    match op {
                        CdefOp::Free(s) => {
                            let p = slot(s);
                            (aom_free(*p), *p = ptr::null_mut());
                            if matches!(s, CdefSlot::Workers) {
                                ci.allocated_num_workers = 0;
                            }
                            if matches!(s, CdefSlot::RowSync) {
                                ci.allocated_mi_rows = 0;
                            }
                            true
                        }
                        CdefOp::FreeRowSyncSlot(r) => {
                            let e = &mut *(*cs).cdef_row_mt.add(r);
                            if !e.row_mutex_.is_null() {
                                sync_op(SyncOp::MutexDestroy(e.row_mutex_));
                                (
                                    aom_free(e.row_mutex_.cast()),
                                    e.row_mutex_ = ptr::null_mut(),
                                );
                            }
                            if !e.row_cond_.is_null() {
                                sync_op(SyncOp::CondDestroy(e.row_cond_));
                                (aom_free(e.row_cond_.cast()), e.row_cond_ = ptr::null_mut());
                            }
                            false
                        }
                        CdefOp::InitRowSyncSlot(r) => {
                            let e = &mut *(*cs).cdef_row_mt.add(r);
                            if e.row_mutex_.is_null() {
                                e.row_mutex_ = alloc_or_oom(
                                    err,
                                    AllocKind::M(size_of::<pthread_mutex_t>()),
                                    OOM_MUTEX,
                                )
                                .cast();
                                if !e.row_mutex_.is_null() {
                                    sync_op(SyncOp::MutexInit(e.row_mutex_, ptr::null()));
                                }
                            }
                            if e.row_cond_.is_null() {
                                e.row_cond_ = alloc_or_oom(
                                    err,
                                    AllocKind::M(size_of::<pthread_cond_t>()),
                                    OOM_COND,
                                )
                                .cast();
                                if !e.row_cond_.is_null() {
                                    sync_op(SyncOp::CondInit(e.row_cond_, ptr::null()));
                                }
                            }
                            false
                        }
                        CdefOp::CommitSizes(s, nw) => {
                            (
                                ci.allocated_srcbuf_size,
                                ci.allocated_colbuf_size,
                                ci.allocated_linebuf_size,
                                ci.allocated_mi_rows,
                                ci.allocated_num_workers,
                            ) = (
                                s.srcbuf_size,
                                s.colbuf_size,
                                s.linebuf_size,
                                s.num_mi_rows,
                                nw,
                            );
                            false
                        }
                        _ => unreachable!(),
                    }
                }
            };
            if ok {
                if let Some((is_w, cap)) = cap_upd {
                    if is_w {
                        self.worker_cap = cap;
                    } else {
                        self.row_sync_cap = cap;
                    }
                }
            }
            ok
        }
    }

    #[derive(Clone, Copy)]
    pub(super) struct RstInfoState {
        pub num_planes: usize,
        pub mi_rows: i32,
        pub frame_w: i32,
        pub use_highbd: i32,
        pub subsampling_x: i32,
    }

    pub(super) enum RstOp {
        AllocBase(bool),
        ReallocPlane(usize, i32, i32),
        FreePlane(usize),
        FreeBase,
    }

    pub(super) struct RstEnv<'a> {
        cm: *mut AV1_COMMON,
        state: Option<RstInfoState>,
        _marker: PhantomData<&'a mut AV1_COMMON>,
    }

    impl RstInfoState {
        fn new(cm: &AV1_COMMON, seq: &SequenceHeader, num_planes: i32) -> Self {
            assert!((0..=3).contains(&num_planes));
            Self {
                num_planes: num_planes as usize,
                mi_rows: cm.mi_params.mi_rows,
                frame_w: cm.superres_upscaled_width,
                use_highbd: i32::from(seq.use_highbitdepth),
                subsampling_x: seq.subsampling_x,
            }
        }
    }

    impl<'a> RstEnv<'a> {
        // SAFETY: caller guarantees `cm` is non-null, aligned, and exclusively
        // owned for `'a` with valid `rst_info`; when `with_seq` is true,
        // `(*cm).seq_params` and `(*cm).error` are non-null and valid.
        #[inline]
        pub(super) unsafe fn new(cm: *mut AV1_COMMON, with_seq: bool) -> Self {
            assert!(!cm.is_null());
            let state = with_seq.then(|| {
                let r = &*cm;
                assert!(!r.seq_params.is_null() && !r.error.is_null());
                RstInfoState::new(r, &*r.seq_params, av1_num_planes(cm))
            });
            Self {
                cm,
                state,
                _marker: PhantomData,
            }
        }

        pub(super) fn state(&self) -> RstInfoState {
            self.state.expect("RstEnv constructed without seq state")
        }

        pub(super) fn exec(&mut self, op: RstOp) {
            match op {
                RstOp::AllocBase(_) => assert!(self.state.is_some()),
                RstOp::ReallocPlane(p, _, sz) => assert!(self.state.is_some() && p < 3 && sz >= 0),
                RstOp::FreePlane(p) => assert!(p < 3),
                RstOp::FreeBase => {}
            }
            // SAFETY: `RstEnv::new` validated exclusive ownership of `cm` and
            // non-null `error` for allocating ops; freed pointers are nulled
            // immediately and allocated pointers are stored before the next alloc.
            unsafe {
                let cm = &mut *self.cm;
                let free_p = |p: *mut *mut c_void| {
                    aom_free(*p);
                    *p = ptr::null_mut();
                };
                match op {
                    RstOp::AllocBase(sgr) => {
                        if cm.rst_tmpbuf.is_null() && sgr {
                            cm.rst_tmpbuf = alloc_or_oom(
                                cm.error,
                                AllocKind::A(16, RESTORATION_TMPBUF_ELEMS * 4),
                                OOM_RST_TMP,
                            )
                            .cast();
                        }
                        if cm.rlbs.is_null() {
                            cm.rlbs = alloc_or_oom(
                                cm.error,
                                AllocKind::M(size_of::<RestorationLineBuffers>()),
                                OOM_RLBS,
                            )
                            .cast();
                        }
                    }
                    RstOp::ReallocPlane(p, st, sz) => {
                        let b = &mut cm.rst_info[p].boundaries;
                        if sz != b.stripe_boundary_size
                            || b.stripe_boundary_above.is_null()
                            || b.stripe_boundary_below.is_null()
                        {
                            free_p((&raw mut b.stripe_boundary_above).cast());
                            free_p((&raw mut b.stripe_boundary_below).cast());
                            // Zeroed as a safeguard: the filter should only read saved rows.
                            let alloc = |oom| {
                                let p = alloc_or_oom(cm.error, AllocKind::A(32, sz as usize), oom);
                                if !p.is_null() {
                                    p.write_bytes(0, sz as usize);
                                }
                                p.cast()
                            };
                            b.stripe_boundary_above = alloc(OOM_ABOVE);
                            b.stripe_boundary_below = alloc(OOM_BELOW);
                        }
                        (b.stripe_boundary_size, b.stripe_boundary_stride) = (sz, st);
                    }
                    RstOp::FreePlane(p) => {
                        av1_free_restoration_struct(&raw mut cm.rst_info[p]);
                        let b = &mut cm.rst_info[p].boundaries;
                        free_p((&raw mut b.stripe_boundary_above).cast());
                        free_p((&raw mut b.stripe_boundary_below).cast());
                    }
                    RstOp::FreeBase => {
                        free_p((&raw mut cm.rst_tmpbuf).cast());
                        free_p((&raw mut cm.rlbs).cast());
                        aom_free_frame_buffer(&raw mut cm.rst_frame);
                    }
                }
            }
        }
    }

    pub(super) enum AboveOp {
        SetMeta(i32, i32, i32),
        AllocTable(usize, usize),
        AllocCell(usize, usize, usize),
        FreeCell(usize, usize),
        FreeTable(usize),
    }

    pub(super) struct AboveCtxEnv<'a> {
        ctx: *mut CommonContexts,
        rows_cap: usize,
        planes_cap: usize,
        table_caps: [usize; 5],
        _marker: PhantomData<&'a mut CommonContexts>,
    }

    impl<'a> AboveCtxEnv<'a> {
        // SAFETY: caller guarantees `ctx` is non-null, aligned, and exclusively
        // owned for `'a`, with all non-null sub-arrays allocated by `aom_calloc`
        // for at least `num_tile_rows.max(0)` row slots.
        #[inline]
        pub(super) unsafe fn new(ctx: *mut CommonContexts) -> Self {
            const {
                assert!(size_of::<ENTROPY_CONTEXT>() == 1);
                assert!(size_of::<PARTITION_CONTEXT>() == 1);
                assert!(size_of::<TXFM_CONTEXT>() == 1);
            }
            assert!(!ctx.is_null());
            let (r, p) = (
                (*ctx).num_tile_rows.max(0) as usize,
                ((*ctx).num_planes.max(0) as usize).min(3),
            );
            let tc = [
                if (*ctx).entropy[0].is_null() { 0 } else { r },
                if (*ctx).entropy[1].is_null() { 0 } else { r },
                if (*ctx).entropy[2].is_null() { 0 } else { r },
                if (*ctx).partition.is_null() { 0 } else { r },
                if (*ctx).txfm.is_null() { 0 } else { r },
            ];
            Self {
                ctx,
                rows_cap: r,
                planes_cap: p,
                table_caps: tc,
                _marker: PhantomData,
            }
        }

        pub(super) fn free_dims(&self) -> (usize, usize) {
            (self.rows_cap, self.planes_cap)
        }

        pub(super) fn exec(&mut self, op: AboveOp) -> bool {
            match op {
                AboveOp::SetMeta(r, c, p) => {
                    assert!(r >= 0 && c >= 0 && (0..=3).contains(&p));
                    self.rows_cap = r as usize;
                    self.planes_cap = p as usize;
                }
                AboveOp::AllocTable(k, _) => {
                    assert!(k < 5 && (k >= 3 || k < self.planes_cap) && self.table_caps[k] == 0);
                }
                AboveOp::FreeTable(k) => assert!(k < 5 && (k >= 3 || k < self.planes_cap)),
                AboveOp::AllocCell(k, r, _) => {
                    assert!(k < 5 && (k >= 3 || k < self.planes_cap) && r < self.table_caps[k]);
                }
                AboveOp::FreeCell(k, r) => {
                    assert!(k < 5 && (k >= 3 || k < self.planes_cap));
                    if self.table_caps[k] == 0 {
                        return k >= 3;
                    }
                    assert!(r < self.table_caps[k]);
                }
            }
            // SAFETY: `AboveCtxEnv::new` validated exclusive ownership of `ctx`;
            // per-table capacities `table_caps[k]` bound every row index `r`;
            // all three context element types are 1 byte (asserted at compile time).
            let ok = unsafe {
                let c = &mut *self.ctx;
                let mut tbl = |k| -> *mut *mut *mut u8 {
                    match k {
                        0..=2 => (&raw mut c.entropy[k]).cast(),
                        3 => (&raw mut c.partition).cast(),
                        _ => (&raw mut c.txfm).cast(),
                    }
                };
                match op {
                    AboveOp::SetMeta(r, cols, p) => {
                        (c.num_tile_rows, c.num_mi_cols, c.num_planes) = (r, cols, p);
                        true
                    }
                    AboveOp::AllocTable(k, rows) => {
                        let t = tbl(k);
                        *t = aom_calloc(rows, size_of::<*mut u8>()).cast();
                        !(*t).is_null()
                    }
                    AboveOp::AllocCell(k, r, cols) => {
                        let s = (*tbl(k)).add(r);
                        *s = aom_calloc(cols, 1).cast();
                        !(*s).is_null()
                    }
                    AboveOp::FreeCell(k, r) => {
                        let s = (*tbl(k)).add(r);
                        (aom_free((*s).cast()), *s = ptr::null_mut());
                        true
                    }
                    AboveOp::FreeTable(k) => {
                        let t = tbl(k);
                        (aom_free((*t).cast()), *t = ptr::null_mut());
                        true
                    }
                }
            };
            match op {
                AboveOp::AllocTable(k, rows) if ok => self.table_caps[k] = rows,
                AboveOp::FreeTable(k) => self.table_caps[k] = 0,
                _ => {}
            }
            ok
        }
    }
}

#[forbid(unsafe_code)]
mod core_impl {
    use super::env::{AboveCtxEnv, AboveOp, CdefEnv, CdefOp, CdefSlot, RstEnv, RstOp};
    use super::{
        align_above_context_mi_cols, compute_cdef_buffer_sizes, restoration_stripe_boundary_layout,
        STRIPE_BOUNDARY_PADDING,
    };

    fn free_cdef_bufs(env: &mut CdefEnv<'_>, worker: Option<usize>, src: bool, cols: [bool; 3]) {
        if src {
            env.exec(CdefOp::Free(CdefSlot::Src(worker)));
        }
        for (p, &free) in cols.iter().enumerate() {
            if free {
                env.exec(CdefOp::Free(CdefSlot::Col(worker, p)));
            }
        }
    }

    fn alloc_cdef_bufs(
        env: &mut CdefEnv<'_>,
        worker: Option<usize>,
        src_sz: usize,
        col_sz: [usize; 3],
        num_planes: usize,
    ) {
        env.exec(CdefOp::AllocSrc(worker, src_sz));
        for p in 0..num_planes {
            env.exec(CdefOp::AllocCol(worker, p, col_sz[p]));
        }
    }

    fn free_cdef_row_sync(env: &mut CdefEnv<'_>) {
        let cap = env.row_sync_cap();
        for r in 0..cap {
            env.exec(CdefOp::FreeRowSyncSlot(r));
        }
        env.exec(CdefOp::Free(CdefSlot::RowSync));
    }

    pub(super) fn free_cdef_buffers(env: &mut CdefEnv<'_>) {
        let (_, old_workers, has_worker) = env.free_meta();
        for p in 0..3 {
            env.exec(CdefOp::Free(CdefSlot::Line(p)));
        }
        free_cdef_bufs(env, None, true, [true; 3]);
        free_cdef_row_sync(env);
        if old_workers >= 2 && has_worker {
            for idx in (1..old_workers as usize).rev() {
                free_cdef_bufs(env, Some(idx), true, [true; 3]);
            }
            env.exec(CdefOp::Free(CdefSlot::Workers));
        }
    }

    pub(super) fn alloc_cdef_buffers(env: &mut CdefEnv<'_>, num_workers: i32, init_worker: bool) {
        let st = env.state();
        let sizes = compute_cdef_buffer_sizes(
            st.mi_rows,
            st.mi_cols,
            st.subsampling_x,
            st.num_planes,
            num_workers,
            st.is_cdef_enabled,
        );
        for p in 0..3 {
            if sizes.linebuf_size[p] != st.old_linebuf_size[p] {
                env.exec(CdefOp::Free(CdefSlot::Line(p)));
            }
        }
        let free_src = sizes.srcbuf_size != st.old_srcbuf_size;
        let free_cols = core::array::from_fn(|p| sizes.colbuf_size[p] != st.old_colbuf_size[p]);
        free_cdef_bufs(env, None, free_src, free_cols);
        if st.has_worker && init_worker {
            if st.old_num_workers != num_workers {
                if st.old_num_workers > 1 {
                    for idx in (1..st.old_num_workers as usize).rev() {
                        free_cdef_bufs(env, Some(idx), true, [true; 3]);
                    }
                }
                env.exec(CdefOp::Free(CdefSlot::Workers));
            } else if num_workers > 1 {
                for idx in (1..num_workers as usize).rev() {
                    free_cdef_bufs(env, Some(idx), free_src, free_cols);
                }
            }
        }
        if st.old_mi_rows != sizes.num_mi_rows {
            free_cdef_row_sync(env);
        }
        env.exec(CdefOp::CommitSizes(sizes, num_workers));
        if !st.is_cdef_enabled {
            return;
        }
        let planes = st.num_planes as usize;
        alloc_cdef_bufs(env, None, sizes.srcbuf_size, sizes.colbuf_size, planes);
        for p in 0..planes {
            env.exec(CdefOp::AllocLinebuf(p, sizes.linebuf_size[p]));
        }
        if num_workers < 2 {
            return;
        }
        if init_worker {
            env.exec(CdefOp::AllocWorkers(num_workers as usize));
            for idx in (1..num_workers as usize).rev() {
                alloc_cdef_bufs(env, Some(idx), sizes.srcbuf_size, sizes.colbuf_size, planes);
            }
        }
        let rows = sizes.num_mi_rows.max(0) as usize;
        if env.exec(CdefOp::AllocRowSync(rows)) {
            for r in 0..rows {
                env.exec(CdefOp::InitRowSyncSlot(r));
            }
        }
    }

    pub(super) fn alloc_restoration_buffers(env: &mut RstEnv<'_>, is_sgr_enabled: bool) {
        env.exec(RstOp::AllocBase(is_sgr_enabled));
        let st = env.state();
        for p in 0..st.num_planes {
            let (stride, buf_size) = restoration_stripe_boundary_layout(
                st.mi_rows,
                st.frame_w,
                st.use_highbd,
                st.subsampling_x,
                p as i32,
            );
            env.exec(RstOp::ReallocPlane(
                p,
                stride,
                buf_size + STRIPE_BOUNDARY_PADDING,
            ));
        }
    }

    pub(super) fn free_restoration_buffers(env: &mut RstEnv<'_>) {
        for p in 0..3 {
            env.exec(RstOp::FreePlane(p));
        }
        env.exec(RstOp::FreeBase);
    }

    pub(super) fn alloc_above_context_buffers(
        env: &mut AboveCtxEnv<'_>,
        num_tile_rows: i32,
        num_mi_cols: i32,
        num_planes: i32,
    ) -> i32 {
        let aligned = align_above_context_mi_cols(num_mi_cols);
        env.exec(AboveOp::SetMeta(num_tile_rows, aligned, num_planes));
        let (pl, rows, cols) = (
            num_planes as usize,
            num_tile_rows as usize,
            aligned as usize,
        );
        for p in 0..pl {
            if !env.exec(AboveOp::AllocTable(p, rows)) {
                return 1;
            }
        }
        if !env.exec(AboveOp::AllocTable(3, rows)) || !env.exec(AboveOp::AllocTable(4, rows)) {
            return 1;
        }
        for r in 0..rows {
            for p in 0..pl {
                if !env.exec(AboveOp::AllocCell(p, r, cols)) {
                    return 1;
                }
            }
            if !env.exec(AboveOp::AllocCell(3, r, cols))
                || !env.exec(AboveOp::AllocCell(4, r, cols))
            {
                return 1;
            }
        }
        0
    }

    pub(super) fn free_above_context_buffers(env: &mut AboveCtxEnv<'_>) {
        let (rows, pl) = env.free_dims();
        for r in 0..rows {
            for p in 0..pl {
                if !env.exec(AboveOp::FreeCell(p, r)) {
                    break;
                }
            }
            env.exec(AboveOp::FreeCell(3, r));
            env.exec(AboveOp::FreeCell(4, r));
        }
        for p in 0..pl {
            env.exec(AboveOp::FreeTable(p));
        }
        env.exec(AboveOp::FreeTable(3));
        env.exec(AboveOp::FreeTable(4));
        env.exec(AboveOp::SetMeta(0, 0, 0));
    }

    pub(super) fn alloc_context_buffers_flow(
        cur_alloc_sz: i32,
        cur_grid_sz: i32,
        alloc_sz: i32,
        grid_sz: i32,
        mut free_mi: impl FnMut(),
        mut alloc_step: impl FnMut(usize) -> bool,
        mut on_oom: impl FnMut(),
    ) -> i32 {
        if cur_alloc_sz < alloc_sz || cur_grid_sz < grid_sz {
            free_mi();
            for step in 0..3 {
                if !alloc_step(step) {
                    on_oom();
                    return 1;
                }
            }
        }
        0
    }
}

// SAFETY: caller guarantees `pool` points to an initialized writable
// `BufferPool` whose `frame_bufs` (when `num_frame_bufs > 0`) was allocated by
// `aom_calloc`/`aom_malloc` with `num_frame_bufs` entries, and `release_fb_cb`
// is valid whenever any buffer has `ref_count > 0 && !raw_frame_buffer.data.is_null()`.
pub unsafe extern "C-unwind" fn av1_free_ref_frame_buffers(pool: *mut BufferPool) {
    let p = &mut *pool;
    for fb in core::slice::from_raw_parts_mut(p.frame_bufs, usize::from(p.num_frame_bufs)) {
        if fb.ref_count > 0 && !fb.raw_frame_buffer.data.is_null() {
            p.release_fb_cb.expect("non-null")(p.cb_priv, &raw mut fb.raw_frame_buffer);
            fb.raw_frame_buffer = aom_codec_frame_buffer_t {
                data: ptr::null_mut(),
                size: 0,
                priv_0: ptr::null_mut(),
            };
            fb.ref_count = 0;
        }
        (
            aom_free(fb.mvs.cast()),
            fb.mvs = ptr::null_mut(),
            aom_free(fb.seg_map.cast()),
            fb.seg_map = ptr::null_mut(),
        );
        aom_free_frame_buffer(&raw mut fb.buf);
    }
    (
        aom_free(p.frame_bufs.cast()),
        p.frame_bufs = ptr::null_mut(),
        p.num_frame_bufs = 0,
    );
}

// SAFETY: caller guarantees `cm`, `cdef_worker`, and `cdef_sync` point to
// initialized structs whose CDEF buffers and row sync objects were allocated
// by `av1_alloc_cdef_buffers` (or zero-initialized).
pub unsafe extern "C-unwind" fn av1_free_cdef_buffers(
    cm: *mut AV1_COMMON,
    cw: *mut *mut AV1CdefWorkerData,
    cs: *mut AV1CdefSync,
) {
    core_impl::free_cdef_buffers(&mut env::CdefEnv::new(cm, cw, cs, false, true));
}

// SAFETY: caller guarantees `cm` (including `cm.seq_params` and `cm.error`),
// `cw`, and `cs` point to initialized writable structs, and `cm.error` has an
// active setjmp frame when allocations are needed.
pub unsafe extern "C-unwind" fn av1_alloc_cdef_buffers(
    cm: *mut AV1_COMMON,
    cw: *mut *mut AV1CdefWorkerData,
    cs: *mut AV1CdefSync,
    nw: i32,
    init: i32,
) {
    let init_worker = init != 0;
    core_impl::alloc_cdef_buffers(
        &mut env::CdefEnv::new(cm, cw, cs, true, init_worker),
        nw,
        init_worker,
    );
}

// SAFETY: caller guarantees `cm` (including `cm.seq_params` and `cm.error`)
// points to an initialized writable `AV1_COMMON` with an active setjmp frame.
pub unsafe extern "C-unwind" fn av1_alloc_restoration_buffers(cm: *mut AV1_COMMON, sgr: bool) {
    core_impl::alloc_restoration_buffers(&mut env::RstEnv::new(cm, true), sgr);
}

// SAFETY: caller guarantees `cm` points to an initialized writable `AV1_COMMON`
// whose restoration buffers were allocated by `av1_alloc_restoration_buffers`
// (or zero-initialized).
pub unsafe extern "C-unwind" fn av1_free_restoration_buffers(cm: *mut AV1_COMMON) {
    core_impl::free_restoration_buffers(&mut env::RstEnv::new(cm, false));
}

// SAFETY: caller guarantees `above_contexts` points to an initialized writable
// `CommonContexts` whose non-null arrays were allocated by
// `av1_alloc_above_context_buffers`.
pub unsafe extern "C-unwind" fn av1_free_above_context_buffers(ctx: *mut CommonContexts) {
    core_impl::free_above_context_buffers(&mut env::AboveCtxEnv::new(ctx));
}

// SAFETY: caller guarantees `cm` points to an initialized writable `AV1_COMMON`
// whose `mi_params.free_mi` callback (if `Some`) is valid for `&raw mut (*cm).mi_params`.
pub unsafe extern "C-unwind" fn av1_free_context_buffers(cm: *mut AV1_COMMON) {
    if let Some(f) = (*cm).mi_params.free_mi {
        f(&raw mut (*cm).mi_params);
    }
    av1_free_above_context_buffers(&raw mut (*cm).above_contexts);
}

// SAFETY: caller guarantees `ctx` points to a writable `CommonContexts` (whose
// previously allocated buffers have been freed), `rows >= 0`, `cols >= 0`, and
// `planes` is in `0..=MAX_MB_PLANE`.
pub unsafe extern "C-unwind" fn av1_alloc_above_context_buffers(
    ctx: *mut CommonContexts,
    r: i32,
    c: i32,
    p: i32,
) -> i32 {
    core_impl::alloc_above_context_buffers(&mut env::AboveCtxEnv::new(ctx), r, c, p)
}

// SAFETY: caller guarantees `cm` points to an initialized writable `AV1_COMMON`
// with valid `mi_params.set_mb_mi` and `mi_params.free_mi` callbacks.
pub unsafe extern "C-unwind" fn av1_alloc_context_buffers(
    cm: *mut AV1_COMMON,
    w: i32,
    h: i32,
    mp_bs: BLOCK_SIZE,
) -> i32 {
    let mp = &raw mut (*cm).mi_params;
    let set_mi = (*mp).set_mb_mi.expect("non-null");
    set_mi(mp, w, h, mp_bs);
    let (gs, asz) = mi_buffer_sizes(&*mp);
    core_impl::alloc_context_buffers_flow(
        (*mp).mi_alloc_size,
        (*mp).mi_grid_size,
        asz,
        gs,
        || (*mp).free_mi.expect("non-null")(mp),
        |step| {
            let (n, sz, dst, sz_slot) = match step {
                0 => (
                    asz,
                    size_of::<MB_MODE_INFO>(),
                    (&raw mut (*mp).mi_alloc).cast(),
                    Some((&raw mut (*mp).mi_alloc_size, asz)),
                ),
                1 => (
                    gs,
                    size_of::<*mut MB_MODE_INFO>(),
                    (&raw mut (*mp).mi_grid_base).cast(),
                    None,
                ),
                _ => (
                    gs,
                    size_of::<TX_TYPE>(),
                    (&raw mut (*mp).tx_type_map).cast(),
                    Some((&raw mut (*mp).mi_grid_size, gs)),
                ),
            };
            let p = aom_calloc(n as usize, sz);
            *dst = p;
            if let (false, Some((s, v))) = (p.is_null(), sz_slot) {
                *s = v;
            }
            !p.is_null()
        },
        || {
            set_mi(mp, 0, 0, BLOCK_4X4);
            av1_free_context_buffers(cm);
        },
    )
}

// SAFETY: caller guarantees `cm` points to an initialized writable `AV1_COMMON`
// whose `fc` and `default_frame_context` were allocated by `aom_calloc`/`aom_malloc`
// (or are null).
pub unsafe extern "C-unwind" fn av1_remove_common(cm: *mut AV1_COMMON) {
    av1_free_context_buffers(cm);
    (aom_free((*cm).fc.cast()), (*cm).fc = ptr::null_mut());
    (
        aom_free((*cm).default_frame_context.cast()),
        (*cm).default_frame_context = ptr::null_mut(),
    );
}

// SAFETY: caller guarantees `mi_params` points to an initialized writable
// `CommonModeInfoParams` with a valid `setup_mi` callback.
pub unsafe extern "C-unwind" fn av1_init_mi_buffers(mi_params: *mut CommonModeInfoParams) {
    (*mi_params).setup_mi.expect("non-null function pointer")(mi_params);
}

#[cfg(test)]
mod tests {
    use core::ffi::c_void;

    use super::*;

    #[test]
    fn mb_count_and_alignment() {
        assert_eq!(av1_get_MBs(16, 16), 1);
        assert_eq!(av1_get_MBs(64, 64), 16);
        assert_eq!(av1_get_MBs(1920, 1080), 120 * 68);
        assert_eq!(align_above_context_mi_cols(1), 32);
        assert_eq!(align_above_context_mi_cols(32), 32);
        assert_eq!(align_above_context_mi_cols(33), 64);
    }

    #[test]
    fn cdef_and_restoration_size_calculations() {
        let disabled = compute_cdef_buffer_sizes(32, 32, 1, 3, 1, false);
        assert_eq!(disabled.num_mi_rows, 2);
        assert_eq!(disabled.srcbuf_size, 0);
        assert_eq!(disabled.linebuf_size, [0, 0, 0]);
        assert_eq!(disabled.colbuf_size, [0, 0, 0]);

        let single = compute_cdef_buffer_sizes(32, 32, 1, 3, 1, true);
        assert_eq!(single.num_mi_rows, 2);
        assert_eq!(
            single.srcbuf_size,
            size_of::<u16>() * (CDEF_INBUF_SIZE as usize)
        );
        assert!(single.linebuf_size[0] > 0);
        assert_eq!(single.linebuf_size[1], single.linebuf_size[0] / 2);
        assert_eq!(single.linebuf_size[2], single.linebuf_size[1]);

        let (stride_8, size_8) = restoration_stripe_boundary_layout(32, 128, 0, 1, 0);
        let (stride_10, size_10) = restoration_stripe_boundary_layout(32, 128, 1, 1, 0);
        assert_eq!(stride_8, stride_10);
        assert_eq!(stride_8 % 32, 0);
        assert_eq!(size_10, size_8 * 2);
    }

    #[test]
    fn alloc_context_buffers_reallocation_with_real_free_mi() {
        unsafe extern "C-unwind" fn test_set_mb_mi(
            mi_params: *mut CommonModeInfoParams,
            w: i32,
            h: i32,
            bsize: BLOCK_SIZE,
        ) {
            (*mi_params).mi_cols = w >> MI_SIZE_LOG2;
            (*mi_params).mi_rows = h >> MI_SIZE_LOG2;
            (*mi_params).mi_stride = (*mi_params).mi_cols + 16;
            (*mi_params).mi_alloc_bsize = bsize;
            (*mi_params).mi_alloc_stride = (*mi_params).mi_stride;
        }
        unsafe extern "C-unwind" fn test_free_mi(mi_params: *mut CommonModeInfoParams) {
            aom_free((*mi_params).mi_alloc.cast::<c_void>());
            (*mi_params).mi_alloc = ptr::null_mut();
            (*mi_params).mi_alloc_size = 0;
            aom_free((*mi_params).mi_grid_base.cast::<c_void>());
            (*mi_params).mi_grid_base = ptr::null_mut();
            aom_free((*mi_params).tx_type_map.cast::<c_void>());
            (*mi_params).tx_type_map = ptr::null_mut();
            (*mi_params).mi_grid_size = 0;
        }

        let mut cm: AV1_COMMON = unsafe { core::mem::zeroed() };
        cm.mi_params.set_mb_mi = Some(test_set_mb_mi);
        cm.mi_params.free_mi = Some(test_free_mi);

        unsafe {
            assert_eq!(av1_alloc_context_buffers(&raw mut cm, 64, 64, BLOCK_4X4), 0);
            assert!(!cm.mi_params.mi_alloc.is_null());
            assert!(!cm.mi_params.mi_grid_base.is_null());
            assert!(!cm.mi_params.tx_type_map.is_null());

            assert_eq!(
                av1_alloc_context_buffers(&raw mut cm, 160, 160, BLOCK_4X4),
                0
            );
            assert!(cm.mi_params.mi_grid_size > 0);

            av1_free_context_buffers(&raw mut cm);
            assert!(cm.mi_params.mi_alloc.is_null());
            assert!(cm.mi_params.mi_grid_base.is_null());
            assert!(cm.mi_params.tx_type_map.is_null());
        }
    }

    #[test]
    #[should_panic]
    fn cdef_env_rejects_null() {
        let _ = unsafe {
            env::CdefEnv::new(
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null_mut(),
                false,
                true,
            )
        };
    }

    #[test]
    #[should_panic]
    fn rst_env_rejects_null() {
        let _ = unsafe { env::RstEnv::new(ptr::null_mut(), false) };
    }

    #[test]
    #[should_panic]
    fn above_ctx_env_rejects_invalid_planes() {
        let mut ctx: CommonContexts = unsafe { core::mem::zeroed() };
        let mut h = unsafe { env::AboveCtxEnv::new(&raw mut ctx) };
        let _ = h.exec(env::AboveOp::SetMeta(1, 32, 4));
    }

    #[test]
    #[should_panic]
    fn above_ctx_env_rejects_oob_cell_after_set_meta() {
        let mut ctx: CommonContexts = unsafe { core::mem::zeroed() };
        let mut h = unsafe { env::AboveCtxEnv::new(&raw mut ctx) };
        h.exec(env::AboveOp::SetMeta(1, 32, 1));
        assert!(h.exec(env::AboveOp::AllocTable(0, 1)));
        // Growing metadata does NOT grow an already-allocated table.
        h.exec(env::AboveOp::SetMeta(4, 32, 1));
        let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _ = h.exec(env::AboveOp::AllocCell(0, 2, 32));
        }));
        h.exec(env::AboveOp::FreeTable(0));
        if let Err(e) = res {
            std::panic::resume_unwind(e);
        }
    }

    #[test]
    #[should_panic]
    fn cdef_env_rejects_alloc_without_seq_state() {
        let mut cm: AV1_COMMON = unsafe { core::mem::zeroed() };
        let mut cw: *mut AV1CdefWorkerData = ptr::null_mut();
        let mut cs: AV1CdefSync = unsafe { core::mem::zeroed() };
        let mut e =
            unsafe { env::CdefEnv::new(&raw mut cm, &raw mut cw, &raw mut cs, false, true) };
        let _ = e.exec(env::CdefOp::AllocLinebuf(0, 16));
    }

    #[test]
    #[should_panic]
    fn cdef_env_alloc_workers_bounds_and_rejects_oob_slot() {
        // Probe A5: CdefEnv computes exact AV1CdefWorkerData element size itself
        // and enforces `idx < worker_cap` on every worker slot access.
        let mut seq: SequenceHeader = unsafe { core::mem::zeroed() };
        let mut err: aom_internal_error_info = unsafe { core::mem::zeroed() };
        err.setjmp = 1;
        let mut cm: AV1_COMMON = unsafe { core::mem::zeroed() };
        cm.seq_params = &raw mut seq;
        cm.error = &raw mut err;
        let mut cw: *mut AV1CdefWorkerData = ptr::null_mut();
        let mut cs: AV1CdefSync = unsafe { core::mem::zeroed() };
        let mut e = unsafe { env::CdefEnv::new(&raw mut cm, &raw mut cw, &raw mut cs, true, true) };
        assert!(e.exec(env::CdefOp::AllocWorkers(2)));
        assert!(e.exec(env::CdefOp::AllocSrc(Some(1), 64)));
        let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _ = e.exec(env::CdefOp::Free(env::CdefSlot::Src(Some(2))));
        }));
        e.exec(env::CdefOp::Free(env::CdefSlot::Src(Some(1))));
        e.exec(env::CdefOp::Free(env::CdefSlot::Workers));
        if let Err(err) = res {
            std::panic::resume_unwind(err);
        }
    }

    #[test]
    #[should_panic]
    fn cdef_env_rejects_commit_sizes_exceeding_worker_cap() {
        let mut seq: SequenceHeader = unsafe { core::mem::zeroed() };
        let mut err: aom_internal_error_info = unsafe { core::mem::zeroed() };
        err.setjmp = 1;
        let mut cm: AV1_COMMON = unsafe { core::mem::zeroed() };
        cm.seq_params = &raw mut seq;
        cm.error = &raw mut err;
        let mut cw: *mut AV1CdefWorkerData = ptr::null_mut();
        let mut cs: AV1CdefSync = unsafe { core::mem::zeroed() };
        let mut e = unsafe { env::CdefEnv::new(&raw mut cm, &raw mut cw, &raw mut cs, true, true) };
        assert!(e.exec(env::CdefOp::AllocWorkers(2)));
        let sizes = CdefBufferSizes {
            num_mi_rows: 1,
            srcbuf_size: 0,
            linebuf_size: [0; 3],
            colbuf_size: [0; 3],
        };
        let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _ = e.exec(env::CdefOp::CommitSizes(sizes, 4));
        }));
        e.exec(env::CdefOp::Free(env::CdefSlot::Workers));
        if let Err(err) = res {
            std::panic::resume_unwind(err);
        }
    }

    #[test]
    fn cdef_fpmt_shared_worker_growth_sequence() {
        // Probe B1 (FPMT regression): primary `cm0` owns & grows shared `cw` (2 -> 4)
        // while secondary `cm1` shares `cw` (`init_worker = 0`).
        let mut seq: SequenceHeader = unsafe { core::mem::zeroed() };
        seq.enable_cdef = 1;
        seq.monochrome = 1;
        let mut err0: aom_internal_error_info = unsafe { core::mem::zeroed() };
        let mut err1: aom_internal_error_info = unsafe { core::mem::zeroed() };
        err0.setjmp = 1;
        err1.setjmp = 1;
        let mut cm0: AV1_COMMON = unsafe { core::mem::zeroed() };
        let mut cm1: AV1_COMMON = unsafe { core::mem::zeroed() };
        for (cm, err) in [(&mut cm0, &raw mut err0), (&mut cm1, &raw mut err1)] {
            cm.seq_params = &raw mut seq;
            cm.error = err;
            cm.mi_params.mi_rows = 16;
            cm.mi_params.mi_cols = 16;
        }
        let mut cw: *mut AV1CdefWorkerData = ptr::null_mut();
        let mut cs0: AV1CdefSync = unsafe { core::mem::zeroed() };
        let mut cs1: AV1CdefSync = unsafe { core::mem::zeroed() };
        unsafe {
            av1_alloc_cdef_buffers(&raw mut cm0, &raw mut cw, &raw mut cs0, 2, 1);
            av1_alloc_cdef_buffers(&raw mut cm1, &raw mut cw, &raw mut cs1, 2, 0);
            av1_alloc_cdef_buffers(&raw mut cm0, &raw mut cw, &raw mut cs0, 4, 1);
            av1_alloc_cdef_buffers(&raw mut cm1, &raw mut cw, &raw mut cs1, 4, 0);
            assert!(!cw.is_null());
            assert_eq!(cm0.cdef_info.allocated_num_workers, 4);
            assert_eq!(cm1.cdef_info.allocated_num_workers, 4);
            av1_free_cdef_buffers(&raw mut cm0, &raw mut cw, &raw mut cs0);
            assert!(cw.is_null());
            let mut null_cw: *mut AV1CdefWorkerData = ptr::null_mut();
            av1_free_cdef_buffers(&raw mut cm1, &raw mut null_cw, &raw mut cs1);
        }
    }

    #[test]
    #[should_panic]
    fn cdef_env_alloc_workers_zero_blocks_commit_and_slot_access() {
        // Probe B1 (`Some(0)` cap): `AllocWorkers(0)` creates a live 0-element
        // allocation; `CommitSizes(.., 1000)` and `Free(Src(Some(500)))` must panic.
        let mut seq: SequenceHeader = unsafe { core::mem::zeroed() };
        let mut err: aom_internal_error_info = unsafe { core::mem::zeroed() };
        err.setjmp = 1;
        let mut cm: AV1_COMMON = unsafe { core::mem::zeroed() };
        cm.seq_params = &raw mut seq;
        cm.error = &raw mut err;
        let mut cw: *mut AV1CdefWorkerData = ptr::null_mut();
        let mut cs: AV1CdefSync = unsafe { core::mem::zeroed() };
        let mut e = unsafe { env::CdefEnv::new(&raw mut cm, &raw mut cw, &raw mut cs, true, true) };
        assert!(e.exec(env::CdefOp::AllocWorkers(0)));
        assert!(!cw.is_null());
        let sizes = CdefBufferSizes {
            num_mi_rows: 0,
            srcbuf_size: 0,
            linebuf_size: [0; 3],
            colbuf_size: [0; 3],
        };
        assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _ = e.exec(env::CdefOp::CommitSizes(sizes, 1000));
        }))
        .is_err());
        let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _ = e.exec(env::CdefOp::Free(env::CdefSlot::Src(Some(500))));
        }));
        e.exec(env::CdefOp::Free(env::CdefSlot::Workers));
        if let Err(err) = res {
            std::panic::resume_unwind(err);
        }
    }

    #[test]
    #[should_panic]
    fn cdef_env_alloc_row_sync_zero_blocks_commit_and_slot_access() {
        // Probe B1 (`row_sync_cap == Some(0)`): `AllocRowSync(0)` creates a live
        // 0-element allocation; `CommitSizes(num_mi_rows=1000)` and `FreeRowSyncSlot(500)` must panic.
        let mut seq: SequenceHeader = unsafe { core::mem::zeroed() };
        let mut err: aom_internal_error_info = unsafe { core::mem::zeroed() };
        err.setjmp = 1;
        let mut cm: AV1_COMMON = unsafe { core::mem::zeroed() };
        cm.seq_params = &raw mut seq;
        cm.error = &raw mut err;
        let mut cw: *mut AV1CdefWorkerData = ptr::null_mut();
        let mut cs: AV1CdefSync = unsafe { core::mem::zeroed() };
        let mut e = unsafe { env::CdefEnv::new(&raw mut cm, &raw mut cw, &raw mut cs, true, true) };
        assert!(e.exec(env::CdefOp::AllocRowSync(0)));
        assert!(!cs.cdef_row_mt.is_null());
        let sizes = CdefBufferSizes {
            num_mi_rows: 1000,
            srcbuf_size: 0,
            linebuf_size: [0; 3],
            colbuf_size: [0; 3],
        };
        assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _ = e.exec(env::CdefOp::CommitSizes(sizes, 0));
        }))
        .is_err());
        let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _ = e.exec(env::CdefOp::FreeRowSyncSlot(500));
        }));
        e.exec(env::CdefOp::Free(env::CdefSlot::RowSync));
        if let Err(err) = res {
            std::panic::resume_unwind(err);
        }
    }

    #[test]
    #[should_panic]
    fn cdef_env_non_owning_workers_rejects_alloc_workers() {
        let mut seq: SequenceHeader = unsafe { core::mem::zeroed() };
        let mut err: aom_internal_error_info = unsafe { core::mem::zeroed() };
        err.setjmp = 1;
        let mut cm: AV1_COMMON = unsafe { core::mem::zeroed() };
        cm.seq_params = &raw mut seq;
        cm.error = &raw mut err;
        let mut cw: *mut AV1CdefWorkerData = ptr::null_mut();
        let mut cs: AV1CdefSync = unsafe { core::mem::zeroed() };
        let mut e =
            unsafe { env::CdefEnv::new(&raw mut cm, &raw mut cw, &raw mut cs, true, false) };
        let _ = e.exec(env::CdefOp::AllocWorkers(2));
    }

    #[test]
    #[should_panic]
    fn cdef_env_oom_leaves_worker_cap_zero() {
        // Probe A7: failed AllocWorkers (OOM) must leave worker_cap == None so
        // subsequent Free(Src(Some(3))) panics cleanly instead of dereferencing null.
        let mut seq: SequenceHeader = unsafe { core::mem::zeroed() };
        let mut err: aom_internal_error_info = unsafe { core::mem::zeroed() };
        err.setjmp = 1;
        let mut cm: AV1_COMMON = unsafe { core::mem::zeroed() };
        cm.seq_params = &raw mut seq;
        cm.error = &raw mut err;
        let mut cw: *mut AV1CdefWorkerData = ptr::null_mut();
        let mut cs: AV1CdefSync = unsafe { core::mem::zeroed() };
        let mut e = unsafe { env::CdefEnv::new(&raw mut cm, &raw mut cw, &raw mut cs, true, true) };
        let jmp = (&raw mut err.jmp).cast();
        let jumped = crate::jump::scope(jmp, || {
            let _ = e.exec(env::CdefOp::AllocWorkers(1_000_000_000));
        });
        assert!(jumped.is_none());
        assert!(cw.is_null());
        let _ = e.exec(env::CdefOp::Free(env::CdefSlot::Src(Some(3))));
    }

    #[cfg(not(debug_assertions))]
    #[test]
    #[should_panic]
    fn cdef_env_oom_no_setjmp_leaves_worker_cap_zero() {
        // Probe A7 (release, setjmp == 0): non-unwinding OOM returns false and
        // leaves worker_cap == None so Free(Src(Some(3))) panics instead of SIGSEGV.
        let mut seq: SequenceHeader = unsafe { core::mem::zeroed() };
        let mut err: aom_internal_error_info = unsafe { core::mem::zeroed() };
        err.setjmp = 0;
        let mut cm: AV1_COMMON = unsafe { core::mem::zeroed() };
        cm.seq_params = &raw mut seq;
        cm.error = &raw mut err;
        let mut cw: *mut AV1CdefWorkerData = ptr::null_mut();
        let mut cs: AV1CdefSync = unsafe { core::mem::zeroed() };
        let mut e = unsafe { env::CdefEnv::new(&raw mut cm, &raw mut cw, &raw mut cs, true, true) };
        assert!(!e.exec(env::CdefOp::AllocWorkers(1_000_000_000)));
        assert!(cw.is_null());
        let _ = e.exec(env::CdefOp::Free(env::CdefSlot::Src(Some(3))));
    }

    #[test]
    #[should_panic]
    fn rst_env_rejects_alloc_without_seq_state() {
        let mut cm: AV1_COMMON = unsafe { core::mem::zeroed() };
        let mut e = unsafe { env::RstEnv::new(&raw mut cm, false) };
        e.exec(env::RstOp::AllocBase(true));
    }
}
