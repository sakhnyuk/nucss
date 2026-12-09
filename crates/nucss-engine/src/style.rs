//! NitroUI's `layout` prop semantics as Taffy styles.
//!
//! A node no CSS styles follows the documented semantics of NitroUI's `layout` prop
//! (docs/content/docs/layout.mdx and the values `LayoutPropSetters.ts` sends when a prop is
//! absent): a flex column, `flexShrink: 0`, `flexGrow: 0`, `position: relative`, no wrap,
//! children stretched across. Minimum sizes default to 0, as in Yoga and React Native: there is
//! no automatic (content-based) minimum size.

use std::sync::OnceLock;

use taffy::{
    AlignContent, AlignItems, CoreStyle, Dimension, Display, FlexDirection, FlexWrap,
    JustifyContent, LayoutStyle, LengthPercentage, LengthPercentageAuto, Overflow, Point, Position,
    Size, Style,
};

use crate::ffi::{
    NLAlignment, NLFlexDirection, NLFlexWrap, NLJustification, NLLengthUnit, NLOverflow,
    NLPositionType,
};

/// A minimum size NitroUI starts from, and returns to when a prop is removed.
pub(crate) const MIN_SIZE: LengthPercentageAuto = LengthPercentageAuto::length(0.0);

/// The style of a node no prop and no CSS has touched.
pub(crate) const fn nitro_default() -> Style {
    // Field by field (a constant can't drop the fields `..Style::DEFAULT` would replace).
    let mut s = Style::DEFAULT;
    s.display = Display::Flex;
    s.position = Position::Relative;
    s.flex_direction = FlexDirection::Column;
    s.flex_shrink = 0.0;
    s.flex_grow = 0.0;
    s.align_content = AlignContent::FLEX_START;
    s.min_size = Size {
        width: MIN_SIZE,
        height: MIN_SIZE,
    };
    s
}

/// [`nitro_default`], shared as a full [`Style`] for cold-path prop diffing.
pub(crate) fn nitro_default_ref() -> &'static Style {
    /// A `Style` is not `Sync` because a length may hold a `calc()` handle (a pointer).
    struct Shared(Style);
    // SAFETY: this one holds no `calc()` handle (only lengths, `auto` and keywords, from a
    // constant) and is never changed: reading it from any thread reads plain values.
    unsafe impl Sync for Shared {}
    static DEFAULT: Shared = Shared(nitro_default());
    &DEFAULT.0
}

/// [`nitro_default`], shared as a compact [`LayoutStyle`]: what a node without a `layout` prop
/// is laid out with.
pub(crate) fn nitro_default_layout_ref() -> &'static LayoutStyle {
    struct Shared(LayoutStyle);
    // SAFETY: holds no `calc()` handle and is never mutated after initialization.
    unsafe impl Send for Shared {}
    unsafe impl Sync for Shared {}
    static DEFAULT: OnceLock<Shared> = OnceLock::new();
    &DEFAULT
        .get_or_init(|| Shared(LayoutStyle::from_style(nitro_default())))
        .0
}

/// A size: NaN is `auto`.
pub(crate) fn dimension(value: f32, unit: NLLengthUnit) -> Dimension {
    if value.is_nan() {
        Dimension::auto()
    } else if unit == NLLengthUnit::Percent {
        Dimension::percent(value / 100.0)
    } else {
        Dimension::length(value)
    }
}

/// A minimum size: NaN clears it back to NitroUI's default.
pub(crate) fn min_dimension(value: f32, unit: NLLengthUnit) -> LengthPercentageAuto {
    if value.is_nan() {
        MIN_SIZE
    } else {
        length_auto(value, unit)
    }
}

/// An inset or a margin: NaN is `auto`.
pub(crate) fn length_auto(value: f32, unit: NLLengthUnit) -> LengthPercentageAuto {
    if value.is_nan() {
        LengthPercentageAuto::auto()
    } else if unit == NLLengthUnit::Percent {
        LengthPercentageAuto::percent(value / 100.0)
    } else {
        LengthPercentageAuto::length(value)
    }
}

/// A padding or a gap: NaN is 0 (neither has `auto`).
pub(crate) fn length(value: f32, unit: NLLengthUnit) -> LengthPercentage {
    if value.is_nan() {
        LengthPercentage::length(0.0)
    } else if unit == NLLengthUnit::Percent {
        LengthPercentage::percent(value / 100.0)
    } else {
        LengthPercentage::length(value)
    }
}

/// A flex factor: NaN is NitroUI's default, 0.
pub(crate) fn factor(value: f32) -> f32 {
    if value.is_nan() { 0.0 } else { value }
}

