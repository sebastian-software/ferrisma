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

// Ported from upstream/aom/av1/encoder/lookahead.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use core::mem::{size_of, MaybeUninit};
use core::ptr;

use crate::aom_mem::aom_mem::{aom_calloc, aom_free};
use crate::aom_scale::generic::yv12config::{
    aom_alloc_frame_buffer, aom_copy_metadata_to_frame_buffer, aom_free_frame_buffer,
    aom_realloc_frame_buffer, aom_remove_metadata_from_frame_buffer,
};
use crate::av1::encoder::extend::av1_copy_and_extend_frame;
use crate::av1::encoder::types::*;
use crate::platform::c_assert;
use crate::types::*;

#[forbid(unsafe_code)]
mod core_impl {
    use core::ffi::CStr;

    use crate::aom_dsp::aom_dsp_common::clamp;
    use crate::av1::encoder::types::{MAX_PRE_FRAMES, MAX_TOTAL_BUFFERS};
    use crate::platform::c_assert;

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub(super) struct LookaheadInitPlan {
        pub(super) max_sz: i32,
        pub(super) max_pre_frames: u8,
        pub(super) encode_pop_sz: i32,
        pub(super) lap_pop_sz: i32,
        pub(super) lap_valid: i32,
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub(super) enum DimChange {
        Same,
        SmallerOrEqual,
        Larger,
    }

    #[inline]
    pub(super) fn plan_init(
        depth: i32,
        num_lap_buffers: i32,
        is_all_intra: bool,
    ) -> LookaheadInitPlan {
        let lag_in_frames = if 1 > depth { 1 } else { depth };
        let max_pre_frames = if is_all_intra { 0 } else { MAX_PRE_FRAMES } as u8;
        let clamped_depth = clamp(depth + num_lap_buffers, 1, MAX_TOTAL_BUFFERS);
        let max_sz = clamped_depth + max_pre_frames as i32;
        let encode_pop_sz = max_sz - max_pre_frames as i32;
        let (lap_pop_sz, lap_valid) = if num_lap_buffers != 0 {
            (lag_in_frames, 1)
        } else {
            (0, 0)
        };
        LookaheadInitPlan {
            max_sz,
            max_pre_frames,
            encode_pop_sz,
            lap_pop_sz,
            lap_valid,
        }
    }

    #[inline]
    pub(super) fn advance_ring_index(index: i32, max_sz: i32) -> (usize, i32) {
        c_assert!(
            index < max_sz,
            c"index < ctx->max_sz",
            c"upstream/aom/av1/encoder/lookahead.c",
            27,
            c"pop"
        );
        let mut next = index + 1;
        if next >= max_sz {
            next -= max_sz;
        }
        (index as usize, next)
    }

    #[inline]
    pub(super) fn is_full(sz: i32, pop_sz: i32) -> i32 {
        (sz >= pop_sz) as i32
    }

    #[inline]
    pub(super) fn can_push(
        encode_valid: i32,
        encode_sz: i32,
        max_pre_frames: u8,
        max_sz: i32,
    ) -> bool {
        c_assert!(
            encode_valid == 1,
            c"ctx->read_ctxs[ENCODE_STAGE].valid == 1",
            c"upstream/aom/av1/encoder/lookahead.c",
            110,
            c"av1_lookahead_push"
        );
        encode_sz + max_pre_frames as i32 <= max_sz
    }

    #[inline]
    #[allow(clippy::too_many_arguments)]
    pub(super) fn classify_dim_change(
        src_w: i32,
        src_h: i32,
        src_uv_w: i32,
        src_uv_h: i32,
        dst_w: i32,
        dst_h: i32,
        dst_uv_w: i32,
        dst_uv_h: i32,
    ) -> DimChange {
        let new_dimensions =
            src_w != dst_w || src_h != dst_h || src_uv_w != dst_uv_w || src_uv_h != dst_uv_h;
        let larger_dimensions =
            src_w > dst_w || src_h > dst_h || src_uv_w > dst_uv_w || src_uv_h > dst_uv_h;
        c_assert!(
            !larger_dimensions || new_dimensions,
            c"!larger_dimensions || new_dimensions",
            c"upstream/aom/av1/encoder/lookahead.c",
            128,
            c"av1_lookahead_push"
        );
        if larger_dimensions {
            DimChange::Larger
        } else if new_dimensions {
            DimChange::SmallerOrEqual
        } else {
            DimChange::Same
        }
    }

    #[inline]
    pub(super) fn plan_pop(
        valid: i32,
        sz: i32,
        pop_sz: i32,
        read_idx: i32,
        max_sz: i32,
        drain: i32,
    ) -> Option<(usize, i32, i32)> {
        c_assert!(
            valid == 1,
            c"read_ctx->valid == 1",
            c"upstream/aom/av1/encoder/lookahead.c",
            171,
            c"av1_lookahead_pop"
        );
        if sz != 0 && (drain != 0 || sz == pop_sz) {
            let (slot, next_read_idx) = advance_ring_index(read_idx, max_sz);
            Some((slot, next_read_idx, sz - 1))
        } else {
            None
        }
    }

    #[inline]
    pub(super) fn peek_slot(
        valid: i32,
        sz: i32,
        read_idx: i32,
        max_sz: i32,
        max_pre_frames: u8,
        index: i32,
    ) -> Option<usize> {
        c_assert!(
            valid == 1,
            c"read_ctx->valid == 1",
            c"upstream/aom/av1/encoder/lookahead.c",
            188,
            c"av1_lookahead_peek"
        );
        if index >= 0 {
            if index < sz {
                let mut pos = index + read_idx;
                if pos >= max_sz {
                    pos -= max_sz;
                }
                return Some(pos as usize);
            }
        } else if index
            .checked_neg()
            .is_some_and(|neg| neg <= max_pre_frames as i32)
        {
            let mut pos = index + read_idx;
            if pos < 0 {
                pos += max_sz;
            }
            return Some(pos as usize);
        }
        None
    }

    #[inline]
    pub(super) fn checked_read_ctx_value(valid: i32, value: i32, line: u32, func: &CStr) -> i32 {
        c_assert!(
            valid == 1,
            c"read_ctx->valid == 1",
            c"upstream/aom/av1/encoder/lookahead.c",
            line,
            func
        );
        value
    }
}

// SAFETY: caller guarantees `ctx` is either null or was allocated by `av1_lookahead_init`
// and is owned exclusively by this teardown call.
pub unsafe extern "C-unwind" fn av1_lookahead_destroy(ctx: *mut lookahead_ctx) {
    if ctx.is_null() {
        return;
    }
    let buf = (&raw const (*ctx).buf).read();
    if !buf.is_null() {
        let max_sz = (&raw const (*ctx).max_sz).read();
        for i in 0..max_sz as usize {
            aom_free_frame_buffer(&raw mut (*buf.add(i)).img);
        }
        aom_free(buf.cast());
    }
    aom_free(ctx.cast());
}

// SAFETY: caller guarantees valid frame geometry and alignment arguments for
// `aom_realloc_frame_buffer`. Returns null on allocation failure after freeing
// any partially initialized resources.
pub unsafe extern "C-unwind" fn av1_lookahead_init(
    width: i32,
    height: i32,
    subsampling_x: i32,
    subsampling_y: i32,
    use_highbitdepth: i32,
    depth: i32,
    border_in_pixels: i32,
    byte_alignment: i32,
    num_lap_buffers: i32,
    is_all_intra: bool,
    alloc_pyramid: bool,
) -> *mut lookahead_ctx {
    let plan = core_impl::plan_init(depth, num_lap_buffers, is_all_intra);
    let ctx = aom_calloc(1, size_of::<lookahead_ctx>()) as *mut lookahead_ctx;
    if ctx.is_null() {
        return ptr::null_mut();
    }
    (&raw mut (*ctx).max_sz).write(plan.max_sz);
    (&raw mut (*ctx).push_frame_count).write(0);
    (&raw mut (*ctx).max_pre_frames).write(plan.max_pre_frames);
    (&raw mut (*ctx).read_ctxs[ENCODE_STAGE as usize].pop_sz).write(plan.encode_pop_sz);
    (&raw mut (*ctx).read_ctxs[ENCODE_STAGE as usize].valid).write(1);
    if plan.lap_valid != 0 {
        (&raw mut (*ctx).read_ctxs[LAP_STAGE as usize].pop_sz).write(plan.lap_pop_sz);
        (&raw mut (*ctx).read_ctxs[LAP_STAGE as usize].valid).write(1);
    }
    let buf =
        aom_calloc(plan.max_sz as usize, size_of::<lookahead_entry>()) as *mut lookahead_entry;
    (&raw mut (*ctx).buf).write(buf);
    if buf.is_null() {
        av1_lookahead_destroy(ctx);
        return ptr::null_mut();
    }
    for i in 0..plan.max_sz as usize {
        if aom_realloc_frame_buffer(
            &raw mut (*buf.add(i)).img,
            width,
            height,
            subsampling_x,
            subsampling_y,
            use_highbitdepth,
            border_in_pixels,
            byte_alignment,
            ptr::null_mut(),
            None,
            ptr::null_mut(),
            alloc_pyramid,
            0,
        ) != 0
        {
            av1_lookahead_destroy(ctx);
            return ptr::null_mut();
        }
    }
    ctx
}

// SAFETY: caller guarantees `ctx` points to an initialized `lookahead_ctx`.
pub unsafe extern "C-unwind" fn av1_lookahead_full(ctx: *const lookahead_ctx) -> i32 {
    let sz = (&raw const (*ctx).read_ctxs[ENCODE_STAGE as usize].sz).read();
    let pop_sz = (&raw const (*ctx).read_ctxs[ENCODE_STAGE as usize].pop_sz).read();
    core_impl::is_full(sz, pop_sz)
}

// SAFETY: caller guarantees `ctx` points to an initialized `lookahead_ctx` with
// `max_sz` entries in `ctx->buf`, and `src` points to a valid `YV12_BUFFER_CONFIG`
// whose planes match its crop dimensions and subsampling.
pub unsafe extern "C-unwind" fn av1_lookahead_push(
    ctx: *mut lookahead_ctx,
    src: *const YV12_BUFFER_CONFIG,
    ts_start: i64,
    ts_end: i64,
    use_highbitdepth: i32,
    alloc_pyramid: bool,
    flags: aom_enc_frame_flags_t,
) -> i32 {
    let width = (&raw const (*src).c2rust_unnamed_1.c2rust_unnamed.y_crop_width).read();
    let height = (&raw const (*src).c2rust_unnamed_2.c2rust_unnamed.y_crop_height).read();
    let uv_width = (&raw const (*src).c2rust_unnamed_1.c2rust_unnamed.uv_crop_width).read();
    let uv_height = (&raw const (*src).c2rust_unnamed_2.c2rust_unnamed.uv_crop_height).read();
    let subsampling_x = (&raw const (*src).subsampling_x).read();
    let subsampling_y = (&raw const (*src).subsampling_y).read();

    let encode_valid = (&raw const (*ctx).read_ctxs[ENCODE_STAGE as usize].valid).read();
    let encode_sz = (&raw const (*ctx).read_ctxs[ENCODE_STAGE as usize].sz).read();
    let max_pre_frames = (&raw const (*ctx).max_pre_frames).read();
    let max_sz = (&raw const (*ctx).max_sz).read();
    if !core_impl::can_push(encode_valid, encode_sz, max_pre_frames, max_sz) {
        return 1;
    }

    (&raw mut (*ctx).read_ctxs[ENCODE_STAGE as usize].sz).write(encode_sz + 1);
    if (&raw const (*ctx).read_ctxs[LAP_STAGE as usize].valid).read() != 0 {
        let lap_sz = (&raw const (*ctx).read_ctxs[LAP_STAGE as usize].sz).read();
        (&raw mut (*ctx).read_ctxs[LAP_STAGE as usize].sz).write(lap_sz + 1);
    }

    let write_idx = (&raw const (*ctx).write_idx).read();
    let (slot, next_write_idx) = core_impl::advance_ring_index(write_idx, max_sz);
    (&raw mut (*ctx).write_idx).write(next_write_idx);
    let buf = (&raw const (*ctx).buf).read().add(slot);

    let dst_w = (&raw const (*buf).img.c2rust_unnamed_1.c2rust_unnamed.y_crop_width).read();
    let dst_h = (&raw const (*buf).img.c2rust_unnamed_2.c2rust_unnamed.y_crop_height).read();
    let dst_uv_w = (&raw const (*buf).img.c2rust_unnamed_1.c2rust_unnamed.uv_crop_width).read();
    let dst_uv_h = (&raw const (*buf).img.c2rust_unnamed_2.c2rust_unnamed.uv_crop_height).read();

    match core_impl::classify_dim_change(
        width, height, uv_width, uv_height, dst_w, dst_h, dst_uv_w, dst_uv_h,
    ) {
        core_impl::DimChange::Larger => {
            let mut new_img: YV12_BUFFER_CONFIG = MaybeUninit::zeroed().assume_init();
            if aom_alloc_frame_buffer(
                &raw mut new_img,
                width,
                height,
                subsampling_x,
                subsampling_y,
                use_highbitdepth,
                AOM_BORDER_IN_PIXELS,
                0,
                alloc_pyramid,
                0,
            ) != 0
            {
                return 1;
            }
            aom_free_frame_buffer(&raw mut (*buf).img);
            (&raw mut (*buf).img).write(new_img);
        }
        core_impl::DimChange::SmallerOrEqual => {
            (&raw mut (*buf).img.c2rust_unnamed.c2rust_unnamed.y_width)
                .write((&raw const (*src).c2rust_unnamed.c2rust_unnamed.y_width).read());
            (&raw mut (*buf).img.c2rust_unnamed_0.c2rust_unnamed.y_height)
                .write((&raw const (*src).c2rust_unnamed_0.c2rust_unnamed.y_height).read());
            (&raw mut (*buf).img.c2rust_unnamed.c2rust_unnamed.uv_width)
                .write((&raw const (*src).c2rust_unnamed.c2rust_unnamed.uv_width).read());
            (&raw mut (*buf).img.c2rust_unnamed_0.c2rust_unnamed.uv_height)
                .write((&raw const (*src).c2rust_unnamed_0.c2rust_unnamed.uv_height).read());
            (&raw mut (*buf).img.c2rust_unnamed_1.c2rust_unnamed.y_crop_width).write(width);
            (&raw mut (*buf).img.c2rust_unnamed_2.c2rust_unnamed.y_crop_height).write(height);
            (&raw mut (*buf).img.c2rust_unnamed_1.c2rust_unnamed.uv_crop_width).write(uv_width);
            (&raw mut (*buf).img.c2rust_unnamed_2.c2rust_unnamed.uv_crop_height).write(uv_height);
            (&raw mut (*buf).img.subsampling_x).write(subsampling_x);
            (&raw mut (*buf).img.subsampling_y).write(subsampling_y);
        }
        core_impl::DimChange::Same => {}
    }

    av1_copy_and_extend_frame(src, &raw mut (*buf).img);
    let push_frame_count = (&raw const (*ctx).push_frame_count).read();
    (&raw mut (*buf).ts_start).write(ts_start);
    (&raw mut (*buf).ts_end).write(ts_end);
    (&raw mut (*buf).display_idx).write(push_frame_count);
    (&raw mut (*buf).flags).write(flags);
    (&raw mut (*ctx).push_frame_count).write(push_frame_count + 1);
    aom_remove_metadata_from_frame_buffer(&raw mut (*buf).img);
    let src_metadata = (&raw const (*src).metadata).read();
    if !src_metadata.is_null()
        && aom_copy_metadata_to_frame_buffer(&raw mut (*buf).img, src_metadata) != 0
    {
        return 1;
    }
    0
}

// SAFETY: caller guarantees `ctx` is either null or points to an initialized
// `lookahead_ctx` with `stage` in range of `ctx->read_ctxs`.
pub unsafe extern "C-unwind" fn av1_lookahead_pop(
    ctx: *mut lookahead_ctx,
    drain: i32,
    stage: COMPRESSOR_STAGE,
) -> *mut lookahead_entry {
    if ctx.is_null() {
        return ptr::null_mut();
    }
    let stage_idx = stage as usize;
    let valid = (&raw const (*ctx).read_ctxs[stage_idx].valid).read();
    let sz = (&raw const (*ctx).read_ctxs[stage_idx].sz).read();
    let pop_sz = (&raw const (*ctx).read_ctxs[stage_idx].pop_sz).read();
    let read_idx = (&raw const (*ctx).read_ctxs[stage_idx].read_idx).read();
    let max_sz = (&raw const (*ctx).max_sz).read();
    match core_impl::plan_pop(valid, sz, pop_sz, read_idx, max_sz, drain) {
        Some((slot, next_read_idx, next_sz)) => {
            (&raw mut (*ctx).read_ctxs[stage_idx].read_idx).write(next_read_idx);
            (&raw mut (*ctx).read_ctxs[stage_idx].sz).write(next_sz);
            (&raw const (*ctx).buf).read().add(slot)
        }
        None => ptr::null_mut(),
    }
}

// SAFETY: caller guarantees `ctx` is either null or points to an initialized
// `lookahead_ctx` with `stage` in range of `ctx->read_ctxs`.
pub unsafe extern "C-unwind" fn av1_lookahead_peek(
    ctx: *mut lookahead_ctx,
    index: i32,
    stage: COMPRESSOR_STAGE,
) -> *mut lookahead_entry {
    if ctx.is_null() {
        return ptr::null_mut();
    }
    let stage_idx = stage as usize;
    let valid = (&raw const (*ctx).read_ctxs[stage_idx].valid).read();
    let sz = (&raw const (*ctx).read_ctxs[stage_idx].sz).read();
    let read_idx = (&raw const (*ctx).read_ctxs[stage_idx].read_idx).read();
    let max_sz = (&raw const (*ctx).max_sz).read();
    let max_pre_frames = (&raw const (*ctx).max_pre_frames).read();
    match core_impl::peek_slot(valid, sz, read_idx, max_sz, max_pre_frames, index) {
        Some(slot) => (&raw const (*ctx).buf).read().add(slot),
        None => ptr::null_mut(),
    }
}

// SAFETY: caller guarantees `ctx` points to an initialized `lookahead_ctx`
// with `stage` in range of `ctx->read_ctxs`.
pub unsafe extern "C-unwind" fn av1_lookahead_depth(
    ctx: *mut lookahead_ctx,
    stage: COMPRESSOR_STAGE,
) -> i32 {
    c_assert!(
        !ctx.is_null(),
        c"ctx != NULL",
        c"upstream/aom/av1/encoder/lookahead.c",
        209,
        c"av1_lookahead_depth"
    );
    let stage_idx = stage as usize;
    let valid = (&raw const (*ctx).read_ctxs[stage_idx].valid).read();
    let sz = (&raw const (*ctx).read_ctxs[stage_idx].sz).read();
    core_impl::checked_read_ctx_value(valid, sz, 212, c"av1_lookahead_depth")
}

// SAFETY: caller guarantees `ctx` points to an initialized `lookahead_ctx`
// with `stage` in range of `ctx->read_ctxs`.
pub unsafe extern "C-unwind" fn av1_lookahead_pop_sz(
    ctx: *mut lookahead_ctx,
    stage: COMPRESSOR_STAGE,
) -> i32 {
    c_assert!(
        !ctx.is_null(),
        c"ctx != NULL",
        c"upstream/aom/av1/encoder/lookahead.c",
        217,
        c"av1_lookahead_pop_sz"
    );
    let stage_idx = stage as usize;
    let valid = (&raw const (*ctx).read_ctxs[stage_idx].valid).read();
    let pop_sz = (&raw const (*ctx).read_ctxs[stage_idx].pop_sz).read();
    core_impl::checked_read_ctx_value(valid, pop_sz, 220, c"av1_lookahead_pop_sz")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lookahead_init_plan_and_ring_math() {
        let all_intra = core_impl::plan_init(0, 0, true);
        assert_eq!(all_intra.max_pre_frames, 0);
        assert_eq!(all_intra.max_sz, 1);
        assert_eq!(all_intra.encode_pop_sz, 1);
        assert_eq!(all_intra.lap_valid, 0);

        let lap = core_impl::plan_init(5, 4, false);
        assert_eq!(lap.max_pre_frames, MAX_PRE_FRAMES as u8);
        assert_eq!(lap.max_sz, 9 + MAX_PRE_FRAMES);
        assert_eq!(lap.encode_pop_sz, 9);
        assert_eq!(lap.lap_pop_sz, 5);
        assert_eq!(lap.lap_valid, 1);

        assert_eq!(core_impl::advance_ring_index(0, 3), (0, 1));
        assert_eq!(core_impl::advance_ring_index(2, 3), (2, 0));

        assert_eq!(core_impl::peek_slot(1, 2, 2, 4, 1, 0), Some(2));
        assert_eq!(core_impl::peek_slot(1, 2, 2, 4, 1, 1), Some(3));
        assert_eq!(core_impl::peek_slot(1, 2, 2, 4, 1, 2), None);
        assert_eq!(core_impl::peek_slot(1, 2, 0, 4, 1, -1), Some(3));
        assert_eq!(core_impl::peek_slot(1, 2, 0, 4, 1, -2), None);
        assert_eq!(core_impl::peek_slot(1, 2, 0, 4, 1, i32::MIN), None);
    }

    #[test]
    fn lookahead_init_pop_peek_destroy_roundtrip() {
        unsafe {
            let ctx = av1_lookahead_init(16, 16, 1, 1, 0, 2, 32, 0, 0, false, false);
            assert!(!ctx.is_null());
            assert_eq!(av1_lookahead_full(ctx), 0);
            assert_eq!(
                av1_lookahead_depth(ctx, ENCODE_STAGE as COMPRESSOR_STAGE),
                0
            );
            assert_eq!(
                av1_lookahead_pop_sz(ctx, ENCODE_STAGE as COMPRESSOR_STAGE),
                2
            );
            assert!(av1_lookahead_pop(ctx, 0, ENCODE_STAGE as COMPRESSOR_STAGE).is_null());
            assert!(av1_lookahead_peek(ctx, 0, ENCODE_STAGE as COMPRESSOR_STAGE).is_null());
            av1_lookahead_destroy(ctx);
            av1_lookahead_destroy(ptr::null_mut());
        }
    }
}
