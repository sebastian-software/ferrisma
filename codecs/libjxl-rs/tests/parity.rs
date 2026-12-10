// Copyright (c) the JPEG XL Project Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license in LICENSE.
// Boundary adapters for the actual Rust and C++ implementations. Neither
// adapter provides an alternative implementation of the serialization logic.

#![cfg(feature = "cpp-oracle")]

#[path = "common/skcms_profile_observation.rs"]
mod skcms_profile_observation;

use jxl::jxl::base::status::{Status, StatusCode, status_code};
use jxl::jxl::dec_bit_reader::BitReader;
use jxl::jxl::enc_aux_out::{AuxOut, LayerType};
use jxl::jxl::enc_bit_writer::BitWriter;
use jxl::jxl::field_encodings::{Fields, U32Distr, U32Enc, bits, bits_offset, val};
use jxl::jxl::fields::{bits_coder, bundle, f16_coder, u32_coder, u64_coder};
use jxl::jxl::headers::{AnimationHeader, PreviewHeader, SizeHeader};
use std::fmt::Write as _;
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::str::FromStr;

#[path = "common/bundles.rs"]
mod bundles;

#[path = "parity/decode_to_jpeg.rs"]
mod decode_to_jpeg;
#[path = "parity/from_linear.rs"]
mod from_linear;
#[path = "parity/icc_reader.rs"]
mod icc_reader;
#[path = "parity/jpeg_metadata.rs"]
mod jpeg_metadata;
#[path = "parity/jpeg_writer.rs"]
mod jpeg_writer;
#[path = "parity/skcms_parser.rs"]
mod skcms_parser;
#[path = "parity/to_linear.rs"]
mod to_linear;

#[path = "parity/retained_frame_owners.rs"]
mod retained_frame_owners;

#[path = "parity/noise_render.rs"]
mod noise_render;

#[path = "parity/frame_decoder.rs"]
mod frame_decoder;
#[path = "parity/frame_sequences.rs"]
mod frame_sequences;

#[path = "parity/decoder_effects.rs"]
mod decoder_effects;

#[path = "parity/low_memory_pipeline.rs"]
mod low_memory_pipeline;

#[path = "parity/patches.rs"]
mod patches;

#[path = "parity/blending_stage.rs"]
mod blending_stage;
#[path = "parity/chroma_image.rs"]
mod chroma_image;
#[path = "parity/chroma_stages.rs"]
mod chroma_stages;
#[path = "parity/color_output.rs"]
mod color_output;
#[path = "parity/decode_test_inventory.rs"]
mod decode_test_inventory;
#[path = "parity/decoder_abi.rs"]
mod decoder_abi;
#[path = "parity/decoder_api.rs"]
mod decoder_api;
#[path = "parity/decoder_geometry.rs"]
mod decoder_geometry;
#[path = "parity/decoder_input.rs"]
mod decoder_input;
#[path = "parity/decoder_public.rs"]
mod decoder_public;
#[path = "parity/default_cms.rs"]
mod default_cms;
#[path = "parity/encode_test_inventory.rs"]
mod encode_test_inventory;
#[path = "parity/encoder_color.rs"]
mod encoder_color;
#[path = "parity/encoder_public.rs"]
mod encoder_public;
#[path = "parity/encoder_vardct_all.rs"]
mod encoder_vardct_all;
#[path = "parity/extra_channels.rs"]
mod extra_channels;
#[path = "parity/gain_map.rs"]
mod gain_map;
#[path = "common/gain_map.rs"]
mod gain_map_protocol;
#[path = "parity/icc_codec.rs"]
mod icc_codec;
#[path = "parity/output_stage.rs"]
mod output_stage;

#[path = "parity/skcms_transform.rs"]
mod skcms_transform;
#[path = "parity/spot_color.rs"]
mod spot_color;

#[path = "parity/jpeg_reconstruction.rs"]
mod jpeg_reconstruction;

#[path = "common/jpeg_reconstruction.rs"]
mod jpeg_reconstruction_protocol;

#[path = "common/jpeg_data.rs"]
mod jpeg_data_protocol;

#[path = "parity/splines.rs"]
mod splines;

#[path = "parity/epf.rs"]
mod epf;

#[path = "parity/ac_group_symbols.rs"]
mod ac_group_symbols;

#[path = "parity/block_context.rs"]
mod block_context;

#[path = "parity/dct.rs"]
mod dct;

#[path = "parity/encoder_heuristics.rs"]
mod encoder_heuristics;

#[path = "parity/encoder_ar.rs"]
mod encoder_ar;
#[path = "parity/encoder_coefficients.rs"]
mod encoder_coefficients;

#[path = "parity/encoder_transforms.rs"]
mod encoder_transforms;

#[path = "parity/entropy.rs"]
mod entropy;

#[path = "parity/huffman.rs"]
mod huffman;

#[path = "parity/ans.rs"]
mod ans;

#[path = "parity/cluster.rs"]
mod cluster;

#[path = "parity/lz77.rs"]
mod lz77;

#[path = "parity/enc_entropy.rs"]
mod enc_entropy;

#[path = "parity/cms.rs"]
mod cms;

#[path = "parity/skcms_fitting.rs"]
mod skcms_fitting;
#[path = "parity/skcms_matrix.rs"]
mod skcms_matrix;
#[path = "parity/skcms_transfer.rs"]
mod skcms_transfer;

#[path = "parity/metadata.rs"]
mod metadata;

#[path = "parity/frame.rs"]
mod frame;

#[path = "parity/enc_frame.rs"]
mod enc_frame;

#[path = "parity/quant_dc.rs"]
mod quant_dc;

#[path = "parity/quant_ac.rs"]
mod quant_ac;

#[path = "parity/quant_storage.rs"]
mod quant_storage;

#[path = "parity/quantizer.rs"]
mod quantizer;

#[path = "parity/aux_stats.rs"]
mod aux_stats;

#[path = "parity/frame_output.rs"]
mod frame_output;

#[path = "parity/external_image.rs"]
mod external_image;

#[path = "parity/frame_buffers.rs"]
mod frame_buffers;

#[path = "parity/shared_primitives.rs"]
mod shared_primitives;

#[path = "parity/modular_frame_decoder.rs"]
mod modular_frame_decoder;

#[path = "parity/render_pipeline.rs"]
mod render_pipeline;

#[path = "parity/modular_groups.rs"]
mod modular_groups;
#[path = "parity/modular_pixels.rs"]
mod modular_pixels;

#[path = "parity/gaborish_stage.rs"]
mod gaborish_stage;

#[path = "parity/upsampling.rs"]
mod upsampling;

#[path = "parity/output_encoding.rs"]
mod output_encoding;

#[path = "parity/decoder_state.rs"]
mod decoder_state;

#[path = "parity/cms_stage.rs"]
mod cms_stage;

#[path = "parity/xyb_stage.rs"]
mod xyb_stage;

#[path = "parity/tone_mapping.rs"]
mod tone_mapping;

#[path = "parity/decode_frame.rs"]
mod decode_frame;

#[path = "parity/float_output.rs"]
mod float_output;

#[path = "parity/uint_output.rs"]
mod uint_output;

#[path = "parity/whole_image.rs"]
mod whole_image;

#[path = "parity/sample_conversion.rs"]
mod sample_conversion;

#[path = "parity/modular_frame.rs"]
mod modular_frame;

#[path = "parity/modular_frame_state.rs"]
mod modular_frame_state;

#[path = "parity/coeff_orders.rs"]
mod coeff_orders;
#[path = "parity/toc.rs"]
mod toc;

