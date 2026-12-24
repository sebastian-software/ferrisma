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

use crate::aom_dsp::flow_estimation::flow_estimation::kIdentityParams;
use crate::aom_dsp::mathutils::TINY_NEAR_ZERO;
use crate::aom_mem::aom_mem::{aom_calloc, aom_free, aom_malloc};
use crate::platform::libm::{fabs, qsort, rint};
use crate::types::*;
use libc::{memcpy, memset};

#[derive(Copy, Clone)]
#[repr(C)]
pub struct RansacModelInfo {
    pub find_transformation: FindTransformationFunc,
    pub score_model: ScoreModelFunc,
    pub minpts: i32,
}
pub type ScoreModelFunc = Option<
    unsafe extern "C-unwind" fn(*const f64, *const Correspondence, i32, *mut RANSAC_MOTION) -> (),
>;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct RANSAC_MOTION {
    pub num_inliers: i32,
    pub sse: f64,
    pub inlier_indices: *mut i32,
}
pub type FindTransformationFunc =
    Option<unsafe extern "C-unwind" fn(*const Correspondence, *const i32, i32, *mut f64) -> bool>;
#[inline]
unsafe extern "C-unwind" fn linsolve(
    n: i32,
    A: *mut f64,
    stride: i32,
    b: *mut f64,
    x: *mut f64,
) -> i32 {
    let mut i: i32 = 0;
    let mut j: i32 = 0;
    let mut k: i32 = 0;
    let mut c: f64 = 0.;
    k = 0;
    while k < n - 1 {
        i = n - 1;
        while i > k {
            if fabs(*A.offset(((i - 1) * stride + k) as isize))
                < fabs(*A.offset((i * stride + k) as isize))
            {
                j = 0;
                while j < n {
                    c = *A.offset((i * stride + j) as isize);
                    *A.offset((i * stride + j) as isize) =
                        *A.offset(((i - 1) * stride + j) as isize);
                    *A.offset(((i - 1) * stride + j) as isize) = c;
                    j += 1;
                }
                c = *b.offset(i as isize);
                *b.offset(i as isize) = *b.offset((i - 1) as isize);
                *b.offset((i - 1) as isize) = c;
            }
            i -= 1;
        }
        i = k;
        while i < n - 1 {
            if fabs(*A.offset((k * stride + k) as isize)) < TINY_NEAR_ZERO {
                return 0;
            }
            c = *A.offset(((i + 1) * stride + k) as isize) / *A.offset((k * stride + k) as isize);
            j = 0;
            while j < n {
                *A.offset(((i + 1) * stride + j) as isize) -=
                    c * *A.offset((k * stride + j) as isize);
                j += 1;
            }
            *b.offset((i + 1) as isize) -= c * *b.offset(k as isize);
            i += 1;
        }
        k += 1;
    }
    i = n - 1;
    while i >= 0 {
        if fabs(*A.offset((i * stride + i) as isize)) < TINY_NEAR_ZERO {
            return 0;
        }
        c = 0 as f64;
        j = i + 1;
        while j <= n - 1 {
            c += *A.offset((i * stride + j) as isize) * *x.offset(j as isize);
            j += 1;
        }
        *x.offset(i as isize) = (*b.offset(i as isize) - c) / *A.offset((i * stride + i) as isize);
        i -= 1;
    }
    return 1;
}
#[inline]
unsafe extern "C-unwind" fn least_squares_init(mat: *mut f64, y: *mut f64, n: i32) {
    memset(
        mat as *mut core::ffi::c_void,
        0,
        ((n * n) as usize).wrapping_mul(::core::mem::size_of::<f64>() as usize),
    );
    memset(
        y as *mut core::ffi::c_void,
        0,
        (n as usize).wrapping_mul(::core::mem::size_of::<f64>() as usize),
    );
}
#[inline]
unsafe extern "C-unwind" fn least_squares_accumulate(
    mat: *mut f64,
    y: *mut f64,
    a: *const f64,
    b: f64,
    n: i32,
) {
    let mut i: i32 = 0;
    while i < n {
        let mut j: i32 = 0;
        while j < n {
            *mat.offset((i * n + j) as isize) += *a.offset(i as isize) * *a.offset(j as isize);
            j += 1;
        }
        i += 1;
    }
    let mut i_0: i32 = 0;
    while i_0 < n {
        *y.offset(i_0 as isize) += *a.offset(i_0 as isize) * b;
        i_0 += 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn least_squares_solve(
    mat: *mut f64,
    y: *mut f64,
    x: *mut f64,
    n: i32,
) -> i32 {
    return linsolve(n, mat, n, y, x);
}
#[inline]
unsafe extern "C-unwind" fn lcg_next(state: *mut u32) -> u32 {
    *state = (*state as u64)
        .wrapping_mul(1103515245 as u64)
        .wrapping_add(12345 as u64) as u32;
    return *state;
}
#[inline]
unsafe extern "C-unwind" fn lcg_randint(state: *mut u32, n: u32) -> u32 {
    let v: u64 = (lcg_next(state) as u64).wrapping_mul(n as u64) >> 32;
    return v as u32;
}
#[inline]
unsafe extern "C-unwind" fn lcg_pick(n: i32, k: i32, out: *mut i32, seed: *mut u32) {
    if cfg!(debug_assertions) as i32 != 0 && !(0 <= k && k <= n) {
        crate::platform::ferrisma_assert_fail(
            b"0 <= k && k <= n\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/random.h\0" as *const u8 as *const core::ffi::c_char,
            60 as u32,
            (::core::mem::transmute::<[u8; 9], [core::ffi::c_char; 9]>(*b"lcg_pick\0")).as_ptr(),
        );
    } else {
    };
    let mut i: i32 = 0;
    while i < k {
        let mut v: i32 = 0;
        '_resample: loop {
            v = lcg_randint(seed as *mut u32, n as u32) as i32;
            let mut j: i32 = 0;
            loop {
                if !(j < i) {
                    break '_resample;
                }
                if v == *out.offset(j as isize) {
                    break;
                }
                j += 1;
            }
        }
        *out.offset(i as isize) = v;
        i += 1;
    }
}
pub const MINPTS_MULTIPLIER: i32 = 5;
pub const INLIER_THRESHOLD: f64 = 1.25f64;
pub const INLIER_THRESHOLD_SQUARED: f64 = INLIER_THRESHOLD * INLIER_THRESHOLD;
pub const NUM_TRIALS: i32 = 20;
pub const NUM_REFINES: i32 = 5;
unsafe extern "C-unwind" fn score_affine(
    mat: *const f64,
    points: *const Correspondence,
    num_points: i32,
    model: *mut RANSAC_MOTION,
) {
    (*model).num_inliers = 0;
    (*model).sse = 0.0f64;
    let mut i: i32 = 0;
    while i < num_points {
        let x1: f64 = (*points.offset(i as isize)).x;
        let y1: f64 = (*points.offset(i as isize)).y;
        let x2: f64 = (*points.offset(i as isize)).rx;
        let y2: f64 = (*points.offset(i as isize)).ry;
        let proj_x: f64 = *mat.offset(2) * x1 + *mat.offset(3) * y1 + *mat.offset(0);
        let proj_y: f64 = *mat.offset(4) * x1 + *mat.offset(5) * y1 + *mat.offset(1);
        let dx: f64 = proj_x - x2;
        let dy: f64 = proj_y - y2;
        let sse: f64 = dx * dx + dy * dy;
        if sse < INLIER_THRESHOLD_SQUARED {
            let fresh0 = (*model).num_inliers;
            (*model).num_inliers = (*model).num_inliers + 1;
            *((*model).inlier_indices).offset(fresh0 as isize) = i;
            (*model).sse += sse;
        }
        i += 1;
    }
}
unsafe extern "C-unwind" fn find_rotzoom(
    points: *const Correspondence,
    indices: *const i32,
    num_indices: i32,
    params: *mut f64,
) -> bool {
    let n: i32 = 4;
    let mut mat: [f64; 16] = [0.; 16];
    let mut y: [f64; 4] = [0.; 4];
    let mut a: [f64; 4] = [0.; 4];
    let mut b: f64 = 0.;
    least_squares_init(mat.as_mut_ptr(), y.as_mut_ptr(), n);
    let mut i: i32 = 0;
    while i < num_indices {
        let index: i32 = *indices.offset(i as isize);
        let sx: f64 = (*points.offset(index as isize)).x;
        let sy: f64 = (*points.offset(index as isize)).y;
        let dx: f64 = (*points.offset(index as isize)).rx;
        let dy: f64 = (*points.offset(index as isize)).ry;
        a[0] = 1 as f64;
        a[1] = 0 as f64;
        a[2] = sx;
        a[3] = sy;
        b = dx;
        least_squares_accumulate(mat.as_mut_ptr(), y.as_mut_ptr(), a.as_mut_ptr(), b, n);
        a[0] = 0 as f64;
        a[1] = 1 as f64;
        a[2] = sy;
        a[3] = -sx;
        b = dy;
        least_squares_accumulate(mat.as_mut_ptr(), y.as_mut_ptr(), a.as_mut_ptr(), b, n);
        i += 1;
    }
    if least_squares_solve(mat.as_mut_ptr(), y.as_mut_ptr(), params, n) == 0 {
        return 0 != 0;
    }
    *params.offset(4) = -*params.offset(3);
    *params.offset(5) = *params.offset(2);
    return 1 != 0;
}
unsafe extern "C-unwind" fn find_affine(
    points: *const Correspondence,
    indices: *const i32,
    num_indices: i32,
    params: *mut f64,
) -> bool {
    let n: i32 = 3;
    let mut mat: [[f64; 9]; 2] = [[0.; 9]; 2];
    let mut y: [[f64; 3]; 2] = [[0.; 3]; 2];
    let mut x: [[f64; 3]; 2] = [[0.; 3]; 2];
    let mut a: [[f64; 3]; 2] = [[0.; 3]; 2];
    let mut b: [f64; 2] = [0.; 2];
    least_squares_init((mat[0]).as_mut_ptr(), (y[0]).as_mut_ptr(), n);
    least_squares_init((mat[1]).as_mut_ptr(), (y[1]).as_mut_ptr(), n);
    let mut i: i32 = 0;
    while i < num_indices {
        let index: i32 = *indices.offset(i as isize);
        let sx: f64 = (*points.offset(index as isize)).x;
        let sy: f64 = (*points.offset(index as isize)).y;
        let dx: f64 = (*points.offset(index as isize)).rx;
        let dy: f64 = (*points.offset(index as isize)).ry;
        a[0][0] = 1 as f64;
        a[0][1] = sx;
        a[0][2] = sy;
        b[0] = dx;
        least_squares_accumulate(
            (mat[0]).as_mut_ptr(),
            (y[0]).as_mut_ptr(),
            (a[0]).as_mut_ptr(),
            b[0],
            n,
        );
        a[1][0] = 1 as f64;
        a[1][1] = sx;
        a[1][2] = sy;
        b[1] = dy;
        least_squares_accumulate(
            (mat[1]).as_mut_ptr(),
            (y[1]).as_mut_ptr(),
            (a[1]).as_mut_ptr(),
            b[1],
            n,
        );
        i += 1;
    }
    if least_squares_solve(
        (mat[0]).as_mut_ptr(),
        (y[0]).as_mut_ptr(),
        (x[0]).as_mut_ptr(),
        n,
    ) == 0
    {
        return 0 != 0;
    }
    if least_squares_solve(
        (mat[1]).as_mut_ptr(),
        (y[1]).as_mut_ptr(),
        (x[1]).as_mut_ptr(),
        n,
    ) == 0
    {
        return 0 != 0;
    }
    *params.offset(0) = x[0][0];
    *params.offset(1) = x[1][0];
    *params.offset(2) = x[0][1];
    *params.offset(3) = x[0][2];
    *params.offset(4) = x[1][1];
    *params.offset(5) = x[1][2];
    return 1 != 0;
}
unsafe extern "C-unwind" fn compare_motions(
    arg_a: *const core::ffi::c_void,
    arg_b: *const core::ffi::c_void,
) -> i32 {
    let motion_a: *const RANSAC_MOTION = arg_a as *mut RANSAC_MOTION;
    let motion_b: *const RANSAC_MOTION = arg_b as *mut RANSAC_MOTION;
    if (*motion_a).num_inliers > (*motion_b).num_inliers {
        return -1;
    }
    if (*motion_a).num_inliers < (*motion_b).num_inliers {
        return 1;
    }
    if (*motion_a).sse < (*motion_b).sse {
        return -1;
    }
    if (*motion_a).sse > (*motion_b).sse {
        return 1;
    }
    return 0;
}
unsafe extern "C-unwind" fn is_better_motion(
    motion_a: *const RANSAC_MOTION,
    motion_b: *const RANSAC_MOTION,
) -> bool {
    return compare_motions(
        motion_a as *const core::ffi::c_void,
        motion_b as *const core::ffi::c_void,
    ) < 0;
}
unsafe extern "C-unwind" fn ransac_internal(
    matched_points: *const Correspondence,
    npoints: i32,
    motion_models: *mut MotionModel,
    num_desired_motions: i32,
    model_info: *const RansacModelInfo,
    mem_alloc_failed: *mut bool,
) -> bool {
    if cfg!(debug_assertions) as i32 != 0 && !(npoints >= 0) {
        crate::platform::ferrisma_assert_fail(
            b"npoints >= 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/flow_estimation/ransac.c\0" as *const u8
                as *const core::ffi::c_char,
            290 as u32,
            (::core::mem::transmute::<[u8; 16], [core::ffi::c_char; 16]>(*b"ransac_internal\0"))
                .as_ptr(),
        );
    } else {
    };
    let mut i: i32 = 0;
    let minpts: i32 = (*model_info).minpts;
    let mut ret_val: bool = 1 != 0;
    let mut seed: u32 = npoints as u32;
    let mut indices: [i32; 4] = [0; 4];
    let mut motions: *mut RANSAC_MOTION = 0 as *mut RANSAC_MOTION;
    let mut worst_kept_motion: *mut RANSAC_MOTION = 0 as *mut RANSAC_MOTION;
    let mut current_motion: RANSAC_MOTION = RANSAC_MOTION {
        num_inliers: 0,
        sse: 0.,
        inlier_indices: 0 as *mut i32,
    };
    let mut params_this_motion: [f64; 6] = [0.; 6];
    i = 0;
    while i < num_desired_motions {
        memcpy(
            ((*motion_models.offset(i as isize)).params).as_mut_ptr() as *mut core::ffi::c_void,
            kIdentityParams.as_ptr() as *const core::ffi::c_void,
            (MAX_PARAMDIM as usize).wrapping_mul(::core::mem::size_of::<f64>() as usize),
        );
        (*motion_models.offset(i as isize)).num_inliers = 0;
        i += 1;
    }
    if npoints < minpts * MINPTS_MULTIPLIER || npoints == 0 {
        return 0 != 0;
    }
    let min_inliers: i32 = if (0.1f64 * npoints as f64) as i32 > minpts {
        (0.1f64 * npoints as f64) as i32
    } else {
        minpts
    };
    motions = aom_calloc(
        num_desired_motions as usize,
        ::core::mem::size_of::<RANSAC_MOTION>() as usize,
    ) as *mut RANSAC_MOTION;
    let inlier_buffer: *mut i32 = aom_malloc(
        (::core::mem::size_of::<i32>() as usize)
            .wrapping_mul(npoints as usize)
            .wrapping_mul((num_desired_motions + 1) as usize),
    ) as *mut i32;
    if !(!motions.is_null() && !inlier_buffer.is_null()) {
        ret_val = 0 != 0;
        *mem_alloc_failed = 1 != 0;
    } else {
        worst_kept_motion = motions;
        i = 0;
        while i < num_desired_motions {
            let fresh1 = &raw mut (*motions.offset(i as isize)).inlier_indices;
            *fresh1 = inlier_buffer.offset((i * npoints) as isize);
            i += 1;
        }
        memset(
            &raw mut current_motion as *mut RANSAC_MOTION as *mut core::ffi::c_void,
            0,
            ::core::mem::size_of::<RANSAC_MOTION>() as usize,
        );
        current_motion.inlier_indices =
            inlier_buffer.offset((num_desired_motions * npoints) as isize);
        let mut trial_count: i32 = 0;
        while trial_count < NUM_TRIALS {
            lcg_pick(npoints, minpts, indices.as_mut_ptr(), &raw mut seed);
            if ((*model_info).find_transformation).expect("non-null function pointer")(
                matched_points,
                indices.as_mut_ptr(),
                minpts,
                params_this_motion.as_mut_ptr(),
            ) {
                ((*model_info).score_model).expect("non-null function pointer")(
                    params_this_motion.as_mut_ptr(),
                    matched_points,
                    npoints,
                    &raw mut current_motion,
                );
                if !(current_motion.num_inliers < min_inliers) {
                    if is_better_motion(&raw mut current_motion, worst_kept_motion) {
                        (*worst_kept_motion).num_inliers = current_motion.num_inliers;
                        (*worst_kept_motion).sse = current_motion.sse;
                        let tmp: *mut i32 = (*worst_kept_motion).inlier_indices;
                        (*worst_kept_motion).inlier_indices = current_motion.inlier_indices;
                        current_motion.inlier_indices = tmp;
                        i = 0;
                        while i < num_desired_motions {
                            if is_better_motion(
                                worst_kept_motion,
                                &raw mut *motions.offset(i as isize),
                            ) {
                                worst_kept_motion =
                                    &raw mut *motions.offset(i as isize) as *mut RANSAC_MOTION;
                            }
                            i += 1;
                        }
                    }
                }
            }
            trial_count += 1;
        }
        qsort(
            motions as *mut core::ffi::c_void,
            num_desired_motions as usize,
            ::core::mem::size_of::<RANSAC_MOTION>() as usize,
            Some(compare_motions),
        );
        i = 0;
        while i < num_desired_motions {
            if !((*motions.offset(i as isize)).num_inliers <= 0) {
                let mut bad_model: bool = 0 != 0;
                let mut refine_count: i32 = 0;
                while refine_count < NUM_REFINES {
                    let num_inliers: i32 = (*motions.offset(i as isize)).num_inliers;
                    if cfg!(debug_assertions) as i32 != 0 && !(num_inliers >= min_inliers) {
                        crate::platform::ferrisma_assert_fail(
                            b"num_inliers >= min_inliers\0" as *const u8
                                as *const core::ffi::c_char,
                            b"upstream/aom/aom_dsp/flow_estimation/ransac.c\0" as *const u8
                                as *const core::ffi::c_char,
                            416 as u32,
                            (::core::mem::transmute::<[u8; 16], [core::ffi::c_char; 16]>(
                                *b"ransac_internal\0",
                            ))
                            .as_ptr(),
                        );
                    } else {
                    };
                    if !((*model_info).find_transformation).expect("non-null function pointer")(
                        matched_points,
                        (*motions.offset(i as isize)).inlier_indices,
                        num_inliers,
                        params_this_motion.as_mut_ptr(),
                    ) {
                        bad_model = 1 != 0;
                        break;
                    } else {
                        ((*model_info).score_model).expect("non-null function pointer")(
                            params_this_motion.as_mut_ptr(),
                            matched_points,
                            npoints,
                            &raw mut current_motion,
                        );
                        if !(current_motion.num_inliers > (*motions.offset(i as isize)).num_inliers)
                        {
                            break;
                        }
                        (*motions.offset(i as isize)).num_inliers = current_motion.num_inliers;
                        (*motions.offset(i as isize)).sse = current_motion.sse;
                        let tmp_0: *mut i32 = (*motions.offset(i as isize)).inlier_indices;
                        let fresh2 = &raw mut (*motions.offset(i as isize)).inlier_indices;
                        *fresh2 = current_motion.inlier_indices;
                        current_motion.inlier_indices = tmp_0;
                        refine_count += 1;
                    }
                }
                if !bad_model {
                    memcpy(
                        ((*motion_models.offset(i as isize)).params).as_mut_ptr()
                            as *mut core::ffi::c_void,
                        params_this_motion.as_mut_ptr() as *const core::ffi::c_void,
                        (MAX_PARAMDIM as usize)
                            .wrapping_mul(::core::mem::size_of::<f64>() as usize),
                    );
                    let mut j: i32 = 0;
                    while j < (*motions.offset(i as isize)).num_inliers {
                        let index: i32 =
                            *((*motions.offset(i as isize)).inlier_indices).offset(j as isize);
                        let corr: *const Correspondence =
                            &*matched_points.offset(index as isize) as *const Correspondence;
                        *((*motion_models.offset(i as isize)).inliers)
                            .offset((2 * j + 0) as isize) = rint((*corr).x) as i32;
                        *((*motion_models.offset(i as isize)).inliers)
                            .offset((2 * j + 1) as isize) = rint((*corr).y) as i32;
                        j += 1;
                    }
                    (*motion_models.offset(i as isize)).num_inliers =
                        (*motions.offset(i as isize)).num_inliers;
                }
            }
            i += 1;
        }
    }
    aom_free(inlier_buffer as *mut core::ffi::c_void);
    aom_free(motions as *mut core::ffi::c_void);
    return ret_val;
}
static ransac_model_info: [RansacModelInfo; 4] = [
    {
        let init = RansacModelInfo {
            find_transformation: None,
            score_model: None,
            minpts: 0,
        };
        init
    },
    {
        let init = RansacModelInfo {
            find_transformation: None,
            score_model: None,
            minpts: 0,
        };
        init
    },
    {
        let init = RansacModelInfo {
            find_transformation: Some(find_rotzoom),
            score_model: Some(score_affine),
            minpts: 2,
        };
        init
    },
    {
        let init = RansacModelInfo {
            find_transformation: Some(find_affine),
            score_model: Some(score_affine),
            minpts: 3,
        };
        init
    },
];
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_ransac")]
pub unsafe extern "C-unwind" fn ransac(
    matched_points: *const Correspondence,
    npoints: i32,
    type_0: TransformationType,
    motion_models: *mut MotionModel,
    num_desired_motions: i32,
    mem_alloc_failed: *mut bool,
) -> bool {
    if cfg!(debug_assertions) as i32 != 0
        && !(type_0 as i32 > TRANSLATION as i32 && (type_0 as i32) < TRANS_TYPES as i32)
    {
        crate::platform::ferrisma_assert_fail(
            b"type > TRANSLATION && type < TRANS_TYPES\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/flow_estimation/ransac.c\0" as *const u8
                as *const core::ffi::c_char,
            497 as u32,
            (::core::mem::transmute::<[u8; 7], [core::ffi::c_char; 7]>(*b"ransac\0")).as_ptr(),
        );
    } else {
    };
    return ransac_internal(
        matched_points,
        npoints,
        motion_models,
        num_desired_motions,
        &*core::ptr::addr_of!(ransac_model_info)
            .cast::<RansacModelInfo>()
            .offset(type_0 as isize),
        mem_alloc_failed,
    );
}
