// Copyright (c) the JPEG XL Project Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license in LICENSE.
// The gain map bundle API against the pinned original (tools/oracle/
// gain_map.cc), and the retained capture of the same requests that
// tests/gain_map.rs replays without the oracle.
use super::gain_map_protocol::{self as protocol, double, hex};
use super::{assert_parity, oracle_path, original_observations, program_observations};
use std::io::Write;
use std::process::{Command, Stdio};

pub(super) fn handles(kind: &str) -> bool {
    protocol::handles(kind)
}

pub(super) fn observe(kind: &str, args: &mut std::str::SplitWhitespace<'_>) -> String {
    protocol::observe(kind, args)
}

/// The metadata and the gain map of upstream's gain_map_test.cc.
const METADATA: &str = "placeholder gain map metadata, fill with actual example after (ISO \
                        21496-1) is finalized";
const GAIN_MAP: &str = "placeholder for an actual naked JPEG XL codestream";
/// The linear sRGB color encoding bundle of upstream's golden bundle.
const LINEAR_SRGB_BUNDLE: [u8; 3] = [0x50, 0xb4, 0x00];

// Enumerators of color_encoding.h.
const RGB: u32 = 0;
const GRAY: u32 = 1;
const XYB: u32 = 2;
const UNKNOWN_SPACE: u32 = 3;
const D65: u32 = 1;
const CUSTOM: u32 = 2;
const E: u32 = 10;
const DCI_WHITE: u32 = 11;
const SRGB_PRIMARIES: u32 = 1;
const BT2100: u32 = 9;
const P3: u32 = 11;
const BT709: u32 = 1;
const UNKNOWN_TRANSFER: u32 = 2;
const LINEAR: u32 = 8;
const SRGB: u32 = 13;
const PQ: u32 = 16;
const DCI: u32 = 17;
const HLG: u32 = 18;
const GAMMA: u32 = 65535;

/// A `JxlColorEncoding` as the protocol's fourteen tokens.
#[derive(Clone, Copy)]
struct Color {
    color_space: u32,
    white_point: u32,
    white_point_xy: [f64; 2],
    primaries: u32,
    red: [f64; 2],
    green: [f64; 2],
    blue: [f64; 2],
    transfer_function: u32,
    gamma: f64,
    rendering_intent: u32,
}

/// What JxlColorEncodingSetToLinearSRGB(color, false) stores, except that
/// the xy fields stay zero (the original ignores them for these enumerators).
const LINEAR_SRGB: Color = Color {
    color_space: RGB,
    white_point: D65,
    white_point_xy: [0.0; 2],
    primaries: SRGB_PRIMARIES,
    red: [0.0; 2],
    green: [0.0; 2],
    blue: [0.0; 2],
    transfer_function: LINEAR,
    gamma: 0.0,
    rendering_intent: 0,
};

impl Color {
    fn tokens(&self) -> String {
        let pair = |xy: [f64; 2]| format!("{} {}", double(xy[0]), double(xy[1]));
        format!(
            "{} {} {} {} {} {} {} {} {} {}",
            self.color_space,
            self.white_point,
            pair(self.white_point_xy),
            self.primaries,
            pair(self.red),
            pair(self.green),
            pair(self.blue),
            self.transfer_function,
            double(self.gamma),
            self.rendering_intent,
        )
    }
}

