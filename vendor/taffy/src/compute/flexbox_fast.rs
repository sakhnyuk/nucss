//! Specialized fast paths for common single-line flexbox containers (LTR and RTL).
//!
//! When a flex container and all of its children satisfy [`StyleFlags::SIMPLE_FLEX_CONTAINER`] /
//! [`StyleFlags::SIMPLE_FLEX_ITEM`] (`nowrap`, non-reversed, constant-pixel padding/border/margin/gap,
//! no `calc()`, no sizing keywords, no `aspect-ratio`, no auto margins, no relative insets, no
//! containment, no baseline alignment, no out-of-flow or hidden children), these routines compute
//! the exact same layout as [`super::flexbox::compute_preliminary_full`] without materializing
//! full `FlexItem` structs or running multi-line / baseline passes.
//!
//! Every `LayoutInput` passed to children and every `f32` operation matches `flexbox.rs` bit-for-bit.
//! Whenever an unsupported case is encountered (e.g. non-zero free space with flexible column items,
//! indefinite cross width on a column), the fast path returns `None` and `compute_preliminary` falls
//! back transparently to `compute_preliminary_full`.

use crate::compute::common::alignment::{apply_alignment_fallback, child_first_baseline, compute_alignment_offset};
#[cfg(feature = "content_size")]
use crate::compute::common::scrollable_overflow::{
    compute_scrollable_overflow_contribution, finalize_scrollable_overflow, ScrollableOverflowContainer,
};
use crate::compute::flexbox::ResolvedContainerBox;
use crate::geometry::{AbsoluteAxis, Line, Point, Rect, Size};
use crate::style::{
    AlignContent, AlignContentKeyword, AlignItems, AlignItemsKeyword, AlignSelf, AvailableSpace, Contain, CoreStyle,
    Direction, FlexDirection, FlexboxContainerStyle, FlexboxItemStyle, JustifyContent, Overflow, StyleFlags,
};
use crate::tree::{
    Baselines, Layout, LayoutFlexboxContainer, LayoutInput, LayoutOutput, LayoutPartialTreeExt, NodeId, OofCandidates,
    OofPositioningArea, RequestedAxis, RunMode, SizingMode,
};
use crate::util::sys::f32_max;
use crate::util::{MaybeMath, MaybeResolve};

#[cfg(all(test, feature = "std"))]
use core::cell::Cell;
#[cfg(all(test, not(feature = "std")))]
use core::sync::atomic::{AtomicUsize, Ordering};

#[cfg(all(test, feature = "std"))]
std::thread_local! {
    static FAST_COL_HITS: Cell<usize> = const { Cell::new(0) };
    static FAST_ROW_HITS: Cell<usize> = const { Cell::new(0) };
}

#[cfg(all(test, not(feature = "std")))]
static FAST_COL_HITS: AtomicUsize = AtomicUsize::new(0);
#[cfg(all(test, not(feature = "std")))]
static FAST_ROW_HITS: AtomicUsize = AtomicUsize::new(0);

#[cfg(test)]
#[inline]
fn record_col_hit() {
    #[cfg(feature = "std")]
    FAST_COL_HITS.with(|c| c.set(c.get() + 1));
    #[cfg(not(feature = "std"))]
    FAST_COL_HITS.fetch_add(1, Ordering::Relaxed);
}

#[cfg(test)]
#[inline]
fn record_row_hit() {
    #[cfg(feature = "std")]
    FAST_ROW_HITS.with(|c| c.set(c.get() + 1));
    #[cfg(not(feature = "std"))]
    FAST_ROW_HITS.fetch_add(1, Ordering::Relaxed);
}

/// Returns the number of times [`try_compute_simple_column`] produced a result on this thread (test-only).
#[cfg(test)]
pub(crate) fn fast_col_hits() -> usize {
    #[cfg(feature = "std")]
    {
        FAST_COL_HITS.with(Cell::get)
    }
    #[cfg(not(feature = "std"))]
    {
        FAST_COL_HITS.load(Ordering::Relaxed)
    }
}

/// Returns the number of times [`try_compute_simple_row`] produced a result on this thread (test-only).
#[cfg(test)]
pub(crate) fn fast_row_hits() -> usize {
    #[cfg(feature = "std")]
    {
        FAST_ROW_HITS.with(Cell::get)
    }
    #[cfg(not(feature = "std"))]
    {
        FAST_ROW_HITS.load(Ordering::Relaxed)
    }
}

/// Bitflag for [`FastColItem`]: item is frozen during flexible length resolution.
const COL_FLAG_FROZEN: u8 = 1 << 0;
/// Bitflag for [`FastColItem`]: automatic minimum main size probe was deferred (`LAZY_MIN_MAIN`).
const COL_FLAG_LAZY_MIN_MAIN: u8 = 1 << 1;
/// Bitflag for [`FastColItem`]: item stretches to the flex line's cross size.
const COL_FLAG_IS_STRETCHED: u8 = 1 << 2;
/// Bitflag for [`FastColItem`]: `known_dimensions.height` is definite on final `PerformLayout`.
const COL_FLAG_HEIGHT_DEFINITE: u8 = 1 << 3;

/// Compact per-child record for [`try_compute_simple_column`], stored in
/// [`super::flexbox::FlexScratch::col_items`] (60 bytes, fits inside one 64-byte cache line).
#[derive(Copy, Clone)]
pub(crate) struct FastColItem {
    /// Pre-resolved child padding.
    padding: Rect<f32>,
    /// Pre-resolved child border.
    border: Rect<f32>,
    /// Pre-resolved child margin.
    margin: Rect<f32>,
    /// Target inner width (computed in Pass 1 for simple known-width columns, or in Step 4).
    target_w: f32,
    /// Target inner height (hypothetical height, or post-flexing target).
    target_h: f32,
    /// Resolved cross-axis alignment.
    align_self: AlignSelf,
    /// Child `overflow` (for baseline and scrollable overflow calculation).
    overflow: Point<Overflow>,
    /// Packed `COL_FLAG_*` bits.
    flags: u8,
}

const _: () = assert!(core::mem::size_of::<FastColItem>() <= 64);

/// Auxiliary per-child flexing and cross-sizing data for [`try_compute_simple_column`], stored in
/// [`super::flexbox::FlexScratch::col_flex`] only when the column has flexible items, unknown
/// width, or non-stretched auto-width items.
#[derive(Copy, Clone)]
pub(crate) struct FastColFlex {
    /// Resolved minimum width.
    min_w: Option<f32>,
    /// Resolved maximum width.
    max_w: Option<f32>,
    /// Maximum width used when stretching (matches `flexbox.rs:3177-3189`).
    stretched_max_w: Option<f32>,
    /// Resolved preferred width (`style.size().width`).
    size_w: Option<f32>,
    /// Resolved maximum height.
    max_h: Option<f32>,
    /// Resolved preferred height (`style.size().height`).
    size_h: Option<f32>,
    /// Flex base size (floored by main padding + border).
    flex_basis: f32,
    /// Inner flex base size (`flex_basis - pb_main_1`).
    inner_flex_basis: f32,
    /// `flex-grow` factor.
    flex_grow: f32,
    /// `flex-shrink` factor.
    flex_shrink: f32,
    /// Resolved automatic/explicit minimum main size (or lazy upper bound while `COL_FLAG_LAZY_MIN_MAIN` is set).
    resolved_min_main: f32,
    /// Hypothetical inner main size (height).
    hypo_inner_h: f32,
    /// Target outer height (`target_h + margin_v`).
    outer_target_h: f32,
    /// Clamping violation during flexible length resolution.
    violation: f32,
}

/// Sum of gaps between `num_items` items along one axis (matches `flexbox::sum_axis_gaps`).
#[inline(always)]
fn sum_axis_gaps(gap: f32, num_items: usize) -> f32 {
    if num_items <= 1 {
        0.0
    } else {
        gap * (num_items - 1) as f32
    }
}

/// Resolve `AlignItems::NORMAL` to `AlignItems::STRETCH` (matches `flexbox::resolve_normal_alignment`).
#[inline(always)]
fn resolve_normal_alignment(alignment: AlignItems) -> AlignItems {
    match alignment.keyword {
        AlignItemsKeyword::Normal => AlignItems::STRETCH,
        _ => alignment,
    }
}

/// Cross-axis alignment offset for non-wrapping flex containers without `baseline` items.
/// Matches `flexbox::align_flex_items_along_cross_axis` bit-for-bit (`reverse_cross = is_column && is_rtl`).
#[inline(always)]
fn align_cross_nowrap(align_self: AlignSelf, free_space: f32, reverse_cross: bool) -> f32 {
    let keyword =
        if align_self.is_safe() && free_space < 0.0 { AlignItemsKeyword::Start } else { align_self.keyword };
    match keyword {
        AlignItemsKeyword::Start | AlignItemsKeyword::FlexStart | AlignItemsKeyword::Stretch => {
            if reverse_cross {
                free_space
            } else {
                0.0
            }
        }
        AlignItemsKeyword::End | AlignItemsKeyword::FlexEnd => {
            if reverse_cross {
                0.0
            } else {
                free_space
            }
        }
        AlignItemsKeyword::Center => free_space / 2.0,
        AlignItemsKeyword::Baseline
        | AlignItemsKeyword::Normal
        | AlignItemsKeyword::SelfStart
        | AlignItemsKeyword::SelfEnd => 0.0,
    }
}

/// Dispatch to the appropriate single-line LTR fast path when eligible.
#[inline]
pub(super) fn try_compute_simple_flexbox(
    tree: &mut impl LayoutFlexboxContainer,
    node: NodeId,
    inputs: LayoutInput,
    resolved: &ResolvedContainerBox,
) -> Option<LayoutOutput> {
    if tree.flex_scratch_mut().is_none() {
        return None;
    }
    let dir = tree.get_flexbox_container_style(node).flex_direction();
    match dir {
        FlexDirection::Column => try_compute_simple_column(tree, node, inputs, resolved),
        FlexDirection::Row => try_compute_simple_row(tree, node, inputs, resolved),
        FlexDirection::RowReverse | FlexDirection::ColumnReverse => None,
    }
}

/// Bitflag for [`FastRowItem`]: item is frozen during flexible length resolution.
const ROW_FLAG_FROZEN: u8 = 1 << 0;
/// Bitflag for [`FastRowItem`]: automatic minimum main size probe was deferred (`LAZY_MIN_MAIN`).
const ROW_FLAG_LAZY_MIN_MAIN: u8 = 1 << 1;
/// Bitflag for [`FastRowItem`]: item stretches to the flex line's cross size.
const ROW_FLAG_IS_STRETCHED: u8 = 1 << 2;
/// Bitflag for [`FastRowItem`]: item's final height is definite (`is_stretched || size.height.is_some()`).
const ROW_FLAG_HEIGHT_DEFINITE: u8 = 1 << 3;

/// Compact per-child record stored in [`super::flexbox::FlexScratch::row_items`] for
/// [`try_compute_simple_row`].
#[derive(Copy, Clone)]
pub(crate) struct FastRowItem {
    /// Pre-resolved child padding.
    padding: Rect<f32>,
    /// Pre-resolved child border.
    border: Rect<f32>,
    /// Pre-resolved child margin.
    margin: Rect<f32>,
    /// Resolved minimum width.
    min_w: Option<f32>,
    /// Resolved maximum width.
    max_w: Option<f32>,
    /// Resolved minimum height.
    min_h: Option<f32>,
    /// Resolved maximum height.
    max_h: Option<f32>,
    /// Maximum height used when stretching (matches `flexbox.rs:2945-2957`).
    stretched_max_h: Option<f32>,
    /// Resolved preferred height (`style.size().height`).
    size_h: Option<f32>,
    /// Flex base size (floored by main padding + border).
    flex_basis: f32,
    /// Inner flex base size (`flex_basis - pb_main_1`).
    inner_flex_basis: f32,
    /// `flex-grow` factor.
    flex_grow: f32,
    /// `flex-shrink` factor.
    flex_shrink: f32,
    /// Resolved automatic/explicit minimum main size (or lazy upper bound while `ROW_FLAG_LAZY_MIN_MAIN` is set).
    resolved_min_main: f32,
    /// Hypothetical inner main size (width).
    hypo_inner_w: f32,
    /// Hypothetical outer main size (width + horizontal margins).
    hypo_outer_w: f32,
    /// Target inner width after flexing.
    target_w: f32,
    /// Target outer width (`target_w + margin_h`).
    outer_target_w: f32,
    /// Target inner height (hypothetical cross size, then stretched if applicable).
    target_h: f32,
    /// Clamping violation during flexible length resolution.
    violation: f32,
    /// Resolved cross-axis alignment.
    align_self: AlignSelf,
    /// Child overflow mode (for baseline and scrollable overflow).
    overflow: Point<Overflow>,
    /// Packed `ROW_FLAG_*` bits.
    flags: u8,
}

/// Lazily resolve a row item's automatic minimum main size when a shrink step pushes its
/// clamped target below the deferred upper bound (matches `flexbox::resolve_automatic_minimum_main_size`).
#[cold]
#[inline(never)]
fn resolve_lazy_min_main_row(
    tree: &mut impl LayoutFlexboxContainer,
    child: NodeId,
    item: &FastRowItem,
    cross_axis_parent_size: Option<f32>,
    avail_h: AvailableSpace,
    pct_w: Option<f32>,
    stretch_in_unknown_cross: bool,
) -> f32 {
    let margin_v = item.margin.vertical_axis_sum();
    let cross_axis_available_space = match avail_h {
        AvailableSpace::Definite(val) => AvailableSpace::Definite(
            (cross_axis_parent_size.unwrap_or(val) - margin_v).max(0.0).maybe_clamp(item.min_h, item.max_h),
        ),
        AvailableSpace::MinContent => match item.min_h {
            Some(min) => AvailableSpace::Definite(min),
            None => AvailableSpace::MinContent,
        },
        AvailableSpace::MaxContent => match item.max_h {
            Some(max) => AvailableSpace::Definite(max),
            None => AvailableSpace::MaxContent,
        },
    };
    let mut ckd_h = item.size_h.maybe_clamp(item.min_h, item.max_h);
    if item.align_self == AlignSelf::STRETCH && ckd_h.is_none() && (cross_axis_parent_size.is_some() || stretch_in_unknown_cross) {
        ckd_h = cross_axis_available_space.into_option();
    }
    let child_known_dimensions = Size { width: None, height: ckd_h };
    let child_parent_size = Size { width: None, height: cross_axis_parent_size };
    let child_available_space = Size { width: AvailableSpace::MinContent, height: cross_axis_available_space };

    let min_content_main = tree.measure_child_size(
        child,
        child_known_dimensions,
        child_parent_size,
        child_available_space,
        SizingMode::ContentSize,
        AbsoluteAxis::Horizontal,
        Line::FALSE,
    );
    let specified_main = tree.get_flexbox_child_style(child).size().width.maybe_resolve(pct_w, |_, _| 0.0);
    let pb_main_2 = (item.padding + item.border).horizontal_axis_sum();
    min_content_main.maybe_min(specified_main).maybe_min(item.max_w).max(pb_main_2)
}

/// Fast path for simple single-line LTR row containers (`FlexDirection::Row`, `nowrap`)
/// with a definite width or definite available width.
///
/// Uses pass-scoped [`super::flexbox::FlexScratch`] buffers (zero stack arrays, zero heap
/// allocations after warm-up, zero `unsafe`) and executes the exact child call sequence
/// (`LAZY_MIN_MAIN` / `measured()` FIFO parity) and exact `f32` operation order of `flexbox.rs`.
#[inline(never)]
fn try_compute_simple_row(
    tree: &mut impl LayoutFlexboxContainer,
    node: NodeId,
    inputs: LayoutInput,
    resolved: &ResolvedContainerBox,
) -> Option<LayoutOutput> {
    let child_count = tree.child_count(node);
    if child_count == 0 {
        return None;
    }

    let (id_base, item_base) = {
        let scratch = tree.flex_scratch_mut()?;
        (scratch.child_ids.len(), scratch.row_items.len())
    };
    let result = try_compute_simple_row_body(tree, node, inputs, resolved, child_count, id_base, item_base);
    if let Some(scratch) = tree.flex_scratch_mut() {
        scratch.child_ids.truncate(id_base);
        scratch.row_items.truncate(item_base);
    }
    result
}

