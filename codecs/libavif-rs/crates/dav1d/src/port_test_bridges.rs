//! Test-only C-ABI shims exported behind the `port-test-bridges` feature so
//! `tools/check_dav1d_dsp.py` and `tools/measure_dav1d_kernels.py` can load
//! safe Rust tables and functions by their original C symbol names.

use core::ffi::c_void;

use crate::types::Dav1dPalDSPContext;

#[repr(transparent)]
pub struct SyncPtr<T>(*const T);

// SAFETY: only used for immutable `'static` scan tables in `.rodata`.
unsafe impl<T> Sync for SyncPtr<T> {}

#[cfg_attr(feature = "port-test-bridges", no_mangle)]
#[cold]
pub extern "C" fn dav1d_init_cpu() {
    crate::common::cpu::dav1d_init_cpu();
}

#[cfg_attr(feature = "port-test-bridges", no_mangle)]
#[cold]
pub extern "C" fn dav1d_set_cpu_flags_mask(mask: u32) {
    crate::common::cpu::dav1d_set_cpu_flags_mask(mask);
}

#[cfg_attr(feature = "port-test-bridges", no_mangle)]
pub extern "C" fn port_cpu_flags() -> u32 {
    crate::simd::cpu::dav1d_get_cpu_flags()
}

#[cfg_attr(feature = "port-test-bridges", no_mangle)]
pub extern "C" fn port_table_dav1d_block_dimensions() -> *const c_void {
    core::ptr::addr_of!(crate::common::tables::dav1d_block_dimensions).cast()
}

#[cfg_attr(feature = "port-test-bridges", no_mangle)]
pub extern "C" fn port_table_dav1d_txfm_dimensions() -> *const c_void {
    core::ptr::addr_of!(crate::common::tables::dav1d_txfm_dimensions).cast()
}

#[cfg_attr(feature = "port-test-bridges", no_mangle)]
pub extern "C" fn port_table_dav1d_tx_type_class() -> *const c_void {
    core::ptr::addr_of!(crate::common::tables::dav1d_tx_type_class).cast()
}

#[cfg_attr(feature = "port-test-bridges", no_mangle)]
pub extern "C" fn port_table_dav1d_sgr_params() -> *const c_void {
    core::ptr::addr_of!(crate::common::tables::dav1d_sgr_params).cast()
}

#[cfg_attr(feature = "port-test-bridges", no_mangle)]
pub static dav1d_scans: [SyncPtr<u16>; 19] = [
    SyncPtr(crate::common::scan::dav1d_scans[0].as_ptr()),
    SyncPtr(crate::common::scan::dav1d_scans[1].as_ptr()),
    SyncPtr(crate::common::scan::dav1d_scans[2].as_ptr()),
    SyncPtr(crate::common::scan::dav1d_scans[3].as_ptr()),
    SyncPtr(crate::common::scan::dav1d_scans[4].as_ptr()),
    SyncPtr(crate::common::scan::dav1d_scans[5].as_ptr()),
    SyncPtr(crate::common::scan::dav1d_scans[6].as_ptr()),
    SyncPtr(crate::common::scan::dav1d_scans[7].as_ptr()),
    SyncPtr(crate::common::scan::dav1d_scans[8].as_ptr()),
    SyncPtr(crate::common::scan::dav1d_scans[9].as_ptr()),
    SyncPtr(crate::common::scan::dav1d_scans[10].as_ptr()),
    SyncPtr(crate::common::scan::dav1d_scans[11].as_ptr()),
    SyncPtr(crate::common::scan::dav1d_scans[12].as_ptr()),
    SyncPtr(crate::common::scan::dav1d_scans[13].as_ptr()),
    SyncPtr(crate::common::scan::dav1d_scans[14].as_ptr()),
    SyncPtr(crate::common::scan::dav1d_scans[15].as_ptr()),
    SyncPtr(crate::common::scan::dav1d_scans[16].as_ptr()),
    SyncPtr(crate::common::scan::dav1d_scans[17].as_ptr()),
    SyncPtr(crate::common::scan::dav1d_scans[18].as_ptr()),
];

unsafe extern "C" fn pal_idx_finish_c(
    dst: *mut u8,
    src: *const u8,
    bw: i32,
    bh: i32,
    w: i32,
    h: i32,
) {
    let bw = bw as usize;
    let bh = bh as usize;
    let w = w as usize;
    let h = h as usize;
    let mut scratch = [0u8; 64 * 64];
    // SAFETY: `bw <= 64`, `h <= bh <= 64`, `w <= bw`, and callers guarantee
    // `src` holds `h` rows of stride `bw` with `w` readable bytes per row.
    // Copying into `scratch` before borrowing `dst` handles disjoint, equal,
    // and partially overlapping buffers soundly under Stacked and Tree Borrows,
    // and avoids creating `&mut [u8]` over uninitialized `dst` bytes.
    for y in 0..h {
        core::ptr::copy_nonoverlapping(src.add(y * bw), scratch.as_mut_ptr().add(y * bw), w);
    }
    // SAFETY: `dst` has `(bw / 2) * bh` writable (possibly uninitialized)
    // bytes and is not aliased by any live read from `src`.
    let dst_slice =
        core::slice::from_raw_parts_mut(dst.cast::<core::mem::MaybeUninit<u8>>(), (bw / 2) * bh);
    crate::common::pal::pal_idx_finish(dst_slice, &scratch[..bw * h], bw, bh, w, h);
}

#[cfg_attr(feature = "port-test-bridges", no_mangle)]
#[cold]
pub unsafe extern "C" fn dav1d_pal_dsp_init(c: *mut Dav1dPalDSPContext) {
    // SAFETY: checkasm passes a valid mutable `Dav1dPalDSPContext`.
    (*c).pal_idx_finish = Some(pal_idx_finish_c);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pal_idx_finish_c_handles_disjoint_equal_and_partial_overlap() {
        // 8x8 block with partial overlap: dst = p, src = p + 16 (and h = 4 < bh / 2 for 8x16).
        let mut buf = [0u8; 256];
        for y in 0..8 {
            for x in 0..8 {
                buf[16 + y * 8 + x] = ((y + x * 2) & 7) as u8;
            }
        }
        let mut expected = [0u8; 32];
        // SAFETY: `expected` and `buf[16..80]` are disjoint and valid.
        unsafe {
            pal_idx_finish_c(expected.as_mut_ptr(), buf.as_ptr().add(16), 8, 8, 8, 8);
            pal_idx_finish_c(buf.as_mut_ptr(), buf.as_ptr().add(16), 8, 8, 8, 8);
        }
        assert_eq!(&buf[..32], &expected);

        // Equal dst == src with h < bh / 2 (dst_len = 64 > src_len = 32).
        let mut eq_buf = [0u8; 64];
        for y in 0..4 {
            for x in 0..8 {
                eq_buf[y * 8 + x] = ((y * 5 + x) & 7) as u8;
            }
        }
        let mut eq_expected = [0u8; 64];
        // SAFETY: `eq_expected` and `eq_buf` are valid for 8x16 packing.
        unsafe {
            pal_idx_finish_c(eq_expected.as_mut_ptr(), eq_buf.as_ptr(), 8, 16, 8, 4);
            pal_idx_finish_c(eq_buf.as_mut_ptr(), eq_buf.as_ptr(), 8, 16, 8, 4);
        }
        assert_eq!(eq_buf, eq_expected);
    }
}