/// External color encodings: every enumerator that the original accepts,
/// custom white points and primaries, gamma, and values that it refuses.
/// Enumerators stay inside each C enumeration's value range and every
/// floating-point value is finite, so the original's conversions are defined.
fn colors() -> Vec<Color> {
    let base = Color {
        transfer_function: SRGB,
        rendering_intent: 1,
        ..LINEAR_SRGB
    };
    let mut colors = vec![LINEAR_SRGB, base];
    for color_space in [GRAY, XYB, UNKNOWN_SPACE] {
        colors.push(Color {
            color_space,
            ..base
        });
    }
    // Zero and three are in the enumerations' value ranges but name nothing.
    for white_point in [0, CUSTOM, 3, E, DCI_WHITE] {
        for white_point_xy in [
            [0.3127, 0.329],
            [0.345_67, 0.358_5],
            [-4.0, 4.0],
            [4.5, 0.3],
        ] {
            colors.push(Color {
                white_point,
                white_point_xy,
                ..base
            });
            if white_point != CUSTOM {
                break;
            }
        }
    }
    for primaries in [0, CUSTOM, 3, BT2100, P3] {
        for (red, green, blue) in [
            ([0.64, 0.33], [0.3, 0.6], [0.15, 0.06]),
            ([0.708, 0.292], [0.17, 0.797], [0.131, 0.046]),
            ([0.64, 0.33], [0.3, -4.000_001], [0.15, 0.06]),
            ([1.0, 0.0], [0.0, 1.0], [0.0, 0.0]),
        ] {
            colors.push(Color {
                primaries,
                red,
                green,
                blue,
                ..base
            });
            if primaries != CUSTOM {
                break;
            }
        }
    }
    for transfer_function in [0, BT709, UNKNOWN_TRANSFER, 3, LINEAR, PQ, DCI, HLG, 100] {
        colors.push(Color {
            transfer_function,
            ..base
        });
    }
    for gamma in [0.454_55, 1.0, 0.5, 0.000_001, 0.0, 1.5, -0.5] {
        colors.push(Color {
            transfer_function: GAMMA,
            gamma,
            ..base
        });
    }
    for rendering_intent in 0..4 {
        colors.push(Color {
            rendering_intent,
            ..base
        });
    }
    // A gray encoding with a custom white point, and one in which every
    // field takes its widest form.
    colors.push(Color {
        color_space: GRAY,
        white_point: CUSTOM,
        white_point_xy: [0.3, 0.31],
        transfer_function: GAMMA,
        gamma: 0.6,
        ..base
    });
    colors.push(Color {
        white_point: CUSTOM,
        white_point_xy: [3.999_999, -3.999_999],
        primaries: CUSTOM,
        red: [3.5, -3.5],
        green: [-2.25, 2.25],
        blue: [1.999_999, -1.999_999],
        transfer_function: GAMMA,
        gamma: 0.123_456_7,
        rendering_intent: 3,
        ..base
    });
    colors
}

struct WriteCase<'a> {
    null_bundle: bool,
    null_size: bool,
    null_written: bool,
    buffer_size: usize,
    version: u8,
    metadata: &'a str,
    has_color_encoding: i32,
    color: Color,
    icc: &'a str,
    gain_map: &'a str,
}

impl WriteCase<'_> {
    fn request(&self) -> String {
        format!(
            "gm-write {} {} {} {} {} {} {} {} {} {}",
            u8::from(self.null_bundle),
            u8::from(self.null_size),
            u8::from(self.null_written),
            self.buffer_size,
            self.version,
            self.metadata,
            self.has_color_encoding,
            self.color.tokens(),
            self.icc,
            self.gain_map,
        )
    }
}

/// The size of a bundle whose color encoding takes `color_encoding` bytes:
/// the sum that gain_map.h documents.
fn bundle_size(metadata: usize, color_encoding: usize, icc: usize, gain_map: usize) -> usize {
    1 + 2 + metadata + 1 + color_encoding + 4 + icc + gain_map
}

