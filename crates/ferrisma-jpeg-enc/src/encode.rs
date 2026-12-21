#![allow(
    clippy::similar_names,
    reason = "JPEG chroma channels (cb/cr), block grid axes (x/y), and DC/AC tables have standard paired names"
)]

//! Streaming MCU-strip JPEG encoder supporting Baseline (`SOF0`) and
//! Progressive (`SOF2`) scans with 2-pass optimal canonical Huffman coding.

use crate::bitstream::BitWriter;
pub use crate::bitstream::{MAX_EXIF_PAYLOAD_BYTES, MAX_XMP_PAYLOAD_BYTES};
use crate::color::{
    extract_block_8x8, extract_block_420, extract_block_422, pad_row_edge, rgb_row_to_ycbcr,
    rgba_row_to_ycbcr_opaque,
};
use crate::dct::{fdct_8x8, quantize_zigzag};
use crate::error::Error;
use crate::huffman::{HuffmanTable, category_and_bits};
use crate::tables::{
    PROGRESSIVE_SCANS, ProgressiveScan, STD_CHROMA_QUANT, STD_LUMA_QUANT, scale_quant_table,
};

/// Chroma subsampling layout for JPEG encoding.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Subsampling {
    /// 4:2:0 (`2×2` chroma subsampling; default, universal compatibility and smallest files).
    #[default]
    Yuv420,
    /// 4:2:2 (`2×1` horizontal chroma subsampling).
    Yuv422,
    /// 4:4:4 (full-resolution chroma; sharpest text and UI edges).
    Yuv444,
}

impl Subsampling {
    /// Horizontal and vertical luma sampling factors `(h_y, v_y)`.
    #[must_use]
    pub const fn luma_factors(self) -> (u8, u8) {
        match self {
            Self::Yuv420 => (2, 2),
            Self::Yuv422 => (2, 1),
            Self::Yuv444 => (1, 1),
        }
    }
}

/// JPEG scan progression mode.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ScanMode {
    /// Baseline sequential DCT (`SOF0`) with 2-pass optimal Huffman tables
    /// (default for universal legacy, email, and PDF decoder compatibility).
    #[default]
    Baseline,
    /// Progressive DCT (`SOF2`) using a universal 10-scan script with 2-pass
    /// optimal Huffman tables per scan (~3–8% smaller than baseline).
    Progressive,
}

/// Configuration for [`StreamingEncoder`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EncoderConfig<'a> {
    /// Image width in pixels (`1..=65535`).
    pub width: u32,
    /// Image height in pixels (`1..=65535`).
    pub height: u32,
    /// IJG quality scale (`1..=100`, default `85`).
    pub quality: u8,
    /// Chroma subsampling layout (default `Yuv420`).
    pub subsampling: Subsampling,
    /// Baseline vs progressive scan mode (default `Baseline`).
    pub scan_mode: ScanMode,
    /// Optional ICC profile bytes written into chunked `APP2` `ICC_PROFILE\0` markers.
    pub icc_profile: Option<&'a [u8]>,
    /// Optional raw TIFF EXIF bytes (`II*\0` or `MM\0*`, without `Exif\0\0`)
    /// written into `APP1` (max 65,527 bytes).
    pub exif: Option<&'a [u8]>,
    /// Optional UTF-8 XMP XML packet written into `APP1` (max 65,502 bytes).
    pub xmp: Option<&'a [u8]>,
    /// Hard upper bound on encoded JPEG output bytes.
    pub max_output_bytes: usize,
}

/// Exact heap byte footprint of the quantized `i16` DCT block planes buffered
/// by [`StreamingEncoder`] for `width × height` and `subsampling`.
#[must_use]
pub fn quantized_block_bytes(width: u32, height: u32, subsampling: Subsampling) -> Option<usize> {
    if width == 0 || height == 0 || width > u32::from(u16::MAX) || height > u32::from(u16::MAX) {
        return None;
    }
    let (h_y, v_y) = subsampling.luma_factors();
    let mcu_w = usize::from(h_y) * 8;
    let mcu_h = usize::from(v_y) * 8;
    let mcu_cols = usize::try_from(width).ok()?.div_ceil(mcu_w);
    let mcu_rows = usize::try_from(height).ok()?.div_ceil(mcu_h);
    let y_blocks = mcu_cols
        .checked_mul(usize::from(h_y))?
        .checked_mul(mcu_rows)?
        .checked_mul(usize::from(v_y))?;
    let c_blocks = mcu_cols.checked_mul(mcu_rows)?.checked_mul(2)?;
    y_blocks
        .checked_add(c_blocks)?
        .checked_mul(size_of::<[i16; 64]>())
}

/// Streaming MCU-strip JPEG encoder.
///
/// Accepts scanlines row-by-row via [`Self::write_row_rgb`] or
/// [`Self::write_row_rgba`], converts each completed MCU strip (`8` or `16`
/// rows) immediately into quantized `i16` DCT blocks, and emits the 2-pass
/// optimal-Huffman Baseline or Progressive JPEG on [`Self::finish`].
pub struct StreamingEncoder {
    width: u16,
    height: u16,
    subsampling: Subsampling,
    scan_mode: ScanMode,
    luma_quant: [u8; 64],
    chroma_quant: [u8; 64],
    icc_profile: Option<Vec<u8>>,
    exif: Option<Vec<u8>>,
    xmp: Option<Vec<u8>>,
    max_output_bytes: usize,

