//! dav1d without memory, threads or locks. It returns an error, frees everything, and works
//! again afterwards. AddressSanitizer checks the memory, so this is only in its builds.
//!
//! These errors are not compared with the original, because the port does not get memory in the
//! same order.

#![cfg(libavif_rs_asan)]

use std::cell::Cell;
use std::sync::{Mutex, MutexGuard, PoisonError};

use dav1d::{faults::fail_after, Decoder, Error, Settings};
use oracle::streams::random_stream;
use oracle::{assert_often, for_each_case};

/// The tests share the counter of the faults, so only one runs at a time.
fn faults() -> MutexGuard<'static, ()> {
    static FAULTS: Mutex<()> = Mutex::new(());
    FAULTS.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The pictures of a stream, and the errors
fn decode(packets: &[Vec<u8>], threads: u32) -> (Vec<Vec<u8>>, Vec<Error>) {
    let mut errors = Vec::new();
    let settings = Settings {
        threads,
        ..Settings::default()
    };
    let mut decoder = match Decoder::open(settings) {
        Ok(decoder) => decoder,
        Err(error) => return (Vec::new(), vec![error]),
    };
    let mut pictures = Vec::new();
    let mut next = |decoder: &mut Decoder, errors: &mut Vec<Error>| match decoder.picture() {
        Ok(None) => false,
        Ok(Some(picture)) => {
            let rows = 0..picture.height() as usize;
            let rows = rows.map(|row| picture.row(0, row).unwrap());
            pictures.push(rows.collect::<Vec<_>>().concat());
            true
        }
        Err(error) => {
            errors.push(error);
            true
        }
    };
    for packet in packets {
        loop {
            let sent = decoder.send(packet, 0);
            while next(&mut decoder, &mut errors) {}
            match sent {
                Ok(true) => break,
                Ok(false) => {}
                Err(error) => {
                    errors.push(error);
                    break;
                }
            }
        }
    }
    (pictures, errors)
}

#[test]
fn faults_are_errors() {
    let _faults = faults();
    let (at_start, later, survived) = (Cell::new(0), Cell::new(0), Cell::new(0));
    for_each_case(40, |random| {
        let packets = random_stream(random);
        if packets.is_empty() {
            return;
        }
        let threads = random.pick(&[1, 1, 2, 4]);
        let (expected, errors) = decode(&packets, threads);
        assert_eq!(errors, []);
        for _ in 0..40 {
            let calls = random.pick(&[20, 100, 400]);
            let calls = random.below(calls).into();
            let period = match random.below(3) {
                0 => random.below(50).into(),
                _ => u64::MAX,
            };
            fail_after(calls, period);
            let (pictures, errors) = decode(&packets, threads);
            fail_after(u64::MAX, u64::MAX);
            let count = match (pictures.is_empty(), errors.is_empty()) {
                (true, _) => &at_start,
                (false, false) => &later,
                (false, true) => {
                    // The original returns a picture that it has not decoded if there is no memory
                    // for the tasks of the threads.
                    assert!(pictures == expected);
                    &survived
                }
            };
            count.set(count.get() + 1);
        }
        let (pictures, errors) = decode(&packets, threads);
        assert_eq!(errors, []);
        assert!(pictures == expected);
    });
    assert_often("errors before the first picture", &at_start, 200);
    assert_often("errors after a picture", &later, 40);
    assert_often("streams without an effect", &survived, 50);
}

/// Each call fails once.
#[test]
fn a_decoder_opens_completely_or_not_at_all() {
    let _faults = faults();
    for threads in [1, 2, 4, 5] {
        let mut failures = 0;
        loop {
            fail_after(failures, u64::MAX);
            let settings = Settings {
                threads,
                ..Settings::default()
            };
            let result = Decoder::open(settings);
            fail_after(u64::MAX, u64::MAX);
            match result {
                Ok(_) => break,
                Err(error) => assert_eq!(error, Error::OutOfMemory),
            }
            failures += 1;
        }
        // The context, frame context, task-context array, and for each of the 6 pools its
        // `SharedMutex` allocation + mutex init (`1 + 1 + 1 + 6 * 2 = 15`).
        // With `threads > 1`, D11 retired the per-context/per-frame/per-thread `pthread_*_init`
        // shims in favor of `std::sync::{Mutex, Condvar}`, leaving the `workers` Vec reservation
        // (+1) and one worker-spawn fault point per thread (+threads).
        let minimum = match threads {
            1 => 15,
            _ => 16 + threads,
        };
        assert!(failures >= minimum.into(), "{failures} of {minimum}");
    }
}
