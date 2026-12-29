//! The runtime selection record of ADR 0008: `webp::dsp::cpu::features()`
//! answers as the `Init` functions' queries do, follows the selected query,
//! which stands for C's `VP8GetCPUInfo` pointer (disabled is `NULL`, `-noasm`:
//! no x86 feature), and recomputes its cache when the selection changes. With
//! `simd` on 64-bit ARM the built-in query is the translation's `armCPUInfo`
//! (WP20); in the scalar build there is none, as in the reference
//! configuration, whose pointer is `NULL`. The `-noasm` query toggling is
//! exercised in `tests/wp12_conformance.rs` and `tests/wp13_conformance.rs`.

use std::sync::atomic::{AtomicUsize, Ordering};

use webp::dsp::cpu::{
    CPUFeature, Features, cpu_query_is_installed, disable_cpu_query, features, restrict_cpu_query,
    use_builtin_cpu_query,
};

static QUERY_CALLS: AtomicUsize = AtomicUsize::new(0);

fn no_features(_: CPUFeature) -> bool {
    QUERY_CALLS.fetch_add(1, Ordering::Relaxed);
    false
}

fn every_feature(_: CPUFeature) -> bool {
    true
}

/// The gate level of `tools/check.py --oracle` (ADR 0008), with the `oracle`
/// feature only: `LIBWEBP_SIMD_LEVEL` caps the query, and the host must
/// report at least that level, or the mode would silently compare a lower one
/// (on Rosetta 2, AVX2 needs `ROSETTA_ADVERTISE_AVX=1`).
#[cfg(feature = "oracle")]
fn gate_level() -> Option<String> {
    std::env::var("LIBWEBP_SIMD_LEVEL")
        .ok()
        .filter(|level| !level.is_empty())
}

#[cfg(feature = "oracle")]
#[test]
fn the_gate_level_is_the_selected_level() {
    let Some(level) = gate_level() else {
        return;
    };
    let selected = features();
    let expected = match level.as_str() {
        "neon" => selected.neon && !selected.sse2,
        "avx2" => selected.sse2 && selected.sse4_1 && selected.avx2,
        "sse41" => selected.sse2 && selected.sse4_1 && !selected.avx && !selected.avx2,
        "sse2" => selected.sse2 && !selected.sse3 && !selected.sse4_1 && !selected.avx2,
        _ => panic!("LIBWEBP_SIMD_LEVEL={level}: unknown level"),
    };
    assert!(
        expected,
        "LIBWEBP_SIMD_LEVEL={level}, but the dispatch selects by {selected:?}"
    );
}

#[test]
fn features_follow_the_query_and_the_noasm_pointer() {
    let detected = features();
    #[cfg(feature = "oracle")]
    if gate_level().is_some() {
        // The capped record is checked by the_gate_level_is_the_selected_level.
        return;
    }
    #[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
    {
        assert_eq!(detected.sse2, is_x86_feature_detected!("sse2"));
        assert_eq!(detected.sse4_1, is_x86_feature_detected!("sse4.1"));
        assert_eq!(detected.avx2, is_x86_feature_detected!("avx2"));
    }
    #[cfg(not(any(target_arch = "x86", target_arch = "x86_64")))]
    {
        assert!(!detected.sse2 && !detected.sse4_1 && !detected.avx2);
    }
    assert_eq!(detected.neon, cfg!(target_arch = "aarch64"));

    // The query of the configuration: the translation's own on x86 and,
    // with `simd`, on 64-bit ARM (`armCPUInfo`, WP20); none in the scalar
    // build on 64-bit ARM, as in the reference configuration (C: `NULL`).
    let installed = cpu_query_is_installed();
    assert_eq!(
        installed,
        cfg!(any(
            target_arch = "x86",
            target_arch = "x86_64",
            all(feature = "simd", target_arch = "aarch64")
        ))
    );

    // The query's own kNEON answer, which `VP8EncDspCostInit` selects by:
    // `armCPUInfo` answers it in the NEON build, every other query does not.
    assert_eq!(
        detected.query_neon,
        cfg!(all(feature = "simd", target_arch = "aarch64"))
    );

    // -noasm: the tools set C's pointer to NULL before any call; every x86
    // feature and the query's kNEON answer are off, NEON on AArch64 stays,
    // as upstream compiles it in.
    disable_cpu_query();
    let off = features();
    use_builtin_cpu_query();
    assert_eq!(
        off,
        Features {
            neon: detected.neon,
            ..Features::default()
        }
    );
    assert!(!off.query_neon);

    // A caller's query is called by the dispatcher and can select the scalar
    // path.
    restrict_cpu_query(no_features);
    assert_eq!(features(), off);
    assert!(QUERY_CALLS.load(Ordering::Relaxed) > 0);

    // It can only restrict: a query that claims every feature selects what
    // the translation's own query reports, never an instruction set that the
    // running CPU lacks.
    restrict_cpu_query(every_feature);
    assert_eq!(features(), detected);
    use_builtin_cpu_query();

    // The cache follows the selection back.
    assert_eq!(features(), detected);
}
