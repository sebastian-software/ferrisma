/*
 * Copyright (c) 2022, Alliance for Open Media. All rights reserved.
 *
 * This source code is subject to the terms of the BSD 2 Clause License and
 * the Alliance for Open Media Patent License 1.0. If the BSD 2 Clause License
 * was not distributed with this source code in the LICENSE file, you can
 * obtain it at www.aomedia.org/license/software. If the Alliance for Open
 * Media Patent License 1.0 was not distributed with this source code in the
 * PATENTS file, you can obtain it at www.aomedia.org/license/patent.
 */

// Ported from upstream/aom/av1/encoder/rdopt_utils.h: the tables that more than one module uses.

use crate::av1::encoder::types::*;
use crate::types::*;

pub(crate) static av1_mode_defs: [MODE_DEFINITION; 169] = [
    {
        let init = MODE_DEFINITION {
            mode: NEARESTMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                NONE_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEARESTMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
                NONE_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEARESTMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
                NONE_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEARESTMV as i32 as PREDICTION_MODE,
            ref_frame: [
                BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
                NONE_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEARESTMV as i32 as PREDICTION_MODE,
            ref_frame: [
                ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
                NONE_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEARESTMV as i32 as PREDICTION_MODE,
            ref_frame: [
                ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
                NONE_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEARESTMV as i32 as PREDICTION_MODE,
            ref_frame: [
                GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
                NONE_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                NONE_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
                NONE_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
                NONE_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
                NONE_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
                NONE_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
                NONE_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
                NONE_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEARMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                NONE_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEARMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
                NONE_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEARMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
                NONE_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEARMV as i32 as PREDICTION_MODE,
            ref_frame: [
                BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
                NONE_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEARMV as i32 as PREDICTION_MODE,
            ref_frame: [
                ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
                NONE_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEARMV as i32 as PREDICTION_MODE,
            ref_frame: [
                ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
                NONE_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEARMV as i32 as PREDICTION_MODE,
            ref_frame: [
                GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
                NONE_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: GLOBALMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                NONE_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: GLOBALMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
                NONE_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: GLOBALMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
                NONE_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: GLOBALMV as i32 as PREDICTION_MODE,
            ref_frame: [
                BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
                NONE_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: GLOBALMV as i32 as PREDICTION_MODE,
            ref_frame: [
                ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
                NONE_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: GLOBALMV as i32 as PREDICTION_MODE,
            ref_frame: [
                ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
                NONE_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: GLOBALMV as i32 as PREDICTION_MODE,
            ref_frame: [
                GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
                NONE_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAREST_NEARESTMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAREST_NEARESTMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAREST_NEARESTMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAREST_NEARESTMV as i32 as PREDICTION_MODE,
            ref_frame: [
                GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAREST_NEARESTMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAREST_NEARESTMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
                BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAREST_NEARESTMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
                BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAREST_NEARESTMV as i32 as PREDICTION_MODE,
            ref_frame: [
                GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
                BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAREST_NEARESTMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAREST_NEARESTMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAREST_NEARESTMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAREST_NEARESTMV as i32 as PREDICTION_MODE,
            ref_frame: [
                GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAREST_NEARESTMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAREST_NEARESTMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAREST_NEARESTMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAREST_NEARESTMV as i32 as PREDICTION_MODE,
            ref_frame: [
                BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAR_NEARMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEARESTMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAREST_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEARMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAR_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: GLOBAL_GLOBALMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAR_NEARMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEARESTMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAREST_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEARMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAR_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: GLOBAL_GLOBALMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAR_NEARMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEARESTMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAREST_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEARMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAR_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: GLOBAL_GLOBALMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAR_NEARMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEARESTMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAREST_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEARMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAR_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: GLOBAL_GLOBALMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAR_NEARMV as i32 as PREDICTION_MODE,
            ref_frame: [
                GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEARESTMV as i32 as PREDICTION_MODE,
            ref_frame: [
                GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAREST_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEARMV as i32 as PREDICTION_MODE,
            ref_frame: [
                GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAR_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: GLOBAL_GLOBALMV as i32 as PREDICTION_MODE,
            ref_frame: [
                GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAR_NEARMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
                BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
                BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEARESTMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
                BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAREST_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
                BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEARMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
                BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAR_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
                BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: GLOBAL_GLOBALMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
                BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAR_NEARMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
                BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
                BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEARESTMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
                BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAREST_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
                BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEARMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
                BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAR_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
                BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: GLOBAL_GLOBALMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
                BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAR_NEARMV as i32 as PREDICTION_MODE,
            ref_frame: [
                GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
                BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
                BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEARESTMV as i32 as PREDICTION_MODE,
            ref_frame: [
                GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
                BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAREST_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
                BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEARMV as i32 as PREDICTION_MODE,
            ref_frame: [
                GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
                BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAR_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
                BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: GLOBAL_GLOBALMV as i32 as PREDICTION_MODE,
            ref_frame: [
                GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
                BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAR_NEARMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEARESTMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAREST_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEARMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAR_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: GLOBAL_GLOBALMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAR_NEARMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEARESTMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAREST_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEARMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAR_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: GLOBAL_GLOBALMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAR_NEARMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEARESTMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAREST_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEARMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAR_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: GLOBAL_GLOBALMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAR_NEARMV as i32 as PREDICTION_MODE,
            ref_frame: [
                GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEARESTMV as i32 as PREDICTION_MODE,
            ref_frame: [
                GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAREST_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEARMV as i32 as PREDICTION_MODE,
            ref_frame: [
                GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAR_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: GLOBAL_GLOBALMV as i32 as PREDICTION_MODE,
            ref_frame: [
                GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAR_NEARMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEARESTMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAREST_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEARMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAR_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: GLOBAL_GLOBALMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAR_NEARMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEARESTMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAREST_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEARMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAR_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: GLOBAL_GLOBALMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAR_NEARMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEARESTMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAREST_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEARMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAR_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: GLOBAL_GLOBALMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAR_NEARMV as i32 as PREDICTION_MODE,
            ref_frame: [
                BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEARESTMV as i32 as PREDICTION_MODE,
            ref_frame: [
                BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAREST_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEARMV as i32 as PREDICTION_MODE,
            ref_frame: [
                BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAR_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: GLOBAL_GLOBALMV as i32 as PREDICTION_MODE,
            ref_frame: [
                BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: DC_PRED as i32 as PREDICTION_MODE,
            ref_frame: [
                INTRA_FRAME as i32 as MV_REFERENCE_FRAME,
                NONE_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: PAETH_PRED as i32 as PREDICTION_MODE,
            ref_frame: [
                INTRA_FRAME as i32 as MV_REFERENCE_FRAME,
                NONE_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: SMOOTH_PRED as i32 as PREDICTION_MODE,
            ref_frame: [
                INTRA_FRAME as i32 as MV_REFERENCE_FRAME,
                NONE_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: SMOOTH_V_PRED as i32 as PREDICTION_MODE,
            ref_frame: [
                INTRA_FRAME as i32 as MV_REFERENCE_FRAME,
                NONE_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: SMOOTH_H_PRED as i32 as PREDICTION_MODE,
            ref_frame: [
                INTRA_FRAME as i32 as MV_REFERENCE_FRAME,
                NONE_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: H_PRED as i32 as PREDICTION_MODE,
            ref_frame: [
                INTRA_FRAME as i32 as MV_REFERENCE_FRAME,
                NONE_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: V_PRED as i32 as PREDICTION_MODE,
            ref_frame: [
                INTRA_FRAME as i32 as MV_REFERENCE_FRAME,
                NONE_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: D135_PRED as i32 as PREDICTION_MODE,
            ref_frame: [
                INTRA_FRAME as i32 as MV_REFERENCE_FRAME,
                NONE_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: D203_PRED as i32 as PREDICTION_MODE,
            ref_frame: [
                INTRA_FRAME as i32 as MV_REFERENCE_FRAME,
                NONE_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: D157_PRED as i32 as PREDICTION_MODE,
            ref_frame: [
                INTRA_FRAME as i32 as MV_REFERENCE_FRAME,
                NONE_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: D67_PRED as i32 as PREDICTION_MODE,
            ref_frame: [
                INTRA_FRAME as i32 as MV_REFERENCE_FRAME,
                NONE_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: D113_PRED as i32 as PREDICTION_MODE,
            ref_frame: [
                INTRA_FRAME as i32 as MV_REFERENCE_FRAME,
                NONE_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: D45_PRED as i32 as PREDICTION_MODE,
            ref_frame: [
                INTRA_FRAME as i32 as MV_REFERENCE_FRAME,
                NONE_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
];

pub(crate) static winner_mode_count_allowed: [i32; 3] = [1, 2, 3];
