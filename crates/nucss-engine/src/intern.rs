//! Reference-counted interning of node class lists (`CssNode::class_list`).
//!
//! Almost every UI tree repeats a small set of `className` strings across hundreds or thousands of
//! nodes. Interning each unique ordered class list into a 4-byte [`ClassListId`] eliminates
//! per-node `Vec<String>` allocations on `nuc_node_set_class_name`, preserves author class order
//! (required by `[class^="..."]` / `[class="..."]`), and caches `(ComponentId, kind_id)` lookups
//! directly on each slot.

use std::collections::HashMap;
use std::hash::Hasher;

use css_match::{FxBuild, FxHasher};
use css_schema::ComponentId;

use crate::css::NO_ELEMENT;

/// Cap on the raw `className -> (slot, generation)` cache to bound memory under dynamic class names.
const RAW_CACHE_LIMIT: usize = 4_096;

/// Number of inline `(ComponentId, kind_id)` pairs cached on each slot.
const KIND_CACHE_INLINE: usize = 2;

/// Handle to an interned, deduplicated, author-ordered class list in [`ClassInterner`].
///
/// Intentionally neither `Clone` nor `Copy` so every acquired handle is released exactly once.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct ClassListId(u32);

impl ClassListId {
    /// Permanent empty class list (`&[]`), always at slot 0.
    pub(crate) const EMPTY: Self = Self(0);

    #[inline(always)]
    pub(crate) fn index(&self) -> usize {
        self.0 as usize
    }
}

impl Default for ClassListId {
    #[inline(always)]
    fn default() -> Self {
        Self::EMPTY
    }
}

/// One slot in [`ClassInterner`].
pub(crate) struct ClassListSlot {
    /// Author-ordered, deduplicated class names (`&[]` for slot 0 and freed slots).
    pub(crate) classes: Box<[String]>,
    /// Hash of `classes` in [`ClassInterner::by_hash`].
    hash: u64,
    /// Active node references (`u32::MAX` for immortal slot 0; `0` when on the free list).
    ref_count: u32,
    /// Incremented on every free to prevent ABA reuse hits in [`ClassInterner::raw_cache`].
    generation: u32,
    /// Small inline cache from `ComponentId` to `Engine` `kind_id` (cleared when the slot is freed).
    kind_cache: [(ComponentId, u32); KIND_CACHE_INLINE],
    kind_cache_len: u8,
}

impl ClassListSlot {
    fn empty_permanent() -> Self {
        let mut kind_cache = [(NO_ELEMENT, 0); KIND_CACHE_INLINE];
        kind_cache[0] = (NO_ELEMENT, 0);
        Self {
            classes: Box::default(),
            hash: class_list_hash(&[]),
            ref_count: u32::MAX,
            generation: 0,
            kind_cache,
            kind_cache_len: 1,
        }
    }

    #[inline(always)]
    pub(crate) fn as_slice(&self) -> &[String] {
        &self.classes
    }
}

/// Inline single-entry hash bucket for [`ClassInterner::by_hash`], avoiding a `Vec` allocation
/// on the 99.99%+ collision-free case.
enum HashBucket {
    One(u32),
    Many(Vec<u32>),
}

impl HashBucket {
    #[inline(always)]
    fn as_slice(&self) -> &[u32] {
        match self {
            Self::One(idx) => std::slice::from_ref(idx),
            Self::Many(vec) => vec.as_slice(),
        }
    }
}

/// Per-thread interner of ordered class lists owned by [`crate::css::Engine`].
pub(crate) struct ClassInterner {
    slots: Vec<ClassListSlot>,
    free: Vec<u32>,
    /// Exact ordered class-list hash -> candidate live slot indices.
    by_hash: HashMap<u64, HashBucket, FxBuild>,
    /// Bounded raw `className` string -> `(slot_idx, generation)` fast-path cache.
    raw_cache: HashMap<Box<str>, (u32, u32), FxBuild>,
}

impl ClassInterner {
    pub(crate) fn new() -> Self {
        Self {
            slots: vec![ClassListSlot::empty_permanent()],
            free: Vec::new(),
            by_hash: HashMap::default(),
            raw_cache: HashMap::default(),
        }
    }

    #[inline(always)]
    pub(crate) fn slots(&self) -> &[ClassListSlot] {
        &self.slots
    }

    #[inline(always)]
    pub(crate) fn get(&self, id: &ClassListId) -> &[String] {
        &self.slots[id.index()].classes
    }

    #[inline(always)]
    pub(crate) fn get_by_index(&self, index: usize) -> &[String] {
        &self.slots[index].classes
    }

    /// Look up a cached `kind_id` for `(class_list_index, component)`.
    #[inline]
    pub(crate) fn cached_kind(&self, index: usize, component: ComponentId) -> Option<u32> {
        let slot = &self.slots[index];
        for &(c, id) in &slot.kind_cache[..slot.kind_cache_len as usize] {
            if c == component {
                return Some(id);
            }
        }
        None
    }

