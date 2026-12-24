// Copyright © 2018-2024, VideoLAN and dav1d authors
// Copyright © 2018-2024, Two Orioles, LLC
// All rights reserved. BSD-2-Clause; see LICENSES/ in this crate.

//! The types of the original's headers that depend on the bit depth, for 10 and 12 bits
//! per component.

use crate::types::*;

// ---- include/common/bitdepth.h ----

pub const BITDEPTH: i32 = 16;

pub type pixel = u16;

pub type coef = i32;

// ---- src/cdef.h ----

pub type const_left_pixel_row_2px = *const [pixel; 2];

pub type cdef_fn = Option<
    unsafe extern "C" fn(
        *mut pixel,
        isize,
        const_left_pixel_row_2px,
        *const pixel,
        *const pixel,
        i32,
        i32,
        i32,
        i32,
        CdefEdgeFlags,
        i32,
    ) -> (),
>;

pub type cdef_dir_fn = Option<unsafe extern "C" fn(*const pixel, isize, *mut u32, i32) -> i32>;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct Dav1dCdefDSPContext {
    pub dir: cdef_dir_fn,
    pub fb: [cdef_fn; 3],
}

// ---- src/filmgrain.h ----

pub type entry = i16;

pub type generate_grain_y_fn =
    Option<unsafe extern "C" fn(*mut [entry; 82], *const Dav1dFilmGrainData, i32) -> ()>;

pub type generate_grain_uv_fn = Option<
    unsafe extern "C" fn(
        *mut [entry; 82],
        *const [entry; 82],
        *const Dav1dFilmGrainData,
        isize,
        i32,
    ) -> (),
>;

pub type fgy_32x32xn_fn = Option<
    unsafe extern "C" fn(
        *mut pixel,
        *const pixel,
        isize,
        *const Dav1dFilmGrainData,
        usize,
        *const u8,
        *const [entry; 82],
        i32,
        i32,
        i32,
    ) -> (),
>;

pub type fguv_32x32xn_fn = Option<
    unsafe extern "C" fn(
        *mut pixel,
        *const pixel,
        isize,
        *const Dav1dFilmGrainData,
        usize,
        *const u8,
        *const [entry; 82],
        i32,
        i32,
        *const pixel,
        isize,
        i32,
        i32,
        i32,
    ) -> (),
>;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct Dav1dFilmGrainDSPContext {
    pub generate_grain_y: generate_grain_y_fn,
    pub generate_grain_uv: [generate_grain_uv_fn; 3],
    pub fgy_32x32xn: fgy_32x32xn_fn,
    pub fguv_32x32xn: [fguv_32x32xn_fn; 3],
}

// ---- src/internal.h ----

#[derive(Copy, Clone)]
#[repr(C)]
pub struct Dav1dDSPContext {
    pub fg: Dav1dFilmGrainDSPContext,
    pub ipred: Dav1dIntraPredDSPContext,
    pub mc: Dav1dMCDSPContext,
    pub itx: Dav1dInvTxfmDSPContext,
    pub lf: Dav1dLoopFilterDSPContext,
    pub cdef: Dav1dCdefDSPContext,
    pub lr: Dav1dLoopRestorationDSPContext,
}

// ---- src/ipred.h ----

pub type angular_ipred_fn = Option<
    unsafe extern "C" fn(*mut pixel, isize, *const pixel, i32, i32, i32, i32, i32, i32) -> (),
>;

pub type cfl_ac_fn =
    Option<unsafe extern "C" fn(*mut i16, *const pixel, isize, i32, i32, i32, i32) -> ()>;

pub type cfl_pred_fn = Option<
    unsafe extern "C" fn(*mut pixel, isize, *const pixel, i32, i32, *const i16, i32, i32) -> (),
>;

pub type pal_pred_fn =
    Option<unsafe extern "C" fn(*mut pixel, isize, *const pixel, *const u8, i32, i32) -> ()>;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct Dav1dIntraPredDSPContext {
    pub intra_pred: [angular_ipred_fn; 14],
    pub cfl_ac: [cfl_ac_fn; 3],
    pub cfl_pred: [cfl_pred_fn; 6],
    pub pal_pred: pal_pred_fn,
}

// ---- src/itx.h ----

pub type itxfm_fn = Option<unsafe extern "C" fn(*mut pixel, isize, *mut coef, i32, i32) -> ()>;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct Dav1dInvTxfmDSPContext {
    pub itxfm_add: [[itxfm_fn; 17]; 19],
}

