//! Per-function golden cases for the 6 additional independent C-oracle suites
//! added in `tools/check_aom_oracles.py` (alongside `warp-affine-highbd` in
//! `blend_warp_misc.rs`):
//! - `avg-quad`: `aom_avg_8x8_quad_c`
//! - `av1-scale`: `av1_resize_and_extend_frame_c`
//! - `comp-mask-pred`: `aom_comp_mask_pred_c`, `aom_upsampled_pred_c`,
//!   `aom_comp_avg_pred_c`, `aom_highbd_comp_mask_pred_c`,
//!   `aom_highbd_upsampled_pred_c`, `aom_highbd_comp_avg_pred_c`
//! - `frame-resize`: `av1_resize_vert_dir_c`, `av1_resize_horz_dir_c`
//! - `pickrst`: `av1_lowbd_pixel_proj_error_c`, `av1_highbd_pixel_proj_error_c`,
//!   `av1_calc_proj_params_c`, `av1_calc_proj_params_high_bd_c`
//! - `reconinter`: `av1_build_compound_diffwtd_mask_c`,
//!   `av1_build_compound_diffwtd_mask_highbd_c`,
//!   `av1_build_compound_diffwtd_mask_d16_c`

use core::ffi::c_void;

use aom::av1__common__convolve::ConvolveParams;
use aom::av1__common__resize::{
    InterpFilter, AOM_BORDER_IN_PIXELS, BILINEAR, EIGHTTAP_REGULAR, EIGHTTAP_SMOOTH,
    YV12_BUFFER_CONFIG,
};
use aom::av1__encoder__pickrst::sgr_params_type;

use super::acm_random::ACMRandom;
use super::convolve::conv_params_compound;
use super::{to_byteptr_const, to_byteptr_mut, Aligned32, GoldenRecorder, Sha256};

const BLOCK_4X4: u8 = 0;
const BLOCK_4X8: u8 = 1;
const BLOCK_8X4: u8 = 2;
const BLOCK_8X8: u8 = 3;
const BLOCK_8X16: u8 = 4;
const BLOCK_16X8: u8 = 5;
const BLOCK_16X16: u8 = 6;
const BLOCK_16X32: u8 = 7;
const BLOCK_32X16: u8 = 8;
const BLOCK_32X32: u8 = 9;
const BLOCK_32X64: u8 = 10;
const BLOCK_64X32: u8 = 11;
const BLOCK_64X64: u8 = 12;
const BLOCK_64X128: u8 = 13;
const BLOCK_128X64: u8 = 14;
const BLOCK_128X128: u8 = 15;
const BLOCK_4X16: u8 = 16;
const BLOCK_16X4: u8 = 17;
const BLOCK_8X32: u8 = 18;
const BLOCK_32X8: u8 = 19;
const BLOCK_16X64: u8 = 20;
const BLOCK_64X16: u8 = 21;

const BLOCK_SIZE_WIDE: [i32; 22] = [
    4, 4, 8, 8, 8, 16, 16, 16, 32, 32, 32, 64, 64, 64, 128, 128, 4, 16, 8, 32, 16, 64,
];
const BLOCK_SIZE_HIGH: [i32; 22] = [
    4, 8, 4, 8, 16, 8, 16, 32, 16, 32, 64, 32, 64, 128, 64, 128, 16, 4, 32, 8, 64, 16,
];

const DIFFWTD_38: u8 = 0;
const DIFFWTD_38_INV: u8 = 1;

