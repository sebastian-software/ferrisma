#![no_main]

// PNG input through the engine with PNG, JPEG, or WebP output under every
// metadata policy (issue #857). `ProcessingErrorKind::Internal` fails the
// target; a successful output must read back (`assert_png_lane_output`).
use libfuzzer_sys::fuzz_target;

fuzz_target!(|bytes: &[u8]| {
    ferrisma_fuzz::fuzz_transcode_png(bytes);
});