#[path = "parity/image.rs"]
mod image;

#[path = "parity/rct.rs"]
mod rct;

#[path = "parity/learn.rs"]
mod learn;
#[path = "parity/ma.rs"]
mod ma;
#[path = "parity/modular_decode.rs"]
mod modular_decode;
#[path = "parity/predict.rs"]
mod predict;
#[path = "parity/transforms.rs"]
mod transforms;

fn next(seed: &mut u64) -> u64 {
    *seed ^= *seed << 13;
    *seed ^= *seed >> 7;
    *seed ^= *seed << 17;
    *seed
}

fn number<T: FromStr>(args: &mut std::str::SplitWhitespace<'_>) -> T
where
    T::Err: std::fmt::Debug,
{
    args.next().expect("test argument").parse().unwrap()
}

fn hex(bytes: &[u8]) -> String {
    if bytes.is_empty() {
        return "-".to_owned();
    }
    let mut result = String::new();
    for byte in bytes {
        write!(result, "{byte:02x}").unwrap();
    }
    result
}

fn unhex(hex: &str) -> Vec<u8> {
    if hex == "-" {
        return Vec::new();
    }
    (0..hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
        .collect()
}

fn pad(writer: &mut BitWriter) {
    writer
        .with_max_bits(
            7,
            LayerType::Header,
            None,
            |w, _| {
                w.zero_pad_to_byte();
                Ok(())
            },
            false,
        )
        .unwrap();
}

fn prefix(writer: &mut BitWriter, bits: usize) {
    if bits == 0 {
        return;
    }
    writer
        .with_max_bits(
            bits,
            LayerType::Header,
            None,
            |w, _| {
                w.write(bits, (1 << bits) - 1);
                Ok(())
            },
            false,
        )
        .unwrap();
}

fn reader_trace(args: &mut std::str::SplitWhitespace<'_>) -> String {
    let bytes = unhex(args.next().unwrap());
    let mut reader = BitReader::new(&bytes);
    let mut result = String::new();
    for op in args {
        let value = match op.as_bytes()[0] {
            b'r' => reader.read_bits(op[1..].parse().unwrap()),
            b'p' => reader.peek_bits(op[1..].parse().unwrap()),
            b'c' => {
                reader.consume(op[1..].parse().unwrap());
                0
            }
            b's' => {
                reader.skip_bits(op[1..].parse().unwrap());
                0
            }
            b'f' => {
                reader.refill();
                0
            }
            b'a' => status_code(&reader.jump_to_byte_boundary()) as u64,
            b'b' => status_code(&reader.all_reads_within_bounds()) as u64,
            b'm' => {
                reader.mark_unhealthy();
                0
            }
            _ => panic!("unknown reader operation"),
        };
        write!(result, "{op}={value}@{};", reader.total_bits_consumed()).unwrap();
    }
    write!(result, "close={}", status_code(&reader.close())).unwrap();
    result
}

trait Dimension: Fields + Default {
    fn set(&mut self, x: usize, y: usize) -> Status;
    fn dimensions(&self) -> (usize, usize);
}

impl Dimension for SizeHeader {
    fn set(&mut self, x: usize, y: usize) -> Status {
        self.set(x, y)
    }
    fn dimensions(&self) -> (usize, usize) {
        (self.xsize(), self.ysize())
    }
}

impl Dimension for PreviewHeader {
    fn set(&mut self, x: usize, y: usize) -> Status {
        self.set(x, y)
    }
    fn dimensions(&self) -> (usize, usize) {
        (self.xsize(), self.ysize())
    }
}

fn dimension_header<T: Dimension>(args: &mut std::str::SplitWhitespace<'_>) -> String {
    let (x, y, offset) = (number(args), number(args), number(args));
    let mut header = T::default();
    if let Err(code) = header.set(x, y) {
        return format!("S {}", code as i32);
    }
    let (ext, total) = match bundle::can_encode(&mut header) {
        Ok(sizes) => sizes,
        Err(code) => return format!("C {}", code as i32),
    };
    let mut writer = BitWriter::new();
    prefix(&mut writer, offset);
    let written = bundle::write(&mut header, &mut writer, LayerType::Header, None);
    let bits = writer.bits_written();
    pad(&mut writer);
    let mut decoded = T::default();
    let mut reader = BitReader::new(writer.get_span());
    reader.skip_bits(offset);
    let read = bundle::read(&mut reader, &mut decoded);
    let (dx, dy) = decoded.dimensions();
    let consumed = reader.total_bits_consumed();
    let close = reader.close();
    format!(
        "{ext} {total} {} {bits} {} {} {dx} {dy} {consumed} {}",
        status_code(&written),
        hex(writer.get_span()),
        status_code(&read),
        status_code(&close)
    )
}

fn read_dimension<T: Dimension>(args: &mut std::str::SplitWhitespace<'_>) -> String {
    let bytes = unhex(args.next().unwrap());
    let offset = number(args);
    let mut reader = BitReader::new(&bytes);
    reader.skip_bits(offset);
    let mut header = T::default();
    let read = bundle::read(&mut reader, &mut header);
    let (x, y) = header.dimensions();
    let consumed = reader.total_bits_consumed();
    let close = reader.close();
    format!(
        "{} {x} {y} {consumed} {}",
        status_code(&read),
        status_code(&close)
    )
}

fn primitive(kind: &str, args: &mut std::str::SplitWhitespace<'_>) -> String {
    let mut raw = [0; 4];
    if kind == "u32" {
        for r in &mut raw {
            *r = number(args);
        }
    }
    let width: usize = if kind == "bits" { number(args) } else { 0 };
    let value: u64 = number(args);
    let offset: usize = number(args);
    let enc = U32Enc::new(
        U32Distr { d: raw[0] },
        U32Distr { d: raw[1] },
        U32Distr { d: raw[2] },
        U32Distr { d: raw[3] },
    );
    let fvalue = f32::from_bits(value as u32);
    let mut encoded = 0;
    let can = match kind {
        "bits" => bits_coder::can_encode(width, value as u32, &mut encoded),
        "u32" => u32_coder::can_encode(enc, value as u32, &mut encoded),
        "u64" => u64_coder::can_encode(value, &mut encoded),
        _ => f16_coder::can_encode(fvalue, &mut encoded),
    };
    let mut writer = BitWriter::new();
    let written = writer.with_max_bits(
        96,
        LayerType::Header,
        None,
        |w, _| {
            w.write(offset, (1 << offset) - 1);
            match kind {
                "bits" => bits_coder::write(width, value as u32, w),
                "u32" => u32_coder::write(enc, value as u32, w),
                "u64" => u64_coder::write(value, w),
                _ => f16_coder::write(fvalue, w),
            }
        },
        false,
    );
    let bits = writer.bits_written();
    pad(&mut writer);
    let mut result = format!(
        "{} {encoded} {} {bits} {}",
        status_code(&can),
        status_code(&written),
        hex(writer.get_span())
    );
    if written.is_err() {
        return result;
    }
    let mut reader = BitReader::new(writer.get_span());
    reader.skip_bits(offset);
    let mut read = Ok(());
    let decoded = match kind {
        "bits" => u64::from(bits_coder::read(width, &mut reader)),
        "u32" => u64::from(u32_coder::read(enc, &mut reader)),
        "u64" => u64_coder::read(&mut reader),
        _ => {
            let mut fdecoded = 123.0;
            read = f16_coder::read(&mut reader, &mut fdecoded);
            u64::from(fdecoded.to_bits())
        }
    };
    write!(
        result,
        " {} {decoded} {} {}",
        status_code(&read),
        reader.total_bits_consumed(),
        status_code(&reader.close())
    )
    .unwrap();
    result
}

fn read_half(args: &mut std::str::SplitWhitespace<'_>) -> String {
    let bits: u16 = number(args);
    let bytes = bits.to_le_bytes();
    let mut reader = BitReader::new(&bytes);
    let mut value = 123.0;
    let read = f16_coder::read(&mut reader, &mut value);
    format!(
        "{} {} {} {}",
        status_code(&read),
        value.to_bits(),
        reader.total_bits_consumed(),
        status_code(&reader.close())
    )
}

fn animation(args: &mut std::str::SplitWhitespace<'_>) -> String {
    let mut header = AnimationHeader {
        tps_numerator: number(args),
        tps_denominator: number(args),
        num_loops: number(args),
        have_timecodes: number::<u32>(args) != 0,
    };
    let offset = number(args);
    let (ext, total) = match bundle::can_encode(&mut header) {
        Ok(sizes) => sizes,
        Err(code) => return format!("C {}", code as i32),
    };
    let mut writer = BitWriter::new();
    prefix(&mut writer, offset);
    let written = bundle::write(&mut header, &mut writer, LayerType::Header, None);
    let bits = writer.bits_written();
    pad(&mut writer);
    let mut reader = BitReader::new(writer.get_span());
    reader.skip_bits(offset);
    let mut decoded = AnimationHeader::default();
    let read = bundle::read(&mut reader, &mut decoded);
    format!(
        "{ext} {total} {} {bits} {} {} {} {} {} {} {} {}",
        status_code(&written),
        hex(writer.get_span()),
        status_code(&read),
        decoded.tps_numerator,
        decoded.tps_denominator,
        decoded.num_loops,
        u32::from(decoded.have_timecodes),
        reader.total_bits_consumed(),
        status_code(&reader.close())
    )
}

fn nested(args: &mut std::str::SplitWhitespace<'_>) -> String {
    let (offset, width, value): (usize, usize, u64) = (number(args), number(args), number(args));
    let fail = number::<u32>(args) != 0;
    let histogram = number::<u32>(args) != 0;
    let mut aux = AuxOut::default();
    let mut writer = BitWriter::new();
    let mut inner: Status = Ok(());
    let outer = writer.with_max_bits(
        16,
        LayerType::Header,
        Some(&mut aux),
        |w, aux| {
            w.write(offset, (1 << offset) - 1);
            inner = w.with_max_bits(
                64,
                LayerType::Ac,
                aux,
                |w, _| {
                    w.write(width, value);
                    if fail {
                        Err(StatusCode::GenericError)
                    } else {
                        Ok(())
                    }
                },
                histogram,
            );
            inner?;
            w.write(3, 5);
            Ok(())
        },
        histogram,
    );
    let bits = writer.bits_written();
    pad(&mut writer);
    writer.shrink().unwrap();
    format!(
        "{} {} {bits} {} {} {} {} {} {}",
        status_code(&outer),
        status_code(&inner),
        aux.layer(LayerType::Header).total_bits,
        aux.layer(LayerType::Header).histogram_bits,
        aux.layer(LayerType::Ac).total_bits,
        aux.layer(LayerType::Ac).histogram_bits,
        aux.total_bits(),
        hex(writer.get_span())
    )
}

trait BundleObservation: Fields + Default {
    fn observation(&self) -> String;
}

impl BundleObservation for bundles::OldBundle {
    fn observation(&self) -> String {
        format!(
            "{} {} {} {} - - -",
            self.old_small,
            self.old_f.to_bits(),
            self.old_large,
            self.extensions
        )
    }
}

impl BundleObservation for bundles::NewBundle {
    fn observation(&self) -> String {
        format!(
            "{} {} {} {} {} {} {}",
            self.old_small,
            self.old_f.to_bits(),
            self.old_large,
            self.extensions,
            self.new_small,
            self.new_f.to_bits(),
            self.new_large
        )
    }
}

fn read_bundle<T: BundleObservation>(bytes: &[u8], offset: usize) -> String {
    let mut decoded = T::default();
    let mut reader = BitReader::new(bytes);
    reader.skip_bits(offset);
    let read = bundle::read(&mut reader, &mut decoded);
    let consumed = reader.total_bits_consumed();
    let sentinel = reader.read_bits(20);
    let close = reader.close();
    let mut checked = T::default();
    let mut probe = BitReader::new(bytes);
    probe.skip_bits(offset);
    let can_read = bundle::can_read(&mut probe, &mut checked);
    format!(
        " {} {} {consumed} {sentinel} {} {} {} {}",
        status_code(&read),
        decoded.observation(),
        status_code(&close),
        u32::from(can_read),
        probe.total_bits_consumed(),
        status_code(&probe.close())
    )
}

fn bundle_case(args: &mut std::str::SplitWhitespace<'_>) -> String {
    let mut fields = bundles::NewBundle {
        extensions: number(args),
        old_small: number(args),
        old_f: f32::from_bits(number(args)),
        old_large: number(args),
        new_small: number(args),
        new_f: f32::from_bits(number(args)),
        new_large: number(args),
    };
    let decode_new = number::<u32>(args) != 0;
    let offset = number(args);
    let limit = number::<usize>(args);
    let (ext, total) = match bundle::can_encode(&mut fields) {
        Ok(sizes) => sizes,
        Err(code) => return format!("C {}", code as i32),
    };
    let mut writer = BitWriter::new();
    prefix(&mut writer, offset);
    let written = bundle::write(&mut fields, &mut writer, LayerType::Header, None);
    let bits = writer.bits_written();
    writer
        .with_max_bits(
            32,
            LayerType::Header,
            None,
            |w, _| {
                w.write(20, 0xA55A);
                w.zero_pad_to_byte();
                Ok(())
            },
            false,
        )
        .unwrap();
    let mut result = format!(
        "{ext} {total} {} {bits} {}",
        status_code(&written),
        hex(writer.get_span())
    );
    let bytes = &writer.get_span()[..limit.min(writer.get_span().len())];
    result.push_str(&if decode_new {
        read_bundle::<bundles::NewBundle>(bytes, offset)
    } else {
        read_bundle::<bundles::OldBundle>(bytes, offset)
    });
    result
}

fn default_case(args: &mut std::str::SplitWhitespace<'_>) -> String {
    let mut fields = bundles::DefaultedBundle {
        value: number(args),
        ..Default::default()
    };
    let (x, y, offset, limit): (usize, usize, usize, usize) =
        (number(args), number(args), number(args), number(args));
    if (x != 0 || y != 0) && fields.size.set(x, y).is_err() {
        return "S 1".to_owned();
    }
    let (ext, total) = match bundle::can_encode(&mut fields) {
        Ok(sizes) => sizes,
        Err(code) => return format!("C {}", code as i32),
    };
    let mut writer = BitWriter::new();
    prefix(&mut writer, offset);
    let written = bundle::write(&mut fields, &mut writer, LayerType::Header, None);
    let bits = writer.bits_written();
    pad(&mut writer);
    let bytes = writer.get_span();
    let mut decoded = bundles::DefaultedBundle::default();
    let mut reader = BitReader::new(&bytes[..limit.min(bytes.len())]);
    reader.skip_bits(offset);
    let read = bundle::read(&mut reader, &mut decoded);
    format!(
        "{ext} {total} {} {bits} {} {} {} {} {} {} {} {} {}",
        status_code(&written),
        hex(bytes),
        status_code(&read),
        u32::from(fields.all_default),
        u32::from(decoded.all_default),
        decoded.value,
        decoded.size.xsize(),
        decoded.size.ysize(),
        reader.total_bits_consumed(),
        status_code(&reader.close())
    )
}

fn append_case(args: &mut std::str::SplitWhitespace<'_>) -> String {
    let (offset, width, value): (usize, usize, u64) = (number(args), number(args), number(args));
    let suffix = unhex(args.next().unwrap());
    let mut writer = BitWriter::new();
    let mut other = BitWriter::new();
    prefix(&mut writer, offset);
    other
        .with_max_bits(
            64,
            LayerType::Header,
            None,
            |w, _| {
                w.write(width, value);
                Ok(())
            },
            false,
        )
        .unwrap();
    let unaligned = writer.append_unaligned(&other);
    pad(&mut writer);
    let aligned = writer.append_byte_aligned(&suffix);
    let mut parts = Vec::new();
    for n in [0, 1, 2] {
        let mut part = BitWriter::new();
        part.with_max_bits(
            24,
            LayerType::Header,
            None,
            |w, _| {
                for i in 0..n {
                    w.write(8, 0xEF - i);
                }
                Ok(())
            },
            false,
        )
        .unwrap();
        parts.push(part);
    }
    let group = writer.append_byte_aligned_writers(&parts.iter().collect::<Vec<_>>());
    writer
        .with_max_bits(
            16,
            LayerType::Header,
            None,
            |w, _| {
                w.write(13, 0x1ABC);
                w.zero_pad_to_byte();
                Ok(())
            },
            false,
        )
        .unwrap();
    writer.shrink().unwrap();
    format!(
        "{} {} {} {} {}",
        status_code(&unaligned),
        status_code(&aligned),
        status_code(&group),
        writer.bits_written(),
        hex(writer.get_span())
    )
}

fn observe(request: &str) -> String {
    let mut args = request.split_whitespace();
    match args.next().unwrap() {
        "reader" => reader_trace(&mut args),
        "size" => dimension_header::<SizeHeader>(&mut args),
        "preview" => dimension_header::<PreviewHeader>(&mut args),
        "read-size" => read_dimension::<SizeHeader>(&mut args),
        "read-preview" => read_dimension::<PreviewHeader>(&mut args),
        "f16-read" => read_half(&mut args),
        "animation" => animation(&mut args),
        "nested" => nested(&mut args),
        "bundle" => bundle_case(&mut args),
        "default" => default_case(&mut args),
        "append" => append_case(&mut args),
        kind if matches!(kind, "bits" | "u32" | "u64" | "f32") => primitive(kind, &mut args),
        kind if kind.starts_with("huffman") => huffman::observe(kind, &mut args),
        kind if ac_group_symbols::handles(kind) => ac_group_symbols::observe(kind, &mut args),
        kind if ans::handles(kind) => ans::observe(kind, &mut args),
        kind if cluster::handles(kind) => cluster::observe(kind, &mut args),
        kind if lz77::handles(kind) => lz77::observe(kind, &mut args),
        kind if enc_entropy::handles(kind) => enc_entropy::observe(kind, &mut args),
        kind if cms::handles(kind) => cms::observe(kind, &mut args),
        kind if metadata::handles(kind) => metadata::observe(kind, &mut args),
        kind if frame::handles(kind) => frame::observe(kind, &mut args),
        kind if enc_frame::handles(kind) => enc_frame::observe(kind, &mut args),
        kind if quant_dc::handles(kind) => quant_dc::observe(kind, &mut args),
        kind if quant_ac::handles(kind) => quant_ac::observe(kind, &mut args),
        kind if quant_storage::handles(kind) => quant_storage::observe(kind, &mut args),
        kind if jpeg_reconstruction::handles(kind) => jpeg_reconstruction::observe(kind, &mut args),
        kind if jpeg_writer::handles(kind) => jpeg_writer::observe(kind, &mut args),
        kind if quantizer::handles(kind) => quantizer::observe(kind, &mut args),
        kind if icc_reader::handles(kind) => icc_reader::observe(kind, &mut args),
        kind if jpeg_metadata::handles(kind) => jpeg_metadata::observe(kind, &mut args),
        kind if decode_to_jpeg::handles(kind) => decode_to_jpeg::observe(kind, &mut args),
        kind if skcms_parser::handles(kind) => skcms_parser::observe(kind, &mut args),
        kind if to_linear::handles(kind) => to_linear::observe(kind, &mut args),
        kind if from_linear::handles(kind) => from_linear::observe(kind, &mut args),
        kind if aux_stats::handles(kind) => aux_stats::observe(kind, &mut args),
        kind if frame_output::handles(kind) => frame_output::observe(kind, &mut args),
        kind if external_image::handles(kind) => external_image::observe(kind, &mut args),
        kind if frame_buffers::handles(kind) => frame_buffers::observe(kind, &mut args),
        kind if frame_sequences::handles(kind) => frame_sequences::observe(kind, &mut args),
        kind if frame_decoder::handles(kind) => frame_decoder::observe(kind, &mut args),
        kind if retained_frame_owners::handles(kind) => {
            retained_frame_owners::observe(kind, &mut args)
        }
        kind if shared_primitives::handles(kind) => shared_primitives::observe(kind, &mut args),
        kind if modular_frame_decoder::handles(kind) => {
            modular_frame_decoder::observe(kind, &mut args)
        }
        kind if render_pipeline::handles(kind) => render_pipeline::observe(kind, &mut args),
        kind if modular_groups::handles(kind) => modular_groups::observe(kind, &mut args),
        kind if dct::handles(kind) => dct::observe(kind, &mut args),
        kind if encoder_transforms::handles(kind) => encoder_transforms::observe(kind, &mut args),
        kind if encoder_heuristics::handles(kind) => encoder_heuristics::observe(kind, &mut args),
        kind if encoder_coefficients::handles(kind) => {
            encoder_coefficients::observe(kind, &mut args)
        }
        kind if encoder_ar::handles(kind) => encoder_ar::observe(kind, &mut args),
        kind if block_context::handles(kind) => block_context::observe(kind, &mut args),
        kind if epf::handles(kind) => epf::observe(kind, &mut args),
        kind if splines::handles(kind) => splines::observe(kind, &mut args),
        kind if blending_stage::handles(kind) => blending_stage::observe(kind, &mut args),
        kind if output_stage::handles(kind) => output_stage::observe(kind, &mut args),
        kind if chroma_stages::handles(kind) => chroma_stages::observe(kind, &mut args),
        kind if color_output::handles(kind) => color_output::observe(kind, &mut args),
        kind if decoder_input::handles(kind) => decoder_input::observe(kind, &mut args),
        kind if decoder_api::handles(kind) => decoder_api::observe(kind, &mut args),
        kind if decoder_public::handles(kind) => decoder_public::observe(kind, &mut args),
        kind if encoder_public::handles(kind) => encoder_public::observe(kind, &mut args),
        kind if skcms_transform::handles(kind) => skcms_transform::observe(kind, &mut args),
        kind if default_cms::handles(kind) => default_cms::observe(kind, &mut args),
        kind if icc_codec::handles(kind) => icc_codec::observe(kind, &mut args),
        kind if gain_map::handles(kind) => gain_map::observe(kind, &mut args),
        kind if decoder_geometry::handles(kind) => decoder_geometry::observe(kind, &mut args),
        kind if skcms_matrix::handles(kind) => skcms_matrix::observe(kind, &mut args),
        kind if skcms_transfer::handles(kind) => skcms_transfer::observe(kind, &mut args),
        kind if extra_channels::handles(kind) => extra_channels::observe(kind, &mut args),
        kind if spot_color::handles(kind) => spot_color::observe(kind, &mut args),
        kind if chroma_image::handles(kind) => chroma_image::observe(kind, &mut args),
        kind if patches::handles(kind) => patches::observe(kind, &mut args),
        kind if noise_render::handles(kind) => noise_render::observe(kind, &mut args),
        kind if gaborish_stage::handles(kind) => gaborish_stage::observe(kind, &mut args),
        kind if upsampling::handles(kind) => upsampling::observe(kind, &mut args),
        kind if output_encoding::handles(kind) => output_encoding::observe(kind, &mut args),
        kind if decoder_state::handles(kind) => decoder_state::observe(kind, &mut args),
        kind if cms_stage::handles(kind) => cms_stage::observe(kind, &mut args),
        kind if xyb_stage::handles(kind) => xyb_stage::observe(kind, &mut args),
        kind if tone_mapping::handles(kind) => tone_mapping::observe(kind, &mut args),
        kind if decode_frame::handles(kind) => decode_frame::observe(kind, &mut args),
        kind if uint_output::handles(kind) => uint_output::observe(kind, &mut args),
        kind if float_output::handles(kind) => float_output::observe(kind, &mut args),
        kind if vardct_dc::handles(kind) => vardct_dc::observe(kind, &mut args),
        kind if group_schedule::handles(kind) => group_schedule::observe(kind, &mut args),
        kind if group_render::handles(kind) => group_render::observe(kind, &mut args),
        kind if dequant::handles(kind) => dequant::observe(kind, &mut args),
        kind if modular_image::handles(kind) => modular_image::observe(kind, &mut args),
        kind if vardct_image::handles(kind) => vardct_image::observe(kind, &mut args),
        kind if whole_image::handles(kind) => whole_image::observe(kind, &mut args),
        kind if sample_conversion::handles(kind) => sample_conversion::observe(kind, &mut args),
        kind if modular_frame::handles(kind) => modular_frame::observe(kind, &mut args),
        kind if modular_frame_state::handles(kind) => modular_frame_state::observe(kind, &mut args),
        kind if toc::handles(kind) => toc::observe(kind, &mut args),
        kind if coeff_orders::handles(kind) => coeff_orders::observe(kind, &mut args),
        kind if image::handles(kind) => image::observe(kind, &mut args),
        kind if rct::handles(kind) => rct::observe(kind, &mut args),
        kind if predict::handles(kind) => predict::observe(kind, &mut args),
        kind if ma::handles(kind) => ma::observe(kind, &mut args),
        kind if transforms::handles(kind) => transforms::observe(kind, &mut args),
        kind if modular_decode::handles(kind) => modular_decode::observe(kind, &mut args),
        kind if learn::handles(kind) => learn::observe(kind, &mut args),
        kind => entropy::observe(kind, &mut args),
    }
}

/// The original oracle executable.
fn oracle_path() -> PathBuf {
    std::env::var_os("JXL_CPP_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/oracle/jxl_oracle")
        })
}

