/*
 * Copyright (c) 2019, Alliance for Open Media. All rights reserved.
 *
 * This source code is subject to the terms of the BSD 2 Clause License and
 * the Alliance for Open Media Patent License 1.0. If the BSD 2 Clause License
 * was not distributed with this source code in the LICENSE file, you can
 * obtain it at www.aomedia.org/license/software. If the Alliance for Open
 * Media Patent License 1.0 was not distributed with this source code in the
 * PATENTS file, you can obtain it at www.aomedia.org/license/patent.
 */

// Ported from upstream/aom/av1/encoder/gop_structure.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::aom::aom_codec::aom_internal_error;
use crate::av1::encoder::av1_ext_ratectrl::av1_extrc_get_gop_decision;
use crate::av1::encoder::pass2_strategy::av1_calc_arf_boost;
use crate::av1::encoder::types::*;
use crate::types::*;
use libc::memset;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct FRAME_REORDER_INFO {
    pub start: i32,
    pub end: i32,
    pub display_index: i32,
}
unsafe extern "C-unwind" fn set_frame_parallel_level(
    frame_parallel_level: *mut i32,
    parallel_frame_count: *mut i32,
    max_parallel_frames: i32,
) {
    if cfg!(debug_assertions) as i32 != 0 && !(*parallel_frame_count > 0) {
        crate::platform::ferrisma_assert_fail(
            b"*parallel_frame_count > 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/gop_structure.c\0" as *const u8 as *const core::ffi::c_char,
            35 as u32,
            (::core::mem::transmute::<[u8; 25], [core::ffi::c_char; 25]>(
                *b"set_frame_parallel_level\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    *frame_parallel_level = 1 + (*parallel_frame_count > 1) as i32;
    *parallel_frame_count += 1;
    if *parallel_frame_count > max_parallel_frames {
        *parallel_frame_count = 1;
    }
}
unsafe extern "C-unwind" fn set_src_offset(
    gf_group: *mut GF_GROUP,
    first_frame_index: *mut i32,
    cur_frame_idx: i32,
    frame_ind: i32,
) {
    if (*gf_group).frame_parallel_level[frame_ind as usize] > 0 {
        if (*gf_group).frame_parallel_level[frame_ind as usize] == 1 {
            *first_frame_index = cur_frame_idx;
        }
        (*gf_group).src_offset[frame_ind as usize] = cur_frame_idx
            + (*gf_group).arf_src_offset[frame_ind as usize] as i32
            - *first_frame_index;
    }
}
#[inline]
unsafe extern "C-unwind" fn set_params_for_leaf_frames(
    twopass: *const TWO_PASS,
    twopass_frame: *const TWO_PASS_FRAME,
    p_rc: *const PRIMARY_RATE_CONTROL,
    frame_info: *mut FRAME_INFO,
    gf_group: *mut GF_GROUP,
    cur_frame_idx: *mut i32,
    frame_ind: *mut i32,
    parallel_frame_count: *mut i32,
    max_parallel_frames: i32,
    do_frame_parallel_encode: i32,
    first_frame_index: *mut i32,
    cur_disp_index: *mut i32,
    layer_depth: i32,
    start: i32,
    end: i32,
    scale_max_boost: bool,
) {
    (*gf_group).update_type[*frame_ind as usize] = LF_UPDATE as i32 as FRAME_UPDATE_TYPE;
    (*gf_group).arf_src_offset[*frame_ind as usize] = 0 as u8;
    (*gf_group).cur_frame_idx[*frame_ind as usize] = *cur_frame_idx as u8;
    (*gf_group).layer_depth[*frame_ind as usize] = MAX_ARF_LAYERS;
    (*gf_group).frame_type[*frame_ind as usize] = INTER_FRAME as i32 as FRAME_TYPE;
    (*gf_group).refbuf_state[*frame_ind as usize] = REFBUF_UPDATE as i32 as REFBUF_STATE;
    (*gf_group).max_layer_depth = if (*gf_group).max_layer_depth > layer_depth {
        (*gf_group).max_layer_depth
    } else {
        layer_depth
    };
    (*gf_group).display_idx[*frame_ind as usize] = *cur_disp_index;
    (*gf_group).arf_boost[*frame_ind as usize] = av1_calc_arf_boost(
        twopass,
        twopass_frame,
        p_rc,
        frame_info,
        start,
        end - start,
        0,
        0 as *mut i32,
        0 as *mut i32,
        0,
        scale_max_boost,
    );
    *cur_disp_index += 1;
    if do_frame_parallel_encode != 0 {
        set_frame_parallel_level(
            &raw mut *((*gf_group).frame_parallel_level)
                .as_mut_ptr()
                .offset(*frame_ind as isize),
            parallel_frame_count,
            max_parallel_frames,
        );
        (*gf_group).is_frame_non_ref[*frame_ind as usize] = 1 != 0;
    }
    set_src_offset(gf_group, first_frame_index, *cur_frame_idx, *frame_ind);
    *frame_ind += 1;
    *cur_frame_idx += 1;
}
#[inline]
unsafe extern "C-unwind" fn set_params_for_intnl_overlay_frames(
    gf_group: *mut GF_GROUP,
    cur_frame_idx: *mut i32,
    frame_ind: *mut i32,
    first_frame_index: *mut i32,
    cur_disp_index: *mut i32,
    layer_depth: i32,
) {
    (*gf_group).update_type[*frame_ind as usize] = INTNL_OVERLAY_UPDATE as i32 as FRAME_UPDATE_TYPE;
    (*gf_group).arf_src_offset[*frame_ind as usize] = 0 as u8;
    (*gf_group).cur_frame_idx[*frame_ind as usize] = *cur_frame_idx as u8;
    (*gf_group).layer_depth[*frame_ind as usize] = layer_depth;
    (*gf_group).frame_type[*frame_ind as usize] = INTER_FRAME as i32 as FRAME_TYPE;
    (*gf_group).refbuf_state[*frame_ind as usize] = REFBUF_UPDATE as i32 as REFBUF_STATE;
    (*gf_group).display_idx[*frame_ind as usize] = *cur_disp_index;
    *cur_disp_index += 1;
    set_src_offset(gf_group, first_frame_index, *cur_frame_idx, *frame_ind);
    *frame_ind += 1;
    *cur_frame_idx += 1;
}
#[inline]
unsafe extern "C-unwind" fn set_params_for_internal_arfs(
    twopass: *const TWO_PASS,
    twopass_frame: *const TWO_PASS_FRAME,
    p_rc: *const PRIMARY_RATE_CONTROL,
    frame_info: *mut FRAME_INFO,
    gf_group: *mut GF_GROUP,
    cur_frame_idx: *mut i32,
    frame_ind: *mut i32,
    parallel_frame_count: *mut i32,
    max_parallel_frames: i32,
    do_frame_parallel_encode: i32,
    first_frame_index: *mut i32,
    depth_thr: i32,
    cur_disp_idx: *mut i32,
    layer_depth: i32,
    arf_src_offset: i32,
    offset: i32,
    f_frames: i32,
    b_frames: i32,
    scale_max_boost: bool,
) {
    (*gf_group).update_type[*frame_ind as usize] = INTNL_ARF_UPDATE as i32 as FRAME_UPDATE_TYPE;
    (*gf_group).arf_src_offset[*frame_ind as usize] = arf_src_offset as u8;
    (*gf_group).cur_frame_idx[*frame_ind as usize] = *cur_frame_idx as u8;
    (*gf_group).layer_depth[*frame_ind as usize] = layer_depth;
    (*gf_group).frame_type[*frame_ind as usize] = INTER_FRAME as i32 as FRAME_TYPE;
    (*gf_group).refbuf_state[*frame_ind as usize] = REFBUF_UPDATE as i32 as REFBUF_STATE;
    (*gf_group).display_idx[*frame_ind as usize] =
        *cur_disp_idx + (*gf_group).arf_src_offset[*frame_ind as usize] as i32;
    (*gf_group).arf_boost[*frame_ind as usize] = av1_calc_arf_boost(
        twopass,
        twopass_frame,
        p_rc,
        frame_info,
        offset,
        f_frames,
        b_frames,
        0 as *mut i32,
        0 as *mut i32,
        0,
        scale_max_boost,
    );
    if do_frame_parallel_encode != 0 {
        if depth_thr != i32::MAX {
            if cfg!(debug_assertions) as i32 != 0 && !(depth_thr == 3 || depth_thr == 4) {
                crate::platform::ferrisma_assert_fail(
                    b"depth_thr == 3 || depth_thr == 4\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/gop_structure.c\0" as *const u8
                        as *const core::ffi::c_char,
                    138 as u32,
                    (::core::mem::transmute::<[u8; 29], [core::ffi::c_char; 29]>(
                        *b"set_params_for_internal_arfs\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            if cfg!(debug_assertions) as i32 != 0 && !(!(depth_thr == 3) || layer_depth == 4) {
                crate::platform::ferrisma_assert_fail(
                    b"IMPLIES(depth_thr == 3, layer_depth == 4)\0" as *const u8
                        as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/gop_structure.c\0" as *const u8
                        as *const core::ffi::c_char,
                    139 as u32,
                    (::core::mem::transmute::<[u8; 29], [core::ffi::c_char; 29]>(
                        *b"set_params_for_internal_arfs\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            if cfg!(debug_assertions) as i32 != 0 && !(!(depth_thr == 4) || layer_depth == 5) {
                crate::platform::ferrisma_assert_fail(
                    b"IMPLIES(depth_thr == 4, layer_depth == 5)\0" as *const u8
                        as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/gop_structure.c\0" as *const u8
                        as *const core::ffi::c_char,
                    140 as u32,
                    (::core::mem::transmute::<[u8; 29], [core::ffi::c_char; 29]>(
                        *b"set_params_for_internal_arfs\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            if (*gf_group).layer_depth[(*frame_ind - 1) as usize] != layer_depth {
                (*gf_group).frame_parallel_level[*frame_ind as usize] = 1;
            } else {
                if cfg!(debug_assertions) as i32 != 0
                    && !((*gf_group).frame_parallel_level[(*frame_ind - 1) as usize] == 1)
                {
                    crate::platform::ferrisma_assert_fail(
                        b"gf_group->frame_parallel_level[(*frame_ind) - 1] == 1\0" as *const u8
                            as *const core::ffi::c_char,
                        b"upstream/aom/av1/encoder/gop_structure.c\0" as *const u8
                            as *const core::ffi::c_char,
                        147 as u32,
                        (::core::mem::transmute::<[u8; 29], [core::ffi::c_char; 29]>(
                            *b"set_params_for_internal_arfs\0",
                        ))
                        .as_ptr(),
                    );
                } else {
                };
                (*gf_group).frame_parallel_level[*frame_ind as usize] = 2;
                (*gf_group).skip_frame_refresh[*frame_ind as usize][0] =
                    (*gf_group).display_idx[(*frame_ind - 1) as usize];
                (*gf_group).skip_frame_refresh[*frame_ind as usize][1] =
                    (*gf_group).display_idx[(*frame_ind - 2) as usize];
                (*gf_group).skip_frame_as_ref[*frame_ind as usize] =
                    (*gf_group).display_idx[(*frame_ind - 1) as usize];
            }
        }
        if *parallel_frame_count > 1 && *parallel_frame_count <= max_parallel_frames {
            if ((*gf_group).arf_src_offset[*frame_ind as usize] as i32) < TF_LOOKAHEAD_IDX_THR {
                (*gf_group).frame_parallel_level[*frame_ind as usize] = 2;
            }
            *parallel_frame_count = 1;
        }
    }
    set_src_offset(gf_group, first_frame_index, *cur_frame_idx, *frame_ind);
    *frame_ind += 1;
}
unsafe extern "C-unwind" fn set_multi_layer_params_for_fp(
    twopass: *const TWO_PASS,
    twopass_frame: *const TWO_PASS_FRAME,
    gf_group: *mut GF_GROUP,
    p_rc: *const PRIMARY_RATE_CONTROL,
    rc: *mut RATE_CONTROL,
    frame_info: *mut FRAME_INFO,
    mut start: i32,
    end: i32,
    cur_frame_idx: *mut i32,
    frame_ind: *mut i32,
    parallel_frame_count: *mut i32,
    max_parallel_frames: i32,
    do_frame_parallel_encode: i32,
    first_frame_index: *mut i32,
    depth_thr: i32,
    cur_disp_idx: *mut i32,
    layer_depth: i32,
    scale_max_boost: bool,
) {
    let num_frames_to_process: i32 = end - start;
    if layer_depth > (*gf_group).max_layer_depth_allowed || num_frames_to_process < 3 {
        while start < end {
            set_params_for_leaf_frames(
                twopass,
                twopass_frame,
                p_rc,
                frame_info,
                gf_group,
                cur_frame_idx,
                frame_ind,
                parallel_frame_count,
                max_parallel_frames,
                do_frame_parallel_encode,
                first_frame_index,
                cur_disp_idx,
                layer_depth,
                start,
                end,
                scale_max_boost,
            );
            start += 1;
        }
    } else {
        let m: i32 = (start + end - 1) / 2;
        let arf_src_offset: i32 = m - start;
        set_params_for_internal_arfs(
            twopass,
            twopass_frame,
            p_rc,
            frame_info,
            gf_group,
            cur_frame_idx,
            frame_ind,
            parallel_frame_count,
            max_parallel_frames,
            do_frame_parallel_encode,
            first_frame_index,
            i32::MAX,
            cur_disp_idx,
            layer_depth,
            arf_src_offset,
            m,
            end - m,
            m - start,
            scale_max_boost,
        );
        if layer_depth >= depth_thr {
            let m1: i32 = (m + start - 1) / 2;
            let m2: i32 = (m + 1 + end) / 2;
            let arf_src_offsets: [i32; 2] = [m1 - start, m2 - start];
            let offset: [i32; 2] = [m1, m2];
            let f_frames: [i32; 2] = [m - m1, end - m2];
            let b_frames: [i32; 2] = [m1 - start, m2 - (m + 1)];
            let mut i: i32 = 0;
            while i < 2 {
                set_params_for_internal_arfs(
                    twopass,
                    twopass_frame,
                    p_rc,
                    frame_info,
                    gf_group,
                    cur_frame_idx,
                    frame_ind,
                    parallel_frame_count,
                    max_parallel_frames,
                    do_frame_parallel_encode,
                    first_frame_index,
                    depth_thr,
                    cur_disp_idx,
                    layer_depth + 1,
                    arf_src_offsets[i as usize],
                    offset[i as usize],
                    f_frames[i as usize],
                    b_frames[i as usize],
                    scale_max_boost,
                );
                i += 1;
            }
            let start_idx: [i32; 4] = [start, m1 + 1, m + 1, end - 1];
            let end_idx: [i32; 4] = [m1, m, m2, end];
            let layer_depth_for_intnl_overlay: [i32; 4] =
                [layer_depth + 1, layer_depth, layer_depth + 1, INVALID_IDX];
            let mut i_0: i32 = 0;
            while i_0 < 4 {
                set_multi_layer_params_for_fp(
                    twopass,
                    twopass_frame,
                    gf_group,
                    p_rc,
                    rc,
                    frame_info,
                    start_idx[i_0 as usize],
                    end_idx[i_0 as usize],
                    cur_frame_idx,
                    frame_ind,
                    parallel_frame_count,
                    max_parallel_frames,
                    do_frame_parallel_encode,
                    first_frame_index,
                    depth_thr,
                    cur_disp_idx,
                    layer_depth + 2,
                    scale_max_boost,
                );
                if layer_depth_for_intnl_overlay[i_0 as usize] != INVALID_IDX {
                    set_params_for_intnl_overlay_frames(
                        gf_group,
                        cur_frame_idx,
                        frame_ind,
                        first_frame_index,
                        cur_disp_idx,
                        layer_depth_for_intnl_overlay[i_0 as usize],
                    );
                }
                i_0 += 1;
            }
            return;
        }
        set_multi_layer_params_for_fp(
            twopass,
            twopass_frame,
            gf_group,
            p_rc,
            rc,
            frame_info,
            start,
            m,
            cur_frame_idx,
            frame_ind,
            parallel_frame_count,
            max_parallel_frames,
            do_frame_parallel_encode,
            first_frame_index,
            depth_thr,
            cur_disp_idx,
            layer_depth + 1,
            scale_max_boost,
        );
        set_params_for_intnl_overlay_frames(
            gf_group,
            cur_frame_idx,
            frame_ind,
            first_frame_index,
            cur_disp_idx,
            layer_depth,
        );
        set_multi_layer_params_for_fp(
            twopass,
            twopass_frame,
            gf_group,
            p_rc,
            rc,
            frame_info,
            m + 1,
            end,
            cur_frame_idx,
            frame_ind,
            parallel_frame_count,
            max_parallel_frames,
            do_frame_parallel_encode,
            first_frame_index,
            depth_thr,
            cur_disp_idx,
            layer_depth + 1,
            scale_max_boost,
        );
    };
}
#[inline]
unsafe extern "C-unwind" fn fill_arf_frame_stats(
    arf_frame_stats: *mut FRAME_REORDER_INFO,
    arf_frame_index: i32,
    display_idx: i32,
    start: i32,
    end: i32,
) {
    (*arf_frame_stats.offset(arf_frame_index as isize)).start = start;
    (*arf_frame_stats.offset(arf_frame_index as isize)).end = end;
    (*arf_frame_stats.offset(arf_frame_index as isize)).display_index = display_idx;
}
#[inline]
unsafe extern "C-unwind" fn set_params_for_internal_arfs_in_gf14(
    gf_group: *mut GF_GROUP,
    arf_frame_stats: *mut FRAME_REORDER_INFO,
    cur_frame_idx: *mut i32,
    cur_disp_idx: *mut i32,
    frame_ind: *mut i32,
    count_arf_frames: *mut i32,
    doh_gf_index_map: *mut i32,
    start: i32,
    end: i32,
    layer_depth: i32,
    layer_with_parallel_encodes: i32,
) {
    let index: i32 = (start + end - 1) / 2;
    (*gf_group).update_type[*frame_ind as usize] = INTNL_ARF_UPDATE as i32 as FRAME_UPDATE_TYPE;
    (*gf_group).arf_src_offset[*frame_ind as usize] = (index - 1) as u8;
    (*gf_group).cur_frame_idx[*frame_ind as usize] = *cur_frame_idx as u8;
    (*gf_group).layer_depth[*frame_ind as usize] = layer_depth;
    (*gf_group).frame_type[*frame_ind as usize] = INTER_FRAME as i32 as FRAME_TYPE;
    (*gf_group).refbuf_state[*frame_ind as usize] = REFBUF_UPDATE as i32 as REFBUF_STATE;
    (*gf_group).display_idx[*frame_ind as usize] =
        *cur_disp_idx + (*gf_group).arf_src_offset[*frame_ind as usize] as i32;
    *doh_gf_index_map.offset(index as isize) = *frame_ind;
    if layer_with_parallel_encodes != 0 {
        if cfg!(debug_assertions) as i32 != 0 && !(layer_depth == 4) {
            crate::platform::ferrisma_assert_fail(
                b"layer_depth == 4\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/gop_structure.c\0" as *const u8
                    as *const core::ffi::c_char,
                314 as u32,
                (::core::mem::transmute::<[u8; 37], [core::ffi::c_char; 37]>(
                    *b"set_params_for_internal_arfs_in_gf14\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        if (*gf_group).layer_depth[(*frame_ind - 1) as usize] != layer_depth {
            (*gf_group).frame_parallel_level[*frame_ind as usize] = 1;
        } else {
            if cfg!(debug_assertions) as i32 != 0
                && !((*gf_group).frame_parallel_level[(*frame_ind - 1) as usize] == 1)
            {
                crate::platform::ferrisma_assert_fail(
                    b"gf_group->frame_parallel_level[(*frame_ind) - 1] == 1\0" as *const u8
                        as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/gop_structure.c\0" as *const u8
                        as *const core::ffi::c_char,
                    322 as u32,
                    (::core::mem::transmute::<[u8; 37], [core::ffi::c_char; 37]>(
                        *b"set_params_for_internal_arfs_in_gf14\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            (*gf_group).frame_parallel_level[*frame_ind as usize] = 2;
            (*gf_group).skip_frame_as_ref[*frame_ind as usize] =
                (*gf_group).display_idx[(*frame_ind - 1) as usize];
        }
    }
    *frame_ind += 1;
    fill_arf_frame_stats(arf_frame_stats, *count_arf_frames, index, start, end);
    *count_arf_frames += 1;
}
#[inline]
unsafe extern "C-unwind" fn set_params_for_cur_layer_frames(
    gf_group: *mut GF_GROUP,
    arf_frame_stats: *mut FRAME_REORDER_INFO,
    cur_frame_idx: *mut i32,
    cur_disp_idx: *mut i32,
    frame_ind: *mut i32,
    count_arf_frames: *mut i32,
    doh_gf_index_map: *mut i32,
    num_dir: i32,
    node_start: i32,
    node_end: i32,
    layer_depth: i32,
) {
    if cfg!(debug_assertions) as i32 != 0 && !(num_dir < 3) {
        crate::platform::ferrisma_assert_fail(
            b"num_dir < 3\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/gop_structure.c\0" as *const u8 as *const core::ffi::c_char,
            344 as u32,
            (::core::mem::transmute::<[u8; 32], [core::ffi::c_char; 32]>(
                *b"set_params_for_cur_layer_frames\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let mut start: i32 = 0;
    let mut end: i32 = 0;
    let mut i: i32 = node_start;
    while i < node_end {
        let mut dir: i32 = 0;
        while dir < num_dir {
            if dir == 0 {
                start = (*arf_frame_stats.offset(i as isize)).start;
                end = (*arf_frame_stats.offset(i as isize)).display_index;
            } else {
                start = (*arf_frame_stats.offset(i as isize)).display_index + 1;
                end = (*arf_frame_stats.offset(i as isize)).end;
            }
            let num_frames_to_process: i32 = end - start;
            if num_frames_to_process >= 3 {
                let layer_with_parallel_encodes: i32 = (layer_depth == 4) as i32;
                set_params_for_internal_arfs_in_gf14(
                    gf_group,
                    arf_frame_stats,
                    cur_frame_idx,
                    cur_disp_idx,
                    frame_ind,
                    count_arf_frames,
                    doh_gf_index_map,
                    start,
                    end,
                    layer_depth,
                    layer_with_parallel_encodes,
                );
            }
            dir += 1;
        }
        i += 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn set_multi_layer_params_for_gf14(
    twopass: *const TWO_PASS,
    twopass_frame: *const TWO_PASS_FRAME,
    p_rc: *const PRIMARY_RATE_CONTROL,
    frame_info: *mut FRAME_INFO,
    gf_group: *mut GF_GROUP,
    arf_frame_stats: *mut FRAME_REORDER_INFO,
    cur_frame_idx: *mut i32,
    frame_ind: *mut i32,
    count_arf_frames: *mut i32,
    doh_gf_index_map: *mut i32,
    parallel_frame_count: *mut i32,
    first_frame_index: *mut i32,
    cur_disp_index: *mut i32,
    gf_interval: i32,
    layer_depth: i32,
    max_parallel_frames: i32,
    scale_max_boost: bool,
) {
    if cfg!(debug_assertions) as i32 != 0 && !(layer_depth == 2) {
        crate::platform::ferrisma_assert_fail(
            b"layer_depth == 2\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/gop_structure.c\0" as *const u8 as *const core::ffi::c_char,
            387 as u32,
            (::core::mem::transmute::<[u8; 32], [core::ffi::c_char; 32]>(
                *b"set_multi_layer_params_for_gf14\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !((*gf_group).max_layer_depth_allowed >= 4) {
        crate::platform::ferrisma_assert_fail(
            b"gf_group->max_layer_depth_allowed >= 4\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/gop_structure.c\0" as *const u8 as *const core::ffi::c_char,
            388 as u32,
            (::core::mem::transmute::<[u8; 32], [core::ffi::c_char; 32]>(
                *b"set_multi_layer_params_for_gf14\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let mut layer: i32 = 0;
    let mut node_start: i32 = 0;
    let mut node_end: i32 = 0;
    let max_layer_depth: i32 = 4;
    layer = layer_depth;
    while layer <= max_layer_depth {
        node_start = node_end;
        node_end = *count_arf_frames;
        let num_dir: i32 = if layer == 2 { 1 } else { 2 };
        set_params_for_cur_layer_frames(
            gf_group,
            arf_frame_stats,
            cur_frame_idx,
            cur_disp_index,
            frame_ind,
            count_arf_frames,
            doh_gf_index_map,
            num_dir,
            node_start,
            node_end,
            layer,
        );
        layer += 1;
    }
    let mut i: i32 = 1;
    while i < gf_interval {
        if *doh_gf_index_map.offset(i as isize) == INVALID_IDX {
            set_params_for_leaf_frames(
                twopass,
                twopass_frame,
                p_rc,
                frame_info,
                gf_group,
                cur_frame_idx,
                frame_ind,
                parallel_frame_count,
                max_parallel_frames,
                1,
                first_frame_index,
                cur_disp_index,
                layer,
                0,
                0,
                scale_max_boost,
            );
        } else {
            let intnl_arf_index: i32 = *doh_gf_index_map.offset(i as isize);
            let ld: i32 = (*gf_group).layer_depth[intnl_arf_index as usize];
            set_params_for_intnl_overlay_frames(
                gf_group,
                cur_frame_idx,
                frame_ind,
                first_frame_index,
                cur_disp_index,
                ld,
            );
        }
        i += 1;
    }
}
unsafe extern "C-unwind" fn set_multi_layer_params(
    twopass: *const TWO_PASS,
    twopass_frame: *const TWO_PASS_FRAME,
    gf_group: *mut GF_GROUP,
    p_rc: *const PRIMARY_RATE_CONTROL,
    rc: *mut RATE_CONTROL,
    frame_info: *mut FRAME_INFO,
    mut start: i32,
    end: i32,
    cur_frame_idx: *mut i32,
    frame_ind: *mut i32,
    parallel_frame_count: *mut i32,
    max_parallel_frames: i32,
    do_frame_parallel_encode: i32,
    first_frame_index: *mut i32,
    cur_disp_idx: *mut i32,
    layer_depth: i32,
    scale_max_boost: bool,
) {
    let num_frames_to_process: i32 = end - start;
    if layer_depth > (*gf_group).max_layer_depth_allowed || num_frames_to_process < 3 {
        while start < end {
            (*gf_group).update_type[*frame_ind as usize] = LF_UPDATE as i32 as FRAME_UPDATE_TYPE;
            (*gf_group).arf_src_offset[*frame_ind as usize] = 0 as u8;
            (*gf_group).cur_frame_idx[*frame_ind as usize] = *cur_frame_idx as u8;
            (*gf_group).display_idx[*frame_ind as usize] = *cur_disp_idx;
            (*gf_group).layer_depth[*frame_ind as usize] = MAX_ARF_LAYERS;
            (*gf_group).arf_boost[*frame_ind as usize] = av1_calc_arf_boost(
                twopass,
                twopass_frame,
                p_rc,
                frame_info,
                start,
                end - start,
                0,
                0 as *mut i32,
                0 as *mut i32,
                0,
                scale_max_boost,
            );
            (*gf_group).frame_type[*frame_ind as usize] = INTER_FRAME as i32 as FRAME_TYPE;
            (*gf_group).refbuf_state[*frame_ind as usize] = REFBUF_UPDATE as i32 as REFBUF_STATE;
            (*gf_group).max_layer_depth = if (*gf_group).max_layer_depth > layer_depth {
                (*gf_group).max_layer_depth
            } else {
                layer_depth
            };
            if do_frame_parallel_encode != 0 {
                set_frame_parallel_level(
                    &raw mut *((*gf_group).frame_parallel_level)
                        .as_mut_ptr()
                        .offset(*frame_ind as isize),
                    parallel_frame_count,
                    max_parallel_frames,
                );
                (*gf_group).is_frame_non_ref[*frame_ind as usize] = 1 != 0;
            }
            set_src_offset(gf_group, first_frame_index, *cur_frame_idx, *frame_ind);
            *frame_ind += 1;
            *cur_frame_idx += 1;
            *cur_disp_idx += 1;
            start += 1;
        }
    } else {
        let m: i32 = (start + end - 1) / 2;
        (*gf_group).update_type[*frame_ind as usize] = INTNL_ARF_UPDATE as i32 as FRAME_UPDATE_TYPE;
        (*gf_group).arf_src_offset[*frame_ind as usize] = (m - start) as u8;
        (*gf_group).cur_frame_idx[*frame_ind as usize] = *cur_frame_idx as u8;
        (*gf_group).display_idx[*frame_ind as usize] =
            *cur_disp_idx + (*gf_group).arf_src_offset[*frame_ind as usize] as i32;
        (*gf_group).layer_depth[*frame_ind as usize] = layer_depth;
        (*gf_group).frame_type[*frame_ind as usize] = INTER_FRAME as i32 as FRAME_TYPE;
        (*gf_group).refbuf_state[*frame_ind as usize] = REFBUF_UPDATE as i32 as REFBUF_STATE;
        if do_frame_parallel_encode != 0 {
            if *parallel_frame_count > 1 && *parallel_frame_count <= max_parallel_frames {
                if ((*gf_group).arf_src_offset[*frame_ind as usize] as i32) < TF_LOOKAHEAD_IDX_THR {
                    (*gf_group).frame_parallel_level[*frame_ind as usize] = 2;
                }
                *parallel_frame_count = 1;
            }
        }
        set_src_offset(gf_group, first_frame_index, *cur_frame_idx, *frame_ind);
        (*gf_group).arf_boost[*frame_ind as usize] = av1_calc_arf_boost(
            twopass,
            twopass_frame,
            p_rc,
            frame_info,
            m,
            end - m,
            m - start,
            0 as *mut i32,
            0 as *mut i32,
            0,
            scale_max_boost,
        );
        *frame_ind += 1;
        set_multi_layer_params(
            twopass,
            twopass_frame,
            gf_group,
            p_rc,
            rc,
            frame_info,
            start,
            m,
            cur_frame_idx,
            frame_ind,
            parallel_frame_count,
            max_parallel_frames,
            do_frame_parallel_encode,
            first_frame_index,
            cur_disp_idx,
            layer_depth + 1,
            scale_max_boost,
        );
        (*gf_group).update_type[*frame_ind as usize] =
            INTNL_OVERLAY_UPDATE as i32 as FRAME_UPDATE_TYPE;
        (*gf_group).arf_src_offset[*frame_ind as usize] = 0 as u8;
        (*gf_group).cur_frame_idx[*frame_ind as usize] = *cur_frame_idx as u8;
        (*gf_group).display_idx[*frame_ind as usize] = *cur_disp_idx;
        (*gf_group).arf_boost[*frame_ind as usize] = 0;
        (*gf_group).layer_depth[*frame_ind as usize] = layer_depth;
        (*gf_group).frame_type[*frame_ind as usize] = INTER_FRAME as i32 as FRAME_TYPE;
        (*gf_group).refbuf_state[*frame_ind as usize] = REFBUF_UPDATE as i32 as REFBUF_STATE;
        set_src_offset(gf_group, first_frame_index, *cur_frame_idx, *frame_ind);
        *frame_ind += 1;
        *cur_frame_idx += 1;
        *cur_disp_idx += 1;
        set_multi_layer_params(
            twopass,
            twopass_frame,
            gf_group,
            p_rc,
            rc,
            frame_info,
            m + 1,
            end,
            cur_frame_idx,
            frame_ind,
            parallel_frame_count,
            max_parallel_frames,
            do_frame_parallel_encode,
            first_frame_index,
            cur_disp_idx,
            layer_depth + 1,
            scale_max_boost,
        );
    };
}
unsafe extern "C-unwind" fn construct_multi_layer_gf_structure(
    cpi: *mut AV1_COMP,
    twopass: *mut TWO_PASS,
    gf_group: *mut GF_GROUP,
    rc: *mut RATE_CONTROL,
    frame_info: *mut FRAME_INFO,
    baseline_gf_interval: i32,
    first_frame_update_type: FRAME_UPDATE_TYPE,
) -> i32 {
    let p_rc: *mut PRIMARY_RATE_CONTROL = &raw mut (*(*cpi).ppi).p_rc;
    let gf_interval: i32 = baseline_gf_interval - 1;
    let mut frame_index: i32 = 0;
    let mut cur_frame_index: i32 = 0;
    let mut cur_disp_index: i32 = (if first_frame_update_type as i32 == KF_UPDATE as i32 {
        0 as u32
    } else {
        (*cpi).common.current_frame.frame_number
    }) as i32;
    memset(
        ((*gf_group).frame_parallel_level).as_mut_ptr() as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<[i32; 250]>() as usize,
    );
    memset(
        ((*gf_group).is_frame_non_ref).as_mut_ptr() as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<[bool; 250]>() as usize,
    );
    memset(
        ((*gf_group).src_offset).as_mut_ptr() as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<[i32; 250]>() as usize,
    );
    memset(
        ((*gf_group).is_frame_dropped).as_mut_ptr() as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<[bool; 250]>() as usize,
    );
    memset(
        ((*gf_group).skip_frame_refresh).as_mut_ptr() as *mut core::ffi::c_void,
        INVALID_IDX,
        ::core::mem::size_of::<[[i32; 8]; 250]>() as usize,
    );
    memset(
        ((*gf_group).skip_frame_as_ref).as_mut_ptr() as *mut core::ffi::c_void,
        INVALID_IDX,
        ::core::mem::size_of::<[i32; 250]>() as usize,
    );
    let mut kf_decomp: i32 = ((*cpi).oxcf.kf_cfg.enable_keyframe_filtering > 1) as i32;
    if baseline_gf_interval == MAX_STATIC_GF_GROUP_LENGTH {
        kf_decomp = 0;
    }
    if first_frame_update_type as i32 == KF_UPDATE as i32 {
        (*gf_group).update_type[frame_index as usize] = (if kf_decomp != 0 {
            ARF_UPDATE as i32
        } else {
            KF_UPDATE as i32
        }) as FRAME_UPDATE_TYPE;
        (*gf_group).arf_src_offset[frame_index as usize] = 0 as u8;
        (*gf_group).cur_frame_idx[frame_index as usize] = cur_frame_index as u8;
        (*gf_group).layer_depth[frame_index as usize] = 0;
        (*gf_group).frame_type[frame_index as usize] = KEY_FRAME as i32 as FRAME_TYPE;
        (*gf_group).refbuf_state[frame_index as usize] = REFBUF_RESET as i32 as REFBUF_STATE;
        (*gf_group).max_layer_depth = 0;
        (*gf_group).display_idx[frame_index as usize] = cur_disp_index;
        if kf_decomp == 0 {
            cur_disp_index += 1;
        }
        frame_index += 1;
        if kf_decomp != 0 {
            (*gf_group).update_type[frame_index as usize] =
                OVERLAY_UPDATE as i32 as FRAME_UPDATE_TYPE;
            (*gf_group).arf_src_offset[frame_index as usize] = 0 as u8;
            (*gf_group).cur_frame_idx[frame_index as usize] = cur_frame_index as u8;
            (*gf_group).layer_depth[frame_index as usize] = 0;
            (*gf_group).frame_type[frame_index as usize] = INTER_FRAME as i32 as FRAME_TYPE;
            (*gf_group).refbuf_state[frame_index as usize] = REFBUF_UPDATE as i32 as REFBUF_STATE;
            (*gf_group).max_layer_depth = 0;
            (*gf_group).display_idx[frame_index as usize] = cur_disp_index;
            cur_disp_index += 1;
            frame_index += 1;
        }
        cur_frame_index += 1;
    }
    if first_frame_update_type as i32 == GF_UPDATE as i32 {
        (*gf_group).update_type[frame_index as usize] = GF_UPDATE as i32 as FRAME_UPDATE_TYPE;
        (*gf_group).arf_src_offset[frame_index as usize] = 0 as u8;
        (*gf_group).cur_frame_idx[frame_index as usize] = cur_frame_index as u8;
        (*gf_group).layer_depth[frame_index as usize] = 0;
        (*gf_group).frame_type[frame_index as usize] = INTER_FRAME as i32 as FRAME_TYPE;
        (*gf_group).refbuf_state[frame_index as usize] = REFBUF_UPDATE as i32 as REFBUF_STATE;
        (*gf_group).max_layer_depth = 0;
        (*gf_group).display_idx[frame_index as usize] = cur_disp_index;
        cur_disp_index += 1;
        frame_index += 1;
        cur_frame_index += 1;
    }
    let use_altref: i32 = ((*gf_group).max_layer_depth_allowed > 0) as i32;
    let is_fwd_kf: i32 = ((*rc).frames_to_fwd_kf == gf_interval) as i32;
    let sframe_dist: i32 = (*cpi).oxcf.kf_cfg.sframe_dist;
    let sframe_mode: i32 = (*cpi).oxcf.kf_cfg.sframe_mode;
    let sframe_enabled: i32 = (sframe_mode > 0 && sframe_dist > 0) as i32;
    if sframe_enabled != 0 {
        match sframe_mode {
            1 => {
                (*gf_group).is_sframe_due = use_altref != 0;
            }
            2 => {
                (*gf_group).is_sframe_due = ((*gf_group).is_sframe_due as i32
                    | (frame_index != 0 && frame_index % sframe_dist == 0) as i32)
                    != 0;
            }
            _ => {}
        }
    }
    if use_altref != 0 {
        (*gf_group).update_type[frame_index as usize] = ARF_UPDATE as i32 as FRAME_UPDATE_TYPE;
        (*gf_group).arf_src_offset[frame_index as usize] = (gf_interval - cur_frame_index) as u8;
        (*gf_group).cur_frame_idx[frame_index as usize] = cur_frame_index as u8;
        (*gf_group).layer_depth[frame_index as usize] = 1;
        (*gf_group).arf_boost[frame_index as usize] = (*(*cpi).ppi).p_rc.gfu_boost;
        (*gf_group).frame_type[frame_index as usize] = (if is_fwd_kf != 0 {
            KEY_FRAME as i32
        } else if (*gf_group).is_sframe_due as i32 != 0 {
            S_FRAME as i32
        } else {
            INTER_FRAME as i32
        }) as FRAME_TYPE;
        (*gf_group).is_sframe_due = sframe_enabled != 0
            && (*gf_group).frame_type[frame_index as usize] as i32 != S_FRAME as i32;
        (*gf_group).refbuf_state[frame_index as usize] = REFBUF_UPDATE as i32 as REFBUF_STATE;
        (*gf_group).max_layer_depth = 1;
        (*gf_group).arf_index = frame_index;
        (*gf_group).display_idx[frame_index as usize] =
            cur_disp_index + (*gf_group).arf_src_offset[frame_index as usize] as i32;
        frame_index += 1;
    } else {
        (*gf_group).arf_index = -1;
    }
    let mut is_multi_layer_configured: i32 = 0;
    let mut parallel_frame_count: i32 = 1;
    let do_frame_parallel_encode: i32 = ((*(*cpi).ppi).num_fp_contexts > 1
        && use_altref != 0
        && (*gf_group).max_layer_depth_allowed >= 4) as i32;
    let mut first_frame_index: i32 = cur_frame_index;
    let scale_max_boost: bool = (*cpi).oxcf.mode as i32 != REALTIME as i32;
    if do_frame_parallel_encode != 0 {
        let actual_gf_length: i32 = if first_frame_update_type as i32 == KF_UPDATE as i32
            || first_frame_update_type as i32 == GF_UPDATE as i32
        {
            gf_interval
        } else {
            gf_interval + 1
        };
        let disable_gf14_reorder: i32 = 1;
        if actual_gf_length == 14 && disable_gf14_reorder == 0 {
            let mut doh_gf_index_map: [i32; 16] = [0; 16];
            memset(
                &raw mut *doh_gf_index_map.as_mut_ptr().offset(0) as *mut i32
                    as *mut core::ffi::c_void,
                INVALID_IDX,
                (::core::mem::size_of::<i32>() as usize).wrapping_mul(FIXED_GF_INTERVAL as usize),
            );
            let mut arf_frame_stats: [FRAME_REORDER_INFO; 7] = [FRAME_REORDER_INFO {
                start: 0,
                end: 0,
                display_index: 0,
            }; 7];
            fill_arf_frame_stats(
                arf_frame_stats.as_mut_ptr(),
                0,
                actual_gf_length,
                1,
                actual_gf_length,
            );
            let mut count_arf_frames: i32 = 1;
            set_multi_layer_params_for_gf14(
                twopass,
                &raw mut (*cpi).twopass_frame,
                p_rc,
                frame_info,
                gf_group,
                arf_frame_stats.as_mut_ptr(),
                &raw mut cur_frame_index,
                &raw mut frame_index,
                &raw mut count_arf_frames,
                doh_gf_index_map.as_mut_ptr(),
                &raw mut parallel_frame_count,
                &raw mut first_frame_index,
                &raw mut cur_disp_index,
                actual_gf_length,
                use_altref + 1,
                (*(*cpi).ppi).num_fp_contexts,
                scale_max_boost,
            );
            let mut i: i32 = 0;
            while i < actual_gf_length {
                let mut count: i32 = 0;
                if (*gf_group).update_type[i as usize] as i32 == INTNL_ARF_UPDATE as i32 {
                    let mut j: i32 = 0;
                    while j < i {
                        if (*gf_group).display_idx[j as usize] < (*gf_group).display_idx[i as usize]
                            && (*gf_group).update_type[j as usize] as i32 == INTNL_ARF_UPDATE as i32
                        {
                            let fresh0 = count;
                            count = count + 1;
                            (*gf_group).skip_frame_refresh[i as usize][fresh0 as usize] =
                                (*gf_group).display_idx[j as usize];
                        }
                        j += 1;
                    }
                }
                i += 1;
            }
        } else {
            let depth_thr: i32 = if actual_gf_length == 16 {
                3
            } else if actual_gf_length == 32 {
                4
            } else {
                i32::MAX
            };
            set_multi_layer_params_for_fp(
                twopass,
                &raw mut (*cpi).twopass_frame,
                gf_group,
                p_rc,
                rc,
                frame_info,
                cur_frame_index,
                gf_interval,
                &raw mut cur_frame_index,
                &raw mut frame_index,
                &raw mut parallel_frame_count,
                (*(*cpi).ppi).num_fp_contexts,
                do_frame_parallel_encode,
                &raw mut first_frame_index,
                depth_thr,
                &raw mut cur_disp_index,
                use_altref + 1,
                scale_max_boost,
            );
        }
        is_multi_layer_configured = 1;
    }
    if is_multi_layer_configured == 0 {
        set_multi_layer_params(
            twopass,
            &raw mut (*cpi).twopass_frame,
            gf_group,
            p_rc,
            rc,
            frame_info,
            cur_frame_index,
            gf_interval,
            &raw mut cur_frame_index,
            &raw mut frame_index,
            &raw mut parallel_frame_count,
            (*(*cpi).ppi).num_fp_contexts,
            do_frame_parallel_encode,
            &raw mut first_frame_index,
            &raw mut cur_disp_index,
            use_altref + 1,
            scale_max_boost,
        );
    }
    if use_altref != 0 {
        (*gf_group).update_type[frame_index as usize] = OVERLAY_UPDATE as i32 as FRAME_UPDATE_TYPE;
        (*gf_group).arf_src_offset[frame_index as usize] = 0 as u8;
        (*gf_group).cur_frame_idx[frame_index as usize] = cur_frame_index as u8;
        (*gf_group).layer_depth[frame_index as usize] = MAX_ARF_LAYERS;
        (*gf_group).arf_boost[frame_index as usize] = NORMAL_BOOST;
        (*gf_group).frame_type[frame_index as usize] = INTER_FRAME as i32 as FRAME_TYPE;
        (*gf_group).refbuf_state[frame_index as usize] = (if is_fwd_kf != 0 {
            REFBUF_RESET as i32
        } else {
            REFBUF_UPDATE as i32
        }) as REFBUF_STATE;
        (*gf_group).display_idx[frame_index as usize] = cur_disp_index;
        frame_index += 1;
    } else {
        while cur_frame_index <= gf_interval {
            (*gf_group).update_type[frame_index as usize] = LF_UPDATE as i32 as FRAME_UPDATE_TYPE;
            (*gf_group).arf_src_offset[frame_index as usize] = 0 as u8;
            (*gf_group).cur_frame_idx[frame_index as usize] = cur_frame_index as u8;
            (*gf_group).layer_depth[frame_index as usize] = MAX_ARF_LAYERS;
            (*gf_group).arf_boost[frame_index as usize] = NORMAL_BOOST;
            (*gf_group).frame_type[frame_index as usize] = INTER_FRAME as i32 as FRAME_TYPE;
            (*gf_group).refbuf_state[frame_index as usize] = REFBUF_UPDATE as i32 as REFBUF_STATE;
            (*gf_group).max_layer_depth = if (*gf_group).max_layer_depth > 2 {
                (*gf_group).max_layer_depth
            } else {
                2
            };
            set_src_offset(
                gf_group,
                &raw mut first_frame_index,
                cur_frame_index,
                frame_index,
            );
            (*gf_group).display_idx[frame_index as usize] = cur_disp_index;
            cur_disp_index += 1;
            frame_index += 1;
            cur_frame_index += 1;
        }
    }
    if do_frame_parallel_encode != 0 {
        let mut level1_frame_idx: i32 = i32::MAX;
        let mut level2_frame_count: i32 = 0;
        let mut frame_idx: i32 = 0;
        while frame_idx < frame_index {
            if (*gf_group).frame_parallel_level[frame_idx as usize] == 1 {
                if level1_frame_idx != i32::MAX && level2_frame_count == 0 {
                    (*gf_group).frame_parallel_level[level1_frame_idx as usize] = 0;
                }
                level1_frame_idx = frame_idx;
                level2_frame_count = 0;
            }
            if (*gf_group).frame_parallel_level[frame_idx as usize] == 2 {
                level2_frame_count += 1;
            }
            frame_idx += 1;
        }
        if (*gf_group).frame_parallel_level[(frame_index - 2) as usize] == 1 {
            if cfg!(debug_assertions) as i32 != 0
                && !((*gf_group).update_type[(frame_index - 2) as usize] as i32 == LF_UPDATE as i32)
            {
                crate::platform::ferrisma_assert_fail(
                    b"gf_group->update_type[frame_index - 2] == LF_UPDATE\0" as *const u8
                        as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/gop_structure.c\0" as *const u8
                        as *const core::ffi::c_char,
                    812 as u32,
                    (::core::mem::transmute::<[u8; 35], [core::ffi::c_char; 35]>(
                        *b"construct_multi_layer_gf_structure\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            (*gf_group).frame_parallel_level[(frame_index - 2) as usize] = 0;
        }
    }
    let mut gf_idx: i32 = frame_index;
    while gf_idx < MAX_STATIC_GF_GROUP_LENGTH {
        (*gf_group).update_type[gf_idx as usize] = LF_UPDATE as i32 as FRAME_UPDATE_TYPE;
        (*gf_group).arf_src_offset[gf_idx as usize] = 0 as u8;
        (*gf_group).cur_frame_idx[gf_idx as usize] = gf_idx as u8;
        (*gf_group).layer_depth[gf_idx as usize] = MAX_ARF_LAYERS;
        (*gf_group).arf_boost[gf_idx as usize] = NORMAL_BOOST;
        (*gf_group).frame_type[gf_idx as usize] = INTER_FRAME as i32 as FRAME_TYPE;
        (*gf_group).refbuf_state[gf_idx as usize] = REFBUF_UPDATE as i32 as REFBUF_STATE;
        (*gf_group).max_layer_depth = if (*gf_group).max_layer_depth > 2 {
            (*gf_group).max_layer_depth
        } else {
            2
        };
        gf_idx += 1;
    }
    return frame_index;
}
unsafe extern "C-unwind" fn set_ld_layer_depth(gf_group: *mut GF_GROUP, gop_length: i32) {
    let mut log_gop_length: i32 = 0;
    while 1 << log_gop_length < gop_length {
        log_gop_length += 1;
    }
    let mut gf_index: i32 = 0;
    while gf_index < (*gf_group).size {
        let mut count: i32 = 0;
        while count < MAX_ARF_LAYERS {
            if gf_index >> count & 0x1 != 0 {
                break;
            }
            count += 1;
        }
        (*gf_group).layer_depth[gf_index as usize] = if log_gop_length - count > 0 {
            log_gop_length - count
        } else {
            0
        };
        gf_index += 1;
    }
    (*gf_group).max_layer_depth = if log_gop_length < 6 {
        log_gop_length
    } else {
        6
    };
}
unsafe extern "C-unwind" fn construct_gop_structure_from_rc(
    gf_group: *mut GF_GROUP,
    rc_gop_decision: *mut aom_rc_gop_decision_t,
) {
    (*gf_group).size = (*rc_gop_decision).gop_frame_count;
    let mut frame_index: i32 = 0;
    while frame_index < (*gf_group).size {
        let gop_frame_rc: *mut aom_rc_gop_frame_t = &raw mut *((*rc_gop_decision).gop_frame_list)
            .offset(frame_index as isize)
            as *mut aom_rc_gop_frame_t;
        (*gf_group).update_type[frame_index as usize] =
            (*gop_frame_rc).update_type as FRAME_UPDATE_TYPE;
        (*gf_group).layer_depth[frame_index as usize] = (*gop_frame_rc).layer_depth;
        (*gf_group).update_ref_idx[frame_index as usize] = (*gop_frame_rc).update_ref_idx;
        (*gf_group).display_idx[frame_index as usize] = (*gop_frame_rc).order_idx;
        (*gf_group).cur_frame_idx[frame_index as usize] = (*gop_frame_rc).display_idx as u8;
        match (*gf_group).update_type[frame_index as usize] as i32 {
            1 | 5 => {
                (*gf_group).arf_src_offset[frame_index as usize] = 0 as u8;
            }
            3 | 6 => {
                (*gf_group).arf_src_offset[frame_index as usize] =
                    ((*gop_frame_rc).order_idx - (*gop_frame_rc).display_idx) as u8;
            }
            _ => {
                (*gf_group).arf_src_offset[frame_index as usize] = 0 as u8;
            }
        }
        (*gf_group).frame_type[frame_index as usize] = (if (*gop_frame_rc).is_key_frame != 0 {
            KEY_FRAME as i32
        } else {
            INTER_FRAME as i32
        }) as FRAME_TYPE;
        (*gf_group).refbuf_state[frame_index as usize] = (if (*gop_frame_rc).is_key_frame != 0 {
            REFBUF_RESET as i32
        } else {
            REFBUF_UPDATE as i32
        }) as REFBUF_STATE;
        (*gf_group).use_ext_ref_frame_map[frame_index as usize] = 1;
        let mut i: i32 = 0;
        while i < REF_FRAMES as i32 {
            (*gf_group).ref_frame_list[frame_index as usize][i as usize] = INVALID_IDX as i8;
            i += 1;
        }
        let mut i_0: i32 = 0;
        while i_0 < AOM_RC_MAX_REF_FRAMES {
            let ref_name: i32 = (*gop_frame_rc).ref_frame_list.name[i_0 as usize] as i32;
            let buf_idx: i32 = (*gop_frame_rc).ref_frame_list.index[i_0 as usize];
            if ref_name >= LAST_FRAME as i32 && ref_name <= ALTREF_FRAME as i32 {
                (*gf_group).ref_frame_list[frame_index as usize][ref_name as usize] = buf_idx as i8;
            }
            i_0 += 1;
        }
        frame_index += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_gop_setup_structure"
)]
pub unsafe extern "C-unwind" fn av1_gop_setup_structure(cpi: *mut AV1_COMP, is_final_pass: i32) {
    let rc: *mut RATE_CONTROL = &raw mut (*cpi).rc;
    let p_rc: *mut PRIMARY_RATE_CONTROL = &raw mut (*(*cpi).ppi).p_rc;
    let gf_group: *mut GF_GROUP = &raw mut (*(*cpi).ppi).gf_group;
    let twopass: *mut TWO_PASS = &raw mut (*(*cpi).ppi).twopass;
    let frame_info: *mut FRAME_INFO = &raw mut (*cpi).frame_info;
    let key_frame: i32 = ((*rc).frames_since_key == 0) as i32;
    let mut first_frame_update_type: FRAME_UPDATE_TYPE = ARF_UPDATE as i32 as FRAME_UPDATE_TYPE;
    if (*cpi).ext_ratectrl.ready != 0
        && (*cpi).ext_ratectrl.funcs.rc_type as u32 & AOM_RC_GOP as i32 as u32 != 0 as u32
        && ((*cpi).ext_ratectrl.funcs.get_gop_decision).is_some()
        && is_final_pass != 0
    {
        let mut gop_decision: aom_rc_gop_decision_t = aom_rc_gop_decision {
            show_frame_count: 0,
            order_hint_offset: 0,
            global_order_idx_offset: 0,
            global_coding_idx_offset: 0,
            is_scene_cut: 0,
            base_q_ratio: 0.,
            gop_frame_list: 0 as *mut aom_rc_gop_frame_t,
            gop_frame_count: 0,
        };
        let codec_status: aom_codec_err_t =
            av1_extrc_get_gop_decision(&raw mut (*cpi).ext_ratectrl, &raw mut gop_decision);
        if codec_status as u32 != AOM_CODEC_OK as i32 as u32 {
            aom_internal_error(
                (*cpi).common.error,
                codec_status,
                b"av1_extrc_get_gop_decision() failed\0" as *const u8 as *const core::ffi::c_char,
            );
        }
        construct_gop_structure_from_rc(gf_group, &raw mut gop_decision);
        if (*(gop_decision.gop_frame_list).offset(0)).is_key_frame != 0 {
            (*rc).frames_since_key = 0;
        }
    } else {
        if key_frame != 0 {
            first_frame_update_type = KF_UPDATE as i32 as FRAME_UPDATE_TYPE;
            if (*cpi).oxcf.kf_max_pyr_height != -1 {
                (*gf_group).max_layer_depth_allowed =
                    if (*cpi).oxcf.kf_max_pyr_height < (*gf_group).max_layer_depth_allowed {
                        (*cpi).oxcf.kf_max_pyr_height
                    } else {
                        (*gf_group).max_layer_depth_allowed
                    };
            }
        } else if (*(*cpi).ppi).gf_state.arf_gf_boost_lst == 0 {
            first_frame_update_type = GF_UPDATE as i32 as FRAME_UPDATE_TYPE;
        }
        if (*cpi).oxcf.algo_cfg.sharpness == 3 {
            (*gf_group).max_layer_depth_allowed = if (*gf_group).max_layer_depth_allowed < 2 {
                (*gf_group).max_layer_depth_allowed
            } else {
                2
            };
        }
        (*gf_group).size = construct_multi_layer_gf_structure(
            cpi,
            twopass,
            gf_group,
            rc,
            frame_info,
            (*p_rc).baseline_gf_interval,
            first_frame_update_type,
        );
        if (*gf_group).max_layer_depth_allowed == 0 {
            set_ld_layer_depth(gf_group, (*p_rc).baseline_gf_interval);
        }
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_gop_check_forward_keyframe"
)]
pub unsafe extern "C-unwind" fn av1_gop_check_forward_keyframe(
    gf_group: *const GF_GROUP,
    gf_frame_index: i32,
) -> i32 {
    return ((*gf_group).frame_type[gf_frame_index as usize] as i32 == KEY_FRAME as i32
        && (*gf_group).refbuf_state[gf_frame_index as usize] as i32 == REFBUF_UPDATE as i32)
        as i32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_gop_is_second_arf")]
pub unsafe extern "C-unwind" fn av1_gop_is_second_arf(
    gf_group: *const GF_GROUP,
    gf_frame_index: i32,
) -> i32 {
    let arf_src_offset: i32 = (*gf_group).arf_src_offset[gf_frame_index as usize] as i32;
    if (*gf_group).update_type[gf_frame_index as usize] as i32 == INTNL_ARF_UPDATE as i32
        && arf_src_offset >= TF_LOOKAHEAD_IDX_THR
    {
        return 1;
    }
    return 0;
}
