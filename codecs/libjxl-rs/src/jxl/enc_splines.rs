// Copyright (c) the JPEG XL Project Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license in LICENSE.

//! Splines encoding from lib/jxl/enc_splines.{h,cc}: `EncodeSplines` and
//! `FindSplines`.

use super::base::status::{Status, StatusCode};
use super::enc_ans::{
    EntropyEncodingData, Token, build_and_encode_histograms, write_tokens_with_allotment,
};
use super::enc_ans_params::HistogramParams;
use super::enc_aux_out::{AuxOut, LayerType};
use super::enc_bit_writer::BitWriter;
use super::image::Image3F;
use super::pack_signed::pack_signed;
use super::splines::{QuantizedSpline, SplinePoint, Splines};

const NUM_SPLINE_CONTEXTS: usize = 6;
const QUANTIZATION_ADJUSTMENT_CONTEXT: u32 = 0;
const STARTING_POSITION_CONTEXT: u32 = 1;
const NUM_SPLINES_CONTEXT: u32 = 2;
const NUM_CONTROL_POINTS_CONTEXT: u32 = 3;
const CONTROL_POINTS_CONTEXT: u32 = 4;
const DCT_CONTEXT: u32 = 5;

fn tokenize_quantized_spline(spline: &QuantizedSpline, tokens: &mut Vec<Token>) {
    tokens.push(Token::new(
        NUM_CONTROL_POINTS_CONTEXT,
        spline.control_points().len() as u32,
    ));
    for &(dx, dy) in spline.control_points() {
        tokens.push(Token::new(CONTROL_POINTS_CONTEXT, pack_signed(dx as i32)));
        tokens.push(Token::new(CONTROL_POINTS_CONTEXT, pack_signed(dy as i32)));
    }
    let encode_dct = |dct: &[i32; 32], tokens: &mut Vec<Token>| {
        for &v in dct {
            tokens.push(Token::new(DCT_CONTEXT, pack_signed(v)));
        }
    };
    for dct in spline.color_dct() {
        encode_dct(dct, tokens);
    }
    encode_dct(spline.sigma_dct(), tokens);
}

fn encode_all_starting_points(points: &[SplinePoint], tokens: &mut Vec<Token>) {
    let mut last_x = 0i64;
    let mut last_y = 0i64;
    for (i, pt) in points.iter().enumerate() {
        let x = pt.x.round() as i64;
        let y = pt.y.round() as i64;
        if i == 0 {
            tokens.push(Token::new(STARTING_POSITION_CONTEXT, x as u32));
            tokens.push(Token::new(STARTING_POSITION_CONTEXT, y as u32));
        } else {
            tokens.push(Token::new(
                STARTING_POSITION_CONTEXT,
                pack_signed((x - last_x) as i32),
            ));
            tokens.push(Token::new(
                STARTING_POSITION_CONTEXT,
                pack_signed((y - last_y) as i32),
            ));
        }
        last_x = x;
        last_y = y;
    }
}

/// `EncodeSplines` from `lib/jxl/enc_splines.cc`.
pub fn encode_splines(
    splines: &Splines<'_>,
    writer: &mut BitWriter,
    layer: LayerType,
    histogram_params: &HistogramParams,
    mut aux_out: Option<&mut AuxOut>,
) -> Status {
    if !splines.has_any() {
        return Err(StatusCode::GenericError);
    }
    let quantized_splines = splines.quantized_splines();
    let mut tokens: Vec<Vec<Token>> = vec![Vec::new()];
    tokens[0].push(Token::new(
        NUM_SPLINES_CONTEXT,
        (quantized_splines.len() - 1) as u32,
    ));
    encode_all_starting_points(splines.starting_points(), &mut tokens[0]);
    tokens[0].push(Token::new(
        QUANTIZATION_ADJUSTMENT_CONTEXT,
        pack_signed(splines.quantization_adjustment()),
    ));
    for spline in quantized_splines {
        tokenize_quantized_spline(spline, &mut tokens[0]);
    }
    let mut codes = EntropyEncodingData::default();
    let _cost = build_and_encode_histograms(
        histogram_params,
        NUM_SPLINE_CONTEXTS,
        &mut tokens,
        &mut codes,
        Some(writer),
        layer,
        aux_out.as_deref_mut(),
    )?;
    write_tokens_with_allotment(&tokens[0], &codes, 0, writer, layer, aux_out)?;
    Ok(())
}

/// `FindSplines` from `lib/jxl/enc_splines.cc`: spline detection is not
/// implemented at the pinned revision and returns an empty `Splines`.
pub fn find_splines(opsin: &Image3F) -> Splines<'static> {
    Splines::new_in(opsin.memory_manager())
}
