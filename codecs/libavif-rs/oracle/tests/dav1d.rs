//! dav1d returns the same pictures, errors and messages as the original.
//!
//! `ORACLE_CPU_MASK=0` runs the port without SIMD, except for the symbol decoder, which needs a
//! build with `--cfg dav1d_portable`.
//!
//! The assembly of the original and its C code can return other samples for damaged streams,
//! because their coefficients can be too large. The port always does what the C code does
//! (ADR 0062). So these streams are not compared with the assembly.

use std::cell::Cell;
use std::num::NonZero;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering::Relaxed};
use std::sync::Once;
use std::thread;

use oracle::av1::{compare_sequence_headers, set_cpu_mask, Count, Pair, Settings};
use oracle::streams::{damage, files, random_stream, File};
use oracle::{assert_often, for_each_case, Random};

/// The levels that the port has: NEON, or AVX2 with the levels below. The original with its
/// assembly could use more.
#[cfg(target_arch = "aarch64")]
const CPU_MASK: u32 = 0x1;
#[cfg(target_arch = "x86_64")]
const CPU_MASK: u32 = 0x2f;

fn prepare() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        let mask = std::env::var("ORACLE_CPU_MASK").map(|mask| mask.parse().unwrap());
        let mask = mask.unwrap_or(CPU_MASK);
        #[cfg(target_arch = "x86_64")]
        assert!(
            mask == 0 || cfg!(not(dav1d_assembly)) || std::is_x86_feature_detected!("avx2"),
            "the comparison with the assembly needs AVX2"
        );
        set_cpu_mask(mask);
    });
}

/// Decodes the packets in order, or with random flushes and one jump.
fn compare(packets: &[Vec<u8>], settings: &Settings, mut random: Option<&mut Random>) -> Count {
    let Some(mut pair) = Pair::open(settings) else {
        return Count::default();
    };
    let mut once_in = |count| random.as_mut().is_some_and(|random| random.once_in(count));
    let mut has_jumped = false;
    let mut index = 0;
    while let Some(packet) = packets.get(index) {
        compare_sequence_headers(packet);
        pair.decode(packet, index as i64 * 100, !once_in(3));
        index += 1;
        if once_in(20) {
            pair.flush();
            if !has_jumped {
                // As if somebody searches in a video
                has_jumped = true;
                index /= 2;
            }
        }
    }
    pair.drain();
    pair.flush();
    pair.count
}

#[test]
fn random_streams() {
    prepare();
    let (pictures, streams) = (Cell::new(0), Cell::new(0));
    for_each_case(150, |random| {
        let packets = random_stream(random);
        if packets.is_empty() {
            return;
        }
        streams.set(streams.get() + 1);
        let count = compare(&packets, &Settings::default(), None);
        assert_ne!(count.pictures, 0);
        assert_eq!(count.errors, 0);
        for _ in 0..4 {
            let settings = Settings::random(random);
            let count = compare(&packets, &settings, Some(random));
            pictures.set(pictures.get() + count.pictures);
        }
    });
    assert_often("streams", &streams, 130);
    assert_often("pictures", &pictures, 300);
}

#[test]
#[cfg(not(dav1d_assembly))]
fn damaged_streams() {
    prepare();
    let (pictures, errors, messages) = (Cell::new(0), Cell::new(0), Cell::new(0));
    for_each_case(60, |random| {
        let packets = random_stream(random);
        if packets.is_empty() {
            return;
        }
        for _ in 0..25 {
            let mut packets = packets.clone();
            damage(random, &mut packets);
            packets.retain(|packet| !packet.is_empty());
            let settings = Settings {
                // A broken size can be 65536x65536.
                frame_size_limit: 1 << 20,
                ..Settings::random(random).for_damaged_streams()
            };
            let count = compare(&packets, &settings, Some(random));
            pictures.set(pictures.get() + count.pictures);
            errors.set(errors.get() + count.errors);
            messages.set(messages.get() + count.messages);
        }
    });
    assert_often("pictures", &pictures, 500);
    assert_often("errors", &errors, 300);
    assert_often("messages", &messages, 100);
}

