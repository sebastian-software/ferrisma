//! The first conversions of a program run in several threads, which need the same tables. No
//! other test may be in this program.

mod support;

use std::sync::Barrier;

use support::{LAYOUT_HASHES, signed_layout};

#[test]
fn the_first_conversions_can_be_concurrent() {
    let start = Barrier::new(8);
    std::thread::scope(|scope| {
        for _ in 0..8 {
            scope.spawn(|| {
                start.wait();
                for _ in 0..2 {
                    assert_eq!(signed_layout(0), LAYOUT_HASHES[0]);
                }
            });
        }
    });
}
