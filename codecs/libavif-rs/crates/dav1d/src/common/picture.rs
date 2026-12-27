/*
 * Copyright © 2018, VideoLAN and dav1d authors
 * Copyright © 2018, Two Orioles, LLC
 * All rights reserved.
 *
 * Redistribution and use in source and binary forms, with or without
 * modification, are permitted provided that the following conditions are met:
 *
 * 1. Redistributions of source code must retain the above copyright notice, this
 *    list of conditions and the following disclaimer.
 *
 * 2. Redistributions in binary form must reproduce the above copyright notice,
 *    this list of conditions and the following disclaimer in the documentation
 *    and/or other materials provided with the distribution.
 *
 * THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS" AND
 * ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE IMPLIED
 * WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
 * DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT OWNER OR CONTRIBUTORS BE LIABLE FOR
 * ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES
 * (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES;
 * LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND
 * ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT
 * (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE OF THIS
 * SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
 */

// Ported from upstream/dav1d/src/picture.c.

use core::ffi::c_void;
use core::{mem, ptr};

use libc::free;

use crate::common::log::log;
use crate::common::mem::{dav1d_mem_pool_pop, dav1d_mem_pool_push};
use crate::common::r#ref::{dav1d_ref_dec, dav1d_ref_inc, dav1d_ref_init};
use crate::types::*;

/// What a picture needs until its last reference is gone
#[repr(C)]
struct PictureContext {
    ref_0: Dav1dRef,
    buffer_pool: *mut Dav1dMemPool,
    buffer: *mut c_void,
    /// How far the threads of the frame are, for several frames at once
    progress: [atomic_uint; 2],
}

/// Gets memory for the planes. The size and the format must be set.
unsafe fn alloc_planes(p: *mut Dav1dPicture, pool: *mut Dav1dMemPool) -> *mut c_void {
    let Dav1dPictureParameters { w, h, layout, bpc } = (*p).p;
    let width = (w as usize).next_multiple_of(128);
    let height = (h as usize).next_multiple_of(128);
    let has_chroma = layout != DAV1D_PIXEL_LAYOUT_I400;
    let ss_ver = u32::from(layout == DAV1D_PIXEL_LAYOUT_I420);
    let ss_hor = u32::from(layout != DAV1D_PIXEL_LAYOUT_I444);
    // Rows with a distance of a power of two would compete for the same lines of the cache.
    let pad = |stride: usize| match stride % 1024 {
        0 => stride + DAV1D_PICTURE_ALIGNMENT as usize,
        _ => stride,
    };
    let bytes = width << u32::from(bpc > 8);
    let luma_stride = pad(bytes);
    let chroma_stride = if has_chroma { pad(bytes >> ss_hor) } else { 0 };
    let luma_size = luma_stride * height;
    let chroma_size = chroma_stride * (height >> ss_ver);
    // The SIMD code can read a bit more than the last row.
    let size = luma_size + 2 * chroma_size + DAV1D_PICTURE_ALIGNMENT as usize;
    let buffer = dav1d_mem_pool_pop(pool, size);
    if !buffer.is_null() {
        let chroma = |offset: usize| match has_chroma {
            true => buffer.byte_add(offset),
            false => ptr::null_mut(),
        };
        (*p).stride = [luma_stride as isize, chroma_stride as isize];
        (*p).data = [buffer, chroma(luma_size), chroma(luma_size + chroma_size)];
    }
    buffer
}

unsafe fn free_picture(context: *const u8, pool: *mut c_void) {
    let context = context.cast::<PictureContext>().cast_mut();
    dav1d_mem_pool_push((*context).buffer_pool, (*context).buffer);
    dav1d_mem_pool_push(pool.cast(), context.cast());
}

pub(crate) unsafe fn dav1d_picture_free_itut_t35(_: *const u8, context: *mut c_void) {
    let context = context.cast::<itut_t35_ctx_context>();
    for index in 0..(*context).n_itut_t35 {
        free((*(*context).itut_t35.add(index)).payload.cast());
    }
    free((*context).itut_t35.cast());
    free(context.cast());
}

unsafe fn inc(ref_0: *mut Dav1dRef) -> *mut Dav1dRef {
    if !ref_0.is_null() {
        dav1d_ref_inc(ref_0);
    }
    ref_0
}

