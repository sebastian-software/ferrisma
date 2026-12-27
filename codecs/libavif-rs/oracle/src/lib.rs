//! Compares `ferrisma-libavif` with the original libavif, and `ferrisma-dav1d` with the original
//! dav1d.
//!
//! The ports are libraries for Rust, so the tests of the originals cannot call them. Instead,
//! these tests give the same random input to both, and everything that comes out must be the
//! same. The originals are built from the pinned sources in `upstream/`, see `build.rs`.
//!
//! `ORACLE_SCALE=20` runs twenty times as many cases, and `ORACLE_SEED` chooses others. A
//! failure names the case, and `ORACLE_CASE` runs only that one.

#![allow(non_camel_case_types)]

// It defines the encoder and one of the decoders for the original.
extern crate aom as _;

pub mod av1;
pub mod c;
pub mod original;
pub mod port;
pub mod streams;

use std::cell::Cell;
use std::panic::{catch_unwind, resume_unwind, AssertUnwindSafe};

use c::avifResult;

/// The samples of a plane without padding
pub type Plane = Vec<u16>;

/// Success, or the number of the error with its message
pub type Outcome = Result<(), (avifResult, Option<String>)>;

pub fn outcome(result: avifResult, message: Option<String>) -> Outcome {
    if result == 0 {
        Ok(())
    } else {
        Err((result, message))
    }
}

/// What can be seen of an image. The numbers are those of the C API.
#[derive(Clone, Debug, PartialEq)]
pub struct Look {
    pub size: (u32, u32),
    pub depth: u32,
    pub format: u32,
    pub range: u32,
    pub position: u32,
    pub cicp: (u16, u16, u16),
    pub light: (u16, u16),
    pub premultiplied: bool,
    pub transforms: u32,
    pub rotation: Option<u8>,
    pub mirror: Option<u8>,
    pub icc: Option<Vec<u8>>,
    pub exif: Option<Vec<u8>>,
    pub xmp: Option<Vec<u8>>,
    /// Y, U, V and alpha
    pub planes: [Option<Plane>; 4],
}

/// How many rows of a plane belong to the first `rows` rows of an image.
pub fn plane_rows(plane_height: u32, height: u32, rows: u32) -> u32 {
    if rows >= height {
        plane_height
    } else if plane_height < height {
        rows.div_ceil(2)
    } else {
        rows
    }
}

/// The same numbers on each run
pub struct Random(u64);

impl Random {
    pub fn new(case: u64) -> Self {
        Self(case)
    }

