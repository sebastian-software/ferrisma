// Regression tests for `aom_fdct4x4` NEON and SSE2 kernels and RTCD dispatch
// (issue #743, ADR-0041).
//
// In `av1_block_yrd` (used by `av1_nonrd_pick_intra_mode` at speed >= 8),
// `TX_4X4` blocks (all blocks in lossless mode) call `aom_fdct4x4` even on
// 10- and 12-bit frames. On 8-bit inputs (`[-255, 255]`), NEON and SSE2 are
// bit-identical to `aom_fdct4x4_c`. On 10- and 12-bit inputs, upstream
// `aom_fdct4x4_neon` and `aom_fdct4x4_sse2` compute in 16-bit vectors (which
// wrap/saturate differently from `aom_fdct4x4_c` and from each other), so
// ADR-0041 requires the port's SIMD kernels to reproduce those exact C SIMD
// outputs while keeping the scalar path (`AOM_SIMD_CAPS_MASK=0`) identical to
// `aom_fdct4x4_c`.
#![cfg(any(target_arch = "aarch64", target_arch = "x86_64"))]

#[cfg(target_arch = "aarch64")]
use aom::simd::aom_dsp__arm__hadamard_neon::aom_fdct4x4_neon;
#[cfg(target_arch = "x86_64")]
use aom::simd::aom_dsp__x86__highbd_adaptive_quantize_sse2::aom_fdct4x4_sse2;

use super::acm_random::ACMRandom;

extern "C-unwind" {
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_fdct4x4_c")]
    fn aom_fdct4x4_c(input: *const i16, output: *mut i32, stride: i32);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_dsp_rtcd")]
    fn aom_dsp_rtcd();
}

type Fdct4x4Func = unsafe extern "C-unwind" fn(*const i16, *mut i32, i32);

