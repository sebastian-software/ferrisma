// Copyright (c) the JPEG XL Project Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license in LICENSE.
// Every expected response is an actual observation of the pinned original
// BrotliDecoderDecompress, recorded by tools/brotli_one_shot_reference.py;
// tools/captures/brotli_one_shot.json keeps its provenance.
#[path = "../tools/brotli_one_shot_probe.rs"]
mod probe;
fn captures(group: &str) {
    let mut count = 0;
    for row in include_str!("../tools/captures/brotli_one_shot.tsv").lines() {
        let fields: Vec<_> = row.splitn(3, '\t').collect();
        if fields[0] == group {
            assert_eq!(probe::observe(fields[1]), fields[2], "{}", fields[1]);
            count += 1;
        }
    }
    assert!(count > 0, "missing actual source group {group}");
}
#[test]
fn original_exact_size_buffer() {
    captures("exact");
}
#[test]
fn original_larger_buffer() {
    captures("larger");
}
#[test]
fn original_too_small_buffer_reports_written_bytes() {
    captures("small");
}
#[test]
fn original_truncated_input() {
    captures("truncated");
}
#[test]
fn original_trailing_bytes_after_the_stream() {
    captures("trailing");
}
#[test]
fn original_corrupt_input() {
    captures("corrupt");
}
#[test]
fn original_empty_and_null_input() {
    captures("empty");
}
#[test]
fn original_null_output_buffer() {
    captures("null");
}
#[test]
fn original_metadata_blocks() {
    captures("metadata");
}
#[test]
fn original_large_window_stream_is_rejected() {
    captures("window");
}
#[test]
fn original_dictionary_stream_without_dictionary() {
    captures("dictionary");
}