/// The second scalar reference of decision D8 / working rule O1: the same
/// original sources and Highway scalar configuration at upstream's normal
/// optimization level, without the pinned build's per-TU numeric pins
/// (`tools/check.py` builds it as `target/oracle-o3/jxl_oracle`).
fn reference_variant_path() -> Option<PathBuf> {
    if strict_parity() {
        return None;
    }
    let path = std::env::var_os("JXL_CPP_ORACLE_O3")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/oracle-o3/jxl_oracle")
        });
    assert!(
        path.is_file(),
        "second scalar reference missing: run python3 tools/check.py, or set \
         JXL_PARITY_STRICT=1 for the strict word-exact diagnosis mode; expected {}",
        path.display()
    );
    Some(path)
}

/// `JXL_PARITY_STRICT=1` restores the former gate for diagnosis: every
/// observation must equal the pinned reference's text exactly, NaN payloads
/// included, and the second reference is not consulted.
fn strict_parity() -> bool {
    std::env::var_os("JXL_PARITY_STRICT").is_some_and(|value| value == "1")
}

/// The second reference's line per request, recorded by
/// `original_observations` for `parity_eq`.
static REFERENCE_VARIANT: std::sync::LazyLock<
    std::sync::Mutex<std::collections::HashMap<String, String>>,
