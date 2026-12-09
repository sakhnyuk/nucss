//! A layout node and the tree it forms.
//!
//! NitroUI's contract (`Layout.h`): every native view owns one node, created on its own with
//! `NLCreate`; a parent borrows its children. So a node is a heap object of its own, and its
//! address is both the `NLNodeRef` the view holds and the [`NodeId`] Taffy's algorithms see.
//! All calls come from one thread (the UI thread), which the contract leaves to the caller.

use std::ffi::{c_int, c_void};
use std::ptr;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};

use taffy::{AlignItems, Cache, ClearState, DetailedLayoutInfo, Layout, NodeId, Size, Style};

use crate::ffi::{NLFrame, NLFrameCallback, NLInsets, NLMeasureCallback};
use crate::style::nitro_default;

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

/// A layout node; opaque outside the crate (C sees `struct NLNode*`).
pub struct Node {
    /// Its `layout` prop's style, once a prop was set (`NLSet*`); until then NitroUI's default
    /// ([`Node::prop_style`]). Out of line: most nodes styled by CSS never get one, and a node is
    /// created far more often than anything else is done to it.
    pub(crate) style: Option<Box<Style>>,
    /// The style layout uses when it differs from `style` for NitroUI's semantics in this
    /// node's place (see [`refresh`]); rare, so out of line.
    pub(crate) effective: Option<Box<Style>>,
    /// What the node offers its children when they size themselves to their content: its
    /// inner size, when known (Yoga's `FitContent` bound; see `layout.rs`).
    pub(crate) fit: Size<Option<f32>>,
    pub(crate) cache: Cache,
    /// Of the last layout, unrounded: relative to the parent, or to the containing block when
    /// the node is out of flow and its parent is not that block.
    pub(crate) layout: Layout,
    pub(crate) parent: *mut Node,
    pub(crate) children: Vec<*mut Node>,
    /// The out-of-flow boxes whose containing block this node was in the last layout; out of
    /// line, as few nodes are one (kept once made: emptied, not freed, by each layout).
    pub(crate) hoisted: Option<Box<Vec<NodeId>>>,
    /// What a grid container's last layout placed where.
    pub(crate) detailed: DetailedLayoutInfo,
    pub(crate) measure: Option<Measure>,
    /// A text's min-content width (its widest unbreakable run), when its view can tell
    /// (`nuc_node_set_min_content`): NitroUI's measure contract can't ask for it.
    pub(crate) min_content: Option<MinContent>,
    /// Its `layout` prop was set (an `NLSet*` call): its style is its own, not shared.
    pub(crate) layout_prop: bool,
    /// For a node without CSS: sizes Taffy computed for it under a height bound (`layout::sized`),
    /// reused as Yoga reuses them; emptied when the node is marked dirty.
    pub(crate) bounded: Vec<(taffy::LayoutInput, taffy::Size<f32>)>,
    /// Its frame may have changed since the last delivery (`apply`): a new layout, a new owner,
    /// paint that waits for the box.
    pub(crate) touched: bool,
    /// A node below it is touched.
    pub(crate) touched_below: bool,
    /// Its unrounded absolute position at the last delivery: its children's frames are snapped
    /// against it, so they are delivered again when it moves.
    pub(crate) delivered_abs: (f64, f64),
    /// The horizontal RTL scroll overflow shift applied to this content node's children at the
    /// last delivery: when it changes, children are re-delivered even if `delivered_abs` cancels.
    pub(crate) delivered_rtl_scroll_x: f32,
    /// The node's last measurements (`layout::measure`), reused under compatible constraints as
    /// Yoga does; emptied when the node is marked dirty.
    pub(crate) measured: Vec<Measured>,
    pub(crate) sink: Option<FrameSink>,
    /// Pixels per point: frames are snapped to this grid.
    pub(crate) scale: f32,
    /// The frame of the last layout, snapped to the pixel grid, relative to the parent.
    pub(crate) frame: NLFrame,
    /// What the view was last given, to deliver only changes.
    pub(crate) applied: NLFrame,
    pub(crate) applied_insets: NLInsets,
    /// The node needs layout: set by a change, cleared by a solve.
    pub(crate) dirty: bool,
    /// What CSS knows of the node: its element, classes and states.
    pub(crate) css: CssNode,
    /// The children in `order`-modified document order, when an `order` puts them out of
    /// document order (layout takes them so; frames stay relative to the parent).
    pub(crate) ordered: Option<Box<[*mut Node]>>,
}

