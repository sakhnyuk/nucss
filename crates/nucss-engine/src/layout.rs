//! One layout computation over the node tree: Taffy's low-level traits.
//!
//! Dispatch by `display`, the layout cache and out-of-flow handling, over nodes that live on their
//! own (no slot map). `calc()` and size containment come with CSS.

use std::cell::Cell;
use std::ffi::c_int;
use std::sync::atomic::{AtomicBool, Ordering};

use taffy::{
    AvailableSpace, BlockContext, CacheTree, CalcHandle, CoreStyle, DetailedGridInfo,
    DetailedLayoutInfo, Display, FlexboxContainerStyle, Layout, LayoutBlockContainer,
    LayoutContainingBlock, LayoutFlexboxContainer, LayoutGridContainer, LayoutInput, LayoutOutput,
    LayoutPartialTree, LayoutStyle, MaybeResolve, NodeId, RunMode, Size, StyleFlags,
    TraversePartialTree, TraverseTree,
};

use crate::ffi::{NLMeasureAtMost, NLMeasureExactly, NLMeasureUndefined, NLSize};
use crate::node::{self, Measure, Measured, Node, id};

static TEST_SPECULATIVE_DISABLED: AtomicBool = AtomicBool::new(false);

thread_local! {
    static FLEX_SCRATCH: Cell<taffy::FlexScratch> = const { Cell::new(taffy::FlexScratch::new()) };
}

#[cold]
#[inline(never)]
fn take_flex_scratch() -> taffy::FlexScratch {
    FLEX_SCRATCH.with(|c| c.take())
}

#[cold]
#[inline(never)]
fn return_flex_scratch(mut scratch: taffy::FlexScratch) {
    scratch.reset_and_shrink(2048);
    FLEX_SCRATCH.with(|c| c.set(scratch));
}

pub(crate) fn set_speculative_disabled(disabled: bool) {
    TEST_SPECULATIVE_DISABLED.store(disabled, Ordering::Relaxed);
}

#[inline(always)]
fn test_speculative_disabled() -> bool {
    TEST_SPECULATIVE_DISABLED.load(Ordering::Relaxed)
}

/// Lays out the tree under `root` in a viewport of `width` × `height` points; NaN is an
/// intrinsic dimension (the root takes its content's size).
///
/// As in NitroUI's Yoga provider, a root without a size of its own fills a definite viewport
/// dimension.
///
/// # Safety
///
/// `root` and every node below it are live, on this thread, with no other references.
pub(crate) unsafe fn solve(root: *mut Node, width: f32, height: f32) {
    if crate::ffi::drain_destroys().contains(&(root as usize)) {
        return;
    }
    crate::css::solved(root, width, height);
    crate::css::viewport_hint(root, width, height);
    // A container whose box the layout changed restyles what read it, and the tree is laid out
    // again: a container inside another one can take its box only after the outer one's query
    // applied. Size containment keeps a container's box from depending on what reads it, so
    // this settles; past `CONTAINER_PASSES` a change waits for the next solve (the loop guard).
    for pass in 0..CONTAINER_PASSES {
        // SAFETY: the caller's contract.
        unsafe {
            crate::css::restyle(root);
            crate::css::refresh_texts();
        }
        // SAFETY: the caller's contract.
        #[cfg(test)]
        unsafe {
            let _ = node::debug_assert_non_css_below(root);
        }
        // SAFETY: the caller's contract.
        let r = unsafe { node::at(root) };
        let root_styled = r.styled();
        let root_size = root_styled.size();
        let root_style = if (root_size.width.is_auto() && width.is_finite())
            || (root_size.height.is_auto() && height.is_finite())
        {
            let mut s = root_styled.to_style();
            if s.size.width.is_auto() && width.is_finite() {
                s.size.width = taffy::Dimension::length(width);
            }
            if s.size.height.is_auto() && height.is_finite() {
                s.size.height = taffy::Dimension::length(height);
            }
            Some(LayoutStyle::from_style(s))
        } else {
            None
        };
        let available = Size {
            width: space(width),
            height: space(height),
        };
        let root_needs_overflow = r.scroll_content().is_some();
        let tree_has_non_css = !r.follows_css() || r.non_css_below > 0;
        let allow_speculative = !test_speculative_disabled();
        let mut run = Run {
            root: id(root),
            root_style,
            default_style: crate::style::nitro_default_layout_ref(),
            flex_scratch: None,
            parent_needs_overflow: false,
            current_needs_overflow: root_needs_overflow,
            tree_has_non_css,
            allow_semantic_hit: allow_speculative,
            allow_speculative,
        };
        // `calc-size()` (CSS Values 5): the size of each basis keyword before the layout, from the
        // boxes of the last one; after it, from this one's, and the tree laid out once more if one
        // moved (a first layout, or a width that changed under a height that reads its content).
        // SAFETY: the caller's contract.
        let sized = unsafe { crate::css::sized_in(root) };
        if !sized.is_empty() {
            run.measure_sizes(&sized);
        }
        crate::trace::count!(crate::trace::Counter::LayoutPasses);
        taffy::compute_root_layout(&mut run, id(root), available);
        if !sized.is_empty() && run.measure_sizes(&sized) {
            for (_, owner) in &sized {
                // SAFETY: a live node of this tree (`sized_in`).
                unsafe { node::mark_dirty(*owner) };
            }
            taffy::compute_root_layout(&mut run, id(root), available);
        }
        // SAFETY: the caller's contract; the tree is laid out.
        if pass + 1 == CONTAINER_PASSES || !unsafe { crate::css::containers_moved(root) } {
            break;
        }
    }
}

/// The most layouts of one solve: the first, then one per level of containers inside
/// containers whose queries change their boxes.
const CONTAINER_PASSES: usize = 4;

fn space(v: f32) -> AvailableSpace {
    if v.is_finite() {
        AvailableSpace::Definite(v)
    } else {
        AvailableSpace::MaxContent
    }
}

