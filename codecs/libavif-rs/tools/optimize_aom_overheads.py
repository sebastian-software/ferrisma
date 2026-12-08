#!/usr/bin/env python3
"""Reduce translation-induced overheads in the owned libaom Rust source (issue #121).

Usage: python3 -I tools/optimize_aom_overheads.py            apply every rewrite, re-record digests
       python3 -I tools/optimize_aom_overheads.py --check    fail if the tree differs from the output

The frozen libaom 3.15.2 translation in `crates/aom/src/libaom/` is owned code
(ADR 0059, amendment of 2026-11-15): every change is performed by a committed,
re-runnable tool whose `--check` mode runs in CI, and digests in
`crates/aom/TRANSLATION.json` are refreshed via `tools/enable_aom_dispatch.py --rehash`.

This tool applies two deterministic, behavior-preserving rewrites that eliminate
overheads introduced by mechanical C2Rust translation:

1. **Inline bitfield accessors (`BitfieldStruct`):**
   C2Rust lowers C bitfield structs (`MB_MODE_INFO` and `TokenExtra`) using
   `#[derive(BitfieldStruct)]` from `c2rust-bitfields`. Its `FieldType::get_field`
   and `FieldType::set_field` methods are compiled out-of-line in the dependency
   crate and loop bit-by-bit, costing 2-4% of all-intra encode time.
   This rewrite removes `BitfieldStruct` (and unused `use ::c2rust_bitfields;`),
   preserves the exact `#[repr(C)]` storage fields (`[u8; 2]` + padding `[u8; 7]`
   on `MB_MODE_INFO`, `[u8; 1]` on `TokenExtra`), and emits `#[inline(always)]`
   safe getters and setters with identical little-endian bit layout and
   two's-complement sign extension.

2. **Redundant zero-initialization of audited hot C stack buffers:**
   C2Rust initializes every uninitialized C local array with `[0; N]`, causing
   large `memset`/`bzero` calls on hot all-intra encode paths where C leaves the
   buffer uninitialized and initializes only the active sub-region before reading.
   Each listed site has been audited against the upstream C source and rewritten
   to `core::mem::MaybeUninit::uninit()` accessed exclusively through raw
   pointers (never calling `assume_init()` on partially initialized storage).

The tool is idempotent: running it on its own output makes no changes.
"""
import hashlib
import json
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
PRODUCTION_SPLIT = '\n#[cfg(feature = "port-test-bridges")]'

BITFIELD_STRUCT_RE = re.compile(
    r'#\[derive\(Copy, Clone, BitfieldStruct\)\]\n'
    r'#\[repr\(C\)\]\n'
    r'pub struct (\w+) \{\n'
    r'(.*?)'
    r'\n\}',
    re.S,
)
BITFIELD_ATTR_RE = re.compile(
    r'^    #\[bitfield\(name = "(\w+)", ty = "([^"]+)", bits = "(\d+)\.\.=(\d+)"\)\]$'
)
BITFIELD_PADDING_RE = re.compile(r'^    #\[bitfield\(padding\)\]$')
STORAGE_FIELD_RE = re.compile(r'^    pub (\w+): \[u8; (\d+)\],$')
BITFIELD_IMPORT = 'use ::c2rust_bitfields;\n'

# Canonical bitfield layouts in libaom (verified by --check against the
# generated impl blocks in every unit that defines the struct).
CANONICAL_BITFIELD_SPECS = {
    'MB_MODE_INFO': (
        'segment_id_seg_id_predicted_ref_mv_idx_skip_mode_use_intrabc_comp_group_idx_compound_idx_use_wedge_interintra_cdef_strength',
        2,
        [
            ('segment_id', 'uint8_t', 0, 2),
            ('seg_id_predicted', 'uint8_t', 3, 3),
            ('ref_mv_idx', 'uint8_t', 4, 5),
            ('skip_mode', 'uint8_t', 6, 6),
            ('use_intrabc', 'uint8_t', 7, 7),
            ('comp_group_idx', 'uint8_t', 8, 8),
            ('compound_idx', 'uint8_t', 9, 9),
            ('use_wedge_interintra', 'uint8_t', 10, 10),
            ('cdef_strength', 'int8_t', 11, 14),
        ],
    ),
    'TokenExtra': (
        'token_reserved_color_ctx',
        1,
        [
            ('token', 'uint8_t', 0, 2),
            ('reserved', 'uint8_t', 3, 3),
            ('color_ctx', 'int8_t', 4, 7),
        ],
    ),
}

