/*
 * Copyright (c) 2017, Alliance for Open Media. All rights reserved.
 *
 * This source code is subject to the terms of the BSD 2 Clause License and
 * the Alliance for Open Media Patent License 1.0. If the BSD 2 Clause License
 * was not distributed with this source code in the LICENSE file, you can
 * obtain it at www.aomedia.org/license/software. If the Alliance for Open
 * Media Patent License 1.0 was not distributed with this source code in the
 * PATENTS file, you can obtain it at www.aomedia.org/license/patent.
 */

// Ported from upstream/aom/av1/encoder/encodetxb.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use core::mem::MaybeUninit;

use crate::aom::aom_codec::aom_internal_error;
use crate::aom_mem::aom_mem::{aom_free, aom_malloc, aom_memalign};
use crate::av1::common::av1_common_int::{av1_num_planes, max_block_high, max_block_wide};
use crate::av1::common::av1_rtcd::{av1_get_nz_map_contexts, av1_txb_init_levels};
use crate::av1::common::blockd::{
    av1_get_tx_size, av1_get_tx_type, av1_reset_entropy_context, av1_set_entropy_contexts,
    get_default_tx_type, get_plane_block_size, get_plane_type, is_inter_block,
};
use crate::av1::common::scan::get_scan;
use crate::av1::common::seg_common::segfeature_active;
use crate::av1::common::txb_common::{av1_nz_map_ctx_offset, get_txb_ctx};
use crate::av1::encoder::bitstream::av1_write_tx_type;
use crate::av1::encoder::encodemb::av1_foreach_transformed_block_in_plane;
use crate::av1::encoder::types::*;
use crate::types::*;

pub const INT8_MAX: i32 = 127;

#[forbid(unsafe_code)]
pub(crate) mod core_impl {
    use core::ffi::CStr;
    use core::mem::MaybeUninit;

    use crate::aom_dsp::aom_dsp_common::clamp;
    use crate::aom_dsp::bitwriter::{write_bit, write_cdf};
    use crate::aom_dsp::prob::update_cdf_slice;
    use crate::av1::common::blockd::{
        av1_get_ext_tx_set_type, av1_get_max_eob, av1_num_ext_tx_set, fimode_to_intradir,
        get_ext_tx_set, get_ext_tx_types, get_plane_block_size,
    };
    use crate::av1::common::common_data::{
        mi_size_high, mi_size_wide, num_pels_log2_lookup, tx_size_high_unit, tx_size_wide_unit,
        txsize_log2_minus4, txsize_sqr_map,
    };
    use crate::av1::common::entropy::get_txsize_entropy_ctx;
    use crate::av1::common::entropymode::av1_ext_tx_ind;
    use crate::av1::common::txb_common::{
        av1_eob_group_start, av1_eob_offset_bits, clip_max3, get_txb_bhl, get_txb_high,
        get_txb_wide, nz_map_ctx_offset_1d, tx_type_to_class,
    };
    use crate::av1::encoder::encoder_utils::size_in_mi;
    use crate::av1::encoder::types::*;
    use crate::platform::c_assert;
    use crate::types::*;

    use super::INT8_MAX;

    static EOB_TO_POS_SMALL: [i8; 33] = [
        0, 1, 2, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 5, 5, 5, 5, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6,
        6, 6, 6,
    ];
    static EOB_TO_POS_LARGE: [i8; 17] =
        [6, 7, 8, 8, 9, 9, 9, 9, 10, 10, 10, 10, 10, 10, 10, 10, 11];

    pub(crate) struct TxbBufLayout {
        pub size: usize,
        pub num_planes: usize,
        pub luma_max_sb_square: usize,
        pub chroma_max_sb_square: usize,
        pub num_tcoeffs: usize,
        pub txb_unit_size: usize,
    }

    impl TxbBufLayout {
        pub(crate) fn compute(
            mi_rows: i32,
            mi_cols: i32,
            mib_size_log2: i32,
            num_planes: i32,
            subsampling_x: i32,
            subsampling_y: i32,
            luma_max_sb_square: i32,
        ) -> Option<Self> {
            let num_sb_rows = (mi_rows + (1 << mib_size_log2) - 1) >> mib_size_log2;
            let num_sb_cols = (mi_cols + (1 << mib_size_log2) - 1) >> mib_size_log2;
            let size = (num_sb_rows * num_sb_cols) as usize;
            let chroma_max_sb_square = luma_max_sb_square >> (subsampling_x + subsampling_y);
            let total_max_sb_square =
                (luma_max_sb_square + (num_planes - 1) * chroma_max_sb_square) as usize;
            if size > usize::MAX / total_max_sb_square {
                return None;
            }
            let num_tcoeffs = size.wrapping_mul(total_max_sb_square);
            Some(Self {
                size,
                num_planes: num_planes as usize,
                luma_max_sb_square: luma_max_sb_square as usize,
                chroma_max_sb_square: chroma_max_sb_square as usize,
                num_tcoeffs,
                txb_unit_size: (TX_SIZE_W_MIN * TX_SIZE_H_MIN) as usize,
            })
        }
    }

    #[inline(always)]
    pub(crate) fn write_symbol(
        w: &mut aom_writer,
        symb: i32,
        cdf: &mut [aom_cdf_prob],
        nsymbs: usize,
    ) {
        write_cdf(w, symb, &cdf[..nsymbs]);
        if w.allow_update_cdf != 0 {
            update_cdf_slice(&mut cdf[..nsymbs + 1], symb as i8, nsymbs);
        }
    }

    #[inline]
    pub(crate) fn write_golomb(w: &mut aom_writer, level: i32) {
        let x = level + 1;
        let mut i = x;
        let mut length = 0;
        while i != 0 {
            i >>= 1;
            length += 1;
        }
        c_assert!(
            length > 0,
            c"length > 0",
            c"upstream/aom/av1/encoder/encodetxb.c",
            125,
            c"write_golomb"
        );
        for _ in 0..(length - 1) {
            write_bit(w, 0);
        }
        for shift in (0..length).rev() {
            write_bit(w, (x >> shift) & 0x1);
        }
    }

    #[inline]
    pub(crate) fn eob_pos_token(eob: i32) -> (i32, i32) {
        let t = if eob < 33 {
            i32::from(EOB_TO_POS_SMALL[eob as usize])
        } else {
            let e = ((eob - 1) >> 5).min(16);
            i32::from(EOB_TO_POS_LARGE[e as usize])
        };
        (t, eob - i32::from(av1_eob_group_start[t as usize]))
    }

    #[inline]
    pub(crate) fn update_eob_context(
        eob: i32,
        tx_size: TX_SIZE,
        tx_class: TX_CLASS,
        plane: PLANE_TYPE,
        ec_ctx: &mut FRAME_CONTEXT,
        allow_update_cdf: bool,
    ) {
        if !allow_update_cdf {
            return;
        }
        let (eob_pt, eob_extra) = eob_pos_token(eob);
        let txs_ctx = get_txsize_entropy_ctx(tx_size) as usize;
        let eob_multi_size = txsize_log2_minus4[tx_size as usize] as i32;
        let eob_multi_ctx = usize::from(u32::from(tx_class) != TX_CLASS_2D);
        let p = plane as usize;
        let sym = (eob_pt - 1) as i8;
        match eob_multi_size {
            0 => update_cdf_slice(&mut ec_ctx.eob_flag_cdf16[p][eob_multi_ctx], sym, 5),
            1 => update_cdf_slice(&mut ec_ctx.eob_flag_cdf32[p][eob_multi_ctx], sym, 6),
            2 => update_cdf_slice(&mut ec_ctx.eob_flag_cdf64[p][eob_multi_ctx], sym, 7),
            3 => update_cdf_slice(&mut ec_ctx.eob_flag_cdf128[p][eob_multi_ctx], sym, 8),
            4 => update_cdf_slice(&mut ec_ctx.eob_flag_cdf256[p][eob_multi_ctx], sym, 9),
            5 => update_cdf_slice(&mut ec_ctx.eob_flag_cdf512[p][eob_multi_ctx], sym, 10),
            _ => update_cdf_slice(&mut ec_ctx.eob_flag_cdf1024[p][eob_multi_ctx], sym, 11),
        }
        let offset_bits = i32::from(av1_eob_offset_bits[eob_pt as usize]);
        if offset_bits > 0 {
            let eob_ctx = (eob_pt - 3) as usize;
            let eob_shift = offset_bits - 1;
            let bit = i8::from((eob_extra & (1 << eob_shift)) != 0);
            update_cdf_slice(&mut ec_ctx.eob_extra_cdf[txs_ctx][p][eob_ctx], bit, 2);
        }
    }

    #[inline(always)]
    pub(crate) fn get_br_ctx_at(
        levels: &[u8],
        c: usize,
        pos: usize,
        bhl: usize,
        tx_class: TX_CLASS,
    ) -> i32 {
        let bhl = bhl.min(5);
        let c = c & 1023;
        let col = c >> bhl;
        let row = c - (col << bhl);
        let stride = (1usize << bhl) + TX_PAD_HOR as usize;
        let pos = pos & 2047;
        let mag = match u32::from(tx_class) {
            TX_CLASS_2D => {
                let end = pos + stride + 1;
                let w = &levels[..end + 1];
                let m = u32::from(w[pos + 1]) + u32::from(w[pos + stride]) + u32::from(w[end]);
                let m = ((m + 1) >> 1).min(6) as i32;
                if c == 0 {
                    return m;
                }
                if row < 2 && col < 2 {
                    return m + 7;
                }
                m
            }
            TX_CLASS_HORIZ => {
                let end = pos + (stride << 1);
                let w = &levels[..end + 1];
                let m = u32::from(w[pos + 1]) + u32::from(w[pos + stride]) + u32::from(w[end]);
                let m = ((m + 1) >> 1).min(6) as i32;
                if c == 0 {
                    return m;
                }
                if col == 0 {
                    return m + 7;
                }
                m
            }
            TX_CLASS_VERT => {
                let end = pos + stride;
                let w = &levels[..end + 1];
                let m = u32::from(w[pos + 1]) + u32::from(w[end]) + u32::from(w[pos + 2]);
                let m = ((m + 1) >> 1).min(6) as i32;
                if c == 0 {
                    return m;
                }
                if row == 0 {
                    return m + 7;
                }
                m
            }
            _ => {
                let end = pos + stride;
                let w = &levels[..end + 1];
                (u32::from(w[pos + 1]) + u32::from(w[end])) as i32
            }
        };
        mag + 14
    }

