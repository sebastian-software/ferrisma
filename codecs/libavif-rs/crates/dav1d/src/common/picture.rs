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

#![forbid(unsafe_code)]

use core::ffi::c_void;
use core::{mem, ptr};

use crate::common::mem::MemPool;
use crate::common::r#ref::Dav1dRef;
use crate::decoder::Logger;
use crate::types::*;

impl Dav1dPicture {
    pub(crate) const EMPTY: Self = Self {
        seq_hdr: ptr::null_mut(),
        frame_hdr: ptr::null_mut(),
        data: [ptr::null_mut(); 3],
        stride: [0; 2],
        p: Dav1dPictureParameters {
            w: 0,
            h: 0,
            layout: DAV1D_PIXEL_LAYOUT_I400,
            bpc: 0,
        },
        timestamp: NO_TIMESTAMP,
        content_light: ptr::null_mut(),
        mastering_display: ptr::null_mut(),
        frame_hdr_ref: None,
        seq_hdr_ref: None,
        content_light_ref: None,
        mastering_display_ref: None,
        itut_t35_ref: None,
        ref_0: None,
    };
}

impl Dav1dThreadPicture {
    pub(crate) const EMPTY: Self = Self {
        p: Dav1dPicture::EMPTY,
        visible: 0,
        showable: 0,
        flags: 0,
    };
}

struct AllocatedPlanes {
    ref_0: Dav1dRef,
    data: [*mut c_void; 3],
    stride: [isize; 2],
}

/// Computes aligned plane strides and total size matching upstream dav1d's
/// `dav1d_default_picture_alloc`, returning `(luma_stride, chroma_stride, luma_size,
/// chroma_size, total_size)`.
fn plane_layout(params: Dav1dPictureParameters) -> Option<(usize, usize, usize, usize, usize)> {
    let w = usize::try_from(params.w).ok()?;
    let h = usize::try_from(params.h).ok()?;
    let width = w.checked_next_multiple_of(128)?;
    let height = h.checked_next_multiple_of(128)?;
    let has_chroma = params.layout != DAV1D_PIXEL_LAYOUT_I400;
    let ss_ver = u32::from(params.layout == DAV1D_PIXEL_LAYOUT_I420);
    let ss_hor = u32::from(params.layout != DAV1D_PIXEL_LAYOUT_I444);
    let align = DAV1D_PICTURE_ALIGNMENT as usize;
    // Rows with a distance of a power of two would compete for the same lines of the cache.
    let pad = |stride: usize| -> Option<usize> {
        match stride % 1024 {
            0 => stride.checked_add(align),
            _ => Some(stride),
        }
    };
    let bytes = width.checked_shl(u32::from(params.bpc > 8))?;
    let luma_stride = pad(bytes)?;
    let chroma_stride = if has_chroma { pad(bytes >> ss_hor)? } else { 0 };
    let luma_size = luma_stride.checked_mul(height)?;
    let chroma_size = chroma_stride.checked_mul(height >> ss_ver)?;
    // The SIMD code can read a bit more than the last row.
    let total_size = luma_size
        .checked_add(chroma_size.checked_mul(2)?)?
        .checked_add(align)?;
    if isize::try_from(luma_stride).is_err() || isize::try_from(chroma_stride).is_err() {
        return None;
    }
    Some((
        luma_stride,
        chroma_stride,
        luma_size,
        chroma_size,
        total_size,
    ))
}

/// Narrowly borrowed picture allocator fields from `Dav1dContext`.
///
/// Passing only these fields avoids forming `&Dav1dContext` across scheduler fields
/// (`task_thread`) that worker threads may mutate concurrently.
pub(crate) struct PictureAllocator<'a> {
    pub pool: &'a Option<MemPool>,
    pub logger: &'a Option<Logger>,
}

/// Narrowly borrowed stream fields from `Dav1dContext` for [`dav1d_thread_picture_alloc`].
pub(crate) struct ThreadPictureStream<'a> {
    pub alloc: PictureAllocator<'a>,
    pub output_invisible_frames: i32,
    pub max_spatial_id: i32,
    pub frame_flags: &'a mut PictureFlags,
    pub content_light: *mut Dav1dContentLightLevel,
    pub content_light_ref: &'a Option<Dav1dRef>,
    pub mastering_display: *mut Dav1dMasteringDisplay,
    pub mastering_display_ref: &'a Option<Dav1dRef>,
    pub itut_t35_ref: &'a mut Option<Dav1dRef>,
}