> = std::sync::LazyLock::new(Default::default);

fn original_observations(requests: &[String]) -> Vec<String> {
    let variant = reference_variant_path();
    // The two references are separate processes: they run concurrently.
    let (pinned, other) = std::thread::scope(|scope| {
        let other = variant
            .as_ref()
            .map(|variant| scope.spawn(|| program_observations(variant, requests)));
        let pinned = program_observations(&oracle_path(), requests);
        (
            pinned,
            other.map(|thread| thread.join().expect("the second scalar reference")),
        )
    });
    if let Some(other) = other {
        // Per family: reference words, words O1 excludes (requests with NaN or
        // infinity inputs), exceptional requests whose references differ in
        // token count, and words in which the references disagree on a request
        // with only finite inputs (never excluded; such words are observations
        // that differ between runs of one build, for example unwritten memory).
        let mut statistics = std::collections::BTreeMap::<&str, [usize; 4]>::new();
        for ((request, a), b) in requests.iter().zip(&pinned).zip(&other) {
            let entry = statistics.entry(family(request)).or_default();
            entry[0] += a.split_whitespace().count();
            let disagreeing = disagreeing_words(a, b);
            if exceptional_request(request) {
                match disagreeing {
                    Some(n) => entry[1] += n,
                    None => entry[2] += 1,
                }
            } else {
                entry[3] += disagreeing.unwrap_or(1);
            }
        }
        let mut recorded = REFERENCE_VARIANT
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        for (request, b) in requests.iter().zip(other) {
            recorded.insert(request.clone(), b);
        }
        drop(recorded);
        log_parity(
            statistics
                .iter()
                .map(|(family, [words, masked, unaligned, finite])| {
                    format!(
                        "mask {family} words={words} excluded={masked} unaligned={unaligned} \
                     finite_request_disagreements={finite}"
                    )
                }),
        );
    }
    pinned
}