    #[inline(always)]
    pub(crate) fn get_br_ctx_slice(levels: &[u8], c: usize, bhl: usize, tx_class: TX_CLASS) -> i32 {
        let bhl = bhl.min(5);
        let c = c & 1023;
        let col = c >> bhl;
        let pos = (c + (col << 2)) & 2047;
        get_br_ctx_at(levels, c, pos, bhl, tx_class)
    }

    #[inline(always)]
    pub(crate) fn get_nz_mag_slice(
        levels: &[u8],
        base: usize,
        bhl: usize,
        tx_class: TX_CLASS,
    ) -> i32 {
        let bhl = bhl.min(5);
        let base = base & 2047;
        let stride = (1usize << bhl) + TX_PAD_HOR as usize;
        if u32::from(tx_class) == TX_CLASS_2D {
            let end = base + (stride << 1);
            let w = &levels[..end + 1];
            i32::from(clip_max3[w[base + stride] as usize])
                + i32::from(clip_max3[w[base + 1] as usize])
                + i32::from(clip_max3[w[base + stride + 1] as usize])
                + i32::from(clip_max3[w[end] as usize])
                + i32::from(clip_max3[w[base + 2] as usize])
        } else if u32::from(tx_class) == TX_CLASS_VERT {
            let end = base + stride;
            let w = &levels[..end + 1];
            i32::from(clip_max3[w[end] as usize])
                + i32::from(clip_max3[w[base + 1] as usize])
                + i32::from(clip_max3[w[base + 2] as usize])
                + i32::from(clip_max3[w[base + 3] as usize])
                + i32::from(clip_max3[w[base + 4] as usize])
        } else {
            let end = base + (stride << 2);
            let w = &levels[..end + 1];
            i32::from(clip_max3[w[base + stride] as usize])
                + i32::from(clip_max3[w[base + 1] as usize])
                + i32::from(clip_max3[w[base + (stride << 1)] as usize])
                + i32::from(clip_max3[w[base + stride * 3] as usize])
                + i32::from(clip_max3[w[end] as usize])
        }
    }

    #[inline(always)]
    pub(crate) fn get_nz_map_ctx_from_stats_slice(
        stats: i32,
        coeff_idx: usize,
        bhl: usize,
        nz_ctx_offset: &[i8],
        tx_class: TX_CLASS,
    ) -> i32 {
        if (u32::from(tx_class) | (coeff_idx as u32)) == 0 {
            return 0;
        }
        let ctx = (((stats + 1) >> 1) as u32).min(4) as i32;
        match u32::from(tx_class) {
            TX_CLASS_2D => ctx + i32::from(nz_ctx_offset[coeff_idx]),
            TX_CLASS_HORIZ => {
                let col = (coeff_idx >> bhl) & 31;
                ctx + nz_map_ctx_offset_1d[col]
            }
            TX_CLASS_VERT => {
                let col = coeff_idx >> bhl;
                let row = (coeff_idx - (col << bhl)) & 31;
                ctx + nz_map_ctx_offset_1d[row]
            }
            _ => 0,
        }
    }

    #[inline(always)]
    pub(crate) fn get_lower_levels_ctx_at(
        levels: &[u8],
        coeff_idx: usize,
        pos: usize,
        bhl: usize,
        nz_ctx_offset: &[i8],
        tx_class: TX_CLASS,
    ) -> i32 {
        let bhl = bhl.min(5);
        let stats = get_nz_mag_slice(levels, pos, bhl, tx_class);
        get_nz_map_ctx_from_stats_slice(stats, coeff_idx, bhl, nz_ctx_offset, tx_class)
    }

    #[inline(always)]
    pub(crate) fn get_lower_levels_ctx_slice(
        levels: &[u8],
        coeff_idx: usize,
        bhl: usize,
        nz_ctx_offset: &[i8],
        tx_class: TX_CLASS,
    ) -> i32 {
        let bhl = bhl.min(5);
        let base = (coeff_idx + ((coeff_idx >> bhl) << 2)) & 2047;
        get_lower_levels_ctx_at(levels, coeff_idx, base, bhl, nz_ctx_offset, tx_class)
    }

    #[inline]
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn get_nz_map_ctx_slice(
        levels: &[u8],
        coeff_idx: usize,
        bhl: usize,
        width: usize,
        scan_idx: usize,
        is_eob: bool,
        nz_ctx_offset: &[i8],
        tx_class: TX_CLASS,
    ) -> i32 {
        if is_eob {
            if scan_idx == 0 {
                return 0;
            }
            if scan_idx <= (width << bhl) / 8 {
                return 1;
            }
            if scan_idx <= (width << bhl) / 4 {
                return 2;
            }
            return 3;
        }
        get_lower_levels_ctx_slice(levels, coeff_idx, bhl, nz_ctx_offset, tx_class)
    }

    pub(crate) fn txb_init_levels(
        coeff: &[tran_low_t],
        width: usize,
        height: usize,
        levels: &mut [MaybeUninit<u8>],
    ) {
        let stride = height + TX_PAD_HOR as usize;
        let main_len = stride * width;
        let tail_len = TX_PAD_BOTTOM as usize * stride + TX_PAD_END as usize;
        levels[main_len..main_len + tail_len].fill(MaybeUninit::new(0));
        for (dst_col, src_col) in levels[..main_len]
            .chunks_exact_mut(stride)
            .zip(coeff[..width * height].chunks_exact(height))
        {
            for (d, &c) in dst_col[..height].iter_mut().zip(src_col) {
                d.write(clamp(c.wrapping_abs(), 0, INT8_MAX) as u8);
            }
            dst_col[height..stride].fill(MaybeUninit::new(0));
        }
    }

