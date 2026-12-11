//! Shared Taffy container, size-containment, and cache-canonicalization primitives.

use css_schema::ContainerType;
use taffy::{
    AvailableSpace, CalcHandle, CoreStyle, Display, FlexDirection, FlexWrap,
    FlexboxContainerStyle, Layout, LayoutInput, LayoutStyle, RunMode, Size, StyleFlags,
};

/// Maximum style-and-layout passes in one solve for nested `@container` size queries
/// (CSS Contain 3 §2 loop guard).
pub const CONTAINER_PASSES: usize = 4;

/// Converts a finite viewport/constraint dimension into `AvailableSpace::Definite`,
/// or `AvailableSpace::MaxContent` when NaN / infinite.
#[inline]
pub fn available_space(v: f32) -> AvailableSpace {
    if v.is_finite() {
        AvailableSpace::Definite(v)
    } else {
        AvailableSpace::MaxContent
    }
}

/// A node's style as a Taffy container, augmented with CSS containing-block claims beyond
/// `position` (`transform`, `translate`, `rotate`, `scale`, `perspective`, `filter`,
/// `backdrop-filter` establish a containing block for `absolute` and `fixed` descendants,
/// CSS Position 3 §2.1).
#[derive(Clone, Copy)]
pub struct ContainerStyle<'a> {
    pub style: &'a LayoutStyle,
    pub contains_oof: bool,
}

impl<'a> ContainerStyle<'a> {
    #[inline(always)]
    pub const fn new(style: &'a LayoutStyle, contains_oof: bool) -> Self {
        Self {
            style,
            contains_oof,
        }
    }
}

impl CoreStyle for ContainerStyle<'_> {
    type CustomIdent = <LayoutStyle as CoreStyle>::CustomIdent;

    fn box_generation_mode(&self) -> taffy::style::BoxGenerationMode {
        self.style.box_generation_mode()
    }
    fn is_block(&self) -> bool {
        self.style.is_block()
    }
    fn is_compressible_replaced(&self) -> bool {
        self.style.is_compressible_replaced()
    }
    fn is_replaced(&self) -> bool {
        self.style.is_replaced()
    }
    fn box_sizing(&self) -> taffy::style::BoxSizing {
        self.style.box_sizing()
    }
    fn direction(&self) -> taffy::style::Direction {
        self.style.direction()
    }
    fn overflow(&self) -> taffy::Point<taffy::style::Overflow> {
        self.style.overflow()
    }
    fn scrollbar_width(&self) -> f32 {
        self.style.scrollbar_width()
    }
    fn position(&self) -> taffy::style::Position {
        self.style.position()
    }
    fn inset(&self) -> taffy::Rect<taffy::style::LengthPercentageAuto> {
        self.style.inset()
    }
    fn is_containing_block(&self) -> taffy::style::ContainingBlockClaims {
        let own = self.style.is_containing_block();
        if self.contains_oof {
            taffy::style::ContainingBlockClaims {
                absolute: true,
                fixed: true,
            }
        } else {
            own
        }
    }
    fn size(&self) -> Size<taffy::style::Dimension> {
        self.style.size()
    }
    fn min_size(&self) -> Size<taffy::style::LengthPercentageAuto> {
        self.style.min_size()
    }
    fn max_size(&self) -> Size<taffy::style::LengthPercentageAuto> {
        self.style.max_size()
    }
    fn aspect_ratio(&self) -> Option<f32> {
        self.style.aspect_ratio()
    }
    fn margin(&self) -> taffy::Rect<taffy::style::LengthPercentageAuto> {
        self.style.margin()
    }
    fn padding(&self) -> taffy::Rect<taffy::style::LengthPercentage> {
        self.style.padding()
    }
    fn border(&self) -> taffy::Rect<taffy::style::LengthPercentage> {
        self.style.border()
    }
    fn contain(&self) -> taffy::style::Contain {
        self.style.contain()
    }
    #[inline(always)]
    fn has_precomputed_flags(&self) -> bool {
        self.style.has_precomputed_flags()
    }
    #[inline(always)]
    fn style_flags(&self) -> StyleFlags {
        self.style.style_flags()
    }
    #[inline(always)]
    fn resolved_padding(
        &self,
        parent_width: Option<f32>,
        calc: impl Fn(CalcHandle, f32) -> f32,
    ) -> taffy::Rect<f32> {
        self.style.resolved_padding(parent_width, calc)
    }
    #[inline(always)]
    fn resolved_border(
        &self,
        parent_width: Option<f32>,
        calc: impl Fn(CalcHandle, f32) -> f32,
    ) -> taffy::Rect<f32> {
        self.style.resolved_border(parent_width, calc)
    }
    #[inline(always)]
    fn resolved_margin(
        &self,
        parent_width: Option<f32>,
        calc: impl Fn(CalcHandle, f32) -> f32,
    ) -> taffy::Rect<f32> {
        self.style.resolved_margin(parent_width, calc)
    }
}

