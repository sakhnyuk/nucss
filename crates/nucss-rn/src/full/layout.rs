//! Taffy island layout engine for `crates/nucss-rn` (`--features full`).
//!
//! Lays out contiguous `CssView` subtrees in a single Rust Taffy pass with zero Yoga crossings
//! between nested `CssView` nodes, delegating only direct foreign leaves (e.g. `<Text>`,
//! `<Image>`, `<LiquidGlassView>`, `<RNSVGSvgView>`) to the host `NucRnMeasureFn` callback.
//! Outputs unrounded `f32` frames so the Fabric host can snap to `1 / pointScaleFactor`.

use std::slice;

use css_layout::{
    CONTAINER_PASSES, Calcs, ContainerStyle, apply_size_containment, can_canonicalize_auto_height,
    can_speculate_style,
};
use css_match::FxHashMap;
use css_schema::ContainerType;
use taffy::{
    AvailableSpace, BlockContext, CacheTree, CalcHandle, CoreStyle, DetailedGridInfo,
    DetailedLayoutInfo, Display, Layout, LayoutBlockContainer, LayoutContainingBlock,
    LayoutFlexboxContainer, LayoutGridContainer, LayoutInput, LayoutOutput, LayoutPartialTree,
    LayoutStyle, NodeId, Overflow, RunMode, Size, StyleFlags, TraversePartialTree, TraverseTree,
};

use crate::engine::NucRnEngine;
use crate::full::{
    FullNodeData, invalidate_layout_up, is_taffy_island_root, rebuild_layout_children,
};
use crate::node::{ComponentKind, NO_NODE, NodeFlags};
use crate::patch::{
    NUC_RN_CSS_VIEW_FLAG_HAS_Z_INDEX, NUC_RN_CSS_VIEW_FLAG_NATIVE_PAINT,
    NUC_RN_CSS_VIEW_FLAG_YOGA_BLOCK, NUC_RN_CSS_VIEW_FLAG_YOGA_PASSTHROUGH,
    NUC_RN_FRAME_FLAG_CONTENTS,
    NUC_RN_FRAME_FLAG_CSS_VIEW, NUC_RN_FRAME_FLAG_FORMS_VIEW,
    NUC_RN_FRAME_FLAG_HIDDEN, NUC_RN_FRAME_FLAG_OOF_HOISTED, NUC_RN_LAYOUT_FLAG_MEASURE_ONLY,
    NUC_RN_SPACE_DEFINITE, NUC_RN_SPACE_MAX_CONTENT, NUC_RN_SPACE_MIN_CONTENT, NucRnCssViewMeta,
    NucRnIslandResult, NucRnLayoutFrame, NucRnSize,
};
use crate::tree::{ROOT_IDX, Tree};

#[inline(always)]
fn to_node_id(idx: u32) -> NodeId {
    NodeId::from(u64::from(idx))
}

#[inline(always)]
fn from_node_id(id: NodeId) -> u32 {
    u64::from(id) as u32
}

#[inline]
fn decode_avail_space(val: f32, mode: u8) -> AvailableSpace {
    match mode {
        NUC_RN_SPACE_MIN_CONTENT => AvailableSpace::MinContent,
        NUC_RN_SPACE_MAX_CONTENT => AvailableSpace::MaxContent,
        _ => {
            if val.is_finite() {
                AvailableSpace::Definite(val.max(0.0))
            } else {
                AvailableSpace::MaxContent
            }
        }
    }
}

#[inline]
fn encode_avail_space(space: AvailableSpace) -> (f32, u8) {
    match space {
        AvailableSpace::Definite(v) => (v, NUC_RN_SPACE_DEFINITE),
        AvailableSpace::MinContent => (f32::NAN, NUC_RN_SPACE_MIN_CONTENT),
        AvailableSpace::MaxContent => (f32::NAN, NUC_RN_SPACE_MAX_CONTENT),
    }
}

#[inline]
fn sanitize_extent(v: f32) -> f32 {
    if v.is_finite() && v >= 0.0 { v } else { 0.0 }
}

/// Iterator over a node's layout children as `taffy::NodeId`s.
pub(crate) struct ChildIds<'a>(slice::Iter<'a, u32>);

impl Iterator for ChildIds<'_> {
    type Item = NodeId;

    #[inline]
    fn next(&mut self) -> Option<NodeId> {
        self.0.next().map(|&idx| to_node_id(idx))
    }
}

/// Single Taffy pass over one `CssView` island (zero TLS, zero `unsafe`).
struct IslandRun<'a, M>
where
    M: FnMut(i32, f32, f32, f32, f32, u8, u8) -> NucRnSize,
{
    tree: &'a mut Tree,
    calcs: &'a Calcs,
    root: NodeId,
    /// Border-box known dimensions supplied by the host for the island root (overrides
    /// `LayoutInput::known_dimensions` without mutating `LayoutStyle::size`).
    root_known: Size<Option<f32>>,
    default_style: &'a LayoutStyle,
    default_detailed: &'a DetailedLayoutInfo,
    flex_scratch: Option<taffy::FlexScratch>,
    measure_fn: &'a mut M,
    allow_speculative: bool,
    allow_semantic_hit: bool,
    measure_only: bool,
    /// Captured border-box root size when `measure_only == true` (never written into `FullNodeData`).
    measured_root_size: Size<f32>,
}

