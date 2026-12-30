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

// Ported from upstream/aom/av1/common/frame_buffers.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use ::core::mem::MaybeUninit;

use crate::aom_mem::aom_mem::{aom_calloc, aom_free};
use crate::platform::c_assert;
use crate::types::*;

#[forbid(unsafe_code)]
mod core {
    use ::core::mem::MaybeUninit;

    use crate::types::{
        aom_codec_frame_buffer_t, InternalFrameBuffer, InternalFrameBufferList,
        AOM_MAXIMUM_REF_BUFFERS, AOM_MAXIMUM_WORK_BUFFERS,
    };

    pub(super) const INTERNAL_FRAME_BUFFER_COUNT: i32 =
        AOM_MAXIMUM_REF_BUFFERS + AOM_MAXIMUM_WORK_BUFFERS;

    #[inline]
    pub(super) fn slot_count(num_internal_frame_buffers: i32) -> usize {
        usize::try_from(num_internal_frame_buffers).unwrap_or(0)
    }

    #[inline]
    pub(super) fn find_free_slot(slots: &[InternalFrameBuffer]) -> Option<usize> {
        slots.iter().position(|slot| slot.in_use == 0)
    }

    #[inline]
    pub(super) fn needs_reallocation(slot: &InternalFrameBuffer, min_size: usize) -> bool {
        slot.size < min_size
    }

    #[inline]
    pub(super) fn slot_is_unused_with_buffer(slot: &InternalFrameBuffer) -> bool {
        !slot.data.is_null() && slot.in_use == 0 && slot.size > 0
    }

    #[inline]
    pub(super) fn zero_frame_buffer_bytes(buf: &mut [MaybeUninit<u8>]) {
        buf.fill(MaybeUninit::new(0));
    }

    #[inline]
    pub(super) fn reset_slot_storage(slot: &mut InternalFrameBuffer) {
        slot.data = ::core::ptr::null_mut();
        slot.size = 0;
    }

    #[inline]
    pub(super) fn commit_slot_storage(slot: &mut InternalFrameBuffer, data: *mut u8, size: usize) {
        slot.data = data;
        slot.size = size;
    }

    #[inline]
    pub(super) fn claim_slot(
        slot: &mut InternalFrameBuffer,
        slot_priv: *mut ::core::ffi::c_void,
        fb: &mut aom_codec_frame_buffer_t,
    ) {
        fb.data = slot.data;
        fb.size = slot.size;
        slot.in_use = 1;
        fb.priv_0 = slot_priv;
    }

    #[inline]
    pub(super) fn release_slot(slot: &mut InternalFrameBuffer) {
        slot.in_use = 0;
    }

    #[inline]
    pub(super) fn finish_pool_alloc(
        list: &mut InternalFrameBufferList,
        int_fb: *mut InternalFrameBuffer,
        count: i32,
    ) -> i32 {
        if int_fb.is_null() {
            list.int_fb = ::core::ptr::null_mut();
            list.num_internal_frame_buffers = 0;
            1
        } else {
            list.int_fb = int_fb;
            list.num_internal_frame_buffers = count;
            0
        }
    }

    #[inline]
    pub(super) fn clear_list_metadata(list: &mut InternalFrameBufferList) {
        list.int_fb = ::core::ptr::null_mut();
        list.num_internal_frame_buffers = 0;
    }
}

// SAFETY: caller guarantees `list` points to a valid `InternalFrameBufferList`
// (either zero-initialized or previously allocated by this module).
pub unsafe extern "C-unwind" fn av1_alloc_internal_frame_buffers(
    list: *mut InternalFrameBufferList,
) -> i32 {
    c_assert!(
        !list.is_null(),
        c"list != NULL",
        c"upstream/aom/av1/common/frame_buffers.c",
        18,
        c"av1_alloc_internal_frame_buffers"
    );
    av1_free_internal_frame_buffers(list);
    let count = core::INTERNAL_FRAME_BUFFER_COUNT;
    let allocated = aom_calloc(
        count as usize,
        ::core::mem::size_of::<InternalFrameBuffer>(),
    )
    .cast::<InternalFrameBuffer>();
    core::finish_pool_alloc(&mut *list, allocated, count)
}

