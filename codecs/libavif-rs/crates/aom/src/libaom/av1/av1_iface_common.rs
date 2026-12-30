/*
 * Copyright (c) 2022, Alliance for Open Media. All rights reserved.
 *
 * This source code is subject to the terms of the BSD 2 Clause License and
 * the Alliance for Open Media Patent License 1.0. If the BSD 2 Clause License
 * was not distributed with this source code in the LICENSE file, you can
 * obtain it at www.aomedia.org/license/software. If the Alliance for Open
 * Media Patent License 1.0 was not distributed with this source code in the
 * PATENTS file, you can obtain it at www.aomedia.org/license/patent.
 */

// Ported from upstream/aom/av1/av1_iface_common.h: the functions and tables that more than one module uses.

use crate::types::*;

#[forbid(unsafe_code)]
mod core {
    use crate::platform::c_assert;
    use crate::types::*;

    pub(super) struct YuvPlanes {
        pub(super) y_width: i32,
        pub(super) y_height: i32,
        pub(super) y_crop_width: i32,
        pub(super) y_crop_height: i32,
        pub(super) y_stride: i32,
        pub(super) uv_stride: i32,
        pub(super) y_buffer: *mut u8,
        pub(super) u_buffer: *mut u8,
        pub(super) v_buffer: *mut u8,
    }

    pub(super) fn image_to_yuv_config(
        img: &aom_image_t,
        yv12: &mut YV12_BUFFER_CONFIG,
    ) -> aom_codec_err_t {
        let y_width = img.w as i32;
        let y_height = img.h as i32;
        let y_crop_width = img.d_w as i32;
        let y_crop_height = img.d_h as i32;
        let uv_width =
            ((y_width as u32).wrapping_add(img.x_chroma_shift) >> img.x_chroma_shift) as i32;
        let uv_height =
            ((y_height as u32).wrapping_add(img.y_chroma_shift) >> img.y_chroma_shift) as i32;
        let uv_crop_width =
            ((y_crop_width as u32).wrapping_add(img.x_chroma_shift) >> img.x_chroma_shift) as i32;
        let uv_crop_height =
            ((y_crop_height as u32).wrapping_add(img.y_chroma_shift) >> img.y_chroma_shift) as i32;

        let mut y_buffer = img.planes[AOM_PLANE_Y as usize];
        let mut u_buffer = img.planes[AOM_PLANE_U as usize];
        let mut v_buffer = img.planes[AOM_PLANE_V as usize];
        let mut y_stride = img.stride[AOM_PLANE_Y as usize];
        let mut uv_stride = img.stride[AOM_PLANE_U as usize];

        let flags = if img.fmt & AOM_IMG_FMT_HIGHBITDEPTH as u32 != 0 {
            // libaom encodes 16-bit plane pointers as `CONVERT_TO_BYTEPTR`
            // (pointer address halved) and stores strides in `u16` samples.
            y_buffer = y_buffer.map_addr(|addr| addr >> 1);
            u_buffer = u_buffer.map_addr(|addr| addr >> 1);
            v_buffer = v_buffer.map_addr(|addr| addr >> 1);
            y_stride >>= 1;
            uv_stride >>= 1;
            YV12_FLAG_HIGHBITDEPTH
        } else {
            0
        };

        let aligned_w = (img.w.wrapping_add(31) & !31) as i32;
        let border = (y_stride - aligned_w) / 2;

        yv12.c2rust_unnamed.c2rust_unnamed = yv12_buffer_config_plane_widths { y_width, uv_width };
        yv12.c2rust_unnamed_0.c2rust_unnamed = yv12_buffer_config_plane_heights {
            y_height,
            uv_height,
        };
        yv12.c2rust_unnamed_1.c2rust_unnamed = yv12_buffer_config_plane_crop_widths {
            y_crop_width,
            uv_crop_width,
        };
        yv12.c2rust_unnamed_2.c2rust_unnamed = yv12_buffer_config_plane_crop_heights {
            y_crop_height,
            uv_crop_height,
        };
        yv12.c2rust_unnamed_3.c2rust_unnamed = yv12_buffer_config_plane_strides {
            y_stride,
            uv_stride,
        };
        yv12.c2rust_unnamed_4.c2rust_unnamed = yv12_buffer_config_plane_buffers {
            y_buffer,
            u_buffer,
            v_buffer,
        };
        yv12.render_width = img.r_w as i32;
        yv12.render_height = img.r_h as i32;
        yv12.color_primaries = img.cp;
        yv12.transfer_characteristics = img.tc;
        yv12.matrix_coefficients = img.mc;
        yv12.monochrome = img.monochrome as u8;
        yv12.chroma_sample_position = img.csp;
        yv12.color_range = img.range;
        yv12.flags = flags;
        yv12.border = border.max(0);
        yv12.subsampling_x = img.x_chroma_shift as i32;
        yv12.subsampling_y = img.y_chroma_shift as i32;
        yv12.metadata = img.metadata;
        AOM_CODEC_OK
    }