const HIGHBD_CASES: [[i16; 16]; 5] = [
    // Constant +1023 (10-bit max): overflows 16-bit in pass 2.
    [1023; 16],
    // Alternating +/-4095 (12-bit max): overflows 16-bit on initial << 4.
    [
        4095, -4095, 4095, -4095, -4095, 4095, -4095, 4095, 4095, -4095, 4095, -4095, -4095, 4095,
        -4095, 4095,
    ],
    // Mixed 10/12-bit values with input[0] = 2048 (`2048 << 4` wraps to
    // -32768 in i16), stressing 16-bit wrap vs saturation paths.
    [
        2048, -1023, 512, -255, 4095, 0, -2048, 1023, -4095, 2047, -1, 1, 0, 2048, -4095, 4095,
    ],
    // Alternating +/-1023 checkerboard.
    [
        -1023, 1023, -1023, 1023, 1023, -1023, 1023, -1023, -1023, 1023, -1023, 1023, 1023, -1023,
        1023, -1023,
    ],
    // `input[0] = 4096` wraps to `0` on `<< 4` in i16, directly exercising the
    // NEON `input[0] != 0` vs SSE2 `(input[0] << 4) != 0` DC bias difference
    // (NEON `[5] = 2, [13] = -3` vs SSE2 `[5] = 1, [13] = -4`).
    [4096, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
];

// Recorded directly from unmodified upstream libaom 3.15.2 `aom_fdct4x4_neon`.
#[cfg(target_arch = "aarch64")]
const C_NEON_HIGHBD_EXPECTED: [[i32; 16]; 5] = [
    [-6819, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    [0, 0, 0, 0, 0, -4, 0, -11, 0, 0, 0, 0, 0, -11, 0, -27],
    [
        -2881, -5329, -182, -4382, -6804, -8093, -1453, 1260, -2238, -4494, -6343, -5933, -4386,
        1378, -2169, -330,
    ],
    [0, 0, 0, 0, 0, 4073, 0, -2707, 0, 0, 0, 0, 0, -6551, 0, -6536],
    [2, 3, 2, 1, 1, 2, 1, 0, -2, -3, -2, -1, -3, -3, -3, -2],
];

// Recorded directly from unmodified upstream libaom 3.15.2 `aom_fdct4x4_sse2`.
#[cfg(target_arch = "x86_64")]
const C_SSE2_HIGHBD_EXPECTED: [[i32; 16]; 5] = [
    [-1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    [0, 0, 0, 0, 0, -4, 0, -11, 0, 0, 0, 0, 0, -11, 0, -27],
    [
        -3233, -5329, -182, -5157, -6995, 8291, -1453, 959, -1887, -4494, 10041, -5157, -3927,
        1378, -2169, 397,
    ],
    [0, 0, 0, 0, 0, 4073, 0, 0, 0, 0, 0, 0, 0, 9833, 0, 0],
    [2, 3, 2, 1, 1, 1, 1, 0, -2, -3, -2, -1, -3, -4, -3, -2],
];

fn run_8bit_exact_check(simd: Fdct4x4Func) {
    let mut rnd = ACMRandom::with_seed(ACMRandom::deterministic_seed());
    let stride = 96usize;
    let mut input = vec![0i16; stride * 4];
    let mut expected = [0i32; 16];
    let mut actual = [0i32; 16];

    for block in 0..5000 {
        for r in 0..4 {
            for c in 0..4 {
                let v = if block == 0 {
                    255
                } else if block == 1 {
                    -255
                } else if block == 2 {
                    0
                } else {
                    rnd.rand8() as i16 - rnd.rand8() as i16
                };
                input[r * stride + c] = v;
            }
        }
        // SAFETY: `input` has 4 rows of stride 96; outputs hold 16 `i32`s.
        unsafe {
            aom_fdct4x4_c(input.as_ptr(), expected.as_mut_ptr(), stride as i32);
            simd(input.as_ptr(), actual.as_mut_ptr(), stride as i32);
        }
        assert_eq!(actual, expected, "8-bit mismatch on block {block}");
    }
}

fn run_highbd_reference_check(simd: Fdct4x4Func, expected: &[[i32; 16]; 5]) {
    let stride = 19usize;
    let mut padded = vec![0x5555i16; stride * 4];
    for (idx, (case, want)) in HIGHBD_CASES.iter().zip(expected.iter()).enumerate() {
        for r in 0..4 {
            for c in 0..4 {
                padded[r * stride + c] = case[r * 4 + c];
            }
        }
        let mut got = [0i32; 16];
        // SAFETY: `padded` has 4 rows at `stride`; `got` holds 16 `i32`s.
        unsafe {
            simd(padded.as_ptr(), got.as_mut_ptr(), stride as i32);
        }
        assert_eq!(&got, want, "highbd mismatch on case {idx}");
    }
}

#[cfg(target_arch = "aarch64")]
#[test]
fn fdct4x4_neon_matches_c_for_8bit_and_c_neon_for_highbd() {
    run_8bit_exact_check(aom_fdct4x4_neon);
    run_highbd_reference_check(aom_fdct4x4_neon, &C_NEON_HIGHBD_EXPECTED);
}

#[cfg(target_arch = "x86_64")]
#[test]
fn fdct4x4_sse2_matches_c_for_8bit_and_c_sse2_for_highbd() {
    run_8bit_exact_check(aom_fdct4x4_sse2);
    run_highbd_reference_check(aom_fdct4x4_sse2, &C_SSE2_HIGHBD_EXPECTED);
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

fn fdct4x4_simd_enabled_in_env() -> bool {
    #[cfg(target_arch = "aarch64")]
    const CAP_BIT: u64 = 1 << 0; // HAS_NEON
    #[cfg(target_arch = "x86_64")]
    const CAP_BIT: u64 = 0x4; // HAS_SSE2

    if let Some(v) = std::env::var("AOM_SIMD_CAPS").ok().filter(|s| !s.is_empty()) {
        return (parse_c_radix0(&v) & CAP_BIT) != 0;
    }
    if let Some(v) = std::env::var("AOM_SIMD_CAPS_MASK")
        .ok()
        .filter(|s| !s.is_empty())
    {
        return (parse_c_radix0(&v) & CAP_BIT) != 0;
    }
    true
}

fn assert_current_process_dispatch(expect_simd: bool) {
    // SAFETY: `aom_dsp_rtcd` initializes the global RTCD table once.
    let ptr = unsafe {
        aom_dsp_rtcd();
        aom::aom_dsp::aom_dsp_rtcd::aom_fdct4x4.expect("aom_fdct4x4 must be initialized")
    };
    if expect_simd {
        #[cfg(target_arch = "aarch64")]
        assert_eq!(ptr as usize, aom_fdct4x4_neon as *const () as usize);
        #[cfg(target_arch = "x86_64")]
        assert_eq!(ptr as usize, aom_fdct4x4_sse2 as *const () as usize);
    } else {
        assert_eq!(ptr as usize, aom_fdct4x4_c as *const () as usize);
    }
}

#[test]
fn fdct4x4_rtcd_dispatches_simd_kernel_by_default() {
    if let Ok(mode) = std::env::var("FERRISMA_FDCT4X4_DISPATCH_CHILD") {
        assert_current_process_dispatch(mode == "simd");
        return;
    }

    assert_current_process_dispatch(fdct4x4_simd_enabled_in_env());

    let exe = std::env::current_exe().expect("current_exe");
    for (mode, caps, mask) in [
        ("simd", None, None),
        ("scalar", None, Some("0")),
        ("scalar", Some("0"), None),
    ] {
        let mut cmd = std::process::Command::new(&exe);
        cmd.arg("--exact")
            .arg("fdct4x4::fdct4x4_rtcd_dispatches_simd_kernel_by_default")
            .env("FERRISMA_FDCT4X4_DISPATCH_CHILD", mode)
            .env_remove("AOM_SIMD_CAPS")
            .env_remove("AOM_SIMD_CAPS_MASK");
        if let Some(v) = caps {
            cmd.env("AOM_SIMD_CAPS", v);
        }
        if let Some(v) = mask {
            cmd.env("AOM_SIMD_CAPS_MASK", v);
        }
        let status = cmd.status().expect("spawn fdct4x4 dispatch subprocess");
        assert!(
            status.success(),
            "fdct4x4 RTCD dispatch failed for mode={mode} caps={caps:?} mask={mask:?}"
        );
    }
}
