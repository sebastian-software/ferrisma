// Copyright 2019 Joe Drago. All rights reserved.
// SPDX-License-Identifier: BSD-2-Clause

// Ported from upstream/libavif/src/codec_aom.c.

//! Encodes and decodes with libaom.

#![warn(nonstandard_style, unused, unsafe_op_in_unsafe_fn, clippy::all)]
#![deny(clippy::undocumented_unsafe_blocks)]

#[cfg(feature = "codec-aom-decode")]
mod decoder;
#[cfg(feature = "codec-aom-encode")]
mod encoder;

use core::ffi::CStr;

use aom::raw::{
    aom_codec_control, aom_codec_ctx_t, aom_codec_destroy, aom_codec_err_t, aom_codec_error,
    aom_codec_error_detail, aom_codec_version_str, AOM_CODEC_OK,
};

#[cfg(feature = "codec-aom-decode")]
pub(crate) use decoder::AomDecoder;
#[cfg(feature = "codec-aom-encode")]
pub(crate) use encoder::AomEncoder;

/// An encoder or a decoder of libaom that is initialized.
struct Context(aom_codec_ctx_t);

/// Why a function of libaom has failed.
struct Failure {
    #[cfg_attr(not(feature = "codec-aom-decode"), expect(dead_code))]
    code: aom_codec_err_t,
    message: String,
}

impl Failure {
    /// # Safety
    ///
    /// `context` must come from libaom. It can also be one that could not be initialized.
    unsafe fn new(function: &str, context: &aom_codec_ctx_t) -> Self {
        // SAFETY: the caller guarantees it. The texts are constants, or belong to the context.
        let (error, detail) = unsafe {
            let detail = aom_codec_error_detail(context);
            (
                CStr::from_ptr(aom_codec_error(context)),
                match detail.is_null() {
                    true => c"no error detail",
                    false => CStr::from_ptr(detail),
                },
            )
        };
        let (error, detail) = (error.to_string_lossy(), detail.to_string_lossy());
        Self {
            code: context.err,
            message: format!("{function} failed: {error}: {detail}"),
        }
    }
}

impl Context {
    /// The result of a function that the context was used for.
    fn check(&self, function: &str, result: aom_codec_err_t) -> Result<(), Failure> {
        match result {
            AOM_CODEC_OK => Ok(()),
            // SAFETY: the context is valid.
            _ => Err(unsafe { Failure::new(function, &self.0) }),
        }
    }

    fn set(&mut self, control: Control, value: i32) -> Result<(), Failure> {
        // SAFETY: the context is valid, and the control has an argument with this size.
        let result = unsafe { aom_codec_control(&mut self.0, control.id, value) };
        self.check(control.call, result)
    }
}

impl Drop for Context {
    fn drop(&mut self) {
        // SAFETY: the context belongs to `self`, and is initialized.
        unsafe { aom_codec_destroy(&mut self.0) };
    }
}

/// A setting of libaom.
#[derive(Clone, Copy)]
struct Control {
    /// It must be a control whose argument is an `int`, an `unsigned int` or an enumeration.
    id: i32,
    /// The call for the message about an error
    call: &'static str,
}

macro_rules! controls {
    ($($name:ident)*) => {
        $(const $name: crate::codec_aom::Control = crate::codec_aom::Control {
            id: aom::raw::$name as i32,
            call: concat!("aom_codec_control(", stringify!($name), ")"),
        };)*
    };
}
use controls;

pub(crate) fn version() -> &'static str {
    // SAFETY: the function returns a constant.
    let version = unsafe { CStr::from_ptr(aom_codec_version_str()) };
    version.to_str().unwrap_or_default()
}
