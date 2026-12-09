//! Precomputed bitflags summarizing layout-relevant invariants of a CSS [`Style`] or [`LayoutStyle`](super::LayoutStyle).

#[cfg(feature = "flexbox")]
use super::{AlignItemsKeyword, FlexWrap};
use super::{BoxSizing, CheapCloneStr, CompactLength, Contain, Direction, Display, Position, Style};

/// Bitflags summarizing style invariants for fast spacing resolution and specialized layout paths.
#[derive(Copy, Clone, PartialEq, Eq, Debug, Default)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
pub struct StyleFlags(u32);

impl StyleFlags {
    /// Empty flag set (no invariants known).
    pub const NONE: Self = Self(0);

    /// All four `padding` edges are absolute lengths (`LENGTH_TAG`).
    pub const SIMPLE_PADDING: Self = Self(1 << 0);
    /// All four `border` edges are absolute lengths (`LENGTH_TAG`).
    pub const SIMPLE_BORDER: Self = Self(1 << 1);
    /// All four `margin` edges are absolute lengths or `auto` (`LENGTH_TAG | AUTO_TAG`).
    pub const SIMPLE_MARGIN: Self = Self(1 << 2);
    /// Both `gap` axes are absolute lengths (`LENGTH_TAG`).
    pub const SIMPLE_GAP: Self = Self(1 << 3);

    /// `size.height`, `min_size.height`, and `max_size.height` are strictly `LENGTH_TAG | AUTO_TAG`
    /// (never read the parent's height via percentages, `calc()`, or sizing keywords).
    pub const NO_PERCENT_HEIGHT: Self = Self(1 << 4);
    /// `size.width`, `min_size.width`, and `max_size.width` are strictly `LENGTH_TAG | AUTO_TAG`.
    pub const NO_PERCENT_WIDTH: Self = Self(1 << 5);
    /// No length field in this style holds a `calc()` handle.
    pub const NO_CALC: Self = Self(1 << 6);
    /// No `size` or `flex_basis` field holds a sizing keyword (`min-content`, `max-content`,
    /// `fit-content`, `stretch`, `content`).
    pub const NO_KEYWORDS: Self = Self(1 << 7);
    /// `aspect_ratio` is `None`.
    pub const NO_ASPECT_RATIO: Self = Self(1 << 8);

    /// `box_sizing == BoxSizing::BorderBox`.
    pub const IS_BORDER_BOX: Self = Self(1 << 9);
    /// `direction == Direction::Ltr`.
    pub const IS_LTR: Self = Self(1 << 10);
    /// `scrollbar_width` is positive zero (`0.0_f32.to_bits() == 0`).
    pub const NO_SCROLLBAR: Self = Self(1 << 11);
    /// None of the four `margin` edges is `auto`.
    pub const NO_AUTO_MARGIN: Self = Self(1 << 12);
    /// Either `position != Position::Relative` or all four `inset` edges are `auto`.
    pub const NO_RELATIVE_INSET: Self = Self(1 << 13);
    /// Either `overflow.x` or `overflow.y` establishes a scroll container (`Hidden` or `Scroll`).
    pub const IS_SCROLL_CONTAINER: Self = Self(1 << 14);
    /// `contain != Contain::NONE`.
    pub const HAS_CONTAIN: Self = Self(1 << 15);

    /// `item_is_table` is true.
    pub const ITEM_IS_TABLE: Self = Self(1 << 16);
    /// `item_is_replaced` is true.
    pub const ITEM_IS_REPLACED: Self = Self(1 << 17);
    /// `item_is_compressible_replaced` is true.
    pub const ITEM_IS_COMPRESSIBLE_REPLACED: Self = Self(1 << 18);

    /// Container qualifies for single-line LTR flexbox fast paths (non-reversed, `nowrap`,
    /// LTR, no aspect ratio, no scrollbar gutter, no `calc()`, no sizing keywords,
    /// no containment, no baseline `align-items`, and constant-pixel padding/border/gap).
    pub const SIMPLE_FLEX_CONTAINER: Self = Self(1 << 19);
    /// Item qualifies for flexbox fast paths (in-flow, visible, LTR, constant-pixel
    /// padding/border/margin without `auto` margins, no relative inset, no aspect ratio, no
    /// scrollbar width, no `calc()`, no sizing keywords, no containment, no baseline `align-self`).
    pub const SIMPLE_FLEX_ITEM: Self = Self(1 << 20);