/// A node as CSS sees it. A node of NitroUI's own components has no element: only `*` and
/// structural selectors reach it.
#[derive(Clone, Debug)]
pub(crate) struct CssNode {
    pub(crate) element: Option<css_schema::ComponentId>,
    /// The content view of a scroll view (NitroUI's `ScrollViewContent`): it holds what the
    /// scroll view scrolls. CSS has no such box: selectors don't see it and the layout lays its
    /// children out as the scroll view's (`Node::layout_children`); its frame is the scroll
    /// view's scrollable overflow (`apply.rs`).
    pub(crate) anonymous: bool,
    /// Identifies what the node's style hands its children (`css::Inherited::id`): nodes whose
    /// styles are shared (`css::Cascaded`) have the same one.
    pub(crate) style_id: u64,
    /// The number of its kind (element and classes, `css::kind_changed`): its simple rules are
    /// looked up by it.
    pub(crate) kind_id: u32,
    /// The bits it gives its descendants' ancestor filter: its element and classes.
    pub(crate) own_bloom: [u64; 4],
    /// Its ancestors' filter, set by each restyle pass that reaches it.
    pub(crate) ancestor_bloom: [u64; 4],
    /// Its `className`, split at white space, in the author's order, each once.
    pub(crate) classes: Vec<String>,
    /// The `css_schema::State` bits its host switches: pressed, focused, hover (`NUCState`). The
    /// ones the engine evaluates (disabled, enabled, read-write, focus-within) come from `flags`, the
    /// element and the tree (`css::Tree::states`).
    pub(crate) states: u8,
    /// `css::flag` bits from its component's props: a control (it takes `disabled`), disabled,
    /// read-only, inert.
    pub(crate) flags: u8,
    /// Its `data-*` and `aria-*` attributes, names in ASCII lowercase; `None` for a node without
    /// any, which is nearly every node: no allocation, and matching never looks.
    pub(crate) attrs: Option<Box<Vec<(Box<str>, Box<str>)>>>,
    /// The focus is on the node or below it (`:focus-within`), kept by the engine.
    pub(crate) focus_within: bool,
    /// Which of the stylesheet's compounds that read children and stand left of a rule's subject
    /// (`.card:has(.on) .title`: `.card:has(.on)`; `css_match::ComplexIndex::readers`) the node
    /// matched at its last style: when they change, the nodes those rules reach from it (its
    /// subtree, its later siblings) are styled again. Empty when the stylesheet has none.
    pub(crate) reader_bits: Box<[u64]>,
    /// Its style must be computed again before the next layout.
    pub(crate) restyle: bool,
    /// So must its descendants' (a change that combinators reach).
    pub(crate) subtree: bool,
    /// A node below it is marked.
    pub(crate) below: bool,
    /// The engine generation its style was computed in (see `css.rs`).
    pub(crate) generation: u64,
    /// Its custom properties, which its children inherit.
    pub(crate) vars: css_vars::Vars,
    /// Its computed font size in pt: `em` for its children.
    pub(crate) em: f32,
    /// Its style from CSS with its `layout` prop over it; `None` when no rule reaches it and it
    /// has no `className`, so its `layout` prop style is used as it is.
    pub(crate) computed: Option<std::rc::Rc<Style>>,
    /// The `calc()` handles of `computed`, in the engine's table.
    pub(crate) calcs: Vec<u32>,
    /// Its computed `order` (CSS Flexbox §5.4, CSS Grid §9): where layout takes it among its
    /// siblings.
    pub(crate) order: i32,
    /// The visual properties last sent to the painter (or queued), inline paint left out.
    pub(crate) paint: Vec<(css_schema::StyleProp, css_paint::StyleValue)>,
    /// What the node hands its children for visual inheritance (text styles, colors).
    pub(crate) paint_inherited: Option<std::rc::Rc<css_paint::Inherited>>,
    /// Changes not delivered yet (the view had no owner, or they wait for the layout).
    pub(crate) paint_pending: Vec<(css_schema::StyleProp, css_paint::StyleValue)>,
    /// What computing its paint in its laid-out box needs, for a node whose paint depends on it
    /// (percent radii, background layers, transforms with percentages).
    pub(crate) paint_input: Option<std::rc::Rc<crate::css::PaintInput>>,
    /// Its paint in the box must be computed at the next layout delivery.
    pub(crate) paint_box_due: bool,
    /// It was painted: a new size is reported to the painter.
    pub(crate) painted: bool,
    /// The visual properties the node's `style` prop (or a text's own props) sets: its inline
    /// paint, which beats CSS; the engine leaves them to NitroUI.
    pub(crate) inline_paint: Vec<css_schema::StyleProp>,
    /// Which `layout` prop fields the node's prop object has (`style::field` bits), when its
    /// component says so; `None`: guess from the values (NitroUI's own components).
    /// Its bits from [`crate::style::field::INLINE_DISPLAY_SHIFT`] up hold the `display` of the
    /// `layout` prop of nucss's components (`nuc_node_set_display`; NitroUI's prop has none).
    pub(crate) inline_mask: Option<u64>,
    /// Its motion declarations, transitions, animations and motion listeners; `None` for a
    /// node without any. Everything of motion lives behind this one pointer: a node is created
    /// far more often than it moves, and its size is paid at every creation.
    pub(crate) motion: Option<Box<crate::motion::NodeMotion>>,
    /// Its style takes a value of its parent's own (`inherit` on a property that doesn't
    /// inherit): a new style of the parent restyles it.
    pub(crate) inherits_layout: bool,
    /// Its computed `container-type`: a query container for `@container` and `cq*` when not
    /// `normal`, with size containment in the axes it queries (CSS Contain 3 §2).
    pub(crate) container: css_schema::ContainerType,
    /// Its computed `container-name`.
    pub(crate) container_names: Vec<String>,
    /// A container's content box `(width, height)` in its last layout: what its descendants'
    /// container conditions and `cq*` units read. `None` before its first layout.
    pub(crate) container_box: Option<(f32, f32)>,
    /// Its style read a container (a matched rule's `@container` condition, a `cq*` unit): a
    /// new box of its containers styles it again.
    pub(crate) reads_containers: bool,
    /// A matched rule's `@container` condition has a `style()` query: new custom properties of
    /// an ancestor style it again.
    pub(crate) reads_style_queries: bool,
    /// Flags of stacking and of the layout tree's mapping (`CssNode::HAS_Z` …), in one byte: a node is created far
    /// more often than any of them is set.
    pub(crate) bits: u16,
}

