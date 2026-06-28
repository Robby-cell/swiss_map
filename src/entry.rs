//! Entry API for [`SwissMap`](crate::SwissMap).

use std::hash::{BuildHasher, Hash, Hasher};
use std::mem;

use crate::RandomState;
use crate::alloc::Allocator;
use crate::map::SwissMap;

/// A view into a single entry in the map, obtained via [`SwissMap::entry`].
pub enum Entry<'a, K, V, S = RandomState, A: Allocator = crate::Global> {
    /// An occupied entry.
    Occupied(OccupiedEntry<'a, K, V, S, A>),
    /// A vacant entry.
    Vacant(VacantEntry<'a, K, V, S, A>),
}

/// A view into an occupied entry.
pub struct OccupiedEntry<'a, K, V, S = RandomState, A: Allocator = crate::Global> {
    pub(crate) map: &'a mut SwissMap<K, V, S, A>,
    pub(crate) index: usize,
    #[allow(dead_code)]
    pub(crate) hash: u64,
}

/// A view into a vacant entry.
pub struct VacantEntry<'a, K, V, S = RandomState, A: Allocator = crate::Global> {
    pub(crate) map: &'a mut SwissMap<K, V, S, A>,
    pub(crate) key: K,
    pub(crate) hash: u64,
}

impl<'a, K, V, S: BuildHasher, A: Allocator> Entry<'a, K, V, S, A> {
    /// Return a reference to the value, inserting `default` if vacant.
    pub fn or_insert(self, default: V) -> &'a mut V
    where
        K: Hash,
    {
        match self {
            Entry::Occupied(e) => e.into_mut(),
            Entry::Vacant(e) => e.insert(default),
        }
    }

    /// Return a reference to the value, inserting `f()` if vacant.
    pub fn or_insert_with(self, f: impl FnOnce() -> V) -> &'a mut V
    where
        K: Hash,
    {
        match self {
            Entry::Occupied(e) => e.into_mut(),
            Entry::Vacant(e) => e.insert(f()),
        }
    }

    /// Return a reference to the value, inserting `Default::default()` if vacant.
    pub fn or_default(self) -> &'a mut V
    where
        V: Default,
        K: Hash,
    {
        self.or_insert_with(V::default)
    }

    /// Return a reference to the value, inserting `f(key)` if vacant.
    pub fn or_insert_with_key(self, f: impl FnOnce(&K) -> V) -> &'a mut V
    where
        K: Hash,
    {
        match self {
            Entry::Occupied(e) => e.into_mut(),
            Entry::Vacant(e) => {
                let v = f(&e.key);
                e.insert(v)
            }
        }
    }

    /// Apply `f` to the value if occupied.
    pub fn and_modify(self, f: impl FnOnce(&mut V)) -> Self {
        match self {
            Entry::Occupied(mut e) => {
                f(e.get_mut());
                Entry::Occupied(e)
            }
            Entry::Vacant(e) => Entry::Vacant(e),
        }
    }

    /// Return a reference to the key.
    pub fn key(&self) -> &K {
        match self {
            Entry::Occupied(e) => e.key(),
            Entry::Vacant(e) => e.key(),
        }
    }
}

impl<'a, K, V, S: BuildHasher, A: Allocator> OccupiedEntry<'a, K, V, S, A> {
    /// Reference to the key.
    pub fn key(&self) -> &K {
        // SAFETY: index points to a live slot.
        unsafe { &(*self.map.table.bucket_ptr(self.index)).0 }
    }

    /// Reference to the value.
    pub fn get(&self) -> &V {
        // SAFETY: see `key`.
        unsafe { &(*self.map.table.bucket_ptr(self.index)).1 }
    }

    /// Mutable reference to the value.
    pub fn get_mut(&mut self) -> &mut V {
        // SAFETY: see `key`.
        unsafe { &mut (*self.map.table.bucket_ptr(self.index)).1 }
    }

    /// Convert into a mutable reference with the entry's lifetime.
    pub fn into_mut(self) -> &'a mut V {
        // SAFETY: see `key`.
        unsafe { &mut (*self.map.table.bucket_ptr(self.index)).1 }
    }

    /// Replace the value and return the old one.
    pub fn insert(&mut self, value: V) -> V {
        mem::replace(self.get_mut(), value)
    }

    /// Remove the entry and return the value.
    pub fn remove(self) -> V {
        // SAFETY: index is a live slot.
        unsafe { self.map.table.remove_at(self.index) }.1
    }

    /// Remove the entry and return the key-value pair.
    pub fn remove_entry(self) -> (K, V) {
        // SAFETY: see `remove`.
        unsafe { self.map.table.remove_at(self.index) }
    }
}

impl<'a, K, V, S: BuildHasher, A: Allocator> VacantEntry<'a, K, V, S, A> {
    /// Reference to the key.
    pub fn key(&self) -> &K {
        &self.key
    }

    /// Take the key.
    pub fn into_key(self) -> K {
        self.key
    }

    /// Insert `value` and return a mutable reference to it.
    pub fn insert(self, value: V) -> &'a mut V
    where
        K: Hash,
    {
        let hash = self.hash;

        let table = &mut self.map.table;
        let build_hasher = &self.map.build_hasher;
        let hasher = |(k, _): &(K, V)| {
            let mut h = build_hasher.build_hasher();
            k.hash(&mut h);
            h.finish()
        };
        let index = table.insert(hash, (self.key, value), hasher);
        // SAFETY: we just inserted at `index`.
        unsafe { &mut (*table.bucket_ptr(index)).1 }
    }
}
