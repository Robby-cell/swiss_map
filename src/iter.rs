//! Iterators over [`SwissMap`](crate::SwissMap) entries.

use std::iter::FusedIterator;
use std::marker::PhantomData;

use crate::alloc::Allocator;
use crate::ctrl::{DELETED, is_full};
use crate::raw_iter::RawIter;
use crate::raw_table::RawTable;

/// Iterator over `(&K, &V)` pairs.
pub struct Iter<'a, K, V> {
    pub(crate) inner: RawIter<(K, V)>,
    pub(crate) _marker: PhantomData<(&'a K, &'a V)>,
}

impl<'a, K, V> Iterator for Iter<'a, K, V> {
    type Item = (&'a K, &'a V);
    #[inline]
    fn next(&mut self) -> Option<Self::Item> {
        // SAFETY: iterator borrows the table for 'a.
        let ptr = unsafe { self.inner.next_slot()? };
        // SAFETY: ptr points to a live (K, V).
        Some(unsafe { (&(*ptr).0, &(*ptr).1) })
    }
    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        (self.inner.remaining, Some(self.inner.remaining))
    }
}

impl<K, V> ExactSizeIterator for Iter<'_, K, V> {}
impl<K, V> FusedIterator for Iter<'_, K, V> {}

/// Iterator over `(&K, &mut V)` pairs.
pub struct IterMut<'a, K, V> {
    pub(crate) inner: RawIter<(K, V)>,
    pub(crate) _marker: PhantomData<(&'a K, &'a mut V)>,
}

impl<'a, K, V> Iterator for IterMut<'a, K, V> {
    type Item = (&'a K, &'a mut V);
    #[inline]
    fn next(&mut self) -> Option<Self::Item> {
        // SAFETY: iterator borrows the table for 'a.
        let ptr = unsafe { self.inner.next_slot()? };
        // SAFETY: ptr points to a live (K, V).
        Some(unsafe { (&(*ptr).0, &mut (*ptr).1) })
    }
    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        (self.inner.remaining, Some(self.inner.remaining))
    }
}

impl<K, V> ExactSizeIterator for IterMut<'_, K, V> {}
impl<K, V> FusedIterator for IterMut<'_, K, V> {}

/// Owning iterator consuming the map.
pub struct IntoIter<K, V, A: Allocator = crate::Global> {
    pub(crate) table: RawTable<(K, V), A>,
    pub(crate) remaining: usize,
    pub(crate) index: usize,
}

impl<K, V, A: Allocator> Iterator for IntoIter<K, V, A> {
    type Item = (K, V);
    fn next(&mut self) -> Option<(K, V)> {
        let cap = self.table.capacity();
        while self.index < cap {
            let i = self.index;
            self.index += 1;
            // SAFETY: i < cap, in-bounds.
            if is_full(unsafe { self.table.ctrl_at(i) }) {
                // SAFETY: full slot → bucket is initialised.
                unsafe { self.table.set_ctrl(i, DELETED) };
                let val = unsafe { self.table.bucket_ptr(i).read() };
                self.remaining -= 1;
                return Some(val);
            }
        }
        None
    }
    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        (self.remaining, Some(self.remaining))
    }
}

impl<K, V, A: Allocator> ExactSizeIterator for IntoIter<K, V, A> {}
impl<K, V, A: Allocator> FusedIterator for IntoIter<K, V, A> {}

// The Drop impl of RawTable inside IntoIter will drop remaining live items
// (those we didn't consume via next()).  Because we set ctrl→DELETED for
// consumed slots, they won't be double-dropped.

/// Iterator over keys.
pub struct Keys<'a, K, V> {
    pub(crate) inner: Iter<'a, K, V>,
}
impl<'a, K, V> Iterator for Keys<'a, K, V> {
    type Item = &'a K;
    #[inline]
    fn next(&mut self) -> Option<&'a K> {
        self.inner.next().map(|(k, _)| k)
    }
    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        self.inner.size_hint()
    }
}
impl<K, V> ExactSizeIterator for Keys<'_, K, V> {}
impl<K, V> FusedIterator for Keys<'_, K, V> {}

/// Iterator over values.
pub struct Values<'a, K, V> {
    pub(crate) inner: Iter<'a, K, V>,
}
impl<'a, K, V> Iterator for Values<'a, K, V> {
    type Item = &'a V;
    #[inline]
    fn next(&mut self) -> Option<&'a V> {
        self.inner.next().map(|(_, v)| v)
    }
    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        self.inner.size_hint()
    }
}
impl<K, V> ExactSizeIterator for Values<'_, K, V> {}
impl<K, V> FusedIterator for Values<'_, K, V> {}

/// Iterator over mutable values.
pub struct ValuesMut<'a, K, V> {
    pub(crate) inner: IterMut<'a, K, V>,
}
impl<'a, K, V> Iterator for ValuesMut<'a, K, V> {
    type Item = &'a mut V;
    #[inline]
    fn next(&mut self) -> Option<&'a mut V> {
        self.inner.next().map(|(_, v)| v)
    }
    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        self.inner.size_hint()
    }
}
impl<K, V> ExactSizeIterator for ValuesMut<'_, K, V> {}
impl<K, V> FusedIterator for ValuesMut<'_, K, V> {}

/// Draining iterator that removes all entries.
pub struct Drain<'a, K, V, S, A: Allocator> {
    pub(crate) map: &'a mut crate::SwissMap<K, V, S, A>,
    pub(crate) index: usize,
}

impl<'a, K, V, S, A: Allocator> Iterator for Drain<'a, K, V, S, A> {
    type Item = (K, V);
    fn next(&mut self) -> Option<(K, V)> {
        let cap = self.map.table.capacity();
        while self.index < cap {
            let i = self.index;
            self.index += 1;
            // SAFETY: i < cap, in-bounds.
            if is_full(unsafe { self.map.table.ctrl_at(i) }) {
                // SAFETY: full slot, will be marked DELETED by remove_at.
                let kv = unsafe { self.map.table.remove_at(i) };
                return Some(kv);
            }
        }
        None
    }
}

impl<'a, K, V, S, A: Allocator> Drop for Drain<'a, K, V, S, A> {
    fn drop(&mut self) {
        for _ in self {}
    }
}
