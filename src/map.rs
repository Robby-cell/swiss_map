//! The main [`SwissMap`] type.

use std::borrow::Borrow;
use std::fmt;
use std::hash::{BuildHasher, Hash, Hasher};
use std::marker::PhantomData;
use std::ops::Index;
use std::ptr;

use crate::RandomState;
use crate::alloc::{Allocator, Global};
use crate::ctrl::{EMPTY, is_full};
use crate::entry::{Entry, OccupiedEntry, VacantEntry};
use crate::iter::{Drain, IntoIter, Iter, IterMut, Keys, Values, ValuesMut};
use crate::raw_table::{RawTable, load_limit};

// Tiny indirection so we don't have to spell `crate::group::GROUP_WIDTH` everywhere.
use crate::group::GROUP_WIDTH as GROUP_WIDTH_AS_USIZE;

// ─────────────────────────────────────────────────────────────────────
//  SwissMap
// ─────────────────────────────────────────────────────────────────────

/// A flat hash map based on the Swiss-table design.
pub struct SwissMap<K, V, S = RandomState, A: Allocator = Global> {
    pub(crate) table: RawTable<(K, V), A>,
    pub(crate) build_hasher: S,
}

// SAFETY: Send/Sync propagate through the underlying RawTable.
unsafe impl<K: Send, V: Send, S: Send, A: Allocator + Send> Send for SwissMap<K, V, S, A> {}
unsafe impl<K: Sync, V: Sync, S: Sync, A: Allocator + Sync> Sync for SwissMap<K, V, S, A> {}

impl<K, V> SwissMap<K, V, RandomState, Global> {
    /// Create an empty map.
    pub fn new() -> Self {
        Self::with_hasher(RandomState::new())
    }

    /// Create an empty map with at least `capacity` pre-allocated slots.
    pub fn with_capacity(capacity: usize) -> Self {
        Self::with_capacity_and_hasher(capacity, RandomState::new())
    }
}

impl<K, V> Default for SwissMap<K, V, RandomState, Global> {
    fn default() -> Self {
        Self::new()
    }
}

impl<K, V, S: BuildHasher + Default> SwissMap<K, V, S, Global> {
    /// Create an empty map with a custom hasher builder.
    pub fn with_hasher(build_hasher: S) -> Self {
        Self {
            table: RawTable::<(K, V), Global>::new_in(Global::default()),
            build_hasher,
        }
    }

    /// Create an empty map with a capacity hint and custom hasher.
    pub fn with_capacity_and_hasher(capacity: usize, build_hasher: S) -> Self {
        Self {
            table: RawTable::<(K, V), Global>::with_capacity_in(capacity, Global::default()),
            build_hasher,
        }
    }
}

// Methods that don't need S: BuildHasher
impl<K, V, S, A: Allocator> SwissMap<K, V, S, A> {
    /// Number of key-value pairs in the map.
    #[inline]
    pub fn len(&self) -> usize {
        self.table.items
    }

