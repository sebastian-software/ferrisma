//! Per-function golden cases for the five convolution oracle suites in
//! `tools/check_aom_oracles.py`:
//! - `convolution`: `av1_convolve_x_sr_c`, `av1_highbd_convolve_x_sr_c`,
//!   `av1_convolve_y_sr_c`, `av1_highbd_convolve_y_sr_c`,
//!   `aom_convolve_copy_c`, `aom_highbd_convolve_copy_c`
//! - `intrabc`: `av1_convolve_{x,y,2d}_sr_intrabc_c`,
//!   `av1_highbd_convolve_{x,y,2d}_sr_intrabc_c`
//! - `convolution-2d`: `av1_convolve_2d_sr_c`, `av1_highbd_convolve_2d_sr_c`
//! - `compound`: `av1_dist_wtd_convolve_{x,y,2d_copy,2d}_c`,
//!   `av1_highbd_dist_wtd_convolve_{x,y,2d_copy,2d}_c`
//! - `scaled-convolution`: `aom_scaled_2d_c`

use aom::av1__common__convolve::{
    ConvolveParams, InterpFilterParams, BILINEAR, EIGHTTAP_REGULAR, EIGHTTAP_SMOOTH,
    MULTITAP_SHARP,
};

use super::acm_random::ACMRandom;
use super::{GoldenRecorder, Sha256};

const FILTER_BITS: i32 = 7;
const ROUND0_BITS: i32 = 3;
const COMPOUND_ROUND1_BITS: i32 = 7;

// Filter kernel tables copied verbatim from upstream/aom/av1/common/filter.h.
#[rustfmt::skip]
static AV1_BILINEAR_FILTERS: [[i16; 8]; 16] = [
    [0, 0, 0, 128, 0, 0, 0, 0],  [0, 0, 0, 120, 8, 0, 0, 0],
    [0, 0, 0, 112, 16, 0, 0, 0], [0, 0, 0, 104, 24, 0, 0, 0],
    [0, 0, 0, 96, 32, 0, 0, 0],  [0, 0, 0, 88, 40, 0, 0, 0],
    [0, 0, 0, 80, 48, 0, 0, 0],  [0, 0, 0, 72, 56, 0, 0, 0],
    [0, 0, 0, 64, 64, 0, 0, 0],  [0, 0, 0, 56, 72, 0, 0, 0],
    [0, 0, 0, 48, 80, 0, 0, 0],  [0, 0, 0, 40, 88, 0, 0, 0],
    [0, 0, 0, 32, 96, 0, 0, 0],  [0, 0, 0, 24, 104, 0, 0, 0],
    [0, 0, 0, 16, 112, 0, 0, 0], [0, 0, 0, 8, 120, 0, 0, 0],
];

#[rustfmt::skip]
static AV1_SUB_PEL_FILTERS_8: [[i16; 8]; 16] = [
    [0, 0, 0, 128, 0, 0, 0, 0],      [0, 2, -6, 126, 8, -2, 0, 0],
    [0, 2, -10, 122, 18, -4, 0, 0],  [0, 2, -12, 116, 28, -8, 2, 0],
    [0, 2, -14, 110, 38, -10, 2, 0], [0, 2, -14, 102, 48, -12, 2, 0],
    [0, 2, -16, 94, 58, -12, 2, 0],  [0, 2, -14, 84, 66, -12, 2, 0],
    [0, 2, -14, 76, 76, -14, 2, 0],  [0, 2, -12, 66, 84, -14, 2, 0],
    [0, 2, -12, 58, 94, -16, 2, 0],  [0, 2, -12, 48, 102, -14, 2, 0],
    [0, 2, -10, 38, 110, -14, 2, 0], [0, 2, -8, 28, 116, -12, 2, 0],
    [0, 0, -4, 18, 122, -10, 2, 0],  [0, 0, -2, 8, 126, -6, 2, 0],
];

#[rustfmt::skip]
static AV1_SUB_PEL_FILTERS_8SHARP: [[i16; 8]; 16] = [
    [0, 0, 0, 128, 0, 0, 0, 0],         [-2, 2, -6, 126, 8, -2, 2, 0],
    [-2, 6, -12, 124, 16, -6, 4, -2],   [-2, 8, -18, 120, 26, -10, 6, -2],
    [-4, 10, -22, 116, 38, -14, 6, -2], [-4, 10, -22, 108, 48, -18, 8, -2],
    [-4, 10, -24, 100, 60, -20, 8, -2], [-4, 10, -24, 90, 70, -22, 10, -2],
    [-4, 12, -24, 80, 80, -24, 12, -4], [-2, 10, -22, 70, 90, -24, 10, -4],
    [-2, 8, -20, 60, 100, -24, 10, -4], [-2, 8, -18, 48, 108, -22, 10, -4],
    [-2, 6, -14, 38, 116, -22, 10, -4], [-2, 6, -10, 26, 120, -18, 8, -2],
    [-2, 4, -6, 16, 124, -12, 6, -2],   [0, 2, -2, 8, 126, -6, 2, -2],
];

