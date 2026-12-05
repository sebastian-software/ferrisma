// Copyright © 2018, VideoLAN and dav1d authors
// Copyright © 2026, Sebastian Software GmbH
// SPDX-License-Identifier: BSD-2-Clause
//! Multi-threaded `dav1d_fuzzer_mt` target (`n_threads = 4`, `max_frame_delay = 4`).

#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    libavif_dav1d_fuzz::fuzz(data, libavif_dav1d_fuzz::Mode::MultiThread);
});
