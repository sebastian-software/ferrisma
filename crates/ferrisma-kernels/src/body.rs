//! Kernel bodies, written once against [`Lanes`]. Safe Rust: slices are
//! bounds-checked, and the `Lanes` methods take fixed-size arrays.

use crate::Taps;
#[cfg(any(target_arch = "aarch64", target_arch = "x86_64"))]
use crate::lanes::LanesF32;
use crate::lanes::{Lanes, LanesF64, Scalar};

#[inline(always)]
fn horizontal_single<L: Lanes>(run: &[f32], weights: &[f32]) -> [f32; 4] {
    if L::SLOTS == 1 && L::HORIZONTAL_PIXELS > 1 {
        let mut acc = L::zero();
        let quads = weights.len() / 4;
        let q_taps = quads * 4;
        for (v, w) in run[..q_taps * 4]
            .as_chunks::<16>()
            .0
            .iter()
            .zip(weights[..q_taps].as_chunks::<4>().0.iter())
        {
            let wv = L::load(w);
            acc = L::fma_lane::<0>(acc, L::load(&v[0..4]), wv);
            acc = L::fma_lane::<1>(acc, L::load(&v[4..8]), wv);
            acc = L::fma_lane::<2>(acc, L::load(&v[8..12]), wv);
            acc = L::fma_lane::<3>(acc, L::load(&v[12..16]), wv);
        }
        for (v, &w) in run[q_taps * 4..]
            .as_chunks::<4>()
            .0
            .iter()
            .zip(&weights[q_taps..])
        {
            acc = L::fma(acc, L::load(v), L::splat(w));
        }
        return L::reduce_slots(acc);
    }
    let full = weights.len() / L::SLOTS * L::SLOTS;
    let mut sum = if full > 0 {
        let mut acc = L::zero();
        for (values, tap_weights) in run[..full * 4]
            .chunks_exact(L::SLOTS * 4)
            .zip(weights[..full].chunks_exact(L::SLOTS))
        {
            acc = L::fma(acc, L::load(values), L::slot_weights(tap_weights));
        }
        L::reduce_slots(acc)
    } else {
        [0.0; 4]
    };
    for (values, &weight) in run[full * 4..]
        .as_chunks::<4>()
        .0
        .iter()
        .zip(&weights[full..])
    {
        for (channel, value) in sum.iter_mut().enumerate() {
            *value = values[channel].mul_add(weight, *value);
        }
    }
    sum
}

/// Pipeline four independent output pixels on `SLOTS == 1` (`Neon`) while
/// accumulating every pixel's taps in exact sequential order `0, 1, ..., n-1`
/// (bit-identical to `Scalar`, 0 ULP).
#[inline(always)]
#[allow(clippy::too_many_lines)] // Four pipelined pixel lanes kept flat for register allocation.
fn horizontal_lane_4px<L: Lanes>(
    source: &[f32],
    taps: &Taps,
    base: usize,
    pixels: &mut [[f32; 4]],
) {
    let starts = &taps.starts[base..base + 4];
    let offsets = &taps.offsets[base..base + 5];
    let (s0, s1, s2, s3) = (
        starts[0] as usize * 4,
        starts[1] as usize * 4,
        starts[2] as usize * 4,
        starts[3] as usize * 4,
    );
    let (o0, o1, o2, o3, o4) = (
        offsets[0] as usize,
        offsets[1] as usize,
        offsets[2] as usize,
        offsets[3] as usize,
        offsets[4] as usize,
    );
    let w0 = &taps.weights[o0..o1];
    let w1 = &taps.weights[o1..o2];
    let w2 = &taps.weights[o2..o3];
    let w3 = &taps.weights[o3..o4];
    let r0 = &source[s0..s0 + w0.len() * 4];
    let r1 = &source[s1..s1 + w1.len() * 4];
    let r2 = &source[s2..s2 + w2.len() * 4];
    let r3 = &source[s3..s3 + w3.len() * 4];

    let common_len = w0.len().min(w1.len()).min(w2.len()).min(w3.len());
    if common_len < 4 {
        pixels[0] = horizontal_single::<L>(r0, w0);
        pixels[1] = horizontal_single::<L>(r1, w1);
        pixels[2] = horizontal_single::<L>(r2, w2);
        pixels[3] = horizontal_single::<L>(r3, w3);
        return;
    }
    let common_taps = common_len / 4 * 4;
    let common_vals = common_taps * 4;

    let mut acc0 = L::zero();
    let mut acc1 = L::zero();
    let mut acc2 = L::zero();
    let mut acc3 = L::zero();

    for (((v0, sw0), (v1, sw1)), ((v2, sw2), (v3, sw3))) in r0[..common_vals]
        .as_chunks::<16>()
        .0
        .iter()
        .zip(w0[..common_taps].as_chunks::<4>().0.iter())
        .zip(
            r1[..common_vals]
                .as_chunks::<16>()
                .0
                .iter()
                .zip(w1[..common_taps].as_chunks::<4>().0.iter()),
        )
        .zip(
            r2[..common_vals]
                .as_chunks::<16>()
                .0
                .iter()
                .zip(w2[..common_taps].as_chunks::<4>().0.iter())
                .zip(
                    r3[..common_vals]
                        .as_chunks::<16>()
                        .0
                        .iter()
                        .zip(w3[..common_taps].as_chunks::<4>().0.iter()),
                ),
        )
    {
        let wv0 = L::load(sw0);
        let wv1 = L::load(sw1);
        let wv2 = L::load(sw2);
        let wv3 = L::load(sw3);

        acc0 = L::fma_lane::<0>(acc0, L::load(&v0[0..4]), wv0);
        acc1 = L::fma_lane::<0>(acc1, L::load(&v1[0..4]), wv1);
        acc2 = L::fma_lane::<0>(acc2, L::load(&v2[0..4]), wv2);
        acc3 = L::fma_lane::<0>(acc3, L::load(&v3[0..4]), wv3);

        acc0 = L::fma_lane::<1>(acc0, L::load(&v0[4..8]), wv0);
        acc1 = L::fma_lane::<1>(acc1, L::load(&v1[4..8]), wv1);
        acc2 = L::fma_lane::<1>(acc2, L::load(&v2[4..8]), wv2);
        acc3 = L::fma_lane::<1>(acc3, L::load(&v3[4..8]), wv3);

        acc0 = L::fma_lane::<2>(acc0, L::load(&v0[8..12]), wv0);
        acc1 = L::fma_lane::<2>(acc1, L::load(&v1[8..12]), wv1);
        acc2 = L::fma_lane::<2>(acc2, L::load(&v2[8..12]), wv2);
        acc3 = L::fma_lane::<2>(acc3, L::load(&v3[8..12]), wv3);

        acc0 = L::fma_lane::<3>(acc0, L::load(&v0[12..16]), wv0);
        acc1 = L::fma_lane::<3>(acc1, L::load(&v1[12..16]), wv1);
        acc2 = L::fma_lane::<3>(acc2, L::load(&v2[12..16]), wv2);
        acc3 = L::fma_lane::<3>(acc3, L::load(&v3[12..16]), wv3);
    }

    for (((v0, &sw0), (v1, &sw1)), ((v2, &sw2), (v3, &sw3))) in r0[common_vals..common_len * 4]
        .as_chunks::<4>()
        .0
        .iter()
        .zip(&w0[common_taps..common_len])
        .zip(
            r1[common_vals..common_len * 4]
                .as_chunks::<4>()
                .0
                .iter()
                .zip(&w1[common_taps..common_len]),
        )
        .zip(
            r2[common_vals..common_len * 4]
                .as_chunks::<4>()
                .0
                .iter()
                .zip(&w2[common_taps..common_len])
                .zip(
                    r3[common_vals..common_len * 4]
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .zip(&w3[common_taps..common_len]),
                ),
        )
    {
        acc0 = L::fma(acc0, L::load(v0), L::splat(sw0));
        acc1 = L::fma(acc1, L::load(v1), L::splat(sw1));
        acc2 = L::fma(acc2, L::load(v2), L::splat(sw2));
        acc3 = L::fma(acc3, L::load(v3), L::splat(sw3));
    }

    if w0.len() != common_len
        || w1.len() != common_len
        || w2.len() != common_len
        || w3.len() != common_len
    {
        for (v, &w) in r0[common_len * 4..]
            .as_chunks::<4>()
            .0
            .iter()
            .zip(&w0[common_len..])
        {
            acc0 = L::fma(acc0, L::load(v), L::splat(w));
        }
        for (v, &w) in r1[common_len * 4..]
            .as_chunks::<4>()
            .0
            .iter()
            .zip(&w1[common_len..])
        {
            acc1 = L::fma(acc1, L::load(v), L::splat(w));
        }
        for (v, &w) in r2[common_len * 4..]
            .as_chunks::<4>()
            .0
            .iter()
            .zip(&w2[common_len..])
        {
            acc2 = L::fma(acc2, L::load(v), L::splat(w));
        }
        for (v, &w) in r3[common_len * 4..]
            .as_chunks::<4>()
            .0
            .iter()
            .zip(&w3[common_len..])
        {
            acc3 = L::fma(acc3, L::load(v), L::splat(w));
        }
    }

    L::store(&mut pixels[0], acc0);
    L::store(&mut pixels[1], acc1);
    L::store(&mut pixels[2], acc2);
    L::store(&mut pixels[3], acc3);
}

/// Pipeline two independent output pixels on `SLOTS >= 2` (`Avx2`, `Avx512`)
/// while preserving each pixel's exact `SLOTS`-strided accumulation order and
/// `reduce_slots` tail (bit-identical to single-pixel evaluation at the same
/// ISA level).
#[inline(always)]
fn horizontal_2px<L: Lanes>(source: &[f32], taps: &Taps, base: usize, pixels: &mut [[f32; 4]]) {
    let starts = &taps.starts[base..base + 2];
    let offsets = &taps.offsets[base..base + 3];
    let (s0, s1) = (starts[0] as usize * 4, starts[1] as usize * 4);
    let (o0, o1, o2) = (
        offsets[0] as usize,
        offsets[1] as usize,
        offsets[2] as usize,
    );
    let w0 = &taps.weights[o0..o1];
    let w1 = &taps.weights[o1..o2];
    let r0 = &source[s0..s0 + w0.len() * 4];
    let r1 = &source[s1..s1 + w1.len() * 4];

    let full0 = w0.len() / L::SLOTS * L::SLOTS;
    let full1 = w1.len() / L::SLOTS * L::SLOTS;
    let common = full0.min(full1);
    if common == 0 {
        pixels[0] = horizontal_single::<L>(r0, w0);
        pixels[1] = horizontal_single::<L>(r1, w1);
        return;
    }
    let step = L::SLOTS * 4;

    let mut acc0 = L::zero();
    let mut acc1 = L::zero();
    for ((v0, tw0), (v1, tw1)) in r0[..common * 4]
        .chunks_exact(step)
        .zip(w0[..common].chunks_exact(L::SLOTS))
        .zip(
            r1[..common * 4]
                .chunks_exact(step)
                .zip(w1[..common].chunks_exact(L::SLOTS)),
        )
    {
        acc0 = L::fma(acc0, L::load(v0), L::slot_weights(tw0));
        acc1 = L::fma(acc1, L::load(v1), L::slot_weights(tw1));
    }
    if full0 != common {
        for (v0, tw0) in r0[common * 4..full0 * 4]
            .chunks_exact(step)
            .zip(w0[common..full0].chunks_exact(L::SLOTS))
        {
            acc0 = L::fma(acc0, L::load(v0), L::slot_weights(tw0));
        }
    }
    if full1 != common {
        for (v1, tw1) in r1[common * 4..full1 * 4]
            .chunks_exact(step)
            .zip(w1[common..full1].chunks_exact(L::SLOTS))
        {
            acc1 = L::fma(acc1, L::load(v1), L::slot_weights(tw1));
        }
    }

    let mut sum0 = L::reduce_slots(acc0);
    for (values, &weight) in r0[full0 * 4..].as_chunks::<4>().0.iter().zip(&w0[full0..]) {
        for (channel, value) in sum0.iter_mut().enumerate() {
            *value = values[channel].mul_add(weight, *value);
        }
    }
    let mut sum1 = L::reduce_slots(acc1);
    for (values, &weight) in r1[full1 * 4..].as_chunks::<4>().0.iter().zip(&w1[full1..]) {
        for (channel, value) in sum1.iter_mut().enumerate() {
            *value = values[channel].mul_add(weight, *value);
        }
    }
    pixels[0] = sum0;
    pixels[1] = sum1;
}

/// See `Kernels::horizontal_rgba`. The caller has validated the lengths.
///
/// Pipelines `L::HORIZONTAL_PIXELS` independent output pixels (`4` on NEON
/// using `vld1q_f32` + `vfmaq_laneq_f32` in exact sequential tap order, `2` on
/// AVX2 and AVX-512 preserving each pixel's exact `SLOTS`-strided accumulation
/// order and `reduce_slots` tail), staying bit-identical to single-pixel
/// evaluation at every ISA level (and bit-identical to `Scalar` on `Neon`).
#[inline(always)]
pub(crate) fn horizontal_rgba<L: Lanes>(source: &[f32], taps: &Taps, out: &mut [f32]) {
    let pixels = out.as_chunks_mut::<4>().0;
    if L::SLOTS == 1 && L::HORIZONTAL_PIXELS > 1 && taps.max_run < 4 {
        for ((&start_px, bounds), pixel) in taps
            .starts
            .iter()
            .zip(taps.offsets.windows(2))
            .zip(pixels.iter_mut())
        {
            let start = start_px as usize * 4;
            let weights = &taps.weights[bounds[0] as usize..bounds[1] as usize];
            let run = &source[start..start + weights.len() * 4];
            let acc = match weights.len() {
                0 => L::zero(),
                1 => L::fma(L::zero(), L::load(&run[..4]), L::splat(weights[0])),
                2 => {
                    let a = L::fma(L::zero(), L::load(&run[..4]), L::splat(weights[0]));
                    L::fma(a, L::load(&run[4..8]), L::splat(weights[1]))
                }
                3 => {
                    let a = L::fma(L::zero(), L::load(&run[..4]), L::splat(weights[0]));
                    let a = L::fma(a, L::load(&run[4..8]), L::splat(weights[1]));
                    L::fma(a, L::load(&run[8..12]), L::splat(weights[2]))
                }
                _ => unreachable!(),
            };
            L::store(pixel, acc);
        }
        return;
    }
    let mut pos = 0;
    if L::SLOTS == 1 && L::HORIZONTAL_PIXELS == 4 {
        while pos + 4 <= pixels.len() {
            horizontal_lane_4px::<L>(source, taps, pos, &mut pixels[pos..pos + 4]);
            pos += 4;
        }
    } else if L::SLOTS >= 2
        && L::HORIZONTAL_PIXELS == 2
        && usize::try_from(taps.max_run).unwrap_or(usize::MAX) >= L::SLOTS
    {
        while pos + 2 <= pixels.len() {
            horizontal_2px::<L>(source, taps, pos, &mut pixels[pos..pos + 2]);
            pos += 2;
        }
    }
    for (offset, pixel) in pixels[pos..].iter_mut().enumerate() {
        let position = pos + offset;
        let start = taps.starts[position] as usize * 4;
        let weights =
            &taps.weights[taps.offsets[position] as usize..taps.offsets[position + 1] as usize];
        let run = &source[start..start + weights.len() * 4];
        *pixel = horizontal_single::<L>(run, weights);
    }
}

/// See `Kernels::axpy`. The caller has validated the lengths.
#[inline(always)]
pub(crate) fn axpy<L: Lanes>(acc: &mut [f32], row: &[f32], weight: f32) {
    let width = L::SLOTS * 4;
    let full = acc.len() / width * width;
    let splat = L::splat(weight);
    let (acc_body, acc_tail) = acc.split_at_mut(full);
    let (row_body, row_tail) = row.split_at(full);
    for (a, r) in acc_body
        .chunks_exact_mut(width)
        .zip(row_body.chunks_exact(width))
    {
        L::store(a, L::fma(L::load(a), L::load(r), splat));
    }
    for (a, &r) in acc_tail.iter_mut().zip(row_tail) {
        *a = r.mul_add(weight, *a);
    }
}