#[rustfmt::skip]
static AV1_SUB_PEL_FILTERS_8SMOOTH: [[i16; 8]; 16] = [
    [0, 0, 0, 128, 0, 0, 0, 0],     [0, 2, 28, 62, 34, 2, 0, 0],
    [0, 0, 26, 62, 36, 4, 0, 0],    [0, 0, 22, 62, 40, 4, 0, 0],
    [0, 0, 20, 60, 42, 6, 0, 0],    [0, 0, 18, 58, 44, 8, 0, 0],
    [0, 0, 16, 56, 46, 10, 0, 0],   [0, -2, 16, 54, 48, 12, 0, 0],
    [0, -2, 14, 52, 52, 14, -2, 0], [0, 0, 12, 48, 54, 16, -2, 0],
    [0, 0, 10, 46, 56, 16, 0, 0],   [0, 0, 8, 44, 58, 18, 0, 0],
    [0, 0, 6, 42, 60, 20, 0, 0],    [0, 0, 4, 40, 62, 22, 0, 0],
    [0, 0, 4, 36, 62, 26, 0, 0],    [0, 0, 2, 34, 62, 28, 2, 0],
];

#[rustfmt::skip]
static AV1_SUB_PEL_FILTERS_4: [[i16; 8]; 16] = [
    [0, 0, 0, 128, 0, 0, 0, 0],     [0, 0, -4, 126, 8, -2, 0, 0],
    [0, 0, -8, 122, 18, -4, 0, 0],  [0, 0, -10, 116, 28, -6, 0, 0],
    [0, 0, -12, 110, 38, -8, 0, 0], [0, 0, -12, 102, 48, -10, 0, 0],
    [0, 0, -14, 94, 58, -10, 0, 0], [0, 0, -12, 84, 66, -10, 0, 0],
    [0, 0, -12, 76, 76, -12, 0, 0], [0, 0, -10, 66, 84, -12, 0, 0],
    [0, 0, -10, 58, 94, -14, 0, 0], [0, 0, -10, 48, 102, -12, 0, 0],
    [0, 0, -8, 38, 110, -12, 0, 0], [0, 0, -6, 28, 116, -10, 0, 0],
    [0, 0, -4, 18, 122, -8, 0, 0],  [0, 0, -2, 8, 126, -4, 0, 0],
];

#[rustfmt::skip]
static AV1_SUB_PEL_FILTERS_4SMOOTH: [[i16; 8]; 16] = [
    [0, 0, 0, 128, 0, 0, 0, 0],   [0, 0, 30, 62, 34, 2, 0, 0],
    [0, 0, 26, 62, 36, 4, 0, 0],  [0, 0, 22, 62, 40, 4, 0, 0],
    [0, 0, 20, 60, 42, 6, 0, 0],  [0, 0, 18, 58, 44, 8, 0, 0],
    [0, 0, 16, 56, 46, 10, 0, 0], [0, 0, 14, 54, 48, 12, 0, 0],
    [0, 0, 12, 52, 52, 12, 0, 0], [0, 0, 12, 48, 54, 14, 0, 0],
    [0, 0, 10, 46, 56, 16, 0, 0], [0, 0, 8, 44, 58, 18, 0, 0],
    [0, 0, 6, 42, 60, 20, 0, 0],  [0, 0, 4, 40, 62, 22, 0, 0],
    [0, 0, 4, 36, 62, 26, 0, 0],  [0, 0, 2, 34, 62, 30, 0, 0],
];

#[rustfmt::skip]
static AV1_INTRABC_BILINEAR_FILTER: [i16; 32] = [
    128, 0,  0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    64,  64, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
];

