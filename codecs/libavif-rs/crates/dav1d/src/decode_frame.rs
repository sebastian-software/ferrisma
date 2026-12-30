/*
 * Copyright © 2018-2021, VideoLAN and dav1d authors
 * Copyright © 2018, Two Orioles, LLC
 * All rights reserved.
 *
 * Redistribution and use in source and binary forms, with or without
 * modification, are permitted provided that the following conditions are met:
 *
 * 1. Redistributions of source code must retain the above copyright notice, this
 *    list of conditions and the following disclaimer.
 *
 * 2. Redistributions in binary form must reproduce the above copyright notice,
 *    this list of conditions and the following disclaimer in the documentation
 *    and/or other materials provided with the distribution.
 *
 * THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS" AND
 * ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE IMPLIED
 * WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
 * DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT OWNER OR CONTRIBUTORS BE LIABLE FOR
 * ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES
 * (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES;
 * LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND
 * ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT
 * (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE OF THIS
 * SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
 */

//! Safe frame initialization, tile-group size parsing, line-buffer layout
//! calculation, reference validation, and geometry helpers ported from
//! upstream `src/decode.c`.

#![forbid(unsafe_code)]

use crate::common::qm::dav1d_qm_tbl;
use crate::common::warpmv::dav1d_get_shear_params;
use crate::decode_mode::{get_poc_diff, get_upscale_x0, imin};
use crate::types::{
    Dav1dFrameHeader, Dav1dPixelLayout, Dav1dSequenceHeader, ScalableMotionParams,
    DAV1D_PIXEL_LAYOUT_I444, DAV1D_RESTORATION_NONE, DAV1D_WM_TYPE_TRANSLATION, N_RECT_TX_SIZES,
};

/// Computed byte layout of `f.lf.cdef_line_buf`.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub(crate) struct CdefLineLayout {
    pub alloc_sz: usize,
    pub cdef_line_off: [[usize; 3]; 2],
    pub cdef_lpf_line_off: [usize; 3],
    pub plane_sz: [i32; 2],
}

/// Computed byte layout of `f.lf.lr_line_buf`.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub(crate) struct LrLineLayout {
    pub alloc_sz: usize,
    pub lr_lpf_line_off: [usize; 3],
    pub plane_sz: [i32; 2],
}

/// Derived 4x4 / superblock geometry of one frame.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub(crate) struct FrameGeometry {
    pub w4: i32,
    pub h4: i32,
    pub bw: i32,
    pub bh: i32,
    pub sb128w: i32,
    pub sb128h: i32,
    pub sb_shift: i32,
    pub sb_step: i32,
    pub sbh: i32,
    pub b4_stride: isize,
    pub bitdepth_max: i32,
    pub task_counter: i32,
}

/// Writes `f.lf.start_of_tile_row[0..sbh]`.
pub(crate) fn fill_start_of_tile_row(dst: &mut [u8], frame_hdr: &Dav1dFrameHeader) {
    let mut sby = 0usize;
    let rows = usize::from(frame_hdr.tiling.rows);
    for tile_row in 0..rows {
        dst[sby] = tile_row as u8;
        sby += 1;
        let end = usize::from(frame_hdr.tiling.row_start_sb[tile_row + 1]);
        while sby < end {
            dst[sby] = 0;
            sby += 1;
        }
    }
}

