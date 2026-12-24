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

// Mechanically translated from upstream/dav1d/src/intra_edge.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::types::*;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct EdgeNodes {
    pub branch_sb128: [EdgeBranch; 85],
    pub tip_sb128: [EdgeTip; 256],
    pub branch_sb64: [EdgeBranch; 21],
    pub tip_sb64: [EdgeTip; 64],
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct ModeSelMem {
    pub nwc: [*mut EdgeBranch; 3],
    pub nt: *mut EdgeTip,
}
static mut nodes: crate::platform::Aligned16<EdgeNodes> = crate::platform::Aligned16(EdgeNodes {
    branch_sb128: [EdgeBranch {
        node: EdgeNode {
            o: 0,
            h: [0; 2],
            v: [0; 2],
        },
        h4: 0,
        v4: 0,
        split_offset: [0; 4],
    }; 85],
    tip_sb128: [EdgeTip {
        node: EdgeNode {
            o: 0,
            h: [0; 2],
            v: [0; 2],
        },
        split: [0; 3],
    }; 256],
    branch_sb64: [EdgeBranch {
        node: EdgeNode {
            o: 0,
            h: [0; 2],
            v: [0; 2],
        },
        h4: 0,
        v4: 0,
        split_offset: [0; 4],
    }; 21],
    tip_sb64: [EdgeTip {
        node: EdgeNode {
            o: 0,
            h: [0; 2],
            v: [0; 2],
        },
        split: [0; 3],
    }; 64],
});
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_dav1d_intra_edge_tree")]
pub static mut dav1d_intra_edge_tree: [*const EdgeNode; 2] = [0 as *const EdgeNode; 2];
#[cold]
unsafe extern "C" fn init_edges(node: *mut EdgeNode, bl: BlockLevel, edge_flags: EdgeFlags) {
    (*node).o = edge_flags as u8;
    (*node).h[0] = (edge_flags as u32 | EDGE_ALL_LEFT_HAS_BOTTOM as i32 as u32) as u8;
    (*node).v[0] = (edge_flags as u32 | EDGE_ALL_TOP_HAS_RIGHT as i32 as u32) as u8;
    if bl as u32 == BL_8X8 as i32 as u32 {
        let nt: *mut EdgeTip = node as *mut EdgeTip;
        (*node).h[1] = (edge_flags as u32
            & (EDGE_ALL_LEFT_HAS_BOTTOM as i32 | EDGE_I420_TOP_HAS_RIGHT as i32) as u32)
            as u8;
        (*node).v[1] = (edge_flags as u32
            & (EDGE_ALL_TOP_HAS_RIGHT as i32
                | EDGE_I420_LEFT_HAS_BOTTOM as i32
                | EDGE_I422_LEFT_HAS_BOTTOM as i32) as u32) as u8;
        (*nt).split[0] = (edge_flags as u32 & EDGE_ALL_TOP_HAS_RIGHT as i32 as u32
            | EDGE_I422_LEFT_HAS_BOTTOM as i32 as u32) as u8;
        (*nt).split[1] = (edge_flags as u32 | EDGE_I444_TOP_HAS_RIGHT as i32 as u32) as u8;
        (*nt).split[2] = (edge_flags as u32
            & (EDGE_I420_TOP_HAS_RIGHT as i32
                | EDGE_I420_LEFT_HAS_BOTTOM as i32
                | EDGE_I422_LEFT_HAS_BOTTOM as i32) as u32) as u8;
    } else {
        let nwc: *mut EdgeBranch = node as *mut EdgeBranch;
        (*node).h[1] = (edge_flags as u32 & EDGE_ALL_LEFT_HAS_BOTTOM as i32 as u32) as u8;
        (*node).v[1] = (edge_flags as u32 & EDGE_ALL_TOP_HAS_RIGHT as i32 as u32) as u8;
        (*nwc).h4 = EDGE_ALL_LEFT_HAS_BOTTOM as i32 as u8;
        (*nwc).v4 = EDGE_ALL_TOP_HAS_RIGHT as i32 as u8;
        if bl as u32 == BL_16X16 as i32 as u32 {
            (*nwc).h4 = ((*nwc).h4 as u32
                | edge_flags as u32 & EDGE_I420_TOP_HAS_RIGHT as i32 as u32)
                as u8;
            (*nwc).v4 = ((*nwc).v4 as u32
                | edge_flags as u32
                    & (EDGE_I420_LEFT_HAS_BOTTOM as i32 | EDGE_I422_LEFT_HAS_BOTTOM as i32) as u32)
                as u8;
        }
    };
}
#[cold]
unsafe extern "C" fn init_mode_node(
    nwc: *mut EdgeBranch,
    bl: BlockLevel,
    mem: *mut ModeSelMem,
    top_has_right: i32,
    left_has_bottom: i32,
) {
    init_edges(
        &raw mut (*nwc).node,
        bl,
        ((if top_has_right != 0 {
            EDGE_ALL_TOP_HAS_RIGHT as i32
        } else {
            0
        }) | (if left_has_bottom != 0 {
            EDGE_ALL_LEFT_HAS_BOTTOM as i32
        } else {
            0
        })) as EdgeFlags,
    );
    if bl as u32 == BL_16X16 as i32 as u32 {
        let mut n: i32 = 0;
        while n < 4 {
            let fresh0 = (*mem).nt;
            (*mem).nt = ((*mem).nt).offset(1);
            let nt: *mut EdgeTip = fresh0;
            (*nwc).split_offset[n as usize] = (nt as usize).wrapping_sub(nwc as usize) as u16;
            init_edges(
                &raw mut (*nt).node,
                (bl as u32).wrapping_add(1 as u32) as BlockLevel,
                ((if n == 3 || n == 1 && top_has_right == 0 {
                    0
                } else {
                    EDGE_ALL_TOP_HAS_RIGHT as i32
                }) | (if !(n == 0 || n == 2 && left_has_bottom != 0) {
                    0
                } else {
                    EDGE_ALL_LEFT_HAS_BOTTOM as i32
                })) as EdgeFlags,
            );
            n += 1;
        }
    } else {
        let mut n_0: i32 = 0;
        while n_0 < 4 {
            let fresh1 = (*mem).nwc[bl as usize];
            (*mem).nwc[bl as usize] = ((*mem).nwc[bl as usize]).offset(1);
            let nwc_child: *mut EdgeBranch = fresh1;
            (*nwc).split_offset[n_0 as usize] =
                (nwc_child as usize).wrapping_sub(nwc as usize) as u16;
            init_mode_node(
                nwc_child,
                (bl as u32).wrapping_add(1 as u32) as BlockLevel,
                mem,
                !(n_0 == 3 || n_0 == 1 && top_has_right == 0) as i32,
                (n_0 == 0 || n_0 == 2 && left_has_bottom != 0) as i32,
            );
            n_0 += 1;
        }
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_dav1d_init_intra_edge_tree"
)]
#[cold]
pub unsafe extern "C" fn dav1d_init_intra_edge_tree() {
    let mut mem: ModeSelMem = ModeSelMem {
        nwc: [0 as *mut EdgeBranch; 3],
        nt: 0 as *mut EdgeTip,
    };
    mem.nwc[BL_128X128 as i32 as usize] = &raw mut *core::ptr::addr_of_mut!(nodes.0.branch_sb128)
        .cast::<EdgeBranch>()
        .offset(1) as *mut EdgeBranch;
    mem.nwc[BL_64X64 as i32 as usize] = &raw mut *core::ptr::addr_of_mut!(nodes.0.branch_sb128)
        .cast::<EdgeBranch>()
        .offset((1 + 4) as isize) as *mut EdgeBranch;
    mem.nwc[BL_32X32 as i32 as usize] = &raw mut *core::ptr::addr_of_mut!(nodes.0.branch_sb128)
        .cast::<EdgeBranch>()
        .offset((1 + 4 + 16) as isize) as *mut EdgeBranch;
    mem.nt = core::ptr::addr_of_mut!(nodes.0.tip_sb128).cast::<EdgeTip>();
    init_mode_node(
        core::ptr::addr_of_mut!(nodes.0.branch_sb128).cast::<EdgeBranch>(),
        BL_128X128,
        &raw mut mem,
        1,
        0,
    );
    if !(mem.nwc[BL_128X128 as i32 as usize]
        == &raw mut *core::ptr::addr_of_mut!(nodes.0.branch_sb128)
            .cast::<EdgeBranch>()
            .offset((1 + 4) as isize) as *mut EdgeBranch) as i32 as core::ffi::c_long
        != 0
    {
        crate::platform::assertion(
            (::core::mem::transmute::<[u8; 27], [core::ffi::c_char; 27]>(
                *b"dav1d_init_intra_edge_tree\0",
            ))
            .as_ptr(),
            b"intra_edge.c\0" as *const u8 as *const core::ffi::c_char,
            135,
            b"mem.nwc[BL_128X128] == &raw const nodes.branch_sb128[1 + 4]\0" as *const u8
                as *const core::ffi::c_char,
        );
    } else {
    };
    if !(mem.nwc[BL_64X64 as i32 as usize]
        == &raw mut *core::ptr::addr_of_mut!(nodes.0.branch_sb128)
            .cast::<EdgeBranch>()
            .offset((1 + 4 + 16) as isize) as *mut EdgeBranch) as i32 as core::ffi::c_long
        != 0
    {
        crate::platform::assertion(
            (::core::mem::transmute::<[u8; 27], [core::ffi::c_char; 27]>(
                *b"dav1d_init_intra_edge_tree\0",
            ))
            .as_ptr(),
            b"intra_edge.c\0" as *const u8 as *const core::ffi::c_char,
            136,
            b"mem.nwc[BL_64X64] == &raw const nodes.branch_sb128[1 + 4 + 16]\0" as *const u8
                as *const core::ffi::c_char,
        );
    } else {
    };
    if !(mem.nwc[BL_32X32 as i32 as usize]
        == &raw mut *core::ptr::addr_of_mut!(nodes.0.branch_sb128)
            .cast::<EdgeBranch>()
            .offset((1 + 4 + 16 + 64) as isize) as *mut EdgeBranch) as i32
        as core::ffi::c_long
        != 0
    {
        crate::platform::assertion(
            (::core::mem::transmute::<[u8; 27], [core::ffi::c_char; 27]>(
                *b"dav1d_init_intra_edge_tree\0",
            ))
            .as_ptr(),
            b"intra_edge.c\0" as *const u8 as *const core::ffi::c_char,
            137,
            b"mem.nwc[BL_32X32] == &raw const nodes.branch_sb128[1 + 4 + 16 + 64]\0" as *const u8
                as *const core::ffi::c_char,
        );
    } else {
    };
    if !(mem.nt
        == &raw mut *core::ptr::addr_of_mut!(nodes.0.tip_sb128)
            .cast::<EdgeTip>()
            .offset(256) as *mut EdgeTip) as i32 as core::ffi::c_long
        != 0
    {
        crate::platform::assertion(
            (::core::mem::transmute::<[u8; 27], [core::ffi::c_char; 27]>(
                *b"dav1d_init_intra_edge_tree\0",
            ))
            .as_ptr(),
            b"intra_edge.c\0" as *const u8 as *const core::ffi::c_char,
            138,
            b"mem.nt == &raw const nodes.tip_sb128[256]\0" as *const u8 as *const core::ffi::c_char,
        );
    } else {
    };
    mem.nwc[BL_128X128 as i32 as usize] = 0 as *mut EdgeBranch;
    mem.nwc[BL_64X64 as i32 as usize] = &raw mut *core::ptr::addr_of_mut!(nodes.0.branch_sb64)
        .cast::<EdgeBranch>()
        .offset(1) as *mut EdgeBranch;
    mem.nwc[BL_32X32 as i32 as usize] = &raw mut *core::ptr::addr_of_mut!(nodes.0.branch_sb64)
        .cast::<EdgeBranch>()
        .offset((1 + 4) as isize) as *mut EdgeBranch;
    mem.nt = core::ptr::addr_of_mut!(nodes.0.tip_sb64).cast::<EdgeTip>();
    init_mode_node(
        core::ptr::addr_of_mut!(nodes.0.branch_sb64).cast::<EdgeBranch>(),
        BL_64X64,
        &raw mut mem,
        1,
        0,
    );
    if !(mem.nwc[BL_64X64 as i32 as usize]
        == &raw mut *core::ptr::addr_of_mut!(nodes.0.branch_sb64)
            .cast::<EdgeBranch>()
            .offset((1 + 4) as isize) as *mut EdgeBranch) as i32 as core::ffi::c_long
        != 0
    {
        crate::platform::assertion(
            (::core::mem::transmute::<[u8; 27], [core::ffi::c_char; 27]>(
                *b"dav1d_init_intra_edge_tree\0",
            ))
            .as_ptr(),
            b"intra_edge.c\0" as *const u8 as *const core::ffi::c_char,
            145,
            b"mem.nwc[BL_64X64] == &raw const nodes.branch_sb64[1 + 4]\0" as *const u8
                as *const core::ffi::c_char,
        );
    } else {
    };
    if !(mem.nwc[BL_32X32 as i32 as usize]
        == &raw mut *core::ptr::addr_of_mut!(nodes.0.branch_sb64)
            .cast::<EdgeBranch>()
            .offset((1 + 4 + 16) as isize) as *mut EdgeBranch) as i32 as core::ffi::c_long
        != 0
    {
        crate::platform::assertion(
            (::core::mem::transmute::<[u8; 27], [core::ffi::c_char; 27]>(
                *b"dav1d_init_intra_edge_tree\0",
            ))
            .as_ptr(),
            b"intra_edge.c\0" as *const u8 as *const core::ffi::c_char,
            146,
            b"mem.nwc[BL_32X32] == &raw const nodes.branch_sb64[1 + 4 + 16]\0" as *const u8
                as *const core::ffi::c_char,
        );
    } else {
    };
    if !(mem.nt
        == &raw mut *core::ptr::addr_of_mut!(nodes.0.tip_sb64)
            .cast::<EdgeTip>()
            .offset(64) as *mut EdgeTip) as i32 as core::ffi::c_long
        != 0
    {
        crate::platform::assertion(
            (::core::mem::transmute::<[u8; 27], [core::ffi::c_char; 27]>(
                *b"dav1d_init_intra_edge_tree\0",
            ))
            .as_ptr(),
            b"intra_edge.c\0" as *const u8 as *const core::ffi::c_char,
            147,
            b"mem.nt == &raw const nodes.tip_sb64[64]\0" as *const u8 as *const core::ffi::c_char,
        );
    } else {
    };
}
unsafe extern "C" fn run_static_initializers() {
    dav1d_intra_edge_tree = [
        core::ptr::addr_of_mut!(nodes.0.branch_sb128).cast::<EdgeBranch>() as *mut EdgeNode
            as *const EdgeNode,
        core::ptr::addr_of_mut!(nodes.0.branch_sb64).cast::<EdgeBranch>() as *mut EdgeNode
            as *const EdgeNode,
    ];
}
#[used]
#[cfg_attr(target_os = "linux", link_section = ".init_array")]
#[cfg_attr(target_os = "windows", link_section = ".CRT$XCU")]
#[cfg_attr(target_os = "macos", link_section = "__DATA,__mod_init_func")]
#[cfg_attr(libavif_rs_asan, sanitize(address = "off"))]
static INIT_ARRAY: [unsafe extern "C" fn(); 1] = [run_static_initializers];