impl<'a, M> IslandRun<'a, M>
where
    M: FnMut(i32, f32, f32, f32, f32, u8, u8) -> NucRnSize,
{
    #[inline(always)]
    fn full(&self, idx: u32) -> Option<&FullNodeData> {
        self.tree.node(idx).full.as_deref()
    }

    #[inline(always)]
    fn full_mut(&mut self, idx: u32) -> &mut FullNodeData {
        self.tree
            .node_mut(idx)
            .full
            .get_or_insert_with(|| Box::new(FullNodeData::default()))
    }

    #[inline(always)]
    fn style(&self, n: NodeId) -> &LayoutStyle {
        let idx = from_node_id(n);
        self.full(idx)
            .map_or(self.default_style, |f| &f.layout_style)
    }

    #[inline(always)]
    fn apply_root_known(&self, n: NodeId, inputs: &mut LayoutInput) {
        if n == self.root {
            if let Some(kw) = self.root_known.width {
                inputs.known_dimensions.width = Some(kw);
            } else if self.measure_only && inputs.available_space.width.is_definite() {
                // Yoga AtMost is a flex item's width limit. compute_root_layout
                // assumes an independent block root and stretches auto width to
                // that limit. Let the block algorithm measure the contents while
                // keeping the containing width for percentages and wrapping.
                let parent = self.tree.node(from_node_id(n)).parent;
                let style = self.style(n);
                if parent != NO_NODE && parent != ROOT_IDX
                    && self.tree.node(parent).kind != ComponentKind::CssView
                    && style.is_block() && style.size().width.is_auto()
                    && !style.position().is_out_of_flow()
                {
                    inputs.known_dimensions.width = None;
                }
            }
            if let Some(kh) = self.root_known.height {
                inputs.known_dimensions.height = Some(kh);
            }
        }
    }

    #[inline(always)]
    fn layout_children(&self, idx: u32) -> &[u32] {
        let node = self.tree.node(idx);
        if node.kind != ComponentKind::CssView {
            return &[];
        }
        if let Some(full) = node.full.as_deref()
            && full.has_custom_layout_children
        {
            return &full.layout_children;
        }
        &node.children
    }

    #[inline(always)]
    fn is_foreign_leaf(&self, idx: u32) -> bool {
        self.tree.node(idx).kind != ComponentKind::CssView
    }

    #[inline]
    fn canonicalize_auto_height(&self, n: NodeId, cached_inputs: &mut LayoutInput) {
        if cached_inputs.known_dimensions.height.is_none()
            && cached_inputs.available_space.height.is_definite()
        {
            let idx = from_node_id(n);
            let has_children = !self.layout_children(idx).is_empty();
            if can_canonicalize_auto_height(self.style(n), has_children, true) {
                cached_inputs.available_space.height = AvailableSpace::MaxContent;
            }
        }
    }

    fn compute_node(
        &mut self,
        n: NodeId,
        mut inputs: LayoutInput,
        block_ctx: Option<&mut BlockContext<'_>>,
    ) -> LayoutOutput {
        self.apply_root_known(n, &mut inputs);
        inputs.parent_size = inputs.parent_size.map(|v| v.map(|v| v.max(0.0)));
        if inputs.available_space.height == AvailableSpace::MinContent {
            inputs.available_space.height = AvailableSpace::MaxContent;
        }
        if inputs.run_mode == RunMode::PerformHiddenLayout {
            return taffy::compute_hidden_layout(self, n);
        }

        let mut cached_inputs = inputs;
        self.canonicalize_auto_height(n, &mut cached_inputs);

        taffy::compute_cached_layout(self, n, cached_inputs, |run, n, inputs| {
            let idx = from_node_id(n);
            let ct = run
                .full(idx)
                .map_or(ContainerType::Normal, |f| f.container_type);
            let inputs = if ct != ContainerType::Normal {
                let saved_spec = run.allow_speculative;
                let saved_sem = run.allow_semantic_hit;
                run.allow_speculative = false;
                run.allow_semantic_hit = false;
                let calcs = run.calcs;
                let out = apply_size_containment(run.style(n), ct, inputs, |h, b| {
                    calcs.resolve(h, b)
                });
                run.allow_speculative = saved_spec;
                run.allow_semantic_hit = saved_sem;
                out
            } else {
                inputs
            };

            let display = run.style(n).display();
            let has_children = !run.layout_children(idx).is_empty();
            let mut output = match (display, has_children) {
                (Display::None, _) => taffy::compute_hidden_layout(run, n),
                (Display::Block, true) => taffy::compute_block_layout(run, n, inputs, block_ctx),
                (Display::FlowRoot, true) => taffy::compute_block_layout(run, n, inputs, None),
                (Display::Flex, true) => taffy::compute_flexbox_layout(run, n, inputs),
                (Display::Grid, true) => taffy::compute_grid_layout(run, n, inputs),
                (_, false) => run.measure_leaf(n, inputs),
            };

            let has_hoisted = run.full(idx).is_some_and(|f| !f.hoisted.is_empty());
            if !run.measure_only
                && inputs.run_mode == RunMode::PerformLayout
                && (!output.oof_candidates.is_empty() || has_hoisted)
            {
                taffy::compute_oof_layout(run, n, &mut output);
            }
            output
        })
    }

    fn measure_leaf(&mut self, n: NodeId, inputs: LayoutInput) -> LayoutOutput {
        let idx = from_node_id(n);
        let node = self.tree.node(idx);
        let style: &LayoutStyle = node
            .full
            .as_deref()
            .map_or(self.default_style, |f| &f.layout_style);
        let calcs = self.calcs;

        if node.kind != ComponentKind::CssView {
            let tag = node.tag;
            // Compute the exact content-box inset that `compute_leaf_layout_with_overflow` strips
            // before calling the measure closure and re-adds afterward so we can convert cleanly
            // between Taffy's content-box measure closure and `NucRnMeasureFn`'s border-box ABI.
            let padding = style.resolved_padding(inputs.parent_size.width, |h, b| calcs.resolve(h, b));
            let border = style.resolved_border(inputs.parent_size.width, |h, b| calcs.resolve(h, b));
            let scrollbar_gutter = style.overflow().transpose().map(|overflow| match overflow {
                Overflow::Scroll => style.scrollbar_width(),
                _ => 0.0,
            });
            let inset = Size {
                width: padding.horizontal_axis_sum() + border.horizontal_axis_sum() + scrollbar_gutter.x,
                height: padding.vertical_axis_sum() + border.vertical_axis_sum() + scrollbar_gutter.y,
            };

            let measure_fn = &mut self.measure_fn;
            let mut output = taffy::compute_leaf_layout_with_overflow(
                inputs,
                style,
                |h, b| calcs.resolve(h, b),
                |known, available| {
                    let kw = known.width.map_or(f32::NAN, |w| w + inset.width);
                    let kh = known.height.map_or(f32::NAN, |h| h + inset.height);
                    let (aw, aw_mode) = encode_avail_space(
                        available.width.map_definite_value(|w| w + inset.width),
                    );
                    let (ah, ah_mode) = encode_avail_space(
                        available.height.map_definite_value(|h| h + inset.height),
                    );
                    let measured = (measure_fn)(tag, kw, kh, aw, ah, aw_mode, ah_mode);
                    Size {
                        width: known.width.unwrap_or_else(|| {
                            (sanitize_extent(measured.width) - inset.width).max(0.0)
                        }),
                        height: known.height.unwrap_or_else(|| {
                            (sanitize_extent(measured.height) - inset.height).max(0.0)
                        }),
                    }
                },
                false,
            );
            if inputs.run_mode == RunMode::PerformLayout && inputs.known_dimensions.height.is_none()
            {
                output.depended_on_indefinite_height = true;
            }
            return output;
        }

        taffy::compute_leaf_layout_with_overflow(
            inputs,
            style,
            |h, b| calcs.resolve(h, b),
            |_, _| Size::ZERO,
            false,
        )
    }
}

