//! Control-byte constants and hash splitting helpers.

/// An unoccupied slot with no history.
pub const EMPTY: u8 = 0b1111_1111;
/// A slot that held a value but has been removed (probe chains must cross it).
pub const DELETED: u8 = 0b1000_0000;
/// A full slot carries h2(hash) in bits [6:0], with bit 7 = 0.

/// `true` iff `ctrl` is a full (occupied) control byte.
#[inline(always)]
pub const fn is_full(ctrl: u8) -> bool {
    ctrl & 0x80 == 0
}

/// High 57 bits of the hash – used as the bucket index.
#[inline(always)]
pub const fn h1(hash: u64) -> usize {
    (hash >> 7) as usize
}

/// Low 7 bits of the hash – stored in the control byte of a full slot.
#[inline(always)]
pub const fn h2(hash: u64) -> u8 {
    (hash & 0x7F) as u8
}

/// Static sentinel used by empty (unallocated) tables.
///
/// `GROUP_WIDTH` bytes of `EMPTY` is enough to satisfy any probe that starts
/// at position 0 – the only possibility when `bucket_mask == 0`.
pub static EMPTY_CTRL: [u8; 64] = [EMPTY; 64];