    // Geometry in blocks/MCUs.
    mcu_cols: usize,
    mcu_rows: usize,
    y_blocks_x_grid: usize,
    y_blocks_x_active: usize,
    y_blocks_y_active: usize,
    c_blocks_x_active: usize,
    c_blocks_y_active: usize,
    padded_width: usize,
    strip_height: usize,

    // MCU-strip scratch planes (`strip_height * padded_width` bytes each).
    strip_y: Vec<u8>,
    strip_cb: Vec<u8>,
    strip_cr: Vec<u8>,
    strip_filled: usize,
    rows_written: usize,
    mcu_row_next: usize,

    // Quantized zigzag `i16` DCT blocks per component in 2D row-major grid order.
    blocks_y: Vec<[i16; 64]>,
    blocks_cb: Vec<[i16; 64]>,
    blocks_cr: Vec<[i16; 64]>,
}

impl StreamingEncoder {
    /// Construct a new streaming JPEG encoder, validating every option and
    /// reserving the quantized block storage upfront.
    ///
    /// # Errors
    /// Returns [`Error::InvalidOptions`] for invalid dimensions, quality, or
    /// metadata sizes, or [`Error::Allocation`] if buffer reservation fails.
    #[allow(
        clippy::too_many_lines,
        reason = "upfront validation and exact block/strip buffer reservation"
    )]
    pub fn new(config: EncoderConfig<'_>) -> Result<Self, Error> {
        if config.width == 0 || config.height == 0 {
            return Err(Error::InvalidOptions("JPEG dimensions must be nonzero"));
        }
        let width = u16::try_from(config.width)
            .map_err(|_| Error::InvalidOptions("JPEG width exceeds 65535"))?;
        let height = u16::try_from(config.height)
            .map_err(|_| Error::InvalidOptions("JPEG height exceeds 65535"))?;
        if config.quality == 0 || config.quality > 100 {
            return Err(Error::InvalidOptions("JPEG quality must be in 1..=100"));
        }
        if config.max_output_bytes == 0 {
            return Err(Error::InvalidOptions("max_output_bytes must be nonzero"));
        }
        if let Some(exif) = config.exif
            && exif.len() > MAX_EXIF_PAYLOAD_BYTES
        {
            return Err(Error::InvalidOptions(
                "EXIF payload exceeds JPEG APP1 65527-byte limit",
            ));
        }
        if let Some(xmp) = config.xmp
            && xmp.len() > MAX_XMP_PAYLOAD_BYTES
        {
            return Err(Error::InvalidOptions(
                "XMP payload exceeds JPEG APP1 65502-byte limit",
            ));
        }
        if let Some(icc) = config.icc_profile
            && icc.chunks(65_519).len() > 255
        {
            return Err(Error::InvalidOptions(
                "ICC profile exceeds 255 JPEG APP2 chunks",
            ));
        }

        let (h_y, v_y) = config.subsampling.luma_factors();
        let h_y_us = usize::from(h_y);
        let v_y_us = usize::from(v_y);
        let w = usize::from(width);
        let h = usize::from(height);
        let mcu_w = h_y_us * 8;
        let mcu_h = v_y_us * 8;
        let mcu_cols = w.div_ceil(mcu_w);
        let mcu_rows = h.div_ceil(mcu_h);
        let padded_width = mcu_cols * mcu_w;

        let y_blocks_x_grid = mcu_cols * h_y_us;
        let y_blocks_y_grid = mcu_rows * v_y_us;
        let y_blocks_total = y_blocks_x_grid
            .checked_mul(y_blocks_y_grid)
            .ok_or(Error::Allocation)?;
        let c_blocks_total = mcu_cols.checked_mul(mcu_rows).ok_or(Error::Allocation)?;

        // Active block counts for non-interleaved progressive scans (ITU-T.81 §A.2.3).
        let y_blocks_x_active = w.div_ceil(8);
        let y_blocks_y_active = h.div_ceil(8);
        let c_blocks_x_active = w.div_ceil(h_y_us).div_ceil(8);
        let c_blocks_y_active = h.div_ceil(v_y_us).div_ceil(8);

        let strip_pixels = padded_width.checked_mul(mcu_h).ok_or(Error::Allocation)?;

        let mut strip_y = Vec::new();
        let mut strip_cb = Vec::new();
        let mut strip_cr = Vec::new();
        let mut blocks_y = Vec::new();
        let mut blocks_cb = Vec::new();
        let mut blocks_cr = Vec::new();
        if strip_y.try_reserve_exact(strip_pixels).is_err()
            || strip_cb.try_reserve_exact(strip_pixels).is_err()
            || strip_cr.try_reserve_exact(strip_pixels).is_err()
            || blocks_y.try_reserve_exact(y_blocks_total).is_err()
            || blocks_cb.try_reserve_exact(c_blocks_total).is_err()
            || blocks_cr.try_reserve_exact(c_blocks_total).is_err()
        {
            return Err(Error::Allocation);
        }
        strip_y.resize(strip_pixels, 0);
        strip_cb.resize(strip_pixels, 128);
        strip_cr.resize(strip_pixels, 128);
        blocks_y.resize(y_blocks_total, [0i16; 64]);
        blocks_cb.resize(c_blocks_total, [0i16; 64]);
        blocks_cr.resize(c_blocks_total, [0i16; 64]);

        let copy_opt = |opt: Option<&[u8]>| -> Result<Option<Vec<u8>>, Error> {
            match opt.filter(|b| !b.is_empty()) {
                Some(slice) => {
                    let mut v = Vec::new();
                    if v.try_reserve_exact(slice.len()).is_err() {
                        return Err(Error::Allocation);
                    }
                    v.extend_from_slice(slice);
                    Ok(Some(v))
                }
                None => Ok(None),
            }
        };

        Ok(Self {
            width,
            height,
            subsampling: config.subsampling,
            scan_mode: config.scan_mode,
            luma_quant: scale_quant_table(&STD_LUMA_QUANT, config.quality),
            chroma_quant: scale_quant_table(&STD_CHROMA_QUANT, config.quality),
            icc_profile: copy_opt(config.icc_profile)?,
            exif: copy_opt(config.exif)?,
            xmp: copy_opt(config.xmp)?,
            max_output_bytes: config.max_output_bytes,
            mcu_cols,
            mcu_rows,
            y_blocks_x_grid,
            y_blocks_x_active,
            y_blocks_y_active,
            c_blocks_x_active,
            c_blocks_y_active,
            padded_width,
            strip_height: mcu_h,
            strip_y,
            strip_cb,
            strip_cr,
            strip_filled: 0,
            rows_written: 0,
            mcu_row_next: 0,
            blocks_y,
            blocks_cb,
            blocks_cr,
        })
    }

    /// Write the next RGB24 scanline (`width * 3` bytes).
    ///
    /// # Errors
    /// Returns [`Error::InvalidOptions`] if the slice length does not match
    /// `width * 3` or all `height` scanlines were already written.
    pub fn write_row_rgb(&mut self, rgb: &[u8]) -> Result<(), Error> {
        let w = usize::from(self.width);
        if self.rows_written >= usize::from(self.height) {
            return Err(Error::InvalidOptions("too many scanlines written"));
        }
        if rgb.len() != w * 3 {
            return Err(Error::InvalidOptions("RGB row length mismatch"));
        }
        let off = self.strip_filled * self.padded_width;
        rgb_row_to_ycbcr(
            rgb,
            &mut self.strip_y[off..off + w],
            &mut self.strip_cb[off..off + w],
            &mut self.strip_cr[off..off + w],
        );
        self.finish_row(off, w);
        Ok(())
    }

    /// Write the next RGBA32 scanline (`width * 4` bytes), failing closed with
    /// [`Error::AlphaNotSupported`] if any pixel has `alpha < 255`.
    ///
    /// # Errors
    /// Returns [`Error::AlphaNotSupported`] on any non-opaque pixel, or
    /// [`Error::InvalidOptions`] on wrong row length or excess rows.
    pub fn write_row_rgba(&mut self, rgba: &[u8]) -> Result<(), Error> {
        let w = usize::from(self.width);
        if self.rows_written >= usize::from(self.height) {
            return Err(Error::InvalidOptions("too many scanlines written"));
        }
        if rgba.len() != w * 4 {
            return Err(Error::InvalidOptions("RGBA row length mismatch"));
        }
        let off = self.strip_filled * self.padded_width;
        let opaque = rgba_row_to_ycbcr_opaque(
            rgba,
            &mut self.strip_y[off..off + w],
            &mut self.strip_cb[off..off + w],
            &mut self.strip_cr[off..off + w],
        );
        if !opaque {
            return Err(Error::AlphaNotSupported);
        }
        self.finish_row(off, w);
        Ok(())
    }

    fn finish_row(&mut self, off: usize, w: usize) {
        if w < self.padded_width {
            pad_row_edge(&mut self.strip_y[off..off + self.padded_width], w);
            pad_row_edge(&mut self.strip_cb[off..off + self.padded_width], w);
            pad_row_edge(&mut self.strip_cr[off..off + self.padded_width], w);
        }
        self.strip_filled += 1;
        self.rows_written += 1;
        if self.strip_filled == self.strip_height {
            self.flush_strip();
        } else if self.rows_written == usize::from(self.height) {
            // Replicate the last row to fill the bottom partial MCU strip.
            let last_off = (self.strip_filled - 1) * self.padded_width;
            for r in self.strip_filled..self.strip_height {
                let dst_off = r * self.padded_width;
                self.strip_y
                    .copy_within(last_off..last_off + self.padded_width, dst_off);
                self.strip_cb
                    .copy_within(last_off..last_off + self.padded_width, dst_off);
                self.strip_cr
                    .copy_within(last_off..last_off + self.padded_width, dst_off);
            }
            self.flush_strip();
        }
    }

    fn flush_strip(&mut self) {
        let mcu_row = self.mcu_row_next;
        let stride = self.padded_width;
        let (h_y, v_y) = self.subsampling.luma_factors();
        let h_y = usize::from(h_y);
        let v_y = usize::from(v_y);

        for mcu_col in 0..self.mcu_cols {
            let x_px = mcu_col * h_y * 8;
            // Luma blocks within this MCU.
            for bv in 0..v_y {
                for bh in 0..h_y {
                    let block = extract_block_8x8(&self.strip_y, stride, bv * 8, x_px + bh * 8);
                    let dct = fdct_8x8(&block);
                    let qz = quantize_zigzag(&dct, &self.luma_quant);
                    let y_row = mcu_row * v_y + bv;
                    let y_col = mcu_col * h_y + bh;
                    self.blocks_y[y_row * self.y_blocks_x_grid + y_col] = qz;
                }
            }
            // Chroma blocks within this MCU.
            let (cb_block, cr_block) = match self.subsampling {
                Subsampling::Yuv420 => (
                    extract_block_420(&self.strip_cb, stride, x_px),
                    extract_block_420(&self.strip_cr, stride, x_px),
                ),
                Subsampling::Yuv422 => (
                    extract_block_422(&self.strip_cb, stride, x_px),
                    extract_block_422(&self.strip_cr, stride, x_px),
                ),
                Subsampling::Yuv444 => (
                    extract_block_8x8(&self.strip_cb, stride, 0, x_px),
                    extract_block_8x8(&self.strip_cr, stride, 0, x_px),
                ),
            };
            let idx = mcu_row * self.mcu_cols + mcu_col;
            self.blocks_cb[idx] = quantize_zigzag(&fdct_8x8(&cb_block), &self.chroma_quant);
            self.blocks_cr[idx] = quantize_zigzag(&fdct_8x8(&cr_block), &self.chroma_quant);
        }

        self.strip_filled = 0;
        self.mcu_row_next += 1;
    }

    /// Finalize encoding, build optimal Huffman tables, write the JPEG markers
    /// and scan data, and return the complete JPEG bitstream.
    ///
    /// # Errors
    /// Returns [`Error::IncompleteInput`] if fewer than `height` rows were
    /// written, [`Error::OutputLimit`] if `max_output_bytes` is exceeded, or
    /// [`Error::Allocation`] on memory exhaustion.
    pub fn finish(self) -> Result<Vec<u8>, Error> {
        if self.rows_written != usize::from(self.height) {
            return Err(Error::IncompleteInput);
        }
        debug_assert_eq!(self.mcu_row_next, self.mcu_rows);

        let est_cap = (usize::from(self.width) * usize::from(self.height) / 4).max(4096);
        let mut writer = BitWriter::with_capacity(est_cap, self.max_output_bytes)?;

        writer.write_soi()?;
        writer.write_jfif_app0()?;
        if let Some(exif) = self.exif.as_deref() {
            writer.write_exif_app1(exif)?;
        }
        if let Some(xmp) = self.xmp.as_deref() {
            writer.write_xmp_app1(xmp)?;
        }
        if let Some(icc) = self.icc_profile.as_deref() {
            writer.write_icc_app2(icc)?;
        }
        writer.write_dqt(&self.luma_quant, &self.chroma_quant)?;

        let (h_y, v_y) = self.subsampling.luma_factors();
        let progressive = self.scan_mode == ScanMode::Progressive;
        writer.write_sof(progressive, self.width, self.height, h_y, v_y)?;

        if progressive {
            self.encode_progressive(&mut writer)?;
        } else {
            self.encode_baseline(&mut writer)?;
        }

        writer.write_eoi()?;
        Ok(writer.into_bytes())
    }

    fn encode_baseline(&self, writer: &mut BitWriter) -> Result<(), Error> {
        let (h_y, v_y) = self.subsampling.luma_factors();
        let h_y = usize::from(h_y);
        let v_y = usize::from(v_y);

        // Pass 1: gather symbol frequencies across all MCUs.
        let mut freq_dc_y = [0u64; 256];
        let mut freq_ac_y = [0u64; 256];
        let mut freq_dc_c = [0u64; 256];
        let mut freq_ac_c = [0u64; 256];
        let mut prev_dc = [0i32; 3];

        for mcu_row in 0..self.mcu_rows {
            for mcu_col in 0..self.mcu_cols {
                for bv in 0..v_y {
                    for bh in 0..h_y {
                        let b = &self.blocks_y
                            [(mcu_row * v_y + bv) * self.y_blocks_x_grid + (mcu_col * h_y + bh)];
                        count_baseline_block(b, &mut prev_dc[0], &mut freq_dc_y, &mut freq_ac_y);
                    }
                }
                let c_idx = mcu_row * self.mcu_cols + mcu_col;
                count_baseline_block(
                    &self.blocks_cb[c_idx],
                    &mut prev_dc[1],
                    &mut freq_dc_c,
                    &mut freq_ac_c,
                );
                count_baseline_block(
                    &self.blocks_cr[c_idx],
                    &mut prev_dc[2],
                    &mut freq_dc_c,
                    &mut freq_ac_c,
                );
            }
        }

        let dc_y = HuffmanTable::from_frequencies(&freq_dc_y);
        let ac_y = HuffmanTable::from_frequencies(&freq_ac_y);
        let dc_c = HuffmanTable::from_frequencies(&freq_dc_c);
        let ac_c = HuffmanTable::from_frequencies(&freq_ac_c);

        writer.write_dht(0, 0, &dc_y)?;
        writer.write_dht(1, 0, &ac_y)?;
        writer.write_dht(0, 1, &dc_c)?;
        writer.write_dht(1, 1, &ac_c)?;
        writer.write_sos(&[(1, 0, 0), (2, 1, 1), (3, 1, 1)], 0, 63, 0, 0)?;

        // Pass 2: emit baseline entropy-coded scan.
        prev_dc = [0i32; 3];
        for mcu_row in 0..self.mcu_rows {
            for mcu_col in 0..self.mcu_cols {
                for bv in 0..v_y {
                    for bh in 0..h_y {
                        let b = &self.blocks_y
                            [(mcu_row * v_y + bv) * self.y_blocks_x_grid + (mcu_col * h_y + bh)];
                        emit_baseline_block(writer, b, &mut prev_dc[0], &dc_y, &ac_y)?;
                    }
                }
                let c_idx = mcu_row * self.mcu_cols + mcu_col;
                emit_baseline_block(
                    writer,
                    &self.blocks_cb[c_idx],
                    &mut prev_dc[1],
                    &dc_c,
                    &ac_c,
                )?;
                emit_baseline_block(
                    writer,
                    &self.blocks_cr[c_idx],
                    &mut prev_dc[2],
                    &dc_c,
                    &ac_c,
                )?;
            }
        }
        writer.flush_bits()
    }

    fn encode_progressive(&self, writer: &mut BitWriter) -> Result<(), Error> {
        for scan in PROGRESSIVE_SCANS {
            if scan.ss == 0 && scan.se == 0 {
                if scan.ah == 0 {
                    self.encode_prog_dc_first(writer, scan)?;
                } else {
                    self.encode_prog_dc_refine(writer, scan)?;
                }
            } else if scan.ah == 0 {
                self.encode_prog_ac_first(writer, scan)?;
            } else {
                self.encode_prog_ac_refine(writer, scan)?;
            }
        }
        Ok(())
    }

    fn encode_prog_dc_first(
        &self,
        writer: &mut BitWriter,
        scan: ProgressiveScan,
    ) -> Result<(), Error> {
        let (h_y, v_y) = self.subsampling.luma_factors();
        let h_y = usize::from(h_y);
        let v_y = usize::from(v_y);
        let al = scan.al;

        let mut freq_dc_y = [0u64; 256];
        let mut freq_dc_c = [0u64; 256];
        let mut prev_dc = [0i32; 3];

        for mcu_row in 0..self.mcu_rows {
            for mcu_col in 0..self.mcu_cols {
                for bv in 0..v_y {
                    for bh in 0..h_y {
                        let val = i32::from(
                            self.blocks_y[(mcu_row * v_y + bv) * self.y_blocks_x_grid
                                + (mcu_col * h_y + bh)][0],
                        ) >> al;
                        let (cat, _) = category_and_bits(val - prev_dc[0]);
                        prev_dc[0] = val;
                        freq_dc_y[usize::from(cat)] += 1;
                    }
                }
                let c_idx = mcu_row * self.mcu_cols + mcu_col;
                let cb_val = i32::from(self.blocks_cb[c_idx][0]) >> al;
                let (cat_cb, _) = category_and_bits(cb_val - prev_dc[1]);
                prev_dc[1] = cb_val;
                freq_dc_c[usize::from(cat_cb)] += 1;

                let cr_val = i32::from(self.blocks_cr[c_idx][0]) >> al;
                let (cat_cr, _) = category_and_bits(cr_val - prev_dc[2]);
                prev_dc[2] = cr_val;
                freq_dc_c[usize::from(cat_cr)] += 1;
            }
        }

        let dc_y = HuffmanTable::from_frequencies(&freq_dc_y);
        let dc_c = HuffmanTable::from_frequencies(&freq_dc_c);
        writer.write_dht(0, 0, &dc_y)?;
        writer.write_dht(0, 1, &dc_c)?;
        writer.write_sos(&[(1, 0, 0), (2, 1, 0), (3, 1, 0)], 0, 0, 0, al)?;

        prev_dc = [0i32; 3];
        for mcu_row in 0..self.mcu_rows {
            for mcu_col in 0..self.mcu_cols {
                for bv in 0..v_y {
                    for bh in 0..h_y {
                        let val = i32::from(
                            self.blocks_y[(mcu_row * v_y + bv) * self.y_blocks_x_grid
                                + (mcu_col * h_y + bh)][0],
                        ) >> al;
                        let (cat, bits) = category_and_bits(val - prev_dc[0]);
                        prev_dc[0] = val;
                        emit_symbol(writer, &dc_y, cat)?;
                        writer.write_bits(bits, cat)?;
                    }
                }
                let c_idx = mcu_row * self.mcu_cols + mcu_col;
                let cb_val = i32::from(self.blocks_cb[c_idx][0]) >> al;
                let (cat_cb, bits_cb) = category_and_bits(cb_val - prev_dc[1]);
                prev_dc[1] = cb_val;
                emit_symbol(writer, &dc_c, cat_cb)?;
                writer.write_bits(bits_cb, cat_cb)?;

                let cr_val = i32::from(self.blocks_cr[c_idx][0]) >> al;
                let (cat_cr, bits_cr) = category_and_bits(cr_val - prev_dc[2]);
                prev_dc[2] = cr_val;
                emit_symbol(writer, &dc_c, cat_cr)?;
                writer.write_bits(bits_cr, cat_cr)?;
            }
        }
        writer.flush_bits()
    }

    fn encode_prog_dc_refine(
        &self,
        writer: &mut BitWriter,
        scan: ProgressiveScan,
    ) -> Result<(), Error> {
        let (h_y, v_y) = self.subsampling.luma_factors();
        let h_y = usize::from(h_y);
        let v_y = usize::from(v_y);
        let al = scan.al;

        writer.write_sos(&[(1, 0, 0), (2, 1, 0), (3, 1, 0)], 0, 0, scan.ah, al)?;
        for mcu_row in 0..self.mcu_rows {
            for mcu_col in 0..self.mcu_cols {
                for bv in 0..v_y {
                    for bh in 0..h_y {
                        let bit = u16::try_from(
                            (i32::from(
                                self.blocks_y[(mcu_row * v_y + bv) * self.y_blocks_x_grid
                                    + (mcu_col * h_y + bh)][0],
                            ) >> al)
                                & 1,
                        )
                        .unwrap_or(0);
                        writer.write_bits(bit, 1)?;
                    }
                }
                let c_idx = mcu_row * self.mcu_cols + mcu_col;
                let cb_bit =
                    u16::try_from((i32::from(self.blocks_cb[c_idx][0]) >> al) & 1).unwrap_or(0);
                writer.write_bits(cb_bit, 1)?;
                let cr_bit =
                    u16::try_from((i32::from(self.blocks_cr[c_idx][0]) >> al) & 1).unwrap_or(0);
                writer.write_bits(cr_bit, 1)?;
            }
        }
        writer.flush_bits()
    }

    fn component_grid(&self, comp: u8) -> (&[[i16; 64]], usize, usize, usize) {
        match comp {
            0 => (
                &self.blocks_y,
                self.y_blocks_x_grid,
                self.y_blocks_x_active,
                self.y_blocks_y_active,
            ),
            1 => (
                &self.blocks_cb,
                self.mcu_cols,
                self.c_blocks_x_active,
                self.c_blocks_y_active,
            ),
            _ => (
                &self.blocks_cr,
                self.mcu_cols,
                self.c_blocks_x_active,
                self.c_blocks_y_active,
            ),
        }
    }

    fn encode_prog_ac_first(
        &self,
        writer: &mut BitWriter,
        scan: ProgressiveScan,
    ) -> Result<(), Error> {
        let comp = scan.components[0];
        let (blocks, stride, bx, by) = self.component_grid(comp);
        let ss = usize::from(scan.ss);
        let se = usize::from(scan.se);
        let al = scan.al;

        // Pass 1: count AC frequencies.
        let mut freq = [0u64; 256];
        let mut eobrun: u32 = 0;
        for br in 0..by {
            for bc in 0..bx {
                let block = &blocks[br * stride + bc];
                let mut zero_run = 0u8;
                for &coeff in &block[ss..=se] {
                    let mag = i32::from(coeff.unsigned_abs() >> al);
                    if mag == 0 {
                        zero_run += 1;
                    } else {
                        if eobrun > 0 {
                            freq[usize::from(eob_symbol(eobrun))] += 1;
                            eobrun = 0;
                        }
                        while zero_run >= 16 {
                            freq[0xF0] += 1;
                            zero_run -= 16;
                        }
                        let val = if coeff < 0 { -mag } else { mag };
                        let (cat, _) = category_and_bits(val);
                        freq[usize::from((zero_run << 4) | cat)] += 1;
                        zero_run = 0;
                    }
                }
                if zero_run > 0 {
                    eobrun += 1;
                    if eobrun == 0x7FFF {
                        freq[usize::from(eob_symbol(eobrun))] += 1;
                        eobrun = 0;
                    }
                }
            }
        }
        if eobrun > 0 {
            freq[usize::from(eob_symbol(eobrun))] += 1;
        }

        let ac_table = HuffmanTable::from_frequencies(&freq);
        let th = u8::from(comp != 0);
        writer.write_dht(1, th, &ac_table)?;
        writer.write_sos(&[(comp + 1, 0, th)], scan.ss, scan.se, 0, al)?;

        // Pass 2: emit AC first scan.
        let mut eobrun: u32 = 0;
        for br in 0..by {
            for bc in 0..bx {
                let block = &blocks[br * stride + bc];
                let mut zero_run = 0u8;
                for &coeff in &block[ss..=se] {
                    let mag = i32::from(coeff.unsigned_abs() >> al);
                    if mag == 0 {
                        zero_run += 1;
                    } else {
                        if eobrun > 0 {
                            emit_eobrun(writer, &ac_table, eobrun)?;
                            eobrun = 0;
                        }
                        while zero_run >= 16 {
                            emit_symbol(writer, &ac_table, 0xF0)?;
                            zero_run -= 16;
                        }
                        let val = if coeff < 0 { -mag } else { mag };
                        let (cat, bits) = category_and_bits(val);
                        emit_symbol(writer, &ac_table, (zero_run << 4) | cat)?;
                        writer.write_bits(bits, cat)?;
                        zero_run = 0;
                    }
                }
                if zero_run > 0 {
                    eobrun += 1;
                    if eobrun == 0x7FFF {
                        emit_eobrun(writer, &ac_table, eobrun)?;
                        eobrun = 0;
                    }
                }
            }
        }
        if eobrun > 0 {
            emit_eobrun(writer, &ac_table, eobrun)?;
        }
        writer.flush_bits()
    }

    #[allow(
        clippy::too_many_lines,
        reason = "two-pass ITU-T.81 G.1.2.3 AC refinement scan with buffered correction bits"
    )]
    fn encode_prog_ac_refine(
        &self,
        writer: &mut BitWriter,
        scan: ProgressiveScan,
    ) -> Result<(), Error> {
        let comp = scan.components[0];
        let (blocks, stride, bx, by) = self.component_grid(comp);
        let ss = usize::from(scan.ss);
        let se = usize::from(scan.se);
        let al = scan.al;

        // Pass 1: count AC refinement symbols.
        let mut freq = [0u64; 256];
        let mut eobrun: u32 = 0;
        for br in 0..by {
            for bc in 0..bx {
                let block = &blocks[br * stride + bc];
                let eob_idx = last_newly_nonzero(block, ss, se, al);
                let mut r = 0u8;
                for (k, &coeff) in block.iter().enumerate().take(se + 1).skip(ss) {
                    let abs_s = coeff.unsigned_abs() >> al;
                    if k <= eob_idx {
                        if abs_s == 0 {
                            r += 1;
                            if r == 16 {
                                if eobrun > 0 {
                                    freq[usize::from(eob_symbol(eobrun))] += 1;
                                    eobrun = 0;
                                }
                                freq[0xF0] += 1;
                                r = 0;
                            }
                        } else if abs_s == 1 {
                            if eobrun > 0 {
                                freq[usize::from(eob_symbol(eobrun))] += 1;
                                eobrun = 0;
                            }
                            freq[usize::from((r << 4) | 1)] += 1;
                            r = 0;
                        }
                    }
                }
                if eob_idx < se {
                    eobrun += 1;
                    if eobrun == 0x7FFF {
                        freq[usize::from(eob_symbol(eobrun))] += 1;
                        eobrun = 0;
                    }
                }
            }
        }
        if eobrun > 0 {
            freq[usize::from(eob_symbol(eobrun))] += 1;
        }

        let ac_table = HuffmanTable::from_frequencies(&freq);
        let th = u8::from(comp != 0);
        writer.write_dht(1, th, &ac_table)?;
        writer.write_sos(&[(comp + 1, 0, th)], scan.ss, scan.se, scan.ah, al)?;

        // Pass 2: emit AC refinement scan with buffered correction bits.
        let mut eobrun: u32 = 0;
        let mut eob_corr: Vec<u8> = Vec::new();
        let mut block_corr = [0u8; 64];

        for br in 0..by {
            for bc in 0..bx {
                let block = &blocks[br * stride + bc];
                let eob_idx = last_newly_nonzero(block, ss, se, al);
                let mut r = 0u8;
                let mut block_corr_len = 0usize;

                for (k, &coeff) in block.iter().enumerate().take(se + 1).skip(ss) {
                    let abs_s = coeff.unsigned_abs() >> al;
                    if k <= eob_idx {
                        if abs_s > 1 {
                            block_corr[block_corr_len] = (abs_s & 1) as u8;
                            block_corr_len += 1;
                        } else if abs_s == 0 {
                            r += 1;
                            if r == 16 {
                                if eobrun > 0 {
                                    emit_eobrun_with_corr(
                                        writer,
                                        &ac_table,
                                        eobrun,
                                        &mut eob_corr,
                                    )?;
                                    eobrun = 0;
                                }
                                emit_symbol(writer, &ac_table, 0xF0)?;
                                for &bit in &block_corr[..block_corr_len] {
                                    writer.write_bits(u16::from(bit), 1)?;
                                }
                                block_corr_len = 0;
                                r = 0;
                            }
                        } else {
                            // `abs_s == 1`: newly non-zero.
                            if eobrun > 0 {
                                emit_eobrun_with_corr(writer, &ac_table, eobrun, &mut eob_corr)?;
                                eobrun = 0;
                            }
                            emit_symbol(writer, &ac_table, (r << 4) | 1)?;
                            let sign_bit = u16::from(coeff > 0);
                            writer.write_bits(sign_bit, 1)?;
                            for &bit in &block_corr[..block_corr_len] {
                                writer.write_bits(u16::from(bit), 1)?;
                            }
                            block_corr_len = 0;
                            r = 0;
                        }
                    } else if abs_s > 1 {
                        if eob_corr.try_reserve(1).is_err() {
                            return Err(Error::Allocation);
                        }
                        eob_corr.push((abs_s & 1) as u8);
                    }
                }

                if eob_idx < se {
                    eobrun += 1;
                    if eobrun == 0x7FFF {
                        emit_eobrun_with_corr(writer, &ac_table, eobrun, &mut eob_corr)?;
                        eobrun = 0;
                    }
                }
            }
        }
        if eobrun > 0 {
            emit_eobrun_with_corr(writer, &ac_table, eobrun, &mut eob_corr)?;
        }
        writer.flush_bits()
    }
}

