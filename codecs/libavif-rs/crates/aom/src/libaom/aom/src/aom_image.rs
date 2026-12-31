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

// Ported from upstream/aom/aom/src/aom_image.c.

use ::core::marker::PhantomData;
#[cfg(feature = "decode")]
use ::core::ptr::NonNull;
use ::core::slice;

use crate::aom_mem::aom_mem::{aom_free, aom_memalign};
#[cfg(feature = "decode")]
use crate::api::Metadata;
#[cfg(feature = "encode")]
use crate::api::PixelFormat;
use crate::types::*;
use libc::{calloc, free, malloc};

#[forbid(unsafe_code)]
mod core {
    #[cfg(feature = "encode")]
    use super::PlaneRef;
    #[cfg(feature = "encode")]
    use crate::api::PixelFormat;
    use crate::platform::c_assert;
    use crate::types::*;

    pub(crate) const fn zeroed_image() -> aom_image_t {
        aom_image_t {
            fmt: AOM_IMG_FMT_NONE,
            cp: AOM_CICP_CP_RESERVED_0,
            tc: AOM_CICP_TC_RESERVED_0,
            mc: AOM_CICP_MC_IDENTITY,
            monochrome: 0,
            csp: AOM_CSP_UNKNOWN,
            range: AOM_CR_STUDIO_RANGE,
            w: 0,
            h: 0,
            bit_depth: 0,
            d_w: 0,
            d_h: 0,
            r_w: 0,
            r_h: 0,
            x_chroma_shift: 0,
            y_chroma_shift: 0,
            planes: [::core::ptr::null_mut(); 3],
            stride: [0; 3],
            sz: 0,
            bps: 0,
            temporal_id: 0,
            spatial_id: 0,
            user_priv: ::core::ptr::null_mut(),
            img_data: ::core::ptr::null_mut(),
            img_data_owner: 0,
            self_allocd: 0,
            metadata: ::core::ptr::null_mut(),
            fb_priv: ::core::ptr::null_mut(),
        }
    }

