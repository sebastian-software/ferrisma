/*
 * Copyright (c) 2016, Alliance for Open Media. All rights reserved.
 *
 * This source code is subject to the terms of the BSD 2 Clause License and
 * the Alliance for Open Media Patent License 1.0. If the BSD 2 Clause License
 * was not distributed with this source code in the LICENSE file, you can
 * obtain it at www.aomedia.org/license/software. If the Alliance for Open
 * Media Patent License 1.0 was not distributed with this source code in the
 * PATENTS file, you can obtain it at www.aomedia.org/license/patent.
 */
//
// Multi-threaded worker
//
// Original source:
//  https://chromium.googlesource.com/webm/libwebp

// Ported from upstream/aom/aom_util/aom_thread.c.

use core::cell::UnsafeCell;
use core::ffi::{c_void, CStr};
use core::ptr::NonNull;

use crate::aom_mem::aom_mem::{aom_calloc, aom_free};
use crate::platform::{
    c_assert, pthread_cond_t, pthread_mutex_t, sync_op, SyncOp, ThreadRet, WorkerThread,
    THREAD_RET_OK,
};
use crate::types::{
    AVxWorker, AVxWorkerHook, AVxWorkerInterface, AVxWorkerStatus, AVX_WORKER_STATUS_NOT_OK,
    AVX_WORKER_STATUS_OK, AVX_WORKER_STATUS_WORKING, DEFAULT_ALIGNMENT,
};

#[cfg(target_os = "linux")]
const THREAD_NAME_BUF_LEN: usize = 16;
#[cfg(not(target_os = "linux"))]
const THREAD_NAME_BUF_LEN: usize = 64;

/// Minimum worker stack size matching upstream `aom_thread.c` (`256 KiB`),
/// preventing musl's 128 KiB default pthread stack from overflowing.
const MIN_WORKER_STACK_SIZE: usize = 256 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum WorkerPhase {
    NotOk,
    Ok,
    Working,
}

impl WorkerPhase {
    const fn to_status(self) -> AVxWorkerStatus {
        match self {
            Self::NotOk => AVX_WORKER_STATUS_NOT_OK,
            Self::Ok => AVX_WORKER_STATUS_OK,
            Self::Working => AVX_WORKER_STATUS_WORKING,
        }
    }
}

/// Job payload transferred to the worker thread while preserving raw pointer provenance.
#[derive(Clone, Copy)]
struct WorkerJob {
    hook: AVxWorkerHook,
    data1: *mut c_void,
    data2: *mut c_void,
}

impl WorkerJob {
    fn from_worker(worker: &AVxWorker) -> Self {
        Self {
            hook: worker.hook,
            data1: worker.data1,
            data2: worker.data2,
        }
    }

    fn empty() -> Self {
        Self {
            hook: None,
            data1: core::ptr::null_mut(),
            data2: core::ptr::null_mut(),
        }
    }
}

struct WorkerState {
    phase: WorkerPhase,
    job: Option<WorkerJob>,
    pending_error: bool,
}

impl WorkerState {
    fn new_idle() -> Self {
        Self {
            phase: WorkerPhase::Ok,
            job: None,
            pending_error: false,
        }
    }

    fn is_idle(&self) -> bool {
        self.phase == WorkerPhase::Ok
    }

    fn is_working(&self) -> bool {
        self.phase == WorkerPhase::Working
    }

    fn drain_error_into(&mut self, worker: &mut AVxWorker) {
        if core::mem::take(&mut self.pending_error) {
            worker.had_error |= 1;
        }
    }

    fn sync_to_worker(&mut self, worker: &mut AVxWorker) {
        self.drain_error_into(worker);
        worker.status_ = self.phase.to_status();
    }

    fn enqueue_job(&mut self, worker: &mut AVxWorker, job: WorkerJob) -> bool {
        self.drain_error_into(worker);
        let should_signal = if self.phase == WorkerPhase::Ok {
            self.job = Some(job);
            self.phase = WorkerPhase::Working;
            true
        } else {
            false
        };
        worker.status_ = self.phase.to_status();
        should_signal
    }

    fn request_stop(&mut self, worker: &mut AVxWorker) -> bool {
        self.drain_error_into(worker);
        let should_signal = if self.phase == WorkerPhase::Ok {
            self.phase = WorkerPhase::NotOk;
            true
        } else {
            false
        };
        worker.status_ = self.phase.to_status();
        should_signal
    }

    fn begin_reset_if_idle(&mut self, worker: &mut AVxWorker) -> Option<i32> {
        match self.phase {
            WorkerPhase::NotOk => {
                self.drain_error_into(worker);
                worker.status_ = AVX_WORKER_STATUS_NOT_OK;
                Some(0)
            }
            WorkerPhase::Ok => {
                self.pending_error = false;
                worker.had_error = 0;
                worker.status_ = AVX_WORKER_STATUS_OK;
                Some(1)
            }
            WorkerPhase::Working => {
                worker.had_error = 0;
                None
            }
        }
    }

