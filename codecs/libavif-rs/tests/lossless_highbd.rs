//! Regression tests for 10-bit and 12-bit lossless AVIF encoding across speeds
//! 7–10 (issue #743, ADR-0041).
//!
//! At speed >= 8 (`use_nonrd_pick_mode = 1`), `av1_block_yrd` runs
//! `aom_fdct4x4` on `TX_4X4` blocks (all blocks in lossless mode). Every hash
//! below was recorded directly from the pinned unmodified C reference
//! (`libavif 1.4.2` + `libaom 3.15.2` with `-ffp-contract=off`):
//! - `c_scalar`: `AOM_TARGET_CPU=generic` (matches Rust under `AOM_SIMD_CAPS_MASK=0`)
//! - `c_neon`: `AOM_TARGET_CPU=arm64` NEON-only (matches Rust on `aarch64`)
//! - `c_x86`: `AOM_TARGET_CPU=x86_64` SSE4.1 and AVX2 (matches Rust on `x86_64`)
#![cfg(all(feature = "codec-aom-encode", feature = "codec-aom-decode"))]

use avif::safe::{
    Channel, Cicp, CodecChoice, Decoder, Encoder, Image, ImageRef, PixelFormat, RgbFormat,
    RgbImage, YuvRange,
};
use ferrisma_testkit::digest::sha256_hex;

struct Case {
    depth: u32,
    speed: i32,
    yuv444: bool,
    alpha: bool,
    c_scalar_sha256: &'static str,
    #[allow(dead_code)]
    c_neon_sha256: &'static str,
    #[allow(dead_code)]
    c_x86_sha256: &'static str,
}