pub(crate) fn direction(value: NLFlexDirection) -> FlexDirection {
    match value {
        NLFlexDirection::Column => FlexDirection::Column,
        NLFlexDirection::Row => FlexDirection::Row,
        NLFlexDirection::RowReverse => FlexDirection::RowReverse,
        NLFlexDirection::ColumnReverse => FlexDirection::ColumnReverse,
    }
}

pub(crate) fn wrap(value: NLFlexWrap) -> FlexWrap {
    match value {
        NLFlexWrap::NoWrap => FlexWrap::NoWrap,
        NLFlexWrap::Wrap => FlexWrap::Wrap,
        NLFlexWrap::WrapReverse => FlexWrap::WrapReverse,
    }
}

pub(crate) fn justify(value: NLJustification) -> JustifyContent {
    match value {
        NLJustification::Start => JustifyContent::FLEX_START,
        NLJustification::Center => JustifyContent::CENTER,
        NLJustification::End => JustifyContent::FLEX_END,
        NLJustification::SpaceBetween => JustifyContent::SPACE_BETWEEN,
        NLJustification::SpaceAround => JustifyContent::SPACE_AROUND,
        NLJustification::SpaceEvenly => JustifyContent::SPACE_EVENLY,
    }
}

/// An alignment; `auto` is `None` (for `align-self`: the parent's `align-items`).
pub(crate) fn align(value: NLAlignment) -> Option<AlignItems> {
    match value {
        NLAlignment::Auto => None,
        NLAlignment::Stretch => Some(AlignItems::STRETCH),
        NLAlignment::Start => Some(AlignItems::FLEX_START),
        NLAlignment::End => Some(AlignItems::FLEX_END),
        NLAlignment::Center => Some(AlignItems::CENTER),
        NLAlignment::Baseline => Some(AlignItems::BASELINE),
    }
}

pub(crate) fn position(value: NLPositionType) -> Position {
    match value {
        NLPositionType::Absolute => Position::Absolute,
        NLPositionType::Relative => Position::Relative,
        NLPositionType::Static => Position::Static,
    }
}

pub(crate) fn overflow(value: NLOverflow) -> Point<Overflow> {
    let o = match value {
        NLOverflow::Visible => Overflow::Visible,
        NLOverflow::Hidden => Overflow::Hidden,
        NLOverflow::Scroll => Overflow::Scroll,
    };
    Point { x: o, y: o }
}

/// Whether a flex direction's main axis is horizontal.
pub(crate) fn is_row(direction: FlexDirection) -> bool {
    matches!(direction, FlexDirection::Row | FlexDirection::RowReverse)
}

/// Puts a node's `layout` prop over the style its CSS gives it: the prop is the node's inline
/// style and beats every rule, as `style=""` does in a browser.
///
/// The prop arrives as `NLSet*` calls, and NitroUI's renderer sends a property's default when
/// the prop is removed (`LayoutPropSetters.ts`), so a value equal to NitroUI's default can't be
/// told from "not set": it is taken as not set, and the CSS value stays. For NitroUI's own
/// components that is the only ambiguity; nucss's components hand their `layout` prop to
/// the engine directly.
///
/// With `mask` (`nuc_node_set_inline_mask`: the [`field`] bits of the props the `layout` object
/// has) exactly those fields are taken, whatever their values.
pub(crate) fn merge_props(css: &mut Style, props: &Style, mask: Option<u64>, important: u64) {
    let d = nitro_default_ref();
    // `important`: the fields an `!important` rule decides ([`important_bit`]); an important
    // declaration beats a normal inline style (CSS Cascade 5 §6.1), so the prop leaves them.
    macro_rules! over {
        ($bit:expr, $imp:expr, $($field:ident).+) => {
            let set = match mask {
                Some(m) => m & (1u64 << $bit) != 0,
                None => props.$($field).+ != d.$($field).+,
            };
            if set && important & (1u64 << $imp) == 0 {
                css.$($field).+ = props.$($field).+.clone();
            }
        };
        ($bit:expr, $($field:ident).+) => {
            over!($bit, $bit, $($field).+);
        };
    }
    if props.display == Display::None && important & (1u64 << field::DISPLAY) == 0 {
        css.display = Display::None;
    }
    over!(field::POSITION, position);
    over!(field::INSET_LEFT, inset.left);
    over!(field::INSET_RIGHT, inset.right);
    over!(field::INSET_TOP, inset.top);
    over!(field::INSET_BOTTOM, inset.bottom);
    over!(field::MARGIN_LEFT, margin.left);
    over!(field::MARGIN_RIGHT, margin.right);
    over!(field::MARGIN_TOP, margin.top);
    over!(field::MARGIN_BOTTOM, margin.bottom);
    over!(field::PADDING_LEFT, padding.left);
    over!(field::PADDING_RIGHT, padding.right);
    over!(field::PADDING_TOP, padding.top);
    over!(field::PADDING_BOTTOM, padding.bottom);
    over!(field::BORDER, field::BORDER_LEFT, border.left);
    over!(field::BORDER, field::BORDER_RIGHT, border.right);
    over!(field::BORDER, field::BORDER_TOP, border.top);
    over!(field::BORDER, field::BORDER_BOTTOM, border.bottom);
    over!(field::WIDTH, size.width);
    over!(field::HEIGHT, size.height);
    over!(field::MIN_WIDTH, min_size.width);
    over!(field::MIN_HEIGHT, min_size.height);
    over!(field::MAX_WIDTH, max_size.width);
    over!(field::MAX_HEIGHT, max_size.height);
    over!(field::ASPECT_RATIO, aspect_ratio);
    over!(field::DIRECTION, flex_direction);
    over!(field::WRAP, flex_wrap);
    over!(field::GROW, flex_grow);
    over!(field::SHRINK, flex_shrink);
    over!(field::BASIS, flex_basis);
    over!(field::COLUMN_GAP, gap.width);
    over!(field::ROW_GAP, gap.height);
    over!(field::JUSTIFY, justify_content);
    over!(field::ALIGN_ITEMS, align_items);
    over!(field::ALIGN_SELF, align_self);
    over!(field::OVERFLOW, field::OVERFLOW_X, overflow.x);
    over!(field::OVERFLOW, field::OVERFLOW_Y, overflow.y);
}

