//! Per-function golden output tests for AOM DSP roles (ADR 0059, issue #131).
//!
//! Feeds deterministic, seeded inputs (matching the original libaom tests'
//! `ACMRandom` generator and deterministic seed `0xbaba`) to every DSP role
//! covered by the independent C oracles (`tools/check_aom_oracles.py`) and the
//! SIMD kernel harnesses (`tests/simd/*.rs`), hashes the little-endian outputs
//! with SHA-256, and verifies that:
//!
//! 1. The scalar C-translation (`_c`) path matches `golden/dsp.json` bit-for-bit.
//! 2. Every active SIMD specialization on the current host architecture
//!    (NEON on AArch64; SSE2/SSE3/SSSE3/SSE4.1/AVX2 on x86-64) produces the
//!    exact same golden SHA-256 hash on the identical seeded inputs (or, for the
//!    three floating-point ML/CNN kernels whose vector reduction order differs
//!    from `_c`, matches `_c` within upstream's test tolerances).
//!
//! Runs completely without a C build so it executes in the fast pull-request
//! gate on both AArch64 and x86-64.
//!
//! Updating `golden/dsp.json` is opt-in via `AOM_UPDATE_DSP_GOLDEN=1` and never
//! happens during normal test runs.
#![allow(non_snake_case, non_upper_case_globals, clippy::vec_init_then_push)]
#![cfg(any(target_arch = "aarch64", target_arch = "x86_64"))]

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

#[path = "simd/acm_random.rs"]
pub(crate) mod acm_random;

#[path = "dsp_golden/blend_warp_misc.rs"]
mod blend_warp_misc;
#[path = "dsp_golden/convolve.rs"]
mod convolve;
#[path = "dsp_golden/intra_filter.rs"]
mod intra_filter;
#[path = "dsp_golden/scale_pred_rst.rs"]
mod scale_pred_rst;
#[path = "dsp_golden/txfm_quant.rs"]
mod txfm_quant;
#[path = "dsp_golden/variance_metrics.rs"]
mod variance_metrics;

const SCHEMA_VERSION: u32 = 1;
const CHECK_DESCRIPTION: &str =
    "Per-function SHA-256 golden hashes for AOM DSP roles (ADR 0059, issue #131)";
const SEED_GENERATOR_DESCRIPTION: &str =
    "ACMRandom (glibc LCG matching upstream/aom/test/acm_random.h), deterministic seed 0xbaba, little-endian output serialization";
const FLOATING_POINT_DESCRIPTION: &str =
    "Rust default non-contracting IEEE-754 code generation (ADR 0021, ADR 0024); floating-point SIMD kernels with vector reduction order differing from _c are checked against _c within upstream test tolerances";

/// Initialize the RTCD pointers that scalar `_c` transform functions invoke
/// internally (`av1_round_shift_array`, `av1_highbd_inv_txfm_add`) to their
/// `_c` implementations so scalar references stay purely scalar without calling
/// `av1_rtcd()`.
pub(crate) fn init_scalar_rtcd_pointers() {
    extern "C-unwind" {
        #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_round_shift_array_c")]
        fn av1_round_shift_array_c(arr: *mut i32, size: i32, bit: i32);
        #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_highbd_inv_txfm_add_c")]
        fn av1_highbd_inv_txfm_add_c(
            input: *const i32,
            dest: *mut u8,
            stride: i32,
            txfm_param: *const aom::av1__common__av1_rtcd::TxfmParam,
        );
    }
    // SAFETY: idempotent stores of `_c` functions into their RTCD pointers.
    unsafe {
        aom::av1__common__av1_rtcd::av1_round_shift_array = Some(av1_round_shift_array_c);
        aom::av1__common__av1_rtcd::av1_highbd_inv_txfm_add = Some(av1_highbd_inv_txfm_add_c);
    }
}

/// Convert a 16-bit buffer pointer into libaom's `CONVERT_TO_BYTEPTR` encoding.
#[inline]
pub(crate) fn to_byteptr_const(p: *const u16) -> *const u8 {
    ((p as usize) >> 1) as *const u8
}

