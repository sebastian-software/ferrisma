// Copyright 2013 Google Inc. All Rights Reserved.
// Distributed under the MIT license in licenses/BROTLI-MIT.txt.
// Mechanical translation of pinned Brotli c/enc/encode.c and c/enc/state.h.

#![deny(unsafe_code)]

use super::super::constants::{
    BROTLI_MAX_NDIRECT, BROTLI_MAX_NPOSTFIX, BROTLI_NUM_DISTANCE_SHORT_CODES, BROTLI_WINDOW_GAP,
    brotli_max_backward_limit,
};
use super::super::memory::{AllocFunc, Allocation, FreeFunc};
use super::backward_references::brotli_create_backward_references;
use super::backward_references_hq::{
    brotli_create_hq_zopfli_backward_references, brotli_create_zopfli_backward_references,
};
use super::bit_cost::brotli_bits_entropy;
use super::bit_stream::{
    brotli_store_meta_block, brotli_store_meta_block_fast, brotli_store_meta_block_trivial,
    brotli_store_uncompressed_meta_block,
};
use super::command::{Command, get_length_code};
use super::compress_fragment::{BrotliOnePassArena, brotli_compress_fragment_fast};
use super::compress_fragment_two_pass::{
    BrotliTwoPassArena, K_COMPRESS_FRAGMENT_TWO_PASS_BLOCK_SIZE, brotli_compress_fragment_two_pass,
};
use super::fast_log::{fast_log2, log2_floor_non_zero};
use super::hash::Hasher;
use super::histogram::{ContextType, brotli_context};
use super::memory::{EncBox, EncBuf, EncMemoryManager};
use super::metablock::{
    BROTLI_MAX_STATIC_CONTEXTS, MetaBlockSplit, brotli_build_meta_block,
    brotli_build_meta_block_greedy, brotli_optimize_histograms,
};
use super::params::{
    BROTLI_MAX_WINDOW_BITS, BrotliEncoderMode, BrotliEncoderOperation, BrotliEncoderParameter,
    BrotliEncoderParams, FAST_ONE_PASS_COMPRESSION_QUALITY, FAST_TWO_PASS_COMPRESSION_QUALITY,
    HQ_ZOPFLIFICATION_QUALITY, MAX_NUM_DELAYED_SYMBOLS, MAX_QUALITY_FOR_STATIC_ENTROPY_CODES,
    MIN_QUALITY_FOR_BLOCK_SPLIT, MIN_QUALITY_FOR_CONTEXT_MODELING,
    MIN_QUALITY_FOR_HQ_BLOCK_SPLITTING, MIN_QUALITY_FOR_HQ_CONTEXT_MODELING,
    MIN_QUALITY_FOR_NONZERO_DISTANCE_PARAMS, MIN_QUALITY_FOR_OPTIMIZE_HISTOGRAMS,
    ZOPFLIFICATION_QUALITY, brotli_init_distance_params, compute_lg_block, max_hash_table_size,
    max_metablock_size, sanitize_params,
};
use super::ringbuffer::RingBuffer;
use super::utf8_util::{K_MIN_UTF8_RATIO, brotli_is_mostly_utf8};
use super::write_bits::brotli_write_bits;
use std::ffi::c_void;
use std::fmt;

/// Brotli version matching pinned `c/common/version.h` (1.2.1).
pub const BROTLI_ENCODER_VERSION: u32 = (1 << 24) | (2 << 12) | 1;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum StreamState {
    Processing,
    FlushRequested,
    Finished,
    MetadataHead,
    MetadataBody,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum OutputSource {
    None,
    Storage(usize),
    TinyBuf(usize),
}

const BROTLI_FLINT_NEEDS_2_BYTES: i8 = 2;
const BROTLI_FLINT_WAITING_FOR_FLUSHING: i8 = -1;
const BROTLI_FLINT_DONE: i8 = -2;

/// Error returned by high-level Rust Brotli encoding helpers.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BrotliEncodeError {
    /// Instance allocation failed (out of memory or invalid allocator).
    AllocationFailed,
    /// Invalid encoder parameter or state transition.
    InvalidParameter,
    /// Stream compression failed (out of memory or invalid state).
    CompressionFailed,
}

impl fmt::Display for BrotliEncodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::AllocationFailed => f.write_str("Brotli encoder allocation failed"),
            Self::InvalidParameter => f.write_str("Brotli encoder rejected parameter"),
            Self::CompressionFailed => f.write_str("Brotli stream compression failed"),
        }
    }
}

impl std::error::Error for BrotliEncodeError {}

/// Outcome of a single [`EncoderInstance::compress_stream_slices`] call.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct StreamStep {
    pub consumed_in: usize,
    pub written_out: usize,
    pub total_out: usize,
}

/// Owned streaming Brotli encoder instance (`BrotliEncoderState`).
///
/// Field declaration order ensures all internal callback-allocated buffers are
/// freed before `_bootstrap` is released on drop, matching
/// `BrotliEncoderDestroyInstance`.
pub struct EncoderInstance {
    params: BrotliEncoderParams,
    memory_manager: EncMemoryManager,

    input_pos: u64,
    ringbuffer: RingBuffer,
    commands: EncBuf<Command>,
    num_commands: usize,
    num_literals: usize,
    last_insert_len: usize,
    last_flush_pos: u64,
    last_processed_pos: u64,
    dist_cache: [i32; BROTLI_NUM_DISTANCE_SHORT_CODES as usize],
    saved_dist_cache: [i32; 4],
    last_bytes: u16,
    last_bytes_bits: u8,
    flint: i8,
    prev_byte: u8,
    prev_byte2: u8,
    storage: EncBuf<u8>,

    hasher: Hasher,

    small_table: [i32; 1 << 10],
    large_table: EncBuf<i32>,

    one_pass_arena: Option<EncBox<BrotliOnePassArena>>,
    two_pass_arena: Option<EncBox<BrotliTwoPassArena>>,

    command_buf: EncBuf<u32>,
    literal_buf: EncBuf<u8>,

    total_in: u64,
    output_source: OutputSource,
    available_out: usize,
    total_out: u64,
    tiny_buf: [u8; 16],
    remaining_metadata_bytes: u32,
    stream_state: StreamState,

    is_last_block_emitted: bool,
    is_initialized: bool,

    /// Bootstrap state allocation charged to the configured allocator.
    /// Declared last so every internal buffer is freed before it on drop.
    _bootstrap: Option<Allocation>,
}

impl EncoderInstance {
    /// `BrotliEncoderCreateInstance(NULL, NULL, NULL)`.
    pub fn new() -> Option<Self> {
        let memory_manager = EncMemoryManager::default_manager();
        Self::with_manager(memory_manager)
    }

    /// `BrotliEncoderCreateInstance(alloc_func, free_func, opaque)`.
    ///
    /// Mixed `Some`/`None` callback pairs fail without invoking either
    /// callback.
    ///
    /// # Safety
    /// Any custom `alloc_func`/`free_func`/`opaque` must satisfy the same
    /// contract as `Allocator::from_callbacks` for this instance's full
    /// lifetime.
    #[allow(unsafe_code)]
    pub unsafe fn create(
        alloc_func: Option<AllocFunc>,
        free_func: Option<FreeFunc>,
        opaque: *mut c_void,
    ) -> Option<Self> {
        // SAFETY: Caller upholds Allocator::from_callbacks contract.
        let memory_manager =
            unsafe { EncMemoryManager::from_callbacks(alloc_func, free_func, opaque) }?;
        Self::with_manager(memory_manager)
    }

