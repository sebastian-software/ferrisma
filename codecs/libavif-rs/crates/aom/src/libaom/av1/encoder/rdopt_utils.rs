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

// Ported from upstream/aom/av1/encoder/rdopt_utils.h: the functions and tables that more than one module uses.

use core::mem::MaybeUninit;

use crate::aom_dsp::aom_dsp_common::clamp;
use crate::av1::common::av1_common_int::frame_is_intra_only;
use crate::av1::common::blockd::{
    av1_get_block_dimensions, have_newmv_in_inter_mode, is_inter_mode, mbmi_has_second_ref,
    mbmi_is_inter,
};
use crate::av1::common::cfl::is_cfl_allowed;
use crate::av1::common::common_data::{block_size_high, block_size_wide, num_pels_log2_lookup};
use crate::av1::common::pred_common::av1_get_skip_txfm_context;
use crate::av1::encoder::rd::{get_rd_opt_coeff_thresh, reset_mb_rd_record};
use crate::av1::encoder::types::*;
use crate::platform::c_assert;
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

#[forbid(unsafe_code)]
pub(crate) mod core_impl {
    use super::*;

    #[inline]
    pub(crate) fn copy_uninit_slice<T: Copy>(dst: &mut [MaybeUninit<T>], src: &[MaybeUninit<T>]) {
        dst.copy_from_slice(src);
    }

    #[inline]
    pub(crate) fn bsize_to_num_blk(bsize: BLOCK_SIZE) -> i32 {
        1 << (num_pels_log2_lookup[bsize as usize] as i32 - 2 * MI_SIZE_LOG2)
    }

    #[inline]
    pub(crate) fn is_mode_intra(mode: PREDICTION_MODE) -> i32 {
        i32::from((mode as i32) < INTRA_MODE_END as i32)
    }

    #[inline]
    pub(crate) fn get_rd_thresh_from_best_rd(
        ref_best_rd: i64,
        mul_factor: i32,
        div_factor: i32,
    ) -> i64 {
        let mut rd_thresh = ref_best_rd;
        if div_factor != 0 {
            rd_thresh = if ref_best_rd < i64::from(div_factor) * (i64::MAX / i64::from(mul_factor))
            {
                (ref_best_rd / i64::from(div_factor)) * i64::from(mul_factor)
            } else {
                i64::MAX
            };
        }
        rd_thresh
    }

    #[inline]
    pub(crate) fn bypass_winner_mode_processing(
        qindex: i32,
        source_variance: u32,
        prune_winner_mode_eval_level: i32,
        perform_coeff_opt: i32,
        use_txfm_skip: i32,
        actual_txfm_skip: i32,
        best_mode: PREDICTION_MODE,
    ) -> i32 {
        if prune_winner_mode_eval_level == 1 {
            let src_var_thresh = (64 - 48 * qindex / (MAXQ + 1)) as u32;
            if source_variance < src_var_thresh {
                return 1;
            }
        } else if prune_winner_mode_eval_level == 2 {
            if have_newmv_in_inter_mode(best_mode) == 0 && actual_txfm_skip != 0 {
                return 1;
            }
        } else if prune_winner_mode_eval_level == 3 {
            let is_txfm_skip = if qindex > 127 {
                actual_txfm_skip
            } else {
                i32::from(actual_txfm_skip != 0 || use_txfm_skip != 0)
            };
            if have_newmv_in_inter_mode(best_mode) == 0 && is_txfm_skip != 0 {
                return 1;
            }
        } else if prune_winner_mode_eval_level >= 4 {
            if perform_coeff_opt >= 5 && qindex <= 70 {
                return 0;
            }
            if use_txfm_skip != 0 || actual_txfm_skip != 0 {
                return 1;
            }
        }
        0
    }

    #[inline]
    pub(crate) fn check_txfm_eval(
        qindex: i32,
        source_variance: u32,
        bsize: BLOCK_SIZE,
        best_skip_rd: i64,
        skip_rd: i64,
        level: i32,
        is_luma_only: i32,
    ) -> i32 {
        const SCALE: [i32; 6] = [i32::MAX, 4, 3, 2, 2, 1];
        const LEVEL_TO_QINDEX_MAP: [i32; 6] = [0, 0, 0, 80, 100, 140];
        const LUMA_MUL: [i32; 6] = [i32::MAX, 32, 29, 17, 17, 17];

        c_assert!(
            level <= 5,
            c"level <= MAX_TX_RD_GATE_LEVEL",
            c"upstream/aom/av1/encoder/rdopt_utils.h",
            420,
            c"check_txfm_eval"
        );
        let qslope = 2 * i32::from(is_luma_only == 0);
        let mut aggr_factor = 4;
        let pred_qindex_thresh = LEVEL_TO_QINDEX_MAP[level as usize];
        if is_luma_only == 0 && level <= 2 {
            let q_term = ((255 - qindex) * qslope + ((1 << 8) >> 1)) >> 8;
            aggr_factor = 4 * q_term.max(1);
        }
        if best_skip_rd
            > (source_variance << (num_pels_log2_lookup[bsize as usize] as i32 + RDDIV_BITS)) as i64
            && qindex >= pred_qindex_thresh
        {
            aggr_factor *= SCALE[level as usize];
        } else if level <= 1 && is_luma_only == 0 {
            aggr_factor = (aggr_factor >> 2) * 6;
        }
        let mul_factor = if is_luma_only != 0 {
            LUMA_MUL[level as usize]
        } else {
            16
        };
        let rd_thresh = if best_skip_rd == i64::MAX {
            best_skip_rd
        } else {
            (best_skip_rd * i64::from(aggr_factor) * i64::from(mul_factor)) >> 6
        };
        i32::from(skip_rd <= rd_thresh)
    }

    #[inline]
    pub(crate) fn get_global_mv_mode_bias(
        bias_gm_mode_rd_scale_pct: f32,
        cur_frame_force_integer_mv: bool,
        mode: PREDICTION_MODE,
        first_is_gm: bool,
        second_is_gm: bool,
    ) -> f32 {
        if bias_gm_mode_rd_scale_pct <= 0.0f32 {
            return 0.0f32;
        }
        if cur_frame_force_integer_mv {
            return 0.0f32;
        }
        c_assert!(
            mode as i32 == GLOBALMV as i32 || mode as i32 == GLOBAL_GLOBALMV as i32,
            c"mbmi->mode == GLOBALMV || mbmi->mode == GLOBAL_GLOBALMV",
            c"upstream/aom/av1/encoder/rdopt_utils.h",
            719,
            c"get_global_mv_mode_bias"
        );
        if first_is_gm || second_is_gm {
            return bias_gm_mode_rd_scale_pct / 100.0f32;
        }
        0.0f32
    }

