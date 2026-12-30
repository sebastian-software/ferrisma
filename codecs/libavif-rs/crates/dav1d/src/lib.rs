//! The dav1d 1.5.4 decoder of AV1 in Rust.
//!
//! [`Decoder`] turns the data of a stream into [`Picture`]s. It has no interface for C.
//!
//! The modules follow the C units of the original and share the types in `types`. The types that
//! depend on the pixel size are in `b8::types` and `b16::types`.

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

/// Safe, bit-depth-generic scalar CDEF and CDEF row application.
#[warn(
    unused_variables,
    unused_assignments,
    static_mut_refs,
    unpredictable_function_pointer_comparisons
)]
pub(crate) mod cdef;
#[warn(
    unused_variables,
    unused_assignments,
    static_mut_refs,
    unpredictable_function_pointer_comparisons
)]
pub(crate) mod cdef_apply;
/// Safe frame, tile, superblock/block, and mode/MV decoding (`#![forbid(unsafe_code)]`).
#[warn(
    unused_variables,
    unused_assignments,
    static_mut_refs,
    unpredictable_function_pointer_comparisons
)]
pub(crate) mod decode_block;
#[warn(
    unused_variables,
    unused_assignments,
    static_mut_refs,
    unpredictable_function_pointer_comparisons
)]
pub(crate) mod decode_frame;
#[warn(
    unused_variables,
    unused_assignments,
    static_mut_refs,
    unpredictable_function_pointer_comparisons
)]
pub(crate) mod decode_mode;
#[warn(
    unused_variables,
    unused_assignments,
    static_mut_refs,
    unpredictable_function_pointer_comparisons
)]
pub(crate) mod decode_tile;
/// Safe, bit-depth-generic film grain synthesis and application.
#[warn(
    unused_variables,
    static_mut_refs,
    unpredictable_function_pointer_comparisons
)]
mod fg_apply;
#[warn(
    unused_variables,
    static_mut_refs,
    unpredictable_function_pointer_comparisons
)]
mod filmgrain;
/// Neighbor preparation of the intra predictors, shared by both pixel sizes.
#[warn(
    unsafe_op_in_unsafe_fn,
    unused_variables,
    static_mut_refs,
    unpredictable_function_pointer_comparisons
)]
mod intra_neighbors;
/// Safe generic scalar intra prediction shared by 8-bit and 10/12-bit.
mod ipred;
/// Thin C-ABI DSP function-pointer adapters for [`ipred`].
mod ipred_dsp;
/// Safe generic scalar inverse transforms shared by 8-bit and 10/12-bit.
mod itx;
/// Thin C-ABI DSP function-pointer adapters for [`itx`].
mod itx_dsp;
/// Safe, bit-depth-generic loopfilter application and post-deblock line backup.
#[warn(
    unused_variables,
    static_mut_refs,
    unpredictable_function_pointer_comparisons
)]
pub(crate) mod lf_apply;
/// Safe, bit-depth-generic scalar AV1 deblocking loopfilter.
#[warn(
    unused_variables,
    static_mut_refs,
    unpredictable_function_pointer_comparisons
)]
pub(crate) mod loopfilter;
/// Safe, bit-depth-generic scalar loop restoration and row application.
#[warn(
    unused_variables,
    unused_assignments,
    static_mut_refs,
    unpredictable_function_pointer_comparisons
)]
pub(crate) mod looprestoration;
#[warn(
    unused_variables,
    unused_assignments,
    static_mut_refs,
    unpredictable_function_pointer_comparisons
)]
pub(crate) mod lr_apply;
/// Motion compensation scalar kernels, shared by both pixel sizes (`#![forbid(unsafe_code)]`).
#[warn(
    unused_variables,
    static_mut_refs,
    unpredictable_function_pointer_comparisons
)]
pub(crate) mod mc;
/// Thin pointer-to-slice adapters for `Dav1dMCDSPContext`.
#[warn(
    unsafe_op_in_unsafe_fn,
    unused_variables,
    static_mut_refs,
    unpredictable_function_pointer_comparisons
)]
pub(crate) mod mc_dsp;
#[warn(
    unused_variables,
    static_mut_refs,
    unpredictable_function_pointer_comparisons
)]
mod platform;
/// Safe, bit-depth-generic block reconstruction, sbrow filtering, and palettes.
#[warn(
    unused_variables,
    unused_assignments,
    static_mut_refs,
    unpredictable_function_pointer_comparisons
)]
pub(crate) mod recon;
/// Thin C-ABI DSP and context-projection adapters for [`recon`].
#[warn(
    unsafe_op_in_unsafe_fn,
    unused_variables,
    unused_assignments,
    static_mut_refs,
    unpredictable_function_pointer_comparisons
)]
pub(crate) mod recon_dsp;
/// SIMD kernels: rebuilt from the original's assembly with intrinsics, or written from the algorithm on
/// `fearless_simd` (CDEF, inverse transforms); ADR 0062.
#[warn(
    unused_variables,
    static_mut_refs,
    unpredictable_function_pointer_comparisons
)]
// The rebuilt kernels keep the constants and variables of the assembly.
#[allow(dead_code, unused_mut)]
pub(crate) mod simd;
// One portable owned Rust tree for both Debug and Release across targets
// (issue #627). Debug-only assertions and input validation checks are gated
// on `debug_assertions`; architecture-specific SIMD dispatch is gated on
// `target_arch`.
mod decoder;
#[cfg(feature = "port-test-bridges")]
mod port_test_bridges;
pub(crate) mod types;
pub(crate) mod common {
    pub(crate) mod cdf;
    pub(crate) mod coefs;
    pub(crate) mod context;
    pub(crate) mod cpu;
    pub(crate) mod ctx;
    pub(crate) mod data;
    pub(crate) mod decode;
    pub(crate) mod dequant_tables;
    pub(crate) mod getbits;
    pub(crate) mod intra_edge;
    pub(crate) mod lf_mask;
    pub(crate) mod log;
    pub(crate) mod mem;
    pub(crate) mod msac;
    pub(crate) mod obu;
    pub(crate) mod pal;
    pub(crate) mod picture;
    pub(crate) mod qm;
    pub(crate) mod r#ref;
    pub(crate) mod refmvs;
    pub(crate) mod scan;
    pub(crate) mod symbol_reader;
    pub(crate) mod tables;
    pub(crate) mod thread_task;
    pub(crate) mod warpmv;
    pub(crate) mod wedge;
}
pub(crate) mod b8 {
    pub(crate) mod cdef_apply_tmpl;
    pub(crate) mod cdef_tmpl;
    pub(crate) mod fg_apply_tmpl;
    pub(crate) mod filmgrain_tmpl;
    pub(crate) mod lf_apply_tmpl;
    pub(crate) mod loopfilter_tmpl;
    pub(crate) mod looprestoration_tmpl;
    pub(crate) mod lr_apply_tmpl;
    pub(crate) mod mc_tmpl;
    pub(crate) mod types;
}
pub(crate) mod b16 {
    pub(crate) mod cdef_apply_tmpl;
    pub(crate) mod cdef_tmpl;
    pub(crate) mod fg_apply_tmpl;
    pub(crate) mod filmgrain_tmpl;
    pub(crate) mod lf_apply_tmpl;
    pub(crate) mod loopfilter_tmpl;
    pub(crate) mod looprestoration_tmpl;
    pub(crate) mod lr_apply_tmpl;
    pub(crate) mod mc_tmpl;
    pub(crate) mod types;
}