# Audited hot C stack arrays left uninitialized in upstream libaom 3.15.2.
# Each entry replaces `[0; N]` with `core::mem::MaybeUninit::uninit()` and
# updates only pointer/element accesses to that local variable.
ZERO_INIT_EDITS = [
    dict(
        file='crates/aom/src/libaom/av1/encoder/tx_search.rs',
        why='dist_block_px_domain: recon16[4096] (8 KiB) written by convolve_copy over bsw x bsh',
        old=(
            '    let mut recon16: crate::platform::Aligned16<[uint16_t; 4096]> = crate::platform::Aligned16([0; 4096]);\n'
            '    if is_cur_buf_hbd(xd) != 0 {\n'
            '        recon = (recon16.0.as_mut_ptr() as uintptr_t >> 1 as core::ffi::c_int)\n'
        ),
        new=(
            '    let mut recon16 = crate::platform::Aligned16(core::mem::MaybeUninit::<[uint16_t; 4096]>::uninit());\n'
            '    if is_cur_buf_hbd(xd) != 0 {\n'
            '        recon = (recon16.0.as_mut_ptr() as uintptr_t >> 1 as core::ffi::c_int)\n'
        ),
    ),
    dict(
        file='crates/aom/src/libaom/av1/encoder/txb_rdopt.rs',
        why='av1_optimize_txb: levels_buf[1312] initialized by av1_txb_init_levels when eob > 1 (unused when eob == 1)',
        old=(
            '    let mut levels_buf: [uint8_t; 1312] = [0; 1312];\n'
            '    let levels: *mut uint8_t = set_levels(levels_buf.as_mut_ptr(), height)\n'
            '        as *mut uint8_t;\n'
            '    if eob > 1 as core::ffi::c_int {\n'
        ),
        new=(
            '    let mut levels_buf = core::mem::MaybeUninit::<[uint8_t; 1312]>::uninit();\n'
            '    let levels: *mut uint8_t = set_levels(levels_buf.as_mut_ptr() as *mut uint8_t, height)\n'
            '        as *mut uint8_t;\n'
            '    if eob > 1 as core::ffi::c_int {\n'
        ),
    ),
    dict(
        file='crates/aom/src/libaom/av1/encoder/txb_rdopt.rs',
        why='cost_coeffs_txb: levels_buf[1312] and coeff_contexts[4096] (5.4 KiB) written before read',
        old=(
            '    let mut levels_buf: [uint8_t; 1312] = [0; 1312];\n'
            '    let levels: *mut uint8_t = set_levels(levels_buf.as_mut_ptr(), height)\n'
            '        as *mut uint8_t;\n'
            '    let mut coeff_contexts: crate::platform::Aligned16<[int8_t; 4096]> = crate::platform::Aligned16([0; 4096]);\n'
        ),
        new=(
            '    let mut levels_buf = core::mem::MaybeUninit::<[uint8_t; 1312]>::uninit();\n'
            '    let levels: *mut uint8_t = set_levels(levels_buf.as_mut_ptr() as *mut uint8_t, height)\n'
            '        as *mut uint8_t;\n'
            '    let mut coeff_contexts = crate::platform::Aligned16(core::mem::MaybeUninit::<[int8_t; 4096]>::uninit());\n'
        ),
    ),
    dict(
        file='crates/aom/src/libaom/av1/encoder/txb_rdopt.rs',
        why='cost_coeffs_txb: pass coeff_contexts as *mut int8_t and read initialized entries via raw pointer',
        old=(
            '        )(levels, scan, eob, tx_size, tx_class, coeff_contexts.0.as_mut_ptr());\n'
            '    let mut lps_cost: *const [core::ffi::c_int; 26] = ((*coeff_costs).lps_cost).as_ptr()\n'
            '        as *const [core::ffi::c_int; 26];\n'
            '    let mut c: core::ffi::c_int = eob - 1 as core::ffi::c_int;\n'
            '    let pos: core::ffi::c_int = *scan.offset(c as isize) as core::ffi::c_int;\n'
            '    let v: tran_low_t = *qcoeff.offset(pos as isize);\n'
            '    if v != 0 {\n'
            '        let sign: core::ffi::c_int = if v < 0 as tran_low_t {\n'
            '            -(1 as core::ffi::c_int)\n'
            '        } else {\n'
            '            0 as core::ffi::c_int\n'
            '        };\n'
            '        let level: core::ffi::c_int = (v as core::ffi::c_int ^ sign) - sign;\n'
            '        let coeff_ctx: core::ffi::c_int = coeff_contexts.0[pos as usize]\n'
            '            as core::ffi::c_int;\n'
        ),
        new=(
            '        )(levels, scan, eob, tx_size, tx_class, coeff_contexts.0.as_mut_ptr() as *mut int8_t);\n'
            '    let mut lps_cost: *const [core::ffi::c_int; 26] = ((*coeff_costs).lps_cost).as_ptr()\n'
            '        as *const [core::ffi::c_int; 26];\n'
            '    let mut c: core::ffi::c_int = eob - 1 as core::ffi::c_int;\n'
            '    let pos: core::ffi::c_int = *scan.offset(c as isize) as core::ffi::c_int;\n'
            '    let v: tran_low_t = *qcoeff.offset(pos as isize);\n'
            '    if v != 0 {\n'
            '        let sign: core::ffi::c_int = if v < 0 as tran_low_t {\n'
            '            -(1 as core::ffi::c_int)\n'
            '        } else {\n'
            '            0 as core::ffi::c_int\n'
            '        };\n'
            '        let level: core::ffi::c_int = (v as core::ffi::c_int ^ sign) - sign;\n'
            '        let coeff_ctx: core::ffi::c_int = *(coeff_contexts.0.as_ptr() as *const int8_t).offset(pos as isize)\n'
            '            as core::ffi::c_int;\n'
        ),
    ),
    dict(
        file='crates/aom/src/libaom/av1/encoder/txb_rdopt.rs',
        why='cost_coeffs_txb: read coeff_contexts[pos_0] via raw pointer',
        old=(
            '        let coeff_ctx_0: core::ffi::c_int = coeff_contexts.0[pos_0 as usize]\n'
            '            as core::ffi::c_int;\n'
        ),
        new=(
            '        let coeff_ctx_0: core::ffi::c_int = *(coeff_contexts.0.as_ptr() as *const int8_t).offset(pos_0 as isize)\n'
            '            as core::ffi::c_int;\n'
        ),
    ),
    dict(
        file='crates/aom/src/libaom/av1/encoder/txb_rdopt.rs',
        why='cost_coeffs_txb: read coeff_contexts[pos_1] via raw pointer',
        old=(
            '    let coeff_ctx_1: core::ffi::c_int = coeff_contexts.0[pos_1 as usize]\n'
            '        as core::ffi::c_int;\n'
        ),
        new=(
            '    let coeff_ctx_1: core::ffi::c_int = *(coeff_contexts.0.as_ptr() as *const int8_t).offset(pos_1 as isize)\n'
            '        as core::ffi::c_int;\n'
        ),
    ),
    dict(
        file='crates/aom/src/libaom/av1/encoder/encodetxb.rs',
        why='av1_write_coeffs_txb: levels_buf[1312] and coeff_contexts[4096] (5.4 KiB) initialized before read',
        old=(
            '    let mut levels_buf: [uint8_t; 1312] = [0; 1312];\n'
            '    let levels: *mut uint8_t = set_levels(levels_buf.as_mut_ptr(), height)\n'
            '        as *mut uint8_t;\n'
            '    let mut tcoeff_txb: *const tran_low_t = ((*cb_coef_buff).tcoeff[plane as usize])\n'
            '        .offset(\n'
            '            (*(*x).mbmi_ext_frame).cb_offset[plane_type as usize] as core::ffi::c_int\n'
            '                as isize,\n'
            '        );\n'
            '    let mut tcoeff: *const tran_low_t = tcoeff_txb\n'
            '        .offset((block << 4 as core::ffi::c_int) as isize);\n'
            '    av1_txb_init_levels\n'
            '        .expect("non-null function pointer")(tcoeff, width, height, levels);\n'
            '    let scan_order: *const SCAN_ORDER = get_scan(tx_size, tx_type) as *const SCAN_ORDER;\n'
            '    let scan: *const int16_t = (*scan_order).scan;\n'
            '    let mut coeff_contexts: crate::platform::Aligned16<[int8_t; 4096]> = crate::platform::Aligned16([0; 4096]);\n'
            '    av1_get_nz_map_contexts\n'
            '        .expect(\n'
            '            "non-null function pointer",\n'
            '        )(\n'
            '        levels,\n'
            '        scan,\n'
            '        eob as core::ffi::c_int,\n'
            '        tx_size,\n'
            '        tx_class,\n'
            '        coeff_contexts.0.as_mut_ptr(),\n'
            '    );\n'
            '    let bhl: core::ffi::c_int = get_txb_bhl(tx_size) as core::ffi::c_int;\n'
            '    let mut c: core::ffi::c_int = eob as core::ffi::c_int - 1 as core::ffi::c_int;\n'
            '    while c >= 0 as core::ffi::c_int {\n'
            '        let pos: core::ffi::c_int = *scan.offset(c as isize) as core::ffi::c_int;\n'
            '        let coeff_ctx: core::ffi::c_int = coeff_contexts.0[pos as usize]\n'
            '            as core::ffi::c_int;\n'
        ),
        new=(
            '    let mut levels_buf = core::mem::MaybeUninit::<[uint8_t; 1312]>::uninit();\n'
            '    let levels: *mut uint8_t = set_levels(levels_buf.as_mut_ptr() as *mut uint8_t, height)\n'
            '        as *mut uint8_t;\n'
            '    let mut tcoeff_txb: *const tran_low_t = ((*cb_coef_buff).tcoeff[plane as usize])\n'
            '        .offset(\n'
            '            (*(*x).mbmi_ext_frame).cb_offset[plane_type as usize] as core::ffi::c_int\n'
            '                as isize,\n'
            '        );\n'
            '    let mut tcoeff: *const tran_low_t = tcoeff_txb\n'
            '        .offset((block << 4 as core::ffi::c_int) as isize);\n'
            '    av1_txb_init_levels\n'
            '        .expect("non-null function pointer")(tcoeff, width, height, levels);\n'
            '    let scan_order: *const SCAN_ORDER = get_scan(tx_size, tx_type) as *const SCAN_ORDER;\n'
            '    let scan: *const int16_t = (*scan_order).scan;\n'
            '    let mut coeff_contexts = crate::platform::Aligned16(core::mem::MaybeUninit::<[int8_t; 4096]>::uninit());\n'
            '    av1_get_nz_map_contexts\n'
            '        .expect(\n'
            '            "non-null function pointer",\n'
            '        )(\n'
            '        levels,\n'
            '        scan,\n'
            '        eob as core::ffi::c_int,\n'
            '        tx_size,\n'
            '        tx_class,\n'
            '        coeff_contexts.0.as_mut_ptr() as *mut int8_t,\n'
            '    );\n'
            '    let bhl: core::ffi::c_int = get_txb_bhl(tx_size) as core::ffi::c_int;\n'
            '    let mut c: core::ffi::c_int = eob as core::ffi::c_int - 1 as core::ffi::c_int;\n'
            '    while c >= 0 as core::ffi::c_int {\n'
            '        let pos: core::ffi::c_int = *scan.offset(c as isize) as core::ffi::c_int;\n'
            '        let coeff_ctx: core::ffi::c_int = *(coeff_contexts.0.as_ptr() as *const int8_t).offset(pos as isize)\n'
            '            as core::ffi::c_int;\n'
        ),
    ),
    dict(
        file='crates/aom/src/libaom/av1/encoder/encodetxb.rs',
        why='av1_update_and_record_txb_context: levels_buf[1312] and coeff_contexts[4096] (5.4 KiB) initialized before read',
        old=(
            '        let mut levels_buf: [uint8_t; 1312] = [0; 1312];\n'
            '        let levels: *mut uint8_t = set_levels(levels_buf.as_mut_ptr(), height)\n'
            '            as *mut uint8_t;\n'
            '        av1_txb_init_levels\n'
            '            .expect("non-null function pointer")(tcoeff, width, height, levels);\n'
            '        update_tx_type_count(\n'
            '            cpi,\n'
            '            cm,\n'
            '            xd,\n'
            '            blk_row,\n'
            '            blk_col,\n'
            '            plane,\n'
            '            tx_size,\n'
            '            (*td).counts,\n'
            '            allow_update_cdf,\n'
            '        );\n'
            '        let tx_class: TX_CLASS = tx_type_to_class[tx_type as usize];\n'
            '        let scan: *const int16_t = (*scan_order).scan;\n'
            '        (*td).rd_counts.tx_type_used[tx_size as usize][tx_type as usize] += 1;\n'
            '        update_eob_context(eob, tx_size, tx_class, plane_type, ec_ctx, allow_update_cdf);\n'
            '        let mut coeff_contexts: crate::platform::Aligned16<[int8_t; 4096]> = crate::platform::Aligned16([0; 4096]);\n'
            '        av1_get_nz_map_contexts\n'
            '            .expect(\n'
            '                "non-null function pointer",\n'
            '            )(levels, scan, eob, tx_size, tx_class, coeff_contexts.0.as_mut_ptr());\n'
            '        let mut c: core::ffi::c_int = eob - 1 as core::ffi::c_int;\n'
            '        while c >= 0 as core::ffi::c_int {\n'
            '            let pos: core::ffi::c_int = *scan.offset(c as isize) as core::ffi::c_int;\n'
            '            let coeff_ctx: core::ffi::c_int = coeff_contexts.0[pos as usize]\n'
            '                as core::ffi::c_int;\n'
        ),
        new=(
            '        let mut levels_buf = core::mem::MaybeUninit::<[uint8_t; 1312]>::uninit();\n'
            '        let levels: *mut uint8_t = set_levels(levels_buf.as_mut_ptr() as *mut uint8_t, height)\n'
            '            as *mut uint8_t;\n'
            '        av1_txb_init_levels\n'
            '            .expect("non-null function pointer")(tcoeff, width, height, levels);\n'
            '        update_tx_type_count(\n'
            '            cpi,\n'
            '            cm,\n'
            '            xd,\n'
            '            blk_row,\n'
            '            blk_col,\n'
            '            plane,\n'
            '            tx_size,\n'
            '            (*td).counts,\n'
            '            allow_update_cdf,\n'
            '        );\n'
            '        let tx_class: TX_CLASS = tx_type_to_class[tx_type as usize];\n'
            '        let scan: *const int16_t = (*scan_order).scan;\n'
            '        (*td).rd_counts.tx_type_used[tx_size as usize][tx_type as usize] += 1;\n'
            '        update_eob_context(eob, tx_size, tx_class, plane_type, ec_ctx, allow_update_cdf);\n'
            '        let mut coeff_contexts = crate::platform::Aligned16(core::mem::MaybeUninit::<[int8_t; 4096]>::uninit());\n'
            '        av1_get_nz_map_contexts\n'
            '            .expect(\n'
            '                "non-null function pointer",\n'
            '            )(levels, scan, eob, tx_size, tx_class, coeff_contexts.0.as_mut_ptr() as *mut int8_t);\n'
            '        let mut c: core::ffi::c_int = eob - 1 as core::ffi::c_int;\n'
            '        while c >= 0 as core::ffi::c_int {\n'
            '            let pos: core::ffi::c_int = *scan.offset(c as isize) as core::ffi::c_int;\n'
            '            let coeff_ctx: core::ffi::c_int = *(coeff_contexts.0.as_ptr() as *const int8_t).offset(pos as isize)\n'
            '                as core::ffi::c_int;\n'
        ),
    ),
    dict(
        file='crates/aom/src/libaom/av1/encoder/palette.rs',
        why='av1_rd_pick_palette_intra_sby: count_buf[4096] (16 KiB) and count_buf_8bit[256] (1 KiB) memset by av1_count_colors*',
        old=(
            '    let mut count_buf: [core::ffi::c_int; 4096] = [0; 4096];\n'
            '    let mut colors: core::ffi::c_int = 0;\n'
            '    let mut colors_threshold: core::ffi::c_int = 0 as core::ffi::c_int;\n'
            '    if is_hbd != 0 {\n'
            '        let mut count_buf_8bit: [core::ffi::c_int; 256] = [0; 256];\n'
            '        av1_count_colors_highbd(\n'
            '            src,\n'
            '            src_stride,\n'
            '            rows,\n'
            '            cols,\n'
            '            bit_depth,\n'
            '            count_buf.as_mut_ptr(),\n'
            '            count_buf_8bit.as_mut_ptr(),\n'
            '            &raw mut colors_threshold,\n'
            '            &raw mut colors,\n'
            '        );\n'
            '    } else {\n'
            '        av1_count_colors(\n'
            '            src,\n'
            '            src_stride,\n'
            '            rows,\n'
            '            cols,\n'
            '            count_buf.as_mut_ptr(),\n'
            '            &raw mut colors,\n'
            '        );\n'
        ),
        new=(
            '    let mut count_buf = core::mem::MaybeUninit::<[core::ffi::c_int; 4096]>::uninit();\n'
            '    let mut colors: core::ffi::c_int = 0;\n'
            '    let mut colors_threshold: core::ffi::c_int = 0 as core::ffi::c_int;\n'
            '    if is_hbd != 0 {\n'
            '        let mut count_buf_8bit = core::mem::MaybeUninit::<[core::ffi::c_int; 256]>::uninit();\n'
            '        av1_count_colors_highbd(\n'
            '            src,\n'
            '            src_stride,\n'
            '            rows,\n'
            '            cols,\n'
            '            bit_depth,\n'
            '            count_buf.as_mut_ptr() as *mut core::ffi::c_int,\n'
            '            count_buf_8bit.as_mut_ptr() as *mut core::ffi::c_int,\n'
            '            &raw mut colors_threshold,\n'
            '            &raw mut colors,\n'
            '        );\n'
            '    } else {\n'
            '        av1_count_colors(\n'
            '            src,\n'
            '            src_stride,\n'
            '            rows,\n'
            '            cols,\n'
            '            count_buf.as_mut_ptr() as *mut core::ffi::c_int,\n'
            '            &raw mut colors,\n'
            '        );\n'
        ),
    ),
    dict(
        file='crates/aom/src/libaom/av1/encoder/palette.rs',
        why='av1_rd_pick_palette_intra_sby: pass count_buf to find_top_colors as *const c_int',
        old=(
            '        find_top_colors(\n'
            '            count_buf.as_mut_ptr(),\n'
            '            bit_depth,\n'
        ),
        new=(
            '        find_top_colors(\n'
            '            count_buf.as_ptr() as *const core::ffi::c_int,\n'
            '            bit_depth,\n'
        ),
    ),
    dict(
        file='crates/aom/src/libaom/av1/encoder/palette.rs',
        why='av1_rd_pick_palette_intra_sbuv: count_buf[4096] (16 KiB), count_buf_8bit[256], count_buf_0[256] memset by av1_count_colors*',
        old=(
            '    if (*seq_params).use_highbitdepth != 0 {\n'
            '        let mut count_buf: [core::ffi::c_int; 4096] = [0; 4096];\n'
            '        let mut count_buf_8bit: [core::ffi::c_int; 256] = [0; 256];\n'
            '        av1_count_colors_highbd(\n'
            '            src_u,\n'
            '            src_stride,\n'
            '            rows,\n'
            '            cols,\n'
            '            (*seq_params).bit_depth as core::ffi::c_int,\n'
            '            count_buf.as_mut_ptr(),\n'
            '            count_buf_8bit.as_mut_ptr(),\n'
            '            &raw mut colors_threshold_u,\n'
            '            &raw mut colors_u,\n'
            '        );\n'
            '        av1_count_colors_highbd(\n'
            '            src_v,\n'
            '            src_stride,\n'
            '            rows,\n'
            '            cols,\n'
            '            (*seq_params).bit_depth as core::ffi::c_int,\n'
            '            count_buf.as_mut_ptr(),\n'
            '            count_buf_8bit.as_mut_ptr(),\n'
            '            &raw mut colors_threshold_v,\n'
            '            &raw mut colors_v,\n'
            '        );\n'
            '    } else {\n'
            '        let mut count_buf_0: [core::ffi::c_int; 256] = [0; 256];\n'
            '        av1_count_colors(\n'
            '            src_u,\n'
            '            src_stride,\n'
            '            rows,\n'
            '            cols,\n'
            '            count_buf_0.as_mut_ptr(),\n'
            '            &raw mut colors_u,\n'
            '        );\n'
            '        av1_count_colors(\n'
            '            src_v,\n'
            '            src_stride,\n'
            '            rows,\n'
            '            cols,\n'
            '            count_buf_0.as_mut_ptr(),\n'
            '            &raw mut colors_v,\n'
            '        );\n'
        ),
        new=(
            '    if (*seq_params).use_highbitdepth != 0 {\n'
            '        let mut count_buf = core::mem::MaybeUninit::<[core::ffi::c_int; 4096]>::uninit();\n'
            '        let mut count_buf_8bit = core::mem::MaybeUninit::<[core::ffi::c_int; 256]>::uninit();\n'
            '        av1_count_colors_highbd(\n'
            '            src_u,\n'
            '            src_stride,\n'
            '            rows,\n'
            '            cols,\n'
            '            (*seq_params).bit_depth as core::ffi::c_int,\n'
            '            count_buf.as_mut_ptr() as *mut core::ffi::c_int,\n'
            '            count_buf_8bit.as_mut_ptr() as *mut core::ffi::c_int,\n'
            '            &raw mut colors_threshold_u,\n'
            '            &raw mut colors_u,\n'
            '        );\n'
            '        av1_count_colors_highbd(\n'
            '            src_v,\n'
            '            src_stride,\n'
            '            rows,\n'
            '            cols,\n'
            '            (*seq_params).bit_depth as core::ffi::c_int,\n'
            '            count_buf.as_mut_ptr() as *mut core::ffi::c_int,\n'
            '            count_buf_8bit.as_mut_ptr() as *mut core::ffi::c_int,\n'
            '            &raw mut colors_threshold_v,\n'
            '            &raw mut colors_v,\n'
            '        );\n'
            '    } else {\n'
            '        let mut count_buf_0 = core::mem::MaybeUninit::<[core::ffi::c_int; 256]>::uninit();\n'
            '        av1_count_colors(\n'
            '            src_u,\n'
            '            src_stride,\n'
            '            rows,\n'
            '            cols,\n'
            '            count_buf_0.as_mut_ptr() as *mut core::ffi::c_int,\n'
            '            &raw mut colors_u,\n'
            '        );\n'
            '        av1_count_colors(\n'
            '            src_v,\n'
            '            src_stride,\n'
            '            rows,\n'
            '            cols,\n'
            '            count_buf_0.as_mut_ptr() as *mut core::ffi::c_int,\n'
            '            &raw mut colors_v,\n'
            '        );\n'
        ),
    ),
    dict(
        file='crates/aom/src/libaom/av1/encoder/palette.rs',
        why='av1_k_means_dim1: indices_tmp[4096] (4 KiB) written over 0..n before read',
        old=(
            '    let mut centroids_tmp: [int16_t; 8] = [0; 8];\n'
            '    let mut indices_tmp: [uint8_t; 4096] = [0; 4096];\n'
            '    let mut meta_centroids: [*mut int16_t; 2] = [centroids, centroids_tmp.as_mut_ptr()];\n'
            '    let mut meta_indices: [*mut uint8_t; 2] = [indices, indices_tmp.as_mut_ptr()];\n'
        ),
        new=(
            '    let mut centroids_tmp: [int16_t; 8] = [0; 8];\n'
            '    let mut indices_tmp = core::mem::MaybeUninit::<[uint8_t; 4096]>::uninit();\n'
            '    let mut meta_centroids: [*mut int16_t; 2] = [centroids, centroids_tmp.as_mut_ptr()];\n'
            '    let mut meta_indices: [*mut uint8_t; 2] = [indices, indices_tmp.as_mut_ptr() as *mut uint8_t];\n'
        ),
    ),
    dict(
        file='crates/aom/src/libaom/av1/encoder/palette.rs',
        why='av1_k_means_dim2: indices_tmp[4096] (4 KiB) written over 0..n before read',
        old=(
            '    let mut centroids_tmp: [int16_t; 16] = [0; 16];\n'
            '    let mut indices_tmp: [uint8_t; 4096] = [0; 4096];\n'
            '    let mut meta_centroids: [*mut int16_t; 2] = [centroids, centroids_tmp.as_mut_ptr()];\n'
            '    let mut meta_indices: [*mut uint8_t; 2] = [indices, indices_tmp.as_mut_ptr()];\n'
        ),
        new=(
            '    let mut centroids_tmp: [int16_t; 16] = [0; 16];\n'
            '    let mut indices_tmp = core::mem::MaybeUninit::<[uint8_t; 4096]>::uninit();\n'
            '    let mut meta_centroids: [*mut int16_t; 2] = [centroids, centroids_tmp.as_mut_ptr()];\n'
            '    let mut meta_indices: [*mut uint8_t; 2] = [indices, indices_tmp.as_mut_ptr() as *mut uint8_t];\n'
        ),
    ),
    dict(
        file='crates/aom/src/libaom/av1/encoder/pickcdef.rs',
        why='get_filt_error: tmp_dst8[16384] (16 KiB) written by av1_cdef_filter_fb before aom_sse',
        old=(
            '                let mut tmp_dst8: crate::platform::Aligned32<[uint8_t; 16384]> = crate::platform::Aligned32([0; 16384]);\n'
            '                av1_cdef_filter_fb(\n'
            '                    tmp_dst8.0.as_mut_ptr(),\n'
        ),
        new=(
            '                let mut tmp_dst8 = crate::platform::Aligned32(core::mem::MaybeUninit::<[uint8_t; 16384]>::uninit());\n'
            '                av1_cdef_filter_fb(\n'
            '                    tmp_dst8.0.as_mut_ptr() as *mut uint8_t,\n'
        ),
    ),
    dict(
        file='crates/aom/src/libaom/av1/encoder/pickcdef.rs',
        why='get_filt_error: pass tmp_dst8 to aom_sse as *const uint8_t',
        old=(
            '                    &raw mut *ref_buffer.offset(buf_offset as isize),\n'
            '                    ref_stride,\n'
            '                    tmp_dst8.0.as_mut_ptr(),\n'
        ),
        new=(
            '                    &raw mut *ref_buffer.offset(buf_offset as isize),\n'
            '                    ref_stride,\n'
            '                    tmp_dst8.0.as_ptr() as *const uint8_t,\n'
        ),
    ),
    dict(
        file='crates/aom/src/libaom/av1/encoder/pickcdef.rs',
        why='get_filt_error: tmp_dst8_0[16384] (16 KiB) written by av1_cdef_filter_fb before aom_sse',
        old=(
            '            let mut tmp_dst8_0: crate::platform::Aligned32<[uint8_t; 16384]> = crate::platform::Aligned32([0; 16384]);\n'
            '            av1_cdef_filter_fb(\n'
            '                tmp_dst8_0.0.as_mut_ptr(),\n'
        ),
        new=(
            '            let mut tmp_dst8_0 = crate::platform::Aligned32(core::mem::MaybeUninit::<[uint8_t; 16384]>::uninit());\n'
            '            av1_cdef_filter_fb(\n'
            '                tmp_dst8_0.0.as_mut_ptr() as *mut uint8_t,\n'
        ),
    ),
    dict(
        file='crates/aom/src/libaom/av1/encoder/pickcdef.rs',
        why='get_filt_error: pass tmp_dst8_0 offset to aom_sse as *const uint8_t',
        old=(
            '                            &raw mut *tmp_dst8_0.0\n'
            '                                .as_mut_ptr()\n'
            '                                .offset(tmp_buf_offset as isize),\n'
        ),
        new=(
            '                            (tmp_dst8_0.0.as_ptr() as *const uint8_t)\n'
            '                                .offset(tmp_buf_offset as isize),\n'
        ),
    ),
    dict(
        file='crates/aom/src/libaom/av1/encoder/pickcdef.rs',
        why='get_filt_error: tmp_dst[16384] (32 KiB) written by av1_cdef_filter_fb before compute_cdef_dist_fn',
        old=(
            '        let mut tmp_dst: crate::platform::Aligned32<[uint16_t; 16384]> = crate::platform::Aligned32([0; 16384]);\n'
            '        av1_cdef_filter_fb(\n'
            '            0 as *mut uint8_t,\n'
            '            tmp_dst.0.as_mut_ptr(),\n'
        ),
        new=(
            '        let mut tmp_dst = crate::platform::Aligned32(core::mem::MaybeUninit::<[uint16_t; 16384]>::uninit());\n'
            '        av1_cdef_filter_fb(\n'
            '            0 as *mut uint8_t,\n'
            '            tmp_dst.0.as_mut_ptr() as *mut uint16_t,\n'
        ),
    ),
    dict(
        file='crates/aom/src/libaom/av1/encoder/pickcdef.rs',
        why='get_filt_error: pass tmp_dst to compute_cdef_dist_fn as *mut uint16_t',
        old=(
            '            ref_buffer as *mut core::ffi::c_void,\n'
            '            ref_stride,\n'
            '            tmp_dst.0.as_mut_ptr(),\n'
        ),
        new=(
            '            ref_buffer as *mut core::ffi::c_void,\n'
            '            ref_stride,\n'
            '            tmp_dst.0.as_mut_ptr() as *mut uint16_t,\n'
        ),
    ),
    dict(
        file='crates/aom/src/libaom/av1/encoder/pickcdef.rs',
        why='av1_cdef_mse_calc_block: inbuf[19008] (38 KiB) and dlist[1024] (2 KiB) filled before read',
        old=(
            '    let mut inbuf: crate::platform::Aligned32<[uint16_t; 19008]> = crate::platform::Aligned32([0; 19008]);\n'
            '    let mut dlist: [cdef_list; 1024] = [cdef_list { by: 0, bx: 0 }; 1024];\n'
        ),
        new=(
            '    let mut inbuf = crate::platform::Aligned32(core::mem::MaybeUninit::<[uint16_t; 19008]>::uninit());\n'
            '    let mut dlist = core::mem::MaybeUninit::<[cdef_list; 1024]>::uninit();\n'
        ),
    ),
    dict(
        file='crates/aom/src/libaom/av1/encoder/pickcdef.rs',
        why='av1_cdef_mse_calc_block: compute in_0 from MaybeUninit inbuf',
        old=(
            '    let in_0: *mut uint16_t = inbuf.0\n'
            '        .as_mut_ptr()\n'
            '        .offset((CDEF_VBORDER * CDEF_BSTRIDE) as isize)\n'
            '        .offset(CDEF_HBORDER as isize);\n'
        ),
        new=(
            '    let in_0: *mut uint16_t = (inbuf.0.as_mut_ptr() as *mut uint16_t)\n'
            '        .offset((CDEF_VBORDER * CDEF_BSTRIDE) as isize)\n'
            '        .offset(CDEF_HBORDER as isize);\n'
        ),
    ),
    dict(
        file='crates/aom/src/libaom/av1/encoder/pickcdef.rs',
        why='av1_cdef_mse_calc_block: pass dlist to av1_cdef_compute_sb_list as *mut cdef_list',
        old=(
            '    let cdef_count: core::ffi::c_int = av1_cdef_compute_sb_list(\n'
            '        mi_params,\n'
            '        fbr * MI_SIZE_64X64,\n'
            '        fbc * MI_SIZE_64X64,\n'
            '        dlist.as_mut_ptr(),\n'
            '        bs,\n'
            '    ) as core::ffi::c_int;\n'
        ),
        new=(
            '    let cdef_count: core::ffi::c_int = av1_cdef_compute_sb_list(\n'
            '        mi_params,\n'
            '        fbr * MI_SIZE_64X64,\n'
            '        fbc * MI_SIZE_64X64,\n'
            '        dlist.as_mut_ptr() as *mut cdef_list,\n'
            '        bs,\n'
            '    ) as core::ffi::c_int;\n'
        ),
    ),
    dict(
        file='crates/aom/src/libaom/av1/encoder/pickcdef.rs',
        why='av1_cdef_mse_calc_block: pass inbuf and dlist as typed raw pointers',
        old=(
            '            fill_borders_for_fbs_on_frame_boundary(\n'
            '                inbuf.0.as_mut_ptr(),\n'
            '                hfilt_size,\n'
            '                vfilt_size,\n'
            '                is_fb_on_frm_left_boundary,\n'
            '                is_fb_on_frm_right_boundary,\n'
            '                is_fb_on_frm_top_boundary,\n'
            '                is_fb_on_frm_bottom_boundary,\n'
            '            );\n'
            '            let mut gi_0: core::ffi::c_int = 0 as core::ffi::c_int;\n'
            '            while gi_0 < (*cdef_search_ctx).total_strengths {\n'
            '                let mut pri_strength: core::ffi::c_int = 0;\n'
            '                let mut sec_strength: core::ffi::c_int = 0;\n'
            '                get_cdef_filter_strengths(\n'
            '                    (*cdef_search_ctx).pick_method as CDEF_PICK_METHOD,\n'
            '                    &raw mut pri_strength,\n'
            '                    &raw mut sec_strength,\n'
            '                    gi_0,\n'
            '                );\n'
            '                let curr_mse: uint64_t = get_filt_error(\n'
            '                    cdef_search_ctx,\n'
            '                    &raw mut pd,\n'
            '                    dlist.as_mut_ptr(),\n'
        ),
        new=(
            '            fill_borders_for_fbs_on_frame_boundary(\n'
            '                inbuf.0.as_mut_ptr() as *mut uint16_t,\n'
            '                hfilt_size,\n'
            '                vfilt_size,\n'
            '                is_fb_on_frm_left_boundary,\n'
            '                is_fb_on_frm_right_boundary,\n'
            '                is_fb_on_frm_top_boundary,\n'
            '                is_fb_on_frm_bottom_boundary,\n'
            '            );\n'
            '            let mut gi_0: core::ffi::c_int = 0 as core::ffi::c_int;\n'
            '            while gi_0 < (*cdef_search_ctx).total_strengths {\n'
            '                let mut pri_strength: core::ffi::c_int = 0;\n'
            '                let mut sec_strength: core::ffi::c_int = 0;\n'
            '                get_cdef_filter_strengths(\n'
            '                    (*cdef_search_ctx).pick_method as CDEF_PICK_METHOD,\n'
            '                    &raw mut pri_strength,\n'
            '                    &raw mut sec_strength,\n'
            '                    gi_0,\n'
            '                );\n'
            '                let curr_mse: uint64_t = get_filt_error(\n'
            '                    cdef_search_ctx,\n'
            '                    &raw mut pd,\n'
            '                    dlist.as_mut_ptr() as *mut cdef_list,\n'
        ),
    ),
    dict(
        file='crates/aom/src/libaom/av1/encoder/intra_mode_search.rs',
        why='search_filter_intra_mode: best_tx_type_map[1024] copied out only when filter_intra_selected_flag != 0',
        old=(
            '    let mut best_tx_type_map: [uint8_t; 1024] = [0; 1024];\n'
            '    memset(\n'
            '        &raw mut filter_intra_mode_info as *mut FILTER_INTRA_MODE_INFO\n'
        ),
        new=(
            '    let mut best_tx_type_map = core::mem::MaybeUninit::<[uint8_t; 1024]>::uninit();\n'
            '    memset(\n'
            '        &raw mut filter_intra_mode_info as *mut FILTER_INTRA_MODE_INFO\n'
        ),
    ),
    dict(
        file='crates/aom/src/libaom/av1/encoder/intra_mode_search.rs',
        why='rd_pick_palette_intra_sby_wrapper (1): best_tx_type_map[1024] written before read',
        old=(
            '    let mut skippable: core::ffi::c_int = 0 as core::ffi::c_int;\n'
            '    let best_palette_color_map: *mut uint8_t = ((*(*x).palette_buffer)\n'
            '        .best_palette_color_map)\n'
            '        .as_mut_ptr();\n'
            '    let color_map: *mut uint8_t = (*xd)\n'
            '        .plane[0 as core::ffi::c_int as usize]\n'
            '        .color_index_map;\n'
            '    let mut best_mbmi_palette: MB_MODE_INFO = *mbmi;\n'
            '    let mut best_tx_type_map: [uint8_t; 1024] = [0; 1024];\n'
        ),
        new=(
            '    let mut skippable: core::ffi::c_int = 0 as core::ffi::c_int;\n'
            '    let best_palette_color_map: *mut uint8_t = ((*(*x).palette_buffer)\n'
            '        .best_palette_color_map)\n'
            '        .as_mut_ptr();\n'
            '    let color_map: *mut uint8_t = (*xd)\n'
            '        .plane[0 as core::ffi::c_int as usize]\n'
            '        .color_index_map;\n'
            '    let mut best_mbmi_palette: MB_MODE_INFO = *mbmi;\n'
            '    let mut best_tx_type_map = core::mem::MaybeUninit::<[uint8_t; 1024]>::uninit();\n'
        ),
    ),
    dict(
        file='crates/aom/src/libaom/av1/encoder/intra_mode_search.rs',
        why='rd_pick_palette_intra_sby_wrapper (2): best_tx_type_map[1024] written before read',
        old=(
            '    let mut this_rd: int64_t = 0;\n'
            '    let best_palette_color_map: *mut uint8_t = ((*(*x).palette_buffer)\n'
            '        .best_palette_color_map)\n'
            '        .as_mut_ptr();\n'
            '    let color_map: *mut uint8_t = (*xd)\n'
            '        .plane[0 as core::ffi::c_int as usize]\n'
            '        .color_index_map;\n'
            '    let mut best_mbmi_palette: MB_MODE_INFO = *mbmi;\n'
            '    let mut best_tx_type_map: [uint8_t; 1024] = [0; 1024];\n'
        ),
        new=(
            '    let mut this_rd: int64_t = 0;\n'
            '    let best_palette_color_map: *mut uint8_t = ((*(*x).palette_buffer)\n'
            '        .best_palette_color_map)\n'
            '        .as_mut_ptr();\n'
            '    let color_map: *mut uint8_t = (*xd)\n'
            '        .plane[0 as core::ffi::c_int as usize]\n'
            '        .color_index_map;\n'
            '    let mut best_mbmi_palette: MB_MODE_INFO = *mbmi;\n'
            '    let mut best_tx_type_map = core::mem::MaybeUninit::<[uint8_t; 1024]>::uninit();\n'
        ),
    ),
    dict(
        file='crates/aom/src/libaom/av1/encoder/intra_mode_search.rs',
        why='rd_pick_palette_intra_sby_wrapper (1): pass best_tx_type_map as *mut uint8_t',
        old=(
            '        0 as *mut core::ffi::c_int,\n'
            '        ctx as *mut PICK_MODE_CONTEXT,\n'
            '        best_tx_type_map.as_mut_ptr(),\n'
            '    );\n'
            '    if rd_stats_y.rate == INT_MAX\n'
            '        || (*pmi).palette_size[0 as core::ffi::c_int as usize] as core::ffi::c_int\n'
            '            == 0 as core::ffi::c_int\n'
            '    {\n'
            '        (*this_rd_cost).rdcost = INT64_MAX as int64_t;\n'
            '        return skippable;\n'
        ),
        new=(
            '        0 as *mut core::ffi::c_int,\n'
            '        ctx as *mut PICK_MODE_CONTEXT,\n'
            '        best_tx_type_map.as_mut_ptr() as *mut uint8_t,\n'
            '    );\n'
            '    if rd_stats_y.rate == INT_MAX\n'
            '        || (*pmi).palette_size[0 as core::ffi::c_int as usize] as core::ffi::c_int\n'
            '            == 0 as core::ffi::c_int\n'
            '    {\n'
            '        (*this_rd_cost).rdcost = INT64_MAX as int64_t;\n'
            '        return skippable;\n'
        ),
    ),
    dict(
        file='crates/aom/src/libaom/av1/encoder/intra_mode_search.rs',
        why='rd_pick_palette_intra_sby_wrapper (2): pass best_tx_type_map as *mut uint8_t',
        old=(
            '        0 as *mut core::ffi::c_int,\n'
            '        ctx as *mut PICK_MODE_CONTEXT,\n'
            '        best_tx_type_map.as_mut_ptr(),\n'
            '    );\n'
            '    if rd_stats_y.rate == INT_MAX\n'
            '        || (*pmi).palette_size[0 as core::ffi::c_int as usize] as core::ffi::c_int\n'
            '            == 0 as core::ffi::c_int\n'
            '    {\n'
            '        (*this_rd_cost).rdcost = INT64_MAX as int64_t;\n'
            '        return;\n'
        ),
        new=(
            '        0 as *mut core::ffi::c_int,\n'
            '        ctx as *mut PICK_MODE_CONTEXT,\n'
            '        best_tx_type_map.as_mut_ptr() as *mut uint8_t,\n'
            '    );\n'
            '    if rd_stats_y.rate == INT_MAX\n'
            '        || (*pmi).palette_size[0 as core::ffi::c_int as usize] as core::ffi::c_int\n'
            '            == 0 as core::ffi::c_int\n'
            '    {\n'
            '        (*this_rd_cost).rdcost = INT64_MAX as int64_t;\n'
            '        return;\n'
        ),
    ),
    dict(
        file='crates/aom/src/libaom/av1/encoder/intra_mode_search.rs',
        why='av1_rd_pick_intra_sby_mode filter-intra: best_tx_type_map[1024] immediately filled by memcpy',
        old=(
            '    let mut best_tx_type_map: [uint8_t; 1024] = [0; 1024];\n'
            '    memcpy(\n'
            '        best_tx_type_map.as_mut_ptr() as *mut core::ffi::c_void,\n'
        ),
        new=(
            '    let mut best_tx_type_map = core::mem::MaybeUninit::<[uint8_t; 1024]>::uninit();\n'
            '    memcpy(\n'
            '        best_tx_type_map.as_mut_ptr() as *mut core::ffi::c_void,\n'
        ),
    ),
]