    #[inline]
    pub(crate) fn get_txfm_rd_gate_level(
        is_masked_compound_enabled: i32,
        txfm_rd_gate_level: &[i32; 3],
        bsize: BLOCK_SIZE,
        tx_search_case: TX_SEARCH_CASE,
        eval_motion_mode: i32,
    ) -> i32 {
        c_assert!(
            (tx_search_case as i32) < TX_SEARCH_CASES as i32,
            c"tx_search_case < TX_SEARCH_CASES",
            c"upstream/aom/av1/encoder/rdopt_utils.h",
            891,
            c"get_txfm_rd_gate_level"
        );
        if tx_search_case as i32 == TX_SEARCH_MOTION_MODE as i32
            && eval_motion_mode == 0
            && num_pels_log2_lookup[bsize as usize] as i32 > 8
        {
            txfm_rd_gate_level[TX_SEARCH_MOTION_MODE as usize]
        } else if tx_search_case as i32 == TX_SEARCH_COMP_TYPE_MODE as i32
            && is_masked_compound_enabled != 0
        {
            txfm_rd_gate_level[TX_SEARCH_COMP_TYPE_MODE as usize]
        } else {
            txfm_rd_gate_level[TX_SEARCH_DEFAULT as usize]
        }
    }

    #[inline]
    pub(crate) fn get_visible_dimensions(
        pix_to_bottom_edge: i32,
        pix_to_right_edge: i32,
        subsampling_x: i32,
        subsampling_y: i32,
        plane_bsize: BLOCK_SIZE,
        blk_col: i32,
        blk_row: i32,
        cols: i32,
        rows: i32,
        clip_dims: bool,
    ) -> (i32, i32, i32) {
        if (pix_to_bottom_edge >= 0 && pix_to_right_edge >= 0) || !clip_dims {
            return (cols, rows, 0);
        }
        let valid_rows = if pix_to_bottom_edge >= 0 {
            rows
        } else {
            let block_height = block_size_high[plane_bsize as usize] as i32;
            let block_rows = -((-pix_to_bottom_edge + ((1 << subsampling_y) >> 1))
                >> subsampling_y)
                + block_height;
            clamp(block_rows - (blk_row << MI_SIZE_LOG2), 0, rows)
        };
        let valid_cols = if pix_to_right_edge >= 0 {
            cols
        } else {
            let block_width = block_size_wide[plane_bsize as usize] as i32;
            let block_cols = -((-pix_to_right_edge + ((1 << subsampling_x) >> 1)) >> subsampling_x)
                + block_width;
            clamp(block_cols - (blk_col << MI_SIZE_LOG2), 0, cols)
        };
        let clipped = i32::from(valid_cols < cols || valid_rows < rows);
        (valid_cols, valid_rows, clipped)
    }

    #[inline]
    pub(crate) fn increase_motion_mode_rate(
        motion_mode: MOTION_MODE,
        mode: PREDICTION_MODE,
        bias_warp_mode_rd_scale_pct: f32,
        bias_obmc_mode_rd_scale_pct: f32,
        mut eval_gm_bias: impl FnMut() -> f32,
        rate: i32,
    ) -> i32 {
        let rd_bias_scale = if motion_mode as i32 == WARPED_CAUSAL as i32 {
            f64::from(bias_warp_mode_rd_scale_pct) / 100.0f64
        } else if motion_mode as i32 == OBMC_CAUSAL as i32 {
            f64::from(bias_obmc_mode_rd_scale_pct) / 100.0f64
        } else if mode as i32 == GLOBALMV as i32 || mode as i32 == GLOBAL_GLOBALMV as i32 {
            f64::from(eval_gm_bias())
        } else {
            0.0f64
        };
        if rd_bias_scale <= 0.0f64 {
            return rate;
        }
        rate + (rd_bias_scale * rate as f64 + 0.5f64) as i32
    }

    pub(crate) struct WinnerModeEnabledInput {
        pub qindex: i32,
        pub source_variance: u32,
        pub prune_winner_mode_eval_level: i32,
        pub perform_coeff_opt: i32,
        pub use_txfm_skip: i32,
        pub actual_txfm_skip: i32,
        pub best_mode: PREDICTION_MODE,
        pub is_inter_blk: bool,
        pub fast_inter_tx_type_prob_thresh: i32,
        pub use_inter_dct_only: bool,
        pub fast_intra_tx_type_search: i32,
        pub use_intra_default_tx_only: bool,
        pub use_intra_dct_only: bool,
        pub enable_winner_mode_for_coeff_opt: i32,
        pub seg_opt_type: TRELLIS_OPT_TYPE,
        pub enable_winner_mode_for_tx_size_srch: i32,
    }

    #[inline]
    pub(crate) fn is_winner_mode_processing_enabled(input: &WinnerModeEnabledInput) -> i32 {
        if bypass_winner_mode_processing(
            input.qindex,
            input.source_variance,
            input.prune_winner_mode_eval_level,
            input.perform_coeff_opt,
            input.use_txfm_skip,
            input.actual_txfm_skip,
            input.best_mode,
        ) != 0
        {
            return 0;
        }
        if input.is_inter_blk {
            if is_inter_mode(input.best_mode) != 0
                && input.fast_inter_tx_type_prob_thresh != i32::MAX
                && !input.use_inter_dct_only
            {
                return 1;
            }
        } else if input.fast_intra_tx_type_search != 0
            && !input.use_intra_default_tx_only
            && !input.use_intra_dct_only
        {
            return 1;
        }
        if input.enable_winner_mode_for_coeff_opt != 0
            && input.seg_opt_type as i32 != NO_TRELLIS_OPT as i32
            && input.seg_opt_type as i32 != FINAL_PASS_TRELLIS_OPT as i32
        {
            return 1;
        }
        if input.enable_winner_mode_for_tx_size_srch != 0 {
            return 1;
        }
        0
    }

    #[inline]
    pub(crate) fn select_tx_mode(
        coded_lossless: bool,
        tx_size_search_method: TX_SIZE_SEARCH_METHOD,
    ) -> TX_MODE {
        if coded_lossless {
            return ONLY_4X4 as TX_MODE;
        }
        if tx_size_search_method as i32 == USE_LARGESTALL as i32 {
            TX_MODE_LARGEST as TX_MODE
        } else {
            c_assert!(
                tx_size_search_method as i32 == USE_FULL_RD as i32
                    || tx_size_search_method as i32 == USE_FAST_RD as i32,
                c"tx_size_search_method == USE_FULL_RD || tx_size_search_method == USE_FAST_RD",
                c"upstream/aom/av1/encoder/rdopt_utils.h",
                458,
                c"select_tx_mode"
            );
            TX_MODE_SELECT as TX_MODE
        }
    }