fn write_requests(compressed_icc: &str) -> Vec<String> {
    let metadata = hex(METADATA.as_bytes());
    let gain_map = hex(GAIN_MAP.as_bytes());
    let compressed_icc_size = compressed_icc.len() / 2;
    let mut requests = Vec::new();
    let small = WriteCase {
        null_bundle: false,
        null_size: false,
        null_written: false,
        buffer_size: 0,
        version: 0,
        metadata: "6d6574",
        has_color_encoding: 1,
        color: LINEAR_SRGB,
        icc: "6963637373",
        gain_map: "6a786c21",
    };

    // The four bundles of upstream's GainMapRoundtrip, with a buffer of the
    // size of upstream's golden bundle, one byte less and one byte more.
    for (has_color_encoding, icc) in [(1, "-"), (1, compressed_icc), (0, compressed_icc), (0, "-")]
    {
        let exact = bundle_size(
            METADATA.len(),
            if has_color_encoding == 1 {
                LINEAR_SRGB_BUNDLE.len()
            } else {
                0
            },
            if icc == "-" { 0 } else { compressed_icc_size },
            GAIN_MAP.len(),
        );
        for buffer_size in [exact, exact - 1, exact + 1] {
            requests.push(
                WriteCase {
                    buffer_size,
                    metadata: &metadata,
                    has_color_encoding,
                    icc,
                    gain_map: &gain_map,
                    ..small
                }
                .request(),
            );
        }
    }

    // Every buffer size from empty to past the end of a small bundle, with
    // and without a color encoding: each part that no longer fits, the exact
    // size, and a buffer that is too large.
    for has_color_encoding in [0, 1] {
        let exact = bundle_size(3, 3 * has_color_encoding as usize, 5, 4);
        for buffer_size in 0..=exact + 3 {
            requests.push(
                WriteCase {
                    buffer_size,
                    has_color_encoding,
                    ..small
                }
                .request(),
            );
        }
    }

    // Every color encoding at a size that fits each of them (at most 31
    // bytes), then at the exact size when it is the three-byte bundle.
    for color in colors() {
        for has_color_encoding in [1, 2, -1] {
            requests.push(
                WriteCase {
                    buffer_size: bundle_size(3, 31, 5, 4),
                    has_color_encoding,
                    color,
                    ..small
                }
                .request(),
            );
        }
        // Without the flag the color encoding is not looked at.
        requests.push(
            WriteCase {
                buffer_size: bundle_size(3, 0, 5, 4),
                has_color_encoding: 0,
                color,
                ..small
            }
            .request(),
        );
    }

    // Versions are written as given; empty parts.
    for version in [1, 2, 127, 128, 255] {
        requests.push(
            WriteCase {
                buffer_size: bundle_size(3, 3, 5, 4),
                version,
                ..small
            }
            .request(),
        );
    }
    for (metadata, icc, gain_map) in [
        ("-", "6963637373", "6a786c21"),
        ("6d6574", "-", "6a786c21"),
        ("6d6574", "6963637373", "-"),
        ("-", "-", "-"),
    ] {
        for has_color_encoding in [0, 1] {
            let exact = bundle_size(
                metadata.len() / 2,
                3 * has_color_encoding as usize,
                icc.len() / 2,
                gain_map.len() / 2,
            );
            for buffer_size in [exact, exact - 1, exact + 1] {
                requests.push(
                    WriteCase {
                        buffer_size,
                        metadata,
                        has_color_encoding,
                        icc,
                        gain_map,
                        ..small
                    }
                    .request(),
                );
            }
        }
    }

    // The largest declared sizes: the size is computed, and the write stops
    // at the first part that does not fit a small buffer.
    for (metadata, icc, gain_map) in [
        ("z65535", "6963637373", "6a786c21"),
        ("6d6574", "z4294967295", "6a786c21"),
        ("6d6574", "6963637373", "z4294967295"),
        ("z65535", "z4294967295", "z4294967295"),
    ] {
        for buffer_size in [0, 2, 3, 16, 64] {
            requests.push(
                WriteCase {
                    buffer_size,
                    metadata,
                    icc,
                    gain_map,
                    ..small
                }
                .request(),
            );
        }
    }

    // Null pointers: a null bundle fails both calls, a null bytes_written is
    // skipped, and bundle_size is not written when the color encoding is
    // refused first.
    let exact = bundle_size(3, 3, 5, 4);
    requests.push(
        WriteCase {
            null_bundle: true,
            buffer_size: exact,
            ..small
        }
        .request(),
    );
    requests.push(
        WriteCase {
            null_bundle: true,
            null_size: true,
            null_written: true,
            buffer_size: exact,
            ..small
        }
        .request(),
    );
    for buffer_size in [exact, exact - 1, exact + 1] {
        requests.push(
            WriteCase {
                null_written: true,
                buffer_size,
                ..small
            }
            .request(),
        );
    }
    requests.push(
        WriteCase {
            null_size: true,
            buffer_size: exact,
            color: Color {
                white_point: 0,
                ..LINEAR_SRGB
            },
            ..small
        }
        .request(),
    );
    requests
}

/// A serialized bundle, assembled as upstream's GoldenTestGainMap does.
fn bundle(
    version: u8,
    metadata: &[u8],
    color_encoding: &[u8],
    icc: &[u8],
    gain_map: &[u8],
) -> Vec<u8> {
    let mut bytes = vec![version];
    bytes.extend(u16::try_from(metadata.len()).unwrap().to_be_bytes());
    bytes.extend(metadata);
    bytes.push(u8::try_from(color_encoding.len()).unwrap());
    bytes.extend(color_encoding);
    bytes.extend(u32::try_from(icc.len()).unwrap().to_be_bytes());
    bytes.extend(icc);
    bytes.extend(gain_map);
    bytes
}

