//! Stable/nightly `Allocator` shim, plus the [`Global`] allocator.

use std::alloc::Layout;
use std::fmt;
use std::ptr::{self, NonNull};

// ─────────────────────────────────────────────────────────────────────
//  AllocError
// ─────────────────────────────────────────────────────────────────────

/// Error returned when memory allocation fails.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub struct AllocError;

impl fmt::Display for AllocError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("memory allocation failed")
    }
}

impl std::error::Error for AllocError {}

// ─────────────────────────────────────────────────────────────────────
//  Allocator trait
// ─────────────────────────────────────────────────────────────────────

// On nightly we just re-export the real trait + Global so user code compiles
// against either interface identically.
#[cfg(feature = "nightly")]
pub use std::alloc::{Allocator, Global};

/// A memory allocator compatible with both stable and nightly Rust.
///
/// This is a faithful subset of `std::alloc::Allocator` (nightly API).
/// Implement this trait for custom allocators; pass an instance as the
/// fourth type-parameter of [`crate::SwissMap`].
///
/// # Safety
/// Implementors must uphold the same contracts as `std::alloc::Allocator`.
#[cfg(not(feature = "nightly"))]
pub trait Allocator: Clone {
    /// Attempt to allocate a block of memory described by `layout`.
    fn allocate(&self, layout: Layout) -> Result<NonNull<[u8]>, AllocError>;

    /// Deallocate the block of memory at `ptr`.
    ///
    /// # Safety
    /// `ptr` must have been returned by a prior call to [`Allocator::allocate`]
    /// on this allocator with the same `layout`.
    unsafe fn deallocate(&self, ptr: NonNull<u8>, layout: Layout);

    /// Allocate a zero-initialised block of memory.
    ///
    /// The default implementation allocates then zeros.
    fn allocate_zeroed(&self, layout: Layout) -> Result<NonNull<[u8]>, AllocError> {
        let ptr = self.allocate(layout)?;
        // SAFETY: we just allocated this memory; it is valid for `size` bytes.
        unsafe { ptr::write_bytes(ptr.as_ptr().cast::<u8>(), 0u8, layout.size()) };
        Ok(ptr)
    }
}

/// The global system allocator – default for [`crate::SwissMap`].
///
/// On nightly this is re-exported from `std::alloc::Global`.
/// On stable it wraps `std::alloc::{alloc, alloc_zeroed, dealloc}`.
#[cfg(not(feature = "nightly"))]
#[derive(Clone, Copy, Default, Debug)]
pub struct Global;

#[cfg(not(feature = "nightly"))]
impl Allocator for Global {
    fn allocate(&self, layout: Layout) -> Result<NonNull<[u8]>, AllocError> {
        if layout.size() == 0 {
            // Return a well-aligned non-null dangling pointer for ZSTs.
            let dangling = layout.align() as *mut u8;
            // SAFETY: align >= 1, so this is non-null.
            return Ok(unsafe {
                NonNull::slice_from_raw_parts(NonNull::new_unchecked(dangling), 0)
            });
        }
        // SAFETY: size > 0, layout is valid.
        let raw = unsafe { std::alloc::alloc(layout) };
        NonNull::new(raw)
            .map(|p| NonNull::slice_from_raw_parts(p, layout.size()))
            .ok_or(AllocError)
    }

    unsafe fn deallocate(&self, ptr: NonNull<u8>, layout: Layout) {
        if layout.size() != 0 {
            // SAFETY: contract forwarded from caller.
            unsafe { std::alloc::dealloc(ptr.as_ptr(), layout) }
        }
    }

    fn allocate_zeroed(&self, layout: Layout) -> Result<NonNull<[u8]>, AllocError> {
        if layout.size() == 0 {
            return self.allocate(layout);
        }
        // SAFETY: size > 0, layout is valid.
        let raw = unsafe { std::alloc::alloc_zeroed(layout) };
        NonNull::new(raw)
            .map(|p| NonNull::slice_from_raw_parts(p, layout.size()))
            .ok_or(AllocError)
    }
}
