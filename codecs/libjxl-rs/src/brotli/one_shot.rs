// Copyright 2013 Google Inc. All Rights Reserved.
// Distributed under the MIT license in licenses/BROTLI-MIT.txt.

//! c/dec/decode.c:2381-2404 BrotliDecoderDecompress, the one-shot entry of
//! c/include/brotli/decode.h, on the retained streaming decoder.
//!
//! The source keeps its BrotliDecoderState in automatic storage, initializes
//! it with BrotliDecoderStateInit(&s, 0, 0, 0), makes exactly one
//! DecompressStream call over the whole caller input and output, stores the
//! call's total output count in `*decoded_size` on every path after a
//! successful StateInit, releases the state with BrotliDecoderStateCleanup,
//! and folds every result other than SUCCESS into ERROR. A too-small output
//! buffer (NEEDS_MORE_OUTPUT) and truncated input (NEEDS_MORE_INPUT) therefore
//! return ERROR with the bytes already written counted; bytes after the end of
//! the stream are left unread and do not affect SUCCESS. The one-shot state
//! takes no parameters, so it leaves large-window mode disabled and has no
//! attached dictionaries.
//!
//! Representation: the state block comes from the Rust global allocator
//! (`Allocator::default`), never from the decoder's alloc_func, so no
//! allocator callback observes it, as none observes the source's stack
//! object. Its nested blocks use the default pair, as StateInit with a NULL
//! alloc_func selects. The block is released after the source cleanup, where
//! the source's storage goes out of scope. If the global allocator cannot
//! provide the block, the entry returns ERROR before writing `*decoded_size`,
//! as a failing StateInit does; the source's automatic storage has no defined
//! failure.
//!
//! Neither libjxl nor this port calls the entry. It is part of the vendored
//! public decoder API and is offered to Rust callers only; the port exports
//! no Brotli symbol through its decoder C ABI.

use super::compound_dictionary::CompoundDictionaryBindings;
use super::default_memory;
use super::instance::DecoderInstance;
use super::layout::DecoderStateStorage;
use super::memory::Allocator;
use super::state::StateOwner;
use super::status::{
    BROTLI_DECODER_RESULT_ERROR, BROTLI_DECODER_RESULT_SUCCESS, BrotliDecoderResult,
};
use std::mem::size_of;

/// BrotliDecoderStateInit(&s, 0, 0, 0) on a block that no decoder allocator
/// callback produces. `None` is the source's failing StateInit.
fn automatic_state<'a>() -> Option<DecoderInstance<'a>> {
    let allocation = Allocator::default().allocate(size_of::<DecoderStateStorage>())?;
    let (allocate, free) = default_memory::callbacks();
    // A NULL alloc_func selects the default pair with a zero opaque for the
    // state's own blocks and for BrotliSharedDictionaryCreateInstance(0, 0, 0).
    let state = StateOwner::initialize(
        allocation,
        default_memory::allocator(),
        default_memory::allocator(),
        Some(allocate),
        Some(free),
        std::ptr::null_mut(),
        std::ptr::null_mut(),
    )?;
    Some(DecoderInstance { state })
}

/// BrotliDecoderDecompress with the source's raw arguments.
///
/// # Safety
/// `decoded_size` is a live, initialized, writable size_t cell, read once
/// before decoding and written once afterwards. `encoded_buffer` points to
/// `encoded_size` initialized bytes that stay live and unmodified during the
/// call; it may be NULL only when `encoded_size` is zero. `decoded_buffer`
/// is writable for the initial `*decoded_size` bytes and overlaps neither the
/// input nor the size cell; it may be NULL, which the source rejects as an
/// invalid argument when `*decoded_size` is nonzero. These are the original
/// API's requirements; violating them is undefined there as well.
pub unsafe fn decompress_raw(
    encoded_size: usize,
    encoded_buffer: *const u8,
    decoded_size: *mut usize,
    decoded_buffer: *mut u8,
) -> BrotliDecoderResult {
    let mut total_out = 0usize;
    let mut available_in = encoded_size;
    let mut next_in = encoded_buffer;
    // SAFETY: The caller provides this live initialized cell.
    let mut available_out = unsafe { decoded_size.read() };
    let mut next_out = decoded_buffer;
    let Some(mut s) = automatic_state() else {
        return BROTLI_DECODER_RESULT_ERROR;
    };
    // The source state has no attached dictionary; these bindings stay empty.
    let bindings = CompoundDictionaryBindings::default();
    // SAFETY: Every cursor is a distinct local; the caller establishes the
    // input and output extents above. No callbacks are installed.
    let mut result = unsafe {
        s.decompress_stream_raw(
            &bindings,
            &mut available_in,
            &mut next_in,
            &mut available_out,
            &mut next_out,
            &mut total_out,
        )
    };
    // SAFETY: Same caller cell; the stream call holds no reference to it.
    unsafe { decoded_size.write(total_out) };
    // BrotliDecoderStateCleanup, then the end of the automatic storage.
    drop(s);
    if result != BROTLI_DECODER_RESULT_SUCCESS {
        result = BROTLI_DECODER_RESULT_ERROR;
    }
    result
}

/// BrotliDecoderDecompress over Rust slices: the whole of `decoded` is the
/// output buffer. Returns the source result and its `*decoded_size`.
pub fn decompress(encoded: &[u8], decoded: &mut [u8]) -> (BrotliDecoderResult, usize) {
    let mut decoded_size = decoded.len();
    // SAFETY: Both slices are live, initialized and disjoint for the call, and
    // the size cell is a distinct local.
    let result = unsafe {
        decompress_raw(
            encoded.len(),
            encoded.as_ptr(),
            &mut decoded_size,
            decoded.as_mut_ptr(),
        )
    };
    (result, decoded_size)
}
