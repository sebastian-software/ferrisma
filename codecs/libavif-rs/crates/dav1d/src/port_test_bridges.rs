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
    // SAFETY: checkasm and upstream dav1d guarantee `dst` has `(bw / 2) * bh`
    // writable bytes and `src` has at least `bw * h` readable bytes.
    if core::ptr::eq(dst, src) {
        let buf = core::slice::from_raw_parts_mut(dst, (bw * h).max((bw / 2) * bh));
        crate::common::pal::pal_idx_finish_in_place(buf, bw, bh, w, h);
    } else {
        let dst_slice = core::slice::from_raw_parts_mut(
            dst.cast::<core::mem::MaybeUninit<u8>>(),
            (bw / 2) * bh,
        );
        let src_slice = core::slice::from_raw_parts(src, bw * h);
        crate::common::pal::pal_idx_finish(dst_slice, src_slice, bw, bh, w, h);
    }
}

#[cfg_attr(feature = "port-test-bridges", no_mangle)]
#[cold]
pub unsafe extern "C" fn dav1d_pal_dsp_init(c: *mut Dav1dPalDSPContext) {
    // SAFETY: checkasm passes a valid mutable `Dav1dPalDSPContext`.
    (*c).pal_idx_finish = Some(pal_idx_finish_c);
}
