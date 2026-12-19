//! Safe RGB(A)-to-YUV conversion bodies written once against [`LanesF32`].
//!
//! Every arithmetic operation preserves `libavif`'s exact IEEE-754 `f32`
//! evaluation order (`AVIF_REFORMAT_MODE_YUV_COEFFICIENTS` in
//! `codecs/libavif-rs/src/reformat.rs`): separate multiply and add (no FMA),
//! exact IEEE-754 `f32` divisions, row-major 2x2 chroma averaging, and
//! `floor(x * range + bias + 0.5)` clamped to `0..=yuv_max`. As a result,
//! `Scalar`, `Neon`, and `Avx2` produce bit-identical Y, U, and V planes that
//! match `avifImageRGBToYUV` pixel for pixel.

use std::mem::MaybeUninit;

use crate::lanes::LanesF32;
use crate::{RgbPlane, RgbToYuvParams, YuvChroma, YuvPlanesMut};

trait SrcSample: Copy {
    fn to_f32(self) -> f32;
    #[allow(clippy::type_complexity)]
    fn load_3ch_x2<L: LanesF32>(src: &[Self]) -> ((L::V, L::V, L::V), (L::V, L::V, L::V));
    #[allow(clippy::type_complexity)]
    fn load_4ch_x2<L: LanesF32>(src: &[Self]) -> ((L::V, L::V, L::V), (L::V, L::V, L::V));
}

impl SrcSample for u8 {
    #[inline(always)]
    fn to_f32(self) -> f32 {
        f32::from(self)
    }
    #[inline(always)]
    fn load_3ch_x2<L: LanesF32>(src: &[u8]) -> ((L::V, L::V, L::V), (L::V, L::V, L::V)) {
        L::load_rgb_u8_x2(src)
    }
    #[inline(always)]
    fn load_4ch_x2<L: LanesF32>(src: &[u8]) -> ((L::V, L::V, L::V), (L::V, L::V, L::V)) {
        L::load_rgba_u8_x2(src)
    }
}

impl SrcSample for u16 {
    #[inline(always)]
    fn to_f32(self) -> f32 {
        f32::from(self)
    }
    #[inline(always)]
    fn load_3ch_x2<L: LanesF32>(src: &[u16]) -> ((L::V, L::V, L::V), (L::V, L::V, L::V)) {
        L::load_rgb_u16_x2(src)
    }
    #[inline(always)]
    fn load_4ch_x2<L: LanesF32>(src: &[u16]) -> ((L::V, L::V, L::V), (L::V, L::V, L::V)) {
        L::load_rgba_u16_x2(src)
    }
}

trait DstSample: Copy {
    fn from_floor_clamped(v: f32, max_f: f32) -> Self;
    fn store<L: LanesF32>(dst: &mut [MaybeUninit<Self>], v: L::V, max_f: L::V);
    fn store_x2<L: LanesF32>(dst: &mut [MaybeUninit<Self>], lo: L::V, hi: L::V, max_f: L::V);
}

impl DstSample for u8 {
    #[inline(always)]
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    fn from_floor_clamped(v: f32, max_f: f32) -> u8 {
        v.floor().clamp(0.0, max_f) as u8
    }
    #[inline(always)]
    fn store<L: LanesF32>(dst: &mut [MaybeUninit<u8>], v: L::V, max_f: L::V) {
        L::store_floor_clamped_u8(dst, v, max_f);
    }
    #[inline(always)]
    fn store_x2<L: LanesF32>(dst: &mut [MaybeUninit<u8>], lo: L::V, hi: L::V, max_f: L::V) {
        L::store_floor_clamped_u8_x2(dst, lo, hi, max_f);
    }
}

impl DstSample for u16 {
    #[inline(always)]
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    fn from_floor_clamped(v: f32, max_f: f32) -> u16 {
        v.floor().clamp(0.0, max_f) as u16
    }
    #[inline(always)]
    fn store<L: LanesF32>(dst: &mut [MaybeUninit<u16>], v: L::V, max_f: L::V) {
        L::store_floor_clamped_u16(dst, v, max_f);
    }
    #[inline(always)]
    fn store_x2<L: LanesF32>(dst: &mut [MaybeUninit<u16>], lo: L::V, hi: L::V, max_f: L::V) {
        L::store_floor_clamped_u16_x2(dst, lo, hi, max_f);
    }
}