def render_bitfield_impl(struct_name, storage_name, byte_len, fields):
    """Render an `#[inline(always)]` safe getter/setter impl matching c2rust-bitfields."""
    methods = []
    for fname, ftype, lo, hi in fields:
        if not (0 <= lo <= hi < byte_len * 8):
            raise SystemExit(f'{struct_name}.{fname}: bit range {lo}..={hi} out of [u8; {byte_len}]')
        if lo // 8 != hi // 8:
            raise SystemExit(f'{struct_name}.{fname}: multi-byte bitfield {lo}..={hi} is not supported')
        byte_idx = lo // 8
        shift = lo % 8
        width = hi - lo + 1
        mask = (1 << width) - 1
        signed = ftype in ('int8_t', 'i8')
        unsigned = ftype in ('uint8_t', 'u8')
        if not (signed or unsigned):
            raise SystemExit(f'{struct_name}.{fname}: unsupported bitfield type {ftype}')
        access = f'self.{storage_name}[{byte_idx}]'
        if unsigned:
            if shift == 0:
                get_expr = f'{access} & 0x{mask:02x}'
            elif shift + width == 8:
                get_expr = f'{access} >> {shift}'
            else:
                get_expr = f'({access} >> {shift}) & 0x{mask:02x}'
            if shift == 0:
                set_stmt = f'{access} = ({access} & !0x{mask:02x}) | (val & 0x{mask:02x});'
            else:
                set_stmt = f'{access} = ({access} & !(0x{mask:02x} << {shift})) | ((val & 0x{mask:02x}) << {shift});'
        else:
            left_shift = 8 - (shift + width)
            right_shift = 8 - width
            if left_shift == 0:
                get_expr = f'({access} as {ftype}) >> {right_shift}'
            else:
                get_expr = f'(({access} << {left_shift}) as {ftype}) >> {right_shift}'
            if shift == 0:
                set_stmt = f'{access} = ({access} & !0x{mask:02x}) | ((val as u8) & 0x{mask:02x});'
            else:
                set_stmt = f'{access} = ({access} & !(0x{mask:02x} << {shift})) | (((val as u8) & 0x{mask:02x}) << {shift});'
        methods.append(
            f'    #[inline(always)]\n'
            f'    pub fn {fname}(&self) -> {ftype} {{\n'
            f'        {get_expr}\n'
            f'    }}\n'
            f'    #[inline(always)]\n'
            f'    pub fn set_{fname}(&mut self, val: {ftype}) {{\n'
            f'        {set_stmt}\n'
            f'    }}'
        )
    return f'impl {struct_name} {{\n' + '\n'.join(methods) + '\n}'


