// Copyright (c) the JPEG XL Project Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license in LICENSE.

//! Channel loop for trees with `LeafSets`, without a source counterpart. It
//! decodes the same samples as the tree-walking loops of `encoding.rs`. Trees
//! for which the table loops there differ from a walk (`splits_below_table`)
//! must not get here. The properties that only read the rows above are evaluated a row at a time,
//! ahead of the sample-by-sample part, and the inner samples of a row need
//! neither edge handling nor the storage of `weighted::State`.

use super::context_predict::weighted::{self, NeighborErrors};
use super::context_predict::{
    FlatDecisionNode, NUM_NONREF_PROPERTIES, WP_PROP, clamped_gradient, detail::predict_one,
};
use super::encoding::make_pixel;
use super::leaf_sets::{Leaf, LeafSet, LeafSets, Leaves, PropertyLeaves, filled};
use crate::jxl::dec_ans::ANSSymbolReader;
use crate::jxl::dec_bit_reader::BitReader;
use crate::jxl::modular::options::Predictor;
use std::hint::select_unpredictable;

/// Upper bound for the words in the leaf sets of a tree, and for those in the
/// sets of a row (256 KiB each).
const MAX_WORDS: usize = 1 << 15;
/// Narrower channels have too few samples without edge handling.
const MIN_WIDTH: usize = 9;

/// The properties that read the left sample in the trees of `is_common`.
const COMMON_LEFT: [usize; 3] = [9, 10, WP_PROP];

/// Whether a property reads the sample to the left of the current one.
fn reads_left(property: usize) -> bool {
    matches!(property, 5 | 7..=10 | 14 | WP_PROP)
}

#[derive(Clone, Copy)]
struct Neighbors {
    left: i32,
    leftleft: i32,
    top: i32,
    topleft: i32,
    topright: i32,
    toprightright: i32,
    toptop: i32,
}
impl Neighbors {
    /// The source rules for samples outside the channel.
    fn at_edge(top: &[i32], toptop: &[i32], row: &[i32], x: usize, y: usize) -> Self {
        let left = if x != 0 {
            row[x - 1]
        } else if y != 0 {
            top[0]
        } else {
            0
        };
        let above = |x: usize, other: i32| {
            if y != 0 && x < row.len() {
                top[x]
            } else {
                other
            }
        };
        let topright = above(x + 1, above(x, left));
        Self {
            left,
            leftleft: if x > 1 { row[x - 2] } else { left },
            top: above(x, left),
            topleft: if x != 0 { above(x - 1, left) } else { left },
            topright,
            toprightright: above(x + 2, topright),
            toptop: if y > 1 { toptop[x] } else { above(x, left) },
        }
    }

    #[inline(always)]
    fn weighted(&self, header: &weighted::Header, near: &NeighborErrors) -> weighted::Prediction {
        header.predict(
            near,
            i64::from(self.top),
            i64::from(self.left),
            i64::from(self.topright),
            i64::from(self.topleft),
            i64::from(self.toptop),
        )
    }

    /// The properties for which `reads_left` holds, at their index.
    #[inline(always)]
    fn left_properties(&self, carry: &Carry, weighted: i32) -> [i32; NUM_NONREF_PROPERTIES] {
        let mut values = [0; NUM_NONREF_PROPERTIES];
        values[5] = self.left.wrapping_abs();
        values[7] = self.left;
        values[8] = self.left.wrapping_sub(carry.gradient);
        values[9] = self.gradient();
        values[10] = self.left.wrapping_sub(self.topleft);
        values[14] = self.left.wrapping_sub(self.leftleft);
        values[WP_PROP] = weighted;
        values
    }

    #[inline(always)]
    fn gradient(&self) -> i32 {
        self.left.wrapping_add(self.top).wrapping_sub(self.topleft)
    }
}

/// What one sample hands to the next one in its row.
#[derive(Clone, Copy, Default)]
struct Carry {
    gradient: i32,
    error: i32,
    /// Prediction errors of the last sample, and of the last two together.
    errors: [u32; 4],
    recent_errors: [u32; 4],
}

