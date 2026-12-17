//! The dav1d default against the libaom reference, on every AVIF file in the
//! repository (owner decision of 2026-11-22, the recorded exception to
//! ADR-0025 point 1: the 1.0 evidence for the dav1d default is bit identity
//! with the libaom reference and with stock dav1d; Argon conformance is a
//! follow-up). Each file is parsed with both decoders: the outcome must be
//! the same, a still image must decode to the same YUV and alpha planes and
//! to the same RGB samples. The corpus is every committed `.avif` file under
//! `codecs/libavif-rs/upstream/libavif` and `tests/fixtures`; nothing is
//! skipped, and the test asserts how many files decoded so a shrinking
//! corpus cannot pass silently.

use super::{Codec, Decoder, ImageInfo, ReadError, Samples, read};
use std::path::{Path, PathBuf};

const MAX_PIXELS: u64 = 100_000_000;

fn avif_files(directory: &Path, files: &mut Vec<PathBuf>) {
    let mut entries: Vec<_> = std::fs::read_dir(directory)
        .unwrap_or_else(|error| panic!("{}: {error}", directory.display()))
        .map(|entry| entry.unwrap().path())
        .collect();
    entries.sort();
    for path in entries {
        if path.is_dir() {
            avif_files(&path, files);
        } else if path
            .extension()
            .is_some_and(|extension| extension == "avif")
        {
            files.push(path);
        }
    }
}

pub(crate) fn corpus() -> Vec<PathBuf> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut files = Vec::new();
    for directory in ["codecs/libavif-rs/upstream/libavif", "tests/fixtures"] {
        avif_files(&root.join(directory), &mut files);
    }
    files
}

type DecodedPlanes = (u32, u32, u32, u32, Vec<Vec<u8>>);

/// Every plane of the decoded image as bytes, in Y, U, V, alpha order, with
/// the image's format and depth.
fn try_planes(bytes: &[u8], codec: Codec) -> Result<DecodedPlanes, ReadError> {
    try_planes_with(bytes, codec, 1)
}

/// [`try_planes`] with the decoder run on `threads` threads.
fn try_planes_with(bytes: &[u8], codec: Codec, threads: u32) -> Result<DecodedPlanes, ReadError> {
    let (mut decoder, _) = Decoder::parse_with(bytes, MAX_PIXELS, codec)?;
    decoder.set_threads(threads);
    let image = decoder.next_image()?;
    // SAFETY: `next_image` returned the decoder's non-null decoded image,
    // which stays valid until the decoder is dropped at the end of this
    // function; every plane pointer libavif sets covers `row_bytes` times
    // the plane's rows.
    unsafe {
        let image = &*image;
        let sample_bytes = if image.depth > 8 { 2 } else { 1 };
        let (shift_x, shift_y, chroma) = match image.yuvFormat {
            read::AVIF_PIXEL_FORMAT_YUV444 => (0, 0, true),
            read::AVIF_PIXEL_FORMAT_YUV422 => (1, 0, true),
            read::AVIF_PIXEL_FORMAT_YUV420 => (1, 1, true),
            read::AVIF_PIXEL_FORMAT_YUV400 => (0, 0, false),
            other => panic!("unexpected YUV format {other}"),
        };
        let plane = |data: *mut u8, row_bytes: u32, width: u32, height: u32| -> Vec<u8> {
            assert!(!data.is_null());
            let row = width as usize * sample_bytes;
            let mut out = Vec::with_capacity(row * height as usize);
            for y in 0..height as usize {
                out.extend_from_slice(std::slice::from_raw_parts(
                    data.add(y * row_bytes as usize),
                    row,
                ));
            }
            out
        };
        let mut planes = vec![plane(
            image.yuvPlanes[0],
            image.yuvRowBytes[0],
            image.width,
            image.height,
        )];
        if chroma {
            let width = (image.width + shift_x) >> shift_x;
            let height = (image.height + shift_y) >> shift_y;
            for index in 1..3 {
                planes.push(plane(
                    image.yuvPlanes[index],
                    image.yuvRowBytes[index],
                    width,
                    height,
                ));
            }
        }
        if !image.alphaPlane.is_null() {
            planes.push(plane(
                image.alphaPlane,
                image.alphaRowBytes,
                image.width,
                image.height,
            ));
        }
        Ok((
            image.width,
            image.height,
            image.depth,
            image.yuvFormat,
            planes,
        ))
    }
}

/// The reader's interleaved output at the source depth: 8-bit samples, or
/// 16-bit ones as native-endian bytes.
pub(crate) fn rgb(bytes: &[u8], codec: Codec) -> (ImageInfo, Vec<u8>) {
    rgb_with(bytes, codec, 1)
}

