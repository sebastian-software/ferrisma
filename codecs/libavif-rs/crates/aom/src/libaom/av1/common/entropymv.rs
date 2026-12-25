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

// Ported from upstream/aom/av1/common/entropymv.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::types::*;

static default_nmv_context: nmv_context = {
    let init = nmv_context {
        joints_cdf: [
            (CDF_PROB_TOP - 4096) as aom_cdf_prob,
            (CDF_PROB_TOP - 11264) as aom_cdf_prob,
            (CDF_PROB_TOP - 19328) as aom_cdf_prob,
            (CDF_PROB_TOP - (1 << 15)) as aom_cdf_prob,
            0 as aom_cdf_prob,
        ],
        comps: [
            {
                let init = nmv_component {
                    classes_cdf: [
                        (CDF_PROB_TOP - 28672) as aom_cdf_prob,
                        (CDF_PROB_TOP - 30976) as aom_cdf_prob,
                        (CDF_PROB_TOP - 31858) as aom_cdf_prob,
                        (CDF_PROB_TOP - 32320) as aom_cdf_prob,
                        (CDF_PROB_TOP - 32551) as aom_cdf_prob,
                        (CDF_PROB_TOP - 32656) as aom_cdf_prob,
                        (CDF_PROB_TOP - 32740) as aom_cdf_prob,
                        (CDF_PROB_TOP - 32757) as aom_cdf_prob,
                        (CDF_PROB_TOP - 32762) as aom_cdf_prob,
                        (CDF_PROB_TOP - 32767) as aom_cdf_prob,
                        (CDF_PROB_TOP - (1 << 15)) as aom_cdf_prob,
                        0 as aom_cdf_prob,
                    ],
                    class0_fp_cdf: [
                        [
                            (CDF_PROB_TOP - 16384) as aom_cdf_prob,
                            (CDF_PROB_TOP - 24576) as aom_cdf_prob,
                            (CDF_PROB_TOP - 26624) as aom_cdf_prob,
                            (CDF_PROB_TOP - (1 << 15)) as aom_cdf_prob,
                            0 as aom_cdf_prob,
                        ],
                        [
                            (CDF_PROB_TOP - 12288) as aom_cdf_prob,
                            (CDF_PROB_TOP - 21248) as aom_cdf_prob,
                            (CDF_PROB_TOP - 24128) as aom_cdf_prob,
                            (CDF_PROB_TOP - (1 << 15)) as aom_cdf_prob,
                            0 as aom_cdf_prob,
                        ],
                    ],
                    fp_cdf: [
                        (CDF_PROB_TOP - 8192) as aom_cdf_prob,
                        (CDF_PROB_TOP - 17408) as aom_cdf_prob,
                        (CDF_PROB_TOP - 21248) as aom_cdf_prob,
                        (CDF_PROB_TOP - (1 << 15)) as aom_cdf_prob,
                        0 as aom_cdf_prob,
                    ],
                    sign_cdf: [
                        (CDF_PROB_TOP - 128 * 128) as aom_cdf_prob,
                        (CDF_PROB_TOP - (1 << 15)) as aom_cdf_prob,
                        0 as aom_cdf_prob,
                    ],
                    class0_hp_cdf: [
                        (CDF_PROB_TOP - 160 * 128) as aom_cdf_prob,
                        (CDF_PROB_TOP - (1 << 15)) as aom_cdf_prob,
                        0 as aom_cdf_prob,
                    ],
                    hp_cdf: [
                        (CDF_PROB_TOP - 128 * 128) as aom_cdf_prob,
                        (CDF_PROB_TOP - (1 << 15)) as aom_cdf_prob,
                        0 as aom_cdf_prob,
                    ],
                    class0_cdf: [
                        (CDF_PROB_TOP - 216 * 128) as aom_cdf_prob,
                        (CDF_PROB_TOP - (1 << 15)) as aom_cdf_prob,
                        0 as aom_cdf_prob,
                    ],
                    bits_cdf: [
                        [
                            (CDF_PROB_TOP - 128 * 136) as aom_cdf_prob,
                            (CDF_PROB_TOP - (1 << 15)) as aom_cdf_prob,
                            0 as aom_cdf_prob,
                        ],
                        [
                            (CDF_PROB_TOP - 128 * 140) as aom_cdf_prob,
                            (CDF_PROB_TOP - (1 << 15)) as aom_cdf_prob,
                            0 as aom_cdf_prob,
                        ],
                        [
                            (CDF_PROB_TOP - 128 * 148) as aom_cdf_prob,
                            (CDF_PROB_TOP - (1 << 15)) as aom_cdf_prob,
                            0 as aom_cdf_prob,
                        ],
                        [
                            (CDF_PROB_TOP - 128 * 160) as aom_cdf_prob,
                            (CDF_PROB_TOP - (1 << 15)) as aom_cdf_prob,
                            0 as aom_cdf_prob,
                        ],
                        [
                            (CDF_PROB_TOP - 128 * 176) as aom_cdf_prob,
                            (CDF_PROB_TOP - (1 << 15)) as aom_cdf_prob,
                            0 as aom_cdf_prob,
                        ],
                        [
                            (CDF_PROB_TOP - 128 * 192) as aom_cdf_prob,
                            (CDF_PROB_TOP - (1 << 15)) as aom_cdf_prob,
                            0 as aom_cdf_prob,
                        ],
                        [
                            (CDF_PROB_TOP - 128 * 224) as aom_cdf_prob,
                            (CDF_PROB_TOP - (1 << 15)) as aom_cdf_prob,
                            0 as aom_cdf_prob,
                        ],
                        [
                            (CDF_PROB_TOP - 128 * 234) as aom_cdf_prob,
                            (CDF_PROB_TOP - (1 << 15)) as aom_cdf_prob,
                            0 as aom_cdf_prob,
                        ],
                        [
                            (CDF_PROB_TOP - 128 * 234) as aom_cdf_prob,
                            (CDF_PROB_TOP - (1 << 15)) as aom_cdf_prob,
                            0 as aom_cdf_prob,
                        ],
                        [
                            (CDF_PROB_TOP - 128 * 240) as aom_cdf_prob,
                            (CDF_PROB_TOP - (1 << 15)) as aom_cdf_prob,
                            0 as aom_cdf_prob,
                        ],
                    ],
                };
                init
            },
            {
                let init = nmv_component {
                    classes_cdf: [
                        (CDF_PROB_TOP - 28672) as aom_cdf_prob,
                        (CDF_PROB_TOP - 30976) as aom_cdf_prob,
                        (CDF_PROB_TOP - 31858) as aom_cdf_prob,
                        (CDF_PROB_TOP - 32320) as aom_cdf_prob,
                        (CDF_PROB_TOP - 32551) as aom_cdf_prob,
                        (CDF_PROB_TOP - 32656) as aom_cdf_prob,
                        (CDF_PROB_TOP - 32740) as aom_cdf_prob,
                        (CDF_PROB_TOP - 32757) as aom_cdf_prob,
                        (CDF_PROB_TOP - 32762) as aom_cdf_prob,
                        (CDF_PROB_TOP - 32767) as aom_cdf_prob,
                        (CDF_PROB_TOP - (1 << 15)) as aom_cdf_prob,
                        0 as aom_cdf_prob,
                    ],
                    class0_fp_cdf: [
                        [
                            (CDF_PROB_TOP - 16384) as aom_cdf_prob,
                            (CDF_PROB_TOP - 24576) as aom_cdf_prob,
                            (CDF_PROB_TOP - 26624) as aom_cdf_prob,
                            (CDF_PROB_TOP - (1 << 15)) as aom_cdf_prob,
                            0 as aom_cdf_prob,
                        ],
                        [
                            (CDF_PROB_TOP - 12288) as aom_cdf_prob,
                            (CDF_PROB_TOP - 21248) as aom_cdf_prob,
                            (CDF_PROB_TOP - 24128) as aom_cdf_prob,
                            (CDF_PROB_TOP - (1 << 15)) as aom_cdf_prob,
                            0 as aom_cdf_prob,
                        ],
                    ],
                    fp_cdf: [
                        (CDF_PROB_TOP - 8192) as aom_cdf_prob,
                        (CDF_PROB_TOP - 17408) as aom_cdf_prob,
                        (CDF_PROB_TOP - 21248) as aom_cdf_prob,
                        (CDF_PROB_TOP - (1 << 15)) as aom_cdf_prob,
                        0 as aom_cdf_prob,
                    ],
                    sign_cdf: [
                        (CDF_PROB_TOP - 128 * 128) as aom_cdf_prob,
                        (CDF_PROB_TOP - (1 << 15)) as aom_cdf_prob,
                        0 as aom_cdf_prob,
                    ],
                    class0_hp_cdf: [
                        (CDF_PROB_TOP - 160 * 128) as aom_cdf_prob,
                        (CDF_PROB_TOP - (1 << 15)) as aom_cdf_prob,
                        0 as aom_cdf_prob,
                    ],
                    hp_cdf: [
                        (CDF_PROB_TOP - 128 * 128) as aom_cdf_prob,
                        (CDF_PROB_TOP - (1 << 15)) as aom_cdf_prob,
                        0 as aom_cdf_prob,
                    ],
                    class0_cdf: [
                        (CDF_PROB_TOP - 216 * 128) as aom_cdf_prob,
                        (CDF_PROB_TOP - (1 << 15)) as aom_cdf_prob,
                        0 as aom_cdf_prob,
                    ],
                    bits_cdf: [
                        [
                            (CDF_PROB_TOP - 128 * 136) as aom_cdf_prob,
                            (CDF_PROB_TOP - (1 << 15)) as aom_cdf_prob,
                            0 as aom_cdf_prob,
                        ],
                        [
                            (CDF_PROB_TOP - 128 * 140) as aom_cdf_prob,
                            (CDF_PROB_TOP - (1 << 15)) as aom_cdf_prob,
                            0 as aom_cdf_prob,
                        ],
                        [
                            (CDF_PROB_TOP - 128 * 148) as aom_cdf_prob,
                            (CDF_PROB_TOP - (1 << 15)) as aom_cdf_prob,
                            0 as aom_cdf_prob,
                        ],
                        [
                            (CDF_PROB_TOP - 128 * 160) as aom_cdf_prob,
                            (CDF_PROB_TOP - (1 << 15)) as aom_cdf_prob,
                            0 as aom_cdf_prob,
                        ],
                        [
                            (CDF_PROB_TOP - 128 * 176) as aom_cdf_prob,
                            (CDF_PROB_TOP - (1 << 15)) as aom_cdf_prob,
                            0 as aom_cdf_prob,
                        ],
                        [
                            (CDF_PROB_TOP - 128 * 192) as aom_cdf_prob,
                            (CDF_PROB_TOP - (1 << 15)) as aom_cdf_prob,
                            0 as aom_cdf_prob,
                        ],
                        [
                            (CDF_PROB_TOP - 128 * 224) as aom_cdf_prob,
                            (CDF_PROB_TOP - (1 << 15)) as aom_cdf_prob,
                            0 as aom_cdf_prob,
                        ],
                        [
                            (CDF_PROB_TOP - 128 * 234) as aom_cdf_prob,
                            (CDF_PROB_TOP - (1 << 15)) as aom_cdf_prob,
                            0 as aom_cdf_prob,
                        ],
                        [
                            (CDF_PROB_TOP - 128 * 234) as aom_cdf_prob,
                            (CDF_PROB_TOP - (1 << 15)) as aom_cdf_prob,
                            0 as aom_cdf_prob,
                        ],
                        [
                            (CDF_PROB_TOP - 128 * 240) as aom_cdf_prob,
                            (CDF_PROB_TOP - (1 << 15)) as aom_cdf_prob,
                            0 as aom_cdf_prob,
                        ],
                    ],
                };
                init
            },
        ],
    };
    init
};
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_init_mv_probs")]
pub unsafe extern "C-unwind" fn av1_init_mv_probs(cm: *mut AV1_COMMON) {
    (*(*cm).fc).nmvc = default_nmv_context;
    (*(*cm).fc).ndvc = default_nmv_context;
}

#[inline]
pub(crate) extern "C-unwind" fn mv_joint_horizontal(type_0: MV_JOINT_TYPE) -> i32 {
    return (type_0 as i32 == MV_JOINT_HNZVZ as i32 || type_0 as i32 == MV_JOINT_HNZVNZ as i32)
        as i32;
}

#[inline]
pub(crate) extern "C-unwind" fn mv_joint_vertical(type_0: MV_JOINT_TYPE) -> i32 {
    return (type_0 as i32 == MV_JOINT_HZVNZ as i32 || type_0 as i32 == MV_JOINT_HNZVNZ as i32)
        as i32;
}
