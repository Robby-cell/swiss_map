//! The untyped core of a Swiss-table: `RawTable<T, A>`.
//!
//! Memory layout (two separate allocations):
//!
//! ```text
//! ctrl ──►  [ ctrl_0 | … | ctrl_{cap-1} | mirror_0 | … | mirror_{GW-1} ]
//!                                                            ^^^^^^^^^^^^^^^^^
//!                            GROUP_WIDTH shadow bytes that mirror ctrl[0..GW]
//!                            so a GROUP_WIDTH-wide SIMD load is always in-bounds.
//!
//! buckets ──►  [ T_0 | T_1 | … | T_{cap-1} ]   (MaybeUninit<T> slots)
//! ```

use std::alloc::Layout;
use std::mem::{self, MaybeUninit};
use std::ptr::{self, NonNull};

use crate::alloc::Allocator;
use crate::ctrl::{EMPTY, EMPTY_CTRL, h2, is_full};
use crate::group::{GROUP_WIDTH, Group};
use crate::probe::ProbeSeq;
use crate::raw_iter::RawIter;

// ─────────────────────────────────────────────────────────────────────
//  Helpers
// ─────────────────────────────────────────────────────────────────────

/// Maximum items for a table of `cap` buckets at 7/8 load.
#[inline]
pub(crate) const fn load_limit(cap: usize) -> usize {
    cap / 8 * 7
}

/// Smallest power-of-two capacity that can hold `items` at 7/8 load.
#[inline]
pub(crate) fn capacity_for_items(items: usize) -> usize {
    let needed = items.saturating_add(items / 7 + 1);
    needed.next_power_of_two().max(GROUP_WIDTH)
}

#[cold]
#[inline(never)]
fn handle_alloc_error(layout: Layout) -> ! {
    std::alloc::handle_alloc_error(layout)
}

// ─────────────────────────────────────────────────────────────────────
//  RawTable
// ─────────────────────────────────────────────────────────────────────

pub(crate) struct RawTable<T, A: Allocator> {
    /// Pointer to the control-byte array.
    pub(crate) ctrl: NonNull<u8>,
    /// Pointer to the bucket (value) array.  May be dangling when `bucket_mask == 0`
    /// (empty sentinel) or when `T` is a ZST.
    pub(crate) buckets: NonNull<MaybeUninit<T>>,
    /// `capacity − 1`, or 0 for the empty singleton.
    pub(crate) bucket_mask: usize,
    /// Number of live key-value pairs.
    pub(crate) items: usize,
    /// Remaining insertions before a resize is needed.
    /// Tracks both live items and tombstones against the 7/8 load threshold.
    pub(crate) growth_left: usize,
    /// The allocator used for this table.
    pub(crate) alloc: A,
}

unsafe impl<T: Send, A: Allocator + Send> Send for RawTable<T, A> {}
unsafe impl<T: Sync, A: Allocator + Sync> Sync for RawTable<T, A> {}

impl<T, A: Allocator + Default> Default for RawTable<T, A> {
    fn default() -> Self {
        Self::new_in(A::default())
    }
}

impl<T, A: Allocator> RawTable<T, A> {
    // ── Construction ───────────────────────────────────────────────────

    pub(crate) fn new_in(alloc: A) -> Self {
        RawTable {
            // SAFETY: EMPTY_CTRL is a valid static array of EMPTY bytes.
            ctrl: unsafe { NonNull::new_unchecked(EMPTY_CTRL.as_ptr() as *mut u8) },
            buckets: NonNull::dangling(),
            bucket_mask: 0,
            items: 0,
            growth_left: 0,
            alloc,
        }
    }

    pub(crate) fn with_capacity_in(capacity: usize, alloc: A) -> Self {
        if capacity == 0 {
            return Self::new_in(alloc);
        }
        let cap = capacity_for_items(capacity);
        let mut t = Self::new_in(alloc);
        // SAFETY: `t` is the empty singleton.
        unsafe { t.alloc_table(cap) };
        t
    }