/// [`rgb`] with the decoder run on `threads` threads.
fn rgb_with(bytes: &[u8], codec: Codec, threads: u32) -> (ImageInfo, Vec<u8>) {
    let (mut decoder, info) = Decoder::parse_with(bytes, MAX_PIXELS, codec).unwrap();
    decoder.set_threads(threads);
    let samples = Samples::rgb(info.alpha);
    let count = info.width as usize * info.height as usize * samples.channels();
    let out = if info.depth == 8 {
        let mut out = vec![0_u8; count];
        decoder
            .decode_u8_samples(&mut out, info.width, info.height, samples)
            .unwrap();
        out
    } else {
        let mut out = vec![0_u16; count];
        decoder
            .decode_u16_samples(&mut out, info.width, info.height, samples)
            .unwrap();
        out.iter().flat_map(|sample| sample.to_ne_bytes()).collect()
    };
    (info, out)
}

#[test]
fn dav1d_and_libaom_decode_the_avif_corpus_identically() {
    let files = corpus();
    let mut decoded = 0;
    for path in &files {
        let name = path.display();
        let bytes = std::fs::read(path).unwrap();
        let dav1d = Decoder::parse_with(&bytes, MAX_PIXELS, Codec::Dav1d).map(|(_, info)| info);
        let libaom = Decoder::parse_with(&bytes, MAX_PIXELS, Codec::Libaom).map(|(_, info)| info);
        match (dav1d, libaom) {
            (Err(dav1d), Err(libaom)) => {
                assert_eq!(dav1d, libaom, "{name}: refusals differ");
                continue;
            }
            (Ok(dav1d), Ok(libaom)) => {
                assert_eq!(
                    format!("{dav1d:?}"),
                    format!("{libaom:?}"),
                    "{name}: parsed information differs"
                );
            }
            (dav1d, libaom) => panic!("{name}: dav1d {dav1d:?}, libaom {libaom:?}"),
        }
        let (
            (dav1d_width, dav1d_height, dav1d_depth, dav1d_format, dav1d_planes),
            (width, height, depth, format, libaom_planes),
        ) = match (
            try_planes(&bytes, Codec::Dav1d),
            try_planes(&bytes, Codec::Libaom),
        ) {
            (Err(dav1d), Err(libaom)) => {
                assert_eq!(dav1d, libaom, "{name}: decode refusals differ");
                continue;
            }
            (Ok(dav1d), Ok(libaom)) => (dav1d, libaom),
            (dav1d, libaom) => panic!("{name}: dav1d {dav1d:?}, libaom {libaom:?}"),
        };
        assert_eq!(
            (dav1d_width, dav1d_height, dav1d_depth, dav1d_format),
            (width, height, depth, format),
            "{name}: decoded image differs"
        );
        assert_eq!(
            dav1d_planes.len(),
            libaom_planes.len(),
            "{name}: plane count differs"
        );
        for (index, (dav1d, libaom)) in dav1d_planes.iter().zip(&libaom_planes).enumerate() {
            assert!(dav1d == libaom, "{name}: plane {index} differs");
        }
        let (_, dav1d_rgb) = rgb(&bytes, Codec::Dav1d);
        let (_, libaom_rgb) = rgb(&bytes, Codec::Libaom);
        assert!(dav1d_rgb == libaom_rgb, "{name}: RGB samples differ");
        decoded += 1;
    }
    eprintln!(
        "dav1d == libaom: {decoded} of {} files decoded identically, the rest refused alike",
        files.len()
    );
    // The committed corpus on 2026-11-22: 95 files, 81 of them still images
    // the reader decodes (the others are animations, malformed or
    // unsupported, and both decoders refuse them alike).
    assert!(files.len() >= 95, "corpus shrank: {} files", files.len());
    assert!(decoded >= 81, "only {decoded} files decoded");
}