pub use common::cpu::dav1d_set_cpu_flags_mask as set_cpu_flags_mask;
pub use decoder::*;
#[cfg(libavif_rs_asan)]
pub use platform::faults;
/// The headers and the metadata of a stream. Their fields have the names of the standard, and
/// flags are numbers.
pub use types::{
    Dav1dContentLightLevel as ContentLightLevel, Dav1dFrameHeader as FrameHeader,
    Dav1dMasteringDisplay as MasteringDisplay, Dav1dSequenceHeader as SequenceHeader,
};

#[cfg(test)]
mod pal_uninit_tests {
    use core::mem::MaybeUninit;

    #[test]
    fn pal_idx_finish_writes_exact_bytes_to_uninit_dst_for_all_shapes() {
        for bw in [4usize, 8, 16, 32, 64] {
            for bh in [4usize, 8, 16, 32, 64] {
                for w in (4..=bw).step_by(4) {
                    for h in (4..=bh).step_by(4) {
                        let dst_bw = bw / 2;
                        let dst_len = dst_bw * bh;
                        let buf_len = (bw * h).max(dst_len);
                        let mut src = vec![0xAAu8; buf_len];
                        for y in 0..h {
                            for x in 0..w {
                                src[y * bw + x] = ((y * 7 + x * 3 + 2) & 7) as u8;
                            }
                        }

                        let mut dst = vec![MaybeUninit::uninit(); dst_len];
                        crate::common::pal::pal_idx_finish(&mut dst, &src[..bw * h], bw, bh, w, h);

                        let mut in_place = src.clone();
                        crate::common::pal::pal_idx_finish_in_place(&mut in_place, bw, bh, w, h);

                        // SAFETY: `pal_idx_finish` initializes every byte of `dst[..dst_len]`.
                        let initialized: Vec<u8> =
                            dst.iter().map(|b| unsafe { b.assume_init() }).collect();
                        assert_eq!(initialized, in_place[..dst_len]);
                    }
                }
            }
        }
    }
}