/// The `overflow` of the `layout` prop where [`merge_props`] takes it over the CSS value, per axis (the prop sets
/// both): `None` where the CSS value stays.
pub(crate) fn inline_overflow(
    props: &LayoutStyle,
    mask: Option<u64>,
    important: u64,
) -> (Option<Overflow>, Option<Overflow>) {
    let d = nitro_default_ref();
    let overflow = props.overflow();
    let axis = |imp: u32, value: Overflow, default: Overflow| {
        let set = match mask {
            Some(m) => m & (1u64 << field::OVERFLOW) != 0,
            None => value != default,
        };
        (set && important & (1u64 << imp) == 0).then_some(value)
    };
    (
        axis(field::OVERFLOW_X, overflow.x, d.overflow.x),
        axis(field::OVERFLOW_Y, overflow.y, d.overflow.y),
    )
}

/// The bit of [`merge_props`]'s `important` mask for a layout property: the `layout` prop's
/// field bit, or one of the engine's own for what one prop field covers several of (the four
/// borders, the two overflows) and `display`. `None`: the `layout` prop doesn't set it.
pub(crate) fn important_bit(p: css_schema::StyleProp) -> Option<u32> {
    use css_schema::StyleProp as P;
    Some(match p {
        P::Width => field::WIDTH,
        P::Height => field::HEIGHT,
        P::AspectRatio => field::ASPECT_RATIO,
        P::MinWidth => field::MIN_WIDTH,
        P::MaxWidth => field::MAX_WIDTH,
        P::MinHeight => field::MIN_HEIGHT,
        P::MaxHeight => field::MAX_HEIGHT,
        P::FlexGrow => field::GROW,
        P::FlexShrink => field::SHRINK,
        P::FlexBasis => field::BASIS,
        P::FlexDirection => field::DIRECTION,
        P::FlexWrap => field::WRAP,
        P::RowGap => field::ROW_GAP,
        P::ColumnGap => field::COLUMN_GAP,
        P::JustifyContent => field::JUSTIFY,
        P::AlignItems => field::ALIGN_ITEMS,
        P::AlignSelf => field::ALIGN_SELF,
        P::Position => field::POSITION,
        P::Left => field::INSET_LEFT,
        P::Right => field::INSET_RIGHT,
        P::Top => field::INSET_TOP,
        P::Bottom => field::INSET_BOTTOM,
        P::MarginLeft => field::MARGIN_LEFT,
        P::MarginRight => field::MARGIN_RIGHT,
        P::MarginTop => field::MARGIN_TOP,
        P::MarginBottom => field::MARGIN_BOTTOM,
        P::PaddingLeft => field::PADDING_LEFT,
        P::PaddingRight => field::PADDING_RIGHT,
        P::PaddingTop => field::PADDING_TOP,
        P::PaddingBottom => field::PADDING_BOTTOM,
        P::BorderLeftWidth => field::BORDER_LEFT,
        P::BorderRightWidth => field::BORDER_RIGHT,
        P::BorderTopWidth => field::BORDER_TOP,
        P::BorderBottomWidth => field::BORDER_BOTTOM,
        P::OverflowX => field::OVERFLOW_X,
        P::OverflowY => field::OVERFLOW_Y,
        P::Display => field::DISPLAY,
        _ => return None,
    })
}