// SAFETY: caller guarantees `list` points to a valid `InternalFrameBufferList`
// whose `int_fb` pointer is either null or an `aom_calloc`-allocated array of
// at least `num_internal_frame_buffers` entries whose non-null `data` pointers
// were allocated by `aom_calloc`.
pub unsafe extern "C-unwind" fn av1_free_internal_frame_buffers(
    list: *mut InternalFrameBufferList,
) {
    c_assert!(
        !list.is_null(),
        c"list != NULL",
        c"upstream/aom/av1/common/frame_buffers.c",
        35,
        c"av1_free_internal_frame_buffers"
    );
    let count = core::slot_count((*list).num_internal_frame_buffers);
    let base = (*list).int_fb;
    if !base.is_null() {
        for i in 0..count {
            let slot = &mut *base.add(i);
            let data = slot.data;
            slot.data = ::core::ptr::null_mut();
            aom_free(data.cast());
        }
        aom_free(base.cast());
    }
    core::clear_list_metadata(&mut *list);
}

// SAFETY: caller guarantees `list` points to a valid `InternalFrameBufferList`
// whose `int_fb` array holds at least `num_internal_frame_buffers` entries and
// every unused entry's non-null `data` pointer covers `size` writable bytes.
pub unsafe extern "C-unwind" fn av1_zero_unused_internal_frame_buffers(
    list: *mut InternalFrameBufferList,
) {
    c_assert!(
        !list.is_null(),
        c"list != NULL",
        c"upstream/aom/av1/common/frame_buffers.c",
        49,
        c"av1_zero_unused_internal_frame_buffers"
    );
    let count = core::slot_count((*list).num_internal_frame_buffers);
    let base = (*list).int_fb;
    if count == 0 || base.is_null() {
        return;
    }
    let slots = ::core::slice::from_raw_parts(base.cast_const(), count);
    for slot in slots {
        if core::slot_is_unused_with_buffer(slot) {
            let buf =
                ::core::slice::from_raw_parts_mut(slot.data.cast::<MaybeUninit<u8>>(), slot.size);
            core::zero_frame_buffer_bytes(buf);
        }
    }
}

// SAFETY: caller guarantees `cb_priv` is either null or points to a live
// `InternalFrameBufferList` whose `int_fb` array holds at least
// `num_internal_frame_buffers` entries, and `fb` is valid for writes when
// non-null and does not alias `cb_priv` or its `int_fb` array.
pub unsafe extern "C-unwind" fn av1_get_frame_buffer(
    cb_priv: *mut ::core::ffi::c_void,
    min_size: usize,
    fb: *mut aom_codec_frame_buffer_t,
) -> i32 {
    let int_fb_list = cb_priv.cast::<InternalFrameBufferList>();
    if int_fb_list.is_null() || fb.is_null() {
        return -1;
    }
    let count = core::slot_count((*int_fb_list).num_internal_frame_buffers);
    let base = (*int_fb_list).int_fb;
    if count == 0 || base.is_null() {
        return -1;
    }
    let idx = {
        let slots = ::core::slice::from_raw_parts(base.cast_const(), count);
        match core::find_free_slot(slots) {
            Some(i) => i,
            None => return -1,
        }
    };
    let slot_ptr = base.add(idx);
    {
        let slot = &mut *slot_ptr;
        if core::needs_reallocation(slot, min_size) {
            let old_data = slot.data;
            core::reset_slot_storage(slot);
            aom_free(old_data.cast());
            let new_data = aom_calloc(1, min_size).cast::<u8>();
            if new_data.is_null() {
                return -1;
            }
            core::commit_slot_storage(slot, new_data, min_size);
        }
        core::claim_slot(slot, slot_ptr.cast(), &mut *fb);
    }
    0
}

