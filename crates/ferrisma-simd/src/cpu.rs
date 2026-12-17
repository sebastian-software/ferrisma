//! Cached raw CPU feature snapshot.
//!
//! [`CpuFeatures::detect`] queries the standard library's architectural feature
//! detection macros once and caches the raw booleans in a [`OnceLock`].
//!
//! By design (ADR-0020 amendment, #552), this module exposes **raw flags only**
//! and defines no shared `has_avx2()` or level-selection policy: each codec
//! port and kernel crate evaluates its own exact upstream predicate so
//! bit-identical parity with its original (ADR-0041) is preserved.

#![forbid(unsafe_code)]

use std::sync::OnceLock;

/// Raw architectural CPU feature flags detected on the running host.
///
/// Fields belonging to another architecture are `false` when populated by
/// [`CpuFeatures::detect`]. All fields are plain public booleans so callers
/// can unit-test their own dispatch predicates with synthetic snapshots on any
/// host architecture.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "raw architectural CPU feature snapshot; each consumer evaluates its own predicate"
)]
pub struct CpuFeatures {
    // x86 / x86-64 architectural flags.
    pub sse: bool,
    pub sse2: bool,
    pub sse3: bool,
    pub ssse3: bool,
    pub sse4_1: bool,
    pub sse4_2: bool,
    pub pclmulqdq: bool,
    pub aes: bool,
    pub xsave: bool,
    pub avx: bool,
    pub avx2: bool,
    pub bmi1: bool,
    pub bmi2: bool,
    pub fma: bool,
    pub f16c: bool,
    pub lzcnt: bool,
    pub avx512f: bool,
    pub avx512bw: bool,
    pub avx512cd: bool,
    pub avx512dq: bool,
    pub avx512vl: bool,

    // AArch64 architectural flags.
    pub neon: bool,
    pub sve2: bool,
}

static DETECTED: OnceLock<CpuFeatures> = OnceLock::new();

impl CpuFeatures {
    /// Returns the cached raw CPU feature snapshot for the running machine.
    #[must_use]
    pub fn detect() -> Self {
        *DETECTED.get_or_init(Self::probe_host)
    }

    fn probe_host() -> Self {
        #[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
        {
            Self {
                sse: std::arch::is_x86_feature_detected!("sse"),
                sse2: std::arch::is_x86_feature_detected!("sse2"),
                sse3: std::arch::is_x86_feature_detected!("sse3"),
                ssse3: std::arch::is_x86_feature_detected!("ssse3"),
                sse4_1: std::arch::is_x86_feature_detected!("sse4.1"),
                sse4_2: std::arch::is_x86_feature_detected!("sse4.2"),
                pclmulqdq: std::arch::is_x86_feature_detected!("pclmulqdq"),
                aes: std::arch::is_x86_feature_detected!("aes"),
                xsave: std::arch::is_x86_feature_detected!("xsave"),
                avx: std::arch::is_x86_feature_detected!("avx"),
                avx2: std::arch::is_x86_feature_detected!("avx2"),
                bmi1: std::arch::is_x86_feature_detected!("bmi1"),
                bmi2: std::arch::is_x86_feature_detected!("bmi2"),
                fma: std::arch::is_x86_feature_detected!("fma"),
                f16c: std::arch::is_x86_feature_detected!("f16c"),
                lzcnt: std::arch::is_x86_feature_detected!("lzcnt"),
                avx512f: std::arch::is_x86_feature_detected!("avx512f"),
                avx512bw: std::arch::is_x86_feature_detected!("avx512bw"),
                avx512cd: std::arch::is_x86_feature_detected!("avx512cd"),
                avx512dq: std::arch::is_x86_feature_detected!("avx512dq"),
                avx512vl: std::arch::is_x86_feature_detected!("avx512vl"),
                neon: false,
                sve2: false,
            }
        }
        #[cfg(target_arch = "aarch64")]
        {
            Self {
                neon: std::arch::is_aarch64_feature_detected!("neon"),
                sve2: std::arch::is_aarch64_feature_detected!("sve2"),
                ..Self::default()
            }
        }
        #[cfg(not(any(target_arch = "x86", target_arch = "x86_64", target_arch = "aarch64")))]
        {
            Self::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::CpuFeatures;

    #[test]
    fn detect_is_stable_and_matches_host_baseline() {
        let first = CpuFeatures::detect();
        let second = CpuFeatures::detect();
        assert_eq!(first, second);

        #[cfg(target_arch = "x86_64")]
        {
            assert!(first.sse);
            assert!(first.sse2);
            assert!(!first.neon);
            assert!(!first.sve2);
        }
        #[cfg(target_arch = "aarch64")]
        {
            assert!(first.neon);
            assert!(!first.sse2);
            assert!(!first.avx2);
        }
    }
}