unsafe fn picture_alloc(
    c: *mut Dav1dContext,
    p: *mut Dav1dPicture,
    (w, h, bpc): (i32, i32, i32),
    (seq_hdr, seq_hdr_ref): (*mut Dav1dSequenceHeader, *mut Dav1dRef),
    (frame_hdr, frame_hdr_ref): (*mut Dav1dFrameHeader, *mut Dav1dRef),
) -> Result<*mut PictureContext, i32> {
    if !(*p).data[0].is_null() {
        log(c, format_args!("Picture already allocated!\n"));
        return Err(-1);
    }
    debug_assert!(bpc > 0 && bpc <= 16);
    let context =
        dav1d_mem_pool_pop((*c).pic_ctx_pool, size_of::<PictureContext>()).cast::<PictureContext>();
    if context.is_null() {
        return Err(-libc::ENOMEM);
    }
    (*p).p = Dav1dPictureParameters {
        w,
        h,
        layout: (*seq_hdr).layout,
        bpc,
    };
    (*p).seq_hdr = seq_hdr;
    (*p).frame_hdr = frame_hdr;
    (*p).timestamp = NO_TIMESTAMP;
    let buffer = alloc_planes(p, (*c).picture_pool);
    if buffer.is_null() {
        dav1d_mem_pool_push((*c).pic_ctx_pool, context.cast());
        return Err(-libc::ENOMEM);
    }
    (*context).buffer_pool = (*c).picture_pool;
    (*context).buffer = buffer;
    let ref_0 = &raw mut (*context).ref_0;
    (*p).ref_0 = dav1d_ref_init(
        ref_0,
        context.cast(),
        free_picture,
        (*c).pic_ctx_pool.cast(),
    );
    (*p).seq_hdr_ref = inc(seq_hdr_ref);
    (*p).frame_hdr_ref = inc(frame_hdr_ref);
    Ok(context)
}

/// The metadata of the stream that is current for a picture
pub(crate) struct Metadata {
    pub light: (*mut Dav1dContentLightLevel, *mut Dav1dRef),
    pub mastering: (*mut Dav1dMasteringDisplay, *mut Dav1dRef),
    pub t35: (*mut Dav1dITUTT35, *mut Dav1dRef),
    pub t35_count: usize,
}

impl Metadata {
    pub unsafe fn of_stream(c: *const Dav1dContext) -> Self {
        Self {
            light: ((*c).content_light, (*c).content_light_ref),
            mastering: ((*c).mastering_display, (*c).mastering_display_ref),
            t35: ((*c).itut_t35, (*c).itut_t35_ref),
            t35_count: (*c).n_itut_t35 as usize,
        }
    }

    unsafe fn of_picture(p: *const Dav1dPicture) -> Self {
        Self {
            light: ((*p).content_light, (*p).content_light_ref),
            mastering: ((*p).mastering_display, (*p).mastering_display_ref),
            t35: ((*p).itut_t35, (*p).itut_t35_ref),
            t35_count: (*p).n_itut_t35,
        }
    }
}

pub(crate) unsafe fn dav1d_picture_copy_props(
    p: *mut Dav1dPicture,
    metadata: Metadata,
    timestamp: i64,
) {
    (*p).timestamp = timestamp;
    dav1d_ref_dec(&raw mut (*p).content_light_ref);
    (*p).content_light = metadata.light.0;
    (*p).content_light_ref = inc(metadata.light.1);
    dav1d_ref_dec(&raw mut (*p).mastering_display_ref);
    (*p).mastering_display = metadata.mastering.0;
    (*p).mastering_display_ref = inc(metadata.mastering.1);
    dav1d_ref_dec(&raw mut (*p).itut_t35_ref);
    (*p).itut_t35 = metadata.t35.0;
    (*p).itut_t35_ref = inc(metadata.t35.1);
    (*p).n_itut_t35 = metadata.t35_count;
}

pub(crate) unsafe fn dav1d_thread_picture_alloc(
    c: *mut Dav1dContext,
    f: *mut Dav1dFrameContext,
    bpc: i32,
) -> i32 {
    let p = &raw mut (*f).sr_cur;
    let header = (*f).frame_hdr;
    let size = ((*header).width[1], (*header).height, bpc);
    let sequence = ((*f).seq_hdr, (*f).seq_hdr_ref);
    let frame = ((*f).frame_hdr, (*f).frame_hdr_ref);
    let context = match picture_alloc(c, &raw mut (*p).p, size, sequence, frame) {
        Ok(context) => context,
        Err(error) => return error,
    };
    let is_shown = (*header).show_frame != 0;
    let is_output = (is_shown || (*c).output_invisible_frames != 0)
        && (*c).max_spatial_id == i32::from((*header).spatial_id);
    (*p).flags = (*c).frame_flags;
    (*c).frame_flags &= match is_output {
        true => 0,
        false => PICTURE_FLAG_NEW_SEQUENCE | PICTURE_FLAG_NEW_OP_PARAMS_INFO,
    };
    (*p).visible = is_shown.into();
    (*p).showable = (*header).showable_frame.into();
    let timestamp = (*(*f).tile).data.timestamp;
    if is_shown {
        dav1d_picture_copy_props(&raw mut (*p).p, Metadata::of_stream(c), timestamp);
        dav1d_ref_dec(&raw mut (*c).itut_t35_ref);
        (*c).itut_t35 = ptr::null_mut();
        (*c).n_itut_t35 = 0;
    } else {
        (*p).p.timestamp = timestamp;
    }
    if (*c).n_fc > 1 {
        (*context).progress = [0; 2];
        (*p).progress = (&raw mut (*context).progress).cast();
    }
    0
}