/// Applies CSS size containment (CSS Contain 2 §3.2) for a query container (`container-type: size`
/// on both axes, `inline-size` on width): along any contained axis whose size is not yet known,
/// sizes the box as if it had no content (from its own sizes, limits, ratio, padding, and border)
/// and locks `known_dimensions` to that empty-box size.
pub fn apply_size_containment(
    style: &LayoutStyle,
    container_type: ContainerType,
    inputs: LayoutInput,
    resolve_calc: impl Fn(CalcHandle, f32) -> f32,
) -> LayoutInput {
    let (contain_w, contain_h) = match container_type {
        ContainerType::Size => (true, true),
        ContainerType::InlineSize => (true, false),
        _ => return inputs,
    };
    let open_w = contain_w && inputs.known_dimensions.width.is_none();
    let open_h = contain_h && inputs.known_dimensions.height.is_none();
    if !open_w && !open_h {
        return inputs;
    }
    let empty = taffy::compute_leaf_layout(
        LayoutInput {
            run_mode: RunMode::ComputeSize,
            ..inputs
        },
        style,
        resolve_calc,
        |_, _| Size::ZERO,
    )
    .size;
    let mut out = inputs;
    if open_w {
        out.known_dimensions.width = Some(empty.width);
    }
    if open_h {
        out.known_dimensions.height = Some(empty.height);
    }
    out
}

/// Whether an auto-height container can safely canonicalize `AvailableSpace::Definite(H)` to
/// `AvailableSpace::MaxContent` before cache lookup so size probes across different available
/// heights share one cache entry.
#[inline]
pub fn can_canonicalize_auto_height(
    style: &LayoutStyle,
    has_children: bool,
    pure_css_subtree: bool,
) -> bool {
    if !has_children || !style.style_flags().contains(StyleFlags::NO_PERCENT_HEIGHT) {
        return false;
    }
    match style.display() {
        Display::Block | Display::FlowRoot => true,
        Display::Flex => {
            matches!(
                style.flex_direction(),
                FlexDirection::Column | FlexDirection::ColumnReverse
            ) && style.flex_wrap() == FlexWrap::NoWrap
                && pure_css_subtree
        }
        _ => false,
    }
}

/// Style-level eligibility check for Taffy speculative indefinite-height `PerformLayout` probes.
#[inline]
pub fn can_speculate_style(style: &LayoutStyle) -> bool {
    const SAFE_SPEC_FLAGS: StyleFlags =
        StyleFlags::NO_PERCENT_HEIGHT.union(StyleFlags::NO_ASPECT_RATIO);
    if !style.style_flags().contains(SAFE_SPEC_FLAGS) {
        return false;
    }
    if !style.min_size().height.is_auto() || !style.max_size().height.is_auto() {
        return false;
    }
    match style.display() {
        Display::Flex => style.flex_wrap() == FlexWrap::NoWrap,
        Display::Block | Display::FlowRoot => true,
        _ => false,
    }
}

/// Content-box dimensions `(width, height)` of a laid-out query container (CSS Contain 3 §2).
#[inline]
pub fn container_content_box(layout: &Layout) -> (f32, f32) {
    (
        (layout.size.width
            - layout.padding.left
            - layout.padding.right
            - layout.border.left
            - layout.border.right
            - layout.scrollbar_size.width)
            .max(0.0),
        (layout.size.height
            - layout.padding.top
            - layout.padding.bottom
            - layout.border.top
            - layout.border.bottom
            - layout.scrollbar_size.height)
            .max(0.0),
    )
}

/// Whether two container content boxes agree within the 0.001 pt convergence tolerance.
#[inline]
pub fn container_box_eq(a: (f32, f32), b: (f32, f32)) -> bool {
    (a.0 - b.0).abs() < 0.001 && (a.1 - b.1).abs() < 0.001
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn container_style_claims_oof_when_flagged() {
        let base = LayoutStyle::from_style(crate::css_box_base(false));
        let plain = ContainerStyle::new(&base, false);
        assert!(!plain.is_containing_block().absolute);
        assert!(!plain.is_containing_block().fixed);

        let transformed = ContainerStyle::new(&base, true);
        assert!(transformed.is_containing_block().absolute);
        assert!(transformed.is_containing_block().fixed);
    }

    #[test]
    fn size_containment_locks_contained_axes() {
        let mut s = crate::css_box_base(false);
        s.padding = taffy::Rect::length(10.0);
        s.size.width = taffy::Dimension::length(200.0);
        let style = LayoutStyle::from_style(s);
        let input = LayoutInput {
            run_mode: RunMode::PerformLayout,
            sizing_mode: taffy::SizingMode::InherentSize,
            axis: taffy::RequestedAxis::Both,
            known_dimensions: Size::NONE,
            parent_size: Size {
                width: Some(400.0),
                height: Some(600.0),
            },
            available_space: Size {
                width: AvailableSpace::Definite(400.0),
                height: AvailableSpace::Definite(600.0),
            },
            vertical_margins_are_collapsible: taffy::Line::FALSE,
            known_dimensions_are_definite: Size {
                width: true,
                height: true,
            },
        };

        let inline_res =
            apply_size_containment(&style, ContainerType::InlineSize, input, |_, _| 0.0);
        assert_eq!(inline_res.known_dimensions.width, Some(220.0));
        assert_eq!(inline_res.known_dimensions.height, None);

        let size_res = apply_size_containment(&style, ContainerType::Size, input, |_, _| 0.0);
        assert_eq!(size_res.known_dimensions.width, Some(220.0));
        assert_eq!(size_res.known_dimensions.height, Some(20.0));
    }

    #[test]
    fn container_content_box_subtracts_padding_border_and_scrollbar() {
        let mut layout = Layout::new();
        layout.size = Size {
            width: 300.0,
            height: 200.0,
        };
        layout.padding = taffy::Rect {
            left: 10.0,
            right: 20.0,
            top: 5.0,
            bottom: 15.0,
        };
        layout.border = taffy::Rect::length(2.0);
        let content = container_content_box(&layout);
        assert_eq!(content, (266.0, 176.0));
        assert!(container_box_eq(content, (266.0005, 175.9995)));
        assert!(!container_box_eq(content, (266.01, 176.0)));
    }
}
