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
    av1_get_max_eob, av1_get_tx_size, av1_get_tx_type, av1_reset_entropy_context,
    av1_set_entropy_contexts, get_default_tx_type, get_plane_block_size, get_plane_type,
    is_inter_block,
};
use crate::av1::common::common_data::num_pels_log2_lookup;
use crate::av1::common::entropy::get_txsize_entropy_ctx;
use crate::av1::common::scan::get_scan;
use crate::av1::common::seg_common::segfeature_active;
use crate::av1::common::txb_common::{
    av1_nz_map_ctx_offset, get_txb_ctx, get_txb_high, get_txb_wide, tx_type_to_class,
};
use crate::av1::encoder::bitstream::av1_write_tx_type;
use crate::av1::encoder::encodemb::av1_foreach_transformed_block_in_plane;
use crate::av1::encoder::encoder_utils::size_in_mi;
use crate::av1::encoder::types::*;
use crate::platform::c_assert;
use crate::types::*;

pub const INT8_MAX: i32 = 127;

#[forbid(unsafe_code)]
pub(crate) mod core_impl {
    use core::mem::MaybeUninit;

    use crate::aom_dsp::aom_dsp_common::clamp;
    use crate::aom_dsp::bitwriter::{write_bit, write_cdf};
    use crate::aom_dsp::prob::update_cdf_slice;
    use crate::av1::common::blockd::{
        av1_get_ext_tx_set_type, av1_num_ext_tx_set, fimode_to_intradir, get_ext_tx_set,
        get_ext_tx_types,
    };
    use crate::av1::common::common_data::{
        mi_size_high, mi_size_wide, tx_size_high_unit, tx_size_wide_unit, txsize_log2_minus4,
        txsize_sqr_map,
    };
    use crate::av1::common::entropy::get_txsize_entropy_ctx;
    use crate::av1::common::entropymode::av1_ext_tx_ind;
    use crate::av1::common::txb_common::{
        av1_eob_group_start, av1_eob_offset_bits, clip_max3, get_txb_bhl, get_txb_wide,
        nz_map_ctx_offset_1d,
    };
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
}

/// `av1_get_eob_pos_token` with its second result by value.
pub(crate) fn eob_pos_token(eob: i32) -> (i32, i32) {
    core_impl::eob_pos_token(eob)
}

// SAFETY: `tx_size` is a valid `TX_SIZE` (`0..19`) and `av1_nz_map_ctx_offset[tx_size]`
// points to a static lookup table covering at least `get_txb_wide(tx_size) * get_txb_high(tx_size)`
// entries.
#[inline]
pub(crate) unsafe fn nz_map_ctx_offset_slice(tx_size: TX_SIZE, len: usize) -> &'static [i8] {
    core::slice::from_raw_parts(av1_nz_map_ctx_offset[tx_size as usize], len)
}