/// The dav1d default decodes every file of the corpus to the same YUV and
/// alpha planes and the same RGB samples on 2, 3, 4 and 8 threads as on one
/// (owner decision of 2026-11-23: the engine's `threads` reach dav1d's
/// decode; libaom stays on one decode thread). libavif hands the thread
/// count to the codec of every item, so grid cells and alpha items run
/// threaded too. Like the codec test, nothing is skipped and the decoded
/// count is asserted.
#[test]
fn dav1d_threads_decode_the_avif_corpus_identically() {
    let files = corpus();
    let mut decoded = 0;
    for path in &files {
        let name = path.display();
        let bytes = std::fs::read(path).unwrap();
        if Decoder::parse_with(&bytes, MAX_PIXELS, Codec::Dav1d).is_err() {
            continue;
        }
        let Ok((_, _, _, _, single_planes)) = try_planes_with(&bytes, Codec::Dav1d, 1) else {
            for threads in [2, 3, 4, 8] {
                assert!(
                    try_planes_with(&bytes, Codec::Dav1d, threads).is_err(),
                    "{name}: threaded decode accepted what single-thread refused ({threads} threads)"
                );
            }
            continue;
        };
        let (_, single_rgb) = rgb_with(&bytes, Codec::Dav1d, 1);
        for threads in [2, 3, 4, 8] {
            let (_, _, _, _, threaded) = try_planes_with(&bytes, Codec::Dav1d, threads).unwrap();
            assert!(
                threaded == single_planes,
                "{name}: planes differ on {threads} threads"
            );
            let (_, threaded) = rgb_with(&bytes, Codec::Dav1d, threads);
            assert!(
                threaded == single_rgb,
                "{name}: RGB samples differ on {threads} threads"
            );
        }
        decoded += 1;
    }
    eprintln!(
        "dav1d threads: {decoded} of {} files decoded identically on 1, 2, 3, 4 and 8 threads",
        files.len()
    );
    assert!(files.len() >= 95, "corpus shrank: {} files", files.len());
    assert!(decoded >= 81, "only {decoded} files decoded");
}

/// SHA-256 (FIPS 180-4) of `data`, via `ferrisma-testkit`.
fn sha256(data: &[u8]) -> String {
    ferrisma_testkit::digest::sha256_hex(data)
}

#[test]
fn sha256_matches_the_standard_vectors() {
    assert_eq!(
        sha256(b""),
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
    assert_eq!(
        sha256(b"abc"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    assert_eq!(
        sha256(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
        "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
    );
}

/// The reader's output with the dav1d default, and with the libaom
/// reference, equals the pinned C libavif with portable C libaom on the
/// seven committed fixtures of the 2026-11-11 parity record
/// (`docs/benchmarks/M2-avif-input.md`, "Independent reference and output
/// contract"): the SHA-256 of the raw interleaved samples, 8-bit or
/// native-endian 16-bit, as the C consumer `tests/ports/avif_input_rgb.c`
/// wrote them. The hashes are that record's, never refreshed from the port;
/// its eighth case, a temporary photo, is not committed. 16-bit samples are
/// compared as little-endian bytes, as recorded on macOS ARM64.
#[test]
fn both_decoders_reproduce_the_pinned_c_oracle() {
    const LIBAVIF: &str = "codecs/libavif-rs/upstream/libavif/";
    const ANDROID: &str = "codecs/libavif-rs/upstream/libavif/android_jni/avifandroidjni/src/androidTest/assets/avif/";
    let cases = [
        (
            format!("{LIBAVIF}tests/data/io/kodim03_yuv420_8bpc.avif"),
            "87435c26f9b6604eb3c77e0a93b504f32e4673bc651cf19e038650e24ee02b03",
        ),
        (
            format!("{ANDROID}fox.profile1.10bpc.yuv444.avif"),
            "d05e2a4c1704fb16554adcd9ac2d93ce743838c87f1cc5513170fb3171c7c885",
        ),
        (
            format!("{ANDROID}fox.profile2.12bpc.yuv444.avif"),
            "07ddf6e578be0854464c48e991e77b64883371f28966bc75a4d24441fd6aa69c",
        ),
        (
            format!("{LIBAVIF}tests/data/sofa_grid1x5_420.avif"),
            "dac5f75d9d5a530b989b75898bdff5558ef048a575e7a8a6d349d7a73c5d59b1",
        ),
        (
            format!("{LIBAVIF}tests/data/abc_color_irot_alpha_irot.avif"),
            "5102863ca73f618c60944e490aa3982e7a1afd6975f4d0edf12b40ac85c88f82",
        ),
        (
            format!("{LIBAVIF}tests/data/color_grid_alpha_nogrid.avif"),
            "816eeaa9e291fc6b7fa5bb2735e165de7de66bb5512cb15ab8f714b72ad2c77d",
        ),
        (
            format!("{LIBAVIF}tests/data/color_nogrid_alpha_nogrid_gainmap_grid.avif"),
            "5c86e460c3b35c3ec7c88a2ac863164b4b5a67fb8da85b04418fa8e68a40e262",
        ),
    ];
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    for (file, expected) in cases {
        let bytes = std::fs::read(root.join(&file)).unwrap();
        for codec in [Codec::Dav1d, Codec::Libaom] {
            let (info, mut samples) = rgb(&bytes, codec);
            if info.depth > 8 && cfg!(target_endian = "big") {
                for pair in samples.as_chunks_mut::<2>().0 {
                    pair.swap(0, 1);
                }
            }
            assert_eq!(sha256(&samples), expected, "{file} with {codec:?}");
        }
    }
}
