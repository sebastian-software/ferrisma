// Copyright (c) the JPEG XL Project Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license in LICENSE.

//! Quantization table serialization, custom-table round trip, and DC scaling
//! from lib/jxl/enc_quant_weights.cc.
//! Native owners replace the memory-manager parameter. The private reader is
//! closed on every Rust path while preserving the source's primary status.

use super::base::status::{Status, StatusCode};
use super::dec_bit_reader::BitReader;
use super::enc_aux_out::{AuxOut, LayerType};
use super::enc_bit_writer::BitWriter;
use super::enc_fields::f16_coder;
use super::enc_modular::ModularFrameEncoder;
use super::frame_dimensions::BLOCK_DIM;
use super::quant_weights::{
    CEIL_LOG2_NUM_PREDEFINED_TABLES, DC_QUANT, DctQuantWeightParams, DequantMatrices,
    LOG2_MAX_DISTANCE_BANDS, LOG2_NUM_QUANT_MODES, NUM_QUANT_TABLES, QuantEncoding,
    QuantEncodingData, QuantMode,
};

fn encode_dct_params(params: &DctQuantWeightParams, writer: &mut BitWriter) -> Status {
    if params.num_distance_bands < 1 {
        return Err(StatusCode::GenericError);
    }
    writer.write(
        LOG2_MAX_DISTANCE_BANDS,
        (params.num_distance_bands - 1) as u64,
    );
    for bands in &params.distance_bands {
        for (i, &band) in bands.iter().enumerate().take(params.num_distance_bands) {
            f16_coder::write(
                band * if i == 0 { 1.0f32 / 64.0f32 } else { 1.0f32 },
                writer,
            )?;
        }
    }
    Ok(())
}

fn encode_quant(
    encoding: &QuantEncoding,
    idx: usize,
    size_x: usize,
    size_y: usize,
    writer: &mut BitWriter,
    modular_frame_encoder: Option<&mut ModularFrameEncoder<'_>>,
) -> Status {
    writer.write(LOG2_NUM_QUANT_MODES, encoding.mode() as u64);
    let size_x = size_x * BLOCK_DIM;
    let size_y = size_y * BLOCK_DIM;
    match encoding.mode() {
        QuantMode::Library => {
            writer.write(
                CEIL_LOG2_NUM_PREDEFINED_TABLES,
                u64::from(encoding.predefined),
            );
        }
        QuantMode::Identity => {
            let QuantEncodingData::Identity(idweights) = encoding.data() else {
                return Err(StatusCode::GenericError);
            };
            for row in idweights {
                for &w in row {
                    f16_coder::write(w * (1.0f32 / 64.0f32), writer)?;
                }
            }
        }
        QuantMode::Dct2 => {
            let QuantEncodingData::Dct2(dct2weights) = encoding.data() else {
                return Err(StatusCode::GenericError);
            };
            for row in dct2weights {
                for &w in row {
                    f16_coder::write(w * (1.0f32 / 64.0f32), writer)?;
                }
            }
        }
        QuantMode::Dct4X8 => {
            let QuantEncodingData::Dct4X8(dct4x8multipliers) = encoding.data() else {
                return Err(StatusCode::GenericError);
            };
            for &m in dct4x8multipliers {
                f16_coder::write(m, writer)?;
            }
            encode_dct_params(&encoding.dct_params, writer)?;
        }
        QuantMode::Dct4 => {
            let QuantEncodingData::Dct4(dct4multipliers) = encoding.data() else {
                return Err(StatusCode::GenericError);
            };
            for row in dct4multipliers {
                for &m in row {
                    f16_coder::write(m, writer)?;
                }
            }
            encode_dct_params(&encoding.dct_params, writer)?;
        }
        QuantMode::Dct => {
            encode_dct_params(&encoding.dct_params, writer)?;
        }
        QuantMode::Raw => {
            ModularFrameEncoder::encode_quant_table(
                size_x,
                size_y,
                writer,
                encoding,
                idx,
                modular_frame_encoder,
            )?;
        }
        QuantMode::Afv => {
            let QuantEncodingData::Afv(afv_weights) = encoding.data() else {
                return Err(StatusCode::GenericError);
            };
            for row in afv_weights {
                for (i, &w) in row.iter().enumerate() {
                    f16_coder::write(w * if i < 6 { 1.0f32 / 64.0f32 } else { 1.0f32 }, writer)?;
                }
            }
            encode_dct_params(&encoding.dct_params, writer)?;
            encode_dct_params(&encoding.dct_params_afv_4x4, writer)?;
        }
    }
    Ok(())
}

/// Full `DequantMatricesEncode` from `lib/jxl/enc_quant_weights.cc`.
pub fn dequant_matrices_encode(
    matrices: &DequantMatrices,
    writer: &mut BitWriter,
    layer: LayerType,
    aux: Option<&mut AuxOut>,
    mut modular_frame_encoder: Option<&mut ModularFrameEncoder<'_>>,
) -> Status {
    let mut all_default = true;
    let encodings = matrices.encodings();
    for encoding in encodings {
        if encoding.mode() != QuantMode::Library || encoding.predefined != 0 {
            all_default = false;
        }
    }
    // TODO(janwas): better bound
    writer.with_max_bits(
        512 * 1024,
        layer,
        aux,
        |writer, _| {
            writer.write(1, u64::from(all_default));
            if !all_default {
                for (i, encoding) in encodings.iter().enumerate() {
                    encode_quant(
                        encoding,
                        i,
                        DequantMatrices::REQUIRED_SIZE_X[i] as usize,
                        DequantMatrices::REQUIRED_SIZE_Y[i] as usize,
                        writer,
                        modular_frame_encoder.as_deref_mut(),
                    )?;
                }
            }
            Ok(())
        },
        false,
    )
}