    /// `margin.left` is `auto`.
    pub const MARGIN_AUTO_L: Self = Self(1 << 24);
    /// `margin.right` is `auto`.
    pub const MARGIN_AUTO_R: Self = Self(1 << 25);
    /// `margin.top` is `auto`.
    pub const MARGIN_AUTO_T: Self = Self(1 << 26);
    /// `margin.bottom` is `auto`.
    pub const MARGIN_AUTO_B: Self = Self(1 << 27);
    /// Mask covering all four `MARGIN_AUTO_*` bits.
    pub const MARGIN_AUTO_MASK: Self = Self(0b1111 << 24);

    /// Return the raw `u32` bit pattern.
    #[inline(always)]
    pub const fn bits(self) -> u32 {
        self.0
    }

    /// Construct [`StyleFlags`] from a raw `u32` bit pattern.
    #[inline(always)]
    pub const fn from_bits(bits: u32) -> Self {
        Self(bits)
    }

    /// Returns `true` if all bits in `other` are set in `self`.
    #[inline(always)]
    pub const fn contains(self, other: Self) -> bool {
        (self.0 & other.0) == other.0
    }

    /// Returns `true` if any bit in `other` is set in `self`.
    #[inline(always)]
    pub const fn intersects(self, other: Self) -> bool {
        (self.0 & other.0) != 0
    }

    /// Bitwise union of two flag sets.
    #[inline(always)]
    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    /// Return `self` with `flag` set if `on` is true, or cleared if `on` is false.
    #[inline(always)]
    pub(super) const fn with(self, flag: Self, on: bool) -> Self {
        if on { Self(self.0 | flag.0) } else { Self(self.0 & !flag.0) }
    }

    #[cfg(feature = "flexbox")]
    pub(super) const FLEX_CONTAINER_REQ: u32 = Self::SIMPLE_PADDING.0
        | Self::SIMPLE_BORDER.0
        | Self::SIMPLE_GAP.0
        | Self::IS_LTR.0
        | Self::NO_ASPECT_RATIO.0
        | Self::NO_SCROLLBAR.0
        | Self::NO_CALC.0
        | Self::NO_KEYWORDS.0;

    #[cfg(feature = "flexbox")]
    pub(super) const FLEX_ITEM_REQ: u32 = Self::SIMPLE_PADDING.0
        | Self::SIMPLE_BORDER.0
        | Self::SIMPLE_MARGIN.0
        | Self::NO_AUTO_MARGIN.0
        | Self::NO_RELATIVE_INSET.0
        | Self::NO_ASPECT_RATIO.0
        | Self::NO_CALC.0
        | Self::NO_KEYWORDS.0
        | Self::NO_SCROLLBAR.0
        | Self::IS_LTR.0;

