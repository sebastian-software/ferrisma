//! Bounded, RAII-tracked engine buffers and resize-plan admission.
//!
//! The limit covers engine-managed buffers and a conservative reservation for
//! resize planning. It does not claim to include all graph or runtime metadata,
//! decoder internals, OS allocations, or the caller-owned output sink. A shared
//! atomic counter allows concurrent plans to honor the same managed budget.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use crate::error::Error;

/// Cache-line-padded wrapper to prevent false sharing between frequently
/// mutated atomic counters and read-only configuration. 128 bytes matches
/// Apple Silicon M-series cache lines and is a multiple of x86-64's 64-byte
/// cache lines.
#[repr(align(128))]
#[derive(Debug)]
struct CachePadded<T>(T);

#[derive(Debug)]
struct State {
    limit: CachePadded<usize>,
    live: CachePadded<AtomicUsize>,
    peak: CachePadded<AtomicUsize>,
    allocations: CachePadded<AtomicUsize>,
    allocated_bytes: CachePadded<AtomicUsize>,
}

#[derive(Clone, Debug)]
pub(crate) struct MemoryBudget {
    state: Arc<State>,
}

#[derive(Debug, Clone, Copy)]
#[cfg_attr(
    not(test),
    allow(dead_code, reason = "diagnostic counters asserted by tests")
)]
pub(crate) struct MemorySnapshot {
    pub limit: usize,
    pub live: usize,
    pub peak: usize,
    pub allocations: usize,
    pub allocated_bytes: usize,
}

impl MemoryBudget {
    pub(crate) fn new(limit: usize) -> Self {
        Self {
            state: Arc::new(State {
                limit: CachePadded(limit),
                live: CachePadded(AtomicUsize::new(0)),
                peak: CachePadded(AtomicUsize::new(0)),
                allocations: CachePadded(AtomicUsize::new(0)),
                allocated_bytes: CachePadded(AtomicUsize::new(0)),
            }),
        }
    }

    pub(crate) fn snapshot(&self) -> MemorySnapshot {
        let live = self.state.live.0.load(Ordering::Acquire);
        let peak = self.state.peak.0.load(Ordering::Acquire).max(live);
        MemorySnapshot {
            limit: self.state.limit.0,
            live,
            peak,
            allocations: self.state.allocations.0.load(Ordering::Relaxed),
            allocated_bytes: self.state.allocated_bytes.0.load(Ordering::Relaxed),
        }
    }

    /// Remaining managed bytes currently available under the budget limit.
    pub(crate) fn available(&self) -> usize {
        self.state
            .limit
            .0
            .saturating_sub(self.state.live.0.load(Ordering::Acquire))
    }

    pub(crate) fn allocate(&self, bytes: usize) -> Result<ManagedBytes, Error> {
        self.allocate_typed(bytes)
    }

    /// Account for typed row storage (e.g. f32) as well as bytes.
    pub(crate) fn allocate_typed<T: Default + Clone>(
        &self,
        elements: usize,
    ) -> Result<ManagedBuffer<T>, Error> {
        let bytes = elements
            .checked_mul(std::mem::size_of::<T>())
            .ok_or(Error::GeometryOverflow)?;
        let reservation = self.reserve_bytes(bytes)?;
        let mut data = Vec::new();
        data.try_reserve_exact(elements)
            .map_err(|_| Error::AllocationFailed)?;
        data.resize(elements, T::default());
        self.state.allocations.0.fetch_add(1, Ordering::Relaxed);
        self.state
            .allocated_bytes
            .0
            .fetch_add(bytes, Ordering::Relaxed);
        Ok(ManagedBuffer { data, reservation })
    }

    /// [`Self::allocate_typed`] with the storage from `zeroed`, a component's
    /// fallible allocator of zeroed vectors, which can leave the pages of a
    /// large buffer untouched until they are written.
    #[cfg(feature = "jpeg-xl-read")]
    pub(crate) fn allocate_zeroed_by<T>(
        &self,
        elements: usize,
        zeroed: impl FnOnce(usize) -> Option<Vec<T>>,
    ) -> Result<ManagedBuffer<T>, Error> {
        let bytes = elements
            .checked_mul(std::mem::size_of::<T>())
            .ok_or(Error::GeometryOverflow)?;
        let reservation = self.reserve_bytes(bytes)?;
        let data = zeroed(elements).ok_or(Error::AllocationFailed)?;
        if data.len() != elements {
            return Err(Error::PlanInvariant);
        }
        self.state.allocations.0.fetch_add(1, Ordering::Relaxed);
        self.state
            .allocated_bytes
            .0
            .fetch_add(bytes, Ordering::Relaxed);
        Ok(ManagedBuffer { data, reservation })
    }

