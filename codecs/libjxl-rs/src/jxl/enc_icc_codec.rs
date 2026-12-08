// Copyright (c) the JPEG XL Project Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license in LICENSE.

//! Compressed ICC profile encoder from `lib/jxl/enc_icc_codec.{h,cc}`:
//! `Unshuffle`, `PredictAndShuffle`, `EncodeVarInt`, `PredictICC`, and
//! `WriteICC`.
//!
//! Language-required deviations:
//! - `std::map<size_t, size_t>` becomes `BTreeMap<usize, usize>` with identical
//!   overwrite-on-duplicate semantics.
//! - Byte subtraction and index arithmetic use explicit wrapping operations
//!   matching C++ unsigned wraparound.

use super::base::status::{Status, StatusCode};
use super::enc_ans::{
    EntropyEncodingData, Token, build_and_encode_histograms, write_tokens_with_allotment,
};
use super::enc_ans_params::{HistogramParams, LZ77Method};
use super::enc_aux_out::{AuxOut, LayerType};
use super::enc_bit_writer::BitWriter;
use super::enc_fields::u64_coder;
use super::icc_codec_common::{
    BKPT_TAG, BTRC_TAG, BXYZ_TAG, COMMAND_INSERT, COMMAND_PREDICT, COMMAND_SHUFFLE2,
    COMMAND_TAG_STRING_FIRST, COMMAND_TAG_TRC, COMMAND_TAG_UNKNOWN, COMMAND_TAG_XYZ,
    COMMAND_TYPE_START_FIRST, COMMAND_XYZ, CURV_TAG, FLAG_BIT_OFFSET, FLAG_BIT_SIZE, GBD_TAG,
    GTRC_TAG, GXYZ_TAG, ICC_HEADER_SIZE, KXYZ_TAG, LUMI_TAG, MAB_TAG, MBA_TAG, MLUC_TAG,
    NUM_ICC_CONTEXTS, RTRC_TAG, RXYZ_TAG, TAG_STRINGS, TYPE_STRINGS, Tag, VCGT_TAG, WTPT_TAG,
    XYZ_TAG, append_keyword, check_out_of_bounds, decode_keyword, decode_uint32, icc_ans_context,
    icc_initial_header_prediction, icc_predict_header, linear_predict_icc_value,
};
use super::memory_manager_internal::MemoryManagerPtr;
use super::padded_bytes::PaddedBytes;
use std::collections::BTreeMap;

const SIZE_LIMIT: usize = (u32::MAX >> 2) as usize;

/// Unshuffles or de-interleaves bytes: transposes a matrix of `width` columns
/// and `ceil(size / width)` rows, matching `Unshuffle` in `enc_icc_codec.cc`.
pub fn unshuffle(memory_manager: MemoryManagerPtr, data: &mut [u8], width: usize) -> Status {
    let size = data.len();
    let height = size.div_ceil(width);
    let mut result = PaddedBytes::with_initial_space_in(memory_manager, size)?;

    let mut s = 0usize;
    let mut j = 0usize;
    let result_bytes = result.bytes_mut();
    for &byte in data.iter() {
        result_bytes[j] = byte;
        j += height;
        if j >= size {
            s += 1;
            j = s;
        }
    }

    data.copy_from_slice(&result.as_slice()[..size]);
    Ok(())
}

/// `PredictAndShuffle` from `enc_icc_codec.cc`.
fn predict_and_shuffle(
    stride: usize,
    width: usize,
    order: i32,
    num: usize,
    data: &[u8],
    pos: &mut usize,
    result: &mut PaddedBytes,
) -> Status {
    let size = data.len();
    check_out_of_bounds(*pos as u64, num as u64, size as u64)?;
    let memory_manager = result.memory_manager();
    // Required by the specification, see decoder. stride * 4 must be < *pos.
    if *pos == 0 || ((*pos - 1) >> 2) < stride {
        return Err(StatusCode::GenericError);
    }
    if *pos < stride.wrapping_mul(4) {
        return Err(StatusCode::GenericError);
    }
    let start = result.len();
    for i in 0..num {
        let predicted = linear_predict_icc_value(data, *pos, i, stride, width, order);
        result.push_back(data[*pos + i].wrapping_sub(predicted))?;
    }
    *pos += num;
    if width > 1 {
        unshuffle(
            memory_manager,
            &mut result.bytes_mut()[start..start + num],
            width,
        )?;
    }
    Ok(())
}