fn try_compute_simple_row_body(
    tree: &mut impl LayoutFlexboxContainer,
    node: NodeId,
    inputs: LayoutInput,
    resolved: &ResolvedContainerBox,
    child_count: usize,
    id_base: usize,
    item_base: usize,
) -> Option<LayoutOutput> {
    let LayoutInput { known_dimensions, available_space: outer_available_space, run_mode, .. } = inputs;

    let padding = resolved.padding;
    let border = resolved.border;
    let (layout_direction, align_items, align_content, justify_content, gap) = {
        let style = tree.get_flexbox_container_style(node);
        let layout_direction = style.direction();
        let align_items = resolve_normal_alignment(style.align_items());
        let align_content = match style.align_content() {
            AlignContent { keyword: AlignContentKeyword::Normal, .. } => AlignContent::STRETCH,
            ac => ac,
        };
        let justify_content = match style.justify_content() {
            JustifyContent { keyword: AlignContentKeyword::Normal, .. } => JustifyContent::FLEX_START,
            jc => jc,
        };
        let gap = style.resolved_gap(Size::NONE, |_, _| 0.0);
        (layout_direction, align_items, align_content, justify_content, gap)
    };
    let is_rtl = layout_direction.is_rtl();

    let mut content_box_inset = padding + border;
    content_box_inset.bottom += 0.0;
    if is_rtl {
        content_box_inset.left += 0.0;
    } else {
        content_box_inset.right += 0.0;
    }
    let padding_box_inset = border + Rect::ZERO;
    let main_pb = content_box_inset.main_axis_sum_const::<true>();
    let cross_pb = content_box_inset.cross_axis_sum_const::<true>();

    let avail_w = match known_dimensions.width {
        Some(node_w) => AvailableSpace::Definite((node_w - main_pb).max(0.0)),
        None => outer_available_space.width.maybe_sub(main_pb).maybe_max(0.0),
    };
    // Intrinsic min-content/max-content row sizing delegates to the full algorithm before issuing
    // any child calls.
    if known_dimensions.width.is_none() && !avail_w.is_definite() {
        return None;
    }

    // Pre-scan children once for `SIMPLE_FLEX_ITEM` before issuing any child layout calls,
    // bulk-loading `child_ids` into `FlexScratch` so subsequent passes avoid repeated `get_child_id`.
    let pushed = tree.push_child_ids_to_scratch(node);
    debug_assert_eq!(pushed, child_count);
    for idx in 0..child_count {
        let child = tree.flex_scratch_mut().unwrap().child_ids[id_base + idx];
        if !tree.get_flexbox_child_style(child).style_flags().contains(StyleFlags::SIMPLE_FLEX_ITEM) {
            return None;
        }
    }

    #[cfg(feature = "content_size")]
    let padding_for_overflow = Rect {
        left: content_box_inset.left - border.left,
        right: content_box_inset.right - border.right,
        top: content_box_inset.top - border.top,
        bottom: content_box_inset.bottom - border.bottom,
    };
    #[cfg(feature = "content_size")]
    let is_scroll_container = resolved.style_flags.contains(StyleFlags::IS_SCROLL_CONTAINER);

    let min_size = resolved.min_size;
    let max_size = resolved.max_size;

    let mut node_inner_size = known_dimensions.maybe_sub(content_box_inset.sum_axes());
    let known_main_size_is_definite = inputs.known_dimensions_are_definite.width;
    let known_cross_size_is_definite = inputs.known_dimensions_are_definite.height;
    let can_reuse_child_max = known_cross_size_is_definite || node_inner_size.height.is_none();

    let pct_w = if known_main_size_is_definite { node_inner_size.width } else { None };
    let pct_h = if known_cross_size_is_definite { node_inner_size.height } else { None };
    let pct_size = Size { width: pct_w, height: pct_h };

    let cross_axis_parent_size = node_inner_size.height;
    let stretch_in_unknown_cross = tree.stretch_in_unknown_cross(node);
    let child_parent_size_step_e = Size { width: None, height: cross_axis_parent_size };

    let avail_h = match known_dimensions.height {
        Some(node_h) => AvailableSpace::Definite((node_h - cross_pb).max(0.0)),
        None => outer_available_space.height.maybe_sub(cross_pb).maybe_max(0.0),
    };

    let orig_height_is_indefinite =
        resolved.orig_known_dimensions.height.is_none() || !inputs.known_dimensions_are_definite.height;
    let check_dep_height = run_mode == RunMode::PerformLayout && orig_height_is_indefinite;
    let mut dep_indefinite_height = check_dep_height
        && (inputs.available_space.height == AvailableSpace::MinContent
            || !resolved.style_flags.contains(StyleFlags::NO_PERCENT_HEIGHT)
            || min_size.height.is_some()
            || max_size.height.is_some()
            || (inputs.sizing_mode == SizingMode::InherentSize && known_dimensions.height.is_some()));

    tree.flex_scratch_mut().unwrap().row_items.reserve(child_count);

    // Pass 1: generate items and determine flex base size + hypothetical main size.
    for idx in 0..child_count {
        let child = tree.flex_scratch_mut().unwrap().child_ids[id_base + idx];
        let child_style = tree.get_flexbox_child_style(child);

        let child_flags = child_style.style_flags();
        let child_padding = child_style.resolved_padding(node_inner_size.width, |_, _| 0.0);
        let child_border = child_style.resolved_border(node_inner_size.width, |_, _| 0.0);
        let child_margin = child_style.resolved_margin(node_inner_size.width, |_, _| 0.0);
        let box_sizing_adj = if child_style.box_sizing() == crate::BoxSizing::ContentBox {
            (child_padding + child_border).sum_axes()
        } else {
            Size::ZERO
        };
        let raw_size = child_style.size();
        let style_size = raw_size.maybe_resolve(pct_size, |_, _| 0.0).maybe_add(box_sizing_adj);
        let child_min = child_style.min_size().maybe_resolve(pct_size, |_, _| 0.0).maybe_add(box_sizing_adj);
        let child_max = child_style.max_size().maybe_resolve(pct_size, |_, _| 0.0).maybe_add(box_sizing_adj);
        let flex_grow = child_style.flex_grow();
        let flex_shrink = child_style.flex_shrink();
        let flex_basis_style = child_style.flex_basis();
        let flex_basis_resolved = flex_basis_style.maybe_resolve(pct_w, |_, _| 0.0).maybe_add(box_sizing_adj.width);
        let overflow = child_style.overflow();
        let align_self = resolve_normal_alignment(child_style.align_self().unwrap_or(align_items))
            .resolve_self_relative(child_style.direction(), layout_direction, false);
        let stretched_max_h = if can_reuse_child_max {
            child_max.height
        } else {
            child_style
                .max_size()
                .height
                .maybe_resolve(node_inner_size.height, |_, _| 0.0)
                .maybe_add(box_sizing_adj.height)
        };
        drop(child_style);

        if check_dep_height
            && !dep_indefinite_height
            && (!child_flags.contains(StyleFlags::NO_PERCENT_HEIGHT)
                || child_margin.top < 0.0
                || child_margin.bottom < 0.0)
        {
            dep_indefinite_height = true;
        }
        let child_is_stretched = align_self == AlignSelf::STRETCH && raw_size.height.is_auto();

        let margin_h = child_margin.horizontal_axis_sum();
        let margin_v = child_margin.vertical_axis_sum();

        // Cross-axis context (matches `compute_child_cross_context`).
        let cross_axis_available_space = match avail_h {
            AvailableSpace::Definite(val) => AvailableSpace::Definite(
                (cross_axis_parent_size.unwrap_or(val) - margin_v)
                    .max(0.0)
                    .maybe_clamp(child_min.height, child_max.height),
            ),
            AvailableSpace::MinContent => match child_min.height {
                Some(min) => AvailableSpace::Definite(min),
                None => AvailableSpace::MinContent,
            },
            AvailableSpace::MaxContent => match child_max.height {
                Some(max) => AvailableSpace::Definite(max),
                None => AvailableSpace::MaxContent,
            },
        };
        let mut ckd_h = style_size.height.maybe_clamp(child_min.height, child_max.height);
        if align_self == AlignSelf::STRETCH && ckd_h.is_none() && (cross_axis_parent_size.is_some() || stretch_in_unknown_cross) {
            ckd_h = cross_axis_available_space.into_option();
        }
        let child_known_dimensions = Size { width: None, height: ckd_h };

        // Step A / E: determine flex base size (matches `determine_flex_base_size`).
        let mut step_e_min_content: Option<f32> = None;
        let raw_flex_basis =
            if let Some(fb) = flex_basis_resolved.or(style_size.width.filter(|_| flex_basis_style.is_auto())) {
                fb
            } else {
                let main_avail = if avail_w == AvailableSpace::MinContent {
                    AvailableSpace::MinContent
                } else {
                    AvailableSpace::MaxContent
                };
                let child_available_space = Size { width: main_avail, height: cross_axis_available_space };
                if check_dep_height
                    && ckd_h.is_none()
                    && (child_is_stretched || tree.child_is_measure_leaf(child))
                {
                    dep_indefinite_height = true;
                }
                let measured = tree.measure_child_size(
                    child,
                    child_known_dimensions,
                    child_parent_size_step_e,
                    child_available_space,
                    SizingMode::ContentSize,
                    AbsoluteAxis::Horizontal,
                    Line::FALSE,
                );
                if main_avail == AvailableSpace::MinContent {
                    step_e_min_content = Some(measured);
                }
                measured
            };

        // Floor flex_basis by pb_main_1 (`padding.sum + border.sum`).
        let pb_main_1 = child_padding.horizontal_axis_sum() + child_border.horizontal_axis_sum();
        let flex_basis = raw_flex_basis.max(pb_main_1);
        let inner_flex_basis = flex_basis - pb_main_1;
        let pb_axes = (child_padding + child_border).sum_axes();

        // Automatic minimum main size (CSS Flexbox §4.5, matches `flexbox.rs:1717-1788`).
        let style_min_main = child_min.width.or(overflow.x.maybe_into_automatic_min_size());
        let mut item_flags: u8 = 0;
        let resolved_min_main = if let Some(style_min) = style_min_main {
            style_min
        } else {
            let specified_main = style_size.width;
            let upper_bound = specified_main.maybe_min(child_max.width);
            if step_e_min_content.is_none() && upper_bound.is_some_and(|u| u <= flex_basis) {
                item_flags |= ROW_FLAG_LAZY_MIN_MAIN;
                upper_bound.unwrap()
            } else {
                let min_content_main = step_e_min_content.unwrap_or_else(|| {
                    let child_available_space =
                        Size { width: AvailableSpace::MinContent, height: cross_axis_available_space };
                    if check_dep_height
                        && ckd_h.is_none()
                        && (child_is_stretched || tree.child_is_measure_leaf(child))
                    {
                        dep_indefinite_height = true;
                    }
                    tree.measure_child_size(
                        child,
                        child_known_dimensions,
                        child_parent_size_step_e,
                        child_available_space,
                        SizingMode::ContentSize,
                        AbsoluteAxis::Horizontal,
                        Line::FALSE,
                    )
                });
                min_content_main.maybe_min(specified_main).maybe_min(child_max.width).max(pb_axes.width)
            }
        };

        let hypothetical_inner_min_main = if (item_flags & ROW_FLAG_LAZY_MIN_MAIN) != 0 {
            pb_axes.width.maybe_max(child_min.width)
        } else {
            resolved_min_main.maybe_max(child_min.width).max(pb_axes.width)
        };
        let hypo_inner_w = flex_basis.maybe_clamp(Some(hypothetical_inner_min_main), child_max.width);
        let hypo_outer_w = hypo_inner_w + margin_h;

        let is_stretched = align_self == AlignSelf::STRETCH && raw_size.height.is_auto();
        if is_stretched {
            item_flags |= ROW_FLAG_IS_STRETCHED;
        }
        if is_stretched || style_size.height.is_some() {
            item_flags |= ROW_FLAG_HEIGHT_DEFINITE;
        }

        tree.flex_scratch_mut().unwrap().row_items.push(FastRowItem {
            padding: child_padding,
            border: child_border,
            margin: child_margin,
            min_w: child_min.width,
            max_w: child_max.width,
            min_h: child_min.height,
            max_h: child_max.height,
            stretched_max_h,
            size_h: style_size.height,
            flex_basis,
            inner_flex_basis,
            flex_grow,
            flex_shrink,
            resolved_min_main,
            hypo_inner_w,
            hypo_outer_w,
            target_w: 0.0,
            outer_target_w: 0.0,
            target_h: 0.0,
            violation: 0.0,
            align_self,
            overflow,
            flags: item_flags,
        });
    }

    // Step 2: Determine container main size (width) (matches `flexbox.rs:681-708, 931-941, 2051-2353`).
    let total_main_axis_gap = sum_axis_gaps(gap.width, child_count);
    let (outer_main, inner_main) = if let Some(known_w) = known_dimensions.width {
        let outer = known_w.max(main_pb);
        let inner = f32_max(outer - main_pb, 0.0);
        (outer, inner)
    } else {
        let items = &tree.flex_scratch_mut().unwrap().row_items[item_base..item_base + child_count];
        let mut total_target_size: f32 = 0.0;
        for item in items.iter() {
            let pb_main_2 = (item.padding + item.border).horizontal_axis_sum();
            total_target_size += (item.flex_basis.maybe_min(item.max_w).maybe_max(item.min_w)
                + item.margin.horizontal_axis_sum())
            .max(pb_main_2);
        }
        let raw_outer = (total_target_size + total_main_axis_gap) + main_pb;
        let outer = raw_outer.maybe_clamp(min_size.width, max_size.width).max(main_pb);
        let inner = f32_max(outer - main_pb, 0.0);
        (outer, inner)
    };
    node_inner_size.width = Some(inner_main);

    if run_mode == RunMode::ComputeSize && inputs.axis == RequestedAxis::Horizontal {
        #[cfg(test)]
        record_row_hit();
        return Some(LayoutOutput::from_outer_size(Size { width: outer_main, height: 0.0 }));
    }

    // Step 3: Resolve flexible lengths (exact parity with `flexbox.rs:2368-2578`).
    let (growing, shrinking, exactly_sized) = {
        let items = &mut tree.flex_scratch_mut().unwrap().row_items[item_base..item_base + child_count];
        let total_hypo_outer_main: f32 = items.iter().map(|c| c.hypo_outer_w).sum();
        let used_flex_factor = total_main_axis_gap + total_hypo_outer_main;
        let growing = used_flex_factor < inner_main;
        let shrinking = used_flex_factor > inner_main;
        let exactly_sized = !growing & !shrinking;

        for item in items.iter_mut() {
            let inner_target = item.hypo_inner_w;
            item.target_w = inner_target;
            if exactly_sized
                || (item.flex_grow == 0.0 && item.flex_shrink == 0.0)
                || (growing && item.flex_basis > item.hypo_inner_w)
                || (shrinking && item.flex_basis < item.hypo_inner_w)
            {
                item.flags |= ROW_FLAG_FROZEN;
                item.outer_target_w = inner_target + item.margin.horizontal_axis_sum();
            }
        }
        (growing, shrinking, exactly_sized)
    };

    if !exactly_sized {
        let initial_free_space = {
            let items = &tree.flex_scratch_mut().unwrap().row_items[item_base..item_base + child_count];
            let used_space: f32 = total_main_axis_gap
                + items
                    .iter()
                    .map(|c| {
                        if (c.flags & ROW_FLAG_FROZEN) != 0 {
                            c.outer_target_w
                        } else {
                            c.flex_basis + c.margin.horizontal_axis_sum()
                        }
                    })
                    .sum::<f32>();
            inner_main - used_space
        };

        loop {
            let all_frozen = {
                let items = &mut tree.flex_scratch_mut().unwrap().row_items[item_base..item_base + child_count];
                let mut all_frozen = true;
                let mut items_space: f32 = 0.0;
                let mut sum_flex_grow: f32 = 0.0;
                let mut sum_flex_shrink: f32 = 0.0;
                for item in items.iter() {
                    if (item.flags & ROW_FLAG_FROZEN) != 0 {
                        items_space += item.outer_target_w;
                    } else {
                        all_frozen = false;
                        items_space += item.flex_basis + item.margin.horizontal_axis_sum();
                        sum_flex_grow += item.flex_grow;
                        sum_flex_shrink += item.flex_shrink;
                    }
                }
                if !all_frozen {
                    let used_space = total_main_axis_gap + items_space;
                    let free_space = if growing && sum_flex_grow < 1.0 {
                        (initial_free_space * sum_flex_grow - total_main_axis_gap).min(inner_main - used_space)
                    } else if shrinking && sum_flex_shrink < 1.0 {
                        (initial_free_space * sum_flex_shrink - total_main_axis_gap).max(inner_main - used_space)
                    } else {
                        inner_main - used_space
                    };

                    if free_space.is_normal() {
                        if growing && sum_flex_grow > 0.0 {
                            for item in items.iter_mut().filter(|c| (c.flags & ROW_FLAG_FROZEN) == 0) {
                                item.target_w = item.flex_basis + free_space * (item.flex_grow / sum_flex_grow);
                            }
                        } else if shrinking && sum_flex_shrink > 0.0 {
                            let sum_scaled_shrink: f32 = items
                                .iter()
                                .filter(|c| (c.flags & ROW_FLAG_FROZEN) == 0)
                                .map(|c| c.inner_flex_basis * c.flex_shrink)
                                .sum();
                            if sum_scaled_shrink > 0.0 {
                                for item in items.iter_mut().filter(|c| (c.flags & ROW_FLAG_FROZEN) == 0) {
                                    let scaled_shrink = item.inner_flex_basis * item.flex_shrink;
                                    item.target_w =
                                        item.flex_basis + free_space * (scaled_shrink / sum_scaled_shrink);
                                }
                            }
                        }
                    }
                }
                all_frozen
            };
            if all_frozen {
                break;
            }

            let mut total_violation: f32 = 0.0;
            for idx in 0..child_count {
                let (clamped_by_max, resolved_min_main) = {
                    let scratch = tree.flex_scratch_mut().unwrap();
                    let item = &mut scratch.row_items[item_base + idx];
                    if (item.flags & ROW_FLAG_FROZEN) != 0 {
                        continue;
                    }
                    let clamped_by_max = item.target_w.maybe_min(item.max_w);
                    if (item.flags & ROW_FLAG_LAZY_MIN_MAIN) != 0 {
                        let upper_bound = item.resolved_min_main;
                        #[allow(clippy::neg_cmp_op_on_partial_ord)]
                        if !(clamped_by_max >= upper_bound) {
                            let item_copy = *item;
                            let child = scratch.child_ids[id_base + idx];
                            if check_dep_height
                                && item_copy.size_h.is_none()
                                && ((item_copy.flags & ROW_FLAG_IS_STRETCHED) != 0 || tree.child_is_measure_leaf(child))
                            {
                                dep_indefinite_height = true;
                            }
                            let min = resolve_lazy_min_main_row(
                                tree,
                                child,
                                &item_copy,
                                cross_axis_parent_size,
                                avail_h,
                                pct_w,
                                stretch_in_unknown_cross,
                            );
                            let item = &mut tree.flex_scratch_mut().unwrap().row_items[item_base + idx];
                            item.resolved_min_main = min;
                            item.flags &= !ROW_FLAG_LAZY_MIN_MAIN;
                            (clamped_by_max, min)
                        } else {
                            (clamped_by_max, (item.padding + item.border).horizontal_axis_sum())
                        }
                    } else {
                        (clamped_by_max, item.resolved_min_main)
                    }
                };
                let item = &mut tree.flex_scratch_mut().unwrap().row_items[item_base + idx];
                let clamped = clamped_by_max.max(resolved_min_main).max(0.0);
                item.violation = clamped - item.target_w;
                item.target_w = clamped;
                item.outer_target_w = clamped + item.margin.horizontal_axis_sum();
                total_violation += item.violation;
            }

            let items = &mut tree.flex_scratch_mut().unwrap().row_items[item_base..item_base + child_count];
            for item in items.iter_mut().filter(|c| (c.flags & ROW_FLAG_FROZEN) == 0) {
                let freeze = match total_violation {
                    v if v > 0.0 => item.violation > 0.0,
                    v if v < 0.0 => item.violation < 0.0,
                    _ => true,
                };
                if freeze {
                    item.flags |= ROW_FLAG_FROZEN;
                }
            }
        }
    }

    // Step 4: Hypothetical cross size + line cross size + align-content: stretch + used cross size
    // (exact parity with `flexbox.rs:2587-2976`).
    let line_cross_size_is_known = known_dimensions.height.is_some();
    let mut max_hypo_outer_h: f32 = 0.0;

    for idx in 0..child_count {
        let (child, flags, padding_c, border_c, margin_c, min_h, max_h, size_h, target_w) = {
            let scratch = tree.flex_scratch_mut().unwrap();
            let item = &scratch.row_items[item_base + idx];
            (
                scratch.child_ids[id_base + idx],
                item.flags,
                item.padding,
                item.border,
                item.margin,
                item.min_h,
                item.max_h,
                item.size_h,
                item.target_w,
            )
        };
        let pb_cross = (padding_c + border_c).vertical_axis_sum();
        if line_cross_size_is_known && (flags & ROW_FLAG_IS_STRETCHED) != 0 {
            continue;
        }
        let margin_h = margin_c.horizontal_axis_sum();
        let margin_v = margin_c.vertical_axis_sum();
        let child_available_main = (outer_main - margin_h).max(0.0).into();
        let child_cross = size_h.maybe_clamp(min_h, max_h).maybe_max(pb_cross);
        let child_available_cross = avail_h
            .map_definite_value(|val| (val - margin_v).max(0.0))
            .maybe_clamp(min_h, max_h)
            .maybe_max(pb_cross);

        let child_inner_cross = child_cross.unwrap_or_else(|| {
            if check_dep_height && tree.child_is_measure_leaf(child) {
                dep_indefinite_height = true;
            }
            let is_stretched = (flags & ROW_FLAG_IS_STRETCHED) != 0;
            let can_speculate = run_mode == RunMode::PerformLayout
                && (!is_stretched || (child_count == 1 && known_dimensions.height.is_none()))
                && min_h.is_none()
                && max_h.is_none()
                && tree.allow_speculative_layout()
                && tree.can_speculate_child(child);
            let out = tree.compute_child_layout(
                child,
                LayoutInput {
                    run_mode: if can_speculate { RunMode::PerformLayout } else { RunMode::ComputeSize },
                    sizing_mode: SizingMode::ContentSize,
                    axis: if can_speculate { RequestedAxis::Both } else { RequestedAxis::Vertical },
                    known_dimensions: Size { width: Some(target_w), height: child_cross },
                    known_dimensions_are_definite: Size {
                        width: true,
                        height: (flags & ROW_FLAG_HEIGHT_DEFINITE) != 0,
                    },
                    parent_size: node_inner_size,
                    available_space: Size { width: child_available_main, height: child_available_cross },
                    vertical_margins_are_collapsible: Line::FALSE,
                },
            );
            if check_dep_height && out.depended_on_indefinite_height {
                dep_indefinite_height = true;
            }
            out.size.height.maybe_clamp(min_h, max_h).max(pb_cross)
        });
        tree.flex_scratch_mut().unwrap().row_items[item_base + idx].target_h = child_inner_cross;
        max_hypo_outer_h = max_hypo_outer_h.max(child_inner_cross + margin_v);
    }

    let mut line_cross_size = if known_dimensions.height.is_some() {
        known_dimensions
            .height
            .maybe_clamp(min_size.height, max_size.height)
            .maybe_sub(cross_pb)
            .maybe_max(0.0)
            .unwrap_or(0.0)
    } else {
        max_hypo_outer_h.maybe_clamp(min_size.height.maybe_sub(cross_pb), max_size.height.maybe_sub(cross_pb))
    };

    if align_content == AlignContent::STRETCH {
        let container_min_inner_cross = known_dimensions
            .height
            .or(min_size.height)
            .maybe_clamp(min_size.height, max_size.height)
            .maybe_sub(cross_pb)
            .maybe_max(0.0)
            .unwrap_or(0.0);
        let lines_total_cross = line_cross_size + 0.0;
        if lines_total_cross < container_min_inner_cross {
            let remaining = container_min_inner_cross - lines_total_cross;
            line_cross_size += remaining / 1.0;
        }
    }

    {
        let items = &mut tree.flex_scratch_mut().unwrap().row_items[item_base..item_base + child_count];
        for item in items.iter_mut() {
            if (item.flags & ROW_FLAG_IS_STRETCHED) != 0 {
                let pb_cross = (item.padding + item.border).vertical_axis_sum();
                let margin_v = item.margin.vertical_axis_sum();
                item.target_h =
                    (line_cross_size - margin_v).max(0.0).maybe_clamp(item.min_h, item.stretched_max_h).max(pb_cross);
            }
        }
    }

    let outer_cross = known_dimensions
        .height
        .unwrap_or(line_cross_size + 0.0 + cross_pb)
        .maybe_clamp(min_size.height, max_size.height)
        .max(cross_pb);
    let inner_cross = f32_max(outer_cross - cross_pb, 0.0);
    let container_size = Size { width: outer_main, height: outer_cross };

    if run_mode == RunMode::ComputeSize {
        #[cfg(test)]
        record_row_hit();
        return Some(LayoutOutput::from_outer_size(container_size));
    }

    // Step 5: Main & cross alignment + final layout pass (exact parity with `flexbox.rs:2989-3537`).
    let used_space: f32 = {
        let items = &tree.flex_scratch_mut().unwrap().row_items[item_base..item_base + child_count];
        total_main_axis_gap + items.iter().map(|c| c.outer_target_w).sum::<f32>()
    };
    let main_free_space = inner_main - used_space;
    let justify_mode = apply_alignment_fallback(main_free_space, child_count, justify_content);
    let offset_main_first =
        compute_alignment_offset(main_free_space, child_count, gap.width, justify_mode, false, true);
    let offset_main_rest =
        compute_alignment_offset(main_free_space, child_count, gap.width, justify_mode, false, false);

    let cross_free_space = inner_cross - line_cross_size - 0.0;
    let align_content_mode = apply_alignment_fallback(cross_free_space, 1, align_content);
    let line_offset_cross = compute_alignment_offset(cross_free_space, 1, gap.height, align_content_mode, false, true);

    #[cfg(feature = "content_size")]
    let needs_overflow = tree.needs_scrollable_overflow(node);
    #[cfg(feature = "content_size")]
    let overflow_container = ScrollableOverflowContainer {
        parent_is_scroll_container: is_scroll_container,
        parent_size: container_size - border.sum_axes() - Size::ZERO,
        reversed: Point { x: is_rtl, y: false },
        padding: padding_for_overflow,
    };
    #[cfg(feature = "content_size")]
    let mut overflow_rect = Rect::ZERO;

    let total_offset_cross = content_box_inset.top;
    let mut total_offset_main = if is_rtl { container_size.width - content_box_inset.right } else { content_box_inset.left };
    let mut first_vertical_baseline: Option<f32> = None;
    let mut candidates = OofCandidates::NONE;

    for idx in 0..child_count {
        let (child, item_padding, item_border, item_margin, target_w, target_h, align_self, overflow, flags) = {
            let scratch = tree.flex_scratch_mut().unwrap();
            let item = &scratch.row_items[item_base + idx];
            (
                scratch.child_ids[id_base + idx],
                item.padding,
                item.border,
                item.margin,
                item.target_w,
                item.target_h,
                item.align_self,
                item.overflow,
                item.flags,
            )
        };
        let offset_main_item = if idx == 0 { offset_main_first } else { offset_main_rest };
        let free_cross = line_cross_size - (target_h + item_margin.vertical_axis_sum());
        let offset_cross_item = align_cross_nowrap(align_self, free_cross, false);

        let mut layout_output = tree.compute_child_layout(
            child,
            LayoutInput {
                run_mode: RunMode::PerformLayout,
                sizing_mode: SizingMode::ContentSize,
                axis: RequestedAxis::Both,
                known_dimensions: Size { width: Some(target_w), height: Some(target_h) },
                known_dimensions_are_definite: Size {
                    width: true,
                    height: (flags & ROW_FLAG_HEIGHT_DEFINITE) != 0,
                },
                parent_size: node_inner_size,
                available_space: (container_size - item_margin.sum_axes()).map(|s| s.max(0.0).into()),
                vertical_margins_are_collapsible: Line::FALSE,
            },
        );
        let size = layout_output.size;
        if check_dep_height && layout_output.depended_on_indefinite_height {
            dep_indefinite_height = true;
        }
        #[cfg(feature = "content_size")]
        let scrollable_overflow_rect = layout_output.scrollable_overflow_rect;

        // Exact f32 association matching `calculate_flex_item` (`flexbox.rs:3541-3551`).
        let offset_main = if is_rtl {
            total_offset_main - offset_main_item - item_margin.right - 0.0 - size.width
        } else {
            total_offset_main + offset_main_item + item_margin.left + 0.0
        };
        let offset_cross = total_offset_cross + offset_cross_item + line_offset_cross + item_margin.top + 0.0;
        let location = Point { x: offset_main, y: offset_cross };

        if idx == 0 {
            let inner_baseline = child_first_baseline(layout_output.baselines.first, size.height, overflow.y)
                .unwrap_or(size.height);
            let baseline_offset_cross = total_offset_cross + offset_cross_item + line_offset_cross + item_margin.top;
            first_vertical_baseline = Some(baseline_offset_cross + inner_baseline);
        }

        tree.set_unrounded_layout(
            child,
            &Layout {
                order: idx as u32,
                size,
                #[cfg(feature = "content_size")]
                scrollable_overflow_rect,
                scrollbar_size: Size::ZERO,
                location,
                padding: item_padding,
                border: item_border,
                margin: item_margin,
            },
        );

        let mut child_oof = layout_output.oof_candidates.take();
        if !child_oof.is_empty() {
            child_oof.translate(location);
            candidates.append(&mut child_oof);
        }

        // Exact f32 association matching `flexbox.rs:3597-3601`.
        if is_rtl {
            total_offset_main -= offset_main_item + item_margin.horizontal_axis_sum() + size.width;
        } else {
            total_offset_main += offset_main_item + item_margin.horizontal_axis_sum() + size.width;
        }

        #[cfg(feature = "content_size")]
        if needs_overflow {
            let contribution_location =
                Point { x: location.x - padding_box_inset.left, y: location.y - padding_box_inset.top };
            let contribution = compute_scrollable_overflow_contribution(
                contribution_location,
                size,
                scrollable_overflow_rect.rect(),
                item_border,
                overflow,
                Contain::NONE,
                &overflow_container,
                item_margin,
            );
            overflow_rect = overflow_rect.union(contribution);
        }
    }

    #[cfg(feature = "content_size")]
    if needs_overflow && is_rtl {
        let client_width = (container_size.width - border.horizontal_axis_sum() - 0.0).max(0.0);
        overflow_rect = overflow_rect.union(Rect { right: client_width, ..Rect::ZERO });
    }

    #[cfg(feature = "content_size")]
    if needs_overflow && is_scroll_container {
        let client_width = (container_size.width - border.horizontal_axis_sum() - 0.0).max(0.0);
        overflow_rect = overflow_rect.union(Rect {
            left: if is_rtl {
                (client_width - (content_box_inset.left - border.left - 0.0)).min(0.0)
            } else {
                0.0
            },
            right: if is_rtl { client_width } else { content_box_inset.right - border.right - 0.0 },
            top: 0.0,
            bottom: content_box_inset.bottom - border.bottom - 0.0,
        });
    }

    if check_dep_height && !dep_indefinite_height {
        let recomputed = Some(outer_cross)
            .maybe_clamp(min_size.height, max_size.height)
            .maybe_sub(cross_pb)
            .maybe_max(0.0)
            .unwrap_or(0.0);
        if recomputed.to_bits() != line_cross_size.to_bits() {
            dep_indefinite_height = true;
        }
    }

    let mut output = LayoutOutput::from_sizes_and_baselines(
        container_size,
        {
            #[cfg(feature = "content_size")]
            {
                if needs_overflow {
                    finalize_scrollable_overflow(
                        overflow_rect,
                        container_size - border.sum_axes() - Size::ZERO,
                        Point { x: is_rtl, y: false },
                        is_scroll_container,
                    )
                } else {
                    crate::tree::ScrollableOverflow::ZERO
                }
            }
            #[cfg(not(feature = "content_size"))]
            {
                crate::tree::ScrollableOverflow::ZERO
            }
        },
        Baselines::from_first(first_vertical_baseline),
    );
    output.oof_candidates = candidates;
    output.oof_positioning_area = Some(OofPositioningArea {
        size: container_size - padding_box_inset.sum_axes(),
        offset: Point { x: padding_box_inset.left, y: padding_box_inset.top },
    });
    output.depended_on_indefinite_height = check_dep_height && dep_indefinite_height;

    #[cfg(test)]
    record_row_hit();

    Some(output)
}