/// Words in which two reference lines disagree after NaN equalization, or
/// `None` when their token counts differ.
fn disagreeing_words(a: &str, b: &str) -> Option<usize> {
    let a: Vec<_> = a.split_whitespace().collect();
    let b: Vec<_> = b.split_whitespace().collect();
    (a.len() == b.len()).then(|| a.iter().zip(&b).filter(|(x, y)| !token_eq(x, y)).count())
}

/// The request family: the first token of the protocol line.
fn family(request: &str) -> &str {
    request.split_whitespace().next().unwrap_or("")
}

/// A protocol token that is a floating-point word encoding a NaN: a 32-bit
/// word (it parses as `u32`) encoding a binary32 NaN, or a 64-bit word (it
/// parses as `u64` but not as `u32`) encoding a binary64 NaN. Every binary64
/// NaN has a nonzero upper half, so no binary64 NaN is read as a 32-bit word.
fn nan_word(token: &str) -> bool {
    match token.parse::<u32>() {
        Ok(bits) => f32::from_bits(bits).is_nan(),
        Err(_) => token
            .parse::<u64>()
            .is_ok_and(|bits| f64::from_bits(bits).is_nan()),
    }
}

/// Whether a request carries a NaN or an infinity among its 32-bit word
/// arguments (the exceptional inputs of working rule O1).
fn exceptional_request(request: &str) -> bool {
    request.split_whitespace().skip(1).any(|token| {
        token
            .parse::<u32>()
            .is_ok_and(|bits| !f32::from_bits(bits).is_finite())
    })
}