// ---- src/loopfilter.h ----

pub type loopfilter_sb_fn = Option<
    unsafe extern "C" fn(
        *mut pixel,
        isize,
        *const u32,
        *const [u8; 4],
        isize,
        *const Av1FilterLUT,
        i32,
        i32,
    ) -> (),
>;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct Dav1dLoopFilterDSPContext {
    pub loop_filter_sb: [[loopfilter_sb_fn; 2]; 2],
}

// ---- src/looprestoration.h ----

pub type const_left_pixel_row = *const [pixel; 4];

pub type looprestorationfilter_fn = Option<
    unsafe extern "C" fn(
        *mut pixel,
        isize,
        const_left_pixel_row,
        *const pixel,
        i32,
        i32,
        *const LooprestorationParams,
        LrEdgeFlags,
        i32,
    ) -> (),
>;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct Dav1dLoopRestorationDSPContext {
    pub wiener: [looprestorationfilter_fn; 2],
    pub sgr: [looprestorationfilter_fn; 3],
}

// ---- src/mc.h ----

pub type mc_fn = Option<
    unsafe extern "C" fn(*mut pixel, isize, *const pixel, isize, i32, i32, i32, i32, i32) -> (),
>;

pub type mc_scaled_fn = Option<
    unsafe extern "C" fn(
        *mut pixel,
        isize,
        *const pixel,
        isize,
        i32,
        i32,
        i32,
        i32,
        i32,
        i32,
        i32,
    ) -> (),
>;

pub type warp8x8_fn = Option<
    unsafe extern "C" fn(*mut pixel, isize, *const pixel, isize, *const i16, i32, i32, i32) -> (),
>;

pub type mct_fn =
    Option<unsafe extern "C" fn(*mut i16, *const pixel, isize, i32, i32, i32, i32, i32) -> ()>;

pub type mct_scaled_fn = Option<
    unsafe extern "C" fn(*mut i16, *const pixel, isize, i32, i32, i32, i32, i32, i32, i32) -> (),
>;

pub type warp8x8t_fn = Option<
    unsafe extern "C" fn(*mut i16, isize, *const pixel, isize, *const i16, i32, i32, i32) -> (),
>;

pub type avg_fn =
    Option<unsafe extern "C" fn(*mut pixel, isize, *const i16, *const i16, i32, i32, i32) -> ()>;

pub type w_avg_fn = Option<
    unsafe extern "C" fn(*mut pixel, isize, *const i16, *const i16, i32, i32, i32, i32) -> (),
>;

pub type mask_fn = Option<
    unsafe extern "C" fn(*mut pixel, isize, *const i16, *const i16, i32, i32, *const u8, i32) -> (),
>;

pub type w_mask_fn = Option<
    unsafe extern "C" fn(
        *mut pixel,
        isize,
        *const i16,
        *const i16,
        i32,
        i32,
        *mut u8,
        i32,
        i32,
    ) -> (),
>;

pub type blend_fn =
    Option<unsafe extern "C" fn(*mut pixel, isize, *const pixel, i32, i32, *const u8) -> ()>;

pub type blend_dir_fn =
    Option<unsafe extern "C" fn(*mut pixel, isize, *const pixel, i32, i32) -> ()>;

pub type emu_edge_fn = Option<
    unsafe extern "C" fn(
        isize,
        isize,
        isize,
        isize,
        isize,
        isize,
        *mut pixel,
        isize,
        *const pixel,
        isize,
    ) -> (),
>;

pub type resize_fn = Option<
    unsafe extern "C" fn(
        *mut pixel,
        isize,
        *const pixel,
        isize,
        i32,
        i32,
        i32,
        i32,
        i32,
        i32,
    ) -> (),
>;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct Dav1dMCDSPContext {
    pub mc: [mc_fn; 10],
    pub mc_scaled: [mc_scaled_fn; 10],
    pub mct: [mct_fn; 10],
    pub mct_scaled: [mct_scaled_fn; 10],
    pub avg: avg_fn,
    pub w_avg: w_avg_fn,
    pub mask: mask_fn,
    pub w_mask: [w_mask_fn; 3],
    pub blend: blend_fn,
    pub blend_v: blend_dir_fn,
    pub blend_h: blend_dir_fn,
    pub warp8x8: warp8x8_fn,
    pub warp8x8t: warp8x8t_fn,
    pub emu_edge: emu_edge_fn,
    pub resize: resize_fn,
}
