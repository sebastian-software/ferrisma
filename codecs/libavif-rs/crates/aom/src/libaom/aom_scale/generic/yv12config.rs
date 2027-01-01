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

use ::core::ops::Range;
use ::core::ptr::null_mut;

use crate::aom::aom_image::{
    aom_img_metadata_alloc, aom_img_metadata_array_alloc, aom_img_metadata_array_free,
};
use crate::aom_dsp::flow_estimation::corner_detect::{av1_alloc_corner_list, av1_free_corner_list};
use crate::aom_dsp::pyramid::{aom_alloc_pyramid, aom_free_pyramid};
use crate::aom_mem::aom_mem::{aom_free, aom_memalign};
use crate::types::*;

#[forbid(unsafe_code)]
mod core {
    use ::core::ptr::{null_mut, without_provenance_mut};

    use crate::aom_dsp::flow_estimation::corner_detect::av1_get_corner_list_size;
    use crate::aom_dsp::pyramid::aom_get_pyramid_alloc_size;
    use crate::platform::c_assert;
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

    pub(super) fn prepare_realloc_layout(
        width: i32,
        height: i32,
        ss_x: i32,
        ss_y: i32,
        use_highbitdepth: i32,
        border: i32,
        byte_alignment: i32,
        alloc_pyramid: bool,
        alloc_y_plane_only: bool,
    ) -> Option<FrameBufferLayout> {
        let extra = if alloc_pyramid {
            let pyramid_sz =
                aom_get_pyramid_alloc_size(width, height, use_highbitdepth != 0) as u64;
            let corner_sz = av1_get_corner_list_size() as u64;
            pyramid_sz.checked_add(corner_sz)?
        } else {
            0
        };
        compute_frame_buffer_layout(
            width,
            height,
            ss_x,
            ss_y,
            use_highbitdepth,
            border,
            byte_alignment,
            alloc_y_plane_only,
            extra,
        )
    }

    pub(super) fn validate_ext_fb_target(
        layout: &FrameBufferLayout,
        fb_is_null: bool,
    ) -> Option<usize> {
        let external_frame_size = layout.external_frame_size?;
        c_assert!(
            !fb_is_null,
            c"fb != NULL",
            c"upstream/aom/aom_scale/generic/yv12config.c",
            102,
            c"realloc_frame_buffer_aligned"
        );
        (!fb_is_null).then_some(external_frame_size)
    }