#[derive(Clone, Copy)]
struct ScalarConsts {
    kr: f32,
    kg: f32,
    kb: f32,
    rgb_max: f32,
    denom_u: f32,
    denom_v: f32,
    range_y: f32,
    bias_y: f32,
    range_uv: f32,
    bias_uv: f32,
    yuv_max_f: f32,
}

impl ScalarConsts {
    #[inline(always)]
    fn from_params(params: &RgbToYuvParams) -> Self {
        Self {
            kr: params.kr,
            kg: params.kg,
            kb: params.kb,
            rgb_max: params.rgb_max,
            denom_u: 2.0_f32 * (1.0_f32 - params.kb),
            denom_v: 2.0_f32 * (1.0_f32 - params.kr),
            range_y: params.range_y,
            bias_y: params.bias_y,
            range_uv: params.range_uv,
            bias_uv: params.bias_uv,
            yuv_max_f: f32::from(params.yuv_max),
        }
    }

    #[inline(always)]
    fn pixel_yuv<S: SrcSample>(self, px: &[S]) -> (f32, f32, f32) {
        let rf = px[0].to_f32() / self.rgb_max;
        let gf = px[1].to_f32() / self.rgb_max;
        let bf = px[2].to_f32() / self.rgb_max;
        let y = self.kr * rf + self.kg * gf + self.kb * bf;
        let u = (bf - y) / self.denom_u;
        let v = (rf - y) / self.denom_v;
        (y, u, v)
    }

    #[inline(always)]
    fn quant_y<D: DstSample>(self, y: f32) -> D {
        D::from_floor_clamped((y * self.range_y + self.bias_y) + 0.5_f32, self.yuv_max_f)
    }

    #[inline(always)]
    fn quant_uv<D: DstSample>(self, uv: f32) -> D {
        D::from_floor_clamped(
            (uv * self.range_uv + self.bias_uv) + 0.5_f32,
            self.yuv_max_f,
        )
    }
}

#[derive(Clone, Copy)]
struct VecConsts<L: LanesF32> {
    kr: L::V,
    kg: L::V,
    kb: L::V,
    rgb_max: L::V,
    denom_u: L::V,
    denom_v: L::V,
    range_y: L::V,
    bias_y: L::V,
    range_uv: L::V,
    bias_uv: L::V,
    half: L::V,
    quarter: L::V,
    yuv_max_f: L::V,
}

impl<L: LanesF32> VecConsts<L> {
    #[inline(always)]
    fn from_scalar(c: ScalarConsts) -> Self {
        Self {
            kr: L::splat(c.kr),
            kg: L::splat(c.kg),
            kb: L::splat(c.kb),
            rgb_max: L::splat(c.rgb_max),
            denom_u: L::splat(c.denom_u),
            denom_v: L::splat(c.denom_v),
            range_y: L::splat(c.range_y),
            bias_y: L::splat(c.bias_y),
            range_uv: L::splat(c.range_uv),
            bias_uv: L::splat(c.bias_uv),
            half: L::splat(0.5_f32),
            quarter: L::splat(0.25_f32),
            yuv_max_f: L::splat(c.yuv_max_f),
        }
    }

    #[inline(always)]
    #[allow(clippy::many_single_char_names)]
    fn compute_yuv(&self, r: L::V, g: L::V, b: L::V) -> (L::V, L::V, L::V) {
        let rf = L::div(r, self.rgb_max);
        let gf = L::div(g, self.rgb_max);
        let bf = L::div(b, self.rgb_max);
        // Exact left-to-right associativity: `(kr * rf + kg * gf) + kb * bf`.
        let y = L::add(
            L::add(L::mul(self.kr, rf), L::mul(self.kg, gf)),
            L::mul(self.kb, bf),
        );
        let u = L::div(L::sub(bf, y), self.denom_u);
        let v = L::div(L::sub(rf, y), self.denom_v);
        (y, u, v)
    }

    #[inline(always)]
    fn scale_y(&self, y: L::V) -> L::V {
        L::add(L::add(L::mul(y, self.range_y), self.bias_y), self.half)
    }

    #[inline(always)]
    fn scale_uv(&self, uv: L::V) -> L::V {
        L::add(L::add(L::mul(uv, self.range_uv), self.bias_uv), self.half)
    }
}