impl CssNode {
    /// It has a computed `z-index` (kept in `Engine::stacks`): nodes without one, nearly all, never look it up.
    pub(crate) const HAS_Z: u16 = 1;
    /// Its computed `display` is `contents` (where it can be, `css::take_style`): no box of its own; its children are
    /// laid out as its parent's (`Node::layout_children`).
    pub(crate) const CONTENTS: u16 = 2;
    /// Its `ordered` holds its layout children with a `contents` child's children in its place (and sorted by `order`
    /// in a flex or grid container): taken whatever its display.
    pub(crate) const FLAT: u16 = 4;
    /// It is the containing block of its out-of-flow descendants, `fixed` ones too, by a `transform`, a `filter` or a
    /// `perspective` (`css_values::contains_out_of_flow`), whatever its `position`.
    pub(crate) const CONTAINS_OOF: u16 = 8;
    /// Its computed `text-wrap-mode` is `nowrap`: a text measured as one line (`layout.rs` `measure_leaf`).
    pub(crate) const NOWRAP: u16 = 16;
    /// It is no target of a press itself (`stacking::self_off`: `pointer-events: none`, `visibility: hidden`,
    /// `display: contents`), kept with its style so a tree change reads no style to know it.
    pub(crate) const OFF: u16 = 32;
    /// A scroll view whose `overflow` closes its x axis to the user (`css_values::scroll_locks`): its content takes
    /// no overflow along it (`apply.rs`).
    pub(crate) const LOCK_X: u16 = 64;
    /// The same for the y axis.
    pub(crate) const LOCK_Y: u16 = 128;
    /// It is a text with styled runs, or one that can be pressed as a whole (`crate::runs` keeps something for it): its
    /// children are its runs, elements for the cascade and no boxes, and it stays a measured leaf
    /// (`Node::layout_children`).
    pub(crate) const RUNS: u16 = 256;
    /// It is a styled run inside a text (a nested text, `NUCElementTextRun`): an element for the cascade, with no box
    /// and nothing painted of its own. Its styles reach the painter in its text's `-nuc-runs` value.
    pub(crate) const RUN: u16 = 512;
    /// The engine's own document root of the values JS reads (`crate::values`), and a run: styled as any element,
    /// never painted, never animated (it has no view).
    pub(crate) const VALUES_ONLY: u16 = 1024;
    /// Native `:active` / `:hover` observers have been attached to this node's view through the
    /// engine's state tracker (`nuc_set_state_tracker` / `nuc_set_node_state_tracker`).
    pub(crate) const STATE_TRACKED: u16 = 2048;
    /// This node has one or more inline CSS custom properties in `Engine::inline_vars`.
    pub(crate) const INLINE_VARS: u16 = 4096;
    /// One or more custom properties on this node are watched via `nuc_node_watch_value`.
    pub(crate) const WATCHED_VARS: u16 = 8192;
    /// This node is queued in `Engine::track_queue` awaiting native state-tracker attachment.
    pub(crate) const TRACK_QUEUED: u16 = 16384;