#[inline]
fn last_newly_nonzero(block: &[i16; 64], ss: usize, se: usize, al: u8) -> usize {
    for k in (ss..=se).rev() {
        if (block[k].unsigned_abs() >> al) == 1 {
            return k;
        }
    }
    0
}

#[inline]
fn eob_symbol(eobrun: u32) -> u8 {
    debug_assert!((1..=0x7FFF).contains(&eobrun));
    #[allow(clippy::cast_possible_truncation)]
    let n = eobrun.ilog2() as u8;
    n << 4
}

#[inline]
fn emit_symbol(writer: &mut BitWriter, table: &HuffmanTable, sym: u8) -> Result<(), Error> {
    let idx = usize::from(sym);
    let len = table.sizes[idx];
    debug_assert!(len > 0, "symbol {sym:#04x} missing from Huffman table");
    writer.write_bits(table.codes[idx], len)
}

#[inline]
fn emit_eobrun(writer: &mut BitWriter, table: &HuffmanTable, eobrun: u32) -> Result<(), Error> {
    #[allow(clippy::cast_possible_truncation)]
    let n = eobrun.ilog2() as u8;
    emit_symbol(writer, table, n << 4)?;
    if n > 0 {
        #[allow(clippy::cast_possible_truncation)]
        writer.write_bits(eobrun as u16, n)?;
    }
    Ok(())
}