    pub(super) fn yuv_config_to_image(
        img: &mut aom_image_t,
        yv12: &YV12_BUFFER_CONFIG,
        planes: YuvPlanes,
        user_priv: *mut ::core::ffi::c_void,
    ) {
        let (base_fmt, mut bps) = if yv12.subsampling_y == 0 {
            if yv12.subsampling_x == 0 {
                (AOM_IMG_FMT_I444, 24)
            } else {
                (AOM_IMG_FMT_I422, 16)
            }
        } else {
            (AOM_IMG_FMT_I420, 12)
        };

        img.fmt = base_fmt;
        img.cp = yv12.color_primaries;
        img.tc = yv12.transfer_characteristics;
        img.mc = yv12.matrix_coefficients;
        img.monochrome = i32::from(yv12.monochrome);
        img.csp = yv12.chroma_sample_position;
        img.range = yv12.color_range;
        img.bit_depth = 8;
        img.w = planes.y_width as u32;
        img.h = planes.y_height as u32;
        img.d_w = planes.y_crop_width as u32;
        img.d_h = planes.y_crop_height as u32;
        img.r_w = yv12.render_width as u32;
        img.r_h = yv12.render_height as u32;
        img.x_chroma_shift = yv12.subsampling_x as u32;
        img.y_chroma_shift = yv12.subsampling_y as u32;
        img.planes[AOM_PLANE_Y as usize] = planes.y_buffer;
        img.planes[AOM_PLANE_U as usize] = planes.u_buffer;
        img.planes[AOM_PLANE_V as usize] = planes.v_buffer;
        img.stride[AOM_PLANE_Y as usize] = planes.y_stride;
        img.stride[AOM_PLANE_U as usize] = planes.uv_stride;
        img.stride[AOM_PLANE_V as usize] = planes.uv_stride;

        if yv12.flags & YV12_FLAG_HIGHBITDEPTH != 0 {
            bps *= 2;
            img.fmt |= AOM_IMG_FMT_HIGHBITDEPTH as u32;
            img.bit_depth = yv12.bit_depth;
            img.planes[AOM_PLANE_Y as usize] = planes.y_buffer.map_addr(|addr| addr << 1);
            img.planes[AOM_PLANE_U as usize] = planes.u_buffer.map_addr(|addr| addr << 1);
            img.planes[AOM_PLANE_V as usize] = planes.v_buffer.map_addr(|addr| addr << 1);
            img.stride[AOM_PLANE_Y as usize] = 2 * planes.y_stride;
            img.stride[AOM_PLANE_U as usize] = 2 * planes.uv_stride;
            img.stride[AOM_PLANE_V as usize] = 2 * planes.uv_stride;
        }

        img.bps = bps;
        img.user_priv = user_priv;
        img.img_data = yv12.buffer_alloc;
        img.img_data_owner = 0;
        img.self_allocd = 0;
        img.sz = yv12.frame_size;
        c_assert!(
            yv12.metadata.is_null(),
            c"!yv12->metadata",
            c"upstream/aom/av1/av1_iface_common.h",
            82,
            c"yuvconfig2image"
        );
        img.metadata = ::core::ptr::null_mut();
    }
}

// SAFETY: caller guarantees `img` points to a readable `aom_image_t` and
// `yv12` points to an exclusively writable, initialized `YV12_BUFFER_CONFIG`
// that does not alias `img`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn image2yuvconfig(
    img: *const aom_image_t,
    yv12: *mut YV12_BUFFER_CONFIG,
) -> aom_codec_err_t {
    core::image_to_yuv_config(&*img, &mut *yv12)
}

