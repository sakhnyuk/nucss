//! A layout node and the tree it forms.
//!
//! NitroUI's contract (`Layout.h`): every native view owns one node, created on its own with
//! `NLCreate`; a parent borrows its children. So a node is a heap object of its own, and its
//! address is both the `NLNodeRef` the view holds and the [`NodeId`] Taffy's algorithms see.
//! All calls come from one thread (the UI thread), which the contract leaves to the caller.

use std::ffi::{c_int, c_void};
use std::ptr;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};

use taffy::{
    AlignItems, Cache, ClearState, CoreStyle as _, DetailedLayoutInfo, FlexboxContainerStyle as _,
    FlexboxItemStyle as _, Layout, LayoutProp, LayoutStyle, NodeId, Size,
};

use crate::ffi::{NLFrame, NLFrameCallback, NLInsets, NLMeasureCallback};

/// The native measure function of a leaf (a text view), with the context it is called with.
#[derive(Clone, Copy)]
pub(crate) struct Measure {
    pub(crate) callback: NLMeasureCallback,
    pub(crate) context: *mut c_void,
}

/// One call of a node's measure callback: the constraints it got and the size it gave.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Measured {
    pub(crate) width: f32,
    pub(crate) width_mode: c_int,
    pub(crate) height: f32,
    pub(crate) height_mode: c_int,
    pub(crate) size: (f32, f32),
}

/// The native function that gives a text's min-content width, with its context (the view).
#[derive(Clone, Copy)]
pub(crate) struct MinContent {
    pub(crate) callback: unsafe extern "C" fn(*mut c_void) -> f32,
    pub(crate) context: *mut c_void,
}

/// The native function that receives a node's frame, with its context (the view).
#[derive(Clone, Copy)]
pub(crate) struct FrameSink {
    pub(crate) callback: NLFrameCallback,
    pub(crate) context: *mut c_void,
}

/// Maximum number of measurements kept per measured node (FIFO eviction).
pub(crate) const MEASURED_CAP: usize = 8;
/// Inline measurement slots inside [`MeasureState`]; most texts only need 1–2.
const MEASURED_INLINE: usize = 2;

/// Measurement callbacks and FIFO measurement cache for a measured leaf (e.g. `<Text>`).
/// Kept out of line behind `Node::measure: Option<Box<MeasureState>>` so non-text nodes pay 8 B.
pub(crate) struct MeasureState {
    pub(crate) callback: Option<Measure>,
    pub(crate) min_content: Option<MinContent>,
    inline: [Measured; MEASURED_INLINE],
    len: u8,
    overflow: Option<Vec<Measured>>,
}

impl Default for MeasureState {
    fn default() -> Self {
        Self::new()
    }
}

impl MeasureState {
    const EMPTY_MEASURED: Measured = Measured {
        width: 0.0,
        width_mode: 0,
        height: 0.0,
        height_mode: 0,
        size: (0.0, 0.0),
    };

    pub(crate) const fn new() -> Self {
        Self {
            callback: None,
            min_content: None,
            inline: [Self::EMPTY_MEASURED; MEASURED_INLINE],
            len: 0,
            overflow: None,
        }
    }

    #[inline(always)]
    pub(crate) fn is_unreferenced(&self) -> bool {
        self.callback.is_none() && self.min_content.is_none()
    }

    #[inline]
    pub(crate) fn find(&self, mut pred: impl FnMut(&Measured) -> bool) -> Option<&Measured> {
        let len = self.len as usize;
        let inline_len = len.min(MEASURED_INLINE);
        for entry in &self.inline[..inline_len] {
            if pred(entry) {
                return Some(entry);
            }
        }
        if len > MEASURED_INLINE
            && let Some(ov) = self.overflow.as_deref()
        {
            for entry in ov {
                if pred(entry) {
                    return Some(entry);
                }
            }
        }
        None
    }

    #[inline]
    pub(crate) fn push(&mut self, entry: Measured) {
        let len = self.len as usize;
        if len < MEASURED_INLINE {
            self.inline[len] = entry;
            self.len = (len + 1) as u8;
        } else if len < MEASURED_CAP {
            let ov = self
                .overflow
                .get_or_insert_with(|| Vec::with_capacity(MEASURED_CAP - MEASURED_INLINE));
            ov.push(entry);
            self.len = (len + 1) as u8;
        } else {
            // FIFO eviction: drop oldest (`inline[0]`), shift `inline[1]` and `overflow[0]` down.
            self.inline[0] = self.inline[1];
            let ov = self
                .overflow
                .as_mut()
                .expect("overflow present when len == MEASURED_CAP");
            self.inline[1] = ov.remove(0);
            ov.push(entry);
        }
    }

    #[inline]
    pub(crate) fn clear_measured(&mut self) {
        self.len = 0;
        if let Some(ov) = self.overflow.as_mut() {
            ov.clear();
        }
    }

    #[cfg(test)]
    pub(crate) fn measured_len(&self) -> usize {
        self.len as usize
    }
}

/// NitroUI/Yoga-only layout state kept out of line behind `Node::yoga: Option<Box<YogaExtras>>`,
/// separate from `Node::style` (160 B) so a CSS parent in a mixed tree allocates only this small
/// struct instead of a `LayoutStyle`.
#[derive(Default)]
pub(crate) struct YogaExtras {
    /// What the node offers its non-CSS children when they size themselves to their content
    /// (Yoga's `FitContent` bound; see `layout.rs`).
    pub(crate) fit: Size<Option<f32>>,
    /// For a node without CSS: sizes Taffy computed for it under a height bound (`layout::sized`),
    /// reused as Yoga reuses them; emptied when the node is marked dirty.
    pub(crate) bounded: Vec<(taffy::LayoutInput, taffy::Size<f32>)>,
}

/// Rarely used per-node layout state kept out of line behind `Node::rare: Option<Box<RareNode>>`.
pub(crate) struct RareNode {
    /// Place-dependent style override (NitroUI `aspectRatio` in flex, or `calc-size` measurement).
    pub(crate) effective: Option<Box<LayoutStyle>>,
    /// Out-of-flow boxes whose containing block this node was in the last layout.
    pub(crate) hoisted: Vec<NodeId>,
    /// What a CSS Grid container's last layout placed where.
    pub(crate) detailed: DetailedLayoutInfo,
    /// Children in `order`-modified / `display: contents`-flattened layout order.
    pub(crate) ordered: Option<Box<[*mut Node]>>,
    /// Horizontal RTL scroll overflow shift applied to this content node's children at last delivery.
    pub(crate) delivered_rtl_scroll_x: f32,
}

impl Default for RareNode {
    fn default() -> Self {
        Self {
            effective: None,
            hoisted: Vec::new(),
            detailed: DetailedLayoutInfo::None,
            ordered: None,
            delivered_rtl_scroll_x: 0.0,
        }
    }
}

/// Static empty `DetailedLayoutInfo` returned when `Node::rare` is `None`.
static NO_DETAILED_LAYOUT_INFO: DetailedLayoutInfo = DetailedLayoutInfo::None;

/// A layout node; opaque outside the crate (C sees `struct NLNode*`).
pub struct Node {
    pub(crate) cache: Cache,
    /// What CSS knows of the node: its element, classes and states.
    pub(crate) css: CssNode,
    /// Of the last layout, unrounded: relative to the parent, or to the containing block when
    /// the node is out of flow and its parent is not that block.
    pub(crate) layout: Layout,
    pub(crate) parent: *mut Node,
    pub(crate) children: Vec<*mut Node>,
    /// Its unrounded absolute position at the last delivery: its children's frames are snapped
    /// against it, so they are delivered again when it moves.
    pub(crate) delivered_abs: (f64, f64),
    pub(crate) sink: Option<FrameSink>,
    /// Its `layout` prop's style, once a prop was set (`NLSet*`); until then NitroUI's default
    /// ([`Node::prop_style`]). Kept separate from [`YogaExtras`] so mixed-tree parents do not
    /// allocate a `LayoutStyle`.
    pub(crate) style: Option<Box<LayoutStyle>>,
    /// NitroUI/Yoga-only `fit` bound and `bounded` size cache (`None` in pure-CSS trees).
    pub(crate) yoga: Option<Box<YogaExtras>>,
    /// Native measure / min-content callbacks and measurement cache (`None` for non-text views).
    pub(crate) measure: Option<Box<MeasureState>>,
    /// Rarely used layout fields (`effective`, `hoisted`, `detailed`, `ordered`, `delivered_rtl_scroll_x`).
    pub(crate) rare: Option<Box<RareNode>>,
    /// The frame of the last layout, snapped to the pixel grid, relative to the parent.
    pub(crate) frame: NLFrame,
    /// What the view was last given, to deliver only changes.
    pub(crate) applied: NLFrame,
    pub(crate) applied_insets: NLInsets,
    /// Pixels per point: frames are snapped to this grid.
    pub(crate) scale: f32,
    /// Number of non-CSS (`!follows_css()`) nodes among this node's strict DOM descendants.
    pub(crate) non_css_below: u32,
    /// Hint for this node's index in `parent.children` (saturates at `u16::MAX`).
    pub(crate) child_index_hint: u16,
    /// Packed boolean flags (`LAYOUT_PROP`, `TOUCHED`, `TOUCHED_BELOW`, `DIRTY`,
    /// `SPECULATION_FAILED`, `COUNTED_NON_CSS`; bits 6..7 free).
    pub(crate) node_flags: u8,
}