/// A layout run. The root's style is overridden only when its viewport fills an `auto` axis.
struct Run {
    root: NodeId,
    root_style: Option<LayoutStyle>,
    /// Cached reference to NitroUI's default layout style (avoids `OnceLock` lookup per node).
    default_style: &'static LayoutStyle,
    /// Pass-scoped flexbox scratch buffers, lazily taken from TLS on first flex container so
    /// unchanged solves and non-flex trees pay zero TLS or drop overhead.
    flex_scratch: Option<taffy::FlexScratch>,
    /// Whether the parent currently being laid out needs scrollable overflow from its children.
    parent_needs_overflow: bool,
    /// Whether the node currently being laid out needs its own `scrollable_overflow_rect`.
    current_needs_overflow: bool,
    /// Whether the tree being solved contains any non-CSS node (`!root.follows_css() || root.non_css_below > 0`).
    tree_has_non_css: bool,
    /// Whether semantic indefinite-height cache hits are allowed for pure-CSS subtrees (`false`
    /// during `measure_basis` / `size_containment`, or when disabled by tests).
    allow_semantic_hit: bool,
    /// Whether speculative indefinite-height `PerformLayout` probes are allowed (`false` during
    /// `measure_basis` / `size_containment`, or when disabled by tests).
    allow_speculative: bool,
}

impl Run {
    #[inline(always)]
    fn allow_semantic_for(&self, n: NodeId) -> bool {
        self.allow_semantic_hit
            && (!self.tree_has_non_css || {
                let node = self.node(n);
                node.follows_css() && node.non_css_below == 0
            })
    }
    fn node(&self, n: NodeId) -> &Node {
        // SAFETY: `solve`'s contract: every node Taffy names is a live node of this tree.
        unsafe { &*node::ptr(n) }
    }

    #[allow(clippy::mut_from_ref)]
    fn node_mut(&mut self, n: NodeId) -> &mut Node {
        // SAFETY: as above; `&mut self` keeps this the only reference made through the run.
        unsafe { &mut *node::ptr(n) }
    }

    #[inline(always)]
    fn style(&self, n: NodeId) -> &LayoutStyle {
        if n == self.root
            && let Some(ref root_style) = self.root_style
        {
            return root_style;
        }
        let node = self.node(n);
        if let Some(effective) = node.effective() {
            effective
        } else if let Some(computed) = node.css.computed.as_deref() {
            computed
        } else if let Some(style) = node.style.as_deref() {
            style
        } else {
            self.default_style
        }
    }

    #[inline]
    fn canonicalize_auto_height(&self, n: NodeId, cached_inputs: &mut LayoutInput) {
        if cached_inputs.known_dimensions.height.is_none()
            && cached_inputs.available_space.height.is_definite()
            && self.node(n).follows_css()
        {
            let layout_children = self.node(n).layout_children();
            if !layout_children.is_empty() {
                let s = self.style(n);
                let can_canonicalize = s.style_flags().contains(StyleFlags::NO_PERCENT_HEIGHT)
                    && match s.display() {
                        Display::Block | Display::FlowRoot => true,
                        Display::Flex => {
                            matches!(
                                s.flex_direction(),
                                taffy::FlexDirection::Column | taffy::FlexDirection::ColumnReverse
                            ) && s.flex_wrap() == taffy::FlexWrap::NoWrap
                                && (!self.tree_has_non_css || self.node(n).non_css_below == 0)
                        }
                        _ => false,
                    };
                if can_canonicalize {
                    cached_inputs.available_space.height = AvailableSpace::MaxContent;
                }
            }
        }
    }

    #[cold]
    #[inline(never)]
    fn record_bounded(&mut self, n: NodeId, inputs: LayoutInput, size: Size<f32>) {
        let kept = &mut self.node_mut(n).yoga_mut().bounded;
        if kept.len() == MEASURED {
            kept.remove(0);
        }
        kept.push((inputs, size));
    }

    /// Yoga's `FitContent` bound (`computeFlexBasisForChild` in yoga/algorithm/CalculateLayout.cpp):
    /// a child that sizes itself to its content is not allowed to be larger than its parent's
    /// inner size, except along the axis a scroll container scrolls. CSS (and Taffy) size it to
    /// its max-content instead, so a long text in a row overflows where NitroUI's providers wrap
    /// it. Both NitroUI providers agree here, so a node without CSS follows them.
    #[inline(never)]
    fn fit_to_parent(&self, n: NodeId, mut inputs: LayoutInput) -> LayoutInput {
        if n == self.root || self.node(n).follows_css() {
            return inputs;
        }
        if (inputs.known_dimensions.width.is_some()
            || inputs.available_space.width != AvailableSpace::MaxContent)
            && (inputs.known_dimensions.height.is_some()
                || inputs.available_space.height != AvailableSpace::MaxContent)
        {
            return inputs;
        }
        let parent = self.node(n).layout_parent();
        if parent.is_null() {
            return inputs;
        }
        let pid = id(parent);
        // SAFETY: a live node of this tree.
        let fit = unsafe { &*parent }.fit();
        let ps = self.style(pid);
        if ps.display() != Display::Flex {
            return inputs;
        }
        let row = crate::style::is_row(ps.flex_direction());
        let scroll = ps.overflow().x == taffy::Overflow::Scroll;
        let open = |a: AvailableSpace| a == AvailableSpace::MaxContent;
        // The bound is the child's margin box; its own maximum size lowers it
        // (`constrainMaxSizeForMode`). A percentage maximum is of the parent's inner size; while
        // Taffy does not know it yet, it is of the space the parent offers, as in Yoga.
        let style = self.style(n);
        let basis = inputs.parent_size.width;
        let zero = |_: CalcHandle, _: f32| 0.0;
        let margin = style.resolved_margin(basis, zero);
        let style_max = style.max_size();
        let max_w = style_max
            .width
            .maybe_resolve(inputs.parent_size.width.or(fit.width), zero)
            .map(|m| m + margin.left + margin.right);
        let max_h = style_max
            .height
            .maybe_resolve(inputs.parent_size.height.or(fit.height), zero)
            .map(|m| m + margin.top + margin.bottom);
        let bound = |fit: f32, max: Option<f32>| max.map_or(fit, |m| fit.min(m));
        if inputs.known_dimensions.width.is_none()
            && open(inputs.available_space.width)
            && (!scroll || !row)
            && let Some(w) = fit.width
        {
            inputs.available_space.width = AvailableSpace::Definite(bound(w, max_w));
        }
        if inputs.known_dimensions.height.is_none()
            && open(inputs.available_space.height)
            && (row || !scroll)
            && let Some(h) = fit.height
        {
            inputs.available_space.height = AvailableSpace::Definite(bound(h, max_h));
        }
        inputs
    }

