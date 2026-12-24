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

// Ported from upstream/aom/av1/encoder/pickrst.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::aom::aom_codec::aom_internal_error;
use crate::aom_dsp::binary_codes_writer::aom_count_primitive_refsubexpfin;
use crate::aom_dsp::psnr::{
    aom_get_u_sse_part, aom_get_u_var, aom_get_v_sse_part, aom_get_v_var, aom_get_y_sse_part,
    aom_get_y_var, aom_highbd_get_u_sse_part, aom_highbd_get_u_var, aom_highbd_get_v_sse_part,
    aom_highbd_get_v_var, aom_highbd_get_y_sse_part, aom_highbd_get_y_var,
};
use crate::aom_mem::aom_mem::{aom_free, aom_memalign};
use crate::aom_scale::generic::yv12config::aom_realloc_frame_buffer;
use crate::av1::common::av1_rtcd::av1_selfguided_restoration;
use crate::av1::common::quant_common::av1_dc_quant_QTX;
use crate::av1::common::restoration::{
    av1_decode_xq, av1_extend_frame, av1_get_upsampled_plane_size,
    av1_loop_restoration_corners_in_sb, av1_loop_restoration_filter_unit, av1_lr_count_units,
    av1_sgr_params,
};
use crate::av1::encoder::rd::av1_fill_lr_rates;
use crate::av1::encoder::types::*;
use crate::platform::libm::llabs;
use crate::types::*;
use libc::memset;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct RestSearchCtxt {
    pub src: *const YV12_BUFFER_CONFIG,
    pub dst: *mut YV12_BUFFER_CONFIG,
    pub cm: *const AV1_COMMON,
    pub x: *const MACROBLOCK,
    pub plane: i32,
    pub plane_w: i32,
    pub plane_h: i32,
    pub rusi: *mut RestUnitSearchInfo,
    pub lpf_sf: *const LOOP_FILTER_SPEED_FEATURES,
    pub dgd_buffer: *mut u8,
    pub dgd_stride: i32,
    pub src_buffer: *const u8,
    pub src_stride: i32,
    pub sse: [i64; 3],
    pub skip_sgr_eval: u8,
    pub total_sse: [i64; 4],
    pub total_bits: [i64; 4],
    pub ref_wiener: WienerInfo,
    pub ref_sgrproj: SgrprojInfo,
    pub switchable_ref_wiener: WienerInfo,
    pub switchable_ref_sgrproj: SgrprojInfo,
    pub dgd_avg: *mut i16,
    pub src_avg: *mut i16,
}
pub type sse_part_extractor_type = Option<
    unsafe extern "C-unwind" fn(
        *const YV12_BUFFER_CONFIG,
        *const YV12_BUFFER_CONFIG,
        i32,
        i32,
        i32,
        i32,
    ) -> i64,
>;
pub type var_part_extractor_type =
    Option<unsafe extern "C-unwind" fn(*const YV12_BUFFER_CONFIG, i32, i32, i32, i32) -> u64>;