    // ── Accessors ──────────────────────────────────────────────────────

    #[inline]
    pub(crate) fn capacity(&self) -> usize {
        if self.is_empty_singleton() {
            0
        } else {
            self.bucket_mask + 1
        }
    }

    #[inline]
    pub(crate) fn is_empty_singleton(&self) -> bool {
        // The empty sentinel uses the static EMPTY_CTRL array.
        self.ctrl.as_ptr() == EMPTY_CTRL.as_ptr() as *mut u8
    }

    #[inline]
    pub(crate) unsafe fn ctrl_at(&self, index: usize) -> u8 {
        unsafe { *self.ctrl.as_ptr().add(index) }
    }

    /// Set `ctrl[index]` and update the GROUP_WIDTH mirror at `ctrl[cap + index]`
    /// (if `index < GROUP_WIDTH`).
    #[inline]
    pub(crate) unsafe fn set_ctrl(&self, index: usize, ctrl: u8) {
        let cap = self.bucket_mask + 1;
        unsafe {
            *self.ctrl.as_ptr().add(index) = ctrl;
            if index < GROUP_WIDTH {
                *self.ctrl.as_ptr().add(cap + index) = ctrl;
            }
        }
    }

    #[inline]
    pub(crate) unsafe fn bucket_ptr(&self, index: usize) -> *mut T {
        unsafe { self.buckets.as_ptr().add(index).cast::<T>() }
    }

    // ── Core probe operations ──────────────────────────────────────────

    /// Find the slot index for a key that satisfies `eq`, or `None`.
    pub(crate) unsafe fn find(&self, hash: u64, mut eq: impl FnMut(&T) -> bool) -> Option<usize> {
        if self.is_empty_singleton() {
            return None;
        }
        let h2b = h2(hash);
        let mut probe = ProbeSeq::new(hash, self.bucket_mask);
        loop {
            // SAFETY: probe.pos is in-bounds for the ctrl array.
            let group = unsafe { Group::load(self.ctrl.as_ptr().add(probe.pos)) };
            for bit in group.match_byte(h2b) {
                let index = (probe.pos + bit) & self.bucket_mask;
                // SAFETY: index is in-bounds for the bucket array.
                if unsafe { eq(&*self.bucket_ptr(index)) } {
                    return Some(index);
                }
            }
            if group.match_empty().any() {
                return None;
            }
            probe.advance();
        }
    }

    /// Find an empty-or-deleted slot for insertion at `hash`.
    fn find_insert_slot(&self, hash: u64) -> usize {
        let mut probe = ProbeSeq::new(hash, self.bucket_mask);
        loop {
            // SAFETY: probe.pos is in-bounds for the ctrl array.
            let group = unsafe { Group::load(self.ctrl.as_ptr().add(probe.pos)) };
            if let Some(bit) = group.match_empty_or_deleted().lowest() {
                return (probe.pos + bit) & self.bucket_mask;
            }
            probe.advance();
        }
    }

    // ── Insert / remove ────────────────────────────────────────────────

    /// Insert `val` at `index` with `hash`.  Manages growth_left; does NOT check
    /// capacity – caller must ensure `growth_left > 0` (or handle tombstone reuse).
    unsafe fn write_at(&mut self, index: usize, hash: u64, val: T) {
        let was_empty = unsafe { self.ctrl_at(index) } == EMPTY;
        if was_empty {
            // Only empty→full consumes a threshold slot.
            debug_assert!(self.growth_left > 0, "growth_left underflow");
            self.growth_left -= 1;
        }
        unsafe {
            self.set_ctrl(index, h2(hash));
            self.bucket_ptr(index).write(val);
        }
        self.items += 1;
    }

