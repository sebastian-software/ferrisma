// Copyright 2021 Joe Drago. All rights reserved.
// SPDX-License-Identifier: BSD-2-Clause

// Ported from upstream/libavif/src/diag.c.

//! The message that describes the first error of an encoder or a decoder.

#![forbid(unsafe_code)]
#![warn(nonstandard_style, unused, clippy::all)]

use core::fmt::{self, Write};

/// The first message of an operation. Later messages have no effect.
#[derive(Clone)]
pub(crate) struct Diagnostics {
    /// The length of the message, or zero if there is none
    len: usize,
    // Not a string, so that a message about missing memory needs none.
    text: [u8; Self::MAX_LEN],
}

impl Default for Diagnostics {
    fn default() -> Self {
        Self {
            len: 0,
            text: [0; Self::MAX_LEN],
        }
    }
}

impl Diagnostics {
    /// A longer message is cut. In C, the buffer also has a terminator.
    const MAX_LEN: usize = 255;

    pub fn report(&mut self, message: impl fmt::Display) {
        if self.len == 0 {
            // `write_str` does not fail.
            let _ = write!(Text(self), "{message}");
        }
    }

    pub fn clear(&mut self) {
        self.len = 0;
    }

    pub fn message(&self) -> Option<String> {
        let text = &self.text[..self.len];
        (!text.is_empty()).then(|| String::from_utf8_lossy(text).into_owned())
    }
}

/// Appends to the message.
struct Text<'a>(&'a mut Diagnostics);

impl Write for Text<'_> {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        let Diagnostics { len, text: buffer } = &mut *self.0;
        let free = &mut buffer[*len..];
        let added = text.len().min(free.len());
        free[..added].copy_from_slice(&text.as_bytes()[..added]);
        *len += added;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::boxes;
    use crate::types::{avifBoxHeader, AVIF_FALSE};

    #[test]
    fn diagnostics_keep_the_first_message() {
        let mut diag = Diagnostics::default();
        assert_eq!(diag.message(), None);
        for text in ["first", "second"] {
            diag.report(format_args!("{text} message"));
            assert_eq!(diag.message().unwrap(), "first message");
        }
        diag.clear();
        diag.report(format_args!("{}{}", "a".repeat(250), "b".repeat(10)));
        let message = "a".repeat(250) + "bbbbb";
        assert_eq!(diag.message(), Some(message));
    }

    #[test]
    fn errors_of_boxes_have_the_message_of_the_c_code() {
        let property = |box_type: &[u8; 4], content: &[u8]| {
            let mut diag = Diagnostics::default();
            let header = avifBoxHeader {
                isSizeZeroBox: AVIF_FALSE,
                size: content.len(),
                type_0: *box_type,
            };
            assert!(boxes::property(&header, 0, content, false, &mut diag).is_err());
            diag.message().unwrap()
        };
        assert_eq!(
            property(b"ispe", &[0; 11]),
            "Box[ispe]: Failed to read 4 bytes, truncated data?"
        );
        assert_eq!(
            property(b"clli", &[0; 3]),
            "Box[clli]: Failed to skip 1 bytes, truncated data?"
        );
        assert_eq!(
            property(b"irot", &[7]),
            "Box[irot] contains nonzero reserved bits [1]"
        );
        assert_eq!(
            property(b"pixi", &[0, 0, 0, 0, 2, 8, 10]),
            "Box[pixi] contains unsupported mismatched plane depths [10 != 8]"
        );
    }
}