/// Tokens equal under D8: identical, or differing only in NaN words
/// (`nan_payload_words`).
fn token_eq(a: &str, b: &str) -> bool {
    a == b || nan_payload_words(a, b).is_some()
}

/// For two tokens that are equal under D8, the number of words in which they
/// differ, all of them NaN on both sides, and how many of those are 64-bit
/// words; `None` if the tokens differ in anything else. A token is one word
/// or a comma-separated list of words: some protocols print the words of one
/// object as a list (`qdc-chain` prints each channel as `dc,inv`). A list is
/// compared word by word and both lists must have the same length, so a NaN
/// against a number, two different numbers and a missing word still differ.
fn nan_payload_words(a: &str, b: &str) -> Option<(usize, usize)> {
    if a.split(',').count() != b.split(',').count() {
        return None;
    }
    let (mut payloads, mut payloads64) = (0, 0);
    for (x, y) in a.split(',').zip(b.split(',')) {
        if x == y {
            continue;
        }
        if !(nan_word(x) && nan_word(y)) {
            return None;
        }
        payloads += 1;
        payloads64 += usize::from(x.parse::<u32>().is_err());
    }
    Some((payloads, payloads64))
}

/// Per token of `pinned`, whether working rule O1 excludes it: the request
/// carries a NaN or infinity word and the two scalar references disagree
/// there after NaN equalization. `None` (nothing excluded) for a request with
/// only finite inputs, or when the references disagree on the token count.
fn reference_mask(request: &str, pinned: &str, other: &str) -> Option<Vec<bool>> {
    if !exceptional_request(request) {
        return None;
    }
    let a: Vec<_> = pinned.split_whitespace().collect();
    let b: Vec<_> = other.split_whitespace().collect();
    (a.len() == b.len()).then(|| a.iter().zip(&b).map(|(x, y)| !token_eq(x, y)).collect())
}

/// Decision D8 with rule O1 (confirmed by the owner on 2026-11-15, ADR-0041):
/// does the port's observation `rust` match the pinned scalar reference's
/// `cpp` for `request`?
///
/// Contract: both lines must have the same whitespace-separated tokens, and
/// every token must be identical, with exactly two exceptions. (1) Two tokens
/// that are both 32-bit words encoding a binary32 NaN, or both 64-bit words
/// encoding a binary64 NaN, are equal, whatever their sign and payload
/// (ADR-0041 section 3; `nan_word`); in a token that is a comma-separated
/// list of words, this holds word by word (`nan_payload_words`).
/// (2) If `request` carries a NaN or infinity word,
/// a token position is not compared where the second scalar reference of the
/// original (same sources at upstream's normal optimization level) disagrees
/// with the pinned one after (1). Finite values, infinities and signed zeros
/// therefore stay bit-exact, and so does every non-word token; requests with
/// only finite inputs never exclude a position (asserted below).
/// `JXL_PARITY_STRICT=1` restores exact text equality.
fn parity_eq(request: &str, rust: &str, cpp: &str) -> bool {
    if rust == cpp {
        return true;
    }
    if strict_parity() {
        return false;
    }
    let a: Vec<_> = rust.split_whitespace().collect();
    let b: Vec<_> = cpp.split_whitespace().collect();
    if a.len() != b.len() {
        return false;
    }
    let other = REFERENCE_VARIANT
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .get(request)
        .cloned();
    let mask = other
        .as_deref()
        .and_then(|other| reference_mask(request, cpp, other));
    let mut payloads = 0;
    let mut payloads64 = 0;
    let mut excluded = 0;
    for (index, (x, y)) in a.iter().zip(&b).enumerate() {
        if x == y {
            continue;
        }
        if let Some((words, words64)) = nan_payload_words(x, y) {
            payloads += words;
            payloads64 += words64;
        } else if mask.as_ref().is_some_and(|m| m[index]) {
            excluded += 1;
        } else {
            return false;
        }
    }
    // The O1 mask never excludes a word of a request with only finite inputs.
    assert!(
        excluded == 0 || exceptional_request(request),
        "O1 excluded a word of a request without NaN or infinity inputs: {request}"
    );
    log_parity(std::iter::once(format!(
        "port {} nan_payload_words={payloads} binary64={payloads64} excluded_differing_words={excluded}",
        family(request)
    )));
    true
}

/// Asserts `parity_eq` with the usual diagnostics.
#[track_caller]
fn assert_parity(request: &str, rust: &str, cpp: &str) {
    assert!(
        parity_eq(request, rust, cpp),
        "request: {request}\n  left (Rust): {rust}\n right (C++): {cpp}"
    );
}

/// D8 on the comparator's own words (ADR-0041 section 3, Validation: the
/// comparison code is tested with such words). Two NaNs of the same width are
/// equal whatever their sign, quiet bit and payload; a NaN against a number,
/// two different numbers, and an infinity against a NaN still differ.
#[test]
fn comparator_equalizes_binary32_and_binary64_nan_words_only() {
    let word32 = |bits: u32| bits.to_string();
    let word64 = |bits: u64| bits.to_string();
    for (a, b) in [
        (word32(0x7fc0_0000), word32(0xffc1_2345)),
        (word32(0x7f80_0001), word32(0x7fff_ffff)),
        (word64(0x7ff8_fc00_0000_0000), word64(0x7ff8_d400_0000_0000)),
        (word64(0x7ff0_0000_0000_0001), word64(0xfff8_0000_0000_0000)),
    ] {
        assert!(nan_word(&a) && nan_word(&b) && token_eq(&a, &b), "{a} {b}");
    }
    for (a, b) in [
        (word32(0x7fc0_0000), word32(0x7f80_0000)),
        (word32(0x3f80_0000), word32(0x3f80_0001)),
        (word64(0x7ff8_0000_0000_0000), word64(0x7ff0_0000_0000_0000)),
        (word64(0x7ff8_0000_0000_0000), word64(0x3ff0_0000_0000_0000)),
        (word64(0x8000_0000_0000_0000), word64(0)),
        (word64(0x3ff0_0000_0000_0000), word64(0x3ff0_0000_0000_0001)),
    ] {
        assert!(!token_eq(&a, &b), "{a} {b}");
    }
    // 2^32 is the smallest token read as a 64-bit word: a positive binary64
    // subnormal, not a NaN, while u32::MAX is a binary32 NaN.
    assert!(nan_word(&word32(u32::MAX)));
    assert!(!nan_word(&word64(1 << 32)));
    assert!(!nan_word("-1") && !nan_word("18446744073709551616") && !nan_word("nan"));
    // A list of words is compared word by word. The first pair is the one the
    // hosted x86-64 gate reported on 2026-11-17 (`qdc-chain`, a NaN scale):
    // both DC words NaN on both sides, with the payload of the other operand.
    for (a, b) in [
        ("2143363909,2143363909", "2145530966,2145530966"),
        ("964689920,2143363909", "964689920,2145530966"),
        ("17,0,2143363909,0,0", "17,0,4290847573,0,0"),
    ] {
        assert!(token_eq(a, b), "{a} {b}");
    }
    for (a, b) in [
        // A NaN against a number, and against an infinity.
        ("2143363909,2143363909", "2145530966,1166016512"),
        ("2143363909,2143363909", "2139095040,2145530966"),
        // A number that differs beside a NaN pair.
        ("964689920,2143363909", "964689921,2145530966"),
        // Lists of different lengths, and a list against a word.
        ("2143363909,2143363909", "2145530966"),
        ("2143363909,2143363909", "2145530966,2145530966,2145530966"),
        ("2143363909,", "2145530966"),
        // Small integers never become equal.
        ("17,0,0,0,0", "18,0,0,0,0"),
    ] {
        assert!(!token_eq(a, b), "{a} {b}");
    }
    assert_eq!(
        nan_payload_words("2143363909,2143363909", "2145530966,2145530966"),
        Some((2, 0))
    );
    assert_eq!(
        nan_payload_words("5,9221120237041090560", "5,9221120237041090561"),
        Some((1, 1))
    );
    if !strict_parity() {
        let request = "comparator-self-test 0";
        assert!(parity_eq(
            request,
            &format!("{} 5", word64(0x7ff8_fc00_0000_0000)),
            &format!("{} 5", word64(0x7ff8_d400_0000_0000)),
        ));
        assert!(!parity_eq(
            request,
            &format!("{} 5", word64(0x7ff8_fc00_0000_0000)),
            &format!("{} 5", word64(0x3ff0_0000_0000_0000)),
        ));
    }
}