/// Narrowly borrowed frame fields from `Dav1dFrameContext` for [`dav1d_thread_picture_alloc`].
pub(crate) struct ThreadPictureFrame<'a> {
    pub sr_cur: &'a mut Dav1dThreadPicture,
    pub seq_hdr: *mut Dav1dSequenceHeader,
    pub seq_hdr_ref: &'a Option<Dav1dRef>,
    pub frame_hdr: *mut Dav1dFrameHeader,
    pub frame_hdr_ref: &'a Option<Dav1dRef>,
}

/// Allocates 64-byte-aligned plane memory from `pool` for `params`.
fn alloc_planes(params: Dav1dPictureParameters, pool: &MemPool) -> Option<AllocatedPlanes> {
    let (luma_stride, chroma_stride, luma_size, chroma_size, total_size) = plane_layout(params)?;
    let ref_0 = Dav1dRef::create_using_pool(pool, total_size)?;
    let base = ref_0.as_mut_ptr();
    let has_chroma = params.layout != DAV1D_PIXEL_LAYOUT_I400;
    let chroma = |offset: usize| match has_chroma {
        true => base.wrapping_byte_add(offset),
        false => ptr::null_mut(),
    };
    Some(AllocatedPlanes {
        ref_0,
        data: [base, chroma(luma_size), chroma(luma_size + chroma_size)],
        stride: [luma_stride as isize, chroma_stride as isize],
    })
}

fn picture_alloc(
    alloc: PictureAllocator<'_>,
    p: &mut Dav1dPicture,
    params: Dav1dPictureParameters,
    (seq_hdr, seq_hdr_ref): (*mut Dav1dSequenceHeader, &Option<Dav1dRef>),
    (frame_hdr, frame_hdr_ref): (*mut Dav1dFrameHeader, &Option<Dav1dRef>),
) -> Result<(), i32> {
    if !p.data[0].is_null() {
        if let Some(logger) = alloc.logger {
            logger("Picture already allocated!\n");
        }
        return Err(-1);
    }
    debug_assert!(params.bpc > 0 && params.bpc <= 16);
    let pool = alloc.pool.as_ref().ok_or(-libc::ENOMEM)?;
    let planes = alloc_planes(params, pool).ok_or(-libc::ENOMEM)?;

    p.p = params;
    p.data = planes.data;
    p.stride = planes.stride;
    p.ref_0 = Some(planes.ref_0);
    p.seq_hdr = seq_hdr;
    p.seq_hdr_ref = seq_hdr_ref.clone();
    p.frame_hdr = frame_hdr;
    p.frame_hdr_ref = frame_hdr_ref.clone();
    p.timestamp = NO_TIMESTAMP;
    Ok(())
}

/// The metadata of the stream that is current for a picture.
pub(crate) struct Metadata {
    pub light: (*mut Dav1dContentLightLevel, Option<Dav1dRef>),
    pub mastering: (*mut Dav1dMasteringDisplay, Option<Dav1dRef>),
    pub t35_ref: Option<Dav1dRef>,
}

impl Metadata {
    pub(crate) fn from_stream_fields(
        content_light: *mut Dav1dContentLightLevel,
        content_light_ref: &Option<Dav1dRef>,
        mastering_display: *mut Dav1dMasteringDisplay,
        mastering_display_ref: &Option<Dav1dRef>,
        itut_t35_ref: &Option<Dav1dRef>,
    ) -> Self {
        Self {
            light: (content_light, content_light_ref.clone()),
            mastering: (mastering_display, mastering_display_ref.clone()),
            t35_ref: itut_t35_ref.clone(),
        }
    }

    fn of_picture(p: &Dav1dPicture) -> Self {
        Self {
            light: (p.content_light, p.content_light_ref.clone()),
            mastering: (p.mastering_display, p.mastering_display_ref.clone()),
            t35_ref: p.itut_t35_ref.clone(),
        }
    }
}

pub(crate) fn dav1d_picture_copy_props(p: &mut Dav1dPicture, metadata: Metadata, timestamp: i64) {
    p.timestamp = timestamp;
    p.content_light = metadata.light.0;
    p.content_light_ref = metadata.light.1;
    p.mastering_display = metadata.mastering.0;
    p.mastering_display_ref = metadata.mastering.1;
    p.itut_t35_ref = metadata.t35_ref;
}