/// `EncodeVarInt` from `enc_icc_codec.cc`.
fn encode_var_int(mut value: u64, data: &mut PaddedBytes) -> Status {
    let mut pos = data.len();
    data.resize(pos + 9)?;
    let output_size = data.len();
    let output = data.bytes_mut();

    // While more than 7 bits of data are left, store 7 bits and set the next
    // byte flag.
    while value > 127 {
        if pos > output_size {
            return Err(StatusCode::GenericError);
        }
        output[pos] = ((value & 127) as u8) | 128;
        pos += 1;
        value >>= 7;
    }
    if pos > output_size {
        return Err(StatusCode::GenericError);
    }
    output[pos] = (value & 127) as u8;
    pos += 1;

    data.resize(pos)
}

/// `PredictICC` from `enc_icc_codec.cc`: outputs a transformed form of `icc`
/// that compresses better with entropy coding.
pub fn predict_icc(icc: &[u8], result: &mut PaddedBytes) -> Status {
    let size = icc.len();
    let memory_manager = result.memory_manager();
    let mut commands = PaddedBytes::new(memory_manager);
    let mut data = PaddedBytes::new(memory_manager);

    if size > SIZE_LIMIT {
        return Err(StatusCode::GenericError);
    }

    encode_var_int(size as u64, result)?;

    // Header
    let mut header = icc_initial_header_prediction(size as u32);
    for i in 0..ICC_HEADER_SIZE.min(size) {
        icc_predict_header(icc, &mut header, i);
        data.push_back(icc[i].wrapping_sub(header[i]))?;
    }
    if size <= ICC_HEADER_SIZE {
        encode_var_int(0, result)?; // 0 commands
        for &b in data.as_slice() {
            result.push_back(b)?;
        }
        return Ok(());
    }

    let mut tags: Vec<Tag> = Vec::new();
    let mut tagstarts: Vec<usize> = Vec::new();
    let mut tagsizes: Vec<usize> = Vec::new();
    let mut tagmap: BTreeMap<usize, usize> = BTreeMap::new();

    // Tag list
    let mut pos = ICC_HEADER_SIZE;
    if pos + 4 <= size {
        let numtags = u64::from(decode_uint32(icc, pos));
        pos += 4;
        encode_var_int(numtags.wrapping_add(1), &mut commands)?;
        let mut prevtagstart: u64 = (ICC_HEADER_SIZE as u64).wrapping_add(numtags.wrapping_mul(12));
        let mut prevtagsize: u32 = 0;
        let mut i = 0u64;
        while i < numtags {
            if pos + 12 > size {
                break;
            }

            let tag = decode_keyword(icc, pos);
            let tagstart = decode_uint32(icc, pos + 4);
            let tagsize = decode_uint32(icc, pos + 8);
            pos += 12;

            tags.push(tag);
            tagstarts.push(tagstart as usize);
            tagsizes.push(tagsize as usize);
            tagmap.insert(tagstart as usize, tags.len() - 1);

            let mut tagcode = COMMAND_TAG_UNKNOWN;
            for (j, &candidate) in TAG_STRINGS.iter().enumerate() {
                if tag == candidate {
                    tagcode = j as u8 + COMMAND_TAG_STRING_FIRST;
                    break;
                }
            }

            if tag == RTRC_TAG && pos + 24 < size {
                let mut ok = true;
                ok &= decode_keyword(icc, pos) == GTRC_TAG;
                ok &= decode_keyword(icc, pos + 12) == BTRC_TAG;
                if ok {
                    for kk in 0..8 {
                        if icc[pos - 8 + kk] != icc[pos + 4 + kk] {
                            ok = false;
                        }
                        if icc[pos - 8 + kk] != icc[pos + 16 + kk] {
                            ok = false;
                        }
                    }
                }
                if ok {
                    tagcode = COMMAND_TAG_TRC;
                    pos += 24;
                    i += 2;
                }
            }

            if tag == RXYZ_TAG && pos + 24 < size {
                let mut ok = true;
                ok &= decode_keyword(icc, pos) == GXYZ_TAG;
                ok &= decode_keyword(icc, pos + 12) == BXYZ_TAG;
                let offsetr = tagstart;
                let offsetg = decode_uint32(icc, pos + 4);
                let offsetb = decode_uint32(icc, pos + 16);
                let sizer = tagsize;
                let sizeg = decode_uint32(icc, pos + 8);
                let sizeb = decode_uint32(icc, pos + 20);
                ok &= sizer == 20;
                ok &= sizeg == 20;
                ok &= sizeb == 20;
                ok &= offsetg == offsetr.wrapping_add(20);
                ok &= offsetb == offsetr.wrapping_add(40);
                if ok {
                    tagcode = COMMAND_TAG_XYZ;
                    pos += 24;
                    i += 2;
                }
            }

            let mut command = tagcode;
            let predicted_tagstart = prevtagstart.wrapping_add(u64::from(prevtagsize));
            if predicted_tagstart != u64::from(tagstart) {
                command |= FLAG_BIT_OFFSET;
            }
            let mut predicted_tagsize = prevtagsize as usize;
            if tag == RXYZ_TAG
                || tag == GXYZ_TAG
                || tag == BXYZ_TAG
                || tag == KXYZ_TAG
                || tag == WTPT_TAG
                || tag == BKPT_TAG
                || tag == LUMI_TAG
            {
                predicted_tagsize = 20;
            }
            if predicted_tagsize != tagsize as usize {
                command |= FLAG_BIT_SIZE;
            }
            commands.push_back(command)?;
            if tagcode == 1 {
                append_keyword(&tag, &mut data)?;
            }
            if (command & FLAG_BIT_OFFSET) != 0 {
                encode_var_int(u64::from(tagstart), &mut commands)?;
            }
            if (command & FLAG_BIT_SIZE) != 0 {
                encode_var_int(u64::from(tagsize), &mut commands)?;
            }

            prevtagstart = u64::from(tagstart);
            prevtagsize = tagsize;
            i += 1;
        }
    }
    // Indicate end of tag list or varint indicating there's none
    commands.push_back(0)?;

    // Main content
    let mut tag: Tag = [0, 0, 0, 0];
    let mut tagstart = 0usize;
    let mut tagsize = 0usize;
    let mut clutstart = 0usize;

    let tag_sane = |tagsize: usize| tagsize > 8 && tagsize < SIZE_LIMIT;

    let mut last0 = pos;
    while pos <= size {
        let mut last1 = pos;
        let mut commands_add = PaddedBytes::new(memory_manager);
        let mut data_add = PaddedBytes::new(memory_manager);

        if pos > tagstart.wrapping_add(tagsize) && tagsize < SIZE_LIMIT {
            tag = [0, 0, 0, 0];
        }

        if commands_add.is_empty()
            && data_add.is_empty()
            && let Some(&index) = tagmap.get(&pos)
            && pos + 4 <= size
        {
            tag = decode_keyword(icc, pos);
            tagstart = tagstarts[index];
            tagsize = tagsizes[index];

            if tag == MLUC_TAG
                && tag_sane(tagsize)
                && pos + tagsize <= size
                && icc[pos + 4] == 0
                && icc[pos + 5] == 0
                && icc[pos + 6] == 0
                && icc[pos + 7] == 0
            {
                let num = tagsize - 8;
                commands_add.push_back(COMMAND_TYPE_START_FIRST + 3)?;
                pos += 8;
                commands_add.push_back(COMMAND_SHUFFLE2)?;
                encode_var_int(num as u64, &mut commands_add)?;
                let start = data_add.len();
                for _ in 0..num {
                    data_add.push_back(icc[pos])?;
                    pos += 1;
                }
                unshuffle(
                    memory_manager,
                    &mut data_add.bytes_mut()[start..start + num],
                    2,
                )?;
            }

            if tag == CURV_TAG
                && tag_sane(tagsize)
                && pos + tagsize <= size
                && icc[pos + 4] == 0
                && icc[pos + 5] == 0
                && icc[pos + 6] == 0
                && icc[pos + 7] == 0
            {
                let num = tagsize - 8;
                if num > 16 && num < (1 << 28) && pos + num <= size && pos > 0 {
                    commands_add.push_back(COMMAND_TYPE_START_FIRST + 5)?;
                    pos += 8;
                    commands_add.push_back(COMMAND_PREDICT)?;
                    let order = 1i32;
                    let width = 2usize;
                    let stride = width;
                    commands_add.push_back(((order << 2) | (width as i32 - 1)) as u8)?;
                    encode_var_int(num as u64, &mut commands_add)?;
                    predict_and_shuffle(stride, width, order, num, icc, &mut pos, &mut data_add)?;
                }
            }
        }

        if tag == MAB_TAG || tag == MBA_TAG {
            let sub_tag = decode_keyword(icc, pos);
            if pos + 12 < size
                && (sub_tag == CURV_TAG || sub_tag == VCGT_TAG)
                && decode_uint32(icc, pos + 4) == 0
            {
                let num = decode_uint32(icc, pos + 8).wrapping_mul(2) as usize;
                if num > 16 && num < (1 << 28) && pos + 12 + num <= size {
                    pos += 12;
                    last1 = pos;
                    commands_add.push_back(COMMAND_PREDICT)?;
                    let order = 1i32;
                    let width = 2usize;
                    let stride = width;
                    commands_add.push_back(((order << 2) | (width as i32 - 1)) as u8)?;
                    encode_var_int(num as u64, &mut commands_add)?;
                    predict_and_shuffle(stride, width, order, num, icc, &mut pos, &mut data_add)?;
                }
            }

            if pos == tagstart.wrapping_add(24) && pos + 4 < size {
                clutstart = tagstart.wrapping_add(decode_uint32(icc, pos) as usize);
            }

            if pos == clutstart && clutstart.wrapping_add(16) < size {
                let numi = usize::from(icc[tagstart + 8]);
                let numo = usize::from(icc[tagstart + 9]);
                let width = usize::from(icc[clutstart + 16]);
                let stride = width.wrapping_mul(numo);
                let mut num = width.wrapping_mul(numo);
                for i in 0..numi {
                    if clutstart + i >= size {
                        break;
                    }
                    num = num.wrapping_mul(usize::from(icc[clutstart + i]));
                }
                if (width == 1 || width == 2)
                    && num > 64
                    && num < (1 << 28)
                    && pos.wrapping_add(num) <= size
                    && pos > stride.wrapping_mul(4)
                {
                    commands_add.push_back(COMMAND_PREDICT)?;
                    let order = 1i32;
                    let flags = ((order << 2) as u8)
                        | ((width - 1) as u8)
                        | if stride == width { 0 } else { 16 };
                    commands_add.push_back(flags)?;
                    if (flags & 16) != 0 {
                        encode_var_int(stride as u64, &mut commands_add)?;
                    }
                    encode_var_int(num as u64, &mut commands_add)?;
                    predict_and_shuffle(stride, width, order, num, icc, &mut pos, &mut data_add)?;
                }
            }
        }

        if commands_add.is_empty()
            && data_add.is_empty()
            && tag == GBD_TAG
            && tag_sane(tagsize)
            && pos == tagstart.wrapping_add(8)
            && pos + tagsize - 8 <= size
            && pos > 16
        {
            let width = 4usize;
            let order = 0i32;
            let stride = width;
            let num = tagsize - 8;
            let flags =
                ((order << 2) as u8) | ((width - 1) as u8) | if stride == width { 0 } else { 16 };
            commands_add.push_back(COMMAND_PREDICT)?;
            commands_add.push_back(flags)?;
            if (flags & 16) != 0 {
                encode_var_int(stride as u64, &mut commands_add)?;
            }
            encode_var_int(num as u64, &mut commands_add)?;
            predict_and_shuffle(stride, width, order, num, icc, &mut pos, &mut data_add)?;
        }

        if commands_add.is_empty() && data_add.is_empty() && pos + 20 <= size {
            let sub_tag = decode_keyword(icc, pos);
            if sub_tag == XYZ_TAG && decode_uint32(icc, pos + 4) == 0 {
                commands_add.push_back(COMMAND_XYZ)?;
                pos += 8;
                for _ in 0..12 {
                    data_add.push_back(icc[pos])?;
                    pos += 1;
                }
            }
        }

        if commands_add.is_empty()
            && data_add.is_empty()
            && pos + 8 <= size
            && decode_uint32(icc, pos + 4) == 0
        {
            let sub_tag = decode_keyword(icc, pos);
            for (i, &candidate) in TYPE_STRINGS.iter().enumerate() {
                if sub_tag == candidate {
                    commands_add.push_back(COMMAND_TYPE_START_FIRST + i as u8)?;
                    pos += 8;
                    break;
                }
            }
        }

        if !(commands_add.is_empty() && data_add.is_empty()) || pos == size {
            if last0 < last1 {
                commands.push_back(COMMAND_INSERT)?;
                encode_var_int((last1 - last0) as u64, &mut commands)?;
                while last0 < last1 {
                    data.push_back(icc[last0])?;
                    last0 += 1;
                }
            }
            for &b in commands_add.as_slice() {
                commands.push_back(b)?;
            }
            for &b in data_add.as_slice() {
                data.push_back(b)?;
            }
            last0 = pos;
        }
        if commands_add.is_empty() && data_add.is_empty() {
            pos += 1;
        }
    }

    encode_var_int(commands.len() as u64, result)?;
    for &b in commands.as_slice() {
        result.push_back(b)?;
    }
    for &b in data.as_slice() {
        result.push_back(b)?;
    }

    Ok(())
}