    /// Records what a container offers its children (see [`Run::fit_to_parent`]): its inner
    /// size, known or bounded by the space it is laid out in.
    #[inline(never)]
    fn record_fit(&mut self, n: NodeId, inputs: &LayoutInput) {
        // Only allocate/write `YogaExtras::fit` on containers that actually lay out a non-CSS
        // child (or already hold `YogaExtras`), so CSS-only subtrees and ancestors of deeper
        // non-CSS descendants in mixed trees do not allocate `YogaExtras`.
        let node = self.node(n);
        if node.non_css_below == 0 {
            return;
        }
        if node.yoga.is_none()
            && !node
                .layout_children()
                .iter()
                // SAFETY: a node's layout children are live during the solve.
                .any(|&c| !unsafe { &*c }.follows_css())
        {
            return;
        }
        let style = self.style(n);
        let basis = inputs.parent_size.width;
        let zero = |_: CalcHandle, _: f32| 0.0;
        let pad = style.resolved_padding(basis, zero);
        let border = style.resolved_border(basis, zero);
        let margin = style.resolved_margin(basis, zero);
        let outer = |known: Option<f32>, available: AvailableSpace, margins: f32| {
            known.or(match available {
                AvailableSpace::Definite(v) => Some(v - margins),
                _ => None,
            })
        };
        let w = outer(
            inputs.known_dimensions.width,
            inputs.available_space.width,
            margin.left + margin.right,
        );
        let h = outer(
            inputs.known_dimensions.height,
            inputs.available_space.height,
            margin.top + margin.bottom,
        );
        let inner_w = pad.left + pad.right + border.left + border.right;
        let inner_h = pad.top + pad.bottom + border.top + border.bottom;
        self.node_mut(n).yoga_mut().fit = Size {
            width: w.map(|v| (v - inner_w).max(0.0)),
            height: h.map(|v| (v - inner_h).max(0.0)),
        };
    }