/// Lazily resolve a column item's automatic minimum main size when a shrink step pushes its
/// clamped target below the deferred upper bound (matches `flexbox::resolve_automatic_minimum_main_size`).
#[cold]
#[inline(never)]
fn resolve_lazy_min_main_col(
    tree: &mut impl LayoutFlexboxContainer,
    child: NodeId,
    item: &FastColItem,
    flex: &FastColFlex,
    cross_axis_parent_size: Option<f32>,
    avail_w: AvailableSpace,
    stretch_in_unknown_cross: bool,
) -> f32 {
    let margin_h = item.margin.horizontal_axis_sum();
    let cross_axis_available_space = match avail_w {
        AvailableSpace::Definite(val) => AvailableSpace::Definite(
            (cross_axis_parent_size.unwrap_or(val) - margin_h).max(0.0).maybe_clamp(flex.min_w, flex.max_w),
        ),
        AvailableSpace::MinContent => match flex.min_w {
            Some(min) => AvailableSpace::Definite(min),
            None => AvailableSpace::MinContent,
        },
        AvailableSpace::MaxContent => match flex.max_w {
            Some(max) => AvailableSpace::Definite(max),
            None => AvailableSpace::MaxContent,
        },
    };
    let mut ckd_w = flex.size_w.maybe_clamp(flex.min_w, flex.max_w);
    if item.align_self == AlignSelf::STRETCH && ckd_w.is_none() && (cross_axis_parent_size.is_some() || stretch_in_unknown_cross) {
        ckd_w = cross_axis_available_space.into_option();
    }
    let child_known_dimensions = Size { width: ckd_w, height: None };
    let child_parent_size = Size { width: cross_axis_parent_size, height: None };
    let child_available_space = Size { width: cross_axis_available_space, height: AvailableSpace::MinContent };

    let min_content_main = tree.measure_child_size(
        child,
        child_known_dimensions,
        child_parent_size,
        child_available_space,
        SizingMode::ContentSize,
        AbsoluteAxis::Vertical,
        Line::FALSE,
    );
    let pb_main_2 = (item.padding + item.border).vertical_axis_sum();
    min_content_main.maybe_min(flex.size_h).maybe_min(flex.max_h).max(pb_main_2)
}

/// Fast path for simple single-line column containers (`FlexDirection::Column`, `nowrap`),
/// supporting both known and unknown container width, LTR/RTL, and full flexible length resolution.
///
/// - On `RunMode::ComputeSize` + `RequestedAxis::Vertical`: streams children in O(1) memory without
///   writing to `col_items`.
/// - On `RunMode::PerformLayout` or `ComputeSize` requesting horizontal/both axes: uses pass-scoped
///   [`super::flexbox::FlexScratch::col_items`] (60 B per item) and only populates `col_flex` when
///   flexing, unknown container width, or cross probing is needed.
#[inline(never)]
fn try_compute_simple_column(
    tree: &mut impl LayoutFlexboxContainer,
    node: NodeId,
    inputs: LayoutInput,
    resolved: &ResolvedContainerBox,
) -> Option<LayoutOutput> {
    let child_count = tree.child_count(node);
    if child_count == 0 {
        return None;
    }

    let (id_base, item_base, flex_base) = {
        let scratch = tree.flex_scratch_mut()?;
        (scratch.child_ids.len(), scratch.col_items.len(), scratch.col_flex.len())
    };
    let result =
        try_compute_simple_column_body(tree, node, inputs, resolved, child_count, id_base, item_base, flex_base);
    if let Some(scratch) = tree.flex_scratch_mut() {
        scratch.child_ids.truncate(id_base);
        scratch.col_items.truncate(item_base);
        scratch.col_flex.truncate(flex_base);
    }
    result
}

