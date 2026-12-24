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
 * \brief Provides the high level interface to wrap decoder algorithms.
 *
 */

// Ported from upstream/aom/aom/src/aom_decoder.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::aom::aom_codec::aom_codec_destroy;
use crate::types::*;
use libc::memset;

unsafe extern "C-unwind" fn get_alg_priv(ctx: *mut aom_codec_ctx_t) -> *mut aom_codec_alg_priv_t {
    return (*ctx).priv_0 as *mut aom_codec_alg_priv_t;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_codec_dec_init_ver"
)]
pub unsafe extern "C-unwind" fn aom_codec_dec_init_ver(
    ctx: *mut aom_codec_ctx_t,
    iface: *const aom_codec_iface_t,
    cfg: *const aom_codec_dec_cfg_t,
    flags: aom_codec_flags_t,
    ver: i32,
) -> aom_codec_err_t {
    let mut res: aom_codec_err_t = AOM_CODEC_OK;
    if ver != AOM_DECODER_ABI_VERSION {
        res = AOM_CODEC_ABI_MISMATCH;
    } else if ctx.is_null() || iface.is_null() {
        res = AOM_CODEC_INVALID_PARAM;
    } else if (*iface).abi_version != AOM_CODEC_INTERNAL_ABI_VERSION {
        res = AOM_CODEC_ABI_MISMATCH;
    } else if (*iface).caps & AOM_CODEC_CAP_DECODER as aom_codec_caps_t == 0 {
        res = AOM_CODEC_INCAPABLE;
    } else {
        memset(
            ctx as *mut core::ffi::c_void,
            0,
            ::core::mem::size_of::<aom_codec_ctx_t>() as usize,
        );
        (*ctx).iface = iface;
        (*ctx).name = (*iface).name;
        (*ctx).priv_0 = 0 as *mut aom_codec_priv_t;
        (*ctx).init_flags = flags;
        (*ctx).config.dec = cfg as *const aom_codec_dec_cfg;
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
    export_name = "ferrisma_aom_codec_peek_stream_info"
)]
pub unsafe extern "C-unwind" fn aom_codec_peek_stream_info(
    iface: *const aom_codec_iface_t,
    data: *const u8,
    data_sz: usize,
    si: *mut aom_codec_stream_info_t,
) -> aom_codec_err_t {
    let mut res: aom_codec_err_t = AOM_CODEC_OK;
    if iface.is_null() || data.is_null() || data_sz == 0 || si.is_null() {
        res = AOM_CODEC_INVALID_PARAM;
    } else {
        (*si).w = 0 as u32;
        (*si).h = 0 as u32;
        res = ((*iface).dec.peek_si).expect("non-null function pointer")(data, data_sz, si);
    }
    return res;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_codec_get_stream_info"
)]
pub unsafe extern "C-unwind" fn aom_codec_get_stream_info(
    ctx: *mut aom_codec_ctx_t,
    si: *mut aom_codec_stream_info_t,
) -> aom_codec_err_t {
    let mut res: aom_codec_err_t = AOM_CODEC_OK;
    if ctx.is_null() || si.is_null() {
        res = AOM_CODEC_INVALID_PARAM;
    } else if ((*ctx).iface).is_null() || ((*ctx).priv_0).is_null() {
        res = AOM_CODEC_ERROR;
    } else {
        (*si).w = 0 as u32;
        (*si).h = 0 as u32;
        res =
            ((*(*ctx).iface).dec.get_si).expect("non-null function pointer")(get_alg_priv(ctx), si);
    }
    return (if !ctx.is_null() {
        (*ctx).err = res;
        (*ctx).err as u32
    } else {
        res as u32
    }) as aom_codec_err_t;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_codec_decode")]
pub unsafe extern "C-unwind" fn aom_codec_decode(
    ctx: *mut aom_codec_ctx_t,
    data: *const u8,
    data_sz: usize,
    user_priv: *mut core::ffi::c_void,
) -> aom_codec_err_t {
    let mut res: aom_codec_err_t = AOM_CODEC_OK;
    if ctx.is_null() {
        res = AOM_CODEC_INVALID_PARAM;
    } else if ((*ctx).iface).is_null() || ((*ctx).priv_0).is_null() {
        res = AOM_CODEC_ERROR;
    } else {
        res = ((*(*ctx).iface).dec.decode).expect("non-null function pointer")(
            get_alg_priv(ctx),
            data,
            data_sz,
            user_priv,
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
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_codec_get_frame")]
pub unsafe extern "C-unwind" fn aom_codec_get_frame(
    ctx: *mut aom_codec_ctx_t,
    iter: *mut aom_codec_iter_t,
) -> *mut aom_image_t {
    let mut img: *mut aom_image_t = 0 as *mut aom_image_t;
    if ctx.is_null() || iter.is_null() || ((*ctx).iface).is_null() || ((*ctx).priv_0).is_null() {
        img = 0 as *mut aom_image_t;
    } else {
        img = ((*(*ctx).iface).dec.get_frame).expect("non-null function pointer")(
            get_alg_priv(ctx),
            iter,
        );
    }
    return img;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_codec_set_frame_buffer_functions"
)]
pub unsafe extern "C-unwind" fn aom_codec_set_frame_buffer_functions(
    ctx: *mut aom_codec_ctx_t,
    cb_get: aom_get_frame_buffer_cb_fn_t,
    cb_release: aom_release_frame_buffer_cb_fn_t,
    cb_priv: *mut core::ffi::c_void,
) -> aom_codec_err_t {
    let mut res: aom_codec_err_t = AOM_CODEC_OK;
    if ctx.is_null() || cb_get.is_none() || cb_release.is_none() {
        res = AOM_CODEC_INVALID_PARAM;
    } else if ((*ctx).iface).is_null() || ((*ctx).priv_0).is_null() {
        res = AOM_CODEC_ERROR;
    } else if (*(*ctx).iface).caps & AOM_CODEC_CAP_EXTERNAL_FRAME_BUFFER as aom_codec_caps_t == 0 {
        res = AOM_CODEC_INCAPABLE;
    } else {
        res = ((*(*ctx).iface).dec.set_fb_fn).expect("non-null function pointer")(
            get_alg_priv(ctx),
            cb_get,
            cb_release,
            cb_priv,
        );
    }
    return (if !ctx.is_null() {
        (*ctx).err = res;
        (*ctx).err as u32
    } else {
        res as u32
    }) as aom_codec_err_t;
}
