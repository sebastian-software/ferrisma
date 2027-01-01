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

// Ported from upstream/aom/av1/decoder/decoder.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

#[cfg(test)]
use ::core::ffi::c_void;
use ::core::mem::size_of;
use ::core::ptr;

use crate::aom::aom_codec::{aom_internal_error, aom_set_error};
use crate::aom::aom_image::aom_img_metadata_array_free;
use crate::aom_mem::aom_mem::{aom_free, aom_memalign};
use crate::aom_scale::generic::yv12config::aom_free_frame_buffer;
use crate::aom_scale::generic::yv12extend::aom_yv12_copy_frame_c;
use crate::aom_util::aom_thread::aom_get_worker_interface;
use crate::av1::common::alloccommon::av1_remove_common;
use crate::av1::common::av1_common_int::{
    assign_cur_frame_new_fb, av1_num_planes, get_ref_frame, get_ref_frame_buf, lock_buffer_pool,
    unlock_buffer_pool,
};
use crate::av1::common::av1_loopfilter::av1_loop_filter_init;
use crate::av1::common::blockd::is_inter_block;
use crate::av1::common::quant_common::av1_qm_init;
use crate::av1::common::thread_common::{av1_loop_filter_dealloc, av1_loop_restoration_dealloc};
use crate::av1::decoder::decodeframe::{av1_dec_row_mt_dealloc, av1_free_mc_tmp_buf};
use crate::av1::decoder::obu::aom_decode_frame_from_obus;
use crate::av1::decoder::types::*;
use crate::av1::encoder::encoder_utils::equal_dimensions_and_border;
use crate::types::*;