/// Convert a mutable 16-bit buffer pointer into libaom's `CONVERT_TO_BYTEPTR` encoding.
#[inline]
pub(crate) fn to_byteptr_mut(p: *mut u16) -> *mut u8 {
    ((p as usize) >> 1) as *mut u8
}

/// 32-byte aligned buffer wrapper for SIMD kernels that issue aligned loads/stores.
#[repr(C, align(32))]
pub(crate) struct Aligned32<T>(pub T);

/// Minimal FIPS 180-4 SHA-256 implementation so the test crate requires zero
/// additional dependencies.
#[derive(Clone)]
pub(crate) struct Sha256 {
    state: [u32; 8],
    buffer: [u8; 64],
    buffer_len: usize,
    total_len: u64,
}

impl Sha256 {
    const K: [u32; 64] = [
        0x428a_2f98, 0x7137_4491, 0xb5c0_fbcf, 0xe9b5_dba5, 0x3956_c25b, 0x59f1_11f1, 0x923f_82a4,
        0xab1c_5ed5, 0xd807_aa98, 0x1283_5b01, 0x2431_85be, 0x550c_7dc3, 0x72be_5d74, 0x80de_b1fe,
        0x9bdc_06a7, 0xc19b_f174, 0xe49b_69c1, 0xefbe_4786, 0x0fc1_9dc6, 0x240c_a1cc, 0x2de9_2c6f,
        0x4a74_84aa, 0x5cb0_a9dc, 0x76f9_88da, 0x983e_5152, 0xa831_c66d, 0xb003_27c8, 0xbf59_7fc7,
        0xc6e0_0bf3, 0xd5a7_9147, 0x06ca_6351, 0x1429_2967, 0x27b7_0a85, 0x2e1b_2138, 0x4d2c_6dfc,
        0x5338_0d13, 0x650a_7354, 0x766a_0abb, 0x81c2_c92e, 0x9272_2c85, 0xa2bf_e8a1, 0xa81a_664b,
        0xc24b_8b70, 0xc76c_51a3, 0xd192_e819, 0xd699_0624, 0xf40e_3585, 0x106a_a070, 0x19a4_c116,
        0x1e37_6c08, 0x2748_774c, 0x34b0_bcb5, 0x391c_0cb3, 0x4ed8_aa4a, 0x5b9c_ca4f, 0x682e_6ff3,
        0x748f_82ee, 0x78a5_636f, 0x84c8_7814, 0x8cc7_0208, 0x90be_fffa, 0xa450_6ceb, 0xbef9_a3f7,
        0xc671_78f2,
    ];

    pub(crate) fn new() -> Self {
        Self {
            state: [
                0x6a09_e667, 0xbb67_ae85, 0x3c6e_f372, 0xa54f_f53a, 0x510e_527f, 0x9b05_688c,
                0x1f83_d9ab, 0x5be0_cd19,
            ],
            buffer: [0u8; 64],
            buffer_len: 0,
            total_len: 0,
        }
    }

    fn compress(state: &mut [u32; 8], block: &[u8; 64]) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                block[4 * i],
                block[4 * i + 1],
                block[4 * i + 2],
                block[4 * i + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }

        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = *state;
        for (&k, &wi) in Self::K.iter().zip(w.iter()) {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = h
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(k)
                .wrapping_add(wi);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);

