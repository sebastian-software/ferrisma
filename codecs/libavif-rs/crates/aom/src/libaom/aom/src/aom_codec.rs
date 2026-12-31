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
 * \brief Provides the high level interface to wrap codec algorithms.
 *
 */

// Ported from upstream/aom/aom/src/aom_codec.c.

use ::core::ffi::CStr;

use crate::aom::aom_image::zeroed_image;
use crate::api::Error;
use crate::platform::libm::vsnprintf;
use crate::types::*;

pub const VERSION_MAJOR: i32 = 3;
pub const VERSION_MINOR: i32 = 15;
pub const VERSION_PATCH: i32 = 2;
pub const VERSION_PACKED: i32 = VERSION_MAJOR << 16 | VERSION_MINOR << 8 | VERSION_PATCH;
pub const VERSION_STR: &str = "v3.15.2";

#[forbid(unsafe_code)]
mod core {
    use crate::api::{Error, ErrorCode};
    use crate::platform::c_assert;
    use crate::types::*;

    pub(crate) const fn err_code_to_str(err: u32) -> &'static str {
        match err {
            0 => "Success",
            1 => "Unspecified internal error",
            2 => "Memory allocation error",
            3 => "ABI version mismatch",
            4 => "Codec does not implement requested capability",
            5 => "Bitstream not supported by this decoder",
            6 => "Bitstream required feature not supported by this decoder",
            7 => "Corrupt frame detected",
            8 => "Invalid parameter",
            9 => "End of iterated list",
            _ => "Unrecognized error code",
        }
    }

    pub(super) fn build_error(code: aom_codec_err_t, detail: Option<String>) -> Error {
        Error::new(
            ErrorCode::from_raw(code).unwrap_or(ErrorCode::Unspecified),
            detail,
        )
    }

    pub(super) fn clear_destroyed_ctx(ctx: &mut aom_codec_ctx_t) {
        ctx.iface = ::core::ptr::null();
        ctx.name = ::core::ptr::null();
        ctx.priv_0 = ::core::ptr::null_mut();
        ctx.err = AOM_CODEC_OK;
    }

    /// Writes a NUL-terminated C string into `dst`, truncating to at most
    /// `dst.len() - 1` bytes and stopping at the first NUL byte in `msg`.
    #[cfg(any(feature = "encode", test))]
    pub(crate) fn write_c_string(dst: &mut [::core::ffi::c_char], msg: &[u8]) {
        if dst.is_empty() {
            return;
        }
        let max_bytes = dst.len() - 1;
        let mut written = 0usize;
        for &b in msg {
            if b == 0 || written >= max_bytes {
                break;
            }
            dst[written] = b as ::core::ffi::c_char;
            written += 1;
        }
        dst[written] = 0;
    }

    /// Sets `info.error_code` and optional detail bytes matching `set_error`'s
    /// `sz - 1` truncation contract (`vsnprintf(detail, sz - 1, ...)` + trailing
    /// NUL at `detail[sz - 1]`). Returns `Some(error_code)` when `setjmp != 0`.
    #[cfg(any(feature = "encode", test))]
    pub(super) fn set_error_static(
        info: &mut aom_internal_error_info,
        error: aom_codec_err_t,
        msg: Option<&[u8]>,
    ) -> Option<i32> {
        info.error_code = error;
        info.has_detail = 0;
        if let Some(bytes) = msg {
            info.has_detail = 1;
            let sz = info.detail.len();
            if sz > 1 {
                write_c_string(&mut info.detail[..sz - 1], bytes);
                info.detail[sz - 1] = 0;
            } else if sz == 1 {
                info.detail[0] = 0;
            }
        }
        (info.setjmp != 0).then_some(info.error_code as i32)
    }

    /// Copies error code and optional detail string from `src` to `dst`,
    /// returning `Some(error_code)` when `dst.setjmp != 0`.
    pub(super) fn copy_error_info(
        dst: &mut aom_internal_error_info,
        src: &aom_internal_error_info,
    ) -> Option<i32> {
        c_assert!(
            src.setjmp == 0,
            c"!src->setjmp",
            c"upstream/aom/aom/src/aom_codec.c",
            173,
            c"aom_internal_error_copy"
        );
        dst.error_code = src.error_code;
        dst.has_detail = 0;
        if src.has_detail != 0 {
            dst.has_detail = 1;
            let sz = dst.detail.len();
            if sz > 1 {
                let max_bytes = sz - 2;
                let mut written = 0usize;
                for &ch in &src.detail {
                    if ch == 0 || written >= max_bytes {
                        break;
                    }
                    dst.detail[written] = ch;
                    written += 1;
                }
                dst.detail[written] = 0;
                dst.detail[sz - 1] = 0;
            } else if sz == 1 {
                dst.detail[0] = 0;
            }
        }
        (dst.setjmp != 0).then_some(dst.error_code as i32)
    }

    #[inline]
    pub(super) fn merge_corrupted_flag(corrupted: &mut i32, value: i32) {
        *corrupted |= value;
    }

    #[inline]
    pub(super) fn prepare_error_format(
        info: &mut aom_internal_error_info,
        error: aom_codec_err_t,
        has_fmt: bool,
    ) -> Option<(&mut [::core::ffi::c_char], usize)> {
        info.error_code = error;
        info.has_detail = 0;
        if has_fmt {
            let sz = info.detail.len();
            info.has_detail = 1;
            Some((&mut info.detail, sz - 1))
        } else {
            None
        }
    }

    #[inline]
    pub(super) fn assert_not_setjmp(info: &aom_internal_error_info) {
        c_assert!(
            info.setjmp == 0,
            c"!info->setjmp",
            c"upstream/aom/aom/src/aom_codec.c",
            156,
            c"aom_set_error"
        );
    }

    #[inline]
    pub(super) fn assert_distinct_error_info(same_addr: bool) {
        c_assert!(
            !same_addr,
            c"info != src",
            c"upstream/aom/aom/src/aom_codec.c",
            172,
            c"aom_internal_error_copy"
        );
    }

    pub(super) fn destroy_flow(
        ctx: Option<&mut aom_codec_ctx_t>,
        destroy: impl FnOnce(*const aom_codec_iface_t, *mut aom_codec_alg_priv_t),
    ) -> aom_codec_err_t {
        let Some(ctx_ref) = ctx else {
            return AOM_CODEC_INVALID_PARAM;
        };
        if ctx_ref.iface.is_null() || ctx_ref.priv_0.is_null() {
            ctx_ref.err = AOM_CODEC_ERROR;
            return AOM_CODEC_ERROR;
        }
        destroy(ctx_ref.iface, ctx_ref.priv_0.cast());
        clear_destroyed_ctx(ctx_ref);
        AOM_CODEC_OK
    }

    pub(super) fn format_and_check_error(
        info: &mut aom_internal_error_info,
        error: aom_codec_err_t,
        has_fmt: bool,
        mut do_vsnprintf: impl FnMut(*mut ::core::ffi::c_char, usize),
    ) -> Option<i32> {
        if let Some((detail, max_len)) = prepare_error_format(info, error, has_fmt) {
            do_vsnprintf(detail.as_mut_ptr(), max_len);
            detail[max_len] = 0;
        }
        (info.setjmp != 0).then_some(info.error_code as i32)
    }

    pub(super) fn find_ctrl_fn(
        ctrl_maps: *const aom_codec_ctrl_fn_map_t,
        ctrl_id: i32,
        mut read_at: impl FnMut(*const aom_codec_ctrl_fn_map_t, usize) -> (i32, aom_codec_control_fn_t),
    ) -> Result<aom_codec_control_fn_t, Option<aom_codec_err_t>> {
        if ctrl_maps.is_null() {
            return Err(Some(AOM_CODEC_ERROR));
        }
        let mut idx = 0usize;
        loop {
            let (id, f) = read_at(ctrl_maps, idx);
            if id == 0 && f.is_none() {
                return Err(None);
            }
            if id == ctrl_id {
                return Ok(f);
            }
            idx += 1;
        }
    }

    pub(super) fn control_flow(
        ctx: Option<&mut aom_codec_ctx_t>,
        ctrl_id: i32,
        mut find_and_run: impl FnMut(
            *const aom_codec_iface_t,
            *mut aom_codec_priv_t,
            i32,
        ) -> Option<aom_codec_err_t>,
        set_invalid_detail: impl FnOnce(*mut aom_codec_priv_t),
    ) -> aom_codec_err_t {
        let Some(ctx_ref) = ctx else {
            return AOM_CODEC_INVALID_PARAM;
        };
        if ctrl_id == 0 {
            ctx_ref.err = AOM_CODEC_INVALID_PARAM;
            return AOM_CODEC_INVALID_PARAM;
        }
        let (iface, priv_0) = (ctx_ref.iface, ctx_ref.priv_0);
        if iface.is_null() || priv_0.is_null() {
            ctx_ref.err = AOM_CODEC_ERROR;
            return AOM_CODEC_ERROR;
        }
        if let Some(err) = find_and_run(iface, priv_0, ctrl_id) {
            ctx_ref.err = err;
            return err;
        }
        ctx_ref.err = AOM_CODEC_ERROR;
        set_invalid_detail(priv_0);
        AOM_CODEC_ERROR
    }
}

