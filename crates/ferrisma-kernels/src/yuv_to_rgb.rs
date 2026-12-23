//! Safe YUV(A)-to-RGB(A) conversion bodies written once against [`LanesF32`].
//!
//! Every arithmetic operation preserves `libavif`'s exact IEEE-754 `f32`
//! evaluation order (`avifImageYUV8ToRGB8Color` and
//! `avifImageYUV16ToRGB16Color` in `codecs/libavif-rs/src/reformat.rs`):
//! separate multiply and add (no FMA), exact `f32` divisions, nearest-neighbor
//! chroma upsampling, and truncation of `0.5 + c * rgb_max`. The original looks
//! up `(code - bias) / range` in a table built with the same two operations, so
//! computing them per lane yields the same bits.
//!
//! The original clamps the normalized channel to `[0, 1]` before it scales. The
//! bodies clamp the scaled value to `[0, rgb_max]` instead: multiplication by
//! `rgb_max`, adding `0.5`, and `floor` are monotone and map `0` to `0` and `1`
//! to `rgb_max`, so both orders give the same integer for every finite value.
//!
//! The chroma terms (including the division by `kg`) depend only on the chroma
//! sample, so they are evaluated once per chroma sample and then duplicated.

use crate::lanes::LanesF32;
use crate::{RgbPlaneMut, YuvChroma, YuvPlanes, YuvToRgbParams};

/// Pixels quantized into planar scratch before they are interleaved: a multiple
/// of every level's block (`4 * WIDTH`), small enough to stay in the L1 cache.
const STRIP: usize = 256;

trait SrcSample: Copy {
    /// Whether a code can exceed `yuv_max` and needs the original's clamp.
    const CLAMP: bool;
    fn to_f32(self) -> f32;
    fn load_x2<L: LanesF32>(src: &[Self]) -> (L::V, L::V);
}

impl SrcSample for u8 {
    const CLAMP: bool = false;
    #[inline(always)]
    fn to_f32(self) -> f32 {
        f32::from(self)
    }
    #[inline(always)]
    fn load_x2<L: LanesF32>(src: &[u8]) -> (L::V, L::V) {
        L::load_u8_x2(src)
    }
}

impl SrcSample for u16 {
    const CLAMP: bool = true;
    #[inline(always)]
    fn to_f32(self) -> f32 {
        f32::from(self)
    }
    #[inline(always)]
    fn load_x2<L: LanesF32>(src: &[u16]) -> (L::V, L::V) {
        L::load_u16_x2(src)
    }
}

trait DstSample: Copy + Default {
    fn from_floor_clamped(v: f32, max_f: f32) -> Self;
    fn quantize_x2<L: LanesF32>(out: &mut [Self], lo: L::V, hi: L::V, max_f: L::V);
}

impl DstSample for u8 {
    #[inline(always)]
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    fn from_floor_clamped(v: f32, max_f: f32) -> u8 {
        v.floor().clamp(0.0, max_f) as u8
    }
    #[inline(always)]
    fn quantize_x2<L: LanesF32>(out: &mut [u8], lo: L::V, hi: L::V, max_f: L::V) {
        L::floor_clamp_u8_x2(out, lo, hi, max_f);
    }
}

impl DstSample for u16 {
    #[inline(always)]
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    fn from_floor_clamped(v: f32, max_f: f32) -> u16 {
        v.floor().clamp(0.0, max_f) as u16
    }
    #[inline(always)]
    fn quantize_x2<L: LanesF32>(out: &mut [u16], lo: L::V, hi: L::V, max_f: L::V) {
        L::floor_clamp_u16_x2(out, lo, hi, max_f);
    }
}

/// Offsets that chroma adds to (red, blue) or subtracts from (green) luma.
#[derive(Clone, Copy)]
struct ChromaTerms<V> {
    red: V,
    green: V,
    blue: V,
}

#[derive(Clone, Copy)]
struct Consts<V> {
    range_y: V,
    bias_y: V,
    range_uv: V,
    bias_uv: V,
    yuv_max: V,
    /// `2 * (1 - kr)`.
    red: V,
    /// `2 * (1 - kb)`.
    blue: V,
    /// `kr * (1 - kr)`.
    green_cr: V,
    /// `kb * (1 - kb)`.
    green_cb: V,
    kg: V,
    two: V,
    half: V,
    rgb_max: V,
}