    fn with_manager(memory_manager: EncMemoryManager) -> Option<Self> {
        let bootstrap = memory_manager.bootstrap_alloc(std::mem::size_of::<Self>())?;
        let dist_cache = [4, 11, 15, 16, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
        let saved_dist_cache = [4, 11, 15, 16];
        Some(Self {
            params: BrotliEncoderParams::default(),
            memory_manager,
            input_pos: 0,
            ringbuffer: RingBuffer::new(),
            commands: EncBuf::empty(),
            num_commands: 0,
            num_literals: 0,
            last_insert_len: 0,
            last_flush_pos: 0,
            last_processed_pos: 0,
            dist_cache,
            saved_dist_cache,
            last_bytes: 0,
            last_bytes_bits: 0,
            flint: BROTLI_FLINT_DONE,
            prev_byte: 0,
            prev_byte2: 0,
            storage: EncBuf::empty(),
            hasher: Hasher::new(),
            small_table: [0i32; 1 << 10],
            large_table: EncBuf::empty(),
            one_pass_arena: None,
            two_pass_arena: None,
            command_buf: EncBuf::empty(),
            literal_buf: EncBuf::empty(),
            total_in: 0,
            output_source: OutputSource::None,
            available_out: 0,
            total_out: 0,
            tiny_buf: [0u8; 16],
            remaining_metadata_bytes: u32::MAX,
            stream_state: StreamState::Processing,
            is_last_block_emitted: false,
            is_initialized: false,
            _bootstrap: Some(bootstrap),
        })
    }

    /// `BrotliEncoderSetParameter`.
    pub fn set_parameter(&mut self, param: BrotliEncoderParameter, value: u32) -> bool {
        if self.is_initialized {
            return false;
        }
        match param {
            BrotliEncoderParameter::Mode => {
                self.params.mode_raw = value;
                true
            }
            BrotliEncoderParameter::Quality => {
                self.params.quality = value as i32;
                true
            }
            BrotliEncoderParameter::LgWin => {
                self.params.lgwin = value as i32;
                true
            }
            BrotliEncoderParameter::LgBlock => {
                self.params.lgblock = value as i32;
                true
            }
            BrotliEncoderParameter::DisableLiteralContextModeling => {
                if value != 0 && value != 1 {
                    return false;
                }
                self.params.disable_literal_context_modeling = value != 0;
                true
            }
            BrotliEncoderParameter::SizeHint => {
                self.params.size_hint = value as usize;
                true
            }
            BrotliEncoderParameter::LargeWindow => {
                self.params.large_window = value != 0;
                true
            }
            BrotliEncoderParameter::NPostfix => {
                self.params.dist.distance_postfix_bits = value;
                true
            }
            BrotliEncoderParameter::NDirect => {
                self.params.dist.num_direct_distance_codes = value;
                true
            }
            BrotliEncoderParameter::StreamOffset => {
                if value > (1u32 << 30) {
                    return false;
                }
                self.params.stream_offset = value as usize;
                true
            }
        }
    }

    /// `BrotliEncoderSetParameter` accepting a raw parameter discriminant.
    pub fn set_parameter_raw(&mut self, param: u32, value: u32) -> bool {
        let Some(p) = BrotliEncoderParameter::from_u32(param) else {
            return false;
        };
        self.set_parameter(p, value)
    }

    /// `BrotliEncoderHasMoreOutput`.
    #[inline]
    pub fn has_more_output(&self) -> bool {
        self.available_out != 0
    }

    /// `BrotliEncoderIsFinished`.
    #[inline]
    pub fn is_finished(&self) -> bool {
        self.stream_state == StreamState::Finished && !self.has_more_output()
    }

    /// `BrotliEncoderTakeOutput`.
    ///
    /// Pass `max_size == 0` to take all currently buffered output. The returned
    /// slice borrows `self` and is considered consumed immediately.
    pub fn take_output(&mut self, max_size: usize) -> &[u8] {
        let consumed_size = if max_size != 0 {
            max_size.min(self.available_out)
        } else {
            self.available_out
        };
        if consumed_size == 0 {
            return &[];
        }
        let source = self.output_source;
        match &mut self.output_source {
            OutputSource::Storage(off) | OutputSource::TinyBuf(off) => *off += consumed_size,
            OutputSource::None => return &[],
        }
        self.available_out -= consumed_size;
        self.total_out += consumed_size as u64;
        self.check_flush_complete();
        match source {
            OutputSource::Storage(off) => &self.storage.as_slice()[off..off + consumed_size],
            OutputSource::TinyBuf(off) => &self.tiny_buf[off..off + consumed_size],
            OutputSource::None => &[],
        }
    }

    /// `BrotliEncoderCompressStream` with advancing input/output slice cursors.
    pub fn compress_stream(
        &mut self,
        op: BrotliEncoderOperation,
        input: &mut &[u8],
        output: &mut &mut [u8],
        mut total_out: Option<&mut usize>,
    ) -> bool {
        if !self.ensure_initialized() {
            return false;
        }

        if self.remaining_metadata_bytes != u32::MAX {
            if input.len() != self.remaining_metadata_bytes as usize {
                return false;
            }
            if op != BrotliEncoderOperation::EmitMetadata {
                return false;
            }
        }

        if op == BrotliEncoderOperation::EmitMetadata {
            self.update_size_hint(0);
            return self.process_metadata(input, output, total_out);
        }

        if self.stream_state == StreamState::MetadataHead
            || self.stream_state == StreamState::MetadataBody
        {
            return false;
        }

        if self.stream_state != StreamState::Processing && !input.is_empty() {
            return false;
        }

        if self.params.quality == FAST_ONE_PASS_COMPRESSION_QUALITY
            || self.params.quality == FAST_TWO_PASS_COMPRESSION_QUALITY
        {
            return self.compress_stream_fast(op, input, output, total_out);
        }

        loop {
            let mut remaining_block_size = self.remaining_input_block_size();
            if self.flint >= 0 && remaining_block_size > (self.flint as usize) {
                remaining_block_size = self.flint as usize;
            }

            if remaining_block_size != 0 && !input.is_empty() {
                let copy_input_size = remaining_block_size.min(input.len());
                self.copy_input_to_ring_buffer(&input[..copy_input_size]);
                if self.memory_manager.is_oom() {
                    return false;
                }
                *input = &input[copy_input_size..];
                self.total_in += copy_input_size as u64;
                if self.flint > 0 {
                    self.flint -= copy_input_size as i8;
                }
                continue;
            }

            if self.inject_flush_or_push_output(output, total_out.as_deref_mut()) {
                if self.flint == BROTLI_FLINT_WAITING_FOR_FLUSHING {
                    self.check_flush_complete();
                    if self.stream_state == StreamState::Processing {
                        self.flint = BROTLI_FLINT_DONE;
                    }
                }
                continue;
            }

            if self.available_out == 0
                && self.stream_state == StreamState::Processing
                && (remaining_block_size == 0 || op != BrotliEncoderOperation::Process)
            {
                let is_last = input.is_empty() && op == BrotliEncoderOperation::Finish;
                let mut force_flush = input.is_empty() && op == BrotliEncoderOperation::Flush;
                if !is_last && self.flint == 0 {
                    self.flint = BROTLI_FLINT_WAITING_FOR_FLUSHING;
                    force_flush = true;
                }
                self.update_size_hint(input.len());
                if !self.encode_data(is_last, force_flush) {
                    return false;
                }
                if force_flush {
                    self.stream_state = StreamState::FlushRequested;
                }
                if is_last {
                    self.stream_state = StreamState::Finished;
                }
                continue;
            }
            break;
        }

        self.check_flush_complete();
        true
    }

    /// Convenience wrapper around [`Self::compress_stream`] operating on
    /// non-cursor slices and returning consumed/written byte counts.
    pub fn compress_stream_slices(
        &mut self,
        op: BrotliEncoderOperation,
        input: &[u8],
        output: &mut [u8],
    ) -> Result<StreamStep, BrotliEncodeError> {
        let orig_in = input.len();
        let orig_out = output.len();
        let mut in_cur = input;
        let mut out_cur = output;
        let mut total_out = self.total_out_clamped();
        if !self.compress_stream(op, &mut in_cur, &mut out_cur, Some(&mut total_out)) {
            return Err(BrotliEncodeError::CompressionFailed);
        }
        Ok(StreamStep {
            consumed_in: orig_in - in_cur.len(),
            written_out: orig_out - out_cur.len(),
            total_out,
        })
    }

    #[inline]
    fn input_block_size(&self) -> usize {
        1usize << self.params.lgblock
    }

    #[inline]
    fn unprocessed_input_size(&self) -> u64 {
        self.input_pos - self.last_processed_pos
    }

    #[inline]
    fn remaining_input_block_size(&self) -> usize {
        let delta = self.unprocessed_input_size();
        let block_size = self.input_block_size();
        if delta >= block_size as u64 {
            0
        } else {
            block_size - (delta as usize)
        }
    }

    #[inline]
    fn total_out_clamped(&self) -> usize {
        let max_val = usize::MAX as u64;
        if self.total_out < max_val {
            self.total_out as usize
        } else {
            usize::MAX
        }
    }

    #[inline]
    fn set_total_out(&self, total_out: Option<&mut usize>) {
        if let Some(out) = total_out {
            *out = self.total_out_clamped();
        }
    }

    fn ensure_storage(&mut self, size: usize) -> bool {
        if self.storage.len() < size {
            self.memory_manager.free(&mut self.storage);
            self.storage = self.memory_manager.alloc::<u8>(size);
            if self.memory_manager.is_oom() || (size > 0 && self.storage.is_empty()) {
                return false;
            }
        }
        true
    }

    fn prepare_hash_table(&mut self, quality: i32, input_size: usize) -> Option<(bool, usize)> {
        let max_table_size = max_hash_table_size(quality);
        let mut htsize = hash_table_size(max_table_size, input_size);
        debug_assert!(max_table_size >= 256);
        if quality == FAST_ONE_PASS_COMPRESSION_QUALITY && (htsize & 0xAAAAA) == 0 {
            htsize <<= 1;
        }
        if htsize <= self.small_table.len() {
            self.small_table[..htsize].fill(0);
            Some((true, htsize))
        } else {
            if htsize > self.large_table.len() {
                self.memory_manager.free(&mut self.large_table);
                self.large_table = self.memory_manager.alloc::<i32>(htsize);
                if self.memory_manager.is_oom() || self.large_table.is_empty() {
                    return None;
                }
            }
            self.large_table.as_mut_slice()[..htsize].fill(0);
            Some((false, htsize))
        }
    }

    fn ensure_initialized(&mut self) -> bool {
        if self.memory_manager.is_oom() {
            return false;
        }
        if self.is_initialized {
            return true;
        }

        self.last_bytes_bits = 0;
        self.last_bytes = 0;
        self.flint = BROTLI_FLINT_DONE;
        self.remaining_metadata_bytes = u32::MAX;

        sanitize_params(&mut self.params);
        self.params.lgblock = compute_lg_block(&self.params);
        choose_distance_params(&mut self.params);

        if self.params.stream_offset != 0 {
            self.flint = BROTLI_FLINT_NEEDS_2_BYTES;
            self.dist_cache[0] = -16;
            self.dist_cache[1] = -16;
            self.dist_cache[2] = -16;
            self.dist_cache[3] = -16;
            self.saved_dist_cache.copy_from_slice(&self.dist_cache[..4]);
        }

        self.ringbuffer.setup(&self.params);

        let mut lgwin = self.params.lgwin;
        if self.params.quality == FAST_ONE_PASS_COMPRESSION_QUALITY
            || self.params.quality == FAST_TWO_PASS_COMPRESSION_QUALITY
        {
            lgwin = lgwin.max(18);
        }
        if self.params.stream_offset == 0 {
            encode_window_bits(
                lgwin,
                self.params.large_window,
                &mut self.last_bytes,
                &mut self.last_bytes_bits,
            );
        } else {
            self.params.stream_offset = self
                .params
                .stream_offset
                .min(brotli_max_backward_limit(lgwin as u32));
        }

        if self.params.quality == FAST_ONE_PASS_COMPRESSION_QUALITY {
            let Some(mut arena) = self.memory_manager.alloc_one::<BrotliOnePassArena>() else {
                return false;
            };
            init_command_prefix_codes(&mut arena);
            self.one_pass_arena = Some(arena);
        } else if self.params.quality == FAST_TWO_PASS_COMPRESSION_QUALITY {
            let Some(arena) = self.memory_manager.alloc_one::<BrotliTwoPassArena>() else {
                return false;
            };
            self.two_pass_arena = Some(arena);
        }

        self.is_initialized = true;
        true
    }

    fn copy_input_to_ring_buffer(&mut self, input: &[u8]) {
        self.ringbuffer.write(&mut self.memory_manager, input);
        if self.memory_manager.is_oom() {
            return;
        }
        self.input_pos += input.len() as u64;
        if self.ringbuffer.pos <= self.ringbuffer.mask {
            let pos = self.ringbuffer.pos as usize;
            self.ringbuffer.buffer_mut()[pos..pos + 7].fill(0);
        }
    }

    fn update_last_processed_pos(&mut self) -> bool {
        let wrapped_last_processed_pos = wrap_position(self.last_processed_pos);
        let wrapped_input_pos = wrap_position(self.input_pos);
        self.last_processed_pos = self.input_pos;
        wrapped_input_pos < wrapped_last_processed_pos
    }

    fn extend_last_command(&mut self, bytes: &mut u32, wrapped_last_processed_pos: &mut u32) {
        let last_command = &mut self.commands.as_mut_slice()[self.num_commands - 1];
        let data = self.ringbuffer.buffer();
        let mask = self.ringbuffer.mask;
        let max_backward_distance = (1u64 << self.params.lgwin) - (BROTLI_WINDOW_GAP as u64);
        let last_copy_len = u64::from(last_command.copy_len & 0x01FF_FFFF);
        let last_processed_pos = self.last_processed_pos - last_copy_len;
        let max_distance = last_processed_pos.min(max_backward_distance);
        let cmd_dist = i64::from(self.dist_cache[0]) as u64;
        let distance_code = last_command.restore_distance_code(&self.params.dist);

        if distance_code < BROTLI_NUM_DISTANCE_SHORT_CODES
            || u64::from(distance_code - (BROTLI_NUM_DISTANCE_SHORT_CODES - 1)) == cmd_dist
        {
            if cmd_dist <= max_distance {
                let cmd_dist_u32 = cmd_dist as u32;
                while *bytes != 0
                    && data[(*wrapped_last_processed_pos & mask) as usize]
                        == data[(wrapped_last_processed_pos.wrapping_sub(cmd_dist_u32) & mask)
                            as usize]
                {
                    last_command.copy_len += 1;
                    *bytes -= 1;
                    *wrapped_last_processed_pos = wrapped_last_processed_pos.wrapping_add(1);
                }
            }
            let copy_len_code = ((last_command.copy_len & 0x01FF_FFFF) as i32
                + (last_command.copy_len >> 25) as i32) as usize;
            last_command.cmd_prefix = get_length_code(
                last_command.insert_len as usize,
                copy_len_code,
                (last_command.dist_prefix & 0x3FF) == 0,
            );
        }
    }

    fn encode_data(&mut self, is_last: bool, force_flush: bool) -> bool {
        let delta = self.unprocessed_input_size();
        let mut bytes = delta as u32;
        let mut wrapped_last_processed_pos = wrap_position(self.last_processed_pos);
        let fast_compress = self.params.quality == FAST_ONE_PASS_COMPRESSION_QUALITY
            || self.params.quality == FAST_TWO_PASS_COMPRESSION_QUALITY;

        if delta == 0 {
            if !self.ringbuffer.has_buffer() {
                if is_last {
                    debug_assert!(self.last_bytes_bits <= 14);
                    self.last_bytes |= 3u16 << self.last_bytes_bits;
                    self.last_bytes_bits += 2;
                    self.tiny_buf[0] = self.last_bytes as u8;
                    self.tiny_buf[1] = (self.last_bytes >> 8) as u8;
                    self.output_source = OutputSource::TinyBuf(0);
                    self.available_out = ((self.last_bytes_bits as usize) + 7) >> 3;
                    return true;
                } else {
                    self.available_out = 0;
                    return true;
                }
            } else if !is_last && (!force_flush || fast_compress) {
                self.available_out = 0;
                return true;
            }
        }
        debug_assert!(self.ringbuffer.has_buffer());

        if self.is_last_block_emitted {
            return false;
        }
        if is_last {
            self.is_last_block_emitted = true;
        }

        if delta > self.input_block_size() as u64 {
            return false;
        }

        if self.params.quality == FAST_TWO_PASS_COMPRESSION_QUALITY && self.command_buf.is_empty() {
            self.command_buf = self
                .memory_manager
                .alloc::<u32>(K_COMPRESS_FRAGMENT_TWO_PASS_BLOCK_SIZE);
            self.literal_buf = self
                .memory_manager
                .alloc::<u8>(K_COMPRESS_FRAGMENT_TWO_PASS_BLOCK_SIZE);
            if self.memory_manager.is_oom()
                || self.command_buf.is_empty()
                || self.literal_buf.is_empty()
            {
                return false;
            }
        }

        if fast_compress {
            let mut storage_ix = self.last_bytes_bits as usize;
            let bytes_usize = bytes as usize;
            if !self.ensure_storage(2 * bytes_usize + 503) {
                return false;
            }
            {
                let storage = self.storage.as_mut_slice();
                storage[0] = self.last_bytes as u8;
                storage[1] = (self.last_bytes >> 8) as u8;
            }
            let Some((use_small, table_size)) =
                self.prepare_hash_table(self.params.quality, bytes_usize)
            else {
                return false;
            };
            let mask = self.ringbuffer.mask as usize;
            let start = (wrapped_last_processed_pos as usize) & mask;
            let input_slice = &self.ringbuffer.buffer()[start..start + bytes_usize];
            let table = if use_small {
                &mut self.small_table[..table_size]
            } else {
                &mut self.large_table.as_mut_slice()[..table_size]
            };
            if self.params.quality == FAST_ONE_PASS_COMPRESSION_QUALITY {
                let arena = self.one_pass_arena.as_mut().expect("one-pass arena");
                brotli_compress_fragment_fast(
                    arena,
                    input_slice,
                    is_last,
                    table,
                    table_size,
                    &mut storage_ix,
                    self.storage.as_mut_slice(),
                );
            } else {
                let arena = self.two_pass_arena.as_mut().expect("two-pass arena");
                brotli_compress_fragment_two_pass(
                    arena,
                    input_slice,
                    is_last,
                    self.command_buf.as_mut_slice(),
                    self.literal_buf.as_mut_slice(),
                    table,
                    table_size,
                    &mut storage_ix,
                    self.storage.as_mut_slice(),
                );
            }
            if self.memory_manager.is_oom() {
                return false;
            }
            self.last_bytes = u16::from(self.storage.as_slice()[storage_ix >> 3]);
            self.last_bytes_bits = (storage_ix & 7) as u8;
            self.update_last_processed_pos();
            self.output_source = OutputSource::Storage(0);
            self.available_out = storage_ix >> 3;
            return true;
        }

        // Ensure command buffer capacity.
        {
            let mut newsize = self.num_commands + (bytes as usize) / 2 + 1;
            if newsize > self.commands.len() {
                newsize += (bytes as usize) / 4 + 16;
                let mut new_commands = self.memory_manager.alloc::<Command>(newsize);
                if self.memory_manager.is_oom() || new_commands.is_empty() {
                    return false;
                }
                if !self.commands.is_empty() {
                    new_commands.as_mut_slice()[..self.num_commands]
                        .copy_from_slice(&self.commands.as_slice()[..self.num_commands]);
                    self.memory_manager.free(&mut self.commands);
                }
                self.commands = new_commands;
            }
        }

        let mask = self.ringbuffer.mask as usize;
        self.hasher.init_or_stitch_to_previous_block(
            &mut self.memory_manager,
            self.ringbuffer.buffer(),
            mask,
            &mut self.params,
            wrapped_last_processed_pos as usize,
            bytes as usize,
            is_last,
        );

        let literal_context_mode = choose_context_mode(
            &self.params,
            self.ringbuffer.buffer(),
            wrap_position(self.last_flush_pos) as usize,
            mask,
            (self.input_pos - self.last_flush_pos) as usize,
        );

        if self.memory_manager.is_oom() {
            return false;
        }

        if self.num_commands != 0 && self.last_insert_len == 0 {
            self.extend_last_command(&mut bytes, &mut wrapped_last_processed_pos);
        }

        if self.params.quality == ZOPFLIFICATION_QUALITY {
            debug_assert_eq!(self.params.hasher.hasher_type, 10);
            let cmd_start = self.num_commands;
            brotli_create_zopfli_backward_references(
                &mut self.memory_manager,
                bytes as usize,
                wrapped_last_processed_pos as usize,
                self.ringbuffer.buffer(),
                mask,
                &self.params,
                &mut self.hasher,
                &mut self.dist_cache,
                &mut self.last_insert_len,
                &mut self.commands.as_mut_slice()[cmd_start..],
                &mut self.num_commands,
                &mut self.num_literals,
            );
            if self.memory_manager.is_oom() {
                return false;
            }
        } else if self.params.quality == HQ_ZOPFLIFICATION_QUALITY {
            debug_assert_eq!(self.params.hasher.hasher_type, 10);
            let cmd_start = self.num_commands;
            brotli_create_hq_zopfli_backward_references(
                &mut self.memory_manager,
                bytes as usize,
                wrapped_last_processed_pos as usize,
                self.ringbuffer.buffer(),
                mask,
                &self.params,
                &mut self.hasher,
                &mut self.dist_cache,
                &mut self.last_insert_len,
                &mut self.commands.as_mut_slice()[cmd_start..],
                &mut self.num_commands,
                &mut self.num_literals,
            );
            if self.memory_manager.is_oom() {
                return false;
            }
        } else {
            let cmd_start = self.num_commands;
            brotli_create_backward_references(
                bytes as usize,
                wrapped_last_processed_pos as usize,
                self.ringbuffer.buffer(),
                mask,
                &self.params,
                &mut self.hasher,
                &mut self.dist_cache,
                &mut self.last_insert_len,
                &mut self.commands.as_mut_slice()[cmd_start..],
                &mut self.num_commands,
                &mut self.num_literals,
            );
        }

        {
            let max_length = max_metablock_size(&self.params);
            let max_literals = max_length / 8;
            let max_commands = max_length / 8;
            let processed_bytes = (self.input_pos - self.last_flush_pos) as usize;
            let next_input_fits_metablock = processed_bytes + self.input_block_size() <= max_length;
            let should_flush = self.params.quality < MIN_QUALITY_FOR_BLOCK_SPLIT
                && self.num_literals + self.num_commands >= MAX_NUM_DELAYED_SYMBOLS;
            if !is_last
                && !force_flush
                && !should_flush
                && next_input_fits_metablock
                && self.num_literals < max_literals
                && self.num_commands < max_commands
            {
                if self.update_last_processed_pos() {
                    self.hasher.reset();
                }
                self.available_out = 0;
                return true;
            }
        }

        if self.last_insert_len > 0 {
            self.commands.as_mut_slice()[self.num_commands] =
                Command::init_insert(self.last_insert_len);
            self.num_commands += 1;
            self.num_literals += self.last_insert_len;
            self.last_insert_len = 0;
        }

        if !is_last && self.input_pos == self.last_flush_pos {
            self.available_out = 0;
            return true;
        }

        let metablock_size = (self.input_pos - self.last_flush_pos) as usize;
        if !self.ensure_storage(2 * metablock_size + 503) {
            return false;
        }
        let mut storage_ix = self.last_bytes_bits as usize;
        {
            let storage = self.storage.as_mut_slice();
            storage[0] = self.last_bytes as u8;
            storage[1] = (self.last_bytes >> 8) as u8;
        }

        write_meta_block_internal(
            &mut self.memory_manager,
            self.ringbuffer.buffer(),
            mask,
            self.last_flush_pos,
            metablock_size,
            is_last,
            literal_context_mode,
            &self.params,
            self.prev_byte,
            self.prev_byte2,
            self.num_literals,
            &mut self.commands.as_mut_slice()[..self.num_commands],
            &self.saved_dist_cache,
            &mut self.dist_cache,
            &mut storage_ix,
            self.storage.as_mut_slice(),
        );
        if self.memory_manager.is_oom() {
            return false;
        }

        self.last_bytes = u16::from(self.storage.as_slice()[storage_ix >> 3]);
        self.last_bytes_bits = (storage_ix & 7) as u8;
        self.last_flush_pos = self.input_pos;
        if self.update_last_processed_pos() {
            self.hasher.reset();
        }
        let data = self.ringbuffer.buffer();
        if self.last_flush_pos > 0 {
            self.prev_byte = data[((self.last_flush_pos as u32).wrapping_sub(1) as usize) & mask];
        }
        if self.last_flush_pos > 1 {
            self.prev_byte2 = data[((self.last_flush_pos as u32).wrapping_sub(2) as usize) & mask];
        }
        self.num_commands = 0;
        self.num_literals = 0;
        self.saved_dist_cache.copy_from_slice(&self.dist_cache[..4]);
        self.output_source = OutputSource::Storage(0);
        self.available_out = storage_ix >> 3;
        true
    }

    fn write_metadata_header(&mut self, block_size: usize) -> usize {
        let mut storage_ix = self.last_bytes_bits as usize;
        self.tiny_buf[0] = self.last_bytes as u8;
        self.tiny_buf[1] = (self.last_bytes >> 8) as u8;
        self.last_bytes = 0;
        self.last_bytes_bits = 0;

        brotli_write_bits(1, 0, &mut storage_ix, &mut self.tiny_buf);
        brotli_write_bits(2, 3, &mut storage_ix, &mut self.tiny_buf);
        brotli_write_bits(1, 0, &mut storage_ix, &mut self.tiny_buf);
        if block_size == 0 {
            brotli_write_bits(2, 0, &mut storage_ix, &mut self.tiny_buf);
        } else {
            let nbits = if block_size == 1 {
                1
            } else {
                log2_floor_non_zero(block_size - 1) + 1
            };
            let nbytes = nbits.div_ceil(8);
            brotli_write_bits(2, u64::from(nbytes), &mut storage_ix, &mut self.tiny_buf);
            brotli_write_bits(
                (8 * nbytes) as usize,
                (block_size - 1) as u64,
                &mut storage_ix,
                &mut self.tiny_buf,
            );
        }
        (storage_ix + 7) >> 3
    }

    fn inject_byte_padding_block(&mut self) {
        let mut seal = u32::from(self.last_bytes);
        let mut seal_bits = self.last_bytes_bits as usize;
        self.last_bytes = 0;
        self.last_bytes_bits = 0;
        seal |= 0x6u32 << seal_bits;
        seal_bits += 6;

        let dest: &mut [u8] = match self.output_source {
            OutputSource::Storage(off) => {
                let pos = off + self.available_out;
                &mut self.storage.as_mut_slice()[pos..]
            }
            OutputSource::TinyBuf(off) => {
                let pos = off + self.available_out;
                &mut self.tiny_buf[pos..]
            }
            OutputSource::None => {
                self.output_source = OutputSource::TinyBuf(0);
                &mut self.tiny_buf[..]
            }
        };
        dest[0] = seal as u8;
        if seal_bits > 8 {
            dest[1] = (seal >> 8) as u8;
        }
        if seal_bits > 16 {
            dest[2] = (seal >> 16) as u8;
        }
        self.available_out += (seal_bits + 7) >> 3;
    }

    fn inject_flush_or_push_output(
        &mut self,
        output: &mut &mut [u8],
        total_out: Option<&mut usize>,
    ) -> bool {
        if self.stream_state == StreamState::FlushRequested && self.last_bytes_bits != 0 {
            self.inject_byte_padding_block();
            return true;
        }

        if self.available_out != 0 && !output.is_empty() {
            let copy_output_size = self.available_out.min(output.len());
            let src = match self.output_source {
                OutputSource::Storage(off) => &self.storage.as_slice()[off..off + copy_output_size],
                OutputSource::TinyBuf(off) => &self.tiny_buf[off..off + copy_output_size],
                OutputSource::None => unreachable!("available_out != 0 implies active output"),
            };
            output[..copy_output_size].copy_from_slice(src);
            let tmp = std::mem::take(output);
            *output = &mut tmp[copy_output_size..];
            match &mut self.output_source {
                OutputSource::Storage(off) | OutputSource::TinyBuf(off) => {
                    *off += copy_output_size;
                }
                OutputSource::None => {}
            }
            self.available_out -= copy_output_size;
            self.total_out += copy_output_size as u64;
            self.set_total_out(total_out);
            return true;
        }

        false
    }

    fn check_flush_complete(&mut self) {
        if self.stream_state == StreamState::FlushRequested && self.available_out == 0 {
            self.stream_state = StreamState::Processing;
            self.output_source = OutputSource::None;
        }
    }

    fn compress_stream_fast(
        &mut self,
        op: BrotliEncoderOperation,
        input: &mut &[u8],
        output: &mut &mut [u8],
        mut total_out: Option<&mut usize>,
    ) -> bool {
        let block_size_limit = 1usize << self.params.lgwin;
        let buf_size =
            K_COMPRESS_FRAGMENT_TWO_PASS_BLOCK_SIZE.min(input.len().min(block_size_limit));
        let mut tmp_command_buf: EncBuf<u32> = EncBuf::empty();
        let mut tmp_literal_buf: EncBuf<u8> = EncBuf::empty();
        let mut use_state_bufs = false;

        if self.params.quality != FAST_ONE_PASS_COMPRESSION_QUALITY
            && self.params.quality != FAST_TWO_PASS_COMPRESSION_QUALITY
        {
            return false;
        }

        if self.params.quality == FAST_TWO_PASS_COMPRESSION_QUALITY {
            if self.command_buf.is_empty() && buf_size == K_COMPRESS_FRAGMENT_TWO_PASS_BLOCK_SIZE {
                self.command_buf = self
                    .memory_manager
                    .alloc::<u32>(K_COMPRESS_FRAGMENT_TWO_PASS_BLOCK_SIZE);
                self.literal_buf = self
                    .memory_manager
                    .alloc::<u8>(K_COMPRESS_FRAGMENT_TWO_PASS_BLOCK_SIZE);
                if self.memory_manager.is_oom()
                    || self.command_buf.is_empty()
                    || self.literal_buf.is_empty()
                {
                    return false;
                }
            }
            if !self.command_buf.is_empty() {
                use_state_bufs = true;
            } else {
                tmp_command_buf = self.memory_manager.alloc::<u32>(buf_size);
                tmp_literal_buf = self.memory_manager.alloc::<u8>(buf_size);
                if self.memory_manager.is_oom()
                    || (buf_size > 0 && (tmp_command_buf.is_empty() || tmp_literal_buf.is_empty()))
                {
                    return false;
                }
            }
        }

        loop {
            if self.inject_flush_or_push_output(output, total_out.as_deref_mut()) {
                continue;
            }

            if self.available_out == 0
                && self.stream_state == StreamState::Processing
                && (!input.is_empty() || op != BrotliEncoderOperation::Process)
            {
                let block_size = block_size_limit.min(input.len());
                let is_last = input.len() == block_size && op == BrotliEncoderOperation::Finish;
                let force_flush = input.len() == block_size && op == BrotliEncoderOperation::Flush;
                let max_out_size = 2 * block_size + 503;
                let mut storage_ix = self.last_bytes_bits as usize;

                if force_flush && block_size == 0 {
                    self.stream_state = StreamState::FlushRequested;
                    continue;
                }

                let inplace = max_out_size <= output.len();
                if !inplace && !self.ensure_storage(max_out_size) {
                    return false;
                }

                let Some((use_small, table_size)) =
                    self.prepare_hash_table(self.params.quality, block_size)
                else {
                    return false;
                };

                let storage_slice: &mut [u8] = if inplace {
                    &mut output[..max_out_size]
                } else {
                    self.storage.as_mut_slice()
                };
                storage_slice[0] = self.last_bytes as u8;
                storage_slice[1] = (self.last_bytes >> 8) as u8;

                let table = if use_small {
                    &mut self.small_table[..table_size]
                } else {
                    &mut self.large_table.as_mut_slice()[..table_size]
                };

                let block_input = &input[..block_size];
                if self.params.quality == FAST_ONE_PASS_COMPRESSION_QUALITY {
                    let arena = self.one_pass_arena.as_mut().expect("one-pass arena");
                    brotli_compress_fragment_fast(
                        arena,
                        block_input,
                        is_last,
                        table,
                        table_size,
                        &mut storage_ix,
                        storage_slice,
                    );
                } else {
                    let arena = self.two_pass_arena.as_mut().expect("two-pass arena");
                    let (cmd_buf, lit_buf) = if use_state_bufs {
                        (
                            self.command_buf.as_mut_slice(),
                            self.literal_buf.as_mut_slice(),
                        )
                    } else {
                        (
                            tmp_command_buf.as_mut_slice(),
                            tmp_literal_buf.as_mut_slice(),
                        )
                    };
                    brotli_compress_fragment_two_pass(
                        arena,
                        block_input,
                        is_last,
                        cmd_buf,
                        lit_buf,
                        table,
                        table_size,
                        &mut storage_ix,
                        storage_slice,
                    );
                }
                if self.memory_manager.is_oom() {
                    return false;
                }

                let last_byte = storage_slice[storage_ix >> 3];
                if block_size != 0 {
                    *input = &input[block_size..];
                    self.total_in += block_size as u64;
                }
                let out_bytes = storage_ix >> 3;
                if inplace {
                    debug_assert!(out_bytes <= output.len());
                    debug_assert!((storage_ix & 7) == 0 || out_bytes < output.len());
                    let tmp = std::mem::take(output);
                    *output = &mut tmp[out_bytes..];
                    self.total_out += out_bytes as u64;
                    self.set_total_out(total_out.as_deref_mut());
                } else {
                    self.output_source = OutputSource::Storage(0);
                    self.available_out = out_bytes;
                }
                self.last_bytes = u16::from(last_byte);
                self.last_bytes_bits = (storage_ix & 7) as u8;

                if force_flush {
                    self.stream_state = StreamState::FlushRequested;
                }
                if is_last {
                    self.stream_state = StreamState::Finished;
                }
                continue;
            }
            break;
        }

        self.memory_manager.free(&mut tmp_command_buf);
        self.memory_manager.free(&mut tmp_literal_buf);
        self.check_flush_complete();
        true
    }

    fn process_metadata(
        &mut self,
        input: &mut &[u8],
        output: &mut &mut [u8],
        mut total_out: Option<&mut usize>,
    ) -> bool {
        if input.len() > (1usize << 24) {
            return false;
        }
        if self.stream_state == StreamState::Processing {
            self.remaining_metadata_bytes = input.len() as u32;
            self.stream_state = StreamState::MetadataHead;
        }
        if self.stream_state != StreamState::MetadataHead
            && self.stream_state != StreamState::MetadataBody
        {
            return false;
        }

        loop {
            if self.inject_flush_or_push_output(output, total_out.as_deref_mut()) {
                continue;
            }
            if self.available_out != 0 {
                break;
            }

            if self.input_pos != self.last_flush_pos {
                if !self.encode_data(false, true) {
                    return false;
                }
                continue;
            }

            if self.stream_state == StreamState::MetadataHead {
                let header_len = self.write_metadata_header(self.remaining_metadata_bytes as usize);
                self.output_source = OutputSource::TinyBuf(0);
                self.available_out = header_len;
                self.stream_state = StreamState::MetadataBody;
                continue;
            } else {
                if self.remaining_metadata_bytes == 0 {
                    self.remaining_metadata_bytes = u32::MAX;
                    self.stream_state = StreamState::Processing;
                    break;
                }
                if !output.is_empty() {
                    let copy = (self.remaining_metadata_bytes as usize).min(output.len());
                    output[..copy].copy_from_slice(&input[..copy]);
                    *input = &input[copy..];
                    self.total_in += copy as u64;
                    self.remaining_metadata_bytes -= copy as u32;
                    let tmp = std::mem::take(output);
                    *output = &mut tmp[copy..];
                } else {
                    let copy = (self.remaining_metadata_bytes as usize).min(16);
                    self.tiny_buf[..copy].copy_from_slice(&input[..copy]);
                    *input = &input[copy..];
                    self.total_in += copy as u64;
                    self.remaining_metadata_bytes -= copy as u32;
                    self.output_source = OutputSource::TinyBuf(0);
                    self.available_out = copy;
                }
                continue;
            }
        }

        true
    }

    fn update_size_hint(&mut self, available_in: usize) {
        if self.params.size_hint == 0 {
            let delta = self.unprocessed_input_size();
            let tail = available_in as u64;
            let limit = 1u64 << 30;
            let total = if delta >= limit || tail >= limit || (delta + tail) >= limit {
                limit as usize
            } else {
                (delta + tail) as usize
            };
            self.params.size_hint = total;
        }
    }
}

#[inline]
fn wrap_position(position: u64) -> u32 {
    let mut result = position as u32;
    let gb = position >> 30;
    if gb > 2 {
        result = (result & ((1u32 << 30) - 1)) | ((((gb - 1) & 1) as u32 + 1) << 30);
    }
    result
}

#[inline]
fn hash_table_size(max_table_size: usize, input_size: usize) -> usize {
    let mut htsize = 256usize;
    while htsize < max_table_size && htsize < input_size {
        htsize <<= 1;
    }
    htsize
}

fn encode_window_bits(
    lgwin: i32,
    large_window: bool,
    last_bytes: &mut u16,
    last_bytes_bits: &mut u8,
) {
    if large_window {
        *last_bytes = (((lgwin & 0x3F) << 8) | 0x11) as u16;
        *last_bytes_bits = 14;
    } else if lgwin == 16 {
        *last_bytes = 0;
        *last_bytes_bits = 1;
    } else if lgwin == 17 {
        *last_bytes = 1;
        *last_bytes_bits = 7;
    } else if lgwin > 17 {
        *last_bytes = (((lgwin - 17) << 1) | 0x01) as u16;
        *last_bytes_bits = 4;
    } else {
        *last_bytes = (((lgwin - 8) << 4) | 0x01) as u16;
        *last_bytes_bits = 7;
    }
}

fn init_command_prefix_codes(s: &mut BrotliOnePassArena) {
    const K_DEFAULT_COMMAND_DEPTHS: [u8; 128] = [
        0, 4, 4, 5, 6, 6, 7, 7, 7, 7, 7, 8, 8, 8, 8, 8, 0, 0, 0, 4, 4, 4, 4, 4, 5, 5, 6, 6, 6, 6,
        7, 7, 7, 7, 10, 10, 10, 10, 10, 10, 0, 4, 4, 5, 5, 5, 6, 6, 7, 8, 8, 9, 10, 10, 10, 10, 10,
        10, 10, 10, 10, 10, 10, 10, 5, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 6, 6, 6, 6, 6,
        6, 5, 5, 5, 5, 5, 5, 4, 4, 4, 4, 4, 4, 4, 5, 5, 5, 5, 5, 5, 6, 6, 7, 7, 7, 8, 10, 12, 12,
        12, 12, 12, 12, 12, 12, 12, 12, 12, 12, 0, 0, 0, 0,
    ];
    const K_DEFAULT_COMMAND_BITS: [u16; 128] = [
        0, 0, 8, 9, 3, 35, 7, 71, 39, 103, 23, 47, 175, 111, 239, 31, 0, 0, 0, 4, 12, 2, 10, 6, 13,
        29, 11, 43, 27, 59, 87, 55, 15, 79, 319, 831, 191, 703, 447, 959, 0, 14, 1, 25, 5, 21, 19,
        51, 119, 159, 95, 223, 479, 991, 63, 575, 127, 639, 383, 895, 255, 767, 511, 1023, 14, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 27, 59, 7, 39, 23, 55, 30, 1, 17, 9, 25, 5, 0, 8,
        4, 12, 2, 10, 6, 21, 13, 29, 3, 19, 11, 15, 47, 31, 95, 63, 127, 255, 767, 2815, 1791,
        3839, 511, 2559, 1535, 3583, 1023, 3071, 2047, 4095, 0, 0, 0, 0,
    ];
    const K_DEFAULT_COMMAND_CODE: [u8; 57] = [
        0xff, 0x77, 0xd5, 0xbf, 0xe7, 0xde, 0xea, 0x9e, 0x51, 0x5d, 0xde, 0xc6, 0x70, 0x57, 0xbc,
        0x58, 0x58, 0x58, 0xd8, 0xd8, 0x58, 0xd5, 0xcb, 0x8c, 0xea, 0xe0, 0xc3, 0x87, 0x1f, 0x83,
        0xc1, 0x60, 0x1c, 0x67, 0xb2, 0xaa, 0x06, 0x83, 0xc1, 0x60, 0x30, 0x18, 0xcc, 0xa1, 0xce,
        0x88, 0x54, 0x94, 0x46, 0xe1, 0xb0, 0xd0, 0x4e, 0xb2, 0xf7, 0x04, 0x00,
    ];
    s.cmd_depth.copy_from_slice(&K_DEFAULT_COMMAND_DEPTHS);
    s.cmd_bits.copy_from_slice(&K_DEFAULT_COMMAND_BITS);
    s.cmd_code[..K_DEFAULT_COMMAND_CODE.len()].copy_from_slice(&K_DEFAULT_COMMAND_CODE);
    s.cmd_code_numbits = 448;
}

fn estimate_entropy(population: &[u32]) -> f64 {
    let mut total = 0usize;
    let mut result = 0.0f64;
    for &p in population {
        total += p as usize;
        result += f64::from(p) * fast_log2(p as usize);
    }
    (total as f64) * fast_log2(total) - result
}

const K_STATIC_CONTEXT_MAP_CONTINUATION: [u32; 64] = [
    1, 1, 2, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
];

const K_STATIC_CONTEXT_MAP_SIMPLE_UTF8: [u32; 64] = [
    0, 0, 1, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
];

const K_STATIC_CONTEXT_MAP_COMPLEX_UTF8: [u32; 64] = [
    11, 11, 12, 12, 0, 0, 0, 0, 1, 1, 9, 9, 2, 2, 2, 2, 1, 1, 1, 1, 8, 3, 3, 3, 1, 1, 1, 1, 2, 2,
    2, 2, 8, 4, 4, 4, 8, 7, 4, 4, 8, 0, 0, 0, 3, 3, 3, 3, 5, 5, 10, 5, 5, 5, 10, 5, 6, 6, 6, 6, 6,
    6, 6, 6,
];

fn choose_context_map(
    quality: i32,
    bigram_histo: &[u32],
    num_literal_contexts: &mut usize,
    literal_context_map: &mut Option<&'static [u32; 64]>,
) {
    let mut monogram_histo = [0u32; 3];
    let mut two_prefix_histo = [0u32; 6];
    for i in 0..9 {
        monogram_histo[i % 3] += bigram_histo[i];
        two_prefix_histo[i % 6] += bigram_histo[i];
    }
    let mut entropy = [0.0f64; 4];
    entropy[1] = estimate_entropy(&monogram_histo);
    entropy[2] =
        estimate_entropy(&two_prefix_histo[0..3]) + estimate_entropy(&two_prefix_histo[3..6]);
    for i in 0..3 {
        entropy[3] += estimate_entropy(&bigram_histo[3 * i..3 * i + 3]);
    }

    let total = (monogram_histo[0] + monogram_histo[1] + monogram_histo[2]) as usize;
    debug_assert!(total != 0);
    entropy[0] = 1.0 / (total as f64);
    entropy[1] *= entropy[0];
    entropy[2] *= entropy[0];
    entropy[3] *= entropy[0];

    if quality < MIN_QUALITY_FOR_HQ_CONTEXT_MODELING {
        entropy[3] = entropy[1] * 10.0;
    }
    if entropy[1] - entropy[2] < 0.2 && entropy[1] - entropy[3] < 0.2 {
        *num_literal_contexts = 1;
    } else if entropy[2] - entropy[3] < 0.02 {
        *num_literal_contexts = 2;
        *literal_context_map = Some(&K_STATIC_CONTEXT_MAP_SIMPLE_UTF8);
    } else {
        *num_literal_contexts = 3;
        *literal_context_map = Some(&K_STATIC_CONTEXT_MAP_CONTINUATION);
    }
}

#[allow(clippy::too_many_arguments)]
fn should_use_complex_static_context_map(
    input: &[u8],
    mut start_pos: usize,
    length: usize,
    mask: usize,
    size_hint: usize,
    num_literal_contexts: &mut usize,
    literal_context_map: &mut Option<&'static [u32; 64]>,
    arena: &mut [u32],
) -> bool {
    if size_hint < (1 << 20) {
        return false;
    }
    let end_pos = start_pos + length;
    arena[..32 * (BROTLI_MAX_STATIC_CONTEXTS + 1)].fill(0);
    let mut total = 0u32;
    while start_pos + 64 <= end_pos {
        let stride_end_pos = start_pos + 64;
        let mut prev2 = input[start_pos & mask];
        let mut prev1 = input[(start_pos + 1) & mask];
        for pos in (start_pos + 2)..stride_end_pos {
            let literal = input[pos & mask];
            let context = K_STATIC_CONTEXT_MAP_COMPLEX_UTF8
                [brotli_context(prev1, prev2, ContextType::Utf8)]
                as usize;
            total += 1;
            arena[(literal >> 3) as usize] += 1;
            arena[32 + (context << 5) + ((literal >> 3) as usize)] += 1;
            prev2 = prev1;
            prev1 = literal;
        }
        start_pos += 4096;
    }
    let mut entropy = [0.0f64; 3];
    entropy[1] = estimate_entropy(&arena[..32]);
    for i in 0..BROTLI_MAX_STATIC_CONTEXTS {
        let base = 32 + (i << 5);
        entropy[2] += estimate_entropy(&arena[base..base + 32]);
    }
    entropy[0] = 1.0 / f64::from(total);
    entropy[1] *= entropy[0];
    entropy[2] *= entropy[0];
    if entropy[2] > 3.0 || entropy[1] - entropy[2] < 0.2 {
        false
    } else {
        *num_literal_contexts = BROTLI_MAX_STATIC_CONTEXTS;
        *literal_context_map = Some(&K_STATIC_CONTEXT_MAP_COMPLEX_UTF8);
        true
    }
}

#[allow(clippy::too_many_arguments)]
fn decide_over_literal_context_modeling(
    input: &[u8],
    mut start_pos: usize,
    length: usize,
    mask: usize,
    quality: i32,
    size_hint: usize,
    num_literal_contexts: &mut usize,
    literal_context_map: &mut Option<&'static [u32; 64]>,
    arena: &mut [u32],
) {
    if quality < MIN_QUALITY_FOR_CONTEXT_MODELING || length < 64 {
        return;
    }
    if should_use_complex_static_context_map(
        input,
        start_pos,
        length,
        mask,
        size_hint,
        num_literal_contexts,
        literal_context_map,
        arena,
    ) {
        return;
    }
    let end_pos = start_pos + length;
    arena[..9].fill(0);
    const LUT: [usize; 4] = [0, 0, 1, 2];
    while start_pos + 64 <= end_pos {
        let stride_end_pos = start_pos + 64;
        let mut prev = LUT[(input[start_pos & mask] >> 6) as usize] * 3;
        for pos in (start_pos + 1)..stride_end_pos {
            let literal = input[pos & mask];
            arena[prev + LUT[(literal >> 6) as usize]] += 1;
            prev = LUT[(literal >> 6) as usize] * 3;
        }
        start_pos += 4096;
    }
    choose_context_map(
        quality,
        &arena[..9],
        num_literal_contexts,
        literal_context_map,
    );
}

fn should_compress(
    data: &[u8],
    mask: usize,
    last_flush_pos: u64,
    bytes: usize,
    num_literals: usize,
    num_commands: usize,
) -> bool {
    if bytes <= 2 {
        return false;
    }
    if num_commands < (bytes >> 8) + 2 && (num_literals as f64) > 0.99 * (bytes as f64) {
        let mut literal_histo = [0u32; 256];
        const K_SAMPLE_RATE: u32 = 13;
        const K_INV_SAMPLE_RATE: f64 = 1.0 / 13.0;
        const K_MIN_ENTROPY: f64 = 7.92;
        let bit_cost_threshold = (bytes as f64) * K_MIN_ENTROPY * K_INV_SAMPLE_RATE;
        let t = bytes.div_ceil(K_SAMPLE_RATE as usize);
        let mut pos = last_flush_pos as u32;
        for _ in 0..t {
            literal_histo[data[(pos as usize) & mask] as usize] += 1;
            pos = pos.wrapping_add(K_SAMPLE_RATE);
        }
        if brotli_bits_entropy(&literal_histo, 256) > bit_cost_threshold {
            return false;
        }
    }
    true
}

fn choose_context_mode(
    params: &BrotliEncoderParams,
    data: &[u8],
    pos: usize,
    mask: usize,
    length: usize,
) -> ContextType {
    if params.quality >= MIN_QUALITY_FOR_HQ_BLOCK_SPLITTING
        && !brotli_is_mostly_utf8(data, pos, mask, length, K_MIN_UTF8_RATIO)
    {
        return ContextType::Signed;
    }
    ContextType::Utf8
}

fn choose_distance_params(params: &mut BrotliEncoderParams) {
    let mut distance_postfix_bits = 0u32;
    let mut num_direct_distance_codes = 0u32;

    if params.quality >= MIN_QUALITY_FOR_NONZERO_DISTANCE_PARAMS {
        if params.mode_raw == BrotliEncoderMode::Font as u32 {
            distance_postfix_bits = 1;
            num_direct_distance_codes = 12;
        } else {
            distance_postfix_bits = params.dist.distance_postfix_bits;
            num_direct_distance_codes = params.dist.num_direct_distance_codes;
        }
        let ndirect_msb = (num_direct_distance_codes >> distance_postfix_bits) & 0x0F;
        if distance_postfix_bits > BROTLI_MAX_NPOSTFIX
            || num_direct_distance_codes > BROTLI_MAX_NDIRECT
            || (ndirect_msb << distance_postfix_bits) != num_direct_distance_codes
        {
            distance_postfix_bits = 0;
            num_direct_distance_codes = 0;
        }
    }

    brotli_init_distance_params(
        &mut params.dist,
        distance_postfix_bits,
        num_direct_distance_codes,
        params.large_window,
    );
}

#[allow(clippy::too_many_arguments)]
fn write_meta_block_internal(
    m: &mut EncMemoryManager,
    data: &[u8],
    mask: usize,
    last_flush_pos: u64,
    bytes: usize,
    is_last: bool,
    literal_context_mode: ContextType,
    params: &BrotliEncoderParams,
    prev_byte: u8,
    prev_byte2: u8,
    num_literals: usize,
    commands: &mut [Command],
    saved_dist_cache: &[i32; 4],
    dist_cache: &mut [i32],
    storage_ix: &mut usize,
    storage: &mut [u8],
) {
    let wrapped_last_flush_pos = wrap_position(last_flush_pos) as usize;
    let mut block_params = *params;

    if bytes == 0 {
        brotli_write_bits(2, 3, storage_ix, storage);
        *storage_ix = (*storage_ix + 7) & !7;
        return;
    }

    if !should_compress(
        data,
        mask,
        last_flush_pos,
        bytes,
        num_literals,
        commands.len(),
    ) {
        dist_cache[..4].copy_from_slice(saved_dist_cache);
        brotli_store_uncompressed_meta_block(
            is_last,
            data,
            wrapped_last_flush_pos,
            mask,
            bytes,
            storage_ix,
            storage,
        );
        return;
    }

    debug_assert!(*storage_ix <= 14);
    let last_bytes = (u16::from(storage[1]) << 8) | u16::from(storage[0]);
    let last_bytes_bits = *storage_ix;

    if params.quality <= MAX_QUALITY_FOR_STATIC_ENTROPY_CODES {
        brotli_store_meta_block_fast(
            m,
            data,
            wrapped_last_flush_pos,
            bytes,
            mask,
            is_last,
            params,
            commands,
            storage_ix,
            storage,
        );
        if m.is_oom() {
            return;
        }
    } else if params.quality < MIN_QUALITY_FOR_BLOCK_SPLIT {
        brotli_store_meta_block_trivial(
            m,
            data,
            wrapped_last_flush_pos,
            bytes,
            mask,
            is_last,
            params,
            commands,
            storage_ix,
            storage,
        );
        if m.is_oom() {
            return;
        }
    } else {
        let mut mb = MetaBlockSplit::new();
        if params.quality < MIN_QUALITY_FOR_HQ_BLOCK_SPLITTING {
            let mut num_literal_contexts = 1usize;
            let mut literal_context_map: Option<&'static [u32; 64]> = None;
            if !params.disable_literal_context_modeling {
                let mut arena = m.alloc::<u32>(32 * (BROTLI_MAX_STATIC_CONTEXTS + 1));
                if m.is_oom() || arena.is_empty() {
                    return;
                }
                decide_over_literal_context_modeling(
                    data,
                    wrapped_last_flush_pos,
                    bytes,
                    mask,
                    params.quality,
                    params.size_hint,
                    &mut num_literal_contexts,
                    &mut literal_context_map,
                    arena.as_mut_slice(),
                );
                m.free(&mut arena);
            }
            brotli_build_meta_block_greedy(
                m,
                data,
                wrapped_last_flush_pos,
                mask,
                prev_byte,
                prev_byte2,
                literal_context_mode,
                num_literal_contexts,
                literal_context_map,
                commands,
                &mut mb,
            );
            if m.is_oom() {
                return;
            }
        } else {
            brotli_build_meta_block(
                m,
                data,
                wrapped_last_flush_pos,
                mask,
                &mut block_params,
                prev_byte,
                prev_byte2,
                commands,
                literal_context_mode,
                &mut mb,
            );
            if m.is_oom() {
                return;
            }
        }
        if params.quality >= MIN_QUALITY_FOR_OPTIMIZE_HISTOGRAMS {
            brotli_optimize_histograms(block_params.dist.alphabet_size_limit, &mut mb);
        }
        brotli_store_meta_block(
            m,
            data,
            wrapped_last_flush_pos,
            bytes,
            mask,
            prev_byte,
            prev_byte2,
            is_last,
            &block_params,
            literal_context_mode,
            commands,
            &mb,
            storage_ix,
            storage,
        );
        if m.is_oom() {
            return;
        }
        mb.destroy(m);
    }

    if bytes + 4 < (*storage_ix >> 3) {
        dist_cache[..4].copy_from_slice(saved_dist_cache);
        storage[0] = last_bytes as u8;
        storage[1] = (last_bytes >> 8) as u8;
        *storage_ix = last_bytes_bits;
        brotli_store_uncompressed_meta_block(
            is_last,
            data,
            wrapped_last_flush_pos,
            mask,
            bytes,
            storage_ix,
            storage,
        );
    }
}

/// `BrotliEncoderMaxCompressedSize`.
///
/// Returns `0` if the result does not fit in `usize`.
pub fn brotli_encoder_max_compressed_size(input_size: usize) -> usize {
    if input_size == 0 {
        return 2;
    }
    let num_large_blocks = input_size >> 14;
    let overhead = 2usize
        .wrapping_add(4usize.wrapping_mul(num_large_blocks))
        .wrapping_add(3)
        .wrapping_add(1);
    let result = input_size.wrapping_add(overhead);
    if result < input_size { 0 } else { result }
}

fn make_uncompressed_stream(input: &[u8], output: &mut [u8]) -> usize {
    let mut size = input.len();
    let mut result = 0usize;
    let mut offset = 0usize;
    if size == 0 {
        output[0] = 6;
        return 1;
    }
    output[result] = 0x21;
    result += 1;
    output[result] = 0x03;
    result += 1;
    while size > 0 {
        let chunk_size = size.min(1usize << 24) as u32;
        let nibbles = if chunk_size > (1u32 << 20) {
            2u32
        } else if chunk_size > (1u32 << 16) {
            1u32
        } else {
            0u32
        };
        let bits = (nibbles << 1) | ((chunk_size - 1) << 3) | (1u32 << (19 + 4 * nibbles));
        output[result] = bits as u8;
        output[result + 1] = (bits >> 8) as u8;
        output[result + 2] = (bits >> 16) as u8;
        result += 3;
        if nibbles == 2 {
            output[result] = (bits >> 24) as u8;
            result += 1;
        }
        let chunk_usize = chunk_size as usize;
        output[result..result + chunk_usize].copy_from_slice(&input[offset..offset + chunk_usize]);
        result += chunk_usize;
        offset += chunk_usize;
        size -= chunk_usize;
    }
    output[result] = 3;
    result + 1
}

/// `BrotliEncoderCompress`: one-shot memory-to-memory compression.
///
/// Returns `Some(written_len)` on success or `None` if `encoded_buffer` is too
/// small or compression fails.
pub fn brotli_encoder_compress(
    quality: i32,
    lgwin: i32,
    mode: BrotliEncoderMode,
    input: &[u8],
    encoded_buffer: &mut [u8],
) -> Option<usize> {
    let out_size = encoded_buffer.len();
    let max_out_size = brotli_encoder_max_compressed_size(input.len());
    if out_size == 0 {
        return None;
    }
    if input.is_empty() {
        encoded_buffer[0] = 6;
        return Some(1);
    }

    let mut s = EncoderInstance::new()?;
    s.set_parameter(BrotliEncoderParameter::Quality, quality as u32);
    s.set_parameter(BrotliEncoderParameter::LgWin, lgwin as u32);
    s.set_parameter(BrotliEncoderParameter::Mode, mode as u32);
    s.set_parameter(BrotliEncoderParameter::SizeHint, input.len() as u32);
    if lgwin > BROTLI_MAX_WINDOW_BITS {
        s.set_parameter(BrotliEncoderParameter::LargeWindow, 1);
    }

    let mut next_in = input;
    let mut next_out: &mut [u8] = encoded_buffer;
    let mut total_out = 0usize;
    let mut result = s.compress_stream(
        BrotliEncoderOperation::Finish,
        &mut next_in,
        &mut next_out,
        Some(&mut total_out),
    );
    if !s.is_finished() {
        result = false;
    }
    drop(s);

    if !result || (max_out_size != 0 && total_out > max_out_size) {
        if max_out_size == 0 {
            return None;
        }
        if out_size >= max_out_size {
            return Some(make_uncompressed_stream(input, encoded_buffer));
        }
        return None;
    }
    Some(total_out)
}

/// `BrotliEncoderCreateInstance` with the default allocator.
pub fn brotli_encoder_create_instance_default() -> Option<Box<EncoderInstance>> {
    EncoderInstance::new().map(Box::new)
}

/// `BrotliEncoderCreateInstance` with optional custom allocator callbacks.
///
/// # Safety
/// Same safety contract as [`EncoderInstance::create`].
#[allow(unsafe_code)]
pub unsafe fn brotli_encoder_create_instance(
    alloc_func: Option<AllocFunc>,
    free_func: Option<FreeFunc>,
    opaque: *mut c_void,
) -> Option<Box<EncoderInstance>> {
    // SAFETY: Caller upholds EncoderInstance::create contract.
    unsafe { EncoderInstance::create(alloc_func, free_func, opaque) }.map(Box::new)
}

/// `BrotliEncoderDestroyInstance`, including its `None` no-op.
pub fn brotli_encoder_destroy_instance(instance: Option<Box<EncoderInstance>>) {
    drop(instance);
}

/// `BrotliEncoderSetParameter`.
pub fn brotli_encoder_set_parameter(
    state: &mut EncoderInstance,
    param: BrotliEncoderParameter,
    value: u32,
) -> bool {
    state.set_parameter(param, value)
}

/// `BrotliEncoderCompressStream`.
pub fn brotli_encoder_compress_stream(
    state: &mut EncoderInstance,
    op: BrotliEncoderOperation,
    input: &mut &[u8],
    output: &mut &mut [u8],
    total_out: Option<&mut usize>,
) -> bool {
    state.compress_stream(op, input, output, total_out)
}

/// `BrotliEncoderHasMoreOutput`.
pub fn brotli_encoder_has_more_output(state: &EncoderInstance) -> bool {
    state.has_more_output()
}

/// `BrotliEncoderIsFinished`.
pub fn brotli_encoder_is_finished(state: &EncoderInstance) -> bool {
    state.is_finished()
}

/// `BrotliEncoderTakeOutput`.
pub fn brotli_encoder_take_output<'a>(
    state: &'a mut EncoderInstance,
    size: &mut usize,
) -> &'a [u8] {
    let slice = state.take_output(*size);
    *size = slice.len();
    slice
}