/// Appends lines to `JXL_PARITY_LOG`, when set, for the per-family statistics.
fn log_parity(lines: impl Iterator<Item = String>) {
    let Some(path) = std::env::var_os("JXL_PARITY_LOG") else {
        return;
    };
    let text: String = lines.map(|line| line + "\n").collect();
    if text.is_empty() {
        return;
    }
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .expect("open JXL_PARITY_LOG");
    file.write_all(text.as_bytes())
        .expect("write JXL_PARITY_LOG");
}

/// One response line per request line from an oracle-tier program.
fn program_observations(program: &std::path::Path, requests: &[String]) -> Vec<String> {
    assert!(
        program.is_file(),
        "C++ oracle missing: run python3 tools/check.py; expected {}",
        program.display()
    );
    // Scalar-reference child (port ADR 0004, "Which path a test runs"):
    // `jxl_abi_rust` links the Rust port built with `cpp-oracle`, which
    // reads this variable; the C++ programs ignore it.
    let child = Command::new(program)
        .env("JXL_DECODER_TARGET", "scalar")
        .env("JXL_ENCODER_TARGET", "scalar")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("start C++ oracle");
    let mut child = child;
    let mut input = child.stdin.take().unwrap();
    let mut lines = requests.join("\n");
    lines.push('\n');
    // Drain stdout while feeding stdin so large corpora cannot deadlock on
    // pipe capacity. The oracle is a separate process, not a runtime fallback.
    let feed = std::thread::spawn(move || input.write_all(lines.as_bytes()));
    let output = child.wait_with_output().expect("wait for C++ oracle");
    let fed = feed.join().expect("join oracle input writer");
    assert!(
        output.status.success(),
        "oracle failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    fed.expect("write all oracle requests");
    let text = String::from_utf8(output.stdout).expect("UTF-8 oracle protocol");
    let observations: Vec<_> = text.lines().map(str::to_owned).collect();
    assert_eq!(observations.len(), requests.len(), "oracle response count");
    observations
}

fn compare(requests: Vec<String>) {
    let observations = original_observations(&requests);
    for (request, cpp) in requests.iter().zip(observations) {
        assert_parity(request, &observe(request), &cpp);
    }
    println!("{} C++/Rust differential cases matched", requests.len());
}

#[test]
fn reader_refills_zero_extension_and_checkpoints() {
    jxl::jxl::hwy::select_scalar_decoder_for_test();
    let mut cases = Vec::new();
    let mut seed = 42;
    for len in 0..40 {
        let bytes: Vec<_> = (0..len).map(|_| next(&mut seed) as u8).collect();
        let bytes = hex(&bytes);
        for offset in 0..8 {
            for width in 0..=56 {
                cases.push(format!("reader {bytes} r{offset} r{width} f p56 c0 r0 b"));
            }
            for skip in [0, 1, 7, 8, 55, 56, 57, 63, 64, 127, 128, 4096, usize::MAX] {
                cases.push(format!(
                    "reader {bytes} r{offset} s{skip} r7 p16 a b m r3 b"
                ));
            }
        }
    }
    cases.push("reader ff r9".into());
    cases.push("reader ff r9 b".into());
    cases.push("reader ff r9 b r1".into());
    cases.push("reader 81 r1 a".into());
    compare(cases);
}

#[test]
fn all_binary16_patterns_match_exact_float_bits_and_status() {
    jxl::jxl::hwy::select_scalar_decoder_for_test();
    compare(
        (0..=u16::MAX)
            .map(|bits| format!("f16-read {bits}"))
            .collect(),
    );
}

#[test]
fn binary16_writing_preserves_truncation_signed_zero_and_rejection() {
    jxl::jxl::hwy::select_scalar_decoder_for_test();
    let mut cases = Vec::new();
    for bits in 0..=u16::MAX {
        let bytes = bits.to_le_bytes();
        let mut reader = BitReader::new(&bytes);
        let mut value = 0.0;
        let read = f16_coder::read(&mut reader, &mut value);
        reader.close().unwrap();
        if read.is_ok() {
            cases.push(format!("f32 {} {}", value.to_bits(), bits % 8));
        }
    }
    let mut seed = 73;
    for _ in 0..8192 {
        let bits = next(&mut seed) as u32;
        cases.push(format!("f32 {bits} {}", bits % 8));
    }
    for value in [
        0.0f32,
        -0.0,
        65504.0,
        65504.01,
        65505.0,
        -65505.0,
        f32::NAN,
        f32::INFINITY,
        f32::NEG_INFINITY,
        f32::MIN_POSITIVE,
        f32::from_bits(1),
    ] {
        for offset in 0..8 {
            cases.push(format!("f32 {} {offset}", value.to_bits()));
        }
    }
    compare(cases);
}

#[test]
fn integer_coders_match_boundaries_selectors_and_unaligned_streams() {
    jxl::jxl::hwy::select_scalar_decoder_for_test();
    let mut cases = Vec::new();
    for width in 0..=32 {
        let limit = (1u64 << width) - 1;
        for value in [
            0,
            1,
            limit / 2,
            limit,
            (limit + 1).min(u32::MAX as u64),
            u32::MAX as u64,
        ] {
            for offset in 0..8 {
                cases.push(format!("bits {width} {value} {offset}"));
            }
        }
    }
    let distributions = [
        [val(0), bits(4), val(0x7FFF_FFFF), bits(32)],
        [
            val(0),
            bits_offset(1, 1),
            bits_offset(2, 3),
            bits_offset(8, 8),
        ],
        [bits(32), bits(32), val(3), val(3)],
        [val(1), val(1), val(1), val(1)],
        [bits_offset(30, 1); 4],
        [bits_offset(32, 0x03FF_FFFF); 4],
    ];
    let mut seed = 90210;
    for distr in distributions {
        let enc = format!(
            "{} {} {} {}",
            distr[0].d, distr[1].d, distr[2].d, distr[3].d
        );
        let mut values = vec![
            0,
            1,
            2,
            3,
            7,
            8,
            15,
            16,
            255,
            256,
            0x03FF_FFFE,
            0x03FF_FFFF,
            0x0400_0000,
            0x7FFF_FFFF,
            0x8000_0000,
            u32::MAX,
        ];
        for _ in 0..1024 {
            values.push(next(&mut seed) as u32);
        }
        for (i, value) in values.into_iter().enumerate() {
            cases.push(format!("u32 {enc} {value} {}", i % 8));
        }
    }
    for value in 0..=4096 {
        cases.push(format!("u64 {value} {}", value % 8));
    }
    for power in 0..64 {
        let value = 1u64 << power;
        for value in [value - 1, value, value.saturating_add(1)] {
            for offset in 0..8 {
                cases.push(format!("u64 {value} {offset}"));
            }
        }
    }
    for i in 0..2048 {
        cases.push(format!("u64 {} {}", next(&mut seed), i % 8));
    }
    cases.push(format!("u64 {} 7", u64::MAX));
    compare(cases);
}

#[test]
fn dimension_headers_match_field_order_aspect_ratios_and_limits() {
    jxl::jxl::hwy::select_scalar_decoder_for_test();
    let mut cases = Vec::new();
    let values = [
        0,
        1,
        7,
        8,
        9,
        16,
        31,
        32,
        127,
        128,
        255,
        256,
        257,
        511,
        512,
        513,
        8192,
        8193,
        262144,
        262145,
        1 << 30,
        (1 << 30) + 1,
        u32::MAX as usize,
    ];
    for x in values {
        for y in values {
            for offset in 0..8 {
                cases.push(format!("size {x} {y} {offset}"));
            }
        }
    }
    let mut seed = 98;
    for i in 0..4096 {
        let x = next(&mut seed) % (1 << 30) + 1;
        let y = next(&mut seed) % (1 << 30) + 1;
        cases.push(format!("size {x} {y} {}", i % 8));
    }
    for i in 1..4360 {
        cases.push(format!("preview {i} {i} {}", i % 8));
    }
    for x in [
        0, 1, 7, 8, 16, 32, 127, 128, 256, 257, 4352, 4359, 4360, 5440,
    ] {
        for y in [0, 1, 8, 9, 16, 128, 256, 4352, 4360, 5440] {
            for offset in 0..8 {
                cases.push(format!("preview {x} {y} {offset}"));
            }
        }
    }
    #[cfg(target_pointer_width = "64")]
    {
        cases.push(format!("size {} 8 0", u32::MAX as u64 + 1));
        cases.push(format!("preview {} 8 0", u32::MAX as u64 + 1));
    }
    compare(cases);
}

#[test]
fn truncated_and_arbitrary_dimension_headers_preserve_partial_state() {
    jxl::jxl::hwy::select_scalar_decoder_for_test();
    let mut cases = Vec::new();
    let mut seed = 55537;
    for len in 0..12 {
        for _ in 0..64 {
            let bytes: Vec<_> = (0..len).map(|_| next(&mut seed) as u8).collect();
            for offset in 0..8 {
                cases.push(format!("read-size {} {offset}", hex(&bytes)));
                cases.push(format!("read-preview {} {offset}", hex(&bytes)));
            }
        }
    }
    // Every byte truncation of representative real serialized headers.
    for (x, y) in [(8, 8), (1920, 1080), (12345, 67890), (1 << 30, 1 << 30)] {
        let mut header = SizeHeader::default();
        header.set(x, y).unwrap();
        let mut writer = BitWriter::new();
        bundle::write(&mut header, &mut writer, LayerType::Header, None).unwrap();
        pad(&mut writer);
        for len in 0..=writer.get_span().len() {
            cases.push(format!("read-size {} 0", hex(&writer.get_span()[..len])));
        }
    }
    compare(cases);
}

#[test]
fn animation_headers_preserve_rational_ticks_and_loop_counts() {
    jxl::jxl::hwy::select_scalar_decoder_for_test();
    let mut cases = Vec::new();
    for num in [
        0,
        1,
        100,
        1000,
        1024,
        1025,
        30000,
        1 << 30,
        (1 << 30) + 1,
        u32::MAX,
    ] {
        for den in [0, 1, 256, 1001, 1024, 1025, u32::MAX] {
            for loops in [0, 7, 8, 65535, 65536, u32::MAX] {
                for flag in 0..2 {
                    cases.push(format!(
                        "animation {num} {den} {loops} {flag} {}",
                        (num % 8) as usize
                    ));
                }
            }
        }
    }
    compare(cases);
}

#[test]
fn nested_allotment_charging_histograms_and_failure_reclamation() {
    jxl::jxl::hwy::select_scalar_decoder_for_test();
    let mut cases = Vec::new();
    for prefix in 0..8 {
        for width in 0..=56 {
            let value = (1u64 << width) - 1;
            for fail in 0..2 {
                for histogram in 0..2 {
                    cases.push(format!(
                        "nested {prefix} {width} {value} {fail} {histogram}"
                    ));
                }
            }
        }
    }
    compare(cases);
}

#[test]
fn extension_bundles_preserve_compatibility_skipping_and_retryability() {
    jxl::jxl::hwy::select_scalar_decoder_for_test();
    let mut cases = Vec::new();
    let mut seed = 9173;
    for ext in [0u64, 1, 2, 3, 4, 7, 1 << 63, u64::MAX] {
        for old_small in [0, 1, 3, 7, 15, 16] {
            for decode_new in 0..2 {
                for offset in 0..8 {
                    for limit in [0, 1, 3, 7, 15, usize::MAX] {
                        let old_large = next(&mut seed) as u32;
                        let new_large = next(&mut seed) as u32;
                        cases.push(format!("bundle {ext} {old_small} {} {old_large} 3 {} {new_large} {decode_new} {offset} {limit}", 3.75f32.to_bits(), 999.0f32.to_bits()));
                    }
                }
            }
        }
    }
    compare(cases);
}

#[test]
fn all_default_control_flow_and_nested_resets_match_even_when_truncated() {
    jxl::jxl::hwy::select_scalar_decoder_for_test();
    let mut cases = Vec::new();
    for value in [0, 7, 15, 16] {
        for (x, y) in [(0, 0), (1, 1), (8, 8), (1920, 1080)] {
            for offset in 0..8 {
                for limit in [0, 1, 2, 3, usize::MAX] {
                    cases.push(format!("default {value} {x} {y} {offset} {limit}"));
                }
            }
        }
    }
    compare(cases);
}

#[test]
fn appends_preserve_padding_and_following_writes() {
    jxl::jxl::hwy::select_scalar_decoder_for_test();
    let mut cases = Vec::new();
    let mut seed = 8173;
    for offset in 0..8 {
        for width in 0..=56 {
            let value = next(&mut seed) & ((1 << width) - 1);
            for suffix in ["-", "00", "0180ff", "0102030405060708090a0b0c0d0e0f10"] {
                cases.push(format!("append {offset} {width} {value} {suffix}"));
            }
        }
    }
    compare(cases);
}

#[path = "parity/vardct_image.rs"]
mod vardct_image;

#[path = "parity/vardct_dc.rs"]
mod vardct_dc;

#[path = "parity/group_schedule.rs"]
mod group_schedule;

#[path = "parity/dequant.rs"]
mod dequant;

#[path = "parity/group_render.rs"]
mod group_render;

#[path = "parity/modular_image.rs"]
mod modular_image;

// encoder step 1: the upstream test cases of encoder step 1 (#118).
#[path = "parity/encoder_step1.rs"]
mod encoder_step1;
// end encoder step 1

// encoder step 1: checkpoint fixtures of LossyFrameHeuristics (#118).
#[path = "parity/encoder_step1_checkpoints.rs"]
mod encoder_step1_checkpoints;
// end encoder step 1
