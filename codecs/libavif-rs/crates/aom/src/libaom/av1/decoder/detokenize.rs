/*
 * Copyright (c) 2016, Alliance for Open Media. All rights reserved.
 *
 * This source code is subject to the terms of the BSD 2 Clause License and
 * the Alliance for Open Media Patent License 1.0. If the BSD 2 Clause License
 * was not distributed with this source code in the LICENSE file, you can
 * obtain it at www.aomedia.org/license/software. If the Alliance for Open
 * Media Patent License 1.0 was not distributed with this source code in the
 * PATENTS file, you can obtain it at www.aomedia.org/license/patent.
 */

// Ported from upstream/aom/av1/decoder/detokenize.c.
// Palette token decoding runs in safe Rust inside `mod core`; only the raw
// `MACROBLOCKD`/`aom_reader` entry shim crosses `unsafe`.

use crate::aom_dsp::bitreader::reader_parts;
use crate::av1::common::blockd::av1_get_block_dimensions;
use crate::types::*;

#[forbid(unsafe_code)]
mod core {
    use crate::aom_dsp::bitreader::{read_cdf, read_literal};
    use crate::aom_dsp::prob::update_cdf_slice;
    use crate::av1::common::common::get_unsigned_bits;
    use crate::av1::common::entropymode::av1_palette_color_index_context_lookup;
    use crate::platform::c_assert;
    use crate::types::*;

    #[inline]
    pub(super) fn read_uniform(ec: &mut OdEcDecCore, buf: &[u8], n: i32) -> i32 {
        let l = get_unsigned_bits(n as u32) as i32;
        let m = (1 << l) - n;
        let v = read_literal(ec, buf, l - 1);
        c_assert!(
            l != 0,
            c"l != 0",
            c"upstream/aom/av1/decoder/decoder.h",
            492,
            c"av1_read_uniform"
        );
        if v < m {
            v
        } else {
            (v << 1) - m + read_literal(ec, buf, 1)
        }
    }

