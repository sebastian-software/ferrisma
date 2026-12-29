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

#[cfg(feature = "codec-aom-decode")]
pub(crate) use decoder::AomDecoder;
#[cfg(feature = "codec-aom-encode")]
pub(crate) use encoder::AomEncoder;

/// Why a function of libaom has failed.
struct Failure {
    #[cfg_attr(not(feature = "codec-aom-decode"), expect(dead_code))]
    code: aom::ErrorCode,
    message: String,
}

impl Failure {
    fn new(function: &str, error: aom::Error) -> Self {
        let detail = error.detail().unwrap_or("no error detail");
        Self {
            code: error.code(),
            message: format!("{function} failed: {}: {detail}", error.message()),
        }
    }
}

pub(crate) fn version() -> &'static str {
    aom::VERSION
}
