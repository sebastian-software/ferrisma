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

// Ported from upstream/aom/aom_scale/generic/yv12config.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use ::core::mem::MaybeUninit;

use crate::aom::aom_image::{
    aom_img_metadata_alloc, aom_img_metadata_array_alloc, aom_img_metadata_array_free,
};
use crate::aom_dsp::flow_estimation::corner_detect::{
    av1_alloc_corner_list, av1_free_corner_list, av1_get_corner_list_size,
};
use crate::aom_dsp::pyramid::{aom_alloc_pyramid, aom_free_pyramid, aom_get_pyramid_alloc_size};
use crate::aom_mem::aom_mem::{aom_free, aom_memalign};
use crate::platform::c_assert;
use crate::types::*;

#[forbid(unsafe_code)]
mod core {
    use ::core::mem::MaybeUninit;

    use crate::types::{
        yv12_buffer_config_buffers, yv12_buffer_config_crop_heights,
        yv12_buffer_config_crop_widths, yv12_buffer_config_heights,
        yv12_buffer_config_plane_buffers, yv12_buffer_config_plane_crop_heights,
        yv12_buffer_config_plane_crop_widths, yv12_buffer_config_plane_heights,
        yv12_buffer_config_plane_strides, yv12_buffer_config_plane_widths,
        yv12_buffer_config_strides, yv12_buffer_config_widths, AOM_MAX_ALLOCABLE_MEMORY,
        REF_FRAMES, YV12_BUFFER_CONFIG, YV12_FLAG_HIGHBITDEPTH,
    };