/// Bit numbers of the `layout` prop's fields, for `nuc_node_set_inline_mask` (the package's
/// `layoutMask` in `components.ts` uses the same numbers).
pub(crate) mod field {
    pub(crate) const WIDTH: u32 = 0;
    pub(crate) const HEIGHT: u32 = 1;
    pub(crate) const ASPECT_RATIO: u32 = 2;
    pub(crate) const MIN_WIDTH: u32 = 3;
    pub(crate) const MAX_WIDTH: u32 = 4;
    pub(crate) const MIN_HEIGHT: u32 = 5;
    pub(crate) const MAX_HEIGHT: u32 = 6;
    pub(crate) const GROW: u32 = 7;
    pub(crate) const SHRINK: u32 = 8;
    pub(crate) const BASIS: u32 = 9;
    pub(crate) const DIRECTION: u32 = 10;
    pub(crate) const WRAP: u32 = 11;
    pub(crate) const ROW_GAP: u32 = 12;
    pub(crate) const COLUMN_GAP: u32 = 13;
    pub(crate) const JUSTIFY: u32 = 14;
    pub(crate) const ALIGN_ITEMS: u32 = 15;
    pub(crate) const ALIGN_SELF: u32 = 16;
    pub(crate) const POSITION: u32 = 17;
    pub(crate) const INSET_LEFT: u32 = 18;
    pub(crate) const INSET_RIGHT: u32 = 19;
    pub(crate) const INSET_TOP: u32 = 20;
    pub(crate) const INSET_BOTTOM: u32 = 21;
    pub(crate) const MARGIN_LEFT: u32 = 22;
    pub(crate) const MARGIN_RIGHT: u32 = 23;
    pub(crate) const MARGIN_TOP: u32 = 24;
    pub(crate) const MARGIN_BOTTOM: u32 = 25;
    pub(crate) const PADDING_LEFT: u32 = 26;
    pub(crate) const PADDING_RIGHT: u32 = 27;
    pub(crate) const PADDING_TOP: u32 = 28;
    pub(crate) const PADDING_BOTTOM: u32 = 29;
    pub(crate) const BORDER: u32 = 30;
    pub(crate) const OVERFLOW: u32 = 31;
    // The engine's own, for `merge_props`'s `important` mask only (no prop field has them).
    pub(crate) const BORDER_LEFT: u32 = 32;
    pub(crate) const BORDER_RIGHT: u32 = 33;
    pub(crate) const BORDER_TOP: u32 = 34;
    pub(crate) const BORDER_BOTTOM: u32 = 35;
    pub(crate) const OVERFLOW_X: u32 = 36;
    pub(crate) const OVERFLOW_Y: u32 = 37;
    pub(crate) const DISPLAY: u32 = 38;
    /// Where `nuc_node_set_display`'s code sits in the inline mask (3 bits; 0 not set): above
    /// every field bit, so the node needs no field of its own for it.
    pub(crate) const INLINE_DISPLAY_SHIFT: u32 = 56;
}

/// The `display` of our components' `layout` prop, from a node's inline mask.
pub(crate) fn inline_display(mask: Option<u64>) -> Option<Display> {
    match mask.map_or(0, |m| (m >> field::INLINE_DISPLAY_SHIFT) & 7) {
        1 => Some(Display::Block),
        2 => Some(Display::Flex),
        3 => Some(Display::Grid),
        4 => Some(Display::None),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_layout_prop_is_an_inline_style() {
        // CSS: a row with padding 8 and width 100.
        let mut css = Style {
            display: Display::Flex,
            flex_direction: FlexDirection::Row,
            padding: taffy::Rect::length(8.0),
            size: Size {
                width: Dimension::length(100.0),
                height: Dimension::auto(),
            },
            ..Style::DEFAULT
        };
        // The prop sets a width and leaves the rest at NitroUI's defaults.
        let props = Style {
            size: Size {
                width: Dimension::length(50.0),
                height: Dimension::auto(),
            },
            ..nitro_default()
        };
        merge_props(&mut css, &props, None, 0);
        assert_eq!(css.size.width, Dimension::length(50.0));
        assert_eq!(css.flex_direction, FlexDirection::Row);
        assert_eq!(css.padding.left, LengthPercentage::length(8.0));
    }
}

#[cfg(test)]
mod mask_tests {
    use super::*;

    #[test]
    fn a_mask_takes_a_default_value_too() {
        // CSS says row; the prop says column, which is NitroUI's default: only the mask can tell
        // that the author wrote it.
        let css = Style {
            flex_direction: FlexDirection::Row,
            ..Style::DEFAULT
        };
        let props = nitro_default();
        let mut guessed = css.clone();
        merge_props(&mut guessed, &props, None, 0);
        assert_eq!(guessed.flex_direction, FlexDirection::Row);
        let mut exact = css.clone();
        merge_props(&mut exact, &props, Some(1 << field::DIRECTION), 0);
        assert_eq!(exact.flex_direction, FlexDirection::Column);
    }
}