impl<M> TraversePartialTree for IslandRun<'_, M>
where
    M: FnMut(i32, f32, f32, f32, f32, u8, u8) -> NucRnSize,
{
    type ChildIter<'a>
        = ChildIds<'a>
    where
        Self: 'a;

    fn child_ids(&self, parent: NodeId) -> Self::ChildIter<'_> {
        ChildIds(self.layout_children(from_node_id(parent)).iter())
    }

    fn child_count(&self, parent: NodeId) -> usize {
        self.layout_children(from_node_id(parent)).len()
    }

    fn get_child_id(&self, parent: NodeId, index: usize) -> NodeId {
        to_node_id(self.layout_children(from_node_id(parent))[index])
    }
}

impl<M> TraverseTree for IslandRun<'_, M> where
    M: FnMut(i32, f32, f32, f32, f32, u8, u8) -> NucRnSize
{
}

impl<M> LayoutPartialTree for IslandRun<'_, M>
where
    M: FnMut(i32, f32, f32, f32, f32, u8, u8) -> NucRnSize,
{
    type CoreContainerStyle<'a>
        = ContainerStyle<'a>
    where
        Self: 'a;
    type CustomIdent = <LayoutStyle as CoreStyle>::CustomIdent;

    fn get_core_container_style(&self, n: NodeId) -> Self::CoreContainerStyle<'_> {
        let idx = from_node_id(n);
        let contains_oof = self.full(idx).is_some_and(|f| f.facts.contains_oof);
        ContainerStyle::new(self.style(n), contains_oof)
    }

    fn set_unrounded_layout(&mut self, n: NodeId, layout: &Layout) {
        if self.measure_only {
            if n == self.root {
                self.measured_root_size = layout.size;
            }
            return;
        }
        let idx = from_node_id(n);
        let full = self.full_mut(idx);
        full.layout = *layout;
    }

    fn resolve_calc_value(&self, val: CalcHandle, basis: f32) -> f32 {
        self.calcs.resolve(val, basis)
    }

    fn calc_is_content_based(&self, val: CalcHandle) -> bool {
        self.calcs
            .expr(val)
            .and_then(|e| e.size_basis())
            .is_some_and(|b| b != css_schema::SizeBasis::Stretch)
    }

    fn calc_is_auto(&self, val: CalcHandle) -> bool {
        self.calcs.expr(val).and_then(|e| e.size_basis()) == Some(css_schema::SizeBasis::Auto)
    }

    fn resolve_calc_with_size(&self, val: CalcHandle, basis: f32, size: f32) -> f32 {
        self.calcs.resolve_with_size(val, basis, size)
    }

    fn compute_child_layout(&mut self, n: NodeId, inputs: LayoutInput) -> LayoutOutput {
        self.compute_node(n, inputs, None)
    }

    fn compute_child_size(&mut self, n: NodeId, inputs: LayoutInput) -> Size<f32> {
        if inputs.run_mode == RunMode::ComputeSize {
            let mut cached_inputs = inputs;
            cached_inputs.parent_size = cached_inputs.parent_size.map(|v| v.map(|v| v.max(0.0)));
            if cached_inputs.available_space.height == AvailableSpace::MinContent {
                cached_inputs.available_space.height = AvailableSpace::MaxContent;
            }
            self.canonicalize_auto_height(n, &mut cached_inputs);
            if let Some(full) = self.full(from_node_id(n))
                && let Some(size) = full.cache.get_size(&cached_inputs)
            {
                return size;
            }
        }
        self.compute_node(n, inputs, None).size
    }

    #[inline(always)]
    fn needs_scrollable_overflow(&self, _node_id: NodeId) -> bool {
        false
    }

    #[inline(always)]
    fn child_is_measure_leaf(&self, n: NodeId) -> bool {
        self.is_foreign_leaf(from_node_id(n))
    }
}