    fn compute_node(
        &mut self,
        n: NodeId,
        inputs: LayoutInput,
        block_ctx: Option<&mut BlockContext<'_>>,
    ) -> LayoutOutput {
        #[cfg(feature = "trace")]
        let asked = inputs;
        // What a node's percentages are of is a size, and never negative.
        let mut inputs = inputs;
        inputs.parent_size = inputs.parent_size.map(|v| v.map(|v| v.max(0.0)));
        // In the block axis (height, in horizontal writing) a box's min-content and max-content
        // sizes are the same: its content's height (CSS Sizing 3 §5.1). Taffy keys its cache on
        // which was asked and computed both: one is asked as the other.
        if inputs.available_space.height == AvailableSpace::MinContent {
            inputs.available_space.height = AvailableSpace::MaxContent;
        }
        if inputs.run_mode == RunMode::PerformHiddenLayout {
            return taffy::compute_hidden_layout(self, n);
        }
        let inputs = if self.tree_has_non_css {
            self.fit_to_parent(n, inputs)
        } else {
            inputs
        };
        crate::trace::log_event!(crate::trace::Event::Enter {
            node: usize::from(n),
            asked,
            fitted: inputs,
        });
        // A node without CSS: a size computed under another height bound may hold (Yoga's rule).
        let bounded = inputs.run_mode == RunMode::ComputeSize && !self.node(n).follows_css();
        if bounded
            && let Some(size) = sized(
                self.node(n).bounded(),
                &inputs,
                self.style(n)
                    .style_flags()
                    .contains(StyleFlags::NO_PERCENT_HEIGHT),
            )
        {
            crate::trace::count!(crate::trace::Counter::BoundedReuse);
            crate::trace::log_event!(crate::trace::Event::Leave {
                node: usize::from(n),
                answer: crate::trace::Answer::Bounded,
                size,
            });
            return LayoutOutput::from_outer_size(size);
        }
        // In horizontal writing mode, an auto-height block/flow-root container or single-line CSS
        // flex column whose own height/min-height/max-height are length or `auto` does not depend
        // on a definite available height or `parent_size.height`. Canonicalizing
        // `Definite(H)` -> `MaxContent` before `cache_get` lets size runs under different
        // available heights share one cache entry without colliding across distinct
        // `parent_size.height` values (which Taffy's size cache ignores). Only inspect
        // style/children when the input actually has an unknown definite height so cache-hitting
        // `PerformLayout` and already-open `ComputeSize` calls pay a single check.
        let mut cached_inputs = inputs;
        self.canonicalize_auto_height(n, &mut cached_inputs);
        #[cfg(feature = "trace")]
        let mut ran = crate::trace::Answer::Cache;
        let self_needs = self.node(n).scroll_content().is_some();
        let node_needs = if self_needs {
            true
        } else if self.parent_needs_overflow {
            let s = self.style(n);
            let overflow = s.overflow();
            let is_scroll_container =
                overflow.x.is_scroll_container() || overflow.y.is_scroll_container();
            !is_scroll_container
                && !s.contain().contains_scrollable_overflow()
                && (overflow.x == taffy::Overflow::Visible
                    || overflow.y == taffy::Overflow::Visible)
        } else {
            false
        };
        // Fast path: a measureless leaf with no DOM children laid out with both known dimensions
        // outside any overflow-collecting subtree computes its exact result directly in
        // `measure_leaf` (`needs_overflow = false`) without hashing keys or touching two cache
        // lines in `Cache`. Requiring `children.is_empty()` preserves `mark_dirty`'s `AlreadyEmpty`
        // early exit for layout leaves that wrap `display: contents` or text-run DOM descendants.
        // `ComputeSize` is left on the cache path because intrinsic probes often leave an axis
        // unknown and repeat across flex/grid passes.
        if cached_inputs.run_mode == RunMode::PerformLayout
            && cached_inputs.known_dimensions.width.is_some()
            && cached_inputs.known_dimensions.height.is_some()
            && !node_needs
        {
            let node = self.node(n);
            if node.children.is_empty()
                && node.layout_children().is_empty()
                && !node.has_measure()
                && node.css.container() == css_schema::ContainerType::Normal
                && node.hoisted().is_empty()
                && self.style(n).display() != Display::None
            {
                let saved_current_needs = self.current_needs_overflow;
                self.current_needs_overflow = false;
                crate::trace::kind_of!(k = self.node(n));
                let mut output = {
                    crate::trace::span!(crate::trace::Phase::Leaf, k);
                    crate::trace::algorithm!(crate::trace::Phase::Leaf, RunMode::PerformLayout, n);
                    self.measure_leaf(n, cached_inputs)
                };
                self.current_needs_overflow = saved_current_needs;
                if !self.allow_semantic_for(n) {
                    output.depended_on_indefinite_height = true;
                }
                crate::trace::log_event!(crate::trace::Event::Leave {
                    node: usize::from(n),
                    answer: crate::trace::Answer::Ran(crate::trace::Phase::Leaf),
                    size: output.size,
                });
                return output;
            }
        }
        let saved_parent_needs = self.parent_needs_overflow;
        let saved_current_needs = self.current_needs_overflow;
        self.parent_needs_overflow = node_needs;
        self.current_needs_overflow = node_needs;
        let had_spec_final = cached_inputs.run_mode == RunMode::PerformLayout
            && cached_inputs.known_dimensions.height.is_some()
            && self.node(n).cache.had_speculative_final();
        let output = taffy::compute_cached_layout(self, n, cached_inputs, |run, n, inputs| {
            let inputs = run.size_containment(n, inputs);
            let display = run.style(n).display();
            let has_children = !run.node(n).layout_children().is_empty();
            #[cfg(feature = "trace")]
            {
                use crate::trace::Phase as P;
                ran = crate::trace::Answer::Ran(match (display, has_children) {
                    (Display::None, _) => P::Hidden,
                    (Display::Block | Display::FlowRoot, true) => P::Block,
                    (Display::Flex, true) => P::Flex,
                    (Display::Grid, true) => P::Grid,
                    (_, false) => P::Leaf,
                });
            }
            if has_children
                && display == Display::Flex
                && run.tree_has_non_css
                && run.node(n).non_css_below > 0
            {
                run.record_fit(n, &inputs);
            }
            crate::trace::kind_of!(k = run.node(n));
            let mut output = match (display, has_children) {
                (Display::None, _) => {
                    crate::trace::span!(crate::trace::Phase::Hidden, k);
                    taffy::compute_hidden_layout(run, n)
                }
                (Display::Block, true) => {
                    crate::trace::span!(crate::trace::Phase::Block, k);
                    crate::trace::algorithm!(crate::trace::Phase::Block, inputs.run_mode, n);
                    taffy::compute_block_layout(run, n, inputs, block_ctx)
                }
                (Display::FlowRoot, true) => {
                    crate::trace::span!(crate::trace::Phase::Block, k);
                    crate::trace::algorithm!(crate::trace::Phase::Block, inputs.run_mode, n);
                    taffy::compute_block_layout(run, n, inputs, None)
                }
                (Display::Flex, true) => {
                    crate::trace::span!(crate::trace::Phase::Flex, k);
                    crate::trace::algorithm!(crate::trace::Phase::Flex, inputs.run_mode, n);
                    taffy::compute_flexbox_layout(run, n, inputs)
                }
                (Display::Grid, true) => {
                    crate::trace::span!(crate::trace::Phase::Grid, k);
                    crate::trace::algorithm!(crate::trace::Phase::Grid, inputs.run_mode, n);
                    taffy::compute_grid_layout(run, n, inputs)
                }
                (_, false) => {
                    crate::trace::span!(crate::trace::Phase::Leaf, k);
                    crate::trace::algorithm!(crate::trace::Phase::Leaf, inputs.run_mode, n);
                    run.measure_leaf(n, inputs)
                }
            };
            if inputs.run_mode == RunMode::PerformLayout
                && (!output.oof_candidates.is_empty() || !run.node(n).hoisted().is_empty())
            {
                crate::trace::span_if!(
                    !run.node(n).hoisted().is_empty(),
                    crate::trace::Phase::OutOfFlow,
                    k
                );
                taffy::compute_oof_layout(run, n, &mut output);
            }
            if inputs.run_mode == RunMode::PerformLayout {
                if !run.allow_semantic_for(n) {
                    output.depended_on_indefinite_height = true;
                }
                if had_spec_final
                    || (cached_inputs.known_dimensions.height.is_none()
                        && (output.depended_on_indefinite_height
                            || !output.oof_candidates.is_empty()))
                {
                    run.node_mut(n).set_speculation_failed(true);
                }
            }
            output
        });
        self.parent_needs_overflow = saved_parent_needs;
        self.current_needs_overflow = saved_current_needs;
        if bounded {
            self.record_bounded(n, inputs, output.size);
        }
        crate::trace::log_event!(crate::trace::Event::Leave {
            node: usize::from(n),
            answer: ran,
            size: output.size,
        });
        output
    }

    /// Size containment (CSS Contain 2 §3.2) of a query container (`container-type: size` both
    /// axes, `inline-size` the width): in a contained axis whose size isn't given, the box is
    /// sized as if it had no content — its own sizes, limits, ratio, padding and border — then
    /// laid out at that size.
    #[inline]
    fn size_containment(&mut self, n: NodeId, inputs: LayoutInput) -> LayoutInput {
        if self.node(n).css.container() == css_schema::ContainerType::Normal {
            return inputs;
        }
        self.size_containment_slow(n, inputs)
    }

    #[cold]
    #[inline(never)]
    fn size_containment_slow(&mut self, n: NodeId, inputs: LayoutInput) -> LayoutInput {
        use css_schema::ContainerType as C;
        let (w, h) = match self.node(n).css.container() {
            C::Size => (true, true),
            C::InlineSize => (true, false),
            _ => return inputs,
        };
        let open = |known: Option<f32>, contained: bool| contained && known.is_none();
        let (open_w, open_h) = (
            open(inputs.known_dimensions.width, w),
            open(inputs.known_dimensions.height, h),
        );
        if !open_w && !open_h {
            return inputs;
        }
        let saved_spec = self.allow_speculative;
        let saved_sem = self.allow_semantic_hit;
        self.allow_speculative = false;
        self.allow_semantic_hit = false;
        let empty = taffy::compute_leaf_layout(
            LayoutInput {
                run_mode: RunMode::ComputeSize,
                ..inputs
            },
            self.style(n),
            crate::css::resolve_calc,
            |_, _| Size::ZERO,
        )
        .size;
        self.allow_speculative = saved_spec;
        self.allow_semantic_hit = saved_sem;
        let mut inputs = inputs;
        if open_w {
            inputs.known_dimensions.width = Some(empty.width);
        }
        if open_h {
            inputs.known_dimensions.height = Some(empty.height);
        }
        inputs
    }

