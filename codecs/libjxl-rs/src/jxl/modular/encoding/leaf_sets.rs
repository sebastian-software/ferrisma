// Copyright (c) the JPEG XL Project Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license in LICENSE.

//! Finds the leaf of an MA tree without walking the tree, which takes one hard
//! to predict exit branch and a chain of dependent loads per sample. Each value
//! of a property admits a set of leaves, and the sets that the properties of
//! one sample admit have exactly one leaf in common. No source counterpart;
//! `MATreeLookup` is the source lookup with the same results.

use super::context_predict::{FlatDecisionNode, NUM_NONREF_PROPERTIES};
use crate::jxl::modular::options::{NUM_STATIC_PROPERTIES, Predictor};
use std::hint::select_unpredictable;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct Leaf {
    pub context: u32,
    pub predictor: Predictor,
    pub offset: i32,
    pub multiplier: i32,
}

/// The property values that lead to one leaf: property `p` has to be in
/// `after[p] + 1..=upto[p]`.
#[derive(Clone, Copy)]
struct Region {
    after: [i64; NUM_NONREF_PROPERTIES],
    upto: [i64; NUM_NONREF_PROPERTIES],
}
impl Region {
    /// The part on one side of a split, unless that is empty.
    fn split(mut self, property: usize, value: i32, upper: bool) -> Option<Self> {
        let value = i64::from(value);
        if upper {
            self.after[property] = self.after[property].max(value);
        } else {
            self.upto[property] = self.upto[property].min(value);
        }
        (self.after[property] < self.upto[property]).then_some(self)
    }
}

/// The reachable leaves of a tree with the values that lead to them.
pub(super) struct Leaves {
    leaves: Vec<Leaf>,
    regions: Vec<Region>,
}
impl Leaves {
    /// Returns `None` if the tree reads other channels or has too many leaves,
    /// or if there is no memory for them.
    pub(super) fn new(tree: &[FlatDecisionNode], max_leaves: usize) -> Option<Self> {
        let mut result = Self {
            leaves: Vec::new(),
            regions: Vec::new(),
        };
        let everything = Region {
            after: [i64::MIN; NUM_NONREF_PROPERTIES],
            upto: [i64::MAX; NUM_NONREF_PROPERTIES],
        };
        let mut pending = filled((0, everything), 1)?;
        loop {
            // Every pending region is not empty, so it leads to a leaf.
            if result.leaves.len() + pending.len() > max_leaves {
                return None;
            }
            let Some((pos, region)) = pending.pop() else {
                return Some(result);
            };
            let node: &FlatDecisionNode = &tree[pos];
            if node.property0 < 0 {
                let leaf = Leaf {
                    context: node.child_id,
                    predictor: node.predictor(),
                    offset: node.predictor_offset(),
                    multiplier: node.multiplier(),
                };
                push(&mut result.leaves, leaf)?;
                push(&mut result.regions, region)?;
                continue;
            }
            let property0 = node.property0 as usize;
            if property0 >= NUM_NONREF_PROPERTIES {
                return None;
            }
            // The child order of `MATreeLookup`.
            for (i, upper) in [(0, true), (1, false)] {
                let Some(half) = region.split(property0, node.splitval0(), upper) else {
                    continue;
                };
                let property = node.properties()[i] as usize;
                let child = node.child_id as usize + 2 * i;
                if property < NUM_STATIC_PROPERTIES as usize {
                    // A leaf one level up fills both places.
                    push(&mut pending, (child, half))?;
                    continue;
                }
                if property >= NUM_NONREF_PROPERTIES {
                    return None;
                }
                for (j, upper) in [(0, true), (1, false)] {
                    if let Some(quarter) = half.split(property, node.splitvals()[i], upper) {
                        push(&mut pending, (child + j, quarter))?;
                    }
                }
            }
        }
    }
    pub(super) fn leaves(&self) -> &[Leaf] {
        &self.leaves
    }
}

/// `None` instead of an abort if there is no memory for the value.
fn push<T>(values: &mut Vec<T>, value: T) -> Option<()> {
    values.try_reserve(1).ok()?;
    values.push(value);
    Some(())
}
/// `None` instead of an abort if there is no memory for it.
pub(super) fn filled<T: Copy>(value: T, len: usize) -> Option<Vec<T>> {
    let mut values = Vec::new();
    values.try_reserve_exact(len).ok()?;
    values.resize(len, value);
    Some(values)
}

/// A set of up to `64 * W` leaves.
pub(super) type LeafSet<const W: usize> = [u64; W];