CANONICAL_IMPLS = {
    name: render_bitfield_impl(name, storage, byte_len, fields)
    for name, (storage, byte_len, fields) in CANONICAL_BITFIELD_SPECS.items()
}


def rewrite_bitfields(text, counts):
    def repl(m):
        struct_name, body = m.group(1), m.group(2)
        out_lines = []
        pending_attrs = []
        impl_blocks = []
        for line in body.split('\n'):
            bm = BITFIELD_ATTR_RE.match(line)
            if bm:
                pending_attrs.append((bm.group(1), bm.group(2), int(bm.group(3)), int(bm.group(4))))
                continue
            if BITFIELD_PADDING_RE.match(line):
                continue
            if pending_attrs:
                sm = STORAGE_FIELD_RE.match(line)
                if not sm:
                    raise SystemExit(f'{struct_name}: unexpected field after #[bitfield]: {line}')
                storage_name, byte_len = sm.group(1), int(sm.group(2))
                impl_blocks.append(render_bitfield_impl(struct_name, storage_name, byte_len, pending_attrs))
                pending_attrs = []
            out_lines.append(line)
        if pending_attrs or not impl_blocks:
            raise SystemExit(f'{struct_name}: unmatched #[bitfield] attributes')
        counts['bitfield-structs'] = counts.get('bitfield-structs', 0) + 1
        struct_out = '#[derive(Copy, Clone)]\n#[repr(C)]\npub struct ' + struct_name + ' {\n' + '\n'.join(out_lines) + '\n}'
        return struct_out + '\n' + '\n'.join(impl_blocks)

    text = BITFIELD_STRUCT_RE.sub(repl, text)
    if 'BitfieldStruct' in text:
        raise SystemExit('remaining BitfieldStruct derive that did not match expected layout')
    if BITFIELD_IMPORT in text:
        text = text.replace(BITFIELD_IMPORT, '')
        counts['bitfield-imports'] = counts.get('bitfield-imports', 0) + 1
    return text