#[test]
fn sequence_headers() {
    prepare();
    let headers = Cell::new(0);
    for_each_case(20_000, |random| {
        // The header of an image with 1x1 pixels, and random bytes behind it
        let mut data = b"\x12\0\x0a\x07\x38\0\x06\x10\x10\xd0\x69\x32\x0a\x1f\xf0".to_vec();
        for _ in 0..random.below(4) {
            let position = 3 + random.below(9) as usize;
            data[position] = random.bits() as u8;
        }
        let count = random.below(40) as usize;
        data.extend(random.bytes(count));
        let end = 1 + random.below(data.len() as u32) as usize;
        if random.once_in(4) {
            data.truncate(end);
        }
        headers.set(headers.get() + u32::from(compare_sequence_headers(&data)));
    });
    assert_often("headers", &headers, 5000);
}

/// Whether a fuzzer has made the file.
fn is_damaged(file: &File) -> bool {
    file.name.starts_with("oss-fuzz")
}

/// All files with some threads at once
fn for_each_file(test: impl Fn(&File, &mut Random) -> Count + Sync) -> u32 {
    prepare();
    let mut files = files();
    if cfg!(dav1d_assembly) {
        files.retain(|file| !is_damaged(file));
    }
    let (next, failed, pictures) = (AtomicUsize::new(0), AtomicU32::new(0), AtomicU32::new(0));
    let seed = std::env::var("ORACLE_SEED").map_or(0, |seed| seed.parse::<u64>().unwrap());
    thread::scope(|scope| {
        for _ in 0..thread::available_parallelism().map_or(1, NonZero::get) {
            scope.spawn(|| {
                while let Some((index, file)) = {
                    let index = next.fetch_add(1, Relaxed);
                    files.get(index).map(|file| (index, file))
                } {
                    let run = || test(file, &mut Random::new(seed << 32 | index as u64));
                    match catch_unwind(AssertUnwindSafe(run)) {
                        Ok(count) => {
                            pictures.fetch_add(count.pictures, Relaxed);
                        }
                        Err(_) => {
                            eprintln!("This was {}.", file.name);
                            failed.fetch_add(1, Relaxed);
                        }
                    }
                }
            });
        }
    });
    assert_eq!(failed.into_inner(), 0, "files are different");
    let expected = if cfg!(dav1d_assembly) { 750 } else { 900 };
    assert!(files.len() > expected, "only {} files", files.len());
    pictures.into_inner()
}

#[test]
#[ignore = "needs the files that tools/import_dav1d.py --fetch downloads"]
fn files_of_the_original_tests() {
    let pictures = for_each_file(|file, _| {
        let packets = file.packets();
        let threads = if file.name.contains("_mt-") { 4 } else { 1 };
        let settings = Settings {
            threads,
            frame_delay: threads,
            frame_size_limit: 4096 * 4096,
            ..Settings::default()
        };
        compare(&packets, &settings, None)
    });
    assert!(pictures > 5000, "only {pictures} pictures");
}

#[test]
#[ignore = "needs the files that tools/import_dav1d.py --fetch downloads"]
fn files_of_the_original_tests_with_random_settings() {
    let pictures = for_each_file(|file, random| {
        let mut packets = file.packets();
        packets.truncate(12);
        if packets.is_empty() {
            return Count::default();
        }
        let mut settings = Settings::random(random);
        settings.frame_size_limit = 4096 * 4096;
        if is_damaged(file) {
            settings = settings.for_damaged_streams();
        }
        let count = compare(&packets, &settings, Some(random));
        if cfg!(dav1d_assembly) {
            return count;
        }
        damage(random, &mut packets);
        packets.retain(|packet| !packet.is_empty());
        settings.frame_size_limit = 1 << 20;
        compare(&packets, &settings.for_damaged_streams(), Some(random));
        count
    });
    assert!(pictures > 3000, "only {pictures} pictures");
}