#[inline(always)]
#[allow(clippy::type_complexity)]
fn load_x2<L: LanesF32, S: SrcSample, const CH: usize>(
    src: &[S],
) -> ((L::V, L::V, L::V), (L::V, L::V, L::V)) {
    if CH == 4 {
        S::load_4ch_x2::<L>(src)
    } else {
        S::load_3ch_x2::<L>(src)
    }
}

#[inline(always)]
fn convert_row_444<L: LanesF32, S: SrcSample, D: DstSample, const CH: usize>(
    sc: ScalarConsts,
    vc: &VecConsts<L>,
    src_row: &[S],
    y_row: &mut [MaybeUninit<D>],
    u_row: &mut [MaybeUninit<D>],
    v_row: &mut [MaybeUninit<D>],
    width: usize,
) {
    let step = 2 * L::WIDTH;
    let vec_end = width / step * step;
    let mut x = 0;
    while x < vec_end {
        let ((r0, g0, b0), (r1, g1, b1)) = load_x2::<L, S, CH>(&src_row[x * CH..]);
        let (y0, u0, v0) = vc.compute_yuv(r0, g0, b0);
        let (y1, u1, v1) = vc.compute_yuv(r1, g1, b1);
        D::store_x2::<L>(
            &mut y_row[x..x + step],
            vc.scale_y(y0),
            vc.scale_y(y1),
            vc.yuv_max_f,
        );
        D::store_x2::<L>(
            &mut u_row[x..x + step],
            vc.scale_uv(u0),
            vc.scale_uv(u1),
            vc.yuv_max_f,
        );
        D::store_x2::<L>(
            &mut v_row[x..x + step],
            vc.scale_uv(v0),
            vc.scale_uv(v1),
            vc.yuv_max_f,
        );
        x += step;
    }
    while x < width {
        let (y, u, v) = sc.pixel_yuv(&src_row[x * CH..]);
        y_row[x].write(sc.quant_y(y));
        u_row[x].write(sc.quant_uv(u));
        v_row[x].write(sc.quant_uv(v));
        x += 1;
    }
}

#[inline(always)]
fn convert_row_422<L: LanesF32, S: SrcSample, D: DstSample, const CH: usize>(
    sc: ScalarConsts,
    vc: &VecConsts<L>,
    src_row: &[S],
    y_row: &mut [MaybeUninit<D>],
    u_row: &mut [MaybeUninit<D>],
    v_row: &mut [MaybeUninit<D>],
    width: usize,
) {
    let step = 2 * L::WIDTH;
    let vec_end = width / step * step;
    let mut x = 0;
    while x < vec_end {
        let ((r0, g0, b0), (r1, g1, b1)) = load_x2::<L, S, CH>(&src_row[x * CH..]);
        let (y0, u0, v0) = vc.compute_yuv(r0, g0, b0);
        let (y1, u1, v1) = vc.compute_yuv(r1, g1, b1);
        D::store_x2::<L>(
            &mut y_row[x..x + step],
            vc.scale_y(y0),
            vc.scale_y(y1),
            vc.yuv_max_f,
        );
        let (ue, uo) = L::unzip_even_odd(u0, u1);
        let (ve, vo) = L::unzip_even_odd(v0, v1);
        let avg_u = L::mul(L::add(ue, uo), vc.half);
        let avg_v = L::mul(L::add(ve, vo), vc.half);
        let cx = x / 2;
        D::store::<L>(
            &mut u_row[cx..cx + L::WIDTH],
            vc.scale_uv(avg_u),
            vc.yuv_max_f,
        );
        D::store::<L>(
            &mut v_row[cx..cx + L::WIDTH],
            vc.scale_uv(avg_v),
            vc.yuv_max_f,
        );
        x += step;
    }
    while x < width {
        let (y0, u0, v0) = sc.pixel_yuv(&src_row[x * CH..]);
        y_row[x].write(sc.quant_y(y0));
        let cx = x / 2;
        if x + 1 < width {
            let (y1, u1, v1) = sc.pixel_yuv(&src_row[(x + 1) * CH..]);
            y_row[x + 1].write(sc.quant_y(y1));
            #[allow(clippy::manual_midpoint)]
            {
                u_row[cx].write(sc.quant_uv((u0 + u1) * 0.5_f32));
                v_row[cx].write(sc.quant_uv((v0 + v1) * 0.5_f32));
            }
        } else {
            u_row[cx].write(sc.quant_uv(u0));
            v_row[cx].write(sc.quant_uv(v0));
        }
        x += 2;
    }
}