impl<M> LayoutContainingBlock for IslandRun<'_, M>
where
    M: FnMut(i32, f32, f32, f32, f32, u8, u8) -> NucRnSize,
{
    type OofItemStyle<'a>
        = &'a LayoutStyle
    where
        Self: 'a;

    fn get_oof_item_style(&self, n: NodeId) -> Self::OofItemStyle<'_> {
        self.style(n)
    }

    fn clear_hoisted_children(&mut self, n: NodeId) {
        if self.measure_only {
            return;
        }
        if let Some(full) = self.tree.node_mut(from_node_id(n)).full.as_deref_mut() {
            full.hoisted.clear();
        }
    }

    fn add_hoisted_children(&mut self, n: NodeId, hoisted: &[NodeId]) {
        if self.measure_only {
            return;
        }
        let full = self.full_mut(from_node_id(n));
        full.hoisted.extend(hoisted.iter().map(|&id| from_node_id(id)));
    }

    fn get_detailed_layout_info(&self, n: NodeId) -> &DetailedLayoutInfo {
        self.full(from_node_id(n))
            .map_or(self.default_detailed, |f| &f.detailed_info)
    }
}

impl<M> CacheTree for IslandRun<'_, M>
where
    M: FnMut(i32, f32, f32, f32, f32, u8, u8) -> NucRnSize,
{
    fn cache_get(&self, n: NodeId, input: &LayoutInput) -> Option<LayoutOutput> {
        let mut adjusted = *input;
        self.apply_root_known(n, &mut adjusted);
        self.full(from_node_id(n))?
            .cache
            .get_with_options(&adjusted, false, self.allow_semantic_hit)
    }

    fn cache_store(&mut self, n: NodeId, input: &LayoutInput, output: LayoutOutput) {
        self.cache_store_ref(n, input, &output);
    }

    fn cache_store_ref(&mut self, n: NodeId, input: &LayoutInput, output: &LayoutOutput) {
        // Never populate `PerformLayout` cache slots during `MEASURE_ONLY`, because
        // `set_unrounded_layout` is suppressed and a subsequent real layout pass must still write
        // every node's `FullNodeData::layout`.
        if self.measure_only && input.run_mode == RunMode::PerformLayout {
            return;
        }
        let parent_height_free = self.allow_semantic_hit
            && input.run_mode == RunMode::PerformLayout
            && input.known_dimensions.width.is_some()
            && input.known_dimensions.height.is_some()
            && self
                .style(n)
                .style_flags()
                .contains(StyleFlags::NO_PERCENT_HEIGHT);
        let populate_measure = self.allow_semantic_hit;
        self.full_mut(from_node_id(n)).cache.store_with_options_ref(
            input,
            output,
            false,
            populate_measure,
            parent_height_free,
        );
    }

    fn cache_clear(&mut self, n: NodeId) {
        if self.measure_only {
            return;
        }
        if let Some(full) = self.tree.node_mut(from_node_id(n)).full.as_deref_mut() {
            full.cache.clear();
        }
    }
}

