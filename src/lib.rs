#![cfg_attr(feature = "nightly", feature(allocator_api))]
#![allow(clippy::all)]
#![warn(missing_docs)]

//! # SwissMap
//!
//! A high-performance flat hash map based on the Swiss-table design.
//!
//! ```rust
//! use swiss_map::SwissMap;
//!
//! let mut map = SwissMap::new();
//! map.insert("hello", 1_u32);
//! map.insert("world", 2);
//!
//! assert_eq!(map["hello"], 1);
//! assert_eq!(map.len(), 2);
//!
//! for (k, v) in &map {
//!     println!("{k}: {v}");
//! }
//! ```
//!
//! ## Allocator support
//!
//! On **stable** Rust a compatible [`Allocator`] trait is exposed; implement
//! it for any custom arena / pool and pass it as the fourth type parameter:
//!
//! ```rust,ignore
//! use swiss_map::{SwissMap, Allocator, AllocError};
//!
//! #[derive(Clone)]
//! struct MyAlloc;
//! unsafe impl Allocator for MyAlloc { /* … */ }
//!
//! let map: SwissMap<&str, u32, _, MyAlloc> =
//!     SwissMap::with_hasher_in(Default::default(), MyAlloc);
//! ```
//!
//! On **nightly** Rust, enable `features = ["nightly"]` and the standard
//! `std::alloc::Allocator` trait is used automatically.

mod alloc;
mod ctrl;
mod entry;
mod group;
mod iter;
mod map;
mod probe;
mod raw_iter;
mod raw_table;
mod set;

#[cfg(test)]
mod tests;

pub use alloc::{AllocError, Allocator, Global};
pub use entry::{Entry, OccupiedEntry, VacantEntry};
pub use group::{BitMask, GROUP_WIDTH, Group};
pub use iter::{Drain, IntoIter, Iter, IterMut, Keys, Values, ValuesMut};
pub use map::SwissMap;
pub use set::{SetDrain, SetIntoIter, SetIter, SwissSet};

/// Re-exported default [`BuildHasher`] / [`Hasher`] engine.
///
/// Uses [`ahash::RandomState`], a fast non-cryptographic hasher.
pub use ahash::RandomState;