pub(crate) fn dav1d_thread_picture_alloc(
    stream: ThreadPictureStream<'_>,
    frame: ThreadPictureFrame<'_>,
    header: &Dav1dFrameHeader,
    layout: Dav1dPixelLayout,
    timestamp: i64,
    bpc: i32,
) -> i32 {
    let params = Dav1dPictureParameters {
        w: header.width[1],
        h: header.height,
        layout,
        bpc,
    };
    let sequence = (frame.seq_hdr, frame.seq_hdr_ref);
    let frame_hdr = (frame.frame_hdr, frame.frame_hdr_ref);
    if let Err(error) = picture_alloc(
        stream.alloc,
        &mut frame.sr_cur.p,
        params,
        sequence,
        frame_hdr,
    ) {
        return error;
    }
    let is_shown = header.show_frame != 0;
    let is_output = (is_shown || stream.output_invisible_frames != 0)
        && stream.max_spatial_id == i32::from(header.spatial_id);
    frame.sr_cur.flags = *stream.frame_flags;
    *stream.frame_flags &= match is_output {
        true => 0,
        false => PICTURE_FLAG_NEW_SEQUENCE | PICTURE_FLAG_NEW_OP_PARAMS_INFO,
    };
    frame.sr_cur.visible = is_shown.into();
    frame.sr_cur.showable = header.showable_frame.into();
    if is_shown {
        let metadata = Metadata::from_stream_fields(
            stream.content_light,
            stream.content_light_ref,
            stream.mastering_display,
            stream.mastering_display_ref,
            stream.itut_t35_ref,
        );
        dav1d_picture_copy_props(&mut frame.sr_cur.p, metadata, timestamp);
        *stream.itut_t35_ref = None;
    } else {
        frame.sr_cur.p.timestamp = timestamp;
    }
    0
}

/// Gets memory for a picture with the size, the headers and the metadata of another one.
pub(crate) fn dav1d_picture_alloc_copy(
    alloc: PictureAllocator<'_>,
    dst: &mut Dav1dPicture,
    w: i32,
    src: &Dav1dPicture,
) -> i32 {
    let params = Dav1dPictureParameters {
        w,
        h: src.p.h,
        layout: src.p.layout,
        bpc: src.p.bpc,
    };
    let sequence = (src.seq_hdr, &src.seq_hdr_ref);
    let frame = (src.frame_hdr, &src.frame_hdr_ref);
    if let Err(error) = picture_alloc(alloc, dst, params, sequence, frame) {
        return error;
    }
    dav1d_picture_copy_props(dst, Metadata::of_picture(src), src.timestamp);
    0
}

/// Shares `src`'s references into an empty `dst`.
pub(crate) fn dav1d_picture_ref(dst: &mut Dav1dPicture, src: &Dav1dPicture) {
    debug_assert!(dst.data[0].is_null());
    debug_assert!(src.ref_0.is_none() || !src.data[0].is_null());
    *dst = src.clone();
}

/// Moves `src` into an empty `dst`, resetting `src` to [`Dav1dPicture::EMPTY`].
pub(crate) fn dav1d_picture_move_ref(dst: &mut Dav1dPicture, src: &mut Dav1dPicture) {
    debug_assert!(dst.data[0].is_null());
    debug_assert!(src.ref_0.is_none() || !src.data[0].is_null());
    *dst = mem::replace(src, Dav1dPicture::EMPTY);
}

pub(crate) fn dav1d_thread_picture_ref(dst: &mut Dav1dThreadPicture, src: &Dav1dThreadPicture) {
    debug_assert!(dst.p.data[0].is_null());
    debug_assert!(src.p.ref_0.is_none() || !src.p.data[0].is_null());
    *dst = src.clone();
}

pub(crate) fn dav1d_thread_picture_move_ref(
    dst: &mut Dav1dThreadPicture,
    src: &mut Dav1dThreadPicture,
) {
    debug_assert!(dst.p.data[0].is_null());
    *dst = mem::replace(src, Dav1dThreadPicture::EMPTY);
}

pub(crate) fn dav1d_picture_unref(p: &mut Dav1dPicture) {
    debug_assert!(p.ref_0.is_none() || !p.data[0].is_null());
    *p = Dav1dPicture::EMPTY;
}

