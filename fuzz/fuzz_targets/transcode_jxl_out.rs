#![no_main]

// JPEG XL output through the workspace libjxl-rs encoder (issues #27, #65, #499).
// Expected public errors are accepted except `ProcessingErrorKind::Internal`,
// which signals a defect or caught panic; a successful output must satisfy
// `assert_jxl_output`.
use libfuzzer_sys::fuzz_target;

fuzz_target!(|bytes: &[u8]| {
    ferrisma_fuzz::fuzz_jxl_out(bytes);
});