    /// Returns `true` if no bits are set.
    #[inline(always)]
    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    /// Compute [`StyleFlags`] for a [`Style`] purely from its field tags and enum values
    /// without allocating.
    #[inline]
    pub fn from_style<S: CheapCloneStr>(style: &Style<S>) -> Self {
        #[inline(always)]
        fn is_len(c: CompactLength) -> bool {
            c.tag() == CompactLength::LENGTH_TAG
        }
        #[inline(always)]
        fn is_len_or_auto(c: CompactLength) -> bool {
            matches!(c.tag(), CompactLength::LENGTH_TAG | CompactLength::AUTO_TAG)
        }

        let mut bits: u32 = 0;

        let p = style.padding;
        let simple_padding = is_len(p.left.into_raw())
            && is_len(p.right.into_raw())
            && is_len(p.top.into_raw())
            && is_len(p.bottom.into_raw());
        if simple_padding {
            bits |= Self::SIMPLE_PADDING.0;
        }

        let b = style.border;
        let simple_border = is_len(b.left.into_raw())
            && is_len(b.right.into_raw())
            && is_len(b.top.into_raw())
            && is_len(b.bottom.into_raw());
        if simple_border {
            bits |= Self::SIMPLE_BORDER.0;
        }

        let m = style.margin;
        let simple_margin = is_len_or_auto(m.left.into_raw())
            && is_len_or_auto(m.right.into_raw())
            && is_len_or_auto(m.top.into_raw())
            && is_len_or_auto(m.bottom.into_raw());
        if simple_margin {
            bits |= Self::SIMPLE_MARGIN.0;
        }

        let mut margin_auto_bits: u32 = 0;
        if m.left.is_auto() {
            margin_auto_bits |= Self::MARGIN_AUTO_L.0;
        }
        if m.right.is_auto() {
            margin_auto_bits |= Self::MARGIN_AUTO_R.0;
        }
        if m.top.is_auto() {
            margin_auto_bits |= Self::MARGIN_AUTO_T.0;
        }
        if m.bottom.is_auto() {
            margin_auto_bits |= Self::MARGIN_AUTO_B.0;
        }
        bits |= margin_auto_bits;
        if margin_auto_bits == 0 {
            bits |= Self::NO_AUTO_MARGIN.0;
        }

        #[cfg(any(feature = "flexbox", feature = "grid"))]
        let simple_gap = is_len(style.gap.width.into_raw()) && is_len(style.gap.height.into_raw());
        #[cfg(not(any(feature = "flexbox", feature = "grid")))]
        let simple_gap = true;
        if simple_gap {
            bits |= Self::SIMPLE_GAP.0;
        }

        if is_len_or_auto(style.size.height.into_raw())
            && is_len_or_auto(style.min_size.height.into_raw())
            && is_len_or_auto(style.max_size.height.into_raw())
        {
            bits |= Self::NO_PERCENT_HEIGHT.0;
        }
        if is_len_or_auto(style.size.width.into_raw())
            && is_len_or_auto(style.min_size.width.into_raw())
            && is_len_or_auto(style.max_size.width.into_raw())
        {
            bits |= Self::NO_PERCENT_WIDTH.0;
        }

        // Every non-pointer CompactLength has NON_POINTER_BIT (bit 0) set; calc() variants have it clear.
        let mut non_ptr = p.left.into_raw().tag()
            & p.right.into_raw().tag()
            & p.top.into_raw().tag()
            & p.bottom.into_raw().tag()
            & b.left.into_raw().tag()
            & b.right.into_raw().tag()
            & b.top.into_raw().tag()
            & b.bottom.into_raw().tag()
            & m.left.into_raw().tag()
            & m.right.into_raw().tag()
            & m.top.into_raw().tag()
            & m.bottom.into_raw().tag()
            & style.inset.left.into_raw().tag()
            & style.inset.right.into_raw().tag()
            & style.inset.top.into_raw().tag()
            & style.inset.bottom.into_raw().tag()
            & style.size.width.into_raw().tag()
            & style.size.height.into_raw().tag()
            & style.min_size.width.into_raw().tag()
            & style.min_size.height.into_raw().tag()
            & style.max_size.width.into_raw().tag()
            & style.max_size.height.into_raw().tag();
        #[cfg(any(feature = "flexbox", feature = "grid"))]
        {
            non_ptr &= style.gap.width.into_raw().tag() & style.gap.height.into_raw().tag();
        }
        #[cfg(feature = "flexbox")]
        {
            non_ptr &= style.flex_basis.into_raw().tag();
        }
        let no_calc = (non_ptr & CompactLength::NON_POINTER_BIT) != 0;
        if no_calc {
            bits |= Self::NO_CALC.0;
        }

        let mut no_keywords = !style.size.width.is_sizing_keyword()
            && !style.size.width.is_content()
            && !style.size.height.is_sizing_keyword()
            && !style.size.height.is_content();
        #[cfg(feature = "flexbox")]
        {
            no_keywords = no_keywords && !style.flex_basis.is_sizing_keyword() && !style.flex_basis.is_content();
        }
        if no_keywords {
            bits |= Self::NO_KEYWORDS.0;
        }

        if style.aspect_ratio.is_none() {
            bits |= Self::NO_ASPECT_RATIO.0;
        }
        if style.box_sizing == BoxSizing::BorderBox {
            bits |= Self::IS_BORDER_BOX.0;
        }
        if style.direction == Direction::Ltr {
            bits |= Self::IS_LTR.0;
        }
        if style.scrollbar_width.to_bits() == 0 {
            bits |= Self::NO_SCROLLBAR.0;
        }
        if style.position != Position::Relative
            || (style.inset.left.is_auto()
                && style.inset.right.is_auto()
                && style.inset.top.is_auto()
                && style.inset.bottom.is_auto())
        {
            bits |= Self::NO_RELATIVE_INSET.0;
        }
        if style.overflow.x.is_scroll_container() || style.overflow.y.is_scroll_container() {
            bits |= Self::IS_SCROLL_CONTAINER.0;
        }
        if style.contain != Contain::NONE {
            bits |= Self::HAS_CONTAIN.0;
        }
        if style.item_is_table {
            bits |= Self::ITEM_IS_TABLE.0;
        }
        if style.item_is_replaced {
            bits |= Self::ITEM_IS_REPLACED.0;
        }
        if style.item_is_compressible_replaced {
            bits |= Self::ITEM_IS_COMPRESSIBLE_REPLACED.0;
        }

        #[cfg(feature = "flexbox")]
        {
            if (bits & (Self::FLEX_CONTAINER_REQ | Self::HAS_CONTAIN.0)) == Self::FLEX_CONTAINER_REQ
                && style.flex_wrap == FlexWrap::NoWrap
                && !style.flex_direction.is_reverse()
                && style.align_items.keyword != AlignItemsKeyword::Baseline
            {
                bits |= Self::SIMPLE_FLEX_CONTAINER.0;
            }

            if (bits & (Self::FLEX_ITEM_REQ | Self::HAS_CONTAIN.0)) == Self::FLEX_ITEM_REQ
                && style.display != Display::None
                && !style.position.is_out_of_flow()
                && style.align_self.map(|a| a.keyword != AlignItemsKeyword::Baseline).unwrap_or(true)
            {
                bits |= Self::SIMPLE_FLEX_ITEM.0;
            }
        }

        Self(bits)
    }