impl<M> LayoutBlockContainer for IslandRun<'_, M>
where
    M: FnMut(i32, f32, f32, f32, f32, u8, u8) -> NucRnSize,
{
    type BlockContainerStyle<'a>
        = &'a LayoutStyle
    where
        Self: 'a;
    type BlockItemStyle<'a>
        = &'a LayoutStyle
    where
        Self: 'a;

    fn get_block_container_style(&self, n: NodeId) -> Self::BlockContainerStyle<'_> {
        self.style(n)
    }

    fn get_block_child_style(&self, child: NodeId) -> Self::BlockItemStyle<'_> {
        self.style(child)
    }

    fn compute_block_child_layout(
        &mut self,
        n: NodeId,
        inputs: LayoutInput,
        block_ctx: Option<&mut BlockContext<'_>>,
    ) -> LayoutOutput {
        self.compute_node(n, inputs, block_ctx)
    }
}

impl<M> LayoutFlexboxContainer for IslandRun<'_, M>
where
    M: FnMut(i32, f32, f32, f32, f32, u8, u8) -> NucRnSize,
{
    type FlexboxContainerStyle<'a>
        = &'a LayoutStyle
    where
        Self: 'a;
    type FlexboxItemStyle<'a>
        = &'a LayoutStyle
    where
        Self: 'a;

    fn get_flexbox_container_style(&self, n: NodeId) -> Self::FlexboxContainerStyle<'_> {
        self.style(n)
    }

    fn get_flexbox_child_style(&self, child: NodeId) -> Self::FlexboxItemStyle<'_> {
        self.style(child)
    }

    #[inline(always)]
    fn block_axis_min_equals_max(&self) -> bool {
        true
    }

    #[inline(always)]
    fn allow_speculative_layout(&self) -> bool {
        self.allow_speculative
    }

    #[inline(always)]
    fn stretch_in_unknown_cross(&self, _n: NodeId) -> bool {
        true
    }

    #[inline(always)]
    fn flex_scratch_mut(&mut self) -> Option<&mut taffy::FlexScratch> {
        Some(self.flex_scratch.get_or_insert_with(taffy::FlexScratch::new))
    }

    #[inline]
    fn push_child_ids_to_scratch(&mut self, n: NodeId) -> usize {
        let idx = from_node_id(n);
        let node = self.tree.node(idx);
        let slice: &[u32] = if node.kind != ComponentKind::CssView {
            &[]
        } else if let Some(full) = node.full.as_deref()
            && full.has_custom_layout_children
        {
            &full.layout_children
        } else {
            &node.children
        };
        let scratch = self.flex_scratch.get_or_insert_with(taffy::FlexScratch::new);
        scratch.extend_child_ids(slice.iter().map(|&c| to_node_id(c)));
        slice.len()
    }

    #[inline]
    fn can_speculate_child(&self, child: NodeId) -> bool {
        if !self.allow_speculative {
            return false;
        }
        let idx = from_node_id(child);
        if self.layout_children(idx).is_empty() {
            return false;
        }
        if self
            .full(idx)
            .is_some_and(|f| f.container_type != ContainerType::Normal)
        {
            return false;
        }
        can_speculate_style(self.style(child))
    }
}

impl<M> LayoutGridContainer for IslandRun<'_, M>
where
    M: FnMut(i32, f32, f32, f32, f32, u8, u8) -> NucRnSize,
{
    type GridContainerStyle<'a>
        = &'a LayoutStyle
    where
        Self: 'a;
    type GridItemStyle<'a>
        = &'a LayoutStyle
    where
        Self: 'a;

    fn get_grid_container_style(&self, n: NodeId) -> Self::GridContainerStyle<'_> {
        self.style(n)
    }

    fn get_grid_child_style(&self, child: NodeId) -> Self::GridItemStyle<'_> {
        self.style(child)
    }

    fn set_detailed_grid_info(&mut self, n: NodeId, info: DetailedGridInfo) {
        if self.measure_only {
            return;
        }
        self.full_mut(from_node_id(n)).detailed_info = DetailedLayoutInfo::Grid(Box::new(info));
    }
}

/// Ensures every `CssView` and direct foreign child in the island rooted at `root_idx` has
/// `FullNodeData` and up-to-date `layout_children` before Taffy runs.
fn prepare_island_nodes(tree: &mut Tree, root_idx: u32) {
    let mut stack = vec![root_idx];
    while let Some(idx) = stack.pop() {
        let node = tree.node(idx);
        if !node.flags.has(NodeFlags::ALIVE) {
            continue;
        }
        let is_css = node.kind == ComponentKind::CssView;
        if node.full.is_none() {
            tree.node_mut(idx).full = Some(Box::new(FullNodeData::default()));
        }
        if is_css {
            rebuild_layout_children(tree, idx);
            stack.extend_from_slice(&tree.node(idx).children);
        }
    }
}