const CASES: &[Case] = &[
    Case {
        depth: 10,
        speed: 7,
        yuv444: true,
        alpha: false,
        c_scalar_sha256: "db9b261891e0e2207668981392a97f5f844d3c93c17caa48a7d2f0438a0219b4",
        c_neon_sha256: "db9b261891e0e2207668981392a97f5f844d3c93c17caa48a7d2f0438a0219b4",
        c_x86_sha256: "db9b261891e0e2207668981392a97f5f844d3c93c17caa48a7d2f0438a0219b4",
    },
    Case {
        depth: 10,
        speed: 7,
        yuv444: false,
        alpha: false,
        c_scalar_sha256: "5f48e4fc8855cea396a34fe263e0d62a1d93b2d30fb67b6aa94afde88ec83506",
        c_neon_sha256: "5f48e4fc8855cea396a34fe263e0d62a1d93b2d30fb67b6aa94afde88ec83506",
        c_x86_sha256: "5f48e4fc8855cea396a34fe263e0d62a1d93b2d30fb67b6aa94afde88ec83506",
    },
    Case {
        depth: 10,
        speed: 7,
        yuv444: true,
        alpha: true,
        c_scalar_sha256: "19e55f3bd973494bcad76a10bb7de2c9267cabefadb1b0d8239eeeab84152f5b",
        c_neon_sha256: "19e55f3bd973494bcad76a10bb7de2c9267cabefadb1b0d8239eeeab84152f5b",
        c_x86_sha256: "19e55f3bd973494bcad76a10bb7de2c9267cabefadb1b0d8239eeeab84152f5b",
    },
    Case {
        depth: 10,
        speed: 8,
        yuv444: true,
        alpha: false,
        c_scalar_sha256: "dbb009bd99788fc151a315d18b7d4bd6f28f1cd93d4f23a35a6e2625c73527f9",
        c_neon_sha256: "dbb009bd99788fc151a315d18b7d4bd6f28f1cd93d4f23a35a6e2625c73527f9",
        c_x86_sha256: "dbb009bd99788fc151a315d18b7d4bd6f28f1cd93d4f23a35a6e2625c73527f9",
    },
    Case {
        depth: 10,
        speed: 8,
        yuv444: false,
        alpha: false,
        c_scalar_sha256: "23e03ac20efdf1292b0d156f2bb1f08e3b576224ec6ac322782786dbf8b87bb7",
        c_neon_sha256: "23e03ac20efdf1292b0d156f2bb1f08e3b576224ec6ac322782786dbf8b87bb7",
        c_x86_sha256: "23e03ac20efdf1292b0d156f2bb1f08e3b576224ec6ac322782786dbf8b87bb7",
    },
    Case {
        depth: 10,
        speed: 8,
        yuv444: true,
        alpha: true,
        c_scalar_sha256: "3e5f3c727046e08bb4839b2ab3da956e7f75b974b332467712e08f837e88fbb8",
        c_neon_sha256: "3e5f3c727046e08bb4839b2ab3da956e7f75b974b332467712e08f837e88fbb8",
        c_x86_sha256: "3e5f3c727046e08bb4839b2ab3da956e7f75b974b332467712e08f837e88fbb8",
    },
    Case {
        depth: 10,
        speed: 9,
        yuv444: true,
        alpha: false,
        c_scalar_sha256: "368bb10c05e05f12761cb24d5fa3646dcca4cb9a9613ffc194a1b7590bc0ed38",
        c_neon_sha256: "368bb10c05e05f12761cb24d5fa3646dcca4cb9a9613ffc194a1b7590bc0ed38",
        c_x86_sha256: "368bb10c05e05f12761cb24d5fa3646dcca4cb9a9613ffc194a1b7590bc0ed38",
    },
    Case {
        depth: 10,
        speed: 9,
        yuv444: false,
        alpha: false,
        c_scalar_sha256: "7565dca5d26be7e210dc1070a6996c4aed3d2f14b176979fce0a5f6a66c12eb3",
        c_neon_sha256: "7565dca5d26be7e210dc1070a6996c4aed3d2f14b176979fce0a5f6a66c12eb3",
        c_x86_sha256: "7565dca5d26be7e210dc1070a6996c4aed3d2f14b176979fce0a5f6a66c12eb3",
    },
    Case {
        depth: 10,
        speed: 9,
        yuv444: true,
        alpha: true,
        c_scalar_sha256: "697e86bc7a650db63635eeea8d9fa6740af534a6eadba67907911031133f65b9",
        c_neon_sha256: "cb355ed8cd9aec4e01ceac5a2e8cb8822bf6e6393e802f36a9b92b462b14ce72",
        c_x86_sha256: "d3606afd3834d29a876001828b794144c16287836ade35b1c2a125b4d4d92e96",
    },
    Case {
        depth: 10,
        speed: 10,
        yuv444: true,
        alpha: false,
        c_scalar_sha256: "368bb10c05e05f12761cb24d5fa3646dcca4cb9a9613ffc194a1b7590bc0ed38",
        c_neon_sha256: "368bb10c05e05f12761cb24d5fa3646dcca4cb9a9613ffc194a1b7590bc0ed38",
        c_x86_sha256: "368bb10c05e05f12761cb24d5fa3646dcca4cb9a9613ffc194a1b7590bc0ed38",
    },
    Case {
        depth: 10,
        speed: 10,
        yuv444: false,
        alpha: false,
        c_scalar_sha256: "7565dca5d26be7e210dc1070a6996c4aed3d2f14b176979fce0a5f6a66c12eb3",
        c_neon_sha256: "7565dca5d26be7e210dc1070a6996c4aed3d2f14b176979fce0a5f6a66c12eb3",
        c_x86_sha256: "7565dca5d26be7e210dc1070a6996c4aed3d2f14b176979fce0a5f6a66c12eb3",
    },
    Case {
        depth: 10,
        speed: 10,
        yuv444: true,
        alpha: true,
        c_scalar_sha256: "697e86bc7a650db63635eeea8d9fa6740af534a6eadba67907911031133f65b9",
        c_neon_sha256: "cb355ed8cd9aec4e01ceac5a2e8cb8822bf6e6393e802f36a9b92b462b14ce72",
        c_x86_sha256: "d3606afd3834d29a876001828b794144c16287836ade35b1c2a125b4d4d92e96",
    },
    Case {
        depth: 12,
        speed: 7,
        yuv444: true,
        alpha: false,
        c_scalar_sha256: "6ccf59b1b2b596f0d898d1a1fa770db7410df914b4a605d787929a803c788de8",
        c_neon_sha256: "6ccf59b1b2b596f0d898d1a1fa770db7410df914b4a605d787929a803c788de8",
        c_x86_sha256: "6ccf59b1b2b596f0d898d1a1fa770db7410df914b4a605d787929a803c788de8",
    },
    Case {
        depth: 12,
        speed: 7,
        yuv444: false,
        alpha: false,
        c_scalar_sha256: "c80f19923d3223e62aac46e606367d8d01eff375d02b833a7444363087054dde",
        c_neon_sha256: "c80f19923d3223e62aac46e606367d8d01eff375d02b833a7444363087054dde",
        c_x86_sha256: "c80f19923d3223e62aac46e606367d8d01eff375d02b833a7444363087054dde",
    },
    Case {
        depth: 12,
        speed: 7,
        yuv444: true,
        alpha: true,
        c_scalar_sha256: "262947f8be71d8346e7ef22fea8a0be1f1894d3231c04c14dbe6c425ebaab657",
        c_neon_sha256: "262947f8be71d8346e7ef22fea8a0be1f1894d3231c04c14dbe6c425ebaab657",
        c_x86_sha256: "262947f8be71d8346e7ef22fea8a0be1f1894d3231c04c14dbe6c425ebaab657",
    },
    Case {
        depth: 12,
        speed: 8,
        yuv444: true,
        alpha: false,
        c_scalar_sha256: "59c6fd596ac40fcecb44c82e00cd7d5b1e10243b57f0acb027e34a319eb88810",
        c_neon_sha256: "59c6fd596ac40fcecb44c82e00cd7d5b1e10243b57f0acb027e34a319eb88810",
        c_x86_sha256: "70f202dd208e62a7eede63c2e566c5b17f51a551cb37dcf917a32fa99e4e9089",
    },
    Case {
        depth: 12,
        speed: 8,
        yuv444: false,
        alpha: false,
        c_scalar_sha256: "deffe261c675ac0cb4df9ddedc82e423748087faa7d5356dcaf67906bb7c0c85",
        c_neon_sha256: "deffe261c675ac0cb4df9ddedc82e423748087faa7d5356dcaf67906bb7c0c85",
        c_x86_sha256: "d1b718cc2b3903ff4594e0567c0bc50ce7c906ea9b9986b5b42e0fb103bc1bcd",
    },
    Case {
        depth: 12,
        speed: 8,
        yuv444: true,
        alpha: true,
        c_scalar_sha256: "e6d4685a3b91d4660fb843a7e967e31ecb9794ce2cc18684e5326774c16afb52",
        c_neon_sha256: "e6d4685a3b91d4660fb843a7e967e31ecb9794ce2cc18684e5326774c16afb52",
        c_x86_sha256: "c31f7444e3fb85a716b56a163fc6c3bea9e1e6feb3eda6b950b53a95d9afd618",
    },
    Case {
        depth: 12,
        speed: 9,
        yuv444: true,
        alpha: false,
        c_scalar_sha256: "6f6b3648893474bc7f21f28bbb6c9c49522bbe7972ba911378253973420378ea",
        c_neon_sha256: "64f413a8f55761e22f350ca891e5d8c8d8c79a8ca2994e981e1b76c28da2d339",
        c_x86_sha256: "59febe23726ea61452fcba03f146df3d72c276d5ac7ab4225a323f0d03f337db",
    },
    Case {
        depth: 12,
        speed: 9,
        yuv444: false,
        alpha: false,
        c_scalar_sha256: "b54d9986b2e639f4c772fe7ad9d7fa8fd98b04490de0d3cc56ea328de7ff42ca",
        c_neon_sha256: "216fb653ce4fa741daecd78b922c099d73a5af2cf88647b016160652a8fcb987",
        c_x86_sha256: "642caeaf8fff339b3e4fb0752a1e36bdbbeac66b3bbfa551b4b820a61cc4402a",
    },
    Case {
        depth: 12,
        speed: 9,
        yuv444: true,
        alpha: true,
        c_scalar_sha256: "0623e91b8955d592bf815b27310e7faead112f3553dad8722d5a42d53276ca9d",
        c_neon_sha256: "b29d4b0b20e9007d7940450ef22fa0f0c36db8fac75eb4a8a4e8296084f6efc1",
        c_x86_sha256: "ec6cf260cf04f25cc656a4b9fe30f74e1b3f7513febacac0d760d6cc3895bd56",
    },
    Case {
        depth: 12,
        speed: 10,
        yuv444: true,
        alpha: false,
        c_scalar_sha256: "6f6b3648893474bc7f21f28bbb6c9c49522bbe7972ba911378253973420378ea",
        c_neon_sha256: "64f413a8f55761e22f350ca891e5d8c8d8c79a8ca2994e981e1b76c28da2d339",
        c_x86_sha256: "59febe23726ea61452fcba03f146df3d72c276d5ac7ab4225a323f0d03f337db",
    },
    Case {
        depth: 12,
        speed: 10,
        yuv444: false,
        alpha: false,
        c_scalar_sha256: "b54d9986b2e639f4c772fe7ad9d7fa8fd98b04490de0d3cc56ea328de7ff42ca",
        c_neon_sha256: "216fb653ce4fa741daecd78b922c099d73a5af2cf88647b016160652a8fcb987",
        c_x86_sha256: "642caeaf8fff339b3e4fb0752a1e36bdbbeac66b3bbfa551b4b820a61cc4402a",
    },
    Case {
        depth: 12,
        speed: 10,
        yuv444: true,
        alpha: true,
        c_scalar_sha256: "0623e91b8955d592bf815b27310e7faead112f3553dad8722d5a42d53276ca9d",
        c_neon_sha256: "b29d4b0b20e9007d7940450ef22fa0f0c36db8fac75eb4a8a4e8296084f6efc1",
        c_x86_sha256: "ec6cf260cf04f25cc656a4b9fe30f74e1b3f7513febacac0d760d6cc3895bd56",
    },
];