impl Node {
    /// Its `layout` prop was set (an `NLSet*` call): its style is its own, not shared.
    pub(crate) const FLAG_LAYOUT_PROP: u8 = 1 << 0;
    /// Its frame may have changed since the last delivery (`apply`).
    pub(crate) const FLAG_TOUCHED: u8 = 1 << 1;
    /// A node below it is touched.
    pub(crate) const FLAG_TOUCHED_BELOW: u8 = 1 << 2;
    /// The node needs layout: set by a change, cleared by a solve.
    pub(crate) const FLAG_DIRTY: u8 = 1 << 3;
    /// Set when an indefinite-height `PerformLayout` on this node produced a dependent result or
    /// missed a subsequent semantic hit; persists across solves until `mark_dirty` or
    /// `cache_clear` to prevent exponential `2^D` re-speculation.
    pub(crate) const FLAG_SPECULATION_FAILED: u8 = 1 << 4;
    /// Exact mirror of whether this node is currently counted as `+1` in `NON_CSS_ATTACHED` and
    /// its DOM ancestors' `non_css_below` counters (always `false` when `parent.is_null()`).
    pub(crate) const FLAG_COUNTED_NON_CSS: u8 = 1 << 5;

    #[inline(always)]
    pub(crate) fn layout_prop(&self) -> bool {
        self.node_flags & Self::FLAG_LAYOUT_PROP != 0
    }
    #[inline(always)]
    pub(crate) fn set_layout_prop(&mut self, on: bool) {
        if on {
            self.node_flags |= Self::FLAG_LAYOUT_PROP;
        } else {
            self.node_flags &= !Self::FLAG_LAYOUT_PROP;
        }
    }
    #[inline(always)]
    pub(crate) fn touched(&self) -> bool {
        self.node_flags & Self::FLAG_TOUCHED != 0
    }
    #[inline(always)]
    pub(crate) fn set_touched(&mut self, on: bool) {
        if on {
            self.node_flags |= Self::FLAG_TOUCHED;
        } else {
            self.node_flags &= !Self::FLAG_TOUCHED;
        }
    }
    #[inline(always)]
    pub(crate) fn touched_below(&self) -> bool {
        self.node_flags & Self::FLAG_TOUCHED_BELOW != 0
    }
    #[inline(always)]
    pub(crate) fn set_touched_below(&mut self, on: bool) {
        if on {
            self.node_flags |= Self::FLAG_TOUCHED_BELOW;
        } else {
            self.node_flags &= !Self::FLAG_TOUCHED_BELOW;
        }
    }
    #[inline(always)]
    pub(crate) fn dirty(&self) -> bool {
        self.node_flags & Self::FLAG_DIRTY != 0
    }
    #[inline(always)]
    pub(crate) fn set_dirty(&mut self, on: bool) {
        if on {
            self.node_flags |= Self::FLAG_DIRTY;
        } else {
            self.node_flags &= !Self::FLAG_DIRTY;
        }
    }
    #[inline(always)]
    pub(crate) fn speculation_failed(&self) -> bool {
        self.node_flags & Self::FLAG_SPECULATION_FAILED != 0
    }
    #[inline(always)]
    pub(crate) fn set_speculation_failed(&mut self, on: bool) {
        if on {
            self.node_flags |= Self::FLAG_SPECULATION_FAILED;
        } else {
            self.node_flags &= !Self::FLAG_SPECULATION_FAILED;
        }
    }
    #[inline(always)]
    pub(crate) fn counted_non_css(&self) -> bool {
        self.node_flags & Self::FLAG_COUNTED_NON_CSS != 0
    }
    #[inline(always)]
    pub(crate) fn set_counted_non_css(&mut self, on: bool) {
        if on {
            self.node_flags |= Self::FLAG_COUNTED_NON_CSS;
        } else {
            self.node_flags &= !Self::FLAG_COUNTED_NON_CSS;
        }
    }
    #[inline(always)]
    pub(crate) fn clear_delivery_flags(&mut self) {
        self.node_flags &= !(Self::FLAG_TOUCHED | Self::FLAG_TOUCHED_BELOW | Self::FLAG_DIRTY);
    }

    /// Whether this node has a native measure callback (checks `callback`, not just the box,
    /// because `min_content` may be set independently).
    #[inline(always)]
    pub(crate) fn has_measure(&self) -> bool {
        self.measure.as_deref().is_some_and(|m| m.callback.is_some())
    }

    #[inline(always)]
    pub(crate) fn measure_callback(&self) -> Option<Measure> {
        self.measure.as_deref().and_then(|m| m.callback)
    }

    #[inline(always)]
    pub(crate) fn min_content_callback(&self) -> Option<MinContent> {
        self.measure.as_deref().and_then(|m| m.min_content)
    }

    #[inline]
    pub(crate) fn set_measure_callback(&mut self, cb: Option<Measure>) {
        match cb {
            Some(cb) => {
                self.measure
                    .get_or_insert_with(|| Box::new(MeasureState::new()))
                    .callback = Some(cb);
            }
            None => {
                if let Some(m) = self.measure.as_deref_mut() {
                    m.callback = None;
                    m.clear_measured();
                    if m.is_unreferenced() {
                        self.measure = None;
                    }
                }
            }
        }
    }

    #[inline]
    pub(crate) fn set_min_content_callback(&mut self, cb: Option<MinContent>) {
        match cb {
            Some(cb) => {
                self.measure
                    .get_or_insert_with(|| Box::new(MeasureState::new()))
                    .min_content = Some(cb);
            }
            None => {
                if let Some(m) = self.measure.as_deref_mut() {
                    m.min_content = None;
                    if m.is_unreferenced() {
                        self.measure = None;
                    }
                }
            }
        }
    }

    #[inline]
    pub(crate) fn clear_measured(&mut self) {
        if let Some(m) = self.measure.as_deref_mut() {
            m.clear_measured();
        }
    }

    #[inline]
    pub(crate) fn yoga_mut(&mut self) -> &mut YogaExtras {
        self.yoga.get_or_insert_with(Box::default)
    }

    #[inline(always)]
    pub(crate) fn fit(&self) -> Size<Option<f32>> {
        self.yoga.as_deref().map_or(Size::NONE, |y| y.fit)
    }

    #[inline(always)]
    pub(crate) fn bounded(&self) -> &[(taffy::LayoutInput, taffy::Size<f32>)] {
        self.yoga.as_deref().map_or(&[], |y| y.bounded.as_slice())
    }

    #[inline]
    pub(crate) fn clear_bounded(&mut self) {
        if let Some(y) = self.yoga.as_deref_mut() {
            y.bounded.clear();
        }
    }

    #[inline]
    pub(crate) fn rare_mut(&mut self) -> &mut RareNode {
        self.rare.get_or_insert_with(Box::default)
    }

    #[inline(always)]
    pub(crate) fn effective(&self) -> Option<&LayoutStyle> {
        self.rare.as_deref().and_then(|r| r.effective.as_deref())
    }

    #[inline]
    pub(crate) fn set_effective(&mut self, style: Option<Box<LayoutStyle>>) {
        if style.is_none() {
            if let Some(r) = self.rare.as_deref_mut() {
                r.effective = None;
            }
        } else {
            self.rare_mut().effective = style;
        }
    }

    #[inline]
    pub(crate) fn replace_effective(
        &mut self,
        style: Option<Box<LayoutStyle>>,
    ) -> Option<Box<LayoutStyle>> {
        if style.is_none() && self.rare.is_none() {
            return None;
        }
        std::mem::replace(&mut self.rare_mut().effective, style)
    }