impl Consts<f32> {
    #[inline(always)]
    fn from_params(p: &YuvToRgbParams) -> Self {
        Self {
            range_y: p.range_y,
            bias_y: p.bias_y,
            range_uv: p.range_uv,
            bias_uv: p.bias_uv,
            yuv_max: f32::from(p.yuv_max),
            red: 2.0_f32 * (1.0_f32 - p.kr),
            blue: 2.0_f32 * (1.0_f32 - p.kb),
            green_cr: p.kr * (1.0_f32 - p.kr),
            green_cb: p.kb * (1.0_f32 - p.kb),
            kg: p.kg,
            two: 2.0,
            half: 0.5,
            rgb_max: f32::from(p.rgb_max),
        }
    }

    #[inline(always)]
    fn code<S: SrcSample>(&self, sample: S) -> f32 {
        let code = sample.to_f32();
        if S::CLAMP {
            code.min(self.yuv_max)
        } else {
            code
        }
    }

    #[inline(always)]
    fn chroma<S: SrcSample>(&self, u: S, v: S) -> ChromaTerms<f32> {
        let cb = (self.code(u) - self.bias_uv) / self.range_uv;
        let cr = (self.code(v) - self.bias_uv) / self.range_uv;
        ChromaTerms {
            red: self.red * cr,
            green: self.two * (self.green_cr * cr + self.green_cb * cb) / self.kg,
            blue: self.blue * cb,
        }
    }

    #[inline(always)]
    fn quantize<D: DstSample>(&self, unit: f32) -> D {
        D::from_floor_clamped(self.half + unit * self.rgb_max, self.rgb_max)
    }

    #[inline(always)]
    fn opaque<D: DstSample>(&self) -> D {
        D::from_floor_clamped(self.rgb_max, self.rgb_max)
    }
}

impl<V: Copy> Consts<V> {
    #[inline(always)]
    fn splat<L: LanesF32<V = V>>(c: &Consts<f32>) -> Self {
        Self {
            range_y: L::splat(c.range_y),
            bias_y: L::splat(c.bias_y),
            range_uv: L::splat(c.range_uv),
            bias_uv: L::splat(c.bias_uv),
            yuv_max: L::splat(c.yuv_max),
            red: L::splat(c.red),
            blue: L::splat(c.blue),
            green_cr: L::splat(c.green_cr),
            green_cb: L::splat(c.green_cb),
            kg: L::splat(c.kg),
            two: L::splat(c.two),
            half: L::splat(c.half),
            rgb_max: L::splat(c.rgb_max),
        }
    }

    #[inline(always)]
    fn load<L: LanesF32<V = V>, S: SrcSample>(&self, src: &[S]) -> (V, V) {
        let (lo, hi) = S::load_x2::<L>(src);
        if S::CLAMP {
            (L::min(lo, self.yuv_max), L::min(hi, self.yuv_max))
        } else {
            (lo, hi)
        }
    }

    #[inline(always)]
    fn chroma_lanes<L: LanesF32<V = V>>(&self, u: V, v: V) -> ChromaTerms<V> {
        let cb = L::div(L::sub(u, self.bias_uv), self.range_uv);
        let cr = L::div(L::sub(v, self.bias_uv), self.range_uv);
        let green = L::add(L::mul(self.green_cr, cr), L::mul(self.green_cb, cb));
        ChromaTerms {
            red: L::mul(self.red, cr),
            green: L::div(L::mul(self.two, green), self.kg),
            blue: L::mul(self.blue, cb),
        }
    }

    #[inline(always)]
    fn scale<L: LanesF32<V = V>>(&self, unit: V) -> V {
        L::add(self.half, L::mul(unit, self.rgb_max))
    }
}

#[inline(always)]
fn dup<L: LanesF32>(terms: ChromaTerms<L::V>) -> [ChromaTerms<L::V>; 2] {
    let (r0, r1) = L::dup_lanes(terms.red);
    let (g0, g1) = L::dup_lanes(terms.green);
    let (b0, b1) = L::dup_lanes(terms.blue);
    [
        ChromaTerms {
            red: r0,
            green: g0,
            blue: b0,
        },
        ChromaTerms {
            red: r1,
            green: g1,
            blue: b1,
        },
    ]
}