/// Column strip width in `f32` elements (`8 KiB`) used when `rows.len() > 4`.
/// Divisible by `8 * 4` (NEON), `4 * 8` (AVX2), and `4 * 16` (AVX-512),
/// bounding concurrent streams per pass to 5 (4 input strips + 1 output strip,
/// `40 KiB` working set across the 5 strips) to reduce intermediate output
/// read-modify-write traffic by up to 4× and improve locality on wide rows and
/// power-of-two contiguous ring strides (e.g. 8192-pixel = 128 KiB rows in
/// `fast_execute::run_sequential`).
const VERTICAL_COL_TILE: usize = 2048;

#[inline(always)]
#[allow(clippy::too_many_lines)] // Register-blocked 8/4/2/1 unroll tiers kept flat for LLVM.
fn vertical_strip<L: Lanes, const FIRST: bool>(
    rows: &[&[f32]],
    weights: &[f32],
    out: &mut [f32],
    col_start: usize,
    col_end: usize,
) {
    let w = L::SLOTS * 4;
    let mut col = col_start;

    if L::VERTICAL_UNROLL == 8 {
        let block = w * 8;
        while col + block <= col_end {
            let (mut a0, mut a1, mut a2, mut a3, mut a4, mut a5, mut a6, mut a7) = if FIRST {
                (
                    L::zero(),
                    L::zero(),
                    L::zero(),
                    L::zero(),
                    L::zero(),
                    L::zero(),
                    L::zero(),
                    L::zero(),
                )
            } else {
                let o = &out[col..col + block];
                (
                    L::load(&o[0..w]),
                    L::load(&o[w..w * 2]),
                    L::load(&o[w * 2..w * 3]),
                    L::load(&o[w * 3..w * 4]),
                    L::load(&o[w * 4..w * 5]),
                    L::load(&o[w * 5..w * 6]),
                    L::load(&o[w * 6..w * 7]),
                    L::load(&o[w * 7..w * 8]),
                )
            };
            for (row, &weight) in rows.iter().zip(weights) {
                let wv = L::splat(weight);
                let r = &row[col..col + block];
                a0 = L::fma(a0, L::load(&r[0..w]), wv);
                a1 = L::fma(a1, L::load(&r[w..w * 2]), wv);
                a2 = L::fma(a2, L::load(&r[w * 2..w * 3]), wv);
                a3 = L::fma(a3, L::load(&r[w * 3..w * 4]), wv);
                a4 = L::fma(a4, L::load(&r[w * 4..w * 5]), wv);
                a5 = L::fma(a5, L::load(&r[w * 5..w * 6]), wv);
                a6 = L::fma(a6, L::load(&r[w * 6..w * 7]), wv);
                a7 = L::fma(a7, L::load(&r[w * 7..w * 8]), wv);
            }
            let o = &mut out[col..col + block];
            L::store(&mut o[0..w], a0);
            L::store(&mut o[w..w * 2], a1);
            L::store(&mut o[w * 2..w * 3], a2);
            L::store(&mut o[w * 3..w * 4], a3);
            L::store(&mut o[w * 4..w * 5], a4);
            L::store(&mut o[w * 5..w * 6], a5);
            L::store(&mut o[w * 6..w * 7], a6);
            L::store(&mut o[w * 7..w * 8], a7);
            col += block;
        }
    }

    if L::VERTICAL_UNROLL >= 4 {
        let block = w * 4;
        while col + block <= col_end {
            let (mut a0, mut a1, mut a2, mut a3) = if FIRST {
                (L::zero(), L::zero(), L::zero(), L::zero())
            } else {
                let o = &out[col..col + block];
                (
                    L::load(&o[0..w]),
                    L::load(&o[w..w * 2]),
                    L::load(&o[w * 2..w * 3]),
                    L::load(&o[w * 3..w * 4]),
                )
            };
            for (row, &weight) in rows.iter().zip(weights) {
                let wv = L::splat(weight);
                let r = &row[col..col + block];
                a0 = L::fma(a0, L::load(&r[0..w]), wv);
                a1 = L::fma(a1, L::load(&r[w..w * 2]), wv);
                a2 = L::fma(a2, L::load(&r[w * 2..w * 3]), wv);
                a3 = L::fma(a3, L::load(&r[w * 3..w * 4]), wv);
            }
            let o = &mut out[col..col + block];
            L::store(&mut o[0..w], a0);
            L::store(&mut o[w..w * 2], a1);
            L::store(&mut o[w * 2..w * 3], a2);
            L::store(&mut o[w * 3..w * 4], a3);
            col += block;
        }
    } else if L::VERTICAL_UNROLL == 2 {
        let block = w * 2;
        while col + block <= col_end {
            let (mut a0, mut a1) = if FIRST {
                (L::zero(), L::zero())
            } else {
                let o = &out[col..col + block];
                (L::load(&o[0..w]), L::load(&o[w..w * 2]))
            };
            for (row, &weight) in rows.iter().zip(weights) {
                let wv = L::splat(weight);
                let r = &row[col..col + block];
                a0 = L::fma(a0, L::load(&r[0..w]), wv);
                a1 = L::fma(a1, L::load(&r[w..w * 2]), wv);
            }
            let o = &mut out[col..col + block];
            L::store(&mut o[0..w], a0);
            L::store(&mut o[w..w * 2], a1);
            col += block;
        }
    }

    while col + w <= col_end {
        let mut a0 = if FIRST {
            L::zero()
        } else {
            L::load(&out[col..col + w])
        };
        for (row, &weight) in rows.iter().zip(weights) {
            a0 = L::fma(a0, L::load(&row[col..col + w]), L::splat(weight));
        }
        L::store(&mut out[col..col + w], a0);
        col += w;
    }

    while col < col_end {
        let mut a = if FIRST { 0.0 } else { out[col] };
        for (row, &weight) in rows.iter().zip(weights) {
            a = row[col].mul_add(weight, a);
        }
        out[col] = a;
        col += 1;
    }
}

/// Four-row fused vertical strip with hoisted weights and pre-sliced rows
/// (`r0..r3`, `out` all have identical length). Bounding each pass to four live
/// input streams plus `out` improves locality on wide rows and power-of-two
/// contiguous ring strides (e.g. 8192-pixel = 128 KiB rows), eliminates
/// per-block weight broadcasts (`splat`) and bounds checks, and accumulates
/// taps `0, 1, 2, 3` in exact order.
#[inline(always)]
#[allow(clippy::too_many_arguments, clippy::too_many_lines)]
fn vertical_strip_4<L: Lanes, const FIRST: bool>(
    r0: &[f32],
    r1: &[f32],
    r2: &[f32],
    r3: &[f32],
    w0: f32,
    w1: f32,
    w2: f32,
    w3: f32,
    out: &mut [f32],
) {
    let w = L::SLOTS * 4;
    let (wv0, wv1, wv2, wv3) = (L::splat(w0), L::splat(w1), L::splat(w2), L::splat(w3));
    let len = out.len();
    let mut col = 0;

    let block = w * 4;
    while col + block <= len {
        let (mut a0, mut a1, mut a2, mut a3) = if FIRST {
            (L::zero(), L::zero(), L::zero(), L::zero())
        } else {
            let o = &out[col..col + block];
            (
                L::load(&o[0..w]),
                L::load(&o[w..w * 2]),
                L::load(&o[w * 2..w * 3]),
                L::load(&o[w * 3..w * 4]),
            )
        };
        let s0 = &r0[col..col + block];
        a0 = L::fma(a0, L::load(&s0[0..w]), wv0);
        a1 = L::fma(a1, L::load(&s0[w..w * 2]), wv0);
        a2 = L::fma(a2, L::load(&s0[w * 2..w * 3]), wv0);
        a3 = L::fma(a3, L::load(&s0[w * 3..w * 4]), wv0);
        let s1 = &r1[col..col + block];
        a0 = L::fma(a0, L::load(&s1[0..w]), wv1);
        a1 = L::fma(a1, L::load(&s1[w..w * 2]), wv1);
        a2 = L::fma(a2, L::load(&s1[w * 2..w * 3]), wv1);
        a3 = L::fma(a3, L::load(&s1[w * 3..w * 4]), wv1);
        let s2 = &r2[col..col + block];
        a0 = L::fma(a0, L::load(&s2[0..w]), wv2);
        a1 = L::fma(a1, L::load(&s2[w..w * 2]), wv2);
        a2 = L::fma(a2, L::load(&s2[w * 2..w * 3]), wv2);
        a3 = L::fma(a3, L::load(&s2[w * 3..w * 4]), wv2);
        let s3 = &r3[col..col + block];
        a0 = L::fma(a0, L::load(&s3[0..w]), wv3);
        a1 = L::fma(a1, L::load(&s3[w..w * 2]), wv3);
        a2 = L::fma(a2, L::load(&s3[w * 2..w * 3]), wv3);
        a3 = L::fma(a3, L::load(&s3[w * 3..w * 4]), wv3);
        let o = &mut out[col..col + block];
        L::store(&mut o[0..w], a0);
        L::store(&mut o[w..w * 2], a1);
        L::store(&mut o[w * 2..w * 3], a2);
        L::store(&mut o[w * 3..w * 4], a3);
        col += block;
    }

    while col + w <= len {
        let mut a0 = if FIRST {
            L::zero()
        } else {
            L::load(&out[col..col + w])
        };
        a0 = L::fma(a0, L::load(&r0[col..col + w]), wv0);
        a0 = L::fma(a0, L::load(&r1[col..col + w]), wv1);
        a0 = L::fma(a0, L::load(&r2[col..col + w]), wv2);
        a0 = L::fma(a0, L::load(&r3[col..col + w]), wv3);
        L::store(&mut out[col..col + w], a0);
        col += w;
    }

    while col < len {
        let mut a = if FIRST { 0.0 } else { out[col] };
        a = r0[col].mul_add(w0, a);
        a = r1[col].mul_add(w1, a);
        a = r2[col].mul_add(w2, a);
        a = r3[col].mul_add(w3, a);
        out[col] = a;
        col += 1;
    }
}

/// Shared body for `vertical_rgba` (`INIT = true`, starting from `0.0`) and
/// `vertical_rgba_add` (`INIT = false`, accumulating into existing `out`).
#[inline(always)]
fn vertical_rgba_inner<L: Lanes, const INIT: bool>(
    rows: &[&[f32]],
    weights: &[f32],
    out: &mut [f32],
) {
    if rows.len() < 4 {
        vertical_strip::<L, INIT>(rows, weights, out, 0, out.len());
        return;
    }
    if rows.len() == 4 {
        vertical_strip_4::<L, INIT>(
            rows[0], rows[1], rows[2], rows[3], weights[0], weights[1], weights[2], weights[3], out,
        );
        return;
    }
    let mut col_start = 0;
    while col_start < out.len() {
        let col_end = (col_start + VERTICAL_COL_TILE).min(out.len());
        let out_strip = &mut out[col_start..col_end];
        let mut tap = 0;
        let mut first = INIT;
        while tap + 4 <= rows.len() {
            let (r0, r1, r2, r3) = (
                &rows[tap][col_start..col_end],
                &rows[tap + 1][col_start..col_end],
                &rows[tap + 2][col_start..col_end],
                &rows[tap + 3][col_start..col_end],
            );
            if first {
                vertical_strip_4::<L, true>(
                    r0,
                    r1,
                    r2,
                    r3,
                    weights[tap],
                    weights[tap + 1],
                    weights[tap + 2],
                    weights[tap + 3],
                    out_strip,
                );
                first = false;
            } else {
                vertical_strip_4::<L, false>(
                    r0,
                    r1,
                    r2,
                    r3,
                    weights[tap],
                    weights[tap + 1],
                    weights[tap + 2],
                    weights[tap + 3],
                    out_strip,
                );
            }
            tap += 4;
        }
        if tap < rows.len() {
            if first {
                vertical_strip::<L, true>(&rows[tap..], &weights[tap..], out, col_start, col_end);
            } else {
                vertical_strip::<L, false>(&rows[tap..], &weights[tap..], out, col_start, col_end);
            }
        }
        col_start = col_end;
    }
}

/// See `Kernels::vertical_rgba`. The caller has validated that `rows.len() ==
/// weights.len()`, every `row.len() == out.len()`, and `rows` is non-empty.
///
/// Each element accumulates taps in exact order `0..rows.len()` starting from
/// `0.0` via fused multiply-add, so results are bit-identical to zeroing `out`
/// and running `axpy` per tap at every ISA level.
#[inline(always)]
pub(crate) fn vertical_rgba<L: Lanes>(rows: &[&[f32]], weights: &[f32], out: &mut [f32]) {
    vertical_rgba_inner::<L, true>(rows, weights, out);
}

/// See `Kernels::vertical_rgba_add`. Accumulates `rows * weights` into
/// existing `acc` in exact tap order `0..rows.len()`.
#[inline(always)]
pub(crate) fn vertical_rgba_add<L: Lanes>(rows: &[&[f32]], weights: &[f32], acc: &mut [f32]) {
    vertical_rgba_inner::<L, false>(rows, weights, acc);
}

/// Degree-8 Remez minimax coefficients for `u^1.6` on
/// `[((0.04045 + 0.055) / 1.055)^0.25, 1.0]`, weighted by `1 / u^1.6`
/// (max relative error `1.39e-10`). With `t = (|x| + 0.055) / 1.055` and
/// `u = sqrt(sqrt(t))`, `t^2 * P(u)` matches `((|x| + 0.055) / 1.055)^2.4`
/// to `< 1.4e-10` relative error (430x finer than 1 ULP of `f32`).
const EOTF_C0: f64 = -6.335_193_213_440_115e-03;
const EOTF_C1: f64 = 1.838_822_428_917_036e-01;
const EOTF_C2: f64 = 1.306_064_415_403_507_3e+00;
const EOTF_C3: f64 = -1.004_001_397_013_697_2e+00;
const EOTF_C4: f64 = 9.792_986_212_645_558e-01;
const EOTF_C5: f64 = -7.356_100_235_950_327e-01;
const EOTF_C6: f64 = 3.759_463_673_632_575e-01;
const EOTF_C7: f64 = -1.151_308_532_324_695e-01;
const EOTF_C8: f64 = 1.588_582_027_037_883_2e-02;

#[inline(always)]
fn srgb_to_linear_unit<L: LanesF64>(x: L::V) -> L::V {
    let ax = L::abs(x);
    let linear_seg = L::mul(ax, L::splat(1.0 / 12.92));
    let t = L::mul_add(L::splat(0.055 / 1.055), ax, L::splat(1.0 / 1.055));
    let u = L::sqrt(L::sqrt(t));
    let u2 = L::mul(u, u);
    let u4 = L::mul(u2, u2);
    let u8 = L::mul(u4, u4);
    let p01 = L::mul_add(L::splat(EOTF_C0), L::splat(EOTF_C1), u);
    let p23 = L::mul_add(L::splat(EOTF_C2), L::splat(EOTF_C3), u);
    let p45 = L::mul_add(L::splat(EOTF_C4), L::splat(EOTF_C5), u);
    let p67 = L::mul_add(L::splat(EOTF_C6), L::splat(EOTF_C7), u);
    let p03 = L::mul_add(p01, p23, u2);
    let p47 = L::mul_add(p45, p67, u2);
    let p07 = L::mul_add(p03, p47, u4);
    let poly = L::mul_add(p07, L::splat(EOTF_C8), u8);
    let curved = L::mul(L::mul(t, t), poly);
    let mag = L::select_le(ax, L::splat(0.040_45), linear_seg, curved);
    L::copysign(mag, x)
}

/// Exact `f32` magnitude bit pattern for the sRGB linear-segment threshold
/// `0.04045_f32` (`f64::from(0.04045_f32) < 0.04045_f64`, while the next `f32`
/// up exceeds `0.04045_f64`).
const EOTF_LINEAR_THRESHOLD_BITS: u32 = 0.040_45_f32.to_bits();
/// Exact `f32` magnitude bit pattern for `1.0_f32`.
const UNIT_BITS: u32 = 1.0_f32.to_bits();