    pub(super) fn palette_color_index_context(
        color_map: &[u8],
        stride: usize,
        r: usize,
        c: usize,
        palette_size: usize,
        color_order: &mut [u8; 8],
    ) -> usize {
        c_assert!(
            palette_size <= PALETTE_MAX_SIZE as usize,
            c"palette_size <= PALETTE_MAX_SIZE",
            c"upstream/aom/av1/common/entropymode.c",
            896,
            c"av1_get_palette_color_index_context"
        );
        c_assert!(
            r > 0 || c > 0,
            c"r > 0 || c > 0",
            c"upstream/aom/av1/common/entropymode.c",
            897,
            c"av1_get_palette_color_index_context"
        );
        let neighbors = [
            if c > 0 {
                color_map[r * stride + c - 1] as i32
            } else {
                -1
            },
            if c > 0 && r > 0 {
                color_map[(r - 1) * stride + c - 1] as i32
            } else {
                -1
            },
            if r > 0 {
                color_map[(r - 1) * stride + c] as i32
            } else {
                -1
            },
        ];
        let mut scores = [0i32; 18];
        const WEIGHTS: [i32; 3] = [2, 1, 2];
        for i in 0..NUM_PALETTE_NEIGHBORS as usize {
            if neighbors[i] >= 0 {
                scores[neighbors[i] as usize] += WEIGHTS[i];
            }
        }
        for i in 0..PALETTE_MAX_SIZE as usize {
            color_order[i] = i as u8;
        }
        for i in 0..NUM_PALETTE_NEIGHBORS as usize {
            let mut max = scores[i];
            let mut max_idx = i;
            for j in (i + 1)..palette_size {
                if scores[j] > max {
                    max = scores[j];
                    max_idx = j;
                }
            }
            if max_idx != i {
                let max_score = scores[max_idx];
                let max_color_order = color_order[max_idx];
                for k in ((i + 1)..=max_idx).rev() {
                    scores[k] = scores[k - 1];
                    color_order[k] = color_order[k - 1];
                }
                scores[i] = max_score;
                color_order[i] = max_color_order;
            }
        }
        const HASH_MULT: [i32; 3] = [1, 2, 2];
        let mut hash = 0i32;
        for i in 0..NUM_PALETTE_NEIGHBORS as usize {
            hash += scores[i] * HASH_MULT[i];
        }
        c_assert!(
            hash > 0,
            c"color_index_ctx_hash > 0",
            c"upstream/aom/av1/common/entropymode.c",
            959,
            c"av1_get_palette_color_index_context"
        );
        c_assert!(
            hash <= 8,
            c"color_index_ctx_hash <= MAX_COLOR_CONTEXT_HASH",
            c"upstream/aom/av1/common/entropymode.c",
            960,
            c"av1_get_palette_color_index_context"
        );
        let ctx = av1_palette_color_index_context_lookup[hash as usize];
        c_assert!(
            ctx >= 0,
            c"color_index_ctx >= 0",
            c"upstream/aom/av1/common/entropymode.c",
            965,
            c"av1_get_palette_color_index_context"
        );
        ctx as usize
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn decode_color_map_tokens(
        color_map: &mut [u8],
        map_cdf: &mut [[[aom_cdf_prob; 9]; 5]; 7],
        n_colors: i32,
        plane_block_width: i32,
        plane_block_height: i32,
        rows: i32,
        cols: i32,
        ec: &mut OdEcDecCore,
        buf: &[u8],
        allow_update_cdf: bool,
    ) {
        let mut color_order = [0u8; 8];
        let n = n_colors as usize;
        let stride = plane_block_width as usize;
        let rows_u = rows as usize;
        let cols_u = cols as usize;
        let height_u = plane_block_height as usize;

        color_map[0] = read_uniform(ec, buf, n_colors) as u8;
        c_assert!(
            (color_map[0] as i32) < n_colors,
            c"color_map[0] < n",
            c"upstream/aom/av1/decoder/detokenize.c",
            37,
            c"decode_color_map_tokens"
        );

        let cdf_table = &mut map_cdf[(n_colors - 2) as usize];
        for i in 1..(rows + cols - 1) {
            let j_start = i.min(cols - 1);
            let j_end = (i - rows + 1).max(0);
            for j in (j_end..=j_start).rev() {
                let r = (i - j) as usize;
                let c = j as usize;
                let color_ctx =
                    palette_color_index_context(color_map, stride, r, c, n, &mut color_order);
                let cdf = &mut cdf_table[color_ctx];
                let color_idx = read_cdf(ec, buf, &cdf[..n]);
                if allow_update_cdf {
                    update_cdf_slice(&mut cdf[..=n], color_idx as i8, n);
                }
                c_assert!(
                    color_idx >= 0 && color_idx < n_colors,
                    c"color_idx >= 0 && color_idx < n",
                    c"upstream/aom/av1/decoder/detokenize.c",
                    46,
                    c"decode_color_map_tokens"
                );
                color_map[r * stride + c] = color_order[color_idx as usize];
            }
        }

        if cols_u < stride {
            for r in 0..rows_u {
                let last_val = color_map[r * stride + cols_u - 1];
                color_map[(r * stride + cols_u)..((r + 1) * stride)].fill(last_val);
            }
        }
        if rows_u < height_u {
            let src_start = (rows_u - 1) * stride;
            let src_end = src_start + stride;
            for r in rows_u..height_u {
                color_map.copy_within(src_start..src_end, r * stride);
            }
        }
    }

    #[inline]
    pub(super) fn validate_palette_plane(plane: i32) -> usize {
        c_assert!(
            plane == 0 || plane == 1,
            c"plane == 0 || plane == 1",
            c"upstream/aom/av1/decoder/detokenize.c",
            67,
            c"av1_decode_palette_tokens"
        );
        plane as usize
    }

    pub(super) fn decode_palette_entry(
        p: usize,
        dims: [i32; 4],
        n_colors: i32,
        out: &mut [::core::mem::MaybeUninit<u8>],
        ctx: &mut FRAME_CONTEXT,
        ec: &mut OdEcDecCore,
        buf: &[u8],
        allow_update_cdf: bool,
    ) {
        let map_cdf = if p != 0 {
            &mut ctx.palette_uv_color_index_cdf
        } else {
            &mut ctx.palette_y_color_index_cdf
        };
        let [w, h, rows, cols] = dims;
        let len = out.len();
        if len <= 64 * 64 {
            let mut local_map = [0u8; 64 * 64];
            decode_color_map_tokens(
                &mut local_map[..len],
                map_cdf,
                n_colors,
                w,
                h,
                rows,
                cols,
                ec,
                buf,
                allow_update_cdf,
            );
            for (dst, &src) in out.iter_mut().zip(&local_map[..len]) {
                dst.write(src);
            }
        } else {
            let mut local_map = vec![0u8; len];
            decode_color_map_tokens(
                &mut local_map,
                map_cdf,
                n_colors,
                w,
                h,
                rows,
                cols,
                ec,
                buf,
                allow_update_cdf,
            );
            for (dst, &src) in out.iter_mut().zip(&local_map) {
                dst.write(src);
            }
        }
    }
}

// SAFETY: caller guarantees `xd` and `r` point to initialized decoder state,
// `plane` is 0 or 1, `(*xd).mi[0]` and `(*xd).tile_ctx` are valid, and
// `(*xd).plane[plane].color_index_map` starting at `color_index_map_offset[plane]`
// has writable space for `plane_width * plane_height` bytes (possibly uninitialized).
pub unsafe extern "C-unwind" fn av1_decode_palette_tokens(
    xd: *mut MACROBLOCKD,
    plane: i32,
    r: *mut aom_reader,
) {
    let p = core::validate_palette_plane(plane);
    let mbmi = *(*xd).mi;
    let mut d = [0; 4];
    av1_get_block_dimensions(
        (*mbmi).bsize,
        plane,
        xd,
        &raw mut d[0],
        &raw mut d[1],
        &raw mut d[2],
        &raw mut d[3],
    );
    let map_ptr = (*xd).plane[p]
        .color_index_map
        .offset((*xd).color_index_map_offset[p] as i32 as isize);
    let out = ::core::slice::from_raw_parts_mut(map_ptr.cast(), (d[0] * d[1]) as usize);
    let allow_upd = (*r).allow_update_cdf != 0;
    let (ec, buf) = reader_parts(r);
    let n = (*mbmi).palette_mode_info.palette_size[p] as i32;
    core::decode_palette_entry(p, d, n, out, &mut *(*xd).tile_ctx, ec, buf, allow_upd);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::aom_dsp::bitreader::aom_reader_init;
    use crate::aom_dsp::bitwriter::{
        aom_start_encode, aom_stop_encode, aom_write_literal, aom_write_symbol,
    };

    fn uniform_palette_cdf(n_colors: usize) -> [[[aom_cdf_prob; 9]; 5]; 7] {
        let mut table = [[[0 as aom_cdf_prob; 9]; 5]; 7];
        for ctx in 0..5 {
            for s in 0..n_colors {
                table[n_colors - 2][ctx][s] = ((CDF_PROB_TOP as usize)
                    - (((s + 1) * (CDF_PROB_TOP as usize)) / n_colors))
                    as aom_cdf_prob;
            }
            table[n_colors - 2][ctx][n_colors] = 0;
        }
        table
    }

    #[test]
    fn palette_color_map_round_trip_and_padding_extension() {
        // Encode a 3x2 active palette block inside a 4x4 plane block (testing both
        // column and row boundary replication) with 4 palette colors.
        let n_colors = 4i32;
        let mut enc_cdf = uniform_palette_cdf(n_colors as usize);
        let mut dec_cdf = enc_cdf;
        let plane_w = 4i32;
        let plane_h = 4i32;
        let rows = 3i32;
        let cols = 2i32;

        // Expected 3x2 active color indices:
        // row 0: [2, 1]
        // row 1: [2, 3]
        // row 2: [0, 3]
        let expected_active: [[u8; 2]; 3] = [[2, 1], [2, 3], [0, 3]];

        let mut encoded = [0u8; 64];
        let mut writer = aom_writer {
            pos: 0,
            buffer: ::core::ptr::null_mut(),
            size: 0,
            ec: od_ec_enc::default(),
            allow_update_cdf: 1,
        };
        aom_start_encode(&mut writer, encoded.as_mut_ptr(), encoded.len());

        // Write color_map[0] = 2 uniformly over n=4 (l=2, m=0 -> v=1, extra=0 => 2)
        unsafe {
            aom_write_literal(&raw mut writer, 1, 1);
            aom_write_literal(&raw mut writer, 0, 1);
        }
        let mut enc_map = [0u8; 16];
        enc_map[0] = expected_active[0][0];
        let mut color_order = [0u8; 8];
        for i in 1..(rows + cols - 1) {
            let j_start = i.min(cols - 1);
            let j_end = (i - rows + 1).max(0);
            for j in (j_end..=j_start).rev() {
                let r = (i - j) as usize;
                let c = j as usize;
                let ctx = core::palette_color_index_context(
                    &enc_map,
                    plane_w as usize,
                    r,
                    c,
                    n_colors as usize,
                    &mut color_order,
                );
                let target = expected_active[r][c];
                let sym = color_order[..n_colors as usize]
                    .iter()
                    .position(|&x| x == target)
                    .unwrap() as i32;
                unsafe {
                    aom_write_symbol(
                        &raw mut writer,
                        sym,
                        enc_cdf[(n_colors - 2) as usize][ctx].as_mut_ptr(),
                        n_colors,
                    );
                }
                enc_map[r * plane_w as usize + c] = target;
            }
        }
        unsafe { aom_stop_encode(&raw mut writer) };
        let written = writer.pos as usize;

        let mut reader: aom_reader = unsafe { ::core::mem::zeroed() };
        assert_eq!(
            unsafe { aom_reader_init(&raw mut reader, encoded.as_ptr(), written) },
            0
        );
        reader.allow_update_cdf = 1;

        let mut decoded_map = [0xFFu8; 16];
        let (ec, buf) = unsafe { reader_parts(&raw mut reader) };
        core::decode_color_map_tokens(
            &mut decoded_map,
            &mut dec_cdf,
            n_colors,
            plane_w,
            plane_h,
            rows,
            cols,
            ec,
            buf,
            true,
        );

        // Active 3x2 + right-extended cols 2..4 + bottom-extended row 3
        let expected_full: [u8; 16] = [2, 1, 1, 1, 2, 3, 3, 3, 0, 3, 3, 3, 0, 3, 3, 3];
        assert_eq!(decoded_map, expected_full);
        assert_eq!(dec_cdf, enc_cdf);
    }

    #[test]
    fn av1_decode_palette_tokens_uninit_map_miri_clean() {
        let mut encoded = [0u8; 64];
        let mut writer = aom_writer {
            pos: 0,
            buffer: ::core::ptr::null_mut(),
            size: 0,
            ec: od_ec_enc::default(),
            allow_update_cdf: 0,
        };
        aom_start_encode(&mut writer, encoded.as_mut_ptr(), encoded.len());
        let cdf = [16384u16, 0, 0, 0, 0, 0, 0, 0, 0];
        unsafe {
            // 2-color palette on 8x8 block: first pixel = 1, remaining 63 pixels = sym 0.
            aom_write_literal(&raw mut writer, 1, 1);
            for _ in 1..64 {
                aom_write_symbol(&raw mut writer, 0, cdf.as_ptr().cast_mut(), 2);
            }
            aom_stop_encode(&raw mut writer);
        }
        let mut reader: aom_reader = unsafe { ::core::mem::zeroed() };
        assert_eq!(
            unsafe { aom_reader_init(&raw mut reader, encoded.as_ptr(), writer.pos as usize) },
            0
        );

        let mut xd: Box<MACROBLOCKD> = Box::new(unsafe { ::core::mem::zeroed() });
        let mut mbmi: Box<MB_MODE_INFO> = Box::new(unsafe { ::core::mem::zeroed() });
        let mut tctx: Box<FRAME_CONTEXT> = Box::new(unsafe { ::core::mem::zeroed() });
        for row in &mut tctx.palette_y_color_index_cdf[0] {
            *row = cdf;
        }
        mbmi.bsize = BLOCK_8X8 as BLOCK_SIZE;
        mbmi.palette_mode_info.palette_size[0] = 2;
        let mut mi_slot: *mut MB_MODE_INFO = &raw mut *mbmi;
        xd.mi = &raw mut mi_slot;
        xd.tile_ctx = &raw mut *tctx;
        xd.mb_to_right_edge = 64;
        xd.mb_to_bottom_edge = 64;
        let mut uninit_map = [::core::mem::MaybeUninit::<u8>::uninit(); 64];
        xd.plane[0].color_index_map = uninit_map.as_mut_ptr().cast();

        unsafe { av1_decode_palette_tokens(&raw mut *xd, 0, &raw mut reader) };
        assert_eq!(unsafe { uninit_map[0].assume_init() }, 1);
        for cell in &uninit_map[1..] {
            assert!(unsafe { cell.assume_init() } < 2);
        }
    }
}
