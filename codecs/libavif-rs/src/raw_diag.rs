//! Access to [`avifDiagnostics`] for the code that still has it as a raw pointer.
//!
//! # Safety
//!
//! The pointers are valid for the accesses that the C function documents, and no other thread
//! accesses their targets during the call.

#![warn(unused, unsafe_op_in_unsafe_fn, clippy::all)]
#![allow(clippy::missing_safety_doc)] // See the module documentation.

use core::ffi::{c_char, VaList};

use crate::diag::{Diagnostics, ErrorBuffer};
use crate::types::avifDiagnostics;

extern "C" {
    fn vsnprintf(buffer: *mut c_char, size: usize, format: *const c_char, args: VaList) -> i32;
}

pub unsafe fn avifDiagnosticsClearError(diag: *mut avifDiagnostics) {
    // SAFETY: see the module documentation. The rest of the structure may have no
    // values, so there is no reference to it.
    unsafe { diag.cast::<c_char>().write(0) };
}

/// The buffer for a message, or `None` without diagnostics or if there is a message.
///
/// # Safety
///
/// Unless `diag` is null, it must be valid during `'a`, and the first element of the
/// buffer must have a value.
unsafe fn error_buffer<'a>(diag: *mut avifDiagnostics) -> Option<&'a mut ErrorBuffer> {
    // SAFETY: the caller guarantees it. The elements of the buffer need no value.
    unsafe {
        if diag.is_null() || diag.cast::<c_char>().read() != 0 {
            return None;
        }
        Some(&mut *diag.cast::<ErrorBuffer>())
    }
}

/// The diagnostics for the functions in safe Rust. `diag` may be null.
///
/// # Safety
///
/// As for [`error_buffer`].
pub(crate) unsafe fn diagnostics<'a>(diag: *mut avifDiagnostics) -> Diagnostics<'a> {
    // SAFETY: the caller guarantees it.
    Diagnostics::new(unsafe { error_buffer(diag) })
}

pub unsafe extern "C" fn avifDiagnosticsPrintf(
    diag: *mut avifDiagnostics,
    format: *const c_char,
    args: ...
) {
    // SAFETY: see the module documentation.
    let Some(buffer) = (unsafe { error_buffer(diag) }) else {
        return;
    };
    // SAFETY: see the module documentation. The function gets the size of the buffer.
    unsafe { vsnprintf(buffer.as_mut_ptr().cast(), buffer.len(), format, args) };
    buffer[buffer.len() - 1].write(0);
}

#[cfg(test)]
mod tests {
    use core::ffi::CStr;
    use core::mem::MaybeUninit;
    use core::ptr::null_mut;

    use super::*;
    use crate::boxes;
    use crate::types::{avifBoxHeader, AVIF_FALSE};

    /// Diagnostics as in C, where only the first element has a value.
    fn new_diagnostics() -> MaybeUninit<avifDiagnostics> {
        let mut diag = MaybeUninit::uninit();
        // SAFETY: the pointer is valid.
        unsafe { avifDiagnosticsClearError(diag.as_mut_ptr()) };
        diag
    }

    fn message(diag: &MaybeUninit<avifDiagnostics>) -> &[u8] {
        // SAFETY: the functions of this module store a terminator.
        unsafe { CStr::from_ptr(diag.as_ptr().cast()) }.to_bytes()
    }

    #[test]
    fn diagnostics_keep_the_first_message() {
        let mut diag = new_diagnostics();
        for text in ["first", "second"] {
            // SAFETY: the pointer is valid.
            unsafe { diagnostics(diag.as_mut_ptr()) }.report(text);
            assert_eq!(message(&diag), b"first");
        }
        // SAFETY: null is valid.
        unsafe { diagnostics(null_mut()) }.report("ignored");
    }

    #[test]
    fn errors_of_boxes_have_the_message_of_the_c_code() {
        let property = |box_type: &[u8; 4], content: &[u8]| {
            let mut diag = new_diagnostics();
            // SAFETY: the pointer is valid.
            let mut diagnostics = unsafe { diagnostics(diag.as_mut_ptr()) };
            let header = avifBoxHeader {
                isSizeZeroBox: AVIF_FALSE,
                size: content.len(),
                type_0: *box_type,
                usertype: [0; 16],
            };
            assert!(boxes::property(&header, 0, content, false, &mut diagnostics).is_err());
            String::from_utf8(message(&diag).to_vec()).unwrap()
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