/// The leaves that the values of one property admit. Values up to `first`
/// share the first set, and values past the last set share that one.
pub(super) struct PropertyLeaves<const W: usize> {
    pub property: usize,
    first: i32,
    sets: Vec<LeafSet<W>>,
}
impl<const W: usize> PropertyLeaves<W> {
    /// Admits every leaf, whatever the value. `None` if there is no memory.
    pub(super) fn any() -> Option<Self> {
        Some(Self {
            property: 0,
            first: 0,
            sets: filled([!0; W], 1)?,
        })
    }
    /// Removes the leaves that `value` does not admit.
    #[inline(always)]
    pub(super) fn restrict(&self, admitted: &mut LeafSet<W>, value: i32) {
        let index = value.max(self.first).wrapping_sub(self.first) as u32 as usize;
        let set = &self.sets[index.min(self.sets.len() - 1)];
        for (word, set) in admitted.iter_mut().zip(set) {
            *word &= set;
        }
    }
}

pub(super) struct LeafSets<const W: usize> {
    leaves: Vec<Leaf>,
    pub properties: Vec<PropertyLeaves<W>>,
}
impl<const W: usize> LeafSets<W> {
    pub(super) const MAX_LEAVES: usize = 64 * W;

    /// Returns `None` if the splits are so far apart that the sets would take
    /// more than `max_words` words, or if there is no memory for them.
    pub(super) fn new(tree: Leaves, max_words: usize) -> Option<Self> {
        let Leaves { leaves, regions } = tree;
        assert!(!leaves.is_empty() && leaves.len() <= Self::MAX_LEAVES);
        let mut properties = Vec::new();
        let mut words = 0u64;
        for property in NUM_STATIC_PROPERTIES as usize..NUM_NONREF_PROPERTIES {
            let bounds = regions
                .iter()
                .map(|r| (r.after[property], r.upto[property]));
            let splits = bounds
                .clone()
                .flat_map(|(after, upto)| [after, upto])
                .filter(|&v| v != i64::MIN && v != i64::MAX);
            let (Some(first), Some(last)) = (splits.clone().min(), splits.max()) else {
                continue;
            };
            // Values first..=last + 1 cover both sides of every split. Their
            // number can exceed a 32-bit `usize` until it is checked.
            let len = (last - first) as u64 + 2;
            words += len * W as u64;
            if words > max_words as u64 {
                return None;
            }
            let len = len as usize;
            // Mark where each leaf starts and stops, then sweep over the marks.
            let mut sets = filled([0u64; W], len)?;
            for (i, (after, upto)) in bounds.enumerate() {
                let (word, bit) = (i / 64, 1 << (i % 64));
                let start = if after == i64::MIN {
                    0
                } else {
                    (after + 1 - first) as usize
                };
                sets[start][word] ^= bit;
                if upto != i64::MAX {
                    sets[(upto + 1 - first) as usize][word] ^= bit;
                }
            }
            let mut admitted = [0; W];
            for set in &mut sets {
                for (word, mark) in admitted.iter_mut().zip(set) {
                    *word ^= *mark;
                    *mark = *word;
                }
            }
            let leaves = PropertyLeaves {
                property,
                first: first as i32,
                sets,
            };
            push(&mut properties, leaves)?;
        }
        Some(Self { leaves, properties })
    }

    pub(super) fn leaves(&self) -> &[Leaf] {
        &self.leaves
    }

