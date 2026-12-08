// Copyright (c) the JPEG XL Project Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license in LICENSE.

//! `FindDotDictionary` from lib/jxl/enc_dot_dictionary.{h,cc}.

use super::base::data_parallel::ThreadPool;
use super::base::override_option::apply_override;
use super::base::rect::Rect;
use super::base::status::StatusOr;
use super::chroma_from_luma::ColorCorrelation;
use super::enc_detect_dots::{EllipseQuantParams, GaussianDetectParams, detect_gaussian_ellipses};
use super::enc_params::{CompressParams, MIN_BUTTERAUGLI_FOR_DOTS};
use super::enc_patch_dictionary::PatchInfo;
use super::image::Image3F;

const ELLIPSE_POS_Q: usize = 2;
const ELLIPSE_MIN_SIGMA: f64 = 0.1;
const ELLIPSE_MAX_SIGMA: f64 = 3.1;
const ELLIPSE_SIGMA_Q: usize = 16;
const ELLIPSE_ANGLE_Q: usize = 8;
const ELLIPSE_MIN_INTENSITY: [f64; 3] = [-0.05, 0.0, -0.5];
const ELLIPSE_MAX_INTENSITY: [f64; 3] = [0.05, 1.0, 0.4];
const ELLIPSE_INTENSITY_Q: [usize; 3] = [10, 36, 10];

pub fn find_dot_dictionary(
    cparams: &CompressParams<'_>,
    opsin: &Image3F,
    rect: Rect,
    color_correlation: &ColorCorrelation,
    pool: Option<&ThreadPool>,
) -> StatusOr<Vec<PatchInfo>> {
    if apply_override(
        cparams.dots,
        cparams.butteraugli_distance >= MIN_BUTTERAUGLI_FOR_DOTS,
    ) {
        let ellipse_params = GaussianDetectParams {
            t_high: 0.04,
            t_low: 0.02,
            max_win_size: 5,
            max_l2_loss: 0.005,
            max_custom_loss: 300.0,
            min_intensity: 0.12,
            max_dist_mean_mode: 1.0,
            max_neg_pixels: 0,
            min_score: 12,
            max_cc: 100,
            perc_cc: 100,
        };
        let q_params = EllipseQuantParams {
            xsize: rect.xsize(),
            ysize: rect.ysize(),
            q_position: ELLIPSE_POS_Q,
            min_sigma: ELLIPSE_MIN_SIGMA,
            max_sigma: ELLIPSE_MAX_SIGMA,
            q_sigma: ELLIPSE_SIGMA_Q,
            q_angle: ELLIPSE_ANGLE_Q,
            min_intensity: ELLIPSE_MIN_INTENSITY,
            max_intensity: ELLIPSE_MAX_INTENSITY,
            q_intensity: ELLIPSE_INTENSITY_Q,
            subtract_quantized: ELLIPSE_POS_Q <= 5,
            ytox: color_correlation.y_to_x_ratio(0),
            ytob: color_correlation.y_to_b_ratio(0),
        };
        return detect_gaussian_ellipses(opsin, rect, &ellipse_params, &q_params, pool);
    }
    Ok(Vec::new())
}
