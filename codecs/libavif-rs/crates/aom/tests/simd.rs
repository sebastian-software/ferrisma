//! Supplementary SIMD-versus-C comparisons for the hand-translated kernels in
//! `aom::simd` (ADR 0056). Each module transcribes the exact-match cases of the
//! original libaom test that instantiates the corresponding Neon functions.
//! Run with `cargo test --release -p ferrisma-libaom --test simd`.
#![allow(non_snake_case, non_upper_case_globals)]

#[path = "simd/acm_random.rs"]
mod acm_random;
#[path = "simd/cdef.rs"]
mod cdef;
#[path = "simd/cnn.rs"]
mod cnn;
#[path = "simd/highbd_inv_txfm.rs"]
mod highbd_inv_txfm;
#[path = "simd/lowbd_inv_txfm.rs"]
mod lowbd_inv_txfm;
#[path = "simd/quantize.rs"]
mod quantize;
#[path = "simd/error_block.rs"]
mod error_block;
#[path = "simd/subtract.rs"]
mod subtract;
#[path = "simd/highbd_fwd_txfm.rs"]
mod highbd_fwd_txfm;
#[path = "simd/lowbd_fwd_txfm.rs"]
mod lowbd_fwd_txfm;
#[path = "simd/fwht4x4.rs"]
mod fwht4x4;
#[path = "simd/fdct4x4.rs"]
mod fdct4x4;
#[path = "simd/sum_squares.rs"]
mod sum_squares;
#[path = "simd/sse_sum.rs"]
mod sse_sum;
#[path = "simd/hadamard.rs"]
mod hadamard;
#[path = "simd/nn_predict.rs"]
mod nn_predict;
#[path = "simd/horver_correlation.rs"]
mod horver_correlation;
#[path = "simd/encodetxb.rs"]
mod encodetxb;
#[path = "simd/mse_16bit.rs"]
mod mse_16bit;
#[path = "simd/variance.rs"]
mod variance;
#[path = "simd/blk_sse_sum.rs"]
mod blk_sse_sum;
#[path = "simd/round_shift_array.rs"]
mod round_shift_array;
#[path = "simd/model_rd.rs"]
mod model_rd;
#[path = "simd/intrapred.rs"]
mod intrapred;
#[path = "simd/lowbd_intrapred.rs"]
mod lowbd_intrapred;
#[path = "simd/dr_prediction.rs"]
mod dr_prediction;
#[path = "simd/filterintra.rs"]
mod filterintra;
#[path = "simd/intra_edge.rs"]
mod intra_edge;
#[path = "simd/loopfilter.rs"]
mod loopfilter;
#[path = "simd/restoration.rs"]
mod restoration;
#[path = "simd/cfl.rs"]
mod cfl;

/// Initialize the `av1_rtcd` dispatch table (idempotent via `OnceLock`) for
/// the current process CPU/environment configuration before calling functions
/// that invoke `av1_round_shift_array` or `av1_highbd_inv_txfm_add` via RTCD.
pub(crate) fn init_av1_rtcd() {
    #[cfg(any(target_arch = "aarch64", target_arch = "x86_64"))]
    {
        aom::av1::common::av1_rtcd::av1_rtcd();
    }
}