    #[inline]
    pub(crate) fn compute_tx_domain_dist_params(
        use_qm_dist_metric: i32,
        use_transform_domain_distortion: &[u32; 3],
        tx_domain_dist_threshold: &[u32; 3],
        enable_winner_mode_for_tx_domain_dist: i32,
        is_winner_mode: i32,
    ) -> (u32, u32) {
        if use_qm_dist_metric != 0 {
            return (1, 0);
        }
        let idx = if enable_winner_mode_for_tx_domain_dist == 0 {
            DEFAULT_EVAL as usize
        } else if is_winner_mode != 0 {
            WINNER_MODE_EVAL as usize
        } else {
            MODE_EVAL as usize
        };
        (
            use_transform_domain_distortion[idx],
            tx_domain_dist_threshold[idx],
        )
    }

    #[inline]
    pub(crate) fn compute_tx_size_search_method(
        coded_lossless: bool,
        tx_size_search_methods: &[TX_SIZE_SEARCH_METHOD; 3],
        enable_winner_mode_for_tx_size_srch: i32,
        is_winner_mode: i32,
    ) -> (TX_SIZE_SEARCH_METHOD, TX_MODE) {
        let method = if enable_winner_mode_for_tx_size_srch != 0 {
            if is_winner_mode != 0 {
                tx_size_search_methods[WINNER_MODE_EVAL as usize]
            } else {
                tx_size_search_methods[MODE_EVAL as usize]
            }
        } else {
            tx_size_search_methods[DEFAULT_EVAL as usize]
        };
        let tx_mode = select_tx_mode(coded_lossless, method);
        (method, tx_mode)
    }

    #[inline]
    pub(crate) fn compute_tx_type_prune(
        base_prune_2d_txfm_mode: i32,
        winner_mode_tx_type_pruning: i32,
        is_winner_mode: i32,
    ) -> i32 {
        if winner_mode_tx_type_pruning == 0 {
            return base_prune_2d_txfm_mode;
        }
        const PRUNE_MODE: [[i32; 2]; 4] = [
            [TX_TYPE_PRUNE_3 as i32, TX_TYPE_PRUNE_0 as i32],
            [TX_TYPE_PRUNE_4 as i32, TX_TYPE_PRUNE_0 as i32],
            [TX_TYPE_PRUNE_5 as i32, TX_TYPE_PRUNE_2 as i32],
            [TX_TYPE_PRUNE_5 as i32, TX_TYPE_PRUNE_3 as i32],
        ];
        PRUNE_MODE[(winner_mode_tx_type_pruning - 1) as usize][is_winner_mode as usize]
    }

    pub(crate) struct ModeEvalConfig {
        pub dist_metric: aom_dist_metric,
        pub fast_intra_tx_type_search: i32,
        pub use_intra_default_tx_only: bool,
        pub fast_inter_tx_type_prob_thresh: i32,
        pub enable_winner_mode_for_use_tx_domain_dist: i32,
        pub enable_winner_mode_for_coeff_opt: i32,
        pub enable_winner_mode_for_tx_size_srch: i32,
        pub winner_mode_tx_type_pruning: i32,
        pub base_prune_2d_txfm_mode: i32,
        pub coded_lossless: bool,
    }

    pub(crate) struct ModeEvalDecision {
        pub use_qm_dist_metric: i32,
        pub default_inter_tx_type_prob_thresh: i32,
        pub use_default_intra_tx_type: i32,
        pub use_derived_intra_tx_type_set: i32,
        pub skip_txfm_level: u32,
        pub predict_dc_level: u32,
        pub use_transform_domain_distortion: u32,
        pub tx_domain_dist_threshold: u32,
        pub tx_size_search_method: TX_SIZE_SEARCH_METHOD,
        pub tx_mode_search_type: TX_MODE,
        pub prune_2d_txfm_mode: i32,
        pub coeff_opt_enable_winner: i32,
        pub coeff_opt_is_winner: i32,
    }

    #[inline]
    pub(crate) fn compute_mode_eval_params(
        cfg: &ModeEvalConfig,
        skip_txfm_levels: &[u32; 3],
        predict_dc_levels: &[u32; 3],
        use_tx_domain_dist: &[u32; 3],
        tx_domain_dist_thresh: &[u32; 3],
        tx_size_search_methods: &[TX_SIZE_SEARCH_METHOD; 3],
        mode_eval_type: MODE_EVAL_TYPE,
    ) -> Option<ModeEvalDecision> {
        let use_qm_dist_metric =
            i32::from(cfg.dist_metric as u32 == AOM_DIST_METRIC_QM_PSNR as u32);
        let (
            default_inter_tx_type_prob_thresh,
            use_default_intra_tx_type,
            use_derived_intra_tx_type_set,
            eval_idx,
            en_tx_domain,
            en_coeff_opt,
            en_tx_size,
            en_tx_type_prune,
            is_winner,
        ) = match mode_eval_type as i32 {
            0 => (i32::MAX, 0, 0, DEFAULT_EVAL as usize, 0, 0, 0, 0, 0),
            1 => (
                cfg.fast_inter_tx_type_prob_thresh,
                i32::from(cfg.fast_intra_tx_type_search == 2 || cfg.use_intra_default_tx_only),
                i32::from(cfg.fast_intra_tx_type_search == 1),
                MODE_EVAL as usize,
                cfg.enable_winner_mode_for_use_tx_domain_dist,
                cfg.enable_winner_mode_for_coeff_opt,
                cfg.enable_winner_mode_for_tx_size_srch,
                cfg.winner_mode_tx_type_pruning,
                0,
            ),
            2 => (
                i32::MAX,
                0,
                0,
                WINNER_MODE_EVAL as usize,
                cfg.enable_winner_mode_for_use_tx_domain_dist,
                cfg.enable_winner_mode_for_coeff_opt,
                cfg.enable_winner_mode_for_tx_size_srch,
                cfg.winner_mode_tx_type_pruning,
                1,
            ),
            _ => {
                c_assert!(
                    false,
                    c"0",
                    c"upstream/aom/av1/encoder/rdopt_utils.h",
                    700,
                    c"set_mode_eval_params"
                );
                return None;
            }
        };
        let (use_transform_domain_distortion, tx_domain_dist_threshold) =
            compute_tx_domain_dist_params(
                use_qm_dist_metric,
                use_tx_domain_dist,
                tx_domain_dist_thresh,
                en_tx_domain,
                is_winner,
            );
        let (tx_size_search_method, tx_mode_search_type) = compute_tx_size_search_method(
            cfg.coded_lossless,
            tx_size_search_methods,
            en_tx_size,
            is_winner,
        );
        let prune_2d_txfm_mode =
            compute_tx_type_prune(cfg.base_prune_2d_txfm_mode, en_tx_type_prune, is_winner);
        Some(ModeEvalDecision {
            use_qm_dist_metric,
            default_inter_tx_type_prob_thresh,
            use_default_intra_tx_type,
            use_derived_intra_tx_type_set,
            skip_txfm_level: skip_txfm_levels[eval_idx],
            predict_dc_level: predict_dc_levels[eval_idx],
            use_transform_domain_distortion,
            tx_domain_dist_threshold,
            tx_size_search_method,
            tx_mode_search_type,
            prune_2d_txfm_mode,
            coeff_opt_enable_winner: en_coeff_opt,
            coeff_opt_is_winner: is_winner,
        })
    }

