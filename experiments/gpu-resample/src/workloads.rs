//! Deterministic synthetic RGBA8 test images and workload definitions for
//! issue #63.

/// Standard single-target benchmark geometries requested by issue #63.
#[derive(Clone, Copy, Debug)]
pub struct SingleWorkload {
    pub name: &'static str,
    pub src_w: u32,
    pub src_h: u32,
    pub out_w: u32,
    pub out_h: u32,
}

pub const SINGLE_WORKLOADS: &[SingleWorkload] = &[
    SingleWorkload {
        name: "1mp_1200x800_to_600x400",
        src_w: 1200,
        src_h: 800,
        out_w: 600,
        out_h: 400,
    },
    SingleWorkload {
        name: "12mp_4000x3000_to_1600x1200",
        src_w: 4000,
        src_h: 3000,
        out_w: 1600,
        out_h: 1200,
    },
    SingleWorkload {
        name: "42mp_7952x5304_to_1600x1067",
        src_w: 7952,
        src_h: 5304,
        out_w: 1600,
        out_h: 1067,
    },
    SingleWorkload {
        name: "42mp_7952x5304_to_3840x2561",
        src_w: 7952,
        src_h: 5304,
        out_w: 3840,
        out_h: 2561,
    },
];

/// Multi-target batch workloads: 1 uploaded source resized to 4 responsive target
/// sizes (amortizing host->GPU upload across 4 targets).
#[derive(Clone, Copy, Debug)]
pub struct BatchWorkload {
    pub name: &'static str,
    pub src_w: u32,
    pub src_h: u32,
    pub targets: &'static [(u32, u32)],
}

pub const BATCH_WORKLOADS: &[BatchWorkload] = &[
    BatchWorkload {
        name: "12mp_4targets",
        src_w: 4000,
        src_h: 3000,
        targets: &[(2400, 1800), (1600, 1200), (800, 600), (400, 300)],
    },
    BatchWorkload {
        name: "42mp_4targets",
        src_w: 7952,
        src_h: 5304,
        targets: &[(3840, 2561), (1600, 1067), (800, 534), (400, 267)],
    },
];

#[inline]
fn hash_u32(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb_352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846c_a68b);
    x ^= x >> 16;
    x
}

/// Generate a realistic deterministic RGBA8 test image combining smooth
/// gradients, high-contrast sharp edges (which exercise Lanczos3 negative
/// lobes and ringing), fine deterministic hash texture, semi-transparent
/// alpha gradients, and a fully transparent corner block (testing ADR-0014
/// premultiplication and transparent-black output).
pub fn generate_photo_rgba(width: u32, height: u32) -> Vec<u8> {
    let mut out = vec![0_u8; (width as usize) * (height as usize) * 4];
    let w_f = width.max(1) as f32;
    let h_f = height.max(1) as f32;

    for y in 0..height {
        let ny = y as f32 / h_f;
        let row_off = (y as usize) * (width as usize) * 4;
        for x in 0..width {
            let nx = x as f32 / w_f;
            let h = hash_u32(x.wrapping_mul(374_761_393) ^ y.wrapping_mul(668_265_263));
            let noise = ((h & 0x1F) as i32) - 16;

            // High-contrast vertical & diagonal stripes to trigger Lanczos3 overshoot.
            let stripe = if ((x / 17) + (y / 29)) % 7 == 0 {
                235_i32
            } else {
                0_i32
            };

            let base_r = (nx * 220.0 + (ny * 4.0 * std::f32::consts::TAU).sin() * 25.0) as i32;
            let base_g = (ny * 220.0 + (nx * 6.0 * std::f32::consts::TAU).cos() * 25.0) as i32;
            let base_b = (((nx + ny) * 0.5) * 210.0) as i32;

            let r = (base_r.max(stripe) + noise).clamp(0, 255) as u8;
            let g = (base_g + (stripe / 3) + noise).clamp(0, 255) as u8;
            let b = (base_b + (255 - stripe) / 4 + noise).clamp(0, 255) as u8;

            // Mix opaque center, semi-transparent edges, and zero-alpha patch
            // with nonzero RGB behind alpha == 0 to verify premultiply isolation.
            let a = if x < width / 16 && y < height / 16 {
                0_u8
            } else if x > width * 7 / 8 {
                (((y * 255) / height.max(1)) as u8).max(1)
            } else {
                255_u8
            };

            let p = row_off + (x as usize) * 4;
            out[p] = r;
            out[p + 1] = g;
            out[p + 2] = b;
            out[p + 3] = a;
        }
    }
    out
}

