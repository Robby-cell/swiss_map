use crate::alloc::{Allocator, Global};
use crate::*;
use std::alloc::Layout;
use std::ptr::NonNull;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

// ── Basic operations ───────────────────────────────────────────────────

#[test]
fn test_new_is_empty() {
    let m: SwissMap<u32, u32> = SwissMap::new();
    assert!(m.is_empty());
    assert_eq!(m.len(), 0);
    assert_eq!(m.capacity(), 0);
}

#[test]
fn test_insert_and_get() {
    let mut m = SwissMap::new();
    assert_eq!(m.insert("a", 1u32), None);
    assert_eq!(m.insert("b", 2u32), None);
    assert_eq!(m.get("a"), Some(&1));
    assert_eq!(m.get("b"), Some(&2));
    assert_eq!(m.get("c"), None);
    assert_eq!(m.len(), 2);
}

#[test]
fn test_insert_returns_old_value() {
    let mut m = SwissMap::new();
    m.insert("k", 1u32);
    let old = m.insert("k", 42u32);
    assert_eq!(old, Some(1));
    assert_eq!(m["k"], 42);
    assert_eq!(m.len(), 1);
}

#[test]
fn test_remove() {
    let mut m = SwissMap::new();
    m.insert(1u32, "one");
    m.insert(2u32, "two");
    assert_eq!(m.remove(&1), Some("one"));
    assert_eq!(m.remove(&1), None);
    assert_eq!(m.len(), 1);
}

#[test]
fn test_contains_key() {
    let mut m: SwissMap<i32, i32> = SwissMap::new();
    m.insert(7, 49);
    assert!(m.contains_key(&7));
    assert!(!m.contains_key(&8));
}

// ── Stress test (triggers multiple resizes) ───────────────────────────

#[test]
fn test_many_insertions() {
    let n = 10_000usize;
    let mut m = SwissMap::new();
    for i in 0..n {
        m.insert(i, i * 2);
    }
    assert_eq!(m.len(), n);
    for i in 0..n {
        assert_eq!(m.get(&i), Some(&(i * 2)), "missing key {i}");
    }
}

#[test]
fn test_remove_then_reinsert() {
    let mut m = SwissMap::new();
    for i in 0u32..100 {
        m.insert(i, i);
    }
    for i in (0u32..100).step_by(2) {
        m.remove(&i);
    }
    for i in (0u32..100).step_by(2) {
        m.insert(i, i * 10);
    }
    assert_eq!(m.len(), 100);
    for i in 0u32..100 {
        if i % 2 == 0 {
            assert_eq!(m[&i], i * 10);
        } else {
            assert_eq!(m[&i], i);
        }
    }
}

// ── Entry API ─────────────────────────────────────────────────────────

#[test]
fn test_entry_or_insert() {
    let mut m: SwissMap<&str, u32> = SwissMap::new();
    *m.entry("counter").or_insert(0) += 1;
    *m.entry("counter").or_insert(0) += 1;
    assert_eq!(m["counter"], 2);
}

#[test]
fn test_entry_and_modify() {
    let mut m: SwissMap<&str, u32> = SwissMap::new();
    m.insert("x", 10);
    m.entry("x").and_modify(|v| *v *= 2).or_insert(0);
    assert_eq!(m["x"], 20);
    m.entry("y").and_modify(|v| *v *= 2).or_insert(99);
    assert_eq!(m["y"], 99);
}

// ── Iterators ─────────────────────────────────────────────────────────

#[test]
fn test_iter() {
    let mut m = SwissMap::new();
    m.insert(1u32, 'a');
    m.insert(2u32, 'b');
    let mut pairs: Vec<_> = m.iter().map(|(&k, &v)| (k, v)).collect();
    pairs.sort();
    assert_eq!(pairs, [(1, 'a'), (2, 'b')]);
}

#[test]
fn test_into_iter() {
    let mut m = SwissMap::new();
    for i in 0u32..5 {
        m.insert(i, i * i);
    }
    let mut pairs: Vec<_> = m.into_iter().collect();
    pairs.sort();
    assert_eq!(pairs, [(0, 0), (1, 1), (2, 4), (3, 9), (4, 16)]);
}

#[test]
fn test_keys_values() {
    let mut m = SwissMap::new();
    m.insert('a', 1u32);
    m.insert('b', 2u32);
    let mut ks: Vec<_> = m.keys().copied().collect();
    ks.sort();
    assert_eq!(ks, ['a', 'b']);
    let mut vs: Vec<_> = m.values().copied().collect();
    vs.sort();
    assert_eq!(vs, [1, 2]);
}