/// Prediction errors of the weighted predictor, for the row above and the
/// current one. `sums` holds the errors of the row above around each column.
struct WeightedRows {
    above: Vec<i32>,
    above_errors: Vec<[u32; 4]>,
    current: Vec<i32>,
    current_errors: Vec<[u32; 4]>,
    sums: Vec<[u32; 4]>,
}
#[inline(always)]
fn add(a: [u32; 4], b: [u32; 4]) -> [u32; 4] {
    [
        a[0].wrapping_add(b[0]),
        a[1].wrapping_add(b[1]),
        a[2].wrapping_add(b[2]),
        a[3].wrapping_add(b[3]),
    ]
}
impl Carry {
    #[inline(always)]
    fn push(&mut self, error: i32, errors: [u32; 4]) {
        self.error = error;
        self.recent_errors = add(errors, self.errors);
        self.errors = errors;
    }
}
impl WeightedRows {
    fn new(w: usize) -> Option<Self> {
        Some(Self {
            above: filled(0, w)?,
            above_errors: filled([0; 4], w)?,
            current: filled(0, w)?,
            current_errors: filled([0; 4], w)?,
            sums: filled([0; 4], w)?,
        })
    }
    fn next_row(&mut self) {
        std::mem::swap(&mut self.above, &mut self.current);
        std::mem::swap(&mut self.above_errors, &mut self.current_errors);
        let e = &self.above_errors;
        let last = e.len() - 1;
        for (sum, e) in self.sums[1..last].iter_mut().zip(e.windows(3)) {
            *sum = add(add(e[0], e[1]), e[2]);
        }
        // The outermost columns stand in for the ones outside of the channel.
        self.sums[0] = add(add(e[0], e[0]), e[1]);
        self.sums[last] = add(add(e[last - 1], e[last]), e[last]);
    }
}

/// The samples of one channel.
struct Plane<'a> {
    samples: &'a mut [i32],
    stride: usize,
    w: usize,
    h: usize,
}

/// Decodes the channel, with the header if the tree needs the weighted
/// predictor, from a stream without LZ77. Returns `false` before it reads
/// anything if the tree or the channel does not suit this loop, or if there is
/// no memory for its tables. The caller's loops need less.
#[expect(
    clippy::too_many_arguments,
    reason = "Reader, tree, and channel storage of the calling channel loops"
)]
pub(super) fn decode_channel(
    br: &mut BitReader<'_>,
    reader: &mut ANSSymbolReader<'_>,
    tree: &[FlatDecisionNode],
    wp: Option<&weighted::Header>,
    samples: &mut [i32],
    stride: usize,
    w: usize,
    h: usize,
) -> bool {
    if w < MIN_WIDTH {
        return false;
    }
    // Finding a leaf costs about as much as decoding a few samples, and filling
    // a word less than decoding one, so the sets pay off within the channel.
    let max_leaves = LeafSets::<8>::MAX_LEAVES.min(w * h / 16);
    let Some(leaves) = Leaves::new(tree, max_leaves) else {
        return false;
    };
    let plane = Plane {
        samples,
        stride,
        w,
        h,
    };
    match leaves.leaves().len() {
        0..=64 => decode_sized::<1>(br, reader, leaves, wp, plane),
        65..=128 => decode_sized::<2>(br, reader, leaves, wp, plane),
        129..=256 => decode_sized::<4>(br, reader, leaves, wp, plane),
        _ => decode_sized::<8>(br, reader, leaves, wp, plane),
    }
}

fn decode_sized<const W: usize>(
    br: &mut BitReader<'_>,
    reader: &mut ANSSymbolReader<'_>,
    leaves: Leaves,
    wp: Option<&weighted::Header>,
    plane: Plane<'_>,
) -> bool {
    // Only the channels that transforms store their parameters in are so wide.
    if plane.w > MAX_WORDS / W {
        return false;
    }
    let Some(sets) = LeafSets::<W>::new(leaves, MAX_WORDS.min(plane.w * plane.h)) else {
        return false;
    };
    let common = sets.is_common();
    let default = weighted::Header::default();
    let header = wp.unwrap_or(&default);
    match (wp.is_some(), common) {
        (true, true) => sets.decode::<true, true>(br, reader, header, plane),
        (true, false) => sets.decode::<true, false>(br, reader, header, plane),
        (false, true) => sets.decode::<false, true>(br, reader, header, plane),
        (false, false) => sets.decode::<false, false>(br, reader, header, plane),
    }
    .is_some()
}

