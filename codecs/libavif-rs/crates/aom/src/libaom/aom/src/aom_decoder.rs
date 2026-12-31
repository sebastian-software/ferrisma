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

use ::core::ffi::{c_char, CStr};

use crate::aom::aom_codec::{aom_codec_destroy, error_from_ctx, get_alg_priv, CodecContext};
use crate::api::{Error, Picture, StreamInfo};
use crate::av1::av1_dx_iface::{aom_codec_alg_priv, aom_codec_av1_dx};
use crate::av1::decoder::types::FrameWorkerData;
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
        iface: *const aom_codec_iface_t,
        name: *const c_char,
        cfg: *const aom_codec_dec_cfg_t,
    ) -> aom_codec_ctx_t {
        aom_codec_ctx_t {
            name,
            iface,
            err: AOM_CODEC_OK,
            err_detail: ::core::ptr::null(),
            init_flags: 0,
            config: aom_codec_ctx_config { dec: cfg },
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
}

pub(crate) fn dec_open(cfg: &aom_codec_dec_cfg_t) -> Result<CodecContext, Error> {
    let iface = aom_codec_av1_dx();
    // SAFETY: `iface` is the static AV1 decoder interface, `cfg` is borrowed
    // only during `init`, and `aom_codec_destroy` releases partial state on
    // failure after `error_from_ctx` copies any detail string.
    unsafe {
        let mut ctx = core::make_dec_codec_ctx(
            ::core::ptr::null(),
            ::core::ptr::null(),
            ::core::ptr::null(),
        );
        if let Err(code) = core::validate_dec_open((*iface).abi_version, (*iface).caps) {
            ctx.err = code;
            return Err(error_from_ctx(&ctx, code));
        }
        ctx = core::make_dec_codec_ctx(iface, (*iface).name, ::core::ptr::from_ref(cfg));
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
        return Err(core::error_from_dec_code(AOM_CODEC_INVALID_PARAM, None));
    }
    let iface = aom_codec_av1_dx();
    let mut si = core::empty_stream_info();
    // SAFETY: `aom_codec_av1_dx()` is the static AV1 decoder interface, `data`
    // is a non-empty valid byte slice, and `si` is valid for writes.
    let res = unsafe {
        ((*iface).dec.peek_si).expect("non-null function pointer")(
            data.as_ptr(),
            data.len(),
            &raw mut si,
        )
    };
    core::stream_info_from_status(res, si)
}

pub(crate) fn dec_stream_info(ctx: &mut CodecContext) -> Result<StreamInfo, Error> {
    let mut si = core::empty_stream_info();
    // SAFETY: `ctx.ctx` is an initialized decoder context and `si` is valid
    // for writes.
    let res = unsafe {
        let raw = &raw mut ctx.ctx;
        let res = ((*(*raw).iface).dec.get_si).expect("non-null function pointer")(
            get_alg_priv(raw),
            &raw mut si,
        );
        (*raw).err = res;
        res
    };
    if res == AOM_CODEC_OK {
        Ok(StreamInfo::from_raw(si))
    } else {
        Err(ctx.error(res))
    }
}

pub(crate) fn dec_decode(ctx: &mut CodecContext, data: Option<&[u8]>) -> Result<(), Error> {
    ctx.iter = ::core::ptr::null();
    let (ptr, len) = core::decode_input_slice(data);
    // SAFETY: `ctx.ctx` is an initialized decoder context. `av1_dx_iface`
    // decodes the input buffer synchronously before returning, so `data` does
    // not need to outlive this call.
    let res = unsafe {
        let raw = &raw mut ctx.ctx;
        let res = ((*(*raw).iface).dec.decode).expect("non-null function pointer")(
            get_alg_priv(raw),
            ptr,
            len,
            ::core::ptr::null_mut(),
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
    let failure = unsafe {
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
                let err_ptr = &raw const (*(*worker).pbi).error;
                let code = (*err_ptr).error_code;
                if code != AOM_CODEC_OK {
                    (*raw).err = code;
                    let detail = ((*err_ptr).has_detail != 0).then(|| {
                        CStr::from_ptr((&raw const (*err_ptr).detail).cast::<c_char>())
                            .to_string_lossy()
                            .into_owned()
                    });
                    failure = Some((code, detail));
                }
            }
        }
        failure
    };
    match failure {
        Some((code, detail)) => Err(core::error_from_dec_code(code, detail)),
        None => Ok(None),
    }
}

pub(crate) fn dec_qmatrix_levels(ctx: &CodecContext) -> Option<[i32; 3]> {
    // SAFETY: `ctx` is an open AV1 decoder context and no worker threads run
    // between decode calls, so reading `pbi->common.quant_params` fields via
    // raw pointers is valid.
    let (using_qmatrix, y, u, v) = unsafe {
        let priv_ptr = ctx.raw().priv_0.cast::<aom_codec_alg_priv>();
        if priv_ptr.is_null() || (*priv_ptr).frame_worker.is_null() {
            return None;
        }
        let worker = (*(*priv_ptr).frame_worker).data1.cast::<FrameWorkerData>();
        if worker.is_null() || (*worker).pbi.is_null() {
            return None;
        }
        let quant = &raw const (*(*worker).pbi).common.quant_params;
        (
            (*quant).using_qmatrix,
            (*quant).qmatrix_level_y,
            (*quant).qmatrix_level_u,
            (*quant).qmatrix_level_v,
        )
    };
    core::qmatrix_levels(using_qmatrix, y, u, v)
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
