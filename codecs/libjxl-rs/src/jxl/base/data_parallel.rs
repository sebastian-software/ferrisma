// Copyright (c) the JPEG XL Project Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license in LICENSE.

//! ThreadPool, RunCallState and RunOnPool from `lib/jxl/base/data_parallel.h`,
//! with the runner typedefs from `lib/include/jxl/parallel_runner.h`.
//!
//! Language-required deviations: C++ template functors become generic closure
//! parameters. The source stores `this` as the opaque value of a runner-less
//! pool; a Rust value can move, so `runner_opaque` derives that address when
//! it is read instead of retaining a constructor-time self pointer. Runner
//! callbacks receive monomorphized `extern "C"` trampolines in place of the
//! source's static member functions. The thread runners themselves are in
//! `crate::threads`.
//!
//! `run_on_pool_exclusive` is a language-required addition for task bodies
//! whose captured decoder or encoder owners are not thread-safe (`Rc`/`RefCell` sharing
//! and exclusive borrows; see ADR 0003): the runner still chooses the init
//! thread count, the threads and the task order, while one lock per call
//! serializes the init and task bodies.
//!
//! `run_on_pool_shared` is the language-required representation of task
//! bodies that run concurrently, as in the source (port ADR 0003, "Concurrent
//! decoder tasks" and "Concurrent encoder tasks"): their state is split by the caller into a shared part,
//! which every body reads at once and which the compiler checks to be `Sync`,
//! and an exclusive part, which a body enters only inside a locked section.
//!
//! `run_on_pool_parts` is the safe representation of the source's loops whose
//! tasks write disjoint rows, tiles, groups or streams through raw pointers:
//! the caller splits the written storage into one owned part per task before
//! the call, and each body takes exactly its own part. The borrow checker
//! proves the parts disjoint and the compiler checks that they are `Send`, so
//! these loops need no lock around a body and no `unsafe`. `ThreadSlots` is
//! the matching per-thread scratch (the source's `std::vector` indexed by
//! `thread`).
//!
//! A Rust panic in an init or task body, which marks a use that is undefined
//! in the source (see ADR 0003), cannot unwind through the `extern "C"`
//! trampolines into the runner. The trampolines therefore catch it, set the
//! error flag so that the runner skips the remaining tasks, as after a failed
//! task, and `ThreadPool::run` resumes the first such panic on the calling
//! thread after the runner returns.
use super::status::{Status, StatusCode, StatusOr};
use crate::jxl::hwy::DispatchScope;
use std::any::Any;
use std::cell::UnsafeCell;
use std::ffi::c_void;
use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Mutex, OnceLock, PoisonError};

pub type JxlParallelRetCode = i32;
pub const JXL_PARALLEL_RET_SUCCESS: JxlParallelRetCode = 0;
pub const JXL_PARALLEL_RET_RUNNER_ERROR: JxlParallelRetCode = -1;
pub type JxlParallelRunInit = unsafe extern "C" fn(*mut c_void, usize) -> JxlParallelRetCode;
pub type JxlParallelRunFunction = unsafe extern "C" fn(*mut c_void, u32, usize);
pub type JxlParallelRunner = unsafe extern "C" fn(
    *mut c_void,
    *mut c_void,
    JxlParallelRunInit,
    JxlParallelRunFunction,
    u32,
    u32,
) -> JxlParallelRetCode;

pub struct ThreadPool {
    runner: Option<JxlParallelRunner>,
    runner_opaque: *mut c_void,
}

struct RunCallState<'a, I, D> {
    init_func: &'a I,
    data_func: &'a D,
    has_error: AtomicU32,
    /// The first panic of an init or task body, resumed after the runner call.
    panic: Mutex<Option<Box<dyn Any + Send>>>,
    /// The calling thread's decoder dispatch scope, under which every init
    /// and task body runs on any runner thread (port ADR 0004, "Scope of the
    /// selection"); the source's dispatch is process-wide.
    scope: DispatchScope,
}