def apply_zero_init_edits(rel, text, edits_by_file, counts):
    for edit in edits_by_file.get(rel, []):
        old, new = edit['old'], edit['new']
        old_count = text.count(old)
        new_count = text.count(new)
        if old_count == 1:
            text = text.replace(old, new)
            counts['zero-init-locals'] = counts.get('zero-init-locals', 0) + 1
        elif old_count == 0 and new_count >= 1:
            pass  # already applied
        else:
            raise SystemExit(
                f'zero-init edit does not apply cleanly ({old_count} old, {new_count} new): '
                f'{rel}: {edit["why"]}'
            )
    return text


def verify_canonical(rel, text, edits_by_file):
    """Verify the rewritten output contains the exact canonical bitfield impls and zero-init edits."""
    errors = []
    if 'BitfieldStruct' in text or BITFIELD_IMPORT in text:
        errors.append(f'{rel}: still references c2rust_bitfields / BitfieldStruct')
    for name, impl_block in CANONICAL_IMPLS.items():
        if f'pub struct {name} {{' in text and impl_block not in text:
            errors.append(f'{rel}: missing or modified canonical impl {name}')
    for edit in edits_by_file.get(rel, []):
        if edit['old'] in text or edit['new'] not in text:
            errors.append(f'{rel}: missing or modified zero-init rewrite: {edit["why"]}')
    return errors