pub(crate) use self::core::err_code_to_str;
#[cfg(any(feature = "encode", test))]
pub(crate) use self::core::write_c_string;

/// Owned, initialized libaom encoder or decoder context together with its
/// packet/picture iteration cursor.
pub(crate) struct CodecContext {
    pub(crate) ctx: aom_codec_ctx_t,
    pub(crate) iter: aom_codec_iter_t,
}

// SAFETY: an initialized libaom context has no thread-local affinity; between
// calls its worker threads are idle waiting on work.
unsafe impl Send for CodecContext {}

impl CodecContext {
    pub(crate) fn from_initialized(ctx: aom_codec_ctx_t) -> Self {
        Self {
            ctx,
            iter: ::core::ptr::null(),
        }
    }

    #[cfg(feature = "decode")]
    pub(crate) fn raw(&self) -> &aom_codec_ctx_t {
        &self.ctx
    }

    pub(crate) fn error(&self, code: aom_codec_err_t) -> Error {
        error_from_ctx(&self.ctx, code)
    }

    pub(crate) fn control_int(&mut self, ctrl_id: i32, value: i32) -> Result<(), Error> {
        // SAFETY: `self.ctx` is initialized and the caller selected a control
        // ID whose libaom variadic parameter is `c_int`.
        let err = unsafe { aom_codec_control(&raw mut self.ctx, ctrl_id, value) };
        if err == AOM_CODEC_OK {
            Ok(())
        } else {
            Err(self.error(err))
        }
    }

