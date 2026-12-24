/*
 * Copyright (c) 2016, Alliance for Open Media. All rights reserved.
 *
 * This source code is subject to the terms of the BSD 2 Clause License and
 * the Alliance for Open Media Patent License 1.0. If the BSD 2 Clause License
 * was not distributed with this source code in the LICENSE file, you can
 * obtain it at www.aomedia.org/license/software. If the Alliance for Open
 * Media Patent License 1.0 was not distributed with this source code in the
 * PATENTS file, you can obtain it at www.aomedia.org/license/patent.
 *
 */

// Ported from upstream/aom/av1/common/restoration.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::aom::aom_codec::aom_internal_error;
use crate::aom_dsp::aom_dsp_common::clip_pixel_highbd;
use crate::aom_mem::aom_mem::{aom_free, aom_memalign, aom_memset16};
use crate::aom_scale::generic::yv12config::aom_realloc_frame_buffer;
use crate::aom_scale::generic::yv12extend::{
    aom_yv12_partial_coloc_copy_u_c, aom_yv12_partial_coloc_copy_v_c,
    aom_yv12_partial_coloc_copy_y_c,
};
use crate::av1::common::av1_common_int::av1_num_planes;
use crate::av1::common::av1_rtcd::{
    av1_apply_selfguided_restoration, av1_highbd_wiener_convolve_add_src,
    av1_wiener_convolve_add_src,
};
use crate::av1::common::common_data::{mi_size_high, mi_size_wide};
use crate::av1::common::resize::{av1_superres_scaled, av1_upscale_normative_rows};
use crate::types::*;
use libc::{memcpy, memset};

pub type stripe_filter_fun = Option<
    unsafe extern "C-unwind" fn(
        *const RestorationUnitInfo,
        i32,
        i32,
        i32,
        *const u8,
        i32,
        *mut u8,
        i32,
        *mut i32,
        i32,
        *mut aom_internal_error_info,
    ) -> (),
>;
pub type copy_fun = Option<
    unsafe extern "C-unwind" fn(
        *const YV12_BUFFER_CONFIG,
        *mut YV12_BUFFER_CONFIG,
        i32,
        i32,
        i32,
        i32,
    ) -> (),
