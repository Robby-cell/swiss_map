//! Low-level iterator yielding pointers to live values in a `RawTable`.

use crate::ctrl::is_full;

/// Low-level iterator that yields pointers to live values.
pub(crate) struct RawIter<T> {
    pub(crate) ctrl: *const u8,
    pub(crate) data: *mut T,
    pub(crate) end: *const u8,
    pub(crate) remaining: usize,
}

impl<T> RawIter<T> {
    /// Advance until the next full slot, returning a pointer to the value.
    ///
    /// # Safety
    /// Must not be called after the table is freed or mutated structurally.
    #[inline]
    pub(crate) unsafe fn next_slot(&mut self) -> Option<*mut T> {
        while self.ctrl < self.end {
            // SAFETY: caller guarantees the table is still alive and `ctrl`
            // has not advanced past `end`.
            let ctrl = unsafe { *self.ctrl };
            let data = self.data;
            self.ctrl = unsafe { self.ctrl.add(1) };
            self.data = unsafe { self.data.add(1) };
            if is_full(ctrl) {
                self.remaining -= 1;
                return Some(data);
            }
        }
        None
    }
}