    /// Remove the item at `index` and return it.
    pub(crate) unsafe fn remove_at(&mut self, index: usize) -> T {
        unsafe {
            self.set_ctrl(index, crate::ctrl::DELETED);
            let val = self.bucket_ptr(index).read();
            self.items -= 1;
            val
        }
    }

    // ── High-level insert (with optional resize) ───────────────────────

    /// Insert `val` associated with `hash`, growing the table if needed.
    /// `hasher` re-hashes existing items during resize.
    ///
    /// Returns the slot index where `val` was placed.
    pub(crate) fn insert(&mut self, hash: u64, val: T, hasher: impl Fn(&T) -> u64) -> usize {
        if self.growth_left == 0 {
            // SAFETY: hasher matches the original insertion hashes.
            unsafe { self.grow(&hasher) };
        }
        let slot = self.find_insert_slot(hash);
        unsafe { self.write_at(slot, hash, val) };
        slot
    }

    // ── Memory management ──────────────────────────────────────────────

    /// Allocate fresh ctrl + bucket arrays for `cap` slots.
    ///
    /// # Safety
    /// `self` must currently be the empty singleton (or already freed).
    unsafe fn alloc_table(&mut self, cap: usize) {
        debug_assert!(cap.is_power_of_two());
        debug_assert!(cap >= GROUP_WIDTH);

        // ctrl: cap + GROUP_WIDTH bytes, all set to EMPTY
        let ctrl_layout =
            Layout::from_size_align(cap + GROUP_WIDTH, 1).expect("ctrl layout overflow");
        let ctrl_ptr = self
            .alloc
            .allocate(ctrl_layout)
            .unwrap_or_else(|_| handle_alloc_error(ctrl_layout));
        let ctrl = unsafe { NonNull::new_unchecked(ctrl_ptr.as_ptr().cast::<u8>()) };
        unsafe { ptr::write_bytes(ctrl.as_ptr(), EMPTY, cap + GROUP_WIDTH) };

        // buckets: cap * size_of::<T>() bytes (uninit)
        let buckets = if mem::size_of::<T>() == 0 {
            NonNull::dangling()
        } else {
            let data_layout = Layout::array::<MaybeUninit<T>>(cap).expect("bucket layout overflow");
            let data_ptr = self
                .alloc
                .allocate(data_layout)
                .unwrap_or_else(|_| handle_alloc_error(data_layout));
            unsafe { NonNull::new_unchecked(data_ptr.as_ptr().cast::<MaybeUninit<T>>()) }
        };

        self.ctrl = ctrl;
        self.buckets = buckets;
        self.bucket_mask = cap - 1;
        self.growth_left = load_limit(cap);
        // items stays as-is (caller sets it)
    }

    /// Free ctrl + bucket arrays.  No-op for the empty singleton.
    unsafe fn free_table(&mut self) {
        if self.is_empty_singleton() {
            return;
        }
        let cap = self.bucket_mask + 1;
        unsafe {
            // free ctrl
            let ctrl_layout = Layout::from_size_align(cap + GROUP_WIDTH, 1).unwrap();
            self.alloc.deallocate(self.ctrl, ctrl_layout);

            // free buckets (no-op for ZSTs)
            if mem::size_of::<T>() > 0 {
                let data_layout = Layout::array::<MaybeUninit<T>>(cap).unwrap();
                self.alloc
                    .deallocate(self.buckets.cast::<u8>(), data_layout);
            }
        }
    }

