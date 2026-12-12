//! Compact `RnNode` (<= 256 bytes) and refcounted `ClassPool`.

use std::sync::Arc;

use css_match::{FxHashMap, NodeMatch};
use css_paint::Inherited;
use css_schema::ComponentId;
use css_schema::catalog::component;
use css_vars::Vars;

use crate::patch::ResolvedStyle;

/// Sentinel index for no parent.
pub const NO_NODE: u32 = u32::MAX;

/// Component kinds corresponding to `NucRnComponentKind` in `nucss_rn.h`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum ComponentKind {
    #[default]
    View = 0,
    Text = 1,
    TextInput = 2,
    Image = 3,
    ScrollView = 4,
    Svg = 5,
    LiquidGlass = 6,
    Symbol = 7,
    Switch = 8,
    ActivityIndicator = 9,
    Pressable = 10,
    TextSpan = 11,
    CssView = 12,
}

impl ComponentKind {
    pub fn from_u32(v: u32) -> Self {
        match v {
            0 => Self::View,
            1 => Self::Text,
            2 => Self::TextInput,
            3 => Self::Image,
            4 => Self::ScrollView,
            5 => Self::Svg,
            6 => Self::LiquidGlass,
            7 => Self::Symbol,
            8 => Self::Switch,
            9 => Self::ActivityIndicator,
            10 => Self::Pressable,
            11 => Self::TextSpan,
            12 => Self::CssView,
            _ => Self::View,
        }
    }

    pub const fn to_component_id(self) -> ComponentId {
        match self {
            Self::View | Self::LiquidGlass | Self::CssView => component::BOX,
            Self::Text => component::TEXT,
            Self::TextInput => component::TEXT_FIELD,
            Self::Image => component::IMAGE,
            Self::ScrollView => component::SCROLL,
            Self::Svg | Self::Symbol => component::ICON,
            Self::Switch => component::TOGGLE,
            Self::ActivityIndicator => component::PROGRESS,
            Self::Pressable => component::BUTTON,
            Self::TextSpan => component::SPAN,
        }
    }

    #[inline]
    pub const fn is_css_view(self) -> bool {
        #[cfg(feature = "full")]
        {
            matches!(self, Self::CssView)
        }
        #[cfg(not(feature = "full"))]
        {
            false
        }
    }

    pub const fn is_text_like(self) -> bool {
        matches!(self, Self::Text | Self::TextInput | Self::TextSpan)
    }

    pub const fn inherits_color_target(self) -> bool {
        matches!(
            self,
            Self::Text
                | Self::TextInput
                | Self::TextSpan
                | Self::Svg
                | Self::Symbol
                | Self::ActivityIndicator
        )
    }

    pub const fn is_tint_target(self) -> bool {
        matches!(
            self,
            Self::LiquidGlass | Self::Symbol | Self::Switch | Self::Image
        )
    }
}

/// HTML `dir` attribute state on a node (independent of CSS `direction`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum DirAttr {
    #[default]
    Inherit = 0,
    Ltr = 1,
    Rtl = 2,
}

impl DirAttr {
    pub fn from_attr(val: &str) -> Self {
        if val.eq_ignore_ascii_case("rtl") {
            Self::Rtl
        } else if val.eq_ignore_ascii_case("ltr") {
            Self::Ltr
        } else {
            Self::Inherit
        }
    }
}

/// Compact bitflags on `RnNode`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NodeFlags(pub u8);

impl NodeFlags {
    pub const ALIVE: u8 = 1 << 0;
    pub const DIRTY_MATCH: u8 = 1 << 1;
    pub const DIRTY_RESOLVE: u8 = 1 << 2;
    pub const DIRTY_SUBTREE: u8 = 1 << 3;
    pub const HAS_ATTRS: u8 = 1 << 4;
    pub const HAS_INLINE_VARS: u8 = 1 << 5;
    pub const HAS_MOTION: u8 = 1 << 6;
    pub const IS_SURFACE_ROOT: u8 = 1 << 7;

