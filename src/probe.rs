//! Linear group-stride probing.

use crate::ctrl::h1;
use crate::group::GROUP_WIDTH;

/// Iterator over group starting positions for a given hash.
///
/// Advances by `GROUP_WIDTH` each step and wraps around using `bucket_mask`.
pub(crate) struct ProbeSeq {
    pub pos: usize,
    pub bucket_mask: usize,
}

impl ProbeSeq {
    #[inline]
    pub(crate) fn new(hash: u64, bucket_mask: usize) -> Self {
        ProbeSeq {
            pos: h1(hash) & bucket_mask,
            bucket_mask,
        }
    }

    #[inline]
    pub(crate) fn advance(&mut self) {
        self.pos = (self.pos + GROUP_WIDTH) & self.bucket_mask;
    }
}
