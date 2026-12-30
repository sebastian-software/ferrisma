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

use core::mem;

use crate::aom::aom_codec::{aom_codec_destroy, error_from_ctx, get_alg_priv, CodecContext};
use crate::api::{Error, ErrorCode, Picture, StreamInfo};
use crate::av1::av1_dx_iface::{aom_codec_alg_priv, aom_codec_av1_dx};
use crate::av1::decoder::types::FrameWorkerData;
use crate::types::*;

pub(crate) fn dec_open(cfg: &aom_codec_dec_cfg_t) -> Result<CodecContext, Error> {
    // SAFETY: zeroed `aom_codec_ctx_t` is valid for initialization, `iface` is
    // the static AV1 decoder interface, and `cfg` is borrowed only during
    // `init`. On failure, `error_from_ctx` copies any detail string before
    // `aom_codec_destroy` releases partial state.
    unsafe {
        let iface = aom_codec_av1_dx();
        let mut ctx: aom_codec_ctx_t = mem::zeroed();
        if (*iface).abi_version != AOM_CODEC_INTERNAL_ABI_VERSION {
            ctx.err = AOM_CODEC_ABI_MISMATCH;
            return Err(error_from_ctx(&ctx, AOM_CODEC_ABI_MISMATCH));
        }
        if (*iface).caps & AOM_CODEC_CAP_DECODER as aom_codec_caps_t == 0 {
            ctx.err = AOM_CODEC_INCAPABLE;
            return Err(error_from_ctx(&ctx, AOM_CODEC_INCAPABLE));
        }
        ctx.iface = iface;
        ctx.name = (*iface).name;
        ctx.priv_0 = core::ptr::null_mut();
        ctx.init_flags = 0;
        ctx.config.dec = cfg as *const aom_codec_dec_cfg;
        let res = ((*iface).init).expect("non-null function pointer")(&raw mut ctx);
        ctx.err = res;
        if res != AOM_CODEC_OK {
            let err = error_from_ctx(&ctx, res);
            aom_codec_destroy(&raw mut ctx);
            return Err(err);
        }
        Ok(CodecContext::from_initialized(ctx))
    }
}

pub(crate) fn dec_peek_stream_info(data: &[u8]) -> Result<StreamInfo, Error> {
    if data.is_empty() {
        return Err(Error::new(ErrorCode::InvalidParam, None));
    }
    // SAFETY: `aom_codec_av1_dx()` is the static AV1 decoder interface, `data`
    // is a non-empty valid byte slice, and `si` is valid for writes.
    let (res, si) = unsafe {
        let iface = aom_codec_av1_dx();
        let mut si: aom_codec_stream_info_t = mem::zeroed();
        let res = ((*iface).dec.peek_si).expect("non-null function pointer")(
            data.as_ptr(),
            data.len(),
            &raw mut si,
        );
        (res, si)
    };
    if res == AOM_CODEC_OK {
        Ok(StreamInfo::from_raw(si))
    } else {
        Err(Error::new(
            ErrorCode::from_raw(res).unwrap_or(ErrorCode::Unspecified),
            None,
        ))
    }
}

pub(crate) fn dec_stream_info(ctx: &mut CodecContext) -> Result<StreamInfo, Error> {
    // SAFETY: `ctx.ctx` is an initialized decoder context and `si` is valid
    // for writes.
    let (res, si) = unsafe {
        let raw = &raw mut ctx.ctx;
        let mut si: aom_codec_stream_info_t = mem::zeroed();
        let res = ((*(*raw).iface).dec.get_si).expect("non-null function pointer")(
            get_alg_priv(raw),
            &raw mut si,
        );
        (*raw).err = res;
        (res, si)
    };
    if res == AOM_CODEC_OK {
        Ok(StreamInfo::from_raw(si))
    } else {
        Err(ctx.error(res))
    }
}

pub(crate) fn dec_decode(ctx: &mut CodecContext, data: Option<&[u8]>) -> Result<(), Error> {
    ctx.iter = core::ptr::null();
    // SAFETY: `ctx.ctx` is an initialized decoder context. `av1_dx_iface`
    // decodes the input buffer synchronously before returning, so `data` does
    // not need to outlive this call.
    let res = unsafe {
        let raw = &raw mut ctx.ctx;
        let (ptr, len) = match data {
            Some(bytes) => (bytes.as_ptr(), bytes.len()),
            None => (core::ptr::null(), 0),
        };
        let res = ((*(*raw).iface).dec.decode).expect("non-null function pointer")(
            get_alg_priv(raw),
            ptr,
            len,
            core::ptr::null_mut(),
        );
        (*raw).err = res;
        res
    };
    if res == AOM_CODEC_OK {
        Ok(())
    } else {
        Err(ctx.error(res))
    }
}

pub(crate) fn dec_next_picture(ctx: &mut CodecContext) -> Result<Option<Picture<'_>>, Error> {
    // SAFETY: `ctx.ctx` is an initialized decoder context and `ctx.iter` is
    // reset on every `dec_decode` call. The returned `Picture<'_>` borrows
    // `&mut ctx`, preventing any decoding or teardown while the picture view
    // is alive. When `get_frame` returns null, `pbi->error` (reset at the
    // start of `decoder_get_frame`) distinguishes frame-retrieval errors (such
    // as film-grain synthesis failure) from normal exhaustion.
    let err = unsafe {
        let raw = &raw mut ctx.ctx;
        let img = ((*(*raw).iface).dec.get_frame).expect("non-null function pointer")(
            get_alg_priv(raw),
            &raw mut ctx.iter,
        );
        if let Some(img) = img.as_ref() {
            return Ok(Some(Picture::from_raw(img)));
        }
        let priv_ptr = (*raw).priv_0.cast::<aom_codec_alg_priv>();
        let mut failure = None;
        if !priv_ptr.is_null() && !(*priv_ptr).frame_worker.is_null() {
            let worker = (*(*priv_ptr).frame_worker).data1.cast::<FrameWorkerData>();
            if !worker.is_null() && !(*worker).pbi.is_null() {
                let err = &(*(*worker).pbi).error;
                if err.error_code != AOM_CODEC_OK {
                    (*raw).err = err.error_code;
                    let detail = (err.has_detail != 0).then(|| {
                        core::ffi::CStr::from_ptr(err.detail.as_ptr())
                            .to_string_lossy()
                            .into_owned()
                    });
                    failure = Some((err.error_code, detail));
                }
            }
        }
        failure
    };
    match err {
        Some((code, detail)) => Err(Error::new(
            ErrorCode::from_raw(code).unwrap_or(ErrorCode::Unspecified),
            detail,
        )),
        None => Ok(None),
    }
}

pub(crate) fn dec_qmatrix_levels(ctx: &CodecContext) -> Option<[i32; 3]> {
    // SAFETY: `ctx` is an open AV1 decoder context and no worker threads run
    // between decode calls, so reading `pbi->common.quant_params` is valid.
    unsafe {
        let priv_ptr = ctx.raw().priv_0.cast::<aom_codec_alg_priv>();
        if priv_ptr.is_null() || (*priv_ptr).frame_worker.is_null() {
            return None;
        }
        let worker = (*(*priv_ptr).frame_worker).data1.cast::<FrameWorkerData>();
        if worker.is_null() || (*worker).pbi.is_null() {
            return None;
        }
        let quant = &(*(*worker).pbi).common.quant_params;
        quant.using_qmatrix.then_some([
            quant.qmatrix_level_y,
            quant.qmatrix_level_u,
            quant.qmatrix_level_v,
        ])
    }
}