>;
#[inline]
unsafe extern "C-unwind" fn get_conv_params_wiener(bd: i32) -> WienerConvolveParams {
    let mut conv_params: WienerConvolveParams = WienerConvolveParams {
        round_0: 0,
        round_1: 0,
    };
    conv_params.round_0 = WIENER_ROUND0_BITS;
    conv_params.round_1 = 2 * FILTER_BITS - conv_params.round_0;
    let intbufrange: i32 = bd + FILTER_BITS - conv_params.round_0 + 2;
    if cfg!(debug_assertions) as i32 != 0 && !(!(bd < 12) || intbufrange <= 16) {
        crate::platform::ferrisma_assert_fail(
            b"IMPLIES(bd < 12, intbufrange <= 16)\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/convolve.h\0" as *const u8 as *const core::ffi::c_char,
            112 as u32,
            (::core::mem::transmute::<[u8; 23], [core::ffi::c_char; 23]>(
                *b"get_conv_params_wiener\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if intbufrange > 16 {
        conv_params.round_0 += intbufrange - 16;
        conv_params.round_1 -= intbufrange - 16;
    }
    return conv_params;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_sgr_params")]
pub static av1_sgr_params: [sgr_params_type; 16] = [
    {
        let init = sgr_params_type {
            r: [2, 1],
            s: [140, 3236],
        };
        init
    },
    {
        let init = sgr_params_type {
            r: [2, 1],
            s: [112, 2158],
        };
        init
    },
    {
        let init = sgr_params_type {
            r: [2, 1],
            s: [93, 1618],
        };
        init
    },
    {
        let init = sgr_params_type {
            r: [2, 1],
            s: [80, 1438],
        };
        init
    },
    {
        let init = sgr_params_type {
            r: [2, 1],
            s: [70, 1295],
        };
        init
    },
    {
        let init = sgr_params_type {
            r: [2, 1],
            s: [58, 1177],
        };
        init
    },
    {
        let init = sgr_params_type {
            r: [2, 1],
            s: [47, 1079],
        };
        init
    },
    {
        let init = sgr_params_type {
            r: [2, 1],
            s: [37, 996],
        };
        init
    },
    {
        let init = sgr_params_type {
            r: [2, 1],
            s: [30, 925],
        };
        init
    },
    {
        let init = sgr_params_type {
            r: [2, 1],
            s: [25, 863],
        };
        init
    },
    {
        let init = sgr_params_type {
            r: [0, 1],
            s: [-1, 2589],
        };
        init
    },
    {
        let init = sgr_params_type {
            r: [0, 1],
            s: [-1, 1618],
        };
        init
    },
    {
        let init = sgr_params_type {
            r: [0, 1],
            s: [-1, 1177],
        };
        init
    },
    {
        let init = sgr_params_type {
            r: [0, 1],
            s: [-1, 925],
        };
        init
    },
    {
        let init = sgr_params_type {
            r: [2, 0],
            s: [56, -1],
        };
        init
    },
    {
        let init = sgr_params_type {
            r: [2, 0],
            s: [22, -1],
        };
        init
    },
];
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_get_upsampled_plane_size"
)]
pub unsafe extern "C-unwind" fn av1_get_upsampled_plane_size(
    cm: *const AV1_COMMON,
    is_uv: i32,
    plane_w: *mut i32,
    plane_h: *mut i32,
) {
    let ss_x: i32 = (is_uv != 0 && (*(*cm).seq_params).subsampling_x != 0) as i32;
    let ss_y: i32 = (is_uv != 0 && (*(*cm).seq_params).subsampling_y != 0) as i32;
    *plane_w = (*cm).superres_upscaled_width + (1 << ss_x >> 1) >> ss_x;
    *plane_h = (*cm).height + (1 << ss_y >> 1) >> ss_y;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_lr_count_units")]
pub extern "C-unwind" fn av1_lr_count_units(unit_size: i32, plane_size: i32) -> i32 {
    return if (plane_size + (unit_size >> 1)) / unit_size > 1 {
        (plane_size + (unit_size >> 1)) / unit_size
    } else {
        1
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_alloc_restoration_struct"
)]
pub unsafe extern "C-unwind" fn av1_alloc_restoration_struct(
    cm: *mut AV1_COMMON,
    rsi: *mut RestorationInfo,
    is_uv: i32,
) {
    let mut plane_w: i32 = 0;
    let mut plane_h: i32 = 0;
    av1_get_upsampled_plane_size(cm, is_uv, &raw mut plane_w, &raw mut plane_h);
    let unit_size: i32 = (*rsi).restoration_unit_size;
    let horz_units: i32 = av1_lr_count_units(unit_size, plane_w) as i32;
    let vert_units: i32 = av1_lr_count_units(unit_size, plane_h) as i32;
    (*rsi).num_rest_units = horz_units * vert_units;
    (*rsi).horz_units = horz_units;
    (*rsi).vert_units = vert_units;
    aom_free((*rsi).unit_info as *mut core::ffi::c_void);
    if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
        crate::platform::ferrisma_assert_fail(
            b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/restoration.c\0" as *const u8 as *const core::ffi::c_char,
            83 as u32,
            (::core::mem::transmute::<[u8; 29], [core::ffi::c_char; 29]>(
                *b"av1_alloc_restoration_struct\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    (*rsi).unit_info = aom_memalign(
        16 as usize,
        (::core::mem::size_of::<RestorationUnitInfo>() as usize)
            .wrapping_mul((*rsi).num_rest_units as usize),
    ) as *mut RestorationUnitInfo;
    if ((*rsi).unit_info).is_null() {
        if cfg!(debug_assertions) {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate rsi->unit_info at %s:%d\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/common/restoration.c\0" as *const u8 as *const core::ffi::c_char,
                83,
            );
        } else {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate rsi->unit_info\0" as *const u8 as *const core::ffi::c_char,
            );
        }
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_free_restoration_struct"
)]
pub unsafe extern "C-unwind" fn av1_free_restoration_struct(rst_info: *mut RestorationInfo) {
    aom_free((*rst_info).unit_info as *mut core::ffi::c_void);
    (*rst_info).unit_info = 0 as *mut RestorationUnitInfo;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_loop_restoration_precal"
)]
pub extern "C-unwind" fn av1_loop_restoration_precal() {}
unsafe extern "C-unwind" fn extend_frame_lowbd(
    data: *mut u8,
    width: i32,
    height: i32,
    stride: isize,
    border_horz: i32,
    border_vert: i32,
) {
    let mut data_p: *mut u8 = 0 as *mut u8;
    let mut i: i32 = 0;
    i = 0;
    while i < height {
        data_p = data.offset((i as isize * stride) as isize);
        memset(
            data_p.offset(-(border_horz as isize)) as *mut core::ffi::c_void,
            *data_p.offset(0) as i32,
            border_horz as usize,
        );
        memset(
            data_p.offset(width as isize) as *mut core::ffi::c_void,
            *data_p.offset((width - 1) as isize) as i32,
            border_horz as usize,
        );
        i += 1;
    }
    data_p = data.offset(-(border_horz as isize));
    i = -border_vert;
    while i < 0 {
        memcpy(
            data_p.offset((i as isize * stride) as isize) as *mut core::ffi::c_void,
            data_p as *const core::ffi::c_void,
            (width + 2 * border_horz) as usize,
        );
        i += 1;
    }
    i = height;
    while i < height + border_vert {
        memcpy(
            data_p.offset((i as isize * stride) as isize) as *mut core::ffi::c_void,
            data_p.offset(((height - 1) as isize * stride) as isize) as *const core::ffi::c_void,
            (width + 2 * border_horz) as usize,
        );
        i += 1;
    }
}
unsafe extern "C-unwind" fn extend_frame_highbd(
    data: *mut u16,
    width: i32,
    height: i32,
    stride: isize,
    border_horz: i32,
    border_vert: i32,
) {
    let mut data_p: *mut u16 = 0 as *mut u16;
    let mut i: i32 = 0;
    let mut j: i32 = 0;
    i = 0;
    while i < height {
        data_p = data.offset((i as isize * stride) as isize);
        j = -border_horz;
        while j < 0 {
            *data_p.offset(j as isize) = *data_p.offset(0);
            j += 1;
        }
        j = width;
        while j < width + border_horz {
            *data_p.offset(j as isize) = *data_p.offset((width - 1) as isize);
            j += 1;
        }
        i += 1;
    }
    data_p = data.offset(-(border_horz as isize));
    i = -border_vert;
    while i < 0 {
        memcpy(
            data_p.offset((i as isize * stride) as isize) as *mut core::ffi::c_void,
            data_p as *const core::ffi::c_void,
            ((width + 2 * border_horz) as usize)
                .wrapping_mul(::core::mem::size_of::<u16>() as usize),
        );
        i += 1;
    }
    i = height;
    while i < height + border_vert {
        memcpy(
            data_p.offset((i as isize * stride) as isize) as *mut core::ffi::c_void,
            data_p.offset(((height - 1) as isize * stride) as isize) as *const core::ffi::c_void,
            ((width + 2 * border_horz) as usize)
                .wrapping_mul(::core::mem::size_of::<u16>() as usize),
        );
        i += 1;
    }
}
unsafe extern "C-unwind" fn copy_rest_unit_highbd(
    width: i32,
    height: i32,
    src: *const u16,
    src_stride: i32,
    dst: *mut u16,
    dst_stride: i32,
) {
    let mut i: i32 = 0;
    while i < height {
        memcpy(
            dst.offset((i * dst_stride) as isize) as *mut core::ffi::c_void,
            src.offset((i * src_stride) as isize) as *const core::ffi::c_void,
            (width as usize).wrapping_mul(::core::mem::size_of::<u16>() as usize),
        );
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_extend_frame")]
pub unsafe extern "C-unwind" fn av1_extend_frame(
    data: *mut u8,
    width: i32,
    height: i32,
    stride: i32,
    border_horz: i32,
    border_vert: i32,
    highbd: i32,
) {
    if highbd != 0 {
        extend_frame_highbd(
            ((data as usize) << 1) as *mut u16,
            width,
            height,
            stride as isize,
            border_horz,
            border_vert,
        );
        return;
    }
    extend_frame_lowbd(
        data,
        width,
        height,
        stride as isize,
        border_horz,
        border_vert,
    );
}
unsafe extern "C-unwind" fn copy_rest_unit_lowbd(
    width: i32,
    height: i32,
    src: *const u8,
    src_stride: i32,
    dst: *mut u8,
    dst_stride: i32,
) {
    let mut i: i32 = 0;
    while i < height {
        memcpy(
            dst.offset((i * dst_stride) as isize) as *mut core::ffi::c_void,
            src.offset((i * src_stride) as isize) as *const core::ffi::c_void,
            width as usize,
        );
        i += 1;
    }
}
unsafe extern "C-unwind" fn copy_rest_unit(
    width: i32,
    height: i32,
    src: *const u8,
    src_stride: i32,
    dst: *mut u8,
    dst_stride: i32,
    highbd: i32,
) {
    if highbd != 0 {
        copy_rest_unit_highbd(
            width,
            height,
            ((src as usize) << 1) as *mut u16,
            src_stride,
            ((dst as usize) << 1) as *mut u16,
            dst_stride,
        );
        return;
    }
    copy_rest_unit_lowbd(width, height, src, src_stride, dst, dst_stride);
}
unsafe extern "C-unwind" fn get_stripe_boundary_info(
    limits: *const RestorationTileLimits,
    plane_w: i32,
    plane_h: i32,
    ss_y: i32,
    copy_above: *mut i32,
    copy_below: *mut i32,
) {
    *copy_above = 1;
    *copy_below = 1;
    let full_stripe_height: i32 = RESTORATION_PROC_UNIT_SIZE >> ss_y;
    let runit_offset: i32 = RESTORATION_UNIT_OFFSET >> ss_y;
    let first_stripe_in_plane: i32 = ((*limits).v_start == 0) as i32;
    let this_stripe_height: i32 = full_stripe_height
        - (if first_stripe_in_plane != 0 {
            runit_offset
        } else {
            0
        });
    let last_stripe_in_plane: i32 = ((*limits).v_start + this_stripe_height >= plane_h) as i32;
    if first_stripe_in_plane != 0 {
        *copy_above = 0;
    }
    if last_stripe_in_plane != 0 {
        *copy_below = 0;
    }
}
unsafe extern "C-unwind" fn setup_processing_stripe_boundary(
    limits: *const RestorationTileLimits,
    rsb: *const RestorationStripeBoundaries,
    rsb_row: i32,
    use_highbd: i32,
    h: i32,
    data8: *mut u8,
    data_stride: i32,
    rlbs: *mut RestorationLineBuffers,
    copy_above: i32,
    copy_below: i32,
    opt: i32,
) {
    let buf_stride: i32 = (*rsb).stripe_boundary_stride;
    let buf_x0_off: i32 = (*limits).h_start;
    let line_width: i32 = (*limits).h_end - (*limits).h_start + 2 * RESTORATION_EXTRA_HORZ;
    let line_size: i32 = line_width << use_highbd;
    let data_x0: i32 = (*limits).h_start - RESTORATION_EXTRA_HORZ;
    if opt == 0 {
        if copy_above != 0 {
            let data8_tl: *mut u8 = data8
                .offset(data_x0 as isize)
                .offset(((*limits).v_start * data_stride) as isize);
            let mut i: i32 = -RESTORATION_BORDER;
            while i < 0 {
                let buf_row: i32 = rsb_row + (if i + 2 > 0 { i + 2 } else { 0 });
                let buf_off: i32 = buf_x0_off + buf_row * buf_stride;
                let buf: *const u8 =
                    ((*rsb).stripe_boundary_above).offset((buf_off << use_highbd) as isize);
                let dst8: *mut u8 = data8_tl.offset((i * data_stride) as isize);
                memcpy(
                    ((*rlbs).tmp_save_above[(i + RESTORATION_BORDER) as usize]).as_mut_ptr()
                        as *mut core::ffi::c_void,
                    (if use_highbd != 0 {
                        ((dst8 as usize) << 1) as *mut u16 as *mut u8
                    } else {
                        dst8
                    }) as *const core::ffi::c_void,
                    line_size as usize,
                );
                memcpy(
                    (if use_highbd != 0 {
                        ((dst8 as usize) << 1) as *mut u16 as *mut u8
                    } else {
                        dst8
                    }) as *mut core::ffi::c_void,
                    buf as *const core::ffi::c_void,
                    line_size as usize,
                );
                i += 1;
            }
        }
        if copy_below != 0 {
            let stripe_end: i32 = (*limits).v_start + h;
            let data8_bl: *mut u8 = data8
                .offset(data_x0 as isize)
                .offset((stripe_end * data_stride) as isize);
            let mut i_0: i32 = 0;
            while i_0 < RESTORATION_BORDER {
                let buf_row_0: i32 = rsb_row + (if i_0 < 2 - 1 { i_0 } else { 2 - 1 });
                let buf_off_0: i32 = buf_x0_off + buf_row_0 * buf_stride;
                let src: *const u8 =
                    ((*rsb).stripe_boundary_below).offset((buf_off_0 << use_highbd) as isize);
                let dst8_0: *mut u8 = data8_bl.offset((i_0 * data_stride) as isize);
                memcpy(
                    ((*rlbs).tmp_save_below[i_0 as usize]).as_mut_ptr() as *mut core::ffi::c_void,
                    (if use_highbd != 0 {
                        ((dst8_0 as usize) << 1) as *mut u16 as *mut u8
                    } else {
                        dst8_0
                    }) as *const core::ffi::c_void,
                    line_size as usize,
                );
                memcpy(
                    (if use_highbd != 0 {
                        ((dst8_0 as usize) << 1) as *mut u16 as *mut u8
                    } else {
                        dst8_0
                    }) as *mut core::ffi::c_void,
                    src as *const core::ffi::c_void,
                    line_size as usize,
                );
                i_0 += 1;
            }
        }
    } else {
        if copy_above != 0 {
            let data8_tl_0: *mut u8 = data8
                .offset(data_x0 as isize)
                .offset(((*limits).v_start * data_stride) as isize);
            let dst8_1: *mut u8 = data8_tl_0.offset((-RESTORATION_BORDER * data_stride) as isize);
            memcpy(
                ((*rlbs).tmp_save_above[0]).as_mut_ptr() as *mut core::ffi::c_void,
                (if use_highbd != 0 {
                    ((dst8_1 as usize) << 1) as *mut u16 as *mut u8
                } else {
                    dst8_1
                }) as *const core::ffi::c_void,
                line_size as usize,
            );
            memcpy(
                (if use_highbd != 0 {
                    ((dst8_1 as usize) << 1) as *mut u16 as *mut u8
                } else {
                    dst8_1
                }) as *mut core::ffi::c_void,
                (if use_highbd != 0 {
                    ((data8_tl_0.offset(((-3 + 1) * data_stride) as isize) as usize) << 1)
                        as *mut u16 as *mut u8
                } else {
                    data8_tl_0.offset(((-3 + 1) * data_stride) as isize)
                }) as *const core::ffi::c_void,
                line_size as usize,
            );
        }
        if copy_below != 0 {
            let stripe_end_0: i32 = (*limits).v_start + h;
            let data8_bl_0: *mut u8 = data8
                .offset(data_x0 as isize)
                .offset((stripe_end_0 * data_stride) as isize);
            let dst8_2: *mut u8 = data8_bl_0.offset((2 * data_stride) as isize);
            memcpy(
                ((*rlbs).tmp_save_below[2]).as_mut_ptr() as *mut core::ffi::c_void,
                (if use_highbd != 0 {
                    ((dst8_2 as usize) << 1) as *mut u16 as *mut u8
                } else {
                    dst8_2
                }) as *const core::ffi::c_void,
                line_size as usize,
            );
            memcpy(
                (if use_highbd != 0 {
                    ((dst8_2 as usize) << 1) as *mut u16 as *mut u8
                } else {
                    dst8_2
                }) as *mut core::ffi::c_void,
                (if use_highbd != 0 {
                    ((data8_bl_0.offset(((2 - 1) * data_stride) as isize) as usize) << 1)
                        as *mut u16 as *mut u8
                } else {
                    data8_bl_0.offset(((2 - 1) * data_stride) as isize)
                }) as *const core::ffi::c_void,
                line_size as usize,
            );
        }
    };
}
unsafe extern "C-unwind" fn restore_processing_stripe_boundary(
    limits: *const RestorationTileLimits,
    rlbs: *const RestorationLineBuffers,
    use_highbd: i32,
    h: i32,
    data8: *mut u8,
    data_stride: i32,
    copy_above: i32,
    copy_below: i32,
    opt: i32,
) {
    let line_width: i32 = (*limits).h_end - (*limits).h_start + 2 * RESTORATION_EXTRA_HORZ;
    let line_size: i32 = line_width << use_highbd;
    let data_x0: i32 = (*limits).h_start - RESTORATION_EXTRA_HORZ;
    if opt == 0 {
        if copy_above != 0 {
            let data8_tl: *mut u8 = data8
                .offset(data_x0 as isize)
                .offset(((*limits).v_start * data_stride) as isize);
            let mut i: i32 = -RESTORATION_BORDER;
            while i < 0 {
                let dst8: *mut u8 = data8_tl.offset((i * data_stride) as isize);
                memcpy(
                    (if use_highbd != 0 {
                        ((dst8 as usize) << 1) as *mut u16 as *mut u8
                    } else {
                        dst8
                    }) as *mut core::ffi::c_void,
                    ((*rlbs).tmp_save_above[(i + RESTORATION_BORDER) as usize]).as_ptr()
                        as *const core::ffi::c_void,
                    line_size as usize,
                );
                i += 1;
            }
        }
        if copy_below != 0 {
            let stripe_bottom: i32 = (*limits).v_start + h;
            let data8_bl: *mut u8 = data8
                .offset(data_x0 as isize)
                .offset((stripe_bottom * data_stride) as isize);
            let mut i_0: i32 = 0;
            while i_0 < RESTORATION_BORDER {
                if stripe_bottom + i_0 >= (*limits).v_end + RESTORATION_BORDER {
                    break;
                }
                let dst8_0: *mut u8 = data8_bl.offset((i_0 * data_stride) as isize);
                memcpy(
                    (if use_highbd != 0 {
                        ((dst8_0 as usize) << 1) as *mut u16 as *mut u8
                    } else {
                        dst8_0
                    }) as *mut core::ffi::c_void,
                    ((*rlbs).tmp_save_below[i_0 as usize]).as_ptr() as *const core::ffi::c_void,
                    line_size as usize,
                );
                i_0 += 1;
            }
        }
    } else {
        if copy_above != 0 {
            let data8_tl_0: *mut u8 = data8
                .offset(data_x0 as isize)
                .offset(((*limits).v_start * data_stride) as isize);
            let dst8_1: *mut u8 = data8_tl_0.offset((-RESTORATION_BORDER * data_stride) as isize);
            memcpy(
                (if use_highbd != 0 {
                    ((dst8_1 as usize) << 1) as *mut u16 as *mut u8
                } else {
                    dst8_1
                }) as *mut core::ffi::c_void,
                ((*rlbs).tmp_save_above[0]).as_ptr() as *const core::ffi::c_void,
                line_size as usize,
            );
        }
        if copy_below != 0 {
            let stripe_bottom_0: i32 = (*limits).v_start + h;
            let data8_bl_0: *mut u8 = data8
                .offset(data_x0 as isize)
                .offset((stripe_bottom_0 * data_stride) as isize);
            if (stripe_bottom_0 + 2) < (*limits).v_end + RESTORATION_BORDER {
                let dst8_2: *mut u8 = data8_bl_0.offset((2 * data_stride) as isize);
                memcpy(
                    (if use_highbd != 0 {
                        ((dst8_2 as usize) << 1) as *mut u16 as *mut u8
                    } else {
                        dst8_2
                    }) as *mut core::ffi::c_void,
                    ((*rlbs).tmp_save_below[2]).as_ptr() as *const core::ffi::c_void,
                    line_size as usize,
                );
            }
        }
    };
}
unsafe extern "C-unwind" fn wiener_filter_stripe(
    rui: *const RestorationUnitInfo,
    stripe_width: i32,
    stripe_height: i32,
    procunit_width: i32,
    src: *const u8,
    src_stride: i32,
    dst: *mut u8,
    dst_stride: i32,
    tmpbuf: *mut i32,
    bit_depth: i32,
    error_info: *mut aom_internal_error_info,
) {
    if cfg!(debug_assertions) as i32 != 0 && !(bit_depth == 8) {
        crate::platform::ferrisma_assert_fail(
            b"bit_depth == 8\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/restoration.c\0" as *const u8 as *const core::ffi::c_char,
            398 as u32,
            (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                *b"wiener_filter_stripe\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let conv_params: WienerConvolveParams = get_conv_params_wiener(8) as WienerConvolveParams;
    let mut j: i32 = 0;
    while j < stripe_width {
        let w: i32 = if procunit_width < stripe_width - j + 15 & !(15) {
            procunit_width
        } else {
            stripe_width - j + 15 & !(15)
        };
        let src_p: *const u8 = src.offset(j as isize);
        let dst_p: *mut u8 = dst.offset(j as isize);
        av1_wiener_convolve_add_src.expect("non-null function pointer")(
            src_p,
            src_stride as isize,
            dst_p,
            dst_stride as isize,
            ((*rui).wiener_info.hfilter).as_ptr(),
            16,
            ((*rui).wiener_info.vfilter).as_ptr(),
            16,
            w,
            stripe_height,
            &conv_params,
        );
        j += procunit_width;
    }
}
unsafe extern "C-unwind" fn boxsum1(
    src: *mut i32,
    width: i32,
    height: i32,
    src_stride: i32,
    sqr: i32,
    dst: *mut i32,
    dst_stride: i32,
) {
    let mut i: i32 = 0;
    let mut j: i32 = 0;
    let mut a: i32 = 0;
    let mut b: i32 = 0;
    let mut c: i32 = 0;
    if cfg!(debug_assertions) as i32 != 0 && !(width > 2 * 3) {
        crate::platform::ferrisma_assert_fail(
            b"width > 2 * SGRPROJ_BORDER_HORZ\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/restoration.c\0" as *const u8 as *const core::ffi::c_char,
            421 as u32,
            (::core::mem::transmute::<[u8; 8], [core::ffi::c_char; 8]>(*b"boxsum1\0")).as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(height > 2 * 3) {
        crate::platform::ferrisma_assert_fail(
            b"height > 2 * SGRPROJ_BORDER_VERT\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/restoration.c\0" as *const u8 as *const core::ffi::c_char,
            422 as u32,
            (::core::mem::transmute::<[u8; 8], [core::ffi::c_char; 8]>(*b"boxsum1\0")).as_ptr(),
        );
    } else {
    };
    if sqr == 0 {
        j = 0;
        while j < width {
            a = *src.offset(j as isize) as i32;
            b = *src.offset((src_stride + j) as isize) as i32;
            c = *src.offset((2 * src_stride + j) as isize) as i32;
            *dst.offset(j as isize) = (a + b) as i32;
            i = 1;
            while i < height - 2 {
                *dst.offset((i * dst_stride + j) as isize) = (a + b + c) as i32;
                a = b;
                b = c;
                c = *src.offset(((i + 2) * src_stride + j) as isize) as i32;
                i += 1;
            }
            *dst.offset((i * dst_stride + j) as isize) = (a + b + c) as i32;
            *dst.offset(((i + 1) * dst_stride + j) as isize) = (b + c) as i32;
            j += 1;
        }
    } else {
        j = 0;
        while j < width {
            a = (*src.offset(j as isize) * *src.offset(j as isize)) as i32;
            b = (*src.offset((src_stride + j) as isize) * *src.offset((src_stride + j) as isize))
                as i32;
            c = (*src.offset((2 * src_stride + j) as isize)
                * *src.offset((2 * src_stride + j) as isize)) as i32;
            *dst.offset(j as isize) = (a + b) as i32;
            i = 1;
            while i < height - 2 {
                *dst.offset((i * dst_stride + j) as isize) = (a + b + c) as i32;
                a = b;
                b = c;
                c = (*src.offset(((i + 2) * src_stride + j) as isize)
                    * *src.offset(((i + 2) * src_stride + j) as isize)) as i32;
                i += 1;
            }
            *dst.offset((i * dst_stride + j) as isize) = (a + b + c) as i32;
            *dst.offset(((i + 1) * dst_stride + j) as isize) = (b + c) as i32;
            j += 1;
        }
    }
    i = 0;
    while i < height {
        a = *dst.offset((i * dst_stride) as isize) as i32;
        b = *dst.offset((i * dst_stride + 1) as isize) as i32;
        c = *dst.offset((i * dst_stride + 2) as isize) as i32;
        *dst.offset((i * dst_stride) as isize) = (a + b) as i32;
        j = 1;
        while j < width - 2 {
            *dst.offset((i * dst_stride + j) as isize) = (a + b + c) as i32;
            a = b;
            b = c;
            c = *dst.offset((i * dst_stride + (j + 2)) as isize) as i32;
            j += 1;
        }
        *dst.offset((i * dst_stride + j) as isize) = (a + b + c) as i32;
        *dst.offset((i * dst_stride + (j + 1)) as isize) = (b + c) as i32;
        i += 1;
    }
}
unsafe extern "C-unwind" fn boxsum2(
    src: *mut i32,
    width: i32,
    height: i32,
    src_stride: i32,
    sqr: i32,
    dst: *mut i32,
    dst_stride: i32,
) {
    let mut i: i32 = 0;
    let mut j: i32 = 0;
    let mut a: i32 = 0;
    let mut b: i32 = 0;
    let mut c: i32 = 0;
    let mut d: i32 = 0;
    let mut e: i32 = 0;
    if cfg!(debug_assertions) as i32 != 0 && !(width > 2 * 3) {
        crate::platform::ferrisma_assert_fail(
            b"width > 2 * SGRPROJ_BORDER_HORZ\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/restoration.c\0" as *const u8 as *const core::ffi::c_char,
            488 as u32,
            (::core::mem::transmute::<[u8; 8], [core::ffi::c_char; 8]>(*b"boxsum2\0")).as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(height > 2 * 3) {
        crate::platform::ferrisma_assert_fail(
            b"height > 2 * SGRPROJ_BORDER_VERT\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/restoration.c\0" as *const u8 as *const core::ffi::c_char,
            489 as u32,
            (::core::mem::transmute::<[u8; 8], [core::ffi::c_char; 8]>(*b"boxsum2\0")).as_ptr(),
        );
    } else {
    };
    if sqr == 0 {
        j = 0;
        while j < width {
            a = *src.offset(j as isize) as i32;
            b = *src.offset((src_stride + j) as isize) as i32;
            c = *src.offset((2 * src_stride + j) as isize) as i32;
            d = *src.offset((3 * src_stride + j) as isize) as i32;
            e = *src.offset((4 * src_stride + j) as isize) as i32;
            *dst.offset(j as isize) = (a + b + c) as i32;
            *dst.offset((dst_stride + j) as isize) = (a + b + c + d) as i32;
            i = 2;
            while i < height - 3 {
                *dst.offset((i * dst_stride + j) as isize) = (a + b + c + d + e) as i32;
                a = b;
                b = c;
                c = d;
                d = e;
                e = *src.offset(((i + 3) * src_stride + j) as isize) as i32;
                i += 1;
            }
            *dst.offset((i * dst_stride + j) as isize) = (a + b + c + d + e) as i32;
            *dst.offset(((i + 1) * dst_stride + j) as isize) = (b + c + d + e) as i32;
            *dst.offset(((i + 2) * dst_stride + j) as isize) = (c + d + e) as i32;
            j += 1;
        }
    } else {
        j = 0;
        while j < width {
            a = (*src.offset(j as isize) * *src.offset(j as isize)) as i32;
            b = (*src.offset((src_stride + j) as isize) * *src.offset((src_stride + j) as isize))
                as i32;
            c = (*src.offset((2 * src_stride + j) as isize)
                * *src.offset((2 * src_stride + j) as isize)) as i32;
            d = (*src.offset((3 * src_stride + j) as isize)
                * *src.offset((3 * src_stride + j) as isize)) as i32;
            e = (*src.offset((4 * src_stride + j) as isize)
                * *src.offset((4 * src_stride + j) as isize)) as i32;
            *dst.offset(j as isize) = (a + b + c) as i32;
            *dst.offset((dst_stride + j) as isize) = (a + b + c + d) as i32;
            i = 2;
            while i < height - 3 {
                *dst.offset((i * dst_stride + j) as isize) = (a + b + c + d + e) as i32;
                a = b;
                b = c;
                c = d;
                d = e;
                e = (*src.offset(((i + 3) * src_stride + j) as isize)
                    * *src.offset(((i + 3) * src_stride + j) as isize)) as i32;
                i += 1;
            }
            *dst.offset((i * dst_stride + j) as isize) = (a + b + c + d + e) as i32;
            *dst.offset(((i + 1) * dst_stride + j) as isize) = (b + c + d + e) as i32;
            *dst.offset(((i + 2) * dst_stride + j) as isize) = (c + d + e) as i32;
            j += 1;
        }
    }
    i = 0;
    while i < height {
        a = *dst.offset((i * dst_stride) as isize) as i32;
        b = *dst.offset((i * dst_stride + 1) as isize) as i32;
        c = *dst.offset((i * dst_stride + 2) as isize) as i32;
        d = *dst.offset((i * dst_stride + 3) as isize) as i32;
        e = *dst.offset((i * dst_stride + 4) as isize) as i32;
        *dst.offset((i * dst_stride) as isize) = (a + b + c) as i32;
        *dst.offset((i * dst_stride + 1) as isize) = (a + b + c + d) as i32;
        j = 2;
        while j < width - 3 {
            *dst.offset((i * dst_stride + j) as isize) = (a + b + c + d + e) as i32;
            a = b;
            b = c;
            c = d;
            d = e;
            e = *dst.offset((i * dst_stride + (j + 3)) as isize) as i32;
            j += 1;
        }
        *dst.offset((i * dst_stride + j) as isize) = (a + b + c + d + e) as i32;
        *dst.offset((i * dst_stride + (j + 1)) as isize) = (b + c + d + e) as i32;
        *dst.offset((i * dst_stride + (j + 2)) as isize) = (c + d + e) as i32;
        i += 1;
    }
}
unsafe extern "C-unwind" fn boxsum(
    src: *mut i32,
    width: i32,
    height: i32,
    src_stride: i32,
    r: i32,
    sqr: i32,
    dst: *mut i32,
    dst_stride: i32,
) {
    if r == 1 {
        boxsum1(src, width, height, src_stride, sqr, dst, dst_stride);
    } else if r == 2 {
        boxsum2(src, width, height, src_stride, sqr, dst, dst_stride);
    } else {
        if cfg!(debug_assertions) as i32 != 0 && !(0 != 0) {
            crate::platform::ferrisma_assert_fail(
                b"0 && \"Invalid value of r in self-guided filter\"\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/common/restoration.c\0" as *const u8 as *const core::ffi::c_char,
                581 as u32,
                (::core::mem::transmute::<[u8; 7], [core::ffi::c_char; 7]>(*b"boxsum\0")).as_ptr(),
            );
        } else {
        };
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_decode_xq")]
pub unsafe extern "C-unwind" fn av1_decode_xq(
    xqd: *const i32,
    xq: *mut i32,
    params: *const sgr_params_type,
) {
    if (*params).r[0] == 0 {
        *xq.offset(0) = 0;
        *xq.offset(1) = (1 << SGRPROJ_PRJ_BITS) - *xqd.offset(1);
    } else if (*params).r[1] == 0 {
        *xq.offset(0) = *xqd.offset(0);
        *xq.offset(1) = 0;
    } else {
        *xq.offset(0) = *xqd.offset(0);
        *xq.offset(1) = (1 << SGRPROJ_PRJ_BITS) - *xq.offset(0) - *xqd.offset(1);
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_x_by_xplus1")]
pub static av1_x_by_xplus1: [i32; 256] = [
    1, 128, 171, 192, 205, 213, 219, 224, 228, 230, 233, 235, 236, 238, 239, 240, 241, 242, 243,
    243, 244, 244, 245, 245, 246, 246, 247, 247, 247, 247, 248, 248, 248, 248, 249, 249, 249, 249,
    249, 250, 250, 250, 250, 250, 250, 250, 251, 251, 251, 251, 251, 251, 251, 251, 251, 251, 252,
    252, 252, 252, 252, 252, 252, 252, 252, 252, 252, 252, 252, 252, 252, 252, 252, 253, 253, 253,
    253, 253, 253, 253, 253, 253, 253, 253, 253, 253, 253, 253, 253, 253, 253, 253, 253, 253, 253,
    253, 253, 253, 253, 253, 253, 253, 254, 254, 254, 254, 254, 254, 254, 254, 254, 254, 254, 254,
    254, 254, 254, 254, 254, 254, 254, 254, 254, 254, 254, 254, 254, 254, 254, 254, 254, 254, 254,
    254, 254, 254, 254, 254, 254, 254, 254, 254, 254, 254, 254, 254, 254, 254, 254, 254, 254, 254,
    254, 254, 254, 254, 254, 254, 254, 254, 254, 254, 254, 254, 254, 254, 254, 254, 254, 254, 255,
    255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255,
    255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255,
    255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255,
    255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255,
    255, 255, 255, 255, 255, 255, 255, 255, 256,
];
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_one_by_x")]
pub static av1_one_by_x: [i32; 25] = [
    4096, 2048, 1365, 1024, 819, 683, 585, 512, 455, 410, 372, 341, 315, 293, 273, 256, 241, 228,
    216, 205, 195, 186, 178, 171, 164,
];
unsafe extern "C-unwind" fn calculate_intermediate_result(
    dgd: *mut i32,
    width: i32,
    height: i32,
    dgd_stride: i32,
    bit_depth: i32,
    sgr_params_idx: i32,
    radius_idx: i32,
    pass: i32,
    mut A: *mut i32,
    mut B: *mut i32,
) {
    let params: *const sgr_params_type =
        &*av1_sgr_params.as_ptr().offset(sgr_params_idx as isize) as *const sgr_params_type;
    let r: i32 = (*params).r[radius_idx as usize];
    let width_ext: i32 = width + 2 * SGRPROJ_BORDER_HORZ;
    let height_ext: i32 = height + 2 * SGRPROJ_BORDER_VERT;
    let buf_stride: i32 = (width_ext + 3 & !(3)) + 16;
    let step: i32 = if pass == 0 { 1 } else { 2 };
    let mut i: i32 = 0;
    let mut j: i32 = 0;
    if cfg!(debug_assertions) as i32 != 0 && !(r <= 2) {
        crate::platform::ferrisma_assert_fail(
            b"r <= MAX_RADIUS && \"Need MAX_RADIUS >= r\"\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/common/restoration.c\0" as *const u8 as *const core::ffi::c_char,
            641 as u32,
            (::core::mem::transmute::<[u8; 30], [core::ffi::c_char; 30]>(
                *b"calculate_intermediate_result\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(r <= 3 - 1 && r <= 3 - 1) {
        crate::platform::ferrisma_assert_fail(
            b"r <= SGRPROJ_BORDER_VERT - 1 && r <= SGRPROJ_BORDER_HORZ - 1 && \"Need SGRPROJ_BORDER_* >= r+1\"\0"
                as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/restoration.c\0" as *const u8
                as *const core::ffi::c_char,
            643 as u32,
            (::core::mem::transmute::<
                [u8; 30],
                [core::ffi::c_char; 30],
            >(*b"calculate_intermediate_result\0"))
                .as_ptr(),
        );
    } else {
    };
    boxsum(
        dgd.offset(-((dgd_stride * SGRPROJ_BORDER_VERT) as isize))
            .offset(-(SGRPROJ_BORDER_HORZ as isize)),
        width_ext,
        height_ext,
        dgd_stride,
        r,
        0,
        B,
        buf_stride,
    );
    boxsum(
        dgd.offset(-((dgd_stride * SGRPROJ_BORDER_VERT) as isize))
            .offset(-(SGRPROJ_BORDER_HORZ as isize)),
        width_ext,
        height_ext,
        dgd_stride,
        r,
        1,
        A,
        buf_stride,
    );
    A = A.offset((SGRPROJ_BORDER_VERT * buf_stride + SGRPROJ_BORDER_HORZ) as isize);
    B = B.offset((SGRPROJ_BORDER_VERT * buf_stride + SGRPROJ_BORDER_HORZ) as isize);
    i = -1;
    while i < height + 1 {
        j = -1;
        while j < width + 1 {
            let k: i32 = i * buf_stride + j;
            let n: i32 = (2 * r + 1) * (2 * r + 1);
            let a: u32 = (*A.offset(k as isize) + (1 << 2 * (bit_depth - 8) >> 1)
                >> 2 * (bit_depth - 8)) as u32;
            let b: u32 =
                (*B.offset(k as isize) + (1 << bit_depth - 8 >> 1) >> bit_depth - 8) as u32;
            let p: u32 = if a.wrapping_mul(n as u32) < b.wrapping_mul(b) {
                0 as u32
            } else {
                a.wrapping_mul(n as u32).wrapping_sub(b.wrapping_mul(b))
            };
            let s: u32 = (*params).s[radius_idx as usize] as u32;
            let z: u32 = p.wrapping_mul(s).wrapping_add((1 << 20 >> 1) as u32) >> 20;
            *A.offset(k as isize) =
                av1_x_by_xplus1[(if z < 255 as u32 { z } else { 255 as u32 }) as usize];
            *B.offset(k as isize) = ((((1 << 8) - *A.offset(k as isize)) as u32)
                .wrapping_mul(*B.offset(k as isize) as u32)
                .wrapping_mul(av1_one_by_x[(n - 1) as usize] as u32)
                .wrapping_add((1 << 12 >> 1) as u32)
                >> 12) as i32;
            j += 1;
        }
        i += step;
    }
}
unsafe extern "C-unwind" fn selfguided_restoration_fast_internal(
    dgd: *mut i32,
    width: i32,
    height: i32,
    dgd_stride: i32,
    dst: *mut i32,
    dst_stride: i32,
    bit_depth: i32,
    sgr_params_idx: i32,
    radius_idx: i32,
) {
    let params: *const sgr_params_type =
        &*av1_sgr_params.as_ptr().offset(sgr_params_idx as isize) as *const sgr_params_type;
    let r: i32 = (*params).r[radius_idx as usize];
    let width_ext: i32 = width + 2 * SGRPROJ_BORDER_HORZ;
    let buf_stride: i32 = (width_ext + 3 & !(3)) + 16;
    let mut A_: [i32; 8100] = [0; 8100];
    let mut B_: [i32; 8100] = [0; 8100];
    let mut A: *mut i32 = A_.as_mut_ptr();
    let mut B: *mut i32 = B_.as_mut_ptr();
    let mut i: i32 = 0;
    let mut j: i32 = 0;
    calculate_intermediate_result(
        dgd,
        width,
        height,
        dgd_stride,
        bit_depth,
        sgr_params_idx,
        radius_idx,
        1,
        A,
        B,
    );
    A = A.offset((SGRPROJ_BORDER_VERT * buf_stride + SGRPROJ_BORDER_HORZ) as isize);
    B = B.offset((SGRPROJ_BORDER_VERT * buf_stride + SGRPROJ_BORDER_HORZ) as isize);
    if cfg!(debug_assertions) as i32 != 0 && !(r == 2) {
        crate::platform::ferrisma_assert_fail(
            b"r == 2\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/restoration.c\0" as *const u8 as *const core::ffi::c_char,
            741 as u32,
            (::core::mem::transmute::<[u8; 37], [core::ffi::c_char; 37]>(
                *b"selfguided_restoration_fast_internal\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    i = 0;
    while i < height {
        if i & 1 == 0 {
            j = 0;
            while j < width {
                let k: i32 = i * buf_stride + j;
                let l: i32 = i * dgd_stride + j;
                let m: i32 = i * dst_stride + j;
                let nb: i32 = 5;
                let a: i32 = (*A.offset((k - buf_stride) as isize)
                    + *A.offset((k + buf_stride) as isize))
                    * 6
                    + (*A.offset((k - 1 - buf_stride) as isize)
                        + *A.offset((k - 1 + buf_stride) as isize)
                        + *A.offset((k + 1 - buf_stride) as isize)
                        + *A.offset((k + 1 + buf_stride) as isize))
                        * 5;
                let b: i32 = (*B.offset((k - buf_stride) as isize)
                    + *B.offset((k + buf_stride) as isize))
                    * 6
                    + (*B.offset((k - 1 - buf_stride) as isize)
                        + *B.offset((k - 1 + buf_stride) as isize)
                        + *B.offset((k + 1 - buf_stride) as isize)
                        + *B.offset((k + 1 + buf_stride) as isize))
                        * 5;
                let v: i32 = a * *dgd.offset(l as isize) + b;
                *dst.offset(m as isize) = v + (1 << 8 + nb - 4 >> 1) >> 8 + nb - 4;
                j += 1;
            }
        } else {
            j = 0;
            while j < width {
                let k_0: i32 = i * buf_stride + j;
                let l_0: i32 = i * dgd_stride + j;
                let m_0: i32 = i * dst_stride + j;
                let nb_0: i32 = 4;
                let a_0: i32 = *A.offset(k_0 as isize) * 6
                    + (*A.offset((k_0 - 1) as isize) + *A.offset((k_0 + 1) as isize)) * 5;
                let b_0: i32 = *B.offset(k_0 as isize) * 6
                    + (*B.offset((k_0 - 1) as isize) + *B.offset((k_0 + 1) as isize)) * 5;
                let v_0: i32 = a_0 * *dgd.offset(l_0 as isize) + b_0;
                *dst.offset(m_0 as isize) = v_0 + (1 << 8 + nb_0 - 4 >> 1) >> 8 + nb_0 - 4;
                j += 1;
            }
        }
        i += 1;
    }
}
unsafe extern "C-unwind" fn selfguided_restoration_internal(
    dgd: *mut i32,
    width: i32,
    height: i32,
    dgd_stride: i32,
    dst: *mut i32,
    dst_stride: i32,
    bit_depth: i32,
    sgr_params_idx: i32,
    radius_idx: i32,
) {
    let width_ext: i32 = width + 2 * SGRPROJ_BORDER_HORZ;
    let buf_stride: i32 = (width_ext + 3 & !(3)) + 16;
    let mut A_: [i32; 8100] = [0; 8100];
    let mut B_: [i32; 8100] = [0; 8100];
    let mut A: *mut i32 = A_.as_mut_ptr();
    let mut B: *mut i32 = B_.as_mut_ptr();
    let mut i: i32 = 0;
    let mut j: i32 = 0;
    calculate_intermediate_result(
        dgd,
        width,
        height,
        dgd_stride,
        bit_depth,
        sgr_params_idx,
        radius_idx,
        0,
        A,
        B,
    );
    A = A.offset((SGRPROJ_BORDER_VERT * buf_stride + SGRPROJ_BORDER_HORZ) as isize);
    B = B.offset((SGRPROJ_BORDER_VERT * buf_stride + SGRPROJ_BORDER_HORZ) as isize);
    i = 0;
    while i < height {
        j = 0;
        while j < width {
            let k: i32 = i * buf_stride + j;
            let l: i32 = i * dgd_stride + j;
            let m: i32 = i * dst_stride + j;
            let nb: i32 = 5;
            let a: i32 = (*A.offset(k as isize)
                + *A.offset((k - 1) as isize)
                + *A.offset((k + 1) as isize)
                + *A.offset((k - buf_stride) as isize)
                + *A.offset((k + buf_stride) as isize))
                * 4
                + (*A.offset((k - 1 - buf_stride) as isize)
                    + *A.offset((k - 1 + buf_stride) as isize)
                    + *A.offset((k + 1 - buf_stride) as isize)
                    + *A.offset((k + 1 + buf_stride) as isize))
                    * 3;
            let b: i32 = (*B.offset(k as isize)
                + *B.offset((k - 1) as isize)
                + *B.offset((k + 1) as isize)
                + *B.offset((k - buf_stride) as isize)
                + *B.offset((k + buf_stride) as isize))
                * 4
                + (*B.offset((k - 1 - buf_stride) as isize)
                    + *B.offset((k - 1 + buf_stride) as isize)
                    + *B.offset((k + 1 - buf_stride) as isize)
                    + *B.offset((k + 1 + buf_stride) as isize))
                    * 3;
            let v: i32 = a * *dgd.offset(l as isize) + b;
            *dst.offset(m as isize) = v + (1 << 8 + nb - 4 >> 1) >> 8 + nb - 4;
            j += 1;
        }
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_selfguided_restoration_c"
)]
pub unsafe extern "C-unwind" fn av1_selfguided_restoration_c(
    dgd8: *const u8,
    width: i32,
    height: i32,
    dgd_stride: i32,
    flt0: *mut i32,
    flt1: *mut i32,
    flt_stride: i32,
    sgr_params_idx: i32,
    bit_depth: i32,
    highbd: i32,
) -> i32 {
    let mut dgd32_: [i32; 8100] = [0; 8100];
    let dgd32_stride: i32 = width + 2 * SGRPROJ_BORDER_HORZ;
    let dgd32: *mut i32 = dgd32_
        .as_mut_ptr()
        .offset((dgd32_stride * SGRPROJ_BORDER_VERT) as isize)
        .offset(SGRPROJ_BORDER_HORZ as isize);
    if highbd != 0 {
        let dgd16: *const u16 = ((dgd8 as usize) << 1) as *mut u16;
        let mut i: i32 = -SGRPROJ_BORDER_VERT;
        while i < height + SGRPROJ_BORDER_VERT {
            let mut j: i32 = -SGRPROJ_BORDER_HORZ;
            while j < width + SGRPROJ_BORDER_HORZ {
                *dgd32.offset((i * dgd32_stride + j) as isize) =
                    *dgd16.offset((i * dgd_stride + j) as isize) as i32;
                j += 1;
            }
            i += 1;
        }
    } else {
        let mut i_0: i32 = -SGRPROJ_BORDER_VERT;
        while i_0 < height + SGRPROJ_BORDER_VERT {
            let mut j_0: i32 = -SGRPROJ_BORDER_HORZ;
            while j_0 < width + SGRPROJ_BORDER_HORZ {
                *dgd32.offset((i_0 * dgd32_stride + j_0) as isize) =
                    *dgd8.offset((i_0 * dgd_stride + j_0) as isize) as i32;
                j_0 += 1;
            }
            i_0 += 1;
        }
    }
    let params: *const sgr_params_type =
        &*av1_sgr_params.as_ptr().offset(sgr_params_idx as isize) as *const sgr_params_type;
    if cfg!(debug_assertions) as i32 != 0 && ((*params).r[0] == 0 && (*params).r[1] == 0) {
        crate::platform::ferrisma_assert_fail(
            b"!(params->r[0] == 0 && params->r[1] == 0)\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/restoration.c\0" as *const u8 as *const core::ffi::c_char,
            851 as u32,
            (::core::mem::transmute::<[u8; 29], [core::ffi::c_char; 29]>(
                *b"av1_selfguided_restoration_c\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if (*params).r[0] > 0 {
        selfguided_restoration_fast_internal(
            dgd32,
            width,
            height,
            dgd32_stride,
            flt0,
            flt_stride,
            bit_depth,
            sgr_params_idx,
            0,
        );
    }
    if (*params).r[1] > 0 {
        selfguided_restoration_internal(
            dgd32,
            width,
            height,
            dgd32_stride,
            flt1,
            flt_stride,
            bit_depth,
            sgr_params_idx,
            1,
        );
    }
    return 0;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_apply_selfguided_restoration_c"
)]
pub unsafe extern "C-unwind" fn av1_apply_selfguided_restoration_c(
    dat8: *const u8,
    width: i32,
    height: i32,
    stride: i32,
    eps: i32,
    xqd: *const i32,
    dst8: *mut u8,
    dst_stride: i32,
    tmpbuf: *mut i32,
    bit_depth: i32,
    highbd: i32,
) -> i32 {
    let flt0: *mut i32 = tmpbuf;
    let flt1: *mut i32 = flt0.offset(RESTORATION_UNITPELS_MAX as isize);
    if cfg!(debug_assertions) as i32 != 0
        && !(width * height <= (256 * 3 / 2 + 2 * 3 + 16) * (256 * 3 / 2 + 2 * 3 + 8))
    {
        crate::platform::ferrisma_assert_fail(
            b"width * height <= RESTORATION_UNITPELS_MAX\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/common/restoration.c\0" as *const u8 as *const core::ffi::c_char,
            870 as u32,
            (::core::mem::transmute::<[u8; 35], [core::ffi::c_char; 35]>(
                *b"av1_apply_selfguided_restoration_c\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let ret: i32 = av1_selfguided_restoration_c(
        dat8, width, height, stride, flt0, flt1, width, eps, bit_depth, highbd,
    ) as i32;
    if ret != 0 {
        return ret;
    }
    let params: *const sgr_params_type =
        &*av1_sgr_params.as_ptr().offset(eps as isize) as *const sgr_params_type;
    let mut xq: [i32; 2] = [0; 2];
    av1_decode_xq(xqd, xq.as_mut_ptr(), params);
    let mut i: i32 = 0;
    while i < height {
        let mut j: i32 = 0;
        while j < width {
            let k: i32 = i * width + j;
            let dst8ij: *mut u8 = dst8.offset((i * dst_stride) as isize).offset(j as isize);
            let dat8ij: *const u8 = dat8.offset((i * stride) as isize).offset(j as isize);
            let pre_u: u16 = (if highbd != 0 {
                *(((dat8ij as usize) << 1) as *mut u16) as i32
            } else {
                *dat8ij as i32
            }) as u16;
            let u: i32 = (pre_u as i32) << SGRPROJ_RST_BITS;
            let mut v: i32 = u << SGRPROJ_PRJ_BITS;
            if (*params).r[0] > 0 {
                v = (v as i32 + (xq[0] * (*flt0.offset(k as isize) - u)) as i32) as i32;
            }
            if (*params).r[1] > 0 {
                v = (v as i32 + (xq[1] * (*flt1.offset(k as isize) - u)) as i32) as i32;
            }
            let w: i16 = (v + (1 << 7 + 4 >> 1) >> 7 + 4) as i16;
            let out: u16 = clip_pixel_highbd(w as i32, bit_depth) as u16;
            if highbd != 0 {
                *(((dst8ij as usize) << 1) as *mut u16) = out;
            } else {
                *dst8ij = out as u8;
            }
            j += 1;
        }
        i += 1;
    }
    return 0;
}
unsafe extern "C-unwind" fn sgrproj_filter_stripe(
    rui: *const RestorationUnitInfo,
    stripe_width: i32,
    stripe_height: i32,
    procunit_width: i32,
    src: *const u8,
    src_stride: i32,
    dst: *mut u8,
    dst_stride: i32,
    tmpbuf: *mut i32,
    bit_depth: i32,
    error_info: *mut aom_internal_error_info,
) {
    if cfg!(debug_assertions) as i32 != 0 && !(bit_depth == 8) {
        crate::platform::ferrisma_assert_fail(
            b"bit_depth == 8\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/restoration.c\0" as *const u8 as *const core::ffi::c_char,
            911 as u32,
            (::core::mem::transmute::<[u8; 22], [core::ffi::c_char; 22]>(
                *b"sgrproj_filter_stripe\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let mut j: i32 = 0;
    while j < stripe_width {
        let w: i32 = if procunit_width < stripe_width - j {
            procunit_width
        } else {
            stripe_width - j
        };
        if av1_apply_selfguided_restoration.expect("non-null function pointer")(
            src.offset(j as isize),
            w,
            stripe_height,
            src_stride,
            (*rui).sgrproj_info.ep,
            ((*rui).sgrproj_info.xqd).as_ptr(),
            dst.offset(j as isize),
            dst_stride,
            tmpbuf,
            bit_depth,
            0,
        ) != 0
        {
            aom_internal_error(
                error_info,
                AOM_CODEC_MEM_ERROR,
                b"Error allocating buffer in av1_apply_selfguided_restoration\0" as *const u8
                    as *const core::ffi::c_char,
            );
        }
        j += procunit_width;
    }
}
unsafe extern "C-unwind" fn wiener_filter_stripe_highbd(
    rui: *const RestorationUnitInfo,
    stripe_width: i32,
    stripe_height: i32,
    procunit_width: i32,
    src8: *const u8,
    src_stride: i32,
    dst8: *mut u8,
    dst_stride: i32,
    tmpbuf: *mut i32,
    bit_depth: i32,
    error_info: *mut aom_internal_error_info,
) {
    let conv_params: WienerConvolveParams =
        get_conv_params_wiener(bit_depth) as WienerConvolveParams;
    let mut j: i32 = 0;
    while j < stripe_width {
        let w: i32 = if procunit_width < stripe_width - j + 15 & !(15) {
            procunit_width
        } else {
            stripe_width - j + 15 & !(15)
        };
        let src8_p: *const u8 = src8.offset(j as isize);
        let dst8_p: *mut u8 = dst8.offset(j as isize);
        av1_highbd_wiener_convolve_add_src.expect("non-null function pointer")(
            src8_p,
            src_stride as isize,
            dst8_p,
            dst_stride as isize,
            ((*rui).wiener_info.hfilter).as_ptr(),
            16,
            ((*rui).wiener_info.vfilter).as_ptr(),
            16,
            w,
            stripe_height,
            &conv_params,
            bit_depth,
        );
        j += procunit_width;
    }
}
unsafe extern "C-unwind" fn sgrproj_filter_stripe_highbd(
    rui: *const RestorationUnitInfo,
    stripe_width: i32,
    stripe_height: i32,
    procunit_width: i32,
    src8: *const u8,
    src_stride: i32,
    dst8: *mut u8,
    dst_stride: i32,
    tmpbuf: *mut i32,
    bit_depth: i32,
    error_info: *mut aom_internal_error_info,
) {
    let mut j: i32 = 0;
    while j < stripe_width {
        let w: i32 = if procunit_width < stripe_width - j {
            procunit_width
        } else {
            stripe_width - j
        };
        if av1_apply_selfguided_restoration.expect("non-null function pointer")(
            src8.offset(j as isize),
            w,
            stripe_height,
            src_stride,
            (*rui).sgrproj_info.ep,
            ((*rui).sgrproj_info.xqd).as_ptr(),
            dst8.offset(j as isize),
            dst_stride,
            tmpbuf,
            bit_depth,
            1,
        ) != 0
        {
            aom_internal_error(
                error_info,
                AOM_CODEC_MEM_ERROR,
                b"Error allocating buffer in av1_apply_selfguided_restoration\0" as *const u8
                    as *const core::ffi::c_char,
            );
        }
        j += procunit_width;
    }
}
static stripe_filters: [stripe_filter_fun; 4] = [
    Some(wiener_filter_stripe),
    Some(sgrproj_filter_stripe),
    Some(wiener_filter_stripe_highbd),
    Some(sgrproj_filter_stripe_highbd),
];
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_loop_restoration_filter_unit"
)]
pub unsafe extern "C-unwind" fn av1_loop_restoration_filter_unit(
    limits: *const RestorationTileLimits,
    rui: *const RestorationUnitInfo,
    rsb: *const RestorationStripeBoundaries,
    rlbs: *mut RestorationLineBuffers,
    plane_w: i32,
    plane_h: i32,
    ss_x: i32,
    ss_y: i32,
    highbd: i32,
    bit_depth: i32,
    data8: *mut u8,
    stride: i32,
    dst8: *mut u8,
    dst_stride: i32,
    tmpbuf: *mut i32,
    optimized_lr: i32,
    error_info: *mut aom_internal_error_info,
) {
    let unit_rtype: RestorationType = (*rui).restoration_type;
    let unit_h: i32 = (*limits).v_end - (*limits).v_start;
    let unit_w: i32 = (*limits).h_end - (*limits).h_start;
    let data8_tl: *mut u8 = data8
        .offset(((*limits).v_start as isize * stride as isize) as isize)
        .offset((*limits).h_start as isize);
    let dst8_tl: *mut u8 = dst8
        .offset(((*limits).v_start as isize * dst_stride as isize) as isize)
        .offset((*limits).h_start as isize);
    if unit_rtype as u32 == RESTORE_NONE as i32 as u32 {
        copy_rest_unit(
            unit_w, unit_h, data8_tl, stride, dst8_tl, dst_stride, highbd,
        );
        return;
    }
    let filter_idx: i32 = 2 * highbd + (unit_rtype as u32 == RESTORE_SGRPROJ as i32 as u32) as i32;
    if cfg!(debug_assertions) as i32 != 0 && !(filter_idx < 4) {
        crate::platform::ferrisma_assert_fail(
            b"filter_idx < NUM_STRIPE_FILTERS\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/restoration.c\0" as *const u8 as *const core::ffi::c_char,
            1009 as u32,
            (::core::mem::transmute::<[u8; 33], [core::ffi::c_char; 33]>(
                *b"av1_loop_restoration_filter_unit\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let stripe_filter: stripe_filter_fun = stripe_filters[filter_idx as usize];
    let procunit_width: i32 = RESTORATION_PROC_UNIT_SIZE >> ss_x;
    let mut remaining_stripes: RestorationTileLimits = *limits;
    let mut i: i32 = 0;
    while i < unit_h {
        let mut copy_above: i32 = 0;
        let mut copy_below: i32 = 0;
        remaining_stripes.v_start = (*limits).v_start + i;
        get_stripe_boundary_info(
            &raw mut remaining_stripes,
            plane_w,
            plane_h,
            ss_y,
            &raw mut copy_above,
            &raw mut copy_below,
        );
        let full_stripe_height: i32 = RESTORATION_PROC_UNIT_SIZE >> ss_y;
        let runit_offset: i32 = RESTORATION_UNIT_OFFSET >> ss_y;
        let frame_stripe: i32 = (remaining_stripes.v_start + runit_offset) / full_stripe_height;
        let rsb_row: i32 = RESTORATION_CTX_VERT * frame_stripe;
        let nominal_stripe_height: i32 =
            full_stripe_height - (if frame_stripe == 0 { runit_offset } else { 0 });
        let h: i32 = if nominal_stripe_height < remaining_stripes.v_end - remaining_stripes.v_start
        {
            nominal_stripe_height
        } else {
            remaining_stripes.v_end - remaining_stripes.v_start
        };
        setup_processing_stripe_boundary(
            &raw mut remaining_stripes,
            rsb,
            rsb_row,
            highbd,
            h,
            data8,
            stride,
            rlbs,
            copy_above,
            copy_below,
            optimized_lr,
        );
        stripe_filter.expect("non-null function pointer")(
            rui,
            unit_w,
            h,
            procunit_width,
            data8_tl.offset((i * stride) as isize),
            stride,
            dst8_tl.offset((i * dst_stride) as isize),
            dst_stride,
            tmpbuf,
            bit_depth,
            error_info,
        );
        restore_processing_stripe_boundary(
            &raw mut remaining_stripes,
            rlbs,
            highbd,
            h,
            data8,
            stride,
            copy_above,
            copy_below,
            optimized_lr,
        );
        i += h;
    }
}
unsafe extern "C-unwind" fn filter_frame_on_unit(
    limits: *const RestorationTileLimits,
    rest_unit_idx: i32,
    priv_0: *mut core::ffi::c_void,
    tmpbuf: *mut i32,
    rlbs: *mut RestorationLineBuffers,
    error_info: *mut aom_internal_error_info,
) {
    let ctxt: *mut FilterFrameCtxt = priv_0 as *mut FilterFrameCtxt;
    let rsi: *const RestorationInfo = (*ctxt).rsi;
    av1_loop_restoration_filter_unit(
        limits,
        &raw mut *((*rsi).unit_info).offset(rest_unit_idx as isize),
        &(*rsi).boundaries,
        rlbs,
        (*ctxt).plane_w,
        (*ctxt).plane_h,
        (*ctxt).ss_x,
        (*ctxt).ss_y,
        (*ctxt).highbd,
        (*ctxt).bit_depth,
        (*ctxt).data8,
        (*ctxt).data_stride,
        (*ctxt).dst8,
        (*ctxt).dst_stride,
        tmpbuf,
        (*rsi).optimized_lr,
        error_info,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_loop_restoration_filter_frame_init"
)]
pub unsafe extern "C-unwind" fn av1_loop_restoration_filter_frame_init(
    lr_ctxt: *mut AV1LrStruct,
    frame: *mut YV12_BUFFER_CONFIG,
    cm: *mut AV1_COMMON,
    optimized_lr: i32,
    num_planes: i32,
) {
    let seq_params: *const SequenceHeader = (*cm).seq_params;
    let bit_depth: i32 = (*seq_params).bit_depth as i32;
    let highbd: i32 = (*seq_params).use_highbitdepth as i32;
    (*lr_ctxt).dst = &raw mut (*cm).rst_frame;
    let frame_width: i32 = (*frame).c2rust_unnamed_1.crop_widths[0];
    let frame_height: i32 = (*frame).c2rust_unnamed_2.crop_heights[0];
    if aom_realloc_frame_buffer(
        (*lr_ctxt).dst,
        frame_width,
        frame_height,
        (*seq_params).subsampling_x,
        (*seq_params).subsampling_y,
        highbd,
        AOM_RESTORATION_FRAME_BORDER,
        (*cm).features.byte_alignment,
        0 as *mut aom_codec_frame_buffer_t,
        None,
        core::ptr::null_mut::<core::ffi::c_void>(),
        0 != 0,
        0,
    ) != AOM_CODEC_OK as i32
    {
        aom_internal_error(
            (*cm).error,
            AOM_CODEC_MEM_ERROR,
            b"Failed to allocate restoration dst buffer\0" as *const u8 as *const core::ffi::c_char,
        );
    }
    (*lr_ctxt).on_rest_unit = Some(filter_frame_on_unit);
    (*lr_ctxt).frame = frame;
    let mut plane: i32 = 0;
    while plane < num_planes {
        let rsi: *mut RestorationInfo =
            &raw mut *((*cm).rst_info).as_mut_ptr().offset(plane as isize) as *mut RestorationInfo;
        let rtype: RestorationType = (*rsi).frame_restoration_type;
        (*rsi).optimized_lr = optimized_lr;
        (*lr_ctxt).ctxt[plane as usize].rsi = rsi;
        if !(rtype as u32 == RESTORE_NONE as i32 as u32) {
            let is_uv: i32 = (plane > 0) as i32;
            let mut plane_w: i32 = 0;
            let mut plane_h: i32 = 0;
            av1_get_upsampled_plane_size(cm, is_uv, &raw mut plane_w, &raw mut plane_h);
            if cfg!(debug_assertions) as i32 != 0
                && !(plane_w == (*frame).c2rust_unnamed_1.crop_widths[is_uv as usize])
            {
                crate::platform::ferrisma_assert_fail(
                    b"plane_w == frame->crop_widths[is_uv]\0" as *const u8
                        as *const core::ffi::c_char,
                    b"upstream/aom/av1/common/restoration.c\0" as *const u8
                        as *const core::ffi::c_char,
                    1105 as u32,
                    (::core::mem::transmute::<[u8; 39], [core::ffi::c_char; 39]>(
                        *b"av1_loop_restoration_filter_frame_init\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            if cfg!(debug_assertions) as i32 != 0
                && !(plane_h == (*frame).c2rust_unnamed_2.crop_heights[is_uv as usize])
            {
                crate::platform::ferrisma_assert_fail(
                    b"plane_h == frame->crop_heights[is_uv]\0" as *const u8
                        as *const core::ffi::c_char,
                    b"upstream/aom/av1/common/restoration.c\0" as *const u8
                        as *const core::ffi::c_char,
                    1106 as u32,
                    (::core::mem::transmute::<[u8; 39], [core::ffi::c_char; 39]>(
                        *b"av1_loop_restoration_filter_frame_init\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            av1_extend_frame(
                (*frame).c2rust_unnamed_4.buffers[plane as usize],
                plane_w,
                plane_h,
                (*frame).c2rust_unnamed_3.strides[is_uv as usize],
                RESTORATION_BORDER,
                RESTORATION_BORDER,
                highbd,
            );
            let lr_plane_ctxt: *mut FilterFrameCtxt =
                &raw mut *((*lr_ctxt).ctxt).as_mut_ptr().offset(plane as isize)
                    as *mut FilterFrameCtxt;
            (*lr_plane_ctxt).ss_x = (is_uv != 0 && (*seq_params).subsampling_x != 0) as i32;
            (*lr_plane_ctxt).ss_y = (is_uv != 0 && (*seq_params).subsampling_y != 0) as i32;
            (*lr_plane_ctxt).plane_w = plane_w;
            (*lr_plane_ctxt).plane_h = plane_h;
            (*lr_plane_ctxt).highbd = highbd;
            (*lr_plane_ctxt).bit_depth = bit_depth;
            (*lr_plane_ctxt).data8 = (*frame).c2rust_unnamed_4.buffers[plane as usize];
            (*lr_plane_ctxt).dst8 = (*(*lr_ctxt).dst).c2rust_unnamed_4.buffers[plane as usize];
            (*lr_plane_ctxt).data_stride = (*frame).c2rust_unnamed_3.strides[is_uv as usize];
            (*lr_plane_ctxt).dst_stride =
                (*(*lr_ctxt).dst).c2rust_unnamed_3.strides[is_uv as usize];
        }
        plane += 1;
    }
}
unsafe extern "C-unwind" fn loop_restoration_copy_planes(
    loop_rest_ctxt: *mut AV1LrStruct,
    cm: *mut AV1_COMMON,
    num_planes: i32,
) {
    static copy_funs: [copy_fun; 3] = [
        Some(aom_yv12_partial_coloc_copy_y_c),
        Some(aom_yv12_partial_coloc_copy_u_c),
        Some(aom_yv12_partial_coloc_copy_v_c),
    ];
    if cfg!(debug_assertions) as i32 != 0 && !(num_planes <= 3) {
        crate::platform::ferrisma_assert_fail(
            b"num_planes <= 3\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/restoration.c\0" as *const u8 as *const core::ffi::c_char,
            1134 as u32,
            (::core::mem::transmute::<[u8; 29], [core::ffi::c_char; 29]>(
                *b"loop_restoration_copy_planes\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let mut plane: i32 = 0;
    while plane < num_planes {
        if !((*cm).rst_info[plane as usize].frame_restoration_type as u32
            == RESTORE_NONE as i32 as u32)
        {
            let lr_plane_ctxt: *mut FilterFrameCtxt =
                &raw mut *((*loop_rest_ctxt).ctxt).as_mut_ptr().offset(plane as isize)
                    as *mut FilterFrameCtxt;
            (copy_funs[plane as usize]).expect("non-null function pointer")(
                (*loop_rest_ctxt).dst,
                (*loop_rest_ctxt).frame,
                0,
                (*lr_plane_ctxt).plane_w,
                0,
                (*lr_plane_ctxt).plane_h,
            );
        }
        plane += 1;
    }
}
unsafe extern "C-unwind" fn foreach_rest_unit_in_plane(
    cm: *const AV1Common,
    plane: i32,
    on_rest_unit: rest_unit_visitor_t,
    priv_0: *mut core::ffi::c_void,
    tmpbuf: *mut i32,
    rlbs: *mut RestorationLineBuffers,
) {
    let rsi: *const RestorationInfo =
        &*((*cm).rst_info).as_ptr().offset(plane as isize) as *const RestorationInfo;
    let hnum_rest_units: i32 = (*rsi).horz_units;
    let vnum_rest_units: i32 = (*rsi).vert_units;
    let unit_size: i32 = (*rsi).restoration_unit_size;
    let is_uv: i32 = (plane > 0) as i32;
    let ss_y: i32 = (is_uv != 0 && (*(*cm).seq_params).subsampling_y != 0) as i32;
    let ext_size: i32 = unit_size * 3 / 2;
    let mut plane_w: i32 = 0;
    let mut plane_h: i32 = 0;
    av1_get_upsampled_plane_size(
        cm as *const AV1_COMMON,
        is_uv,
        &raw mut plane_w,
        &raw mut plane_h,
    );
    let mut y0: i32 = 0;
    let mut i: i32 = 0;
    while y0 < plane_h {
        let remaining_h: i32 = plane_h - y0;
        let h: i32 = if remaining_h < ext_size {
            remaining_h
        } else {
            unit_size
        };
        let mut limits: RestorationTileLimits = RestorationTileLimits {
            h_start: 0,
            h_end: 0,
            v_start: 0,
            v_end: 0,
        };
        limits.v_start = y0;
        limits.v_end = y0 + h;
        if cfg!(debug_assertions) as i32 != 0 && !(limits.v_end <= plane_h) {
            crate::platform::ferrisma_assert_fail(
                b"limits.v_end <= plane_h\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/common/restoration.c\0" as *const u8 as *const core::ffi::c_char,
                1167 as u32,
                (::core::mem::transmute::<[u8; 27], [core::ffi::c_char; 27]>(
                    *b"foreach_rest_unit_in_plane\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        let voffset: i32 = RESTORATION_UNIT_OFFSET >> ss_y;
        limits.v_start = if 0 > limits.v_start - voffset {
            0
        } else {
            limits.v_start - voffset
        };
        if limits.v_end < plane_h {
            limits.v_end -= voffset;
        }
        av1_foreach_rest_unit_in_row(
            &raw mut limits,
            plane_w,
            on_rest_unit,
            i,
            unit_size,
            hnum_rest_units,
            vnum_rest_units,
            plane,
            priv_0,
            tmpbuf,
            rlbs,
            Some(av1_lr_sync_read_dummy),
            Some(av1_lr_sync_write_dummy),
            0 as *mut AV1LrSyncData,
            (*cm).error,
        );
        y0 += h;
        i += 1;
    }
}
unsafe extern "C-unwind" fn foreach_rest_unit_in_planes(
    lr_ctxt: *mut AV1LrStruct,
    cm: *mut AV1_COMMON,
    num_planes: i32,
) {
    let ctxt: *mut FilterFrameCtxt = ((*lr_ctxt).ctxt).as_mut_ptr();
    let mut plane: i32 = 0;
    while plane < num_planes {
        if !((*cm).rst_info[plane as usize].frame_restoration_type as u32
            == RESTORE_NONE as i32 as u32)
        {
            foreach_rest_unit_in_plane(
                cm,
                plane,
                (*lr_ctxt).on_rest_unit,
                &raw mut *ctxt.offset(plane as isize) as *mut FilterFrameCtxt
                    as *mut core::ffi::c_void,
                (*cm).rst_tmpbuf,
                (*cm).rlbs,
            );
        }
        plane += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_loop_restoration_filter_frame"
)]
pub unsafe extern "C-unwind" fn av1_loop_restoration_filter_frame(
    frame: *mut YV12_BUFFER_CONFIG,
    cm: *mut AV1_COMMON,
    optimized_lr: i32,
    lr_ctxt: *mut core::ffi::c_void,
) {
    if cfg!(debug_assertions) as i32 != 0 && (*cm).features.all_lossless {
        crate::platform::ferrisma_assert_fail(
            b"!cm->features.all_lossless\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/restoration.c\0" as *const u8 as *const core::ffi::c_char,
            1200 as u32,
            (::core::mem::transmute::<[u8; 34], [core::ffi::c_char; 34]>(
                *b"av1_loop_restoration_filter_frame\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let num_planes: i32 = av1_num_planes(cm) as i32;
    let loop_rest_ctxt: *mut AV1LrStruct = lr_ctxt as *mut AV1LrStruct;
    av1_loop_restoration_filter_frame_init(loop_rest_ctxt, frame, cm, optimized_lr, num_planes);
    foreach_rest_unit_in_planes(loop_rest_ctxt, cm, num_planes);
    loop_restoration_copy_planes(loop_rest_ctxt, cm, num_planes);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_foreach_rest_unit_in_row"
)]
pub unsafe extern "C-unwind" fn av1_foreach_rest_unit_in_row(
    limits: *mut RestorationTileLimits,
    plane_w: i32,
    on_rest_unit: rest_unit_visitor_t,
    row_number: i32,
    unit_size: i32,
    hnum_rest_units: i32,
    vnum_rest_units: i32,
    plane: i32,
    priv_0: *mut core::ffi::c_void,
    tmpbuf: *mut i32,
    rlbs: *mut RestorationLineBuffers,
    on_sync_read: sync_read_fn_t,
    on_sync_write: sync_write_fn_t,
    lr_sync: *mut AV1LrSyncData,
    error_info: *mut aom_internal_error_info,
) {
    let ext_size: i32 = unit_size * 3 / 2;
    let mut x0: i32 = 0;
    let mut j: i32 = 0;
    while x0 < plane_w {
        let remaining_w: i32 = plane_w - x0;
        let w: i32 = if remaining_w < ext_size {
            remaining_w
        } else {
            unit_size
        };
        (*limits).h_start = x0;
        (*limits).h_end = x0 + w;
        if cfg!(debug_assertions) as i32 != 0 && !((*limits).h_end <= plane_w) {
            crate::platform::ferrisma_assert_fail(
                b"limits->h_end <= plane_w\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/common/restoration.c\0" as *const u8 as *const core::ffi::c_char,
                1228 as u32,
                (::core::mem::transmute::<[u8; 29], [core::ffi::c_char; 29]>(
                    *b"av1_foreach_rest_unit_in_row\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        let unit_idx: i32 = row_number * hnum_rest_units + j;
        on_sync_read.expect("non-null function pointer")(
            lr_sync as *mut core::ffi::c_void,
            row_number,
            j,
            plane,
        );
        if (row_number + 1) < vnum_rest_units {
            on_sync_read.expect("non-null function pointer")(
                lr_sync as *mut core::ffi::c_void,
                row_number + 2,
                j,
                plane,
            );
        }
        if !lr_sync.is_null() && (*lr_sync).num_workers > 1 {
            crate::platform::sync_op(crate::platform::SyncOp::MutexLock((*lr_sync).job_mutex));
            let lr_mt_exit: bool = (*lr_sync).lr_mt_exit;
            crate::platform::sync_op(crate::platform::SyncOp::MutexUnlock((*lr_sync).job_mutex));
            if lr_mt_exit {
                return;
            }
        }
        on_rest_unit.expect("non-null function pointer")(
            limits, unit_idx, priv_0, tmpbuf, rlbs, error_info,
        );
        on_sync_write.expect("non-null function pointer")(
            lr_sync as *mut core::ffi::c_void,
            row_number,
            j,
            hnum_rest_units,
            plane,
        );
        x0 += w;
        j += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_lr_sync_read_dummy"
)]
pub extern "C-unwind" fn av1_lr_sync_read_dummy(
    lr_sync: *mut core::ffi::c_void,
    r: i32,
    c: i32,
    plane: i32,
) {
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_lr_sync_write_dummy"
)]
pub extern "C-unwind" fn av1_lr_sync_write_dummy(
    lr_sync: *mut core::ffi::c_void,
    r: i32,
    c: i32,
    sb_cols: i32,
    plane: i32,
) {
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_loop_restoration_corners_in_sb"
)]
pub unsafe extern "C-unwind" fn av1_loop_restoration_corners_in_sb(
    cm: *const AV1Common,
    plane: i32,
    mi_row: i32,
    mi_col: i32,
    bsize: BLOCK_SIZE,
    rcol0: *mut i32,
    rcol1: *mut i32,
    rrow0: *mut i32,
    rrow1: *mut i32,
) -> i32 {
    if cfg!(debug_assertions) as i32 != 0
        && !(!rcol0.is_null() && !rcol1.is_null() && !rrow0.is_null() && !rrow1.is_null())
    {
        crate::platform::ferrisma_assert_fail(
            b"rcol0 && rcol1 && rrow0 && rrow1\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/restoration.c\0" as *const u8 as *const core::ffi::c_char,
            1281 as u32,
            (::core::mem::transmute::<[u8; 35], [core::ffi::c_char; 35]>(
                *b"av1_loop_restoration_corners_in_sb\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if bsize as i32 != (*(*cm).seq_params).sb_size as i32 {
        return 0;
    }
    if cfg!(debug_assertions) as i32 != 0 && (*cm).features.all_lossless {
        crate::platform::ferrisma_assert_fail(
            b"!cm->features.all_lossless\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/restoration.c\0" as *const u8 as *const core::ffi::c_char,
            1285 as u32,
            (::core::mem::transmute::<[u8; 35], [core::ffi::c_char; 35]>(
                *b"av1_loop_restoration_corners_in_sb\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let is_uv: i32 = (plane > 0) as i32;
    let mi_row0: i32 = mi_row;
    let mi_col0: i32 = mi_col;
    let mi_row1: i32 = mi_row0 + mi_size_high[bsize as usize] as i32;
    let mi_col1: i32 = mi_col0 + mi_size_wide[bsize as usize] as i32;
    let rsi: *const RestorationInfo =
        &*((*cm).rst_info).as_ptr().offset(plane as isize) as *const RestorationInfo;
    let size: i32 = (*rsi).restoration_unit_size;
    let horz_units: i32 = (*rsi).horz_units;
    let vert_units: i32 = (*rsi).vert_units;
    let ss_x: i32 = (is_uv != 0 && (*(*cm).seq_params).subsampling_x != 0) as i32;
    let ss_y: i32 = (is_uv != 0 && (*(*cm).seq_params).subsampling_y != 0) as i32;
    let mi_size_x: i32 = MI_SIZE >> ss_x;
    let mi_size_y: i32 = MI_SIZE >> ss_y;
    let mi_to_num_x: i32 = if av1_superres_scaled(cm as *const AV1_COMMON) != 0 {
        mi_size_x * (*cm).superres_scale_denominator as i32
    } else {
        mi_size_x
    };
    let mi_to_num_y: i32 = mi_size_y;
    let denom_x: i32 = if av1_superres_scaled(cm as *const AV1_COMMON) != 0 {
        size * SCALE_NUMERATOR
    } else {
        size
    };
    let denom_y: i32 = size;
    let rnd_x: i32 = denom_x - 1;
    let rnd_y: i32 = denom_y - 1;
    *rcol0 = (mi_col0 * mi_to_num_x + rnd_x) / denom_x;
    *rrow0 = (mi_row0 * mi_to_num_y + rnd_y) / denom_y;
    *rcol1 = if (mi_col1 * mi_to_num_x + rnd_x) / denom_x < horz_units {
        (mi_col1 * mi_to_num_x + rnd_x) / denom_x
    } else {
        horz_units
    };
    *rrow1 = if (mi_row1 * mi_to_num_y + rnd_y) / denom_y < vert_units {
        (mi_row1 * mi_to_num_y + rnd_y) / denom_y
    } else {
        vert_units
    };
    return (*rcol0 < *rcol1 && *rrow0 < *rrow1) as i32;
}
unsafe extern "C-unwind" fn extend_lines(
    mut buf: *mut u8,
    width: i32,
    height: i32,
    stride: i32,
    extend: i32,
    use_highbitdepth: i32,
) {
    let mut i: i32 = 0;
    while i < height {
        if use_highbitdepth != 0 {
            let buf16: *mut u16 = buf as *mut u16;
            aom_memset16(
                buf16.offset(-(extend as isize)) as *mut core::ffi::c_void,
                *buf16.offset(0) as i32,
                extend as usize,
            );
            aom_memset16(
                buf16.offset(width as isize) as *mut core::ffi::c_void,
                *buf16.offset((width - 1) as isize) as i32,
                extend as usize,
            );
        } else {
            memset(
                buf.offset(-(extend as isize)) as *mut core::ffi::c_void,
                *buf.offset(0) as i32,
                extend as usize,
            );
            memset(
                buf.offset(width as isize) as *mut core::ffi::c_void,
                *buf.offset((width - 1) as isize) as i32,
                extend as usize,
            );
        }
        buf = buf.offset(stride as isize);
        i += 1;
    }
}
unsafe extern "C-unwind" fn save_deblock_boundary_lines(
    frame: *const YV12_BUFFER_CONFIG,
    cm: *const AV1_COMMON,
    plane: i32,
    row: i32,
    stripe: i32,
    use_highbd: i32,
    is_above: i32,
    boundaries: *mut RestorationStripeBoundaries,
) {
    let is_uv: i32 = (plane > 0) as i32;
    let src_buf: *const u8 = if use_highbd != 0 {
        (((*frame).c2rust_unnamed_4.buffers[plane as usize] as usize) << 1) as *mut u16 as *mut u8
    } else {
        (*frame).c2rust_unnamed_4.buffers[plane as usize]
    };
    let src_stride: i32 = (*frame).c2rust_unnamed_3.strides[is_uv as usize] << use_highbd;
    let src_rows: *const u8 = src_buf.offset((row as isize * src_stride as isize) as isize);
    let bdry_buf: *mut u8 = if is_above != 0 {
        (*boundaries).stripe_boundary_above
    } else {
        (*boundaries).stripe_boundary_below
    };
    let bdry_start: *mut u8 = bdry_buf.offset((RESTORATION_EXTRA_HORZ << use_highbd) as isize);
    let bdry_stride: i32 = (*boundaries).stripe_boundary_stride << use_highbd;
    let bdry_rows: *mut u8 =
        bdry_start.offset((RESTORATION_CTX_VERT * stripe * bdry_stride) as isize);
    let lines_to_save: i32 = if 2 < (*frame).c2rust_unnamed_2.crop_heights[is_uv as usize] - row {
        2
    } else {
        (*frame).c2rust_unnamed_2.crop_heights[is_uv as usize] - row
    };
    if cfg!(debug_assertions) as i32 != 0 && !(lines_to_save == 1 || lines_to_save == 2) {
        crate::platform::ferrisma_assert_fail(
            b"lines_to_save == 1 || lines_to_save == 2\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/restoration.c\0" as *const u8 as *const core::ffi::c_char,
            1377 as u32,
            (::core::mem::transmute::<[u8; 28], [core::ffi::c_char; 28]>(
                *b"save_deblock_boundary_lines\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let mut upscaled_width: i32 = 0;
    let mut line_bytes: i32 = 0;
    if av1_superres_scaled(cm) != 0 {
        let ss_x: i32 = (is_uv != 0 && (*(*cm).seq_params).subsampling_x != 0) as i32;
        upscaled_width = (*cm).superres_upscaled_width + ss_x >> ss_x;
        line_bytes = upscaled_width << use_highbd;
        if use_highbd != 0 {
            av1_upscale_normative_rows(
                cm,
                (src_rows as usize >> 1) as *mut u8,
                (*frame).c2rust_unnamed_3.strides[is_uv as usize],
                (bdry_rows as usize >> 1) as *mut u8,
                (*boundaries).stripe_boundary_stride,
                plane,
                lines_to_save,
            );
        } else {
            av1_upscale_normative_rows(
                cm,
                src_rows,
                (*frame).c2rust_unnamed_3.strides[is_uv as usize],
                bdry_rows,
                (*boundaries).stripe_boundary_stride,
                plane,
                lines_to_save,
            );
        }
    } else {
        upscaled_width = (*frame).c2rust_unnamed_1.crop_widths[is_uv as usize];
        line_bytes = upscaled_width << use_highbd;
        let mut i: i32 = 0;
        while i < lines_to_save {
            memcpy(
                bdry_rows.offset((i * bdry_stride) as isize) as *mut core::ffi::c_void,
                src_rows.offset((i * src_stride) as isize) as *const core::ffi::c_void,
                line_bytes as usize,
            );
            i += 1;
        }
    }
    if lines_to_save == 1 {
        memcpy(
            bdry_rows.offset(bdry_stride as isize) as *mut core::ffi::c_void,
            bdry_rows as *const core::ffi::c_void,
            line_bytes as usize,
        );
    }
    extend_lines(
        bdry_rows,
        upscaled_width,
        RESTORATION_CTX_VERT,
        bdry_stride,
        RESTORATION_EXTRA_HORZ,
        use_highbd,
    );
}
unsafe extern "C-unwind" fn save_cdef_boundary_lines(
    frame: *const YV12_BUFFER_CONFIG,
    cm: *const AV1_COMMON,
    plane: i32,
    row: i32,
    stripe: i32,
    use_highbd: i32,
    is_above: i32,
    boundaries: *mut RestorationStripeBoundaries,
) {
    let is_uv: i32 = (plane > 0) as i32;
    let src_buf: *const u8 = if use_highbd != 0 {
        (((*frame).c2rust_unnamed_4.buffers[plane as usize] as usize) << 1) as *mut u16 as *mut u8
    } else {
        (*frame).c2rust_unnamed_4.buffers[plane as usize]
    };
    let src_stride: i32 = (*frame).c2rust_unnamed_3.strides[is_uv as usize] << use_highbd;
    let src_rows: *const u8 = src_buf.offset((row as isize * src_stride as isize) as isize);
    let bdry_buf: *mut u8 = if is_above != 0 {
        (*boundaries).stripe_boundary_above
    } else {
        (*boundaries).stripe_boundary_below
    };
    let bdry_start: *mut u8 = bdry_buf.offset((RESTORATION_EXTRA_HORZ << use_highbd) as isize);
    let bdry_stride: i32 = (*boundaries).stripe_boundary_stride << use_highbd;
    let bdry_rows: *mut u8 =
        bdry_start.offset((RESTORATION_CTX_VERT * stripe * bdry_stride) as isize);
    let src_width: i32 = (*frame).c2rust_unnamed_1.crop_widths[is_uv as usize];
    let ss_x: i32 = (is_uv != 0 && (*(*cm).seq_params).subsampling_x != 0) as i32;
    let upscaled_width: i32 = if av1_superres_scaled(cm) != 0 {
        (*cm).superres_upscaled_width + ss_x >> ss_x
    } else {
        src_width
    };
    let line_bytes: i32 = upscaled_width << use_highbd;
    let mut i: i32 = 0;
    while i < RESTORATION_CTX_VERT {
        memcpy(
            bdry_rows.offset((i * bdry_stride) as isize) as *mut core::ffi::c_void,
            src_rows as *const core::ffi::c_void,
            line_bytes as usize,
        );
        i += 1;
    }
    extend_lines(
        bdry_rows,
        upscaled_width,
        RESTORATION_CTX_VERT,
        bdry_stride,
        RESTORATION_EXTRA_HORZ,
        use_highbd,
    );
}
unsafe extern "C-unwind" fn save_boundary_lines(
    frame: *const YV12_BUFFER_CONFIG,
    use_highbd: i32,
    plane: i32,
    cm: *mut AV1_COMMON,
    after_cdef: i32,
) {
    let is_uv: i32 = (plane > 0) as i32;
    let ss_y: i32 = (is_uv != 0 && (*(*cm).seq_params).subsampling_y != 0) as i32;
    let stripe_height: i32 = RESTORATION_PROC_UNIT_SIZE >> ss_y;
    let stripe_off: i32 = RESTORATION_UNIT_OFFSET >> ss_y;
    let mut plane_w: i32 = 0;
    let mut plane_h: i32 = 0;
    av1_get_upsampled_plane_size(cm, is_uv, &raw mut plane_w, &raw mut plane_h);
    let boundaries: *mut RestorationStripeBoundaries =
        &raw mut (*((*cm).rst_info).as_mut_ptr().offset(plane as isize)).boundaries;
    let plane_height: i32 = (*cm).height + (1 << ss_y >> 1) >> ss_y;
    let mut stripe_idx: i32 = 0;
    stripe_idx = 0;
    loop {
        let rel_y0: i32 = if 0 > stripe_idx * stripe_height - stripe_off {
            0
        } else {
            stripe_idx * stripe_height - stripe_off
        };
        let y0: i32 = rel_y0;
        if y0 >= plane_h {
            break;
        }
        let rel_y1: i32 = (stripe_idx + 1) * stripe_height - stripe_off;
        let y1: i32 = if rel_y1 < plane_h { rel_y1 } else { plane_h };
        let use_deblock_above: i32 = (stripe_idx > 0) as i32;
        let use_deblock_below: i32 = (y1 < plane_height) as i32;
        if after_cdef == 0 {
            if use_deblock_above != 0 {
                save_deblock_boundary_lines(
                    frame,
                    cm,
                    plane,
                    y0 - RESTORATION_CTX_VERT,
                    stripe_idx,
                    use_highbd,
                    1,
                    boundaries,
                );
            }
            if use_deblock_below != 0 {
                save_deblock_boundary_lines(
                    frame, cm, plane, y1, stripe_idx, use_highbd, 0, boundaries,
                );
            }
        } else {
            if use_deblock_above == 0 {
                save_cdef_boundary_lines(
                    frame, cm, plane, y0, stripe_idx, use_highbd, 1, boundaries,
                );
            }
            if use_deblock_below == 0 {
                save_cdef_boundary_lines(
                    frame,
                    cm,
                    plane,
                    y1 - 1,
                    stripe_idx,
                    use_highbd,
                    0,
                    boundaries,
                );
            }
        }
        stripe_idx += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_loop_restoration_save_boundary_lines"
)]
pub unsafe extern "C-unwind" fn av1_loop_restoration_save_boundary_lines(
    frame: *const YV12_BUFFER_CONFIG,
    cm: *mut AV1_COMMON,
    after_cdef: i32,
) {
    let num_planes: i32 = av1_num_planes(cm) as i32;
    let use_highbd: i32 = (*(*cm).seq_params).use_highbitdepth as i32;
    let mut p: i32 = 0;
    while p < num_planes {
        save_boundary_lines(frame, use_highbd, p, cm, after_cdef);
        p += 1;
    }
}

#[inline]
pub(crate) unsafe extern "C-unwind" fn set_default_sgrproj(sgrproj_info: *mut SgrprojInfo) {
    (*sgrproj_info).xqd[0] = (SGRPROJ_PRJ_MIN0 + SGRPROJ_PRJ_MAX0) / 2;
    (*sgrproj_info).xqd[1] = (SGRPROJ_PRJ_MIN1 + SGRPROJ_PRJ_MAX1) / 2;
}

#[inline]
pub(crate) unsafe extern "C-unwind" fn set_default_wiener(wiener_info: *mut WienerInfo) {
    (*wiener_info).hfilter[0] = WIENER_FILT_TAP0_MIDV as i16;
    (*wiener_info).vfilter[0] = (*wiener_info).hfilter[0];
    (*wiener_info).hfilter[1] = WIENER_FILT_TAP1_MIDV as i16;
    (*wiener_info).vfilter[1] = (*wiener_info).hfilter[1];
    (*wiener_info).hfilter[2] = WIENER_FILT_TAP2_MIDV as i16;
    (*wiener_info).vfilter[2] = (*wiener_info).hfilter[2];
    (*wiener_info).hfilter[WIENER_HALFWIN as usize] =
        (-2 * (WIENER_FILT_TAP2_MIDV + WIENER_FILT_TAP1_MIDV + WIENER_FILT_TAP0_MIDV)) as i16;
    (*wiener_info).vfilter[WIENER_HALFWIN as usize] =
        (*wiener_info).hfilter[WIENER_HALFWIN as usize];
    (*wiener_info).hfilter[4] = WIENER_FILT_TAP2_MIDV as i16;
    (*wiener_info).vfilter[4] = (*wiener_info).hfilter[4];
    (*wiener_info).hfilter[5] = WIENER_FILT_TAP1_MIDV as i16;
    (*wiener_info).vfilter[5] = (*wiener_info).hfilter[5];
    (*wiener_info).hfilter[6] = WIENER_FILT_TAP0_MIDV as i16;
    (*wiener_info).vfilter[6] = (*wiener_info).hfilter[6];
}