    fn finish_reset_after_wait(&mut self, worker: &mut AVxWorker) -> i32 {
        self.drain_error_into(worker);
        worker.status_ = self.phase.to_status();
        let ok = i32::from(worker.had_error == 0 && self.phase == WorkerPhase::Ok);
        assert_reset_postcondition(ok, worker);
        ok
    }

    fn take_next_job(&mut self) -> Option<WorkerJob> {
        if self.phase == WorkerPhase::Working {
            Some(self.job.take().unwrap_or_else(WorkerJob::empty))
        } else {
            c_assert!(
                self.phase == WorkerPhase::NotOk,
                c"worker->status_ == AVX_WORKER_STATUS_NOT_OK",
                c"upstream/aom/aom_util/aom_thread.c",
                91,
                c"thread_loop"
            );
            None
        }
    }

    fn complete_job(&mut self, had_error: bool) {
        c_assert!(
            self.phase == WorkerPhase::Working,
            c"worker->status_ == AVX_WORKER_STATUS_WORKING",
            c"upstream/aom/aom_util/aom_thread.c",
            86,
            c"thread_loop"
        );
        if had_error {
            self.pending_error = true;
        }
        self.phase = WorkerPhase::Ok;
    }
}

/// Owned worker state allocated fallibly in place via `aom_calloc`.
///
/// `mutex` and `cond` remain pinned at this fixed heap address for their entire
/// lifetime, avoiding allocation on lock/wait and ensuring OOM fails cleanly.
#[repr(C)]
pub struct AVxWorkerImpl {
    mutex: UnsafeCell<pthread_mutex_t>,
    cond: UnsafeCell<pthread_cond_t>,
    thread: WorkerThread,
    state: UnsafeCell<WorkerState>,
    thread_name: [u8; THREAD_NAME_BUF_LEN],
    has_thread_name: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum InitFailure {
    Alloc,
    Mutex,
    Cond,
    Thread,
}

/// Executes the four fallible worker-initialization steps in order and rolls
/// back only already-initialized resources on failure, never destroying an
/// uninitialized mutex or condition variable.
fn init_resources<T>(
    alloc: impl FnOnce() -> Option<T>,
    init_mutex: impl FnOnce(&mut T) -> bool,
    destroy_mutex: impl FnOnce(&mut T),
    init_cond: impl FnOnce(&mut T) -> bool,
    destroy_cond: impl FnOnce(&mut T),
    spawn_thread: impl FnOnce(&mut T) -> bool,
    free: impl FnOnce(T),
) -> Result<T, InitFailure> {
    let mut storage = alloc().ok_or(InitFailure::Alloc)?;
    if !init_mutex(&mut storage) {
        free(storage);
        return Err(InitFailure::Mutex);
    }
    if !init_cond(&mut storage) {
        destroy_mutex(&mut storage);
        free(storage);
        return Err(InitFailure::Cond);
    }
    if !spawn_thread(&mut storage) {
        destroy_cond(&mut storage);
        destroy_mutex(&mut storage);
        free(storage);
        return Err(InitFailure::Thread);
    }
    Ok(storage)
}

/// Copies a NUL-free byte slice into a fixed-size NUL-terminated buffer with
/// zero heap allocation, truncating cleanly on UTF-8 character boundaries when
/// valid UTF-8. Returns `false` when `src` is empty or `dst` cannot hold a name.
fn copy_thread_name(src: &[u8], dst: &mut [u8]) -> bool {
    let max_bytes = dst.len().saturating_sub(1);
    if src.is_empty() || max_bytes == 0 {
        if let Some(first) = dst.first_mut() {
            *first = 0;
        }
        return false;
    }
    let mut len = src.len().min(max_bytes);
    if let Ok(text) = core::str::from_utf8(src) {
        while len > 0 && !text.is_char_boundary(len) {
            len -= 1;
        }
    }
    dst[..len].copy_from_slice(&src[..len]);
    dst[len] = 0;
    len > 0
}

fn default_worker() -> AVxWorker {
    AVxWorker {
        impl_: core::ptr::null_mut(),
        status_: AVX_WORKER_STATUS_NOT_OK,
        thread_name: core::ptr::null(),
        hook: None,
        data1: core::ptr::null_mut(),
        data2: core::ptr::null_mut(),
        had_error: 0,
    }
}

fn worker_sync_result(worker: &AVxWorker) -> i32 {
    c_assert!(
        worker.status_ <= AVX_WORKER_STATUS_OK,
        c"worker->status_ <= AVX_WORKER_STATUS_OK",
        c"upstream/aom/aom_util/aom_thread.c",
        134,
        c"sync"
    );
    i32::from(worker.had_error == 0)
}

fn assert_reset_postcondition(ok: i32, worker: &AVxWorker) {
    c_assert!(
        ok == 0 || worker.status_ == AVX_WORKER_STATUS_OK,
        c"!ok || (worker->status_ == AVX_WORKER_STATUS_OK)",
        c"upstream/aom/aom_util/aom_thread.c",
        193,
        c"reset"
    );
}

fn assert_worker_ended(worker: &AVxWorker) {
    c_assert!(
        worker.status_ == AVX_WORKER_STATUS_NOT_OK,
        c"worker->status_ == AVX_WORKER_STATUS_NOT_OK",
        c"upstream/aom/aom_util/aom_thread.c",
        225,
        c"end"
    );
}

fn interface_is_complete(winterface: &AVxWorkerInterface) -> bool {
    winterface.init.is_some()
        && winterface.reset.is_some()
        && winterface.sync.is_some()
        && winterface.launch.is_some()
        && winterface.execute.is_some()
        && winterface.end.is_some()
}

// SAFETY: `arg` is a live `*mut AVxWorkerImpl` initialized by `reset` whose
// `mutex`, `cond`, `state`, and immutable `thread_name` stay valid until this
// entry returns and `end` joins the thread. Any `AVxWorkerHook` submitted via
// `launch` satisfies its caller-guaranteed data-pointer validity until `sync`
// or `end`.
unsafe extern "system" fn thread_entry(arg: *mut c_void) -> ThreadRet {
    let imp = arg.cast::<AVxWorkerImpl>();
    if (*imp).has_thread_name {
        let _ = sync_op(SyncOp::ThreadSetName((*imp).thread_name.as_ptr().cast()));
    }
    sync_op(SyncOp::MutexLock((*imp).mutex.get()));
    loop {
        while (*(*imp).state.get()).is_idle() {
            sync_op(SyncOp::CondWait((*imp).cond.get(), (*imp).mutex.get()));
        }
        let Some(job) = (*(*imp).state.get()).take_next_job() else {
            break;
        };
        sync_op(SyncOp::MutexUnlock((*imp).mutex.get()));

        let had_error = match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            job.hook.is_some_and(|hook| hook(job.data1, job.data2) == 0)
        })) {
            Ok(err) => err,
            Err(_) => {
                // Fail-stop per ADR-0042: leaving a panicked worker dead in
                // `NotOk` allows callers such as `launch_workers` (`ethread.rs`)
                // to clear `had_error` and skip that worker's tiles on future
                // frames, silently corrupting output or crashing on teardown.
                std::process::abort();
            }
        };

        sync_op(SyncOp::MutexLock((*imp).mutex.get()));
        (*(*imp).state.get()).complete_job(had_error);
        sync_op(SyncOp::CondSignal((*imp).cond.get()));
    }
    sync_op(SyncOp::MutexUnlock((*imp).mutex.get()));
    THREAD_RET_OK
}