            h = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }

        state[0] = state[0].wrapping_add(a);
        state[1] = state[1].wrapping_add(b);
        state[2] = state[2].wrapping_add(c);
        state[3] = state[3].wrapping_add(d);
        state[4] = state[4].wrapping_add(e);
        state[5] = state[5].wrapping_add(f);
        state[6] = state[6].wrapping_add(g);
        state[7] = state[7].wrapping_add(h);
    }

    pub(crate) fn update(&mut self, mut data: &[u8]) {
        self.total_len = self.total_len.wrapping_add(data.len() as u64);
        if self.buffer_len > 0 {
            let take = (64 - self.buffer_len).min(data.len());
            self.buffer[self.buffer_len..self.buffer_len + take].copy_from_slice(&data[..take]);
            self.buffer_len += take;
            data = &data[take..];
            if self.buffer_len == 64 {
                let block = self.buffer;
                Self::compress(&mut self.state, &block);
                self.buffer_len = 0;
            }
        }
        while data.len() >= 64 {
            let block: &[u8; 64] = data[..64].try_into().unwrap();
            Self::compress(&mut self.state, block);
            data = &data[64..];
        }
        if !data.is_empty() {
            self.buffer[..data.len()].copy_from_slice(data);
            self.buffer_len = data.len();
        }
    }

    pub(crate) fn update_i8(&mut self, slice: &[i8]) {
        for &v in slice {
            self.update(&[v as u8]);
        }
    }

    pub(crate) fn update_u16_le(&mut self, slice: &[u16]) {
        for &v in slice {
            self.update(&v.to_le_bytes());
        }
    }

    pub(crate) fn update_i16_le(&mut self, slice: &[i16]) {
        for &v in slice {
            self.update(&v.to_le_bytes());
        }
    }

    pub(crate) fn update_i32_le(&mut self, slice: &[i32]) {
        for &v in slice {
            self.update(&v.to_le_bytes());
        }
    }

    pub(crate) fn update_u32_val(&mut self, v: u32) {
        self.update(&v.to_le_bytes());
    }

    pub(crate) fn update_i32_val(&mut self, v: i32) {
        self.update(&v.to_le_bytes());
    }

    pub(crate) fn update_u64_val(&mut self, v: u64) {
        self.update(&v.to_le_bytes());
    }

    pub(crate) fn update_i64_val(&mut self, v: i64) {
        self.update(&v.to_le_bytes());
    }

    pub(crate) fn update_f32_le(&mut self, slice: &[f32]) {
        for &v in slice {
            self.update(&v.to_bits().to_le_bytes());
        }
    }

    pub(crate) fn update_f64_le(&mut self, slice: &[f64]) {
        for &v in slice {
            self.update(&v.to_bits().to_le_bytes());
        }
    }

    pub(crate) fn finalize_hex(mut self) -> String {
        let bit_len = self.total_len.wrapping_mul(8);
        self.update(&[0x80]);
        if self.buffer_len > 56 {
            self.buffer[self.buffer_len..64].fill(0);
            let block = self.buffer;
            Self::compress(&mut self.state, &block);
            self.buffer_len = 0;
        }
        self.buffer[self.buffer_len..56].fill(0);
        self.buffer[56..64].copy_from_slice(&bit_len.to_be_bytes());
        let block = self.buffer;
        Self::compress(&mut self.state, &block);

        let mut out = String::with_capacity(64);
        const HEX: &[u8; 16] = b"0123456789abcdef";
        for word in self.state {
            for byte in word.to_be_bytes() {
                out.push(HEX[(byte >> 4) as usize] as char);
                out.push(HEX[(byte & 0x0f) as usize] as char);
            }
        }
        out
    }
}

/// Accumulates golden hashes and SIMD-versus-scalar checks across all DSP roles.
pub(crate) struct GoldenRecorder {
    cases: BTreeMap<String, String>,
    failures: Vec<String>,
    simd_checks: usize,
}

impl GoldenRecorder {
    fn new() -> Self {
        Self {
            cases: BTreeMap::new(),
            failures: Vec::new(),
            simd_checks: 0,
        }
    }

    /// Record a case whose active SIMD variants must match `_c` bit-for-bit.
    pub(crate) fn record_exact(
        &mut self,
        case_name: &str,
        scalar_hash: String,
        simd_runs: &[(&str, String)],
    ) {
        assert!(
            self.cases
                .insert(case_name.to_owned(), scalar_hash.clone())
                .is_none(),
            "duplicate DSP golden case name: {case_name}"
        );
        for (variant, variant_hash) in simd_runs {
            self.simd_checks += 1;
            if *variant_hash != scalar_hash {
                self.failures.push(format!(
                    "{case_name} [{variant}]: SIMD hash {variant_hash} != scalar _c hash {scalar_hash}"
                ));
            }
        }
    }

    /// Record a scalar-only case (or an FP case whose SIMD variants are verified
    /// separately with upstream tolerances).
    pub(crate) fn record_scalar(&mut self, case_name: &str, scalar_hash: String) {
        self.record_exact(case_name, scalar_hash, &[]);
    }

    pub(crate) fn note_simd_tolerance_check(&mut self) {
        self.simd_checks += 1;
    }
}

