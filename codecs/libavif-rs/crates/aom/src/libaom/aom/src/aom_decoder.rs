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

use crate::aom::aom_codec::{error_from_ctx, CodecContext};
use crate::api::{Error, Picture, StreamInfo};
use crate::av1::av1_dx_iface::{aom_codec_alg_priv, aom_codec_av1_dx};
use crate::av1::decoder::types::{AV1Decoder, FrameWorkerData};
use crate::types::*;

#[forbid(unsafe_code)]
mod core {
    use ::core::ffi::c_char;

    use crate::api::{Error, ErrorCode, StreamInfo};
    use crate::types::*;

    pub(super) const fn validate_dec_open(
        abi_version: i32,
        caps: aom_codec_caps_t,
    ) -> Result<(), aom_codec_err_t> {
        if abi_version != AOM_CODEC_INTERNAL_ABI_VERSION {
            return Err(AOM_CODEC_ABI_MISMATCH);
        }
        if caps & AOM_CODEC_CAP_DECODER as aom_codec_caps_t == 0 {
            return Err(AOM_CODEC_INCAPABLE);
        }
        Ok(())
    }

    pub(super) fn make_dec_codec_ctx(
        init: Option<(&aom_codec_iface_t, &aom_codec_dec_cfg_t)>,
    ) -> aom_codec_ctx_t {
        let (iface, name, dec) = match init {
            Some((i, cfg)) => (::core::ptr::from_ref(i), i.name, ::core::ptr::from_ref(cfg)),
            None => (
                ::core::ptr::null(),
                ::core::ptr::null(),
                ::core::ptr::null(),
            ),
        };
        aom_codec_ctx_t {
            name,
            iface,
            err: AOM_CODEC_OK,
            err_detail: ::core::ptr::null(),
            init_flags: 0,
            config: aom_codec_ctx_config { dec },
            priv_0: ::core::ptr::null_mut(),
        }
    }

    pub(super) const fn empty_stream_info() -> aom_codec_stream_info_t {
        aom_codec_stream_info_t {
            w: 0,
            h: 0,
            is_kf: 0,
            number_spatial_layers: 0,
            number_temporal_layers: 0,
            is_annexb: 0,
        }
    }

    pub(super) fn decode_input_slice(data: Option<&[u8]>) -> (*const u8, usize) {
        match data {
            Some(bytes) => (bytes.as_ptr(), bytes.len()),
            None => (::core::ptr::null(), 0),
        }
    }

    pub(super) fn error_from_dec_code(code: aom_codec_err_t, detail: Option<String>) -> Error {
        Error::new(
            ErrorCode::from_raw(code).unwrap_or(ErrorCode::Unspecified),
            detail,
        )
    }

    pub(super) fn stream_info_from_status(
        res: aom_codec_err_t,
        si: aom_codec_stream_info_t,
    ) -> Result<StreamInfo, Error> {
        if res == AOM_CODEC_OK {
            Ok(StreamInfo::from_raw(si))
        } else {
            Err(error_from_dec_code(res, None))
        }
    }

    pub(super) const fn qmatrix_levels(
        using_qmatrix: bool,
        y: i32,
        u: i32,
        v: i32,
    ) -> Option<[i32; 3]> {
        if using_qmatrix {
            Some([y, u, v])
        } else {
            None
        }
    }

    pub(super) fn detail_from_c_array(buf: &[c_char]) -> String {
        let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        let bytes: Vec<u8> = buf[..len].iter().map(|&c| c as u8).collect();
        String::from_utf8_lossy(&bytes).into_owned()
    }
}

fn dx_iface() -> &'static aom_codec_iface_t {
    // SAFETY: `aom_codec_av1_dx()` returns the immutable static AV1 decoder
    // interface table.
    unsafe { &*aom_codec_av1_dx() }
}

fn active_pbi(ctx: &CodecContext) -> Option<&AV1Decoder> {
    let priv_ptr = ctx.raw().priv_0.cast::<aom_codec_alg_priv>();
    if priv_ptr.is_null() {
        return None;
    }
    // SAFETY: `ctx` is an open AV1 decoder context and no worker threads run
    // between decode calls; each pointer is checked non-null before deref.
    unsafe {
        let w = (*priv_ptr).frame_worker.as_ref()?;
        w.data1.cast::<FrameWorkerData>().as_ref()?.pbi.as_ref()
    }
}

pub(crate) fn dec_open(cfg: &aom_codec_dec_cfg_t) -> Result<CodecContext, Error> {
    let iface = dx_iface();
    if let Err(code) = core::validate_dec_open(iface.abi_version, iface.caps) {
        let mut ctx = core::make_dec_codec_ctx(None);
        ctx.err = code;
        return Err(error_from_ctx(&ctx, code));
    }
    let mut ctx = core::make_dec_codec_ctx(Some((iface, cfg)));
    let init = iface.init.expect("non-null");
    // SAFETY: `ctx` references the static AV1 decoder interface and `cfg` is borrowed for `init`.
    let res = unsafe { init(&raw mut ctx) };
    ctx.err = res;
    let owned = CodecContext::from_initialized(ctx);
    if res != AOM_CODEC_OK {
        let err = owned.error(res);
        drop(owned);
        return Err(err);
    }
    Ok(owned)
}

pub(crate) fn dec_peek_stream_info(data: &[u8]) -> Result<StreamInfo, Error> {
    if data.is_empty() {
        return Err(core::error_from_dec_code(AOM_CODEC_INVALID_PARAM, None));
    }
    let mut si = core::empty_stream_info();
    let peek = dx_iface().dec.peek_si.expect("non-null");
    // SAFETY: `peek` is from the static decoder interface, `data` is non-empty, `si` is writable.
    let res = unsafe { peek(data.as_ptr(), data.len(), &raw mut si) };
    core::stream_info_from_status(res, si)
}