    pub(crate) fn has_z(&self) -> bool {
        self.bits & Self::HAS_Z != 0
    }
    pub(crate) fn contents(&self) -> bool {
        self.bits & Self::CONTENTS != 0
    }
    pub(crate) fn flat(&self) -> bool {
        self.bits & Self::FLAT != 0
    }
    pub(crate) fn contains_oof(&self) -> bool {
        self.bits & Self::CONTAINS_OOF != 0
    }
    pub(crate) fn nowrap(&self) -> bool {
        self.bits & Self::NOWRAP != 0
    }
    pub(crate) fn off(&self) -> bool {
        self.bits & Self::OFF != 0
    }
    pub(crate) fn has_runs(&self) -> bool {
        self.bits & Self::RUNS != 0
    }
    pub(crate) fn run(&self) -> bool {
        self.bits & Self::RUN != 0
    }
    pub(crate) fn values_only(&self) -> bool {
        self.bits & Self::VALUES_ONLY != 0
    }
    pub(crate) fn state_tracked(&self) -> bool {
        self.bits & Self::STATE_TRACKED != 0
    }
    pub(crate) fn has_inline_vars(&self) -> bool {
        self.bits & Self::INLINE_VARS != 0
    }
    pub(crate) fn watched_vars(&self) -> bool {
        self.bits & Self::WATCHED_VARS != 0
    }
    pub(crate) fn track_queued(&self) -> bool {
        self.bits & Self::TRACK_QUEUED != 0
    }

    /// Whether this node has a `dir` attribute.
    pub(crate) fn has_dir_attr(&self) -> bool {
        self.attrs
            .as_deref()
            .is_some_and(|attrs| attrs.iter().any(|(k, _)| &**k == "dir"))
    }

