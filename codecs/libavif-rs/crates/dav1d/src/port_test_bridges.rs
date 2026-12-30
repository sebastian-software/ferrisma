//! Test-only C-ABI shims exported behind the `port-test-bridges` feature so
//! `tools/check_dav1d_dsp.py` and `tools/measure_dav1d_kernels.py` can load
//! safe Rust tables and functions by their original C symbol names.

#![warn(unsafe_op_in_unsafe_fn)]
#![deny(clippy::undocumented_unsafe_blocks)]

use core::ffi::c_void;
use core::mem::MaybeUninit;

use crate::common::refmvs::{load_tmvs_with, save_tmvs_with, splat_mv_row_uninit};
use crate::types::{
    mv, refmvs_block, refmvs_temporal_block, Dav1dFrameHeader, Dav1dPalDSPContext, MsacContext,
};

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

/// C-ABI `pal_idx_finish` bridge for checkasm.
///
/// # Safety
/// `src` must hold `h` rows of stride `bw` with `w` readable bytes (`bw <= 64`,
/// `h <= bh <= 64`, `w <= bw`) and `dst` must hold `(bw / 2) * bh` writable bytes.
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
    unsafe {
        for y in 0..h {
            core::ptr::copy_nonoverlapping(src.add(y * bw), scratch.as_mut_ptr().add(y * bw), w);
        }
    }
    // SAFETY: `dst` has `(bw / 2) * bh` writable (possibly uninitialized)
    // bytes and is not aliased by any live read from `src`.
    let dst_slice = unsafe {
        core::slice::from_raw_parts_mut(dst.cast::<core::mem::MaybeUninit<u8>>(), (bw / 2) * bh)
    };
    crate::common::pal::pal_idx_finish(dst_slice, &scratch[..bw * h], bw, bh, w, h);
}

/// C-ABI `dav1d_pal_dsp_init` bridge for checkasm.
///
/// # Safety
/// `c` must point to a valid, exclusively accessible `Dav1dPalDSPContext`.
#[cfg_attr(feature = "port-test-bridges", no_mangle)]
#[cold]
pub unsafe extern "C" fn dav1d_pal_dsp_init(c: *mut Dav1dPalDSPContext) {
    // SAFETY: checkasm passes a valid mutable `Dav1dPalDSPContext`.
    unsafe {
        (*c).pal_idx_finish = Some(pal_idx_finish_c);
    }
}

/// C ABI layout matching `struct refmvs_frame` in `upstream/dav1d/src/refmvs.h`.
#[repr(C)]
pub struct CRefmvsFrame {
    pub frm_hdr: *const Dav1dFrameHeader,
    pub iw4: i32,
    pub ih4: i32,
    pub iw8: i32,
    pub ih8: i32,
    pub sbsz: i32,
    pub use_ref_frame_mvs: i32,
    pub sign_bias: [u8; 7],
    pub mfmv_sign: [u8; 7],
    pub pocdiff: [i8; 7],
    pub mfmv_ref: [u8; 3],
    pub mfmv_ref2cur: [i8; 3],
    pub mfmv_ref2ref: [[u8; 7]; 3],
    pub n_mfmvs: i32,
    pub n_blocks: i32,
    pub rp: *mut refmvs_temporal_block,
    pub rp_ref: *const *mut refmvs_temporal_block,
    pub rp_proj: *mut refmvs_temporal_block,
    pub rp_stride: isize,
    pub r: *mut refmvs_block,
    pub n_tile_threads: i32,
    pub n_frame_threads: i32,
}

type CLoadTmvsFn = Option<unsafe extern "C" fn(*const CRefmvsFrame, i32, i32, i32, i32, i32)>;

type CSaveTmvsFn = Option<
    unsafe extern "C" fn(
        *mut refmvs_temporal_block,
        isize,
        *const *mut refmvs_block,
        *const u8,
        i32,
        i32,
        i32,
        i32,
    ),
>;

type CSplatMvFn =
    Option<unsafe extern "C" fn(*mut *mut refmvs_block, *const refmvs_block, i32, i32, i32)>;

/// C ABI layout matching `Dav1dRefmvsDSPContext` in `upstream/dav1d/src/refmvs.h`.
#[repr(C)]
pub struct CDav1dRefmvsDSPContext {
    pub load_tmvs: CLoadTmvsFn,
    pub save_tmvs: CSaveTmvsFn,
    pub splat_mv: CSplatMvFn,
}