    #[inline]
    pub(crate) fn store_cfl_required_rdo(
        monochrome: bool,
        is_chroma_ref: bool,
        mut eval_cfl_allowed: impl FnMut() -> CFL_ALLOWED_TYPE,
    ) -> CFL_ALLOWED_TYPE {
        if monochrome || !is_chroma_ref {
            return CFL_DISALLOWED as CFL_ALLOWED_TYPE;
        }
        eval_cfl_allowed()
    }

    #[inline]
    pub(crate) fn find_winner_mode_insert_idx(
        winner_mode_count: i32,
        existing_rds: &[i64],
        max_winner_mode_count: i32,
        this_rd: i64,
    ) -> Option<usize> {
        c_assert!(
            winner_mode_count >= 0 && winner_mode_count <= max_winner_mode_count,
            c"x->winner_mode_count >= 0 && x->winner_mode_count <= max_winner_mode_count",
            c"upstream/aom/av1/encoder/rdopt_utils.h",
            804,
            c"store_winner_mode_stats"
        );
        if winner_mode_count == 0 {
            return Some(0);
        }
        let mut mode_idx = 0usize;
        while mode_idx < existing_rds.len() {
            if existing_rds[mode_idx] > this_rd {
                break;
            }
            mode_idx += 1;
        }
        if mode_idx as i32 == max_winner_mode_count {
            None
        } else {
            Some(mode_idx)
        }
    }

    #[inline]
    pub(crate) fn shift_winner_mode_slots(
        slots: &mut [MaybeUninit<WinnerModeStats>],
        mode_idx: usize,
    ) {
        if mode_idx + 1 < slots.len() {
            slots.copy_within(mode_idx..slots.len() - 1, mode_idx + 1);
        }
    }

    #[inline]
    pub(crate) fn winner_mode_skip_txfm_flag(
        mode_index: THR_MODES,
        mbmi_skip_txfm: u8,
        rd_cost_skip_txfm: u8,
    ) -> usize {
        let is_intra_mode = is_mode_intra(av1_mode_defs[mode_index as usize].mode);
        let skip_txfm = mbmi_skip_txfm != 0 && is_intra_mode == 0;
        usize::from(rd_cost_skip_txfm != 0 || skip_txfm)
    }

    #[inline]
    pub(crate) fn next_winner_mode_count(current: i32, max_winner_mode_count: i32) -> i32 {
        (current + 1).min(max_winner_mode_count)
    }

    #[inline]
    pub(crate) fn apply_mode_eval_params(
        oxcf: &AV1EncoderConfig,
        sf: &SPEED_FEATURES,
        wmp: &WinnerModeParams,
        coded_lossless: bool,
        txfm_params: &mut TxfmSearchParams,
        mode_eval_type: MODE_EVAL_TYPE,
    ) -> (Option<(i32, i32)>, bool) {
        let cfg = ModeEvalConfig {
            dist_metric: oxcf.tune_cfg.dist_metric,
            fast_intra_tx_type_search: sf.tx_sf.tx_type_search.fast_intra_tx_type_search,
            use_intra_default_tx_only: oxcf.txfm_cfg.use_intra_default_tx_only,
            fast_inter_tx_type_prob_thresh: sf.tx_sf.tx_type_search.fast_inter_tx_type_prob_thresh,
            enable_winner_mode_for_use_tx_domain_dist: sf
                .winner_mode_sf
                .enable_winner_mode_for_use_tx_domain_dist,
            enable_winner_mode_for_coeff_opt: sf.winner_mode_sf.enable_winner_mode_for_coeff_opt,
            enable_winner_mode_for_tx_size_srch: sf
                .winner_mode_sf
                .enable_winner_mode_for_tx_size_srch,
            winner_mode_tx_type_pruning: sf.tx_sf.tx_type_search.winner_mode_tx_type_pruning,
            base_prune_2d_txfm_mode: sf.tx_sf.tx_type_search.prune_2d_txfm_mode as i32,
            coded_lossless,
        };
        let coeff_opt = if let Some(d) = compute_mode_eval_params(
            &cfg,
            &wmp.skip_txfm_level,
            &wmp.predict_dc_level,
            &wmp.use_transform_domain_distortion,
            &wmp.tx_domain_dist_threshold,
            &wmp.tx_size_search_methods,
            mode_eval_type,
        ) {
            txfm_params.use_qm_dist_metric = d.use_qm_dist_metric;
            txfm_params.default_inter_tx_type_prob_thresh = d.default_inter_tx_type_prob_thresh;
            txfm_params.use_default_intra_tx_type = d.use_default_intra_tx_type;
            txfm_params.use_derived_intra_tx_type_set = d.use_derived_intra_tx_type_set;
            txfm_params.skip_txfm_level = d.skip_txfm_level;
            txfm_params.predict_dc_level = d.predict_dc_level;
            txfm_params.use_transform_domain_distortion = d.use_transform_domain_distortion;
            txfm_params.tx_domain_dist_threshold = d.tx_domain_dist_threshold;
            txfm_params.tx_size_search_method = d.tx_size_search_method;
            txfm_params.tx_mode_search_type = d.tx_mode_search_type;
            txfm_params.prune_2d_txfm_mode = d.prune_2d_txfm_mode;
            Some((d.coeff_opt_enable_winner, d.coeff_opt_is_winner))
        } else {
            txfm_params.use_qm_dist_metric =
                i32::from(cfg.dist_metric as u32 == AOM_DIST_METRIC_QM_PSNR as u32);
            None
        };
        let changed = txfm_params.mode_eval_type != mode_eval_type as i32;
        txfm_params.mode_eval_type = mode_eval_type as i32;
        (coeff_opt, changed)
    }

