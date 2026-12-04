// Copyright (c) the JPEG XL Project Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license in LICENSE.
//! `LLVMFuzzerTestOneInput` of upstream's `tools/djxl_fuzzer.cc`; `src/lib.rs`
//! holds the driver.

#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    libjxl_rs_fuzz::fuzz(data);
});