/// C-ABI `load_tmvs` bridge for checkasm.
///
/// # Safety
/// `rf` must point to a valid `CRefmvsFrame` with valid `rp_proj` and initialized
/// `rp_ref` buffers covering `[row_start8, row_end8)`.
unsafe extern "C" fn load_tmvs_bridge(
    rf: *const CRefmvsFrame,
    tile_row_idx: i32,
    col_start8: i32,
    col_end8: i32,
    row_start8: i32,
    row_end8: i32,
) {
    // SAFETY: checkasm passes a valid `CRefmvsFrame` with valid `rp_proj` and
    // initialized `rp_ref[mfmv_ref[n]]` rows covering `[row_start8, row_end8)`.
    let rf_ref = unsafe { &*rf };
    let rp_proj = rf_ref.rp_proj;
    let rp_ref = rf_ref.rp_ref;
    load_tmvs_with(
        rf_ref.iw8,
        rf_ref.ih8,
        rf_ref.rp_stride as usize,
        rf_ref.n_tile_threads,
        rf_ref.n_mfmvs as usize,
        &rf_ref.mfmv_ref,
        &rf_ref.mfmv_ref2cur,
        &rf_ref.mfmv_ref2ref,
        tile_row_idx,
        col_start8,
        col_end8,
        row_start8,
        row_end8,
        |idx| {
            // SAFETY: `idx` lies within `[tile_base + (row_start8&15)*stride, ...]` allocated by caller.
            unsafe {
                let dst = rp_proj.add(idx);
                core::ptr::addr_of_mut!((*dst).mv).write_unaligned(mv::INVALID);
            }
        },
        |idx, mv_val, ref_val| {
            // SAFETY: `idx` lies within the caller's `rp_proj` projection region.
            unsafe {
                rp_proj.add(idx).write(refmvs_temporal_block {
                    mv: mv_val,
                    ref_0: ref_val,
                });
            }
        },
        |ref_idx, elem_idx| {
            // SAFETY: `rp_ref[ref_idx]` is initialized by caller for all accessed `(y, x)`.
            unsafe { (*rp_ref.add(ref_idx)).add(elem_idx).read() }
        },
    );
}

/// C-ABI `save_tmvs` bridge for checkasm.
///
/// # Safety
/// `ref_sign`, `rr`, and `rp` must satisfy checkasm's `save_tmvs` buffer bounds.
unsafe extern "C" fn save_tmvs_bridge(
    rp: *mut refmvs_temporal_block,
    stride: isize,
    rr: *const *mut refmvs_block,
    ref_sign: *const u8,
    col_end8: i32,
    row_end8: i32,
    col_start8: i32,
    row_start8: i32,
) {
    // SAFETY: checkasm passes a valid 7-byte `ref_sign` array, initialized block
    // entries at every `(rr_row, x * 2 + 1)` visited, and writable `rp` buffer.
    let sign = unsafe { ref_sign.cast::<[u8; 7]>().read() };
    save_tmvs_with(
        stride as usize,
        &sign,
        col_end8,
        row_end8,
        col_start8,
        row_start8,
        |rr_row, col| {
            // SAFETY: caller initializes `rr[rr_row][col]` for each visited block.
            unsafe { (*rr.add(rr_row)).add(col).read() }
        },
        |rp_off, tmv| {
            // SAFETY: `rp_off` lies within the caller's writable `rp` output buffer
            // (which may be uninitialized prior to this write).
            unsafe {
                rp.add(rp_off).write(tmv);
            }
        },
    );
}

/// C-ABI `splat_mv` bridge for checkasm.
///
/// # Safety
/// `rmv` must be readable and `rr[0..bh4]` must each hold `bx4 + bw4` writable blocks.
unsafe extern "C" fn splat_mv_bridge(
    rr: *mut *mut refmvs_block,
    rmv: *const refmvs_block,
    bx4: i32,
    bw4: i32,
    bh4: i32,
) {
    // SAFETY: `rmv` points to a valid `refmvs_block`.
    let block = unsafe { rmv.read() };
    let bx4 = bx4 as usize;
    let bw4 = bw4 as usize;
    let bh4 = bh4 as usize;
    for row in 0..bh4 {
        // SAFETY: `rr[row]` points to at least `bx4 + bw4` writable (possibly uninitialized)
        // `refmvs_block` slots.
        let dst = unsafe {
            let row_ptr = (*rr.add(row)).add(bx4).cast::<MaybeUninit<refmvs_block>>();
            core::slice::from_raw_parts_mut(row_ptr, bw4)
        };
        splat_mv_row_uninit(dst, block);
    }
}

/// C-ABI `dav1d_refmvs_dsp_init` bridge for checkasm.
///
/// # Safety
/// `c` must point to a valid, exclusively accessible `CDav1dRefmvsDSPContext`.
#[cfg_attr(feature = "port-test-bridges", no_mangle)]
#[cold]
pub unsafe extern "C" fn dav1d_refmvs_dsp_init(c: *mut CDav1dRefmvsDSPContext) {
    // SAFETY: checkasm passes a valid writable `Dav1dRefmvsDSPContext` pointer.
    unsafe {
        (*c).load_tmvs = Some(load_tmvs_bridge);
        (*c).save_tmvs = Some(save_tmvs_bridge);
        (*c).splat_mv = Some(splat_mv_bridge);
    }
}

