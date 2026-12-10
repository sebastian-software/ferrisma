// Copyright (c) the JPEG XL Project Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license in LICENSE.

//! MA tree DOT graph formatting from `lib/jxl/modular/encoding/enc_debug_tree.{h,cc}`.
//!
//! `format_tree_dot` produces the exact Graphviz `.dot` text that upstream's
//! `PrintTree` writes to `<path>.dot`; `print_tree` writes that text to
//! `<path>.dot` without invoking external `dot` (`JXL_ENABLE_DOT` is off in
//! the pinned build).

use super::context_predict::NUM_NONREF_PROPERTIES;
use super::dec_ma::Tree;
use crate::jxl::modular::options::Predictor;
use std::fmt::Write as _;
use std::io;
use std::path::Path;

fn predictor_name(p: Predictor) -> &'static str {
    match p {
        Predictor::ZERO => "Zero",
        Predictor::LEFT => "Left",
        Predictor::TOP => "Top",
        Predictor::AVERAGE0 => "Avg0",
        Predictor::AVERAGE1 => "Avg1",
        Predictor::AVERAGE2 => "Avg2",
        Predictor::AVERAGE3 => "Avg3",
        Predictor::AVERAGE4 => "Avg4",
        Predictor::SELECT => "Sel",
        Predictor::GRADIENT => "Grd",
        Predictor::WEIGHTED => "Wgh",
        Predictor::TOP_LEFT => "TopL",
        Predictor::TOP_RIGHT => "TopR",
        Predictor::LEFT_LEFT => "LL",
        _ => "INVALID",
    }
}

fn property_name(i: usize) -> String {
    const _: () = assert!(NUM_NONREF_PROPERTIES == 16, "Update this function");
    match i {
        0 => "c".to_string(),
        1 => "g".to_string(),
        2 => "y".to_string(),
        3 => "x".to_string(),
        4 => "|N|".to_string(),
        5 => "|W|".to_string(),
        6 => "N".to_string(),
        7 => "W".to_string(),
        8 => "W-WW-NW+NWW".to_string(),
        9 => "W+N-NW".to_string(),
        10 => "W-NW".to_string(),
        11 => "NW-N".to_string(),
        12 => "N-NE".to_string(),
        13 => "N-NN".to_string(),
        14 => "W-WW".to_string(),
        15 => "WGH".to_string(),
        _ => format!("ch[{}]", 15i32.wrapping_sub(i as i32)),
    }
}

/// Formats `tree` as the Graphviz `.dot` text produced by upstream `PrintTree`.
pub fn format_tree_dot(tree: &Tree) -> String {
    let mut out = String::from("graph{\n");
    for (cur, node) in tree.iter().enumerate() {
        if node.property < 0 {
            let _ = writeln!(
                out,
                "n{:05} [label=\"{}{:+} (x{})\"];",
                cur,
                predictor_name(node.predictor),
                node.predictor_offset,
                node.multiplier,
            );
        } else {
            let _ = writeln!(
                out,
                "n{:05} [label=\"{}>{}\"];",
                cur,
                property_name(node.property as usize),
                node.splitval,
            );
            let _ = writeln!(out, "n{:05} -- n{:05};", cur, node.lchild);
            let _ = writeln!(out, "n{:05} -- n{:05};", cur, node.rchild);
        }
    }
    out.push_str("}\n");
    out
}

/// Source `PrintTree(const Tree& tree, const std::string& path)`: writes
/// `<path>.dot`.
pub fn print_tree(tree: &Tree, path: impl AsRef<Path>) -> io::Result<()> {
    let mut dot_path = path.as_ref().as_os_str().to_os_string();
    dot_path.push(".dot");
    std::fs::write(dot_path, format_tree_dot(tree))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::jxl::modular::encoding::dec_ma::PropertyDecisionNode;

    #[test]
    fn format_tree_dot_matches_upstream_syntax() {
        let tree = vec![
            PropertyDecisionNode::split(7, 12, 1, 2),
            PropertyDecisionNode::leaf(Predictor::GRADIENT, -3, 2),
            PropertyDecisionNode::split(18, 0, 3, 4),
            PropertyDecisionNode::leaf(Predictor::WEIGHTED, 0, 1),
            PropertyDecisionNode::leaf(Predictor::ZERO, 5, 1),
        ];
        let dot = format_tree_dot(&tree);
        assert_eq!(
            dot,
            concat!(
                "graph{\n",
                "n00000 [label=\"W>12\"];\n",
                "n00000 -- n00001;\n",
                "n00000 -- n00002;\n",
                "n00001 [label=\"Grd-3 (x2)\"];\n",
                "n00002 [label=\"ch[-3]>0\"];\n",
                "n00002 -- n00003;\n",
                "n00002 -- n00004;\n",
                "n00003 [label=\"Wgh+0 (x1)\"];\n",
                "n00004 [label=\"Zero+5 (x1)\"];\n",
                "}\n",
            )
        );
    }
}