    #[inline]
    pub const fn has(self, bit: u8) -> bool {
        (self.0 & bit) != 0
    }

    #[inline]
    pub fn set(&mut self, bit: u8) {
        self.0 |= bit;
    }

    #[inline]
    pub fn clear(&mut self, bit: u8) {
        self.0 &= !bit;
    }

    #[inline]
    pub fn set_to(&mut self, bit: u8, on: bool) {
        if on {
            self.set(bit);
        } else {
            self.clear(bit);
        }
    }
}

/// Environment/viewport/em dependency bits cached per node.
pub const DEP_ENV_MASK: u16 = 0x03FF; // low 10 bits = css_values::ENV_VARS
pub const DEP_VIEWPORT: u16 = 1 << 10;
pub const DEP_EM: u16 = 1 << 11;
pub const DEP_SCHEME: u16 = 1 << 12;
pub const DEP_CONTAINER: u16 = 1 << 13;

/// Compact per-node state in the dense arena.
/// Target size: <= 256 bytes (160 bytes on 64-bit).
#[derive(Debug)]
pub struct RnNode {
    pub tag: i32,
    pub surface_id: i32,
    pub parent: u32,
    pub class_set: u32,
    pub sibling_index: u32,
    pub generation: u32,
    pub em: f32,
    pub states: u16,
    pub watched_states: u16,
    pub env_deps: u16,
    pub kind: ComponentKind,
    pub flags: NodeFlags,
    pub dir_attr: DirAttr,
    pub is_rtl_tree: bool,
    pub _pad: [u8; 2],
    pub children: Vec<u32>,
    pub own_bloom: [u64; 4],
    pub ancestor_bloom: [u64; 4],
    pub matched: Option<Arc<NodeMatch>>,
    pub vars: Option<Vars>,
    pub inherited: Option<Arc<Inherited>>,
    pub resolved: Option<Box<ResolvedStyle>>,
    #[cfg(feature = "full")]
    pub full: Option<Box<crate::full::FullNodeData>>,
}

impl Default for RnNode {
    fn default() -> Self {
        Self {
            tag: 0,
            surface_id: 0,
            parent: NO_NODE,
            class_set: 0,
            sibling_index: 0,
            generation: 0,
            em: css_values::ROOT_FONT_SIZE,
            states: 0,
            watched_states: 0,
            env_deps: 0,
            kind: ComponentKind::View,
            flags: NodeFlags(0),
            dir_attr: DirAttr::Inherit,
            is_rtl_tree: false,
            _pad: [0; 2],
            children: Vec::new(),
            own_bloom: [0; 4],
            ancestor_bloom: [0; 4],
            matched: None,
            vars: None,
            inherited: None,
            resolved: None,
            #[cfg(feature = "full")]
            full: None,
        }
    }
}

#[derive(Debug)]
struct ClassSlot {
    classes: Box<[String]>,
    refs: u32,
    /// Raw class strings cached in `ClassPool::by_raw` for this slot (at most
    /// `MAX_RAW_KEYS_PER_SLOT`), removed with the slot.
    raw_keys: Vec<Box<str>>,
}

/// Raw spellings cached per class set ("a b", "b a", "a  b"...).
const MAX_RAW_KEYS_PER_SLOT: usize = 4;
/// Upper bound on cached raw class strings; past it new spellings are parsed on every intern.
const MAX_RAW_KEYS: usize = 8192;

/// Refcounted interning pool for class lists. Slot 0 is always the empty class list `&[]`.
#[derive(Debug)]
pub struct ClassPool {
    slots: Vec<ClassSlot>,
    by_classes: FxHashMap<Box<[String]>, u32>,
    /// Raw class strings already parsed, so interning a known spelling allocates nothing.
    by_raw: FxHashMap<Box<str>, u32>,
    free: Vec<u32>,
}

impl Default for ClassPool {
    fn default() -> Self {
        Self::new()
    }
}