fn synthetic_64x64_pixels(alpha: bool) -> Vec<u8> {
    let mut pixels = Vec::with_capacity(64 * 64 * if alpha { 4 } else { 3 });
    for y in 0u32..64 {
        for x in 0u32..64 {
            let (r, g, b) = if y < 16 {
                let hi = ((x >> 1) ^ (y >> 1)) & 1;
                (
                    if hi != 0 { 255u8 } else { 0u8 },
                    (x * 4) as u8,
                    255u8.wrapping_sub((y * 16) as u8),
                )
            } else if y < 32 {
                (
                    if x % 4 < 2 { 255 } else { 0 },
                    if y % 4 < 2 { 255 } else { 0 },
                    ((x * 13 + y * 29) ^ (x * y)) as u8,
                )
            } else if y < 48 {
                let v = (x.wrapping_mul(73_856_093))
                    ^ (y.wrapping_mul(19_349_663))
                    ^ ((x + y).wrapping_mul(83_492_791));
                ((v >> 16) as u8, (v >> 8) as u8, v as u8)
            } else {
                (
                    if x == 0 || x == 63 || y == 63 {
                        255
                    } else {
                        128
                    },
                    if x == 32 || y == 56 { 0 } else { 255 },
                    ((x * 7) ^ (y * 11)) as u8,
                )
            };
            pixels.push(r);
            pixels.push(g);
            pixels.push(b);
            if alpha {
                let a = if (x + y) % 5 != 0 { 255 } else { (x * 4) as u8 };
                pixels.push(a);
            }
        }
    }
    pixels
}

