// Copyright 2013 Google Inc. All Rights Reserved.
// Distributed under the MIT license in licenses/BROTLI-MIT.txt.

//! Mechanical translation of the pinned Brotli C encoder
//! (`third_party/brotli/c/enc` at `db24a98aed38a16de78cc05ca15cdd8dc2a0d92d`).
//!
//! Covers all compression qualities `0..=11`, streaming `PROCESS`/`FLUSH`/
//! `FINISH`/`EMIT_METADATA`, one-shot compression, custom allocator callbacks,
//! and the `brob` box helper [`brotli_compress_box`].

mod backward_references;
mod backward_references_hq;
mod bit_cost;
mod bit_stream;
mod block_splitter;
mod cluster;
mod command;
mod compress_fragment;
mod compress_fragment_two_pass;
mod dictionary_hash_frozen;
pub mod encode;
mod entropy_encode;
mod entropy_encode_static;
mod fast_log;
mod hash;
mod histogram;
mod literal_cost;
mod memory;
mod metablock;
pub mod params;
mod prefix;
mod ringbuffer;
pub(crate) mod static_dict;
mod utf8_util;
mod write_bits;

pub use encode::{
    BROTLI_ENCODER_VERSION, BrotliEncodeError, EncoderInstance, StreamStep, brotli_compress_box,
    brotli_encoder_compress, brotli_encoder_compress_stream, brotli_encoder_create_instance,
    brotli_encoder_create_instance_default, brotli_encoder_destroy_instance,
    brotli_encoder_has_more_output, brotli_encoder_is_finished, brotli_encoder_max_compressed_size,
    brotli_encoder_set_parameter, brotli_encoder_take_output, brotli_encoder_version,
};
pub use params::{
    BROTLI_DEFAULT_QUALITY, BROTLI_DEFAULT_WINDOW, BROTLI_LARGE_MAX_WINDOW_BITS,
    BROTLI_MAX_INPUT_BLOCK_BITS, BROTLI_MAX_QUALITY, BROTLI_MAX_WINDOW_BITS,
    BROTLI_MIN_INPUT_BLOCK_BITS, BROTLI_MIN_QUALITY, BROTLI_MIN_WINDOW_BITS, BrotliEncoderMode,
    BrotliEncoderOperation, BrotliEncoderParameter,
};