#[allow(clippy::too_many_arguments)]
fn try_compute_simple_column_body(
    tree: &mut impl LayoutFlexboxContainer,
    node: NodeId,
    inputs: LayoutInput,
    resolved: &ResolvedContainerBox,
    child_count: usize,
    id_base: usize,
    item_base: usize,
    flex_base: usize,
) -> Option<LayoutOutput> {
    let LayoutInput { known_dimensions, available_space: outer_available_space, run_mode, .. } = inputs;

    // Extract container direction, alignment, and gap before pre-scanning children.
    let (layout_direction, align_items, align_content, justify_content, gap) = {
        let style = tree.get_flexbox_container_style(node);
        let layout_direction = style.direction();
        let align_items = resolve_normal_alignment(style.align_items());
        let align_content = match style.align_content() {
            AlignContent { keyword: AlignContentKeyword::Normal, .. } => AlignContent::STRETCH,
            ac => ac,
        };
        let justify_content = match style.justify_content() {
            JustifyContent { keyword: AlignContentKeyword::Normal, .. } => JustifyContent::FLEX_START,
            jc => jc,
        };
        let gap = style.resolved_gap(Size::NONE, |_, _| 0.0);
        (layout_direction, align_items, align_content, justify_content, gap)
    };
    let is_rtl = layout_direction.is_rtl();

    let padding = resolved.padding;
    let border = resolved.border;
    let mut content_box_inset = padding + border;
    content_box_inset.bottom += 0.0;
    if is_rtl {
        content_box_inset.left += 0.0;
    } else {
        content_box_inset.right += 0.0;
    }
    let padding_box_inset = border + Rect::ZERO;
    #[cfg(feature = "content_size")]
    let padding_for_overflow = Rect {
        left: content_box_inset.left - border.left,
        right: content_box_inset.right - border.right,
        top: content_box_inset.top - border.top,
        bottom: content_box_inset.bottom - border.bottom,
    };
    #[cfg(feature = "content_size")]
    let is_scroll_container = resolved.style_flags.contains(StyleFlags::IS_SCROLL_CONTAINER);

    let min_size = resolved.min_size;
    let max_size = resolved.max_size;
    let main_pb = content_box_inset.main_axis_sum_const::<false>();
    let cross_pb = content_box_inset.cross_axis_sum_const::<false>();

    let mut node_inner_size = known_dimensions.maybe_sub(content_box_inset.sum_axes());
    let known_main_size_is_definite = inputs.known_dimensions_are_definite.height;
    let has_definite_main_size = known_main_size_is_definite && known_dimensions.height.is_some();
    let known_cross_size_is_definite = inputs.known_dimensions_are_definite.width;
    let can_reuse_child_max = known_cross_size_is_definite || node_inner_size.width.is_none();

    let pct_w = if known_cross_size_is_definite { node_inner_size.width } else { None };
    let pct_h = if known_main_size_is_definite { node_inner_size.height } else { None };
    let pct_size = Size { width: pct_w, height: pct_h };

    // Pre-scan children once for `SIMPLE_FLEX_ITEM` before issuing any child layout calls.
    // Also detect whether this column is a non-flexing known-width column without auto-width
    // non-stretched children (`simple_known_col`), which skips `col_flex` and Steps 3-5 entirely.
    let pushed = tree.push_child_ids_to_scratch(node);
    debug_assert_eq!(pushed, child_count);
    let known_w_is_some = known_dimensions.width.is_some();
    let mut any_flexible = false;
    let mut any_cross_probe = false;
    for idx in 0..child_count {
        let child = tree.flex_scratch_mut().unwrap().child_ids[id_base + idx];
        let cs = tree.get_flexbox_child_style(child);
        if !cs.style_flags().contains(StyleFlags::SIMPLE_FLEX_ITEM) {
            return None;
        }
        if cs.flex_grow() != 0.0 || cs.flex_shrink() != 0.0 {
            any_flexible = true;
        }
        if known_w_is_some && !any_cross_probe {
            let align_s = resolve_normal_alignment(cs.align_self().unwrap_or(align_items));
            let w = cs.size().width;
            let is_stretched = align_s == AlignSelf::STRETCH && w.is_auto();
            if !is_stretched && (w.is_auto() || !known_cross_size_is_definite) {
                any_cross_probe = true;
            }
        }
    }
    let simple_known_col = known_w_is_some && !any_flexible && !any_cross_probe;

    let precomputed_line_cross = if simple_known_col {
        let mut lcs = known_dimensions
            .width
            .maybe_clamp(min_size.width, max_size.width)
            .maybe_sub(cross_pb)
            .maybe_max(0.0)
            .unwrap_or(0.0);
        if align_content == AlignContent::STRETCH {
            let container_min_inner_cross = known_dimensions
                .width
                .or(min_size.width)
                .maybe_clamp(min_size.width, max_size.width)
                .maybe_sub(cross_pb)
                .maybe_max(0.0)
                .unwrap_or(0.0);
            let lines_total_cross = lcs + 0.0;
            if lines_total_cross < container_min_inner_cross {
                let remaining = container_min_inner_cross - lines_total_cross;
                lcs += remaining / 1.0;
            }
        }
        lcs
    } else {
        0.0
    };

    let cross_axis_parent_size = node_inner_size.width;
    let stretch_in_unknown_cross = tree.stretch_in_unknown_cross(node);
    let child_parent_size_step_e = Size { width: cross_axis_parent_size, height: None };

    let avail_w = match known_dimensions.width {
        Some(node_w) => AvailableSpace::Definite((node_w - cross_pb).max(0.0)),
        None => outer_available_space.width.maybe_sub(cross_pb).maybe_max(0.0),
    };
    let avail_h = match known_dimensions.height {
        Some(node_h) => AvailableSpace::Definite((node_h - main_pb).max(0.0)),
        None => outer_available_space.height.maybe_sub(main_pb).maybe_max(0.0),
    };

    // Vertical-only `ComputeSize` completes before flexing or cross sizing, so it streams without
    // populating `col_items`.
    let need_items_buf = !(run_mode == RunMode::ComputeSize && inputs.axis == RequestedAxis::Vertical);
    if need_items_buf {
        let scratch = tree.flex_scratch_mut().unwrap();
        scratch.col_items.reserve(child_count);
        if !simple_known_col {
            scratch.col_flex.reserve(child_count);
        }
    }

    let mut total_col_main_length: f32 = 0.0;
    let mut total_hypothetical_outer_main: f32 = 0.0;

    let orig_height_is_indefinite =
        resolved.orig_known_dimensions.height.is_none() || !inputs.known_dimensions_are_definite.height;
    let check_dep_height = run_mode == RunMode::PerformLayout && orig_height_is_indefinite;
    let mut dep_indefinite_height = check_dep_height
        && (inputs.available_space.height == AvailableSpace::MinContent
            || !resolved.style_flags.contains(StyleFlags::NO_PERCENT_HEIGHT)
            || min_size.height.is_some()
            || max_size.height.is_some()
            || (inputs.sizing_mode == SizingMode::InherentSize && known_dimensions.height.is_some()));

    // Pass 1: Step E main sizing + hypothetical main size.
    for idx in 0..child_count {
        let child = tree.flex_scratch_mut().unwrap().child_ids[id_base + idx];
        let child_style = tree.get_flexbox_child_style(child);

        let child_flags = child_style.style_flags();
        let child_padding = child_style.resolved_padding(node_inner_size.width, |_, _| 0.0);
        let child_border = child_style.resolved_border(node_inner_size.width, |_, _| 0.0);
        let child_margin = child_style.resolved_margin(node_inner_size.width, |_, _| 0.0);
        let box_sizing_adj = if child_style.box_sizing() == crate::BoxSizing::ContentBox {
            (child_padding + child_border).sum_axes()
        } else {
            Size::ZERO
        };
        let raw_size = child_style.size();
        let style_size = raw_size.maybe_resolve(pct_size, |_, _| 0.0).maybe_add(box_sizing_adj);
        let child_min = child_style.min_size().maybe_resolve(pct_size, |_, _| 0.0).maybe_add(box_sizing_adj);
        let child_max = child_style.max_size().maybe_resolve(pct_size, |_, _| 0.0).maybe_add(box_sizing_adj);
        let flex_grow = child_style.flex_grow();
        let flex_shrink = child_style.flex_shrink();
        let flex_basis_style = child_style.flex_basis();
        let flex_basis_resolved = flex_basis_style.maybe_resolve(pct_h, |_, _| 0.0).maybe_add(box_sizing_adj.height);
        let overflow = child_style.overflow();
        let align_self = resolve_normal_alignment(child_style.align_self().unwrap_or(align_items))
            .resolve_self_relative(child_style.direction(), layout_direction, true);
        let stretched_max_w = if can_reuse_child_max {
            child_max.width
        } else {
            child_style
                .max_size()
                .width
                .maybe_resolve(node_inner_size.width, |_, _| 0.0)
                .maybe_add(box_sizing_adj.width)
        };
        drop(child_style);

        if check_dep_height
            && !dep_indefinite_height
            && (!child_flags.contains(StyleFlags::NO_PERCENT_HEIGHT)
                || !matches!(
                    flex_basis_style.into_raw().tag(),
                    crate::CompactLength::LENGTH_TAG | crate::CompactLength::AUTO_TAG
                )
                || child_margin.top < 0.0
                || child_margin.bottom < 0.0)
        {
            dep_indefinite_height = true;
        }

        let margin_h = child_margin.horizontal_axis_sum();
        let margin_v = child_margin.vertical_axis_sum();
        let is_stretched = align_self == AlignSelf::STRETCH && raw_size.width.is_auto();

        // Cross-axis context for Step E (matches `compute_child_cross_context`).
        let cross_axis_available_space = match avail_w {
            AvailableSpace::Definite(val) => AvailableSpace::Definite(
                (cross_axis_parent_size.unwrap_or(val) - margin_h)
                    .max(0.0)
                    .maybe_clamp(child_min.width, child_max.width),
            ),
            AvailableSpace::MinContent => match child_min.width {
                Some(min) => AvailableSpace::Definite(min),
                None => AvailableSpace::MinContent,
            },
            AvailableSpace::MaxContent => match child_max.width {
                Some(max) => AvailableSpace::Definite(max),
                None => AvailableSpace::MaxContent,
            },
        };

        let mut ckd_w = style_size.width.maybe_clamp(child_min.width, child_max.width);
        if align_self == AlignSelf::STRETCH && ckd_w.is_none() && (cross_axis_parent_size.is_some() || stretch_in_unknown_cross) {
            ckd_w = cross_axis_available_space.into_option();
        }
        let child_known_dimensions = Size { width: ckd_w, height: None };

        // Step A / E: determine flex base size (matches `determine_flex_base_size`).
        let mut step_e_min_content: Option<f32> = None;
        let flex_basis_is_definite;
        let raw_flex_basis =
            if let Some(fb) = flex_basis_resolved.or(style_size.height.filter(|_| flex_basis_style.is_auto())) {
                flex_basis_is_definite = true;
                fb
            } else {
                flex_basis_is_definite = false;
                let main_avail = if avail_h == AvailableSpace::MinContent {
                    AvailableSpace::MinContent
                } else {
                    AvailableSpace::MaxContent
                };
                let child_available_space = Size { width: cross_axis_available_space, height: main_avail };
                let pb_w = (child_padding + child_border).horizontal_axis_sum();
                let can_speculate = run_mode == RunMode::PerformLayout
                    && (node_inner_size.width.is_some() || !is_stretched)
                    && child_known_dimensions.width.is_some_and(|w| w >= pb_w)
                    && (!has_definite_main_size
                        || (flex_grow == 0.0
                            && (flex_shrink == 0.0
                                || (child_min.height.is_none()
                                    && child_max.height.is_none()
                                    && !overflow.x.is_scroll_container()
                                    && !overflow.y.is_scroll_container()
                                    && tree.block_axis_min_equals_max()))))
                    && tree.allow_speculative_layout()
                    && tree.can_speculate_child(child);
                let measured = if can_speculate {
                    let out = tree.compute_child_layout(
                        child,
                        LayoutInput {
                            run_mode: RunMode::PerformLayout,
                            sizing_mode: SizingMode::ContentSize,
                            axis: RequestedAxis::Both,
                            known_dimensions: child_known_dimensions,
                            known_dimensions_are_definite: Size { width: true, height: true },
                            parent_size: child_parent_size_step_e,
                            available_space: child_available_space,
                            vertical_margins_are_collapsible: Line::FALSE,
                        },
                    );
                    if check_dep_height && out.depended_on_indefinite_height {
                        dep_indefinite_height = true;
                    }
                    out.size.height
                } else {
                    tree.measure_child_size(
                        child,
                        child_known_dimensions,
                        child_parent_size_step_e,
                        child_available_space,
                        SizingMode::ContentSize,
                        AbsoluteAxis::Vertical,
                        Line::FALSE,
                    )
                };
                if main_avail == AvailableSpace::MinContent
                    || (main_avail == AvailableSpace::MaxContent && tree.block_axis_min_equals_max())
                {
                    step_e_min_content = Some(measured);
                }
                measured
            };

        // Floor flex_basis by pb_main_1 (exact order: `padding.sum + border.sum`).
        let pb_main_1 = child_padding.vertical_axis_sum() + child_border.vertical_axis_sum();
        let flex_basis = raw_flex_basis.max(pb_main_1);
        let inner_flex_basis = flex_basis - pb_main_1;

        // `pb_axes = (padding + border).sum_axes()` (distinct from `pb_main_1` by up to 1 ULP).
        let pb_axes = (child_padding + child_border).sum_axes();

        // Automatic minimum main size (CSS Flexbox §4.5, matches `flexbox.rs:1717-1788`).
        let style_min_main = child_min.height.or(overflow.y.maybe_into_automatic_min_size());
        let mut item_flags: u8 = 0;
        let resolved_min_main = if let Some(style_min) = style_min_main {
            style_min
        } else {
            let specified_main = style_size.height;
            let upper_bound = specified_main.maybe_min(child_max.height);
            if step_e_min_content.is_none() && upper_bound.is_some_and(|u| u <= flex_basis) {
                item_flags |= COL_FLAG_LAZY_MIN_MAIN;
                upper_bound.unwrap()
            } else {
                let min_content_main = step_e_min_content.unwrap_or_else(|| {
                    let child_available_space =
                        Size { width: cross_axis_available_space, height: AvailableSpace::MinContent };
                    tree.measure_child_size(
                        child,
                        child_known_dimensions,
                        child_parent_size_step_e,
                        child_available_space,
                        SizingMode::ContentSize,
                        AbsoluteAxis::Vertical,
                        Line::FALSE,
                    )
                });
                min_content_main.maybe_min(specified_main).maybe_min(child_max.height).max(pb_axes.height)
            }
        };

        let hypothetical_inner_min_main = if (item_flags & COL_FLAG_LAZY_MIN_MAIN) != 0 {
            pb_axes.height.maybe_max(child_min.height)
        } else {
            resolved_min_main.maybe_max(child_min.height).max(pb_axes.height)
        };
        let hypo_inner_h = flex_basis.maybe_clamp(Some(hypothetical_inner_min_main), child_max.height);
        let hypo_outer_h = hypo_inner_h + margin_v;

        // `column_item_main_length`: `hypo_inner_h.max(pb_axes.height) + margin_v`.
        total_col_main_length += hypo_inner_h.max(pb_axes.height) + margin_v;
        total_hypothetical_outer_main += hypo_outer_h;

        if need_items_buf {
            if is_stretched {
                item_flags |= COL_FLAG_IS_STRETCHED;
            }
            if has_definite_main_size || flex_basis_is_definite {
                item_flags |= COL_FLAG_HEIGHT_DEFINITE;
            }
            let target_w = if simple_known_col {
                if is_stretched {
                    (precomputed_line_cross - margin_h)
                        .max(0.0)
                        .maybe_clamp(child_min.width, stretched_max_w)
                        .max(pb_axes.width)
                } else {
                    style_size.width.maybe_clamp(child_min.width, child_max.width).maybe_max(pb_axes.width).unwrap()
                }
            } else {
                0.0
            };
            let scratch = tree.flex_scratch_mut().unwrap();
            scratch.col_items.push(FastColItem {
                padding: child_padding,
                border: child_border,
                margin: child_margin,
                target_w,
                target_h: hypo_inner_h,
                align_self,
                overflow,
                flags: item_flags,
            });
            if !simple_known_col {
                scratch.col_flex.push(FastColFlex {
                    min_w: child_min.width,
                    max_w: child_max.width,
                    stretched_max_w,
                    size_w: style_size.width,
                    max_h: child_max.height,
                    size_h: style_size.height,
                    flex_basis,
                    inner_flex_basis,
                    flex_grow,
                    flex_shrink,
                    resolved_min_main,
                    hypo_inner_h,
                    outer_target_h: hypo_outer_h,
                    violation: 0.0,
                });
            }
        }
    }

    // Step 2: Determine container main size (exact sequence of `flexbox.rs:681-701, 931-941, 2235-2332`).
    let total_main_axis_gap = sum_axis_gaps(gap.height, child_count);
    let (outer_main, inner_main) = if let Some(known_h) = known_dimensions.height {
        let outer = known_h.max(main_pb);
        let inner = f32_max(outer - main_pb, 0.0);
        (outer, inner)
    } else {
        let longest_line_length = total_col_main_length + total_main_axis_gap;
        let raw_outer = longest_line_length + main_pb;
        let outer = raw_outer.maybe_clamp(min_size.height, max_size.height).max(main_pb);
        let inner = f32_max(outer - main_pb, 0.0);
        (outer, inner)
    };
    node_inner_size.height = Some(inner_main);

    // Early return for `ComputeSize` when only the main axis (Vertical) was requested
    // (matches `flexbox.rs:759-762`).
    if run_mode == RunMode::ComputeSize && inputs.axis == RequestedAxis::Vertical {
        #[cfg(test)]
        record_col_hit();
        return Some(LayoutOutput::from_outer_size(Size { width: 0.0, height: outer_main }));
    }

    let (line_cross_size, used_space) = if simple_known_col {
        // Every item is non-flexible and `target_w` was already resolved in Pass 1 against
        // `precomputed_line_cross`: skip Steps 3, 4, and the Step 5 sum sweep completely.
        (precomputed_line_cross, total_main_axis_gap + total_hypothetical_outer_main)
    } else {
        // Step 3: Resolve flexible lengths (exact parity with `flexbox.rs:2576-2786`).
        let used_flex_factor = total_main_axis_gap + total_hypothetical_outer_main;
        let growing = used_flex_factor < inner_main;
        let shrinking = used_flex_factor > inner_main;
        let exactly_sized = !growing & !shrinking;

        if any_flexible {
            {
                let scratch = tree.flex_scratch_mut().unwrap();
                let items = &mut scratch.col_items[item_base..item_base + child_count];
                let flexes = &mut scratch.col_flex[flex_base..flex_base + child_count];
                for (item, flex) in items.iter_mut().zip(flexes.iter_mut()) {
                    let inner_target = flex.hypo_inner_h;
                    item.target_h = inner_target;
                    if exactly_sized
                        || (flex.flex_grow == 0.0 && flex.flex_shrink == 0.0)
                        || (growing && flex.flex_basis > flex.hypo_inner_h)
                        || (shrinking && flex.flex_basis < flex.hypo_inner_h)
                    {
                        item.flags |= COL_FLAG_FROZEN;
                        flex.outer_target_h = inner_target + item.margin.vertical_axis_sum();
                    }
                }
            }

            if !exactly_sized {
                let initial_free_space = {
                    let scratch = tree.flex_scratch_mut().unwrap();
                    let items = &scratch.col_items[item_base..item_base + child_count];
                    let flexes = &scratch.col_flex[flex_base..flex_base + child_count];
                    let used: f32 = total_main_axis_gap
                        + items
                            .iter()
                            .zip(flexes.iter())
                            .map(|(c, f)| {
                                if (c.flags & COL_FLAG_FROZEN) != 0 {
                                    f.outer_target_h
                                } else {
                                    f.flex_basis + c.margin.vertical_axis_sum()
                                }
                            })
                            .sum::<f32>();
                    inner_main - used
                };

                loop {
                    let all_frozen = {
                        let scratch = tree.flex_scratch_mut().unwrap();
                        let items = &mut scratch.col_items[item_base..item_base + child_count];
                        let flexes = &mut scratch.col_flex[flex_base..flex_base + child_count];
                        let mut all_frozen = true;
                        let mut items_space: f32 = 0.0;
                        let mut sum_flex_grow: f32 = 0.0;
                        let mut sum_flex_shrink: f32 = 0.0;
                        for (item, flex) in items.iter().zip(flexes.iter()) {
                            if (item.flags & COL_FLAG_FROZEN) != 0 {
                                items_space += flex.outer_target_h;
                            } else {
                                all_frozen = false;
                                items_space += flex.flex_basis + item.margin.vertical_axis_sum();
                                sum_flex_grow += flex.flex_grow;
                                sum_flex_shrink += flex.flex_shrink;
                            }
                        }
                        if !all_frozen {
                            let used = total_main_axis_gap + items_space;
                            let free_space = if growing && sum_flex_grow < 1.0 {
                                (initial_free_space * sum_flex_grow - total_main_axis_gap).min(inner_main - used)
                            } else if shrinking && sum_flex_shrink < 1.0 {
                                (initial_free_space * sum_flex_shrink - total_main_axis_gap).max(inner_main - used)
                            } else {
                                inner_main - used
                            };

                            if free_space.is_normal() {
                                if growing && sum_flex_grow > 0.0 {
                                    for (item, flex) in items.iter_mut().zip(flexes.iter()) {
                                        if (item.flags & COL_FLAG_FROZEN) == 0 {
                                            item.target_h =
                                                flex.flex_basis + free_space * (flex.flex_grow / sum_flex_grow);
                                        }
                                    }
                                } else if shrinking && sum_flex_shrink > 0.0 {
                                    let sum_scaled_shrink: f32 = items
                                        .iter()
                                        .zip(flexes.iter())
                                        .filter(|(c, _)| (c.flags & COL_FLAG_FROZEN) == 0)
                                        .map(|(_, f)| f.inner_flex_basis * f.flex_shrink)
                                        .sum();
                                    if sum_scaled_shrink > 0.0 {
                                        for (item, flex) in items.iter_mut().zip(flexes.iter()) {
                                            if (item.flags & COL_FLAG_FROZEN) == 0 {
                                                let scaled_shrink = flex.inner_flex_basis * flex.flex_shrink;
                                                item.target_h = flex.flex_basis
                                                    + free_space * (scaled_shrink / sum_scaled_shrink);
                                            }
                                        }
                                    }
                                }
                            }
                        }
                        all_frozen
                    };
                    if all_frozen {
                        break;
                    }

                    let mut total_violation: f32 = 0.0;
                    for idx in 0..child_count {
                        let (clamped_by_max, resolved_min_main) = {
                            let scratch = tree.flex_scratch_mut().unwrap();
                            let item = &mut scratch.col_items[item_base + idx];
                            if (item.flags & COL_FLAG_FROZEN) != 0 {
                                continue;
                            }
                            let flex = &mut scratch.col_flex[flex_base + idx];
                            let clamped_by_max = item.target_h.maybe_min(flex.max_h);
                            if (item.flags & COL_FLAG_LAZY_MIN_MAIN) != 0 {
                                let upper_bound = flex.resolved_min_main;
                                #[allow(clippy::neg_cmp_op_on_partial_ord)]
                                if !(clamped_by_max >= upper_bound) {
                                    let item_copy = *item;
                                    let flex_copy = *flex;
                                    let child = scratch.child_ids[id_base + idx];
                                    let min = resolve_lazy_min_main_col(
                                        tree,
                                        child,
                                        &item_copy,
                                        &flex_copy,
                                        cross_axis_parent_size,
                                        avail_w,
                                        stretch_in_unknown_cross,
                                    );
                                    let scratch = tree.flex_scratch_mut().unwrap();
                                    scratch.col_flex[flex_base + idx].resolved_min_main = min;
                                    scratch.col_items[item_base + idx].flags &= !COL_FLAG_LAZY_MIN_MAIN;
                                    (clamped_by_max, min)
                                } else {
                                    (clamped_by_max, (item.padding + item.border).vertical_axis_sum())
                                }
                            } else {
                                (clamped_by_max, flex.resolved_min_main)
                            }
                        };
                        let scratch = tree.flex_scratch_mut().unwrap();
                        let item = &mut scratch.col_items[item_base + idx];
                        let flex = &mut scratch.col_flex[flex_base + idx];
                        let clamped = clamped_by_max.max(resolved_min_main).max(0.0);
                        flex.violation = clamped - item.target_h;
                        item.target_h = clamped;
                        flex.outer_target_h = clamped + item.margin.vertical_axis_sum();
                        total_violation += flex.violation;
                    }

                    let scratch = tree.flex_scratch_mut().unwrap();
                    let items = &mut scratch.col_items[item_base..item_base + child_count];
                    let flexes = &scratch.col_flex[flex_base..flex_base + child_count];
                    for (item, flex) in items.iter_mut().zip(flexes.iter()) {
                        if (item.flags & COL_FLAG_FROZEN) == 0 {
                            let freeze = match total_violation {
                                v if v > 0.0 => flex.violation > 0.0,
                                v if v < 0.0 => flex.violation < 0.0,
                                _ => true,
                            };
                            if freeze {
                                item.flags |= COL_FLAG_FROZEN;
                            }
                        }
                    }
                }
            }
        }

        // Step 4: Hypothetical cross size + line cross size + align-content: stretch + used cross size
        // (exact parity with `flexbox.rs:2806-3208, 3440-3463`).
        let line_cross_size_is_known = known_dimensions.width.is_some();
        let mut max_hypo_outer_w: f32 = 0.0;

        for idx in 0..child_count {
            let (child, flags, padding_c, border_c, margin_c, min_w, max_w, size_w, target_h) = {
                let scratch = tree.flex_scratch_mut().unwrap();
                let item = &scratch.col_items[item_base + idx];
                let flex = &scratch.col_flex[flex_base + idx];
                (
                    scratch.child_ids[id_base + idx],
                    item.flags,
                    item.padding,
                    item.border,
                    item.margin,
                    flex.min_w,
                    flex.max_w,
                    flex.size_w,
                    item.target_h,
                )
            };
            if line_cross_size_is_known && (flags & COL_FLAG_IS_STRETCHED) != 0 {
                continue;
            }
            let pb_cross = (padding_c + border_c).horizontal_axis_sum();
            let margin_h = margin_c.horizontal_axis_sum();
            let margin_v = margin_c.vertical_axis_sum();
            let child_cross = size_w.maybe_clamp(min_w, max_w).maybe_max(pb_cross);

            let child_inner_cross = child_cross.unwrap_or_else(|| {
                let child_available_main = (outer_main - margin_v).max(0.0).into();
                let child_available_cross = avail_w
                    .map_definite_value(|val| (val - margin_h).max(0.0))
                    .maybe_clamp(min_w, max_w)
                    .maybe_max(pb_cross);

                tree.compute_child_size(
                    child,
                    LayoutInput {
                        run_mode: RunMode::ComputeSize,
                        sizing_mode: SizingMode::ContentSize,
                        axis: RequestedAxis::Horizontal,
                        known_dimensions: Size { width: None, height: Some(target_h) },
                        known_dimensions_are_definite: Size {
                            width: true,
                            height: (flags & COL_FLAG_HEIGHT_DEFINITE) != 0,
                        },
                        parent_size: node_inner_size,
                        available_space: Size { width: child_available_cross, height: child_available_main },
                        vertical_margins_are_collapsible: Line::FALSE,
                    },
                )
                .width
                .maybe_clamp(min_w, max_w)
                .max(pb_cross)
            });
            tree.flex_scratch_mut().unwrap().col_items[item_base + idx].target_w = child_inner_cross;
            max_hypo_outer_w = max_hypo_outer_w.max(child_inner_cross + margin_h);
        }

        let mut line_cross_size = if known_dimensions.width.is_some() {
            known_dimensions
                .width
                .maybe_clamp(min_size.width, max_size.width)
                .maybe_sub(cross_pb)
                .maybe_max(0.0)
                .unwrap_or(0.0)
        } else {
            max_hypo_outer_w.maybe_clamp(min_size.width.maybe_sub(cross_pb), max_size.width.maybe_sub(cross_pb))
        };

        if align_content == AlignContent::STRETCH {
            let container_min_inner_cross = known_dimensions
                .width
                .or(min_size.width)
                .maybe_clamp(min_size.width, max_size.width)
                .maybe_sub(cross_pb)
                .maybe_max(0.0)
                .unwrap_or(0.0);
            let lines_total_cross = line_cross_size + 0.0;
            if lines_total_cross < container_min_inner_cross {
                let remaining = container_min_inner_cross - lines_total_cross;
                line_cross_size += remaining / 1.0;
            }
        }

        {
            let scratch = tree.flex_scratch_mut().unwrap();
            let items = &mut scratch.col_items[item_base..item_base + child_count];
            let flexes = &scratch.col_flex[flex_base..flex_base + child_count];
            for (item, flex) in items.iter_mut().zip(flexes.iter()) {
                if (item.flags & COL_FLAG_IS_STRETCHED) != 0 {
                    let pb_cross = (item.padding + item.border).horizontal_axis_sum();
                    let margin_h = item.margin.horizontal_axis_sum();
                    item.target_w = (line_cross_size - margin_h)
                        .max(0.0)
                        .maybe_clamp(flex.min_w, flex.stretched_max_w)
                        .max(pb_cross);
                }
            }
        }

        let used_space: f32 = if any_flexible {
            let flexes = &tree.flex_scratch_mut().unwrap().col_flex[flex_base..flex_base + child_count];
            total_main_axis_gap + flexes.iter().map(|c| c.outer_target_h).sum::<f32>()
        } else {
            total_main_axis_gap + total_hypothetical_outer_main
        };
        (line_cross_size, used_space)
    };

    let outer_cross = known_dimensions
        .width
        .unwrap_or(line_cross_size + 0.0 + cross_pb)
        .maybe_clamp(min_size.width, max_size.width)
        .max(cross_pb);
    let inner_cross = f32_max(outer_cross - cross_pb, 0.0);
    let container_size = Size { width: outer_cross, height: outer_main };

    if run_mode == RunMode::ComputeSize {
        #[cfg(test)]
        record_col_hit();
        return Some(LayoutOutput::from_outer_size(container_size));
    }

    // Main-axis alignment (`distribute_remaining_free_space`, `flexbox.rs:3221-3260`).
    let main_free_space = inner_main - used_space;
    let justify_mode = apply_alignment_fallback(main_free_space, child_count, justify_content);
    let offset_main_first =
        compute_alignment_offset(main_free_space, child_count, gap.height, justify_mode, false, true);
    let offset_main_rest =
        compute_alignment_offset(main_free_space, child_count, gap.height, justify_mode, false, false);

    // Cross-axis line alignment (`align_flex_lines_per_align_content`, `flexbox.rs:3470-3485`).
    let cross_free_space = inner_cross - line_cross_size - 0.0;
    let align_content_mode = apply_alignment_fallback(cross_free_space, 1, align_content);
    let line_offset_cross = compute_alignment_offset(cross_free_space, 1, gap.width, align_content_mode, false, true);

    // Pass 2: final layout pass (`flexbox.rs:3485-3775`).
    #[cfg(feature = "content_size")]
    let needs_overflow = tree.needs_scrollable_overflow(node);
    #[cfg(feature = "content_size")]
    let overflow_container = ScrollableOverflowContainer {
        parent_is_scroll_container: is_scroll_container,
        parent_size: container_size - border.sum_axes() - Size::ZERO,
        reversed: Point { x: is_rtl, y: false },
        padding: padding_for_overflow,
    };
    #[cfg(feature = "content_size")]
    let mut overflow_rect = Rect::ZERO;

    let mut total_offset_cross = if is_rtl { container_size.width - content_box_inset.right } else { content_box_inset.left };
    if is_rtl {
        total_offset_cross -= line_offset_cross + line_cross_size;
    }
    let effective_line_offset_cross = if is_rtl { 0.0 } else { line_offset_cross };
    let mut total_offset_main = content_box_inset.top;
    let mut first_vertical_baseline: Option<f32> = None;
    let mut candidates = OofCandidates::NONE;

    for idx in 0..child_count {
        let (child, item_padding, item_border, item_margin, target_w, target_h, align_self, overflow, flags) = {
            let scratch = tree.flex_scratch_mut().unwrap();
            let item = &scratch.col_items[item_base + idx];
            (
                scratch.child_ids[id_base + idx],
                item.padding,
                item.border,
                item.margin,
                item.target_w,
                item.target_h,
                item.align_self,
                item.overflow,
                item.flags,
            )
        };
        let offset_main_item = if idx == 0 { offset_main_first } else { offset_main_rest };
        let free_cross = line_cross_size - (target_w + item_margin.horizontal_axis_sum());
        let offset_cross_item = align_cross_nowrap(align_self, free_cross, is_rtl);

        let mut layout_output = tree.compute_child_layout(
            child,
            LayoutInput {
                run_mode: RunMode::PerformLayout,
                sizing_mode: SizingMode::ContentSize,
                axis: RequestedAxis::Both,
                known_dimensions: Size { width: Some(target_w), height: Some(target_h) },
                known_dimensions_are_definite: Size {
                    width: true,
                    height: (flags & COL_FLAG_HEIGHT_DEFINITE) != 0,
                },
                parent_size: node_inner_size,
                available_space: (container_size - item_margin.sum_axes()).map(|s| s.max(0.0).into()),
                vertical_margins_are_collapsible: Line::FALSE,
            },
        );
        let size = layout_output.size;
        if check_dep_height && layout_output.depended_on_indefinite_height {
            dep_indefinite_height = true;
        }
        #[cfg(feature = "content_size")]
        let scrollable_overflow_rect = layout_output.scrollable_overflow_rect;

        // Exact f32 association matching `calculate_flex_item` (`flexbox.rs:3540-3551`).
        let offset_main = total_offset_main + offset_main_item + item_margin.top + 0.0;
        let offset_cross = total_offset_cross + offset_cross_item + effective_line_offset_cross + item_margin.left + 0.0;
        let location = Point { x: offset_cross, y: offset_main };

        if idx == 0 {
            let inner_baseline = child_first_baseline(layout_output.baselines.first, size.height, overflow.y)
                .unwrap_or(size.height);
            let baseline_offset_main = total_offset_main + offset_main_item + item_margin.top;
            first_vertical_baseline = Some(baseline_offset_main + inner_baseline);
        }

        tree.set_unrounded_layout(
            child,
            &Layout {
                order: idx as u32,
                size,
                #[cfg(feature = "content_size")]
                scrollable_overflow_rect,
                scrollbar_size: Size::ZERO,
                location,
                padding: item_padding,
                border: item_border,
                margin: item_margin,
            },
        );

        let mut child_oof = layout_output.oof_candidates.take();
        if !child_oof.is_empty() {
            child_oof.translate(location);
            candidates.append(&mut child_oof);
        }

        // Exact f32 association matching `flexbox.rs:3595`:
        // `total_offset_main += (offset_main_item + margin_sum) + size.height`
        total_offset_main += offset_main_item + item_margin.vertical_axis_sum() + size.height;

        #[cfg(feature = "content_size")]
        if needs_overflow {
            let contribution_location =
                Point { x: location.x - padding_box_inset.left, y: location.y - padding_box_inset.top };
            let contribution = compute_scrollable_overflow_contribution(
                contribution_location,
                size,
                scrollable_overflow_rect.rect(),
                item_border,
                overflow,
                Contain::NONE,
                &overflow_container,
                item_margin,
            );
            overflow_rect = overflow_rect.union(contribution);
        }
    }

    if check_dep_height && !dep_indefinite_height {
        let recomputed_outer = outer_main.max(main_pb);
        let recomputed_inner = f32_max(recomputed_outer - main_pb, 0.0);
        if recomputed_outer.to_bits() != outer_main.to_bits() || recomputed_inner.to_bits() != inner_main.to_bits() {
            dep_indefinite_height = true;
        }
    }

    #[cfg(feature = "content_size")]
    if needs_overflow && is_rtl {
        let client_width = (container_size.width - border.horizontal_axis_sum() - 0.0).max(0.0);
        overflow_rect = overflow_rect.union(Rect { right: client_width, ..Rect::ZERO });
    }

    #[cfg(feature = "content_size")]
    if needs_overflow && is_scroll_container {
        let client_width = (container_size.width - border.horizontal_axis_sum() - 0.0).max(0.0);
        overflow_rect = overflow_rect.union(Rect {
            left: if is_rtl {
                (client_width - (content_box_inset.left - border.left - 0.0)).min(0.0)
            } else {
                0.0
            },
            right: if is_rtl { client_width } else { content_box_inset.right - border.right - 0.0 },
            top: 0.0,
            bottom: content_box_inset.bottom - border.bottom - 0.0,
        });
    }

    let mut output = LayoutOutput::from_sizes_and_baselines(
        container_size,
        {
            #[cfg(feature = "content_size")]
            {
                if needs_overflow {
                    finalize_scrollable_overflow(
                        overflow_rect,
                        container_size - border.sum_axes() - Size::ZERO,
                        Point { x: is_rtl, y: false },
                        is_scroll_container,
                    )
                } else {
                    crate::tree::ScrollableOverflow::ZERO
                }
            }
            #[cfg(not(feature = "content_size"))]
            {
                crate::tree::ScrollableOverflow::ZERO
            }
        },
        Baselines::from_first(first_vertical_baseline),
    );
    output.oof_candidates = candidates;
    output.oof_positioning_area = Some(OofPositioningArea {
        size: container_size - padding_box_inset.sum_axes(),
        offset: Point { x: padding_box_inset.left, y: padding_box_inset.top },
    });
    output.depended_on_indefinite_height = check_dep_height && dep_indefinite_height;

    #[cfg(test)]
    record_col_hit();

    Some(output)
}