fn read_request(bytes: &[u8]) -> String {
    format!("gm-read 0 0 0 = {}", hex(bytes))
}

fn next(seed: &mut u64) -> u64 {
    *seed ^= *seed << 13;
    *seed ^= *seed >> 7;
    *seed ^= *seed << 17;
    *seed
}

fn read_requests(compressed_icc: &[u8]) -> Vec<String> {
    let mut requests = Vec::new();

    // Upstream's four golden bundles, whole and cut inside every part.
    for (has_color_encoding, has_icc) in
        [(true, false), (true, true), (false, true), (false, false)]
    {
        let golden = bundle(
            0,
            METADATA.as_bytes(),
            if has_color_encoding {
                &LINEAR_SRGB_BUNDLE
            } else {
                &[]
            },
            if has_icc { compressed_icc } else { &[] },
            GAIN_MAP.as_bytes(),
        );
        requests.push(read_request(&golden));
        let gain_map_start = golden.len() - GAIN_MAP.len();
        for cut in [
            1,
            2,
            3,
            40,
            3 + METADATA.len(),
            4 + METADATA.len(),
            6 + METADATA.len(),
            gain_map_start - 1,
            gain_map_start,
            golden.len() - 1,
        ] {
            requests.push(read_request(&golden[..cut]));
        }
    }

    // Every prefix of a small bundle with and without a color encoding, as a
    // shorter buffer and as a smaller size of the whole buffer.
    for color_encoding in [&LINEAR_SRGB_BUNDLE[..], &[]] {
        let small = bundle(0, b"met", color_encoding, b"iccss", b"jxl!");
        for size in 0..=small.len() {
            requests.push(read_request(&small[..size]));
            requests.push(format!("gm-read 0 0 0 {size} {}", hex(&small)));
        }
        // Null pointers. A null input fails whatever size comes with it.
        requests.push(format!("gm-read 1 0 0 = {}", hex(&small)));
        requests.push(format!("gm-read 0 1 0 = {}", hex(&small)));
        requests.push(format!("gm-read 0 1 0 0 {}", hex(&small)));
        requests.push(format!("gm-read 1 1 1 = {}", hex(&small)));
        requests.push(format!("gm-read 0 0 1 = {}", hex(&small)));
        requests.push(format!("gm-read 0 0 1 {} {}", small.len() - 5, hex(&small)));
    }

    // The version byte is reported, never checked.
    for version in [1, 2, 127, 128, 255] {
        requests.push(read_request(&bundle(
            version,
            b"met",
            &LINEAR_SRGB_BUNDLE,
            b"iccss",
            b"jxl!",
        )));
        requests.push(read_request(&bundle(version, b"", &[], b"", b"")));
    }

    // Declared sizes against the end of the buffer: the metadata size, the
    // color encoding size and the ICC size each one byte short, exact with
    // nothing after it, and at their maximum.
    let exact = bundle(0, b"met", &LINEAR_SRGB_BUNDLE, b"iccss", b"");
    requests.push(read_request(&exact));
    for (offset, width) in [(1, 2), (6, 1), (10, 4)] {
        for delta in [1u32, 2, 250] {
            let mut bytes = exact.clone();
            // Big-endian add, as far as the field's width allows.
            let mut carry = delta;
            for index in (offset..offset + width).rev() {
                let sum = u32::from(bytes[index]) + carry;
                bytes[index] = sum as u8;
                carry = sum >> 8;
            }
            requests.push(read_request(&bytes));
        }
        let mut bytes = exact.clone();
        bytes[offset..offset + width].fill(0xff);
        requests.push(read_request(&bytes));
        // The same field at its maximum with as many bytes after it as a
        // short buffer has.
        bytes.resize(bytes.len() + 300, 0x33);
        requests.push(read_request(&bytes));
    }
    // A metadata size that needs both bytes of its field.
    let metadata: Vec<u8> = (0..300u32).map(|i| (i * 7 + 3) as u8).collect();
    let long = bundle(9, &metadata, &LINEAR_SRGB_BUNDLE, b"iccss", b"jxl!");
    requests.push(read_request(&long));
    requests.push(read_request(&long[..long.len() - 15]));

    // Color encoding bundles. Every first byte, which holds all_default,
    // want_icc and the first selectors, before three zero bytes; some of
    // them alone; zero and all-ones bundles of several sizes; and seeded
    // random bundles of one to twelve bytes.
    for first in 0..=255u8 {
        requests.push(read_request(&bundle(0, b"", &[first, 0, 0, 0], b"", b"g")));
        if first % 16 == 1 {
            requests.push(read_request(&bundle(0, b"", &[first], b"", b"g")));
        }
    }
    for size in [1, 2, 3, 4, 5, 8, 16, 31, 32, 33, 64, 255] {
        requests.push(read_request(&bundle(0, b"", &vec![0; size], b"", b"g")));
        requests.push(read_request(&bundle(0, b"", &vec![0xff; size], b"", b"g")));
    }
    let mut seed = 0x6a68_676d_2026_1203;
    for _ in 0..100 {
        let size = 1 + (next(&mut seed) % 12) as usize;
        let color_encoding: Vec<u8> = (0..size).map(|_| next(&mut seed) as u8).collect();
        requests.push(read_request(&bundle(0, b"m", &color_encoding, b"i", b"g")));
    }
    // A color encoding that is cut off by the end of the buffer.
    let cut = bundle(0, b"", &LINEAR_SRGB_BUNDLE, b"", b"");
    requests.push(read_request(&cut[..cut.len() - 5]));
    requests.push(read_request(&cut[..cut.len() - 4]));

    // Seeded random buffers of up to 24 bytes.
    for _ in 0..80 {
        let size = (next(&mut seed) % 25) as usize;
        let bytes: Vec<u8> = (0..size).map(|_| next(&mut seed) as u8).collect();
        requests.push(read_request(&bytes));
    }

    // The rest of the buffer must fit the 32-bit gain_map_size: 2^32 - 1
    // bytes after the eight header bytes fit, 2^32 do not.
    requests.push("gm-read-huge 7".to_owned());
    requests.push("gm-read-huge 8".to_owned());
    requests
}