    pub(crate) fn control_uint(&mut self, ctrl_id: i32, value: u32) -> Result<(), Error> {
        // SAFETY: `self.ctx` is initialized and the caller selected a control
        // ID whose libaom variadic parameter is `c_uint`.
        let err = unsafe { aom_codec_control(&raw mut self.ctx, ctrl_id, value) };
        if err == AOM_CODEC_OK {
            Ok(())
        } else {
            Err(self.error(err))
        }
    }

    #[cfg(feature = "encode")]
    pub(crate) fn set_option(&mut self, name: &CStr, value: &CStr) -> Result<(), Error> {
        if self.ctx.iface.is_null() || self.ctx.priv_0.is_null() {
            self.ctx.err = AOM_CODEC_ERROR;
            return Err(self.error(AOM_CODEC_ERROR));
        }
        let (iface, p, n, v) = (
            self.ctx.iface,
            self.ctx.priv_0.cast(),
            name.as_ptr(),
            value.as_ptr(),
        );
        // SAFETY: `self.ctx` is initialized, `iface` and `priv_0` are non-null,
        // and `name`/`value` are valid NUL-terminated strings for the call.
        let err = unsafe { (*iface).set_option.map_or(AOM_CODEC_ERROR, |f| f(p, n, v)) };
        self.ctx.err = err;
        if err == AOM_CODEC_OK {
            Ok(())
        } else {
            Err(self.error(err))
        }
    }

    pub(crate) fn new_frame_image(&mut self) -> Result<aom_image_t, Error> {
        let mut img = zeroed_image();
        let (ctx, id, dst) = (
            &raw mut self.ctx,
            AV1_GET_NEW_FRAME_IMAGE as i32,
            &raw mut img,
        );
        // SAFETY: `self.ctx` is initialized and `AV1_GET_NEW_FRAME_IMAGE` writes into `img`.
        let err = unsafe { aom_codec_control(ctx, id, dst) };
        if err == AOM_CODEC_OK {
            Ok(img)
        } else {
            Err(self.error(err))
        }
    }
}