struct EmitNodeCtx {
    is_root: bool,
    parent_tag: i32,
    parent_abs: (f64, f64),
    host_size: Size<f32>,
}

struct EmitRunCtx<'a, F> {
    bases: FxHashMap<u32, (f64, f64)>,
    frame_count: u32,
    cb: &'a mut F,
}

/// Emits unrounded `NucRnLayoutFrame`s for every `CssView` and direct foreign leaf in the island,
/// handling `display: contents` pass-through and hoisted OOF containing-block coordinate conversion.
fn emit_island_frames<F: FnMut(&NucRnLayoutFrame)>(
    tree: &mut Tree,
    idx: u32,
    node_ctx: EmitNodeCtx,
    run_ctx: &mut EmitRunCtx<'_, F>,
) {
    let (tag, kind, alive) = {
        let n = tree.node(idx);
        (n.tag, n.kind, n.flags.has(NodeFlags::ALIVE))
    };
    if !alive {
        return;
    }

    let is_css = kind == ComponentKind::CssView;
    let is_contents = is_css
        && !node_ctx.is_root
        && tree
            .node(idx)
            .full
            .as_deref()
            .is_some_and(|f| f.facts.contents);

    let (layout, flags, z_index, paint_rev, motion_rev, has_hoisted) = {
        let full = tree.node_mut(idx).full.as_deref_mut();
        if let Some(f) = full {
            f.layout_dirty = false;
            if is_contents {
                f.layout.location = taffy::Point { x: 0.0, y: 0.0 };
                f.layout.size = node_ctx.host_size;
                f.layout.padding = taffy::Rect::zero();
                f.layout.border = taffy::Rect::zero();
                f.layout.margin = taffy::Rect::zero();
            }
            let mut fl = 0u32;
            if is_css {
                fl |= NUC_RN_FRAME_FLAG_CSS_VIEW;
                if f.needs_view {
                    fl |= NUC_RN_FRAME_FLAG_FORMS_VIEW;
                }
            }
            if f.facts.hidden || f.layout_style.display() == Display::None {
                fl |= NUC_RN_FRAME_FLAG_HIDDEN;
            }
            if is_contents {
                fl |= NUC_RN_FRAME_FLAG_CONTENTS;
            }
            (
                f.layout,
                fl,
                f.facts.z_index.unwrap_or(0),
                f.paint_rev,
                f.motion_rev,
                !f.hoisted.is_empty(),
            )
        } else {
            (Layout::new(), 0u32, 0, 0, 0, false)
        }
    };

    let hoisted_base = run_ctx.bases.remove(&idx);
    let (x, y, flags) = if node_ctx.is_root {
        (0.0f64, 0.0f64, flags)
    } else if let Some((bx, by)) = hoisted_base {
        (
            bx + f64::from(layout.location.x) - node_ctx.parent_abs.0,
            by + f64::from(layout.location.y) - node_ctx.parent_abs.1,
            flags | NUC_RN_FRAME_FLAG_OOF_HOISTED,
        )
    } else {
        (
            f64::from(layout.location.x),
            f64::from(layout.location.y),
            flags,
        )
    };

    let abs = (node_ctx.parent_abs.0 + x, node_ctx.parent_abs.1 + y);
    if has_hoisted
        && let Some(f) = tree.node(idx).full.as_deref()
    {
        for &h in &f.hoisted {
            run_ctx.bases.insert(h, abs);
        }
    }

    let (content_width, content_height) = css_layout::container_content_box(&layout);
    let frame = NucRnLayoutFrame {
        tag,
        parent_tag: node_ctx.parent_tag,
        x: x as f32,
        y: y as f32,
        width: layout.size.width,
        height: layout.size.height,
        border_top: layout.border.top,
        border_right: layout.border.right,
        border_bottom: layout.border.bottom,
        border_left: layout.border.left,
        padding_top: layout.padding.top,
        padding_right: layout.padding.right,
        padding_bottom: layout.padding.bottom,
        padding_left: layout.padding.left,
        content_width,
        content_height,
        flags,
        z_index,
        paint_rev,
        motion_rev,
    };
    run_ctx.frame_count += 1;
    (run_ctx.cb)(&frame);

    if is_css {
        let child_len = tree.node(idx).children.len();
        let next_host_size = if is_contents {
            node_ctx.host_size
        } else {
            layout.size
        };
        for i in 0..child_len {
            let c = tree.node(idx).children[i];
            emit_island_frames(
                tree,
                c,
                EmitNodeCtx {
                    is_root: false,
                    parent_tag: tag,
                    parent_abs: abs,
                    host_size: next_host_size,
                },
                run_ctx,
            );
        }
    }
}