/// Scalar counterpart of [`srgb_to_linear_unit`] using `L::scalar_mul_add`, so
/// tails and mixed-range vectors execute the exact same fused or unfused
/// arithmetic as `L`'s vector path.
#[inline(always)]
fn srgb_to_linear_unit_scalar<L: LanesF64>(x: f64) -> f64 {
    let ax = x.abs();
    if ax <= 0.040_45 {
        return x * (1.0 / 12.92);
    }
    let t = L::scalar_mul_add(0.055 / 1.055, ax, 1.0 / 1.055);
    let u = t.sqrt().sqrt();
    let u2 = u * u;
    let u4 = u2 * u2;
    let u8 = u4 * u4;
    let p01 = L::scalar_mul_add(EOTF_C0, EOTF_C1, u);
    let p23 = L::scalar_mul_add(EOTF_C2, EOTF_C3, u);
    let p45 = L::scalar_mul_add(EOTF_C4, EOTF_C5, u);
    let p67 = L::scalar_mul_add(EOTF_C6, EOTF_C7, u);
    let p03 = L::scalar_mul_add(p01, p23, u2);
    let p47 = L::scalar_mul_add(p45, p67, u2);
    let p07 = L::scalar_mul_add(p03, p47, u4);
    let poly = L::scalar_mul_add(p07, EOTF_C8, u8);
    let curved = (t * t) * poly;
    curved.copysign(x)
}

#[inline(always)]
fn srgb_to_linear_scalar<L: LanesF64>(sample: f32) -> f64 {
    let value = f64::from(sample);
    if value.abs() <= 1.0 {
        srgb_to_linear_unit_scalar::<L>(value)
    } else {
        let magnitude = value.abs();
        value.signum() * ((magnitude + 0.055) / 1.055).powf(2.4)
    }
}

/// Largest unsigned magnitude bit pattern across `samples`. Branchless so
/// LLVM auto-vectorizes it with `umax` / `vpmaxud`.
#[inline(always)]
fn max_abs_bits(samples: &[f32]) -> u32 {
    let mut max_bits = 0_u32;
    for &sample in samples {
        max_bits = max_bits.max(sample.to_bits() & 0x7FFF_FFFF);
    }
    max_bits
}

/// See `Kernels::srgb_to_linear`. The caller has validated the lengths.
#[inline(always)]
pub(crate) fn srgb_to_linear<L: LanesF64>(src: &[f32], dst: &mut [f64]) {
    let width = L::WIDTH;
    let full = src.len() / width * width;
    let (src_body, src_tail) = src.split_at(full);
    let (dst_body, dst_tail) = dst.split_at_mut(full);
    let peak = max_abs_bits(src_body);
    if peak <= EOTF_LINEAR_THRESHOLD_BITS {
        let inv = L::splat(1.0 / 12.92);
        for (s, d) in src_body
            .chunks_exact(width)
            .zip(dst_body.chunks_exact_mut(width))
        {
            L::store_f64(d, L::mul(L::load_f32(s), inv));
        }
    } else if peak <= UNIT_BITS {
        for (s, d) in src_body
            .chunks_exact(width)
            .zip(dst_body.chunks_exact_mut(width))
        {
            L::store_f64(d, srgb_to_linear_unit::<L>(L::load_f32(s)));
        }
    } else {
        let one = L::splat(1.0);
        for (s, d) in src_body
            .chunks_exact(width)
            .zip(dst_body.chunks_exact_mut(width))
        {
            let x = L::load_f32(s);
            if L::all_le(L::abs(x), one) {
                L::store_f64(d, srgb_to_linear_unit::<L>(x));
            } else {
                for (out, &sample) in d.iter_mut().zip(s) {
                    *out = srgb_to_linear_scalar::<L>(sample);
                }
            }
        }
    }
    for (out, &sample) in dst_tail.iter_mut().zip(src_tail) {
        *out = srgb_to_linear_scalar::<L>(sample);
    }
}

/// Maximum distance from the rounded integer (`|scaled - round(scaled)|`) for
/// which the polynomial OETF on the curved segment cannot straddle a half-code
/// rounding threshold `k + 0.5`. The polynomial error on `(0.0031308, 1.0]` is
/// `< 6e-11` (`< 4e-6` of a 16-bit code step, including `a * b + c` vs FMA
/// differences `< 1e-14`); a `1e-4` guard band is >25x wider while keeping
/// over 99.98% of curved lanes on the SIMD fast path. Linear-segment lanes
/// (`<= 0.0031308`) are exact (`12.92 * clamped`) and pass limit `1.0` so they
/// never trigger refinement.
const HALF_CODE_LIMIT: f64 = 0.5 - 1.0e-4;

/// Largest `f32` value whose widened `f64` is `<= 0.0031308_f64`.
const OETF_LINEAR_THRESHOLD_F32: f32 = {
    let x = 0.003_130_8_f32;
    if (x as f64) <= 0.003_130_8_f64 {
        x
    } else {
        x.next_down()
    }
};

/// `true` iff every finite sample in `samples` falls in the exact linear OETF
/// segment (`<= 0.0031308_f64`, including negative values clamped to `0.0`).
/// Short-circuits on the first bright sample so normal images pay ~0 overhead.
#[inline(always)]
fn all_oetf_linear(samples: &[f32]) -> bool {
    samples
        .iter()
        .all(|&sample| sample <= OETF_LINEAR_THRESHOLD_F32)
}

/// Degree-8 Remez minimax approximation of `1.055 * z^(10/3) - 0.055` on
/// `[0.0031308^0.125, 1.0]` with `z = sqrt(sqrt(sqrt(x)))` (max absolute error
/// `5.91e-11`, or `3.9e-6` of a 16-bit code step). Returns `(encoded, limit)`
/// where linear-segment lanes (`<= 0.0031308`) carry `limit = 1.0` (exact, no
/// refinement needed) and curved lanes carry `limit = HALF_CODE_LIMIT`.
#[inline(always)]
fn linear_to_srgb_unit<L: LanesF64>(x: L::V) -> (L::V, L::V) {
    const C0: f64 = -5.542_793_273_847_191_5e-02;
    const C1: f64 = 7.009_144_686_315_251e-03;
    const C2: f64 = -6.102_448_520_459_556e-02;
    const C3: f64 = 6.882_975_397_802_682e-01;
    const C4: f64 = 6.016_079_414_773_584e-01;
    const C5: f64 = -2.670_754_412_189_171_3e-01;
    const C6: f64 = 1.148_725_112_899_608_6e-01;
    const C7: f64 = -3.259_848_748_051_394e-02;
    const C8: f64 = 4.339_209_467_645_605_5e-03;

    let clamped = L::clamp01(x);
    let threshold = L::splat(0.003_130_8);
    let linear_seg = L::mul(clamped, L::splat(12.92));
    let z = L::sqrt(L::sqrt(L::sqrt(clamped)));
    let z2 = L::mul(z, z);
    let z4 = L::mul(z2, z2);
    let z8 = L::mul(z4, z4);
    let p01 = L::mul_add(L::splat(C0), L::splat(C1), z);
    let p23 = L::mul_add(L::splat(C2), L::splat(C3), z);
    let p45 = L::mul_add(L::splat(C4), L::splat(C5), z);
    let p67 = L::mul_add(L::splat(C6), L::splat(C7), z);
    let p03 = L::mul_add(p01, p23, z2);
    let p47 = L::mul_add(p45, p67, z2);
    let p07 = L::mul_add(p03, p47, z4);
    let curved = L::mul_add(p07, L::splat(C8), z8);
    let encoded = L::select_le(clamped, threshold, linear_seg, curved);
    let limit = L::select_le(clamped, threshold, L::splat(1.0), L::splat(HALF_CODE_LIMIT));
    (encoded, limit)
}

/// The `f64` reference: clamp to `[0, 1]`, sRGB OETF, scale, round half away
/// from zero.
fn exact_linear_to_srgb(linear: f32, max: u16) -> u16 {
    #[allow(clippy::manual_clamp)]
    let clamped = f64::from(linear).max(0.0).min(1.0);
    let encoded = if clamped <= 0.003_130_8 {
        12.92 * clamped
    } else {
        1.055 * clamped.powf(1.0 / 2.4) - 0.055
    };
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    {
        (encoded * f64::from(max)).round() as u16
    }
}

/// Exact `f64` sRGB OETF fallback for only the curved-segment lanes whose
/// polynomial output landed inside the half-code guard band around `k + 0.5`
/// (indicated by set bits in `mask`). Keeping this out-of-line avoids spilling
/// SIMD registers in the fast path.
#[cold]
#[inline(never)]
fn refine_linear_to_srgb_u16_masked(src: &[f32], max: u16, dst: &mut [u16], mut mask: u8) {
    while mask != 0 {
        let lane = mask.trailing_zeros() as usize;
        mask &= mask - 1;
        dst[lane] = exact_linear_to_srgb(src[lane], max);
    }
}

/// See `Kernels::linear_to_srgb_u16`. The caller has validated the lengths and
/// finiteness of `linear`.
#[inline(always)]
pub(crate) fn linear_to_srgb_u16<L: LanesF64>(linear: &[f32], max: u16, out: &mut [u16]) {
    let width = L::WIDTH;
    let full = linear.len() / width * width;
    let (src_body, src_tail) = linear.split_at(full);
    let (dst_body, dst_tail) = out.split_at_mut(full);
    let scale = L::splat(f64::from(max));
    let scale_scalar = f64::from(max);
    if all_oetf_linear(linear) {
        let slope = L::splat(12.92);
        let one = L::splat(1.0);
        for (s, d) in src_body
            .chunks_exact(width)
            .zip(dst_body.chunks_exact_mut(width))
        {
            let encoded = L::mul(L::clamp01(L::load_f32(s)), slope);
            let _ = L::store_u16_round_checked(d, L::mul(encoded, scale), one);
        }
        for (&s, d) in src_tail.iter().zip(dst_tail) {
            let clamped = Scalar::clamp01(f64::from(s));
            let _ = Scalar::store_u16_round_checked(
                std::slice::from_mut(d),
                (clamped * 12.92) * scale_scalar,
                1.0,
            );
        }
        return;
    }
    for (s, d) in src_body
        .chunks_exact(width)
        .zip(dst_body.chunks_exact_mut(width))
    {
        let (encoded, limit) = linear_to_srgb_unit::<L>(L::load_f32(s));
        let mask = L::store_u16_round_checked(d, L::mul(encoded, scale), limit);
        if mask != 0 {
            refine_linear_to_srgb_u16_masked(s, max, d, mask);
        }
    }
    for (&s, d) in src_tail.iter().zip(dst_tail) {
        let clamped = Scalar::clamp01(f64::from(s));
        if clamped <= 0.003_130_8 {
            let _ = Scalar::store_u16_round_checked(
                std::slice::from_mut(d),
                (clamped * 12.92) * scale_scalar,
                1.0,
            );
        } else {
            let (encoded, limit) = linear_to_srgb_unit::<Scalar>(clamped);
            let mask = Scalar::store_u16_round_checked(
                std::slice::from_mut(d),
                encoded * scale_scalar,
                limit,
            );
            if mask != 0 {
                refine_linear_to_srgb_u16_masked(
                    std::slice::from_ref(&s),
                    max,
                    std::slice::from_mut(d),
                    mask,
                );
            }
        }
    }
}

/// `255 * srgb_oetf(x) + 0.5` as a polynomial in `x^(1/4)`, lowest power
/// first, for `x` in `[0.0031308, 1]`.
#[cfg(any(target_arch = "aarch64", target_arch = "x86_64"))]
const SRGB8_POLY: [f32; 7] = [
    -14.733_448,
    36.199_36,
    345.416_03,
    -210.446_4,
    158.355_58,
    -75.033_15,
    15.742_248,
];

/// Half-width, in codes, of the band around a code boundary in which the
/// polynomial does not decide. Its error, rounding included, is far smaller:
/// `linear_rgba_to_srgb8_opaque_matches_the_reference_for_every_unit_f32`
/// checks every `f32` in `[0, 1]`.
#[cfg(any(target_arch = "aarch64", target_arch = "x86_64"))]
const SRGB8_GUARD: f32 = 1.0e-3;

/// Encode the lanes that are too close to a code boundary with the reference.
#[cfg(any(target_arch = "aarch64", target_arch = "x86_64"))]
#[cold]
#[inline(never)]
fn refine_srgb8(linear: &[f32], low: &[u8], out: &mut [u8]) {
    for ((&linear, &low), out) in linear.iter().zip(low).zip(out) {
        if *out != low {
            #[allow(clippy::cast_possible_truncation)]
            {
                *out = exact_linear_to_srgb(linear, 255) as u8;
            }
        }
    }
}

/// `255 * srgb_oetf(x) + 0.5`. This is a function and not a closure because a
/// closure has no `#[inline(always)]`: left out of line, it would run without
/// the target features of the caller and call every intrinsic.
#[cfg(any(target_arch = "aarch64", target_arch = "x86_64"))]
#[inline(always)]
fn srgb8_scaled<L: LanesF32>(linear: L::V) -> L::V {
    let [c0, c1, c2, c3, c4, c5, c6] = SRGB8_POLY;
    let linear = L::min(linear, L::splat(1.0));
    let root = L::sqrt(L::sqrt(linear));
    let root2 = L::mul(root, root);
    let root4 = L::mul(root2, root2);
    let c01 = L::mul_add(L::splat(c0), L::splat(c1), root);
    let c23 = L::mul_add(L::splat(c2), L::splat(c3), root);
    let c45 = L::mul_add(L::splat(c4), L::splat(c5), root);
    let low = L::mul_add(c01, c23, root2);
    let high = L::mul_add(c45, L::splat(c6), root2);
    let curve = L::mul_add(low, high, root4);
    let line = L::mul_add(L::splat(0.5), linear, L::splat(12.92 * 255.0));
    L::select_ge(linear, L::splat(0.003_130_8), curve, line)
}

/// `2 * WIDTH` samples. The code is `floor(y)`; where `y - guard` and
/// `y + guard` have different floors, the reference decides.
#[cfg(any(target_arch = "aarch64", target_arch = "x86_64"))]
#[inline(always)]
fn linear_to_srgb8_x2<L: LanesF32>(linear: &[f32], out: &mut [u8]) {
    let first = srgb8_scaled::<L>(L::load(linear));
    let second = srgb8_scaled::<L>(L::load(&linear[L::WIDTH..]));
    let guard = L::splat(SRGB8_GUARD);
    let max = L::splat(255.0);
    let mut low = [0_u8; 16];
    let low = &mut low[..2 * L::WIDTH];
    L::floor_clamp_u8_x2(low, L::sub(first, guard), L::sub(second, guard), max);
    L::floor_clamp_u8_x2(out, L::add(first, guard), L::add(second, guard), max);
    if *low != *out {
        refine_srgb8(linear, low, out);
    }
}

/// See `Kernels::linear_rgba_to_srgb8_opaque`. The caller has validated the
/// lengths and finiteness.
#[cfg(any(target_arch = "aarch64", target_arch = "x86_64"))]
#[inline(always)]
pub(crate) fn linear_rgba_to_srgb8_opaque<L: LanesF32>(linear: &[f32], out: &mut [u8]) {
    let step = 2 * L::WIDTH;
    let mut sources = linear.chunks_exact(step);
    let mut targets = out.chunks_exact_mut(step);
    for (linear, out) in sources.by_ref().zip(targets.by_ref()) {
        linear_to_srgb8_x2::<L>(linear, out);
        for pixel in out.as_chunks_mut::<4>().0 {
            pixel[3] = u8::MAX;
        }
    }
    let (linear, out) = (sources.remainder(), targets.into_remainder());
    if !linear.is_empty() {
        let (mut padded, mut codes) = ([0.0_f32; 16], [0_u8; 16]);
        padded[..linear.len()].copy_from_slice(linear);
        linear_to_srgb8_x2::<L>(&padded[..step], &mut codes[..step]);
        out.copy_from_slice(&codes[..out.len()]);
        for pixel in out.as_chunks_mut::<4>().0 {
            pixel[3] = u8::MAX;
        }
    }
}