impl<I, D> RunCallState<'_, I, D>
where
    I: Fn(usize) -> Status + Sync,
    D: Fn(u32, usize) -> Status + Sync,
{
    /// JxlParallelRunInit interface.
    ///
    /// # Safety
    /// `jpegxl_opaque` is the live RunCallState passed to this Run call.
    unsafe extern "C" fn call_init_func(
        jpegxl_opaque: *mut c_void,
        num_threads: usize,
    ) -> JxlParallelRetCode {
        // SAFETY: The runner forwards the original call-state pointer, which
        // stays live for the complete Run call; only shared access is formed.
        let state = unsafe { &*jpegxl_opaque.cast::<Self>() };
        let failed = state
            .scope
            .enter(|| state.catching(|| (state.init_func)(num_threads)))
            .is_none_or(|status| status.is_err());
        if failed {
            state.has_error.store(1, Ordering::SeqCst);
            return JXL_PARALLEL_RET_RUNNER_ERROR;
        }
        JXL_PARALLEL_RET_SUCCESS
    }

    /// JxlParallelRunFunction interface.
    ///
    /// # Safety
    /// `jpegxl_opaque` is the live RunCallState passed to this Run call.
    unsafe extern "C" fn call_data_func(jpegxl_opaque: *mut c_void, value: u32, thread_id: usize) {
        // SAFETY: As in call_init_func; the closures are Sync for runner threads.
        let state = unsafe { &*jpegxl_opaque.cast::<Self>() };
        if state.has_error.load(Ordering::SeqCst) != 0 {
            return;
        }
        let failed = state
            .scope
            .enter(|| state.catching(|| (state.data_func)(value, thread_id)))
            .is_none_or(|status| status.is_err());
        if failed {
            state.has_error.store(1, Ordering::SeqCst);
        }
    }

    /// Runs a body, retaining its panic instead of unwinding into the runner.
    fn catching(&self, body: impl FnOnce() -> Status) -> Option<Status> {
        // The panicking body's state is not observed again: the error flag
        // skips the remaining bodies and the panic resumes afterwards.
        match catch_unwind(AssertUnwindSafe(body)) {
            Ok(status) => Some(status),
            Err(payload) => {
                let mut panic = self.panic.lock().unwrap_or_else(PoisonError::into_inner);
                panic.get_or_insert(payload);
                None
            }
        }
    }

    fn has_error(&self) -> bool {
        self.has_error.load(Ordering::SeqCst) != 0
    }

    /// Resumes a retained panic on the calling thread.
    fn resume_panic(&self) {
        let panic = self
            .panic
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        if let Some(payload) = panic {
            resume_unwind(payload);
        }
    }
}

impl ThreadPool {
    /// # Safety
    /// A present runner and its opaque value obey parallel_runner.h for the
    /// pool's lifetime: they call the supplied init/data functions only with
    /// the supplied opaque value, only during that Run call, and never
    /// unwind.
    pub unsafe fn new(runner: Option<JxlParallelRunner>, runner_opaque: *mut c_void) -> Self {
        Self {
            runner,
            runner_opaque,
        }
    }

    pub fn runner(&self) -> Option<JxlParallelRunner> {
        self.runner
    }

    pub fn runner_opaque(&self) -> *mut c_void {
        if self.runner.is_some() {
            self.runner_opaque
        } else {
            std::ptr::from_ref(self).cast_mut().cast()
        }
    }

