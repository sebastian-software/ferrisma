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

use core::ptr;

use crate::av1::encoder::pass2_strategy::av1_calc_arf_boost;
use crate::av1::encoder::types::*;
use crate::types::*;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct FRAME_REORDER_INFO {
    pub start: i32,
    pub end: i32,
    pub display_index: i32,
}

#[forbid(unsafe_code)]
mod core_impl {
    use super::FRAME_REORDER_INFO;
    use crate::av1::encoder::types::*;
    use crate::platform::c_assert;
    use crate::types::*;

    pub(super) struct GfGroupMut<'a> {
        pub(super) update_type: &'a mut [FRAME_UPDATE_TYPE; 250],
        pub(super) arf_src_offset: &'a mut [u8; 250],
        pub(super) cur_frame_idx: &'a mut [u8; 250],
        pub(super) layer_depth: &'a mut [i32; 250],
        pub(super) arf_boost: &'a mut [i32; 250],
        pub(super) max_layer_depth: i32,
        pub(super) max_layer_depth_allowed: i32,
        pub(super) frame_type: &'a mut [FRAME_TYPE; 250],
        pub(super) refbuf_state: &'a mut [REFBUF_STATE; 250],
        pub(super) arf_index: i32,
        pub(super) size: i32,
        pub(super) src_offset: &'a mut [i32; 250],
        pub(super) display_idx: &'a mut [i32; 250],
        pub(super) frame_parallel_level: &'a mut [i32; 250],
        pub(super) is_frame_non_ref: &'a mut [bool; 250],
        pub(super) is_frame_dropped: &'a mut [bool; 250],
        pub(super) skip_frame_refresh: &'a mut [[i32; 8]; 250],
        pub(super) skip_frame_as_ref: &'a mut [i32; 250],
        pub(super) is_sframe_due: bool,
    }

    pub(super) struct GopSetupConfig {
        pub(super) frames_since_key: i32,
        pub(super) frames_to_fwd_kf: i32,
        pub(super) frame_number: u32,
        pub(super) kf_max_pyr_height: i32,
        pub(super) arf_gf_boost_lst: i32,
        pub(super) sharpness: i32,
        pub(super) baseline_gf_interval: i32,
        pub(super) enable_keyframe_filtering: i32,
        pub(super) sframe_dist: i32,
        pub(super) sframe_mode: i32,
        pub(super) gfu_boost: i32,
        pub(super) num_fp_contexts: i32,
        pub(super) mode: MODE,
    }

    struct Cursor {
        cur_frame_idx: i32,
        frame_ind: i32,
        parallel_frame_count: i32,
        first_frame_index: i32,
        cur_disp_idx: i32,
    }

    #[inline]
    fn set_frame_parallel_level(
        frame_parallel_level: &mut i32,
        parallel_frame_count: &mut i32,
        max_parallel_frames: i32,
    ) {
        c_assert!(
            *parallel_frame_count > 0,
            c"*parallel_frame_count > 0",
            c"upstream/aom/av1/encoder/gop_structure.c",
            35,
            c"set_frame_parallel_level"
        );
        *frame_parallel_level = 1 + i32::from(*parallel_frame_count > 1);
        *parallel_frame_count += 1;
        if *parallel_frame_count > max_parallel_frames {
            *parallel_frame_count = 1;
        }
    }

    #[inline]
    fn set_src_offset(
        gf_group: &mut GfGroupMut<'_>,
        first_frame_index: &mut i32,
        cur_frame_idx: i32,
        frame_ind: usize,
    ) {
        if gf_group.frame_parallel_level[frame_ind] > 0 {
            if gf_group.frame_parallel_level[frame_ind] == 1 {
                *first_frame_index = cur_frame_idx;
            }
            gf_group.src_offset[frame_ind] =
                cur_frame_idx + gf_group.arf_src_offset[frame_ind] as i32 - *first_frame_index;
        }
    }

    #[inline]
    #[allow(clippy::too_many_arguments)]
    fn set_params_for_leaf_frames<F: FnMut(i32, i32, i32) -> i32>(
        gf_group: &mut GfGroupMut<'_>,
        cur: &mut Cursor,
        max_parallel_frames: i32,
        do_frame_parallel_encode: bool,
        layer_depth: i32,
        start: i32,
        end: i32,
        calc_boost: &mut F,
    ) {
        let idx = cur.frame_ind as usize;
        gf_group.update_type[idx] = LF_UPDATE as FRAME_UPDATE_TYPE;
        gf_group.arf_src_offset[idx] = 0;
        gf_group.cur_frame_idx[idx] = cur.cur_frame_idx as u8;
        gf_group.layer_depth[idx] = MAX_ARF_LAYERS;
        gf_group.frame_type[idx] = INTER_FRAME as FRAME_TYPE;
        gf_group.refbuf_state[idx] = REFBUF_UPDATE as REFBUF_STATE;
        if layer_depth > gf_group.max_layer_depth {
            gf_group.max_layer_depth = layer_depth;
        }
        gf_group.display_idx[idx] = cur.cur_disp_idx;
        gf_group.arf_boost[idx] = calc_boost(start, end - start, 0);
        cur.cur_disp_idx += 1;
        if do_frame_parallel_encode {
            set_frame_parallel_level(
                &mut gf_group.frame_parallel_level[idx],
                &mut cur.parallel_frame_count,
                max_parallel_frames,
            );
            gf_group.is_frame_non_ref[idx] = true;
        }
        set_src_offset(gf_group, &mut cur.first_frame_index, cur.cur_frame_idx, idx);
        cur.frame_ind += 1;
        cur.cur_frame_idx += 1;
    }

    #[inline]
    fn set_params_for_intnl_overlay_frames(
        gf_group: &mut GfGroupMut<'_>,
        cur: &mut Cursor,
        layer_depth: i32,
    ) {
        let idx = cur.frame_ind as usize;
        gf_group.update_type[idx] = INTNL_OVERLAY_UPDATE as FRAME_UPDATE_TYPE;
        gf_group.arf_src_offset[idx] = 0;
        gf_group.cur_frame_idx[idx] = cur.cur_frame_idx as u8;
        gf_group.layer_depth[idx] = layer_depth;
        gf_group.frame_type[idx] = INTER_FRAME as FRAME_TYPE;
        gf_group.refbuf_state[idx] = REFBUF_UPDATE as REFBUF_STATE;
        gf_group.display_idx[idx] = cur.cur_disp_idx;
        cur.cur_disp_idx += 1;
        set_src_offset(gf_group, &mut cur.first_frame_index, cur.cur_frame_idx, idx);
        cur.frame_ind += 1;
        cur.cur_frame_idx += 1;
    }

    #[inline]
    #[allow(clippy::too_many_arguments)]
    fn set_params_for_internal_arfs<F: FnMut(i32, i32, i32) -> i32>(
        gf_group: &mut GfGroupMut<'_>,
        cur: &mut Cursor,
        max_parallel_frames: i32,
        do_frame_parallel_encode: bool,
        depth_thr: i32,
        layer_depth: i32,
        arf_src_offset: i32,
        offset: i32,
        f_frames: i32,
        b_frames: i32,
        calc_boost: &mut F,
    ) {
        let idx = cur.frame_ind as usize;
        gf_group.update_type[idx] = INTNL_ARF_UPDATE as FRAME_UPDATE_TYPE;
        gf_group.arf_src_offset[idx] = arf_src_offset as u8;
        gf_group.cur_frame_idx[idx] = cur.cur_frame_idx as u8;
        gf_group.layer_depth[idx] = layer_depth;
        gf_group.frame_type[idx] = INTER_FRAME as FRAME_TYPE;
        gf_group.refbuf_state[idx] = REFBUF_UPDATE as REFBUF_STATE;
        gf_group.display_idx[idx] = cur.cur_disp_idx + gf_group.arf_src_offset[idx] as i32;
        gf_group.arf_boost[idx] = calc_boost(offset, f_frames, b_frames);
        if do_frame_parallel_encode {
            if depth_thr != i32::MAX {
                c_assert!(
                    depth_thr == 3 || depth_thr == 4,
                    c"depth_thr == 3 || depth_thr == 4",
                    c"upstream/aom/av1/encoder/gop_structure.c",
                    138,
                    c"set_params_for_internal_arfs"
                );
                c_assert!(
                    !(depth_thr == 3) || layer_depth == 4,
                    c"IMPLIES(depth_thr == 3, layer_depth == 4)",
                    c"upstream/aom/av1/encoder/gop_structure.c",
                    139,
                    c"set_params_for_internal_arfs"
                );
                c_assert!(
                    !(depth_thr == 4) || layer_depth == 5,
                    c"IMPLIES(depth_thr == 4, layer_depth == 5)",
                    c"upstream/aom/av1/encoder/gop_structure.c",
                    140,
                    c"set_params_for_internal_arfs"
                );
                if gf_group.layer_depth[idx - 1] != layer_depth {
                    gf_group.frame_parallel_level[idx] = 1;
                } else {
                    c_assert!(
                        gf_group.frame_parallel_level[idx - 1] == 1,
                        c"gf_group->frame_parallel_level[(*frame_ind) - 1] == 1",
                        c"upstream/aom/av1/encoder/gop_structure.c",
                        147,
                        c"set_params_for_internal_arfs"
                    );
                    gf_group.frame_parallel_level[idx] = 2;
                    gf_group.skip_frame_refresh[idx][0] = gf_group.display_idx[idx - 1];
                    gf_group.skip_frame_refresh[idx][1] = gf_group.display_idx[idx - 2];
                    gf_group.skip_frame_as_ref[idx] = gf_group.display_idx[idx - 1];
                }
            }
            if cur.parallel_frame_count > 1 && cur.parallel_frame_count <= max_parallel_frames {
                if (gf_group.arf_src_offset[idx] as i32) < TF_LOOKAHEAD_IDX_THR {
                    gf_group.frame_parallel_level[idx] = 2;
                }
                cur.parallel_frame_count = 1;
            }
        }
        set_src_offset(gf_group, &mut cur.first_frame_index, cur.cur_frame_idx, idx);
        cur.frame_ind += 1;
    }

    #[allow(clippy::too_many_arguments)]
    fn set_multi_layer_params_for_fp<F: FnMut(i32, i32, i32) -> i32>(
        gf_group: &mut GfGroupMut<'_>,
        mut start: i32,
        end: i32,
        cur: &mut Cursor,
        max_parallel_frames: i32,
        do_frame_parallel_encode: bool,
        depth_thr: i32,
        layer_depth: i32,
        calc_boost: &mut F,
    ) {
        let num_frames_to_process = end - start;
        if layer_depth > gf_group.max_layer_depth_allowed || num_frames_to_process < 3 {
            while start < end {
                set_params_for_leaf_frames(
                    gf_group,
                    cur,
                    max_parallel_frames,
                    do_frame_parallel_encode,
                    layer_depth,
                    start,
                    end,
                    calc_boost,
                );
                start += 1;
            }
        } else {
            let m = (start + end - 1) / 2;
            let arf_src_offset = m - start;
            set_params_for_internal_arfs(
                gf_group,
                cur,
                max_parallel_frames,
                do_frame_parallel_encode,
                i32::MAX,
                layer_depth,
                arf_src_offset,
                m,
                end - m,
                m - start,
                calc_boost,
            );
            if layer_depth >= depth_thr {
                let m1 = (m + start - 1) / 2;
                let m2 = (m + 1 + end) / 2;
                let arf_src_offsets = [m1 - start, m2 - start];
                let offset = [m1, m2];
                let f_frames = [m - m1, end - m2];
                let b_frames = [m1 - start, m2 - (m + 1)];
                for i in 0..2 {
                    set_params_for_internal_arfs(
                        gf_group,
                        cur,
                        max_parallel_frames,
                        do_frame_parallel_encode,
                        depth_thr,
                        layer_depth + 1,
                        arf_src_offsets[i],
                        offset[i],
                        f_frames[i],
                        b_frames[i],
                        calc_boost,
                    );
                }
                let start_idx = [start, m1 + 1, m + 1, end - 1];
                let end_idx = [m1, m, m2, end];
                let overlay_depths = [layer_depth + 1, layer_depth, layer_depth + 1, INVALID_IDX];
                for i in 0..4 {
                    set_multi_layer_params_for_fp(
                        gf_group,
                        start_idx[i],
                        end_idx[i],
                        cur,
                        max_parallel_frames,
                        do_frame_parallel_encode,
                        depth_thr,
                        layer_depth + 2,
                        calc_boost,
                    );
                    if overlay_depths[i] != INVALID_IDX {
                        set_params_for_intnl_overlay_frames(gf_group, cur, overlay_depths[i]);
                    }
                }
                return;
            }
            set_multi_layer_params_for_fp(
                gf_group,
                start,
                m,
                cur,
                max_parallel_frames,
                do_frame_parallel_encode,
                depth_thr,
                layer_depth + 1,
                calc_boost,
            );
            set_params_for_intnl_overlay_frames(gf_group, cur, layer_depth);
            set_multi_layer_params_for_fp(
                gf_group,
                m + 1,
                end,
                cur,
                max_parallel_frames,
                do_frame_parallel_encode,
                depth_thr,
                layer_depth + 1,
                calc_boost,
            );
        }
    }

    #[inline]
    fn fill_arf_frame_stats(
        arf_frame_stats: &mut [FRAME_REORDER_INFO],
        arf_frame_index: usize,
        display_idx: i32,
        start: i32,
        end: i32,
    ) {
        arf_frame_stats[arf_frame_index] = FRAME_REORDER_INFO {
            start,
            end,
            display_index: display_idx,
        };
    }

    #[inline]
    #[allow(clippy::too_many_arguments)]
    fn set_params_for_internal_arfs_in_gf14(
        gf_group: &mut GfGroupMut<'_>,
        arf_frame_stats: &mut [FRAME_REORDER_INFO],
        cur: &mut Cursor,
        count_arf_frames: &mut usize,
        doh_gf_index_map: &mut [i32],
        start: i32,
        end: i32,
        layer_depth: i32,
        layer_with_parallel_encodes: bool,
    ) {
        let index = (start + end - 1) / 2;
        let idx = cur.frame_ind as usize;
        gf_group.update_type[idx] = INTNL_ARF_UPDATE as FRAME_UPDATE_TYPE;
        gf_group.arf_src_offset[idx] = (index - 1) as u8;
        gf_group.cur_frame_idx[idx] = cur.cur_frame_idx as u8;
        gf_group.layer_depth[idx] = layer_depth;
        gf_group.frame_type[idx] = INTER_FRAME as FRAME_TYPE;
        gf_group.refbuf_state[idx] = REFBUF_UPDATE as REFBUF_STATE;
        gf_group.display_idx[idx] = cur.cur_disp_idx + gf_group.arf_src_offset[idx] as i32;
        doh_gf_index_map[index as usize] = cur.frame_ind;
        if layer_with_parallel_encodes {
            c_assert!(
                layer_depth == 4,
                c"layer_depth == 4",
                c"upstream/aom/av1/encoder/gop_structure.c",
                314,
                c"set_params_for_internal_arfs_in_gf14"
            );
            if gf_group.layer_depth[idx - 1] != layer_depth {
                gf_group.frame_parallel_level[idx] = 1;
            } else {
                c_assert!(
                    gf_group.frame_parallel_level[idx - 1] == 1,
                    c"gf_group->frame_parallel_level[(*frame_ind) - 1] == 1",
                    c"upstream/aom/av1/encoder/gop_structure.c",
                    322,
                    c"set_params_for_internal_arfs_in_gf14"
                );
                gf_group.frame_parallel_level[idx] = 2;
                gf_group.skip_frame_as_ref[idx] = gf_group.display_idx[idx - 1];
            }
        }
        cur.frame_ind += 1;
        fill_arf_frame_stats(arf_frame_stats, *count_arf_frames, index, start, end);
        *count_arf_frames += 1;
    }

    #[allow(clippy::too_many_arguments)]
    fn set_multi_layer_params_for_gf14<F: FnMut(i32, i32, i32) -> i32>(
        gf_group: &mut GfGroupMut<'_>,
        arf_frame_stats: &mut [FRAME_REORDER_INFO],
        cur: &mut Cursor,
        count_arf_frames: &mut usize,
        doh_gf_index_map: &mut [i32],
        gf_interval: i32,
        layer_depth: i32,
        max_parallel_frames: i32,
        calc_boost: &mut F,
    ) {
        c_assert!(
            layer_depth == 2,
            c"layer_depth == 2",
            c"upstream/aom/av1/encoder/gop_structure.c",
            387,
            c"set_multi_layer_params_for_gf14"
        );
        c_assert!(
            gf_group.max_layer_depth_allowed >= 4,
            c"gf_group->max_layer_depth_allowed >= 4",
            c"upstream/aom/av1/encoder/gop_structure.c",
            388,
            c"set_multi_layer_params_for_gf14"
        );
        let mut node_end = 0usize;
        let max_layer_depth = 4;
        let mut layer = layer_depth;
        while layer <= max_layer_depth {
            let node_start = node_end;
            node_end = *count_arf_frames;
            let num_dir = if layer == 2 { 1 } else { 2 };
            c_assert!(
                num_dir < 3,
                c"num_dir < 3",
                c"upstream/aom/av1/encoder/gop_structure.c",
                344,
                c"set_params_for_cur_layer_frames"
            );
            for i in node_start..node_end {
                for dir in 0..num_dir {
                    let (start, end) = if dir == 0 {
                        (arf_frame_stats[i].start, arf_frame_stats[i].display_index)
                    } else {
                        (arf_frame_stats[i].display_index + 1, arf_frame_stats[i].end)
                    };
                    if end - start >= 3 {
                        set_params_for_internal_arfs_in_gf14(
                            gf_group,
                            arf_frame_stats,
                            cur,
                            count_arf_frames,
                            doh_gf_index_map,
                            start,
                            end,
                            layer,
                            layer == 4,
                        );
                    }
                }
            }
            layer += 1;
        }
        for i in 1..gf_interval as usize {
            if doh_gf_index_map[i] == INVALID_IDX {
                set_params_for_leaf_frames(
                    gf_group,
                    cur,
                    max_parallel_frames,
                    true,
                    layer,
                    0,
                    0,
                    calc_boost,
                );
            } else {
                let intnl_arf_index = doh_gf_index_map[i] as usize;
                let ld = gf_group.layer_depth[intnl_arf_index];
                set_params_for_intnl_overlay_frames(gf_group, cur, ld);
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn set_multi_layer_params<F: FnMut(i32, i32, i32) -> i32>(
        gf_group: &mut GfGroupMut<'_>,
        mut start: i32,
        end: i32,
        cur: &mut Cursor,
        max_parallel_frames: i32,
        do_frame_parallel_encode: bool,
        layer_depth: i32,
        calc_boost: &mut F,
    ) {
        let num_frames_to_process = end - start;
        if layer_depth > gf_group.max_layer_depth_allowed || num_frames_to_process < 3 {
            while start < end {
                let idx = cur.frame_ind as usize;
                gf_group.update_type[idx] = LF_UPDATE as FRAME_UPDATE_TYPE;
                gf_group.arf_src_offset[idx] = 0;
                gf_group.cur_frame_idx[idx] = cur.cur_frame_idx as u8;
                gf_group.display_idx[idx] = cur.cur_disp_idx;
                gf_group.layer_depth[idx] = MAX_ARF_LAYERS;
                gf_group.arf_boost[idx] = calc_boost(start, end - start, 0);
                gf_group.frame_type[idx] = INTER_FRAME as FRAME_TYPE;
                gf_group.refbuf_state[idx] = REFBUF_UPDATE as REFBUF_STATE;
                if layer_depth > gf_group.max_layer_depth {
                    gf_group.max_layer_depth = layer_depth;
                }
                if do_frame_parallel_encode {
                    set_frame_parallel_level(
                        &mut gf_group.frame_parallel_level[idx],
                        &mut cur.parallel_frame_count,
                        max_parallel_frames,
                    );
                    gf_group.is_frame_non_ref[idx] = true;
                }
                set_src_offset(gf_group, &mut cur.first_frame_index, cur.cur_frame_idx, idx);
                cur.frame_ind += 1;
                cur.cur_frame_idx += 1;
                cur.cur_disp_idx += 1;
                start += 1;
            }
        } else {
            let m = (start + end - 1) / 2;
            let idx = cur.frame_ind as usize;
            gf_group.update_type[idx] = INTNL_ARF_UPDATE as FRAME_UPDATE_TYPE;
            gf_group.arf_src_offset[idx] = (m - start) as u8;
            gf_group.cur_frame_idx[idx] = cur.cur_frame_idx as u8;
            gf_group.display_idx[idx] = cur.cur_disp_idx + gf_group.arf_src_offset[idx] as i32;
            gf_group.layer_depth[idx] = layer_depth;
            gf_group.frame_type[idx] = INTER_FRAME as FRAME_TYPE;
            gf_group.refbuf_state[idx] = REFBUF_UPDATE as REFBUF_STATE;
            if do_frame_parallel_encode
                && cur.parallel_frame_count > 1
                && cur.parallel_frame_count <= max_parallel_frames
            {
                if (gf_group.arf_src_offset[idx] as i32) < TF_LOOKAHEAD_IDX_THR {
                    gf_group.frame_parallel_level[idx] = 2;
                }
                cur.parallel_frame_count = 1;
            }
            set_src_offset(gf_group, &mut cur.first_frame_index, cur.cur_frame_idx, idx);
            gf_group.arf_boost[idx] = calc_boost(m, end - m, m - start);
            cur.frame_ind += 1;

            set_multi_layer_params(
                gf_group,
                start,
                m,
                cur,
                max_parallel_frames,
                do_frame_parallel_encode,
                layer_depth + 1,
                calc_boost,
            );

            let ov_idx = cur.frame_ind as usize;
            gf_group.update_type[ov_idx] = INTNL_OVERLAY_UPDATE as FRAME_UPDATE_TYPE;
            gf_group.arf_src_offset[ov_idx] = 0;
            gf_group.cur_frame_idx[ov_idx] = cur.cur_frame_idx as u8;
            gf_group.display_idx[ov_idx] = cur.cur_disp_idx;
            gf_group.arf_boost[ov_idx] = 0;
            gf_group.layer_depth[ov_idx] = layer_depth;
            gf_group.frame_type[ov_idx] = INTER_FRAME as FRAME_TYPE;
            gf_group.refbuf_state[ov_idx] = REFBUF_UPDATE as REFBUF_STATE;
            set_src_offset(
                gf_group,
                &mut cur.first_frame_index,
                cur.cur_frame_idx,
                ov_idx,
            );
            cur.frame_ind += 1;
            cur.cur_frame_idx += 1;
            cur.cur_disp_idx += 1;

            set_multi_layer_params(
                gf_group,
                m + 1,
                end,
                cur,
                max_parallel_frames,
                do_frame_parallel_encode,
                layer_depth + 1,
                calc_boost,
            );
        }
    }

    fn construct_multi_layer_gf_structure<F: FnMut(i32, i32, i32) -> i32>(
        gf_group: &mut GfGroupMut<'_>,
        cfg: &GopSetupConfig,
        first_frame_update_type: FRAME_UPDATE_TYPE,
        calc_boost: &mut F,
    ) -> i32 {
        let gf_interval = cfg.baseline_gf_interval - 1;
        let mut cur = Cursor {
            cur_frame_idx: 0,
            frame_ind: 0,
            parallel_frame_count: 1,
            first_frame_index: 0,
            cur_disp_idx: if first_frame_update_type as i32 == KF_UPDATE as i32 {
                0
            } else {
                cfg.frame_number as i32
            },
        };

        gf_group.frame_parallel_level.fill(0);
        gf_group.is_frame_non_ref.fill(false);
        gf_group.src_offset.fill(0);
        gf_group.is_frame_dropped.fill(false);
        gf_group.skip_frame_refresh.fill([INVALID_IDX; 8]);
        gf_group.skip_frame_as_ref.fill(INVALID_IDX);

        let mut kf_decomp = cfg.enable_keyframe_filtering > 1;
        if cfg.baseline_gf_interval == MAX_STATIC_GF_GROUP_LENGTH {
            kf_decomp = false;
        }

        if first_frame_update_type as i32 == KF_UPDATE as i32 {
            let idx = cur.frame_ind as usize;
            gf_group.update_type[idx] = if kf_decomp {
                ARF_UPDATE as FRAME_UPDATE_TYPE
            } else {
                KF_UPDATE as FRAME_UPDATE_TYPE
            };
            gf_group.arf_src_offset[idx] = 0;
            gf_group.cur_frame_idx[idx] = cur.cur_frame_idx as u8;
            gf_group.layer_depth[idx] = 0;
            gf_group.frame_type[idx] = KEY_FRAME as FRAME_TYPE;
            gf_group.refbuf_state[idx] = REFBUF_RESET as REFBUF_STATE;
            gf_group.max_layer_depth = 0;
            gf_group.display_idx[idx] = cur.cur_disp_idx;
            if !kf_decomp {
                cur.cur_disp_idx += 1;
            }
            cur.frame_ind += 1;
            if kf_decomp {
                let ov = cur.frame_ind as usize;
                gf_group.update_type[ov] = OVERLAY_UPDATE as FRAME_UPDATE_TYPE;
                gf_group.arf_src_offset[ov] = 0;
                gf_group.cur_frame_idx[ov] = cur.cur_frame_idx as u8;
                gf_group.layer_depth[ov] = 0;
                gf_group.frame_type[ov] = INTER_FRAME as FRAME_TYPE;
                gf_group.refbuf_state[ov] = REFBUF_UPDATE as REFBUF_STATE;
                gf_group.max_layer_depth = 0;
                gf_group.display_idx[ov] = cur.cur_disp_idx;
                cur.cur_disp_idx += 1;
                cur.frame_ind += 1;
            }
            cur.cur_frame_idx += 1;
        }

        if first_frame_update_type as i32 == GF_UPDATE as i32 {
            let idx = cur.frame_ind as usize;
            gf_group.update_type[idx] = GF_UPDATE as FRAME_UPDATE_TYPE;
            gf_group.arf_src_offset[idx] = 0;
            gf_group.cur_frame_idx[idx] = cur.cur_frame_idx as u8;
            gf_group.layer_depth[idx] = 0;
            gf_group.frame_type[idx] = INTER_FRAME as FRAME_TYPE;
            gf_group.refbuf_state[idx] = REFBUF_UPDATE as REFBUF_STATE;
            gf_group.max_layer_depth = 0;
            gf_group.display_idx[idx] = cur.cur_disp_idx;
            cur.cur_disp_idx += 1;
            cur.frame_ind += 1;
            cur.cur_frame_idx += 1;
        }

        let use_altref = gf_group.max_layer_depth_allowed > 0;
        let is_fwd_kf = cfg.frames_to_fwd_kf == gf_interval;
        let sframe_enabled = cfg.sframe_mode > 0 && cfg.sframe_dist > 0;
        if sframe_enabled {
            match cfg.sframe_mode {
                1 => {
                    gf_group.is_sframe_due = use_altref;
                }
                2 => {
                    gf_group.is_sframe_due = gf_group.is_sframe_due
                        || (cur.frame_ind != 0 && cur.frame_ind % cfg.sframe_dist == 0);
                }
                _ => {}
            }
        }

        if use_altref {
            let idx = cur.frame_ind as usize;
            gf_group.update_type[idx] = ARF_UPDATE as FRAME_UPDATE_TYPE;
            gf_group.arf_src_offset[idx] = (gf_interval - cur.cur_frame_idx) as u8;
            gf_group.cur_frame_idx[idx] = cur.cur_frame_idx as u8;
            gf_group.layer_depth[idx] = 1;
            gf_group.arf_boost[idx] = cfg.gfu_boost;
            gf_group.frame_type[idx] = if is_fwd_kf {
                KEY_FRAME as FRAME_TYPE
            } else if gf_group.is_sframe_due {
                S_FRAME as FRAME_TYPE
            } else {
                INTER_FRAME as FRAME_TYPE
            };
            gf_group.is_sframe_due =
                sframe_enabled && gf_group.frame_type[idx] as i32 != S_FRAME as i32;
            gf_group.refbuf_state[idx] = REFBUF_UPDATE as REFBUF_STATE;
            gf_group.max_layer_depth = 1;
            gf_group.arf_index = cur.frame_ind;
            gf_group.display_idx[idx] = cur.cur_disp_idx + gf_group.arf_src_offset[idx] as i32;
            cur.frame_ind += 1;
        } else {
            gf_group.arf_index = -1;
        }

        let do_frame_parallel_encode =
            cfg.num_fp_contexts > 1 && use_altref && gf_group.max_layer_depth_allowed >= 4;
        cur.first_frame_index = cur.cur_frame_idx;
        let start_layer_depth = i32::from(use_altref) + 1;

        if do_frame_parallel_encode {
            let actual_gf_length = if first_frame_update_type as i32 == KF_UPDATE as i32
                || first_frame_update_type as i32 == GF_UPDATE as i32
            {
                gf_interval
            } else {
                gf_interval + 1
            };
            let disable_gf14_reorder = true;
            if actual_gf_length == 14 && !disable_gf14_reorder {
                let mut doh_gf_index_map = [INVALID_IDX; 16];
                let mut arf_frame_stats = [FRAME_REORDER_INFO {
                    start: 0,
                    end: 0,
                    display_index: 0,
                }; 7];
                fill_arf_frame_stats(
                    &mut arf_frame_stats,
                    0,
                    actual_gf_length,
                    1,
                    actual_gf_length,
                );
                let mut count_arf_frames = 1usize;
                set_multi_layer_params_for_gf14(
                    gf_group,
                    &mut arf_frame_stats,
                    &mut cur,
                    &mut count_arf_frames,
                    &mut doh_gf_index_map,
                    actual_gf_length,
                    start_layer_depth,
                    cfg.num_fp_contexts,
                    calc_boost,
                );
                for i in 0..actual_gf_length as usize {
                    if gf_group.update_type[i] as i32 == INTNL_ARF_UPDATE as i32 {
                        let mut count = 0usize;
                        for j in 0..i {
                            if gf_group.display_idx[j] < gf_group.display_idx[i]
                                && gf_group.update_type[j] as i32 == INTNL_ARF_UPDATE as i32
                            {
                                gf_group.skip_frame_refresh[i][count] = gf_group.display_idx[j];
                                count += 1;
                            }
                        }
                    }
                }
            } else {
                let depth_thr = if actual_gf_length == 16 {
                    3
                } else if actual_gf_length == 32 {
                    4
                } else {
                    i32::MAX
                };
                let start = cur.cur_frame_idx;
                set_multi_layer_params_for_fp(
                    gf_group,
                    start,
                    gf_interval,
                    &mut cur,
                    cfg.num_fp_contexts,
                    do_frame_parallel_encode,
                    depth_thr,
                    start_layer_depth,
                    calc_boost,
                );
            }
        } else {
            let start = cur.cur_frame_idx;
            set_multi_layer_params(
                gf_group,
                start,
                gf_interval,
                &mut cur,
                cfg.num_fp_contexts,
                do_frame_parallel_encode,
                start_layer_depth,
                calc_boost,
            );
        }

        if use_altref {
            let idx = cur.frame_ind as usize;
            gf_group.update_type[idx] = OVERLAY_UPDATE as FRAME_UPDATE_TYPE;
            gf_group.arf_src_offset[idx] = 0;
            gf_group.cur_frame_idx[idx] = cur.cur_frame_idx as u8;
            gf_group.layer_depth[idx] = MAX_ARF_LAYERS;
            gf_group.arf_boost[idx] = NORMAL_BOOST;
            gf_group.frame_type[idx] = INTER_FRAME as FRAME_TYPE;
            gf_group.refbuf_state[idx] = if is_fwd_kf {
                REFBUF_RESET as REFBUF_STATE
            } else {
                REFBUF_UPDATE as REFBUF_STATE
            };
            gf_group.display_idx[idx] = cur.cur_disp_idx;
            cur.frame_ind += 1;
        } else {
            while cur.cur_frame_idx <= gf_interval {
                let idx = cur.frame_ind as usize;
                gf_group.update_type[idx] = LF_UPDATE as FRAME_UPDATE_TYPE;
                gf_group.arf_src_offset[idx] = 0;
                gf_group.cur_frame_idx[idx] = cur.cur_frame_idx as u8;
                gf_group.layer_depth[idx] = MAX_ARF_LAYERS;
                gf_group.arf_boost[idx] = NORMAL_BOOST;
                gf_group.frame_type[idx] = INTER_FRAME as FRAME_TYPE;
                gf_group.refbuf_state[idx] = REFBUF_UPDATE as REFBUF_STATE;
                if gf_group.max_layer_depth < 2 {
                    gf_group.max_layer_depth = 2;
                }
                set_src_offset(gf_group, &mut cur.first_frame_index, cur.cur_frame_idx, idx);
                gf_group.display_idx[idx] = cur.cur_disp_idx;
                cur.cur_disp_idx += 1;
                cur.frame_ind += 1;
                cur.cur_frame_idx += 1;
            }
        }

        if do_frame_parallel_encode {
            let mut level1_frame_idx = i32::MAX;
            let mut level2_frame_count = 0;
            for frame_idx in 0..cur.frame_ind {
                let f = frame_idx as usize;
                if gf_group.frame_parallel_level[f] == 1 {
                    if level1_frame_idx != i32::MAX && level2_frame_count == 0 {
                        gf_group.frame_parallel_level[level1_frame_idx as usize] = 0;
                    }
                    level1_frame_idx = frame_idx;
                    level2_frame_count = 0;
                }
                if gf_group.frame_parallel_level[f] == 2 {
                    level2_frame_count += 1;
                }
            }
            let last_idx = (cur.frame_ind - 2) as usize;
            if gf_group.frame_parallel_level[last_idx] == 1 {
                c_assert!(
                    gf_group.update_type[last_idx] as i32 == LF_UPDATE as i32,
                    c"gf_group->update_type[frame_index - 2] == LF_UPDATE",
                    c"upstream/aom/av1/encoder/gop_structure.c",
                    812,
                    c"construct_multi_layer_gf_structure"
                );
                gf_group.frame_parallel_level[last_idx] = 0;
            }
        }

        for gf_idx in cur.frame_ind as usize..MAX_STATIC_GF_GROUP_LENGTH as usize {
            gf_group.update_type[gf_idx] = LF_UPDATE as FRAME_UPDATE_TYPE;
            gf_group.arf_src_offset[gf_idx] = 0;
            gf_group.cur_frame_idx[gf_idx] = gf_idx as u8;
            gf_group.layer_depth[gf_idx] = MAX_ARF_LAYERS;
            gf_group.arf_boost[gf_idx] = NORMAL_BOOST;
            gf_group.frame_type[gf_idx] = INTER_FRAME as FRAME_TYPE;
            gf_group.refbuf_state[gf_idx] = REFBUF_UPDATE as REFBUF_STATE;
            if gf_group.max_layer_depth < 2 {
                gf_group.max_layer_depth = 2;
            }
        }

        cur.frame_ind
    }

    fn set_ld_layer_depth(gf_group: &mut GfGroupMut<'_>, gop_length: i32) {
        let mut log_gop_length = 0i32;
        while (1 << log_gop_length) < gop_length {
            log_gop_length += 1;
        }
        for gf_index in 0..gf_group.size as usize {
            let mut count = 0i32;
            while count < MAX_ARF_LAYERS {
                if ((gf_index as i32 >> count) & 0x1) != 0 {
                    break;
                }
                count += 1;
            }
            gf_group.layer_depth[gf_index] = (log_gop_length - count).max(0);
        }
        gf_group.max_layer_depth = log_gop_length.min(6);
    }

    pub(super) fn setup_structure<F: FnMut(i32, i32, i32) -> i32>(
        gf_group: &mut GfGroupMut<'_>,
        cfg: &GopSetupConfig,
        calc_boost: &mut F,
    ) {
        let key_frame = cfg.frames_since_key == 0;
        let mut first_frame_update_type = ARF_UPDATE as FRAME_UPDATE_TYPE;
        if key_frame {
            first_frame_update_type = KF_UPDATE as FRAME_UPDATE_TYPE;
            if cfg.kf_max_pyr_height != -1 {
                gf_group.max_layer_depth_allowed =
                    cfg.kf_max_pyr_height.min(gf_group.max_layer_depth_allowed);
            }
        } else if cfg.arf_gf_boost_lst == 0 {
            first_frame_update_type = GF_UPDATE as FRAME_UPDATE_TYPE;
        }
        if cfg.sharpness == 3 {
            gf_group.max_layer_depth_allowed = gf_group.max_layer_depth_allowed.min(2);
        }
        gf_group.size =
            construct_multi_layer_gf_structure(gf_group, cfg, first_frame_update_type, calc_boost);
        if gf_group.max_layer_depth_allowed == 0 {
            set_ld_layer_depth(gf_group, cfg.baseline_gf_interval);
        }
    }

    #[inline]
    pub(super) fn check_forward_keyframe(
        frame_type: FRAME_TYPE,
        refbuf_state: REFBUF_STATE,
    ) -> i32 {
        i32::from(
            frame_type as i32 == KEY_FRAME as i32 && refbuf_state as i32 == REFBUF_UPDATE as i32,
        )
    }

    #[inline]
    pub(super) fn is_second_arf(update_type: FRAME_UPDATE_TYPE, arf_src_offset: u8) -> i32 {
        i32::from(
            update_type as i32 == INTNL_ARF_UPDATE as i32
                && arf_src_offset as i32 >= TF_LOOKAHEAD_IDX_THR,
        )
    }
}

// SAFETY: caller guarantees `cpi` points to a valid `AV1_COMP` with valid `ppi`,
// initialized `rc`, `oxcf`, `common.current_frame`, `frame_info`, `ppi->p_rc`,
// `ppi->gf_state`, `ppi->twopass`, and `ppi->gf_group` (whose fields are disjoint
// from the read-only `twopass`/`p_rc` pointers passed to `av1_calc_arf_boost`).
pub unsafe extern "C-unwind" fn av1_gop_setup_structure(cpi: *mut AV1_COMP, _is_final_pass: i32) {
    let ppi = (&raw const (*cpi).ppi).read();
    let gf_group = &raw mut (*ppi).gf_group;
    let twopass: *const TWO_PASS = &raw const (*ppi).twopass;
    let twopass_frame: *const TWO_PASS_FRAME = &raw const (*cpi).twopass_frame;
    let p_rc: *const PRIMARY_RATE_CONTROL = &raw const (*ppi).p_rc;
    let frame_info: *mut FRAME_INFO = &raw mut (*cpi).frame_info;

    let cfg = core_impl::GopSetupConfig {
        frames_since_key: (&raw const (*cpi).rc.frames_since_key).read(),
        frames_to_fwd_kf: (&raw const (*cpi).rc.frames_to_fwd_kf).read(),
        frame_number: (&raw const (*cpi).common.current_frame.frame_number).read(),
        kf_max_pyr_height: (&raw const (*cpi).oxcf.kf_max_pyr_height).read(),
        arf_gf_boost_lst: (&raw const (*ppi).gf_state.arf_gf_boost_lst).read(),
        sharpness: (&raw const (*cpi).oxcf.algo_cfg.sharpness).read(),
        baseline_gf_interval: (&raw const (*ppi).p_rc.baseline_gf_interval).read(),
        enable_keyframe_filtering: (&raw const (*cpi).oxcf.kf_cfg.enable_keyframe_filtering).read(),
        sframe_dist: (&raw const (*cpi).oxcf.kf_cfg.sframe_dist).read(),
        sframe_mode: (&raw const (*cpi).oxcf.kf_cfg.sframe_mode).read(),
        gfu_boost: (&raw const (*ppi).p_rc.gfu_boost).read(),
        num_fp_contexts: (&raw const (*ppi).num_fp_contexts).read(),
        mode: (&raw const (*cpi).oxcf.mode).read(),
    };
    let scale_max_boost = cfg.mode as i32 != REALTIME as i32;

    // Zero bool arrays before forming `&mut [bool; 250]` so even a fresh
    // uninitialized `GF_GROUP` satisfies validity invariants.
    ptr::write_bytes(&raw mut (*gf_group).is_frame_non_ref, 0, 1);
    ptr::write_bytes(&raw mut (*gf_group).is_frame_dropped, 0, 1);

    let mut view = core_impl::GfGroupMut {
        update_type: &mut *(&raw mut (*gf_group).update_type),
        arf_src_offset: &mut *(&raw mut (*gf_group).arf_src_offset),
        cur_frame_idx: &mut *(&raw mut (*gf_group).cur_frame_idx),
        layer_depth: &mut *(&raw mut (*gf_group).layer_depth),
        arf_boost: &mut *(&raw mut (*gf_group).arf_boost),
        max_layer_depth: (&raw const (*gf_group).max_layer_depth).read(),
        max_layer_depth_allowed: (&raw const (*gf_group).max_layer_depth_allowed).read(),
        frame_type: &mut *(&raw mut (*gf_group).frame_type),
        refbuf_state: &mut *(&raw mut (*gf_group).refbuf_state),
        arf_index: (&raw const (*gf_group).arf_index).read(),
        size: (&raw const (*gf_group).size).read(),
        src_offset: &mut *(&raw mut (*gf_group).src_offset),
        display_idx: &mut *(&raw mut (*gf_group).display_idx),
        frame_parallel_level: &mut *(&raw mut (*gf_group).frame_parallel_level),
        is_frame_non_ref: &mut *(&raw mut (*gf_group).is_frame_non_ref),
        is_frame_dropped: &mut *(&raw mut (*gf_group).is_frame_dropped),
        skip_frame_refresh: &mut *(&raw mut (*gf_group).skip_frame_refresh),
        skip_frame_as_ref: &mut *(&raw mut (*gf_group).skip_frame_as_ref),
        is_sframe_due: (&raw const (*gf_group).is_sframe_due).read(),
    };

    let mut calc_boost = |offset: i32, f_frames: i32, b_frames: i32| -> i32 {
        av1_calc_arf_boost(
            twopass,
            twopass_frame,
            p_rc,
            frame_info,
            offset,
            f_frames,
            b_frames,
            ptr::null_mut(),
            ptr::null_mut(),
            0,
            scale_max_boost,
        )
    };
    core_impl::setup_structure(&mut view, &cfg, &mut calc_boost);

    let max_layer_depth = view.max_layer_depth;
    let max_layer_depth_allowed = view.max_layer_depth_allowed;
    let arf_index = view.arf_index;
    let size = view.size;
    let is_sframe_due = view.is_sframe_due;
    drop(view);

    (&raw mut (*gf_group).max_layer_depth).write(max_layer_depth);
    (&raw mut (*gf_group).max_layer_depth_allowed).write(max_layer_depth_allowed);
    (&raw mut (*gf_group).arf_index).write(arf_index);
    (&raw mut (*gf_group).size).write(size);
    (&raw mut (*gf_group).is_sframe_due).write(is_sframe_due);
}

// SAFETY: caller guarantees `gf_group` points to an initialized `GF_GROUP` and
// `gf_frame_index` is in `0..250`.
pub unsafe extern "C-unwind" fn av1_gop_check_forward_keyframe(
    gf_group: *const GF_GROUP,
    gf_frame_index: i32,
) -> i32 {
    let idx = gf_frame_index as usize;
    core_impl::check_forward_keyframe(
        (&raw const (*gf_group).frame_type[idx]).read(),
        (&raw const (*gf_group).refbuf_state[idx]).read(),
    )
}

// SAFETY: caller guarantees `gf_group` points to an initialized `GF_GROUP` and
// `gf_frame_index` is in `0..250`.
pub unsafe extern "C-unwind" fn av1_gop_is_second_arf(
    gf_group: *const GF_GROUP,
    gf_frame_index: i32,
) -> i32 {
    let idx = gf_frame_index as usize;
    core_impl::is_second_arf(
        (&raw const (*gf_group).update_type[idx]).read(),
        (&raw const (*gf_group).arf_src_offset[idx]).read(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gop_multi_layer_and_low_delay_structure() {
        let mut update_type = [0 as FRAME_UPDATE_TYPE; 250];
        let mut arf_src_offset = [0u8; 250];
        let mut cur_frame_idx = [0u8; 250];
        let mut layer_depth = [0i32; 250];
        let mut arf_boost = [0i32; 250];
        let mut frame_type = [0 as FRAME_TYPE; 250];
        let mut refbuf_state = [0 as REFBUF_STATE; 250];
        let mut src_offset = [0i32; 250];
        let mut display_idx = [0i32; 250];
        let mut frame_parallel_level = [0i32; 250];
        let mut is_frame_non_ref = [false; 250];
        let mut is_frame_dropped = [false; 250];
        let mut skip_frame_refresh = [[0i32; 8]; 250];
        let mut skip_frame_as_ref = [0i32; 250];

        let cfg = core_impl::GopSetupConfig {
            frames_since_key: 0,
            frames_to_fwd_kf: -1,
            frame_number: 0,
            kf_max_pyr_height: -1,
            arf_gf_boost_lst: 0,
            sharpness: 0,
            baseline_gf_interval: 16,
            enable_keyframe_filtering: 0,
            sframe_dist: 0,
            sframe_mode: 0,
            gfu_boost: 800,
            num_fp_contexts: 2,
            mode: GOOD as MODE,
        };

        let mut view = core_impl::GfGroupMut {
            update_type: &mut update_type,
            arf_src_offset: &mut arf_src_offset,
            cur_frame_idx: &mut cur_frame_idx,
            layer_depth: &mut layer_depth,
            arf_boost: &mut arf_boost,
            max_layer_depth: 0,
            max_layer_depth_allowed: 4,
            frame_type: &mut frame_type,
            refbuf_state: &mut refbuf_state,
            arf_index: -1,
            size: 0,
            src_offset: &mut src_offset,
            display_idx: &mut display_idx,
            frame_parallel_level: &mut frame_parallel_level,
            is_frame_non_ref: &mut is_frame_non_ref,
            is_frame_dropped: &mut is_frame_dropped,
            skip_frame_refresh: &mut skip_frame_refresh,
            skip_frame_as_ref: &mut skip_frame_as_ref,
            is_sframe_due: false,
        };
        let mut boost = |offset: i32, f: i32, b: i32| offset * 10 + f + b;
        core_impl::setup_structure(&mut view, &cfg, &mut boost);
        assert!(view.size > 16);
        assert_eq!(view.update_type[0] as i32, KF_UPDATE as i32);
        assert_eq!(view.update_type[1] as i32, ARF_UPDATE as i32);
        assert_eq!(view.arf_index, 1);
        assert_eq!(view.arf_boost[1], 800);
        assert_eq!(
            view.update_type[(view.size - 1) as usize] as i32,
            OVERLAY_UPDATE as i32
        );

        // Low-delay (max_layer_depth_allowed == 0) path.
        view.max_layer_depth_allowed = 0;
        core_impl::setup_structure(&mut view, &cfg, &mut boost);
        assert_eq!(view.arf_index, -1);
        assert_eq!(view.size, 16);
        assert_eq!(view.max_layer_depth, 4);
        assert_eq!(
            core_impl::check_forward_keyframe(
                KEY_FRAME as FRAME_TYPE,
                REFBUF_UPDATE as REFBUF_STATE
            ),
            1
        );
        assert_eq!(
            core_impl::is_second_arf(
                INTNL_ARF_UPDATE as FRAME_UPDATE_TYPE,
                TF_LOOKAHEAD_IDX_THR as u8
            ),
            1
        );
    }
}