    #[cfg(feature = "encode")]
    pub(super) fn build_frame_image(
        width: u32,
        height: u32,
        high_bit_depth: bool,
        format: PixelFormat,
        planes: [Option<PlaneRef<'_>>; 3],
    ) -> aom_image_t {
        let (base_fmt, base_bps) = match format {
            PixelFormat::I400 | PixelFormat::I420 => (AOM_IMG_FMT_I420, 12),
            PixelFormat::I422 => (AOM_IMG_FMT_I422, 16),
            PixelFormat::I444 => (AOM_IMG_FMT_I444, 24),
        };
        let (shift_x, shift_y) = format.chroma_shift();
        let mut img = zeroed_image();
        img.fmt = if high_bit_depth {
            base_fmt | AOM_IMG_FMT_HIGHBITDEPTH as u32
        } else {
            base_fmt
        };
        img.bit_depth = if high_bit_depth { 16 } else { 8 };
        img.bps = if high_bit_depth {
            base_bps * 2
        } else {
            base_bps
        };
        img.monochrome = i32::from(format == PixelFormat::I400);
        img.w = width;
        img.h = height;
        img.d_w = width;
        img.d_h = height;
        img.r_w = width;
        img.r_h = height;
        img.x_chroma_shift = shift_x;
        img.y_chroma_shift = shift_y;
        for (index, plane) in planes.iter().enumerate().take(format.plane_count()) {
            if let Some(plane) = plane {
                img.planes[index] = plane.data.cast_mut();
                img.stride[index] = plane.stride as i32;
            }
        }
        img
    }

    #[inline]
    pub(super) const fn align_image_dimension(d: u32, subsampling: u32, size_align: u32) -> u32 {
        let sub_mask = (1u32 << subsampling) - 1;
        let size_mask = size_align.wrapping_sub(1);
        let align = if size_mask > sub_mask {
            size_mask
        } else {
            sub_mask
        };
        d.wrapping_add(align) & !align
    }

    pub(super) const fn is_valid_img_fmt(fmt: aom_img_fmt_t) -> bool {
        matches!(
            fmt,
            AOM_IMG_FMT_YV12
                | AOM_IMG_FMT_I420
                | AOM_IMG_FMT_I422
                | AOM_IMG_FMT_I444
                | AOM_IMG_FMT_NV12
                | AOM_IMG_FMT_I42016
                | AOM_IMG_FMT_YV1216
                | AOM_IMG_FMT_I42216
                | AOM_IMG_FMT_I44416
        )
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub(super) struct ImageLayout {
        pub(super) fmt: aom_img_fmt_t,
        pub(super) bit_depth: u32,
        pub(super) bps: u32,
        pub(super) xcs: u32,
        pub(super) ycs: u32,
        pub(super) w: u32,
        pub(super) h: u32,
        pub(super) buf_align: u32,
        pub(super) stride_y: i32,
        pub(super) stride_u: i32,
        pub(super) stride_v: i32,
        pub(super) alloc_size: usize,
        pub(super) padded_alloc_size: usize,
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn compute_image_layout(
        fmt: aom_img_fmt_t,
        d_w: u32,
        d_h: u32,
        mut buf_align: u32,
        mut stride_align: u32,
        mut size_align: u32,
        border: u32,
    ) -> Option<ImageLayout> {
        if !is_valid_img_fmt(fmt) {
            return None;
        }
        if d_w > 0x800_0000
            || d_h > 0x800_0000
            || buf_align > 65536
            || stride_align > 65536
            || size_align > 65536
            || border > 65536
        {
            return None;
        }
        if buf_align == 0 {
            buf_align = 1;
        }
        if buf_align & buf_align.wrapping_sub(1) != 0 {
            return None;
        }
        if stride_align == 0 {
            stride_align = 1;
        }
        if stride_align & stride_align.wrapping_sub(1) != 0 {
            return None;
        }
        if size_align == 0 {
            size_align = 1;
        }
        if size_align & size_align.wrapping_sub(1) != 0 {
            return None;
        }

        let bps: u32 = match fmt {
            AOM_IMG_FMT_I420 | AOM_IMG_FMT_YV12 | AOM_IMG_FMT_NV12 => 12,
            AOM_IMG_FMT_I422 => 16,
            AOM_IMG_FMT_I444 | AOM_IMG_FMT_YV1216 | AOM_IMG_FMT_I42016 => 24,
            AOM_IMG_FMT_I42216 => 32,
            AOM_IMG_FMT_I44416 => 48,
            _ => 16,
        };
        let bit_depth: u32 = if fmt & AOM_IMG_FMT_HIGHBITDEPTH as u32 != 0 {
            16
        } else {
            8
        };
        let xcs: u32 = match fmt {
            AOM_IMG_FMT_I420 | AOM_IMG_FMT_YV12 | AOM_IMG_FMT_NV12 | AOM_IMG_FMT_I422
            | AOM_IMG_FMT_I42016 | AOM_IMG_FMT_YV1216 | AOM_IMG_FMT_I42216 => 1,
            _ => 0,
        };
        let ycs: u32 = match fmt {
            AOM_IMG_FMT_I420 | AOM_IMG_FMT_YV12 | AOM_IMG_FMT_NV12 | AOM_IMG_FMT_YV1216
            | AOM_IMG_FMT_I42016 => 1,
            _ => 0,
        };

        let w = align_image_dimension(d_w, xcs, size_align);
        c_assert!(
            d_w <= w,
            c"d_w <= w",
            c"upstream/aom/aom/src/aom_image.c",
            129,
            c"img_alloc_helper"
        );
        let h = align_image_dimension(d_h, ycs, size_align);
        c_assert!(
            d_h <= h,
            c"d_h <= h",
            c"upstream/aom/aom/src/aom_image.c",
            131,
            c"img_alloc_helper"
        );

        let mut s = u64::from(w) + 2 * u64::from(border);
        if fmt & AOM_IMG_FMT_PLANAR as u32 == 0 {
            s = s
                .wrapping_mul(u64::from(bps))
                .wrapping_div(u64::from(bit_depth));
        }
        s = s.wrapping_mul(u64::from(bit_depth)) / 8;
        let stride_mask = u64::from(stride_align) - 1;
        s = s.wrapping_add(stride_mask) & !stride_mask;
        if s > i32::MAX as u64 {
            return None;
        }
        let stride_in_bytes = s as i32;

        let total_rows = u64::from(h.wrapping_add(2u32.wrapping_mul(border)));
        let alloc_size_u64 = if fmt & AOM_IMG_FMT_PLANAR as u32 != 0 {
            total_rows
                .wrapping_mul(stride_in_bytes as u64)
                .wrapping_mul(u64::from(bps))
                .wrapping_div(u64::from(bit_depth))
        } else {
            total_rows.wrapping_mul(stride_in_bytes as u64)
        };
        let alloc_size = usize::try_from(alloc_size_u64).ok()?;
        let padded_alloc_size = alloc_size.checked_add((buf_align as usize) - 1)?;

        let mut stride_u = stride_in_bytes >> xcs;
        let mut stride_v = stride_u;
        if fmt == AOM_IMG_FMT_NV12 {
            stride_u *= 2;
            stride_v = 0;
        }

        Some(ImageLayout {
            fmt,
            bit_depth,
            bps,
            xcs,
            ycs,
            w,
            h,
            buf_align,
            stride_y: stride_in_bytes,
            stride_u,
            stride_v,
            alloc_size,
            padded_alloc_size,
        })
    }

    pub(super) fn apply_layout_fields(img: &mut aom_image_t, layout: &ImageLayout) {
        img.fmt = layout.fmt;
        img.bit_depth = layout.bit_depth;
        img.w = layout.w;
        img.h = layout.h;
        img.x_chroma_shift = layout.xcs;
        img.y_chroma_shift = layout.ycs;
        img.bps = layout.bps as i32;
        img.stride[AOM_PLANE_Y as usize] = layout.stride_y;
        img.stride[AOM_PLANE_U as usize] = layout.stride_u;
        img.stride[AOM_PLANE_V as usize] = layout.stride_v;
        img.cp = AOM_CICP_CP_UNSPECIFIED;
        img.tc = AOM_CICP_TC_UNSPECIFIED;
        img.mc = AOM_CICP_MC_UNSPECIFIED;
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub(super) enum RectPlaneOffsets {
        Packed {
            offset: isize,
        },
        Planar {
            y: isize,
            u: isize,
            v: Option<isize>,
        },
    }

    pub(super) fn compute_rect_offsets(
        img: &aom_image_t,
        x: u32,
        y: u32,
        w: u32,
        h: u32,
        border: u32,
    ) -> Option<RectPlaneOffsets> {
        if x > u32::MAX.wrapping_sub(w)
            || x.wrapping_add(w) > img.w
            || y > u32::MAX.wrapping_sub(h)
            || y.wrapping_add(h) > img.h
        {
            return None;
        }
        let x = x.wrapping_add(border);
        let y = y.wrapping_add(border);
        if img.fmt & AOM_IMG_FMT_PLANAR as u32 == 0 {
            let x_off = x.wrapping_mul(img.bps as u32).wrapping_div(8) as isize;
            let y_off = y.wrapping_mul(img.stride[AOM_PLANE_PACKED as usize] as u32) as isize;
            return Some(RectPlaneOffsets::Packed {
                offset: x_off.wrapping_add(y_off),
            });
        }

        let bytes_per_sample: u32 = if img.fmt & AOM_IMG_FMT_HIGHBITDEPTH as u32 != 0 {
            2
        } else {
            1
        };
        let y_off = (x.wrapping_mul(bytes_per_sample) as isize)
            .wrapping_add(y.wrapping_mul(img.stride[AOM_PLANE_Y as usize] as u32) as isize);
        let y_plane_bytes = (img.h as usize)
            .wrapping_add(2u32.wrapping_mul(border) as usize)
            .wrapping_mul(img.stride[AOM_PLANE_Y as usize] as usize)
            as isize;

        let uv_border_h = border >> img.y_chroma_shift;
        let uv_x = x >> img.x_chroma_shift;
        let uv_y = y >> img.y_chroma_shift;
        let uv_rows = ((img.h >> img.y_chroma_shift) as usize)
            .wrapping_add(2u32.wrapping_mul(uv_border_h) as usize);

        if img.fmt == AOM_IMG_FMT_NV12 {
            let u_off = y_plane_bytes
                .wrapping_add(uv_x.wrapping_mul(bytes_per_sample).wrapping_mul(2) as isize)
                .wrapping_add(uv_y.wrapping_mul(img.stride[AOM_PLANE_U as usize] as u32) as isize);
            Some(RectPlaneOffsets::Planar {
                y: y_off,
                u: u_off,
                v: None,
            })
        } else if img.fmt & AOM_IMG_FMT_UV_FLIP as u32 == 0 {
            let u_off = y_plane_bytes
                .wrapping_add(uv_x.wrapping_mul(bytes_per_sample) as isize)
                .wrapping_add(uv_y.wrapping_mul(img.stride[AOM_PLANE_U as usize] as u32) as isize);
            let v_base = y_plane_bytes.wrapping_add(
                uv_rows.wrapping_mul(img.stride[AOM_PLANE_U as usize] as usize) as isize,
            );
            let v_off = v_base
                .wrapping_add(uv_x.wrapping_mul(bytes_per_sample) as isize)
                .wrapping_add(uv_y.wrapping_mul(img.stride[AOM_PLANE_V as usize] as u32) as isize);
            Some(RectPlaneOffsets::Planar {
                y: y_off,
                u: u_off,
                v: Some(v_off),
            })
        } else {
            let v_off = y_plane_bytes
                .wrapping_add(uv_x.wrapping_mul(bytes_per_sample) as isize)
                .wrapping_add(uv_y.wrapping_mul(img.stride[AOM_PLANE_V as usize] as u32) as isize);
            let u_base = y_plane_bytes.wrapping_add(
                uv_rows.wrapping_mul(img.stride[AOM_PLANE_V as usize] as usize) as isize,
            );
            let u_off = u_base
                .wrapping_add(uv_x.wrapping_mul(bytes_per_sample) as isize)
                .wrapping_add(uv_y.wrapping_mul(img.stride[AOM_PLANE_U as usize] as u32) as isize);
            Some(RectPlaneOffsets::Planar {
                y: y_off,
                u: u_off,
                v: Some(v_off),
            })
        }
    }

    #[inline]
    pub(super) const fn plane_width(d_w: u32, x_chroma_shift: u32, plane: i32) -> i32 {
        if plane > 0 {
            (d_w.wrapping_add(x_chroma_shift) >> x_chroma_shift) as i32
        } else {
            d_w as i32
        }
    }

    #[inline]
    pub(super) const fn plane_height(d_h: u32, y_chroma_shift: u32, plane: i32) -> i32 {
        if plane > 0 {
            (d_h.wrapping_add(y_chroma_shift) >> y_chroma_shift) as i32
        } else {
            d_h as i32
        }
    }

    pub(super) fn append_row_samples(row: &[u8], high: bool, out: &mut Vec<u16>) {
        if high {
            for pair in row.chunks_exact(2) {
                out.push(u16::from_ne_bytes([pair[0], pair[1]]));
            }
        } else {
            out.extend(row.iter().copied().map(u16::from));
        }
    }

    pub(super) fn prepare_rect_offsets(
        img: &mut aom_image_t,
        x: u32,
        y: u32,
        w: u32,
        h: u32,
        border: u32,
    ) -> Option<RectPlaneOffsets> {
        let offsets = compute_rect_offsets(img, x, y, w, h, border)?;
        img.d_w = w;
        img.d_h = h;
        Some(offsets)
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn alloc_image_flow<'a>(
        img: *mut aom_image_t,
        fmt: aom_img_fmt_t,
        d_w: u32,
        d_h: u32,
        align: u32,
        has_cb: bool,
        mut write_zero: impl FnMut(*mut aom_image_t),
        mut free_img: impl FnMut(*mut aom_image_t),
        mut alloc_self: impl FnMut() -> Option<&'a mut aom_image_t>,
        mut alloc_data: impl FnMut(usize, usize, usize) -> (*mut u8, i32),
        mut align_ptr: impl FnMut(*mut u8, usize) -> *mut u8,
        mut finish: impl FnMut(*mut aom_image_t, *mut u8, i32, usize, &ImageLayout, u32, u32) -> i32,
    ) -> *mut aom_image_t {
        if !img.is_null() {
            write_zero(img);
        }
        let Some(layout) = compute_image_layout(fmt, d_w, d_h, align, align, 1, 0) else {
            free_img(img);
            return ::core::ptr::null_mut();
        };
        let img = if img.is_null() {
            let Some(p) = alloc_self() else {
                return ::core::ptr::null_mut();
            };
            p.self_allocd = 1;
            ::core::ptr::from_mut(p)
        } else {
            img
        };
        let ba = layout.buf_align as usize;
        let (raw, owner) = alloc_data(ba, layout.alloc_size, layout.padded_alloc_size);
        if raw.is_null() {
            free_img(img);
            return ::core::ptr::null_mut();
        }
        let ptr = if has_cb {
            align_ptr(raw, raw.align_offset(ba))
        } else {
            raw
        };
        let ret = finish(img, ptr, owner, layout.alloc_size, &layout, d_w, d_h);
        c_assert!(
            ret == 0,
            c"ret == 0",
            c"upstream/aom/aom/src/aom_image.c",
            202,
            c"img_alloc_helper"
        );
        img
    }

    #[cfg(feature = "encode")]
    pub(super) const fn make_plane_ref<'a>(
        data: *const u8,
        stride: usize,
        byte_len: usize,
    ) -> PlaneRef<'a> {
        PlaneRef {
            data,
            stride,
            byte_len,
            _marker: ::core::marker::PhantomData,
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn alloc_metadata_flow(
        type_0: u32,
        data: *const u8,
        sz: usize,
        insert_flag: aom_metadata_insert_flags_t,
        mut do_malloc: impl FnMut(usize) -> *mut ::core::ffi::c_void,
        mut do_free: impl FnMut(*mut ::core::ffi::c_void),
        mut copy_and_write: impl FnMut(*mut aom_metadata_t, *mut u8, aom_metadata_t),
    ) -> *mut aom_metadata_t {
        if data.is_null() || sz == 0 {
            return ::core::ptr::null_mut();
        }
        let meta = do_malloc(::core::mem::size_of::<aom_metadata_t>()).cast::<aom_metadata_t>();
        if meta.is_null() {
            return ::core::ptr::null_mut();
        }
        let payload = do_malloc(sz).cast::<u8>();
        if payload.is_null() {
            do_free(meta.cast());
            return ::core::ptr::null_mut();
        }
        copy_and_write(
            meta,
            payload,
            aom_metadata_t {
                type_0,
                payload,
                sz,
                insert_flag,
            },
        );
        meta
    }

    pub(super) fn alloc_metadata_array_flow(
        sz: usize,
        mut do_calloc: impl FnMut(usize, usize) -> *mut ::core::ffi::c_void,
        mut free_arr: impl FnMut(*mut aom_metadata_array_t),
        mut set_entries: impl FnMut(*mut aom_metadata_array_t, *mut *mut aom_metadata_t, usize),
    ) -> *mut aom_metadata_array_t {
        let arr = do_calloc(1, ::core::mem::size_of::<aom_metadata_array_t>())
            .cast::<aom_metadata_array_t>();
        if arr.is_null() {
            return ::core::ptr::null_mut();
        }
        if sz > 0 {
            let entries = do_calloc(sz, ::core::mem::size_of::<*mut aom_metadata_t>())
                .cast::<*mut aom_metadata_t>();
            if entries.is_null() {
                free_arr(arr);
                return ::core::ptr::null_mut();
            }
            set_entries(arr, entries, sz);
        }
        arr
    }

    pub(super) fn finish_alloc_fields(
        img: &mut aom_image_t,
        data: *mut u8,
        owner: i32,
        sz: usize,
        layout: &ImageLayout,
    ) {
        img.img_data = data;
        img.img_data_owner = owner;
        img.sz = sz;
        apply_layout_fields(img, layout);
    }

    pub(super) fn free_metadata_array_flow(
        arr: *mut aom_metadata_array_t,
        read_fields: impl FnOnce(*mut aom_metadata_array_t) -> (*mut *mut aom_metadata_t, usize),
        mut free_item: impl FnMut(*mut *mut aom_metadata_t, usize),
        mut free_raw: impl FnMut(*mut ::core::ffi::c_void),
    ) {
        if arr.is_null() {
            return;
        }
        let (entries, sz) = read_fields(arr);
        if !entries.is_null() {
            for i in 0..sz {
                free_item(entries, i);
            }
            free_raw(entries.cast());
        }
        free_raw(arr.cast());
    }

    pub(super) fn free_img_flow(
        img: *mut aom_image_t,
        read_fields: impl FnOnce(*mut aom_image_t) -> (*mut u8, i32, i32),
        rm_meta: impl FnOnce(*mut aom_image_t),
        free_data: impl FnOnce(*mut ::core::ffi::c_void),
        free_self: impl FnOnce(*mut ::core::ffi::c_void),
    ) {
        if img.is_null() {
            return;
        }
        rm_meta(img);
        let (data, owner, self_allocd) = read_fields(img);
        if !data.is_null() && owner != 0 {
            free_data(data.cast());
        }
        if self_allocd != 0 {
            free_self(img.cast());
        }
    }

    pub(super) fn apply_rect_flow(
        img: &mut aom_image_t,
        x: u32,
        y: u32,
        w: u32,
        h: u32,
        border: u32,
        mut offset_ptr: impl FnMut(*mut u8, isize) -> *mut u8,
    ) -> i32 {
        let Some(offsets) = prepare_rect_offsets(img, x, y, w, h, border) else {
            return -1;
        };
        let base = img.img_data;
        match offsets {
            RectPlaneOffsets::Packed { offset } => img.planes[0] = offset_ptr(base, offset),
            RectPlaneOffsets::Planar { y, u, v } => {
                img.planes = [
                    offset_ptr(base, y),
                    offset_ptr(base, u),
                    v.map_or(::core::ptr::null_mut(), |v| offset_ptr(base, v)),
                ];
            }
        }
        0
    }
}

pub(crate) use self::core::zeroed_image;

/// A borrowed plane of uncompressed input samples for [`Frame`](crate::Frame).
#[cfg(feature = "encode")]
#[derive(Clone, Copy, Debug)]
pub struct PlaneRef<'a> {
    pub(crate) data: *const u8,
    pub(crate) stride: usize,
    pub(crate) byte_len: usize,
    _marker: PhantomData<&'a [u8]>,
}

#[cfg(feature = "encode")]
impl<'a> PlaneRef<'a> {
    /// Borrows an 8-bit plane with `stride` bytes between adjacent rows.
    pub const fn from_u8(data: &'a [u8], stride: usize) -> Self {
        Self {
            data: data.as_ptr(),
            stride,
            byte_len: data.len(),
            _marker: PhantomData,
        }
    }

    /// Borrows a 10- or 12-bit plane stored in native-endian `u16` samples,
    /// with `stride_samples` elements between adjacent rows.
    pub const fn from_u16(data: &'a [u16], stride_samples: usize) -> Self {
        Self {
            data: data.as_ptr().cast::<u8>(),
            stride: stride_samples.saturating_mul(2),
            byte_len: data.len().saturating_mul(2),
            _marker: PhantomData,
        }
    }

    /// Borrows a plane from a raw pointer, byte stride, and accessible extent.
    ///
    /// This allows callers whose row padding bytes may be uninitialized (for
    /// example, `&[MaybeUninit<u8>]`) to pass planes without constructing a
    /// `&[u8]` slice over uninitialized padding.
    ///
    /// # Safety
    ///
    /// - `data` must be valid for reads over the active sample bytes of every
    ///   row (`(height - 1) * stride + row_bytes <= byte_len`) for `'a`.
    /// - Every active sample byte (width * sample_bytes per row) must be
    ///   initialized.
    /// - For high-bit-depth frames (> 8 bits), `data` must be 2-byte aligned
    ///   and `stride` must be even.
    // SAFETY: caller upholds the pointer validity, initialization, alignment,
    // and lifetime invariants documented in `# Safety` above; this constructor
    // only stores the pointer and metadata.
    pub const unsafe fn from_raw_parts(data: *const u8, stride: usize, byte_len: usize) -> Self {
        core::make_plane_ref(data, stride, byte_len)
    }
}

#[cfg(feature = "encode")]
pub(crate) fn build_frame_image(
    width: u32,
    height: u32,
    high_bit_depth: bool,
    format: PixelFormat,
    planes: [Option<PlaneRef<'_>>; 3],
) -> aom_image_t {
    core::build_frame_image(width, height, high_bit_depth, format, planes)
}

/// A borrowed plane of a decoded [`Picture`](crate::Picture).
#[cfg(feature = "decode")]
#[derive(Clone, Copy, Debug)]
pub struct DecodedPlane<'a> {
    pub(crate) data: NonNull<u8>,
    pub(crate) stride: usize,
    pub(crate) width: usize,
    pub(crate) height: usize,
    pub(crate) sample_bytes: usize,
    pub(crate) _marker: PhantomData<&'a [u8]>,
}

#[cfg(feature = "decode")]
impl<'a> DecodedPlane<'a> {
    /// Pointer to the first row. Samples are `u8` (8-bit) or native-endian
    /// `u16` (10- or 12-bit) and stay valid for `'a`.
    pub fn data(&self) -> NonNull<u8> {
        self.data
    }

    /// Bytes from one row to the next.
    pub fn stride(&self) -> usize {
        self.stride
    }

    /// Active samples per row.
    pub fn width(&self) -> usize {
        self.width
    }

    /// Number of active rows.
    pub fn height(&self) -> usize {
        self.height
    }

    /// Bytes per stored sample (`1` for 8-bit, `2` for 10- or 12-bit).
    pub fn sample_bytes(&self) -> usize {
        self.sample_bytes
    }

    /// Whether samples are stored as native-endian `u16` values (`> 8`-bit).
    pub fn is_high_bit_depth(&self) -> bool {
        self.sample_bytes == 2
    }

    /// Active sample bytes of row `y` (excluding stride padding).
    ///
    /// # Panics
    ///
    /// Panics if `y >= self.height()`.
    pub fn row(&self, y: usize) -> &'a [u8] {
        assert!(
            y < self.height,
            "row {y} out of bounds for height {}",
            self.height
        );
        let row_bytes = self.width * self.sample_bytes;
        // SAFETY: `y < self.height` and `self` borrows a valid decoded
        // `aom_image_t` plane for `'a`, with `row_bytes <= self.stride`.
        unsafe { slice::from_raw_parts(self.data.as_ptr().add(y * self.stride), row_bytes) }
    }
}

#[cfg(feature = "decode")]
pub(crate) fn picture_metadata_count(img: &aom_image_t) -> usize {
    if img.metadata.is_null() {
        return 0;
    }
    // SAFETY: `img` is a valid decoded `aom_image_t` whose non-null `metadata`
    // pointer refers to a live `aom_metadata_array_t`.
    unsafe { (*img.metadata).sz }
}

#[cfg(feature = "decode")]
pub(crate) fn picture_metadata(img: &aom_image_t, index: usize) -> Option<Metadata<'_>> {
    if img.metadata.is_null() {
        return None;
    }
    // SAFETY: `img` is a valid decoded `aom_image_t`; `index` is bounds-checked
    // against `array.sz`, and the payload slice borrows `img` for `'_`.
    let (kind, payload) = unsafe {
        let a = &*img.metadata;
        let item = (index < a.sz && !a.metadata_array.is_null())
            .then(|| (*a.metadata_array.add(index)).as_ref())??;
        let bytes = if item.payload.is_null() || item.sz == 0 {
            &[]
        } else {
            slice::from_raw_parts(item.payload, item.sz)
        };
        (item.type_0, bytes)
    };
    Some(Metadata { kind, payload })
}

pub(crate) fn image_samples(img: &aom_image_t, planes: usize) -> Vec<u16> {
    let mut out = Vec::new();
    let high = img.fmt & AOM_IMG_FMT_HIGHBITDEPTH as u32 != 0;
    let sample_bytes = if high { 2usize } else { 1usize };
    for plane in 0..planes.min(3) {
        let width = core::plane_width(img.d_w, img.x_chroma_shift, plane as i32) as usize;
        let height = core::plane_height(img.d_h, img.y_chroma_shift, plane as i32) as usize;
        let row_bytes = width * sample_bytes;
        let stride = img.stride[plane] as isize;
        let base = img.planes[plane];
        for y in 0..height {
            // SAFETY: `img` comes from `AV1_GET_NEW_FRAME_IMAGE` on a live
            // codec context, so `base` at `y * stride` covers `row_bytes`
            // initialized sample bytes for each active plane.
            let row = unsafe { slice::from_raw_parts(base.offset(y as isize * stride), row_bytes) };
            core::append_row_samples(row, high, &mut out);
        }
    }
    out
}

// SAFETY: caller guarantees `img` is null or valid for writes (it may point to
// uninitialized `aom_image_t` storage), and `alloc_cb` (when `Some`) is safe
// to invoke with `cb_priv` and returns null or a writable buffer of at least
// the requested byte count.
pub unsafe extern "C-unwind" fn aom_img_alloc_with_cb(
    img: *mut aom_image_t,
    fmt: aom_img_fmt_t,
    d_w: u32,
    d_h: u32,
    align: u32,
    alloc_cb: aom_alloc_img_data_cb_fn_t,
    cb_priv: *mut ::core::ffi::c_void,
) -> *mut aom_image_t {
    core::alloc_image_flow(
        img,
        fmt,
        d_w,
        d_h,
        align,
        alloc_cb.is_some(),
        |p| p.write(core::zeroed_image()),
        |p| aom_img_free(p),
        || {
            calloc(1, ::core::mem::size_of::<aom_image_t>())
                .cast::<aom_image_t>()
                .as_mut()
        },
        |ba, sz, pad| match alloc_cb {
            Some(cb) => (cb(cb_priv, pad).cast(), 0),
            None => (aom_memalign(ba, sz).cast(), 1),
        },
        |p, off| p.add(off),
        |p, d, own, sz, lay, w, h| {
            core::finish_alloc_fields(&mut *p, d, own, sz, lay);
            aom_img_set_rect(p, 0, 0, w, h, 0)
        },
    )
}

// SAFETY: caller guarantees `img` points to a valid `aom_image_t` whose
// `img_data` buffer covers the allocated frame plus `border` on all sides.
pub unsafe extern "C-unwind" fn aom_img_set_rect(
    img: *mut aom_image_t,
    x: u32,
    y: u32,
    w: u32,
    h: u32,
    border: u32,
) -> i32 {
    core::apply_rect_flow(&mut *img, x, y, w, h, border, |b, o| b.offset(o))
}

// SAFETY: caller guarantees `img` is null or exclusively owned, with any
// owned `metadata`, `img_data` (`img_data_owner != 0`), and `img`
// (`self_allocd != 0`) allocated by the matching allocators in this module.
pub unsafe extern "C-unwind" fn aom_img_free(img: *mut aom_image_t) {
    core::free_img_flow(
        img,
        |p| ((*p).img_data, (*p).img_data_owner, (*p).self_allocd),
        |p| aom_img_remove_metadata(p),
        |p| aom_free(p),
        |p| free(p),
    );
}

// SAFETY: caller guarantees `img` points to a readable `aom_image_t`.
pub unsafe extern "C-unwind" fn aom_img_plane_width(img: *const aom_image_t, plane: i32) -> i32 {
    core::plane_width((*img).d_w, (*img).x_chroma_shift, plane)
}

// SAFETY: caller guarantees `img` points to a readable `aom_image_t`.
pub unsafe extern "C-unwind" fn aom_img_plane_height(img: *const aom_image_t, plane: i32) -> i32 {
    core::plane_height((*img).d_h, (*img).y_chroma_shift, plane)
}

// SAFETY: caller guarantees that when `data` is non-null and `sz > 0`, `data`
// points to at least `sz` readable bytes.
pub unsafe extern "C-unwind" fn aom_img_metadata_alloc(
    type_0: u32,
    data: *const u8,
    sz: usize,
    insert_flag: aom_metadata_insert_flags_t,
) -> *mut aom_metadata_t {
    core::alloc_metadata_flow(
        type_0,
        data,
        sz,
        insert_flag,
        |n| malloc(n),
        |p| free(p),
        |m, dst, val| {
            ::core::ptr::copy_nonoverlapping(data, dst, sz);
            m.write(val);
        },
    )
}

// SAFETY: caller guarantees `metadata` is null or was returned by
// `aom_img_metadata_alloc` and is exclusively owned.
pub unsafe extern "C-unwind" fn aom_img_metadata_free(metadata: *mut aom_metadata_t) {
    if !metadata.is_null() {
        free((*metadata).payload.cast());
        free(metadata.cast());
    }
}

// SAFETY: allocates a zero-initialized `aom_metadata_array_t` (and optional
// pointer array of `sz` null slots) owned by the caller until freed with
// `aom_img_metadata_array_free`.
pub unsafe extern "C-unwind" fn aom_img_metadata_array_alloc(
    sz: usize,
) -> *mut aom_metadata_array_t {
    core::alloc_metadata_array_flow(
        sz,
        |n, s| calloc(n, s),
        |a| aom_img_metadata_array_free(a),
        |a, e, s| ((*a).metadata_array, (*a).sz) = (e, s),
    )
}

// SAFETY: caller guarantees `arr` is null or was allocated by
// `aom_img_metadata_array_alloc` with `arr.sz` owned (or null) entries.
pub unsafe extern "C-unwind" fn aom_img_metadata_array_free(arr: *mut aom_metadata_array_t) {
    core::free_metadata_array_flow(
        arr,
        |a| ((*a).metadata_array, (*a).sz),
        |e, i| aom_img_metadata_free(*e.add(i)),
        |p| free(p),
    );
}

// SAFETY: caller guarantees `img` is null or points to a valid `aom_image_t`
// whose non-null `metadata` field is exclusively owned.
pub unsafe extern "C-unwind" fn aom_img_remove_metadata(img: *mut aom_image_t) {
    if !img.is_null() && !(*img).metadata.is_null() {
        aom_img_metadata_array_free((*img).metadata);
        (*img).metadata = ::core::ptr::null_mut();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ::core::mem::MaybeUninit;

    #[test]
    fn allocation_overflow_paths_fail_cleanly() {
        // SAFETY: Passing oversized dimensions exercises libaom's overflow
        // guards; null return is expected and checked.
        unsafe {
            let huge = aom_img_alloc_with_cb(
                ::core::ptr::null_mut(),
                AOM_IMG_FMT_I420,
                u32::MAX,
                u32::MAX,
                16,
                None,
                ::core::ptr::null_mut(),
            );
            assert!(huge.is_null(), "expected overflow rejection for u32::MAX");
            let huge_alloc = aom_img_alloc_with_cb(
                ::core::ptr::null_mut(),
                AOM_IMG_FMT_I42016,
                1 << 20,
                1 << 20,
                32,
                None,
                ::core::ptr::null_mut(),
            );
            assert!(
                huge_alloc.is_null(),
                "expected allocation rejection for oversized 16-bit image"
            );
        }
        assert!(
            core::compute_image_layout(AOM_IMG_FMT_I42016, 0x800_0001, 16, 32, 32, 32, 0).is_none()
        );
        assert!(core::compute_image_layout(AOM_IMG_FMT_I420, 16, 16, 32, 32, 32, 65537).is_none());
    }

    #[test]
    fn layout_validation_and_plane_dimensions() {
        // Non-power-of-two alignments and invalid formats are rejected.
        assert!(core::compute_image_layout(AOM_IMG_FMT_NONE, 16, 16, 16, 16, 1, 0).is_none());
        assert!(core::compute_image_layout(AOM_IMG_FMT_I420, 16, 16, 3, 16, 1, 0).is_none());
        assert!(core::compute_image_layout(AOM_IMG_FMT_I420, 16, 16, 16, 6, 1, 0).is_none());
        assert!(core::compute_image_layout(AOM_IMG_FMT_I420, 16, 16, 16, 16, 12, 0).is_none());

        let i420 = core::compute_image_layout(AOM_IMG_FMT_I420, 17, 13, 16, 16, 1, 0).unwrap();
        assert_eq!((i420.w, i420.h), (18, 14));
        assert_eq!((i420.stride_y, i420.stride_u, i420.stride_v), (32, 16, 16));
        assert_eq!(core::plane_width(17, i420.xcs, 0), 17);
        assert_eq!(core::plane_width(17, i420.xcs, 1), 9);
        assert_eq!(core::plane_height(13, i420.ycs, 1), 7);

        let nv12 = core::compute_image_layout(AOM_IMG_FMT_NV12, 16, 16, 16, 16, 1, 0).unwrap();
        assert_eq!((nv12.stride_y, nv12.stride_u, nv12.stride_v), (16, 16, 0));

        let i444_16 = core::compute_image_layout(AOM_IMG_FMT_I44416, 10, 10, 0, 0, 0, 0).unwrap();
        assert_eq!(i444_16.bit_depth, 16);
        assert_eq!(i444_16.bps, 48);
        assert_eq!(i444_16.stride_y, 20);
    }

    #[test]
    fn img_alloc_uninit_stack_and_callback_alignment_miri_clean() {
        // Test writing into uninitialized MaybeUninit<aom_image_t> via custom callback.
        unsafe extern "C-unwind" fn test_cb(
            priv_ptr: *mut ::core::ffi::c_void,
            size: usize,
        ) -> *mut ::core::ffi::c_void {
            let slot = priv_ptr.cast::<Vec<u8>>();
            // SAFETY: `priv_ptr` points to the caller's `Vec<u8>`.
            let buf = unsafe { &mut *slot };
            buf.resize(size, 0);
            buf.as_mut_ptr().cast()
        }

        let mut backing: Vec<u8> = Vec::new();
        let mut uninit_img = MaybeUninit::<aom_image_t>::uninit();
        // SAFETY: `uninit_img` is valid for writes and `backing` outlives `img`.
        let img = unsafe {
            aom_img_alloc_with_cb(
                uninit_img.as_mut_ptr(),
                AOM_IMG_FMT_I420,
                16,
                16,
                32,
                Some(test_cb),
                (&raw mut backing).cast(),
            )
        };
        assert!(!img.is_null());
        // SAFETY: `img` was initialized by `aom_img_alloc_with_cb`.
        unsafe {
            assert_eq!((*img).img_data as usize % 32, 0);
            assert_eq!(aom_img_plane_width(img, 0), 16);
            assert_eq!(aom_img_plane_width(img, 1), 8);
            assert_eq!(aom_img_plane_height(img, 2), 8);
            assert_eq!(aom_img_set_rect(img, 2, 2, 12, 12, 0), 0);
            assert_eq!((*img).d_w, 12);
            assert_eq!(aom_img_set_rect(img, 10, 0, 10, 10, 0), -1);
            aom_img_free(img);
        }
    }

    #[test]
    fn metadata_alloc_array_and_free_roundtrip() {
        let payload = [1u8, 2, 3, 4];
        // SAFETY: `payload` is a valid slice and returned pointers are freed below.
        unsafe {
            assert!(aom_img_metadata_alloc(1, ::core::ptr::null(), 4, 0).is_null());
            assert!(aom_img_metadata_alloc(1, payload.as_ptr(), 0, 0).is_null());

            let arr = aom_img_metadata_array_alloc(2);
            assert!(!arr.is_null());
            let m0 = aom_img_metadata_alloc(5, payload.as_ptr(), payload.len(), 1);
            assert!(!m0.is_null());
            *(*arr).metadata_array.add(0) = m0;
            // Leave slot 1 null to verify null-safe cleanup.
            assert_eq!((*m0).type_0, 5);
            assert_eq!((*m0).sz, 4);
            assert_eq!(
                ::core::slice::from_raw_parts((*m0).payload, (*m0).sz),
                &payload
            );

            let mut img = core::zeroed_image();
            img.metadata = arr;
            aom_img_remove_metadata(&raw mut img);
            assert!(img.metadata.is_null());
        }
    }

    #[test]
    fn failed_callback_alloc_rolls_back_self_allocated_image_cleanly() {
        unsafe extern "C-unwind" fn oom_cb(
            _priv_ptr: *mut ::core::ffi::c_void,
            _size: usize,
        ) -> *mut ::core::ffi::c_void {
            ::core::ptr::null_mut()
        }

        // SAFETY: Passing null `img` allocates a self-owned struct that must be
        // freed cleanly when `oom_cb` returns null.
        unsafe {
            let img = aom_img_alloc_with_cb(
                ::core::ptr::null_mut(),
                AOM_IMG_FMT_I420,
                16,
                16,
                16,
                Some(oom_cb),
                ::core::ptr::null_mut(),
            );
            assert!(img.is_null());
        }
    }
}
