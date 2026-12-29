//! WP13 differential test: the simple encoding API (`Encode`, `WebPEncodeRGB`,
//! `WebPEncodeBGR`, `WebPEncodeRGBA`, `WebPEncodeBGRA` and the four
//! `WebPEncodeLossless*` functions of `src/enc/picture_enc.c`) through the Rust
//! translation against the C library, with the `simple` command of the probe
//! `tools/oracle/probes/wp13/api.c`. The rows come from the probe's xorshift32
//! generator, which `fill` reproduces. Compared: the returned size, whether the
//! output was written (C writes `NULL` on failure and leaves it untouched when
//! the configuration fails), and the bytes. Negative strides and `NULL`
//! arguments exist only at a C ABI (retired in WebP ADR 0004). Excluded
//! (undefined behavior in C): `WebPEncodeLosslessRGBA` on rows whose starts are not
//! aligned for `uint32_t`.

#[path = "support/oracle.rs"]
mod oracle;

use oracle::{Fields, Oracle};
use webp::enc::picture_enc::{
    webp_encode_bgr, webp_encode_bgra, webp_encode_lossless_bgr, webp_encode_lossless_bgra,
    webp_encode_lossless_rgb, webp_encode_lossless_rgba, webp_encode_rgb, webp_encode_rgba,
};
use webp::webp::encode::{WebPConfig, WebPPreset, webp_config_preset};

/// The probe's `Fill`: xorshift32 bytes, with the fourth byte of each pixel
/// forced by `amode`, or the repetitive opaque pattern of `amode` 3.
fn fill(size: usize, seed: u32, amode: i32) -> Vec<u8> {
    let mut s = seed | 1;
    (0..size)
        .map(|i| {
            if amode == 3 {
                let (p, row) = (i / 4, i / 4 / 61);
                return if i & 3 == 3 {
                    0xff
                } else {
                    (((p % 23) * 11 + (row % 7) * 5 + (seed as usize & 7) * (i & 3)) & 0xf8) as u8
                };
            }
            s ^= s << 13;
            s ^= s >> 17;
            s ^= s << 5;
            let mut byte = s as u8;
            if i & 3 == 3 {
                if amode == 1 {
                    byte = 0xff;
                }
                if amode == 2 {
                    byte = if byte & 0x10 != 0 { 0xff } else { 0 };
                }
            }
            byte
        })
        .collect()
}

type Lossy = fn(&[u8], i32, i32, i32, f32) -> Option<Vec<u8>>;
type Lossless = fn(&[u8], i32, i32, i32) -> Option<Vec<u8>>;

const LOSSY: [Lossy; 4] = [
    webp_encode_rgb,
    webp_encode_bgr,
    webp_encode_rgba,
    webp_encode_bgra,
];
const LOSSLESS: [Lossless; 4] = [
    webp_encode_lossless_rgb,
    webp_encode_lossless_bgr,
    webp_encode_lossless_rgba,
    webp_encode_lossless_bgra,
];

/// What the probe prints for one `simple` command, from the translation.
fn rust_simple(
    f: usize,
    w: i32,
    h: i32,
    stride: i32,
    quality: f32,
    seed: u32,
    amode: i32,
) -> Fields {
    let rows = h.max(1) as usize;
    let input = fill(rows * stride as usize + 64, seed, amode);
    let quality_used = if f < 4 { quality } else { 70.0 };
    let mut config = WebPConfig::default();
    let configured = webp_config_preset(&mut config, WebPPreset::WEBP_PRESET_DEFAULT, quality_used);
    let result = if f < 4 {
        LOSSY[f](&input, w, h, stride, quality)
    } else {
        LOSSLESS[f - 4](&input, w, h, stride)
    };
    let fields = Fields::new().with("cmd", "simple");
    match result {
        Some(bytes) => fields
            .with("size", bytes.len())
            .with("output", "set")
            .hex("out", &bytes),
        None => fields
            .with("size", 0)
            .with("output", if configured { "null" } else { "untouched" }),
    }
}

