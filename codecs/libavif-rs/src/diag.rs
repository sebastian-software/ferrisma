// Copyright 2021 Joe Drago. All rights reserved.
// SPDX-License-Identifier: BSD-2-Clause

// Ported from upstream/libavif/src/diag.c.
// The C entry points are in `c_api.rs`.

//! The message that describes the first error of an encoder or a decoder.

#![forbid(unsafe_code)]
#![warn(nonstandard_style, unused, clippy::all)]

use core::ffi::c_char;
use core::fmt;

use crate::types::avifDiagnostics;

impl avifDiagnostics {
    pub(crate) fn clear(&mut self) {
        self.error[0] = 0;
    }

    pub(crate) fn has_message(&self) -> bool {
        self.error[0] != 0
    }

    /// Stores a message unless there is one. A message that is too long is cut.
    pub(crate) fn set(&mut self, message: fmt::Arguments) {
        if self.has_message() {
            return;
        }
        let bytes = message.to_string();
        // The last element is for the terminator.
        let capacity = self.error.len() - 1;
        let length = bytes.len().min(capacity);
        for (slot, byte) in self.error.iter_mut().zip(&bytes.as_bytes()[..length]) {
            *slot = *byte as c_char;
        }
        self.error[length] = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(diagnostics: &avifDiagnostics) -> String {
        let bytes = diagnostics.error.iter().map(|&c| c as u8);
        String::from_utf8(bytes.take_while(|&byte| byte != 0).collect()).unwrap()
    }

    #[test]
    fn first_message_stays_until_it_is_cleared() {
        let mut diagnostics = avifDiagnostics { error: [0; 256] };
        diagnostics.set(format_args!("first {}", 1));
        diagnostics.set(format_args!("second"));
        assert_eq!(text(&diagnostics), "first 1");
        diagnostics.clear();
        diagnostics.set(format_args!("{}", "x".repeat(300)));
        assert_eq!(text(&diagnostics), "x".repeat(255));
    }
}
