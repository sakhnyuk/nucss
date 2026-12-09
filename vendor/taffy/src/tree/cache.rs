//! A cache for storing the results of layout computation

use crate::RequestedAxis;
use crate::geometry::Size;
use crate::style::AvailableSpace;
#[cfg(feature = "content_size")]
use crate::tree::ScrollableOverflow;
use crate::tree::{Baselines, CollapsibleMarginSet, LayoutInput, LayoutOutput, OofCandidates, RunMode, SizingMode};
use crate::util::sys::Box;
use core::cell::Cell;

/// The maximum number of measurement cache entries for each node in the tree
const CACHE_SIZE: usize = 9;
/// Number of measurement entries stored inline in [`Cache`]
const INLINE_MEASURES: usize = 2;
/// Number of measurement entries stored in the lazy overflow allocation
const OVERFLOW_MEASURES: usize = CACHE_SIZE - INLINE_MEASURES;

/// `f32::INFINITY` as a u32
const INFINITY_BITS: u32 = f32::INFINITY.to_bits();
/// `f32::NEG_INFINITY` as a u32
const NEG_INFINITY_BITS: u32 = f32::NEG_INFINITY.to_bits();

// The `CacheKey` encodes two f32s as a u64. We know that the f32s will always be
// non-negative, so we pack two extra bits encoding the `RequestedAxis` into the
// sign bits of the f32s. These constants help to encode and decode those bits.

/// The sign bit of the first f32
const SIGN_BIT_1: u64 = 1u64 << 63;
/// The sign bit of the second f32
const SIGN_BIT_2: u64 = 1u64 << 31;
/// Mask of both sign bits (used to compute NON_SIGN_BITS_MASK)
const BOTH_SIGN_BITS_MASK: u64 = SIGN_BIT_1 | SIGN_BIT_2;
/// Mask of excluding the sign bits (used when setting/getting the size excluding the packed bits)
const NON_SIGN_BITS_MASK: u64 = !BOTH_SIGN_BITS_MASK;

// Cache::flags bit layout (`u16`, bits 0..=8 defined, bits 9..=15 free):
/// Bit 0: `final_*` fields hold a valid `PerformLayout` cache entry.
const FLAG_HAS_FINAL: u16 = 1 << 0;
/// Bit 1: normalized `known_dimensions_are_definite.width` for the final entry.
const FLAG_FINAL_KD_DEF_W: u16 = 1 << 1;
/// Bit 2: normalized `known_dimensions_are_definite.height` for the final entry.
const FLAG_FINAL_KD_DEF_H: u16 = 1 << 2;
/// Bit 3: `LayoutOutput::margins_can_collapse_through` for the final entry.
const FLAG_FINAL_COLLAPSE_THROUGH: u16 = 1 << 3;
/// Bit 4: the final entry includes a computed `scrollable_overflow_rect`.
const FLAG_FINAL_HAS_OVERFLOW: u16 = 1 << 4;
/// Bit 5: `LayoutOutput::depended_on_indefinite_height` (or bubbled OOF) on the final entry.
const FLAG_FINAL_DEP_INDEFINITE_HEIGHT: u16 = 1 << 5;
/// Bit 6: `final_baseline_first` is `Some(...)` (distinguishes `Some(NaN)` from `None`).
const FLAG_FINAL_HAS_BASELINE_FIRST: u16 = 1 << 6;
/// Bit 7: `known_dimensions.height` was `None` on the final entry (explicit bit because
/// `mixed_cache_key` aliases `Some(+inf)` / `Some(-0.0)` with `None` + `AvailableSpace`).
const FLAG_FINAL_KNOWN_HEIGHT_WAS_NONE: u16 = 1 << 7;
/// Bit 8: the final entry was computed with finite non-negative `known_dimensions` on both axes,
/// empty `oof_candidates`, and a style free of percentage/calc height dependencies, so its output
/// does not depend on `parent_size.height`.
const FLAG_FINAL_PARENT_H_FREE: u16 = 1 << 8;
/// Mask for the normalized `known_dimensions_are_definite` bits of the final entry.
const FLAG_FINAL_KD_DEF_MASK: u16 = FLAG_FINAL_KD_DEF_W | FLAG_FINAL_KD_DEF_H;
/// Mask over `final_parent_size` keeping `parent_size.width` (bits 32..62) and both `axis`
/// sign bits (bits 63 and 31) while ignoring `parent_size.height` (bits 0..30).
const FINAL_PARENT_W_AND_AXIS_MASK: u64 = 0xFFFF_FFFF_8000_0000;

// MeasureEntry::flags bit layout:
/// Bit 0: `RequestedAxis::Horizontal`
const MEASURE_AXIS_H: u8 = 0b0001;
/// Bit 1: `RequestedAxis::Vertical`
const MEASURE_AXIS_V: u8 = 0b0010;
/// Bits 0..2: `RequestedAxis::Both`
const MEASURE_AXIS_BOTH: u8 = MEASURE_AXIS_H | MEASURE_AXIS_V;
/// Mask for the `RequestedAxis` bits
const MEASURE_AXIS_MASK: u8 = 0b0011;
/// Bit 2: normalized `known_dimensions_are_definite.width`
const MEASURE_KD_DEF_W: u8 = 0b0100;
/// Bit 3: normalized `known_dimensions_are_definite.height`
const MEASURE_KD_DEF_H: u8 = 0b1000;
/// Mask for the normalized `known_dimensions_are_definite` bits
const MEASURE_KD_DEF_MASK: u8 = MEASURE_KD_DEF_W | MEASURE_KD_DEF_H;

/// Pack `Option<f32>` into `u32`
#[inline(always)]
fn option_cache_key(input: Option<f32>) -> u32 {
    match input {
        Some(value) => value.to_bits(),
        None => INFINITY_BITS,
    }
}

/// Pack `Size<Option<f32>>` into `u64`
#[inline(always)]
fn size_option_cache_key(input: Size<Option<f32>>) -> u64 {
    (option_cache_key(input.width) as u64) << 32 | option_cache_key(input.height) as u64
}

/// Pack `AvailableSpace` into `u32`
#[inline(always)]
fn available_space_cache_key(input: AvailableSpace) -> u32 {
    match input {
        AvailableSpace::Definite(value) => (-value).to_bits(),
        AvailableSpace::MinContent => NEG_INFINITY_BITS,
        AvailableSpace::MaxContent => INFINITY_BITS,
    }
}

/// Encodes combination of a `known_dimension` (Option<f32>) and `AvailableSpace` in
/// a single dimension into a cache key in a single dimension.
#[inline(always)]
fn mixed_cache_key(kd: Option<f32>, avs: AvailableSpace) -> u32 {
    kd.map(|kd| kd.to_bits()).unwrap_or_else(|| available_space_cache_key(avs))
}

/// Encodes combination of a `known_dimension` (Option<f32>) and `AvailableSpace` in
/// two dimensions into a cache key in a single dimension.
#[inline(always)]
fn size_mixed_cache_key(kd: Size<Option<f32>>, avs: Size<AvailableSpace>) -> u64 {
    (mixed_cache_key(kd.width, avs.width) as u64) << 32 | mixed_cache_key(kd.height, avs.height) as u64
}

/// Pack `parent_size` and `axis` into a single `u64` for final layout caching
#[inline(always)]
fn final_parent_size_key(input: &LayoutInput) -> u64 {
    let extra_bits = match input.axis {
        RequestedAxis::Horizontal => SIGN_BIT_1,
        RequestedAxis::Vertical => SIGN_BIT_2,
        RequestedAxis::Both => SIGN_BIT_1 | SIGN_BIT_2,
    };
    (size_option_cache_key(input.parent_size) & NON_SIGN_BITS_MASK) | extra_bits
}

/// Normalized `known_dimensions_are_definite` bits for the final entry (`FLAG_FINAL_KD_DEF_W/H`)
#[inline(always)]
fn final_kd_def_bits(input: &LayoutInput) -> u16 {
    let w = (input.known_dimensions_are_definite.width || input.known_dimensions.width.is_none()) as u16;
    let h = (input.known_dimensions_are_definite.height || input.known_dimensions.height.is_none()) as u16;
    (w * FLAG_FINAL_KD_DEF_W) | (h * FLAG_FINAL_KD_DEF_H)
}

/// The layout inputs that affect a node's layout but are not part of the per-entry key: the
/// [`SizingMode`] and whether each of the node's vertical margins is collapsible, packed into a `u8`.
///
/// These are determined by the layout algorithm of the node's parent and by the node's own style,
/// so they only change for a given node when one of those changes. Rather than keying every entry
/// on them, a [`Cache`] records the single mode that all of its entries were computed with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct CacheMode(u8);

impl CacheMode {
    /// Set if the sizing mode is `SizingMode::InherentSize`
    const INHERENT_SIZE_BIT: u8 = 0b001;
    /// Set if the node's top margin is collapsible
    const COLLAPSIBLE_START_MARGIN_BIT: u8 = 0b010;
    /// Set if the node's bottom margin is collapsible
    const COLLAPSIBLE_END_MARGIN_BIT: u8 = 0b100;

    /// The mode of a cache that has never been stored to. Which mode this is does not matter,
    /// as such a cache has no entries.
    const INITIAL: Self = Self(0);
}

impl From<&LayoutInput> for CacheMode {
    #[inline(always)]
    fn from(input: &LayoutInput) -> Self {
        let inherent_size = matches!(input.sizing_mode, SizingMode::InherentSize) as u8;
        let collapsible = input.vertical_margins_are_collapsible;
        Self(
            (inherent_size * Self::INHERENT_SIZE_BIT)
                | (collapsible.start as u8 * Self::COLLAPSIBLE_START_MARGIN_BIT)
                | (collapsible.end as u8 * Self::COLLAPSIBLE_END_MARGIN_BIT),
        )
    }
}

