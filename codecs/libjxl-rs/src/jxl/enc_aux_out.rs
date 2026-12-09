// Copyright (c) the JPEG XL Project Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license in LICENSE.

//! Accounting, statistics storage, assimilation, layer names, and diagnostic
//! formatting from `lib/jxl/enc_aux_out.{h,cc}`.
//!
//! `format_summary` returns the formatted diagnostic report without forcing
//! `stdout` writes; upstream's compile-time `JXL_DEBUG_V_LEVEL` guard is left
//! to callers. Public `JxlEncoderCollectStats` API wiring is tracked in #106.

use std::fmt::Write as _;

/// Source `LayerName(LayerType)` from `lib/jxl/enc_aux_out.cc`.
pub const fn layer_name(layer: LayerType) -> &'static str {
    match layer {
        LayerType::Header => "Headers",
        LayerType::Toc => "TOC",
        LayerType::Dictionary => "Patches",
        LayerType::Splines => "Splines",
        LayerType::Noise => "Noise",
        LayerType::Quant => "Quantizer",
        LayerType::ModularTree => "ModularTree",
        LayerType::ModularGlobal => "ModularGlobal",
        LayerType::Dc => "DC",
        LayerType::ModularDcGroup => "ModularDcGroup",
        LayerType::ControlFields => "ControlFields",
        LayerType::Order => "CoeffOrder",
        LayerType::Ac => "ACHistograms",
        LayerType::AcTokens => "ACTokens",
        LayerType::ModularAcGroup => "ModularAcGroup",
    }
}

#[derive(Clone, Copy, Debug)]
#[repr(u8)]
pub enum LayerType {
    Header = 0,
    Toc,
    Dictionary,
    Splines,
    Noise,
    Quant,
    ModularTree,
    ModularGlobal,
    Dc,
    ModularDcGroup,
    ControlFields,
    Order,
    Ac,
    AcTokens,
    ModularAcGroup,
}

pub const NUM_IMAGE_LAYERS: usize = LayerType::ModularAcGroup as usize + 1;

#[derive(Clone, Copy, Default, Debug)]
pub struct LayerTotals {
    pub num_clustered_histograms: usize,
    pub extra_bits: usize,
    pub histogram_bits: usize,
    pub total_bits: usize,
    pub clustered_entropy: f64,
}
impl LayerTotals {
    pub fn assimilate(&mut self, victim: &Self) {
        self.num_clustered_histograms = self
            .num_clustered_histograms
            .wrapping_add(victim.num_clustered_histograms);
        self.histogram_bits = self.histogram_bits.wrapping_add(victim.histogram_bits);
        self.extra_bits = self.extra_bits.wrapping_add(victim.extra_bits);
        self.total_bits = self.total_bits.wrapping_add(victim.total_bits);
        self.clustered_entropy += victim.clustered_entropy;
    }

    /// Formatted counterpart of `AuxOut::LayerTotals::Print(num_inputs)` from
    /// `lib/jxl/enc_aux_out.cc`.
    pub fn format_summary(&self, num_inputs: usize) -> String {
        let mut out = String::new();
        let _ = write!(out, "{:10}", self.total_bits);
        if self.histogram_bits != 0 {
            let _ = write!(
                out,
                "   [c/i:{:6.2} | hst:{:8} | ex:{:8} | h+c+e:{:12.3}]",
                self.num_clustered_histograms as f64 / num_inputs as f64,
                self.histogram_bits >> 3,
                self.extra_bits >> 3,
                (self.histogram_bits as f64 + self.clustered_entropy + self.extra_bits as f64)
                    / 8.0,
            );
        }
        out.push('\n');
        out
    }
}

#[derive(Clone, Default, Debug)]
pub struct AuxOut {
    pub layers: [LayerTotals; NUM_IMAGE_LAYERS],
    pub num_blocks: usize,
    pub num_small_blocks: usize,
    pub num_dct4x8_blocks: usize,
    pub num_afv_blocks: usize,
    pub num_dct8_blocks: usize,
    pub num_dct8x16_blocks: usize,
    pub num_dct8x32_blocks: usize,
    pub num_dct16_blocks: usize,
    pub num_dct16x32_blocks: usize,
    pub num_dct32_blocks: usize,
    pub num_dct32x64_blocks: usize,
    pub num_dct64_blocks: usize,
    pub num_butteraugli_iters: i32,
}