    #[inline(always)]
    pub(crate) fn hoisted(&self) -> &[NodeId] {
        self.rare.as_deref().map_or(&[], |r| r.hoisted.as_slice())
    }

    #[inline]
    pub(crate) fn clear_hoisted(&mut self) {
        if let Some(r) = self.rare.as_deref_mut() {
            r.hoisted.clear();
        }
    }

    #[inline]
    pub(crate) fn extend_hoisted(&mut self, hoisted: &[NodeId]) {
        if !hoisted.is_empty() {
            self.rare_mut().hoisted.extend_from_slice(hoisted);
        }
    }

    #[inline(always)]
    pub(crate) fn detailed_info(&self) -> &DetailedLayoutInfo {
        self.rare
            .as_deref()
            .map_or(&NO_DETAILED_LAYOUT_INFO, |r| &r.detailed)
    }

    #[inline]
    pub(crate) fn set_detailed_info(&mut self, info: DetailedLayoutInfo) {
        self.rare_mut().detailed = info;
    }

    #[inline(always)]
    pub(crate) fn ordered(&self) -> Option<&[*mut Node]> {
        self.rare.as_deref().and_then(|r| r.ordered.as_deref())
    }

    #[inline]
    pub(crate) fn set_ordered(&mut self, ordered: Option<Box<[*mut Node]>>) {
        if ordered.is_none() {
            if let Some(r) = self.rare.as_deref_mut() {
                r.ordered = None;
            }
        } else {
            self.rare_mut().ordered = ordered;
        }
    }

    #[inline(always)]
    pub(crate) fn delivered_rtl_scroll_x(&self) -> f32 {
        self.rare
            .as_deref()
            .map_or(0.0, |r| r.delivered_rtl_scroll_x)
    }

    #[inline]
    pub(crate) fn set_delivered_rtl_scroll_x(&mut self, value: f32) {
        if value != 0.0 {
            self.rare_mut().delivered_rtl_scroll_x = value;
        } else if let Some(r) = self.rare.as_deref_mut() {
            r.delivered_rtl_scroll_x = 0.0;
        }
    }
}

/// Rarely used CSS fields kept out of line behind `CssNode::rare: Option<Box<RareCss>>`.
/// Typical CSS nodes (e.g. `.card`, `.title`, `.badge`) leave `CssNode::rare == None`.
#[derive(Debug, Default)]
pub(crate) struct RareCss {
    /// Its `data-*`, `aria-*`, `role`, and `dir` attributes, names in ASCII lowercase.
    pub(crate) attrs: Vec<(Box<str>, Box<str>)>,
    /// Bloom bits for `attrs` (computed with the node's component).
    pub(crate) attr_bloom: [u64; 4],
    /// Which of the stylesheet's compounds that read children and stand left of a rule's subject
    /// (`css_match::ComplexIndex::readers`) the node matched at its last style.
    pub(crate) reader_bits: Box<[u64]>,
    /// The `calc()` handles of `computed`, in the engine's table.
    pub(crate) calcs: Vec<u32>,
    /// The visual properties the node's `style` prop (or a text's own props) sets.
    pub(crate) inline_paint: Vec<css_schema::StyleProp>,
    /// Which `layout` prop fields the node's prop object has (`style::field` bits) plus `display`.
    pub(crate) inline_mask: Option<u64>,
    /// Its motion declarations, transitions, animations and motion listeners.
    pub(crate) motion: Option<Box<crate::motion::NodeMotion>>,
    /// Its computed `container-name`.
    pub(crate) container_names: Vec<String>,
    /// A container's content box `(width, height)` in its last layout.
    pub(crate) container_box: Option<(f32, f32)>,
    /// Its computed `order` (CSS Flexbox §5.4, CSS Grid §9). Guarded by `CssNode::HAS_ORDER`.
    pub(crate) order: i32,
}

/// A node as CSS sees it. A node of NitroUI's own components has no element: only `*` and
/// structural selectors reach it.
#[derive(Debug)]
pub(crate) struct CssNode {
    /// Identifies what the node's style hands its children (`css::Inherited::id`): nodes whose
    /// styles are shared (`css::Cascaded`) have the same one.
    pub(crate) style_id: u64,
    /// The engine generation its style was computed in (see `css.rs`).
    pub(crate) generation: u64,
    /// Its custom properties, which its children inherit (shared empty `Rc` on creation).
    pub(crate) vars: css_vars::Vars,
    /// Its style from CSS with its `layout` prop over it; `None` when no rule reaches it and it
    /// has no `className`, so its `layout` prop style is used as it is.
    pub(crate) computed: Option<std::rc::Rc<LayoutStyle>>,
    /// The visual properties last sent to the painter (or queued), inline paint left out.
    /// Shared directly with `Cascaded::list` until box-paint or motion mutates it via CoW.
    pub(crate) paint: Option<std::rc::Rc<crate::css::PaintList>>,
    /// What the node hands its children for visual inheritance (text styles, colors).
    pub(crate) paint_inherited: Option<std::rc::Rc<css_paint::Inherited>>,
    /// What computing its paint in its laid-out box needs (kept inline: `border-radius` is
    /// common on cards/avatars/buttons, so keeping this 8 B pointer inline keeps `rare == None`).
    pub(crate) paint_input: Option<std::rc::Rc<crate::css::PaintInput>>,
    /// Rarely used CSS fields (`attrs`, `calcs`, `inline_*`, `motion`, containers, `order`).
    pub(crate) rare: Option<Box<RareCss>>,
    /// Interned handle to its `className` list (split at ASCII whitespace, author order,
    /// deduplicated) in `Engine::classes`.
    pub(crate) class_list: crate::intern::ClassListId,
    /// The number of its kind (element and classes, `css::kind_changed`): its simple rules and
    /// base bloom (`Engine::kind_blooms`) are looked up by it.
    pub(crate) kind_id: u32,
    /// Its computed font size in pt: `em` for its children.
    pub(crate) em: f32,
    /// Packed CSS flags, dirty state, `ContainerType`, `HAS_ORDER`, and `PAINT_PENDING`.
    pub(crate) bits: u32,
    pub(crate) element: Option<css_schema::ComponentId>,
    /// The `css_schema::State` bits its host switches: pressed, focused, hover (`NUCState`). The
    /// ones the engine evaluates (disabled, enabled, read-write, focus-within) come from `flags`, the
    /// element and the tree (`css::Tree::states`).
    pub(crate) states: u8,
    /// `css::flag` bits from its component's props: a control (it takes `disabled`), disabled,
    /// read-only, inert.
    pub(crate) flags: u8,
}