    /// Returns `true` if the map contains no key-value pairs.
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.table.items == 0
    }

    /// The number of key-value pairs the map can hold without reallocating.
    #[inline]
    pub fn capacity(&self) -> usize {
        let cap = self.table.capacity();
        if cap == 0 { 0 } else { load_limit(cap) }
    }

    /// Remove all entries, retaining the allocated memory.
    pub fn clear(&mut self) {
        if self.table.is_empty_singleton() {
            return;
        }
        let cap = self.table.bucket_mask + 1;
        for i in 0..cap {
            // SAFETY: i < cap, in-bounds.
            if is_full(unsafe { self.table.ctrl_at(i) }) {
                // SAFETY: full slot → bucket is initialised.
                unsafe { self.table.bucket_ptr(i).drop_in_place() };
            }
        }
        // SAFETY: not the empty singleton → ctrl array has cap + GROUP_WIDTH bytes.
        unsafe {
            ptr::write_bytes(self.table.ctrl.as_ptr(), EMPTY, cap + GROUP_WIDTH_AS_USIZE);
        }
        self.table.items = 0;
        self.table.growth_left = load_limit(cap);
    }

    /// Retain only the entries for which `f` returns `true`.
    pub fn retain<F>(&mut self, mut f: F)
    where
        F: FnMut(&K, &mut V) -> bool,
    {
        if self.table.is_empty_singleton() {
            return;
        }
        let cap = self.table.bucket_mask + 1;
        for i in 0..cap {
            // SAFETY: i < cap, in-bounds.
            if is_full(unsafe { self.table.ctrl_at(i) }) {
                // SAFETY: full slot → bucket is initialised.
                let (k, v) = unsafe { &mut *self.table.bucket_ptr(i) };
                if !f(k, v) {
                    // SAFETY: full slot, will be marked DELETED.
                    unsafe { self.table.remove_at(i) };
                }
            }
        }
    }

    // ── Iterators ──────────────────────────────────────────────────────

    /// Iterate over `(&key, &value)` pairs.
    pub fn iter(&self) -> Iter<'_, K, V> {
        Iter {
            // SAFETY: iterator borrows the table for '_.
            inner: unsafe { self.table.iter() },
            _marker: PhantomData,
        }
    }

    /// Iterate over `(&key, &mut value)` pairs.
    pub fn iter_mut(&mut self) -> IterMut<'_, K, V> {
        IterMut {
            // SAFETY: see `iter`.
            inner: unsafe { self.table.iter() },
            _marker: PhantomData,
        }
    }

    /// Iterate over keys.
    pub fn keys(&self) -> Keys<'_, K, V> {
        Keys {
            inner: SwissMap::iter(self),
        }
    }

    /// Iterate over values.
    pub fn values(&self) -> Values<'_, K, V> {
        Values {
            inner: SwissMap::iter(self),
        }
    }

    /// Iterate over mutable references to values.
    pub fn values_mut(&mut self) -> ValuesMut<'_, K, V> {
        ValuesMut {
            inner: self.iter_mut(),
        }
    }

    /// Drain all entries.
    pub fn drain(&mut self) -> Drain<'_, K, V, S, A> {
        Drain {
            map: self,
            index: 0,
        }
    }
}

// Methods that need S: BuildHasher
impl<K, V, S: BuildHasher, A: Allocator> SwissMap<K, V, S, A> {
    /// Create an empty map with a custom hasher and allocator.
    pub fn with_hasher_in(build_hasher: S, alloc: A) -> Self {
        Self {
            table: RawTable::<(K, V), A>::new_in(alloc),
            build_hasher,
        }
    }

    /// Create an empty map with capacity, custom hasher, and custom allocator.
    pub fn with_capacity_hasher_in(capacity: usize, build_hasher: S, alloc: A) -> Self {
        Self {
            table: RawTable::<(K, V), A>::with_capacity_in(capacity, alloc),
            build_hasher,
        }
    }

    #[inline]
    fn make_hash<Q>(&self, key: &Q) -> u64
    where
        Q: Hash + ?Sized,
    {
        let mut h = self.build_hasher.build_hasher();
        key.hash(&mut h);
        h.finish()
    }

    /// Returns a reference to the value for `key`, or `None`.
    pub fn get<Q>(&self, key: &Q) -> Option<&V>
    where
        K: Borrow<Q>,
        Q: Hash + Eq + ?Sized,
    {
        let hash = self.make_hash(key);
        // SAFETY: table is alive for the duration of the closure.
        let index = unsafe { self.table.find(hash, |val| val.0.borrow() == key) }?;
        // SAFETY: index points to a live slot.
        Some(unsafe { &(*self.table.bucket_ptr(index)).1 })
    }

    /// Returns a mutable reference to the value for `key`, or `None`.
    pub fn get_mut<Q>(&mut self, key: &Q) -> Option<&mut V>
    where
        K: Borrow<Q>,
        Q: Hash + Eq + ?Sized,
    {
        let hash = self.make_hash(key);
        // SAFETY: see `get`.
        let index = unsafe { self.table.find(hash, |val| val.0.borrow() == key) }?;
        // SAFETY: see `get`.
        Some(unsafe { &mut (*self.table.bucket_ptr(index)).1 })
    }