enum DecCtxOp<'a> {
    GetSi(&'a mut aom_codec_stream_info_t),
    Decode(Option<&'a [u8]>),
}

fn call_dec_ctx(ctx: &mut CodecContext, op: DecCtxOp<'_>) -> aom_codec_err_t {
    let (iface, priv_0) = (ctx.ctx.iface, ctx.ctx.priv_0.cast());
    let (ptr, len) = match &op {
        DecCtxOp::Decode(d) => core::decode_input_slice(*d),
        DecCtxOp::GetSi(_) => (::core::ptr::null(), 0),
    };
    let null = ::core::ptr::null_mut();
    // SAFETY: `ctx.ctx` is an initialized decoder context; `si` is writable and
    // any input slice lives for the duration of the decode call.
    unsafe {
        match op {
            DecCtxOp::GetSi(si) => ((*iface).dec.get_si).expect("non-null")(priv_0, si),
            DecCtxOp::Decode(_) => ((*iface).dec.decode).expect("non-null")(priv_0, ptr, len, null),
        }
    }
}

pub(crate) fn dec_stream_info(ctx: &mut CodecContext) -> Result<StreamInfo, Error> {
    let mut si = core::empty_stream_info();
    let res = call_dec_ctx(ctx, DecCtxOp::GetSi(&mut si));
    ctx.ctx.err = res;
    if res == AOM_CODEC_OK {
        Ok(StreamInfo::from_raw(si))
    } else {
        Err(ctx.error(res))
    }
}

pub(crate) fn dec_decode(ctx: &mut CodecContext, data: Option<&[u8]>) -> Result<(), Error> {
    ctx.iter = ::core::ptr::null();
    let res = call_dec_ctx(ctx, DecCtxOp::Decode(data));
    ctx.ctx.err = res;
    if res == AOM_CODEC_OK {
        Ok(())
    } else {
        Err(ctx.error(res))
    }
}

pub(crate) fn dec_next_picture(ctx: &mut CodecContext) -> Result<Option<Picture<'_>>, Error> {
    let (iface, priv_0, iter) = (ctx.ctx.iface, ctx.ctx.priv_0.cast(), &raw mut ctx.iter);
    // SAFETY: `ctx.ctx` is an initialized decoder context; returned `Picture` borrows `&mut ctx`.
    let img = unsafe { ((*iface).dec.get_frame).expect("non-null")(priv_0, iter).as_ref() };
    if let Some(img) = img {
        return Ok(Some(Picture::from_raw(img)));
    }
    let failure = active_pbi(ctx).and_then(|pbi| {
        let code = pbi.error.error_code;
        (code != AOM_CODEC_OK).then(|| {
            let detail =
                (pbi.error.has_detail != 0).then(|| core::detail_from_c_array(&pbi.error.detail));
            (code, detail)
        })
    });
    match failure {
        Some((code, detail)) => {
            ctx.ctx.err = code;
            Err(core::error_from_dec_code(code, detail))
        }
        None => Ok(None),
    }
}

pub(crate) fn dec_qmatrix_levels(ctx: &CodecContext) -> Option<[i32; 3]> {
    let q = &active_pbi(ctx)?.common.quant_params;
    core::qmatrix_levels(
        q.using_qmatrix,
        q.qmatrix_level_y,
        q.qmatrix_level_u,
        q.qmatrix_level_v,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::ErrorCode;

    #[test]
    fn dec_open_validation_and_helpers() {
        assert_eq!(
            core::validate_dec_open(
                AOM_CODEC_INTERNAL_ABI_VERSION,
                AOM_CODEC_CAP_DECODER as aom_codec_caps_t
            ),
            Ok(())
        );
        assert_eq!(
            core::validate_dec_open(
                AOM_CODEC_INTERNAL_ABI_VERSION + 1,
                AOM_CODEC_CAP_DECODER as aom_codec_caps_t
            ),
            Err(AOM_CODEC_ABI_MISMATCH)
        );
        assert_eq!(
            core::validate_dec_open(AOM_CODEC_INTERNAL_ABI_VERSION, 0),
            Err(AOM_CODEC_INCAPABLE)
        );

        let (ptr, len) = core::decode_input_slice(None);
        assert!(ptr.is_null());
        assert_eq!(len, 0);
        let sample = [1u8, 2, 3];
        let (ptr, len) = core::decode_input_slice(Some(&sample));
        assert_eq!(ptr, sample.as_ptr());
        assert_eq!(len, 3);

        assert_eq!(core::qmatrix_levels(false, 1, 2, 3), None);
        assert_eq!(core::qmatrix_levels(true, 4, 5, 6), Some([4, 5, 6]));
    }

    #[test]
    fn dec_open_flush_and_peek_empty_under_miri() {
        let err = dec_peek_stream_info(&[]).unwrap_err();
        assert_eq!(err.code(), ErrorCode::InvalidParam);

        let cfg = aom_codec_dec_cfg_t {
            threads: 1,
            w: 0,
            h: 0,
            allow_lowbitdepth: 1,
        };
        let mut ctx = dec_open(&cfg).expect("decoder open should succeed");
        let si = dec_stream_info(&mut ctx).expect("initial stream info");
        assert_eq!(si.width, 0);
        assert_eq!(si.height, 0);
        assert_eq!(dec_qmatrix_levels(&ctx), None);

        // Flush with `None` and verify `dec_next_picture` cleanly returns `None`.
        dec_decode(&mut ctx, None).expect("flush decode should succeed");
        assert!(dec_next_picture(&mut ctx)
            .expect("no frame available")
            .is_none());
    }
}
