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

// Ported from upstream/aom/aom_dsp/flow_estimation/ransac.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::types::*;

pub const MINPTS_MULTIPLIER: i32 = 5;
pub const INLIER_THRESHOLD: f64 = 1.25f64;
pub const INLIER_THRESHOLD_SQUARED: f64 = INLIER_THRESHOLD * INLIER_THRESHOLD;
pub const NUM_TRIALS: i32 = 20;
pub const NUM_REFINES: i32 = 5;

#[forbid(unsafe_code)]
pub(crate) mod core {
    use ::core::cmp::Ordering;

    use crate::aom_dsp::mathutils::linsolve;
    use crate::av1::encoder::random::safe::lcg_next;
    use crate::platform::c_assert;
    use crate::types::{
        Correspondence, MotionModel, TransformationType, AFFINE, ROTZOOM, TRANSLATION, TRANS_TYPES,
    };

    use super::{INLIER_THRESHOLD_SQUARED, MINPTS_MULTIPLIER, NUM_REFINES, NUM_TRIALS};

    #[derive(Clone, Copy)]
    enum RansacKind {
        RotZoom,
        Affine,
    }

    impl RansacKind {
        #[inline]
        fn minpts(self) -> usize {
            match self {
                Self::RotZoom => 2,
                Self::Affine => 3,
            }
        }

        fn find_transformation(
            self,
            points: &[Correspondence],
            indices: &[i32],
            params: &mut [f64; 6],
        ) -> bool {
            match self {
                Self::RotZoom => find_rotzoom(points, indices, params),
                Self::Affine => find_affine(points, indices, params),
            }
        }
    }

    struct RansacMotion {
        num_inliers: usize,
        sse: f64,
        inlier_indices: Vec<i32>,
    }

    pub(super) struct SolvedMotion {
        pub params: [f64; 6],
        pub inliers: Vec<(i32, i32)>,
    }

    #[inline]
    fn least_squares_accumulate(mat: &mut [f64], y: &mut [f64], a: &[f64], b: f64) {
        let n = a.len();
        for i in 0..n {
            for j in 0..n {
                mat[i * n + j] += a[i] * a[j];
            }
        }
        for i in 0..n {
            y[i] += a[i] * b;
        }
    }

    #[inline]
    fn lcg_randint(state: &mut u32, n: u32) -> u32 {
        (((lcg_next(state) as u64).wrapping_mul(n as u64)) >> 32) as u32
    }

    #[inline]
    fn lcg_pick(n: usize, k: usize, out: &mut [i32], seed: &mut u32) {
        c_assert!(
            k <= n,
            c"0 <= k && k <= n",
            c"upstream/aom/av1/encoder/random.h",
            60,
            c"lcg_pick"
        );
        for i in 0..k {
            let v = loop {
                let candidate = lcg_randint(seed, n as u32) as i32;
                if !out[..i].contains(&candidate) {
                    break candidate;
                }
            };
            out[i] = v;
        }
    }

    fn score_affine(mat: &[f64; 6], points: &[Correspondence], model: &mut RansacMotion) {
        model.num_inliers = 0;
        model.sse = 0.0f64;
        for (i, pt) in points.iter().enumerate() {
            let x1 = pt.x;
            let y1 = pt.y;
            let x2 = pt.rx;
            let y2 = pt.ry;
            let proj_x = mat[2] * x1 + mat[3] * y1 + mat[0];
            let proj_y = mat[4] * x1 + mat[5] * y1 + mat[1];
            let dx = proj_x - x2;
            let dy = proj_y - y2;
            let sse = dx * dx + dy * dy;
            if sse < INLIER_THRESHOLD_SQUARED {
                model.inlier_indices[model.num_inliers] = i as i32;
                model.num_inliers += 1;
                model.sse += sse;
            }
        }
    }

    fn find_rotzoom(points: &[Correspondence], indices: &[i32], params: &mut [f64; 6]) -> bool {
        let mut mat = [0.0f64; 16];
        let mut y = [0.0f64; 4];
        for &index in indices {
            let pt = points[index as usize];
            let a_x = [1.0f64, 0.0f64, pt.x, pt.y];
            least_squares_accumulate(&mut mat, &mut y, &a_x, pt.rx);
            let a_y = [0.0f64, 1.0f64, pt.y, -pt.x];
            least_squares_accumulate(&mut mat, &mut y, &a_y, pt.ry);
        }
        if linsolve(4, &mut mat, 4, &mut y, &mut params[..4]) == 0 {
            return false;
        }
        params[4] = -params[3];
        params[5] = params[2];
        true
    }