// SAFETY: caller guarantees `worker` is a valid, exclusively owned pointer to
// writable (possibly uninitialized) `AVxWorker` storage.
unsafe extern "C-unwind" fn init(worker: *mut AVxWorker) {
    worker.write(default_worker());
}

// SAFETY: caller guarantees `worker` points to a valid initialized `AVxWorker`
// whose `impl_` (if non-null) was created by `reset` and has not been passed to
// `end`. No `&mut AVxWorker` reference is held across the condvar wait, so
// nested worker hooks inspecting `worker` through raw pointers never alias an
// active unique reference.
unsafe extern "C-unwind" fn sync(worker: *mut AVxWorker) -> i32 {
    let imp = (*worker).impl_;
    if !imp.is_null() {
        sync_op(SyncOp::MutexLock((*imp).mutex.get()));
        while (*(*imp).state.get()).is_working() {
            sync_op(SyncOp::CondWait((*imp).cond.get(), (*imp).mutex.get()));
        }
        (*(*imp).state.get()).sync_to_worker(&mut *worker);
        sync_op(SyncOp::MutexUnlock((*imp).mutex.get()));
    }
    worker_sync_result(&*worker)
}

// SAFETY: caller guarantees `worker` points to a valid initialized `AVxWorker`
// whose `impl_` (if non-null) was created by `reset` and has not been passed to
// `end`, and whose `thread_name` (if non-null) points to a valid NUL-terminated
// C string. No `&mut AVxWorker` reference is held across the condvar wait or
// thread creation.
unsafe extern "C-unwind" fn reset(worker: *mut AVxWorker) -> i32 {
    const {
        assert!(core::mem::align_of::<AVxWorkerImpl>() <= DEFAULT_ALIGNMENT);
    }
    let imp = (*worker).impl_;
    if !imp.is_null() {
        if (*worker).status_ < AVX_WORKER_STATUS_OK {
            return 0;
        }
        sync_op(SyncOp::MutexLock((*imp).mutex.get()));
        if let Some(ok) = (*(*imp).state.get()).begin_reset_if_idle(&mut *worker) {
            sync_op(SyncOp::MutexUnlock((*imp).mutex.get()));
            return ok;
        }
        while (*(*imp).state.get()).is_working() {
            sync_op(SyncOp::CondWait((*imp).cond.get(), (*imp).mutex.get()));
        }
        let ok = (*(*imp).state.get()).finish_reset_after_wait(&mut *worker);
        sync_op(SyncOp::MutexUnlock((*imp).mutex.get()));
        return ok;
    }

    (*worker).had_error = 0;
    let ok = if (*worker).status_ < AVX_WORKER_STATUS_OK {
        let name_ptr = (*worker).thread_name;
        let name_bytes = if name_ptr.is_null() {
            &[][..]
        } else {
            CStr::from_ptr(name_ptr).to_bytes()
        };
        let created = init_resources(
            || {
                let raw =
                    aom_calloc(1, core::mem::size_of::<AVxWorkerImpl>()).cast::<AVxWorkerImpl>();
                let ptr = NonNull::new(raw)?;
                (*raw).state.get().write(WorkerState::new_idle());
                (*raw).has_thread_name = copy_thread_name(name_bytes, &mut (*raw).thread_name);
                Some(ptr)
            },
            |ptr| {
                sync_op(SyncOp::MutexInit(
                    (*ptr.as_ptr()).mutex.get(),
                    core::ptr::null(),
                )) == 0
            },
            |ptr| {
                let _ = sync_op(SyncOp::MutexDestroy((*ptr.as_ptr()).mutex.get()));
            },
            |ptr| {
                sync_op(SyncOp::CondInit(
                    (*ptr.as_ptr()).cond.get(),
                    core::ptr::null(),
                )) == 0
            },
            |ptr| {
                let _ = sync_op(SyncOp::CondDestroy((*ptr.as_ptr()).cond.get()));
            },
            |ptr| {
                let raw = ptr.as_ptr();
                sync_op(SyncOp::ThreadCreate(
                    &raw mut (*raw).thread,
                    thread_entry,
                    raw.cast(),
                    MIN_WORKER_STACK_SIZE,
                )) == 0
            },
            |ptr| aom_free(ptr.as_ptr().cast()),
        );
        match created {
            Ok(ptr) => {
                (*worker).impl_ = ptr.as_ptr();
                (*worker).status_ = AVX_WORKER_STATUS_OK;
                1
            }
            Err(_) => return 0,
        }
    } else if (*worker).status_ > AVX_WORKER_STATUS_OK {
        sync(worker)
    } else {
        1
    };
    assert_reset_postcondition(ok, &*worker);
    ok
}

