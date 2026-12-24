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

use crate::aom_dsp::aom_dsp_common::clamp;
use crate::av1::common::av1_common_int::frame_is_intra_only;
use crate::av1::common::blockd::{
    av1_get_block_dimensions, has_second_ref, have_newmv_in_inter_mode, is_global_mv_block,
    is_inter_block, is_inter_mode,
};
use crate::av1::common::cfl::is_cfl_allowed;
use crate::av1::common::common_data::{block_size_high, block_size_wide, num_pels_log2_lookup};
use crate::av1::common::pred_common::av1_get_skip_txfm_context;
use crate::av1::encoder::rd::{get_rd_opt_coeff_thresh, reset_mb_rd_record};
use crate::av1::encoder::types::*;
use crate::types::*;
use libc::memcpy;
use libc::memmove;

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

#[inline]
pub(crate) unsafe extern "C-unwind" fn av1_copy_usable_ref_mv_stack_and_weight(
    xd: *const MACROBLOCKD,
    mbmi_ext: *mut MB_MODE_INFO_EXT,
    ref_frame: MV_REFERENCE_FRAME,
) {
    memcpy(
        ((*mbmi_ext).weight[ref_frame as usize]).as_mut_ptr() as *mut core::ffi::c_void,
        ((*xd).weight[ref_frame as usize]).as_ptr() as *const core::ffi::c_void,
        (USABLE_REF_MV_STACK_SIZE as usize).wrapping_mul(::core::mem::size_of::<u16>() as usize),
    );
    memcpy(
        ((*mbmi_ext).ref_mv_stack[ref_frame as usize]).as_mut_ptr() as *mut core::ffi::c_void,
        ((*xd).ref_mv_stack[ref_frame as usize]).as_ptr() as *const core::ffi::c_void,
        (USABLE_REF_MV_STACK_SIZE as usize)
            .wrapping_mul(::core::mem::size_of::<CANDIDATE_MV>() as usize),
    );
}

#[inline]
pub(crate) extern "C-unwind" fn bsize_to_num_blk(bsize: BLOCK_SIZE) -> i32 {
    let num_blk: i32 = 1 << num_pels_log2_lookup[bsize as usize] as i32 - 2 * MI_SIZE_LOG2;
    return num_blk;
}

#[inline]
pub(crate) unsafe extern "C-unwind" fn bypass_winner_mode_processing(
    x: *const MACROBLOCK,
    sf: *const SPEED_FEATURES,
    use_txfm_skip: i32,
    actual_txfm_skip: i32,
    best_mode: PREDICTION_MODE,
) -> i32 {
    let prune_winner_mode_eval_level: i32 = (*sf).winner_mode_sf.prune_winner_mode_eval_level;
    if prune_winner_mode_eval_level == 1 {
        let src_var_thresh: u32 = (64 - 48 * (*x).qindex / (MAXQ + 1)) as u32;
        if (*x).source_variance < src_var_thresh {
            return 1;
        }
    } else if prune_winner_mode_eval_level == 2 {
        if have_newmv_in_inter_mode(best_mode) == 0 && actual_txfm_skip != 0 {
            return 1;
        }
    } else if prune_winner_mode_eval_level == 3 {
        let is_txfm_skip: i32 = if (*x).qindex > 127 {
            actual_txfm_skip
        } else {
            (actual_txfm_skip != 0 || use_txfm_skip != 0) as i32
        };
        if have_newmv_in_inter_mode(best_mode) == 0 && is_txfm_skip != 0 {
            return 1;
        }
    } else if prune_winner_mode_eval_level >= 4 {
        if (*sf).rd_sf.perform_coeff_opt >= 5 && (*x).qindex <= 70 {
            return 0;
        }
        if use_txfm_skip != 0 || actual_txfm_skip != 0 {
            return 1;
        }
    }
    return 0;
}