impl CssNode {
    /// It has a computed `z-index` (kept in `Engine::stacks`): nodes without one, nearly all, never look it up.
    pub(crate) const HAS_Z: u32 = 1 << 0;
    /// Its computed `display` is `contents` (where it can be, `css::take_style`): no box of its own; its children are
    /// laid out as its parent's (`Node::layout_children`).
    pub(crate) const CONTENTS: u32 = 1 << 1;
    /// Its `ordered` holds its layout children with a `contents` child's children in its place (and sorted by `order`
    /// in a flex or grid container): taken whatever its display.
    pub(crate) const FLAT: u32 = 1 << 2;
    /// It is the containing block of its out-of-flow descendants, `fixed` ones too, by a `transform`, a `filter` or a
    /// `perspective` (`css_values::contains_out_of_flow`), whatever its `position`.
    pub(crate) const CONTAINS_OOF: u32 = 1 << 3;
    /// Its computed `text-wrap-mode` is `nowrap`: a text measured as one line (`layout.rs` `measure_leaf`).
    pub(crate) const NOWRAP: u32 = 1 << 4;
    /// It is no target of a press itself (`stacking::self_off`: `pointer-events: none`, `visibility: hidden`,
    /// `display: contents`), kept with its style so a tree change reads no style to know it.
    pub(crate) const OFF: u32 = 1 << 5;
    /// A scroll view whose `overflow` closes its x axis to the user (`css_values::scroll_locks`): its content takes
    /// no overflow along it (`apply.rs`).
    pub(crate) const LOCK_X: u32 = 1 << 6;
    /// The same for the y axis.
    pub(crate) const LOCK_Y: u32 = 1 << 7;
    /// It is a text with styled runs, or one that can be pressed as a whole (`crate::runs` keeps something for it): its
    /// children are its runs, elements for the cascade and no boxes, and it stays a measured leaf
    /// (`Node::layout_children`).
    pub(crate) const RUNS: u32 = 1 << 8;
    /// It is a styled run inside a text (a nested text, `NUCElementTextRun`): an element for the cascade, with no box
    /// and nothing painted of its own. Its styles reach the painter in its text's `-nuc-runs` value.
    pub(crate) const RUN: u32 = 1 << 9;
    /// The engine's own document root of the values JS reads (`crate::values`), and a run: styled as any element,
    /// never painted, never animated (it has no view).
    pub(crate) const VALUES_ONLY: u32 = 1 << 10;
    /// Native `:active` / `:hover` observers have been attached to this node's view through the
    /// engine's state tracker (`nuc_set_state_tracker` / `nuc_set_node_state_tracker`).
    pub(crate) const STATE_TRACKED: u32 = 1 << 11;
    /// This node has one or more inline CSS custom properties in `Engine::inline_vars`.
    pub(crate) const INLINE_VARS: u32 = 1 << 12;
    /// One or more custom properties on this node are watched via `nuc_node_watch_value`.
    pub(crate) const WATCHED_VARS: u32 = 1 << 13;
    /// This node is queued in `Engine::track_queue` awaiting native state-tracker attachment.
    pub(crate) const TRACK_QUEUED: u32 = 1 << 14;
    /// Anonymous scroll content view (`ScrollViewContent`).
    pub(crate) const ANONYMOUS: u32 = 1 << 15;
    /// Focus is on this node or a descendant (`:focus-within`).
    pub(crate) const FOCUS_WITHIN: u32 = 1 << 16;
    /// Its style must be computed again before the next layout.
    pub(crate) const RESTYLE: u32 = 1 << 17;
    /// Its descendants' styles must also be computed again.
    pub(crate) const SUBTREE: u32 = 1 << 18;
    /// A descendant is marked for restyle.
    pub(crate) const BELOW: u32 = 1 << 19;
    /// Box-dependent paint must be computed at the next layout delivery.
    pub(crate) const PAINT_BOX_DUE: u32 = 1 << 20;
    /// It has been painted: a new size is reported to the painter.
    pub(crate) const PAINTED: u32 = 1 << 21;
    /// Its style takes a value from its parent's layout (`inherit` on a non-inherited property).
    pub(crate) const INHERITS_LAYOUT: u32 = 1 << 22;
    /// Its style read a query container (`@container` or `cq*` units).
    pub(crate) const READS_CONTAINERS: u32 = 1 << 23;
    /// A matched rule's `@container` condition has a `style()` query.
    pub(crate) const READS_STYLE_QUERIES: u32 = 1 << 24;
    /// 2-bit shift for `ContainerType` (`Normal = 0`, `Size = 1`, `InlineSize = 2`).
    const CONTAINER_SHIFT: u32 = 25;
    const CONTAINER_MASK: u32 = 0b11 << Self::CONTAINER_SHIFT;
    /// Its computed `order` is non-zero (stored in `RareCss::order`).
    pub(crate) const HAS_ORDER: u32 = 1 << 27;
    /// Exact indicator that `Engine::paint_pending` holds a non-empty list for this node.
    pub(crate) const PAINT_PENDING: u32 = 1 << 28;

    #[inline(always)]
    pub(crate) fn has_z(&self) -> bool {
        self.bits & Self::HAS_Z != 0
    }
    #[inline(always)]
    pub(crate) fn contents(&self) -> bool {
        self.bits & Self::CONTENTS != 0
    }
    #[inline(always)]
    pub(crate) fn flat(&self) -> bool {
        self.bits & Self::FLAT != 0
    }
    #[inline(always)]
    pub(crate) fn contains_oof(&self) -> bool {
        self.bits & Self::CONTAINS_OOF != 0
    }
    #[inline(always)]
    pub(crate) fn nowrap(&self) -> bool {
        self.bits & Self::NOWRAP != 0
    }
    #[inline(always)]
    pub(crate) fn off(&self) -> bool {
        self.bits & Self::OFF != 0
    }
    #[inline(always)]
    pub(crate) fn has_runs(&self) -> bool {
        self.bits & Self::RUNS != 0
    }
    #[inline(always)]
    pub(crate) fn run(&self) -> bool {
        self.bits & Self::RUN != 0
    }
    #[inline(always)]
    pub(crate) fn values_only(&self) -> bool {
        self.bits & Self::VALUES_ONLY != 0
    }
    #[inline(always)]
    pub(crate) fn state_tracked(&self) -> bool {
        self.bits & Self::STATE_TRACKED != 0
    }
    #[inline(always)]
    pub(crate) fn has_inline_vars(&self) -> bool {
        self.bits & Self::INLINE_VARS != 0
    }
    #[inline(always)]
    pub(crate) fn watched_vars(&self) -> bool {
        self.bits & Self::WATCHED_VARS != 0
    }
    #[inline(always)]
    pub(crate) fn track_queued(&self) -> bool {
        self.bits & Self::TRACK_QUEUED != 0
    }
    #[inline(always)]
    pub(crate) fn anonymous(&self) -> bool {
        self.bits & Self::ANONYMOUS != 0
    }
    #[inline(always)]
    pub(crate) fn focus_within(&self) -> bool {
        self.bits & Self::FOCUS_WITHIN != 0
    }
    #[inline(always)]
    pub(crate) fn restyle(&self) -> bool {
        self.bits & Self::RESTYLE != 0
    }
    #[inline(always)]
    pub(crate) fn subtree(&self) -> bool {
        self.bits & Self::SUBTREE != 0
    }
    #[inline(always)]
    pub(crate) fn below(&self) -> bool {
        self.bits & Self::BELOW != 0
    }
    #[inline(always)]
    pub(crate) fn paint_box_due(&self) -> bool {
        self.bits & Self::PAINT_BOX_DUE != 0
    }
    #[inline(always)]
    pub(crate) fn painted(&self) -> bool {
        self.bits & Self::PAINTED != 0
    }
    #[inline(always)]
    pub(crate) fn inherits_layout(&self) -> bool {
        self.bits & Self::INHERITS_LAYOUT != 0
    }
    #[inline(always)]
    pub(crate) fn reads_containers(&self) -> bool {
        self.bits & Self::READS_CONTAINERS != 0
    }
    #[inline(always)]
    pub(crate) fn reads_style_queries(&self) -> bool {
        self.bits & Self::READS_STYLE_QUERIES != 0
    }
    #[inline(always)]
    pub(crate) fn has_paint_pending(&self) -> bool {
        self.bits & Self::PAINT_PENDING != 0
    }

    #[inline(always)]
    pub(crate) fn set_flag(&mut self, bit: u32, on: bool) {
        debug_assert_eq!(bit & Self::LAYOUT, 0, "use CssNode::set for LAYOUT bits");
        if on {
            self.bits |= bit;
        } else {
            self.bits &= !bit;
        }
    }

    #[inline(always)]
    pub(crate) fn set_anonymous(&mut self, on: bool) {
        self.set_flag(Self::ANONYMOUS, on);
    }
    #[inline(always)]
    pub(crate) fn set_focus_within(&mut self, on: bool) {
        self.set_flag(Self::FOCUS_WITHIN, on);
    }
    #[inline(always)]
    pub(crate) fn set_restyle(&mut self, on: bool) {
        self.set_flag(Self::RESTYLE, on);
    }
    #[inline(always)]
    pub(crate) fn set_subtree(&mut self, on: bool) {
        self.set_flag(Self::SUBTREE, on);
    }
    #[inline(always)]
    pub(crate) fn set_below(&mut self, on: bool) {
        self.set_flag(Self::BELOW, on);
    }
    #[inline(always)]
    pub(crate) fn set_paint_box_due(&mut self, on: bool) {
        self.set_flag(Self::PAINT_BOX_DUE, on);
    }
    #[inline(always)]
    pub(crate) fn set_painted(&mut self, on: bool) {
        self.set_flag(Self::PAINTED, on);
    }
    #[inline(always)]
    pub(crate) fn set_inherits_layout(&mut self, on: bool) {
        self.set_flag(Self::INHERITS_LAYOUT, on);
    }
    #[inline(always)]
    pub(crate) fn set_reads_containers(&mut self, on: bool) {
        self.set_flag(Self::READS_CONTAINERS, on);
    }
    #[inline(always)]
    pub(crate) fn set_reads_style_queries(&mut self, on: bool) {
        self.set_flag(Self::READS_STYLE_QUERIES, on);
    }
    #[inline(always)]
    pub(crate) fn set_paint_pending(&mut self, on: bool) {
        self.set_flag(Self::PAINT_PENDING, on);
    }
    #[inline(always)]
    pub(crate) fn clear_restyle_flags(&mut self) {
        self.bits &= !(Self::RESTYLE | Self::SUBTREE | Self::BELOW);
    }
    #[inline(always)]
    pub(crate) fn any_restyle_flag(&self) -> bool {
        self.bits & (Self::RESTYLE | Self::SUBTREE | Self::BELOW) != 0
    }