    pub fn bits(&mut self) -> u64 {
        // SplitMix64
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut value = self.0;
        value = (value ^ (value >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        value = (value ^ (value >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        value ^ (value >> 31)
    }

    /// A number below `end`
    pub fn below(&mut self, end: u32) -> u32 {
        (self.bits() % u64::from(end)) as u32
    }

    /// True once in `count` times
    pub fn once_in(&mut self, count: u32) -> bool {
        self.below(count) == 0
    }

    pub fn pick<T: Copy>(&mut self, values: &[T]) -> T {
        values[self.below(values.len() as u32) as usize]
    }

    pub fn bytes(&mut self, count: usize) -> Vec<u8> {
        (0..count).map(|_| self.bits() as u8).collect()
    }
}

/// Calls `test` with the random numbers of each case.
pub fn for_each_case(count: u64, test: impl Fn(&mut Random)) {
    let variable = |name| {
        std::env::var(name)
            .ok()
            .map(|value| value.parse::<u64>().unwrap())
    };
    let first = variable("ORACLE_SEED").unwrap_or(0) << 32;
    let cases = match variable("ORACLE_CASE") {
        Some(case) => case..case + 1,
        None => first..first + count * variable("ORACLE_SCALE").unwrap_or(1),
    };
    for case in cases {
        let run = || test(&mut Random(case));
        if let Err(panic) = catch_unwind(AssertUnwindSafe(run)) {
            eprintln!("This was ORACLE_CASE={case}.");
            resume_unwind(panic);
        }
    }
}

/// The random cases must reach what a test is about, and not end with the same error.
pub fn assert_often(what: &str, count: &Cell<u32>, minimum: u32) {
    let single = std::env::var_os("ORACLE_CASE").is_some();
    assert!(
        single || count.get() >= minimum,
        "only {} {what}",
        count.get()
    );
}

/// Random samples for an image, with alpha or without.
pub fn random_planes(
    random: &mut Random,
    size: (u32, u32),
    depth: u32,
    format: u32,
    alpha: bool,
) -> [Option<Plane>; 4] {
    let plane_size = |channel| {
        let (width, height) = size;
        match (channel, format) {
            (1 | 2, 4) => None,
            (1 | 2, 3) => Some((width.div_ceil(2), height.div_ceil(2))),
            (1 | 2, 2) => Some((width.div_ceil(2), height)),
            _ => Some((width, height)),
        }
    };
    [0, 1, 2, 3].map(|channel| {
        let size = plane_size(channel).filter(|_| channel != 3 || alpha)?;
        Some(random_plane(random, size, depth, channel == 3))
    })
}

/// A random image that can be encoded.
pub fn random_image(random: &mut Random, size: (u32, u32)) -> Look {
    let depth = random.pick(&[8, 8, 8, 10, 12]);
    let format = 1 + random.below(4);
    let alpha = random.once_in(3);
    let planes = random_planes(random, size, depth, format, alpha);
    // An identity matrix needs 4:4:4, which is only sometimes the case.
    let matrix = random.pick(&[0, 1, 1, 2, 5, 6, 6, 9]);
    let some_bytes = |random: &mut Random, start: &[u8]| {
        random.once_in(5).then(|| {
            let count = 1 + random.below(60) as usize;
            [start, &random.bytes(count)].concat()
        })
    };
    Look {
        size,
        depth,
        format,
        range: random.below(2),
        position: random.below(3),
        cicp: (
            random.pick(&[1, 2, 9, 12]),
            random.pick(&[1, 2, 13, 16]),
            matrix,
        ),
        light: if random.once_in(5) {
            (random.bits() as u16, random.bits() as u16)
        } else {
            (0, 0)
        },
        premultiplied: alpha && random.once_in(4),
        transforms: 0,
        rotation: None,
        mirror: None,
        icc: some_bytes(random, b"icc"),
        exif: random_exif(random),
        xmp: some_bytes(random, b"<x>"),
        planes,
    }
}

/// A header with an orientation that can be valid.
fn random_exif(random: &mut Random) -> Option<Vec<u8>> {
    random.once_in(4).then(|| {
        let mut exif = b"II*\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0".to_vec();
        exif.extend([random.below(10) as u8, 0, 0, 0, 0, 0, 0, 0]);
        exif
    })
}

/// A gradient with some noise. An alpha plane can be opaque.
fn random_plane(random: &mut Random, size: (u32, u32), depth: u32, alpha: bool) -> Plane {
    let (width, height) = size;
    let max = (1 << depth) - 1;
    if alpha && random.once_in(4) {
        return vec![max as u16; (width * height) as usize];
    }
    let start = random.below(max + 1);
    let (dx, dy) = (random.below(9), random.below(9));
    let noise = random.pick(&[1, 1, 4, 60, max + 1]);
    let mut samples = Vec::new();
    for y in 0..height {
        for x in 0..width {
            let sample = (start + x * dx + y * dy + random.below(noise)) % (2 * max + 1);
            samples.push(sample.min(2 * max - sample) as u16);
        }
    }
    samples
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_declarations_describe_the_original() {
        super::original::check_declarations();
    }

    #[test]
    fn both_sides_show_the_same_image() {
        super::for_each_case(50, |random| {
            let size = (1 + random.below(20), 1 + random.below(20));
            let look = super::random_image(random, size);
            let image = super::port::image(&look);
            let port = super::port::look(image.as_ref(), u32::MAX);
            let original = super::original::Image::new(&look);
            assert_eq!(original.look(), port);
            assert_eq!(original.is_opaque(), image.is_opaque());
            assert_eq!(port.planes, look.planes);
        });
    }
}