// SAFETY: caller guarantees `worker` points to a valid initialized `AVxWorker`
// whose `hook`, `data1`, and `data2` (when `hook` is `Some`) satisfy the
// `AVxWorkerHook` contract for synchronous execution. Fields are accessed via
// raw pointers so hooks that re-enter `worker` do not alias a live `&mut`.
unsafe extern "C-unwind" fn execute(worker: *mut AVxWorker) {
    let hook = (*worker).hook;
    let data1 = (*worker).data1;
    let data2 = (*worker).data2;
    if let Some(hook) = hook {
        if hook(data1, data2) == 0 {
            (*worker).had_error |= 1;
        }
    }
}

// SAFETY: caller guarantees `worker` points to a valid initialized `AVxWorker`
// whose `impl_` (if non-null) was created by `reset` and has not been passed to
// `end`, and whose `hook`, `data1`, and `data2` remain valid until `sync` or
// `end` completes. No `&mut AVxWorker` reference is held across the condvar
// wait.
unsafe extern "C-unwind" fn launch(worker: *mut AVxWorker) {
    let imp = (*worker).impl_;
    if !imp.is_null() {
        let job = WorkerJob::from_worker(&*worker);
        sync_op(SyncOp::MutexLock((*imp).mutex.get()));
        while (*(*imp).state.get()).is_working() {
            sync_op(SyncOp::CondWait((*imp).cond.get(), (*imp).mutex.get()));
        }
        if (*(*imp).state.get()).enqueue_job(&mut *worker, job) {
            sync_op(SyncOp::CondSignal((*imp).cond.get()));
        }
        sync_op(SyncOp::MutexUnlock((*imp).mutex.get()));
    }
}

