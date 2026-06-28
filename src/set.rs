//! A hash set implemented as a `SwissMap<T, ()>`.

use std::borrow::Borrow;
use std::fmt;
use std::hash::{BuildHasher, Hash};
use std::iter::FusedIterator;

use crate::RandomState;
use crate::alloc::Allocator;
use crate::iter::{Drain, IntoIter, Keys};
use crate::map::SwissMap;

/// A hash set implemented as a [`SwissMap`] where the value is `()`.
pub struct SwissSet<T, S = RandomState, A: Allocator = crate::Global> {
    pub(crate) map: SwissMap<T, (), S, A>,
}

impl<T> SwissSet<T, RandomState, crate::Global> {
    /// Create an empty set.
    pub fn new() -> Self {
        Self {
            map: SwissMap::<T, ()>::new(),
        }
    }

    /// Create an empty set with at least `capacity` pre-allocated slots.
    pub fn with_capacity(capacity: usize) -> Self {
        Self {
            map: SwissMap::<T, ()>::with_capacity(capacity),
        }
    }
}

impl<T> Default for SwissSet<T, RandomState, crate::Global> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T, S: BuildHasher + Default> SwissSet<T, S, crate::Global> {
    /// Create an empty set with a custom hasher.
    pub fn with_hasher(hasher: S) -> Self {
        Self {
            map: SwissMap::<T, (), S>::with_hasher(hasher),
        }
    }

    /// Create an empty set with a custom hasher and capacity hint.
    pub fn with_capacity_and_hasher(capacity: usize, hasher: S) -> Self {
        Self {
            map: SwissMap::<T, (), S>::with_capacity_and_hasher(capacity, hasher),
        }
    }
}

impl<T, S, A: Allocator> SwissSet<T, S, A> {
    /// Returns the number of elements in the set.
    pub fn len(&self) -> usize {
        SwissMap::len(&self.map)
    }

    /// Returns `true` if the set is empty.
    pub fn is_empty(&self) -> bool {
        SwissMap::is_empty(&self.map)
    }

    /// Returns the number of elements the set's allocation is allocated for.
    pub fn capacity(&self) -> usize {
        SwissMap::capacity(&self.map)
    }

    /// Clears the set, removing all elements.
    pub fn clear(&mut self) {
        self.map.clear()
    }

    /// Returns an iterator over the set's elements.
    pub fn iter(&self) -> SetIter<'_, T> {
        SetIter {
            inner: self.map.keys(),
        }
    }

    /// Returns a draining iterator that removes elements from the set.
    pub fn drain(&mut self) -> SetDrain<'_, T, S, A> {
        SetDrain {
            inner: self.map.drain(),
        }
    }

    /// Retains only the elements that satisfy the predicate `f`.
    pub fn retain<F>(&mut self, mut f: F)
    where
        F: FnMut(&T) -> bool,
    {
        self.map.retain(|k, _| f(k))
    }
}

impl<T, S: BuildHasher, A: Allocator> SwissSet<T, S, A> {
    /// Creates an empty set with a custom hasher and allocator.
    pub fn with_hasher_in(build_hasher: S, alloc: A) -> Self {
        Self {
            map: SwissMap::<T, (), S, A>::with_hasher_in(build_hasher, alloc),
        }
    }

    /// Creates an empty set with a custom hasher and capacity hint, using the given allocator.
    pub fn with_capacity_hasher_in(capacity: usize, build_hasher: S, alloc: A) -> Self {
        Self {
            map: SwissMap::<T, (), S, A>::with_capacity_hasher_in(capacity, build_hasher, alloc),
        }
    }

    /// Returns `true` if the set contains the given value.
    pub fn contains<Q>(&self, value: &Q) -> bool
    where
        T: Borrow<Q>,
        Q: Hash + Eq + ?Sized,
    {
        self.map.contains_key(value)
    }

    /// Inserts a value into the set, returning `true` if it was not already present.
    pub fn insert(&mut self, value: T) -> bool
    where
        T: Hash + Eq,
    {
        self.map.insert(value, ()).is_none()
    }

    /// Removes a value from the set, returning `true` if it was present.
    pub fn remove<Q>(&mut self, value: &Q) -> bool
    where
        T: Borrow<Q>,
        Q: Hash + Eq + ?Sized,
    {
        self.map.remove(value).is_some()
    }

    /// Takes a value from the set, removing it if present, and returning it.
    pub fn take<Q>(&mut self, value: &Q) -> Option<T>
    where
        T: Borrow<Q>,
        Q: Hash + Eq + ?Sized,
    {
        self.map.remove_entry(value).map(|(k, _)| k)
    }