    /// Record `(component, kind_id)` in the slot's inline cache if space remains.
    #[inline]
    pub(crate) fn cache_kind(&mut self, index: usize, component: ComponentId, kind_id: u32) {
        let slot = &mut self.slots[index];
        let len = slot.kind_cache_len as usize;
        for &(c, _) in &slot.kind_cache[..len] {
            if c == component {
                return;
            }
        }
        if len < KIND_CACHE_INLINE {
            slot.kind_cache[len] = (component, kind_id);
            slot.kind_cache_len = (len + 1) as u8;
        }
    }

    /// Intern raw `className` bytes (UTF-8, lossy on invalid sequences), acquiring one reference.
    pub(crate) fn intern_bytes(&mut self, bytes: &[u8]) -> ClassListId {
        if bytes.is_empty() {
            return ClassListId::EMPTY;
        }
        match std::str::from_utf8(bytes) {
            Ok(raw) => self.intern_str(raw),
            Err(_) => {
                let lossy = String::from_utf8_lossy(bytes);
                self.intern_str(&lossy)
            }
        }
    }

    /// Intern a `className` string, acquiring one reference.
    pub(crate) fn intern_str(&mut self, raw: &str) -> ClassListId {
        if raw.is_empty() {
            return ClassListId::EMPTY;
        }

        if let Some(&(idx, generation)) = self.raw_cache.get(raw) {
            let slot = &mut self.slots[idx as usize];
            if slot.generation == generation && slot.ref_count > 0 {
                if idx != 0 {
                    slot.ref_count = slot.ref_count.saturating_add(1);
                }
                return ClassListId(idx);
            }
        }

        const INLINE_PARTS: usize = 8;
        let mut inline_parts = [""; INLINE_PARTS];
        let mut inline_len = 0usize;
        let mut overflow_parts: Option<Vec<&str>> = None;
        for c in raw.split_ascii_whitespace() {
            if let Some(parts) = overflow_parts.as_mut() {
                if !parts.contains(&c) {
                    parts.push(c);
                }
            } else if !inline_parts[..inline_len].contains(&c) {
                if inline_len < INLINE_PARTS {
                    inline_parts[inline_len] = c;
                    inline_len += 1;
                } else {
                    let mut v = Vec::with_capacity(INLINE_PARTS + 4);
                    v.extend_from_slice(&inline_parts);
                    v.push(c);
                    overflow_parts = Some(v);
                }
            }
        }
        let parts: &[&str] = match overflow_parts.as_deref() {
            Some(v) => v,
            None => &inline_parts[..inline_len],
        };

        if parts.is_empty() {
            self.insert_raw_cache(raw, 0, 0);
            return ClassListId::EMPTY;
        }

        let hash = class_list_hash(parts);
        if let Some(bucket) = self.by_hash.get(&hash) {
            for &idx in bucket.as_slice() {
                let slot = &self.slots[idx as usize];
                if slot.classes.len() == parts.len()
                    && slot
                        .classes
                        .iter()
                        .map(String::as_str)
                        .eq(parts.iter().copied())
                {
                    let generation = slot.generation;
                    let slot_mut = &mut self.slots[idx as usize];
                    slot_mut.ref_count = slot_mut.ref_count.saturating_add(1);
                    self.insert_raw_cache(raw, idx, generation);
                    return ClassListId(idx);
                }
            }
        }

        let classes: Box<[String]> = parts
            .iter()
            .map(|c| (*c).to_owned())
            .collect::<Vec<_>>()
            .into_boxed_slice();

        let (idx, generation) = if let Some(idx) = self.free.pop() {
            let slot = &mut self.slots[idx as usize];
            debug_assert_eq!(slot.ref_count, 0);
            slot.classes = classes;
            slot.hash = hash;
            slot.ref_count = 1;
            slot.kind_cache_len = 0;
            (idx, slot.generation)
        } else {
            let idx = u32::try_from(self.slots.len()).expect("class list interner overflow");
            self.slots.push(ClassListSlot {
                classes,
                hash,
                ref_count: 1,
                generation: 0,
                kind_cache: [(NO_ELEMENT, 0); KIND_CACHE_INLINE],
                kind_cache_len: 0,
            });
            (idx, 0)
        };

        match self.by_hash.get_mut(&hash) {
            Some(HashBucket::One(existing)) => {
                let first = *existing;
                self.by_hash
                    .insert(hash, HashBucket::Many(vec![first, idx]));
            }
            Some(HashBucket::Many(vec)) => vec.push(idx),
            None => {
                self.by_hash.insert(hash, HashBucket::One(idx));
            }
        }
        self.insert_raw_cache(raw, idx, generation);
        ClassListId(idx)
    }

