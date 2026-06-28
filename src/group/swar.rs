//! 8-wide SWAR (SIMD-Within-A-Register) fallback using `u64`.

use super::BitMask;
use crate::ctrl::{DELETED, EMPTY};

/// 64-bit fallback struct
#[derive(Clone, Copy)]
#[repr(transparent)]
pub struct Group(pub u64);

impl Group {
    const LO: u64 = 0x0101_0101_0101_0101;
    const HI: u64 = 0x8080_8080_8080_8080;

    /// Load 8 control bytes from a (possibly unaligned) pointer.
    ///
    /// # Safety
    /// `ptr` must be valid for reads of 8 bytes.
    #[inline]
    pub unsafe fn load(ptr: *const u8) -> Self {
        let mut v = 0u64;
        // SAFETY: caller guarantees valid 8-byte read.
        unsafe { std::ptr::copy_nonoverlapping(ptr, &mut v as *mut u64 as *mut u8, 8) }
        Group(u64::from_le(v))
    }

    /// Replicate one byte across all 8 positions of a `u64`.
    #[inline]
    const fn repeat(b: u8) -> u64 {
        u64::from_ne_bytes([b; 8])
    }

    /// Classic SWAR trick: detect zero bytes inside a `u64`.
    ///
    /// Returns a mask where bit 7 of each byte is set iff that byte was zero.
    #[inline]
    const fn has_zero_byte(v: u64) -> u64 {
        v.wrapping_sub(Self::LO) & !v & Self::HI
    }

    /// Compress the "high-bit-per-byte" mask into one bit per byte (→ `u8`).
    #[inline]
    fn to_bitmask(v: u64) -> u32 {
        // Each matching byte has bit 7 set; pack those bits into a u8.
        let b = v.to_le_bytes();
        let mut result = 0u8;
        let mut i = 0;
        while i < 8 {
            result |= (b[i] >> 7) << i;
            i += 1;
        }
        result as u32
    }

    /// Bits set where control byte == `byte`.
    #[inline]
    pub fn match_byte(self, byte: u8) -> BitMask {
        BitMask(Self::to_bitmask(Self::has_zero_byte(
            self.0 ^ Self::repeat(byte),
        )))
    }

    /// Bits set for `EMPTY` slots.
    #[inline]
    pub fn match_empty(self) -> BitMask {
        self.match_byte(EMPTY)
    }

    /// Bits set for `EMPTY` or `DELETED` slots.
    ///
    /// Both have bit 7 set; a simple AND with the HI mask gives us the answer.
    #[inline]
    pub fn match_empty_or_deleted(self) -> BitMask {
        BitMask(Self::to_bitmask(self.0 & Self::HI))
    }

    /// Bits set for `FULL` slots.
    #[inline]
    pub fn match_full(self) -> BitMask {
        self.match_empty_or_deleted().invert()
    }
}

// Touch `DELETED` so we don't get an unused-import warning if the compiler
// ever gets clever about `match_empty_or_deleted` being the only call site.
const _: u8 = DELETED;