impl Drop for CodecContext {
    fn drop(&mut self) {
        let ctx = &raw mut self.ctx;
        // SAFETY: `self.ctx` was initialized by libaom and is owned exclusively by `self`.
        unsafe {
            aom_codec_destroy(ctx);
        }
    }
}

/// Captures the error code and optional detail string from `ctx`.
pub(crate) fn error_from_ctx(ctx: &aom_codec_ctx_t, code: aom_codec_err_t) -> Error {
    if code == AOM_CODEC_OK {
        return core::build_error(code, None);
    }
    let (priv_0, err_detail) = (ctx.priv_0, ctx.err_detail);
    // SAFETY: `err_detail` and `(*priv_0).err_detail`, when non-null, point to
    // NUL-terminated error strings owned by the context or static storage.
    let detail = unsafe {
        let p = if priv_0.is_null() {
            err_detail
        } else {
            (*priv_0).err_detail
        };
        (!p.is_null()).then(|| CStr::from_ptr(p).to_string_lossy().into_owned())
    };
    core::build_error(code, detail)
}

// SAFETY: caller guarantees `ctx` is either null or points to a valid
// `aom_codec_ctx_t` whose `iface` and `priv_0`, if non-null, are live and
// exclusively owned for teardown.
pub(crate) unsafe extern "C-unwind" fn aom_codec_destroy(
    ctx: *mut aom_codec_ctx_t,
) -> aom_codec_err_t {
    core::destroy_flow(ctx.as_mut(), |i, p| {
        ((*i).destroy).expect("non-null")(p);
    })
}

// SAFETY: caller guarantees `ctx` is null or points to an initialized
// `aom_codec_ctx_t` whose `iface->ctrl_maps` is terminated by `{0, None}`, and
// the variadic arguments match the parameter type expected by `ctrl_id`.
pub(crate) unsafe extern "C-unwind" fn aom_codec_control(
    ctx: *mut aom_codec_ctx_t,
    ctrl_id: i32,
    args: ...
) -> aom_codec_err_t {
    core::control_flow(
        ctx.as_mut(),
        ctrl_id,
        |iface, priv_0, id| match core::find_ctrl_fn((*iface).ctrl_maps, id, |m, i| {
            let e = *m.add(i);
            (e.ctrl_id, e.fn_0)
        }) {
            Ok(f) => Some(f.expect("non-null")(priv_0.cast(), args.clone())),
            Err(early) => early,
        },
        |p| (*p).err_detail = c"Invalid control ID".as_ptr(),
    )
}

// SAFETY: caller guarantees `info` points to a valid `aom_internal_error_info`
// with `setjmp == 0`, and `fmt` (if non-null) matches the variadic arguments.
pub unsafe extern "C-unwind" fn aom_set_error(
    info: *mut aom_internal_error_info,
    error: aom_codec_err_t,
    fmt: *const ::core::ffi::c_char,
    args: ...
) {
    let _ = core::format_and_check_error(&mut *info, error, !fmt.is_null(), |d, n| {
        vsnprintf(d, n, fmt, args.clone());
    });
    core::assert_not_setjmp(&*info);
}

// SAFETY: caller guarantees `info` points to a valid `aom_internal_error_info`
// (whose `jmp` slot is armed when `setjmp != 0`), and `fmt` (if non-null)
// matches the variadic arguments.
pub unsafe extern "C-unwind" fn aom_internal_error(
    info: *mut aom_internal_error_info,
    error: aom_codec_err_t,
    fmt: *const ::core::ffi::c_char,
    args: ...
) {
    let jmp = core::format_and_check_error(&mut *info, error, !fmt.is_null(), |d, n| {
        vsnprintf(d, n, fmt, args.clone());
    });
    if let Some(c) = jmp {
        crate::jump::raise((&raw mut (*info).jmp).cast::<usize>(), c);
    }
}

/// Records an internal error with an optional literal detail message (without
/// printf formatting) and raises to `info->jmp` when `info->setjmp != 0`.
// SAFETY: caller guarantees `info` points to a valid, exclusively accessible
// `aom_internal_error_info` whose `jmp` slot is armed when `setjmp != 0`.
#[cfg(any(feature = "encode", test))]
pub(crate) unsafe fn aom_internal_error_static(
    info: *mut aom_internal_error_info,
    error: aom_codec_err_t,
    msg: Option<&[u8]>,
) {
    if let Some(c) = core::set_error_static(&mut *info, error, msg) {
        crate::jump::raise((&raw mut (*info).jmp).cast::<usize>(), c);
    }
}