    pub(crate) fn get_nz_map_contexts(
        levels: &[u8],
        scan: &[i16],
        eob: usize,
        tx_size: TX_SIZE,
        tx_class: TX_CLASS,
        nz_ctx_offset: &[i8],
        coeff_contexts: &mut [MaybeUninit<i8>],
    ) {
        let bhl = get_txb_bhl(tx_size) as usize;
        let width = get_txb_wide(tx_size) as usize;
        for (i, &pos_i16) in scan[..eob].iter().enumerate() {
            let pos = pos_i16 as usize;
            let ctx = get_nz_map_ctx_slice(
                levels,
                pos,
                bhl,
                width,
                i,
                i + 1 == eob,
                nz_ctx_offset,
                tx_class,
            );
            coeff_contexts[pos].write(ctx as i8);
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn write_coeffs_txb_body(
        w: &mut aom_writer,
        ec_ctx: &mut FRAME_CONTEXT,
        eob: usize,
        tx_size: TX_SIZE,
        tx_class: TX_CLASS,
        plane_type: PLANE_TYPE,
        dc_sign_ctx: usize,
        tcoeff: &[tran_low_t],
        scan: &[i16],
        levels: &[u8],
        coeff_ctx_at: impl Fn(usize) -> i8,
    ) {
        let txs_ctx = get_txsize_entropy_ctx(tx_size) as usize;
        let p = plane_type as usize;
        let (eob_pt, eob_extra) = eob_pos_token(eob as i32);
        let eob_multi_size = txsize_log2_minus4[tx_size as usize] as i32;
        let eob_multi_ctx = usize::from(u32::from(tx_class) != TX_CLASS_2D);

        match eob_multi_size {
            0 => write_symbol(
                w,
                eob_pt - 1,
                &mut ec_ctx.eob_flag_cdf16[p][eob_multi_ctx],
                5,
            ),
            1 => write_symbol(
                w,
                eob_pt - 1,
                &mut ec_ctx.eob_flag_cdf32[p][eob_multi_ctx],
                6,
            ),
            2 => write_symbol(
                w,
                eob_pt - 1,
                &mut ec_ctx.eob_flag_cdf64[p][eob_multi_ctx],
                7,
            ),
            3 => write_symbol(
                w,
                eob_pt - 1,
                &mut ec_ctx.eob_flag_cdf128[p][eob_multi_ctx],
                8,
            ),
            4 => write_symbol(
                w,
                eob_pt - 1,
                &mut ec_ctx.eob_flag_cdf256[p][eob_multi_ctx],
                9,
            ),
            5 => write_symbol(
                w,
                eob_pt - 1,
                &mut ec_ctx.eob_flag_cdf512[p][eob_multi_ctx],
                10,
            ),
            _ => write_symbol(
                w,
                eob_pt - 1,
                &mut ec_ctx.eob_flag_cdf1024[p][eob_multi_ctx],
                11,
            ),
        }

        let eob_offset_bits = i32::from(av1_eob_offset_bits[eob_pt as usize]);
        if eob_offset_bits > 0 {
            let eob_ctx = (eob_pt - 3) as usize;
            let eob_shift = eob_offset_bits - 1;
            let bit = i32::from((eob_extra & (1 << eob_shift)) != 0);
            write_symbol(w, bit, &mut ec_ctx.eob_extra_cdf[txs_ctx][p][eob_ctx], 2);
            for i in 1..eob_offset_bits {
                let shift = eob_offset_bits - 1 - i;
                let b = i32::from((eob_extra & (1 << shift)) != 0);
                write_bit(w, b);
            }
        }

        let bhl = get_txb_bhl(tx_size) as usize;
        let br_txs_ctx = txs_ctx.min(TX_32X32 as usize);
        let scan_eob = &scan[..eob];
        assert!(tcoeff.len().is_power_of_two());
        let qmask = tcoeff.len() - 1;

        // Peel the last (EOB) coefficient out of the loop so the main reverse scan has
        // neither an `if c + 1 == eob` branch nor per-iteration slice bounds checks.
        if let Some((&last_pos_i16, rest)) = scan_eob.split_last() {
            let pos = (last_pos_i16 as usize) & qmask;
            let coeff_ctx = coeff_ctx_at(pos) as usize;
            let v = tcoeff[pos];
            let level = v.wrapping_abs();
            let level_u = v.unsigned_abs();
            write_symbol(
                w,
                (level_u.min(3) as i32) - 1,
                &mut ec_ctx.coeff_base_eob_cdf[txs_ctx][p][coeff_ctx.min(3)],
                3,
            );
            if level > NUM_BASE_LEVELS {
                let base_range = level - 1 - NUM_BASE_LEVELS;
                let br_ctx = (get_br_ctx_slice(levels, pos, bhl, tx_class) as usize).min(20);
                let cdf = &mut ec_ctx.coeff_br_cdf[br_txs_ctx][p][br_ctx];
                let mut idx = 0;
                while idx < COEFF_BASE_RANGE {
                    let k = (base_range - idx).min(BR_CDF_SIZE - 1);
                    write_symbol(w, k, cdf, BR_CDF_SIZE as usize);
                    if k < BR_CDF_SIZE - 1 {
                        break;
                    }
                    idx += BR_CDF_SIZE - 1;
                }
            }
            for &pos_i16 in rest.iter().rev() {
                let pos = (pos_i16 as usize) & qmask;
                let coeff_ctx = coeff_ctx_at(pos) as usize;
                let v = tcoeff[pos];
                let level = v.wrapping_abs();
                let level_u = v.unsigned_abs();
                write_symbol(
                    w,
                    level_u.min(3) as i32,
                    &mut ec_ctx.coeff_base_cdf[txs_ctx][p][coeff_ctx.min(41)],
                    4,
                );
                if level > NUM_BASE_LEVELS {
                    let base_range = level - 1 - NUM_BASE_LEVELS;
                    let br_ctx = (get_br_ctx_slice(levels, pos, bhl, tx_class) as usize).min(20);
                    let cdf = &mut ec_ctx.coeff_br_cdf[br_txs_ctx][p][br_ctx];
                    let mut idx = 0;
                    while idx < COEFF_BASE_RANGE {
                        let k = (base_range - idx).min(BR_CDF_SIZE - 1);
                        write_symbol(w, k, cdf, BR_CDF_SIZE as usize);
                        if k < BR_CDF_SIZE - 1 {
                            break;
                        }
                        idx += BR_CDF_SIZE - 1;
                    }
                }
            }
        }

        for (c, &pos_i16) in scan_eob.iter().enumerate() {
            let v = tcoeff[(pos_i16 as usize) & qmask];
            let level = v.wrapping_abs();
            if level != 0 {
                let sign = i32::from(v < 0);
                if c == 0 {
                    write_symbol(w, sign, &mut ec_ctx.dc_sign_cdf[p][dc_sign_ctx], 2);
                } else {
                    write_bit(w, sign);
                }
                if level > COEFF_BASE_RANGE + NUM_BASE_LEVELS {
                    write_golomb(w, level - COEFF_BASE_RANGE - 1 - NUM_BASE_LEVELS);
                }
            }
        }
    }

    #[inline]
    pub(crate) fn set_dc_sign_val(mut cul_level: i32, dc_val: i32) -> i32 {
        if dc_val < 0 {
            cul_level |= 1 << COEFF_CONTEXT_BITS;
        } else if dc_val > 0 {
            cul_level += 2 << COEFF_CONTEXT_BITS;
        }
        cul_level
    }

    #[inline]
    pub(crate) fn get_txb_entropy_context_iter(
        dc_val: tran_low_t,
        coeffs: impl Iterator<Item = tran_low_t>,
    ) -> u8 {
        let mut cul_level = 0i32;
        for v in coeffs {
            if v != 0 {
                cul_level += v.wrapping_abs();
                if cul_level > COEFF_CONTEXT_MASK {
                    break;
                }
            }
        }
        cul_level = cul_level.min((1 << 3) - 1);
        set_dc_sign_val(cul_level, dc_val) as u8
    }

    #[inline(always)]
    pub(crate) fn get_txb_entropy_context(qcoeff: &[tran_low_t], scan: &[i16], eob: usize) -> u8 {
        if eob == 0 {
            return 0;
        }
        assert!(qcoeff.len().is_power_of_two());
        let qmask = qcoeff.len() - 1;
        get_txb_entropy_context_iter(
            qcoeff[0],
            scan[..eob]
                .iter()
                .map(|&pos| qcoeff[(pos as usize) & qmask]),
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn update_tx_type_cdf(
        plane: i32,
        tx_size: TX_SIZE,
        tx_type: TX_TYPE,
        is_inter: i32,
        reduced_tx_set_used: i32,
        base_qindex: i32,
        skip_txfm: u8,
        seg_lvl_skip_active: bool,
        use_filter_intra: u8,
        filter_intra_mode: FILTER_INTRA_MODE,
        mbmi_mode: PREDICTION_MODE,
        fc: &mut FRAME_CONTEXT,
        allow_update_cdf: bool,
    ) {
        if plane > 0 || !allow_update_cdf {
            return;
        }
        if get_ext_tx_types(tx_size, is_inter, reduced_tx_set_used) > 1
            && base_qindex > 0
            && skip_txfm == 0
            && !seg_lvl_skip_active
        {
            let eset = get_ext_tx_set(tx_size, is_inter, reduced_tx_set_used) as usize;
            if eset > 0 {
                let tx_set_type =
                    av1_get_ext_tx_set_type(tx_size, is_inter, reduced_tx_set_used) as usize;
                let sqr_tx = txsize_sqr_map[tx_size as usize] as usize;
                let sym = av1_ext_tx_ind[tx_set_type][tx_type as usize] as i8;
                let nsymbs = av1_num_ext_tx_set[tx_set_type] as usize;
                if is_inter != 0 {
                    update_cdf_slice(&mut fc.inter_ext_tx_cdf[eset][sqr_tx], sym, nsymbs);
                } else {
                    let intra_dir = if use_filter_intra != 0 {
                        fimode_to_intradir[filter_intra_mode as usize]
                    } else {
                        mbmi_mode
                    } as usize;
                    update_cdf_slice(
                        &mut fc.intra_ext_tx_cdf[eset][sqr_tx][intra_dir],
                        sym,
                        nsymbs,
                    );
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn update_txb_coeff_cdfs(
        eob: usize,
        tx_size: TX_SIZE,
        tx_class: TX_CLASS,
        plane_type: PLANE_TYPE,
        dc_sign_ctx: usize,
        allow_update_cdf: bool,
        pack_bs_mt_enabled: bool,
        qcoeff: &[tran_low_t],
        scan: &[i16],
        levels: &[u8],
        coeff_ctx_at: impl Fn(usize) -> i8,
        ec_ctx: &mut FRAME_CONTEXT,
    ) -> u64 {
        update_eob_context(
            eob as i32,
            tx_size,
            tx_class,
            plane_type,
            ec_ctx,
            allow_update_cdf,
        );
        let txs_ctx = get_txsize_entropy_ctx(tx_size) as usize;
        let br_txs_ctx = txs_ctx.min(TX_32X32 as usize);
        let bhl = get_txb_bhl(tx_size) as usize;
        let p = plane_type as usize;
        let scan_eob = &scan[..eob];
        assert!(qcoeff.len().is_power_of_two());
        let qmask = qcoeff.len() - 1;
        let mut abs_sum_add = 0u64;

        if let Some((&last_pos_i16, rest)) = scan_eob.split_last() {
            let pos = (last_pos_i16 as usize) & qmask;
            let coeff_ctx = coeff_ctx_at(pos) as usize;
            let v = qcoeff[pos];
            let level = v.wrapping_abs();
            let level_u = v.unsigned_abs();
            if pack_bs_mt_enabled {
                abs_sum_add = abs_sum_add.wrapping_add(level as u64);
            }
            c_assert!(
                coeff_ctx < 4,
                c"coeff_ctx < 4",
                c"upstream/aom/av1/encoder/encodetxb.c",
                679,
                c"av1_update_and_record_txb_context"
            );
            if allow_update_cdf {
                update_cdf_slice(
                    &mut ec_ctx.coeff_base_eob_cdf[txs_ctx][p][coeff_ctx.min(3)],
                    (level_u.min(3) as i8) - 1,
                    3,
                );
            }
            if level > NUM_BASE_LEVELS {
                let base_range = level - 1 - NUM_BASE_LEVELS;
                let br_ctx = (get_br_ctx_slice(levels, pos, bhl, tx_class) as usize).min(20);
                let mut idx = 0;
                while idx < COEFF_BASE_RANGE {
                    let k = (base_range - idx).min(BR_CDF_SIZE - 1);
                    if allow_update_cdf {
                        update_cdf_slice(
                            &mut ec_ctx.coeff_br_cdf[br_txs_ctx][p][br_ctx],
                            k as i8,
                            BR_CDF_SIZE as usize,
                        );
                    }
                    if k < BR_CDF_SIZE - 1 {
                        break;
                    }
                    idx += BR_CDF_SIZE - 1;
                }
            }

            for &pos_i16 in rest.iter().rev() {
                let pos = (pos_i16 as usize) & qmask;
                let coeff_ctx = coeff_ctx_at(pos) as usize;
                let v = qcoeff[pos];
                let level = v.wrapping_abs();
                let level_u = v.unsigned_abs();
                if pack_bs_mt_enabled {
                    abs_sum_add = abs_sum_add.wrapping_add(level as u64);
                }
                if allow_update_cdf {
                    update_cdf_slice(
                        &mut ec_ctx.coeff_base_cdf[txs_ctx][p][coeff_ctx.min(41)],
                        level_u.min(3) as i8,
                        4,
                    );
                }
                if level > NUM_BASE_LEVELS {
                    let base_range = level - 1 - NUM_BASE_LEVELS;
                    let br_ctx = (get_br_ctx_slice(levels, pos, bhl, tx_class) as usize).min(20);
                    let mut idx = 0;
                    while idx < COEFF_BASE_RANGE {
                        let k = (base_range - idx).min(BR_CDF_SIZE - 1);
                        if allow_update_cdf {
                            update_cdf_slice(
                                &mut ec_ctx.coeff_br_cdf[br_txs_ctx][p][br_ctx],
                                k as i8,
                                BR_CDF_SIZE as usize,
                            );
                        }
                        if k < BR_CDF_SIZE - 1 {
                            break;
                        }
                        idx += BR_CDF_SIZE - 1;
                    }
                }
            }
        }

        if qcoeff[0] != 0 && allow_update_cdf {
            let dc_sign = i8::from(qcoeff[0] < 0);
            update_cdf_slice(&mut ec_ctx.dc_sign_cdf[p][dc_sign_ctx], dc_sign, 2);
        }

        abs_sum_add
    }

    pub(crate) fn sum_abs_levels(qcoeff: &[tran_low_t], scan: &[i16], eob: usize) -> u64 {
        let mut sum = 0u64;
        for &pos_i16 in scan[..eob].iter().rev() {
            let level = qcoeff[pos_i16 as usize].wrapping_abs();
            sum = sum.wrapping_add(level as u64);
        }
        sum
    }

    #[derive(Clone, Copy)]
    pub(crate) struct IntraMbPlaneInfo {
        pub tx_size: TX_SIZE,
        pub ss_x: i32,
        pub ss_y: i32,
    }

    pub(crate) fn walk_intra_mb_txbs<F>(
        max_blocks_wide: i32,
        max_blocks_high: i32,
        num_planes: usize,
        is_chroma_ref: bool,
        planes: &[IntraMbPlaneInfo; 3],
        mut visit: F,
    ) where
        F: FnMut(i32, i32, i32, i32, TX_SIZE),
    {
        let mut block = [0i32; 3];
        let mu_blocks_wide = max_blocks_wide.min(i32::from(mi_size_wide[BLOCK_64X64 as usize]));
        let mu_blocks_high = max_blocks_high.min(i32::from(mi_size_high[BLOCK_64X64 as usize]));
        let mut row = 0;
        while row < max_blocks_high {
            let mut col = 0;
            while col < max_blocks_wide {
                for (plane, info) in planes[..num_planes].iter().enumerate() {
                    if plane != 0 && !is_chroma_ref {
                        break;
                    }
                    let tx_size = info.tx_size;
                    let stepr = tx_size_high_unit[tx_size as usize];
                    let stepc = tx_size_wide_unit[tx_size as usize];
                    let step = stepr * stepc;
                    let unit_height = ((mu_blocks_high + row).min(max_blocks_high)
                        + ((1 << info.ss_y) >> 1))
                        >> info.ss_y;
                    let unit_width = ((mu_blocks_wide + col).min(max_blocks_wide)
                        + ((1 << info.ss_x) >> 1))
                        >> info.ss_x;
                    let mut blk_row = row >> info.ss_y;
                    while blk_row < unit_height {
                        let mut blk_col = col >> info.ss_x;
                        while blk_col < unit_width {
                            visit(blk_row, blk_col, plane as i32, block[plane], tx_size);
                            block[plane] += step;
                            blk_col += stepc;
                        }
                        blk_row += stepr;
                    }
                }
                col += mu_blocks_wide;
            }
            row += mu_blocks_high;
        }
    }

    #[inline]
    pub(crate) fn cb_coeff_buffer_offset(
        mi_row: i32,
        mi_col: i32,
        mi_cols: i32,
        mib_size_log2: i32,
    ) -> isize {
        let stride = (mi_cols + (1 << mib_size_log2) - 1) >> mib_size_log2;
        ((mi_row >> mib_size_log2) * stride + (mi_col >> mib_size_log2)) as isize
    }

    pub(crate) const SOURCE_FILE: &CStr = c"upstream/aom/av1/encoder/encodetxb.c";

    #[inline]
    pub(crate) fn effective_mi_cols(mi_cols: i32, forced_max_w: i32) -> i32 {
        if forced_max_w != 0 {
            size_in_mi(forced_max_w)
        } else {
            mi_cols
        }
    }

    #[derive(Clone, Copy)]
    pub(crate) struct TxbAllocSpec {
        pub align: usize,
        pub bytes: usize,
        pub dbg_fmt: &'static CStr,
        pub rel_msg: &'static CStr,
        pub line: i32,
        pub overflow: bool,
    }

    pub(crate) fn plan_txb_alloc(
        mip: &CommonModeInfoParams,
        fdc: &FrameDimensionCfg,
        seq: &SequenceHeader,
        num_planes: i32,
    ) -> Option<(TxbBufLayout, [TxbAllocSpec; 4])> {
        let eff_cols = effective_mi_cols(mip.mi_cols, fdc.forced_max_frame_width);
        let eff_rows = if fdc.forced_max_frame_height != 0 {
            size_in_mi(fdc.forced_max_frame_height)
        } else {
            mip.mi_rows
        };
        let luma_max_sb_square = 1 << i32::from(num_pels_log2_lookup[seq.sb_size as usize]);
        let l = TxbBufLayout::compute(
            eff_rows,
            eff_cols,
            seq.mib_size_log2,
            num_planes,
            seq.subsampling_x,
            seq.subsampling_y,
            luma_max_sb_square,
        )?;
        let specs = [
            TxbAllocSpec {
                align: 0,
                bytes: core::mem::size_of::<CB_COEFF_BUFFER>().wrapping_mul(l.size),
                dbg_fmt: c"Failed to allocate cpi->coeff_buffer_base at %s:%d",
                rel_msg: c"Failed to allocate cpi->coeff_buffer_base",
                line: 64,
                overflow: false,
            },
            TxbAllocSpec {
                align: 32,
                bytes: core::mem::size_of::<tran_low_t>().wrapping_mul(l.num_tcoeffs),
                dbg_fmt: c"Failed to allocate coeff_buf_pool->tcoeff at %s:%d",
                rel_msg: c"Failed to allocate coeff_buf_pool->tcoeff",
                line: 71,
                overflow: core::mem::size_of::<tran_low_t>() > usize::MAX / l.num_tcoeffs,
            },
            TxbAllocSpec {
                align: 0,
                bytes: core::mem::size_of::<u16>()
                    .wrapping_mul(l.num_tcoeffs)
                    .wrapping_div(l.txb_unit_size),
                dbg_fmt: c"Failed to allocate coeff_buf_pool->eobs at %s:%d",
                rel_msg: c"Failed to allocate coeff_buf_pool->eobs",
                line: 78,
                overflow: core::mem::size_of::<u16>() > usize::MAX / l.num_tcoeffs,
            },
            TxbAllocSpec {
                align: 0,
                bytes: core::mem::size_of::<u8>()
                    .wrapping_mul(l.num_tcoeffs)
                    .wrapping_div(l.txb_unit_size),
                dbg_fmt: c"Failed to allocate coeff_buf_pool->entropy_ctx at %s:%d",
                rel_msg: c"Failed to allocate coeff_buf_pool->entropy_ctx",
                line: 85,
                overflow: core::mem::size_of::<u8>() > usize::MAX / l.num_tcoeffs,
            },
        ];
        Some((l, specs))
    }

    #[inline]
    pub(crate) fn check_txb_alloc_step(
        spec: &TxbAllocSpec,
        setjmp: i32,
        ok: bool,
    ) -> Option<(aom_codec_err_t, &'static CStr, Option<i32>)> {
        if spec.overflow {
            return Some((
                AOM_CODEC_ERROR,
                c"A multiplication would overflow size_t",
                None,
            ));
        }
        c_assert!(
            setjmp != 0,
            c"((cm)->error)->setjmp",
            SOURCE_FILE,
            spec.line as u32,
            c"av1_alloc_txb_buf"
        );
        if !ok {
            return Some(if cfg!(debug_assertions) {
                (AOM_CODEC_MEM_ERROR, spec.dbg_fmt, Some(spec.line))
            } else {
                (AOM_CODEC_MEM_ERROR, spec.rel_msg, None)
            });
        }
        None
    }

    pub(crate) fn link_txb_buf_pool(
        l: &TxbBufLayout,
        base: &mut [MaybeUninit<CB_COEFF_BUFFER>],
        pool: &CB_COEFF_BUFFER,
    ) {
        let mut tcoeff_off = 0usize;
        let mut unit_off = 0usize;
        for slot in &mut base[..l.size] {
            let mut entry = CB_COEFF_BUFFER {
                tcoeff: [core::ptr::null_mut(); 3],
                eobs: [core::ptr::null_mut(); 3],
                entropy_ctx: [core::ptr::null_mut(); 3],
            };
            for plane in 0..l.num_planes {
                let sq = if plane == AOM_PLANE_Y as usize {
                    l.luma_max_sb_square
                } else {
                    l.chroma_max_sb_square
                };
                entry.tcoeff[plane] = pool.tcoeff[0].wrapping_add(tcoeff_off);
                entry.eobs[plane] = pool.eobs[0].wrapping_add(unit_off);
                entry.entropy_ctx[plane] = pool.entropy_ctx[0].wrapping_add(unit_off);
                tcoeff_off += sq;
                unit_off += sq / l.txb_unit_size;
            }
            slot.write(entry);
        }
    }

    #[inline]
    pub(crate) fn write_txb_skip_sym(
        w: &mut aom_writer,
        ec_ctx: &mut FRAME_CONTEXT,
        eob: u16,
        ent_byte: u8,
        tx_size: TX_SIZE,
    ) -> Option<usize> {
        let (txb_skip_ctx, dc_sign_ctx) = decode_ent_ctxs(ent_byte);
        let txs_ctx = get_txsize_entropy_ctx(tx_size) as usize;
        write_symbol(
            w,
            i32::from(eob == 0),
            &mut ec_ctx.txb_skip_cdf[txs_ctx][txb_skip_ctx],
            2,
        );
        (eob != 0).then_some(dc_sign_ctx)
    }

    #[inline]
    pub(crate) fn begin_record_txb_output(
        slots: (&mut u8, &mut u16, &mut [[i32; 16]; 19]),
        meta: (i32, TXB_CTX, usize, TX_SIZE, TX_TYPE),
        qc: &[tran_low_t],
        tdst: &mut [tran_low_t],
    ) -> bool {
        let ((ent_slot, eob_slot, tx_type_used), (eob, txb_ctx, seg_eob, tx_size, tx_type)) =
            (slots, meta);
        *ent_slot = txb_ctx.txb_skip_ctx as u8;
        *eob_slot = eob as u16;
        if eob == 0 {
            return false;
        }
        if seg_eob > 0 {
            tdst[..seg_eob].copy_from_slice(&qc[..seg_eob]);
        }
        tx_type_used[tx_size as usize][tx_type as usize] += 1;
        true
    }

    #[inline]
    pub(crate) fn finalize_record_txb_slot(
        ent_slot: &mut u8,
        tdst0: tran_low_t,
        dc_sign_ctx: i32,
        abs_sum_level: &mut u64,
        pack_mt: bool,
        add: u64,
    ) {
        if pack_mt {
            *abs_sum_level = abs_sum_level.wrapping_add(add);
        }
        if tdst0 != 0 {
            *ent_slot = ent_with_dc_sign(*ent_slot, dc_sign_ctx);
        }
    }

    #[derive(Clone, Copy)]
    pub(crate) struct TxbLevelsMeta {
        pub(crate) width: i32,
        pub(crate) height: i32,
        pub(crate) n_coeffs: usize,
        pub(crate) levels_offset: usize,
        pub(crate) levels_len: usize,
        pub(crate) tx_class: TX_CLASS,
    }

    #[inline(always)]
    pub(crate) fn txb_levels_meta(tx_size: TX_SIZE, tx_type: TX_TYPE) -> TxbLevelsMeta {
        let width = get_txb_wide(tx_size);
        let height = get_txb_high(tx_size);
        let (w_usize, h_usize) = (width as usize, height as usize);
        let stride = h_usize + TX_PAD_HOR as usize;
        TxbLevelsMeta {
            width,
            height,
            n_coeffs: w_usize * h_usize,
            levels_offset: (TX_PAD_TOP * (height + TX_PAD_HOR)) as usize,
            levels_len: stride * (w_usize + TX_PAD_BOTTOM as usize),
            tx_class: tx_type_to_class[tx_type as usize],
        }
    }

    #[inline]
    pub(crate) fn assert_intra_mb_bsize(bsize: BLOCK_SIZE, ss_x: i32, ss_y: i32) {
        c_assert!(
            bsize == get_plane_block_size(bsize, ss_x, ss_y),
            c"bsize == get_plane_block_size(bsize, xd->plane[0].subsampling_x, xd->plane[0].subsampling_y)",
            SOURCE_FILE,
            447,
            c"av1_write_intra_coeffs_mb"
        );
    }

    #[inline]
    pub(crate) fn assert_not_dry_run_costcoeffs(dry_run: RUN_TYPE, line: u32, func: &'static CStr) {
        c_assert!(
            u32::from(dry_run) != DRY_RUN_COSTCOEFFS,
            c"args->dry_run != DRY_RUN_COSTCOEFFS",
            SOURCE_FILE,
            line,
            func
        );
    }

    #[inline]
    pub(crate) fn record_txb_slot_offsets(
        cb_offset: i32,
        block: i32,
        seg_skip: bool,
        tx_size: TX_SIZE,
    ) -> (isize, isize, usize) {
        let txb_offset = cb_offset / (TX_SIZE_W_MIN * TX_SIZE_H_MIN);
        let seg_eob = if seg_skip {
            0
        } else {
            av1_get_max_eob(tx_size)
        } as usize;
        (
            (txb_offset + block) as isize,
            (cb_offset + (block << 4)) as isize,
            seg_eob,
        )
    }

    #[inline]
    pub(crate) fn check_and_update_luma_tx_type(
        cfg: (TX_SIZE, TX_TYPE, i32, i32, bool, bool),
        refs: (
            &CommonQuantParams,
            &AV1EncoderConfig,
            &SPEED_FEATURES,
            &MB_MODE_INFO,
        ),
        ec_ctx: &mut FRAME_CONTEXT,
        default_tx_type: impl FnOnce() -> TX_TYPE,
    ) {
        let (tx_size, tx_type, is_inter, reduced_tx_set_used, seg_skip, allow_update_cdf) = cfg;
        let (qp, oxcf, sf, mbmi) = refs;
        let tc = &oxcf.txfm_cfg;
        if is_inter != 0 {
            if tc.use_inter_dct_only {
                c_assert!(
                    u32::from(tx_type) == DCT_DCT,
                    c"tx_type == DCT_DCT",
                    SOURCE_FILE,
                    522,
                    c"update_tx_type_count"
                );
            }
        } else if tc.use_intra_dct_only {
            c_assert!(
                u32::from(tx_type) == DCT_DCT,
                c"tx_type == DCT_DCT",
                SOURCE_FILE,
                526,
                c"update_tx_type_count"
            );
        } else if tc.use_intra_default_tx_only {
            let default_type = default_tx_type();
            c_assert!(
                tx_type == default_type
                    || sf.rt_sf.use_nonrd_pick_mode != 0
                    || u32::from(oxcf.mode) == REALTIME,
                c"tx_type == default_type || cpi->sf.rt_sf.use_nonrd_pick_mode || cpi->oxcf.mode == REALTIME",
                SOURCE_FILE,
                538,
                c"update_tx_type_count"
            );
        }
        update_tx_type_cdf(
            0,
            tx_size,
            tx_type,
            is_inter,
            reduced_tx_set_used,
            qp.base_qindex,
            mbmi.skip_txfm,
            seg_skip,
            mbmi.filter_intra_mode_info.use_filter_intra,
            mbmi.filter_intra_mode_info.filter_intra_mode,
            mbmi.mode,
            ec_ctx,
            allow_update_cdf,
        );
    }

    #[inline]
    pub(crate) fn update_and_finalize_txb(
        cfg: (usize, TX_SIZE, TX_CLASS, PLANE_TYPE, i32, bool, bool),
        bufs: (&[tran_low_t], &[i16], &[u8], tran_low_t),
        out: (&mut FRAME_CONTEXT, &mut u8, &mut u64),
        coeff_ctx_at: impl Fn(usize) -> i8,
    ) {
        let (eob, txs, tx_class, pt, dc_sign_ctx, acdf, pmt) = cfg;
        let (qcoeff, scan, levels, tdst0) = bufs;
        let (ec, ent, abs_sum) = out;
        let add = update_txb_coeff_cdfs(
            eob,
            txs,
            tx_class,
            pt,
            dc_sign_ctx as usize,
            acdf,
            pmt,
            qcoeff,
            scan,
            levels,
            coeff_ctx_at,
            ec,
        );
        finalize_record_txb_slot(ent, tdst0, dc_sign_ctx, abs_sum, pmt, add);
    }

    #[inline]
    pub(crate) fn finish_record_txb(
        bufs: (&[tran_low_t], &[i16], usize, tran_low_t),
        out: (&mut u8, i32, &mut u64, bool),
    ) {
        let ((qcoeff, scan, eob, tdst0), (ent, dc_sign_ctx, abs_sum, pmt)) = (bufs, out);
        let add = if pmt {
            sum_abs_levels(qcoeff, scan, eob)
        } else {
            0
        };
        finalize_record_txb_slot(ent, tdst0, dc_sign_ctx, abs_sum, pmt, add);
    }

    #[inline]
    pub(crate) fn write_coeffs_txb_entry(
        out: (&mut aom_writer, &mut FRAME_CONTEXT),
        cfg: (usize, TX_SIZE, TX_CLASS, PLANE_TYPE, usize),
        bufs: (&[tran_low_t], &[i16], &[u8]),
        coeff_ctx_at: impl Fn(usize) -> i8,
    ) {
        write_coeffs_txb_body(
            out.0,
            out.1,
            cfg.0,
            cfg.1,
            cfg.2,
            cfg.3,
            cfg.4,
            bufs.0,
            bufs.1,
            bufs.2,
            coeff_ctx_at,
        );
    }

    #[inline]
    pub(crate) fn update_txb_skip_cdf(
        ec_ctx: &mut FRAME_CONTEXT,
        tx_size: TX_SIZE,
        txb_skip_ctx: i32,
        eob: i32,
        allow_update_cdf: bool,
    ) {
        if allow_update_cdf {
            let txsize_ctx = get_txsize_entropy_ctx(tx_size) as usize;
            update_cdf_slice(
                &mut ec_ctx.txb_skip_cdf[txsize_ctx][txb_skip_ctx as usize],
                i8::from(eob == 0),
                2,
            );
        }
    }

    #[inline]
    pub(crate) fn ent_with_dc_sign(prev: u8, dc_sign_ctx: i32) -> u8 {
        (i32::from(prev) | (dc_sign_ctx << DC_SIGN_CTX_SHIFT)) as u8
    }

    #[inline]
    pub(crate) fn decode_ent_ctxs(ent_byte: u8) -> (usize, usize) {
        (
            (i32::from(ent_byte) & TXB_SKIP_CTX_MASK) as usize,
            ((i32::from(ent_byte) >> DC_SIGN_CTX_SHIFT) & DC_SIGN_CTX_MASK) as usize,
        )
    }
}

/// `av1_get_eob_pos_token` with its second result by value.
pub(crate) fn eob_pos_token(eob: i32) -> (i32, i32) {
    core_impl::eob_pos_token(eob)
}

/// Returns the first `len` entries of `av1_nz_map_ctx_offset[tx_size]`.
#[inline]
pub(crate) fn nz_map_ctx_offset_slice(tx_size: TX_SIZE, len: usize) -> &'static [i8] {
    &av1_nz_map_ctx_offset[tx_size as usize][..len]
}

// SAFETY: caller guarantees `cpi` points to a valid `AV1_COMP` with valid `common`,
// `common.seq_params`, and `common.error` (with active `setjmp` recovery).
pub unsafe extern "C-unwind" fn av1_alloc_txb_buf(cpi: *mut AV1_COMP) {
    let cm = &raw mut (*cpi).common;
    let (pool, err) = (&raw mut (*cpi).coeff_buffer_pool, (*cm).error);
    let np = av1_num_planes(cm);
    let plan = core_impl::plan_txb_alloc(
        &(*cm).mi_params,
        &(*cpi).oxcf.frm_dim_cfg,
        &*(*cm).seq_params,
        np,
    );
    let Some((l, specs)) = plan else {
        aom_internal_error(
            err,
            AOM_CODEC_ERROR,
            c"A multiplication would overflow size_t".as_ptr(),
        );
        return;
    };
    av1_free_txb_buf(cpi);
    let sf = core_impl::SOURCE_FILE.as_ptr();
    for (i, sp) in specs.iter().enumerate() {
        let p = if sp.align == 0 {
            aom_malloc(sp.bytes)
        } else {
            aom_memalign(sp.align, sp.bytes)
        };
        match i {
            0 => (*cpi).coeff_buffer_base = p.cast(),
            1 => (*pool).tcoeff = p.cast(),
            2 => (*pool).eobs = p.cast(),
            _ => (*pool).entropy_ctx = p.cast(),
        }
        if let Some((c, m, ln)) = core_impl::check_txb_alloc_step(sp, (*err).setjmp, !p.is_null()) {
            match ln {
                Some(ln) => aom_internal_error(err, c, m.as_ptr(), sf, ln),
                None => aom_internal_error(err, c, m.as_ptr()),
            }
        }
    }
    let (t, e, c) = (
        [(*pool).tcoeff; 3],
        [(*pool).eobs; 3],
        [(*pool).entropy_ctx; 3],
    );
    let tmp = CB_COEFF_BUFFER {
        tcoeff: t,
        eobs: e,
        entropy_ctx: c,
    };
    let dst = core::slice::from_raw_parts_mut((*cpi).coeff_buffer_base.cast(), l.size);
    core_impl::link_txb_buf_pool(&l, dst, &tmp);
}

// SAFETY: caller guarantees `cpi` points to a valid `AV1_COMP` whose txb pool
// pointers are either null or exclusively owned `aom_malloc`/`aom_memalign` buffers.
pub unsafe extern "C-unwind" fn av1_free_txb_buf(cpi: *mut AV1_COMP) {
    let pool = &raw mut (*cpi).coeff_buffer_pool;
    for p in [
        core::mem::replace(&mut (*cpi).coeff_buffer_base, core::ptr::null_mut()).cast(),
        core::mem::replace(&mut (*pool).tcoeff, core::ptr::null_mut()).cast(),
        core::mem::replace(&mut (*pool).eobs, core::ptr::null_mut()).cast(),
        core::mem::replace(&mut (*pool).entropy_ctx, core::ptr::null_mut()).cast(),
    ] {
        aom_free(p);
    }
}

// SAFETY: caller guarantees `extra` points to a writable (possibly uninitialized) `i32`.
pub unsafe extern "C-unwind" fn av1_get_eob_pos_token(eob: i32, extra: *mut i32) -> i32 {
    let (t, ex) = core_impl::eob_pos_token(eob);
    extra.write(ex);
    t
}

// SAFETY: caller guarantees `coeff` points to `width * height` readable `tran_low_t`
// values and `levels` points to at least
// `(height + TX_PAD_HOR) * (width + TX_PAD_BOTTOM) + TX_PAD_END` writable (possibly
// uninitialized) `u8` slots not aliasing `coeff`.
pub unsafe extern "C-unwind" fn av1_txb_init_levels_c(
    coeff: *const tran_low_t,
    width: i32,
    height: i32,
    levels: *mut u8,
) {
    let (w, h) = (width as usize, height as usize);
    let len = (h + TX_PAD_HOR as usize) * (w + TX_PAD_BOTTOM as usize) + TX_PAD_END as usize;
    core_impl::txb_init_levels(
        core::slice::from_raw_parts(coeff, w * h),
        w,
        h,
        core::slice::from_raw_parts_mut(levels.cast(), len),
    );
}

// SAFETY: caller guarantees `levels` points to a padded levels buffer whose first
// `(height + TX_PAD_HOR) * (width + TX_PAD_BOTTOM)` bytes are initialized (where
// `width = get_txb_wide(tx_size)` and `height = get_txb_high(tx_size)`; `TX_PAD_END`
// is only required as allocation headroom for SIMD kernels and need not be initialized),
// `scan` points to `eob` readable indices in `0..width*height`, and `coeff_contexts`
// points to at least `width * height` writable (possibly uninitialized) `i8` slots
// (16-byte aligned when dispatched through SIMD).
pub unsafe extern "C-unwind" fn av1_get_nz_map_contexts_c(
    levels: *const u8,
    scan: *const i16,
    eob: i32,
    txs: TX_SIZE,
    tc: TX_CLASS,
    cc: *mut i8,
) {
    let n = eob.max(0) as usize;
    if n <= 1 {
        if n == 1 {
            cc.add(*scan as usize).write(0);
        }
        return;
    }
    let m = core_impl::txb_levels_meta(txs, DCT_DCT as TX_TYPE);
    core_impl::get_nz_map_contexts(
        core::slice::from_raw_parts(levels, m.levels_len),
        core::slice::from_raw_parts(scan, n),
        n,
        txs,
        tc,
        nz_map_ctx_offset_slice(txs, m.n_coeffs),
        core::slice::from_raw_parts_mut(cc.cast(), m.n_coeffs),
    );
}

// SAFETY: caller guarantees `cm`, `x`, and `w` point to valid encoder/bitstream state
// for this tile thread (`(*x).e_mbd.tile_ctx` and `w` are exclusively owned by this
// thread), `(*x).cb_coef_buff` and `(*x).mbmi_ext_frame` cover `block` on `plane`,
// and RTCD pointers `av1_txb_init_levels` and `av1_get_nz_map_contexts` are initialized.
pub unsafe extern "C-unwind" fn av1_write_coeffs_txb(
    cm: *const AV1_COMMON,
    x: *mut MACROBLOCK,
    w: *mut aom_writer,
    br: i32,
    bc: i32,
    pl: i32,
    blk: i32,
    txs: TX_SIZE,
) {
    use core::slice::from_raw_parts as rs;
    let (xd, cb, pt) = (&raw mut (*x).e_mbd, (*x).cb_coef_buff, get_plane_type(pl));
    let off = (*(*x).mbmi_ext_frame).cb_offset[pt as usize] as i32;
    let (ui, co, _) = core_impl::record_txb_slot_offsets(off, blk, true, txs);
    let eob = *(*cb).eobs[pl as usize].offset(ui);
    let ent = *(*cb).entropy_ctx[pl as usize].offset(ui);
    let Some(dsc) = core_impl::write_txb_skip_sym(&mut *w, &mut *(*xd).tile_ctx, eob, ent, txs)
    else {
        return;
    };
    let red = i32::from((&raw const (*cm).features.reduced_tx_set_used).read());
    let tt = av1_get_tx_type(xd, pt, br, bc, txs, red);
    if pl == 0 {
        av1_write_tx_type(cm, xd, tt, txs, w);
    }
    let (m, eu) = (core_impl::txb_levels_meta(txs, tt), usize::from(eob));
    let mut lb = MaybeUninit::<[u8; 1312]>::uninit();
    let mut cb_ = MaybeUninit::<crate::platform::Aligned16<[i8; 4096]>>::uninit();
    let lp = lb.as_mut_ptr().cast::<u8>().add(m.levels_offset);
    let cp = cb_.as_mut_ptr().cast::<i8>();
    let (tp, sp) = (
        (*cb).tcoeff[pl as usize].offset(co),
        (*get_scan(txs, tt)).scan,
    );
    av1_txb_init_levels.unwrap()(tp, m.width, m.height, lp);
    av1_get_nz_map_contexts.unwrap()(lp, sp, i32::from(eob), txs, m.tx_class, cp);
    let bufs = (rs(tp, m.n_coeffs), rs(sp, eu), rs(lp, m.levels_len));
    let cfg = (eu, txs, m.tx_class, pt, dsc);
    core_impl::write_coeffs_txb_entry((&mut *w, &mut *(*xd).tile_ctx), cfg, bufs, |i| *cp.add(i));
}

// SAFETY: caller guarantees `cm`, `x`, and `w` point to valid encoder/bitstream state
// for the current intra macroblock of size `bsize`.
pub unsafe extern "C-unwind" fn av1_write_intra_coeffs_mb(
    cm: *const AV1_COMMON,
    x: *mut MACROBLOCK,
    w: *mut aom_writer,
    bs: BLOCK_SIZE,
) {
    let (xd, np) = (&raw mut (*x).e_mbd, av1_num_planes(cm) as usize);
    let p0 = &raw const (*xd).plane[0];
    core_impl::assert_intra_mb_bsize(bs, (*p0).subsampling_x, (*p0).subsampling_y);
    let cr = (*xd).is_chroma_ref;
    let ps = core::array::from_fn(|p| {
        let ok = p < np && (p == 0 || cr);
        let (ts, sx, sy) = if ok {
            let pd = &raw const (*xd).plane[p];
            (
                av1_get_tx_size(p as i32, xd),
                (*pd).subsampling_x,
                (*pd).subsampling_y,
            )
        } else {
            (0, 0, 0)
        };
        core_impl::IntraMbPlaneInfo {
            tx_size: ts,
            ss_x: sx,
            ss_y: sy,
        }
    });
    let (mw, mh) = (max_block_wide(xd, bs, 0), max_block_high(xd, bs, 0));
    let cb = |r, c, p, b, t| av1_write_coeffs_txb(cm, x, w, r, c, p, b, t);
    core_impl::walk_intra_mb_txbs(mw, mh, np, cr, &ps, cb);
}

// SAFETY: caller guarantees when `eob > 0`, `scan_order` and `(*scan_order).scan`
// cover `eob` readable indices, and `qcoeff` covers index `0` and every index in
// `scan[0..eob]`.
pub unsafe extern "C-unwind" fn av1_get_txb_entropy_context(
    qcoeff: *const tran_low_t,
    scan_order: *const SCAN_ORDER,
    eob: i32,
) -> u8 {
    if eob == 0 {
        return 0;
    }
    let sc = core::slice::from_raw_parts((*scan_order).scan, eob as usize);
    core_impl::get_txb_entropy_context_iter(*qcoeff, sc.iter().map(|&i| *qcoeff.add(i as usize)))
}

// SAFETY: caller guarantees `arg` points to a valid `tokenize_b_args` with valid
// `cpi` and thread-local `td`, `plane` in `0..3`, `block` valid within plane and
// coefficient buffers, and RTCD pointers `av1_txb_init_levels` and
// `av1_get_nz_map_contexts` initialized.
pub unsafe extern "C-unwind" fn av1_update_and_record_txb_context(
    pl: i32,
    blk: i32,
    br: i32,
    bc: i32,
    pb: BLOCK_SIZE,
    txs: TX_SIZE,
    arg: *mut core::ffi::c_void,
) {
    use core::slice::{from_raw_parts as rs, from_raw_parts_mut as rsm};
    let a = arg.cast::<tokenize_b_args>();
    let (cpi, td, dr) = ((*a).cpi, (*a).td, (*a).dry_run);
    core_impl::assert_not_dry_run_costcoeffs(dr, 601, c"av1_update_and_record_txb_context");
    let (cm, x) = (&raw const (*cpi).common, &raw mut (*td).mb);
    let xd = &raw mut (*x).e_mbd;
    let (p, pd) = (
        &raw mut (*x).plane[pl as usize],
        &raw mut (*xd).plane[pl as usize],
    );
    let eob = i32::from(*(*p).eobs.offset(blk as isize));
    let (qc, pt) = ((*p).qcoeff.offset((blk << 4) as isize), (*pd).plane_type);
    let red = i32::from((&raw const (*cm).features.reduced_tx_set_used).read());
    let tt = av1_get_tx_type(xd, pt, br, bc, txs, red);
    let so = get_scan(txs, tt);
    if u32::from(dr) != OUTPUT_ENABLED {
        let cul = if eob == 0 {
            0
        } else {
            i32::from(av1_get_txb_entropy_context(qc, so, eob))
        };
        av1_set_entropy_contexts(xd, pd, pl, pb, txs, cul, bc, br);
        return;
    }
    let (mbmi, mut tc) = (*(*xd).mi, core::mem::zeroed::<txb_ctx>());
    let ac = (*pd).above_entropy_context.offset(bc as isize);
    let lc = (*pd).left_entropy_context.offset(br as isize);
    get_txb_ctx(pb, txs, pl, ac, lc, &raw mut tc);
    let (acdf, ec, cb) = (
        (*a).allow_update_cdf != 0,
        &mut *(*xd).tile_ctx,
        (*x).cb_coef_buff,
    );
    core_impl::update_txb_skip_cdf(ec, txs, tc.txb_skip_ctx, eob, acdf);
    let ss = segfeature_active(
        &raw const (*cm).seg,
        (*mbmi).segment_id(),
        SEG_LVL_SKIP as u8,
    ) != 0;
    let cbo = (*(*x).mbmi_ext_frame).cb_offset[pt as usize] as i32;
    let (ui, co, se) = core_impl::record_txb_slot_offsets(cbo, blk, ss, txs);
    let m = core_impl::txb_levels_meta(txs, tt);
    let ent = &mut *(*cb).entropy_ctx[pl as usize].offset(ui);
    let eobs = &mut *(*cb).eobs[pl as usize].offset(ui);
    let (tdst, n) = ((*cb).tcoeff[pl as usize].offset(co), m.n_coeffs.max(se));
    let slots = (&mut *ent, eobs, &mut (*td).rd_counts.tx_type_used);
    if !core_impl::begin_record_txb_output(slots, (eob, tc, se, txs, tt), rs(qc, n), rsm(tdst, n)) {
        av1_set_entropy_contexts(xd, pd, pl, pb, txs, 0, bc, br);
        return;
    }
    let mut lb = MaybeUninit::<[u8; 1312]>::uninit();
    let mut cb_ = MaybeUninit::<crate::platform::Aligned16<[i8; 4096]>>::uninit();
    let (lp, cp, sp) = (
        lb.as_mut_ptr().cast::<u8>().add(m.levels_offset),
        cb_.as_mut_ptr().cast::<i8>(),
        (*so).scan,
    );
    av1_txb_init_levels.unwrap()(tdst, m.width, m.height, lp);
    if pl == 0 {
        let sct = (&raw const (*cpi).use_screen_content_tools).read();
        let cfg = (txs, tt, is_inter_block(mbmi), red, ss, acdf);
        let refs = (&(*cm).quant_params, &(*cpi).oxcf, &(*cpi).sf, &*mbmi);
        core_impl::check_and_update_luma_tx_type(cfg, refs, ec, || {
            get_default_tx_type(0, xd, txs, sct)
        });
    }
    av1_get_nz_map_contexts.unwrap()(lp, sp, eob, txs, m.tx_class, cp);
    let pmt = (&raw const (*cpi).mt_info.pack_bs_mt_enabled).read();
    let cfg = (eob as usize, txs, m.tx_class, pt, tc.dc_sign_ctx, acdf, pmt);
    let bufs = (
        rs(qc, m.n_coeffs),
        rs(sp, eob as usize),
        rs(lp, m.levels_len),
        *tdst,
    );
    let out = (ec, ent, &mut (*td).abs_sum_level);
    core_impl::update_and_finalize_txb(cfg, bufs, out, |i| *cp.add(i));
    let cul = i32::from(av1_get_txb_entropy_context(tdst, so, eob));
    av1_set_entropy_contexts(xd, pd, pl, pb, txs, cul, bc, br);
}

// SAFETY: caller guarantees `arg` points to a valid `tokenize_b_args` with valid
// `cpi` and thread-local `td`, `plane` in `0..3`, and `block` valid within plane
// and coefficient buffers.
pub unsafe extern "C-unwind" fn av1_record_txb_context(
    pl: i32,
    blk: i32,
    br: i32,
    bc: i32,
    pb: BLOCK_SIZE,
    txs: TX_SIZE,
    arg: *mut core::ffi::c_void,
) {
    use core::slice::{from_raw_parts as rs, from_raw_parts_mut as rsm};
    let a = arg.cast::<tokenize_b_args>();
    let (cpi, td, dr) = ((*a).cpi, (*a).td, (*a).dry_run);
    core_impl::assert_not_dry_run_costcoeffs(dr, 763, c"av1_record_txb_context");
    let (cm, x) = (&raw const (*cpi).common, &raw mut (*td).mb);
    let xd = &raw mut (*x).e_mbd;
    let (p, pd) = (
        &raw mut (*x).plane[pl as usize],
        &raw mut (*xd).plane[pl as usize],
    );
    let eob = i32::from(*(*p).eobs.offset(blk as isize));
    let (qc, pt) = ((*p).qcoeff.offset((blk << 4) as isize), (*pd).plane_type);
    let red = i32::from((&raw const (*cm).features.reduced_tx_set_used).read());
    let tt = av1_get_tx_type(xd, pt, br, bc, txs, red);
    let so = get_scan(txs, tt);
    if u32::from(dr) != OUTPUT_ENABLED {
        let cul = if eob == 0 {
            0
        } else {
            i32::from(av1_get_txb_entropy_context(qc, so, eob))
        };
        av1_set_entropy_contexts(xd, pd, pl, pb, txs, cul, bc, br);
        return;
    }
    let (mbmi, mut tc, cb) = (*(*xd).mi, core::mem::zeroed::<txb_ctx>(), (*x).cb_coef_buff);
    let ac = (*pd).above_entropy_context.offset(bc as isize);
    let lc = (*pd).left_entropy_context.offset(br as isize);
    get_txb_ctx(pb, txs, pl, ac, lc, &raw mut tc);
    let ss = segfeature_active(
        &raw const (*cm).seg,
        (*mbmi).segment_id(),
        SEG_LVL_SKIP as u8,
    ) != 0;
    let cbo = (*(*x).mbmi_ext_frame).cb_offset[pt as usize] as i32;
    let (ui, co, se) = core_impl::record_txb_slot_offsets(cbo, blk, ss, txs);
    let m = core_impl::txb_levels_meta(txs, tt);
    let ent = &mut *(*cb).entropy_ctx[pl as usize].offset(ui);
    let eobs = &mut *(*cb).eobs[pl as usize].offset(ui);
    let (tdst, n) = ((*cb).tcoeff[pl as usize].offset(co), m.n_coeffs.max(se));
    let slots = (&mut *ent, eobs, &mut (*td).rd_counts.tx_type_used);
    if !core_impl::begin_record_txb_output(slots, (eob, tc, se, txs, tt), rs(qc, n), rsm(tdst, n)) {
        av1_set_entropy_contexts(xd, pd, pl, pb, txs, 0, bc, br);
        return;
    }
    let pmt = (&raw const (*cpi).mt_info.pack_bs_mt_enabled).read();
    let bufs = (
        rs(qc, m.n_coeffs),
        rs((*so).scan, eob as usize),
        eob as usize,
        *tdst,
    );
    core_impl::finish_record_txb(bufs, (ent, tc.dc_sign_ctx, &mut (*td).abs_sum_level, pmt));
    let cul = i32::from(av1_get_txb_entropy_context(tdst, so, eob));
    av1_set_entropy_contexts(xd, pd, pl, pb, txs, cul, bc, br);
}

// SAFETY: caller guarantees `cpi` and thread-local `td` point to valid encoder state
// for the current intra macroblock of size `bsize`.
pub unsafe extern "C-unwind" fn av1_update_intra_mb_txb_context(
    cpi: *const AV1_COMP,
    td: *mut ThreadData,
    dry_run: RUN_TYPE,
    bs: BLOCK_SIZE,
    acdf: u8,
) {
    let (np, xd) = (
        av1_num_planes(&raw const (*cpi).common),
        &raw mut (*td).mb.e_mbd,
    );
    if (*(*(*xd).mi)).skip_txfm != 0 {
        av1_reset_entropy_context(xd, bs, np);
        return;
    }
    let mut a = tokenize_b_args {
        cpi,
        td,
        this_rate: 0,
        allow_update_cdf: acdf,
        dry_run,
    };
    let v: foreach_transformed_block_visitor = Some(if acdf != 0 {
        av1_update_and_record_txb_context
    } else {
        av1_record_txb_context
    });
    for p in 0..np {
        if p != 0 && !(*xd).is_chroma_ref {
            break;
        }
        let pd = &raw const (*xd).plane[p as usize];
        let pb = get_plane_block_size(bs, (*pd).subsampling_x, (*pd).subsampling_y);
        av1_foreach_transformed_block_in_plane(xd, pb, p, v, (&raw mut a).cast());
    }
}

// SAFETY: caller guarantees `cpi` points to a valid `AV1_COMP` with initialized
// `coeff_buffer_base` covering superblock `(mi_row, mi_col)`.
pub unsafe extern "C-unwind" fn av1_get_cb_coeff_buffer(
    cpi: *const AV1_COMP,
    mr: i32,
    mc: i32,
) -> *mut CB_COEFF_BUFFER {
    let cm = &raw const (*cpi).common;
    let cols = core_impl::effective_mi_cols(
        (&raw const (*cm).mi_params.mi_cols).read(),
        (&raw const (*cpi).oxcf.frm_dim_cfg.forced_max_frame_width).read(),
    );
    let log2 = (*(&raw const (*cm).seq_params).read()).mib_size_log2;
    (*cpi)
        .coeff_buffer_base
        .offset(core_impl::cb_coeff_buffer_offset(mr, mc, cols, log2))
}

#[cfg(test)]
mod tests {
    use core::mem::MaybeUninit;

    use super::*;

    #[test]
    fn txb_buf_layout_and_eob_pos_token() {
        let layout = core_impl::TxbBufLayout::compute(64, 64, 5, 3, 1, 1, 128 * 128).unwrap();
        assert_eq!(layout.size, 4);
        assert_eq!(layout.chroma_max_sb_square, 64 * 64);
        assert_eq!(layout.num_tcoeffs, 4 * (128 * 128 + 2 * 64 * 64));

        // EOB token boundaries: 1->(1,0), 2->(2,0), 3->(3,0), 4->(3,1), 5->(4,0), 8->(4,3)
        assert_eq!(eob_pos_token(1), (1, 0));
        assert_eq!(eob_pos_token(2), (2, 0));
        assert_eq!(eob_pos_token(3), (3, 0));
        assert_eq!(eob_pos_token(4), (3, 1));
        assert_eq!(eob_pos_token(5), (4, 0));
        assert_eq!(eob_pos_token(8), (4, 3));
        assert_eq!(eob_pos_token(16), (5, 7));
    }

    #[test]
    fn txb_init_levels_and_nz_map_contexts_handle_eob_edge_cases() {
        let coeff: [tran_low_t; 16] = [12, -3, 0, 1, 200, 0, -1, 0, 0, 0, 0, 0, 0, 0, 0, 0];
        let mut levels_buf = [MaybeUninit::<u8>::uninit(); 128];
        let stride = 4 + TX_PAD_HOR as usize;
        core_impl::txb_init_levels(&coeff, 4, 4, &mut levels_buf);
        // Simulate x86-64 SSE4.1/AVX2 kernels that leave the trailing `TX_PAD_END` bytes
        // uninitialized: only slice `stride * (4 + TX_PAD_BOTTOM)`.
        let levels_len = stride * (4 + TX_PAD_BOTTOM as usize);
        for slot in &mut levels_buf[levels_len..levels_len + TX_PAD_END as usize] {
            *slot = MaybeUninit::uninit();
        }
        // SAFETY: `txb_init_levels` initialized all `levels_len` bytes before `TX_PAD_END`.
        let levels: &[u8] = unsafe {
            assert_eq!(levels_buf[0].assume_init(), 12);
            assert_eq!(levels_buf[1].assume_init(), 3);
            assert_eq!(levels_buf[stride].assume_init(), INT8_MAX as u8);
            assert_eq!(levels_buf[4].assume_init(), 0);
            core::slice::from_raw_parts(levels_buf.as_ptr().cast::<u8>(), levels_len)
        };

        let scan: [i16; 16] = [0, 1, 4, 8, 5, 2, 3, 6, 9, 12, 13, 10, 7, 11, 14, 15];
        let nz_offset = &av1_nz_map_ctx_offset[TX_4X4 as usize][..16];

        // Test eob == 1: single EOB coefficient at scan index 0 always gets context 0.
        let mut ctx_eob1 = [MaybeUninit::<i8>::uninit(); 16];
        core_impl::get_nz_map_contexts(
            &[],
            &scan,
            1,
            TX_4X4 as TX_SIZE,
            TX_CLASS_2D as TX_CLASS,
            nz_offset,
            &mut ctx_eob1,
        );
        // SAFETY: `get_nz_map_contexts` initialized `ctx_eob1[scan[0]]`.
        assert_eq!(unsafe { ctx_eob1[0].assume_init() }, 0);

        // Test eob > 1 with initialized levels across 2D, HORIZ, and VERT classes.
        let mut ctxs = [MaybeUninit::<i8>::uninit(); 16];
        for &tx_class in &[
            TX_CLASS_2D as TX_CLASS,
            TX_CLASS_HORIZ as TX_CLASS,
            TX_CLASS_VERT as TX_CLASS,
        ] {
            core_impl::get_nz_map_contexts(
                levels,
                &scan,
                5,
                TX_4X4 as TX_SIZE,
                tx_class,
                nz_offset,
                &mut ctxs,
            );
            for &pos in &scan[..5] {
                // SAFETY: `get_nz_map_contexts` initialized `ctxs[pos]` for all `pos` in `scan[..5]`.
                let c = unsafe { ctxs[pos as usize].assume_init() };
                assert!((0..42).contains(&c));
            }
        }
    }

    #[test]
    fn entropy_context_sum_and_intra_walk() {
        let qcoeff: [tran_low_t; 16] = [-5, 2, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
        let scan: [i16; 16] = [0, 1, 4, 8, 5, 2, 3, 6, 9, 12, 13, 10, 7, 11, 14, 15];
        assert_eq!(core_impl::sum_abs_levels(&qcoeff, &scan, 3), 8);
        // cul_level clamped to 7 with negative DC sign => (1 << COEFF_CONTEXT_BITS) | 7 = 15
        assert_eq!(core_impl::get_txb_entropy_context(&qcoeff, &scan, 3), 15);
        // Positive DC sign => (2 << COEFF_CONTEXT_BITS) + 3 = 19
        assert_eq!(core_impl::set_dc_sign_val(3, 10), 19);
        assert_eq!(core_impl::set_dc_sign_val(3, 0), 3);

        let planes = [
            core_impl::IntraMbPlaneInfo {
                tx_size: TX_4X4 as TX_SIZE,
                ss_x: 0,
                ss_y: 0,
            },
            core_impl::IntraMbPlaneInfo {
                tx_size: TX_4X4 as TX_SIZE,
                ss_x: 1,
                ss_y: 1,
            },
            core_impl::IntraMbPlaneInfo {
                tx_size: TX_4X4 as TX_SIZE,
                ss_x: 1,
                ss_y: 1,
            },
        ];
        let mut visited = Vec::new();
        core_impl::walk_intra_mb_txbs(2, 2, 3, true, &planes, |p, blk, r, c, txs| {
            visited.push((p, blk, r, c, txs));
        });
        // 4 Y blocks + 1 U block + 1 V block = 6 blocks total for 8x8 4:2:0.
        assert_eq!(visited.len(), 6);
        assert_eq!(core_impl::cb_coeff_buffer_offset(32, 64, 128, 5), 6);
    }
}