/// Computes the size and per-plane byte offsets of `f.lf.cdef_line_buf`.
pub(crate) fn compute_cdef_line_layout(
    y_stride: isize,
    uv_stride: isize,
    sbh: i32,
    need_cdef_lpf_copy: bool,
) -> CdefLineLayout {
    let y_abs = y_stride.unsigned_abs();
    let uv_abs = uv_stride.unsigned_abs();
    let sbh_u = sbh as usize;
    let shift = usize::from(need_cdef_lpf_copy);

    let alloc_sz = 64usize
        .wrapping_add(y_abs.wrapping_mul(4).wrapping_mul(sbh_u) << shift)
        .wrapping_add(uv_abs.wrapping_mul(8).wrapping_mul(sbh_u) << shift);

    let mut ptr = 32usize;
    let mut cdef_line_off = [[0usize; 3]; 2];
    let mut cdef_lpf_line_off = [0usize; 3];

    if y_stride < 0 {
        cdef_line_off[0][0] = ptr + y_abs * (sbh_u * 4 - 1);
        cdef_line_off[1][0] = ptr + y_abs * (sbh_u * 4 - 3);
    } else {
        cdef_line_off[0][0] = ptr;
        cdef_line_off[1][0] = ptr + y_abs * 2;
    }
    ptr += y_abs * sbh_u * 4;

    if uv_stride < 0 {
        cdef_line_off[0][1] = ptr + uv_abs * (sbh_u * 8 - 1);
        cdef_line_off[0][2] = ptr + uv_abs * (sbh_u * 8 - 3);
        cdef_line_off[1][1] = ptr + uv_abs * (sbh_u * 8 - 5);
        cdef_line_off[1][2] = ptr + uv_abs * (sbh_u * 8 - 7);
    } else {
        cdef_line_off[0][1] = ptr;
        cdef_line_off[0][2] = ptr + uv_abs * 2;
        cdef_line_off[1][1] = ptr + uv_abs * 4;
        cdef_line_off[1][2] = ptr + uv_abs * 6;
    }

    if need_cdef_lpf_copy {
        ptr += uv_abs * sbh_u * 8;
        cdef_lpf_line_off[0] = if y_stride < 0 {
            ptr + y_abs * (sbh_u * 4 - 1)
        } else {
            ptr
        };
        ptr += y_abs * sbh_u * 4;
        if uv_stride < 0 {
            cdef_lpf_line_off[1] = ptr + uv_abs * (sbh_u * 4 - 1);
            cdef_lpf_line_off[2] = ptr + uv_abs * (sbh_u * 8 - 1);
        } else {
            cdef_lpf_line_off[1] = ptr;
            cdef_lpf_line_off[2] = ptr + uv_abs * sbh_u * 4;
        }
    }

    let plane_sz = [
        (y_stride as i32).wrapping_mul(sbh).wrapping_mul(4),
        (uv_stride as i32).wrapping_mul(sbh).wrapping_mul(8),
    ];

    CdefLineLayout {
        alloc_sz,
        cdef_line_off,
        cdef_lpf_line_off,
        plane_sz,
    }
}

/// Computes the size and per-plane byte offsets of `f.lf.lr_line_buf`.
pub(crate) fn compute_lr_line_layout(
    y_stride: isize,
    uv_stride: isize,
    num_lines: i32,
) -> LrLineLayout {
    let y_abs = y_stride.unsigned_abs();
    let uv_abs = uv_stride.unsigned_abs();
    let nl = num_lines as usize;

    let alloc_sz = 128usize
        .wrapping_add(y_abs.wrapping_mul(nl))
        .wrapping_add(uv_abs.wrapping_mul(nl).wrapping_mul(2));

    let mut ptr = 64usize;
    let mut lr_lpf_line_off = [0usize; 3];
    lr_lpf_line_off[0] = if y_stride < 0 {
        ptr + y_abs * (nl - 1)
    } else {
        ptr
    };
    ptr += y_abs * nl;
    if uv_stride < 0 {
        lr_lpf_line_off[1] = ptr + uv_abs * (nl - 1);
        lr_lpf_line_off[2] = ptr + uv_abs * (nl * 2 - 1);
    } else {
        lr_lpf_line_off[1] = ptr;
        lr_lpf_line_off[2] = ptr + uv_abs * nl;
    }

    let plane_sz = [
        (y_stride as i32).wrapping_mul(num_lines),
        (uv_stride as i32).wrapping_mul(num_lines).wrapping_mul(2),
    ];

    LrLineLayout {
        alloc_sz,
        lr_lpf_line_off,
        plane_sz,
    }
}

/// Bitmask of planes with loop restoration enabled (`bit 0 = Y, 1 = U, 2 = V`).
#[inline]
pub(crate) fn compute_restore_planes(frame_hdr: &Dav1dFrameHeader) -> i32 {
    i32::from(frame_hdr.restoration.type_0[0] != DAV1D_RESTORATION_NONE)
        | (i32::from(frame_hdr.restoration.type_0[1] != DAV1D_RESTORATION_NONE) << 1)
        | (i32::from(frame_hdr.restoration.type_0[2] != DAV1D_RESTORATION_NONE) << 2)
}