impl ClassPool {
    pub fn new() -> Self {
        Self {
            slots: vec![ClassSlot {
                classes: Box::new([]),
                refs: 0,
                raw_keys: Vec::new(),
            }],
            by_classes: FxHashMap::default(),
            by_raw: FxHashMap::default(),
            free: Vec::new(),
        }
    }

    /// Interns a whitespace-separated class string, incrementing its refcount.
    /// Classes are stored sorted and deduplicated for O(1) equality and zero-copy `css-match` lookup.
    pub fn intern_str(&mut self, class_name: &str) -> u32 {
        if let Some(&id) = self.by_raw.get(class_name) {
            self.slots[id as usize].refs += 1;
            return id;
        }
        let mut parts: Vec<String> = class_name
            .split_ascii_whitespace()
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .collect();
        if parts.is_empty() {
            return 0;
        }
        parts.sort();
        parts.dedup();
        let id = self.intern_sorted(parts.into_boxed_slice());
        let slot = &mut self.slots[id as usize];
        if slot.raw_keys.len() < MAX_RAW_KEYS_PER_SLOT && self.by_raw.len() < MAX_RAW_KEYS {
            let raw: Box<str> = class_name.into();
            slot.raw_keys.push(raw.clone());
            self.by_raw.insert(raw, id);
        }
        id
    }

    /// Interns an already-sorted, deduplicated class slice.
    pub fn intern_sorted(&mut self, boxed: Box<[String]>) -> u32 {
        if boxed.is_empty() {
            return 0;
        }
        if let Some(&id) = self.by_classes.get(&boxed) {
            self.slots[id as usize].refs += 1;
            return id;
        }
        let id = if let Some(slot_id) = self.free.pop() {
            self.slots[slot_id as usize] = ClassSlot {
                classes: boxed.clone(),
                refs: 1,
                raw_keys: Vec::new(),
            };
            slot_id
        } else {
            let slot_id = self.slots.len() as u32;
            self.slots.push(ClassSlot {
                classes: boxed.clone(),
                refs: 1,
                raw_keys: Vec::new(),
            });
            slot_id
        };
        self.by_classes.insert(boxed, id);
        id
    }

    /// Checks whether `class_name` parses to the exact same class set as `existing_id`
    /// without mutating the pool.
    pub fn matches_str(&self, existing_id: u32, class_name: &str) -> bool {
        let existing = self.get(existing_id);
        let mut count = 0usize;
        for token in class_name.split_ascii_whitespace() {
            if token.is_empty() {
                continue;
            }
            if existing.binary_search_by(|s| s.as_str().cmp(token)).is_err() {
                return false;
            }
            count += 1;
        }
        if count == 0 {
            return existing.is_empty();
        }
        if count == existing.len() {
            return true;
        }
        // Duplicate tokens in `class_name`: verify every existing class appears.
        existing
            .iter()
            .all(|cls| class_name.split_ascii_whitespace().any(|t| t == cls.as_str()))
    }

    /// Decrements the refcount of a class set and frees it when it reaches 0.
    /// Returns `true` if a slot was freed.
    pub fn release(&mut self, id: u32) -> bool {
        if id == 0 {
            return false;
        }
        if let Some(slot) = self.slots.get_mut(id as usize) {
            if slot.refs == 0 {
                return false;
            }
            slot.refs -= 1;
            if slot.refs == 0 {
                self.by_classes.remove(&slot.classes);
                for raw in slot.raw_keys.drain(..) {
                    self.by_raw.remove(&raw);
                }
                slot.classes = Box::new([]);
                self.free.push(id);
                return true;
            }
        }
        false
    }

    #[inline]
    pub fn get(&self, id: u32) -> &[String] {
        self.slots
            .get(id as usize)
            .map_or(&[], |s| &s.classes)
    }

    /// Number of active (non-empty, referenced) class sets in the pool.
    pub fn active_count(&self) -> usize {
        self.by_classes.len()
    }