#[inline(always)]
#[allow(clippy::too_many_arguments)]
fn convert_row_pair_420<L: LanesF32, S: SrcSample, D: DstSample, const CH: usize>(
    sc: ScalarConsts,
    vc: &VecConsts<L>,
    src_row0: &[S],
    src_row1: &[S],
    y_row0: &mut [MaybeUninit<D>],
    y_row1: &mut [MaybeUninit<D>],
    u_row: &mut [MaybeUninit<D>],
    v_row: &mut [MaybeUninit<D>],
    width: usize,
) {
    let step = 2 * L::WIDTH;
    let vec_end = width / step * step;
    let mut x = 0;
    while x < vec_end {
        let ((r00, g00, b00), (r01, g01, b01)) = load_x2::<L, S, CH>(&src_row0[x * CH..]);
        let (y00, u00, v00) = vc.compute_yuv(r00, g00, b00);
        let (y01, u01, v01) = vc.compute_yuv(r01, g01, b01);
        D::store_x2::<L>(
            &mut y_row0[x..x + step],
            vc.scale_y(y00),
            vc.scale_y(y01),
            vc.yuv_max_f,
        );
        let ((r10, g10, b10), (r11, g11, b11)) = load_x2::<L, S, CH>(&src_row1[x * CH..]);
        let (y10, u10, v10) = vc.compute_yuv(r10, g10, b10);
        let (y11, u11, v11) = vc.compute_yuv(r11, g11, b11);
        D::store_x2::<L>(
            &mut y_row1[x..x + step],
            vc.scale_y(y10),
            vc.scale_y(y11),
            vc.yuv_max_f,
        );
        let (u0e, u0o) = L::unzip_even_odd(u00, u01);
        let (u1e, u1o) = L::unzip_even_odd(u10, u11);
        let (v0e, v0o) = L::unzip_even_odd(v00, v01);
        let (v1e, v1o) = L::unzip_even_odd(v10, v11);
        // Exact row-major summation order matching `libavif`: `((u0e + u0o) + u1e) + u1o`.
        let sum_u = L::add(L::add(L::add(u0e, u0o), u1e), u1o);
        let sum_v = L::add(L::add(L::add(v0e, v0o), v1e), v1o);
        let avg_u = L::mul(sum_u, vc.quarter);
        let avg_v = L::mul(sum_v, vc.quarter);
        let cx = x / 2;
        D::store::<L>(
            &mut u_row[cx..cx + L::WIDTH],
            vc.scale_uv(avg_u),
            vc.yuv_max_f,
        );
        D::store::<L>(
            &mut v_row[cx..cx + L::WIDTH],
            vc.scale_uv(avg_v),
            vc.yuv_max_f,
        );
        x += step;
    }
    while x < width {
        let (y00, u00, v00) = sc.pixel_yuv(&src_row0[x * CH..]);
        let (y10, u10, v10) = sc.pixel_yuv(&src_row1[x * CH..]);
        y_row0[x].write(sc.quant_y(y00));
        y_row1[x].write(sc.quant_y(y10));
        let cx = x / 2;
        if x + 1 < width {
            let (y01, u01, v01) = sc.pixel_yuv(&src_row0[(x + 1) * CH..]);
            let (y11, u11, v11) = sc.pixel_yuv(&src_row1[(x + 1) * CH..]);
            y_row0[x + 1].write(sc.quant_y(y01));
            y_row1[x + 1].write(sc.quant_y(y11));
            let sum_u = ((u00 + u01) + u10) + u11;
            let sum_v = ((v00 + v01) + v10) + v11;
            u_row[cx].write(sc.quant_uv(sum_u * 0.25_f32));
            v_row[cx].write(sc.quant_uv(sum_v * 0.25_f32));
        } else {
            #[allow(clippy::manual_midpoint)]
            {
                u_row[cx].write(sc.quant_uv((u00 + u10) * 0.5_f32));
                v_row[cx].write(sc.quant_uv((v00 + v10) * 0.5_f32));
            }
        }
        x += 2;
    }
}