    #[inline(always)]
    pub(crate) fn container(&self) -> css_schema::ContainerType {
        match (self.bits & Self::CONTAINER_MASK) >> Self::CONTAINER_SHIFT {
            1 => css_schema::ContainerType::Size,
            2 => css_schema::ContainerType::InlineSize,
            _ => css_schema::ContainerType::Normal,
        }
    }

    #[inline(always)]
    pub(crate) fn set_container(&mut self, c: css_schema::ContainerType) {
        let code = match c {
            css_schema::ContainerType::Size => 1,
            css_schema::ContainerType::InlineSize => 2,
            _ => 0u32,
        };
        self.bits = (self.bits & !Self::CONTAINER_MASK) | (code << Self::CONTAINER_SHIFT);
    }

    #[inline(always)]
    pub(crate) fn paint_slice(&self) -> &[(css_schema::StyleProp, css_paint::StyleValue)] {
        self.paint.as_deref().map_or(&[], Vec::as_slice)
    }

    #[inline(always)]
    pub(crate) fn paint_is_empty(&self) -> bool {
        self.paint.as_deref().is_none_or(Vec::is_empty)
    }

    #[inline]
    pub(crate) fn rare_mut(&mut self) -> &mut RareCss {
        self.rare.get_or_insert_with(Box::default)
    }

    #[inline(always)]
    pub(crate) fn attrs(&self) -> &[(Box<str>, Box<str>)] {
        self.rare.as_deref().map_or(&[], |r| r.attrs.as_slice())
    }

    #[inline(always)]
    pub(crate) fn attr_bloom(&self) -> Option<[u64; 4]> {
        self.rare
            .as_deref()
            .filter(|r| !r.attrs.is_empty())
            .map(|r| r.attr_bloom)
    }

    #[inline(always)]
    pub(crate) fn reader_bits(&self) -> &[u64] {
        self.rare.as_deref().map_or(&[], |r| &r.reader_bits)
    }

    #[inline]
    pub(crate) fn set_reader_bits(&mut self, bits: &[u64]) {
        if bits.is_empty() {
            if let Some(r) = self.rare.as_deref_mut() {
                r.reader_bits = Box::default();
            }
        } else {
            self.rare_mut().reader_bits = bits.into();
        }
    }

    #[inline(always)]
    pub(crate) fn calcs(&self) -> &[u32] {
        self.rare.as_deref().map_or(&[], |r| r.calcs.as_slice())
    }

    #[inline]
    pub(crate) fn take_calcs(&mut self) -> Vec<u32> {
        self.rare
            .as_deref_mut()
            .map_or_else(Vec::new, |r| std::mem::take(&mut r.calcs))
    }

    #[inline]
    pub(crate) fn replace_calcs(&mut self, calcs: Vec<u32>) -> Vec<u32> {
        if calcs.is_empty() && self.rare.is_none() {
            return Vec::new();
        }
        std::mem::replace(&mut self.rare_mut().calcs, calcs)
    }

    #[inline(always)]
    pub(crate) fn paint_input(&self) -> Option<&std::rc::Rc<crate::css::PaintInput>> {
        self.paint_input.as_ref()
    }

    #[inline(always)]
    pub(crate) fn replace_paint_input(
        &mut self,
        input: Option<std::rc::Rc<crate::css::PaintInput>>,
    ) -> Option<std::rc::Rc<crate::css::PaintInput>> {
        std::mem::replace(&mut self.paint_input, input)
    }

    #[inline(always)]
    pub(crate) fn inline_paint(&self) -> &[css_schema::StyleProp] {
        self.rare
            .as_deref()
            .map_or(&[], |r| r.inline_paint.as_slice())
    }

    #[inline]
    pub(crate) fn set_inline_paint(&mut self, props: Vec<css_schema::StyleProp>) -> bool {
        if props.is_empty() && self.rare.is_none() {
            return false;
        }
        let r = self.rare_mut();
        if r.inline_paint == props {
            return false;
        }
        r.inline_paint = props;
        true
    }

    #[inline(always)]
    pub(crate) fn inline_mask(&self) -> Option<u64> {
        self.rare.as_deref().and_then(|r| r.inline_mask)
    }

    #[inline]
    pub(crate) fn set_inline_mask(&mut self, mask: Option<u64>) {
        if mask.is_none() {
            if let Some(r) = self.rare.as_deref_mut() {
                r.inline_mask = None;
            }
        } else {
            self.rare_mut().inline_mask = mask;
        }
    }

    #[inline(always)]
    pub(crate) fn has_motion(&self) -> bool {
        self.rare.as_deref().is_some_and(|r| r.motion.is_some())
    }

    #[inline(always)]
    pub(crate) fn motion(&self) -> Option<&crate::motion::NodeMotion> {
        self.rare.as_deref().and_then(|r| r.motion.as_deref())
    }

    #[inline(always)]
    pub(crate) fn motion_mut(&mut self) -> Option<&mut crate::motion::NodeMotion> {
        self.rare.as_deref_mut().and_then(|r| r.motion.as_deref_mut())
    }

    #[inline]
    pub(crate) fn motion_or_insert_default(&mut self) -> &mut crate::motion::NodeMotion {
        self.rare_mut().motion.get_or_insert_default()
    }

    #[inline]
    pub(crate) fn clear_motion(&mut self) {
        if let Some(r) = self.rare.as_deref_mut() {
            r.motion = None;
        }
    }

    #[inline(always)]
    pub(crate) fn container_names(&self) -> &[String] {
        self.rare
            .as_deref()
            .map_or(&[], |r| r.container_names.as_slice())
    }

    #[inline]
    pub(crate) fn set_container_names(&mut self, names: &[String]) {
        if names.is_empty() {
            if let Some(r) = self.rare.as_deref_mut() {
                r.container_names.clear();
            }
        } else {
            let dst = &mut self.rare_mut().container_names;
            dst.clear();
            dst.extend_from_slice(names);
        }
    }

    #[inline(always)]
    pub(crate) fn container_box(&self) -> Option<(f32, f32)> {
        self.rare.as_deref().and_then(|r| r.container_box)
    }

    #[inline]
    pub(crate) fn set_container_box(&mut self, b: Option<(f32, f32)>) {
        if b.is_none() {
            if let Some(r) = self.rare.as_deref_mut() {
                r.container_box = None;
            }
        } else {
            self.rare_mut().container_box = b;
        }
    }

    #[inline(always)]
    pub(crate) fn order(&self) -> i32 {
        if self.bits & Self::HAS_ORDER == 0 {
            0
        } else {
            self.rare.as_deref().map_or(0, |r| r.order)
        }
    }

    #[inline]
    pub(crate) fn set_order(&mut self, order: i32) {
        if order == 0 {
            self.bits &= !Self::HAS_ORDER;
            if let Some(r) = self.rare.as_deref_mut() {
                r.order = 0;
            }
        } else {
            self.bits |= Self::HAS_ORDER;
            self.rare_mut().order = order;
        }
    }

    /// Whether this node has a `dir` attribute.
    pub(crate) fn has_dir_attr(&self) -> bool {
        self.attrs().iter().any(|(k, _)| &**k == "dir")
    }