    #[cfg(test)]
    fn raw_cache_len(&self) -> usize {
        self.by_raw.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::mem::size_of;

    #[test]
    fn rn_node_fits_within_256_bytes() {
        let sz = size_of::<RnNode>();
        #[cfg(not(feature = "full"))]
        assert_eq!(sz, 160, "unexpected RnNode size {sz}");
        #[cfg(feature = "full")]
        assert_eq!(sz, 168, "unexpected RnNode size {sz}");
        assert!(
            sz <= 256,
            "RnNode size {sz} exceeds hard limit of 256 bytes"
        );
    }

    #[test]
    fn class_pool_intern_and_release_has_zero_leaks() {
        let mut pool = ClassPool::new();
        assert_eq!(pool.intern_str(""), 0);
        assert_eq!(pool.active_count(), 0);

        let a = pool.intern_str("p-4 bg-red-500 p-4");
        let b = pool.intern_str("p-4   bg-red-500");
        assert_eq!(a, b);
        assert_eq!(pool.get(a), &["bg-red-500", "p-4"]);
        assert!(pool.matches_str(a, "p-4 bg-red-500"));
        assert!(!pool.matches_str(a, "p-4"));
        assert_eq!(pool.active_count(), 1);

        assert!(!pool.release(a));
        assert_eq!(pool.active_count(), 1);
        assert!(pool.release(b));
        assert_eq!(pool.active_count(), 0);
    }

    #[test]
    fn class_pool_raw_spelling_cache_shares_slots_and_dies_with_them() {
        let mut pool = ClassPool::new();
        let ab = pool.intern_str("a b");
        let ba = pool.intern_str("b a");
        assert_eq!(ab, ba);
        // Cached spellings resolve to the same slot and keep counting references.
        assert_eq!(pool.intern_str("a b"), ab);
        assert_eq!(pool.intern_str("a  b"), ab);
        assert_eq!(pool.intern_str("a b a"), ab);
        assert_eq!(pool.get(ab), &["a", "b"]);
        assert!(pool.matches_str(ab, "b a"));
        assert!(pool.matches_str(ab, "a b a"));
        assert!(!pool.matches_str(ab, "a"));
        // Four spellings ("a b", "b a", "a  b", "a b a") are cached for the slot.
        assert_eq!(pool.raw_cache_len(), 4);
        assert_eq!(pool.intern_str(" b  a "), ab);
        assert_eq!(pool.raw_cache_len(), 4);

        // Six references: releasing all of them frees the slot and its cached spellings.
        for _ in 0..5 {
            assert!(!pool.release(ab));
        }
        assert!(pool.release(ab));
        assert_eq!(pool.active_count(), 0);
        assert_eq!(pool.raw_cache_len(), 0);

        // A freed slot is reused for a different set; old spellings never resolve to it.
        let c = pool.intern_str("c");
        assert_eq!(c, ab);
        assert_eq!(pool.get(c), &["c"]);
        let ab2 = pool.intern_str("a b");
        assert_ne!(ab2, c);
        assert_eq!(pool.get(ab2), &["a", "b"]);
        assert!(pool.release(c));
        assert!(pool.release(ab2));
        assert_eq!(pool.active_count(), 0);
        assert_eq!(pool.raw_cache_len(), 0);
    }

    #[test]
    fn class_pool_raw_cache_is_bounded() {
        let mut pool = ClassPool::new();
        let mut ids = Vec::new();
        for i in 0..(MAX_RAW_KEYS + 100) {
            ids.push(pool.intern_str(&format!("c{i}")));
        }
        assert_eq!(pool.raw_cache_len(), MAX_RAW_KEYS);
        // Spellings past the bound still intern correctly.
        let last = format!("c{}", MAX_RAW_KEYS + 99);
        assert_eq!(pool.intern_str(&last), *ids.last().unwrap());
        assert_eq!(pool.get(*ids.last().unwrap()), &[last.as_str()]);
        let last_id = *ids.last().unwrap();
        for id in ids {
            assert!(pool.release(id) || id == last_id);
        }
        assert!(pool.release(last_id));
        assert_eq!(pool.active_count(), 0);
        assert_eq!(pool.raw_cache_len(), 0);
    }
}
