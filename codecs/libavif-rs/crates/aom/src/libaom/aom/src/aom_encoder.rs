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

/*!\file
 * \brief Provides the high level interface to wrap encoder algorithms.
 *
 */

// Ported from upstream/aom/aom/src/aom_encoder.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::aom::aom_codec::aom_codec_destroy;
use crate::types::*;
use libc::{memcpy, memset};

pub const FE_DIVBYZERO: i32 = 4;
pub const FE_OVERFLOW: i32 = 8;
pub const FE_UNDERFLOW: i32 = 16;
pub const FE_ALL_EXCEPT: i32 = 61;
unsafe extern "C-unwind" fn get_alg_priv(ctx: *mut aom_codec_ctx_t) -> *mut aom_codec_alg_priv_t {
    return (*ctx).priv_0 as *mut aom_codec_alg_priv_t;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_codec_enc_init_ver"
)]
pub unsafe extern "C-unwind" fn aom_codec_enc_init_ver(
    ctx: *mut aom_codec_ctx_t,
    iface: *const aom_codec_iface_t,
    cfg: *const aom_codec_enc_cfg_t,
    flags: aom_codec_flags_t,
    ver: i32,
) -> aom_codec_err_t {
    let mut res: aom_codec_err_t = AOM_CODEC_OK;
    let aom_encoder_abi_version_25: i32 = 25;
    if ver != AOM_ENCODER_ABI_VERSION && ver != aom_encoder_abi_version_25 {
        res = AOM_CODEC_ABI_MISMATCH;
    } else if ctx.is_null() || iface.is_null() || cfg.is_null() {
        res = AOM_CODEC_INVALID_PARAM;
    } else if (*iface).abi_version != AOM_CODEC_INTERNAL_ABI_VERSION {
        res = AOM_CODEC_ABI_MISMATCH;
    } else if (*iface).caps & AOM_CODEC_CAP_ENCODER as aom_codec_caps_t == 0 {
        res = AOM_CODEC_INCAPABLE;
    } else if flags & AOM_CODEC_USE_PSNR as aom_codec_flags_t != 0
        && (*iface).caps & AOM_CODEC_CAP_PSNR as aom_codec_caps_t == 0
    {
        res = AOM_CODEC_INCAPABLE;
    } else if flags & AOM_CODEC_USE_HIGHBITDEPTH as aom_codec_flags_t != 0
        && (*iface).caps & AOM_CODEC_CAP_HIGHBITDEPTH as aom_codec_caps_t == 0
    {
        res = AOM_CODEC_INCAPABLE;
    } else if (*cfg).g_bit_depth as u32 > 8 as u32
        && flags & AOM_CODEC_USE_HIGHBITDEPTH as aom_codec_flags_t == 0 as aom_codec_flags_t
    {
        res = AOM_CODEC_INVALID_PARAM;
        (*ctx).err_detail = b"High bit-depth used without the AOM_CODEC_USE_HIGHBITDEPTH flag.\0"
            as *const u8 as *const core::ffi::c_char;
    } else {
        (*ctx).iface = iface;
        (*ctx).name = (*iface).name;
        (*ctx).priv_0 = 0 as *mut aom_codec_priv_t;
        (*ctx).init_flags = flags;
        (*ctx).config.enc = cfg as *const aom_codec_enc_cfg;
        res = ((*(*ctx).iface).init).expect("non-null function pointer")(ctx);
        if res as u64 != 0 {
            (*ctx).err_detail = if !((*ctx).priv_0).is_null() {
                (*(*ctx).priv_0).err_detail
            } else {
                0 as *const core::ffi::c_char
            };
            aom_codec_destroy(ctx);
        }
    }
    return (if !ctx.is_null() {
        (*ctx).err = res;
        (*ctx).err as u32
    } else {
        res as u32
    }) as aom_codec_err_t;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_codec_enc_config_default"
)]
pub unsafe extern "C-unwind" fn aom_codec_enc_config_default(
    iface: *const aom_codec_iface_t,
    cfg: *mut aom_codec_enc_cfg_t,
    usage: u32,
) -> aom_codec_err_t {
    let mut res: aom_codec_err_t = AOM_CODEC_OK;
    if iface.is_null() || cfg.is_null() {
        res = AOM_CODEC_INVALID_PARAM;
    } else if (*iface).caps & AOM_CODEC_CAP_ENCODER as aom_codec_caps_t == 0 {
        res = AOM_CODEC_INCAPABLE;
    } else {
        res = AOM_CODEC_INVALID_PARAM;
        let mut i: i32 = 0;
        while i < (*iface).enc.cfg_count {
            if (*((*iface).enc.cfgs).offset(i as isize)).g_usage == usage {
                *cfg = *((*iface).enc.cfgs).offset(i as isize);
                res = AOM_CODEC_OK;
                memset(
                    &raw mut (*cfg).encoder_cfg as *mut cfg_options_t as *mut core::ffi::c_void,
                    0,
                    ::core::mem::size_of::<cfg_options_t>() as usize,
                );
                (*cfg).encoder_cfg.super_block_size = 0 as u32;
                (*cfg).encoder_cfg.max_partition_size = 128 as u32;
                (*cfg).encoder_cfg.min_partition_size = 4 as u32;
                (*cfg).encoder_cfg.disable_trellis_quant = 3 as u32;
                break;
            } else {
                i += 1;
            }
        }
    }
    return res;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_codec_encode")]
pub unsafe extern "C-unwind" fn aom_codec_encode(
    ctx: *mut aom_codec_ctx_t,
    img: *const aom_image_t,
    pts: aom_codec_pts_t,
    duration: core::ffi::c_ulong,
    flags: aom_enc_frame_flags_t,
) -> aom_codec_err_t {
    let mut res: aom_codec_err_t = AOM_CODEC_OK;
    if ctx.is_null() || !img.is_null() && duration == 0 {
        res = AOM_CODEC_INVALID_PARAM;
    } else if ((*ctx).iface).is_null() || ((*ctx).priv_0).is_null() {
        res = AOM_CODEC_ERROR;
    } else if (*(*ctx).iface).caps & AOM_CODEC_CAP_ENCODER as aom_codec_caps_t == 0 {
        res = AOM_CODEC_INCAPABLE;
    } else if !img.is_null()
        && ((*img).fmt as u32 & AOM_IMG_FMT_HIGHBITDEPTH as u32 != 0 as u32) as i32
            != ((*ctx).init_flags & AOM_CODEC_USE_HIGHBITDEPTH as aom_codec_flags_t
                != 0 as aom_codec_flags_t) as i32
    {
        res = AOM_CODEC_INVALID_PARAM;
        (*(*ctx).priv_0).err_detail = b"img is high bit-depth and codec was not initialized with AOM_CODEC_USE_HIGHBITDEPTH, or vice versa.\0"
            as *const u8 as *const core::ffi::c_char;
    } else if duration > u32::MAX as core::ffi::c_ulong {
        res = AOM_CODEC_INVALID_PARAM;
    } else {
        let float_excepts: i32 =
            crate::platform::ferrisma_feenableexcept(FE_DIVBYZERO | FE_UNDERFLOW | FE_OVERFLOW)
                as i32;
        res = ((*(*ctx).iface).enc.encode).expect("non-null function pointer")(
            get_alg_priv(ctx),
            img,
            pts,
            duration,
            flags,
        );
        if float_excepts != -1 {
            crate::platform::ferrisma_fedisableexcept(FE_ALL_EXCEPT);
            crate::platform::ferrisma_feenableexcept(float_excepts);
        }
    }
    return (if !ctx.is_null() {
        (*ctx).err = res;
        (*ctx).err as u32
    } else {
        res as u32
    }) as aom_codec_err_t;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_codec_get_cx_data")]
pub unsafe extern "C-unwind" fn aom_codec_get_cx_data(
    ctx: *mut aom_codec_ctx_t,
    iter: *mut aom_codec_iter_t,
) -> *const aom_codec_cx_pkt_t {
    let mut pkt: *const aom_codec_cx_pkt_t = 0 as *const aom_codec_cx_pkt_t;
    if !ctx.is_null() {
        if iter.is_null() {
            (*ctx).err = AOM_CODEC_INVALID_PARAM;
        } else if ((*ctx).iface).is_null() || ((*ctx).priv_0).is_null() {
            (*ctx).err = AOM_CODEC_ERROR;
        } else if (*(*ctx).iface).caps & AOM_CODEC_CAP_ENCODER as aom_codec_caps_t == 0 {
            (*ctx).err = AOM_CODEC_INCAPABLE;
        } else {
            pkt = ((*(*ctx).iface).enc.get_cx_data).expect("non-null function pointer")(
                get_alg_priv(ctx),
                iter,
            );
        }
    }
    if !pkt.is_null() && (*pkt).kind as u32 == AOM_CODEC_CX_FRAME_PKT as i32 as u32 {
        let priv_0: *mut aom_codec_priv_t = (*ctx).priv_0;
        let dst_buf: *mut core::ffi::c_char =
            (*priv_0).enc.cx_data_dst_buf.buf as *mut core::ffi::c_char;
        if !dst_buf.is_null()
            && (*pkt).data.raw.buf != dst_buf as *mut core::ffi::c_void
            && ((*pkt).data.raw.sz)
                .wrapping_add((*priv_0).enc.cx_data_pad_before as usize)
                .wrapping_add((*priv_0).enc.cx_data_pad_after as usize)
                <= (*priv_0).enc.cx_data_dst_buf.sz
        {
            let modified_pkt: *mut aom_codec_cx_pkt_t = &raw mut (*priv_0).enc.cx_data_pkt;
            memcpy(
                dst_buf.offset((*priv_0).enc.cx_data_pad_before as isize) as *mut core::ffi::c_void,
                (*pkt).data.raw.buf,
                (*pkt).data.raw.sz,
            );
            *modified_pkt = *pkt;
            (*modified_pkt).data.raw.buf = dst_buf as *mut core::ffi::c_void;
            (*modified_pkt).data.raw.sz = ((*modified_pkt).data.raw.sz).wrapping_add(
                ((*priv_0).enc.cx_data_pad_before).wrapping_add((*priv_0).enc.cx_data_pad_after)
                    as usize,
            );
            pkt = modified_pkt;
        }
        if dst_buf == (*pkt).data.raw.buf as *mut core::ffi::c_char {
            (*priv_0).enc.cx_data_dst_buf.buf =
                dst_buf.offset((*pkt).data.raw.sz as isize) as *mut core::ffi::c_void;
            (*priv_0).enc.cx_data_dst_buf.sz =
                ((*priv_0).enc.cx_data_dst_buf.sz).wrapping_sub((*pkt).data.raw.sz);
        }
    }
    return pkt;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_codec_set_cx_data_buf"
)]
pub unsafe extern "C-unwind" fn aom_codec_set_cx_data_buf(
    ctx: *mut aom_codec_ctx_t,
    buf: *const aom_fixed_buf_t,
    pad_before: u32,
    pad_after: u32,
) -> aom_codec_err_t {
    if ctx.is_null() || ((*ctx).priv_0).is_null() {
        return AOM_CODEC_INVALID_PARAM;
    }
    if !buf.is_null() {
        (*(*ctx).priv_0).enc.cx_data_dst_buf = *buf;
        (*(*ctx).priv_0).enc.cx_data_pad_before = pad_before;
        (*(*ctx).priv_0).enc.cx_data_pad_after = pad_after;
    } else {
        (*(*ctx).priv_0).enc.cx_data_dst_buf.buf = core::ptr::null_mut::<core::ffi::c_void>();
        (*(*ctx).priv_0).enc.cx_data_dst_buf.sz = 0 as usize;
        (*(*ctx).priv_0).enc.cx_data_pad_before = 0 as u32;
        (*(*ctx).priv_0).enc.cx_data_pad_after = 0 as u32;
    }
    return AOM_CODEC_OK;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_codec_get_preview_frame"
)]
pub unsafe extern "C-unwind" fn aom_codec_get_preview_frame(
    ctx: *mut aom_codec_ctx_t,
) -> *const aom_image_t {
    let mut img: *mut aom_image_t = 0 as *mut aom_image_t;
    if !ctx.is_null() {
        if ((*ctx).iface).is_null() || ((*ctx).priv_0).is_null() {
            (*ctx).err = AOM_CODEC_ERROR;
        } else if (*(*ctx).iface).caps & AOM_CODEC_CAP_ENCODER as aom_codec_caps_t == 0 {
            (*ctx).err = AOM_CODEC_INCAPABLE;
        } else if ((*(*ctx).iface).enc.get_preview).is_none() {
            (*ctx).err = AOM_CODEC_INCAPABLE;
        } else {
            img = ((*(*ctx).iface).enc.get_preview).expect("non-null function pointer")(
                get_alg_priv(ctx),
            );
        }
    }
    return img;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_codec_get_global_headers"
)]
pub unsafe extern "C-unwind" fn aom_codec_get_global_headers(
    ctx: *mut aom_codec_ctx_t,
) -> *mut aom_fixed_buf_t {
    let mut buf: *mut aom_fixed_buf_t = 0 as *mut aom_fixed_buf_t;
    if !ctx.is_null() {
        if ((*ctx).iface).is_null() || ((*ctx).priv_0).is_null() {
            (*ctx).err = AOM_CODEC_ERROR;
        } else if (*(*ctx).iface).caps & AOM_CODEC_CAP_ENCODER as aom_codec_caps_t == 0 {
            (*ctx).err = AOM_CODEC_INCAPABLE;
        } else if ((*(*ctx).iface).enc.get_glob_hdrs).is_none() {
            (*ctx).err = AOM_CODEC_INCAPABLE;
        } else {
            buf = ((*(*ctx).iface).enc.get_glob_hdrs).expect("non-null function pointer")(
                get_alg_priv(ctx),
            );
        }
    }
    return buf;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_codec_enc_config_set"
)]
pub unsafe extern "C-unwind" fn aom_codec_enc_config_set(
    ctx: *mut aom_codec_ctx_t,
    cfg: *const aom_codec_enc_cfg_t,
) -> aom_codec_err_t {
    let mut res: aom_codec_err_t = AOM_CODEC_OK;
    if ctx.is_null() || ((*ctx).iface).is_null() || ((*ctx).priv_0).is_null() || cfg.is_null() {
        res = AOM_CODEC_INVALID_PARAM;
    } else if (*(*ctx).iface).caps & AOM_CODEC_CAP_ENCODER as aom_codec_caps_t == 0 {
        res = AOM_CODEC_INCAPABLE;
    } else {
        res = ((*(*ctx).iface).enc.cfg_set).expect("non-null function pointer")(
            get_alg_priv(ctx),
            cfg,
        );
    }
    return (if !ctx.is_null() {
        (*ctx).err = res;
        (*ctx).err as u32
    } else {
        res as u32
    }) as aom_codec_err_t;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_codec_pkt_list_add"
)]
pub unsafe extern "C-unwind" fn aom_codec_pkt_list_add(
    list: *mut aom_codec_pkt_list,
    pkt: *const aom_codec_cx_pkt,
) -> i32 {
    if (*list).cnt < (*list).max {
        let fresh0 = (*list).cnt;
        (*list).cnt = ((*list).cnt).wrapping_add(1);
        *((*list).pkts).as_mut_ptr().offset(fresh0 as isize) = *pkt;
        return 0;
    }
    return 1;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_codec_pkt_list_get"
)]
pub unsafe extern "C-unwind" fn aom_codec_pkt_list_get(
    list: *mut aom_codec_pkt_list,
    iter: *mut aom_codec_iter_t,
) -> *const aom_codec_cx_pkt_t {
    let mut pkt: *const aom_codec_cx_pkt_t = 0 as *const aom_codec_cx_pkt_t;
    if (*iter).is_null() {
        *iter = ((*list).pkts).as_mut_ptr() as aom_codec_iter_t;
    }
    pkt = *iter as *const aom_codec_cx_pkt_t;
    if (pkt.offset_from(((*list).pkts).as_mut_ptr()) as isize as usize) < (*list).cnt as usize {
        *iter = pkt.offset(1) as aom_codec_iter_t;
    } else {
        pkt = 0 as *const aom_codec_cx_pkt_t;
    }
    return pkt;
}