#[cfg(all(debug_assertions, feature = "std"))]
std::thread_local! {
    /// See [`cache_mode_change_evictions`]
    static MODE_CHANGE_EVICTIONS: core::cell::Cell<usize> = const { core::cell::Cell::new(0) };
}

/// The number of times that the current thread has stored a result into a non-empty [`Cache`]
/// whose entries were computed with a different `sizing_mode` or `vertical_margins_are_collapsible`,
/// dropping those entries.
///
/// This is expected when the layout algorithm of a node's parent has changed since the node was
/// last laid out. It must not happen while laying out a tree whose caches started out empty: that
/// would mean that Taffy lays a node out with more than one mode in a single pass, with each
/// change of mode throwing away the node's cache. Taffy's test suite uses this function to check
/// that. Only available in debug builds.
#[doc(hidden)]
#[cfg(all(debug_assertions, feature = "std"))]
pub fn cache_mode_change_evictions() -> usize {
    MODE_CHANGE_EVICTIONS.with(|count| count.get())
}

/// Compact 24-byte measurement cache entry for `RunMode::ComputeSize`.
///
/// `ComputeSize` lookups only inspect the x-axis of `parent_size`, so `parent_size.height` is
/// omitted. The sign bit of `parent_width` is cleared so `-0.0` and `+0.0` match identically to
/// `CacheKey`.
#[derive(Debug, Clone, Copy, PartialEq)]
struct MeasureEntry {
    /// Mixed `known_dimensions` + `available_space` key
    kd_available_space: u64,
    /// The cached outer size
    size: Size<f32>,
    /// `((parent_size >> 32) as u32) & 0x7FFF_FFFF` (preserves `-0.0 == +0.0`)
    parent_width: u32,
    /// Bits 0..2: `RequestedAxis`; bits 2..4: normalized `known_dimensions_are_definite`
    flags: u8,
}

impl MeasureEntry {
    const EMPTY: Self = Self { kd_available_space: 0, size: Size::ZERO, parent_width: 0, flags: 0 };

    #[inline(always)]
    fn parent_width_from_input(input: &LayoutInput) -> u32 {
        option_cache_key(input.parent_size.width) & 0x7FFF_FFFF
    }

    #[inline(always)]
    fn flags_from_input(input: &LayoutInput) -> u8 {
        let axis_bits = match input.axis {
            RequestedAxis::Horizontal => MEASURE_AXIS_H,
            RequestedAxis::Vertical => MEASURE_AXIS_V,
            RequestedAxis::Both => MEASURE_AXIS_BOTH,
        };
        let kd_def_w = (input.known_dimensions_are_definite.width || input.known_dimensions.width.is_none()) as u8;
        let kd_def_h = (input.known_dimensions_are_definite.height || input.known_dimensions.height.is_none()) as u8;
        axis_bits | (kd_def_w * MEASURE_KD_DEF_W) | (kd_def_h * MEASURE_KD_DEF_H)
    }

    #[inline(always)]
    fn matches_get(&self, kd_available_space: u64, parent_width: u32, query_flags: u8) -> bool {
        if self.kd_available_space != kd_available_space
            || self.parent_width != parent_width
            || (self.flags & MEASURE_KD_DEF_MASK) != (query_flags & MEASURE_KD_DEF_MASK)
        {
            return false;
        }
        let entry_axis = self.flags & MEASURE_AXIS_MASK;
        entry_axis == MEASURE_AXIS_BOTH || entry_axis == (query_flags & MEASURE_AXIS_MASK)
    }

    #[inline(always)]
    fn matches_exact(&self, kd_available_space: u64, parent_width: u32, flags: u8) -> bool {
        self.kd_available_space == kd_available_space && self.parent_width == parent_width && self.flags == flags
    }
}

/// Rarely allocated overflow storage for measurement entries `2..CACHE_SIZE` and the clock
/// eviction bitmask.
///
/// Using `Cell<u16>` keeps `Cache` single-threaded (`Send + !Sync`) with zero atomics while
/// preserving the `&self` signature of [`Cache::get`].
#[derive(Debug, Clone)]
struct OverflowMeasures {
    entries: [MeasureEntry; OVERFLOW_MEASURES],
    recently_used: Cell<u16>,
    /// Clock eviction cursor (only advances once `measure_len == CACHE_SIZE`).
    next_measure_entry: u8,
}

impl OverflowMeasures {
    #[inline]
    fn new(recently_used: u16) -> Self {
        Self {
            entries: [MeasureEntry::EMPTY; OVERFLOW_MEASURES],
            recently_used: Cell::new(recently_used),
            next_measure_entry: 0,
        }
    }
}

/// Rarely needed fields of a cached `PerformLayout` result (bubbled out-of-flow candidates and
/// last baseline).
#[derive(Debug, Clone, PartialEq)]
struct FinalExtras {
    oof_candidates: OofCandidates,
    baseline_last: Option<f32>,
}

impl FinalExtras {
    #[inline]
    fn is_default(&self) -> bool {
        self.oof_candidates.is_empty() && self.baseline_last.is_none()
    }
}

/// A compact, single-threaded cache for storing the results of sizing and laying out a node.
///
/// Stores the `PerformLayout` result inline (with rare OOF / last-baseline fields boxed on demand)
/// and 2 `ComputeSize` entries inline (spilling slots `2..9` into a lazy box).
#[derive(Debug)]
pub struct Cache {
    /// Mixed `known_dimensions` + `available_space` key for the final layout entry
    final_kd_available_space: u64,
    /// Packed `parent_size` + `RequestedAxis` key for the final layout entry
    final_parent_size: u64,
    /// Rare fields of the final layout entry (OOF candidates, last baseline)
    final_extras: Option<Box<FinalExtras>>,
    /// Lazy overflow for measurement entries `2..9` and clock-eviction bitmask
    overflow_measures: Option<Box<OverflowMeasures>>,
    /// Inline measurement entries `0..2`
    inline_measures: [MeasureEntry; INLINE_MEASURES],
    /// Cached `LayoutOutput::size` of the final layout entry
    final_size: Size<f32>,
    #[cfg(feature = "content_size")]
    /// Cached `LayoutOutput::scrollable_overflow_rect` of the final layout entry
    final_scrollable_overflow: ScrollableOverflow,
    /// Cached `LayoutOutput::top_margin` of the final layout entry
    final_top_margin: CollapsibleMarginSet,
    /// Cached `LayoutOutput::bottom_margin` of the final layout entry
    final_bottom_margin: CollapsibleMarginSet,
    /// Cached `LayoutOutput::baselines.first` (valid iff `FLAG_FINAL_HAS_BASELINE_FIRST` is set)
    final_baseline_first: f32,
    /// Packed cache state flags (see `FLAG_*` constants)
    flags: u16,
    /// The `sizing_mode` and `vertical_margins_are_collapsible` inputs that all of the cache's
    /// entries were computed with. Results are only retrieved for inputs that have the same mode,
    /// and storing a result that was computed with a different mode drops the existing entries.
    mode: CacheMode,
    /// Number of valid measurement entries (`0..=CACHE_SIZE`)
    measure_len: u8,
}

impl Clone for Cache {
    fn clone(&self) -> Self {
        let has_final = (self.flags & FLAG_HAS_FINAL) != 0;
        let final_extras =
            if has_final { self.final_extras.as_ref().filter(|e| !e.is_default()).cloned() } else { None };
        let overflow_measures =
            if (self.measure_len as usize) > INLINE_MEASURES { self.overflow_measures.clone() } else { None };
        Self {
            final_kd_available_space: self.final_kd_available_space,
            final_parent_size: self.final_parent_size,
            final_extras,
            overflow_measures,
            inline_measures: self.inline_measures,
            final_size: self.final_size,
            #[cfg(feature = "content_size")]
            final_scrollable_overflow: self.final_scrollable_overflow,
            final_top_margin: self.final_top_margin,
            final_bottom_margin: self.final_bottom_margin,
            final_baseline_first: self.final_baseline_first,
            flags: self.flags,
            mode: self.mode,
            measure_len: self.measure_len,
        }
    }
}

impl PartialEq for Cache {
    fn eq(&self, other: &Self) -> bool {
        if self.is_empty() && other.is_empty() {
            return true;
        }
        if self.mode != other.mode || self.flags != other.flags || self.measure_len != other.measure_len {
            return false;
        }
        if (self.flags & FLAG_HAS_FINAL) != 0 {
            if self.final_kd_available_space != other.final_kd_available_space
                || self.final_parent_size != other.final_parent_size
                || self.final_size != other.final_size
            {
                return false;
            }
            #[cfg(feature = "content_size")]
            if self.final_scrollable_overflow != other.final_scrollable_overflow {
                return false;
            }
            if self.final_top_margin != other.final_top_margin || self.final_bottom_margin != other.final_bottom_margin
            {
                return false;
            }
            if (self.flags & FLAG_FINAL_HAS_BASELINE_FIRST) != 0
                && self.final_baseline_first != other.final_baseline_first
            {
                return false;
            }
            let self_extras = self.final_extras.as_deref().filter(|e| !e.is_default());
            let other_extras = other.final_extras.as_deref().filter(|e| !e.is_default());
            if self_extras != other_extras {
                return false;
            }
        }
        let len = self.measure_len as usize;
        let inline_len = len.min(INLINE_MEASURES);
        if self.inline_measures[..inline_len] != other.inline_measures[..inline_len] {
            return false;
        }
        if len > INLINE_MEASURES {
            let ov_len = len - INLINE_MEASURES;
            let self_ov = self.overflow_measures.as_ref().expect("overflow_measures present when measure_len > 2");
            let other_ov = other.overflow_measures.as_ref().expect("overflow_measures present when measure_len > 2");
            if self_ov.entries[..ov_len] != other_ov.entries[..ov_len] {
                return false;
            }
            if len == CACHE_SIZE
                && (self_ov.next_measure_entry != other_ov.next_measure_entry
                    || self_ov.recently_used.get() != other_ov.recently_used.get())
            {
                return false;
            }
        }
        true
    }
}

