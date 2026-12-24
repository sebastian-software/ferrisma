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

// Ported from upstream/aom/av1/common/mv.h: the tables that more than one module uses.

use crate::types::*;

pub(crate) static default_warp_params: WarpedMotionParams = {
    let init = WarpedMotionParams {
        wmmat: [
            0,
            0,
            1 << WARPEDMODEL_PREC_BITS,
            0,
            0,
            1 << WARPEDMODEL_PREC_BITS,
        ],
        alpha: 0,
        beta: 0,
        gamma: 0,
        delta: 0,
        wmtype: IDENTITY as i32 as TransformationType,
        invalid: 0,
    };
    init
};

pub(crate) static kZeroFullMv: FULLPEL_MV = {
    let init = fullpel_mv { row: 0, col: 0 };
    init
};

pub(crate) static kZeroMv: MV = {
    let init = mv { row: 0, col: 0 };
    init
};