/// `BrotliEncoderVersion`.
pub const fn brotli_encoder_version() -> u32 {
    BROTLI_ENCODER_VERSION
}

/// Compresses a `brob` box payload identically to `BrotliCompress` in
/// upstream `libjxl/lib/jxl/encode.cc`.
pub fn brotli_compress_box(quality: u32, input: &[u8]) -> Result<Vec<u8>, BrotliEncodeError> {
    let mut enc = EncoderInstance::new().ok_or(BrotliEncodeError::AllocationFailed)?;
    if !enc.set_parameter(BrotliEncoderParameter::Quality, quality)
        || !enc.set_parameter(BrotliEncoderParameter::SizeHint, input.len() as u32)
    {
        return Err(BrotliEncodeError::InvalidParameter);
    }

    const BUFFER_SIZE: usize = 128 * 1024;
    let mut temp_buffer = vec![0u8; BUFFER_SIZE];
    let mut out = Vec::new();
    let mut next_in = input;
    let mut total_out = 0usize;

    loop {
        let mut next_out: &mut [u8] = temp_buffer.as_mut_slice();
        if !enc.compress_stream(
            BrotliEncoderOperation::Finish,
            &mut next_in,
            &mut next_out,
            Some(&mut total_out),
        ) {
            return Err(BrotliEncodeError::CompressionFailed);
        }
        let written = BUFFER_SIZE - next_out.len();
        out.extend_from_slice(&temp_buffer[..written]);
        if enc.is_finished() {
            break;
        }
    }

    Ok(out)
}
