/*
 * Copyright (c) 2019, Alliance for Open Media. All rights reserved.
 *
 * This source code is subject to the terms of the BSD 2 Clause License and
 * the Alliance for Open Media Patent License 1.0. If the BSD 2 Clause License
 * was not distributed with this source code in the LICENSE file, you can
 * obtain it at www.aomedia.org/license/software. If the Alliance for Open
 * Media Patent License 1.0 was not distributed with this source code in the
 * PATENTS file, you can obtain it at www.aomedia.org/license/patent.
 */

// Ported from upstream/aom/av1/encoder/cnn.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::aom_mem::aom_mem::{aom_free, aom_malloc};
use crate::aom_util::aom_thread::aom_get_worker_interface;
use crate::av1::common::av1_rtcd::av1_cnn_convolve_no_maxpool_padding_valid;
use crate::av1::encoder::types::*;
use crate::types::*;
use libc::{memcpy, memset};

#[derive(Copy, Clone)]
#[repr(C)]
pub struct TENSOR {
    pub allocsize: i32,
    pub channels: i32,
    pub width: i32,
    pub height: i32,
    pub stride: i32,
    pub buf: [*mut f32; 256],
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct CONVOLVE_OPS {
    pub input: *mut *const f32,
    pub in_width: i32,
    pub in_height: i32,
    pub in_stride: i32,
    pub layer_config: *const CNN_LAYER_CONFIG,
    pub output: *mut *mut f32,
    pub out_stride: i32,
    pub start_idx: i32,
    pub th_step: i32,
}
#[inline]
extern "C-unwind" fn softsign(x: f32) -> f32 {
    return x / (fabsf(x) + 1.0f32);
}
#[inline]
extern "C-unwind" fn relu(x: f32) -> f32 {
    return if x < 0 as f32 { 0 as f32 } else { x };
}
unsafe extern "C-unwind" fn init_tensor(tensor: *mut TENSOR) {
    memset(
        tensor as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<TENSOR>() as usize,
    );
}
unsafe extern "C-unwind" fn free_tensor(tensor: *mut TENSOR) {
    if (*tensor).allocsize != 0 {
        aom_free((*tensor).buf[0] as *mut core::ffi::c_void);
        (*tensor).buf[0] = 0 as *mut f32;
        (*tensor).allocsize = 0;
    }
}
unsafe extern "C-unwind" fn realloc_tensor(
    tensor: *mut TENSOR,
    channels: i32,
    width: i32,
    height: i32,
) -> bool {
    let newallocsize: i32 = channels * width * height;
    if (*tensor).allocsize < newallocsize {
        free_tensor(tensor);
        (*tensor).buf[0] = aom_malloc(
            (::core::mem::size_of::<f32>() as usize).wrapping_mul(newallocsize as usize),
        ) as *mut f32;
        if ((*tensor).buf[0]).is_null() {
            return 0 != 0;
        }
        (*tensor).allocsize = newallocsize;
    }
    (*tensor).width = width;
    (*tensor).height = height;
    (*tensor).stride = width;
    (*tensor).channels = channels;
    let mut c: i32 = 1;
    while c < channels {
        (*tensor).buf[c as usize] = &raw mut *(*((*tensor).buf).as_mut_ptr().offset(0))
            .offset((c * width * height) as isize) as *mut f32;
        c += 1;
    }
    return 1 != 0;
}
unsafe extern "C-unwind" fn copy_tensor(
    src: *const TENSOR,
    copy_channels: i32,
    dst_offset: i32,
    dst: *mut TENSOR,
) {
    if cfg!(debug_assertions) as i32 != 0 && !((*src).width == (*dst).width) {
        crate::platform::ferrisma_assert_fail(
            b"src->width == dst->width\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/cnn.c\0" as *const u8 as *const core::ffi::c_char,
            76 as u32,
            (::core::mem::transmute::<[u8; 12], [core::ffi::c_char; 12]>(*b"copy_tensor\0"))
                .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !((*src).height == (*dst).height) {
        crate::platform::ferrisma_assert_fail(
            b"src->height == dst->height\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/cnn.c\0" as *const u8 as *const core::ffi::c_char,
            77 as u32,
            (::core::mem::transmute::<[u8; 12], [core::ffi::c_char; 12]>(*b"copy_tensor\0"))
                .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(copy_channels <= (*src).channels) {
        crate::platform::ferrisma_assert_fail(
            b"copy_channels <= src->channels\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/cnn.c\0" as *const u8 as *const core::ffi::c_char,
            78 as u32,
            (::core::mem::transmute::<[u8; 12], [core::ffi::c_char; 12]>(*b"copy_tensor\0"))
                .as_ptr(),
        );
    } else {
    };
    if (*src).stride == (*dst).width && (*dst).stride == (*dst).width {
        let mut c: i32 = 0;
        while c < copy_channels {
            memcpy(
                (*dst).buf[(dst_offset + c) as usize] as *mut core::ffi::c_void,
                (*src).buf[c as usize] as *const core::ffi::c_void,
                (::core::mem::size_of::<f32>() as usize)
                    .wrapping_mul((*src).width as usize)
                    .wrapping_mul((*src).height as usize),
            );
            c += 1;
        }
    } else {
        let mut c_0: i32 = 0;
        while c_0 < copy_channels {
            let mut r: i32 = 0;
            while r < (*dst).height {
                memcpy(
                    &raw mut *(*((*dst).buf)
                        .as_mut_ptr()
                        .offset((dst_offset + c_0) as isize))
                    .offset((r * (*dst).stride) as isize) as *mut f32
                        as *mut core::ffi::c_void,
                    &raw mut *(*((*src).buf).as_ptr().offset(c_0 as isize))
                        .offset((r * (*src).stride) as isize) as *mut f32
                        as *const core::ffi::c_void,
                    ((*dst).width as usize).wrapping_mul(::core::mem::size_of::<f32>() as usize),
                );
                r += 1;
            }
            c_0 += 1;
        }
    };
}
unsafe extern "C-unwind" fn assign_tensor(
    tensor: *mut TENSOR,
    buf: *mut *mut f32,
    channels: i32,
    width: i32,
    height: i32,
    stride: i32,
) {
    (*tensor).allocsize = 0;
    (*tensor).channels = channels;
    (*tensor).width = width;
    (*tensor).height = height;
    (*tensor).stride = stride;
    if !buf.is_null() {
        let mut c: i32 = 0;
        while c < channels {
            (*tensor).buf[c as usize] = *buf.offset(c as isize);
            c += 1;
        }
    } else {
        let mut c_0: i32 = 0;
        while c_0 < channels {
            (*tensor).buf[c_0 as usize] = 0 as *mut f32;
            c_0 += 1;
        }
    };
}
unsafe extern "C-unwind" fn swap_tensor(t1: *mut TENSOR, t2: *mut TENSOR) {
    let t: TENSOR = *t1;
    *t1 = *t2;
    *t2 = t;
}
unsafe extern "C-unwind" fn concat_tensor(src: *const TENSOR, dst: *mut TENSOR) -> bool {
    if cfg!(debug_assertions) as i32 != 0 && !((*src).width == (*dst).width) {
        crate::platform::ferrisma_assert_fail(
            b"src->width == dst->width\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/cnn.c\0" as *const u8 as *const core::ffi::c_char,
            118 as u32,
            (::core::mem::transmute::<[u8; 14], [core::ffi::c_char; 14]>(*b"concat_tensor\0"))
                .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !((*src).height == (*dst).height) {
        crate::platform::ferrisma_assert_fail(
            b"src->height == dst->height\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/cnn.c\0" as *const u8 as *const core::ffi::c_char,
            119 as u32,
            (::core::mem::transmute::<[u8; 14], [core::ffi::c_char; 14]>(*b"concat_tensor\0"))
                .as_ptr(),
        );
    } else {
    };
    let dst_channels: i32 = (*dst).channels;
    let channels: i32 = (*dst).channels + (*src).channels;
    let newallocsize: i32 = channels * (*dst).width * (*dst).height;
    if (*dst).allocsize < newallocsize {
        let mut t: TENSOR = TENSOR {
            allocsize: 0,
            channels: 0,
            width: 0,
            height: 0,
            stride: 0,
            buf: [0 as *mut f32; 256],
        };
        init_tensor(&raw mut t);
        if !realloc_tensor(&raw mut t, channels, (*dst).width, (*dst).height) {
            return 0 != 0;
        }
        copy_tensor(dst, (*dst).channels, 0, &raw mut t);
        swap_tensor(dst, &raw mut t);
        free_tensor(&raw mut t);
    }
    let mut c: i32 = 1;
    while c < channels {
        (*dst).buf[c as usize] = &raw mut *(*((*dst).buf).as_mut_ptr().offset(0))
            .offset((c * (*dst).width * (*dst).height) as isize)
            as *mut f32;
        c += 1;
    }
    copy_tensor(src, (*src).channels, dst_channels, dst);
    return 1 != 0;
}
unsafe extern "C-unwind" fn check_tensor_equal_dims(t1: *mut TENSOR, t2: *mut TENSOR) -> i32 {
    return ((*t1).width == (*t2).width && (*t1).height == (*t2).height) as i32;
}
unsafe extern "C-unwind" fn check_tensor_equal_size(t1: *mut TENSOR, t2: *mut TENSOR) -> i32 {
    return ((*t1).channels == (*t2).channels
        && (*t1).width == (*t2).width
        && (*t1).height == (*t2).height) as i32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_find_cnn_layer_output_size"
)]
pub unsafe extern "C-unwind" fn av1_find_cnn_layer_output_size(
    in_width: i32,
    in_height: i32,
    layer_config: *const CNN_LAYER_CONFIG,
    out_width: *mut i32,
    out_height: *mut i32,
) {
    if cfg!(debug_assertions) as i32 != 0 && !((*layer_config).skip_width > 0) {
        crate::platform::ferrisma_assert_fail(
            b"layer_config->skip_width > 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/cnn.c\0" as *const u8 as *const core::ffi::c_char,
            155 as u32,
            (::core::mem::transmute::<[u8; 31], [core::ffi::c_char; 31]>(
                *b"av1_find_cnn_layer_output_size\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !((*layer_config).skip_height > 0) {
        crate::platform::ferrisma_assert_fail(
            b"layer_config->skip_height > 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/cnn.c\0" as *const u8 as *const core::ffi::c_char,
            156 as u32,
            (::core::mem::transmute::<[u8; 31], [core::ffi::c_char; 31]>(
                *b"av1_find_cnn_layer_output_size\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if (*layer_config).deconvolve == 0 {
        match (*layer_config).pad as i32 {
            0 | 1 => {
                *out_width =
                    (in_width + (*layer_config).skip_width - 1) / (*layer_config).skip_width;
                *out_height =
                    (in_height + (*layer_config).skip_height - 1) / (*layer_config).skip_height;
            }
            2 => {
                *out_width = (in_width - (*layer_config).filter_width + (*layer_config).skip_width)
                    / (*layer_config).skip_width;
                *out_height = (in_height - (*layer_config).filter_height
                    + (*layer_config).skip_height)
                    / (*layer_config).skip_height;
            }
            _ => {
                if cfg!(debug_assertions) as i32 != 0 && !(0 != 0) {
                    crate::platform::ferrisma_assert_fail(
                        b"0 && \"Unknown padding type\"\0" as *const u8 as *const core::ffi::c_char,
                        b"upstream/aom/av1/encoder/cnn.c\0" as *const u8
                            as *const core::ffi::c_char,
                        174 as u32,
                        (::core::mem::transmute::<[u8; 31], [core::ffi::c_char; 31]>(
                            *b"av1_find_cnn_layer_output_size\0",
                        ))
                        .as_ptr(),
                    );
                } else {
                };
            }
        }
    } else {
        match (*layer_config).pad as i32 {
            0 | 1 => {
                *out_width = in_width * (*layer_config).skip_width;
                *out_height = in_height * (*layer_config).skip_height;
            }
            2 => {
                *out_width =
                    (in_width - 1) * (*layer_config).skip_width + (*layer_config).filter_width;
                *out_height =
                    (in_height - 1) * (*layer_config).skip_height + (*layer_config).filter_height;
            }
            _ => {
                if cfg!(debug_assertions) as i32 != 0 && !(0 != 0) {
                    crate::platform::ferrisma_assert_fail(
                        b"0 && \"Unknown padding type\"\0" as *const u8 as *const core::ffi::c_char,
                        b"upstream/aom/av1/encoder/cnn.c\0" as *const u8
                            as *const core::ffi::c_char,
                        189 as u32,
                        (::core::mem::transmute::<[u8; 31], [core::ffi::c_char; 31]>(
                            *b"av1_find_cnn_layer_output_size\0",
                        ))
                        .as_ptr(),
                    );
                } else {
                };
            }
        }
    };
}
unsafe extern "C-unwind" fn find_cnn_out_channels(
    layer_config: *const CNN_LAYER_CONFIG,
    channels_per_branch: *mut i32,
) {
    let branch: i32 = (*layer_config).branch;
    let branch_config: *const CNN_BRANCH_CONFIG = &(*layer_config).branch_config;
    let mut b: i32 = 0;
    while b < CNN_MAX_BRANCHES {
        if (*branch_config).input_to_branches & 1 << b != 0 && b != branch {
            if (*layer_config).branch_copy_type as i32 == BRANCH_INPUT as i32 {
                *channels_per_branch.offset(b as isize) = (*layer_config).in_channels;
            } else if (*layer_config).branch_copy_type as i32 == BRANCH_OUTPUT as i32 {
                *channels_per_branch.offset(b as isize) = (*layer_config).out_channels;
            } else if (*layer_config).branch_copy_type as i32 == BRANCH_COMBINED as i32 {
                *channels_per_branch.offset(b as isize) = (*layer_config).out_channels;
                let mut c: i32 = 0;
                while c < CNN_MAX_BRANCHES {
                    if (*branch_config).branches_to_combine & 1 << c != 0 && c != branch {
                        if cfg!(debug_assertions) as i32 != 0
                            && !(*channels_per_branch.offset(c as isize) > 0)
                        {
                            crate::platform::ferrisma_assert_fail(
                                b"channels_per_branch[c] > 0\0" as *const u8
                                    as *const core::ffi::c_char,
                                b"upstream/aom/av1/encoder/cnn.c\0" as *const u8
                                    as *const core::ffi::c_char,
                                208 as u32,
                                (::core::mem::transmute::<[u8; 22], [core::ffi::c_char; 22]>(
                                    *b"find_cnn_out_channels\0",
                                ))
                                .as_ptr(),
                            );
                        } else {
                        };
                        *channels_per_branch.offset(b as isize) +=
                            *channels_per_branch.offset(c as isize);
                    }
                    c += 1;
                }
            }
        }
        b += 1;
    }
    *channels_per_branch.offset(branch as isize) = (*layer_config).out_channels;
    let mut c_0: i32 = 0;
    while c_0 < CNN_MAX_BRANCHES {
        if (*branch_config).branches_to_combine & 1 << c_0 != 0 && c_0 != branch {
            if cfg!(debug_assertions) as i32 != 0
                && !(*channels_per_branch.offset(c_0 as isize) > 0)
            {
                crate::platform::ferrisma_assert_fail(
                    b"channels_per_branch[c] > 0\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/cnn.c\0" as *const u8 as *const core::ffi::c_char,
                    218 as u32,
                    (::core::mem::transmute::<[u8; 22], [core::ffi::c_char; 22]>(
                        *b"find_cnn_out_channels\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            *channels_per_branch.offset(branch as isize) +=
                *channels_per_branch.offset(c_0 as isize);
        }
        c_0 += 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn cnn_has_at_least_one_output(cnn_config: *const CNN_CONFIG) -> i32 {
    let num_layers: i32 = (*cnn_config).num_layers;
    let layer_configs: *const CNN_LAYER_CONFIG = ((*cnn_config).layer_config).as_ptr();
    let mut idx: i32 = 0;
    while idx < num_layers {
        if (*layer_configs.offset(idx as isize)).output_num != -1 {
            return 1;
        }
        idx += 1;
    }
    return 0;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_find_cnn_output_size"
)]
pub unsafe extern "C-unwind" fn av1_find_cnn_output_size(
    in_width: i32,
    in_height: i32,
    cnn_config: *const CNN_CONFIG,
    out_width: *mut i32,
    out_height: *mut i32,
    out_channels: *mut i32,
) {
    let mut channels_per_branch: [i32; 4] = [0; 4];
    let mut i_width: [i32; 4] = [0; 4];
    let mut i_height: [i32; 4] = [0; 4];
    i_width[0] = in_width + (*cnn_config).ext_width * 2;
    i_height[0] = in_height + (*cnn_config).ext_height * 2;
    if cfg!(debug_assertions) as i32 != 0 && cnn_has_at_least_one_output(cnn_config) == 0 {
        crate::platform::ferrisma_assert_fail(
            b"cnn_has_at_least_one_output(cnn_config)\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/cnn.c\0" as *const u8 as *const core::ffi::c_char,
            248 as u32,
            (::core::mem::transmute::<[u8; 25], [core::ffi::c_char; 25]>(
                *b"av1_find_cnn_output_size\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let mut i: i32 = 0;
    while i < (*cnn_config).num_layers {
        let layer_config: *const CNN_LAYER_CONFIG =
            &*((*cnn_config).layer_config).as_ptr().offset(i as isize) as *const CNN_LAYER_CONFIG;
        let branch_config: *const CNN_BRANCH_CONFIG = &(*layer_config).branch_config;
        let branch: i32 = (*layer_config).branch;
        let mut o_width: i32 = 0;
        let mut o_height: i32 = 0;
        if (*layer_config).branch_copy_type as i32 == BRANCH_INPUT as i32 {
            let mut b: i32 = 0;
            while b < CNN_MAX_BRANCHES {
                if (*branch_config).input_to_branches & 1 << b != 0 && b != branch {
                    if cfg!(debug_assertions) as i32 != 0
                        && !(i_width[branch as usize] > 0 && i_height[branch as usize] > 0)
                    {
                        crate::platform::ferrisma_assert_fail(
                            b"i_width[branch] > 0 && i_height[branch] > 0\0" as *const u8
                                as *const core::ffi::c_char,
                            b"upstream/aom/av1/encoder/cnn.c\0" as *const u8
                                as *const core::ffi::c_char,
                            260 as u32,
                            (::core::mem::transmute::<[u8; 25], [core::ffi::c_char; 25]>(
                                *b"av1_find_cnn_output_size\0",
                            ))
                            .as_ptr(),
                        );
                    } else {
                    };
                    i_width[b as usize] = i_width[branch as usize];
                    i_height[b as usize] = i_height[branch as usize];
                }
                b += 1;
            }
        }
        av1_find_cnn_layer_output_size(
            i_width[branch as usize],
            i_height[branch as usize],
            layer_config,
            &raw mut o_width,
            &raw mut o_height,
        );
        i_width[branch as usize] = o_width;
        i_height[branch as usize] = o_height;
        if (*layer_config).branch_copy_type as i32 == BRANCH_OUTPUT as i32 {
            let mut b_0: i32 = 0;
            while b_0 < CNN_MAX_BRANCHES {
                if (*branch_config).input_to_branches & 1 << b_0 != 0 && b_0 != branch {
                    i_width[b_0 as usize] = o_width;
                    i_height[b_0 as usize] = o_height;
                }
                b_0 += 1;
            }
        }
        find_cnn_out_channels(layer_config, channels_per_branch.as_mut_ptr());
        let output_num: i32 = (*layer_config).output_num;
        if output_num != -1 {
            *out_width.offset(output_num as isize) = o_width;
            *out_height.offset(output_num as isize) = o_height;
            *out_channels.offset(output_num as isize) =
                channels_per_branch[(*layer_config).branch as usize];
        }
        i += 1;
    }
}
#[inline]
extern "C-unwind" fn get_start_shift_convolve(width: i32, filt_width: i32, stride: i32) -> i32 {
    let mod_0: i32 = width % stride;
    let filt_off: i32 = (filt_width - 1) / 2;
    let dif: i32 = if mod_0 != 0 { mod_0 - 1 } else { stride - 1 };
    return if ((dif + filt_width % 2) / 2) < filt_off {
        (dif + filt_width % 2) / 2
    } else {
        filt_off
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_cnn_add_c")]
pub unsafe extern "C-unwind" fn av1_cnn_add_c(
    output: *mut *mut f32,
    channels: i32,
    width: i32,
    height: i32,
    stride: i32,
    add: *mut *const f32,
) {
    let mut c: i32 = 0;
    while c < channels {
        let mut i: i32 = 0;
        while i < height {
            let mut j: i32 = 0;
            while j < width {
                *(*output.offset(c as isize)).offset((i * stride + j) as isize) +=
                    *(*add.offset(c as isize)).offset((i * stride + j) as isize);
                j += 1;
            }
            i += 1;
        }
        c += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_cnn_activate_c")]
pub unsafe extern "C-unwind" fn av1_cnn_activate_c(
    output: *mut *mut f32,
    channels: i32,
    width: i32,
    height: i32,
    stride: i32,
    layer_activation: ACTIVATION,
) {
    if layer_activation as i32 == RELU as i32 {
        let mut c: i32 = 0;
        while c < channels {
            let mut i: i32 = 0;
            while i < height {
                let mut j: i32 = 0;
                while j < width {
                    *(*output.offset(c as isize)).offset((i * stride + j) as isize) =
                        relu(*(*output.offset(c as isize)).offset((i * stride + j) as isize));
                    j += 1;
                }
                i += 1;
            }
            c += 1;
        }
    } else if layer_activation as i32 == SOFTSIGN as i32 {
        let mut c_0: i32 = 0;
        while c_0 < channels {
            let mut i_0: i32 = 0;
            while i_0 < height {
                let mut j_0: i32 = 0;
                while j_0 < width {
                    *(*output.offset(c_0 as isize)).offset((i_0 * stride + j_0) as isize) =
                        softsign(
                            *(*output.offset(c_0 as isize)).offset((i_0 * stride + j_0) as isize),
                        );
                    j_0 += 1;
                }
                i_0 += 1;
            }
            c_0 += 1;
        }
    } else if layer_activation as i32 == SIGMOID as i32 {
        if cfg!(debug_assertions) as i32 != 0 && !(0 != 0) {
            crate::platform::ferrisma_assert_fail(
                b"0 && \"Sigmoid has not been supported in CNN.\"\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/cnn.c\0" as *const u8 as *const core::ffi::c_char,
                324 as u32,
                (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(
                    *b"av1_cnn_activate_c\0",
                ))
                .as_ptr(),
            );
        } else {
        };
    } else if layer_activation as i32 != NONE as i32 {
        if cfg!(debug_assertions) as i32 != 0 && !(0 != 0) {
            crate::platform::ferrisma_assert_fail(
                b"0 && \"Unknown activation type\"\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/cnn.c\0" as *const u8 as *const core::ffi::c_char,
                326 as u32,
                (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(
                    *b"av1_cnn_activate_c\0",
                ))
                .as_ptr(),
            );
        } else {
        };
    }
}
unsafe extern "C-unwind" fn copy_active_tensor_to_branches(
    layer_active_tensor: *const TENSOR,
    layer_config: *const CNN_LAYER_CONFIG,
    branch: i32,
    branch_output: *mut TENSOR,
) -> bool {
    let branch_config: *const CNN_BRANCH_CONFIG = &(*layer_config).branch_config;
    let mut b: i32 = 0;
    while b < CNN_MAX_BRANCHES {
        if (*branch_config).input_to_branches & 1 << b != 0 && b != branch {
            let copy_channels: i32 = if (*branch_config).channels_to_copy > 0 {
                (*branch_config).channels_to_copy
            } else {
                (*layer_active_tensor).channels
            };
            if !realloc_tensor(
                &raw mut *branch_output.offset(b as isize),
                copy_channels,
                (*layer_active_tensor).width,
                (*layer_active_tensor).height,
            ) {
                return 0 != 0;
            }
            copy_tensor(
                layer_active_tensor,
                copy_channels,
                0,
                &raw mut *branch_output.offset(b as isize),
            );
        }
        b += 1;
    }
    return 1 != 0;
}
unsafe extern "C-unwind" fn convolve_maxpool_padding_zero(
    input: *mut *const f32,
    in_width: i32,
    in_height: i32,
    in_stride: i32,
    layer_config: *const CNN_LAYER_CONFIG,
    output: *mut *mut f32,
    out_stride: i32,
    cstep: i32,
    filter_width_half: i32,
    filter_height_half: i32,
) {
    let mut i: i32 = 0;
    while i < (*layer_config).out_channels {
        let mut h: i32 = 0;
        let mut u: i32 = 0;
        while h < in_height {
            let mut w: i32 = 0;
            let mut v: i32 = 0;
            while w < in_width {
                let mut hh: i32 = h;
                while hh
                    < (if in_height < h + (*layer_config).skip_height {
                        in_height
                    } else {
                        h + (*layer_config).skip_height
                    })
                {
                    let mut ww: i32 = w;
                    while ww
                        < (if in_width < w + (*layer_config).skip_width {
                            in_width
                        } else {
                            w + (*layer_config).skip_width
                        })
                    {
                        let mut sum: f32 = *((*layer_config).bias).offset(i as isize);
                        let mut k: i32 = 0;
                        while k < (*layer_config).in_channels {
                            let mut off: i32 = k * (*layer_config).out_channels + i;
                            let mut l: i32 = 0;
                            while l < (*layer_config).filter_height {
                                let ii: i32 = hh + l - filter_height_half;
                                let mut m: i32 = 0;
                                while m < (*layer_config).filter_width {
                                    let jj: i32 = ww + m - filter_width_half;
                                    if !(ii < 0 || ii >= in_height || jj < 0 || jj >= in_width) {
                                        sum += *((*layer_config).weights).offset(off as isize)
                                            * *(*input.offset(k as isize))
                                                .offset((ii * in_stride + jj) as isize);
                                    }
                                    m += 1;
                                    off += cstep;
                                }
                                l += 1;
                            }
                            k += 1;
                        }
                        let a: f32 = sum;
                        if h == hh && w == ww {
                            *(*output.offset(i as isize)).offset((u * out_stride + v) as isize) = a;
                        } else {
                            *(*output.offset(i as isize)).offset((u * out_stride + v) as isize) =
                                if *(*output.offset(i as isize))
                                    .offset((u * out_stride + v) as isize)
                                    > a
                                {
                                    *(*output.offset(i as isize))
                                        .offset((u * out_stride + v) as isize)
                                } else {
                                    a
                                };
                        }
                        ww += 1;
                    }
                    hh += 1;
                }
                w += (*layer_config).skip_width;
                v += 1;
            }
            h += (*layer_config).skip_height;
            u += 1;
        }
        i += 1;
    }
}
unsafe extern "C-unwind" fn convolve_maxpool_padding_replicate(
    input: *mut *const f32,
    in_width: i32,
    in_height: i32,
    in_stride: i32,
    layer_config: *const CNN_LAYER_CONFIG,
    output: *mut *mut f32,
    out_stride: i32,
    cstep: i32,
    filter_width_half: i32,
    filter_height_half: i32,
) {
    let mut i: i32 = 0;
    while i < (*layer_config).out_channels {
        let mut h: i32 = 0;
        let mut u: i32 = 0;
        while h < in_height {
            let mut w: i32 = 0;
            let mut v: i32 = 0;
            while w < in_width {
                let mut hh: i32 = h;
                while hh
                    < (if in_height < h + (*layer_config).skip_height {
                        in_height
                    } else {
                        h + (*layer_config).skip_height
                    })
                {
                    let mut ww: i32 = w;
                    while ww
                        < (if in_width < w + (*layer_config).skip_width {
                            in_width
                        } else {
                            w + (*layer_config).skip_width
                        })
                    {
                        let mut sum: f32 = *((*layer_config).bias).offset(i as isize);
                        let mut k: i32 = 0;
                        while k < (*layer_config).in_channels {
                            let mut off: i32 = k * (*layer_config).out_channels + i;
                            let mut l: i32 = 0;
                            while l < (*layer_config).filter_height {
                                let ii: i32 = if hh + l - filter_height_half < 0 {
                                    0
                                } else if hh + l - filter_height_half >= in_height {
                                    in_height - 1
                                } else {
                                    hh + l - filter_height_half
                                };
                                let mut m: i32 = 0;
                                while m < (*layer_config).filter_width {
                                    let jj: i32 = if ww + m - filter_width_half < 0 {
                                        0
                                    } else if ww + m - filter_width_half >= in_width {
                                        in_width - 1
                                    } else {
                                        ww + m - filter_width_half
                                    };
                                    if cfg!(debug_assertions) as i32 != 0
                                        && !(ii >= 0 && ii < in_height && jj >= 0 && jj < in_width)
                                    {
                                        crate::platform::ferrisma_assert_fail(
                                            b"ii >= 0 && ii < in_height && jj >= 0 && jj < in_width\0"
                                                as *const u8 as *const core::ffi::c_char,
                                            b"upstream/aom/av1/encoder/cnn.c\0" as *const u8
                                                as *const core::ffi::c_char,
                                            419 as u32,
                                            (::core::mem::transmute::<
                                                [u8; 35],
                                                [core::ffi::c_char; 35],
                                            >(*b"convolve_maxpool_padding_replicate\0"))
                                                .as_ptr(),
                                        );
                                    } else {
                                    };
                                    sum += *((*layer_config).weights).offset(off as isize)
                                        * *(*input.offset(k as isize))
                                            .offset((ii * in_stride + jj) as isize);
                                    m += 1;
                                    off += cstep;
                                }
                                l += 1;
                            }
                            k += 1;
                        }
                        let a: f32 = sum;
                        if h == hh && w == ww {
                            *(*output.offset(i as isize)).offset((u * out_stride + v) as isize) = a;
                        } else {
                            *(*output.offset(i as isize)).offset((u * out_stride + v) as isize) =
                                if *(*output.offset(i as isize))
                                    .offset((u * out_stride + v) as isize)
                                    > a
                                {
                                    *(*output.offset(i as isize))
                                        .offset((u * out_stride + v) as isize)
                                } else {
                                    a
                                };
                        }
                        ww += 1;
                    }
                    hh += 1;
                }
                w += (*layer_config).skip_width;
                v += 1;
            }
            h += (*layer_config).skip_height;
            u += 1;
        }
        i += 1;
    }
}
unsafe extern "C-unwind" fn convolve_maxpool_padding_valid(
    input: *mut *const f32,
    in_width: i32,
    in_height: i32,
    in_stride: i32,
    layer_config: *const CNN_LAYER_CONFIG,
    output: *mut *mut f32,
    out_stride: i32,
    cstep: i32,
) {
    let mut i: i32 = 0;
    while i < (*layer_config).out_channels {
        let mut h: i32 = 0;
        let mut u: i32 = 0;
        while h < in_height - (*layer_config).filter_height + 1 {
            let mut w: i32 = 0;
            let mut v: i32 = 0;
            while w < in_width - (*layer_config).filter_width + 1 {
                let mut hh: i32 = h;
                while hh
                    < (if in_height < h + (*layer_config).skip_height {
                        in_height
                    } else {
                        h + (*layer_config).skip_height
                    })
                {
                    let mut ww: i32 = w;
                    while ww
                        < (if in_width < w + (*layer_config).skip_width {
                            in_width
                        } else {
                            w + (*layer_config).skip_width
                        })
                    {
                        let mut sum: f32 = *((*layer_config).bias).offset(i as isize);
                        let mut k: i32 = 0;
                        while k < (*layer_config).in_channels {
                            let mut off: i32 = k * (*layer_config).out_channels + i;
                            let mut l: i32 = 0;
                            while l < (*layer_config).filter_height {
                                let ii: i32 = hh + l;
                                let mut m: i32 = 0;
                                while m < (*layer_config).filter_width {
                                    let jj: i32 = ww + m;
                                    if cfg!(debug_assertions) as i32 != 0
                                        && !(ii >= 0 && ii < in_height && jj >= 0 && jj < in_width)
                                    {
                                        crate::platform::ferrisma_assert_fail(
                                            b"ii >= 0 && ii < in_height && jj >= 0 && jj < in_width\0"
                                                as *const u8 as *const core::ffi::c_char,
                                            b"upstream/aom/av1/encoder/cnn.c\0" as *const u8
                                                as *const core::ffi::c_char,
                                            461 as u32,
                                            (::core::mem::transmute::<
                                                [u8; 31],
                                                [core::ffi::c_char; 31],
                                            >(*b"convolve_maxpool_padding_valid\0"))
                                                .as_ptr(),
                                        );
                                    } else {
                                    };
                                    sum += *((*layer_config).weights).offset(off as isize)
                                        * *(*input.offset(k as isize))
                                            .offset((ii * in_stride + jj) as isize);
                                    m += 1;
                                    off += cstep;
                                }
                                l += 1;
                            }
                            k += 1;
                        }
                        let a: f32 = sum;
                        if h == hh && w == ww {
                            *(*output.offset(i as isize)).offset((u * out_stride + v) as isize) = a;
                        } else {
                            *(*output.offset(i as isize)).offset((u * out_stride + v) as isize) =
                                if *(*output.offset(i as isize))
                                    .offset((u * out_stride + v) as isize)
                                    > a
                                {
                                    *(*output.offset(i as isize))
                                        .offset((u * out_stride + v) as isize)
                                } else {
                                    a
                                };
                        }
                        ww += 1;
                    }
                    hh += 1;
                }
                w += (*layer_config).skip_width;
                v += 1;
            }
            h += (*layer_config).skip_height;
            u += 1;
        }
        i += 1;
    }
}
unsafe extern "C-unwind" fn convolve_element_wise(
    input: *mut *const f32,
    in_width: i32,
    in_height: i32,
    in_stride: i32,
    layer_config: *const CNN_LAYER_CONFIG,
    output: *mut *mut f32,
    out_stride: i32,
    start_idx: i32,
    step: i32,
) {
    let start_h: i32 = get_start_shift_convolve(
        in_height,
        (*layer_config).filter_height,
        (*layer_config).skip_height,
    ) as i32;
    let start_w: i32 = get_start_shift_convolve(
        in_width,
        (*layer_config).filter_width,
        (*layer_config).skip_width,
    ) as i32
        + start_idx * (*layer_config).skip_width;
    let out_w_step: i32 = if step > 1 { step } else { 1 };
    let in_w_step: i32 = (*layer_config).skip_width * out_w_step;
    let mut i: i32 = 0;
    while i < (*layer_config).out_channels {
        let mut h: i32 = start_h;
        let mut u: i32 = 0;
        while h < in_height {
            let in_h: i32 = h * in_stride;
            let out_h: i32 = u * out_stride + start_idx;
            let mut w: i32 = start_w;
            let mut out_index: i32 = out_h;
            while w < in_width {
                let mut sum: f32 = *((*layer_config).bias).offset(i as isize);
                let mut k: i32 = 0;
                while k < (*layer_config).in_channels {
                    sum += *((*layer_config).weights)
                        .offset((k * (*layer_config).out_channels + i) as isize)
                        * *(*input.offset(k as isize)).offset((in_h + w) as isize);
                    k += 1;
                }
                *(*output.offset(i as isize)).offset(out_index as isize) = sum;
                w += in_w_step;
                out_index += out_w_step;
            }
            h += (*layer_config).skip_height;
            u += 1;
        }
        i += 1;
    }
}
unsafe extern "C-unwind" fn convolve_no_maxpool_padding_zero(
    input: *mut *const f32,
    in_width: i32,
    in_height: i32,
    in_stride: i32,
    layer_config: *const CNN_LAYER_CONFIG,
    output: *mut *mut f32,
    out_stride: i32,
    start_idx: i32,
    cstep: i32,
    filter_width_half: i32,
    filter_height_half: i32,
    ii_shift: i32,
    jj_shift: i32,
    channel_step: i32,
) {
    let start_h: i32 = get_start_shift_convolve(
        in_height,
        (*layer_config).filter_height,
        (*layer_config).skip_height,
    ) as i32;
    let start_w: i32 = get_start_shift_convolve(
        in_width,
        (*layer_config).filter_width,
        (*layer_config).skip_width,
    ) as i32;
    let end_ii_shift: i32 = filter_height_half + 1;
    let end_jj_shift: i32 = filter_width_half + 1;
    let top_filter_margin: i32 = (*layer_config).filter_width * ii_shift;
    let right_filter_margin: i32 = end_jj_shift - in_width;
    let mut i: i32 = start_idx;
    while i < (*layer_config).out_channels {
        let mut h: i32 = start_h;
        let mut u: i32 = 0;
        while h < in_height {
            let out_h: i32 = u * out_stride;
            let top_cstep: i32 = (if 0 > top_filter_margin - h * (*layer_config).filter_width {
                0
            } else {
                top_filter_margin - h * (*layer_config).filter_width
            }) * cstep
                + i;
            let start_ii: i32 = if 0 > h - ii_shift { 0 } else { h - ii_shift };
            let end_ii: i32 = if in_height < h + end_ii_shift {
                in_height
            } else {
                h + end_ii_shift
            };
            let mut w: i32 = start_w;
            let mut out_index: i32 = out_h;
            while w < in_width {
                let left_cstep: i32 = (if 0 > jj_shift - w { 0 } else { jj_shift - w }) * cstep;
                let right_cstep: i32 = (if 0 > right_filter_margin + w {
                    0
                } else {
                    right_filter_margin + w
                }) * cstep;
                let start_jj: i32 = if 0 > w - jj_shift { 0 } else { w - jj_shift };
                let end_jj: i32 = if in_width < w + end_jj_shift {
                    in_width
                } else {
                    w + end_jj_shift
                };
                let mut sum: f32 = *((*layer_config).bias).offset(i as isize);
                let mut k: i32 = 0;
                while k < (*layer_config).in_channels {
                    let mut off: i32 = k * (*layer_config).out_channels + top_cstep;
                    let mut ii: i32 = start_ii;
                    while ii < end_ii {
                        off += left_cstep;
                        let mut jj: i32 = start_jj;
                        while jj < end_jj {
                            sum += *((*layer_config).weights).offset(off as isize)
                                * *(*input.offset(k as isize))
                                    .offset((ii * in_stride + jj) as isize);
                            jj += 1;
                            off += cstep;
                        }
                        off += right_cstep;
                        ii += 1;
                    }
                    k += 1;
                }
                *(*output.offset(i as isize)).offset(out_index as isize) = sum;
                w += (*layer_config).skip_width;
                out_index += 1;
            }
            h += (*layer_config).skip_height;
            u += 1;
        }
        i += channel_step;
    }
}
unsafe extern "C-unwind" fn convolve_no_maxpool_padding_replicate(
    input: *mut *const f32,
    in_width: i32,
    in_height: i32,
    in_stride: i32,
    layer_config: *const CNN_LAYER_CONFIG,
    output: *mut *mut f32,
    out_stride: i32,
    start_idx: i32,
    cstep: i32,
    ii_shift: i32,
    jj_shift: i32,
    channel_step: i32,
) {
    let start_h: i32 = get_start_shift_convolve(
        in_height,
        (*layer_config).filter_height,
        (*layer_config).skip_height,
    ) as i32
        - ii_shift;
    let start_w: i32 = get_start_shift_convolve(
        in_width,
        (*layer_config).filter_width,
        (*layer_config).skip_width,
    ) as i32
        - jj_shift;
    let end_h: i32 = in_height - ii_shift;
    let end_w: i32 = in_width - jj_shift;
    let mut i: i32 = start_idx;
    while i < (*layer_config).out_channels {
        let mut h: i32 = start_h;
        let mut u: i32 = 0;
        while h < end_h {
            let out_h: i32 = u * out_stride;
            let upper_ii_index: i32 = (*layer_config).filter_height + h;
            let mut w: i32 = start_w;
            let mut out_index: i32 = out_h;
            while w < end_w {
                let upper_jj_index: i32 = (*layer_config).filter_width + w;
                let mut sum: f32 = *((*layer_config).bias).offset(i as isize);
                let mut k: i32 = 0;
                while k < (*layer_config).in_channels {
                    let mut off: i32 = k * (*layer_config).out_channels + i;
                    let mut ii: i32 = h;
                    while ii < upper_ii_index {
                        let clamped_ii: i32 = if ii < 0 {
                            0
                        } else if ii >= in_height {
                            in_height - 1
                        } else {
                            ii
                        };
                        let mut jj: i32 = w;
                        while jj < upper_jj_index {
                            let clamped_jj: i32 = if jj < 0 {
                                0
                            } else if jj >= in_width {
                                in_width - 1
                            } else {
                                jj
                            };
                            if cfg!(debug_assertions) as i32 != 0
                                && !(clamped_ii >= 0
                                    && clamped_ii < in_height
                                    && clamped_jj >= 0
                                    && clamped_jj < in_width)
                            {
                                crate::platform::ferrisma_assert_fail(
                                    b"clamped_ii >= 0 && clamped_ii < in_height && clamped_jj >= 0 && clamped_jj < in_width\0"
                                        as *const u8 as *const core::ffi::c_char,
                                    b"upstream/aom/av1/encoder/cnn.c\0" as *const u8
                                        as *const core::ffi::c_char,
                                    600 as u32,
                                    (::core::mem::transmute::<
                                        [u8; 38],
                                        [core::ffi::c_char; 38],
                                    >(*b"convolve_no_maxpool_padding_replicate\0"))
                                        .as_ptr(),
                                );
                            } else {
                            };
                            sum += *((*layer_config).weights).offset(off as isize)
                                * *(*input.offset(k as isize))
                                    .offset((clamped_ii * in_stride + clamped_jj) as isize);
                            off += cstep;
                            jj += 1;
                        }
                        ii += 1;
                    }
                    k += 1;
                }
                *(*output.offset(i as isize)).offset(out_index as isize) = sum;
                w += (*layer_config).skip_width;
                out_index += 1;
            }
            h += (*layer_config).skip_height;
            u += 1;
        }
        i += channel_step;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_cnn_convolve_no_maxpool_padding_valid_c"
)]
pub unsafe extern "C-unwind" fn av1_cnn_convolve_no_maxpool_padding_valid_c(
    input: *mut *const f32,
    in_width: i32,
    in_height: i32,
    in_stride: i32,
    layer_config: *const CNN_LAYER_CONFIG,
    output: *mut *mut f32,
    out_stride: i32,
    start_idx: i32,
    cstep: i32,
    channel_step: i32,
) {
    if cfg!(debug_assertions) as i32 != 0
        && !((*layer_config).skip_height == 1 && (*layer_config).skip_width == 1
            || (*layer_config).maxpool == 0)
    {
        crate::platform::ferrisma_assert_fail(
            b"(layer_config->skip_height == 1 && layer_config->skip_width == 1) || !layer_config->maxpool\0"
                as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/cnn.c\0" as *const u8 as *const core::ffi::c_char,
            620 as u32,
            (::core::mem::transmute::<
                [u8; 44],
                [core::ffi::c_char; 44],
            >(*b"av1_cnn_convolve_no_maxpool_padding_valid_c\0"))
                .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0
        && !((*layer_config).filter_height > 1 || (*layer_config).filter_width > 1)
    {
        crate::platform::ferrisma_assert_fail(
            b"layer_config->filter_height > 1 || layer_config->filter_width > 1\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/cnn.c\0" as *const u8 as *const core::ffi::c_char,
            621 as u32,
            (::core::mem::transmute::<[u8; 44], [core::ffi::c_char; 44]>(
                *b"av1_cnn_convolve_no_maxpool_padding_valid_c\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !((*layer_config).pad as i32 == PADDING_VALID as i32) {
        crate::platform::ferrisma_assert_fail(
            b"layer_config->pad == PADDING_VALID\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/cnn.c\0" as *const u8 as *const core::ffi::c_char,
            622 as u32,
            (::core::mem::transmute::<[u8; 44], [core::ffi::c_char; 44]>(
                *b"av1_cnn_convolve_no_maxpool_padding_valid_c\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let mut i: i32 = start_idx;
    while i < (*layer_config).out_channels {
        let mut h: i32 = 0;
        let mut u: i32 = 0;
        while h < in_height - (*layer_config).filter_height + 1 {
            let out_h: i32 = u * out_stride;
            let upper_ii_index: i32 = (*layer_config).filter_height + h;
            let mut w: i32 = 0;
            let mut out_index: i32 = out_h;
            while w < in_width - (*layer_config).filter_width + 1 {
                let upper_jj_index: i32 = (*layer_config).filter_width + w;
                let mut sum: f32 = *((*layer_config).bias).offset(i as isize);
                let mut k: i32 = 0;
                while k < (*layer_config).in_channels {
                    let mut off: i32 = k * (*layer_config).out_channels + i;
                    let mut ii: i32 = h;
                    while ii < upper_ii_index {
                        let mut jj: i32 = w;
                        while jj < upper_jj_index {
                            if cfg!(debug_assertions) as i32 != 0
                                && !(ii >= 0 && ii < in_height && jj >= 0 && jj < in_width)
                            {
                                crate::platform::ferrisma_assert_fail(
                                    b"ii >= 0 && ii < in_height && jj >= 0 && jj < in_width\0"
                                        as *const u8
                                        as *const core::ffi::c_char,
                                    b"upstream/aom/av1/encoder/cnn.c\0" as *const u8
                                        as *const core::ffi::c_char,
                                    637 as u32,
                                    (::core::mem::transmute::<[u8; 44], [core::ffi::c_char; 44]>(
                                        *b"av1_cnn_convolve_no_maxpool_padding_valid_c\0",
                                    ))
                                    .as_ptr(),
                                );
                            } else {
                            };
                            sum += *((*layer_config).weights).offset(off as isize)
                                * *(*input.offset(k as isize))
                                    .offset((ii * in_stride + jj) as isize);
                            off += cstep;
                            jj += 1;
                        }
                        ii += 1;
                    }
                    k += 1;
                }
                *(*output.offset(i as isize)).offset(out_index as isize) = sum;
                w += (*layer_config).skip_width;
                out_index += 1;
            }
            h += (*layer_config).skip_height;
            u += 1;
        }
        i += channel_step;
    }
}
unsafe extern "C-unwind" fn av1_cnn_convolve(
    input: *mut *const f32,
    in_width: i32,
    in_height: i32,
    in_stride: i32,
    layer_config: *const CNN_LAYER_CONFIG,
    output: *mut *mut f32,
    out_stride: i32,
    start_idx: i32,
    step: i32,
) {
    if cfg!(debug_assertions) as i32 != 0 && (*layer_config).deconvolve != 0 {
        crate::platform::ferrisma_assert_fail(
            b"!layer_config->deconvolve\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/cnn.c\0" as *const u8 as *const core::ffi::c_char,
            654 as u32,
            (::core::mem::transmute::<[u8; 17], [core::ffi::c_char; 17]>(*b"av1_cnn_convolve\0"))
                .as_ptr(),
        );
    } else {
    };
    let cstep: i32 = (*layer_config).in_channels * (*layer_config).out_channels;
    let filter_height_half: i32 = (*layer_config).filter_height >> 1;
    let filter_width_half: i32 = (*layer_config).filter_width >> 1;
    let channel_step: i32 = if step > 1 { step } else { 1 };
    if (*layer_config).maxpool != 0
        && ((*layer_config).skip_height > 1 || (*layer_config).skip_width > 1)
    {
        match (*layer_config).pad as i32 {
            0 => {
                convolve_maxpool_padding_zero(
                    input,
                    in_width,
                    in_height,
                    in_stride,
                    layer_config,
                    output,
                    out_stride,
                    cstep,
                    filter_width_half,
                    filter_height_half,
                );
            }
            1 => {
                convolve_maxpool_padding_replicate(
                    input,
                    in_width,
                    in_height,
                    in_stride,
                    layer_config,
                    output,
                    out_stride,
                    cstep,
                    filter_width_half,
                    filter_height_half,
                );
            }
            2 => {
                convolve_maxpool_padding_valid(
                    input,
                    in_width,
                    in_height,
                    in_stride,
                    layer_config,
                    output,
                    out_stride,
                    cstep,
                );
            }
            _ => {
                if cfg!(debug_assertions) as i32 != 0 && !(0 != 0) {
                    crate::platform::ferrisma_assert_fail(
                        b"0 && \"Unknown padding type\"\0" as *const u8 as *const core::ffi::c_char,
                        b"upstream/aom/av1/encoder/cnn.c\0" as *const u8
                            as *const core::ffi::c_char,
                        677 as u32,
                        (::core::mem::transmute::<[u8; 17], [core::ffi::c_char; 17]>(
                            *b"av1_cnn_convolve\0",
                        ))
                        .as_ptr(),
                    );
                } else {
                };
            }
        }
    } else {
        if (*layer_config).filter_height == 1 && (*layer_config).filter_width == 1 {
            convolve_element_wise(
                input,
                in_width,
                in_height,
                in_stride,
                layer_config,
                output,
                out_stride,
                start_idx,
                step,
            );
            return;
        }
        let ii_shift: i32 = filter_height_half - ((*layer_config).filter_height - 1) % 2;
        let jj_shift: i32 = filter_width_half - ((*layer_config).filter_width - 1) % 2;
        match (*layer_config).pad as i32 {
            0 => {
                convolve_no_maxpool_padding_zero(
                    input,
                    in_width,
                    in_height,
                    in_stride,
                    layer_config,
                    output,
                    out_stride,
                    start_idx,
                    cstep,
                    filter_width_half,
                    filter_height_half,
                    ii_shift,
                    jj_shift,
                    channel_step,
                );
            }
            1 => {
                convolve_no_maxpool_padding_replicate(
                    input,
                    in_width,
                    in_height,
                    in_stride,
                    layer_config,
                    output,
                    out_stride,
                    start_idx,
                    cstep,
                    ii_shift,
                    jj_shift,
                    channel_step,
                );
            }
            2 => {
                av1_cnn_convolve_no_maxpool_padding_valid.expect("non-null function pointer")(
                    input,
                    in_width,
                    in_height,
                    in_stride,
                    layer_config,
                    output,
                    out_stride,
                    start_idx,
                    cstep,
                    channel_step,
                );
            }
            _ => {
                if cfg!(debug_assertions) as i32 != 0 && !(0 != 0) {
                    crate::platform::ferrisma_assert_fail(
                        b"0 && \"Unknown padding type\"\0" as *const u8 as *const core::ffi::c_char,
                        b"upstream/aom/av1/encoder/cnn.c\0" as *const u8
                            as *const core::ffi::c_char,
                        707 as u32,
                        (::core::mem::transmute::<[u8; 17], [core::ffi::c_char; 17]>(
                            *b"av1_cnn_convolve\0",
                        ))
                        .as_ptr(),
                    );
                } else {
                };
            }
        }
    };
}
unsafe extern "C-unwind" fn convolve_layer(
    arg1: *mut core::ffi::c_void,
    arg2: *mut core::ffi::c_void,
) -> i32 {
    let convolve_ops: *const CONVOLVE_OPS = arg1 as *const CONVOLVE_OPS;
    av1_cnn_convolve(
        (*convolve_ops).input,
        (*convolve_ops).in_width,
        (*convolve_ops).in_height,
        (*convolve_ops).in_stride,
        (*convolve_ops).layer_config,
        (*convolve_ops).output,
        (*convolve_ops).out_stride,
        (*convolve_ops).start_idx,
        (*convolve_ops).th_step,
    );
    return 1;
}
unsafe extern "C-unwind" fn convolve_layer_mt(
    input: *mut *const f32,
    in_width: i32,
    in_height: i32,
    in_stride: i32,
    layer_config: *const CNN_LAYER_CONFIG,
    thread_data: *const CNN_THREAD_DATA,
    output: *mut *mut f32,
    out_stride: i32,
) {
    let winterface: *const AVxWorkerInterface =
        aom_get_worker_interface() as *const AVxWorkerInterface;
    let num_workers: i32 = (*thread_data).num_workers;
    if cfg!(debug_assertions) as i32 != 0 && ((*thread_data).workers).is_null() {
        crate::platform::ferrisma_assert_fail(
            b"thread_data->workers\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/cnn.c\0" as *const u8 as *const core::ffi::c_char,
            729 as u32,
            (::core::mem::transmute::<[u8; 18], [core::ffi::c_char; 18]>(*b"convolve_layer_mt\0"))
                .as_ptr(),
        );
    } else {
    };
    let mut convolve_ops: [CONVOLVE_OPS; 32] = [CONVOLVE_OPS {
        input: 0 as *mut *const f32,
        in_width: 0,
        in_height: 0,
        in_stride: 0,
        layer_config: 0 as *const CNN_LAYER_CONFIG,
        output: 0 as *mut *mut f32,
        out_stride: 0,
        start_idx: 0,
        th_step: 0,
    }; 32];
    let mut th: i32 = 0;
    while th < (if num_workers < 32 { num_workers } else { 32 }) {
        let worker: *mut AVxWorker =
            &raw mut *((*thread_data).workers).offset(th as isize) as *mut AVxWorker;
        ((*winterface).reset).expect("non-null function pointer")(worker);
        let convolve_op: CONVOLVE_OPS = {
            let init = CONVOLVE_OPS {
                input: input,
                in_width: in_width,
                in_height: in_height,
                in_stride: in_stride,
                layer_config: layer_config,
                output: output,
                out_stride: out_stride,
                start_idx: th,
                th_step: num_workers,
            };
            init
        };
        convolve_ops[th as usize] = convolve_op;
        (*worker).hook = Some(convolve_layer);
        (*worker).data1 = &raw mut *convolve_ops.as_mut_ptr().offset(th as isize)
            as *mut CONVOLVE_OPS as *mut core::ffi::c_void;
        (*worker).data2 = core::ptr::null_mut::<core::ffi::c_void>();
        if th == num_workers - 1 {
            ((*winterface).execute).expect("non-null function pointer")(worker);
        } else {
            ((*winterface).launch).expect("non-null function pointer")(worker);
        }
        th += 1;
    }
    let mut th_0: i32 = 0;
    while th_0 < (if num_workers < 32 { num_workers } else { 32 }) {
        ((*winterface).sync).expect("non-null function pointer")(
            &raw mut *((*thread_data).workers).offset(th_0 as isize),
        );
        th_0 += 1;
    }
}
#[inline]
extern "C-unwind" fn get_start_shift_deconvolve(filt_width: i32, stride: i32) -> i32 {
    let dif: i32 = if filt_width - stride > 0 {
        filt_width - stride
    } else {
        0
    };
    return dif / 2;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_cnn_batchnorm_c")]
pub unsafe extern "C-unwind" fn av1_cnn_batchnorm_c(
    image: *mut *mut f32,
    channels: i32,
    width: i32,
    height: i32,
    stride: i32,
    gamma: *const f32,
    beta: *const f32,
    mean: *const f32,
    std: *const f32,
) {
    if cfg!(debug_assertions) as i32 != 0
        && !(!gamma.is_null() && !beta.is_null() && !beta.is_null() && !std.is_null())
    {
        crate::platform::ferrisma_assert_fail(
            b"gamma && beta && beta && std && \"batchnorm has null parameter!\"\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/cnn.c\0" as *const u8 as *const core::ffi::c_char,
            766 as u32,
            (::core::mem::transmute::<[u8; 20], [core::ffi::c_char; 20]>(
                *b"av1_cnn_batchnorm_c\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let mut ch: i32 = 0;
    while ch < channels {
        let ch_gamma: f32 = *gamma.offset(ch as isize);
        let ch_beta: f32 = *beta.offset(ch as isize);
        let ch_mean: f32 = *mean.offset(ch as isize);
        let ch_std: f32 = *std.offset(ch as isize);
        let mut image_row: *mut f32 = *image.offset(ch as isize);
        let mut row: i32 = 0;
        while row < height {
            let mut col: i32 = 0;
            while col < width {
                *image_row.offset(col as isize) =
                    ch_gamma * (*image_row.offset(col as isize) - ch_mean) / ch_std + ch_beta;
                col += 1;
            }
            image_row = image_row.offset(stride as isize);
            row += 1;
        }
        ch += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_cnn_deconvolve_c")]
pub unsafe extern "C-unwind" fn av1_cnn_deconvolve_c(
    input: *mut *const f32,
    in_width: i32,
    in_height: i32,
    in_stride: i32,
    layer_config: *const CNN_LAYER_CONFIG,
    output: *mut *mut f32,
    out_stride: i32,
) {
    if cfg!(debug_assertions) as i32 != 0 && (*layer_config).deconvolve == 0 {
        crate::platform::ferrisma_assert_fail(
            b"layer_config->deconvolve\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/cnn.c\0" as *const u8 as *const core::ffi::c_char,
            787 as u32,
            (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                *b"av1_cnn_deconvolve_c\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let cstep: i32 = (*layer_config).in_channels * (*layer_config).out_channels;
    let mut out_width: i32 = 0;
    let mut out_height: i32 = 0;
    av1_find_cnn_layer_output_size(
        in_width,
        in_height,
        layer_config,
        &raw mut out_width,
        &raw mut out_height,
    );
    match (*layer_config).pad as i32 {
        0 => {
            let mut i: i32 = 0;
            while i < (*layer_config).out_channels {
                let mut u: i32 = 0;
                while u < out_height {
                    let mut v: i32 = 0;
                    while v < out_width {
                        let mut sum: f32 = *((*layer_config).bias).offset(i as isize);
                        let mut k: i32 = 0;
                        while k < (*layer_config).in_channels {
                            let mut off: i32 = k * (*layer_config).out_channels + i;
                            let mut l: i32 = 0;
                            while l < (*layer_config).filter_height {
                                let h: i32 = u - l
                                    + get_start_shift_deconvolve(
                                        (*layer_config).filter_height,
                                        (*layer_config).skip_height,
                                    ) as i32;
                                let mut m: i32 = 0;
                                while m < (*layer_config).filter_width {
                                    let w: i32 = v - m
                                        + get_start_shift_deconvolve(
                                            (*layer_config).filter_width,
                                            (*layer_config).skip_width,
                                        ) as i32;
                                    if !(h % (*layer_config).skip_height != 0
                                        || w % (*layer_config).skip_width != 0)
                                    {
                                        let ii: i32 = h / (*layer_config).skip_height;
                                        let jj: i32 = w / (*layer_config).skip_width;
                                        if !(ii < 0 || ii >= in_height || jj < 0 || jj >= in_width)
                                        {
                                            sum += *((*layer_config).weights).offset(off as isize)
                                                * *(*input.offset(k as isize))
                                                    .offset((ii * in_stride + jj) as isize);
                                        }
                                    }
                                    m += 1;
                                    off += cstep;
                                }
                                l += 1;
                            }
                            k += 1;
                        }
                        *(*output.offset(i as isize)).offset((u * out_stride + v) as isize) = sum;
                        v += 1;
                    }
                    u += 1;
                }
                i += 1;
            }
        }
        1 => {
            let mut i_0: i32 = 0;
            while i_0 < (*layer_config).out_channels {
                let mut u_0: i32 = 0;
                while u_0 < out_height {
                    let mut v_0: i32 = 0;
                    while v_0 < out_width {
                        let mut sum_0: f32 = *((*layer_config).bias).offset(i_0 as isize);
                        let mut k_0: i32 = 0;
                        while k_0 < (*layer_config).in_channels {
                            let mut off_0: i32 = k_0 * (*layer_config).out_channels + i_0;
                            let mut l_0: i32 = 0;
                            while l_0 < (*layer_config).filter_height {
                                let h_0: i32 = u_0 - l_0
                                    + get_start_shift_deconvolve(
                                        (*layer_config).filter_height,
                                        (*layer_config).skip_height,
                                    ) as i32;
                                let mut m_0: i32 = 0;
                                while m_0 < (*layer_config).filter_width {
                                    let w_0: i32 = v_0 - m_0
                                        + get_start_shift_deconvolve(
                                            (*layer_config).filter_width,
                                            (*layer_config).skip_width,
                                        ) as i32;
                                    if !(h_0 % (*layer_config).skip_height != 0
                                        || w_0 % (*layer_config).skip_width != 0)
                                    {
                                        let ii_0: i32 = if h_0 / (*layer_config).skip_height < 0 {
                                            0
                                        } else if h_0 / (*layer_config).skip_height >= in_height {
                                            in_height - 1
                                        } else {
                                            h_0 / (*layer_config).skip_height
                                        };
                                        let jj_0: i32 = if w_0 / (*layer_config).skip_width < 0 {
                                            0
                                        } else if w_0 / (*layer_config).skip_width >= in_width {
                                            in_width - 1
                                        } else {
                                            w_0 / (*layer_config).skip_width
                                        };
                                        if cfg!(debug_assertions) as i32 != 0
                                            && !(ii_0 >= 0
                                                && ii_0 < in_height
                                                && jj_0 >= 0
                                                && jj_0 < in_width)
                                        {
                                            crate::platform::ferrisma_assert_fail(
                                                b"ii >= 0 && ii < in_height && jj >= 0 && jj < in_width\0"
                                                    as *const u8 as *const core::ffi::c_char,
                                                b"upstream/aom/av1/encoder/cnn.c\0" as *const u8
                                                    as *const core::ffi::c_char,
                                                856 as u32,
                                                (::core::mem::transmute::<
                                                    [u8; 21],
                                                    [core::ffi::c_char; 21],
                                                >(*b"av1_cnn_deconvolve_c\0"))
                                                    .as_ptr(),
                                            );
                                        } else {
                                        };
                                        sum_0 += *((*layer_config).weights).offset(off_0 as isize)
                                            * *(*input.offset(k_0 as isize))
                                                .offset((ii_0 * in_stride + jj_0) as isize);
                                    }
                                    m_0 += 1;
                                    off_0 += cstep;
                                }
                                l_0 += 1;
                            }
                            k_0 += 1;
                        }
                        *(*output.offset(i_0 as isize)).offset((u_0 * out_stride + v_0) as isize) =
                            sum_0;
                        v_0 += 1;
                    }
                    u_0 += 1;
                }
                i_0 += 1;
            }
        }
        2 => {
            let mut i_1: i32 = 0;
            while i_1 < (*layer_config).out_channels {
                let mut u_1: i32 = 0;
                while u_1 < out_height {
                    let mut v_1: i32 = 0;
                    while v_1 < out_width {
                        let mut sum_1: f32 = *((*layer_config).bias).offset(i_1 as isize);
                        let mut k_1: i32 = 0;
                        while k_1 < (*layer_config).in_channels {
                            let mut off_1: i32 = k_1 * (*layer_config).out_channels + i_1;
                            let mut l_1: i32 = 0;
                            while l_1 < (*layer_config).filter_height {
                                let h_1: i32 = u_1 - l_1;
                                let mut m_1: i32 = 0;
                                while m_1 < (*layer_config).filter_width {
                                    let w_1: i32 = v_1 - m_1;
                                    if !(h_1 % (*layer_config).skip_height != 0
                                        || w_1 % (*layer_config).skip_width != 0)
                                    {
                                        let ii_1: i32 = h_1 / (*layer_config).skip_height;
                                        let jj_1: i32 = w_1 / (*layer_config).skip_width;
                                        if !(ii_1 < 0
                                            || ii_1 >= in_height
                                            || jj_1 < 0
                                            || jj_1 >= in_width)
                                        {
                                            sum_1 += *((*layer_config).weights)
                                                .offset(off_1 as isize)
                                                * *(*input.offset(k_1 as isize))
                                                    .offset((ii_1 * in_stride + jj_1) as isize);
                                        }
                                    }
                                    m_1 += 1;
                                    off_1 += cstep;
                                }
                                l_1 += 1;
                            }
                            k_1 += 1;
                        }
                        *(*output.offset(i_1 as isize)).offset((u_1 * out_stride + v_1) as isize) =
                            sum_1;
                        v_1 += 1;
                    }
                    u_1 += 1;
                }
                i_1 += 1;
            }
        }
        _ => {
            if cfg!(debug_assertions) as i32 != 0 && !(0 != 0) {
                crate::platform::ferrisma_assert_fail(
                    b"0 && \"Unknown padding type\"\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/cnn.c\0" as *const u8 as *const core::ffi::c_char,
                    896 as u32,
                    (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                        *b"av1_cnn_deconvolve_c\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
        }
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_cnn_predict_c")]
pub unsafe extern "C-unwind" fn av1_cnn_predict_c(
    input: *mut *const f32,
    in_width: i32,
    in_height: i32,
    in_stride: i32,
    cnn_config: *const CNN_CONFIG,
    thread_data: *const CNN_THREAD_DATA,
    output_struct: *mut CNN_MULTI_OUT,
) -> bool {
    let current_block: u64;
    let mut success: bool = 0 != 0;
    let mut tensor1: [TENSOR; 4] = [
        {
            let init = TENSOR {
                allocsize: 0,
                channels: 0,
                width: 0,
                height: 0,
                stride: 0,
                buf: [0 as *mut f32; 256],
            };
            init
        },
        TENSOR {
            allocsize: 0,
            channels: 0,
            width: 0,
            height: 0,
            stride: 0,
            buf: [0 as *mut f32; 256],
        },
        TENSOR {
            allocsize: 0,
            channels: 0,
            width: 0,
            height: 0,
            stride: 0,
            buf: [0 as *mut f32; 256],
        },
        TENSOR {
            allocsize: 0,
            channels: 0,
            width: 0,
            height: 0,
            stride: 0,
            buf: [0 as *mut f32; 256],
        },
    ];
    let mut tensor2: [TENSOR; 4] = [
        {
            let init = TENSOR {
                allocsize: 0,
                channels: 0,
                width: 0,
                height: 0,
                stride: 0,
                buf: [0 as *mut f32; 256],
            };
            init
        },
        TENSOR {
            allocsize: 0,
            channels: 0,
            width: 0,
            height: 0,
            stride: 0,
            buf: [0 as *mut f32; 256],
        },
        TENSOR {
            allocsize: 0,
            channels: 0,
            width: 0,
            height: 0,
            stride: 0,
            buf: [0 as *mut f32; 256],
        },
        TENSOR {
            allocsize: 0,
            channels: 0,
            width: 0,
            height: 0,
            stride: 0,
            buf: [0 as *mut f32; 256],
        },
    ];
    let mut output: [*mut *mut f32; 4] = [0 as *mut *mut f32; 4];
    let out_chs: *const i32 = (*output_struct).output_channels;
    output[0] = (*output_struct).output_buffer;
    let mut out_idx: i32 = 1;
    while out_idx < (*output_struct).num_outputs {
        output[out_idx as usize] = (output[(out_idx - 1) as usize])
            .offset(*out_chs.offset((out_idx - 1) as isize) as isize);
        out_idx += 1;
    }
    let mut i_width: i32 = in_width;
    let mut i_height: i32 = in_height;
    let mut o_width: i32 = 0;
    let mut o_height: i32 = 0;
    let mut b: i32 = 0;
    while b < CNN_MAX_BRANCHES {
        init_tensor(&raw mut *tensor1.as_mut_ptr().offset(b as isize));
        init_tensor(&raw mut *tensor2.as_mut_ptr().offset(b as isize));
        b += 1;
    }
    let out_stride: *const i32 = (*output_struct).output_strides;
    let mut layer: i32 = 0;
    's_60: loop {
        if !(layer < (*cnn_config).num_layers) {
            current_block = 0;
            break;
        }
        let layer_config: *const CNN_LAYER_CONFIG =
            &*((*cnn_config).layer_config).as_ptr().offset(layer as isize)
                as *const CNN_LAYER_CONFIG;
        let branch: i32 = (*layer_config).branch;
        let branch_config: *const CNN_BRANCH_CONFIG = &(*layer_config).branch_config;
        if layer == 0 {
            if cfg!(debug_assertions) as i32 != 0 && !(branch == 0) {
                crate::platform::ferrisma_assert_fail(
                    b"branch == 0\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/cnn.c\0" as *const u8 as *const core::ffi::c_char,
                    931 as u32,
                    (::core::mem::transmute::<[u8; 18], [core::ffi::c_char; 18]>(
                        *b"av1_cnn_predict_c\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            assign_tensor(
                &raw mut *tensor1.as_mut_ptr().offset(branch as isize),
                input as *mut *mut f32,
                (*layer_config).in_channels,
                in_width,
                in_height,
                in_stride,
            );
        } else {
            swap_tensor(
                &raw mut *tensor1.as_mut_ptr().offset(branch as isize),
                &raw mut *tensor2.as_mut_ptr().offset(branch as isize),
            );
            i_width = tensor1[branch as usize].width;
            i_height = tensor1[branch as usize].height;
        }
        av1_find_cnn_layer_output_size(
            i_width,
            i_height,
            layer_config,
            &raw mut o_width,
            &raw mut o_height,
        );
        let output_num: i32 = (*layer_config).output_num;
        if output_num == -1 {
            if !realloc_tensor(
                &raw mut *tensor2.as_mut_ptr().offset(branch as isize),
                (*layer_config).out_channels,
                o_width,
                o_height,
            ) {
                current_block = 1;
                break;
            }
        } else {
            free_tensor(&raw mut *tensor2.as_mut_ptr().offset(branch as isize));
            assign_tensor(
                &raw mut *tensor2.as_mut_ptr().offset(branch as isize),
                output[output_num as usize],
                (*layer_config).out_channels,
                o_width,
                o_height,
                *out_stride.offset(output_num as isize),
            );
        }
        if cfg!(debug_assertions) as i32 != 0
            && !(!((*layer_config).branch_combine_type as i32 != BRANCH_NOC as i32)
                || (*branch_config).branches_to_combine & 1 << branch == 0)
        {
            crate::platform::ferrisma_assert_fail(
                b"IMPLIES(layer_config->branch_combine_type != BRANCH_NOC, !(branch_config->branches_to_combine & (1 << branch)))\0"
                    as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/cnn.c\0" as *const u8
                    as *const core::ffi::c_char,
                961 as u32,
                (::core::mem::transmute::<
                    [u8; 18],
                    [core::ffi::c_char; 18],
                >(*b"av1_cnn_predict_c\0"))
                    .as_ptr(),
            );
        } else {
        };
        if (*layer_config).branch_copy_type as i32 == BRANCH_INPUT as i32 {
            if !copy_active_tensor_to_branches(
                &raw mut *tensor1.as_mut_ptr().offset(branch as isize),
                layer_config,
                branch,
                tensor2.as_mut_ptr(),
            ) {
                current_block = 1;
                break;
            }
        }
        if cfg!(debug_assertions) as i32 != 0
            && !(tensor1[branch as usize].channels == (*layer_config).in_channels)
        {
            crate::platform::ferrisma_assert_fail(
                b"tensor1[branch].channels == layer_config->in_channels\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/cnn.c\0" as *const u8 as *const core::ffi::c_char,
                970 as u32,
                (::core::mem::transmute::<[u8; 18], [core::ffi::c_char; 18]>(
                    *b"av1_cnn_predict_c\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        if cfg!(debug_assertions) as i32 != 0
            && !(tensor2[branch as usize].channels == (*layer_config).out_channels)
        {
            crate::platform::ferrisma_assert_fail(
                b"tensor2[branch].channels == layer_config->out_channels\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/cnn.c\0" as *const u8 as *const core::ffi::c_char,
                971 as u32,
                (::core::mem::transmute::<[u8; 18], [core::ffi::c_char; 18]>(
                    *b"av1_cnn_predict_c\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        if (*cnn_config).layer_config[layer as usize].deconvolve == 0 {
            if (*thread_data).num_workers > 1 {
                convolve_layer_mt(
                    (tensor1[branch as usize].buf).as_mut_ptr() as *mut *const f32,
                    tensor1[branch as usize].width,
                    tensor1[branch as usize].height,
                    tensor1[branch as usize].stride,
                    layer_config,
                    thread_data,
                    (tensor2[branch as usize].buf).as_mut_ptr(),
                    tensor2[branch as usize].stride,
                );
            } else {
                av1_cnn_convolve(
                    (tensor1[branch as usize].buf).as_mut_ptr() as *mut *const f32,
                    tensor1[branch as usize].width,
                    tensor1[branch as usize].height,
                    tensor1[branch as usize].stride,
                    layer_config,
                    (tensor2[branch as usize].buf).as_mut_ptr(),
                    tensor2[branch as usize].stride,
                    0,
                    1,
                );
            }
        } else {
            av1_cnn_deconvolve_c(
                (tensor1[branch as usize].buf).as_mut_ptr() as *mut *const f32,
                tensor1[branch as usize].width,
                tensor1[branch as usize].height,
                tensor1[branch as usize].stride,
                layer_config,
                (tensor2[branch as usize].buf).as_mut_ptr(),
                tensor2[branch as usize].stride,
            );
        }
        if (*layer_config).branch_copy_type as i32 == BRANCH_OUTPUT as i32 {
            if !copy_active_tensor_to_branches(
                &raw mut *tensor2.as_mut_ptr().offset(branch as isize),
                layer_config,
                branch,
                tensor2.as_mut_ptr(),
            ) {
                current_block = 1;
                break;
            }
        }
        if (*layer_config).branch_combine_type as i32 == BRANCH_ADD as i32 {
            let mut b_0: i32 = 0;
            while b_0 < CNN_MAX_BRANCHES {
                if (*branch_config).branches_to_combine & 1 << b_0 != 0 && b_0 != branch {
                    if cfg!(debug_assertions) as i32 != 0
                        && check_tensor_equal_size(
                            &raw mut *tensor2.as_mut_ptr().offset(b_0 as isize),
                            &raw mut *tensor2.as_mut_ptr().offset(branch as isize),
                        ) == 0
                    {
                        crate::platform::ferrisma_assert_fail(
                            b"check_tensor_equal_size(&tensor2[b], &tensor2[branch])\0" as *const u8
                                as *const core::ffi::c_char,
                            b"upstream/aom/av1/encoder/cnn.c\0" as *const u8
                                as *const core::ffi::c_char,
                            1004 as u32,
                            (::core::mem::transmute::<[u8; 18], [core::ffi::c_char; 18]>(
                                *b"av1_cnn_predict_c\0",
                            ))
                            .as_ptr(),
                        );
                    } else {
                    };
                    av1_cnn_add_c(
                        (tensor2[branch as usize].buf).as_mut_ptr(),
                        tensor2[branch as usize].channels,
                        tensor2[branch as usize].width,
                        tensor2[branch as usize].height,
                        tensor2[branch as usize].stride,
                        (tensor2[b_0 as usize].buf).as_mut_ptr() as *mut *const f32,
                    );
                }
                b_0 += 1;
            }
        }
        av1_cnn_activate_c(
            (tensor2[branch as usize].buf).as_mut_ptr(),
            tensor2[branch as usize].channels,
            tensor2[branch as usize].width,
            tensor2[branch as usize].height,
            tensor2[branch as usize].stride,
            (*layer_config).activation,
        );
        if !((*layer_config).bn_params.bn_gamma).is_null() {
            av1_cnn_batchnorm_c(
                (tensor2[branch as usize].buf).as_mut_ptr(),
                tensor2[branch as usize].channels,
                tensor2[branch as usize].width,
                tensor2[branch as usize].height,
                tensor2[branch as usize].stride,
                (*layer_config).bn_params.bn_gamma,
                (*layer_config).bn_params.bn_beta,
                (*layer_config).bn_params.bn_mean,
                (*layer_config).bn_params.bn_std,
            );
        }
        if (*layer_config).branch_combine_type as i32 == BRANCH_CAT as i32 {
            if output_num == -1 {
                let mut b_1: i32 = 0;
                while b_1 < CNN_MAX_BRANCHES {
                    if (*branch_config).branches_to_combine & 1 << b_1 != 0 && b_1 != branch {
                        if cfg!(debug_assertions) as i32 != 0
                            && check_tensor_equal_dims(
                                &raw mut *tensor2.as_mut_ptr().offset(b_1 as isize),
                                &raw mut *tensor2.as_mut_ptr().offset(branch as isize),
                            ) == 0
                        {
                            crate::platform::ferrisma_assert_fail(
                                b"check_tensor_equal_dims(&tensor2[b], &tensor2[branch])\0"
                                    as *const u8
                                    as *const core::ffi::c_char,
                                b"upstream/aom/av1/encoder/cnn.c\0" as *const u8
                                    as *const core::ffi::c_char,
                                1030 as u32,
                                (::core::mem::transmute::<[u8; 18], [core::ffi::c_char; 18]>(
                                    *b"av1_cnn_predict_c\0",
                                ))
                                .as_ptr(),
                            );
                        } else {
                        };
                        if cfg!(debug_assertions) as i32 != 0
                            && !(tensor2[b_1 as usize].channels > 0)
                        {
                            crate::platform::ferrisma_assert_fail(
                                b"tensor2[b].channels > 0\0" as *const u8
                                    as *const core::ffi::c_char,
                                b"upstream/aom/av1/encoder/cnn.c\0" as *const u8
                                    as *const core::ffi::c_char,
                                1031 as u32,
                                (::core::mem::transmute::<[u8; 18], [core::ffi::c_char; 18]>(
                                    *b"av1_cnn_predict_c\0",
                                ))
                                .as_ptr(),
                            );
                        } else {
                        };
                        if !concat_tensor(
                            &raw mut *tensor2.as_mut_ptr().offset(b_1 as isize),
                            &raw mut *tensor2.as_mut_ptr().offset(branch as isize),
                        ) {
                            current_block = 1;
                            break 's_60;
                        }
                    }
                    b_1 += 1;
                }
            } else {
                let existing_channels: i32 = tensor2[branch as usize].channels;
                let mut num_chs: i32 = existing_channels;
                let mut b_2: i32 = 0;
                while b_2 < CNN_MAX_BRANCHES {
                    if (*branch_config).branches_to_combine & 1 << b_2 != 0 && b_2 != branch {
                        if cfg!(debug_assertions) as i32 != 0
                            && check_tensor_equal_dims(
                                &raw mut *tensor2.as_mut_ptr().offset(b_2 as isize),
                                &raw mut *tensor2.as_mut_ptr().offset(branch as isize),
                            ) == 0
                        {
                            crate::platform::ferrisma_assert_fail(
                                b"check_tensor_equal_dims(&tensor2[b], &tensor2[branch])\0"
                                    as *const u8
                                    as *const core::ffi::c_char,
                                b"upstream/aom/av1/encoder/cnn.c\0" as *const u8
                                    as *const core::ffi::c_char,
                                1040 as u32,
                                (::core::mem::transmute::<[u8; 18], [core::ffi::c_char; 18]>(
                                    *b"av1_cnn_predict_c\0",
                                ))
                                .as_ptr(),
                            );
                        } else {
                        };
                        num_chs += tensor2[b_2 as usize].channels;
                    }
                    b_2 += 1;
                }
                assign_tensor(
                    &raw mut *tensor2.as_mut_ptr().offset(branch as isize),
                    output[output_num as usize],
                    num_chs,
                    o_width,
                    o_height,
                    *out_stride.offset(output_num as isize),
                );
                num_chs = existing_channels;
                let mut b_3: i32 = 0;
                while b_3 < CNN_MAX_BRANCHES {
                    if (*branch_config).branches_to_combine & 1 << b_3 != 0 && b_3 != branch {
                        if cfg!(debug_assertions) as i32 != 0
                            && check_tensor_equal_dims(
                                &raw mut *tensor2.as_mut_ptr().offset(b_3 as isize),
                                &raw mut *tensor2.as_mut_ptr().offset(branch as isize),
                            ) == 0
                        {
                            crate::platform::ferrisma_assert_fail(
                                b"check_tensor_equal_dims(&tensor2[b], &tensor2[branch])\0"
                                    as *const u8
                                    as *const core::ffi::c_char,
                                b"upstream/aom/av1/encoder/cnn.c\0" as *const u8
                                    as *const core::ffi::c_char,
                                1051 as u32,
                                (::core::mem::transmute::<[u8; 18], [core::ffi::c_char; 18]>(
                                    *b"av1_cnn_predict_c\0",
                                ))
                                .as_ptr(),
                            );
                        } else {
                        };
                        copy_tensor(
                            &raw mut *tensor2.as_mut_ptr().offset(b_3 as isize),
                            tensor2[b_3 as usize].channels,
                            num_chs,
                            &raw mut *tensor2.as_mut_ptr().offset(branch as isize),
                        );
                        num_chs += tensor2[b_3 as usize].channels;
                    }
                    b_3 += 1;
                }
            }
        }
        if (*layer_config).branch_copy_type as i32 == BRANCH_COMBINED as i32 {
            if !copy_active_tensor_to_branches(
                &raw mut *tensor2.as_mut_ptr().offset(branch as isize),
                layer_config,
                branch,
                tensor2.as_mut_ptr(),
            ) {
                current_block = 1;
                break;
            }
        }
        layer += 1;
    }
    match current_block {
        0 => {
            success = 1 != 0;
        }
        _ => {}
    }
    let mut b_4: i32 = 0;
    while b_4 < CNN_MAX_BRANCHES {
        free_tensor(&raw mut *tensor1.as_mut_ptr().offset(b_4 as isize));
        free_tensor(&raw mut *tensor2.as_mut_ptr().offset(b_4 as isize));
        b_4 += 1;
    }
    return success;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_cnn_predict_img_multi_out"
)]
pub unsafe extern "C-unwind" fn av1_cnn_predict_img_multi_out(
    dgd: *mut *mut u8,
    width: i32,
    height: i32,
    stride: i32,
    cnn_config: *const CNN_CONFIG,
    thread_data: *const CNN_THREAD_DATA,
    output: *mut CNN_MULTI_OUT,
) -> bool {
    let max_val: f32 = 255.0f32;
    let in_width: i32 = width + 2 * (*cnn_config).ext_width;
    let in_height: i32 = height + 2 * (*cnn_config).ext_height;
    let in_channels: i32 = (*cnn_config).layer_config[0].in_channels;
    let mut inputs: [*mut f32; 256] = [0 as *mut f32; 256];
    let input_: *mut f32 = aom_malloc(
        ((in_width * in_height * in_channels) as usize)
            .wrapping_mul(::core::mem::size_of::<f32>() as usize),
    ) as *mut f32;
    if input_.is_null() {
        return 0 != 0;
    }
    let in_stride: i32 = in_width;
    let mut c: i32 = 0;
    while c < in_channels {
        inputs[c as usize] = input_.offset((c * in_stride * in_height) as isize);
        let input: *mut f32 = (inputs[c as usize])
            .offset(((*cnn_config).ext_height * in_stride) as isize)
            .offset((*cnn_config).ext_width as isize);
        if (*cnn_config).strict_bounds != 0 {
            let mut i: i32 = 0;
            while i < height {
                let mut j: i32 = 0;
                while j < width {
                    *input.offset((i * in_stride + j) as isize) =
                        *(*dgd.offset(c as isize)).offset((i * stride + j) as isize) as f32
                            / max_val;
                    j += 1;
                }
                i += 1;
            }
            let mut i_0: i32 = 0;
            while i_0 < height {
                let mut j_0: i32 = -(*cnn_config).ext_width;
                while j_0 < 0 {
                    *input.offset((i_0 * in_stride + j_0) as isize) =
                        *input.offset((i_0 * in_stride) as isize);
                    j_0 += 1;
                }
                let mut j_1: i32 = width;
                while j_1 < width + (*cnn_config).ext_width {
                    *input.offset((i_0 * in_stride + j_1) as isize) =
                        *input.offset((i_0 * in_stride + width - 1) as isize);
                    j_1 += 1;
                }
                i_0 += 1;
            }
            let mut i_1: i32 = -(*cnn_config).ext_height;
            while i_1 < 0 {
                memcpy(
                    &raw mut *input.offset((i_1 * in_stride - (*cnn_config).ext_width) as isize)
                        as *mut f32 as *mut core::ffi::c_void,
                    &raw mut *input.offset(-(*cnn_config).ext_width as isize) as *mut f32
                        as *const core::ffi::c_void,
                    (in_width as usize).wrapping_mul(::core::mem::size_of::<f32>() as usize),
                );
                i_1 += 1;
            }
            let mut i_2: i32 = height;
            while i_2 < height + (*cnn_config).ext_height {
                memcpy(
                    &raw mut *input.offset((i_2 * in_stride - (*cnn_config).ext_width) as isize)
                        as *mut f32 as *mut core::ffi::c_void,
                    &raw mut *input
                        .offset(((height - 1) * in_stride - (*cnn_config).ext_width) as isize)
                        as *mut f32 as *const core::ffi::c_void,
                    (in_width as usize).wrapping_mul(::core::mem::size_of::<f32>() as usize),
                );
                i_2 += 1;
            }
        } else {
            let mut i_3: i32 = -(*cnn_config).ext_height;
            while i_3 < height + (*cnn_config).ext_height {
                let mut j_2: i32 = -(*cnn_config).ext_width;
                while j_2 < width + (*cnn_config).ext_width {
                    *input.offset((i_3 * in_stride + j_2) as isize) =
                        *(*dgd.offset(c as isize)).offset((i_3 * stride + j_2) as isize) as f32
                            / max_val;
                    j_2 += 1;
                }
                i_3 += 1;
            }
        }
        c += 1;
    }
    let success: bool = av1_cnn_predict_c(
        inputs.as_mut_ptr() as *mut *const f32,
        in_width,
        in_height,
        in_stride,
        cnn_config,
        thread_data,
        output,
    );
    aom_free(input_ as *mut core::ffi::c_void);
    return success;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_cnn_predict_img_multi_out_highbd"
)]
pub unsafe extern "C-unwind" fn av1_cnn_predict_img_multi_out_highbd(
    dgd: *mut *mut u16,
    width: i32,
    height: i32,
    stride: i32,
    cnn_config: *const CNN_CONFIG,
    thread_data: *const CNN_THREAD_DATA,
    bit_depth: i32,
    output: *mut CNN_MULTI_OUT,
) -> bool {
    let max_val: f32 = ((1 << bit_depth) - 1) as f32;
    let in_width: i32 = width + 2 * (*cnn_config).ext_width;
    let in_height: i32 = height + 2 * (*cnn_config).ext_height;
    let in_channels: i32 = (*cnn_config).layer_config[0].in_channels;
    let mut inputs: [*mut f32; 256] = [0 as *mut f32; 256];
    let input_: *mut f32 = aom_malloc(
        ((in_width * in_height * in_channels) as usize)
            .wrapping_mul(::core::mem::size_of::<f32>() as usize),
    ) as *mut f32;
    if input_.is_null() {
        return 0 != 0;
    }
    let in_stride: i32 = in_width;
    let mut c: i32 = 0;
    while c < in_channels {
        inputs[c as usize] = input_.offset((c * in_stride * in_height) as isize);
        let input: *mut f32 = (inputs[c as usize])
            .offset(((*cnn_config).ext_height * in_stride) as isize)
            .offset((*cnn_config).ext_width as isize);
        if (*cnn_config).strict_bounds != 0 {
            let mut i: i32 = 0;
            while i < height {
                let mut j: i32 = 0;
                while j < width {
                    *input.offset((i * in_stride + j) as isize) =
                        *(*dgd.offset(c as isize)).offset((i * stride + j) as isize) as f32
                            / max_val;
                    j += 1;
                }
                i += 1;
            }
            let mut i_0: i32 = 0;
            while i_0 < height {
                let mut j_0: i32 = -(*cnn_config).ext_width;
                while j_0 < 0 {
                    *input.offset((i_0 * in_stride + j_0) as isize) =
                        *input.offset((i_0 * in_stride) as isize);
                    j_0 += 1;
                }
                let mut j_1: i32 = width;
                while j_1 < width + (*cnn_config).ext_width {
                    *input.offset((i_0 * in_stride + j_1) as isize) =
                        *input.offset((i_0 * in_stride + width - 1) as isize);
                    j_1 += 1;
                }
                i_0 += 1;
            }
            let mut i_1: i32 = -(*cnn_config).ext_height;
            while i_1 < 0 {
                memcpy(
                    &raw mut *input.offset((i_1 * in_stride - (*cnn_config).ext_width) as isize)
                        as *mut f32 as *mut core::ffi::c_void,
                    &raw mut *input.offset(-(*cnn_config).ext_width as isize) as *mut f32
                        as *const core::ffi::c_void,
                    (in_width as usize).wrapping_mul(::core::mem::size_of::<f32>() as usize),
                );
                i_1 += 1;
            }
            let mut i_2: i32 = height;
            while i_2 < height + (*cnn_config).ext_height {
                memcpy(
                    &raw mut *input.offset((i_2 * in_stride - (*cnn_config).ext_width) as isize)
                        as *mut f32 as *mut core::ffi::c_void,
                    &raw mut *input
                        .offset(((height - 1) * in_stride - (*cnn_config).ext_width) as isize)
                        as *mut f32 as *const core::ffi::c_void,
                    (in_width as usize).wrapping_mul(::core::mem::size_of::<f32>() as usize),
                );
                i_2 += 1;
            }
        } else {
            let mut i_3: i32 = -(*cnn_config).ext_height;
            while i_3 < height + (*cnn_config).ext_height {
                let mut j_2: i32 = -(*cnn_config).ext_width;
                while j_2 < width + (*cnn_config).ext_width {
                    *input.offset((i_3 * in_stride + j_2) as isize) =
                        *(*dgd.offset(c as isize)).offset((i_3 * stride + j_2) as isize) as f32
                            / max_val;
                    j_2 += 1;
                }
                i_3 += 1;
            }
        }
        c += 1;
    }
    let success: bool = av1_cnn_predict_c(
        inputs.as_mut_ptr() as *mut *const f32,
        in_width,
        in_height,
        in_stride,
        cnn_config,
        thread_data,
        output,
    );
    aom_free(input_ as *mut core::ffi::c_void);
    return success;
}

use crate::platform::fabsf;
