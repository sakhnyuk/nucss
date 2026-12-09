//! Computes size using styles and measure functions

use crate::geometry::Size;
#[cfg(feature = "content_size")]
use crate::geometry::{Point, Rect};
use crate::style::CalcHandle;
use crate::style::{AvailableSpace, Overflow};
use crate::tree::{Baselines, CollapsibleMarginSet, RunMode};
use crate::tree::{LayoutInput, LayoutOutput, SizingMode};
use crate::util::MaybeMath;
use crate::util::debug::debug_log;
use crate::util::sys::f32_max;
use crate::util::MaybeResolve;
use crate::{BoxSizing, CoreStyle};
use core::unreachable;

/// Compute the size of a leaf node (node with no children)
///
/// A definite `inputs.available_space` is treated as the space available to the node's border box:
/// the caller is expected to have already subtracted the node's margins from it.
pub fn compute_leaf_layout<MeasureFunction>(
    inputs: LayoutInput,
    style: &impl CoreStyle,
    resolve_calc_value: impl Fn(CalcHandle, f32) -> f32,
    measure_function: MeasureFunction,
) -> LayoutOutput
where
    MeasureFunction: FnOnce(Size<Option<f32>>, Size<AvailableSpace>) -> Size<f32>,
{
    compute_leaf_layout_with_overflow(inputs, style, resolve_calc_value, measure_function, true)
}

