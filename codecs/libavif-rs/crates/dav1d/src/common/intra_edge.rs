/*
 * Copyright © 2018-2023, VideoLAN and dav1d authors
 * Copyright © 2018-2023, Two Orioles, LLC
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

// Ported from upstream/dav1d/src/intra_edge.c.

#![forbid(unsafe_code)]

use core::mem::{offset_of, size_of};

use crate::platform::Aligned16;
use crate::types::{
    BlockLevel, EdgeBranch, EdgeFlags, EdgeNode, EdgeTip, BL_128X128, BL_16X16, BL_32X32, BL_64X64,
    EDGE_ALL_LEFT_HAS_BOTTOM, EDGE_ALL_TOP_HAS_RIGHT, EDGE_I420_LEFT_HAS_BOTTOM,
    EDGE_I420_TOP_HAS_RIGHT, EDGE_I422_LEFT_HAS_BOTTOM, EDGE_I444_TOP_HAS_RIGHT,
};

#[derive(Copy, Clone)]
#[repr(C)]
pub(crate) struct EdgeNodes {
    pub(crate) branch_sb128: [EdgeBranch; 85],
    pub(crate) tip_sb128: [EdgeTip; 256],
    pub(crate) branch_sb64: [EdgeBranch; 21],
    pub(crate) tip_sb64: [EdgeTip; 64],
}

struct ModeSelMem {
    nwc: [usize; 3],
    nt: usize,
}

const EMPTY_NODE: EdgeNode = EdgeNode {
    o: 0,
    h: [0; 2],
    v: [0; 2],
};

const EMPTY_BRANCH: EdgeBranch = EdgeBranch {
    node: EMPTY_NODE,
    h4: 0,
    v4: 0,
    split_offset: [0; 4],
};

const EMPTY_TIP: EdgeTip = EdgeTip {
    node: EMPTY_NODE,
    split: [0; 3],
};

const fn init_tip_edges(tip: &mut EdgeTip, edge_flags: EdgeFlags) {
    tip.node.o = edge_flags as u8;
    tip.node.h[0] = (edge_flags | EDGE_ALL_LEFT_HAS_BOTTOM) as u8;
    tip.node.v[0] = (edge_flags | EDGE_ALL_TOP_HAS_RIGHT) as u8;
    tip.node.h[1] = (edge_flags & (EDGE_ALL_LEFT_HAS_BOTTOM | EDGE_I420_TOP_HAS_RIGHT)) as u8;
    tip.node.v[1] = (edge_flags
        & (EDGE_ALL_TOP_HAS_RIGHT | EDGE_I420_LEFT_HAS_BOTTOM | EDGE_I422_LEFT_HAS_BOTTOM))
        as u8;
    tip.split[0] = ((edge_flags & EDGE_ALL_TOP_HAS_RIGHT) | EDGE_I422_LEFT_HAS_BOTTOM) as u8;
    tip.split[1] = (edge_flags | EDGE_I444_TOP_HAS_RIGHT) as u8;
    tip.split[2] = (edge_flags
        & (EDGE_I420_TOP_HAS_RIGHT | EDGE_I420_LEFT_HAS_BOTTOM | EDGE_I422_LEFT_HAS_BOTTOM))
        as u8;
}

const fn init_branch_edges(branch: &mut EdgeBranch, bl: BlockLevel, edge_flags: EdgeFlags) {
    branch.node.o = edge_flags as u8;
    branch.node.h[0] = (edge_flags | EDGE_ALL_LEFT_HAS_BOTTOM) as u8;
    branch.node.v[0] = (edge_flags | EDGE_ALL_TOP_HAS_RIGHT) as u8;
    branch.node.h[1] = (edge_flags & EDGE_ALL_LEFT_HAS_BOTTOM) as u8;
    branch.node.v[1] = (edge_flags & EDGE_ALL_TOP_HAS_RIGHT) as u8;
    branch.h4 = EDGE_ALL_LEFT_HAS_BOTTOM as u8;
    branch.v4 = EDGE_ALL_TOP_HAS_RIGHT as u8;
    if bl == BL_16X16 {
        branch.h4 |= (edge_flags & EDGE_I420_TOP_HAS_RIGHT) as u8;
        branch.v4 |= (edge_flags & (EDGE_I420_LEFT_HAS_BOTTOM | EDGE_I422_LEFT_HAS_BOTTOM)) as u8;
    }
}

#[allow(clippy::too_many_arguments)]
const fn init_mode_node(
    branches: &mut [EdgeBranch],
    tips: &mut [EdgeTip],
    branch_base_offset: usize,
    tip_base_offset: usize,
    nwc_idx: usize,
    bl: BlockLevel,
    mem: &mut ModeSelMem,
    top_has_right: bool,
    left_has_bottom: bool,
) {
    let edge_flags = if top_has_right {
        EDGE_ALL_TOP_HAS_RIGHT
    } else {
        0
    } | if left_has_bottom {
        EDGE_ALL_LEFT_HAS_BOTTOM
    } else {
        0
    };
    init_branch_edges(&mut branches[nwc_idx], bl, edge_flags);

    if bl == BL_16X16 {
        let mut n = 0usize;
        while n < 4 {
            let nt_idx = mem.nt;
            mem.nt += 1;
            let parent_offset = branch_base_offset + nwc_idx * size_of::<EdgeBranch>();
            let child_offset = tip_base_offset + nt_idx * size_of::<EdgeTip>();
            branches[nwc_idx].split_offset[n] = (child_offset - parent_offset) as u16;
            let child_top = !(n == 3 || (n == 1 && !top_has_right));
            let child_left = n == 0 || (n == 2 && left_has_bottom);
            let child_flags = if child_top { EDGE_ALL_TOP_HAS_RIGHT } else { 0 }
                | if child_left {
                    EDGE_ALL_LEFT_HAS_BOTTOM
                } else {
                    0
                };
            init_tip_edges(&mut tips[nt_idx], child_flags);
            n += 1;
        }
    } else {
        let mut n = 0usize;
        while n < 4 {
            let child_idx = mem.nwc[bl as usize];
            mem.nwc[bl as usize] += 1;
            branches[nwc_idx].split_offset[n] =
                ((child_idx - nwc_idx) * size_of::<EdgeBranch>()) as u16;
            init_mode_node(
                branches,
                tips,
                branch_base_offset,
                tip_base_offset,
                child_idx,
                bl + 1,
                mem,
                !(n == 3 || (n == 1 && !top_has_right)),
                n == 0 || (n == 2 && left_has_bottom),
            );
            n += 1;
        }
    }
}

const fn build_edge_nodes() -> EdgeNodes {
    let mut nodes = EdgeNodes {
        branch_sb128: [EMPTY_BRANCH; 85],
        tip_sb128: [EMPTY_TIP; 256],
        branch_sb64: [EMPTY_BRANCH; 21],
        tip_sb64: [EMPTY_TIP; 64],
    };

    let mut mem = ModeSelMem {
        nwc: [1, 1 + 4, 1 + 4 + 16],
        nt: 0,
    };
    init_mode_node(
        &mut nodes.branch_sb128,
        &mut nodes.tip_sb128,
        offset_of!(EdgeNodes, branch_sb128),
        offset_of!(EdgeNodes, tip_sb128),
        0,
        BL_128X128,
        &mut mem,
        true,
        false,
    );
    assert!(mem.nwc[BL_128X128 as usize] == 1 + 4);
    assert!(mem.nwc[BL_64X64 as usize] == 1 + 4 + 16);
    assert!(mem.nwc[BL_32X32 as usize] == 1 + 4 + 16 + 64);
    assert!(mem.nt == 256);

    mem = ModeSelMem {
        nwc: [0, 1, 1 + 4],
        nt: 0,
    };
    init_mode_node(
        &mut nodes.branch_sb64,
        &mut nodes.tip_sb64,
        offset_of!(EdgeNodes, branch_sb64),
        offset_of!(EdgeNodes, tip_sb64),
        0,
        BL_64X64,
        &mut mem,
        true,
        false,
    );
    assert!(mem.nwc[BL_64X64 as usize] == 1 + 4);
    assert!(mem.nwc[BL_32X32 as usize] == 1 + 4 + 16);
    assert!(mem.nt == 64);

    nodes
}

pub(crate) static INTRA_EDGE_NODES: Aligned16<EdgeNodes> = Aligned16(build_edge_nodes());

/// Safe handle to a node inside [`INTRA_EDGE_NODES`], replacing raw byte-offset
/// pointer arithmetic (`EdgeNode` -> `EdgeBranch` / `EdgeTip`) in `decode_sb`.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub(crate) enum EdgeNodeRef {
    Branch { sb128: bool, idx: usize },
    Tip { sb128: bool, idx: usize },
}

impl EdgeNodeRef {
    /// Returns the root branch for a 128x128 (`sb128 == true`) or 64x64 (`sb128 == false`) tree.
    #[inline(always)]
    pub(crate) const fn root(sb128: bool) -> Self {
        Self::Branch { sb128, idx: 0 }
    }

    /// Returns the common [`EdgeNode`] flags for this branch or tip.
    #[inline(always)]
    pub(crate) fn node(self) -> &'static EdgeNode {
        let nodes = &INTRA_EDGE_NODES.0;
        match self {
            Self::Branch { sb128: true, idx } => &nodes.branch_sb128[idx].node,
            Self::Branch { sb128: false, idx } => &nodes.branch_sb64[idx].node,
            Self::Tip { sb128: true, idx } => &nodes.tip_sb128[idx].node,
            Self::Tip { sb128: false, idx } => &nodes.tip_sb64[idx].node,
        }
    }

    /// Returns the underlying [`EdgeBranch`] (caller guarantees `bl < BL_8X8`).
    #[inline(always)]
    pub(crate) fn branch(self) -> &'static EdgeBranch {
        let nodes = &INTRA_EDGE_NODES.0;
        match self {
            Self::Branch { sb128: true, idx } => &nodes.branch_sb128[idx],
            Self::Branch { sb128: false, idx } => &nodes.branch_sb64[idx],
            Self::Tip { .. } => unreachable!("expected EdgeBranch at non-tip block level"),
        }
    }

    /// Returns the underlying [`EdgeTip`] (caller guarantees `bl == BL_8X8`).
    #[inline(always)]
    pub(crate) fn tip(self) -> &'static EdgeTip {
        let nodes = &INTRA_EDGE_NODES.0;
        match self {
            Self::Tip { sb128: true, idx } => &nodes.tip_sb128[idx],
            Self::Tip { sb128: false, idx } => &nodes.tip_sb64[idx],
            Self::Branch { .. } => unreachable!("expected EdgeTip at BL_8X8"),
        }
    }

    /// Steps from a branch node to child quadrant `quad` (`0..4`).
    #[inline(always)]
    pub(crate) fn child(self, quad: usize) -> Self {
        let Self::Branch { sb128, idx } = self else {
            unreachable!("EdgeTip has no children");
        };
        let (branch_base, tip_base, split_off) = if sb128 {
            (
                offset_of!(EdgeNodes, branch_sb128),
                offset_of!(EdgeNodes, tip_sb128),
                usize::from(INTRA_EDGE_NODES.0.branch_sb128[idx].split_offset[quad]),
            )
        } else {
            (
                offset_of!(EdgeNodes, branch_sb64),
                offset_of!(EdgeNodes, tip_sb64),
                usize::from(INTRA_EDGE_NODES.0.branch_sb64[idx].split_offset[quad]),
            )
        };
        let target = branch_base + idx * size_of::<EdgeBranch>() + split_off;
        if target < tip_base {
            Self::Branch {
                sb128,
                idx: (target - branch_base) / size_of::<EdgeBranch>(),
            }
        } else {
            Self::Tip {
                sb128,
                idx: (target - tip_base) / size_of::<EdgeTip>(),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edge_tree_offsets_and_roots_are_consistent() {
        let nodes = &INTRA_EDGE_NODES.0;
        assert_eq!(size_of::<EdgeBranch>(), 16);
        assert_eq!(size_of::<EdgeTip>(), 8);

        // Root of both trees starts with top_has_right=true, left_has_bottom=false.
        assert_eq!(nodes.branch_sb128[0].node.o, EDGE_ALL_TOP_HAS_RIGHT as u8);
        assert_eq!(nodes.branch_sb64[0].node.o, EDGE_ALL_TOP_HAS_RIGHT as u8);

        // Verify every split_offset in sb128 reaches a valid branch or tip within EdgeNodes.
        let tip128_base = offset_of!(EdgeNodes, tip_sb128);
        let branch128_base = offset_of!(EdgeNodes, branch_sb128);
        for (i, branch) in nodes.branch_sb128.iter().enumerate().take(21) {
            for &off in &branch.split_offset {
                let target = branch128_base + i * size_of::<EdgeBranch>() + usize::from(off);
                assert_eq!((target - branch128_base) % size_of::<EdgeBranch>(), 0);
                let idx = (target - branch128_base) / size_of::<EdgeBranch>();
                assert!(idx < 85);
            }
        }
        for (i, branch) in nodes.branch_sb128.iter().enumerate().skip(21) {
            for &off in &branch.split_offset {
                let target = branch128_base + i * size_of::<EdgeBranch>() + usize::from(off);
                assert!(target >= tip128_base);
                assert_eq!((target - tip128_base) % size_of::<EdgeTip>(), 0);
                let idx = (target - tip128_base) / size_of::<EdgeTip>();
                assert!(idx < 256);
            }
        }
    }
}
