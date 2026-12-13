#![no_main]

// Direct XMP focus parser fuzz target (issue #489).
// Malformed, truncated, or oversized non-ASCII XMP must never panic; any
// parsed focus region must satisfy normalized display-coordinate invariants.
use libfuzzer_sys::fuzz_target;

fuzz_target!(|bytes: &[u8]| {
    let _ = ferrisma_fuzz::run_xmp_focus_case(bytes);
});
