#![no_main]

// The harness runs *outside* the safe core and requires sandbox/process
// memory limits. Codec scratch remains outside the engine-managed budget.
use libfuzzer_sys::fuzz_target;

// One input runs every path its selector admits (standard transcode at each
// AVIF depth, header inspection, or multi-variant recipe execution). Every
// result is checked: `ProcessingErrorKind::Internal` and output-invariant
// violations panic so libFuzzer flags them as findings (issue #499).
fuzz_target!(|bytes: &[u8]| {
    ferrisma_fuzz::fuzz_transcode(bytes);
});