/// Dark-end stress image (sRGB codes 0..=24, linear light `[0, 0.0094]`):
/// exposes `f16` 11-bit mantissa quantization failures under ADR-0021.
pub fn generate_dark_noise_rgba(width: u32, height: u32) -> Vec<u8> {
    let mut out = vec![0_u8; (width as usize) * (height as usize) * 4];
    for y in 0..height {
        let row_off = (y as usize) * (width as usize) * 4;
        for x in 0..width {
            let h = hash_u32(x.wrapping_mul(2_246_822_519) ^ y.wrapping_mul(3_266_489_917));
            let p = row_off + (x as usize) * 4;
            out[p] = (h % 25) as u8;
            out[p + 1] = ((h >> 8) % 25) as u8;
            out[p + 2] = ((h >> 16) % 25) as u8;
            out[p + 3] = 255;
        }
    }
    out
}

/// Smooth full-range gradient with low-alpha ramp (tie-prone + unpremultiply
/// amplification stress test for ADR-0021 `f16` evaluation).
pub fn generate_low_alpha_gradient_rgba(width: u32, height: u32) -> Vec<u8> {
    let mut out = vec![0_u8; (width as usize) * (height as usize) * 4];
    for y in 0..height {
        let row_off = (y as usize) * (width as usize) * 4;
        for x in 0..width {
            let p = row_off + (x as usize) * 4;
            out[p] = ((x * 255) / width.max(1)) as u8;
            out[p + 1] = ((y * 255) / height.max(1)) as u8;
            out[p + 2] = (((x + y) * 255) / (width + height).max(1)) as u8;
            // Alpha spans 0..=32 across the height so premultiplied RGB values
            // become very small (`~1e-5` to `1e-2`), stressing f16 precision.
            out[p + 3] = ((y * 32) / height.max(1)) as u8;
        }
    }
    out
}

/// Full-range RGBA noise with mixed zero, low (1..=32), and opaque alpha
/// (matching ADR-0021's RGBA noise input class).
pub fn generate_alpha_noise_rgba(width: u32, height: u32) -> Vec<u8> {
    let mut out = vec![0_u8; (width as usize) * (height as usize) * 4];
    for y in 0..height {
        let row_off = (y as usize) * (width as usize) * 4;
        for x in 0..width {
            let h1 = hash_u32(x.wrapping_mul(1_597_334_677) ^ y.wrapping_mul(3_812_015_801));
            let h2 = hash_u32(h1 ^ 0x9e37_79b9);
            let p = row_off + (x as usize) * 4;
            out[p] = (h1 & 0xFF) as u8;
            out[p + 1] = ((h1 >> 8) & 0xFF) as u8;
            out[p + 2] = ((h1 >> 16) & 0xFF) as u8;
            out[p + 3] = match (h2 >> 24) & 3 {
                0 => 0,
                1 => ((h2 & 0x1F) as u8).max(1),
                _ => (h2 & 0xFF) as u8,
            };
        }
    }
    out
}

/// High-contrast 1-pixel checkerboard (triggers maximum Lanczos3 ringing
/// outside `[0, 1]`, testing no-intermediate-clamp behavior).
pub fn generate_checkerboard_rgba(width: u32, height: u32) -> Vec<u8> {
    let mut out = vec![0_u8; (width as usize) * (height as usize) * 4];
    for y in 0..height {
        let row_off = (y as usize) * (width as usize) * 4;
        for x in 0..width {
            let v = if (x ^ y) & 1 == 0 { 255_u8 } else { 0_u8 };
            let p = row_off + (x as usize) * 4;
            out[p] = v;
            out[p + 1] = 255 - v;
            out[p + 2] = v;
            out[p + 3] = 255;
        }
    }
    out
}