impl<const W: usize> LeafSets<W> {
    /// The trees that encoders choose by default: gradient and weighted
    /// predictor, no offsets or multipliers, and at most `COMMON_LEFT` among
    /// the properties that read the left sample.
    fn is_common(&self) -> bool {
        self.leaves().iter().all(|l| {
            l.offset == 0
                && l.multiplier == 1
                && matches!(l.predictor, Predictor::GRADIENT | Predictor::WEIGHTED)
        }) && self
            .properties
            .iter()
            .all(|p| !reads_left(p.property) || COMMON_LEFT.contains(&p.property))
    }

    /// Intersects the leaves that the rows above admit for row `y` > 0.
    fn intersect_above(&self, top: &[i32], toptop: &[i32], y: usize, row: &mut [LeafSet<W>]) {
        fn each<const W: usize>(
            row: &mut [LeafSet<W>],
            p: &PropertyLeaves<W>,
            value: impl Fn(usize) -> i32,
        ) {
            for (x, set) in row.iter_mut().enumerate() {
                p.restrict(set, value(x));
            }
        }
        let last = row.len() - 1;
        let (top, toptop) = (&top[..=last], &toptop[..=last]);
        row.fill([!0; W]);
        for p in &self.properties {
            match p.property {
                2 => each(row, p, |_| y as i32),
                3 => each(row, p, |x| x as i32),
                4 => each(row, p, |x| top[x].wrapping_abs()),
                6 => each(row, p, |x| top[x]),
                11 => each(row, p, |x| top[x.max(1) - 1].wrapping_sub(top[x])),
                12 => each(row, p, |x| top[x].wrapping_sub(top[(x + 1).min(last)])),
                13 => each(row, p, |x| top[x].wrapping_sub(toptop[x])),
                _ => debug_assert!(reads_left(p.property)),
            }
        }
    }
}

/// Predicts the sample as the leaf asks for and adds the next residual.
#[inline(always)]
fn read_sample<const USES_WP: bool, const COMMON: bool>(
    br: &mut BitReader<'_>,
    reader: &mut ANSSymbolReader<'_>,
    leaf: &Leaf,
    v: &Neighbors,
    weighted: i64,
) -> i32 {
    let (guess, multiplier) = if COMMON {
        let gradient = i64::from(clamped_gradient(v.top, v.left, v.topleft));
        // Neighboring samples often switch between the two predictors.
        let guess = if USES_WP {
            select_unpredictable(leaf.predictor == Predictor::WEIGHTED, weighted, gradient)
        } else {
            gradient
        };
        (guess, 1)
    } else {
        let guess = predict_one(
            leaf.predictor,
            i64::from(v.left),
            i64::from(v.top),
            i64::from(v.toptop),
            i64::from(v.topleft),
            i64::from(v.topright),
            i64::from(v.leftleft),
            i64::from(v.toprightright),
            weighted,
        );
        (i64::from(leaf.offset) + guess, leaf.multiplier)
    };
    let residual = reader.read_hybrid_uint_clustered_inlined::<false>(leaf.context as usize, br);
    make_pixel(residual as u32 as u64, multiplier, guess)
}