extern "C-unwind" {
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_avg_8x8_quad_c")]
    fn aom_avg_8x8_quad_c(s: *const u8, p: i32, x16_idx: i32, y16_idx: i32, avg: *mut i32);

    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_alloc_frame_buffer")]
    fn aom_alloc_frame_buffer(
        ybf: *mut YV12_BUFFER_CONFIG,
        width: i32,
        height: i32,
        ss_x: i32,
        ss_y: i32,
        use_highbitdepth: i32,
        border: i32,
        byte_alignment: i32,
        alloc_pyramid: bool,
        alloc_y_plane_only: i32,
    ) -> i32;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_free_frame_buffer")]
    fn aom_free_frame_buffer(ybf: *mut YV12_BUFFER_CONFIG) -> i32;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_resize_and_extend_frame_c")]
    fn av1_resize_and_extend_frame_c(
        src: *const YV12_BUFFER_CONFIG,
        dst: *mut YV12_BUFFER_CONFIG,
        filter: InterpFilter,
        phase_scaler: i32,
        num_planes: i32,
    );

    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_init_wedge_masks")]
    fn av1_init_wedge_masks();
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_get_contiguous_soft_mask")]
    fn av1_get_contiguous_soft_mask(wedge_index: i8, wedge_sign: i8, sb_type: u8) -> *const u8;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_comp_mask_pred_c")]
    fn aom_comp_mask_pred_c(
        comp_pred: *mut u8,
        pred: *const u8,
        width: i32,
        height: i32,
        ref_0: *const u8,
        ref_stride: i32,
        mask: *const u8,
        mask_stride: i32,
        invert_mask: i32,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_upsampled_pred_c")]
    fn aom_upsampled_pred_c(
        xd: *mut c_void,
        cm: *const c_void,
        mi_row: i32,
        mi_col: i32,
        mv: *const c_void,
        comp_pred: *mut u8,
        width: i32,
        height: i32,
        subpel_x_q3: i32,
        subpel_y_q3: i32,
        ref_0: *const u8,
        ref_stride: i32,
        subpel_search: i32,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_comp_avg_pred_c")]
    fn aom_comp_avg_pred_c(
        comp_pred: *mut u8,
        pred: *const u8,
        width: i32,
        height: i32,
        ref_0: *const u8,
        ref_stride: i32,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_highbd_comp_mask_pred_c")]
    fn aom_highbd_comp_mask_pred_c(
        comp_pred8: *mut u8,
        pred8: *const u8,
        width: i32,
        height: i32,
        ref8: *const u8,
        ref_stride: i32,
        mask: *const u8,
        mask_stride: i32,
        invert_mask: i32,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_highbd_upsampled_pred_c")]
    fn aom_highbd_upsampled_pred_c(
        xd: *mut c_void,
        cm: *const c_void,
        mi_row: i32,
        mi_col: i32,
        mv: *const c_void,
        comp_pred8: *mut u8,
        width: i32,
        height: i32,
        subpel_x_q3: i32,
        subpel_y_q3: i32,
        ref8: *const u8,
        ref_stride: i32,
        bd: i32,
        subpel_search: i32,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_highbd_comp_avg_pred_c")]
    fn aom_highbd_comp_avg_pred_c(
        comp_pred8: *mut u8,
        pred8: *const u8,
        width: i32,
        height: i32,
        ref8: *const u8,
        ref_stride: i32,
    );

    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_resize_vert_dir_c")]
    fn av1_resize_vert_dir_c(
        intbuf: *mut u8,
        output: *mut u8,
        out_stride: i32,
        height: i32,
        height2: i32,
        width2: i32,
        start_col: i32,
    ) -> bool;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_resize_horz_dir_c")]
    fn av1_resize_horz_dir_c(
        input: *const u8,
        in_stride: i32,
        intbuf: *mut u8,
        height: i32,
        filtered_length: i32,
        width2: i32,
    );

    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_lowbd_pixel_proj_error_c")]
    fn av1_lowbd_pixel_proj_error_c(
        src8: *const u8,
        width: i32,
        height: i32,
        src_stride: i32,
        dat8: *const u8,
        dat_stride: i32,
        flt0: *mut i32,
        flt0_stride: i32,
        flt1: *mut i32,
        flt1_stride: i32,
        xq: *mut i32,
        params: *const sgr_params_type,
    ) -> i64;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_highbd_pixel_proj_error_c")]
    fn av1_highbd_pixel_proj_error_c(
        src8: *const u8,
        width: i32,
        height: i32,
        src_stride: i32,
        dat8: *const u8,
        dat_stride: i32,
        flt0: *mut i32,
        flt0_stride: i32,
        flt1: *mut i32,
        flt1_stride: i32,
        xq: *mut i32,
        params: *const sgr_params_type,
    ) -> i64;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_calc_proj_params_c")]
    fn av1_calc_proj_params_c(
        src8: *const u8,
        width: i32,
        height: i32,
        src_stride: i32,
        dat8: *const u8,
        dat_stride: i32,
        flt0: *mut i32,
        flt0_stride: i32,
        flt1: *mut i32,
        flt1_stride: i32,
        h: *mut [i64; 2],
        c: *mut i64,
        params: *const sgr_params_type,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_calc_proj_params_high_bd_c")]
    fn av1_calc_proj_params_high_bd_c(
        src8: *const u8,
        width: i32,
        height: i32,
        src_stride: i32,
        dat8: *const u8,
        dat_stride: i32,
        flt0: *mut i32,
        flt0_stride: i32,
        flt1: *mut i32,
        flt1_stride: i32,
        h: *mut [i64; 2],
        c: *mut i64,
        params: *const sgr_params_type,
    );

    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_build_compound_diffwtd_mask_c")]
    fn av1_build_compound_diffwtd_mask_c(
        mask: *mut u8,
        mask_type: u8,
        src0: *const u8,
        src0_stride: i32,
        src1: *const u8,
        src1_stride: i32,
        h: i32,
        w: i32,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_build_compound_diffwtd_mask_highbd_c")]
    fn av1_build_compound_diffwtd_mask_highbd_c(
        mask: *mut u8,
        mask_type: u8,
        src0: *const u8,
        src0_stride: i32,
        src1: *const u8,
        src1_stride: i32,
        h: i32,
        w: i32,
        bd: i32,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_build_compound_diffwtd_mask_d16_c")]
    fn av1_build_compound_diffwtd_mask_d16_c(
        mask: *mut u8,
        mask_type: u8,
        src0: *const u16,
        src0_stride: i32,
        src1: *const u16,
        src1_stride: i32,
        h: i32,
        w: i32,
        conv_params: *mut ConvolveParams,
        bd: i32,
    );
}

fn run_avg_quad(rec: &mut GoldenRecorder) {
    // Matches upstream test/avg_test.cc AverageTest_8x8_quad.
    const W: usize = 32;
    const H: usize = 32;
    const STRIDE: usize = 48;
    let mut rnd = ACMRandom::new();
    let mut buf = vec![0u8; STRIDE * (H + 2)];
    let mut h = Sha256::new();

    // Constant min/max and seeded random blocks across aligned and unaligned offsets.
    for mode in 0..4 {
        match mode {
            0 => buf.fill(0),
            1 => buf.fill(255),
            _ => {
                for v in buf.iter_mut() {
                    *v = rnd.rand8();
                }
            }
        }
        for &offset in &[0usize, 1, 3, 7] {
            for y16_idx in (0..H as i32).step_by(16) {
                for x16_idx in (0..W as i32).step_by(16) {
                    let mut avg = [0i32; 4];
                    // SAFETY: buf[offset..] has at least H rows of STRIDE bytes where W + offset <= STRIDE.
                    unsafe {
                        aom_avg_8x8_quad_c(
                            buf.as_ptr().add(offset),
                            STRIDE as i32,
                            x16_idx,
                            y16_idx,
                            avg.as_mut_ptr(),
                        );
                    }
                    h.update_i32_le(&avg);
                }
            }
        }
    }
    rec.record_scalar("avg/avg_8x8_quad", h.finalize_hex());
}

fn run_av1_scale(rec: &mut GoldenRecorder) {
    // Matches upstream test/av1_scale_test.cc ResizeAndExtendTest.
    const BUF_FILLER: u8 = 123;
    const BUF_MAX: i32 = (BUF_FILLER - 1) as i32;

    let fill_plane = |buf: *mut u8, width: i32, height: i32, stride: i32| {
        for y in 0..height {
            for x in 0..width {
                let val = ((x + width * y) % BUF_MAX) as u8;
                // SAFETY: caller passes an allocated YV12 plane of at least height * stride bytes.
                unsafe {
                    *buf.offset((x + y * stride) as isize) = val;
                }
            }
        }
    };

    let cases: &[(i32, i32, i32, i32)] = &[
        (16, 16, 16, 16),
        (32, 24, 16, 12),
        (16, 12, 32, 24),
        (34, 26, 18, 14),
        (68, 34, 34, 18),
        (12, 10, 24, 20),
        (32, 32, 8, 8),
        (8, 8, 32, 32),
        (24, 18, 36, 26),
        (30, 22, 20, 14),
    ];

    let mut h = Sha256::new();
    for &filter in &[EIGHTTAP_REGULAR, EIGHTTAP_SMOOTH, BILINEAR] {
        for &dst_border in &[0, AOM_BORDER_IN_PIXELS] {
            for &phase_scaler in &[0, 4, 8, 15] {
                for &(src_w, src_h, dst_w, dst_h) in cases {
                    // SAFETY: YV12_BUFFER_CONFIG is a C struct zero-initialized before
                    // aom_alloc_frame_buffer and freed with aom_free_frame_buffer below.
                    unsafe {
                        let mut src_img: YV12_BUFFER_CONFIG = core::mem::zeroed();
                        let mut dst_img: YV12_BUFFER_CONFIG = core::mem::zeroed();
                        assert_eq!(
                            aom_alloc_frame_buffer(
                                &mut src_img,
                                src_w,
                                src_h,
                                1,
                                1,
                                0,
                                AOM_BORDER_IN_PIXELS,
                                16,
                                false,
                                0,
                            ),
                            0
                        );
                        assert_eq!(
                            aom_alloc_frame_buffer(
                                &mut dst_img,
                                dst_w,
                                dst_h,
                                1,
                                1,
                                0,
                                dst_border,
                                16,
                                false,
                                0,
                            ),
                            0
                        );
                        core::slice::from_raw_parts_mut(src_img.buffer_alloc, src_img.frame_size)
                            .fill(BUF_FILLER);
                        core::slice::from_raw_parts_mut(dst_img.buffer_alloc, dst_img.frame_size)
                            .fill(BUF_FILLER);

                        fill_plane(
                            src_img.c2rust_unnamed_4.c2rust_unnamed.y_buffer,
                            src_img.c2rust_unnamed_1.c2rust_unnamed.y_crop_width,
                            src_img.c2rust_unnamed_2.c2rust_unnamed.y_crop_height,
                            src_img.c2rust_unnamed_3.c2rust_unnamed.y_stride,
                        );
                        fill_plane(
                            src_img.c2rust_unnamed_4.c2rust_unnamed.u_buffer,
                            src_img.c2rust_unnamed_1.c2rust_unnamed.uv_crop_width,
                            src_img.c2rust_unnamed_2.c2rust_unnamed.uv_crop_height,
                            src_img.c2rust_unnamed_3.c2rust_unnamed.uv_stride,
                        );
                        fill_plane(
                            src_img.c2rust_unnamed_4.c2rust_unnamed.v_buffer,
                            src_img.c2rust_unnamed_1.c2rust_unnamed.uv_crop_width,
                            src_img.c2rust_unnamed_2.c2rust_unnamed.uv_crop_height,
                            src_img.c2rust_unnamed_3.c2rust_unnamed.uv_stride,
                        );

                        av1_resize_and_extend_frame_c(&src_img, &mut dst_img, filter, phase_scaler, 3);

                        // Hash active plane rows (and borders when requested) deterministically.
                        let y_stride = dst_img.c2rust_unnamed_3.c2rust_unnamed.y_stride as usize;
                        let uv_stride = dst_img.c2rust_unnamed_3.c2rust_unnamed.uv_stride as usize;
                        let y_buf = dst_img.c2rust_unnamed_4.c2rust_unnamed.y_buffer;
                        let u_buf = dst_img.c2rust_unnamed_4.c2rust_unnamed.u_buffer;
                        let v_buf = dst_img.c2rust_unnamed_4.c2rust_unnamed.v_buffer;
                        let y_h = dst_img.c2rust_unnamed_2.c2rust_unnamed.y_crop_height as usize;
                        let y_w = dst_img.c2rust_unnamed_1.c2rust_unnamed.y_crop_width as usize;
                        let uv_h = dst_img.c2rust_unnamed_2.c2rust_unnamed.uv_crop_height as usize;
                        let uv_w = dst_img.c2rust_unnamed_1.c2rust_unnamed.uv_crop_width as usize;
                        for r in 0..y_h {
                            h.update(core::slice::from_raw_parts(y_buf.add(r * y_stride), y_w));
                        }
                        for r in 0..uv_h {
                            h.update(core::slice::from_raw_parts(u_buf.add(r * uv_stride), uv_w));
                            h.update(core::slice::from_raw_parts(v_buf.add(r * uv_stride), uv_w));
                        }
                        if dst_border > 0 {
                            // Sample border extension pixels around the Y plane too.
                            for dy in [-16isize, -1, y_h as isize, y_h as isize + 15] {
                                let row_ptr = y_buf.offset(dy * y_stride as isize - 16);
                                h.update(core::slice::from_raw_parts(row_ptr, y_w + 32));
                            }
                        }

                        aom_free_frame_buffer(&mut src_img);
                        aom_free_frame_buffer(&mut dst_img);
                    }
                }
            }
        }
    }
    rec.record_scalar("scale/resize_and_extend_frame", h.finalize_hex());
}

fn run_comp_mask_pred(rec: &mut GoldenRecorder) {
    // Matches upstream test/comp_mask_pred_test.cc (all 6 subjects).
    const MAX_SB: usize = 128;
    const MAX_SB_SQ: usize = MAX_SB * MAX_SB;
    const REF_BUF_LEN: usize = MAX_SB_SQ + 14 * MAX_SB + 49;
    const REF_ORIGIN: usize = 3 * MAX_SB + 3;

    const MASK_BSIZES: [u8; 9] = [
        BLOCK_8X8,
        BLOCK_8X16,
        BLOCK_8X32,
        BLOCK_16X8,
        BLOCK_16X16,
        BLOCK_16X32,
        BLOCK_32X8,
        BLOCK_32X16,
        BLOCK_32X32,
    ];
    const VALID_BSIZES: [u8; 18] = [
        BLOCK_4X4,
        BLOCK_8X8,
        BLOCK_8X16,
        BLOCK_8X32,
        BLOCK_16X8,
        BLOCK_16X16,
        BLOCK_16X32,
        BLOCK_32X8,
        BLOCK_32X16,
        BLOCK_32X32,
        BLOCK_32X64,
        BLOCK_64X32,
        BLOCK_64X64,
        BLOCK_64X128,
        BLOCK_128X64,
        BLOCK_128X128,
        BLOCK_16X64,
        BLOCK_64X16,
    ];
    const UPSAMPLED_BSIZES: [u8; 6] = [
        BLOCK_4X4,
        BLOCK_8X8,
        BLOCK_8X16,
        BLOCK_16X8,
        BLOCK_16X16,
        BLOCK_32X32,
    ];

    // SAFETY: idempotent static wedge-mask initialization.
    unsafe { av1_init_wedge_masks() };

    // 1. aom_comp_mask_pred_c
    {
        let mut rnd = ACMRandom::new();
        let mut pred = vec![0u8; MAX_SB_SQ];
        let mut ref_buf = vec![0u8; REF_BUF_LEN];
        let mut comp_pred = vec![0u8; (MAX_SB + 32) * MAX_SB];
        for v in pred.iter_mut() {
            *v = rnd.rand8();
        }
        for v in ref_buf.iter_mut() {
            *v = rnd.rand8();
        }
        let mut h = Sha256::new();
        for &bsize in &MASK_BSIZES {
            let w = BLOCK_SIZE_WIDE[bsize as usize];
            let bh = BLOCK_SIZE_HIGH[bsize as usize];
            for wedge_index in [0i8, 3, 7, 11, 15] {
                for inv in [0, 1] {
                    comp_pred.fill(0);
                    // SAFETY: buffers hold MAX_SB_SQ+ bytes and wedge_index < 16 is valid for MASK_BSIZES.
                    unsafe {
                        let mask = av1_get_contiguous_soft_mask(wedge_index, 1, bsize);
                        aom_comp_mask_pred_c(
                            comp_pred.as_mut_ptr(),
                            pred.as_ptr(),
                            w,
                            bh,
                            ref_buf.as_ptr().add(REF_ORIGIN),
                            MAX_SB as i32,
                            mask,
                            w,
                            inv,
                        );
                    }
                    h.update(&comp_pred[..(w * bh) as usize]);
                }
            }
        }
        rec.record_scalar("comp_pred/comp_mask_pred_lbd", h.finalize_hex());
    }

    // 2. aom_upsampled_pred_c
    {
        let mut rnd = ACMRandom::new();
        let mut ref_buf = vec![0u8; REF_BUF_LEN];
        let mut comp_pred = vec![0u8; (MAX_SB + 32) * MAX_SB];
        for v in ref_buf.iter_mut() {
            *v = rnd.rand8();
        }
        let mut h = Sha256::new();
        for &bsize in &UPSAMPLED_BSIZES {
            let w = BLOCK_SIZE_WIDE[bsize as usize];
            let bh = BLOCK_SIZE_HIGH[bsize as usize];
            for subpel_search in [1, 2] {
                for &suby in &[0, 2, 4, 7] {
                    for &subx in &[0, 1, 4, 6] {
                        comp_pred.fill(0);
                        // SAFETY: ref_buf has 3-pixel top/left and 4-pixel bottom/right halo for 8-tap filter.
                        unsafe {
                            aom_upsampled_pred_c(
                                core::ptr::null_mut(),
                                core::ptr::null(),
                                0,
                                0,
                                core::ptr::null(),
                                comp_pred.as_mut_ptr(),
                                w,
                                bh,
                                subx,
                                suby,
                                ref_buf.as_ptr().add(REF_ORIGIN),
                                MAX_SB as i32,
                                subpel_search,
                            );
                        }
                        h.update(&comp_pred[..(w * bh) as usize]);
                    }
                }
            }
        }
        rec.record_scalar("comp_pred/upsampled_pred_lbd", h.finalize_hex());
    }

    // 3. aom_comp_avg_pred_c
    {
        let mut rnd = ACMRandom::new();
        let mut pred = vec![0u8; MAX_SB_SQ];
        let mut ref_buf = vec![0u8; MAX_SB_SQ];
        let mut comp_pred = vec![0u8; MAX_SB_SQ];
        for v in pred.iter_mut() {
            *v = rnd.rand8();
        }
        for v in ref_buf.iter_mut() {
            *v = rnd.rand8();
        }
        let mut h = Sha256::new();
        for &bsize in &VALID_BSIZES {
            let w = BLOCK_SIZE_WIDE[bsize as usize];
            let bh = BLOCK_SIZE_HIGH[bsize as usize];
            comp_pred.fill(0);
            // SAFETY: all buffers hold MAX_SB_SQ bytes; stride is MAX_SB.
            unsafe {
                aom_comp_avg_pred_c(
                    comp_pred.as_mut_ptr(),
                    pred.as_ptr(),
                    w,
                    bh,
                    ref_buf.as_ptr(),
                    MAX_SB as i32,
                );
            }
            h.update(&comp_pred[..(w * bh) as usize]);
        }
        rec.record_scalar("comp_pred/comp_avg_pred_lbd", h.finalize_hex());
    }

    // 4. aom_highbd_comp_mask_pred_c
    {
        let mut rnd = ACMRandom::new();
        let mut pred = vec![0u16; MAX_SB_SQ];
        let mut ref_buf = vec![0u16; REF_BUF_LEN];
        let mut comp_pred = vec![0u16; (MAX_SB + 32) * MAX_SB];
        let mut h = Sha256::new();
        for &bd in &[8, 10, 12] {
            let sample_mask = ((1u32 << bd) - 1) as u16;
            for v in pred.iter_mut() {
                *v = rnd.rand16() & sample_mask;
            }
            for v in ref_buf.iter_mut() {
                *v = rnd.rand16() & sample_mask;
            }
            for &bsize in &MASK_BSIZES {
                let w = BLOCK_SIZE_WIDE[bsize as usize];
                let bh = BLOCK_SIZE_HIGH[bsize as usize];
                for wedge_index in [0i8, 5, 10, 15] {
                    for inv in [0, 1] {
                        comp_pred.fill(0);
                        // SAFETY: CONVERT_TO_BYTEPTR of u16 buffers holding MAX_SB_SQ+ samples.
                        unsafe {
                            let mask = av1_get_contiguous_soft_mask(wedge_index, 1, bsize);
                            aom_highbd_comp_mask_pred_c(
                                to_byteptr_mut(comp_pred.as_mut_ptr()),
                                to_byteptr_const(pred.as_ptr()),
                                w,
                                bh,
                                to_byteptr_const(ref_buf.as_ptr().add(REF_ORIGIN)),
                                MAX_SB as i32,
                                mask,
                                w,
                                inv,
                            );
                        }
                        h.update_u16_le(&comp_pred[..(w * bh) as usize]);
                    }
                }
            }
        }
        rec.record_scalar("comp_pred/comp_mask_pred_hbd", h.finalize_hex());
    }

    // 5. aom_highbd_upsampled_pred_c
    {
        let mut rnd = ACMRandom::new();
        let mut ref_buf = vec![0u16; REF_BUF_LEN];
        let mut comp_pred = vec![0u16; (MAX_SB + 32) * MAX_SB];
        let mut h = Sha256::new();
        for &bd in &[8, 10, 12] {
            let sample_mask = ((1u32 << bd) - 1) as u16;
            for v in ref_buf.iter_mut() {
                *v = rnd.rand16() & sample_mask;
            }
            for &bsize in &UPSAMPLED_BSIZES {
                let w = BLOCK_SIZE_WIDE[bsize as usize];
                let bh = BLOCK_SIZE_HIGH[bsize as usize];
                for subpel_search in [1, 2] {
                    for &suby in &[0, 3, 6] {
                        for &subx in &[0, 2, 5] {
                            comp_pred.fill(0);
                            // SAFETY: CONVERT_TO_BYTEPTR of u16 buffers with 8-tap halo.
                            unsafe {
                                aom_highbd_upsampled_pred_c(
                                    core::ptr::null_mut(),
                                    core::ptr::null(),
                                    0,
                                    0,
                                    core::ptr::null(),
                                    to_byteptr_mut(comp_pred.as_mut_ptr()),
                                    w,
                                    bh,
                                    subx,
                                    suby,
                                    to_byteptr_const(ref_buf.as_ptr().add(REF_ORIGIN)),
                                    MAX_SB as i32,
                                    bd,
                                    subpel_search,
                                );
                            }
                            h.update_u16_le(&comp_pred[..(w * bh) as usize]);
                        }
                    }
                }
            }
        }
        rec.record_scalar("comp_pred/upsampled_pred_hbd", h.finalize_hex());
    }

    // 6. aom_highbd_comp_avg_pred_c
    {
        let mut rnd = ACMRandom::new();
        let mut pred = vec![0u16; MAX_SB_SQ];
        let mut ref_buf = vec![0u16; MAX_SB_SQ];
        let mut comp_pred = vec![0u16; MAX_SB_SQ];
        let mut h = Sha256::new();
        for &bd in &[8, 10, 12] {
            let sample_mask = ((1u32 << bd) - 1) as u16;
            for v in pred.iter_mut() {
                *v = rnd.rand16() & sample_mask;
            }
            for v in ref_buf.iter_mut() {
                *v = rnd.rand16() & sample_mask;
            }
            for &bsize in &VALID_BSIZES {
                let w = BLOCK_SIZE_WIDE[bsize as usize];
                let bh = BLOCK_SIZE_HIGH[bsize as usize];
                comp_pred.fill(0);
                // SAFETY: CONVERT_TO_BYTEPTR of u16 buffers holding MAX_SB_SQ samples.
                unsafe {
                    aom_highbd_comp_avg_pred_c(
                        to_byteptr_mut(comp_pred.as_mut_ptr()),
                        to_byteptr_const(pred.as_ptr()),
                        w,
                        bh,
                        to_byteptr_const(ref_buf.as_ptr()),
                        MAX_SB as i32,
                    );
                }
                h.update_u16_le(&comp_pred[..(w * bh) as usize]);
            }
        }
        rec.record_scalar("comp_pred/comp_avg_pred_hbd", h.finalize_hex());
    }
}

fn run_frame_resize(rec: &mut GoldenRecorder) {
    // Matches upstream test/frame_resize_test.cc (AV1ResizeYTest and AV1ResizeXTest).
    const MIN_PYRAMID_SIZE_LOG2: i32 = 3;
    const DIMS: [(i32, i32); 6] = [
        (34, 34),
        (256, 256),
        (258, 258),
        (282, 282),
        (286, 286),
        (320, 180),
    ];

    let n_levels = |w: i32, bh: i32| -> i32 {
        let m = w.min(bh) as u32;
        let msb = 31 - m.leading_zeros() as i32;
        (msb - MIN_PYRAMID_SIZE_LOG2).max(1)
    };

    // 1. av1_resize_vert_dir_c
    {
        let mut rnd = ACMRandom::new();
        let mut h = Sha256::new();
        for &(w, bh) in &DIMS {
            let src_len = ((w / 2) * bh) as usize;
            let dst_len = ((w * bh) / 4) as usize;
            let mut src = vec![0u8; src_len];
            let mut dst = vec![0u8; dst_len];
            for v in src.iter_mut() {
                *v = rnd.rand8();
            }
            for level in 1..n_levels(w, bh) {
                let w2 = w >> level;
                let h2 = bh >> level;
                dst.fill(0);
                // SAFETY: src holds (w/2)*bh >= w2*(h2*2) bytes; dst holds (w*bh)/4 >= w2*h2 bytes.
                let ok = unsafe {
                    av1_resize_vert_dir_c(
                        src.as_mut_ptr(),
                        dst.as_mut_ptr(),
                        w2,
                        h2 << 1,
                        h2,
                        w2,
                        0,
                    )
                };
                h.update(&[u8::from(ok)]);
                h.update(&dst[..(w2 * h2) as usize]);
            }
        }
        rec.record_scalar("frame_resize/resize_vert_dir", h.finalize_hex());
    }

    // 2. av1_resize_horz_dir_c
    {
        let mut rnd = ACMRandom::new();
        let mut h = Sha256::new();
        for &(w, bh) in &DIMS {
            let src_len = (w * bh) as usize;
            let dst_len = ((w * bh) / 2) as usize;
            let mut src = vec![0u8; src_len];
            let mut dst = vec![0u8; dst_len];
            for v in src.iter_mut() {
                *v = rnd.rand8();
            }
            for level in 1..n_levels(w, bh) {
                let w2 = w >> level;
                dst.fill(0);
                // SAFETY: src holds w*bh bytes with stride w >= w2*2; dst holds (w*bh)/2 >= w2*bh bytes.
                unsafe {
                    av1_resize_horz_dir_c(src.as_ptr(), w, dst.as_mut_ptr(), bh, w2 << 1, w2);
                }
                h.update(&dst[..(w2 * bh) as usize]);
            }
        }
        rec.record_scalar("frame_resize/resize_horz_dir", h.finalize_hex());
    }
}

fn run_pickrst(rec: &mut GoldenRecorder) {
    // Matches upstream test/pickrst_test.cc (all 4 subjects).
    const STRIDE: i32 = 96;
    const BUF_LEN: usize = (STRIDE * STRIDE) as usize;
    const R_PAIRS: [(i32, i32); 5] = [(0, 0), (1, 0), (0, 1), (1, 1), (2, 1)];

    // 1. av1_lowbd_pixel_proj_error_c
    {
        let mut rnd = ACMRandom::new();
        let mut src = vec![0u8; BUF_LEN];
        let mut dgd = vec![0u8; BUF_LEN];
        let mut flt0 = vec![0i32; BUF_LEN];
        let mut flt1 = vec![0i32; BUF_LEN];
        let mut h = Sha256::new();
        for &(extreme, w, bh) in &[
            (false, 16, 16),
            (false, 31, 25),
            (false, 64, 48),
            (false, 95, 73),
            (true, 64, 64),
        ] {
            for i in 0..BUF_LEN {
                if extreme {
                    dgd[i] = 0;
                    src[i] = 255;
                } else {
                    dgd[i] = rnd.rand8();
                    src[i] = rnd.rand8();
                }
                flt0[i] = rnd.rand15_signed() as i32;
                flt1[i] = rnd.rand15_signed() as i32;
            }
            for &(r0, r1) in &R_PAIRS {
                let mut xq = [
                    (rnd.rand8() % (1 << 7)) as i32,
                    (rnd.rand8() % (1 << 7)) as i32,
                ];
                let params = sgr_params_type {
                    r: [r0, r1],
                    s: [r0, r1],
                };
                // SAFETY: all 4 buffers hold STRIDE * STRIDE elements; w, bh <= STRIDE.
                let err = unsafe {
                    av1_lowbd_pixel_proj_error_c(
                        src.as_ptr(),
                        w,
                        bh,
                        STRIDE,
                        dgd.as_ptr(),
                        STRIDE,
                        flt0.as_mut_ptr(),
                        STRIDE,
                        flt1.as_mut_ptr(),
                        STRIDE,
                        xq.as_mut_ptr(),
                        &params,
                    )
                };
                h.update_i64_val(err);
            }
        }
        rec.record_scalar("pickrst/pixel_proj_error_lbd", h.finalize_hex());
    }

    // 2. av1_highbd_pixel_proj_error_c
    {
        let mut rnd = ACMRandom::new();
        let mut src = vec![0u16; BUF_LEN];
        let mut dgd = vec![0u16; BUF_LEN];
        let mut flt0 = vec![0i32; BUF_LEN];
        let mut flt1 = vec![0i32; BUF_LEN];
        let mut h = Sha256::new();
        for &(extreme, w, bh) in &[
            (false, 16, 16),
            (false, 31, 25),
            (false, 64, 48),
            (false, 95, 73),
            (true, 64, 64),
        ] {
            for i in 0..BUF_LEN {
                if extreme {
                    dgd[i] = 0;
                    src[i] = (1 << 12) - 1;
                } else {
                    dgd[i] = rnd.rand16() & ((1 << 12) - 1);
                    src[i] = rnd.rand16() & ((1 << 12) - 1);
                }
                flt0[i] = rnd.rand15_signed() as i32;
                flt1[i] = rnd.rand15_signed() as i32;
            }
            for &(r0, r1) in &R_PAIRS {
                let mut xq = [
                    (rnd.rand8() % (1 << 7)) as i32,
                    (rnd.rand8() % (1 << 7)) as i32,
                ];
                let params = sgr_params_type {
                    r: [r0, r1],
                    s: [r0, r1],
                };
                // SAFETY: CONVERT_TO_BYTEPTR of u16 buffers and i32 filter buffers of STRIDE * STRIDE.
                let err = unsafe {
                    av1_highbd_pixel_proj_error_c(
                        to_byteptr_const(src.as_ptr()),
                        w,
                        bh,
                        STRIDE,
                        to_byteptr_const(dgd.as_ptr()),
                        STRIDE,
                        flt0.as_mut_ptr(),
                        STRIDE,
                        flt1.as_mut_ptr(),
                        STRIDE,
                        xq.as_mut_ptr(),
                        &params,
                    )
                };
                h.update_i64_val(err);
            }
        }
        rec.record_scalar("pickrst/pixel_proj_error_hbd", h.finalize_hex());
    }

    // 3. av1_calc_proj_params_c
    {
        let mut rnd = ACMRandom::new();
        let mut src = vec![0u8; BUF_LEN];
        let mut dgd = vec![0u8; BUF_LEN];
        let mut flt0 = vec![0i32; BUF_LEN];
        let mut flt1 = vec![0i32; BUF_LEN];
        let mut h = Sha256::new();
        for &(extreme, w, bh) in &[
            (false, 16, 16),
            (false, 40, 32),
            (false, 88, 64),
            (true, 96, 96),
        ] {
            for i in 0..BUF_LEN {
                if extreme {
                    dgd[i] = 0;
                    src[i] = 255;
                } else {
                    dgd[i] = rnd.rand8();
                    src[i] = rnd.rand8();
                }
                flt0[i] = rnd.rand15_signed() as i32;
                flt1[i] = rnd.rand15_signed() as i32;
            }
            for &(r0, r1) in &[(1, 1), (1, 0), (0, 1), (2, 1)] {
                let mut h_mat = [[0i64; 2]; 2];
                let mut c_vec = [0i64; 2];
                let params = sgr_params_type {
                    r: [r0, r1],
                    s: [r0, r1],
                };
                // SAFETY: all 4 buffers hold STRIDE * STRIDE elements; w, bh <= STRIDE.
                unsafe {
                    av1_calc_proj_params_c(
                        src.as_ptr(),
                        w,
                        bh,
                        STRIDE,
                        dgd.as_ptr(),
                        STRIDE,
                        flt0.as_mut_ptr(),
                        STRIDE,
                        flt1.as_mut_ptr(),
                        STRIDE,
                        h_mat.as_mut_ptr(),
                        c_vec.as_mut_ptr(),
                        &params,
                    );
                }
                h.update_i64_val(h_mat[0][0]);
                h.update_i64_val(h_mat[0][1]);
                h.update_i64_val(h_mat[1][0]);
                h.update_i64_val(h_mat[1][1]);
                h.update_i64_val(c_vec[0]);
                h.update_i64_val(c_vec[1]);
            }
        }
        rec.record_scalar("pickrst/calc_proj_params_lbd", h.finalize_hex());
    }

    // 4. av1_calc_proj_params_high_bd_c
    {
        let mut rnd = ACMRandom::new();
        let mut src = vec![0u16; BUF_LEN];
        let mut dgd = vec![0u16; BUF_LEN];
        let mut flt0 = vec![0i32; BUF_LEN];
        let mut flt1 = vec![0i32; BUF_LEN];
        let mut h = Sha256::new();
        for &(extreme, w, bh) in &[
            (false, 16, 16),
            (false, 40, 32),
            (false, 88, 64),
            (true, 96, 96),
        ] {
            for i in 0..BUF_LEN {
                if extreme {
                    dgd[i] = 0;
                    src[i] = 4095;
                } else {
                    dgd[i] = rnd.rand16() % 4095;
                    src[i] = rnd.rand16() % 4095;
                }
                flt0[i] = rnd.rand15_signed() as i32;
                flt1[i] = rnd.rand15_signed() as i32;
            }
            for &(r0, r1) in &[(1, 1), (1, 0), (0, 1), (2, 1)] {
                let mut h_mat = [[0i64; 2]; 2];
                let mut c_vec = [0i64; 2];
                let params = sgr_params_type {
                    r: [r0, r1],
                    s: [r0, r1],
                };
                // SAFETY: CONVERT_TO_BYTEPTR of u16 buffers and i32 filter buffers of STRIDE * STRIDE.
                unsafe {
                    av1_calc_proj_params_high_bd_c(
                        to_byteptr_const(src.as_ptr()),
                        w,
                        bh,
                        STRIDE,
                        to_byteptr_const(dgd.as_ptr()),
                        STRIDE,
                        flt0.as_mut_ptr(),
                        STRIDE,
                        flt1.as_mut_ptr(),
                        STRIDE,
                        h_mat.as_mut_ptr(),
                        c_vec.as_mut_ptr(),
                        &params,
                    );
                }
                h.update_i64_val(h_mat[0][0]);
                h.update_i64_val(h_mat[0][1]);
                h.update_i64_val(h_mat[1][0]);
                h.update_i64_val(h_mat[1][1]);
                h.update_i64_val(c_vec[0]);
                h.update_i64_val(c_vec[1]);
            }
        }
        rec.record_scalar("pickrst/calc_proj_params_hbd", h.finalize_hex());
    }
}

fn run_reconinter(rec: &mut GoldenRecorder) {
    // Matches upstream test/reconinter_test.cc (all 3 subjects).
    const MAX_SB_SQ: usize = 128 * 128;
    const BSIZES: [u8; 12] = [
        BLOCK_4X4,
        BLOCK_4X8,
        BLOCK_8X4,
        BLOCK_4X16,
        BLOCK_16X4,
        BLOCK_8X8,
        BLOCK_8X16,
        BLOCK_16X8,
        BLOCK_16X16,
        BLOCK_32X16,
        BLOCK_32X32,
        BLOCK_64X64,
    ];

    // 1. av1_build_compound_diffwtd_mask_c
    {
        let mut rnd = ACMRandom::new();
        let mut mask = Aligned32([0u8; MAX_SB_SQ]);
        let mut src0 = Aligned32([0u8; MAX_SB_SQ]);
        let mut src1 = Aligned32([0u8; MAX_SB_SQ]);
        let mut h = Sha256::new();
        for &bsize in &BSIZES {
            let w = BLOCK_SIZE_WIDE[bsize as usize];
            let bh = BLOCK_SIZE_HIGH[bsize as usize];
            let n = (w * bh) as usize;
            for i in 0..n {
                src0.0[i] = rnd.rand8();
                src1.0[i] = rnd.rand8();
            }
            for &mask_type in &[DIFFWTD_38, DIFFWTD_38_INV] {
                mask.0[..n].fill(0);
                // SAFETY: aligned buffers hold MAX_SB_SQ >= w * bh bytes.
                unsafe {
                    av1_build_compound_diffwtd_mask_c(
                        mask.0.as_mut_ptr(),
                        mask_type,
                        src0.0.as_ptr(),
                        w,
                        src1.0.as_ptr(),
                        w,
                        bh,
                        w,
                    );
                }
                h.update(&mask.0[..n]);
            }
        }
        rec.record_scalar("reconinter/build_compound_diffwtd_mask_lbd", h.finalize_hex());
    }

    // 2. av1_build_compound_diffwtd_mask_highbd_c
    {
        let mut rnd = ACMRandom::new();
        let mut mask = Aligned32([0u8; MAX_SB_SQ]);
        let mut src0 = Aligned32([0u16; MAX_SB_SQ]);
        let mut src1 = Aligned32([0u16; MAX_SB_SQ]);
        let mut h = Sha256::new();
        for &bd in &[8, 10, 12] {
            let sample_mask = ((1u32 << bd) - 1) as u16;
            for &bsize in &BSIZES {
                let w = BLOCK_SIZE_WIDE[bsize as usize];
                let bh = BLOCK_SIZE_HIGH[bsize as usize];
                let n = (w * bh) as usize;
                for i in 0..n {
                    src0.0[i] = rnd.rand16() & sample_mask;
                    src1.0[i] = rnd.rand16() & sample_mask;
                }
                for &mask_type in &[DIFFWTD_38, DIFFWTD_38_INV] {
                    mask.0[..n].fill(0);
                    // SAFETY: CONVERT_TO_BYTEPTR of aligned u16 buffers holding MAX_SB_SQ >= w * bh samples.
                    unsafe {
                        av1_build_compound_diffwtd_mask_highbd_c(
                            mask.0.as_mut_ptr(),
                            mask_type,
                            to_byteptr_const(src0.0.as_ptr()),
                            w,
                            to_byteptr_const(src1.0.as_ptr()),
                            w,
                            bh,
                            w,
                            bd,
                        );
                    }
                    h.update(&mask.0[..n]);
                }
            }
        }
        rec.record_scalar("reconinter/build_compound_diffwtd_mask_hbd", h.finalize_hex());
    }

    // 3. av1_build_compound_diffwtd_mask_d16_c
    {
        let mut rnd = ACMRandom::new();
        let mut mask = Aligned32([0u8; 2 * MAX_SB_SQ]);
        let mut src0 = Aligned32([0u16; MAX_SB_SQ]);
        let mut src1 = Aligned32([0u16; MAX_SB_SQ]);
        let mut h = Sha256::new();
        for &bd in &[8, 10, 12] {
            let mut cp = conv_params_compound(0, core::ptr::null_mut(), 0, 1, bd);
            let in_precision = bd + 2 * 7 - cp.round_0 - cp.round_1 + 2;
            let sample_mask = ((1u32 << in_precision.min(16)) - 1) as u16;
            for &bsize in &BSIZES {
                let w = BLOCK_SIZE_WIDE[bsize as usize];
                let bh = BLOCK_SIZE_HIGH[bsize as usize];
                let n = (w * bh) as usize;
                for i in 0..n {
                    src0.0[i] = rnd.rand16() & sample_mask;
                    src1.0[i] = rnd.rand16() & sample_mask;
                }
                for &mask_type in &[DIFFWTD_38, DIFFWTD_38_INV] {
                    mask.0[..n].fill(0);
                    // SAFETY: aligned buffers hold MAX_SB_SQ >= w * bh elements.
                    unsafe {
                        av1_build_compound_diffwtd_mask_d16_c(
                            mask.0.as_mut_ptr(),
                            mask_type,
                            src0.0.as_ptr(),
                            w,
                            src1.0.as_ptr(),
                            w,
                            bh,
                            w,
                            &mut cp,
                            bd,
                        );
                    }
                    h.update(&mask.0[..n]);
                }
            }
        }
        rec.record_scalar("reconinter/build_compound_diffwtd_mask_d16", h.finalize_hex());
    }
}

pub(crate) fn run(rec: &mut GoldenRecorder) {
    run_avg_quad(rec);
    run_av1_scale(rec);
    run_comp_mask_pred(rec);
    run_frame_resize(rec);
    run_pickrst(rec);
    run_reconinter(rec);
}