    /// Directionality hint from this node's own `dir` attribute (`ltr`, `rtl`, or `auto`
    /// resolved via `flag::AUTO_RTL`); `None` when absent or not a valid keyword.
    pub(crate) fn dir_hint(&self) -> Option<css_schema::Direction> {
        let value = self
            .attrs()
            .iter()
            .find(|(k, _)| &**k == "dir")
            .map(|(_, v)| &**v)?;
        if value.eq_ignore_ascii_case("rtl") {
            Some(css_schema::Direction::Rtl)
        } else if value.eq_ignore_ascii_case("ltr") {
            Some(css_schema::Direction::Ltr)
        } else if value.eq_ignore_ascii_case("auto") {
            Some(if self.flags & crate::css::flag::AUTO_RTL != 0 {
                css_schema::Direction::Rtl
            } else {
                css_schema::Direction::Ltr
            })
        } else {
            None
        }
    }
    /// Whether the user can't scroll its x and y axes (a scroll view of the package's; `false` for every other node).
    pub(crate) fn locks(&self) -> (bool, bool) {
        (self.bits & Self::LOCK_X != 0, self.bits & Self::LOCK_Y != 0)
    }
    pub(crate) fn set(&mut self, bit: u32, on: bool) {
        let before = self.bits & Self::LAYOUT != 0;
        let had_runs = self.bits & Self::RUNS != 0;
        if on {
            self.bits |= bit;
        } else {
            self.bits &= !bit;
        }
        let after = self.bits & Self::LAYOUT != 0;
        if had_runs != (self.bits & Self::RUNS != 0) {
            if had_runs {
                WITH_RUNS.fetch_sub(1, Relaxed);
            } else {
                WITH_RUNS.fetch_add(1, Relaxed);
            }
        }
        if before != after {
            if after {
                FLAGGED.fetch_add(1, Relaxed);
            } else {
                FLAGGED.fetch_sub(1, Relaxed);
            }
        }
    }

    /// The flags layout reads.
    pub(crate) const LAYOUT: u32 = Self::CONTENTS | Self::CONTAINS_OOF | Self::NOWRAP | Self::RUNS;

    /// A node going away: it no longer counts in [`any_flagged`].
    pub(crate) fn forget_flags(&mut self) {
        self.set(Self::LAYOUT, false);
    }
}

/// How many nodes have one of the flags layout reads (`CssNode::LAYOUT`): while none has, layout reads no node's
/// flags (a tree without `display: contents`, a `transform` or `nowrap` pays nothing for them).
static FLAGGED: AtomicU32 = AtomicU32::new(0);

/// Whether some node has one of the flags layout reads.
#[inline]
pub(crate) fn any_flagged() -> bool {
    FLAGGED.load(Relaxed) != 0
}

/// How many texts have runs (`CssNode::RUNS`): while none has, the children of a node are asked for without
/// reading the node's flags (the hottest question of a layout).
static WITH_RUNS: AtomicU32 = AtomicU32::new(0);

/// Whether some text has runs.
#[inline]
pub(crate) fn any_runs() -> bool {
    WITH_RUNS.load(Relaxed) != 0
}

pub(crate) fn flagged_count() -> u32 {
    FLAGGED.load(Relaxed)
}

pub(crate) fn runs_count() -> u32 {
    WITH_RUNS.load(Relaxed)
}

/// How many live attached nodes (`!parent.is_null()`) do not follow CSS (`!follows_css()`).
static NON_CSS_ATTACHED: AtomicU32 = AtomicU32::new(0);

pub(crate) fn non_css_attached_count() -> u32 {
    NON_CSS_ATTACHED.load(Relaxed)
}

#[inline]
pub(crate) fn inc_non_css_attached() {
    NON_CSS_ATTACHED.fetch_add(1, Relaxed);
}

#[inline]
pub(crate) fn dec_non_css_attached() {
    let prev = NON_CSS_ATTACHED.fetch_sub(1, Relaxed);
    debug_assert!(prev > 0, "NON_CSS_ATTACHED underflow");
}

#[inline]
pub(crate) fn dec_non_css_attached_by(count: u32) {
    let prev = NON_CSS_ATTACHED.fetch_sub(count, Relaxed);
    debug_assert!(prev >= count, "NON_CSS_ATTACHED underflow");
}

thread_local! {
    /// Shared empty custom-property map so `CssNode::default` allocates no `Rc<BTreeMap>` per node.
    static EMPTY_VARS: css_vars::Vars = css_vars::Vars::new();
}

#[inline]
pub(crate) fn empty_vars() -> css_vars::Vars {
    EMPTY_VARS.with(css_vars::Vars::clone)
}

impl Default for CssNode {
    fn default() -> Self {
        CssNode {
            style_id: 0,
            generation: 0,
            vars: empty_vars(),
            computed: None,
            paint: None,
            paint_inherited: None,
            paint_input: None,
            rare: None,
            class_list: crate::intern::ClassListId::EMPTY,
            kind_id: 0,
            em: css_values::ROOT_FONT_SIZE,
            bits: Self::RESTYLE,
            element: None,
            states: 0,
            flags: 0,
        }
    }
}

impl Node {
    /// The children as layout takes them: in `order`-modified document order in a flex or grid
    /// container, the only ones whose items `order` applies to (CSS Display 3 §5.1), else in
    /// document order.
    #[inline(always)]
    pub(crate) fn layout_children(&self) -> &[*mut Node] {
        if !any_runs() && self.rare.is_none() && self.children.len() != 1 {
            return &self.children;
        }
        self.layout_children_slow()
    }

    #[cold]
    #[inline(never)]
    fn layout_children_slow(&self) -> &[*mut Node] {
        // A text's runs are no boxes: the text is a leaf, measured as a whole.
        if any_runs() && self.css.has_runs() {
            return &[];
        }
        let from = self.scroll_content().unwrap_or(self);
        if let Some(ordered) = from.ordered()
            && ((any_flagged() && from.css.flat())
                || matches!(
                    self.styled().display(),
                    taffy::Display::Flex | taffy::Display::Grid
                ))
        {
            return ordered;
        }
        &from.children
    }

    /// A scroll view's anonymous content node, when it is the node's only child.
    pub(crate) fn scroll_content(&self) -> Option<&Node> {
        match self.children.as_slice() {
            // SAFETY: a node's children are live while it is.
            [only] if unsafe { &**only }.css.anonymous() => Some(unsafe { &**only }),
            _ => None,
        }
    }

    /// The node's parent as the layout sees it: a scroll view's anonymous content and a `display: contents` box are
    /// skipped.
    pub(crate) fn layout_parent(&self) -> *mut Node {
        let mut p = self.parent;
        // SAFETY: a node's parent is live while it is.
        if !p.is_null() && unsafe { &*p }.css.anonymous() {
            p = unsafe { &*p }.parent;
        }
        if !any_flagged() {
            return p;
        }
        // SAFETY: as above.
        while !p.is_null() && (unsafe { &*p }.css.anonymous() || unsafe { &*p }.css.contents()) {
            p = unsafe { &*p }.parent;
        }
        p
    }

    /// The style the node is laid out with, before the place-dependent adjustments
    /// (`effective`): from CSS when CSS reaches it, else its `layout` prop.
    pub(crate) fn styled(&self) -> &LayoutStyle {
        match self.css.computed.as_deref() {
            Some(computed) => computed,
            None => self.prop_style(),
        }
    }

    /// Its `layout` prop's style: NitroUI's default until a prop is set.
    pub(crate) fn prop_style(&self) -> &LayoutStyle {
        match self.style.as_deref() {
            Some(style) => style,
            None => crate::style::nitro_default_layout_ref(),
        }
    }

    /// Atomically applies one `layout` prop update to this node's [`LayoutStyle`], allocating
    /// it from NitroUI's default the first time.
    #[inline]
    pub(crate) fn set_prop_style(&mut self, prop: LayoutProp) {
        let slot = self
            .style
            .get_or_insert_with(|| Box::new(crate::style::nitro_default_layout_ref().clone()));
        slot.apply_prop(prop);
    }

    /// Whether the node is a CSS box rather than a node NitroUI's providers lay out: one of
    /// nucss's components (it has an element), with a `className` or without, or a scroll
    /// view's anonymous content. A node of NitroUI's own has no element and keeps NitroUI's
    /// semantics, also when a rule reaches it.
    pub(crate) fn follows_css(&self) -> bool {
        self.css.element.is_some() || self.css.anonymous()
    }
}

impl Node {
    /// Inlined into `NLCreate`, so the node is built in its heap box and not copied there: it
    /// is about 1 KB, and a view is created far more often than anything else is done to it.
    #[inline]
    pub(crate) fn new(scale: f32) -> Node {
        Node {
            cache: Cache::new(),
            css: CssNode::default(),
            layout: Layout::new(),
            parent: ptr::null_mut(),
            children: Vec::new(),
            delivered_abs: (f64::NAN, f64::NAN),
            sink: None,
            style: None,
            yoga: None,
            measure: None,
            rare: None,
            frame: NLFrame::ZERO,
            applied: NLFrame::UNSET,
            applied_insets: NLInsets::ZERO,
            scale,
            non_css_below: 0,
            child_index_hint: 0,
            node_flags: Self::FLAG_TOUCHED | Self::FLAG_DIRTY,
        }
    }
}