impl AuxOut {
    pub fn assimilate(&mut self, victim: &Self) {
        for i in 0..NUM_IMAGE_LAYERS {
            self.layers[i].assimilate(&victim.layers[i]);
        }
        self.num_blocks = self.num_blocks.wrapping_add(victim.num_blocks);
        self.num_small_blocks = self.num_small_blocks.wrapping_add(victim.num_small_blocks);
        self.num_dct4x8_blocks = self
            .num_dct4x8_blocks
            .wrapping_add(victim.num_dct4x8_blocks);
        self.num_afv_blocks = self.num_afv_blocks.wrapping_add(victim.num_afv_blocks);
        self.num_dct8_blocks = self.num_dct8_blocks.wrapping_add(victim.num_dct8_blocks);
        self.num_dct8x16_blocks = self
            .num_dct8x16_blocks
            .wrapping_add(victim.num_dct8x16_blocks);
        self.num_dct8x32_blocks = self
            .num_dct8x32_blocks
            .wrapping_add(victim.num_dct8x32_blocks);
        self.num_dct16_blocks = self.num_dct16_blocks.wrapping_add(victim.num_dct16_blocks);
        self.num_dct16x32_blocks = self
            .num_dct16x32_blocks
            .wrapping_add(victim.num_dct16x32_blocks);
        self.num_dct32_blocks = self.num_dct32_blocks.wrapping_add(victim.num_dct32_blocks);
        self.num_dct32x64_blocks = self
            .num_dct32x64_blocks
            .wrapping_add(victim.num_dct32x64_blocks);
        self.num_dct64_blocks = self.num_dct64_blocks.wrapping_add(victim.num_dct64_blocks);
        self.num_butteraugli_iters = self
            .num_butteraugli_iters
            .checked_add(victim.num_butteraugli_iters)
            .expect("source signed statistic sum must be representable");
    }
    pub fn total_bits(&self) -> usize {
        let mut total: usize = 0;
        for layer in &self.layers {
            total = total.wrapping_add(layer.total_bits);
        }
        total
    }

    pub fn layer(&self, idx: LayerType) -> &LayerTotals {
        &self.layers[idx as usize]
    }

    pub fn layer_mut(&mut self, idx: LayerType) -> &mut LayerTotals {
        &mut self.layers[idx as usize]
    }

    /// Formatted counterpart of `AuxOut::Print(num_inputs)` from
    /// `lib/jxl/enc_aux_out.cc`.
    pub fn format_summary(&self, num_inputs: usize) -> String {
        if num_inputs == 0 {
            return String::new();
        }
        let mut all_layers = LayerTotals::default();
        for layer in &self.layers {
            all_layers.assimilate(layer);
        }
        let mut out = String::new();
        let _ = writeln!(
            out,
            "Average butteraugli iters: {:10.2}",
            f64::from(self.num_butteraugli_iters) / num_inputs as f64,
        );
        const ALL_LAYER_TYPES: [LayerType; NUM_IMAGE_LAYERS] = [
            LayerType::Header,
            LayerType::Toc,
            LayerType::Dictionary,
            LayerType::Splines,
            LayerType::Noise,
            LayerType::Quant,
            LayerType::ModularTree,
            LayerType::ModularGlobal,
            LayerType::Dc,
            LayerType::ModularDcGroup,
            LayerType::ControlFields,
            LayerType::Order,
            LayerType::Ac,
            LayerType::AcTokens,
            LayerType::ModularAcGroup,
        ];
        for l in ALL_LAYER_TYPES {
            let totals = self.layer(l);
            if totals.total_bits != 0 {
                let pct = 100.0 * totals.total_bits as f64 / all_layers.total_bits as f64;
                let _ = write!(out, "Total layer bits {:<10}\t{:10.6}%", layer_name(l), pct);
                out.push_str(&totals.format_summary(num_inputs));
            }
        }
        out.push_str("Total image size           ");
        out.push_str(&all_layers.format_summary(num_inputs));
        out
    }
}