extern "C-unwind" {
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_convolve_copy_c")]
    fn aom_convolve_copy_c(
        src: *const u8,
        src_stride: isize,
        dst: *mut u8,
        dst_stride: isize,
        w: i32,
        h: i32,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_highbd_convolve_copy_c")]
    fn aom_highbd_convolve_copy_c(
        src: *const u16,
        src_stride: isize,
        dst: *mut u16,
        dst_stride: isize,
        w: i32,
        h: i32,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_convolve_x_sr_c")]
    fn av1_convolve_x_sr_c(
        src: *const u8,
        src_stride: i32,
        dst: *mut u8,
        dst_stride: i32,
        w: i32,
        h: i32,
        filter_params_x: *const InterpFilterParams,
        subpel_x_qn: i32,
        conv_params: *mut ConvolveParams,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_highbd_convolve_x_sr_c")]
    fn av1_highbd_convolve_x_sr_c(
        src: *const u16,
        src_stride: i32,
        dst: *mut u16,
        dst_stride: i32,
        w: i32,
        h: i32,
        filter_params_x: *const InterpFilterParams,
        subpel_x_qn: i32,
        conv_params: *mut ConvolveParams,
        bd: i32,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_convolve_y_sr_c")]
    fn av1_convolve_y_sr_c(
        src: *const u8,
        src_stride: i32,
        dst: *mut u8,
        dst_stride: i32,
        w: i32,
        h: i32,
        filter_params_y: *const InterpFilterParams,
        subpel_y_qn: i32,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_highbd_convolve_y_sr_c")]
    fn av1_highbd_convolve_y_sr_c(
        src: *const u16,
        src_stride: i32,
        dst: *mut u16,
        dst_stride: i32,
        w: i32,
        h: i32,
        filter_params_y: *const InterpFilterParams,
        subpel_y_qn: i32,
        bd: i32,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_convolve_2d_sr_c")]
    fn av1_convolve_2d_sr_c(
        src: *const u8,
        src_stride: i32,
        dst: *mut u8,
        dst_stride: i32,
        w: i32,
        h: i32,
        filter_params_x: *const InterpFilterParams,
        filter_params_y: *const InterpFilterParams,
        subpel_x_qn: i32,
        subpel_y_qn: i32,
        conv_params: *mut ConvolveParams,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_highbd_convolve_2d_sr_c")]
    fn av1_highbd_convolve_2d_sr_c(
        src: *const u16,
        src_stride: i32,
        dst: *mut u16,
        dst_stride: i32,
        w: i32,
        h: i32,
        filter_params_x: *const InterpFilterParams,
        filter_params_y: *const InterpFilterParams,
        subpel_x_qn: i32,
        subpel_y_qn: i32,
        conv_params: *mut ConvolveParams,
        bd: i32,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_convolve_x_sr_intrabc_c")]
    fn av1_convolve_x_sr_intrabc_c(
        src: *const u8,
        src_stride: i32,
        dst: *mut u8,
        dst_stride: i32,
        w: i32,
        h: i32,
        filter_params_x: *const InterpFilterParams,
        subpel_x_qn: i32,
        conv_params: *mut ConvolveParams,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_highbd_convolve_x_sr_intrabc_c")]
    fn av1_highbd_convolve_x_sr_intrabc_c(
        src: *const u16,
        src_stride: i32,
        dst: *mut u16,
        dst_stride: i32,
        w: i32,
        h: i32,
        filter_params_x: *const InterpFilterParams,
        subpel_x_qn: i32,
        conv_params: *mut ConvolveParams,
        bd: i32,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_convolve_y_sr_intrabc_c")]
    fn av1_convolve_y_sr_intrabc_c(
        src: *const u8,
        src_stride: i32,
        dst: *mut u8,
        dst_stride: i32,
        w: i32,
        h: i32,
        filter_params_y: *const InterpFilterParams,
        subpel_y_qn: i32,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_highbd_convolve_y_sr_intrabc_c")]
    fn av1_highbd_convolve_y_sr_intrabc_c(
        src: *const u16,
        src_stride: i32,
        dst: *mut u16,
        dst_stride: i32,
        w: i32,
        h: i32,
        filter_params_y: *const InterpFilterParams,
        subpel_y_qn: i32,
        bd: i32,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_convolve_2d_sr_intrabc_c")]
    fn av1_convolve_2d_sr_intrabc_c(
        src: *const u8,
        src_stride: i32,
        dst: *mut u8,
        dst_stride: i32,
        w: i32,
        h: i32,
        filter_params_x: *const InterpFilterParams,
        filter_params_y: *const InterpFilterParams,
        subpel_x_qn: i32,
        subpel_y_qn: i32,
        conv_params: *mut ConvolveParams,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_highbd_convolve_2d_sr_intrabc_c")]
    fn av1_highbd_convolve_2d_sr_intrabc_c(
        src: *const u16,
        src_stride: i32,
        dst: *mut u16,
        dst_stride: i32,
        w: i32,
        h: i32,
        filter_params_x: *const InterpFilterParams,
        filter_params_y: *const InterpFilterParams,
        subpel_x_qn: i32,
        subpel_y_qn: i32,
        conv_params: *mut ConvolveParams,
        bd: i32,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_dist_wtd_convolve_x_c")]
    fn av1_dist_wtd_convolve_x_c(
        src: *const u8,
        src_stride: i32,
        dst: *mut u8,
        dst_stride: i32,
        w: i32,
        h: i32,
        filter_params_x: *const InterpFilterParams,
        subpel_x_qn: i32,
        conv_params: *mut ConvolveParams,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_highbd_dist_wtd_convolve_x_c")]
    fn av1_highbd_dist_wtd_convolve_x_c(
        src: *const u16,
        src_stride: i32,
        dst: *mut u16,
        dst_stride: i32,
        w: i32,
        h: i32,
        filter_params_x: *const InterpFilterParams,
        subpel_x_qn: i32,
        conv_params: *mut ConvolveParams,
        bd: i32,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_dist_wtd_convolve_y_c")]
    fn av1_dist_wtd_convolve_y_c(
        src: *const u8,
        src_stride: i32,
        dst: *mut u8,
        dst_stride: i32,
        w: i32,
        h: i32,
        filter_params_y: *const InterpFilterParams,
        subpel_y_qn: i32,
        conv_params: *mut ConvolveParams,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_highbd_dist_wtd_convolve_y_c")]
    fn av1_highbd_dist_wtd_convolve_y_c(
        src: *const u16,
        src_stride: i32,
        dst: *mut u16,
        dst_stride: i32,
        w: i32,
        h: i32,
        filter_params_y: *const InterpFilterParams,
        subpel_y_qn: i32,
        conv_params: *mut ConvolveParams,
        bd: i32,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_dist_wtd_convolve_2d_copy_c")]
    fn av1_dist_wtd_convolve_2d_copy_c(
        src: *const u8,
        src_stride: i32,
        dst: *mut u8,
        dst_stride: i32,
        w: i32,
        h: i32,
        conv_params: *mut ConvolveParams,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_highbd_dist_wtd_convolve_2d_copy_c")]
    fn av1_highbd_dist_wtd_convolve_2d_copy_c(
        src: *const u16,
        src_stride: i32,
        dst: *mut u16,
        dst_stride: i32,
        w: i32,
        h: i32,
        conv_params: *mut ConvolveParams,
        bd: i32,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_dist_wtd_convolve_2d_c")]
    fn av1_dist_wtd_convolve_2d_c(
        src: *const u8,
        src_stride: i32,
        dst: *mut u8,
        dst_stride: i32,
        w: i32,
        h: i32,
        filter_params_x: *const InterpFilterParams,
        filter_params_y: *const InterpFilterParams,
        subpel_x_qn: i32,
        subpel_y_qn: i32,
        conv_params: *mut ConvolveParams,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_highbd_dist_wtd_convolve_2d_c")]
    fn av1_highbd_dist_wtd_convolve_2d_c(
        src: *const u16,
        src_stride: i32,
        dst: *mut u16,
        dst_stride: i32,
        w: i32,
        h: i32,
        filter_params_x: *const InterpFilterParams,
        filter_params_y: *const InterpFilterParams,
        subpel_x_qn: i32,
        subpel_y_qn: i32,
        conv_params: *mut ConvolveParams,
        bd: i32,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_scaled_2d_c")]
    fn aom_scaled_2d_c(
        src: *const u8,
        src_stride: isize,
        dst: *mut u8,
        dst_stride: isize,
        filter: *const [i16; 8],
        x0_q4: i32,
        x_step_q4: i32,
        y0_q4: i32,
        y_step_q4: i32,
        w: i32,
        h: i32,
    );
}

fn filter_params_for_block(filter: u32, w: i32) -> InterpFilterParams {
    let (ptr, kind) = if w <= 4 {
        match filter {
            0 => (AV1_SUB_PEL_FILTERS_4.as_ptr().cast::<i16>(), EIGHTTAP_REGULAR),
            1 => (
                AV1_SUB_PEL_FILTERS_4SMOOTH.as_ptr().cast::<i16>(),
                EIGHTTAP_SMOOTH,
            ),
            2 => (AV1_SUB_PEL_FILTERS_4.as_ptr().cast::<i16>(), EIGHTTAP_REGULAR),
            _ => (AV1_BILINEAR_FILTERS.as_ptr().cast::<i16>(), BILINEAR),
        }
    } else {
        match filter {
            0 => (AV1_SUB_PEL_FILTERS_8.as_ptr().cast::<i16>(), EIGHTTAP_REGULAR),
            1 => (
                AV1_SUB_PEL_FILTERS_8SMOOTH.as_ptr().cast::<i16>(),
                EIGHTTAP_SMOOTH,
            ),
            2 => (
                AV1_SUB_PEL_FILTERS_8SHARP.as_ptr().cast::<i16>(),
                MULTITAP_SHARP,
            ),
            _ => (AV1_BILINEAR_FILTERS.as_ptr().cast::<i16>(), BILINEAR),
        }
    };
    InterpFilterParams {
        filter_ptr: ptr,
        taps: 8,
        interp_filter: kind,
    }
}

fn intrabc_filter_params() -> InterpFilterParams {
    InterpFilterParams {
        filter_ptr: AV1_INTRABC_BILINEAR_FILTER.as_ptr(),
        taps: 2,
        interp_filter: BILINEAR,
    }
}

pub(crate) fn conv_params_single(bd: i32) -> ConvolveParams {
    conv_params_compound(0, core::ptr::null_mut(), 0, 0, bd)
}

pub(crate) fn conv_params_compound(
    do_average: i32,
    dst: *mut u16,
    dst_stride: i32,
    is_compound: i32,
    bd: i32,
) -> ConvolveParams {
    let mut round_0 = ROUND0_BITS;
    let mut round_1 = if is_compound != 0 {
        COMPOUND_ROUND1_BITS
    } else {
        2 * FILTER_BITS - round_0
    };
    let intbufrange = bd + FILTER_BITS - round_0 + 2;
    if intbufrange > 16 {
        round_0 += intbufrange - 16;
        if is_compound == 0 {
            round_1 -= intbufrange - 16;
        }
    }
    ConvolveParams {
        do_average,
        dst,
        dst_stride,
        round_0,
        round_1,
        plane: 0,
        is_compound,
        use_dist_wtd_comp_avg: 0,
        fwd_offset: 0,
        bck_offset: 0,
    }
}

const SIZES: [(i32, i32); 6] = [(4, 4), (4, 8), (8, 4), (8, 8), (16, 16), (32, 16)];
const SUBPELS: [i32; 5] = [0, 1, 5, 8, 15];
const STRIDE: usize = 64;
const BORDER: usize = 16;
const BUF_ROWS: usize = 64;
const ORIGIN: usize = BORDER * STRIDE + BORDER;

fn fill_u8_src(rnd: &mut ACMRandom, buf: &mut [u8], extreme: bool) {
    for v in buf.iter_mut() {
        *v = if extreme {
            rnd.rand8_extremes()
        } else {
            rnd.rand8()
        };
    }
}

fn fill_u16_src(rnd: &mut ACMRandom, buf: &mut [u16], bd: i32, extreme: bool) {
    let max_val = ((1u32 << bd) - 1) as u16;
    for v in buf.iter_mut() {
        *v = if extreme {
            if rnd.rand8() & 1 != 0 {
                max_val
            } else {
                0
            }
        } else {
            rnd.rand16() & max_val
        };
    }
}

fn hash_u8_rect(h: &mut Sha256, dst: &[u8], stride: usize, w: i32, height: i32) {
    for r in 0..height as usize {
        h.update(&dst[r * stride..r * stride + w as usize]);
    }
}

fn hash_u16_rect(h: &mut Sha256, dst: &[u16], stride: usize, w: i32, height: i32) {
    for r in 0..height as usize {
        h.update_u16_le(&dst[r * stride..r * stride + w as usize]);
    }
}

pub(crate) fn run(rec: &mut GoldenRecorder) {
    // 1. aom_convolve_copy_c & aom_highbd_convolve_copy_c
    {
        let mut rnd = ACMRandom::new();
        let mut src = vec![0u8; BUF_ROWS * STRIDE];
        let mut dst = vec![0u8; BUF_ROWS * STRIDE];
        let mut h = Sha256::new();
        for &(w, bh) in &SIZES {
            fill_u8_src(&mut rnd, &mut src, false);
            dst.fill(0xa5);
            // SAFETY: ORIGIN + bh * STRIDE fits within BUF_ROWS * STRIDE.
            unsafe {
                aom_convolve_copy_c(
                    src.as_ptr().add(ORIGIN),
                    STRIDE as isize,
                    dst.as_mut_ptr(),
                    STRIDE as isize,
                    w,
                    bh,
                );
            }
            hash_u8_rect(&mut h, &dst, STRIDE, w, bh);
        }
        rec.record_scalar("convolve/copy_lbd", h.finalize_hex());
    }
    {
        let mut rnd = ACMRandom::new();
        let mut src = vec![0u16; BUF_ROWS * STRIDE];
        let mut dst = vec![0u16; BUF_ROWS * STRIDE];
        let mut h = Sha256::new();
        for &bd in &[8, 10, 12] {
            for &(w, bh) in &SIZES {
                fill_u16_src(&mut rnd, &mut src, bd, false);
                dst.fill(0xa55a);
                // SAFETY: buffers cover bh rows at STRIDE.
                unsafe {
                    aom_highbd_convolve_copy_c(
                        src.as_ptr().add(ORIGIN),
                        STRIDE as isize,
                        dst.as_mut_ptr(),
                        STRIDE as isize,
                        w,
                        bh,
                    );
                }
                hash_u16_rect(&mut h, &dst, STRIDE, w, bh);
            }
        }
        rec.record_scalar("convolve/copy_hbd", h.finalize_hex());
    }

    // 2. Single-reference 1D X/Y & 2D convolution (8-bit and highbd)
    {
        let mut rnd = ACMRandom::new();
        let mut src = vec![0u8; BUF_ROWS * STRIDE];
        let mut dst = vec![0u8; BUF_ROWS * STRIDE];
        let (mut hx, mut hy, mut h2d) = (Sha256::new(), Sha256::new(), Sha256::new());
        for &extreme in &[false, true] {
            for &(w, bh) in &SIZES {
                fill_u8_src(&mut rnd, &mut src, extreme);
                for filter in 0..4u32 {
                    let fx = filter_params_for_block(filter, w);
                    let fy = filter_params_for_block(filter, bh);
                    for &subpel in &SUBPELS {
                        let mut cp = conv_params_single(8);
                        dst.fill(0);
                        // SAFETY: ORIGIN provides 16-pixel border on all sides.
                        unsafe {
                            av1_convolve_x_sr_c(
                                src.as_ptr().add(ORIGIN),
                                STRIDE as i32,
                                dst.as_mut_ptr(),
                                STRIDE as i32,
                                w,
                                bh,
                                &fx,
                                subpel,
                                &mut cp,
                            );
                        }
                        hash_u8_rect(&mut hx, &dst, STRIDE, w, bh);

                        dst.fill(0);
                        // SAFETY: ORIGIN provides 16-pixel border on all sides.
                        unsafe {
                            av1_convolve_y_sr_c(
                                src.as_ptr().add(ORIGIN),
                                STRIDE as i32,
                                dst.as_mut_ptr(),
                                STRIDE as i32,
                                w,
                                bh,
                                &fy,
                                subpel,
                            );
                        }
                        hash_u8_rect(&mut hy, &dst, STRIDE, w, bh);

                        let mut cp2 = conv_params_single(8);
                        dst.fill(0);
                        // SAFETY: ORIGIN provides 16-pixel border on all sides.
                        unsafe {
                            av1_convolve_2d_sr_c(
                                src.as_ptr().add(ORIGIN),
                                STRIDE as i32,
                                dst.as_mut_ptr(),
                                STRIDE as i32,
                                w,
                                bh,
                                &fx,
                                &fy,
                                subpel,
                                (subpel * 3 + 1) & 15,
                                &mut cp2,
                            );
                        }
                        hash_u8_rect(&mut h2d, &dst, STRIDE, w, bh);
                    }
                }
            }
        }
        rec.record_scalar("convolve/x_sr_lbd", hx.finalize_hex());
        rec.record_scalar("convolve/y_sr_lbd", hy.finalize_hex());
        rec.record_scalar("convolve/2d_sr_lbd", h2d.finalize_hex());
    }
    {
        let mut rnd = ACMRandom::new();
        let mut src = vec![0u16; BUF_ROWS * STRIDE];
        let mut dst = vec![0u16; BUF_ROWS * STRIDE];
        let (mut hx, mut hy, mut h2d) = (Sha256::new(), Sha256::new(), Sha256::new());
        for &bd in &[8, 10, 12] {
            for &extreme in &[false, true] {
                for &(w, bh) in &SIZES {
                    fill_u16_src(&mut rnd, &mut src, bd, extreme);
                    for filter in 0..4u32 {
                        let fx = filter_params_for_block(filter, w);
                        let fy = filter_params_for_block(filter, bh);
                        for &subpel in &[0, 3, 8, 14] {
                            let mut cp = conv_params_single(bd);
                            dst.fill(0);
                            // SAFETY: ORIGIN provides 16-sample border on all sides.
                            unsafe {
                                av1_highbd_convolve_x_sr_c(
                                    src.as_ptr().add(ORIGIN),
                                    STRIDE as i32,
                                    dst.as_mut_ptr(),
                                    STRIDE as i32,
                                    w,
                                    bh,
                                    &fx,
                                    subpel,
                                    &mut cp,
                                    bd,
                                );
                            }
                            hash_u16_rect(&mut hx, &dst, STRIDE, w, bh);

                            dst.fill(0);
                            // SAFETY: ORIGIN provides 16-sample border on all sides.
                            unsafe {
                                av1_highbd_convolve_y_sr_c(
                                    src.as_ptr().add(ORIGIN),
                                    STRIDE as i32,
                                    dst.as_mut_ptr(),
                                    STRIDE as i32,
                                    w,
                                    bh,
                                    &fy,
                                    subpel,
                                    bd,
                                );
                            }
                            hash_u16_rect(&mut hy, &dst, STRIDE, w, bh);

                            let mut cp2 = conv_params_single(bd);
                            dst.fill(0);
                            // SAFETY: ORIGIN provides 16-sample border on all sides.
                            unsafe {
                                av1_highbd_convolve_2d_sr_c(
                                    src.as_ptr().add(ORIGIN),
                                    STRIDE as i32,
                                    dst.as_mut_ptr(),
                                    STRIDE as i32,
                                    w,
                                    bh,
                                    &fx,
                                    &fy,
                                    subpel,
                                    (subpel + 5) & 15,
                                    &mut cp2,
                                    bd,
                                );
                            }
                            hash_u16_rect(&mut h2d, &dst, STRIDE, w, bh);
                        }
                    }
                }
            }
        }
        rec.record_scalar("convolve/x_sr_hbd", hx.finalize_hex());
        rec.record_scalar("convolve/y_sr_hbd", hy.finalize_hex());
        rec.record_scalar("convolve/2d_sr_hbd", h2d.finalize_hex());
    }

    // 3. IntraBC convolution (8-bit and highbd, subpel == 8, 2-tap bilinear)
    {
        let mut rnd = ACMRandom::new();
        let mut src = vec![0u8; BUF_ROWS * STRIDE];
        let mut dst = vec![0u8; BUF_ROWS * STRIDE];
        let (mut hx, mut hy, mut h2d) = (Sha256::new(), Sha256::new(), Sha256::new());
        let fp = intrabc_filter_params();
        for &extreme in &[false, true] {
            for &(w, bh) in &SIZES {
                fill_u8_src(&mut rnd, &mut src, extreme);
                let mut cp = conv_params_single(8);
                dst.fill(0);
                // SAFETY: ORIGIN provides 16-pixel border and subpel == 8.
                unsafe {
                    av1_convolve_x_sr_intrabc_c(
                        src.as_ptr().add(ORIGIN),
                        STRIDE as i32,
                        dst.as_mut_ptr(),
                        STRIDE as i32,
                        w,
                        bh,
                        &fp,
                        8,
                        &mut cp,
                    );
                }
                hash_u8_rect(&mut hx, &dst, STRIDE, w, bh);

                dst.fill(0);
                // SAFETY: ORIGIN provides 16-pixel border and subpel == 8.
                unsafe {
                    av1_convolve_y_sr_intrabc_c(
                        src.as_ptr().add(ORIGIN),
                        STRIDE as i32,
                        dst.as_mut_ptr(),
                        STRIDE as i32,
                        w,
                        bh,
                        &fp,
                        8,
                    );
                }
                hash_u8_rect(&mut hy, &dst, STRIDE, w, bh);

                let mut cp2 = conv_params_single(8);
                dst.fill(0);
                // SAFETY: ORIGIN provides 16-pixel border and subpel == 8.
                unsafe {
                    av1_convolve_2d_sr_intrabc_c(
                        src.as_ptr().add(ORIGIN),
                        STRIDE as i32,
                        dst.as_mut_ptr(),
                        STRIDE as i32,
                        w,
                        bh,
                        &fp,
                        &fp,
                        8,
                        8,
                        &mut cp2,
                    );
                }
                hash_u8_rect(&mut h2d, &dst, STRIDE, w, bh);
            }
        }
        rec.record_scalar("convolve/intrabc_x_lbd", hx.finalize_hex());
        rec.record_scalar("convolve/intrabc_y_lbd", hy.finalize_hex());
        rec.record_scalar("convolve/intrabc_2d_lbd", h2d.finalize_hex());
    }
    {
        let mut rnd = ACMRandom::new();
        let mut src = vec![0u16; BUF_ROWS * STRIDE];
        let mut dst = vec![0u16; BUF_ROWS * STRIDE];
        let (mut hx, mut hy, mut h2d) = (Sha256::new(), Sha256::new(), Sha256::new());
        let fp = intrabc_filter_params();
        for &bd in &[8, 10, 12] {
            for &extreme in &[false, true] {
                for &(w, bh) in &SIZES {
                    fill_u16_src(&mut rnd, &mut src, bd, extreme);
                    let mut cp = conv_params_single(bd);
                    dst.fill(0);
                    // SAFETY: ORIGIN provides 16-sample border and subpel == 8.
                    unsafe {
                        av1_highbd_convolve_x_sr_intrabc_c(
                            src.as_ptr().add(ORIGIN),
                            STRIDE as i32,
                            dst.as_mut_ptr(),
                            STRIDE as i32,
                            w,
                            bh,
                            &fp,
                            8,
                            &mut cp,
                            bd,
                        );
                    }
                    hash_u16_rect(&mut hx, &dst, STRIDE, w, bh);

                    dst.fill(0);
                    // SAFETY: ORIGIN provides 16-sample border and subpel == 8.
                    unsafe {
                        av1_highbd_convolve_y_sr_intrabc_c(
                            src.as_ptr().add(ORIGIN),
                            STRIDE as i32,
                            dst.as_mut_ptr(),
                            STRIDE as i32,
                            w,
                            bh,
                            &fp,
                            8,
                            bd,
                        );
                    }
                    hash_u16_rect(&mut hy, &dst, STRIDE, w, bh);

                    let mut cp2 = conv_params_single(bd);
                    dst.fill(0);
                    // SAFETY: ORIGIN provides 16-sample border and subpel == 8.
                    unsafe {
                        av1_highbd_convolve_2d_sr_intrabc_c(
                            src.as_ptr().add(ORIGIN),
                            STRIDE as i32,
                            dst.as_mut_ptr(),
                            STRIDE as i32,
                            w,
                            bh,
                            &fp,
                            &fp,
                            8,
                            8,
                            &mut cp2,
                            bd,
                        );
                    }
                    hash_u16_rect(&mut h2d, &dst, STRIDE, w, bh);
                }
            }
        }
        rec.record_scalar("convolve/intrabc_x_hbd", hx.finalize_hex());
        rec.record_scalar("convolve/intrabc_y_hbd", hy.finalize_hex());
        rec.record_scalar("convolve/intrabc_2d_hbd", h2d.finalize_hex());
    }

    // 4. Distance-weighted compound convolution (8-bit and highbd)
    const DIST_WEIGHTS: [(i32, i32, i32); 3] = [(0, 0, 0), (1, 9, 7), (1, 13, 3)];
    {
        let mut rnd = ACMRandom::new();
        let mut src = vec![0u8; BUF_ROWS * STRIDE];
        let mut dst = vec![0u8; BUF_ROWS * STRIDE];
        let mut conv_buf = vec![0u16; BUF_ROWS * STRIDE];
        let (mut hx, mut hy, mut hcopy, mut h2d) =
            (Sha256::new(), Sha256::new(), Sha256::new(), Sha256::new());
        for &(w, bh) in &SIZES {
            fill_u8_src(&mut rnd, &mut src, false);
            for &(use_dist, fwd_off, bck_off) in &DIST_WEIGHTS {
                let fx = filter_params_for_block(0, w);
                let fy = filter_params_for_block(2, bh);
                // First pass (do_average = 0) populates conv_buf; second pass (do_average = 1)
                // blends into dst.
                for (tag, h_out) in [
                    (0u8, &mut hx),
                    (1u8, &mut hy),
                    (2u8, &mut hcopy),
                    (3u8, &mut h2d),
                ] {
                    conv_buf.fill(0);
                    dst.fill(0);
                    for do_avg in 0..=1 {
                        let mut cp = conv_params_compound(
                            do_avg,
                            conv_buf.as_mut_ptr(),
                            STRIDE as i32,
                            1,
                            8,
                        );
                        cp.use_dist_wtd_comp_avg = use_dist;
                        cp.fwd_offset = fwd_off;
                        cp.bck_offset = bck_off;
                        let subx = if do_avg == 0 { 3 } else { 11 };
                        let suby = if do_avg == 0 { 6 } else { 13 };
                        // SAFETY: ORIGIN provides 16-pixel border; conv_buf and dst hold bh*STRIDE.
                        unsafe {
                            match tag {
                                0 => av1_dist_wtd_convolve_x_c(
                                    src.as_ptr().add(ORIGIN),
                                    STRIDE as i32,
                                    dst.as_mut_ptr(),
                                    STRIDE as i32,
                                    w,
                                    bh,
                                    &fx,
                                    subx,
                                    &mut cp,
                                ),
                                1 => av1_dist_wtd_convolve_y_c(
                                    src.as_ptr().add(ORIGIN),
                                    STRIDE as i32,
                                    dst.as_mut_ptr(),
                                    STRIDE as i32,
                                    w,
                                    bh,
                                    &fy,
                                    suby,
                                    &mut cp,
                                ),
                                2 => av1_dist_wtd_convolve_2d_copy_c(
                                    src.as_ptr().add(ORIGIN),
                                    STRIDE as i32,
                                    dst.as_mut_ptr(),
                                    STRIDE as i32,
                                    w,
                                    bh,
                                    &mut cp,
                                ),
                                _ => av1_dist_wtd_convolve_2d_c(
                                    src.as_ptr().add(ORIGIN),
                                    STRIDE as i32,
                                    dst.as_mut_ptr(),
                                    STRIDE as i32,
                                    w,
                                    bh,
                                    &fx,
                                    &fy,
                                    subx,
                                    suby,
                                    &mut cp,
                                ),
                            }
                        }
                        if do_avg == 0 {
                            hash_u16_rect(h_out, &conv_buf, STRIDE, w, bh);
                        } else {
                            hash_u8_rect(h_out, &dst, STRIDE, w, bh);
                        }
                    }
                }
            }
        }
        rec.record_scalar("convolve/dist_wtd_x_lbd", hx.finalize_hex());
        rec.record_scalar("convolve/dist_wtd_y_lbd", hy.finalize_hex());
        rec.record_scalar("convolve/dist_wtd_copy_lbd", hcopy.finalize_hex());
        rec.record_scalar("convolve/dist_wtd_2d_lbd", h2d.finalize_hex());
    }
    {
        let mut rnd = ACMRandom::new();
        let mut src = vec![0u16; BUF_ROWS * STRIDE];
        let mut dst = vec![0u16; BUF_ROWS * STRIDE];
        let mut conv_buf = vec![0u16; BUF_ROWS * STRIDE];
        let (mut hx, mut hy, mut hcopy, mut h2d) =
            (Sha256::new(), Sha256::new(), Sha256::new(), Sha256::new());
        for &bd in &[8, 10, 12] {
            for &(w, bh) in &SIZES {
                fill_u16_src(&mut rnd, &mut src, bd, false);
                for &(use_dist, fwd_off, bck_off) in &DIST_WEIGHTS {
                    let fx = filter_params_for_block(1, w);
                    let fy = filter_params_for_block(0, bh);
                    for (tag, h_out) in [
                        (0u8, &mut hx),
                        (1u8, &mut hy),
                        (2u8, &mut hcopy),
                        (3u8, &mut h2d),
                    ] {
                        conv_buf.fill(0);
                        dst.fill(0);
                        for do_avg in 0..=1 {
                            let mut cp = conv_params_compound(
                                do_avg,
                                conv_buf.as_mut_ptr(),
                                STRIDE as i32,
                                1,
                                bd,
                            );
                            cp.use_dist_wtd_comp_avg = use_dist;
                            cp.fwd_offset = fwd_off;
                            cp.bck_offset = bck_off;
                            let subx = if do_avg == 0 { 4 } else { 12 };
                            let suby = if do_avg == 0 { 7 } else { 15 };
                            // SAFETY: ORIGIN provides 16-sample border; conv_buf and dst hold bh*STRIDE.
                            unsafe {
                                match tag {
                                    0 => av1_highbd_dist_wtd_convolve_x_c(
                                        src.as_ptr().add(ORIGIN),
                                        STRIDE as i32,
                                        dst.as_mut_ptr(),
                                        STRIDE as i32,
                                        w,
                                        bh,
                                        &fx,
                                        subx,
                                        &mut cp,
                                        bd,
                                    ),
                                    1 => av1_highbd_dist_wtd_convolve_y_c(
                                        src.as_ptr().add(ORIGIN),
                                        STRIDE as i32,
                                        dst.as_mut_ptr(),
                                        STRIDE as i32,
                                        w,
                                        bh,
                                        &fy,
                                        suby,
                                        &mut cp,
                                        bd,
                                    ),
                                    2 => av1_highbd_dist_wtd_convolve_2d_copy_c(
                                        src.as_ptr().add(ORIGIN),
                                        STRIDE as i32,
                                        dst.as_mut_ptr(),
                                        STRIDE as i32,
                                        w,
                                        bh,
                                        &mut cp,
                                        bd,
                                    ),
                                    _ => av1_highbd_dist_wtd_convolve_2d_c(
                                        src.as_ptr().add(ORIGIN),
                                        STRIDE as i32,
                                        dst.as_mut_ptr(),
                                        STRIDE as i32,
                                        w,
                                        bh,
                                        &fx,
                                        &fy,
                                        subx,
                                        suby,
                                        &mut cp,
                                        bd,
                                    ),
                                }
                            }
                            if do_avg == 0 {
                                hash_u16_rect(h_out, &conv_buf, STRIDE, w, bh);
                            } else {
                                hash_u16_rect(h_out, &dst, STRIDE, w, bh);
                            }
                        }
                    }
                }
            }
        }
        rec.record_scalar("convolve/dist_wtd_x_hbd", hx.finalize_hex());
        rec.record_scalar("convolve/dist_wtd_y_hbd", hy.finalize_hex());
        rec.record_scalar("convolve/dist_wtd_copy_hbd", hcopy.finalize_hex());
        rec.record_scalar("convolve/dist_wtd_2d_hbd", h2d.finalize_hex());
    }

    // 5. Scaled 2D convolution (`aom_scaled_2d_c`)
    {
        const SC_STRIDE: usize = 256;
        const SC_BORDER: usize = 16;
        const SC_ORIGIN: usize = SC_BORDER * SC_STRIDE + SC_BORDER;
        let mut rnd = ACMRandom::new();
        let mut src = vec![0u8; SC_STRIDE * SC_STRIDE];
        let mut dst = vec![0u8; 64 * 64];
        for v in src.iter_mut() {
            *v = rnd.rand8_extremes();
        }
        let mut h = Sha256::new();
        let banks: [&[[i16; 8]; 16]; 3] = [
            &AV1_BILINEAR_FILTERS,
            &AV1_SUB_PEL_FILTERS_8,
            &AV1_SUB_PEL_FILTERS_8SMOOTH,
        ];
        for &(w, bh) in &[(4, 4), (8, 8), (16, 8), (32, 32)] {
            for bank in banks {
                for &frac in &[0, 5, 11, 15] {
                    for &step in &[8, 16, 24, 32] {
                        dst.fill(0);
                        // SAFETY: max input extent is (31*32+15)/16 + 8 = 70 < 256 - 16.
                        unsafe {
                            aom_scaled_2d_c(
                                src.as_ptr().add(SC_ORIGIN),
                                SC_STRIDE as isize,
                                dst.as_mut_ptr(),
                                64,
                                bank.as_ptr(),
                                frac,
                                step,
                                frac,
                                step,
                                w,
                                bh,
                            );
                        }
                        hash_u8_rect(&mut h, &dst, 64, w, bh);
                    }
                }
            }
        }
        rec.record_scalar("convolve/scaled_2d_lbd", h.finalize_hex());
    }
}
