//! FxHash (Firefox's, rustc's): a fast hash for keys no outsider chooses — node pointers, class and attribute names
//! of the app's own stylesheet, rule indices. The std `HashMap`'s SipHash, which resists keys chosen to collide, was
//! ~7 % of a first layout of 1000 cards (a profile of the native bench: `Siblings::forget`, sibling positions,
//! `Sheet::names_class` / `class_read_by_others`, `Sheet::node_match`).

use std::collections::{HashMap, HashSet};
use std::hash::{BuildHasherDefault, Hasher};

#[derive(Default, Clone, Copy)]
pub struct FxHasher(u64);

impl Hasher for FxHasher {
    #[inline]
    fn write(&mut self, bytes: &[u8]) {
        let mut chunks = bytes.chunks_exact(8);
        for chunk in &mut chunks {
            let mut b = [0u8; 8];
            b.copy_from_slice(chunk);
            self.write_u64(u64::from_le_bytes(b));
        }
        let rest = chunks.remainder();
        if !rest.is_empty() {
            let mut b = [0u8; 8];
            b[..rest.len()].copy_from_slice(rest);
            self.write_u64(u64::from_le_bytes(b));
        }
    }

    #[inline]
    fn write_u64(&mut self, v: u64) {
        self.0 = (self.0.rotate_left(5) ^ v).wrapping_mul(0x51_7c_c1_b7_27_22_0a_95);
    }

    #[inline]
    fn write_u32(&mut self, v: u32) {
        self.write_u64(u64::from(v));
    }

    #[inline]
    fn write_u16(&mut self, v: u16) {
        self.write_u64(u64::from(v));
    }

    #[inline]
    fn write_u8(&mut self, v: u8) {
        self.write_u64(u64::from(v));
    }

    #[inline]
    fn write_usize(&mut self, v: usize) {
        self.write_u64(v as u64);
    }

    /// The state rotated (as rustc-hash 2 does): the table takes its bucket from the low bits, and the product's low
    /// bits depend only on the key's low bits — all zero for an aligned pointer, which put every node in one
    /// bucket chain.
    #[inline]
    fn finish(&self) -> u64 {
        self.0.rotate_left(26)
    }
}

/// [`FxHasher`]'s builder.
pub type FxBuild = BuildHasherDefault<FxHasher>;
/// A `HashMap` with [`FxHasher`].
pub type FxHashMap<K, V> = HashMap<K, V, FxBuild>;
/// A `HashSet` with [`FxHasher`].
pub type FxHashSet<T> = HashSet<T, FxBuild>;

#[cfg(test)]
mod tests {
    use std::hash::BuildHasher;

    /// Aligned pointers spread over a table's low bits.
    #[test]
    fn aligned_keys_spread() {
        let build = super::FxBuild::default();
        let low: std::collections::HashSet<u64> = (0..1024u64)
            .map(|i| build.hash_one(0x1_0000_0000 + i * 2240) & 1023)
            .collect();
        assert!(low.len() > 512, "{} distinct buckets of 1024", low.len());
    }
}