/// A node as `NLCreate` allocates it: the node, then the thread that made it ([`thread_tag`]): the
/// one whose engine state knows it, which alone may free it (`NLDestroy` from another thread waits
/// for it, `ffi::drain_destroys`). Beside the node, not in it: `Node`'s own layout stays as it is.
#[repr(C)]
pub(crate) struct Owned {
    pub(crate) node: Node,
    pub(crate) owner: usize,
}

impl Owned {
    /// The thread that made `n`.
    ///
    /// # Safety
    ///
    /// `n` came from `NLCreate` and is live; `owner` is never written after it.
    pub(crate) unsafe fn owner_of(n: *mut Node) -> usize {
        // SAFETY: `node` is the first field of a `repr(C)` `Owned`: `n` is its address.
        unsafe { (*n.cast::<Owned>()).owner }
    }
}

thread_local! {
    static TAG: u8 = const { 0 };
}

/// The calling thread, as a number: the address of a thread-local (no allocation, no lock).
pub(crate) fn thread_tag() -> usize {
    TAG.with(|t| t as *const u8 as usize)
}

pub(crate) fn id(node: *mut Node) -> NodeId {
    NodeId::from(node as usize)
}

pub(crate) fn ptr(id: NodeId) -> *mut Node {
    usize::from(id) as *mut Node
}

/// The node behind a pointer the contract handed us.
///
/// # Safety
///
/// `node` is a live node made by [`crate::ffi::NLCreate`], used on the thread that owns the
/// tree, and no other reference to it is alive.
pub(crate) unsafe fn at<'a>(node: *mut Node) -> &'a mut Node {
    // SAFETY: the caller's contract.
    unsafe { &mut *node }
}

/// Adds `delta` to `non_css_below` on `start` and all of its DOM ancestors.
///
/// # Safety
///
/// `start` (if non-null) and all of its DOM ancestors are live nodes on this thread.
unsafe fn add_non_css_below_ancestors(mut start: *mut Node, delta: u32) {
    while !start.is_null() {
        // SAFETY: live ancestors.
        let n = unsafe { at(start) };
        n.non_css_below += delta;
        start = n.parent;
    }
}

/// Subtracts `delta` from `non_css_below` on `start` and all of its DOM ancestors.
///
/// # Safety
///
/// `start` (if non-null) and all of its DOM ancestors are live nodes on this thread.
unsafe fn sub_non_css_below_ancestors(mut start: *mut Node, delta: u32) {
    while !start.is_null() {
        // SAFETY: live ancestors.
        let n = unsafe { at(start) };
        debug_assert!(n.non_css_below >= delta, "non_css_below underflow");
        n.non_css_below -= delta;
        start = n.parent;
    }
}

/// Verifies the per-subtree `non_css_below` and `FLAG_COUNTED_NON_CSS` invariants over the
/// entire subtree rooted at `root`.
///
/// # Safety
///
/// `root` and every node below it are live nodes on this thread.
#[cfg(test)]
pub(crate) unsafe fn debug_assert_non_css_below(root: *mut Node) -> u32 {
    // SAFETY: live tree.
    let n = unsafe { &*root };
    let expected_counted = !n.parent.is_null() && !n.follows_css();
    debug_assert_eq!(
        n.counted_non_css(),
        expected_counted,
        "FLAG_COUNTED_NON_CSS out of sync with follows_css()/parent"
    );
    let mut below = 0u32;
    for &child in &n.children {
        // SAFETY: live child.
        let c = unsafe { &*child };
        debug_assert_eq!(c.parent, root, "child.parent mismatch");
        below += unsafe { debug_assert_non_css_below(child) };
    }
    debug_assert_eq!(
        n.non_css_below, below,
        "non_css_below mismatch: stored={}, actual={below}",
        n.non_css_below
    );
    below + u32::from(!n.follows_css())
}

/// Says a node's layout is outdated: its cache and those of its ancestors are cleared.
///
/// Also keeps ancestors' `non_css_below` synchronized when `nuc_node_set_element` toggles
/// `follows_css()` on an already-attached node (which unconditionally calls `mark_dirty(n)`
/// right after updating `css.element`/`css.anonymous` and `NON_CSS_ATTACHED`).
///
/// # Safety
///
/// As [`at`], for the node and its ancestors.
pub(crate) unsafe fn mark_dirty(node: *mut Node) {
    // SAFETY: live nodes, see above.
    let n_ref = unsafe { at(node) };
    if !n_ref.parent.is_null() {
        let want = !n_ref.follows_css();
        let had = n_ref.counted_non_css();
        if want != had {
            n_ref.set_counted_non_css(want);
            if want {
                // SAFETY: live ancestors.
                unsafe { add_non_css_below_ancestors(n_ref.parent, 1) };
            } else {
                // SAFETY: live ancestors.
                unsafe { sub_non_css_below_ancestors(n_ref.parent, 1) };
            }
        }
    }
    // Its content changed: what it measured before no longer holds.
    n_ref.clear_measured();
    let mut at_node = node;
    while !at_node.is_null() {
        // SAFETY: live nodes, see above.
        let n = unsafe { at(at_node) };
        n.set_dirty(true);
        // Its sizes depend on what changed below, as Taffy's cache does.
        n.clear_bounded();
        n.set_speculation_failed(false);
        // An empty cache says the ancestors were cleared with it; not a scroll view's anonymous
        // content or a `display: contents` wrapper, which layout never caches (neither has a box
        // of its own there).
        if matches!(n.cache.clear(), ClearState::AlreadyEmpty)
            && at_node != node
            && !n.css.anonymous()
            && !n.css.contents()
        {
            break;
        }
        at_node = n.parent;
    }
}

/// Says a node's frame must be delivered again at the next `apply`, and leads it there from the
/// root.
///
/// # Safety
///
/// As [`at`], for the node and its ancestors.
pub(crate) unsafe fn touch(node: *mut Node) {
    // SAFETY: the caller's contract.
    let n = unsafe { at(node) };
    n.set_touched(true);
    let mut p = n.parent;
    while !p.is_null() {
        // SAFETY: as above.
        let up = unsafe { at(p) };
        if up.touched_below() {
            break;
        }
        up.set_touched_below(true);
        p = up.parent;
    }
}

/// Finds `child`'s index in `children`, checking O(1) fast paths first (`last`,
/// `child_index_hint`, `hint ± 1`, `first`) before falling back to `rposition` (and refreshing
/// the hint on fallback).
///
/// # Safety
///
/// `child` is a live node on this thread.
#[inline]
pub(crate) unsafe fn find_child_index(children: &[*mut Node], child: *mut Node) -> Option<usize> {
    let len = children.len();
    if len == 0 {
        return None;
    }
    if children[len - 1] == child {
        return Some(len - 1);
    }
    // SAFETY: live node.
    let h = unsafe { &*child }.child_index_hint as usize;
    if h < len && children[h] == child {
        return Some(h);
    }
    if h > 0 && h - 1 < len && children[h - 1] == child {
        // SAFETY: live node.
        unsafe { at(child) }.child_index_hint = (h - 1).min(u16::MAX as usize) as u16;
        return Some(h - 1);
    }
    if h + 1 < len && children[h + 1] == child {
        // SAFETY: live node.
        unsafe { at(child) }.child_index_hint = (h + 1).min(u16::MAX as usize) as u16;
        return Some(h + 1);
    }
    if children[0] == child {
        return Some(0);
    }
    let idx = children.iter().rposition(|n| *n == child)?;
    // SAFETY: live node.
    unsafe { at(child) }.child_index_hint = idx.min(u16::MAX as usize) as u16;
    Some(idx)
}

/// Takes a node out of its parent's children.
///
/// # Safety
///
/// As [`at`], for the node and its parent.
pub(crate) unsafe fn detach(child: *mut Node) {
    // SAFETY: live nodes.
    let c = unsafe { at(child) };
    let parent = c.parent;
    if parent.is_null() {
        return;
    }
    c.parent = ptr::null_mut();
    let was_counted = c.counted_non_css();
    c.set_counted_non_css(false);
    // Avoid stale speculation_failed surviving subtree reparenting into a different context.
    c.set_speculation_failed(false);
    if was_counted {
        dec_non_css_attached();
    }
    let delta = c.non_css_below + u32::from(was_counted);
    if delta != 0 {
        // SAFETY: live ancestors.
        unsafe { sub_non_css_below_ancestors(parent, delta) };
    }
    // SAFETY: a parent outlives the links to its children (the contract's ownership).
    let p = unsafe { at(parent) };
    // SAFETY: `child` is live and distinct from `parent`.
    let Some(index) = (unsafe { find_child_index(&p.children, child) }) else {
        return;
    };
    if index + 1 == p.children.len() {
        p.children.pop();
    } else {
        p.children.remove(index);
    }
    let reordered = p.ordered().is_some();
    let in_contents = p.css.contents();
    // SAFETY: as above.
    unsafe {
        // Taking a child out can only change an order the parent already has.
        if reordered {
            reorder(parent);
        }
        if in_contents {
            relist(parent);
        }
        mark_dirty(parent);
        refresh(child);
        crate::css::children_changed(parent, index, child);
        if at(child).css.focus_within() {
            crate::css::focus_changed(parent);
        }
        // A run left a text: the text's content changed.
        if at(child).css.run() {
            crate::runs::unlinked(parent);
        }
    }
}