    /// Runs init_func(num_threads) followed by data_func(task, thread) for
    /// every task in [begin, end). Not reentrant, as in the source.
    pub fn run<I, D>(&self, begin: u32, end: u32, init_func: &I, data_func: &D) -> Status
    where
        I: Fn(usize) -> Status + Sync,
        D: Fn(u32, usize) -> Status + Sync,
    {
        if begin > end {
            return Err(StatusCode::GenericError);
        }
        if begin == end {
            return Ok(());
        }
        let call_state = RunCallState {
            init_func,
            data_func,
            has_error: AtomicU32::new(0),
            panic: Mutex::new(None),
            scope: DispatchScope::current(),
        };
        let jpegxl_opaque = std::ptr::from_ref(&call_state).cast_mut().cast::<c_void>();
        let Some(runner) = self.runner else {
            // SAFETY: The opaque value is the live local call state.
            if unsafe { RunCallState::<I, D>::call_init_func(jpegxl_opaque, 1) }
                != JXL_PARALLEL_RET_SUCCESS
            {
                call_state.resume_panic();
                return Err(StatusCode::GenericError);
            }
            for i in begin..end {
                // SAFETY: As above; tasks run sequentially on this thread.
                unsafe {
                    RunCallState::<I, D>::call_data_func(jpegxl_opaque, i, 0);
                }
            }
            call_state.resume_panic();
            if call_state.has_error() {
                return Err(StatusCode::GenericError);
            }
            return Ok(());
        };
        // SAFETY: ThreadPool::new's caller guarantees the runner protocol;
        // the call state outlives the runner call and is only accessed
        // through shared loans.
        let ret = unsafe {
            runner(
                self.runner_opaque,
                jpegxl_opaque,
                RunCallState::<I, D>::call_init_func,
                RunCallState::<I, D>::call_data_func,
                begin,
                end,
            )
        };
        call_state.resume_panic();
        if ret != JXL_PARALLEL_RET_SUCCESS || call_state.has_error() {
            return Err(StatusCode::GenericError);
        }
        Ok(())
    }
}

/// RunOnPool; a missing pool runs on a local runner-less ThreadPool.
pub fn run_on_pool<I, D>(
    pool: Option<&ThreadPool>,
    begin: u32,
    end: u32,
    init_func: &I,
    data_func: &D,
) -> Status
where
    I: Fn(usize) -> Status + Sync,
    D: Fn(u32, usize) -> Status + Sync,
{
    match pool {
        None => {
            // SAFETY: A runner-less pool runs only the supplied local functions.
            let default_pool = unsafe { ThreadPool::new(None, std::ptr::null_mut()) };
            default_pool.run(begin, end, init_func, data_func)
        }
        Some(pool) => pool.run(begin, end, init_func, data_func),
    }
}

/// The ThreadPoolNoInit overload of RunOnPool.
pub fn run_on_pool_no_init<D>(
    pool: Option<&ThreadPool>,
    begin: u32,
    end: u32,
    data_func: &D,
) -> Status
where
    D: Fn(u32, usize) -> Status + Sync,
{
    let init_func = |_num_threads: usize| -> Status { Ok(()) };
    run_on_pool(pool, begin, end, &init_func, data_func)
}

/// RunOnPool over `parts.len()` tasks, for bodies that write disjoint storage:
/// task `i` receives `parts[i]` by value. Each part is taken once, by the
/// single run of its task; a runner that repeats a task gets an error.
/// Bodies run concurrently on the runner's threads, so whatever they share is
/// `Sync` and whatever they write is in their part, both compiler-checked.
/// Parts of skipped tasks are dropped after the runner returns.
pub fn run_on_pool_parts<P, I, D>(
    pool: Option<&ThreadPool>,
    parts: Vec<P>,
    init_func: &I,
    data_func: &D,
) -> Status
where
    P: Send,
    I: Fn(usize) -> Status + Sync,
    D: Fn(P, u32, usize) -> Status + Sync,
{
    let end = u32::try_from(parts.len()).map_err(|_| StatusCode::GenericError)?;
    let parts: Vec<Mutex<Option<P>>> = parts
        .into_iter()
        .map(|part| Mutex::new(Some(part)))
        .collect();
    let data = |task: u32, thread: usize| -> Status {
        // The lock is held only while the part moves out, never by a body.
        let part = parts
            .get(task as usize)
            .ok_or(StatusCode::GenericError)?
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        data_func(part.ok_or(StatusCode::GenericError)?, task, thread)
    };
    run_on_pool(pool, 0, end, init_func, &data)
}

/// The ThreadPoolNoInit overload of `run_on_pool_parts`.
pub fn run_on_pool_parts_no_init<P, D>(
    pool: Option<&ThreadPool>,
    parts: Vec<P>,
    data_func: &D,
) -> Status
where
    P: Send,
    D: Fn(P, u32, usize) -> Status + Sync,
{
    let init_func = |_num_threads: usize| -> Status { Ok(()) };
    run_on_pool_parts(pool, parts, &init_func, data_func)
}