// SAFETY: caller guarantees `img` points to an exclusively writable,
// initialized `aom_image_t` and `yv12` points to a readable
// `YV12_BUFFER_CONFIG` whose plane-geometry union fields are initialized and
// whose `metadata` pointer is null.
#[inline]
pub(crate) unsafe extern "C-unwind" fn yuvconfig2image(
    img: *mut aom_image_t,
    yv12: *const YV12_BUFFER_CONFIG,
    user_priv: *mut ::core::ffi::c_void,
) {
    let yv12_ref = &*yv12;
    let planes = core::YuvPlanes {
        y_width: yv12_ref.c2rust_unnamed.c2rust_unnamed.y_width,
        y_height: yv12_ref.c2rust_unnamed_0.c2rust_unnamed.y_height,
        y_crop_width: yv12_ref.c2rust_unnamed_1.c2rust_unnamed.y_crop_width,
        y_crop_height: yv12_ref.c2rust_unnamed_2.c2rust_unnamed.y_crop_height,
        y_stride: yv12_ref.c2rust_unnamed_3.c2rust_unnamed.y_stride,
        uv_stride: yv12_ref.c2rust_unnamed_3.c2rust_unnamed.uv_stride,
        y_buffer: yv12_ref.c2rust_unnamed_4.c2rust_unnamed.y_buffer,
        u_buffer: yv12_ref.c2rust_unnamed_4.c2rust_unnamed.u_buffer,
        v_buffer: yv12_ref.c2rust_unnamed_4.c2rust_unnamed.v_buffer,
    };
    core::yuv_config_to_image(&mut *img, yv12_ref, planes, user_priv);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn zeroed_img() -> aom_image_t {
        // SAFETY: `aom_image_t` is plain C data valid when zeroed.
        unsafe { ::core::mem::zeroed() }
    }

    fn zeroed_yv12() -> YV12_BUFFER_CONFIG {
        // SAFETY: `YV12_BUFFER_CONFIG` is plain C data valid when zeroed.
        unsafe { ::core::mem::zeroed() }
    }

    #[test]
    fn roundtrip_lbd_and_hbd_geometry_and_color_metadata() {
        let mut y_buf = [0u16; 64];
        let mut u_buf = [0u16; 16];
        let mut v_buf = [0u16; 16];

        // 8-bit I420 roundtrip.
        let mut src = zeroed_img();
        src.fmt = AOM_IMG_FMT_I420;
        src.w = 18;
        src.h = 14;
        src.d_w = 17;
        src.d_h = 13;
        src.r_w = 17;
        src.r_h = 13;
        src.x_chroma_shift = 1;
        src.y_chroma_shift = 1;
        src.planes = [
            y_buf.as_mut_ptr().cast(),
            u_buf.as_mut_ptr().cast(),
            v_buf.as_mut_ptr().cast(),
        ];
        src.stride = [64, 32, 32];
        src.cp = AOM_CICP_CP_BT_709;
        src.tc = AOM_CICP_TC_SRGB;
        src.mc = AOM_CICP_MC_BT_709;
        src.range = AOM_CR_FULL_RANGE;

        let mut yv12 = zeroed_yv12();
        let mut dst = zeroed_img();
        // SAFETY: `src`, `yv12`, and `dst` are valid local structs.
        unsafe {
            assert_eq!(image2yuvconfig(&raw const src, &raw mut yv12), AOM_CODEC_OK);
            assert_eq!(yv12.c2rust_unnamed.c2rust_unnamed.uv_width, 9);
            assert_eq!(yv12.c2rust_unnamed_0.c2rust_unnamed.uv_height, 7);
            assert_eq!(yv12.border, 16);
            assert_eq!(yv12.flags, 0);

            yuvconfig2image(&raw mut dst, &raw const yv12, ::core::ptr::null_mut());
        }
        assert_eq!(dst.fmt, AOM_IMG_FMT_I420);
        assert_eq!((dst.w, dst.h, dst.d_w, dst.d_h), (18, 14, 17, 13));
        assert_eq!(dst.stride, [64, 32, 32]);
        assert_eq!(dst.cp, AOM_CICP_CP_BT_709);
        assert_eq!(dst.tc, AOM_CICP_TC_SRGB);
        assert_eq!(dst.mc, AOM_CICP_MC_BT_709);
        assert_eq!(dst.range, AOM_CR_FULL_RANGE);
        assert_eq!(dst.bps, 12);

        // 10-bit I444 HBD roundtrip (pointer halving/doubling + stride halving/doubling).
        src.fmt = AOM_IMG_FMT_I44416;
        src.x_chroma_shift = 0;
        src.y_chroma_shift = 0;
        src.stride = [128, 128, 128];
        // SAFETY: `src`, `yv12`, and `dst` are valid local structs.
        unsafe {
            assert_eq!(image2yuvconfig(&raw const src, &raw mut yv12), AOM_CODEC_OK);
            assert_eq!(yv12.flags, YV12_FLAG_HIGHBITDEPTH);
            assert_eq!(yv12.c2rust_unnamed_3.c2rust_unnamed.y_stride, 64);
            assert_eq!(yv12.c2rust_unnamed_3.c2rust_unnamed.uv_stride, 64);
            yv12.bit_depth = 10;
            yuvconfig2image(&raw mut dst, &raw const yv12, ::core::ptr::null_mut());
        }
        assert_eq!(dst.fmt, AOM_IMG_FMT_I44416);
        assert_eq!(dst.bit_depth, 10);
        assert_eq!(dst.bps, 48);
        assert_eq!(dst.stride, [128, 128, 128]);
        assert_eq!(dst.planes[0] as usize, y_buf.as_ptr() as usize);
    }
}