    /// Reserve the full element capacity up front under the budget without
    /// zero-filling it. Callers populate the buffer sequentially with
    /// `ManagedBuffer::extend_from_slice` or `ManagedBuffer::extend_exact`,
    /// which refuse growth beyond the reserved element count.
    pub(crate) fn allocate_with_capacity<T>(
        &self,
        capacity: usize,
    ) -> Result<ManagedBuffer<T>, Error> {
        if std::mem::size_of::<T>() == 0 {
            return Err(Error::PlanInvariant);
        }
        let bytes = capacity
            .checked_mul(std::mem::size_of::<T>())
            .ok_or(Error::GeometryOverflow)?;
        let reservation = self.reserve_bytes(bytes)?;
        let mut data = Vec::new();
        data.try_reserve_exact(capacity)
            .map_err(|_| Error::AllocationFailed)?;
        self.state.allocations.0.fetch_add(1, Ordering::Relaxed);
        self.state
            .allocated_bytes
            .0
            .fetch_add(bytes, Ordering::Relaxed);
        Ok(ManagedBuffer { data, reservation })
    }

    /// Allocate a budgeted buffer initialized directly from `src`, avoiding a
    /// redundant zero-fill before copying.
    pub(crate) fn allocate_copied<T: Copy>(&self, src: &[T]) -> Result<ManagedBuffer<T>, Error> {
        let bytes = src
            .len()
            .checked_mul(std::mem::size_of::<T>())
            .ok_or(Error::GeometryOverflow)?;
        let reservation = self.reserve_bytes(bytes)?;
        let mut data = Vec::new();
        data.try_reserve_exact(src.len())
            .map_err(|_| Error::AllocationFailed)?;
        data.extend_from_slice(src);
        self.state.allocations.0.fetch_add(1, Ordering::Relaxed);
        self.state
            .allocated_bytes
            .0
            .fetch_add(bytes, Ordering::Relaxed);
        Ok(ManagedBuffer { data, reservation })
    }

    /// Create an empty budgeted buffer (0 bytes reserved) that can grow
    /// incrementally via [`ManagedBuffer::try_extend_budgeted`] while charging
    /// every byte to this [`MemoryBudget`] before allocating.
    pub(crate) fn allocate_empty<T>(&self) -> ManagedBuffer<T> {
        ManagedBuffer {
            data: Vec::new(),
            reservation: Reservation {
                state: Arc::clone(&self.state),
                bytes: 0,
            },
        }
    }

    /// Charge memory that a component allocates on the engine's request and
    /// whose size the engine bounds, such as an encoder frame or resize plan.
    /// The reservation is released when the returned value is dropped.
    pub(crate) fn reserve_external(&self, bytes: usize) -> Result<ExternalReservation, Error> {
        Ok(ExternalReservation {
            reservation: self.reserve_bytes(bytes)?,
        })
    }

    fn reserve_bytes(&self, bytes: usize) -> Result<Reservation, Error> {
        let mut live = self.state.live.0.load(Ordering::Acquire);
        let limit = self.state.limit.0;
        let next = loop {
            let available = limit.saturating_sub(live);
            if bytes > available {
                return Err(Error::BudgetExceeded {
                    requested: bytes,
                    available,
                });
            }
            let next = live.checked_add(bytes).ok_or(Error::GeometryOverflow)?;
            match self.state.live.0.compare_exchange_weak(
                live,
                next,
                Ordering::AcqRel,
                Ordering::Acquire,
            ) {
                Ok(_) => break next,
                Err(observed) => live = observed,
            }
        };

        // The reservation, not the operating system allocation, defines
        // our managed-memory high-water mark. `peak` is monotonically
        // non-decreasing, so a shared Acquire read avoids exclusive RMW
        // cache-line bouncing once steady-state peak is reached.
        if next > self.state.peak.0.load(Ordering::Acquire) {
            self.state.peak.0.fetch_max(next, Ordering::AcqRel);
        }

        // On allocation failure the reservation automatically releases its bytes.
        Ok(Reservation {
            state: Arc::clone(&self.state),
            bytes,
        })
    }
}