fn emit_eobrun_with_corr(
    writer: &mut BitWriter,
    table: &HuffmanTable,
    eobrun: u32,
    eob_corr: &mut Vec<u8>,
) -> Result<(), Error> {
    emit_eobrun(writer, table, eobrun)?;
    for &bit in eob_corr.iter() {
        writer.write_bits(u16::from(bit), 1)?;
    }
    eob_corr.clear();
    Ok(())
}

fn count_baseline_block(
    block: &[i16; 64],
    prev_dc: &mut i32,
    freq_dc: &mut [u64; 256],
    freq_ac: &mut [u64; 256],
) {
    let dc = i32::from(block[0]);
    let (dc_cat, _) = category_and_bits(dc - *prev_dc);
    *prev_dc = dc;
    freq_dc[usize::from(dc_cat)] += 1;

    let mut zero_run = 0u8;
    for &coeff in &block[1..64] {
        if coeff == 0 {
            zero_run += 1;
        } else {
            while zero_run >= 16 {
                freq_ac[0xF0] += 1;
                zero_run -= 16;
            }
            let (cat, _) = category_and_bits(i32::from(coeff));
            freq_ac[usize::from((zero_run << 4) | cat)] += 1;
            zero_run = 0;
        }
    }
    if zero_run > 0 {
        freq_ac[0x00] += 1;
    }
}

fn emit_baseline_block(
    writer: &mut BitWriter,
    block: &[i16; 64],
    prev_dc: &mut i32,
    dc_table: &HuffmanTable,
    ac_table: &HuffmanTable,
) -> Result<(), Error> {
    let dc = i32::from(block[0]);
    let (dc_cat, dc_bits) = category_and_bits(dc - *prev_dc);
    *prev_dc = dc;
    emit_symbol(writer, dc_table, dc_cat)?;
    writer.write_bits(dc_bits, dc_cat)?;

    let mut zero_run = 0u8;
    for &coeff in &block[1..64] {
        if coeff == 0 {
            zero_run += 1;
        } else {
            while zero_run >= 16 {
                emit_symbol(writer, ac_table, 0xF0)?;
                zero_run -= 16;
            }
            let (cat, bits) = category_and_bits(i32::from(coeff));
            emit_symbol(writer, ac_table, (zero_run << 4) | cat)?;
            writer.write_bits(bits, cat)?;
            zero_run = 0;
        }
    }
    if zero_run > 0 {
        emit_symbol(writer, ac_table, 0x00)?;
    }
    Ok(())
}