    fn find_affine(points: &[Correspondence], indices: &[i32], params: &mut [f64; 6]) -> bool {
        let mut mat0 = [0.0f64; 9];
        let mut mat1 = [0.0f64; 9];
        let mut y0 = [0.0f64; 3];
        let mut y1 = [0.0f64; 3];
        let mut x0 = [0.0f64; 3];
        let mut x1 = [0.0f64; 3];
        for &index in indices {
            let pt = points[index as usize];
            let a = [1.0f64, pt.x, pt.y];
            least_squares_accumulate(&mut mat0, &mut y0, &a, pt.rx);
            least_squares_accumulate(&mut mat1, &mut y1, &a, pt.ry);
        }
        if linsolve(3, &mut mat0, 3, &mut y0, &mut x0) == 0 {
            return false;
        }
        if linsolve(3, &mut mat1, 3, &mut y1, &mut x1) == 0 {
            return false;
        }
        params[0] = x0[0];
        params[1] = x1[0];
        params[2] = x0[1];
        params[3] = x0[2];
        params[4] = x1[1];
        params[5] = x1[2];
        true
    }

    #[inline]
    fn compare_motions(a: &RansacMotion, b: &RansacMotion) -> Ordering {
        if a.num_inliers > b.num_inliers {
            return Ordering::Less;
        }
        if a.num_inliers < b.num_inliers {
            return Ordering::Greater;
        }
        if a.sse < b.sse {
            return Ordering::Less;
        }
        if a.sse > b.sse {
            return Ordering::Greater;
        }
        Ordering::Equal
    }

    #[inline]
    fn is_better_motion(a: &RansacMotion, b: &RansacMotion) -> bool {
        compare_motions(a, b) == Ordering::Less
    }

    fn alloc_vec_zeroed<T: Copy + Default>(len: usize) -> Option<Vec<T>> {
        if crate::platform::faults::fails() {
            return None;
        }
        let mut v = Vec::new();
        v.try_reserve_exact(len).ok()?;
        v.resize(len, T::default());
        Some(v)
    }