/// Allocate planning metadata fallibly. The caller must hold its planning
/// reservation for at least as long as the returned vector is alive.
pub(crate) fn try_vec<T>(capacity: usize) -> Result<Vec<T>, Error> {
    let mut values = Vec::new();
    values
        .try_reserve_exact(capacity)
        .map_err(|_| Error::AllocationFailed)?;
    Ok(values)
}

pub(crate) fn try_filled_vec<T: Clone>(count: usize, value: T) -> Result<Vec<T>, Error> {
    let mut values = try_vec(count)?;
    values.resize(count, value);
    Ok(values)
}

/// Budgeted bytes owned by another component (see `reserve_external`).
#[derive(Debug)]
pub(crate) struct ExternalReservation {
    // Held for its `Drop`, which releases the bytes.
    #[allow(dead_code)]
    reservation: Reservation,
}

#[derive(Debug)]
struct Reservation {
    state: Arc<State>,
    bytes: usize,
}

impl Drop for Reservation {
    fn drop(&mut self) {
        if self.bytes > 0 {
            self.state.live.0.fetch_sub(self.bytes, Ordering::AcqRel);
        }
    }
}

impl Reservation {
    fn merge(&mut self, mut other: Self) {
        self.bytes = self.bytes.saturating_add(other.bytes);
        other.bytes = 0;
    }
}

pub(crate) type ManagedBytes = ManagedBuffer<u8>;

pub(crate) struct ManagedBuffer<T> {
    // Released before `reservation` (field drop order) to avoid prematurely
    // advertising available memory while the allocation is still live.
    data: Vec<T>,
    reservation: Reservation,
}

impl<T> ManagedBuffer<T> {
    pub(crate) fn as_slice(&self) -> &[T] {
        &self.data
    }

    pub(crate) fn as_mut_slice(&mut self) -> &mut [T] {
        &mut self.data
    }

    /// Exact byte count charged to the owning [`MemoryBudget`].
    #[cfg(any(test, feature = "jpeg-xl-write"))]
    pub(crate) fn reserved_bytes(&self) -> usize {
        self.reservation.bytes
    }