/// `DequantMatricesEncode` restricted to default library tables.
pub fn dequant_matrices_encode_default(
    matrices: &DequantMatrices,
    writer: &mut BitWriter,
    layer: LayerType,
    aux: Option<&mut AuxOut>,
) -> Status {
    let mut all_default = true;
    for encoding in matrices.encodings() {
        if encoding.mode() != QuantMode::Library || encoding.predefined != 0 {
            all_default = false;
        }
    }
    if !all_default {
        return Err(StatusCode::Unsupported);
    }
    dequant_matrices_encode(matrices, writer, layer, aux, None)
}

pub fn dequant_matrices_encode_dc(
    matrices: &DequantMatrices,
    writer: &mut BitWriter,
    layer: LayerType,
    aux: Option<&mut AuxOut>,
) -> Status {
    let mut all_default = true;
    let dc_quant = matrices.dc_quants();
    for c in 0..3 {
        if dc_quant[c] != DC_QUANT[c] {
            all_default = false;
        }
    }
    writer.with_max_bits(
        1 + size_of::<f32>() * 8 * 3,
        layer,
        aux,
        |writer, _| {
            writer.write(1, u64::from(all_default));
            if !all_default {
                for &value in dc_quant {
                    f16_coder::write(value * 128.0, writer)?;
                }
            }
            Ok(())
        },
        false,
    )
}

pub fn dequant_matrices_set_custom_dc(matrices: &mut DequantMatrices, dc: &[f32; 3]) -> Status {
    dequant_matrices_set_custom_dc_in(
        super::memory_manager_internal::MemoryManagerPtr::NATIVE,
        matrices,
        dc,
    )
}

pub fn dequant_matrices_set_custom_dc_in(
    memory_manager: super::memory_manager_internal::MemoryManagerPtr,
    matrices: &mut DequantMatrices,
    dc: &[f32; 3],
) -> Status {
    matrices.set_dc_quant(dc);
    let mut writer = BitWriter::new_in(memory_manager);
    dequant_matrices_encode_dc(matrices, &mut writer, LayerType::Header, None)?;
    writer.zero_pad_to_byte();
    let mut reader = BitReader::new(writer.get_span());
    let decoded = matrices.decode_dc(&mut reader);
    let closed = reader.close();
    decoded?;
    closed
}

pub fn dequant_matrices_scale_dc(matrices: &mut DequantMatrices, scale: f32) -> Status {
    dequant_matrices_scale_dc_in(
        super::memory_manager_internal::MemoryManagerPtr::NATIVE,
        matrices,
        scale,
    )
}

pub fn dequant_matrices_scale_dc_in(
    memory_manager: super::memory_manager_internal::MemoryManagerPtr,
    matrices: &mut DequantMatrices,
    scale: f32,
) -> Status {
    let mut dc = [0.0f32; 3];
    for (c, value) in dc.iter_mut().enumerate() {
        *value = matrices.inv_dc_quant(c) * (1.0 / scale);
    }
    dequant_matrices_set_custom_dc_in(memory_manager, matrices, &dc)?;
    Ok(())
}

pub fn dequant_matrices_roundtrip(matrices: &mut DequantMatrices) -> Status {
    dequant_matrices_roundtrip_in(
        super::memory_manager_internal::MemoryManagerPtr::NATIVE,
        matrices,
    )
}

pub fn dequant_matrices_roundtrip_in(
    memory_manager: super::memory_manager_internal::MemoryManagerPtr,
    matrices: &mut DequantMatrices,
) -> Status {
    let mut writer = BitWriter::new_in(memory_manager);
    dequant_matrices_encode(matrices, &mut writer, LayerType::Header, None, None)?;
    writer.zero_pad_to_byte();
    let mut reader = BitReader::new(writer.get_span());
    let decoded = matrices.decode_in(memory_manager, &mut reader, None);
    let closed = reader.close();
    decoded?;
    closed
}

pub fn dequant_matrices_set_custom(
    matrices: &mut DequantMatrices,
    encodings: &[QuantEncoding],
    encoder: &mut ModularFrameEncoder<'_>,
) -> Status {
    if encodings.len() != NUM_QUANT_TABLES as usize {
        return Err(StatusCode::GenericError);
    }
    let memory_manager = encoder.memory_manager();
    let encodings_vec = encodings.to_vec();
    matrices.set_encodings(&encodings_vec);
    for (i, enc) in encodings.iter().enumerate() {
        if enc.mode() == QuantMode::Raw {
            encoder.add_quant_table(
                DequantMatrices::REQUIRED_SIZE_X[i] as usize * BLOCK_DIM,
                DequantMatrices::REQUIRED_SIZE_Y[i] as usize * BLOCK_DIM,
                enc,
                i,
            )?;
        }
    }
    dequant_matrices_roundtrip_in(memory_manager, matrices)
}