impl NucRnEngine {
    /// Runs Taffy layout for the `CssView` island rooted at `(surface_id, root_tag)`.
    ///
    /// Returns `Some(NucRnIslandResult)` on success, or `None` if `(surface_id, root_tag)`
    /// does not exist or is not a Taffy island root (`is_taffy_island_root == false`).
    ///
    /// All input (`known_w`/`known_h`, `avail_w`/`avail_h`) and output (`root_width`/`root_height`)
    /// dimensions are **border-box** dimensions in logical points.
    ///
    /// When `NUC_RN_LAYOUT_FLAG_MEASURE_ONLY` is set, measures against the last committed
    /// `@container` box without mutating `container_box`, `paint_bytes`/`paint_rev`,
    /// `motion_bytes`/`motion_rev`, `resolved`, or laid-out `layout` frames.
    #[allow(clippy::too_many_arguments)]
    pub fn layout_island<M, F>(
        &mut self,
        surface_id: i32,
        root_tag: i32,
        known_w: f32,
        known_h: f32,
        avail_w: f32,
        avail_h: f32,
        avail_w_mode: u8,
        avail_h_mode: u8,
        point_scale: f32,
        flags: u32,
        mut measure_fn: M,
        mut frame_cb: F,
    ) -> Option<NucRnIslandResult>
    where
        M: FnMut(i32, f32, f32, f32, f32, u8, u8) -> NucRnSize,
        F: FnMut(&NucRnLayoutFrame),
    {
        let root_idx = self.tree.get_idx(surface_id, root_tag)?;
        if !is_taffy_island_root(&self.tree, root_idx) {
            return None;
        }

        // Rebuild deferred `layout_children` first: `MEASURE_ONLY` may skip `prepare_island_nodes`.
        self.full.flush_layout_children(&mut self.tree);
        let measure_only = (flags & NUC_RN_LAYOUT_FLAG_MEASURE_ONLY) != 0;
        let prep_gen = self.full.layout_prep_gen;
        let needs_prep = self
            .tree
            .node(root_idx)
            .full
            .as_deref()
            .is_none_or(|f| f.prepared_gen != prep_gen);
        if needs_prep && (!measure_only || self.tree.node(root_idx).full.is_none()) {
            prepare_island_nodes(&mut self.tree, root_idx);
            if let Some(f) = self.tree.node_mut(root_idx).full.as_deref_mut() {
                f.prepared_gen = prep_gen;
            }
        }

        let root_known = Size {
            width: known_w.is_finite().then(|| known_w.max(0.0)),
            height: known_h.is_finite().then(|| known_h.max(0.0)),
        };
        let available = Size {
            width: if let Some(kw) = root_known.width
                && avail_w_mode == NUC_RN_SPACE_DEFINITE
                && !avail_w.is_finite()
            {
                AvailableSpace::Definite(kw)
            } else {
                decode_avail_space(avail_w, avail_w_mode)
            },
            height: if let Some(kh) = root_known.height
                && avail_h_mode == NUC_RN_SPACE_DEFINITE
                && !avail_h.is_finite()
            {
                AvailableSpace::Definite(kh)
            } else {
                decode_avail_space(avail_h, avail_h_mode)
            },
        };

        if measure_only {
            // Execute the exact same `taffy::compute_root_layout` root-sizing path (root margins,
            // `min_max_definite_size`, `box_sizing`, `aspect-ratio`, OOF root) with `measure_only`
            // suppressing all layout/hoisted/detailed/PerformLayout-cache writes, and without
            // running `@container` convergence, paint/motion finalization, or frame emission.
            let root_id = to_node_id(root_idx);
            let scratch = std::mem::take(&mut self.full.flex_scratch);
            let mut run = IslandRun {
                tree: &mut self.tree,
                calcs: &self.full.calcs,
                root: root_id,
                root_known,
                default_style: &self.full.default_style,
                default_detailed: &self.full.default_detailed,
                flex_scratch: Some(scratch),
                measure_fn: &mut measure_fn,
                allow_speculative: true,
                allow_semantic_hit: true,
                measure_only: true,
                measured_root_size: Size::ZERO,
            };

            taffy::compute_root_layout(&mut run, root_id, available);
            let measured = run.measured_root_size;

            if let Some(mut returned_scratch) = run.flex_scratch.take() {
                returned_scratch.reset_and_shrink(2048);
                self.full.flex_scratch = returned_scratch;
            }

            return Some(NucRnIslandResult {
                struct_size: std::mem::size_of::<NucRnIslandResult>() as u32,
                frame_count: 0,
                root_width: measured.width,
                root_height: measured.height,
                container_passes: 1,
                restyled_foreign_count: 0,
                needs_commit: 0,
                _pad: [0; 3],
            });
        }

        let mut passes_run = 0u32;
        let mut restyled_foreign_count = 0u32;
        let mut any_needs_commit = false;

        for pass in 0..CONTAINER_PASSES {
            passes_run += 1;

            let scratch = std::mem::take(&mut self.full.flex_scratch);
            let mut run = IslandRun {
                tree: &mut self.tree,
                calcs: &self.full.calcs,
                root: to_node_id(root_idx),
                root_known,
                default_style: &self.full.default_style,
                default_detailed: &self.full.default_detailed,
                flex_scratch: Some(scratch),
                measure_fn: &mut measure_fn,
                allow_speculative: true,
                allow_semantic_hit: true,
                measure_only: false,
                measured_root_size: Size::ZERO,
            };

            taffy::compute_root_layout(&mut run, to_node_id(root_idx), available);

            if let Some(mut returned_scratch) = run.flex_scratch.take() {
                returned_scratch.reset_and_shrink(2048);
                self.full.flex_scratch = returned_scratch;
            }

            if pass + 1 == CONTAINER_PASSES {
                break;
            }
            let (moved, foreign_restyled, nc) = self.check_containers_in_island(root_idx);
            restyled_foreign_count += foreign_restyled;
            any_needs_commit |= nc;
            if !moved {
                break;
            }
        }

        let root_layout = self
            .tree
            .node(root_idx)
            .full
            .as_deref()
            .map_or_else(Layout::new, |f| f.layout);

        let scale = if point_scale.is_finite() && point_scale > 0.0 {
            self.full.set_surface_point_scale(surface_id, point_scale);
            point_scale
        } else if self.env.scale.is_finite() && self.env.scale > 0.0 {
            self.env.scale
        } else {
            1.0
        };
        self.finalize_island_paint_and_motion(root_idx, scale);

        let parent_tag = {
            let p = self.tree.node(root_idx).parent;
            if p == NO_NODE || p == ROOT_IDX {
                0
            } else {
                self.tree.node(p).tag
            }
        };
        let mut emit_ctx = EmitRunCtx {
            bases: FxHashMap::default(),
            frame_count: 0,
            cb: &mut frame_cb,
        };
        emit_island_frames(
            &mut self.tree,
            root_idx,
            EmitNodeCtx {
                is_root: true,
                parent_tag,
                parent_abs: (0.0, 0.0),
                host_size: root_layout.size,
            },
            &mut emit_ctx,
        );

        Some(NucRnIslandResult {
            struct_size: std::mem::size_of::<NucRnIslandResult>() as u32,
            frame_count: emit_ctx.frame_count,
            root_width: root_layout.size.width,
            root_height: root_layout.size.height,
            container_passes: passes_run,
            restyled_foreign_count,
            needs_commit: u8::from(any_needs_commit),
            _pad: [0; 3],
        })
    }