    /// A leaf: its native measure function, if it has one, gives its content size.
    fn measure_leaf(&mut self, n: NodeId, inputs: LayoutInput) -> LayoutOutput {
        let needs_overflow = self.current_needs_overflow;
        let Some(m) = self.node(n).measure_callback() else {
            return taffy::compute_leaf_layout_with_overflow(
                inputs,
                self.style(n),
                crate::css::resolve_calc,
                |_, _| Size::ZERO,
                needs_overflow,
            );
        };
        let min_content = self.node(n).min_content_callback();
        let node = node::ptr(n);
        let style = self.style(n);
        // A text's layout run asks for its content size in its laid-out box (Taffy's leaf, for the
        // scrollable overflow). A view that tells its min-content width is a text (our `Text`), whose
        // height at most W wide is its height exactly W wide: an earlier measurement exactly as wide
        // as the box that fits the box's height answers it (docs/internals/TAFFY-PERF.md, "texts").
        // `white-space: nowrap`: one line whatever the width; its min-content is the whole line (CSS Text 3 §3).
        let nowrap = node::any_flagged() && self.node(n).css.nowrap();
        let text_box = inputs.run_mode == RunMode::PerformLayout
            && inputs.known_dimensions.width.is_some()
            && inputs.known_dimensions.height.is_some()
            && min_content.is_some();
        let mut output = taffy::compute_leaf_layout_with_overflow(
            inputs,
            style,
            crate::css::resolve_calc,
            |known, available| {
                if nowrap {
                    // One line: measured with no width (the label draws one line too); as wide as its box when the box's
                    // width is known, else as the line (its min-content and max-content are the line).
                    let ok = |v: f32| if v.is_finite() && v >= 0.0 { v } else { 0.0 };
                    let (h, hm) = constraint(known.height, available.height);
                    let size = measured(node, m, f32::NAN, NLMeasureUndefined, h, hm);
                    Size {
                        width: known.width.unwrap_or(ok(size.width)),
                        height: ok(size.height),
                    }
                } else if known.width.is_none()
                    && available.width == AvailableSpace::MinContent
                    && min_content.is_some()
                {
                    // A text's min-content width: its widest unbreakable run, from its view
                    // (`nuc_node_set_min_content`), and its height wrapped at that width.
                    let ok = |v: f32| if v.is_finite() && v >= 0.0 { v } else { 0.0 };
                    let mc = min_content.expect("checked above");
                    // SAFETY: the view gave this callback and context for exactly this call.
                    let width = ok(unsafe { (mc.callback)(mc.context) });
                    crate::trace::log_event!(crate::trace::Event::MinContent {
                        node: node as usize,
                        width,
                    });
                    let (h, hm) = constraint(known.height, available.height);
                    let size = measured(node, m, width, NLMeasureExactly, h, hm);
                    Size {
                        width,
                        height: ok(size.height),
                    }
                } else if known.width.is_none() && available.width == AvailableSpace::MinContent {
                    // A view that can't tell (NitroUI's own label): its min-content width is taken
                    // as 0, as Yoga has no content-based minimum; its height is the one at that width
                    // left open.
                    let (h, hm) = constraint(known.height, available.height);
                    let size = measured(node, m, f32::NAN, NLMeasureUndefined, h, hm);
                    let ok = |v: f32| if v.is_finite() && v >= 0.0 { v } else { 0.0 };
                    Size {
                        width: 0.0,
                        height: ok(size.height),
                    }
                } else {
                    let (w, wm) = constraint(known.width, available.width);
                    let (h, hm) = constraint(known.height, available.height);
                    let size = match text_box.then(|| as_wide(node, w, wm, h, hm)).flatten() {
                        Some(size) => size,
                        None => measured(node, m, w, wm, h, hm),
                    };
                    let ok = |v: f32| if v.is_finite() && v >= 0.0 { v } else { 0.0 };
                    Size {
                        width: ok(size.width),
                        height: ok(size.height),
                    }
                }
            },
            needs_overflow,
        );
        if inputs.run_mode == RunMode::PerformLayout && inputs.known_dimensions.height.is_none() {
            output.depended_on_indefinite_height = true;
        }
        output
    }
}

/// A measured node's size under constraints: a measurement it made before when the constraints
/// are compatible (Yoga's `canUseCachedMeasurement`, which NitroUI's measure functions are written
/// against: both its providers reuse them so), else a call of its callback, remembered.
fn measured(node: *mut Node, m: Measure, w: f32, wm: c_int, h: f32, hm: c_int) -> NLSize {
    // SAFETY: a live node of the tree being laid out; nothing else holds it during the call.
    if let Some(hit) = unsafe { (*node).measure.as_deref() }.and_then(|ms| {
        ms.find(|e| {
            compatible(wm, w, e.width_mode, e.width, e.size.0)
                && compatible(hm, h, e.height_mode, e.height, e.size.1)
        })
    }) {
        crate::trace::count!(crate::trace::Counter::MeasureReused);
        crate::trace::log_event!(crate::trace::Event::Measure {
            node: node as usize,
            width: w,
            width_mode: wm,
            height: h,
            height_mode: hm,
            size: hit.size,
            reused: true,
        });
        return NLSize {
            width: hit.size.0,
            height: hit.size.1,
        };
    }
    crate::trace::count!(crate::trace::Counter::MeasureCalls);
    crate::trace::per_node!(crate::trace::PerNode::Measure, node);
    // SAFETY: as above.
    crate::trace::kind_of!(k = unsafe { &*node });
    let size = {
        crate::trace::span!(crate::trace::Phase::Measure, k);
        // SAFETY: the view gave this callback and context for exactly this call.
        unsafe { (m.callback)(m.context, w, wm, h, hm) }
    };
    // SAFETY: as above; the callback may not change the tree.
    if let Some(ms) = unsafe { (*node).measure.as_deref_mut() } {
        ms.push(Measured {
            width: w,
            width_mode: wm,
            height: h,
            height_mode: hm,
            size: (size.width, size.height),
        });
    }
    crate::trace::log_event!(crate::trace::Event::Measure {
        node: node as usize,
        width: w,
        width_mode: wm,
        height: h,
        height_mode: hm,
        size: (size.width, size.height),
        reused: false,
    });
    size
}