impl<const W: usize> LeafSets<W> {
    /// `None` before it reads anything if there is no memory for the rows.
    fn decode<const USES_WP: bool, const COMMON: bool>(
        &self,
        br: &mut BitReader<'_>,
        reader: &mut ANSSymbolReader<'_>,
        wp_header: &weighted::Header,
        plane: Plane<'_>,
    ) -> Option<()> {
        let Plane {
            samples,
            stride,
            w,
            h,
        } = plane;
        assert!(w >= MIN_WIDTH);
        let any = PropertyLeaves::any()?;
        let [by_gradient, by_left_step, by_error] = COMMON_LEFT.map(|property| {
            let mut found = self.properties.iter().filter(|p| p.property == property);
            found.next().unwrap_or(&any)
        });
        let mut by_left = Vec::new();
        by_left.try_reserve_exact(self.properties.len()).ok()?;
        by_left.extend(self.properties.iter().filter(|p| reads_left(p.property)));
        let wp_width = if USES_WP { w } else { 0 };
        let mut wp = WeightedRows::new(wp_width)?;
        let mut above_sets = filled([!0; W], w)?;
        for y in 0..h {
            let (above, row) = samples.split_at_mut(y * stride);
            let row = &mut row[..w];
            let top = if y > 0 {
                &above[(y - 1) * stride..][..w]
            } else {
                &[]
            };
            let toptop = if y > 1 {
                &above[(y - 2) * stride..][..w]
            } else {
                top
            };
            if y > 0 {
                self.intersect_above(top, toptop, y, &mut above_sets);
                if USES_WP {
                    wp.next_row();
                }
            }
            let mut carry = Carry::default();
            // The first row has no samples above, so all of it is edge.
            let inner = if y > 0 { 2..w - 2 } else { w..w };
            for x in 0..inner.start {
                let v = Neighbors::at_edge(top, toptop, row, x, y);
                row[x] = self
                    .edge_sample::<USES_WP>(br, reader, wp_header, &mut wp, &mut carry, &v, x, y);
            }
            if y > 0 {
                let WeightedRows {
                    above,
                    current,
                    current_errors,
                    sums,
                    ..
                } = &mut wp;
                let (errors_above, sums) = (&above[..wp_width], &sums[..wp_width]);
                let errors = &mut current[..wp_width];
                let all_errors = &mut current_errors[..wp_width];
                let (top, toptop, sets) = (&top[..w], &toptop[..w], &above_sets[..w]);
                let mut leftleft = row[0];
                let mut left = row[1];
                for x in 2..w - 2 {
                    let v = Neighbors {
                        left,
                        leftleft,
                        top: top[x],
                        topleft: top[x - 1],
                        topright: top[x + 1],
                        toprightright: top[x + 2],
                        toptop: toptop[x],
                    };
                    let gradient = v.gradient();
                    let prediction = if USES_WP {
                        let near = NeighborErrors {
                            sums: add(sums[x], carry.recent_errors),
                            left: carry.error,
                            top: errors_above[x],
                            topleft: errors_above[x - 1],
                            topright: errors_above[x + 1],
                        };
                        v.weighted(wp_header, &near)
                    } else {
                        weighted::Prediction::default()
                    };
                    let mut admitted = sets[x];
                    if COMMON {
                        by_gradient.restrict(&mut admitted, gradient);
                        by_left_step.restrict(&mut admitted, left.wrapping_sub(v.topleft));
                        if USES_WP {
                            by_error.restrict(&mut admitted, prediction.property);
                        }
                    } else {
                        let values = v.left_properties(&carry, prediction.property);
                        for p in &by_left {
                            p.restrict(&mut admitted, values[p.property]);
                        }
                    }
                    let value = read_sample::<USES_WP, COMMON>(
                        br,
                        reader,
                        self.leaf(&admitted),
                        &v,
                        prediction.guess(),
                    );
                    row[x] = value;
                    (leftleft, left) = (left, value);
                    carry.gradient = gradient;
                    if USES_WP {
                        let (error, predictor_errors) = prediction.errors(i64::from(value));
                        errors[x] = error;
                        all_errors[x] = predictor_errors;
                        carry.push(error, predictor_errors);
                    }
                }
            }
            for x in inner.end..w {
                let v = Neighbors::at_edge(top, toptop, row, x, y);
                row[x] = self
                    .edge_sample::<USES_WP>(br, reader, wp_header, &mut wp, &mut carry, &v, x, y);
            }
        }
        Some(())
    }

