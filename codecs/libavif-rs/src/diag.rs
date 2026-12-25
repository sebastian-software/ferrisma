// Copyright 2021 Joe Drago. All rights reserved.
// SPDX-License-Identifier: BSD-2-Clause

// Ported from upstream/libavif/src/diag.c.
// The C entry points are in `c_api.rs`.

//! The message that describes the first error of an encoder or a decoder.

#![forbid(unsafe_code)]
#![warn(nonstandard_style, unused, clippy::all)]

use core::ffi::c_char;
use core::fmt::{self, Write};
use core::mem::MaybeUninit;

/// The elements of `avifDiagnostics::error`. C callers give a new one without
/// values, except for the first element.
pub(crate) type ErrorBuffer = [MaybeUninit<c_char>; 256];

/// Stores the first message of an operation. Later messages have no effect.
pub(crate) struct Diagnostics<'a> {
    /// `None` if there is a message or nobody wants one. The first element has a value.
    buffer: Option<&'a mut ErrorBuffer>,
}

impl<'a> Diagnostics<'a> {
    pub fn new(buffer: Option<&'a mut ErrorBuffer>) -> Self {
        Self { buffer }
    }

    /// Diagnostics that drop all messages.
    pub fn ignored() -> Self {
        Self::new(None)
    }

    /// Takes the buffer, so that later messages have no effect.
    pub fn take_buffer(&mut self) -> Option<&'a mut ErrorBuffer> {
        self.buffer.take()
    }

    pub fn report(&mut self, message: impl fmt::Display) {
        self.store(b"", message);
    }

    /// Reports `context: message`.
    pub fn report_in(&mut self, context: &[u8], message: impl fmt::Display) {
        self.store(context, format_args!(": {message}"));
    }

    /// Stores both parts with a terminator. A text that is too long is cut.
    fn store(&mut self, context: &[u8], message: impl fmt::Display) {
        let Some(buffer) = self.buffer.take() else {
            return;
        };
        // Like the C code, the last element always becomes a terminator.
        let (last, text) = buffer.split_last_mut().expect("the buffer has elements");
        last.write(0);
        let mut text = Text { free: text };
        text.push(context);
        // `Text` does not fail.
        let _ = write!(text, "{message}");
        if let Some(terminator) = text.free.first_mut() {
            terminator.write(0);
        }
    }
}

/// The part of a buffer that has no text yet.
struct Text<'a> {
    free: &'a mut [MaybeUninit<c_char>],
}

impl Text<'_> {
    fn push(&mut self, bytes: &[u8]) {
        let length = bytes.len().min(self.free.len());
        let (used, free) = core::mem::take(&mut self.free).split_at_mut(length);
        for (slot, byte) in used.iter_mut().zip(bytes) {
            slot.write(*byte as c_char);
        }
        self.free = free;
    }
}

impl Write for Text<'_> {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        self.push(text.as_bytes());
        Ok(())
    }
}
