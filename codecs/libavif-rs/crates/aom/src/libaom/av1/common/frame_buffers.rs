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

use crate::aom_mem::aom_mem::{aom_calloc, aom_free};
use crate::types::*;

#[forbid(unsafe_code)]
mod core {
    use ::core::ffi::CStr;
    use ::core::mem::MaybeUninit;

    use crate::platform::c_assert;
    use crate::types::{
        aom_codec_frame_buffer_t, InternalFrameBuffer, InternalFrameBufferList,
        AOM_MAXIMUM_REF_BUFFERS, AOM_MAXIMUM_WORK_BUFFERS,
    };

    pub(super) const INTERNAL_FRAME_BUFFER_COUNT: i32 =
        AOM_MAXIMUM_REF_BUFFERS + AOM_MAXIMUM_WORK_BUFFERS;

    #[inline]
    pub(super) fn assert_list_non_null(is_null: bool, line: u32, func: &CStr) {
        c_assert!(
            !is_null,
            c"list != NULL",
            c"upstream/aom/av1/common/frame_buffers.c",
            line,
            func
        );
    }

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
    pub(super) fn claim_slot(slot: &mut InternalFrameBuffer, fb: &mut aom_codec_frame_buffer_t) {
        fb.data = slot.data;
        fb.size = slot.size;
        slot.in_use = 1;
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

use ::core::ptr::{null_mut as nm, replace};
use ::core::slice::{from_raw_parts as sl, from_raw_parts_mut as slm};

// SAFETY: caller guarantees `list` points to a valid `InternalFrameBufferList`
// (either zero-initialized or previously allocated by this module).
pub unsafe extern "C-unwind" fn av1_alloc_internal_frame_buffers(
    list: *mut InternalFrameBufferList,
) -> i32 {
    core::assert_list_non_null(list.is_null(), 18, c"av1_alloc_internal_frame_buffers");
    av1_free_internal_frame_buffers(list);
    let n = core::INTERNAL_FRAME_BUFFER_COUNT;
    let p = aom_calloc(n as usize, ::core::mem::size_of::<InternalFrameBuffer>()).cast();
    core::finish_pool_alloc(&mut *list, p, n)
}

// SAFETY: caller guarantees `list` points to a valid `InternalFrameBufferList`
// whose `int_fb` pointer is either null or an `aom_calloc`-allocated array of
// at least `num_internal_frame_buffers` entries whose non-null `data` pointers
// were allocated by `aom_calloc`.
pub unsafe extern "C-unwind" fn av1_free_internal_frame_buffers(
    list: *mut InternalFrameBufferList,
) {
    core::assert_list_non_null(list.is_null(), 35, c"av1_free_internal_frame_buffers");
    let (b, n) = (
        (*list).int_fb,
        core::slot_count((*list).num_internal_frame_buffers),
    );
    core::clear_list_metadata(&mut *list);
    if !b.is_null() {
        slm(b, n)
            .iter_mut()
            .for_each(|s| aom_free(replace(&mut s.data, nm()).cast()));
        aom_free(b.cast());
    }
}

// SAFETY: caller guarantees `list` points to a valid `InternalFrameBufferList`
// whose `int_fb` array holds at least `num_internal_frame_buffers` entries and
// every unused entry's non-null `data` pointer covers `size` writable bytes.
pub unsafe extern "C-unwind" fn av1_zero_unused_internal_frame_buffers(
    list: *mut InternalFrameBufferList,
) {
    core::assert_list_non_null(
        list.is_null(),
        49,
        c"av1_zero_unused_internal_frame_buffers",
    );
    let (b, n) = (
        (*list).int_fb,
        core::slot_count((*list).num_internal_frame_buffers),
    );
    if n > 0 && !b.is_null() {
        for s in sl(b, n)
            .iter()
            .filter(|s| core::slot_is_unused_with_buffer(s))
        {
            core::zero_frame_buffer_bytes(slm(s.data.cast(), s.size));
        }
    }
}

// SAFETY: caller guarantees `cb_priv` is either null or points to a live
// `InternalFrameBufferList` whose `int_fb` array holds at least
// `num_internal_frame_buffers` entries, and `fb` is valid for writes when
// non-null and does not alias `cb_priv` or its `int_fb` array.
pub unsafe extern "C-unwind" fn av1_get_frame_buffer(
    cb: *mut ::core::ffi::c_void,
    sz: usize,
    fb: *mut aom_codec_frame_buffer_t,
) -> i32 {
    let (Some(l), Some(fb)) = (cb.cast::<InternalFrameBufferList>().as_ref(), fb.as_mut()) else {
        return -1;
    };
    let (b, n) = (l.int_fb, core::slot_count(l.num_internal_frame_buffers));
    let Some(i) = (n > 0 && !b.is_null())
        .then(|| core::find_free_slot(sl(b, n)))
        .flatten()
    else {
        return -1;
    };
    let sp = b.add(i);
    let slot = &mut *sp;
    if core::needs_reallocation(slot, sz) {
        aom_free(replace(&mut slot.data, nm()).cast());
        core::reset_slot_storage(slot);
        let nd = aom_calloc(1, sz).cast::<u8>();
        if nd.is_null() {
            return -1;
        }
        core::commit_slot_storage(slot, nd, sz);
    }
    core::claim_slot(slot, fb);
    fb.priv_0 = sp.cast();
    0
}

// SAFETY: caller guarantees `fb` is null or points to a valid
// `aom_codec_frame_buffer_t` whose non-null `priv_0` was previously returned by
// `av1_get_frame_buffer` on a still-live `InternalFrameBufferList`.
pub unsafe extern "C-unwind" fn av1_release_frame_buffer(
    _cb: *mut ::core::ffi::c_void,
    fb: *mut aom_codec_frame_buffer_t,
) -> i32 {
    fb.as_ref()
        .and_then(|f| f.priv_0.cast::<InternalFrameBuffer>().as_mut())
        .map(core::release_slot);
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

    #[test]
    fn negative_count_and_null_fb_are_rejected_safely() {
        assert_eq!(core::slot_count(-1), 0);
        assert_eq!(core::slot_count(i32::MIN), 0);

        let mut list = InternalFrameBufferList {
            num_internal_frame_buffers: -5,
            int_fb: ::core::ptr::null_mut(),
        };
        let mut fb = empty_fb();
        // SAFETY: exercises negative slot count and null `fb` defensive paths.
        unsafe {
            let priv_ptr = (&raw mut list).cast::<::core::ffi::c_void>();
            assert_eq!(av1_get_frame_buffer(priv_ptr, 64, &raw mut fb), -1);
            assert_eq!(
                av1_get_frame_buffer(priv_ptr, 64, ::core::ptr::null_mut()),
                -1
            );
            assert_eq!(
                av1_release_frame_buffer(priv_ptr, ::core::ptr::null_mut()),
                0
            );
            av1_zero_unused_internal_frame_buffers(&raw mut list);
            av1_free_internal_frame_buffers(&raw mut list);
        }
    }
}