    #[inline]
    pub(crate) fn is_winner_mode_processing_enabled_ref(
        oxcf: &AV1EncoderConfig,
        sf: &SPEED_FEATURES,
        seg_opt_type: u8,
        qindex: i32,
        source_variance: u32,
        mbmi: &MB_MODE_INFO,
        is_inter_blk: bool,
        actual_txfm_skip: i32,
    ) -> i32 {
        let input = WinnerModeEnabledInput {
            qindex,
            source_variance,
            prune_winner_mode_eval_level: sf.winner_mode_sf.prune_winner_mode_eval_level,
            perform_coeff_opt: sf.rd_sf.perform_coeff_opt,
            use_txfm_skip: mbmi.skip_txfm as i32,
            actual_txfm_skip,
            best_mode: mbmi.mode,
            is_inter_blk,
            fast_inter_tx_type_prob_thresh: sf.tx_sf.tx_type_search.fast_inter_tx_type_prob_thresh,
            use_inter_dct_only: oxcf.txfm_cfg.use_inter_dct_only,
            fast_intra_tx_type_search: sf.tx_sf.tx_type_search.fast_intra_tx_type_search,
            use_intra_default_tx_only: oxcf.txfm_cfg.use_intra_default_tx_only,
            use_intra_dct_only: oxcf.txfm_cfg.use_intra_dct_only,
            enable_winner_mode_for_coeff_opt: sf.winner_mode_sf.enable_winner_mode_for_coeff_opt,
            seg_opt_type,
            enable_winner_mode_for_tx_size_srch: sf
                .winner_mode_sf
                .enable_winner_mode_for_tx_size_srch,
        };
        is_winner_mode_processing_enabled(&input)
    }

    #[inline]
    fn mbmi_is_global_mv_block(mbmi: &MB_MODE_INFO, wmtype: TransformationType) -> bool {
        matches!(mbmi.mode as u32, GLOBALMV | GLOBAL_GLOBALMV)
            && (wmtype as i32) > TRANSLATION as i32
            && block_size_wide[mbmi.bsize as usize].min(block_size_high[mbmi.bsize as usize]) >= 8
    }

    #[inline]
    pub(crate) fn global_mv_bias_for_mbmi(
        pct: f32,
        fi: bool,
        mbmi: &MB_MODE_INFO,
        gm: &[WarpedMotionParams; REF_FRAMES as usize],
    ) -> f32 {
        if pct <= 0.0f32 || fi {
            return 0.0f32;
        }
        let rf = mbmi.ref_frame;
        let f1 = mbmi_is_global_mv_block(mbmi, gm[rf[0] as usize].wmtype);
        let f2 = !f1
            && mbmi_has_second_ref(mbmi)
            && mbmi_is_global_mv_block(mbmi, gm[rf[1] as usize].wmtype);
        get_global_mv_mode_bias(pct, fi, mbmi.mode, f1, f2)
    }

    #[inline]
    pub(crate) fn increase_motion_mode_rate_isf(
        isf: &INTER_MODE_SPEED_FEATURES,
        mbmi: &MB_MODE_INFO,
        fi: bool,
        gm: &[WarpedMotionParams; REF_FRAMES as usize],
        rate: i32,
    ) -> i32 {
        increase_motion_mode_rate(
            mbmi.motion_mode,
            mbmi.mode,
            isf.bias_warp_mode_rd_scale_pct,
            isf.bias_obmc_mode_rd_scale_pct,
            || global_mv_bias_for_mbmi(isf.bias_gm_mode_rd_scale_pct, fi, mbmi, gm),
            rate,
        )
    }

    #[inline]
    pub(crate) fn should_store_winner_mode(
        multi_winner_mode_type: i32,
        this_rd: i64,
        intra_only: bool,
        is_palette_mode: bool,
    ) -> Option<i32> {
        if multi_winner_mode_type == MULTI_WINNER_MODE_OFF as i32
            || this_rd == i64::MAX
            || (!intra_only && is_palette_mode)
        {
            return None;
        }
        Some(winner_mode_count_allowed[multi_winner_mode_type as usize])
    }
}

#[inline]
fn visible_dims_p(d: [i32; 8], bs: BLOCK_SIZE, cl: bool) -> (i32, i32, i32) {
    core_impl::get_visible_dimensions(d[0], d[1], d[2], d[3], bs, d[4], d[5], d[6], d[7], cl)
}

#[inline]
fn is_wmp_p(
    ox: &AV1EncoderConfig,
    sf: &SPEED_FEATURES,
    m: &MB_MODE_INFO,
    seg: u8,
    q: i32,
    sv: u32,
    skip: i32,
) -> i32 {
    core_impl::is_winner_mode_processing_enabled_ref(ox, sf, seg, q, sv, m, mbmi_is_inter(m), skip)
}

#[inline]
fn copy_mu<T: Copy>(dst: &mut [MaybeUninit<T>], src: &[MaybeUninit<T>]) {
    core_impl::copy_uninit_slice(dst, src);
}

#[inline]
fn insert_winner_slot(
    cnt: i32,
    mc: i32,
    this_rd: i64,
    rds: &[i64],
    slots: &mut [MaybeUninit<WinnerModeStats>],
) -> Option<(usize, i32)> {
    let idx = core_impl::find_winner_mode_insert_idx(cnt, rds, mc, this_rd)?;
    if cnt != 0 {
        core_impl::shift_winner_mode_slots(slots, idx);
    }
    Some((idx, core_impl::next_winner_mode_count(cnt, mc)))
}

// SAFETY: caller guarantees `xd` and `mbmi_ext` are valid non-overlapping
// pointers (`mbmi_ext` may contain uninitialized slots) and `ref_frame` is in
// `0..29` (`MODE_CTX_REF_FRAMES`).
#[inline]
pub(crate) unsafe extern "C-unwind" fn av1_copy_usable_ref_mv_stack_and_weight(
    xd: *const MACROBLOCKD,
    mbmi_ext: *mut MB_MODE_INFO_EXT,
    ref_frame: MV_REFERENCE_FRAME,
) {
    let (rf, n) = (ref_frame as usize, USABLE_REF_MV_STACK_SIZE as usize);
    let sw = core::slice::from_raw_parts((&raw const (*xd).weight[rf]).cast(), n);
    let dw = core::slice::from_raw_parts_mut((&raw mut (*mbmi_ext).weight[rf]).cast(), n);
    copy_mu::<u16>(dw, sw);
    let sm = core::slice::from_raw_parts((&raw const (*xd).ref_mv_stack[rf]).cast(), n);
    let dm = core::slice::from_raw_parts_mut((&raw mut (*mbmi_ext).ref_mv_stack[rf]).cast(), n);
    copy_mu::<CANDIDATE_MV>(dm, sm);
}

#[inline]
pub(crate) extern "C-unwind" fn bsize_to_num_blk(bsize: BLOCK_SIZE) -> i32 {
    core_impl::bsize_to_num_blk(bsize)
}

// SAFETY: caller guarantees `x` points to an initialized `MACROBLOCK`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn check_txfm_eval(
    x: *mut MACROBLOCK,
    bsize: BLOCK_SIZE,
    best_skip_rd: i64,
    skip_rd: i64,
    level: i32,
    is_luma_only: i32,
) -> i32 {
    let q = *(&raw const (*x).qindex);
    let sv = *(&raw const (*x).source_variance);
    core_impl::check_txfm_eval(q, sv, bsize, best_skip_rd, skip_rd, level, is_luma_only)
}