pub(crate) fn dav1d_thread_picture_unref(p: &mut Dav1dThreadPicture) {
    debug_assert!(p.p.ref_0.is_none() || !p.p.data[0].is_null());
    *p = Dav1dThreadPicture::EMPTY;
}

pub(crate) fn dav1d_picture_get_event_flags(p: &Dav1dThreadPicture) -> Dav1dEventFlags {
    let mut flags = 0;
    if p.flags & PICTURE_FLAG_NEW_SEQUENCE != 0 {
        flags |= DAV1D_EVENT_FLAG_NEW_SEQUENCE;
    }
    if p.flags & PICTURE_FLAG_NEW_OP_PARAMS_INFO != 0 {
        flags |= DAV1D_EVENT_FLAG_NEW_OP_PARAMS_INFO;
    }
    flags
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plane_layout_preserves_64_byte_alignment_and_cache_padding() {
        // 1024-byte row stride hits `% 1024 == 0`, so it must be padded by 64 bytes.
        let params = Dav1dPictureParameters {
            w: 1024,
            h: 100,
            layout: DAV1D_PIXEL_LAYOUT_I420,
            bpc: 8,
        };
        let (luma_stride, chroma_stride, luma_size, chroma_size, total_size) =
            plane_layout(params).unwrap();
        assert_eq!(luma_stride, 1024 + 64);
        assert_eq!(chroma_stride, 512);
        assert_eq!(luma_size, (1024 + 64) * 128);
        assert_eq!(chroma_size, 512 * 64);
        assert_eq!(total_size, luma_size + 2 * chroma_size + 64);

        let pool = MemPool::new().unwrap();
        let planes = alloc_planes(params, &pool).unwrap();
        for plane in planes.data {
            assert!(!plane.is_null());
            assert!(plane
                .addr()
                .is_multiple_of(DAV1D_PICTURE_ALIGNMENT as usize));
        }
        drop(planes);
        pool.end();
    }

    #[test]
    fn plane_layout_i400_has_null_chroma_planes() {
        let params = Dav1dPictureParameters {
            w: 64,
            h: 64,
            layout: DAV1D_PIXEL_LAYOUT_I400,
            bpc: 10,
        };
        let pool = MemPool::new().unwrap();
        let planes = alloc_planes(params, &pool).unwrap();
        assert!(!planes.data[0].is_null());
        assert!(planes.data[1].is_null());
        assert!(planes.data[2].is_null());
        assert_eq!(planes.stride, [256, 0]);
        drop(planes);
        pool.end();
    }

    #[test]
    fn picture_ref_move_unref_and_event_flags() {
        let pool = MemPool::new().unwrap();
        let params = Dav1dPictureParameters {
            w: 16,
            h: 16,
            layout: DAV1D_PIXEL_LAYOUT_I420,
            bpc: 8,
        };
        let planes = alloc_planes(params, &pool).unwrap();
        let mut src = Dav1dThreadPicture {
            p: Dav1dPicture {
                data: planes.data,
                stride: planes.stride,
                p: params,
                ref_0: Some(planes.ref_0),
                timestamp: 99,
                ..Dav1dPicture::EMPTY
            },
            visible: 1,
            showable: 1,
            flags: PICTURE_FLAG_NEW_SEQUENCE | PICTURE_FLAG_NEW_OP_PARAMS_INFO,
        };
        assert_eq!(
            dav1d_picture_get_event_flags(&src),
            DAV1D_EVENT_FLAG_NEW_SEQUENCE | DAV1D_EVENT_FLAG_NEW_OP_PARAMS_INFO
        );

        let mut cloned = Dav1dThreadPicture::EMPTY;
        dav1d_thread_picture_ref(&mut cloned, &src);
        assert!(!src.p.ref_0.as_ref().unwrap().is_unique());
        assert_eq!(cloned.p.timestamp, 99);

        let mut moved = Dav1dThreadPicture::EMPTY;
        dav1d_thread_picture_move_ref(&mut moved, &mut src);
        assert!(src.p.data[0].is_null());
        assert!(src.p.ref_0.is_none());
        assert_eq!(moved.p.timestamp, 99);

        dav1d_thread_picture_unref(&mut cloned);
        assert!(moved.p.ref_0.as_ref().unwrap().is_unique());
        dav1d_thread_picture_unref(&mut moved);
        assert!(moved.p.ref_0.is_none());
        pool.end();
    }
}
