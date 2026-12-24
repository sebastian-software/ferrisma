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

// Ported from upstream/aom/av1/common/pred_common.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::types::*;

#[inline]
unsafe extern "C-unwind" fn av1_extract_interp_filter(
    filters: int_interpfilters,
    dir: i32,
) -> InterpFilter {
    return (if dir != 0 {
        filters.as_filters.x_filter as i32
    } else {
        filters.as_filters.y_filter as i32
    }) as InterpFilter;
}
#[inline]
unsafe extern "C-unwind" fn is_intrabc_block(mbmi: *const MB_MODE_INFO) -> i32 {
    return (*mbmi).use_intrabc() as i32;
}
#[inline]
unsafe extern "C-unwind" fn is_inter_block(mbmi: *const MB_MODE_INFO) -> i32 {
    return (is_intrabc_block(mbmi) != 0 || (*mbmi).ref_frame[0] as i32 > INTRA_FRAME as i32)
        as i32;
}
#[inline]
unsafe extern "C-unwind" fn has_second_ref(mbmi: *const MB_MODE_INFO) -> i32 {
    return ((*mbmi).ref_frame[1] as i32 > INTRA_FRAME as i32) as i32;
}
#[inline]
unsafe extern "C-unwind" fn has_uni_comp_refs(mbmi: *const MB_MODE_INFO) -> i32 {
    return (has_second_ref(mbmi) != 0
        && ((*mbmi).ref_frame[0] as i32 >= BWDREF_FRAME as i32) as i32
            ^ ((*mbmi).ref_frame[1] as i32 >= BWDREF_FRAME as i32) as i32
            == 0) as i32;
}
unsafe extern "C-unwind" fn get_ref_filter_type(
    ref_mbmi: *const MB_MODE_INFO,
    xd: *const MACROBLOCKD,
    dir: i32,
    ref_frame: MV_REFERENCE_FRAME,
) -> InterpFilter {
    return (if (*ref_mbmi).ref_frame[0] as i32 == ref_frame as i32
        || (*ref_mbmi).ref_frame[1] as i32 == ref_frame as i32
    {
        av1_extract_interp_filter((*ref_mbmi).interp_filters, dir & 0x1) as i32
    } else {
        SWITCHABLE_FILTERS as i32
    }) as InterpFilter;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_get_pred_context_switchable_interp"
)]
pub unsafe extern "C-unwind" fn av1_get_pred_context_switchable_interp(
    xd: *const MACROBLOCKD,
    dir: i32,
) -> i32 {
    let mbmi: *const MB_MODE_INFO = *((*xd).mi).offset(0);
    let ctx_offset: i32 = ((*mbmi).ref_frame[1] as i32 > INTRA_FRAME as i32) as i32
        * (SWITCHABLE_FILTERS as i32 as i32 + 1);
    if cfg!(debug_assertions) as i32 != 0 && !(dir == 0 || dir == 1) {
        crate::platform::ferrisma_assert_fail(
            b"dir == 0 || dir == 1\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/pred_common.c\0" as *const u8 as *const core::ffi::c_char,
            34 as u32,
            (::core::mem::transmute::<[u8; 39], [core::ffi::c_char; 39]>(
                *b"av1_get_pred_context_switchable_interp\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let ref_frame: MV_REFERENCE_FRAME = (*mbmi).ref_frame[0];
    let mut filter_type_ctx: i32 = ctx_offset + (dir & 0x1) * ((SWITCHABLE_FILTERS as i32 + 1) * 2);
    let mut left_type: i32 = SWITCHABLE_FILTERS as i32;
    let mut above_type: i32 = SWITCHABLE_FILTERS as i32;
    if (*xd).left_available {
        left_type = get_ref_filter_type(*((*xd).mi).offset(-1 as isize), xd, dir, ref_frame) as i32;
    }
    if (*xd).up_available {
        above_type = get_ref_filter_type(
            *((*xd).mi).offset(-(*xd).mi_stride as isize),
            xd,
            dir,
            ref_frame,
        ) as i32;
    }
    if left_type == above_type {
        filter_type_ctx += left_type;
    } else if left_type == SWITCHABLE_FILTERS as i32 {
        if cfg!(debug_assertions) as i32 != 0 && !(above_type != SWITCHABLE_FILTERS as i32) {
            crate::platform::ferrisma_assert_fail(
                b"above_type != SWITCHABLE_FILTERS\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/common/pred_common.c\0" as *const u8 as *const core::ffi::c_char,
                54 as u32,
                (::core::mem::transmute::<[u8; 39], [core::ffi::c_char; 39]>(
                    *b"av1_get_pred_context_switchable_interp\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        filter_type_ctx += above_type;
    } else if above_type == SWITCHABLE_FILTERS as i32 {
        if cfg!(debug_assertions) as i32 != 0 && !(left_type != SWITCHABLE_FILTERS as i32) {
            crate::platform::ferrisma_assert_fail(
                b"left_type != SWITCHABLE_FILTERS\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/common/pred_common.c\0" as *const u8 as *const core::ffi::c_char,
                57 as u32,
                (::core::mem::transmute::<[u8; 39], [core::ffi::c_char; 39]>(
                    *b"av1_get_pred_context_switchable_interp\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        filter_type_ctx += left_type;
    } else {
        filter_type_ctx += SWITCHABLE_FILTERS as i32;
    }
    return filter_type_ctx;
}
unsafe extern "C-unwind" fn palette_add_to_cache(cache: *mut u16, n: *mut i32, val: u16) {
    if *n > 0 && val as i32 == *cache.offset((*n - 1) as isize) as i32 {
        return;
    }
    let fresh4 = *n;
    *n = *n + 1;
    *cache.offset(fresh4 as isize) = val;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_get_palette_cache")]
pub unsafe extern "C-unwind" fn av1_get_palette_cache(
    xd: *const MACROBLOCKD,
    plane: i32,
    cache: *mut u16,
) -> i32 {
    let row: i32 = -(*xd).mb_to_top_edge >> 3;
    let above_mi: *const MB_MODE_INFO = if row % (1 << MIN_SB_SIZE_LOG2) != 0 {
        (*xd).above_mbmi
    } else {
        0 as *mut MB_MODE_INFO
    };
    let left_mi: *const MB_MODE_INFO = (*xd).left_mbmi;
    let mut above_n: i32 = 0;
    let mut left_n: i32 = 0;
    if !above_mi.is_null() {
        above_n = (*above_mi).palette_mode_info.palette_size[(plane != 0) as i32 as usize] as i32;
    }
    if !left_mi.is_null() {
        left_n = (*left_mi).palette_mode_info.palette_size[(plane != 0) as i32 as usize] as i32;
    }
    if above_n == 0 && left_n == 0 {
        return 0;
    }
    let mut above_idx: i32 = plane * PALETTE_MAX_SIZE;
    let mut left_idx: i32 = plane * PALETTE_MAX_SIZE;
    let mut n: i32 = 0;
    let above_colors: *const u16 = if !above_mi.is_null() {
        ((*above_mi).palette_mode_info.palette_colors).as_ptr()
    } else {
        0 as *const u16
    };
    let left_colors: *const u16 = if !left_mi.is_null() {
        ((*left_mi).palette_mode_info.palette_colors).as_ptr()
    } else {
        0 as *const u16
    };
    while above_n > 0 && left_n > 0 {
        let v_above: u16 = *above_colors.offset(above_idx as isize);
        let v_left: u16 = *left_colors.offset(left_idx as isize);
        if (v_left as i32) < v_above as i32 {
            palette_add_to_cache(cache, &raw mut n, v_left);
            left_idx += 1;
            left_n -= 1;
        } else {
            palette_add_to_cache(cache, &raw mut n, v_above);
            above_idx += 1;
            above_n -= 1;
            if v_left as i32 == v_above as i32 {
                left_idx += 1;
                left_n -= 1;
            }
        }
    }
    loop {
        let fresh0 = above_n;
        above_n = above_n - 1;
        if !(fresh0 > 0) {
            break;
        }
        let fresh1 = above_idx;
        above_idx = above_idx + 1;
        let val: u16 = *above_colors.offset(fresh1 as isize);
        palette_add_to_cache(cache, &raw mut n, val);
    }
    loop {
        let fresh2 = left_n;
        left_n = left_n - 1;
        if !(fresh2 > 0) {
            break;
        }
        let fresh3 = left_idx;
        left_idx = left_idx + 1;
        let val_0: u16 = *left_colors.offset(fresh3 as isize);
        palette_add_to_cache(cache, &raw mut n, val_0);
    }
    if cfg!(debug_assertions) as i32 != 0 && !(n <= 2 * 8) {
        crate::platform::ferrisma_assert_fail(
            b"n <= 2 * PALETTE_MAX_SIZE\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/pred_common.c\0" as *const u8 as *const core::ffi::c_char,
            113 as u32,
            (::core::mem::transmute::<[u8; 22], [core::ffi::c_char; 22]>(
                *b"av1_get_palette_cache\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    return n;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_get_intra_inter_context"
)]
pub unsafe extern "C-unwind" fn av1_get_intra_inter_context(xd: *const MACROBLOCKD) -> i32 {
    let above_mbmi: *const MB_MODE_INFO = (*xd).above_mbmi;
    let left_mbmi: *const MB_MODE_INFO = (*xd).left_mbmi;
    let has_above: i32 = (*xd).up_available as i32;
    let has_left: i32 = (*xd).left_available as i32;
    if has_above != 0 && has_left != 0 {
        let above_intra: i32 = (is_inter_block(above_mbmi) == 0) as i32;
        let left_intra: i32 = (is_inter_block(left_mbmi) == 0) as i32;
        return if left_intra != 0 && above_intra != 0 {
            3
        } else {
            (left_intra != 0 || above_intra != 0) as i32
        };
    } else if has_above != 0 || has_left != 0 {
        return 2
            * (is_inter_block(if has_above != 0 {
                above_mbmi
            } else {
                left_mbmi
            }) == 0) as i32;
    } else {
        return 0;
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_get_reference_mode_context"
)]
pub unsafe extern "C-unwind" fn av1_get_reference_mode_context(xd: *const MACROBLOCKD) -> i32 {
    let mut ctx: i32 = 0;
    let above_mbmi: *const MB_MODE_INFO = (*xd).above_mbmi;
    let left_mbmi: *const MB_MODE_INFO = (*xd).left_mbmi;
    let has_above: i32 = (*xd).up_available as i32;
    let has_left: i32 = (*xd).left_available as i32;
    if has_above != 0 && has_left != 0 {
        if has_second_ref(above_mbmi) == 0 && has_second_ref(left_mbmi) == 0 {
            ctx = ((*above_mbmi).ref_frame[0] as i32 >= BWDREF_FRAME as i32
                && (*above_mbmi).ref_frame[0] as i32 <= ALTREF_FRAME as i32)
                as i32
                ^ ((*left_mbmi).ref_frame[0] as i32 >= BWDREF_FRAME as i32
                    && (*left_mbmi).ref_frame[0] as i32 <= ALTREF_FRAME as i32)
                    as i32;
        } else if has_second_ref(above_mbmi) == 0 {
            ctx = 2
                + ((*above_mbmi).ref_frame[0] as i32 >= BWDREF_FRAME as i32
                    && (*above_mbmi).ref_frame[0] as i32 <= ALTREF_FRAME as i32
                    || is_inter_block(above_mbmi) == 0) as i32;
        } else if has_second_ref(left_mbmi) == 0 {
            ctx = 2
                + ((*left_mbmi).ref_frame[0] as i32 >= BWDREF_FRAME as i32
                    && (*left_mbmi).ref_frame[0] as i32 <= ALTREF_FRAME as i32
                    || is_inter_block(left_mbmi) == 0) as i32;
        } else {
            ctx = 4;
        }
    } else if has_above != 0 || has_left != 0 {
        let edge_mbmi: *const MB_MODE_INFO = if has_above != 0 {
            above_mbmi
        } else {
            left_mbmi
        };
        if has_second_ref(edge_mbmi) == 0 {
            ctx = ((*edge_mbmi).ref_frame[0] as i32 >= BWDREF_FRAME as i32
                && (*edge_mbmi).ref_frame[0] as i32 <= ALTREF_FRAME as i32)
                as i32;
        } else {
            ctx = 3;
        }
    } else {
        ctx = 1;
    }
    if cfg!(debug_assertions) as i32 != 0 && !(ctx >= 0 && ctx < 5) {
        crate::platform::ferrisma_assert_fail(
            b"ctx >= 0 && ctx < COMP_INTER_CONTEXTS\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/pred_common.c\0" as *const u8 as *const core::ffi::c_char,
            183 as u32,
            (::core::mem::transmute::<[u8; 31], [core::ffi::c_char; 31]>(
                *b"av1_get_reference_mode_context\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    return ctx;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_get_comp_reference_type_context"
)]
pub unsafe extern "C-unwind" fn av1_get_comp_reference_type_context(xd: *const MACROBLOCKD) -> i32 {
    let mut pred_context: i32 = 0;
    let above_mbmi: *const MB_MODE_INFO = (*xd).above_mbmi;
    let left_mbmi: *const MB_MODE_INFO = (*xd).left_mbmi;
    let above_in_image: i32 = (*xd).up_available as i32;
    let left_in_image: i32 = (*xd).left_available as i32;
    if above_in_image != 0 && left_in_image != 0 {
        let above_intra: i32 = (is_inter_block(above_mbmi) == 0) as i32;
        let left_intra: i32 = (is_inter_block(left_mbmi) == 0) as i32;
        if above_intra != 0 && left_intra != 0 {
            pred_context = 2;
        } else if above_intra != 0 || left_intra != 0 {
            let inter_mbmi: *const MB_MODE_INFO = if above_intra != 0 {
                left_mbmi
            } else {
                above_mbmi
            };
            if has_second_ref(inter_mbmi) == 0 {
                pred_context = 2;
            } else {
                pred_context = 1 + 2 * has_uni_comp_refs(inter_mbmi);
            }
        } else {
            let a_sg: i32 = (has_second_ref(above_mbmi) == 0) as i32;
            let l_sg: i32 = (has_second_ref(left_mbmi) == 0) as i32;
            let frfa: MV_REFERENCE_FRAME = (*above_mbmi).ref_frame[0];
            let frfl: MV_REFERENCE_FRAME = (*left_mbmi).ref_frame[0];
            if a_sg != 0 && l_sg != 0 {
                pred_context = 1 + 2
                    * ((frfa as i32 >= BWDREF_FRAME as i32 && frfa as i32 <= ALTREF_FRAME as i32)
                        as i32
                        ^ (frfl as i32 >= BWDREF_FRAME as i32 && frfl as i32 <= ALTREF_FRAME as i32)
                            as i32
                        == 0) as i32;
            } else if l_sg != 0 || a_sg != 0 {
                let uni_rfc: i32 = if a_sg != 0 {
                    has_uni_comp_refs(left_mbmi) as i32
                } else {
                    has_uni_comp_refs(above_mbmi) as i32
                };
                if uni_rfc == 0 {
                    pred_context = 1;
                } else {
                    pred_context = 3
                        + ((frfa as i32 >= BWDREF_FRAME as i32
                            && frfa as i32 <= ALTREF_FRAME as i32)
                            as i32
                            ^ (frfl as i32 >= BWDREF_FRAME as i32
                                && frfl as i32 <= ALTREF_FRAME as i32)
                                as i32
                            == 0) as i32;
                }
            } else {
                let a_uni_rfc: i32 = has_uni_comp_refs(above_mbmi) as i32;
                let l_uni_rfc: i32 = has_uni_comp_refs(left_mbmi) as i32;
                if a_uni_rfc == 0 && l_uni_rfc == 0 {
                    pred_context = 0;
                } else if a_uni_rfc == 0 || l_uni_rfc == 0 {
                    pred_context = 2;
                } else {
                    pred_context = 3
                        + ((frfa as i32 == BWDREF_FRAME as i32) as i32
                            ^ (frfl as i32 == BWDREF_FRAME as i32) as i32
                            == 0) as i32;
                }
            }
        }
    } else if above_in_image != 0 || left_in_image != 0 {
        let edge_mbmi: *const MB_MODE_INFO = if above_in_image != 0 {
            above_mbmi
        } else {
            left_mbmi
        };
        if is_inter_block(edge_mbmi) == 0 {
            pred_context = 2;
        } else if has_second_ref(edge_mbmi) == 0 {
            pred_context = 2;
        } else {
            pred_context = 4 * has_uni_comp_refs(edge_mbmi);
        }
    } else {
        pred_context = 2;
    }
    if cfg!(debug_assertions) as i32 != 0 && !(pred_context >= 0 && pred_context < 5) {
        crate::platform::ferrisma_assert_fail(
            b"pred_context >= 0 && pred_context < COMP_REF_TYPE_CONTEXTS\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/common/pred_common.c\0" as *const u8 as *const core::ffi::c_char,
            253 as u32,
            (::core::mem::transmute::<[u8; 36], [core::ffi::c_char; 36]>(
                *b"av1_get_comp_reference_type_context\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    return pred_context;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_get_pred_context_uni_comp_ref_p"
)]
pub unsafe extern "C-unwind" fn av1_get_pred_context_uni_comp_ref_p(xd: *const MACROBLOCKD) -> i32 {
    let ref_counts: *const u8 = &*((*xd).neighbors_ref_counts).as_ptr().offset(0) as *const u8;
    let frf_count: i32 = *ref_counts.offset(LAST_FRAME as i32 as isize) as i32
        + *ref_counts.offset(LAST2_FRAME as i32 as isize) as i32
        + *ref_counts.offset(LAST3_FRAME as i32 as isize) as i32
        + *ref_counts.offset(GOLDEN_FRAME as i32 as isize) as i32;
    let brf_count: i32 = *ref_counts.offset(BWDREF_FRAME as i32 as isize) as i32
        + *ref_counts.offset(ALTREF2_FRAME as i32 as isize) as i32
        + *ref_counts.offset(ALTREF_FRAME as i32 as isize) as i32;
    let pred_context: i32 = if frf_count == brf_count {
        1
    } else if frf_count < brf_count {
        0
    } else {
        2
    };
    if cfg!(debug_assertions) as i32 != 0 && !(pred_context >= 0 && pred_context < 3) {
        crate::platform::ferrisma_assert_fail(
            b"pred_context >= 0 && pred_context < UNI_COMP_REF_CONTEXTS\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/common/pred_common.c\0" as *const u8 as *const core::ffi::c_char,
            278 as u32,
            (::core::mem::transmute::<[u8; 36], [core::ffi::c_char; 36]>(
                *b"av1_get_pred_context_uni_comp_ref_p\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    return pred_context;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_get_pred_context_uni_comp_ref_p1"
)]
pub unsafe extern "C-unwind" fn av1_get_pred_context_uni_comp_ref_p1(
    xd: *const MACROBLOCKD,
) -> i32 {
    let ref_counts: *const u8 = &*((*xd).neighbors_ref_counts).as_ptr().offset(0) as *const u8;
    let last2_count: i32 = *ref_counts.offset(LAST2_FRAME as i32 as isize) as i32;
    let last3_or_gld_count: i32 = *ref_counts.offset(LAST3_FRAME as i32 as isize) as i32
        + *ref_counts.offset(GOLDEN_FRAME as i32 as isize) as i32;
    let pred_context: i32 = if last2_count == last3_or_gld_count {
        1
    } else if last2_count < last3_or_gld_count {
        0
    } else {
        2
    };
    if cfg!(debug_assertions) as i32 != 0 && !(pred_context >= 0 && pred_context < 3) {
        crate::platform::ferrisma_assert_fail(
            b"pred_context >= 0 && pred_context < UNI_COMP_REF_CONTEXTS\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/common/pred_common.c\0" as *const u8 as *const core::ffi::c_char,
            303 as u32,
            (::core::mem::transmute::<[u8; 37], [core::ffi::c_char; 37]>(
                *b"av1_get_pred_context_uni_comp_ref_p1\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    return pred_context;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_get_pred_context_uni_comp_ref_p2"
)]
pub unsafe extern "C-unwind" fn av1_get_pred_context_uni_comp_ref_p2(
    xd: *const MACROBLOCKD,
) -> i32 {
    let ref_counts: *const u8 = &*((*xd).neighbors_ref_counts).as_ptr().offset(0) as *const u8;
    let last3_count: i32 = *ref_counts.offset(LAST3_FRAME as i32 as isize) as i32;
    let gld_count: i32 = *ref_counts.offset(GOLDEN_FRAME as i32 as isize) as i32;
    let pred_context: i32 = if last3_count == gld_count {
        1
    } else if last3_count < gld_count {
        0
    } else {
        2
    };
    if cfg!(debug_assertions) as i32 != 0 && !(pred_context >= 0 && pred_context < 3) {
        crate::platform::ferrisma_assert_fail(
            b"pred_context >= 0 && pred_context < UNI_COMP_REF_CONTEXTS\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/common/pred_common.c\0" as *const u8 as *const core::ffi::c_char,
            326 as u32,
            (::core::mem::transmute::<[u8; 37], [core::ffi::c_char; 37]>(
                *b"av1_get_pred_context_uni_comp_ref_p2\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    return pred_context;
}
unsafe extern "C-unwind" fn get_pred_context_ll2_or_l3gld(xd: *const MACROBLOCKD) -> i32 {
    let ref_counts: *const u8 = &*((*xd).neighbors_ref_counts).as_ptr().offset(0) as *const u8;
    let last_last2_count: i32 = *ref_counts.offset(LAST_FRAME as i32 as isize) as i32
        + *ref_counts.offset(LAST2_FRAME as i32 as isize) as i32;
    let last3_gld_count: i32 = *ref_counts.offset(LAST3_FRAME as i32 as isize) as i32
        + *ref_counts.offset(GOLDEN_FRAME as i32 as isize) as i32;
    let pred_context: i32 = if last_last2_count == last3_gld_count {
        1
    } else if last_last2_count < last3_gld_count {
        0
    } else {
        2
    };
    if cfg!(debug_assertions) as i32 != 0 && !(pred_context >= 0 && pred_context < 3) {
        crate::platform::ferrisma_assert_fail(
            b"pred_context >= 0 && pred_context < REF_CONTEXTS\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/common/pred_common.c\0" as *const u8 as *const core::ffi::c_char,
            347 as u32,
            (::core::mem::transmute::<[u8; 30], [core::ffi::c_char; 30]>(
                *b"get_pred_context_ll2_or_l3gld\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    return pred_context;
}
unsafe extern "C-unwind" fn get_pred_context_last_or_last2(xd: *const MACROBLOCKD) -> i32 {
    let ref_counts: *const u8 = &*((*xd).neighbors_ref_counts).as_ptr().offset(0) as *const u8;
    let last_count: i32 = *ref_counts.offset(LAST_FRAME as i32 as isize) as i32;
    let last2_count: i32 = *ref_counts.offset(LAST2_FRAME as i32 as isize) as i32;
    let pred_context: i32 = if last_count == last2_count {
        1
    } else if last_count < last2_count {
        0
    } else {
        2
    };
    if cfg!(debug_assertions) as i32 != 0 && !(pred_context >= 0 && pred_context < 3) {
        crate::platform::ferrisma_assert_fail(
            b"pred_context >= 0 && pred_context < REF_CONTEXTS\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/common/pred_common.c\0" as *const u8 as *const core::ffi::c_char,
            363 as u32,
            (::core::mem::transmute::<[u8; 31], [core::ffi::c_char; 31]>(
                *b"get_pred_context_last_or_last2\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    return pred_context;
}
unsafe extern "C-unwind" fn get_pred_context_last3_or_gld(xd: *const MACROBLOCKD) -> i32 {
    let ref_counts: *const u8 = &*((*xd).neighbors_ref_counts).as_ptr().offset(0) as *const u8;
    let last3_count: i32 = *ref_counts.offset(LAST3_FRAME as i32 as isize) as i32;
    let gld_count: i32 = *ref_counts.offset(GOLDEN_FRAME as i32 as isize) as i32;
    let pred_context: i32 = if last3_count == gld_count {
        1
    } else if last3_count < gld_count {
        0
    } else {
        2
    };
    if cfg!(debug_assertions) as i32 != 0 && !(pred_context >= 0 && pred_context < 3) {
        crate::platform::ferrisma_assert_fail(
            b"pred_context >= 0 && pred_context < REF_CONTEXTS\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/common/pred_common.c\0" as *const u8 as *const core::ffi::c_char,
            379 as u32,
            (::core::mem::transmute::<[u8; 30], [core::ffi::c_char; 30]>(
                *b"get_pred_context_last3_or_gld\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    return pred_context;
}
unsafe extern "C-unwind" fn get_pred_context_brfarf2_or_arf(xd: *const MACROBLOCKD) -> i32 {
    let ref_counts: *const u8 = &*((*xd).neighbors_ref_counts).as_ptr().offset(0) as *const u8;
    let brfarf2_count: i32 = *ref_counts.offset(BWDREF_FRAME as i32 as isize) as i32
        + *ref_counts.offset(ALTREF2_FRAME as i32 as isize) as i32;
    let arf_count: i32 = *ref_counts.offset(ALTREF_FRAME as i32 as isize) as i32;
    let pred_context: i32 = if brfarf2_count == arf_count {
        1
    } else if brfarf2_count < arf_count {
        0
    } else {
        2
    };
    if cfg!(debug_assertions) as i32 != 0 && !(pred_context >= 0 && pred_context < 3) {
        crate::platform::ferrisma_assert_fail(
            b"pred_context >= 0 && pred_context < REF_CONTEXTS\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/common/pred_common.c\0" as *const u8 as *const core::ffi::c_char,
            396 as u32,
            (::core::mem::transmute::<[u8; 32], [core::ffi::c_char; 32]>(
                *b"get_pred_context_brfarf2_or_arf\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    return pred_context;
}
unsafe extern "C-unwind" fn get_pred_context_brf_or_arf2(xd: *const MACROBLOCKD) -> i32 {
    let ref_counts: *const u8 = &*((*xd).neighbors_ref_counts).as_ptr().offset(0) as *const u8;
    let brf_count: i32 = *ref_counts.offset(BWDREF_FRAME as i32 as isize) as i32;
    let arf2_count: i32 = *ref_counts.offset(ALTREF2_FRAME as i32 as isize) as i32;
    let pred_context: i32 = if brf_count == arf2_count {
        1
    } else if brf_count < arf2_count {
        0
    } else {
        2
    };
    if cfg!(debug_assertions) as i32 != 0 && !(pred_context >= 0 && pred_context < 3) {
        crate::platform::ferrisma_assert_fail(
            b"pred_context >= 0 && pred_context < REF_CONTEXTS\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/common/pred_common.c\0" as *const u8 as *const core::ffi::c_char,
            412 as u32,
            (::core::mem::transmute::<[u8; 29], [core::ffi::c_char; 29]>(
                *b"get_pred_context_brf_or_arf2\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    return pred_context;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_get_pred_context_comp_ref_p"
)]
pub unsafe extern "C-unwind" fn av1_get_pred_context_comp_ref_p(xd: *const MACROBLOCKD) -> i32 {
    return get_pred_context_ll2_or_l3gld(xd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_get_pred_context_comp_ref_p1"
)]
pub unsafe extern "C-unwind" fn av1_get_pred_context_comp_ref_p1(xd: *const MACROBLOCKD) -> i32 {
    return get_pred_context_last_or_last2(xd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_get_pred_context_comp_ref_p2"
)]
pub unsafe extern "C-unwind" fn av1_get_pred_context_comp_ref_p2(xd: *const MACROBLOCKD) -> i32 {
    return get_pred_context_last3_or_gld(xd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_get_pred_context_comp_bwdref_p"
)]
pub unsafe extern "C-unwind" fn av1_get_pred_context_comp_bwdref_p(xd: *const MACROBLOCKD) -> i32 {
    return get_pred_context_brfarf2_or_arf(xd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_get_pred_context_comp_bwdref_p1"
)]
pub unsafe extern "C-unwind" fn av1_get_pred_context_comp_bwdref_p1(xd: *const MACROBLOCKD) -> i32 {
    return get_pred_context_brf_or_arf2(xd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_get_pred_context_single_ref_p1"
)]
pub unsafe extern "C-unwind" fn av1_get_pred_context_single_ref_p1(xd: *const MACROBLOCKD) -> i32 {
    let ref_counts: *const u8 = &*((*xd).neighbors_ref_counts).as_ptr().offset(0) as *const u8;
    let fwd_count: i32 = *ref_counts.offset(LAST_FRAME as i32 as isize) as i32
        + *ref_counts.offset(LAST2_FRAME as i32 as isize) as i32
        + *ref_counts.offset(LAST3_FRAME as i32 as isize) as i32
        + *ref_counts.offset(GOLDEN_FRAME as i32 as isize) as i32;
    let bwd_count: i32 = *ref_counts.offset(BWDREF_FRAME as i32 as isize) as i32
        + *ref_counts.offset(ALTREF2_FRAME as i32 as isize) as i32
        + *ref_counts.offset(ALTREF_FRAME as i32 as isize) as i32;
    let pred_context: i32 = if fwd_count == bwd_count {
        1
    } else if fwd_count < bwd_count {
        0
    } else {
        2
    };
    if cfg!(debug_assertions) as i32 != 0 && !(pred_context >= 0 && pred_context < 3) {
        crate::platform::ferrisma_assert_fail(
            b"pred_context >= 0 && pred_context < REF_CONTEXTS\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/common/pred_common.c\0" as *const u8 as *const core::ffi::c_char,
            468 as u32,
            (::core::mem::transmute::<[u8; 35], [core::ffi::c_char; 35]>(
                *b"av1_get_pred_context_single_ref_p1\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    return pred_context;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_get_pred_context_single_ref_p2"
)]
pub unsafe extern "C-unwind" fn av1_get_pred_context_single_ref_p2(xd: *const MACROBLOCKD) -> i32 {
    return get_pred_context_brfarf2_or_arf(xd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_get_pred_context_single_ref_p3"
)]
pub unsafe extern "C-unwind" fn av1_get_pred_context_single_ref_p3(xd: *const MACROBLOCKD) -> i32 {
    return get_pred_context_ll2_or_l3gld(xd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_get_pred_context_single_ref_p4"
)]
pub unsafe extern "C-unwind" fn av1_get_pred_context_single_ref_p4(xd: *const MACROBLOCKD) -> i32 {
    return get_pred_context_last_or_last2(xd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_get_pred_context_single_ref_p5"
)]
pub unsafe extern "C-unwind" fn av1_get_pred_context_single_ref_p5(xd: *const MACROBLOCKD) -> i32 {
    return get_pred_context_last3_or_gld(xd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_get_pred_context_single_ref_p6"
)]
pub unsafe extern "C-unwind" fn av1_get_pred_context_single_ref_p6(xd: *const MACROBLOCKD) -> i32 {
    return get_pred_context_brf_or_arf2(xd);
}