/// For a text asked for its content size in its laid-out box (`at most W × at most H`): an earlier
/// measurement exactly `W` wide whose height fits `H`. A text's height at most `W` wide is its
/// height exactly `W` wide (its lines break at `W` either way; NitroUI's label on iOS and Android,
/// checked by the probe's canary, `bench/harness/measure.harness.tsx`); the width it gives is
/// `W`, inside the box, so the scrollable overflow it adds is the same.
fn as_wide(node: *mut Node, w: f32, wm: c_int, h: f32, hm: c_int) -> Option<NLSize> {
    if wm != NLMeasureAtMost || hm != NLMeasureAtMost || !w.is_finite() || !h.is_finite() {
        return None;
    }
    // SAFETY: a live node of the tree being laid out; nothing else holds it during the call.
    let hit = unsafe { (*node).measure.as_deref() }?.find(|e| {
        e.width_mode == NLMeasureExactly
            && (e.width - w).abs() < 0.0001
            && e.size.1.is_finite()
            && e.size.1 >= 0.0
            && e.size.1 <= h + 0.0001
    })?;
    crate::trace::count!(crate::trace::Counter::MeasureReused);
    crate::trace::log_event!(crate::trace::Event::Measure {
        node: node as usize,
        width: w,
        width_mode: wm,
        height: h,
        height_mode: hm,
        size: hit.size,
        reused: true,
    });
    Some(NLSize {
        width: hit.size.0,
        height: hit.size.1,
    })
}

/// A size computed before under the same inputs but another height bound, when it holds now:
/// Yoga's `canUseCachedMeasurement` for a height that wasn't clamped (the content fit its bound)
/// and fits the new bound too, or that was computed with no bound. NitroUI's layout prop bounds a
/// child by its parent (`Run::fit_to_parent`), so every level asks with a bound of its own.
///
/// `any_parent_height`: the node's own style reads no percentage of its parent's height, so its
/// size can't depend on it (Taffy's algorithms read a node's parent size only for its own size,
/// limits, padding and border — the height for the first two; its children get its own inner
/// size). Taffy's own cache keys only on the parent's width.
fn sized(
    kept: &[(LayoutInput, Size<f32>)],
    inputs: &LayoutInput,
    any_parent_height: bool,
) -> Option<Size<f32>> {
    let AvailableSpace::Definite(bound) = inputs.available_space.height else {
        return None;
    };
    kept.iter().find_map(|(old, size)| {
        let mut same = *old;
        same.available_space.height = inputs.available_space.height;
        if any_parent_height {
            same.parent_size.height = inputs.parent_size.height;
        }
        if same != *inputs {
            return None;
        }
        let fit_before = match old.available_space.height {
            AvailableSpace::Definite(b) => size.height < b,
            _ => true,
        };
        (fit_before && size.height <= bound).then_some(*size)
    })
}

/// The measurements a node keeps (Yoga keeps 16).
const MEASURED: usize = 8;

/// Whether a measurement under `(last_mode, last)` that gave `computed` holds under `(mode,
/// size)` along one axis (Yoga's `Cache.cpp`): the same constraint; an exact size equal to what
/// was measured; an at-most size the max-content measurement fits in; a stricter at-most size
/// the last at-most measurement still fits in.
fn compatible(mode: c_int, size: f32, last_mode: c_int, last: f32, computed: f32) -> bool {
    let eq = |a: f32, b: f32| (a.is_nan() && b.is_nan()) || (a - b).abs() < 0.0001;
    if computed < 0.0 {
        return false;
    }
    (mode == last_mode && eq(size, last))
        || (mode == NLMeasureExactly && eq(size, computed))
        || (mode == NLMeasureAtMost
            && last_mode == NLMeasureUndefined
            && (size >= computed || eq(size, computed)))
        || (mode == NLMeasureAtMost
            && last_mode == NLMeasureAtMost
            && !last.is_nan()
            && !size.is_nan()
            && last > size
            && (computed <= size || eq(size, computed)))
}

/// What NitroUI's measure contract says for one axis. A known size is exact; a definite
/// available size is an upper bound. Taffy's min-content has no equivalent in the contract (a
/// UILabel cannot be asked for its longest word): it is asked as max-content, which is what
/// Yoga, which never asks for min-content, would have used.
fn constraint(known: Option<f32>, available: AvailableSpace) -> (f32, c_int) {
    match (known, available) {
        (Some(v), _) => (v, NLMeasureExactly),
        (None, AvailableSpace::Definite(v)) => (v, NLMeasureAtMost),
        (None, AvailableSpace::MinContent | AvailableSpace::MaxContent) => {
            (f32::NAN, NLMeasureUndefined)
        }
    }
}

/// The children of a node, as ids.
pub(crate) struct Children<'a>(std::slice::Iter<'a, *mut Node>);

impl Iterator for Children<'_> {
    type Item = NodeId;

    fn next(&mut self) -> Option<NodeId> {
        self.0.next().map(|p| id(*p))
    }
}

impl TraversePartialTree for Run {
    type ChildIter<'a>
        = Children<'a>
    where
        Self: 'a;

    fn child_ids(&self, parent: NodeId) -> Self::ChildIter<'_> {
        Children(self.node(parent).layout_children().iter())
    }

    fn child_count(&self, parent: NodeId) -> usize {
        self.node(parent).layout_children().len()
    }

    fn get_child_id(&self, parent: NodeId, index: usize) -> NodeId {
        id(self.node(parent).layout_children()[index])
    }
}

/// A node's style as a container, with the containing block claims CSS gives it beyond `position`: a `transform`, a
/// `filter`, a `perspective` (`CssNode::contains_oof`) contains out-of-flow descendants, `fixed` ones too
/// (CSS Position 3 §2.1). Everything else is the style's.
#[derive(Clone, Copy)]
pub(crate) struct ContainerStyle<'a> {
    style: &'a LayoutStyle,
    contains_oof: bool,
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

impl TraverseTree for Run {}

