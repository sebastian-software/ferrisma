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

use core::marker::PhantomData;
#[cfg(feature = "encode")]
use core::mem;
#[cfg(feature = "decode")]
use core::ptr::NonNull;
#[cfg(feature = "decode")]
use core::slice;

use crate::aom_mem::aom_mem::{aom_free, aom_memalign};
#[cfg(feature = "decode")]
use crate::api::Metadata;
#[cfg(feature = "encode")]
use crate::api::PixelFormat;
use crate::platform::c_assert;
use crate::types::*;
use libc::{calloc, free, malloc, memcpy, memset};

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
    pub const unsafe fn from_raw_parts(data: *const u8, stride: usize, byte_len: usize) -> Self {
        Self {
            data,
            stride,
            byte_len,
            _marker: PhantomData,
        }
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
    let (base_fmt, base_bps) = match format {
        PixelFormat::I400 | PixelFormat::I420 => (AOM_IMG_FMT_I420, 12),
        PixelFormat::I422 => (AOM_IMG_FMT_I422, 16),
        PixelFormat::I444 => (AOM_IMG_FMT_I444, 24),
    };
    let (shift_x, shift_y) = format.chroma_shift();
    // SAFETY: all-zero `aom_image_t` is valid; `Frame::from_planes` has
    // already validated dimensions, alignment, strides, and extents.
    let mut img: aom_image_t = unsafe { mem::zeroed() };
    img.fmt = if high_bit_depth {
        base_fmt | (AOM_IMG_FMT_HIGHBITDEPTH as u32)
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
    unsafe {
        let array = &*img.metadata;
        if index >= array.sz || array.metadata_array.is_null() {
            return None;
        }
        let item = (*array.metadata_array.add(index)).as_ref()?;
        let payload = if item.payload.is_null() || item.sz == 0 {
            &[]
        } else {
            slice::from_raw_parts(item.payload, item.sz)
        };
        Some(Metadata {
            kind: item.type_0,
            payload,
        })
    }
}

pub(crate) fn image_samples(img: &aom_image_t, planes: usize) -> Vec<u16> {
    let mut out = Vec::new();
    let high = img.fmt & (AOM_IMG_FMT_HIGHBITDEPTH as u32) != 0;
    // SAFETY: `img` comes from `AV1_GET_NEW_FRAME_IMAGE` on a live codec
    // context, so its plane pointers and strides cover `plane_width` x
    // `plane_height` samples for each active plane.
    unsafe {
        for plane in 0..planes.min(3) {
            let width = aom_img_plane_width(img, plane as i32) as usize;
            let height = aom_img_plane_height(img, plane as i32) as usize;
            for y in 0..height {
                let row = img.planes[plane].offset(y as isize * img.stride[plane] as isize);
                for x in 0..width {
                    out.push(if high {
                        row.cast::<u16>().add(x).read()
                    } else {
                        u16::from(row.add(x).read())
                    });
                }
            }
        }
    }
    out
}

#[inline]
extern "C-unwind" fn align_image_dimension(d: u32, subsampling: u32, size_align: u32) -> u32 {
    let mut align: u32 = 0;
    align = ((1 << subsampling) - 1) as u32;
    align = if size_align.wrapping_sub(1 as u32) > align {
        size_align.wrapping_sub(1 as u32)
    } else {
        align
    };
    return d.wrapping_add(align) & !align;
}
extern "C-unwind" fn is_valid_img_fmt(fmt: aom_img_fmt_t) -> bool {
    match fmt as u32 {
        769 | 258 | 261 | 262 | 263 | 2306 | 2817 | 2309 | 2310 => return 1 != 0,
        _ => return 0 != 0,
    };
}
unsafe extern "C-unwind" fn img_alloc_helper(
    mut img: *mut aom_image_t,
    fmt: aom_img_fmt_t,
    d_w: u32,
    d_h: u32,
    mut buf_align: u32,
    mut stride_align: u32,
    mut size_align: u32,
    border: u32,
    img_data: *mut u8,
    alloc_cb: aom_alloc_img_data_cb_fn_t,
    cb_priv: *mut core::ffi::c_void,
) -> *mut aom_image_t {
    let mut w: u32 = 0;
    let mut h: u32 = 0;
    let mut s: u64 = 0;
    let mut stride_in_bytes: i32 = 0;
    let mut ret: i32 = 0;
    let mut current_block: u64;
    let mut xcs: u32 = 0;
    let mut ycs: u32 = 0;
    let mut bps: u32 = 0;
    let mut bit_depth: u32 = 0;
    if !img.is_null() {
        memset(
            img as *mut core::ffi::c_void,
            0,
            ::core::mem::size_of::<aom_image_t>() as usize,
        );
    }
    if is_valid_img_fmt(fmt) {
        if !(d_w > 0x8000000 as u32
            || d_h > 0x8000000 as u32
            || buf_align > 65536 as u32
            || stride_align > 65536 as u32
            || size_align > 65536 as u32
            || border > 65536 as u32)
        {
            if buf_align == 0 {
                buf_align = 1 as u32;
            }
            if !(buf_align & buf_align.wrapping_sub(1 as u32) != 0) {
                if stride_align == 0 {
                    stride_align = 1 as u32;
                }
                if !(stride_align & stride_align.wrapping_sub(1 as u32) != 0) {
                    if size_align == 0 {
                        size_align = 1 as u32;
                    }
                    if !(size_align & size_align.wrapping_sub(1 as u32) != 0) {
                        match fmt as u32 {
                            258 | 769 | 263 => {
                                bps = 12 as u32;
                            }
                            261 => {
                                bps = 16 as u32;
                            }
                            262 => {
                                bps = 24 as u32;
                            }
                            2817 | 2306 => {
                                bps = 24 as u32;
                            }
                            2309 => {
                                bps = 32 as u32;
                            }
                            2310 => {
                                bps = 48 as u32;
                            }
                            _ => {
                                bps = 16 as u32;
                            }
                        }
                        bit_depth = (if fmt as u32 & AOM_IMG_FMT_HIGHBITDEPTH as u32 != 0 {
                            16
                        } else {
                            8
                        }) as u32;
                        match fmt as u32 {
                            258 | 769 | 263 | 261 | 2306 | 2817 | 2309 => {
                                xcs = 1 as u32;
                            }
                            _ => {
                                xcs = 0 as u32;
                            }
                        }
                        match fmt as u32 {
                            258 | 769 | 263 | 2817 | 2306 => {
                                ycs = 1 as u32;
                            }
                            _ => {
                                ycs = 0 as u32;
                            }
                        }
                        w = align_image_dimension(d_w, xcs, size_align) as u32;
                        c_assert!(
                            d_w <= w,
                            c"d_w <= w",
                            c"upstream/aom/aom/src/aom_image.c",
                            129,
                            c"img_alloc_helper"
                        );
                        h = align_image_dimension(d_h, ycs, size_align) as u32;
                        c_assert!(
                            d_h <= h,
                            c"d_h <= h",
                            c"upstream/aom/aom/src/aom_image.c",
                            131,
                            c"img_alloc_helper"
                        );
                        s = (w as u64).wrapping_add((2 as u32).wrapping_mul(border) as u64);
                        s = if fmt as u32 & AOM_IMG_FMT_PLANAR as u32 != 0 {
                            s
                        } else {
                            s.wrapping_mul(bps as u64).wrapping_div(bit_depth as u64)
                        };
                        s = s.wrapping_mul(bit_depth as u64).wrapping_div(8 as u64);
                        s = s.wrapping_add(stride_align as u64).wrapping_sub(1 as u64)
                            & !(stride_align as u64).wrapping_sub(1 as u64);
                        if !(s > i32::MAX as u64) {
                            stride_in_bytes = s as i32;
                            if img.is_null() {
                                img = calloc(
                                    1 as usize,
                                    ::core::mem::size_of::<aom_image_t>() as usize,
                                ) as *mut aom_image_t;
                                if img.is_null() {
                                    current_block = 0;
                                } else {
                                    (*img).self_allocd = 1;
                                    current_block = 1;
                                }
                            } else {
                                current_block = 1;
                            }
                            match current_block {
                                0 => {}
                                _ => {
                                    (*img).img_data = img_data;
                                    if img_data.is_null() {
                                        let alloc_size: u64 = if fmt as u32
                                            & AOM_IMG_FMT_PLANAR as u32
                                            != 0
                                        {
                                            (h.wrapping_add((2 as u32).wrapping_mul(border)) as u64)
                                                .wrapping_mul(stride_in_bytes as u64)
                                                .wrapping_mul(bps as u64)
                                                .wrapping_div(bit_depth as u64)
                                        } else {
                                            (h.wrapping_add((2 as u32).wrapping_mul(border)) as u64)
                                                .wrapping_mul(stride_in_bytes as u64)
                                        };
                                        if alloc_size != alloc_size as usize as u64 {
                                            current_block = 0;
                                        } else {
                                            if alloc_cb.is_some() {
                                                let padded_alloc_size: usize = (alloc_size
                                                    as usize)
                                                    .wrapping_add(buf_align as usize)
                                                    .wrapping_sub(1 as usize);
                                                (*img).img_data = alloc_cb
                                                    .expect("non-null function pointer")(
                                                    cb_priv,
                                                    padded_alloc_size,
                                                )
                                                    as *mut u8
                                                    as *mut u8;
                                                if !((*img).img_data).is_null() {
                                                    (*img).img_data =
                                                        (((*img).img_data as usize).wrapping_add(
                                                            buf_align.wrapping_sub(1 as u32)
                                                                as usize,
                                                        ) & !(buf_align.wrapping_sub(1 as u32)
                                                            as usize))
                                                            as *mut core::ffi::c_void
                                                            as *mut u8
                                                            as *mut u8;
                                                }
                                                (*img).img_data_owner = 0;
                                            } else {
                                                (*img).img_data = aom_memalign(
                                                    buf_align as usize,
                                                    alloc_size as usize,
                                                )
                                                    as *mut u8
                                                    as *mut u8;
                                                (*img).img_data_owner = 1;
                                            }
                                            (*img).sz = alloc_size as usize;
                                            current_block = 2;
                                        }
                                    } else {
                                        current_block = 2;
                                    }
                                    match current_block {
                                        0 => {}
                                        _ => {
                                            if !((*img).img_data).is_null() {
                                                (*img).fmt = fmt;
                                                (*img).bit_depth = bit_depth;
                                                (*img).w = w;
                                                (*img).h = h;
                                                (*img).x_chroma_shift = xcs;
                                                (*img).y_chroma_shift = ycs;
                                                (*img).bps = bps as i32;
                                                (*img).stride[AOM_PLANE_Y as usize] =
                                                    stride_in_bytes;
                                                (*img).stride[AOM_PLANE_V as usize] =
                                                    stride_in_bytes >> xcs;
                                                (*img).stride[AOM_PLANE_U as usize] =
                                                    (*img).stride[AOM_PLANE_V as usize];
                                                if fmt as u32 == AOM_IMG_FMT_NV12 as i32 as u32 {
                                                    (*img).stride[AOM_PLANE_U as usize] *= 2;
                                                    (*img).stride[AOM_PLANE_V as usize] = 0;
                                                }
                                                (*img).cp = AOM_CICP_CP_UNSPECIFIED;
                                                (*img).tc = AOM_CICP_TC_UNSPECIFIED;
                                                (*img).mc = AOM_CICP_MC_UNSPECIFIED;
                                                ret = aom_img_set_rect(
                                                    img, 0 as u32, 0 as u32, d_w, d_h, border,
                                                );
                                                c_assert!(
                                                    ret == 0,
                                                    c"ret == 0",
                                                    c"upstream/aom/aom/src/aom_image.c",
                                                    202,
                                                    c"img_alloc_helper"
                                                );
                                                return img;
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    aom_img_free(img);
    return 0 as *mut aom_image_t;
}
pub unsafe extern "C-unwind" fn aom_img_alloc_with_cb(
    img: *mut aom_image_t,
    fmt: aom_img_fmt_t,
    d_w: u32,
    d_h: u32,
    align: u32,
    alloc_cb: aom_alloc_img_data_cb_fn_t,
    cb_priv: *mut core::ffi::c_void,
) -> *mut aom_image_t {
    return img_alloc_helper(
        img,
        fmt,
        d_w,
        d_h,
        align,
        align,
        1 as u32,
        0 as u32,
        0 as *mut u8,
        alloc_cb,
        cb_priv,
    );
}
pub unsafe extern "C-unwind" fn aom_img_set_rect(
    img: *mut aom_image_t,
    mut x: u32,
    mut y: u32,
    w: u32,
    h: u32,
    border: u32,
) -> i32 {
    if x <= u32::MAX.wrapping_sub(w)
        && x.wrapping_add(w) <= (*img).w
        && y <= u32::MAX.wrapping_sub(h)
        && y.wrapping_add(h) <= (*img).h
    {
        (*img).d_w = w;
        (*img).d_h = h;
        x = x.wrapping_add(border);
        y = y.wrapping_add(border);
        if (*img).fmt as u32 & AOM_IMG_FMT_PLANAR as u32 == 0 {
            (*img).planes[AOM_PLANE_PACKED as usize] = ((*img).img_data)
                .offset(x.wrapping_mul((*img).bps as u32).wrapping_div(8 as u32) as isize)
                .offset(y.wrapping_mul((*img).stride[AOM_PLANE_PACKED as usize] as u32) as isize);
        } else {
            let bytes_per_sample: i32 = if (*img).fmt as u32 & AOM_IMG_FMT_HIGHBITDEPTH as u32 != 0
            {
                2
            } else {
                1
            };
            let mut data: *mut u8 = (*img).img_data;
            (*img).planes[AOM_PLANE_Y as usize] = data
                .offset(x.wrapping_mul(bytes_per_sample as u32) as isize)
                .offset(y.wrapping_mul((*img).stride[AOM_PLANE_Y as usize] as u32) as isize);
            data = data.offset(
                ((*img).h as usize)
                    .wrapping_add((2 as u32).wrapping_mul(border) as usize)
                    .wrapping_mul((*img).stride[AOM_PLANE_Y as usize] as usize)
                    as isize,
            );
            let uv_border_h: u32 = border >> (*img).y_chroma_shift;
            let uv_x: u32 = x >> (*img).x_chroma_shift;
            let uv_y: u32 = y >> (*img).y_chroma_shift;
            if (*img).fmt as u32 == AOM_IMG_FMT_NV12 as i32 as u32 {
                (*img).planes[AOM_PLANE_U as usize] = data
                    .offset(
                        uv_x.wrapping_mul(bytes_per_sample as u32)
                            .wrapping_mul(2 as u32) as isize,
                    )
                    .offset(uv_y.wrapping_mul((*img).stride[AOM_PLANE_U as usize] as u32) as isize);
                (*img).planes[AOM_PLANE_V as usize] = 0 as *mut u8;
            } else if (*img).fmt as u32 & AOM_IMG_FMT_UV_FLIP as u32 == 0 {
                (*img).planes[AOM_PLANE_U as usize] = data
                    .offset(uv_x.wrapping_mul(bytes_per_sample as u32) as isize)
                    .offset(uv_y.wrapping_mul((*img).stride[AOM_PLANE_U as usize] as u32) as isize);
                data = data.offset(
                    (((*img).h >> (*img).y_chroma_shift) as usize)
                        .wrapping_add((2 as u32).wrapping_mul(uv_border_h) as usize)
                        .wrapping_mul((*img).stride[AOM_PLANE_U as usize] as usize)
                        as isize,
                );
                (*img).planes[AOM_PLANE_V as usize] = data
                    .offset(uv_x.wrapping_mul(bytes_per_sample as u32) as isize)
                    .offset(uv_y.wrapping_mul((*img).stride[AOM_PLANE_V as usize] as u32) as isize);
            } else {
                (*img).planes[AOM_PLANE_V as usize] = data
                    .offset(uv_x.wrapping_mul(bytes_per_sample as u32) as isize)
                    .offset(uv_y.wrapping_mul((*img).stride[AOM_PLANE_V as usize] as u32) as isize);
                data = data.offset(
                    (((*img).h >> (*img).y_chroma_shift) as usize)
                        .wrapping_add((2 as u32).wrapping_mul(uv_border_h) as usize)
                        .wrapping_mul((*img).stride[AOM_PLANE_V as usize] as usize)
                        as isize,
                );
                (*img).planes[AOM_PLANE_U as usize] = data
                    .offset(uv_x.wrapping_mul(bytes_per_sample as u32) as isize)
                    .offset(uv_y.wrapping_mul((*img).stride[AOM_PLANE_U as usize] as u32) as isize);
            }
        }
        return 0;
    }
    return -1;
}
pub unsafe extern "C-unwind" fn aom_img_free(img: *mut aom_image_t) {
    if !img.is_null() {
        aom_img_remove_metadata(img);
        if !((*img).img_data).is_null() && (*img).img_data_owner != 0 {
            aom_free((*img).img_data as *mut core::ffi::c_void);
        }
        if (*img).self_allocd != 0 {
            free(img as *mut core::ffi::c_void);
        }
    }
}
pub unsafe extern "C-unwind" fn aom_img_plane_width(img: *const aom_image_t, plane: i32) -> i32 {
    if plane > 0 {
        return (((*img).d_w).wrapping_add((*img).x_chroma_shift) >> (*img).x_chroma_shift) as i32;
    } else {
        return (*img).d_w as i32;
    };
}
pub unsafe extern "C-unwind" fn aom_img_plane_height(img: *const aom_image_t, plane: i32) -> i32 {
    if plane > 0 {
        return (((*img).d_h).wrapping_add((*img).y_chroma_shift) >> (*img).y_chroma_shift) as i32;
    } else {
        return (*img).d_h as i32;
    };
}
pub unsafe extern "C-unwind" fn aom_img_metadata_alloc(
    type_0: u32,
    data: *const u8,
    sz: usize,
    insert_flag: aom_metadata_insert_flags_t,
) -> *mut aom_metadata_t {
    if data.is_null() || sz == 0 as usize {
        return 0 as *mut aom_metadata_t;
    }
    let metadata: *mut aom_metadata_t =
        malloc(::core::mem::size_of::<aom_metadata_t>() as usize) as *mut aom_metadata_t;
    if metadata.is_null() {
        return 0 as *mut aom_metadata_t;
    }
    (*metadata).type_0 = type_0;
    (*metadata).payload = malloc(sz) as *mut u8;
    if ((*metadata).payload).is_null() {
        free(metadata as *mut core::ffi::c_void);
        return 0 as *mut aom_metadata_t;
    }
    memcpy(
        (*metadata).payload as *mut core::ffi::c_void,
        data as *const core::ffi::c_void,
        sz,
    );
    (*metadata).sz = sz;
    (*metadata).insert_flag = insert_flag;
    return metadata;
}
pub unsafe extern "C-unwind" fn aom_img_metadata_free(metadata: *mut aom_metadata_t) {
    if !metadata.is_null() {
        if !((*metadata).payload).is_null() {
            free((*metadata).payload as *mut core::ffi::c_void);
        }
        free(metadata as *mut core::ffi::c_void);
    }
}
pub unsafe extern "C-unwind" fn aom_img_metadata_array_alloc(
    sz: usize,
) -> *mut aom_metadata_array_t {
    let arr: *mut aom_metadata_array_t = calloc(
        1 as usize,
        ::core::mem::size_of::<aom_metadata_array_t>() as usize,
    ) as *mut aom_metadata_array_t;
    if arr.is_null() {
        return 0 as *mut aom_metadata_array_t;
    }
    if sz > 0 as usize {
        (*arr).metadata_array = calloc(sz, ::core::mem::size_of::<*mut aom_metadata_t>() as usize)
            as *mut *mut aom_metadata_t;
        if ((*arr).metadata_array).is_null() {
            aom_img_metadata_array_free(arr);
            return 0 as *mut aom_metadata_array_t;
        }
        (*arr).sz = sz;
    }
    return arr;
}
pub unsafe extern "C-unwind" fn aom_img_metadata_array_free(arr: *mut aom_metadata_array_t) {
    if !arr.is_null() {
        if !((*arr).metadata_array).is_null() {
            let mut i: usize = 0 as usize;
            while i < (*arr).sz {
                aom_img_metadata_free(*((*arr).metadata_array).offset(i as isize));
                i = i.wrapping_add(1);
            }
            free((*arr).metadata_array as *mut core::ffi::c_void);
        }
        free(arr as *mut core::ffi::c_void);
    }
}
pub unsafe extern "C-unwind" fn aom_img_remove_metadata(img: *mut aom_image_t) {
    if !img.is_null() && !((*img).metadata).is_null() {
        aom_img_metadata_array_free((*img).metadata);
        (*img).metadata = 0 as *mut aom_metadata_array_t;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn allocation_overflow_paths_fail_cleanly() {
        // SAFETY: Passing oversized dimensions exercises libaom's overflow
        // guards; null return is expected and checked.
        unsafe {
            let huge = img_alloc_helper(
                core::ptr::null_mut(),
                AOM_IMG_FMT_I420,
                u32::MAX,
                u32::MAX,
                16,
                16,
                1,
                0,
                core::ptr::null_mut(),
                None,
                core::ptr::null_mut(),
            );
            assert!(huge.is_null(), "expected overflow rejection for u32::MAX");

            let huge_border = img_alloc_helper(
                core::ptr::null_mut(),
                AOM_IMG_FMT_I42016,
                1 << 20,
                1 << 20,
                32,
                32,
                32,
                128,
                core::ptr::null_mut(),
                None,
                core::ptr::null_mut(),
            );
            assert!(
                huge_border.is_null(),
                "expected overflow rejection with border"
            );
        }
    }
}