/// Builds the per-transform-size, per-plane quantizer matrix lookup table.
pub(crate) fn compute_qm_table(frame_hdr: &Dav1dFrameHeader) -> [[Option<&'static [u8]>; 3]; 19] {
    let mut qm = [[None; 3]; 19];
    if frame_hdr.quant.qm != 0 {
        let qm_y = frame_hdr.quant.qm_y as usize;
        let qm_u = frame_hdr.quant.qm_u as usize;
        let qm_v = frame_hdr.quant.qm_v as usize;
        for (i, slot) in qm.iter_mut().enumerate().take(N_RECT_TX_SIZES as usize) {
            slot[0] = dav1d_qm_tbl[qm_y][0][i];
            slot[1] = dav1d_qm_tbl[qm_u][1][i];
            slot[2] = dav1d_qm_tbl[qm_v][1][i];
        }
    }
    qm
}

/// Computes the 7x7 distance-weighted compound prediction table (`f.jnt_weights`).
pub(crate) fn compute_jnt_weights(
    order_hint_n_bits: i32,
    cur_poc: u8,
    ref_pocs: [u8; 7],
) -> [[u8; 7]; 7] {
    const QUANT_DIST_WEIGHT: [[u8; 2]; 3] = [[2, 3], [2, 5], [2, 7]];
    const QUANT_DIST_LOOKUP_TABLE: [[u8; 2]; 4] = [[9, 7], [11, 5], [12, 4], [13, 3]];

    let mut weights = [[0u8; 7]; 7];
    for i in 0..7usize {
        let ref0poc = i32::from(ref_pocs[i]);
        for j in (i + 1)..7usize {
            let ref1poc = i32::from(ref_pocs[j]);
            let d1 = imin(
                get_poc_diff(order_hint_n_bits, ref0poc, i32::from(cur_poc)).abs(),
                31,
            ) as u32;
            let d0 = imin(
                get_poc_diff(order_hint_n_bits, ref1poc, i32::from(cur_poc)).abs(),
                31,
            ) as u32;
            let order = usize::from(d0 <= d1);
            let mut k = 0usize;
            while k < 3 {
                let c0 = u32::from(QUANT_DIST_WEIGHT[k][order]);
                let c1 = u32::from(QUANT_DIST_WEIGHT[k][usize::from(order == 0)]);
                let d0_c0 = d0.wrapping_mul(c0) as i32;
                let d1_c1 = d1.wrapping_mul(c1) as i32;
                if (d0 > d1 && d0_c0 < d1_c1) || (d0 <= d1 && d0_c0 > d1_c1) {
                    break;
                }
                k += 1;
            }
            weights[i][j] = QUANT_DIST_LOOKUP_TABLE[k][order];
        }
    }
    weights
}

/// Splits one `Dav1dTileGroup` byte slice into per-tile slices, invoking
/// `on_tile(tile_idx, tile_bytes)` for each tile `start..=end`.
///
/// Returns `Err(-EINVAL)` if the tile group buffer is truncated.
pub(crate) fn parse_tile_group<'a>(
    n_bytes: u8,
    start: i32,
    end: i32,
    mut data: &'a [u8],
    mut on_tile: impl FnMut(i32, &'a [u8]),
) -> Result<(), i32> {
    let n_bytes_usize = usize::from(n_bytes);
    for tile_idx in start..=end {
        let tile_sz = if tile_idx == end {
            data.len()
        } else {
            if n_bytes_usize > data.len() {
                return Err(-libc::EINVAL);
            }
            let mut sz = 0usize;
            for (k, &byte) in data[..n_bytes_usize].iter().enumerate() {
                sz |= (u32::from(byte) << (k * 8)) as usize;
            }
            sz = sz.wrapping_add(1);
            data = &data[n_bytes_usize..];
            if sz > data.len() {
                return Err(-libc::EINVAL);
            }
            sz
        };
        let (tile_data, rest) = data.split_at(tile_sz);
        on_tile(tile_idx, tile_data);
        data = rest;
    }
    Ok(())
}

/// Computes all derived block/superblock geometry fields of `Dav1dFrameContext`.
pub(crate) fn compute_frame_geometry(
    seq_hdr: &Dav1dSequenceHeader,
    frame_hdr: &Dav1dFrameHeader,
    bpc: i32,
) -> FrameGeometry {
    let w4 = (frame_hdr.width[0] + 3) >> 2;
    let h4 = (frame_hdr.height + 3) >> 2;
    let bw = ((frame_hdr.width[0] + 7) >> 3) << 1;
    let bh = ((frame_hdr.height + 7) >> 3) << 1;
    let sb128w = (bw + 31) >> 5;
    let sb128h = (bh + 31) >> 5;
    let sb_shift = 4 + i32::from(seq_hdr.sb128);
    let sb_step = 16 << i32::from(seq_hdr.sb128);
    let sbh = (bh + sb_step - 1) >> sb_shift;
    let b4_stride = ((bw + 31) & !31) as isize;
    let bitdepth_max = (1 << bpc) - 1;
    let cols = i32::from(frame_hdr.tiling.cols);
    let rows = i32::from(frame_hdr.tiling.rows);
    let task_counter = cols * rows + sbh;

    FrameGeometry {
        w4,
        h4,
        bw,
        bh,
        sb128w,
        sb128h,
        sb_shift,
        sb_step,
        sbh,
        b4_stride,
        bitdepth_max,
        task_counter,
    }
}

/// Computes `f.resize_step` and `f.resize_start` when super-resolution is active.
pub(crate) fn compute_resize_params(
    cur_w: i32,
    sr_w: i32,
    layout: Dav1dPixelLayout,
) -> ([i32; 2], [i32; 2]) {
    let step_y = ((cur_w << 14) + (sr_w >> 1)) / sr_w;
    let ss_hor = i32::from(layout != DAV1D_PIXEL_LAYOUT_I444);
    let in_cw = (cur_w + ss_hor) >> ss_hor;
    let out_cw = (sr_w + ss_hor) >> ss_hor;
    let step_uv = ((in_cw << 14) + (out_cw >> 1)) / out_cw;
    let start_y = get_upscale_x0(cur_w, sr_w, step_y);
    let start_uv = get_upscale_x0(in_cw, out_cw, step_uv);
    ([step_y, step_uv], [start_y, start_uv])
}

/// Validates one reference frame against the current frame's dimensions,
/// pixel layout, and bit depth, returning its horizontal/vertical
/// [`ScalableMotionParams`] on success or `Err(-EINVAL)` if incompatible.
pub(crate) fn validate_ref_picture(
    frame_hdr: &Dav1dFrameHeader,
    seq_hdr: &Dav1dSequenceHeader,
    bpc: i32,
    ref_w: i32,
    ref_h: i32,
    ref_layout: Dav1dPixelLayout,
    ref_bpc: i32,
) -> Result<[ScalableMotionParams; 2], i32> {
    if frame_hdr.width[0] * 2 < ref_w
        || frame_hdr.height * 2 < ref_h
        || frame_hdr.width[0] > ref_w * 16
        || frame_hdr.height > ref_h * 16
        || seq_hdr.layout != ref_layout
        || bpc != ref_bpc
    {
        return Err(-libc::EINVAL);
    }

    if frame_hdr.width[0] != ref_w || frame_hdr.height != ref_h {
        let scale_x = ((ref_w << 14) + (frame_hdr.width[0] >> 1)) / frame_hdr.width[0];
        let scale_y = ((ref_h << 14) + (frame_hdr.height >> 1)) / frame_hdr.height;
        Ok([
            ScalableMotionParams {
                scale: scale_x,
                step: (scale_x + 8) >> 4,
            },
            ScalableMotionParams {
                scale: scale_y,
                step: (scale_y + 8) >> 4,
            },
        ])
    } else {
        Ok([
            ScalableMotionParams { scale: 0, step: 0 },
            ScalableMotionParams { scale: 0, step: 0 },
        ])
    }
}

/// Computes `f.gmv_warp_allowed[i]` and fills `frame_hdr.gmv[i].u` shear
/// parameters on the uniquely owned frame header before worker dispatch.
#[inline]
pub(crate) fn compute_gmv_warp_allowed_one(
    frame_hdr: &mut Dav1dFrameHeader,
    ref_idx: usize,
    svc_x_scale: i32,
) -> u8 {
    let force_integer_mv = frame_hdr.force_integer_mv;
    let gmv = &mut frame_hdr.gmv[ref_idx];
    u8::from(
        gmv.type_0 > DAV1D_WM_TYPE_TRANSLATION
            && force_integer_mv == 0
            && dav1d_get_shear_params(gmv) == 0
            && svc_x_scale == 0,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{
        DAV1D_PIXEL_LAYOUT_I420, DAV1D_RESTORATION_SGRPROJ, DAV1D_RESTORATION_WIENER,
        DAV1D_WM_TYPE_AFFINE,
    };

    #[test]
    fn fill_start_of_tile_row_populates_every_sbrow() {
        let mut fh = Dav1dFrameHeader::default();
        fh.tiling.rows = 2;
        fh.tiling.row_start_sb[0] = 0;
        fh.tiling.row_start_sb[1] = 3;
        fh.tiling.row_start_sb[2] = 5;

        let mut buf = [0xFFu8; 5];
        fill_start_of_tile_row(&mut buf, &fh);
        assert_eq!(buf, [0, 0, 0, 1, 0]);
    }

    #[test]
    fn line_buffer_layouts_handle_positive_and_negative_strides() {
        let pos = compute_cdef_line_layout(128, 64, 3, true);
        assert!(pos.cdef_lpf_line_off[2] < pos.alloc_sz);
        assert_eq!(pos.cdef_line_off[0][0], 32);
        assert_eq!(pos.cdef_line_off[1][0], 32 + 256);

        let neg = compute_cdef_line_layout(-128, -64, 3, true);
        assert_eq!(neg.alloc_sz, pos.alloc_sz);
        assert!(neg.cdef_line_off[0][0] < neg.alloc_sz);
        assert!(neg.cdef_lpf_line_off[2] < neg.alloc_sz);

        let lr_pos = compute_lr_line_layout(128, 64, 12);
        let lr_neg = compute_lr_line_layout(-128, -64, 12);
        assert_eq!(lr_pos.alloc_sz, lr_neg.alloc_sz);
        assert!(lr_neg.lr_lpf_line_off[2] < lr_neg.alloc_sz);
    }

    #[test]
    fn parse_tile_group_splits_and_rejects_truncated_data() {
        // Two tiles: tile 0 has 1-byte size field `2` => size = 3, tile 1 gets remaining 2 bytes.
        let bytes = [2u8, 0xAA, 0xBB, 0xCC, 0xDD, 0xEE];
        let mut tiles = Vec::new();
        parse_tile_group(1, 0, 1, &bytes, |idx, slice| {
            tiles.push((idx, slice.to_vec()));
        })
        .unwrap();
        assert_eq!(
            tiles,
            vec![(0, vec![0xAA, 0xBB, 0xCC]), (1, vec![0xDD, 0xEE])]
        );

        // Truncated size field.
        assert_eq!(
            parse_tile_group(4, 0, 1, &[1, 2], |_, _| {}),
            Err(-libc::EINVAL)
        );
        // Tile size exceeds remaining buffer.
        assert_eq!(
            parse_tile_group(1, 0, 1, &[10, 0xAA], |_, _| {}),
            Err(-libc::EINVAL)
        );
    }

    #[test]
    fn geometry_restore_planes_jnt_weights_and_refs_match_spec() {
        let mut seq = Dav1dSequenceHeader::default();
        seq.sb128 = 1;
        seq.layout = DAV1D_PIXEL_LAYOUT_I420;
        let mut fh = Dav1dFrameHeader::default();
        fh.width = [320, 640];
        fh.height = 240;
        fh.tiling.cols = 2;
        fh.tiling.rows = 2;
        fh.restoration.type_0 = [
            DAV1D_RESTORATION_WIENER,
            DAV1D_RESTORATION_NONE,
            DAV1D_RESTORATION_SGRPROJ,
        ];

        assert_eq!(compute_restore_planes(&fh), 0b101);
        let geo = compute_frame_geometry(&seq, &fh, 10);
        assert_eq!(geo.w4, 80);
        assert_eq!(geo.h4, 60);
        assert_eq!(geo.sb128w, 3);
        assert_eq!(geo.sb128h, 2);
        assert_eq!(geo.sb_shift, 5);
        assert_eq!(geo.sb_step, 32);
        assert_eq!(geo.bitdepth_max, 1023);
        assert_eq!(geo.task_counter, 2 * 2 + 2);

        let (step, start) = compute_resize_params(320, 640, DAV1D_PIXEL_LAYOUT_I420);
        assert_eq!(step[0], (320 << 14) / 640);
        assert_eq!(step[1], (160 << 14) / 320);
        assert!(start[0] >= 0 && start[1] >= 0);

        let svc =
            validate_ref_picture(&fh, &seq, 10, 320, 240, DAV1D_PIXEL_LAYOUT_I420, 10).unwrap();
        assert_eq!(svc[0].scale, 0);
        assert!(validate_ref_picture(&fh, &seq, 10, 320, 240, DAV1D_PIXEL_LAYOUT_I420, 8).is_err());

        fh.gmv[0].type_0 = DAV1D_WM_TYPE_AFFINE;
        fh.gmv[0].matrix = [0, 0, 1 << 16, 0, 0, 1 << 16];
        assert_eq!(compute_gmv_warp_allowed_one(&mut fh, 0, 0), 1);
        assert_eq!(compute_gmv_warp_allowed_one(&mut fh, 0, 16384), 0);

        let w = compute_jnt_weights(8, 10, [8, 9, 10, 11, 12, 13, 14]);
        assert_eq!(w[0][4], 7);
        assert_eq!(w[2][4], 13);
    }
}