#[test]
fn simple_api_matches_the_c_functions() {
    let test = "simple_api_matches_the_c_functions";
    let Some(oracle) = Oracle::locate(test) else {
        return;
    };
    let mut commands = String::new();
    let mut expected = Fields::new();
    let mut seed = 0x1357_u32;
    for f in 0..8_usize {
        let step = if f % 4 < 2 { 3 } else { 4 };
        for (w, h) in [
            (1, 1),
            (2, 3),
            (7, 5),
            (16, 16),
            (33, 17),
            (64, 9),
            (0, 4),
            (5, 0),
        ] {
            let tight = step * w.max(1);
            for stride in [tight, tight + 3, tight - 1, 0] {
                for quality in [0.0_f32, 30.0, 75.0, 100.0, -0.5, 100.5] {
                    if f >= 4 && quality != 75.0 {
                        continue;
                    }
                    seed = seed.wrapping_mul(2_654_435_761).wrapping_add(17);
                    let amode = (seed >> 7) as i32 % 3;
                    let seed = seed >> 2;
                    // WebPEncodeLosslessRGBA loads rows whose starts are not
                    // aligned for uint32_t, which is undefined (excluded).
                    if f == 6 && h > 1 && stride % 4 != 0 {
                        continue;
                    }
                    commands.push_str(&format!(
                        "simple {f} {w} {h} {stride} {} {seed} {amode} 0\n",
                        quality.to_bits() as i32
                    ));
                    for (key, value) in rust_simple(f, w, h, stride, quality, seed, amode).0 {
                        expected.0.push((key, value));
                    }
                }
            }
        }
    }
    // Repetitive pictures, whose lossless encodings depend on the quality.
    for f in 0..8_usize {
        let step = if f % 4 < 2 { 3 } else { 4 };
        for (w, h) in [(61, 40), (128, 33), (200, 9)] {
            seed = seed.wrapping_mul(2_654_435_761).wrapping_add(17);
            let seed = seed >> 2;
            let stride = step * w;
            let quality = 75.0_f32.to_bits() as i32;
            commands.push_str(&format!(
                "simple {f} {w} {h} {stride} {quality} {seed} 3 0\n"
            ));
            for (key, value) in rust_simple(f, w, h, stride, 75.0, seed, 3).0 {
                expected.0.push((key, value));
            }
        }
    }
    let output = oracle
        .probe("wp13", "api")
        .run::<&str>(&[], commands.as_bytes());
    output.success();
    let c = output.fields();
    for (index, (a, b)) in c.0.iter().zip(&expected.0).enumerate() {
        assert_eq!(a, b, "{test}: line {index} differs");
    }
    assert_eq!(c.0.len(), expected.0.len(), "{test}: output lengths differ");
    let encoded =
        c.0.iter()
            .filter(|(k, v)| k == "output" && v == "set")
            .count();
    eprintln!(
        "{test}: {} calls, {encoded} encoded",
        commands.lines().count()
    );
}

/// SplitMix64 generator matching `Seq(0x13a1)` from the former `abi/tests/wp13_abi.rs`.
struct Seq(u64);

impl Seq {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    fn below(&mut self, bound: i64) -> i64 {
        (self.next() % bound as u64) as i64
    }
}

/// Replays one `simple` command with optional negative stride (reversing rows
/// for Rust's positive-stride slice API while matching C's pixel order).
fn rust_simple_signed(
    f: usize,
    w: i32,
    h: i32,
    stride: i32,
    quality: f32,
    seed: u32,
    amode: i32,
) -> Fields {
    let rows = h.max(1) as usize;
    let row = stride.unsigned_abs() as usize;
    let raw = fill(rows * row + 64, seed, amode);
    let (input, eff_stride) = if stride < 0 {
        let mut reversed = vec![0u8; rows * row];
        for y in 0..rows {
            let src_start = (rows - 1 - y) * row;
            reversed[y * row..(y + 1) * row].copy_from_slice(&raw[src_start..src_start + row]);
        }
        (reversed, row as i32)
    } else {
        (raw, stride)
    };
    let quality_used = if f < 4 { quality } else { 70.0 };
    let mut config = WebPConfig::default();
    let configured = webp_config_preset(&mut config, WebPPreset::WEBP_PRESET_DEFAULT, quality_used);
    let result = if f < 4 {
        LOSSY[f](&input, w, h, eff_stride, quality)
    } else {
        LOSSLESS[f - 4](&input, w, h, eff_stride)
    };
    let fields = Fields::new().with("cmd", "simple");
    match result {
        Some(bytes) => fields
            .with("size", bytes.len())
            .with("output", "set")
            .hex("out", &bytes),
        None => fields
            .with("size", 0)
            .with("output", if configured { "null" } else { "untouched" }),
    }
}

#[test]
fn simple_api_seeded_0x13a1_matches_c() {
    let test = "simple_api_seeded_0x13a1_matches_c";
    let Some(oracle) = Oracle::locate(test) else {
        return;
    };
    let mut commands = String::new();
    let mut expected = Fields::new();
    let mut seq = Seq(0x13a1);
    for f in 0..8_usize {
        let step = if f % 4 < 2 { 3 } else { 4 };
        for (w, h) in [(1, 1), (7, 5), (16, 16), (33, 17), (0, 4), (4, 0), (-3, 2)] {
            let tight = step * w.max(1);
            for stride in [tight, tight + 5, -tight, -(tight + 3), tight - 1, 0] {
                for quality in [0.0_f32, 75.0, 100.0, -1.0] {
                    if f >= 4 && quality != 75.0 {
                        continue;
                    }
                    let seed = seq.below(1 << 30) as u32;
                    let amode = seq.below(3) as i32;
                    if f == 6 && h > 1 && stride % 4 != 0 {
                        continue;
                    }
                    commands.push_str(&format!(
                        "simple {f} {w} {h} {stride} {} {seed} {amode} 0\n",
                        quality.to_bits() as i32
                    ));
                    expected
                        .0
                        .extend(rust_simple_signed(f, w, h, stride, quality, seed, amode).0);
                }
            }
        }
    }
    let output = oracle
        .probe("wp13", "api")
        .run::<&str>(&[], commands.as_bytes());
    output.success();
    let c = output.fields();
    for (index, (a, b)) in c.0.iter().zip(&expected.0).enumerate() {
        assert_eq!(a, b, "{test}: line {index} differs");
    }
    assert_eq!(c.0.len(), expected.0.len(), "{test}: output lengths differ");
    eprintln!("{test}: {} calls matched", commands.lines().count());
}