// SAFETY: caller guarantees `cpi` and `mbmi` point to valid initialized structs
// and `(*mbmi).ref_frame` entries index into `(*cpi).common.global_motion`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn get_global_mv_mode_bias(
    cpi: *const AV1_COMP,
    mbmi: *const MB_MODE_INFO,
) -> f32 {
    let pct = *(&raw const (*cpi).sf.inter_sf.bias_gm_mode_rd_scale_pct);
    let fi = *(&raw const (*cpi).common.features.cur_frame_force_integer_mv);
    core_impl::global_mv_bias_for_mbmi(pct, fi, &*mbmi, &*(&raw const (*cpi).common.global_motion))
}

#[inline]
pub(crate) extern "C-unwind" fn get_rd_thresh_from_best_rd(
    ref_best_rd: i64,
    mul_factor: i32,
    div_factor: i32,
) -> i64 {
    core_impl::get_rd_thresh_from_best_rd(ref_best_rd, mul_factor, div_factor)
}

// SAFETY: caller guarantees `txfm_rd_gate_level` points to at least
// `TX_SEARCH_CASES` (3) readable `i32` entries.
#[inline]
pub(crate) unsafe extern "C-unwind" fn get_txfm_rd_gate_level(
    is_masked_compound_enabled: i32,
    txfm_rd_gate_level: *const i32,
    bsize: BLOCK_SIZE,
    tx_search_case: TX_SEARCH_CASE,
    eval_motion_mode: i32,
) -> i32 {
    let l = &*(txfm_rd_gate_level as *const [i32; 3]);
    let (m, tc, em) = (is_masked_compound_enabled, tx_search_case, eval_motion_mode);
    core_impl::get_txfm_rd_gate_level(m, l, bsize, tc, em)
}

// SAFETY: caller guarantees `x` points to an initialized `MACROBLOCK`, `plane`
// is in `0..MAX_MB_PLANE`, and when both `visible_cols` and `visible_rows` are
// non-null, both are valid for writes.
#[inline]
pub(crate) unsafe extern "C-unwind" fn get_visible_dimensions(
    x: *const MACROBLOCK,
    plane: i32,
    plane_bsize: BLOCK_SIZE,
    blk_col: i32,
    blk_row: i32,
    cols: i32,
    rows: i32,
    clip_dims: bool,
    visible_cols: *mut i32,
    visible_rows: *mut i32,
) -> i32 {
    let pd = &raw const (*x).e_mbd.plane[plane as usize];
    let pb = *(&raw const (*x).pix_to_bottom_edge);
    let pr = *(&raw const (*x).pix_to_right_edge);
    let sx = *(&raw const (*pd).subsampling_x);
    let sy = *(&raw const (*pd).subsampling_y);
    let d = [pb, pr, sx, sy, blk_col, blk_row, cols, rows];
    let (vc, vr, cl) = visible_dims_p(d, plane_bsize, clip_dims);
    if !visible_cols.is_null() && !visible_rows.is_null() {
        (*visible_cols, *visible_rows) = (vc, vr);
    }
    cl
}

// SAFETY: caller guarantees `cpi` and `this_mbmi` point to valid initialized
// structs meeting `get_global_mv_mode_bias` preconditions when global motion is
// selected.
#[inline]
pub(crate) unsafe extern "C-unwind" fn increase_motion_mode_rate(
    cpi: *const AV1_COMP,
    this_mbmi: *const MB_MODE_INFO,
    rate: i32,
) -> i32 {
    let isf = &*(&raw const (*cpi).sf.inter_sf);
    let fi = *(&raw const (*cpi).common.features.cur_frame_force_integer_mv);
    let gm = &*(&raw const (*cpi).common.global_motion);
    core_impl::increase_motion_mode_rate_isf(isf, &*this_mbmi, fi, gm, rate)
}

#[inline]
pub(crate) extern "C-unwind" fn is_mode_intra(mode: PREDICTION_MODE) -> i32 {
    core_impl::is_mode_intra(mode)
}

// SAFETY: caller guarantees `cpi`, `x`, and `mbmi` point to valid initialized
// structs and `(*mbmi).segment_id()` is in `0..MAX_SEGMENTS`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn is_winner_mode_processing_enabled(
    cpi: *const AV1_COMP,
    x: *const MACROBLOCK,
    mbmi: *mut MB_MODE_INFO,
    actual_txfm_skip: i32,
) -> i32 {
    let (ox, sf, m) = (&*(&raw const (*cpi).oxcf), &*(&raw const (*cpi).sf), &*mbmi);
    let seg = *(&raw const (*cpi).optimize_seg_arr[m.segment_id() as usize]);
    let q = *(&raw const (*x).qindex);
    let sv = *(&raw const (*x).source_variance);
    is_wmp_p(ox, sf, m, seg, q, sv, actual_txfm_skip)
}

// SAFETY: caller guarantees `xd` is valid and `num_planes` is in
// `0..=MAX_MB_PLANE`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn restore_dst_buf(
    xd: *mut MACROBLOCKD,
    dst: BUFFER_SET,
    num_planes: i32,
) {
    for i in 0..(num_planes as usize) {
        *(&raw mut (*xd).plane[i].dst.buf) = dst.plane[i];
        *(&raw mut (*xd).plane[i].dst.stride) = dst.stride[i];
    }
}

// SAFETY: caller guarantees `cm` points to an initialized `AV1_COMMON`.
pub(crate) unsafe extern "C-unwind" fn select_tx_mode(
    cm: *const AV1_COMMON,
    tx_size_search_method: TX_SIZE_SEARCH_METHOD,
) -> TX_MODE {
    let cl = *(&raw const (*cm).features.coded_lossless);
    core_impl::select_tx_mode(cl, tx_size_search_method)
}

// SAFETY: caller guarantees `cpi` and `x` point to valid initialized structs
// and `(*x).txfm_search_info.mb_rd_record` is valid if `mode_eval_type` changes.
#[inline]
pub(crate) unsafe extern "C-unwind" fn set_mode_eval_params(
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    mode_eval_type: MODE_EVAL_TYPE,
) {
    let (ox, sf) = (&*(&raw const (*cpi).oxcf), &*(&raw const (*cpi).sf));
    let wmp = &*(&raw const (*cpi).winner_mode_params);
    let cl = *(&raw const (*cpi).common.features.coded_lossless);
    let tp = &raw mut (*x).txfm_search_params;
    let (co, chg) = core_impl::apply_mode_eval_params(ox, sf, wmp, cl, &mut *tp, mode_eval_type);
    if let Some((ew, iw)) = co {
        let thr = wmp.coeff_opt_thresholds.as_ptr() as *const [u32; 2];
        get_rd_opt_coeff_thresh(thr, tp, ew, iw);
    }
    if chg {
        reset_mb_rd_record(*(&raw const (*x).txfm_search_info.mb_rd_record));
    }
}

