//! Rust port of the portable dav1d 1.5.4 decoder.
//!
//! The modules follow the C units. They share the C-ABI types in [`types`];
//! the types that depend on the pixel size are in `b8::types` and `b16::types`.
//!
//! # Safety
//! The original headers define pointer validity, alignment, allocation sizes,
//! packet/frame ownership, callback lifetimes, and synchronization requirements.
//! Exported entry points retain those unsafe caller contracts. This crate adds
//! no safe wrapper.

#![cfg_attr(libavif_rs_asan, feature(sanitize))]
// Names follow the C source.
#![allow(non_camel_case_types, non_snake_case, non_upper_case_globals)]
// C2Rust left declarations with a placeholder value and unused variables in
// functions that nobody has rewritten yet. `static_mut_refs`: tables that
// `dav1d_init_*` fills once at startup.
#![allow(
    unused_assignments,
    unused_variables,
    static_mut_refs,
    unpredictable_function_pointer_comparisons
)]

#[cfg(not(any(
    all(
        target_os = "macos",
        target_arch = "aarch64",
        target_endian = "little",
        target_pointer_width = "64",
    ),
    all(
        target_os = "linux",
        any(target_arch = "x86_64", target_arch = "aarch64"),
        any(target_env = "gnu", target_env = "musl"),
        target_endian = "little",
        target_pointer_width = "64",
    ),
    all(
        target_os = "windows",
        target_arch = "x86_64",
        target_env = "msvc",
        target_endian = "little",
        target_pointer_width = "64",
    ),
)))]
compile_error!(
    "ferrisma-dav1d supports aarch64-apple-darwin, x86_64/aarch64-unknown-linux-gnu, x86_64/aarch64-unknown-linux-musl, and x86_64-pc-windows-msvc"
);

/// Neighbor preparation of the intra predictors, shared by both pixel sizes.
#[warn(
    unsafe_op_in_unsafe_fn,
    unused_variables,
    static_mut_refs,
    unpredictable_function_pointer_comparisons
)]
mod intra_neighbors;
#[warn(
    unused_variables,
    static_mut_refs,
    unpredictable_function_pointer_comparisons
)]
mod platform;
/// SIMD kernels: rebuilt from the original's assembly with intrinsics, or written from the algorithm on
/// `fearless_simd` (CDEF, inverse transforms); ADR 0062.
#[warn(
    unused_variables,
    static_mut_refs,
    unpredictable_function_pointer_comparisons
)]
// The rebuilt kernels keep the constants and variables of the assembly.
#[allow(dead_code, unused_mut)]
pub mod simd;
// One portable owned Rust tree for both Debug and Release across targets
// (issue #627). Debug-only assertions and input validation checks are gated
// on `debug_assertions`; architecture-specific SIMD dispatch is gated on
// `target_arch`.
pub mod types;
pub mod common {
    pub mod cdf;
    pub(crate) mod coefs;
    pub mod cpu;
    pub mod ctx;
    pub mod data;
    pub mod decode;
    #[path = "lib.rs"]
    pub mod decoder;
    pub mod dequant_tables;
    pub mod getbits;
    pub mod intra_edge;
    pub mod itx_1d;
    pub mod lf_mask;
    pub mod log;
    pub mod mem;
    pub mod msac;
    pub mod obu;
    pub mod pal;
    pub mod picture;
    pub mod qm;
    pub mod r#ref;
    pub mod refmvs;
    pub mod scan;
    pub(crate) mod symbol_reader;
    pub mod tables;
    pub mod thread_task;
    pub mod warpmv;
    pub mod wedge;
}
pub mod b8 {
    pub mod cdef_apply_tmpl;
    pub mod cdef_tmpl;
    pub mod fg_apply_tmpl;
    pub mod filmgrain_tmpl;
    pub mod ipred_prepare_tmpl;
    pub mod ipred_tmpl;
    pub mod itx_tmpl;
    pub mod lf_apply_tmpl;
    pub mod loopfilter_tmpl;
    pub mod looprestoration_tmpl;
    pub mod lr_apply_tmpl;
    pub mod mc_tmpl;
    pub mod recon_tmpl;
    pub mod types;
}
pub mod b16 {
    pub mod cdef_apply_tmpl;
    pub mod cdef_tmpl;
    pub mod fg_apply_tmpl;
    pub mod filmgrain_tmpl;
    pub mod ipred_prepare_tmpl;
    pub mod ipred_tmpl;
    pub mod itx_tmpl;
    pub mod lf_apply_tmpl;
    pub mod loopfilter_tmpl;
    pub mod looprestoration_tmpl;
    pub mod lr_apply_tmpl;
    pub mod mc_tmpl;
    pub mod recon_tmpl;
    pub mod types;
}

pub use common::cpu::dav1d_set_cpu_flags_mask;
pub use common::decoder::*;
pub use common::obu::dav1d_parse_sequence_header;
pub use types::*;
