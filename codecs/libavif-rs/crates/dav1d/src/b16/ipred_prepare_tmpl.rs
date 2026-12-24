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

//! C entry point of upstream's `src/ipred_prepare_tmpl.c` for 10-bit and 12-bit content.

use crate::intra_neighbors::{prepare, Block, Plane};
pub use crate::intra_neighbors::{EdgeFlags, IntraPredMode};
use core::ffi::c_int;

/// Writes the neighbors that the predictor of the coded `mode` reads around
/// `topleft_out` and returns this predictor. `angle` is the coded angle delta
/// on input and the angle in degrees on output.
///
/// `x`, `y`, the tile end `w` and `h`, and the block size `tw` and `th` are in
/// units of four samples; `stride` is in bytes.
///
/// # Safety
/// - `tw` and `th` must be positive.
/// - `dst` must point to the first sample of the block in its plane. The
///   neighbors that `have_left`, `have_top`, and `edge_flags` declare as
///   available must be readable up to the tile end.
/// - `prefilter_toplevel_sb_edge` must be null or point to a row that starts at
///   the left picture edge and is readable at the neighbors above the block.
/// - `topleft_out` must not overlap the plane and must be writable for the
///   edges that the returned predictor reads: `4 * th` samples before it and
///   `4 * tw` after it, and twice as many on the side that a directional
///   predictor extends. It may be uninitialized.
/// - `angle` must be valid for reads and writes and must not overlap the plane
///   or the output.
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_dav1d_prepare_intra_edges_16bpc"
)]
pub unsafe extern "C" fn dav1d_prepare_intra_edges_16bpc(
    x: c_int,
    have_left: c_int,
    y: c_int,
    have_top: c_int,
    w: c_int,
    h: c_int,
    edge_flags: EdgeFlags,
    dst: *const u16,
    stride: isize,
    prefilter_toplevel_sb_edge: *const u16,
    mode: IntraPredMode,
    angle: *mut c_int,
    tw: c_int,
    th: c_int,
    filter_edge: c_int,
    topleft_out: *mut u16,
    bitdepth_max: c_int,
) -> IntraPredMode {
    let block = Block {
        x,
        y,
        tile_width: w,
        tile_height: h,
        width: tw,
        height: th,
        have_left: have_left != 0,
        have_top: have_top != 0,
        edge_flags,
    };
    assert!(stride % 2 == 0, "odd stride of a 16-bit plane");
    let plane = Plane {
        dst,
        stride: stride / 2,
        prefilter_top: prefilter_toplevel_sb_edge,
        mid_gray: (bitdepth_max + 1) / 2,
    };
    // SAFETY: the caller upholds the contract of `prepare`.
    unsafe {
        prepare(
            block,
            plane,
            mode,
            &mut *angle,
            filter_edge != 0,
            topleft_out,
        )
    }
}
