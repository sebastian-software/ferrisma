//! Runtime detection and the per-level entry points. The only module that
//! calls `#[target_feature]` functions; each call sits in an `unsafe` block
//! justified by `table`, which hands out a level's entries only after
//! `supports` confirmed the machine can run them.

#![allow(unsafe_code)]

use crate::lanes::Scalar;
use crate::{
    IsaLevel, RgbPlane, RgbToYuvParams, Taps, YuvPlanesMut, YuvRow, YuvToRgbParams, body,
    rgb_to_yuv, yuv_to_rgb,
};

type UnsharpMaskFn = fn(&[f32], &[f32], f32, f32, bool, &mut [f32]);

#[derive(Clone, Copy)]
pub(crate) struct Table {
    pub horizontal_rgba: fn(&[f32], &Taps, &mut [f32]),
    pub axpy: fn(&mut [f32], &[f32], f32),
    pub vertical_rgba: fn(&[&[f32]], &[f32], &mut [f32]),
    pub vertical_rgba_add: fn(&[&[f32]], &[f32], &mut [f32]),
    pub srgb_to_linear: fn(&[f32], &mut [f64]),
    pub linear_to_srgb_u16: fn(&[f32], u16, &mut [u16]),
    pub linear_rgba_to_srgb8_opaque: fn(&[f32], &mut [u8]),
    pub pq_eotf_unit: fn(&[f32], &mut [f64]),
    pub pq_eotf_unit_f64: fn(&[f64], &mut [f64]),
    pub pq_oetf_unit_f64: fn(&[f64], &mut [f64]),
    pub hlg_inverse_oetf: fn(&[f32], &mut [f64]),
    pub pow_positive_f64: fn(&[f64], f64, &mut [f64]),
    pub linear_to_pq_u16: fn(&[f32], u16, &mut [u16]),
    pub linear_to_hlg_u16: fn(&[f32], u16, &mut [u16]),
    pub rgb_u8_to_yuv_u8: fn(&RgbToYuvParams, RgbPlane<'_, u8>, YuvPlanesMut<'_, u8>),
    pub rgb_u8_to_yuv_u16: fn(&RgbToYuvParams, RgbPlane<'_, u8>, YuvPlanesMut<'_, u16>),
    pub rgb_u16_to_yuv_u16: fn(&RgbToYuvParams, RgbPlane<'_, u16>, YuvPlanesMut<'_, u16>),
    pub yuv_u8_to_rgb_u8_row: fn(&YuvToRgbParams, YuvRow<'_, u8>, &mut [u8]),
    pub yuv_u16_to_rgb_u16_row: fn(&YuvToRgbParams, YuvRow<'_, u16>, &mut [u16]),
    pub gaussian_horizontal_rgba: fn(&[f32], &[f32], &mut [f32]),
    pub unsharp_mask_rgba: UnsharpMaskFn,
}

/// The seven x86-64 CPU features enabled on `avx512::*_entry`:
/// `avx512f`, `avx512bw`, `avx512cd`, `avx512dq`, `avx512vl`, `avx2`, and `fma`.
/// Requiring `avx2` explicitly guards `avx512::rgb_*_to_yuv_*_entry` (which
/// delegates to `Avx2`) even on virtualized CPUs that advertise AVX-512 flags
/// while masking AVX2.
#[cfg(any(target_arch = "x86_64", test))]
fn has_avx512_features(features: [bool; 7]) -> bool {
    features.into_iter().all(|present| present)
}

pub(crate) fn supports(level: IsaLevel) -> bool {
    #[cfg(any(target_arch = "aarch64", target_arch = "x86_64"))]
    let cpu = ferrisma_simd::cpu::CpuFeatures::detect();
    match level {
        IsaLevel::Scalar => true,
        #[cfg(target_arch = "aarch64")]
        IsaLevel::Neon => cpu.neon,
        #[cfg(target_arch = "aarch64")]
        IsaLevel::Sve2 => cpu.sve2,
        #[cfg(target_arch = "x86_64")]
        IsaLevel::Avx2 => cpu.avx2 && cpu.fma,
        #[cfg(target_arch = "x86_64")]
        IsaLevel::Avx512 => has_avx512_features([
            cpu.avx512f,
            cpu.avx512bw,
            cpu.avx512cd,
            cpu.avx512dq,
            cpu.avx512vl,
            cpu.avx2,
            cpu.fma,
        ]),
        #[allow(unreachable_patterns, reason = "the other architecture's levels")]
        _ => false,
    }
}

pub(crate) fn detect_machine() -> IsaLevel {
    [
        IsaLevel::Avx512,
        IsaLevel::Avx2,
        IsaLevel::Sve2,
        IsaLevel::Neon,
    ]
    .into_iter()
    .find(|&level| supports(level))
    .unwrap_or(IsaLevel::Scalar)
}

/// The portable entries, available on every machine.
pub(crate) fn scalar_table() -> Table {
    Table {
        horizontal_rgba: body::horizontal_rgba::<Scalar>,
        axpy: body::axpy::<Scalar>,
        vertical_rgba: body::vertical_rgba::<Scalar>,
        vertical_rgba_add: body::vertical_rgba_add::<Scalar>,
        srgb_to_linear: body::srgb_to_linear::<Scalar>,
        linear_to_srgb_u16: body::linear_to_srgb_u16::<Scalar>,
        linear_rgba_to_srgb8_opaque: body::linear_rgba_to_srgb8_opaque_scalar,
        pq_eotf_unit: body::pq_eotf_unit::<Scalar>,
        pq_eotf_unit_f64: body::pq_eotf_unit_f64::<Scalar>,
        pq_oetf_unit_f64: body::pq_oetf_unit_f64::<Scalar>,
        hlg_inverse_oetf: body::hlg_inverse_oetf::<Scalar>,
        pow_positive_f64: body::pow_positive_f64::<Scalar>,
        linear_to_pq_u16: body::linear_to_pq_u16::<Scalar>,
        linear_to_hlg_u16: body::linear_to_hlg_u16::<Scalar>,
        rgb_u8_to_yuv_u8: rgb_to_yuv::rgb_u8_to_yuv_u8::<Scalar>,
        rgb_u8_to_yuv_u16: rgb_to_yuv::rgb_u8_to_yuv_u16::<Scalar>,
        rgb_u16_to_yuv_u16: rgb_to_yuv::rgb_u16_to_yuv_u16::<Scalar>,
        yuv_u8_to_rgb_u8_row: yuv_to_rgb::yuv_u8_to_rgb_u8_row::<Scalar>,
        yuv_u16_to_rgb_u16_row: yuv_to_rgb::yuv_u16_to_rgb_u16_row::<Scalar>,
        gaussian_horizontal_rgba: body::gaussian_horizontal_rgba::<Scalar>,
        unsharp_mask_rgba: body::unsharp_mask_rgba::<Scalar>,
    }
}

/// Entries for `level`, or `None` if it is not implemented or the machine
/// cannot run it. This check is what makes the wrappers below sound.
pub(crate) fn table(level: IsaLevel) -> Option<Table> {
    if !level.is_implemented() || !supports(level) {
        return None;
    }
    match level {
        IsaLevel::Scalar => Some(scalar_table()),
        #[cfg(target_arch = "aarch64")]
        IsaLevel::Neon => Some(Table {
            horizontal_rgba: neon::horizontal_rgba,
            axpy: neon::axpy,
            vertical_rgba: neon::vertical_rgba,
            vertical_rgba_add: neon::vertical_rgba_add,
            srgb_to_linear: neon::srgb_to_linear,
            linear_to_srgb_u16: neon::linear_to_srgb_u16,
            linear_rgba_to_srgb8_opaque: neon::linear_rgba_to_srgb8_opaque,
            pq_eotf_unit: neon::pq_eotf_unit,
            pq_eotf_unit_f64: neon::pq_eotf_unit_f64,
            pq_oetf_unit_f64: neon::pq_oetf_unit_f64,
            hlg_inverse_oetf: neon::hlg_inverse_oetf,
            pow_positive_f64: neon::pow_positive_f64,
            linear_to_pq_u16: neon::linear_to_pq_u16,
            linear_to_hlg_u16: neon::linear_to_hlg_u16,
            rgb_u8_to_yuv_u8: neon::rgb_u8_to_yuv_u8,
            rgb_u8_to_yuv_u16: neon::rgb_u8_to_yuv_u16,
            rgb_u16_to_yuv_u16: neon::rgb_u16_to_yuv_u16,
            yuv_u8_to_rgb_u8_row: neon::yuv_u8_to_rgb_u8_row,
            yuv_u16_to_rgb_u16_row: neon::yuv_u16_to_rgb_u16_row,
            gaussian_horizontal_rgba: neon::gaussian_horizontal_rgba,
            unsharp_mask_rgba: neon::unsharp_mask_rgba,
        }),
        #[cfg(target_arch = "x86_64")]
        IsaLevel::Avx2 => Some(Table {
            horizontal_rgba: avx2::horizontal_rgba,
            axpy: avx2::axpy,
            vertical_rgba: avx2::vertical_rgba,
            vertical_rgba_add: avx2::vertical_rgba_add,
            srgb_to_linear: avx2::srgb_to_linear,
            linear_to_srgb_u16: avx2::linear_to_srgb_u16,
            linear_rgba_to_srgb8_opaque: avx2::linear_rgba_to_srgb8_opaque,
            pq_eotf_unit: avx2::pq_eotf_unit,
            pq_eotf_unit_f64: avx2::pq_eotf_unit_f64,
            pq_oetf_unit_f64: avx2::pq_oetf_unit_f64,
            hlg_inverse_oetf: avx2::hlg_inverse_oetf,
            pow_positive_f64: avx2::pow_positive_f64,
            linear_to_pq_u16: avx2::linear_to_pq_u16,
            linear_to_hlg_u16: avx2::linear_to_hlg_u16,
            rgb_u8_to_yuv_u8: avx2::rgb_u8_to_yuv_u8,
            rgb_u8_to_yuv_u16: avx2::rgb_u8_to_yuv_u16,
            rgb_u16_to_yuv_u16: avx2::rgb_u16_to_yuv_u16,
            yuv_u8_to_rgb_u8_row: avx2::yuv_u8_to_rgb_u8_row,
            yuv_u16_to_rgb_u16_row: avx2::yuv_u16_to_rgb_u16_row,
            gaussian_horizontal_rgba: avx2::gaussian_horizontal_rgba,
            unsharp_mask_rgba: avx2::unsharp_mask_rgba,
        }),
        #[cfg(target_arch = "x86_64")]
        IsaLevel::Avx512 => Some(Table {
            horizontal_rgba: avx512::horizontal_rgba,
            axpy: avx512::axpy,
            vertical_rgba: avx512::vertical_rgba,
            vertical_rgba_add: avx512::vertical_rgba_add,
            srgb_to_linear: avx512::srgb_to_linear,
            linear_to_srgb_u16: avx512::linear_to_srgb_u16,
            linear_rgba_to_srgb8_opaque: avx512::linear_rgba_to_srgb8_opaque,
            pq_eotf_unit: avx512::pq_eotf_unit,
            pq_eotf_unit_f64: avx512::pq_eotf_unit_f64,
            pq_oetf_unit_f64: avx512::pq_oetf_unit_f64,
            hlg_inverse_oetf: avx512::hlg_inverse_oetf,
            pow_positive_f64: avx512::pow_positive_f64,
            linear_to_pq_u16: avx512::linear_to_pq_u16,
            linear_to_hlg_u16: avx512::linear_to_hlg_u16,
            rgb_u8_to_yuv_u8: avx512::rgb_u8_to_yuv_u8,
            rgb_u8_to_yuv_u16: avx512::rgb_u8_to_yuv_u16,
            rgb_u16_to_yuv_u16: avx512::rgb_u16_to_yuv_u16,
            yuv_u8_to_rgb_u8_row: avx512::yuv_u8_to_rgb_u8_row,
            yuv_u16_to_rgb_u16_row: avx512::yuv_u16_to_rgb_u16_row,
            gaussian_horizontal_rgba: avx512::gaussian_horizontal_rgba,
            unsharp_mask_rgba: avx512::unsharp_mask_rgba,
        }),
        _ => None,
    }
}

#[cfg(target_arch = "aarch64")]
mod neon {
    use crate::lanes::Neon;
    use crate::{
        RgbPlane, RgbToYuvParams, Taps, YuvPlanesMut, YuvRow, YuvToRgbParams, body, rgb_to_yuv,
        yuv_to_rgb,
    };

    #[target_feature(enable = "neon")]
    fn horizontal_rgba_entry(source: &[f32], taps: &Taps, out: &mut [f32]) {
        body::horizontal_rgba::<Neon>(source, taps, out);
    }

    #[target_feature(enable = "neon")]
    fn axpy_entry(acc: &mut [f32], row: &[f32], weight: f32) {
        body::axpy::<Neon>(acc, row, weight);
    }

    #[target_feature(enable = "neon")]
    fn vertical_rgba_entry(rows: &[&[f32]], weights: &[f32], out: &mut [f32]) {
        body::vertical_rgba::<Neon>(rows, weights, out);
    }

    #[target_feature(enable = "neon")]
    fn vertical_rgba_add_entry(rows: &[&[f32]], weights: &[f32], acc: &mut [f32]) {
        body::vertical_rgba_add::<Neon>(rows, weights, acc);
    }

    #[target_feature(enable = "neon")]
    fn srgb_to_linear_entry(src: &[f32], dst: &mut [f64]) {
        body::srgb_to_linear::<Neon>(src, dst);
    }

    #[target_feature(enable = "neon")]
    fn linear_to_srgb_u16_entry(linear: &[f32], max: u16, out: &mut [u16]) {
        body::linear_to_srgb_u16::<Neon>(linear, max, out);
    }

    #[target_feature(enable = "neon")]
    fn linear_rgba_to_srgb8_opaque_entry(linear: &[f32], out: &mut [u8]) {
        body::linear_rgba_to_srgb8_opaque::<Neon>(linear, out);
    }

    #[target_feature(enable = "neon")]
    fn pq_eotf_unit_entry(src: &[f32], dst: &mut [f64]) {
        body::pq_eotf_unit::<Neon>(src, dst);
    }

    #[target_feature(enable = "neon")]
    fn pq_eotf_unit_f64_entry(src: &[f64], dst: &mut [f64]) {
        body::pq_eotf_unit_f64::<Neon>(src, dst);
    }

    #[target_feature(enable = "neon")]
    fn pq_oetf_unit_f64_entry(src: &[f64], dst: &mut [f64]) {
        body::pq_oetf_unit_f64::<Neon>(src, dst);
    }

    #[target_feature(enable = "neon")]
    fn hlg_inverse_oetf_entry(src: &[f32], dst: &mut [f64]) {
        body::hlg_inverse_oetf::<Neon>(src, dst);
    }

    #[target_feature(enable = "neon")]
    fn pow_positive_f64_entry(base: &[f64], exp: f64, dst: &mut [f64]) {
        body::pow_positive_f64::<Neon>(base, exp, dst);
    }

    #[target_feature(enable = "neon")]
    fn linear_to_pq_u16_entry(linear: &[f32], max: u16, out: &mut [u16]) {
        body::linear_to_pq_u16::<Neon>(linear, max, out);
    }

    #[target_feature(enable = "neon")]
    fn linear_to_hlg_u16_entry(linear: &[f32], max: u16, out: &mut [u16]) {
        body::linear_to_hlg_u16::<Neon>(linear, max, out);
    }

    #[target_feature(enable = "neon")]
    fn rgb_u8_to_yuv_u8_entry(
        params: &RgbToYuvParams,
        src: RgbPlane<'_, u8>,
        dst: YuvPlanesMut<'_, u8>,
    ) {
        rgb_to_yuv::rgb_u8_to_yuv_u8::<Neon>(params, src, dst);
    }

    #[target_feature(enable = "neon")]
    fn rgb_u8_to_yuv_u16_entry(
        params: &RgbToYuvParams,
        src: RgbPlane<'_, u8>,
        dst: YuvPlanesMut<'_, u16>,
    ) {
        rgb_to_yuv::rgb_u8_to_yuv_u16::<Neon>(params, src, dst);
    }

    #[target_feature(enable = "neon")]
    fn rgb_u16_to_yuv_u16_entry(
        params: &RgbToYuvParams,
        src: RgbPlane<'_, u16>,
        dst: YuvPlanesMut<'_, u16>,
    ) {
        rgb_to_yuv::rgb_u16_to_yuv_u16::<Neon>(params, src, dst);
    }

    #[target_feature(enable = "neon")]
    fn yuv_u8_to_rgb_u8_row_entry(params: &YuvToRgbParams, src: YuvRow<'_, u8>, out: &mut [u8]) {
        yuv_to_rgb::yuv_u8_to_rgb_u8_row::<Neon>(params, src, out);
    }

    #[target_feature(enable = "neon")]
    fn yuv_u16_to_rgb_u16_row_entry(
        params: &YuvToRgbParams,
        src: YuvRow<'_, u16>,
        out: &mut [u16],
    ) {
        yuv_to_rgb::yuv_u16_to_rgb_u16_row::<Neon>(params, src, out);
    }

    #[target_feature(enable = "neon")]
    fn gaussian_horizontal_rgba_entry(source: &[f32], half_weights: &[f32], out: &mut [f32]) {
        body::gaussian_horizontal_rgba::<Neon>(source, half_weights, out);
    }

    #[target_feature(enable = "neon")]
    fn unsharp_mask_rgba_entry(
        orig: &[f32],
        blurred: &[f32],
        amount: f32,
        threshold: f32,
        premultiplied_alpha: bool,
        out: &mut [f32],
    ) {
        body::unsharp_mask_rgba::<Neon>(orig, blurred, amount, threshold, premultiplied_alpha, out);
    }

    pub(super) fn horizontal_rgba(source: &[f32], taps: &Taps, out: &mut [f32]) {
        // SAFETY: this wrapper is only placed in a `Table` by `table` after
        // `supports(IsaLevel::Neon)` returned true.
        unsafe { horizontal_rgba_entry(source, taps, out) }
    }

    pub(super) fn axpy(acc: &mut [f32], row: &[f32], weight: f32) {
        // SAFETY: as for `horizontal_rgba`.
        unsafe { axpy_entry(acc, row, weight) }
    }

    pub(super) fn vertical_rgba(rows: &[&[f32]], weights: &[f32], out: &mut [f32]) {
        // SAFETY: as for `horizontal_rgba`.
        unsafe { vertical_rgba_entry(rows, weights, out) }
    }

    pub(super) fn vertical_rgba_add(rows: &[&[f32]], weights: &[f32], acc: &mut [f32]) {
        // SAFETY: as for `horizontal_rgba`.
        unsafe { vertical_rgba_add_entry(rows, weights, acc) }
    }

    pub(super) fn srgb_to_linear(src: &[f32], dst: &mut [f64]) {
        // SAFETY: as for `horizontal_rgba`.
        unsafe { srgb_to_linear_entry(src, dst) }
    }

    pub(super) fn linear_to_srgb_u16(linear: &[f32], max: u16, out: &mut [u16]) {
        // SAFETY: as for `horizontal_rgba`.
        unsafe { linear_to_srgb_u16_entry(linear, max, out) }
    }

    pub(super) fn linear_rgba_to_srgb8_opaque(linear: &[f32], out: &mut [u8]) {
        // SAFETY: as for `horizontal_rgba`.
        unsafe { linear_rgba_to_srgb8_opaque_entry(linear, out) }
    }

    pub(super) fn pq_eotf_unit(src: &[f32], dst: &mut [f64]) {
        // SAFETY: as for `horizontal_rgba`.
        unsafe { pq_eotf_unit_entry(src, dst) }
    }

    pub(super) fn pq_eotf_unit_f64(src: &[f64], dst: &mut [f64]) {
        // SAFETY: as for `horizontal_rgba`.
        unsafe { pq_eotf_unit_f64_entry(src, dst) }
    }

    pub(super) fn pq_oetf_unit_f64(src: &[f64], dst: &mut [f64]) {
        // SAFETY: as for `horizontal_rgba`.
        unsafe { pq_oetf_unit_f64_entry(src, dst) }
    }

    pub(super) fn hlg_inverse_oetf(src: &[f32], dst: &mut [f64]) {
        // SAFETY: as for `horizontal_rgba`.
        unsafe { hlg_inverse_oetf_entry(src, dst) }
    }

    pub(super) fn pow_positive_f64(base: &[f64], exp: f64, dst: &mut [f64]) {
        // SAFETY: as for `horizontal_rgba`.
        unsafe { pow_positive_f64_entry(base, exp, dst) }
    }

    pub(super) fn linear_to_pq_u16(linear: &[f32], max: u16, out: &mut [u16]) {
        // SAFETY: as for `horizontal_rgba`.
        unsafe { linear_to_pq_u16_entry(linear, max, out) }
    }

    pub(super) fn linear_to_hlg_u16(linear: &[f32], max: u16, out: &mut [u16]) {
        // SAFETY: as for `horizontal_rgba`.
        unsafe { linear_to_hlg_u16_entry(linear, max, out) }
    }

    pub(super) fn rgb_u8_to_yuv_u8(
        params: &RgbToYuvParams,
        src: RgbPlane<'_, u8>,
        dst: YuvPlanesMut<'_, u8>,
    ) {
        // SAFETY: as for `horizontal_rgba`.
        unsafe { rgb_u8_to_yuv_u8_entry(params, src, dst) }
    }

    pub(super) fn rgb_u8_to_yuv_u16(
        params: &RgbToYuvParams,
        src: RgbPlane<'_, u8>,
        dst: YuvPlanesMut<'_, u16>,
    ) {
        // SAFETY: as for `horizontal_rgba`.
        unsafe { rgb_u8_to_yuv_u16_entry(params, src, dst) }
    }

    pub(super) fn rgb_u16_to_yuv_u16(
        params: &RgbToYuvParams,
        src: RgbPlane<'_, u16>,
        dst: YuvPlanesMut<'_, u16>,
    ) {
        // SAFETY: as for `horizontal_rgba`.
        unsafe { rgb_u16_to_yuv_u16_entry(params, src, dst) }
    }

    pub(super) fn yuv_u8_to_rgb_u8_row(
        params: &YuvToRgbParams,
        src: YuvRow<'_, u8>,
        out: &mut [u8],
    ) {
        // SAFETY: as for `horizontal_rgba`.
        unsafe { yuv_u8_to_rgb_u8_row_entry(params, src, out) }
    }

    pub(super) fn yuv_u16_to_rgb_u16_row(
        params: &YuvToRgbParams,
        src: YuvRow<'_, u16>,
        out: &mut [u16],
    ) {
        // SAFETY: as for `horizontal_rgba`.
        unsafe { yuv_u16_to_rgb_u16_row_entry(params, src, out) }
    }

    pub(super) fn gaussian_horizontal_rgba(source: &[f32], half_weights: &[f32], out: &mut [f32]) {
        // SAFETY: as for `horizontal_rgba`.
        unsafe { gaussian_horizontal_rgba_entry(source, half_weights, out) }
    }

    pub(super) fn unsharp_mask_rgba(
        orig: &[f32],
        blurred: &[f32],
        amount: f32,
        threshold: f32,
        premultiplied_alpha: bool,
        out: &mut [f32],
    ) {
        // SAFETY: as for `horizontal_rgba`.
        unsafe {
            unsharp_mask_rgba_entry(orig, blurred, amount, threshold, premultiplied_alpha, out);
        }
    }
}

#[cfg(target_arch = "x86_64")]
mod avx2 {
    use crate::lanes::Avx2;
    use crate::{
        RgbPlane, RgbToYuvParams, Taps, YuvPlanesMut, YuvRow, YuvToRgbParams, body, rgb_to_yuv,
        yuv_to_rgb,
    };

    #[target_feature(enable = "avx2,fma")]
    fn horizontal_rgba_entry(source: &[f32], taps: &Taps, out: &mut [f32]) {
        body::horizontal_rgba::<Avx2>(source, taps, out);
    }

    #[target_feature(enable = "avx2,fma")]
    fn axpy_entry(acc: &mut [f32], row: &[f32], weight: f32) {
        body::axpy::<Avx2>(acc, row, weight);
    }

    #[target_feature(enable = "avx2,fma")]
    fn vertical_rgba_entry(rows: &[&[f32]], weights: &[f32], out: &mut [f32]) {
        body::vertical_rgba::<Avx2>(rows, weights, out);
    }

    #[target_feature(enable = "avx2,fma")]
    fn vertical_rgba_add_entry(rows: &[&[f32]], weights: &[f32], acc: &mut [f32]) {
        body::vertical_rgba_add::<Avx2>(rows, weights, acc);
    }

    #[target_feature(enable = "avx2,fma")]
    fn srgb_to_linear_entry(src: &[f32], dst: &mut [f64]) {
        body::srgb_to_linear::<Avx2>(src, dst);
    }

    #[target_feature(enable = "avx2,fma")]
    fn linear_to_srgb_u16_entry(linear: &[f32], max: u16, out: &mut [u16]) {
        body::linear_to_srgb_u16::<Avx2>(linear, max, out);
    }

    #[target_feature(enable = "avx2,fma")]
    fn linear_rgba_to_srgb8_opaque_entry(linear: &[f32], out: &mut [u8]) {
        body::linear_rgba_to_srgb8_opaque::<Avx2>(linear, out);
    }

    #[target_feature(enable = "avx2,fma")]
    fn pq_eotf_unit_entry(src: &[f32], dst: &mut [f64]) {
        body::pq_eotf_unit::<Avx2>(src, dst);
    }

    #[target_feature(enable = "avx2,fma")]
    fn pq_eotf_unit_f64_entry(src: &[f64], dst: &mut [f64]) {
        body::pq_eotf_unit_f64::<Avx2>(src, dst);
    }

    #[target_feature(enable = "avx2,fma")]
    fn pq_oetf_unit_f64_entry(src: &[f64], dst: &mut [f64]) {
        body::pq_oetf_unit_f64::<Avx2>(src, dst);
    }

    #[target_feature(enable = "avx2,fma")]
    fn hlg_inverse_oetf_entry(src: &[f32], dst: &mut [f64]) {
        body::hlg_inverse_oetf::<Avx2>(src, dst);
    }

    #[target_feature(enable = "avx2,fma")]
    fn pow_positive_f64_entry(base: &[f64], exp: f64, dst: &mut [f64]) {
        body::pow_positive_f64::<Avx2>(base, exp, dst);
    }

    #[target_feature(enable = "avx2,fma")]
    fn linear_to_pq_u16_entry(linear: &[f32], max: u16, out: &mut [u16]) {
        body::linear_to_pq_u16::<Avx2>(linear, max, out);
    }

    #[target_feature(enable = "avx2,fma")]
    fn linear_to_hlg_u16_entry(linear: &[f32], max: u16, out: &mut [u16]) {
        body::linear_to_hlg_u16::<Avx2>(linear, max, out);
    }

    #[target_feature(enable = "avx2,fma")]
    fn rgb_u8_to_yuv_u8_entry(
        params: &RgbToYuvParams,
        src: RgbPlane<'_, u8>,
        dst: YuvPlanesMut<'_, u8>,
    ) {
        rgb_to_yuv::rgb_u8_to_yuv_u8::<Avx2>(params, src, dst);
    }

    #[target_feature(enable = "avx2,fma")]
    fn rgb_u8_to_yuv_u16_entry(
        params: &RgbToYuvParams,
        src: RgbPlane<'_, u8>,
        dst: YuvPlanesMut<'_, u16>,
    ) {
        rgb_to_yuv::rgb_u8_to_yuv_u16::<Avx2>(params, src, dst);
    }

    #[target_feature(enable = "avx2,fma")]
    fn rgb_u16_to_yuv_u16_entry(
        params: &RgbToYuvParams,
        src: RgbPlane<'_, u16>,
        dst: YuvPlanesMut<'_, u16>,
    ) {
        rgb_to_yuv::rgb_u16_to_yuv_u16::<Avx2>(params, src, dst);
    }

    #[target_feature(enable = "avx2,fma")]
    fn yuv_u8_to_rgb_u8_row_entry(params: &YuvToRgbParams, src: YuvRow<'_, u8>, out: &mut [u8]) {
        yuv_to_rgb::yuv_u8_to_rgb_u8_row::<Avx2>(params, src, out);
    }

    #[target_feature(enable = "avx2,fma")]
    fn yuv_u16_to_rgb_u16_row_entry(
        params: &YuvToRgbParams,
        src: YuvRow<'_, u16>,
        out: &mut [u16],
    ) {
        yuv_to_rgb::yuv_u16_to_rgb_u16_row::<Avx2>(params, src, out);
    }

    #[target_feature(enable = "avx2,fma")]
    fn gaussian_horizontal_rgba_entry(source: &[f32], half_weights: &[f32], out: &mut [f32]) {
        body::gaussian_horizontal_rgba::<Avx2>(source, half_weights, out);
    }

    #[target_feature(enable = "avx2,fma")]
    fn unsharp_mask_rgba_entry(
        orig: &[f32],
        blurred: &[f32],
        amount: f32,
        threshold: f32,
        premultiplied_alpha: bool,
        out: &mut [f32],
    ) {
        body::unsharp_mask_rgba::<Avx2>(orig, blurred, amount, threshold, premultiplied_alpha, out);
    }

    pub(super) fn horizontal_rgba(source: &[f32], taps: &Taps, out: &mut [f32]) {
        // SAFETY: this wrapper is only placed in a `Table` by `table` after
        // `supports(IsaLevel::Avx2)` confirmed AVX2 and FMA.
        unsafe { horizontal_rgba_entry(source, taps, out) }
    }

    pub(super) fn axpy(acc: &mut [f32], row: &[f32], weight: f32) {
        // SAFETY: as for `horizontal_rgba`.
        unsafe { axpy_entry(acc, row, weight) }
    }

    pub(super) fn vertical_rgba(rows: &[&[f32]], weights: &[f32], out: &mut [f32]) {
        // SAFETY: as for `horizontal_rgba`.
        unsafe { vertical_rgba_entry(rows, weights, out) }
    }

    pub(super) fn vertical_rgba_add(rows: &[&[f32]], weights: &[f32], acc: &mut [f32]) {
        // SAFETY: as for `horizontal_rgba`.
        unsafe { vertical_rgba_add_entry(rows, weights, acc) }
    }

    pub(super) fn srgb_to_linear(src: &[f32], dst: &mut [f64]) {
        // SAFETY: as for `horizontal_rgba`.
        unsafe { srgb_to_linear_entry(src, dst) }
    }

    pub(super) fn linear_to_srgb_u16(linear: &[f32], max: u16, out: &mut [u16]) {
        // SAFETY: as for `horizontal_rgba`.
        unsafe { linear_to_srgb_u16_entry(linear, max, out) }
    }

    pub(super) fn linear_rgba_to_srgb8_opaque(linear: &[f32], out: &mut [u8]) {
        // SAFETY: as for `horizontal_rgba`.
        unsafe { linear_rgba_to_srgb8_opaque_entry(linear, out) }
    }

    pub(super) fn pq_eotf_unit(src: &[f32], dst: &mut [f64]) {
        // SAFETY: as for `horizontal_rgba`.
        unsafe { pq_eotf_unit_entry(src, dst) }
    }

    pub(super) fn pq_eotf_unit_f64(src: &[f64], dst: &mut [f64]) {
        // SAFETY: as for `horizontal_rgba`.
        unsafe { pq_eotf_unit_f64_entry(src, dst) }
    }

    pub(super) fn pq_oetf_unit_f64(src: &[f64], dst: &mut [f64]) {
        // SAFETY: as for `horizontal_rgba`.
        unsafe { pq_oetf_unit_f64_entry(src, dst) }
    }

    pub(super) fn hlg_inverse_oetf(src: &[f32], dst: &mut [f64]) {
        // SAFETY: as for `horizontal_rgba`.
        unsafe { hlg_inverse_oetf_entry(src, dst) }
    }

    pub(super) fn pow_positive_f64(base: &[f64], exp: f64, dst: &mut [f64]) {
        // SAFETY: as for `horizontal_rgba`.
        unsafe { pow_positive_f64_entry(base, exp, dst) }
    }

    pub(super) fn linear_to_pq_u16(linear: &[f32], max: u16, out: &mut [u16]) {
        // SAFETY: as for `horizontal_rgba`.
        unsafe { linear_to_pq_u16_entry(linear, max, out) }
    }

    pub(super) fn linear_to_hlg_u16(linear: &[f32], max: u16, out: &mut [u16]) {
        // SAFETY: as for `horizontal_rgba`.
        unsafe { linear_to_hlg_u16_entry(linear, max, out) }
    }

    pub(super) fn rgb_u8_to_yuv_u8(
        params: &RgbToYuvParams,
        src: RgbPlane<'_, u8>,
        dst: YuvPlanesMut<'_, u8>,
    ) {
        // SAFETY: as for `horizontal_rgba`.
        unsafe { rgb_u8_to_yuv_u8_entry(params, src, dst) }
    }

    pub(super) fn rgb_u8_to_yuv_u16(
        params: &RgbToYuvParams,
        src: RgbPlane<'_, u8>,
        dst: YuvPlanesMut<'_, u16>,
    ) {
        // SAFETY: as for `horizontal_rgba`.
        unsafe { rgb_u8_to_yuv_u16_entry(params, src, dst) }
    }

    pub(super) fn rgb_u16_to_yuv_u16(
        params: &RgbToYuvParams,
        src: RgbPlane<'_, u16>,
        dst: YuvPlanesMut<'_, u16>,
    ) {
        // SAFETY: as for `horizontal_rgba`.
        unsafe { rgb_u16_to_yuv_u16_entry(params, src, dst) }
    }

    pub(super) fn yuv_u8_to_rgb_u8_row(
        params: &YuvToRgbParams,
        src: YuvRow<'_, u8>,
        out: &mut [u8],
    ) {
        // SAFETY: as for `horizontal_rgba`.
        unsafe { yuv_u8_to_rgb_u8_row_entry(params, src, out) }
    }

    pub(super) fn yuv_u16_to_rgb_u16_row(
        params: &YuvToRgbParams,
        src: YuvRow<'_, u16>,
        out: &mut [u16],
    ) {
        // SAFETY: as for `horizontal_rgba`.
        unsafe { yuv_u16_to_rgb_u16_row_entry(params, src, out) }
    }

    pub(super) fn gaussian_horizontal_rgba(source: &[f32], half_weights: &[f32], out: &mut [f32]) {
        // SAFETY: as for `horizontal_rgba`.
        unsafe { gaussian_horizontal_rgba_entry(source, half_weights, out) }
    }

    pub(super) fn unsharp_mask_rgba(
        orig: &[f32],
        blurred: &[f32],
        amount: f32,
        threshold: f32,
        premultiplied_alpha: bool,
        out: &mut [f32],
    ) {
        // SAFETY: as for `horizontal_rgba`.
        unsafe {
            unsharp_mask_rgba_entry(orig, blurred, amount, threshold, premultiplied_alpha, out);
        }
    }
}

#[cfg(target_arch = "x86_64")]
mod avx512 {
    use crate::lanes::{Avx2, Avx512};
    use crate::{
        RgbPlane, RgbToYuvParams, Taps, YuvPlanesMut, YuvRow, YuvToRgbParams, body, rgb_to_yuv,
        yuv_to_rgb,
    };

    #[target_feature(enable = "avx512f,avx512bw,avx512cd,avx512dq,avx512vl,fma")]
    fn horizontal_rgba_entry(source: &[f32], taps: &Taps, out: &mut [f32]) {
        body::horizontal_rgba::<Avx512>(source, taps, out);
    }

    #[target_feature(enable = "avx512f,avx512bw,avx512cd,avx512dq,avx512vl,fma")]
    fn axpy_entry(acc: &mut [f32], row: &[f32], weight: f32) {
        body::axpy::<Avx512>(acc, row, weight);
    }

    #[target_feature(enable = "avx512f,avx512bw,avx512cd,avx512dq,avx512vl,fma")]
    fn vertical_rgba_entry(rows: &[&[f32]], weights: &[f32], out: &mut [f32]) {
        body::vertical_rgba::<Avx512>(rows, weights, out);
    }

    #[target_feature(enable = "avx512f,avx512bw,avx512cd,avx512dq,avx512vl,fma")]
    fn vertical_rgba_add_entry(rows: &[&[f32]], weights: &[f32], acc: &mut [f32]) {
        body::vertical_rgba_add::<Avx512>(rows, weights, acc);
    }

    #[target_feature(enable = "avx512f,avx512bw,avx512cd,avx512dq,avx512vl,fma")]
    fn srgb_to_linear_entry(src: &[f32], dst: &mut [f64]) {
        body::srgb_to_linear::<Avx512>(src, dst);
    }

    #[target_feature(enable = "avx512f,avx512bw,avx512cd,avx512dq,avx512vl,fma")]
    fn linear_to_srgb_u16_entry(linear: &[f32], max: u16, out: &mut [u16]) {
        body::linear_to_srgb_u16::<Avx512>(linear, max, out);
    }

    #[target_feature(enable = "avx512f,avx512bw,avx512cd,avx512dq,avx512vl,fma")]
    fn linear_rgba_to_srgb8_opaque_entry(linear: &[f32], out: &mut [u8]) {
        body::linear_rgba_to_srgb8_opaque::<Avx2>(linear, out);
    }

    #[target_feature(enable = "avx512f,avx512bw,avx512cd,avx512dq,avx512vl,fma")]
    fn pq_eotf_unit_entry(src: &[f32], dst: &mut [f64]) {
        body::pq_eotf_unit::<Avx512>(src, dst);
    }

    #[target_feature(enable = "avx512f,avx512bw,avx512cd,avx512dq,avx512vl,fma")]
    fn pq_eotf_unit_f64_entry(src: &[f64], dst: &mut [f64]) {
        body::pq_eotf_unit_f64::<Avx512>(src, dst);
    }

    #[target_feature(enable = "avx512f,avx512bw,avx512cd,avx512dq,avx512vl,fma")]
    fn pq_oetf_unit_f64_entry(src: &[f64], dst: &mut [f64]) {
        body::pq_oetf_unit_f64::<Avx512>(src, dst);
    }

    #[target_feature(enable = "avx512f,avx512bw,avx512cd,avx512dq,avx512vl,fma")]
    fn hlg_inverse_oetf_entry(src: &[f32], dst: &mut [f64]) {
        body::hlg_inverse_oetf::<Avx512>(src, dst);
    }

    #[target_feature(enable = "avx512f,avx512bw,avx512cd,avx512dq,avx512vl,fma")]
    fn pow_positive_f64_entry(base: &[f64], exp: f64, dst: &mut [f64]) {
        body::pow_positive_f64::<Avx512>(base, exp, dst);
    }

    #[target_feature(enable = "avx512f,avx512bw,avx512cd,avx512dq,avx512vl,fma")]
    fn linear_to_pq_u16_entry(linear: &[f32], max: u16, out: &mut [u16]) {
        body::linear_to_pq_u16::<Avx512>(linear, max, out);
    }

    #[target_feature(enable = "avx512f,avx512bw,avx512cd,avx512dq,avx512vl,fma")]
    fn linear_to_hlg_u16_entry(linear: &[f32], max: u16, out: &mut [u16]) {
        body::linear_to_hlg_u16::<Avx512>(linear, max, out);
    }

    #[target_feature(enable = "avx512f,avx512bw,avx512cd,avx512dq,avx512vl,avx2,fma")]
    fn rgb_u8_to_yuv_u8_entry(
        params: &RgbToYuvParams,
        src: RgbPlane<'_, u8>,
        dst: YuvPlanesMut<'_, u8>,
    ) {
        rgb_to_yuv::rgb_u8_to_yuv_u8::<Avx2>(params, src, dst);
    }

    #[target_feature(enable = "avx512f,avx512bw,avx512cd,avx512dq,avx512vl,avx2,fma")]
    fn rgb_u8_to_yuv_u16_entry(
        params: &RgbToYuvParams,
        src: RgbPlane<'_, u8>,
        dst: YuvPlanesMut<'_, u16>,
    ) {
        rgb_to_yuv::rgb_u8_to_yuv_u16::<Avx2>(params, src, dst);
    }

    #[target_feature(enable = "avx512f,avx512bw,avx512cd,avx512dq,avx512vl,avx2,fma")]
    fn rgb_u16_to_yuv_u16_entry(
        params: &RgbToYuvParams,
        src: RgbPlane<'_, u16>,
        dst: YuvPlanesMut<'_, u16>,
    ) {
        rgb_to_yuv::rgb_u16_to_yuv_u16::<Avx2>(params, src, dst);
    }

    #[target_feature(enable = "avx512f,avx512bw,avx512cd,avx512dq,avx512vl,fma")]
    fn yuv_u8_to_rgb_u8_row_entry(params: &YuvToRgbParams, src: YuvRow<'_, u8>, out: &mut [u8]) {
        yuv_to_rgb::yuv_u8_to_rgb_u8_row::<Avx2>(params, src, out);
    }

    #[target_feature(enable = "avx512f,avx512bw,avx512cd,avx512dq,avx512vl,fma")]
    fn yuv_u16_to_rgb_u16_row_entry(
        params: &YuvToRgbParams,
        src: YuvRow<'_, u16>,
        out: &mut [u16],
    ) {
        yuv_to_rgb::yuv_u16_to_rgb_u16_row::<Avx2>(params, src, out);
    }

    #[target_feature(enable = "avx512f,avx512bw,avx512cd,avx512dq,avx512vl,fma")]
    fn gaussian_horizontal_rgba_entry(source: &[f32], half_weights: &[f32], out: &mut [f32]) {
        body::gaussian_horizontal_rgba::<Avx512>(source, half_weights, out);
    }

    #[target_feature(enable = "avx512f,avx512bw,avx512cd,avx512dq,avx512vl,fma")]
    fn unsharp_mask_rgba_entry(
        orig: &[f32],
        blurred: &[f32],
        amount: f32,
        threshold: f32,
        premultiplied_alpha: bool,
        out: &mut [f32],
    ) {
        body::unsharp_mask_rgba::<Avx512>(
            orig,
            blurred,
            amount,
            threshold,
            premultiplied_alpha,
            out,
        );
    }

    pub(super) fn horizontal_rgba(source: &[f32], taps: &Taps, out: &mut [f32]) {
        // SAFETY: this wrapper is only placed in a `Table` by `table` after
        // `supports(IsaLevel::Avx512)` confirmed F, BW, CD, DQ, VL and FMA.
        unsafe { horizontal_rgba_entry(source, taps, out) }
    }

    pub(super) fn axpy(acc: &mut [f32], row: &[f32], weight: f32) {
        // SAFETY: as for `horizontal_rgba`.
        unsafe { axpy_entry(acc, row, weight) }
    }

    pub(super) fn vertical_rgba(rows: &[&[f32]], weights: &[f32], out: &mut [f32]) {
        // SAFETY: as for `horizontal_rgba`.
        unsafe { vertical_rgba_entry(rows, weights, out) }
    }

    pub(super) fn vertical_rgba_add(rows: &[&[f32]], weights: &[f32], acc: &mut [f32]) {
        // SAFETY: as for `horizontal_rgba`.
        unsafe { vertical_rgba_add_entry(rows, weights, acc) }
    }

    pub(super) fn srgb_to_linear(src: &[f32], dst: &mut [f64]) {
        // SAFETY: as for `horizontal_rgba`.
        unsafe { srgb_to_linear_entry(src, dst) }
    }

    pub(super) fn linear_to_srgb_u16(linear: &[f32], max: u16, out: &mut [u16]) {
        // SAFETY: as for `horizontal_rgba`.
        unsafe { linear_to_srgb_u16_entry(linear, max, out) }
    }

    pub(super) fn linear_rgba_to_srgb8_opaque(linear: &[f32], out: &mut [u8]) {
        // SAFETY: as for `horizontal_rgba`.
        unsafe { linear_rgba_to_srgb8_opaque_entry(linear, out) }
    }

    pub(super) fn pq_eotf_unit(src: &[f32], dst: &mut [f64]) {
        // SAFETY: as for `horizontal_rgba`.
        unsafe { pq_eotf_unit_entry(src, dst) }
    }

    pub(super) fn pq_eotf_unit_f64(src: &[f64], dst: &mut [f64]) {
        // SAFETY: as for `horizontal_rgba`.
        unsafe { pq_eotf_unit_f64_entry(src, dst) }
    }

    pub(super) fn pq_oetf_unit_f64(src: &[f64], dst: &mut [f64]) {
        // SAFETY: as for `horizontal_rgba`.
        unsafe { pq_oetf_unit_f64_entry(src, dst) }
    }

    pub(super) fn hlg_inverse_oetf(src: &[f32], dst: &mut [f64]) {
        // SAFETY: as for `horizontal_rgba`.
        unsafe { hlg_inverse_oetf_entry(src, dst) }
    }

    pub(super) fn pow_positive_f64(base: &[f64], exp: f64, dst: &mut [f64]) {
        // SAFETY: as for `horizontal_rgba`.
        unsafe { pow_positive_f64_entry(base, exp, dst) }
    }

    pub(super) fn linear_to_pq_u16(linear: &[f32], max: u16, out: &mut [u16]) {
        // SAFETY: as for `horizontal_rgba`.
        unsafe { linear_to_pq_u16_entry(linear, max, out) }
    }

    pub(super) fn linear_to_hlg_u16(linear: &[f32], max: u16, out: &mut [u16]) {
        // SAFETY: as for `horizontal_rgba`.
        unsafe { linear_to_hlg_u16_entry(linear, max, out) }
    }

    pub(super) fn rgb_u8_to_yuv_u8(
        params: &RgbToYuvParams,
        src: RgbPlane<'_, u8>,
        dst: YuvPlanesMut<'_, u8>,
    ) {
        // SAFETY: as for `horizontal_rgba`.
        unsafe { rgb_u8_to_yuv_u8_entry(params, src, dst) }
    }

    pub(super) fn rgb_u8_to_yuv_u16(
        params: &RgbToYuvParams,
        src: RgbPlane<'_, u8>,
        dst: YuvPlanesMut<'_, u16>,
    ) {
        // SAFETY: as for `horizontal_rgba`.
        unsafe { rgb_u8_to_yuv_u16_entry(params, src, dst) }
    }

    pub(super) fn rgb_u16_to_yuv_u16(
        params: &RgbToYuvParams,
        src: RgbPlane<'_, u16>,
        dst: YuvPlanesMut<'_, u16>,
    ) {
        // SAFETY: as for `horizontal_rgba`.
        unsafe { rgb_u16_to_yuv_u16_entry(params, src, dst) }
    }

    pub(super) fn yuv_u8_to_rgb_u8_row(
        params: &YuvToRgbParams,
        src: YuvRow<'_, u8>,
        out: &mut [u8],
    ) {
        // SAFETY: as for `horizontal_rgba`.
        unsafe { yuv_u8_to_rgb_u8_row_entry(params, src, out) }
    }

    pub(super) fn yuv_u16_to_rgb_u16_row(
        params: &YuvToRgbParams,
        src: YuvRow<'_, u16>,
        out: &mut [u16],
    ) {
        // SAFETY: as for `horizontal_rgba`.
        unsafe { yuv_u16_to_rgb_u16_row_entry(params, src, out) }
    }

    pub(super) fn gaussian_horizontal_rgba(source: &[f32], half_weights: &[f32], out: &mut [f32]) {
        // SAFETY: as for `horizontal_rgba`.
        unsafe { gaussian_horizontal_rgba_entry(source, half_weights, out) }
    }

    pub(super) fn unsharp_mask_rgba(
        orig: &[f32],
        blurred: &[f32],
        amount: f32,
        threshold: f32,
        premultiplied_alpha: bool,
        out: &mut [f32],
    ) {
        // SAFETY: as for `horizontal_rgba`.
        unsafe {
            unsharp_mask_rgba_entry(orig, blurred, amount, threshold, premultiplied_alpha, out);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn avx512_requires_all_five_extensions_avx2_and_fma() {
        assert!(has_avx512_features([true; 7]));
        for missing in 0..7 {
            let mut flags = [true; 7];
            flags[missing] = false;
            assert!(
                !has_avx512_features(flags),
                "missing feature index {missing} must disable AVX-512"
            );
        }
        #[cfg(target_arch = "x86_64")]
        if supports(IsaLevel::Avx512) {
            assert!(std::arch::is_x86_feature_detected!("avx512f"));
            assert!(std::arch::is_x86_feature_detected!("avx512bw"));
            assert!(std::arch::is_x86_feature_detected!("avx512cd"));
            assert!(std::arch::is_x86_feature_detected!("avx512dq"));
            assert!(std::arch::is_x86_feature_detected!("avx512vl"));
            assert!(std::arch::is_x86_feature_detected!("avx2"));
            assert!(std::arch::is_x86_feature_detected!("fma"));
        }
    }
}
