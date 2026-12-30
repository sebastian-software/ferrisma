//! Verifies that global-allocator OOM never aborts the process during single-threaded
//! `Decoder::open` or during single- and multi-threaded `Decoder::send`, `Decoder::picture`,
//! `Decoder::flush`, `Picture::drop`, and `Decoder::drop`.

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use dav1d::{Decoder, Error, Settings};

const MULTITILE_8BPC: &[u8] = include_bytes!("data/multitile_8bpc_all_filters_grain.obu");

struct FailingAllocator;

static FAIL_ALWAYS: AtomicBool = AtomicBool::new(false);
static FAIL_AFTER: AtomicUsize = AtomicUsize::new(usize::MAX);
static FIRED: AtomicBool = AtomicBool::new(false);

impl FailingAllocator {
    fn should_fail() -> bool {
        if FAIL_ALWAYS.load(Ordering::Relaxed) {
            FIRED.store(true, Ordering::Relaxed);
            return true;
        }
        let step = |cur: usize| match cur {
            usize::MAX => None,
            0 => Some(usize::MAX),
            n => Some(n - 1),
        };
        if FAIL_AFTER.try_update(Ordering::Relaxed, Ordering::Relaxed, step) == Ok(0) {
            FIRED.store(true, Ordering::Relaxed);
            return true;
        }
        false
    }

    fn arm_after(calls: usize) {
        FIRED.store(false, Ordering::Relaxed);
        FAIL_ALWAYS.store(false, Ordering::Relaxed);
        FAIL_AFTER.store(calls, Ordering::Relaxed);
    }

    fn arm_always() {
        FIRED.store(false, Ordering::Relaxed);
        FAIL_AFTER.store(usize::MAX, Ordering::Relaxed);
        FAIL_ALWAYS.store(true, Ordering::Relaxed);
    }

    fn disarm() -> bool {
        FAIL_ALWAYS.store(false, Ordering::Relaxed);
        FAIL_AFTER.store(usize::MAX, Ordering::Relaxed);
        FIRED.swap(false, Ordering::Relaxed)
    }
}

// SAFETY: delegates directly to `std::alloc::System` unless fault injection returns null.
unsafe impl GlobalAlloc for FailingAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        if Self::should_fail() {
            return core::ptr::null_mut();
        }
        // SAFETY: forwarded to System allocator with caller's layout.
        unsafe { System.alloc(layout) }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        if Self::should_fail() {
            return core::ptr::null_mut();
        }
        // SAFETY: forwarded to System allocator with caller's layout.
        unsafe { System.alloc_zeroed(layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        if Self::should_fail() {
            return core::ptr::null_mut();
        }
        // SAFETY: forwarded to System allocator with caller's arguments.
        unsafe { System.realloc(ptr, layout, new_size) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        // SAFETY: `ptr` and `layout` came from `System`.
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[global_allocator]
static ALLOC: FailingAllocator = FailingAllocator;

fn check_open_oom() {
    // When `threads > 1`, `Decoder::open` spawns workers via `std::thread::Builder::spawn`
    // (whose internal `libstd` allocations such as `Arc`/`Box`/`CString` abort on
    // global-allocator OOM across all platforms) and `TaskThreadData` uses
    // `std::sync::{Mutex, Condvar}` (which on macOS perform lazy `OnceBox` allocations on
    // first use). That trades Unix `pthread_create` allocator-OOM error returns for process
    // abort on `libstd` OOM — matching `dav1d`'s previous Windows behavior — while OS
    // thread-creation failures (`EAGAIN`/`ENOMEM`) and all `dav1d` allocations still return
    // `Error::OutOfMemory`. `SharedMutex` embeds an OS mutex directly to keep pool locking
    // allocation-free everywhere.
    // `threads = 1` exercises every fallible pool, context, frame, and task-context allocation
    // in `Decoder::open`; multi-threaded OOM recovery is covered in `check_send_and_picture_oom`
    // and `check_flush_and_drop_oom` below.
    const THREAD_COUNTS: &[u32] = &[1];

    for &threads in THREAD_COUNTS {
        let mut step = 0usize;
        let mut oom_count = 0usize;
        loop {
            FailingAllocator::arm_after(step);
            let result = Decoder::open(Settings {
                threads,
                ..Settings::default()
            });
            let fired = FailingAllocator::disarm();
            match result {
                Ok(_decoder) => {
                    assert!(
                        !fired,
                        "open succeeded even though allocation {step} failed"
                    );
                    break;
                }
                Err(error) => {
                    assert_eq!(error, Error::OutOfMemory);
                    oom_count += 1;
                }
            }
            step += 1;
            assert!(step < 1000, "unexpectedly many global allocations in open");
        }
        // At least the 6 `SharedMutex` pool allocations must be intercepted.
        assert!(
            oom_count >= 6,
            "expected >= 6 OOM failures, got {oom_count}"
        );
    }
}

fn check_send_and_picture_oom() {
    for threads in [1, 2] {
        let mut step = 0usize;
        let mut oom_count = 0usize;
        loop {
            let mut decoder = Decoder::open(Settings {
                threads,
                ..Settings::default()
            })
            .unwrap();

            FailingAllocator::arm_after(step);
            let send_res = decoder.send(MULTITILE_8BPC, 1);
            let pic_res = match send_res {
                Ok(true) => decoder.picture(),
                Ok(false) => Ok(None),
                Err(err) => Err(err),
            };
            let fired = FailingAllocator::disarm();

            if !fired {
                assert!(
                    matches!(pic_res, Ok(Some(_))),
                    "decode should succeed when no allocation failed"
                );
                break;
            }
            if let Err(err) = pic_res {
                assert_eq!(err, Error::OutOfMemory);
                oom_count += 1;
            }
            // Decoder must remain usable after OOM + flush.
            decoder.flush();
            assert_eq!(decoder.send(MULTITILE_8BPC, 2), Ok(true));
            assert!(decoder.picture().unwrap().is_some());

            step += 1;
            assert!(step < 2000, "unexpectedly many global allocations in send");
        }
        assert!(
            oom_count >= 5,
            "expected >= 5 OOM failures during send/picture, got {oom_count}"
        );
    }
}

fn check_flush_and_drop_oom() {
    // Concatenate two frames so `in_0` still holds unread data before `flush`.
    let mut two_frames = Vec::with_capacity(MULTITILE_8BPC.len() * 2);
    two_frames.extend_from_slice(MULTITILE_8BPC);
    two_frames.extend_from_slice(MULTITILE_8BPC);

    for threads in [1, 2] {
        let mut decoder = Decoder::open(Settings {
            threads,
            ..Settings::default()
        })
        .unwrap();

        // Decode the first frame so reference slots, pools, `in_0`, and `pic` are all live.
        assert_eq!(decoder.send(&two_frames, 10), Ok(true));
        let pic = decoder.picture().unwrap().unwrap();
        // `in_0` still holds the second frame, so another send returns `Ok(false)`.
        assert_eq!(decoder.send(&two_frames, 20), Ok(false));

        // Fail every single global allocation during flush, picture drop, and decoder drop.
        FailingAllocator::arm_always();
        decoder.flush();
        drop(pic);
        drop(decoder);
        let _ = FailingAllocator::disarm();
    }
}

/// Runs all global-allocator OOM scenarios sequentially in one test so the test harness
/// never allocates on sibling threads while `FAIL_ALWAYS` / `FAIL_AFTER` is armed.
#[test]
fn global_allocator_oom_never_aborts_single_thread_open_or_decode_paths() {
    check_open_oom();
    check_send_and_picture_oom();
    check_flush_and_drop_oom();
}