#[inline]
extern "C-unwind" fn clamp(value: i32, low: i32, high: i32) -> i32 {
    return if value < low {
        low
    } else if value > high {
        high
    } else {
        value
    };
}
static block_size_wide: [u8; 22] = [
    4, 4, 8, 8, 8, 16, 16, 16, 32, 32, 32, 64, 64, 64, 128, 128, 4, 16, 8, 32, 16, 64,
];
#[inline]
unsafe extern "C-unwind" fn set_default_sgrproj(sgrproj_info: *mut SgrprojInfo) {
    (*sgrproj_info).xqd[0] = (SGRPROJ_PRJ_MIN0 + SGRPROJ_PRJ_MAX0) / 2;
    (*sgrproj_info).xqd[1] = (SGRPROJ_PRJ_MIN1 + SGRPROJ_PRJ_MAX1) / 2;
}
#[inline]
unsafe extern "C-unwind" fn set_default_wiener(wiener_info: *mut WienerInfo) {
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
#[inline]
unsafe extern "C-unwind" fn av1_num_planes(cm: *const AV1_COMMON) -> i32 {
    return if (*(*cm).seq_params).monochrome as i32 != 0 {
        1
    } else {
        MAX_MB_PLANE
    };
}
#[inline]
unsafe extern "C-unwind" fn find_average(
    src: *const u8,
    h_start: i32,
    h_end: i32,
    v_start: i32,
    v_end: i32,
    stride: i32,
) -> u8 {
    let mut sum: u64 = 0 as u64;
    let mut i: i32 = v_start;
    while i < v_end {
        let mut j: i32 = h_start;
        while j < h_end {
            sum = sum.wrapping_add(*src.offset((i * stride + j) as isize) as u64);
            j += 1;
        }
        i += 1;
    }
    let avg: u64 = sum.wrapping_div(((v_end - v_start) * (h_end - h_start)) as u64);
    return avg as u8;
}
#[inline]
unsafe extern "C-unwind" fn find_average_highbd(
    src: *const u16,
    h_start: i32,
    h_end: i32,
    v_start: i32,
    v_end: i32,
    stride: i32,
) -> u16 {
    let mut sum: u64 = 0 as u64;
    let mut i: i32 = v_start;
    while i < v_end {
        let mut j: i32 = h_start;
        while j < h_end {
            sum = sum.wrapping_add(*src.offset((i * stride + j) as isize) as u64);
            j += 1;
        }
        i += 1;
    }
    let avg: u64 = sum.wrapping_div(((v_end - v_start) * (h_end - h_start)) as u64);
    return avg as u16;
}
pub const NUM_WIENER_ITERS: i32 = 5;
pub const DUAL_SGR_PENALTY_MULT: f64 = 0.01f64;
pub const WIENER_SGR_PENALTY_MULT: f64 = 0.005f64;
pub const WIENER_TAP_SCALE_FACTOR: i64 = (1 as i64) << 16;
pub const SGRPROJ_EP_GRP1_START_IDX: i32 = 0;
pub const SGRPROJ_EP_GRP1_END_IDX: i32 = 9;
pub const SGRPROJ_EP_GRP1_SEARCH_COUNT: i32 = 4;
pub const SGRPROJ_EP_GRP2_3_SEARCH_COUNT: i32 = 2;
static sgproj_ep_grp1_seed: [i32; 4] = [0, 3, 6, 9];
static sgproj_ep_grp2_3: [[i32; 14]; 2] = [
    [10, 10, 11, 11, 12, 12, 13, 13, 13, 13, -1, -1, -1, -1],
    [14, 14, 14, 14, 14, 14, 14, 15, 15, 15, 15, 15, 15, 15],
];
static sse_part_extractors: [sse_part_extractor_type; 6] = [
    Some(aom_get_y_sse_part),
    Some(aom_get_u_sse_part),
    Some(aom_get_v_sse_part),
    Some(aom_highbd_get_y_sse_part),
    Some(aom_highbd_get_u_sse_part),
    Some(aom_highbd_get_v_sse_part),
];
static var_part_extractors: [var_part_extractor_type; 6] = [
    Some(aom_get_y_var),
    Some(aom_get_u_var),
    Some(aom_get_v_var),
    Some(aom_highbd_get_y_var),
    Some(aom_highbd_get_u_var),
    Some(aom_highbd_get_v_var),
];
unsafe extern "C-unwind" fn sse_restoration_unit(
    limits: *const RestorationTileLimits,
    src: *const YV12_BUFFER_CONFIG,
    dst: *const YV12_BUFFER_CONFIG,
    plane: i32,
    highbd: i32,
) -> i64 {
    return (sse_part_extractors[(3 * highbd + plane) as usize])
        .expect("non-null function pointer")(
        src,
        dst,
        (*limits).h_start,
        (*limits).h_end - (*limits).h_start,
        (*limits).v_start,
        (*limits).v_end - (*limits).v_start,
    );
}
unsafe extern "C-unwind" fn var_restoration_unit(
    limits: *const RestorationTileLimits,
    src: *const YV12_BUFFER_CONFIG,
    plane: i32,
    highbd: i32,
) -> u64 {
    return (var_part_extractors[(3 * highbd + plane) as usize])
        .expect("non-null function pointer")(
        src,
        (*limits).h_start,
        (*limits).h_end - (*limits).h_start,
        (*limits).v_start,
        (*limits).v_end - (*limits).v_start,
    );
}
#[inline]
unsafe extern "C-unwind" fn rsc_on_tile(priv_0: *mut core::ffi::c_void) {
    let rsc: *mut RestSearchCtxt = priv_0 as *mut RestSearchCtxt;
    set_default_wiener(&raw mut (*rsc).ref_wiener);
    set_default_sgrproj(&raw mut (*rsc).ref_sgrproj);
    set_default_wiener(&raw mut (*rsc).switchable_ref_wiener);
    set_default_sgrproj(&raw mut (*rsc).switchable_ref_sgrproj);
}
#[inline]
unsafe extern "C-unwind" fn reset_rsc(rsc: *mut RestSearchCtxt) {
    memset(
        ((*rsc).total_sse).as_mut_ptr() as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<[i64; 4]>() as usize,
    );
    memset(
        ((*rsc).total_bits).as_mut_ptr() as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<[i64; 4]>() as usize,
    );
}
#[inline]
unsafe extern "C-unwind" fn init_rsc(
    src: *const YV12_BUFFER_CONFIG,
    cm: *const AV1_COMMON,
    x: *const MACROBLOCK,
    lpf_sf: *const LOOP_FILTER_SPEED_FEATURES,
    plane: i32,
    rusi: *mut RestUnitSearchInfo,
    dst: *mut YV12_BUFFER_CONFIG,
    rsc: *mut RestSearchCtxt,
) {
    (*rsc).src = src;
    (*rsc).dst = dst;
    (*rsc).cm = cm;
    (*rsc).x = x;
    (*rsc).plane = plane;
    (*rsc).rusi = rusi;
    (*rsc).lpf_sf = lpf_sf;
    let dgd: *const YV12_BUFFER_CONFIG = &raw mut (*(*cm).cur_frame).buf;
    let is_uv: i32 = (plane != AOM_PLANE_Y) as i32;
    let mut plane_w: i32 = 0;
    let mut plane_h: i32 = 0;
    av1_get_upsampled_plane_size(
        cm as *const AV1Common,
        is_uv,
        &raw mut plane_w,
        &raw mut plane_h,
    );
    if cfg!(debug_assertions) as i32 != 0
        && !(plane_w == (*src).c2rust_unnamed_1.crop_widths[is_uv as usize])
    {
        crate::platform::ferrisma_assert_fail(
            b"plane_w == src->crop_widths[is_uv]\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/pickrst.c\0" as *const u8 as *const core::ffi::c_char,
            192 as u32,
            (::core::mem::transmute::<[u8; 9], [core::ffi::c_char; 9]>(*b"init_rsc\0")).as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0
        && !(plane_h == (*src).c2rust_unnamed_2.crop_heights[is_uv as usize])
    {
        crate::platform::ferrisma_assert_fail(
            b"plane_h == src->crop_heights[is_uv]\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/pickrst.c\0" as *const u8 as *const core::ffi::c_char,
            193 as u32,
            (::core::mem::transmute::<[u8; 9], [core::ffi::c_char; 9]>(*b"init_rsc\0")).as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0
        && !((*src).c2rust_unnamed_1.crop_widths[is_uv as usize]
            == (*dgd).c2rust_unnamed_1.crop_widths[is_uv as usize])
    {
        crate::platform::ferrisma_assert_fail(
            b"src->crop_widths[is_uv] == dgd->crop_widths[is_uv]\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/pickrst.c\0" as *const u8 as *const core::ffi::c_char,
            194 as u32,
            (::core::mem::transmute::<[u8; 9], [core::ffi::c_char; 9]>(*b"init_rsc\0")).as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0
        && !((*src).c2rust_unnamed_2.crop_heights[is_uv as usize]
            == (*dgd).c2rust_unnamed_2.crop_heights[is_uv as usize])
    {
        crate::platform::ferrisma_assert_fail(
            b"src->crop_heights[is_uv] == dgd->crop_heights[is_uv]\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/pickrst.c\0" as *const u8 as *const core::ffi::c_char,
            195 as u32,
            (::core::mem::transmute::<[u8; 9], [core::ffi::c_char; 9]>(*b"init_rsc\0")).as_ptr(),
        );
    } else {
    };
    (*rsc).plane_w = plane_w;
    (*rsc).plane_h = plane_h;
    (*rsc).src_buffer = (*src).c2rust_unnamed_4.buffers[plane as usize];
    (*rsc).src_stride = (*src).c2rust_unnamed_3.strides[is_uv as usize];
    (*rsc).dgd_buffer = (*dgd).c2rust_unnamed_4.buffers[plane as usize];
    (*rsc).dgd_stride = (*dgd).c2rust_unnamed_3.strides[is_uv as usize];
}
unsafe extern "C-unwind" fn try_restoration_unit(
    rsc: *const RestSearchCtxt,
    limits: *const RestorationTileLimits,
    rui: *const RestorationUnitInfo,
) -> i64 {
    let cm: *const AV1_COMMON = (*rsc).cm;
    let plane: i32 = (*rsc).plane;
    let is_uv: i32 = (plane > 0) as i32;
    let rsi: *const RestorationInfo =
        &*((*cm).rst_info).as_ptr().offset(plane as isize) as *const RestorationInfo;
    let mut rlbs: RestorationLineBuffers = RestorationLineBuffers {
        tmp_save_above: [[0; 392]; 3],
        tmp_save_below: [[0; 392]; 3],
    };
    let bit_depth: i32 = (*(*cm).seq_params).bit_depth as i32;
    let highbd: i32 = (*(*cm).seq_params).use_highbitdepth as i32;
    let fts: *const YV12_BUFFER_CONFIG = &raw mut (*(*cm).cur_frame).buf;
    let optimized_lr: i32 = 0;
    av1_loop_restoration_filter_unit(
        limits,
        rui,
        &(*rsi).boundaries,
        &raw mut rlbs,
        (*rsc).plane_w,
        (*rsc).plane_h,
        (is_uv != 0 && (*(*cm).seq_params).subsampling_x != 0) as i32,
        (is_uv != 0 && (*(*cm).seq_params).subsampling_y != 0) as i32,
        highbd,
        bit_depth,
        (*fts).c2rust_unnamed_4.buffers[plane as usize],
        (*fts).c2rust_unnamed_3.strides[is_uv as usize],
        (*(*rsc).dst).c2rust_unnamed_4.buffers[plane as usize],
        (*(*rsc).dst).c2rust_unnamed_3.strides[is_uv as usize],
        (*cm).rst_tmpbuf,
        optimized_lr,
        (*cm).error,
    );
    return sse_restoration_unit(limits, (*rsc).src, (*rsc).dst, plane, highbd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_lowbd_pixel_proj_error_c"
)]
pub unsafe extern "C-unwind" fn av1_lowbd_pixel_proj_error_c(
    src8: *const u8,
    width: i32,
    height: i32,
    src_stride: i32,
    dat8: *const u8,
    dat_stride: i32,
    mut flt0: *mut i32,
    flt0_stride: i32,
    mut flt1: *mut i32,
    flt1_stride: i32,
    xq: *mut i32,
    params: *const sgr_params_type,
) -> i64 {
    let mut i: i32 = 0;
    let mut j: i32 = 0;
    let mut src: *const u8 = src8;
    let mut dat: *const u8 = dat8;
    let mut err: i64 = 0 as i64;
    if (*params).r[0] > 0 && (*params).r[1] > 0 {
        i = 0;
        while i < height {
            j = 0;
            while j < width {
                if cfg!(debug_assertions) as i32 != 0
                    && !(*flt1.offset(j as isize) < 1 << 15
                        && *flt1.offset(j as isize) > -(1 << 15))
                {
                    crate::platform::ferrisma_assert_fail(
                        b"flt1[j] < (1 << 15) && flt1[j] > -(1 << 15)\0" as *const u8
                            as *const core::ffi::c_char,
                        b"upstream/aom/av1/encoder/pickrst.c\0" as *const u8
                            as *const core::ffi::c_char,
                        244 as u32,
                        (::core::mem::transmute::<[u8; 29], [core::ffi::c_char; 29]>(
                            *b"av1_lowbd_pixel_proj_error_c\0",
                        ))
                        .as_ptr(),
                    );
                } else {
                };
                if cfg!(debug_assertions) as i32 != 0
                    && !(*flt0.offset(j as isize) < 1 << 15
                        && *flt0.offset(j as isize) > -(1 << 15))
                {
                    crate::platform::ferrisma_assert_fail(
                        b"flt0[j] < (1 << 15) && flt0[j] > -(1 << 15)\0" as *const u8
                            as *const core::ffi::c_char,
                        b"upstream/aom/av1/encoder/pickrst.c\0" as *const u8
                            as *const core::ffi::c_char,
                        245 as u32,
                        (::core::mem::transmute::<[u8; 29], [core::ffi::c_char; 29]>(
                            *b"av1_lowbd_pixel_proj_error_c\0",
                        ))
                        .as_ptr(),
                    );
                } else {
                };
                let u: i32 = ((*dat.offset(j as isize) as i32) << SGRPROJ_RST_BITS) as i32;
                let mut v: i32 = u << SGRPROJ_PRJ_BITS;
                v = (v as i32
                    + (*xq.offset(0) * (*flt0.offset(j as isize) - u)
                        + *xq.offset(1) * (*flt1.offset(j as isize) - u))
                        as i32) as i32;
                let e: i32 = (v + (1 << 4 + 7 >> 1) >> 4 + 7) - *src.offset(j as isize) as i32;
                err += e as i64 * e as i64;
                j += 1;
            }
            dat = dat.offset(dat_stride as isize);
            src = src.offset(src_stride as isize);
            flt0 = flt0.offset(flt0_stride as isize);
            flt1 = flt1.offset(flt1_stride as isize);
            i += 1;
        }
    } else if (*params).r[0] > 0 {
        i = 0;
        while i < height {
            j = 0;
            while j < width {
                if cfg!(debug_assertions) as i32 != 0
                    && !(*flt0.offset(j as isize) < 1 << 15
                        && *flt0.offset(j as isize) > -(1 << 15))
                {
                    crate::platform::ferrisma_assert_fail(
                        b"flt0[j] < (1 << 15) && flt0[j] > -(1 << 15)\0" as *const u8
                            as *const core::ffi::c_char,
                        b"upstream/aom/av1/encoder/pickrst.c\0" as *const u8
                            as *const core::ffi::c_char,
                        261 as u32,
                        (::core::mem::transmute::<[u8; 29], [core::ffi::c_char; 29]>(
                            *b"av1_lowbd_pixel_proj_error_c\0",
                        ))
                        .as_ptr(),
                    );
                } else {
                };
                let u_0: i32 = ((*dat.offset(j as isize) as i32) << SGRPROJ_RST_BITS) as i32;
                let mut v_0: i32 = u_0 << SGRPROJ_PRJ_BITS;
                v_0 =
                    (v_0 as i32 + (*xq.offset(0) * (*flt0.offset(j as isize) - u_0)) as i32) as i32;
                let e_0: i32 = (v_0 + (1 << 4 + 7 >> 1) >> 4 + 7) - *src.offset(j as isize) as i32;
                err += e_0 as i64 * e_0 as i64;
                j += 1;
            }
            dat = dat.offset(dat_stride as isize);
            src = src.offset(src_stride as isize);
            flt0 = flt0.offset(flt0_stride as isize);
            i += 1;
        }
    } else if (*params).r[1] > 0 {
        i = 0;
        while i < height {
            j = 0;
            while j < width {
                if cfg!(debug_assertions) as i32 != 0
                    && !(*flt1.offset(j as isize) < 1 << 15
                        && *flt1.offset(j as isize) > -(1 << 15))
                {
                    crate::platform::ferrisma_assert_fail(
                        b"flt1[j] < (1 << 15) && flt1[j] > -(1 << 15)\0" as *const u8
                            as *const core::ffi::c_char,
                        b"upstream/aom/av1/encoder/pickrst.c\0" as *const u8
                            as *const core::ffi::c_char,
                        276 as u32,
                        (::core::mem::transmute::<[u8; 29], [core::ffi::c_char; 29]>(
                            *b"av1_lowbd_pixel_proj_error_c\0",
                        ))
                        .as_ptr(),
                    );
                } else {
                };
                let u_1: i32 = ((*dat.offset(j as isize) as i32) << SGRPROJ_RST_BITS) as i32;
                let mut v_1: i32 = u_1 << SGRPROJ_PRJ_BITS;
                v_1 =
                    (v_1 as i32 + (*xq.offset(1) * (*flt1.offset(j as isize) - u_1)) as i32) as i32;
                let e_1: i32 = (v_1 + (1 << 4 + 7 >> 1) >> 4 + 7) - *src.offset(j as isize) as i32;
                err += e_1 as i64 * e_1 as i64;
                j += 1;
            }
            dat = dat.offset(dat_stride as isize);
            src = src.offset(src_stride as isize);
            flt1 = flt1.offset(flt1_stride as isize);
            i += 1;
        }
    } else {
        i = 0;
        while i < height {
            j = 0;
            while j < width {
                let e_2: i32 = *dat.offset(j as isize) as i32 - *src.offset(j as isize) as i32;
                err += e_2 as i64 * e_2 as i64;
                j += 1;
            }
            dat = dat.offset(dat_stride as isize);
            src = src.offset(src_stride as isize);
            i += 1;
        }
    }
    return err;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_highbd_pixel_proj_error_c"
)]
pub unsafe extern "C-unwind" fn av1_highbd_pixel_proj_error_c(
    src8: *const u8,
    width: i32,
    height: i32,
    src_stride: i32,
    dat8: *const u8,
    dat_stride: i32,
    mut flt0: *mut i32,
    flt0_stride: i32,
    mut flt1: *mut i32,
    flt1_stride: i32,
    xq: *mut i32,
    params: *const sgr_params_type,
) -> i64 {
    let mut src: *const u16 = ((src8 as usize) << 1) as *mut u16;
    let mut dat: *const u16 = ((dat8 as usize) << 1) as *mut u16;
    let mut i: i32 = 0;
    let mut j: i32 = 0;
    let mut err: i64 = 0 as i64;
    let half: i32 = 1 << SGRPROJ_RST_BITS + SGRPROJ_PRJ_BITS - 1;
    if (*params).r[0] > 0 && (*params).r[1] > 0 {
        let xq0: i32 = *xq.offset(0);
        let xq1: i32 = *xq.offset(1);
        i = 0;
        while i < height {
            j = 0;
            while j < width {
                let d: i32 = *dat.offset(j as isize) as i32;
                let s: i32 = *src.offset(j as isize) as i32;
                let u: i32 = d << SGRPROJ_RST_BITS;
                let v0: i32 = *flt0.offset(j as isize) - u;
                let v1: i32 = *flt1.offset(j as isize) - u;
                let mut v: i32 = half;
                v = (v as i32 + (xq0 as i32 * v0) as i32) as i32;
                v = (v as i32 + (xq1 as i32 * v1) as i32) as i32;
                let e: i32 = (v >> SGRPROJ_RST_BITS + SGRPROJ_PRJ_BITS) + d - s;
                err += e as i64 * e as i64;
                j += 1;
            }
            dat = dat.offset(dat_stride as isize);
            flt0 = flt0.offset(flt0_stride as isize);
            flt1 = flt1.offset(flt1_stride as isize);
            src = src.offset(src_stride as isize);
            i += 1;
        }
    } else if (*params).r[0] > 0 || (*params).r[1] > 0 {
        let mut exq: i32 = 0;
        let mut flt: *mut i32 = 0 as *mut i32;
        let mut flt_stride: i32 = 0;
        if (*params).r[0] > 0 {
            exq = *xq.offset(0);
            flt = flt0;
            flt_stride = flt0_stride;
        } else {
            exq = *xq.offset(1);
            flt = flt1;
            flt_stride = flt1_stride;
        }
        i = 0;
        while i < height {
            j = 0;
            while j < width {
                let d_0: i32 = *dat.offset(j as isize) as i32;
                let s_0: i32 = *src.offset(j as isize) as i32;
                let u_0: i32 = d_0 << SGRPROJ_RST_BITS;
                let mut v_0: i32 = half;
                v_0 = (v_0 as i32 + (exq as i32 * (*flt.offset(j as isize) - u_0)) as i32) as i32;
                let e_0: i32 = (v_0 >> SGRPROJ_RST_BITS + SGRPROJ_PRJ_BITS) + d_0 - s_0;
                err += e_0 as i64 * e_0 as i64;
                j += 1;
            }
            dat = dat.offset(dat_stride as isize);
            flt = flt.offset(flt_stride as isize);
            src = src.offset(src_stride as isize);
            i += 1;
        }
    } else {
        i = 0;
        while i < height {
            j = 0;
            while j < width {
                let d_1: i32 = *dat.offset(j as isize) as i32;
                let s_1: i32 = *src.offset(j as isize) as i32;
                let e_1: i32 = d_1 - s_1;
                err += e_1 as i64 * e_1 as i64;
                j += 1;
            }
            dat = dat.offset(dat_stride as isize);
            src = src.offset(src_stride as isize);
            i += 1;
        }
    }
    return err;
}
unsafe extern "C-unwind" fn get_pixel_proj_error(
    src8: *const u8,
    width: i32,
    height: i32,
    src_stride: i32,
    dat8: *const u8,
    dat_stride: i32,
    use_highbitdepth: i32,
    flt0: *mut i32,
    flt0_stride: i32,
    flt1: *mut i32,
    flt1_stride: i32,
    xqd: *mut i32,
    params: *const sgr_params_type,
) -> i64 {
    let mut xq: [i32; 2] = [0; 2];
    av1_decode_xq(xqd, xq.as_mut_ptr(), params);
    if use_highbitdepth != 0 {
        return av1_highbd_pixel_proj_error_c(
            src8,
            width,
            height,
            src_stride,
            dat8,
            dat_stride,
            flt0,
            flt0_stride,
            flt1,
            flt1_stride,
            xq.as_mut_ptr(),
            params,
        );
    } else {
        return av1_lowbd_pixel_proj_error_c(
            src8,
            width,
            height,
            src_stride,
            dat8,
            dat_stride,
            flt0,
            flt0_stride,
            flt1,
            flt1_stride,
            xq.as_mut_ptr(),
            params,
        );
    };
}
unsafe extern "C-unwind" fn finer_search_pixel_proj_error(
    src8: *const u8,
    width: i32,
    height: i32,
    src_stride: i32,
    dat8: *const u8,
    dat_stride: i32,
    use_highbitdepth: i32,
    flt0: *mut i32,
    flt0_stride: i32,
    flt1: *mut i32,
    flt1_stride: i32,
    start_step: i32,
    xqd: *mut i32,
    params: *const sgr_params_type,
) -> i64 {
    let mut err: i64 = get_pixel_proj_error(
        src8,
        width,
        height,
        src_stride,
        dat8,
        dat_stride,
        use_highbitdepth,
        flt0,
        flt0_stride,
        flt1,
        flt1_stride,
        xqd,
        params,
    );
    let mut err2: i64 = 0;
    let tap_min: [i32; 2] = [SGRPROJ_PRJ_MIN0, SGRPROJ_PRJ_MIN1];
    let tap_max: [i32; 2] = [SGRPROJ_PRJ_MAX0, SGRPROJ_PRJ_MAX1];
    let mut s: i32 = start_step;
    while s >= 1 {
        let mut p: i32 = 0;
        while p < 2 {
            if !((*params).r[0] == 0 && p == 0 || (*params).r[1] == 0 && p == 1) {
                let mut skip: i32 = 0;
                while *xqd.offset(p as isize) - s >= tap_min[p as usize] {
                    *xqd.offset(p as isize) -= s;
                    err2 = get_pixel_proj_error(
                        src8,
                        width,
                        height,
                        src_stride,
                        dat8,
                        dat_stride,
                        use_highbitdepth,
                        flt0,
                        flt0_stride,
                        flt1,
                        flt1_stride,
                        xqd,
                        params,
                    );
                    if err2 > err {
                        *xqd.offset(p as isize) += s;
                        break;
                    } else {
                        err = err2;
                        skip = 1;
                        if !(s == start_step) {
                            break;
                        }
                    }
                }
                if skip != 0 {
                    break;
                }
                while *xqd.offset(p as isize) + s <= tap_max[p as usize] {
                    *xqd.offset(p as isize) += s;
                    err2 = get_pixel_proj_error(
                        src8,
                        width,
                        height,
                        src_stride,
                        dat8,
                        dat_stride,
                        use_highbitdepth,
                        flt0,
                        flt0_stride,
                        flt1,
                        flt1_stride,
                        xqd,
                        params,
                    );
                    if err2 > err {
                        *xqd.offset(p as isize) -= s;
                        break;
                    } else {
                        err = err2;
                        if !(s == start_step) {
                            break;
                        }
                    }
                }
            }
            p += 1;
        }
        s >>= 1;
    }
    return err;
}
extern "C-unwind" fn signed_rounded_divide(dividend: i64, divisor: i64) -> i64 {
    if dividend < 0 as i64 {
        return (dividend - divisor / 2 as i64) / divisor;
    } else {
        return (dividend + divisor / 2 as i64) / divisor;
    };
}
#[inline]
unsafe extern "C-unwind" fn calc_proj_params_r0_r1_c(
    src8: *const u8,
    width: i32,
    height: i32,
    src_stride: i32,
    dat8: *const u8,
    dat_stride: i32,
    flt0: *mut i32,
    flt0_stride: i32,
    flt1: *mut i32,
    flt1_stride: i32,
    H: *mut [i64; 2],
    C: *mut i64,
) {
    let size: i32 = width * height;
    let src: *const u8 = src8;
    let dat: *const u8 = dat8;
    let mut i: i32 = 0;
    while i < height {
        let mut j: i32 = 0;
        while j < width {
            let u: i32 =
                ((*dat.offset((i * dat_stride + j) as isize) as i32) << SGRPROJ_RST_BITS) as i32;
            let s: i32 = ((*src.offset((i * src_stride + j) as isize) as i32) << SGRPROJ_RST_BITS)
                as i32
                - u;
            let f1: i32 = *flt0.offset((i * flt0_stride + j) as isize) - u;
            let f2: i32 = *flt1.offset((i * flt1_stride + j) as isize) - u;
            (*H.offset(0))[0] += f1 as i64 * f1 as i64;
            (*H.offset(1))[1] += f2 as i64 * f2 as i64;
            (*H.offset(0))[1] += f1 as i64 * f2 as i64;
            *C.offset(0) += f1 as i64 * s as i64;
            *C.offset(1) += f2 as i64 * s as i64;
            j += 1;
        }
        i += 1;
    }
    (*H.offset(0))[0] /= size as i64;
    (*H.offset(0))[1] /= size as i64;
    (*H.offset(1))[1] /= size as i64;
    (*H.offset(1))[0] = (*H.offset(0))[1];
    *C.offset(0) /= size as i64;
    *C.offset(1) /= size as i64;
}
#[inline]
unsafe extern "C-unwind" fn calc_proj_params_r0_r1_high_bd_c(
    src8: *const u8,
    width: i32,
    height: i32,
    src_stride: i32,
    dat8: *const u8,
    dat_stride: i32,
    flt0: *mut i32,
    flt0_stride: i32,
    flt1: *mut i32,
    flt1_stride: i32,
    H: *mut [i64; 2],
    C: *mut i64,
) {
    let size: i32 = width * height;
    let src: *const u16 = ((src8 as usize) << 1) as *mut u16;
    let dat: *const u16 = ((dat8 as usize) << 1) as *mut u16;
    let mut i: i32 = 0;
    while i < height {
        let mut j: i32 = 0;
        while j < width {
            let u: i32 =
                ((*dat.offset((i * dat_stride + j) as isize) as i32) << SGRPROJ_RST_BITS) as i32;
            let s: i32 = ((*src.offset((i * src_stride + j) as isize) as i32) << SGRPROJ_RST_BITS)
                as i32
                - u;
            let f1: i32 = *flt0.offset((i * flt0_stride + j) as isize) - u;
            let f2: i32 = *flt1.offset((i * flt1_stride + j) as isize) - u;
            (*H.offset(0))[0] += f1 as i64 * f1 as i64;
            (*H.offset(1))[1] += f2 as i64 * f2 as i64;
            (*H.offset(0))[1] += f1 as i64 * f2 as i64;
            *C.offset(0) += f1 as i64 * s as i64;
            *C.offset(1) += f2 as i64 * s as i64;
            j += 1;
        }
        i += 1;
    }
    (*H.offset(0))[0] /= size as i64;
    (*H.offset(0))[1] /= size as i64;
    (*H.offset(1))[1] /= size as i64;
    (*H.offset(1))[0] = (*H.offset(0))[1];
    *C.offset(0) /= size as i64;
    *C.offset(1) /= size as i64;
}
#[inline]
unsafe extern "C-unwind" fn calc_proj_params_r0_c(
    src8: *const u8,
    width: i32,
    height: i32,
    src_stride: i32,
    dat8: *const u8,
    dat_stride: i32,
    flt0: *mut i32,
    flt0_stride: i32,
    H: *mut [i64; 2],
    C: *mut i64,
) {
    let size: i32 = width * height;
    let src: *const u8 = src8;
    let dat: *const u8 = dat8;
    let mut i: i32 = 0;
    while i < height {
        let mut j: i32 = 0;
        while j < width {
            let u: i32 =
                ((*dat.offset((i * dat_stride + j) as isize) as i32) << SGRPROJ_RST_BITS) as i32;
            let s: i32 = ((*src.offset((i * src_stride + j) as isize) as i32) << SGRPROJ_RST_BITS)
                as i32
                - u;
            let f1: i32 = *flt0.offset((i * flt0_stride + j) as isize) - u;
            (*H.offset(0))[0] += f1 as i64 * f1 as i64;
            *C.offset(0) += f1 as i64 * s as i64;
            j += 1;
        }
        i += 1;
    }
    (*H.offset(0))[0] /= size as i64;
    *C.offset(0) /= size as i64;
}
#[inline]
unsafe extern "C-unwind" fn calc_proj_params_r0_high_bd_c(
    src8: *const u8,
    width: i32,
    height: i32,
    src_stride: i32,
    dat8: *const u8,
    dat_stride: i32,
    flt0: *mut i32,
    flt0_stride: i32,
    H: *mut [i64; 2],
    C: *mut i64,
) {
    let size: i32 = width * height;
    let src: *const u16 = ((src8 as usize) << 1) as *mut u16;
    let dat: *const u16 = ((dat8 as usize) << 1) as *mut u16;
    let mut i: i32 = 0;
    while i < height {
        let mut j: i32 = 0;
        while j < width {
            let u: i32 =
                ((*dat.offset((i * dat_stride + j) as isize) as i32) << SGRPROJ_RST_BITS) as i32;
            let s: i32 = ((*src.offset((i * src_stride + j) as isize) as i32) << SGRPROJ_RST_BITS)
                as i32
                - u;
            let f1: i32 = *flt0.offset((i * flt0_stride + j) as isize) - u;
            (*H.offset(0))[0] += f1 as i64 * f1 as i64;
            *C.offset(0) += f1 as i64 * s as i64;
            j += 1;
        }
        i += 1;
    }
    (*H.offset(0))[0] /= size as i64;
    *C.offset(0) /= size as i64;
}
#[inline]
unsafe extern "C-unwind" fn calc_proj_params_r1_c(
    src8: *const u8,
    width: i32,
    height: i32,
    src_stride: i32,
    dat8: *const u8,
    dat_stride: i32,
    flt1: *mut i32,
    flt1_stride: i32,
    H: *mut [i64; 2],
    C: *mut i64,
) {
    let size: i32 = width * height;
    let src: *const u8 = src8;
    let dat: *const u8 = dat8;
    let mut i: i32 = 0;
    while i < height {
        let mut j: i32 = 0;
        while j < width {
            let u: i32 =
                ((*dat.offset((i * dat_stride + j) as isize) as i32) << SGRPROJ_RST_BITS) as i32;
            let s: i32 = ((*src.offset((i * src_stride + j) as isize) as i32) << SGRPROJ_RST_BITS)
                as i32
                - u;
            let f2: i32 = *flt1.offset((i * flt1_stride + j) as isize) - u;
            (*H.offset(1))[1] += f2 as i64 * f2 as i64;
            *C.offset(1) += f2 as i64 * s as i64;
            j += 1;
        }
        i += 1;
    }
    (*H.offset(1))[1] /= size as i64;
    *C.offset(1) /= size as i64;
}
#[inline]
unsafe extern "C-unwind" fn calc_proj_params_r1_high_bd_c(
    src8: *const u8,
    width: i32,
    height: i32,
    src_stride: i32,
    dat8: *const u8,
    dat_stride: i32,
    flt1: *mut i32,
    flt1_stride: i32,
    H: *mut [i64; 2],
    C: *mut i64,
) {
    let size: i32 = width * height;
    let src: *const u16 = ((src8 as usize) << 1) as *mut u16;
    let dat: *const u16 = ((dat8 as usize) << 1) as *mut u16;
    let mut i: i32 = 0;
    while i < height {
        let mut j: i32 = 0;
        while j < width {
            let u: i32 =
                ((*dat.offset((i * dat_stride + j) as isize) as i32) << SGRPROJ_RST_BITS) as i32;
            let s: i32 = ((*src.offset((i * src_stride + j) as isize) as i32) << SGRPROJ_RST_BITS)
                as i32
                - u;
            let f2: i32 = *flt1.offset((i * flt1_stride + j) as isize) - u;
            (*H.offset(1))[1] += f2 as i64 * f2 as i64;
            *C.offset(1) += f2 as i64 * s as i64;
            j += 1;
        }
        i += 1;
    }
    (*H.offset(1))[1] /= size as i64;
    *C.offset(1) /= size as i64;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_calc_proj_params_c"
)]
pub unsafe extern "C-unwind" fn av1_calc_proj_params_c(
    src8: *const u8,
    width: i32,
    height: i32,
    src_stride: i32,
    dat8: *const u8,
    dat_stride: i32,
    flt0: *mut i32,
    flt0_stride: i32,
    flt1: *mut i32,
    flt1_stride: i32,
    H: *mut [i64; 2],
    C: *mut i64,
    params: *const sgr_params_type,
) {
    if (*params).r[0] > 0 && (*params).r[1] > 0 {
        calc_proj_params_r0_r1_c(
            src8,
            width,
            height,
            src_stride,
            dat8,
            dat_stride,
            flt0,
            flt0_stride,
            flt1,
            flt1_stride,
            H,
            C,
        );
    } else if (*params).r[0] > 0 {
        calc_proj_params_r0_c(
            src8,
            width,
            height,
            src_stride,
            dat8,
            dat_stride,
            flt0,
            flt0_stride,
            H,
            C,
        );
    } else if (*params).r[1] > 0 {
        calc_proj_params_r1_c(
            src8,
            width,
            height,
            src_stride,
            dat8,
            dat_stride,
            flt1,
            flt1_stride,
            H,
            C,
        );
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_calc_proj_params_high_bd_c"
)]
pub unsafe extern "C-unwind" fn av1_calc_proj_params_high_bd_c(
    src8: *const u8,
    width: i32,
    height: i32,
    src_stride: i32,
    dat8: *const u8,
    dat_stride: i32,
    flt0: *mut i32,
    flt0_stride: i32,
    flt1: *mut i32,
    flt1_stride: i32,
    H: *mut [i64; 2],
    C: *mut i64,
    params: *const sgr_params_type,
) {
    if (*params).r[0] > 0 && (*params).r[1] > 0 {
        calc_proj_params_r0_r1_high_bd_c(
            src8,
            width,
            height,
            src_stride,
            dat8,
            dat_stride,
            flt0,
            flt0_stride,
            flt1,
            flt1_stride,
            H,
            C,
        );
    } else if (*params).r[0] > 0 {
        calc_proj_params_r0_high_bd_c(
            src8,
            width,
            height,
            src_stride,
            dat8,
            dat_stride,
            flt0,
            flt0_stride,
            H,
            C,
        );
    } else if (*params).r[1] > 0 {
        calc_proj_params_r1_high_bd_c(
            src8,
            width,
            height,
            src_stride,
            dat8,
            dat_stride,
            flt1,
            flt1_stride,
            H,
            C,
        );
    }
}
#[inline]
unsafe extern "C-unwind" fn get_proj_subspace(
    src8: *const u8,
    width: i32,
    height: i32,
    src_stride: i32,
    dat8: *const u8,
    dat_stride: i32,
    use_highbitdepth: i32,
    flt0: *mut i32,
    flt0_stride: i32,
    flt1: *mut i32,
    flt1_stride: i32,
    xq: *mut i32,
    params: *const sgr_params_type,
) {
    let mut H: [[i64; 2]; 2] = [[0 as i64, 0 as i64], [0 as i64, 0 as i64]];
    let mut C: [i64; 2] = [0 as i64, 0 as i64];
    *xq.offset(0) = 0;
    *xq.offset(1) = 0;
    if use_highbitdepth == 0 {
        if width & 0x7 == 0 {
            av1_calc_proj_params_c(
                src8,
                width,
                height,
                src_stride,
                dat8,
                dat_stride,
                flt0,
                flt0_stride,
                flt1,
                flt1_stride,
                H.as_mut_ptr(),
                C.as_mut_ptr(),
                params,
            );
        } else {
            av1_calc_proj_params_c(
                src8,
                width,
                height,
                src_stride,
                dat8,
                dat_stride,
                flt0,
                flt0_stride,
                flt1,
                flt1_stride,
                H.as_mut_ptr(),
                C.as_mut_ptr(),
                params,
            );
        }
    } else if width & 0x7 == 0 {
        av1_calc_proj_params_high_bd_c(
            src8,
            width,
            height,
            src_stride,
            dat8,
            dat_stride,
            flt0,
            flt0_stride,
            flt1,
            flt1_stride,
            H.as_mut_ptr(),
            C.as_mut_ptr(),
            params,
        );
    } else {
        av1_calc_proj_params_high_bd_c(
            src8,
            width,
            height,
            src_stride,
            dat8,
            dat_stride,
            flt0,
            flt0_stride,
            flt1,
            flt1_stride,
            H.as_mut_ptr(),
            C.as_mut_ptr(),
            params,
        );
    }
    if (*params).r[0] == 0 {
        let Det: i64 = H[1][1];
        if Det == 0 as i64 {
            return;
        }
        *xq.offset(0) = 0;
        *xq.offset(1) = signed_rounded_divide(C[1] * (1 << SGRPROJ_PRJ_BITS) as i64, Det) as i32;
    } else if (*params).r[1] == 0 {
        let Det_0: i64 = H[0][0];
        if Det_0 == 0 as i64 {
            return;
        }
        *xq.offset(0) = signed_rounded_divide(C[0] * (1 << SGRPROJ_PRJ_BITS) as i64, Det_0) as i32;
        *xq.offset(1) = 0;
    } else {
        let Det_1: i64 = H[0][0] * H[1][1] - H[0][1] * H[1][0];
        if Det_1 == 0 as i64 {
            return;
        }
        let div1: i64 = H[1][1] * C[0] - H[0][1] * C[1];
        if div1 > 0 as i64 && (i64::MAX as i64 / (1 << SGRPROJ_PRJ_BITS) as i64) < div1
            || div1 < 0 as i64 && i64::MIN as i64 / (1 << SGRPROJ_PRJ_BITS) as i64 > div1
        {
            *xq.offset(0) =
                signed_rounded_divide(div1, Det_1 / (1 << SGRPROJ_PRJ_BITS) as i64) as i32;
        } else {
            *xq.offset(0) =
                signed_rounded_divide(div1 * (1 << SGRPROJ_PRJ_BITS) as i64, Det_1) as i32;
        }
        let div2: i64 = H[0][0] * C[1] - H[1][0] * C[0];
        if div2 > 0 as i64 && (i64::MAX as i64 / (1 << SGRPROJ_PRJ_BITS) as i64) < div2
            || div2 < 0 as i64 && i64::MIN as i64 / (1 << SGRPROJ_PRJ_BITS) as i64 > div2
        {
            *xq.offset(1) =
                signed_rounded_divide(div2, Det_1 / (1 << SGRPROJ_PRJ_BITS) as i64) as i32;
        } else {
            *xq.offset(1) =
                signed_rounded_divide(div2 * (1 << SGRPROJ_PRJ_BITS) as i64, Det_1) as i32;
        }
    };
}
#[inline]
unsafe extern "C-unwind" fn encode_xq(xq: *mut i32, xqd: *mut i32, params: *const sgr_params_type) {
    if (*params).r[0] == 0 {
        *xqd.offset(0) = 0;
        *xqd.offset(1) = clamp(
            (1 << SGRPROJ_PRJ_BITS) - *xq.offset(1),
            SGRPROJ_PRJ_MIN1,
            SGRPROJ_PRJ_MAX1,
        );
    } else if (*params).r[1] == 0 {
        *xqd.offset(0) = clamp(*xq.offset(0), SGRPROJ_PRJ_MIN0, SGRPROJ_PRJ_MAX0);
        *xqd.offset(1) = clamp(
            (1 << SGRPROJ_PRJ_BITS) - *xqd.offset(0),
            SGRPROJ_PRJ_MIN1,
            SGRPROJ_PRJ_MAX1,
        );
    } else {
        *xqd.offset(0) = clamp(*xq.offset(0), SGRPROJ_PRJ_MIN0, SGRPROJ_PRJ_MAX0);
        *xqd.offset(1) = clamp(
            (1 << SGRPROJ_PRJ_BITS) - *xqd.offset(0) - *xq.offset(1),
            SGRPROJ_PRJ_MIN1,
            SGRPROJ_PRJ_MAX1,
        );
    };
}
#[inline]
unsafe extern "C-unwind" fn apply_sgr(
    sgr_params_idx: i32,
    dat8: *const u8,
    width: i32,
    height: i32,
    dat_stride: i32,
    use_highbd: i32,
    bit_depth: i32,
    pu_width: i32,
    pu_height: i32,
    flt0: *mut i32,
    flt1: *mut i32,
    flt_stride: i32,
    error_info: *mut aom_internal_error_info,
) {
    let mut i: i32 = 0;
    while i < height {
        let h: i32 = if pu_height < height - i {
            pu_height
        } else {
            height - i
        };
        let flt0_row: *mut i32 = flt0.offset((i * flt_stride) as isize);
        let flt1_row: *mut i32 = flt1.offset((i * flt_stride) as isize);
        let dat8_row: *const u8 = dat8.offset((i * dat_stride) as isize);
        let mut j: i32 = 0;
        while j < width {
            let w: i32 = if pu_width < width - j {
                pu_width
            } else {
                width - j
            };
            if av1_selfguided_restoration.expect("non-null function pointer")(
                dat8_row.offset(j as isize),
                w,
                h,
                dat_stride,
                flt0_row.offset(j as isize),
                flt1_row.offset(j as isize),
                flt_stride,
                sgr_params_idx,
                bit_depth,
                use_highbd,
            ) != 0
            {
                aom_internal_error(
                    error_info,
                    AOM_CODEC_MEM_ERROR,
                    b"Error allocating buffer in av1_selfguided_restoration\0" as *const u8
                        as *const core::ffi::c_char,
                );
            }
            j += pu_width;
        }
        i += pu_height;
    }
}
#[inline]
unsafe extern "C-unwind" fn compute_sgrproj_err(
    dat8: *const u8,
    width: i32,
    height: i32,
    dat_stride: i32,
    src8: *const u8,
    src_stride: i32,
    use_highbitdepth: i32,
    bit_depth: i32,
    pu_width: i32,
    pu_height: i32,
    ep: i32,
    flt0: *mut i32,
    flt1: *mut i32,
    flt_stride: i32,
    exqd: *mut i32,
    err: *mut i64,
    error_info: *mut aom_internal_error_info,
) {
    let mut exq: [i32; 2] = [0; 2];
    apply_sgr(
        ep,
        dat8,
        width,
        height,
        dat_stride,
        use_highbitdepth,
        bit_depth,
        pu_width,
        pu_height,
        flt0,
        flt1,
        flt_stride,
        error_info,
    );
    let params: *const sgr_params_type =
        &*av1_sgr_params.as_ptr().offset(ep as isize) as *const sgr_params_type;
    get_proj_subspace(
        src8,
        width,
        height,
        src_stride,
        dat8,
        dat_stride,
        use_highbitdepth,
        flt0,
        flt_stride,
        flt1,
        flt_stride,
        exq.as_mut_ptr(),
        params,
    );
    encode_xq(exq.as_mut_ptr(), exqd, params);
    *err = finer_search_pixel_proj_error(
        src8,
        width,
        height,
        src_stride,
        dat8,
        dat_stride,
        use_highbitdepth,
        flt0,
        flt_stride,
        flt1,
        flt_stride,
        2,
        exqd,
        params,
    );
}
#[inline]
unsafe extern "C-unwind" fn get_best_error(
    besterr: *mut i64,
    err: i64,
    exqd: *const i32,
    bestxqd: *mut i32,
    bestep: *mut i32,
    ep: i32,
) {
    if *besterr == -1 as i64 || err < *besterr {
        *bestep = ep;
        *besterr = err;
        *bestxqd.offset(0) = *exqd.offset(0);
        *bestxqd.offset(1) = *exqd.offset(1);
    }
}
unsafe extern "C-unwind" fn search_selfguided_restoration(
    dat8: *const u8,
    width: i32,
    height: i32,
    dat_stride: i32,
    src8: *const u8,
    src_stride: i32,
    use_highbitdepth: i32,
    bit_depth: i32,
    pu_width: i32,
    pu_height: i32,
    rstbuf: *mut i32,
    enable_sgr_ep_pruning: i32,
    error_info: *mut aom_internal_error_info,
) -> SgrprojInfo {
    let flt0: *mut i32 = rstbuf;
    let flt1: *mut i32 = flt0.offset(RESTORATION_UNITPELS_MAX as isize);
    let mut ep: i32 = 0;
    let mut idx: i32 = 0;
    let mut bestep: i32 = 0;
    let mut besterr: i64 = -1 as i64;
    let mut exqd: [i32; 2] = [0; 2];
    let mut bestxqd: [i32; 2] = [0, 0];
    let flt_stride: i32 = (width + 7 & !(7)) + 8;
    if cfg!(debug_assertions) as i32 != 0 && !(pu_width == 64 >> 1 || pu_width == 64) {
        crate::platform::ferrisma_assert_fail(
            b"pu_width == (RESTORATION_PROC_UNIT_SIZE >> 1) || pu_width == RESTORATION_PROC_UNIT_SIZE\0"
                as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/pickrst.c\0" as *const u8
                as *const core::ffi::c_char,
            830 as u32,
            (::core::mem::transmute::<
                [u8; 30],
                [core::ffi::c_char; 30],
            >(*b"search_selfguided_restoration\0"))
                .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(pu_height == 64 >> 1 || pu_height == 64) {
        crate::platform::ferrisma_assert_fail(
            b"pu_height == (RESTORATION_PROC_UNIT_SIZE >> 1) || pu_height == RESTORATION_PROC_UNIT_SIZE\0"
                as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/pickrst.c\0" as *const u8
                as *const core::ffi::c_char,
            832 as u32,
            (::core::mem::transmute::<
                [u8; 30],
                [core::ffi::c_char; 30],
            >(*b"search_selfguided_restoration\0"))
                .as_ptr(),
        );
    } else {
    };
    if enable_sgr_ep_pruning == 0 {
        ep = 0;
        while ep < SGRPROJ_PARAMS {
            let mut err: i64 = 0;
            compute_sgrproj_err(
                dat8,
                width,
                height,
                dat_stride,
                src8,
                src_stride,
                use_highbitdepth,
                bit_depth,
                pu_width,
                pu_height,
                ep,
                flt0,
                flt1,
                flt_stride,
                exqd.as_mut_ptr(),
                &raw mut err,
                error_info,
            );
            get_best_error(
                &raw mut besterr,
                err,
                exqd.as_mut_ptr(),
                bestxqd.as_mut_ptr(),
                &raw mut bestep,
                ep,
            );
            ep += 1;
        }
    } else {
        idx = 0;
        while idx < SGRPROJ_EP_GRP1_SEARCH_COUNT {
            ep = sgproj_ep_grp1_seed[idx as usize];
            let mut err_0: i64 = 0;
            compute_sgrproj_err(
                dat8,
                width,
                height,
                dat_stride,
                src8,
                src_stride,
                use_highbitdepth,
                bit_depth,
                pu_width,
                pu_height,
                ep,
                flt0,
                flt1,
                flt_stride,
                exqd.as_mut_ptr(),
                &raw mut err_0,
                error_info,
            );
            get_best_error(
                &raw mut besterr,
                err_0,
                exqd.as_mut_ptr(),
                bestxqd.as_mut_ptr(),
                &raw mut bestep,
                ep,
            );
            idx += 1;
        }
        if enable_sgr_ep_pruning < 2 {
            let bestep_ref: i32 = bestep;
            ep = bestep_ref - 1;
            while ep < bestep_ref + 2 {
                if !(ep < SGRPROJ_EP_GRP1_START_IDX || ep > SGRPROJ_EP_GRP1_END_IDX) {
                    let mut err_1: i64 = 0;
                    compute_sgrproj_err(
                        dat8,
                        width,
                        height,
                        dat_stride,
                        src8,
                        src_stride,
                        use_highbitdepth,
                        bit_depth,
                        pu_width,
                        pu_height,
                        ep,
                        flt0,
                        flt1,
                        flt_stride,
                        exqd.as_mut_ptr(),
                        &raw mut err_1,
                        error_info,
                    );
                    get_best_error(
                        &raw mut besterr,
                        err_1,
                        exqd.as_mut_ptr(),
                        bestxqd.as_mut_ptr(),
                        &raw mut bestep,
                        ep,
                    );
                }
                ep += 2;
            }
            idx = 0;
            while idx < SGRPROJ_EP_GRP2_3_SEARCH_COUNT {
                ep = sgproj_ep_grp2_3[idx as usize][bestep as usize];
                let mut err_2: i64 = 0;
                compute_sgrproj_err(
                    dat8,
                    width,
                    height,
                    dat_stride,
                    src8,
                    src_stride,
                    use_highbitdepth,
                    bit_depth,
                    pu_width,
                    pu_height,
                    ep,
                    flt0,
                    flt1,
                    flt_stride,
                    exqd.as_mut_ptr(),
                    &raw mut err_2,
                    error_info,
                );
                get_best_error(
                    &raw mut besterr,
                    err_2,
                    exqd.as_mut_ptr(),
                    bestxqd.as_mut_ptr(),
                    &raw mut bestep,
                    ep,
                );
                idx += 1;
            }
        }
    }
    let mut ret: SgrprojInfo = SgrprojInfo { ep: 0, xqd: [0; 2] };
    ret.ep = bestep;
    ret.xqd[0] = bestxqd[0];
    ret.xqd[1] = bestxqd[1];
    return ret;
}
unsafe extern "C-unwind" fn count_sgrproj_bits(
    sgrproj_info: *mut SgrprojInfo,
    ref_sgrproj_info: *mut SgrprojInfo,
) -> i32 {
    let mut bits: i32 = SGRPROJ_PARAMS_BITS;
    let params: *const sgr_params_type =
        &*av1_sgr_params.as_ptr().offset((*sgrproj_info).ep as isize) as *const sgr_params_type;
    if (*params).r[0] > 0 {
        bits += aom_count_primitive_refsubexpfin(
            (SGRPROJ_PRJ_MAX0 - SGRPROJ_PRJ_MIN0 + 1) as u16,
            SGRPROJ_PRJ_SUBEXP_K as u16,
            ((*ref_sgrproj_info).xqd[0] - SGRPROJ_PRJ_MIN0) as u16,
            ((*sgrproj_info).xqd[0] - SGRPROJ_PRJ_MIN0) as u16,
        );
    }
    if (*params).r[1] > 0 {
        bits += aom_count_primitive_refsubexpfin(
            (SGRPROJ_PRJ_MAX1 - SGRPROJ_PRJ_MIN1 + 1) as u16,
            SGRPROJ_PRJ_SUBEXP_K as u16,
            ((*ref_sgrproj_info).xqd[1] - SGRPROJ_PRJ_MIN1) as u16,
            ((*sgrproj_info).xqd[1] - SGRPROJ_PRJ_MIN1) as u16,
        );
    }
    return bits;
}
#[inline]
unsafe extern "C-unwind" fn search_sgrproj(
    limits: *const RestorationTileLimits,
    rest_unit_idx: i32,
    priv_0: *mut core::ffi::c_void,
    tmpbuf: *mut i32,
    rlbs: *mut RestorationLineBuffers,
    error_info: *mut aom_internal_error_info,
) {
    let rsc: *mut RestSearchCtxt = priv_0 as *mut RestSearchCtxt;
    let rusi: *mut RestUnitSearchInfo =
        &raw mut *((*rsc).rusi).offset(rest_unit_idx as isize) as *mut RestUnitSearchInfo;
    let x: *const MACROBLOCK = (*rsc).x;
    let cm: *const AV1_COMMON = (*rsc).cm;
    let highbd: i32 = (*(*cm).seq_params).use_highbitdepth as i32;
    let bit_depth: i32 = (*(*cm).seq_params).bit_depth as i32;
    let bits_none: i64 = (*x).mode_costs.sgrproj_restore_cost[0] as i64;
    if (*rsc).skip_sgr_eval != 0 {
        (*rsc).total_bits[RESTORE_SGRPROJ as i32 as usize] += bits_none;
        (*rsc).total_sse[RESTORE_SGRPROJ as i32 as usize] +=
            (*rsc).sse[RESTORE_NONE as i32 as usize];
        (*rusi).best_rtype[(RESTORE_SGRPROJ as i32 - 1) as usize] = RESTORE_NONE;
        (*rsc).sse[RESTORE_SGRPROJ as i32 as usize] = i64::MAX as i64;
        return;
    }
    let dgd_start: *mut u8 = ((*rsc).dgd_buffer)
        .offset(((*limits).v_start * (*rsc).dgd_stride) as isize)
        .offset((*limits).h_start as isize);
    let src_start: *const u8 = ((*rsc).src_buffer)
        .offset(((*limits).v_start * (*rsc).src_stride) as isize)
        .offset((*limits).h_start as isize);
    let is_uv: i32 = ((*rsc).plane > 0) as i32;
    let ss_x: i32 = (is_uv != 0 && (*(*cm).seq_params).subsampling_x != 0) as i32;
    let ss_y: i32 = (is_uv != 0 && (*(*cm).seq_params).subsampling_y != 0) as i32;
    let procunit_width: i32 = RESTORATION_PROC_UNIT_SIZE >> ss_x;
    let procunit_height: i32 = RESTORATION_PROC_UNIT_SIZE >> ss_y;
    (*rusi).sgrproj = search_selfguided_restoration(
        dgd_start,
        (*limits).h_end - (*limits).h_start,
        (*limits).v_end - (*limits).v_start,
        (*rsc).dgd_stride,
        src_start,
        (*rsc).src_stride,
        highbd,
        bit_depth,
        procunit_width,
        procunit_height,
        tmpbuf,
        (*(*rsc).lpf_sf).enable_sgr_ep_pruning,
        error_info,
    );
    let mut rui: RestorationUnitInfo = RestorationUnitInfo {
        restoration_type: RESTORE_NONE,
        wiener_info: WienerInfo {
            __aom_align_vfilter: [],
            __aom_align_hfilter: [],
            vfilter: [0; 8],
            hfilter: [0; 8],
        },
        sgrproj_info: SgrprojInfo { ep: 0, xqd: [0; 2] },
    };
    rui.restoration_type = RESTORE_SGRPROJ;
    rui.sgrproj_info = (*rusi).sgrproj;
    (*rsc).sse[RESTORE_SGRPROJ as i32 as usize] = try_restoration_unit(rsc, limits, &raw mut rui);
    let bits_sgr: i64 = ((*x).mode_costs.sgrproj_restore_cost[1]
        + (count_sgrproj_bits(&raw mut (*rusi).sgrproj, &raw mut (*rsc).ref_sgrproj)
            << AV1_PROB_COST_SHIFT)) as i64;
    let cost_none: f64 = (bits_none >> 4) as f64 * (*x).rdmult as f64
        / (1 << AV1_PROB_COST_SHIFT) as f64
        + ((*rsc).sse[RESTORE_NONE as i32 as usize] >> 2 * (bit_depth - 8)) as f64
            * (1 << RDDIV_BITS) as f64;
    let mut cost_sgr: f64 = (bits_sgr >> 4) as f64 * (*x).rdmult as f64
        / (1 << AV1_PROB_COST_SHIFT) as f64
        + ((*rsc).sse[RESTORE_SGRPROJ as i32 as usize] >> 2 * (bit_depth - 8)) as f64
            * (1 << RDDIV_BITS) as f64;
    if (*rusi).sgrproj.ep < 10 {
        cost_sgr *=
            1 as f64 + DUAL_SGR_PENALTY_MULT * (*(*rsc).lpf_sf).dual_sgr_penalty_level as f64;
    }
    let rtype: RestorationType = (if cost_sgr < cost_none {
        RESTORE_SGRPROJ as i32
    } else {
        RESTORE_NONE as i32
    }) as RestorationType;
    (*rusi).best_rtype[(RESTORE_SGRPROJ as i32 - 1) as usize] = rtype;
    (*rsc).total_sse[RESTORE_SGRPROJ as i32 as usize] += (*rsc).sse[rtype as usize];
    (*rsc).total_bits[RESTORE_SGRPROJ as i32 as usize] += if cost_sgr < cost_none {
        bits_sgr
    } else {
        bits_none
    };
    if cost_sgr < cost_none {
        (*rsc).ref_sgrproj = (*rusi).sgrproj;
    }
}
unsafe extern "C-unwind" fn acc_stat_one_line(
    dgd: *const u8,
    src: *const u8,
    dgd_stride: i32,
    h_start: i32,
    h_end: i32,
    avg: u8,
    wiener_halfwin: i32,
    wiener_win2: i32,
    M_int32: *mut i32,
    H_int32: *mut i32,
    count: i32,
) {
    let mut j: i32 = 0;
    let mut k: i32 = 0;
    let mut l: i32 = 0;
    let mut Y: [i16; 49] = [0; 49];
    j = h_start;
    while j < h_end {
        let X: i16 = (*src.offset(j as isize) as i16 as i32 - avg as i16 as i32) as i16;
        let mut idx: i32 = 0;
        k = -wiener_halfwin;
        while k <= wiener_halfwin {
            l = -wiener_halfwin;
            while l <= wiener_halfwin {
                Y[idx as usize] = (*dgd.offset(((count + l) * dgd_stride + (j + k)) as isize) as i16
                    as i32
                    - avg as i16 as i32) as i16;
                idx += 1;
                l += 1;
            }
            k += 1;
        }
        if cfg!(debug_assertions) as i32 != 0 && !(idx == wiener_win2) {
            crate::platform::ferrisma_assert_fail(
                b"idx == wiener_win2\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/pickrst.c\0" as *const u8 as *const core::ffi::c_char,
                991 as u32,
                (::core::mem::transmute::<[u8; 18], [core::ffi::c_char; 18]>(
                    *b"acc_stat_one_line\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        k = 0;
        while k < wiener_win2 {
            let fresh0 = &raw mut *M_int32.offset(k as isize);
            *fresh0 = (*fresh0 as i32 + (Y[k as usize] as i32 * X as i32) as i32) as i32;
            l = k;
            while l < wiener_win2 {
                let fresh1 = &raw mut *H_int32.offset((k * wiener_win2 + l) as isize);
                *fresh1 =
                    (*fresh1 as i32 + (Y[k as usize] as i32 * Y[l as usize] as i32) as i32) as i32;
                l += 1;
            }
            k += 1;
        }
        j += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_compute_stats_c")]
pub unsafe extern "C-unwind" fn av1_compute_stats_c(
    wiener_win: i32,
    dgd: *const u8,
    src: *const u8,
    dgd_avg: *mut i16,
    src_avg: *mut i16,
    h_start: i32,
    h_end: i32,
    v_start: i32,
    v_end: i32,
    dgd_stride: i32,
    src_stride: i32,
    M: *mut i64,
    H: *mut i64,
    use_downsampled_wiener_stats: i32,
) {
    let mut i: i32 = 0;
    let mut k: i32 = 0;
    let mut l: i32 = 0;
    let wiener_win2: i32 = wiener_win * wiener_win;
    let wiener_halfwin: i32 = wiener_win >> 1;
    let avg: u8 = find_average(dgd, h_start, h_end, v_start, v_end, dgd_stride);
    let mut M_row: [i32; 49] = [0; 49];
    let mut H_row: [i32; 2401] = [0; 2401];
    let mut downsample_factor: i32 = if use_downsampled_wiener_stats != 0 {
        WIENER_STATS_DOWNSAMPLE_FACTOR
    } else {
        1
    };
    memset(
        M as *mut core::ffi::c_void,
        0,
        (::core::mem::size_of::<i64>() as usize).wrapping_mul(wiener_win2 as usize),
    );
    memset(
        H as *mut core::ffi::c_void,
        0,
        (::core::mem::size_of::<i64>() as usize)
            .wrapping_mul(wiener_win2 as usize)
            .wrapping_mul(wiener_win2 as usize),
    );
    i = v_start;
    while i < v_end {
        if use_downsampled_wiener_stats != 0 && v_end - i < WIENER_STATS_DOWNSAMPLE_FACTOR {
            downsample_factor = v_end - i;
        }
        memset(
            M_row.as_mut_ptr() as *mut core::ffi::c_void,
            0,
            (::core::mem::size_of::<i32>() as usize).wrapping_mul(WIENER_WIN2 as usize),
        );
        memset(
            H_row.as_mut_ptr() as *mut core::ffi::c_void,
            0,
            (::core::mem::size_of::<i32>() as usize)
                .wrapping_mul(WIENER_WIN2 as usize)
                .wrapping_mul(WIENER_WIN2 as usize),
        );
        acc_stat_one_line(
            dgd,
            src.offset((i * src_stride) as isize),
            dgd_stride,
            h_start,
            h_end,
            avg,
            wiener_halfwin,
            wiener_win2,
            M_row.as_mut_ptr(),
            H_row.as_mut_ptr(),
            i,
        );
        k = 0;
        while k < wiener_win2 {
            *M.offset(k as isize) += M_row[k as usize] as i64 * downsample_factor as i64;
            l = k;
            while l < wiener_win2 {
                *H.offset((k * wiener_win2 + l) as isize) +=
                    H_row[(k * wiener_win2 + l) as usize] as i64 * downsample_factor as i64;
                l += 1;
            }
            k += 1;
        }
        i = i + downsample_factor;
    }
    k = 0;
    while k < wiener_win2 {
        l = k + 1;
        while l < wiener_win2 {
            *H.offset((l * wiener_win2 + k) as isize) = *H.offset((k * wiener_win2 + l) as isize);
            l += 1;
        }
        k += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_compute_stats_highbd_c"
)]
pub unsafe extern "C-unwind" fn av1_compute_stats_highbd_c(
    wiener_win: i32,
    dgd8: *const u8,
    src8: *const u8,
    dgd_avg: *mut i16,
    src_avg: *mut i16,
    h_start: i32,
    h_end: i32,
    v_start: i32,
    v_end: i32,
    dgd_stride: i32,
    src_stride: i32,
    M: *mut i64,
    H: *mut i64,
    bit_depth: aom_bit_depth_t,
) {
    let mut i: i32 = 0;
    let mut j: i32 = 0;
    let mut k: i32 = 0;
    let mut l: i32 = 0;
    let mut Y: [i32; 49] = [0; 49];
    let wiener_win2: i32 = wiener_win * wiener_win;
    let wiener_halfwin: i32 = wiener_win >> 1;
    let src: *const u16 = ((src8 as usize) << 1) as *mut u16;
    let dgd: *const u16 = ((dgd8 as usize) << 1) as *mut u16;
    let avg: u16 = find_average_highbd(dgd, h_start, h_end, v_start, v_end, dgd_stride);
    let mut bit_depth_divider: u8 = 1 as u8;
    if bit_depth as u32 == AOM_BITS_12 as i32 as u32 {
        bit_depth_divider = 16 as u8;
    } else if bit_depth as u32 == AOM_BITS_10 as i32 as u32 {
        bit_depth_divider = 4 as u8;
    }
    memset(
        M as *mut core::ffi::c_void,
        0,
        (::core::mem::size_of::<i64>() as usize).wrapping_mul(wiener_win2 as usize),
    );
    memset(
        H as *mut core::ffi::c_void,
        0,
        (::core::mem::size_of::<i64>() as usize)
            .wrapping_mul(wiener_win2 as usize)
            .wrapping_mul(wiener_win2 as usize),
    );
    i = v_start;
    while i < v_end {
        j = h_start;
        while j < h_end {
            let X: i32 = *src.offset((i * src_stride + j) as isize) as i32 - avg as i32;
            let mut idx: i32 = 0;
            k = -wiener_halfwin;
            while k <= wiener_halfwin {
                l = -wiener_halfwin;
                while l <= wiener_halfwin {
                    Y[idx as usize] =
                        *dgd.offset(((i + l) * dgd_stride + (j + k)) as isize) as i32 - avg as i32;
                    idx += 1;
                    l += 1;
                }
                k += 1;
            }
            if cfg!(debug_assertions) as i32 != 0 && !(idx == wiener_win2) {
                crate::platform::ferrisma_assert_fail(
                    b"idx == wiener_win2\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/pickrst.c\0" as *const u8
                        as *const core::ffi::c_char,
                    1091 as u32,
                    (::core::mem::transmute::<[u8; 27], [core::ffi::c_char; 27]>(
                        *b"av1_compute_stats_highbd_c\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            k = 0;
            while k < wiener_win2 {
                *M.offset(k as isize) += Y[k as usize] as i64 * X as i64;
                l = k;
                while l < wiener_win2 {
                    *H.offset((k * wiener_win2 + l) as isize) +=
                        Y[k as usize] as i64 * Y[l as usize] as i64;
                    l += 1;
                }
                k += 1;
            }
            j += 1;
        }
        i += 1;
    }
    k = 0;
    while k < wiener_win2 {
        *M.offset(k as isize) /= bit_depth_divider as i64;
        *H.offset((k * wiener_win2 + k) as isize) /= bit_depth_divider as i64;
        l = k + 1;
        while l < wiener_win2 {
            *H.offset((k * wiener_win2 + l) as isize) /= bit_depth_divider as i64;
            *H.offset((l * wiener_win2 + k) as isize) = *H.offset((k * wiener_win2 + l) as isize);
            l += 1;
        }
        k += 1;
    }
}
#[inline]
extern "C-unwind" fn wrap_index(i: i32, wiener_win: i32) -> i32 {
    let wiener_halfwin1: i32 = (wiener_win >> 1) + 1;
    return if i >= wiener_halfwin1 {
        wiener_win - 1 - i
    } else {
        i
    };
}
#[inline]
unsafe extern "C-unwind" fn split_wiener_filter_coefficients(
    wiener_win: i32,
    w: *const i32,
    w1: *mut i32,
    w2: *mut i32,
) {
    let mut i: i32 = 0;
    while i < wiener_win {
        *w1.offset(i as isize) = (*w.offset(i as isize) as i64 / WIENER_TAP_SCALE_FACTOR) as i32;
        *w2.offset(i as isize) = (*w.offset(i as isize) as i64
            - *w1.offset(i as isize) as i64 * WIENER_TAP_SCALE_FACTOR)
            as i32;
        if cfg!(debug_assertions) as i32 != 0
            && !(*w.offset(i as isize) as i64
                == *w1.offset(i as isize) as i64 * ((1 as i64) << 16)
                    + *w2.offset(i as isize) as i64)
        {
            crate::platform::ferrisma_assert_fail(
                b"w[i] == w1[i] * WIENER_TAP_SCALE_FACTOR + w2[i]\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/pickrst.c\0" as *const u8 as *const core::ffi::c_char,
                1127 as u32,
                (::core::mem::transmute::<[u8; 33], [core::ffi::c_char; 33]>(
                    *b"split_wiener_filter_coefficients\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        i += 1;
    }
}
#[inline]
extern "C-unwind" fn multiply_and_scale(x: i64, w1: i32, w2: i32) -> i64 {
    let y: i64 = x * w1 as i64 + x * w2 as i64 / WIENER_TAP_SCALE_FACTOR;
    return y;
}
unsafe extern "C-unwind" fn linsolve_wiener(
    n: i32,
    A: *mut i64,
    stride: i32,
    b: *mut i64,
    x: *mut i64,
) -> i32 {
    let mut k: i32 = 0;
    while k < n - 1 {
        let mut i: i32 = n - 1;
        while i > k {
            if llabs(*A.offset(((i - 1) * stride + k) as isize))
                < llabs(*A.offset((i * stride + k) as isize))
            {
                let mut j: i32 = 0;
                while j < n {
                    let c: i64 = *A.offset((i * stride + j) as isize);
                    *A.offset((i * stride + j) as isize) =
                        *A.offset(((i - 1) * stride + j) as isize);
                    *A.offset(((i - 1) * stride + j) as isize) = c;
                    j += 1;
                }
                let c_0: i64 = *b.offset(i as isize);
                *b.offset(i as isize) = *b.offset((i - 1) as isize);
                *b.offset((i - 1) as isize) = c_0;
            }
            i -= 1;
        }
        let mut max_abs_akj: i64 = 0 as i64;
        let mut j_0: i32 = 0;
        while j_0 < n {
            let abs_akj: i64 = llabs(*A.offset((k * stride + j_0) as isize)) as i64;
            if abs_akj > max_abs_akj {
                max_abs_akj = abs_akj;
            }
            j_0 += 1;
        }
        let scale_threshold: i32 = 1 << 22;
        if max_abs_akj < scale_threshold as i64 {
            let mut i_0: i32 = k;
            while i_0 < n - 1 {
                if *A.offset((k * stride + k) as isize) == 0 as i64 {
                    return 0;
                }
                let c_1: i64 = *A.offset(((i_0 + 1) * stride + k) as isize);
                let cd: i64 = *A.offset((k * stride + k) as isize);
                let mut j_1: i32 = 0;
                while j_1 < n {
                    *A.offset(((i_0 + 1) * stride + j_1) as isize) -=
                        *A.offset((k * stride + j_1) as isize) * c_1 / cd;
                    j_1 += 1;
                }
                *b.offset((i_0 + 1) as isize) -= c_1 * *b.offset(k as isize) / cd;
                i_0 += 1;
            }
        } else {
            let mut i_1: i32 = k;
            while i_1 < n - 1 {
                if *A.offset((k * stride + k) as isize) == 0 as i64 {
                    return 0;
                }
                let c_2: f64 = *A.offset(((i_1 + 1) * stride + k) as isize) as f64;
                let cd_0: f64 = *A.offset((k * stride + k) as isize) as f64;
                let mut j_2: i32 = 0;
                while j_2 < n {
                    *A.offset(((i_1 + 1) * stride + j_2) as isize) -=
                        (*A.offset((k * stride + j_2) as isize) as f64 * c_2 / cd_0) as i64;
                    j_2 += 1;
                }
                *b.offset((i_1 + 1) as isize) -= (c_2 * *b.offset(k as isize) as f64 / cd_0) as i64;
                i_1 += 1;
            }
        }
        k += 1;
    }
    let mut i_2: i32 = n - 1;
    while i_2 >= 0 {
        if *A.offset((i_2 * stride + i_2) as isize) == 0 as i64 {
            return 0;
        }
        let mut c_3: i64 = 0 as i64;
        let mut j_3: i32 = i_2 + 1;
        while j_3 <= n - 1 {
            c_3 += *A.offset((i_2 * stride + j_3) as isize) * *x.offset(j_3 as isize)
                / WIENER_TAP_SCALE_FACTOR;
            j_3 += 1;
        }
        *x.offset(i_2 as isize) = WIENER_TAP_SCALE_FACTOR * (*b.offset(i_2 as isize) - c_3)
            / *A.offset((i_2 * stride + i_2) as isize);
        i_2 -= 1;
    }
    return 1;
}
#[inline]
unsafe extern "C-unwind" fn update_a_sep_sym(
    wiener_win: i32,
    Mc: *mut *mut i64,
    Hc: *mut *mut i64,
    a: *mut i32,
    b: *const i32,
) {
    let mut i: i32 = 0;
    let mut j: i32 = 0;
    let mut S: [i64; 7] = [0; 7];
    let mut A: [i64; 4] = [0; 4];
    let mut B: [i64; 16] = [0; 16];
    let mut b1: [i32; 7] = [0; 7];
    let mut b2: [i32; 7] = [0; 7];
    let wiener_win2: i32 = wiener_win * wiener_win;
    let wiener_halfwin1: i32 = (wiener_win >> 1) + 1;
    memset(
        A.as_mut_ptr() as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<[i64; 4]>() as usize,
    );
    memset(
        B.as_mut_ptr() as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<[i64; 16]>() as usize,
    );
    i = 0;
    while i < wiener_win {
        j = 0;
        while j < wiener_win {
            let jj: i32 = wrap_index(j, wiener_win) as i32;
            A[jj as usize] += *(*Mc.offset(i as isize)).offset(j as isize)
                * *b.offset(i as isize) as i64
                / WIENER_TAP_SCALE_FACTOR;
            j += 1;
        }
        i += 1;
    }
    split_wiener_filter_coefficients(wiener_win, b, b1.as_mut_ptr(), b2.as_mut_ptr());
    i = 0;
    while i < wiener_win {
        j = 0;
        while j < wiener_win {
            let mut k: i32 = 0;
            let mut l: i32 = 0;
            k = 0;
            while k < wiener_win {
                let kk: i32 = wrap_index(k, wiener_win) as i32;
                l = 0;
                while l < wiener_win {
                    let ll: i32 = wrap_index(l, wiener_win) as i32;
                    let x: i64 = *(*Hc.offset((j * wiener_win + i) as isize))
                        .offset((k * wiener_win2 + l) as isize)
                        * *b.offset(i as isize) as i64
                        / WIENER_TAP_SCALE_FACTOR;
                    B[(ll * wiener_halfwin1 + kk) as usize] +=
                        multiply_and_scale(x, b1[j as usize], b2[j as usize]);
                    l += 1;
                }
                k += 1;
            }
            j += 1;
        }
        i += 1;
    }
    i = 0;
    while i < wiener_halfwin1 - 1 {
        A[i as usize] -= A[(wiener_halfwin1 - 1) as usize] * 2 as i64
            + B[(i * wiener_halfwin1 + wiener_halfwin1 - 1) as usize]
            - 2 as i64
                * B[((wiener_halfwin1 - 1) * wiener_halfwin1 + (wiener_halfwin1 - 1)) as usize];
        i += 1;
    }
    i = 0;
    while i < wiener_halfwin1 - 1 {
        j = 0;
        while j < wiener_halfwin1 - 1 {
            B[(i * wiener_halfwin1 + j) as usize] -= 2 as i64
                * (B[(i * wiener_halfwin1 + (wiener_halfwin1 - 1)) as usize]
                    + B[((wiener_halfwin1 - 1) * wiener_halfwin1 + j) as usize]
                    - 2 as i64
                        * B[((wiener_halfwin1 - 1) * wiener_halfwin1 + (wiener_halfwin1 - 1))
                            as usize]);
            j += 1;
        }
        i += 1;
    }
    if linsolve_wiener(
        wiener_halfwin1 - 1,
        B.as_mut_ptr(),
        wiener_halfwin1,
        A.as_mut_ptr(),
        S.as_mut_ptr(),
    ) != 0
    {
        S[(wiener_halfwin1 - 1) as usize] = WIENER_TAP_SCALE_FACTOR;
        i = wiener_halfwin1;
        while i < wiener_win {
            S[i as usize] = S[(wiener_win - 1 - i) as usize];
            S[(wiener_halfwin1 - 1) as usize] -= 2 as i64 * S[i as usize];
            i += 1;
        }
        i = 0;
        while i < wiener_win {
            *a.offset(i as isize) = (if S[i as usize] < -(1 << (4 + 5 + 6) * 2 - 1) as i64 {
                -(1 << (4 + 5 + 6) * 2 - 1) as i64
            } else if S[i as usize] > ((1 << (4 + 5 + 6) * 2 - 1) - 1) as i64 {
                ((1 << (4 + 5 + 6) * 2 - 1) - 1) as i64
            } else {
                S[i as usize]
            }) as i32;
            i += 1;
        }
    }
}
#[inline]
unsafe extern "C-unwind" fn update_b_sep_sym(
    wiener_win: i32,
    Mc: *mut *mut i64,
    Hc: *mut *mut i64,
    a: *const i32,
    b: *mut i32,
) {
    let mut i: i32 = 0;
    let mut j: i32 = 0;
    let mut S: [i64; 7] = [0; 7];
    let mut A: [i64; 4] = [0; 4];
    let mut B: [i64; 16] = [0; 16];
    let mut a1: [i32; 7] = [0; 7];
    let mut a2: [i32; 7] = [0; 7];
    let wiener_win2: i32 = wiener_win * wiener_win;
    let wiener_halfwin1: i32 = (wiener_win >> 1) + 1;
    memset(
        A.as_mut_ptr() as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<[i64; 4]>() as usize,
    );
    memset(
        B.as_mut_ptr() as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<[i64; 16]>() as usize,
    );
    i = 0;
    while i < wiener_win {
        let ii: i32 = wrap_index(i, wiener_win) as i32;
        j = 0;
        while j < wiener_win {
            A[ii as usize] += *(*Mc.offset(i as isize)).offset(j as isize)
                * *a.offset(j as isize) as i64
                / WIENER_TAP_SCALE_FACTOR;
            j += 1;
        }
        i += 1;
    }
    split_wiener_filter_coefficients(wiener_win, a, a1.as_mut_ptr(), a2.as_mut_ptr());
    i = 0;
    while i < wiener_win {
        let ii_0: i32 = wrap_index(i, wiener_win) as i32;
        j = 0;
        while j < wiener_win {
            let jj: i32 = wrap_index(j, wiener_win) as i32;
            let mut k: i32 = 0;
            let mut l: i32 = 0;
            k = 0;
            while k < wiener_win {
                l = 0;
                while l < wiener_win {
                    let x: i64 = *(*Hc.offset((i * wiener_win + j) as isize))
                        .offset((k * wiener_win2 + l) as isize)
                        * *a.offset(k as isize) as i64
                        / WIENER_TAP_SCALE_FACTOR;
                    B[(jj * wiener_halfwin1 + ii_0) as usize] +=
                        multiply_and_scale(x, a1[l as usize], a2[l as usize]);
                    l += 1;
                }
                k += 1;
            }
            j += 1;
        }
        i += 1;
    }
    i = 0;
    while i < wiener_halfwin1 - 1 {
        A[i as usize] -= A[(wiener_halfwin1 - 1) as usize] * 2 as i64
            + B[(i * wiener_halfwin1 + wiener_halfwin1 - 1) as usize]
            - 2 as i64
                * B[((wiener_halfwin1 - 1) * wiener_halfwin1 + (wiener_halfwin1 - 1)) as usize];
        i += 1;
    }
    i = 0;
    while i < wiener_halfwin1 - 1 {
        j = 0;
        while j < wiener_halfwin1 - 1 {
            B[(i * wiener_halfwin1 + j) as usize] -= 2 as i64
                * (B[(i * wiener_halfwin1 + (wiener_halfwin1 - 1)) as usize]
                    + B[((wiener_halfwin1 - 1) * wiener_halfwin1 + j) as usize]
                    - 2 as i64
                        * B[((wiener_halfwin1 - 1) * wiener_halfwin1 + (wiener_halfwin1 - 1))
                            as usize]);
            j += 1;
        }
        i += 1;
    }
    if linsolve_wiener(
        wiener_halfwin1 - 1,
        B.as_mut_ptr(),
        wiener_halfwin1,
        A.as_mut_ptr(),
        S.as_mut_ptr(),
    ) != 0
    {
        S[(wiener_halfwin1 - 1) as usize] = WIENER_TAP_SCALE_FACTOR;
        i = wiener_halfwin1;
        while i < wiener_win {
            S[i as usize] = S[(wiener_win - 1 - i) as usize];
            S[(wiener_halfwin1 - 1) as usize] -= 2 as i64 * S[i as usize];
            i += 1;
        }
        i = 0;
        while i < wiener_win {
            *b.offset(i as isize) = (if S[i as usize] < -(1 << (4 + 5 + 6) * 2 - 1) as i64 {
                -(1 << (4 + 5 + 6) * 2 - 1) as i64
            } else if S[i as usize] > ((1 << (4 + 5 + 6) * 2 - 1) - 1) as i64 {
                ((1 << (4 + 5 + 6) * 2 - 1) - 1) as i64
            } else {
                S[i as usize]
            }) as i32;
            i += 1;
        }
    }
}
unsafe extern "C-unwind" fn wiener_decompose_sep_sym(
    wiener_win: i32,
    M: *mut i64,
    H: *mut i64,
    a: *mut i32,
    b: *mut i32,
) {
    static init_filt: [i32; 7] = [
        WIENER_FILT_TAP0_MIDV,
        WIENER_FILT_TAP1_MIDV,
        WIENER_FILT_TAP2_MIDV,
        WIENER_FILT_TAP3_MIDV,
        WIENER_FILT_TAP2_MIDV,
        WIENER_FILT_TAP1_MIDV,
        WIENER_FILT_TAP0_MIDV,
    ];
    let mut Hc: [*mut i64; 49] = [0 as *mut i64; 49];
    let mut Mc: [*mut i64; 7] = [0 as *mut i64; 7];
    let mut i: i32 = 0;
    let mut j: i32 = 0;
    let mut iter: i32 = 0;
    let plane_off: i32 = WIENER_WIN - wiener_win >> 1;
    let wiener_win2: i32 = wiener_win * wiener_win;
    i = 0;
    while i < wiener_win {
        let fresh2 = &raw mut *b.offset(i as isize);
        *fresh2 = (WIENER_TAP_SCALE_FACTOR / WIENER_FILT_STEP as i64
            * init_filt[(i + plane_off) as usize] as i64) as i32;
        *a.offset(i as isize) = *fresh2;
        i += 1;
    }
    i = 0;
    while i < wiener_win {
        Mc[i as usize] = M.offset((i * wiener_win) as isize);
        j = 0;
        while j < wiener_win {
            Hc[(i * wiener_win + j) as usize] = H
                .offset((i * wiener_win * wiener_win2) as isize)
                .offset((j * wiener_win) as isize);
            j += 1;
        }
        i += 1;
    }
    iter = 1;
    while iter < NUM_WIENER_ITERS {
        update_a_sep_sym(wiener_win, Mc.as_mut_ptr(), Hc.as_mut_ptr(), a, b);
        update_b_sep_sym(wiener_win, Mc.as_mut_ptr(), Hc.as_mut_ptr(), a, b);
        iter += 1;
    }
}
unsafe extern "C-unwind" fn compute_score(
    wiener_win: i32,
    M: *mut i64,
    H: *mut i64,
    vfilt: *mut i16,
    hfilt: *mut i16,
) -> i64 {
    let mut ab: [i32; 49] = [0; 49];
    let mut a: [i16; 7] = [0; 7];
    let mut b: [i16; 7] = [0; 7];
    let mut P: i64 = 0 as i64;
    let mut Q: i64 = 0 as i64;
    let mut iP: i64 = 0 as i64;
    let mut iQ: i64 = 0 as i64;
    let mut Score: i64 = 0;
    let mut iScore: i64 = 0;
    let mut i: i32 = 0;
    let mut k: i32 = 0;
    let mut l: i32 = 0;
    let plane_off: i32 = WIENER_WIN - wiener_win >> 1;
    let wiener_win2: i32 = wiener_win * wiener_win;
    b[WIENER_HALFWIN as usize] = WIENER_FILT_STEP as i16;
    a[WIENER_HALFWIN as usize] = b[WIENER_HALFWIN as usize];
    i = 0;
    while i < WIENER_HALFWIN {
        a[(WIENER_WIN - i - 1) as usize] = *vfilt.offset(i as isize);
        a[i as usize] = a[(WIENER_WIN - i - 1) as usize];
        b[(WIENER_WIN - i - 1) as usize] = *hfilt.offset(i as isize);
        b[i as usize] = b[(WIENER_WIN - i - 1) as usize];
        a[WIENER_HALFWIN as usize] =
            (a[WIENER_HALFWIN as usize] as i32 - 2 * a[i as usize] as i32) as i16;
        b[WIENER_HALFWIN as usize] =
            (b[WIENER_HALFWIN as usize] as i32 - 2 * b[i as usize] as i32) as i16;
        i += 1;
    }
    memset(
        ab.as_mut_ptr() as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<[i32; 49]>() as usize,
    );
    k = 0;
    while k < wiener_win {
        l = 0;
        while l < wiener_win {
            ab[(k * wiener_win + l) as usize] =
                (a[(l + plane_off) as usize] as i32 * b[(k + plane_off) as usize] as i32) as i32;
            l += 1;
        }
        k += 1;
    }
    k = 0;
    while k < wiener_win2 {
        P += ab[k as usize] as i64 * *M.offset(k as isize)
            / WIENER_FILT_STEP as i64
            / WIENER_FILT_STEP as i64;
        l = 0;
        while l < wiener_win2 {
            Q += ab[k as usize] as i64
                * *H.offset((k * wiener_win2 + l) as isize)
                * ab[l as usize] as i64
                / WIENER_FILT_STEP as i64
                / WIENER_FILT_STEP as i64
                / WIENER_FILT_STEP as i64
                / WIENER_FILT_STEP as i64;
            l += 1;
        }
        k += 1;
    }
    Score = Q - 2 as i64 * P;
    iP = *M.offset((wiener_win2 >> 1) as isize);
    iQ = *H.offset(((wiener_win2 >> 1) * wiener_win2 + (wiener_win2 >> 1)) as isize);
    iScore = iQ - 2 as i64 * iP;
    return Score - iScore;
}
#[inline]
unsafe extern "C-unwind" fn finalize_sym_filter(wiener_win: i32, f: *mut i32, fi: *mut i16) {
    let mut i: i32 = 0;
    let wiener_halfwin: i32 = wiener_win >> 1;
    i = 0;
    while i < wiener_halfwin {
        let dividend: i64 = *f.offset(i as isize) as i64 * WIENER_FILT_STEP as i64;
        let divisor: i64 = WIENER_TAP_SCALE_FACTOR;
        if dividend < 0 as i64 {
            *fi.offset(i as isize) = ((dividend - divisor / 2 as i64) / divisor) as i16;
        } else {
            *fi.offset(i as isize) = ((dividend + divisor / 2 as i64) / divisor) as i16;
        }
        i += 1;
    }
    if wiener_win == WIENER_WIN {
        *fi.offset(0) = (if (*fi.offset(0) as i32) < 3 - (1 << 4) / 2 {
            3 - (1 << 4) / 2
        } else if *fi.offset(0) as i32 > 3 - 1 + (1 << 4) / 2 {
            3 - 1 + (1 << 4) / 2
        } else {
            *fi.offset(0) as i32
        }) as i16;
        *fi.offset(1) = (if (*fi.offset(1) as i32) < -7 - (1 << 5) / 2 {
            -7 - (1 << 5) / 2
        } else if *fi.offset(1) as i32 > -7 - 1 + (1 << 5) / 2 {
            -7 - 1 + (1 << 5) / 2
        } else {
            *fi.offset(1) as i32
        }) as i16;
        *fi.offset(2) = (if (*fi.offset(2) as i32) < 15 - (1 << 6) / 2 {
            15 - (1 << 6) / 2
        } else if *fi.offset(2) as i32 > 15 - 1 + (1 << 6) / 2 {
            15 - 1 + (1 << 6) / 2
        } else {
            *fi.offset(2) as i32
        }) as i16;
    } else {
        *fi.offset(2) = (if (*fi.offset(1) as i32) < 15 - (1 << 6) / 2 {
            15 - (1 << 6) / 2
        } else if *fi.offset(1) as i32 > 15 - 1 + (1 << 6) / 2 {
            15 - 1 + (1 << 6) / 2
        } else {
            *fi.offset(1) as i32
        }) as i16;
        *fi.offset(1) = (if (*fi.offset(0) as i32) < -7 - (1 << 5) / 2 {
            -7 - (1 << 5) / 2
        } else if *fi.offset(0) as i32 > -7 - 1 + (1 << 5) / 2 {
            -7 - 1 + (1 << 5) / 2
        } else {
            *fi.offset(0) as i32
        }) as i16;
        *fi.offset(0) = 0 as i16;
    }
    *fi.offset((WIENER_WIN - 1) as isize) = *fi.offset(0);
    *fi.offset((WIENER_WIN - 2) as isize) = *fi.offset(1);
    *fi.offset((WIENER_WIN - 3) as isize) = *fi.offset(2);
    *fi.offset(3) =
        (-2 * (*fi.offset(0) as i32 + *fi.offset(1) as i32 + *fi.offset(2) as i32)) as i16;
}
unsafe extern "C-unwind" fn count_wiener_bits(
    wiener_win: i32,
    wiener_info: *mut WienerInfo,
    ref_wiener_info: *mut WienerInfo,
) -> i32 {
    let mut bits: i32 = 0;
    if wiener_win == WIENER_WIN {
        bits += aom_count_primitive_refsubexpfin(
            (WIENER_FILT_TAP0_MAXV - WIENER_FILT_TAP0_MINV + 1) as u16,
            WIENER_FILT_TAP0_SUBEXP_K as u16,
            ((*ref_wiener_info).vfilter[0] as i32 - WIENER_FILT_TAP0_MINV) as u16,
            ((*wiener_info).vfilter[0] as i32 - WIENER_FILT_TAP0_MINV) as u16,
        );
    }
    bits += aom_count_primitive_refsubexpfin(
        (WIENER_FILT_TAP1_MAXV - WIENER_FILT_TAP1_MINV + 1) as u16,
        WIENER_FILT_TAP1_SUBEXP_K as u16,
        ((*ref_wiener_info).vfilter[1] as i32 - WIENER_FILT_TAP1_MINV) as u16,
        ((*wiener_info).vfilter[1] as i32 - WIENER_FILT_TAP1_MINV) as u16,
    );
    bits += aom_count_primitive_refsubexpfin(
        (WIENER_FILT_TAP2_MAXV - WIENER_FILT_TAP2_MINV + 1) as u16,
        WIENER_FILT_TAP2_SUBEXP_K as u16,
        ((*ref_wiener_info).vfilter[2] as i32 - WIENER_FILT_TAP2_MINV) as u16,
        ((*wiener_info).vfilter[2] as i32 - WIENER_FILT_TAP2_MINV) as u16,
    );
    if wiener_win == WIENER_WIN {
        bits += aom_count_primitive_refsubexpfin(
            (WIENER_FILT_TAP0_MAXV - WIENER_FILT_TAP0_MINV + 1) as u16,
            WIENER_FILT_TAP0_SUBEXP_K as u16,
            ((*ref_wiener_info).hfilter[0] as i32 - WIENER_FILT_TAP0_MINV) as u16,
            ((*wiener_info).hfilter[0] as i32 - WIENER_FILT_TAP0_MINV) as u16,
        );
    }
    bits += aom_count_primitive_refsubexpfin(
        (WIENER_FILT_TAP1_MAXV - WIENER_FILT_TAP1_MINV + 1) as u16,
        WIENER_FILT_TAP1_SUBEXP_K as u16,
        ((*ref_wiener_info).hfilter[1] as i32 - WIENER_FILT_TAP1_MINV) as u16,
        ((*wiener_info).hfilter[1] as i32 - WIENER_FILT_TAP1_MINV) as u16,
    );
    bits += aom_count_primitive_refsubexpfin(
        (WIENER_FILT_TAP2_MAXV - WIENER_FILT_TAP2_MINV + 1) as u16,
        WIENER_FILT_TAP2_SUBEXP_K as u16,
        ((*ref_wiener_info).hfilter[2] as i32 - WIENER_FILT_TAP2_MINV) as u16,
        ((*wiener_info).hfilter[2] as i32 - WIENER_FILT_TAP2_MINV) as u16,
    );
    return bits;
}
unsafe extern "C-unwind" fn finer_search_wiener(
    rsc: *const RestSearchCtxt,
    limits: *const RestorationTileLimits,
    rui: *mut RestorationUnitInfo,
    wiener_win: i32,
) -> i64 {
    let plane_off: i32 = WIENER_WIN - wiener_win >> 1;
    let mut err: i64 = try_restoration_unit(rsc, limits, rui);
    if (*(*rsc).lpf_sf).disable_wiener_coeff_refine_search {
        return err;
    }
    let mut err2: i64 = 0;
    let tap_min: [i32; 3] = [
        WIENER_FILT_TAP0_MINV,
        WIENER_FILT_TAP1_MINV,
        WIENER_FILT_TAP2_MINV,
    ];
    let tap_max: [i32; 3] = [
        WIENER_FILT_TAP0_MAXV,
        WIENER_FILT_TAP1_MAXV,
        WIENER_FILT_TAP2_MAXV,
    ];
    let plane_wiener: *mut WienerInfo = &raw mut (*rui).wiener_info;
    let start_step: i32 = 4;
    let mut s: i32 = start_step;
    while s >= 1 {
        let mut p: i32 = plane_off;
        while p < WIENER_HALFWIN {
            let mut skip: i32 = 0;
            while (*plane_wiener).hfilter[p as usize] as i32 - s >= tap_min[p as usize] {
                (*plane_wiener).hfilter[p as usize] =
                    ((*plane_wiener).hfilter[p as usize] as i32 - s) as i16;
                (*plane_wiener).hfilter[(WIENER_WIN - p - 1) as usize] =
                    ((*plane_wiener).hfilter[(WIENER_WIN - p - 1) as usize] as i32 - s) as i16;
                (*plane_wiener).hfilter[WIENER_HALFWIN as usize] =
                    ((*plane_wiener).hfilter[WIENER_HALFWIN as usize] as i32 + 2 * s) as i16;
                err2 = try_restoration_unit(rsc, limits, rui);
                if err2 > err {
                    (*plane_wiener).hfilter[p as usize] =
                        ((*plane_wiener).hfilter[p as usize] as i32 + s) as i16;
                    (*plane_wiener).hfilter[(WIENER_WIN - p - 1) as usize] =
                        ((*plane_wiener).hfilter[(WIENER_WIN - p - 1) as usize] as i32 + s) as i16;
                    (*plane_wiener).hfilter[WIENER_HALFWIN as usize] =
                        ((*plane_wiener).hfilter[WIENER_HALFWIN as usize] as i32 - 2 * s) as i16;
                    break;
                } else {
                    err = err2;
                    skip = 1;
                    if !(s == start_step) {
                        break;
                    }
                }
            }
            if skip != 0 {
                break;
            }
            while (*plane_wiener).hfilter[p as usize] as i32 + s <= tap_max[p as usize] {
                (*plane_wiener).hfilter[p as usize] =
                    ((*plane_wiener).hfilter[p as usize] as i32 + s) as i16;
                (*plane_wiener).hfilter[(WIENER_WIN - p - 1) as usize] =
                    ((*plane_wiener).hfilter[(WIENER_WIN - p - 1) as usize] as i32 + s) as i16;
                (*plane_wiener).hfilter[WIENER_HALFWIN as usize] =
                    ((*plane_wiener).hfilter[WIENER_HALFWIN as usize] as i32 - 2 * s) as i16;
                err2 = try_restoration_unit(rsc, limits, rui);
                if err2 > err {
                    (*plane_wiener).hfilter[p as usize] =
                        ((*plane_wiener).hfilter[p as usize] as i32 - s) as i16;
                    (*plane_wiener).hfilter[(WIENER_WIN - p - 1) as usize] =
                        ((*plane_wiener).hfilter[(WIENER_WIN - p - 1) as usize] as i32 - s) as i16;
                    (*plane_wiener).hfilter[WIENER_HALFWIN as usize] =
                        ((*plane_wiener).hfilter[WIENER_HALFWIN as usize] as i32 + 2 * s) as i16;
                    break;
                } else {
                    err = err2;
                    if !(s == start_step) {
                        break;
                    }
                }
            }
            p += 1;
        }
        let mut p_0: i32 = plane_off;
        while p_0 < WIENER_HALFWIN {
            let mut skip_0: i32 = 0;
            while (*plane_wiener).vfilter[p_0 as usize] as i32 - s >= tap_min[p_0 as usize] {
                (*plane_wiener).vfilter[p_0 as usize] =
                    ((*plane_wiener).vfilter[p_0 as usize] as i32 - s) as i16;
                (*plane_wiener).vfilter[(WIENER_WIN - p_0 - 1) as usize] =
                    ((*plane_wiener).vfilter[(WIENER_WIN - p_0 - 1) as usize] as i32 - s) as i16;
                (*plane_wiener).vfilter[WIENER_HALFWIN as usize] =
                    ((*plane_wiener).vfilter[WIENER_HALFWIN as usize] as i32 + 2 * s) as i16;
                err2 = try_restoration_unit(rsc, limits, rui);
                if err2 > err {
                    (*plane_wiener).vfilter[p_0 as usize] =
                        ((*plane_wiener).vfilter[p_0 as usize] as i32 + s) as i16;
                    (*plane_wiener).vfilter[(WIENER_WIN - p_0 - 1) as usize] =
                        ((*plane_wiener).vfilter[(WIENER_WIN - p_0 - 1) as usize] as i32 + s)
                            as i16;
                    (*plane_wiener).vfilter[WIENER_HALFWIN as usize] =
                        ((*plane_wiener).vfilter[WIENER_HALFWIN as usize] as i32 - 2 * s) as i16;
                    break;
                } else {
                    err = err2;
                    skip_0 = 1;
                    if !(s == start_step) {
                        break;
                    }
                }
            }
            if skip_0 != 0 {
                break;
            }
            while (*plane_wiener).vfilter[p_0 as usize] as i32 + s <= tap_max[p_0 as usize] {
                (*plane_wiener).vfilter[p_0 as usize] =
                    ((*plane_wiener).vfilter[p_0 as usize] as i32 + s) as i16;
                (*plane_wiener).vfilter[(WIENER_WIN - p_0 - 1) as usize] =
                    ((*plane_wiener).vfilter[(WIENER_WIN - p_0 - 1) as usize] as i32 + s) as i16;
                (*plane_wiener).vfilter[WIENER_HALFWIN as usize] =
                    ((*plane_wiener).vfilter[WIENER_HALFWIN as usize] as i32 - 2 * s) as i16;
                err2 = try_restoration_unit(rsc, limits, rui);
                if err2 > err {
                    (*plane_wiener).vfilter[p_0 as usize] =
                        ((*plane_wiener).vfilter[p_0 as usize] as i32 - s) as i16;
                    (*plane_wiener).vfilter[(WIENER_WIN - p_0 - 1) as usize] =
                        ((*plane_wiener).vfilter[(WIENER_WIN - p_0 - 1) as usize] as i32 - s)
                            as i16;
                    (*plane_wiener).vfilter[WIENER_HALFWIN as usize] =
                        ((*plane_wiener).vfilter[WIENER_HALFWIN as usize] as i32 + 2 * s) as i16;
                    break;
                } else {
                    err = err2;
                    if !(s == start_step) {
                        break;
                    }
                }
            }
            p_0 += 1;
        }
        s >>= 1;
    }
    return err;
}
#[inline]
unsafe extern "C-unwind" fn search_wiener(
    limits: *const RestorationTileLimits,
    rest_unit_idx: i32,
    priv_0: *mut core::ffi::c_void,
    tmpbuf: *mut i32,
    rlbs: *mut RestorationLineBuffers,
    error_info: *mut aom_internal_error_info,
) {
    let rsc: *mut RestSearchCtxt = priv_0 as *mut RestSearchCtxt;
    let rusi: *mut RestUnitSearchInfo =
        &raw mut *((*rsc).rusi).offset(rest_unit_idx as isize) as *mut RestUnitSearchInfo;
    let x: *const MACROBLOCK = (*rsc).x;
    let bits_none: i64 = (*x).mode_costs.wiener_restore_cost[0] as i64;
    if (*(*rsc).lpf_sf).prune_wiener_based_on_src_var != 0 {
        let scale: [i32; 3] = [0, 1, 2];
        let qs: i32 = av1_dc_quant_QTX(
            (*(*rsc).cm).quant_params.base_qindex,
            0,
            (*(*(*rsc).cm).seq_params).bit_depth,
        ) as i32
            >> 3;
        let thresh: u64 =
            (qs * qs * scale[(*(*rsc).lpf_sf).prune_wiener_based_on_src_var as usize] >> 4) as u64;
        let highbd: i32 = (*(*(*rsc).cm).seq_params).use_highbitdepth as i32;
        let src_var: u64 = var_restoration_unit(limits, (*rsc).src, (*rsc).plane, highbd) as u64;
        let prune_wiener: i32 =
            (src_var < thresh || (*rsc).sse[RESTORE_NONE as i32 as usize] == 0 as i64) as i32;
        if prune_wiener != 0 {
            (*rsc).total_bits[RESTORE_WIENER as i32 as usize] += bits_none;
            (*rsc).total_sse[RESTORE_WIENER as i32 as usize] +=
                (*rsc).sse[RESTORE_NONE as i32 as usize];
            (*rusi).best_rtype[(RESTORE_WIENER as i32 - 1) as usize] = RESTORE_NONE;
            (*rsc).sse[RESTORE_WIENER as i32 as usize] = i64::MAX as i64;
            if (*(*rsc).lpf_sf).prune_sgr_based_on_wiener == 2 {
                (*rsc).skip_sgr_eval = 1 as u8;
            }
            return;
        }
    }
    let wiener_win: i32 = if (*rsc).plane == AOM_PLANE_Y {
        WIENER_WIN
    } else {
        WIENER_WIN_CHROMA
    };
    let mut reduced_wiener_win: i32 = wiener_win;
    if (*(*rsc).lpf_sf).reduce_wiener_window_size != 0 {
        reduced_wiener_win = if (*rsc).plane == AOM_PLANE_Y {
            WIENER_WIN_REDUCED
        } else {
            WIENER_WIN_CHROMA
        };
    }
    let mut M: [i64; 49] = [0; 49];
    let mut H: [i64; 2401] = [0; 2401];
    let mut vfilter: [i32; 7] = [0; 7];
    let mut hfilter: [i32; 7] = [0; 7];
    let cm: *const AV1_COMMON = (*rsc).cm;
    if (*(*cm).seq_params).use_highbitdepth != 0 {
        av1_compute_stats_highbd_c(
            reduced_wiener_win,
            (*rsc).dgd_buffer,
            (*rsc).src_buffer,
            (*rsc).dgd_avg,
            (*rsc).src_avg,
            (*limits).h_start,
            (*limits).h_end,
            (*limits).v_start,
            (*limits).v_end,
            (*rsc).dgd_stride,
            (*rsc).src_stride,
            M.as_mut_ptr(),
            H.as_mut_ptr(),
            (*(*cm).seq_params).bit_depth,
        );
    } else {
        av1_compute_stats_c(
            reduced_wiener_win,
            (*rsc).dgd_buffer,
            (*rsc).src_buffer,
            (*rsc).dgd_avg,
            (*rsc).src_avg,
            (*limits).h_start,
            (*limits).h_end,
            (*limits).v_start,
            (*limits).v_end,
            (*rsc).dgd_stride,
            (*rsc).src_stride,
            M.as_mut_ptr(),
            H.as_mut_ptr(),
            (*(*rsc).lpf_sf).use_downsampled_wiener_stats,
        );
    }
    wiener_decompose_sep_sym(
        reduced_wiener_win,
        M.as_mut_ptr(),
        H.as_mut_ptr(),
        vfilter.as_mut_ptr(),
        hfilter.as_mut_ptr(),
    );
    let mut rui: RestorationUnitInfo = RestorationUnitInfo {
        restoration_type: RESTORE_NONE,
        wiener_info: WienerInfo {
            __aom_align_vfilter: [],
            __aom_align_hfilter: [],
            vfilter: [0; 8],
            hfilter: [0; 8],
        },
        sgrproj_info: SgrprojInfo { ep: 0, xqd: [0; 2] },
    };
    memset(
        &raw mut rui as *mut RestorationUnitInfo as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<RestorationUnitInfo>() as usize,
    );
    rui.restoration_type = RESTORE_WIENER;
    finalize_sym_filter(
        reduced_wiener_win,
        vfilter.as_mut_ptr(),
        (rui.wiener_info.vfilter).as_mut_ptr(),
    );
    finalize_sym_filter(
        reduced_wiener_win,
        hfilter.as_mut_ptr(),
        (rui.wiener_info.hfilter).as_mut_ptr(),
    );
    if compute_score(
        reduced_wiener_win,
        M.as_mut_ptr(),
        H.as_mut_ptr(),
        (rui.wiener_info.vfilter).as_mut_ptr(),
        (rui.wiener_info.hfilter).as_mut_ptr(),
    ) > 0 as i64
    {
        (*rsc).total_bits[RESTORE_WIENER as i32 as usize] += bits_none;
        (*rsc).total_sse[RESTORE_WIENER as i32 as usize] +=
            (*rsc).sse[RESTORE_NONE as i32 as usize];
        (*rusi).best_rtype[(RESTORE_WIENER as i32 - 1) as usize] = RESTORE_NONE;
        (*rsc).sse[RESTORE_WIENER as i32 as usize] = i64::MAX as i64;
        if (*(*rsc).lpf_sf).prune_sgr_based_on_wiener == 2 {
            (*rsc).skip_sgr_eval = 1 as u8;
        }
        return;
    }
    (*rsc).sse[RESTORE_WIENER as i32 as usize] =
        finer_search_wiener(rsc, limits, &raw mut rui, reduced_wiener_win);
    (*rusi).wiener = rui.wiener_info;
    if reduced_wiener_win != WIENER_WIN {
        if cfg!(debug_assertions) as i32 != 0
            && !(rui.wiener_info.vfilter[0] as i32 == 0
                && rui.wiener_info.vfilter[(2 * 3 + 1 - 1) as usize] as i32 == 0)
        {
            crate::platform::ferrisma_assert_fail(
                b"rui.wiener_info.vfilter[0] == 0 && rui.wiener_info.vfilter[WIENER_WIN - 1] == 0\0"
                    as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/pickrst.c\0" as *const u8 as *const core::ffi::c_char,
                1713 as u32,
                (::core::mem::transmute::<[u8; 14], [core::ffi::c_char; 14]>(*b"search_wiener\0"))
                    .as_ptr(),
            );
        } else {
        };
        if cfg!(debug_assertions) as i32 != 0
            && !(rui.wiener_info.hfilter[0] as i32 == 0
                && rui.wiener_info.hfilter[(2 * 3 + 1 - 1) as usize] as i32 == 0)
        {
            crate::platform::ferrisma_assert_fail(
                b"rui.wiener_info.hfilter[0] == 0 && rui.wiener_info.hfilter[WIENER_WIN - 1] == 0\0"
                    as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/pickrst.c\0" as *const u8 as *const core::ffi::c_char,
                1715 as u32,
                (::core::mem::transmute::<[u8; 14], [core::ffi::c_char; 14]>(*b"search_wiener\0"))
                    .as_ptr(),
            );
        } else {
        };
    }
    let bits_wiener: i64 = ((*x).mode_costs.wiener_restore_cost[1]
        + (count_wiener_bits(
            wiener_win,
            &raw mut (*rusi).wiener,
            &raw mut (*rsc).ref_wiener,
        ) << AV1_PROB_COST_SHIFT)) as i64;
    let cost_none: f64 = (bits_none >> 4) as f64 * (*x).rdmult as f64
        / (1 << AV1_PROB_COST_SHIFT) as f64
        + ((*rsc).sse[RESTORE_NONE as i32 as usize]
            >> (2 as u32)
                .wrapping_mul(((*(*(*rsc).cm).seq_params).bit_depth as u32).wrapping_sub(8 as u32)))
            as f64
            * (1 << RDDIV_BITS) as f64;
    let cost_wiener: f64 = (bits_wiener >> 4) as f64 * (*x).rdmult as f64
        / (1 << AV1_PROB_COST_SHIFT) as f64
        + ((*rsc).sse[RESTORE_WIENER as i32 as usize]
            >> (2 as u32)
                .wrapping_mul(((*(*(*rsc).cm).seq_params).bit_depth as u32).wrapping_sub(8 as u32)))
            as f64
            * (1 << RDDIV_BITS) as f64;
    let rtype: RestorationType = (if cost_wiener < cost_none {
        RESTORE_WIENER as i32
    } else {
        RESTORE_NONE as i32
    }) as RestorationType;
    (*rusi).best_rtype[(RESTORE_WIENER as i32 - 1) as usize] = rtype;
    if (*(*rsc).lpf_sf).prune_sgr_based_on_wiener == 1 {
        (*rsc).skip_sgr_eval = (cost_wiener > 1.01f64 * cost_none) as i32 as u8;
    } else if (*(*rsc).lpf_sf).prune_sgr_based_on_wiener == 2 {
        (*rsc).skip_sgr_eval = ((*rusi).best_rtype[(RESTORE_WIENER as i32 - 1) as usize] as u32
            == RESTORE_NONE as i32 as u32) as i32 as u8;
    }
    (*rsc).total_sse[RESTORE_WIENER as i32 as usize] += (*rsc).sse[rtype as usize];
    (*rsc).total_bits[RESTORE_WIENER as i32 as usize] += if cost_wiener < cost_none {
        bits_wiener
    } else {
        bits_none
    };
    if cost_wiener < cost_none {
        (*rsc).ref_wiener = (*rusi).wiener;
    }
}
#[inline]
unsafe extern "C-unwind" fn search_norestore(
    limits: *const RestorationTileLimits,
    rest_unit_idx: i32,
    priv_0: *mut core::ffi::c_void,
    tmpbuf: *mut i32,
    rlbs: *mut RestorationLineBuffers,
    error_info: *mut aom_internal_error_info,
) {
    let rsc: *mut RestSearchCtxt = priv_0 as *mut RestSearchCtxt;
    let highbd: i32 = (*(*(*rsc).cm).seq_params).use_highbitdepth as i32;
    (*rsc).sse[RESTORE_NONE as i32 as usize] = sse_restoration_unit(
        limits,
        (*rsc).src,
        &raw mut (*(*(*rsc).cm).cur_frame).buf,
        (*rsc).plane,
        highbd,
    );
    (*rsc).total_sse[RESTORE_NONE as i32 as usize] += (*rsc).sse[RESTORE_NONE as i32 as usize];
}
#[inline]
unsafe extern "C-unwind" fn search_switchable(
    limits: *const RestorationTileLimits,
    rest_unit_idx: i32,
    priv_0: *mut core::ffi::c_void,
    tmpbuf: *mut i32,
    rlbs: *mut RestorationLineBuffers,
    error_info: *mut aom_internal_error_info,
) {
    let rsc: *mut RestSearchCtxt = priv_0 as *mut RestSearchCtxt;
    let rusi: *mut RestUnitSearchInfo =
        &raw mut *((*rsc).rusi).offset(rest_unit_idx as isize) as *mut RestUnitSearchInfo;
    let x: *const MACROBLOCK = (*rsc).x;
    let wiener_win: i32 = if (*rsc).plane == AOM_PLANE_Y {
        WIENER_WIN
    } else {
        WIENER_WIN_CHROMA
    };
    let mut best_cost: f64 = 0 as f64;
    let mut best_bits: i64 = 0 as i64;
    let mut best_rtype: RestorationType = RESTORE_NONE;
    let mut current_block_17: u64;
    let mut r: RestorationType = RESTORE_NONE;
    while (r as u32) < RESTORE_SWITCHABLE_TYPES as i32 as u32 {
        if r as u32 > RESTORE_NONE as i32 as u32 {
            if (*rsc).sse[r as usize] > (*rsc).sse[RESTORE_NONE as i32 as usize] {
                current_block_17 = 0;
            } else {
                current_block_17 = 1;
            }
        } else {
            current_block_17 = 1;
        }
        match current_block_17 {
            1 => {
                let sse: i64 = (*rsc).sse[r as usize];
                let mut coeff_pcost: i64 = 0 as i64;
                match r as u32 {
                    0 => {
                        coeff_pcost = 0 as i64;
                    }
                    1 => {
                        coeff_pcost = count_wiener_bits(
                            wiener_win,
                            &raw mut (*rusi).wiener,
                            &raw mut (*rsc).switchable_ref_wiener,
                        ) as i64;
                    }
                    2 => {
                        coeff_pcost = count_sgrproj_bits(
                            &raw mut (*rusi).sgrproj,
                            &raw mut (*rsc).switchable_ref_sgrproj,
                        ) as i64;
                    }
                    _ => {
                        if cfg!(debug_assertions) as i32 != 0 && 0 == 0 {
                            crate::platform::ferrisma_assert_fail(
                                b"0\0" as *const u8 as *const core::ffi::c_char,
                                b"upstream/aom/av1/encoder/pickrst.c\0" as *const u8
                                    as *const core::ffi::c_char,
                                1820 as u32,
                                (::core::mem::transmute::<[u8; 18], [core::ffi::c_char; 18]>(
                                    *b"search_switchable\0",
                                ))
                                .as_ptr(),
                            );
                        } else {
                        };
                    }
                }
                let coeff_bits: i64 = coeff_pcost << AV1_PROB_COST_SHIFT;
                let bits: i64 =
                    (*x).mode_costs.switchable_restore_cost[r as usize] as i64 + coeff_bits;
                let mut cost: f64 = (bits >> 4) as f64 * (*x).rdmult as f64
                    / (1 << AV1_PROB_COST_SHIFT) as f64
                    + (sse
                        >> (2 as u32).wrapping_mul(
                            ((*(*(*rsc).cm).seq_params).bit_depth as u32).wrapping_sub(8 as u32),
                        )) as f64
                        * (1 << RDDIV_BITS) as f64;
                if r as u32 == RESTORE_SGRPROJ as i32 as u32 && (*rusi).sgrproj.ep < 10 {
                    cost *= 1 as f64
                        + DUAL_SGR_PENALTY_MULT * (*(*rsc).lpf_sf).dual_sgr_penalty_level as f64;
                }
                if r as u32 == RESTORE_WIENER as i32 as u32
                    || r as u32 == RESTORE_SGRPROJ as i32 as u32
                {
                    cost *= 1 as f64
                        + WIENER_SGR_PENALTY_MULT
                            * (*(*rsc).lpf_sf).switchable_lr_with_bias_level as f64;
                }
                if r as u32 == 0 as u32 || cost < best_cost {
                    best_cost = cost;
                    best_bits = bits;
                    best_rtype = r;
                }
            }
            _ => {}
        }
        r += 1;
    }
    (*rusi).best_rtype[(RESTORE_SWITCHABLE as i32 - 1) as usize] = best_rtype;
    (*rsc).total_sse[RESTORE_SWITCHABLE as i32 as usize] += (*rsc).sse[best_rtype as usize];
    (*rsc).total_bits[RESTORE_SWITCHABLE as i32 as usize] += best_bits;
    if best_rtype as u32 == RESTORE_WIENER as i32 as u32 {
        (*rsc).switchable_ref_wiener = (*rusi).wiener;
    }
    if best_rtype as u32 == RESTORE_SGRPROJ as i32 as u32 {
        (*rsc).switchable_ref_sgrproj = (*rusi).sgrproj;
    }
}
#[inline]
unsafe extern "C-unwind" fn copy_unit_info(
    frame_rtype: RestorationType,
    rusi: *const RestUnitSearchInfo,
    rui: *mut RestorationUnitInfo,
) {
    if cfg!(debug_assertions) as i32 != 0 && !(frame_rtype as u32 > 0 as u32) {
        crate::platform::ferrisma_assert_fail(
            b"frame_rtype > 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/pickrst.c\0" as *const u8 as *const core::ffi::c_char,
            1859 as u32,
            (::core::mem::transmute::<[u8; 15], [core::ffi::c_char; 15]>(*b"copy_unit_info\0"))
                .as_ptr(),
        );
    } else {
    };
    (*rui).restoration_type =
        (*rusi).best_rtype[(frame_rtype as u32).wrapping_sub(1 as u32) as usize];
    if (*rui).restoration_type as u32 == RESTORE_WIENER as i32 as u32 {
        (*rui).wiener_info = (*rusi).wiener;
    } else {
        (*rui).sgrproj_info = (*rusi).sgrproj;
    };
}
unsafe extern "C-unwind" fn restoration_search(
    cm: *mut AV1_COMMON,
    plane: i32,
    rsc: *mut RestSearchCtxt,
    disable_lr_filter: *mut bool,
) {
    let sb_size: BLOCK_SIZE = (*(*cm).seq_params).sb_size;
    let mib_size_log2: i32 = (*(*cm).seq_params).mib_size_log2;
    let tiles: *const CommonTileParams = &raw mut (*cm).tiles;
    let is_uv: i32 = (plane > 0) as i32;
    let ss_y: i32 = (is_uv != 0 && (*(*cm).seq_params).subsampling_y != 0) as i32;
    let rsi: *mut RestorationInfo =
        &raw mut *((*cm).rst_info).as_mut_ptr().offset(plane as isize) as *mut RestorationInfo;
    let ru_size: i32 = (*rsi).restoration_unit_size;
    let ext_size: i32 = ru_size * 3 / 2;
    let mut plane_w: i32 = 0;
    let mut plane_h: i32 = 0;
    av1_get_upsampled_plane_size(cm, is_uv, &raw mut plane_w, &raw mut plane_h);
    static funs: [rest_unit_visitor_t; 4] = [
        Some(search_norestore),
        Some(search_wiener),
        Some(search_sgrproj),
        Some(search_switchable),
    ];
    let plane_num_units: i32 = (*rsi).num_rest_units;
    let num_rtypes: RestorationType = (if plane_num_units > 1 {
        RESTORE_TYPES as i32
    } else {
        RESTORE_SWITCHABLE_TYPES as i32
    }) as RestorationType;
    reset_rsc(rsc);
    let mut tile_row: i32 = 0;
    while tile_row < (*tiles).rows {
        let sb_row_start: i32 = (*tiles).row_start_sb[tile_row as usize];
        let sb_row_end: i32 = (*tiles).row_start_sb[(tile_row + 1) as usize];
        let mut tile_col: i32 = 0;
        while tile_col < (*tiles).cols {
            let sb_col_start: i32 = (*tiles).col_start_sb[tile_col as usize];
            let sb_col_end: i32 = (*tiles).col_start_sb[(tile_col + 1) as usize];
            rsc_on_tile(rsc as *mut core::ffi::c_void);
            let mut sb_row: i32 = sb_row_start;
            while sb_row < sb_row_end {
                let mi_row: i32 = sb_row << mib_size_log2;
                let mut sb_col: i32 = sb_col_start;
                while sb_col < sb_col_end {
                    let mi_col: i32 = sb_col << mib_size_log2;
                    let mut rcol0: i32 = 0;
                    let mut rcol1: i32 = 0;
                    let mut rrow0: i32 = 0;
                    let mut rrow1: i32 = 0;
                    let has_lr_info: i32 = av1_loop_restoration_corners_in_sb(
                        cm,
                        plane,
                        mi_row,
                        mi_col,
                        sb_size,
                        &raw mut rcol0,
                        &raw mut rcol1,
                        &raw mut rrow0,
                        &raw mut rrow1,
                    );
                    if !(has_lr_info == 0) {
                        let mut limits: RestorationTileLimits = RestorationTileLimits {
                            h_start: 0,
                            h_end: 0,
                            v_start: 0,
                            v_end: 0,
                        };
                        let mut rrow: i32 = rrow0;
                        while rrow < rrow1 {
                            let y0: i32 = rrow * ru_size;
                            let remaining_h: i32 = plane_h - y0;
                            let h: i32 = if remaining_h < ext_size {
                                remaining_h
                            } else {
                                ru_size
                            };
                            limits.v_start = y0;
                            limits.v_end = y0 + h;
                            if cfg!(debug_assertions) as i32 != 0 && !(limits.v_end <= plane_h) {
                                crate::platform::ferrisma_assert_fail(
                                    b"limits.v_end <= plane_h\0" as *const u8
                                        as *const core::ffi::c_char,
                                    b"upstream/aom/av1/encoder/pickrst.c\0" as *const u8
                                        as *const core::ffi::c_char,
                                    1927 as u32,
                                    (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(
                                        *b"restoration_search\0",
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
                            let mut rcol: i32 = rcol0;
                            while rcol < rcol1 {
                                let x0: i32 = rcol * ru_size;
                                let remaining_w: i32 = plane_w - x0;
                                let w: i32 = if remaining_w < ext_size {
                                    remaining_w
                                } else {
                                    ru_size
                                };
                                limits.h_start = x0;
                                limits.h_end = x0 + w;
                                if cfg!(debug_assertions) as i32 != 0 && !(limits.h_end <= plane_w)
                                {
                                    crate::platform::ferrisma_assert_fail(
                                        b"limits.h_end <= plane_w\0" as *const u8
                                            as *const core::ffi::c_char,
                                        b"upstream/aom/av1/encoder/pickrst.c\0" as *const u8
                                            as *const core::ffi::c_char,
                                        1940 as u32,
                                        (::core::mem::transmute::<
                                            [u8; 19],
                                            [core::ffi::c_char; 19],
                                        >(*b"restoration_search\0"))
                                            .as_ptr(),
                                    );
                                } else {
                                };
                                let unit_idx: i32 = rrow * (*rsi).horz_units + rcol;
                                (*rsc).skip_sgr_eval = 0 as u8;
                                let mut r: RestorationType = RESTORE_NONE;
                                while (r as u32) < num_rtypes as u32 {
                                    if !*disable_lr_filter.offset(r as isize) {
                                        (funs[r as usize]).expect("non-null function pointer")(
                                            &raw mut limits,
                                            unit_idx,
                                            rsc as *mut core::ffi::c_void,
                                            (*(*rsc).cm).rst_tmpbuf,
                                            0 as *mut RestorationLineBuffers,
                                            (*cm).error,
                                        );
                                    }
                                    r += 1;
                                }
                                rcol += 1;
                            }
                            rrow += 1;
                        }
                    }
                    sb_col += 1;
                }
                sb_row += 1;
            }
            tile_col += 1;
        }
        tile_row += 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn av1_derive_flags_for_lr_processing(
    lpf_sf: *const LOOP_FILTER_SPEED_FEATURES,
    disable_lr_filter: *mut bool,
) {
    let is_wiener_disabled: bool = (*lpf_sf).disable_wiener_filter;
    let is_sgr_disabled: bool = (*lpf_sf).disable_sgr_filter;
    *disable_lr_filter.offset(RESTORE_NONE as i32 as isize) =
        is_wiener_disabled as i32 != 0 && is_sgr_disabled as i32 != 0;
    *disable_lr_filter.offset(RESTORE_WIENER as i32 as isize) = is_wiener_disabled;
    *disable_lr_filter.offset(RESTORE_SGRPROJ as i32 as isize) = is_sgr_disabled;
    *disable_lr_filter.offset(RESTORE_SWITCHABLE as i32 as isize) =
        is_wiener_disabled as i32 != 0 || is_sgr_disabled as i32 != 0;
}
unsafe extern "C-unwind" fn allocate_search_structs(
    cm: *mut AV1_COMMON,
    rsi: *mut RestorationInfo,
    is_uv: i32,
    min_luma_unit_size: i32,
) -> *mut RestUnitSearchInfo {
    let s: i32 = 0;
    let min_unit_size: i32 = min_luma_unit_size >> s;
    let mut plane_w: i32 = 0;
    let mut plane_h: i32 = 0;
    av1_get_upsampled_plane_size(cm, is_uv, &raw mut plane_w, &raw mut plane_h);
    let max_horz_units: i32 = av1_lr_count_units(min_unit_size, plane_w) as i32;
    let max_vert_units: i32 = av1_lr_count_units(min_unit_size, plane_h) as i32;
    let max_num_units: i32 = max_horz_units * max_vert_units;
    aom_free((*rsi).unit_info as *mut core::ffi::c_void);
    if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
        crate::platform::ferrisma_assert_fail(
            b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/pickrst.c\0" as *const u8 as *const core::ffi::c_char,
            2005 as u32,
            (::core::mem::transmute::<[u8; 24], [core::ffi::c_char; 24]>(
                *b"allocate_search_structs\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    (*rsi).unit_info = aom_memalign(
        16 as usize,
        (::core::mem::size_of::<RestorationUnitInfo>() as usize)
            .wrapping_mul(max_num_units as usize),
    ) as *mut RestorationUnitInfo;
    if ((*rsi).unit_info).is_null() {
        if cfg!(debug_assertions) {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate rsi->unit_info at %s:%d\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/pickrst.c\0" as *const u8 as *const core::ffi::c_char,
                2005,
            );
        } else {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate rsi->unit_info\0" as *const u8 as *const core::ffi::c_char,
            );
        }
    }
    let mut rusi: *mut RestUnitSearchInfo = 0 as *mut RestUnitSearchInfo;
    if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
        crate::platform::ferrisma_assert_fail(
            b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/pickrst.c\0" as *const u8 as *const core::ffi::c_char,
            2010 as u32,
            (::core::mem::transmute::<[u8; 24], [core::ffi::c_char; 24]>(
                *b"allocate_search_structs\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    rusi = aom_memalign(
        16 as usize,
        (::core::mem::size_of::<RestUnitSearchInfo>() as usize)
            .wrapping_mul(max_num_units as usize),
    ) as *mut RestUnitSearchInfo;
    if rusi.is_null() {
        if cfg!(debug_assertions) {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate rusi at %s:%d\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/pickrst.c\0" as *const u8 as *const core::ffi::c_char,
                2010,
            );
        } else {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate rusi\0" as *const u8 as *const core::ffi::c_char,
            );
        }
    }
    memset(
        rusi as *mut core::ffi::c_void,
        0,
        (::core::mem::size_of::<RestUnitSearchInfo>() as usize)
            .wrapping_mul(max_num_units as usize),
    );
    return rusi;
}
unsafe extern "C-unwind" fn set_restoration_unit_size(
    cm: *mut AV1_COMMON,
    rsi: *mut RestorationInfo,
    is_uv: i32,
    luma_unit_size: i32,
) {
    let s: i32 = 0;
    let unit_size: i32 = luma_unit_size >> s;
    let mut plane_w: i32 = 0;
    let mut plane_h: i32 = 0;
    av1_get_upsampled_plane_size(cm, is_uv, &raw mut plane_w, &raw mut plane_h);
    let horz_units: i32 = av1_lr_count_units(unit_size, plane_w) as i32;
    let vert_units: i32 = av1_lr_count_units(unit_size, plane_h) as i32;
    (*rsi).restoration_unit_size = unit_size;
    (*rsi).num_rest_units = horz_units * vert_units;
    (*rsi).horz_units = horz_units;
    (*rsi).vert_units = vert_units;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_pick_filter_restoration"
)]
pub unsafe extern "C-unwind" fn av1_pick_filter_restoration(
    src: *const YV12_BUFFER_CONFIG,
    cpi: *mut AV1_COMP,
) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let x: *mut MACROBLOCK = &raw mut (*cpi).td.mb;
    let seq_params: *const SequenceHeader = (*cm).seq_params;
    let lpf_sf: *const LOOP_FILTER_SPEED_FEATURES = &raw mut (*cpi).sf.lpf_sf;
    let num_planes: i32 = av1_num_planes(cm) as i32;
    let highbd: i32 = (*(*cm).seq_params).use_highbitdepth as i32;
    if cfg!(debug_assertions) as i32 != 0 && (*cm).features.all_lossless {
        crate::platform::ferrisma_assert_fail(
            b"!cm->features.all_lossless\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/pickrst.c\0" as *const u8 as *const core::ffi::c_char,
            2052 as u32,
            (::core::mem::transmute::<[u8; 28], [core::ffi::c_char; 28]>(
                *b"av1_pick_filter_restoration\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    av1_fill_lr_rates(&raw mut (*x).mode_costs, (*x).e_mbd.tile_ctx);
    let mut min_lr_unit_size: i32 = (*cpi).sf.lpf_sf.min_lr_unit_size;
    let mut max_lr_unit_size: i32 = (*cpi).sf.lpf_sf.max_lr_unit_size;
    min_lr_unit_size =
        if min_lr_unit_size > block_size_wide[(*(*cm).seq_params).sb_size as usize] as i32 {
            min_lr_unit_size
        } else {
            block_size_wide[(*(*cm).seq_params).sb_size as usize] as i32
        };
    max_lr_unit_size = if min_lr_unit_size > max_lr_unit_size {
        min_lr_unit_size
    } else {
        max_lr_unit_size
    };
    let mut plane: i32 = 0;
    while plane < num_planes {
        (*cpi).pick_lr_ctxt.rusi[plane as usize] = allocate_search_structs(
            cm,
            &raw mut *((*cm).rst_info).as_mut_ptr().offset(plane as isize),
            (plane > 0) as i32,
            min_lr_unit_size,
        );
        plane += 1;
    }
    (*x).rdmult = (*cpi).rd.RDMULT;
    if aom_realloc_frame_buffer(
        &raw mut (*cpi).trial_frame_rst,
        (*cm).superres_upscaled_width,
        (*cm).superres_upscaled_height,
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
    ) != 0
    {
        aom_internal_error(
            (*cm).error,
            AOM_CODEC_MEM_ERROR,
            b"Failed to allocate trial restored frame buffer\0" as *const u8
                as *const core::ffi::c_char,
        );
    }
    let mut rsc: RestSearchCtxt = RestSearchCtxt {
        src: 0 as *const YV12_BUFFER_CONFIG,
        dst: 0 as *mut YV12_BUFFER_CONFIG,
        cm: 0 as *const AV1_COMMON,
        x: 0 as *const MACROBLOCK,
        plane: 0,
        plane_w: 0,
        plane_h: 0,
        rusi: 0 as *mut RestUnitSearchInfo,
        lpf_sf: 0 as *const LOOP_FILTER_SPEED_FEATURES,
        dgd_buffer: 0 as *mut u8,
        dgd_stride: 0,
        src_buffer: 0 as *const u8,
        src_stride: 0,
        sse: [0; 3],
        skip_sgr_eval: 0,
        total_sse: [0; 4],
        total_bits: [0; 4],
        ref_wiener: WienerInfo {
            __aom_align_vfilter: [],
            __aom_align_hfilter: [],
            vfilter: [0; 8],
            hfilter: [0; 8],
        },
        ref_sgrproj: SgrprojInfo { ep: 0, xqd: [0; 2] },
        switchable_ref_wiener: WienerInfo {
            __aom_align_vfilter: [],
            __aom_align_hfilter: [],
            vfilter: [0; 8],
            hfilter: [0; 8],
        },
        switchable_ref_sgrproj: SgrprojInfo { ep: 0, xqd: [0; 2] },
        dgd_avg: 0 as *mut i16,
        src_avg: 0 as *mut i16,
    };
    rsc.dgd_avg = 0 as *mut i16;
    rsc.src_avg = 0 as *mut i16;
    let mut plane_0: i32 = 0;
    while plane_0 < num_planes {
        (*cm).rst_info[plane_0 as usize].frame_restoration_type = RESTORE_NONE;
        plane_0 += 1;
    }
    let mut plane_start: i32 = 0;
    let mut plane_end: i32 = 0;
    if (*lpf_sf).disable_loop_restoration_luma != 0 {
        plane_start = AOM_PLANE_U;
    } else {
        plane_start = AOM_PLANE_Y;
    }
    if num_planes == 1 || (*lpf_sf).disable_loop_restoration_chroma != 0 {
        plane_end = AOM_PLANE_Y;
    } else {
        plane_end = AOM_PLANE_V;
    }
    let mut disable_lr_filter: [bool; 4] = [0 != 0, false, false, false];
    av1_derive_flags_for_lr_processing(lpf_sf, disable_lr_filter.as_mut_ptr());
    let mut plane_1: i32 = plane_start;
    while plane_1 <= plane_end {
        let dgd: *const YV12_BUFFER_CONFIG = &raw mut (*(*cm).cur_frame).buf;
        let is_uv: i32 = (plane_1 != AOM_PLANE_Y) as i32;
        let mut plane_w: i32 = 0;
        let mut plane_h: i32 = 0;
        av1_get_upsampled_plane_size(cm, is_uv, &raw mut plane_w, &raw mut plane_h);
        av1_extend_frame(
            (*dgd).c2rust_unnamed_4.buffers[plane_1 as usize],
            plane_w,
            plane_h,
            (*dgd).c2rust_unnamed_3.strides[is_uv as usize],
            RESTORATION_BORDER,
            RESTORATION_BORDER,
            highbd,
        );
        plane_1 += 1;
    }
    let mut best_cost: f64 = f64::MAX;
    let mut best_luma_unit_size: i32 = max_lr_unit_size;
    let mut luma_unit_size: i32 = max_lr_unit_size;
    while luma_unit_size >= min_lr_unit_size {
        let mut bits_this_size: i64 = 0 as i64;
        let mut sse_this_size: i64 = 0 as i64;
        let mut best_rtype: [RestorationType; 3] = [RESTORE_NONE, RESTORE_NONE, RESTORE_NONE];
        let mut plane_2: i32 = plane_start;
        while plane_2 <= plane_end {
            set_restoration_unit_size(
                cm,
                &raw mut *((*cm).rst_info).as_mut_ptr().offset(plane_2 as isize),
                (plane_2 > 0) as i32,
                luma_unit_size,
            );
            init_rsc(
                src,
                &raw mut (*cpi).common,
                x,
                lpf_sf,
                plane_2,
                (*cpi).pick_lr_ctxt.rusi[plane_2 as usize],
                &raw mut (*cpi).trial_frame_rst,
                &raw mut rsc,
            );
            restoration_search(cm, plane_2, &raw mut rsc, disable_lr_filter.as_mut_ptr());
            let plane_num_units: i32 = (*cm).rst_info[plane_2 as usize].num_rest_units;
            let num_rtypes: RestorationType = (if plane_num_units > 1 {
                RESTORE_TYPES as i32
            } else {
                RESTORE_SWITCHABLE_TYPES as i32
            }) as RestorationType;
            let mut best_cost_this_plane: f64 = f64::MAX;
            let mut r: RestorationType = RESTORE_NONE;
            while (r as u32) < num_rtypes as u32 {
                if !disable_lr_filter[r as usize] {
                    if !((*lpf_sf).switchable_lr_with_bias_level > 0
                        && (r as u32 == RESTORE_WIENER as i32 as u32
                            || r as u32 == RESTORE_SGRPROJ as i32 as u32))
                    {
                        let cost_this_plane: f64 = (rsc.total_bits[r as usize] >> 4) as f64
                            * (*x).rdmult as f64
                            / (1 << AV1_PROB_COST_SHIFT) as f64
                            + (rsc.total_sse[r as usize]
                                >> (2 as u32).wrapping_mul(
                                    ((*(*cm).seq_params).bit_depth as u32).wrapping_sub(8 as u32),
                                )) as f64
                                * (1 << RDDIV_BITS) as f64;
                        if cost_this_plane < best_cost_this_plane {
                            best_cost_this_plane = cost_this_plane;
                            best_rtype[plane_2 as usize] = r;
                        }
                    }
                }
                r += 1;
            }
            bits_this_size += rsc.total_bits[best_rtype[plane_2 as usize] as usize];
            sse_this_size += rsc.total_sse[best_rtype[plane_2 as usize] as usize];
            plane_2 += 1;
        }
        let cost_this_size: f64 = (bits_this_size >> 4) as f64 * (*x).rdmult as f64
            / (1 << AV1_PROB_COST_SHIFT) as f64
            + (sse_this_size
                >> (2 as u32)
                    .wrapping_mul(((*(*cm).seq_params).bit_depth as u32).wrapping_sub(8 as u32)))
                as f64
                * (1 << RDDIV_BITS) as f64;
        if !(cost_this_size < best_cost) {
            break;
        }
        best_cost = cost_this_size;
        best_luma_unit_size = luma_unit_size;
        let mut all_none: bool = 1 != 0;
        let mut plane_3: i32 = plane_start;
        while plane_3 <= plane_end {
            (*cm).rst_info[plane_3 as usize].frame_restoration_type = best_rtype[plane_3 as usize];
            if best_rtype[plane_3 as usize] as u32 != RESTORE_NONE as i32 as u32 {
                all_none = 0 != 0;
                let plane_num_units_0: i32 = (*cm).rst_info[plane_3 as usize].num_rest_units;
                let mut u: i32 = 0;
                while u < plane_num_units_0 {
                    copy_unit_info(
                        best_rtype[plane_3 as usize],
                        &raw mut *(*((*cpi).pick_lr_ctxt.rusi)
                            .as_mut_ptr()
                            .offset(plane_3 as isize))
                        .offset(u as isize),
                        &raw mut *((*((*cm).rst_info).as_mut_ptr().offset(plane_3 as isize))
                            .unit_info)
                            .offset(u as isize),
                    );
                    u += 1;
                }
            }
            plane_3 += 1;
        }
        if all_none {
            break;
        }
        luma_unit_size >>= 1;
    }
    let mut plane_4: i32 = 0;
    while plane_4 < num_planes {
        set_restoration_unit_size(
            cm,
            &raw mut *((*cm).rst_info).as_mut_ptr().offset(plane_4 as isize),
            (plane_4 > 0) as i32,
            best_luma_unit_size,
        );
        plane_4 += 1;
    }
    let mut plane_5: i32 = 0;
    while plane_5 < num_planes {
        aom_free((*cpi).pick_lr_ctxt.rusi[plane_5 as usize] as *mut core::ffi::c_void);
        (*cpi).pick_lr_ctxt.rusi[plane_5 as usize] = 0 as *mut RestUnitSearchInfo;
        plane_5 += 1;
    }
}
