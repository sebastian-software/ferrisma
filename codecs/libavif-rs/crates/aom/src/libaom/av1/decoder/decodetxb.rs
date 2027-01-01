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

// Ported from upstream/aom/av1/decoder/decodetxb.c.
// Transform-block coefficient decoding runs in safe Rust inside `mod core`;
// only the `av1_read_coeffs_txb` entry shim crosses `unsafe`.

use crate::aom::aom_codec::aom_internal_error;
use crate::aom_dsp::bitreader::reader_parts;
use crate::av1::common::blockd::{av1_get_tx_type, av1_set_entropy_contexts, mbmi_is_inter};
use crate::av1::common::common_data::{tx_size_high_unit, tx_size_wide_unit};
use crate::av1::common::quant_common::av1_get_iqmatrix;
use crate::av1::decoder::decodemv::av1_read_tx_type;
use crate::av1::decoder::types::*;
use crate::types::*;

pub type br_cdf_arr = *mut [aom_cdf_prob; 5];
pub type base_cdf_arr = *mut [aom_cdf_prob; 5];

#[forbid(unsafe_code)]
mod core {
    use crate::aom_dsp::aom_dsp_common::clamp;
    use crate::aom_dsp::bitreader::{read_bit, read_cdf};
    use crate::aom_dsp::prob::update_cdf_slice;
    use crate::av1::common::blockd::{get_plane_block_size, get_plane_type};
    use crate::av1::common::common_data::{
        tx_size_high_unit, tx_size_wide_unit, txsize_log2_minus4,
    };
    use crate::av1::common::entropy::get_txsize_entropy_ctx;
    use crate::av1::common::idct::av1_get_tx_scale;
    use crate::av1::common::scan::get_scan_slices;
    use crate::av1::common::txb_common::{
        av1_eob_group_start, av1_eob_offset_bits, av1_nz_map_ctx_offset, clip_max3,
        compute_txb_ctx, get_br_ctx_eob, get_lower_levels_ctx_eob, get_padded_idx, get_txb_bhl,
        get_txb_high, get_txb_wide, nz_map_ctx_offset_1d, tx_type_to_class,
    };
    use crate::av1::encoder::txb_rdopt_utils::core_impl::get_dqv_at;
    use crate::platform::c_assert;
    use crate::types::*;

    #[inline]
    fn read_symbol(
        ec: &mut OdEcDecCore,
        buf: &[u8],
        allow_update_cdf: bool,
        cdf: &mut [aom_cdf_prob],
        nsymbs: usize,
    ) -> i32 {
        let ret = read_cdf(ec, buf, &cdf[..nsymbs]);
        if allow_update_cdf {
            update_cdf_slice(&mut cdf[..=nsymbs], ret as i8, nsymbs);
        }
        ret
    }

    #[inline]
    pub(super) fn read_txb_skip(
        ec: &mut OdEcDecCore,
        buf: &[u8],
        allow_update_cdf: bool,
        ec_ctx: &mut FRAME_CONTEXT,
        txs_ctx: TX_SIZE,
        txb_skip_ctx: i32,
    ) -> bool {
        let cdf = &mut ec_ctx.txb_skip_cdf[txs_ctx as usize][txb_skip_ctx as usize];
        read_symbol(ec, buf, allow_update_cdf, cdf, 2) != 0
    }

    #[inline]
    pub(super) fn rec_eob_pos(eob_token: i32, extra: i32) -> i32 {
        let mut eob = av1_eob_group_start[eob_token as usize] as i32;
        if eob > 2 {
            eob += extra;
        }
        eob
    }

