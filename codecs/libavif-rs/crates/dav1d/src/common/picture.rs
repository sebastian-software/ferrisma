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

// Mechanically translated from upstream/dav1d/src/picture.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::common::data::{dav1d_data_props_copy, dav1d_data_props_set_defaults};
use crate::common::log::dav1d_log;
use crate::common::mem::{dav1d_mem_pool_pop, dav1d_mem_pool_push};
use crate::common::r#ref::dav1d_ref_dec;
use crate::types::*;
use libc::{free, memset};

extern "C" {
    fn fprintf(_: *mut FILE, _: *const core::ffi::c_char, ...) -> i32;
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct pic_ctx_context {
    pub allocator: Dav1dPicAllocator,
    pub pic: Dav1dPicture,
    pub ref_0: Dav1dRef,
    pub extra_data: [*mut core::ffi::c_void; 0],
}
#[inline]
unsafe extern "C" fn dav1d_ref_init(
    ref_0: *mut Dav1dRef,
    ptr: *const core::ffi::c_void,
    free_callback: Option<unsafe extern "C" fn(*const u8, *mut core::ffi::c_void) -> ()>,
    user_data: *mut core::ffi::c_void,
    free_ref: i32,
) -> *mut Dav1dRef {
    (*ref_0).data = core::ptr::null_mut::<core::ffi::c_void>();
    (*ref_0).const_data = ptr;
    *&raw mut (*ref_0).ref_cnt = 1;
    (*ref_0).free_ref = free_ref;
    (*ref_0).free_callback = free_callback;
    (*ref_0).user_data = user_data;
    return ref_0;
}
#[inline]
unsafe extern "C" fn dav1d_ref_inc(ref_0: *mut Dav1dRef) {
    crate::platform::atomic_xadd_relaxed(&raw mut (*ref_0).ref_cnt, 1);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_dav1d_default_picture_alloc"
)]
pub unsafe extern "C" fn dav1d_default_picture_alloc(
    p: *mut Dav1dPicture,
    cookie: *mut core::ffi::c_void,
) -> i32 {
    let hbd: i32 = ((*p).p.bpc > 8) as i32;
    let aligned_w: i32 = (*p).p.w + 127 & !(127);
    let aligned_h: i32 = (*p).p.h + 127 & !(127);
    let has_chroma: i32 = ((*p).p.layout as u32 != DAV1D_PIXEL_LAYOUT_I400 as i32 as u32) as i32;
    let ss_ver: i32 = ((*p).p.layout as u32 == DAV1D_PIXEL_LAYOUT_I420 as i32 as u32) as i32;
    let ss_hor: i32 = ((*p).p.layout as u32 != DAV1D_PIXEL_LAYOUT_I444 as i32 as u32) as i32;
    let mut y_stride: isize = (aligned_w << hbd) as isize;
    let mut uv_stride: isize = if has_chroma != 0 {
        y_stride >> ss_hor
    } else {
        0 as isize
    };
    if y_stride & 1023 as isize == 0 {
        y_stride += DAV1D_PICTURE_ALIGNMENT as isize;
    }
    if uv_stride & 1023 as isize == 0 && has_chroma != 0 {
        uv_stride += DAV1D_PICTURE_ALIGNMENT as isize;
    }
    (*p).stride[0] = y_stride;
    (*p).stride[1] = uv_stride;
    let y_sz: usize = (y_stride * aligned_h as isize) as usize;
    let uv_sz: usize = (uv_stride * (aligned_h >> ss_ver) as isize) as usize;
    let pic_size: usize = y_sz.wrapping_add((2 as usize).wrapping_mul(uv_sz));
    let buf: *mut u8 = dav1d_mem_pool_pop(
        cookie as *mut Dav1dMemPool,
        pic_size.wrapping_add(DAV1D_PICTURE_ALIGNMENT as usize),
    ) as *mut u8;
    if buf.is_null() {
        return -12;
    }
    (*p).allocator_data = buf as *mut core::ffi::c_void;
    (*p).data[0] = buf as *mut core::ffi::c_void;
    (*p).data[1] = (if has_chroma != 0 {
        buf.offset(y_sz as isize)
    } else {
        0 as *mut u8
    }) as *mut core::ffi::c_void;
    (*p).data[2] = (if has_chroma != 0 {
        buf.offset(y_sz as isize).offset(uv_sz as isize)
    } else {
        0 as *mut u8
    }) as *mut core::ffi::c_void;
    return 0;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_dav1d_default_picture_release"
)]
pub unsafe extern "C" fn dav1d_default_picture_release(
    p: *mut Dav1dPicture,
    cookie: *mut core::ffi::c_void,
) {
    dav1d_mem_pool_push(cookie as *mut Dav1dMemPool, (*p).allocator_data);
}
unsafe extern "C" fn free_buffer(data: *const u8, user_data: *mut core::ffi::c_void) {
    let mut pic_ctx: *mut pic_ctx_context = data as *mut pic_ctx_context;
    ((*pic_ctx).allocator.release_picture_callback).expect("non-null function pointer")(
        &raw mut (*pic_ctx).pic,
        (*pic_ctx).allocator.cookie,
    );
    dav1d_mem_pool_push(
        user_data as *mut Dav1dMemPool,
        pic_ctx as *mut core::ffi::c_void,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_dav1d_picture_free_itut_t35"
)]
pub unsafe extern "C" fn dav1d_picture_free_itut_t35(
    data: *const u8,
    user_data: *mut core::ffi::c_void,
) {
    let mut itut_t35_ctx: *mut itut_t35_ctx_context = user_data as *mut itut_t35_ctx_context;
    let mut i: usize = 0 as usize;
    while i < (*itut_t35_ctx).n_itut_t35 {
        free((*((*itut_t35_ctx).itut_t35).offset(i as isize)).payload as *mut core::ffi::c_void);
        i = i.wrapping_add(1);
    }
    free((*itut_t35_ctx).itut_t35 as *mut core::ffi::c_void);
    free(itut_t35_ctx as *mut core::ffi::c_void);
}
unsafe extern "C" fn picture_alloc(
    c: *mut Dav1dContext,
    p: *mut Dav1dPicture,
    w: i32,
    h: i32,
    seq_hdr: *mut Dav1dSequenceHeader,
    seq_hdr_ref: *mut Dav1dRef,
    frame_hdr: *mut Dav1dFrameHeader,
    frame_hdr_ref: *mut Dav1dRef,
    bpc: i32,
    props: *const Dav1dDataProps,
    p_allocator: *mut Dav1dPicAllocator,
    extra_ptr: *mut *mut core::ffi::c_void,
) -> i32 {
    if !((*p).data[0]).is_null() {
        dav1d_log(
            c,
            b"Picture already allocated!\n\0" as *const u8 as *const core::ffi::c_char,
        );
        return -1;
    }
    if !(bpc > 0 && bpc <= 16) as i32 as core::ffi::c_long != 0 {
        crate::platform::assertion(
            (::core::mem::transmute::<[u8; 14], [core::ffi::c_char; 14]>(*b"picture_alloc\0"))
                .as_ptr(),
            b"picture.c\0" as *const u8 as *const core::ffi::c_char,
            122,
            b"bpc > 0 && bpc <= 16\0" as *const u8 as *const core::ffi::c_char,
        );
    } else {
    };
    let mut extra: usize = if (*c).n_fc > 1 as u32 {
        (::core::mem::size_of::<atomic_int>() as usize).wrapping_mul(2 as usize)
    } else {
        0 as usize
    };
    let mut pic_ctx: *mut pic_ctx_context = dav1d_mem_pool_pop(
        (*c).pic_ctx_pool,
        extra.wrapping_add(::core::mem::size_of::<pic_ctx_context>() as usize),
    ) as *mut pic_ctx_context;
    if pic_ctx.is_null() {
        return -12;
    }
    (*p).p.w = w;
    (*p).p.h = h;
    (*p).seq_hdr = seq_hdr;
    (*p).frame_hdr = frame_hdr;
    (*p).p.layout = (*seq_hdr).layout;
    (*p).p.bpc = bpc;
    dav1d_data_props_set_defaults(&raw mut (*p).m);
    let res: i32 = ((*p_allocator).alloc_picture_callback).expect("non-null function pointer")(
        p,
        (*p_allocator).cookie,
    ) as i32;
    if res < 0 {
        dav1d_mem_pool_push((*c).pic_ctx_pool, pic_ctx as *mut core::ffi::c_void);
        return res;
    }
    (*pic_ctx).allocator = *p_allocator;
    (*pic_ctx).pic = *p;
    (*p).ref_0 = dav1d_ref_init(
        &raw mut (*pic_ctx).ref_0,
        pic_ctx as *const core::ffi::c_void,
        Some(free_buffer),
        (*c).pic_ctx_pool as *mut core::ffi::c_void,
        0,
    ) as *mut Dav1dRef;
    (*p).seq_hdr_ref = seq_hdr_ref as *mut Dav1dRef;
    if !seq_hdr_ref.is_null() {
        dav1d_ref_inc(seq_hdr_ref);
    }
    (*p).frame_hdr_ref = frame_hdr_ref as *mut Dav1dRef;
    if !frame_hdr_ref.is_null() {
        dav1d_ref_inc(frame_hdr_ref);
    }
    if extra != 0 && !extra_ptr.is_null() {
        *extra_ptr = &raw mut (*pic_ctx).extra_data as *mut [*mut core::ffi::c_void; 0]
            as *mut core::ffi::c_void;
    }
    return 0;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_dav1d_picture_copy_props"
)]
pub unsafe extern "C" fn dav1d_picture_copy_props(
    p: *mut Dav1dPicture,
    content_light: *mut Dav1dContentLightLevel,
    content_light_ref: *mut Dav1dRef,
    mastering_display: *mut Dav1dMasteringDisplay,
    mastering_display_ref: *mut Dav1dRef,
    itut_t35: *mut Dav1dITUTT35,
    mut itut_t35_ref: *mut Dav1dRef,
    mut n_itut_t35: usize,
    props: *const Dav1dDataProps,
) {
    dav1d_data_props_copy(&raw mut (*p).m, props);
    dav1d_ref_dec(&raw mut (*p).content_light_ref);
    (*p).content_light_ref = content_light_ref as *mut Dav1dRef;
    (*p).content_light = content_light;
    if !content_light_ref.is_null() {
        dav1d_ref_inc(content_light_ref);
    }
    dav1d_ref_dec(&raw mut (*p).mastering_display_ref);
    (*p).mastering_display_ref = mastering_display_ref as *mut Dav1dRef;
    (*p).mastering_display = mastering_display;
    if !mastering_display_ref.is_null() {
        dav1d_ref_inc(mastering_display_ref);
    }
    dav1d_ref_dec(&raw mut (*p).itut_t35_ref);
    (*p).itut_t35_ref = itut_t35_ref as *mut Dav1dRef;
    (*p).itut_t35 = itut_t35;
    (*p).n_itut_t35 = n_itut_t35;
    if !itut_t35_ref.is_null() {
        dav1d_ref_inc(itut_t35_ref);
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_dav1d_thread_picture_alloc"
)]
pub unsafe extern "C" fn dav1d_thread_picture_alloc(
    c: *mut Dav1dContext,
    f: *mut Dav1dFrameContext,
    bpc: i32,
) -> i32 {
    let p: *mut Dav1dThreadPicture = &raw mut (*f).sr_cur;
    let res: i32 = picture_alloc(
        c,
        &raw mut (*p).p,
        (*(*f).frame_hdr).width[1],
        (*(*f).frame_hdr).height,
        (*f).seq_hdr,
        (*f).seq_hdr_ref,
        (*f).frame_hdr,
        (*f).frame_hdr_ref,
        bpc,
        &raw mut (*((*f).tile).offset(0)).data.m,
        &raw mut (*c).allocator,
        &raw mut (*p).progress as *mut *mut atomic_uint as *mut *mut core::ffi::c_void,
    ) as i32;
    if res != 0 {
        return res;
    }
    let flags_mask: i32 = if ((*(*f).frame_hdr).show_frame as i32 != 0
        || (*c).output_invisible_frames != 0)
        && (*c).max_spatial_id == (*(*f).frame_hdr).spatial_id as i32
    {
        0
    } else {
        PICTURE_FLAG_NEW_SEQUENCE as i32 as i32 | PICTURE_FLAG_NEW_OP_PARAMS_INFO as i32 as i32
    };
    (*p).flags = (*c).frame_flags;
    (*c).frame_flags =
        ::core::mem::transmute::<u32, PictureFlags>((*c).frame_flags as u32 & flags_mask as u32);
    (*p).visible = (*(*f).frame_hdr).show_frame as i32;
    (*p).showable = (*(*f).frame_hdr).showable_frame as i32;
    if (*p).visible != 0 {
        dav1d_picture_copy_props(
            &raw mut (*p).p,
            (*c).content_light,
            (*c).content_light_ref,
            (*c).mastering_display,
            (*c).mastering_display_ref,
            (*c).itut_t35,
            (*c).itut_t35_ref,
            (*c).n_itut_t35 as usize,
            &raw mut (*((*f).tile).offset(0)).data.m,
        );
        dav1d_ref_dec(&raw mut (*c).itut_t35_ref);
        (*c).itut_t35 = 0 as *mut Dav1dITUTT35;
        (*c).n_itut_t35 = 0;
    } else {
        dav1d_data_props_copy(&raw mut (*p).p.m, &raw mut (*((*f).tile).offset(0)).data.m);
    }
    if (*c).n_fc > 1 as u32 {
        *(&raw mut *((*p).progress).offset(0) as *mut atomic_uint) = 0 as u32;
        *(&raw mut *((*p).progress).offset(1) as *mut atomic_uint) = 0 as u32;
    }
    return res;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_dav1d_picture_alloc_copy"
)]
pub unsafe extern "C" fn dav1d_picture_alloc_copy(
    c: *mut Dav1dContext,
    dst: *mut Dav1dPicture,
    w: i32,
    src: *const Dav1dPicture,
) -> i32 {
    let pic_ctx: *mut pic_ctx_context = (*(*src).ref_0).const_data as *mut pic_ctx_context;
    let res: i32 = picture_alloc(
        c,
        dst,
        w,
        (*src).p.h,
        (*src).seq_hdr,
        (*src).seq_hdr_ref as *mut Dav1dRef,
        (*src).frame_hdr,
        (*src).frame_hdr_ref as *mut Dav1dRef,
        (*src).p.bpc,
        &(*src).m,
        &raw mut (*pic_ctx).allocator,
        0 as *mut *mut core::ffi::c_void,
    ) as i32;
    if res != 0 {
        return res;
    }
    dav1d_picture_copy_props(
        dst,
        (*src).content_light,
        (*src).content_light_ref as *mut Dav1dRef,
        (*src).mastering_display,
        (*src).mastering_display_ref as *mut Dav1dRef,
        (*src).itut_t35,
        (*src).itut_t35_ref as *mut Dav1dRef,
        (*src).n_itut_t35,
        &(*src).m,
    );
    return 0;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_dav1d_picture_ref")]
pub unsafe extern "C" fn dav1d_picture_ref(dst: *mut Dav1dPicture, src: *const Dav1dPicture) {
    if dst.is_null() as i32 as core::ffi::c_long != 0 {
        crate::platform::assertion(
            (::core::mem::transmute::<[u8; 18], [core::ffi::c_char; 18]>(*b"dav1d_picture_ref\0"))
                .as_ptr(),
            b"picture.c\0" as *const u8 as *const core::ffi::c_char,
            249,
            b"dst != NULL\0" as *const u8 as *const core::ffi::c_char,
        );
    } else {
    };
    if !((*dst).data[0]).is_null() as i32 as core::ffi::c_long != 0 {
        crate::platform::assertion(
            (::core::mem::transmute::<[u8; 18], [core::ffi::c_char; 18]>(*b"dav1d_picture_ref\0"))
                .as_ptr(),
            b"picture.c\0" as *const u8 as *const core::ffi::c_char,
            250,
            b"dst->data[0] == NULL\0" as *const u8 as *const core::ffi::c_char,
        );
    } else {
    };
    if src.is_null() as i32 as core::ffi::c_long != 0 {
        crate::platform::assertion(
            (::core::mem::transmute::<[u8; 18], [core::ffi::c_char; 18]>(*b"dav1d_picture_ref\0"))
                .as_ptr(),
            b"picture.c\0" as *const u8 as *const core::ffi::c_char,
            251,
            b"src != NULL\0" as *const u8 as *const core::ffi::c_char,
        );
    } else {
    };
    if !((*src).ref_0).is_null() {
        if ((*src).data[0]).is_null() as i32 as core::ffi::c_long != 0 {
            crate::platform::assertion(
                (::core::mem::transmute::<[u8; 18], [core::ffi::c_char; 18]>(
                    *b"dav1d_picture_ref\0",
                ))
                .as_ptr(),
                b"picture.c\0" as *const u8 as *const core::ffi::c_char,
                254,
                b"src->data[0] != NULL\0" as *const u8 as *const core::ffi::c_char,
            );
        } else {
        };
        dav1d_ref_inc((*src).ref_0 as *mut Dav1dRef);
    }
    if !((*src).frame_hdr_ref).is_null() {
        dav1d_ref_inc((*src).frame_hdr_ref as *mut Dav1dRef);
    }
    if !((*src).seq_hdr_ref).is_null() {
        dav1d_ref_inc((*src).seq_hdr_ref as *mut Dav1dRef);
    }
    if !((*src).m.user_data.ref_0).is_null() {
        dav1d_ref_inc((*src).m.user_data.ref_0 as *mut Dav1dRef);
    }
    if !((*src).content_light_ref).is_null() {
        dav1d_ref_inc((*src).content_light_ref as *mut Dav1dRef);
    }
    if !((*src).mastering_display_ref).is_null() {
        dav1d_ref_inc((*src).mastering_display_ref as *mut Dav1dRef);
    }
    if !((*src).itut_t35_ref).is_null() {
        dav1d_ref_inc((*src).itut_t35_ref as *mut Dav1dRef);
    }
    *dst = *src;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_dav1d_picture_move_ref"
)]
pub unsafe extern "C" fn dav1d_picture_move_ref(dst: *mut Dav1dPicture, src: *mut Dav1dPicture) {
    if dst.is_null() as i32 as core::ffi::c_long != 0 {
        crate::platform::assertion(
            (::core::mem::transmute::<[u8; 23], [core::ffi::c_char; 23]>(
                *b"dav1d_picture_move_ref\0",
            ))
            .as_ptr(),
            b"picture.c\0" as *const u8 as *const core::ffi::c_char,
            267,
            b"dst != NULL\0" as *const u8 as *const core::ffi::c_char,
        );
    } else {
    };
    if !((*dst).data[0]).is_null() as i32 as core::ffi::c_long != 0 {
        crate::platform::assertion(
            (::core::mem::transmute::<[u8; 23], [core::ffi::c_char; 23]>(
                *b"dav1d_picture_move_ref\0",
            ))
            .as_ptr(),
            b"picture.c\0" as *const u8 as *const core::ffi::c_char,
            268,
            b"dst->data[0] == NULL\0" as *const u8 as *const core::ffi::c_char,
        );
    } else {
    };
    if src.is_null() as i32 as core::ffi::c_long != 0 {
        crate::platform::assertion(
            (::core::mem::transmute::<[u8; 23], [core::ffi::c_char; 23]>(
                *b"dav1d_picture_move_ref\0",
            ))
            .as_ptr(),
            b"picture.c\0" as *const u8 as *const core::ffi::c_char,
            269,
            b"src != NULL\0" as *const u8 as *const core::ffi::c_char,
        );
    } else {
    };
    if !((*src).ref_0).is_null() {
        if ((*src).data[0]).is_null() as i32 as core::ffi::c_long != 0 {
            crate::platform::assertion(
                (::core::mem::transmute::<[u8; 23], [core::ffi::c_char; 23]>(
                    *b"dav1d_picture_move_ref\0",
                ))
                .as_ptr(),
                b"picture.c\0" as *const u8 as *const core::ffi::c_char,
                272,
                b"src->data[0] != NULL\0" as *const u8 as *const core::ffi::c_char,
            );
        } else {
        };
    }
    *dst = *src;
    memset(
        src as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<Dav1dPicture>() as usize,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_dav1d_thread_picture_ref"
)]
pub unsafe extern "C" fn dav1d_thread_picture_ref(
    dst: *mut Dav1dThreadPicture,
    src: *const Dav1dThreadPicture,
) {
    dav1d_picture_ref(&raw mut (*dst).p, &(*src).p);
    (*dst).visible = (*src).visible;
    (*dst).showable = (*src).showable;
    (*dst).progress = (*src).progress;
    (*dst).flags = (*src).flags;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_dav1d_thread_picture_move_ref"
)]
pub unsafe extern "C" fn dav1d_thread_picture_move_ref(
    dst: *mut Dav1dThreadPicture,
    src: *mut Dav1dThreadPicture,
) {
    dav1d_picture_move_ref(&raw mut (*dst).p, &raw mut (*src).p);
    (*dst).visible = (*src).visible;
    (*dst).showable = (*src).showable;
    (*dst).progress = (*src).progress;
    (*dst).flags = (*src).flags;
    memset(
        src as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<Dav1dThreadPicture>() as usize,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_dav1d_picture_unref_internal"
)]
pub unsafe extern "C" fn dav1d_picture_unref_internal(p: *mut Dav1dPicture) {
    if p.is_null() {
        #[cfg(debug_assertions)]
        crate::platform::validation_fail(
            b"p != ((void*)0)\0" as *const u8 as *const core::ffi::c_char,
            b"dav1d_picture_unref_internal\0" as *const u8 as *const core::ffi::c_char,
        );
        #[cfg(not(debug_assertions))]
        return;
    }
    if !((*p).ref_0).is_null() {
        if ((*p).data[0]).is_null() {
            #[cfg(debug_assertions)]
            crate::platform::validation_fail(
                b"p->data[0] != ((void*)0)\0" as *const u8 as *const core::ffi::c_char,
                b"dav1d_picture_unref_internal\0" as *const u8 as *const core::ffi::c_char,
            );
            #[cfg(not(debug_assertions))]
            return;
        }
        dav1d_ref_dec(&raw mut (*p).ref_0);
    }
    dav1d_ref_dec(&raw mut (*p).seq_hdr_ref);
    dav1d_ref_dec(&raw mut (*p).frame_hdr_ref);
    dav1d_ref_dec(&raw mut (*p).m.user_data.ref_0);
    dav1d_ref_dec(&raw mut (*p).content_light_ref);
    dav1d_ref_dec(&raw mut (*p).mastering_display_ref);
    dav1d_ref_dec(&raw mut (*p).itut_t35_ref);
    memset(
        p as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<Dav1dPicture>() as usize,
    );
    dav1d_data_props_set_defaults(&raw mut (*p).m);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_dav1d_thread_picture_unref"
)]
pub unsafe extern "C" fn dav1d_thread_picture_unref(p: *mut Dav1dThreadPicture) {
    dav1d_picture_unref_internal(&raw mut (*p).p);
    (*p).progress = 0 as *mut atomic_uint;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_dav1d_picture_get_event_flags"
)]
pub unsafe extern "C" fn dav1d_picture_get_event_flags(
    p: *const Dav1dThreadPicture,
) -> Dav1dEventFlags {
    if (*p).flags as u64 == 0 {
        return 0 as Dav1dEventFlags;
    }
    let mut flags: Dav1dEventFlags = 0 as Dav1dEventFlags;
    if (*p).flags as u32 & PICTURE_FLAG_NEW_SEQUENCE as i32 as u32 != 0 {
        flags = ::core::mem::transmute::<u32, Dav1dEventFlags>(
            flags as u32 | DAV1D_EVENT_FLAG_NEW_SEQUENCE as i32 as u32,
        );
    }
    if (*p).flags as u32 & PICTURE_FLAG_NEW_OP_PARAMS_INFO as i32 as u32 != 0 {
        flags = ::core::mem::transmute::<u32, Dav1dEventFlags>(
            flags as u32 | DAV1D_EVENT_FLAG_NEW_OP_PARAMS_INFO as i32 as u32,
        );
    }
    return flags;
}
