#![no_main]

// Direct EXIF, XMP, and IPTC-IIM sanitizer target (issue #857). Refusals are
// expected but never `ProcessingErrorKind::Internal`; accepted metadata must
// be a fixed point of the sanitizer under the same policy.
use libfuzzer_sys::fuzz_target;

fuzz_target!(|bytes: &[u8]| {
    ferrisma_fuzz::fuzz_sanitize_metadata(bytes);
});
