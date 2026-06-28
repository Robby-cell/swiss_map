//! 16-wide NEON backend (baseline on aarch64).

use super::BitMask;
use crate::ctrl::EMPTY;
use std::arch::aarch64::*;

/// A struct for a 128-bit group
#[derive(Clone, Copy)]
#[repr(transparent)]
pub struct Group(pub uint8x16_t);

/// Pack the high bit of each byte into a `u16` bitmask: bit `i` is set iff
/// byte `i` has its most-significant bit set.
#[inline]
unsafe fn movemask(v: uint8x16_t) -> u16 {
    // Each byte -> 0x01 if high bit set, else 0x00.
    let bits = unsafe { vshrq_n_u8(v, 7) };

    // `0x8040_2010_0804_0201` little-endian = [1, 2, 4, 8, 16, 32, 64, 128].
    let powers = unsafe { vreinterpret_u8_u64(vcreate_u64(0x8040_2010_0804_0201u64)) };

    // Byte-wise multiply puts each bit in its target position.
    let lo = unsafe { vmul_u8(vget_low_u8(bits), powers) };
    let hi = unsafe { vmul_u8(vget_high_u8(bits), powers) };

    // Horizontal sum collapses 8 bytes into a single u16.
    let lo_sum = unsafe { vaddlv_u8(lo) } as u16;
    let hi_sum = unsafe { vaddlv_u8(hi) } as u16;

    lo_sum | (hi_sum << 8)
}

impl Group {
    /// Load 16 control bytes from an (unaligned) pointer.
    ///
    /// # Safety
    /// `ptr` must be valid for reads of `GROUP_WIDTH` bytes.
    #[inline]
    pub unsafe fn load(ptr: *const u8) -> Self {
        // SAFETY: caller guarantees valid read.
        Group(unsafe { vld1q_u8(ptr) })
    }

    /// Bits set where control byte == `byte`.
    #[inline]
    pub fn match_byte(self, byte: u8) -> BitMask {
        unsafe {
            let cmp = vceqq_u8(self.0, vdupq_n_u8(byte));
            BitMask(movemask(cmp) as u32)
        }
    }

    /// Bits set for `EMPTY` slots.
    #[inline]
    pub fn match_empty(self) -> BitMask {
        self.match_byte(EMPTY)
    }

    /// Bits set for `EMPTY` or `DELETED` slots.
    ///
    /// Both have bit 7 set, so checking the high bit identifies them both.
    #[inline]
    pub fn match_empty_or_deleted(self) -> BitMask {
        unsafe { BitMask(movemask(self.0) as u32) }
    }

    /// Bits set for `FULL` slots.
    #[inline]
    pub fn match_full(self) -> BitMask {
        self.match_empty_or_deleted().invert()
    }
}