/// C-ABI `dav1d_msac_init` bridge for checkasm and kernel benchmarks.
///
/// # Safety
/// `s` must point to a valid writable `MsacContext`, and `data` must point to `sz`
/// readable bytes (or be null when `sz == 0`).
#[cfg_attr(feature = "port-test-bridges", no_mangle)]
pub unsafe extern "C" fn dav1d_msac_init(
    s: *mut MsacContext,
    data: *const u8,
    sz: usize,
    disable_cdf_update_flag: i32,
) {
    // SAFETY: checkasm/bench passes a live `MsacContext` and `sz` readable bytes at `data`.
    unsafe {
        let slice = if data.is_null() {
            debug_assert_eq!(sz, 0);
            &[]
        } else {
            core::slice::from_raw_parts(data, sz)
        };
        crate::common::msac::dav1d_msac_init(&mut *s, slice, disable_cdf_update_flag != 0);
    }
}

/// C-ABI `dav1d_msac_decode_bool_equi_c` bridge for checkasm.
///
/// # Safety
/// `s` must point to a live, initialized `MsacContext` whose backing buffer is readable.
#[cfg_attr(feature = "port-test-bridges", no_mangle)]
pub unsafe extern "C" fn dav1d_msac_decode_bool_equi_c(s: *mut MsacContext) -> u32 {
    // SAFETY: checkasm passes an initialized `MsacContext` whose buffer is live.
    let mut msac = unsafe { crate::simd::Msac::from_raw(&mut *s) };
    crate::common::msac::dav1d_msac_decode_bool_equi_c(&mut msac)
}

/// C-ABI `dav1d_msac_decode_bool_c` bridge for checkasm.
///
/// # Safety
/// `s` must point to a live, initialized `MsacContext` whose backing buffer is readable.
#[cfg_attr(feature = "port-test-bridges", no_mangle)]
pub unsafe extern "C" fn dav1d_msac_decode_bool_c(s: *mut MsacContext, f: u32) -> u32 {
    // SAFETY: checkasm passes an initialized `MsacContext` whose buffer is live.
    let mut msac = unsafe { crate::simd::Msac::from_raw(&mut *s) };
    crate::common::msac::dav1d_msac_decode_bool_c(&mut msac, f)
}

/// C-ABI `dav1d_msac_decode_symbol_adapt_c` bridge for checkasm.
///
/// # Safety
/// `s` must point to a live, initialized `MsacContext` and `cdf` to `n_symbols + 1` writable entries.
#[cfg_attr(feature = "port-test-bridges", no_mangle)]
pub unsafe extern "C" fn dav1d_msac_decode_symbol_adapt_c(
    s: *mut MsacContext,
    cdf: *mut u16,
    n_symbols: usize,
) -> u32 {
    // SAFETY: checkasm passes an initialized `MsacContext` and at least `n_symbols + 1` CDF entries.
    let (mut msac, cdf) = unsafe {
        (
            crate::simd::Msac::from_raw(&mut *s),
            core::slice::from_raw_parts_mut(cdf, n_symbols + 1),
        )
    };
    crate::common::msac::dav1d_msac_decode_symbol_adapt_c(&mut msac, cdf, n_symbols)
}

/// C-ABI `dav1d_msac_decode_bool_adapt_c` bridge for checkasm.
///
/// # Safety
/// `s` must point to a live, initialized `MsacContext` and `cdf` to 2 writable entries.
#[cfg_attr(feature = "port-test-bridges", no_mangle)]
pub unsafe extern "C" fn dav1d_msac_decode_bool_adapt_c(s: *mut MsacContext, cdf: *mut u16) -> u32 {
    // SAFETY: checkasm passes an initialized `MsacContext` and a 2-entry CDF.
    let (mut msac, cdf) = unsafe {
        (
            crate::simd::Msac::from_raw(&mut *s),
            &mut *cdf.cast::<[u16; 2]>(),
        )
    };
    crate::common::msac::dav1d_msac_decode_bool_adapt_c(&mut msac, cdf)
}

/// C-ABI `dav1d_msac_decode_hi_tok_c` bridge for checkasm.
///
/// # Safety
/// `s` must point to a live, initialized `MsacContext` and `cdf` to 4 writable entries.
#[cfg_attr(feature = "port-test-bridges", no_mangle)]
pub unsafe extern "C" fn dav1d_msac_decode_hi_tok_c(s: *mut MsacContext, cdf: *mut u16) -> u32 {
    // SAFETY: checkasm passes an initialized `MsacContext` and a 4-entry CDF.
    let (mut msac, cdf) = unsafe {
        (
            crate::simd::Msac::from_raw(&mut *s),
            &mut *cdf.cast::<[u16; 4]>(),
        )
    };
    crate::common::msac::dav1d_msac_decode_hi_tok_c(&mut msac, cdf)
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