    /// The first admitted leaf.
    #[inline(always)]
    pub(super) fn leaf(&self, admitted: &LeafSet<W>) -> &Leaf {
        let mut index = 0;
        for (i, &word) in admitted.iter().enumerate().rev() {
            let candidate = 64 * i + word.trailing_zeros() as usize;
            index = select_unpredictable(word != 0, candidate, index);
        }
        &self.leaves[index]
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::super::context_predict::MATreeLookup;
    use super::super::dec_ma::{PropertyDecisionNode as Node, Tree};
    use super::super::encoding::filter_tree;
    use super::*;

    /// Random numbers from 0 to 65535 for test trees and samples.
    pub(in super::super) fn random(state: &mut u32) -> i32 {
        *state = state.wrapping_mul(1664525).wrapping_add(1013904223);
        (*state >> 16) as i32
    }

    /// A tree that splits on `properties`, with splits around zero and the
    /// index of each of its leaves as context.
    pub(in super::super) fn random_tree(
        properties: &[i32],
        num_leaves: usize,
        spread: i32,
        mut leaf: impl FnMut(&mut u32) -> Node,
        seed: &mut u32,
    ) -> Tree {
        let mut tree = vec![leaf(seed)];
        while tree.len() < 2 * num_leaves - 1 {
            let i = random(seed) as usize % tree.len();
            if tree[i].property == -1 {
                let property = properties[random(seed) as usize % properties.len()];
                let split = random(seed) % spread - spread / 2;
                tree[i] = Node::split(property, split, tree.len() as i32, -1);
                tree.extend([leaf(seed), leaf(seed)]);
            }
        }
        for (i, node) in tree.iter_mut().filter(|n| n.property == -1).enumerate() {
            node.lchild = i as u32;
        }
        tree
    }
    pub(in super::super) fn random_leaf(seed: &mut u32) -> Node {
        let predictor = Predictor(random(seed) as u32 % 14);
        Node::leaf(
            predictor,
            i64::from(random(seed) % 7 - 3),
            1 + random(seed) as u32 % 3,
        )
    }

    fn flatten(tree: &Tree) -> Vec<FlatDecisionNode> {
        let (mut wp, mut wp_only, mut gradient_only) = (false, false, false);
        filter_tree(
            tree,
            &mut [1, 20],
            &mut 0,
            &mut wp,
            &mut wp_only,
            &mut gradient_only,
        )
    }

    fn compare<const W: usize>(num_leaves: usize, spread: i32, seed: &mut u32) {
        let properties: Vec<i32> = (0..NUM_NONREF_PROPERTIES as i32).collect();
        let tree = flatten(&random_tree(
            &properties,
            num_leaves,
            spread,
            random_leaf,
            seed,
        ));
        let walk = MATreeLookup::new(&tree);
        let leaves = Leaves::new(&tree, LeafSets::<W>::MAX_LEAVES).unwrap();
        let sets = LeafSets::<W>::new(leaves, 1 << 20).unwrap();
        for i in 0..500 {
            let mut properties: Vec<i32> = (0..NUM_NONREF_PROPERTIES)
                .map(|_| random(seed) % (spread + 8) - spread / 2 - 4)
                .collect();
            if i % 8 == 0 {
                properties[2 + i / 8 % 14] = if i % 16 == 0 { i32::MIN } else { i32::MAX };
            }
            let mut admitted = [!0; W];
            for p in &sets.properties {
                p.restrict(&mut admitted, properties[p.property]);
            }
            if !sets.properties.is_empty() {
                let left: u32 = admitted.iter().map(|w| w.count_ones()).sum();
                assert_eq!(left, 1);
            }
            let leaf = sets.leaf(&admitted);
            let expected = walk.lookup(&properties);
            assert_eq!(leaf.context, expected.context);
            assert_eq!(leaf.predictor, expected.predictor);
            assert_eq!(leaf.offset, expected.offset);
            assert_eq!(leaf.multiplier, expected.multiplier);
        }
    }

    #[test]
    #[cfg_attr(miri, ignore = "too slow, and the lookup is safe code")]
    fn leaf_sets_select_the_leaf_of_the_tree_walk() {
        let mut seed = 1;
        for spread in [1, 2, 30, 250, 250, 250] {
            for num_leaves in [1, 2, 5, 64] {
                compare::<1>(num_leaves, spread, &mut seed);
            }
            compare::<2>(128, spread, &mut seed);
            compare::<4>(256, spread, &mut seed);
            compare::<8>(512, spread, &mut seed);
        }
    }

    #[test]
    fn unsuitable_trees_are_refused() {
        let tree = |property, low, high| {
            let leaf = Node::leaf(Predictor::ZERO, 0, 1);
            flatten(&vec![
                Node::split(property, 0, 1, 2),
                Node::split(property, high, 3, 4),
                Node::split(property, low, 5, 6),
                leaf,
                leaf,
                leaf,
                leaf,
            ])
        };
        let sets = |tree: Vec<_>| LeafSets::<1>::new(Leaves::new(&tree, 64)?, 4096);
        assert!(sets(tree(9, -5, 5)).is_some());
        assert!(sets(tree(9, -5000, 5000)).is_none());
        assert!(sets(tree(9, i32::MIN, i32::MAX)).is_none());
        assert!(sets(tree(9, i32::MIN, i32::MAX - 1)).is_none());
        assert!(sets(tree(16, -5, 5)).is_none());
        assert!(Leaves::new(&tree(9, -5, 5), 4).is_some());
        assert!(Leaves::new(&tree(9, -5, 5), 3).is_none());
        assert!(Leaves::new(&tree(9, -5, 5), 0).is_none());
    }
}