    pub(super) const BUFFER_ALLOC_ALIGN: usize = 32;
    const ALIGN_ADDR_EXTRA_SIZE: u64 = 31;
    const MAX_FRAME_ALLOCABLE_BYTES: u64 = AOM_MAX_ALLOCABLE_MEMORY / (REF_FRAMES as u64);

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub(super) struct FrameBufferLayout {
        pub width: i32,
        pub height: i32,
        pub aligned_width: i32,
        pub aligned_height: i32,
        pub uv_width: i32,
        pub uv_height: i32,
        pub uv_crop_width: i32,
        pub uv_crop_height: i32,
        pub y_stride: i32,
        pub uv_stride: i32,
        pub border: i32,
        pub uv_border_w: i32,
        pub uv_border_h: i32,
        pub ss_x: i32,
        pub ss_y: i32,
        pub yplane_size: u64,
        pub uvplane_size: u64,
        pub frame_size: usize,
        pub external_frame_size: Option<usize>,
        pub aom_byte_align: usize,
        pub high_bit_depth: bool,
        pub alloc_y_plane_only: bool,
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub(super) struct PlaneOffsets {
        pub y: usize,
        pub uv: Option<(usize, usize)>,
    }

    #[inline]
    pub(super) fn calc_y_stride(aligned_width: i32, border: i32) -> i32 {
        (aligned_width + 2 * border + 31) & !31
    }

    #[inline]
    pub(super) fn calc_y_stride_checked(aligned_width: i32, border: i32) -> Option<i32> {
        let twice_border = border.checked_mul(2)?;
        let raw = aligned_width.checked_add(twice_border)?.checked_add(31)?;
        Some(raw & !31)
    }

    #[inline]
    pub(super) fn align_up_delta(addr: usize, align: usize) -> usize {
        debug_assert!(align.is_power_of_two());
        addr.wrapping_neg() & (align - 1)
    }

    pub(super) fn compute_frame_buffer_layout(
        width: i32,
        height: i32,
        ss_x: i32,
        ss_y: i32,
        use_highbitdepth: i32,
        border: i32,
        byte_alignment: i32,
        alloc_y_plane_only: bool,
        extra_alloc_size: u64,
    ) -> Option<FrameBufferLayout> {
        if width < 0
            || height < 0
            || ss_x < 0
            || ss_y < 0
            || ss_x >= 31
            || ss_y >= 31
            || use_highbitdepth < 0
            || border < 0
            || byte_alignment < 0
        {
            return None;
        }
        // Only support allocating buffers whose border is a multiple of 32.
        if (border & 0x1f) != 0 {
            return None;
        }
        let aom_byte_align = if byte_alignment == 0 {
            1usize
        } else {
            byte_alignment as usize
        };
        if !aom_byte_align.is_power_of_two() {
            return None;
        }

        let aligned_width = width.checked_add(7)? & !7;
        let aligned_height = height.checked_add(7)? & !7;
        let uv_width = aligned_width >> ss_x;
        let uv_height = aligned_height >> ss_y;
        let uv_crop_width = width.checked_add(ss_x)? >> ss_x;
        let uv_crop_height = height.checked_add(ss_y)? >> ss_y;
        let uv_border_w = border >> ss_x;
        let uv_border_h = border >> ss_y;

        let y_stride = calc_y_stride_checked(aligned_width, border)?;
        let y_rows = (aligned_height as u64).checked_add((border as u64).checked_mul(2)?)?;
        let yplane_size = y_rows
            .checked_mul(y_stride as u64)?
            .checked_add(byte_alignment as u64)?;

        let (uv_stride, uvplane_size) = if alloc_y_plane_only {
            (0, 0)
        } else {
            let stride = y_stride >> ss_x;
            let rows = (uv_height as u64).checked_add((uv_border_h as u64).checked_mul(2)?)?;
            let size = rows
                .checked_mul(stride as u64)?
                .checked_add(byte_alignment as u64)?;
            (stride, size)
        };

        let sample_scale = (use_highbitdepth as u64).checked_add(1)?;
        let plane_samples = uvplane_size.checked_mul(2)?.checked_add(yplane_size)?;
        let frame_size_u64 = sample_scale.checked_mul(plane_samples)?;
        let alloc_size = frame_size_u64.checked_add(extra_alloc_size)?;
        if alloc_size > MAX_FRAME_ALLOCABLE_BYTES {
            return None;
        }
        let frame_size = usize::try_from(frame_size_u64).ok()?;
        let external_frame_size = frame_size_u64
            .checked_add(ALIGN_ADDR_EXTRA_SIZE)
            .and_then(|v| usize::try_from(v).ok());

        Some(FrameBufferLayout {
            width,
            height,
            aligned_width,
            aligned_height,
            uv_width,
            uv_height,
            uv_crop_width,
            uv_crop_height,
            y_stride,
            uv_stride,
            border,
            uv_border_w,
            uv_border_h,
            ss_x,
            ss_y,
            yplane_size,
            uvplane_size,
            frame_size,
            external_frame_size,
            aom_byte_align,
            high_bit_depth: use_highbitdepth != 0,
            alloc_y_plane_only,
        })
    }

    pub(super) fn compute_8bit_plane_offsets(
        base_addr: usize,
        layout: &FrameBufferLayout,
    ) -> Option<PlaneOffsets> {
        let y_unaligned = (layout.border as usize)
            .checked_mul(layout.y_stride as usize)?
            .checked_add(layout.border as usize)?;
        let y = y_unaligned.checked_add(align_up_delta(
            base_addr.wrapping_add(y_unaligned),
            layout.aom_byte_align,
        ))?;
        let uv = if layout.alloc_y_plane_only {
            None
        } else {
            let yplane = usize::try_from(layout.yplane_size).ok()?;
            let uvplane = usize::try_from(layout.uvplane_size).ok()?;
            let uv_border_off = (layout.uv_border_h as usize)
                .checked_mul(layout.uv_stride as usize)?
                .checked_add(layout.uv_border_w as usize)?;
            let u_unaligned = yplane.checked_add(uv_border_off)?;
            let u = u_unaligned.checked_add(align_up_delta(
                base_addr.wrapping_add(u_unaligned),
                layout.aom_byte_align,
            ))?;
            let v_unaligned = yplane.checked_add(uvplane)?.checked_add(uv_border_off)?;
            let v = v_unaligned.checked_add(align_up_delta(
                base_addr.wrapping_add(v_unaligned),
                layout.aom_byte_align,
            ))?;
            Some((u, v))
        };
        Some(PlaneOffsets { y, uv })
    }

    /// Computes `CONVERT_TO_BYTEPTR`-encoded half-addresses for high-bit-depth
    /// plane pointers without invoking out-of-bounds pointer arithmetic.
    pub(super) fn compute_highbd_half_addrs(
        base_addr: usize,
        layout: &FrameBufferLayout,
    ) -> Option<PlaneOffsets> {
        let half_base = base_addr >> 1;
        let y_off = (layout.border as usize)
            .checked_mul(layout.y_stride as usize)?
            .checked_add(layout.border as usize)?;
        let y_raw = half_base.checked_add(y_off)?;
        let y = y_raw.checked_add(align_up_delta(y_raw, layout.aom_byte_align))?;
        let uv = if layout.alloc_y_plane_only {
            None
        } else {
            let yplane = usize::try_from(layout.yplane_size).ok()?;
            let uvplane = usize::try_from(layout.uvplane_size).ok()?;
            let uv_border_off = (layout.uv_border_h as usize)
                .checked_mul(layout.uv_stride as usize)?
                .checked_add(layout.uv_border_w as usize)?;
            let u_raw = half_base.checked_add(yplane)?.checked_add(uv_border_off)?;
            let u = u_raw.checked_add(align_up_delta(u_raw, layout.aom_byte_align))?;
            let v_raw = half_base
                .checked_add(yplane)?
                .checked_add(uvplane)?
                .checked_add(uv_border_off)?;
            let v = v_raw.checked_add(align_up_delta(v_raw, layout.aom_byte_align))?;
            Some((u, v))
        };
        Some(PlaneOffsets { y, uv })
    }

    #[inline]
    pub(super) fn zero_yv12_alloc(buf: &mut [MaybeUninit<u8>]) {
        buf.fill(MaybeUninit::new(0));
    }

    pub(super) fn apply_layout_fields(
        ybf: &mut YV12_BUFFER_CONFIG,
        layout: &FrameBufferLayout,
        y_buffer: *mut u8,
        u_buffer: *mut u8,
        v_buffer: *mut u8,
    ) {
        ybf.c2rust_unnamed_1 = yv12_buffer_config_crop_widths {
            c2rust_unnamed: yv12_buffer_config_plane_crop_widths {
                y_crop_width: layout.width,
                uv_crop_width: layout.uv_crop_width,
            },
        };
        ybf.c2rust_unnamed_2 = yv12_buffer_config_crop_heights {
            c2rust_unnamed: yv12_buffer_config_plane_crop_heights {
                y_crop_height: layout.height,
                uv_crop_height: layout.uv_crop_height,
            },
        };
        ybf.c2rust_unnamed = yv12_buffer_config_widths {
            c2rust_unnamed: yv12_buffer_config_plane_widths {
                y_width: layout.aligned_width,
                uv_width: layout.uv_width,
            },
        };
        ybf.c2rust_unnamed_0 = yv12_buffer_config_heights {
            c2rust_unnamed: yv12_buffer_config_plane_heights {
                y_height: layout.aligned_height,
                uv_height: layout.uv_height,
            },
        };
        ybf.c2rust_unnamed_3 = yv12_buffer_config_strides {
            c2rust_unnamed: yv12_buffer_config_plane_strides {
                y_stride: layout.y_stride,
                uv_stride: layout.uv_stride,
            },
        };
        ybf.c2rust_unnamed_4 = yv12_buffer_config_buffers {
            c2rust_unnamed: yv12_buffer_config_plane_buffers {
                y_buffer,
                u_buffer,
                v_buffer,
            },
        };
        ybf.border = layout.border;
        ybf.frame_size = layout.frame_size;
        ybf.subsampling_x = layout.ss_x;
        ybf.subsampling_y = layout.ss_y;
        ybf.flags = if layout.high_bit_depth {
            YV12_FLAG_HIGHBITDEPTH
        } else {
            0
        };
        ybf.use_external_reference_buffers = 0;
    }
}

#[inline]
pub(crate) extern "C-unwind" fn aom_calc_y_stride(aligned_width: i32, border: i32) -> i32 {
    core::calc_y_stride(aligned_width, border)
}

// SAFETY: caller guarantees `ybf` is either null or points to a valid
// `YV12_BUFFER_CONFIG` whose owned `buffer_alloc` (when `buffer_alloc_sz > 0`),
// `y_pyramid`, `corners`, and `metadata` pointers were allocated by their
// corresponding libaom allocators.
pub unsafe extern "C-unwind" fn aom_free_frame_buffer(ybf: *mut YV12_BUFFER_CONFIG) -> i32 {
    if ybf.is_null() {
        return AOM_CODEC_MEM_ERROR as i32;
    }
    if (*ybf).buffer_alloc_sz > 0 {
        aom_free((*ybf).buffer_alloc.cast());
    }
    if !(*ybf).y_pyramid.is_null() {
        aom_free_pyramid((*ybf).y_pyramid);
    }
    if !(*ybf).corners.is_null() {
        av1_free_corner_list((*ybf).corners);
    }
    aom_remove_metadata_from_frame_buffer(ybf);
    ::core::ptr::write_bytes(ybf, 0, 1);
    0
}

// SAFETY: caller guarantees `ybf` is either null or points to a valid
// `YV12_BUFFER_CONFIG`. When `cb` is `Some`, caller guarantees `fb` is a valid
// writable `aom_codec_frame_buffer_t` not aliasing `ybf`, and `cb` upholds the
// libaom external frame buffer callback contract for `cb_priv`.
pub unsafe extern "C-unwind" fn aom_realloc_frame_buffer(
    ybf: *mut YV12_BUFFER_CONFIG,
    width: i32,
    height: i32,
    ss_x: i32,
    ss_y: i32,
    use_highbitdepth: i32,
    border: i32,
    byte_alignment: i32,
    fb: *mut aom_codec_frame_buffer_t,
    cb: aom_get_frame_buffer_cb_fn_t,
    cb_priv: *mut ::core::ffi::c_void,
    alloc_pyramid: bool,
    alloc_y_plane_only: i32,
) -> i32 {
    if ybf.is_null() {
        return AOM_CODEC_MEM_ERROR as i32;
    }

    let extra_alloc_size = if alloc_pyramid {
        let pyramid_sz = aom_get_pyramid_alloc_size(width, height, use_highbitdepth != 0) as u64;
        let corner_sz = av1_get_corner_list_size() as u64;
        match pyramid_sz.checked_add(corner_sz) {
            Some(total) => total,
            None => return AOM_CODEC_MEM_ERROR as i32,
        }
    } else {
        0
    };

    let Some(layout) = core::compute_frame_buffer_layout(
        width,
        height,
        ss_x,
        ss_y,
        use_highbitdepth,
        border,
        byte_alignment,
        alloc_y_plane_only != 0,
        extra_alloc_size,
    ) else {
        return AOM_CODEC_MEM_ERROR as i32;
    };

    if let Some(get_fb) = cb {
        let Some(external_frame_size) = layout.external_frame_size else {
            return AOM_CODEC_MEM_ERROR as i32;
        };
        c_assert!(
            !fb.is_null(),
            c"fb != NULL",
            c"upstream/aom/aom_scale/generic/yv12config.c",
            102,
            c"realloc_frame_buffer_aligned"
        );
        if fb.is_null() {
            return AOM_CODEC_MEM_ERROR as i32;
        }
        // Do not hold `&mut *ybf` across external callback invocation.
        if get_fb(cb_priv, external_frame_size, fb) < 0 {
            return AOM_CODEC_MEM_ERROR as i32;
        }
        let fb_data = (*fb).data;
        let fb_size = (*fb).size;
        if fb_data.is_null() || fb_size < external_frame_size {
            return AOM_CODEC_MEM_ERROR as i32;
        }
        let align_delta = core::align_up_delta(fb_data.addr(), core::BUFFER_ALLOC_ALIGN);
        (*ybf).buffer_alloc = fb_data.add(align_delta);
    } else if layout.frame_size > (*ybf).buffer_alloc_sz {
        let old_alloc = (*ybf).buffer_alloc;
        (*ybf).buffer_alloc = ::core::ptr::null_mut();
        (*ybf).buffer_alloc_sz = 0;
        aom_free(old_alloc.cast());

        let allocated = aom_memalign(core::BUFFER_ALLOC_ALIGN, layout.frame_size).cast::<u8>();
        if allocated.is_null() {
            return AOM_CODEC_MEM_ERROR as i32;
        }
        if layout.frame_size > 0 {
            let uninit = ::core::slice::from_raw_parts_mut(
                allocated.cast::<MaybeUninit<u8>>(),
                layout.frame_size,
            );
            core::zero_yv12_alloc(uninit);
        }
        (*ybf).buffer_alloc = allocated;
        (*ybf).buffer_alloc_sz = layout.frame_size;
    }

    let base = (*ybf).buffer_alloc;
    let (y_buffer, u_buffer, v_buffer) = if base.is_null() {
        (
            ::core::ptr::null_mut(),
            ::core::ptr::null_mut(),
            ::core::ptr::null_mut(),
        )
    } else if layout.high_bit_depth {
        // Expose `base` provenance so downstream `CONVERT_TO_SHORTPTR`
        // (`(addr << 1) as *mut u16`) recovers valid provenance for the
        // `u16` buffer without performing out-of-bounds `.offset()` on halved
        // addresses.
        let base_addr = base.expose_provenance();
        let Some(addrs) = core::compute_highbd_half_addrs(base_addr, &layout) else {
            return AOM_CODEC_MEM_ERROR as i32;
        };
        let y_ptr = ::core::ptr::without_provenance_mut(addrs.y);
        let (u_ptr, v_ptr) = match addrs.uv {
            Some((u, v)) => (
                ::core::ptr::without_provenance_mut(u),
                ::core::ptr::without_provenance_mut(v),
            ),
            None => (::core::ptr::null_mut(), ::core::ptr::null_mut()),
        };
        (y_ptr, u_ptr, v_ptr)
    } else {
        let Some(offsets) = core::compute_8bit_plane_offsets(base.addr(), &layout) else {
            return AOM_CODEC_MEM_ERROR as i32;
        };
        let y_ptr = base.add(offsets.y);
        let (u_ptr, v_ptr) = match offsets.uv {
            Some((u, v)) => (base.add(u), base.add(v)),
            None => (::core::ptr::null_mut(), ::core::ptr::null_mut()),
        };
        (y_ptr, u_ptr, v_ptr)
    };

    core::apply_layout_fields(&mut *ybf, &layout, y_buffer, u_buffer, v_buffer);

    if !(*ybf).y_pyramid.is_null() {
        let old_pyramid = (*ybf).y_pyramid;
        (*ybf).y_pyramid = ::core::ptr::null_mut();
        aom_free_pyramid(old_pyramid);
    }
    if !(*ybf).corners.is_null() {
        let old_corners = (*ybf).corners;
        (*ybf).corners = ::core::ptr::null_mut();
        av1_free_corner_list(old_corners);
    }
    if alloc_pyramid {
        let pyramid = aom_alloc_pyramid(width, height, use_highbitdepth != 0);
        if pyramid.is_null() {
            return AOM_CODEC_MEM_ERROR as i32;
        }
        let corners = av1_alloc_corner_list();
        if corners.is_null() {
            aom_free_pyramid(pyramid);
            return AOM_CODEC_MEM_ERROR as i32;
        }
        (*ybf).y_pyramid = pyramid;
        (*ybf).corners = corners;
    }
    (*ybf).corrupted = 0;
    0
}

// SAFETY: caller guarantees `ybf` is either null or points to a valid
// `YV12_BUFFER_CONFIG` (zero-initialized or previously allocated).
pub unsafe extern "C-unwind" fn aom_alloc_frame_buffer(
    ybf: *mut YV12_BUFFER_CONFIG,
    width: i32,
    height: i32,
    ss_x: i32,
    ss_y: i32,
    use_highbitdepth: i32,
    border: i32,
    byte_alignment: i32,
    alloc_pyramid: bool,
    alloc_y_plane_only: i32,
) -> i32 {
    if ybf.is_null() {
        return AOM_CODEC_MEM_ERROR as i32;
    }
    aom_free_frame_buffer(ybf);
    aom_realloc_frame_buffer(
        ybf,
        width,
        height,
        ss_x,
        ss_y,
        use_highbitdepth,
        border,
        byte_alignment,
        ::core::ptr::null_mut(),
        None,
        ::core::ptr::null_mut(),
        alloc_pyramid,
        alloc_y_plane_only,
    )
}

// SAFETY: caller guarantees `ybf` is either null or points to a valid
// `YV12_BUFFER_CONFIG` whose non-null `metadata` pointer was allocated by
// `aom_img_metadata_array_alloc`.
pub unsafe extern "C-unwind" fn aom_remove_metadata_from_frame_buffer(
    ybf: *mut YV12_BUFFER_CONFIG,
) {
    if !ybf.is_null() && !(*ybf).metadata.is_null() {
        let meta = (*ybf).metadata;
        (*ybf).metadata = ::core::ptr::null_mut();
        aom_img_metadata_array_free(meta);
    }
}

// SAFETY: caller guarantees `ybf` and `arr` are either null or point to valid
// `YV12_BUFFER_CONFIG` and `aom_metadata_array_t` structs, and when
// `(*arr).metadata_array` is non-null it points to `(*arr).sz` readable
// non-null `aom_metadata_t` entries.
pub unsafe extern "C-unwind" fn aom_copy_metadata_to_frame_buffer(
    ybf: *mut YV12_BUFFER_CONFIG,
    arr: *const aom_metadata_array_t,
) -> i32 {
    if ybf.is_null() || arr.is_null() || (*arr).metadata_array.is_null() {
        return -1;
    }
    if (*ybf).metadata == arr.cast_mut() {
        return 0;
    }
    aom_remove_metadata_from_frame_buffer(ybf);
    let sz = (*arr).sz;
    let dst_arr = aom_img_metadata_array_alloc(sz);
    if dst_arr.is_null() {
        return -1;
    }
    (*ybf).metadata = dst_arr;
    let dst_sz = (*dst_arr).sz;
    let mut failed = false;
    if dst_sz > 0 {
        let src_entries = ::core::slice::from_raw_parts((*arr).metadata_array, dst_sz);
        let dst_entries = ::core::slice::from_raw_parts_mut((*dst_arr).metadata_array, dst_sz);
        for (dst_slot, &src_ptr) in dst_entries.iter_mut().zip(src_entries) {
            if src_ptr.is_null() {
                failed = true;
                break;
            }
            let src = &*src_ptr;
            let copied = aom_img_metadata_alloc(src.type_0, src.payload, src.sz, src.insert_flag);
            if copied.is_null() {
                failed = true;
                break;
            }
            *dst_slot = copied;
        }
    }
    if failed {
        aom_img_metadata_array_free(dst_arr);
        (*ybf).metadata = ::core::ptr::null_mut();
        return -1;
    }
    (*dst_arr).sz = sz;
    0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::aom_ports::mem::CONVERT_TO_SHORTPTR;

    fn zeroed_ybf() -> YV12_BUFFER_CONFIG {
        // SAFETY: `YV12_BUFFER_CONFIG` is a C POD struct of integers, pointers,
        // and integer-backed CICP typedefs where all-zeros is a valid state.
        unsafe { ::core::mem::zeroed() }
    }

    #[test]
    fn layout_rejects_unaligned_border_negative_and_overflow() {
        // Unaligned border (must be a multiple of 32).
        assert!(core::compute_frame_buffer_layout(64, 64, 1, 1, 0, 16, 0, false, 0).is_none());
        // Negative inputs.
        assert!(core::compute_frame_buffer_layout(-1, 64, 1, 1, 0, 32, 0, false, 0).is_none());
        assert!(core::compute_frame_buffer_layout(64, -1, 1, 1, 0, 32, 0, false, 0).is_none());
        assert!(core::compute_frame_buffer_layout(64, 64, -1, 0, 0, 32, 0, false, 0).is_none());
        assert!(core::compute_frame_buffer_layout(64, 64, 0, 0, 0, -32, 0, false, 0).is_none());
        // Non-power-of-two byte alignment.
        assert!(core::compute_frame_buffer_layout(64, 64, 1, 1, 0, 32, 48, false, 0).is_none());
        // Overflow in aligned dimensions and allocation cap.
        assert!(
            core::compute_frame_buffer_layout(i32::MAX, 64, 0, 0, 0, 32, 0, false, 0).is_none()
        );
        assert!(
            core::compute_frame_buffer_layout(65536, 65536, 0, 0, 0, 32, 0, false, 0).is_none()
        );
        assert!(
            core::compute_frame_buffer_layout(64, 64, 0, 0, 0, 32, 0, false, u64::MAX).is_none()
        );
    }

    #[test]
    fn alloc_8bit_and_highbd_alignment_and_reuse() {
        let mut ybf = zeroed_ybf();
        // SAFETY: allocates, inspects, reallocates, and frees a local frame buffer.
        unsafe {
            // Null target fails cleanly.
            assert_eq!(
                aom_alloc_frame_buffer(::core::ptr::null_mut(), 32, 32, 1, 1, 0, 32, 64, false, 0),
                AOM_CODEC_MEM_ERROR as i32
            );
            assert_eq!(
                aom_free_frame_buffer(::core::ptr::null_mut()),
                AOM_CODEC_MEM_ERROR as i32
            );

            // 8-bit 4:2:0 allocation with 64-byte plane alignment and odd crop size.
            assert_eq!(
                aom_alloc_frame_buffer(&raw mut ybf, 37, 29, 1, 1, 0, 32, 64, false, 0),
                0
            );
            assert_eq!(ybf.flags, 0);
            assert_eq!(ybf.c2rust_unnamed_1.c2rust_unnamed.y_crop_width, 37);
            assert_eq!(ybf.c2rust_unnamed_2.c2rust_unnamed.y_crop_height, 29);
            assert_eq!(ybf.c2rust_unnamed.c2rust_unnamed.y_width, 40);
            assert_eq!(ybf.c2rust_unnamed_0.c2rust_unnamed.y_height, 32);
            assert_eq!(ybf.c2rust_unnamed_1.c2rust_unnamed.uv_crop_width, 19);
            assert_eq!(ybf.c2rust_unnamed_2.c2rust_unnamed.uv_crop_height, 15);
            assert_eq!(ybf.buffer_alloc.addr() % 32, 0);
            assert_eq!(ybf.c2rust_unnamed_4.c2rust_unnamed.y_buffer.addr() % 64, 0);
            assert_eq!(ybf.c2rust_unnamed_4.c2rust_unnamed.u_buffer.addr() % 64, 0);
            assert_eq!(ybf.c2rust_unnamed_4.c2rust_unnamed.v_buffer.addr() % 64, 0);

            // Reallocating to a smaller size reuses `buffer_alloc`.
            let initial_alloc = ybf.buffer_alloc;
            let initial_sz = ybf.buffer_alloc_sz;
            assert_eq!(
                aom_realloc_frame_buffer(
                    &raw mut ybf,
                    16,
                    16,
                    1,
                    1,
                    0,
                    32,
                    32,
                    ::core::ptr::null_mut(),
                    None,
                    ::core::ptr::null_mut(),
                    false,
                    1,
                ),
                0
            );
            assert_eq!(ybf.buffer_alloc, initial_alloc);
            assert_eq!(ybf.buffer_alloc_sz, initial_sz);
            assert!(ybf.c2rust_unnamed_4.c2rust_unnamed.u_buffer.is_null());
            assert!(ybf.c2rust_unnamed_4.c2rust_unnamed.v_buffer.is_null());

            // High-bit-depth allocation produces valid `CONVERT_TO_SHORTPTR`-decodable planes.
            assert_eq!(
                aom_alloc_frame_buffer(&raw mut ybf, 24, 20, 1, 1, 1, 32, 32, false, 0),
                0
            );
            assert_eq!(ybf.flags, YV12_FLAG_HIGHBITDEPTH);
            let y16 = CONVERT_TO_SHORTPTR(ybf.c2rust_unnamed_4.c2rust_unnamed.y_buffer);
            assert_eq!(y16.addr() % (32 * 2), 0);
            // Write and read a sample via the decoded `u16` pointer (verifies Miri provenance).
            *y16 = 0x03FF;
            assert_eq!(*y16, 0x03FF);

            assert_eq!(aom_free_frame_buffer(&raw mut ybf), 0);
            assert!(ybf.buffer_alloc.is_null());
            assert_eq!(ybf.buffer_alloc_sz, 0);
        }
    }

    #[test]
    fn external_buffer_callback_alignment_and_error_paths() {
        struct ExtState {
            storage: Vec<u8>,
            offset: usize,
            fail: bool,
            short_size: bool,
            ybf_ptr: *const YV12_BUFFER_CONFIG,
            observed_alloc_sz: usize,
        }

        unsafe extern "C-unwind" fn get_ext_fb(
            cb_priv: *mut ::core::ffi::c_void,
            min_size: usize,
            fb: *mut aom_codec_frame_buffer_t,
        ) -> i32 {
            let state = &mut *cb_priv.cast::<ExtState>();
            // Verify Miri permits reading `*ybf` during the external callback
            // (proving `aom_realloc_frame_buffer` does not hold `&mut *ybf`).
            state.observed_alloc_sz = (*state.ybf_ptr).buffer_alloc_sz;
            if state.fail {
                return -1;
            }
            let needed = min_size + state.offset;
            if state.storage.len() < needed {
                state.storage.resize(needed, 0);
            }
            (*fb).data = state.storage.as_mut_ptr().add(state.offset);
            (*fb).size = if state.short_size {
                min_size.saturating_sub(1)
            } else {
                min_size
            };
            0
        }

        let mut ybf = zeroed_ybf();
        let mut fb = aom_codec_frame_buffer_t {
            data: ::core::ptr::null_mut(),
            size: 0,
            priv_0: ::core::ptr::null_mut(),
        };
        let mut state = ExtState {
            storage: Vec::new(),
            offset: 7, // intentionally misaligned base pointer
            fail: false,
            short_size: false,
            ybf_ptr: &raw const ybf,
            observed_alloc_sz: usize::MAX,
        };

        // SAFETY: exercises external buffer callback with misaligned backing storage
        // and both failure modes, without retaining dangling pointers.
        unsafe {
            assert_eq!(
                aom_realloc_frame_buffer(
                    &raw mut ybf,
                    32,
                    24,
                    1,
                    1,
                    0,
                    32,
                    32,
                    &raw mut fb,
                    Some(get_ext_fb),
                    (&raw mut state).cast::<::core::ffi::c_void>(),
                    false,
                    0,
                ),
                0
            );
            assert_eq!(state.observed_alloc_sz, 0);
            assert_eq!(ybf.buffer_alloc.addr() % 32, 0);
            assert_eq!(ybf.buffer_alloc_sz, 0);
            *ybf.c2rust_unnamed_4.c2rust_unnamed.y_buffer = 77;
            assert_eq!(*ybf.c2rust_unnamed_4.c2rust_unnamed.y_buffer, 77);

            // Callback reporting insufficient size is rejected.
            state.short_size = true;
            state.ybf_ptr = &raw const ybf;
            assert_eq!(
                aom_realloc_frame_buffer(
                    &raw mut ybf,
                    32,
                    24,
                    1,
                    1,
                    0,
                    32,
                    32,
                    &raw mut fb,
                    Some(get_ext_fb),
                    (&raw mut state).cast::<::core::ffi::c_void>(),
                    false,
                    0,
                ),
                AOM_CODEC_MEM_ERROR as i32
            );

            // Callback failure is rejected.
            state.short_size = false;
            state.fail = true;
            state.ybf_ptr = &raw const ybf;
            assert_eq!(
                aom_realloc_frame_buffer(
                    &raw mut ybf,
                    32,
                    24,
                    1,
                    1,
                    0,
                    32,
                    32,
                    &raw mut fb,
                    Some(get_ext_fb),
                    (&raw mut state).cast::<::core::ffi::c_void>(),
                    false,
                    0,
                ),
                AOM_CODEC_MEM_ERROR as i32
            );

            // `buffer_alloc_sz == 0`, so `aom_free_frame_buffer` does not free external memory.
            assert_eq!(aom_free_frame_buffer(&raw mut ybf), 0);
        }
    }

    #[test]
    fn metadata_copy_self_copy_and_remove() {
        let mut ybf = zeroed_ybf();
        let payload = [1u8, 2, 3, 4];
        // SAFETY: allocates a single-entry metadata array, copies it into `ybf`,
        // verifies self-copy and removal, and frees all allocated metadata.
        unsafe {
            assert_eq!(
                aom_copy_metadata_to_frame_buffer(&raw mut ybf, ::core::ptr::null()),
                -1
            );
            let src_arr = aom_img_metadata_array_alloc(1);
            assert!(!src_arr.is_null());
            let entry = aom_img_metadata_alloc(5, payload.as_ptr(), payload.len(), 0);
            assert!(!entry.is_null());
            *(*src_arr).metadata_array = entry;

            assert_eq!(aom_copy_metadata_to_frame_buffer(&raw mut ybf, src_arr), 0);
            assert!(!ybf.metadata.is_null());
            assert_eq!((*ybf.metadata).sz, 1);
            let copied = *(*ybf.metadata).metadata_array;
            assert_eq!((*copied).type_0, 5);
            assert_eq!(
                ::core::slice::from_raw_parts((*copied).payload, (*copied).sz),
                &payload
            );

            // Self-copy is a no-op returning 0.
            assert_eq!(
                aom_copy_metadata_to_frame_buffer(&raw mut ybf, ybf.metadata),
                0
            );

            aom_remove_metadata_from_frame_buffer(&raw mut ybf);
            assert!(ybf.metadata.is_null());
            aom_img_metadata_array_free(src_arr);
        }
    }
}