#[inline]
pub(crate) unsafe extern "C-unwind" fn check_txfm_eval(
    x: *mut MACROBLOCK,
    bsize: BLOCK_SIZE,
    best_skip_rd: i64,
    skip_rd: i64,
    level: i32,
    is_luma_only: i32,
) -> i32 {
    let mut eval_txfm: i32 = 1;
    let scale: [i32; 6] = [i32::MAX, 4, 3, 2, 2, 1];
    let qslope: i32 = 2 * (is_luma_only == 0) as i32;
    let level_to_qindex_map: [i32; 6] = [0, 0, 0, 80, 100, 140];
    let mut aggr_factor: i32 = 4;
    if cfg!(debug_assertions) as i32 != 0 && !(level <= 5) {
        crate::platform::ferrisma_assert_fail(
            b"level <= MAX_TX_RD_GATE_LEVEL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/rdopt_utils.h\0" as *const u8 as *const core::ffi::c_char,
            420 as u32,
            (::core::mem::transmute::<[u8; 16], [core::ffi::c_char; 16]>(*b"check_txfm_eval\0"))
                .as_ptr(),
        );
    } else {
    };
    let pred_qindex_thresh: i32 = level_to_qindex_map[level as usize];
    if is_luma_only == 0 && level <= 2 {
        aggr_factor = 4
            * (if 1 > (255 - (*x).qindex) * qslope + (1 << 8 >> 1) >> 8 {
                1
            } else {
                (255 - (*x).qindex) * qslope + (1 << 8 >> 1) >> 8
            });
    }
    if best_skip_rd
        > ((*x).source_variance << num_pels_log2_lookup[bsize as usize] as i32 + RDDIV_BITS) as i64
        && (*x).qindex >= pred_qindex_thresh
    {
        aggr_factor *= scale[level as usize];
    } else if level <= 1 && is_luma_only == 0 {
        aggr_factor = (aggr_factor >> 2) * 6;
    }
    let luma_mul: [i32; 6] = [i32::MAX, 32, 29, 17, 17, 17];
    let mul_factor: i32 = if is_luma_only != 0 {
        luma_mul[level as usize]
    } else {
        16
    };
    let rd_thresh: i64 = if best_skip_rd == i64::MAX as i64 {
        best_skip_rd
    } else {
        best_skip_rd * aggr_factor as i64 * mul_factor as i64 >> 6
    };
    if skip_rd > rd_thresh {
        eval_txfm = 0;
    }
    return eval_txfm;
}