/// The reference body of [`linear_rgba_to_srgb8_opaque`].
pub(crate) fn linear_rgba_to_srgb8_opaque_scalar(linear: &[f32], out: &mut [u8]) {
    for (linear, out) in linear
        .as_chunks::<4>()
        .0
        .iter()
        .zip(out.as_chunks_mut::<4>().0)
    {
        for (out, &linear) in out.iter_mut().zip(&linear[..3]) {
            #[allow(clippy::cast_possible_truncation)]
            {
                *out = exact_linear_to_srgb(linear, 255) as u8;
            }
        }
        out[3] = u8::MAX;
    }
}

// ---------------------------------------------------------------------------
// High-precision `LanesF64` HDR transfer kernels (PQ ST 2084, HLG BT.2100,
// and positive-base power for HLG OOTF; issue #511).
// ---------------------------------------------------------------------------

/// `3.0 * 2^51` (`0x4338_0000_0000_0000`): adding this to `x in [-1022, 1023]`
/// rounds `x` to the nearest-even integer `k` in the low bits while keeping
/// `k` recoverable as `t - EXP2_MAGIC` and `2^k` via `LanesF64::exp2_scale`.
const EXP2_MAGIC: f64 = 6_755_399_441_055_744.0;

/// Degree-15 Chebyshev polynomial coefficients for `log2(m) / (m - 1)` on
/// `m in [2/3, 4/3)` (`|u| = |m - 1| <= 1/3`). Evaluates `log2(m) = u * P_15(u)`
/// with zero floating-point divisions and `< 5e-14` absolute error across
/// `[2^-150, 2^15]`.
const LOG2_C0: f64 = 1.442_695_040_888_873;
const LOG2_C1: f64 = -7.213_475_204_443_849e-1;
const LOG2_C2: f64 = 4.808_983_470_677_102e-1;
const LOG2_C3: f64 = -3.606_737_603_196_718_5e-1;
const LOG2_C4: f64 = 2.885_389_884_660_602e-1;
const LOG2_C5: f64 = -2.404_491_550_709_567_7e-1;
const LOG2_C6: f64 = 2.061_006_995_940_699_6e-1;
const LOG2_C7: f64 = -1.803_382_032_344_500_5e-1;
const LOG2_C8: f64 = 1.602_503_020_269_381_3e-1;
const LOG2_C9: f64 = -1.442_231_600_561_703e-1;
const LOG2_C10: f64 = 1.320_780_370_053_071_8e-1;
const LOG2_C11: f64 = -1.210_973_694_389_210_2e-1;
const LOG2_C12: f64 = 1.015_065_893_598_432_5e-1;
const LOG2_C13: f64 = -9.409_698_239_856_823e-2;
const LOG2_C14: f64 = 1.447_398_332_546_754_3e-1;
const LOG2_C15: f64 = -1.360_823_485_348_987_6e-1;

/// Degree-11 polynomial coefficients `ln(2)^k / k!` for `2^r` on `r in [-0.5, 0.5]`.
/// Max relative error across `[-1021, 1021]` is `< 1e-14`.
const EXP2_C0: f64 = 1.0;
const EXP2_C1: f64 = std::f64::consts::LN_2;
const EXP2_C2: f64 = 2.402_265_069_591_007e-1;
const EXP2_C3: f64 = 5.550_410_866_482_158e-2;
const EXP2_C4: f64 = 9.618_129_107_628_477e-3;
const EXP2_C5: f64 = 1.333_355_814_642_844e-3;
const EXP2_C6: f64 = 1.540_353_039_338_161e-4;
const EXP2_C7: f64 = 1.525_273_380_405_984e-5;
const EXP2_C8: f64 = 1.321_548_679_014_431e-6;
const EXP2_C9: f64 = 1.017_808_600_923_97e-7;
const EXP2_C10: f64 = 7.054_911_620_801_121e-9;
const EXP2_C11: f64 = 4.445_538_271_870_81e-10;

/// Degree-7 Chebyshev polynomial for `2^x` on `x in [-0.26, 0.0]` (`< 2e-15`
/// relative error). Used for `e^(1/m2)` in `pq_eotf_unit`: for `e < 7e-7`,
/// `e^(1/m2) < PQ_C1` so PQ EOTF is identically `0.0`, keeping the entire
/// non-zero exponent inside `[-0.26, 0.0]` without integer exponent scaling.
const EXP2_SMALL_C0: f64 = 9.999_999_999_999_992e-1;
const EXP2_SMALL_C1: f64 = 6.931_471_805_595_221e-1;
const EXP2_SMALL_C2: f64 = 2.402_265_069_247_534_8e-1;
const EXP2_SMALL_C3: f64 = 5.550_410_762_750_567e-2;
const EXP2_SMALL_C4: f64 = 9.618_113_767_430_34e-3;
const EXP2_SMALL_C5: f64 = 1.333_232_088_577_095e-3;
const EXP2_SMALL_C6: f64 = 1.534_782_254_584_013e-4;
const EXP2_SMALL_C7: f64 = 1.393_022_231_502_104_6e-5;

/// Lower clamp on PQ encoded `e` before `log2`: `7.0e-7^(1/m2) = 0.83548 < PQ_C1`,
/// so every `e <= 7.0e-7` produces `p - PQ_C1 <= 0` and exact `0.0` while
/// keeping `PQ_INV_M2 * log2(safe_e)` inside `[-0.26, 0.0]`.
const PQ_EOTF_MIN_E: f64 = 7.0e-7;

/// Degree-8 Chebyshev polynomial for `log2(r) / (r - 1)` on `r in [PQ_C1, 1.0]`
/// (`< 4e-14` absolute error, exact `0.0` at `r = 1.0`). Eliminates `frexp_log2`
/// on the second log in `pq_oetf_unit`.
const LOG2_PQ_RATIO_C0: f64 = 1.442_695_040_889_159_5;
const LOG2_PQ_RATIO_C1: f64 = -7.213_475_202_516_182e-1;
const LOG2_PQ_RATIO_C2: f64 = 4.808_983_780_762_952e-1;
const LOG2_PQ_RATIO_C3: f64 = -3.606_718_342_793_858e-1;
const LOG2_PQ_RATIO_C4: f64 = 2.885_984_319_626_342e-1;
const LOG2_PQ_RATIO_C5: f64 = -2.394_271_404_399_441e-1;
const LOG2_PQ_RATIO_C6: f64 = 2.162_905_612_164_089_4e-1;
const LOG2_PQ_RATIO_C7: f64 = -1.226_186_825_203_947e-1;
const LOG2_PQ_RATIO_C8: f64 = 3.253_911_550_120_291e-1;

/// Degree-14 Chebyshev polynomial for `(exp((x - HLG_C) / HLG_A) + HLG_B) / 12`
/// on `x in [0.5, 1.0]` in `t = x - 0.75` (`< 2.4e-14` relative error).
const HLG_INV_HI_C0: f64 = 2.649_625_604_210_074_7e-1;
const HLG_INV_HI_C1: f64 = 1.348_970_607_685_739_5;
const HLG_INV_HI_C2: f64 = 3.771_597_922_700_568_3;
const HLG_INV_HI_C3: f64 = 7.030_027_592_574_394_5;
const HLG_INV_HI_C4: f64 = 9.827_655_737_621_303;
const HLG_INV_HI_C5: f64 = 1.099_088_913_827_190_5e1;
const HLG_INV_HI_C6: f64 = 1.024_317_217_841_405e1;
const HLG_INV_HI_C7: f64 = 8.182_561_667_198_51;
const HLG_INV_HI_C8: f64 = 5.719_423_272_111_452;
const HLG_INV_HI_C9: f64 = 3.553_583_211_575_945;
const HLG_INV_HI_C10: f64 = 1.987_085_573_126_872_4;
const HLG_INV_HI_C11: f64 = 1.009_459_392_229_716;
const HLG_INV_HI_C12: f64 = 4.705_416_679_382_324e-1;
const HLG_INV_HI_C13: f64 = 2.096_021_016_438_802e-1;
const HLG_INV_HI_C14: f64 = 8.304_341_634_114_583e-2;

/// Exact `f32` bit pattern for `0.5_f32` (HLG inverse-OETF quadratic threshold).
const HALF_F32_BITS: u32 = 0.5_f32.to_bits();

// Exact SMPTE ST 2084 (PQ) constants.
const PQ_M1: f64 = 2610.0 / 16384.0;
const PQ_M2: f64 = (2523.0 / 4096.0) * 128.0;
const PQ_C1: f64 = 3424.0 / 4096.0;
const PQ_C2: f64 = (2413.0 / 4096.0) * 32.0;
const PQ_C3: f64 = (2392.0 / 4096.0) * 32.0;
const PQ_INV_M1: f64 = 1.0 / PQ_M1;
const PQ_INV_M2: f64 = 1.0 / PQ_M2;

// Exact ITU-R BT.2100 / ARIB STD-B67 (HLG) constants.
const HLG_A: f64 = 0.178_832_77;
const HLG_B: f64 = 1.0 - 4.0 * HLG_A;
const HLG_C: f64 = 0.559_910_729_529_562;
const HLG_A_LN2: f64 = HLG_A * std::f64::consts::LN_2;

/// Division-free vectorized `log2(x)` for positive normal `f64` lanes
/// (`< 5e-14` absolute error).
#[inline(always)]
fn fast_log2<L: LanesF64>(x: L::V) -> L::V {
    let (exp, mant) = L::frexp_log2(x);
    let u = L::sub(mant, L::splat(1.0));
    let u2 = L::mul(u, u);
    let u4 = L::mul(u2, u2);
    let u8 = L::mul(u4, u4);
    let p01 = L::mul_add(L::splat(LOG2_C0), L::splat(LOG2_C1), u);
    let p23 = L::mul_add(L::splat(LOG2_C2), L::splat(LOG2_C3), u);
    let p45 = L::mul_add(L::splat(LOG2_C4), L::splat(LOG2_C5), u);
    let p67 = L::mul_add(L::splat(LOG2_C6), L::splat(LOG2_C7), u);
    let p89 = L::mul_add(L::splat(LOG2_C8), L::splat(LOG2_C9), u);
    let p1011 = L::mul_add(L::splat(LOG2_C10), L::splat(LOG2_C11), u);
    let p1213 = L::mul_add(L::splat(LOG2_C12), L::splat(LOG2_C13), u);
    let p1415 = L::mul_add(L::splat(LOG2_C14), L::splat(LOG2_C15), u);
    let p03 = L::mul_add(p01, p23, u2);
    let p47 = L::mul_add(p45, p67, u2);
    let p811 = L::mul_add(p89, p1011, u2);
    let p1215 = L::mul_add(p1213, p1415, u2);
    let p07 = L::mul_add(p03, p47, u4);
    let p815 = L::mul_add(p811, p1215, u4);
    let poly = L::mul_add(p07, p815, u8);
    L::mul_add(exp, u, poly)
}

/// Scalar counterpart of [`fast_log2`] using `L::scalar_mul_add` so tails
/// match the vector arithmetic of `L` bit for bit.
#[inline(always)]
fn fast_log2_scalar<L: LanesF64>(x: f64) -> f64 {
    let (exp, mant) = Scalar::frexp_log2(x);
    let u = mant - 1.0;
    let u2 = u * u;
    let u4 = u2 * u2;
    let u8 = u4 * u4;
    let p01 = L::scalar_mul_add(LOG2_C0, LOG2_C1, u);
    let p23 = L::scalar_mul_add(LOG2_C2, LOG2_C3, u);
    let p45 = L::scalar_mul_add(LOG2_C4, LOG2_C5, u);
    let p67 = L::scalar_mul_add(LOG2_C6, LOG2_C7, u);
    let p89 = L::scalar_mul_add(LOG2_C8, LOG2_C9, u);
    let p1011 = L::scalar_mul_add(LOG2_C10, LOG2_C11, u);
    let p1213 = L::scalar_mul_add(LOG2_C12, LOG2_C13, u);
    let p1415 = L::scalar_mul_add(LOG2_C14, LOG2_C15, u);
    let p03 = L::scalar_mul_add(p01, p23, u2);
    let p47 = L::scalar_mul_add(p45, p67, u2);
    let p811 = L::scalar_mul_add(p89, p1011, u2);
    let p1215 = L::scalar_mul_add(p1213, p1415, u2);
    let p07 = L::scalar_mul_add(p03, p47, u4);
    let p815 = L::scalar_mul_add(p811, p1215, u4);
    let poly = L::scalar_mul_add(p07, p815, u8);
    L::scalar_mul_add(exp, u, poly)
}

/// Vectorized `2^x` on `[-0.26, 0.0]` (`< 2e-15` relative error).
#[inline(always)]
fn exp2_small<L: LanesF64>(x: L::V) -> L::V {
    let x2 = L::mul(x, x);
    let x4 = L::mul(x2, x2);
    let p01 = L::mul_add(L::splat(EXP2_SMALL_C0), L::splat(EXP2_SMALL_C1), x);
    let p23 = L::mul_add(L::splat(EXP2_SMALL_C2), L::splat(EXP2_SMALL_C3), x);
    let p45 = L::mul_add(L::splat(EXP2_SMALL_C4), L::splat(EXP2_SMALL_C5), x);
    let p67 = L::mul_add(L::splat(EXP2_SMALL_C6), L::splat(EXP2_SMALL_C7), x);
    let p03 = L::mul_add(p01, p23, x2);
    let p47 = L::mul_add(p45, p67, x2);
    L::mul_add(p03, p47, x4)
}

/// Scalar counterpart of [`exp2_small`] using `L::scalar_mul_add`.
#[inline(always)]
fn exp2_small_scalar<L: LanesF64>(x: f64) -> f64 {
    let x2 = x * x;
    let x4 = x2 * x2;
    let p01 = L::scalar_mul_add(EXP2_SMALL_C0, EXP2_SMALL_C1, x);
    let p23 = L::scalar_mul_add(EXP2_SMALL_C2, EXP2_SMALL_C3, x);
    let p45 = L::scalar_mul_add(EXP2_SMALL_C4, EXP2_SMALL_C5, x);
    let p67 = L::scalar_mul_add(EXP2_SMALL_C6, EXP2_SMALL_C7, x);
    let p03 = L::scalar_mul_add(p01, p23, x2);
    let p47 = L::scalar_mul_add(p45, p67, x2);
    L::scalar_mul_add(p03, p47, x4)
}

/// Vectorized `log2(r)` on `[PQ_C1, 1.0]` (`< 4e-14` absolute error).
#[inline(always)]
fn log2_pq_ratio<L: LanesF64>(r: L::V) -> L::V {
    let t = L::sub(r, L::splat(1.0));
    let t2 = L::mul(t, t);
    let t4 = L::mul(t2, t2);
    let t8 = L::mul(t4, t4);
    let p01 = L::mul_add(L::splat(LOG2_PQ_RATIO_C0), L::splat(LOG2_PQ_RATIO_C1), t);
    let p23 = L::mul_add(L::splat(LOG2_PQ_RATIO_C2), L::splat(LOG2_PQ_RATIO_C3), t);
    let p45 = L::mul_add(L::splat(LOG2_PQ_RATIO_C4), L::splat(LOG2_PQ_RATIO_C5), t);
    let p67 = L::mul_add(L::splat(LOG2_PQ_RATIO_C6), L::splat(LOG2_PQ_RATIO_C7), t);
    let p03 = L::mul_add(p01, p23, t2);
    let p47 = L::mul_add(p45, p67, t2);
    let p07 = L::mul_add(p03, p47, t4);
    let poly = L::mul_add(p07, L::splat(LOG2_PQ_RATIO_C8), t8);
    L::mul(t, poly)
}