// SAFETY: caller guarantees `fb` is null or points to a valid
// `aom_codec_frame_buffer_t` whose non-null `priv_0` was previously returned by
// `av1_get_frame_buffer` on a still-live `InternalFrameBufferList`.
pub unsafe extern "C-unwind" fn av1_release_frame_buffer(
    _cb_priv: *mut ::core::ffi::c_void,
    fb: *mut aom_codec_frame_buffer_t,
) -> i32 {
    if fb.is_null() {
        return 0;
    }
    let int_fb = (*fb).priv_0.cast::<InternalFrameBuffer>();
    if !int_fb.is_null() {
        core::release_slot(&mut *int_fb);
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn empty_list() -> InternalFrameBufferList {
        InternalFrameBufferList {
            num_internal_frame_buffers: 0,
            int_fb: ::core::ptr::null_mut(),
        }
    }

    fn empty_fb() -> aom_codec_frame_buffer_t {
        aom_codec_frame_buffer_t {
            data: ::core::ptr::null_mut(),
            size: 0,
            priv_0: ::core::ptr::null_mut(),
        }
    }

    #[test]
    fn pool_alloc_reuse_grow_zero_and_free() {
        let mut list = empty_list();
        // SAFETY: exercises the internal frame buffer pool lifecycle on a local
        // `InternalFrameBufferList` with matching release and teardown calls.
        unsafe {
            assert_eq!(av1_alloc_internal_frame_buffers(&raw mut list), 0);
            assert_eq!(
                list.num_internal_frame_buffers,
                core::INTERNAL_FRAME_BUFFER_COUNT
            );
            assert!(!list.int_fb.is_null());

            let priv_ptr = (&raw mut list).cast::<::core::ffi::c_void>();
            let mut fb0 = empty_fb();
            let mut fb1 = empty_fb();

            // Claim two slots concurrently and fill them with non-zero patterns.
            assert_eq!(av1_get_frame_buffer(priv_ptr, 64, &raw mut fb0), 0);
            assert_eq!(av1_get_frame_buffer(priv_ptr, 128, &raw mut fb1), 0);
            assert_eq!(fb0.size, 64);
            assert_eq!(fb1.size, 128);
            assert_ne!(fb0.data, fb1.data);
            ::core::slice::from_raw_parts_mut(fb0.data, 64).fill(0xAA);
            ::core::slice::from_raw_parts_mut(fb1.data, 128).fill(0xBB);

            // Release slot 0 while slot 1 stays in use, then zero unused buffers.
            assert_eq!(av1_release_frame_buffer(priv_ptr, &raw mut fb0), 0);
            av1_zero_unused_internal_frame_buffers(&raw mut list);

            // Slot 1 (in use) must be untouched.
            assert!(::core::slice::from_raw_parts(fb1.data, 128)
                .iter()
                .all(|&b| b == 0xBB));

            // Reclaiming slot 0 with a smaller size reuses the same zeroed allocation.
            let prev_ptr = fb0.data;
            let mut fb0_reused = empty_fb();
            assert_eq!(av1_get_frame_buffer(priv_ptr, 32, &raw mut fb0_reused), 0);
            assert_eq!(fb0_reused.data, prev_ptr);
            assert_eq!(fb0_reused.size, 64);
            assert!(::core::slice::from_raw_parts(fb0_reused.data, 64)
                .iter()
                .all(|&b| b == 0));

            // Release and request a larger buffer to trigger reallocation.
            assert_eq!(av1_release_frame_buffer(priv_ptr, &raw mut fb0_reused), 0);
            let mut fb0_grown = empty_fb();
            assert_eq!(av1_get_frame_buffer(priv_ptr, 256, &raw mut fb0_grown), 0);
            assert_eq!(fb0_grown.size, 256);
            assert!(::core::slice::from_raw_parts(fb0_grown.data, 256)
                .iter()
                .all(|&b| b == 0));

            assert_eq!(av1_release_frame_buffer(priv_ptr, &raw mut fb0_grown), 0);
            assert_eq!(av1_release_frame_buffer(priv_ptr, &raw mut fb1), 0);
            av1_free_internal_frame_buffers(&raw mut list);
            assert!(list.int_fb.is_null());
            assert_eq!(list.num_internal_frame_buffers, 0);
        }
    }

    #[test]
    fn pool_exhaustion_null_priv_and_oversized_alloc_failure() {
        let mut list = empty_list();
        // SAFETY: tests error paths of the pool API on valid local storage and
        // releases all allocated buffers before returning.
        unsafe {
            let mut fb = empty_fb();
            assert_eq!(
                av1_get_frame_buffer(::core::ptr::null_mut(), 64, &raw mut fb),
                -1
            );

            assert_eq!(av1_alloc_internal_frame_buffers(&raw mut list), 0);
            let priv_ptr = (&raw mut list).cast::<::core::ffi::c_void>();

            // Oversized allocation fails cleanly without leaking or corrupting the slot.
            let mut big_fb = empty_fb();
            assert_eq!(
                av1_get_frame_buffer(priv_ptr, usize::MAX, &raw mut big_fb),
                -1
            );

            // Exhaust all slots, verify the next request fails, then release and reuse.
            let total = core::INTERNAL_FRAME_BUFFER_COUNT as usize;
            let mut claimed = Vec::with_capacity(total);
            for _ in 0..total {
                let mut slot_fb = empty_fb();
                assert_eq!(av1_get_frame_buffer(priv_ptr, 16, &raw mut slot_fb), 0);
                claimed.push(slot_fb);
            }
            let mut extra = empty_fb();
            assert_eq!(av1_get_frame_buffer(priv_ptr, 16, &raw mut extra), -1);

            for slot_fb in &mut claimed {
                assert_eq!(av1_release_frame_buffer(priv_ptr, slot_fb), 0);
            }
            assert_eq!(av1_get_frame_buffer(priv_ptr, 16, &raw mut extra), 0);
            assert_eq!(av1_release_frame_buffer(priv_ptr, &raw mut extra), 0);

            av1_free_internal_frame_buffers(&raw mut list);
        }
    }
}
