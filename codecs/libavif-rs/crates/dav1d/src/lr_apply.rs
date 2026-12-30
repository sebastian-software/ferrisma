/*
 * Copyright © 2018, VideoLAN and dav1d authors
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

//! Safe, bit-depth-generic loop restoration superblock-row application.
//!
//! Replaces upstream's `src/lr_apply_tmpl.c` for both 8-bit (`u8`) and
//! 10/12-bit (`u16`) samples. All unit traversal, parameter setup, stripe
//! splitting, edge flags, and double-buffered 4-column left borders live here
//! under `#![forbid(unsafe_code)]`.

#![forbid(unsafe_code)]

use crate::common::tables::dav1d_sgr_params;
use crate::looprestoration::LrPixel;
use crate::platform::Aligned16;
use crate::types::{
    Dav1dPixelLayout, LrEdgeFlags, DAV1D_PIXEL_LAYOUT_I420, DAV1D_PIXEL_LAYOUT_I444,
    LR_HAVE_BOTTOM, LR_HAVE_LEFT, LR_HAVE_RIGHT, LR_HAVE_TOP, LR_RESTORE_U, LR_RESTORE_V,
    LR_RESTORE_Y,
};

/// Decoded restoration unit read lazily from `f.lf.lr_mask`.
///
/// Only the fields initialized for the unit's `type_0` are read from the raw
/// `malloc`-backed `Av1Restoration` array.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RestorationUnit {
    None,
    Wiener {
        filter_h: [i8; 3],
        filter_v: [i8; 3],
    },
    Sgrproj {
        /// Index into `dav1d_sgr_params` (`type_0 - DAV1D_RESTORATION_SGRPROJ`).
        sgr_idx: u8,
        sgr_weights: [i8; 2],
    },
}

/// Decoded filter parameters for a single loop-restoration unit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LrFilterParams {
    Wiener {
        /// `0` for 7-tap (`wiener[0]`), `1` for 5-tap (`wiener[1]`).
        tap_idx: usize,
        filter: [[i16; 8]; 2],
    },
    Sgr {
        /// `0` for 5x5 (`sgr[0]`), `1` for 3x3 (`sgr[1]`), `2` for mix (`sgr[2]`).
        mode_idx: usize,
        s0: u32,
        s1: u32,
        w0: i16,
        w1: i16,
    },
}

/// Immutable per-frame configuration projected for a `dav1d_lr_sbrow` call.
#[derive(Clone, Copy, Debug)]
pub struct LrSbrowConfig {
    pub restore_planes: i32,
    pub layout: Dav1dPixelLayout,
    pub w: i32,
    pub h: i32,
    pub sbh: i32,
    pub sr_sb128w: i32,
    pub sb128: bool,
    pub have_tt: bool,
    pub unit_size_log2: [u8; 2],
}

/// Primitive plane/DSP operations invoked by [`lr_sbrow`].
pub trait LrBackend<P: LrPixel> {
    /// Reads the single restoration unit `(sb, plane, unit)` directly via raw
    /// field projection, checking `type_0` first so uninitialized fields of
    /// `DAV1D_RESTORATION_NONE` and sibling units written concurrently by 64x64
    /// superblock reconstruction are never touched.
    fn lr_unit(&self, sb: usize, plane: usize, unit: usize) -> RestorationUnit;

    /// Backs up `dst.len()` rows of 4 samples starting at row offset `row_offset`
    /// and column offset `x_offset` from `dst_plane[plane]` into `dst`.
    fn backup_4xu(&self, plane: usize, row_offset: isize, x_offset: isize, dst: &mut [[P; 4]]);

    /// Dispatches one loop-restoration stripe on `plane` (`0` = Y, `1` = U, `2` = V).
    ///
    /// - `p_row_offset` is the row offset from `dst_plane[plane]` (may be `-8` / `-4`
    ///   when `sby != 0`).
    /// - `lpf_row_offset` is the row offset from `f.lf.lr_lpf_line[plane]` (may be `-4`
    ///   when `sby == 0 && have_tt`, in which case `LR_HAVE_TOP` is clear and only
    ///   `lpf_row_offset + 6` is read if `LR_HAVE_BOTTOM` is set).
    #[allow(clippy::too_many_arguments)]
    fn apply_stripe(
        &mut self,
        plane: usize,
        p_row_offset: isize,
        x: i32,
        left: &[[P; 4]],
        lpf_row_offset: isize,
        unit_w: i32,
        stripe_h: i32,
        params: LrFilterParams,
        edges: LrEdgeFlags,
    );
}

/// Builds the typed Wiener or SGR parameters for an active [`RestorationUnit`].
pub fn build_filter_params<P: LrPixel>(unit: RestorationUnit) -> LrFilterParams {
    match unit {
        RestorationUnit::Wiener { filter_h, filter_v } => {
            let mut filter = [[0i16; 8]; 2];
            filter[0][0] = i16::from(filter_h[0]);
            filter[0][6] = i16::from(filter_h[0]);
            filter[0][1] = i16::from(filter_h[1]);
            filter[0][5] = i16::from(filter_h[1]);
            filter[0][2] = i16::from(filter_h[2]);
            filter[0][4] = i16::from(filter_h[2]);
            let mut h3 =
                -(i32::from(filter[0][0]) + i32::from(filter[0][1]) + i32::from(filter[0][2])) * 2;
            if !P::IS_8BPC {
                // 8-bit Wiener adds `+128 * src[x]` inside the horizontal filter to
                // avoid 16-bit SIMD overflow; 16-bit folds `+128` into `filter[0][3]`.
                h3 += 128;
            }
            filter[0][3] = h3 as i16;

            filter[1][0] = i16::from(filter_v[0]);
            filter[1][6] = i16::from(filter_v[0]);
            filter[1][1] = i16::from(filter_v[1]);
            filter[1][5] = i16::from(filter_v[1]);
            filter[1][2] = i16::from(filter_v[2]);
            filter[1][4] = i16::from(filter_v[2]);
            filter[1][3] = (128
                - (i32::from(filter[1][0]) + i32::from(filter[1][1]) + i32::from(filter[1][2])) * 2)
                as i16;

            let tap_idx = usize::from((i32::from(filter[0][0]) | i32::from(filter[1][0])) == 0);
            LrFilterParams::Wiener { tap_idx, filter }
        }
        RestorationUnit::Sgrproj {
            sgr_idx,
            sgr_weights,
        } => {
            let [s0_u16, s1_u16] = dav1d_sgr_params.0[usize::from(sgr_idx)];
            let s0 = u32::from(s0_u16);
            let s1 = u32::from(s1_u16);
            let w0 = i16::from(sgr_weights[0]);
            let w1 = (128 - (i32::from(sgr_weights[0]) + i32::from(sgr_weights[1]))) as i16;
            let mode_idx = usize::from(s0 != 0) + usize::from(s1 != 0) * 2 - 1;
            LrFilterParams::Sgr {
                mode_idx,
                s0,
                s1,
                w0,
                w1,
            }
        }
        RestorationUnit::None => {
            unreachable!("build_filter_params called on RestorationUnit::None")
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn lr_stripe<P: LrPixel, B: LrBackend<P>>(
    cfg: &LrSbrowConfig,
    backend: &mut B,
    mut p_row_offset: isize,
    left: &[[P; 4]],
    x: i32,
    mut y: i32,
    plane: usize,
    unit_w: i32,
    row_h: i32,
    lr: RestorationUnit,
    mut edges: LrEdgeFlags,
) {
    let chroma = plane != 0;
    let ss_ver = i32::from(chroma && cfg.layout == DAV1D_PIXEL_LAYOUT_I420);
    let sb128 = i32::from(cfg.sb128);
    let sby = (y + if y != 0 { 8 << ss_ver } else { 0 }) >> (6 - ss_ver + sb128);
    let mut lpf_row_offset: isize = if cfg.have_tt {
        sby as isize * (4isize << sb128) - 4
    } else {
        0
    };

    // The first stripe of the frame is shorter by 8 luma pixel rows.
    let mut stripe_h = ((64 - 8 * i32::from(y == 0)) >> ss_ver).min(row_h - y);
    let params = build_filter_params::<P>(lr);
    let mut left_off = 0usize;

    while y + stripe_h <= row_h {
        let have_bottom = sby + 1 != cfg.sbh || y + stripe_h != row_h;
        if have_bottom {
            edges |= LR_HAVE_BOTTOM;
        } else {
            edges &= !LR_HAVE_BOTTOM;
        }

        let sh = stripe_h as usize;
        backend.apply_stripe(
            plane,
            p_row_offset,
            x,
            &left[left_off..left_off + sh],
            lpf_row_offset,
            unit_w,
            stripe_h,
            params,
            edges,
        );

        left_off += sh;
        y += stripe_h;
        p_row_offset += stripe_h as isize;
        edges |= LR_HAVE_TOP;
        stripe_h = (64 >> ss_ver).min(row_h - y);
        if stripe_h == 0 {
            break;
        }
        lpf_row_offset += 4;
    }
}

#[allow(clippy::too_many_arguments)]
fn lr_sbrow_plane<P: LrPixel, B: LrBackend<P>>(
    cfg: &LrSbrowConfig,
    backend: &mut B,
    p_row_offset: isize,
    y: i32,
    w: i32,
    h: i32,
    row_h: i32,
    plane: usize,
) {
    let chroma = plane != 0;
    let ss_ver = i32::from(chroma && cfg.layout == DAV1D_PIXEL_LAYOUT_I420);
    let ss_hor = i32::from(chroma && cfg.layout != DAV1D_PIXEL_LAYOUT_I444);

    let unit_size_log2 = i32::from(cfg.unit_size_log2[usize::from(chroma)]);
    let unit_size = 1i32 << unit_size_log2;
    let half_unit_size = unit_size >> 1;
    let max_unit_size = unit_size + half_unit_size;

    let row_y = y + (8 >> ss_ver) * i32::from(y != 0);
    let shift_hor = 7 - ss_hor;

    // Maximum superblock-row height is 128 + 8 rows offset.
    let mut pre_lr_border = Aligned16([[[P::default(); 4]; 136]; 2]);

    let mut edges: LrEdgeFlags = if y > 0 { LR_HAVE_TOP } else { 0 } | LR_HAVE_RIGHT;

    let mut aligned_unit_pos = row_y & !(unit_size - 1);
    if aligned_unit_pos != 0 && aligned_unit_pos + half_unit_size > h {
        aligned_unit_pos -= unit_size;
    }
    aligned_unit_pos <<= ss_ver;
    let sb_idx = ((aligned_unit_pos >> 7) * cfg.sr_sb128w) as usize;
    let unit_idx = (((aligned_unit_pos >> 6) & 1) << 1) as usize;

    let mut lr: [RestorationUnit; 2] = [
        backend.lr_unit(sb_idx, plane, unit_idx),
        RestorationUnit::None,
    ];
    let mut restore = lr[0] != RestorationUnit::None;
    let mut x = 0i32;
    let mut bit = 0usize;
    let backup_h = (row_h - y) as usize;

    while x + max_unit_size <= w {
        let next_x = x + unit_size;
        let next_u_idx = unit_idx + (((next_x >> (shift_hor - 1)) & 1) as usize);
        let next_col = (next_x >> shift_hor) as usize;
        lr[bit ^ 1] = backend.lr_unit(sb_idx + next_col, plane, next_u_idx);
        let restore_next = lr[bit ^ 1] != RestorationUnit::None;

        if restore_next {
            backend.backup_4xu(
                plane,
                p_row_offset,
                (x + unit_size - 4) as isize,
                &mut pre_lr_border.0[bit][..backup_h],
            );
        }
        if restore {
            lr_stripe(
                cfg,
                backend,
                p_row_offset,
                &pre_lr_border.0[bit ^ 1][..backup_h],
                x,
                y,
                plane,
                unit_size,
                row_h,
                lr[bit],
                edges,
            );
        }
        x = next_x;
        restore = restore_next;
        edges |= LR_HAVE_LEFT;
        bit ^= 1;
    }

    if restore {
        edges &= !LR_HAVE_RIGHT;
        let unit_w = w - x;
        lr_stripe(
            cfg,
            backend,
            p_row_offset,
            &pre_lr_border.0[bit ^ 1][..backup_h],
            x,
            y,
            plane,
            unit_w,
            row_h,
            lr[bit],
            edges,
        );
    }
}

/// Applies loop restoration across all enabled planes for superblock row `sby`.
pub fn lr_sbrow<P: LrPixel, B: LrBackend<P>>(cfg: &LrSbrowConfig, backend: &mut B, sby: i32) {
    let offset_y = 8 * i32::from(sby != 0);
    let sb128 = i32::from(cfg.sb128);
    let not_last = i32::from(sby + 1 < cfg.sbh);

    if cfg.restore_planes & LR_RESTORE_Y as i32 != 0 {
        let h = cfg.h;
        let w = cfg.w;
        let next_row_y = (sby + 1) << (6 + sb128);
        let row_h = (next_row_y - 8 * not_last).min(h);
        let y_stripe = (sby << (6 + sb128)) - offset_y;
        lr_sbrow_plane(cfg, backend, -(offset_y as isize), y_stripe, w, h, row_h, 0);
    }

    if cfg.restore_planes & (LR_RESTORE_U | LR_RESTORE_V) as i32 != 0 {
        let ss_ver = i32::from(cfg.layout == DAV1D_PIXEL_LAYOUT_I420);
        let ss_hor = i32::from(cfg.layout != DAV1D_PIXEL_LAYOUT_I444);
        let h = (cfg.h + ss_ver) >> ss_ver;
        let w = (cfg.w + ss_hor) >> ss_hor;
        let next_row_y = (sby + 1) << (6 - ss_ver + sb128);
        let row_h = (next_row_y - (8 >> ss_ver) * not_last).min(h);
        let offset_uv = offset_y >> ss_ver;
        let y_stripe = (sby << (6 - ss_ver + sb128)) - offset_uv;

        if cfg.restore_planes & LR_RESTORE_U as i32 != 0 {
            lr_sbrow_plane(
                cfg,
                backend,
                -(offset_uv as isize),
                y_stripe,
                w,
                h,
                row_h,
                1,
            );
        }
        if cfg.restore_planes & LR_RESTORE_V as i32 != 0 {
            lr_sbrow_plane(
                cfg,
                backend,
                -(offset_uv as isize),
                y_stripe,
                w,
                h,
                row_h,
                2,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn build_filter_params_handles_8bit_vs_16bit_wiener_center_tap_and_sgr_modes() {
        let wiener_7tap = RestorationUnit::Wiener {
            filter_h: [3, -7, 15],
            filter_v: [0, -5, 19],
        };
        let p8 = build_filter_params::<u8>(wiener_7tap);
        let p16 = build_filter_params::<u16>(wiener_7tap);
        assert_eq!(
            p8,
            LrFilterParams::Wiener {
                tap_idx: 0,
                filter: [
                    [3, -7, 15, -22, 15, -7, 3, 0],
                    [0, -5, 19, 100, 19, -5, 0, 0]
                ],
            }
        );
        assert_eq!(
            p16,
            LrFilterParams::Wiener {
                tap_idx: 0,
                filter: [
                    [3, -7, 15, 106, 15, -7, 3, 0],
                    [0, -5, 19, 100, 19, -5, 0, 0],
                ],
            }
        );

        let wiener_5tap = RestorationUnit::Wiener {
            filter_h: [0, -7, 15],
            filter_v: [0, -5, 19],
        };
        assert!(matches!(
            build_filter_params::<u8>(wiener_5tap),
            LrFilterParams::Wiener { tap_idx: 1, .. }
        ));

        // SGR indices: 0 -> mix (both s0, s1 != 0 -> mode 2), 10 -> 3x3 only (mode 1), 14 -> 5x5 only (mode 0).
        for (idx, expected_mode) in [(14u8, 0usize), (10, 1), (0, 2)] {
            let unit = RestorationUnit::Sgrproj {
                sgr_idx: idx,
                sgr_weights: [-16, 48],
            };
            let params = build_filter_params::<u8>(unit);
            assert_eq!(
                params,
                LrFilterParams::Sgr {
                    mode_idx: expected_mode,
                    s0: u32::from(dav1d_sgr_params.0[idx as usize][0]),
                    s1: u32::from(dav1d_sgr_params.0[idx as usize][1]),
                    w0: -16,
                    w1: 96,
                }
            );
        }
    }

    #[test]
    fn lr_sbrow_splits_stripes_and_edges_correctly_across_units() {
        struct MockLrBackend {
            mask: Vec<[[RestorationUnit; 4]; 3]>,
            stripes: Vec<(usize, isize, i32, isize, i32, i32, LrEdgeFlags)>,
        }

        impl LrBackend<u8> for MockLrBackend {
            fn lr_unit(&self, sb: usize, plane: usize, unit: usize) -> RestorationUnit {
                self.mask[sb][plane][unit]
            }

            fn backup_4xu(
                &self,
                _plane: usize,
                _row_offset: isize,
                _x_offset: isize,
                dst: &mut [[u8; 4]],
            ) {
                for row in dst.iter_mut() {
                    *row = [1, 2, 3, 4];
                }
            }

            fn apply_stripe(
                &mut self,
                plane: usize,
                p_row_offset: isize,
                x: i32,
                _left: &[[u8; 4]],
                lpf_row_offset: isize,
                unit_w: i32,
                stripe_h: i32,
                _params: LrFilterParams,
                edges: LrEdgeFlags,
            ) {
                self.stripes.push((
                    plane,
                    p_row_offset,
                    x,
                    lpf_row_offset,
                    unit_w,
                    stripe_h,
                    edges,
                ));
            }
        }

        let wiener_unit = RestorationUnit::Wiener {
            filter_h: [0, 0, 0],
            filter_v: [0, 0, 0],
        };
        let mut mask = vec![[[RestorationUnit::None; 4]; 3]; 4];
        // Two 64-pixel-wide units in a 128x128 frame on Y plane.
        mask[0][0][0] = wiener_unit;
        mask[0][0][1] = wiener_unit;

        let cfg = LrSbrowConfig {
            restore_planes: LR_RESTORE_Y as i32,
            layout: DAV1D_PIXEL_LAYOUT_I420,
            w: 128,
            h: 128,
            sbh: 1,
            sr_sb128w: 1,
            sb128: true,
            have_tt: true,
            unit_size_log2: [6, 6], // 64px units
        };

        let mut backend = MockLrBackend {
            mask,
            stripes: Vec::new(),
        };
        lr_sbrow(&cfg, &mut backend, 0);

        // 128-tall frame splits into 3 stripes per unit: h=56 (y=0), h=64 (y=56), h=8 (y=120).
        // 2 units * 3 stripes = 6 stripe dispatches.
        assert_eq!(backend.stripes.len(), 6);
        // Unit 0, stripe 0: y=0, lpf_row=-4 (have_tt, sby=0), h=56, RIGHT | BOTTOM
        assert_eq!(
            backend.stripes[0],
            (0, 0, 0, -4, 64, 56, LR_HAVE_RIGHT | LR_HAVE_BOTTOM)
        );
        // Unit 0, stripe 1: y=56, lpf_row=0, h=64, TOP | RIGHT | BOTTOM
        assert_eq!(
            backend.stripes[1],
            (
                0,
                56,
                0,
                0,
                64,
                64,
                LR_HAVE_TOP | LR_HAVE_RIGHT | LR_HAVE_BOTTOM
            )
        );
        // Unit 0, stripe 2: y=120, lpf_row=4, h=8, TOP | RIGHT (bottom edge of frame)
        assert_eq!(
            backend.stripes[2],
            (0, 120, 0, 4, 64, 8, LR_HAVE_TOP | LR_HAVE_RIGHT)
        );
        // Unit 1, stripe 0: x=64, unit_w=64, LEFT | BOTTOM
        assert_eq!(
            backend.stripes[3],
            (0, 0, 64, -4, 64, 56, LR_HAVE_LEFT | LR_HAVE_BOTTOM)
        );
        // Unit 1, stripe 2: x=64, unit_w=64, TOP | LEFT
        assert_eq!(
            backend.stripes[5],
            (0, 120, 64, 4, 64, 8, LR_HAVE_TOP | LR_HAVE_LEFT)
        );
    }
}