/// Scalar counterpart of [`log2_pq_ratio`] using `L::scalar_mul_add`.
#[inline(always)]
fn log2_pq_ratio_scalar<L: LanesF64>(r: f64) -> f64 {
    let t = r - 1.0;
    let t2 = t * t;
    let t4 = t2 * t2;
    let t8 = t4 * t4;
    let p01 = L::scalar_mul_add(LOG2_PQ_RATIO_C0, LOG2_PQ_RATIO_C1, t);
    let p23 = L::scalar_mul_add(LOG2_PQ_RATIO_C2, LOG2_PQ_RATIO_C3, t);
    let p45 = L::scalar_mul_add(LOG2_PQ_RATIO_C4, LOG2_PQ_RATIO_C5, t);
    let p67 = L::scalar_mul_add(LOG2_PQ_RATIO_C6, LOG2_PQ_RATIO_C7, t);
    let p03 = L::scalar_mul_add(p01, p23, t2);
    let p47 = L::scalar_mul_add(p45, p67, t2);
    let p07 = L::scalar_mul_add(p03, p47, t4);
    let poly = L::scalar_mul_add(p07, LOG2_PQ_RATIO_C8, t8);
    t * poly
}

/// Vectorized `2^x` for `x` clamped to `[-1022.0, 1023.0]` (`< 1e-14` relative error).
#[inline(always)]
fn fast_exp2<L: LanesF64>(x: L::V) -> L::V {
    let xc = L::min(L::max(x, L::splat(-1022.0)), L::splat(1023.0));
    let magic = L::splat(EXP2_MAGIC);
    let t = L::add(xc, magic);
    let k = L::sub(t, magic);
    let r = L::sub(xc, k);
    let scale = L::exp2_scale(t);
    let r2 = L::mul(r, r);
    let r4 = L::mul(r2, r2);
    let r8 = L::mul(r4, r4);
    let p01 = L::mul_add(L::splat(EXP2_C0), L::splat(EXP2_C1), r);
    let p23 = L::mul_add(L::splat(EXP2_C2), L::splat(EXP2_C3), r);
    let p45 = L::mul_add(L::splat(EXP2_C4), L::splat(EXP2_C5), r);
    let p67 = L::mul_add(L::splat(EXP2_C6), L::splat(EXP2_C7), r);
    let p89 = L::mul_add(L::splat(EXP2_C8), L::splat(EXP2_C9), r);
    let p1011 = L::mul_add(L::splat(EXP2_C10), L::splat(EXP2_C11), r);
    let p03 = L::mul_add(p01, p23, r2);
    let p47 = L::mul_add(p45, p67, r2);
    let p811 = L::mul_add(p89, p1011, r2);
    let p07 = L::mul_add(p03, p47, r4);
    let poly = L::mul_add(p07, p811, r8);
    L::mul(poly, scale)
}

/// Scalar counterpart of [`fast_exp2`] using `L::scalar_mul_add`.
#[inline(always)]
fn fast_exp2_scalar<L: LanesF64>(x: f64) -> f64 {
    let xc = x.clamp(-1022.0, 1023.0);
    let t = xc + EXP2_MAGIC;
    let k = t - EXP2_MAGIC;
    let r = xc - k;
    let scale = Scalar::exp2_scale(t);
    let r2 = r * r;
    let r4 = r2 * r2;
    let r8 = r4 * r4;
    let p01 = L::scalar_mul_add(EXP2_C0, EXP2_C1, r);
    let p23 = L::scalar_mul_add(EXP2_C2, EXP2_C3, r);
    let p45 = L::scalar_mul_add(EXP2_C4, EXP2_C5, r);
    let p67 = L::scalar_mul_add(EXP2_C6, EXP2_C7, r);
    let p89 = L::scalar_mul_add(EXP2_C8, EXP2_C9, r);
    let p1011 = L::scalar_mul_add(EXP2_C10, EXP2_C11, r);
    let p03 = L::scalar_mul_add(p01, p23, r2);
    let p47 = L::scalar_mul_add(p45, p67, r2);
    let p811 = L::scalar_mul_add(p89, p1011, r2);
    let p07 = L::scalar_mul_add(p03, p47, r4);
    let poly = L::scalar_mul_add(p07, p811, r8);
    poly * scale
}

#[inline(always)]
fn pq_eotf_unit_vec<L: LanesF64>(x: L::V) -> L::V {
    let clamped = L::clamp01(x);
    let safe_e = L::max(clamped, L::splat(PQ_EOTF_MIN_E));
    let p = exp2_small::<L>(L::mul(L::splat(PQ_INV_M2), fast_log2::<L>(safe_e)));
    let zero = L::splat(0.0);
    let min_pos = L::splat(f64::MIN_POSITIVE);
    let num = L::max(L::sub(p, L::splat(PQ_C1)), zero);
    let den = L::max(L::mul_add(L::splat(PQ_C2), L::splat(-PQ_C3), p), min_pos);
    let ratio = L::div(num, den);
    let safe_ratio = L::max(ratio, min_pos);
    let log_y = L::mul(L::splat(PQ_INV_M1), fast_log2::<L>(safe_ratio));
    let y = fast_exp2::<L>(log_y);
    let y = L::select_le(log_y, L::splat(-1022.0), zero, y);
    L::select_le(num, zero, zero, y)
}

#[inline(always)]
fn pq_eotf_unit_scalar<L: LanesF64>(x: f64) -> f64 {
    let clamped = Scalar::clamp01(x);
    if clamped <= PQ_EOTF_MIN_E {
        return 0.0;
    }
    let p = exp2_small_scalar::<L>(PQ_INV_M2 * fast_log2_scalar::<L>(clamped));
    let num = (p - PQ_C1).max(0.0);
    if num <= 0.0 {
        return 0.0;
    }
    let den = L::scalar_mul_add(PQ_C2, -PQ_C3, p).max(f64::MIN_POSITIVE);
    let ratio = num / den;
    let log_y = PQ_INV_M1 * fast_log2_scalar::<L>(ratio.max(f64::MIN_POSITIVE));
    if log_y <= -1022.0 {
        0.0
    } else {
        fast_exp2_scalar::<L>(log_y)
    }
}

#[inline(always)]
fn pq_oetf_unit_vec<L: LanesF64>(x: L::V) -> L::V {
    let clamped = L::clamp01(x);
    let min_pos = L::splat(f64::MIN_POSITIVE);
    let safe_y = L::max(clamped, min_pos);
    let ym1 = fast_exp2::<L>(L::mul(L::splat(PQ_M1), fast_log2::<L>(safe_y)));
    let num = L::mul_add(L::splat(PQ_C1), L::splat(PQ_C2), ym1);
    let den = L::mul_add(L::splat(1.0), L::splat(PQ_C3), ym1);
    let ratio = L::div(num, den);
    let encoded = fast_exp2::<L>(L::mul(L::splat(PQ_M2), log2_pq_ratio::<L>(ratio)));
    let zero = L::splat(0.0);
    L::select_le(clamped, zero, zero, encoded)
}

#[inline(always)]
fn pq_oetf_unit_scalar<L: LanesF64>(x: f64) -> f64 {
    let clamped = Scalar::clamp01(x);
    if clamped == 0.0 {
        return 0.0;
    }
    let safe_y = clamped.max(f64::MIN_POSITIVE);
    let ym1 = fast_exp2_scalar::<L>(PQ_M1 * fast_log2_scalar::<L>(safe_y));
    let num = L::scalar_mul_add(PQ_C1, PQ_C2, ym1);
    let den = L::scalar_mul_add(1.0, PQ_C3, ym1);
    let ratio = num / den;
    fast_exp2_scalar::<L>(PQ_M2 * log2_pq_ratio_scalar::<L>(ratio))
}

#[inline(always)]
fn hlg_inverse_oetf_vec<L: LanesF64>(x: L::V) -> L::V {
    let clamped = L::clamp01(x);
    let lo = L::mul(L::mul(clamped, clamped), L::splat(1.0 / 3.0));
    let t = L::sub(clamped, L::splat(0.75));
    let t2 = L::mul(t, t);
    let t4 = L::mul(t2, t2);
    let t8 = L::mul(t4, t4);
    let p01 = L::mul_add(L::splat(HLG_INV_HI_C0), L::splat(HLG_INV_HI_C1), t);
    let p23 = L::mul_add(L::splat(HLG_INV_HI_C2), L::splat(HLG_INV_HI_C3), t);
    let p45 = L::mul_add(L::splat(HLG_INV_HI_C4), L::splat(HLG_INV_HI_C5), t);
    let p67 = L::mul_add(L::splat(HLG_INV_HI_C6), L::splat(HLG_INV_HI_C7), t);
    let p89 = L::mul_add(L::splat(HLG_INV_HI_C8), L::splat(HLG_INV_HI_C9), t);
    let p1011 = L::mul_add(L::splat(HLG_INV_HI_C10), L::splat(HLG_INV_HI_C11), t);
    let p1213 = L::mul_add(L::splat(HLG_INV_HI_C12), L::splat(HLG_INV_HI_C13), t);
    let p03 = L::mul_add(p01, p23, t2);
    let p47 = L::mul_add(p45, p67, t2);
    let p811 = L::mul_add(p89, p1011, t2);
    let p1214 = L::mul_add(p1213, L::splat(HLG_INV_HI_C14), t2);
    let p07 = L::mul_add(p03, p47, t4);
    let p814 = L::mul_add(p811, p1214, t4);
    let hi = L::mul_add(p07, p814, t8);
    L::select_le(clamped, L::splat(0.5), lo, hi)
}

#[inline(always)]
fn hlg_inverse_oetf_scalar<L: LanesF64>(x: f64) -> f64 {
    let clamped = Scalar::clamp01(x);
    if clamped <= 0.5 {
        (clamped * clamped) * (1.0 / 3.0)
    } else {
        let t = clamped - 0.75;
        let t2 = t * t;
        let t4 = t2 * t2;
        let t8 = t4 * t4;
        let p01 = L::scalar_mul_add(HLG_INV_HI_C0, HLG_INV_HI_C1, t);
        let p23 = L::scalar_mul_add(HLG_INV_HI_C2, HLG_INV_HI_C3, t);
        let p45 = L::scalar_mul_add(HLG_INV_HI_C4, HLG_INV_HI_C5, t);
        let p67 = L::scalar_mul_add(HLG_INV_HI_C6, HLG_INV_HI_C7, t);
        let p89 = L::scalar_mul_add(HLG_INV_HI_C8, HLG_INV_HI_C9, t);
        let p1011 = L::scalar_mul_add(HLG_INV_HI_C10, HLG_INV_HI_C11, t);
        let p1213 = L::scalar_mul_add(HLG_INV_HI_C12, HLG_INV_HI_C13, t);
        let p03 = L::scalar_mul_add(p01, p23, t2);
        let p47 = L::scalar_mul_add(p45, p67, t2);
        let p811 = L::scalar_mul_add(p89, p1011, t2);
        let p1214 = L::scalar_mul_add(p1213, HLG_INV_HI_C14, t2);
        let p07 = L::scalar_mul_add(p03, p47, t4);
        let p814 = L::scalar_mul_add(p811, p1214, t4);
        L::scalar_mul_add(p07, p814, t8)
    }
}

#[inline(always)]
fn hlg_oetf_vec<L: LanesF64>(x: L::V) -> L::V {
    let clamped = L::clamp01(x);
    let lo = L::sqrt(L::mul(L::splat(3.0), clamped));
    let arg = L::max(
        L::mul_add(L::splat(-HLG_B), L::splat(12.0), clamped),
        L::splat(f64::MIN_POSITIVE),
    );
    let hi = L::clamp01(L::mul_add(
        L::splat(HLG_C),
        L::splat(HLG_A_LN2),
        fast_log2::<L>(arg),
    ));
    L::select_le(clamped, L::splat(1.0 / 12.0), lo, hi)
}

#[inline(always)]
fn hlg_oetf_scalar<L: LanesF64>(x: f64) -> f64 {
    let clamped = Scalar::clamp01(x);
    if clamped <= 1.0 / 12.0 {
        (3.0 * clamped).sqrt()
    } else {
        let arg = L::scalar_mul_add(-HLG_B, 12.0, clamped).max(f64::MIN_POSITIVE);
        Scalar::clamp01(L::scalar_mul_add(
            HLG_C,
            HLG_A_LN2,
            fast_log2_scalar::<L>(arg),
        ))
    }
}

/// See `Kernels::pq_eotf_unit`.
#[inline(always)]
pub(crate) fn pq_eotf_unit<L: LanesF64>(src: &[f32], dst: &mut [f64]) {
    let width = L::WIDTH;
    let quad = width * 4;
    let full4 = src.len() / quad * quad;
    let (src_quad, src_rem) = src.split_at(full4);
    let (dst_quad, dst_rem) = dst.split_at_mut(full4);
    for (s, d) in src_quad
        .chunks_exact(quad)
        .zip(dst_quad.chunks_exact_mut(quad))
    {
        let y0 = pq_eotf_unit_vec::<L>(L::load_f32(&s[0..width]));
        let y1 = pq_eotf_unit_vec::<L>(L::load_f32(&s[width..width * 2]));
        let y2 = pq_eotf_unit_vec::<L>(L::load_f32(&s[width * 2..width * 3]));
        let y3 = pq_eotf_unit_vec::<L>(L::load_f32(&s[width * 3..quad]));
        L::store_f64(&mut d[0..width], y0);
        L::store_f64(&mut d[width..width * 2], y1);
        L::store_f64(&mut d[width * 2..width * 3], y2);
        L::store_f64(&mut d[width * 3..quad], y3);
    }
    let full = src_rem.len() / width * width;
    let (src_body, src_tail) = src_rem.split_at(full);
    let (dst_body, dst_tail) = dst_rem.split_at_mut(full);
    for (s, d) in src_body
        .chunks_exact(width)
        .zip(dst_body.chunks_exact_mut(width))
    {
        L::store_f64(d, pq_eotf_unit_vec::<L>(L::load_f32(s)));
    }
    for (out, &sample) in dst_tail.iter_mut().zip(src_tail) {
        *out = pq_eotf_unit_scalar::<L>(f64::from(sample));
    }
}

/// See `Kernels::pq_eotf_unit_f64`.
#[inline(always)]
pub(crate) fn pq_eotf_unit_f64<L: LanesF64>(src: &[f64], dst: &mut [f64]) {
    let width = L::WIDTH;
    let quad = width * 4;
    let full4 = src.len() / quad * quad;
    let (src_quad, src_rem) = src.split_at(full4);
    let (dst_quad, dst_rem) = dst.split_at_mut(full4);
    for (s, d) in src_quad
        .chunks_exact(quad)
        .zip(dst_quad.chunks_exact_mut(quad))
    {
        let y0 = pq_eotf_unit_vec::<L>(L::load_f64(&s[0..width]));
        let y1 = pq_eotf_unit_vec::<L>(L::load_f64(&s[width..width * 2]));
        let y2 = pq_eotf_unit_vec::<L>(L::load_f64(&s[width * 2..width * 3]));
        let y3 = pq_eotf_unit_vec::<L>(L::load_f64(&s[width * 3..quad]));
        L::store_f64(&mut d[0..width], y0);
        L::store_f64(&mut d[width..width * 2], y1);
        L::store_f64(&mut d[width * 2..width * 3], y2);
        L::store_f64(&mut d[width * 3..quad], y3);
    }
    let full = src_rem.len() / width * width;
    let (src_body, src_tail) = src_rem.split_at(full);
    let (dst_body, dst_tail) = dst_rem.split_at_mut(full);
    for (s, d) in src_body
        .chunks_exact(width)
        .zip(dst_body.chunks_exact_mut(width))
    {
        L::store_f64(d, pq_eotf_unit_vec::<L>(L::load_f64(s)));
    }
    for (out, &sample) in dst_tail.iter_mut().zip(src_tail) {
        *out = pq_eotf_unit_scalar::<L>(sample);
    }
}