/// Planar quantized samples of one strip, interleaved after the lanes ran.
struct Strip<D> {
    red: [D; STRIP],
    green: [D; STRIP],
    blue: [D; STRIP],
    alpha: [D; STRIP],
}

/// Write the first `out.len() / CH` strip pixels. A plain loop over one long
/// strip: the compiler turns it into the target's interleaved stores, without
/// further `unsafe` lane primitives.
#[inline(always)]
fn interleave<D: DstSample, const CH: usize>(strip: &Strip<D>, out: &mut [D]) {
    let count = out.len() / CH;
    let (red, green) = (&strip.red[..count], &strip.green[..count]);
    let (blue, alpha) = (&strip.blue[..count], &strip.alpha[..count]);
    for (i, pixel) in out.as_chunks_mut::<CH>().0.iter_mut().enumerate() {
        pixel[0] = red[i];
        pixel[1] = green[i];
        pixel[2] = blue[i];
        if CH == 4 {
            pixel[3] = alpha[i];
        }
    }
}

/// The source samples of one output row, without stride padding.
#[derive(Clone, Copy)]
struct Rows<'a, S> {
    y: &'a [S],
    u: &'a [S],
    v: &'a [S],
    alpha: Option<&'a [S]>,
}

/// One output row: `SHIFT_X` is the horizontal chroma shift, `CH` the channel
/// count of the interleaved output (`3` or `4`).
#[inline(always)]
fn convert_row<L: LanesF32, S: SrcSample, D: DstSample, const SHIFT_X: usize, const CH: usize>(
    sc: &Consts<f32>,
    vc: &Consts<L::V>,
    rows: Rows<'_, S>,
    strip: &mut Strip<D>,
    out: &mut [D],
) {
    let Rows {
        y: y_row,
        u: u_row,
        v: v_row,
        alpha: alpha_row,
    } = rows;
    let width = y_row.len();
    let half = 2 * L::WIDTH;
    let block = 2 * half;
    // One lane gains nothing from the planar strip: `Scalar` is the plain loop.
    let vec_end = if L::WIDTH == 1 {
        0
    } else {
        width / block * block
    };

    let mut x = 0;
    while x < vec_end {
        let strip_end = (x + STRIP).min(vec_end);
        let strip_start = x;
        while x < strip_end {
            let cx = x >> SHIFT_X;
            let (u0, u1) = vc.load::<L, S>(&u_row[cx..cx + half]);
            let (v0, v1) = vc.load::<L, S>(&v_row[cx..cx + half]);
            let c0 = vc.chroma_lanes::<L>(u0, v0);
            let c1 = vc.chroma_lanes::<L>(u1, v1);
            let chroma: [[ChromaTerms<L::V>; 2]; 2] = if SHIFT_X == 1 {
                [dup::<L>(c0), dup::<L>(c1)]
            } else {
                let (u2, u3) = vc.load::<L, S>(&u_row[x + half..x + block]);
                let (v2, v3) = vc.load::<L, S>(&v_row[x + half..x + block]);
                [
                    [c0, c1],
                    [vc.chroma_lanes::<L>(u2, v2), vc.chroma_lanes::<L>(u3, v3)],
                ]
            };
            for [c_lo, c_hi] in chroma {
                let at = x - strip_start..x - strip_start + half;
                let (y_lo, y_hi) = vc.load::<L, S>(&y_row[x..x + half]);
                let y_lo = L::div(L::sub(y_lo, vc.bias_y), vc.range_y);
                let y_hi = L::div(L::sub(y_hi, vc.bias_y), vc.range_y);
                D::quantize_x2::<L>(
                    &mut strip.red[at.clone()],
                    vc.scale::<L>(L::add(y_lo, c_lo.red)),
                    vc.scale::<L>(L::add(y_hi, c_hi.red)),
                    vc.rgb_max,
                );
                D::quantize_x2::<L>(
                    &mut strip.green[at.clone()],
                    vc.scale::<L>(L::sub(y_lo, c_lo.green)),
                    vc.scale::<L>(L::sub(y_hi, c_hi.green)),
                    vc.rgb_max,
                );
                D::quantize_x2::<L>(
                    &mut strip.blue[at.clone()],
                    vc.scale::<L>(L::add(y_lo, c_lo.blue)),
                    vc.scale::<L>(L::add(y_hi, c_hi.blue)),
                    vc.rgb_max,
                );
                if let Some(row) = alpha_row {
                    // No source clamp: `avifReformatAlpha` clamps only the result.
                    let (lo, hi) = S::load_x2::<L>(&row[x..x + half]);
                    D::quantize_x2::<L>(
                        &mut strip.alpha[at],
                        vc.scale::<L>(L::div(lo, vc.yuv_max)),
                        vc.scale::<L>(L::div(hi, vc.yuv_max)),
                        vc.rgb_max,
                    );
                }
                x += half;
            }
        }
        interleave::<D, CH>(strip, &mut out[strip_start * CH..strip_end * CH]);
    }
    while x < width {
        let c = sc.chroma(u_row[x >> SHIFT_X], v_row[x >> SHIFT_X]);
        let y = (sc.code(y_row[x]) - sc.bias_y) / sc.range_y;
        let pixel = &mut out[x * CH..(x + 1) * CH];
        pixel[0] = sc.quantize(y + c.red);
        pixel[1] = sc.quantize(y - c.green);
        pixel[2] = sc.quantize(y + c.blue);
        if CH == 4 {
            pixel[3] = alpha_row.map_or_else(
                || sc.opaque(),
                |row| sc.quantize(row[x].to_f32() / sc.yuv_max),
            );
        }
        x += 1;
    }
}