    #[cfg(any(
        test,
        feature = "jpeg-read",
        feature = "webp-write",
        feature = "jpeg-xl-write"
    ))]
    fn reserved_elements(&self) -> usize {
        let elem_size = std::mem::size_of::<T>();
        if elem_size == 0 {
            return 0;
        }
        self.reservation.bytes / elem_size
    }

    /// Append `slice` into capacity already charged to [`MemoryBudget`].
    /// Refuses growth past the reserved element count so the underlying
    /// vector can never reallocate beyond its budget reservation.
    #[cfg(any(
        test,
        feature = "jpeg-read",
        feature = "webp-write",
        feature = "jpeg-xl-write"
    ))]
    pub(crate) fn extend_from_slice(&mut self, slice: &[T]) -> Result<(), Error>
    where
        T: Copy,
    {
        if self
            .data
            .len()
            .checked_add(slice.len())
            .is_none_or(|next| next > self.reserved_elements())
        {
            return Err(Error::PlanInvariant);
        }
        self.data.extend_from_slice(slice);
        Ok(())
    }

    /// Append an exact-size iterator into capacity already charged to
    /// [`MemoryBudget`], failing closed if it would exceed the reserved
    /// element count.
    #[cfg(any(test, feature = "webp-write"))]
    pub(crate) fn extend_exact<I>(&mut self, iter: I) -> Result<(), Error>
    where
        I: ExactSizeIterator<Item = T>,
    {
        let add = iter.len();
        if self
            .data
            .len()
            .checked_add(add)
            .is_none_or(|next| next > self.reserved_elements())
        {
            return Err(Error::PlanInvariant);
        }
        self.data.extend(iter);
        Ok(())
    }

    /// Grow the underlying buffer under `budget` before copying `slice` into
    /// it, charging the exact capacity delta to `MemoryBudget` before any heap
    /// reallocation so decompressed streams never bypass budget accounting or
    /// allocate a duplicate copy.
    pub(crate) fn try_extend_budgeted(
        &mut self,
        budget: &MemoryBudget,
        slice: &[u8],
    ) -> Result<(), Error>
    where
        T: From<u8>,
    {
        if std::mem::size_of::<T>() != 1 {
            return Err(Error::PlanInvariant);
        }
        let needed_len = self
            .data
            .len()
            .checked_add(slice.len())
            .ok_or(Error::GeometryOverflow)?;
        if needed_len > self.reservation.bytes {
            let desired = if self.reservation.bytes == 0 {
                needed_len.max(4096)
            } else {
                self.reservation.bytes.saturating_mul(2).max(needed_len)
            };
            let max_fit = self.reservation.bytes.saturating_add(budget.available());
            let target_cap = desired.min(max_fit).max(needed_len);
            let extra = target_cap - self.reservation.bytes;
            let extra_res = budget.reserve_bytes(extra)?;
            let additional = target_cap.saturating_sub(self.data.len());
            self.data
                .try_reserve_exact(additional)
                .map_err(|_| Error::AllocationFailed)?;
            if self.reservation.bytes == 0 {
                budget.state.allocations.0.fetch_add(1, Ordering::Relaxed);
            }
            budget
                .state
                .allocated_bytes
                .0
                .fetch_add(extra, Ordering::Relaxed);
            self.reservation.merge(extra_res);
        }
        self.data.extend(slice.iter().copied().map(T::from));
        Ok(())
    }

    /// Shrink any unused capacity and release reclaimed bytes back to
    /// [`MemoryBudget`].
    pub(crate) fn shrink_to_fit_budgeted(&mut self) {
        self.data.shrink_to_fit();
        let actual_bytes = self
            .data
            .capacity()
            .saturating_mul(std::mem::size_of::<T>());
        if actual_bytes < self.reservation.bytes {
            let release = self.reservation.bytes - actual_bytes;
            self.reservation
                .state
                .live
                .0
                .fetch_sub(release, Ordering::AcqRel);
            self.reservation.bytes = actual_bytes;
        }
    }

    /// Remove the first `prefix_len` elements in place without reallocating.
    #[cfg(any(test, feature = "jpeg-xl-read"))]
    pub(crate) fn drain_prefix(&mut self, prefix_len: usize) {
        let n = prefix_len.min(self.data.len());
        self.data.drain(..n);
    }
}