// SAFETY: caller guarantees `cpi` points to a valid `AV1_COMP` with valid `common`,
// `common.seq_params`, and `common.error` (with active `setjmp` recovery).
pub unsafe extern "C-unwind" fn av1_alloc_txb_buf(cpi: *mut AV1_COMP) {
    let cm = &raw mut (*cpi).common;
    let coeff_buf_pool = &raw mut (*cpi).coeff_buffer_pool;
    let mut mi_rows = (*cm).mi_params.mi_rows;
    let mut mi_cols = (*cm).mi_params.mi_cols;
    if (*cpi).oxcf.frm_dim_cfg.forced_max_frame_width != 0 {
        mi_cols = size_in_mi((*cpi).oxcf.frm_dim_cfg.forced_max_frame_width);
    }
    if (*cpi).oxcf.frm_dim_cfg.forced_max_frame_height != 0 {
        mi_rows = size_in_mi((*cpi).oxcf.frm_dim_cfg.forced_max_frame_height);
    }
    let seq = (*cm).seq_params;
    let luma_max_sb_square = 1 << i32::from(num_pels_log2_lookup[(*seq).sb_size as usize]);
    let Some(layout) = core_impl::TxbBufLayout::compute(
        mi_rows,
        mi_cols,
        (*seq).mib_size_log2,
        av1_num_planes(cm),
        (*seq).subsampling_x,
        (*seq).subsampling_y,
        luma_max_sb_square,
    ) else {
        aom_internal_error(
            (*cm).error,
            AOM_CODEC_ERROR,
            c"A multiplication would overflow size_t".as_ptr(),
        );
        return;
    };

    av1_free_txb_buf(cpi);
    c_assert!(
        (*(*cm).error).setjmp != 0,
        c"((cm)->error)->setjmp",
        c"upstream/aom/av1/encoder/encodetxb.c",
        64,
        c"av1_alloc_txb_buf"
    );
    let cb_base = aom_malloc(core::mem::size_of::<CB_COEFF_BUFFER>().wrapping_mul(layout.size))
        .cast::<CB_COEFF_BUFFER>();
    (*cpi).coeff_buffer_base = cb_base;
    if cb_base.is_null() {
        if cfg!(debug_assertions) {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                c"Failed to allocate cpi->coeff_buffer_base at %s:%d".as_ptr(),
                c"upstream/aom/av1/encoder/encodetxb.c".as_ptr(),
                64,
            );
        } else {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                c"Failed to allocate cpi->coeff_buffer_base".as_ptr(),
            );
        }
    }

    if core::mem::size_of::<tran_low_t>() > usize::MAX / layout.num_tcoeffs {
        aom_internal_error(
            (*cm).error,
            AOM_CODEC_ERROR,
            c"A multiplication would overflow size_t".as_ptr(),
        );
    }
    c_assert!(
        (*(*cm).error).setjmp != 0,
        c"((cm)->error)->setjmp",
        c"upstream/aom/av1/encoder/encodetxb.c",
        71,
        c"av1_alloc_txb_buf"
    );
    let tcoeff_base = aom_memalign(
        32,
        core::mem::size_of::<tran_low_t>().wrapping_mul(layout.num_tcoeffs),
    )
    .cast::<tran_low_t>();
    (*coeff_buf_pool).tcoeff = tcoeff_base;
    if tcoeff_base.is_null() {
        if cfg!(debug_assertions) {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                c"Failed to allocate coeff_buf_pool->tcoeff at %s:%d".as_ptr(),
                c"upstream/aom/av1/encoder/encodetxb.c".as_ptr(),
                71,
            );
        } else {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                c"Failed to allocate coeff_buf_pool->tcoeff".as_ptr(),
            );
        }
    }

    if core::mem::size_of::<u16>() > usize::MAX / layout.num_tcoeffs {
        aom_internal_error(
            (*cm).error,
            AOM_CODEC_ERROR,
            c"A multiplication would overflow size_t".as_ptr(),
        );
    }
    c_assert!(
        (*(*cm).error).setjmp != 0,
        c"((cm)->error)->setjmp",
        c"upstream/aom/av1/encoder/encodetxb.c",
        78,
        c"av1_alloc_txb_buf"
    );
    let eobs_base = aom_malloc(
        core::mem::size_of::<u16>()
            .wrapping_mul(layout.num_tcoeffs)
            .wrapping_div(layout.txb_unit_size),
    )
    .cast::<u16>();
    (*coeff_buf_pool).eobs = eobs_base;
    if eobs_base.is_null() {
        if cfg!(debug_assertions) {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                c"Failed to allocate coeff_buf_pool->eobs at %s:%d".as_ptr(),
                c"upstream/aom/av1/encoder/encodetxb.c".as_ptr(),
                78,
            );
        } else {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                c"Failed to allocate coeff_buf_pool->eobs".as_ptr(),
            );
        }
    }

    if core::mem::size_of::<u8>() > usize::MAX / layout.num_tcoeffs {
        aom_internal_error(
            (*cm).error,
            AOM_CODEC_ERROR,
            c"A multiplication would overflow size_t".as_ptr(),
        );
    }
    c_assert!(
        (*(*cm).error).setjmp != 0,
        c"((cm)->error)->setjmp",
        c"upstream/aom/av1/encoder/encodetxb.c",
        85,
        c"av1_alloc_txb_buf"
    );
    let entropy_ctx_base = aom_malloc(
        core::mem::size_of::<u8>()
            .wrapping_mul(layout.num_tcoeffs)
            .wrapping_div(layout.txb_unit_size),
    )
    .cast::<u8>();
    (*coeff_buf_pool).entropy_ctx = entropy_ctx_base;
    if entropy_ctx_base.is_null() {
        if cfg!(debug_assertions) {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                c"Failed to allocate coeff_buf_pool->entropy_ctx at %s:%d".as_ptr(),
                c"upstream/aom/av1/encoder/encodetxb.c".as_ptr(),
                85,
            );
        } else {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                c"Failed to allocate coeff_buf_pool->entropy_ctx".as_ptr(),
            );
        }
    }

    let mut tcoeff_off = 0usize;
    let mut unit_off = 0usize;
    for i in 0..layout.size {
        let entry = cb_base.add(i);
        for plane in 0..layout.num_planes {
            let max_sb_square = if plane == AOM_PLANE_Y as usize {
                layout.luma_max_sb_square
            } else {
                layout.chroma_max_sb_square
            };
            (&raw mut (*entry).tcoeff[plane]).write(tcoeff_base.add(tcoeff_off));
            (&raw mut (*entry).eobs[plane]).write(eobs_base.add(unit_off));
            (&raw mut (*entry).entropy_ctx[plane]).write(entropy_ctx_base.add(unit_off));
            tcoeff_off += max_sb_square;
            unit_off += max_sb_square / layout.txb_unit_size;
        }
    }
}

