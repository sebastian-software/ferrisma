//! Regression tests for single-frame intra-frame multithreading (`threads > 1`).
//!
//! Exercises multi-tile (`tile_cols > 1`, `tile_rows > 1`) and multi-superblock-row
//! frames across `threads = 2, 4, 8` with deblocking, CDEF, super-resolution,
//! loop restoration, and delayed film grain, asserting bit-identical output against
//! `threads = 1` and verifying that the single-frame `needs_rescan` wakeup never
//! stalls or diverges.

use dav1d::{Decoder, InloopFilters, Picture, Settings};

const MULTITILE_8BPC_ALL_FILTERS_GRAIN: &[u8] =
    include_bytes!("data/multitile_8bpc_all_filters_grain.obu");
const MULTITILE_10BPC_SUPERRES_GRAIN: &[u8] =
    include_bytes!("data/multitile_10bpc_superres_grain.obu");
const MULTITILE_8BPC_NO_DEBLOCK_CDEF_LR: &[u8] =
    include_bytes!("data/multitile_8bpc_no_deblock_cdef_lr.obu");

fn decode_one(data: &[u8], settings: Settings) -> Picture {
    let mut decoder = Decoder::open(settings).unwrap();
    assert_eq!(decoder.send(data, 0), Ok(true));
    let picture = decoder
        .picture()
        .unwrap()
        .expect("expected decoded picture");
    assert!(decoder.picture().unwrap().is_none());
    assert!(decoder.drain().unwrap().is_none());
    picture
}

fn samples(picture: &Picture) -> Vec<u8> {
    let mut out = Vec::new();
    for plane in 0..3 {
        let height = picture.plane(plane).map_or(0, |p| p.height);
        for row in 0..height {
            out.extend_from_slice(picture.row(plane, row).unwrap());
        }
    }
    out
}

fn assert_mt_matches_single_thread(
    name: &str,
    data: &[u8],
    inloop_filters: InloopFilters,
    apply_grain: bool,
    iterations: usize,
) -> Picture {
    let baseline = decode_one(
        data,
        Settings {
            threads: 1,
            inloop_filters,
            apply_grain,
            ..Settings::default()
        },
    );
    let baseline_samples = samples(&baseline);

    for threads in [2, 4, 8] {
        let mut decoder = Decoder::open(Settings {
            threads,
            inloop_filters,
            apply_grain,
            ..Settings::default()
        })
        .unwrap();
        for iteration in 0..iterations {
            assert_eq!(decoder.send(data, iteration as i64), Ok(true));
            let picture = decoder
                .picture()
                .unwrap()
                .expect("expected immediate single-frame picture");
            assert_eq!(picture.timestamp(), iteration as i64);
            assert_eq!(
                picture.frame_header(),
                baseline.frame_header(),
                "{name} (threads={threads}, iter={iteration})"
            );
            assert_eq!(
                samples(&picture),
                baseline_samples,
                "{name} pixel mismatch (threads={threads}, iter={iteration}, grain={apply_grain})"
            );
            assert!(decoder.picture().unwrap().is_none());
        }
    }
    baseline
}

#[test]
fn multitile_8bpc_deblock_cdef_lr_and_grain_match_single_thread() {
    let pic = assert_mt_matches_single_thread(
        "8bpc_all_filters_grain",
        MULTITILE_8BPC_ALL_FILTERS_GRAIN,
        InloopFilters::ALL,
        true,
        8,
    );
    let seq = pic.sequence_header();
    let hdr = pic.frame_header();
    assert_eq!(pic.bit_depth(), 8);
    assert!(hdr.tiling.cols > 1, "expected tile_cols > 1");
    assert!(hdr.tiling.rows > 1, "expected tile_rows > 1");
    let sb_size = if seq.sb128 != 0 { 128 } else { 64 };
    assert!(
        pic.height().div_ceil(sb_size) >= 4,
        "expected multi-superblock-row frame"
    );
    assert!(
        hdr.loopfilter.level_y[0] != 0 || hdr.loopfilter.level_y[1] != 0,
        "expected deblocking enabled"
    );
    assert_ne!(seq.cdef, 0, "expected CDEF enabled");
    assert!(
        hdr.restoration.type_0.iter().any(|&t| t != 0),
        "expected loop restoration enabled"
    );
    assert_ne!(hdr.film_grain.present, 0, "expected film grain present");

    // Also verify without film grain so tile/filter output itself is checked directly.
    assert_mt_matches_single_thread(
        "8bpc_all_filters_no_grain",
        MULTITILE_8BPC_ALL_FILTERS_GRAIN,
        InloopFilters::ALL,
        false,
        4,
    );
}

#[test]
fn multitile_10bpc_superres_and_grain_match_single_thread() {
    let pic = assert_mt_matches_single_thread(
        "10bpc_superres_grain",
        MULTITILE_10BPC_SUPERRES_GRAIN,
        InloopFilters::ALL,
        true,
        8,
    );
    let seq = pic.sequence_header();
    let hdr = pic.frame_header();
    assert_eq!(pic.bit_depth(), 10);
    assert!(hdr.tiling.cols > 1, "expected tile_cols > 1");
    assert!(hdr.tiling.rows > 1, "expected tile_rows > 1");
    let sb_size = if seq.sb128 != 0 { 128 } else { 64 };
    assert!(
        pic.height().div_ceil(sb_size) >= 4,
        "expected multi-superblock-row frame"
    );
    assert_ne!(
        hdr.width[0], hdr.width[1],
        "expected super-resolution active"
    );
    assert!(
        hdr.loopfilter.level_y[0] != 0 || hdr.loopfilter.level_y[1] != 0,
        "expected deblocking enabled"
    );
    assert_ne!(seq.cdef, 0, "expected CDEF enabled");
    assert!(
        hdr.restoration.type_0.iter().any(|&t| t != 0),
        "expected loop restoration enabled"
    );
    assert_ne!(hdr.film_grain.present, 0, "expected film grain present");
}

#[test]
fn multitile_without_deblock_exercises_copy_lpf_and_cdef_rescan() {
    let pic = assert_mt_matches_single_thread(
        "8bpc_no_deblock_cdef_lr",
        MULTITILE_8BPC_NO_DEBLOCK_CDEF_LR,
        InloopFilters::ALL,
        true,
        12,
    );
    let seq = pic.sequence_header();
    let hdr = pic.frame_header();
    assert_eq!(pic.bit_depth(), 8);
    assert!(hdr.tiling.cols > 1, "expected tile_cols > 1");
    assert!(hdr.tiling.rows > 1, "expected tile_rows > 1");
    assert_eq!(
        hdr.loopfilter.level_y,
        [0, 0],
        "expected bitstream deblocking disabled to exercise copy_lpf_progress wakeup"
    );
    assert_ne!(seq.cdef, 0, "expected CDEF enabled");
    assert!(
        hdr.restoration.type_0.iter().any(|&t| t != 0),
        "expected loop restoration enabled"
    );
}