#[cfg(all(test, feature = "taffy_tree"))]
mod tests {
    use super::*;
    use crate::compute::flexbox::{compute_preliminary_full, ResolvedContainerBox};
    use crate::compute::{compute_flexbox_layout, compute_leaf_layout};
    use crate::style::{
        AlignContent, AlignItems, AlignSelf, Display, FlexDirection, JustifyContent, LengthPercentageAuto, Overflow,
        Style,
    };
    use crate::style_helpers::{length, percent};
    use crate::tree::{
        Layout, LayoutInput, LayoutOutput, LayoutPartialTree, NodeId, TraversePartialTree, TraverseTree,
    };

    /// Minimal self-contained flexbox tree that can execute either `compute_flexbox_layout` (with
    /// fast paths active) or `compute_preliminary_full` (reference full path) on the exact same
    /// node graph and measure function.
    struct DiffTree {
        styles: Vec<Style>,
        children: Vec<Vec<NodeId>>,
        intrinsic: Vec<Size<f32>>,
        layouts: Vec<Layout>,
        flex_scratch: crate::compute::FlexScratch,
        use_fast: bool,
        stretch_in_unknown_cross: bool,
        child_calls: usize,
        call_log: Vec<(NodeId, LayoutInput)>,
    }

    impl DiffTree {
        fn new(styles: Vec<Style>, children: Vec<Vec<NodeId>>, intrinsic: Vec<Size<f32>>, use_fast: bool) -> Self {
            let n = styles.len();
            Self {
                styles,
                children,
                intrinsic,
                layouts: vec![Layout::new(); n],
                flex_scratch: crate::compute::FlexScratch::new(),
                use_fast,
                stretch_in_unknown_cross: true,
                child_calls: 0,
                call_log: Vec::new(),
            }
        }

        fn run_root(&mut self, inputs: LayoutInput) -> LayoutOutput {
            self.compute_child_layout(NodeId::from(0u64), inputs)
        }
    }