// SAFETY: caller guarantees `cm`, `winner_mode_params`, and `txfm_params` point
// to valid initialized structs.
#[inline]
pub(crate) unsafe extern "C-unwind" fn set_tx_size_search_method(
    cm: *const AV1_COMMON,
    winner_mode_params: *const WinnerModeParams,
    txfm_params: *mut TxfmSearchParams,
    enable_winner_mode_for_tx_size_srch: i32,
    is_winner_mode: i32,
) {
    let cl = *(&raw const (*cm).features.coded_lossless);
    let ms = &*(&raw const (*winner_mode_params).tx_size_search_methods);
    let (en, win) = (enable_winner_mode_for_tx_size_srch, is_winner_mode);
    let (m, tm) = core_impl::compute_tx_size_search_method(cl, ms, en, win);
    *(&raw mut (*txfm_params).tx_size_search_method) = m;
    *(&raw mut (*txfm_params).tx_mode_search_type) = tm;
}

// SAFETY: caller guarantees `cm`, `(*cm).seq_params`, and `x` point to valid
// initialized structs.
#[inline]
pub(crate) unsafe extern "C-unwind" fn store_cfl_required_rdo(
    cm: *const AV1_COMMON,
    x: *const MACROBLOCK,
) -> CFL_ALLOWED_TYPE {
    let xd = &raw const (*x).e_mbd;
    let mono = *(&raw const (**(&raw const (*cm).seq_params)).monochrome) != 0;
    let cr = *(&raw const (*xd).is_chroma_ref);
    core_impl::store_cfl_required_rdo(mono, cr, || is_cfl_allowed(xd))
}

// SAFETY: caller guarantees `cpi`, `x`, and `mbmi` are valid, `(*x).winner_mode_stats`
// points to at least `winner_mode_count_allowed[multi_winner_mode_type]` writable
// (possibly uninitialized beyond `(*x).winner_mode_count`) `WinnerModeStats` slots,
// and optional pointers (`rd_cost`, `rd_cost_y`, `rd_cost_uv`, `color_map`) are
// valid for reads when non-null.
#[inline]
pub(crate) unsafe extern "C-unwind" fn store_winner_mode_stats(
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    mbmi: *const MB_MODE_INFO,
    rd_cost: *mut RD_STATS,
    rd_cost_y: *mut RD_STATS,
    rd_cost_uv: *mut RD_STATS,
    mode_index: THR_MODES,
    color_map: *mut u8,
    bsize: BLOCK_SIZE,
    this_rd: i64,
    multi_winner_mode_type: i32,
    txfm_search_done: i32,
) {
    let io = frame_is_intra_only(&raw const (*cpi).common) != 0;
    let plt = *(&raw const (*mbmi).palette_mode_info.palette_size[0]) > 0;
    let mt = multi_winner_mode_type;
    let Some(mc) = core_impl::should_store_winner_mode(mt, this_rd, io, plt) else {
        return;
    };
    let st = *(&raw const (*x).winner_mode_stats);
    let cnt = *(&raw const (*x).winner_mode_count);
    let (mut rds, rlen) = ([0i64; 3], (cnt.max(0) as usize).min(3));
    for (i, s) in rds[..rlen].iter_mut().enumerate() {
        *s = *(&raw const (*st.add(i)).rd);
    }
    let slots = core::slice::from_raw_parts_mut(st.cast(), mc as usize);
    let Some((idx, next_cnt)) = insert_winner_slot(cnt, mc, this_rd, &rds[..rlen], slots) else {
        return;
    };
    let dst = st.add(idx);
    (&raw mut (*dst).mbmi).write(*mbmi);
    (&raw mut (*dst).rd).write(this_rd);
    (&raw mut (*dst).mode_index).write(mode_index);
    if !io && !rd_cost.is_null() && !rd_cost_y.is_null() && !rd_cost_uv.is_null() {
        (&raw mut (*dst).rd_cost).write(*rd_cost);
        if txfm_search_done != 0 {
            let ctx = av1_get_skip_txfm_context(&raw const (*x).e_mbd) as usize;
            let ms = *(&raw const (*mbmi).skip_txfm);
            let rs = *(&raw const (*rd_cost).skip_txfm);
            let sf = core_impl::winner_mode_skip_txfm_flag(mode_index, ms, rs);
            let sc = *(&raw const (*x).mode_costs.skip_txfm_cost[ctx][sf]);
            let sr = increase_motion_mode_rate(cpi, mbmi, sc);
            (&raw mut (*dst).rate_y).write(*(&raw const (*rd_cost_y).rate) + sr);
            (&raw mut (*dst).rate_uv).write(*(&raw const (*rd_cost_uv).rate));
        }
    }
    if !color_map.is_null() {
        let (mut bw, mut bh, n, xd) = (0, 0, core::ptr::null_mut(), &raw const (*x).e_mbd);
        av1_get_block_dimensions(bsize, 0, xd, &raw mut bw, &raw mut bh, n, n);
        let len = (bw * bh) as usize;
        let dm = core::slice::from_raw_parts_mut((&raw mut (*dst).color_index_map).cast(), len);
        let sm = core::slice::from_raw_parts(color_map.cast(), len);
        copy_mu::<u8>(dm, sm);
    }
    *(&raw mut (*x).winner_mode_count) = next_cnt;
}