    /// A sample with neighbors outside of the channel. It evaluates every
    /// property, because in the first row all of them read the left sample.
    #[expect(clippy::too_many_arguments, reason = "The state of the channel loop")]
    #[inline(never)]
    fn edge_sample<const USES_WP: bool>(
        &self,
        br: &mut BitReader<'_>,
        reader: &mut ANSSymbolReader<'_>,
        wp_header: &weighted::Header,
        wp: &mut WeightedRows,
        carry: &mut Carry,
        v: &Neighbors,
        x: usize,
        y: usize,
    ) -> i32 {
        let prediction = if USES_WP {
            let last = wp.above.len() - 1;
            let mut sums = add(wp.sums[x], carry.recent_errors);
            if x == last {
                sums = add(sums, carry.errors);
            }
            let near = NeighborErrors {
                sums,
                left: carry.error,
                top: wp.above[x],
                topleft: wp.above[x.max(1) - 1],
                topright: wp.above[(x + 1).min(last)],
            };
            v.weighted(wp_header, &near)
        } else {
            weighted::Prediction::default()
        };
        let left_properties = v.left_properties(carry, prediction.property);
        let mut admitted = [!0; W];
        for p in &self.properties {
            let value = match p.property {
                2 => y as i32,
                3 => x as i32,
                4 => v.top.wrapping_abs(),
                6 => v.top,
                11 => v.topleft.wrapping_sub(v.top),
                12 => v.top.wrapping_sub(v.topright),
                13 => v.top.wrapping_sub(v.toptop),
                left => left_properties[left],
            };
            p.restrict(&mut admitted, value);
        }
        let value =
            read_sample::<USES_WP, false>(br, reader, self.leaf(&admitted), v, prediction.guess());
        carry.gradient = v.gradient();
        if USES_WP {
            let (error, predictor_errors) = prediction.errors(i64::from(value));
            wp.current[x] = error;
            wp.current_errors[x] = predictor_errors;
            carry.push(error, predictor_errors);
        }
        value
    }
}

#[cfg(test)]
mod tests {
    use super::super::dec_ma::{PropertyDecisionNode as Node, Tree};
    use super::super::encoding::{TreeLut, decode_modular_channel_maans_impl, filter_tree};
    use super::super::leaf_sets::tests::{random, random_leaf, random_tree};
    use super::*;
    use crate::jxl::dec_ans::{ANSCode, decode_histograms};
    use crate::jxl::enc_ans::{EntropyEncodingData, Token, build_and_encode_histograms};
    use crate::jxl::enc_ans_params::{HistogramParams, LZ77Method};
    use crate::jxl::enc_aux_out::LayerType;
    use crate::jxl::enc_bit_writer::BitWriter;
    use crate::jxl::memory_manager_internal::MemoryManagerPtr;
    use crate::jxl::modular::modular_image::Image;
    use std::alloc::{GlobalAlloc, Layout, System};
    use std::cell::Cell;