    impl TraversePartialTree for DiffTree {
        type ChildIter<'a> = core::iter::Copied<core::slice::Iter<'a, NodeId>>;
        fn child_ids(&self, id: NodeId) -> Self::ChildIter<'_> {
            self.children[usize::from(id)].iter().copied()
        }
        fn child_count(&self, id: NodeId) -> usize {
            self.children[usize::from(id)].len()
        }
        fn get_child_id(&self, id: NodeId, idx: usize) -> NodeId {
            self.children[usize::from(id)][idx]
        }
    }
    impl TraverseTree for DiffTree {}

    impl LayoutPartialTree for DiffTree {
        type CoreContainerStyle<'a> = &'a Style;
        type CustomIdent = crate::sys::DefaultCheapStr;

        fn get_core_container_style(&self, id: NodeId) -> Self::CoreContainerStyle<'_> {
            &self.styles[usize::from(id)]
        }
        fn set_unrounded_layout(&mut self, id: NodeId, layout: &Layout) {
            self.layouts[usize::from(id)] = *layout;
        }
        fn compute_child_layout(&mut self, id: NodeId, inputs: LayoutInput) -> LayoutOutput {
            self.child_calls += 1;
            self.call_log.push((id, inputs));
            let idx = usize::from(id);
            if self.children[idx].is_empty() {
                let style = self.styles[idx].clone();
                let intrinsic = self.intrinsic[idx];
                compute_leaf_layout(
                    inputs,
                    &style,
                    |_, _| 0.0,
                    |known, avail| {
                        // Simulate text wrapping: narrower width increases height.
                        let w = known.width.unwrap_or(match avail.width {
                            AvailableSpace::Definite(d) => intrinsic.width.min(d.max(0.0)),
                            AvailableSpace::MinContent => (intrinsic.width * 0.5).max(10.0),
                            AvailableSpace::MaxContent => intrinsic.width,
                        });
                        let lines = if w > 0.0 && intrinsic.width > w { (intrinsic.width / w).ceil() } else { 1.0 };
                        let h = known.height.unwrap_or(intrinsic.height * lines);
                        Size { width: w, height: h }
                    },
                )
            } else if self.use_fast {
                compute_flexbox_layout(self, id, inputs)
            } else {
                compute_flexbox_full_only(self, id, inputs)
            }
        }
    }

    impl LayoutFlexboxContainer for DiffTree {
        type FlexboxContainerStyle<'a> = &'a Style;
        type FlexboxItemStyle<'a> = &'a Style;
        fn get_flexbox_container_style(&self, id: NodeId) -> Self::FlexboxContainerStyle<'_> {
            &self.styles[usize::from(id)]
        }
        fn get_flexbox_child_style(&self, id: NodeId) -> Self::FlexboxItemStyle<'_> {
            &self.styles[usize::from(id)]
        }
        fn stretch_in_unknown_cross(&self, _id: NodeId) -> bool {
            self.stretch_in_unknown_cross
        }
        fn flex_scratch_mut(&mut self) -> Option<&mut crate::compute::FlexScratch> {
            Some(&mut self.flex_scratch)
        }
        fn push_child_ids_to_scratch(&mut self, id: NodeId) -> usize {
            let kids = &self.children[usize::from(id)];
            self.flex_scratch.child_ids.extend_from_slice(kids);
            kids.len()
        }
    }

    /// Reference `compute_flexbox_layout` that always calls `compute_preliminary_full`.
    fn compute_flexbox_full_only(tree: &mut DiffTree, node: NodeId, inputs: LayoutInput) -> LayoutOutput {
        let LayoutInput { known_dimensions, parent_size, run_mode, .. } = inputs;
        let style = tree.get_flexbox_container_style(node);
        let style_flags = style.style_flags();
        let contain = style.contain();
        let aspect_ratio = style.aspect_ratio();
        let padding = style.resolved_padding(parent_size.width, |val, basis| tree.calc(val, basis));
        let border = style.resolved_border(parent_size.width, |val, basis| tree.calc(val, basis));
        let padding_border_sum = padding.sum_axes() + border.sum_axes();
        let box_sizing_adjustment =
            if style.box_sizing() == crate::BoxSizing::ContentBox { padding_border_sum } else { Size::ZERO };
        let style_size = if aspect_ratio.is_some() || inputs.sizing_mode == SizingMode::InherentSize {
            Some(style.size().maybe_resolve(parent_size, |val, basis| tree.calc(val, basis)))
        } else {
            None
        };
        let preferred = match (aspect_ratio, style_size) {
            (Some(_), Some(ss)) => known_dimensions.or(ss),
            _ => Size::NONE,
        };
        let min_size = style
            .min_size()
            .maybe_resolve(parent_size, |val, basis| tree.calc(val, basis))
            .maybe_apply_aspect_ratio_into_auto(aspect_ratio, preferred)
            .maybe_add(box_sizing_adjustment);
        let max_size = style
            .max_size()
            .maybe_resolve(parent_size, |val, basis| tree.calc(val, basis))
            .maybe_apply_aspect_ratio_into_auto(aspect_ratio, preferred)
            .maybe_add(box_sizing_adjustment);
        let clamped_style_size = if inputs.sizing_mode == SizingMode::InherentSize {
            crate::compute::common::aspect_ratio::transfer_aspect_ratio(&style, style_size.unwrap(), aspect_ratio)
                .size
                .maybe_add(box_sizing_adjustment)
                .maybe_clamp(min_size, max_size)
        } else {
            Size::NONE
        };
        let min_max_definite_size = min_size.zip_map(max_size, |min, max| match (min, max) {
            (Some(min), Some(max)) if max <= min => Some(min),
            _ => None,
        });
        let styled_based_known_dimensions =
            known_dimensions.or(min_max_definite_size.or(clamped_style_size).maybe_max(padding_border_sum));
        let styled_based_known_dimensions = if aspect_ratio.is_some() {
            styled_based_known_dimensions.or(crate::compute::common::aspect_ratio::transfer_aspect_ratio(
                &style,
                styled_based_known_dimensions,
                aspect_ratio,
            )
            .size
            .maybe_clamp(min_size, max_size))
        } else {
            styled_based_known_dimensions
        };
        if run_mode == RunMode::ComputeSize {
            if let Size { width: Some(width), height: Some(height) } = styled_based_known_dimensions {
                return LayoutOutput::from_outer_size(Size { width, height });
            }
            if inputs.axis == RequestedAxis::Horizontal {
                if let Some(width) = styled_based_known_dimensions.width {
                    return LayoutOutput::from_outer_size(Size { width, height: 0.0 });
                }
            }
        }
        let _ = style;
        let known_dimensions_are_definite = inputs
            .known_dimensions_are_definite
            .zip_map(known_dimensions, |is_definite, known_dimension| is_definite || known_dimension.is_none());
        let resolved = ResolvedContainerBox {
            style_flags,
            padding,
            border,
            box_sizing_adjustment,
            aspect_ratio,
            min_size,
            max_size,
            style_size,
            orig_known_dimensions: known_dimensions,
        };
        let mut output = compute_preliminary_full(
            tree,
            node,
            LayoutInput { known_dimensions: styled_based_known_dimensions, known_dimensions_are_definite, ..inputs },
            &resolved,
        );
        if contain.suppresses_baseline() {
            output.baselines = Baselines::NONE;
        }
        output
    }

    fn assert_layouts_bit_equal(
        label: &str,
        fast_out: &LayoutOutput,
        ref_out: &LayoutOutput,
        fast: &DiffTree,
        full: &DiffTree,
    ) {
        assert_eq!(fast_out.size.width.to_bits(), ref_out.size.width.to_bits(), "{label}: out width");
        assert_eq!(fast_out.size.height.to_bits(), ref_out.size.height.to_bits(), "{label}: out height");
        assert_eq!(
            fast_out.baselines.first.map(f32::to_bits),
            ref_out.baselines.first.map(f32::to_bits),
            "{label}: baseline"
        );
        #[cfg(feature = "content_size")]
        {
            let fr = fast_out.scrollable_overflow_rect.rect();
            let rr = ref_out.scrollable_overflow_rect.rect();
            assert_eq!(fr.left.to_bits(), rr.left.to_bits(), "{label}: overflow left");
            assert_eq!(fr.right.to_bits(), rr.right.to_bits(), "{label}: overflow right");
            assert_eq!(fr.top.to_bits(), rr.top.to_bits(), "{label}: overflow top");
            assert_eq!(fr.bottom.to_bits(), rr.bottom.to_bits(), "{label}: overflow bottom");
            assert_eq!(
                fast_out.scrollable_overflow_rect.is_reversed(),
                ref_out.scrollable_overflow_rect.is_reversed(),
                "{label}: overflow reversed"
            );
        }
        assert_eq!(fast_out.oof_candidates.is_empty(), ref_out.oof_candidates.is_empty(), "{label}: oof_candidates");
        match (fast_out.oof_positioning_area, ref_out.oof_positioning_area) {
            (Some(fa), Some(ra)) => {
                assert_eq!(fa.offset.x.to_bits(), ra.offset.x.to_bits(), "{label}: oof_area offset.x");
                assert_eq!(fa.offset.y.to_bits(), ra.offset.y.to_bits(), "{label}: oof_area offset.y");
                assert_eq!(fa.size.width.to_bits(), ra.size.width.to_bits(), "{label}: oof_area size.w");
                assert_eq!(fa.size.height.to_bits(), ra.size.height.to_bits(), "{label}: oof_area size.h");
            }
            (None, None) => {}
            (f, r) => panic!("{label}: oof_positioning_area mismatch: fast={f:?} ref={r:?}"),
        }
        assert_eq!(fast.layouts.len(), full.layouts.len());
        for (i, (fl, rl)) in fast.layouts.iter().zip(full.layouts.iter()).enumerate() {
            assert_eq!(fl.order, rl.order, "{label}: node {i} order");
            assert_eq!(fl.location.x.to_bits(), rl.location.x.to_bits(), "{label}: node {i} x");
            assert_eq!(fl.location.y.to_bits(), rl.location.y.to_bits(), "{label}: node {i} y");
            assert_eq!(fl.size.width.to_bits(), rl.size.width.to_bits(), "{label}: node {i} width");
            assert_eq!(fl.size.height.to_bits(), rl.size.height.to_bits(), "{label}: node {i} height");
            assert_eq!(fl.scrollbar_size.width.to_bits(), rl.scrollbar_size.width.to_bits(), "{label}: node {i} sb.w");
            assert_eq!(fl.scrollbar_size.height.to_bits(), rl.scrollbar_size.height.to_bits(), "{label}: node {i} sb.h");
            assert_eq!(fl.padding.left.to_bits(), rl.padding.left.to_bits(), "{label}: node {i} pad.l");
            assert_eq!(fl.padding.right.to_bits(), rl.padding.right.to_bits(), "{label}: node {i} pad.r");
            assert_eq!(fl.padding.top.to_bits(), rl.padding.top.to_bits(), "{label}: node {i} pad.t");
            assert_eq!(fl.padding.bottom.to_bits(), rl.padding.bottom.to_bits(), "{label}: node {i} pad.b");
            assert_eq!(fl.border.left.to_bits(), rl.border.left.to_bits(), "{label}: node {i} border.l");
            assert_eq!(fl.border.right.to_bits(), rl.border.right.to_bits(), "{label}: node {i} border.r");
            assert_eq!(fl.border.top.to_bits(), rl.border.top.to_bits(), "{label}: node {i} border.t");
            assert_eq!(fl.border.bottom.to_bits(), rl.border.bottom.to_bits(), "{label}: node {i} border.b");
            assert_eq!(fl.margin.left.to_bits(), rl.margin.left.to_bits(), "{label}: node {i} margin.l");
            assert_eq!(fl.margin.right.to_bits(), rl.margin.right.to_bits(), "{label}: node {i} margin.r");
            assert_eq!(fl.margin.top.to_bits(), rl.margin.top.to_bits(), "{label}: node {i} margin.t");
            assert_eq!(fl.margin.bottom.to_bits(), rl.margin.bottom.to_bits(), "{label}: node {i} margin.b");
            #[cfg(feature = "content_size")]
            {
                let fcr = fl.scrollable_overflow_rect.rect();
                let rcr = rl.scrollable_overflow_rect.rect();
                assert_eq!(fcr.left.to_bits(), rcr.left.to_bits(), "{label}: node {i} child overflow l");
                assert_eq!(fcr.right.to_bits(), rcr.right.to_bits(), "{label}: node {i} child overflow r");
                assert_eq!(fcr.top.to_bits(), rcr.top.to_bits(), "{label}: node {i} child overflow t");
                assert_eq!(fcr.bottom.to_bits(), rcr.bottom.to_bits(), "{label}: node {i} child overflow b");
            }
        }
    }

    #[test]
    fn simple_column_fast_path_triggers_and_matches_bit_for_bit_across_120_cases() {
        let justify_modes = [
            JustifyContent::NORMAL,
            JustifyContent::FLEX_START,
            JustifyContent::FLEX_END,
            JustifyContent::CENTER,
            JustifyContent::SPACE_BETWEEN,
            JustifyContent::SPACE_AROUND,
            JustifyContent::SPACE_EVENLY,
            JustifyContent::SAFE_CENTER,
            JustifyContent::SAFE_END,
        ];
        let align_modes = [
            AlignItems::NORMAL,
            AlignItems::STRETCH,
            AlignItems::FLEX_START,
            AlignItems::FLEX_END,
            AlignItems::CENTER,
            AlignItems::SAFE_CENTER,
            AlignItems::SAFE_END,
        ];
        let align_contents =
            [AlignContent::NORMAL, AlignContent::STRETCH, AlignContent::CENTER, AlignContent::FLEX_END];
        let overflows = [
            Point { x: Overflow::Visible, y: Overflow::Visible },
            Point { x: Overflow::Hidden, y: Overflow::Hidden },
            Point { x: Overflow::Scroll, y: Overflow::Scroll },
        ];
        let paddings = [
            Rect::zero(),
            Rect::length(12.0),
            Rect { left: length(3.3), right: length(7.7), top: length(5.1), bottom: length(2.9) },
        ];
        let gaps = [0.0f32, 8.0, 3.5];

        let mut fast_hits_before = fast_col_hits();
        let mut case_id = 0usize;

        for (ji, &jc) in justify_modes.iter().enumerate() {
            for (ai, &al) in align_modes.iter().enumerate() {
                // Vary child counts (including > 16 heap path), heights, fractional pads/margins, flex factors.
                let child_count = match (ji + ai) % 5 {
                    0 => 1,
                    1 => 3,
                    2 => 5,
                    3 => 16,
                    _ => 20,
                };
                let fixed_h = if (ji + ai) % 3 == 0 {
                    Some(300.0)
                } else if (ji + ai) % 3 == 1 {
                    Some(40.0)
                } else {
                    None
                };
                let container = Style {
                    display: Display::Flex,
                    flex_direction: FlexDirection::Column,
                    padding: paddings[(ji + ai) % paddings.len()],
                    border: if (ji + ai) % 2 == 0 { Rect::length(1.0) } else { Rect::zero() },
                    gap: Size { width: length(4.0), height: length(gaps[(ji * 3 + ai) % gaps.len()]) },
                    justify_content: jc,
                    align_items: al,
                    align_content: align_contents[(ji + ai) % align_contents.len()],
                    overflow: overflows[(ji + ai) % overflows.len()],
                    size: Size {
                        width: length(320.5),
                        height: fixed_h.map(length).unwrap_or(crate::Dimension::auto()),
                    },
                    min_size: if (ji + ai) % 4 == 0 {
                        Size { width: length(100.0), height: length(80.0) }
                    } else {
                        Size::auto()
                    },
                    max_size: if (ji + ai) % 5 == 0 {
                        Size { width: length(300.0), height: length(250.0) }
                    } else {
                        Size::auto()
                    },
                    ..Style::DEFAULT
                };

                let mut styles = vec![container];
                let mut child_ids = Vec::with_capacity(child_count);
                let mut intrinsic = vec![Size::ZERO];

                for c in 0..child_count {
                    child_ids.push(NodeId::from((c + 1) as u64));
                    let child_w = match (c + ji) % 4 {
                        0 => crate::Dimension::auto(),
                        1 => length(80.0 + (c as f32) * 11.25),
                        2 => percent(0.5),
                        _ => crate::Dimension::auto(),
                    };
                    let child_h = match (c + ai) % 4 {
                        0 => crate::Dimension::auto(),
                        1 => length(24.0 + (c as f32) * 3.5),
                        2 => percent(0.25),
                        _ => crate::Dimension::auto(),
                    };
                    let (fg, fs) = if fixed_h.is_some() && (ji + ai) % 2 == 0 {
                        (0.0, 0.0) // inflexible under fixed height -> hits fast path even with free_space != 0
                    } else {
                        (if c == 0 && (ji + ai) % 7 == 0 { 1.0 } else { 0.0 }, 1.0)
                    };
                    styles.push(Style {
                        size: Size { width: child_w, height: child_h },
                        min_size: Size {
                            width: if c % 3 == 0 { length(20.0) } else { LengthPercentageAuto::auto() },
                            height: if c % 4 == 1 { length(12.0) } else { LengthPercentageAuto::auto() },
                        },
                        max_size: Size {
                            width: if c % 5 == 0 { length(200.0) } else { LengthPercentageAuto::auto() },
                            height: if c % 6 == 2 { length(60.0) } else { LengthPercentageAuto::auto() },
                        },
                        padding: Rect {
                            left: length((c % 4) as f32 * 2.5),
                            right: length((c % 3) as f32 * 1.5),
                            top: length((c % 5) as f32 * 1.25),
                            bottom: length((c % 2) as f32 * 3.0),
                        },
                        border: Rect::length((c % 2) as f32),
                        margin: Rect {
                            left: length(((c % 3) as f32) * 2.0 - 1.0),
                            right: length((c % 4) as f32),
                            top: length((c % 5) as f32 * 1.5),
                            bottom: length((c % 2) as f32 * 2.5),
                        },
                        flex_grow: fg,
                        flex_shrink: fs,
                        align_self: match (c + ai) % 5 {
                            0 => None,
                            1 => Some(AlignSelf::CENTER),
                            2 => Some(AlignSelf::FLEX_END),
                            3 => Some(AlignSelf::STRETCH),
                            _ => Some(AlignSelf::SAFE_CENTER),
                        },
                        overflow: overflows[c % overflows.len()],
                        ..Style::DEFAULT
                    });
                    intrinsic.push(Size { width: 90.0 + (c as f32) * 17.5, height: 18.0 + (c as f32) * 2.25 });
                }

                let mut children = vec![Vec::new(); child_count + 1];
                children[0] = child_ids;

                for (mode_idx, (run_mode, axis)) in [
                    (RunMode::PerformLayout, RequestedAxis::Both),
                    (RunMode::ComputeSize, RequestedAxis::Vertical),
                    (RunMode::ComputeSize, RequestedAxis::Both),
                ]
                .into_iter()
                .enumerate()
                {
                    let inputs = LayoutInput {
                        run_mode,
                        sizing_mode: SizingMode::InherentSize,
                        axis,
                        known_dimensions: Size { width: Some(320.5), height: None },
                        known_dimensions_are_definite: Size { width: true, height: true },
                        parent_size: Size { width: Some(400.0), height: Some(600.0) },
                        available_space: Size {
                            width: AvailableSpace::Definite(400.0),
                            height: AvailableSpace::Definite(600.0),
                        },
                        vertical_margins_are_collapsible: Line::FALSE,
                    };

                    let mut fast_tree = DiffTree::new(styles.clone(), children.clone(), intrinsic.clone(), true);
                    let mut full_tree = DiffTree::new(styles.clone(), children.clone(), intrinsic.clone(), false);
                    let fast_out = fast_tree.run_root(inputs);
                    let ref_out = full_tree.run_root(inputs);

                    assert_layouts_bit_equal(
                        &format!("col case={case_id} ji={ji} ai={ai} mode={mode_idx}"),
                        &fast_out,
                        &ref_out,
                        &fast_tree,
                        &full_tree,
                    );
                    case_id += 1;
                }
            }
        }

        let hits = fast_col_hits() - fast_hits_before;
        assert!(case_id >= 120, "expected >= 120 differential column cases, ran {case_id}");
        assert!(hits > 50, "expected simple column fast path to trigger frequently, got {hits} hits out of {case_id}");
        fast_hits_before = fast_col_hits();
        let _ = fast_hits_before;
    }

    #[test]
    fn simple_row_fast_path_triggers_and_matches_bit_for_bit_across_200_cases() {
        let justify_modes = [
            JustifyContent::NORMAL,
            JustifyContent::FLEX_START,
            JustifyContent::FLEX_END,
            JustifyContent::CENTER,
            JustifyContent::SPACE_BETWEEN,
            JustifyContent::SPACE_AROUND,
            JustifyContent::SPACE_EVENLY,
            JustifyContent::SAFE_CENTER,
            JustifyContent::SAFE_END,
        ];
        let align_modes = [
            AlignItems::NORMAL,
            AlignItems::STRETCH,
            AlignItems::FLEX_START,
            AlignItems::FLEX_END,
            AlignItems::CENTER,
            AlignItems::SAFE_CENTER,
            AlignItems::SAFE_END,
        ];
        let align_contents =
            [AlignContent::NORMAL, AlignContent::STRETCH, AlignContent::CENTER, AlignContent::FLEX_END];
        let overflows = [
            Point { x: Overflow::Visible, y: Overflow::Visible },
            Point { x: Overflow::Hidden, y: Overflow::Hidden },
            Point { x: Overflow::Scroll, y: Overflow::Scroll },
        ];
        let paddings = [
            Rect::zero(),
            Rect::length(12.0),
            Rect { left: length(3.3), right: length(7.7), top: length(5.1), bottom: length(2.9) },
        ];
        let gaps = [0.0f32, 10.0, 3.7];

        let fast_hits_before = fast_row_hits();
        let mut case_id = 0usize;

        for (ji, &jc) in justify_modes.iter().enumerate() {
            for (ai, &al) in align_modes.iter().enumerate() {
                // Include child counts up to 16 (fast path) and 18 (fallback > 16).
                let child_count = match (ji + ai) % 6 {
                    0 => 1,
                    1 => 2,
                    2 => 4,
                    3 => 8,
                    4 => 16,
                    _ => 18,
                };
                let fixed_w = match (ji * 2 + ai) % 4 {
                    0 => Some(360.5),
                    1 => Some(120.0), // forces shrinking & lazy min-main resolution!
                    2 => Some(640.0), // forces growing & fractional flex-grow!
                    _ => None,        // auto-width under definite available width
                };
                let fixed_h = if (ji + ai) % 3 == 0 {
                    Some(90.0)
                } else if (ji + ai) % 3 == 1 {
                    Some(24.0)
                } else {
                    None
                };
                let container = Style {
                    display: Display::Flex,
                    flex_direction: FlexDirection::Row,
                    padding: paddings[(ji + ai) % paddings.len()],
                    border: if (ji + ai) % 2 == 0 { Rect::length(1.0) } else { Rect::zero() },
                    gap: Size { width: length(gaps[(ji * 3 + ai) % gaps.len()]), height: length(4.0) },
                    justify_content: jc,
                    align_items: al,
                    align_content: align_contents[(ji + ai) % align_contents.len()],
                    overflow: overflows[(ji + ai) % overflows.len()],
                    size: Size {
                        width: fixed_w.map(length).unwrap_or(crate::Dimension::auto()),
                        height: fixed_h.map(length).unwrap_or(crate::Dimension::auto()),
                    },
                    min_size: if (ji + ai) % 4 == 0 {
                        Size { width: length(80.0), height: length(50.0) }
                    } else {
                        Size::auto()
                    },
                    max_size: if (ji + ai) % 5 == 0 {
                        Size { width: length(500.0), height: length(150.0) }
                    } else {
                        Size::auto()
                    },
                    ..Style::DEFAULT
                };

                let mut styles = vec![container];
                let mut child_ids = Vec::with_capacity(child_count);
                let mut intrinsic = vec![Size::ZERO];

                for c in 0..child_count {
                    child_ids.push(NodeId::from((c + 1) as u64));
                    let child_w = match (c + ji) % 4 {
                        0 => crate::Dimension::auto(),
                        1 => length(40.0 + (c as f32) * 13.25),
                        2 => percent(0.25),
                        _ => length(75.0),
                    };
                    let child_h = match (c + ai) % 4 {
                        0 => crate::Dimension::auto(),
                        1 => length(20.0 + (c as f32) * 4.5),
                        2 => percent(0.5),
                        _ => crate::Dimension::auto(),
                    };
                    let flex_grow = match (c + ji) % 4 {
                        0 => 0.0,
                        1 => 1.0,
                        2 => 0.3, // fractional sum_flex_grow < 1.0 branch
                        _ => 2.5,
                    };
                    let flex_shrink = match (c + ai) % 4 {
                        0 => 0.0,
                        1 => 1.0,
                        2 => 0.25, // fractional sum_flex_shrink < 1.0 branch
                        _ => 2.0,
                    };
                    let flex_basis = match (c + ji + ai) % 4 {
                        0 => crate::Dimension::auto(),
                        1 => length(0.0),
                        2 => length(55.0),
                        _ => percent(0.2),
                    };
                    styles.push(Style {
                        size: Size { width: child_w, height: child_h },
                        min_size: Size {
                            width: if c % 3 == 0 {
                                length(15.0)
                            } else if c % 3 == 1 {
                                length(0.0)
                            } else {
                                LengthPercentageAuto::auto()
                            },
                            height: if c % 4 == 1 { length(12.0) } else { LengthPercentageAuto::auto() },
                        },
                        max_size: Size {
                            width: if c % 4 == 0 { length(110.0) } else { LengthPercentageAuto::auto() },
                            height: if c % 5 == 2 { length(60.0) } else { LengthPercentageAuto::auto() },
                        },
                        padding: Rect {
                            left: length((c % 4) as f32 * 2.5),
                            right: length((c % 3) as f32 * 1.5),
                            top: length((c % 5) as f32 * 1.25),
                            bottom: length((c % 2) as f32 * 3.0),
                        },
                        border: Rect::length((c % 2) as f32),
                        margin: Rect {
                            left: length(((c % 3) as f32) * 2.0 - 1.0),
                            right: length((c % 4) as f32),
                            top: length((c % 5) as f32 * 1.5),
                            bottom: length((c % 2) as f32 * 2.5),
                        },
                        flex_grow,
                        flex_shrink,
                        flex_basis,
                        align_self: match (c + ai) % 5 {
                            0 => None,
                            1 => Some(AlignSelf::CENTER),
                            2 => Some(AlignSelf::FLEX_END),
                            3 => Some(AlignSelf::STRETCH),
                            _ => Some(AlignSelf::SAFE_CENTER),
                        },
                        overflow: overflows[c % overflows.len()],
                        ..Style::DEFAULT
                    });
                    intrinsic.push(Size { width: 80.0 + (c as f32) * 19.5, height: 16.0 + (c as f32) * 3.25 });
                }

                let mut children = vec![Vec::new(); child_count + 1];
                children[0] = child_ids;

                for (mode_idx, (run_mode, axis)) in [
                    (RunMode::PerformLayout, RequestedAxis::Both),
                    (RunMode::ComputeSize, RequestedAxis::Horizontal),
                    (RunMode::ComputeSize, RequestedAxis::Vertical),
                    (RunMode::ComputeSize, RequestedAxis::Both),
                ]
                .into_iter()
                .enumerate()
                {
                    let inputs = LayoutInput {
                        run_mode,
                        sizing_mode: SizingMode::InherentSize,
                        axis,
                        known_dimensions: Size { width: fixed_w, height: None },
                        known_dimensions_are_definite: Size { width: true, height: true },
                        parent_size: Size { width: Some(480.0), height: Some(600.0) },
                        available_space: Size {
                            width: AvailableSpace::Definite(480.0),
                            height: AvailableSpace::Definite(600.0),
                        },
                        vertical_margins_are_collapsible: Line::FALSE,
                    };

                    let mut fast_tree = DiffTree::new(styles.clone(), children.clone(), intrinsic.clone(), true);
                    let mut full_tree = DiffTree::new(styles.clone(), children.clone(), intrinsic.clone(), false);
                    let fast_out = fast_tree.run_root(inputs);
                    let ref_out = full_tree.run_root(inputs);

                    assert_layouts_bit_equal(
                        &format!("row case={case_id} ji={ji} ai={ai} mode={mode_idx} n={child_count}"),
                        &fast_out,
                        &ref_out,
                        &fast_tree,
                        &full_tree,
                    );
                    case_id += 1;
                }
            }
        }

        let hits = fast_row_hits() - fast_hits_before;
        assert!(case_id >= 200, "expected >= 200 differential row cases, ran {case_id}");
        assert!(hits > 100, "expected simple row fast path to trigger frequently, got {hits} hits out of {case_id}");
    }

    fn assert_call_log_bit_equal(label: &str, fast: &DiffTree, full: &DiffTree) {
        fn opt_bits(v: Option<f32>) -> Option<u32> {
            v.map(f32::to_bits)
        }
        fn avail_bits(a: AvailableSpace) -> (u8, u32) {
            match a {
                AvailableSpace::Definite(v) => (0, v.to_bits()),
                AvailableSpace::MinContent => (1, 0),
                AvailableSpace::MaxContent => (2, 0),
            }
        }
        assert_eq!(
            fast.call_log.len(),
            full.call_log.len(),
            "{label}: call_log len mismatch (fast={}, full={})",
            fast.call_log.len(),
            full.call_log.len()
        );
        for (step, ((fid, fin), (rid, rin))) in fast.call_log.iter().zip(full.call_log.iter()).enumerate() {
            assert_eq!(fid, rid, "{label}: step {step} node mismatch");
            assert_eq!(fin.run_mode, rin.run_mode, "{label}: step {step} run_mode");
            assert_eq!(fin.sizing_mode, rin.sizing_mode, "{label}: step {step} sizing_mode");
            assert_eq!(fin.axis, rin.axis, "{label}: step {step} axis");
            assert_eq!(
                (opt_bits(fin.known_dimensions.width), opt_bits(fin.known_dimensions.height)),
                (opt_bits(rin.known_dimensions.width), opt_bits(rin.known_dimensions.height)),
                "{label}: step {step} known_dimensions (fast={:?}, full={:?})",
                fin.known_dimensions,
                rin.known_dimensions
            );
            assert_eq!(
                fin.known_dimensions_are_definite, rin.known_dimensions_are_definite,
                "{label}: step {step} known_dimensions_are_definite"
            );
            assert_eq!(
                (opt_bits(fin.parent_size.width), opt_bits(fin.parent_size.height)),
                (opt_bits(rin.parent_size.width), opt_bits(rin.parent_size.height)),
                "{label}: step {step} parent_size (fast={:?}, full={:?})",
                fin.parent_size,
                rin.parent_size
            );
            assert_eq!(
                (avail_bits(fin.available_space.width), avail_bits(fin.available_space.height)),
                (avail_bits(rin.available_space.width), avail_bits(rin.available_space.height)),
                "{label}: step {step} available_space (fast={:?}, full={:?})",
                fin.available_space,
                rin.available_space
            );
            assert_eq!(
                fin.vertical_margins_are_collapsible, rin.vertical_margins_are_collapsible,
                "{label}: step {step} vertical_margins_are_collapsible"
            );
        }
    }

    #[test]
    fn fixed_height_column_trivial_frozen_hits_fast_path_and_aspect_ratio_bails_early() {
        let mut root_style = Style::DEFAULT;
        root_style.display = Display::Flex;
        root_style.flex_direction = FlexDirection::Column;
        root_style.size = Size { width: length(320.0), height: length(600.0) };
        root_style.justify_content = JustifyContent::SPACE_BETWEEN;

        let mut styles = vec![root_style];
        let mut kids = Vec::new();
        let mut intrinsic = vec![Size::ZERO];
        for i in 0..8 {
            kids.push(NodeId::from((i + 1) as u64));
            styles.push(Style::DEFAULT); // flex_grow = 0.0, flex_shrink = 1.0, total 240 < 600 (trivial frozen)
            intrinsic.push(Size { width: 100.0, height: 30.0 });
        }
        let mut children = vec![kids];
        children.resize(9, Vec::new());

        let inputs = LayoutInput {
            run_mode: RunMode::PerformLayout,
            sizing_mode: SizingMode::InherentSize,
            axis: RequestedAxis::Both,
            known_dimensions: Size { width: Some(320.0), height: Some(600.0) },
            known_dimensions_are_definite: Size { width: true, height: true },
            parent_size: Size { width: Some(320.0), height: Some(600.0) },
            available_space: Size { width: AvailableSpace::Definite(320.0), height: AvailableSpace::Definite(600.0) },
            vertical_margins_are_collapsible: Line::FALSE,
        };

        let hits_before = fast_col_hits();
        let mut fast_tree = DiffTree::new(styles.clone(), children.clone(), intrinsic.clone(), true);
        let mut full_tree = DiffTree::new(styles.clone(), children.clone(), intrinsic.clone(), false);
        let fast_out = fast_tree.run_root(inputs);
        let ref_out = full_tree.run_root(inputs);

        assert_layouts_bit_equal("fixed_height_column_8_default", &fast_out, &ref_out, &fast_tree, &full_tree);
        assert_call_log_bit_equal("fixed_height_column_8_default", &fast_tree, &full_tree);
        assert!(fast_col_hits() > hits_before, "trivial frozen fixed-height column must hit fast path");

        // Early pre-scan bailout on an unsupported child (`aspect_ratio`) must issue zero extra calls.
        let mut ar_styles = styles;
        ar_styles[4].aspect_ratio = Some(2.0);
        let mut fast_ar = DiffTree::new(ar_styles.clone(), children.clone(), intrinsic.clone(), true);
        let mut full_ar = DiffTree::new(ar_styles, children, intrinsic, false);
        let out_far = fast_ar.run_root(inputs);
        let out_rar = full_ar.run_root(inputs);
        assert_layouts_bit_equal("fixed_height_column_ar_bail", &out_far, &out_rar, &fast_ar, &full_ar);
        assert_call_log_bit_equal("fixed_height_column_ar_bail", &fast_ar, &full_ar);
    }

    #[test]
    fn negative_zero_padding_border_and_sizes_match_bit_for_bit() {
        for dir in [FlexDirection::Column, FlexDirection::Row] {
            let mut root_style = Style::DEFAULT;
            root_style.display = Display::Flex;
            root_style.flex_direction = dir;
            root_style.padding = Rect::length(-0.0);
            root_style.border = Rect::length(-0.0);
            root_style.size = Size { width: length(200.0), height: crate::Dimension::auto() };

            let mut child = Style::DEFAULT;
            child.size = Size { width: length(-0.0), height: length(-0.0) };
            child.flex_shrink = 0.0;

            let styles = vec![root_style, child];
            let children = vec![vec![NodeId::from(1u64)], Vec::new()];
            let intrinsic = vec![Size::ZERO, Size::ZERO];
            let inputs = LayoutInput {
                run_mode: RunMode::PerformLayout,
                sizing_mode: SizingMode::InherentSize,
                axis: RequestedAxis::Both,
                known_dimensions: Size { width: Some(200.0), height: None },
                known_dimensions_are_definite: Size { width: true, height: true },
                parent_size: Size { width: Some(200.0), height: None },
                available_space: Size { width: AvailableSpace::Definite(200.0), height: AvailableSpace::MaxContent },
                vertical_margins_are_collapsible: Line::FALSE,
            };

            let mut fast_tree = DiffTree::new(styles.clone(), children.clone(), intrinsic.clone(), true);
            let mut full_tree = DiffTree::new(styles, children, intrinsic, false);
            let fast_out = fast_tree.run_root(inputs);
            let ref_out = full_tree.run_root(inputs);

            assert_layouts_bit_equal(&format!("neg_zero_{dir:?}"), &fast_out, &ref_out, &fast_tree, &full_tree);
        }
    }

    #[test]
    fn content_box_with_padding_and_border_hits_fast_path_and_matches_bit_for_bit() {
        for dir in [FlexDirection::Column, FlexDirection::Row] {
            let hits_before = if dir == FlexDirection::Column { fast_col_hits() } else { fast_row_hits() };
            let mut root_style = Style::DEFAULT;
            root_style.display = Display::Flex;
            root_style.flex_direction = dir;
            root_style.box_sizing = crate::BoxSizing::ContentBox;
            root_style.padding = Rect { left: length(7.0), right: length(11.0), top: length(5.0), bottom: length(9.0) };
            root_style.border = Rect { left: length(1.0), right: length(2.0), top: length(3.0), bottom: length(4.0) };
            root_style.gap = Size { width: length(6.0), height: length(4.0) };
            root_style.size = Size { width: length(260.0), height: crate::Dimension::auto() };

            let mut c1 = Style::DEFAULT;
            c1.box_sizing = crate::BoxSizing::ContentBox;
            c1.padding = Rect::length(4.0);
            c1.border = Rect::length(1.5);
            c1.size = Size { width: length(48.0), height: length(32.0) };
            c1.flex_shrink = 0.0;

            let mut c2 = Style::DEFAULT;
            c2.box_sizing = crate::BoxSizing::ContentBox;
            c2.padding = Rect { left: length(3.0), right: length(5.0), top: length(2.0), bottom: length(6.0) };
            c2.min_size = Size { width: length(40.0), height: length(20.0) };
            c2.max_size = Size { width: length(140.0), height: length(90.0) };
            c2.flex_grow = if dir == FlexDirection::Row { 1.0 } else { 0.0 };
            c2.flex_shrink = if dir == FlexDirection::Row { 1.0 } else { 0.0 };

            let styles = vec![root_style, c1, c2];
            let children = vec![vec![NodeId::from(1u64), NodeId::from(2u64)], Vec::new(), Vec::new()];
            let intrinsic = vec![Size::ZERO, Size::ZERO, Size { width: 90.0, height: 24.0 }];
            let inputs = LayoutInput {
                run_mode: RunMode::PerformLayout,
                sizing_mode: SizingMode::InherentSize,
                axis: RequestedAxis::Both,
                known_dimensions: Size { width: Some(281.0), height: None },
                known_dimensions_are_definite: Size { width: true, height: true },
                parent_size: Size { width: Some(320.0), height: None },
                available_space: Size { width: AvailableSpace::Definite(320.0), height: AvailableSpace::MaxContent },
                vertical_margins_are_collapsible: Line::FALSE,
            };

            let mut fast_tree = DiffTree::new(styles.clone(), children.clone(), intrinsic.clone(), true);
            let mut full_tree = DiffTree::new(styles, children, intrinsic, false);
            let fast_out = fast_tree.run_root(inputs);
            let ref_out = full_tree.run_root(inputs);

            assert_layouts_bit_equal(&format!("content_box_{dir:?}"), &fast_out, &ref_out, &fast_tree, &full_tree);
            let hits_after = if dir == FlexDirection::Column { fast_col_hits() } else { fast_row_hits() };
            assert!(hits_after > hits_before, "expected content-box {dir:?} to hit fast path");
        }
    }

    #[test]
    fn flex_scratch_handles_deep_nesting_wide_row_and_mid_pass_bailout() {
        // 1. Depth-64 alternating row/column nesting + wide 24-child row (> old INLINE_CAP 16).
        let mut styles = Vec::new();
        let mut children: Vec<Vec<NodeId>> = Vec::new();
        let mut intrinsic = Vec::new();

        for depth in 0..64 {
            let mut s = Style::DEFAULT;
            s.display = Display::Flex;
            s.flex_direction = if depth % 2 == 0 { FlexDirection::Column } else { FlexDirection::Row };
            s.padding = Rect::length(1.0);
            s.flex_shrink = 0.0;
            // Definite size at each level avoids exponential uncached re-probing in `DiffTree`.
            s.size = Size { width: length(600.0 - 2.0 * depth as f32), height: length(200.0 - 2.0 * depth as f32) };
            styles.push(s);
            children.push(vec![NodeId::from((depth + 1) as u64)]);
            intrinsic.push(Size::ZERO);
        }
        // Node 64: wide row with 24 children (hits try_compute_simple_row via FlexScratch).
        let mut wide_row = Style::DEFAULT;
        wide_row.display = Display::Flex;
        wide_row.flex_direction = FlexDirection::Row;
        wide_row.flex_shrink = 0.0;
        wide_row.size = Size { width: length(472.0), height: length(40.0) };
        wide_row.gap = Size { width: length(2.0), height: length(0.0) };
        styles.push(wide_row);
        let mut row_kids = Vec::new();
        for i in 0..24 {
            row_kids.push(NodeId::from((65 + i) as u64));
        }
        children.push(row_kids);
        intrinsic.push(Size::ZERO);
        for i in 0..24 {
            let mut item = Style::DEFAULT;
            item.size = Size { width: length(12.0 + (i % 4) as f32), height: length(20.0) };
            item.flex_grow = if i % 3 == 0 { 1.0 } else { 0.0 };
            styles.push(item);
            children.push(Vec::new());
            intrinsic.push(Size::ZERO);
        }

        let inputs = LayoutInput {
            run_mode: RunMode::PerformLayout,
            sizing_mode: SizingMode::InherentSize,
            axis: RequestedAxis::Both,
            known_dimensions: Size { width: Some(600.0), height: None },
            known_dimensions_are_definite: Size { width: true, height: true },
            parent_size: Size { width: Some(600.0), height: None },
            available_space: Size { width: AvailableSpace::Definite(600.0), height: AvailableSpace::MaxContent },
            vertical_margins_are_collapsible: Line::FALSE,
        };
        let row_hits_before = fast_row_hits();
        let mut fast_tree = DiffTree::new(styles.clone(), children.clone(), intrinsic.clone(), true);
        let mut full_tree = DiffTree::new(styles, children, intrinsic, false);
        let fast_out = fast_tree.run_root(inputs);
        let ref_out = full_tree.run_root(inputs);
        assert_layouts_bit_equal("deep_64_and_wide_row_24", &fast_out, &ref_out, &fast_tree, &full_tree);
        assert!(fast_row_hits() > row_hits_before, "wide 24-child row must hit fast path");
        assert!(fast_tree.flex_scratch.row_items.is_empty());
        assert!(fast_tree.flex_scratch.col_items.is_empty());
        assert!(fast_tree.flex_scratch.child_ids.is_empty());

        // 2. Mid-pass bailout AFTER child calls have already executed and used FlexScratch:
        //    an auto-height column with `min-height: 200px` and flexible child (`flex_grow: 1`)
        //    passes pre-scan (because `known_dimensions.height` is `None`), executes Pass 1 child
        //    calls (including a nested simple row child), then discovers `used_flex_factor < inner_main`
        //    and bails out to `compute_preliminary_full`. FlexScratch must truncate cleanly!
        let mut col = Style::DEFAULT;
        col.display = Display::Flex;
        col.flex_direction = FlexDirection::Column;
        col.size = Size { width: length(200.0), height: crate::Dimension::auto() };
        col.min_size = Size { width: LengthPercentageAuto::auto(), height: LengthPercentageAuto::length(200.0) };

        let mut nested_row = Style::DEFAULT;
        nested_row.display = Display::Flex;
        nested_row.flex_direction = FlexDirection::Row;
        nested_row.flex_grow = 1.0;

        let mut leaf = Style::DEFAULT;
        leaf.size = Size { width: length(40.0), height: length(30.0) };

        let b_styles = vec![col, nested_row, leaf];
        let b_children = vec![vec![NodeId::from(1u64)], vec![NodeId::from(2u64)], Vec::new()];
        let b_intrinsic = vec![Size::ZERO, Size::ZERO, Size::ZERO];
        let b_inputs = LayoutInput {
            run_mode: RunMode::PerformLayout,
            sizing_mode: SizingMode::InherentSize,
            axis: RequestedAxis::Both,
            known_dimensions: Size { width: Some(200.0), height: None },
            known_dimensions_are_definite: Size { width: true, height: true },
            parent_size: Size { width: Some(200.0), height: None },
            available_space: Size { width: AvailableSpace::Definite(200.0), height: AvailableSpace::MaxContent },
            vertical_margins_are_collapsible: Line::FALSE,
        };
        let mut fast_b = DiffTree::new(b_styles.clone(), b_children.clone(), b_intrinsic.clone(), true);
        let mut full_b = DiffTree::new(b_styles, b_children, b_intrinsic, false);
        let out_fb = fast_b.run_root(b_inputs);
        let out_rb = full_b.run_root(b_inputs);
        assert_layouts_bit_equal("bailout_after_child_calls", &out_fb, &out_rb, &fast_b, &full_b);
        assert!(fast_b.flex_scratch.row_items.is_empty());
        assert!(fast_b.flex_scratch.col_items.is_empty());
        assert!(fast_b.flex_scratch.child_ids.is_empty());
    }

    #[test]
    fn flexing_columns_match_full_layout_and_call_sequence_across_144_cases() {
        let heights = [Some(120.0), Some(240.0), Some(420.0), None];
        let justifies = [JustifyContent::FLEX_START, JustifyContent::CENTER, JustifyContent::SPACE_BETWEEN];
        let aligns = [AlignItems::STRETCH, AlignItems::FLEX_START, AlignItems::CENTER];
        let overflows = [Overflow::Visible, Overflow::Scroll];
        let modes = [
            (RunMode::PerformLayout, RequestedAxis::Both),
            (RunMode::ComputeSize, RequestedAxis::Vertical),
            (RunMode::ComputeSize, RequestedAxis::Both),
        ];

        let mut cases = 0usize;
        let mut expected_hits = 0usize;
        let hits_before = fast_col_hits();

        for (hi, &kh) in heights.iter().enumerate() {
            for &jc in &justifies {
                for &ai in &aligns {
                    for &ov in &overflows {
                        for &(run_mode, axis) in &modes {
                            let mut root = Style::DEFAULT;
                            root.display = Display::Flex;
                            root.flex_direction = FlexDirection::Column;
                            root.justify_content = jc;
                            root.align_items = ai;
                            root.gap = Size { width: length(4.0), height: length(6.0) };
                            root.padding = Rect { left: length(8.0), right: length(6.0), top: length(5.0), bottom: length(7.0) };
                            if kh.is_none() && hi == 3 {
                                root.min_size = Size {
                                    width: LengthPercentageAuto::auto(),
                                    height: LengthPercentageAuto::length(260.0),
                                };
                            }

                            // Child 1: growing item with max-height violation.
                            let mut c1 = Style::DEFAULT;
                            c1.flex_grow = 2.0;
                            c1.flex_shrink = 1.0;
                            c1.flex_basis = crate::Dimension::length(60.0);
                            c1.max_size = Size {
                                width: LengthPercentageAuto::auto(),
                                height: LengthPercentageAuto::length(110.0),
                            };

                            // Child 2: shrinking item exercising LAZY_MIN_MAIN (`size.height` <= `flex_basis`)
                            // and `Overflow::Scroll` (automatic min-height = 0).
                            let mut c2 = Style::DEFAULT;
                            c2.size = Size { width: crate::Dimension::auto(), height: length(90.0) };
                            c2.flex_grow = 0.5;
                            c2.flex_shrink = 2.0;
                            c2.overflow = Point { x: ov, y: ov };
                            c2.margin = Rect { left: length(2.0), right: length(3.0), top: length(4.0), bottom: length(5.0) };

                            // Child 3: auto-sized item with explicit min-height.
                            let mut c3 = Style::DEFAULT;
                            c3.min_size = Size {
                                width: LengthPercentageAuto::auto(),
                                height: LengthPercentageAuto::length(35.0),
                            };
                            c3.flex_grow = 1.0;
                            c3.flex_shrink = 1.0;

                            // Child 4: inflexible fixed box.
                            let mut c4 = Style::DEFAULT;
                            c4.size = Size { width: length(70.0), height: length(45.0) };
                            c4.flex_grow = 0.0;
                            c4.flex_shrink = 0.0;
                            c4.align_self = Some(AlignSelf::FLEX_END);

                            let styles = vec![root, c1, c2, c3, c4];
                            let children = vec![
                                vec![NodeId::from(1u64), NodeId::from(2u64), NodeId::from(3u64), NodeId::from(4u64)],
                                Vec::new(),
                                Vec::new(),
                                Vec::new(),
                                Vec::new(),
                            ];
                            let intrinsic = vec![
                                Size::ZERO,
                                Size { width: 80.0, height: 40.0 },
                                Size { width: 120.0, height: 55.0 },
                                Size { width: 90.0, height: 25.0 },
                                Size::ZERO,
                            ];

                            let inputs = LayoutInput {
                                run_mode,
                                sizing_mode: SizingMode::ContentSize,
                                axis,
                                known_dimensions: Size { width: Some(260.0), height: kh },
                                known_dimensions_are_definite: Size { width: true, height: kh.is_some() },
                                parent_size: Size { width: Some(260.0), height: kh },
                                available_space: Size {
                                    width: AvailableSpace::Definite(260.0),
                                    height: kh.map_or(AvailableSpace::MaxContent, AvailableSpace::Definite),
                                },
                                vertical_margins_are_collapsible: Line::FALSE,
                            };

                            let label = format!("flex_col_{cases}");
                            let mut fast_tree = DiffTree::new(styles.clone(), children.clone(), intrinsic.clone(), true);
                            let mut full_tree = DiffTree::new(styles, children, intrinsic, false);
                            let fast_out = fast_tree.run_root(inputs);
                            let ref_out = full_tree.run_root(inputs);

                            assert_layouts_bit_equal(&label, &fast_out, &ref_out, &fast_tree, &full_tree);
                            assert_call_log_bit_equal(&label, &fast_tree, &full_tree);
                            cases += 1;
                            if !(run_mode == RunMode::ComputeSize && kh.is_some()) {
                                expected_hits += 1;
                            }
                        }
                    }
                }
            }
        }
        assert!(cases >= 144);
        assert_eq!(
            fast_col_hits() - hits_before,
            expected_hits,
            "every non-short-circuited flexing column case must hit fast path"
        );
    }

    #[test]
    fn unknown_width_columns_match_full_layout_and_call_sequence_across_108_cases() {
        let avail_ws = [AvailableSpace::Definite(220.0), AvailableSpace::MinContent, AvailableSpace::MaxContent];
        let known_hs = [None, Some(180.0)];
        let aligns = [AlignItems::STRETCH, AlignItems::FLEX_START, AlignItems::CENTER];
        let align_contents = [AlignContent::STRETCH, AlignContent::CENTER];
        let modes = [
            (RunMode::ComputeSize, RequestedAxis::Horizontal),
            (RunMode::ComputeSize, RequestedAxis::Both),
            (RunMode::PerformLayout, RequestedAxis::Both),
        ];

        let mut cases = 0usize;
        let hits_before = fast_col_hits();

        for &aw in &avail_ws {
            for &kh in &known_hs {
                for &ai in &aligns {
                    for &ac in &align_contents {
                        for &(run_mode, axis) in &modes {
                            for with_min_max_w in [false, true] {
                                let mut root = Style::DEFAULT;
                                root.display = Display::Flex;
                                root.flex_direction = FlexDirection::Column;
                                root.align_items = ai;
                                root.align_content = ac;
                                root.gap = Size { width: length(0.0), height: length(4.0) };
                                root.padding = Rect::length(6.0);
                                if with_min_max_w {
                                    root.min_size = Size {
                                        width: LengthPercentageAuto::length(140.0),
                                        height: LengthPercentageAuto::auto(),
                                    };
                                    root.max_size = Size {
                                        width: LengthPercentageAuto::length(260.0),
                                        height: LengthPercentageAuto::auto(),
                                    };
                                }

                                let mut c1 = Style::DEFAULT;
                                c1.flex_grow = 1.0;
                                c1.margin = Rect { left: length(4.0), right: length(2.0), top: length(1.0), bottom: length(1.0) };

                                let mut c2 = Style::DEFAULT;
                                c2.size = Size { width: length(90.0), height: length(30.0) };
                                c2.align_self = Some(AlignSelf::FLEX_END);

                                let mut c3 = Style::DEFAULT;
                                c3.min_size = Size {
                                    width: LengthPercentageAuto::length(50.0),
                                    height: LengthPercentageAuto::auto(),
                                };
                                c3.max_size = Size {
                                    width: LengthPercentageAuto::length(160.0),
                                    height: LengthPercentageAuto::auto(),
                                };

                                let styles = vec![root, c1, c2, c3];
                                let children = vec![
                                    vec![NodeId::from(1u64), NodeId::from(2u64), NodeId::from(3u64)],
                                    Vec::new(),
                                    Vec::new(),
                                    Vec::new(),
                                ];
                                let intrinsic = vec![
                                    Size::ZERO,
                                    Size { width: 180.0, height: 20.0 },
                                    Size::ZERO,
                                    Size { width: 110.0, height: 24.0 },
                                ];

                                let inputs = LayoutInput {
                                    run_mode,
                                    sizing_mode: SizingMode::ContentSize,
                                    axis,
                                    known_dimensions: Size { width: None, height: kh },
                                    known_dimensions_are_definite: Size { width: false, height: kh.is_some() },
                                    parent_size: Size { width: Some(300.0), height: kh },
                                    available_space: Size {
                                        width: aw,
                                        height: kh.map_or(AvailableSpace::MaxContent, AvailableSpace::Definite),
                                    },
                                    vertical_margins_are_collapsible: Line::FALSE,
                                };

                                let label = format!("unknown_w_col_{cases}");
                                let mut fast_tree =
                                    DiffTree::new(styles.clone(), children.clone(), intrinsic.clone(), true);
                                let mut full_tree = DiffTree::new(styles, children, intrinsic, false);
                                let fast_out = fast_tree.run_root(inputs);
                                let ref_out = full_tree.run_root(inputs);

                                assert_layouts_bit_equal(&label, &fast_out, &ref_out, &fast_tree, &full_tree);
                                assert_call_log_bit_equal(&label, &fast_tree, &full_tree);
                                cases += 1;
                            }
                        }
                    }
                }
            }
        }
        assert!(cases >= 108);
        assert_eq!(fast_col_hits() - hits_before, cases, "every unknown-width column case must hit fast path");
    }

    #[test]
    fn rtl_row_and_column_match_full_layout_and_call_sequence_across_160_cases() {
        let dirs = [FlexDirection::Row, FlexDirection::Column];
        let justifies = [
            JustifyContent::FLEX_START,
            JustifyContent::FLEX_END,
            JustifyContent::CENTER,
            JustifyContent::SPACE_BETWEEN,
        ];
        let aligns = [
            AlignItems::STRETCH,
            AlignItems::FLEX_START,
            AlignItems::FLEX_END,
            AlignItems::CENTER,
            AlignItems::SAFE_END,
        ];
        let overflows = [Overflow::Visible, Overflow::Scroll];
        let child_dirs = [Direction::Rtl, Direction::Ltr];

        let mut cases = 0usize;
        let row_hits_before = fast_row_hits();
        let col_hits_before = fast_col_hits();

        for &dir in &dirs {
            for &jc in &justifies {
                for &ai in &aligns {
                    for &ov in &overflows {
                        for &cdir in &child_dirs {
                            let mut root = Style::DEFAULT;
                            root.display = Display::Flex;
                            root.flex_direction = dir;
                            root.direction = Direction::Rtl;
                            root.justify_content = jc;
                            root.align_items = ai;
                            root.overflow = Point { x: ov, y: ov };
                            root.padding =
                                Rect { left: length(11.0), right: length(7.0), top: length(5.0), bottom: length(9.0) };
                            root.border =
                                Rect { left: length(2.0), right: length(3.0), top: length(1.0), bottom: length(2.0) };
                            root.gap = Size { width: length(6.0), height: length(4.0) };

                            let mut c1 = Style::DEFAULT;
                            c1.direction = cdir;
                            c1.size = Size { width: length(60.0), height: length(30.0) };
                            c1.margin =
                                Rect { left: length(4.0), right: length(8.0), top: length(2.0), bottom: length(6.0) };
                            c1.align_self = Some(AlignSelf::SELF_START);
                            c1.flex_shrink = 0.0;

                            let mut c2 = Style::DEFAULT;
                            c2.direction = cdir;
                            c2.size = Size { width: length(190.0), height: length(40.0) };
                            c2.margin =
                                Rect { left: length(5.0), right: length(3.0), top: length(1.0), bottom: length(3.0) };
                            c2.align_self = Some(AlignSelf::SELF_END);
                            c2.flex_shrink = 0.0;

                            let mut c3 = Style::DEFAULT;
                            c3.direction = Direction::Rtl;
                            c3.flex_grow = 1.0;
                            c3.margin = Rect::length(2.0);

                            let styles = vec![root, c1, c2, c3];
                            let children = vec![
                                vec![NodeId::from(1u64), NodeId::from(2u64), NodeId::from(3u64)],
                                Vec::new(),
                                Vec::new(),
                                Vec::new(),
                            ];
                            let intrinsic = vec![
                                Size::ZERO,
                                Size::ZERO,
                                Size::ZERO,
                                Size { width: 50.0, height: 22.0 },
                            ];
                            let inputs = LayoutInput {
                                run_mode: RunMode::PerformLayout,
                                sizing_mode: SizingMode::InherentSize,
                                axis: RequestedAxis::Both,
                                known_dimensions: Size { width: Some(180.0), height: Some(160.0) },
                                known_dimensions_are_definite: Size { width: true, height: true },
                                parent_size: Size { width: Some(180.0), height: Some(160.0) },
                                available_space: Size {
                                    width: AvailableSpace::Definite(180.0),
                                    height: AvailableSpace::Definite(160.0),
                                },
                                vertical_margins_are_collapsible: Line::FALSE,
                            };

                            let label = format!("rtl_{dir:?}_{cases}");
                            let mut fast_tree =
                                DiffTree::new(styles.clone(), children.clone(), intrinsic.clone(), true);
                            let mut full_tree = DiffTree::new(styles, children, intrinsic, false);
                            let fast_out = fast_tree.run_root(inputs);
                            let ref_out = full_tree.run_root(inputs);

                            assert_layouts_bit_equal(&label, &fast_out, &ref_out, &fast_tree, &full_tree);
                            assert_call_log_bit_equal(&label, &fast_tree, &full_tree);
                            cases += 1;
                        }
                    }
                }
            }
        }
        assert_eq!(cases, 160);
        assert_eq!(fast_row_hits() - row_hits_before, 80, "all 80 RTL rows must hit fast path");
        assert_eq!(fast_col_hits() - col_hits_before, 80, "all 80 RTL columns must hit fast path");
    }

    #[test]
    fn stretch_in_unknown_cross_false_matches_full_flexbox_bit_for_bit() {
        let mut col_root = Style::DEFAULT;
        col_root.display = Display::Flex;
        col_root.flex_direction = FlexDirection::Column;
        col_root.align_items = AlignItems::STRETCH;
        col_root.gap = Size { width: length(0.0), height: length(2.0) };

        let mut row_root = Style::DEFAULT;
        row_root.display = Display::Flex;
        row_root.flex_direction = FlexDirection::Row;
        row_root.align_items = AlignItems::STRETCH;
        row_root.gap = Size { width: length(4.0), height: length(0.0) };

        let mut c1 = Style::DEFAULT;
        c1.flex_grow = 0.0;
        let mut c2 = Style::DEFAULT;
        c2.flex_grow = 1.0;
        c2.flex_shrink = 1.0;

        for (name, root, inputs) in [
            (
                "unknown_width_col_fit_content",
                col_root,
                LayoutInput {
                    run_mode: RunMode::ComputeSize,
                    sizing_mode: SizingMode::ContentSize,
                    axis: RequestedAxis::Horizontal,
                    known_dimensions: Size::NONE,
                    known_dimensions_are_definite: Size { width: false, height: false },
                    parent_size: Size::NONE,
                    available_space: Size {
                        width: AvailableSpace::Definite(332.0),
                        height: AvailableSpace::Definite(908.0),
                    },
                    vertical_margins_are_collapsible: Line::FALSE,
                },
            ),
            (
                "unknown_height_row_fit_content",
                row_root,
                LayoutInput {
                    run_mode: RunMode::PerformLayout,
                    sizing_mode: SizingMode::InherentSize,
                    axis: RequestedAxis::Both,
                    known_dimensions: Size { width: Some(200.0), height: None },
                    known_dimensions_are_definite: Size { width: true, height: false },
                    parent_size: Size { width: Some(200.0), height: None },
                    available_space: Size {
                        width: AvailableSpace::Definite(200.0),
                        height: AvailableSpace::Definite(120.0),
                    },
                    vertical_margins_are_collapsible: Line::FALSE,
                },
            ),
        ] {
            let styles = vec![root, c1.clone(), c2.clone()];
            let children = vec![vec![NodeId::from(1u64), NodeId::from(2u64)], Vec::new(), Vec::new()];
            let intrinsic = vec![
                Size::ZERO,
                Size { width: 80.0, height: 18.0 },
                Size { width: 140.0, height: 18.0 },
            ];
            let mut fast_tree = DiffTree::new(styles.clone(), children.clone(), intrinsic.clone(), true);
            fast_tree.stretch_in_unknown_cross = false;
            let mut full_tree = DiffTree::new(styles, children, intrinsic, false);
            full_tree.stretch_in_unknown_cross = false;

            let fast_out = fast_tree.run_root(inputs);
            let ref_out = full_tree.run_root(inputs);

            assert_layouts_bit_equal(name, &fast_out, &ref_out, &fast_tree, &full_tree);
            assert_call_log_bit_equal(name, &fast_tree, &full_tree);
            // Verify Step E did not pass definite cross size to stretched children.
            for (nid, inp) in &fast_tree.call_log {
                if *nid != NodeId::from(0u64) && inp.run_mode == RunMode::ComputeSize {
                    if name.starts_with("unknown_width_col") {
                        assert_eq!(inp.known_dimensions.width, None, "{name}: child {nid:?} must not stretch width");
                    } else {
                        assert_eq!(inp.known_dimensions.height, None, "{name}: child {nid:?} must not stretch height");
                    }
                }
            }
        }
    }
}
