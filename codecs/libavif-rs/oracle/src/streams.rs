//! Streams for dav1d: random ones from the encoder, and those of the original's tests.

use std::path::{Path, PathBuf};
use std::{env, fs};

use avif::safe::{self, AddImageFlags};

use crate::{av1::files, port, random_image, random_planes, Look, Random};

/// Options of libaom that add tools of AV1 to a stream
const OPTIONS: [(&str, &str); 17] = [
    ("film-grain-test", "1"),
    ("film-grain-test", "4"),
    ("film-grain-test", "9"),
    ("film-grain-test", "14"),
    ("tune-content", "screen"),
    ("aq-mode", "1"),
    ("aq-mode", "2"),
    ("deltaq-mode", "3"),
    ("enable-qm", "1"),
    ("enable-palette", "1"),
    ("enable-intrabc", "1"),
    ("reduced-tx-type-set", "1"),
    ("sb-size", "64"),
    ("sb-size", "128"),
    ("cdf-update-mode", "0"),
    ("frame-parallel", "1"),
    ("enable-tx64", "0"),
];

/// Random images as a stream, with one packet for each image.
pub fn random_stream(random: &mut Random) -> Vec<Vec<u8>> {
    let end = if random.once_in(6) { 300 } else { 90 };
    let size = (1 + random.below(end), 1 + random.below(end));
    let layers = if random.once_in(5) {
        1 + random.below(3)
    } else {
        0
    };
    let count = match layers {
        0 => random.pick(&[1, 1, 2, 3, 5, 9]),
        _ => layers + 1,
    };
    let mut first = Look {
        // The file has only the stream of the color.
        exif: None,
        xmp: None,
        light: (0, 0),
        premultiplied: false,
        ..random_image(random, size)
    };
    if first.format != 1 && first.cicp.2 == 0 {
        // The identity matrix is only for 4:4:4.
        first.cicp.2 = 1;
    }
    let mut planes = first.planes.clone();
    planes[3] = None;

    let mut encoder = safe::Encoder::new().unwrap();
    let speed = random.pick(&[4, 6, 7, 8, 9, 10]);
    let quality = random.pick(&[5, 30, 50, 60, 80, 95, 100]);
    encoder
        .set_speed(speed)
        .and_then(|encoder| {
            encoder.set_quality(quality)?;
            encoder.set_extra_layer_count(layers)?;
            encoder.set_tile_rows_log2(random.pick(&[0, 0, 0, 1, 2]))?;
            encoder.set_tile_cols_log2(random.pick(&[0, 0, 0, 1, 2]))
        })
        .unwrap();
    // libavif defaults to `AOM_TUNE_IQ` for lossy single-image and layered streams with a
    // non-identity matrix, which enables variance boost (`allintra_vis.c:1081` asserts 64x64 SBs
    // in debug builds). Skip `sb-size=128` for those streams.
    let uses_iq_default = quality != 100 && (count == 1 || layers > 0) && first.cicp.2 != 0;
    for _ in 0..random.below(4) {
        let (key, value) = random.pick(&OPTIONS);
        if uses_iq_default && key == "sb-size" && value == "128" {
            continue;
        }
        encoder.set_codec_specific_option(key, Some(value)).unwrap();
    }
    for index in 0..count {
        if index > 0 && random.once_in(3) {
            planes = random_planes(random, size, first.depth, first.format, false);
        } else {
            let distance = random.below(9) as usize;
            for plane in planes.iter_mut().flatten() {
                let distance = distance.min(plane.len());
                plane.rotate_right(distance);
            }
        }
        let image = port::image(&Look {
            planes: planes.clone(),
            ..first.clone()
        });
        let flags = if count == 1 {
            AddImageFlags::SINGLE
        } else {
            AddImageFlags::NONE
        };
        if encoder.add_image(&image, 1, flags).is_err() {
            // The options do not fit together.
            return Vec::new();
        }
    }
    let Ok(file) = encoder.finish() else {
        return Vec::new();
    };
    let stream = media_data(&file);
    files::section5(stream)
        .into_iter()
        .map(<[u8]>::to_vec)
        .collect()
}

/// The content of the box `mdat`, which is only a stream if the file has nothing else.
fn media_data(mut file: &[u8]) -> &[u8] {
    loop {
        let size = u32::from_be_bytes(file[..4].try_into().unwrap()) as usize;
        if &file[4..8] == b"mdat" {
            return &file[8..size];
        }
        file = &file[size..];
    }
}

/// Changes some bytes, or removes the end. No packet can be empty.
pub fn damage(random: &mut Random, packets: &mut [Vec<u8>]) {
    for _ in 0..1 + random.below(3) {
        let packet = random.below(packets.len() as u32) as usize;
        let packet = &mut packets[packet];
        // Most of the interesting parts are at the start.
        let end = random.pick(&[8, 40, usize::MAX]).min(packet.len());
        let position = random.below(end as u32) as usize;
        match random.below(5) {
            0 if position > 0 => packet.truncate(position),
            1 => packet[position] = random.bits() as u8,
            2 => {
                packet.insert(position, random.bits() as u8);
            }
            _ => packet[position] ^= 1 << random.below(8),
        }
    }
}

/// A file of the original's tests
pub struct File {
    pub name: String,
    path: PathBuf,
}

impl File {
    pub fn packets(&self) -> Vec<Vec<u8>> {
        let file = fs::read(&self.path).unwrap();
        let is_obu = self.path.extension().is_some_and(|name| name == "obu");
        let packets = match file[..] {
            // The files of the fuzzer do not always have the signature of IVF.
            _ if !is_obu => files::ivf(&file),
            // A temporal delimiter with its size, which is 0
            [0x12, 0, ..] => files::section5(&file),
            _ => files::annex_b(&file),
        };
        packets.into_iter().map(<[u8]>::to_vec).collect()
    }
}

/// The streams of the original's tests, which `tools/import_dav1d.py --fetch` downloads.
pub fn files() -> Vec<File> {
    fn walk(directory: &Path, root: &Path, files: &mut Vec<File>) {
        let entries = fs::read_dir(directory)
            .unwrap_or_else(|error| panic!("{}: {error}", directory.display()));
        for entry in entries {
            let path = entry.unwrap().path();
            let relative = path.strip_prefix(root).unwrap();
            let name = relative.to_str().unwrap().to_owned();
            if path.is_dir() {
                if !name.starts_with('.') {
                    walk(&path, root, files);
                }
            } else if name.ends_with(".ivf")
                || name.ends_with(".obu")
                || name.starts_with("oss-fuzz") && !name.ends_with("meson.build")
            {
                files.push(File { name, path });
            }
        }
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../build/deps/dav1d-test-data");
    let mut files = Vec::new();
    walk(&root, &root, &mut files);
    // The large ones first, so that all threads have something to do until the end.
    files.sort_by_cached_key(|file| {
        let size = fs::metadata(&file.path).unwrap().len();
        (std::cmp::Reverse(size), file.name.clone())
    });
    files
}
