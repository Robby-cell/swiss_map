# swiss_map

A high-performance flat hash map and hash set for Rust based on the Swiss-table (SwissMap) design. 

It provides a drop-in replacement API for `std::collections::HashMap` and `HashSet`, optimized with SIMD-accelerated probing, a 7/8 load factor, and fast non-cryptographic hashing via [`ahash`](https://crates.io/crates/ahash).

## Features

- **🚀 High Performance**: Flat memory layout and 7/8 load factor minimizes cache misses and collisions.
- **⚡ SIMD-Accelerated Probing**: Automatically selects the best available SIMD backend for group scanning:
  - **SSE2** (16-wide) on `x86_64`
  - **NEON** (16-wide) on `aarch64`
  - **SIMD128** (16-wide) on `wasm32`
  - **SWAR u64** (8-wide) fallback for all other architectures
- **🧩 Custom Allocators**: Supports custom allocators on both stable and nightly Rust.
  - On stable, a safe `Allocator` trait subset is provided.
  - On nightly (`features = ["nightly"]`), it uses the standard `std::alloc::Allocator` API.
- **🌀 Fast Default Hashing**: Uses `ahash::RandomState` by default for fast, non-cryptographic hashing.
- **📦 Drop-in API**: Familiar API mirroring `std::collections::HashMap` and `HashSet`.

## Installation

Add this to your `Cargo.toml`:

```toml
[dependencies]
swiss_map = { git = "https://github.com/your-repo/swiss_map" }
# Or, if published to crates.io:
# swiss_map = "0.1"
```

To enable nightly-only features (like the standard `std::alloc::Allocator` trait):

```toml
[dependencies]
swiss_map = { version = "0.1", features = ["nightly"] }
```

## Usage

### `SwissMap`

`SwissMap` acts just like `HashMap`:

```rust
use swiss_map::SwissMap;

let mut map = SwissMap::new();
map.insert("hello", 1_u32);
map.insert("world", 2);

assert_eq!(map["hello"], 1);
assert_eq!(map.len(), 2);

// Iteration
for (k, v) in &map {
    println!("{k}: {v}");
}

// Entry API
*map.entry("counter").or_insert(0) += 1;
```

### `SwissSet`

`SwissSet` is a thin wrapper around `SwissMap<T, ()>`:

```rust
use swiss_map::SwissSet;

let mut set = SwissSet::new();
set.insert(1);
set.insert(2);

assert!(set.contains(&1));
assert!(!set.contains(&3));
```

## Allocator Support

`SwissMap` and `SwissSet` support custom allocators as an optional 4th generic parameter.

### Stable Rust

On stable Rust, implement the provided `Allocator` trait:

```rust
use swiss_map::{SwissMap, Allocator, AllocError, Global};
use std::alloc::Layout;
use std::ptr::NonNull;

#[derive(Clone)]
struct MyAlloc;

impl Allocator for MyAlloc {
    fn allocate(&self, layout: Layout) -> Result<NonNull<[u8]>, AllocError> {
        Global.allocate(layout)
    }

    unsafe fn deallocate(&self, ptr: NonNull<u8>, layout: Layout) {
        unsafe { Global.deallocate(ptr, layout) }
    }
}

let map: SwissMap<&str, u32, _, MyAlloc> = 
    SwissMap::with_hasher_in(Default::default(), MyAlloc);
```

### Nightly Rust

Enable the `nightly` feature in `Cargo.toml`. The crate will automatically re-export and use the real `std::alloc::Allocator` trait:

```toml
[dependencies]
swiss_map = { version = "0.1", features = ["nightly"] }
```

## Implementation Details

The core of `swiss_map` is a flat array of buckets paired with an array of control bytes. 

1. **Hash Splitting**: The 64-bit hash is split into:
   - `H1` (high 57 bits): Used to determine the starting bucket index.
   - `H2` (low 7 bits): Stored in the control byte to quickly reject mismatched keys.
2. **Group Probing**: The table scans `GROUP_WIDTH` (16 or 8) control bytes at a time using SIMD/SWAR instructions to find slots matching `H2` or empty slots.
3. **Memory Layout**: Control bytes are allocated with `GROUP_WIDTH` shadow bytes at the end, mirroring the beginning of the array. This allows unaligned SIMD loads to safely wrap around the end of the table without bounds checking.

## License

Licensed under either of

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE) or http://www.apache.org/licenses/LICENSE-2.0)
- MIT license ([LICENSE-MIT](LICENSE-MIT) or http://opensource.org/licenses/MIT)

at your option.