#[inline(always)]
fn convert_plane_ch<L: LanesF32, S: SrcSample, D: DstSample, const CH: usize>(
    params: &RgbToYuvParams,
    src: RgbPlane<'_, S>,
    dst: &mut YuvPlanesMut<'_, D>,
) {
    let sc = ScalarConsts::from_params(params);
    let vc = VecConsts::<L>::from_scalar(sc);
    let width = src.width;
    let height = src.height;
    let min_src = width * CH;

    match params.chroma {
        YuvChroma::Yuv444 => {
            for row in 0..height {
                let s_off = row * src.stride;
                let y_off = row * dst.y_stride;
                let u_off = row * dst.u_stride;
                let v_off = row * dst.v_stride;
                convert_row_444::<L, S, D, CH>(
                    sc,
                    &vc,
                    &src.data[s_off..s_off + min_src],
                    &mut dst.y[y_off..y_off + width],
                    &mut dst.u[u_off..u_off + width],
                    &mut dst.v[v_off..v_off + width],
                    width,
                );
            }
        }
        YuvChroma::Yuv422 => {
            let cw = width.div_ceil(2);
            for row in 0..height {
                let s_off = row * src.stride;
                let y_off = row * dst.y_stride;
                let u_off = row * dst.u_stride;
                let v_off = row * dst.v_stride;
                convert_row_422::<L, S, D, CH>(
                    sc,
                    &vc,
                    &src.data[s_off..s_off + min_src],
                    &mut dst.y[y_off..y_off + width],
                    &mut dst.u[u_off..u_off + cw],
                    &mut dst.v[v_off..v_off + cw],
                    width,
                );
            }
        }
        YuvChroma::Yuv420 => {
            let cw = width.div_ceil(2);
            let mut row = 0;
            while row + 1 < height {
                let s0 = row * src.stride;
                let s1 = (row + 1) * src.stride;
                let y0_off = row * dst.y_stride;
                let y1_off = (row + 1) * dst.y_stride;
                let cy = row / 2;
                let u_off = cy * dst.u_stride;
                let v_off = cy * dst.v_stride;
                let (y_head, y_tail) = dst.y.split_at_mut(y1_off);
                convert_row_pair_420::<L, S, D, CH>(
                    sc,
                    &vc,
                    &src.data[s0..s0 + min_src],
                    &src.data[s1..s1 + min_src],
                    &mut y_head[y0_off..y0_off + width],
                    &mut y_tail[..width],
                    &mut dst.u[u_off..u_off + cw],
                    &mut dst.v[v_off..v_off + cw],
                    width,
                );
                row += 2;
            }
            if row < height {
                let s0 = row * src.stride;
                let y0_off = row * dst.y_stride;
                let cy = row / 2;
                let u_off = cy * dst.u_stride;
                let v_off = cy * dst.v_stride;
                convert_row_422::<L, S, D, CH>(
                    sc,
                    &vc,
                    &src.data[s0..s0 + min_src],
                    &mut dst.y[y0_off..y0_off + width],
                    &mut dst.u[u_off..u_off + cw],
                    &mut dst.v[v_off..v_off + cw],
                    width,
                );
            }
        }
    }
}

#[inline(always)]
fn convert_plane<L: LanesF32, S: SrcSample, D: DstSample>(
    params: &RgbToYuvParams,
    src: RgbPlane<'_, S>,
    mut dst: YuvPlanesMut<'_, D>,
) {
    if params.channels == 4 {
        convert_plane_ch::<L, S, D, 4>(params, src, &mut dst);
    } else {
        convert_plane_ch::<L, S, D, 3>(params, src, &mut dst);
    }
}

#[inline(always)]
pub(crate) fn rgb_u8_to_yuv_u8<L: LanesF32>(
    params: &RgbToYuvParams,
    src: RgbPlane<'_, u8>,
    dst: YuvPlanesMut<'_, u8>,
) {
    convert_plane::<L, u8, u8>(params, src, dst);
}

#[inline(always)]
pub(crate) fn rgb_u8_to_yuv_u16<L: LanesF32>(
    params: &RgbToYuvParams,
    src: RgbPlane<'_, u8>,
    dst: YuvPlanesMut<'_, u16>,
) {
    convert_plane::<L, u8, u16>(params, src, dst);
}

#[inline(always)]
pub(crate) fn rgb_u16_to_yuv_u16<L: LanesF32>(
    params: &RgbToYuvParams,
    src: RgbPlane<'_, u16>,
    dst: YuvPlanesMut<'_, u16>,
) {
    convert_plane::<L, u16, u16>(params, src, dst);
}
