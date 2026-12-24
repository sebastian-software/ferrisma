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

// Ported from upstream/aom/av1/encoder/encodemv.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::aom_dsp::entenc::od_ec_encode_cdf_q15;
use crate::av1::encoder::cost::av1_cost_tokens_from_cdf;
use crate::av1::encoder::types::*;
use crate::types::*;
use libc::abs;

#[inline]
unsafe extern "C-unwind" fn get_msb(n: u32) -> i32 {
    if cfg!(debug_assertions) as i32 != 0 && !(n != 0 as u32) {
        crate::platform::ferrisma_assert_fail(
            b"n != 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_ports/bitops.h\0" as *const u8 as *const core::ffi::c_char,
            43 as u32,
            (::core::mem::transmute::<[u8; 8], [core::ffi::c_char; 8]>(*b"get_msb\0")).as_ptr(),
        );
    } else {
    };
    return 31 ^ n.leading_zeros() as i32;
}
#[inline]
unsafe extern "C-unwind" fn update_cdf(cdf: *mut aom_cdf_prob, val: i8, nsymbs: i32) {
    if cfg!(debug_assertions) as i32 != 0 && !(nsymbs < 17) {
        crate::platform::ferrisma_assert_fail(
            b"nsymbs < 17\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/prob.h\0" as *const u8 as *const core::ffi::c_char,
            111 as u32,
            (::core::mem::transmute::<[u8; 11], [core::ffi::c_char; 11]>(*b"update_cdf\0"))
                .as_ptr(),
        );
    } else {
    };
    let count: i32 = *cdf.offset(nsymbs as isize) as i32;
    let rate: i32 = 4 + (count >> 4) + (nsymbs > 3) as i32;
    let mut i: i32 = 0;
    loop {
        if i < val as i32 {
            let fresh0 = &raw mut *cdf.offset(i as isize);
            *fresh0 = (*fresh0 as i32 + (CDF_PROB_TOP - *cdf.offset(i as isize) as i32 >> rate))
                as aom_cdf_prob;
        } else {
            let fresh1 = &raw mut *cdf.offset(i as isize);
            *fresh1 = (*fresh1 as i32 - (*cdf.offset(i as isize) as i32 >> rate)) as aom_cdf_prob;
        }
        i += 1;
        if !(i < nsymbs - 1) {
            break;
        }
    }
    let fresh2 = &raw mut *cdf.offset(nsymbs as isize);
    *fresh2 = (*fresh2 as i32 + (count < 32) as i32) as aom_cdf_prob;
}
#[inline]
unsafe extern "C-unwind" fn integer_mv_precision(mv: *mut MV) {
    let mut mod_0: i32 = (*mv).row as i32 % 8;
    if mod_0 != 0 {
        (*mv).row = ((*mv).row as i32 - mod_0) as i16;
        if abs(mod_0) > 4 {
            if mod_0 > 0 {
                (*mv).row = ((*mv).row as i32 + 8) as i16;
            } else {
                (*mv).row = ((*mv).row as i32 - 8) as i16;
            }
        }
    }
    mod_0 = (*mv).col as i32 % 8;
    if mod_0 != 0 {
        (*mv).col = ((*mv).col as i32 - mod_0) as i16;
        if abs(mod_0) > 4 {
            if mod_0 > 0 {
                (*mv).col = ((*mv).col as i32 + 8) as i16;
            } else {
                (*mv).col = ((*mv).col as i32 - 8) as i16;
            }
        }
    }
}
#[inline]
extern "C-unwind" fn mv_joint_vertical(type_0: MV_JOINT_TYPE) -> i32 {
    return (type_0 as i32 == MV_JOINT_HZVNZ as i32 || type_0 as i32 == MV_JOINT_HNZVNZ as i32)
        as i32;
}
#[inline]
extern "C-unwind" fn mv_joint_horizontal(type_0: MV_JOINT_TYPE) -> i32 {
    return (type_0 as i32 == MV_JOINT_HNZVZ as i32 || type_0 as i32 == MV_JOINT_HNZVNZ as i32)
        as i32;
}
#[inline]
unsafe extern "C-unwind" fn has_second_ref(mbmi: *const MB_MODE_INFO) -> i32 {
    return ((*mbmi).ref_frame[1] as i32 > INTRA_FRAME as i32) as i32;
}
#[inline]
unsafe extern "C-unwind" fn comp_ref0(ref_idx: i32) -> MV_REFERENCE_FRAME {
    static lut: [MV_REFERENCE_FRAME; 9] = [
        LAST_FRAME as i32 as MV_REFERENCE_FRAME,
        LAST_FRAME as i32 as MV_REFERENCE_FRAME,
        LAST_FRAME as i32 as MV_REFERENCE_FRAME,
        BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
        LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
        LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
        LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
        BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
        ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
    ];
    if cfg!(debug_assertions) as i32 != 0
        && !((::core::mem::size_of::<[MV_REFERENCE_FRAME; 9]>() as usize)
            .wrapping_div(::core::mem::size_of::<MV_REFERENCE_FRAME>() as usize)
            as i32
            == TOTAL_UNIDIR_COMP_REFS as i32)
    {
        crate::platform::ferrisma_assert_fail(
            b"NELEMENTS(lut) == TOTAL_UNIDIR_COMP_REFS\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
            397 as u32,
            (::core::mem::transmute::<[u8; 10], [core::ffi::c_char; 10]>(*b"comp_ref0\0")).as_ptr(),
        );
    } else {
    };
    return lut[ref_idx as usize];
}
#[inline]
unsafe extern "C-unwind" fn comp_ref1(ref_idx: i32) -> MV_REFERENCE_FRAME {
    static lut: [MV_REFERENCE_FRAME; 9] = [
        LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
        LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
        GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
        ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
        LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
        GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
        GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
        ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
        ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
    ];
    if cfg!(debug_assertions) as i32 != 0
        && !((::core::mem::size_of::<[MV_REFERENCE_FRAME; 9]>() as usize)
            .wrapping_div(::core::mem::size_of::<MV_REFERENCE_FRAME>() as usize)
            as i32
            == TOTAL_UNIDIR_COMP_REFS as i32)
    {
        crate::platform::ferrisma_assert_fail(
            b"NELEMENTS(lut) == TOTAL_UNIDIR_COMP_REFS\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
            413 as u32,
            (::core::mem::transmute::<[u8; 10], [core::ffi::c_char; 10]>(*b"comp_ref1\0")).as_ptr(),
        );
    } else {
    };
    return lut[ref_idx as usize];
}
#[inline]
unsafe extern "C-unwind" fn lower_mv_precision(mv: *mut MV, allow_hp: i32, is_integer: i32) {
    if is_integer != 0 {
        integer_mv_precision(mv);
    } else if allow_hp == 0 {
        if (*mv).row as i32 & 1 != 0 {
            (*mv).row = ((*mv).row as i32 + if (*mv).row as i32 > 0 { -1 } else { 1 }) as i16;
        }
        if (*mv).col as i32 & 1 != 0 {
            (*mv).col = ((*mv).col as i32 + if (*mv).col as i32 > 0 { -1 } else { 1 }) as i16;
        }
    }
}
#[inline]
unsafe extern "C-unwind" fn get_uni_comp_ref_idx(rf: *const MV_REFERENCE_FRAME) -> i8 {
    if *rf.offset(1) as i32 <= INTRA_FRAME as i32 {
        return -1 as i8;
    }
    if (*rf.offset(0) as i32) < BWDREF_FRAME as i32 && *rf.offset(1) as i32 >= BWDREF_FRAME as i32 {
        return -1 as i8;
    }
    let mut ref_idx: i8 = 0 as i8;
    while (ref_idx as i32) < TOTAL_UNIDIR_COMP_REFS as i32 {
        if *rf.offset(0) as i32 == comp_ref0(ref_idx as i32) as i32
            && *rf.offset(1) as i32 == comp_ref1(ref_idx as i32) as i32
        {
            return ref_idx;
        }
        ref_idx += 1;
    }
    return -1 as i8;
}
#[inline]
unsafe extern "C-unwind" fn av1_ref_frame_type(rf: *const MV_REFERENCE_FRAME) -> i8 {
    if *rf.offset(1) as i32 > INTRA_FRAME as i32 {
        let uni_comp_ref_idx: i8 = get_uni_comp_ref_idx(rf) as i8;
        if uni_comp_ref_idx as i32 >= 0 {
            if cfg!(debug_assertions) as i32 != 0
                && !((REF_FRAMES as i32
                    + FWD_REFS as i32 * BWD_REFS as i32
                    + uni_comp_ref_idx as i32)
                    < REF_FRAMES as i32
                        + (FWD_REFS as i32 * BWD_REFS as i32 + TOTAL_UNIDIR_COMP_REFS as i32))
            {
                crate::platform::ferrisma_assert_fail(
                    b"(REF_FRAMES + FWD_REFS * BWD_REFS + uni_comp_ref_idx) < MODE_CTX_REF_FRAMES\0"
                        as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/common/mvref_common.h\0" as *const u8
                        as *const core::ffi::c_char,
                    118 as u32,
                    (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(
                        *b"av1_ref_frame_type\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            return (REF_FRAMES as i32 + FWD_REFS as i32 * BWD_REFS as i32 + uni_comp_ref_idx as i32)
                as i8;
        } else {
            return (REF_FRAMES as i32
                + (*rf.offset(0) as i32 - LAST_FRAME as i32)
                + (*rf.offset(1) as i32 - BWDREF_FRAME as i32) * FWD_REFS as i32)
                as i8;
        }
    }
    return *rf.offset(0);
}
#[inline]
unsafe extern "C-unwind" fn aom_write_cdf(
    w: *mut aom_writer,
    symb: i32,
    cdf: *const aom_cdf_prob,
    nsymbs: i32,
) {
    od_ec_encode_cdf_q15(&raw mut (*w).ec, symb, cdf as *const u16, nsymbs);
}
#[inline]
unsafe extern "C-unwind" fn aom_write_symbol(
    w: *mut aom_writer,
    symb: i32,
    cdf: *mut aom_cdf_prob,
    nsymbs: i32,
) {
    aom_write_cdf(w, symb, cdf, nsymbs);
    if (*w).allow_update_cdf != 0 {
        update_cdf(cdf, symb as i8, nsymbs);
    }
}
#[inline]
unsafe extern "C-unwind" fn av1_get_mv_joint(mv: *const MV) -> MV_JOINT_TYPE {
    return (((*mv).col != 0) as i32 | (((*mv).row != 0) as i32) << 1) as MV_JOINT_TYPE;
}
#[inline]
extern "C-unwind" fn av1_mv_class_base(c: MV_CLASS_TYPE) -> i32 {
    return if c as i32 != 0 {
        CLASS0_SIZE << c as i32 + 2
    } else {
        0
    };
}
#[inline]
unsafe extern "C-unwind" fn av1_log_in_base_2(n: u32) -> u8 {
    return (if n == 0 as u32 { 0 } else { get_msb(n) }) as u8;
}
#[inline]
unsafe extern "C-unwind" fn av1_get_mv_class(z: i32, offset: *mut i32) -> MV_CLASS_TYPE {
    if cfg!(debug_assertions) as i32 != 0 && !(z >= 0) {
        crate::platform::ferrisma_assert_fail(
            b"z >= 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encodemv.h\0" as *const u8 as *const core::ffi::c_char,
            68 as u32,
            (::core::mem::transmute::<[u8; 17], [core::ffi::c_char; 17]>(*b"av1_get_mv_class\0"))
                .as_ptr(),
        );
    } else {
    };
    let c: MV_CLASS_TYPE = av1_log_in_base_2((z >> 3) as u32);
    if cfg!(debug_assertions) as i32 != 0 && !(c as i32 <= MV_CLASS_10 as i32) {
        crate::platform::ferrisma_assert_fail(
            b"c <= MV_CLASS_10\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encodemv.h\0" as *const u8 as *const core::ffi::c_char,
            70 as u32,
            (::core::mem::transmute::<[u8; 17], [core::ffi::c_char; 17]>(*b"av1_get_mv_class\0"))
                .as_ptr(),
        );
    } else {
    };
    if !offset.is_null() {
        *offset = z - av1_mv_class_base(c);
    }
    return c;
}
unsafe extern "C-unwind" fn update_mv_component_stats(
    comp: i32,
    mvcomp: *mut nmv_component,
    precision: MvSubpelPrecision,
) {
    if cfg!(debug_assertions) as i32 != 0 && !(comp != 0) {
        crate::platform::ferrisma_assert_fail(
            b"comp != 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encodemv.c\0" as *const u8 as *const core::ffi::c_char,
            25 as u32,
            (::core::mem::transmute::<[u8; 26], [core::ffi::c_char; 26]>(
                *b"update_mv_component_stats\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let mut offset: i32 = 0;
    let sign: i32 = (comp < 0) as i32;
    let mag: i32 = if sign != 0 { -comp } else { comp };
    let mv_class: i32 = av1_get_mv_class(mag - 1, &raw mut offset) as i32;
    let d: i32 = offset >> 3;
    let fr: i32 = offset >> 1 & 3;
    let hp: i32 = offset & 1;
    update_cdf(((*mvcomp).sign_cdf).as_mut_ptr(), sign as i8, 2);
    update_cdf(
        ((*mvcomp).classes_cdf).as_mut_ptr(),
        mv_class as i8,
        MV_CLASSES,
    );
    if mv_class == MV_CLASS_0 as i32 {
        update_cdf(((*mvcomp).class0_cdf).as_mut_ptr(), d as i8, CLASS0_SIZE);
    } else {
        let n: i32 = mv_class + CLASS0_BITS - 1;
        let mut i: i32 = 0;
        while i < n {
            update_cdf(
                ((*mvcomp).bits_cdf[i as usize]).as_mut_ptr(),
                (d >> i & 1) as i8,
                2,
            );
            i += 1;
        }
    }
    if precision as i32 > MV_SUBPEL_NONE as i32 {
        let fp_cdf: *mut aom_cdf_prob = if mv_class == MV_CLASS_0 as i32 {
            ((*mvcomp).class0_fp_cdf[d as usize]).as_mut_ptr()
        } else {
            ((*mvcomp).fp_cdf).as_mut_ptr()
        };
        update_cdf(fp_cdf, fr as i8, MV_FP_SIZE);
    }
    if precision as i32 > MV_SUBPEL_LOW_PRECISION as i32 {
        let hp_cdf: *mut aom_cdf_prob = if mv_class == MV_CLASS_0 as i32 {
            ((*mvcomp).class0_hp_cdf).as_mut_ptr()
        } else {
            ((*mvcomp).hp_cdf).as_mut_ptr()
        };
        update_cdf(hp_cdf, hp as i8, 2);
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_update_mv_stats")]
pub unsafe extern "C-unwind" fn av1_update_mv_stats(
    mv: *const MV,
    ref_0: *const MV,
    mvctx: *mut nmv_context,
    precision: MvSubpelPrecision,
) {
    let diff: MV = {
        let init = mv {
            row: ((*mv).row as i32 - (*ref_0).row as i32) as i16,
            col: ((*mv).col as i32 - (*ref_0).col as i32) as i16,
        };
        init
    };
    let j: MV_JOINT_TYPE = av1_get_mv_joint(&diff) as MV_JOINT_TYPE;
    update_cdf(((*mvctx).joints_cdf).as_mut_ptr(), j as i8, MV_JOINTS);
    if mv_joint_vertical(j) != 0 {
        update_mv_component_stats(
            diff.row as i32,
            &raw mut *((*mvctx).comps).as_mut_ptr().offset(0),
            precision,
        );
    }
    if mv_joint_horizontal(j) != 0 {
        update_mv_component_stats(
            diff.col as i32,
            &raw mut *((*mvctx).comps).as_mut_ptr().offset(1),
            precision,
        );
    }
}
unsafe extern "C-unwind" fn encode_mv_component(
    w: *mut aom_writer,
    comp: i32,
    mvcomp: *mut nmv_component,
    precision: MvSubpelPrecision,
) {
    if cfg!(debug_assertions) as i32 != 0 && !(comp != 0) {
        crate::platform::ferrisma_assert_fail(
            b"comp != 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encodemv.c\0" as *const u8 as *const core::ffi::c_char,
            79 as u32,
            (::core::mem::transmute::<[u8; 20], [core::ffi::c_char; 20]>(
                *b"encode_mv_component\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let mut offset: i32 = 0;
    let sign: i32 = (comp < 0) as i32;
    let mag: i32 = if sign != 0 { -comp } else { comp };
    let mv_class: i32 = av1_get_mv_class(mag - 1, &raw mut offset) as i32;
    let d: i32 = offset >> 3;
    let fr: i32 = offset >> 1 & 3;
    let hp: i32 = offset & 1;
    aom_write_symbol(w, sign, ((*mvcomp).sign_cdf).as_mut_ptr(), 2);
    aom_write_symbol(
        w,
        mv_class,
        ((*mvcomp).classes_cdf).as_mut_ptr(),
        MV_CLASSES,
    );
    if mv_class == MV_CLASS_0 as i32 {
        aom_write_symbol(w, d, ((*mvcomp).class0_cdf).as_mut_ptr(), CLASS0_SIZE);
    } else {
        let mut i: i32 = 0;
        let n: i32 = mv_class + CLASS0_BITS - 1;
        i = 0;
        while i < n {
            aom_write_symbol(
                w,
                d >> i & 1,
                ((*mvcomp).bits_cdf[i as usize]).as_mut_ptr(),
                2,
            );
            i += 1;
        }
    }
    if precision as i32 > MV_SUBPEL_NONE as i32 {
        aom_write_symbol(
            w,
            fr,
            if mv_class == MV_CLASS_0 as i32 {
                ((*mvcomp).class0_fp_cdf[d as usize]).as_mut_ptr()
            } else {
                ((*mvcomp).fp_cdf).as_mut_ptr()
            },
            MV_FP_SIZE,
        );
    }
    if precision as i32 > MV_SUBPEL_LOW_PRECISION as i32 {
        aom_write_symbol(
            w,
            hp,
            if mv_class == MV_CLASS_0 as i32 {
                ((*mvcomp).class0_hp_cdf).as_mut_ptr()
            } else {
                ((*mvcomp).hp_cdf).as_mut_ptr()
            },
            2,
        );
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_build_nmv_component_cost_table"
)]
pub unsafe extern "C-unwind" fn av1_build_nmv_component_cost_table(
    mvcost: *mut i32,
    mvcomp: *const nmv_component,
    precision: MvSubpelPrecision,
) {
    let mut i: i32 = 0;
    let mut j: i32 = 0;
    let mut v: i32 = 0;
    let mut o: i32 = 0;
    let mut mantissa: i32 = 0;
    let mut sign_cost: [i32; 2] = [0; 2];
    let mut class_cost: [i32; 11] = [0; 11];
    let mut class0_cost: [i32; 2] = [0; 2];
    let mut bits_cost: [[i32; 2]; 10] = [[0; 2]; 10];
    let mut class0_fp_cost: [[i32; 4]; 2] = [[0; 4], [0; 4]];
    let mut fp_cost: [i32; 4] = [0; 4];
    let mut class0_hp_cost: [i32; 2] = [0; 2];
    let mut hp_cost: [i32; 2] = [0; 2];
    av1_cost_tokens_from_cdf(
        sign_cost.as_mut_ptr(),
        ((*mvcomp).sign_cdf).as_ptr(),
        0 as *const i32,
    );
    av1_cost_tokens_from_cdf(
        class_cost.as_mut_ptr(),
        ((*mvcomp).classes_cdf).as_ptr(),
        0 as *const i32,
    );
    av1_cost_tokens_from_cdf(
        class0_cost.as_mut_ptr(),
        ((*mvcomp).class0_cdf).as_ptr(),
        0 as *const i32,
    );
    i = 0;
    while i < MV_OFFSET_BITS {
        av1_cost_tokens_from_cdf(
            (bits_cost[i as usize]).as_mut_ptr(),
            ((*mvcomp).bits_cdf[i as usize]).as_ptr(),
            0 as *const i32,
        );
        i += 1;
    }
    if precision as i32 > MV_SUBPEL_NONE as i32 {
        i = 0;
        while i < CLASS0_SIZE {
            av1_cost_tokens_from_cdf(
                (class0_fp_cost[i as usize]).as_mut_ptr(),
                ((*mvcomp).class0_fp_cdf[i as usize]).as_ptr(),
                0 as *const i32,
            );
            i += 1;
        }
        av1_cost_tokens_from_cdf(
            fp_cost.as_mut_ptr(),
            ((*mvcomp).fp_cdf).as_ptr(),
            0 as *const i32,
        );
    }
    if precision as i32 > MV_SUBPEL_LOW_PRECISION as i32 {
        av1_cost_tokens_from_cdf(
            class0_hp_cost.as_mut_ptr(),
            ((*mvcomp).class0_hp_cdf).as_ptr(),
            0 as *const i32,
        );
        av1_cost_tokens_from_cdf(
            hp_cost.as_mut_ptr(),
            ((*mvcomp).hp_cdf).as_ptr(),
            0 as *const i32,
        );
    }
    let mut cost_swap: [i32; 10] = [0; 10];
    let negate_sign: i32 = sign_cost[1] - sign_cost[0];
    i = 1;
    while i < MV_OFFSET_BITS {
        cost_swap[i as usize] = bits_cost[(i - 1) as usize][1];
        if i > CLASS0_BITS {
            cost_swap[i as usize] -= class_cost[(i - CLASS0_BITS) as usize];
        }
        i += 1;
    }
    o = 0;
    while o < MV_FP_SIZE {
        let mut hp: i32 = 0;
        hp = 0;
        while hp < 2 {
            v = 2 * o + hp + 1;
            *mvcost.offset(v as isize) = fp_cost[o as usize] + hp_cost[hp as usize] + sign_cost[0];
            hp += 1;
        }
        o += 1;
    }
    *mvcost.offset(0) = 0;
    i = 0;
    while i < MV_OFFSET_BITS {
        let exponent: i32 = 2 * MV_FP_SIZE << i;
        let mut class: i32 = 0;
        if i >= CLASS0_BITS {
            class = class_cost[(i - CLASS0_BITS + 1) as usize];
        }
        mantissa = 0;
        j = 0;
        while j <= i {
            while mantissa < 2 * MV_FP_SIZE << j {
                let cost: i32 =
                    *mvcost.offset((mantissa + 1) as isize) + class + cost_swap[j as usize];
                v = exponent + mantissa + 1;
                *mvcost.offset(v as isize) = cost;
                *mvcost.offset(-v as isize) = cost + negate_sign;
                mantissa += 1;
            }
            cost_swap[j as usize] += bits_cost[i as usize][0];
            j += 1;
        }
        i += 1;
    }
    let exponent_0: i32 = 2 * MV_FP_SIZE << MV_OFFSET_BITS;
    let class_0: i32 = class_cost[(MV_CLASSES - 1) as usize];
    mantissa = 0;
    j = 0;
    while j < MV_OFFSET_BITS {
        while mantissa < 2 * MV_FP_SIZE << j {
            let cost_0: i32 =
                *mvcost.offset((mantissa + 1) as isize) + class_0 + cost_swap[j as usize];
            v = exponent_0 + mantissa + 1;
            *mvcost.offset(v as isize) = cost_0;
            *mvcost.offset(-v as isize) = cost_0 + negate_sign;
            mantissa += 1;
        }
        j += 1;
    }
    let cost_swap_hi: i32 =
        bits_cost[(MV_OFFSET_BITS - 1) as usize][1] - class_cost[(MV_CLASSES - 2) as usize];
    while mantissa < exponent_0 - 1 {
        let cost_1: i32 = *mvcost.offset((mantissa + 1) as isize) + class_0 + cost_swap_hi;
        v = exponent_0 + mantissa + 1;
        *mvcost.offset(v as isize) = cost_1;
        *mvcost.offset(-v as isize) = cost_1 + negate_sign;
        mantissa += 1;
    }
    i = 0;
    while i < CLASS0_SIZE {
        let top: i32 = i * 2 * MV_FP_SIZE;
        o = 0;
        while o < MV_FP_SIZE {
            let mut hp_0: i32 = 0;
            let cost_2: i32 =
                class0_fp_cost[i as usize][o as usize] + class_cost[0] + class0_cost[i as usize];
            hp_0 = 0;
            while hp_0 < 2 {
                v = top + 2 * o + hp_0 + 1;
                *mvcost.offset(v as isize) = cost_2 + class0_hp_cost[hp_0 as usize] + sign_cost[0];
                *mvcost.offset(-v as isize) = cost_2 + class0_hp_cost[hp_0 as usize] + sign_cost[1];
                hp_0 += 1;
            }
            o += 1;
        }
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_encode_mv")]
pub unsafe extern "C-unwind" fn av1_encode_mv(
    cpi: *mut AV1_COMP,
    w: *mut aom_writer,
    td: *mut ThreadData,
    mv: *const MV,
    ref_0: *const MV,
    mvctx: *mut nmv_context,
    mut usehp: i32,
) {
    let diff: MV = {
        let init = mv {
            row: ((*mv).row as i32 - (*ref_0).row as i32) as i16,
            col: ((*mv).col as i32 - (*ref_0).col as i32) as i16,
        };
        init
    };
    let j: MV_JOINT_TYPE = av1_get_mv_joint(&diff) as MV_JOINT_TYPE;
    if cfg!(debug_assertions) as i32 != 0 && !(j as i32 != MV_JOINT_ZERO as i32) {
        crate::platform::ferrisma_assert_fail(
            b"j != MV_JOINT_ZERO\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encodemv.c\0" as *const u8 as *const core::ffi::c_char,
            257 as u32,
            (::core::mem::transmute::<[u8; 14], [core::ffi::c_char; 14]>(*b"av1_encode_mv\0"))
                .as_ptr(),
        );
    } else {
    };
    if (*cpi).common.features.cur_frame_force_integer_mv {
        usehp = MV_SUBPEL_NONE as i32;
    }
    aom_write_symbol(w, j as i32, ((*mvctx).joints_cdf).as_mut_ptr(), MV_JOINTS);
    if mv_joint_vertical(j) != 0 {
        encode_mv_component(
            w,
            diff.row as i32,
            &raw mut *((*mvctx).comps).as_mut_ptr().offset(0),
            usehp as MvSubpelPrecision,
        );
    }
    if mv_joint_horizontal(j) != 0 {
        encode_mv_component(
            w,
            diff.col as i32,
            &raw mut *((*mvctx).comps).as_mut_ptr().offset(1),
            usehp as MvSubpelPrecision,
        );
    }
    if (*cpi).sf.mv_sf.auto_mv_step_size != 0 {
        let maxv: i32 = (if abs((*mv).row as i32) > abs((*mv).col as i32) {
            abs((*mv).row as i32)
        } else {
            abs((*mv).col as i32)
        }) >> 3;
        (*td).max_mv_magnitude = if maxv > (*td).max_mv_magnitude {
            maxv
        } else {
            (*td).max_mv_magnitude
        };
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_encode_dv")]
pub unsafe extern "C-unwind" fn av1_encode_dv(
    w: *mut aom_writer,
    mv: *const MV,
    ref_0: *const MV,
    mvctx: *mut nmv_context,
) {
    if cfg!(debug_assertions) as i32 != 0 && !((*mv).col as i32 & 7 == 0) {
        crate::platform::ferrisma_assert_fail(
            b"(mv->col & 7) == 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encodemv.c\0" as *const u8 as *const core::ffi::c_char,
            279 as u32,
            (::core::mem::transmute::<[u8; 14], [core::ffi::c_char; 14]>(*b"av1_encode_dv\0"))
                .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !((*mv).row as i32 & 7 == 0) {
        crate::platform::ferrisma_assert_fail(
            b"(mv->row & 7) == 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encodemv.c\0" as *const u8 as *const core::ffi::c_char,
            280 as u32,
            (::core::mem::transmute::<[u8; 14], [core::ffi::c_char; 14]>(*b"av1_encode_dv\0"))
                .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !((*ref_0).col as i32 & 7 == 0) {
        crate::platform::ferrisma_assert_fail(
            b"(ref->col & 7) == 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encodemv.c\0" as *const u8 as *const core::ffi::c_char,
            281 as u32,
            (::core::mem::transmute::<[u8; 14], [core::ffi::c_char; 14]>(*b"av1_encode_dv\0"))
                .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !((*ref_0).row as i32 & 7 == 0) {
        crate::platform::ferrisma_assert_fail(
            b"(ref->row & 7) == 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encodemv.c\0" as *const u8 as *const core::ffi::c_char,
            282 as u32,
            (::core::mem::transmute::<[u8; 14], [core::ffi::c_char; 14]>(*b"av1_encode_dv\0"))
                .as_ptr(),
        );
    } else {
    };
    let diff: MV = {
        let init = mv {
            row: ((*mv).row as i32 - (*ref_0).row as i32) as i16,
            col: ((*mv).col as i32 - (*ref_0).col as i32) as i16,
        };
        init
    };
    let j: MV_JOINT_TYPE = av1_get_mv_joint(&diff) as MV_JOINT_TYPE;
    aom_write_symbol(w, j as i32, ((*mvctx).joints_cdf).as_mut_ptr(), MV_JOINTS);
    if mv_joint_vertical(j) != 0 {
        encode_mv_component(
            w,
            diff.row as i32,
            &raw mut *((*mvctx).comps).as_mut_ptr().offset(0),
            MV_SUBPEL_NONE as i32 as MvSubpelPrecision,
        );
    }
    if mv_joint_horizontal(j) != 0 {
        encode_mv_component(
            w,
            diff.col as i32,
            &raw mut *((*mvctx).comps).as_mut_ptr().offset(1),
            MV_SUBPEL_NONE as i32 as MvSubpelPrecision,
        );
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_build_nmv_cost_table"
)]
pub unsafe extern "C-unwind" fn av1_build_nmv_cost_table(
    mvjoint: *mut i32,
    mvcost: *mut *mut i32,
    ctx: *const nmv_context,
    precision: MvSubpelPrecision,
) {
    av1_cost_tokens_from_cdf(mvjoint, ((*ctx).joints_cdf).as_ptr(), 0 as *const i32);
    av1_build_nmv_component_cost_table(
        *mvcost.offset(0),
        &*((*ctx).comps).as_ptr().offset(0),
        precision,
    );
    av1_build_nmv_component_cost_table(
        *mvcost.offset(1),
        &*((*ctx).comps).as_ptr().offset(1),
        precision,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_get_ref_mv_from_stack"
)]
pub unsafe extern "C-unwind" fn av1_get_ref_mv_from_stack(
    ref_idx: i32,
    ref_frame: *const MV_REFERENCE_FRAME,
    ref_mv_idx: i32,
    mbmi_ext: *const MB_MODE_INFO_EXT,
) -> int_mv {
    let ref_frame_type: i8 = av1_ref_frame_type(ref_frame) as i8;
    let curr_ref_mv_stack: *const CANDIDATE_MV =
        ((*mbmi_ext).ref_mv_stack[ref_frame_type as usize]).as_ptr();
    if *ref_frame.offset(1) as i32 > INTRA_FRAME as i32 {
        if cfg!(debug_assertions) as i32 != 0 && !(ref_idx == 0 || ref_idx == 1) {
            crate::platform::ferrisma_assert_fail(
                b"ref_idx == 0 || ref_idx == 1\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/encodemv.c\0" as *const u8 as *const core::ffi::c_char,
                311 as u32,
                (::core::mem::transmute::<[u8; 26], [core::ffi::c_char; 26]>(
                    *b"av1_get_ref_mv_from_stack\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        return if ref_idx != 0 {
            (*curr_ref_mv_stack.offset(ref_mv_idx as isize)).comp_mv
        } else {
            (*curr_ref_mv_stack.offset(ref_mv_idx as isize)).this_mv
        };
    }
    if cfg!(debug_assertions) as i32 != 0 && !(ref_idx == 0) {
        crate::platform::ferrisma_assert_fail(
            b"ref_idx == 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encodemv.c\0" as *const u8 as *const core::ffi::c_char,
            316 as u32,
            (::core::mem::transmute::<[u8; 26], [core::ffi::c_char; 26]>(
                *b"av1_get_ref_mv_from_stack\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    return if ref_mv_idx < (*mbmi_ext).ref_mv_count[ref_frame_type as usize] as i32 {
        (*curr_ref_mv_stack.offset(ref_mv_idx as isize)).this_mv
    } else {
        (*mbmi_ext).global_mvs[ref_frame_type as usize]
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_get_ref_mv")]
pub unsafe extern "C-unwind" fn av1_get_ref_mv(x: *const MACROBLOCK, ref_idx: i32) -> int_mv {
    let xd: *const MACROBLOCKD = &(*x).e_mbd;
    let mbmi: *const MB_MODE_INFO = *((*xd).mi).offset(0);
    let mut ref_mv_idx: i32 = (*mbmi).ref_mv_idx() as i32;
    if (*mbmi).mode as i32 == NEAR_NEWMV as i32 || (*mbmi).mode as i32 == NEW_NEARMV as i32 {
        if cfg!(debug_assertions) as i32 != 0 && has_second_ref(mbmi) == 0 {
            crate::platform::ferrisma_assert_fail(
                b"has_second_ref(mbmi)\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/encodemv.c\0" as *const u8 as *const core::ffi::c_char,
                327 as u32,
                (::core::mem::transmute::<[u8; 15], [core::ffi::c_char; 15]>(*b"av1_get_ref_mv\0"))
                    .as_ptr(),
            );
        } else {
        };
        ref_mv_idx += 1;
    }
    return av1_get_ref_mv_from_stack(
        ref_idx,
        ((*mbmi).ref_frame).as_ptr(),
        ref_mv_idx,
        &(*x).mbmi_ext,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_find_best_ref_mvs_from_stack"
)]
pub unsafe extern "C-unwind" fn av1_find_best_ref_mvs_from_stack(
    allow_hp: i32,
    mbmi_ext: *const MB_MODE_INFO_EXT,
    ref_frame: MV_REFERENCE_FRAME,
    nearest_mv: *mut int_mv,
    near_mv: *mut int_mv,
    is_integer: i32,
) {
    let ref_idx: i32 = 0;
    let mut ref_frames: [MV_REFERENCE_FRAME; 2] =
        [ref_frame, NONE_FRAME as i32 as MV_REFERENCE_FRAME];
    *nearest_mv = av1_get_ref_mv_from_stack(ref_idx, ref_frames.as_mut_ptr(), 0, mbmi_ext);
    lower_mv_precision(&raw mut (*nearest_mv).as_mv, allow_hp, is_integer);
    *near_mv = av1_get_ref_mv_from_stack(ref_idx, ref_frames.as_mut_ptr(), 1, mbmi_ext);
    lower_mv_precision(&raw mut (*near_mv).as_mv, allow_hp, is_integer);
}