impl Default for Cache {
    fn default() -> Self {
        Self::new()
    }
}

impl Cache {
    /// Create a new empty cache
    pub const fn new() -> Self {
        Self {
            final_kd_available_space: 0,
            final_parent_size: 0,
            final_extras: None,
            overflow_measures: None,
            inline_measures: [MeasureEntry::EMPTY; INLINE_MEASURES],
            final_size: Size::ZERO,
            #[cfg(feature = "content_size")]
            final_scrollable_overflow: ScrollableOverflow::ZERO,
            final_top_margin: CollapsibleMarginSet::ZERO,
            final_bottom_margin: CollapsibleMarginSet::ZERO,
            final_baseline_first: 0.0,
            flags: 0,
            mode: CacheMode::INITIAL,
            measure_len: 0,
        }
    }

    /// Whether this cache currently holds a `PerformLayout` entry computed with
    /// `known_dimensions.height == None` (a speculative layout pass).
    #[inline(always)]
    pub fn had_speculative_final(&self) -> bool {
        const MASK: u16 = FLAG_HAS_FINAL | FLAG_FINAL_KNOWN_HEIGHT_WAS_NONE;
        (self.flags & MASK) == MASK
    }

    /// Try to retrieve a cached result from the cache
    #[inline]
    pub fn get(&self, input: &LayoutInput) -> Option<LayoutOutput> {
        self.get_with_options(input, true, false)
    }

    /// Try to retrieve a cached result from the cache, requiring `scrollable_overflow_rect` to
    /// have been computed on a `PerformLayout` entry only when `needs_overflow` is `true`.
    #[inline]
    pub fn get_with_overflow(&self, input: &LayoutInput, needs_overflow: bool) -> Option<LayoutOutput> {
        self.get_with_options(input, needs_overflow, false)
    }

    /// Try to retrieve a cached result from the cache with explicit overflow and semantic-hit
    /// controls.
    ///
    /// When `allow_semantic_hit` is `true` on a `RunMode::PerformLayout` lookup, a cached
    /// `PerformLayout` entry that was computed with `known_dimensions.height == None` and
    /// `depended_on_indefinite_height == false` also matches a lookup whose
    /// `known_dimensions.height` equals `Some(self.final_size.height)` (bit-for-bit), provided
    /// `axis == Both`, `mode` matches, `needs_overflow` is satisfied, `known_dimensions.width` is
    /// a finite non-negative `Some(w)` matching the cached width key,
    /// `known_dimensions_are_definite.width` matches, and `parent_size.width` matches.
    #[inline]
    pub fn get_with_options(
        &self,
        input: &LayoutInput,
        needs_overflow: bool,
        allow_semantic_hit: bool,
    ) -> Option<LayoutOutput> {
        match input.run_mode {
            RunMode::PerformLayout => {
                if (self.flags & FLAG_HAS_FINAL) == 0 {
                    return None;
                }
                if needs_overflow && (self.flags & FLAG_FINAL_HAS_OVERFLOW) == 0 {
                    return None;
                }
                if self.mode != CacheMode::from(input) {
                    return None;
                }
                let kd_avs = size_mixed_cache_key(input.known_dimensions, input.available_space);
                let parent_size = final_parent_size_key(input);
                let kd_def = final_kd_def_bits(input);
                let parent_mask = if (self.flags & FLAG_FINAL_PARENT_H_FREE) != 0
                    && input.known_dimensions.height.is_some()
                {
                    FINAL_PARENT_W_AND_AXIS_MASK
                } else {
                    u64::MAX
                };
                let exact_match = self.final_kd_available_space == kd_avs
                    && ((self.final_parent_size ^ parent_size) & parent_mask) == 0
                    && (self.flags & FLAG_FINAL_KD_DEF_MASK) == kd_def;

                let is_semantic_hit = !exact_match
                    && allow_semantic_hit
                    && (self.flags & (FLAG_FINAL_DEP_INDEFINITE_HEIGHT | FLAG_FINAL_KNOWN_HEIGHT_WAS_NONE))
                        == FLAG_FINAL_KNOWN_HEIGHT_WAS_NONE
                    && input.axis == RequestedAxis::Both
                    && (self.final_parent_size & BOTH_SIGN_BITS_MASK) == (SIGN_BIT_1 | SIGN_BIT_2)
                    && input.known_dimensions.height.is_some_and(|h| h.to_bits() == self.final_size.height.to_bits())
                    && input.known_dimensions.width.is_some_and(|w| w.is_finite() && w.is_sign_positive())
                    && ((self.final_kd_available_space >> 32) as u32) == ((kd_avs >> 32) as u32)
                    && (self.flags & FLAG_FINAL_KD_DEF_W) == (kd_def & FLAG_FINAL_KD_DEF_W)
                    && (((self.final_parent_size >> 32) as u32) & 0x7FFF_FFFF)
                        == (((parent_size >> 32) as u32) & 0x7FFF_FFFF);

                if !exact_match && !is_semantic_hit {
                    return None;
                }

                let first_baseline = if (self.flags & FLAG_FINAL_HAS_BASELINE_FIRST) != 0 {
                    Some(self.final_baseline_first)
                } else {
                    None
                };
                let (oof_candidates, last_baseline) = match self.final_extras.as_deref() {
                    Some(extras) => (extras.oof_candidates.clone(), extras.baseline_last),
                    None => (OofCandidates::NONE, None),
                };

                Some(LayoutOutput {
                    size: self.final_size,
                    #[cfg(feature = "content_size")]
                    scrollable_overflow_rect: self.final_scrollable_overflow,
                    baselines: Baselines { first: first_baseline, last: last_baseline },
                    top_margin: self.final_top_margin,
                    bottom_margin: self.final_bottom_margin,
                    margins_can_collapse_through: (self.flags & FLAG_FINAL_COLLAPSE_THROUGH) != 0,
                    depended_on_indefinite_height: if is_semantic_hit {
                        false
                    } else {
                        (self.flags & FLAG_FINAL_DEP_INDEFINITE_HEIGHT) != 0
                    },
                    oof_candidates,
                    oof_positioning_area: None,
                })
            }
            RunMode::ComputeSize => self.get_size(input).map(LayoutOutput::from_outer_size),
            RunMode::PerformHiddenLayout => None,
        }
    }

    /// Fast `RunMode::ComputeSize` lookup returning only `Size<f32>` (avoids constructing an
    /// 88-byte `LayoutOutput`). Returns `None` for other run modes.
    #[inline]
    pub fn get_size(&self, input: &LayoutInput) -> Option<Size<f32>> {
        if input.run_mode != RunMode::ComputeSize {
            return None;
        }
        let len = self.measure_len as usize;
        if len == 0 || self.mode != CacheMode::from(input) {
            return None;
        }
        let kd_avs = size_mixed_cache_key(input.known_dimensions, input.available_space);
        let parent_width = MeasureEntry::parent_width_from_input(input);
        let query_flags = MeasureEntry::flags_from_input(input);

        let inline_len = len.min(INLINE_MEASURES);
        for index in 0..inline_len {
            let entry = &self.inline_measures[index];
            if entry.matches_get(kd_avs, parent_width, query_flags) {
                if len == CACHE_SIZE {
                    if let Some(ov) = self.overflow_measures.as_deref() {
                        ov.recently_used.set(ov.recently_used.get() | (1u16 << index));
                    }
                }
                return Some(entry.size);
            }
        }
        if len > INLINE_MEASURES {
            let ov = self.overflow_measures.as_deref().expect("overflow_measures present when measure_len > 2");
            let ov_len = len - INLINE_MEASURES;
            for ov_index in 0..ov_len {
                let entry = &ov.entries[ov_index];
                if entry.matches_get(kd_avs, parent_width, query_flags) {
                    if len == CACHE_SIZE {
                        ov.recently_used.set(ov.recently_used.get() | (1u16 << (ov_index + INLINE_MEASURES)));
                    }
                    return Some(entry.size);
                }
            }
        }
        None
    }

    /// Store a computed size or layout in the cache
    pub fn store(&mut self, input: &LayoutInput, layout_output: LayoutOutput) {
        self.store_with_options_ref(input, &layout_output, true, false, false);
    }

    /// Store a computed size or layout in the cache by reference (avoids cloning `LayoutOutput` on miss).
    pub fn store_ref(&mut self, input: &LayoutInput, layout_output: &LayoutOutput) {
        self.store_with_options_ref(input, layout_output, true, false, false);
    }

    /// Store a computed size or layout in the cache, recording whether `scrollable_overflow_rect`
    /// was computed for a `PerformLayout` entry.
    pub fn store_with_overflow(&mut self, input: &LayoutInput, layout_output: LayoutOutput, has_overflow: bool) {
        self.store_with_options_ref(input, &layout_output, has_overflow, false, false);
    }

    /// Store a computed size or layout in the cache, optionally also recording a speculative
    /// `PerformLayout` (`known_dimensions.height == None`) into `measure_entries` (`axis = Both`)
    /// so subsequent `ComputeSize` queries hit in O(1) even if speculation fails, and optionally
    /// marking a known-size `PerformLayout` entry as independent of `parent_size.height`.
    pub fn store_with_options(
        &mut self,
        input: &LayoutInput,
        layout_output: LayoutOutput,
        has_overflow: bool,
        populate_measure_on_speculative: bool,
        parent_height_free: bool,
    ) {
        self.store_with_options_ref(
            input,
            &layout_output,
            has_overflow,
            populate_measure_on_speculative,
            parent_height_free,
        );
    }