impl Run {
    /// Measures the basis keyword of every `calc-size()` of `sized` (calc indices and the nodes
    /// they lay out) from the boxes of the last layout, and stores the sizes for Taffy's
    /// `resolve_calc_value`. Whether a size changed.
    fn measure_sizes(&mut self, sized: &[(u32, *mut Node)]) -> bool {
        let mut changed = false;
        for (index, owner) in sized {
            let n = id(*owner);
            let handle = css_values::Calcs::handle(*index);
            let style = self.style(n);
            let is = |d: taffy::Dimension| {
                d.into_raw().is_plain_calc() && d.into_raw().calc_value() == handle
            };
            let style_size = style.size();
            let vertical = is(style_size.height);
            let horizontal = is(style_size.width);
            if !vertical && !horizontal {
                continue;
            }
            let Some(basis) = crate::css::size_basis(handle) else {
                continue;
            };
            if let Some(size) = self.measure_basis(n, vertical, basis) {
                changed |= crate::css::set_size(*index, size);
            }
        }
        changed
    }

    /// The size the basis keyword gives node `n` in one axis, in the box its parent gave it
    /// last: `auto` in the block axis and the content keywords are its content's size at its
    /// last width (CSS Sizing 3 §5.1: one size in the block axis); `auto` across a block
    /// container is `stretch`; `stretch` fills the parent's content box less the margins.
    /// `None` before the node was laid out.
    fn measure_basis(
        &mut self,
        n: NodeId,
        vertical: bool,
        basis: css_schema::SizeBasis,
    ) -> Option<f32> {
        use css_schema::SizeBasis as B;
        let node = self.node(n);
        let parent = node.parent;
        if parent.is_null() {
            return None;
        }
        let last = node.layout;
        // SAFETY: a live node of this tree, the parent of one.
        let p = unsafe { node::at(parent) }.layout;
        let content = Size {
            width: (p.size.width
                - p.padding.left
                - p.padding.right
                - p.border.left
                - p.border.right)
                .max(0.0),
            height: (p.size.height
                - p.padding.top
                - p.padding.bottom
                - p.border.top
                - p.border.bottom)
                .max(0.0),
        };
        let style = self.style(n);
        let margin = style.resolved_margin(Some(content.width), crate::css::resolve_calc);
        let parent_block = matches!(
            self.style(id(parent)).display(),
            Display::Block | Display::FlowRoot
        );
        let stretch_w = (content.width - margin.left - margin.right).max(0.0);
        let stretch_h = (content.height - margin.top - margin.bottom).max(0.0);
        if basis == B::Stretch {
            return Some(if vertical { stretch_h } else { stretch_w });
        }
        if !vertical && basis == B::Auto && parent_block {
            return Some(stretch_w);
        }
        let keyword = match basis {
            B::MinContent => taffy::Dimension::min_content(),
            B::MaxContent => taffy::Dimension::max_content(),
            B::FitContent => taffy::Dimension::fit_content(),
            _ => taffy::Dimension::auto(),
        };
        let mut measured = style.to_style();
        let (known, available) = if vertical {
            measured.size.height = taffy::Dimension::auto();
            (
                Size {
                    width: Some(last.size.width),
                    height: None,
                },
                Size {
                    width: AvailableSpace::Definite(last.size.width),
                    height: AvailableSpace::MaxContent,
                },
            )
        } else {
            measured.size.width = keyword;
            let space = match basis {
                B::MinContent => AvailableSpace::MinContent,
                B::MaxContent => AvailableSpace::MaxContent,
                _ => AvailableSpace::Definite(stretch_w),
            };
            (
                Size {
                    width: None,
                    height: None,
                },
                Size {
                    width: space,
                    height: AvailableSpace::MaxContent,
                },
            )
        };
        // The node lays out with the basis in the axis for this one measure: its style for the run is swapped
        // (and put back), so the hot `style` reads no extra state.
        let saved = self
            .node_mut(n)
            .replace_effective(Some(Box::new(LayoutStyle::from_style(measured))));
        let saved_spec = self.allow_speculative;
        let saved_sem = self.allow_semantic_hit;
        self.allow_speculative = false;
        self.allow_semantic_hit = false;
        let output = self.compute_node(
            n,
            LayoutInput {
                run_mode: RunMode::ComputeSize,
                sizing_mode: taffy::SizingMode::InherentSize,
                axis: if vertical {
                    taffy::RequestedAxis::Vertical
                } else {
                    taffy::RequestedAxis::Horizontal
                },
                known_dimensions: known,
                parent_size: Size {
                    width: Some(content.width),
                    height: Some(content.height),
                },
                available_space: available,
                vertical_margins_are_collapsible: taffy::Line::FALSE,
                known_dimensions_are_definite: Size {
                    width: true,
                    height: true,
                },
            },
            None,
        );
        self.allow_speculative = saved_spec;
        self.allow_semantic_hit = saved_sem;
        self.node_mut(n).set_effective(saved);
        // What it measured is the basis's size, not the node's: the node's cache forgets it.
        self.cache_clear(n);
        Some(if vertical {
            output.size.height
        } else {
            output.size.width
        })
    }
}

impl Drop for Run {
    #[inline(always)]
    fn drop(&mut self) {
        if let Some(scratch) = self.flex_scratch.take() {
            return_flex_scratch(scratch);
        }
    }
}

impl LayoutPartialTree for Run {
    type CoreContainerStyle<'a>
        = ContainerStyle<'a>
    where
        Self: 'a;

    type CustomIdent = <LayoutStyle as CoreStyle>::CustomIdent;

