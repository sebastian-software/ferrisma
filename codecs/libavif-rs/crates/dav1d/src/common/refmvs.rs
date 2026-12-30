/*
 * Copyright © 2020, VideoLAN and dav1d authors
 * Copyright © 2020, Two Orioles, LLC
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

// Ported from upstream/dav1d/src/refmvs.c and src/refmvs.h.

#![forbid(unsafe_code)]

use core::mem;
#[cfg(feature = "port-test-bridges")]
use core::mem::MaybeUninit;
use core::ptr;
use core::sync::atomic::{AtomicU32, AtomicU8, Ordering};

use crate::common::r#ref::Dav1dRef;
use crate::common::tables::dav1d_block_dimensions;
use crate::platform::fault_fails;
use crate::types::*;

/// Out-of-memory error code matching `-ENOMEM`.
const OUT_OF_MEMORY: i32 = -libc::ENOMEM;

/// Sentinel stored in [`RefMvsTile::r_row_offsets`] for unused row slots (`off + 1`, `off + 3`).
///
/// Chosen as `isize::MAX as usize` rather than `usize::MAX` so `INVALID_ROW + bx4` can never
/// wrap around to a small valid index in release builds and always fails bounds checks if reached.
const INVALID_ROW: usize = isize::MAX as usize;

/// Number of 12-byte [`AtomicRefmvsBlock`] entries per 64-byte-aligned chunk (`16 * 12 = 192 = 3 * 64`).
const BLOCKS_PER_CHUNK: usize = 16;

/// Packed byte size of [`refmvs_temporal_block`] in pooled `Dav1dRef` buffers.
const TEMPORAL_BLOCK_BYTES: usize = mem::size_of::<refmvs_temporal_block>();

const _: () = assert!(TEMPORAL_BLOCK_BYTES == 5);

/// Interior-mutable, layout-identical cell for a single [`refmvs_block`] (12 bytes, align 4).
///
/// Storing `[AtomicU32; 3]` makes `&RefMvsBlockBuf` `Send + Sync` and legally interior-mutable
/// across disjoint tile columns when multiple worker threads decode the same tile row concurrently.
#[repr(C, align(4))]
struct AtomicRefmvsBlock([AtomicU32; 3]);

impl AtomicRefmvsBlock {
    #[inline]
    fn zeroed() -> Self {
        Self([const { AtomicU32::new(0) }; 3])
    }

    #[inline]
    fn load(&self) -> refmvs_block {
        refmvs_block::from_u32_words([
            self.0[0].load(Ordering::Relaxed),
            self.0[1].load(Ordering::Relaxed),
            self.0[2].load(Ordering::Relaxed),
        ])
    }

    #[inline]
    fn store(&self, block: refmvs_block) {
        let [w0, w1, w2] = block.to_u32_words();
        self.0[0].store(w0, Ordering::Relaxed);
        self.0[1].store(w1, Ordering::Relaxed);
        self.0[2].store(w2, Ordering::Relaxed);
    }
}

/// 64-byte-aligned group of 16 contiguous [`AtomicRefmvsBlock`] cells with zero padding.
#[repr(C, align(64))]
struct RefmvsBlockChunk([AtomicRefmvsBlock; BLOCKS_PER_CHUNK]);

impl RefmvsBlockChunk {
    #[inline]
    fn zeroed() -> Self {
        Self(core::array::from_fn(|_| AtomicRefmvsBlock::zeroed()))
    }
}

const _: () = assert!(
    mem::size_of::<AtomicRefmvsBlock>() == mem::size_of::<refmvs_block>()
        && mem::align_of::<AtomicRefmvsBlock>() == mem::align_of::<refmvs_block>()
        && mem::size_of::<RefmvsBlockChunk>() == BLOCKS_PER_CHUNK * mem::size_of::<refmvs_block>()
        && mem::align_of::<RefmvsBlockChunk>() == 64
);

/// Owned, 64-byte-aligned, interior-mutable grid of [`refmvs_block`] entries.
pub(crate) struct RefMvsBlockBuf {
    chunks: Vec<RefmvsBlockChunk>,
}

impl RefMvsBlockBuf {
    pub(crate) const fn new() -> Self {
        Self { chunks: Vec::new() }
    }

    fn try_alloc_zeroed(block_count: usize) -> Option<Self> {
        let chunk_count = block_count.checked_add(BLOCKS_PER_CHUNK - 1)? / BLOCKS_PER_CHUNK;
        let mut chunks = Vec::new();
        chunks.try_reserve_exact(chunk_count).ok()?;
        chunks.resize_with(chunk_count, RefmvsBlockChunk::zeroed);
        Some(Self { chunks })
    }

    #[inline]
    fn load(&self, index: usize) -> refmvs_block {
        self.chunks[index >> 4].0[index & (BLOCKS_PER_CHUNK - 1)].load()
    }

    #[inline]
    fn store(&self, index: usize, block: refmvs_block) {
        self.chunks[index >> 4].0[index & (BLOCKS_PER_CHUNK - 1)].store(block);
    }

    /// Returns a raw `*mut refmvs_block` pointing to `offset` with interior-mutable provenance
    /// over the entire allocation, for callers not yet rewritten to safe slices.
    #[inline]
    fn row_raw_ptr(&self, offset: usize) -> *mut refmvs_block {
        debug_assert!(offset <= self.chunks.len() * BLOCKS_PER_CHUNK);
        self.chunks
            .as_slice()
            .as_ptr()
            .cast::<refmvs_block>()
            .cast_mut()
            .wrapping_add(offset)
    }
}

/// Interior-mutable cell for projected temporal MVs (`rf.rp_proj`).
pub(crate) struct AtomicTemporalBlock {
    mv: AtomicU32,
    ref_0: AtomicU8,
}

impl AtomicTemporalBlock {
    #[inline]
    fn zeroed() -> Self {
        Self {
            mv: AtomicU32::new(0),
            ref_0: AtomicU8::new(0),
        }
    }

    #[inline]
    fn load(&self) -> refmvs_temporal_block {
        refmvs_temporal_block {
            mv: mv::from_n(self.mv.load(Ordering::Relaxed)),
            ref_0: self.ref_0.load(Ordering::Relaxed),
        }
    }

    #[inline]
    fn store(&self, mv_val: mv, ref_val: u8) {
        self.mv.store(mv_val.to_n(), Ordering::Relaxed);
        self.ref_0.store(ref_val, Ordering::Relaxed);
    }

    #[inline]
    fn set_invalid(&self) {
        self.mv.store(INVALID_MV, Ordering::Relaxed);
    }
}

/// Per-frame motion vector reference tracking state (`refmvs_frame`).
pub(crate) struct RefMvsFrame {
    pub iw4: i32,
    pub ih4: i32,
    pub iw8: i32,
    pub ih8: i32,
    pub sbsz: i32,
    pub use_ref_frame_mvs: bool,
    pub sign_bias: [u8; 7],
    pub mfmv_sign: [u8; 7],
    pub pocdiff: [i8; 7],
    pub mfmv_ref: [u8; 3],
    pub mfmv_ref2cur: [i8; 3],
    pub mfmv_ref2ref: [[u8; 7]; 3],
    pub n_mfmvs: usize,
    pub n_blocks: i32,
    pub rp_stride: usize,
    pub n_tile_threads: i32,
    r: RefMvsBlockBuf,
    rp_proj: Vec<AtomicTemporalBlock>,
}

impl RefMvsFrame {
    pub(crate) const fn new() -> Self {
        Self {
            iw4: 0,
            ih4: 0,
            iw8: 0,
            ih8: 0,
            sbsz: 0,
            use_ref_frame_mvs: false,
            sign_bias: [0; 7],
            mfmv_sign: [0; 7],
            pocdiff: [0; 7],
            mfmv_ref: [0; 3],
            mfmv_ref2cur: [0; 3],
            mfmv_ref2ref: [[0; 7]; 3],
            n_mfmvs: 0,
            n_blocks: 0,
            rp_stride: 0,
            n_tile_threads: 0,
            r: RefMvsBlockBuf::new(),
            rp_proj: Vec::new(),
        }
    }

    /// Loads a single 4x4 block entry from the tile row table using relaxed atomic loads.
    ///
    /// Safe for concurrent tile workers reading above/left neighbors inside their tile.
    #[inline(always)]
    pub(crate) fn load_block(&self, rt: &RefMvsTile, row_slot: usize, bx4: usize) -> refmvs_block {
        let row_off = rt.r_row_offsets[row_slot];
        debug_assert_ne!(row_off, INVALID_ROW);
        self.r.load(row_off + bx4)
    }
}

/// Per-tile/sbrow motion vector reference view (`refmvs_tile`).
#[derive(Copy, Clone)]
pub(crate) struct RefMvsTile {
    /// Raw row pointers kept for `decode.rs` / `recon_dsp.rs` callers until D10.
    pub r: [*mut refmvs_block; 37],
    /// Element offsets into [`RefMvsFrame::r`] corresponding 1-to-1 with [`Self::r`].
    r_row_offsets: [usize; 37],
    /// Base element offset into [`RefMvsFrame::rp_proj`] for this tile row.
    rp_proj_base: usize,
    pub tile_col: refmvs_tile_range,
    pub tile_row: refmvs_tile_range,
}

impl RefMvsTile {
    pub(crate) const EMPTY: Self = Self {
        r: [ptr::null_mut(); 37],
        r_row_offsets: [INVALID_ROW; 37],
        rp_proj_base: 0,
        tile_col: refmvs_tile_range { start: 0, end: 0 },
        tile_row: refmvs_tile_range { start: 0, end: 0 },
    };

    #[inline]
    fn set_row(&mut self, slot: usize, offset: Option<usize>, buf: &RefMvsBlockBuf) {
        match offset {
            Some(off) => {
                self.r_row_offsets[slot] = off;
                self.r[slot] = buf.row_raw_ptr(off);
            }
            None => {
                self.r_row_offsets[slot] = INVALID_ROW;
                self.r[slot] = ptr::null_mut();
            }
        }
    }

    #[inline]
    fn swap_rows(&mut self, a: usize, b: usize) {
        self.r_row_offsets.swap(a, b);
        self.r.swap(a, b);
    }
}

#[inline]
fn apply_sign(v: i32, s: i32) -> i32 {
    if s < 0 {
        v.wrapping_neg()
    } else {
        v
    }
}

#[inline]
fn get_poc_diff(order_hint_n_bits: i32, poc0: i32, poc1: i32) -> i32 {
    if order_hint_n_bits == 0 {
        return 0;
    }
    let mask = 1i32 << (order_hint_n_bits - 1);
    let diff = poc0 - poc1;
    (diff & (mask - 1)) - (diff & mask)
}

#[inline]
fn fix_int_mv_precision(mv_val: &mut mv) {
    let x = mv_val.x() as i32;
    let y = mv_val.y() as i32;
    let nx = ((x - (x >> 15) + 3) as u32 & !7u32) as i16;
    let ny = ((y - (y >> 15) + 3) as u32 & !7u32) as i16;
    *mv_val = mv::yx(ny, nx);
}

#[inline]
fn fix_mv_precision(hdr: &Dav1dFrameHeader, mv_val: &mut mv) {
    if hdr.force_integer_mv != 0 {
        fix_int_mv_precision(mv_val);
    } else if hdr.hp == 0 {
        let x = mv_val.x() as i32;
        let y = mv_val.y() as i32;
        let nx = ((x - (x >> 15)) as u32 & !1u32) as i16;
        let ny = ((y - (y >> 15)) as u32 & !1u32) as i16;
        *mv_val = mv::yx(ny, nx);
    }
}

#[inline]
fn get_gmv_2d(
    gmv: &Dav1dWarpedMotionParams,
    bx4: i32,
    by4: i32,
    bw4: i32,
    bh4: i32,
    hdr: &Dav1dFrameHeader,
) -> mv {
    match gmv.type_0 {
        DAV1D_WM_TYPE_ROT_ZOOM => {
            debug_assert_eq!(gmv.matrix[5], gmv.matrix[2]);
            debug_assert_eq!(gmv.matrix[4], gmv.matrix[3].wrapping_neg());
        }
        DAV1D_WM_TYPE_TRANSLATION => {
            let mut res = mv::yx((gmv.matrix[0] >> 13) as i16, (gmv.matrix[1] >> 13) as i16);
            if hdr.force_integer_mv != 0 {
                fix_int_mv_precision(&mut res);
            }
            return res;
        }
        DAV1D_WM_TYPE_IDENTITY => return mv::ZERO,
        _ => {}
    }

    let x = bx4 * 4 + bw4 * 2 - 1;
    let y = by4 * 4 + bh4 * 2 - 1;
    let xc = gmv.matrix[2]
        .wrapping_sub(1 << 16)
        .wrapping_mul(x)
        .wrapping_add(gmv.matrix[3].wrapping_mul(y))
        .wrapping_add(gmv.matrix[0]);
    let yc = gmv.matrix[5]
        .wrapping_sub(1 << 16)
        .wrapping_mul(y)
        .wrapping_add(gmv.matrix[4].wrapping_mul(x))
        .wrapping_add(gmv.matrix[1]);

    let hp_zero = i32::from(hdr.hp == 0);
    let shift = 16 - (3 - hp_zero);
    let round = (1i32 << shift) >> 1;
    let mut res = mv::yx(
        apply_sign(
            (yc.wrapping_abs().wrapping_add(round) >> shift) << hp_zero,
            yc,
        ) as i16,
        apply_sign(
            (xc.wrapping_abs().wrapping_add(round) >> shift) << hp_zero,
            xc,
        ) as i16,
    );
    if hdr.force_integer_mv != 0 {
        fix_int_mv_precision(&mut res);
    }
    res
}

#[allow(clippy::too_many_arguments)]
fn add_spatial_candidate(
    mvstack: &mut [refmvs_candidate; 8],
    cnt: &mut usize,
    weight: i32,
    b: &refmvs_block,
    ref_0: refmvs_refpair,
    gmv: &[mv; 2],
    have_newmv_match: &mut i32,
    have_refmv_match: &mut i32,
) {
    let b_mv = b.mv;
    if b_mv.mv[0].to_n() == INVALID_MV {
        return;
    }

    let b_ref = b.ref_0;
    let is_global = (b.mf & 1) != 0;

    if ref_0.ref_0[1] == -1 {
        for n in 0..2 {
            if b_ref.ref_0[n] == ref_0.ref_0[0] {
                let cand_mv = if is_global && gmv[0].to_n() != INVALID_MV {
                    gmv[0]
                } else {
                    b_mv.mv[n]
                };
                *have_refmv_match = 1;
                *have_newmv_match |= (b.mf as i32) >> 1;

                let last = *cnt;
                for cand in &mut mvstack[..last] {
                    if cand.mv.mv[0] == cand_mv {
                        cand.weight += weight;
                        return;
                    }
                }
                if last < 8 {
                    mvstack[last].mv.mv[0] = cand_mv;
                    mvstack[last].weight = weight;
                    *cnt = last + 1;
                }
                return;
            }
        }
    } else if b_ref == ref_0 {
        let cand_mv = refmvs_mvpair {
            mv: [
                if is_global && gmv[0].to_n() != INVALID_MV {
                    gmv[0]
                } else {
                    b_mv.mv[0]
                },
                if is_global && gmv[1].to_n() != INVALID_MV {
                    gmv[1]
                } else {
                    b_mv.mv[1]
                },
            ],
        };
        *have_refmv_match = 1;
        *have_newmv_match |= (b.mf as i32) >> 1;

        let last = *cnt;
        for cand in &mut mvstack[..last] {
            if cand.mv == cand_mv {
                cand.weight += weight;
                return;
            }
        }
        if last < 8 {
            mvstack[last].mv = cand_mv;
            mvstack[last].weight = weight;
            *cnt = last + 1;
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn scan_row(
    mvstack: &mut [refmvs_candidate; 8],
    cnt: &mut usize,
    ref_0: refmvs_refpair,
    gmv: &[mv; 2],
    r_buf: &RefMvsBlockBuf,
    row_base: usize,
    bw4: i32,
    w4: i32,
    max_rows: i32,
    step: i32,
    have_newmv_match: &mut i32,
    have_refmv_match: &mut i32,
) -> u32 {
    let mut cand_b = r_buf.load(row_base);
    let first_cand_b_dim = dav1d_block_dimensions[cand_b.bs as usize];
    let mut cand_bw4 = first_cand_b_dim[0] as i32;
    let mut len = step.max(bw4.min(cand_bw4));

    if bw4 <= cand_bw4 {
        let weight = if bw4 == 1 {
            2
        } else {
            2.max((2 * max_rows).min(first_cand_b_dim[1] as i32))
        };
        add_spatial_candidate(
            mvstack,
            cnt,
            len * weight,
            &cand_b,
            ref_0,
            gmv,
            have_newmv_match,
            have_refmv_match,
        );
        return (weight >> 1) as u32;
    }

    let mut x = 0i32;
    loop {
        add_spatial_candidate(
            mvstack,
            cnt,
            len * 2,
            &cand_b,
            ref_0,
            gmv,
            have_newmv_match,
            have_refmv_match,
        );
        x += len;
        if x >= w4 {
            return 1;
        }
        cand_b = r_buf.load(row_base + x as usize);
        cand_bw4 = dav1d_block_dimensions[cand_b.bs as usize][0] as i32;
        debug_assert!(cand_bw4 < bw4);
        len = step.max(cand_bw4);
    }
}

#[allow(clippy::too_many_arguments)]
fn scan_col(
    mvstack: &mut [refmvs_candidate; 8],
    cnt: &mut usize,
    ref_0: refmvs_refpair,
    gmv: &[mv; 2],
    r_buf: &RefMvsBlockBuf,
    row_offsets: &[usize],
    bh4: i32,
    h4: i32,
    bx4: usize,
    max_cols: i32,
    step: i32,
    have_newmv_match: &mut i32,
    have_refmv_match: &mut i32,
) -> u32 {
    let mut cand_b = r_buf.load(row_offsets[0] + bx4);
    let first_cand_b_dim = dav1d_block_dimensions[cand_b.bs as usize];
    let mut cand_bh4 = first_cand_b_dim[1] as i32;
    let mut len = step.max(bh4.min(cand_bh4));

    if bh4 <= cand_bh4 {
        let weight = if bh4 == 1 {
            2
        } else {
            2.max((2 * max_cols).min(first_cand_b_dim[0] as i32))
        };
        add_spatial_candidate(
            mvstack,
            cnt,
            len * weight,
            &cand_b,
            ref_0,
            gmv,
            have_newmv_match,
            have_refmv_match,
        );
        return (weight >> 1) as u32;
    }

    let mut y = 0i32;
    loop {
        add_spatial_candidate(
            mvstack,
            cnt,
            len * 2,
            &cand_b,
            ref_0,
            gmv,
            have_newmv_match,
            have_refmv_match,
        );
        y += len;
        if y >= h4 {
            return 1;
        }
        cand_b = r_buf.load(row_offsets[y as usize] + bx4);
        cand_bh4 = dav1d_block_dimensions[cand_b.bs as usize][1] as i32;
        debug_assert!(cand_bh4 < bh4);
        len = step.max(cand_bh4);
    }
}

#[inline]
fn mv_projection(mv_val: mv, num: i32, den: i32) -> mv {
    const DIV_MULT: [u16; 32] = [
        0, 16384, 8192, 5461, 4096, 3276, 2730, 2340, 2048, 1820, 1638, 1489, 1365, 1260, 1170,
        1092, 1024, 963, 910, 862, 819, 780, 744, 712, 682, 655, 630, 606, 585, 564, 546, 528,
    ];
    debug_assert!(den > 0 && den < 32);
    debug_assert!(num > -32 && num < 32);
    let frac = num * DIV_MULT[den as usize] as i32;
    let y = (mv_val.y() as i32).wrapping_mul(frac);
    let x = (mv_val.x() as i32).wrapping_mul(frac);
    // Round to nearest (ties away from zero) and clamp to [-0x3fff, 0x3fff].
    mv::yx(
        (y.wrapping_add(8192).wrapping_add(y >> 31) >> 14).clamp(-0x3fff, 0x3fff) as i16,
        (x.wrapping_add(8192).wrapping_add(x >> 31) >> 14).clamp(-0x3fff, 0x3fff) as i16,
    )
}

#[allow(clippy::too_many_arguments)]
fn add_temporal_candidate(
    rf: &RefMvsFrame,
    frm_hdr: &Dav1dFrameHeader,
    mvstack: &mut [refmvs_candidate; 8],
    cnt: &mut usize,
    rb: refmvs_temporal_block,
    ref_0: refmvs_refpair,
    globalmv_ctx: Option<&mut i32>,
    gmv0: mv,
) {
    let rb_mv = rb.mv;
    if rb_mv.to_n() == INVALID_MV {
        return;
    }

    let mut mv0 = mv_projection(
        rb_mv,
        rf.pocdiff[(ref_0.ref_0[0] as i32 - 1) as usize] as i32,
        rb.ref_0 as i32,
    );
    fix_mv_precision(frm_hdr, &mut mv0);

    let last = *cnt;
    if ref_0.ref_0[1] == -1 {
        if let Some(gctx) = globalmv_ctx {
            *gctx = i32::from(
                ((mv0.x() as i32 - gmv0.x() as i32).abs()
                    | (mv0.y() as i32 - gmv0.y() as i32).abs())
                    >= 16,
            );
        }
        for cand in &mut mvstack[..last] {
            if cand.mv.mv[0] == mv0 {
                cand.weight += 2;
                return;
            }
        }
        if last < 8 {
            mvstack[last].mv.mv[0] = mv0;
            mvstack[last].weight = 2;
            *cnt = last + 1;
        }
    } else {
        let mut mv1 = mv_projection(
            rb_mv,
            rf.pocdiff[(ref_0.ref_0[1] as i32 - 1) as usize] as i32,
            rb.ref_0 as i32,
        );
        fix_mv_precision(frm_hdr, &mut mv1);
        let mvp = refmvs_mvpair { mv: [mv0, mv1] };
        for cand in &mut mvstack[..last] {
            if cand.mv == mvp {
                cand.weight += 2;
                return;
            }
        }
        if last < 8 {
            mvstack[last].mv = mvp;
            mvstack[last].weight = 2;
            *cnt = last + 1;
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn add_compound_extended_candidate(
    same: &mut [refmvs_candidate],
    diff: &mut [refmvs_candidate],
    same_count: &mut [usize; 2],
    diff_count: &mut [usize; 2],
    cand_b: &refmvs_block,
    sign0: i32,
    sign1: i32,
    ref_0: refmvs_refpair,
    sign_bias: &[u8; 7],
) {
    let cand_refs = cand_b.ref_0.ref_0;
    let cand_mvs = cand_b.mv.mv;

    for n in 0..2 {
        let cand_ref = cand_refs[n] as i32;
        if cand_ref <= 0 {
            break;
        }
        let mut cand_mv = cand_mvs[n];
        let bias = sign_bias[(cand_ref - 1) as usize] as i32;
        if cand_ref == ref_0.ref_0[0] as i32 {
            if same_count[0] < 2 {
                same[same_count[0]].mv.mv[0] = cand_mv;
                same_count[0] += 1;
            }
            if diff_count[1] < 2 {
                if (sign1 ^ bias) != 0 {
                    cand_mv = mv::yx(cand_mv.y().wrapping_neg(), cand_mv.x().wrapping_neg());
                }
                diff[diff_count[1]].mv.mv[1] = cand_mv;
                diff_count[1] += 1;
            }
        } else if cand_ref == ref_0.ref_0[1] as i32 {
            if same_count[1] < 2 {
                same[same_count[1]].mv.mv[1] = cand_mv;
                same_count[1] += 1;
            }
            if diff_count[0] < 2 {
                if (sign0 ^ bias) != 0 {
                    cand_mv = mv::yx(cand_mv.y().wrapping_neg(), cand_mv.x().wrapping_neg());
                }
                diff[diff_count[0]].mv.mv[0] = cand_mv;
                diff_count[0] += 1;
            }
        } else {
            let i_cand_mv = mv::yx(cand_mv.y().wrapping_neg(), cand_mv.x().wrapping_neg());
            if diff_count[0] < 2 {
                diff[diff_count[0]].mv.mv[0] = if (sign0 ^ bias) != 0 {
                    i_cand_mv
                } else {
                    cand_mv
                };
                diff_count[0] += 1;
            }
            if diff_count[1] < 2 {
                diff[diff_count[1]].mv.mv[1] = if (sign1 ^ bias) != 0 {
                    i_cand_mv
                } else {
                    cand_mv
                };
                diff_count[1] += 1;
            }
        }
    }
}

fn add_single_extended_candidate(
    mvstack: &mut [refmvs_candidate; 8],
    cnt: &mut usize,
    cand_b: &refmvs_block,
    sign: i32,
    sign_bias: &[u8; 7],
) {
    let cand_refs = cand_b.ref_0.ref_0;
    let cand_mvs = cand_b.mv.mv;

    for n in 0..2 {
        let cand_ref = cand_refs[n] as i32;
        if cand_ref <= 0 {
            break;
        }
        let mut cand_mv = cand_mvs[n];
        if (sign ^ sign_bias[(cand_ref - 1) as usize] as i32) != 0 {
            cand_mv = mv::yx(cand_mv.y().wrapping_neg(), cand_mv.x().wrapping_neg());
        }
        let last = *cnt;
        if mvstack[..last].iter().any(|c| c.mv.mv[0] == cand_mv) {
            continue;
        }
        mvstack[last].mv.mv[0] = cand_mv;
        mvstack[last].weight = 2;
        *cnt = last + 1;
    }
}

/// Stable descending sort by candidate weight (matches upstream dav1d's bubble sort).
#[inline]
fn sort_candidates_desc(slice: &mut [refmvs_candidate]) {
    let mut len = slice.len();
    while len != 0 {
        let mut last = 0;
        for n in 1..len {
            if slice[n - 1].weight < slice[n].weight {
                slice.swap(n - 1, n);
                last = n;
            }
        }
        len = last;
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn dav1d_refmvs_find(
    rf: &RefMvsFrame,
    frm_hdr: &Dav1dFrameHeader,
    rt: &RefMvsTile,
    mvstack: &mut [refmvs_candidate; 8],
    cnt_out: &mut i32,
    ctx_out: &mut i32,
    ref_0: refmvs_refpair,
    bs: BlockSize,
    edge_flags: EdgeFlags,
    by4: i32,
    bx4: i32,
) {
    let b_dim = dav1d_block_dimensions[bs as usize];
    let bw4 = b_dim[0] as i32;
    let w4 = bw4.min(16).min(rt.tile_col.end - bx4);
    let bh4 = b_dim[1] as i32;
    let h4 = bh4.min(16).min(rt.tile_row.end - by4);
    let mut gmv = [mv::ZERO; 2];
    let mut tgmv = [mv::ZERO; 2];
    let mut cnt = 0usize;

    debug_assert!(
        ref_0.ref_0[0] >= 0 && ref_0.ref_0[0] <= 8 && ref_0.ref_0[1] >= -1 && ref_0.ref_0[1] <= 8
    );

    if ref_0.ref_0[0] > 0 {
        let ref_idx = (ref_0.ref_0[0] - 1) as usize;
        tgmv[0] = get_gmv_2d(&frm_hdr.gmv[ref_idx], bx4, by4, bw4, bh4, frm_hdr);
        gmv[0] = if frm_hdr.gmv[ref_idx].type_0 > DAV1D_WM_TYPE_TRANSLATION {
            tgmv[0]
        } else {
            mv::INVALID
        };
    } else {
        tgmv[0] = mv::ZERO;
        gmv[0] = mv::INVALID;
    }

    if ref_0.ref_0[1] > 0 {
        let ref_idx = (ref_0.ref_0[1] - 1) as usize;
        tgmv[1] = get_gmv_2d(&frm_hdr.gmv[ref_idx], bx4, by4, bw4, bh4, frm_hdr);
        gmv[1] = if frm_hdr.gmv[ref_idx].type_0 > DAV1D_WM_TYPE_TRANSLATION {
            tgmv[1]
        } else {
            mv::INVALID
        };
    }

    let mut have_newmv = 0i32;
    let mut have_col_mvs = 0i32;
    let mut have_row_mvs = 0i32;
    let by_idx = (by4 & 31) as usize + 5;

    // Scan the first above row.
    let mut max_rows = 0u32;
    let mut n_rows = u32::MAX;
    let mut b_top_base = 0usize;
    if by4 > rt.tile_row.start {
        max_rows = ((by4 - rt.tile_row.start + 1) >> 1).min(2 + i32::from(bh4 > 1)) as u32;
        b_top_base = rt.r_row_offsets[by_idx - 1] + bx4 as usize;
        n_rows = scan_row(
            mvstack,
            &mut cnt,
            ref_0,
            &gmv,
            &rf.r,
            b_top_base,
            bw4,
            w4,
            max_rows as i32,
            if bw4 >= 16 { 4 } else { 1 },
            &mut have_newmv,
            &mut have_row_mvs,
        );
    }

    // Scan the first left column.
    let mut max_cols = 0u32;
    let mut n_cols = u32::MAX;
    if bx4 > rt.tile_col.start {
        max_cols = ((bx4 - rt.tile_col.start + 1) >> 1).min(2 + i32::from(bw4 > 1)) as u32;
        n_cols = scan_col(
            mvstack,
            &mut cnt,
            ref_0,
            &gmv,
            &rf.r,
            &rt.r_row_offsets[by_idx..],
            bh4,
            h4,
            (bx4 - 1) as usize,
            max_cols as i32,
            if bh4 >= 16 { 4 } else { 1 },
            &mut have_newmv,
            &mut have_col_mvs,
        );
    }

    // Check top-right neighbor.
    if n_rows != u32::MAX
        && (edge_flags & EDGE_I444_TOP_HAS_RIGHT) != 0
        && bw4.max(bh4) <= 16
        && bw4 + bx4 < rt.tile_col.end
    {
        let cand_b = rf.r.load(b_top_base + bw4 as usize);
        add_spatial_candidate(
            mvstack,
            &mut cnt,
            4,
            &cand_b,
            ref_0,
            &gmv,
            &mut have_newmv,
            &mut have_row_mvs,
        );
    }

    let nearest_match = have_col_mvs + have_row_mvs;
    let nearest_cnt = cnt;
    for cand in &mut mvstack[..nearest_cnt] {
        cand.weight += 640;
    }

    // Temporal motion vector candidates.
    let mut globalmv_ctx = frm_hdr.use_ref_frame_mvs as i32;
    if rf.use_ref_frame_mvs {
        let stride = rf.rp_stride;
        let by8 = by4 >> 1;
        let bx8 = bx4 >> 1;
        let rbi_base = rt.rp_proj_base + ((by8 & 15) as usize) * stride + bx8 as usize;
        let mut rb_base = rbi_base;
        let step_h = if bw4 >= 16 { 2 } else { 1 };
        let step_v = if bh4 >= 16 { 2 } else { 1 };
        let w8 = ((w4 + 1) >> 1).min(8);
        let h8 = ((h4 + 1) >> 1).min(8);

        let mut y = 0;
        while y < h8 {
            let mut x = 0;
            while x < w8 {
                let gctx = if (x | y) == 0 {
                    Some(&mut globalmv_ctx)
                } else {
                    None
                };
                add_temporal_candidate(
                    rf,
                    frm_hdr,
                    mvstack,
                    &mut cnt,
                    rf.rp_proj[rb_base + x as usize].load(),
                    ref_0,
                    gctx,
                    tgmv[0],
                );
                x += step_h;
            }
            rb_base += stride * step_v as usize;
            y += step_v;
        }

        if bw4.min(bh4) >= 2 && bw4.max(bh4) < 16 {
            let bh8 = bh4 >> 1;
            let bw8 = bw4 >> 1;
            let rb_bottom = rbi_base + (bh8 as usize) * stride;
            let row_limit = (rt.tile_row.end >> 1).min((by8 & !7) + 8);
            let has_bottom = by8 + bh8 < row_limit;
            if has_bottom && bx8 > (rt.tile_col.start >> 1).max(bx8 & !7) {
                add_temporal_candidate(
                    rf,
                    frm_hdr,
                    mvstack,
                    &mut cnt,
                    rf.rp_proj[rb_bottom - 1].load(),
                    ref_0,
                    None,
                    mv::ZERO,
                );
            }
            if bx8 + bw8 < (rt.tile_col.end >> 1).min((bx8 & !7) + 8) {
                if has_bottom {
                    add_temporal_candidate(
                        rf,
                        frm_hdr,
                        mvstack,
                        &mut cnt,
                        rf.rp_proj[rb_bottom + bw8 as usize].load(),
                        ref_0,
                        None,
                        mv::ZERO,
                    );
                }
                if by8 + bh8 - 1 < row_limit {
                    add_temporal_candidate(
                        rf,
                        frm_hdr,
                        mvstack,
                        &mut cnt,
                        rf.rp_proj[rb_bottom + bw8 as usize - stride].load(),
                        ref_0,
                        None,
                        mv::ZERO,
                    );
                }
            }
        }
    }
    debug_assert!(cnt <= 8);

    // Top-left and outer spatial rows/columns.
    let mut have_dummy_newmv_match = 0i32;
    if (n_rows | n_cols) != u32::MAX {
        let cand_b = rf.r.load(b_top_base - 1);
        add_spatial_candidate(
            mvstack,
            &mut cnt,
            4,
            &cand_b,
            ref_0,
            &gmv,
            &mut have_dummy_newmv_match,
            &mut have_row_mvs,
        );
    }

    for n in 2..=3i32 {
        let nu = n as u32;
        if nu > n_rows && nu <= max_rows {
            let row_slot = ((((by4 & 31) - 2 * n + 1) | 1) + 5) as usize;
            let row_base = rt.r_row_offsets[row_slot] + (bx4 | 1) as usize;
            n_rows = n_rows.wrapping_add(scan_row(
                mvstack,
                &mut cnt,
                ref_0,
                &gmv,
                &rf.r,
                row_base,
                bw4,
                w4,
                (1 + max_rows - nu) as i32,
                if bw4 >= 16 { 4 } else { 2 },
                &mut have_dummy_newmv_match,
                &mut have_row_mvs,
            ));
        }
        if nu > n_cols && nu <= max_cols {
            let col_row_slot = (((by4 & 31) | 1) + 5) as usize;
            let col_x = ((bx4 - n * 2 + 1) | 1) as usize;
            n_cols = n_cols.wrapping_add(scan_col(
                mvstack,
                &mut cnt,
                ref_0,
                &gmv,
                &rf.r,
                &rt.r_row_offsets[col_row_slot..],
                bh4,
                h4,
                col_x,
                (1 + max_cols - nu) as i32,
                if bh4 >= 16 { 4 } else { 2 },
                &mut have_dummy_newmv_match,
                &mut have_col_mvs,
            ));
        }
    }
    debug_assert!(cnt <= 8);

    let ref_match_count = have_col_mvs + have_row_mvs;
    let (refmv_ctx, newmv_ctx) = match nearest_match {
        0 => (2.min(ref_match_count), i32::from(ref_match_count > 0)),
        1 => ((ref_match_count * 3).min(4), 3 - have_newmv),
        2 => (5, 5 - have_newmv),
        _ => (0, 0),
    };

    // Sort nearest and remaining candidates in descending order of weight.
    sort_candidates_desc(&mut mvstack[..nearest_cnt]);
    sort_candidates_desc(&mut mvstack[nearest_cnt..cnt]);

    if ref_0.ref_0[1] > 0 {
        if cnt < 2 {
            let sign0 = rf.sign_bias[(ref_0.ref_0[0] - 1) as usize] as i32;
            let sign1 = rf.sign_bias[(ref_0.ref_0[1] - 1) as usize] as i32;
            let sz4 = w4.min(h4);
            let (same, diff) = mvstack[cnt..cnt + 4].split_at_mut(2);
            let mut same_count = [0usize; 2];
            let mut diff_count = [0usize; 2];

            if n_rows != u32::MAX {
                let mut x = 0i32;
                while x < sz4 {
                    let cand_b = rf.r.load(b_top_base + x as usize);
                    add_compound_extended_candidate(
                        same,
                        diff,
                        &mut same_count,
                        &mut diff_count,
                        &cand_b,
                        sign0,
                        sign1,
                        ref_0,
                        &rf.sign_bias,
                    );
                    x += dav1d_block_dimensions[cand_b.bs as usize][0] as i32;
                }
            }
            if n_cols != u32::MAX {
                let col_x = (bx4 - 1) as usize;
                let mut y = 0i32;
                while y < sz4 {
                    let cand_b = rf.r.load(rt.r_row_offsets[by_idx + y as usize] + col_x);
                    add_compound_extended_candidate(
                        same,
                        diff,
                        &mut same_count,
                        &mut diff_count,
                        &cand_b,
                        sign0,
                        sign1,
                        ref_0,
                        &rf.sign_bias,
                    );
                    y += dav1d_block_dimensions[cand_b.bs as usize][1] as i32;
                }
            }

            for n in 0..2 {
                let mut m = same_count[n];
                if m >= 2 {
                    continue;
                }
                let l = diff_count[n];
                if l != 0 {
                    same[m].mv.mv[n] = diff[0].mv.mv[n];
                    m += 1;
                    if m == 2 {
                        continue;
                    }
                    if l == 2 {
                        same[1].mv.mv[n] = diff[1].mv.mv[n];
                        continue;
                    }
                }
                while m < 2 {
                    same[m].mv.mv[n] = tgmv[n];
                    m += 1;
                }
            }

            if cnt == 1 && mvstack[0].mv == mvstack[1].mv {
                mvstack[1].mv = mvstack[2].mv;
            }
            for cand in &mut mvstack[cnt..2] {
                cand.weight = 2;
            }
            cnt = 2;
        }

        // Clamp MVs to frame + border bounds.
        let left = -(bx4 + bw4 + 4) * 4 * 8;
        let right = (rf.iw4 - bx4 + 4) * 4 * 8;
        let top = -(by4 + bh4 + 4) * 4 * 8;
        let bottom = (rf.ih4 - by4 + 4) * 4 * 8;

        for cand in &mut mvstack[..cnt] {
            for m in &mut cand.mv.mv {
                *m = mv::yx(
                    (m.y() as i32).clamp(top, bottom) as i16,
                    (m.x() as i32).clamp(left, right) as i16,
                );
            }
        }

        *ctx_out = match refmv_ctx >> 1 {
            0 => newmv_ctx.min(1),
            1 => 1 + newmv_ctx.min(3),
            2 => (3 + newmv_ctx).clamp(4, 7),
            _ => *ctx_out,
        };
        *cnt_out = cnt as i32;
        return;
    } else if cnt < 2 && ref_0.ref_0[0] > 0 {
        let sign = rf.sign_bias[(ref_0.ref_0[0] - 1) as usize] as i32;
        let sz4 = w4.min(h4);

        if n_rows != u32::MAX {
            let mut x = 0i32;
            while x < sz4 && cnt < 2 {
                let cand_b = rf.r.load(b_top_base + x as usize);
                add_single_extended_candidate(mvstack, &mut cnt, &cand_b, sign, &rf.sign_bias);
                x += dav1d_block_dimensions[cand_b.bs as usize][0] as i32;
            }
        }
        if n_cols != u32::MAX {
            let col_x = (bx4 - 1) as usize;
            let mut y = 0i32;
            while y < sz4 && cnt < 2 {
                let cand_b = rf.r.load(rt.r_row_offsets[by_idx + y as usize] + col_x);
                add_single_extended_candidate(mvstack, &mut cnt, &cand_b, sign, &rf.sign_bias);
                y += dav1d_block_dimensions[cand_b.bs as usize][1] as i32;
            }
        }
    }
    debug_assert!(cnt <= 8);

    // Clamp single-ref MVs.
    if cnt != 0 {
        let left = -(bx4 + bw4 + 4) * 4 * 8;
        let right = (rf.iw4 - bx4 + 4) * 4 * 8;
        let top = -(by4 + bh4 + 4) * 4 * 8;
        let bottom = (rf.ih4 - by4 + 4) * 4 * 8;

        for cand in &mut mvstack[..cnt] {
            let m = cand.mv.mv[0];
            cand.mv.mv[0] = mv::yx(
                (m.y() as i32).clamp(top, bottom) as i16,
                (m.x() as i32).clamp(left, right) as i16,
            );
        }
    }

    // Pad with global/zero MV up to 2 candidates.
    for cand in &mut mvstack[cnt.min(2)..2] {
        cand.mv.mv[0] = tgmv[0];
    }

    *cnt_out = cnt as i32;
    *ctx_out = (refmv_ctx << 4) | (globalmv_ctx << 3) | newmv_ctx;
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn dav1d_refmvs_tile_sbrow_init(
    rt: &mut RefMvsTile,
    rf: &RefMvsFrame,
    tile_col_start4: i32,
    tile_col_end4: i32,
    tile_row_start4: i32,
    tile_row_end4: i32,
    sby: i32,
    mut tile_row_idx: i32,
) {
    if rf.n_tile_threads == 1 {
        tile_row_idx = 0;
    }
    let tile_row = tile_row_idx as usize;
    rt.rp_proj_base = 16 * rf.rp_stride * tile_row;
    let r_stride = rf.rp_stride * 2;
    let mut r_off = 35 * r_stride * tile_row;
    let sbsz = rf.sbsz as usize;
    let off = (sbsz * sby as usize) & 16;

    for i in 0..sbsz {
        rt.set_row(off + 5 + i, Some(r_off), &rf.r);
        r_off += r_stride;
    }
    rt.set_row(off, Some(r_off), &rf.r);
    r_off += r_stride;
    rt.set_row(off + 1, None, &rf.r);
    rt.set_row(off + 2, Some(r_off), &rf.r);
    r_off += r_stride;
    rt.set_row(off + 3, None, &rf.r);
    rt.set_row(off + 4, Some(r_off), &rf.r);

    if (sby & 1) != 0 {
        rt.swap_rows(off, off + sbsz);
        rt.swap_rows(off + 2, off + sbsz + 2);
        rt.swap_rows(off + 4, off + sbsz + 4);
    }

    rt.tile_row.start = tile_row_start4;
    rt.tile_row.end = tile_row_end4.min(rf.ih4);
    rt.tile_col.start = tile_col_start4;
    rt.tile_col.end = tile_col_end4.min(rf.iw4);
}

/// Core temporal MV projection algorithm shared between the decoder and `port-test-bridges`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn load_tmvs_with(
    iw8: i32,
    ih8: i32,
    rp_stride: usize,
    n_tile_threads: i32,
    n_mfmvs: usize,
    mfmv_ref: &[u8; 3],
    mfmv_ref2cur: &[i8; 3],
    mfmv_ref2ref: &[[u8; 7]; 3],
    mut tile_row_idx: i32,
    col_start8: i32,
    col_end8: i32,
    row_start8: i32,
    mut row_end8: i32,
    mut set_proj_invalid: impl FnMut(usize),
    mut store_proj: impl FnMut(usize, mv, u8),
    load_ref: impl Fn(usize, usize) -> refmvs_temporal_block,
) {
    if n_tile_threads == 1 {
        tile_row_idx = 0;
    }
    debug_assert!(row_start8 >= 0);
    debug_assert!((row_end8 - row_start8) as u32 <= 16);
    row_end8 = row_end8.min(ih8);

    let col_start8i = (col_start8 - 8).max(0);
    let col_end8i = (col_end8 + 8).min(iw8);
    let tile_base = 16 * rp_stride * tile_row_idx as usize;

    let mut proj_row = tile_base + ((row_start8 & 15) as usize) * rp_stride;
    for _ in row_start8..row_end8 {
        for x in col_start8..col_end8 {
            set_proj_invalid(proj_row + x as usize);
        }
        proj_row += rp_stride;
    }

    for n in 0..n_mfmvs {
        let ref2cur = mfmv_ref2cur[n] as i32;
        if ref2cur == INVALID_REF2CUR {
            continue;
        }
        let ref_idx = mfmv_ref[n] as usize;
        let ref_sign = ref_idx as i32 - 4;

        for y in row_start8..row_end8 {
            let r_row = y as usize * rp_stride;
            let y_sb_align = y & !7;
            let y_proj_start = y_sb_align.max(row_start8);
            let y_proj_end = (y_sb_align + 8).min(row_end8);

            let mut x = col_start8i;
            while x < col_end8i {
                let mut rb = load_ref(ref_idx, r_row + x as usize);
                let b_ref = rb.ref_0 as i32;
                if b_ref == 0 {
                    x += 1;
                    continue;
                }
                let ref2ref = mfmv_ref2ref[n][(b_ref - 1) as usize] as i32;
                if ref2ref == 0 {
                    x += 1;
                    continue;
                }
                let b_mv = rb.mv;
                let offset = mv_projection(b_mv, ref2cur, ref2ref);
                let mut pos_x =
                    x + apply_sign((offset.x() as i32).abs() >> 6, offset.x() as i32 ^ ref_sign);
                let pos_y =
                    y + apply_sign((offset.y() as i32).abs() >> 6, offset.y() as i32 ^ ref_sign);

                if pos_y >= y_proj_start && pos_y < y_proj_end {
                    let pos = tile_base + ((pos_y & 15) as usize) * rp_stride;
                    loop {
                        let x_sb_align = x & !7;
                        if pos_x >= (x_sb_align - 8).max(col_start8)
                            && pos_x < (x_sb_align + 16).min(col_end8)
                        {
                            store_proj(pos + pos_x as usize, rb.mv, ref2ref as u8);
                        }
                        x += 1;
                        if x >= col_end8i {
                            break;
                        }
                        rb = load_ref(ref_idx, r_row + x as usize);
                        if rb.ref_0 as i32 != b_ref || { rb.mv } != b_mv {
                            break;
                        }
                        pos_x += 1;
                    }
                } else {
                    loop {
                        x += 1;
                        if x >= col_end8i {
                            break;
                        }
                        rb = load_ref(ref_idx, r_row + x as usize);
                        if rb.ref_0 as i32 != b_ref || { rb.mv } != b_mv {
                            break;
                        }
                    }
                }
            }
        }
    }
}

pub(crate) fn dav1d_refmvs_load_tmvs(
    rf: &RefMvsFrame,
    rp_ref: &[Option<Dav1dRef>; 7],
    tile_row_idx: i32,
    col_start8: i32,
    col_end8: i32,
    row_start8: i32,
    row_end8: i32,
) {
    load_tmvs_with(
        rf.iw8,
        rf.ih8,
        rf.rp_stride,
        rf.n_tile_threads,
        rf.n_mfmvs,
        &rf.mfmv_ref,
        &rf.mfmv_ref2cur,
        &rf.mfmv_ref2ref,
        tile_row_idx,
        col_start8,
        col_end8,
        row_start8,
        row_end8,
        |idx| rf.rp_proj[idx].set_invalid(),
        |idx, mv_val, ref_val| rf.rp_proj[idx].store(mv_val, ref_val),
        |ref_idx, elem_idx| {
            let buf = rp_ref[ref_idx].as_ref().expect("mfmv ref_mvs_ref present");
            refmvs_temporal_block::from_bytes(buf.load_bytes(elem_idx * TEMPORAL_BLOCK_BYTES))
        },
    );
}

/// Core temporal MV save algorithm shared between the decoder and `port-test-bridges`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn save_tmvs_with(
    stride: usize,
    ref_sign: &[u8; 7],
    col_end8: i32,
    row_end8: i32,
    col_start8: i32,
    row_start8: i32,
    load_block: impl Fn(usize, usize) -> refmvs_block,
    mut store_tmv: impl FnMut(usize, refmvs_temporal_block),
) {
    let mut rp_row = 0usize;
    for y in row_start8..row_end8 {
        let rr_row = ((y & 15) * 2) as usize;
        let mut x = col_start8;
        while x < col_end8 {
            let cand_b = load_block(rr_row, (x * 2 + 1) as usize);
            let bw8 = (dav1d_block_dimensions[cand_b.bs as usize][0] as i32 + 1) >> 1;
            let cand_refs = cand_b.ref_0.ref_0;
            let cand_mvs = cand_b.mv.mv;

            let tmv = if cand_refs[1] > 0
                && ref_sign[(cand_refs[1] - 1) as usize] != 0
                && ((cand_mvs[1].y() as i32).abs() | (cand_mvs[1].x() as i32).abs()) < 4096
            {
                refmvs_temporal_block {
                    mv: cand_mvs[1],
                    ref_0: cand_refs[1] as u8,
                }
            } else if cand_refs[0] > 0
                && ref_sign[(cand_refs[0] - 1) as usize] != 0
                && ((cand_mvs[0].y() as i32).abs() | (cand_mvs[0].x() as i32).abs()) < 4096
            {
                refmvs_temporal_block {
                    mv: cand_mvs[0],
                    ref_0: cand_refs[0] as u8,
                }
            } else {
                refmvs_temporal_block::ZERO
            };

            for _ in 0..bw8 {
                store_tmv(rp_row + x as usize, tmv);
                x += 1;
            }
        }
        rp_row += stride;
    }
}

pub(crate) fn dav1d_refmvs_save_tmvs(
    rf: &RefMvsFrame,
    rt: &RefMvsTile,
    rp: &Dav1dRef,
    col_start8: i32,
    mut col_end8: i32,
    row_start8: i32,
    mut row_end8: i32,
) {
    debug_assert!(row_start8 >= 0);
    debug_assert!((row_end8 - row_start8) as u32 <= 16);
    row_end8 = row_end8.min(rf.ih8);
    col_end8 = col_end8.min(rf.iw8);

    let stride = rf.rp_stride;
    let rp_base = row_start8 as usize * stride;
    let rr_offsets = &rt.r_row_offsets[6..];

    save_tmvs_with(
        stride,
        &rf.mfmv_sign,
        col_end8,
        row_end8,
        col_start8,
        row_start8,
        |rr_row, col| rf.r.load(rr_offsets[rr_row] + col),
        |rp_off, tmv| rp.store_bytes((rp_base + rp_off) * TEMPORAL_BLOCK_BYTES, tmv.to_bytes()),
    );
}

pub(crate) fn dav1d_refmvs_splat_mv(
    rf: &RefMvsFrame,
    rt: &RefMvsTile,
    row_start: usize,
    rmv: refmvs_block,
    bx4: i32,
    bw4: i32,
    bh4: i32,
) {
    let bx4 = bx4 as usize;
    let bw4 = bw4 as usize;
    let bh4 = bh4 as usize;
    for &row_off in &rt.r_row_offsets[row_start..row_start + bh4] {
        debug_assert_ne!(row_off, INVALID_ROW);
        let base = row_off + bx4;
        for x in 0..bw4 {
            rf.r.store(base + x, rmv);
        }
    }
}

/// Writes `rmv` into every element of an uninitialized row slice (used by `port-test-bridges`).
#[cfg(feature = "port-test-bridges")]
#[inline]
pub(crate) fn splat_mv_row_uninit(dst: &mut [MaybeUninit<refmvs_block>], rmv: refmvs_block) {
    for slot in dst {
        slot.write(rmv);
    }
}

fn try_alloc_temporal_buf(
    len: usize,
    fail: impl FnOnce() -> bool,
) -> Option<Vec<AtomicTemporalBlock>> {
    if fail() {
        return None;
    }
    let mut rp_proj = Vec::new();
    rp_proj.try_reserve_exact(len).ok()?;
    rp_proj.resize_with(len, AtomicTemporalBlock::zeroed);
    Some(rp_proj)
}

fn try_realloc_frame_storage(
    rf: &mut RefMvsFrame,
    n_blocks: i32,
    r_fail: impl FnOnce() -> bool,
    rp_proj_fail: impl FnOnce() -> bool,
) -> Result<(), i32> {
    rf.r = RefMvsBlockBuf::new();
    rf.rp_proj = Vec::new();
    rf.n_blocks = 0;

    let n_blocks_usize = usize::try_from(n_blocks).map_err(|_| OUT_OF_MEMORY)?;
    let r_blocks = 70usize.checked_mul(n_blocks_usize).ok_or(OUT_OF_MEMORY)?;
    let rp_proj_len = 16usize.checked_mul(n_blocks_usize).ok_or(OUT_OF_MEMORY)?;

    if r_fail() {
        return Err(OUT_OF_MEMORY);
    }
    let r_buf = RefMvsBlockBuf::try_alloc_zeroed(r_blocks).ok_or(OUT_OF_MEMORY)?;
    let rp_proj = try_alloc_temporal_buf(rp_proj_len, rp_proj_fail).ok_or(OUT_OF_MEMORY)?;

    rf.r = r_buf;
    rf.rp_proj = rp_proj;
    rf.n_blocks = n_blocks;
    Ok(())
}

pub(crate) fn dav1d_refmvs_init_frame(
    rf: &mut RefMvsFrame,
    seq_hdr: &Dav1dSequenceHeader,
    frm_hdr: &Dav1dFrameHeader,
    ref_poc: &[u8; 7],
    ref_ref_poc: &[[u8; 7]; 7],
    rp_ref: &[Option<Dav1dRef>; 7],
    n_tile_threads: i32,
) -> i32 {
    let rp_stride = ((frm_hdr.width[0] + 127) & !127) >> 3;
    let n_tile_rows = if n_tile_threads > 1 {
        frm_hdr.tiling.rows as i32
    } else {
        1
    };
    let Some(n_blocks) = rp_stride.checked_mul(n_tile_rows) else {
        rf.r = RefMvsBlockBuf::new();
        rf.rp_proj = Vec::new();
        rf.n_blocks = 0;
        return OUT_OF_MEMORY;
    };

    rf.sbsz = 16 << (seq_hdr.sb128 as i32);
    rf.iw8 = (frm_hdr.width[0] + 7) >> 3;
    rf.ih8 = (frm_hdr.height + 7) >> 3;
    rf.iw4 = rf.iw8 << 1;
    rf.ih4 = rf.ih8 << 1;
    rf.rp_stride = rp_stride as usize;
    rf.n_tile_threads = n_tile_threads;

    if n_blocks != rf.n_blocks {
        if let Err(err) = try_realloc_frame_storage(rf, n_blocks, fault_fails, fault_fails) {
            return err;
        }
    }

    let poc = frm_hdr.frame_offset as i32;
    let order_hint_n_bits = seq_hdr.order_hint_n_bits as i32;
    for i in 0..7 {
        let poc_diff = get_poc_diff(order_hint_n_bits, ref_poc[i] as i32, poc);
        rf.sign_bias[i] = u8::from(poc_diff > 0);
        rf.mfmv_sign[i] = u8::from(poc_diff < 0);
        rf.pocdiff[i] =
            get_poc_diff(order_hint_n_bits, poc, ref_poc[i] as i32).clamp(-31, 31) as i8;
    }

    // Build list of reference frames used for temporal MV projection (up to 3).
    rf.n_mfmvs = 0;
    if frm_hdr.use_ref_frame_mvs != 0 && order_hint_n_bits != 0 {
        let mut total = 2usize;
        if rp_ref[0].is_some() && ref_ref_poc[0][6] != ref_poc[3] {
            rf.mfmv_ref[rf.n_mfmvs] = 0;
            rf.n_mfmvs += 1;
            total = 3;
        }
        if rp_ref[4].is_some() && get_poc_diff(order_hint_n_bits, ref_poc[4] as i32, poc) > 0 {
            rf.mfmv_ref[rf.n_mfmvs] = 4;
            rf.n_mfmvs += 1;
        }
        if rp_ref[5].is_some() && get_poc_diff(order_hint_n_bits, ref_poc[5] as i32, poc) > 0 {
            rf.mfmv_ref[rf.n_mfmvs] = 5;
            rf.n_mfmvs += 1;
        }
        if rf.n_mfmvs < total
            && rp_ref[6].is_some()
            && get_poc_diff(order_hint_n_bits, ref_poc[6] as i32, poc) > 0
        {
            rf.mfmv_ref[rf.n_mfmvs] = 6;
            rf.n_mfmvs += 1;
        }
        if rf.n_mfmvs < total && rp_ref[1].is_some() {
            rf.mfmv_ref[rf.n_mfmvs] = 1;
            rf.n_mfmvs += 1;
        }

        for n in 0..rf.n_mfmvs {
            let mfmv_ref = rf.mfmv_ref[n] as usize;
            let rpoc = ref_poc[mfmv_ref] as i32;
            let diff1 = get_poc_diff(order_hint_n_bits, rpoc, poc);
            if diff1.abs() > 31 {
                rf.mfmv_ref2cur[n] = INVALID_REF2CUR as i8;
            } else {
                rf.mfmv_ref2cur[n] = (if mfmv_ref < 4 { -diff1 } else { diff1 }) as i8;
                for m in 0..7 {
                    let rrpoc = ref_ref_poc[mfmv_ref][m] as i32;
                    let diff2 = get_poc_diff(order_hint_n_bits, rpoc, rrpoc);
                    rf.mfmv_ref2ref[n][m] = if (diff2 as u32) > 31 { 0 } else { diff2 as u8 };
                }
            }
        }
    }
    rf.use_ref_frame_mvs = rf.n_mfmvs > 0;

    0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn zero_seq_hdr(sb128: u8, order_hint_n_bits: u8) -> Dav1dSequenceHeader {
        Dav1dSequenceHeader {
            profile: 0,
            max_width: 0,
            max_height: 0,
            layout: 0,
            pri: 0,
            trc: 0,
            mtrx: 0,
            chr: 0,
            hbd: 0,
            color_range: 0,
            num_operating_points: 1,
            operating_points: [Dav1dSequenceHeaderOperatingPoint {
                major_level: 0,
                minor_level: 0,
                initial_display_delay: 0,
                idc: 0,
                tier: 0,
                decoder_model_param_present: 0,
                display_model_param_present: 0,
            }; 32],
            still_picture: 0,
            reduced_still_picture_header: 0,
            timing_info_present: 0,
            num_units_in_tick: 0,
            time_scale: 0,
            equal_picture_interval: 0,
            num_ticks_per_picture: 0,
            decoder_model_info_present: 0,
            encoder_decoder_buffer_delay_length: 0,
            num_units_in_decoding_tick: 0,
            buffer_removal_delay_length: 0,
            frame_presentation_delay_length: 0,
            display_model_info_present: 0,
            width_n_bits: 0,
            height_n_bits: 0,
            frame_id_numbers_present: 0,
            delta_frame_id_n_bits: 0,
            frame_id_n_bits: 0,
            sb128,
            filter_intra: 0,
            intra_edge_filter: 0,
            inter_intra: 0,
            masked_compound: 0,
            warped_motion: 0,
            dual_filter: 0,
            order_hint: u8::from(order_hint_n_bits > 0),
            jnt_comp: 0,
            ref_frame_mvs: 0,
            screen_content_tools: 0,
            force_integer_mv: 0,
            order_hint_n_bits,
            super_res: 0,
            cdef: 0,
            restoration: 0,
            ss_hor: 0,
            ss_ver: 0,
            monochrome: 0,
            color_description_present: 0,
            separate_uv_delta_q: 0,
            film_grain_present: 0,
            operating_parameter_info: [Dav1dSequenceHeaderOperatingParameterInfo {
                decoder_buffer_delay: 0,
                encoder_buffer_delay: 0,
                low_delay_mode: 0,
            }; 32],
        }
    }

    #[test]
    fn mv_and_block_packing_roundtrip() {
        let block = refmvs_block {
            mv: refmvs_mvpair {
                mv: [mv::yx(-1234, 5678), mv::yx(32767, -32768)],
            },
            ref_0: refmvs_refpair { ref_0: [3, -1] },
            bs: BS_16x8 as u8,
            mf: 3,
        };
        let words = block.to_u32_words();
        let unpacked = refmvs_block::from_u32_words(words);
        assert_eq!(unpacked.mv, block.mv);
        assert_eq!(unpacked.ref_0, block.ref_0);
        assert_eq!(unpacked.bs, block.bs);
        assert_eq!(unpacked.mf, block.mf);

        let tmv = refmvs_temporal_block {
            mv: mv::yx(-512, 1024),
            ref_0: 5,
        };
        let unpacked_tmv = refmvs_temporal_block::from_bytes(tmv.to_bytes());
        assert_eq!({ unpacked_tmv.mv }, { tmv.mv });
        assert_eq!(unpacked_tmv.ref_0, tmv.ref_0);
    }

    #[test]
    fn mv_precision_and_projection_edge_cases() {
        let mut m = mv::yx(-5, 5);
        fix_int_mv_precision(&mut m);
        assert_eq!(m, mv::yx(-8, 8));

        let mut extreme = mv::yx(i16::MIN, i16::MAX);
        fix_int_mv_precision(&mut extreme);
        assert_eq!(extreme, mv::yx(i16::MIN, i16::MIN));

        // Ties away from zero and clamping in mv_projection.
        assert_eq!(mv_projection(mv::yx(100, -100), 1, 1), mv::yx(100, -100));
        assert_eq!(mv_projection(mv::yx(100, -100), -2, 4), mv::yx(-50, 50));
        assert_eq!(
            mv_projection(mv::yx(4095, -4095), 31, 1),
            mv::yx(0x3fff, -0x3fff)
        );
    }

    #[test]
    fn poc_diff_wraps_at_order_hint_bits() {
        assert_eq!(get_poc_diff(0, 10, 5), 0);
        assert_eq!(get_poc_diff(8, 10, 5), 5);
        assert_eq!(get_poc_diff(8, 5, 10), -5);
        assert_eq!(get_poc_diff(8, 0, 250), 6);
        assert_eq!(get_poc_diff(8, 250, 0), -6);
        assert_eq!(get_poc_diff(8, 128, 0), -128);
    }

    #[test]
    fn block_buf_is_64_byte_aligned_and_concurrently_writable() {
        let buf = RefMvsBlockBuf::try_alloc_zeroed(70 * 32).unwrap();
        assert!(buf.row_raw_ptr(0).addr().is_multiple_of(64));

        let sample_a = refmvs_block {
            mv: refmvs_mvpair {
                mv: [mv::yx(16, -24), mv::ZERO],
            },
            ref_0: refmvs_refpair { ref_0: [1, -1] },
            bs: BS_8x8 as u8,
            mf: 2,
        };
        let sample_b = refmvs_block {
            mv: refmvs_mvpair {
                mv: [mv::yx(-40, 80), mv::yx(8, 12)],
            },
            ref_0: refmvs_refpair { ref_0: [2, 5] },
            bs: BS_16x16 as u8,
            mf: 1,
        };

        std::thread::scope(|scope| {
            let buf_ref = &buf;
            scope.spawn(move || {
                for i in 0..32 {
                    buf_ref.store(i, sample_a);
                }
            });
            scope.spawn(move || {
                for i in 32..64 {
                    buf_ref.store(i, sample_b);
                }
            });
        });

        for i in 0..32 {
            assert_eq!(buf.load(i).mv, sample_a.mv);
            assert_eq!(buf.load(i).ref_0, sample_a.ref_0);
        }
        for i in 32..64 {
            assert_eq!(buf.load(i).mv, sample_b.mv);
            assert_eq!(buf.load(i).ref_0, sample_b.ref_0);
        }
    }

    #[test]
    fn sort_candidates_desc_is_stable() {
        let mut cands = [
            refmvs_candidate {
                mv: refmvs_mvpair {
                    mv: [mv::yx(1, 0), mv::ZERO],
                },
                weight: 10,
            },
            refmvs_candidate {
                mv: refmvs_mvpair {
                    mv: [mv::yx(2, 0), mv::ZERO],
                },
                weight: 20,
            },
            refmvs_candidate {
                mv: refmvs_mvpair {
                    mv: [mv::yx(3, 0), mv::ZERO],
                },
                weight: 20,
            },
            refmvs_candidate {
                mv: refmvs_mvpair {
                    mv: [mv::yx(4, 0), mv::ZERO],
                },
                weight: 10,
            },
        ];
        sort_candidates_desc(&mut cands);
        assert_eq!(cands[0].mv.mv[0], mv::yx(2, 0));
        assert_eq!(cands[1].mv.mv[0], mv::yx(3, 0));
        assert_eq!(cands[2].mv.mv[0], mv::yx(1, 0));
        assert_eq!(cands[3].mv.mv[0], mv::yx(4, 0));
    }

    #[test]
    fn sbrow_init_and_splat_save_load_roundtrip() {
        let seq_hdr = zero_seq_hdr(1, 8);
        let mut frm_hdr: Dav1dFrameHeader = unsafe_free_default_frame_header(128, 128);
        frm_hdr.frame_offset = 4;
        frm_hdr.use_ref_frame_mvs = 1;

        let ref_poc = [2, 1, 0, 3, 6, 8, 10];
        let ref_ref_poc = [[0u8; 7]; 7];
        let mvs_curr = Dav1dRef::create(16 * 16 * TEMPORAL_BLOCK_BYTES).unwrap();
        let mvs_ref0 = Dav1dRef::create(16 * 16 * TEMPORAL_BLOCK_BYTES).unwrap();
        let rp_ref = [Some(mvs_ref0.clone()), None, None, None, None, None, None];

        let mut rf = RefMvsFrame::new();
        assert_eq!(
            dav1d_refmvs_init_frame(
                &mut rf,
                &seq_hdr,
                &frm_hdr,
                &ref_poc,
                &ref_ref_poc,
                &rp_ref,
                1
            ),
            0
        );
        assert_eq!(rf.rp_stride, 16);
        assert_eq!(rf.n_blocks, 16);
        assert!(rf.use_ref_frame_mvs);
        assert_eq!(rf.n_mfmvs, 1);
        assert_eq!(rf.mfmv_ref[0], 0);

        let mut rt = RefMvsTile::EMPTY;
        dav1d_refmvs_tile_sbrow_init(&mut rt, &rf, 0, 32, 0, 32, 0, 0);
        assert_eq!(rt.r_row_offsets[1], INVALID_ROW);
        assert_eq!(rt.r_row_offsets[3], INVALID_ROW);
        assert!(rt.r[1].is_null());
        assert!(rt.r[3].is_null());
        assert!(!rt.r[5].is_null());

        let block = refmvs_block {
            mv: refmvs_mvpair {
                mv: [mv::yx(16, -32), mv::ZERO],
            },
            ref_0: refmvs_refpair { ref_0: [1, -1] },
            bs: BS_8x8 as u8,
            mf: 2,
        };
        dav1d_refmvs_splat_mv(&rf, &rt, 5, block, 0, 2, 2);
        dav1d_refmvs_save_tmvs(&rf, &rt, &mvs_curr, 0, 1, 0, 1);

        let saved = refmvs_temporal_block::from_bytes(mvs_curr.load_bytes(0));
        assert_eq!({ saved.mv }, mv::yx(16, -32));
        assert_eq!(saved.ref_0, 1);

        // Odd SB row swaps top history rows 0/2/4 with sbsz + 0/2/4.
        let mut rt_odd = RefMvsTile::EMPTY;
        dav1d_refmvs_tile_sbrow_init(&mut rt_odd, &rf, 0, 32, 0, 64, 1, 0);
        assert_eq!(rt_odd.r_row_offsets[4], rt.r_row_offsets[36]);
        assert_eq!(rt_odd.r_row_offsets[2], rt.r_row_offsets[34]);
        assert_eq!(rt_odd.r_row_offsets[0], rt.r_row_offsets[32]);
    }

    #[test]
    fn find_handles_three_or_more_candidates_without_panicking() {
        let seq_hdr = zero_seq_hdr(1, 8);
        let mut frm_hdr = unsafe_free_default_frame_header(128, 128);
        frm_hdr.frame_offset = 4;
        let ref_poc = [2, 1, 0, 3, 6, 8, 10];
        let ref_ref_poc = [[0u8; 7]; 7];
        let rp_ref = [const { None }; 7];

        let mut rf = RefMvsFrame::new();
        assert_eq!(
            dav1d_refmvs_init_frame(
                &mut rf,
                &seq_hdr,
                &frm_hdr,
                &ref_poc,
                &ref_ref_poc,
                &rp_ref,
                1,
            ),
            0
        );
        let mut rt = RefMvsTile::EMPTY;
        dav1d_refmvs_tile_sbrow_init(&mut rt, &rf, 0, 32, 0, 32, 0, 0);

        // Populate all 4 columns (4..8) with distinct 4x4 neighbors above a 16x16 block at (bx4=4, by4=4).
        for (idx, dx) in [(0, 16i16), (1, 32), (2, 48), (3, 56)] {
            let b = refmvs_block {
                mv: refmvs_mvpair {
                    mv: [mv::yx(dx, -dx), mv::ZERO],
                },
                ref_0: refmvs_refpair { ref_0: [1, -1] },
                bs: BS_4x4 as u8,
                mf: 2,
            };
            dav1d_refmvs_splat_mv(&rf, &rt, 5 + 3, b, 4 + idx, 1, 1);
        }
        // Populate a 5th distinct neighbor on the left.
        let left_b = refmvs_block {
            mv: refmvs_mvpair {
                mv: [mv::yx(64, -64), mv::ZERO],
            },
            ref_0: refmvs_refpair { ref_0: [1, -1] },
            bs: BS_16x16 as u8,
            mf: 2,
        };
        dav1d_refmvs_splat_mv(&rf, &rt, 5 + 4, left_b, 3, 1, 4);

        let mut mvstack = [refmvs_candidate::default(); 8];
        let mut cnt = 0;
        let mut ctx = 0;
        dav1d_refmvs_find(
            &rf,
            &frm_hdr,
            &rt,
            &mut mvstack,
            &mut cnt,
            &mut ctx,
            refmvs_refpair { ref_0: [1, -1] },
            BS_16x16,
            0,
            4,
            4,
        );
        assert!(cnt >= 3);
        assert_eq!(mvstack[0].mv.mv[0], mv::yx(64, -64));
    }

    #[test]
    fn realloc_storage_rp_proj_oom_cleans_up_state() {
        let mut rf = RefMvsFrame::new();
        assert_eq!(
            try_realloc_frame_storage(&mut rf, 16, || false, || false),
            Ok(())
        );
        assert_eq!(rf.n_blocks, 16);
        assert!(!rf.r.chunks.is_empty());
        assert!(!rf.rp_proj.is_empty());

        // Simulate `r` succeeding while `rp_proj` fails OOM/fault injection.
        assert_eq!(
            try_realloc_frame_storage(&mut rf, 32, || false, || true),
            Err(OUT_OF_MEMORY)
        );
        assert_eq!(rf.n_blocks, 0);
        assert!(rf.r.chunks.is_empty());
        assert!(rf.rp_proj.is_empty());

        // Subsequent init recovers cleanly.
        assert_eq!(
            try_realloc_frame_storage(&mut rf, 32, || false, || false),
            Ok(())
        );
        assert_eq!(rf.n_blocks, 32);
    }

    fn unsafe_free_default_frame_header(w: i32, h: i32) -> Dav1dFrameHeader {
        let mut hdr = Dav1dFrameHeader {
            film_grain: Dav1dFrameHeaderFilmGrain {
                data: Dav1dFilmGrainData {
                    seed: 0,
                    num_y_points: 0,
                    y_points: [[0; 2]; 14],
                    chroma_scaling_from_luma: 0,
                    num_uv_points: [0; 2],
                    uv_points: [[[0; 2]; 10]; 2],
                    scaling_shift: 0,
                    ar_coeff_lag: 0,
                    ar_coeffs_y: [0; 24],
                    ar_coeffs_uv: [[0; 28]; 2],
                    ar_coeff_shift: 0,
                    grain_scale_shift: 0,
                    uv_mult: [0; 2],
                    uv_luma_mult: [0; 2],
                    uv_offset: [0; 2],
                    overlap_flag: 0,
                    clip_to_restricted_range: 0,
                },
                present: 0,
                update: 0,
            },
            frame_type: DAV1D_FRAME_TYPE_INTER,
            width: [w, w],
            height: h,
            frame_offset: 0,
            temporal_id: 0,
            spatial_id: 0,
            show_existing_frame: 0,
            existing_frame_idx: 0,
            frame_id: 0,
            frame_presentation_delay: 0,
            show_frame: 1,
            showable_frame: 0,
            error_resilient_mode: 0,
            disable_cdf_update: 0,
            allow_screen_content_tools: 0,
            force_integer_mv: 0,
            frame_size_override: 0,
            primary_ref_frame: 0,
            buffer_removal_time_present: 0,
            operating_points: [Dav1dFrameHeaderOperatingPoint {
                buffer_removal_time: 0,
            }; 32],
            refresh_frame_flags: 0,
            render_width: w,
            render_height: h,
            super_res: Dav1dFrameHeaderSuperRes {
                width_scale_denominator: 8,
                enabled: 0,
            },
            have_render_size: 0,
            allow_intrabc: 0,
            frame_ref_short_signaling: 0,
            refidx: [0; 7],
            hp: 1,
            subpel_filter_mode: 0,
            switchable_motion_mode: 0,
            use_ref_frame_mvs: 0,
            refresh_context: 0,
            tiling: Dav1dFrameHeaderTiling {
                uniform: 1,
                n_bytes: 0,
                min_log2_cols: 0,
                max_log2_cols: 0,
                log2_cols: 0,
                cols: 1,
                min_log2_rows: 0,
                max_log2_rows: 0,
                log2_rows: 0,
                rows: 1,
                col_start_sb: [0; 65],
                row_start_sb: [0; 65],
                update: 0,
            },
            quant: Dav1dFrameHeaderQuant {
                yac: 0,
                ydc_delta: 0,
                udc_delta: 0,
                uac_delta: 0,
                vdc_delta: 0,
                vac_delta: 0,
                qm: 0,
                qm_y: 0,
                qm_u: 0,
                qm_v: 0,
            },
            segmentation: Dav1dFrameHeaderSegmentation {
                enabled: 0,
                update_map: 0,
                temporal: 0,
                update_data: 0,
                seg_data: Dav1dSegmentationDataSet {
                    d: [Dav1dSegmentationData {
                        delta_q: 0,
                        delta_lf_y_v: 0,
                        delta_lf_y_h: 0,
                        delta_lf_u: 0,
                        delta_lf_v: 0,
                        ref_0: 0,
                        skip: 0,
                        globalmv: 0,
                    }; 8],
                    preskip: 0,
                    last_active_segid: 0,
                },
                lossless: [0; 8],
                qidx: [0; 8],
            },
            delta: Dav1dFrameHeaderDelta {
                q: Dav1dFrameHeaderDeltaQ {
                    present: 0,
                    res_log2: 0,
                },
                lf: Dav1dFrameHeaderDeltaLf {
                    present: 0,
                    res_log2: 0,
                    multi: 0,
                },
            },
            all_lossless: 0,
            loopfilter: Dav1dFrameHeaderLoopfilter {
                level_y: [0; 2],
                level_u: 0,
                level_v: 0,
                mode_ref_delta_enabled: 0,
                mode_ref_delta_update: 0,
                mode_ref_deltas: Dav1dLoopfilterModeRefDeltas {
                    mode_delta: [0; 2],
                    ref_delta: [0; 8],
                },
                sharpness: 0,
            },
            cdef: Dav1dFrameHeaderCdef {
                damping: 0,
                n_bits: 0,
                y_strength: [0; 8],
                uv_strength: [0; 8],
            },
            restoration: Dav1dFrameHeaderRestoration {
                type_0: [0; 3],
                unit_size: [0; 2],
            },
            txfm_mode: 0,
            switchable_comp_refs: 0,
            skip_mode_allowed: 0,
            skip_mode_enabled: 0,
            skip_mode_refs: [0; 2],
            warp_motion: 0,
            reduced_txtp_set: 0,
            gmv: [Dav1dWarpedMotionParams {
                type_0: DAV1D_WM_TYPE_IDENTITY,
                matrix: [0; 6],
                u: Dav1dWarpedMotionParamsUnion { abcd: [0; 4] },
            }; 7],
        };
        hdr.tiling.col_start_sb[1] = 1;
        hdr.tiling.row_start_sb[1] = 1;
        hdr
    }
}
