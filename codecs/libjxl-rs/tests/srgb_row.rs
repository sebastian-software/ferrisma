// Copyright (c) the JPEG XL Project Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license in LICENSE.
//! A row is encoded lane by lane, also past its last whole vector: every
//! sample gets the bits it has when it is encoded alone.
use jxl::jxl::render_pipeline::stage_from_linear::srgb_from_linear_row;

#[test]
fn rows_of_every_length_equal_their_samples() {
    for simd in [true, false] {
        jxl::jxl::hwy::set_decoder_simd_for_test(Some(simd));
        for len in 0..=35 {
            let linear: Vec<f32> = (0..len).map(|x| x as f32 / 17.0 - 0.3).collect();
            let mut row = linear.clone();
            srgb_from_linear_row(&mut row);
            for (x, (&encoded, &sample)) in row.iter().zip(&linear).enumerate() {
                let mut one = [sample];
                srgb_from_linear_row(&mut one);
                assert_eq!(encoded.to_bits(), one[0].to_bits(), "{x} of {len}");
            }
        }
    }
    jxl::jxl::hwy::set_decoder_simd_for_test(None);
}
