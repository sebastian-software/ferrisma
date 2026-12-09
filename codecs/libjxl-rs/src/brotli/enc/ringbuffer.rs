// Copyright 2013 Google Inc. All Rights Reserved.
// Distributed under the MIT license in licenses/BROTLI-MIT.txt.
// Mechanical translation of pinned Brotli c/enc/ringbuffer.h.

#![forbid(unsafe_code)]

use super::memory::{EncBuf, EncMemoryManager};
use super::params::{BrotliEncoderParams, compute_rb_bits};

const SLACK_FOR_EIGHT_BYTE_HASHING_EVERYWHERE: usize = 7;

/// Sliding window over input data with 2 leading prefix bytes and 7 trailing
/// slack bytes for 8-byte unaligned hashing.
pub(crate) struct RingBuffer {
    pub(crate) size: u32,
    pub(crate) mask: u32,
    pub(crate) tail_size: u32,
    pub(crate) total_size: u32,
    pub(crate) cur_size: u32,
    pub(crate) pos: u32,
    data: EncBuf<u8>,
}

impl RingBuffer {
    pub(crate) fn new() -> Self {
        Self {
            size: 0,
            mask: 0,
            tail_size: 0,
            total_size: 0,
            cur_size: 0,
            pos: 0,
            data: EncBuf::empty(),
        }
    }

    pub(crate) fn setup(&mut self, params: &BrotliEncoderParams) {
        let window_bits = compute_rb_bits(params);
        let tail_bits = params.lgblock;
        self.size = 1u32 << window_bits;
        self.mask = self.size - 1;
        self.tail_size = 1u32 << tail_bits;
        self.total_size = self.size + self.tail_size;
    }

    #[allow(dead_code)]
    pub(crate) fn free(&mut self, m: &mut EncMemoryManager) {
        m.free(&mut self.data);
    }

    #[inline]
    pub(crate) fn has_buffer(&self) -> bool {
        !self.data.is_empty()
    }

    /// Returns the buffer slice starting at `buffer_ = data_ + 2`.
    #[inline]
    pub(crate) fn buffer(&self) -> &[u8] {
        if self.data.is_empty() {
            &[]
        } else {
            &self.data.as_slice()[2..]
        }
    }

    #[inline]
    pub(crate) fn buffer_mut(&mut self) -> &mut [u8] {
        if self.data.is_empty() {
            &mut []
        } else {
            &mut self.data.as_mut_slice()[2..]
        }
    }

    fn init_buffer(&mut self, m: &mut EncMemoryManager, buflen: u32) {
        let total = 2 + (buflen as usize) + SLACK_FOR_EIGHT_BYTE_HASHING_EVERYWHERE;
        let mut new_data = m.alloc::<u8>(total);
        if m.is_oom() {
            return;
        }
        if !self.data.is_empty() {
            let old_len = 2 + (self.cur_size as usize) + SLACK_FOR_EIGHT_BYTE_HASHING_EVERYWHERE;
            new_data.as_mut_slice()[..old_len].copy_from_slice(&self.data.as_slice()[..old_len]);
            m.free(&mut self.data);
        }
        self.data = new_data;
        self.cur_size = buflen;
        let raw = self.data.as_mut_slice();
        raw[0] = 0;
        raw[1] = 0;
        let slack_start = 2 + (self.cur_size as usize);
        raw[slack_start..slack_start + SLACK_FOR_EIGHT_BYTE_HASHING_EVERYWHERE].fill(0);
    }

    fn write_tail(&mut self, bytes: &[u8]) {
        let masked_pos = (self.pos & self.mask) as usize;
        let tail_size = self.tail_size as usize;
        if masked_pos < tail_size {
            let p = (self.size as usize) + masked_pos;
            let count = bytes.len().min(tail_size - masked_pos);
            self.buffer_mut()[p..p + count].copy_from_slice(&bytes[..count]);
        }
    }

    pub(crate) fn write(&mut self, m: &mut EncMemoryManager, bytes: &[u8]) {
        let n = bytes.len();
        if self.pos == 0 && n < (self.tail_size as usize) {
            self.pos = n as u32;
            self.init_buffer(m, self.pos);
            if m.is_oom() {
                return;
            }
            self.buffer_mut()[..n].copy_from_slice(bytes);
            return;
        }
        if self.cur_size < self.total_size {
            self.init_buffer(m, self.total_size);
            if m.is_oom() {
                return;
            }
            let size = self.size as usize;
            let buf = self.buffer_mut();
            buf[size - 2] = 0;
            buf[size - 1] = 0;
            buf[size] = 241;
        }
        {
            let masked_pos = (self.pos & self.mask) as usize;
            let size = self.size as usize;
            let total_size = self.total_size as usize;
            self.write_tail(bytes);
            if masked_pos + n <= size {
                self.buffer_mut()[masked_pos..masked_pos + n].copy_from_slice(bytes);
            } else {
                let first = n.min(total_size - masked_pos);
                let buf = self.buffer_mut();
                buf[masked_pos..masked_pos + first].copy_from_slice(&bytes[..first]);
                let rem_start = size - masked_pos;
                let rem_len = n - rem_start;
                buf[..rem_len].copy_from_slice(&bytes[rem_start..rem_start + rem_len]);
            }
        }
        {
            let not_first_lap = (self.pos & (1u32 << 31)) != 0;
            let rb_pos_mask = (1u32 << 31) - 1;
            let size = self.size as usize;
            let raw = self.data.as_mut_slice();
            raw[0] = raw[2 + size - 2];
            raw[1] = raw[2 + size - 1];
            self.pos = (self.pos & rb_pos_mask).wrapping_add((n as u32) & rb_pos_mask);
            if not_first_lap {
                self.pos |= 1u32 << 31;
            }
        }
    }
}