struct ProvenanceRecord {
    upstream_aom_revision: String,
    oracle_suites: u32,
    oracle_subjects: u32,
    total_cases: u32,
    c_confirmed: bool,
    c_confirmed_cases: u32,
}

struct GoldenRecord {
    schema_version: u32,
    crate_version: String,
    provenance: ProvenanceRecord,
    cases: BTreeMap<String, String>,
}

fn golden_path() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("golden/dsp.json")
}

fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn format_golden_json(cases: &BTreeMap<String, String>) -> String {
    let mut out = String::new();
    out.push_str("{\n");
    out.push_str(&format!("  \"schema_version\": {SCHEMA_VERSION},\n"));
    out.push_str(&format!(
        "  \"crate_version\": {},\n",
        json_escape(env!("CARGO_PKG_VERSION"))
    ));
    out.push_str(&format!(
        "  \"check\": {},\n",
        json_escape(CHECK_DESCRIPTION)
    ));
    out.push_str(&format!(
        "  \"seed_generator\": {},\n",
        json_escape(SEED_GENERATOR_DESCRIPTION)
    ));
    out.push_str(&format!(
        "  \"floating_point\": {},\n",
        json_escape(FLOATING_POINT_DESCRIPTION)
    ));
    out.push_str("  \"cases\": {\n");
    let total = cases.len();
    for (idx, (k, v)) in cases.iter().enumerate() {
        let comma = if idx + 1 < total { "," } else { "" };
        out.push_str(&format!(
            "    {}: {}{comma}\n",
            json_escape(k),
            json_escape(v)
        ));
    }
    out.push_str("  }\n");
    out.push_str("}\n");
    out
}

fn parse_json_string(bytes: &[u8], pos: &mut usize) -> String {
    assert_eq!(bytes[*pos], b'"', "expected '\"' at byte {}", *pos);
    *pos += 1;
    let mut out = String::new();
    while *pos < bytes.len() {
        let b = bytes[*pos];
        *pos += 1;
        match b {
            b'"' => return out,
            b'\\' => {
                assert!(*pos < bytes.len(), "truncated JSON escape");
                let esc = bytes[*pos];
                *pos += 1;
                match esc {
                    b'"' => out.push('"'),
                    b'\\' => out.push('\\'),
                    b'n' => out.push('\n'),
                    b'r' => out.push('\r'),
                    b't' => out.push('\t'),
                    other => panic!("unsupported JSON escape: \\{}", other as char),
                }
            }
            other => out.push(other as char),
        }
    }
    panic!("unterminated JSON string");
}

fn skip_ws(bytes: &[u8], pos: &mut usize) {
    while *pos < bytes.len() && bytes[*pos].is_ascii_whitespace() {
        *pos += 1;
    }
}

fn parse_json_u32(bytes: &[u8], pos: &mut usize) -> u32 {
    let start = *pos;
    while *pos < bytes.len() && bytes[*pos].is_ascii_digit() {
        *pos += 1;
    }
    std::str::from_utf8(&bytes[start..*pos])
        .unwrap()
        .parse()
        .expect("invalid u32 in golden/dsp.json")
}

fn parse_json_bool(bytes: &[u8], pos: &mut usize) -> bool {
    if bytes[*pos..].starts_with(b"true") {
        *pos += 4;
        true
    } else if bytes[*pos..].starts_with(b"false") {
        *pos += 5;
        false
    } else {
        panic!("expected boolean in golden/dsp.json at byte {}", *pos);
    }
}

