//! 16-wide SSE2 backend (baseline on x86_64).

use super::BitMask;
use crate::ctrl::EMPTY;
use std::arch::x86_64::*;

/// A struct for 128-bit group
#[derive(Clone, Copy)]
#[repr(transparent)]
pub struct Group(pub __m128i);

impl Group {
    /// Load 16 control bytes from an (unaligned) pointer.
    ///
    /// # Safety
    /// `ptr` must be valid for reads of `GROUP_WIDTH` bytes.
    #[inline]
    pub unsafe fn load(ptr: *const u8) -> Self {
        // SAFETY: caller guarantees valid read; _mm_loadu handles misalignment.
        Group(unsafe { _mm_loadu_si128(ptr.cast::<__m128i>()) })
    }

    /// Return a [`BitMask`] with bit `i` set for each slot whose control byte
    /// equals `byte`.
    #[inline]
    pub fn match_byte(self, byte: u8) -> BitMask {
        // SAFETY: SSE2 is baseline for x86_64; all intrinsics are safe to call.
        unsafe {
            let cmp = _mm_cmpeq_epi8(self.0, _mm_set1_epi8(byte as i8));
            BitMask(_mm_movemask_epi8(cmp) as u32)
        }
    }

    /// Bits set for `EMPTY` slots.
    #[inline]
    pub fn match_empty(self) -> BitMask {
        self.match_byte(EMPTY)
    }

    /// Bits set for `EMPTY` or `DELETED` slots.
    ///
    /// Both `EMPTY` (0xFF = −1) and `DELETED` (0x80 = −128) are negative
    /// as signed i8.  A signed less-than-zero comparison identifies them
    /// both in a single instruction, without reading the tag value itself.
    #[inline]
    pub fn match_empty_or_deleted(self) -> BitMask {
        unsafe {
            // _mm_cmpgt_epi8(zero, self) ≡ self < 0  (signed comparison)
            let zero = _mm_setzero_si128();
            let lt_zero = _mm_cmpgt_epi8(zero, self.0);
            BitMask(_mm_movemask_epi8(lt_zero) as u32)
        }
    }

    /// Bits set for `FULL` slots.
    #[inline]
    pub fn match_full(self) -> BitMask {
        self.match_empty_or_deleted().invert()
    }
}
