//! Microbenchmark for `ferrisma-libjxl`'s translated `skcms` engine (HSW vs SKX).
//!
//! Run default (HSW on AVX2/AVX-512):
//!   cargo run --release -p ferrisma-libjxl --example bench_skcms
//! Run SKX opt-in (AVX-512 on SKX-capable x86-64):
//!   cargo run --release -p ferrisma-libjxl --features skcms-skx --example bench_skcms

use std::hint::black_box;
use std::mem::MaybeUninit;
use std::time::Instant;

use jxl::skcms::matrix::Matrix3x3;
use jxl::skcms::profile::{self, IccProfile};
use jxl::skcms::transform;
use jxl::skcms::transform_types::{AlphaFormat, PixelFormat};

const WIDTH: usize = 4032;
const HEIGHT: usize = 3024;
const PIXELS: usize = WIDTH * HEIGHT;

// Display P3 D50-adapted toXYZD50 matrix (ICC / Apple Display P3).
static DISPLAY_P3_TO_XYZD50: Matrix3x3 = Matrix3x3 {
    vals: [
        [0.515_121_46, 0.291_976_93, 0.157_104_49],
        [0.241_195_68, 0.692_245_5, 0.066_574_1],
        [-0.001_052_86, 0.041_885_38, 0.784_072_9],
    ],
};

fn fnv1a64(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in bytes {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    hash
}

fn make_display_p3_profile() -> IccProfile {
    let mut p = MaybeUninit::<IccProfile>::zeroed();
    // SAFETY: `init`, `set_transfer_function`, and `set_xyz_d50` initialize an
    // sRGB-like matrix+TRC `IccProfile` in-place.
    unsafe {
        let ptr = p.as_mut_ptr();
        profile::init(ptr);
        profile::set_transfer_function(ptr, profile::srgb_transfer_function());
        profile::set_xyz_d50(ptr, &raw const DISPLAY_P3_TO_XYZD50);
        p.assume_init()
    }
}

fn main() {
    let reps: usize = std::env::args()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(5);
    let mode = if cfg!(feature = "skcms-skx") {
        "skcms-skx"
    } else {
        "skcms-default"
    };
    let p3 = make_display_p3_profile();
    let srgb = profile::srgb_profile();

    // Case 1: RGB_fff -> RGB_fff (Display P3 -> sRGB, 12.2 MP)
    let src_f32: Vec<f32> = (0..PIXELS * 3)
        .map(|i| ((i.wrapping_mul(2654435761) >> 16) & 0x3ff) as f32 / 1023.0)
        .collect();
    let mut dst_f32 = vec![0.0_f32; PIXELS * 3];

    // Case 2: RGBA_8888 -> RGBA_8888 (Display P3 -> sRGB, 12.2 MP)
    let src_u8: Vec<u8> = (0..PIXELS * 4)
        .map(|i| ((i.wrapping_mul(1664525).wrapping_add(1013904223) >> 16) & 0xff) as u8)
        .collect();
    let mut dst_u8 = vec![0_u8; PIXELS * 4];

    // Case 3: RGB_fff -> RGBA_8888 (Display P3 -> sRGB, 12.2 MP)
    let mut dst_f32_to_u8 = vec![0_u8; PIXELS * 4];

    let run = |label: &str, mut f: Box<dyn FnMut() -> u64>| {
        // 1 warmup + reps timed
        let _ = f();
        let mut times = Vec::with_capacity(reps);
        let mut hash = 0_u64;
        for _ in 0..reps {
            let t0 = Instant::now();
            hash = black_box(f());
            times.push(t0.elapsed().as_secs_f64() * 1e3);
        }
        times.sort_by(f64::total_cmp);
        let median = times[times.len() / 2];
        println!(
            "skcms mode={mode} case={label} pixels={PIXELS} median_ms={median:.3} min_ms={:.3} hash={hash:016x}",
            times[0]
        );
    };

    run(
        "p3_to_srgb_fff_to_fff",
        Box::new(|| {
            // SAFETY: buffers have exact length PIXELS * 3 f32s; profiles are valid.
            let ok = unsafe {
                transform::transform(
                    src_f32.as_ptr().cast::<u8>(),
                    PixelFormat::RGB_fff,
                    AlphaFormat::Opaque,
                    &raw const p3,
                    dst_f32.as_mut_ptr().cast::<u8>(),
                    PixelFormat::RGB_fff,
                    AlphaFormat::Opaque,
                    srgb,
                    PIXELS,
                )
            };
            assert!(ok);
            // SAFETY: `dst_f32` is initialized f32 slice, reinterpreted as bytes for hashing.
            let bytes = unsafe {
                std::slice::from_raw_parts(dst_f32.as_ptr().cast::<u8>(), dst_f32.len() * 4)
            };
            fnv1a64(bytes)
        }),
    );

    run(
        "p3_to_srgb_8888_to_8888",
        Box::new(|| {
            // SAFETY: buffers have exact length PIXELS * 4 u8s; profiles are valid.
            let ok = unsafe {
                transform::transform(
                    src_u8.as_ptr(),
                    PixelFormat::RGBA_8888,
                    AlphaFormat::Unpremul,
                    &raw const p3,
                    dst_u8.as_mut_ptr(),
                    PixelFormat::RGBA_8888,
                    AlphaFormat::Unpremul,
                    srgb,
                    PIXELS,
                )
            };
            assert!(ok);
            fnv1a64(&dst_u8)
        }),
    );

    run(
        "p3_to_srgb_fff_to_8888",
        Box::new(|| {
            // SAFETY: buffers have exact lengths; profiles are valid.
            let ok = unsafe {
                transform::transform(
                    src_f32.as_ptr().cast::<u8>(),
                    PixelFormat::RGB_fff,
                    AlphaFormat::Opaque,
                    &raw const p3,
                    dst_f32_to_u8.as_mut_ptr(),
                    PixelFormat::RGBA_8888,
                    AlphaFormat::Opaque,
                    srgb,
                    PIXELS,
                )
            };
            assert!(ok);
            fnv1a64(&dst_f32_to_u8)
        }),
    );
}