// SAFETY: caller guarantees `info` and `src` point to distinct valid
// `aom_internal_error_info` structs (`src->setjmp == 0`), and `info->jmp` is
// armed when `info->setjmp != 0`.
pub unsafe extern "C-unwind" fn aom_internal_error_copy(
    info: *mut aom_internal_error_info,
    src: *const aom_internal_error_info,
) {
    core::assert_distinct_error_info(info == src.cast_mut());
    if let Some(c) = core::copy_error_info(&mut *info, &*src) {
        crate::jump::raise((&raw mut (*info).jmp).cast::<usize>(), c);
    }
}

// SAFETY: caller guarantees `corrupted` points to a valid, exclusively writable
// `i32`.
pub unsafe extern "C-unwind" fn aom_merge_corrupted_flag(corrupted: *mut i32, value: i32) {
    core::merge_corrupted_flag(&mut *corrupted, value);
}

// SAFETY: caller guarantees `ctx` points to a valid `aom_codec_ctx_t`.
pub(crate) unsafe extern "C-unwind" fn get_alg_priv(
    ctx: *mut aom_codec_ctx_t,
) -> *mut aom_codec_alg_priv_t {
    (*ctx).priv_0 as *mut aom_codec_alg_priv_t
}

#[cfg(test)]
mod tests {
    use super::*;

    fn zeroed_error_info() -> aom_internal_error_info {
        // SAFETY: `aom_internal_error_info` is a plain C struct valid when zeroed.
        unsafe { ::core::mem::zeroed() }
    }

    #[test]
    fn err_code_to_str_maps_known_and_unknown_codes() {
        assert_eq!(err_code_to_str(AOM_CODEC_OK), "Success");
        assert_eq!(
            err_code_to_str(AOM_CODEC_MEM_ERROR),
            "Memory allocation error"
        );
        assert_eq!(
            err_code_to_str(AOM_CODEC_INVALID_PARAM),
            "Invalid parameter"
        );
        assert_eq!(err_code_to_str(999), "Unrecognized error code");
    }

    #[test]
    fn write_c_string_truncates_and_nul_terminates() {
        let mut buf = [0x7fi8 as ::core::ffi::c_char; 6];
        write_c_string(&mut buf, b"abcdefgh");
        assert_eq!(buf.map(|c| c as u8), [b'a', b'b', b'c', b'd', b'e', 0]);

        write_c_string(&mut buf, b"hi\0tail");
        assert_eq!(buf[0] as u8, b'h');
        assert_eq!(buf[1] as u8, b'i');
        assert_eq!(buf[2] as u8, 0);

        let mut empty: [::core::ffi::c_char; 0] = [];
        write_c_string(&mut empty, b"ignored");
    }

    #[test]
    fn internal_error_static_and_copy_preserve_truncation_and_jump() {
        let mut src = zeroed_error_info();
        let long_msg = vec![b'x'; 250];
        // SAFETY: `src` is a valid local `aom_internal_error_info` with `setjmp == 0`.
        unsafe {
            aom_internal_error_static(&raw mut src, AOM_CODEC_CORRUPT_FRAME, Some(&long_msg));
        }
        assert_eq!(src.error_code, AOM_CODEC_CORRUPT_FRAME);
        assert_eq!(src.has_detail, 1);
        assert_eq!(src.detail[198], 0);
        assert_eq!(src.detail[199], 0);
        assert_eq!(src.detail[197] as u8, b'x');

        let mut dst = zeroed_error_info();
        // SAFETY: `dst` and `src` are distinct valid local structs.
        unsafe {
            aom_internal_error_copy(&raw mut dst, &raw const src);
        }
        assert_eq!(dst.error_code, AOM_CODEC_CORRUPT_FRAME);
        assert_eq!(dst.has_detail, 1);
        assert_eq!(dst.detail[197] as u8, b'x');
        assert_eq!(dst.detail[198], 0);
        assert_eq!(dst.detail[199], 0);

        // Verify jump::scope unwind on `setjmp != 0`.
        let mut armed = zeroed_error_info();
        let res = crate::jump::scope((&raw mut armed.jmp).cast(), || {
            armed.setjmp = 1;
            // SAFETY: `armed` is valid and `armed.jmp` is armed by `jump::scope`.
            unsafe {
                aom_internal_error_copy(&raw mut armed, &raw const src);
            }
            42
        });
        assert_eq!(res, None);
        assert_eq!(armed.error_code, AOM_CODEC_CORRUPT_FRAME);
        assert_eq!(armed.has_detail, 1);
    }