#[forbid(unsafe_code)]
mod core {
    use crate::aom_dsp::aom_dsp_rtcd::aom_dsp_rtcd;
    use crate::aom_scale::aom_scale_rtcd::aom_scale_rtcd;
    use crate::av1::common::av1_common_int::calc_mi_size;
    use crate::av1::common::av1_rtcd::av1_rtcd;
    use crate::av1::common::common_data::{mi_size_high, mi_size_wide};
    use crate::av1::common::reconinter::av1_init_wedge_masks;
    use crate::av1::common::reconintra::av1_init_intra_predictors;
    use crate::av1::common::restoration::av1_loop_restoration_precal;
    use crate::av1::decoder::types::AV1Decoder;
    use crate::platform::c_assert;
    use crate::types::*;

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub(super) struct DecMbMiLayout {
        pub(super) mi_cols: i32,
        pub(super) mi_rows: i32,
        pub(super) mi_stride: i32,
        pub(super) mb_cols: i32,
        pub(super) mb_rows: i32,
        pub(super) mbs: i32,
        pub(super) mi_alloc_bsize: BLOCK_SIZE,
        pub(super) mi_alloc_stride: i32,
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub(super) struct PlaneDims {
        pub(super) y_width: i32,
        pub(super) y_height: i32,
        pub(super) uv_width: i32,
        pub(super) uv_height: i32,
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub(super) enum OutputFrameSlot {
        Append(usize),
        Overflow,
        ReplaceFirst,
        SetFirst,
    }

    pub(super) struct DecPbi<'a> {
        pub(super) error_code: &'a mut aom_codec_err_t,
        pub(super) decoding_first_frame: &'a mut i32,
        pub(super) meta: PbiMeta,
    }

    impl<'a> DecPbi<'a> {
        pub(super) fn new(p: &'a mut AV1Decoder, prev_mi: Option<(i32, i32)>) -> Self {
            let cm = &p.common;
            let meta = make_pbi_meta(
                p.camera_frame_header_ready,
                p.output_all_layers,
                p.num_output_frames,
                p.num_workers,
                p.allocated_tiles,
                !p.thread_data.is_null(),
                !p.tile_workers.is_null(),
                !p.tile_data.is_null(),
                cm.current_frame.refresh_frame_flags,
                cm.show_existing_frame,
                cm.show_frame,
                cm.seg.enabled,
                cm.mi_params.mi_rows,
                cm.mi_params.mi_cols,
                prev_mi,
            );
            Self {
                error_code: &mut p.error.error_code,
                decoding_first_frame: &mut p.decoding_first_frame,
                meta,
            }
        }
    }

    #[derive(Clone, Copy)]
    pub(super) struct PbiMeta {
        pub(super) camera_frame_header_ready: i32,
        pub(super) output_all_layers: i32,
        pub(super) num_output_frames: usize,
        pub(super) num_workers: i32,
        pub(super) allocated_tiles: i32,
        pub(super) has_thread_data: bool,
        pub(super) has_tile_workers: bool,
        pub(super) has_tile_data: bool,
        pub(super) refresh_frame_flags: i32,
        pub(super) show_existing_frame: i32,
        pub(super) show_frame: i32,
        pub(super) seg_enabled: u8,
        pub(super) mi_rows: i32,
        pub(super) mi_cols: i32,
        pub(super) prev_frame_dims: Option<(i32, i32)>,
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) const fn make_pbi_meta(
        camera_frame_header_ready: i32,
        output_all_layers: i32,
        num_output_frames: usize,
        num_workers: i32,
        allocated_tiles: i32,
        has_thread_data: bool,
        has_tile_workers: bool,
        has_tile_data: bool,
        refresh_frame_flags: i32,
        show_existing_frame: i32,
        show_frame: i32,
        seg_enabled: u8,
        mi_rows: i32,
        mi_cols: i32,
        prev_frame_dims: Option<(i32, i32)>,
    ) -> PbiMeta {
        PbiMeta {
            camera_frame_header_ready,
            output_all_layers,
            num_output_frames,
            num_workers,
            allocated_tiles,
            has_thread_data,
            has_tile_workers,
            has_tile_data,
            refresh_frame_flags,
            show_existing_frame,
            show_frame,
            seg_enabled,
            mi_rows,
            mi_cols,
            prev_frame_dims,
        }
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub(super) enum RefKind {
        Check,
        CopyToSd,
        CopyFromSd,
        BindExternal,
    }

    pub(super) const DECODER_C: &::core::ffi::CStr = c"upstream/aom/av1/decoder/decoder.c";

    pub(super) enum DecOp<'a> {
        WithPbi(&'a mut dyn FnMut(DecPbi<'_>)),
        AllocFc(bool),
        InitCreated,
        RemovePre,
        FreeWorkerTd(usize),
        EndTileWorker(usize),
        DeallocTileRowMt(usize),
        RemoveFinal(i32),
        PoolLock(bool),
        RefreshRef(usize),
        CurFrame {
            corrupt: bool,
            lock: bool,
            clear: bool,
        },
        StoreOut {
            slot: usize,
            replace: bool,
        },
        FinishFrameBuffers {
            clear_remapped: bool,
        },
        SetLastFrameSegMap {
            reuse_prev: bool,
        },
        ClearSetjmp,
        PrepRecv(bool),
        DecodeObus,
        SyncWorkers,
        RefOp(i32, RefKind),
        CopyNewToSd,
        ErrMsg(&'static ::core::ffi::CStr, bool),
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub(super) enum DecOut {
        Unit,
        Bool(bool),
        I32(i32),
        Err(aom_codec_err_t),
        RefCheck {
            found: bool,
            dims_equal: bool,
            border_equal: bool,
        },
    }

    pub(super) fn alloc_fc_err_msg(
        default_ctx: bool,
    ) -> (&'static ::core::ffi::CStr, &'static ::core::ffi::CStr, i32) {
        if default_ctx {
            (
                c"Failed to allocate cm->default_frame_context at %s:%d",
                c"Failed to allocate cm->default_frame_context",
                114,
            )
        } else {
            (
                c"Failed to allocate cm->fc at %s:%d",
                c"Failed to allocate cm->fc",
                111,
            )
        }
    }

    pub(super) fn assert_worker_idx(idx: usize, limit: i32, min_idx: usize) {
        assert!(idx >= min_idx && i64::try_from(idx).is_ok_and(|i| i < i64::from(limit)));
    }

    pub(super) fn init_created_pbi_fields(
        cm: &mut AV1_COMMON,
        seq: &mut SequenceHeader,
        pool: *mut BufferPool,
        free_mi: Option<unsafe extern "C-unwind" fn(*mut CommonModeInfoParams)>,
        setup_mi: Option<unsafe extern "C-unwind" fn(*mut CommonModeInfoParams)>,
        set_mb_mi: Option<
            unsafe extern "C-unwind" fn(*mut CommonModeInfoParams, i32, i32, BLOCK_SIZE),
        >,
    ) {
        cm.ref_frame_map = [::core::ptr::null_mut(); REF_FRAMES as usize];
        cm.current_frame.frame_number = 0;
        cm.buffer_pool = pool;
        seq.bit_depth = AOM_BITS_8;
        cm.mi_params.free_mi = free_mi;
        cm.mi_params.setup_mi = setup_mi;
        cm.mi_params.set_mb_mi = set_mb_mi;
    }

    pub(super) fn clear_remapped_ref_idx(cm: &mut AV1_COMMON) {
        for i in 0..INTER_REFS_PER_FRAME as usize {
            cm.remapped_ref_idx[i] = INVALID_IDX;
        }
    }

    pub(super) fn compute_dec_mb_mi(width: i32, height: i32) -> DecMbMiLayout {
        let aligned_width = (width + ((1 << 3) - 1)) & !((1 << 3) - 1);
        let aligned_height = (height + ((1 << 3) - 1)) & !((1 << 3) - 1);
        let mi_cols = aligned_width >> MI_SIZE_LOG2;
        let mi_rows = aligned_height >> MI_SIZE_LOG2;
        let mi_stride = calc_mi_size(mi_cols);
        let mb_cols = (mi_cols + (1 << 2 >> 1)) >> 2;
        let mb_rows = (mi_rows + (1 << 2 >> 1)) >> 2;
        let mbs = mb_rows * mb_cols;
        let mi_alloc_bsize = BLOCK_4X4;
        c_assert!(
            mi_size_wide[mi_alloc_bsize as usize] as i32
                == mi_size_high[mi_alloc_bsize as usize] as i32,
            c"mi_size_wide[mi_params->mi_alloc_bsize] == mi_size_high[mi_params->mi_alloc_bsize]",
            c"upstream/aom/av1/decoder/decoder.c",
            69,
            c"dec_set_mb_mi"
        );
        DecMbMiLayout {
            mi_cols,
            mi_rows,
            mi_stride,
            mb_cols,
            mb_rows,
            mbs,
            mi_alloc_bsize,
            mi_alloc_stride: mi_stride,
        }
    }

    #[inline]
    pub(super) fn apply_dec_mb_mi(mi_params: &mut CommonModeInfoParams, width: i32, height: i32) {
        let layout = compute_dec_mb_mi(width, height);
        mi_params.mi_cols = layout.mi_cols;
        mi_params.mi_rows = layout.mi_rows;
        mi_params.mi_stride = layout.mi_stride;
        mi_params.mb_cols = layout.mb_cols;
        mi_params.mb_rows = layout.mb_rows;
        mi_params.MBs = layout.mbs;
        mi_params.mi_alloc_bsize = layout.mi_alloc_bsize;
        mi_params.mi_alloc_stride = layout.mi_alloc_stride;
    }

    #[inline]
    pub(super) fn clear_mi_fields(mi_params: &mut CommonModeInfoParams) {
        mi_params.mi_alloc = ::core::ptr::null_mut();
        mi_params.mi_alloc_size = 0;
        mi_params.mi_grid_base = ::core::ptr::null_mut();
        mi_params.mi_grid_size = 0;
        mi_params.tx_type_map = ::core::ptr::null_mut();
    }

    #[inline]
    pub(super) fn dec_mi_grid_count(mi_stride: i32, mi_rows: i32) -> usize {
        if mi_stride <= 0 || mi_rows <= 0 {
            return 0;
        }
        i64::from(mi_stride)
            .checked_mul(i64::from(calc_mi_size(mi_rows)))
            .and_then(|n| usize::try_from(n).ok())
            .expect("mi_grid_count overflow")
    }

    #[inline]
    pub(super) fn decrement_ref_count(ref_count: &mut i32, has_raw_data: bool) -> bool {
        *ref_count -= 1;
        c_assert!(
            *ref_count >= 0,
            c"buf->ref_count >= 0",
            c"upstream/aom/av1/decoder/decoder.h",
            473,
            c"decrease_ref_count"
        );
        *ref_count == 0 && has_raw_data
    }

    #[inline]
    pub(super) fn clear_raw_frame_buffer(fb: &mut aom_codec_frame_buffer_t) {
        fb.data = ::core::ptr::null_mut();
        fb.size = 0;
        fb.priv_0 = ::core::ptr::null_mut();
    }

    pub(super) fn palette_planes_to_visit(
        is_inter: bool,
        num_planes: i32,
        is_chroma_ref: bool,
        palette_sizes: [u8; 2],
    ) -> ([i32; 2], usize) {
        let mut planes = [0i32; 2];
        let mut count = 0usize;
        if is_inter {
            return (planes, 0);
        }
        let max_plane = num_planes.min(2);
        for plane in 0..max_plane {
            let size = palette_sizes[plane as usize];
            if plane == 0 || is_chroma_ref {
                if size != 0 {
                    planes[count] = plane;
                    count += 1;
                }
            } else {
                c_assert!(
                    size == 0,
                    c"xd->mi[0]->palette_mode_info.palette_size[plane] == 0",
                    c"upstream/aom/av1/decoder/decoder.c",
                    252,
                    c"av1_visit_palette"
                );
            }
        }
        (planes, count)
    }

    #[inline]
    pub(super) const fn equal_plane_dimensions(a: PlaneDims, b: PlaneDims) -> bool {
        a.y_height == b.y_height
            && a.y_width == b.y_width
            && a.uv_height == b.uv_height
            && a.uv_width == b.uv_width
    }

    pub(super) fn refresh_frame_slots(mask: i32) -> ([usize; REF_FRAMES as usize], usize) {
        let mut slots = [0usize; REF_FRAMES as usize];
        let mut count = 0usize;
        for ref_index in 0..REF_FRAMES as usize {
            if (mask >> ref_index) & 1 != 0 {
                slots[count] = ref_index;
                count += 1;
            }
        }
        (slots, count)
    }

    pub(super) fn plan_output_frame_slot(
        output_all_layers: bool,
        num_output_frames: usize,
    ) -> OutputFrameSlot {
        if output_all_layers {
            if num_output_frames >= MAX_NUM_SPATIAL_LAYERS as usize {
                OutputFrameSlot::Overflow
            } else {
                OutputFrameSlot::Append(num_output_frames)
            }
        } else {
            c_assert!(
                num_output_frames == 0 || num_output_frames == 1,
                c"pbi->num_output_frames == 0 || pbi->num_output_frames == 1",
                c"upstream/aom/av1/decoder/decoder.c",
                404,
                c"update_frame_buffers"
            );
            if num_output_frames > 0 {
                OutputFrameSlot::ReplaceFirst
            } else {
                OutputFrameSlot::SetFirst
            }
        }
    }

    #[inline]
    pub(super) const fn should_reuse_prev_seg_map(
        show_existing_frame: i32,
        seg_enabled: u8,
        has_prev_frame: bool,
        mi_rows: i32,
        mi_cols: i32,
        prev_mi_rows: i32,
        prev_mi_cols: i32,
    ) -> bool {
        show_existing_frame == 0
            && seg_enabled != 0
            && has_prev_frame
            && mi_rows == prev_mi_rows
            && mi_cols == prev_mi_cols
    }

    #[inline]
    pub(super) const fn valid_output_frame_index(
        index: usize,
        num_output_frames: usize,
    ) -> Option<usize> {
        if index < num_output_frames {
            Some(index)
        } else {
            None
        }
    }

    #[inline]
    pub(super) const fn last_output_frame_index(num_output_frames: usize) -> Option<usize> {
        num_output_frames.checked_sub(1)
    }

    fn with_pbi<R>(op: &mut impl FnMut(DecOp<'_>) -> DecOut, f: impl FnOnce(DecPbi<'_>) -> R) -> R {
        let mut f = Some(f);
        let mut out = None;
        let mut cb = |p: DecPbi<'_>| {
            out = Some(f.take().expect("called once")(p));
        };
        op(DecOp::WithPbi(&mut cb));
        out.expect("WithPbi must invoke closure")
    }

    pub(super) fn decoder_create_body(mut op: impl FnMut(DecOp<'_>) -> DecOut) {
        op(DecOp::AllocFc(false));
        op(DecOp::AllocFc(true));
        av1_rtcd();
        aom_dsp_rtcd();
        aom_scale_rtcd();
        av1_init_intra_predictors();
        av1_init_wedge_masks();
        op(DecOp::InitCreated);
        av1_loop_restoration_precal();
    }

    pub(super) fn decoder_remove_body(mut op: impl FnMut(DecOp<'_>) -> DecOut) {
        let m = with_pbi(&mut op, |p| p.meta);
        op(DecOp::RemovePre);
        if m.has_thread_data && m.num_workers > 1 {
            for worker_idx in 1..m.num_workers as usize {
                op(DecOp::FreeWorkerTd(worker_idx));
            }
        }
        if m.has_tile_workers && m.num_workers > 0 {
            for i in 0..m.num_workers as usize {
                op(DecOp::EndTileWorker(i));
            }
        }
        if m.has_tile_data && m.allocated_tiles > 0 {
            for i in 0..m.allocated_tiles as usize {
                op(DecOp::DeallocTileRowMt(i));
            }
        }
        op(DecOp::RemoveFinal(m.num_workers));
    }

    pub(super) fn copy_reference_dec_body(
        idx: i32,
        mut op: impl FnMut(DecOp<'_>) -> DecOut,
    ) -> aom_codec_err_t {
        let DecOut::RefCheck {
            found, dims_equal, ..
        } = op(DecOp::RefOp(idx, RefKind::Check))
        else {
            unreachable!();
        };
        if !found {
            let DecOut::Err(code) = op(DecOp::ErrMsg(c"No reference frame", false)) else {
                unreachable!();
            };
            return code;
        }
        if !dims_equal {
            let DecOut::Err(code) = op(DecOp::ErrMsg(c"Incorrect buffer dimensions", false)) else {
                unreachable!();
            };
            return code;
        }
        op(DecOp::RefOp(idx, RefKind::CopyToSd));
        AOM_CODEC_OK
    }

    pub(super) fn set_reference_dec_body(
        idx: i32,
        use_external_ref: i32,
        setjmp_armed: bool,
        mut op: impl FnMut(DecOp<'_>) -> DecOut,
    ) -> aom_codec_err_t {
        c_assert!(
            setjmp_armed,
            c"cm->error->setjmp",
            c"upstream/aom/av1/decoder/decoder.c",
            299,
            c"av1_set_reference_dec"
        );
        let DecOut::RefCheck {
            found,
            dims_equal,
            border_equal,
        } = op(DecOp::RefOp(idx, RefKind::Check))
        else {
            unreachable!();
        };
        if !found {
            op(DecOp::ErrMsg(c"No reference frame", true));
        }
        if use_external_ref == 0 {
            if !dims_equal {
                op(DecOp::ErrMsg(c"Incorrect buffer dimensions", true));
            }
            op(DecOp::RefOp(idx, RefKind::CopyFromSd));
        } else {
            if !border_equal {
                op(DecOp::ErrMsg(c"Incorrect buffer dimensions", true));
            }
            op(DecOp::RefOp(idx, RefKind::BindExternal));
        }
        AOM_CODEC_OK
    }

    pub(super) fn copy_new_frame_dec_body(
        border_equal: bool,
        mut op: impl FnMut(DecOp<'_>) -> DecOut,
    ) -> aom_codec_err_t {
        if !border_equal {
            let DecOut::Err(code) = op(DecOp::ErrMsg(c"Incorrect buffer dimensions", false)) else {
                unreachable!();
            };
            return code;
        }
        op(DecOp::CopyNewToSd);
        AOM_CODEC_OK
    }

    fn update_frame_buffers_body(frame_decoded: i32, op: &mut impl FnMut(DecOp<'_>) -> DecOut) {
        let (cam_ready, refresh_flags, show_or_existing, output_all, num_out) = with_pbi(op, |p| {
            (
                p.meta.camera_frame_header_ready != 0,
                p.meta.refresh_frame_flags,
                p.meta.show_existing_frame != 0 || p.meta.show_frame != 0,
                p.meta.output_all_layers != 0,
                p.meta.num_output_frames,
            )
        });
        if frame_decoded != 0 {
            op(DecOp::PoolLock(true));
            if !cam_ready {
                let (slots, count) = refresh_frame_slots(refresh_flags);
                for &ref_index in &slots[..count] {
                    op(DecOp::RefreshRef(ref_index));
                }
            }
            if show_or_existing {
                match plan_output_frame_slot(output_all, num_out) {
                    OutputFrameSlot::Overflow => {
                        op(DecOp::CurFrame {
                            corrupt: true,
                            lock: false,
                            clear: false,
                        });
                        with_pbi(op, |p| *p.error_code = AOM_CODEC_UNSUP_BITSTREAM);
                    }
                    OutputFrameSlot::Append(slot) => {
                        op(DecOp::StoreOut {
                            slot,
                            replace: false,
                        });
                    }
                    OutputFrameSlot::ReplaceFirst => {
                        op(DecOp::StoreOut {
                            slot: 0,
                            replace: true,
                        });
                    }
                    OutputFrameSlot::SetFirst => {
                        op(DecOp::StoreOut {
                            slot: 0,
                            replace: false,
                        });
                    }
                }
            } else {
                op(DecOp::CurFrame {
                    corrupt: false,
                    lock: false,
                    clear: false,
                });
            }
            op(DecOp::PoolLock(false));
        } else {
            op(DecOp::PoolLock(true));
            op(DecOp::CurFrame {
                corrupt: false,
                lock: false,
                clear: false,
            });
            op(DecOp::PoolLock(false));
        }
        op(DecOp::FinishFrameBuffers {
            clear_remapped: !cam_ready,
        });
    }

    pub(super) fn receive_compressed_data_scoped(op: &mut impl FnMut(DecOp<'_>) -> DecOut) -> i32 {
        let DecOut::I32(frame_decoded) = op(DecOp::DecodeObus) else {
            unreachable!();
        };
        if frame_decoded < 0 {
            let code = with_pbi(op, |p| *p.error_code);
            c_assert!(
                code != AOM_CODEC_OK,
                c"pbi->error.error_code != AOM_CODEC_OK",
                c"upstream/aom/av1/decoder/decoder.c",
                483,
                c"av1_receive_compressed_data"
            );
            op(DecOp::CurFrame {
                corrupt: true,
                lock: true,
                clear: true,
            });
            op(DecOp::ClearSetjmp);
            return 1;
        }
        update_frame_buffers_body(frame_decoded, op);
        let (code, meta) = with_pbi(op, |p| {
            if frame_decoded != 0 {
                *p.decoding_first_frame = 0;
            }
            (*p.error_code, p.meta)
        });
        if code != AOM_CODEC_OK {
            op(DecOp::ClearSetjmp);
            return 1;
        }
        if meta.show_existing_frame == 0 && meta.seg_enabled != 0 {
            let (has_prev, pr, pc) = match meta.prev_frame_dims {
                Some((r, c)) => (true, r, c),
                None => (false, 0, 0),
            };
            let reuse_prev = should_reuse_prev_seg_map(
                meta.show_existing_frame,
                meta.seg_enabled,
                has_prev,
                meta.mi_rows,
                meta.mi_cols,
                pr,
                pc,
            );
            op(DecOp::SetLastFrameSegMap { reuse_prev });
        }
        op(DecOp::ClearSetjmp);
        0
    }

    pub(super) fn receive_compressed_data_on_jump(mut op: impl FnMut(DecOp<'_>) -> DecOut) -> i32 {
        op(DecOp::SyncWorkers);
        op(DecOp::ClearSetjmp);
        op(DecOp::CurFrame {
            corrupt: true,
            lock: true,
            clear: true,
        });
        -1
    }
}

struct DecState {
    pbi: *mut AV1Decoder,
    cm: *mut AV1_COMMON,
    pool: *mut BufferPool,
    sd: *mut YV12_BUFFER_CONFIG,
    new_frame: *mut YV12_BUFFER_CONFIG,
    size: usize,
    psource: *mut *const u8,
    pool_locked: bool,
}

impl DecState {
    const fn empty() -> Self {
        Self {
            pbi: ptr::null_mut(),
            cm: ptr::null_mut(),
            pool: ptr::null_mut(),
            sd: ptr::null_mut(),
            new_frame: ptr::null_mut(),
            size: 0,
            psource: ptr::null_mut(),
            pool_locked: false,
        }
    }

    const fn pbi(pbi: *mut AV1Decoder) -> Self {
        Self {
            pbi,
            ..Self::empty()
        }
    }

    const fn pbi_pool(pbi: *mut AV1Decoder, pool: *mut BufferPool) -> Self {
        Self {
            pbi,
            pool,
            ..Self::empty()
        }
    }

    const fn pbi_sd(pbi: *mut AV1Decoder, sd: *mut YV12_BUFFER_CONFIG) -> Self {
        Self {
            pbi,
            sd,
            ..Self::empty()
        }
    }

    const fn cm_sd(
        cm: *mut AV1_COMMON,
        new_frame: *mut YV12_BUFFER_CONFIG,
        sd: *mut YV12_BUFFER_CONFIG,
    ) -> Self {
        Self {
            cm,
            new_frame,
            sd,
            ..Self::empty()
        }
    }

    const fn receive(pbi: *mut AV1Decoder, size: usize, psource: *mut *const u8) -> Self {
        Self {
            pbi,
            size,
            psource,
            ..Self::empty()
        }
    }
}

// SAFETY: caller guarantees the populated pointers in `st` are valid and
// exclusively accessible for the active decoder entry point; every variant
// checks nullable pointers and array bounds before dereference. Only `WithPbi`
// borrows the whole decoder: no worker runs then, and the closure can't reach
// `st`.
unsafe fn dec_op(st: &mut DecState, op: core::DecOp<'_>) -> core::DecOut {
    use core::{DecOp as O, DecOut as R, DecPbi, RefKind as K};
    let p = st.pbi;
    let cm = if !st.cm.is_null() {
        st.cm
    } else if !p.is_null() {
        &raw mut (*p).common
    } else {
        ptr::null_mut()
    };
    match op {
        O::WithPbi(f) => {
            assert!(!p.is_null());
            let prev = (*cm).prev_frame.as_ref().map(|x| (x.mi_rows, x.mi_cols));
            f(DecPbi::new(&mut *p, prev));
            R::Unit
        }
        O::AllocFc(def) => {
            assert!(!cm.is_null() && !(*cm).error.is_null() && (*(*cm).error).setjmp != 0);
            let fc = aom_memalign(32, size_of::<FRAME_CONTEXT>()).cast::<FRAME_CONTEXT>();
            if fc.is_null() {
                let (dbg, rel, line) = core::alloc_fc_err_msg(def);
                if cfg!(debug_assertions) {
                    aom_internal_error(
                        (*cm).error,
                        AOM_CODEC_MEM_ERROR,
                        dbg.as_ptr(),
                        core::DECODER_C.as_ptr(),
                        line,
                    );
                } else {
                    aom_internal_error((*cm).error, AOM_CODEC_MEM_ERROR, rel.as_ptr());
                }
            }
            ptr::write_bytes(fc.cast::<u8>(), 0, size_of::<FRAME_CONTEXT>());
            if def {
                (*cm).default_frame_context = fc;
            } else {
                (*cm).fc = fc;
            }
            R::Unit
        }
        O::InitCreated => {
            assert!(!p.is_null());
            (
                (*p).need_resync,
                (*p).decoding_first_frame,
                (*p).error.setjmp,
            ) = (1, 1, 0);
            core::init_created_pbi_fields(
                &mut *(&raw mut (*p).common),
                &mut *(&raw mut (*p).seq_params),
                st.pool,
                Some(dec_free_mi),
                Some(dec_setup_mi),
                Some(dec_set_mb_mi),
            );
            av1_loop_filter_init(cm);
            av1_qm_init(&raw mut (*cm).quant_params, av1_num_planes(cm));
            ((*aom_get_worker_interface()).init).expect("non-null")(&raw mut (*p).lf_worker);
            (*p).lf_worker.thread_name = c"aom lf worker".as_ptr();
            R::Unit
        }
        O::RemovePre => {
            assert!(!p.is_null());
            aom_free_frame_buffer(&raw mut (*p).tile_list_outbuf);
            ((*aom_get_worker_interface()).end).expect("non-null")(&raw mut (*p).lf_worker);
            aom_free((*p).lf_worker.data1);
            (*p).lf_worker.data1 = ptr::null_mut();
            R::Unit
        }
        O::FreeWorkerTd(i) => {
            assert!(!p.is_null() && !(*p).thread_data.is_null());
            core::assert_worker_idx(i, (*p).num_workers, 1);
            let td = (*(*p).thread_data.add(i)).td;
            if !td.is_null() {
                av1_free_mc_tmp_buf(td);
                aom_free(td.cast());
                (*(*p).thread_data.add(i)).td = ptr::null_mut();
            }
            R::Unit
        }
        O::EndTileWorker(i) => {
            assert!(!p.is_null() && !(*p).tile_workers.is_null());
            core::assert_worker_idx(i, (*p).num_workers, 0);
            ((*aom_get_worker_interface()).end).expect("non-null")((*p).tile_workers.add(i));
            R::Unit
        }
        O::DeallocTileRowMt(i) => {
            assert!(!p.is_null() && !(*p).tile_data.is_null());
            core::assert_worker_idx(i, (*p).allocated_tiles, 0);
            av1_dec_row_mt_dealloc(&raw mut (*(*p).tile_data.add(i)).dec_row_mt_sync);
            R::Unit
        }
        O::RemoveFinal(nw) => {
            assert!(!p.is_null());
            if !(*p).row_mt_mutex_.is_null() {
                crate::platform::sync_op(crate::platform::SyncOp::MutexDestroy((*p).row_mt_mutex_));
                aom_free((*p).row_mt_mutex_.cast());
            }
            if !(*p).row_mt_cond_.is_null() {
                crate::platform::sync_op(crate::platform::SyncOp::CondDestroy((*p).row_mt_cond_));
                aom_free((*p).row_mt_cond_.cast());
            }
            for ptr in [
                (*p).thread_data.cast(),
                (*p).dcb.xd.seg_mask.cast(),
                (*p).tile_data.cast(),
                (*p).tile_workers.cast(),
            ] {
                aom_free(ptr);
            }
            if nw > 0 {
                av1_loop_filter_dealloc(&raw mut (*p).lf_row_sync);
                av1_loop_restoration_dealloc(&raw mut (*p).lr_row_sync);
                av1_dealloc_dec_jobs(&raw mut (*p).tile_mt_info);
            }
            av1_dec_free_cb_buf(p);
            av1_free_mc_tmp_buf(&raw mut (*p).td);
            aom_img_metadata_array_free((*p).metadata);
            av1_remove_common(cm);
            aom_free(p.cast());
            (st.pbi, st.cm) = (ptr::null_mut(), ptr::null_mut());
            R::Unit
        }
        O::PoolLock(lock) => {
            assert!(
                !cm.is_null() && !(*cm).buffer_pool.is_null(),
                "buffer_pool must be non-null"
            );
            if lock {
                assert!(!st.pool_locked, "pool must not already be locked");
                lock_buffer_pool((*cm).buffer_pool);
                st.pool_locked = true;
            } else {
                assert!(st.pool_locked, "pool must be locked");
                unlock_buffer_pool((*cm).buffer_pool);
                st.pool_locked = false;
            }
            R::Unit
        }
        O::RefreshRef(i) => {
            assert!(!cm.is_null() && i < REF_FRAMES as usize && !(*cm).cur_frame.is_null());
            decrease_ref_count((*cm).ref_frame_map[i], (*cm).buffer_pool);
            (*cm).ref_frame_map[i] = (*cm).cur_frame;
            (*(*cm).cur_frame).ref_count += 1;
            R::Unit
        }
        O::CurFrame {
            corrupt,
            lock,
            clear,
        } => {
            assert!(!cm.is_null());
            if !clear || !(*cm).cur_frame.is_null() {
                if corrupt {
                    (*(*cm).cur_frame.as_mut().expect("cf")).buf.corrupted = 1;
                }
                if lock {
                    assert!(!(*cm).buffer_pool.is_null(), "buffer_pool must be non-null");
                    assert!(!st.pool_locked, "pool must not already be locked");
                    lock_buffer_pool((*cm).buffer_pool);
                }
                decrease_ref_count((*cm).cur_frame, (*cm).buffer_pool);
                if lock {
                    unlock_buffer_pool((*cm).buffer_pool);
                }
                if clear {
                    (*cm).cur_frame = ptr::null_mut();
                }
            }
            R::Unit
        }
        O::StoreOut { slot, replace } => {
            assert!(!p.is_null() && slot < MAX_NUM_SPATIAL_LAYERS as usize);
            if replace {
                decrease_ref_count((*p).output_frames[slot], (*cm).buffer_pool);
            }
            ((*p).output_frames[slot], (*p).num_output_frames) = ((*cm).cur_frame, slot + 1);
            R::Unit
        }
        O::FinishFrameBuffers { clear_remapped } => {
            assert!(!cm.is_null());
            (*cm).cur_frame = ptr::null_mut();
            if clear_remapped {
                core::clear_remapped_ref_idx(&mut *cm);
            }
            R::Unit
        }
        O::SetLastFrameSegMap { reuse_prev } => {
            assert!(!cm.is_null());
            (*cm).last_frame_seg_map = if reuse_prev {
                (*cm)
                    .prev_frame
                    .as_ref()
                    .map_or(ptr::null_mut(), |x| x.seg_map)
            } else {
                ptr::null_mut()
            };
            R::Unit
        }
        O::ClearSetjmp => {
            assert!(!p.is_null());
            (*p).error.setjmp = 0;
            R::Unit
        }
        O::PrepRecv(empty) => {
            assert!(!p.is_null());
            ((*p).error.error_code, (*p).error.has_detail) = (AOM_CODEC_OK, 0);
            if empty {
                if let Some(r) = get_ref_frame_buf(cm, LAST_FRAME as MV_REFERENCE_FRAME).as_mut() {
                    r.buf.corrupted = 1;
                }
            }
            let ok = !assign_cur_frame_new_fb(cm).is_null();
            if !ok {
                (*p).error.error_code = AOM_CODEC_MEM_ERROR;
            }
            R::Bool(ok)
        }
        O::DecodeObus => {
            assert!(!p.is_null() && !st.psource.is_null());
            let src = *st.psource;
            (*p).error.setjmp = 1;
            R::I32(aom_decode_frame_from_obus(
                p,
                src,
                src.add(st.size),
                st.psource,
            ))
        }
        O::SyncWorkers => {
            assert!(!p.is_null());
            let sync = ((*aom_get_worker_interface()).sync).expect("non-null");
            sync(&raw mut (*p).lf_worker);
            if !(*p).tile_workers.is_null() && (*p).num_workers > 0 {
                for i in 0..(*p).num_workers as usize {
                    sync((*p).tile_workers.add(i));
                }
            }
            R::Unit
        }
        O::RefOp(idx, kind) => {
            assert!(!cm.is_null() && !st.sd.is_null());
            let r = get_ref_frame(cm, idx);
            let dims = |b: *const YV12_BUFFER_CONFIG| core::PlaneDims {
                y_width: (*b).c2rust_unnamed.c2rust_unnamed.y_width,
                y_height: (*b).c2rust_unnamed_0.c2rust_unnamed.y_height,
                uv_width: (*b).c2rust_unnamed.c2rust_unnamed.uv_width,
                uv_height: (*b).c2rust_unnamed_0.c2rust_unnamed.uv_height,
            };
            match kind {
                K::Check => R::RefCheck {
                    found: !r.is_null(),
                    dims_equal: !r.is_null() && core::equal_plane_dimensions(dims(r), dims(st.sd)),
                    border_equal: !r.is_null() && equal_dimensions_and_border(r, st.sd) != 0,
                },
                K::CopyToSd | K::CopyFromSd => {
                    assert!(!r.is_null());
                    let (s, d) = if kind == K::CopyToSd {
                        (r, st.sd)
                    } else {
                        (st.sd, r)
                    };
                    aom_yv12_copy_frame_c(s, d, av1_num_planes(cm));
                    R::Unit
                }
                K::BindExternal => {
                    assert!(!r.is_null());
                    let b = (*r).c2rust_unnamed_4.c2rust_unnamed;
                    (*r).store_buf_adr = [b.y_buffer, b.u_buffer, b.v_buffer];
                    (*r).c2rust_unnamed_4.c2rust_unnamed = (*st.sd).c2rust_unnamed_4.c2rust_unnamed;
                    (*r).use_external_reference_buffers = 1;
                    R::Unit
                }
            }
        }
        O::CopyNewToSd => {
            assert!(!cm.is_null() && !st.new_frame.is_null() && !st.sd.is_null());
            aom_yv12_copy_frame_c(st.new_frame, st.sd, av1_num_planes(cm));
            R::Unit
        }
        O::ErrMsg(msg, raise) => {
            let err = if !p.is_null() {
                &raw mut (*p).error
            } else {
                assert!(!cm.is_null());
                (*cm).error
            };
            if raise {
                aom_internal_error(err, AOM_CODEC_ERROR, msg.as_ptr());
                R::Unit
            } else {
                aom_set_error(err, AOM_CODEC_ERROR, msg.as_ptr());
                R::Err((*err).error_code)
            }
        }
    }
}

// SAFETY: caller guarantees `buf` is null or points to a live `RefCntBuffer`
// under `pool`'s buffer-pool lock, and when `buf->ref_count` reaches 0 with a
// non-null `raw_frame_buffer.data`, `pool->release_fb_cb` is valid to invoke
// with `pool->cb_priv`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn decrease_ref_count(
    buf: *mut RefCntBuffer,
    pool: *mut BufferPool,
) {
    if let Some(b) = buf.as_mut() {
        if core::decrement_ref_count(&mut b.ref_count, !b.raw_frame_buffer.data.is_null()) {
            ((*pool).release_fb_cb).expect("non-null")(
                (*pool).cb_priv,
                &raw mut b.raw_frame_buffer,
            );
            core::clear_raw_frame_buffer(&mut b.raw_frame_buffer);
        }
    }
}

// SAFETY: caller guarantees `mi_params` points to a valid `CommonModeInfoParams`.
unsafe extern "C-unwind" fn dec_set_mb_mi(
    mi_params: *mut CommonModeInfoParams,
    width: i32,
    height: i32,
    _min_partition_size: BLOCK_SIZE,
) {
    core::apply_dec_mb_mi(&mut *mi_params, width, height);
}

// SAFETY: caller guarantees `mi_params` points to a valid `CommonModeInfoParams`
// whose `mi_grid_base` buffer has room for `mi_stride * calc_mi_size(mi_rows)`
// pointers.
unsafe extern "C-unwind" fn dec_setup_mi(mi_params: *mut CommonModeInfoParams) {
    let n = core::dec_mi_grid_count((*mi_params).mi_stride, (*mi_params).mi_rows);
    if n > 0 && !(*mi_params).mi_grid_base.is_null() {
        ptr::write_bytes((*mi_params).mi_grid_base, 0, n);
    }
}

// SAFETY: caller guarantees `mi_params` points to a valid `CommonModeInfoParams`
// whose `mi_alloc`, `mi_grid_base`, and `tx_type_map` pointers are null or
// owned `aom_memalign`/`aom_malloc`/`aom_calloc` allocations.
unsafe extern "C-unwind" fn dec_free_mi(mi_params: *mut CommonModeInfoParams) {
    aom_free((*mi_params).mi_alloc.cast());
    aom_free((*mi_params).mi_grid_base.cast());
    aom_free((*mi_params).tx_type_map.cast());
    core::clear_mi_fields(&mut *mi_params);
}

// SAFETY: caller guarantees `pool` is null or points to a live `BufferPool`
// that outlives the returned `AV1Decoder`.
pub unsafe extern "C-unwind" fn av1_decoder_create(pool: *mut BufferPool) -> *mut AV1Decoder {
    let pbi = aom_memalign(32, size_of::<AV1Decoder>()).cast::<AV1Decoder>();
    if pbi.is_null() {
        return ptr::null_mut();
    }
    ptr::write_bytes(pbi.cast::<u8>(), 0, size_of::<AV1Decoder>());
    (*pbi).common.seq_params = &raw mut (*pbi).seq_params;
    (*pbi).common.error = &raw mut (*pbi).error;
    let mut st = DecState::pbi_pool(pbi, pool);
    if crate::jump::scope((&raw mut (*pbi).error.jmp).cast(), || {
        (*pbi).error.setjmp = 1;
        core::decoder_create_body(|op| dec_op(&mut st, op));
    })
    .is_some()
    {
        pbi
    } else {
        (*pbi).error.setjmp = 0;
        av1_decoder_remove(pbi);
        ptr::null_mut()
    }
}

// SAFETY: caller guarantees `tile_mt_info` is null or points to a valid
// `AV1DecTileMTData` whose `job_mutex` and `job_queue` are owned allocations
// with no workers still using them.
pub unsafe extern "C-unwind" fn av1_dealloc_dec_jobs(tile_mt_info: *mut AV1DecTileMTData) {
    if !tile_mt_info.is_null() {
        if !(*tile_mt_info).job_mutex.is_null() {
            crate::platform::sync_op(crate::platform::SyncOp::MutexDestroy(
                (*tile_mt_info).job_mutex,
            ));
            aom_free((*tile_mt_info).job_mutex.cast());
        }
        aom_free((*tile_mt_info).job_queue.cast());
        ptr::write_bytes(tile_mt_info.cast::<u8>(), 0, size_of::<AV1DecTileMTData>());
    }
}

// SAFETY: caller guarantees `pbi` points to a valid `AV1Decoder` whose
// `cb_buffer_base` is null or an owned `aom_memalign`/`aom_malloc` allocation.
pub unsafe extern "C-unwind" fn av1_dec_free_cb_buf(pbi: *mut AV1Decoder) {
    aom_free((*pbi).cb_buffer_base.cast());
    (*pbi).cb_buffer_base = ptr::null_mut();
    (*pbi).cb_buffer_alloc_size = 0;
}

// SAFETY: caller guarantees `pbi` is null or an exclusively owned `AV1Decoder`
// allocated by `av1_decoder_create`, with all external references finished.
pub unsafe extern "C-unwind" fn av1_decoder_remove(pbi: *mut AV1Decoder) {
    if !pbi.is_null() {
        let mut st = DecState::pbi(pbi);
        core::decoder_remove_body(|op| dec_op(&mut st, op));
    }
}

// SAFETY: caller guarantees `pbi`, `xd`, and `r` are valid, `(*xd).mi` points
// to a valid `MB_MODE_INFO` pointer, and `visit` is non-null whenever a plane
// has a non-zero palette size.
pub unsafe extern "C-unwind" fn av1_visit_palette(
    pbi: *mut AV1Decoder,
    xd: *mut MACROBLOCKD,
    r: *mut aom_reader,
    visit: palette_visitor_fn_t,
) {
    let mbmi = *(*xd).mi;
    let (planes, count) = core::palette_planes_to_visit(
        is_inter_block(mbmi) != 0,
        av1_num_planes(&raw mut (*pbi).common),
        (*xd).is_chroma_ref,
        (*mbmi).palette_mode_info.palette_size,
    );
    for &plane in &planes[..count] {
        visit.expect("non-null")(xd, plane, r);
    }
}

// SAFETY: caller guarantees `pbi` is a valid `AV1Decoder` and `sd` points to a
// valid destination `YV12_BUFFER_CONFIG` whose planes match `idx`'s reference
// buffer when dimensions match.
pub unsafe extern "C-unwind" fn av1_copy_reference_dec(
    pbi: *mut AV1Decoder,
    idx: i32,
    sd: *mut YV12_BUFFER_CONFIG,
) -> aom_codec_err_t {
    let mut st = DecState::pbi_sd(pbi, sd);
    core::copy_reference_dec_body(idx, |op| dec_op(&mut st, op))
}

// SAFETY: caller guarantees `cm` is a valid `AV1_COMMON` with `(*(*cm).error).setjmp != 0`,
// and `sd` points to a valid `YV12_BUFFER_CONFIG` (which must outlive the reference
// when `use_external_ref != 0`).
pub unsafe extern "C-unwind" fn av1_set_reference_dec(
    cm: *mut AV1_COMMON,
    idx: i32,
    use_external_ref: i32,
    sd: *mut YV12_BUFFER_CONFIG,
) -> aom_codec_err_t {
    let mut st = DecState::cm_sd(cm, ptr::null_mut(), sd);
    core::set_reference_dec_body(idx, use_external_ref, (*(*cm).error).setjmp != 0, |op| {
        dec_op(&mut st, op)
    })
}

// SAFETY: caller guarantees `cm`, `new_frame`, and `sd` point to valid
// `AV1_COMMON` and `YV12_BUFFER_CONFIG` instances.
pub unsafe extern "C-unwind" fn av1_copy_new_frame_dec(
    cm: *mut AV1_COMMON,
    new_frame: *mut YV12_BUFFER_CONFIG,
    sd: *mut YV12_BUFFER_CONFIG,
) -> aom_codec_err_t {
    let mut st = DecState::cm_sd(cm, new_frame, sd);
    core::copy_new_frame_dec_body(equal_dimensions_and_border(new_frame, sd) != 0, |op| {
        dec_op(&mut st, op)
    })
}

// SAFETY: caller guarantees `pbi` is an initialized `AV1Decoder`, `psource` is
// valid for read/write, and when `size > 0`, `*psource` points to at least
// `size` readable bytes.
pub unsafe extern "C-unwind" fn av1_receive_compressed_data(
    pbi: *mut AV1Decoder,
    size: usize,
    psource: *mut *const u8,
) -> i32 {
    let mut st = DecState::receive(pbi, size, psource);
    if dec_op(&mut st, core::DecOp::PrepRecv(size == 0)) != core::DecOut::Bool(true) {
        return 1;
    }
    crate::jump::scope((&raw mut (*pbi).error.jmp).cast(), || {
        core::receive_compressed_data_scoped(&mut |op| dec_op(&mut st, op))
    })
    .unwrap_or_else(|| core::receive_compressed_data_on_jump(|op| dec_op(&mut st, op)))
}

// SAFETY: caller guarantees `pbi` is an initialized `AV1Decoder` whose
// `output_frames[..num_output_frames]` are valid `RefCntBuffer` pointers, and
// `sd` and `grain_params` are valid for writes.
pub unsafe extern "C-unwind" fn av1_get_raw_frame(
    pbi: *mut AV1Decoder,
    index: usize,
    sd: *mut *mut YV12_BUFFER_CONFIG,
    grain_params: *mut *mut aom_film_grain_t,
) -> i32 {
    let Some(slot) = core::valid_output_frame_index(index, (*pbi).num_output_frames) else {
        return -1;
    };
    let frame = (*pbi).output_frames[slot];
    *sd = &raw mut (*frame).buf;
    *grain_params = &raw mut (*frame).film_grain_params;
    0
}

// SAFETY: caller guarantees `pbi` is an initialized `AV1Decoder` whose
// `output_frames[..num_output_frames]` are valid `RefCntBuffer` pointers, and
// `frame` is valid for writes.
pub unsafe extern "C-unwind" fn av1_get_frame_to_show(
    pbi: *mut AV1Decoder,
    frame: *mut YV12_BUFFER_CONFIG,
) -> i32 {
    let Some(slot) = core::last_output_frame_index((*pbi).num_output_frames) else {
        return -1;
    };
    *frame = (*(*pbi).output_frames[slot]).buf;
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dec_mb_mi_and_output_frame_slot_logic() {
        let layout = core::compute_dec_mb_mi(17, 9);
        assert_eq!(layout.mi_cols, 6);
        assert_eq!(layout.mi_rows, 4);
        assert_eq!(layout.mb_cols, 2);
        assert_eq!(layout.mb_rows, 1);
        assert_eq!(layout.mbs, 2);
        assert_eq!(layout.mi_alloc_bsize, BLOCK_4X4);
        assert_eq!(layout.mi_alloc_stride, layout.mi_stride);
        assert!(core::dec_mi_grid_count(layout.mi_stride, layout.mi_rows) > 0);

        assert_eq!(
            core::plan_output_frame_slot(false, 0),
            core::OutputFrameSlot::SetFirst
        );
        assert_eq!(
            core::plan_output_frame_slot(false, 1),
            core::OutputFrameSlot::ReplaceFirst
        );
        assert_eq!(
            core::plan_output_frame_slot(true, 0),
            core::OutputFrameSlot::Append(0)
        );
        assert_eq!(
            core::plan_output_frame_slot(true, MAX_NUM_SPATIAL_LAYERS as usize),
            core::OutputFrameSlot::Overflow
        );
        assert_eq!(core::valid_output_frame_index(0, 0), None);
        assert_eq!(core::valid_output_frame_index(1, 2), Some(1));
        assert_eq!(core::last_output_frame_index(0), None);
        assert_eq!(core::last_output_frame_index(3), Some(2));
    }

    #[test]
    fn refresh_slots_palette_and_seg_map_helpers() {
        let (slots, count) = core::refresh_frame_slots(0b1010_0101);
        assert_eq!(&slots[..count], &[0, 2, 5, 7]);
        let (_, empty_count) = core::refresh_frame_slots(0);
        assert_eq!(empty_count, 0);

        let (planes, pcount) = core::palette_planes_to_visit(false, 3, true, [4, 2]);
        assert_eq!(&planes[..pcount], &[0, 1]);
        let (planes_mono, pcount_mono) = core::palette_planes_to_visit(false, 1, false, [4, 0]);
        assert_eq!(&planes_mono[..pcount_mono], &[0]);
        let (_, pcount_inter) = core::palette_planes_to_visit(true, 3, true, [4, 2]);
        assert_eq!(pcount_inter, 0);

        assert!(core::should_reuse_prev_seg_map(0, 1, true, 16, 16, 16, 16));
        assert!(!core::should_reuse_prev_seg_map(1, 1, true, 16, 16, 16, 16));
        assert!(!core::should_reuse_prev_seg_map(0, 1, true, 16, 16, 16, 32));
        assert!(!core::should_reuse_prev_seg_map(
            0, 1, false, 16, 16, 16, 16
        ));

        let a = core::PlaneDims {
            y_width: 64,
            y_height: 48,
            uv_width: 32,
            uv_height: 24,
        };
        let b = core::PlaneDims { y_width: 32, ..a };
        assert!(core::equal_plane_dimensions(a, a));
        assert!(!core::equal_plane_dimensions(a, b));
    }

    #[test]
    fn ref_count_decrement_and_clear_under_miri() {
        unsafe extern "C-unwind" fn release_cb(
            priv_0: *mut c_void,
            fb: *mut aom_codec_frame_buffer_t,
        ) -> i32 {
            assert!(!(*fb).data.is_null());
            let released = priv_0.cast::<usize>();
            *released += 1;
            0
        }

        // SAFETY: `RefCntBuffer` and `BufferPool` are plain C structs valid zeroed.
        let mut buf: RefCntBuffer = unsafe { ::core::mem::zeroed() };
        let mut pool: BufferPool = unsafe { ::core::mem::zeroed() };
        let mut released: usize = 0;
        let mut byte = 0u8;
        buf.ref_count = 2;
        buf.raw_frame_buffer.data = &raw mut byte;
        buf.raw_frame_buffer.size = 1;
        pool.release_fb_cb = Some(release_cb);
        pool.cb_priv = (&raw mut released).cast::<c_void>();

        // SAFETY: `buf` and `pool` are valid local structs.
        unsafe {
            decrease_ref_count(&raw mut buf, &raw mut pool);
            assert_eq!(buf.ref_count, 1);
            assert!(!buf.raw_frame_buffer.data.is_null());
            decrease_ref_count(&raw mut buf, &raw mut pool);
            assert_eq!(buf.ref_count, 0);
            assert!(buf.raw_frame_buffer.data.is_null());
            assert_eq!(buf.raw_frame_buffer.size, 0);
            assert_eq!(released, 1);
            decrease_ref_count(ptr::null_mut(), &raw mut pool);
        }
    }

    fn boxed_zeroed<T>() -> Box<T> {
        let layout = ::std::alloc::Layout::new::<T>();
        // SAFETY: `T` is a plain C struct valid when all-zero; `layout` is non-zero sized.
        unsafe {
            let ptr = ::std::alloc::alloc_zeroed(layout).cast::<T>();
            assert!(!ptr.is_null());
            Box::from_raw(ptr)
        }
    }

    #[test]
    #[should_panic]
    fn dec_op_rejects_out_of_bounds_ref_slot() {
        let mut pbi: Box<AV1Decoder> = boxed_zeroed();
        let mut st = DecState {
            pbi: &raw mut *pbi,
            ..DecState::empty()
        };
        // SAFETY: `st.pbi` is valid; `REF_FRAMES` is out of bounds and must panic before indexing.
        unsafe {
            let _ = dec_op(&mut st, core::DecOp::RefreshRef(REF_FRAMES as usize));
        }
    }

    #[test]
    #[should_panic]
    fn dec_op_rejects_out_of_bounds_output_slot() {
        let mut pbi: Box<AV1Decoder> = boxed_zeroed();
        let mut st = DecState {
            pbi: &raw mut *pbi,
            ..DecState::empty()
        };
        // SAFETY: `st.pbi` is valid; `MAX_NUM_SPATIAL_LAYERS` is out of bounds and must panic.
        unsafe {
            let _ = dec_op(
                &mut st,
                core::DecOp::StoreOut {
                    slot: MAX_NUM_SPATIAL_LAYERS as usize,
                    replace: false,
                },
            );
        }
    }

    #[test]
    fn dec_mi_grid_count_handles_nonpositive_inputs() {
        assert_eq!(core::dec_mi_grid_count(0, 16), 0);
        assert_eq!(core::dec_mi_grid_count(16, 0), 0);
        assert_eq!(core::dec_mi_grid_count(-4, 16), 0);
    }

    #[test]
    #[should_panic]
    fn dec_worker_idx_rejects_usize_max_under_overflow_checks_off() {
        core::assert_worker_idx(usize::MAX, i32::MAX, 0);
    }

    #[test]
    #[should_panic]
    fn dec_worker_idx_rejects_zero_when_min_is_one() {
        core::assert_worker_idx(0, 4, 1);
    }

    #[test]
    #[should_panic]
    fn dec_op_rejects_double_remove_final() {
        let pbi = aom_memalign(32, size_of::<AV1Decoder>()).cast::<AV1Decoder>();
        assert!(!pbi.is_null());
        let mut st = DecState::pbi(pbi);
        // SAFETY: `pbi` is a freshly allocated 32-byte-aligned zeroed
        // `AV1Decoder` owned by `st`; the first `RemoveFinal(0)` frees it and
        // clears `st.pbi` to null so the second call must panic instead of
        // double-freeing.
        unsafe {
            ptr::write_bytes(pbi.cast::<u8>(), 0, size_of::<AV1Decoder>());
            let _ = dec_op(&mut st, core::DecOp::RemoveFinal(0));
            assert!(st.pbi.is_null());
            let _ = dec_op(&mut st, core::DecOp::RemoveFinal(0));
        }
    }

    #[test]
    #[should_panic(expected = "buffer_pool must be non-null")]
    fn dec_op_rejects_pool_lock_with_null_buffer_pool() {
        let mut pbi: Box<AV1Decoder> = boxed_zeroed();
        let mut st = DecState::pbi(&raw mut *pbi);
        // SAFETY: `pbi` is valid; `common.buffer_pool` is null and must panic before locking.
        unsafe {
            let _ = dec_op(&mut st, core::DecOp::PoolLock(true));
        }
    }

    #[test]
    #[should_panic(expected = "pool must be locked")]
    fn dec_op_rejects_pool_unlock_without_lock() {
        struct MutexGuard(*mut BufferPool, bool);
        impl Drop for MutexGuard {
            fn drop(&mut self) {
                // SAFETY: `self.0` points to the live test `pool` initialized with `MutexInit`.
                unsafe {
                    if self.1 {
                        unlock_buffer_pool(self.0);
                    }
                    crate::platform::sync_op(crate::platform::SyncOp::MutexDestroy(
                        &raw mut (*self.0).pool_mutex,
                    ));
                }
            }
        }
        let mut pool: Box<BufferPool> = boxed_zeroed();
        let pool_ptr = &raw mut *pool;
        // SAFETY: `pool_ptr` is exclusively owned and live for the test.
        unsafe {
            assert_eq!(
                crate::platform::sync_op(crate::platform::SyncOp::MutexInit(
                    &raw mut (*pool_ptr).pool_mutex,
                    ptr::null::<crate::platform::pthread_mutexattr_t>(),
                )),
                0
            );
        }
        let _guard = MutexGuard(pool_ptr, false);
        let mut pbi: Box<AV1Decoder> = boxed_zeroed();
        pbi.common.buffer_pool = pool_ptr;
        let mut st = DecState::pbi(&raw mut *pbi);
        // SAFETY: `pbi` and `pool` are valid; unlocking without locking must panic.
        unsafe {
            let _ = dec_op(&mut st, core::DecOp::PoolLock(false));
        }
    }

    #[test]
    #[should_panic(expected = "pool must not already be locked")]
    fn dec_op_rejects_double_pool_lock() {
        struct MutexGuard(*mut BufferPool, bool);
        impl Drop for MutexGuard {
            fn drop(&mut self) {
                // SAFETY: `self.0` points to the live test `pool` initialized with `MutexInit`.
                unsafe {
                    if self.1 {
                        unlock_buffer_pool(self.0);
                    }
                    crate::platform::sync_op(crate::platform::SyncOp::MutexDestroy(
                        &raw mut (*self.0).pool_mutex,
                    ));
                }
            }
        }
        let mut pool: Box<BufferPool> = boxed_zeroed();
        let pool_ptr = &raw mut *pool;
        // SAFETY: `pool_ptr` is exclusively owned and live for the test.
        unsafe {
            assert_eq!(
                crate::platform::sync_op(crate::platform::SyncOp::MutexInit(
                    &raw mut (*pool_ptr).pool_mutex,
                    ptr::null::<crate::platform::pthread_mutexattr_t>(),
                )),
                0
            );
        }
        let mut guard = MutexGuard(pool_ptr, false);
        let mut pbi: Box<AV1Decoder> = boxed_zeroed();
        pbi.common.buffer_pool = pool_ptr;
        let mut st = DecState::pbi(&raw mut *pbi);
        // SAFETY: `pbi` and `pool` are valid; second `PoolLock(true)` must panic before re-locking.
        unsafe {
            let _ = dec_op(&mut st, core::DecOp::PoolLock(true));
            guard.1 = true;
            let _ = dec_op(&mut st, core::DecOp::PoolLock(true));
        }
    }
}
