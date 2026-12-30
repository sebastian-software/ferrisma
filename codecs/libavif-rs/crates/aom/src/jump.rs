//! Typed mapping of the original setjmp targets; never call libc setjmp in Rust.
// No `unsafe` region anywhere in this module (ADR 0059, `cargo xtask aom-unsafe`).
#![forbid(unsafe_code)]
use std::panic::{catch_unwind, resume_unwind, AssertUnwindSafe};

#[derive(Debug)]
struct Jump {
    target: usize,
    code: i32,
}

pub(crate) fn scope<R>(target: *mut core::ffi::c_void, body: impl FnOnce() -> R) -> Option<R> {
    // The generated closure captures only original C state. C's existing
    // recovery arm owns cleanup and synchronization after a nonlocal error.
    // Rust borrows end when catch_unwind returns, before that arm executes.
    let target_addr = target.addr();
    match catch_unwind(AssertUnwindSafe(body)) {
        Ok(value) => Some(value),
        Err(payload) => match payload.downcast_ref::<Jump>() {
            Some(jump) if jump.target == target_addr => {
                debug_assert_ne!(jump.code, 0);
                None
            }
            _ => resume_unwind(payload),
        },
    }
}

pub(crate) fn raise<T>(target: *mut T, code: i32) -> ! {
    // The original call follows va_end and records diagnostics first. As with
    // C longjmp, bypass the process panic hook. Only its matching live scope
    // consumes this payload; nested unrelated targets propagate it unchanged.
    resume_unwind(Box::new(Jump {
        target: target.addr(),
        code: if code == 0 { 1 } else { code },
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::cell::Cell;

    // These are mapping tests, not additional claimed upstream codec cases.
    extern "C-unwind" fn transfer(target: *mut i32, code: i32) {
        raise(target, code);
    }

    #[test]
    fn normal_completion_keeps_the_value() {
        let mut target = 0;
        assert_eq!(scope((&raw mut target).cast(), || 73), Some(73));
    }

    #[test]
    fn matching_error_crosses_a_c_unwind_frame() {
        let mut target = 0;
        let mut observed = 0;
        let result = scope((&raw mut target).cast(), || {
            observed = 42;
            transfer(&raw mut target, 9);
        });
        assert!(result.is_none());
        assert_eq!(observed, 42);
    }

    #[test]
    fn zero_error_code_is_normalized_and_caught() {
        let mut target = 0;
        let result: Option<i32> = scope((&raw mut target).cast(), || raise(&raw mut target, 0));
        assert!(result.is_none());
    }

    #[test]
    fn unrelated_nested_target_propagates_to_its_owner() {
        let mut outer = 0;
        let mut inner = 0;
        let mut wrong_handler = false;
        let result = scope((&raw mut outer).cast(), || {
            let inner_result = scope((&raw mut inner).cast(), || raise(&raw mut outer, 4));
            wrong_handler = inner_result.is_none();
        });
        assert!(result.is_none());
        assert!(!wrong_handler);
    }

    #[test]
    fn handled_inner_error_leaves_outer_scope_live() {
        let mut outer = 0;
        let mut inner = 0;
        let mut inner_handled = false;
        let result = scope((&raw mut outer).cast(), || {
            inner_handled = scope((&raw mut inner).cast(), || raise(&raw mut inner, 2)).is_none();
            raise(&raw mut outer, 3)
        });
        assert!(result.is_none());
        assert!(inner_handled);
    }

    #[test]
    fn unwind_runs_drop_guards_and_allows_target_reuse() {
        struct RestoreFlag<'a>(&'a Cell<bool>);
        impl Drop for RestoreFlag<'_> {
            fn drop(&mut self) {
                self.0.set(true);
            }
        }

        let mut target = 0;
        let restored = Cell::new(false);
        let first = scope((&raw mut target).cast(), || {
            let _guard = RestoreFlag(&restored);
            raise(&raw mut target, 7);
        });
        assert!(first.is_none());
        assert!(restored.get());

        // The same target can be entered cleanly after a caught error jump.
        let second = scope((&raw mut target).cast(), || 99);
        assert_eq!(second, Some(99));

        let third: Option<i32> = scope((&raw mut target).cast(), || raise(&raw mut target, -1));
        assert!(third.is_none());
    }

    #[test]
    fn unrelated_rust_payload_is_not_a_codec_error() {
        let mut target = 0;
        let result = catch_unwind(AssertUnwindSafe(|| {
            scope((&raw mut target).cast(), || {
                resume_unwind(Box::new(1234_u64))
            })
        }));
        assert_eq!(result.err().unwrap().downcast_ref::<u64>(), Some(&1234));
    }
}