    /// The exact flags of [`Style::DEFAULT`], usable in `const` contexts.
    pub const DEFAULT_STYLE_FLAGS: Self = {
        let mut bits: u32 = Self::SIMPLE_PADDING.0
            | Self::SIMPLE_BORDER.0
            | Self::SIMPLE_MARGIN.0
            | Self::SIMPLE_GAP.0
            | Self::NO_PERCENT_HEIGHT.0
            | Self::NO_PERCENT_WIDTH.0
            | Self::NO_CALC.0
            | Self::NO_KEYWORDS.0
            | Self::NO_ASPECT_RATIO.0
            | Self::IS_BORDER_BOX.0
            | Self::IS_LTR.0
            | Self::NO_SCROLLBAR.0
            | Self::NO_AUTO_MARGIN.0
            | Self::NO_RELATIVE_INSET.0;
        #[cfg(feature = "flexbox")]
        {
            bits |= Self::SIMPLE_FLEX_CONTAINER.0;
            if !matches!(Display::DEFAULT, Display::None) {
                bits |= Self::SIMPLE_FLEX_ITEM.0;
            }
        }
        Self(bits)
    };
}

impl core::ops::BitOr for StyleFlags {
    type Output = Self;

    #[inline(always)]
    fn bitor(self, rhs: Self) -> Self {
        Self(self.0 | rhs.0)
    }
}

impl core::ops::BitOrAssign for StyleFlags {
    #[inline(always)]
    fn bitor_assign(&mut self, rhs: Self) {
        self.0 |= rhs.0;
    }
}

impl core::ops::BitAnd for StyleFlags {
    type Output = Self;

    #[inline(always)]
    fn bitand(self, rhs: Self) -> Self {
        Self(self.0 & rhs.0)
    }
}