    /// By-reference counterpart to [`Cache::store_with_options`] that avoids cloning `LayoutOutput`
    /// on cache misses (cloning `oof_candidates` only in the rare case that it is non-empty).
    pub fn store_with_options_ref(
        &mut self,
        input: &LayoutInput,
        layout_output: &LayoutOutput,
        has_overflow: bool,
        populate_measure_on_speculative: bool,
        parent_height_free: bool,
    ) {
        if input.run_mode == RunMode::PerformHiddenLayout {
            return;
        }
        let mode = CacheMode::from(input);
        if self.mode != mode {
            #[cfg(all(debug_assertions, feature = "std"))]
            if !self.is_empty() {
                MODE_CHANGE_EVICTIONS.with(|count| count.set(count.get() + 1));
            }
            self.clear();
            self.mode = mode;
        }
        match input.run_mode {
            RunMode::PerformLayout => {
                let kd_avs = size_mixed_cache_key(input.known_dimensions, input.available_space);
                self.final_kd_available_space = kd_avs;
                self.final_parent_size = final_parent_size_key(input);
                self.final_size = layout_output.size;
                #[cfg(feature = "content_size")]
                {
                    self.final_scrollable_overflow = layout_output.scrollable_overflow_rect;
                }

                let mut flags = FLAG_HAS_FINAL | final_kd_def_bits(input);
                if layout_output.margins_can_collapse_through {
                    flags |= FLAG_FINAL_COLLAPSE_THROUGH;
                }
                if has_overflow {
                    flags |= FLAG_FINAL_HAS_OVERFLOW;
                }
                if layout_output.depended_on_indefinite_height || !layout_output.oof_candidates.is_empty() {
                    flags |= FLAG_FINAL_DEP_INDEFINITE_HEIGHT;
                }
                if input.known_dimensions.height.is_none() && input.known_dimensions.width.is_some() {
                    flags |= FLAG_FINAL_KNOWN_HEIGHT_WAS_NONE;
                }
                if parent_height_free
                    && input.known_dimensions.width.is_some_and(|w| w.is_finite() && w.is_sign_positive())
                    && input.known_dimensions.height.is_some_and(|h| h.is_finite() && h.is_sign_positive())
                    && layout_output.oof_candidates.is_empty()
                {
                    flags |= FLAG_FINAL_PARENT_H_FREE;
                }
                if let Some(first) = layout_output.baselines.first {
                    flags |= FLAG_FINAL_HAS_BASELINE_FIRST;
                    self.final_baseline_first = first;
                } else {
                    self.final_baseline_first = 0.0;
                }
                self.final_top_margin = layout_output.top_margin;
                self.final_bottom_margin = layout_output.bottom_margin;
                self.flags = flags;

                let can_populate_measure = populate_measure_on_speculative
                    && input.known_dimensions.height.is_none()
                    && input.axis == RequestedAxis::Both
                    && !layout_output.margins_can_collapse_through
                    && layout_output.top_margin == CollapsibleMarginSet::ZERO
                    && layout_output.bottom_margin == CollapsibleMarginSet::ZERO;
                let measure_size = layout_output.size;

                let needs_extras = !layout_output.oof_candidates.is_empty() || layout_output.baselines.last.is_some();

                if let Some(extras) = self.final_extras.as_deref_mut() {
                    // Always overwrite every field so stale OOF/baselines from before `clear()` are
                    // never surfaced on a later hit.
                    if layout_output.oof_candidates.is_empty() {
                        extras.oof_candidates.clear();
                    } else {
                        extras.oof_candidates = layout_output.oof_candidates.clone();
                    }
                    extras.baseline_last = layout_output.baselines.last;
                } else if needs_extras {
                    self.final_extras = Some(Box::new(FinalExtras {
                        oof_candidates: layout_output.oof_candidates.clone(),
                        baseline_last: layout_output.baselines.last,
                    }));
                }

                if can_populate_measure {
                    let parent_width = MeasureEntry::parent_width_from_input(input);
                    let entry_flags =
                        (MeasureEntry::flags_from_input(input) & MEASURE_KD_DEF_MASK) | MEASURE_AXIS_BOTH;
                    self.store_measure_entry(kd_avs, parent_width, entry_flags, measure_size, true);
                }
            }
            RunMode::ComputeSize => {
                // Measure entries only store the size, and cache hits are reconstructed with
                // `LayoutOutput::from_outer_size`, which resets the margin-collapse metadata
                // (`top_margin`, `bottom_margin`, `margins_can_collapse_through`). Results that
                // carry such metadata cannot be reconstructed from their size, so don't cache them.
                if layout_output.margins_can_collapse_through
                    || layout_output.top_margin != CollapsibleMarginSet::ZERO
                    || layout_output.bottom_margin != CollapsibleMarginSet::ZERO
                {
                    return;
                }

                let kd_avs = size_mixed_cache_key(input.known_dimensions, input.available_space);
                let parent_width = MeasureEntry::parent_width_from_input(input);
                let entry_flags = MeasureEntry::flags_from_input(input);
                self.store_measure_entry(kd_avs, parent_width, entry_flags, layout_output.size, false);
            }
            RunMode::PerformHiddenLayout => {}
        }
    }

    /// Insert or update a single measurement entry. When `allow_upgrade` is `true` (dual-storing
    /// from speculative `PerformLayout`), an existing entry with the same key and definiteness
    /// flags is upgraded in place (e.g. `Vertical` -> `Both`).
    fn store_measure_entry(
        &mut self,
        kd_avs: u64,
        parent_width: u32,
        entry_flags: u8,
        size: Size<f32>,
        allow_upgrade: bool,
    ) {
        let new_entry = MeasureEntry { kd_available_space: kd_avs, size, parent_width, flags: entry_flags };

        let len = self.measure_len as usize;
        debug_assert!(len <= CACHE_SIZE);

        // In-place update when an identical measurement key (or upgradable narrower axis) is stored.
        let inline_len = len.min(INLINE_MEASURES);
        for index in 0..inline_len {
            let entry = &mut self.inline_measures[index];
            if entry.matches_exact(kd_avs, parent_width, entry_flags) {
                entry.size = size;
                if let Some(ov) = self.overflow_measures.as_deref_mut() {
                    *ov.recently_used.get_mut() |= 1u16 << index;
                }
                return;
            }
            if allow_upgrade
                && entry.kd_available_space == kd_avs
                && entry.parent_width == parent_width
                && (entry.flags & MEASURE_KD_DEF_MASK) == (entry_flags & MEASURE_KD_DEF_MASK)
            {
                entry.flags |= entry_flags & MEASURE_AXIS_MASK;
                entry.size = size;
                if let Some(ov) = self.overflow_measures.as_deref_mut() {
                    *ov.recently_used.get_mut() |= 1u16 << index;
                }
                return;
            }
            debug_assert!(
                !entry.matches_get(kd_avs, parent_width, entry_flags),
                "store called for ComputeSize input already satisfied by an existing inline entry"
            );
        }
        if len > INLINE_MEASURES {
            let ov = self.overflow_measures.as_deref_mut().expect("overflow_measures present when measure_len > 2");
            let ov_len = len - INLINE_MEASURES;
            for ov_index in 0..ov_len {
                let entry = &mut ov.entries[ov_index];
                if entry.matches_exact(kd_avs, parent_width, entry_flags) {
                    entry.size = size;
                    *ov.recently_used.get_mut() |= 1u16 << (ov_index + INLINE_MEASURES);
                    return;
                }
                if allow_upgrade
                    && entry.kd_available_space == kd_avs
                    && entry.parent_width == parent_width
                    && (entry.flags & MEASURE_KD_DEF_MASK) == (entry_flags & MEASURE_KD_DEF_MASK)
                {
                    entry.flags |= entry_flags & MEASURE_AXIS_MASK;
                    entry.size = size;
                    *ov.recently_used.get_mut() |= 1u16 << (ov_index + INLINE_MEASURES);
                    return;
                }
                debug_assert!(
                    !entry.matches_get(kd_avs, parent_width, entry_flags),
                    "store called for ComputeSize input already satisfied by an existing overflow entry"
                );
            }
        }

        // Append while free slots remain (`0..CACHE_SIZE`).
        if len < CACHE_SIZE {
            if len < INLINE_MEASURES {
                self.inline_measures[len] = new_entry;
                self.measure_len = (len + 1) as u8;
            } else if len == INLINE_MEASURES {
                let initial_mask = (1u16 << (len + 1)) - 1;
                let ov = self.overflow_measures.get_or_insert_with(|| Box::new(OverflowMeasures::new(initial_mask)));
                ov.entries[0] = new_entry;
                *ov.recently_used.get_mut() = initial_mask;
                self.measure_len = (len + 1) as u8;
            } else {
                let ov = self.overflow_measures.as_deref_mut().expect("overflow_measures present when measure_len > 2");
                ov.entries[len - INLINE_MEASURES] = new_entry;
                *ov.recently_used.get_mut() |= 1u16 << len;
                self.measure_len = (len + 1) as u8;
            }
            if self.measure_len as usize == CACHE_SIZE {
                let ov = self.overflow_measures.as_deref_mut().expect("overflow_measures present when cache is full");
                ov.next_measure_entry = 0;
            }
            return;
        }

        // Full cache: clock (second-chance) eviction across all `CACHE_SIZE` slots.
        let ov = self.overflow_measures.as_deref_mut().expect("overflow_measures present when cache is full");
        let recently_used = ov.recently_used.get_mut();
        while *recently_used & (1u16 << ov.next_measure_entry) != 0 {
            *recently_used &= !(1u16 << ov.next_measure_entry);
            ov.next_measure_entry += 1;
            if ov.next_measure_entry == CACHE_SIZE as u8 {
                ov.next_measure_entry = 0;
            }
        }
        let entry_index = ov.next_measure_entry as usize;
        if entry_index < INLINE_MEASURES {
            self.inline_measures[entry_index] = new_entry;
        } else {
            ov.entries[entry_index - INLINE_MEASURES] = new_entry;
        }
        *recently_used |= 1u16 << entry_index;
        ov.next_measure_entry += 1;
        if ov.next_measure_entry == CACHE_SIZE as u8 {
            ov.next_measure_entry = 0;
        }
    }

