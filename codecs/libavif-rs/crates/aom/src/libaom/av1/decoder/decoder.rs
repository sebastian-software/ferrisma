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
    assign_cur_frame_new_fb, get_ref_frame, get_ref_frame_buf, lock_buffer_pool,
    num_planes_from_seq, unlock_buffer_pool,
};
use crate::av1::common::av1_loopfilter::av1_loop_filter_init;
use crate::av1::common::blockd::mbmi_is_inter;
use crate::av1::common::quant_common::qm_init;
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

    pub(super) fn with_dec_pbi<R>(
        p: &mut AV1Decoder,
        f: impl FnOnce(DecPbi<'_>) -> R,
        prev: Option<(i32, i32)>,
    ) -> R {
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
            prev,
        );
        f(DecPbi {
            error_code: &mut p.error.error_code,
            decoding_first_frame: &mut p.decoding_first_frame,
            meta,
        })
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

mod env {
    use super::*;

    pub(super) struct DecState {
        pub(super) pbi: *mut AV1Decoder,
        cm: *mut AV1_COMMON,
        pool: *mut BufferPool,
        sd: *mut YV12_BUFFER_CONFIG,
        new_frame: *mut YV12_BUFFER_CONFIG,
        size: usize,
        psource: *mut *const u8,
        pool_locked: bool,
    }

    impl DecState {
        pub(super) const fn empty() -> Self {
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

        #[cfg(test)]
        pub(super) const fn pbi(pbi: *mut AV1Decoder) -> Self {
            Self {
                pbi,
                ..Self::empty()
            }
        }

        fn cm_ptr(&self) -> *mut AV1_COMMON {
            if !self.cm.is_null() {
                self.cm
            } else if !self.pbi.is_null() {
                self.pbi
                    .wrapping_byte_add(::core::mem::offset_of!(AV1Decoder, common))
                    .cast()
            } else {
                ptr::null_mut()
            }
        }

        fn call(&mut self, call: RawDec<'_>) -> RawDecOut {
            use RawDec as C;
            use RawDecOut as O;
            let (p, cm) = (self.pbi, self.cm_ptr());
            let wi = aom_get_worker_interface();
            const CM_FN: [unsafe extern "C-unwind" fn(*mut AV1_COMMON); 2] =
                [av1_loop_filter_init, av1_remove_common];
            const POOL_FN: [unsafe extern "C-unwind" fn(*mut BufferPool); 2] =
                [unlock_buffer_pool, lock_buffer_pool];
            let (fc_alloc, err_args) = match &call {
                C::AllocFc(def) => {
                    let fc = aom_memalign(32, size_of::<FRAME_CONTEXT>()).cast::<FRAME_CONTEXT>();
                    let (dbg, rel, line) = super::core::alloc_fc_err_msg(*def);
                    (Some((fc, dbg.as_ptr(), rel.as_ptr(), line)), None)
                }
                C::Err(raise, msg) => (None, Some((*raise, msg.as_ptr()))),
                _ => (None, None),
            };
            let dec_c = super::core::DECODER_C.as_ptr();
            // SAFETY: `DecState` is only constructed inside `unsafe extern` entry points
            // with valid exclusively accessible decoder pointers; bounds, non-null, and
            // `pool_locked` invariants are validated by `DecState::op` before calling
            // this method, and `common.seq_params`/`common.error` are re-derived after
            // every `&mut AV1Decoder` borrow.
            unsafe {
                match call {
                    C::WithPbi(f) => {
                        let prev = (*cm).prev_frame.as_ref().map(|x| (x.mi_rows, x.mi_cols));
                        f(&mut *p, prev);
                        ((*p).common.seq_params, (*p).common.error) = (&raw mut (*p).seq_params, &raw mut (*p).error);
                        O::Unit
                    }
                    C::AllocFc(def) => {
                        let (fc, dbg, rel, line) = fc_alloc.unwrap();
                        if fc.is_null() {
                            if cfg!(debug_assertions) { aom_internal_error((*cm).error, AOM_CODEC_MEM_ERROR, dbg, dec_c, line); }
                            else { aom_internal_error((*cm).error, AOM_CODEC_MEM_ERROR, rel); }
                        }
                        ptr::write_bytes(fc.cast::<u8>(), 0, size_of::<FRAME_CONTEXT>());
                        if def { (*cm).default_frame_context = fc; } else { (*cm).fc = fc; }
                        O::Unit
                    }
                    C::CmStep(k) => { CM_FN[k as usize](cm); O::Unit }
                    C::PbiStep(k) => {
                        match k {
                            0 => { aom_free_frame_buffer(&raw mut (*p).tile_list_outbuf); }
                            1 => av1_loop_filter_dealloc(&raw mut (*p).lf_row_sync),
                            2 => av1_loop_restoration_dealloc(&raw mut (*p).lr_row_sync),
                            3 => av1_dealloc_dec_jobs(&raw mut (*p).tile_mt_info),
                            4 => av1_dec_free_cb_buf(p),
                            5 => av1_free_mc_tmp_buf(&raw mut (*p).td),
                            _ => aom_img_metadata_array_free((*p).metadata),
                        }
                        O::Unit
                    }
                    C::Worker(k, idx) => {
                        let w = match idx { None => &raw mut (*p).lf_worker, Some(i) => (*p).tile_workers.add(i) };
                        match k { 0 => ((*wi).init).unwrap()(w), 1 => ((*wi).end).unwrap()(w), _ => { ((*wi).sync).unwrap()(w); } }
                        O::Unit
                    }
                    C::Indexed(is_td, i) => {
                        if is_td {
                            let s = &raw mut (*(*p).thread_data.add(i)).td;
                            if !(*s).is_null() { (av1_free_mc_tmp_buf(*s), aom_free((*s).cast()), *s = ptr::null_mut()); }
                        } else {
                            av1_dec_row_mt_dealloc(&raw mut (*(*p).tile_data.add(i)).dec_row_mt_sync);
                        }
                        O::Unit
                    }
                    C::FreeFinal(m, c, ptrs) => {
                        if !m.is_null() { crate::platform::sync_op(crate::platform::SyncOp::MutexDestroy(m)); }
                        if !c.is_null() { crate::platform::sync_op(crate::platform::SyncOp::CondDestroy(c)); }
                        for q in ptrs { aom_free(q); }
                        O::Unit
                    }
                    C::PoolLock(lk) => {
                        assert!(!(*cm).buffer_pool.is_null(), "buffer_pool must be non-null");
                        POOL_FN[usize::from(lk)]((*cm).buffer_pool);
                        O::Unit
                    }
                    C::DecRef(slot) => {
                        let b = match slot { None => (*cm).cur_frame, Some((true, i)) => (*cm).ref_frame_map[i], Some((false, i)) => (*p).output_frames[i] };
                        decrease_ref_count(b, (*cm).buffer_pool);
                        O::Unit
                    }
                    C::CurBuf(k) => {
                        match k {
                            0 => (*(*cm).cur_frame.as_mut().expect("cf")).buf.corrupted = 1,
                            1 => (*(*cm).cur_frame.as_mut().expect("cf")).ref_count += 1,
                            2 => (*cm).last_frame_seg_map = (*cm).prev_frame.as_ref().map_or(ptr::null_mut(), |x| x.seg_map),
                            3 => if let Some(r) = get_ref_frame_buf(cm, LAST_FRAME as MV_REFERENCE_FRAME).as_mut() { r.buf.corrupted = 1; },
                            _ => return O::Bool(!assign_cur_frame_new_fb(cm).is_null()),
                        }
                        O::Unit
                    }
                    C::DecodeObus => {
                        let src = *self.psource;
                        (*p).error.setjmp = 1;
                        O::I32(aom_decode_frame_from_obus(p, src, src.add(self.size), self.psource))
                    }
                    C::RefAction(idx, kind) => {
                        let r = get_ref_frame(cm, idx);
                        let np = num_planes_from_seq(&*(*cm).seq_params);
                        match kind {
                            0 => {
                                let d = |b: *const YV12_BUFFER_CONFIG| super::core::PlaneDims {
                                    y_width: (*b).c2rust_unnamed.c2rust_unnamed.y_width, y_height: (*b).c2rust_unnamed_0.c2rust_unnamed.y_height,
                                    uv_width: (*b).c2rust_unnamed.c2rust_unnamed.uv_width, uv_height: (*b).c2rust_unnamed_0.c2rust_unnamed.uv_height,
                                };
                                O::RefCheck(!r.is_null(), !r.is_null() && super::core::equal_plane_dimensions(d(r), d(self.sd)), !r.is_null() && equal_dimensions_and_border(r, self.sd) != 0)
                            }
                            1 => { aom_yv12_copy_frame_c(r.as_mut().expect("r"), self.sd, np); O::Unit }
                            2 => { aom_yv12_copy_frame_c(self.sd, r.as_mut().expect("r"), np); O::Unit }
                            3 => {
                                assert!(!r.is_null());
                                let b = (*r).c2rust_unnamed_4.c2rust_unnamed;
                                ((*r).store_buf_adr, (*r).c2rust_unnamed_4.c2rust_unnamed, (*r).use_external_reference_buffers) = ([b.y_buffer, b.u_buffer, b.v_buffer], (*self.sd).c2rust_unnamed_4.c2rust_unnamed, 1);
                                O::Unit
                            }
                            _ => { aom_yv12_copy_frame_c(self.new_frame, self.sd, np); O::Unit }
                        }
                    }
                    C::Err(_, _) => {
                        let ((raise, mp), err) = (err_args.unwrap(), if !p.is_null() { &raw mut (*p).error } else { (*cm).error });
                        if raise { aom_internal_error(err, AOM_CODEC_ERROR, mp); O::Unit }
                        else { aom_set_error(err, AOM_CODEC_ERROR, mp); O::Err((*err).error_code) }
                    }
                }
            }
        }

        pub(super) fn op(&mut self, op: super::core::DecOp<'_>) -> super::core::DecOut {
            use super::core::{DecOp as O, DecOut as R, RefKind as K};
            use RawDec as C;
            use RawDecOut as RO;
            let (p, cm) = (self.pbi, self.cm_ptr());
            match op {
                O::WithPbi(f) => {
                    assert!(!p.is_null());
                    let mut f = Some(f);
                    self.call(C::WithPbi(&mut |pbi, prev| {
                        core::with_dec_pbi(pbi, f.take().unwrap(), prev);
                    }));
                    R::Unit
                }
                O::AllocFc(def) => {
                    assert!(!cm.is_null() && !p.is_null());
                    let mut ok = false;
                    self.call(C::WithPbi(&mut |pbi, _| ok = pbi.error.setjmp != 0));
                    assert!(ok);
                    self.call(C::AllocFc(def));
                    R::Unit
                }
                O::InitCreated => {
                    assert!(!p.is_null());
                    let pool = self.pool;
                    self.call(C::WithPbi(&mut |pbi, _| {
                        pbi.need_resync = 1;
                        pbi.decoding_first_frame = 1;
                        pbi.error.setjmp = 0;
                        pbi.lf_worker.thread_name = c"aom lf worker".as_ptr();
                        core::init_created_pbi_fields(
                            &mut pbi.common,
                            &mut pbi.seq_params,
                            pool,
                            Some(dec_free_mi),
                            Some(dec_setup_mi),
                            Some(dec_set_mb_mi),
                        );
                        qm_init(&mut pbi.common.quant_params, num_planes_from_seq(&pbi.seq_params));
                    }));
                    self.call(C::CmStep(0));
                    self.call(C::Worker(0, None));
                    R::Unit
                }
                O::RemovePre => {
                    assert!(!p.is_null());
                    self.call(C::PbiStep(0));
                    self.call(C::Worker(1, None));
                    R::Unit
                }
                O::FreeWorkerTd(i) => {
                    assert!(!p.is_null());
                    let mut info = (false, 0);
                    self.call(C::WithPbi(&mut |pbi, _| info = (!pbi.thread_data.is_null(), pbi.num_workers)));
                    assert!(info.0);
                    super::core::assert_worker_idx(i, info.1, 1);
                    self.call(C::Indexed(true, i));
                    R::Unit
                }
                O::EndTileWorker(i) => {
                    assert!(!p.is_null());
                    let mut info = (false, 0);
                    self.call(C::WithPbi(&mut |pbi, _| info = (!pbi.tile_workers.is_null(), pbi.num_workers)));
                    assert!(info.0);
                    super::core::assert_worker_idx(i, info.1, 0);
                    self.call(C::Worker(1, Some(i)));
                    R::Unit
                }
                O::DeallocTileRowMt(i) => {
                    assert!(!p.is_null());
                    let mut info = (false, 0);
                    self.call(C::WithPbi(&mut |pbi, _| info = (!pbi.tile_data.is_null(), pbi.allocated_tiles)));
                    assert!(info.0);
                    super::core::assert_worker_idx(i, info.1, 0);
                    self.call(C::Indexed(false, i));
                    R::Unit
                }
                O::RemoveFinal(nw) => {
                    assert!(!p.is_null());
                    if nw > 0 {
                        for k in [1, 2, 3] {
                            self.call(C::PbiStep(k));
                        }
                    }
                    for k in [4, 5, 6] {
                        self.call(C::PbiStep(k));
                    }
                    self.call(C::CmStep(1));
                    let (mut m, mut c, mut ptrs) = (ptr::null_mut(), ptr::null_mut(), [ptr::null_mut(); 8]);
                    self.call(C::WithPbi(&mut |pbi, _| {
                        m = pbi.row_mt_mutex_;
                        c = pbi.row_mt_cond_;
                        ptrs = [
                            pbi.row_mt_mutex_.cast(),
                            pbi.row_mt_cond_.cast(),
                            pbi.lf_worker.data1,
                            pbi.thread_data.cast(),
                            pbi.dcb.xd.seg_mask.cast(),
                            pbi.tile_data.cast(),
                            pbi.tile_workers.cast(),
                            p.cast(),
                        ];
                    }));
                    self.call(C::FreeFinal(m, c, ptrs));
                    (self.pbi, self.cm) = (ptr::null_mut(), ptr::null_mut());
                    R::Unit
                }
                O::PoolLock(lock) => {
                    assert!(!cm.is_null());
                    if lock {
                        assert!(!self.pool_locked, "pool must not already be locked");
                        self.call(C::PoolLock(true));
                        self.pool_locked = true;
                    } else {
                        assert!(self.pool_locked, "pool must be locked");
                        self.call(C::PoolLock(false));
                        self.pool_locked = false;
                    }
                    R::Unit
                }
                O::RefreshRef(i) => {
                    assert!(!cm.is_null() && i < REF_FRAMES as usize);
                    let mut has_cf = false;
                    self.call(C::WithPbi(&mut |pbi, _| {
                        has_cf = !pbi.common.cur_frame.is_null()
                    }));
                    assert!(has_cf);
                    self.call(C::DecRef(Some((true, i))));
                    self.call(C::WithPbi(&mut |pbi, _| {
                        pbi.common.ref_frame_map[i] = pbi.common.cur_frame;
                    }));
                    self.call(C::CurBuf(1));
                    R::Unit
                }
                O::CurFrame {
                    corrupt,
                    lock,
                    clear,
                } => {
                    assert!(!cm.is_null());
                    let mut has_cf = false;
                    self.call(C::WithPbi(&mut |pbi, _| {
                        has_cf = !pbi.common.cur_frame.is_null()
                    }));
                    if !clear || has_cf {
                        if corrupt {
                            self.call(C::CurBuf(0));
                        }
                        if lock {
                            assert!(!self.pool_locked, "pool must not already be locked");
                            self.call(C::PoolLock(true));
                        }
                        self.call(C::DecRef(None));
                        if lock {
                            self.call(C::PoolLock(false));
                        }
                        if clear {
                            self.call(C::WithPbi(&mut |pbi, _| {
                                pbi.common.cur_frame = ptr::null_mut()
                            }));
                        }
                    }
                    R::Unit
                }
                O::StoreOut { slot, replace } => {
                    assert!(!p.is_null() && slot < MAX_NUM_SPATIAL_LAYERS as usize);
                    if replace {
                        self.call(C::DecRef(Some((false, slot))));
                    }
                    self.call(C::WithPbi(&mut |pbi, _| {
                        pbi.output_frames[slot] = pbi.common.cur_frame;
                        pbi.num_output_frames = slot + 1;
                    }));
                    R::Unit
                }
                O::FinishFrameBuffers { clear_remapped } => {
                    assert!(!cm.is_null());
                    self.call(C::WithPbi(&mut |pbi, _| {
                        pbi.common.cur_frame = ptr::null_mut();
                        if clear_remapped {
                            core::clear_remapped_ref_idx(&mut pbi.common);
                        }
                    }));
                    R::Unit
                }
                O::SetLastFrameSegMap { reuse_prev } => {
                    assert!(!cm.is_null());
                    if reuse_prev {
                        self.call(C::CurBuf(2));
                    } else {
                        self.call(C::WithPbi(&mut |pbi, _| {
                            pbi.common.last_frame_seg_map = ptr::null_mut();
                        }));
                    }
                    R::Unit
                }
                O::ClearSetjmp => {
                    assert!(!p.is_null());
                    self.call(C::WithPbi(&mut |pbi, _| pbi.error.setjmp = 0));
                    R::Unit
                }
                O::PrepRecv(empty) => {
                    assert!(!p.is_null());
                    self.call(C::WithPbi(&mut |pbi, _| {
                        pbi.error.error_code = AOM_CODEC_OK;
                        pbi.error.has_detail = 0;
                    }));
                    if empty {
                        self.call(C::CurBuf(3));
                    }
                    let RO::Bool(ok) = self.call(C::CurBuf(4)) else {
                        unreachable!();
                    };
                    if !ok {
                        self.call(C::WithPbi(&mut |pbi, _| {
                            pbi.error.error_code = AOM_CODEC_MEM_ERROR;
                        }));
                    }
                    R::Bool(ok)
                }
                O::DecodeObus => {
                    assert!(!p.is_null() && !self.psource.is_null());
                    let RO::I32(v) = self.call(C::DecodeObus) else {
                        unreachable!();
                    };
                    R::I32(v)
                }
                O::SyncWorkers => {
                    assert!(!p.is_null());
                    self.call(C::Worker(2, None));
                    let mut nw = 0usize;
                    self.call(C::WithPbi(&mut |pbi, _| {
                        if !pbi.tile_workers.is_null() && pbi.num_workers > 0 {
                            nw = pbi.num_workers as usize;
                        }
                    }));
                    for i in 0..nw {
                        self.call(C::Worker(2, Some(i)));
                    }
                    R::Unit
                }
                O::RefOp(idx, kind) => {
                    assert!(!cm.is_null() && !self.sd.is_null());
                    match kind {
                        K::Check => {
                            let RO::RefCheck(found, dims_equal, border_equal) =
                                self.call(C::RefAction(idx, 0))
                            else {
                                unreachable!();
                            };
                            R::RefCheck {
                                found,
                                dims_equal,
                                border_equal,
                            }
                        }
                        K::CopyToSd => {
                            self.call(C::RefAction(idx, 1));
                            R::Unit
                        }
                        K::CopyFromSd => {
                            self.call(C::RefAction(idx, 2));
                            R::Unit
                        }
                        K::BindExternal => {
                            self.call(C::RefAction(idx, 3));
                            R::Unit
                        }
                    }
                }
                O::CopyNewToSd => {
                    assert!(!cm.is_null() && !self.new_frame.is_null() && !self.sd.is_null());
                    self.call(C::RefAction(0, 4));
                    R::Unit
                }
                O::ErrMsg(msg, raise) => {
                    assert!(!p.is_null() || !cm.is_null());
                    match self.call(C::Err(raise, msg)) {
                        RO::Err(e) => R::Err(e),
                        _ => R::Unit,
                    }
                }
            }
        }
    }

    enum RawDec<'a> {
        WithPbi(&'a mut dyn FnMut(&mut AV1Decoder, Option<(i32, i32)>)),
        AllocFc(bool),
        CmStep(u8),
        PbiStep(u8),
        Worker(u8, Option<usize>),
        Indexed(bool, usize),
        FreeFinal(
            *mut pthread_mutex_t,
            *mut pthread_cond_t,
            [*mut ::core::ffi::c_void; 8],
        ),
        PoolLock(bool),
        DecRef(Option<(bool, usize)>),
        CurBuf(u8),
        DecodeObus,
        RefAction(i32, u8),
        Err(bool, &'static ::core::ffi::CStr),
    }

    enum RawDecOut {
        Unit,
        Bool(bool),
        I32(i32),
        Err(aom_codec_err_t),
        RefCheck(bool, bool, bool),
    }

    #[cfg(test)]
    pub(super) unsafe fn dec_op(st: &mut DecState, op: core::DecOp<'_>) -> core::DecOut {
        st.op(op)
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
        for p in [
            (*mi_params).mi_alloc.cast(),
            (*mi_params).mi_grid_base.cast(),
            (*mi_params).tx_type_map.cast(),
        ] {
            aom_free(p);
        }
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
        ((*pbi).common.seq_params, (*pbi).common.error) =
            (&raw mut (*pbi).seq_params, &raw mut (*pbi).error);
        let mut st = DecState {
            pbi,
            pool,
            ..DecState::empty()
        };
        if crate::jump::scope((&raw mut (*pbi).error.jmp).cast(), || {
            (*pbi).error.setjmp = 1;
            core::decoder_create_body(|op| st.op(op));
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
        ((*pbi).cb_buffer_base, (*pbi).cb_buffer_alloc_size) = (ptr::null_mut(), 0);
    }

    // SAFETY: caller guarantees `pbi` is null or an exclusively owned `AV1Decoder`
    // allocated by `av1_decoder_create`, with all external references finished.
    pub unsafe extern "C-unwind" fn av1_decoder_remove(pbi: *mut AV1Decoder) {
        if !pbi.is_null() {
            let mut st = DecState {
                pbi,
                ..DecState::empty()
            };
            core::decoder_remove_body(|op| st.op(op));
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
        let m = &**(*xd).mi;
        let (ps, n) = core::palette_planes_to_visit(mbmi_is_inter(m), num_planes_from_seq(&(*pbi).seq_params), (*xd).is_chroma_ref, m.palette_mode_info.palette_size);
        for &pl in &ps[..n] {
            visit.expect("non-null")(xd, pl, r);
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
        let mut st = DecState {
            pbi,
            sd,
            ..DecState::empty()
        };
        core::copy_reference_dec_body(idx, |op| st.op(op))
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
        let mut st = DecState {
            cm,
            sd,
            ..DecState::empty()
        };
        core::set_reference_dec_body(idx, use_external_ref, (*(*cm).error).setjmp != 0, |op| {
            st.op(op)
        })
    }

    // SAFETY: caller guarantees `cm`, `new_frame`, and `sd` point to valid
    // `AV1_COMMON` and `YV12_BUFFER_CONFIG` instances.
    pub unsafe extern "C-unwind" fn av1_copy_new_frame_dec(
        cm: *mut AV1_COMMON,
        new_frame: *mut YV12_BUFFER_CONFIG,
        sd: *mut YV12_BUFFER_CONFIG,
    ) -> aom_codec_err_t {
        let mut st = DecState {
            cm,
            new_frame,
            sd,
            ..DecState::empty()
        };
        core::copy_new_frame_dec_body(equal_dimensions_and_border(new_frame, sd) != 0, |op| {
            st.op(op)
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
        let mut st = DecState {
            pbi,
            size,
            psource,
            ..DecState::empty()
        };
        if st.op(core::DecOp::PrepRecv(size == 0)) != core::DecOut::Bool(true) {
            return 1;
        }
        crate::jump::scope((&raw mut (*pbi).error.jmp).cast(), || {
            core::receive_compressed_data_scoped(&mut |op| st.op(op))
        })
        .unwrap_or_else(|| core::receive_compressed_data_on_jump(|op| st.op(op)))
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
        let f = (*pbi).output_frames[slot];
        (*sd, *grain_params) = (&raw mut (*f).buf, &raw mut (*f).film_grain_params);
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
}

pub(crate) use env::decrease_ref_count;
pub use env::{
    av1_copy_new_frame_dec, av1_copy_reference_dec, av1_dealloc_dec_jobs, av1_dec_free_cb_buf,
    av1_decoder_create, av1_decoder_remove, av1_get_frame_to_show, av1_get_raw_frame,
    av1_receive_compressed_data, av1_set_reference_dec, av1_visit_palette,
};
#[cfg(test)]
use env::{dec_op, DecState};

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
        let mut st = DecState::pbi(&raw mut *pbi);
        // SAFETY: `st.pbi` is valid; `REF_FRAMES` is out of bounds and must panic before indexing.
        unsafe {
            let _ = dec_op(&mut st, core::DecOp::RefreshRef(REF_FRAMES as usize));
        }
    }

    #[test]
    #[should_panic]
    fn dec_op_rejects_out_of_bounds_output_slot() {
        let mut pbi: Box<AV1Decoder> = boxed_zeroed();
        let mut st = DecState::pbi(&raw mut *pbi);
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
