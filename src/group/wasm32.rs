//! 16-wide WASM `simd128` backend.

use super::BitMask;
use crate::ctrl::EMPTY;
use std::arch::wasm32::*;

/// A struct for a 128-bit group
#[derive(Clone, Copy)]
#[repr(transparent)]
pub struct Group(pub v128);

impl Group {
    /// Load 16 control bytes from an (unaligned) pointer.
    ///
    /// # Safety
    /// `ptr` must be valid for reads of `GROUP_WIDTH` bytes.
    #[inline]
    pub unsafe fn load(ptr: *const u8) -> Self {
        // SAFETY: caller guarantees valid read; v128_load handles unaligned.
        Group(unsafe { v128_load(ptr.cast()) })
    }

    /// Bits set where control byte == `byte`.
    #[inline]
    pub fn match_byte(self, byte: u8) -> BitMask {
        unsafe {
            let cmp = u8x16_eq(self.0, u8x16_splat(byte));
            BitMask(u8x16_bitmask(cmp) as u32)
        }
    }

    /// Bits set for `EMPTY` slots.
    #[inline]
    pub fn match_empty(self) -> BitMask {
        self.match_byte(EMPTY)
    }

    /// Bits set for `EMPTY` or `DELETED` slots.
    ///
    /// `u8x16_bitmask` extracts bit 7 of each byte — exactly what we want,
    /// since both `EMPTY` (0xFF) and `DELETED` (0x80) have bit 7 set.
    #[inline]
    pub fn match_empty_or_deleted(self) -> BitMask {
        unsafe { BitMask(u8x16_bitmask(self.0) as u32) }
    }

    /// Bits set for `FULL` slots.
    #[inline]
    pub fn match_full(self) -> BitMask {
        self.match_empty_or_deleted().invert()
    }
}