fn original_writes_absent_color_encoding(request: &str) -> bool {
    let fields: Vec<_> = request.split_ascii_whitespace().collect();
    let ["gm-write", "0", _, _, capacity, _, metadata, "0", ..] = fields.as_slice() else {
        return false;
    };
    let metadata_bytes = metadata
        .strip_prefix('z')
        .map_or_else(|| metadata.len() / 2, |size| size.parse::<usize>().unwrap());
    // The writer reaches the empty color span after the version, metadata
    // length and bytes, and color length have fit into the caller's buffer.
    capacity.parse::<usize>().unwrap() >= 4 + metadata_bytes
}

fn check_original_absent_color_boundary(request: &str) -> bool {
    let mut child = Command::new(oracle_path())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("start the instrumented original");
    writeln!(child.stdin.take().unwrap(), "{request}").expect("write the gain-map request");
    let output = child.wait_with_output().expect("wait for the original");
    let stderr = String::from_utf8_lossy(&output.stderr);
    let diagnosed = !output.status.success()
        && stderr.contains("gain_map.cc:135:34: runtime error: null pointer passed as argument 2, which is declared to never be null")
        && stderr.contains("SUMMARY: UndefinedBehaviorSanitizer: undefined-behavior ");
    if cfg!(target_os = "linux") || !output.status.success() {
        assert!(
            diagnosed,
            "unexpected gain-map source behavior: {request}\n{stderr}"
        );
    } else {
        assert!(
            stderr.is_empty(),
            "unexpected original diagnostic: {stderr}"
        );
        assert_eq!(String::from_utf8_lossy(&output.stdout).lines().count(), 1);
    }
    diagnosed
}