    /// Returns the key-value pair for `key`, or `None`.
    pub fn get_key_value<Q>(&self, key: &Q) -> Option<(&K, &V)>
    where
        K: Borrow<Q>,
        Q: Hash + Eq + ?Sized,
    {
        let hash = self.make_hash(key);
        // SAFETY: see `get`.
        let index = unsafe { self.table.find(hash, |val| val.0.borrow() == key) }?;
        // SAFETY: see `get`.
        let (k, v) = unsafe { &*self.table.bucket_ptr(index) };
        Some((k, v))
    }

    /// Returns `true` if the map contains `key`.
    pub fn contains_key<Q>(&self, key: &Q) -> bool
    where
        K: Borrow<Q>,
        Q: Hash + Eq + ?Sized,
    {
        SwissMap::get(self, key).is_some()
    }

    /// Insert `key → value`.  Returns the old value if `key` was already present.
    pub fn insert(&mut self, key: K, value: V) -> Option<V>
    where
        K: Hash + Eq,
    {
        let hash = self.make_hash(&key);
        // SAFETY: table is alive for the duration of the closure.
        if let Some(index) = unsafe { self.table.find(hash, |val| &val.0 == &key) } {
            // SAFETY: index points to a live slot.
            let slot = unsafe { self.table.bucket_ptr(index) };
            let old = unsafe { ptr::read(&(*slot).1) };
            unsafe { ptr::write(&mut (*slot).1, value) };
            return Some(old);
        }

        // Manual extraction to disjoint borrows resolving closure borrow checks
        let table = &mut self.table;
        let build_hasher = &self.build_hasher;
        let hasher = |(k, _): &(K, V)| {
            let mut h = build_hasher.build_hasher();
            k.hash(&mut h);
            h.finish()
        };
        table.insert(hash, (key, value), hasher);
        None
    }

    /// Remove the entry for `key`, returning its value.
    pub fn remove<Q>(&mut self, key: &Q) -> Option<V>
    where
        K: Borrow<Q>,
        Q: Hash + Eq + ?Sized,
    {
        self.remove_entry(key).map(|(_, v)| v)
    }

    /// Remove the entry for `key`, returning the key-value pair.
    pub fn remove_entry<Q>(&mut self, key: &Q) -> Option<(K, V)>
    where
        K: Borrow<Q>,
        Q: Hash + Eq + ?Sized,
    {
        let hash = self.make_hash(key);
        // SAFETY: see `get`.
        let index = unsafe { self.table.find(hash, |val| val.0.borrow() == key) }?;
        // SAFETY: index points to a live slot.
        Some(unsafe { self.table.remove_at(index) })
    }

    /// Reserve space for `additional` more key-value pairs.
    pub fn reserve(&mut self, additional: usize)
    where
        K: Hash,
    {
        let table = &mut self.table;
        let build_hasher = &self.build_hasher;
        let hasher = |(k, _): &(K, V)| {
            let mut h = build_hasher.build_hasher();
            k.hash(&mut h);
            h.finish()
        };
        table.reserve(additional, hasher);
    }

    // ── Entry API ──────────────────────────────────────────────────────

    /// Get the entry for `key`, allowing in-place manipulation.
    pub fn entry(&mut self, key: K) -> Entry<'_, K, V, S, A>
    where
        K: Hash + Eq,
    {
        let hash = self.make_hash(&key);
        // SAFETY: table is alive for the duration of the closure.
        if let Some(index) = unsafe { self.table.find(hash, |val| &val.0 == &key) } {
            Entry::Occupied(OccupiedEntry {
                map: self,
                index,
                hash,
            })
        } else {
            Entry::Vacant(VacantEntry {
                map: self,
                key,
                hash,
            })
        }
    }
}

// ─────────────────────────────────────────────────────────────────────
//  IntoIterator
// ─────────────────────────────────────────────────────────────────────

impl<K, V, S, A: Allocator> IntoIterator for SwissMap<K, V, S, A> {
    type Item = (K, V);
    type IntoIter = IntoIter<K, V, A>;

