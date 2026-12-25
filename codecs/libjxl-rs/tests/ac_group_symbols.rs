// Copyright (c) the JPEG XL Project Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license in LICENSE.
use jxl::jxl::ac_context::{BlockCtxMap, zero_density_context};
use jxl::jxl::ac_strategy::{AcStrategy, AcStrategyType};
use jxl::jxl::base::status::StatusCode;
use jxl::jxl::coeff_order::{COEFF_ORDER_OFFSET, STRATEGY_ORDER};
use jxl::jxl::dct_util::AcPtrMut;
use jxl::jxl::dec_ans::{ANSCode, ANSSymbolReader, decode_histograms};
use jxl::jxl::dec_bit_reader::BitReader;
use jxl::jxl::dec_group::decode_ac_var_block;
use jxl::jxl::enc_ans::{
    EntropyEncodingData, Token, build_and_encode_histograms, write_tokens_with_allotment,
};
use jxl::jxl::enc_ans_params::{HistogramParams, LZ77Method};
use jxl::jxl::enc_aux_out::LayerType;
use jxl::jxl::enc_bit_writer::BitWriter;

fn fixture(values: &[u32], prefix: bool) -> Vec<u8> {
    let mut streams = vec![values.iter().map(|&v| Token::new(0, v)).collect()];
    let params = HistogramParams {
        force_huffman: prefix,
        initialize_global_state: false,
        lz77_method: LZ77Method::None,
        ..HistogramParams::default()
    };
    let mut codes = EntropyEncodingData {
        use_prefix_code: prefix,
        ..EntropyEncodingData::default()
    };
    let mut writer = BitWriter::new();
    build_and_encode_histograms(
        &params,
        1,
        &mut streams,
        &mut codes,
        Some(&mut writer),
        LayerType::Ac,
        None,
    )
    .unwrap();
    write_tokens_with_allotment(&streams[0], &codes, 0, &mut writer, LayerType::Ac, None).unwrap();
    writer
        .with_max_bits(
            7,
            LayerType::Ac,
            None,
            |w, _| {
                w.zero_pad_to_byte();
                Ok(())
            },
            false,
        )
        .unwrap();
    writer.get_span().to_vec()
}
fn order(acs: AcStrategy) -> (Vec<u32>, usize) {
    let offset =
        COEFF_ORDER_OFFSET[3 * usize::from(STRATEGY_ORDER[usize::from(acs.raw_strategy())])] * 64;
    let mut order = vec![0; offset + (64 << acs.log2_covered_blocks())];
    acs.compute_natural_coeff_order(&mut order[offset..]);
    (order, offset)
}
#[test]
fn signed_coefficients_accumulate_with_shift_and_i16_narrowing_without_touching_llf() {
    for prefix in [false, true] {
        let bytes = fixture(&[3, 2, 0, 3, 4], prefix);
        let mut br = BitReader::new(&bytes);
        let mut code = ANSCode::default();
        let mut map = Vec::new();
        decode_histograms(
            jxl::jxl::memory_manager_internal::MemoryManagerPtr::NATIVE,
            &mut br,
            1,
            &mut code,
            &mut map,
            false,
        )
        .unwrap();
        let mut reader = ANSSymbolReader::create(&code, &mut br, 0).unwrap();
        let acs = AcStrategy::from_raw_strategy(AcStrategyType::DCT);
        let (order, offset) = order(acs);
        let mut block = vec![32767; 64];
        let mut row = vec![17; 4];
        let ctx = BlockCtxMap::default();
        decode_ac_var_block::<false>(
            0,
            0,
            &mut row,
            None,
            4,
            0,
            0,
            0,
            0,
            acs,
            &order,
            &mut br,
            &mut reader,
            &vec![map[0]; ctx.num_ac_contexts() as usize + 16],
            &[0],
            &[1],
            &ctx,
            AcPtrMut::I16(&mut block),
            4,
        )
        .unwrap();
        assert_eq!(row, [3, 17, 17, 17]);
        assert_eq!(block[order[offset] as usize], 32767);
        assert_eq!(block[order[offset + 1] as usize], -32753);
        assert_eq!(block[order[offset + 2] as usize], 32767);
        assert_eq!(block[order[offset + 3] as usize], 32735);
        assert_eq!(block[order[offset + 4] as usize], -32737);
        assert!(reader.check_ans_final_state());
        br.close().unwrap();
    }
}
#[test]
fn invalid_count_preserves_rows_but_outstanding_count_keeps_scatter_and_coefficient_work() {
    for values in [vec![64], {
        let mut v = vec![2, 2];
        v.extend([0; 62]);
        v
    }] {
        let bytes = fixture(&values, false);
        let mut br = BitReader::new(&bytes);
        let mut code = ANSCode::default();
        let mut map = Vec::new();
        decode_histograms(
            jxl::jxl::memory_manager_internal::MemoryManagerPtr::NATIVE,
            &mut br,
            1,
            &mut code,
            &mut map,
            false,
        )
        .unwrap();
        let mut reader = ANSSymbolReader::create(&code, &mut br, 0).unwrap();
        let acs = AcStrategy::from_raw_strategy(AcStrategyType::DCT);
        let (order, offset) = order(acs);
        let mut block = vec![10; 64];
        let mut row = vec![17; 4];
        let ctx = BlockCtxMap::default();
        let status = decode_ac_var_block::<false>(
            0,
            0,
            &mut row,
            None,
            4,
            0,
            0,
            0,
            0,
            acs,
            &order,
            &mut br,
            &mut reader,
            &vec![map[0]; ctx.num_ac_contexts() as usize + 16],
            &[0],
            &[1],
            &ctx,
            AcPtrMut::I32(&mut block),
            0,
        );
        assert_eq!(status, Err(StatusCode::GenericError));
        assert_eq!(row[0], if values[0] == 64 { 17 } else { 2 });
        assert_eq!(
            block[order[offset + 1] as usize],
            if values[0] == 64 { 10 } else { 11 }
        );
        assert_eq!(block[order[offset] as usize], 10);
        assert!(reader.check_ans_final_state());
        br.close().unwrap();
    }
}
#[test]
fn multiblock_scatter_retains_neighbor_rows_and_zero_count_retains_coefficients() {
    let bytes = fixture(&[0], true);
    let mut br = BitReader::new(&bytes);
    let mut code = ANSCode::default();
    let mut map = Vec::new();
    decode_histograms(
        jxl::jxl::memory_manager_internal::MemoryManagerPtr::NATIVE,
        &mut br,
        1,
        &mut code,
        &mut map,
        false,
    )
    .unwrap();
    let mut reader = ANSSymbolReader::create(&code, &mut br, 0).unwrap();
    let acs = AcStrategy::from_raw_strategy(AcStrategyType(4));
    let (order, _) = order(acs);
    let mut row = vec![19; 16];
    let mut block = vec![-20; 256];
    let ctx = BlockCtxMap::default();
    decode_ac_var_block::<false>(
        0,
        2,
        &mut row,
        Some(&[15; 4]),
        4,
        0,
        1,
        5,
        0,
        acs,
        &order,
        &mut br,
        &mut reader,
        &vec![map[0]; ctx.num_ac_contexts() as usize + 16],
        &[0],
        &[0, 2],
        &ctx,
        AcPtrMut::I32(&mut block),
        0,
    )
    .unwrap();
    for (i, &value) in row.iter().enumerate() {
        assert_eq!(value, if [1, 2, 5, 6].contains(&i) { 0 } else { 19 });
    }
    assert_eq!(block, vec![-20; 256]);
    assert!(reader.check_ans_final_state());
    br.close().unwrap();
}
/// Every coefficient of random blocks against the source's loop, which looks
/// its context up from the previous symbol, on ANS and prefix codes.
#[test]
fn random_blocks_match_the_symbol_by_symbol_loop() {
    let ctx_map = BlockCtxMap::default();
    let contexts = ctx_map.num_ac_contexts() as usize + 16;
    let mut seed = 1u32;
    let mut random = |n: usize| {
        seed = seed.wrapping_mul(0x915f_77f5).wrapping_add(1);
        (seed >> 16) as usize % n
    };
    for prefix in [false, true] {
        for strategy in [0u32, 4, 5, 18] {
            let acs = AcStrategy::from_raw_strategy(AcStrategyType(strategy));
            let log2 = acs.log2_covered_blocks();
            let (covered, size) = (1usize << log2, 64usize << log2);
            let (order, offset) = order(acs);
            let ord = usize::from(STRATEGY_ORDER[usize::from(acs.raw_strategy())]);
            let block_ctx = ctx_map.context(0, 1, ord, 0) as u32;
            let density = ctx_map.zero_density_contexts_offset(block_ctx) as usize;
            // Blocks as (nonzeros, symbols), then their tokens in context.
            let mut tokens = Vec::new();
            let mut blocks = Vec::new();
            for block in 0..24 {
                let last = covered + random(size - covered);
                let mut symbols: Vec<u32> = (covered..=last)
                    .map(|_| match random(8) {
                        0..4 => 0,
                        4..7 => 1 + random(4) as u32,
                        _ => random(9000) as u32,
                    })
                    .collect();
                *symbols.last_mut().unwrap() = 2;
                if block % 6 == 0 {
                    symbols.clear();
                }
                let nzeros = symbols.iter().filter(|&&v| v != 0).count();
                let nzero_ctx = ctx_map.non_zero_context(32, block_ctx) as usize;
                tokens.push(Token::new(nzero_ctx as u32, nzeros as u32));
                let mut left = nzeros;
                let mut prev = usize::from(nzeros <= size / 16);
                for (i, &symbol) in symbols.iter().enumerate() {
                    let ctx = zero_density_context(left, covered + i, covered, log2, prev);
                    tokens.push(Token::new((density + ctx) as u32, symbol));
                    prev = usize::from(symbol != 0);
                    left -= prev;
                }
                blocks.push((nzeros, symbols));
            }
            let mut streams = vec![tokens];
            let mut codes = EntropyEncodingData {
                use_prefix_code: prefix,
                ..EntropyEncodingData::default()
            };
            let params = HistogramParams {
                force_huffman: prefix,
                initialize_global_state: false,
                lz77_method: LZ77Method::None,
                ..HistogramParams::default()
            };
            let mut writer = BitWriter::new();
            let ac = LayerType::Ac;
            build_and_encode_histograms(
                &params,
                contexts,
                &mut streams,
                &mut codes,
                Some(&mut writer),
                ac,
                None,
            )
            .unwrap();
            write_tokens_with_allotment(&streams[0], &codes, 0, &mut writer, ac, None).unwrap();
            let pad = |w: &mut BitWriter| {
                w.zero_pad_to_byte();
                Ok(())
            };
            writer
                .with_max_bits(7, ac, None, |w, _| pad(w), false)
                .unwrap();
            let bytes = writer.get_span().to_vec();

            let mut br = BitReader::new(&bytes);
            let mut code = ANSCode::default();
            let mut map = Vec::new();
            let memory = jxl::jxl::memory_manager_internal::MemoryManagerPtr::NATIVE;
            decode_histograms(memory, &mut br, contexts, &mut code, &mut map, false).unwrap();
            assert_eq!(code.use_prefix_code, prefix);
            let mut reader = ANSSymbolReader::create(&code, &mut br, 0).unwrap();
            for (nzeros, symbols) in blocks {
                let mut row = vec![0; 64 * 8];
                let mut actual = vec![5i32; size];
                let mut expected = actual.clone();
                for (i, &symbol) in symbols.iter().enumerate() {
                    let magnitude = (symbol >> 1) as i32;
                    let value = if symbol % 2 == 0 {
                        magnitude
                    } else {
                        !magnitude
                    };
                    expected[order[offset + covered + i] as usize] += value << 1;
                }
                decode_ac_var_block::<false>(
                    0,
                    log2,
                    &mut row,
                    None,
                    64,
                    0,
                    0,
                    0,
                    0,
                    acs,
                    &order,
                    &mut br,
                    &mut reader,
                    &map,
                    &[0],
                    &[1],
                    &ctx_map,
                    AcPtrMut::I32(&mut actual),
                    1,
                )
                .unwrap();
                assert_eq!(row[0], nzeros.div_ceil(covered) as i32);
                assert_eq!(actual, expected);
            }
            assert!(reader.check_ans_final_state());
            br.close().unwrap();
        }
    }
}