/// Puts a node among a parent's children at `index`, taking it from where it was.
///
/// # Safety
///
/// As [`at`], for both nodes and the child's previous parent.
pub(crate) unsafe fn insert(parent: *mut Node, child: *mut Node, index: usize) {
    // SAFETY: live nodes.
    unsafe { detach(child) };
    // SAFETY: as above.
    let p = unsafe { at(parent) };
    let index = index.min(p.children.len());
    p.children.insert(index, child);
    // SAFETY: as above.
    let child_node = unsafe { at(child) };
    child_node.parent = parent;
    child_node.child_index_hint = index.min(u16::MAX as usize) as u16;
    let is_non_css = !child_node.follows_css();
    child_node.set_counted_non_css(is_non_css);
    if is_non_css {
        inc_non_css_attached();
    }
    let delta = child_node.non_css_below + u32::from(is_non_css);
    if delta != 0 {
        // SAFETY: live ancestors.
        unsafe { add_non_css_below_ancestors(parent, delta) };
    }
    // A child in the default order joins a parent's default order as it is.
    // SAFETY: as above.
    let reordered =
        p.ordered().is_some() || child_node.css.order() != 0 || child_node.css.contents();
    let in_contents = p.css.contents();
    // SAFETY: as above.
    unsafe {
        if reordered {
            reorder(parent);
        }
        if in_contents {
            relist(parent);
        }
        mark_dirty(parent);
        refresh(child);
        crate::css::mark(child, false);
        crate::css::children_changed(parent, index, child);
        if at(child).css.focus_within() {
            crate::css::focus_changed(parent);
        }
        // A run joined a text: the text's content changed.
        if at(child).css.run() {
            crate::runs::linked(parent);
        }
    }
}

/// Recomputes the style a node is laid out with from its own style and its parent's.
///
/// NitroUI's `layout` prop has React Native's semantics, which depart from CSS here: an item
/// with an `aspectRatio`, a main size and no cross size is not stretched across the line; its
/// cross size comes from the ratio (Yoga's cross-axis alignment step; Starlight does the same). Taffy, as
/// CSS, would stretch it and ignore the ratio, so such an item is laid out as `flex-start`.
///
/// # Safety
///
/// As [`at`], for the node and its parent.
pub(crate) unsafe fn refresh(n: *mut Node) {
    // SAFETY: the caller's contract.
    let node = unsafe { at(n) };
    let parent = node.layout_parent();
    node.set_effective(None);
    // A node with a `className` follows CSS, not React Native.
    if parent.is_null() || node.follows_css() || node.styled().aspect_ratio().is_none() {
        return;
    }
    // SAFETY: as above.
    let p = unsafe { at(parent) }.styled();
    if p.display() != taffy::Display::Flex {
        return;
    }
    let own = node.styled();
    let own_size = own.size();
    let (main, cross) = if crate::style::is_row(p.flex_direction()) {
        (own_size.width, own_size.height)
    } else {
        (own_size.height, own_size.width)
    };
    let align = own.align_self().unwrap_or_else(|| p.align_items());
    let stretched = align == AlignItems::STRETCH || align == AlignItems::NORMAL;
    // Only with a main size of its own: when the main size comes from flexing, Starlight
    // stretches the item (as CSS does) and Yoga does not, so there is no common behaviour to
    // follow and the item keeps CSS's.
    if cross.is_auto() && !main.is_auto() && stretched {
        let mut s = own.to_style();
        s.align_self = Some(AlignItems::FLEX_START);
        node.set_effective(Some(Box::new(LayoutStyle::from_style(s))));
    }
}

/// Sorts a parent's children for layout by their `order`, stably (document order among equals);
/// none when no child has an `order`.
///
/// # Safety
///
/// As [`at`], for the parent and its children.
pub(crate) unsafe fn reorder(parent: *mut Node) {
    // SAFETY: the caller's contract.
    let p = unsafe { at(parent) };
    // SAFETY: as above.
    let order = |c: &*mut Node| unsafe { at(*c) }.css.order();
    // SAFETY: as above.
    let flat = p.children.iter().any(|c| unsafe { at(*c) }.css.contents());
    p.css.set(CssNode::FLAT, flat);
    if p.css.flat() {
        // A `display: contents` child's children in its place, recursively (CSS Display 3 §2.5); sorted by `order` only
        // where it applies: they are items of this node's layout parent... of this node when it is a flex or grid
        // container (a scroll view's content: the scroll view).
        let mut flat = Vec::with_capacity(p.children.len());
        // SAFETY: as above.
        unsafe { flatten(p, &mut flat) };
        let host = if p.css.anonymous() && !p.parent.is_null() { p.parent } else { parent };
        // SAFETY: as above.
        let items = matches!(unsafe { at(host) }.styled().display(), taffy::Display::Flex | taffy::Display::Grid);
        if items && flat.iter().any(|c| order(c) != 0) {
            flat.sort_by_key(order);
        }
        p.set_ordered(Some(flat.into_boxed_slice()));
        return;
    }
    let ordered = if p.children.iter().any(|c| order(c) != 0) {
        let mut sorted = p.children.clone();
        sorted.sort_by_key(order);
        Some(sorted.into_boxed_slice())
    } else {
        None
    };
    p.set_ordered(ordered);
}

/// A node's children, with a `display: contents` child's children in its place, recursively.
///
/// # Safety
///
/// As [`at`], for the node and its descendants.
unsafe fn flatten(n: &Node, out: &mut Vec<*mut Node>) {
    for c in &n.children {
        // SAFETY: the caller's contract.
        let child = unsafe { at(*c) };
        if child.css.contents() {
            // SAFETY: as above.
            unsafe { flatten(child, out) };
        } else {
            out.push(*c);
        }
    }
}

/// After the children of `n` changed, or a child became or stopped being `display: contents`: the layout children of
/// the nearest box that is not `contents` (`n`'s, when `n` is one) are listed again and it is laid out again.
///
/// # Safety
///
/// As [`at`], for `n` (or null) and its ancestors.
pub(crate) unsafe fn relist(mut n: *mut Node) {
    // SAFETY: the caller's contract.
    while !n.is_null() && unsafe { at(n) }.css.contents() {
        n = unsafe { at(n) }.parent;
    }
    if n.is_null() {
        return;
    }
    // SAFETY: as above.
    unsafe {
        reorder(n);
        mark_dirty(n);
    }
}

#[cfg(test)]
mod size_tests {
    use super::*;

    #[test]
    #[cfg(target_pointer_width = "64")]
    fn css_node_is_88_bytes() {
        assert_eq!(std::mem::size_of::<CssNode>(), 88);
    }

    #[test]
    #[cfg(target_pointer_width = "64")]
    fn node_is_464_bytes() {
        assert_eq!(std::mem::size_of::<Node>(), 464);
    }

    #[test]
    fn measure_state_fifo_eviction_and_callbacks() {
        let mut state = MeasureState::new();
        assert!(state.is_unreferenced());
        assert_eq!(state.measured_len(), 0);

        for i in 0..10 {
            state.push(Measured {
                width: i as f32,
                width_mode: 1,
                height: i as f32,
                height_mode: 1,
                size: (i as f32, i as f32),
            });
        }
        assert_eq!(state.measured_len(), MEASURED_CAP);
        // Oldest two (0 and 1) must have been evicted; 2..=9 must remain.
        assert!(state.find(|m| m.width == 0.0).is_none());
        assert!(state.find(|m| m.width == 1.0).is_none());
        for i in 2..10 {
            assert!(state.find(|m| m.width == i as f32).is_some(), "missing {i}");
        }

        state.clear_measured();
        assert_eq!(state.measured_len(), 0);
        assert!(state.find(|_| true).is_none());
    }
}