/// `WriteICC` from `enc_icc_codec.cc`: predicts and entropy-encodes a non-empty
/// ICC profile into `writer`.
pub fn write_icc(
    icc: &[u8],
    writer: &mut BitWriter,
    layer: LayerType,
    mut aux_out: Option<&mut AuxOut>,
) -> Status {
    if icc.is_empty() {
        return Err(StatusCode::GenericError);
    }
    let memory_manager = writer.memory_manager();
    let mut enc = PaddedBytes::new(memory_manager);
    predict_icc(icc, &mut enc)?;
    let enc_bytes = enc.as_slice();
    writer.with_max_bits(
        128,
        layer,
        aux_out.as_deref_mut(),
        |w, _| u64_coder::write(enc_bytes.len() as u64, w),
        false,
    )?;

    let mut tokens = vec![Vec::with_capacity(enc_bytes.len())];
    for i in 0..enc_bytes.len() {
        let b1 = if i > 0 {
            usize::from(enc_bytes[i - 1])
        } else {
            0
        };
        let b2 = if i > 1 {
            usize::from(enc_bytes[i - 2])
        } else {
            0
        };
        let ctx = icc_ans_context(i, b1, b2) as u32;
        tokens[0].push(Token::new(ctx, u32::from(enc_bytes[i])));
    }
    let params = HistogramParams {
        lz77_method: if enc_bytes.len() < 16384 {
            LZ77Method::Optc256
        } else {
            LZ77Method::LZ77b3w3f
        },
        force_huffman: true,
        ..HistogramParams::default()
    };
    let mut code = EntropyEncodingData::default();
    let _cost = build_and_encode_histograms(
        &params,
        NUM_ICC_CONTEXTS,
        &mut tokens,
        &mut code,
        Some(writer),
        layer,
        aux_out.as_deref_mut(),
    )?;
    write_tokens_with_allotment(&tokens[0], &code, 0, writer, layer, aux_out)
}