/// Gets memory for a picture with the size, the headers and the metadata of another one.
pub(crate) unsafe fn dav1d_picture_alloc_copy(
    c: *mut Dav1dContext,
    dst: *mut Dav1dPicture,
    w: i32,
    src: *const Dav1dPicture,
) -> i32 {
    let size = (w, (*src).p.h, (*src).p.bpc);
    let sequence = ((*src).seq_hdr, (*src).seq_hdr_ref);
    let frame = ((*src).frame_hdr, (*src).frame_hdr_ref);
    if let Err(error) = picture_alloc(c, dst, size, sequence, frame) {
        return error;
    }
    dav1d_picture_copy_props(dst, Metadata::of_picture(src), (*src).timestamp);
    0
}

/// `dst` must be empty, or it leaks.
pub(crate) unsafe fn dav1d_picture_ref(dst: *mut Dav1dPicture, src: *const Dav1dPicture) {
    debug_assert!((*dst).data[0].is_null());
    debug_assert!((*src).ref_0.is_null() || !(*src).data[0].is_null());
    for ref_0 in [
        (*src).ref_0,
        (*src).frame_hdr_ref,
        (*src).seq_hdr_ref,
        (*src).content_light_ref,
        (*src).mastering_display_ref,
        (*src).itut_t35_ref,
    ] {
        inc(ref_0);
    }
    *dst = *src;
}

/// `dst` must be empty, or it leaks.
pub(crate) unsafe fn dav1d_picture_move_ref(dst: *mut Dav1dPicture, src: *mut Dav1dPicture) {
    debug_assert!((*dst).data[0].is_null());
    debug_assert!((*src).ref_0.is_null() || !(*src).data[0].is_null());
    *dst = src.replace(mem::zeroed());
}

pub(crate) unsafe fn dav1d_thread_picture_ref(
    dst: *mut Dav1dThreadPicture,
    src: *const Dav1dThreadPicture,
) {
    dav1d_picture_ref(&raw mut (*dst).p, &raw const (*src).p);
    *dst = *src;
}

pub(crate) unsafe fn dav1d_thread_picture_move_ref(
    dst: *mut Dav1dThreadPicture,
    src: *mut Dav1dThreadPicture,
) {
    debug_assert!((*dst).p.data[0].is_null());
    *dst = src.replace(mem::zeroed());
}

pub(crate) unsafe fn dav1d_picture_unref(p: *mut Dav1dPicture) {
    debug_assert!((*p).ref_0.is_null() || !(*p).data[0].is_null());
    dav1d_ref_dec(&raw mut (*p).ref_0);
    dav1d_ref_dec(&raw mut (*p).seq_hdr_ref);
    dav1d_ref_dec(&raw mut (*p).frame_hdr_ref);
    dav1d_ref_dec(&raw mut (*p).content_light_ref);
    dav1d_ref_dec(&raw mut (*p).mastering_display_ref);
    dav1d_ref_dec(&raw mut (*p).itut_t35_ref);
    *p = mem::zeroed();
    (*p).timestamp = NO_TIMESTAMP;
}

pub(crate) unsafe fn dav1d_thread_picture_unref(p: *mut Dav1dThreadPicture) {
    dav1d_picture_unref(&raw mut (*p).p);
    (*p).progress = ptr::null_mut();
}

pub(crate) unsafe fn dav1d_picture_get_event_flags(
    p: *const Dav1dThreadPicture,
) -> Dav1dEventFlags {
    let mut flags = 0;
    if (*p).flags & PICTURE_FLAG_NEW_SEQUENCE != 0 {
        flags |= DAV1D_EVENT_FLAG_NEW_SEQUENCE;
    }
    if (*p).flags & PICTURE_FLAG_NEW_OP_PARAMS_INFO != 0 {
        flags |= DAV1D_EVENT_FLAG_NEW_OP_PARAMS_INFO;
    }
    flags
}