    /// Clear all cache entries in O(1) and report the clear operation outcome ([`ClearState`])
    #[inline]
    pub fn clear(&mut self) -> ClearState {
        if self.is_empty() {
            return ClearState::AlreadyEmpty;
        }
        self.flags = 0;
        self.measure_len = 0;
        if let Some(ov) = self.overflow_measures.as_deref_mut() {
            *ov.recently_used.get_mut() = 0;
            ov.next_measure_entry = 0;
        }
        if let Some(extras) = self.final_extras.as_deref_mut() {
            extras.oof_candidates.clear();
        }
        debug_assert!(self.is_empty());
        ClearState::Cleared
    }

    /// Returns true if all cache entries are empty, else false
    #[inline]
    pub fn is_empty(&self) -> bool {
        (self.flags & FLAG_HAS_FINAL) == 0 && self.measure_len == 0
    }
}

/// Clear operation outcome. See [`Cache::clear`]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClearState {
    /// Cleared some values
    Cleared,
    /// Everything was already cleared
    AlreadyEmpty,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::{Line, Point, Rect};
    use crate::style::Position;
    use crate::tree::{AxisStaticEdge, AxisStaticPosition, NodeId, OofCandidate, OofPositioningArea, SizingMode};

    fn input(width: f32) -> LayoutInput {
        LayoutInput {
            run_mode: RunMode::ComputeSize,
            sizing_mode: SizingMode::InherentSize,
            axis: RequestedAxis::Both,
            known_dimensions: Size { width: Some(width), height: None },
            known_dimensions_are_definite: Size { width: true, height: true },
            parent_size: Size::NONE,
            available_space: Size { width: AvailableSpace::MaxContent, height: AvailableSpace::MaxContent },
            vertical_margins_are_collapsible: Line::FALSE,
        }
    }

    fn output(width: f32) -> LayoutOutput {
        LayoutOutput::from_outer_size(Size { width, height: width })
    }

    #[test]
    fn cache_size_and_send() {
        fn assert_send<T: Send>() {}
        assert_send::<Cache>();
        assert_eq!(core::mem::size_of::<MeasureEntry>(), 24);
        #[cfg(feature = "content_size")]
        assert!(core::mem::size_of::<Cache>() <= 128, "Cache size was {}", core::mem::size_of::<Cache>());
        #[cfg(not(feature = "content_size"))]
        assert!(core::mem::size_of::<Cache>() <= 112, "Cache size was {}", core::mem::size_of::<Cache>());
    }

    #[test]
    fn recently_used_measure_entries_get_a_second_chance() {
        let mut cache = Cache::new();
        for width in 0..CACHE_SIZE {
            cache.store(&input(width as f32), output(width as f32));
        }
        cache.store(&input(CACHE_SIZE as f32), output(CACHE_SIZE as f32));

        assert_eq!(cache.get(&input(1.0)), Some(output(1.0)));
        cache.store(&input((CACHE_SIZE + 1) as f32), output((CACHE_SIZE + 1) as f32));

        assert_eq!(cache.get(&input(1.0)), Some(output(1.0)));
        assert_eq!(cache.get(&input(2.0)), None);
    }

    #[test]
    fn storing_an_existing_measurement_updates_it_in_place() {
        let mut cache = Cache::new();
        cache.store(&input(1.0), output(1.0));
        cache.store(&input(2.0), output(2.0));
        cache.store(&input(1.0), output(3.0));

        assert_eq!(cache.measure_len, 2);
        assert!(cache.overflow_measures.is_none());
        assert_eq!(cache.get(&input(1.0)), Some(output(3.0)));
    }

    #[test]
    fn measurements_with_margin_collapse_metadata_are_not_cached() {
        let mut cache = Cache::new();

        let mut collapse_through = output(1.0);
        collapse_through.margins_can_collapse_through = true;
        cache.store(&input(1.0), collapse_through);
        assert_eq!(cache.get(&input(1.0)), None);

        let mut carried_margin = output(2.0);
        carried_margin.top_margin = CollapsibleMarginSet::from_margin(10.0);
        cache.store(&input(2.0), carried_margin);
        assert_eq!(cache.get(&input(2.0)), None);
    }

    #[test]
    fn retrieving_a_measurement_only_marks_its_slot_as_used() {
        let mut cache = Cache::new();
        for width in 0..CACHE_SIZE {
            cache.store(&input(width as f32), output(width as f32));
        }
        cache.overflow_measures.as_mut().unwrap().recently_used.set(0);
        let inline_before = cache.inline_measures;
        let overflow_before = cache.overflow_measures.as_ref().unwrap().entries;

        assert_eq!(cache.get(&input(1.0)), Some(output(1.0)));
        assert_eq!(cache.inline_measures, inline_before);
        assert_eq!(cache.overflow_measures.as_ref().unwrap().entries, overflow_before);
        assert_eq!(cache.overflow_measures.as_ref().unwrap().recently_used.get(), 1 << 1);

        assert_eq!(cache.get(&input(5.0)), Some(output(5.0)));
        assert_eq!(cache.overflow_measures.as_ref().unwrap().recently_used.get(), (1 << 1) | (1 << 5));
    }

    fn perform_layout_input(width: f32, height: f32) -> LayoutInput {
        LayoutInput {
            run_mode: RunMode::PerformLayout,
            known_dimensions: Size { width: Some(width), height: Some(height) },
            parent_size: Size { width: Some(width), height: Some(height) },
            ..input(width)
        }
    }

    /// Inputs that differ from `input`/`perform_layout_input` only in their mode
    fn other_modes(input: LayoutInput) -> [LayoutInput; 4] {
        [
            LayoutInput { sizing_mode: SizingMode::ContentSize, ..input },
            LayoutInput { vertical_margins_are_collapsible: Line::TRUE, ..input },
            LayoutInput { vertical_margins_are_collapsible: Line { start: true, end: false }, ..input },
            LayoutInput { vertical_margins_are_collapsible: Line { start: false, end: true }, ..input },
        ]
    }

    #[test]
    fn cache_mode_distinguishes_every_combination_of_inputs() {
        let mut modes = [CacheMode::INITIAL; 8];
        for (index, mode) in modes.iter_mut().enumerate() {
            *mode = CacheMode::from(&LayoutInput {
                sizing_mode: if index & 1 == 0 { SizingMode::ContentSize } else { SizingMode::InherentSize },
                vertical_margins_are_collapsible: Line { start: index & 2 != 0, end: index & 4 != 0 },
                ..input(1.0)
            });
        }
        for (index, mode) in modes.iter().enumerate() {
            assert!(!modes[..index].contains(mode));
        }
    }

    #[test]
    fn retrieving_with_a_different_mode_misses_and_keeps_the_entries() {
        let mut cache = Cache::new();
        cache.store(&perform_layout_input(100.0, 50.0), output(1.0));
        cache.store(&input(1.0), output(2.0));

        for other in other_modes(perform_layout_input(100.0, 50.0)) {
            assert_eq!(cache.get(&other), None);
        }
        for other in other_modes(input(1.0)) {
            assert_eq!(cache.get(&other), None);
        }

        assert_eq!(cache.get(&perform_layout_input(100.0, 50.0)), Some(output(1.0)));
        assert_eq!(cache.get(&input(1.0)), Some(output(2.0)));
    }

    #[test]
    fn storing_with_a_different_mode_drops_the_existing_entries() {
        for other in other_modes(input(3.0)) {
            let mut cache = Cache::new();
            cache.store(&perform_layout_input(100.0, 50.0), output(1.0));
            cache.store(&input(1.0), output(2.0));

            cache.store(&other, output(3.0));
            assert_eq!(cache.get(&other), Some(output(3.0)));
            assert_eq!(cache.flags & FLAG_HAS_FINAL, 0);
            assert_eq!(cache.measure_len, 1);

            // The old entries are gone, even for inputs that have the mode that the cache had before
            cache.store(&input(4.0), output(4.0));
            assert_eq!(cache.get(&perform_layout_input(100.0, 50.0)), None);
            assert_eq!(cache.get(&input(1.0)), None);
            assert_eq!(cache.get(&other), None);
            assert_eq!(cache.get(&input(4.0)), Some(output(4.0)));
        }

        for other in other_modes(perform_layout_input(100.0, 50.0)) {
            let mut cache = Cache::new();
            cache.store(&perform_layout_input(100.0, 50.0), output(1.0));
            cache.store(&input(1.0), output(2.0));

            cache.store(&other, output(3.0));
            assert_eq!(cache.get(&other), Some(output(3.0)));
            assert_eq!(cache.measure_len, 0);
            assert_eq!(cache.get(&perform_layout_input(100.0, 50.0)), None);
        }
    }

    #[test]
    fn hidden_layouts_do_not_affect_the_cache() {
        let mut cache = Cache::new();
        cache.store(&input(1.0), output(1.0));
        cache.store(&LayoutInput::HIDDEN, output(2.0));
        assert_eq!(cache.get(&input(1.0)), Some(output(1.0)));
    }

    #[test]
    #[cfg(all(debug_assertions, feature = "std"))]
    fn mode_change_evictions_are_counted_for_non_empty_caches_only() {
        let content_size = LayoutInput { sizing_mode: SizingMode::ContentSize, ..input(1.0) };
        let evictions = cache_mode_change_evictions();

        let mut cache = Cache::new();
        cache.store(&content_size, output(1.0));
        cache.store(&LayoutInput { sizing_mode: SizingMode::ContentSize, ..input(2.0) }, output(2.0));
        assert_eq!(cache_mode_change_evictions(), evictions);

        cache.store(&input(1.0), output(1.0));
        assert_eq!(cache_mode_change_evictions(), evictions + 1);

        cache.clear();
        cache.store(&content_size, output(1.0));
        assert_eq!(cache_mode_change_evictions(), evictions + 1);
    }

    #[test]
    fn inline_to_overflow_and_eviction_across_boundary() {
        let mut cache = Cache::new();
        assert!(cache.overflow_measures.is_none());

        cache.store(&input(0.0), output(0.0));
        assert_eq!(cache.measure_len, 1);
        assert!(cache.overflow_measures.is_none());

        cache.store(&input(1.0), output(1.0));
        assert_eq!(cache.measure_len, 2);
        assert!(cache.overflow_measures.is_none());

        cache.store(&input(2.0), output(2.0));
        assert_eq!(cache.measure_len, 3);
        assert!(cache.overflow_measures.is_some());
        assert_eq!(cache.overflow_measures.as_ref().unwrap().recently_used.get(), 0b111);

        for width in 3..CACHE_SIZE {
            cache.store(&input(width as f32), output(width as f32));
        }
        assert_eq!(cache.measure_len, CACHE_SIZE as u8);
        assert_eq!(cache.overflow_measures.as_ref().unwrap().recently_used.get(), (1 << CACHE_SIZE) - 1);

        // Evicts slot 0 (inline) after sweeping all 9 bits
        cache.store(&input(9.0), output(9.0));
        assert_eq!(cache.get(&input(0.0)), None);
        assert_eq!(cache.get(&input(9.0)), Some(output(9.0)));

        // Touch slot 1 (inline) and slot 2 (first overflow), then insert 10 -> skips 1 and 2, evicts 3
        assert_eq!(cache.get(&input(1.0)), Some(output(1.0)));
        assert_eq!(cache.get(&input(2.0)), Some(output(2.0)));
        cache.store(&input(10.0), output(10.0));
        assert_eq!(cache.get(&input(1.0)), Some(output(1.0)));
        assert_eq!(cache.get(&input(2.0)), Some(output(2.0)));
        assert_eq!(cache.get(&input(3.0)), None);
        assert_eq!(cache.get(&input(10.0)), Some(output(10.0)));
    }

    #[test]
    fn clear_state_and_partial_eq_after_clear() {
        let mut cache = Cache::new();
        assert_eq!(cache.clear(), ClearState::AlreadyEmpty);

        // Only final entry
        cache.store(&perform_layout_input(10.0, 20.0), output(10.0));
        assert!(!cache.is_empty());
        assert_eq!(cache.clear(), ClearState::Cleared);
        assert!(cache.is_empty());
        assert_eq!(cache.clear(), ClearState::AlreadyEmpty);

        // Only measure entries (including overflow)
        for w in 0..5 {
            cache.store(&input(w as f32), output(w as f32));
        }
        assert!(cache.overflow_measures.is_some());
        assert_eq!(cache.clear(), ClearState::Cleared);
        assert_eq!(cache.clear(), ClearState::AlreadyEmpty);

        // Cleared cache with retained overflow_measures compares equal to fresh empty cache
        assert_eq!(cache, Cache::new());
    }

    #[test]
    fn final_output_round_trip_and_extras_overwrite_after_clear() {
        let mut cache = Cache::new();
        let key = perform_layout_input(120.0, 80.0);

        let mut candidates = OofCandidates::new();
        candidates.push(OofCandidate {
            node: NodeId::from(42u64),
            order: 3,
            position: Position::Absolute,
            static_position: Point {
                x: AxisStaticPosition::from_edge(5.0, AxisStaticEdge::Start),
                y: AxisStaticPosition::from_edge(7.0, AxisStaticEdge::End),
            },
        });
        let rich = LayoutOutput {
            size: Size { width: 120.0, height: 80.0 },
            #[cfg(feature = "content_size")]
            scrollable_overflow_rect: ScrollableOverflow::new(
                Rect { left: -0.0, right: 150.0, top: -10.0, bottom: 90.0 },
                Point { x: true, y: true },
            ),
            baselines: Baselines { first: Some(0.0), last: Some(72.5) },
            top_margin: CollapsibleMarginSet::from_margin(12.0),
            bottom_margin: CollapsibleMarginSet::from_margin(-4.0),
            margins_can_collapse_through: true,
            depended_on_indefinite_height: false,
            oof_candidates: candidates,
            oof_positioning_area: Some(OofPositioningArea {
                size: Size { width: 100.0, height: 60.0 },
                offset: Point { x: 10.0, y: 10.0 },
            }),
        };

        cache.store(&key, rich.clone());
        let got = cache.get(&key).expect("final entry hit");
        assert_eq!(got.size, rich.size);
        #[cfg(feature = "content_size")]
        assert_eq!(got.scrollable_overflow_rect, rich.scrollable_overflow_rect);
        assert_eq!(got.baselines, rich.baselines);
        assert_eq!(got.top_margin, rich.top_margin);
        assert_eq!(got.bottom_margin, rich.bottom_margin);
        assert_eq!(got.margins_can_collapse_through, rich.margins_can_collapse_through);
        assert_eq!(got.oof_candidates, rich.oof_candidates);
        assert_eq!(got.oof_positioning_area, None);

        // Clear and store a plain output without extras: must NOT return stale margins or baselines!
        assert_eq!(cache.clear(), ClearState::Cleared);
        let plain = LayoutOutput::from_outer_size(Size { width: 50.0, height: 25.0 });
        cache.store(&key, plain.clone());
        let got_plain = cache.get(&key).expect("plain hit after clear");
        assert_eq!(got_plain, plain);

        // Some(NaN) first baseline must be preserved distinct from None
        let mut nan_out = LayoutOutput::from_outer_size(Size { width: 10.0, height: 10.0 });
        nan_out.baselines = Baselines { first: Some(f32::NAN), last: None };
        cache.store(&key, nan_out);
        let got_nan = cache.get(&key).expect("nan baseline hit");
        assert!(got_nan.baselines.first.is_some_and(|v| v.is_nan()));
        assert_eq!(got_nan.baselines.last, None);
    }

    #[test]
    fn overflow_flag_matrix_on_final_and_compute_size() {
        let mut cache = Cache::new();
        let final_in = perform_layout_input(100.0, 40.0);
        let size_in = input(100.0);

        cache.store_with_overflow(&final_in, output(100.0), false);
        cache.store_with_overflow(&size_in, output(100.0), false);

        assert_eq!(cache.get_with_overflow(&final_in, false), Some(output(100.0)));
        assert_eq!(cache.get_with_overflow(&final_in, true), None);
        // ComputeSize is independent of needs_overflow
        assert_eq!(cache.get_with_overflow(&size_in, false), Some(output(100.0)));
        assert_eq!(cache.get_with_overflow(&size_in, true), Some(output(100.0)));

        // Storing with overflow = true satisfies both needs_overflow = true and false
        cache.store_with_overflow(&final_in, output(100.0), true);
        assert_eq!(cache.get_with_overflow(&final_in, true), Some(output(100.0)));
        assert_eq!(cache.get_with_overflow(&final_in, false), Some(output(100.0)));
    }

    #[test]
    fn signed_zero_parent_width_matches() {
        let mut cache = Cache::new();
        let pos_zero = LayoutInput { parent_size: Size { width: Some(0.0), height: None }, ..input(10.0) };
        let neg_zero = LayoutInput { parent_size: Size { width: Some(-0.0), height: Some(50.0) }, ..input(10.0) };
        cache.store(&pos_zero, output(10.0));
        assert_eq!(cache.get(&neg_zero), Some(output(10.0)));
    }

    /// Reference implementation of the pre-compaction Cache for differential testing.
    mod reference {
        use super::*;

        #[derive(Clone, Copy, PartialEq, Eq)]
        struct RefKey {
            kd_available_space: u64,
            parent_size: u64,
            known_dimensions_are_definite: Size<bool>,
        }

        impl RefKey {
            fn x_axis_parent_size(&self) -> u64 {
                self.parent_size & (((u32::MAX as u64) << 32) & NON_SIGN_BITS_MASK)
            }
            fn requested_axis_bits(&self) -> u64 {
                self.parent_size & BOTH_SIGN_BITS_MASK
            }
            fn size_is_valid_for(&self, other: &RefKey) -> bool {
                let entry_axis = self.requested_axis_bits();
                entry_axis == BOTH_SIGN_BITS_MASK || entry_axis == other.requested_axis_bits()
            }
        }

        impl From<&LayoutInput> for RefKey {
            fn from(input: &LayoutInput) -> Self {
                Self {
                    kd_available_space: size_mixed_cache_key(input.known_dimensions, input.available_space),
                    parent_size: final_parent_size_key(input),
                    known_dimensions_are_definite: input
                        .known_dimensions_are_definite
                        .zip_map(input.known_dimensions, |is_definite, kd| is_definite || kd.is_none()),
                }
            }
        }

        #[derive(Clone)]
        struct RefEntry<T> {
            key: RefKey,
            content: T,
        }

        pub struct RefCache {
            final_layout_entry: Option<RefEntry<LayoutOutput>>,
            measure_entries: [Option<RefEntry<Size<f32>>>; CACHE_SIZE],
            recently_used: Cell<u16>,
            next_measure_entry: u8,
            is_empty: bool,
            mode: CacheMode,
        }

        impl RefCache {
            pub fn new() -> Self {
                const NONE: Option<RefEntry<Size<f32>>> = None;
                Self {
                    final_layout_entry: None,
                    measure_entries: [NONE; CACHE_SIZE],
                    recently_used: Cell::new(0),
                    next_measure_entry: 0,
                    is_empty: true,
                    mode: CacheMode::INITIAL,
                }
            }

            pub fn get(&self, input: &LayoutInput) -> Option<LayoutOutput> {
                if self.mode != CacheMode::from(input) {
                    return None;
                }
                let key = RefKey::from(input);
                match input.run_mode {
                    RunMode::PerformLayout => self.final_layout_entry.as_ref().filter(|e| e.key == key).map(|e| {
                        let mut out = e.content.clone();
                        out.oof_positioning_area = None;
                        out
                    }),
                    RunMode::ComputeSize => {
                        for (index, entry) in self.measure_entries.iter().enumerate() {
                            let Some(entry) = entry else { continue };
                            if entry.key.kd_available_space == key.kd_available_space
                                && entry.key.known_dimensions_are_definite == key.known_dimensions_are_definite
                                && entry.key.x_axis_parent_size() == key.x_axis_parent_size()
                                && entry.key.size_is_valid_for(&key)
                            {
                                self.recently_used.set(self.recently_used.get() | (1 << index));
                                return Some(LayoutOutput::from_outer_size(entry.content));
                            }
                        }
                        None
                    }
                    RunMode::PerformHiddenLayout => None,
                }
            }

            pub fn store(&mut self, input: &LayoutInput, layout_output: LayoutOutput) {
                if input.run_mode == RunMode::PerformHiddenLayout {
                    return;
                }
                let mode = CacheMode::from(input);
                if self.mode != mode {
                    self.clear();
                    self.mode = mode;
                }
                let key = RefKey::from(input);
                match input.run_mode {
                    RunMode::PerformLayout => {
                        self.is_empty = false;
                        self.final_layout_entry = Some(RefEntry { key, content: layout_output });
                    }
                    RunMode::ComputeSize => {
                        if layout_output.margins_can_collapse_through
                            || layout_output.top_margin != CollapsibleMarginSet::ZERO
                            || layout_output.bottom_margin != CollapsibleMarginSet::ZERO
                        {
                            return;
                        }
                        self.is_empty = false;
                        if let Some(index) =
                            self.measure_entries.iter().position(|e| e.as_ref().is_some_and(|e| e.key == key))
                        {
                            self.measure_entries[index].as_mut().unwrap().content = layout_output.size;
                            *self.recently_used.get_mut() |= 1 << index;
                            return;
                        }
                        while *self.recently_used.get_mut() & (1 << self.next_measure_entry) != 0 {
                            *self.recently_used.get_mut() &= !(1 << self.next_measure_entry);
                            self.next_measure_entry += 1;
                            if self.next_measure_entry == CACHE_SIZE as u8 {
                                self.next_measure_entry = 0;
                            }
                        }
                        let idx = self.next_measure_entry as usize;
                        self.measure_entries[idx] = Some(RefEntry { key, content: layout_output.size });
                        *self.recently_used.get_mut() |= 1 << idx;
                        self.next_measure_entry += 1;
                        if self.next_measure_entry == CACHE_SIZE as u8 {
                            self.next_measure_entry = 0;
                        }
                    }
                    RunMode::PerformHiddenLayout => {}
                }
            }

            pub fn clear(&mut self) -> ClearState {
                if self.is_empty {
                    return ClearState::AlreadyEmpty;
                }
                self.is_empty = true;
                self.final_layout_entry = None;
                const NONE: Option<RefEntry<Size<f32>>> = None;
                self.measure_entries = [NONE; CACHE_SIZE];
                *self.recently_used.get_mut() = 0;
                self.next_measure_entry = 0;
                ClearState::Cleared
            }

            pub fn is_empty(&self) -> bool {
                self.final_layout_entry.is_none() && !self.measure_entries.iter().any(|e| e.is_some())
            }
        }
    }

    #[test]
    fn differential_against_reference_cache() {
        struct Rng(u64);
        impl Rng {
            fn next(&mut self) -> u64 {
                self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                self.0
            }
            fn pick(&mut self, n: usize) -> usize {
                ((self.next() >> 32) as usize) % n
            }
        }

        fn opt_eq_bits(a: Option<f32>, b: Option<f32>) -> bool {
            match (a, b) {
                (None, None) => true,
                (Some(x), Some(y)) => x.to_bits() == y.to_bits(),
                _ => false,
            }
        }

        fn assert_output_eq(a: Option<LayoutOutput>, b: Option<LayoutOutput>) {
            match (a, b) {
                (None, None) => {}
                (Some(x), Some(y)) => {
                    assert_eq!(x.size, y.size);
                    #[cfg(feature = "content_size")]
                    assert_eq!(x.scrollable_overflow_rect, y.scrollable_overflow_rect);
                    assert!(opt_eq_bits(x.baselines.first, y.baselines.first));
                    assert!(opt_eq_bits(x.baselines.last, y.baselines.last));
                    assert_eq!(x.top_margin, y.top_margin);
                    assert_eq!(x.bottom_margin, y.bottom_margin);
                    assert_eq!(x.margins_can_collapse_through, y.margins_can_collapse_through);
                    assert_eq!(x.oof_candidates, y.oof_candidates);
                    assert_eq!(x.oof_positioning_area, y.oof_positioning_area);
                }
                (x, y) => panic!("mismatch: compact={x:?}, ref={y:?}"),
            }
        }

        let mut rng = Rng(0xDEAD_BEEF_CAFE_BABEu64);
        let widths: [Option<f32>; 14] = [
            None,
            Some(0.0),
            Some(-0.0),
            Some(10.0),
            Some(20.0),
            Some(30.0),
            Some(40.0),
            Some(50.0),
            Some(60.0),
            Some(70.0),
            Some(80.0),
            Some(90.0),
            Some(100.0),
            Some(120.0),
        ];
        let avs_vals = [
            AvailableSpace::MinContent,
            AvailableSpace::MaxContent,
            AvailableSpace::Definite(0.0),
            AvailableSpace::Definite(50.0),
            AvailableSpace::Definite(100.0),
        ];
        let axes = [RequestedAxis::Horizontal, RequestedAxis::Vertical, RequestedAxis::Both];

        let mut compact = Cache::new();
        let mut reference = reference::RefCache::new();

        for step in 0..5_000 {
            let op = rng.pick(20);
            if op == 0 {
                assert_eq!(compact.clear(), reference.clear(), "step {step}");
                assert_eq!(compact.is_empty(), reference.is_empty(), "step {step}");
                continue;
            }

            let run_mode = match rng.pick(10) {
                0..=6 => RunMode::ComputeSize,
                7..=8 => RunMode::PerformLayout,
                _ => RunMode::PerformHiddenLayout,
            };
            // Switch mode occasionally so we exercise both hits and mode evictions
            let mode_idx = if rng.pick(16) == 0 { rng.pick(8) } else { 0 };
            let inp = LayoutInput {
                run_mode,
                sizing_mode: if mode_idx & 1 == 0 { SizingMode::InherentSize } else { SizingMode::ContentSize },
                axis: axes[rng.pick(axes.len())],
                known_dimensions: Size { width: widths[rng.pick(widths.len())], height: widths[rng.pick(4)] },
                known_dimensions_are_definite: Size { width: rng.pick(2) == 0, height: rng.pick(2) == 0 },
                parent_size: Size { width: widths[rng.pick(4)], height: widths[rng.pick(4)] },
                available_space: Size {
                    width: avs_vals[rng.pick(avs_vals.len())],
                    height: avs_vals[rng.pick(avs_vals.len())],
                },
                vertical_margins_are_collapsible: Line { start: mode_idx & 2 != 0, end: mode_idx & 4 != 0 },
            };

            let got_compact = compact.get(&inp);
            let got_ref = reference.get(&inp);
            assert_output_eq(got_compact.clone(), got_ref.clone());

            // Follow compute_cached_layout contract: store on miss (or occasionally overwrite final)
            if got_compact.is_none() && (op < 15 || run_mode == RunMode::PerformLayout) {
                let mut out = LayoutOutput::from_outer_size(Size {
                    width: (step % 200) as f32,
                    height: ((step * 7) % 200) as f32,
                });
                if rng.pick(4) == 0 {
                    out.baselines.first = match rng.pick(3) {
                        0 => Some(12.5),
                        1 => Some(0.0),
                        _ => Some(f32::NAN),
                    };
                }
                if rng.pick(6) == 0 {
                    out.baselines.last = Some(24.0);
                }
                if rng.pick(5) == 0 {
                    out.top_margin = CollapsibleMarginSet::from_margin(8.0);
                }
                if rng.pick(7) == 0 {
                    out.margins_can_collapse_through = true;
                }
                #[cfg(feature = "content_size")]
                if run_mode == RunMode::PerformLayout && rng.pick(3) == 0 {
                    out.scrollable_overflow_rect = ScrollableOverflow::new(
                        Rect { left: -(rng.pick(10) as f32), right: (rng.pick(200) as f32), top: 0.0, bottom: 50.0 },
                        Point { x: rng.pick(2) == 0, y: rng.pick(2) == 0 },
                    );
                }

                compact.store(&inp, out.clone());
                reference.store(&inp, out);
                assert_eq!(compact.is_empty(), reference.is_empty(), "step {step}");
            }
        }
    }

    #[test]
    fn semantic_hit_and_invariants() {
        let spec_input = LayoutInput {
            run_mode: RunMode::PerformLayout,
            sizing_mode: SizingMode::ContentSize,
            axis: RequestedAxis::Both,
            known_dimensions: Size { width: Some(300.0), height: None },
            known_dimensions_are_definite: Size { width: true, height: true },
            parent_size: Size { width: Some(320.0), height: None },
            available_space: Size { width: AvailableSpace::Definite(300.0), height: AvailableSpace::MaxContent },
            vertical_margins_are_collapsible: Line::FALSE,
        };
        let final_input = LayoutInput {
            known_dimensions: Size { width: Some(300.0), height: Some(84.0) },
            known_dimensions_are_definite: Size { width: true, height: true },
            parent_size: Size { width: Some(320.0), height: Some(900.0) },
            available_space: Size { width: AvailableSpace::Definite(300.0), height: AvailableSpace::Definite(900.0) },
            ..spec_input
        };

        let mut out = LayoutOutput::from_outer_size(Size { width: 300.0, height: 84.0 });
        out.baselines.first = Some(20.0);

        let mut cache = Cache::new();
        cache.store_with_options(&spec_input, out.clone(), true, true, false);
        assert!(cache.had_speculative_final());

        // Disabled semantic hit (B4 / standalone): misses on known.height = Some(84.0)
        assert_eq!(cache.get_with_options(&final_input, false, false), None);

        // Enabled semantic hit: hits with exact baselines and depended_on_indefinite_height = false
        let hit = cache.get_with_options(&final_input, true, true).expect("semantic hit");
        assert_eq!(hit.size, Size { width: 300.0, height: 84.0 });
        assert_eq!(hit.baselines.first, Some(20.0));
        assert!(!hit.depended_on_indefinite_height);

        // Mismatched height (stretched) must miss
        let stretched = LayoutInput { known_dimensions: Size { width: Some(300.0), height: Some(120.0) }, ..final_input };
        assert_eq!(cache.get_with_options(&stretched, false, true), None);

        // Mismatched parent_size.width must miss
        let diff_parent_w = LayoutInput { parent_size: Size { width: Some(400.0), height: Some(900.0) }, ..final_input };
        assert_eq!(cache.get_with_options(&diff_parent_w, false, true), None);

        // Mismatched known_dimensions_are_definite.width must miss
        let diff_def_w =
            LayoutInput { known_dimensions_are_definite: Size { width: false, height: true }, ..final_input };
        assert_eq!(cache.get_with_options(&diff_def_w, false, true), None);

        // B1 dual-store: ComputeSize with the speculative input hits measure_entries in O(1)
        let measure_query = LayoutInput {
            run_mode: RunMode::ComputeSize,
            axis: RequestedAxis::Vertical,
            ..spec_input
        };
        assert_eq!(
            cache.get_with_options(&measure_query, false, true).map(|o| o.size),
            Some(Size { width: 300.0, height: 84.0 })
        );

        // Overflow gating: stored without overflow must miss when needs_overflow = true
        let mut cache_no_ov = Cache::new();
        cache_no_ov.store_with_options(&spec_input, out.clone(), false, true, false);
        assert!(cache_no_ov.get_with_options(&final_input, false, true).is_some());
        assert!(cache_no_ov.get_with_options(&final_input, true, true).is_none());

        // depended_on_indefinite_height = true blocks semantic hit
        let mut dep_out = out.clone();
        dep_out.depended_on_indefinite_height = true;
        let mut cache_dep = Cache::new();
        cache_dep.store_with_options(&spec_input, dep_out, true, true, false);
        assert_eq!(cache_dep.get_with_options(&final_input, false, true), None);
        // Even when speculation failed, B1 dual-store still satisfies ComputeSize
        assert_eq!(
            cache_dep.get_with_options(&measure_query, false, true).map(|o| o.size),
            Some(Size { width: 300.0, height: 84.0 })
        );
    }

    #[test]
    fn semantic_hit_rejects_non_none_special_float_heights() {
        // B5: `Some(+inf)` and `Some(-0.0)` collide with `None` + `AvailableSpace` in
        // `mixed_cache_key`, so `FLAG_FINAL_KNOWN_HEIGHT_WAS_NONE` must reject them.
        for special_h in [f32::INFINITY, -0.0_f32] {
            let stored_input = LayoutInput {
                run_mode: RunMode::PerformLayout,
                sizing_mode: SizingMode::ContentSize,
                axis: RequestedAxis::Both,
                known_dimensions: Size { width: Some(100.0), height: Some(special_h) },
                known_dimensions_are_definite: Size { width: true, height: true },
                parent_size: Size { width: Some(100.0), height: None },
                available_space: Size { width: AvailableSpace::Definite(100.0), height: AvailableSpace::MaxContent },
                vertical_margins_are_collapsible: Line::FALSE,
            };
            let query_input = LayoutInput {
                known_dimensions: Size { width: Some(100.0), height: Some(50.0) },
                ..stored_input
            };
            let mut cache = Cache::new();
            cache.store_with_options(
                &stored_input,
                LayoutOutput::from_outer_size(Size { width: 100.0, height: 50.0 }),
                true,
                true,
                false,
            );
            assert!(!cache.had_speculative_final());
            assert_eq!(cache.get_with_options(&query_input, false, true), None);
        }
    }

    #[test]
    fn semantic_hit_rejects_unknown_width_with_negative_definite_available_width() {
        // `known.width = None` with `available.width = Definite(-x)` encodes the same top 32
        // bits as `known.width = Some(x)`, so semantic hits must require `known.width.is_some()`
        // when storing `FLAG_FINAL_KNOWN_HEIGHT_WAS_NONE`.
        let stored_input = LayoutInput {
            run_mode: RunMode::PerformLayout,
            sizing_mode: SizingMode::ContentSize,
            axis: RequestedAxis::Both,
            known_dimensions: Size { width: None, height: None },
            known_dimensions_are_definite: Size { width: true, height: true },
            parent_size: Size { width: Some(100.0), height: None },
            available_space: Size { width: AvailableSpace::Definite(-40.0), height: AvailableSpace::MaxContent },
            vertical_margins_are_collapsible: Line::FALSE,
        };
        let query_input = LayoutInput {
            known_dimensions: Size { width: Some(40.0), height: Some(50.0) },
            available_space: Size { width: AvailableSpace::Definite(40.0), height: AvailableSpace::Definite(50.0) },
            ..stored_input
        };
        let mut cache = Cache::new();
        cache.store_with_options(
            &stored_input,
            LayoutOutput::from_outer_size(Size { width: 40.0, height: 50.0 }),
            true,
            true,
            false,
        );
        assert!(!cache.had_speculative_final());
        assert_eq!(cache.get_with_options(&query_input, false, true), None);
    }

    #[test]
    fn parent_height_free_ignores_parent_height_but_checks_other_keys() {
        let base_input = LayoutInput {
            run_mode: RunMode::PerformLayout,
            sizing_mode: SizingMode::ContentSize,
            axis: RequestedAxis::Both,
            known_dimensions: Size { width: Some(280.0), height: Some(72.0) },
            known_dimensions_are_definite: Size { width: true, height: true },
            parent_size: Size { width: Some(300.0), height: Some(400.0) },
            available_space: Size { width: AvailableSpace::Definite(280.0), height: AvailableSpace::Definite(400.0) },
            vertical_margins_are_collapsible: Line::FALSE,
        };
        let out = LayoutOutput::from_outer_size(Size { width: 280.0, height: 72.0 });

        let mut cache = Cache::new();
        cache.store_with_options(&base_input, out.clone(), false, false, true);

        // Changing parent_size.height (to another finite height or None) MUST hit.
        for new_ph in [Some(800.0), Some(1200.0), None] {
            let query = LayoutInput { parent_size: Size { width: Some(300.0), height: new_ph }, ..base_input };
            assert_eq!(cache.get_with_options(&query, false, false), Some(out.clone()));
        }

        // Changing parent_size.width, axis, kd_def, or needs_overflow MUST miss.
        let diff_pw = LayoutInput { parent_size: Size { width: Some(320.0), height: Some(800.0) }, ..base_input };
        assert_eq!(cache.get_with_options(&diff_pw, false, false), None);

        let diff_axis = LayoutInput { axis: RequestedAxis::Horizontal, ..base_input };
        assert_eq!(cache.get_with_options(&diff_axis, false, false), None);

        let diff_kd_def = LayoutInput { known_dimensions_are_definite: Size { width: true, height: false }, ..base_input };
        assert_eq!(cache.get_with_options(&diff_kd_def, false, false), None);

        assert_eq!(cache.get_with_options(&base_input, true, false), None);

        // Reject setting FLAG_FINAL_PARENT_H_FREE for None / +inf / -0.0 heights or non-empty OOF.
        for bad_h in [None, Some(f32::INFINITY), Some(-0.0_f32)] {
            let inp = LayoutInput { known_dimensions: Size { width: Some(280.0), height: bad_h }, ..base_input };
            let query = LayoutInput { parent_size: Size { width: Some(300.0), height: Some(900.0) }, ..inp };
            let mut c = Cache::new();
            c.store_with_options(&inp, out.clone(), true, false, true);
            assert_eq!(c.get_with_options(&query, true, false), None);
        }

        let mut oof_out = out.clone();
        oof_out.oof_candidates.push(OofCandidate {
            node: NodeId::from(1u64),
            order: 0,
            position: Position::Fixed,
            static_position: Point {
                x: AxisStaticPosition::from_edge(0.0, AxisStaticEdge::Start),
                y: AxisStaticPosition::from_edge(0.0, AxisStaticEdge::Start),
            },
        });
        let mut c_oof = Cache::new();
        c_oof.store_with_options(&base_input, oof_out, true, false, true);
        let diff_ph = LayoutInput { parent_size: Size { width: Some(300.0), height: Some(900.0) }, ..base_input };
        assert_eq!(c_oof.get_with_options(&diff_ph, true, false), None);
    }

    #[test]
    #[cfg(target_pointer_width = "64")]
    fn cache_size_stays_within_budget() {
        #[cfg(feature = "content_size")]
        assert!(core::mem::size_of::<Cache>() <= 128);
        #[cfg(not(feature = "content_size"))]
        assert!(core::mem::size_of::<Cache>() <= 112);
    }
}