def rewrite_unit(rel, text, edits_by_file, counts):
    text = rewrite_bitfields(text, counts)
    text = apply_zero_init_edits(rel, text, edits_by_file, counts)
    return text


def digests(text):
    production = text.split(PRODUCTION_SPLIT, 1)[0]
    return (
        hashlib.sha256(text.encode()).hexdigest(),
        hashlib.sha256(production.encode()).hexdigest(),
    )


def main():
    check = sys.argv[1:] == ['--check']
    if sys.argv[1:] not in ([], ['--check']):
        raise SystemExit(__doc__)

    edits_by_file = {}
    for edit in ZERO_INIT_EDITS:
        edits_by_file.setdefault(edit['file'], []).append(edit)

    manifest_path = ROOT / 'crates/aom/TRANSLATION.json'
    record = json.loads(manifest_path.read_text())
    files = sorted({unit['rust'] for unit in record.get('units', [])})
    unknown = set(edits_by_file) - set(files)
    if unknown:
        raise SystemExit(f'zero-init edits name files outside TRANSLATION.json: {sorted(unknown)}')

    changed, stale, verify_errors, totals, outputs = [], [], [], {}, {}
    for rel in files:
        path = ROOT / rel
        text = path.read_text()
        counts = {}
        new = rewrite_unit(rel, text, edits_by_file, counts)
        for key, value in counts.items():
            totals[key] = totals.get(key, 0) + value
        if new != text:
            changed.append(rel)
            outputs[path] = new
        verify_errors.extend(verify_canonical(rel, new, edits_by_file))

    if verify_errors:
        for err in verify_errors:
            print(err, file=sys.stderr)
        raise SystemExit('canonical verification failed')

    if not check:
        for path, new in outputs.items():
            path.write_text(new)

    for unit in record.get('units', []):
        text = (ROOT / unit['rust']).read_text()
        full, production = digests(text)
        if unit['rust_sha256'] != full or (
            'production_rust_sha256' in unit and unit['production_rust_sha256'] != production
        ):
            stale.append(unit['rust'])

    for key in sorted(totals):
        print(f'{key}\t{totals[key]}')

    if check:
        if changed or stale:
            for rel in changed:
                print(f'not rewritten: {rel}')
            for rel in stale:
                print(f'stale digest: crates/aom/TRANSLATION.json: {rel}')
            raise SystemExit('the tree differs from the output of tools/optimize_aom_overheads.py')
        print(f'aom overhead rewrites up to date in {len(files)} translated files')
        return

    if stale:
        subprocess.run(
            [sys.executable, '-I', str(ROOT / 'tools/enable_aom_dispatch.py'), '--rehash'],
            check=True,
            cwd=ROOT,
            stdout=subprocess.DEVNULL,
        )
    print(f'rewrote {len(changed)} of {len(files)} translated files')


if __name__ == '__main__':
    main()