#[inline(always)]
fn convert_image<L: LanesF32, S: SrcSample, D: DstSample, const SHIFT_X: usize, const CH: usize>(
    params: &YuvToRgbParams,
    src: YuvPlanes<'_, S>,
    dst: RgbPlaneMut<'_, D>,
) {
    const { assert!(STRIP.is_multiple_of(4 * L::WIDTH)) };
    let sc = Consts::from_params(params);
    let vc = Consts::splat::<L>(&sc);
    let shift_y = usize::from(params.chroma == YuvChroma::Yuv420);
    let (width, height) = (src.width, src.height);
    let RgbPlaneMut { data, stride } = dst;
    let chroma_width = width.div_ceil(1 << SHIFT_X);
    let mut strip = Strip {
        red: [D::default(); STRIP],
        green: [D::default(); STRIP],
        blue: [D::default(); STRIP],
        alpha: [sc.opaque(); STRIP],
    };
    for row in 0..height {
        let y_at = row * src.y_stride;
        let u_at = (row >> shift_y) * src.u_stride;
        let v_at = (row >> shift_y) * src.v_stride;
        let out_at = row * stride;
        convert_row::<L, S, D, SHIFT_X, CH>(
            &sc,
            &vc,
            Rows {
                y: &src.y[y_at..y_at + width],
                u: &src.u[u_at..u_at + chroma_width],
                v: &src.v[v_at..v_at + chroma_width],
                alpha: src.alpha.map(|alpha| {
                    let at = row * src.alpha_stride;
                    &alpha[at..at + width]
                }),
            },
            &mut strip,
            &mut data[out_at..out_at + width * CH],
        );
    }
}

#[inline(always)]
fn dispatch<L: LanesF32, S: SrcSample, D: DstSample>(
    params: &YuvToRgbParams,
    src: YuvPlanes<'_, S>,
    dst: RgbPlaneMut<'_, D>,
) {
    match (params.chroma, params.channels) {
        (YuvChroma::Yuv444, 4) => convert_image::<L, S, D, 0, 4>(params, src, dst),
        (YuvChroma::Yuv444, _) => convert_image::<L, S, D, 0, 3>(params, src, dst),
        (_, 4) => convert_image::<L, S, D, 1, 4>(params, src, dst),
        (_, _) => convert_image::<L, S, D, 1, 3>(params, src, dst),
    }
}

#[inline(always)]
pub(crate) fn yuv_u8_to_rgb_u8<L: LanesF32>(
    params: &YuvToRgbParams,
    src: YuvPlanes<'_, u8>,
    dst: RgbPlaneMut<'_, u8>,
) {
    dispatch::<L, u8, u8>(params, src, dst);
}

#[inline(always)]
pub(crate) fn yuv_u16_to_rgb_u16<L: LanesF32>(
    params: &YuvToRgbParams,
    src: YuvPlanes<'_, u16>,
    dst: RgbPlaneMut<'_, u16>,
) {
    dispatch::<L, u16, u16>(params, src, dst);
}