    #[test]
    fn merge_corrupted_flag_ors_bits() {
        let mut flag = 0x1;
        // SAFETY: `flag` is a valid local `i32`.
        unsafe {
            aom_merge_corrupted_flag(&raw mut flag, 0x4);
        }
        assert_eq!(flag, 0x5);
    }

    #[test]
    fn codec_control_and_destroy_handle_null_invalid_and_mock_iface() {
        unsafe extern "C-unwind" fn mock_destroy(
            priv_0: *mut aom_codec_alg_priv_t,
        ) -> aom_codec_err_t {
            let destroyed = priv_0.cast::<aom_codec_priv_t>();
            (*destroyed).init_flags = 0xDEAD;
            AOM_CODEC_OK
        }

        unsafe extern "C-unwind" fn mock_ctrl(
            priv_0: *mut aom_codec_alg_priv_t,
            mut args: ::core::ffi::VaList<'_>,
        ) -> aom_codec_err_t {
            let val = args.next_arg::<i32>();
            let p = priv_0.cast::<aom_codec_priv_t>();
            (*p).init_flags = val as aom_codec_flags_t;
            AOM_CODEC_OK
        }

        static MAPS: [aom_codec_ctrl_fn_map_t; 2] = [
            aom_codec_ctrl_fn_map {
                ctrl_id: 42,
                fn_0: Some(mock_ctrl),
            },
            aom_codec_ctrl_fn_map {
                ctrl_id: 0,
                fn_0: None,
            },
        ];

        let iface = aom_codec_iface_t {
            name: c"mock".as_ptr(),
            abi_version: AOM_CODEC_INTERNAL_ABI_VERSION,
            caps: 0,
            init: None,
            destroy: Some(mock_destroy),
            ctrl_maps: MAPS.as_ptr(),
            dec: aom_codec_dec_iface {
                peek_si: None,
                get_si: None,
                decode: None,
                get_frame: None,
                set_fb_fn: None,
            },
            enc: aom_codec_enc_iface {
                cfg_count: 0,
                cfgs: ::core::ptr::null(),
                encode: None,
                get_cx_data: None,
                cfg_set: None,
                get_glob_hdrs: None,
                get_preview: None,
            },
            set_option: None,
        };

        // SAFETY: `aom_codec_priv_t` and `aom_codec_ctx_t` are plain C structs valid zeroed.
        let mut priv_state: aom_codec_priv_t = unsafe { ::core::mem::zeroed() };
        let mut ctx: aom_codec_ctx_t = unsafe { ::core::mem::zeroed() };
        ctx.iface = &raw const iface;
        ctx.name = iface.name;
        ctx.priv_0 = &raw mut priv_state;

        // SAFETY: `ctx` points to valid local `iface` and `priv_state`.
        unsafe {
            assert_eq!(
                aom_codec_destroy(::core::ptr::null_mut()),
                AOM_CODEC_INVALID_PARAM
            );
            assert_eq!(
                aom_codec_control(::core::ptr::null_mut(), 42, 7i32),
                AOM_CODEC_INVALID_PARAM
            );
            assert_eq!(
                aom_codec_control(&raw mut ctx, 0, 7i32),
                AOM_CODEC_INVALID_PARAM
            );
            assert_eq!(aom_codec_control(&raw mut ctx, 42, 123i32), AOM_CODEC_OK);
            assert_eq!(priv_state.init_flags, 123);

            assert_eq!(aom_codec_control(&raw mut ctx, 99, 1i32), AOM_CODEC_ERROR);
            let err = error_from_ctx(&ctx, AOM_CODEC_ERROR);
            assert_eq!(err.detail(), Some("Invalid control ID"));

            assert_eq!(aom_codec_destroy(&raw mut ctx), AOM_CODEC_OK);
            assert_eq!(priv_state.init_flags, 0xDEAD);
            assert!(ctx.iface.is_null());
            assert!(ctx.priv_0.is_null());
            assert_eq!(aom_codec_destroy(&raw mut ctx), AOM_CODEC_ERROR);
        }
    }
}