/// Per-thread scratch of one RunOnPool call: the init body fills one slot per
/// runner thread and a task body borrows the slot of its thread index. A
/// runner gives every thread its own index, so the slot locks are never
/// contended; they keep a runner that breaks that rule sound.
pub struct ThreadSlots<T>(OnceLock<Vec<Mutex<T>>>);

impl<T> Default for ThreadSlots<T> {
    fn default() -> Self {
        Self(OnceLock::new())
    }
}

impl<T> ThreadSlots<T> {
    /// Fills the slots, once per call, from the init body.
    pub fn init(&self, slots: Vec<T>) -> Status {
        self.0
            .set(slots.into_iter().map(Mutex::new).collect())
            .map_err(|_| StatusCode::GenericError)
    }

    /// Runs `f` with the slot of `thread`.
    pub fn with<R>(&self, thread: usize, f: impl FnOnce(&mut T) -> StatusOr<R>) -> StatusOr<R> {
        let slot = self
            .0
            .get()
            .and_then(|slots| slots.get(thread))
            .ok_or(StatusCode::GenericError)?;
        f(&mut slot.lock().unwrap_or_else(PoisonError::into_inner))
    }

    /// Returns the slots in thread order after the call.
    pub fn into_inner(self) -> Vec<T> {
        self.0
            .into_inner()
            .unwrap_or_default()
            .into_iter()
            .map(|slot| slot.into_inner().unwrap_or_else(PoisonError::into_inner))
            .collect()
    }
}

/// The state of one `run_on_pool_exclusive` call: its borrowed state and its
/// init/data bodies, entered only under the lock.
struct Exclusive<T> {
    lock: Mutex<()>,
    value: UnsafeCell<T>,
}

// SAFETY: Only run_on_pool_exclusive constructs this type, and it accesses the
// value exclusively under the lock, which orders every access on any runner
// thread. Its caller guarantees that the value has no thread affinity and that
// nothing else uses the borrowed owners until the call returns; see there.
unsafe impl<T> Sync for Exclusive<T> {}

impl<T> Exclusive<T> {
    fn with<R>(&self, f: impl FnOnce(&mut T) -> R) -> R {
        let _guard = self.lock.lock().unwrap_or_else(PoisonError::into_inner);
        // SAFETY: The guard excludes every other access to the value until it
        // is released after `f` returns.
        f(unsafe { &mut *self.value.get() })
    }
}

/// RunOnPool for task bodies that need exclusive access to `state`, whose
/// owners need not be thread-safe. The pool's runner chooses the init thread
/// count, the calling threads and the task order as for `run_on_pool`, and the
/// error flag skips later tasks as in the source; a lock per call runs the
/// init and task bodies one at a time.
///
/// # Safety
/// `state`, `init_func` and `data_func` may be used from any runner thread while the calling thread waits in this
/// call: they hold no thread-affine values (thread-local storage, lock guards),
/// and no other thread uses the owners they borrow or share (including
/// `Rc` clones of them) until this call returns.
pub unsafe fn run_on_pool_exclusive<S, I, D>(
    pool: Option<&ThreadPool>,
    begin: u32,
    end: u32,
    state: &mut S,
    init_func: I,
    data_func: D,
) -> Status
where
    S: ?Sized,
    I: FnMut(&mut S, usize) -> Status,
    D: FnMut(&mut S, u32, usize) -> Status,
{
    let exclusive = Exclusive {
        lock: Mutex::new(()),
        value: UnsafeCell::new((state, init_func, data_func)),
    };
    let init = |num_threads: usize| -> Status {
        exclusive.with(|(state, init_func, _)| init_func(state, num_threads))
    };
    let data = |task: u32, thread: usize| -> Status {
        exclusive.with(|(state, _, data_func)| data_func(state, task, thread))
    };
    // `exclusive` outlives the runner call and is shared only through the
    // Sync closures above; the caller's condition makes that sharing sound.
    run_on_pool(pool, begin, end, &init, &data)
}