    fn into_iter(self) -> Self::IntoIter {
        let items = self.table.items;
        // SAFETY: we move out of `self.table` and forget `self` so its Drop
        // doesn't run on the moved value.
        let table = unsafe {
            let t = ptr::read(&self.table);
            std::mem::forget(self);
            t
        };
        IntoIter {
            remaining: items,
            table,
            index: 0,
        }
    }
}

impl<'a, K, V, S, A: Allocator> IntoIterator for &'a SwissMap<K, V, S, A> {
    type Item = (&'a K, &'a V);
    type IntoIter = Iter<'a, K, V>;
    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

impl<'a, K, V, S, A: Allocator> IntoIterator for &'a mut SwissMap<K, V, S, A> {
    type Item = (&'a K, &'a mut V);
    type IntoIter = IterMut<'a, K, V>;
    fn into_iter(self) -> Self::IntoIter {
        self.iter_mut()
    }
}

// ─────────────────────────────────────────────────────────────────────
//  Trait impls
// ─────────────────────────────────────────────────────────────────────

impl<K: Clone + Hash + Eq, V: Clone, S: BuildHasher + Clone, A: Allocator + Clone> Clone
    for SwissMap<K, V, S, A>
{
    fn clone(&self) -> Self {
        let alloc = self.table.alloc.clone();
        let mut new_map = SwissMap {
            table: RawTable::with_capacity_in(self.len(), alloc),
            build_hasher: self.build_hasher.clone(),
        };
        for (k, v) in self.iter() {
            new_map.insert(k.clone(), v.clone());
        }
        new_map
    }
}

impl<K: fmt::Debug, V: fmt::Debug, S, A: Allocator> fmt::Debug for SwissMap<K, V, S, A> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_map().entries(self.iter()).finish()
    }
}

impl<K, V, S, A1, A2> PartialEq<SwissMap<K, V, S, A2>> for SwissMap<K, V, S, A1>
where
    K: Eq + Hash,
    V: PartialEq,
    S: BuildHasher,
    A1: Allocator,
    A2: Allocator,
{
    fn eq(&self, other: &SwissMap<K, V, S, A2>) -> bool {
        if self.len() != other.len() {
            return false;
        }
        self.iter()
            .all(|(k, v)| other.get(k).is_some_and(|ov| v == ov))
    }
}

impl<K, V, S, A> Eq for SwissMap<K, V, S, A>
where
    K: Eq + Hash,
    V: Eq,
    S: BuildHasher,
    A: Allocator,
{
}

impl<K, Q, V, S, A> Index<&Q> for SwissMap<K, V, S, A>
where
    K: Borrow<Q>,
    Q: Hash + Eq + ?Sized,
    S: BuildHasher,
    A: Allocator,
{
    type Output = V;
    fn index(&self, key: &Q) -> &V {
        self.get(key).expect("key not found in SwissMap")
    }
}

impl<K, V> FromIterator<(K, V)> for SwissMap<K, V, RandomState, Global>
where
    K: Hash + Eq,
{
    fn from_iter<I: IntoIterator<Item = (K, V)>>(iter: I) -> Self {
        let iter = iter.into_iter();
        let (lo, _) = iter.size_hint();
        let mut map = SwissMap::<K, V>::with_capacity(lo);
        for (k, v) in iter {
            map.insert(k, v);
        }
        map
    }
}

impl<K, V, S, A> Extend<(K, V)> for SwissMap<K, V, S, A>
where
    K: Hash + Eq,
    S: BuildHasher,
    A: Allocator,
{
    fn extend<I: IntoIterator<Item = (K, V)>>(&mut self, iter: I) {
        for (k, v) in iter {
            self.insert(k, v);
        }
    }
}

impl<'a, K, V, S, A> Extend<(&'a K, &'a V)> for SwissMap<K, V, S, A>
where
    K: Hash + Eq + Copy,
    V: Copy,
    S: BuildHasher,
    A: Allocator,
{
    fn extend<I: IntoIterator<Item = (&'a K, &'a V)>>(&mut self, iter: I) {
        for (k, v) in iter {
            self.insert(*k, *v);
        }
    }
}