fn assert_planes_identical(expected: ImageRef<'_>, decoded: ImageRef<'_>, case: &Case) {
    assert_eq!(decoded.width(), expected.width());
    assert_eq!(decoded.height(), expected.height());
    assert_eq!(decoded.depth(), expected.depth());
    let channels: &[Channel] = if case.alpha {
        &[Channel::Y, Channel::U, Channel::V, Channel::A]
    } else {
        &[Channel::Y, Channel::U, Channel::V]
    };
    for &channel in channels {
        let w = expected.plane_width(channel);
        let h = expected.plane_height(channel);
        assert_eq!(decoded.plane_width(channel), w);
        assert_eq!(decoded.plane_height(channel), h);
        for y in 0..h {
            let er = expected
                .plane_row_u16(channel, y)
                .expect("expected 16-bit row");
            let dr = decoded
                .plane_row_u16(channel, y)
                .expect("decoded 16-bit row");
            assert_eq!(
                dr, er,
                "lossless sample mismatch on {channel:?} row {y} (depth={} speed={} 444={} alpha={})",
                case.depth, case.speed, case.yuv444, case.alpha
            );
        }
    }
}

fn run_matrix(expect_scalar: bool) {
    for case in CASES {
        let pixels = synthetic_64x64_pixels(case.alpha);
        let format = if case.yuv444 {
            PixelFormat::Yuv444
        } else {
            PixelFormat::Yuv420
        };
        let (rgb_format, row_bytes) = if case.alpha {
            (RgbFormat::Rgba, 64 * 4)
        } else {
            (RgbFormat::Rgb, 64 * 3)
        };
        let mut image = Image::new(64, 64, case.depth, format).expect("image");
        image.set_cicp(Cicp::SRGB).set_yuv_range(YuvRange::Full);
        let rgb = RgbImage::from_borrowed_u8(64, 64, rgb_format, &pixels, row_bytes).expect("rgb");
        image.from_rgb(&rgb).expect("rgb to yuv");

        let mut encoder = Encoder::new().expect("encoder");
        encoder
            .set_max_threads(1)
            .set_auto_tiling(false)
            .set_speed(case.speed)
            .and_then(|e| e.set_quality(100))
            .and_then(|e| e.set_quality_alpha(100))
            .expect("settings");
        let encoded = encoder.write(&image).expect("encode");

        let actual_sha = sha256_hex(&encoded);
        let expected_sha = if expect_scalar {
            case.c_scalar_sha256
        } else {
            #[cfg(target_arch = "aarch64")]
            {
                case.c_neon_sha256
            }
            #[cfg(target_arch = "x86_64")]
            {
                case.c_x86_sha256
            }
            #[cfg(not(any(target_arch = "aarch64", target_arch = "x86_64")))]
            {
                case.c_scalar_sha256
            }
        };
        assert_eq!(
            actual_sha, expected_sha,
            "AVIF bytes diverge from C libaom 3.15.2 (depth={} speed={} 444={} alpha={} scalar={})",
            case.depth, case.speed, case.yuv444, case.alpha, expect_scalar
        );

        let mut decoder = Decoder::new().expect("decoder");
        decoder.set_codec_choice(CodecChoice::Aom);
        let decoded = decoder.read_memory(&encoded).expect("decode");
        assert_planes_identical(image.as_ref(), decoded.as_ref(), case);
    }
}