    /// Grow the table (double capacity, or start at GROUP_WIDTH) and rehash.
    ///
    /// # Safety
    /// `hasher` must produce the same hash values as the original insertions.
    unsafe fn grow(&mut self, hasher: &impl Fn(&T) -> u64) {
        let old_cap = self.capacity();
        let new_cap = if old_cap == 0 {
            GROUP_WIDTH
        } else {
            old_cap * 2
        };

        // Save old state
        let old_ctrl = self.ctrl;
        let old_buckets = self.buckets;

        // Allocate new storage
        unsafe { self.alloc_table(new_cap) };
        self.items = 0;

        // Rehash live items from old table
        if old_cap > 0 {
            for i in 0..old_cap {
                // SAFETY: i < old_cap, so this ctrl read is in-bounds.
                let ctrl_byte = unsafe { *old_ctrl.as_ptr().add(i) };
                if is_full(ctrl_byte) {
                    // Read the value (moves it out of old table)
                    // SAFETY: full slot → bucket is initialised.
                    let val = unsafe { old_buckets.as_ptr().add(i).cast::<T>().read() };
                    let hash = hasher(&val);
                    let slot = self.find_insert_slot(hash);
                    // SAFETY: slot is empty/deleted, growth_left > 0.
                    unsafe { self.write_at(slot, hash, val) };
                }
            }

            // Free old storage
            if !Self::ptr_is_empty_sentinel(old_ctrl) {
                let ctrl_layout = Layout::from_size_align(old_cap + GROUP_WIDTH, 1).unwrap();
                unsafe { self.alloc.deallocate(old_ctrl, ctrl_layout) };

                if mem::size_of::<T>() > 0 {
                    let data_layout = Layout::array::<MaybeUninit<T>>(old_cap).unwrap();
                    unsafe { self.alloc.deallocate(old_buckets.cast::<u8>(), data_layout) };
                }
            }
        }
    }

    /// Reserve space for at least `additional` more items, rehashing if needed.
    pub(crate) fn reserve(&mut self, additional: usize, hasher: impl Fn(&T) -> u64) {
        if additional > self.growth_left {
            // SAFETY: hasher matches original insertions.
            unsafe { self.reserve_slow(additional, &hasher) };
        }
    }

    unsafe fn reserve_slow(&mut self, additional: usize, hasher: &impl Fn(&T) -> u64) {
        let new_items = self.items + additional;
        let new_cap = capacity_for_items(new_items);
        if new_cap > self.capacity() {
            // SAFETY: hasher matches original insertions.
            unsafe { self.grow(hasher) };
            while load_limit(self.capacity()) < new_items {
                // SAFETY: see above.
                unsafe { self.grow(hasher) };
            }
        }
    }

    #[inline]
    fn ptr_is_empty_sentinel(ctrl: NonNull<u8>) -> bool {
        ctrl.as_ptr() == EMPTY_CTRL.as_ptr() as *mut u8
    }

    // ── Raw iteration support ──────────────────────────────────────────

    /// Create a raw iterator over all live slots.
    ///
    /// # Safety
    /// The iterator must not outlive `self`, and the table must not be modified
    /// while the iterator is alive.
    pub(crate) unsafe fn iter(&self) -> RawIter<T> {
        let cap = self.capacity();
        if cap == 0 {
            return RawIter {
                ctrl: self.ctrl.as_ptr(),
                data: self.buckets.as_ptr().cast::<T>(),
                end: self.ctrl.as_ptr(),
                remaining: 0,
            };
        }
        RawIter {
            ctrl: self.ctrl.as_ptr(),
            data: self.buckets.as_ptr().cast::<T>(),
            end: unsafe { self.ctrl.as_ptr().add(cap) },
            remaining: self.items,
        }
    }
}

impl<T, A: Allocator> Drop for RawTable<T, A> {
    fn drop(&mut self) {
        if !self.is_empty_singleton() {
            let cap = self.bucket_mask + 1;
            if mem::needs_drop::<T>() {
                for i in 0..cap {
                    // SAFETY: i < cap, in-bounds.
                    if is_full(unsafe { self.ctrl_at(i) }) {
                        // SAFETY: full slot → bucket is initialised.
                        unsafe { self.bucket_ptr(i).drop_in_place() };
                    }
                }
            }
            // SAFETY: not the empty singleton → both arrays were allocated.
            unsafe { self.free_table() };
        }
    }
}