    pub(super) fn align_ext_fb_base(
        fb_data: *mut u8,
        fb_size: usize,
        external_frame_size: usize,
    ) -> Option<*mut u8> {
        if fb_data.is_null() || fb_size < external_frame_size {
            return None;
        }
        let delta = align_up_delta(fb_data.addr(), BUFFER_ALLOC_ALIGN);
        Some(fb_data.wrapping_add(delta))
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

    pub(super) fn compute_plane_ptrs(
        base: *mut u8,
        layout: &FrameBufferLayout,
    ) -> Option<(*mut u8, *mut u8, *mut u8)> {
        if base.is_null() {
            return Some((null_mut(), null_mut(), null_mut()));
        }
        if layout.high_bit_depth {
            let addrs = compute_highbd_half_addrs(base.expose_provenance(), layout)?;
            let (u, v) = addrs.uv.map_or((null_mut(), null_mut()), |(u, v)| {
                (without_provenance_mut(u), without_provenance_mut(v))
            });
            Some((without_provenance_mut(addrs.y), u, v))
        } else {
            let offs = compute_8bit_plane_offsets(base.addr(), layout)?;
            let (u, v) = offs.uv.map_or((null_mut(), null_mut()), |(u, v)| {
                (base.wrapping_add(u), base.wrapping_add(v))
            });
            Some((base.wrapping_add(offs.y), u, v))
        }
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

    pub(super) enum ReallocStep<'a> {
        CallExtCb(usize),
        AllocInternal(usize),
        ApplyAndTakeExtras(&'a FrameBufferLayout, *mut u8, *mut u8, *mut u8),
        AllocPyr,
        AllocCorners,
        FreePyr(*mut crate::types::ImagePyramid),
        FreeCorners(*mut crate::types::CornerList),
        Finish(
            *mut crate::types::ImagePyramid,
            *mut crate::types::CornerList,
        ),
    }

    pub(super) enum ReallocVal {
        None,
        Ptr(*mut u8),
        ExtFb(i32, *mut u8, usize),
        Extras(
            *mut crate::types::ImagePyramid,
            *mut crate::types::CornerList,
        ),
        Pyr(*mut crate::types::ImagePyramid),
        Corners(*mut crate::types::CornerList),
    }

    pub(super) fn set_ext_buf(
        ybf: &mut YV12_BUFFER_CONFIG,
        fb: &crate::types::aom_codec_frame_buffer_t,
        rc: i32,
        sz: usize,
    ) -> ReallocVal {
        if rc >= 0 {
            if let Some(aligned) = align_ext_fb_base(fb.data, fb.size, sz) {
                ybf.buffer_alloc = aligned;
            }
        }
        ReallocVal::ExtFb(rc, fb.data, fb.size)
    }

    pub(super) fn take_extras(
        ybf: &mut YV12_BUFFER_CONFIG,
        l: &FrameBufferLayout,
        yb: *mut u8,
        ub: *mut u8,
        vb: *mut u8,
    ) -> ReallocVal {
        apply_layout_fields(ybf, l, yb, ub, vb);
        ReallocVal::Extras(
            ::core::mem::replace(&mut ybf.y_pyramid, null_mut()),
            ::core::mem::replace(&mut ybf.corners, null_mut()),
        )
    }

    pub(super) fn finish_ybf(
        ybf: &mut YV12_BUFFER_CONFIG,
        p: *mut crate::types::ImagePyramid,
        c: *mut crate::types::CornerList,
    ) -> ReallocVal {
        ybf.y_pyramid = p;
        ybf.corners = c;
        ybf.corrupted = 0;
        ReallocVal::None
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn realloc_flow(
        ybf_null: bool,
        fb_null: bool,
        g: [i32; 7],
        pyr: bool,
        yo: bool,
        has_cb: bool,
        cur_alloc_sz: usize,
        cur_buf: *mut u8,
        mut step: impl FnMut(ReallocStep<'_>) -> ReallocVal,
    ) -> i32 {
        const ERR: i32 = crate::types::AOM_CODEC_MEM_ERROR as i32;
        if ybf_null {
            return ERR;
        }
        let Some(l) = prepare_realloc_layout(g[0], g[1], g[2], g[3], g[4], g[5], g[6], pyr, yo)
        else {
            return ERR;
        };
        let base = if has_cb {
            let Some(sz) = validate_ext_fb_target(&l, fb_null) else {
                return ERR;
            };
            let ReallocVal::ExtFb(rc, data, fb_sz) = step(ReallocStep::CallExtCb(sz)) else {
                return ERR;
            };
            if rc < 0 {
                return ERR;
            }
            let Some(aligned) = align_ext_fb_base(data, fb_sz, sz) else {
                return ERR;
            };
            aligned
        } else if l.frame_size > cur_alloc_sz {
            let ReallocVal::Ptr(a) = step(ReallocStep::AllocInternal(l.frame_size)) else {
                return ERR;
            };
            if a.is_null() {
                return ERR;
            }
            a
        } else {
            cur_buf
        };
        let Some((yb, ub, vb)) = compute_plane_ptrs(base, &l) else {
            return ERR;
        };
        let ReallocVal::Extras(op, oc) = step(ReallocStep::ApplyAndTakeExtras(&l, yb, ub, vb))
        else {
            return ERR;
        };
        if !op.is_null() {
            step(ReallocStep::FreePyr(op));
        }
        if !oc.is_null() {
            step(ReallocStep::FreeCorners(oc));
        }
        let (np, nc) = if pyr {
            let ReallocVal::Pyr(p) = step(ReallocStep::AllocPyr) else {
                return ERR;
            };
            if p.is_null() {
                return ERR;
            }
            let ReallocVal::Corners(c) = step(ReallocStep::AllocCorners) else {
                step(ReallocStep::FreePyr(p));
                return ERR;
            };
            if c.is_null() {
                step(ReallocStep::FreePyr(p));
                return ERR;
            }
            (p, c)
        } else {
            (null_mut(), null_mut())
        };
        step(ReallocStep::Finish(np, nc));
        0
    }

    pub(super) fn free_frame_buffer_flow(
        ybf_null: bool,
        has_alloc: bool,
        has_pyr: bool,
        has_corners: bool,
        mut free_parts: impl FnMut(bool, bool, bool),
    ) -> i32 {
        if ybf_null {
            return crate::types::AOM_CODEC_MEM_ERROR as i32;
        }
        free_parts(has_alloc, has_pyr, has_corners);
        0
    }

    pub(super) fn copy_metadata_flow<D: Copy>(
        invalid: bool,
        same: bool,
        mut alloc_dst: impl FnMut() -> Option<(D, usize, usize)>,
        mut clone_entry: impl FnMut(D, usize) -> bool,
        mut finish: impl FnMut(D, Option<usize>),
    ) -> i32 {
        if invalid {
            return -1;
        }
        if same {
            return 0;
        }
        let Some((dst, src_sz, dst_sz)) = alloc_dst() else {
            return -1;
        };
        for i in 0..dst_sz {
            if !clone_entry(dst, i) {
                finish(dst, None);
                return -1;
            }
        }
        finish(dst, Some(src_sz));
        0
    }
}

#[inline]
pub(crate) extern "C-unwind" fn aom_calc_y_stride(aligned_width: i32, border: i32) -> i32 {
    core::calc_y_stride(aligned_width, border)
}

/// The columns right of and the rows below the first sample of a plane that the encoder may use, as
/// `[columns, rows]`.
///
/// This is more than the size and the border say if the frame is smaller than the one its buffer was
/// allocated for: after a change to a smaller size, `av1_lookahead_push` keeps the buffer with its
/// stride and border. In realtime mode that border only completes the superblocks of the first size.
///
/// Reads the fields of `*$frame`, so it needs an `unsafe` context in which they are valid to read.
macro_rules! plane_extent {
    ($frame:expr, $plane:expr) => {{
        let (frame, plane): (*const $crate::types::YV12_BUFFER_CONFIG, usize) = ($frame, $plane);
        let uv = usize::from(plane > 0);
        let high = u32::from((*frame).flags & $crate::types::YV12_FLAG_HIGHBITDEPTH != 0);
        let shift = [(*frame).subsampling_x, (*frame).subsampling_y].map(|s| s * uv as i32);
        let start = (*frame).buffer_alloc.addr();
        $crate::aom_scale::generic::yv12config::extent_in_buffer(
            [
                (*frame).c2rust_unnamed.widths[uv],
                (*frame).c2rust_unnamed_0.heights[uv],
            ],
            shift.map(|s| (*frame).border >> s),
            (*frame).c2rust_unnamed_3.strides[uv],
            // The address of 16-bit samples is stored divided by two.
            (*frame).c2rust_unnamed_4.buffers[plane].addr() << high,
            1 << high,
            start..start + (*frame).buffer_alloc_sz,
        )
    }};
}
pub(crate) use plane_extent;

/// Does the calculation for [`plane_extent!`]. A plane outside the buffer `alloc` only has its size
/// and border.
pub(crate) fn extent_in_buffer(
    size: [i32; 2],
    border: [i32; 2],
    stride: i32,
    first_sample: usize,
    sample_size: usize,
    alloc: Range<usize>,
) -> [i32; 2] {
    if !alloc.contains(&first_sample) || stride <= border[0].max(0) {
        return [0, 1].map(|i| size[i].saturating_add(border[i]));
    }
    // The left border belongs to the next row, and the last row has no next one.
    let samples = (alloc.end - first_sample) / sample_size + border[0].max(0) as usize;
    let rows = samples / stride as usize;
    [stride - border[0], i32::try_from(rows).unwrap_or(i32::MAX)]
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
    ybf.write_bytes(0, 1);
    0
}

// SAFETY: caller guarantees `ybf` is either null or points to a valid
// `YV12_BUFFER_CONFIG`. When `cb` is `Some`, caller guarantees `fb` is a valid
// writable `aom_codec_frame_buffer_t` not aliasing `ybf`, and `cb` upholds the
// libaom external frame buffer callback contract for `cb_priv`.
pub unsafe extern "C-unwind" fn aom_realloc_frame_buffer(
    ybf: *mut YV12_BUFFER_CONFIG,
    w: i32,
    h: i32,
    sx: i32,
    sy: i32,
    hbd: i32,
    b: i32,
    align: i32,
    fb: *mut aom_codec_frame_buffer_t,
    cb: aom_get_frame_buffer_cb_fn_t,
    priv_: *mut ::core::ffi::c_void,
    pyr: bool,
    yo: i32,
) -> i32 {
    use core::{ReallocStep as S, ReallocVal as V};
    let (csz, cbuf) = if ybf.is_null() {
        (0, null_mut())
    } else {
        ((*ybf).buffer_alloc_sz, (*ybf).buffer_alloc)
    };
    core::realloc_flow(
        ybf.is_null(),
        fb.is_null(),
        [w, h, sx, sy, hbd, b, align],
        pyr,
        yo != 0,
        cb.is_some(),
        csz,
        cbuf,
        |st| match st {
            S::CallExtCb(sz) => {
                let rc = cb.unwrap()(priv_, sz, fb);
                core::set_ext_buf(&mut *ybf, &*fb, rc, sz)
            }
            S::AllocInternal(sz) => {
                aom_free(::core::mem::replace(&mut (*ybf).buffer_alloc, null_mut()).cast());
                (*ybf).buffer_alloc_sz = 0;
                let a = aom_memalign(core::BUFFER_ALLOC_ALIGN, sz).cast::<u8>();
                if !a.is_null() {
                    if sz > 0 {
                        a.write_bytes(0, sz);
                    }
                    ((*ybf).buffer_alloc, (*ybf).buffer_alloc_sz) = (a, sz);
                }
                V::Ptr(a)
            }
            S::ApplyAndTakeExtras(l, yb, ub, vb) => core::take_extras(&mut *ybf, l, yb, ub, vb),
            S::AllocPyr => V::Pyr(aom_alloc_pyramid(w, h, hbd != 0)),
            S::AllocCorners => V::Corners(av1_alloc_corner_list()),
            S::FreePyr(p) => {
                aom_free_pyramid(p);
                V::None
            }
            S::FreeCorners(c) => {
                av1_free_corner_list(c);
                V::None
            }
            S::Finish(p, c) => core::finish_ybf(&mut *ybf, p, c),
        },
    )
}

// SAFETY: caller guarantees `ybf` is either null or points to a valid
// `YV12_BUFFER_CONFIG` (zero-initialized or previously allocated).
pub unsafe extern "C-unwind" fn aom_alloc_frame_buffer(
    ybf: *mut YV12_BUFFER_CONFIG,
    w: i32,
    h: i32,
    sx: i32,
    sy: i32,
    hbd: i32,
    b: i32,
    a: i32,
    pyr: bool,
    yo: i32,
) -> i32 {
    if ybf.is_null() {
        return AOM_CODEC_MEM_ERROR as i32;
    }
    let z = null_mut();
    aom_free_frame_buffer(ybf);
    aom_realloc_frame_buffer(ybf, w, h, sx, sy, hbd, b, a, z, None, z.cast(), pyr, yo)
}

// SAFETY: caller guarantees `ybf` is either null or points to a valid
// `YV12_BUFFER_CONFIG` whose non-null `metadata` pointer was allocated by
// `aom_img_metadata_array_alloc`.
pub unsafe extern "C-unwind" fn aom_remove_metadata_from_frame_buffer(
    ybf: *mut YV12_BUFFER_CONFIG,
) {
    if !ybf.is_null() && !(*ybf).metadata.is_null() {
        aom_img_metadata_array_free(::core::mem::replace(&mut (*ybf).metadata, null_mut()));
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
    let invalid = ybf.is_null() || arr.is_null() || (*arr).metadata_array.is_null();
    let alloc = || {
        aom_remove_metadata_from_frame_buffer(ybf);
        let dst = aom_img_metadata_array_alloc((*arr).sz);
        (!dst.is_null()).then(|| {
            (*ybf).metadata = dst;
            (dst, (*arr).sz, (*dst).sz)
        })
    };
    let clone = |dst: *mut aom_metadata_array_t, i| {
        let sp = *(*arr).metadata_array.add(i);
        let cp = if sp.is_null() {
            null_mut()
        } else {
            aom_img_metadata_alloc((*sp).type_0, (*sp).payload, (*sp).sz, (*sp).insert_flag)
        };
        *(*dst).metadata_array.add(i) = cp;
        !cp.is_null()
    };
    let finish = |dst: *mut aom_metadata_array_t, ok| match ok {
        Some(sz) => (*dst).sz = sz,
        None => {
            aom_img_metadata_array_free(dst);
            (*ybf).metadata = null_mut();
        }
    };
    core::copy_metadata_flow(
        invalid,
        !invalid && (*ybf).metadata == arr.cast_mut(),
        alloc,
        clone,
        finish,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::aom_ports::mem::CONVERT_TO_SHORTPTR;

    fn zeroed_ybf() -> YV12_BUFFER_CONFIG {
        unsafe { ::core::mem::zeroed() }
    }

    #[test]
    fn layout_rejects_unaligned_border_negative_and_overflow() {
        assert!(core::compute_frame_buffer_layout(64, 64, 1, 1, 0, 16, 0, false, 0).is_none());
        assert!(core::compute_frame_buffer_layout(-1, 64, 1, 1, 0, 32, 0, false, 0).is_none());
        assert!(core::compute_frame_buffer_layout(64, -1, 1, 1, 0, 32, 0, false, 0).is_none());
        assert!(core::compute_frame_buffer_layout(64, 64, -1, 0, 0, 32, 0, false, 0).is_none());
        assert!(core::compute_frame_buffer_layout(64, 64, 0, 0, 0, -32, 0, false, 0).is_none());
        assert!(core::compute_frame_buffer_layout(64, 64, 1, 1, 0, 32, 48, false, 0).is_none());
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
    fn extent_ends_with_the_buffer() {
        // Rows of 100 samples, of which the last 20 are the left border of the next row.
        let extent = |first, sample_size, alloc| {
            extent_in_buffer([50, 40], [20, 10], 100, first, sample_size, alloc)
        };
        assert_eq!(extent(1000, 1, 0..6980), [80, 60]);
        assert_eq!(extent(1000, 1, 0..6979), [80, 59]);
        assert_eq!(extent(1000, 2, 0..6960), [80, 30]);
        assert_eq!(extent(1000, 2, 0..6959), [80, 29]);
        // Without a buffer to look at there are only the size and the border.
        assert_eq!(extent(7000, 1, 0..7000), [70, 50]);
        assert_eq!(extent(1000, 1, 0..0), [70, 50]);
        assert_eq!(
            extent_in_buffer([50, 40], [20, 10], 20, 1000, 1, 0..7000),
            [70, 50]
        );
        assert_eq!(
            extent_in_buffer([i32::MAX, 40], [20, 10], -1, 1000, 1, 0..7000),
            [i32::MAX, 50]
        );
    }

    #[test]
    fn plane_extent_keeps_the_size_of_the_allocation() {
        for is_16_bit in [false, true] {
            let mut ybf = zeroed_ybf();
            // SAFETY: `ybf` is zeroed or allocated, and only samples of its planes are read.
            unsafe {
                let hbd = i32::from(is_16_bit);
                let r = aom_alloc_frame_buffer(&raw mut ybf, 64, 48, 1, 1, hbd, 32, 0, false, 0);
                assert_eq!(r, 0);
                let allocated = [0, 1, 2].map(|plane| plane_extent!(&raw const ybf, plane));
                for (plane, [columns, rows]) in allocated.into_iter().enumerate() {
                    let uv = usize::from(plane > 0);
                    assert!(columns >= (64 + 32) >> uv && rows >= (48 + 32) >> uv);
                    let last = (rows - 1) as usize * ybf.c2rust_unnamed_3.strides[uv] as usize
                        + (columns - 1) as usize;
                    let buffer = ybf.c2rust_unnamed_4.buffers[plane];
                    if is_16_bit {
                        assert_eq!(*CONVERT_TO_SHORTPTR(buffer).add(last), 0);
                    } else {
                        assert_eq!(*buffer.add(last), 0);
                    }
                }
                // As `av1_lookahead_push` does for a smaller frame.
                ybf.c2rust_unnamed.widths = [35, 18];
                ybf.c2rust_unnamed_0.heights = [21, 11];
                let kept = [0, 1, 2].map(|plane| plane_extent!(&raw const ybf, plane));
                assert_eq!(kept, allocated);
                aom_free_frame_buffer(&raw mut ybf);
            }
        }
    }

    #[test]
    fn alloc_8bit_and_highbd_alignment_and_reuse() {
        let mut ybf = zeroed_ybf();
        unsafe {
            assert_eq!(
                aom_alloc_frame_buffer(null_mut(), 32, 32, 1, 1, 0, 32, 64, false, 0),
                AOM_CODEC_MEM_ERROR as i32
            );
            assert_eq!(
                aom_free_frame_buffer(null_mut()),
                AOM_CODEC_MEM_ERROR as i32
            );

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
                    null_mut(),
                    None,
                    null_mut(),
                    false,
                    1,
                ),
                0
            );
            assert_eq!(ybf.buffer_alloc, initial_alloc);
            assert_eq!(ybf.buffer_alloc_sz, initial_sz);
            assert!(ybf.c2rust_unnamed_4.c2rust_unnamed.u_buffer.is_null());
            assert!(ybf.c2rust_unnamed_4.c2rust_unnamed.v_buffer.is_null());

            assert_eq!(
                aom_alloc_frame_buffer(&raw mut ybf, 24, 20, 1, 1, 1, 32, 32, false, 0),
                0
            );
            assert_eq!(ybf.flags, YV12_FLAG_HIGHBITDEPTH);
            let y16 = CONVERT_TO_SHORTPTR(ybf.c2rust_unnamed_4.c2rust_unnamed.y_buffer);
            assert_eq!(y16.addr() % (32 * 2), 0);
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
            null_data: bool,
            ybf_ptr: *const YV12_BUFFER_CONFIG,
            observed_alloc_sz: usize,
        }

        unsafe extern "C-unwind" fn get_ext_fb(
            cb_priv: *mut ::core::ffi::c_void,
            min_size: usize,
            fb: *mut aom_codec_frame_buffer_t,
        ) -> i32 {
            let state = &mut *cb_priv.cast::<ExtState>();
            state.observed_alloc_sz = (*state.ybf_ptr).buffer_alloc_sz;
            if state.fail {
                return -1;
            }
            if state.null_data {
                (*fb).data = null_mut();
                (*fb).size = min_size;
                return 0;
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
            data: null_mut(),
            size: 0,
            priv_0: null_mut(),
        };
        let mut state = ExtState {
            storage: Vec::new(),
            offset: 7,
            fail: false,
            short_size: false,
            null_data: false,
            ybf_ptr: &raw const ybf,
            observed_alloc_sz: usize::MAX,
        };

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
            let saved_alloc = ybf.buffer_alloc;
            assert!(!saved_alloc.is_null());
            *ybf.c2rust_unnamed_4.c2rust_unnamed.y_buffer = 77;
            assert_eq!(*ybf.c2rust_unnamed_4.c2rust_unnamed.y_buffer, 77);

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
            assert_eq!(ybf.buffer_alloc, saved_alloc);

            state.short_size = false;
            state.null_data = true;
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
            assert_eq!(ybf.buffer_alloc, saved_alloc);

            state.null_data = false;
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
            assert_eq!(ybf.buffer_alloc, saved_alloc);

            assert_eq!(aom_free_frame_buffer(&raw mut ybf), 0);
        }
    }

    #[test]
    fn metadata_copy_self_copy_and_remove() {
        let mut ybf = zeroed_ybf();
        let payload = [1u8, 2, 3, 4];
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