fn skip_json_value(bytes: &[u8], pos: &mut usize) {
    skip_ws(bytes, pos);
    match bytes[*pos] {
        b'"' => {
            let _ = parse_json_string(bytes, pos);
        }
        b'{' => {
            *pos += 1;
            loop {
                skip_ws(bytes, pos);
                if bytes[*pos] == b'}' {
                    *pos += 1;
                    return;
                }
                let _ = parse_json_string(bytes, pos);
                skip_ws(bytes, pos);
                assert_eq!(bytes[*pos], b':', "expected ':' in nested JSON object");
                *pos += 1;
                skip_json_value(bytes, pos);
                skip_ws(bytes, pos);
                if bytes[*pos] == b',' {
                    *pos += 1;
                } else {
                    assert_eq!(bytes[*pos], b'}', "expected ',' or '}}' in nested object");
                }
            }
        }
        b'[' => {
            *pos += 1;
            loop {
                skip_ws(bytes, pos);
                if bytes[*pos] == b']' {
                    *pos += 1;
                    return;
                }
                skip_json_value(bytes, pos);
                skip_ws(bytes, pos);
                if bytes[*pos] == b',' {
                    *pos += 1;
                } else {
                    assert_eq!(bytes[*pos], b']', "expected ',' or ']' in JSON array");
                }
            }
        }
        b't' => {
            let _ = parse_json_bool(bytes, pos);
        }
        b'f' => {
            let _ = parse_json_bool(bytes, pos);
        }
        b'n' => {
            assert!(
                bytes[*pos..].starts_with(b"null"),
                "expected null at byte {}",
                *pos
            );
            *pos += 4;
        }
        b'-' | b'0'..=b'9' => {
            while *pos < bytes.len()
                && matches!(
                    bytes[*pos],
                    b'-' | b'+' | b'.' | b'e' | b'E' | b'0'..=b'9'
                )
            {
                *pos += 1;
            }
        }
        other => panic!(
            "unexpected JSON value byte '{}' at {}",
            other as char, *pos
        ),
    }
}

fn parse_provenance(bytes: &[u8], pos: &mut usize) -> ProvenanceRecord {
    assert_eq!(bytes[*pos], b'{', "expected '{{' for provenance object");
    *pos += 1;
    let mut upstream_aom_revision: Option<String> = None;
    let mut oracle_suites: Option<u32> = None;
    let mut oracle_subjects: Option<u32> = None;
    let mut total_cases: Option<u32> = None;
    let mut c_confirmed: Option<bool> = None;
    let mut c_confirmed_cases: Option<u32> = None;

    loop {
        skip_ws(bytes, pos);
        if bytes[*pos] == b'}' {
            *pos += 1;
            break;
        }
        let key = parse_json_string(bytes, pos);
        skip_ws(bytes, pos);
        assert_eq!(bytes[*pos], b':', "expected ':' after provenance key {key}");
        *pos += 1;
        skip_ws(bytes, pos);
        match key.as_str() {
            "upstream_aom_revision" => {
                upstream_aom_revision = Some(parse_json_string(bytes, pos));
            }
            "oracle_suites" => oracle_suites = Some(parse_json_u32(bytes, pos)),
            "oracle_subjects" => oracle_subjects = Some(parse_json_u32(bytes, pos)),
            "total_cases" => total_cases = Some(parse_json_u32(bytes, pos)),
            "c_confirmed" => c_confirmed = Some(parse_json_bool(bytes, pos)),
            "c_confirmed_cases" => c_confirmed_cases = Some(parse_json_u32(bytes, pos)),
            _ => skip_json_value(bytes, pos),
        }
        skip_ws(bytes, pos);
        if bytes[*pos] == b',' {
            *pos += 1;
        } else {
            assert_eq!(bytes[*pos], b'}', "expected ',' or '}}' in provenance");
        }
    }

    ProvenanceRecord {
        upstream_aom_revision: upstream_aom_revision
            .expect("missing provenance.upstream_aom_revision"),
        oracle_suites: oracle_suites.expect("missing provenance.oracle_suites"),
        oracle_subjects: oracle_subjects.expect("missing provenance.oracle_subjects"),
        total_cases: total_cases.expect("missing provenance.total_cases"),
        c_confirmed: c_confirmed.expect("missing provenance.c_confirmed"),
        c_confirmed_cases: c_confirmed_cases.expect("missing provenance.c_confirmed_cases"),
    }
}