    /// Reserves capacity for `additional` elements.
    pub fn reserve(&mut self, additional: usize)
    where
        T: Hash + Eq,
    {
        self.map.reserve(additional)
    }
}

// ─────────────────────────────────────────────────────────────────────
//  Set iterators
// ─────────────────────────────────────────────────────────────────────

/// An iterator over the elements of a [`SwissSet`].
pub struct SetIter<'a, T> {
    pub(crate) inner: Keys<'a, T, ()>,
}
impl<'a, T> Iterator for SetIter<'a, T> {
    type Item = &'a T;
    #[inline]
    fn next(&mut self) -> Option<&'a T> {
        self.inner.next()
    }
    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        self.inner.size_hint()
    }
}
impl<T> ExactSizeIterator for SetIter<'_, T> {}
impl<T> FusedIterator for SetIter<'_, T> {}

/// An iterator that consumes the elements of a [`SwissSet`].
pub struct SetIntoIter<T, A: Allocator = crate::Global> {
    pub(crate) inner: IntoIter<T, (), A>,
}
impl<T, A: Allocator> Iterator for SetIntoIter<T, A> {
    type Item = T;
    #[inline]
    fn next(&mut self) -> Option<T> {
        self.inner.next().map(|(k, _)| k)
    }
    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        self.inner.size_hint()
    }
}
impl<T, A: Allocator> ExactSizeIterator for SetIntoIter<T, A> {}
impl<T, A: Allocator> FusedIterator for SetIntoIter<T, A> {}

/// A draining iterator that consumes the elements of a [`SwissSet`].
pub struct SetDrain<'a, T, S, A: Allocator = crate::Global> {
    pub(crate) inner: Drain<'a, T, (), S, A>,
}
impl<'a, T, S, A: Allocator> Iterator for SetDrain<'a, T, S, A> {
    type Item = T;
    #[inline]
    fn next(&mut self) -> Option<T> {
        self.inner.next().map(|(k, _)| k)
    }
    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        self.inner.size_hint()
    }
}
impl<T, S, A: Allocator> ExactSizeIterator for SetDrain<'_, T, S, A> {}
impl<T, S, A: Allocator> FusedIterator for SetDrain<'_, T, S, A> {}

// ─────────────────────────────────────────────────────────────────────
//  IntoIterator / traits
// ─────────────────────────────────────────────────────────────────────

impl<T, S, A: Allocator> IntoIterator for SwissSet<T, S, A> {
    type Item = T;
    type IntoIter = SetIntoIter<T, A>;
    fn into_iter(self) -> Self::IntoIter {
        SetIntoIter {
            inner: self.map.into_iter(),
        }
    }
}

impl<'a, T, S, A: Allocator> IntoIterator for &'a SwissSet<T, S, A> {
    type Item = &'a T;
    type IntoIter = SetIter<'a, T>;
    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

impl<T: Clone + Eq + Hash, S: BuildHasher + Clone, A: Allocator + Clone> Clone
    for SwissSet<T, S, A>
{
    fn clone(&self) -> Self {
        Self {
            map: self.map.clone(),
        }
    }
}

impl<T: fmt::Debug, S, A: Allocator> fmt::Debug for SwissSet<T, S, A> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_set().entries(self.iter()).finish()
    }
}

impl<T: Eq + Hash, S: BuildHasher, A1: Allocator, A2: Allocator> PartialEq<SwissSet<T, S, A2>>
    for SwissSet<T, S, A1>
{
    fn eq(&self, other: &SwissSet<T, S, A2>) -> bool {
        self.len() == other.len() && self.iter().all(|val| other.contains(val))
    }
}

impl<T: Eq + Hash, S: BuildHasher, A: Allocator> Eq for SwissSet<T, S, A> {}

impl<T: Hash + Eq> FromIterator<T> for SwissSet<T, RandomState, crate::Global> {
    fn from_iter<I: IntoIterator<Item = T>>(iter: I) -> Self {
        let mut set = SwissSet::new();
        set.extend(iter);
        set
    }
}

impl<T: Hash + Eq, S: BuildHasher, A: Allocator> Extend<T> for SwissSet<T, S, A> {
    fn extend<I: IntoIterator<Item = T>>(&mut self, iter: I) {
        for val in iter {
            self.insert(val);
        }
    }
}

impl<'a, T: Hash + Eq + Copy, S: BuildHasher, A: Allocator> Extend<&'a T> for SwissSet<T, S, A> {
    fn extend<I: IntoIterator<Item = &'a T>>(&mut self, iter: I) {
        for val in iter {
            self.insert(*val);
        }
    }
}