/// See `Kernels::pq_oetf_unit_f64`.
#[inline(always)]
pub(crate) fn pq_oetf_unit_f64<L: LanesF64>(src: &[f64], dst: &mut [f64]) {
    let width = L::WIDTH;
    let quad = width * 4;
    let full4 = src.len() / quad * quad;
    let (src_quad, src_rem) = src.split_at(full4);
    let (dst_quad, dst_rem) = dst.split_at_mut(full4);
    for (s, d) in src_quad
        .chunks_exact(quad)
        .zip(dst_quad.chunks_exact_mut(quad))
    {
        let y0 = pq_oetf_unit_vec::<L>(L::load_f64(&s[0..width]));
        let y1 = pq_oetf_unit_vec::<L>(L::load_f64(&s[width..width * 2]));
        let y2 = pq_oetf_unit_vec::<L>(L::load_f64(&s[width * 2..width * 3]));
        let y3 = pq_oetf_unit_vec::<L>(L::load_f64(&s[width * 3..quad]));
        L::store_f64(&mut d[0..width], y0);
        L::store_f64(&mut d[width..width * 2], y1);
        L::store_f64(&mut d[width * 2..width * 3], y2);
        L::store_f64(&mut d[width * 3..quad], y3);
    }
    let full = src_rem.len() / width * width;
    let (src_body, src_tail) = src_rem.split_at(full);
    let (dst_body, dst_tail) = dst_rem.split_at_mut(full);
    for (s, d) in src_body
        .chunks_exact(width)
        .zip(dst_body.chunks_exact_mut(width))
    {
        L::store_f64(d, pq_oetf_unit_vec::<L>(L::load_f64(s)));
    }
    for (out, &sample) in dst_tail.iter_mut().zip(src_tail) {
        *out = pq_oetf_unit_scalar::<L>(sample);
    }
}

/// See `Kernels::hlg_inverse_oetf`.
#[inline(always)]
pub(crate) fn hlg_inverse_oetf<L: LanesF64>(src: &[f32], dst: &mut [f64]) {
    let width = L::WIDTH;
    let quad = width * 4;
    let full = src.len() / width * width;
    let (src_body, src_tail) = src.split_at(full);
    let (dst_body, dst_tail) = dst.split_at_mut(full);
    if max_abs_bits(src_body) <= HALF_F32_BITS {
        let third = L::splat(1.0 / 3.0);
        let full4 = src_body.len() / quad * quad;
        let (sq, sr) = src_body.split_at(full4);
        let (dq, dr) = dst_body.split_at_mut(full4);
        for (s, d) in sq.chunks_exact(quad).zip(dq.chunks_exact_mut(quad)) {
            let x0 = L::clamp01(L::load_f32(&s[0..width]));
            let x1 = L::clamp01(L::load_f32(&s[width..width * 2]));
            let x2 = L::clamp01(L::load_f32(&s[width * 2..width * 3]));
            let x3 = L::clamp01(L::load_f32(&s[width * 3..quad]));
            L::store_f64(&mut d[0..width], L::mul(L::mul(x0, x0), third));
            L::store_f64(&mut d[width..width * 2], L::mul(L::mul(x1, x1), third));
            L::store_f64(&mut d[width * 2..width * 3], L::mul(L::mul(x2, x2), third));
            L::store_f64(&mut d[width * 3..quad], L::mul(L::mul(x3, x3), third));
        }
        for (s, d) in sr.chunks_exact(width).zip(dr.chunks_exact_mut(width)) {
            let x = L::clamp01(L::load_f32(s));
            L::store_f64(d, L::mul(L::mul(x, x), third));
        }
    } else {
        let full4 = src_body.len() / quad * quad;
        let (sq, sr) = src_body.split_at(full4);
        let (dq, dr) = dst_body.split_at_mut(full4);
        for (s, d) in sq.chunks_exact(quad).zip(dq.chunks_exact_mut(quad)) {
            let y0 = hlg_inverse_oetf_vec::<L>(L::load_f32(&s[0..width]));
            let y1 = hlg_inverse_oetf_vec::<L>(L::load_f32(&s[width..width * 2]));
            let y2 = hlg_inverse_oetf_vec::<L>(L::load_f32(&s[width * 2..width * 3]));
            let y3 = hlg_inverse_oetf_vec::<L>(L::load_f32(&s[width * 3..quad]));
            L::store_f64(&mut d[0..width], y0);
            L::store_f64(&mut d[width..width * 2], y1);
            L::store_f64(&mut d[width * 2..width * 3], y2);
            L::store_f64(&mut d[width * 3..quad], y3);
        }
        for (s, d) in sr.chunks_exact(width).zip(dr.chunks_exact_mut(width)) {
            L::store_f64(d, hlg_inverse_oetf_vec::<L>(L::load_f32(s)));
        }
    }
    for (out, &sample) in dst_tail.iter_mut().zip(src_tail) {
        *out = hlg_inverse_oetf_scalar::<L>(f64::from(sample));
    }
}

/// See `Kernels::pow_positive_f64`.
#[inline(always)]
pub(crate) fn pow_positive_f64<L: LanesF64>(base: &[f64], exp: f64, dst: &mut [f64]) {
    let width = L::WIDTH;
    let quad = width * 4;
    let exp_v = L::splat(exp);
    let min_pos = L::splat(f64::MIN_POSITIVE);
    let zero = L::splat(0.0);
    let underflow = L::splat(-1022.0);
    let eval = |b: L::V| {
        let safe_b = L::max(b, min_pos);
        let t = L::mul(exp_v, fast_log2::<L>(safe_b));
        let val = fast_exp2::<L>(t);
        let val = L::select_le(t, underflow, zero, val);
        L::select_le(b, zero, zero, val)
    };
    let full4 = base.len() / quad * quad;
    let (src_quad, src_rem) = base.split_at(full4);
    let (dst_quad, dst_rem) = dst.split_at_mut(full4);
    for (s, d) in src_quad
        .chunks_exact(quad)
        .zip(dst_quad.chunks_exact_mut(quad))
    {
        let y0 = eval(L::load_f64(&s[0..width]));
        let y1 = eval(L::load_f64(&s[width..width * 2]));
        let y2 = eval(L::load_f64(&s[width * 2..width * 3]));
        let y3 = eval(L::load_f64(&s[width * 3..quad]));
        L::store_f64(&mut d[0..width], y0);
        L::store_f64(&mut d[width..width * 2], y1);
        L::store_f64(&mut d[width * 2..width * 3], y2);
        L::store_f64(&mut d[width * 3..quad], y3);
    }
    let full = src_rem.len() / width * width;
    let (src_body, src_tail) = src_rem.split_at(full);
    let (dst_body, dst_tail) = dst_rem.split_at_mut(full);
    for (s, d) in src_body
        .chunks_exact(width)
        .zip(dst_body.chunks_exact_mut(width))
    {
        L::store_f64(d, eval(L::load_f64(s)));
    }
    for (out, &b) in dst_tail.iter_mut().zip(src_tail) {
        if b <= 0.0 {
            *out = 0.0;
        } else {
            let t = exp * fast_log2_scalar::<L>(b.max(f64::MIN_POSITIVE));
            *out = if t <= -1022.0 {
                0.0
            } else {
                fast_exp2_scalar::<L>(t)
            };
        }
    }
}

#[cold]
#[inline(never)]
fn refine_linear_to_pq_u16_masked(src: &[f32], max: u16, dst: &mut [u16], mut mask: u8) {
    let scale = f64::from(max);
    while mask != 0 {
        let lane = mask.trailing_zeros() as usize;
        mask &= mask - 1;
        #[allow(clippy::manual_clamp)]
        let y = f64::from(src[lane]).max(0.0).min(1.0);
        let encoded = if y == 0.0 {
            0.0
        } else {
            let ym1 = y.powf(PQ_M1);
            ((PQ_C1 + PQ_C2 * ym1) / (1.0 + PQ_C3 * ym1)).powf(PQ_M2)
        };
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        {
            dst[lane] = (encoded * scale).round() as u16;
        }
    }
}

/// See `Kernels::linear_to_pq_u16`.
#[inline(always)]
pub(crate) fn linear_to_pq_u16<L: LanesF64>(linear: &[f32], max: u16, out: &mut [u16]) {
    let width = L::WIDTH;
    let quad = width * 4;
    let scale = L::splat(f64::from(max));
    let scale_scalar = f64::from(max);
    let limit = L::splat(HALF_CODE_LIMIT);
    let full4 = linear.len() / quad * quad;
    let (src_quad, src_rem) = linear.split_at(full4);
    let (dst_quad, dst_rem) = out.split_at_mut(full4);
    for (s, d) in src_quad
        .chunks_exact(quad)
        .zip(dst_quad.chunks_exact_mut(quad))
    {
        let e0 = pq_oetf_unit_vec::<L>(L::load_f32(&s[0..width]));
        let e1 = pq_oetf_unit_vec::<L>(L::load_f32(&s[width..width * 2]));
        let e2 = pq_oetf_unit_vec::<L>(L::load_f32(&s[width * 2..width * 3]));
        let e3 = pq_oetf_unit_vec::<L>(L::load_f32(&s[width * 3..quad]));
        let m0 = L::store_u16_round_checked(&mut d[0..width], L::mul(e0, scale), limit);
        let m1 = L::store_u16_round_checked(&mut d[width..width * 2], L::mul(e1, scale), limit);
        let m2 = L::store_u16_round_checked(&mut d[width * 2..width * 3], L::mul(e2, scale), limit);
        let m3 = L::store_u16_round_checked(&mut d[width * 3..quad], L::mul(e3, scale), limit);
        if (m0 | m1 | m2 | m3) != 0 {
            if m0 != 0 {
                refine_linear_to_pq_u16_masked(&s[0..width], max, &mut d[0..width], m0);
            }
            if m1 != 0 {
                refine_linear_to_pq_u16_masked(
                    &s[width..width * 2],
                    max,
                    &mut d[width..width * 2],
                    m1,
                );
            }
            if m2 != 0 {
                refine_linear_to_pq_u16_masked(
                    &s[width * 2..width * 3],
                    max,
                    &mut d[width * 2..width * 3],
                    m2,
                );
            }
            if m3 != 0 {
                refine_linear_to_pq_u16_masked(
                    &s[width * 3..quad],
                    max,
                    &mut d[width * 3..quad],
                    m3,
                );
            }
        }
    }
    let full = src_rem.len() / width * width;
    let (src_body, src_tail) = src_rem.split_at(full);
    let (dst_body, dst_tail) = dst_rem.split_at_mut(full);
    for (s, d) in src_body
        .chunks_exact(width)
        .zip(dst_body.chunks_exact_mut(width))
    {
        let encoded = pq_oetf_unit_vec::<L>(L::load_f32(s));
        let mask = L::store_u16_round_checked(d, L::mul(encoded, scale), limit);
        if mask != 0 {
            refine_linear_to_pq_u16_masked(s, max, d, mask);
        }
    }
    for (&s, d) in src_tail.iter().zip(dst_tail) {
        let encoded = pq_oetf_unit_scalar::<L>(f64::from(s));
        let mask = Scalar::store_u16_round_checked(
            std::slice::from_mut(d),
            encoded * scale_scalar,
            HALF_CODE_LIMIT,
        );
        if mask != 0 {
            refine_linear_to_pq_u16_masked(
                std::slice::from_ref(&s),
                max,
                std::slice::from_mut(d),
                mask,
            );
        }
    }
}

#[cold]
#[inline(never)]
fn refine_linear_to_hlg_u16_masked(src: &[f32], max: u16, dst: &mut [u16], mut mask: u8) {
    let scale = f64::from(max);
    while mask != 0 {
        let lane = mask.trailing_zeros() as usize;
        mask &= mask - 1;
        #[allow(clippy::manual_clamp)]
        let e = f64::from(src[lane]).max(0.0).min(1.0);
        let encoded = if e <= 1.0 / 12.0 {
            (3.0 * e).sqrt()
        } else {
            (HLG_A * (12.0 * e - HLG_B).ln() + HLG_C).clamp(0.0, 1.0)
        };
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        {
            dst[lane] = (encoded * scale).round() as u16;
        }
    }
}

/// See `Kernels::linear_to_hlg_u16`.
#[inline(always)]
pub(crate) fn linear_to_hlg_u16<L: LanesF64>(linear: &[f32], max: u16, out: &mut [u16]) {
    let width = L::WIDTH;
    let quad = width * 4;
    let scale = L::splat(f64::from(max));
    let scale_scalar = f64::from(max);
    let limit = L::splat(HALF_CODE_LIMIT);
    let full4 = linear.len() / quad * quad;
    let (src_quad, src_rem) = linear.split_at(full4);
    let (dst_quad, dst_rem) = out.split_at_mut(full4);
    for (s, d) in src_quad
        .chunks_exact(quad)
        .zip(dst_quad.chunks_exact_mut(quad))
    {
        let e0 = hlg_oetf_vec::<L>(L::load_f32(&s[0..width]));
        let e1 = hlg_oetf_vec::<L>(L::load_f32(&s[width..width * 2]));
        let e2 = hlg_oetf_vec::<L>(L::load_f32(&s[width * 2..width * 3]));
        let e3 = hlg_oetf_vec::<L>(L::load_f32(&s[width * 3..quad]));
        let m0 = L::store_u16_round_checked(&mut d[0..width], L::mul(e0, scale), limit);
        let m1 = L::store_u16_round_checked(&mut d[width..width * 2], L::mul(e1, scale), limit);
        let m2 = L::store_u16_round_checked(&mut d[width * 2..width * 3], L::mul(e2, scale), limit);
        let m3 = L::store_u16_round_checked(&mut d[width * 3..quad], L::mul(e3, scale), limit);
        if (m0 | m1 | m2 | m3) != 0 {
            if m0 != 0 {
                refine_linear_to_hlg_u16_masked(&s[0..width], max, &mut d[0..width], m0);
            }
            if m1 != 0 {
                refine_linear_to_hlg_u16_masked(
                    &s[width..width * 2],
                    max,
                    &mut d[width..width * 2],
                    m1,
                );
            }
            if m2 != 0 {
                refine_linear_to_hlg_u16_masked(
                    &s[width * 2..width * 3],
                    max,
                    &mut d[width * 2..width * 3],
                    m2,
                );
            }
            if m3 != 0 {
                refine_linear_to_hlg_u16_masked(
                    &s[width * 3..quad],
                    max,
                    &mut d[width * 3..quad],
                    m3,
                );
            }
        }
    }
    let full = src_rem.len() / width * width;
    let (src_body, src_tail) = src_rem.split_at(full);
    let (dst_body, dst_tail) = dst_rem.split_at_mut(full);
    for (s, d) in src_body
        .chunks_exact(width)
        .zip(dst_body.chunks_exact_mut(width))
    {
        let encoded = hlg_oetf_vec::<L>(L::load_f32(s));
        let mask = L::store_u16_round_checked(d, L::mul(encoded, scale), limit);
        if mask != 0 {
            refine_linear_to_hlg_u16_masked(s, max, d, mask);
        }
    }
    for (&s, d) in src_tail.iter().zip(dst_tail) {
        let encoded = hlg_oetf_scalar::<L>(f64::from(s));
        let mask = Scalar::store_u16_round_checked(
            std::slice::from_mut(d),
            encoded * scale_scalar,
            HALF_CODE_LIMIT,
        );
        if mask != 0 {
            refine_linear_to_hlg_u16_masked(
                std::slice::from_ref(&s),
                max,
                std::slice::from_mut(d),
                mask,
            );
        }
    }
}

/// Alpha floor for alpha-normalized premultiplied unsharp masking: pixels with
/// `alpha <= UNSHARP_ALPHA_FLOOR` (strictly below 0.1 of one 16-bit alpha code)
/// or `blurred_alpha <= 0.0` pass through untouched.
const UNSHARP_ALPHA_FLOOR: f32 = 1.0e-6;

/// Smooth cubic stability floor (`1/2 = 0.5`, exact IEEE-754 power of two)
/// for `min(alpha, blurred_alpha)`: when `min(a, ba) >= 0.5`, alpha-normalized
/// unsharp masking runs on the full-speed `f32` SIMD path at exact gain
/// (`o - b * (a / ba)`, matching opaque RGB with zero clipping for full and
/// `>= 50%` opacity); when `0 < min(a, ba) < 0.5`, the pixel is evaluated in
/// `f64` with the symmetric cubic taper `t^3 = (min(a, ba) / 0.5)^3` while
/// keeping `o * o_scale - b * b_scale == 0` identically on constant-color
/// regions (zero halo, C^1 smooth as `a -> 0` or `ba -> 0`, `<= 1` sRGB16 code
/// against `F64Reference` with ~10x margin, 0 ULP bit-identical across all
/// ISAs).
const UNSHARP_ALPHA_STABILITY_FLOOR: f32 = 0.5;
const UNSHARP_ALPHA_STABILITY_FLOOR_F64: f64 = 0.5;