    /// Refuses one allocation of a thread that asks for it.
    struct Refusing;
    thread_local! {
        /// The number of allocations before the refused one.
        static UNTIL_REFUSAL: Cell<Option<usize>> = const { Cell::new(None) };
    }
    impl Refusing {
        fn refuses() -> bool {
            let refuses = UNTIL_REFUSAL.try_with(|until| {
                let left = until.get();
                until.set(left.and_then(|n| n.checked_sub(1)));
                left == Some(0)
            });
            refuses.unwrap_or(false)
        }
    }
    // SAFETY: Every block comes from `System` with the caller's layout and goes
    // back to it. A null pointer reports a refused request, which leaves the old
    // block of `realloc` as it was. The counter is a constant-initialized `Cell`
    // without a destructor, so using it does not allocate.
    unsafe impl GlobalAlloc for Refusing {
        unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
            if Self::refuses() {
                return std::ptr::null_mut();
            }
            // SAFETY: The caller's guarantees are those `System` needs.
            unsafe { System.alloc(layout) }
        }
        unsafe fn dealloc(&self, block: *mut u8, layout: Layout) {
            // SAFETY: As in `alloc`; the block is from `System`.
            unsafe { System.dealloc(block, layout) }
        }
        unsafe fn realloc(&self, block: *mut u8, layout: Layout, size: usize) -> *mut u8 {
            if Self::refuses() {
                return std::ptr::null_mut();
            }
            // SAFETY: As in `dealloc`.
            unsafe { System.realloc(block, layout, size) }
        }
    }
    #[global_allocator]
    static ALLOCATOR: Refusing = Refusing;

    #[test]
    fn the_test_allocator_refuses_the_chosen_request() {
        let mut values = Vec::new();
        UNTIL_REFUSAL.set(Some(1));
        assert!(values.try_reserve_exact(3).is_ok());
        values.extend([1, 2, 3]);
        assert!(values.try_reserve_exact(1000).is_err());
        assert_eq!(UNTIL_REFUSAL.get(), None);
        assert_eq!(values, [1, 2, 3]);
        assert!(values.try_reserve_exact(1000).is_ok());
        assert_eq!(values, [1, 2, 3]);
    }

    /// One leaf for each value of the gradient from `leaves` down.
    fn chain_tree(leaves: i32, seed: &mut u32) -> Tree {
        let mut tree = vec![random_leaf(seed)];
        for value in (1..leaves).rev() {
            let last = tree.len() - 1;
            tree[last] = Node::split(9, value, last as i32 + 1, last as i32 + 2);
            tree.extend([random_leaf(seed), random_leaf(seed)]);
        }
        for (i, leaf) in tree.iter_mut().filter(|n| n.property == -1).enumerate() {
            leaf.lchild = i as u32;
        }
        tree
    }

    /// A code with residuals of up to `bits` bits for each of the contexts.
    fn code(contexts: usize, force_huffman: bool, bits: i32, seed: &mut u32) -> (ANSCode, Vec<u8>) {
        let mut tokens = vec![Vec::new()];
        for context in 0..contexts as u32 {
            for _ in 0..200 {
                let magnitude = random(seed) % 9;
                let value = (random(seed) as u32) << 16 | random(seed) as u32;
                // Different ranges, so that not all contexts share one code.
                let shift = 32 - bits + magnitude + 3 * (context % 3) as i32;
                tokens[0].push(Token::new(context, value >> shift.min(31)));
            }
        }
        let params = HistogramParams {
            force_huffman,
            lz77_method: LZ77Method::None,
            ..Default::default()
        };
        let mut writer = BitWriter::new();
        build_and_encode_histograms(
            &params,
            contexts,
            &mut tokens,
            &mut EntropyEncodingData::default(),
            Some(&mut writer),
            LayerType::ModularGlobal,
            None,
        )
        .unwrap();
        writer
            .with_max_bits(
                8,
                LayerType::ModularGlobal,
                None,
                |w, _| {
                    w.zero_pad_to_byte();
                    Ok(())
                },
                false,
            )
            .unwrap();
        let mut br = BitReader::new(writer.get_span());
        let (mut code, mut map) = (ANSCode::default(), Vec::new());
        decode_histograms(
            MemoryManagerPtr::NATIVE,
            &mut br,
            contexts,
            &mut code,
            &mut map,
            false,
        )
        .unwrap();
        br.close().unwrap();
        (code, map)
    }

    /// The channel and the number of bits that `decode` reads for it.
    fn decoded(
        (code, _): &(ANSCode, Vec<u8>),
        bytes: &[u8],
        (w, h): (usize, usize),
        decode: impl FnOnce(&mut BitReader<'_>, &mut ANSSymbolReader<'_>, &mut Image),
    ) -> (Vec<i32>, usize) {
        let mut image = Image::create(w, h, 32, 1).unwrap();
        let mut br = BitReader::new(bytes);
        let mut reader = ANSSymbolReader::create(code, &mut br, w).unwrap();
        decode(&mut br, &mut reader, &mut image);
        let bits = br.total_bits_consumed();
        br.close().unwrap();
        let rows = (0..h).flat_map(|y| image.channel[0].row(y)[..w].to_vec());
        (rows.collect(), bits)
    }

    /// Decodes with the loops of `encoding.rs`. Those for streams with LZ77
    /// walk the tree, and read other streams in the same way.
    fn decoded_by_tree<const USES_LZ77: bool>(
        code: &(ANSCode, Vec<u8>),
        bytes: &[u8],
        size: (usize, usize),
        tree: &Tree,
        header: &weighted::Header,
    ) -> (Vec<i32>, usize) {
        decoded(code, bytes, size, |br, reader, image| {
            decode_modular_channel_maans_impl::<USES_LZ77>(
                br,
                reader,
                &code.1,
                tree,
                header,
                0,
                20,
                &mut Box::new(TreeLut::default()),
                image,
                &mut 0,
                &mut 0,
            )
            .unwrap();
        })
    }

    fn random_bytes((w, h): (usize, usize), seed: &mut u32) -> Vec<u8> {
        (0..w * h * 8 + 64).map(|_| random(seed) as u8).collect()
    }

    /// Decodes random bits with this loop, with the loops that serve streams
    /// without LZ77, and with the tree-walking loops. Returns whether this
    /// loop accepts the tree.
    fn compare(
        tree: &Tree,
        size: (usize, usize),
        force_huffman: bool,
        bits: i32,
        seed: &mut u32,
    ) -> bool {
        let code = code(tree.len().div_ceil(2), force_huffman, bits, seed);
        let bytes = random_bytes(size, seed);
        let mut header = weighted::Header::default();
        weighted::predictor_mode(random(seed) % 5, &mut header);
        let expected = decoded_by_tree::<true>(&code, &bytes, size, tree, &header);
        let dispatched = decoded_by_tree::<false>(&code, &bytes, size, tree, &header);
        assert!(expected == dispatched, "{size:?}, {} nodes", tree.len());

        let mut wp = false;
        let mut flat = filter_tree(tree, &mut [0, 20], &mut 0, &mut wp, &mut false, &mut false);
        for node in flat.iter_mut().filter(|n| n.property0 == -1) {
            node.child_id = u32::from(code.1[node.child_id as usize]);
        }
        let mut accepted = false;
        let actual = decoded(&code, &bytes, size, |br, reader, image| {
            let plane = &mut image.channel[0].plane;
            let stride = plane.pixels_per_row() as usize;
            let samples = plane.pixels_mut().unwrap();
            let wp = wp.then_some(&header);
            accepted = decode_channel(br, reader, &flat, wp, samples, stride, size.0, size.1);
        });
        assert!(
            !accepted || expected == actual,
            "{size:?}, {} nodes",
            tree.len()
        );
        accepted
    }

    #[test]
    #[cfg_attr(miri, ignore = "too slow, and the loops are safe code")]
    fn channels_match_the_tree_walking_loops() {
        let all: Vec<i32> = (0..=15).collect();
        let gradient = |_: &mut u32| Node::leaf(Predictor::GRADIENT, 0, 1);
        let common = |seed: &mut u32| {
            let predictor = [Predictor::GRADIENT, Predictor::WEIGHTED][random(seed) as usize % 2];
            Node::leaf(predictor, 0, 1)
        };
        let (mut seed, mut stream_seed) = (1, 7);
        for (w, h, leaves) in [
            (9, 40, 4),
            (10, 60, 20),
            (300, 1, 10),
            (300, 2, 30),
            (64, 65, 60),
            (65, 64, 120),
            (100, 90, 250),
            (128, 128, 500),
        ] {
            for force_huffman in [false, true] {
                let mut check = |tree: Tree| {
                    for bits in [9, 16, 32] {
                        let seed = &mut stream_seed;
                        assert!(compare(&tree, (w, h), force_huffman, bits, seed));
                    }
                };
                check(random_tree(&all, leaves, 20, random_leaf, &mut seed));
                check(random_tree(&all, leaves, 20, common, &mut seed));
                check(random_tree(
                    &[9, 10, 11, 12, 15],
                    leaves,
                    20,
                    common,
                    &mut seed,
                ));
                check(random_tree(
                    &[2, 3, 4, 6, 9, 13],
                    leaves,
                    20,
                    gradient,
                    &mut seed,
                ));
                check(random_tree(&[5, 7, 8, 14], leaves, 20, gradient, &mut seed));
                check(vec![Node::leaf(Predictor::WEIGHTED, 0, 1)]);
                check(vec![Node::leaf(Predictor::AVERAGE4, 1, 2)]);
            }
        }
    }

    /// Without memory for its tables the loop reads nothing, so that the
    /// caller's loops can decode the channel.
    #[test]
    #[cfg_attr(miri, ignore = "too slow, and the loops are safe code")]
    fn a_refused_allocation_leaves_the_channel_to_the_other_loops() {
        let (size, mut seed) = ((100, 80), 13);
        let all: Vec<i32> = (0..=15).collect();
        // The number of reachable leaves decides the width of the sets.
        for (tree, reachable) in [
            (chain_tree(1, &mut seed), 1..=1),
            (random_tree(&all, 100, 20, random_leaf, &mut seed), 2..=64),
            (chain_tree(100, &mut seed), 65..=128),
            (chain_tree(200, &mut seed), 129..=256),
            (chain_tree(400, &mut seed), 257..=512),
        ] {
            let code = code(tree.len().div_ceil(2), false, 16, &mut seed);
            let bytes = random_bytes(size, &mut seed);
            let header = weighted::Header::default();
            let expected = decoded_by_tree::<true>(&code, &bytes, size, &tree, &header);
            let mut wp = false;
            let mut flat =
                filter_tree(&tree, &mut [0, 20], &mut 0, &mut wp, &mut false, &mut false);
            for node in flat.iter_mut().filter(|n| n.property0 == -1) {
                node.child_id = u32::from(code.1[node.child_id as usize]);
            }
            let leaves = Leaves::new(&flat, 512).unwrap().leaves().len();
            assert!(reachable.contains(&leaves), "{leaves} leaves");
            let wp = wp.then_some(&header);
            let mut refused = 0;
            loop {
                let mut accepted = false;
                let actual = decoded(&code, &bytes, size, |br, reader, image| {
                    let plane = &mut image.channel[0].plane;
                    let stride = plane.pixels_per_row() as usize;
                    let samples = plane.pixels_mut().unwrap();
                    let mut decode =
                        || decode_channel(br, reader, &flat, wp, samples, stride, size.0, size.1);
                    UNTIL_REFUSAL.set(Some(refused));
                    accepted = decode();
                    let reached = UNTIL_REFUSAL.replace(None).is_none();
                    assert_ne!(accepted, reached, "allocation {refused}");
                    assert!(accepted || decode());
                });
                assert!(actual == expected, "{leaves} leaves, allocation {refused}");
                if accepted {
                    break;
                }
                refused += 1;
            }
            assert!(refused >= 5, "{refused} allocations");
        }
    }

    /// The channels of transforms can be much wider than a group. This loop
    /// leaves them alone where its rows would take more than their limit.
    #[test]
    #[cfg_attr(miri, ignore = "too slow, and the loops are safe code")]
    fn very_wide_channels_match_the_tree_walking_loops() {
        let mut seed = 11;
        for (leaves, limit) in [(40, MAX_WORDS), (200, MAX_WORDS / 4)] {
            let tree = chain_tree(leaves, &mut seed);
            for (w, accepted) in [(limit, true), (limit + 1, false)] {
                let actual = compare(&tree, (w, 3), false, 16, &mut seed);
                assert_eq!(actual, accepted, "width {w}");
            }
        }
    }

    #[test]
    #[cfg_attr(miri, ignore = "too slow, and the loops are safe code")]
    fn channels_with_distant_splits_match_the_tree_walking_loops() {
        let mut seed = 3;
        for property in [5, 7, 9, 13, 15] {
            for (low, high) in [
                (i32::MIN, i32::MAX),
                (i32::MIN + 1, i32::MAX - 1),
                (-70_000, 70_000),
                (-9000, 9000),
            ] {
                let mut tree = vec![
                    Node::split(property, 0, 1, 2),
                    Node::split(property, high, 3, 4),
                    Node::split(property, low, 5, 6),
                ];
                for context in 0..4 {
                    let mut leaf = Node::leaf(Predictor::WEIGHTED, 0, 1);
                    leaf.lchild = context;
                    tree.push(leaf);
                }
                assert!(!compare(&tree, (70, 70), false, 32, &mut seed));
            }
        }
    }

    /// The table loop, as the original has it, clamps the property to -8192
    /// before it finds the leaf, so nothing reaches the leaf at the other side.
    #[test]
    #[cfg_attr(miri, ignore = "too slow, and the loops are safe code")]
    fn values_below_the_table_get_the_leaf_of_its_first_entry() {
        let (size, mut seed) = ((70, 70), 5);
        let leaf = |context| {
            let mut leaf = Node::leaf(Predictor::WEIGHTED, 0, 1);
            leaf.lchild = context;
            leaf
        };
        let trees = [
            vec![Node::split(15, -8193, 1, 2), leaf(0), leaf(1)],
            // The split in the second level of a flat node.
            vec![
                Node::split(15, -8000, 1, 2),
                leaf(0),
                Node::split(15, -8193, 3, 4),
                leaf(0),
                leaf(1),
            ],
        ];
        let code = code(2, false, 16, &mut seed);
        assert_ne!(code.1[0], code.1[1], "the leaves need different codes");
        let bytes = random_bytes(size, &mut seed);
        let header = weighted::Header::default();
        let first = decoded_by_tree::<false>(&code, &bytes, size, &vec![leaf(0)], &header);
        for tree in trees {
            let actual = decoded_by_tree::<false>(&code, &bytes, size, &tree, &header);
            assert!(actual == first);
            // The walk takes the other leaf, so the stream has such values.
            assert!(actual != decoded_by_tree::<true>(&code, &bytes, size, &tree, &header));
        }
    }
}