    /// Runs RANSAC model estimation for `ROTZOOM` or `AFFINE`.
    ///
    /// Returns:
    /// - `Err(())` if scratch allocation failed (`mem_alloc_failed = true`)
    /// - `Ok(None)` if `matched_points` has too few points
    /// - `Ok(Some(models))` with `num_desired_motions` optional solved models
    ///   (matching upstream: `None` entries retain identity params and 0 inliers).
    pub(super) fn ransac_core(
        matched_points: &[Correspondence],
        model_type: TransformationType,
        num_desired_motions: usize,
    ) -> Result<Option<Vec<Option<SolvedMotion>>>, ()> {
        c_assert!(
            model_type as u32 > TRANSLATION && (model_type as u32) < TRANS_TYPES,
            c"type > TRANSLATION && type < TRANS_TYPES",
            c"upstream/aom/aom_dsp/flow_estimation/ransac.c",
            497,
            c"ransac"
        );
        let kind = match model_type as u32 {
            ROTZOOM => RansacKind::RotZoom,
            AFFINE => RansacKind::Affine,
            _ => return Ok(None),
        };
        let npoints = matched_points.len();
        let minpts = kind.minpts();
        if npoints < minpts * (MINPTS_MULTIPLIER as usize) || npoints == 0 {
            return Ok(None);
        }

        let min_inliers = ((0.1f64 * npoints as f64) as usize).max(minpts);

        // Preserve upstream's two fallible allocations for fault-injection parity.
        if crate::platform::faults::fails() {
            return Err(());
        }
        let mut motions = Vec::new();
        motions
            .try_reserve_exact(num_desired_motions)
            .map_err(|_| ())?;
        if crate::platform::faults::fails() {
            return Err(());
        }
        for _ in 0..num_desired_motions {
            let mut buf = Vec::new();
            buf.try_reserve_exact(npoints).map_err(|_| ())?;
            buf.resize(npoints, 0i32);
            motions.push(RansacMotion {
                num_inliers: 0,
                sse: 0.0f64,
                inlier_indices: buf,
            });
        }
        let mut current_motion = RansacMotion {
            num_inliers: 0,
            sse: 0.0f64,
            inlier_indices: alloc_vec_zeroed::<i32>(npoints).ok_or(())?,
        };

        let mut seed = npoints as u32;
        let mut indices = [0i32; 4];
        let mut params_this_motion = [0.0f64; 6];
        let mut worst_idx = 0usize;

        for _ in 0..NUM_TRIALS {
            lcg_pick(npoints, minpts, &mut indices, &mut seed);
            if kind.find_transformation(matched_points, &indices[..minpts], &mut params_this_motion)
            {
                score_affine(&params_this_motion, matched_points, &mut current_motion);
                if current_motion.num_inliers >= min_inliers
                    && num_desired_motions > 0
                    && is_better_motion(&current_motion, &motions[worst_idx])
                {
                    motions[worst_idx].num_inliers = current_motion.num_inliers;
                    motions[worst_idx].sse = current_motion.sse;
                    ::core::mem::swap(
                        &mut motions[worst_idx].inlier_indices,
                        &mut current_motion.inlier_indices,
                    );
                    for i in 0..num_desired_motions {
                        if is_better_motion(&motions[worst_idx], &motions[i]) {
                            worst_idx = i;
                        }
                    }
                }
            }
        }

        motions.sort_by(compare_motions);

        let mut results = Vec::new();
        results
            .try_reserve_exact(num_desired_motions)
            .map_err(|_| ())?;

        for motion in &mut motions {
            if motion.num_inliers == 0 {
                results.push(None);
                continue;
            }
            let mut bad_model = false;
            for _ in 0..NUM_REFINES {
                let num_inliers = motion.num_inliers;
                c_assert!(
                    num_inliers >= min_inliers,
                    c"num_inliers >= min_inliers",
                    c"upstream/aom/aom_dsp/flow_estimation/ransac.c",
                    416,
                    c"ransac_internal"
                );
                if !kind.find_transformation(
                    matched_points,
                    &motion.inlier_indices[..num_inliers],
                    &mut params_this_motion,
                ) {
                    bad_model = true;
                    break;
                }
                score_affine(&params_this_motion, matched_points, &mut current_motion);
                if current_motion.num_inliers <= motion.num_inliers {
                    break;
                }
                motion.num_inliers = current_motion.num_inliers;
                motion.sse = current_motion.sse;
                ::core::mem::swap(
                    &mut motion.inlier_indices,
                    &mut current_motion.inlier_indices,
                );
            }
            if !bad_model {
                let mut inliers = Vec::new();
                inliers
                    .try_reserve_exact(motion.num_inliers)
                    .map_err(|_| ())?;
                for &idx in &motion.inlier_indices[..motion.num_inliers] {
                    let corr = matched_points[idx as usize];
                    inliers.push((
                        corr.x.round_ties_even() as i32,
                        corr.y.round_ties_even() as i32,
                    ));
                }
                results.push(Some(SolvedMotion {
                    params: params_this_motion,
                    inliers,
                }));
            } else {
                results.push(None);
            }
        }

        Ok(Some(results))
    }
    pub(super) fn run_ransac(
        matched_points: &[Correspondence],
        npoints: i32,
        type_0: TransformationType,
        models: &mut [MotionModel],
        mem_alloc_failed: &mut bool,
    ) -> Option<Vec<Option<SolvedMotion>>> {
        c_assert!(
            npoints >= 0,
            c"npoints >= 0",
            c"upstream/aom/aom_dsp/flow_estimation/ransac.c",
            290,
            c"ransac_internal"
        );
        for m in models.iter_mut() {
            m.params = crate::aom_dsp::flow_estimation::flow_estimation::kIdentityParams;
            m.num_inliers = 0;
        }
        match ransac_core(matched_points, type_0, models.len()) {
            Err(()) => {
                *mem_alloc_failed = true;
                None
            }
            Ok(None) => None,
            Ok(Some(solved)) => Some(solved),
        }
    }

