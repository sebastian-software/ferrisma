#![no_main]

// Direct `ferrisma-png` decoder target (issue #857): the chunk walk, the IDAT
// stream, the SIMD unfilter kernels, and Adam7, with the samples of every
// accepted PNG compared against the independent `png` crate.
use libfuzzer_sys::fuzz_target;

fuzz_target!(|bytes: &[u8]| {
    ferrisma_fuzz::fuzz_png_decode(bytes);
});