/// The ThreadPoolNoInit overload of `run_on_pool_exclusive`.
///
/// # Safety
/// As for `run_on_pool_exclusive`.
pub unsafe fn run_on_pool_exclusive_no_init<S, D>(
    pool: Option<&ThreadPool>,
    begin: u32,
    end: u32,
    state: &mut S,
    data_func: D,
) -> Status
where
    S: ?Sized,
    D: FnMut(&mut S, u32, usize) -> Status,
{
    let init_func = |_state: &mut S, _num_threads: usize| -> Status { Ok(()) };
    // SAFETY: Forward the caller's contract.
    unsafe { run_on_pool_exclusive(pool, begin, end, state, init_func, data_func) }
}

/// The exclusive part of a `run_on_pool_shared` call. `with` enters it under
/// the call's lock, so one body section at a time uses it; sections are not
/// reentrant (a nested `with` deadlocks).
pub struct ExclusiveSection<'a, T: ?Sized> {
    lock: Mutex<()>,
    value: UnsafeCell<&'a mut T>,
}

// SAFETY: Only run_on_pool_shared constructs this type, and every access to
// the value goes through `with`, under the lock, which orders the accesses on
// any runner thread. The caller of run_on_pool_shared guarantees that the
// value has no thread affinity and that nothing else uses the owners it
// borrows or shares until that call returns.
unsafe impl<T: ?Sized> Sync for ExclusiveSection<'_, T> {}

impl<T: ?Sized> ExclusiveSection<'_, T> {
    /// Runs `f` with exclusive access to the value.
    pub fn with<R>(&self, f: impl FnOnce(&mut T) -> R) -> R {
        let _guard = self.lock.lock().unwrap_or_else(PoisonError::into_inner);
        // SAFETY: The guard excludes every other access to the value until it
        // is released after `f` returns.
        f(unsafe { &mut **self.value.get() })
    }
}

/// RunOnPool for task bodies that run concurrently on the runner's threads.
/// `shared` is read by every body at once; it must be `Sync`, which the
/// compiler checks. `exclusive` holds the owners the bodies write; the init
/// body gets it directly, and each task body enters it through
/// `ExclusiveSection::with`, one section at a time. Everything a task body
/// does outside those sections uses only `shared`, values it owns, and
/// values it moved out of `exclusive` in an earlier section. The runner
/// chooses the init thread count, the threads and the task order, and the
/// error flag skips later tasks, as for `run_on_pool`.
///
/// # Safety
/// As for `run_on_pool_exclusive`, for `exclusive` and for every value a body
/// moves out of it: they may be used from any runner thread while the
/// calling thread waits in this call, they hold no thread-affine values, and
/// no other thread uses the owners they borrow or share (including `Rc`
/// clones of them) until this call returns. The exception is a `RefCell`
/// whose `Ref` guard the caller holds for the whole call to lend its value to
/// `shared`: an exclusive section may borrow that cell immutably, since the
/// guard makes every mutable borrow fail and its borrow counter is only
/// touched on the calling thread before and after the call and inside
/// exclusive sections.
pub unsafe fn run_on_pool_shared<Sh, Ex, I, D>(
    pool: Option<&ThreadPool>,
    begin: u32,
    end: u32,
    shared: &Sh,
    exclusive: &mut Ex,
    init_func: I,
    data_func: D,
) -> Status
where
    Sh: Sync + ?Sized,
    Ex: ?Sized,
    I: Fn(&Sh, &mut Ex, usize) -> Status + Sync,
    D: Fn(&Sh, &ExclusiveSection<'_, Ex>, u32, usize) -> Status + Sync,
{
    let section = ExclusiveSection {
        lock: Mutex::new(()),
        value: UnsafeCell::new(exclusive),
    };
    let init = |num_threads: usize| -> Status {
        section.with(|exclusive| init_func(shared, exclusive, num_threads))
    };
    let data = |task: u32, thread: usize| -> Status { data_func(shared, &section, task, thread) };
    // `section` outlives the runner call and is shared only through the Sync
    // closures above; the caller's condition makes that sharing sound.
    run_on_pool(pool, begin, end, &init, &data)
}
