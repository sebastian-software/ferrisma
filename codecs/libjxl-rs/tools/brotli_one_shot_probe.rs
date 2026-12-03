// Copyright (c) the JPEG XL Project Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license in LICENSE.
#![allow(dead_code)]
#[path = "../src/brotli/bit_reader.rs"]
mod bit_reader;
#[path = "../src/brotli/bitfield.rs"]
mod bitfield;
#[path = "../src/brotli/default_memory.rs"]
mod default_memory;
#[path = "../src/brotli/layout.rs"]
mod layout;
#[path = "../src/brotli/memory.rs"]
mod memory;
#[path = "../src/brotli/running.rs"]
mod running;
#[path = "../src/brotli/shared_dictionary.rs"]
mod shared_dictionary;
#[path = "../src/brotli/state.rs"]
mod state;
#[path = "../src/brotli/static_descriptors.rs"]
mod static_descriptors;
#[path = "../src/brotli/tables.rs"]
mod tables;

#[path = "../src/brotli/compound_dictionary.rs"]
mod compound_dictionary;
#[path = "../src/brotli/ringbuffer.rs"]
mod ringbuffer;
#[path = "../src/brotli/status.rs"]
mod status;

#[path = "../src/brotli/instance.rs"]
mod instance;
#[path = "../src/brotli/reader_copy.rs"]
mod reader_copy;
#[path = "../src/brotli/stream_blocks.rs"]
mod stream_blocks;
#[path = "../src/brotli/stream_input.rs"]
mod stream_input;

#[path = "../src/brotli/stream_output.rs"]
mod stream_output;

#[path = "../src/brotli/constants.rs"]
mod constants;
#[path = "../src/brotli/context_map.rs"]
mod context_map;
#[path = "../src/brotli/huffman.rs"]
mod huffman;
#[path = "../src/brotli/huffman_reader.rs"]
mod huffman_reader;
#[path = "../src/brotli/metablock.rs"]
mod metablock;
#[path = "../src/brotli/mtf.rs"]
mod mtf;
#[path = "../src/brotli/stream_header.rs"]
mod stream_header;
#[path = "../src/brotli/symbols.rs"]
mod symbols;
#[path = "../src/brotli/tree_group.rs"]
mod tree_group;

#[path = "../src/brotli/block_length.rs"]
mod block_length;
#[path = "../src/brotli/stream_switch.rs"]
mod stream_switch;
#[path = "../src/brotli/stream_tables.rs"]
mod stream_tables;

#[path = "../src/brotli/command.rs"]
mod command;
#[path = "../src/brotli/distance.rs"]
mod distance;
#[path = "../src/brotli/raw_bytes.rs"]
mod raw_bytes;
#[path = "../src/brotli/raw_transform.rs"]
mod raw_transform;
#[path = "../src/brotli/stream.rs"]
mod stream;
#[path = "../src/brotli/stream_commands.rs"]
mod stream_commands;
#[path = "../src/brotli/transform.rs"]
mod transform;

#[path = "../src/brotli/one_shot.rs"]
mod one_shot;
// The one-shot observer of tools/oracle/brotli_one_shot.cc, request for
// request: the same caller buffers, NULL arguments and response format.
use std::fmt::Write;
fn unhex(h: &str) -> Vec<u8> {
    if h == "-" {
        return Vec::new();
    }
    (0..h.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&h[i..i + 2], 16).unwrap())
        .collect()
}
fn buffer(v: &[u8], out: &mut String) {
    if v.len() > 4096 {
        let mut h: u64 = 14695981039346656037;
        for &b in v {
            h ^= u64::from(b);
            h = h.wrapping_mul(1099511628211);
        }
        write!(out, "#{h:016x}").unwrap();
    } else if v.is_empty() {
        out.push('-');
    } else {
        for b in v {
            write!(out, "{b:02x}").unwrap();
        }
    }
}
pub fn observe(line: &str) -> String {
    let mut w = line.split_whitespace();
    assert_eq!(w.next(), Some("oneshot"));
    let kind: u32 = w.next().unwrap().parse().unwrap();
    let capacity: usize = w.next().unwrap().parse().unwrap();
    let data = unhex(w.next().unwrap());
    assert!(kind <= 2 && (kind == 1 || capacity <= 1 << 20));
    assert!(kind != 2 || data.is_empty());
    // One extra byte keeps a zero-capacity caller buffer non-NULL.
    let mut output = vec![0xcc; if kind == 1 { 0 } else { capacity + 1 }];
    let encoded = if kind == 2 {
        std::ptr::null()
    } else {
        data.as_ptr()
    };
    let decoded = if kind == 1 {
        std::ptr::null_mut()
    } else {
        output.as_mut_ptr()
    };
    let mut size = capacity;
    // SAFETY: The input is live and initialized for its length (or NULL with
    // length zero); the caller buffer is writable for `capacity` bytes or
    // NULL; the size cell is a distinct local.
    let r = unsafe { one_shot::decompress_raw(data.len(), encoded, &mut size, decoded) };
    let mut out = format!("R{r}:{size}:");
    if kind == 1 {
        out.push('-');
    } else {
        buffer(&output[..capacity], &mut out);
    }
    out
}
fn main() {
    use std::io::BufRead;
    for line in std::io::stdin().lock().lines() {
        println!("{}", observe(&line.unwrap()));
    }
}