/// The whole corpus. Its first two lines are the struct layout and the
/// original's compression of the pinned test profile, as upstream's
/// GetCompressedIccTestProfile obtains it; the bundles that carry an ICC
/// profile are built from that answer.
fn corpus() -> (Vec<String>, Vec<Option<String>>) {
    let profile = std::fs::read(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/data/decode-test/scRGB-v2.icc"),
    )
    .unwrap();
    let mut requests = vec!["gm-layout".to_owned(), format!("gm-icc {}", hex(&profile))];
    let initial = original_observations(&requests);
    let compressed_icc = initial[1]
        .strip_prefix("ok=1 compressed=")
        .expect("the original compresses the test profile")
        .to_owned();
    let rest: Vec<String> = write_requests(&compressed_icc)
        .into_iter()
        .chain(read_requests(&protocol::unhex(&compressed_icc)))
        .collect();
    let mut original: Vec<_> = initial.into_iter().map(Some).collect();
    let instrumented =
        program_observations(&oracle_path(), &["patch-sanitizers".to_owned()])[0] == "1";
    if instrumented {
        let boundaries: Vec<_> = rest
            .iter()
            .map(|request| original_writes_absent_color_encoding(request))
            .collect();
        let defined: Vec<_> = rest
            .iter()
            .zip(&boundaries)
            .filter(|(_, boundary)| !*boundary)
            .map(|(request, _)| request.clone())
            .collect();
        let mut observations = original_observations(&defined).into_iter();
        let mut diagnosed = 0;
        for (request, boundary) in rest.iter().zip(&boundaries) {
            if *boundary {
                diagnosed += usize::from(check_original_absent_color_boundary(request));
                original.push(None);
            } else {
                original.push(Some(observations.next().unwrap()));
            }
        }
        let checked = boundaries.iter().filter(|&&boundary| boundary).count();
        assert_eq!(checked, 78);
        println!("Checked {checked} original undefined gain-map boundaries; {diagnosed} diagnosed");
    } else {
        original.extend(original_observations(&rest).into_iter().map(Some));
    }
    requests.extend(rest);
    (requests, original)
}

fn retained(name: &str) -> Vec<String> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/data")
        .join(name);
    std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("{}: {error}", path.display()))
        .lines()
        .map(str::to_owned)
        .collect()
}

/// `JXL_GAIN_MAP_CAPTURE=DIR` writes the requests and the original's answers
/// to a new directory DIR instead of comparing them with the retained
/// capture. The answers come from the original alone.
#[test]
fn gain_map_bundles_match_original_and_the_retained_capture() {
    let (requests, original) = corpus();
    if let Some(directory) = std::env::var_os("JXL_GAIN_MAP_CAPTURE") {
        let original: Vec<_> = original
            .into_iter()
            .collect::<Option<_>>()
            .expect("record retained observations with the ordinary original");
        for (request, cpp) in requests.iter().zip(&original) {
            if handles(request.split_whitespace().next().unwrap()) {
                assert_parity(request, &super::observe(request), cpp);
            }
        }
        let directory = std::path::PathBuf::from(directory);
        std::fs::create_dir(&directory).expect("the capture directory must be new");
        for (name, lines) in [
            ("gain-map.requests", &requests),
            ("gain-map.observations", &original),
        ] {
            std::fs::write(directory.join(name), lines.join("\n") + "\n").unwrap();
        }
        println!(
            "captured {} requests in {}",
            requests.len(),
            directory.display()
        );
        return;
    }
    // The retained capture is this corpus and these answers, line by line.
    let retained_requests = retained("gain-map.requests");
    let retained_observations = retained("gain-map.observations");
    assert_eq!(
        retained_requests.len(),
        requests.len(),
        "retained request count"
    );
    assert_eq!(
        retained_observations.len(),
        original.len(),
        "retained answer count"
    );
    let mut compared = 0;
    let mut historical = 0;
    for (index, (request, cpp)) in requests.iter().zip(&original).enumerate() {
        assert_eq!(
            &retained_requests[index], request,
            "retained request {index}"
        );
        if let Some(cpp) = cpp {
            assert_eq!(
                &retained_observations[index], cpp,
                "retained answer to request {index}: {request}"
            );
            if handles(request.split_whitespace().next().unwrap()) {
                assert_parity(request, &super::observe(request), cpp);
                compared += 1;
            }
        } else {
            // The retained ordinary observation still checks the Rust writer.
            // The instrumented original has no defined result for this call.
            assert_eq!(super::observe(request), retained_observations[index]);
            historical += 1;
        }
    }
    println!(
        "{compared} C++/Rust differential cases matched; {historical} Rust-only retained checks"
    );
}