// SAFETY: caller guarantees `worker` points to a valid initialized `AVxWorker`
// whose `impl_` (if non-null) was created by `reset` and has not yet been
// passed to `end`. No `&mut AVxWorker` reference is held across the condvar
// wait or thread join.
unsafe extern "C-unwind" fn end(worker: *mut AVxWorker) {
    let imp = core::ptr::replace(&raw mut (*worker).impl_, core::ptr::null_mut());
    if !imp.is_null() {
        sync_op(SyncOp::MutexLock((*imp).mutex.get()));
        while (*(*imp).state.get()).is_working() {
            sync_op(SyncOp::CondWait((*imp).cond.get(), (*imp).mutex.get()));
        }
        if (*(*imp).state.get()).request_stop(&mut *worker) {
            sync_op(SyncOp::CondSignal((*imp).cond.get()));
        }
        sync_op(SyncOp::MutexUnlock((*imp).mutex.get()));

        let thread = (*imp).thread;
        let _ = sync_op(SyncOp::ThreadJoin(thread));
        let _ = sync_op(SyncOp::CondDestroy((*imp).cond.get()));
        let _ = sync_op(SyncOp::MutexDestroy((*imp).mutex.get()));
        aom_free(imp.cast());
    }
    assert_worker_ended(&*worker);
}

static mut g_worker_interface: AVxWorkerInterface = AVxWorkerInterface {
    init: Some(init),
    reset: Some(reset),
    sync: Some(sync),
    launch: Some(launch),
    execute: Some(execute),
    end: Some(end),
};

// SAFETY: caller guarantees `winterface`, when non-null, is valid for reads of
// `AVxWorkerInterface`, and synchronizes calls with any concurrent readers of
// `aom_get_worker_interface()`.
pub unsafe extern "C-unwind" fn aom_set_worker_interface(
    winterface: *const AVxWorkerInterface,
) -> i32 {
    let Some(iface) = winterface.as_ref() else {
        return 0;
    };
    if !interface_is_complete(iface) {
        return 0;
    }
    g_worker_interface = *iface;
    1
}

