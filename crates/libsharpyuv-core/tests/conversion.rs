//! Compares conversions with the results of the original SharpYUV 0.4.2 in C (without SIMD and
//! with `-ffp-contract=off`), as hashes. The comparison with C itself is in the tests of
//! `ferrisma-libavif-oracle` and `ferrisma-libwebp`.

mod support;

use support::{Conversion, HASH_START, LAYOUT_HASHES, Layout, bytes, hash, signed_layout};

const RGB_DEPTHS: [i32; 4] = [8, 10, 12, 16];
const YUV_DEPTHS: [i32; 3] = [8, 10, 12];

/// Converts random pixels with five matrices in three sizes.
fn hash_of_conversions(rgb_depth: i32, yuv_depth: i32, transfer: u32) -> u64 {
    let mut result = HASH_START;
    let [rgb_bytes, yuv_bytes] = [rgb_depth, yuv_depth].map(|depth| if depth > 8 { 2 } else { 1 });
    for matrix in 0..5 {
        for (width, height) in [(1_usize, 1_usize), (3, 5), (17, 9)] {
            let mut random = 0x4156_4946_u32;
            let mut input = Vec::new();
            for _ in 0..3 * width * height {
                random = random.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let sample = (random >> 8) & ((1 << rgb_depth) - 1);
                input.extend_from_slice(&(sample as u16).to_ne_bytes()[..rgb_bytes]);
            }
            let sizes = [
                (width + 5, height),
                (width.div_ceil(2) + 5, height.div_ceil(2)),
                (width.div_ceil(2) + 5, height.div_ceil(2)),
            ];
            let mut planes = sizes.map(|(row, rows)| vec![0xa5; row * rows * yuv_bytes]);
            let is_converted = Conversion {
                input: &input,
                input_origins: [0, rgb_bytes, 2 * rgb_bytes],
                step: 3 * rgb_bytes as i32,
                stride: (3 * width * rgb_bytes) as i32,
                rgb_depth,
                yuv_depth,
                size: (width as i32, height as i32),
                matrix,
                transfer,
            }
            .run(
                &mut planes,
                &Layout {
                    origins: [0; 3],
                    strides: sizes.map(|(row, _)| (row * yuv_bytes) as i32),
                },
            );
            assert!(is_converted, "{width}x{height}, matrix {matrix}");
            result = hash(result, &planes);
        }
    }
    result
}

/// These two transfer functions do not depend on the math library of the system.
#[test]
fn conversions_are_as_in_c() {
    const LINEAR: [u64; 12] = [
        0xfaa8_3312_6f01_f933,
        0x15dd_5497_c836_75e0,
        0x705f_bd28_7d68_9c29,
        0x3677_945c_08b1_af5e,
        0x9d5a_9753_2fe7_bfca,
        0x8a6d_99d2_223b_d12e,
        0x4dfc_c32b_c71c_d47a,
        0x9015_8ff9_fb7d_7b67,
        0xcba0_a3aa_0643_bd2f,
        0x4a0f_0fdd_3c67_d6c7,
        0xf450_5b74_89cb_23c7,
        0x0850_5f68_12bb_13e5,
    ];
    const SRGB: [u64; 12] = [
        0x66ab_5fe8_a4ca_7c06,
        0x644a_bbd7_8d44_cf58,
        0xa289_2cfc_6405_9953,
        0xaffb_137a_e37c_215a,
        0x169a_eace_a913_d6f9,
        0xb176_8258_60d5_d8aa,
        0x0992_d664_00d3_1c9a,
        0x7374_4fdb_d16c_e8e3,
        0x74d7_a2a0_1c96_bda7,
        0x7795_f448_c078_32b8,
        0x86c2_09f6_52c5_8ed7,
        0x04a2_cdf2_319a_4771,
    ];
    for (transfer, expected) in [(8, LINEAR), (13, SRGB)] {
        let hashes = RGB_DEPTHS.map(|rgb| YUV_DEPTHS.map(|yuv| (rgb, yuv)));
        for ((rgb, yuv), expected) in hashes.into_iter().flatten().zip(expected) {
            let hash = hash_of_conversions(rgb, yuv, transfer);
            assert_eq!(
                hash, expected,
                "transfer {transfer}, {rgb} to {yuv} bits: {hash:#x}"
            );
        }
    }
}

/// With overflow checks, this also shows that no sum is too large.
#[test]
fn every_transfer_function_converts() {
    for transfer in (1..=18).filter(|transfer| ![2, 3].contains(transfer)) {
        for rgb in RGB_DEPTHS {
            for yuv in YUV_DEPTHS {
                hash_of_conversions(rgb, yuv, transfer);
            }
        }
    }
}

#[test]
fn rows_and_pixels_can_go_backward() {
    for (index, expected) in LAYOUT_HASHES.into_iter().enumerate() {
        assert_eq!(signed_layout(index), expected, "layout {index}");
    }
}

#[test]
fn arguments_that_are_not_valid_change_nothing() {
    let input = bytes(&[0x1234; 64]);
    // Step and stride of RGB, its depth, the strides of Y, U and V, their depth, and the size
    for (what, step, stride, rgb_depth, strides, yuv_depth, size) in [
        ("no width", 6, 18, 16, [10, 8, 8], 10, (0, 3)),
        ("negative height", 6, 18, 16, [10, 8, 8], 10, (3, -1)),
        ("largest width", 6, 18, 16, [10, 8, 8], 10, (i32::MAX, 3)),
        ("depth of RGB", 6, 18, 9, [10, 8, 8], 10, (3, 3)),
        ("depth of YUV", 6, 18, 16, [10, 8, 8], 9, (3, 3)),
        ("odd step", 3, 18, 16, [10, 8, 8], 10, (3, 3)),
        ("odd stride of RGB", 6, 17, 16, [10, 8, 8], 10, (3, 3)),
        ("odd stride of Y", 6, 18, 16, [9, 8, 8], 10, (3, 3)),
        ("odd stride of U", 6, 18, 16, [10, 7, 8], 10, (3, 3)),
        ("odd stride of V", 6, 18, 16, [10, 8, 7], 10, (3, 3)),
    ] {
        let mut planes = [64, 32, 32].map(|size| vec![0xa5; size]);
        let is_converted = Conversion {
            input: &input,
            input_origins: [0, 2, 4],
            step,
            stride,
            rgb_depth,
            yuv_depth,
            size,
            matrix: 0,
            transfer: 13,
        }
        .run(
            &mut planes,
            &Layout {
                origins: [0; 3],
                strides,
            },
        );
        assert!(!is_converted, "{what}");
        assert!(planes.iter().flatten().all(|byte| *byte == 0xa5), "{what}");
    }
}