#[inline]
pub(crate) unsafe extern "C-unwind" fn get_global_mv_mode_bias(
    cpi: *const AV1_COMP,
    mbmi: *const MB_MODE_INFO,
) -> f32 {
    if (*cpi).sf.inter_sf.bias_gm_mode_rd_scale_pct <= 0.0f32 {
        return 0.0f32;
    }
    if (*cpi).common.features.cur_frame_force_integer_mv {
        return 0.0f32;
    }
    if cfg!(debug_assertions) as i32 != 0
        && !((*mbmi).mode as i32 == GLOBALMV as i32
            || (*mbmi).mode as i32 == GLOBAL_GLOBALMV as i32)
    {
        crate::platform::ferrisma_assert_fail(
            b"mbmi->mode == GLOBALMV || mbmi->mode == GLOBAL_GLOBALMV\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/rdopt_utils.h\0" as *const u8 as *const core::ffi::c_char,
            719 as u32,
            (::core::mem::transmute::<[u8; 24], [core::ffi::c_char; 24]>(
                *b"get_global_mv_mode_bias\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let mut ref_trans_type: TransformationType =
        (*cpi).common.global_motion[(*mbmi).ref_frame[0] as usize].wmtype;
    if is_global_mv_block(mbmi, ref_trans_type) != 0 {
        return (*cpi).sf.inter_sf.bias_gm_mode_rd_scale_pct / 100.0f32;
    }
    if has_second_ref(mbmi) != 0 {
        ref_trans_type = (*cpi).common.global_motion[(*mbmi).ref_frame[1] as usize].wmtype;
        if is_global_mv_block(mbmi, ref_trans_type) != 0 {
            return (*cpi).sf.inter_sf.bias_gm_mode_rd_scale_pct / 100.0f32;
        }
    }
    return 0.0f32;
}

#[inline]
pub(crate) extern "C-unwind" fn get_rd_thresh_from_best_rd(
    ref_best_rd: i64,
    mul_factor: i32,
    div_factor: i32,
) -> i64 {
    let mut rd_thresh: i64 = ref_best_rd;
    if div_factor != 0 {
        rd_thresh = if ref_best_rd < div_factor as i64 * (i64::MAX as i64 / mul_factor as i64) {
            ref_best_rd / div_factor as i64 * mul_factor as i64
        } else {
            i64::MAX as i64
        };
    }
    return rd_thresh;
}

#[inline]
pub(crate) unsafe extern "C-unwind" fn get_txfm_rd_gate_level(
    is_masked_compound_enabled: i32,
    txfm_rd_gate_level: *const i32,
    bsize: BLOCK_SIZE,
    tx_search_case: TX_SEARCH_CASE,
    eval_motion_mode: i32,
) -> i32 {
    if cfg!(debug_assertions) as i32 != 0 && !((tx_search_case as i32) < TX_SEARCH_CASES as i32) {
        crate::platform::ferrisma_assert_fail(
            b"tx_search_case < TX_SEARCH_CASES\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/rdopt_utils.h\0" as *const u8 as *const core::ffi::c_char,
            891 as u32,
            (::core::mem::transmute::<[u8; 23], [core::ffi::c_char; 23]>(
                *b"get_txfm_rd_gate_level\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if tx_search_case as i32 == TX_SEARCH_MOTION_MODE as i32
        && eval_motion_mode == 0
        && num_pels_log2_lookup[bsize as usize] as i32 > 8
    {
        return *txfm_rd_gate_level.offset(TX_SEARCH_MOTION_MODE as i32 as isize);
    } else if tx_search_case as i32 == TX_SEARCH_COMP_TYPE_MODE as i32
        && is_masked_compound_enabled != 0
    {
        return *txfm_rd_gate_level.offset(TX_SEARCH_COMP_TYPE_MODE as i32 as isize);
    }
    return *txfm_rd_gate_level.offset(TX_SEARCH_DEFAULT as i32 as isize);
}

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
    if (*x).pix_to_bottom_edge >= 0 && (*x).pix_to_right_edge >= 0 || !clip_dims {
        if !visible_cols.is_null() && !visible_rows.is_null() {
            *visible_rows = rows;
            *visible_cols = cols;
        }
        return 0;
    }
    let xd: *const MACROBLOCKD = &(*x).e_mbd;
    let pd: *const macroblockd_plane =
        &*((*xd).plane).as_ptr().offset(plane as isize) as *const macroblockd_plane;
    let mut valid_cols: i32 = 0;
    let mut valid_rows: i32 = 0;
    if (*x).pix_to_bottom_edge >= 0 {
        valid_rows = rows;
    } else {
        let block_height: i32 = block_size_high[plane_bsize as usize] as i32;
        let block_rows: i32 = -(-(*x).pix_to_bottom_edge + (1 << (*pd).subsampling_y >> 1)
            >> (*pd).subsampling_y)
            + block_height;
        valid_rows = clamp(block_rows - (blk_row << MI_SIZE_LOG2), 0, rows);
    }
    if (*x).pix_to_right_edge >= 0 {
        valid_cols = cols;
    } else {
        let block_width: i32 = block_size_wide[plane_bsize as usize] as i32;
        let block_cols: i32 = -(-(*x).pix_to_right_edge + (1 << (*pd).subsampling_x >> 1)
            >> (*pd).subsampling_x)
            + block_width;
        valid_cols = clamp(block_cols - (blk_col << MI_SIZE_LOG2), 0, cols);
    }
    if !visible_cols.is_null() && !visible_rows.is_null() {
        *visible_cols = valid_cols;
        *visible_rows = valid_rows;
    }
    return (valid_cols < cols || valid_rows < rows) as i32;
}

#[inline]
pub(crate) unsafe extern "C-unwind" fn increase_motion_mode_rate(
    cpi: *const AV1_COMP,
    this_mbmi: *const MB_MODE_INFO,
    rate: i32,
) -> i32 {
    let inter_sf: *const INTER_MODE_SPEED_FEATURES = &(*cpi).sf.inter_sf;
    let mut rd_bias_scale: f64 = 0.0f64;
    if (*this_mbmi).motion_mode as i32 == WARPED_CAUSAL as i32 {
        rd_bias_scale = (*inter_sf).bias_warp_mode_rd_scale_pct as f64 / 100.0f64;
    } else if (*this_mbmi).motion_mode as i32 == OBMC_CAUSAL as i32 {
        rd_bias_scale = (*inter_sf).bias_obmc_mode_rd_scale_pct as f64 / 100.0f64;
    } else if (*this_mbmi).mode as i32 == GLOBALMV as i32
        || (*this_mbmi).mode as i32 == GLOBAL_GLOBALMV as i32
    {
        rd_bias_scale = get_global_mv_mode_bias(cpi, this_mbmi) as f64;
    }
    if rd_bias_scale <= 0.0f64 {
        return rate;
    }
    let mut scaled_rate: i32 = rate;
    scaled_rate += (rd_bias_scale * rate as f64 + 0.5f64) as i32;
    return scaled_rate;
}

#[inline]
pub(crate) extern "C-unwind" fn is_mode_intra(mode: PREDICTION_MODE) -> i32 {
    return ((mode as i32) < INTRA_MODE_END as i32) as i32;
}

#[inline]
pub(crate) unsafe extern "C-unwind" fn is_winner_mode_processing_enabled(
    cpi: *const AV1_COMP,
    x: *const MACROBLOCK,
    mbmi: *mut MB_MODE_INFO,
    actual_txfm_skip: i32,
) -> i32 {
    let sf: *const SPEED_FEATURES = &(*cpi).sf;
    let best_mode: PREDICTION_MODE = (*mbmi).mode;
    if bypass_winner_mode_processing(x, sf, (*mbmi).skip_txfm as i32, actual_txfm_skip, best_mode)
        != 0
    {
        return 0;
    }
    if is_inter_block(mbmi) != 0 {
        if is_inter_mode(best_mode) != 0
            && (*sf).tx_sf.tx_type_search.fast_inter_tx_type_prob_thresh != i32::MAX
            && !(*cpi).oxcf.txfm_cfg.use_inter_dct_only
        {
            return 1;
        }
    } else if (*sf).tx_sf.tx_type_search.fast_intra_tx_type_search != 0
        && !(*cpi).oxcf.txfm_cfg.use_intra_default_tx_only
        && !(*cpi).oxcf.txfm_cfg.use_intra_dct_only
    {
        return 1;
    }
    if (*sf).winner_mode_sf.enable_winner_mode_for_coeff_opt != 0
        && (*cpi).optimize_seg_arr[(*mbmi).segment_id() as usize] as i32 != NO_TRELLIS_OPT as i32
        && (*cpi).optimize_seg_arr[(*mbmi).segment_id() as usize] as i32
            != FINAL_PASS_TRELLIS_OPT as i32
    {
        return 1;
    }
    if (*sf).winner_mode_sf.enable_winner_mode_for_tx_size_srch != 0 {
        return 1;
    }
    return 0;
}

#[inline]
pub(crate) unsafe extern "C-unwind" fn restore_dst_buf(
    xd: *mut MACROBLOCKD,
    dst: BUFFER_SET,
    num_planes: i32,
) {
    let mut i: i32 = 0;
    while i < num_planes {
        (*xd).plane[i as usize].dst.buf = dst.plane[i as usize];
        (*xd).plane[i as usize].dst.stride = dst.stride[i as usize];
        i += 1;
    }
}

pub(crate) unsafe extern "C-unwind" fn select_tx_mode(
    cm: *const AV1_COMMON,
    tx_size_search_method: TX_SIZE_SEARCH_METHOD,
) -> TX_MODE {
    if (*cm).features.coded_lossless {
        return ONLY_4X4 as i32 as TX_MODE;
    }
    if tx_size_search_method as i32 == USE_LARGESTALL as i32 {
        return TX_MODE_LARGEST as i32 as TX_MODE;
    } else {
        if cfg!(debug_assertions) as i32 != 0
            && !(tx_size_search_method as i32 == USE_FULL_RD as i32
                || tx_size_search_method as i32 == USE_FAST_RD as i32)
        {
            crate::platform::ferrisma_assert_fail(
                b"tx_size_search_method == USE_FULL_RD || tx_size_search_method == USE_FAST_RD\0"
                    as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/rdopt_utils.h\0" as *const u8
                    as *const core::ffi::c_char,
                458 as u32,
                (::core::mem::transmute::<[u8; 15], [core::ffi::c_char; 15]>(*b"select_tx_mode\0"))
                    .as_ptr(),
            );
        } else {
        };
        return TX_MODE_SELECT as i32 as TX_MODE;
    };
}

#[inline]
pub(crate) unsafe extern "C-unwind" fn set_mode_eval_params(
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    mode_eval_type: MODE_EVAL_TYPE,
) {
    let cm: *const AV1_COMMON = &(*cpi).common;
    let sf: *const SPEED_FEATURES = &(*cpi).sf;
    let winner_mode_params: *const WinnerModeParams = &(*cpi).winner_mode_params;
    let txfm_params: *mut TxfmSearchParams = &raw mut (*x).txfm_search_params;
    (*txfm_params).use_qm_dist_metric =
        ((*cpi).oxcf.tune_cfg.dist_metric as u32 == AOM_DIST_METRIC_QM_PSNR as i32 as u32) as i32;
    match mode_eval_type as i32 {
        0 => {
            (*txfm_params).default_inter_tx_type_prob_thresh = i32::MAX;
            (*txfm_params).use_default_intra_tx_type = 0;
            (*txfm_params).use_derived_intra_tx_type_set = 0;
            (*txfm_params).skip_txfm_level =
                (*winner_mode_params).skip_txfm_level[DEFAULT_EVAL as i32 as usize];
            (*txfm_params).predict_dc_level =
                (*winner_mode_params).predict_dc_level[DEFAULT_EVAL as i32 as usize];
            set_tx_domain_dist_params(winner_mode_params, txfm_params, 0, 0);
            get_rd_opt_coeff_thresh(
                ((*winner_mode_params).coeff_opt_thresholds).as_ptr() as *const [u32; 2],
                txfm_params,
                0,
                0,
            );
            set_tx_size_search_method(cm, winner_mode_params, txfm_params, 0, 0);
            set_tx_type_prune(sf, txfm_params, 0, 0);
        }
        1 => {
            (*txfm_params).use_default_intra_tx_type =
                ((*cpi).sf.tx_sf.tx_type_search.fast_intra_tx_type_search == 2
                    || (*cpi).oxcf.txfm_cfg.use_intra_default_tx_only as i32 != 0)
                    as i32;
            (*txfm_params).use_derived_intra_tx_type_set =
                ((*cpi).sf.tx_sf.tx_type_search.fast_intra_tx_type_search == 1) as i32;
            (*txfm_params).default_inter_tx_type_prob_thresh = (*cpi)
                .sf
                .tx_sf
                .tx_type_search
                .fast_inter_tx_type_prob_thresh;
            (*txfm_params).skip_txfm_level =
                (*winner_mode_params).skip_txfm_level[MODE_EVAL as i32 as usize];
            (*txfm_params).predict_dc_level =
                (*winner_mode_params).predict_dc_level[MODE_EVAL as i32 as usize];
            set_tx_domain_dist_params(
                winner_mode_params,
                txfm_params,
                (*sf)
                    .winner_mode_sf
                    .enable_winner_mode_for_use_tx_domain_dist,
                0,
            );
            get_rd_opt_coeff_thresh(
                ((*winner_mode_params).coeff_opt_thresholds).as_ptr() as *const [u32; 2],
                txfm_params,
                (*sf).winner_mode_sf.enable_winner_mode_for_coeff_opt,
                0,
            );
            set_tx_size_search_method(
                cm,
                winner_mode_params,
                txfm_params,
                (*sf).winner_mode_sf.enable_winner_mode_for_tx_size_srch,
                0,
            );
            set_tx_type_prune(
                sf,
                txfm_params,
                (*sf).tx_sf.tx_type_search.winner_mode_tx_type_pruning,
                0,
            );
        }
        2 => {
            (*txfm_params).default_inter_tx_type_prob_thresh = i32::MAX;
            (*txfm_params).use_default_intra_tx_type = 0;
            (*txfm_params).use_derived_intra_tx_type_set = 0;
            (*txfm_params).skip_txfm_level =
                (*winner_mode_params).skip_txfm_level[WINNER_MODE_EVAL as i32 as usize];
            (*txfm_params).predict_dc_level =
                (*winner_mode_params).predict_dc_level[WINNER_MODE_EVAL as i32 as usize];
            set_tx_domain_dist_params(
                winner_mode_params,
                txfm_params,
                (*sf)
                    .winner_mode_sf
                    .enable_winner_mode_for_use_tx_domain_dist,
                1,
            );
            get_rd_opt_coeff_thresh(
                ((*winner_mode_params).coeff_opt_thresholds).as_ptr() as *const [u32; 2],
                txfm_params,
                (*sf).winner_mode_sf.enable_winner_mode_for_coeff_opt,
                1,
            );
            set_tx_size_search_method(
                cm,
                winner_mode_params,
                txfm_params,
                (*sf).winner_mode_sf.enable_winner_mode_for_tx_size_srch,
                1,
            );
            set_tx_type_prune(
                sf,
                txfm_params,
                (*sf).tx_sf.tx_type_search.winner_mode_tx_type_pruning,
                1,
            );
        }
        _ => {
            if cfg!(debug_assertions) as i32 != 0 && 0 == 0 {
                crate::platform::ferrisma_assert_fail(
                    b"0\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/rdopt_utils.h\0" as *const u8
                        as *const core::ffi::c_char,
                    700 as u32,
                    (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                        *b"set_mode_eval_params\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
        }
    }
    if (*txfm_params).mode_eval_type != mode_eval_type as i32 {
        reset_mb_rd_record((*x).txfm_search_info.mb_rd_record);
    }
    (*txfm_params).mode_eval_type = mode_eval_type as i32;
}

#[inline]
pub(crate) unsafe extern "C-unwind" fn set_tx_domain_dist_params(
    winner_mode_params: *const WinnerModeParams,
    txfm_params: *mut TxfmSearchParams,
    enable_winner_mode_for_tx_domain_dist: i32,
    is_winner_mode: i32,
) {
    if (*txfm_params).use_qm_dist_metric != 0 {
        (*txfm_params).use_transform_domain_distortion = 1 as u32;
        (*txfm_params).tx_domain_dist_threshold = 0 as u32;
        return;
    }
    if enable_winner_mode_for_tx_domain_dist == 0 {
        (*txfm_params).use_transform_domain_distortion =
            (*winner_mode_params).use_transform_domain_distortion[DEFAULT_EVAL as i32 as usize];
        (*txfm_params).tx_domain_dist_threshold =
            (*winner_mode_params).tx_domain_dist_threshold[DEFAULT_EVAL as i32 as usize];
        return;
    }
    if is_winner_mode != 0 {
        (*txfm_params).use_transform_domain_distortion =
            (*winner_mode_params).use_transform_domain_distortion[WINNER_MODE_EVAL as i32 as usize];
        (*txfm_params).tx_domain_dist_threshold =
            (*winner_mode_params).tx_domain_dist_threshold[WINNER_MODE_EVAL as i32 as usize];
    } else {
        (*txfm_params).use_transform_domain_distortion =
            (*winner_mode_params).use_transform_domain_distortion[MODE_EVAL as i32 as usize];
        (*txfm_params).tx_domain_dist_threshold =
            (*winner_mode_params).tx_domain_dist_threshold[MODE_EVAL as i32 as usize];
    };
}

#[inline]
pub(crate) unsafe extern "C-unwind" fn set_tx_size_search_method(
    cm: *const AV1_COMMON,
    winner_mode_params: *const WinnerModeParams,
    txfm_params: *mut TxfmSearchParams,
    enable_winner_mode_for_tx_size_srch: i32,
    is_winner_mode: i32,
) {
    (*txfm_params).tx_size_search_method =
        (*winner_mode_params).tx_size_search_methods[DEFAULT_EVAL as i32 as usize];
    if enable_winner_mode_for_tx_size_srch != 0 {
        if is_winner_mode != 0 {
            (*txfm_params).tx_size_search_method =
                (*winner_mode_params).tx_size_search_methods[WINNER_MODE_EVAL as i32 as usize];
        } else {
            (*txfm_params).tx_size_search_method =
                (*winner_mode_params).tx_size_search_methods[MODE_EVAL as i32 as usize];
        }
    }
    (*txfm_params).tx_mode_search_type = select_tx_mode(cm, (*txfm_params).tx_size_search_method);
}

#[inline]
pub(crate) unsafe extern "C-unwind" fn set_tx_type_prune(
    sf: *const SPEED_FEATURES,
    txfm_params: *mut TxfmSearchParams,
    winner_mode_tx_type_pruning: i32,
    is_winner_mode: i32,
) {
    (*txfm_params).prune_2d_txfm_mode = (*sf).tx_sf.tx_type_search.prune_2d_txfm_mode as i32;
    if winner_mode_tx_type_pruning == 0 {
        return;
    }
    let prune_mode: [[i32; 2]; 4] = [
        [TX_TYPE_PRUNE_3 as i32, TX_TYPE_PRUNE_0 as i32],
        [TX_TYPE_PRUNE_4 as i32, TX_TYPE_PRUNE_0 as i32],
        [TX_TYPE_PRUNE_5 as i32, TX_TYPE_PRUNE_2 as i32],
        [TX_TYPE_PRUNE_5 as i32, TX_TYPE_PRUNE_3 as i32],
    ];
    (*txfm_params).prune_2d_txfm_mode =
        prune_mode[(winner_mode_tx_type_pruning - 1) as usize][is_winner_mode as usize];
}

#[inline]
pub(crate) unsafe extern "C-unwind" fn store_cfl_required_rdo(
    cm: *const AV1_COMMON,
    x: *const MACROBLOCK,
) -> CFL_ALLOWED_TYPE {
    let xd: *const MACROBLOCKD = &(*x).e_mbd;
    if (*(*cm).seq_params).monochrome as i32 != 0 || !(*xd).is_chroma_ref {
        return CFL_DISALLOWED as i32 as CFL_ALLOWED_TYPE;
    }
    if !(*xd).is_chroma_ref {
        return CFL_ALLOWED as i32 as CFL_ALLOWED_TYPE;
    }
    return is_cfl_allowed(xd);
}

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
    let cm: *const AV1_COMMON = &(*cpi).common;
    let winner_mode_stats: *mut WinnerModeStats = (*x).winner_mode_stats;
    let mut mode_idx: i32 = 0;
    let is_palette_mode: i32 =
        ((*mbmi).palette_mode_info.palette_size[PLANE_TYPE_Y as i32 as usize] as i32 > 0) as i32;
    if multi_winner_mode_type == MULTI_WINNER_MODE_OFF as i32 {
        return;
    }
    if this_rd == i64::MAX as i64 {
        return;
    }
    if frame_is_intra_only(cm) == 0 && is_palette_mode != 0 {
        return;
    }
    let max_winner_mode_count: i32 = winner_mode_count_allowed[multi_winner_mode_type as usize];
    if cfg!(debug_assertions) as i32 != 0
        && !((*x).winner_mode_count >= 0 && (*x).winner_mode_count <= max_winner_mode_count)
    {
        crate::platform::ferrisma_assert_fail(
            b"x->winner_mode_count >= 0 && x->winner_mode_count <= max_winner_mode_count\0"
                as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/rdopt_utils.h\0" as *const u8 as *const core::ffi::c_char,
            804 as u32,
            (::core::mem::transmute::<[u8; 24], [core::ffi::c_char; 24]>(
                *b"store_winner_mode_stats\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if (*x).winner_mode_count != 0 {
        mode_idx = 0;
        while mode_idx < (*x).winner_mode_count {
            if (*winner_mode_stats.offset(mode_idx as isize)).rd > this_rd {
                break;
            }
            mode_idx += 1;
        }
        if mode_idx == max_winner_mode_count {
            return;
        } else if mode_idx < max_winner_mode_count - 1 {
            memmove(
                &raw mut *winner_mode_stats.offset((mode_idx + 1) as isize) as *mut WinnerModeStats
                    as *mut core::ffi::c_void,
                &raw mut *winner_mode_stats.offset(mode_idx as isize) as *mut WinnerModeStats
                    as *const core::ffi::c_void,
                ((max_winner_mode_count - mode_idx - 1) as usize)
                    .wrapping_mul(::core::mem::size_of::<WinnerModeStats>() as usize),
            );
        }
    }
    (*winner_mode_stats.offset(mode_idx as isize)).mbmi = *mbmi;
    (*winner_mode_stats.offset(mode_idx as isize)).rd = this_rd;
    (*winner_mode_stats.offset(mode_idx as isize)).mode_index = mode_index;
    if frame_is_intra_only(cm) == 0
        && !rd_cost.is_null()
        && !rd_cost_y.is_null()
        && !rd_cost_uv.is_null()
    {
        let xd: *const MACROBLOCKD = &raw mut (*x).e_mbd;
        let skip_ctx: i32 = av1_get_skip_txfm_context(xd) as i32;
        let is_intra_mode: i32 =
            ((av1_mode_defs[mode_index as usize].mode as i32) < INTRA_MODE_END as i32) as i32;
        let skip_txfm: i32 = ((*mbmi).skip_txfm as i32 != 0 && is_intra_mode == 0) as i32;
        (*winner_mode_stats.offset(mode_idx as isize)).rd_cost = *rd_cost;
        if txfm_search_done != 0 {
            let skip_rate: i32 = (*x).mode_costs.skip_txfm_cost[skip_ctx as usize]
                [((*rd_cost).skip_txfm as i32 != 0 || skip_txfm != 0) as i32 as usize];
            let scaled_skip_rate: i32 = increase_motion_mode_rate(cpi, mbmi, skip_rate) as i32;
            (*winner_mode_stats.offset(mode_idx as isize)).rate_y =
                (*rd_cost_y).rate + scaled_skip_rate;
            (*winner_mode_stats.offset(mode_idx as isize)).rate_uv = (*rd_cost_uv).rate;
        }
    }
    if !color_map.is_null() {
        let xd_0: *const MACROBLOCKD = &raw mut (*x).e_mbd;
        let mut block_width: i32 = 0;
        let mut block_height: i32 = 0;
        av1_get_block_dimensions(
            bsize,
            AOM_PLANE_Y,
            xd_0,
            &raw mut block_width,
            &raw mut block_height,
            0 as *mut i32,
            0 as *mut i32,
        );
        memcpy(
            ((*winner_mode_stats.offset(mode_idx as isize)).color_index_map).as_mut_ptr()
                as *mut core::ffi::c_void,
            color_map as *const core::ffi::c_void,
            ((block_width * block_height) as usize)
                .wrapping_mul(::core::mem::size_of::<u8>() as usize),
        );
    }
    (*x).winner_mode_count = if ((*x).winner_mode_count + 1) < max_winner_mode_count {
        (*x).winner_mode_count + 1
    } else {
        max_winner_mode_count
    };
}

#[inline]
pub(crate) unsafe extern "C-unwind" fn swap_dst_buf(
    xd: *mut MACROBLOCKD,
    dst_bufs: *mut *const BUFFER_SET,
    num_planes: i32,
) {
    let buf0: *const BUFFER_SET = *dst_bufs.offset(0);
    let fresh0 = &raw mut *dst_bufs.offset(0);
    *fresh0 = *dst_bufs.offset(1);
    let fresh1 = &raw mut *dst_bufs.offset(1);
    *fresh1 = buf0;
    restore_dst_buf(xd, **dst_bufs.offset(0), num_planes);
}