/// Error-free IEEE-754 `TwoSum` transformation (`sum + err == lhs + rhs` exactly).
#[inline(always)]
fn two_sum_f32(lhs: f32, rhs: f32) -> (f32, f32) {
    let sum = lhs + rhs;
    let delta = sum - lhs;
    let err = (lhs - (sum - delta)) + (rhs - delta);
    (sum, err)
}

/// Error-free IEEE-754 FMA `TwoProd` transformation (`prod + err == lhs * rhs`
/// exactly), using `0.0 - prod` to match [`two_prod_vec`] bit-for-bit on signed
/// zeros.
#[inline(always)]
fn two_prod_f32(lhs: f32, rhs: f32) -> (f32, f32) {
    let prod = lhs * rhs;
    let err = lhs.mul_add(rhs, 0.0 - prod);
    (prod, err)
}

#[inline(always)]
fn dot2_step_f32(sum: f32, comp: f32, left: f32, right: f32, weight: f32) -> (f32, f32) {
    let (pair, pair_err) = two_sum_f32(left, right);
    let (prod, prod_err) = two_prod_f32(pair, weight);
    let (sum_next, add_err) = two_sum_f32(sum, prod);
    let comp_next = comp + (add_err + (prod_err + pair_err * weight));
    (sum_next, comp_next)
}

#[inline(always)]
fn two_sum_vec<L: Lanes>(lhs: L::V, rhs: L::V) -> (L::V, L::V) {
    let sum = L::add(lhs, rhs);
    let delta = L::sub(sum, lhs);
    let err = L::add(L::sub(lhs, L::sub(sum, delta)), L::sub(rhs, delta));
    (sum, err)
}

#[inline(always)]
fn two_prod_vec<L: Lanes>(lhs: L::V, rhs: L::V, zero: L::V) -> (L::V, L::V) {
    let prod = L::mul(lhs, rhs);
    let err = L::fma(L::sub(zero, prod), lhs, rhs);
    (prod, err)
}

#[inline(always)]
fn dot2_step_vec<L: Lanes>(
    sum: L::V,
    comp: L::V,
    left: L::V,
    right: L::V,
    weight_v: L::V,
    zero: L::V,
) -> (L::V, L::V) {
    let (pair, pair_err) = two_sum_vec::<L>(left, right);
    let (prod, prod_err) = two_prod_vec::<L>(pair, weight_v, zero);
    let (sum_next, add_err) = two_sum_vec::<L>(sum, prod);
    let comp_next = L::add(
        comp,
        L::add(add_err, L::add(prod_err, L::mul(pair_err, weight_v))),
    );
    (sum_next, comp_next)
}

#[inline(always)]
fn gaussian_horizontal_pixel(
    source: &[f32],
    width: usize,
    x: usize,
    half_weights: &[f32],
) -> [f32; 4] {
    let w0 = half_weights[0];
    let base = x * 4;
    let (mut s0, mut c0) = two_prod_f32(source[base], w0);
    let (mut s1, mut c1) = two_prod_f32(source[base + 1], w0);
    let (mut s2, mut c2) = two_prod_f32(source[base + 2], w0);
    let (mut s3, mut c3) = two_prod_f32(source[base + 3], w0);
    let last = width - 1;
    for (idx, &w) in half_weights[1..].iter().enumerate() {
        let k = idx + 1;
        let lx = x.saturating_sub(k) * 4;
        let rx = (x + k).min(last) * 4;
        (s0, c0) = dot2_step_f32(s0, c0, source[lx], source[rx], w);
        (s1, c1) = dot2_step_f32(s1, c1, source[lx + 1], source[rx + 1], w);
        (s2, c2) = dot2_step_f32(s2, c2, source[lx + 2], source[rx + 2], w);
        (s3, c3) = dot2_step_f32(s3, c3, source[lx + 3], source[rx + 3], w);
    }
    [s0 + c0, s1 + c1, s2 + c2, s3 + c3]
}

/// See `Kernels::gaussian_horizontal_rgba`. The caller has validated that
/// `source.len() == out.len()`, both are multiples of 4, and
/// `!half_weights.is_empty()`.
///
/// Exploits Gaussian symmetry (`(src[x - k] + src[x + k]) * w[k]`) with
/// Ogita-Rump-Oishi compensated `Dot2` accumulation in exact center-outward
/// order `k = 0, 1, ..., radius` for every pixel, eliminating multi-ULP drift
/// across up to 61 taps while staying 0 ULP bit-identical across `Scalar`,
/// `Neon`, `Avx2`, and `Avx512`.
#[inline(always)]
#[allow(clippy::too_many_lines)] // Flat unrolled interior loop kept inline for register allocation.
pub(crate) fn gaussian_horizontal_rgba<L: Lanes>(
    source: &[f32],
    half_weights: &[f32],
    out: &mut [f32],
) {
    let width = source.len() / 4;
    if width == 0 {
        return;
    }
    let radius = half_weights.len() - 1;
    if radius == 0 {
        let w0 = half_weights[0];
        let w0_v = L::splat(w0);
        let step = L::SLOTS * 4;
        let full = source.len() / step * step;
        for (s, d) in source[..full]
            .chunks_exact(step)
            .zip(out[..full].chunks_exact_mut(step))
        {
            L::store(d, L::mul(L::load(s), w0_v));
        }
        for (s, d) in source[full..]
            .as_chunks::<4>()
            .0
            .iter()
            .zip(out[full..].as_chunks_mut::<4>().0.iter_mut())
        {
            *d = [s[0] * w0, s[1] * w0, s[2] * w0, s[3] * w0];
        }
        return;
    }

    if width <= radius.saturating_mul(2) {
        let dst_pixels = out.as_chunks_mut::<4>().0;
        for (x, pixel) in dst_pixels.iter_mut().enumerate() {
            *pixel = gaussian_horizontal_pixel(source, width, x, half_weights);
        }
        return;
    }

    // Left border `0..radius` (clamp-to-edge).
    for x in 0..radius {
        let p = gaussian_horizontal_pixel(source, width, x, half_weights);
        out[x * 4..x * 4 + 4].copy_from_slice(&p);
    }

    // Interior `radius..(width - radius)`: no horizontal clamping needed.
    let interior_start = radius;
    let interior_end = width - radius;
    let w0_v = L::splat(half_weights[0]);
    let zero = L::zero();
    let rest = &half_weights[1..];
    let mut x = interior_start;

    // 2-vector unroll keeps `(s, c)` accumulator pairs resident in registers
    // across NEON, AVX2, and AVX-512 with zero spilling.
    let wide_px = L::SLOTS * 2;
    while x + wide_px <= interior_end {
        let b0 = x * 4;
        let b1 = (x + L::SLOTS) * 4;
        let (mut s0, mut c0) = two_prod_vec::<L>(L::load(&source[b0..]), w0_v, zero);
        let (mut s1, mut c1) = two_prod_vec::<L>(L::load(&source[b1..]), w0_v, zero);
        for (idx, &w) in rest.iter().enumerate() {
            let d = (idx + 1) * 4;
            let wv = L::splat(w);
            (s0, c0) = dot2_step_vec::<L>(
                s0,
                c0,
                L::load(&source[b0 - d..]),
                L::load(&source[b0 + d..]),
                wv,
                zero,
            );
            (s1, c1) = dot2_step_vec::<L>(
                s1,
                c1,
                L::load(&source[b1 - d..]),
                L::load(&source[b1 + d..]),
                wv,
                zero,
            );
        }
        L::store(&mut out[b0..], L::add(s0, c0));
        L::store(&mut out[b1..], L::add(s1, c1));
        x += wide_px;
    }

    while x + L::SLOTS <= interior_end {
        let base = x * 4;
        let (mut s, mut c) = two_prod_vec::<L>(L::load(&source[base..]), w0_v, zero);
        for (idx, &w) in rest.iter().enumerate() {
            let d = (idx + 1) * 4;
            let wv = L::splat(w);
            (s, c) = dot2_step_vec::<L>(
                s,
                c,
                L::load(&source[base - d..]),
                L::load(&source[base + d..]),
                wv,
                zero,
            );
        }
        L::store(&mut out[base..], L::add(s, c));
        x += L::SLOTS;
    }

    // Remaining interior tail + right border `(interior_end)..width`.
    while x < width {
        let p = gaussian_horizontal_pixel(source, width, x, half_weights);
        out[x * 4..x * 4 + 4].copy_from_slice(&p);
        x += 1;
    }
}

/// Continuous soft-thresholding dead-zone: returns `0.0` for `|diff| <= threshold`
/// and `copysign(|diff| - threshold, diff)` beyond `threshold`.
///
/// Matches the SIMD `L::select_ge` evaluation bit-for-bit across all IEEE-754
/// `f32` values (including signed zeros and `threshold == 0.0`).
#[inline(always)]
fn soft_threshold_f32(diff: f32, threshold: f32) -> f32 {
    let pos = if diff >= threshold {
        diff - threshold
    } else {
        0.0
    };
    let neg = if 0.0 - diff >= threshold {
        diff + threshold
    } else {
        0.0
    };
    pos + neg
}

#[inline(always)]
fn soft_threshold_f64(diff: f64, threshold: f64) -> f64 {
    if diff >= threshold {
        diff - threshold
    } else if -diff >= threshold {
        diff + threshold
    } else {
        0.0
    }
}

/// Evaluate one semi-transparent pixel (`a > UNSHARP_ALPHA_FLOOR && ba > 0.0
/// && a.min(ba) < UNSHARP_ALPHA_STABILITY_FLOOR`) in `f64` so the symmetric
/// cubic stability taper never loses low-alpha precision on 16-bit outputs
/// (ADR-0021, ADR-0051) while staying 0 ULP bit-identical across all ISAs.
#[inline(always)]
fn unsharp_tapered_pixel_f64(o: &[f32], b: &[f32], amount: f32, threshold: f32, dst: &mut [f32]) {
    let a = f64::from(o[3]);
    let ba = f64::from(b[3]);
    let amount_d = f64::from(amount);
    let threshold_d = f64::from(threshold);
    let (o_scale, b_scale, eff_thresh) = if ba <= a {
        let t = ba / UNSHARP_ALPHA_STABILITY_FLOOR_F64;
        let t2 = t * t;
        let t3 = t2 * t;
        (
            t3,
            (a / UNSHARP_ALPHA_STABILITY_FLOOR_F64) * t2,
            threshold_d * a * t3,
        )
    } else {
        let t = a / UNSHARP_ALPHA_STABILITY_FLOOR_F64;
        let t3 = t * t * t;
        (t3, (a / ba) * t3, threshold_d * a * t3)
    };
    for c in 0..3 {
        let od = f64::from(o[c]);
        let bd = f64::from(b[c]);
        let d = od * o_scale - bd * b_scale;
        let excess = soft_threshold_f64(d, eff_thresh);
        #[allow(clippy::cast_possible_truncation)]
        {
            dst[c] = (od + excess * amount_d) as f32;
        }
    }
    dst[3] = o[3];
}