// SAFETY: caller guarantees `cpi` points to a valid `AV1_COMP` whose txb pool
// pointers are either null or exclusively owned `aom_malloc`/`aom_memalign` buffers.
pub unsafe extern "C-unwind" fn av1_free_txb_buf(cpi: *mut AV1_COMP) {
    let coeff_buf_pool = &raw mut (*cpi).coeff_buffer_pool;
    aom_free((*cpi).coeff_buffer_base.cast::<core::ffi::c_void>());
    (*cpi).coeff_buffer_base = core::ptr::null_mut();
    aom_free((*coeff_buf_pool).tcoeff.cast::<core::ffi::c_void>());
    (*coeff_buf_pool).tcoeff = core::ptr::null_mut();
    aom_free((*coeff_buf_pool).eobs.cast::<core::ffi::c_void>());
    (*coeff_buf_pool).eobs = core::ptr::null_mut();
    aom_free((*coeff_buf_pool).entropy_ctx.cast::<core::ffi::c_void>());
    (*coeff_buf_pool).entropy_ctx = core::ptr::null_mut();
}

// SAFETY: caller guarantees `extra` points to a writable (possibly uninitialized) `i32`.
pub unsafe extern "C-unwind" fn av1_get_eob_pos_token(eob: i32, extra: *mut i32) -> i32 {
    let (t, eob_extra) = core_impl::eob_pos_token(eob);
    extra.write(eob_extra);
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
    let w = width as usize;
    let h = height as usize;
    let stride = h + TX_PAD_HOR as usize;
    let levels_len = stride * (w + TX_PAD_BOTTOM as usize) + TX_PAD_END as usize;
    let coeff_slice = core::slice::from_raw_parts(coeff, w * h);
    let levels_slice =
        core::slice::from_raw_parts_mut(levels.cast::<MaybeUninit<u8>>(), levels_len);
    core_impl::txb_init_levels(coeff_slice, w, h, levels_slice);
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
    tx_size: TX_SIZE,
    tx_class: TX_CLASS,
    coeff_contexts: *mut i8,
) {
    let eob_usize = eob.max(0) as usize;
    if eob_usize == 0 {
        return;
    }
    if eob_usize == 1 {
        coeff_contexts.add(*scan as usize).write(0);
        return;
    }
    let width = get_txb_wide(tx_size) as usize;
    let height = get_txb_high(tx_size) as usize;
    let stride = height + TX_PAD_HOR as usize;
    // x86-64 SSE4.1/AVX2 `av1_txb_init_levels` only initializes `stride * (width + TX_PAD_BOTTOM)`
    // bytes (leaving `TX_PAD_END` untouched); scalar reads never index beyond that bound.
    let levels_len = stride * (width + TX_PAD_BOTTOM as usize);
    let n_coeffs = width * height;
    let levels_slice = core::slice::from_raw_parts(levels, levels_len);
    let scan_slice = core::slice::from_raw_parts(scan, eob_usize);
    let nz_ctx_offset = nz_map_ctx_offset_slice(tx_size, n_coeffs);
    let out_slice =
        core::slice::from_raw_parts_mut(coeff_contexts.cast::<MaybeUninit<i8>>(), n_coeffs);
    core_impl::get_nz_map_contexts(
        levels_slice,
        scan_slice,
        eob_usize,
        tx_size,
        tx_class,
        nz_ctx_offset,
        out_slice,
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
    blk_row: i32,
    blk_col: i32,
    plane: i32,
    block: i32,
    tx_size: TX_SIZE,
) {
    let xd = &raw mut (*x).e_mbd;
    let cb_coef_buff = (*x).cb_coef_buff;
    let plane_type = get_plane_type(plane);
    let cb_offset = (*(*x).mbmi_ext_frame).cb_offset[plane_type as usize] as i32;
    let txb_offset = cb_offset / (TX_SIZE_W_MIN * TX_SIZE_H_MIN);
    let eob = *(*cb_coef_buff).eobs[plane as usize].offset((txb_offset + block) as isize);
    let ent_byte =
        *(*cb_coef_buff).entropy_ctx[plane as usize].offset((txb_offset + block) as isize);
    let txb_skip_ctx = (i32::from(ent_byte) & TXB_SKIP_CTX_MASK) as usize;
    let txs_ctx = get_txsize_entropy_ctx(tx_size) as usize;
    let ec_ctx = (*xd).tile_ctx;
    core_impl::write_symbol(
        &mut *w,
        i32::from(eob == 0),
        &mut (*ec_ctx).txb_skip_cdf[txs_ctx][txb_skip_ctx],
        2,
    );
    if eob == 0 {
        return;
    }

    let tx_type = av1_get_tx_type(
        xd,
        plane_type,
        blk_row,
        blk_col,
        tx_size,
        i32::from((*cm).features.reduced_tx_set_used),
    );
    if plane == 0 {
        av1_write_tx_type(cm, xd, tx_type, tx_size, w);
    }

    let tx_class = tx_type_to_class[tx_type as usize];
    let width = get_txb_wide(tx_size);
    let height = get_txb_high(tx_size);
    let (w_usize, h_usize) = (width as usize, height as usize);
    let n_coeffs = w_usize * h_usize;
    let stride = h_usize + TX_PAD_HOR as usize;
    let levels_offset = (TX_PAD_TOP * (height + TX_PAD_HOR)) as usize;
    // x86-64 SSE4.1/AVX2 `av1_txb_init_levels` only initializes `stride * (w + TX_PAD_BOTTOM)`
    // bytes while `levels_buf` keeps 1312 bytes of total headroom for SIMD vector loads.
    let levels_len = stride * (w_usize + TX_PAD_BOTTOM as usize);

    let mut levels_buf = MaybeUninit::<[u8; 1312]>::uninit();
    let levels_ptr = levels_buf.as_mut_ptr().cast::<u8>().add(levels_offset);
    let tcoeff_ptr =
        (*cb_coef_buff).tcoeff[plane as usize].offset((cb_offset + (block << 4)) as isize);
    // SAFETY: `tcoeff_ptr` covers `width * height` coefficients and `levels_ptr`
    // has `1312 - levels_offset >= levels_len + TX_PAD_END` writable bytes.
    av1_txb_init_levels.expect("non-null function pointer")(tcoeff_ptr, width, height, levels_ptr);

    let scan_order = get_scan(tx_size, tx_type);
    let scan_ptr = (*scan_order).scan;
    let mut coeff_contexts = MaybeUninit::<crate::platform::Aligned16<[i8; 4096]>>::uninit();
    let ctx_ptr = coeff_contexts.as_mut_ptr().cast::<i8>();
    // SAFETY: `coeff_contexts` is 16-byte aligned with 4096 bytes of headroom as
    // required by SSE2/NEON `av1_get_nz_map_contexts` kernels; it initializes every
    // entry at `scan[0..eob]`.
    av1_get_nz_map_contexts.expect("non-null function pointer")(
        levels_ptr,
        scan_ptr,
        i32::from(eob),
        tx_size,
        tx_class,
        ctx_ptr,
    );

    let eob_usize = usize::from(eob);
    let dc_sign_ctx = ((i32::from(ent_byte) >> DC_SIGN_CTX_SHIFT) & DC_SIGN_CTX_MASK) as usize;
    let tcoeff_slice = core::slice::from_raw_parts(tcoeff_ptr, n_coeffs);
    let scan_slice = core::slice::from_raw_parts(scan_ptr, eob_usize);
    let levels_slice = core::slice::from_raw_parts(levels_ptr, levels_len);
    core_impl::write_coeffs_txb_body(
        &mut *w,
        &mut *ec_ctx,
        eob_usize,
        tx_size,
        tx_class,
        plane_type,
        dc_sign_ctx,
        tcoeff_slice,
        scan_slice,
        levels_slice,
        |pos| *ctx_ptr.add(pos),
    );
}

// SAFETY: caller guarantees `cm`, `x`, and `w` point to valid encoder/bitstream state
// for the current intra macroblock of size `bsize`.
pub unsafe extern "C-unwind" fn av1_write_intra_coeffs_mb(
    cm: *const AV1_COMMON,
    x: *mut MACROBLOCK,
    w: *mut aom_writer,
    bsize: BLOCK_SIZE,
) {
    let xd = &raw mut (*x).e_mbd;
    let num_planes = av1_num_planes(cm) as usize;
    c_assert!(
        bsize
            == get_plane_block_size(
                bsize,
                (*xd).plane[0].subsampling_x,
                (*xd).plane[0].subsampling_y,
            ),
        c"bsize == get_plane_block_size(bsize, xd->plane[0].subsampling_x, xd->plane[0].subsampling_y)",
        c"upstream/aom/av1/encoder/encodetxb.c",
        447,
        c"av1_write_intra_coeffs_mb"
    );
    let max_blocks_wide = max_block_wide(xd, bsize, 0);
    let max_blocks_high = max_block_high(xd, bsize, 0);
    let is_chroma_ref = (*xd).is_chroma_ref;
    let mut planes = [core_impl::IntraMbPlaneInfo {
        tx_size: TX_4X4 as TX_SIZE,
        ss_x: 0,
        ss_y: 0,
    }; 3];
    for (plane, slot) in planes.iter_mut().enumerate().take(num_planes) {
        if plane != 0 && !is_chroma_ref {
            break;
        }
        let pd = &raw const (*xd).plane[plane];
        *slot = core_impl::IntraMbPlaneInfo {
            tx_size: av1_get_tx_size(plane as i32, xd),
            ss_x: (*pd).subsampling_x,
            ss_y: (*pd).subsampling_y,
        };
    }
    core_impl::walk_intra_mb_txbs(
        max_blocks_wide,
        max_blocks_high,
        num_planes,
        is_chroma_ref,
        &planes,
        |blk_row, blk_col, plane, block, tx_size| {
            av1_write_coeffs_txb(cm, x, w, blk_row, blk_col, plane, block, tx_size);
        },
    );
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
    let scan_slice = core::slice::from_raw_parts((*scan_order).scan, eob as usize);
    core_impl::get_txb_entropy_context_iter(
        *qcoeff,
        scan_slice.iter().map(|&pos| *qcoeff.add(pos as usize)),
    )
}

// SAFETY: caller guarantees `arg` points to a valid `tokenize_b_args` with valid
// `cpi` and thread-local `td`, `plane` in `0..3`, `block` valid within plane and
// coefficient buffers, and RTCD pointers `av1_txb_init_levels` and
// `av1_get_nz_map_contexts` initialized.
pub unsafe extern "C-unwind" fn av1_update_and_record_txb_context(
    plane: i32,
    block: i32,
    blk_row: i32,
    blk_col: i32,
    plane_bsize: BLOCK_SIZE,
    tx_size: TX_SIZE,
    arg: *mut core::ffi::c_void,
) {
    let args = arg.cast::<tokenize_b_args>();
    let cpi = (*args).cpi;
    let cm = &raw const (*cpi).common;
    let td = (*args).td;
    let x = &raw mut (*td).mb;
    let xd = &raw mut (*x).e_mbd;
    let p = &raw mut (*x).plane[plane as usize];
    let pd = &raw mut (*xd).plane[plane as usize];
    let eob = i32::from(*(*p).eobs.offset(block as isize));
    let block_offset = block << 4;
    let qcoeff = (*p).qcoeff.offset(block_offset as isize);
    let plane_type = (*pd).plane_type;
    let reduced_tx_set_used = i32::from((*cm).features.reduced_tx_set_used);
    let tx_type = av1_get_tx_type(
        xd,
        plane_type,
        blk_row,
        blk_col,
        tx_size,
        reduced_tx_set_used,
    );
    let scan_order = get_scan(tx_size, tx_type);

    c_assert!(
        u32::from((*args).dry_run) != DRY_RUN_COSTCOEFFS,
        c"args->dry_run != DRY_RUN_COSTCOEFFS",
        c"upstream/aom/av1/encoder/encodetxb.c",
        601,
        c"av1_update_and_record_txb_context"
    );

    let tcoeff = if u32::from((*args).dry_run) == OUTPUT_ENABLED {
        let mbmi = *(*xd).mi;
        let mut txb_ctx = txb_ctx {
            txb_skip_ctx: 0,
            dc_sign_ctx: 0,
        };
        get_txb_ctx(
            plane_bsize,
            tx_size,
            plane,
            (*pd).above_entropy_context.offset(blk_col as isize),
            (*pd).left_entropy_context.offset(blk_row as isize),
            &raw mut txb_ctx,
        );
        let allow_update_cdf = (*args).allow_update_cdf != 0;
        let txsize_ctx = get_txsize_entropy_ctx(tx_size) as usize;
        let ec_ctx = (*xd).tile_ctx;
        if allow_update_cdf {
            crate::aom_dsp::prob::update_cdf_slice(
                &mut (*ec_ctx).txb_skip_cdf[txsize_ctx][txb_ctx.txb_skip_ctx as usize],
                i8::from(eob == 0),
                2,
            );
        }

        let cb_coef_buff = (*x).cb_coef_buff;
        let cb_offset = (*(*x).mbmi_ext_frame).cb_offset[plane_type as usize] as i32;
        let txb_offset = cb_offset / (TX_SIZE_W_MIN * TX_SIZE_H_MIN);
        let eob_slot = (*cb_coef_buff).eobs[plane as usize].offset((txb_offset + block) as isize);
        let ent_slot =
            (*cb_coef_buff).entropy_ctx[plane as usize].offset((txb_offset + block) as isize);
        ent_slot.write(txb_ctx.txb_skip_ctx as u8);
        eob_slot.write(eob as u16);
        if eob == 0 {
            av1_set_entropy_contexts(xd, pd, plane, plane_bsize, tx_size, 0, blk_col, blk_row);
            return;
        }

        let seg_skip = segfeature_active(
            &raw const (*cm).seg,
            (*mbmi).segment_id(),
            SEG_LVL_SKIP as u8,
        ) != 0;
        let seg_eob = if seg_skip {
            0
        } else {
            av1_get_max_eob(tx_size)
        } as usize;
        let tcoeff_dst =
            (*cb_coef_buff).tcoeff[plane as usize].offset((cb_offset + block_offset) as isize);
        if seg_eob > 0 {
            core::ptr::copy_nonoverlapping(qcoeff, tcoeff_dst, seg_eob);
        }

        let width = get_txb_wide(tx_size);
        let height = get_txb_high(tx_size);
        let (w_usize, h_usize) = (width as usize, height as usize);
        let n_coeffs = w_usize * h_usize;
        let stride = h_usize + TX_PAD_HOR as usize;
        let levels_offset = (TX_PAD_TOP * (height + TX_PAD_HOR)) as usize;
        // Only the `stride * (w + TX_PAD_BOTTOM)` region is guaranteed initialized
        // across all RTCD `av1_txb_init_levels` implementations (SSE4.1/AVX2 omit `TX_PAD_END`).
        let levels_len = stride * (w_usize + TX_PAD_BOTTOM as usize);

        let mut levels_buf = MaybeUninit::<[u8; 1312]>::uninit();
        let levels_ptr = levels_buf.as_mut_ptr().cast::<u8>().add(levels_offset);
        av1_txb_init_levels.expect("non-null function pointer")(
            tcoeff_dst, width, height, levels_ptr,
        );

        let is_inter = is_inter_block(mbmi);
        if plane == 0 {
            if is_inter != 0 {
                if (*cpi).oxcf.txfm_cfg.use_inter_dct_only {
                    c_assert!(
                        u32::from(tx_type) == DCT_DCT,
                        c"tx_type == DCT_DCT",
                        c"upstream/aom/av1/encoder/encodetxb.c",
                        522,
                        c"update_tx_type_count"
                    );
                }
            } else if (*cpi).oxcf.txfm_cfg.use_intra_dct_only {
                c_assert!(
                    u32::from(tx_type) == DCT_DCT,
                    c"tx_type == DCT_DCT",
                    c"upstream/aom/av1/encoder/encodetxb.c",
                    526,
                    c"update_tx_type_count"
                );
            } else if (*cpi).oxcf.txfm_cfg.use_intra_default_tx_only {
                let default_type = get_default_tx_type(
                    PLANE_TYPE_Y as PLANE_TYPE,
                    xd,
                    tx_size,
                    (*cpi).use_screen_content_tools,
                );
                c_assert!(
                    tx_type == default_type
                        || (*cpi).sf.rt_sf.use_nonrd_pick_mode != 0
                        || u32::from((*cpi).oxcf.mode) == REALTIME,
                    c"tx_type == default_type || cpi->sf.rt_sf.use_nonrd_pick_mode || cpi->oxcf.mode == REALTIME",
                    c"upstream/aom/av1/encoder/encodetxb.c",
                    538,
                    c"update_tx_type_count"
                );
            }
            core_impl::update_tx_type_cdf(
                plane,
                tx_size,
                tx_type,
                is_inter,
                reduced_tx_set_used,
                (*cm).quant_params.base_qindex,
                (*mbmi).skip_txfm,
                seg_skip,
                (*mbmi).filter_intra_mode_info.use_filter_intra,
                (*mbmi).filter_intra_mode_info.filter_intra_mode,
                (*mbmi).mode,
                &mut *ec_ctx,
                allow_update_cdf,
            );
        }

        let tx_class = tx_type_to_class[tx_type as usize];
        let scan_ptr = (*scan_order).scan;
        (*td).rd_counts.tx_type_used[tx_size as usize][tx_type as usize] += 1;

        let mut coeff_contexts = MaybeUninit::<crate::platform::Aligned16<[i8; 4096]>>::uninit();
        let ctx_ptr = coeff_contexts.as_mut_ptr().cast::<i8>();
        av1_get_nz_map_contexts.expect("non-null function pointer")(
            levels_ptr, scan_ptr, eob, tx_size, tx_class, ctx_ptr,
        );

        let eob_usize = eob as usize;
        let qcoeff_slice = core::slice::from_raw_parts(qcoeff, n_coeffs);
        let scan_slice = core::slice::from_raw_parts(scan_ptr, eob_usize);
        let levels_slice = core::slice::from_raw_parts(levels_ptr, levels_len);
        let abs_sum_add = core_impl::update_txb_coeff_cdfs(
            eob_usize,
            tx_size,
            tx_class,
            plane_type,
            txb_ctx.dc_sign_ctx as usize,
            allow_update_cdf,
            (*cpi).mt_info.pack_bs_mt_enabled,
            qcoeff_slice,
            scan_slice,
            levels_slice,
            |pos| *ctx_ptr.add(pos),
            &mut *ec_ctx,
        );
        if (*cpi).mt_info.pack_bs_mt_enabled {
            (*td).abs_sum_level = (*td).abs_sum_level.wrapping_add(abs_sum_add);
        }
        if *tcoeff_dst != 0 {
            let prev = ent_slot.read();
            ent_slot.write((i32::from(prev) | (txb_ctx.dc_sign_ctx << DC_SIGN_CTX_SHIFT)) as u8);
        }
        tcoeff_dst
    } else {
        qcoeff
    };

    let cul_level = av1_get_txb_entropy_context(tcoeff, scan_order, eob);
    av1_set_entropy_contexts(
        xd,
        pd,
        plane,
        plane_bsize,
        tx_size,
        i32::from(cul_level),
        blk_col,
        blk_row,
    );
}

// SAFETY: caller guarantees `arg` points to a valid `tokenize_b_args` with valid
// `cpi` and thread-local `td`, `plane` in `0..3`, and `block` valid within plane
// and coefficient buffers.
pub unsafe extern "C-unwind" fn av1_record_txb_context(
    plane: i32,
    block: i32,
    blk_row: i32,
    blk_col: i32,
    plane_bsize: BLOCK_SIZE,
    tx_size: TX_SIZE,
    arg: *mut core::ffi::c_void,
) {
    let args = arg.cast::<tokenize_b_args>();
    let cpi = (*args).cpi;
    let cm = &raw const (*cpi).common;
    let td = (*args).td;
    let x = &raw mut (*td).mb;
    let xd = &raw mut (*x).e_mbd;
    let p = &raw mut (*x).plane[plane as usize];
    let pd = &raw mut (*xd).plane[plane as usize];
    let eob = i32::from(*(*p).eobs.offset(block as isize));
    let block_offset = block << 4;
    let qcoeff = (*p).qcoeff.offset(block_offset as isize);
    let plane_type = (*pd).plane_type;
    let tx_type = av1_get_tx_type(
        xd,
        plane_type,
        blk_row,
        blk_col,
        tx_size,
        i32::from((*cm).features.reduced_tx_set_used),
    );
    let scan_order = get_scan(tx_size, tx_type);

    c_assert!(
        u32::from((*args).dry_run) != DRY_RUN_COSTCOEFFS,
        c"args->dry_run != DRY_RUN_COSTCOEFFS",
        c"upstream/aom/av1/encoder/encodetxb.c",
        763,
        c"av1_record_txb_context"
    );

    let tcoeff = if u32::from((*args).dry_run) == OUTPUT_ENABLED {
        let mbmi = *(*xd).mi;
        let mut txb_ctx = txb_ctx {
            txb_skip_ctx: 0,
            dc_sign_ctx: 0,
        };
        get_txb_ctx(
            plane_bsize,
            tx_size,
            plane,
            (*pd).above_entropy_context.offset(blk_col as isize),
            (*pd).left_entropy_context.offset(blk_row as isize),
            &raw mut txb_ctx,
        );
        let cb_coef_buff = (*x).cb_coef_buff;
        let cb_offset = (*(*x).mbmi_ext_frame).cb_offset[plane_type as usize] as i32;
        let txb_offset = cb_offset / (TX_SIZE_W_MIN * TX_SIZE_H_MIN);
        let eob_slot = (*cb_coef_buff).eobs[plane as usize].offset((txb_offset + block) as isize);
        let ent_slot =
            (*cb_coef_buff).entropy_ctx[plane as usize].offset((txb_offset + block) as isize);
        ent_slot.write(txb_ctx.txb_skip_ctx as u8);
        eob_slot.write(eob as u16);
        if eob == 0 {
            av1_set_entropy_contexts(xd, pd, plane, plane_bsize, tx_size, 0, blk_col, blk_row);
            return;
        }
        let seg_skip = segfeature_active(
            &raw const (*cm).seg,
            (*mbmi).segment_id(),
            SEG_LVL_SKIP as u8,
        ) != 0;
        let seg_eob = if seg_skip {
            0
        } else {
            av1_get_max_eob(tx_size)
        } as usize;
        let tcoeff_dst =
            (*cb_coef_buff).tcoeff[plane as usize].offset((cb_offset + block_offset) as isize);
        if seg_eob > 0 {
            core::ptr::copy_nonoverlapping(qcoeff, tcoeff_dst, seg_eob);
        }
        (*td).rd_counts.tx_type_used[tx_size as usize][tx_type as usize] += 1;
        if (*cpi).mt_info.pack_bs_mt_enabled {
            let eob_usize = eob as usize;
            let n_coeffs = (get_txb_wide(tx_size) * get_txb_high(tx_size)) as usize;
            let qcoeff_slice = core::slice::from_raw_parts(qcoeff, n_coeffs);
            let scan_slice = core::slice::from_raw_parts((*scan_order).scan, eob_usize);
            (*td).abs_sum_level = (*td).abs_sum_level.wrapping_add(core_impl::sum_abs_levels(
                qcoeff_slice,
                scan_slice,
                eob_usize,
            ));
        }
        if *tcoeff_dst != 0 {
            let prev = ent_slot.read();
            ent_slot.write((i32::from(prev) | (txb_ctx.dc_sign_ctx << DC_SIGN_CTX_SHIFT)) as u8);
        }
        tcoeff_dst
    } else {
        qcoeff
    };

    let cul_level = av1_get_txb_entropy_context(tcoeff, scan_order, eob);
    av1_set_entropy_contexts(
        xd,
        pd,
        plane,
        plane_bsize,
        tx_size,
        i32::from(cul_level),
        blk_col,
        blk_row,
    );
}

// SAFETY: caller guarantees `cpi` and thread-local `td` point to valid encoder state
// for the current intra macroblock of size `bsize`.
pub unsafe extern "C-unwind" fn av1_update_intra_mb_txb_context(
    cpi: *const AV1_COMP,
    td: *mut ThreadData,
    dry_run: RUN_TYPE,
    bsize: BLOCK_SIZE,
    allow_update_cdf: u8,
) {
    let cm = &raw const (*cpi).common;
    let num_planes = av1_num_planes(cm);
    let x = &raw mut (*td).mb;
    let xd = &raw mut (*x).e_mbd;
    let mbmi = *(*xd).mi;
    let mut arg = tokenize_b_args {
        cpi,
        td,
        this_rate: 0,
        allow_update_cdf,
        dry_run,
    };
    if (*mbmi).skip_txfm != 0 {
        av1_reset_entropy_context(xd, bsize, num_planes);
        return;
    }
    let visit: foreach_transformed_block_visitor = if allow_update_cdf != 0 {
        Some(av1_update_and_record_txb_context)
    } else {
        Some(av1_record_txb_context)
    };
    for plane in 0..num_planes {
        if plane != 0 && !(*xd).is_chroma_ref {
            break;
        }
        let pd = &raw const (*xd).plane[plane as usize];
        let plane_bsize = get_plane_block_size(bsize, (*pd).subsampling_x, (*pd).subsampling_y);
        av1_foreach_transformed_block_in_plane(
            xd,
            plane_bsize,
            plane,
            visit,
            (&raw mut arg).cast::<core::ffi::c_void>(),
        );
    }
}

// SAFETY: caller guarantees `cpi` points to a valid `AV1_COMP` with initialized
// `coeff_buffer_base` covering superblock `(mi_row, mi_col)`.
pub unsafe extern "C-unwind" fn av1_get_cb_coeff_buffer(
    cpi: *const AV1_COMP,
    mi_row: i32,
    mi_col: i32,
) -> *mut CB_COEFF_BUFFER {
    let cm = &raw const (*cpi).common;
    let mib_size_log2 = (*(*cm).seq_params).mib_size_log2;
    let mut mi_cols = (*cm).mi_params.mi_cols;
    if (*cpi).oxcf.frm_dim_cfg.forced_max_frame_width != 0 {
        mi_cols = size_in_mi((*cpi).oxcf.frm_dim_cfg.forced_max_frame_width);
    }
    let offset = core_impl::cb_coeff_buffer_offset(mi_row, mi_col, mi_cols, mib_size_log2);
    (*cpi).coeff_buffer_base.offset(offset)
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
        // SAFETY: `av1_nz_map_ctx_offset[TX_4X4]` points to a static 16-entry 4x4 table.
        let nz_offset =
            unsafe { core::slice::from_raw_parts(av1_nz_map_ctx_offset[TX_4X4 as usize], 16) };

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