    fn get_core_container_style(&self, n: NodeId) -> Self::CoreContainerStyle<'_> {
        ContainerStyle {
            style: self.style(n),
            contains_oof: node::any_flagged() && self.node(n).css.contains_oof(),
        }
    }

    fn set_unrounded_layout(&mut self, n: NodeId, layout: &Layout) {
        let node = self.node_mut(n);
        node.set_dirty(false);
        if node.layout != *layout {
            node.layout = *layout;
            // SAFETY: a live node of this tree.
            unsafe { node::touch(node::ptr(n)) };
        }
    }

    fn resolve_calc_value(&self, val: CalcHandle, basis: f32) -> f32 {
        crate::css::resolve_calc(val, basis)
    }

    /// A `calc-size()` of `auto` or of a content keyword (an interpolated `height: auto` too) sizes
    /// the box from its content: not a definite size (Taffy patch 0012). Of `stretch` it is one.
    fn calc_is_content_based(&self, val: CalcHandle) -> bool {
        crate::css::size_basis(val).is_some_and(|basis| basis != css_schema::SizeBasis::Stretch)
    }

    fn compute_child_layout(&mut self, n: NodeId, inputs: LayoutInput) -> LayoutOutput {
        self.compute_node(n, inputs, None)
    }

    fn compute_child_size(&mut self, n: NodeId, inputs: LayoutInput) -> Size<f32> {
        // B2: restrict the fast `Cache::get_size` hit path strictly to CSS nodes (`follows_css()`).
        // Non-CSS nodes go through `compute_node` so `fit_to_parent`, `bounded` recording, and
        // FIFO eviction for `sized()` stay exact.
        if inputs.run_mode == RunMode::ComputeSize && self.node(n).follows_css() {
            #[cfg(feature = "trace")]
            let asked = inputs;
            let mut fitted = inputs;
            fitted.parent_size = fitted.parent_size.map(|v| v.map(|v| v.max(0.0)));
            if fitted.available_space.height == AvailableSpace::MinContent {
                fitted.available_space.height = AvailableSpace::MaxContent;
            }
            let mut cached_inputs = fitted;
            self.canonicalize_auto_height(n, &mut cached_inputs);
            if let Some(size) = self.node(n).cache.get_size(&cached_inputs) {
                crate::trace::log_event!(crate::trace::Event::Enter {
                    node: usize::from(n),
                    asked,
                    fitted,
                });
                crate::trace::cache!(RunMode::ComputeSize, true);
                crate::trace::log_event!(crate::trace::Event::Leave {
                    node: usize::from(n),
                    answer: crate::trace::Answer::Cache,
                    size,
                });
                return size;
            }
        }
        self.compute_node(n, inputs, None).size
    }

    #[inline(always)]
    fn needs_scrollable_overflow(&self, _node_id: NodeId) -> bool {
        self.current_needs_overflow
    }

    #[inline(always)]
    fn child_is_measure_leaf(&self, n: NodeId) -> bool {
        let node = self.node(n);
        node.layout_children().is_empty() && node.has_measure()
    }
}

impl LayoutContainingBlock for Run {
    type OofItemStyle<'a>
        = &'a LayoutStyle
    where
        Self: 'a;

    fn get_oof_item_style(&self, n: NodeId) -> Self::OofItemStyle<'_> {
        self.style(n)
    }

    fn clear_hoisted_children(&mut self, n: NodeId) {
        self.node_mut(n).clear_hoisted();
    }

    fn add_hoisted_children(&mut self, n: NodeId, hoisted: &[NodeId]) {
        self.node_mut(n).extend_hoisted(hoisted);
    }

    fn get_detailed_layout_info(&self, n: NodeId) -> &DetailedLayoutInfo {
        self.node(n).detailed_info()
    }
}

impl CacheTree for Run {
    fn cache_get(&self, n: NodeId, input: &LayoutInput) -> Option<LayoutOutput> {
        let hit = self.node(n).cache.get_with_options(
            input,
            self.current_needs_overflow,
            self.allow_semantic_for(n),
        );
        crate::trace::cache!(input.run_mode, hit.is_some());
        hit
    }

    fn cache_store(&mut self, n: NodeId, input: &LayoutInput, output: LayoutOutput) {
        self.cache_store_ref(n, input, &output);
    }

    fn cache_store_ref(&mut self, n: NodeId, input: &LayoutInput, output: &LayoutOutput) {
        let has_overflow = self.current_needs_overflow;
        let populate_measure = self.allow_semantic_for(n);
        let parent_height_free = self.allow_semantic_hit
            && input.run_mode == RunMode::PerformLayout
            && input.known_dimensions.width.is_some()
            && input.known_dimensions.height.is_some()
            && self
                .style(n)
                .style_flags()
                .contains(StyleFlags::NO_PERCENT_HEIGHT);
        self.node_mut(n).cache.store_with_options_ref(
            input,
            output,
            has_overflow,
            populate_measure,
            parent_height_free,
        );
    }

    fn cache_clear(&mut self, n: NodeId) {
        let node = self.node_mut(n);
        node.cache.clear();
        node.clear_bounded();
        node.set_speculation_failed(false);
    }
}

impl LayoutBlockContainer for Run {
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

impl LayoutFlexboxContainer for Run {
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
    fn stretch_in_unknown_cross(&self, n: NodeId) -> bool {
        self.node(n).follows_css()
    }

    #[inline(always)]
    fn flex_scratch_mut(&mut self) -> Option<&mut taffy::FlexScratch> {
        Some(self.flex_scratch.get_or_insert_with(take_flex_scratch))
    }

    #[inline]
    fn push_child_ids_to_scratch(&mut self, n: NodeId) -> usize {
        // SAFETY: `solve`'s contract; every node is live and disjoint from `self.flex_scratch`.
        let kids = unsafe { &*node::ptr(n) }.layout_children();
        let scratch = self.flex_scratch.get_or_insert_with(take_flex_scratch);
        scratch.extend_child_ids(kids.iter().map(|&p| id(p)));
        kids.len()
    }

    #[inline]
    fn can_speculate_child(&self, child: NodeId) -> bool {
        if !self.allow_speculative {
            return false;
        }
        let node = self.node(child);
        if node.speculation_failed()
            || node.layout_children().is_empty()
            || !node.follows_css()
            || node.non_css_below > 0
            || node.css.container() != css_schema::ContainerType::Normal
        {
            return false;
        }
        let style = self.style(child);
        const SAFE_SPEC_FLAGS: StyleFlags =
            StyleFlags::NO_PERCENT_HEIGHT.union(StyleFlags::NO_ASPECT_RATIO);
        if !style.style_flags().contains(SAFE_SPEC_FLAGS) {
            return false;
        }
        if !style.min_size().height.is_auto() || !style.max_size().height.is_auto() {
            return false;
        }
        match style.display() {
            Display::Flex => style.flex_wrap() == taffy::FlexWrap::NoWrap,
            Display::Block | Display::FlowRoot => true,
            _ => false,
        }
    }
}

impl LayoutGridContainer for Run {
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
        self.node_mut(n)
            .set_detailed_info(DetailedLayoutInfo::Grid(Box::new(info)));
    }
}
