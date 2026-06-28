//! SIMD / SWAR group abstraction.
//!
//! * x86_64 with SSE2 (always available)  → 16-wide
//! * aarch64 with NEON  (always available) → 16-wide
//! * wasm32 with simd128 (gated feature)   → 16-wide
//! * everything else                       → 8-wide SWAR u64 fallback

#[cfg(all(target_arch = "x86_64", target_feature = "sse2"))]
mod sse2;

#[cfg(all(target_arch = "aarch64", target_feature = "neon"))]
mod neon;

#[cfg(all(target_arch = "wasm32", target_feature = "simd128"))]
mod wasm32;

#[cfg(not(any(
    all(target_arch = "x86_64", target_feature = "sse2"),
    all(target_arch = "aarch64", target_feature = "neon"),
    all(target_arch = "wasm32", target_feature = "simd128"),
)))]
mod swar;

// ─────────────────────────────────────────────────────────────────────
//  GROUP_WIDTH & backend selection
// ─────────────────────────────────────────────────────────────────────

/// Number of control bytes processed in one SIMD (or SWAR) step.
#[cfg(all(target_arch = "x86_64", target_feature = "sse2"))]
pub const GROUP_WIDTH: usize = 16;

#[cfg(all(target_arch = "aarch64", target_feature = "neon"))]
pub const GROUP_WIDTH: usize = 16;

#[cfg(all(target_arch = "wasm32", target_feature = "simd128"))]
pub const GROUP_WIDTH: usize = 16;

#[cfg(not(any(
    all(target_arch = "x86_64", target_feature = "sse2"),
    all(target_arch = "aarch64", target_feature = "neon"),
    all(target_arch = "wasm32", target_feature = "simd128"),
)))]
pub const GROUP_WIDTH: usize = 8;

#[cfg(all(target_arch = "aarch64", target_feature = "neon"))]
pub use self::neon::Group;
#[cfg(all(target_arch = "x86_64", target_feature = "sse2"))]
pub use self::sse2::Group;
#[cfg(not(any(
    all(target_arch = "x86_64", target_feature = "sse2"),
    all(target_arch = "aarch64", target_feature = "neon"),
    all(target_arch = "wasm32", target_feature = "simd128"),
)))]
pub use self::swar::Group;
#[cfg(all(target_arch = "wasm32", target_feature = "simd128"))]
pub use self::wasm32::Group;

// ─────────────────────────────────────────────────────────────────────
//  BitMask
// ─────────────────────────────────────────────────────────────────────

/// A bitmask whose bit `i` is set when slot `i` inside a [`Group`] matched.
///
/// Implements `Iterator<Item = usize>` so callers can simply `for bit in mask`.
#[derive(Clone, Copy, Debug)]
pub struct BitMask(pub u32);

impl BitMask {
    const MASK_ALL: u32 = if GROUP_WIDTH == 16 { 0xFFFF } else { 0xFF };

    /// Returns `true` if any slot matched.
    #[inline]
    pub const fn any(self) -> bool {
        self.0 != 0
    }

    /// Index of the lowest matching slot, or `None`.
    #[inline]
    pub const fn lowest(self) -> Option<usize> {
        if self.0 == 0 {
            None
        } else {
            Some(self.0.trailing_zeros() as usize)
        }
    }

    /// Remove the lowest set bit and return the new mask.
    #[inline]
    const fn remove_lowest(self) -> Self {
        BitMask(self.0 & self.0.wrapping_sub(1))
    }

    /// Invert all bits within the group width.
    #[inline]
    pub const fn invert(self) -> Self {
        BitMask(self.0 ^ Self::MASK_ALL)
    }

    /// Number of set bits.
    #[inline]
    pub const fn count(self) -> usize {
        self.0.count_ones() as usize
    }
}

impl Iterator for BitMask {
    type Item = usize;
    #[inline]
    fn next(&mut self) -> Option<usize> {
        let bit = self.lowest()?;
        *self = self.remove_lowest();
        Some(bit)
    }
}