fn parse_c_radix0(s: &str) -> u64 {
    let bytes = s.as_bytes();
    let mut i = 0;
    while i < bytes.len() && matches!(bytes[i], b' ' | b'\t' | b'\n' | b'\r' | 0x0b | 0x0c) {
        i += 1;
    }
    let mut neg = false;
    if i < bytes.len() {
        match bytes[i] {
            b'-' => {
                neg = true;
                i += 1;
            }
            b'+' => i += 1,
            _ => {}
        }
    }
    let radix: u32 =
        if i + 1 < bytes.len() && bytes[i] == b'0' && matches!(bytes[i + 1], b'x' | b'X') {
            i += 2;
            16
        } else if i < bytes.len() && bytes[i] == b'0' {
            8
        } else {
            10
        };
    let mut acc = 0u64;
    while i < bytes.len() {
        let digit = match bytes[i] {
            b'0'..=b'9' => (bytes[i] - b'0') as u32,
            b'a'..=b'f' => (bytes[i] - b'a' + 10) as u32,
            b'A'..=b'F' => (bytes[i] - b'A' + 10) as u32,
            _ => break,
        };
        if digit >= radix {
            break;
        }
        acc = acc
            .wrapping_mul(u64::from(radix))
            .wrapping_add(u64::from(digit));
        i += 1;
    }
    if neg {
        acc.wrapping_neg()
    } else {
        acc
    }
}

fn simd_disabled_by_env() -> bool {
    #[cfg(target_arch = "aarch64")]
    const CAP_BIT: u64 = 1 << 0; // HAS_NEON
    #[cfg(target_arch = "x86_64")]
    const CAP_BIT: u64 = 0x4; // HAS_SSE2
    #[cfg(not(any(target_arch = "aarch64", target_arch = "x86_64")))]
    const CAP_BIT: u64 = 0;

    if CAP_BIT == 0 {
        return true;
    }
    if let Some(v) = std::env::var("AOM_SIMD_CAPS")
        .ok()
        .filter(|s| !s.is_empty())
    {
        return (parse_c_radix0(&v) & CAP_BIT) == 0;
    }
    if let Some(v) = std::env::var("AOM_SIMD_CAPS_MASK")
        .ok()
        .filter(|s| !s.is_empty())
    {
        return (parse_c_radix0(&v) & CAP_BIT) == 0;
    }
    false
}

#[test]
fn lossless_10bit_and_12bit_speeds_7_to_10_match_c_simd_and_roundtrip() {
    run_matrix(simd_disabled_by_env());
}

#[test]
fn lossless_10bit_and_12bit_speeds_7_to_10_match_c_scalar_in_subprocess() {
    if std::env::var("FERRISMA_LOSSLESS_SCALAR_SUBPROCESS")
        .ok()
        .as_deref()
        == Some("1")
    {
        run_matrix(true);
        return;
    }
    let exe = std::env::current_exe().expect("current_exe");
    for (var, removed) in [
        ("AOM_SIMD_CAPS_MASK", "AOM_SIMD_CAPS"),
        ("AOM_SIMD_CAPS", "AOM_SIMD_CAPS_MASK"),
    ] {
        let status = std::process::Command::new(&exe)
            .arg("--exact")
            .arg("lossless_10bit_and_12bit_speeds_7_to_10_match_c_scalar_in_subprocess")
            .env("FERRISMA_LOSSLESS_SCALAR_SUBPROCESS", "1")
            .env(var, "0")
            .env_remove(removed)
            .status()
            .expect("spawn scalar subprocess");
        assert!(
            status.success(),
            "scalar lossless highbd check failed under {var}=0"
        );
    }
}