    /// Marks `(surface_id, tag)` and its `CssView` ancestors up to the island root dirty
    /// (clears Taffy caches so the next `layout_island` re-measures foreign leaves).
    pub fn mark_layout_dirty(&mut self, surface_id: i32, tag: i32) -> bool {
        let Some(idx) = self.tree.get_idx(surface_id, tag) else {
            return false;
        };
        invalidate_layout_up(&mut self.tree, idx);
        true
    }

    /// Queries full-profile metadata for `(surface_id, tag)`.
    pub fn get_css_view_meta(&self, surface_id: i32, tag: i32) -> Option<NucRnCssViewMeta> {
        let idx = self.tree.get_idx(surface_id, tag)?;
        let node = self.tree.node(idx);
        let is_css = node.kind == ComponentKind::CssView;
        let is_root = is_taffy_island_root(&self.tree, idx);
        let (
            needs_view,
            layout_dirty,
            paint_rev,
            motion_rev,
            z_index,
            has_z_index,
            native_paint,
            yoga_passthrough,
            yoga_passthrough_block,
        ) = node.full.as_deref().map_or(
            (false, false, 0, 0, 0, false, false, false, false),
            |f| {
                (
                    f.needs_view,
                    f.layout_dirty,
                    f.paint_rev,
                    f.motion_rev,
                    f.facts.z_index.unwrap_or(0),
                    f.facts.z_index.is_some(),
                    f.native_paint,
                    f.yoga_passthrough,
                    f.yoga_passthrough_block,
                )
            },
        );
        let mut flags = 0u32;
        if native_paint {
            flags |= NUC_RN_CSS_VIEW_FLAG_NATIVE_PAINT;
        }
        if yoga_passthrough {
            flags |= NUC_RN_CSS_VIEW_FLAG_YOGA_PASSTHROUGH;
            if yoga_passthrough_block {
                flags |= NUC_RN_CSS_VIEW_FLAG_YOGA_BLOCK;
            }
        }
        if has_z_index {
            flags |= NUC_RN_CSS_VIEW_FLAG_HAS_Z_INDEX;
        }
        Some(NucRnCssViewMeta {
            struct_size: std::mem::size_of::<NucRnCssViewMeta>() as u32,
            is_css_view: u8::from(is_css),
            is_taffy_island_root: u8::from(is_root),
            needs_view: u8::from(needs_view),
            layout_dirty: u8::from(layout_dirty),
            paint_rev,
            motion_rev,
            z_index,
            flags,
        })
    }
}