pub extern "C-unwind" fn aom_get_worker_interface() -> *const AVxWorkerInterface {
    &raw const g_worker_interface
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::mem::MaybeUninit;
    use std::sync::atomic::{AtomicI32, Ordering};
    use std::sync::{Arc, Condvar, Mutex};
    use std::thread;
    use std::time::Duration;

    fn default_interface() -> AVxWorkerInterface {
        AVxWorkerInterface {
            init: Some(init),
            reset: Some(reset),
            sync: Some(sync),
            launch: Some(launch),
            execute: Some(execute),
            end: Some(end),
        }
    }

    unsafe extern "C-unwind" fn increment_hook(data1: *mut c_void, data2: *mut c_void) -> i32 {
        let counter = unsafe { &*(data1.cast::<AtomicI32>()) };
        let delta = unsafe { *(data2.cast::<i32>()) };
        counter.fetch_add(delta, Ordering::SeqCst);
        1
    }

    unsafe extern "C-unwind" fn failing_hook(data1: *mut c_void, _data2: *mut c_void) -> i32 {
        if !data1.is_null() {
            let counter = unsafe { &*(data1.cast::<AtomicI32>()) };
            counter.fetch_add(1, Ordering::SeqCst);
        }
        0
    }

    unsafe extern "C-unwind" fn blocking_hook(data1: *mut c_void, data2: *mut c_void) -> i32 {
        let gate = unsafe { &*(data1.cast::<(Mutex<bool>, Condvar)>()) };
        let ok = unsafe { *(data2.cast::<i32>()) };
        let mut ready = gate.0.lock().unwrap();
        while !*ready {
            ready = gate.1.wait(ready).unwrap();
        }
        ok
    }

    unsafe extern "C-unwind" fn panicking_hook(_: *mut c_void, _: *mut c_void) -> i32 {
        panic!("deliberate fail-stop worker panic");
    }

    #[test]
    fn init_reset_launch_sync_and_end_lifecycle() {
        let iface = default_interface();
        let mut raw = MaybeUninit::<AVxWorker>::uninit();
        let counter = AtomicI32::new(0);
        let mut delta = 5i32;

        // SAFETY: exercises the worker lifecycle from uninitialized storage
        // through multiple launches and idempotent teardown.
        unsafe {
            (iface.init.unwrap())(raw.as_mut_ptr());
            let mut worker = raw.assume_init();
            assert!(worker.impl_.is_null());
            assert_eq!(worker.status_, AVX_WORKER_STATUS_NOT_OK);
            assert_eq!(worker.had_error, 0);

            // Launching before `reset` is a no-op; `sync` reports no error.
            worker.hook = Some(increment_hook);
            worker.data1 = (&raw const counter).cast_mut().cast();
            worker.data2 = (&raw mut delta).cast();
            (iface.launch.unwrap())(&raw mut worker);
            assert_eq!((iface.sync.unwrap())(&raw mut worker), 1);
            assert_eq!(counter.load(Ordering::SeqCst), 0);

            // Reset spawns the worker thread and runs two sequential launches.
            worker.thread_name = c"aom-unit-worker".as_ptr();
            assert_eq!((iface.reset.unwrap())(&raw mut worker), 1);
            assert!(!worker.impl_.is_null());
            assert_eq!(worker.status_, AVX_WORKER_STATUS_OK);

            (iface.launch.unwrap())(&raw mut worker);
            assert_eq!((iface.sync.unwrap())(&raw mut worker), 1);
            assert_eq!(counter.load(Ordering::SeqCst), 5);

            delta = 7;
            (iface.launch.unwrap())(&raw mut worker);
            assert_eq!((iface.sync.unwrap())(&raw mut worker), 1);
            assert_eq!(counter.load(Ordering::SeqCst), 12);

            // Launching with `hook = None` completes cleanly with no error.
            worker.hook = None;
            (iface.launch.unwrap())(&raw mut worker);
            assert_eq!((iface.sync.unwrap())(&raw mut worker), 1);

            // Teardown joins and clears `impl_`, and a second `end` is a no-op.
            (iface.end.unwrap())(&raw mut worker);
            assert!(worker.impl_.is_null());
            assert_eq!(worker.status_, AVX_WORKER_STATUS_NOT_OK);
            (iface.end.unwrap())(&raw mut worker);
            assert!(worker.impl_.is_null());
            assert_eq!(worker.status_, AVX_WORKER_STATUS_NOT_OK);
        }
    }

    #[test]
    fn error_propagation_and_reset_clearing() {
        let iface = default_interface();
        let mut worker: AVxWorker = unsafe { core::mem::zeroed() };
        let calls = AtomicI32::new(0);
        let mut delta = 3i32;

        // SAFETY: `worker` is owned exclusively on this thread and all data
        // pointers outlive `sync` / `end`.
        unsafe {
            (iface.init.unwrap())(&raw mut worker);

            // Synchronous `execute` records error and preserves it across calls.
            worker.hook = Some(failing_hook);
            worker.data1 = (&raw const calls).cast_mut().cast();
            (iface.execute.unwrap())(&raw mut worker);
            assert_eq!(worker.had_error, 1);
            assert_eq!((iface.sync.unwrap())(&raw mut worker), 0);

            worker.hook = Some(increment_hook);
            worker.data2 = (&raw mut delta).cast();
            (iface.execute.unwrap())(&raw mut worker);
            assert_eq!(worker.had_error, 1, "had_error must stick via bitwise OR");
            assert_eq!(calls.load(Ordering::SeqCst), 4);

            // `reset` clears `had_error` and starts the background thread.
            assert_eq!((iface.reset.unwrap())(&raw mut worker), 1);
            assert_eq!(worker.had_error, 0);

            // Asynchronous hook failure propagates to `sync` and clears on `reset`.
            worker.hook = Some(failing_hook);
            (iface.launch.unwrap())(&raw mut worker);
            assert_eq!((iface.sync.unwrap())(&raw mut worker), 0);
            assert_eq!(worker.had_error, 1);

            assert_eq!((iface.reset.unwrap())(&raw mut worker), 1);
            assert_eq!(worker.had_error, 0);
            assert_eq!((iface.sync.unwrap())(&raw mut worker), 1);

            (iface.end.unwrap())(&raw mut worker);
        }
    }

    #[test]
    fn reset_and_end_while_working_wait_for_inflight_job() {
        let iface = default_interface();
        let gate = Arc::new((Mutex::new(false), Condvar::new()));
        let mut worker: AVxWorker = unsafe { core::mem::zeroed() };
        let mut return_ok = 0i32;

        // SAFETY: `gate` and `return_ok` stay live until `reset` / `end` join.
        unsafe {
            (iface.init.unwrap())(&raw mut worker);
            assert_eq!((iface.reset.unwrap())(&raw mut worker), 1);
            worker.hook = Some(blocking_hook);
            worker.data1 = Arc::as_ptr(&gate) as *mut c_void;
            worker.data2 = (&raw mut return_ok).cast();
            (iface.launch.unwrap())(&raw mut worker);

            let gate_release = Arc::clone(&gate);
            let unblocker = thread::spawn(move || {
                thread::sleep(Duration::from_millis(10));
                let mut ready = gate_release.0.lock().unwrap();
                *ready = true;
                gate_release.1.notify_all();
            });

            // `reset` while the job is running waits for completion and reports
            // the job's failure (`return_ok = 0`).
            assert_eq!((iface.reset.unwrap())(&raw mut worker), 0);
            assert_eq!(worker.had_error, 1);
            assert_eq!(worker.status_, AVX_WORKER_STATUS_OK);
            unblocker.join().unwrap();

            // Launch another blocking job and verify `end` waits cleanly without `sync`.
            *gate.0.lock().unwrap() = false;
            return_ok = 1;
            worker.had_error = 0;
            (iface.launch.unwrap())(&raw mut worker);

            let gate_release = Arc::clone(&gate);
            let unblocker = thread::spawn(move || {
                thread::sleep(Duration::from_millis(10));
                let mut ready = gate_release.0.lock().unwrap();
                *ready = true;
                gate_release.1.notify_all();
            });

            (iface.end.unwrap())(&raw mut worker);
            assert!(worker.impl_.is_null());
            assert_eq!(worker.status_, AVX_WORKER_STATUS_NOT_OK);
            unblocker.join().unwrap();
        }
    }

    #[test]
    fn init_resources_rolls_back_only_initialized_steps() {
        use core::cell::RefCell;

        for fail_at in [
            None,
            Some(InitFailure::Alloc),
            Some(InitFailure::Mutex),
            Some(InitFailure::Cond),
            Some(InitFailure::Thread),
        ] {
            let log = RefCell::new(Vec::<&'static str>::new());
            let result = init_resources(
                || {
                    log.borrow_mut().push("alloc");
                    if fail_at == Some(InitFailure::Alloc) {
                        None
                    } else {
                        Some(42u32)
                    }
                },
                |_| {
                    log.borrow_mut().push("init_mutex");
                    fail_at != Some(InitFailure::Mutex)
                },
                |_| log.borrow_mut().push("destroy_mutex"),
                |_| {
                    log.borrow_mut().push("init_cond");
                    fail_at != Some(InitFailure::Cond)
                },
                |_| log.borrow_mut().push("destroy_cond"),
                |_| {
                    log.borrow_mut().push("spawn_thread");
                    fail_at != Some(InitFailure::Thread)
                },
                |_| log.borrow_mut().push("free"),
            );
            let log = log.into_inner();
            match fail_at {
                None => {
                    assert_eq!(result, Ok(42));
                    assert_eq!(log, ["alloc", "init_mutex", "init_cond", "spawn_thread"]);
                }
                Some(InitFailure::Alloc) => {
                    assert_eq!(result, Err(InitFailure::Alloc));
                    assert_eq!(log, ["alloc"]);
                }
                Some(InitFailure::Mutex) => {
                    assert_eq!(result, Err(InitFailure::Mutex));
                    assert_eq!(log, ["alloc", "init_mutex", "free"]);
                }
                Some(InitFailure::Cond) => {
                    assert_eq!(result, Err(InitFailure::Cond));
                    assert_eq!(
                        log,
                        ["alloc", "init_mutex", "init_cond", "destroy_mutex", "free"]
                    );
                }
                Some(InitFailure::Thread) => {
                    assert_eq!(result, Err(InitFailure::Thread));
                    assert_eq!(
                        log,
                        [
                            "alloc",
                            "init_mutex",
                            "init_cond",
                            "spawn_thread",
                            "destroy_cond",
                            "destroy_mutex",
                            "free",
                        ]
                    );
                }
            }
        }
    }

    #[test]
    fn worker_panic_aborts_process_in_subprocess() {
        if std::env::var("FERRISMA_AOM_WORKER_PANIC_SUBPROCESS")
            .ok()
            .as_deref()
            == Some("1")
        {
            std::panic::set_hook(Box::new(|_| {}));
            let iface = default_interface();
            let mut worker: AVxWorker = unsafe { core::mem::zeroed() };
            // SAFETY: deliberate fail-stop abort test in an isolated child process.
            unsafe {
                (iface.init.unwrap())(&raw mut worker);
                assert_eq!((iface.reset.unwrap())(&raw mut worker), 1);
                worker.hook = Some(panicking_hook);
                (iface.launch.unwrap())(&raw mut worker);
                let _ = (iface.sync.unwrap())(&raw mut worker);
                (iface.end.unwrap())(&raw mut worker);
            }
            return;
        }
        let exe = std::env::current_exe().expect("current_exe");
        let output = std::process::Command::new(exe)
            .arg("--exact")
            .arg("aom_util::aom_thread::tests::worker_panic_aborts_process_in_subprocess")
            .env("FERRISMA_AOM_WORKER_PANIC_SUBPROCESS", "1")
            .output()
            .expect("spawn fail-stop subprocess");
        #[cfg(unix)]
        {
            use std::os::unix::process::ExitStatusExt;
            assert_eq!(
                output.status.signal(),
                Some(libc::SIGABRT),
                "panicking worker must fail-stop abort with SIGABRT, got {:?}",
                output.status
            );
        }
        #[cfg(not(unix))]
        assert!(
            !output.status.success(),
            "panicking worker must fail-stop abort the child process"
        );
    }

    #[test]
    fn nested_worker_hook_reenters_own_worker_without_aliasing() {
        unsafe extern "C-unwind" fn nested_hook(data1: *mut c_void, data2: *mut c_void) -> i32 {
            let self_worker = data1.cast::<AVxWorker>();
            let counter = unsafe { &*(data2.cast::<AtomicI32>()) };
            // Mirrors frame-parallel workers (`ethread.rs`) inspecting their
            // own `AVxWorker` via raw pointer and driving a nested child worker
            // while `execute` or `sync` is active on `self_worker`.
            assert!(unsafe { (*self_worker).hook.is_some() });

            let iface = default_interface();
            let mut inner: AVxWorker = unsafe { core::mem::zeroed() };
            let mut delta = 11i32;
            unsafe {
                (iface.init.unwrap())(&raw mut inner);
                assert_eq!((iface.reset.unwrap())(&raw mut inner), 1);
                inner.hook = Some(increment_hook);
                inner.data1 = data2;
                inner.data2 = (&raw mut delta).cast();
                (iface.launch.unwrap())(&raw mut inner);
                assert_eq!((iface.sync.unwrap())(&raw mut inner), 1);
                (iface.end.unwrap())(&raw mut inner);
            }
            counter.fetch_add(1, Ordering::SeqCst);
            1
        }

        let iface = default_interface();
        let counter = AtomicI32::new(0);
        let mut outer: AVxWorker = unsafe { core::mem::zeroed() };

        // SAFETY: `outer` and `counter` stay live across both synchronous
        // `execute` and asynchronous `launch`/`sync`/`end`.
        unsafe {
            (iface.init.unwrap())(&raw mut outer);
            outer.hook = Some(nested_hook);
            outer.data1 = (&raw mut outer).cast();
            outer.data2 = (&raw const counter).cast_mut().cast();

            // 1. Synchronous `execute` with hook reading `*outer`.
            (iface.execute.unwrap())(&raw mut outer);
            assert_eq!(outer.had_error, 0);
            assert_eq!(counter.load(Ordering::SeqCst), 12);

            // 2. Asynchronous `launch` + `sync` with hook reading `*outer`
            // while the owner waits inside `sync`.
            assert_eq!((iface.reset.unwrap())(&raw mut outer), 1);
            (iface.launch.unwrap())(&raw mut outer);
            assert_eq!((iface.sync.unwrap())(&raw mut outer), 1);
            assert_eq!(counter.load(Ordering::SeqCst), 24);
            (iface.end.unwrap())(&raw mut outer);
        }
    }

    #[test]
    fn thread_name_truncation_handles_empty_long_and_multibyte_names() {
        let mut buf = [0xAAu8; THREAD_NAME_BUF_LEN];
        assert!(!copy_thread_name(b"", &mut buf));
        assert_eq!(buf[0], 0);

        assert!(copy_thread_name(b"aom enc worker", &mut buf));
        assert_eq!(
            CStr::from_bytes_until_nul(&buf).unwrap().to_str().unwrap(),
            "aom enc worker"
        );

        let long_src =
            b"this-is-a-very-long-worker-thread-name-exceeding-all-os-platform-limits-12345";
        assert!(copy_thread_name(long_src, &mut buf));
        let long_out = CStr::from_bytes_until_nul(&buf).unwrap().to_str().unwrap();
        assert_eq!(long_out.len(), THREAD_NAME_BUF_LEN - 1);

        // Multi-byte UTF-8 characters must truncate on a valid char boundary.
        let multibyte = "éééééééééééééééééééééééééééééééééééééééé".as_bytes();
        assert!(copy_thread_name(multibyte, &mut buf));
        let truncated = CStr::from_bytes_until_nul(&buf).unwrap().to_str().unwrap();
        assert!(truncated.chars().all(|c| c == 'é'));
        assert!(truncated.len() < THREAD_NAME_BUF_LEN);
    }

    #[test]
    fn set_worker_interface_rejects_null_and_incomplete_tables() {
        // SAFETY: rejects null and incomplete tables without mutating `g_worker_interface`.
        unsafe {
            assert_eq!(aom_set_worker_interface(core::ptr::null()), 0);
            let mut incomplete = default_interface();
            incomplete.end = None;
            assert_eq!(aom_set_worker_interface(&raw const incomplete), 0);
            assert!((*aom_get_worker_interface()).end.is_some());
        }
    }
}