    #[inline]
    pub(super) fn write_inliers(out: &mut [::core::mem::MaybeUninit<i32>], inliers: &[(i32, i32)]) {
        for (j, &(ix, iy)) in inliers.iter().enumerate() {
            out[2 * j].write(ix);
            out[2 * j + 1].write(iy);
        }
    }
    pub(super) fn apply_models<F>(
        models: &mut [MotionModel],
        solved: &[Option<SolvedMotion>],
        mut write_inliers_raw: F,
    ) where
        F: FnMut(*mut i32, &[(i32, i32)]),
    {
        for (dst, m) in models.iter_mut().zip(solved) {
            if let Some(m) = m {
                dst.params = m.params;
                dst.num_inliers = m.inliers.len() as i32;
                if !m.inliers.is_empty() {
                    write_inliers_raw(dst.inliers, &m.inliers);
                }
            }
        }
    }
}

use ::core::slice::{from_raw_parts as sl, from_raw_parts_mut as slm};

// SAFETY: caller guarantees `npoints >= 0`, `num_desired_motions >= 0`,
// `matched_points` points to `npoints` readable `Correspondence` entries (when
// `npoints > 0`), `motion_models` points to `num_desired_motions` writable
// `MotionModel` entries whose `inliers` pointers have space for at least
// `2 * npoints` `i32`s, and `mem_alloc_failed` is valid for writes.
pub unsafe extern "C-unwind" fn ransac(
    pts: *const Correspondence,
    n: i32,
    ty: TransformationType,
    mm: *mut MotionModel,
    nm: i32,
    oom: *mut bool,
) -> bool {
    let models = (nm > 0).then(|| slm(mm, nm as usize)).unwrap_or(&mut []);
    let corrs = (n > 0).then(|| sl(pts, n as usize)).unwrap_or(&[]);
    let Some(s) = core::run_ransac(corrs, n, ty, models, &mut *oom) else {
        return false;
    };
    core::apply_models(models, &s, |p, i| {
        core::write_inliers(slm(p.cast(), 2 * i.len()), i)
    });
    true
}

#[cfg(test)]
mod tests {
    use ::core::mem::MaybeUninit;

    use super::*;

    #[test]
    fn ransac_recovers_rotzoom_and_affine_transforms() {
        let mut pts = Vec::new();
        // True transform: rx = 1.02 * x - 0.03 * y + 4.5, ry = 0.03 * x + 1.02 * y - 2.25
        for iy in 0..5 {
            for ix in 0..5 {
                let x = (ix * 20 + 10) as f64;
                let y = (iy * 20 + 10) as f64;
                pts.push(Correspondence {
                    x,
                    y,
                    rx: 1.02 * x - 0.03 * y + 4.5,
                    ry: 0.03 * x + 1.02 * y - 2.25,
                });
            }
        }
        // Add two outliers.
        pts[3].rx += 50.0;
        pts[17].ry -= 40.0;

        for trans_type in [ROTZOOM as TransformationType, AFFINE as TransformationType] {
            let mut inliers = vec![MaybeUninit::<i32>::uninit(); 2 * pts.len()];
            let mut model = MotionModel {
                params: [0.0; 6],
                inliers: inliers.as_mut_ptr().cast::<i32>(),
                num_inliers: 0,
            };
            let mut mem_failed = false;
            // SAFETY: valid buffers with uninitialized `inliers` storage.
            let ok = unsafe {
                ransac(
                    pts.as_ptr(),
                    pts.len() as i32,
                    trans_type,
                    &raw mut model,
                    1,
                    &raw mut mem_failed,
                )
            };
            assert!(ok);
            assert!(!mem_failed);
            assert_eq!(model.num_inliers, 23);
            assert!((model.params[0] - 4.5).abs() < 1e-6);
            assert!((model.params[1] - (-2.25)).abs() < 1e-6);
            assert!((model.params[2] - 1.02).abs() < 1e-6);
            assert!((model.params[3] - (-0.03)).abs() < 1e-6);
            assert!((model.params[4] - 0.03).abs() < 1e-6);
            assert!((model.params[5] - 1.02).abs() < 1e-6);
        }
    }
}
