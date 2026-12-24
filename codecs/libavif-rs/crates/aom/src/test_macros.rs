//! Rust form of a production macro, exported for the original macro tests
//! (`tools/check_aom_macros.py`). Not part of a product build.

use crate::aom_dsp::odintrin::OD_DIVU_SMALL_CONSTS;

/// `OD_DIVU_SMALL` of `aom_dsp/odintrin.h`: `x / d` for `1 <= d <= 1024`.
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_port_aom_macro_OD_DIVU_SMALL"
)]
pub extern "C-unwind" fn port_aom_macro_OD_DIVU_SMALL(x: u32, d: u32) -> u32 {
    // SAFETY: nothing writes to the table, which is only writable because the
    // original exports it so. Indexing inside the block loads one pair, not the table.
    let [factor, offset] = unsafe { OD_DIVU_SMALL_CONSTS[d.wrapping_sub(1) as usize] };
    let product = u64::from(factor) * u64::from(x) + u64::from(offset);
    (product >> 32) as u32 >> d.ilog2()
}