// SAFETY: caller guarantees `xd` is valid, `dst_bufs` points to at least 2
// valid `*const BUFFER_SET` pointers whose pointees are readable, and
// `num_planes` is in `0..=MAX_MB_PLANE`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn swap_dst_buf(
    xd: *mut MACROBLOCKD,
    dst_bufs: *mut *const BUFFER_SET,
    num_planes: i32,
) {
    let pair = core::slice::from_raw_parts_mut(dst_bufs, 2);
    pair.swap(0, 1);
    restore_dst_buf(xd, *pair[0], num_planes);
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::mem::MaybeUninit;

    #[test]
    fn basic_block_and_rd_thresh_helpers() {
        assert_eq!(core_impl::bsize_to_num_blk(BLOCK_4X4 as BLOCK_SIZE), 1);
        assert_eq!(core_impl::bsize_to_num_blk(BLOCK_8X8 as BLOCK_SIZE), 4);
        assert_eq!(core_impl::bsize_to_num_blk(BLOCK_16X16 as BLOCK_SIZE), 16);

        assert_eq!(core_impl::is_mode_intra(DC_PRED as PREDICTION_MODE), 1);
        assert_eq!(core_impl::is_mode_intra(PAETH_PRED as PREDICTION_MODE), 1);
        assert_eq!(core_impl::is_mode_intra(NEARESTMV as PREDICTION_MODE), 0);

        assert_eq!(
            core_impl::get_rd_thresh_from_best_rd(i64::MAX, 2, 1),
            i64::MAX
        );
        assert_eq!(core_impl::get_rd_thresh_from_best_rd(1000, 3, 2), 1500);
        assert_eq!(
            core_impl::get_rd_thresh_from_best_rd(i64::MAX / 2, 4, 1),
            i64::MAX
        );
    }

    #[test]
    fn winner_mode_bypass_and_txfm_eval_thresholds() {
        assert_eq!(
            core_impl::bypass_winner_mode_processing(
                100,
                100,
                0,
                0,
                0,
                0,
                DC_PRED as PREDICTION_MODE
            ),
            0
        );
        assert_eq!(
            core_impl::bypass_winner_mode_processing(
                100,
                0,
                1,
                0,
                1,
                1,
                DC_PRED as PREDICTION_MODE
            ),
            1
        );
        assert_eq!(
            core_impl::check_txfm_eval(100, 50, BLOCK_8X8 as BLOCK_SIZE, 1000, 1200, 0, 0),
            1
        );
        assert_eq!(
            core_impl::check_txfm_eval(100, 50, BLOCK_8X8 as BLOCK_SIZE, 1000, 5000, 0, 0),
            0
        );
        assert_eq!(
            core_impl::check_txfm_eval(100, 50, BLOCK_8X8 as BLOCK_SIZE, i64::MAX, 5000, 2, 0),
            1
        );
    }

    #[test]
    fn visible_dimensions_clip_at_frame_edges() {
        let (vc, vr, clipped) = core_impl::get_visible_dimensions(
            64,
            64,
            0,
            0,
            BLOCK_16X16 as BLOCK_SIZE,
            0,
            0,
            16,
            16,
            true,
        );
        assert_eq!((vc, vr, clipped), (16, 16, 0));

        let (vc, vr, clipped) = core_impl::get_visible_dimensions(
            -12,
            -10,
            1,
            1,
            BLOCK_16X16 as BLOCK_SIZE,
            0,
            0,
            16,
            16,
            true,
        );
        assert_eq!(vc, 11);
        assert_eq!(vr, 10);
        assert_eq!(clipped, 1);
    }

    #[test]
    fn tx_mode_and_mode_eval_params_decisions() {
        assert_eq!(
            core_impl::select_tx_mode(true, USE_FULL_RD as TX_SIZE_SEARCH_METHOD),
            ONLY_4X4 as TX_MODE
        );
        assert_eq!(
            core_impl::select_tx_mode(false, USE_LARGESTALL as TX_SIZE_SEARCH_METHOD),
            TX_MODE_LARGEST as TX_MODE
        );
        assert_eq!(
            core_impl::select_tx_mode(false, USE_FULL_RD as TX_SIZE_SEARCH_METHOD),
            TX_MODE_SELECT as TX_MODE
        );

        let cfg = core_impl::ModeEvalConfig {
            dist_metric: AOM_DIST_METRIC_PSNR as aom_dist_metric,
            fast_intra_tx_type_search: 1,
            use_intra_default_tx_only: false,
            fast_inter_tx_type_prob_thresh: 500,
            enable_winner_mode_for_use_tx_domain_dist: 1,
            enable_winner_mode_for_coeff_opt: 1,
            enable_winner_mode_for_tx_size_srch: 1,
            winner_mode_tx_type_pruning: 2,
            base_prune_2d_txfm_mode: 1,
            coded_lossless: false,
        };
        let d = core_impl::compute_mode_eval_params(
            &cfg,
            &[0, 1, 2],
            &[0, 1, 2],
            &[0, 1, 0],
            &[10, 20, 30],
            &[USE_FULL_RD as TX_SIZE_SEARCH_METHOD; 3],
            WINNER_MODE_EVAL as MODE_EVAL_TYPE,
        )
        .expect("WINNER_MODE_EVAL yields decision");
        assert_eq!(d.use_qm_dist_metric, 0);
        assert_eq!(d.coeff_opt_is_winner, 1);
        assert_eq!(d.skip_txfm_level, 2);
    }

    #[test]
    fn winner_mode_insert_and_shift_handles_uninit_tail() {
        let mut slots = [MaybeUninit::<WinnerModeStats>::uninit(); 4];
        // SAFETY: WinnerModeStats is plain C data valid at zero.
        let mut s0: WinnerModeStats = unsafe { MaybeUninit::zeroed().assume_init() };
        s0.rd = 100;
        let mut s1: WinnerModeStats = unsafe { MaybeUninit::zeroed().assume_init() };
        s1.rd = 300;
        slots[0].write(s0);
        slots[1].write(s1);

        let idx = core_impl::find_winner_mode_insert_idx(2, &[100, 300], 4, 200)
            .expect("inserts at index 1");
        assert_eq!(idx, 1);
        core_impl::shift_winner_mode_slots(&mut slots, idx);
        let mut s_new: WinnerModeStats = unsafe { MaybeUninit::zeroed().assume_init() };
        s_new.rd = 200;
        slots[idx].write(s_new);
        let new_cnt = core_impl::next_winner_mode_count(2, 4);
        assert_eq!(new_cnt, 3);
        // SAFETY: slots 0..3 were initialized above.
        unsafe {
            assert_eq!(slots[0].assume_init_ref().rd, 100);
            assert_eq!(slots[1].assume_init_ref().rd, 200);
            assert_eq!(slots[2].assume_init_ref().rd, 300);
        }
        assert_eq!(
            core_impl::find_winner_mode_insert_idx(3, &[100, 200, 300], 3, 500),
            None
        );
    }

    #[test]
    fn cfl_store_and_motion_mode_rate_scaling() {
        assert_eq!(
            core_impl::store_cfl_required_rdo(true, true, || 1),
            CFL_DISALLOWED as CFL_ALLOWED_TYPE
        );
        assert_eq!(
            core_impl::store_cfl_required_rdo(false, false, || 1),
            CFL_DISALLOWED as CFL_ALLOWED_TYPE
        );
        assert_eq!(
            core_impl::store_cfl_required_rdo(false, true, || 1),
            CFL_ALLOWED as CFL_ALLOWED_TYPE
        );

        let scaled = core_impl::increase_motion_mode_rate(
            WARPED_CAUSAL as MOTION_MODE,
            NEWMV as PREDICTION_MODE,
            10.0,
            0.0,
            || 0.0,
            1000,
        );
        assert_eq!(scaled, 1100);
    }
}