    #[inline]
    pub(super) fn read_golomb(ec: &mut OdEcDecCore, buf: &[u8]) -> Result<i32, &'static [u8]> {
        let mut x: i32 = 1;
        let mut length: i32 = 0;
        let mut bit: i32 = 0;
        while bit == 0 {
            bit = read_bit(ec, buf);
            length += 1;
            if length > 20 {
                return Err(b"Invalid length in read_golomb\0");
            }
        }
        for _ in 0..(length - 1) {
            x <<= 1;
            x += read_bit(ec, buf);
        }
        Ok(x - 1)
    }

    #[inline]
    fn get_br_ctx_2d_safe(levels: &[u8], origin: usize, c: i32, bhl: i32) -> usize {
        c_assert!(
            c > 0,
            c"c > 0",
            c"upstream/aom/av1/common/txb_common.h",
            76,
            c"get_br_ctx_2d"
        );
        let col = c >> bhl;
        let row = c - (col << bhl);
        let stride = (1 << bhl) + TX_PAD_HOR;
        let pos = origin + (col * stride + row) as usize;
        let s = stride as usize;
        const BR_CAP: i32 = 4 * (4 - 1) + 2 + 1;
        let mut mag = (levels[pos + 1] as i32).min(BR_CAP)
            + (levels[pos + s] as i32).min(BR_CAP)
            + (levels[pos + 1 + s] as i32).min(BR_CAP);
        mag = ((mag + 1) >> 1).min(6);
        if (row | col) < 2 {
            (mag + 7) as usize
        } else {
            (mag + 14) as usize
        }
    }

    #[inline]
    fn get_br_ctx_safe(
        levels: &[u8],
        origin: usize,
        c: i32,
        bhl: i32,
        tx_class: TX_CLASS,
    ) -> usize {
        let col = c >> bhl;
        let row = c - (col << bhl);
        let stride = ((1 << bhl) + TX_PAD_HOR) as usize;
        let pos = origin + (col as usize) * stride + (row as usize);
        let mut mag = levels[pos + 1] as i32 + levels[pos + stride] as i32;
        match tx_class as i32 {
            0 => {
                mag += levels[pos + stride + 1] as i32;
                mag = ((mag + 1) >> 1).min(6);
                if c == 0 {
                    return mag as usize;
                }
                if row < 2 && col < 2 {
                    return (mag + 7) as usize;
                }
            }
            1 => {
                mag += levels[pos + (stride << 1)] as i32;
                mag = ((mag + 1) >> 1).min(6);
                if c == 0 {
                    return mag as usize;
                }
                if col == 0 {
                    return (mag + 7) as usize;
                }
            }
            2 => {
                mag += levels[pos + 2] as i32;
                mag = ((mag + 1) >> 1).min(6);
                if c == 0 {
                    return mag as usize;
                }
                if row == 0 {
                    return (mag + 7) as usize;
                }
            }
            _ => {}
        }
        (mag + 14) as usize
    }

    #[inline]
    fn get_lower_levels_ctx_2d_safe(
        levels: &[u8],
        origin: usize,
        coeff_idx: i32,
        bhl: i32,
        nz_map_ctx_offset: &[i8],
    ) -> usize {
        c_assert!(
            coeff_idx > 0,
            c"coeff_idx > 0",
            c"upstream/aom/av1/common/txb_common.h",
            238,
            c"get_lower_levels_ctx_2d"
        );
        let base = origin + get_padded_idx(coeff_idx, bhl) as usize;
        let s1 = ((1 << bhl) + 4) as usize;
        let s2 = ((2 << bhl) + (2 << 2)) as usize;
        let mag = (levels[base + s1] as i32).min(3)
            + (levels[base + 1] as i32).min(3)
            + (levels[base + s1 + 1] as i32).min(3)
            + (levels[base + s2] as i32).min(3)
            + (levels[base + 2] as i32).min(3);
        let ctx = ((mag + 1) >> 1).min(4);
        (ctx + nz_map_ctx_offset[coeff_idx as usize] as i32) as usize
    }

    #[inline]
    fn get_lower_levels_ctx_safe(
        levels: &[u8],
        origin: usize,
        coeff_idx: i32,
        bhl: i32,
        tx_class: TX_CLASS,
        nz_map_ctx_offset: &[i8],
    ) -> usize {
        let base = origin + get_padded_idx(coeff_idx, bhl) as usize;
        let s1 = ((1 << bhl) + TX_PAD_HOR) as usize;
        let mut mag = clip_max3[levels[base + s1] as usize] as i32
            + clip_max3[levels[base + 1] as usize] as i32;
        if tx_class as i32 == TX_CLASS_2D as i32 {
            mag += clip_max3[levels[base + s1 + 1] as usize] as i32
                + clip_max3[levels[base + ((2 << bhl) + (2 << TX_PAD_HOR_LOG2)) as usize] as usize]
                    as i32
                + clip_max3[levels[base + 2] as usize] as i32;
        } else if tx_class as i32 == TX_CLASS_VERT as i32 {
            mag += clip_max3[levels[base + 2] as usize] as i32
                + clip_max3[levels[base + 3] as usize] as i32
                + clip_max3[levels[base + 4] as usize] as i32;
        } else {
            mag += clip_max3[levels[base + ((2 << bhl) + (2 << TX_PAD_HOR_LOG2)) as usize] as usize]
                as i32
                + clip_max3[levels[base + ((3 << bhl) + (3 << TX_PAD_HOR_LOG2)) as usize] as usize]
                    as i32
                + clip_max3[levels[base + ((4 << bhl) + (4 << TX_PAD_HOR_LOG2)) as usize] as usize]
                    as i32;
        }
        if (tx_class as i32 | coeff_idx) == 0 {
            return 0;
        }
        let ctx = ((mag + 1) >> 1).min(4);
        match tx_class as i32 {
            0 => (ctx + nz_map_ctx_offset[coeff_idx as usize] as i32) as usize,
            1 => {
                let col = (coeff_idx >> bhl) as usize;
                (ctx + nz_map_ctx_offset_1d[col]) as usize
            }
            2 => {
                let col = coeff_idx >> bhl;
                let row = (coeff_idx - (col << bhl)) as usize;
                (ctx + nz_map_ctx_offset_1d[row]) as usize
            }
            _ => 0,
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn read_coeffs_reverse_2d(
        ec: &mut OdEcDecCore,
        buf: &[u8],
        allow_update_cdf: bool,
        start_si: i32,
        end_si: i32,
        scan: &[i16],
        nz_map_ctx_offset: &[i8],
        bhl: i32,
        levels: &mut [u8],
        origin: usize,
        base_cdf: &mut [[aom_cdf_prob; 5]],
        br_cdf: &mut [[aom_cdf_prob; 5]],
    ) {
        let mut c = end_si;
        while c >= start_si {
            let pos = scan[c as usize] as i32;
            let coeff_ctx =
                get_lower_levels_ctx_2d_safe(levels, origin, pos, bhl, nz_map_ctx_offset);
            let mut level = read_symbol(ec, buf, allow_update_cdf, &mut base_cdf[coeff_ctx], 4);
            if level > NUM_BASE_LEVELS {
                let br_ctx = get_br_ctx_2d_safe(levels, origin, pos, bhl);
                let cdf = &mut br_cdf[br_ctx];
                let mut idx = 0;
                while idx < COEFF_BASE_RANGE {
                    let k = read_symbol(ec, buf, allow_update_cdf, cdf, 4);
                    level += k;
                    if k < BR_CDF_SIZE - 1 {
                        break;
                    }
                    idx += BR_CDF_SIZE - 1;
                }
            }
            levels[origin + get_padded_idx(pos, bhl) as usize] = level as u8;
            c -= 1;
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn read_coeffs_reverse(
        ec: &mut OdEcDecCore,
        buf: &[u8],
        allow_update_cdf: bool,
        tx_class: TX_CLASS,
        start_si: i32,
        end_si: i32,
        scan: &[i16],
        nz_map_ctx_offset: &[i8],
        bhl: i32,
        levels: &mut [u8],
        origin: usize,
        base_cdf: &mut [[aom_cdf_prob; 5]],
        br_cdf: &mut [[aom_cdf_prob; 5]],
    ) {
        let mut c = end_si;
        while c >= start_si {
            let pos = scan[c as usize] as i32;
            let coeff_ctx =
                get_lower_levels_ctx_safe(levels, origin, pos, bhl, tx_class, nz_map_ctx_offset);
            let mut level = read_symbol(ec, buf, allow_update_cdf, &mut base_cdf[coeff_ctx], 4);
            if level > NUM_BASE_LEVELS {
                let br_ctx = get_br_ctx_safe(levels, origin, pos, bhl, tx_class);
                let cdf = &mut br_cdf[br_ctx];
                let mut idx = 0;
                while idx < COEFF_BASE_RANGE {
                    let k = read_symbol(ec, buf, allow_update_cdf, cdf, 4);
                    level += k;
                    if k < BR_CDF_SIZE - 1 {
                        break;
                    }
                    idx += BR_CDF_SIZE - 1;
                }
            }
            levels[origin + get_padded_idx(pos, bhl) as usize] = level as u8;
            c -= 1;
        }
    }

    pub(super) struct DecodedTxb {
        pub(super) eob: u16,
        pub(super) max_scan_line: u16,
        pub(super) cul_level: u8,
    }

    #[allow(clippy::too_many_arguments)]
    fn decode_txb_multi_eob(
        ec: &mut OdEcDecCore,
        buf: &[u8],
        allow_update_cdf: bool,
        ec_ctx: &mut FRAME_CONTEXT,
        txs_ctx: TX_SIZE,
        plane_type: PLANE_TYPE,
        tx_class: TX_CLASS,
        eob: i32,
        pos_eob: i32,
        eob_level: i32,
        bhl: i32,
        origin: usize,
        dc_sign_ctx: i32,
        shift: i32,
        min_value: tran_low_t,
        max_value: tran_low_t,
        dequant: &[i16; 2],
        iqmatrix: Option<&[qm_val_t]>,
        scan: &[i16],
        nz_map_ctx_offset: &[i8],
        levels_buf: &mut [u8],
        mut emit_coeff: impl FnMut(u16, tran_low_t),
    ) -> Result<DecodedTxb, &'static [u8]> {
        let pt = plane_type as usize;
        let br_txs_ctx = (txs_ctx as i32).min(TX_32X32 as i32) as usize;
        levels_buf[origin + get_padded_idx(pos_eob, bhl) as usize] = eob_level as u8;

        let base_cdf = &mut ec_ctx.coeff_base_cdf[txs_ctx as usize][pt];
        let br_cdf = &mut ec_ctx.coeff_br_cdf[br_txs_ctx][pt];
        if tx_class as i32 == TX_CLASS_2D as i32 {
            read_coeffs_reverse_2d(
                ec,
                buf,
                allow_update_cdf,
                1,
                eob - 2,
                scan,
                nz_map_ctx_offset,
                bhl,
                levels_buf,
                origin,
                base_cdf,
                br_cdf,
            );
            read_coeffs_reverse(
                ec,
                buf,
                allow_update_cdf,
                tx_class,
                0,
                0,
                scan,
                nz_map_ctx_offset,
                bhl,
                levels_buf,
                origin,
                base_cdf,
                br_cdf,
            );
        } else {
            read_coeffs_reverse(
                ec,
                buf,
                allow_update_cdf,
                tx_class,
                0,
                eob - 2,
                scan,
                nz_map_ctx_offset,
                bhl,
                levels_buf,
                origin,
                base_cdf,
                br_cdf,
            );
        }

        let mut cul_level: i32 = 0;
        let mut dc_val: i32 = 0;
        let mut max_scan_line: i32 = 0;
        for c in 0..eob {
            let pos = scan[c as usize] as i32;
            let mut coeff_level = levels_buf[origin + get_padded_idx(pos, bhl) as usize] as i32;
            if coeff_level != 0 {
                if pos > max_scan_line {
                    max_scan_line = pos;
                }
                let sign = if c == 0 {
                    read_symbol(
                        ec,
                        buf,
                        allow_update_cdf,
                        &mut ec_ctx.dc_sign_cdf[pt][dc_sign_ctx as usize],
                        2,
                    ) != 0
                } else {
                    read_bit(ec, buf) != 0
                };
                if coeff_level >= MAX_BASE_BR_RANGE {
                    coeff_level += read_golomb(ec, buf)?;
                }
                if c == 0 {
                    dc_val = if sign { -coeff_level } else { coeff_level };
                }
                coeff_level &= 0xfffff;
                cul_level += coeff_level;
                let dqv = get_dqv_at(dequant, pos as usize, iqmatrix);
                let mut dq_coeff = ((coeff_level as i64 * dqv as i64) & 0xffffff_i64) as tran_low_t;
                dq_coeff >>= shift;
                if sign {
                    dq_coeff = -dq_coeff;
                }
                emit_coeff(pos as u16, clamp(dq_coeff, min_value, max_value));
            }
        }

        cul_level = cul_level.min((1 << 3) - 1);
        if dc_val < 0 {
            cul_level |= 1 << COEFF_CONTEXT_BITS;
        } else if dc_val > 0 {
            cul_level += 2 << COEFF_CONTEXT_BITS;
        }

        Ok(DecodedTxb {
            eob: eob as u16,
            max_scan_line: max_scan_line as u16,
            cul_level: cul_level as u8,
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn decode_txb_coeffs(
        ec: &mut OdEcDecCore,
        buf: &[u8],
        allow_update_cdf: bool,
        ec_ctx: &mut FRAME_CONTEXT,
        tx_size: TX_SIZE,
        txs_ctx: TX_SIZE,
        plane_type: PLANE_TYPE,
        tx_class: TX_CLASS,
        bd: i32,
        dc_sign_ctx: i32,
        dequant: &[i16; 2],
        iqmatrix: Option<&[qm_val_t]>,
        scan: &[i16],
        nz_map_ctx_offset: &[i8],
        mut emit_coeff: impl FnMut(u16, tran_low_t),
    ) -> Result<DecodedTxb, &'static [u8]> {
        let max_value = (1 << (7 + bd)) - 1;
        let min_value = -(1 << (7 + bd));
        let shift = av1_get_tx_scale(tx_size);
        let bhl = get_txb_bhl(tx_size);
        let width = get_txb_wide(tx_size);
        let height = get_txb_high(tx_size);
        let origin = (TX_PAD_TOP * (height + TX_PAD_HOR)) as usize;

        let eob_multi_size = txsize_log2_minus4[tx_size as usize] as i32;
        let eob_multi_ctx = usize::from(tx_class as i32 != TX_CLASS_2D as i32);
        let pt = plane_type as usize;
        let eob_pt = match eob_multi_size {
            0 => {
                read_symbol(
                    ec,
                    buf,
                    allow_update_cdf,
                    &mut ec_ctx.eob_flag_cdf16[pt][eob_multi_ctx],
                    5,
                ) + 1
            }
            1 => {
                read_symbol(
                    ec,
                    buf,
                    allow_update_cdf,
                    &mut ec_ctx.eob_flag_cdf32[pt][eob_multi_ctx],
                    6,
                ) + 1
            }
            2 => {
                read_symbol(
                    ec,
                    buf,
                    allow_update_cdf,
                    &mut ec_ctx.eob_flag_cdf64[pt][eob_multi_ctx],
                    7,
                ) + 1
            }
            3 => {
                read_symbol(
                    ec,
                    buf,
                    allow_update_cdf,
                    &mut ec_ctx.eob_flag_cdf128[pt][eob_multi_ctx],
                    8,
                ) + 1
            }
            4 => {
                read_symbol(
                    ec,
                    buf,
                    allow_update_cdf,
                    &mut ec_ctx.eob_flag_cdf256[pt][eob_multi_ctx],
                    9,
                ) + 1
            }
            5 => {
                read_symbol(
                    ec,
                    buf,
                    allow_update_cdf,
                    &mut ec_ctx.eob_flag_cdf512[pt][eob_multi_ctx],
                    10,
                ) + 1
            }
            _ => {
                read_symbol(
                    ec,
                    buf,
                    allow_update_cdf,
                    &mut ec_ctx.eob_flag_cdf1024[pt][eob_multi_ctx],
                    11,
                ) + 1
            }
        };

        let mut eob_extra = 0i32;
        let eob_offset_bits = av1_eob_offset_bits[eob_pt as usize] as i32;
        if eob_offset_bits > 0 {
            let eob_ctx = (eob_pt - 3) as usize;
            let bit = read_symbol(
                ec,
                buf,
                allow_update_cdf,
                &mut ec_ctx.eob_extra_cdf[txs_ctx as usize][pt][eob_ctx],
                2,
            );
            if bit != 0 {
                eob_extra += 1 << (eob_offset_bits - 1);
            }
            for i in 1..eob_offset_bits {
                if read_bit(ec, buf) != 0 {
                    eob_extra += 1 << (eob_offset_bits - 1 - i);
                }
            }
        }

        let eob = rec_eob_pos(eob_pt, eob_extra);
        let br_txs_ctx = (txs_ctx as i32).min(TX_32X32 as i32) as usize;

        let c_eob = eob - 1;
        let pos_eob = scan[c_eob as usize] as i32;
        let coeff_ctx = get_lower_levels_ctx_eob(bhl, width, c_eob) as usize;
        let mut level = read_symbol(
            ec,
            buf,
            allow_update_cdf,
            &mut ec_ctx.coeff_base_eob_cdf[txs_ctx as usize][pt][coeff_ctx],
            3,
        ) + 1;
        if level > NUM_BASE_LEVELS {
            let br_ctx = get_br_ctx_eob(pos_eob, bhl, tx_class) as usize;
            let cdf = &mut ec_ctx.coeff_br_cdf[br_txs_ctx][pt][br_ctx];
            let mut idx = 0;
            while idx < COEFF_BASE_RANGE {
                let k = read_symbol(ec, buf, allow_update_cdf, cdf, 4);
                level += k;
                if k < BR_CDF_SIZE - 1 {
                    break;
                }
                idx += BR_CDF_SIZE - 1;
            }
        }

        if eob == 1 {
            // Single DC coefficient: no level map zeroing needed (matches upstream C).
            let sign = read_symbol(
                ec,
                buf,
                allow_update_cdf,
                &mut ec_ctx.dc_sign_cdf[pt][dc_sign_ctx as usize],
                2,
            ) != 0;
            let mut coeff_level = level;
            if coeff_level >= MAX_BASE_BR_RANGE {
                coeff_level += read_golomb(ec, buf)?;
            }
            let dc_val = if sign { -coeff_level } else { coeff_level };
            coeff_level &= 0xfffff;
            let dqv = get_dqv_at(dequant, pos_eob as usize, iqmatrix);
            let mut dq_coeff = ((coeff_level as i64 * dqv as i64) & 0xffffff_i64) as tran_low_t;
            dq_coeff >>= shift;
            if sign {
                dq_coeff = -dq_coeff;
            }
            emit_coeff(pos_eob as u16, clamp(dq_coeff, min_value, max_value));
            let mut cul_level = coeff_level.min((1 << 3) - 1);
            if dc_val < 0 {
                cul_level |= 1 << COEFF_CONTEXT_BITS;
            } else if dc_val > 0 {
                cul_level += 2 << COEFF_CONTEXT_BITS;
            }
            return Ok(DecodedTxb {
                eob: 1,
                max_scan_line: pos_eob.max(0) as u16,
                cul_level: cul_level as u8,
            });
        }

        // Size the zeroed levels buffer to the active block extent (matching C's memset).
        let active_len = ((height + TX_PAD_HOR) * (width + TX_PAD_VER) + TX_PAD_END) as usize;
        match active_len {
            0..=80 => {
                let mut levels_buf = [0u8; 80];
                decode_txb_multi_eob(
                    ec,
                    buf,
                    allow_update_cdf,
                    ec_ctx,
                    txs_ctx,
                    plane_type,
                    tx_class,
                    eob,
                    pos_eob,
                    level,
                    bhl,
                    origin,
                    dc_sign_ctx,
                    shift,
                    min_value,
                    max_value,
                    dequant,
                    iqmatrix,
                    scan,
                    nz_map_ctx_offset,
                    &mut levels_buf[..active_len],
                    emit_coeff,
                )
            }
            81..=160 => {
                let mut levels_buf = [0u8; 160];
                decode_txb_multi_eob(
                    ec,
                    buf,
                    allow_update_cdf,
                    ec_ctx,
                    txs_ctx,
                    plane_type,
                    tx_class,
                    eob,
                    pos_eob,
                    level,
                    bhl,
                    origin,
                    dc_sign_ctx,
                    shift,
                    min_value,
                    max_value,
                    dequant,
                    iqmatrix,
                    scan,
                    nz_map_ctx_offset,
                    &mut levels_buf[..active_len],
                    emit_coeff,
                )
            }
            161..=416 => {
                let mut levels_buf = [0u8; 416];
                decode_txb_multi_eob(
                    ec,
                    buf,
                    allow_update_cdf,
                    ec_ctx,
                    txs_ctx,
                    plane_type,
                    tx_class,
                    eob,
                    pos_eob,
                    level,
                    bhl,
                    origin,
                    dc_sign_ctx,
                    shift,
                    min_value,
                    max_value,
                    dequant,
                    iqmatrix,
                    scan,
                    nz_map_ctx_offset,
                    &mut levels_buf[..active_len],
                    emit_coeff,
                )
            }
            _ => {
                let mut levels_buf = [0u8; 1312];
                decode_txb_multi_eob(
                    ec,
                    buf,
                    allow_update_cdf,
                    ec_ctx,
                    txs_ctx,
                    plane_type,
                    tx_class,
                    eob,
                    pos_eob,
                    level,
                    bhl,
                    origin,
                    dc_sign_ctx,
                    shift,
                    min_value,
                    max_value,
                    dequant,
                    iqmatrix,
                    scan,
                    nz_map_ctx_offset,
                    &mut levels_buf[..active_len],
                    emit_coeff,
                )
            }
        }
    }

    /// Returns `(txw, txh, tx_unit)` when an inter luma transform spans 64 samples
    /// on either axis and must propagate `tx_type` across 16x16 units.
    #[inline]
    pub(super) fn large_inter_tx_type_propagation(tx_size: TX_SIZE) -> Option<(i32, i32, i32)> {
        let txw = tx_size_wide_unit[tx_size as usize];
        let txh = tx_size_high_unit[tx_size as usize];
        if txw == tx_size_wide_unit[TX_64X64 as usize]
            || txh == tx_size_high_unit[TX_64X64 as usize]
        {
            Some((txw, txh, tx_size_wide_unit[TX_16X16 as usize]))
        } else {
            None
        }
    }

    pub(super) struct TxbPrep {
        pub(super) plane_bsize: BLOCK_SIZE,
        pub(super) txs_ctx: TX_SIZE,
        pub(super) plane_type: PLANE_TYPE,
        pub(super) txb_len: usize,
    }

    #[inline]
    pub(super) fn prepare_txb(
        mbmi: &MB_MODE_INFO,
        pd: &macroblockd_plane,
        plane: i32,
        tx_size: TX_SIZE,
        error_setjmp: i32,
        eob_data: &mut eob_info,
    ) -> TxbPrep {
        c_assert!(
            (mbmi.bsize as i32) < BLOCK_SIZES_ALL as i32,
            c"bsize < BLOCK_SIZES_ALL",
            c"upstream/aom/av1/decoder/decodetxb.c",
            336,
            c"av1_read_coeffs_txb"
        );
        c_assert!(
            error_setjmp != 0,
            c"dcb->xd.error_info->setjmp",
            c"upstream/aom/av1/decoder/decodetxb.c",
            344,
            c"av1_read_coeffs_txb"
        );
        eob_data.max_scan_line = 0;
        eob_data.eob = 0;
        TxbPrep {
            plane_bsize: get_plane_block_size(mbmi.bsize, pd.subsampling_x, pd.subsampling_y),
            txs_ctx: get_txsize_entropy_ctx(tx_size),
            plane_type: get_plane_type(plane),
            txb_len: (get_txb_wide(tx_size) * get_txb_high(tx_size)) as usize,
        }
    }

    pub(super) fn decode_txb_into_uninit(
        (ec, buf, allow_update_cdf): (&mut OdEcDecCore, &[u8], bool),
        ec_ctx: &mut FRAME_CONTEXT,
        (tx_size, prep, tx_type, bd, dc_sign_ctx): (TX_SIZE, &TxbPrep, TX_TYPE, i32, i32),
        (dequant, iqmatrix, scan): (&[i16; 2], Option<&[qm_val_t]>, &[i16]),
        eob_data: &mut eob_info,
        tcoeffs: &mut [::core::mem::MaybeUninit<tran_low_t>],
    ) -> Result<u8, &'static [u8]> {
        let tx_class = tx_type_to_class[tx_type as usize];
        let nz_offset = &av1_nz_map_ctx_offset[tx_size as usize][..prep.txb_len];
        let res = decode_txb_coeffs(
            ec,
            buf,
            allow_update_cdf,
            ec_ctx,
            tx_size,
            prep.txs_ctx,
            prep.plane_type,
            tx_class,
            bd,
            dc_sign_ctx,
            dequant,
            iqmatrix,
            scan,
            nz_offset,
            |pos, val| {
                tcoeffs[pos as usize].write(val);
            },
        )?;
        eob_data.eob = res.eob;
        eob_data.max_scan_line = res.max_scan_line;
        Ok(res.cul_level)
    }

    #[inline]
    pub(super) const fn zero_txb_ctx() -> txb_ctx {
        txb_ctx {
            txb_skip_ctx: 0,
            dc_sign_ctx: 0,
        }
    }

    pub(super) fn propagate_inter_tx_type_row(
        row_from_col: &mut [::core::mem::MaybeUninit<u8>],
        txw: i32,
        tx_unit: i32,
        tx_type: TX_TYPE,
    ) {
        let mut idx = 0;
        while idx < txw {
            row_from_col[idx as usize].write(tx_type as u8);
            idx += tx_unit;
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn prepare_and_read_skip(
        mbmi: &MB_MODE_INFO,
        pd: &macroblockd_plane,
        pl: i32,
        ts: TX_SIZE,
        setjmp: i32,
        eob: &mut eob_info,
        ac: &[ENTROPY_CONTEXT],
        lc: &[ENTROPY_CONTEXT],
        (ec, buf, upd): (&mut OdEcDecCore, &[u8], bool),
        ec_ctx: &mut FRAME_CONTEXT,
    ) -> (TxbPrep, i32, bool) {
        let pr = prepare_txb(mbmi, pd, pl, ts, setjmp, eob);
        let cx = compute_txb_ctx(pr.plane_bsize, ts, pl, ac, lc);
        let skip = read_txb_skip(ec, buf, upd, ec_ctx, pr.txs_ctx, cx.txb_skip_ctx);
        (pr, cx.dc_sign_ctx, skip)
    }

    pub(super) fn decode_txb_with_scan(
        rd: (&mut OdEcDecCore, &[u8], bool),
        ec_ctx: &mut FRAME_CONTEXT,
        meta: (TX_SIZE, &TxbPrep, TX_TYPE, i32, i32),
        dq: &[i16; 2],
        iq: Option<&[qm_val_t]>,
        eob: &mut eob_info,
        tc: &mut [::core::mem::MaybeUninit<tran_low_t>],
    ) -> Result<u8, &'static [u8]> {
        let sc = &get_scan_slices(meta.0, meta.2).scan[..meta.1.txb_len];
        decode_txb_into_uninit(rd, ec_ctx, meta, (dq, iq, sc), eob, tc)
    }

    pub(super) fn inter_tx_prop_dims(
        is_inter: bool,
        pl: i32,
        ts: TX_SIZE,
    ) -> Option<(i32, i32, i32)> {
        if is_inter && pl == 0 {
            large_inter_tx_type_propagation(ts)
        } else {
            None
        }
    }
}

use ::core::slice::{from_raw_parts as mk_sl, from_raw_parts_mut as mk_slm};
use {
    aom_internal_error as f_err, av1_get_iqmatrix as f_iqm, av1_get_tx_type as f_tt,
    av1_read_tx_type as f_rtt, av1_set_entropy_contexts as f_sec,
};

// SAFETY: caller guarantees `cm`, `dcb`, and `r` point to valid initialized
// decoder state for the current block, `plane` is in `0..3`, `(*dcb).xd.mi[0]`
// and `(*dcb).xd.tile_ctx` are valid, `(*dcb).xd.error_info` has an active
// `setjmp` target, and `dqcoeff_block`, `eob_data`, and `tx_type_map` have room
// for the current transform block at `(row, col)`.
pub unsafe extern "C-unwind" fn av1_read_coeffs_txb(
    cm: *const AV1_COMMON,
    dcb: *mut DecoderCodingBlock,
    r: *mut aom_reader,
    pl: i32,
    row: i32,
    col: i32,
    ts: TX_SIZE,
) {
    let (xd, p) = (&raw mut (*dcb).xd, pl as usize);
    let (m, pd) = (*(*xd).mi, &raw mut (*xd).plane[p]);
    let eob = &mut *(*dcb).eob_data[p].offset((*dcb).txb_offset[p] as isize);
    let ac = mk_sl(
        (*pd).above_entropy_context.offset(col as isize),
        tx_size_wide_unit[ts as usize] as usize,
    );
    let lc = mk_sl(
        (*pd).left_entropy_context.offset(row as isize),
        tx_size_high_unit[ts as usize] as usize,
    );
    let (upd, (ec, buf)) = ((*r).allow_update_cdf != 0, reader_parts(r));
    let (pr, dc_ctx, skip) = core::prepare_and_read_skip(
        &*m,
        &*pd,
        pl,
        ts,
        (*(*xd).error_info).setjmp,
        eob,
        ac,
        lc,
        (ec, buf, upd),
        &mut *(*xd).tile_ctx,
    );
    let (red, st) = (
        *(&raw const (*cm).features.reduced_tx_set_used) as i32,
        (*xd).tx_type_map_stride,
    );
    let ttm = (*xd).tx_type_map.offset((row * st + col) as isize);
    let cul = if skip {
        if pl == 0 {
            ttm.write(DCT_DCT as u8);
        }
        0
    } else {
        if pl == AOM_PLANE_Y {
            f_rtt(cm, xd, row, col, ts, r);
        }
        let tt = f_tt(xd, pr.plane_type, row, col, ts, red);
        let qp = f_iqm(&raw const (*cm).quant_params, xd, pl, ts, tt);
        let iq = (!qp.is_null()).then(|| mk_sl(qp, pr.txb_len));
        let tc = mk_slm(
            (*dcb).dqcoeff_block[p]
                .offset((*dcb).cb_offset[p] as isize)
                .cast(),
            pr.txb_len,
        );
        let ((ec, buf), dq) = (
            reader_parts(r),
            &(*pd).seg_dequant_QTX[(*m).segment_id() as usize],
        );
        match core::decode_txb_with_scan(
            (ec, buf, upd),
            &mut *(*xd).tile_ctx,
            (ts, &pr, tt, (*xd).bd, dc_ctx),
            dq,
            iq,
            eob,
            tc,
        ) {
            Ok(v) => v,
            Err(msg) => {
                f_err(
                    (*xd).error_info as _,
                    AOM_CODEC_CORRUPT_FRAME,
                    msg.as_ptr().cast(),
                );
                0
            }
        }
    };
    f_sec(xd, pd, pl, pr.plane_bsize, ts, cul as i32, col, row);
    if let Some((w, h, u)) = core::inter_tx_prop_dims(mbmi_is_inter(&*m), pl, ts) {
        let tt = f_tt(xd, pr.plane_type, row, col, ts, red);
        for idy in (0..h).step_by(u as usize) {
            core::propagate_inter_tx_type_row(
                mk_slm(ttm.offset((idy * st) as isize).cast(), w as usize),
                w,
                u,
                tt,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::aom_dsp::bitreader::aom_reader_init;
    use crate::aom_dsp::bitwriter::{
        aom_start_encode, aom_stop_encode, aom_write_bit, aom_write_symbol,
    };
    use crate::av1::common::scan::get_scan;
    use crate::av1::common::txb_common::av1_nz_map_ctx_offset;

    fn uniform_cdf<const N: usize>(nsymbs: usize) -> [aom_cdf_prob; N] {
        let mut cdf = [0 as aom_cdf_prob; N];
        for s in 0..nsymbs {
            cdf[s] = ((CDF_PROB_TOP as usize) - (((s + 1) * (CDF_PROB_TOP as usize)) / nsymbs))
                as aom_cdf_prob;
        }
        cdf
    }

    #[test]
    fn rec_eob_pos_and_golomb_round_trip() {
        assert_eq!(core::rec_eob_pos(1, 0), 1);
        assert_eq!(core::rec_eob_pos(2, 0), 2);
        assert_eq!(core::rec_eob_pos(3, 1), 4);
        assert_eq!(core::rec_eob_pos(5, 7), 16);

        // Encode Golomb value 13 (x = 14 = 0b1110 -> 3 leading zeros, 1, then bits 1,1,0).
        let mut encoded = [0u8; 32];
        let mut writer = aom_writer {
            pos: 0,
            buffer: ::core::ptr::null_mut(),
            size: 0,
            ec: od_ec_enc::default(),
            allow_update_cdf: 0,
        };
        aom_start_encode(&mut writer, encoded.as_mut_ptr(), encoded.len());
        for &b in &[0, 0, 0, 1, 1, 1, 0] {
            unsafe { aom_write_bit(&raw mut writer, b) };
        }
        unsafe { aom_stop_encode(&raw mut writer) };

        let mut reader: aom_reader = unsafe { ::core::mem::zeroed() };
        assert_eq!(
            unsafe { aom_reader_init(&raw mut reader, encoded.as_ptr(), writer.pos as usize) },
            0
        );
        let (ec, buf) = unsafe { reader_parts(&raw mut reader) };
        assert_eq!(core::read_golomb(ec, buf), Ok(13));
    }

    #[test]
    fn read_golomb_rejects_excessive_leading_zeros() {
        let mut encoded = [0u8; 32];
        let mut writer = aom_writer {
            pos: 0,
            buffer: ::core::ptr::null_mut(),
            size: 0,
            ec: od_ec_enc::default(),
            allow_update_cdf: 0,
        };
        aom_start_encode(&mut writer, encoded.as_mut_ptr(), encoded.len());
        for _ in 0..25 {
            unsafe { aom_write_bit(&raw mut writer, 0) };
        }
        unsafe { aom_stop_encode(&raw mut writer) };

        let mut reader: aom_reader = unsafe { ::core::mem::zeroed() };
        assert_eq!(
            unsafe { aom_reader_init(&raw mut reader, encoded.as_ptr(), writer.pos as usize) },
            0
        );
        let (ec, buf) = unsafe { reader_parts(&raw mut reader) };
        assert!(core::read_golomb(ec, buf).is_err());
    }

    #[test]
    fn decode_txb_4x4_dc_and_ac_round_trip() {
        let mut enc_ctx: Box<FRAME_CONTEXT> = Box::new(unsafe { ::core::mem::zeroed() });
        enc_ctx.eob_flag_cdf16[0][0] = uniform_cdf(5);
        enc_ctx.coeff_base_eob_cdf[0][0][1] = uniform_cdf(3);
        enc_ctx.coeff_base_cdf[0][0][0] = uniform_cdf(4);
        enc_ctx.dc_sign_cdf[0][0] = uniform_cdf(2);
        let mut dec_ctx = enc_ctx.clone();

        let scan_order = get_scan(TX_4X4 as TX_SIZE, DCT_DCT as TX_TYPE);
        let scan = unsafe { ::core::slice::from_raw_parts((*scan_order).scan, 16) };
        let nz_off = &av1_nz_map_ctx_offset[TX_4X4 as usize][..16];

        // Encode a 4x4 DCT_DCT block with eob = 2:
        // scan[0] = pos 0 (DC): level = -2
        // scan[1] = pos 1 (AC): level = +1
        let mut encoded = [0u8; 64];
        let mut writer = aom_writer {
            pos: 0,
            buffer: ::core::ptr::null_mut(),
            size: 0,
            ec: od_ec_enc::default(),
            allow_update_cdf: 0,
        };
        writer.allow_update_cdf = 1;
        aom_start_encode(&mut writer, encoded.as_mut_ptr(), encoded.len());
        unsafe {
            // eob_pt = 2 -> sym = 1
            aom_write_symbol(
                &raw mut writer,
                1,
                enc_ctx.eob_flag_cdf16[0][0].as_mut_ptr(),
                5,
            );
            // c_eob = 1 -> eob coeff ctx for 4x4 at c=1 is 1 (1 <= 16/8 = 2); level=1 -> sym=0
            aom_write_symbol(
                &raw mut writer,
                0,
                enc_ctx.coeff_base_eob_cdf[0][0][1].as_mut_ptr(),
                3,
            );
            // reverse coeff c = 0 (DC): tx_class|coeff_idx == 0 -> ctx = 0
            aom_write_symbol(
                &raw mut writer,
                2,
                enc_ctx.coeff_base_cdf[0][0][0].as_mut_ptr(),
                4,
            );
            // DC sign = negative (1) with dc_sign_ctx = 0
            aom_write_symbol(
                &raw mut writer,
                1,
                enc_ctx.dc_sign_cdf[0][0].as_mut_ptr(),
                2,
            );
            // AC sign = positive (0)
            aom_write_bit(&raw mut writer, 0);
            aom_stop_encode(&raw mut writer);
        }

        let mut reader: aom_reader = unsafe { ::core::mem::zeroed() };
        assert_eq!(
            unsafe { aom_reader_init(&raw mut reader, encoded.as_ptr(), writer.pos as usize) },
            0
        );
        reader.allow_update_cdf = 1;

        let dequant = [10i16, 20i16];
        let mut out_coeffs = Vec::new();
        let (ec, buf) = unsafe { reader_parts(&raw mut reader) };
        let res = core::decode_txb_coeffs(
            ec,
            buf,
            true,
            &mut dec_ctx,
            TX_4X4 as TX_SIZE,
            TX_4X4 as TX_SIZE,
            PLANE_TYPE_Y as PLANE_TYPE,
            TX_CLASS_2D as TX_CLASS,
            8,
            0,
            &dequant,
            None,
            scan,
            nz_off,
            |pos, val| out_coeffs.push((pos, val)),
        )
        .expect("valid 4x4 txb");

        assert_eq!(res.eob, 2);
        assert_eq!(out_coeffs.len(), 2);
        assert_eq!(res.max_scan_line, scan[1] as u16);
        assert_eq!(out_coeffs[0], (0, -20));
        assert_eq!(out_coeffs[1], (scan[1] as u16, 20));
        // cul_level = min(2+1, 7) = 3, with negative DC sign bit (1 << 3 = 8) -> 11
        assert_eq!(res.cul_level, 3 | (1 << COEFF_CONTEXT_BITS));

        // Also verify the eob == 1 DC-only fast path (zero level-buffer allocation).
        let mut enc_dc: Box<FRAME_CONTEXT> = Box::new(unsafe { ::core::mem::zeroed() });
        enc_dc.eob_flag_cdf16[0][0] = uniform_cdf(5);
        enc_dc.coeff_base_eob_cdf[0][0][0] = uniform_cdf(3);
        enc_dc.dc_sign_cdf[0][0] = uniform_cdf(2);
        let mut dec_dc = enc_dc.clone();
        let mut encoded_dc = [0u8; 32];
        let mut writer_dc = aom_writer {
            pos: 0,
            buffer: ::core::ptr::null_mut(),
            size: 0,
            ec: od_ec_enc::default(),
            allow_update_cdf: 0,
        };
        aom_start_encode(&mut writer_dc, encoded_dc.as_mut_ptr(), encoded_dc.len());
        unsafe {
            // eob_pt = 1 -> sym = 0
            aom_write_symbol(
                &raw mut writer_dc,
                0,
                enc_dc.eob_flag_cdf16[0][0].as_mut_ptr(),
                5,
            );
            // c_eob = 0 -> ctx = 0, level = 2 -> sym = 1
            aom_write_symbol(
                &raw mut writer_dc,
                1,
                enc_dc.coeff_base_eob_cdf[0][0][0].as_mut_ptr(),
                3,
            );
            // DC sign = positive (0)
            aom_write_symbol(
                &raw mut writer_dc,
                0,
                enc_dc.dc_sign_cdf[0][0].as_mut_ptr(),
                2,
            );
            aom_stop_encode(&raw mut writer_dc);
        }
        let mut reader_dc: aom_reader = unsafe { ::core::mem::zeroed() };
        assert_eq!(
            unsafe {
                aom_reader_init(
                    &raw mut reader_dc,
                    encoded_dc.as_ptr(),
                    writer_dc.pos as usize,
                )
            },
            0
        );
        let mut out_dc = Vec::new();
        let (ec_dc, buf_dc) = unsafe { reader_parts(&raw mut reader_dc) };
        let res_dc = core::decode_txb_coeffs(
            ec_dc,
            buf_dc,
            false,
            &mut dec_dc,
            TX_4X4 as TX_SIZE,
            TX_4X4 as TX_SIZE,
            PLANE_TYPE_Y as PLANE_TYPE,
            TX_CLASS_2D as TX_CLASS,
            8,
            0,
            &dequant,
            None,
            scan,
            nz_off,
            |pos, val| out_dc.push((pos, val)),
        )
        .expect("valid DC-only 4x4 txb");
        assert_eq!(res_dc.eob, 1);
        assert_eq!(res_dc.max_scan_line, 0);
        assert_eq!(out_dc, vec![(0, 20)]);
        assert_eq!(res_dc.cul_level, 2 + (2 << COEFF_CONTEXT_BITS));
    }

    #[test]
    fn av1_read_coeffs_txb_uninit_buffers_miri_clean() {
        let mut enc_ctx: Box<FRAME_CONTEXT> = Box::new(unsafe { ::core::mem::zeroed() });
        enc_ctx.txb_skip_cdf[0][0] = uniform_cdf(2);
        let mut dec_ctx = enc_ctx.clone();
        let mut encoded = [0u8; 32];
        let mut writer = aom_writer {
            pos: 0,
            buffer: ::core::ptr::null_mut(),
            size: 0,
            ec: od_ec_enc::default(),
            allow_update_cdf: 0,
        };
        aom_start_encode(&mut writer, encoded.as_mut_ptr(), encoded.len());
        unsafe {
            // txb_skip = 1 (all-zero block)
            aom_write_symbol(
                &raw mut writer,
                1,
                enc_ctx.txb_skip_cdf[0][0].as_mut_ptr(),
                2,
            );
            aom_stop_encode(&raw mut writer);
        }
        let mut reader: aom_reader = unsafe { ::core::mem::zeroed() };
        assert_eq!(
            unsafe { aom_reader_init(&raw mut reader, encoded.as_ptr(), writer.pos as usize) },
            0
        );

        let cm: Box<AV1_COMMON> = Box::new(unsafe { ::core::mem::zeroed() });
        let mut dcb: Box<DecoderCodingBlock> = Box::new(unsafe { ::core::mem::zeroed() });
        let mut mbmi: Box<MB_MODE_INFO> = Box::new(unsafe { ::core::mem::zeroed() });
        let mut err: Box<aom_internal_error_info> = Box::new(unsafe { ::core::mem::zeroed() });
        err.setjmp = 1;
        mbmi.bsize = BLOCK_4X4 as BLOCK_SIZE;
        let mut mi_slot: *mut MB_MODE_INFO = &raw mut *mbmi;
        let mut above_ent = [0 as ENTROPY_CONTEXT; 4];
        let mut left_ent = [0 as ENTROPY_CONTEXT; 4];
        let mut eob_arr = [eob_info {
            eob: 99,
            max_scan_line: 99,
        }; 1];
        let mut uninit_dq = [::core::mem::MaybeUninit::<tran_low_t>::uninit(); 16];
        let mut uninit_tt = [::core::mem::MaybeUninit::<u8>::uninit(); 4];

        dcb.xd.mi = &raw mut mi_slot;
        dcb.xd.tile_ctx = &raw mut *dec_ctx;
        dcb.xd.error_info = &raw mut *err;
        dcb.xd.plane[0].above_entropy_context = above_ent.as_mut_ptr();
        dcb.xd.plane[0].left_entropy_context = left_ent.as_mut_ptr();
        dcb.xd.tx_type_map = uninit_tt.as_mut_ptr().cast();
        dcb.xd.tx_type_map_stride = 2;
        dcb.eob_data[0] = eob_arr.as_mut_ptr();
        dcb.dqcoeff_block[0] = uninit_dq.as_mut_ptr().cast();

        unsafe {
            av1_read_coeffs_txb(
                &raw const *cm,
                &raw mut *dcb,
                &raw mut reader,
                0,
                0,
                0,
                TX_4X4 as TX_SIZE,
            );
        }
        assert_eq!(eob_arr[0].eob, 0);
        assert_eq!(eob_arr[0].max_scan_line, 0);
        assert_eq!(unsafe { uninit_tt[0].assume_init() }, DCT_DCT as u8);
    }

    #[test]
    fn av1_read_coeffs_txb_coded_luma_block_miri_clean() {
        let mut enc_ctx: Box<FRAME_CONTEXT> = Box::new(unsafe { ::core::mem::zeroed() });
        enc_ctx.txb_skip_cdf[0][0] = uniform_cdf(2);
        enc_ctx.intra_ext_tx_cdf[1][0][0] = uniform_cdf(7);
        enc_ctx.eob_flag_cdf16[0][0] = uniform_cdf(5);
        enc_ctx.coeff_base_eob_cdf[0][0][0] = uniform_cdf(3);
        enc_ctx.dc_sign_cdf[0][0] = uniform_cdf(2);
        let mut dec_ctx = enc_ctx.clone();

        let mut encoded = [0u8; 64];
        let mut writer = aom_writer {
            pos: 0,
            buffer: ::core::ptr::null_mut(),
            size: 0,
            ec: od_ec_enc::default(),
            allow_update_cdf: 1,
        };
        aom_start_encode(&mut writer, encoded.as_mut_ptr(), encoded.len());
        unsafe {
            // txb_skip = 0 (coded luma block)
            aom_write_symbol(
                &raw mut writer,
                0,
                enc_ctx.txb_skip_cdf[0][0].as_mut_ptr(),
                2,
            );
            // intra tx_type symbol (index 0 -> DCT_DCT)
            aom_write_symbol(
                &raw mut writer,
                0,
                enc_ctx.intra_ext_tx_cdf[1][0][0].as_mut_ptr(),
                7,
            );
            // eob_pt = 1 -> sym = 0
            aom_write_symbol(
                &raw mut writer,
                0,
                enc_ctx.eob_flag_cdf16[0][0].as_mut_ptr(),
                5,
            );
            // c_eob = 0 -> level = 1 -> sym = 0
            aom_write_symbol(
                &raw mut writer,
                0,
                enc_ctx.coeff_base_eob_cdf[0][0][0].as_mut_ptr(),
                3,
            );
            // DC sign = positive (0)
            aom_write_symbol(
                &raw mut writer,
                0,
                enc_ctx.dc_sign_cdf[0][0].as_mut_ptr(),
                2,
            );
            aom_stop_encode(&raw mut writer);
        }

        let mut reader: aom_reader = unsafe { ::core::mem::zeroed() };
        assert_eq!(
            unsafe { aom_reader_init(&raw mut reader, encoded.as_ptr(), writer.pos as usize) },
            0
        );
        reader.allow_update_cdf = 1;

        let cm: Box<AV1_COMMON> = Box::new(unsafe { ::core::mem::zeroed() });
        let mut dcb: Box<DecoderCodingBlock> = Box::new(unsafe { ::core::mem::zeroed() });
        let mut mbmi: Box<MB_MODE_INFO> = Box::new(unsafe { ::core::mem::zeroed() });
        let mut err: Box<aom_internal_error_info> = Box::new(unsafe { ::core::mem::zeroed() });
        err.setjmp = 1;
        mbmi.bsize = BLOCK_4X4 as BLOCK_SIZE;
        mbmi.mode = DC_PRED as PREDICTION_MODE;
        mbmi.ref_frame = [
            INTRA_FRAME as MV_REFERENCE_FRAME,
            NONE_FRAME as MV_REFERENCE_FRAME,
        ];
        let mut mi_slot: *mut MB_MODE_INFO = &raw mut *mbmi;
        let mut above_ent = [0 as ENTROPY_CONTEXT; 4];
        let mut left_ent = [0 as ENTROPY_CONTEXT; 4];
        let mut eob_arr = [eob_info {
            eob: 0,
            max_scan_line: 0,
        }; 1];
        let mut dq_buf = [0 as tran_low_t; 16];
        let mut tt_buf = [0u8; 4];

        dcb.xd.mi = &raw mut mi_slot;
        dcb.xd.tile_ctx = &raw mut *dec_ctx;
        dcb.xd.error_info = &raw mut *err;
        dcb.xd.bd = 8;
        dcb.xd.qindex[0] = 32;
        dcb.xd.plane[0].seg_dequant_QTX[0] = [10, 20];
        dcb.xd.plane[0].above_entropy_context = above_ent.as_mut_ptr();
        dcb.xd.plane[0].left_entropy_context = left_ent.as_mut_ptr();
        dcb.xd.tx_type_map = tt_buf.as_mut_ptr();
        dcb.xd.tx_type_map_stride = 2;
        dcb.eob_data[0] = eob_arr.as_mut_ptr();
        dcb.dqcoeff_block[0] = dq_buf.as_mut_ptr();

        unsafe {
            av1_read_coeffs_txb(
                &raw const *cm,
                &raw mut *dcb,
                &raw mut reader,
                AOM_PLANE_Y,
                0,
                0,
                TX_4X4 as TX_SIZE,
            );
        }
        assert_eq!(eob_arr[0].eob, 1);
        assert_eq!(dq_buf[0], 10);
    }

    #[test]
    fn av1_read_coeffs_txb_adjacent_tiles_tx64x64_miri_clean() {
        let mut enc_ctx: Box<FRAME_CONTEXT> = Box::new(unsafe { ::core::mem::zeroed() });
        let txs_ctx = crate::av1::common::entropy::get_txsize_entropy_ctx(TX_64X64 as TX_SIZE);
        enc_ctx.txb_skip_cdf[txs_ctx as usize][0] = uniform_cdf(2);
        let mut encoded = [0u8; 32];
        let mut writer = aom_writer {
            pos: 0,
            buffer: ::core::ptr::null_mut(),
            size: 0,
            ec: od_ec_enc::default(),
            allow_update_cdf: 0,
        };
        aom_start_encode(&mut writer, encoded.as_mut_ptr(), encoded.len());
        unsafe {
            aom_write_symbol(
                &raw mut writer,
                1,
                enc_ctx.txb_skip_cdf[txs_ctx as usize][0].as_mut_ptr(),
                2,
            );
            aom_stop_encode(&raw mut writer);
        }
        let encoded_len = writer.pos as usize;

        #[derive(Copy, Clone)]
        struct SendConst<T>(*const T);
        unsafe impl<T> Send for SendConst<T> {}
        unsafe impl<T> Sync for SendConst<T> {}
        #[derive(Copy, Clone)]
        struct SendMut<T>(*mut T);
        unsafe impl<T> Send for SendMut<T> {}
        unsafe impl<T> Sync for SendMut<T> {}

        let cm: Box<AV1_COMMON> = Box::new(unsafe { ::core::mem::zeroed() });
        let cm_ptr = SendConst(&raw const *cm);
        // Shared tx_type_map for two side-by-side 64x64 tiles (each 16x16 MI units, stride 32).
        let mut shared_ttm = vec![::core::mem::MaybeUninit::<u8>::uninit(); 16 * 32];
        let ttm_ptr = SendMut(shared_ttm.as_mut_ptr().cast::<u8>());

        std::thread::scope(|s| {
            for tile_col in 0..2usize {
                let ctx_init = enc_ctx.clone();
                let enc_copy = encoded;
                s.spawn(move || {
                    let cm_p = cm_ptr;
                    let ttm_p = ttm_ptr;
                    let mut dec_ctx = ctx_init;
                    let mut reader: aom_reader = unsafe { ::core::mem::zeroed() };
                    assert_eq!(
                        unsafe { aom_reader_init(&raw mut reader, enc_copy.as_ptr(), encoded_len) },
                        0
                    );
                    let mut dcb: Box<DecoderCodingBlock> =
                        Box::new(unsafe { ::core::mem::zeroed() });
                    let mut mbmi: Box<MB_MODE_INFO> = Box::new(unsafe { ::core::mem::zeroed() });
                    let mut err: Box<aom_internal_error_info> =
                        Box::new(unsafe { ::core::mem::zeroed() });
                    err.setjmp = 1;
                    mbmi.bsize = BLOCK_64X64 as BLOCK_SIZE;
                    mbmi.ref_frame = [
                        LAST_FRAME as MV_REFERENCE_FRAME,
                        NONE_FRAME as MV_REFERENCE_FRAME,
                    ];
                    let mut mi_slot: *mut MB_MODE_INFO = &raw mut *mbmi;
                    let mut above_ent = [0 as ENTROPY_CONTEXT; 32];
                    let mut left_ent = [0 as ENTROPY_CONTEXT; 32];
                    let mut eob_arr = [eob_info {
                        eob: 0,
                        max_scan_line: 0,
                    }; 1];
                    let mut dq_buf = [::core::mem::MaybeUninit::<tran_low_t>::uninit(); 1024];

                    dcb.xd.mi = &raw mut mi_slot;
                    dcb.xd.tile_ctx = &raw mut *dec_ctx;
                    dcb.xd.error_info = &raw mut *err;
                    dcb.xd.plane[0].above_entropy_context = above_ent.as_mut_ptr();
                    dcb.xd.plane[0].left_entropy_context = left_ent.as_mut_ptr();
                    dcb.xd.tx_type_map = ttm_p.0.wrapping_add(tile_col * 16);
                    dcb.xd.tx_type_map_stride = 32;
                    dcb.eob_data[0] = eob_arr.as_mut_ptr();
                    dcb.dqcoeff_block[0] = dq_buf.as_mut_ptr().cast();

                    unsafe {
                        av1_read_coeffs_txb(
                            cm_p.0,
                            &raw mut *dcb,
                            &raw mut reader,
                            AOM_PLANE_Y,
                            0,
                            0,
                            TX_64X64 as TX_SIZE,
                        );
                    }
                });
            }
        });

        for idy in (0..16).step_by(4) {
            for idx in (0..32).step_by(4) {
                assert_eq!(
                    unsafe { shared_ttm[idy * 32 + idx].assume_init() },
                    DCT_DCT as u8
                );
            }
        }
    }
}