fn parse_golden_json(text: &str) -> GoldenRecord {
    let bytes = text.as_bytes();
    let mut pos = 0;
    skip_ws(bytes, &mut pos);
    assert_eq!(bytes[pos], b'{', "golden/dsp.json must start with '{{'");
    pos += 1;

    let mut schema_version: Option<u32> = None;
    let mut crate_version: Option<String> = None;
    let mut provenance: Option<ProvenanceRecord> = None;
    let mut cases: Option<BTreeMap<String, String>> = None;

    loop {
        skip_ws(bytes, &mut pos);
        if bytes[pos] == b'}' {
            break;
        }
        let key = parse_json_string(bytes, &mut pos);
        skip_ws(bytes, &mut pos);
        assert_eq!(bytes[pos], b':', "expected ':' after key {key}");
        pos += 1;
        skip_ws(bytes, &mut pos);
        match key.as_str() {
            "schema_version" => schema_version = Some(parse_json_u32(bytes, &mut pos)),
            "crate_version" => crate_version = Some(parse_json_string(bytes, &mut pos)),
            "check" | "seed_generator" | "floating_point" => {
                let _ = parse_json_string(bytes, &mut pos);
            }
            "provenance" => provenance = Some(parse_provenance(bytes, &mut pos)),
            "cases" => {
                assert_eq!(bytes[pos], b'{', "expected '{{' for cases map");
                pos += 1;
                let mut map = BTreeMap::new();
                let mut prev_key: Option<String> = None;
                loop {
                    skip_ws(bytes, &mut pos);
                    if bytes[pos] == b'}' {
                        pos += 1;
                        break;
                    }
                    let case_key = parse_json_string(bytes, &mut pos);
                    if let Some(prev) = &prev_key {
                        assert!(
                            prev < &case_key,
                            "golden/dsp.json cases must be strictly sorted: {prev:?} >= {case_key:?}"
                        );
                    }
                    prev_key = Some(case_key.clone());
                    skip_ws(bytes, &mut pos);
                    assert_eq!(bytes[pos], b':', "expected ':' after case {case_key}");
                    pos += 1;
                    skip_ws(bytes, &mut pos);
                    let hash = parse_json_string(bytes, &mut pos);
                    assert!(
                        hash.len() == 64 && hash.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')),
                        "invalid SHA-256 hex for {case_key}: {hash}"
                    );
                    map.insert(case_key, hash);
                    skip_ws(bytes, &mut pos);
                    if bytes[pos] == b',' {
                        pos += 1;
                    } else {
                        assert_eq!(bytes[pos], b'}', "expected ',' or '}}' in cases map");
                    }
                }
                cases = Some(map);
            }
            other => panic!("unexpected top-level key in golden/dsp.json: {other}"),
        }
        skip_ws(bytes, &mut pos);
        if bytes[pos] == b',' {
            pos += 1;
        } else {
            assert_eq!(bytes[pos], b'}', "expected ',' or '}}' at top level");
        }
    }

    GoldenRecord {
        schema_version: schema_version.expect("missing schema_version"),
        crate_version: crate_version.expect("missing crate_version"),
        provenance: provenance.expect("missing provenance"),
        cases: cases.expect("missing cases"),
    }
}