    /// Directionality hint from this node's own `dir` attribute (`ltr`, `rtl`, or `auto`
    /// resolved via `flag::AUTO_RTL`); `None` when absent or not a valid keyword.
    pub(crate) fn dir_hint(&self) -> Option<css_schema::Direction> {
        let value = self
            .attrs
            .as_deref()?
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
    pub(crate) fn set(&mut self, bit: u16, on: bool) {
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
    pub(crate) const LAYOUT: u16 = Self::CONTENTS | Self::CONTAINS_OOF | Self::NOWRAP | Self::RUNS;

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

/// How many live attached nodes (`!parent.is_null()`) do not follow CSS (`!follows_css()`): while
/// none does, layout skips Yoga's `fit_to_parent` and `record_fit` work completely.
static NON_CSS_ATTACHED: AtomicU32 = AtomicU32::new(0);

/// Whether any live attached node does not follow CSS.
#[inline]
pub(crate) fn any_non_css_attached() -> bool {
    NON_CSS_ATTACHED.load(Relaxed) != 0
}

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

impl Default for CssNode {
    fn default() -> Self {
        CssNode {
            element: None,
            anonymous: false,
            style_id: 0,
            kind_id: 0,
            own_bloom: css_match::own_bloom(crate::css::NO_ELEMENT, &[]),
            ancestor_bloom: [0; 4],
            classes: Vec::new(),
            states: 0,
            flags: 0,
            attrs: None,
            focus_within: false,
            reader_bits: Box::default(),
            restyle: true,
            subtree: false,
            below: false,
            generation: 0,
            vars: css_vars::Vars::new(),
            em: css_values::ROOT_FONT_SIZE,
            computed: None,
            calcs: Vec::new(),
            order: 0,
            paint: Vec::new(),
            paint_inherited: None,
            paint_pending: Vec::new(),
            paint_input: None,
            paint_box_due: false,
            painted: false,
            inline_paint: Vec::new(),
            inline_mask: None,
            motion: None,
            inherits_layout: false,
            container: css_schema::ContainerType::Normal,
            container_names: Vec::new(),
            container_box: None,
            reads_containers: false,
            reads_style_queries: false,
            bits: 0,
        }
    }
}

impl Node {
    /// The children as layout takes them: in `order`-modified document order in a flex or grid
    /// container, the only ones whose items `order` applies to (CSS Display 3 §5.1), else in
    /// document order.
    pub(crate) fn layout_children(&self) -> &[*mut Node] {
        // A text's runs are no boxes: the text is a leaf, measured as a whole.
        if any_runs() && self.css.has_runs() {
            return &[];
        }
        let ordering = matches!(
            self.styled().display,
            taffy::Display::Flex | taffy::Display::Grid
        );
        let from = self.scroll_content().unwrap_or(self);
        match &from.ordered {
            Some(ordered) if ordering || (any_flagged() && from.css.flat()) => ordered,
            _ => &from.children,
        }
    }

    /// A scroll view's anonymous content node, when it is the node's only child.
    pub(crate) fn scroll_content(&self) -> Option<&Node> {
        match self.children.as_slice() {
            // SAFETY: a node's children are live while it is.
            [only] if unsafe { &**only }.css.anonymous => Some(unsafe { &**only }),
            _ => None,
        }
    }

    /// The node's parent as the layout sees it: a scroll view's anonymous content and a `display: contents` box are
    /// skipped.
    pub(crate) fn layout_parent(&self) -> *mut Node {
        let mut p = self.parent;
        // SAFETY: a node's parent is live while it is.
        if !p.is_null() && unsafe { &*p }.css.anonymous {
            p = unsafe { &*p }.parent;
        }
        if !any_flagged() {
            return p;
        }
        // SAFETY: as above.
        while !p.is_null() && (unsafe { &*p }.css.anonymous || unsafe { &*p }.css.contents()) {
            p = unsafe { &*p }.parent;
        }
        p
    }

    /// The style the node is laid out with, before the place-dependent adjustments
    /// (`effective`): from CSS when CSS reaches it, else its `layout` prop.
    pub(crate) fn styled(&self) -> &Style {
        match self.css.computed.as_deref() {
            Some(computed) => computed,
            None => self.prop_style(),
        }
    }

    /// Its `layout` prop's style: NitroUI's default until a prop is set.
    pub(crate) fn prop_style(&self) -> &Style {
        match self.style.as_deref() {
            Some(style) => style,
            None => crate::style::nitro_default_ref(),
        }
    }

    /// Its `layout` prop's style, to change: made from NitroUI's default the first time.
    pub(crate) fn prop_style_mut(&mut self) -> &mut Style {
        self.style.get_or_insert_with(|| Box::new(nitro_default()))
    }

    /// Whether the node is a CSS box rather than a node NitroUI's providers lay out: one of
    /// nucss's components (it has an element), with a `className` or without, or a scroll
    /// view's anonymous content. A node of NitroUI's own has no element and keeps NitroUI's
    /// semantics, also when a rule reaches it.
    pub(crate) fn follows_css(&self) -> bool {
        self.css.element.is_some() || self.css.anonymous
    }
}

impl Node {
    /// Inlined into `NLCreate`, so the node is built in its heap box and not copied there: it
    /// is about 1 KB, and a view is created far more often than anything else is done to it.
    #[inline]
    pub(crate) fn new(scale: f32) -> Node {
        Node {
            style: None,
            effective: None,
            fit: Size::NONE,
            cache: Cache::new(),
            layout: Layout::new(),
            parent: ptr::null_mut(),
            children: Vec::new(),
            hoisted: None,
            detailed: DetailedLayoutInfo::None,
            measure: None,
            min_content: None,
            measured: Vec::new(),
            layout_prop: false,
            bounded: Vec::new(),
            touched: true,
            touched_below: false,
            delivered_abs: (f64::NAN, f64::NAN),
            delivered_rtl_scroll_x: 0.0,
            sink: None,
            scale,
            frame: NLFrame::ZERO,
            applied: NLFrame::UNSET,
            applied_insets: NLInsets::ZERO,
            dirty: true,
            css: CssNode::default(),
            ordered: None,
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

/// Says a node's layout is outdated: its cache and those of its ancestors are cleared.
///
/// # Safety
///
/// As [`at`], for the node and its ancestors.
pub(crate) unsafe fn mark_dirty(node: *mut Node) {
    // Its content changed: what it measured before no longer holds.
    // SAFETY: live nodes, see above.
    unsafe { at(node) }.measured.clear();
    let mut at_node = node;
    while !at_node.is_null() {
        // SAFETY: live nodes, see above.
        let n = unsafe { at(at_node) };
        n.dirty = true;
        // Its sizes depend on what changed below, as Taffy's cache does.
        n.bounded.clear();
        // An empty cache says the ancestors were cleared with it; not a scroll view's anonymous
        // content or a `display: contents` wrapper, which layout never caches (neither has a box
        // of its own there).
        if matches!(n.cache.clear(), ClearState::AlreadyEmpty)
            && at_node != node
            && !n.css.anonymous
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
    n.touched = true;
    let mut p = n.parent;
    while !p.is_null() {
        // SAFETY: as above.
        let up = unsafe { at(p) };
        if up.touched_below {
            break;
        }
        up.touched_below = true;
        p = up.parent;
    }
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
    if !c.follows_css() {
        dec_non_css_attached();
    }
    // SAFETY: a parent outlives the links to its children (the contract's ownership).
    let p = unsafe { at(parent) };
    let Some(index) = p.children.iter().position(|n| *n == child) else {
        return;
    };
    p.children.remove(index);
    let reordered = p.ordered.is_some();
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
        if at(child).css.focus_within {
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
    if !child_node.follows_css() {
        inc_non_css_attached();
    }
    // A child in the default order joins a parent's default order as it is.
    // SAFETY: as above.
    let reordered = p.ordered.is_some() || child_node.css.order != 0 || child_node.css.contents();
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
        if at(child).css.focus_within {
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
    node.effective = None;
    // A node with a `className` follows CSS, not React Native.
    if parent.is_null() || node.follows_css() || node.styled().aspect_ratio.is_none() {
        return;
    }
    // SAFETY: as above.
    let p = unsafe { at(parent) }.styled();
    if p.display != taffy::Display::Flex {
        return;
    }
    let own = node.styled();
    let (main, cross) = if crate::style::is_row(p.flex_direction) {
        (own.size.width, own.size.height)
    } else {
        (own.size.height, own.size.width)
    };
    let align = own.align_self.unwrap_or(p.align_items);
    let stretched = align == AlignItems::STRETCH || align == AlignItems::NORMAL;
    // Only with a main size of its own: when the main size comes from flexing, Starlight
    // stretches the item (as CSS does) and Yoga does not, so there is no common behaviour to
    // follow and the item keeps CSS's.
    if cross.is_auto() && !main.is_auto() && stretched {
        node.effective = Some(Box::new(Style {
            align_self: Some(AlignItems::FLEX_START),
            ..own.clone()
        }));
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
    let order = |c: &*mut Node| unsafe { at(*c) }.css.order;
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
        let host = if p.css.anonymous && !p.parent.is_null() { p.parent } else { parent };
        // SAFETY: as above.
        let items = matches!(unsafe { at(host) }.styled().display, taffy::Display::Flex | taffy::Display::Grid);
        if items && flat.iter().any(|c| order(c) != 0) {
            flat.sort_by_key(order);
        }
        p.ordered = Some(flat.into_boxed_slice());
        return;
    }
    p.ordered = if p.children.iter().any(|c| order(c) != 0) {
        let mut sorted = p.children.clone();
        sorted.sort_by_key(order);
        Some(sorted.into_boxed_slice())
    } else {
        None
    };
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