/// Compute the size of a leaf node, optionally skipping `scrollable_overflow_rect` computation
/// when `needs_overflow` is `false`.
pub fn compute_leaf_layout_with_overflow<MeasureFunction>(
    inputs: LayoutInput,
    style: &impl CoreStyle,
    resolve_calc_value: impl Fn(CalcHandle, f32) -> f32,
    measure_function: MeasureFunction,
    #[cfg_attr(not(feature = "content_size"), allow(unused_variables))] needs_overflow: bool,
) -> LayoutOutput
where
    MeasureFunction: FnOnce(Size<Option<f32>>, Size<AvailableSpace>) -> Size<f32>,
{
    let LayoutInput { known_dimensions, parent_size, available_space, sizing_mode, run_mode, .. } = inputs;

    // Note: both horizontal and vertical percentage padding/borders are resolved against the container's inline size (i.e. width).
    // This is not a bug, but is how CSS is specified (see: https://developer.mozilla.org/en-US/docs/Web/CSS/padding#values)
    let padding = style.resolved_padding(parent_size.width, &resolve_calc_value);
    let border = style.resolved_border(parent_size.width, &resolve_calc_value);
    let padding_border = padding + border;
    let pb_sum = padding_border.sum_axes();
    let box_sizing_adjustment = if style.box_sizing() == BoxSizing::ContentBox { pb_sum } else { Size::ZERO };

    // Resolve node's preferred/min/max sizes (width/heights) against the available space (percentages resolve to pixel values)
    // For ContentSize mode, we pretend that the node has no size styles as these should be ignored.
    let (node_size, node_min_size, node_max_size, aspect_ratio) = match sizing_mode {
        SizingMode::ContentSize => {
            let node_size = known_dimensions;
            let node_min_size = Size::NONE;
            let node_max_size = Size::NONE;
            (node_size, node_min_size, node_max_size, None)
        }
        SizingMode::InherentSize => {
            let aspect_ratio = style.aspect_ratio();
            let preferred = style.size().maybe_resolve(parent_size, &resolve_calc_value);
            let style_size = preferred.maybe_apply_aspect_ratio(aspect_ratio).maybe_add(box_sizing_adjustment);
            let style_min_size = style
                .min_size()
                .maybe_resolve(parent_size, &resolve_calc_value)
                .maybe_apply_aspect_ratio_into_auto(aspect_ratio, known_dimensions.or(preferred))
                .maybe_add(box_sizing_adjustment);
            let style_max_size =
                style.max_size().maybe_resolve(parent_size, &resolve_calc_value).maybe_add(box_sizing_adjustment);

            let node_size = known_dimensions.or(style_size);
            (node_size, style_min_size, style_max_size, aspect_ratio)
        }
    };

    // Scrollbar gutters are reserved when the `overflow` property is set to `Overflow::Scroll`.
    // However, the axis are switched (transposed) because a node that scrolls vertically needs
    // *horizontal* space to be reserved for a scrollbar
    let scrollbar_gutter = style.overflow().transpose().map(|overflow| match overflow {
        Overflow::Scroll => style.scrollbar_width(),
        _ => 0.0,
    });
    // TODO: make side configurable based on the `direction` property
    let mut content_box_inset = padding_border;
    content_box_inset.right += scrollbar_gutter.x;
    content_box_inset.bottom += scrollbar_gutter.y;

    let has_styles_preventing_being_collapsed_through = !style.is_block()
        || style.overflow().x.is_scroll_container()
        || style.overflow().y.is_scroll_container()
        || style.position().is_out_of_flow()
        || style.contain().establishes_independent_formatting_context()
        || padding.top > 0.0
        || padding.bottom > 0.0
        || border.top > 0.0
        || border.bottom > 0.0
        || matches!(node_size.height, Some(h) if h > 0.0)
        || matches!(node_min_size.height, Some(h) if h > 0.0);

    debug_log!("LEAF");
    debug_log!("node_size", dbg:node_size);
    debug_log!("min_size ", dbg:node_min_size);
    debug_log!("max_size ", dbg:node_max_size);

    // Return early if both width and height are known and neither scrollable overflow
    // nor block margin-collapse-through depends on `measure_function`.
    if (run_mode == RunMode::ComputeSize || !needs_overflow) && has_styles_preventing_being_collapsed_through {
        if let Size { width: Some(width), height: Some(height) } = node_size {
            let size = Size { width, height }
                .maybe_clamp(node_min_size, node_max_size)
                .maybe_max(padding_border.sum_axes().map(Some));
            let depended_on_indefinite_height = run_mode == RunMode::PerformLayout
                && known_dimensions.height.is_none()
                && sizing_mode == SizingMode::InherentSize
                && (!style.style_flags().contains(crate::style::StyleFlags::NO_PERCENT_HEIGHT)
                    || aspect_ratio.is_some());
            return LayoutOutput {
                size,
                #[cfg(feature = "content_size")]
                scrollable_overflow_rect: crate::tree::ScrollableOverflow::ZERO,
                baselines: Baselines::NONE,
                top_margin: CollapsibleMarginSet::ZERO,
                bottom_margin: CollapsibleMarginSet::ZERO,
                margins_can_collapse_through: false,
                depended_on_indefinite_height,
                oof_candidates: crate::tree::OofCandidates::NONE,
                oof_positioning_area: None,
            };
        };
    }

    // Compute available space
    let available_space = Size {
        width: known_dimensions
            .width
            .map(AvailableSpace::from)
            .unwrap_or(available_space.width)
            .maybe_set(known_dimensions.width)
            .maybe_set(node_size.width)
            .map_definite_value(|size| {
                size.maybe_clamp(node_min_size.width, node_max_size.width) - content_box_inset.horizontal_axis_sum()
            }),
        height: known_dimensions
            .height
            .map(AvailableSpace::from)
            .unwrap_or(available_space.height)
            .maybe_set(known_dimensions.height)
            .maybe_set(node_size.height)
            .map_definite_value(|size| {
                size.maybe_clamp(node_min_size.height, node_max_size.height) - content_box_inset.vertical_axis_sum()
            }),
    };

    // Measure node. The measure function sizes the content box: like the available space above, a size the node is
    // given is passed without its padding, border and scrollbar gutter (a text in a padded box wraps at the content
    // box's width; the result gets them back below).
    let measured_size = measure_function(
        match run_mode {
            RunMode::ComputeSize => known_dimensions
                .zip_map(content_box_inset.sum_axes(), |known, inset| known.map(|size| f32_max(size - inset, 0.0))),
            RunMode::PerformLayout => Size::NONE,
            RunMode::PerformHiddenLayout => unreachable!(),
        },
        available_space,
    );
    let given = known_dimensions.or(node_size);
    let clamped_size =
        given.unwrap_or(measured_size + content_box_inset.sum_axes()).maybe_clamp(node_min_size, node_max_size);
    // A measured height is floored by the height the ratio gives the width, within the height's own
    // limits; a height the box is given (its own, its parent's, or the one the ratio transfers from
    // its definite width) is already sized and only clamped (css-sizing-4 §5.1: `width: 100px;
    // aspect-ratio: 2; max-height: 30px` is 30 high in Chrome).
    let ratio_floor = match given.height {
        Some(_) => None,
        None => {
            aspect_ratio.map(|ratio| clamped_size.width / ratio).maybe_clamp(node_min_size.height, node_max_size.height)
        }
    };
    let size = Size { width: clamped_size.width, height: f32_max(clamped_size.height, ratio_floor.unwrap_or(0.0)) };
    let size = size.maybe_max(padding_border.sum_axes().map(Some));

    // A scroll container's own padding at the end of the content is part of its scrollable
    // overflow region, so it is included in the overflow rect. Boxes that are not scroll
    // containers do not extend their overflow region by their own padding.
    // On `ComputeSize`, `scrollable_overflow_rect` is unused (see the early return above).
    #[cfg(feature = "content_size")]
    let scrollable_overflow_rect = if run_mode == RunMode::PerformLayout && needs_overflow {
        let is_scroll_container = style.overflow().x.is_scroll_container() || style.overflow().y.is_scroll_container();
        let is_rtl = style.direction().is_rtl();
        let start_padding = if is_rtl { padding.right } else { padding.left };
        let end_padding = if is_rtl { padding.left } else { padding.right };
        let client_width = (size.width - border.horizontal_axis_sum() - scrollbar_gutter.x).max(0.0);
        let content_end = start_padding + measured_size.width + if is_scroll_container { end_padding } else { 0.0 };
        let rect = Rect {
            left: if is_rtl { (client_width - content_end).min(0.0) } else { 0.0 },
            right: if is_rtl { client_width } else { content_end },
            top: 0.0,
            bottom: padding.top + measured_size.height + if is_scroll_container { padding.bottom } else { 0.0 },
        };
        super::common::scrollable_overflow::finalize_scrollable_overflow(
            rect,
            size - border.sum_axes() - Size { width: scrollbar_gutter.x, height: scrollbar_gutter.y },
            Point { x: is_rtl, y: false },
            is_scroll_container,
        )
    } else {
        crate::tree::ScrollableOverflow::ZERO
    };

    let depended_on_indefinite_height = run_mode == RunMode::PerformLayout
        && known_dimensions.height.is_none()
        && (measured_size != Size::ZERO
            || (sizing_mode == SizingMode::InherentSize
                && (!style.style_flags().contains(crate::style::StyleFlags::NO_PERCENT_HEIGHT)
                    || aspect_ratio.is_some()
                    || node_min_size.height.is_some()
                    || node_max_size.height.is_some())));

    LayoutOutput {
        size,
        #[cfg(feature = "content_size")]
        scrollable_overflow_rect,
        baselines: Baselines::NONE,
        top_margin: CollapsibleMarginSet::ZERO,
        bottom_margin: CollapsibleMarginSet::ZERO,
        margins_can_collapse_through: !has_styles_preventing_being_collapsed_through
            && size.height == 0.0
            && measured_size.height == 0.0,
        depended_on_indefinite_height,
        oof_candidates: crate::tree::OofCandidates::NONE,
        oof_positioning_area: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::AvailableSpace;
    use crate::geometry::Line;
    use crate::style::{Dimension, Display, Style};
    use crate::tree::{RequestedAxis, SizingMode};

    fn base_input(run_mode: RunMode, known_dimensions: Size<Option<f32>>) -> LayoutInput {
        LayoutInput {
            run_mode,
            sizing_mode: SizingMode::InherentSize,
            axis: RequestedAxis::Both,
            known_dimensions,
            known_dimensions_are_definite: Size { width: true, height: true },
            parent_size: Size { width: Some(300.0), height: Some(300.0) },
            available_space: Size { width: AvailableSpace::Definite(300.0), height: AvailableSpace::Definite(300.0) },
            vertical_margins_are_collapsible: Line::FALSE,
        }
    }

    #[test]
    fn perform_layout_skips_measure_when_not_needing_overflow_and_size_known() {
        let style: Style = Style { display: Display::Flex, ..Style::DEFAULT };
        let out = compute_leaf_layout_with_overflow(
            base_input(RunMode::PerformLayout, Size { width: Some(120.0), height: Some(40.0) }),
            &style,
            |_, _| 0.0,
            |_, _| panic!("measure_function must not be called when !needs_overflow and size is known"),
            false,
        );
        assert_eq!(out.size, Size { width: 120.0, height: 40.0 });
        assert!(!out.margins_can_collapse_through);
    }

    #[cfg(feature = "content_size")]
    #[test]
    fn perform_layout_calls_measure_when_needing_overflow_even_with_known_size() {
        let style: Style = Style { display: Display::Flex, ..Style::DEFAULT };
        let mut called = 0usize;
        let out = compute_leaf_layout_with_overflow(
            base_input(RunMode::PerformLayout, Size { width: Some(120.0), height: Some(40.0) }),
            &style,
            |_, _| 0.0,
            |_, _| {
                called += 1;
                Size { width: 250.0, height: 60.0 }
            },
            true,
        );
        assert_eq!(called, 1);
        assert_eq!(out.size, Size { width: 120.0, height: 40.0 });
        assert_eq!(out.scrollable_overflow_rect.rect().right, 250.0);
        assert_eq!(out.scrollable_overflow_rect.rect().bottom, 60.0);
    }

    #[test]
    fn zero_height_block_still_calls_measure_for_margin_collapse_through() {
        let style: Style = Style {
            display: Display::Block,
            size: Size { width: Dimension::length(100.0), height: Dimension::length(0.0) },
            ..Style::DEFAULT
        };
        let mut called = 0usize;
        let out = compute_leaf_layout_with_overflow(
            base_input(RunMode::PerformLayout, Size { width: Some(100.0), height: Some(0.0) }),
            &style,
            |_, _| 0.0,
            |_, _| {
                called += 1;
                Size { width: 100.0, height: 20.0 }
            },
            false,
        );
        assert_eq!(called, 1);
        assert_eq!(out.size, Size { width: 100.0, height: 0.0 });
        // Non-zero measured content prevents margin collapse-through (CSS2 §8.3.1).
        assert!(!out.margins_can_collapse_through);
    }

    #[test]
    fn partial_known_dimensions_still_calls_measure_when_not_needing_overflow() {
        let style: Style = Style { display: Display::Flex, ..Style::DEFAULT };
        let mut called = 0usize;
        let out = compute_leaf_layout_with_overflow(
            base_input(RunMode::PerformLayout, Size { width: Some(100.0), height: None }),
            &style,
            |_, _| 0.0,
            |_, _| {
                called += 1;
                Size { width: 100.0, height: 35.0 }
            },
            false,
        );
        assert_eq!(called, 1);
        assert_eq!(out.size, Size { width: 100.0, height: 35.0 });
    }
}