// ── Traits ────────────────────────────────────────────────────────────

#[test]
fn test_from_iterator() {
    let m: SwissMap<_, _> = [("one", 1u32), ("two", 2), ("three", 3)]
        .into_iter()
        .collect();
    assert_eq!(m.len(), 3);
    assert_eq!(m["one"], 1);
}

#[test]
fn test_extend() {
    let mut m: SwissMap<u32, u32> = SwissMap::new();
    m.extend([(1, 10), (2, 20)]);
    m.extend([(3, 30)]);
    assert_eq!(m.len(), 3);
}

#[test]
fn test_clone() {
    let mut m = SwissMap::new();
    m.insert("hello", 42u32);
    let m2 = m.clone();
    assert_eq!(m2["hello"], 42);
}

#[test]
fn test_debug() {
    let mut m: SwissMap<u32, u32> = SwissMap::new();
    m.insert(1, 2);
    let s = format!("{m:?}");
    assert!(s.contains('1') && s.contains('2'));
}

#[test]
fn test_eq() {
    let mut a: SwissMap<u32, u32> = SwissMap::new();
    let mut b: SwissMap<u32, u32> = SwissMap::new();
    a.insert(1, 2);
    b.insert(1, 2);
    assert_eq!(a, b);
    b.insert(3, 4);
    assert_ne!(a, b);
}

#[test]
fn test_clear() {
    let mut m = SwissMap::new();
    for i in 0u32..50 {
        m.insert(i, i);
    }
    m.clear();
    assert!(m.is_empty());
    // Re-use after clear
    m.insert(99u32, 99u32);
    assert_eq!(m[&99], 99);
}

#[test]
fn test_retain() {
    let mut m: SwissMap<u32, u32> = (0..20).map(|i| (i, i)).collect();
    m.retain(|k, _v| k % 3 == 0);
    assert!(m.keys().all(|k| k % 3 == 0));
}

// ── Custom allocator (stable mock) ────────────────────────────────────

#[cfg(not(feature = "nightly"))]
#[derive(Clone)]
struct CountingAlloc {
    allocs: Arc<AtomicUsize>,
}

#[cfg(not(feature = "nightly"))]
impl CountingAlloc {
    fn new() -> Self {
        CountingAlloc {
            allocs: Arc::new(AtomicUsize::new(0)),
        }
    }
    fn count(&self) -> usize {
        self.allocs.load(Ordering::SeqCst)
    }
}

#[cfg(not(feature = "nightly"))]
impl Allocator for CountingAlloc {
    fn allocate(&self, layout: Layout) -> Result<NonNull<[u8]>, crate::AllocError> {
        self.allocs.fetch_add(1, Ordering::SeqCst);
        Global.allocate(layout)
    }
    unsafe fn deallocate(&self, ptr: NonNull<u8>, layout: Layout) {
        unsafe { Global.deallocate(ptr, layout) }
    }
}

#[test]
#[cfg(not(feature = "nightly"))]
fn test_custom_allocator() {
    let alloc = CountingAlloc::new();
    let mut m = SwissMap::with_hasher_in(RandomState::new(), alloc.clone());
    for i in 0u32..64 {
        m.insert(i, i);
    }
    assert_eq!(m.len(), 64);
    assert!(alloc.count() > 0, "custom allocator was called");
}

// ── SIMD correctness: hash collision stress test ──────────────────────

#[test]
fn test_hash_collisions() {
    let mut m: SwissMap<u32, u32> = SwissMap::with_capacity(1024);
    for i in 0u32..512 {
        m.insert(i, i);
    }
    for i in (0u32..512).step_by(3) {
        m.remove(&i);
    }
    for i in 0u32..512 {
        if i % 3 == 0 {
            assert_eq!(m.get(&i), None);
        } else {
            assert_eq!(m.get(&i), Some(&i));
        }
    }
}

// ── SwissSet Tests ───────────────────────────────────────────────────

#[test]
fn test_set_basic() {
    let mut set = SwissSet::new();
    assert!(set.insert(1));
    assert!(!set.insert(1)); // duplicate insert
    assert!(set.contains(&1));
    assert!(!set.contains(&2));
    assert_eq!(set.len(), 1);
    assert!(set.remove(&1));
    assert!(!set.remove(&1)); // already removed
    assert!(set.is_empty());
}

#[test]
fn test_set_iter() {
    let mut set = SwissSet::new();
    set.insert(1);
    set.insert(2);
    let mut vec: Vec<_> = set.iter().copied().collect();
    vec.sort();
    assert_eq!(vec, [1, 2]);
}