#[test]
fn sha256_nist_vectors() {
    assert_eq!(
        Sha256::new().finalize_hex(),
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
    let mut h = Sha256::new();
    h.update(b"abc");
    assert_eq!(
        h.finalize_hex(),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    let mut h2 = Sha256::new();
    h2.update(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq");
    assert_eq!(
        h2.finalize_hex(),
        "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
    );
}

/// Initialize x86-64 RTCD pointers that `intra_filter` SIMD kernels invoke
/// internally (`aom_lpf_horizontal_{6,8,14}_quad` in `loopfilter_sse2` and
/// `cdef_find_dir` in `cdef_find_dir_dual_sse4_1`), matching
/// `tests/simd/loopfilter.rs` and `tests/simd/cdef.rs` without disturbing
/// `av1_round_shift_array` or `av1_highbd_inv_txfm_add`.
#[cfg(target_arch = "x86_64")]
fn init_x86_intra_filter_rtcd_pointers() {
    use aom::simd::av1__common__x86__cdef_block_avx2::cdef_find_dir_avx2;
    use aom::simd::av1__common__x86__cdef_block_sse4::cdef_find_dir_sse4_1;
    // SAFETY: idempotent RTCD initialization for x86-64 SIMD helpers.
    unsafe {
        aom::aom_dsp__aom_dsp_rtcd::aom_dsp_rtcd();
        if std::arch::is_x86_feature_detected!("avx2") {
            aom::av1__common__av1_rtcd::cdef_find_dir = Some(cdef_find_dir_avx2);
        } else {
            aom::av1__common__av1_rtcd::cdef_find_dir = Some(cdef_find_dir_sse4_1);
        }
    }
}

#[test]
fn dsp_roles_match_golden_hashes() {
    init_scalar_rtcd_pointers();

    let mut rec = GoldenRecorder::new();
    convolve::run(&mut rec);
    blend_warp_misc::run(&mut rec);
    scale_pred_rst::run(&mut rec);
    variance_metrics::run(&mut rec);
    txfm_quant::run(&mut rec);
    #[cfg(target_arch = "x86_64")]
    init_x86_intra_filter_rtcd_pointers();
    intra_filter::run(&mut rec);

    assert!(
        rec.failures.is_empty(),
        "SIMD-versus-scalar mismatches in DSP golden suite:\n{}",
        rec.failures.join("\n")
    );
    assert!(
        rec.simd_checks > 0,
        "expected active SIMD variants to execute on this target"
    );

    if let Ok(dump_path) = std::env::var("AOM_DUMP_DSP_GOLDEN") {
        let json = format_golden_json(&rec.cases);
        fs::write(&dump_path, json).expect("failed to write dumped DSP golden JSON");
        eprintln!(
            "Dumped {} DSP golden cases ({} SIMD checks passed) to {dump_path}",
            rec.cases.len(),
            rec.simd_checks
        );
        return;
    }

    let path = golden_path();
    if std::env::var("AOM_UPDATE_DSP_GOLDEN").ok().as_deref() == Some("1") {
        panic!(
            "Direct Rust-only golden refresh is disabled per ADR 0059 / ADR-0041. \
             Use `python3 codecs/libavif-rs/tools/generate_aom_dsp_golden.py --write` \
             to verify bit-identity against the pinned C reference before updating {}.",
            path.display()
        );
    }

    let text = fs::read_to_string(&path).unwrap_or_else(|e| {
        panic!(
            "failed to read {}: {e}. Run `python3 codecs/libavif-rs/tools/generate_aom_dsp_golden.py --write` \
             only for an audited reference change.",
            path.display()
        )
    });
    let expected = parse_golden_json(&text);
    assert_eq!(
        expected.schema_version, SCHEMA_VERSION,
        "unexpected schema_version in golden/dsp.json"
    );
    assert!(
        !expected.crate_version.is_empty(),
        "crate_version in golden/dsp.json must not be empty"
    );
    assert!(
        !expected.provenance.upstream_aom_revision.is_empty(),
        "provenance.upstream_aom_revision must not be empty"
    );
    assert_eq!(
        expected.provenance.oracle_suites, 24,
        "provenance.oracle_suites must cover all 24 suites in tools/check_aom_oracles.py"
    );
    assert_eq!(
        expected.provenance.oracle_subjects, 68,
        "provenance.oracle_subjects must cover all 68 subjects in tools/check_aom_oracles.py"
    );
    assert!(
        expected.provenance.c_confirmed,
        "golden/dsp.json must be C-confirmed against the pinned libaom reference"
    );
    assert_eq!(
        expected.provenance.total_cases as usize,
        expected.cases.len(),
        "provenance.total_cases must equal cases.len()"
    );
    assert_eq!(
        expected.provenance.c_confirmed_cases as usize,
        expected.cases.len(),
        "provenance.c_confirmed_cases must equal cases.len()"
    );

    let mut mismatches = Vec::new();
    for (name, actual_hash) in &rec.cases {
        match expected.cases.get(name) {
            Some(expected_hash) if expected_hash == actual_hash => {}
            Some(expected_hash) => mismatches.push(format!(
                "MISMATCH {name}: expected {expected_hash}, got {actual_hash}"
            )),
            None => mismatches.push(format!(
                "MISSING in golden/dsp.json: {name} = {actual_hash}"
            )),
        }
    }
    for name in expected.cases.keys() {
        if !rec.cases.contains_key(name) {
            mismatches.push(format!("STALE in golden/dsp.json: {name}"));
        }
    }

    assert!(
        mismatches.is_empty(),
        "{} DSP golden mismatch(es) against {}:\n{}",
        mismatches.len(),
        path.display(),
        mismatches.join("\n")
    );
}