impl<T> std::fmt::Debug for ManagedBuffer<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ManagedBytes")
            .field("len", &self.data.len())
            .field("reservation", &self.reservation.bytes)
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::{CachePadded, MemoryBudget, State};
    use std::sync::atomic::AtomicUsize;

    #[test]
    fn budget_atomics_are_cache_line_padded() {
        assert_eq!(std::mem::align_of::<CachePadded<AtomicUsize>>(), 128);
        assert_eq!(std::mem::align_of::<CachePadded<usize>>(), 128);
        assert!(std::mem::size_of::<State>() >= 5 * 128);
    }

    #[test]
    fn allocate_copied_preserves_bytes_and_accounting() {
        let budget = MemoryBudget::new(1024);
        let src = [10_u8, 20, 30, 40, 50];
        let buf = budget.allocate_copied(&src).unwrap();
        assert_eq!(buf.as_slice(), &src);
        let snap = budget.snapshot();
        assert_eq!(snap.live, 5);
        assert_eq!(snap.peak, 5);
        assert_eq!(snap.allocations, 1);
        assert_eq!(snap.allocated_bytes, 5);
        drop(buf);
        assert_eq!(budget.snapshot().live, 0);
        assert_eq!(budget.snapshot().peak, 5);
    }

    #[cfg(feature = "jpeg-xl-read")]
    #[test]
    fn allocate_zeroed_by_charges_like_allocate_typed_and_reports_failure() {
        use crate::error::Error;

        let budget = MemoryBudget::new(1024);
        let buf = budget
            .allocate_zeroed_by(100, |count| Some(vec![0_f32; count]))
            .unwrap();
        assert_eq!(buf.as_slice(), &[0.0; 100]);
        let snap = budget.snapshot();
        assert_eq!(
            (snap.live, snap.allocations, snap.allocated_bytes),
            (400, 1, 400)
        );
        drop(buf);

        // The budget is checked before the allocator runs, and a failure or a
        // wrong length releases the reservation.
        assert!(matches!(
            budget.allocate_zeroed_by::<f32>(257, |_| unreachable!()),
            Err(Error::BudgetExceeded { .. })
        ));
        assert!(matches!(
            budget.allocate_zeroed_by::<f32>(100, |_| None),
            Err(Error::AllocationFailed)
        ));
        assert!(matches!(
            budget.allocate_zeroed_by(100, |_| Some(vec![0_f32; 99])),
            Err(Error::PlanInvariant)
        ));
        assert_eq!(budget.snapshot().live, 0);
        assert_eq!(budget.snapshot().allocations, 1);
    }

    #[test]
    fn allocate_with_capacity_charges_upfront_and_enforces_reserved_bound() {
        let budget = MemoryBudget::new(1024);
        let mut buf = budget.allocate_with_capacity::<u32>(4).unwrap();
        assert_eq!(buf.as_slice().len(), 0);
        assert_eq!(buf.reserved_bytes(), 16);
        let snap = budget.snapshot();
        assert_eq!(snap.live, 16);
        assert_eq!(snap.peak, 16);
        assert_eq!(snap.allocations, 1);
        assert_eq!(snap.allocated_bytes, 16);

        buf.extend_from_slice(&[1, 2]).unwrap();
        buf.extend_exact([3_u32, 4].into_iter()).unwrap();
        assert_eq!(buf.as_slice(), &[1, 2, 3, 4]);
        assert!(matches!(
            buf.extend_from_slice(&[5]),
            Err(crate::error::Error::PlanInvariant)
        ));
        assert!(matches!(
            buf.extend_exact([5_u32].into_iter()),
            Err(crate::error::Error::PlanInvariant)
        ));
        assert_eq!(buf.as_slice(), &[1, 2, 3, 4]);
        drop(buf);
        assert_eq!(budget.snapshot().live, 0);
        assert_eq!(budget.snapshot().peak, 16);
    }

    #[test]
    fn concurrent_reservations_keep_peak_exact_and_monotonic() {
        let budget = MemoryBudget::new(1 << 20);
        std::thread::scope(|scope| {
            for _ in 0..8 {
                let budget = budget.clone();
                scope.spawn(move || {
                    for _ in 0..200 {
                        let a = budget.allocate_typed::<u32>(64).unwrap();
                        let b = budget.allocate_copied(&[1_u8; 128]).unwrap();
                        let snap = budget.snapshot();
                        assert!(snap.peak >= snap.live);
                        assert!(snap.peak <= snap.limit);
                        drop(a);
                        drop(b);
                    }
                });
            }
        });
        let final_snap = budget.snapshot();
        assert_eq!(final_snap.live, 0);
        assert!(final_snap.peak >= 64 * 4 + 128);
        assert_eq!(final_snap.allocations, 8 * 200 * 2);
    }

    #[test]
    fn budgeted_streaming_growth_charges_deltas_and_enforces_limit() {
        let budget = MemoryBudget::new(6000);
        let mut buf = budget.allocate_empty::<u8>();
        assert_eq!(budget.snapshot().live, 0);

        buf.try_extend_budgeted(&budget, &[1_u8; 1000]).unwrap();
        assert_eq!(buf.as_slice().len(), 1000);
        assert_eq!(budget.snapshot().live, 4096);

        // Next chunk fits near the remaining budget ceiling without overshooting.
        buf.try_extend_budgeted(&budget, &[2_u8; 5000]).unwrap();
        assert_eq!(buf.as_slice().len(), 6000);
        assert_eq!(budget.snapshot().live, 6000);

        // Exceeding the budget fails closed without growing the buffer.
        assert!(matches!(
            buf.try_extend_budgeted(&budget, &[3_u8]),
            Err(crate::error::Error::BudgetExceeded { .. })
        ));
        assert_eq!(buf.as_slice().len(), 6000);

        buf.drain_prefix(1000);
        assert_eq!(buf.as_slice().len(), 5000);
        assert_eq!(buf.as_slice()[0], 2);

        drop(buf);
        assert_eq!(budget.snapshot().live, 0);
        assert_eq!(budget.snapshot().peak, 6000);
    }
}