/// See `Kernels::unsharp_mask_rgba`. The caller has validated that
/// `orig.len() == blurred.len() == out.len()`, all are multiples of 4, and
/// `amount` and `threshold` are finite (`amount >= 0`, `threshold >= 0`).
///
/// Uses continuous soft-thresholding (`orig + amount * soft_threshold(diff, threshold)`)
/// so 1-ULP floating-point differences between `f32`/`f64` or `Scalar`/`Avx2`
/// resampling never amplify into discontinuous code jumps (ADR-0021, ADR-0051).
/// Bit-identical (`0 ULP`) across `Scalar`, `Neon`, `Avx2`, and `Avx512`.
#[inline(always)]
#[allow(clippy::too_many_lines)] // Opaque and alpha-normalized premultiplied paths kept inline.
pub(crate) fn unsharp_mask_rgba<L: Lanes>(
    orig: &[f32],
    blurred: &[f32],
    amount: f32,
    threshold: f32,
    premultiplied_alpha: bool,
    out: &mut [f32],
) {
    let step = L::SLOTS * 4;
    let full = orig.len() / step * step;
    let amount_v = L::splat(amount);
    let zero = L::zero();

    if !premultiplied_alpha {
        let thresh_v = L::splat(threshold);
        for ((o_chunk, b_chunk), out_chunk) in orig[..full]
            .chunks_exact(step)
            .zip(blurred[..full].chunks_exact(step))
            .zip(out[..full].chunks_exact_mut(step))
        {
            let o = L::load(o_chunk);
            let b = L::load(b_chunk);
            let diff = L::sub(o, b);
            let pos = L::select_ge(diff, thresh_v, L::sub(diff, thresh_v), zero);
            let neg = L::select_ge(L::sub(zero, diff), thresh_v, L::add(diff, thresh_v), zero);
            let excess = L::add(pos, neg);
            let sharp = L::fma(o, excess, amount_v);
            L::store(out_chunk, L::blend_alpha(sharp, o));
        }
        for ((o, b), dst) in orig[full..]
            .as_chunks::<4>()
            .0
            .iter()
            .zip(blurred[full..].as_chunks::<4>().0.iter())
            .zip(out[full..].as_chunks_mut::<4>().0.iter_mut())
        {
            for c in 0..3 {
                let d = o[c] - b[c];
                let excess = soft_threshold_f32(d, threshold);
                dst[c] = excess.mul_add(amount, o[c]);
            }
            dst[3] = o[3];
        }
        return;
    }

    let all_simd_mask: u8 = (1_u8 << L::SLOTS) - 1;
    for ((o_chunk, b_chunk), out_chunk) in orig[..full]
        .chunks_exact(step)
        .zip(blurred[..full].chunks_exact(step))
        .zip(out[..full].chunks_exact_mut(step))
    {
        let mut b_scales = [1.0_f32; 4];
        let mut threshs = [f32::INFINITY; 4];
        let mut simd_mask = 0_u8;
        let mut taper_mask = 0_u8;
        for s in 0..L::SLOTS {
            let a = o_chunk[s * 4 + 3];
            let ba = b_chunk[s * 4 + 3];
            if a > UNSHARP_ALPHA_FLOOR && ba > 0.0 {
                if a.min(ba) >= UNSHARP_ALPHA_STABILITY_FLOOR {
                    b_scales[s] = a / ba;
                    threshs[s] = threshold * a;
                    simd_mask |= 1 << s;
                } else {
                    taper_mask |= 1 << s;
                }
            }
        }
        if simd_mask == 0 {
            out_chunk.copy_from_slice(o_chunk);
        } else {
            let o = L::load(o_chunk);
            let b = L::load(b_chunk);
            let scaled_b = L::mul(b, L::slot_weights(&b_scales));
            let diff = L::sub(o, scaled_b);
            let thresh_v = L::slot_weights(&threshs);
            let pos = L::select_ge(diff, thresh_v, L::sub(diff, thresh_v), zero);
            let neg = L::select_ge(L::sub(zero, diff), thresh_v, L::add(diff, thresh_v), zero);
            let excess = L::add(pos, neg);
            let sharp = L::fma(o, excess, amount_v);
            L::store(out_chunk, L::blend_alpha(sharp, o));
            if simd_mask != all_simd_mask {
                for s in 0..L::SLOTS {
                    if (simd_mask & (1 << s)) == 0 && (taper_mask & (1 << s)) == 0 {
                        out_chunk[s * 4..s * 4 + 4].copy_from_slice(&o_chunk[s * 4..s * 4 + 4]);
                    }
                }
            }
        }
        if taper_mask != 0 {
            for s in 0..L::SLOTS {
                if (taper_mask & (1 << s)) != 0 {
                    let off = s * 4;
                    unsharp_tapered_pixel_f64(
                        &o_chunk[off..off + 4],
                        &b_chunk[off..off + 4],
                        amount,
                        threshold,
                        &mut out_chunk[off..off + 4],
                    );
                }
            }
        }
    }
    for ((o, b), dst) in orig[full..]
        .as_chunks::<4>()
        .0
        .iter()
        .zip(blurred[full..].as_chunks::<4>().0.iter())
        .zip(out[full..].as_chunks_mut::<4>().0.iter_mut())
    {
        let a = o[3];
        let ba = b[3];
        if a > UNSHARP_ALPHA_FLOOR && ba > 0.0 {
            if a.min(ba) >= UNSHARP_ALPHA_STABILITY_FLOOR {
                let ratio = a / ba;
                let eff_thresh = threshold * a;
                for c in 0..3 {
                    let d = o[c] - b[c] * ratio;
                    let excess = soft_threshold_f32(d, eff_thresh);
                    dst[c] = excess.mul_add(amount, o[c]);
                }
                dst[3] = a;
            } else {
                unsharp_tapered_pixel_f64(o, b, amount, threshold, dst);
            }
        } else {
            *dst = *o;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Portable `SLOTS = 2, HORIZONTAL_PIXELS = 2` model exercising the exact
    /// `Avx2` kernel body paths (`horizontal_2px`, `horizontal_single`,
    /// `vertical_rgba`, `vertical_rgba_add`) on any host architecture.
    struct MockAvx2;

    impl Lanes for MockAvx2 {
        const SLOTS: usize = 2;
        const HORIZONTAL_PIXELS: usize = 2;
        const VERTICAL_UNROLL: usize = 4;
        type V = [[f32; 4]; 2];
        fn zero() -> Self::V {
            [[0.0; 4]; 2]
        }
        fn load(values: &[f32]) -> Self::V {
            let v = values.first_chunk::<8>().expect("eight values");
            [[v[0], v[1], v[2], v[3]], [v[4], v[5], v[6], v[7]]]
        }
        fn store(values: &mut [f32], vector: Self::V) {
            let out = values.first_chunk_mut::<8>().expect("eight values");
            out[0..4].copy_from_slice(&vector[0]);
            out[4..8].copy_from_slice(&vector[1]);
        }
        fn splat(value: f32) -> Self::V {
            [[value; 4]; 2]
        }
        fn slot_weights(weights: &[f32]) -> Self::V {
            [[weights[0]; 4], [weights[1]; 4]]
        }
        fn add(a: Self::V, b: Self::V) -> Self::V {
            std::array::from_fn(|s| std::array::from_fn(|c| a[s][c] + b[s][c]))
        }
        fn sub(a: Self::V, b: Self::V) -> Self::V {
            std::array::from_fn(|s| std::array::from_fn(|c| a[s][c] - b[s][c]))
        }
        fn mul(a: Self::V, b: Self::V) -> Self::V {
            std::array::from_fn(|s| std::array::from_fn(|c| a[s][c] * b[s][c]))
        }
        fn select_ge(a: Self::V, b: Self::V, if_ge: Self::V, if_lt: Self::V) -> Self::V {
            std::array::from_fn(|s| {
                std::array::from_fn(|c| {
                    if a[s][c] >= b[s][c] {
                        if_ge[s][c]
                    } else {
                        if_lt[s][c]
                    }
                })
            })
        }
        fn blend_alpha(rgb_from: Self::V, alpha_from: Self::V) -> Self::V {
            std::array::from_fn(|s| {
                [
                    rgb_from[s][0],
                    rgb_from[s][1],
                    rgb_from[s][2],
                    alpha_from[s][3],
                ]
            })
        }
        fn fma(acc: Self::V, a: Self::V, b: Self::V) -> Self::V {
            std::array::from_fn(|s| std::array::from_fn(|c| a[s][c].mul_add(b[s][c], acc[s][c])))
        }
        fn reduce_slots(vector: Self::V) -> [f32; 4] {
            std::array::from_fn(|c| vector[0][c] + vector[1][c])
        }
    }

    /// Portable `SLOTS = 4, HORIZONTAL_PIXELS = 2` model exercising the exact
    /// `Avx512` kernel body paths (`horizontal_2px`, `horizontal_single`,
    /// `vertical_rgba`, `vertical_rgba_add`) on hosts without AVX-512.
    struct MockAvx512;

    impl Lanes for MockAvx512 {
        const SLOTS: usize = 4;
        const HORIZONTAL_PIXELS: usize = 2;
        const VERTICAL_UNROLL: usize = 2;
        type V = [[f32; 4]; 4];
        fn zero() -> Self::V {
            [[0.0; 4]; 4]
        }
        fn load(values: &[f32]) -> Self::V {
            let v = values.first_chunk::<16>().expect("sixteen values");
            std::array::from_fn(|s| [v[s * 4], v[s * 4 + 1], v[s * 4 + 2], v[s * 4 + 3]])
        }
        fn store(values: &mut [f32], vector: Self::V) {
            let out = values.first_chunk_mut::<16>().expect("sixteen values");
            for s in 0..4 {
                out[s * 4..(s + 1) * 4].copy_from_slice(&vector[s]);
            }
        }
        fn splat(value: f32) -> Self::V {
            [[value; 4]; 4]
        }
        fn slot_weights(weights: &[f32]) -> Self::V {
            std::array::from_fn(|s| [weights[s]; 4])
        }
        fn add(a: Self::V, b: Self::V) -> Self::V {
            std::array::from_fn(|s| std::array::from_fn(|c| a[s][c] + b[s][c]))
        }
        fn sub(a: Self::V, b: Self::V) -> Self::V {
            std::array::from_fn(|s| std::array::from_fn(|c| a[s][c] - b[s][c]))
        }
        fn mul(a: Self::V, b: Self::V) -> Self::V {
            std::array::from_fn(|s| std::array::from_fn(|c| a[s][c] * b[s][c]))
        }
        fn select_ge(a: Self::V, b: Self::V, if_ge: Self::V, if_lt: Self::V) -> Self::V {
            std::array::from_fn(|s| {
                std::array::from_fn(|c| {
                    if a[s][c] >= b[s][c] {
                        if_ge[s][c]
                    } else {
                        if_lt[s][c]
                    }
                })
            })
        }
        fn blend_alpha(rgb_from: Self::V, alpha_from: Self::V) -> Self::V {
            std::array::from_fn(|s| {
                [
                    rgb_from[s][0],
                    rgb_from[s][1],
                    rgb_from[s][2],
                    alpha_from[s][3],
                ]
            })
        }
        fn fma(acc: Self::V, a: Self::V, b: Self::V) -> Self::V {
            std::array::from_fn(|s| std::array::from_fn(|c| a[s][c].mul_add(b[s][c], acc[s][c])))
        }
        fn reduce_slots(vector: Self::V) -> [f32; 4] {
            std::array::from_fn(|c| ((vector[0][c] + vector[1][c]) + vector[2][c]) + vector[3][c])
        }
    }

    fn assert_pipelined_matches_single<L: Lanes>(source: &[f32], taps: &Taps, label: &str) {
        let mut multi = vec![f32::NAN; taps.outputs() * 4];
        horizontal_rgba::<L>(source, taps, &mut multi);
        for p in 0..taps.outputs() {
            let start = taps.starts[p] as usize * 4;
            let weights = &taps.weights[taps.offsets[p] as usize..taps.offsets[p + 1] as usize];
            let single = horizontal_single::<L>(&source[start..start + weights.len() * 4], weights);
            for c in 0..4 {
                assert_eq!(
                    multi[p * 4 + c].to_bits(),
                    single[c].to_bits(),
                    "{label} pos={p} c={c}"
                );
            }
        }
    }

    #[test]
    fn pipelined_avx2_and_avx512_match_single_pixel_bit_for_bit() {
        // Variable border tap counts across output widths 1..=17.
        let source_pixels = 64;
        let source: Vec<f32> = (0..source_pixels * 4)
            .map(|i| {
                #[allow(clippy::cast_precision_loss)]
                let v = ((i * 37 + 11) % 257) as f32 / 128.0 - 0.5;
                v
            })
            .collect();
        for outputs in 1..=17_usize {
            let mut starts = Vec::with_capacity(outputs);
            let mut offsets = vec![0_u32];
            let mut weights = Vec::new();
            for p in 0..outputs {
                let count = match p {
                    0 => 3,
                    1 => 5,
                    _ if p + 1 == outputs => 4,
                    _ => 7 + (p % 5),
                };
                let start = (p * 2) % (source_pixels - count);
                starts.push(u32::try_from(start).unwrap());
                for k in 0..count {
                    #[allow(clippy::cast_precision_loss)]
                    let w = ((k * 13 + p * 7) % 19) as f32 / 10.0 - 0.4;
                    weights.push(w);
                }
                offsets.push(u32::try_from(weights.len()).unwrap());
            }
            let taps = Taps::new(source_pixels, starts, offsets, weights).unwrap();
            assert_pipelined_matches_single::<MockAvx2>(&source, &taps, "MockAvx2");
            assert_pipelined_matches_single::<MockAvx512>(&source, &taps, "MockAvx512");
        }

        // Short / uneven 3x-Area-style tap tables (mixing 1-tap and 2-tap runs,
        // plus 1-tap-only tables) exercise the `max_run` short-tap bypass and
        // `common == 0` fallback on every ISA width.
        for pattern in [&[1_usize, 1, 2, 2, 1, 2, 2, 1, 2][..], &[1, 1, 1, 1, 1, 1]] {
            let mut starts = Vec::with_capacity(pattern.len());
            let mut offsets = vec![0_u32];
            let mut weights = Vec::new();
            for (p, &count) in pattern.iter().enumerate() {
                starts.push(u32::try_from(p % (source_pixels - count)).unwrap());
                for k in 0..count {
                    #[allow(clippy::cast_precision_loss)]
                    weights.push((k + 1) as f32 / (count * (count + 1) / 2) as f32);
                }
                offsets.push(u32::try_from(weights.len()).unwrap());
            }
            let taps = Taps::new(source_pixels, starts, offsets, weights).unwrap();
            assert_pipelined_matches_single::<Scalar>(&source, &taps, "Scalar-short");
            assert_pipelined_matches_single::<MockAvx2>(&source, &taps, "MockAvx2-short");
            assert_pipelined_matches_single::<MockAvx512>(&source, &taps, "MockAvx512-short");
        }
    }

    #[test]
    fn pipelined_avx2_and_avx512_preserve_cancellation_and_uniform_sums() {
        // 64 uniform 0.1_f32 taps across 9 outputs: pipelined == single-pixel bit-for-bit.
        let uniform_src = vec![0.1_f32; 72 * 4];
        let uniform_taps = Taps::new(
            72,
            (0..9_u32).collect(),
            (0..=9_u32).map(|i| i * 64).collect(),
            vec![1.0_f32 / 64.0; 9 * 64],
        )
        .unwrap();
        assert_pipelined_matches_single::<MockAvx2>(&uniform_src, &uniform_taps, "MockAvx2-u64");
        assert_pipelined_matches_single::<MockAvx512>(
            &uniform_src,
            &uniform_taps,
            "MockAvx512-u64",
        );

        // Both large opposite-sign cancellation patterns across 9 outputs.
        let patterns = [
            [
                67_108_864.0_f32,
                0.0,
                -67_108_864.0,
                0.0,
                1.0,
                0.0,
                0.0,
                0.0,
            ],
            [
                67_108_864.0_f32,
                1.0,
                0.0,
                0.0,
                -67_108_864.0,
                0.0,
                0.0,
                0.0,
            ],
        ];
        let cancel_taps = Taps::new(
            72,
            (0..9_u32).map(|i| i * 8).collect(),
            (0..=9_u32).map(|i| i * 8).collect(),
            vec![0.125_f32; 9 * 8],
        )
        .unwrap();
        for red_pattern in patterns {
            let mut cancel_src = Vec::with_capacity(9 * 8 * 4);
            for _ in 0..9 {
                for &r in &red_pattern {
                    cancel_src.extend_from_slice(&[r, 0.0, 0.0, 0.0]);
                }
            }
            assert_pipelined_matches_single::<MockAvx2>(&cancel_src, &cancel_taps, "MockAvx2-c");
            assert_pipelined_matches_single::<MockAvx512>(
                &cancel_src,
                &cancel_taps,
                "MockAvx512-c",
            );
            let mut c2 = vec![f32::NAN; 9 * 4];
            horizontal_rgba::<MockAvx2>(&cancel_src, &cancel_taps, &mut c2);
            for p in 0..9 {
                assert_eq!(c2[p * 4].to_bits(), 0.125_f32.to_bits());
            }
        }
    }

    #[test]
    fn packed_avx512_vertical_add_is_bit_identical_to_scalar() {
        // Vertical init + add chunking on MockAvx512.
        for length in [0, 1, 15, 16, 17, 31, 32, 33, 65, 257] {
            let storage: Vec<Vec<f32>> = (0..70)
                .map(|t| {
                    (0..length)
                        .map(|i| {
                            #[allow(clippy::cast_precision_loss)]
                            let v = ((t * 29 + i * 7) % 101) as f32 / 50.0 - 0.5;
                            v
                        })
                        .collect()
                })
                .collect();
            let weights: Vec<f32> = (0..70)
                .map(|t| {
                    #[allow(clippy::cast_precision_loss)]
                    let w = ((t * 17) % 31) as f32 / 20.0 - 0.3;
                    w
                })
                .collect();
            let row_slices: Vec<&[f32]> = storage.iter().map(Vec::as_slice).collect();
            let mut exp = vec![0.0_f32; length];
            vertical_rgba::<Scalar>(&row_slices, &weights, &mut exp);
            let mut actual = vec![f32::NAN; length];
            vertical_rgba::<MockAvx512>(&row_slices[..35], &weights[..35], &mut actual);
            vertical_rgba_add::<MockAvx512>(&row_slices[35..], &weights[35..], &mut actual);
            for i in 0..length {
                assert_eq!(actual[i].to_bits(), exp[i].to_bits());
            }
        }
    }

    #[test]
    fn mock_avx2_and_avx512_gaussian_and_unsharp_are_bit_identical_to_scalar() {
        for width in [0_usize, 1, 2, 3, 4, 5, 7, 8, 9, 15, 16, 17, 33, 65] {
            let src: Vec<f32> = (0..width * 4)
                .map(|i| {
                    #[allow(clippy::cast_precision_loss)]
                    let v = ((i * 37 + 13) % 97) as f32 / 96.0;
                    if i % 4 == 3 && (i / 4) % 5 == 0 {
                        0.0
                    } else {
                        v
                    }
                })
                .collect();
            for half in [
                &[1.0_f32][..],
                &[0.5, 0.25],
                &[0.398_942_3, 0.241_970_72, 0.053_990_966, 0.004_431_848],
            ] {
                let mut exp = vec![f32::NAN; width * 4];
                gaussian_horizontal_rgba::<Scalar>(&src, half, &mut exp);
                let mut a2 = vec![f32::NAN; width * 4];
                gaussian_horizontal_rgba::<MockAvx2>(&src, half, &mut a2);
                let mut a5 = vec![f32::NAN; width * 4];
                gaussian_horizontal_rgba::<MockAvx512>(&src, half, &mut a5);
                for i in 0..width * 4 {
                    assert_eq!(a2[i].to_bits(), exp[i].to_bits());
                    assert_eq!(a5[i].to_bits(), exp[i].to_bits());
                }

                for premul in [false, true] {
                    for thresh in [0.0_f32, 0.05] {
                        let mut u_exp = vec![f32::NAN; width * 4];
                        unsharp_mask_rgba::<Scalar>(&src, &exp, 0.75, thresh, premul, &mut u_exp);
                        let mut u2 = vec![f32::NAN; width * 4];
                        unsharp_mask_rgba::<MockAvx2>(&src, &exp, 0.75, thresh, premul, &mut u2);
                        let mut u5 = vec![f32::NAN; width * 4];
                        unsharp_mask_rgba::<MockAvx512>(&src, &exp, 0.75, thresh, premul, &mut u5);
                        for i in 0..width * 4 {
                            assert_eq!(u2[i].to_bits(), u_exp[i].to_bits());
                            assert_eq!(u5[i].to_bits(), u_exp[i].to_bits());
                        }
                    }
                }
            }
        }
    }
}