    /// Release one reference to `id`. Releasing slot 0 (`EMPTY`) is a no-op.
    pub(crate) fn release(&mut self, id: ClassListId) {
        let idx = id.0 as usize;
        if idx == 0 {
            return;
        }
        let slot = &mut self.slots[idx];
        debug_assert!(slot.ref_count > 0, "ClassListId double release");
        if slot.ref_count == u32::MAX {
            return;
        }
        slot.ref_count -= 1;
        if slot.ref_count == 0 {
            let hash = slot.hash;
            slot.classes = Box::default();
            slot.kind_cache_len = 0;
            slot.generation = slot.generation.wrapping_add(1);
            let remove_entry = match self.by_hash.get_mut(&hash) {
                Some(HashBucket::One(existing)) => *existing == id.0,
                Some(HashBucket::Many(vec)) => {
                    if let Some(pos) = vec.iter().position(|&s| s == id.0) {
                        vec.swap_remove(pos);
                    }
                    vec.is_empty()
                }
                None => false,
            };
            if remove_entry {
                self.by_hash.remove(&hash);
            }
            self.free.push(id.0);
        }
    }

    /// Number of currently live slots, including permanent slot 0 (`&[]`).
    pub(crate) fn live_slots(&self) -> usize {
        self.slots.len() - self.free.len()
    }

    fn insert_raw_cache(&mut self, raw: &str, idx: u32, generation: u32) {
        if let Some(entry) = self.raw_cache.get_mut(raw) {
            *entry = (idx, generation);
            return;
        }
        if self.raw_cache.len() >= RAW_CACHE_LIMIT {
            let slots = &self.slots;
            self.raw_cache.retain(|_, &mut (slot_idx, slot_gen)| {
                slot_idx == 0
                    || (slots[slot_idx as usize].generation == slot_gen
                        && slots[slot_idx as usize].ref_count > 0)
            });
            if self.raw_cache.len() >= RAW_CACHE_LIMIT {
                self.raw_cache.clear();
            }
        }
        self.raw_cache.insert(Box::from(raw), (idx, generation));
    }
}

fn class_list_hash(classes: &[&str]) -> u64 {
    let mut h = FxHasher::default();
    for c in classes {
        h.write(c.as_bytes());
        h.write_u8(0xff);
    }
    h.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_dedupes_and_handles_empty_or_whitespace() {
        let mut interner = ClassInterner::new();
        assert_eq!(interner.live_slots(), 1);

        let empty = interner.intern_str("");
        assert_eq!(empty, ClassListId::EMPTY);
        let ws = interner.intern_str("   \t\n  ");
        assert_eq!(ws, ClassListId::EMPTY);
        assert_eq!(interner.live_slots(), 1);

        let id = interner.intern_str("  card  md:flex card\tw-1/2\n");
        assert_eq!(interner.get(&id), ["card", "md:flex", "w-1/2"]);
        assert_eq!(interner.live_slots(), 2);

        // Equivalent class list with different whitespace shares the same slot.
        let same = interner.intern_str("card md:flex w-1/2");
        assert_eq!(id, same);
        assert_eq!(interner.live_slots(), 2);

        interner.release(empty);
        interner.release(ws);
        interner.release(id);
        assert_eq!(interner.live_slots(), 2);
        interner.release(same);
        assert_eq!(interner.live_slots(), 1);
    }

    #[test]
    fn preserves_author_order() {
        let mut interner = ClassInterner::new();
        let ab = interner.intern_str("a b");
        let ba = interner.intern_str("b a");
        assert_ne!(ab, ba);
        assert_eq!(interner.get(&ab), ["a", "b"]);
        assert_eq!(interner.get(&ba), ["b", "a"]);

        interner.release(ab);
        interner.release(ba);
        assert_eq!(interner.live_slots(), 1);
    }

    #[test]
    fn invalid_utf8_is_lossy_and_cached() {
        let mut interner = ClassInterner::new();
        let bytes = b"foo \xff bar";
        let a = interner.intern_bytes(bytes);
        let b = interner.intern_bytes(bytes);
        assert_eq!(a, b);
        assert_eq!(interner.get(&a), ["foo", "\u{FFFD}", "bar"]);
        interner.release(a);
        interner.release(b);
        assert_eq!(interner.live_slots(), 1);
    }

    #[test]
    fn generation_prevents_aba_in_raw_cache_and_reuses_slots() {
        let mut interner = ClassInterner::new();
        let first = interner.intern_str("only-once");
        let first_idx = first.index();
        assert_eq!(interner.live_slots(), 2);
        interner.release(first);
        assert_eq!(interner.live_slots(), 1);

        // Reuses the freed slot for a different class list; generation bumps.
        let second = interner.intern_str("reused-slot");
        assert_eq!(second.index(), first_idx);
        assert_eq!(interner.get(&second), ["reused-slot"]);

        // Looking up the old raw string must NOT hit `second` via stale raw_cache!
        let again = interner.intern_str("only-once");
        assert_ne!(again, second);
        assert_eq!(interner.get(&again), ["only-once"]);

        interner.release(second);
        interner.release(again);
        assert_eq!(interner.live_slots(), 1);
    }

    #[test]
    fn ten_thousand_unique_lists_reuse_slots_cleanly() {
        let mut interner = ClassInterner::new();
        let mut ids = Vec::with_capacity(10_000);
        for i in 0..10_000 {
            ids.push(interner.intern_str(&format!("dyn-{i}")));
        }
        assert_eq!(interner.live_slots(), 10_001);
        for id in ids {
            interner.release(id);
        }
        assert_eq!(interner.live_slots(), 1);
    }
}
